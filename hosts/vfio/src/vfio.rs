use std::ffi::{CString, c_int, c_ulong, c_void};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{Ordering, fence};
use std::time::{Duration, Instant};
use std::{fmt, ptr, thread};

use stel_core::error::{Error, ErrorKind};
use stel_core::mem::{BLOCK_SIZE, VramAt};
use stel_core::platform::{Barrier, DmaBuf, LogLevel, Platform};
use stel_core::reg::RegAt;

// Linux `_IO(';', 100 + n)` ioctl numbers (all VFIO ioctls use `_IO`, verified in vfio.h).
const VFIO_TYPE: c_ulong = b';' as c_ulong;
const VFIO_BASE: c_ulong = 100;
const fn vfio_io(n: c_ulong) -> c_ulong {
    (VFIO_TYPE << 8) | (VFIO_BASE + n)
}

const VFIO_GET_API_VERSION: c_ulong = vfio_io(0);
const VFIO_CHECK_EXTENSION: c_ulong = vfio_io(1);
const VFIO_SET_IOMMU: c_ulong = vfio_io(2);
const VFIO_GROUP_GET_STATUS: c_ulong = vfio_io(3);
const VFIO_GROUP_SET_CONTAINER: c_ulong = vfio_io(4);
const VFIO_GROUP_GET_DEVICE_FD: c_ulong = vfio_io(6);
const VFIO_DEVICE_GET_REGION_INFO: c_ulong = vfio_io(8);
const VFIO_IOMMU_MAP_DMA: c_ulong = vfio_io(13);
const VFIO_IOMMU_UNMAP_DMA: c_ulong = vfio_io(14);

const VFIO_API_VERSION: c_int = 0;
const VFIO_TYPE1_IOMMU: c_ulong = 1;
const VFIO_TYPE1V2_IOMMU: c_ulong = 3;
const VFIO_GROUP_FLAGS_VIABLE: u32 = 1 << 0;
const VFIO_REGION_INFO_FLAG_MMAP: u32 = 1 << 2;
const VFIO_DMA_MAP_FLAG_READ: u32 = 1 << 0;
const VFIO_DMA_MAP_FLAG_WRITE: u32 = 1 << 1;

const VFIO_PCI_BAR0_REGION_INDEX: u32 = 0;
const VFIO_PCI_BAR2_REGION_INDEX: u32 = 2;
const VFIO_PCI_BAR5_REGION_INDEX: u32 = 5;
const VFIO_PCI_CONFIG_REGION_INDEX: u32 = 7;

const PROT_READ: c_int = 1;
const PROT_WRITE: c_int = 2;
const MAP_SHARED: c_int = 0x01;
const MAP_PRIVATE: c_int = 0x02;
const MAP_FIXED: c_int = 0x10;
const MAP_ANONYMOUS: c_int = 0x20;
const MAP_FAILED: *mut c_void = !0usize as *mut c_void;

#[repr(C)]
struct VfioGroupStatus {
    argsz: u32,
    flags: u32,
}

#[repr(C)]
struct VfioRegionInfo {
    argsz: u32,
    flags: u32,
    index: u32,
    cap_offset: u32,
    size: u64,
    offset: u64,
}

#[repr(C)]
struct VfioIommuType1DmaMap {
    argsz: u32,
    flags: u32,
    vaddr: u64,
    iova: u64,
    size: u64,
}

#[repr(C)]
struct VfioIommuType1DmaUnmap {
    argsz: u32,
    flags: u32,
    iova: u64,
    size: u64,
}

unsafe extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn mmap(
        addr: *mut c_void,
        length: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, length: usize) -> c_int;
    fn pread(fd: c_int, buf: *mut c_void, count: usize, offset: i64) -> isize;
    fn pwrite(fd: c_int, buf: *const c_void, count: usize, offset: i64) -> isize;
    fn close(fd: c_int) -> c_int;
}

struct MappedBar {
    ptr: *mut u8,
    size: usize,
    fd_offset: i64,
}

