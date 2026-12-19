//! The interface's calls as ioctls on the drm device file: the table glue.c
//! hands the drm core, and one handler per call over the core's records
//! (`wire.rs`). Freeing and sharing are drm's own gem close and prime calls.

use core::ffi::{c_int, c_void};

use kernel::bindings;
use kernel::drm::ioctl::{IOWR, RENDER_ALLOW};
use kernel::prelude::*;
use kernel::uaccess::{UserPtr, UserSlice};

use super::card::{self, Card, DrmDevice, DrmFile, Open, SubmitTry, errno, from_errno};
use super::stel::error::{Error, ErrorKind};
use super::stel::pm4::{IndirectBuffer, MAX_IBS};
use super::stel::props::DeviceProps;
use super::stel::ledger;
use super::stel::wire::{
    self, Alloc, FlushHdp, Info, Memory, Placement, QueueCreate, QueueDestroy, ReadLedger, Record,
    Submit, SyncFile, Wait, WireError, WireIb,
};

const RING_FULL_WAIT_NS: u64 = 5_000_000_000;

unsafe extern "C" {
    fn stel_glue_card(dev: *mut DrmDevice) -> *mut c_void;
    fn stel_glue_open(file: *mut DrmFile) -> *mut c_void;
    fn stel_glue_host_bytes(dev: *mut DrmDevice) -> u64;
    fn stel_glue_bo_create(
        file: *mut DrmFile,
        bytes: u64,
        host: bool,
        contiguous: bool,
        uncached: bool,
        handle: *mut u32,
    ) -> c_int;
    fn stel_glue_bo_lookup(
        file: *mut DrmFile,
        handle: u32,
        key: *mut u64,
        map_offset: *mut u64,
        bytes: *mut u64,
        host: *mut bool,
        writable: *mut bool,
    ) -> c_int;
    fn stel_glue_wait(
        dev: *mut DrmDevice,
        fence_bo: *mut c_void,
        fence_vram: u64,
        value: u64,
        timeout_ns: u64,
    ) -> i64;
    fn stel_glue_sync_file(
        dev: *mut DrmDevice,
        fence_bo: *mut c_void,
        fence_vram: u64,
        value: u64,
    ) -> c_int;
    fn stel_glue_watch(dev: *mut DrmDevice);
}

fn finish(r: Result<(), Error>, err: &mut WireError) -> c_int {
    match r {
        Ok(()) => 0,
        Err(e) => {
            *err = WireError::new(e);
            errno(&e)
        }
    }
}

/// The card and open behind an ioctl's device and file.
///
/// # Safety
/// `dev` and `file` are the drm core's, for the call's duration.
unsafe fn parts<'a>(
    dev: *mut DrmDevice,
    file: *mut DrmFile,
) -> (&'a Card, &'a Open) {
    // SAFETY: glue.c sets both before the device registers and the file opens.
    unsafe {
        (
            card::from_c(stel_glue_card(dev).cast()),
            card::open_from_c(stel_glue_open(file).cast()),
        )
    }
}

fn info(c: &Card, dev: *mut DrmDevice, r: &mut Info) -> Result<(), Error> {
    let want = size_of::<DeviceProps>();
    r.free_vram = card::free_vram(c)?;
    // SAFETY: `dev` is the ioctl's live drm device.
    r.host_bytes = unsafe { stel_glue_host_bytes(dev) };
    if r.props == 0 && r.props_bytes == 0 {
        r.props_bytes = want as u32;
        return Ok(());
    }
    if (r.props_bytes as usize) < want {
        r.props_bytes = want as u32;
        return Err(ErrorKind::InvalidArgument
            .at("props buffer bytes", 0u8, r.props_bytes)
            .want(want));
    }
    r.props_bytes = want as u32;
    let props = card::props_ref(c);
    // SAFETY: `DeviceProps` is `repr(C)` plain data; its bytes are its value.
    let bytes = unsafe { core::slice::from_raw_parts((props as *const DeviceProps).cast::<u8>(), want) };
    UserSlice::new(UserPtr::from_addr(r.props as usize), want)
        .writer()
        .write_slice(bytes)
        .map_err(|_| {
            ErrorKind::InvalidArgument
                .at("props buffer", r.props, 0u8)
                .want(want)
        })
}

