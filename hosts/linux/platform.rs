use core::fmt;
use core::ptr;
use core::sync::atomic::{Ordering, fence};

use kernel::bindings;
use kernel::device::Device;
use kernel::firmware::Firmware;
use kernel::str::CStr;

use super::stel::error::{Error, ErrorKind};
use super::stel::ih::v7_0::IrqIo;
use super::stel::platform::{Barrier, DmaBuf, LogLevel, Platform};
use super::stel::reg::RegAt;

/// Raw views of the card's bars, valid while the card is bound. Plain
/// pointers, so the interrupt half holds its own copy and takes no lock.
#[derive(Clone, Copy)]
pub(crate) struct Bars {
    pub(crate) regs: *mut u8,
    pub(crate) regs_len: usize,
    pub(crate) doorbells: *mut u8,
    pub(crate) doorbells_len: u64,
    pub(crate) doorbells_bus: u64,
    pub(crate) vram: *mut u8,
    pub(crate) vram_len: u64,
}

// SAFETY: the bars are device memory mapped for the card's lifetime; any
// thread may touch them, and the core orders its own accesses.
unsafe impl Send for Bars {}
// SAFETY: as above.
unsafe impl Sync for Bars {}

impl Bars {
    fn vram_at(&self, off: u64, len: usize) -> Result<*mut u8, Error> {
        let fits = off
            .checked_add(len as u64)
            .is_some_and(|end| end <= self.vram_len);
        if !fits {
            return Err(ErrorKind::InvalidArgument
                .at("vram span end", off, off.wrapping_add(len as u64))
                .want(self.vram_len));
        }
        // SAFETY: inside the mapped bar, checked above.
        Ok(unsafe { self.vram.add(off as usize) })
    }

    pub(crate) fn mmio_read32(&self, dword: u32) -> u32 {
        let off = dword as usize * 4;
        if off + 4 > self.regs_len {
            return u32::MAX;
        }
        // SAFETY: inside the register bar.
        unsafe { ptr::read_volatile(self.regs.add(off).cast::<u32>()) }
    }

    pub(crate) fn mmio_write32(&self, dword: u32, val: u32) {
        let off = dword as usize * 4;
        if off + 4 <= self.regs_len {
            // SAFETY: inside the register bar.
            unsafe { ptr::write_volatile(self.regs.add(off).cast::<u32>(), val) }
        }
    }

    pub(crate) fn vram_read32(&self, off: u64) -> Result<u32, Error> {
        // SAFETY: `vram_at` checked the span.
        Ok(unsafe { ptr::read_volatile(self.vram_at(off, 4)?.cast::<u32>()) })
    }

    pub(crate) fn vram_read64(&self, off: u64) -> Result<u64, Error> {
        // SAFETY: `vram_at` checked the span.
        Ok(unsafe { ptr::read_volatile(self.vram_at(off, 8)?.cast::<u64>()) })
    }

    fn doorbell_write64(&self, dword: u32, val: u64) -> Result<(), Error> {
        let off = dword as u64 * 4;
        if off + 8 > self.doorbells_len {
            return Err(ErrorKind::InvalidArgument
                .at("doorbell dword", dword, 0u8)
                .want(self.doorbells_len / 4));
        }
        // SAFETY: inside the doorbell bar.
        unsafe { ptr::write_volatile(self.doorbells.add(off as usize).cast::<u64>(), val) };
        Ok(())
    }
}

impl IrqIo for Bars {
    fn mmio_read32(&self, at: RegAt) -> u32 {
        Bars::mmio_read32(self, at.dword())
    }

    fn mmio_write32(&self, at: RegAt, val: u32) {
        Bars::mmio_write32(self, at.dword(), val)
    }

    fn vram_read32(&self, byte_offset: u64) -> Result<u32, Error> {
        Bars::vram_read32(self, byte_offset)
    }

    fn doorbell_write64(&self, dword_index: u32, val: u64) -> Result<(), Error> {
        // Orders the ring's reads before the rptr doorbell.
        fence(Ordering::SeqCst);
        Bars::doorbell_write64(self, dword_index, val)
    }
}

pub(crate) struct Show<T>(pub(crate) T);

impl<T: fmt::Display> kernel::fmt::Display for Show<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

