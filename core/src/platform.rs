use core::future::Future;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};
use core::{fmt, ptr};

use super::error::{Error, ErrorKind};
use super::ledger::Ledger;
use super::mem::{PAGE_SIZE, VramAt};
use super::pm4::MAX_GFX_QUEUE_SLOTS;
use super::reg::RegAt;
use super::step::{self, Resume, Until};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
}

/// A bar as a host maps it: `len` bytes of device memory at `base`, touched
/// only by volatile accesses inside it. An access past the end reads all
/// ones and writes nothing, as a card that has gone answers.
#[derive(Debug, Clone, Copy)]
pub struct Bar {
    base: *mut u8,
    len: usize,
}

impl Bar {
    /// # Safety
    /// `base` maps `len` bytes of device memory for as long as the bar is
    /// used.
    pub const unsafe fn new(base: *mut u8, len: usize) -> Self {
        Self { base, len }
    }

    pub const fn base(&self) -> *mut u8 {
        self.base
    }

    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether `len` bytes at `off` lie inside the bar.
    pub fn spans(&self, off: u64, len: usize) -> bool {
        off.checked_add(len as u64)
            .is_some_and(|end| end <= self.len as u64)
    }

    /// Where `len` bytes at `off` are mapped, or nothing past the end.
    fn at(&self, off: u64, len: usize) -> Option<*mut u8> {
        // SAFETY: inside the mapped bar, checked first.
        self.spans(off, len)
            .then(|| unsafe { self.base.add(off as usize) })
    }

    pub fn read32(&self, off: u64) -> u32 {
        // SAFETY: `at` checked the span.
        self.at(off, 4).map_or(u32::MAX, |at| unsafe {
            ptr::read_volatile(at.cast::<u32>())
        })
    }

    pub fn write32(&self, off: u64, val: u32) {
        if let Some(at) = self.at(off, 4) {
            // SAFETY: `at` checked the span.
            unsafe { ptr::write_volatile(at.cast::<u32>(), val) };
        }
    }

    pub fn read64(&self, off: u64) -> u64 {
        // SAFETY: `at` checked the span.
        self.at(off, 8).map_or(u64::MAX, |at| unsafe {
            ptr::read_volatile(at.cast::<u64>())
        })
    }

    pub fn write64(&self, off: u64, val: u64) {
        if let Some(at) = self.at(off, 8) {
            // SAFETY: `at` checked the span.
            unsafe { ptr::write_volatile(at.cast::<u64>(), val) };
        }
    }

    pub fn write_dwords(&self, off: u64, src: &[u32]) {
        let Some(at) = self.at(off, src.len() * 4) else {
            return;
        };
        for (i, &dw) in src.iter().enumerate() {
            // SAFETY: `at` checked the span.
            unsafe { ptr::write_volatile(at.cast::<u32>().add(i), dw) };
        }
    }

    pub fn read_bytes(&self, off: u64, dst: &mut [u8]) {
        let Some(at) = self.at(off, dst.len()) else {
            dst.fill(u8::MAX);
            return;
        };
        for (i, b) in dst.iter_mut().enumerate() {
            // SAFETY: `at` checked the span.
            *b = unsafe { ptr::read_volatile(at.add(i)) };
        }
    }

    pub fn write_bytes(&self, off: u64, src: &[u8]) {
        let Some(at) = self.at(off, src.len()) else {
            return;
        };
        for (i, &b) in src.iter().enumerate() {
            // SAFETY: `at` checked the span.
            unsafe { ptr::write_volatile(at.add(i), b) };
        }
    }

    /// Zero `len` bytes at `off`, in aligned words between the bytes before
    /// the first and after the last.
    pub fn zero(&self, off: u64, len: usize) {
        let Some(at) = self.at(off, len) else {
            return;
        };
        let head = at.align_offset(8).min(len);
        let tail = head + (len - head) / 8 * 8;
        let byte = |i: usize| {
            // SAFETY: `at` checked the span.
            unsafe { ptr::write_volatile(at.add(i), 0) }
        };
        (0..head).for_each(byte);
        for i in (head..tail).step_by(8) {
            // SAFETY: `at` checked the span; `head` aligns the words.
            unsafe { ptr::write_volatile(at.add(i).cast::<u64>(), 0) };
        }
        (tail..len).for_each(byte);
    }
}