fn read_ledger(c: &Card, r: &mut ReadLedger) -> Result<(), Error> {
    let want = ledger::WORDS;
    let asked = r.words != 0 || r.len != 0;
    let room = r.len as usize;
    r.len = want as u32;
    if !asked {
        return Ok(());
    }
    if room < want {
        return Err(ErrorKind::InvalidArgument
            .at("ledger words", 0u8, room)
            .want(want));
    }
    let refused = |_| ErrorKind::InvalidArgument.at("ledger buffer", r.words, 0u8);
    let mut to = UserSlice::new(UserPtr::from_addr(r.words as usize), want * 8).writer();
    let mut words = card::ledger(c).words();
    let mut buf = [0u8; 256];
    loop {
        let mut n = 0;
        for (slot, w) in buf.chunks_exact_mut(8).zip(&mut words) {
            slot.copy_from_slice(&w.to_ne_bytes());
            n += 8;
        }
        match buf.get(..n) {
            Some(part) if n > 0 => to.write_slice(part).map_err(refused)?,
            _ => return Ok(()),
        }
    }
}

fn placement(
    c: &Card,
    o: &Open,
    file: *mut DrmFile,
    handle: u32,
) -> Result<Placement, Error> {
    let mut key = 0u64;
    let mut map_offset = 0u64;
    let mut bytes = 0u64;
    let (mut host, mut writable) = (false, true);
    // SAFETY: `file` is the call's; the outputs are writable.
    let ret = unsafe {
        stel_glue_bo_lookup(
            file,
            handle,
            &mut key,
            &mut map_offset,
            &mut bytes,
            &mut host,
            &mut writable,
        )
    };
    if ret != 0 {
        return Err(ErrorKind::InvalidArgument.at("gem handle", handle, ret as u32));
    }
    let mut flags = 0u32;
    if host {
        flags |= wire::MEMORY_HOST;
    }
    if !writable {
        flags |= wire::MEMORY_READ_ONLY;
    }
    Ok(Placement {
        handle,
        flags,
        va: card::mapping_va(c, o, key)?,
        bytes,
        map_offset,
    })
}

fn alloc(c: &Card, o: &Open, file: *mut DrmFile, r: &mut Alloc) -> Result<(), Error> {
    let host = r.flags & wire::ALLOC_HOST != 0;
    let contiguous = r.flags & wire::ALLOC_CONTIGUOUS != 0;
    if r.bytes == 0 || (r.flags & !wire::ALLOC_FLAGS) != 0 || (host && contiguous) {
        return Err(ErrorKind::InvalidArgument.at("alloc args", r.bytes, r.flags));
    }
    let mut handle = 0u32;
    let uncached = r.flags & wire::ALLOC_UNCACHED != 0;
    // SAFETY: `file` is the call's; `handle` is writable.
    let ret = unsafe { stel_glue_bo_create(file, r.bytes, host, contiguous, uncached, &mut handle) };
    if ret != 0 {
        return Err(from_errno("gem object create", ret));
    }
    r.out = placement(c, o, file, handle)?;
    Ok(())
}

fn queue_create(
    c: &Card,
    o: &Open,
    file: *mut DrmFile,
    r: &mut QueueCreate,
) -> Result<(), Error> {
    let (id, fence_offset) = card::queue_create(c, o, file, r.engine()?)?;
    r.id = id;
    r.fence_offset = fence_offset;
    Ok(())
}

