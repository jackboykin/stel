//! The interface's calls as ioctls on the drm device file: the table glue.c
//! hands the drm core, and one handler per call over the core's records
//! (`wire.rs`). Freeing and sharing are drm's own gem close and prime calls.

use core::ffi::{CStr, c_int, c_void};

use kernel::bindings;
use kernel::drm::ioctl::{IOWR, RENDER_ALLOW};
use kernel::prelude::*;
use kernel::uaccess::{UserPtr, UserSlice};

use super::card::{self, CQueue, Card, DrmDevice, DrmFile, Open, SubmitTry, errno, from_errno};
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
        va: *mut u64,
        map_offset: *mut u64,
        bytes: *mut u64,
        host: *mut bool,
        writable: *mut bool,
    ) -> c_int;
    fn stel_glue_wait(
        dev: *mut DrmDevice,
        queue: *mut CQueue,
        value: u64,
        timeout_ns: u64,
    ) -> i64;
    fn stel_glue_sync_file(
        dev: *mut DrmDevice,
        queue: *mut CQueue,
        value: u64,
    ) -> c_int;
    fn stel_glue_watch(dev: *mut DrmDevice);
}

struct Refusal {
    why: Option<Error>,
    code: c_int,
}

impl From<Error> for Refusal {
    fn from(e: Error) -> Self {
        Self {
            code: errno(&e),
            why: Some(e),
        }
    }
}

impl Refusal {
    fn woken(what: &'static str, code: c_int) -> Self {
        let again = code == ERESTARTSYS.to_errno();
        Self {
            why: (!again).then(|| from_errno(what, code)),
            code,
        }
    }
}

struct On<'a> {
    card: &'a Card,
    open: &'a Open,
    dev: *mut DrmDevice,
    file: *mut DrmFile,
}

fn info(on: &On<'_>, r: &mut Info) -> Result<(), Refusal> {
    let want = size_of::<DeviceProps>();
    r.free_vram = card::free_vram(on.card)?;
    // SAFETY: `dev` is the ioctl's live drm device.
    r.host_bytes = unsafe { stel_glue_host_bytes(on.dev) };
    let room = r.props_bytes as usize;
    r.props_bytes = want as u32;
    if r.props == 0 && room == 0 {
        return Ok(());
    }
    if room < want {
        return Err(ErrorKind::InvalidArgument
            .at("props buffer bytes", 0u8, r.props_bytes)
            .want(want)
            .into());
    }
    let props = card::props_ref(on.card);
    // SAFETY: `DeviceProps` is `repr(C)` plain data; its bytes are its value.
    let bytes = unsafe { core::slice::from_raw_parts((props as *const DeviceProps).cast::<u8>(), want) };
    UserSlice::new(UserPtr::from_addr(r.props as usize), want)
        .writer()
        .write_slice(bytes)
        .map_err(|_| {
            ErrorKind::InvalidArgument
                .at("props buffer", r.props, 0u8)
                .want(want)
                .into()
        })
}

fn read_ledger(on: &On<'_>, r: &mut ReadLedger) -> Result<(), Refusal> {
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
            .want(want)
            .into());
    }
    let refused = |_| ErrorKind::InvalidArgument.at("ledger buffer", r.words, 0u8);
    let mut to = UserSlice::new(UserPtr::from_addr(r.words as usize), want * 8).writer();
    let mut words = card::ledger(on.card).words();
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

fn placement(on: &On<'_>, handle: u32) -> Result<Placement, Error> {
    card::check_open(on.card, on.open)?;
    let mut at = Placement {
        handle,
        flags: 0,
        va: 0,
        bytes: 0,
        map_offset: 0,
    };
    let (mut host, mut writable) = (false, true);
    // SAFETY: `file` is the call's; the outputs are writable.
    let ret = unsafe {
        stel_glue_bo_lookup(
            on.file,
            handle,
            &mut at.va,
            &mut at.map_offset,
            &mut at.bytes,
            &mut host,
            &mut writable,
        )
    };
    if ret != 0 {
        return Err(ErrorKind::InvalidArgument.at("gem handle", handle, ret as u32));
    }
    if host {
        at.flags |= wire::MEMORY_HOST;
    }
    if !writable {
        at.flags |= wire::MEMORY_READ_ONLY;
    }
    Ok(at)
}