impl MappedBar {
    /// Where `len` bytes at `offset` are mapped, or nothing past the bar's
    /// end: such an access reads all ones and writes nothing.
    fn at(&self, offset: u64, len: usize) -> Option<*mut u8> {
        let fits = offset
            .checked_add(len as u64)
            .is_some_and(|end| end <= self.size as u64);
        fits.then(|| unsafe { self.ptr.add(offset as usize) })
    }

    fn map(dev_fd: RawFd, info: &VfioRegionInfo) -> io::Result<Self> {
        if info.size == 0 || (info.flags & VFIO_REGION_INFO_FLAG_MMAP) == 0 {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!(
                    "VFIO region {} is not mmap-able (size={})",
                    info.index, info.size
                ),
            ));
        }
        let len = usize::try_from(info.size)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "BAR size overflow"))?;
        let ptr = unsafe {
            mmap(
                ptr::null_mut(),
                len,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                dev_fd,
                info.offset as i64,
            )
        };
        if ptr == MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            ptr: ptr.cast::<u8>(),
            size: len,
            fd_offset: info.offset as i64,
        })
    }
}

impl Drop for MappedBar {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.size > 0 {
            unsafe {
                munmap(self.ptr.cast::<c_void>(), self.size);
            }
        }
    }
}

pub struct VfioPlatform {
    _container: File,
    _group: File,
    dev_fd: RawFd,
    config_offset: i64,
    vram_bar: MappedBar,
    doorbell_bar: MappedBar,
    mmio_bar: MappedBar,
    doorbell_bus_addr: u64,
    next_iova: u64,
    fw_dir: PathBuf,
    verbose: bool,
}

impl VfioPlatform {
    pub fn open(group: u32, pci_addr: &str, fw_dir: PathBuf, verbose: bool) -> io::Result<Self> {
        let container = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/vfio/vfio")?;
        let ver = unsafe { ioctl(container.as_raw_fd(), VFIO_GET_API_VERSION) };
        if ver != VFIO_API_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("unexpected VFIO API version {ver}"),
            ));
        }

        let group_path = format!("/dev/vfio/{group}");
        let group_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&group_path)?;

        let mut status = VfioGroupStatus {
            argsz: std::mem::size_of::<VfioGroupStatus>() as u32,
            flags: 0,
        };
        checked_ioctl(unsafe {
            ioctl(group_file.as_raw_fd(), VFIO_GROUP_GET_STATUS, &mut status)
        })?;
        if (status.flags & VFIO_GROUP_FLAGS_VIABLE) == 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("VFIO group {group} is not viable (are all devices bound to vfio-pci?)"),
            ));
        }

        let container_fd = container.as_raw_fd();
        checked_ioctl(unsafe {
            ioctl(
                group_file.as_raw_fd(),
                VFIO_GROUP_SET_CONTAINER,
                &container_fd,
            )
        })?;

        let iommu_type =
            if unsafe { ioctl(container_fd, VFIO_CHECK_EXTENSION, VFIO_TYPE1V2_IOMMU) } > 0 {
                VFIO_TYPE1V2_IOMMU
            } else {
                VFIO_TYPE1_IOMMU
            };
        checked_ioctl(unsafe { ioctl(container_fd, VFIO_SET_IOMMU, iommu_type) })?;

        let c_pci = CString::new(pci_addr)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid PCI address"))?;
        let dev_fd = unsafe {
            ioctl(
                group_file.as_raw_fd(),
                VFIO_GROUP_GET_DEVICE_FD,
                c_pci.as_ptr(),
            )
        };
        if dev_fd < 0 {
            return Err(io::Error::last_os_error());
        }

        let res = (|| -> io::Result<Self> {
            let cfg_info = region_info(dev_fd, VFIO_PCI_CONFIG_REGION_INDEX)?;
            let bar0_info = region_info(dev_fd, VFIO_PCI_BAR0_REGION_INDEX)?;
            let bar2_info = region_info(dev_fd, VFIO_PCI_BAR2_REGION_INDEX)?;
            let bar5_info = region_info(dev_fd, VFIO_PCI_BAR5_REGION_INDEX)?;

            let vram_bar = MappedBar::map(dev_fd, &bar0_info)?;
            let doorbell_bar = MappedBar::map(dev_fd, &bar2_info)?;
            let mmio_bar = MappedBar::map(dev_fd, &bar5_info)?;

            let bar2_lo = pread_u32(dev_fd, cfg_info.offset as i64 + 0x18)?;
            let bar2_hi = pread_u32(dev_fd, cfg_info.offset as i64 + 0x1c)?;
            let doorbell_bus_addr = ((bar2_lo & !0xf) as u64) | ((bar2_hi as u64) << 32);

            Ok(Self {
                _container: container,
                _group: group_file,
                dev_fd,
                config_offset: cfg_info.offset as i64,
                vram_bar,
                doorbell_bar,
                mmio_bar,
                doorbell_bus_addr,
                // 256 MiB
                next_iova: 0x1000_0000,
                fw_dir,
                verbose,
            })
        })();

        if res.is_err() {
            unsafe {
                close(dev_fd);
            }
        }
        res
    }
}

