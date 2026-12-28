//! The card's kernel half: the C entries glue.c calls (`stel.h`), each a
//! task of the core's `Card` run to its end on the caller's thread.
//!
//! Who may touch what, and in what order, is the core's to say
//! (`core/src/card.rs`): nothing here takes a lock of its own making. What
//! this adds is the interrupt half, which may wait for nothing and so meets
//! the tasks at slots (`sync.rs`): what the interrupt handler hears by, a
//! copy of the core's `IrqHandler` and `Plugs`, and the lit display's `Scan`,
//! which any context reads. A task that replaces either has it alone
//! meanwhile: the handler then hears nothing, and a reader finds no scan.
//! glue.c lets none change what blanks the scan watches while the interrupt
//! handler runs. A reset wipes the display, so the scan the firmware's
//! display had is the only one there is, and it ends where the first reset
//! shuts the card down.
//!
//! A call's error goes back to its caller, and is logged only for debugging,
//! so no caller can fill the log.

use core::cell::UnsafeCell;
use core::ffi::{c_int, c_void};
use core::fmt::{self, Write};
use core::future::Future;
use core::mem::MaybeUninit;

use kernel::bindings;
use kernel::prelude::*;

use super::platform::{Bars, KLock, Kp, Show};
use super::stel::card::{self, level};
use super::stel::dcn::v4_1_0::{Scan, Seen};
use super::stel::device::{CURSOR_SIDE, CursorAt, Plug, Plugs, Showing};

type Whole = super::stel::device::Whole<KLock>;
use super::stel::edid::Mode;
use super::stel::error::{Error, ErrorKind};
use super::stel::iface::{Engine, MAX_QUEUES};
use super::stel::ih::v7_0::{IH_RING_ENTRIES, IrqEvent, IrqHandler};
use super::stel::ledger::{Event, Ledger, Op};
use super::stel::mem::{BLOCK_SIZE, PAGE_SIZE, VramBlock};
use super::stel::platform::{Bar, DmaBuf, FenceWord, block};
use super::stel::pm4::IndirectBuffer;
use super::stel::props::{Axis, DeviceProps, FORMATS, Pixels, Scanout, Timing};
use super::stel::smu::v14_0_2::{ENERGY_TICK_S, counts_energy};
use super::stel::step::Resume;
use super::stel::sync::{Before, Free, Lock, Slot, Token, Turn, enter};
use super::stel::vm::{BusRun, MemType, PagePerms, VA_WINDOW_BYTES};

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
    pub(crate) fn stel_glue_schedule_reset(dev: *mut DrmDevice);
    pub(crate) fn stel_glue_changed(dev: *mut DrmDevice, key: usize);
    pub(crate) fn stel_glue_changes(dev: *mut DrmDevice) -> u64;
    pub(crate) fn stel_glue_rest(dev: *mut DrmDevice, key: usize, seen: u64);
    fn stel_glue_queue_create(file: *mut DrmFile, epoch: u64, out: *mut CQueuePage) -> c_int;
    fn stel_glue_queue_release(file: *mut DrmFile, queue: *mut CQueue, off: bool);
    fn stel_glue_queue_get(queue: *mut CQueue);
    fn stel_glue_queue_put(queue: *mut CQueue);
    fn stel_glue_seq_write(m: *mut c_void, s: *const u8, len: usize);
}

#[repr(C)]
pub(crate) struct CQueue {
    _opaque: [u8; 0],
}

/// Mirrors `struct stel_queue_page` in `stel.h`.
#[repr(C)]
struct CQueuePage {
    queue: *mut CQueue,
    word: *mut u64,
    bus_addr: u64,
    map_offset: u64,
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

/// Mirrors `struct stel_surface` in `stel.h`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CSurface {
    vram_offset: u64,
    pitch_bytes: u32,
    format: u32,
}

impl CSurface {
    fn scanout(self) -> Option<Scanout> {
        Some(Scanout {
            vram_offset: self.vram_offset,
            pitch_bytes: self.pitch_bytes,
            pixels: Pixels::of(self.format)?,
        })
    }
}

