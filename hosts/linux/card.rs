//! The card behind its mutex, the opens of its device file, and the C
//! entries glue.c calls (`stel.h`).
//!
//! The control half of the core takes `&mut`; here that is the card's one
//! mutex, which every entry takes except the interrupt's and the lock-free
//! generation/fault probes. An open's state is touched only under that mutex
//! too. The interrupt half is a copy of the core's `IrqHandler`, `Plugs` and
//! the bars, owned by the interrupt handler alone (replaced only while the
//! irq is disabled during mode1 recovery), and the lit display's `Scan`, which any
//! context reads: glue.c lets none change what blanks it watches while the
//! interrupt handler runs. A reset wipes the display, so the scan the
//! firmware's display had is the only one there is, and it ends where the
//! first reset shuts the card down.
//!
//! A call's error goes back to its caller, and is logged only for debugging,
//! so no caller can fill the log.

use core::cell::UnsafeCell;
use core::ffi::{c_int, c_void};
use core::fmt::{self, Write};
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use kernel::bindings;
use kernel::prelude::*;
use kernel::sync::{Mutex, MutexGuard};
use pin_init::PinInit;

use super::platform::{Bars, Kp, Show};
use super::stel::bits::Bits;
use super::stel::dcn::v4_1_0::{Scan, Seen};
use super::stel::device::{CURSOR_SIDE, CursorAt, Device, Pipe, Plug, Plugs, VideoStep, Work};
use super::stel::error::{Error, ErrorKind};
use super::stel::iface::{Engine, MAX_QUEUES};
use super::stel::ih::v7_0::{IH_RING_ENTRIES, IrqEvent, IrqHandler};
use super::stel::mem::{BLOCK_SIZE, VramBlock};
use super::stel::platform::{Bar, Platform, Step, pause_until};
use super::stel::pm4::{IndirectBuffer, MAX_GFX_QUEUE_SLOTS, OFF_FENCE, Ring};
use super::stel::edid::Mode;
use super::stel::props::{Axis, DeviceProps, IpTable, Scanout, Timing};
use super::stel::vm::{AddressSpace, BusRun, MemType, PagePerms, VA_WINDOW_BYTES};
use super::stel::ledger::{Event, Holder, Ledger, Op};
use super::stel::step::Resume;

const STEL_IRQ_FENCE: u32 = 1 << 0;
const STEL_IRQ_FLIP: u32 = 1 << 1;
const STEL_IRQ_FAULT: u32 = 1 << 2;
const STEL_IRQ_BLANK: u32 = 1 << 3;
const STEL_IRQ_VIDEO: u32 = 1 << 4;
const STEL_IRQ_PLUG: u32 = 1 << 5;
const STEL_IRQ_PULSE: u32 = 1 << 6;

/// The drm core's `struct drm_device`: a handle glue.c is handed back, never
/// looked into from here.
#[repr(C)]
pub(crate) struct DrmDevice {
    _opaque: [u8; 0],
}

/// The drm core's `struct drm_file`, likewise.
#[repr(C)]
pub(crate) struct DrmFile {
    _opaque: [u8; 0],
}

unsafe extern "C" {
    fn stel_glue_watch(dev: *mut DrmDevice);
    fn stel_glue_schedule_reset(dev: *mut DrmDevice);
    fn stel_glue_fence_bo_create(
        file: *mut DrmFile,
        block_out: *mut u32,
        map_offset: *mut u64,
        bo_out: *mut *mut c_void,
    ) -> c_int;
    fn stel_glue_fence_bo_release(file: *mut DrmFile, bo_ptr: *mut c_void);
    fn stel_glue_fence_bo_get(bo_ptr: *mut c_void);
    fn stel_glue_fence_bo_put(bo_ptr: *mut c_void);
    fn stel_glue_seq_write(m: *mut c_void, s: *const u8, len: usize);
}

/// Mirrors `struct stel_bars` in `stel.h`.
#[repr(C)]
pub(crate) struct CBars {
    regs: *mut u8,
    regs_len: u64,
    regs_bus: u64,
    doorbells: *mut u8,
    doorbells_len: u64,
    doorbells_bus: u64,
    vram: *mut u8,
    vram_len: u64,
    vram_bus: u64,
}

/// Mirrors `struct stel_mode` in `stel.h`.
#[repr(C)]
pub(crate) struct CMode {
    fb_offset: u64,
    pitch_bytes: u32,
    clock_khz: u32,
    hdisplay: u32,
    hsync_start: u32,
    hsync_end: u32,
    htotal: u32,
    vdisplay: u32,
    vsync_start: u32,
    vsync_end: u32,
    vtotal: u32,
    hsync_low: bool,
    vsync_low: bool,
}

#[unsafe(export_name = "stel_block_bytes")]
static STEL_BLOCK_BYTES: u64 = BLOCK_SIZE;
#[unsafe(export_name = "stel_va_window_bytes")]
static STEL_VA_WINDOW_BYTES: u64 = VA_WINDOW_BYTES;
#[unsafe(export_name = "stel_off_fence")]
static STEL_OFF_FENCE: u64 = OFF_FENCE;
#[unsafe(export_name = "stel_blanks")]
static STEL_BLANKS: u32 = Scan::BLANKS;
#[unsafe(export_name = "stel_cursor_side")]
static STEL_CURSOR_SIDE: u32 = CURSOR_SIDE as u32;

/// The card's queue slots, free and taken. Those past the last there is
/// are taken from the start.
type Slots = Bits<2>;
const _: () = assert!(MAX_GFX_QUEUE_SLOTS <= 2 * 64);

#[derive(Clone, Copy, PartialEq, Eq)]
enum CardState {
    Down,
    Live,
    Dead,
    Resetting,
    Failed,
}

impl CardState {
    const fn has_dev(self) -> bool {
        matches!(self, Self::Live | Self::Dead | Self::Resetting)
    }
}

struct Inner {
    /// Initialized in place by `Device::bring_up_in_place` and torn down in
    /// place at shutdown/reset so the several-KiB device never lives on the stack.
    dev: MaybeUninit<Device<Kp>>,
    state: CardState,
    /// Monotonic generation bumped on every mode1 reset; pre-reset opens and
    /// BOs see a mismatch and never touch the new generation's hardware state.
    epoch: u64,
    queue_slots: Slots,
    last_end: KVec<u8>,
}

impl Inner {
    /// Shut a live device down, which resets the card. Whether the card was
    /// reset, or was down already, and so reaches no host memory.
    fn shut_down(&mut self) -> bool {
        if !self.state.has_dev() {
            return true;
        }
        self.state = CardState::Down;
        // SAFETY: `dev` was initialized by `bring_up_in_place` while `state.has_dev()`.
        match unsafe { Device::shutdown_in_place(&mut self.dev) } {
            Ok(()) => true,
            Err(e) => {
                pr_err!("shutdown: {}\n", Show(e));
                false
            }
        }
    }
    fn hand_off(&mut self) -> bool {
        if self.state != CardState::Live {
            return self.shut_down();
        }
        self.state = CardState::Down;
        // SAFETY: `dev` was initialized by `bring_up_in_place` while `state.has_dev()`.
        match unsafe { Device::handoff_in_place(&mut self.dev) } {
            Ok(()) => true,
            Err(e) => {
                pr_err!("handoff, so a shutdown: {}\n", Show(e));
                false
            }
        }
    }
    fn halt(&mut self) {
        if !self.state.has_dev() {
            return;
        }
        // SAFETY: `dev` is initialized while `state.has_dev()` is true.
        if let Err(e) = unsafe { self.dev.assume_init_mut() }.halt() {
            pr_err!("halt: {}\n", Show(e));
        }
        self.state = CardState::Dead;
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if self.state.has_dev() {
            self.state = CardState::Down;
            // SAFETY: `dev` is initialized while `state.has_dev()` is true.
            unsafe { core::ptr::drop_in_place(self.dev.as_mut_ptr()) };
        }
    }
}