impl Drop for VfioPlatform {
    fn drop(&mut self) {
        if self.dev_fd >= 0 {
            unsafe {
                close(self.dev_fd);
            }
        }
    }
}

impl Platform for VfioPlatform {
    fn pci_read_u16(&self, offset: u16) -> Result<u16, Error> {
        let mut buf = [0u8; 2];
        let n = unsafe {
            pread(
                self.dev_fd,
                buf.as_mut_ptr().cast::<c_void>(),
                2,
                self.config_offset + offset as i64,
            )
        };
        if n != 2 {
            return Err(os_error("pci config read (errno)", offset));
        }
        Ok(u16::from_le_bytes(buf))
    }

    fn pci_read_u32(&self, offset: u16) -> Result<u32, Error> {
        pread_u32(self.dev_fd, self.config_offset + offset as i64)
            .map_err(|_| os_error("pci config read (errno)", offset))
    }

    fn pci_write_u16(&self, offset: u16, val: u16) -> Result<(), Error> {
        let buf = val.to_le_bytes();
        let n = unsafe {
            pwrite(
                self.dev_fd,
                buf.as_ptr().cast::<c_void>(),
                2,
                self.config_offset + offset as i64,
            )
        };
        if n != 2 {
            return Err(os_error("pci config write (errno)", offset));
        }
        Ok(())
    }

    fn pci_write_u32(&self, offset: u16, val: u32) -> Result<(), Error> {
        let buf = val.to_le_bytes();
        let n = unsafe {
            pwrite(
                self.dev_fd,
                buf.as_ptr().cast::<c_void>(),
                4,
                self.config_offset + offset as i64,
            )
        };
        if n != 4 {
            return Err(os_error("pci config write (errno)", offset));
        }
        Ok(())
    }

    fn mmio_size(&self) -> usize {
        self.mmio_bar.size
    }

    fn mmio_read32(&self, at: RegAt) -> u32 {
        let off = (at.dword() as usize).saturating_mul(4);
        if off + 4 > self.mmio_bar.size {
            return u32::MAX;
        }
        unsafe { ptr::read_volatile(self.mmio_bar.ptr.add(off).cast::<u32>()) }
    }

    fn mmio_write32(&self, at: RegAt, val: u32) {
        let off = (at.dword() as usize).saturating_mul(4);
        if off + 4 <= self.mmio_bar.size {
            unsafe { ptr::write_volatile(self.mmio_bar.ptr.add(off).cast::<u32>(), val) };
        }
    }

    fn vram_size(&self) -> u64 {
        self.vram_bar.size as u64
    }

    fn vram_read32(&self, at: VramAt) -> u32 {
        self.vram_bar
            .at(at.offset(), 4)
            .map_or(u32::MAX, |at| unsafe {
                ptr::read_volatile(at.cast::<u32>())
            })
    }