/// Mirrors `struct stel_mode` in `stel.h`.
#[repr(C)]
pub(crate) struct CMode {
    surface: CSurface,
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

/// Mirrors `struct stel_sensed` in `stel.h`.
#[repr(C)]
pub(crate) struct CSensed {
    socket_uw: i64,
    energy_uj: i64,
    gfx_hz: i64,
    memory_hz: i64,
    edge_mc: i64,
    hotspot_mc: i64,
    memory_mc: i64,
    fan_rpm: i64,
    gfx_mv: i64,
    gfx_busy_percent: i64,
    vram_total: i64,
    vram_used: i64,
}

#[unsafe(export_name = "stel_energy_tick_s")]
static STEL_ENERGY_TICK_S: u32 = ENERGY_TICK_S;
#[unsafe(export_name = "stel_block_bytes")]
static STEL_BLOCK_BYTES: u64 = BLOCK_SIZE;
#[unsafe(export_name = "stel_va_window_bytes")]
static STEL_VA_WINDOW_BYTES: u64 = VA_WINDOW_BYTES;
#[unsafe(export_name = "stel_blanks")]
static STEL_BLANKS: u32 = Scan::BLANKS;
#[unsafe(export_name = "stel_formats")]
static STEL_FORMATS: [u32; FORMATS.len()] = {
    let mut codes = [0; FORMATS.len()];
    let mut i = 0;
    while i < codes.len() {
        codes[i] = FORMATS[i].0;
        i += 1;
    }
    codes
};
#[unsafe(export_name = "stel_format_count")]
static STEL_FORMAT_COUNT: u32 = FORMATS.len() as u32;
#[unsafe(export_name = "stel_cursor_side")]
static STEL_CURSOR_SIDE: u32 = CURSOR_SIDE as u32;

pub(crate) struct Card {
    core: card::Card<KLock>,
    /// Populated once during initial bring-up before `Card` is published; immutable
    /// thereafter so `INFO` reads it without copying onto the stack or locking.
    props: UnsafeCell<MaybeUninit<DeviceProps>>,
    ear: Slot<Option<Ear>>,
    scan: Slot<Option<Scan>>,
    /// What the last reset found, as debugfs shows it. A turn, as its
    /// holder grows it.
    last_end: Turn<level::Part, KVec<u8>, KLock>,
    pdev: *mut bindings::pci_dev,
    drm: *mut DrmDevice,
    bars: Bars,
    ledger: Ledger,
}

// SAFETY: `core`, `last_end`, `ear` and `scan` keep themselves; `props` is
// written once before publication and read-only afterward.
unsafe impl Sync for Card {}
// SAFETY: as above; nothing here is tied to a thread.
unsafe impl Send for Card {}

struct Ear {
    irq: IrqHandler,
    plugs: Plugs,
}

#[derive(Clone, Copy)]
struct Held(*mut CQueue);

// SAFETY: a counted reference to a gem object, which any thread may hold.
unsafe impl Send for Held {}

impl Held {
    const NONE: Self = Self(core::ptr::null_mut());
}

pub(crate) struct Open {
    core: card::Open<KLock>,
    queues: Lock<level::Part, [Held; MAX_QUEUES], KLock>,
}

/// Each queue a call took out of an open, and whether the card is off it: a
/// page it may still write is kept.
struct Released([(Held, bool); MAX_QUEUES]);

impl Released {
    const fn new() -> Self {
        Self([(Held::NONE, false); MAX_QUEUES])
    }

    fn take<K: Before<level::Part>>(&mut self, o: &Open, id: u32, off: bool, held: &mut Token<K>) {
        o.queues.with(held, |queues, _| {
            if let (Some(queue), Some(at)) = (queues.get_mut(id as usize), self.0.get_mut(id as usize)) {
                *at = (core::mem::replace(queue, Held::NONE), off);
            }
        });
    }

    fn release(self, file: *mut DrmFile) {
        for (queue, off) in self.0 {
            if !queue.0.is_null() {
                // SAFETY: `queue` came from `stel_glue_queue_create` on `file`.
                unsafe { stel_glue_queue_release(file, queue.0, off) };
            }
        }
    }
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
    /// `f` on the lit display's scan, unless there is none or it is being
    /// replaced.
    fn scan<R>(&self, f: impl FnOnce(&Scan) -> R) -> Option<R> {
        self.scan.read()?.as_ref().map(f)
    }

    fn kp(&self) -> Kp {
        Kp {
            pdev: self.pdev,
            drm: self.drm,
            bars: self.bars,
            ledger: &raw const self.ledger,
            resume: Resume::new(),
        }
    }