#[pin_data]
pub(crate) struct Card {
    #[pin]
    inner: Lock<Inner>,
    /// Serializes scheduler users across card lock releases.
    /// Taken before the card, never with the display lock or across a BO put.
    /// The watch helps under the card lock alone; reset never waits here.
    #[pin]
    admission: Lock<()>,
    /// Take before the card lock. Withdraw the pipe before modeset or reset.
    #[pin]
    display: Lock<Option<Pipe>>,
    live_gen: AtomicU64,
    fault_pending: AtomicBool,
    /// Populated once during initial bring-up before `Card` is published; immutable
    /// thereafter so `INFO` reads it without copying onto the stack or locking.
    props: UnsafeCell<MaybeUninit<DeviceProps>>,
    irq: UnsafeCell<Option<IrqHandler>>,
    plugs: UnsafeCell<Option<Plugs>>,
    /// The lit display's scan: written once before publication, and read
    /// only while `scanning`.
    scan: UnsafeCell<Option<Scan>>,
    scanning: AtomicBool,
    pdev: *mut bindings::pci_dev,
    drm: *mut DrmDevice,
    bars: Bars,
    ledger: Ledger,
}

// SAFETY: `inner` is behind its mutex; `irq` and `plugs` are touched only by the interrupt
// handler (or while the irq is disabled during reset); `props` and `scan` are
// written once before publication and read-only afterward; `live_gen`,
// `fault_pending` and `scanning` are atomics.
unsafe impl Sync for Card {}
// SAFETY: as above; nothing here is tied to a thread.
unsafe impl Send for Card {}

struct Mapping {
    key: u64,
    va: u64,
    count: u32,
}

struct LiveQueue {
    work: Work,
    fence_bo: *mut c_void,
}

impl LiveQueue {
    fn end(
        self,
        dev: &mut Device<Kp>,
        slots: &mut Slots,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        match self.work {
            Work::Graphics(ring) => {
                let card_slot = ring.queue().slot.into();
                dev.destroy_gfx_queue_unmapped(ring.into_queue(), space)?;
                slots.clear(card_slot);
            }
            Work::Video(q) => _ = dev.destroy_video_queue_unmapped(q, space)?,
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpaceState {
    Absent,
    Live,
}

struct OpenState {
    space: MaybeUninit<AddressSpace>,
    state: SpaceState,
    epoch: u64,
    queues: [Option<LiveQueue>; MAX_QUEUES],
    maps: KVec<Mapping>,
}

impl OpenState {
    /// Whether the space may be worked on: not once the card has reset
    /// since the space was made, which never turns back.
    fn usable(&self, epoch: u64) -> bool {
        self.state == SpaceState::Live && self.epoch == epoch
    }
}

struct OpenParts<'a> {
    space: &'a mut AddressSpace,
    queues: &'a mut [Option<LiveQueue>; MAX_QUEUES],
    maps: &'a mut KVec<Mapping>,
}

pub(crate) struct Open {
    st: UnsafeCell<OpenState>,
}

pub(crate) enum SubmitTry {
    Submitted(u64),
    Full {
        fence: Fence,
        want_seq: u64,
        err: Error,
    },
}

impl Card {
    fn scan(&self) -> Option<&Scan> {
        if !self.scanning.load(Ordering::Acquire) {
            return None;
        }
        // SAFETY: written before the card was published, and since only by
        // a retime, while `scanning` is clear and the interrupt held off.
        unsafe { &*self.scan.get() }.as_ref()
    }

    fn lock(&self, op: Op) -> Held<'_, Inner> {
        self.inner.take(&self.ledger, op)
    }

    fn admit(&self, op: Op) -> Held<'_, ()> {
        self.admission.take(&self.ledger, op)
    }

    fn kp(&self) -> Kp {
        Kp {
            pdev: self.pdev,
            bars: self.bars,
            ledger: &raw const self.ledger,
            resume: Resume::new(),
        }
    }

    fn pipe(&self, op: Op) -> Held<'_, Option<Pipe>> {
        self.display.take(&self.ledger, op)
    }

    fn watch_soon(&self) {
        // SAFETY: `self.drm` outlives `Card`.
        unsafe { stel_glue_watch(self.drm) };
    }

    fn on_pipe<R>(
        &self,
        op: Op,
        f: impl FnOnce(&Pipe, &Kp, &IpTable) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let shown = self.pipe(op);
        let pipe = (*shown).ok_or(ErrorKind::Unsupported.at("a lit pipe", 0u8, 0u8))?;
        f(&pipe, &self.kp(), &props_ref(self).ips)
    }

    fn with<R>(
        &self,
        op: Op,
        f: impl FnOnce(&mut Device<Kp>, &mut Slots, u64) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let mut g = self.lock(op);
        let Inner {
            dev,
            state,
            epoch,
            queue_slots,
            ..
        } = &mut *g;
        if matches!(state, CardState::Resetting | CardState::Dead | CardState::Failed)
            || self.fault_pending.load(Ordering::Acquire)
        {
            return Err(ErrorKind::Lost.at("card healthy", 0u8, 0u8));
        }
        if *state == CardState::Down {
            return Err(ErrorKind::InvalidArgument.at("card is up", 0u8, 0u8));
        }
        // SAFETY: `dev` is initialized while `state` is `CardState::Live`.
        let dev = unsafe { dev.assume_init_mut() };
        let r = f(dev, queue_slots, *epoch);
        self.ended(state, dev.ended());
        r
    }

    /// Once the core's device has ended (`Device::ended`), this generation
    /// of the card is asked nothing more and a reset is scheduled.
    fn ended(&self, state: &mut CardState, ended: bool) {
        if ended && *state == CardState::Live {
            *state = CardState::Dead;
            self.fault_pending.store(true, Ordering::Release);
            // SAFETY: `self.drm` outlives `Card`.
            unsafe { stel_glue_schedule_reset(self.drm) };
        }
    }

    /// GEM holds the BO across retries. Publish the VA only after invalidation.
    fn change_vm(
        &self,
        op: Op,
        o: &Open,
        begin: impl FnOnce(&mut Device<Kp>, &mut AddressSpace, u64) -> Result<Option<Mapping>, Error>,
    ) -> Result<(), Error> {
        let mut start = Some(begin);
        let mut publish = None;
        let full = |_| ErrorKind::OutOfMemory.at("mapping record", 0u8, 0u8);
        loop {
            let first = start.is_some();
            let step = self.with_open(op, o, |dev, _, epoch, OpenParts { space, maps, .. }| {
                if let Some(f) = start.take() {
                    if matches!(op, Op::Map) {
                        maps.reserve(1, GFP_KERNEL).map_err(full)?;
                    }
                    publish = f(dev, space, epoch)?;
                }
                let step = dev.poll_vm(space)?;
                if matches!(step, Step::Ready(())) && let Some(m) = publish.take() {
                    maps.push(m, GFP_KERNEL).map_err(full)?;
                }
                Ok(step)
            })?;
            let Step::RetryAt(at) = step else { return Ok(()) };
            if first {
                self.watch_soon();
            }
            pause_until(&self.kp(), at);
        }
    }

    fn with_open<R>(
        &self,
        op: Op,
        open: &Open,
        f: impl FnOnce(&mut Device<Kp>, &mut Slots, u64, OpenParts<'_>) -> Result<R, Error>,
    ) -> Result<R, Error> {
        self.with(op, |dev, slots, epoch| {
            // SAFETY: an open's state is reached only here, under the card's mutex.
            let st = unsafe { &mut *open.st.get() };
            if st.state == SpaceState::Absent {
                return Err(ErrorKind::InvalidArgument.at("open address space live", 0u8, 0u8));
            }
            if !st.usable(epoch) {
                return Err(ErrorKind::Lost.at("open address space", st.epoch, epoch));
            }
            // SAFETY: `st.space` is initialized while the space is live.
            let space = unsafe { st.space.assume_init_mut() };
            let parts = OpenParts {
                space,
                queues: &mut st.queues,
                maps: &mut st.maps,
            };
            f(dev, slots, epoch, parts)
        })
    }
}