    fn vram_write_dwords(&self, at: VramAt, src: &[u32]) {
        let Some(at) = self.vram_bar.at(at.offset(), src.len() * 4) else {
            return;
        };
        for (i, &dw) in src.iter().enumerate() {
            unsafe { ptr::write_volatile(at.cast::<u32>().add(i), dw) };
        }
    }

    fn vram_read64(&self, at: VramAt) -> u64 {
        self.vram_bar
            .at(at.offset(), 8)
            .map_or(u64::MAX, |at| unsafe {
                ptr::read_volatile(at.cast::<u64>())
            })
    }

    fn vram_write64(&self, at: VramAt, val: u64) {
        if let Some(at) = self.vram_bar.at(at.offset(), 8) {
            unsafe { ptr::write_volatile(at.cast::<u64>(), val) };
        }
    }

    fn vram_read_bytes(&self, at: VramAt, dst: &mut [u8]) {
        let Some(at) = self.vram_bar.at(at.offset(), dst.len()) else {
            dst.fill(u8::MAX);
            return;
        };
        for (i, slot) in dst.iter_mut().enumerate() {
            *slot = unsafe { ptr::read_volatile(at.add(i)) };
        }
    }

    fn vram_write_bytes(&self, at: VramAt, src: &[u8]) {
        let Some(at) = self.vram_bar.at(at.offset(), src.len()) else {
            return;
        };
        for (i, &b) in src.iter().enumerate() {
            unsafe { ptr::write_volatile(at.add(i), b) };
        }
    }

    fn vram_zero(&self, at: VramAt, len: usize) {
        let Some(at) = self.vram_bar.at(at.offset(), len) else {
            return;
        };
        let mut i = 0usize;
        while i + 8 <= len && (at as usize + i).is_multiple_of(8) {
            unsafe { ptr::write_volatile(at.add(i).cast::<u64>(), 0) };
            i += 8;
        }
        while i < len {
            unsafe { ptr::write_volatile(at.add(i), 0) };
            i += 1;
        }
    }

    fn vram_view(&self, blocks: usize) -> Result<*mut u8, Error> {
        let len = blocks * BLOCK_SIZE as usize;
        // An inaccessible reservation that the blocks are mapped over.
        let base = unsafe { mmap(ptr::null_mut(), len, 0, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0) };
        if base == MAP_FAILED {
            return Err(os_error("reserve a vram view (errno)", len));
        }
        Ok(base.cast())
    }

    fn vram_view_block(&self, view: *mut u8, index: usize, vram_offset: u64) -> Result<(), Error> {
        check_range(vram_offset, BLOCK_SIZE as usize, self.vram_bar.size)?;
        let at = view.wrapping_add(index * BLOCK_SIZE as usize);
        let got = unsafe {
            mmap(
                at.cast(),
                BLOCK_SIZE as usize,
                PROT_READ | PROT_WRITE,
                MAP_SHARED | MAP_FIXED,
                self.dev_fd,
                self.vram_bar.fd_offset + vram_offset as i64,
            )
        };
        if got != at.cast() {
            return Err(os_error(
                "map a vram block into a view (errno)",
                vram_offset,
            ));
        }
        Ok(())
    }

    fn vram_unview(&self, view: *mut u8, blocks: usize) {
        unsafe { munmap(view.cast(), blocks * BLOCK_SIZE as usize) };
    }

    fn doorbell_bar_addr(&self) -> u64 {
        self.doorbell_bus_addr
    }

    fn doorbell_bar_size(&self) -> u64 {
        self.doorbell_bar.size as u64
    }

    fn doorbell_write64(&self, dword_index: u32, val: u64, _after: Barrier) {
        if let Some(at) = self.doorbell_bar.at((dword_index as u64) * 4, 8) {
            unsafe { ptr::write_volatile(at.cast::<u64>(), val) };
        }
    }

    fn write_barrier(&self) {
        fence(Ordering::SeqCst);
    }

