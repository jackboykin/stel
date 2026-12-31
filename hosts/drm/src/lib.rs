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
use stel_core::mem::{BLOCK_SIZE, PAGE_SIZE};
use stel_core::props::DeviceProps;
use stel_core::wire::{
    self, Alloc, FlushHdp, Info, Memory as WireMemory, Placement, QueueCreate, QueueDestroy,
    Submit, SyncFile, Wait, WireError, WireIb,
};

use crate::uapi::{
    Call, DRM_CLOEXEC, DRM_IOCTL_PRIME_FD_TO_HANDLE, DRM_IOCTL_PRIME_HANDLE_TO_FD,
    DRM_IOCTL_VERSION, DRM_RDWR, DrmGemClose, DrmPrimeHandle, DrmVersion, EINTR, EINVAL, EIO,
    Ioctl, MAP_ANONYMOUS, MAP_FAILED, MAP_PRIVATE, MAP_SHARED, POLLIN, PROT_READ, PROT_WRITE,
    PollFd, STEL_IOCTL_INFO, ioctl_call, ioctl_call_retry, ioctl_info_query, ioctl_retry, mmap,
    munmap, poll, zeroed_info,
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
        uapi::ETIMEDOUT => ErrorKind::QueueTimeout,
        _ => ErrorKind::PlatformIo,
    };
    kind.at(what, 0u8, errno as u32)
}

fn ask<T: Call>(fd: RawFd, req: &mut T) -> Result<(), Error> {
    ioctl_call_retry(fd, req).map_err(|e| wire_err(T::WHAT, e, req.err()))
}

fn os_err(what: &'static str, err: &io::Error) -> Error {
    ErrorKind::PlatformIo.at(what, 0u8, err.raw_os_error().unwrap_or(EIO) as u32)
}

#[derive(Debug, Clone)]
pub struct Version {
    pub name: String,
    pub major: i32,
    pub minor: i32,
}

pub fn probe_version(fd: RawFd) -> Result<Version, i32> {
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
    Ok(Version {
        name,
        major: ver.version_major,
        minor: ver.version_minor,
    })
}

/// Above every address the gpu has.
const ORPHANS: u64 = 1 << 48;