/// Host DMA allocation visible to both CPU and GPU (via IOMMU / bus address).
///
/// The pointer is owned by the platform and must be released via `Platform::dma_free`.
#[derive(Debug, Clone, Copy)]
pub struct DmaBuf {
    pub cpu_ptr: *mut u8,
    pub device_addr: u64,
    pub size: usize,
}

impl DmaBuf {
    pub const fn empty() -> Self {
        Self {
            cpu_ptr: ptr::null_mut(),
            device_addr: 0,
            size: 0,
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.cpu_ptr.is_null() || self.size == 0
    }

    fn check_span(&self, offset: usize, len: usize) -> Result<(), Error> {
        let fits = offset.checked_add(len).is_some_and(|end| end <= self.size);
        if self.cpu_ptr.is_null() || !fits {
            return Err(ErrorKind::InvalidArgument
                .at("dma span end", offset, offset.wrapping_add(len))
                .want(self.size));
        }
        Ok(())
    }

    pub fn zero(&self, offset: usize, len: usize) -> Result<(), Error> {
        self.check_span(offset, len)?;
        // SAFETY: bounds checked above against allocation size.
        let at = unsafe { self.cpu_ptr.add(offset) };
        for i in 0..len {
            // SAFETY: within the span checked above.
            unsafe { ptr::write_volatile(at.add(i), 0) };
        }
        Ok(())
    }
}

/// The head of a queue's fence page, which its process maps to read.
#[repr(C)]
#[derive(Debug, Default)]
pub struct FencePage {
    pub word: AtomicU64,
    /// Not 0 once the queue is judged hung.
    pub hung: AtomicU64,
}

impl FencePage {
    /// How far the queue's work has come, or none of one that hung: the card
    /// writes the word as it kills the work, too. The verdict is written
    /// before the kill, so it is read after the word.
    pub fn completed(&self) -> Option<u64> {
        let done = self.word.load(Ordering::Acquire);
        (self.hung.load(Ordering::Acquire) == 0).then_some(done)
    }

    pub(crate) fn condemn(&self) {
        self.hung.store(1, Ordering::Release);
    }
}

/// How far the card has come with a queue's work. The cpu reads it from its
/// cache; the card writes it, or for a video queue the ring's pump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FenceWord {
    at: ptr::NonNull<FencePage>,
    bus: u64,
}

// SAFETY: the word is atomic, and its page is any thread's to read.
unsafe impl Send for FenceWord {}

impl FenceWord {
    pub async fn alloc<P: Platform>(p: &P) -> Result<Self, Error> {
        let page = p.dma_alloc(PAGE_SIZE as usize, PAGE_SIZE as usize).await?;
        // SAFETY: the page is fresh, and the caller keeps it.
        Ok(unsafe { Self::new(page) })
    }

    /// The word at the head of `page`, a `FencePage`.
    ///
    /// # Safety
    /// `page` is a zeroed page of its own, the same at both its addresses,
    /// and is kept until the queue made with the word is destroyed. One
    /// whose making or end fails as the card ends may be written for yet:
    /// its page is kept until the card is reset.
    pub const unsafe fn new(page: DmaBuf) -> Self {
        // SAFETY: the caller's page is not null, as it is live.
        let at = unsafe { ptr::NonNull::new_unchecked(page.cpu_ptr.cast()) };
        Self {
            at,
            bus: page.device_addr,
        }
    }

    pub const fn page(&self) -> DmaBuf {
        DmaBuf {
            cpu_ptr: self.at.as_ptr().cast(),
            device_addr: self.bus,
            size: PAGE_SIZE as usize,
        }
    }

    fn head(&self) -> &FencePage {
        // SAFETY: the page is live while its queue is, by `new`.
        unsafe { self.at.as_ref() }
    }

    pub fn read(&self) -> u64 {
        self.head().word.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(crate) fn completed(&self) -> Option<u64> {
        self.head().completed()
    }

    #[cfg(test)]
    pub(crate) fn condemned(&self) -> bool {
        self.completed().is_none()
    }

    /// Say that the queue hung, before anything is done to end its work.
    pub(crate) fn condemn(&self) {
        self.head().condemn();
    }

    pub(crate) fn write(&self, seq: u64) {
        self.head().word.store(seq, Ordering::Release);
    }
}

pub(crate) struct Fences([(AtomicPtr<FencePage>, AtomicBool); MAX_GFX_QUEUE_SLOTS as usize]);

impl Fences {
    /// The page is kept until `forget`.
    pub(crate) fn note(&self, slot: u32, fence: &FenceWord) {
        if let Some((page, _)) = self.0.get(slot as usize) {
            page.store(fence.at.as_ptr(), Ordering::Release);
        }
    }