fn submit(
    c: &Card,
    o: &Open,
    dev: *mut DrmDevice,
    r: &mut Submit,
) -> Result<(), (Option<Error>, c_int)> {
    r.check_unfilled().map_err(|e| {
        let code = errno(&e);
        (Some(e), code)
    })?;
    let count = r.count as usize;
    // Bounded before the buffer list is read in, which it sizes.
    if count > MAX_IBS {
        let e = ErrorKind::InvalidArgument
            .at("indirect buffers per submission", 0u8, count)
            .want(MAX_IBS);
        let code = errno(&e);
        return Err((Some(e), code));
    }
    if count > 0 && r.ibs == 0 {
        let e = ErrorKind::InvalidArgument.at("submit ibs pointer", 0u8, count);
        let code = errno(&e);
        return Err((Some(e), code));
    }
    let mut ibs = KVec::with_capacity(count, GFP_KERNEL).map_err(|_| {
        let e = ErrorKind::OutOfMemory.at("submit ib buffer", 0u8, count);
        let code = errno(&e);
        (Some(e), code)
    })?;
    if count > 0 {
        let bytes = count * size_of::<WireIb>();
        let mut reader = UserSlice::new(UserPtr::from_addr(r.ibs as usize), bytes).reader();
        for i in 0..count {
            let mut raw = [0u8; size_of::<WireIb>()];
            if reader.read_slice(&mut raw).is_err() {
                let e = ErrorKind::InvalidArgument.at("submit ib read", r.ibs, i);
                let code = errno(&e);
                return Err((Some(e), code));
            }
            // SAFETY: `WireIb` is `repr(C)` plain integers of 16 bytes.
            let w: WireIb = unsafe { core::ptr::read_unaligned(raw.as_ptr().cast()) };
            if w.pad != 0 {
                let e = ErrorKind::InvalidArgument.at("submit ib pad", i, w.pad);
                let code = errno(&e);
                return Err((Some(e), code));
            }
            if ibs
                .push(
                    IndirectBuffer {
                        va: w.va,
                        dwords: w.dwords,
                    },
                    GFP_KERNEL,
                )
                .is_err()
            {
                let e = ErrorKind::OutOfMemory.at("submit ib push", 0u8, i);
                let code = errno(&e);
                return Err((Some(e), code));
            }
        }
    }

    loop {
        match card::queue_try_submit(c, o, r.id, &ibs) {
            Ok(SubmitTry::Submitted(seq)) => {
                r.seq = seq;
                // SAFETY: `dev` is the call's.
                unsafe { stel_glue_watch(dev) };
                return Ok(());
            }
            Ok(SubmitTry::Full {
                fence,
                want_seq,
                err,
            }) => {
                // SAFETY: `dev` is the call's; `fence` holds its block.
                let ret = unsafe {
                    stel_glue_wait(dev, fence.bo, fence.vram, want_seq, RING_FULL_WAIT_NS)
                };
                if ret < 0 {
                    let code = ret as c_int;
                    let err = if code == ERESTARTSYS.to_errno() {
                        None
                    } else {
                        Some(from_errno("wait for ring space", code))
                    };
                    return Err((err, code));
                }
                if ret == 0 {
                    let code = errno(&err);
                    return Err((Some(err), code));
                }
            }
            Err(e) => {
                let code = errno(&e);
                return Err((Some(e), code));
            }
        }
    }
}

fn wait(
    c: &Card,
    o: &Open,
    dev: *mut DrmDevice,
    r: &mut Wait,
) -> Result<(), (Option<Error>, c_int)> {
    r.check_unfilled().map_err(|e| {
        let code = errno(&e);
        (Some(e), code)
    })?;
    let fence = card::queue_fence(c, o, r.id).map_err(|e| {
        let code = errno(&e);
        (Some(e), code)
    })?;
    if r.value > fence.submitted {
        let e = ErrorKind::InvalidArgument
            .at("wait seq submitted", 0u8, r.value)
            .want(fence.submitted);
        return Err((Some(e), errno(&e)));
    }
    // SAFETY: `dev` is the call's; `fence` holds its block.
    let ret = unsafe { stel_glue_wait(dev, fence.bo, fence.vram, r.value, r.timeout_ns) };
    if ret < 0 {
        let code = ret as c_int;
        let err = if code == ERESTARTSYS.to_errno() {
            None
        } else {
            Some(from_errno("wait for fence", code))
        };
        return Err((err, code));
    }
    r.reached = ret as u32;
    Ok(())
}

fn sync_file(
    c: &Card,
    o: &Open,
    dev: *mut DrmDevice,
    r: &mut SyncFile,
) -> Result<(), Error> {
    let fence = card::queue_fence(c, o, r.id)?;
    if r.seq > fence.submitted {
        return Err(ErrorKind::InvalidArgument
            .at("sync file seq submitted", 0u8, r.seq)
            .want(fence.submitted));
    }
    // SAFETY: `dev` is the call's; `fence` holds its block until the
    // file's fence is listed.
    let fd = unsafe { stel_glue_sync_file(dev, fence.bo, fence.vram, r.seq) };
    if fd < 0 {
        return Err(from_errno("sync file", fd));
    }
    r.fd = fd as u32;
    Ok(())
}