pub(crate) fn errno(e: &Error) -> c_int {
    let code = match e.kind {
        ErrorKind::InvalidArgument | ErrorKind::MappingConflict => EINVAL,
        ErrorKind::OutOfVram | ErrorKind::OutOfMemory => ENOMEM,
        ErrorKind::AddressSpaceFull | ErrorKind::PasidsExhausted => ENOSPC,
        ErrorKind::QueueFull => EBUSY,
        ErrorKind::Unsupported | ErrorKind::UnsupportedHardware => EOPNOTSUPP,
        ErrorKind::FirmwareMissing => ENOENT,
        ErrorKind::PspTimeout
        | ErrorKind::SmuTimeout
        | ErrorKind::GmcTimeout
        | ErrorKind::GcTimeout
        | ErrorKind::MesTimeout
        | ErrorKind::QueueTimeout
        | ErrorKind::DisplayTimeout => ETIMEDOUT,
        _ => EIO,
    };
    code.to_errno()
}

pub(crate) fn from_errno(what: &'static str, ret: c_int) -> Error {
    let kind = if ret == ENOMEM.to_errno() {
        ErrorKind::OutOfVram
    } else if ret == ENOSPC.to_errno() {
        ErrorKind::AddressSpaceFull
    } else if ret == EIO.to_errno() || ret == ENODEV.to_errno() {
        ErrorKind::Lost
    } else if ret == EINVAL.to_errno() {
        ErrorKind::InvalidArgument
    } else {
        ErrorKind::PlatformIo
    };
    kind.at(what, 0u8, ret as u32)
}

fn card<'a>(p: *mut Card) -> &'a Card {
    // SAFETY: glue.c passes the pointer `stel_card_bring_up` returned, until
    // `stel_card_free`.
    unsafe { &*p }
}

fn open<'a>(p: *mut Open) -> &'a Open {
    // SAFETY: glue.c passes the pointer `stel_open_new` returned, until
    // `stel_open_free`.
    unsafe { &*p }
}

struct BroughtUp {
    irq: IrqHandler,
    scan: Option<Scan>,
    pipe: Option<Pipe>,
    plugs: Plugs,
}