    fn dma_alloc(&mut self, size: usize, align: usize) -> Result<DmaBuf, Error> {
        let page = 4096usize;
        let alloc_size = size.div_ceil(page).saturating_mul(page).max(page);
        let align_u64 = (align.max(page)) as u64;
        let iova = self.next_iova.div_ceil(align_u64) * align_u64;

        let ptr = unsafe {
            mmap(
                ptr::null_mut(),
                alloc_size,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if ptr == MAP_FAILED {
            return Err(ErrorKind::OutOfMemory.at("dma mmap (errno)", alloc_size, errno()));
        }

        let map = VfioIommuType1DmaMap {
            argsz: std::mem::size_of::<VfioIommuType1DmaMap>() as u32,
            flags: VFIO_DMA_MAP_FLAG_READ | VFIO_DMA_MAP_FLAG_WRITE,
            vaddr: ptr as u64,
            iova,
            size: alloc_size as u64,
        };
        let rc = unsafe { ioctl(self._container.as_raw_fd(), VFIO_IOMMU_MAP_DMA, &map) };
        if rc < 0 {
            let e = ErrorKind::OutOfMemory.at("vfio dma map at iova (errno)", iova, errno());
            unsafe {
                munmap(ptr, alloc_size);
            }
            return Err(e);
        }

        self.next_iova = iova + alloc_size as u64;
        Ok(DmaBuf {
            cpu_ptr: ptr.cast::<u8>(),
            device_addr: iova,
            size: alloc_size,
        })
    }

    fn dma_free(&mut self, buf: DmaBuf) {
        if buf.is_empty() {
            return;
        }
        let mut unmap = VfioIommuType1DmaUnmap {
            argsz: std::mem::size_of::<VfioIommuType1DmaUnmap>() as u32,
            flags: 0,
            iova: buf.device_addr,
            size: buf.size as u64,
        };
        unsafe {
            let _ = ioctl(
                self._container.as_raw_fd(),
                VFIO_IOMMU_UNMAP_DMA,
                &mut unmap,
            );
            munmap(buf.cpu_ptr.cast::<c_void>(), buf.size);
        }
    }

    fn delay_us(&self, us: u32) {
        if us >= 1000 {
            thread::sleep(Duration::from_micros(us as u64));
        } else {
            let deadline = Instant::now() + Duration::from_micros(us as u64);
            while Instant::now() < deadline {
                std::hint::spin_loop();
            }
        }
    }

    fn sleep_ms(&self, ms: u32) {
        thread::sleep(Duration::from_millis(ms as u64));
    }

    fn load_firmware(&self, name: &str, dst: &mut [u8]) -> Result<usize, Error> {
        load_firmware_from_dir(&self.fw_dir, name, dst)
    }

    fn log(&self, level: LogLevel, args: fmt::Arguments<'_>) {
        if matches!(level, LogLevel::Debug) && !self.verbose {
            return;
        }
        let tag = match level {
            LogLevel::Error => "ERR",
            LogLevel::Warn => "WRN",
            LogLevel::Info => "INF",
            LogLevel::Debug => "DBG",
        };
        eprintln!("[stel {tag}] {args}");
    }
}

pub fn load_firmware_from_dir(fw_dir: &Path, name: &str, dst: &mut [u8]) -> Result<usize, Error> {
    let raw_path = fw_dir.join(name);
    if raw_path.exists() {
        let mut f = File::open(&raw_path).map_err(|_| missing())?;
        return read_all_into(&mut f, dst);
    }

    let zst_path = fw_dir.join(format!("{name}.zst"));
    if !zst_path.exists() {
        return Err(missing());
    }

    // Open the file in Rust first so NixOS symlinks are followed transparently,
    // then hand the file descriptor as stdin to `zstd -dc`.
    let zst_file = File::open(&zst_path).map_err(|_| missing())?;
    let mut child = Command::new("zstd")
        .args(["-dc", "-q"])
        .stdin(Stdio::from(zst_file))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| os_error("spawn zstd (errno)", 0u8))?;

    let mut stdout =
        child
            .stdout
            .take()
            .ok_or(ErrorKind::PlatformIo.at("zstd stdout", 0u8, 0u8))?;
    let read_res = read_all_into(&mut stdout, dst);
    let status = child
        .wait()
        .map_err(|_| os_error("wait zstd (errno)", 0u8))?;
    if !status.success() {
        return Err(ErrorKind::FirmwareMalformed.at(
            "zstd exit status",
            0u8,
            status.code().unwrap_or(-1) as u32,
        ));
    }
    read_res
}

fn read_all_into<R: Read>(reader: &mut R, dst: &mut [u8]) -> Result<usize, Error> {
    let mut total = 0usize;
    loop {
        if total == dst.len() {
            let mut extra = [0u8; 1];
            let n = reader
                .read(&mut extra)
                .map_err(|_| os_error("firmware read (errno)", total))?;
            return if n == 0 {
                Ok(total)
            } else {
                Err(ErrorKind::OutOfMemory
                    .at("firmware larger than staging", 0u8, total + n)
                    .want(dst.len()))
            };
        }
        let n = reader
            .read(&mut dst[total..])
            .map_err(|_| os_error("firmware read (errno)", total))?;
        if n == 0 {
            return Ok(total);
        }
        total += n;
    }
}

fn region_info(dev_fd: RawFd, index: u32) -> io::Result<VfioRegionInfo> {
    let mut info = VfioRegionInfo {
        argsz: std::mem::size_of::<VfioRegionInfo>() as u32,
        flags: 0,
        index,
        cap_offset: 0,
        size: 0,
        offset: 0,
    };
    checked_ioctl(unsafe { ioctl(dev_fd, VFIO_DEVICE_GET_REGION_INFO, &mut info) })?;
    Ok(info)
}

fn pread_u32(fd: RawFd, offset: i64) -> io::Result<u32> {
    let mut buf = [0u8; 4];
    let n = unsafe { pread(fd, buf.as_mut_ptr().cast::<c_void>(), 4, offset) };
    if n != 4 {
        return Err(io::Error::last_os_error());
    }
    Ok(u32::from_le_bytes(buf))
}

fn checked_ioctl(rc: c_int) -> io::Result<c_int> {
    if rc < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(rc)
    }
}

