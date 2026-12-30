//! Raw Linux DRM, sync file and stel ioctl numbers, structs, and syscall
//! wrappers.
//!
//! Layout and ioctl encodings match `include/uapi/drm/drm.h` and
//! `include/uapi/linux/sync_file.h` (Linux v7.3), and `core/src/wire.rs`.

use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};
use std::io;
use std::os::fd::RawFd;

use stel_core::ledger::{self, Ledger};
use stel_core::wire::{
    self, Alloc, FlushHdp, Info, Memory as WireMemory, QueueCreate, QueueDestroy, ReadLedger,
    Submit, SyncFile, Wait, WireError,
};

pub const PROT_READ: c_int = 1;
pub const PROT_WRITE: c_int = 2;
pub const MAP_SHARED: c_int = 0x01;
pub const MAP_PRIVATE: c_int = 0x02;
pub const MAP_ANONYMOUS: c_int = 0x20;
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
pub const ETIMEDOUT: i32 = 110;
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

/// `struct drm_mode_card_res`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeCardRes {
    pub fb_id_ptr: u64,
    pub crtc_id_ptr: u64,
    pub connector_id_ptr: u64,
    pub encoder_id_ptr: u64,
    pub count_fbs: u32,
    pub count_crtcs: u32,
    pub count_connectors: u32,
    pub count_encoders: u32,
    pub min_width: u32,
    pub max_width: u32,
    pub min_height: u32,
    pub max_height: u32,
}

/// `struct drm_mode_modeinfo`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeInfo {
    pub clock: u32,
    pub hdisplay: u16,
    pub hsync_start: u16,
    pub hsync_end: u16,
    pub htotal: u16,
    pub hskew: u16,
    pub vdisplay: u16,
    pub vsync_start: u16,
    pub vsync_end: u16,
    pub vtotal: u16,
    pub vscan: u16,
    pub vrefresh: u32,
    pub flags: u32,
    pub kind: u32,
    pub name: [u8; 32],
}

/// `struct drm_mode_crtc`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeCrtc {
    pub set_connectors_ptr: u64,
    pub count_connectors: u32,
    pub crtc_id: u32,
    pub fb_id: u32,
    pub x: u32,
    pub y: u32,
    pub gamma_size: u32,
    pub mode_valid: u32,
    pub mode: DrmModeInfo,
}

/// `struct drm_mode_get_connector`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeGetConnector {
    pub encoders_ptr: u64,
    pub modes_ptr: u64,
    pub props_ptr: u64,
    pub prop_values_ptr: u64,
    pub count_modes: u32,
    pub count_props: u32,
    pub count_encoders: u32,
    pub encoder_id: u32,
    pub connector_id: u32,
    pub connector_type: u32,
    pub connector_type_id: u32,
    pub connection: u32,
    pub mm_width: u32,
    pub mm_height: u32,
    pub subpixel: u32,
    pub pad: u32,
}

/// `struct drm_mode_fb_cmd`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeFbCmd {
    pub fb_id: u32,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub bpp: u32,
    pub depth: u32,
    pub handle: u32,
}

/// `struct drm_mode_fb_cmd2`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeFbCmd2 {
    pub fb_id: u32,
    pub width: u32,
    pub height: u32,
    pub pixel_format: u32,
    pub flags: u32,
    pub handles: [u32; 4],
    pub pitches: [u32; 4],
    pub offsets: [u32; 4],
    pub modifier: [u64; 4],
}

/// `struct drm_mode_crtc_page_flip`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeCrtcPageFlip {
    pub crtc_id: u32,
    pub fb_id: u32,
    pub flags: u32,
    pub reserved: u32,
    pub user_data: u64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeObjGetProperties {
    pub props_ptr: u64,
    pub prop_values_ptr: u64,
    pub count_props: u32,
    pub obj_id: u32,
    pub obj_type: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeObjSetProperty {
    pub value: u64,
    pub prop_id: u32,
    pub obj_id: u32,
    pub obj_type: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeGetProperty {
    pub values_ptr: u64,
    pub enum_blob_ptr: u64,
    pub prop_id: u32,
    pub flags: u32,
    pub name: [u8; 32],
    pub count_values: u32,
    pub count_enum_blobs: u32,
}

pub const DRM_MODE_OBJECT_CONNECTOR: u32 = 0xc0c0_c0c0;
pub const DRM_MODE_OBJECT_PLANE: u32 = 0xeeee_eeee;
pub const DRM_PLANE_TYPE_CURSOR: u64 = 2;
pub const DRM_MODE_DPMS_ON: u64 = 0;
pub const DRM_MODE_DPMS_OFF: u64 = 3;

/// `struct drm_set_client_cap`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmSetClientCap {
    pub capability: u64,
    pub value: u64,
}

pub const DRM_CLIENT_CAP_ATOMIC: u64 = 3;

/// `struct drm_mode_get_plane_res`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeGetPlaneRes {
    pub plane_id_ptr: u64,
    pub count_planes: u32,
}

