use core::alloc::Layout;
use core::fmt;
use core::ptr::NonNull;
use core::sync::atomic::{Ordering, fence};

use kernel::alloc::allocator::Vmalloc;
use kernel::alloc::flags::GFP_KERNEL;
use kernel::alloc::{Allocator, NumaNode};
use kernel::bindings;
use kernel::device::Device;
use kernel::firmware::Firmware;
use kernel::str::{CStr, CStrExt};
use kernel::time::Delta;
use kernel::time::delay::fsleep;
use kernel::types::Opaque;

use super::stel::error::{Error, ErrorKind};
use super::stel::ih::v7_0::IrqIo;
use super::stel::mem::VramAt;
use super::stel::platform::{Bar, Barrier, DmaBuf, Driver, LogLevel, Platform, ScratchBuf};
use super::stel::reg::RegAt;
use super::stel::ledger::Ledger;
use super::stel::step::{Resume, Until};
use super::stel::sync::RawLock;
use super::card::{
    DrmDevice, stel_glue_changed, stel_glue_changes, stel_glue_rest, stel_glue_schedule_reset,
};

/// A kernel mutex, made where it stays. Parts and turn queues are all
/// leaves, so lockdep can check them as one class.
pub(crate) struct KLock(Opaque<bindings::mutex>);

// SAFETY: a `struct mutex` is locked and unlocked from any thread.
unsafe impl Send for KLock {}
// SAFETY: as above.
unsafe impl Sync for KLock {}

// SAFETY: a kernel mutex has one holder, from `mutex_lock` returning to
// `mutex_unlock`.
unsafe impl RawLock for KLock {
    unsafe fn make(at: *mut Self) {
        let class = kernel::static_lock_class!();
        // SAFETY: the caller's: `at` is writable, and where the mutex stays.
        unsafe {
            bindings::__mutex_init(at.cast(), c"stel part".as_char_ptr(), class.as_ptr());
        }
    }

    fn locked<U>(&self, f: impl FnOnce() -> U) -> U {
        // SAFETY: `make` initialized the mutex, and it has not moved.
        unsafe { bindings::mutex_lock(self.0.get()) };
        let out = f();
        // SAFETY: this thread took it above.
        unsafe { bindings::mutex_unlock(self.0.get()) };
        out
    }
}

/// The card's bars, mapped while the card is bound. Plain views, so the
/// interrupt half holds its own copy and takes no lock.
#[derive(Clone, Copy)]
pub(crate) struct Bars {
    pub(crate) regs: Bar,
    pub(crate) doorbells: Bar,
    pub(crate) doorbells_bus: u64,
    pub(crate) vram: Bar,
}

// SAFETY: the bars are device memory mapped for the card's lifetime; any
// thread may touch them, and the core orders its own accesses.
unsafe impl Send for Bars {}
// SAFETY: as above.
unsafe impl Sync for Bars {}

impl IrqIo for Bars {
    fn mmio_read32(&self, at: RegAt) -> u32 {
        self.regs.read32(dword(at.dword()))
    }

    fn mmio_write32(&self, at: RegAt, val: u32) {
        self.regs.write32(dword(at.dword()), val)
    }

    fn vram_read32(&self, at: VramAt) -> u32 {
        self.vram.read32(at.offset())
    }

    fn doorbell_write64(&self, dword_index: u32, val: u64) {
        // Orders the ring's reads before the rptr doorbell.
        fence(Ordering::SeqCst);
        self.doorbells.write64(dword(dword_index), val);
    }
}

/// Where dword `index` of a bar is.
fn dword(index: u32) -> u64 {
    u64::from(index) << 2
}

pub(crate) struct Show<T>(pub(crate) T);

impl<T: fmt::Display> kernel::fmt::Display for Show<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// The kernel as the core's platform, for one task: each entry makes its
/// own, so the time its task asks to rest until is its own too.
pub(crate) struct Kp {
    pub(crate) pdev: *mut bindings::pci_dev,
    pub(crate) drm: *mut DrmDevice,
    pub(crate) bars: Bars,
    pub(crate) ledger: *const Ledger,
    pub(crate) resume: Resume,
}

/// A late wake can cost more than a short MES command.
const SPIN_US: u32 = 64;

// SAFETY: the pci device outlives the card, and every call into it here is
// one the kernel allows from any thread.
unsafe impl Send for Kp {}

impl Kp {
    fn dev(&self) -> *mut bindings::device {
        // SAFETY: `pdev` is the bound pci device.
        unsafe { &raw mut (*self.pdev).dev }
    }

    fn io(what: &'static str, at: u16, ret: i32) -> Result<(), Error> {
        if ret == 0 {
            return Ok(());
        }
        Err(ErrorKind::PlatformIo.at(what, at, ret as u32))
    }
}

struct FwPath {
    buf: [u8; 80],
}

