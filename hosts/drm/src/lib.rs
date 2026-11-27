pub mod uapi;

// The driver's `vk_icd*` exports reach the shared object only if it is linked.
extern crate stel_vk;

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io;
use std::mem::zeroed;
use std::os::fd::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use stel_core::error::{Error, ErrorKind};
use stel_core::iface::{IndirectBuffer, Interface, MAX_QUEUES, Memory, Mode, Queue};
use stel_core::mem::PAGE_SIZE;
use stel_core::props::DeviceProps;
use stel_core::wire::{
    self, Alloc, FlushHdp, Info, Memory as WireMemory, QueueCreate, QueueDestroy, Submit, Wait,
    WireError, WireIb,
};

use crate::uapi::{
    DRM_CLOEXEC, DRM_IOCTL_GEM_CLOSE, DRM_IOCTL_PRIME_FD_TO_HANDLE, DRM_IOCTL_PRIME_HANDLE_TO_FD,
    DRM_IOCTL_VERSION, DRM_RDWR, DrmGemClose, DrmPrimeHandle, DrmVersion, EINTR, EINVAL, EIO,
    MAP_FAILED, MAP_SHARED, PROT_READ, PROT_WRITE, STEL_IOCTL_ALLOC, STEL_IOCTL_FLUSH_HDP,
    STEL_IOCTL_INFO, STEL_IOCTL_MEMORY, STEL_IOCTL_QUEUE_CREATE, STEL_IOCTL_QUEUE_DESTROY,
    STEL_IOCTL_SUBMIT, STEL_IOCTL_WAIT, ioctl_raw, ioctl_retry, mmap, munmap,
};

fn wire_err(what: &'static str, errno: i32, w: &WireError) -> Error {
    if let Some(kind) = w.kind() {
        let mut e = kind.at(what, w.at, w.read);
        if w.has_want != 0 {
            e = e.want(w.want);
        }
        return e;
    }
    let kind = match errno {
        EINVAL => ErrorKind::InvalidArgument,
        uapi::ENOMEM => ErrorKind::OutOfVram,
        uapi::EBUSY => ErrorKind::QueueFull,
        uapi::ENODEV => ErrorKind::Lost,
        _ => ErrorKind::PlatformIo,
    };
    kind.at(what, 0u8, errno as u32)
}

fn os_err(what: &'static str, err: &io::Error) -> Error {
    ErrorKind::PlatformIo.at(what, 0u8, err.raw_os_error().unwrap_or(EIO) as u32)
}

pub fn probe_version(fd: RawFd) -> Result<(String, i32, i32), i32> {
    let mut name_buf = [0u8; 32];
    let mut ver = DrmVersion {
        version_major: 0,
        version_minor: 0,
        version_patchlevel: 0,
        name_len: name_buf.len(),
        name: name_buf.as_mut_ptr().cast(),
        date_len: 0,
        date: null_mut(),
        desc_len: 0,
        desc: null_mut(),
    };
    // SAFETY: `ver` matches `DRM_IOCTL_VERSION` and `name_buf` is writable.
    unsafe { ioctl_retry(fd, DRM_IOCTL_VERSION, &mut ver) }?;
    let len = ver.name_len.min(name_buf.len());
    let name = String::from_utf8_lossy(&name_buf[..len]).into_owned();
    Ok((name, ver.version_major, ver.version_minor))
}

pub struct DrmCard {
    file: File,
    props: DeviceProps,
    fence_maps: [Option<*mut c_void>; MAX_QUEUES],
}

// SAFETY: the fd and mmap'd device memory views are valid from any thread;
// callers (like `stel-vk`) serialize `&mut self` calls.
unsafe impl Send for DrmCard {}

fn candidate_nodes() -> Vec<PathBuf> {
    let mut render = Vec::new();
    let mut cards = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/dev/dri") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(s) = name.to_str() else { continue };
            if s.starts_with("renderD") {
                render.push(entry.path());
            } else if s.starts_with("card") {
                cards.push(entry.path());
            }
        }
    }
    render.sort();
    cards.sort();
    render.into_iter().chain(cards).collect()
}