/// `struct drm_mode_atomic`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmModeAtomic {
    pub flags: u32,
    pub count_objs: u32,
    pub objs_ptr: u64,
    pub count_props_ptr: u64,
    pub props_ptr: u64,
    pub prop_values_ptr: u64,
    pub reserved: u64,
    pub user_data: u64,
}

/// `struct drm_crtc_get_sequence`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmCrtcGetSequence {
    pub crtc_id: u32,
    pub active: u32,
    pub sequence: u64,
    pub sequence_ns: i64,
}

/// `struct drm_crtc_queue_sequence`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DrmCrtcQueueSequence {
    pub crtc_id: u32,
    pub flags: u32,
    pub sequence: u64,
    pub user_data: u64,
}

/// `struct timespec`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Timespec {
    pub tv_sec: i64,
    pub tv_nsec: i64,
}

pub const CLOCK_MONOTONIC: c_int = 1;
pub const O_NONBLOCK: c_int = 0o4000;

pub const DRM_MODE_FB_MODIFIERS: u32 = 1 << 1;
pub const DRM_MODE_TYPE_PREFERRED: u32 = 1 << 3;
pub const DRM_MODE_PAGE_FLIP_EVENT: u32 = 0x01;
pub const DRM_CRTC_SEQUENCE_RELATIVE: u32 = 0x01;
pub const DRM_EVENT_FLIP_COMPLETE: u32 = 0x02;
pub const DRM_EVENT_CRTC_SEQUENCE: u32 = 0x03;
/// The size of `struct drm_event_vblank`, and of `struct
/// drm_event_crtc_sequence`.
pub const DRM_EVENT_VBLANK_BYTES: usize = 32;

pub const DRM_IOCTL_CRTC_GET_SEQUENCE: c_ulong = drm_iowr::<DrmCrtcGetSequence>(0x3b);
pub const DRM_IOCTL_CRTC_QUEUE_SEQUENCE: c_ulong = drm_iowr::<DrmCrtcQueueSequence>(0x3c);
pub const DRM_IOCTL_MODE_GETRESOURCES: c_ulong = drm_iowr::<DrmModeCardRes>(0xa0);
pub const DRM_IOCTL_MODE_GETCRTC: c_ulong = drm_iowr::<DrmModeCrtc>(0xa1);
pub const DRM_IOCTL_MODE_SETCRTC: c_ulong = drm_iowr::<DrmModeCrtc>(0xa2);
pub const DRM_IOCTL_MODE_GETCONNECTOR: c_ulong = drm_iowr::<DrmModeGetConnector>(0xa7);
pub const DRM_IOCTL_MODE_GETFB: c_ulong = drm_iowr::<DrmModeFbCmd>(0xad);
pub const DRM_IOCTL_MODE_RMFB: c_ulong = drm_iowr::<c_uint>(0xaf);
pub const DRM_IOCTL_MODE_PAGE_FLIP: c_ulong = drm_iowr::<DrmModeCrtcPageFlip>(0xb0);
pub const DRM_IOCTL_MODE_ADDFB2: c_ulong = drm_iowr::<DrmModeFbCmd2>(0xb8);
pub const DRM_IOCTL_MODE_GETPROPERTY: c_ulong = drm_iowr::<DrmModeGetProperty>(0xaa);
pub const DRM_IOCTL_MODE_OBJ_GETPROPERTIES: c_ulong = drm_iowr::<DrmModeObjGetProperties>(0xb9);
pub const DRM_IOCTL_MODE_OBJ_SETPROPERTY: c_ulong = drm_iowr::<DrmModeObjSetProperty>(0xba);
pub const DRM_IOCTL_MODE_GETPLANERESOURCES: c_ulong = drm_iowr::<DrmModeGetPlaneRes>(0xb5);
pub const DRM_IOCTL_MODE_ATOMIC: c_ulong = drm_iowr::<DrmModeAtomic>(0xbc);
pub const DRM_IOCTL_SET_CLIENT_CAP: c_ulong = drm_iow::<DrmSetClientCap>(0x0d);

pub const DRM_IOCTL_VERSION: c_ulong = drm_iowr::<DrmVersion>(0x00);
pub const DRM_IOCTL_GEM_CLOSE: c_ulong = drm_iow::<DrmGemClose>(0x09);
pub const DRM_IOCTL_PRIME_HANDLE_TO_FD: c_ulong = drm_iowr::<DrmPrimeHandle>(0x2d);
pub const DRM_IOCTL_PRIME_FD_TO_HANDLE: c_ulong = drm_iowr::<DrmPrimeHandle>(0x2e);

pub const STEL_IOCTL_INFO: c_ulong = stel_iowr::<Info>(wire::INFO);
pub const STEL_IOCTL_LEDGER: c_ulong = stel_iowr::<ReadLedger>(wire::LEDGER);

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
    pub fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    pub fn clock_gettime(clock: c_int, time: *mut Timespec) -> c_int;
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