impl FwPath {
    fn new(name: &str) -> Result<Self, Error> {
        const DIR: &[u8] = b"amdgpu/";
        let mut buf = [0u8; 80];
        let end = DIR.len() + name.len();
        if end >= buf.len() || name.as_bytes().contains(&0) {
            return Err(ErrorKind::InvalidArgument.at("firmware name bytes", 0u8, name.len()));
        }
        buf[..DIR.len()].copy_from_slice(DIR);
        buf[DIR.len()..end].copy_from_slice(name.as_bytes());
        Ok(Self { buf })
    }

    fn cstr(&self) -> Result<&CStr, Error> {
        let len = self.buf.iter().position(|&b| b == 0).unwrap_or(0);
        CStr::from_bytes_with_nul(&self.buf[..=len])
            .map_err(|_| ErrorKind::InvalidArgument.at("firmware name nul", 0u8, len))
    }
}

impl Platform for Kp {
    fn pci_read_u16(&self, offset: u16) -> Result<u16, Error> {
        let mut v = 0u16;
        // SAFETY: `pdev` is the bound pci device; `v` is writable.
        let r = unsafe { bindings::pci_read_config_word(self.pdev, offset.into(), &mut v) };
        Self::io("pci config read", offset, r).map(|_| v)
    }

    fn pci_read_u32(&self, offset: u16) -> Result<u32, Error> {
        let mut v = 0u32;
        // SAFETY: as above.
        let r = unsafe { bindings::pci_read_config_dword(self.pdev, offset.into(), &mut v) };
        Self::io("pci config read", offset, r).map(|_| v)
    }

    fn pci_write_u16(&self, offset: u16, val: u16) -> Result<(), Error> {
        // SAFETY: `pdev` is the bound pci device.
        let r = unsafe { bindings::pci_write_config_word(self.pdev, offset.into(), val) };
        Self::io("pci config write", offset, r)
    }

    fn pci_write_u32(&self, offset: u16, val: u32) -> Result<(), Error> {
        // SAFETY: as above.
        let r = unsafe { bindings::pci_write_config_dword(self.pdev, offset.into(), val) };
        Self::io("pci config write", offset, r)
    }

    fn mmio_read32(&self, at: RegAt) -> u32 {
        IrqIo::mmio_read32(&self.bars, at)
    }

    fn mmio_write32(&self, at: RegAt, val: u32) {
        IrqIo::mmio_write32(&self.bars, at, val)
    }

    fn vram_size(&self) -> u64 {
        self.bars.vram.len() as u64
    }

    fn vram_read32(&self, at: VramAt) -> u32 {
        self.bars.vram.read32(at.offset())
    }

    fn vram_write_dwords(&self, at: VramAt, src: &[u32]) {
        self.bars.vram.write_dwords(at.offset(), src)
    }

    fn vram_read64(&self, at: VramAt) -> u64 {
        self.bars.vram.read64(at.offset())
    }

    fn vram_write64(&self, at: VramAt, val: u64) {
        self.bars.vram.write64(at.offset(), val)
    }

    fn vram_read_bytes(&self, at: VramAt, dst: &mut [u8]) {
        self.bars.vram.read_bytes(at.offset(), dst)
    }

    fn vram_write_bytes(&self, at: VramAt, src: &[u8]) {
        self.bars.vram.write_bytes(at.offset(), src)
    }

    fn vram_zero(&self, at: VramAt, len: usize) {
        self.bars.vram.zero(at.offset(), len)
    }

    // A process's view of its memory is what the device file's mmap
    // handler builds; the core never needs a view of its own here.
    fn vram_view(&self, blocks: usize) -> Result<*mut u8, Error> {
        Err(ErrorKind::Unsupported.at("vram view in the kernel", 0u8, blocks))
    }

    fn vram_view_block(&self, _view: *mut u8, index: usize, vram_offset: u64) -> Result<(), Error> {
        Err(ErrorKind::Unsupported.at("vram view in the kernel", vram_offset, index))
    }

    fn vram_unview(&self, _view: *mut u8, _blocks: usize) {}

    fn doorbell_bar_addr(&self) -> u64 {
        self.bars.doorbells_bus
    }

    fn doorbell_bar_size(&self) -> u64 {
        self.bars.doorbells.len() as u64
    }

    fn doorbell_write64(&self, dword_index: u32, val: u64, _after: Barrier) {
        self.bars.doorbells.write64(dword(dword_index), val);
    }

    fn doorbell_write32(&self, dword_index: u32, val: u32, _after: Barrier) {
        self.bars.doorbells.write32(dword(dword_index), val);
    }

    fn write_barrier(&self) {
        // A full fence (mfence on x86) also drains write-combining buffers.
        fence(Ordering::SeqCst);
    }

