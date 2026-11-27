use core::fmt;
use core::ptr;

use super::error::{Error, ErrorKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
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
        for i in 0..len {
            // SAFETY: bounds checked above against allocation size.
            unsafe { ptr::write_volatile(self.cpu_ptr.add(offset + i), 0) };
        }
        Ok(())
    }

    /// Mutable byte slice view over the DMA buffer for host firmware loading.
    ///
    /// # Safety
    /// Caller must ensure the GPU is not concurrently accessing `[0..len)`.
    pub unsafe fn as_mut_slice(&mut self, len: usize) -> Result<&mut [u8], Error> {
        self.check_span(0, len)?;
        // SAFETY: caller guarantees exclusive access and bounds are checked.
        Ok(unsafe { core::slice::from_raw_parts_mut(self.cpu_ptr, len) })
    }
}

pub trait Platform {
    fn pci_read_u16(&self, offset: u16) -> Result<u16, Error>;
    fn pci_read_u32(&self, offset: u16) -> Result<u32, Error>;
    fn pci_write_u16(&self, offset: u16, val: u16) -> Result<(), Error>;
    fn pci_write_u32(&self, offset: u16, val: u32) -> Result<(), Error>;

    fn mmio_size(&self) -> usize;
    fn mmio_read32(&self, dword_offset: u32) -> u32;
    fn mmio_write32(&self, dword_offset: u32, val: u32);

    fn vram_size(&self) -> u64;
    fn vram_read32(&self, byte_offset: u64) -> Result<u32, Error>;
    fn vram_write32(&self, byte_offset: u64, val: u32) -> Result<(), Error>;
    fn vram_read64(&self, byte_offset: u64) -> Result<u64, Error>;
    fn vram_write64(&self, byte_offset: u64, val: u64) -> Result<(), Error>;
    fn vram_read_bytes(&self, byte_offset: u64, dst: &mut [u8]) -> Result<(), Error>;
    fn vram_write_bytes(&self, byte_offset: u64, src: &[u8]) -> Result<(), Error>;
    fn vram_zero(&self, byte_offset: u64, len: usize) -> Result<(), Error>;

    /// Reserve one contiguous cpu view of `blocks` 2 MiB vram blocks, to be
    /// filled by `vram_view_block`. Memory the core hands above itself
    /// (allocations and fence words) is read and written through views;
    /// their blocks need not be adjacent in vram.
    fn vram_view(&self, blocks: usize) -> Result<*mut u8, Error>;
    fn vram_view_block(&self, view: *mut u8, index: usize, vram_offset: u64) -> Result<(), Error>;
    fn vram_unview(&self, view: *mut u8, blocks: usize);

    /// Doorbell BAR2 physical/PCI bus address (needed for self-ring aperture).
    fn doorbell_bar_addr(&self) -> u64;
    fn doorbell_bar_size(&self) -> u64;
    /// Write a 64-bit doorbell at `dword_index * 4` in BAR2. Only
    /// `ring_doorbell` can make the `Barrier` this takes, so the core rings
    /// through it and the barrier always comes first.
    fn doorbell_write64(&self, dword_index: u32, val: u64, after: Barrier) -> Result<(), Error>;

    /// Ensure prior volatile writes to VRAM/DMA are visible to the GPU before
    /// a doorbell or MMIO trigger write.
    fn write_barrier(&self);

    fn dma_alloc(&mut self, size: usize, align: usize) -> Result<DmaBuf, Error>;
    fn dma_free(&mut self, buf: DmaBuf);

    fn delay_us(&self, us: u32);
    fn sleep_ms(&self, ms: u32);

    fn load_firmware(&self, name: &str, dst: &mut [u8]) -> Result<usize, Error>;

    fn log(&self, level: LogLevel, args: fmt::Arguments<'_>);
}

/// Proof that `write_barrier` has just run.
pub struct Barrier(());

/// Ring a doorbell. The gpu acts on the ring as soon as it sees the write, so
/// everything written for it is made visible first.
pub fn ring_doorbell<P: Platform>(p: &P, dword_index: u32, val: u64) -> Result<(), Error> {
    p.write_barrier();
    p.doorbell_write64(dword_index, val, Barrier(()))
}

// Indirect MMIO register indices (always at fixed BAR5 offsets 0, 1, 6).
const MM_INDEX: u32 = 0x0000;
const MM_DATA: u32 = 0x0001;
const MM_INDEX_HI: u32 = 0x0006;

/// Read a 32-bit GPU register by dword address, falling back to `MM_INDEX`/`MM_DATA`
/// if it lies past the mapped BAR5 window.
pub fn rreg32<P: Platform>(p: &P, dword_offset: u32) -> u32 {
    let byte_off = (dword_offset as usize).saturating_mul(4);
    if byte_off + 4 <= p.mmio_size() {
        p.mmio_read32(dword_offset)
    } else {
        let byte_addr = (dword_offset as u64) << 2;
        p.mmio_write32(MM_INDEX, byte_addr as u32);
        p.mmio_write32(MM_INDEX_HI, (byte_addr >> 32) as u32);
        p.mmio_read32(MM_DATA)
    }
}

pub fn wreg32<P: Platform>(p: &P, dword_offset: u32, val: u32) {
    let byte_off = (dword_offset as usize).saturating_mul(4);
    if byte_off + 4 <= p.mmio_size() {
        p.mmio_write32(dword_offset, val);
    } else {
        let byte_addr = (dword_offset as u64) << 2;
        p.mmio_write32(MM_INDEX, byte_addr as u32);
        p.mmio_write32(MM_INDEX_HI, (byte_addr >> 32) as u32);
        p.mmio_write32(MM_DATA, val);
    }
}

/// Read a 32-bit GPU register solely to flush prior posted PCIe MMIO writes.
#[inline]
pub fn flush_mmio_read<P: Platform>(p: &P, dword_offset: u32) {
    core::hint::black_box(rreg32(p, dword_offset));
}

#[inline]
pub const fn field_get(val: u32, field: (u32, u32)) -> u32 {
    (val & field.1) >> field.0
}

#[inline]
pub const fn field_set(val: u32, field: (u32, u32), v: u32) -> u32 {
    (val & !field.1) | ((v << field.0) & field.1)
}
