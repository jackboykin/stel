//! Raw Linux DRM, sync file and stel ioctl numbers, structs, and syscall
//! wrappers.
//!
//! Layout and ioctl encodings match `include/uapi/drm/drm.h` and
//! `include/uapi/linux/sync_file.h` (Linux v7.3), and `core/src/wire.rs`.

use std::ffi::{c_char, c_int, c_ulong, c_void};
use std::io;
use std::os::fd::RawFd;

use stel_core::wire::{
    self, Alloc, FlushHdp, Info, Memory as WireMemory, QueueCreate, QueueDestroy, Submit, SyncFile,
    Wait,
};

pub const PROT_READ: c_int = 1;
pub const PROT_WRITE: c_int = 2;
pub const MAP_SHARED: c_int = 0x01;
pub const MAP_FAILED: *mut c_void = !0usize as *mut c_void;

pub const POLLIN: i16 = 0x1;

pub const DRM_RDWR: u32 = 0x2;
pub const DRM_CLOEXEC: u32 = 0x80000;

pub const EINTR: i32 = 4;
pub const EIO: i32 = 5;
pub const ENOMEM: i32 = 12;
pub const EACCES: i32 = 13;
pub const EBUSY: i32 = 16;
pub const ENODEV: i32 = 19;
pub const EINVAL: i32 = 22;
pub const ECANCELED: i32 = 125;

const IOC_WRITE: c_ulong = 1;
const IOC_READ: c_ulong = 2;
const DRM_IOCTL_BASE: c_ulong = b'd' as c_ulong;
const DRM_COMMAND_BASE: c_ulong = 0x40;

const fn ioc(dir: c_ulong, ty: c_ulong, nr: c_ulong, size: usize) -> c_ulong {
    (dir << 30) | ((size as c_ulong) << 16) | (ty << 8) | nr
}

const fn drm_iow<T>(nr: c_ulong) -> c_ulong {
    ioc(IOC_WRITE, DRM_IOCTL_BASE, nr, size_of::<T>())
}

const fn drm_iowr<T>(nr: c_ulong) -> c_ulong {
    ioc(IOC_READ | IOC_WRITE, DRM_IOCTL_BASE, nr, size_of::<T>())
}

const fn stel_iowr<T>(call: u32) -> c_ulong {
    drm_iowr::<T>(DRM_COMMAND_BASE + call as c_ulong)
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DrmVersion {
    pub version_major: c_int,
    pub version_minor: c_int,
    pub version_patchlevel: c_int,
    pub name_len: usize,
    pub name: *mut c_char,
    pub date_len: usize,
    pub date: *mut c_char,
    pub desc_len: usize,
    pub desc: *mut c_char,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DrmGemClose {
    pub handle: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DrmPrimeHandle {
    pub handle: u32,
    pub flags: u32,
    pub fd: i32,
}

#[repr(C)]
pub struct PollFd {
    pub fd: c_int,
    pub events: i16,
    pub revents: i16,
}

#[repr(C)]
pub struct SyncFileInfo {
    pub name: [u8; 32],
    pub status: i32,
    pub flags: u32,
    pub num_fences: u32,
    pub pad: u32,
    pub sync_fence_info: u64,
}

pub const SYNC_IOC_FILE_INFO: c_ulong = ioc(
    IOC_READ | IOC_WRITE,
    b'>' as c_ulong,
    4,
    size_of::<SyncFileInfo>(),
);

pub const DRM_IOCTL_VERSION: c_ulong = drm_iowr::<DrmVersion>(0x00);
pub const DRM_IOCTL_GEM_CLOSE: c_ulong = drm_iow::<DrmGemClose>(0x09);
pub const DRM_IOCTL_PRIME_HANDLE_TO_FD: c_ulong = drm_iowr::<DrmPrimeHandle>(0x2d);
pub const DRM_IOCTL_PRIME_FD_TO_HANDLE: c_ulong = drm_iowr::<DrmPrimeHandle>(0x2e);

pub const STEL_IOCTL_INFO: c_ulong = stel_iowr::<Info>(wire::INFO);
pub const STEL_IOCTL_ALLOC: c_ulong = stel_iowr::<Alloc>(wire::ALLOC);
pub const STEL_IOCTL_MEMORY: c_ulong = stel_iowr::<WireMemory>(wire::MEMORY);
pub const STEL_IOCTL_QUEUE_CREATE: c_ulong = stel_iowr::<QueueCreate>(wire::QUEUE_CREATE);
pub const STEL_IOCTL_QUEUE_DESTROY: c_ulong = stel_iowr::<QueueDestroy>(wire::QUEUE_DESTROY);
pub const STEL_IOCTL_SUBMIT: c_ulong = stel_iowr::<Submit>(wire::SUBMIT);
pub const STEL_IOCTL_WAIT: c_ulong = stel_iowr::<Wait>(wire::WAIT);
pub const STEL_IOCTL_FLUSH_HDP: c_ulong = stel_iowr::<FlushHdp>(wire::FLUSH_HDP);
pub const STEL_IOCTL_SYNC_FILE: c_ulong = stel_iowr::<SyncFile>(wire::SYNC_FILE);

unsafe extern "C" {
    pub fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    pub fn mmap(
        addr: *mut c_void,
        length: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    pub fn munmap(addr: *mut c_void, length: usize) -> c_int;
    pub fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
    pub fn close(fd: c_int) -> c_int;
    pub fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
}

/// Issue one raw ioctl, returning `Ok(())` or the raw errno.
///
/// # Safety
/// `arg` must be a valid pointer to the argument struct matching `req`.
pub unsafe fn ioctl_raw<T>(fd: RawFd, req: c_ulong, arg: &mut T) -> Result<(), i32> {
    // SAFETY: caller guarantees `arg` matches `req`.
    let r = unsafe { ioctl(fd, req, arg as *mut T) };
    if r == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error().raw_os_error().unwrap_or(EIO))
    }
}

/// Issue one ioctl, retrying on `EINTR`.
///
/// # Safety
/// `arg` must be a valid pointer to the argument struct matching `req`.
pub unsafe fn ioctl_retry<T>(fd: RawFd, req: c_ulong, arg: &mut T) -> Result<(), i32> {
    loop {
        // SAFETY: forwarded to `ioctl_raw`.
        match unsafe { ioctl_raw(fd, req, arg) } {
            Err(EINTR) => continue,
            other => return other,
        }
    }
}