pub(crate) struct Kp {
    pub(crate) pdev: *mut bindings::pci_dev,
    pub(crate) bars: Bars,
}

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

    fn mmio_size(&self) -> usize {
        self.bars.regs_len
    }

    fn mmio_read32(&self, at: RegAt) -> u32 {
        self.bars.mmio_read32(at.dword())
    }

    fn mmio_write32(&self, at: RegAt, val: u32) {
        self.bars.mmio_write32(at.dword(), val)
    }

    fn vram_size(&self) -> u64 {
        self.bars.vram_len
    }

    fn vram_read32(&self, byte_offset: u64) -> Result<u32, Error> {
        self.bars.vram_read32(byte_offset)
    }

    fn vram_write_dwords(&self, byte_offset: u64, src: &[u32]) -> Result<(), Error> {
        let at = self.bars.vram_at(byte_offset, src.len() * 4)?.cast::<u32>();
        for (i, &dw) in src.iter().enumerate() {
            // SAFETY: `vram_at` checked the span.
            unsafe { ptr::write_volatile(at.add(i), dw) };
        }
        Ok(())
    }

    fn vram_read64(&self, byte_offset: u64) -> Result<u64, Error> {
        self.bars.vram_read64(byte_offset)
    }

    fn vram_write64(&self, byte_offset: u64, val: u64) -> Result<(), Error> {
        let at = self.bars.vram_at(byte_offset, 8)?;
        // SAFETY: `vram_at` checked the span.
        unsafe { ptr::write_volatile(at.cast::<u64>(), val) };
        Ok(())
    }

    fn vram_read_bytes(&self, byte_offset: u64, dst: &mut [u8]) -> Result<(), Error> {
        let at = self.bars.vram_at(byte_offset, dst.len())?;
        for (i, b) in dst.iter_mut().enumerate() {
            // SAFETY: `vram_at` checked the span.
            *b = unsafe { ptr::read_volatile(at.add(i)) };
        }
        Ok(())
    }

    fn vram_write_bytes(&self, byte_offset: u64, src: &[u8]) -> Result<(), Error> {
        let at = self.bars.vram_at(byte_offset, src.len())?;
        for (i, &b) in src.iter().enumerate() {
            // SAFETY: `vram_at` checked the span.
            unsafe { ptr::write_volatile(at.add(i), b) };
        }
        Ok(())
    }

    fn vram_zero(&self, byte_offset: u64, len: usize) -> Result<(), Error> {
        let at = self.bars.vram_at(byte_offset, len)?;
        for i in 0..len / 8 {
            // SAFETY: `vram_at` checked the span.
            unsafe { ptr::write_volatile(at.add(i * 8).cast::<u64>(), 0) };
        }
        for i in len / 8 * 8..len {
            // SAFETY: as above.
            unsafe { ptr::write_volatile(at.add(i), 0) };
        }
        Ok(())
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
        self.bars.doorbells_len
    }

    fn doorbell_write64(&self, dword_index: u32, val: u64, _after: Barrier) -> Result<(), Error> {
        self.bars.doorbell_write64(dword_index, val)
    }

    fn write_barrier(&self) {
        // A full fence (mfence on x86) also drains write-combining buffers.
        fence(Ordering::SeqCst);
    }

    fn dma_alloc(&mut self, size: usize, align: usize) -> Result<DmaBuf, Error> {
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

    fn dma_free(&mut self, buf: DmaBuf) {
        if buf.is_empty() {
            return;
        }
        // SAFETY: `buf` came from `dma_alloc` on this device.
        unsafe {
            bindings::dma_free_attrs(self.dev(), buf.size, buf.cpu_ptr.cast(), buf.device_addr, 0)
        };
    }

    fn delay_us(&self, us: u32) {
        // SAFETY: busy-waiting has no preconditions.
        unsafe { bindings::udelay(us as usize) };
    }

    fn sleep_ms(&self, ms: u32) {
        // SAFETY: the core sleeps only in process context, under the card's mutex.
        unsafe { bindings::msleep(ms) };
    }

    fn load_firmware(&self, name: &str, dst: &mut [u8]) -> Result<usize, Error> {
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

    fn log(&self, level: LogLevel, args: fmt::Arguments<'_>) {
        match level {
            LogLevel::Error => kernel::pr_err!("{}\n", args),
            LogLevel::Warn => kernel::pr_warn!("{}\n", args),
            LogLevel::Info => kernel::pr_info!("{}\n", args),
            LogLevel::Debug => kernel::pr_debug!("{}\n", args),
        }
    }
}