impl DrmCard {
    pub fn open_path(path: &Path) -> Result<Self, Error> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| os_err("open drm device", &e))?;
        let fd = file.as_raw_fd();
        let (name, major, minor) = probe_version(fd)
            .map_err(|e| ErrorKind::PlatformIo.at("drm version", 0u8, e as u32))?;
        if name != "stel" {
            return Err(ErrorKind::UnsupportedHardware.at("drm driver name", 0u8, 0u8));
        }
        if major != wire::ABI_MAJOR || minor < wire::ABI_MINOR {
            return Err(ErrorKind::UnsupportedHardware
                .at("stel drm abi version", major as u32, minor as u32)
                .want(wire::ABI_MAJOR as u32));
        }

        let mut props = DeviceProps::new();
        // SAFETY: all-zero `Info` has unfilled outputs/padding zero as required.
        let mut info: Info = unsafe { zeroed() };
        info.props_bytes = size_of::<DeviceProps>() as u32;
        info.props = (&raw mut props) as u64;
        // SAFETY: `info` matches `STEL_IOCTL_INFO` and `props` is writable.
        if let Err(e) = unsafe { ioctl_retry(fd, STEL_IOCTL_INFO, &mut info) } {
            return Err(wire_err("stel info", e, &info.err));
        }
        if info.props_bytes as usize != size_of::<DeviceProps>() {
            return Err(ErrorKind::UnsupportedHardware
                .at("props bytes", 0u8, info.props_bytes)
                .want(size_of::<DeviceProps>()));
        }

        Ok(Self {
            file,
            props,
            fence_maps: [None; MAX_QUEUES],
        })
    }

    /// Open the `stel` DRM device named by `STEL_DRM_NODE`, or the first
    /// `/dev/dri/renderD*` (falling back to `/dev/dri/card*`) driven by `stel`.
    pub fn open() -> Result<Self, Error> {
        if let Ok(path) = std::env::var("STEL_DRM_NODE") {
            return Self::open_path(Path::new(&path));
        }
        for path in candidate_nodes() {
            if let Ok(card) = Self::open_path(&path) {
                return Ok(card);
            }
        }
        Err(ErrorKind::FirmwareMissing.at("stel drm device node", 0u8, 0u8))
    }

    pub fn raw_fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }

    /// Allocate VRAM with explicit `wire::Alloc::flags` (e.g. `ALLOC_CONTIGUOUS`).
    pub fn alloc_flags(&mut self, bytes: u64, flags: u32) -> Result<Memory, Error> {
        // SAFETY: zeroed record satisfies unfilled-field checks.
        let mut req: Alloc = unsafe { zeroed() };
        req.bytes = bytes;
        req.flags = flags;
        // SAFETY: `req` matches `STEL_IOCTL_ALLOC`.
        if let Err(e) = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_ALLOC, &mut req) } {
            return Err(wire_err("stel alloc", e, &req.err));
        }
        let out = req.out;
        let cpu = self.mmap_bo(out.bytes, out.map_offset).inspect_err(|_| {
            let _ = self.gem_close(out.handle);
        })?;
        Ok(Memory {
            va: out.va,
            bytes: out.bytes,
            cpu,
            handle: u64::from(out.handle),
        })
    }

    /// Always invoke `STEL_WAIT` without consulting the user-space fence word first.
    pub fn wait_ioctl(
        &mut self,
        queue: &Queue,
        value: u64,
        timeout_ns: u64,
    ) -> Result<bool, Error> {
        let start = Instant::now();
        let limit = Duration::from_nanos(timeout_ns);
        loop {
            let rem_ns = if timeout_ns == u64::MAX {
                u64::MAX
            } else {
                limit
                    .checked_sub(start.elapsed())
                    .map_or(0, |d| d.as_nanos().min(u64::MAX as u128) as u64)
            };
            // SAFETY: zeroed record satisfies unfilled-field checks.
            let mut req: Wait = unsafe { zeroed() };
            req.id = queue.id;
            req.value = value;
            req.timeout_ns = rem_ns;
            // SAFETY: `req` matches `STEL_IOCTL_WAIT`.
            match unsafe { ioctl_raw(self.raw_fd(), STEL_IOCTL_WAIT, &mut req) } {
                Ok(()) => return Ok(req.reached != 0),
                Err(EINTR) => {
                    if timeout_ns != u64::MAX && rem_ns == 0 {
                        return Ok(false);
                    }
                    continue;
                }
                Err(e) => return Err(wire_err("stel wait", e, &req.err)),
            }
        }
    }

    fn mmap_bo(&self, bytes: u64, map_offset: u64) -> Result<*mut u8, Error> {
        let len = usize::try_from(bytes)
            .map_err(|_| ErrorKind::OutOfMemory.at("mmap length", bytes, 0u8))?;
        let off = i64::try_from(map_offset)
            .map_err(|_| ErrorKind::InvalidArgument.at("mmap offset", map_offset, 0u8))?;
        // SAFETY: mapping a valid DRM GEM mmap offset on our open fd.
        let ptr = unsafe {
            mmap(
                null_mut(),
                len,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                self.raw_fd(),
                off,
            )
        };
        if ptr == MAP_FAILED {
            return Err(os_err("mmap bo", &io::Error::last_os_error()));
        }
        Ok(ptr.cast())
    }

    fn gem_close(&self, handle: u32) -> Result<(), Error> {
        let mut req = DrmGemClose { handle, pad: 0 };
        // SAFETY: `req` matches `DRM_IOCTL_GEM_CLOSE`.
        unsafe { ioctl_retry(self.raw_fd(), DRM_IOCTL_GEM_CLOSE, &mut req) }
            .map_err(|e| ErrorKind::PlatformIo.at("drm gem close", handle, e as u32))
    }
}