    pub(crate) fn condemn(&self, slot: u32) {
        let Some((page, hung)) = self.0.get(slot as usize) else {
            return;
        };
        hung.store(true, Ordering::Release);
        // SAFETY: null, or a page `note` was told of and `forget` not yet.
        if let Some(page) = unsafe { page.load(Ordering::Acquire).as_ref() } {
            page.condemn();
        }
    }

    pub(crate) fn condemned(&self, slot: u32) -> bool {
        (self.0.get(slot as usize)).is_some_and(|(_, hung)| hung.load(Ordering::Acquire))
    }

    pub(crate) fn forget(&self, slot: u32) {
        if let Some((page, hung)) = self.0.get(slot as usize) {
            page.store(ptr::null_mut(), Ordering::Release);
            hung.store(false, Ordering::Release);
        }
    }
}

/// Host memory the card never sees, freed by `Platform::scratch_free`.
#[derive(Debug)]
pub struct ScratchBuf {
    ptr: *mut u8,
    size: usize,
}

impl ScratchBuf {
    /// # Safety
    /// `ptr` must point to `size` bytes of exclusively owned host memory valid
    /// until released via `Platform::scratch_free`.
    pub const unsafe fn from_raw(ptr: *mut u8, size: usize) -> Self {
        Self { ptr, size }
    }

    pub const fn as_ptr(&self) -> *mut u8 {
        self.ptr
    }

    pub const fn len(&self) -> usize {
        self.size
    }

    pub const fn is_empty(&self) -> bool {
        self.ptr.is_null() || self.size == 0
    }

    pub fn as_mut_slice(&mut self, len: usize) -> Result<&mut [u8], Error> {
        if self.ptr.is_null() || len > self.size {
            return Err(ErrorKind::InvalidArgument
                .at("scratch span end", 0u8, len)
                .want(self.size));
        }
        // SAFETY: `ScratchBuf` uniquely owns `[ptr..ptr+size)` and `len <= size`.
        Ok(unsafe { core::slice::from_raw_parts_mut(self.ptr, len) })
    }
}

pub trait Platform {
    fn pci_read_u16(&self, offset: u16) -> Result<u16, Error>;
    fn pci_read_u32(&self, offset: u16) -> Result<u32, Error>;
    fn pci_write_u16(&self, offset: u16, val: u16) -> Result<(), Error>;
    fn pci_write_u32(&self, offset: u16, val: u32) -> Result<(), Error>;

    fn mmio_read32(&self, at: RegAt) -> u32;
    fn mmio_write32(&self, at: RegAt, val: u32);

    fn vram_size(&self) -> u64;
    /// Vram is memory the card decodes, as its registers are, so an access
    /// cannot fail. One past the end of vram reads all ones and writes
    /// nothing.
    fn vram_read32(&self, at: VramAt) -> u32;
    /// Write `src` from `at` on, each dword as one write: the card sees
    /// each whole or not at all, never a part of one.
    fn vram_write_dwords(&self, at: VramAt, src: &[u32]);
    fn vram_write32(&self, at: VramAt, val: u32) {
        self.vram_write_dwords(at, &[val]);
    }
    fn vram_read64(&self, at: VramAt) -> u64;
    fn vram_write64(&self, at: VramAt, val: u64);
    fn vram_read_bytes(&self, at: VramAt, dst: &mut [u8]);
    fn vram_write_bytes(&self, at: VramAt, src: &[u8]);
    fn vram_zero(&self, at: VramAt, len: usize);

    /// Reserve one contiguous cpu view of `blocks` 2 MiB vram blocks, to be
    /// filled by `vram_view_block`. Memory the core hands above itself is
    /// read and written through views; its blocks need not be adjacent in
    /// vram.
    fn vram_view(&self, blocks: usize) -> Result<*mut u8, Error>;
    fn vram_view_block(&self, view: *mut u8, index: usize, vram_offset: u64) -> Result<(), Error>;
    fn vram_unview(&self, view: *mut u8, blocks: usize);

