use std::ffi::{CString, c_int, c_ulong, c_void};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{Ordering, fence};
use std::time::{Duration, Instant};
use std::{fmt, ptr, thread};

use stel_core::error::{Error, ErrorKind};
use stel_core::mem::{BLOCK_SIZE, VramAt};
use stel_core::platform::{Bar, Barrier, DmaBuf, LogLevel, Platform, ScratchBuf};
use stel_core::reg::RegAt;
use stel_core::waits::{Wait, Waits};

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
}

struct MappedBar {
    bar: Bar,
    fd_offset: i64,
}

impl MappedBar {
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
        // SAFETY: `dev_fd` is a live VFIO device fd and `info` describes a mappable BAR.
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
            // SAFETY: mmap mapped `len` bytes of the region, until drop.
            bar: unsafe { Bar::new(ptr.cast::<u8>(), len) },
            fd_offset: info.offset as i64,
        })
    }
}

impl Drop for MappedBar {
    fn drop(&mut self) {
        // SAFETY: `self.bar` was mapped by `MappedBar::map` for `self.bar.len()` bytes.
        unsafe { munmap(self.bar.base().cast::<c_void>(), self.bar.len()) };
    }
}

/// The device closes first, then its container and group, then the bars'
/// mappings.
pub struct VfioPlatform {
    dev_fd: OwnedFd,
    container: File,
    _group: File,
    config_offset: i64,
    vram_bar: MappedBar,
    doorbell_bar: MappedBar,
    mmio_bar: MappedBar,
    doorbell_bus_addr: u64,
    next_iova: u64,
    fw_dir: PathBuf,
    verbose: bool,
    pub waits: Waits,
}

impl VfioPlatform {
    pub fn open(group: u32, pci_addr: &str, fw_dir: PathBuf, verbose: bool) -> io::Result<Self> {
        let container = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/vfio/vfio")?;
        // SAFETY: `container` is a live `/dev/vfio/vfio` fd; this ioctl takes no pointer.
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
        // SAFETY: `group_file` is a live VFIO group fd and `status` matches `VFIO_GROUP_GET_STATUS`.
        let rc = unsafe { ioctl(group_file.as_raw_fd(), VFIO_GROUP_GET_STATUS, &mut status) };
        checked_ioctl(rc)?;
        if (status.flags & VFIO_GROUP_FLAGS_VIABLE) == 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("VFIO group {group} is not viable (are all devices bound to vfio-pci?)"),
            ));
        }

        let container_fd = container.as_raw_fd();
        // SAFETY: `group_file` and `container_fd` are live VFIO fds.
        let rc = unsafe {
            ioctl(
                group_file.as_raw_fd(),
                VFIO_GROUP_SET_CONTAINER,
                &container_fd,
            )
        };
        checked_ioctl(rc)?;

        // SAFETY: `container_fd` is a live VFIO container fd.
        let has_v2 = unsafe { ioctl(container_fd, VFIO_CHECK_EXTENSION, VFIO_TYPE1V2_IOMMU) } > 0;
        let iommu_type = if has_v2 {
            VFIO_TYPE1V2_IOMMU
        } else {
            VFIO_TYPE1_IOMMU
        };
        // SAFETY: `container_fd` is a live VFIO container fd.
        let rc = unsafe { ioctl(container_fd, VFIO_SET_IOMMU, iommu_type) };
        checked_ioctl(rc)?;

        let c_pci = CString::new(pci_addr)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid PCI address"))?;
        // SAFETY: `group_file` is a live VFIO group fd and `c_pci` is NUL-terminated.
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
        // SAFETY: the ioctl returned a new descriptor, now owned here.
        let dev = unsafe { OwnedFd::from_raw_fd(dev_fd) };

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
            dev_fd: dev,
            container,
            _group: group_file,
            config_offset: cfg_info.offset as i64,
            vram_bar,
            doorbell_bar,
            mmio_bar,
            doorbell_bus_addr,
            // 256 MiB
            next_iova: 0x1000_0000,
            fw_dir,
            verbose,
            waits: Waits::default(),
        })
    }
}