impl Drop for DrmCard {
    fn drop(&mut self) {
        for slot in &mut self.fence_maps {
            if let Some(ptr) = slot.take() {
                // SAFETY: `ptr` was mapped for `PAGE_SIZE` bytes in `create_queue`.
                unsafe { munmap(ptr, PAGE_SIZE as usize) };
            }
        }
    }
}

impl Interface for DrmCard {
    fn props(&self) -> &DeviceProps {
        &self.props
    }

    fn free_vram(&self) -> u64 {
        // SAFETY: zeroed `Info` with `props = 0, props_bytes = 0` queries `free_vram` only.
        let mut info: Info = unsafe { zeroed() };
        // SAFETY: `info` matches `STEL_IOCTL_INFO`.
        if unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_INFO, &mut info) }.is_ok() {
            info.free_vram
        } else {
            0
        }
    }

    fn alloc(&mut self, bytes: u64) -> Result<Memory, Error> {
        self.alloc_flags(bytes, 0)
    }

    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        if !mem.cpu.is_null() && mem.bytes > 0 {
            // SAFETY: `mem.cpu` was mapped with length `mem.bytes` in `alloc`/`accept`.
            unsafe { munmap(mem.cpu.cast(), mem.bytes as usize) };
        }
        self.gem_close(mem.handle as u32)
    }

    fn share(&mut self, mem: &Memory) -> Result<u64, Error> {
        let mut req = DrmPrimeHandle {
            handle: mem.handle as u32,
            flags: DRM_CLOEXEC | DRM_RDWR,
            fd: 0,
        };
        // SAFETY: `req` matches `DRM_IOCTL_PRIME_HANDLE_TO_FD`.
        unsafe { ioctl_retry(self.raw_fd(), DRM_IOCTL_PRIME_HANDLE_TO_FD, &mut req) }
            .map_err(|e| ErrorKind::PlatformIo.at("prime handle to fd", mem.handle, e as u32))?;
        Ok(req.fd as u64)
    }

    fn accept(&mut self, name: u64) -> Result<Memory, Error> {
        let mut prime = DrmPrimeHandle {
            handle: 0,
            flags: 0,
            fd: name as i32,
        };
        // SAFETY: `prime` matches `DRM_IOCTL_PRIME_FD_TO_HANDLE`.
        unsafe { ioctl_retry(self.raw_fd(), DRM_IOCTL_PRIME_FD_TO_HANDLE, &mut prime) }
            .map_err(|e| ErrorKind::PlatformIo.at("prime fd to handle", name, e as u32))?;

        // SAFETY: zeroed record with only `at.handle` filled.
        let mut mem: WireMemory = unsafe { zeroed() };
        mem.at.handle = prime.handle;
        // SAFETY: `mem` matches `STEL_IOCTL_MEMORY`.
        if let Err(e) = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_MEMORY, &mut mem) } {
            let _ = self.gem_close(prime.handle);
            return Err(wire_err("stel memory", e, &mem.err));
        }
        let at = mem.at;
        let cpu = self.mmap_bo(at.bytes, at.map_offset).inspect_err(|_| {
            let _ = self.gem_close(prime.handle);
        })?;
        Ok(Memory {
            va: at.va,
            bytes: at.bytes,
            cpu,
            handle: u64::from(at.handle),
        })
    }

    fn create_queue(&mut self) -> Result<Queue, Error> {
        // SAFETY: zeroed record satisfies unfilled-field checks.
        let mut req: QueueCreate = unsafe { zeroed() };
        // SAFETY: `req` matches `STEL_IOCTL_QUEUE_CREATE`.
        if let Err(e) = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_QUEUE_CREATE, &mut req) } {
            return Err(wire_err("stel queue create", e, &req.err));
        }
        let off = i64::try_from(req.fence_offset).map_err(|_| {
            let _ = self.destroy_queue_id(req.id);
            ErrorKind::InvalidArgument.at("fence mmap offset", req.fence_offset, 0u8)
        })?;
        // SAFETY: mapping the 4 KiB read-only fence page returned by `QUEUE_CREATE`.
        let ptr = unsafe {
            mmap(
                null_mut(),
                PAGE_SIZE as usize,
                PROT_READ,
                MAP_SHARED,
                self.raw_fd(),
                off,
            )
        };
        if ptr == MAP_FAILED {
            let err = io::Error::last_os_error();
            let _ = self.destroy_queue_id(req.id);
            return Err(os_err("mmap fence page", &err));
        }
        let slot = req.id as usize;
        if slot < MAX_QUEUES {
            self.fence_maps[slot] = Some(ptr);
        }
        // SAFETY: `ptr` is a live, page-aligned, readable 4 KiB mapping holding the
        // 64-bit fence word at offset 0 until `destroy_queue` or `Drop`.
        Ok(unsafe { Queue::from_raw(req.id, ptr.cast::<u64>()) })
    }

    fn destroy_queue(&mut self, queue: Queue) -> Result<(), Error> {
        if let Some(slot) = self.fence_maps.get_mut(queue.id as usize)
            && let Some(ptr) = slot.take()
        {
            // SAFETY: `ptr` was mapped for `PAGE_SIZE` bytes in `create_queue`.
            unsafe { munmap(ptr, PAGE_SIZE as usize) };
        }
        self.destroy_queue_id(queue.id)
    }

    fn submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        let mut stack = [WireIb {
            va: 0,
            dwords: 0,
            pad: 0,
        }; 16];
        let mut heap = Vec::new();
        let slice: &[WireIb] = if ibs.len() <= stack.len() {
            for (dst, src) in stack.iter_mut().zip(ibs) {
                dst.va = src.va;
                dst.dwords = src.dwords;
                dst.pad = 0;
            }
            &stack[..ibs.len()]
        } else {
            heap.reserve(ibs.len());
            for src in ibs {
                heap.push(WireIb {
                    va: src.va,
                    dwords: src.dwords,
                    pad: 0,
                });
            }
            &heap
        };

        // SAFETY: zeroed record satisfies unfilled-field checks.
        let mut req: Submit = unsafe { zeroed() };
        req.id = queue.id;
        req.count = slice.len() as u32;
        req.ibs = if slice.is_empty() {
            0
        } else {
            slice.as_ptr() as u64
        };
        // SAFETY: `req` matches `STEL_IOCTL_SUBMIT` and `slice` stays live across the call.
        if let Err(e) = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_SUBMIT, &mut req) } {
            return Err(wire_err("stel submit", e, &req.err));
        }
        Ok(req.seq)
    }

    fn wait(&mut self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        if queue.completed() >= value {
            return Ok(true);
        }
        self.wait_ioctl(queue, value, timeout_ns)
    }

    fn flush_hdp(&mut self) -> Result<(), Error> {
        // SAFETY: zeroed record satisfies unfilled-field checks.
        let mut req: FlushHdp = unsafe { zeroed() };
        // SAFETY: `req` matches `STEL_IOCTL_FLUSH_HDP`.
        if let Err(e) = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_FLUSH_HDP, &mut req) } {
            return Err(wire_err("stel flush hdp", e, &req.err));
        }
        Ok(())
    }

    fn mode(&self) -> Option<Mode> {
        None
    }

    fn flip(&mut self, va: u64) -> Result<(), Error> {
        Err(ErrorKind::Unsupported.at("flip", va, 0u8))
    }
}

impl DrmCard {
    fn destroy_queue_id(&self, id: u32) -> Result<(), Error> {
        // SAFETY: zeroed record satisfies unfilled-field checks.
        let mut req: QueueDestroy = unsafe { zeroed() };
        req.id = id;
        // SAFETY: `req` matches `STEL_IOCTL_QUEUE_DESTROY`.
        if let Err(e) = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_QUEUE_DESTROY, &mut req) } {
            return Err(wire_err("stel queue destroy", e, &req.err));
        }
        Ok(())
    }
}

#[unsafe(no_mangle)]
pub fn stel_open_card() -> Result<Box<dyn Interface + Send>, Error> {
    let card = DrmCard::open()?;
    Ok(Box::new(card))
}

pub fn find_stel_node() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("STEL_DRM_NODE") {
        return Some(PathBuf::from(path));
    }
    for p in candidate_nodes() {
        if let Ok(f) = OpenOptions::new().read(true).write(true).open(&p)
            && let Ok((name, _, _)) = probe_version(f.as_raw_fd())
            && name == "stel"
        {
            return Some(p);
        }
    }
    None
}
