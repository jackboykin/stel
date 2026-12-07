pub mod uapi;

// The driver's `vk_icd*` exports reach the shared object only if it is linked.
extern crate stel_vk;

use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io;
use std::mem::zeroed;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use stel_core::error::{Error, ErrorKind};
use stel_core::iface::{
    Blocks, DrmNodes, Engine, IndirectBuffer, Interface, MAX_QUEUES, MemType, Memory, MemoryKind,
    Queue, Sleep,
};
use stel_core::mem::PAGE_SIZE;
use stel_core::props::DeviceProps;
use stel_core::wire::{
    self, Alloc, FlushHdp, Info, Memory as WireMemory, QueueCreate, QueueDestroy, Submit, SyncFile,
    Wait, WireError, WireIb,
};

use crate::uapi::{
    DRM_CLOEXEC, DRM_IOCTL_GEM_CLOSE, DRM_IOCTL_PRIME_FD_TO_HANDLE, DRM_IOCTL_PRIME_HANDLE_TO_FD,
    DRM_IOCTL_VERSION, DRM_RDWR, DrmGemClose, DrmPrimeHandle, DrmVersion, EINTR, EINVAL, EIO,
    MAP_FAILED, MAP_SHARED, POLLIN, PROT_READ, PROT_WRITE, PollFd, STEL_IOCTL_ALLOC,
    STEL_IOCTL_FLUSH_HDP, STEL_IOCTL_INFO, STEL_IOCTL_MEMORY, STEL_IOCTL_QUEUE_CREATE,
    STEL_IOCTL_QUEUE_DESTROY, STEL_IOCTL_SUBMIT, STEL_IOCTL_SYNC_FILE, STEL_IOCTL_WAIT, close,
    ioctl_raw, ioctl_retry, mmap, munmap, poll,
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
    host_bytes: u64,
    fence_maps: [Option<*mut c_void>; MAX_QUEUES],
    /// How many live `Memory` values name each gem handle. Drm gives an
    /// open one handle per object, so memory of its own that it accepts
    /// comes back as the handle it already holds; the handle is closed
    /// when the last of them is freed.
    held: HashMap<u32, u32>,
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
            host_bytes: info.host_bytes,
            fence_maps: [None; MAX_QUEUES],
            held: HashMap::new(),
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

    /// Always invoke `STEL_WAIT` without consulting the user-space fence word first.
    pub fn wait_ioctl(&self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        wait_on(self.raw_fd(), queue, value, timeout_ns)
    }

    pub fn sleeper(&self) -> Result<Sleeper, Error> {
        let file = self
            .file
            .try_clone()
            .map_err(|e| os_err("dup the card's fd", &e))?;
        Ok(Sleeper { file })
    }

    fn mmap_bo(&self, bytes: u64, map_offset: u64, writable: bool) -> Result<*mut u8, Error> {
        let len = usize::try_from(bytes)
            .map_err(|_| ErrorKind::OutOfMemory.at("mmap length", bytes, 0u8))?;
        let off = i64::try_from(map_offset)
            .map_err(|_| ErrorKind::InvalidArgument.at("mmap offset", map_offset, 0u8))?;
        let prot = if writable {
            PROT_READ | PROT_WRITE
        } else {
            PROT_READ
        };
        // SAFETY: mapping a valid DRM GEM mmap offset on our open fd.
        let ptr = unsafe { mmap(null_mut(), len, prot, MAP_SHARED, self.raw_fd(), off) };
        if ptr == MAP_FAILED {
            return Err(os_err("mmap bo", &io::Error::last_os_error()));
        }
        Ok(ptr.cast())
    }

    fn hold(&mut self, handle: u32) {
        *self.held.entry(handle).or_insert(0) += 1;
    }

    fn release(&mut self, handle: u32) -> Result<(), Error> {
        let Some(n) = self.held.get_mut(&handle) else {
            return Err(ErrorKind::InvalidArgument.at("held gem handle", handle, 0u8));
        };
        *n -= 1;
        if *n > 0 {
            return Ok(());
        }
        self.held.remove(&handle);
        self.gem_close(handle)
    }

    fn view(
        &mut self,
        handle: u32,
        va: u64,
        bytes: u64,
        map_offset: u64,
        flags: u32,
    ) -> Result<Memory, Error> {
        match self.mmap_bo(bytes, map_offset, true) {
            Ok(cpu) => Ok(Memory {
                va,
                bytes,
                cpu,
                handle: u64::from(handle),
                kind: memory_kind(flags),
            }),
            Err(e) => {
                if let Err(r) = self.release(handle) {
                    eprintln!("[stel-drm] releasing handle {handle} after its view failed: {r}");
                }
                Err(e)
            }
        }
    }

    fn view_imported(
        &self,
        handle: u32,
        va: u64,
        bytes: u64,
        map_offset: u64,
        flags: u32,
    ) -> Memory {
        let writable = flags & wire::MEMORY_READ_ONLY == 0;
        let cpu = if writable {
            self.mmap_bo(bytes, map_offset, true)
                .or_else(|_| self.mmap_bo(bytes, map_offset, false))
                .unwrap_or(null_mut())
        } else {
            self.mmap_bo(bytes, map_offset, false).unwrap_or(null_mut())
        };
        Memory {
            va,
            bytes,
            cpu,
            handle: u64::from(handle),
            kind: memory_kind(flags),
        }
    }

    fn gem_close(&self, handle: u32) -> Result<(), Error> {
        let mut req = DrmGemClose { handle, pad: 0 };
        // SAFETY: `req` matches `DRM_IOCTL_GEM_CLOSE`.
        unsafe { ioctl_retry(self.raw_fd(), DRM_IOCTL_GEM_CLOSE, &mut req) }
            .map_err(|e| ErrorKind::PlatformIo.at("drm gem close", handle, e as u32))
    }
}