fn alloc(on: &On<'_>, r: &mut Alloc) -> Result<(), Refusal> {
    let host = r.flags & wire::ALLOC_HOST != 0;
    let contiguous = r.flags & wire::ALLOC_CONTIGUOUS != 0;
    if r.bytes == 0 || (r.flags & !wire::ALLOC_FLAGS) != 0 || (host && contiguous) {
        return Err(ErrorKind::InvalidArgument.at("alloc args", r.bytes, r.flags).into());
    }
    let mut handle = 0u32;
    let uncached = r.flags & wire::ALLOC_UNCACHED != 0;
    // SAFETY: `file` is the call's; `handle` is writable.
    let ret = unsafe {
        stel_glue_bo_create(on.file, r.bytes, host, contiguous, uncached, &mut handle)
    };
    if ret != 0 {
        return Err(from_errno("gem object create", ret).into());
    }
    r.out = placement(on, handle)?;
    Ok(())
}

fn memory(on: &On<'_>, r: &mut Memory) -> Result<(), Refusal> {
    r.at = placement(on, r.at.handle)?;
    Ok(())
}

fn queue_create(on: &On<'_>, r: &mut QueueCreate) -> Result<(), Refusal> {
    (r.id, r.fence_offset) = card::queue_create(on.card, on.open, on.file, r.engine()?)?;
    Ok(())
}

fn queue_destroy(on: &On<'_>, r: &mut QueueDestroy) -> Result<(), Refusal> {
    Ok(card::queue_destroy(on.card, on.open, on.file, r.id)?)
}

fn flush_hdp(on: &On<'_>, _: &mut FlushHdp) -> Result<(), Refusal> {
    Ok(card::flush_open_hdp(on.card, on.open)?)
}

fn buffers(r: &Submit) -> Result<KVec<IndirectBuffer>, Error> {
    let count = r.count as usize;
    // Bounded before the buffer list is read in, which it sizes.
    if count > MAX_IBS {
        return Err(ErrorKind::InvalidArgument
            .at("indirect buffers per submission", 0u8, count)
            .want(MAX_IBS));
    }
    if count > 0 && r.ibs == 0 {
        return Err(ErrorKind::InvalidArgument.at("submit ibs pointer", 0u8, count));
    }
    let full = |_| ErrorKind::OutOfMemory.at("submit ib buffer", 0u8, count);
    let mut ibs = KVec::with_capacity(count, GFP_KERNEL).map_err(full)?;
    let bytes = count * size_of::<WireIb>();
    let mut reader = UserSlice::new(UserPtr::from_addr(r.ibs as usize), bytes).reader();
    for i in 0..count {
        let mut raw = [0u8; size_of::<WireIb>()];
        reader
            .read_slice(&mut raw)
            .map_err(|_| ErrorKind::InvalidArgument.at("submit ib read", r.ibs, i))?;
        // SAFETY: `WireIb` is `repr(C)` plain integers of 16 bytes.
        let WireIb { va, dwords, pad } = unsafe { core::ptr::read_unaligned(raw.as_ptr().cast()) };
        if pad != 0 {
            return Err(ErrorKind::InvalidArgument.at("submit ib pad", i, pad));
        }
        ibs.push(IndirectBuffer { va, dwords }, GFP_KERNEL)
            .map_err(|_| ErrorKind::OutOfMemory.at("submit ib push", 0u8, i))?;
    }
    Ok(ibs)
}

fn submit(on: &On<'_>, r: &mut Submit) -> Result<(), Refusal> {
    let ibs = buffers(r)?;
    loop {
        match card::queue_try_submit(on.card, on.open, r.id, &ibs)? {
            SubmitTry::Submitted(seq) => {
                r.seq = seq;
                // SAFETY: `dev` is the call's.
                unsafe { stel_glue_watch(on.dev) };
                return Ok(());
            }
            SubmitTry::Full {
                fence,
                want_seq,
                err,
            } => {
                // SAFETY: `dev` is the call's; `fence` holds its queue.
                let ret = unsafe {
                    stel_glue_wait(on.dev, fence.queue, want_seq, RING_FULL_WAIT_NS)
                };
                if ret < 0 {
                    return Err(Refusal::woken("wait for ring space", ret as c_int));
                }
                if ret == 0 {
                    return Err(err.into());
                }
            }
        }
    }
}

fn wait(on: &On<'_>, r: &mut Wait) -> Result<(), Refusal> {
    let fence = card::queue_fence(on.card, on.open, r.id)?;
    if r.value > fence.submitted {
        return Err(ErrorKind::InvalidArgument
            .at("wait seq submitted", 0u8, r.value)
            .want(fence.submitted)
            .into());
    }
    // SAFETY: `dev` is the call's; `fence` holds its queue.
    let ret = unsafe { stel_glue_wait(on.dev, fence.queue, r.value, r.timeout_ns) };
    if ret < 0 {
        return Err(Refusal::woken("wait for fence", ret as c_int));
    }
    r.reached = ret as u32;
    Ok(())
}