    /// Run a task of the card to its end on this thread: it sleeps where
    /// the task gives way. Each entry is one task, and holds nothing as it
    /// begins.
    fn run<T>(&self, task: impl AsyncFnOnce(&Kp, &mut Token<Free>) -> T) -> T {
        self.now(|kp, free| block(kp, task(kp, free)))
    }

    /// An entry that cannot wait, as a task of its own.
    fn now<T>(&self, entry: impl FnOnce(&Kp, &mut Token<Free>) -> T) -> T {
        enter(&mut self.kp(), entry)
    }

    fn watch_soon(&self) {
        // SAFETY: `self.drm` outlives `Card`.
        unsafe { stel_glue_watch(self.drm) };
    }

    /// What bring-up found, for the interrupt half.
    fn hear(&self, whole: &Whole) {
        let (irq, plugs) = (whole.irq_handler(), whole.plugs());
        *self.ear.write() = Some(Ear { irq, plugs });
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
    let Ok(boxed) = KBox::<Card>::new_uninit(GFP_KERNEL) else {
        pr_err!("no memory for the card\n");
        return core::ptr::null_mut();
    };
    let p = KBox::into_raw(boxed).cast::<Card>();
    // SAFETY: each field is written in its place, which the card never
    // leaves: C holds it by pointer. A `Ledger` of zeros is
    // `Ledger::default()`: atomics, all zero.
    unsafe {
        card::Card::make(&raw mut (*p).core);
        (&raw mut (*p).props).write(UnsafeCell::new(MaybeUninit::uninit()));
        (&raw mut (*p).ear).write(Slot::new(None));
        (&raw mut (*p).scan).write(Slot::new(None));
        Turn::make(&raw mut (*p).last_end).write(KVec::new());
        (&raw mut (*p).pdev).write(pdev);
        (&raw mut (*p).drm).write(drm);
        (&raw mut (*p).bars).write(bars);
        (&raw mut (*p).ledger).write_bytes(0, 1);
    }
    let c = card(p);
    let up = c.run(async |kp, free| {
        let found = |whole: &Whole, shown: Showing| {
            // SAFETY: the card is not yet published.
            unsafe { core::ptr::copy_nonoverlapping(whole.props(), (*c.props.get()).as_mut_ptr(), 1) };
            *c.scan.write() = shown.scan;
            c.hear(whole);
        };
        c.core.bring_up(kp, free, found).await
    });
    match up {
        Ok(()) => p,
        Err(_) => {
            stel_card_free(p);
            core::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_gen(p: *mut Card) -> u64 {
    card(p).core.epoch()
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_faulting(p: *mut Card) -> bool {
    card(p).core.lost()
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_begin_reset(p: *mut Card) -> u64 {
    let c = card(p);
    c.run(async |kp, free| {
        let mut text = KVec::new();
        let note = async |whole: &Whole,
                          v: &card::Parts<'_, KLock>,
                          held: &mut Token<level::Whole>,
                          ended: bool| {
            let state = whole.state(kp, held, v).await;
            let why = match (state.cause, ended) {
                (Some(e), _) => Why::EndedBy(e),
                (None, false) => Why::Fault,
                (None, true) => Why::Ended,
            };
            whole.log_state(kp, format_args!("reset: {why}"), &state);
            let mut out = Text(&mut text);
            _ = writeln!(out, "reset: {why}");
            for line in state.lines() {
                _ = writeln!(out, "{line}");
            }
            _ = write!(out, "{}", c.ledger);
        };
        let over = c.core.begin_reset(kp, free, note).await;
        if over != 0 {
            *c.last_end.take(kp, free).await = text;
        }
        over
    })
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_finish_reset(p: *mut Card, reset_ok: *mut bool) -> c_int {
    let c = card(p);
    // Shutting the card down resets it, which wipes the display: its scan
    // ends here, for good.
    *c.scan.write() = None;
    let (reset, raised) = c.run(async |kp, free| {
        let found = |whole: &Whole, _| c.hear(whole);
        c.core.finish_reset(kp, free, found).await
    });
    // SAFETY: glue.c passes a writable `reset_ok`.
    unsafe { reset_ok.write(reset) };
    match raised {
        Ok(()) => 0,
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_shut_down(p: *mut Card) -> bool {
    let c = card(p);
    *c.scan.write() = None;
    c.run(async |kp, free| c.core.shut_down(kp, free).await)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_hand_off(p: *mut Card) -> bool {
    let c = card(p);
    *c.scan.write() = None;
    c.run(async |kp, free| c.core.hand_off(kp, free).await)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_halt(p: *mut Card) {
    let c = card(p);
    *c.scan.write() = None;
    c.run(async |kp, free| c.core.halt(kp, free).await);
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
    let Some(mut ear) = card.ear.try_write() else {
        return 0;
    };
    let Some(Ear { irq, plugs }) = ear.as_mut() else {
        return 0;
    };
    let mut events = [IrqEvent {
        client_id: 0,
        src_id: 0,
        ring_id: 0,
        vmid: 0,
        pasid: 0,
        src_data: [0; 4],
    }; IRQ_BATCH];
    let scan = card.scan.read();
    let scan = scan.as_deref().and_then(Option::as_ref);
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
            if let Some(plug) = plugs.take(&card.bars, ev) {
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
                // The pump says how far a video queue has come.
                None if ev.is_video_trap() => STEL_IRQ_VIDEO,
                None => STEL_IRQ_FENCE,
            };
            if ev.is_gfx_vm_fault() {
                _ = card.ledger.befell(Event::Fault);
                if card.core.fault() {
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
    card.scan(|scan| scan.watch_blanks(&card.bars, on)).map_or(ENODEV.to_errno(), |()| 0)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_blanks(p: *mut Card) -> u32 {
    let card = card(p);
    card.scan(|scan| scan.blanks(&card.bars)).unwrap_or(0)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_position(p: *mut Card, line: *mut u32, pixel: *mut u32) -> c_int {
    let card = card(p);
    let Some(at) = card.scan(|scan| scan.position(&card.bars)) else {
        return ENODEV.to_errno();
    };
    // SAFETY: glue.c passes two writable words.
    unsafe { (line.write(at.line.into()), pixel.write(at.pixel.into())) };
    0
}

/// Have the lit display's timing generator sum each frame it sends, or
/// stop. One caller at a time.
#[unsafe(no_mangle)]
extern "C" fn stel_card_watch_crc(p: *mut Card, on: bool) -> c_int {
    let card = card(p);
    card.scan(|scan| scan.watch_crc(&card.bars, on)).map_or(ENODEV.to_errno(), |()| 0)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_crc(p: *mut Card, sums: *mut [u32; 3]) -> c_int {
    let card = card(p);
    let Some(crc) = card.scan(|scan| scan.crc(&card.bars)) else {
        return ENODEV.to_errno();
    };
    // SAFETY: glue.c passes three writable words.
    unsafe { sums.write(crc.map(u32::from)) };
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
    let c = card(p);
    let read = c.run(async |kp, free| {
        (c.core.ask(kp, free, Op::Edid, async |whole, _, held, _| whole.edid(kp, held, into).await)).await
    });
    match read {
        Ok(n) => n as c_int,
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_plugged(p: *mut Card) -> c_int {
    let c = card(p);
    let plugged = c.run(async |kp, free| {
        let ask = c.core.ask(kp, free, Op::Plugged, async |whole, _, _, _| {
            whole.plugged(kp, whole.display_connector()?)
        });
        ask.await
    });
    match plugged {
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
    let c = card(p);
    let takes = c.run(async |kp, free| {
        (c.core.ask(kp, free, Op::Takes, async |whole, _, held, _| whole.takes(kp, held, &mode).await)).await
    });
    match takes {
        Ok(()) => 0,
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_settle(p: *mut Card, m: *const CMode) -> c_int {
    // SAFETY: glue.c passes a readable mode, or none for off.
    let want = match unsafe { m.as_ref() } {
        None => None,
        Some(m) => match mode_of(m).zip(m.surface.scanout()) {
            None => return EINVAL.to_errno(),
            want => want,
        },
    };
    let c = card(p);
    *c.scan.write() = None;
    let shown = want.as_ref().map(|(mode, scanout)| (mode, *scanout));
    let (done, scan) = match settle(c, shown) {
        Ok(pair) => pair,
        Err(e) => return errno(&e),
    };
    *c.scan.write() = scan;
    match done {
        Ok(()) => 0,
        Err(e) => {
            pr_err!("settle: {}\n", Show(e));
            errno(&e)
        }
    }
}

fn settle(
    c: &Card,
    shown: Option<(&Mode, Scanout)>,
) -> Result<(Result<(), Error>, Option<Scan>), Error> {
    c.now(|kp, free| {
        let task = far(kp, free, |kp, free| async move {
            c.core.settle(kp, free, shown).await
        })?;
        block(kp, task)
    })
}

/// Begin a task whose state is too large to leave on a kernel stack beside
/// what it calls: the display's settling is the deepest conversation there
/// is. Its state goes to the heap, and is built in this frame, which is
/// gone before the task takes a step.
#[inline(never)]
fn far<'a, F: Future + 'a>(
    kp: &'a Kp,
    free: &'a mut Token<Free>,
    task: impl FnOnce(&'a Kp, &'a mut Token<Free>) -> F,
) -> Result<Pin<KBox<F>>, Error> {
    KBox::pin(task(kp, free), GFP_KERNEL)
        .map_err(|_| ErrorKind::OutOfMemory.at("a conversation's state", 0u8, size_of::<F>()))
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_flip(p: *mut Card, s: *const CSurface) -> c_int {
    // SAFETY: glue.c passes a readable surface.
    let Some(scanout) = unsafe { *s }.scanout() else {
        return EINVAL.to_errno();
    };
    let c = card(p);
    let ips = &props_ref(c).ips;
    let flip = c.now(|kp, free| {
        (c.core).on_pipe(kp, free, Op::Flip, |pipe| pipe.flip(kp, ips, scanout))
    });
    match flip {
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
    let c = card(p);
    let ips = &props_ref(c).ips;
    let moved = c.now(|kp, free| {
        (c.core).on_pipe(kp, free, Op::Cursor, |pipe| pipe.cursor(kp, ips, at))
    });
    match moved {
        Ok(()) => 0,
        Err(e) => errno(&e),
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_new(p: *mut Card) -> *mut Open {
    let c = card(p);
    let Ok(boxed) = KBox::<Open>::new_uninit(GFP_KERNEL) else {
        return core::ptr::null_mut();
    };
    let o = KBox::into_raw(boxed);
    let at = o.cast::<Open>();
    let made = c.run(async |kp, free| {
        // SAFETY: the open is made in its place in the heap, as its address
        // space is too large for a kernel stack, and it stays there: C
        // holds it by pointer.
        unsafe {
            Lock::make(&raw mut (*at).queues).write([Held::NONE; MAX_QUEUES]);
            c.core.open(kp, free, &raw mut (*at).core).await
        }
    });
    match made {
        Ok(()) => at,
        Err(e) => {
            pr_debug!("open: {}\n", Show(e));
            // SAFETY: `o` came from `KBox::into_raw` above, and holds
            // nothing to drop.
            drop(unsafe { KBox::from_raw(o) });
            core::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_watch(
    p: *mut Card,
    o: *mut Open,
    file: *mut DrmFile,
    elapsed_ms: u32,
) -> bool {
    let (c, o) = (card(p), open(o));
    let mut hung = Released::new();
    let watched = c.run(async |kp, free| {
        let forgot = |id, off, held: &mut Token<level::Whole>| hung.take(o, id, off, held);
        c.core.watch(kp, free, &o.core, elapsed_ms, forgot).await
    });
    hung.release(file);
    watched.unwrap_or(false)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_watch(p: *mut Card, elapsed_ms: u32) -> bool {
    let c = card(p);
    let watched = c.run(async |kp, free| {
        let ask = c.core.ask(kp, free, Op::Watch, async |whole, v, held, _| {
            whole.watch_video(kp, held, v, elapsed_ms).await
        });
        ask.await
    });
    watched.unwrap_or_else(|_| !c.core.lost())
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_pump(p: *mut Card) {
    let c = card(p);
    if let Err(e) = c.run(async |kp, free| c.core.pump(kp, free).await) {
        pr_debug!("video ring: {}\n", Show(e));
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_quiesce(p: *mut Card, o: *mut Open, file: *mut DrmFile) {
    let (c, o) = (card(p), open(o));
    let mut gone = Released::new();
    c.run(async |kp, free| {
        let forgot = |id, off, held: &mut Token<level::Whole>| gone.take(o, id, off, held);
        c.core.quiesce(kp, free, &o.core, forgot).await;
    });
    gone.release(file);
    c.watch_soon();
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_free(p: *mut Card, o: *mut Open, file: *mut DrmFile) {
    let c = card(p);
    let mut gone = Released::new();
    {
        let o = open(o);
        c.run(async |kp, free| {
            let forgot = |id, off, held: &mut Token<level::Whole>| gone.take(o, id, off, held);
            c.core.close(kp, free, &o.core, forgot).await;
        });
    }
    gone.release(file);
    c.watch_soon();
    // SAFETY: `o` came from `KBox::into_raw` in `stel_open_new`, and glue.c
    // calls this once, after every handle of the file is closed.
    drop(unsafe { KBox::from_raw(o) });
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
    let c = card(p);
    let made = c.run(async |kp, free| {
        let ask = c.core.ask(kp, free, Op::Alloc, async |whole, _, held, epoch| {
            whole.alloc_blocks(held, out, contiguous)?;
            Ok(epoch)
        });
        ask.await
    });
    match made {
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
    // A card that is not live, or not the one the blocks are of, keeps
    // them: a fault can interrupt a revoke, and the reset replaces the
    // allocator once the card can no longer reach them.
    _ = c.run(async |kp, free| {
        let ask = c.core.ask(kp, free, Op::Free, async |whole, _, held, now| {
            if now == epoch {
                whole.free_blocks(held, blocks_of(blocks, count));
            }
            Ok(())
        });
        ask.await
    });
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_map(
    p: *mut Card,
    o: *mut Open,
    blocks: *const u32,
    count: u32,
    bo_gen: u64,
    uncached: bool,
    va: *mut u64,
) -> c_int {
    let mtype = if uncached { MemType::Uc } else { MemType::Nc };
    let (c, o) = (card(p), open(o));
    let mapped = c.run(async |kp, free| {
        let enter = c.core.enter(kp, free, Op::Map, &o.core, async |whole, _, held, room| {
            if bo_gen != o.core.epoch() {
                return Err(ErrorKind::Lost.at("bo generation", bo_gen, o.core.epoch()));
            }
            let blocks = blocks_of(blocks, count);
            whole.map(kp, held, &mut room.space, blocks, mtype).await
        });
        enter.await
    });
    match mapped {
        Ok(at) => {
            // SAFETY: glue.c passes a writable `va`.
            unsafe { *va = at };
            0
        }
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
    runs: *const BusRun,
    run_count: u32,
    writable: bool,
    uncached: bool,
    va: *mut u64,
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
    let (c, o) = (card(p), open(o));
    // The card this may have shown the pages to: a map refused leaves
    // nothing behind, and past that it fails only as the card ends.
    let mut exposed = 0;
    let mapped = c.run(async |kp, free| {
        let enter = c.core.enter(kp, free, Op::Map, &o.core, async |whole, _, held, room| {
            let map = whole.map_bus(kp, held, &mut room.space, runs, perms, mtype);
            map.await.inspect_err(|_| {
                if whole.ended() {
                    exposed = o.core.epoch();
                }
            })
        });
        enter.await
    });
    match mapped {
        Ok(at) => {
            // SAFETY: glue.c passes a writable `va`.
            unsafe { *va = at };
            0
        }
        Err(e) => {
            // SAFETY: glue.c supplies a writable generation for a failed open.
            unsafe { *stuck = exposed };
            pr_debug!("map_bus: {}\n", Show(e));
            errno(&e)
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_unmap(p: *mut Card, o: *mut Open, va: u64, count: u32) -> u64 {
    let (c, o) = (card(p), open(o));
    let unmapped = c.run(async |kp, free| {
        let enter = c.core.enter(kp, free, Op::Unmap, &o.core, async |whole, v, held, room| {
            whole.unmap(kp, held, v, &mut room.space, va, count).await
        });
        enter.await
    });
    match unmapped {
        Ok(()) => 0,
        Err(e) => {
            pr_debug!("unmap: {}\n", Show(e));
            o.core.epoch()
        }
    }
}

pub(crate) fn queue_create(
    c: &Card,
    o: &Open,
    file: *mut DrmFile,
    engine: Engine,
) -> Result<(u32, u64), Error> {
    let mut page = MaybeUninit::uninit();
    // SAFETY: `file` is the ioctl's open file, and `page` is writable.
    let ret = unsafe { stel_glue_queue_create(file, o.core.epoch(), page.as_mut_ptr()) };
    if ret != 0 {
        return Err(from_errno("queue fence page", ret));
    }
    // SAFETY: the glue filled it in as it gave 0.
    let page: CQueuePage = unsafe { page.assume_init() };
    let queue = Held(page.queue);
    // SAFETY: the glue keeps the page until it is told the card is off it,
    // or the card is reset.
    let fence = unsafe {
        FenceWord::new(DmaBuf {
            cpu_ptr: page.word.cast(),
            device_addr: page.bus_addr,
            size: PAGE_SIZE as usize,
        })
    };
    let made = c.run(async |kp, free| {
        let named = |id: u32, held: &mut Token<level::Whole>| {
            o.queues.with(held, |queues, _| {
                if let Some(at) = queues.get_mut(id as usize) {
                    *at = queue;
                }
            });
        };
        c.core.create_queue(kp, free, &o.core, engine, fence, named).await
    });
    // The video block is powered down by a watch that finds it idle.
    c.watch_soon();
    match made {
        Ok(id) => Ok((id, page.map_offset)),
        Err(e) => {
            // One refused was never shown to the card: past that it fails
            // only as the card ends, and `o` is of no live card then.
            let off = check_open(c, o).is_ok();
            // SAFETY: `queue` came from `stel_glue_queue_create` on `file`.
            unsafe { stel_glue_queue_release(file, queue.0, off) };
            Err(e)
        }
    }
}

pub(crate) fn queue_destroy(
    c: &Card,
    o: &Open,
    file: *mut DrmFile,
    id: u32,
) -> Result<(), Error> {
    let mut gone = Released::new();
    let destroyed = c.run(async |kp, free| {
        let forgot = |off, held: &mut Token<level::Whole>| gone.take(o, id, off, held);
        c.core.destroy_queue(kp, free, &o.core, id, forgot).await
    });
    gone.release(file);
    c.watch_soon();
    destroyed
}

pub(crate) fn queue_try_submit(
    c: &Card,
    o: &Open,
    id: u32,
    ibs: &[IndirectBuffer],
) -> Result<SubmitTry, Error> {
    match c.now(|kp, free| c.core.submit(kp, free, &o.core, id, ibs)) {
        Ok(seq) => Ok(SubmitTry::Submitted(seq)),
        Err(err) if err.kind == ErrorKind::QueueFull => {
            let fence = queue_fence(c, o, id)?;
            Ok(SubmitTry::Full {
                want_seq: fence.done.saturating_add(1),
                fence,
                err,
            })
        }
        Err(e) => Err(e),
    }
}

pub(crate) struct Fence {
    pub(crate) queue: *mut CQueue,
    pub(crate) submitted: u64,
    done: u64,
}

impl Drop for Fence {
    fn drop(&mut self) {
        // SAFETY: `queue_fence` took this reference.
        unsafe { stel_glue_queue_put(self.queue) };
    }
}

pub(crate) fn queue_fence(c: &Card, o: &Open, id: u32) -> Result<Fence, Error> {
    c.now(|_, free| fence_of(c, o, id, free))
}

fn fence_of(c: &Card, o: &Open, id: u32, free: &mut Token<Free>) -> Result<Fence, Error> {
    let queue = o.queues.with(free, |queues, _| {
        let queue = queues.get(id as usize).filter(|queue| !queue.0.is_null())?.0;
        // SAFETY: the queue's own reference is there while this is, and is
        // given up only after this is taken out under this lock.
        unsafe { stel_glue_queue_get(queue) };
        Some(queue)
    });
    let queue = queue.ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, id))?;
    let mut fence = Fence {
        queue,
        submitted: 0,
        done: 0,
    };
    let at = c.core.queue(free, &o.core, id)?;
    (fence.submitted, fence.done) = (at.submitted, at.done);
    Ok(fence)
}

pub(crate) fn flush_hdp(c: &Card) -> Result<(), Error> {
    c.now(|kp, free| c.core.flush_hdp(kp, free))
}

pub(crate) fn flush_open_hdp(c: &Card, o: &Open) -> Result<(), Error> {
    c.now(|kp, free| c.core.flush_open_hdp(kp, free, &o.core))
}

pub(crate) fn check_open(c: &Card, o: &Open) -> Result<(), Error> {
    c.core.check_open(&o.core)
}

pub(crate) fn ledger(c: &Card) -> &Ledger {
    &c.ledger
}

pub(crate) fn props_ref(c: &Card) -> &DeviceProps {
    // SAFETY: initialized once in `stel_card_bring_up` before `Card` is shared.
    unsafe { (*c.props.get()).assume_init_ref() }
}

pub(crate) fn free_vram(c: &Card) -> Result<u64, Error> {
    c.run(async |kp, free| {
        let ask = c.core.ask(kp, free, Op::Look, async |whole, _, held, _| Ok(whole.free_vram_bytes(held)));
        ask.await
    })
}

pub(crate) fn from_c<'a>(p: *mut Card) -> &'a Card {
    card(p)
}

pub(crate) fn open_from_c<'a>(p: *mut Open) -> &'a Open {
    open(p)
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_sense(p: *mut Card, out: *mut CSensed) -> c_int {
    let c = card(p);
    let sensed = c.run(async |kp, free| {
        let ask = c.core.ask(kp, free, Op::Sense, async |whole, _, held, _| whole.metrics(kp, held).await);
        ask.await
    });
    let (m, free) = match sensed.and_then(|m| Ok((m, free_vram(c)?))) {
        Ok(read) => read,
        Err(e) => return errno(&e),
    };
    let total = props_ref(c).vram_size_bytes;
    let scaled = |v: u32, by: i64| i64::from(v).saturating_mul(by);
    let sensed = CSensed {
        socket_uw: scaled(m.socket_power_w, 1_000_000),
        energy_uj: c.ledger.energy_uj() as i64,
        gfx_hz: scaled(m.gfxclk_post_ds_mhz, 1_000_000),
        memory_hz: scaled(m.uclk_mhz, 1_000_000),
        edge_mc: scaled(m.temp_edge_c, 1000),
        hotspot_mc: scaled(m.temp_hotspot_c, 1000),
        memory_mc: scaled(m.temp_mem_c, 1000),
        fan_rpm: m.fan_rpm.into(),
        gfx_mv: m.vdd_gfx_mv.into(),
        gfx_busy_percent: m.gfx_activity_pct.into(),
        vram_total: total as i64,
        vram_used: total.saturating_sub(free) as i64,
    };
    // SAFETY: glue.c passes a writable `out`.
    unsafe { out.write(sensed) };
    0
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_counts_energy(p: *mut Card) -> bool {
    counts_energy(props_ref(card(p)))
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_note_end(p: *mut Card, o: *mut Open) {
    let (c, o) = (card(p), open(o));
    c.run(async |kp, free| {
        let mut noted = KVec::<u8>::new();
        c.core.queue_states(free, &o.core, |q| {
            if q.done < q.submitted {
                pr_err!("reset: {}\n", Show(q));
            }
            _ = writeln!(Text(&mut noted), "{q}");
        });
        _ = (c.last_end.take(kp, free).await).extend_from_slice(&noted, GFP_KERNEL);
    });
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_show(p: *mut Card, m: *mut c_void) {
    let c = card(p);
    let mut out = Seq(m);
    c.run(async |kp, free| {
        let show = async |seen: Option<(&Whole, &card::Parts<'_, KLock>)>,
                          held: &mut Token<level::Whole>| {
            let Some((whole, v)) = seen else {
                _ = writeln!(out, "down");
                return;
            };
            _ = writeln!(out, "{}", whole.state(kp, held, v).await);
            match whole.metrics(kp, held).await {
                Ok(metrics) => _ = writeln!(out, "{metrics}"),
                Err(e) => _ = writeln!(out, "smu metrics unread: {e}"),
            }
        };
        c.core.look(kp, free, show).await;
    });
    _ = write!(out, "{}", c.ledger);
}

#[unsafe(no_mangle)]
extern "C" fn stel_open_show(p: *mut Card, o: *mut Open, m: *mut c_void) {
    let (c, o) = (card(p), open(o));
    let mut out = Seq(m);
    c.now(|_, free| {
        (c.core).queue_states(free, &o.core, |q| _ = writeln!(out, "{q}"));
    });
}

#[unsafe(no_mangle)]
extern "C" fn stel_card_show_last_end(p: *mut Card, m: *mut c_void) {
    let c = card(p);
    c.run(async |kp, free| {
        let text = c.last_end.take(kp, free).await;
        // SAFETY: `m` is the seq_file debugfs is showing.
        unsafe { stel_glue_seq_write(m, text.as_ptr(), text.len()) };
    });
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