    /// Doorbell BAR2 physical/PCI bus address (needed for self-ring aperture).
    fn doorbell_bar_addr(&self) -> u64;
    fn doorbell_bar_size(&self) -> u64;
    /// Write a 64-bit doorbell at `dword_index * 4` in BAR2, which cannot
    /// fail, as a vram write cannot. Only `ring_doorbell` can make the
    /// `Barrier` this takes, so the core rings through it and the barrier
    /// always comes first.
    fn doorbell_write64(&self, dword_index: u32, val: u64, after: Barrier);
    fn doorbell_write32(&self, dword_index: u32, val: u32, after: Barrier);

    /// Ensure prior volatile writes to VRAM/DMA are visible to the GPU before
    /// a doorbell or MMIO trigger write.
    fn write_barrier(&self);

    /// Zeroed memory the card can reach. What the host may sleep to give is
    /// asked for as a task, as a wait is: so it is not asked for under a
    /// lock, whose closure cannot await (`sync.rs`).
    fn dma_alloc(&self, size: usize, align: usize) -> impl Future<Output = Result<DmaBuf, Error>>;
    fn dma_free(&self, buf: DmaBuf);

    fn scratch_alloc(&self, size: usize) -> impl Future<Output = Result<ScratchBuf, Error>>;
    fn scratch_free(&self, buf: ScratchBuf);

    /// A clock that never goes back, in µs.
    fn now_us(&self) -> u64;
    /// The same clock in ns, where the host reads it that finely.
    fn now_ns(&self) -> u64 {
        self.now_us().saturating_mul(1000)
    }

    /// Read firmware `name` into `dst`, giving its length. A file longer
    /// than `dst` is malformed ("firmware fits staging"): the staging holds
    /// every firmware the core loads.
    fn load_firmware(
        &self,
        name: &str,
        dst: &mut [u8],
    ) -> impl Future<Output = Result<usize, Error>>;

    fn log(&self, level: LogLevel, args: fmt::Arguments<'_>);

    fn ledger(&self) -> &Ledger;

    /// Where a task that gives way leaves the time to come back (`step.rs`).
    fn resume(&self) -> &Resume;

    /// Have the waiter with this key look again. It may already be gone.
    fn changed(&self, key: usize);

    /// The card has ended and is asked nothing more: have it reset
    /// (`card.rs`).
    fn ended(&self);
}

/// Proof that `write_barrier` has just run.
pub struct Barrier(());

/// What runs a task can wait. The task itself gets just a `Platform`.
pub trait Driver {
    /// Wait until the time comes or the given waiter is called. A turn
    /// may already have moved on if `changes` no longer reads `seen`.
    fn wait(&self, until: Until, seen: u64);

    /// How many times `changed` has been called.
    fn changes(&self) -> u64;
}

/// A standalone platform that also drives its own tasks.
pub trait Host: Platform + Driver {}
impl<P: Platform + Driver> Host for P {}

pub fn block<P: Host, T>(p: &P, task: impl Future<Output = T>) -> T {
    step::run(p, p.resume(), task)
}

/// Ring a doorbell. The gpu acts on the ring as soon as it sees the write, so
/// everything written for it is made visible first.
pub fn ring_doorbell<P: Platform>(p: &P, dword_index: u32, val: u64) {
    p.write_barrier();
    p.doorbell_write64(dword_index, val, Barrier(()));
}

pub fn ring_doorbell32<P: Platform>(p: &P, dword_index: u32, val: u32) {
    p.write_barrier();
    p.doorbell_write32(dword_index, val, Barrier(()));
}

/// A register past the bar reads all ones and takes no write, as on a card
/// that has gone.
pub fn rreg32<P: Platform>(p: &P, at: RegAt) -> u32 {
    p.mmio_read32(at)
}

pub fn wreg32<P: Platform>(p: &P, at: RegAt, val: u32) {
    p.mmio_write32(at, val);
}

/// Read a 32-bit GPU register solely to flush prior posted PCIe MMIO writes.
#[inline]
pub fn flush_mmio_read<P: Platform>(p: &P, at: RegAt) {
    core::hint::black_box(rreg32(p, at));
}