fn sync_file(on: &On<'_>, r: &mut SyncFile) -> Result<(), Refusal> {
    let fence = card::queue_fence(on.card, on.open, r.id)?;
    if r.seq > fence.submitted {
        return Err(ErrorKind::InvalidArgument
            .at("sync file seq submitted", 0u8, r.seq)
            .want(fence.submitted)
            .into());
    }
    // SAFETY: `dev` is the call's; `fence` holds its queue until the
    // file's fence is listed.
    let fd = unsafe { stel_glue_sync_file(on.dev, fence.queue, r.seq) };
    if fd < 0 {
        return Err(from_errno("sync file", fd).into());
    }
    r.fd = fd as u32;
    Ok(())
}

trait Call: Record {
    const NUMBER: u32;
    const NAME: &'static CStr;

    fn run(&mut self, on: &On<'_>) -> Result<(), Refusal>;
    fn err(&mut self) -> &mut WireError;
}

unsafe extern "C" fn handle<T: Call>(
    dev: *mut bindings::drm_device,
    data: *mut c_void,
    file: *mut bindings::drm_file,
) -> c_int {
    // SAFETY: the drm core copied in a record of this call's size.
    let r = unsafe { &mut *data.cast::<T>() };
    let (dev, file) = (dev.cast::<DrmDevice>(), file.cast::<DrmFile>());
    // SAFETY: the drm core passes its device and file, and glue.c sets the
    // card and the open before the one registers and the other opens.
    let on = unsafe {
        On {
            card: card::from_c(stel_glue_card(dev).cast()),
            open: card::open_from_c(stel_glue_open(file).cast()),
            dev,
            file,
        }
    };
    let ran = match r.check_unfilled() {
        Ok(()) => r.run(&on),
        Err(e) => Err(e.into()),
    };
    let Err(Refusal { why, code }) = ran else {
        return 0;
    };
    if let Some(e) = why {
        *r.err() = WireError::new(e);
    }
    code
}

const fn desc<T: Call>() -> bindings::drm_ioctl_desc {
    bindings::drm_ioctl_desc {
        cmd: IOWR::<T>(bindings::DRM_COMMAND_BASE + T::NUMBER),
        flags: RENDER_ALLOW,
        func: Some(handle::<T>),
        name: T::NAME.as_ptr().cast(),
    }
}

#[repr(transparent)]
pub(crate) struct Table([bindings::drm_ioctl_desc; wire::CALLS as usize]);

// SAFETY: the table is immutable and its names are static strings.
unsafe impl Sync for Table {}

macro_rules! calls {
    ($($number:ident $name:literal: $record:ident => $run:ident,)+) => {
        $(impl Call for $record {
            const NUMBER: u32 = wire::$number;
            const NAME: &'static CStr = $name;

            fn run(&mut self, on: &On<'_>) -> Result<(), Refusal> {
                $run(on, self)
            }

            fn err(&mut self) -> &mut WireError {
                &mut self.err
            }
        })+

        #[unsafe(no_mangle)]
        static stel_ioctls: Table = Table([$(desc::<$record>(),)+]);
    };
}

calls! {
    INFO c"STEL_INFO": Info => info,
    ALLOC c"STEL_ALLOC": Alloc => alloc,
    MEMORY c"STEL_MEMORY": Memory => memory,
    QUEUE_CREATE c"STEL_QUEUE_CREATE": QueueCreate => queue_create,
    QUEUE_DESTROY c"STEL_QUEUE_DESTROY": QueueDestroy => queue_destroy,
    SUBMIT c"STEL_SUBMIT": Submit => submit,
    WAIT c"STEL_WAIT": Wait => wait,
    FLUSH_HDP c"STEL_FLUSH_HDP": FlushHdp => flush_hdp,
    SYNC_FILE c"STEL_SYNC_FILE": SyncFile => sync_file,
    LEDGER c"STEL_LEDGER": ReadLedger => read_ledger,
}

#[unsafe(no_mangle)]
static stel_num_ioctls: c_int = wire::CALLS as c_int;

#[unsafe(no_mangle)]
static stel_abi_major: c_int = wire::ABI_MAJOR;
#[unsafe(no_mangle)]
static stel_abi_minor: c_int = wire::ABI_MINOR;