fn check_range(offset: u64, len: usize, bar_size: usize) -> Result<usize, Error> {
    let end = offset.checked_add(len as u64);
    match end {
        Some(end) if end <= bar_size as u64 => Ok(offset as usize),
        _ => Err(ErrorKind::InvalidArgument
            .at("bar access end", offset, offset.saturating_add(len as u64))
            .want(bar_size)),
    }
}

fn errno() -> u32 {
    io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32
}

fn os_error(what: &'static str, at: impl stel_core::error::Word) -> Error {
    ErrorKind::PlatformIo.at(what, at, errno())
}

/// The core logs the firmware's name beside this error.
fn missing() -> Error {
    ErrorKind::FirmwareMissing.at("firmware file", 0u8, 0u8)
}

#[cfg(test)]
mod tests {
    use stel_core::fw::{
        GfxRs64Image, ImuImage, MesImage, PspPackage, RlcImage, SdmaImage, SmcImage,
    };
    use stel_core::fw_defs::{
        PSP_FW_TYPE_PSP_DBG_DRV, PSP_FW_TYPE_PSP_INTF_DRV, PSP_FW_TYPE_PSP_IPKEYMGR_DRV,
        PSP_FW_TYPE_PSP_KDB, PSP_FW_TYPE_PSP_RAS_DRV, PSP_FW_TYPE_PSP_RL, PSP_FW_TYPE_PSP_SOC_DRV,
        PSP_FW_TYPE_PSP_SOS, PSP_FW_TYPE_PSP_SPL, PSP_FW_TYPE_PSP_SYS_DRV, PSP_FW_TYPE_PSP_TOC,
    };
    use stel_core::mes::v12_api_defs::AMDGPU_MES_VERSION_MASK;

    use super::*;