    async fn dma_alloc(&self, size: usize, align: usize) -> Result<DmaBuf, Error> {
        let mut handle: bindings::dma_addr_t = 0;
        // SAFETY: the device is bound and its dma mask set by glue.c.
        let cpu = unsafe {
            bindings::dma_alloc_attrs(self.dev(), size, &mut handle, bindings::GFP_KERNEL, 0)
        };
        if cpu.is_null() {
            return Err(ErrorKind::OutOfMemory.at("dma allocation", 0u8, size));
        }
        let buf = DmaBuf {
            cpu_ptr: cpu.cast(),
            device_addr: handle,
            size,
        };
        if align != 0 && handle % align as u64 != 0 {
            self.dma_free(buf);
            return Err(ErrorKind::OutOfMemory
                .at("dma allocation alignment", handle, 0u8)
                .want(align));
        }
        Ok(buf)
    }

    fn dma_free(&self, buf: DmaBuf) {
        if buf.is_empty() {
            return;
        }
        // SAFETY: `buf` came from `dma_alloc` on this device.
        unsafe {
            bindings::dma_free_attrs(self.dev(), buf.size, buf.cpu_ptr.cast(), buf.device_addr, 0)
        };
    }

    async fn scratch_alloc(&self, size: usize) -> Result<ScratchBuf, Error> {
        let layout = Layout::from_size_align(size, 1)
            .map_err(|_| ErrorKind::InvalidArgument.at("scratch layout", 0u8, size))?;
        let slice = Vmalloc::alloc(layout, GFP_KERNEL, NumaNode::NO_NODE)
            .map_err(|_| ErrorKind::OutOfMemory.at("scratch allocation", 0u8, size))?;
        // SAFETY: `Vmalloc::alloc` returned `size` bytes of uniquely owned memory.
        Ok(unsafe { ScratchBuf::from_raw(slice.as_ptr().cast::<u8>(), size) })
    }

    fn scratch_free(&self, buf: ScratchBuf) {
        let Some(ptr) = NonNull::new(buf.as_ptr()) else {
            return;
        };
        let Ok(layout) = Layout::from_size_align(buf.len(), 1) else {
            return;
        };
        // SAFETY: `ptr` came from `Vmalloc::alloc` with `layout` in `scratch_alloc`.
        unsafe { Vmalloc::free(ptr, layout) };
    }

    fn now_us(&self) -> u64 {
        self.now_ns() / 1000
    }

    fn now_ns(&self) -> u64 {
        // SAFETY: reads a clock; callable from any context.
        unsafe { bindings::ktime_get_mono_fast_ns() }
    }

    async fn load_firmware(&self, name: &str, dst: &mut [u8]) -> Result<usize, Error> {
        let path = FwPath::new(name)?;
        // SAFETY: `pdev` is bound, so its device is live.
        let dev = unsafe { Device::from_raw(self.dev()) };
        // The loader finds `.bin.zst` and decompresses it.
        let fw = Firmware::request(path.cstr()?, dev)
            .map_err(|_| ErrorKind::FirmwareMissing.at("request_firmware", 0u8, 0u8))?;
        let data = fw.data();
        let room = dst.len();
        let slot = dst.get_mut(..data.len()).ok_or(
            ErrorKind::FirmwareMalformed
                .at("firmware fits staging", 0u8, data.len())
                .want(room),
        )?;
        slot.copy_from_slice(data);
        Ok(data.len())
    }

    fn ledger(&self) -> &Ledger {
        // SAFETY: the card, which holds the ledger, outlives its platform.
        unsafe { &*self.ledger }
    }

    fn resume(&self) -> &Resume {
        &self.resume
    }

    fn changed(&self, key: usize) {
        // SAFETY: as in `wait`. The key is never dereferenced.
        unsafe { stel_glue_changed(self.drm, key) };
    }

    fn ended(&self) {
        // SAFETY: as in `wait`.
        unsafe { stel_glue_schedule_reset(self.drm) };
    }

    fn log(&self, level: LogLevel, args: fmt::Arguments<'_>) {
        match level {
            LogLevel::Error => kernel::pr_err!("{}\n", args),
            LogLevel::Warn => kernel::pr_warn!("{}\n", args),
            LogLevel::Info => kernel::pr_info!("{}\n", args),
            LogLevel::Debug => kernel::pr_debug!("{}\n", args),
        }
    }
}

impl Driver for Kp {
    fn wait(&self, until: Until, seen: u64) {
        let at = match until {
            Until::Turn(key) => {
                // SAFETY: `drm` outlives every task. The key is never dereferenced.
                unsafe { stel_glue_rest(self.drm, key, seen) };
                return;
            }
            Until::Time(at) => at,
        };
        let left = u32::try_from(at.saturating_sub(self.now_us())).unwrap_or(u32::MAX);
        if left == 0 {
            return;
        }
        if left < SPIN_US {
            // SAFETY: busy-waiting has no preconditions.
            unsafe { bindings::udelay(left as usize) };
        } else {
            fsleep(Delta::from_micros(left.into()));
        }
    }

    fn changes(&self) -> u64 {
        // SAFETY: as in `wait`.
        unsafe { stel_glue_changes(self.drm) }
    }
}