#[inline(never)]
fn bring_up_into(
    inner: &mut Inner,
    props_out: Option<*mut DeviceProps>,
    kp: Kp,
) -> Result<BroughtUp, Error> {
    Device::bring_up_in_place(&mut inner.dev, kp)?;
    inner.state = CardState::Live;
    // SAFETY: `inner.dev` was just initialized by `bring_up_in_place`.
    let dev = unsafe { inner.dev.assume_init_ref() };
    if let Some(out) = props_out {
        // SAFETY: `out` points to `Card.props`, exclusive before initial publication.
        unsafe { core::ptr::copy_nonoverlapping(dev.props(), out, 1) };
    }
    Ok(BroughtUp {
        irq: dev.irq_handler(),
        scan: dev.scan(),
        pipe: dev.pipe().ok(),
        plugs: dev.plugs(),
    })
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_bring_up(
    pdev: *mut bindings::pci_dev,
    drm: *mut DrmDevice,
    b: *const CBars,
) -> *mut Card {
    // SAFETY: glue.c passes its bars, mapped for the card's lifetime.
    let b = unsafe { &*b };
    // SAFETY: as above.
    let bars = unsafe {
        Bars {
            regs: Bar::new(b.regs, b.regs_len as usize),
            doorbells: Bar::new(b.doorbells, b.doorbells_len as usize),
            doorbells_bus: b.doorbells_bus,
            vram: Bar::new(b.vram, b.vram_len as usize),
        }
    };
    let init = pin_init!(Card {
        display <- Lock::new(kernel::new_mutex!(None)),
        admission <- Lock::new(kernel::new_mutex!(())),
        inner <- Lock::new(kernel::new_mutex!(Inner {
            dev: MaybeUninit::uninit(),
            state: CardState::Down,
            epoch: 1,
            queue_slots: Slots::clear_below(MAX_GFX_QUEUE_SLOTS),
            last_end: KVec::new(),
        })),
        live_gen: AtomicU64::new(1),
        fault_pending: AtomicBool::new(false),
        props: UnsafeCell::new(MaybeUninit::uninit()),
        irq: UnsafeCell::new(None),
        plugs: UnsafeCell::new(None),
        scan: UnsafeCell::new(None),
        scanning: AtomicBool::new(false),
        pdev,
        drm,
        bars,
        ledger <- pin_init::init_zeroed(),
    });
    let Ok(boxed) = KBox::pin_init(init, GFP_KERNEL) else {
        pr_err!("no memory for the card\n");
        return core::ptr::null_mut();
    };
    // SAFETY: the card is never moved out of its box; C holds it by pointer.
    let p = KBox::into_raw(unsafe { Pin::into_inner_unchecked(boxed) });
    let c = card(p);
    // SAFETY: `props` is exclusive before `Card` is published.
    let props_ptr = unsafe { (*c.props.get()).as_mut_ptr() };
    let up = bring_up_into(&mut c.lock(Op::BringUp), Some(props_ptr), c.kp());
    match up {
        Ok(BroughtUp {
            irq,
            scan,
            pipe,
            plugs,
        }) => {
            *c.pipe(Op::Publish) = pipe;
            // SAFETY: the interrupt is not requested until this returns, and
            // the card is not yet published.
            unsafe {
                *c.irq.get() = Some(irq);
                *c.scan.get() = scan;
                *c.plugs.get() = Some(plugs);
            };
            c.scanning.store(scan.is_some(), Ordering::Release);
            p
        }
        Err(_) => {
            stel_card_free(p);
            core::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_gen(p: *mut Card) -> u64 {
    card(p).live_gen.load(Ordering::Acquire)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_faulting(p: *mut Card) -> bool {
    card(p).fault_pending.load(Ordering::Acquire)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_begin_reset(p: *mut Card) -> u64 {
    let c = card(p);
    let mut pipe = c.pipe(Op::Empty);
    let mut g = c.lock(Op::Reset);
    let faulted = c.fault_pending.load(Ordering::Acquire);
    if !g.state.has_dev() || (g.state != CardState::Dead && !faulted) {
        return 0;
    }
    // Refuse flips now: reset removes the blank that would signal completion.
    *pipe = None;
    let Inner {
        dev,
        state: card_state,
        last_end,
        ..
    } = &mut *g;
    // SAFETY: `dev` is initialized while `card_state.has_dev()` is true.
    let dev = unsafe { dev.assume_init_ref() };
    let state = dev.state();
    let why = match (state.cause, *card_state == CardState::Dead) {
        (Some(e), _) => Why::EndedBy(e),
        (None, false) => Why::Fault,
        (None, true) => Why::Ended,
    };
    dev.log_state(format_args!("reset: {why}"), &state);
    last_end.clear();
    let mut text = Text(last_end);
    _ = writeln!(text, "reset: {why}");
    for line in state.lines() {
        _ = writeln!(text, "{line}");
    }
    _ = write!(text, "{}", c.ledger);

    let retired = g.epoch;
    g.epoch = g.epoch.wrapping_add(1);
    c.live_gen.store(g.epoch, Ordering::Release);
    g.state = CardState::Resetting;
    retired
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_finish_reset(p: *mut Card, reset_ok: *mut bool) -> c_int {
    let c = card(p);
    let mut g = c.lock(Op::Reset);
    if g.state != CardState::Resetting {
        // SAFETY: glue.c passes a writable `reset_ok`.
        unsafe { reset_ok.write(false) };
        return EINVAL.to_errno();
    }
    // Shutting the card down resets it, which wipes the display: its scan
    // ends here, for good.
    c.scanning.store(false, Ordering::Release);
    let ok = g.shut_down();
    // SAFETY: glue.c passes a writable `reset_ok`.
    unsafe { reset_ok.write(ok) };
    g.queue_slots = Slots::clear_below(MAX_GFX_QUEUE_SLOTS);
    match bring_up_into(&mut g, None, c.kp()) {
        Ok(BroughtUp { irq, plugs, .. }) => {
            // SAFETY: caller disabled the card's IRQ line across reset.
            unsafe { (*c.irq.get(), *c.plugs.get()) = (Some(irq), Some(plugs)) };
            c.fault_pending.store(false, Ordering::Release);
            0
        }
        Err(e) => {
            g.state = CardState::Failed;
            c.fault_pending.store(false, Ordering::Release);
            errno(&e)
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_shut_down(p: *mut Card) -> bool {
    let c = card(p);
    c.scanning.store(false, Ordering::Release);
    *c.pipe(Op::Empty) = None;
    c.lock(Op::ShutDown).shut_down()
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_hand_off(p: *mut Card) -> bool {
    let c = card(p);
    c.scanning.store(false, Ordering::Release);
    *c.pipe(Op::Empty) = None;
    c.lock(Op::ShutDown).hand_off()
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_halt(p: *mut Card) {
    let c = card(p);
    c.scanning.store(false, Ordering::Release);
    *c.pipe(Op::Empty) = None;
    c.lock(Op::ShutDown).halt();
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_free(p: *mut Card) {
    // SAFETY: the pointer came from `KBox::into_raw` in `stel_card_bring_up`,
    // and glue.c calls this once, when the drm device and its last file go.
    drop(unsafe { KBox::from_raw(p) });
}

const IRQ_BATCH: usize = 16;

#[unsafe(no_mangle)]
extern "C" fn stel_card_irq(p: *mut Card) -> u32 {
    let card = card(p);
    // SAFETY: only the interrupt handler reaches `irq`, never concurrently.
    let Some(irq) = (unsafe { &mut *card.irq.get() }) else {
        return 0;
    };
    // SAFETY: as `irq`.
    let plugs = unsafe { *card.plugs.get() };
    let mut events = [IrqEvent {
        client_id: 0,
        src_id: 0,
        ring_id: 0,
        vmid: 0,
        pasid: 0,
        src_data: [0; 4],
    }; IRQ_BATCH];
    let scan = card.scan();
    let mut seen = 0u32;
    // A full ring is the most there can be; what arrives meanwhile raises the
    // rearmed msi again rather than holding this cpu in the handler.
    for _ in 0..IH_RING_ENTRIES.div_ceil(IRQ_BATCH) {
        let d = irq.poll(&card.bars, &mut events);
        if d.events == 0 && !d.lost {
            break;
        }
        if d.lost && card.ledger.befell(Event::Overflow) == 0 {
            pr_warn!("irq: ring overflowed, events lost; stel_state counts each time\n");
        }
        if d.lost {
            // Any lost wakes the fence waiters, who each read their own
            // word, and may have been the display's: a blank heard of
            // twice is one all the same, and the pipe says of its flip. A
            // trap lost leaves the video ring free with no one told.
            seen |= STEL_IRQ_FENCE | STEL_IRQ_VIDEO;
            if let Some(scan) = scan {
                seen |= STEL_IRQ_BLANK;
                if scan.recover(&card.bars) {
                    seen |= STEL_IRQ_FLIP;
                }
            }
        }
        for ev in &events[..d.events] {
            if let Some(plug) = plugs.and_then(|plugs| plugs.take(&card.bars, ev)) {
                seen |= match plug {
                    Plug::Line { connector, up: true } => {
                        pr_info!("connector {}: sink came\n", connector);
                        STEL_IRQ_PLUG
                    }
                    Plug::Line { connector, up: false } => {
                        pr_info!("connector {}: sink gone\n", connector);
                        STEL_IRQ_PLUG
                    }
                    Plug::Pulse { connector } => {
                        pr_info!("connector {}: sink pulsed\n", connector);
                        STEL_IRQ_PULSE
                    }
                };
                continue;
            }
            seen |= match scan.and_then(|scan| scan.take(&card.bars, ev)) {
                Some(Seen::Blank) => STEL_IRQ_BLANK,
                Some(Seen::Flip) => STEL_IRQ_FLIP,
                None => STEL_IRQ_FENCE,
            };
            if ev.is_video_trap() {
                seen |= STEL_IRQ_VIDEO;
            }
            if ev.is_gfx_vm_fault() {
                _ = card.ledger.befell(Event::Fault);
                if !card.fault_pending.swap(true, Ordering::AcqRel) {
                    pr_err!(
                        "irq: gfx vm fault pasid={} vmid={} va={:#x} flags={:#x}; scheduling mode1 reset\n",
                        ev.pasid,
                        ev.vmid,
                        ev.fault_va(),
                        ev.src_data[1],
                    );
                }
                seen |= STEL_IRQ_FAULT;
            }
        }
    }
    seen
}

/// Have the lit display's blanks raise interrupts, or none. Not while
/// `stel_card_irq` runs.
#[unsafe(no_mangle)]
extern "C" fn stel_card_watch_blanks(p: *mut Card, on: bool) -> c_int {
    let card = card(p);
    let Some(scan) = card.scan() else {
        return ENODEV.to_errno();
    };
    scan.watch_blanks(&card.bars, on);
    0
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_blanks(p: *mut Card) -> u32 {
    let card = card(p);
    card.scan().map_or(0, |scan| scan.blanks(&card.bars))
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_position(p: *mut Card, line: *mut u32, pixel: *mut u32) -> c_int {
    let card = card(p);
    let Some(scan) = card.scan() else {
        return ENODEV.to_errno();
    };
    let at = scan.position(&card.bars);
    // SAFETY: glue.c passes two writable words.
    unsafe { (line.write(at.line.into()), pixel.write(at.pixel.into())) };
    0
}

/// Have the lit display's timing generator sum each frame it sends, or
/// stop. One caller at a time.
#[unsafe(no_mangle)]
extern "C" fn stel_card_watch_crc(p: *mut Card, on: bool) -> c_int {
    let card = card(p);
    let Some(scan) = card.scan() else {
        return ENODEV.to_errno();
    };
    scan.watch_crc(&card.bars, on);
    0
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_crc(p: *mut Card, sums: *mut [u32; 3]) -> c_int {
    let card = card(p);
    let Some(scan) = card.scan() else {
        return ENODEV.to_errno();
    };
    // SAFETY: glue.c passes three writable words.
    unsafe { sums.write(scan.crc(&card.bars).map(u32::from)) };
    0
}

fn mode_of(m: &CMode) -> Option<Mode> {
    let axis = |[active, sync_start, sync_end, total]: [u32; 4]| {
        let fit = |n: u32| u16::try_from(n).ok();
        Some(Axis {
            total: fit(total)?,
            active: fit(active)?,
            front_porch: fit(sync_start.checked_sub(active)?)?,
            sync: fit(sync_end.checked_sub(sync_start)?)?,
        })
    };
    Some(Mode {
        timing: Timing {
            pixel_clock_hz: m.clock_khz.checked_mul(1000)?,
            h: axis([m.hdisplay, m.hsync_start, m.hsync_end, m.htotal])?,
            v: axis([m.vdisplay, m.vsync_start, m.vsync_end, m.vtotal])?,
        },
        hsync_low: m.hsync_low,
        vsync_low: m.vsync_low,
    })
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_edid(p: *mut Card, buf: *mut u8, len: usize) -> c_int {
    // SAFETY: glue.c passes `len` writable bytes.
    let into = unsafe { core::slice::from_raw_parts_mut(buf, len) };
    match card(p).with(Op::Edid, |dev, _, _| dev.edid(into)) {
        Ok(n) => n as c_int,
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_plugged(p: *mut Card) -> c_int {
    match card(p).with(Op::Plugged, |dev, _, _| dev.plugged(dev.display_connector()?)) {
        Ok(up) => up.into(),
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_takes(p: *mut Card, m: *const CMode) -> c_int {
    // SAFETY: glue.c passes a readable mode.
    let Some(mode) = mode_of(unsafe { &*m }) else {
        return EINVAL.to_errno();
    };
    match card(p).with(Op::Takes, |dev, _, _| dev.takes(&mode)) {
        Ok(()) => 0,
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_settle(p: *mut Card, m: *const CMode) -> c_int {
    struct SettleWant {
        mode: Mode,
        fb_offset: u64,
        pitch_bytes: u32,
    }
    // SAFETY: glue.c passes a readable mode, or none for off.
    let want = match unsafe { m.as_ref() } {
        None => None,
        Some(m) => match mode_of(m) {
            Some(mode) => Some(SettleWant {
                mode,
                fb_offset: m.fb_offset,
                pitch_bytes: m.pitch_bytes,
            }),
            None => return EINVAL.to_errno(),
        },
    };
    let c = card(p);
    let mut shown_pipe = c.pipe(Op::Publish);
    *shown_pipe = None;
    c.scanning.store(false, Ordering::Release);
    let r = c.with(Op::Settle, |dev, _, _| {
        let shown = want.as_ref().map(|w| {
            let scanout = Scanout {
                vram_offset: w.fb_offset,
                pitch_bytes: w.pitch_bytes,
            };
            (&w.mode, scanout)
        });
        let done = dev.settle_display(shown).map(|_| ());
        *shown_pipe = dev.pipe().ok();
        Ok((done, dev.scan()))
    });
    let (done, scan) = match r {
        Ok(pair) => pair,
        Err(e) => return errno(&e),
    };
    // SAFETY: the interrupt handler is held off by glue.c, and nothing else
    // reads the scan while `scanning` is clear.
    unsafe { *c.scan.get() = scan };
    c.scanning.store(scan.is_some(), Ordering::Release);
    match done {
        Ok(()) => 0,
        Err(e) => {
            pr_err!("settle: {}\n", Show(e));
            errno(&e)
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_flip(p: *mut Card, vram_offset: u64, pitch_bytes: u32) -> c_int {
    let c = card(p);
    let r = c.on_pipe(Op::Flip, |pipe, kp, ips| {
        pipe.flip(kp, ips, vram_offset, pitch_bytes)
    });
    match r {
        Ok(()) => 0,
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_flush_hdp(p: *mut Card) -> c_int {
    match flush_hdp(card(p)) {
        Ok(()) => 0,
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_cursor(
    p: *mut Card,
    shown: bool,
    vram_offset: u64,
    x: i32,
    y: i32,
) -> c_int {
    let at = shown.then_some(CursorAt { vram_offset, x, y });
    match card(p).on_pipe(Op::Cursor, |pipe, kp, ips| pipe.cursor(kp, ips, at)) {
        Ok(()) => 0,
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_new(p: *mut Card) -> *mut Open {
    let card = card(p);
    let Ok(mut boxed) = KBox::<Open>::new_uninit(GFP_KERNEL) else {
        return core::ptr::null_mut();
    };
    let ptr = boxed.as_mut_ptr();
    // SAFETY: initialize `Open` fields in place inside the heap allocation so
    // `AddressSpace` and the 8 `Ring` slots never sit on the kernel stack.
    unsafe {
        let st = (&raw mut (*ptr).st).cast::<OpenState>();
        (&raw mut (*st).state).write(SpaceState::Absent);
        (&raw mut (*st).epoch).write(0);
        for slot in &mut (*st).queues {
            (slot as *mut Option<LiveQueue>).write(None);
        }
        (&raw mut (*st).maps).write(KVec::new());
    }
    // SAFETY: every field of `Open` is now initialized (`space` is `MaybeUninit`).
    let boxed = unsafe { boxed.assume_init() };
    let created = card.with(Op::Open, |dev, _, epoch| {
        // SAFETY: `boxed` is exclusively owned here before publication.
        let st = unsafe { &mut *boxed.st.get() };
        dev.create_address_space_in_place(&mut st.space)?;
        st.epoch = epoch;
        st.state = SpaceState::Live;
        Ok(())
    });
    match created {
        Ok(()) => KBox::into_raw(boxed),
        Err(e) => {
            pr_debug!("open: {}\n", Show(e));
            drop(boxed);
            core::ptr::null_mut()
        }
    }
}

/// Tell the open's queues `elapsed_ms` passed since they were last watched
/// (`Device::watch`): whether any still has work outstanding. A queue that
/// hung is taken off the card and destroyed here, the card's other queues
/// left running. Where the card does not give it up the device has ended,
/// and the reset is scheduled as for any end.
#[unsafe(no_mangle)]
extern "C" fn stel_open_watch(
    p: *mut Card,
    o: *mut Open,
    file: *mut DrmFile,
    elapsed_ms: u32,
) -> bool {
    let mut hung: [Option<*mut c_void>; MAX_QUEUES] = [None; MAX_QUEUES];
    let watched = card(p).with_open(Op::Watch, open(o), |dev, slots, _, parts| {
        let OpenParts { space, queues, .. } = parts;
        if let Step::RetryAt(_) = dev.poll_vm(space)? {
            return Ok(true);
        }
        let mut busy = false;
        for (slot, bo) in queues.iter_mut().zip(&mut hung) {
            let Some(Work::Graphics(ring)) = slot.as_mut().map(|lq| &mut lq.work) else {
                continue;
            };
            match dev.watch(ring, elapsed_ms) {
                Ok(outstanding) => busy |= outstanding,
                Err(e) if e.kind == ErrorKind::QueueTimeout => {
                    pr_err!("queue hung, and is taken off the card: {}\n", Show(e));
                    let lq = slot.take().ok_or(e)?;
                    *bo = Some(lq.fence_bo);
                    lq.end(dev, slots, space)?;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(busy)
    });
    for bo in hung.into_iter().flatten() {
        // SAFETY: `bo` came from `stel_glue_fence_bo_create` on `file`.
        unsafe { stel_glue_fence_bo_release(file, bo) };
    }
    watched.unwrap_or(false)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_watch(p: *mut Card, elapsed_ms: u32) -> bool {
    (card(p).with(Op::Watch, |dev, _, _| dev.watch_video(elapsed_ms))).unwrap_or(false)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_pump(p: *mut Card) {
    if let Err(e) = card(p).with(Op::Pump, |dev, _, _| dev.pump_video()) {
        pr_debug!("video ring: {}\n", Show(e));
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_quiesce(p: *mut Card, o: *mut Open, file: *mut DrmFile) {
    let mut release: [Option<*mut c_void>; MAX_QUEUES] = [None; MAX_QUEUES];
    {
        let c = card(p);
        let _admission = c.admit(Op::AdmitClose);
        let mut g = c.lock(Op::Close);
        // SAFETY: an open's state is reached only under the card's mutex.
        let st = unsafe { &mut *open(o).st.get() };
        let same_gen = g.state == CardState::Live
            && !c.fault_pending.load(Ordering::Acquire)
            && st.usable(g.epoch);
        if same_gen {
            let Inner {
                dev,
                state,
                queue_slots,
                ..
            } = &mut *g;
            // SAFETY: `dev` is live and `st.space` is live.
            let dev = unsafe { dev.assume_init_mut() };
            let space = unsafe { st.space.assume_init_mut() };
            for (i, slot) in st.queues.iter_mut().enumerate() {
                if let Some(lq) = slot.take() {
                    release[i] = Some(lq.fence_bo);
                    if let Err(e) = lq.end(dev, queue_slots, space) {
                        pr_debug!("close queue: {}\n", Show(e));
                        c.ended(state, dev.ended());
                    }
                }
            }
        } else {
            for (i, slot) in st.queues.iter_mut().enumerate() {
                if let Some(lq) = slot.take() {
                    release[i] = Some(lq.fence_bo);
                }
            }
        }
    }
    for bo in release.into_iter().flatten() {
        // SAFETY: `bo` came from `stel_glue_fence_bo_create` on `file`.
        unsafe { stel_glue_fence_bo_release(file, bo) };
    }
    card(p).watch_soon();
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_free(p: *mut Card, o: *mut Open, file: *mut DrmFile) {
    stel_open_quiesce(p, o, file);
    // SAFETY: `o` came from `KBox::into_raw` in `stel_open_new`, and glue.c
    // calls this once, after every handle of the file is closed.
    let boxed = unsafe { KBox::from_raw(o) };
    // SAFETY: no other thread can reach `boxed` during postclose.
    let st = unsafe { &mut *boxed.st.get() };
    for slot in &mut st.queues {
        if let Some(lq) = slot.take() {
            // SAFETY: `fence_bo` came from `stel_glue_fence_bo_create` on `file`.
            unsafe { stel_glue_fence_bo_release(file, lq.fence_bo) };
        }
    }
    if st.state == SpaceState::Live {
        let c = card(p);
        let mut g = c.lock(Op::Close);
        if g.state == CardState::Live
            && !c.fault_pending.load(Ordering::Acquire)
            && st.usable(g.epoch)
        {
            // SAFETY: `g.dev` is live and `st.space` is live in the same generation.
            let dev = unsafe { g.dev.assume_init_mut() };
            if let Err(e) = dev.destroy_address_space_in_place(unsafe { st.space.assume_init_mut() }) {
                pr_err!("close: {}\n", Show(e));
            }
        }
        st.state = SpaceState::Absent;
    }
    drop(boxed);
}

fn blocks_of<'a>(blocks: *const u32, count: u32) -> &'a [VramBlock] {
    // SAFETY: glue.c passes `count` blocks it owns; `VramBlock` is a `u32`.
    unsafe { core::slice::from_raw_parts(blocks.cast::<VramBlock>(), count as usize) }
}

#[unsafe(no_mangle)]
extern "C" fn stel_blocks_alloc(
    p: *mut Card,
    blocks: *mut u32,
    count: u32,
    contiguous: bool,
    gen_out: *mut u64,
) -> c_int {
    // SAFETY: glue.c passes room for `count` blocks; `VramBlock` is a `u32`.
    let out =
        unsafe { core::slice::from_raw_parts_mut(blocks.cast::<VramBlock>(), count as usize) };
    match card(p).with(Op::Alloc, |dev, _, epoch| {
        dev.alloc_blocks(out, contiguous)?;
        Ok(epoch)
    }) {
        Ok(epoch) => {
            // SAFETY: glue.c passes a writable `gen_out`.
            unsafe { gen_out.write(epoch) };
            0
        }
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_blocks_free(p: *mut Card, blocks: *const u32, count: u32, epoch: u64) {
    let c = card(p);
    let mut g = c.lock(Op::Free);
    // A fault can interrupt a revoke. Leave those blocks to reset, which
    // replaces the allocator once the card can no longer reach them.
    if g.state == CardState::Live && g.epoch == epoch && !c.fault_pending.load(Ordering::Acquire) {
        // SAFETY: `g.dev` is live and `blocks` belong to this generation's allocator.
        let dev = unsafe { g.dev.assume_init_mut() };
        dev.free_blocks(blocks_of(blocks, count));
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_map(
    p: *mut Card,
    o: *mut Open,
    key: u64,
    blocks: *const u32,
    count: u32,
    bo_gen: u64,
    uncached: bool,
) -> c_int {
    let mtype = if uncached { MemType::Uc } else { MemType::Nc };
    let c = card(p);
    let _admission = c.admit(Op::AdmitMap);
    let r = c.change_vm(Op::Map, open(o), |dev, space, epoch| {
        if bo_gen != epoch {
            return Err(ErrorKind::Lost.at("bo generation", bo_gen, epoch));
        }
        let va = dev.begin_map(space, blocks_of(blocks, count), mtype)?;
        Ok(Some(Mapping { key, va, count }))
    });
    match r {
        Ok(()) => 0,
        Err(e) => {
            pr_debug!("map: {}\n", Show(e));
            errno(&e)
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_map_bus(
    p: *mut Card,
    o: *mut Open,
    key: u64,
    runs: *const BusRun,
    run_count: u32,
    slots: u32,
    writable: bool,
    uncached: bool,
    stuck: *mut u64,
) -> c_int {
    if run_count == 0 || runs.is_null() {
        return EINVAL.to_errno();
    }
    // SAFETY: glue.c passes `run_count` valid `BusRun` entries it owns.
    let runs = unsafe { core::slice::from_raw_parts(runs, run_count as usize) };
    let perms = if writable {
        PagePerms::Rwx
    } else {
        PagePerms::Ro
    };
    let mtype = if uncached { MemType::Uc } else { MemType::Nc };
    let mut exposed = 0;
    let c = card(p);
    let _admission = c.admit(Op::AdmitMap);
    let r = c.change_vm(Op::Map, open(o), |dev, space, epoch| {
        let r = dev.begin_map_bus(space, runs, perms, mtype);
        if r.is_ok() || dev.ended() {
            exposed = epoch;
        }
        Ok(Some(Mapping { key, va: r?, count: slots }))
    });
    match r {
        Ok(()) => 0,
        Err(e) => {
            // SAFETY: glue.c supplies a writable generation for a failed open.
            unsafe { *stuck = exposed };
            pr_debug!("map_bus: {}\n", Show(e));
            errno(&e)
        }
    }
}

/// Take a buffer's mapping out of an open's space. 0 if the card no longer
/// reaches it; otherwise the generation it was mapped in, whose reset must
/// finish before that is so.
#[unsafe(no_mangle)]
extern "C" fn stel_open_unmap(p: *mut Card, o: *mut Open, key: u64) -> u64 {
    let c = card(p);
    let o = open(o);
    let _admission = c.admit(Op::AdmitUnmap);
    let (mapping, epoch) = {
        let _guard = c.lock(Op::Unmap);
        // SAFETY: an open's state is reached only under the card's mutex.
        let st = unsafe { &mut *o.st.get() };
        let Some(i) = st.maps.iter().position(|m| m.key == key) else {
            return 0;
        };
        let last = st.maps.len() - 1;
        st.maps.swap(i, last);
        (st.maps.pop(), st.epoch)
    };
    let Some(m) = mapping else { return 0 };
    let r = c.change_vm(Op::Unmap, o, |dev, space, _| {
        dev.begin_unmap(space, m.va, m.count)?;
        Ok(None)
    });
    match r {
        Ok(()) => 0,
        Err(e) => {
            pr_debug!("unmap: {}\n", Show(e));
            epoch
        }
    }
}

pub(crate) fn queue_create(
    card: &Card,
    o: &Open,
    file: *mut DrmFile,
    engine: Engine,
) -> Result<(u32, u64), Error> {
    let mut block = 0u32;
    let mut map_offset = 0u64;
    let mut bo_ptr = core::ptr::null_mut();
    // SAFETY: `file` is the ioctl's open file; outputs are writable.
    let ret = unsafe { stel_glue_fence_bo_create(file, &mut block, &mut map_offset, &mut bo_ptr) };
    if ret != 0 {
        return Err(from_errno("queue backing block", ret));
    }
    let create = || card.with_open(Op::QueueCreate, o, |dev, slots, _, OpenParts { space, queues, .. }| {
        let slot = queues
            .iter()
            .position(Option::is_none)
            .ok_or(ErrorKind::QueueFull.at("queues per open", 0u8, MAX_QUEUES))?;
        let block = VramBlock(block);
        let work = match engine {
            Engine::Graphics => {
                let card_slot = slots.first_clear(0, MAX_GFX_QUEUE_SLOTS).ok_or(
                    ErrorKind::QueueFull.at("card queue slots", 0u8, MAX_GFX_QUEUE_SLOTS),
                )?;
                let q = dev.create_gfx_queue_with_block(space, card_slot, block)?;
                slots.set(card_slot);
                Work::Graphics(Ring::new(q))
            }
            Engine::Video => match dev.try_create_video_queue_with_block(space, block)? {
                VideoStep::Ready(queue) => Work::Video(queue),
                VideoStep::Read(file) => return Ok(VideoStep::Read(file)),
                VideoStep::RetryAt(at) => return Ok(VideoStep::RetryAt(at)),
            },
        };
        queues[slot] = Some(LiveQueue {
            work,
            fence_bo: bo_ptr,
        });
        Ok(VideoStep::Ready((slot as u32, map_offset)))
    });
    let res = loop {
        let step = {
            let _admission = card.admit(Op::AdmitCreate);
            create()
        };
        match step {
            Err(e) => break Err(e),
            Ok(VideoStep::Ready(queue)) => break Ok(queue),
            Ok(VideoStep::Read(file)) => {
                let mut kp = card.kp();
                let (mut staging, len) = match file.read(&mut kp) {
                    Ok(image) => image,
                    Err(e) => break Err(e),
                };
                let supplied = card.with_open(Op::QueueCreate, o, |dev, _, _, _| {
                    dev.supply_video_fw(&mut staging, len)
                });
                kp.scratch_free(staging);
                if let Err(e) = supplied {
                    break Err(e);
                }
                card.watch_soon();
            }
            Ok(VideoStep::RetryAt(at)) => {
                card.watch_soon();
                pause_until(&card.kp(), at);
            }
        }
    };
    if res.is_err() {
        // SAFETY: `bo_ptr` came from `stel_glue_fence_bo_create` on `file`.
        unsafe { stel_glue_fence_bo_release(file, bo_ptr) };
    }
    res
}

pub(crate) fn queue_destroy(
    card: &Card,
    o: &Open,
    file: *mut DrmFile,
    id: u32,
) -> Result<(), Error> {
    let admission = card.admit(Op::AdmitDestroy);
    let outcome = card.with_open(
        Op::QueueDestroy,
        o,
        |dev,
         slots,
         _,
         OpenParts { space, queues, .. }| {
            let lq = queues
                .get_mut(id as usize)
                .and_then(Option::take)
                .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, id))?;
            let bo = lq.fence_bo;
            Ok((bo, lq.end(dev, slots, space).err()))
        },
    )?;
    drop(admission);
    let (bo, err) = outcome;
    // SAFETY: `bo` came from `stel_glue_fence_bo_create` on `file`.
    unsafe { stel_glue_fence_bo_release(file, bo) };
    card.watch_soon();
    match err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

pub(crate) fn queue_try_submit(
    card: &Card,
    o: &Open,
    id: u32,
    ibs: &[IndirectBuffer],
) -> Result<SubmitTry, Error> {
    card.with_open(Op::Submit, o, |dev, _, _, OpenParts { queues, .. }| {
        let lq = queues
            .get_mut(id as usize)
            .and_then(Option::as_mut)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, id))?;
        match dev.submit_work(&mut lq.work, ibs) {
            Ok(seq) => Ok(SubmitTry::Submitted(seq)),
            Err(err) if err.kind == ErrorKind::QueueFull => {
                let done = lq.work.completed(dev.platform());
                Ok(SubmitTry::Full {
                    fence: Fence::of(lq),
                    want_seq: done.saturating_add(1),
                    err,
                })
            }
            Err(e) => Err(e),
        }
    })
}

/// A queue's fence word, with a reference on the block that holds it: the
/// block stays this open's while anyone sleeps on it, even if the queue goes.
pub(crate) struct Fence {
    pub(crate) bo: *mut c_void,
    pub(crate) vram: u64,
    pub(crate) submitted: u64,
}

impl Fence {
    fn of(lq: &LiveQueue) -> Self {
        // SAFETY: a live queue's `fence_bo` holds a reference until released.
        unsafe { stel_glue_fence_bo_get(lq.fence_bo) };
        Self {
            bo: lq.fence_bo,
            vram: lq.work.fence_vram().offset(),
            submitted: lq.work.submitted(),
        }
    }
}

impl Drop for Fence {
    fn drop(&mut self) {
        // SAFETY: `of` took this reference.
        unsafe { stel_glue_fence_bo_put(self.bo) };
    }
}

pub(crate) fn queue_fence(card: &Card, o: &Open, id: u32) -> Result<Fence, Error> {
    card.with_open(Op::Fence, o, |_, _, _, OpenParts { queues, .. }| {
        queues
            .get(id as usize)
            .and_then(Option::as_ref)
            .map(Fence::of)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, id))
    })
}

pub(crate) fn flush_hdp(card: &Card) -> Result<(), Error> {
    card.with(Op::FlushHdp, |dev, _, _| {
        dev.flush_hdp();
        Ok(())
    })
}

pub(crate) fn mapping_va(card: &Card, o: &Open, key: u64) -> Result<u64, Error> {
    card.with_open(Op::Look, o, |_, _, _, OpenParts { maps, .. }| {
        maps.iter()
            .find(|m| m.key == key)
            .map(|m| m.va)
            .ok_or(ErrorKind::InvalidArgument.at("handle mapped in this open", 0u8, 0u8))
    })
}

pub(crate) fn ledger(card: &Card) -> &Ledger {
    &card.ledger
}

pub(crate) fn props_ref(card: &Card) -> &DeviceProps {
    // SAFETY: initialized once in `stel_card_bring_up` before `Card` is shared.
    unsafe { (*card.props.get()).assume_init_ref() }
}

pub(crate) fn free_vram(card: &Card) -> Result<u64, Error> {
    card.with(Op::Look, |dev, _, _| Ok(dev.free_vram_bytes()))
}

pub(crate) fn from_c<'a>(p: *mut Card) -> &'a Card {
    card(p)
}

pub(crate) fn open_from_c<'a>(p: *mut Open) -> &'a Open {
    open(p)
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_note_end(p: *mut Card, o: *mut Open) {
    let mut g = card(p).lock(Op::Reset);
    if g.state != CardState::Resetting {
        return;
    }
    // SAFETY: an open's state is reached only under the card's mutex.
    let st = unsafe { &*open(o).st.get() };
    if st.state != SpaceState::Live {
        return;
    }
    // SAFETY: `g.dev` is initialized until the reset finishes; `st.space` while the space is live.
    let (dev, space) = unsafe { (g.dev.assume_init_ref(), st.space.assume_init_ref()) };
    let mut noted = KVec::<u8>::new();
    for lq in st.queues.iter().flatten() {
        let q = dev.queue_state(space, &lq.work);
        if q.done < q.submitted {
            pr_err!("reset: {}\n", Show(q));
        }
        _ = writeln!(Text(&mut noted), "{q}");
    }
    _ = g.last_end.extend_from_slice(&noted, GFP_KERNEL);
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_show(p: *mut Card, m: *mut c_void) {
    let c = card(p);
    let mut out = Seq(m);
    show_device(&mut c.lock(Op::Show), &mut out);
    _ = write!(out, "{}", c.ledger);
}

fn show_device(g: &mut Inner, out: &mut Seq) {
    if !matches!(g.state, CardState::Live | CardState::Dead) {
        _ = writeln!(out, "down");
        return;
    }
    // SAFETY: `g.dev` is initialized while the card is live or dead.
    let dev = unsafe { g.dev.assume_init_mut() };
    _ = writeln!(out, "{}", dev.state());
    match dev.read_metrics() {
        Ok(s) => _ = writeln!(
            out,
            "gfxclk {} MHz (average {} before deep sleep, {} after), uclk {} MHz, fclk {} MHz, gfx {}% busy, {} W",
            s.gfxclk_mhz, s.gfxclk_pre_ds_mhz, s.gfxclk_post_ds_mhz, s.uclk_mhz, s.fclk_mhz,
            s.gfx_activity_pct, s.socket_power_w,
        ),
        Err(e) => _ = writeln!(out, "smu metrics unread: {e}"),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_show(p: *mut Card, o: *mut Open, m: *mut c_void) {
    let g = card(p).lock(Op::Show);
    // SAFETY: an open's state is reached only under the card's mutex.
    let st = unsafe { &*open(o).st.get() };
    if !matches!(g.state, CardState::Live | CardState::Dead) || !st.usable(g.epoch) {
        return;
    }
    // SAFETY: `g.dev` is initialized while `g.live` is true; `st.space` while the space is usable.
    let (dev, space) = unsafe { (g.dev.assume_init_ref(), st.space.assume_init_ref()) };
    let mut out = Seq(m);
    for lq in st.queues.iter().flatten() {
        _ = writeln!(out, "{}", dev.queue_state(space, &lq.work));
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_show_last_end(p: *mut Card, m: *mut c_void) {
    let g = card(p).lock(Op::Show);
    // SAFETY: `m` is the seq_file debugfs is showing.
    unsafe { stel_glue_seq_write(m, g.last_end.as_ptr(), g.last_end.len()) };
}

enum Why {
    EndedBy(Error),
    Fault,
    Ended,
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EndedBy(e) => write!(f, "the card ended by {e}"),
            Self::Fault => f.write_str("a gfx vm fault"),
            Self::Ended => f.write_str("the card ended"),
        }
    }
}

struct Text<'a>(&'a mut KVec<u8>);

impl fmt::Write for Text<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0
            .extend_from_slice(s.as_bytes(), GFP_KERNEL)
            .map_err(|_| fmt::Error)
    }
}

struct Seq(*mut c_void);

impl fmt::Write for Seq {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        // SAFETY: `self.0` is the seq_file of the show this runs under.
        unsafe { stel_glue_seq_write(self.0, s.as_ptr(), s.len()) };
        Ok(())
    }
}

// SAFETY: a `Ledger` of zeros is `Ledger::default()`: atomics, all zero.
unsafe impl pin_init::Zeroable for Ledger {}

#[pin_data]
struct Lock<T> {
    #[pin]
    mutex: Mutex<T>,
    holder: Holder,
}

impl<T> Lock<T> {
    fn new(mutex: impl PinInit<Mutex<T>>) -> impl PinInit<Self> {
        pin_init!(Self {
            mutex <- mutex,
            holder: Holder::default(),
        })
    }

    fn take<'a>(&'a self, ledger: &'a Ledger, op: Op) -> Held<'a, T> {
        let behind = self.holder.get();
        let asked = now_ns();
        let guard = self.mutex.lock();
        let got = now_ns();
        self.holder.set(Some(op));
        Held {
            guard,
            holder: &self.holder,
            ledger,
            op,
            behind,
            waited_ns: got.saturating_sub(asked),
            got,
        }
    }
}

struct Held<'a, T> {
    guard: MutexGuard<'a, T>,
    holder: &'a Holder,
    ledger: &'a Ledger,
    op: Op,
    behind: Option<Op>,
    waited_ns: u64,
    got: u64,
}

impl<T> core::ops::Deref for Held<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T: Unpin> core::ops::DerefMut for Held<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

impl<T> Drop for Held<'_, T> {
    fn drop(&mut self) {
        let held = now_ns().saturating_sub(self.got);
        // Clear before unlocking so we never clear the next holder.
        self.holder.set(None);
        self.ledger.locked(self.op, self.behind, self.waited_ns, held);
    }
}

fn now_ns() -> u64 {
    // SAFETY: reads a clock; callable from any context.
    unsafe { bindings::ktime_get_mono_fast_ns() }
}