macro_rules! handler {
    ($name:ident, $rec:ty, |$c:ident, $o:ident, $dev:ident, $file:ident, $r:ident| $body:expr) => {
        unsafe extern "C" fn $name(
            $dev: *mut bindings::drm_device,
            data: *mut c_void,
            $file: *mut bindings::drm_file,
        ) -> c_int {
            // SAFETY: the drm core copied in a record of this call's size.
            let $r = unsafe { &mut *data.cast::<$rec>() };
            let ($dev, $file) = ($dev.cast::<DrmDevice>(), $file.cast::<DrmFile>());
            // SAFETY: the drm core passes its device and file.
            let ($c, $o) = unsafe { parts($dev, $file) };
            let _ = (&$c, &$o, &$dev, &$file);
            let res = match $r.check_unfilled() {
                Ok(()) => $body,
                Err(e) => Err(e),
            };
            finish(res, &mut $r.err)
        }
    };
    (raw $name:ident, $rec:ty, $func:ident) => {
        unsafe extern "C" fn $name(
            dev: *mut bindings::drm_device,
            data: *mut c_void,
            file: *mut bindings::drm_file,
        ) -> c_int {
            // SAFETY: the drm core copied in a record of this call's size.
            let r = unsafe { &mut *data.cast::<$rec>() };
            let (dev, file) = (dev.cast::<DrmDevice>(), file.cast::<DrmFile>());
            // SAFETY: the drm core passes its device and file.
            let (c, o) = unsafe { parts(dev, file) };
            match $func(c, o, dev, r) {
                Ok(()) => 0,
                Err((Some(e), code)) => {
                    r.err = WireError::new(e);
                    code
                }
                Err((None, code)) => code,
            }
        }
    };
}

handler!(do_info, Info, |c, o, dev, file, r| info(c, dev, r));
handler!(do_alloc, Alloc, |c, o, dev, file, r| alloc(c, o, file, r));
handler!(do_memory, Memory, |c, o, dev, file, r| placement(
    c,
    o,
    file,
    r.at.handle
)
.map(|p| r.at = p));
handler!(do_queue_create, QueueCreate, |c, o, dev, file, r| {
    queue_create(c, o, file, r)
});
handler!(do_queue_destroy, QueueDestroy, |c, o, dev, file, r| {
    card::queue_destroy(c, o, file, r.id)
});
handler!(do_sync_file, SyncFile, |c, o, dev, file, r| sync_file(
    c, o, dev, r
));
handler!(do_read_ledger, ReadLedger, |c, o, dev, file, r| read_ledger(c, r));
handler!(do_flush_hdp, FlushHdp, |c, o, dev, file, r| {
    let _ = r;
    card::flush_open_hdp(c, o)
});
handler!(raw do_submit, Submit, submit);
handler!(raw do_wait, Wait, wait);

type Handler =
    unsafe extern "C" fn(*mut bindings::drm_device, *mut c_void, *mut bindings::drm_file) -> c_int;

const fn desc<T>(
    call: u32,
    func: Handler,
    name: &'static core::ffi::CStr,
) -> bindings::drm_ioctl_desc {
    bindings::drm_ioctl_desc {
        cmd: IOWR::<T>(bindings::DRM_COMMAND_BASE + call),
        flags: RENDER_ALLOW,
        func: Some(func),
        name: name.as_ptr().cast(),
    }
}

#[repr(transparent)]
pub(crate) struct Table([bindings::drm_ioctl_desc; wire::CALLS as usize]);

// SAFETY: the table is immutable and its names are static strings.
unsafe impl Sync for Table {}

#[unsafe(no_mangle)]
static stel_ioctls: Table = Table([
    desc::<Info>(wire::INFO, do_info, c"STEL_INFO"),
    desc::<Alloc>(wire::ALLOC, do_alloc, c"STEL_ALLOC"),
    desc::<Memory>(wire::MEMORY, do_memory, c"STEL_MEMORY"),
    desc::<QueueCreate>(wire::QUEUE_CREATE, do_queue_create, c"STEL_QUEUE_CREATE"),
    desc::<QueueDestroy>(wire::QUEUE_DESTROY, do_queue_destroy, c"STEL_QUEUE_DESTROY"),
    desc::<Submit>(wire::SUBMIT, do_submit, c"STEL_SUBMIT"),
    desc::<Wait>(wire::WAIT, do_wait, c"STEL_WAIT"),
    desc::<FlushHdp>(wire::FLUSH_HDP, do_flush_hdp, c"STEL_FLUSH_HDP"),
    desc::<SyncFile>(wire::SYNC_FILE, do_sync_file, c"STEL_SYNC_FILE"),
    desc::<ReadLedger>(wire::LEDGER, do_read_ledger, c"STEL_LEDGER"),
]);

#[unsafe(no_mangle)]
static stel_num_ioctls: c_int = wire::CALLS as c_int;

#[unsafe(no_mangle)]
static stel_abi_major: c_int = wire::ABI_MAJOR;
#[unsafe(no_mangle)]
static stel_abi_minor: c_int = wire::ABI_MINOR;