    #[test]
    fn parse_real_rx_9070_xt_firmware_blobs_from_disk() {
        // The blobs the host loads on the card. A machine without them fails here:
        // a test that returned instead would pass having parsed nothing.
        let fw_dir = Path::new("/run/current-system/firmware/amdgpu");
        assert!(fw_dir.exists(), "no firmware at {}", fw_dir.display());
        let mut buf = vec![0u8; 2 * 1024 * 1024];

        // 1. PSP 14.0.3 SOS package: verify EVERY sub-entry starts with AMD's `$PS1`
        // header signature at byte +16 (catches missing `ucode_array_offset_bytes`).
        let n = load_firmware_from_dir(fw_dir, "psp_14_0_3_sos.bin", &mut buf).unwrap();
        let psp = PspPackage::parse(&buf[..n]).unwrap();
        assert_eq!(psp.common.ucode_version, 0x003a_1214);
        for ty in [
            PSP_FW_TYPE_PSP_KDB,
            PSP_FW_TYPE_PSP_SPL,
            PSP_FW_TYPE_PSP_SYS_DRV,
            PSP_FW_TYPE_PSP_SOC_DRV,
            PSP_FW_TYPE_PSP_INTF_DRV,
            PSP_FW_TYPE_PSP_DBG_DRV,
            PSP_FW_TYPE_PSP_RAS_DRV,
            PSP_FW_TYPE_PSP_IPKEYMGR_DRV,
            PSP_FW_TYPE_PSP_SOS,
            PSP_FW_TYPE_PSP_TOC,
            PSP_FW_TYPE_PSP_RL,
        ] {
            let entry = psp
                .entry_bytes(&buf[..n], ty)
                .unwrap()
                .unwrap_or_else(|| panic!("missing PSP entry type {ty}"));
            assert!(entry.len() >= 256, "PSP entry {ty} unexpectedly short");
            assert_eq!(
                &entry[16..20],
                b"$PS1",
                "PSP entry {ty} missing $PS1 signature at +16 (offset bug)"
            );
        }

        let n = load_firmware_from_dir(fw_dir, "smu_14_0_3.bin", &mut buf).unwrap();
        let smu = SmcImage::parse(&buf[..n]).unwrap();
        assert!(!smu.payload.is_empty());

        let n = load_firmware_from_dir(fw_dir, "sdma_7_0_1.bin", &mut buf).unwrap();
        let sdma = SdmaImage::parse(&buf[..n]).unwrap();
        assert!(!sdma.th0.is_empty());

        let n = load_firmware_from_dir(fw_dir, "gc_12_0_1_imu.bin", &mut buf).unwrap();
        let imu = ImuImage::parse(&buf[..n]).unwrap();
        assert!(!imu.iram.is_empty() && !imu.dram.is_empty());

        // 5. GC 12.0.1 RLC v2.2 (must extract all 5 sub-images)
        let n = load_firmware_from_dir(fw_dir, "gc_12_0_1_rlc.bin", &mut buf).unwrap();
        let rlc = RlcImage::parse(&buf[..n]).unwrap();
        assert!(!rlc.rlc_g.is_empty());
        assert!(rlc.gpm.is_some() && rlc.srm.is_some());
        assert!(rlc.iram.is_some() && rlc.dram_boot.is_some());

        for name in ["gc_12_0_1_pfp.bin", "gc_12_0_1_me.bin", "gc_12_0_1_mec.bin"] {
            let n = load_firmware_from_dir(fw_dir, name, &mut buf).unwrap();
            let img = GfxRs64Image::parse(&buf[..n]).unwrap();
            assert!(!img.code.is_empty() && !img.data.is_empty(), "{name}");
            assert_ne!(img.ucode_start_addr, 0, "{name} start addr");
        }

        // 7. GC 12.0.1 unified MES (symlink -> gc_12_0_0_uni_mes.bin.zst)
        let n = load_firmware_from_dir(fw_dir, "gc_12_0_1_uni_mes.bin", &mut buf).unwrap();
        let mes = MesImage::parse(&buf[..n]).unwrap();
        assert_eq!(mes.mes_ucode_version & AMDGPU_MES_VERSION_MASK, 0x97);
        assert!(!mes.code.is_empty() && !mes.data.is_empty());
    }
}