fn memory_kind(flags: u32) -> MemoryKind {
    if flags & wire::MEMORY_HOST != 0 {
        MemoryKind::Host
    } else {
        MemoryKind::Vram
    }
}

fn wait(fd: RawFd, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
    if queue.completed() >= value {
        return Ok(true);
    }
    wait_on(fd, queue, value, timeout_ns)
}

fn wait_on(fd: RawFd, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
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
        match unsafe { ioctl_raw(fd, STEL_IOCTL_WAIT, &mut req) } {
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

pub struct Sleeper {
    file: File,
}

impl Sleep for Sleeper {
    fn wait(&self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        wait(self.file.as_raw_fd(), queue, value, timeout_ns)
    }

    fn wait_file(&self, name: u64) -> Result<(), Error> {
        let fd = i32::try_from(name)
            .map_err(|_| ErrorKind::InvalidArgument.at("sync file fd", name, 0u8))?;
        let mut p = PollFd {
            fd,
            events: POLLIN,
            revents: 0,
        };
        loop {
            // SAFETY: one valid `pollfd`; no timeout.
            if unsafe { poll(&mut p, 1, -1) } >= 0 {
                break;
            }
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(EINTR) {
                return Err(os_err("poll sync file", &err));
            }
        }
        if p.revents & POLLIN == 0 {
            return Err(ErrorKind::InvalidArgument.at("sync file poll", name, p.revents as u16));
        }
        // SAFETY: the caller handed over `fd`, consumed on success.
        unsafe { close(fd) };
        Ok(())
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

    fn host_memory(&self) -> u64 {
        self.host_bytes
    }

    fn alloc(&mut self, bytes: u64, blocks: Blocks, mtype: MemType) -> Result<Memory, Error> {
        // SAFETY: zeroed record satisfies unfilled-field checks.
        let mut req: Alloc = unsafe { zeroed() };
        req.bytes = bytes;
        req.flags = match blocks {
            Blocks::Any => 0,
            Blocks::Adjacent => wire::ALLOC_CONTIGUOUS,
            Blocks::Host => wire::ALLOC_HOST,
        } | match mtype {
            MemType::Nc => 0,
            MemType::Uc => wire::ALLOC_UNCACHED,
        };
        // SAFETY: `req` matches `STEL_IOCTL_ALLOC`.
        if let Err(e) = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_ALLOC, &mut req) } {
            return Err(wire_err("stel alloc", e, &req.err));
        }
        let out = req.out;
        self.hold(out.handle);
        self.view(out.handle, out.va, out.bytes, out.map_offset, out.flags)
    }

    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        if !mem.cpu.is_null() && mem.bytes > 0 {
            // SAFETY: `mem.cpu` was mapped with length `mem.bytes` in `alloc`/`accept`.
            unsafe { munmap(mem.cpu.cast(), mem.bytes as usize) };
        }
        self.release(mem.handle as u32)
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
        unsafe { ioctl_retry(self.raw_fd(), DRM_IOCTL_PRIME_FD_TO_HANDLE, &mut prime) }.map_err(
            |e| match e {
                EINVAL => ErrorKind::Unsupported.at("a dma-buf of this card's", name, e as u32),
                _ => ErrorKind::PlatformIo.at("prime fd to handle", name, e as u32),
            },
        )?;
        self.hold(prime.handle);

        // SAFETY: zeroed record with only `at.handle` filled.
        let mut mem: WireMemory = unsafe { zeroed() };
        mem.at.handle = prime.handle;
        // SAFETY: `mem` matches `STEL_IOCTL_MEMORY`.
        if let Err(e) = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_MEMORY, &mut mem) } {
            if let Err(r) = self.release(prime.handle) {
                eprintln!("[stel-drm] releasing an imported handle the core refused: {r}");
            }
            return Err(wire_err("stel memory", e, &mem.err));
        }
        let at = mem.at;
        let mem = self.view_imported(prime.handle, at.va, at.bytes, at.map_offset, at.flags);
        // The handle holds the dma-buf now, so the name is done with.
        // SAFETY: the caller handed over `name`, an fd, consumed on success.
        unsafe { close(name as i32) };
        Ok(mem)
    }

    fn accepts(&mut self, name: u64) -> Option<MemoryKind> {
        let mut prime = DrmPrimeHandle {
            handle: 0,
            flags: 0,
            fd: name as i32,
        };
        // SAFETY: `prime` matches `DRM_IOCTL_PRIME_FD_TO_HANDLE`.
        if unsafe { ioctl_retry(self.raw_fd(), DRM_IOCTL_PRIME_FD_TO_HANDLE, &mut prime) }.is_err()
        {
            return None;
        }
        self.hold(prime.handle);
        // SAFETY: zeroed record with only `at.handle` filled.
        let mut mem: WireMemory = unsafe { zeroed() };
        mem.at.handle = prime.handle;
        // SAFETY: `mem` matches `STEL_IOCTL_MEMORY`.
        let flags = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_MEMORY, &mut mem) }
            .ok()
            .map(|()| mem.at.flags);
        let released = self.release(prime.handle).is_ok();
        flags.filter(|_| released).map(memory_kind)
    }

    fn create_queue(&mut self, engine: Engine) -> Result<Queue, Error> {
        // SAFETY: zeroed record satisfies unfilled-field checks.
        let mut req: QueueCreate = unsafe { zeroed() };
        req.engine = wire::engine_number(engine);
        // SAFETY: `req` matches `STEL_IOCTL_QUEUE_CREATE`.
        if let Err(e) = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_QUEUE_CREATE, &mut req) } {
            return Err(wire_err("stel queue create", e, &req.err));
        }
        let off = i64::try_from(req.fence_offset).map_err(|_| {
            self.undo_queue(req.id, "its fence offset is out of range");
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
            self.undo_queue(req.id, "its fence page would not map");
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
        wait(self.raw_fd(), queue, value, timeout_ns)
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

    fn sync_file(&mut self, queue: &Queue, seq: u64) -> Result<u64, Error> {
        // SAFETY: zeroed record satisfies unfilled-field checks.
        let mut req: SyncFile = unsafe { zeroed() };
        req.id = queue.id;
        req.seq = seq;
        // SAFETY: `req` matches `STEL_IOCTL_SYNC_FILE`.
        if let Err(e) = unsafe { ioctl_retry(self.raw_fd(), STEL_IOCTL_SYNC_FILE, &mut req) } {
            return Err(wire_err("stel sync file", e, &req.err));
        }
        Ok(u64::from(req.fd))
    }

    fn drm(&self) -> Option<DrmNodes> {
        drm_nodes(&self.file)
    }
}

/// A device number's major and minor, as glibc encodes them (`sysmacros.h`).
fn major_minor(dev: u64) -> (u32, u32) {
    let major = ((dev >> 8) & 0xfff) | ((dev >> 32) & !0xfff);
    let minor = (dev & 0xff) | ((dev >> 12) & !0xff);
    (major as u32, minor as u32)
}

fn drm_nodes(file: &File) -> Option<DrmNodes> {
    let (major, minor) = major_minor(file.metadata().ok()?.rdev());
    let dir = format!("/sys/dev/char/{major}:{minor}/device/drm");
    let mut nodes = DrmNodes::default();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let slot = if name.starts_with("renderD") {
            &mut nodes.render
        } else if name.starts_with("card") {
            &mut nodes.primary
        } else {
            continue;
        };
        let dev = std::fs::read_to_string(entry.path().join("dev")).ok()?;
        let (a, b) = dev.trim().split_once(':')?;
        *slot = Some((a.parse().ok()?, b.parse().ok()?));
    }
    Some(nodes)
}

impl DrmCard {
    /// Destroy a queue just made, which cannot be handed out.
    fn undo_queue(&self, id: u32, why: &str) {
        if let Err(e) = self.destroy_queue_id(id) {
            eprintln!("[stel-drm] destroying queue {id}, as {why}: {e}");
        }
    }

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
pub fn stel_open_card() -> Result<stel_vk::Card, Error> {
    let card = DrmCard::open()?;
    let sleep = card.sleeper()?;
    Ok(stel_vk::Card {
        calls: Box::new(card),
        sleep: Some(Box::new(sleep)),
    })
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