impl VfioPlatform {
    fn pci_write_bytes<const N: usize>(&self, offset: u16, buf: [u8; N]) -> Result<(), Error> {
        // SAFETY: `buf` holds `N` readable bytes and `dev_fd` is a live VFIO device fd.
        let n = unsafe {
            pwrite(
                self.dev_fd.as_raw_fd(),
                buf.as_ptr().cast::<c_void>(),
                N,
                self.config_offset + offset as i64,
            )
        };
        if n != N as isize {
            return Err(os_error("pci config write (errno)", offset));
        }
        Ok(())
    }
}

impl Platform for VfioPlatform {
    fn pci_read_u16(&self, offset: u16) -> Result<u16, Error> {
        let mut buf = [0u8; 2];
        // SAFETY: `buf` holds 2 writable bytes and `dev_fd` is a live VFIO device fd.
        let n = unsafe {
            pread(
                self.dev_fd.as_raw_fd(),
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
        pread_u32(self.dev_fd.as_raw_fd(), self.config_offset + offset as i64)
            .map_err(|_| os_error("pci config read (errno)", offset))
    }

    fn pci_write_u16(&self, offset: u16, val: u16) -> Result<(), Error> {
        self.pci_write_bytes(offset, val.to_le_bytes())
    }

    fn pci_write_u32(&self, offset: u16, val: u32) -> Result<(), Error> {
        self.pci_write_bytes(offset, val.to_le_bytes())
    }

    fn mmio_read32(&self, at: RegAt) -> u32 {
        self.mmio_bar.bar.read32(u64::from(at.dword()) << 2)
    }

    fn mmio_write32(&self, at: RegAt, val: u32) {
        self.mmio_bar.bar.write32(u64::from(at.dword()) << 2, val)
    }

    fn vram_size(&self) -> u64 {
        self.vram_bar.bar.len() as u64
    }

    fn vram_read32(&self, at: VramAt) -> u32 {
        self.vram_bar.bar.read32(at.offset())
    }

    fn vram_write_dwords(&self, at: VramAt, src: &[u32]) {
        self.vram_bar.bar.write_dwords(at.offset(), src)
    }

    fn vram_read64(&self, at: VramAt) -> u64 {
        self.vram_bar.bar.read64(at.offset())
    }

    fn vram_write64(&self, at: VramAt, val: u64) {
        self.vram_bar.bar.write64(at.offset(), val)
    }

    fn vram_read_bytes(&self, at: VramAt, dst: &mut [u8]) {
        self.vram_bar.bar.read_bytes(at.offset(), dst)
    }

    fn vram_write_bytes(&self, at: VramAt, src: &[u8]) {
        self.vram_bar.bar.write_bytes(at.offset(), src)
    }

    fn vram_zero(&self, at: VramAt, len: usize) {
        self.vram_bar.bar.zero(at.offset(), len)
    }

    fn vram_view(&self, blocks: usize) -> Result<*mut u8, Error> {
        let len = blocks * BLOCK_SIZE as usize;
        // An inaccessible reservation that the blocks are mapped over.
        // SAFETY: anonymous `PROT_NONE` reservation of `len` bytes.
        let base = unsafe { mmap(ptr::null_mut(), len, 0, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0) };
        if base == MAP_FAILED {
            return Err(os_error("reserve a vram view (errno)", len));
        }
        Ok(base.cast())
    }

    fn vram_view_block(&self, view: *mut u8, index: usize, vram_offset: u64) -> Result<(), Error> {
        if !self.vram_bar.bar.spans(vram_offset, BLOCK_SIZE as usize) {
            return Err(ErrorKind::InvalidArgument
                .at(
                    "bar access end",
                    vram_offset,
                    vram_offset.saturating_add(BLOCK_SIZE),
                )
                .want(self.vram_bar.bar.len()));
        }
        let at = view.wrapping_add(index * BLOCK_SIZE as usize);
        // SAFETY: `at` lies inside `view`'s reservation and `vram_offset` is bounds-checked above.
        let got = unsafe {
            mmap(
                at.cast(),
                BLOCK_SIZE as usize,
                PROT_READ | PROT_WRITE,
                MAP_SHARED | MAP_FIXED,
                self.dev_fd.as_raw_fd(),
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
        // SAFETY: `view` came from `vram_view(blocks)` and is unused afterwards.
        unsafe { munmap(view.cast(), blocks * BLOCK_SIZE as usize) };
    }

    fn doorbell_bar_addr(&self) -> u64 {
        self.doorbell_bus_addr
    }

    fn doorbell_bar_size(&self) -> u64 {
        self.doorbell_bar.bar.len() as u64
    }

    fn doorbell_write64(&self, dword_index: u32, val: u64, _after: Barrier) {
        self.doorbell_bar
            .bar
            .write64(u64::from(dword_index) << 2, val);
    }

    fn doorbell_write32(&self, dword_index: u32, val: u32, _after: Barrier) {
        self.doorbell_bar
            .bar
            .write32(u64::from(dword_index) << 2, val);
    }

    fn write_barrier(&self) {
        fence(Ordering::SeqCst);
    }

    fn dma_alloc(&mut self, size: usize, align: usize) -> Result<DmaBuf, Error> {
        let page = 4096usize;
        let alloc_size = size.div_ceil(page).saturating_mul(page).max(page);
        let align_u64 = (align.max(page)) as u64;
        let iova = self.next_iova.div_ceil(align_u64) * align_u64;

        // SAFETY: anonymous private mapping of `alloc_size` bytes.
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
        // SAFETY: `container` is a live VFIO container fd and `map` describes `ptr..ptr+alloc_size`.
        let rc = unsafe { ioctl(self.container.as_raw_fd(), VFIO_IOMMU_MAP_DMA, &map) };
        if rc < 0 {
            let e = ErrorKind::OutOfMemory.at("vfio dma map at iova (errno)", iova, errno());
            // SAFETY: `ptr` was mapped above for `alloc_size` bytes and never handed out.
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
        // SAFETY: `buf` came from `dma_alloc` and is no longer referenced by the device or caller.
        unsafe {
            let _ = ioctl(self.container.as_raw_fd(), VFIO_IOMMU_UNMAP_DMA, &mut unmap);
            munmap(buf.cpu_ptr.cast::<c_void>(), buf.size);
        }
    }

    fn scratch_alloc(&mut self, size: usize) -> Result<ScratchBuf, Error> {
        let page = 4096usize;
        let alloc_size = size.div_ceil(page).saturating_mul(page).max(page);
        // SAFETY: anonymous private mapping of `alloc_size` bytes.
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
            return Err(ErrorKind::OutOfMemory.at("scratch mmap (errno)", alloc_size, errno()));
        }
        // SAFETY: `ptr` owns `alloc_size` bytes until `scratch_free`.
        Ok(unsafe { ScratchBuf::from_raw(ptr.cast::<u8>(), alloc_size) })
    }

    fn scratch_free(&mut self, buf: ScratchBuf) {
        if buf.is_empty() {
            return;
        }
        // SAFETY: `buf` came from `scratch_alloc` via `mmap` with length `buf.len()`.
        unsafe {
            munmap(buf.as_ptr().cast::<c_void>(), buf.len());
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

    fn waited(&self, wait: Wait, us: u32, came: bool) {
        self.waits.note(wait, us, came);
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
                Err(ErrorKind::FirmwareMalformed
                    .at("firmware fits staging", 0u8, total + n)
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
    // SAFETY: `dev_fd` is a live VFIO device fd and `info` matches `VFIO_DEVICE_GET_REGION_INFO`.
    let rc = unsafe { ioctl(dev_fd, VFIO_DEVICE_GET_REGION_INFO, &mut info) };
    checked_ioctl(rc)?;
    Ok(info)
}

fn pread_u32(fd: RawFd, offset: i64) -> io::Result<u32> {
    let mut buf = [0u8; 4];
    // SAFETY: `buf` holds 4 writable bytes and `fd` is a live VFIO device fd.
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