pub struct DrmCard {
    file: File,
    props: DeviceProps,
    host_bytes: u64,
    fence_maps: [Option<*mut c_void>; MAX_QUEUES],
    hung_fences: Vec<*mut c_void>,
    /// How many live `Memory` values name each gem handle. Drm gives an
    /// open one handle per object, so memory of its own that it accepts
    /// comes back as the handle it already holds; the handle is closed
    /// when the last of them is freed.
    held: HashMap<u32, u32>,
    orphans: u64,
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

fn open_node(path: &Path) -> Result<File, Error> {
    if std::env::var_os("STEL_OFFLINE").is_some() {
        let why = "STEL_OFFLINE: the gate's fast and push tiers never take the card; put the step in gold";
        eprintln!("[stel-drm] {why}");
        return Err(ErrorKind::PlatformIo.at(why, 0u8, 0u8));
    }
    let file = OpenOptions::new().read(true).write(true).open(path);
    file.map_err(|e| os_err("open drm device", &e))
}

impl DrmCard {
    pub fn open_path(path: &Path) -> Result<Self, Error> {
        let file = open_node(path)?;
        let fd = file.as_raw_fd();
        let Version { name, major, minor } = probe_version(fd)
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
            hung_fences: Vec::new(),
            held: HashMap::new(),
            orphans: ORPHANS,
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

    pub fn wait_ioctl(&self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        wait(self.raw_fd(), queue, value, timeout_ns)
    }

    pub fn sleeper(&self) -> Result<Sleeper, Error> {
        let file = self
            .file
            .try_clone()
            .map_err(|e| os_err("dup the card's fd", &e))?;
        Ok(Sleeper { file })
    }

    fn map(
        &self,
        what: &'static str,
        bytes: u64,
        offset: u64,
        prot: i32,
    ) -> Result<*mut u8, Error> {
        let len =
            usize::try_from(bytes).map_err(|_| ErrorKind::OutOfMemory.at(what, bytes, 0u8))?;
        let off =
            i64::try_from(offset).map_err(|_| ErrorKind::InvalidArgument.at(what, offset, 0u8))?;
        // SAFETY: a new view of the device's file, where the kernel likes.
        let ptr = unsafe { mmap(null_mut(), len, prot, MAP_SHARED, self.raw_fd(), off) };
        if ptr == MAP_FAILED {
            return Err(os_err(what, &io::Error::last_os_error()));
        }
        Ok(ptr.cast())
    }

    /// Memory of the process's own, for an open whose card was reset: it hears
    /// of that when it next asks for work, and nothing else need fail.
    fn orphan(&mut self, bytes: u64, blocks: Blocks) -> Result<Memory, Error> {
        let len = usize::try_from(bytes)
            .map_err(|_| ErrorKind::OutOfMemory.at("bytes to map", bytes, 0u8))?;
        let (prot, flags) = (PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS);
        // SAFETY: a new mapping, of no file, where the kernel likes.
        let cpu = unsafe { mmap(null_mut(), len, prot, flags, -1, 0) };
        if cpu == MAP_FAILED {
            return Err(os_err("mmap", &io::Error::last_os_error()));
        }
        let va = self.orphans;
        self.orphans += bytes.next_multiple_of(BLOCK_SIZE);
        Ok(Memory {
            va,
            bytes,
            cpu: cpu.cast(),
            handle: 0,
            kind: match blocks {
                Blocks::Host => MemoryKind::Host,
                Blocks::Any | Blocks::Adjacent => MemoryKind::Vram,
            },
        })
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

    fn view(&mut self, at: Placement) -> Result<Memory, Error> {
        let cpu = self
            .map("mmap bo", at.bytes, at.map_offset, PROT_READ | PROT_WRITE)
            .inspect_err(|_| self.undo("a view that failed", at.handle))?;
        Ok(memory_at(at, cpu))
    }

    fn view_imported(&self, at: Placement) -> Memory {
        let map = |prot| self.map("mmap bo", at.bytes, at.map_offset, prot);
        let cpu = if at.flags & wire::MEMORY_READ_ONLY == 0 {
            map(PROT_READ | PROT_WRITE).or_else(|_| map(PROT_READ))
        } else {
            map(PROT_READ)
        };
        memory_at(at, cpu.unwrap_or(null_mut()))
    }

    fn undo(&mut self, what: &str, handle: u32) {
        if let Err(e) = self.release(handle) {
            eprintln!("[stel-drm] releasing handle {handle} after {what}: {e}");
        }
    }

    fn import(&mut self, name: u64) -> Result<Placement, Error> {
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
        let mut mem = WireMemory::zeroed();
        mem.at.handle = prime.handle;
        ask(self.raw_fd(), &mut mem)
            .inspect_err(|_| self.undo("the core refused it", prime.handle))?;
        Ok(mem.at)
    }

    fn gem_close(&self, handle: u32) -> Result<(), Error> {
        let mut req = DrmGemClose { handle, pad: 0 };
        ioctl_call_retry(self.raw_fd(), &mut req)
            .map_err(|e| ErrorKind::PlatformIo.at("drm gem close", handle, e as u32))
    }
}

fn memory_at(at: Placement, cpu: *mut u8) -> Memory {
    Memory {
        va: at.va,
        bytes: at.bytes,
        cpu,
        handle: at.handle.into(),
        kind: memory_kind(at.flags),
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
        let mut req = Wait::zeroed();
        req.id = queue.id;
        req.value = value;
        req.timeout_ns = rem_ns;
        match ioctl_call(fd, &mut req) {
            Ok(()) => return Ok(req.reached != 0),
            Err(EINTR) => {
                if timeout_ns != u64::MAX && rem_ns == 0 {
                    return Ok(false);
                }
                continue;
            }
            Err(e) => return Err(wire_err(Wait::WHAT, e, &req.err)),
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

    fn wait_file(&self, name: u64, timeout_ns: u64) -> Result<bool, Error> {
        let fd = i32::try_from(name)
            .map_err(|_| ErrorKind::InvalidArgument.at("sync file fd", name, 0u8))?;
        let mut p = PollFd {
            fd,
            events: POLLIN,
            revents: 0,
        };
        let start = Instant::now();
        let limit = Duration::from_nanos(timeout_ns);
        loop {
            let left = limit.saturating_sub(start.elapsed());
            // Whole milliseconds, none of them short, and forever as -1.
            let ms = i32::try_from(left.as_nanos().div_ceil(1_000_000)).unwrap_or(-1);
            // SAFETY: one valid `pollfd`.
            match unsafe { poll(&mut p, 1, ms) } {
                0 if left.is_zero() => return Ok(false),
                1.. => break,
                0 => continue,
                _ => {}
            }
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(EINTR) {
                return Err(os_err("poll sync file", &err));
            }
        }
        match p.revents & POLLIN {
            0 => Err(ErrorKind::InvalidArgument.at("sync file poll", name, p.revents as u16)),
            _ => Ok(true),
        }
    }
}

impl Drop for DrmCard {
    fn drop(&mut self) {
        let named = self.fence_maps.iter_mut().filter_map(Option::take);
        for ptr in named.chain(self.hung_fences.drain(..)) {
            // SAFETY: `ptr` was mapped for `PAGE_SIZE` bytes in `create_queue`.
            unsafe { munmap(ptr, PAGE_SIZE as usize) };
        }
    }
}

impl Interface for DrmCard {
    fn props(&self) -> &DeviceProps {
        &self.props
    }

    fn free_vram(&mut self) -> u64 {
        let mut info = zeroed_info();
        if ioctl_info_query(self.raw_fd(), &mut info).is_ok() {
            info.free_vram
        } else {
            0
        }
    }

    fn host_memory(&self) -> u64 {
        self.host_bytes
    }

    fn alloc(&mut self, bytes: u64, blocks: Blocks, mtype: MemType) -> Result<Memory, Error> {
        let mut req = Alloc::zeroed();
        req.bytes = bytes;
        req.flags = match blocks {
            Blocks::Any => 0,
            Blocks::Adjacent => wire::ALLOC_CONTIGUOUS,
            Blocks::Host => wire::ALLOC_HOST,
        } | match mtype {
            MemType::Nc => 0,
            MemType::Uc => wire::ALLOC_UNCACHED,
        };
        match ask(self.raw_fd(), &mut req) {
            Err(e) if e.kind == ErrorKind::Lost => return self.orphan(bytes, blocks),
            asked => asked?,
        }
        self.hold(req.out.handle);
        self.view(req.out)
    }

    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        if !mem.cpu.is_null() && mem.bytes > 0 {
            // SAFETY: `mem.cpu` was mapped with length `mem.bytes` in `alloc`/`accept`.
            unsafe { munmap(mem.cpu.cast(), mem.bytes as usize) };
        }
        match mem.handle {
            0 => Ok(()),
            handle => self.release(handle as u32),
        }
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
        let at = self.import(name)?;
        Ok(self.view_imported(at))
    }

    fn accepts(&mut self, name: u64) -> Option<MemoryKind> {
        let at = self.import(name).ok()?;
        self.release(at.handle).ok()?;
        Some(memory_kind(at.flags))
    }

    fn create_queue(&mut self, engine: Engine) -> Result<Queue, Error> {
        let mut req = QueueCreate::zeroed();
        req.engine = wire::engine_number(engine);
        ask(self.raw_fd(), &mut req)?;
        let ptr = self
            .map("mmap fence page", PAGE_SIZE, req.fence_offset, PROT_READ)
            .inspect_err(|_| {
                if let Err(e) = self.destroy_queue_id(req.id) {
                    eprintln!(
                        "[stel-drm] destroying queue {}, whose fence page would not map: {e}",
                        req.id
                    );
                }
            })?;
        let slot = req.id as usize;
        if slot < MAX_QUEUES {
            self.fence_maps[slot] = Some(ptr.cast());
        }
        // SAFETY: `ptr` is a live, page-aligned, readable 4 KiB mapping of the
        // queue's fence page until `destroy_queue` or `Drop`.
        Ok(unsafe { Queue::from_raw(req.id, ptr.cast()) })
    }

    fn destroy_queue(&mut self, queue: Queue) -> Result<(), Error> {
        if let Some(slot) = self.fence_maps.get_mut(queue.id as usize)
            && let Some(ptr) = slot.take()
        {
            match queue.completed() {
                None => self.hung_fences.push(ptr),
                // SAFETY: `ptr` was mapped for `PAGE_SIZE` bytes in `create_queue`.
                Some(_) => _ = unsafe { munmap(ptr, PAGE_SIZE as usize) },
            }
        }
        self.destroy_queue_id(queue.id)
    }

    fn submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        let wire = |ib: &IndirectBuffer| WireIb {
            va: ib.va,
            dwords: ib.dwords,
            pad: 0,
        };
        let mut few = [WireIb {
            va: 0,
            dwords: 0,
            pad: 0,
        }; 16];
        let many: Vec<WireIb>;
        let ibs = if ibs.len() <= few.len() {
            for (to, ib) in few.iter_mut().zip(ibs) {
                *to = wire(ib);
            }
            &few[..ibs.len()]
        } else {
            many = ibs.iter().map(wire).collect();
            &many
        };

        let mut req = Submit::zeroed();
        req.id = queue.id;
        req.count = ibs.len() as u32;
        if !ibs.is_empty() {
            req.ibs = ibs.as_ptr() as u64;
        }
        ask(self.raw_fd(), &mut req)?;
        Ok(req.seq)
    }

    fn wait(&mut self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        wait(self.raw_fd(), queue, value, timeout_ns)
    }

    fn flush_hdp(&mut self) -> Result<(), Error> {
        let mut req = FlushHdp::zeroed();
        ask(self.raw_fd(), &mut req)
    }

    fn sync_file(&mut self, queue: &Queue, seq: u64) -> Result<u64, Error> {
        let mut req = SyncFile::zeroed();
        req.id = queue.id;
        req.seq = seq;
        ask(self.raw_fd(), &mut req)?;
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
    fn destroy_queue_id(&self, id: u32) -> Result<(), Error> {
        let mut req = QueueDestroy::zeroed();
        req.id = id;
        ask(self.raw_fd(), &mut req)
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
        if let Ok(f) = open_node(&p)
            && let Ok(Version { name, .. }) = probe_version(f.as_raw_fd())
            && name == "stel"
        {
            return Some(p);
        }
    }
    None
}