/// # Safety
/// `REQ` encodes the kernel ioctl whose argument layout is `Self`, all-zero is
/// a valid representation of `Self`, and the ioctl writes only into `Self`
/// (no userspace output pointer fields).
pub unsafe trait Ioctl: Sized {
    const REQ: c_ulong;

    fn zeroed() -> Self {
        // SAFETY: per the trait contract above.
        unsafe { std::mem::zeroed() }
    }
}

macro_rules! impl_ioctl {
    ($($ty:ty => $req:ident),+ $(,)?) => {
        $(
            // SAFETY: `$ty` matches `$req`, accepts all-zero, and has no
            // kernel-written userspace pointer fields.
            unsafe impl Ioctl for $ty {
                const REQ: c_ulong = $req;
            }
        )+
    };
}

impl_ioctl!(
    DrmGemClose => DRM_IOCTL_GEM_CLOSE,
    DrmCrtcGetSequence => DRM_IOCTL_CRTC_GET_SEQUENCE,
    DrmCrtcQueueSequence => DRM_IOCTL_CRTC_QUEUE_SEQUENCE,
    DrmModeFbCmd => DRM_IOCTL_MODE_GETFB,
    DrmModeFbCmd2 => DRM_IOCTL_MODE_ADDFB2,
    DrmModeCrtcPageFlip => DRM_IOCTL_MODE_PAGE_FLIP,
    DrmModeGetProperty => DRM_IOCTL_MODE_GETPROPERTY,
    DrmModeObjSetProperty => DRM_IOCTL_MODE_OBJ_SETPROPERTY,
    DrmSetClientCap => DRM_IOCTL_SET_CLIENT_CAP,
);

pub trait Call: Ioctl {
    const WHAT: &str;

    fn err(&self) -> &WireError;
}

macro_rules! impl_call {
    ($($ty:ty => $call:ident, $what:literal;)+) => {
        $(
            // SAFETY: `$ty` is the record of `wire::$call`, all integers, and
            // the kernel writes to nothing it points at.
            unsafe impl Ioctl for $ty {
                const REQ: c_ulong = stel_iowr::<$ty>(wire::$call);
            }

            impl Call for $ty {
                const WHAT: &str = $what;

                fn err(&self) -> &WireError {
                    &self.err
                }
            }
        )+
    };
}

impl_call!(
    Alloc => ALLOC, "stel alloc";
    WireMemory => MEMORY, "stel memory";
    QueueCreate => QUEUE_CREATE, "stel queue create";
    QueueDestroy => QUEUE_DESTROY, "stel queue destroy";
    Submit => SUBMIT, "stel submit";
    Wait => WAIT, "stel wait";
    FlushHdp => FLUSH_HDP, "stel flush hdp";
    SyncFile => SYNC_FILE, "stel sync file";
);

pub fn ioctl_call<T: Ioctl>(fd: RawFd, arg: &mut T) -> Result<(), i32> {
    // SAFETY: `T::REQ` matches `T` and has no output pointers, per `Ioctl`.
    unsafe { ioctl_raw(fd, T::REQ, arg) }
}

pub fn ioctl_call_retry<T: Ioctl>(fd: RawFd, arg: &mut T) -> Result<(), i32> {
    // SAFETY: `T::REQ` matches `T` and has no output pointers, per `Ioctl`.
    unsafe { ioctl_retry(fd, T::REQ, arg) }
}

pub fn zeroed_info() -> Info {
    // SAFETY: `Info` is a `#[repr(C)]` record of integers where all-zero is valid.
    unsafe { std::mem::zeroed() }
}

pub fn ioctl_ledger(fd: RawFd) -> Result<Ledger, i32> {
    let mut words = [0u64; ledger::WORDS];
    // SAFETY: `ReadLedger` is a `#[repr(C)]` record of integers where all-zero is valid.
    let mut r: ReadLedger = unsafe { std::mem::zeroed() };
    r.words = words.as_mut_ptr() as u64;
    r.len = ledger::WORDS as u32;
    // SAFETY: `r.words` is room for `r.len` words, all the kernel writes.
    unsafe { ioctl_retry(fd, STEL_IOCTL_LEDGER, &mut r) }?;
    let ledger = Ledger::default();
    ledger.fill(&words).then_some(ledger).ok_or(EINVAL)
}

pub fn ioctl_info_query(fd: RawFd, info: &mut Info) -> Result<(), i32> {
    if info.props != 0 || info.props_bytes != 0 {
        return Err(EINVAL);
    }
    // SAFETY: `props == 0`, so the kernel writes only into `info`, matching `STEL_IOCTL_INFO`.
    unsafe { ioctl_retry(fd, STEL_IOCTL_INFO, info) }
}
