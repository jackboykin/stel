//! The card shared between tasks, so that none waits for another's work.
//!
//! What a task can be kept from, and by what, is the shape of `Card`:
//!
//! - The card's state as a whole (`Whole`) is shared. Every conversation
//!   sees it, and bring-up, reset and shutdown keep it, alone. Within it
//!   each part the card is asked through has a turn of its own (`Whole`):
//!   a conversation stands only behind those that ask the same part.
//! - An open's address space is behind a turn of its own, taken before the
//!   whole: an open's conversations are in order among themselves, and it
//!   stands behind no other open until it asks the same part.
//! - What is touched with no conversation is a part behind a lock of its
//!   own, held for a few instructions: each graphics ring, the video ring
//!   with its queues, the lit pipe. A submission takes the lock of its
//!   ring and nothing else, so nothing the card is being asked keeps it.
//!
//! The order is the levels' (`level`), and `sync.rs` holds every task to
//! it. `submit`, `queue` and `on_pipe` are not `async`, so they cannot
//! wait.
//!
//! A card that has ended is reset, and what was made before a reset is not
//! the new card's. The parts say so themselves: `begin_reset` ends every
//! ring and withdraws the pipe under their locks before it returns, so no
//! submission or flip of the old card comes after it, and `finish_reset`
//! leaves every part empty. An open carries the number of the card it was
//! made on, and a queue's name is never given twice.

use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU64, Ordering};

use super::bits::Bits;
use super::dcn::v4_1_0::Scan;
use super::device::{Pipe, Showing, VideoQueue, Whole};
use super::edid::Mode;
use super::error::{Error, ErrorKind};
use super::iface::{Engine, MAX_QUEUES};
use super::ledger::{Holder, Op};
use super::nbif::v6_3_1::Hdp;
use super::platform::{FenceWord, LogLevel, Platform};
use super::pm4::{IndirectBuffer, MAX_GFX_QUEUE_SLOTS, QueueKind, QueueSpec, Ring};
use super::props::Scanout;
use super::state::QueueState;
use super::sync::{Before, Free, Lock, RawLock, Share, Token, Turn};
use super::vcn::v5_0_0::{self as vcn5, MAX_VIDEO_QUEUES, VideoDoor, VideoRing};
use super::vm::AddressSpace;

pub mod level {
    use super::super::sync::{Before, Free, Level, order};

    order!(Space, Whole, Display, Video, Hub, Psp, Smu, Part);

    /// A level before every part of the whole: what a task holds as it
    /// begins to ask the card.
    pub trait Outside:
        Before<Display> + Before<Video> + Before<Hub> + Before<Psp> + Before<Smu> + Before<Part>
    {
    }

    impl<K> Outside for K where
        K: Before<Display> + Before<Video> + Before<Hub> + Before<Psp> + Before<Smu> + Before<Part>
    {
    }
}

/// The card's queue slots, free and taken. Those past the last there is
/// are taken from the start.
type Slots = Bits<2>;
const _: () = assert!(MAX_GFX_QUEUE_SLOTS <= 2 * 64);

const GFX_SLOTS: usize = MAX_GFX_QUEUE_SLOTS as usize;
const VIDEO_SLOTS: usize = MAX_VIDEO_QUEUES as usize;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Down,
    Live,
    /// Ended, and asked nothing more: a reset is due.
    Dead,
    /// Between the two halves of a reset.
    Resetting,
    /// A reset did not bring it up again.
    Failed,
}

impl State {
    const fn has_whole(self) -> bool {
        matches!(self, Self::Live | Self::Dead | Self::Resetting)
    }
}

struct Body<R: RawLock> {
    /// Brought up and ended in place, so its several KiB never pass
    /// through a stack: there while `state.has_whole()`.
    whole: MaybeUninit<Whole<R>>,
    /// Never `Dead`: a live card whose whole has ended is.
    state: State,
}

impl<R: RawLock> Body<R> {
    fn whole(&self) -> Option<&Whole<R>> {
        // SAFETY: `whole` is brought up before `state` says so, and ended
        // after it no longer does.
        (self.state.has_whole()).then(|| unsafe { self.whole.assume_init_ref() })
    }

    fn whole_mut(&mut self) -> Option<&mut Whole<R>> {
        // SAFETY: as `whole`.
        (self.state.has_whole()).then(|| unsafe { self.whole.assume_init_mut() })
    }

    fn state(&self) -> State {
        match self.whole() {
            Some(whole) if self.state == State::Live && whole.ended() => State::Dead,
            _ => self.state,
        }
    }
}

/// The card's generation and whether it has ended or faulted, in one
/// atomic word so callers never read an old generation beside a cleared
/// fault flag: bit 0 is set while lost, the upper 63 bits are the epoch
/// (starting at 1).
struct Phase(AtomicU64);

impl Phase {
    const LOST: u64 = 1;

    const fn new() -> Self {
        Self(AtomicU64::new(1 << 1))
    }

    fn load(&self) -> (u64, bool) {
        let raw = self.0.load(Ordering::Acquire);
        (raw >> 1, raw & Self::LOST != 0)
    }

    fn epoch(&self) -> u64 {
        self.load().0
    }

    fn lost(&self) -> bool {
        self.load().1
    }

    /// Mark the current epoch lost; returns whether this is the first word.
    fn mark_lost(&self) -> bool {
        self.0.fetch_or(Self::LOST, Ordering::AcqRel) & Self::LOST == 0
    }

    /// Advance to the next epoch (still lost until bring-up succeeds),
    /// returning the epoch just ended. Called only while keeping `body`.
    fn advance(&self) -> u64 {
        let over = self.epoch();
        let next = over.wrapping_add(1);
        self.0.store((next << 1) | Self::LOST, Ordering::Release);
        over
    }

    /// Bring-up succeeded for the current epoch; clear the lost bit.
    /// Called only while keeping `body`.
    fn revive(&self) {
        self.0.fetch_and(!Self::LOST, Ordering::AcqRel);
    }
}

/// A bit for each pasid whose client touched what it does not hold, until
/// its queues are ended for it.
struct Faulted([AtomicU64; (1 << u16::BITS) / 64]);

impl Faulted {
    fn at(&self, pasid: u16) -> (&AtomicU64, u64) {
        (&self.0[usize::from(pasid) / 64], 1 << (pasid % 64))
    }

    fn note(&self, pasid: u16) -> bool {
        let (word, bit) = self.at(pasid);
        word.fetch_or(bit, Ordering::AcqRel) & bit == 0
    }

    fn take(&self, pasid: u16) -> bool {
        let (word, bit) = self.at(pasid);
        word.fetch_and(!bit, Ordering::AcqRel) & bit != 0
    }
}

/// Proof that an open belongs to the card's current, live epoch.
/// Only `Card::live_open` and `Card::see_for` mint one, and `Slot::live`
/// requires it so no submission can reach a queue of an ended or prior card.
#[derive(Clone, Copy)]
struct LiveOpen(());

struct Owned<W> {
    serial: u64,
    work: W,
}

/// A place for a queue's state. An ended queue is kept, to be told of,
/// until its card is reset; it is handed nothing.
enum Slot<W> {
    Free,
    Live(Owned<W>),
    Ended(Owned<W>),
}

impl<W> Slot<W> {
    fn live(&mut self, _live: LiveOpen, serial: u64) -> Option<&mut W> {
        match self {
            Self::Live(owned) if owned.serial == serial => Some(&mut owned.work),
            _ => None,
        }
    }

    /// The state of the queue `serial` names, and whether it has ended.
    fn kept(&self, serial: u64) -> Option<(&W, bool)> {
        match self {
            Self::Live(owned) if owned.serial == serial => Some((&owned.work, false)),
            Self::Ended(owned) if owned.serial == serial => Some((&owned.work, true)),
            _ => None,
        }
    }

    fn take(&mut self, serial: u64) -> Option<W> {
        match core::mem::replace(self, Self::Free) {
            Self::Live(owned) | Self::Ended(owned) if owned.serial == serial => Some(owned.work),
            other => {
                *self = other;
                None
            }
        }
    }

    fn end(&mut self) {
        *self = match core::mem::replace(self, Self::Free) {
            Self::Live(owned) => Self::Ended(owned),
            other => other,
        };
    }
}

/// A process's queue: a ring of its own on the graphics block, or a turn
/// on the video block's one ring.
enum Work {
    Graphics(Ring),
    Video(VideoQueue),
}

struct VideoPart {
    ring: VideoRing,
    queues: [Slot<VideoQueue>; VIDEO_SLOTS],
}

impl VideoPart {
    const fn new() -> Self {
        Self {
            ring: VideoRing::new(),
            queues: [const { Slot::Free }; VIDEO_SLOTS],
        }
    }
}

/// A queue's name: where its state is on the card, and which of the
/// queues ever put there it is. An open holds names, never the state.
#[derive(Clone, Copy)]
struct Name {
    video: bool,
    slot: u8,
    serial: u64,
}

impl Name {
    const VIDEO: u64 = 1 << 8;
    /// In place of a hung queue's name, for its id to go to no other.
    const HUNG: u64 = 1;

    const fn pack(self) -> u64 {
        self.serial << 9 | (self.video as u64) << 8 | self.slot as u64
    }

    /// No name packs to 0 or `HUNG`: the first serial is 1.
    const fn unpack(packed: u64) -> Option<Self> {
        match packed {
            0 | Self::HUNG => None,
            _ => Some(Self {
                video: packed & Self::VIDEO != 0,
                slot: packed as u8,
                serial: packed >> 9,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct QueueAt {
    pub submitted: u64,
    pub done: u64,
    pub video: bool,
    pub stood_ms: Option<u32>,
    /// Its card is being reset: it is handed nothing more.
    pub ended: bool,
}

pub struct Card<R: RawLock> {
    body: Share<level::Whole, Body<R>, R>,
    rings: [Lock<level::Part, Slot<Ring>, R>; GFX_SLOTS],
    video: Lock<level::Part, VideoPart, R>,
    pipe: Lock<level::Part, Option<Pipe>, R>,
    hdp: Lock<level::Part, Option<Hdp>, R>,
    slots: Lock<level::Part, Slots, R>,
    /// The last queue name given.
    serial: AtomicU64,
    /// The card's generation and whether it has ended or faulted.
    phase: Phase,
    faulted: Faulted,
    /// Which call keeps the whole, for the ledger.
    holder: Holder,
}

pub struct Parts<'a, R: RawLock> {
    card: &'a Card<R>,
}

impl<R: RawLock> VideoDoor for Parts<'_, R> {
    fn ring<K: Before<level::Part>, U>(
        &self,
        held: &mut Token<K>,
        f: impl FnOnce(&mut VideoRing) -> U,
    ) -> U {
        (self.card.video).with(held, |part, _| f(&mut part.ring))
    }
}

struct Cx<'a, R: RawLock> {
    whole: &'a Whole<R>,
    door: Parts<'a, R>,
    held: &'a mut Token<level::Whole>,
    epoch: u64,
}

/// One open of the card: an address space and the names of its queues.
pub struct Open<R: RawLock = super::sync::Solo> {
    epoch: u64,
    pasid: u16,
    names: [AtomicU64; MAX_QUEUES],
    room: Turn<level::Space, Room, R>,
}

pub struct Room {
    live: bool,
    pub space: AddressSpace,
}

impl<R: RawLock> Open<R> {
    /// The number of the card this was opened on.
    pub const fn epoch(&self) -> u64 {
        self.epoch
    }

    #[cfg(test)]
    pub(super) fn space(&mut self) -> &mut AddressSpace {
        &mut self.room.get_mut().space
    }

    fn name(&self, id: u32) -> Result<Name, Error> {
        (self.names.get(id as usize))
            .and_then(|name| Name::unpack(name.load(Ordering::Acquire)))
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, id))
    }

    fn names(&self) -> impl Iterator<Item = (u32, Name)> {
        (0..MAX_QUEUES as u32)
            .zip(&self.names)
            .filter_map(|(id, name)| {
                Name::unpack(name.load(Ordering::Acquire)).map(|name| (id, name))
            })
    }

    /// Forget a queue's name, if `id` has one: the caller alone then has
    /// it.
    fn drop_name(&self, id: u32) -> Option<Name> {
        let name = self.names.get(id as usize)?;
        Name::unpack(name.swap(0, Ordering::AcqRel))
    }

    fn keep_id(&self, id: u32) {
        if let Some(name) = self.names.get(id as usize) {
            name.store(Name::HUNG, Ordering::Release);
        }
    }
}

fn unhealthy() -> Error {
    ErrorKind::Lost.at("card healthy", 0u8, 0u8)
}

fn gone(name: Name) -> Error {
    ErrorKind::Lost.at("queue of this card", name.slot, name.serial)
}

impl<R: RawLock> Card<R> {
    /// Make a card at `at`, down.
    ///
    /// # Safety
    /// `at` is valid for writes, and the card stays there for as long as
    /// it is used.
    pub unsafe fn make(at: *mut Self) {
        // SAFETY: the caller's. Each field is written in its place; the
        // body's `whole` is written by `bring_up`.
        unsafe {
            let body = Share::make(&raw mut (*at).body);
            (&raw mut (*body).state).write(State::Down);
            let rings = (&raw mut (*at).rings).cast::<Lock<level::Part, Slot<Ring>, R>>();
            for i in 0..GFX_SLOTS {
                Lock::make(rings.add(i)).write(Slot::Free);
            }
            Lock::make(&raw mut (*at).video).write(const { VideoPart::new() });
            Lock::make(&raw mut (*at).pipe).write(None);
            Lock::make(&raw mut (*at).hdp).write(None);
            Lock::make(&raw mut (*at).slots).write(Slots::clear_below(MAX_GFX_QUEUE_SLOTS));
            (&raw mut (*at).serial).write(AtomicU64::new(0));
            (&raw mut (*at).phase).write(Phase::new());
            (&raw mut (*at).faulted).write_bytes(0, 1);
            (&raw mut (*at).holder).write(Holder::default());
            // Every field there is, so that one added is written above:
            // all are by now, but `whole`, which need not be.
            let Self {
                body: _,
                rings: _,
                video: _,
                pipe: _,
                hdp: _,
                slots: _,
                serial: _,
                phase: _,
                faulted: _,
                holder: _,
            } = &*at;
            let Body { whole: _, state: _ } = &*body;
        }
    }

    /// The number of the card that is, or is being brought, up.
    pub fn epoch(&self) -> u64 {
        self.phase.epoch()
    }

    /// Whether the card has ended or faulted, and no reset has brought it
    /// up since.
    pub fn lost(&self) -> bool {
        self.phase.lost()
    }

    /// Note a fault of the client `pasid`, whose queues the next `watch`
    /// ends. One of pasid 0 is the card's own, which is asked nothing more
    /// until it is reset. Whether this is the first word of it. Takes no
    /// lock, so an interrupt handler may call it.
    pub fn fault(&self, pasid: u16) -> bool {
        match pasid {
            0 => self.phase.mark_lost(),
            _ => self.faulted.note(pasid),
        }
    }

    pub fn check_open(&self, open: &Open<R>) -> Result<(), Error> {
        self.live_open(open).map(|_| ())
    }

    /// Prove that `open` belongs to the card's current, live epoch.
    fn live_open(&self, open: &Open<R>) -> Result<LiveOpen, Error> {
        let (epoch, lost) = self.phase.load();
        if lost {
            return Err(unhealthy());
        }
        if open.epoch != epoch {
            return Err(ErrorKind::Lost.at("open address space", open.epoch, epoch));
        }
        Ok(LiveOpen(()))
    }

    /// Keep the whole for `f`, whatever state the card is in: no
    /// conversation runs beside it.
    async fn keep<P: Platform, K: Before<level::Whole>, T>(
        &self,
        p: &P,
        held: &mut Token<K>,
        op: Op,
        f: impl AsyncFnOnce(&mut Body<R>, &mut Token<level::Whole>) -> T,
    ) -> T {
        let behind = self.holder.get();
        let asked = p.now_ns();
        let mut body = self.body.keep(p, held).await;
        let got = p.now_ns();
        self.holder.set(Some(op));
        let (body, held) = body.parts();
        let out = f(body, held).await;
        // Before the whole is let go, so the next keeper's name is not the
        // one cleared.
        self.holder.set(None);
        let kept = p.now_ns().saturating_sub(got);
        (p.ledger()).called(op, behind, got.saturating_sub(asked), kept);
        out
    }

    /// A conversation with the card, which must be live, beside any other
    /// that asks other parts. A card found ended as it closes is asked
    /// nothing more, and its host is told.
    async fn see_live<P: Platform, K: Before<level::Whole>, T>(
        &self,
        p: &P,
        held: &mut Token<K>,
        op: Op,
        f: impl AsyncFnOnce(&mut Cx<'_, R>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let behind = self.holder.get();
        let asked = p.now_ns();
        let mut body = self.body.see(p, held).await;
        let got = p.now_ns();
        let (body, held) = body.parts();
        let (epoch, lost) = self.phase.load();
        let out = match (body.state(), body.whole()) {
            (State::Down, _) => Err(ErrorKind::InvalidArgument.at("card is up", 0u8, 0u8)),
            (State::Live, Some(whole)) if !lost => {
                let mut cx = Cx {
                    whole,
                    door: Parts { card: self },
                    held,
                    epoch,
                };
                let out = f(&mut cx).await;
                if whole.ended() && self.phase.mark_lost() {
                    p.ended();
                }
                out
            }
            _ => Err(unhealthy()),
        };
        let kept = p.now_ns().saturating_sub(got);
        (p.ledger()).called(op, behind, got.saturating_sub(asked), kept);
        out
    }

    /// As `see_live`, for an open, which must be of this card: its space's
    /// turn first, then the whole.
    async fn see_for<P: Platform, T>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        op: Op,
        open: &Open<R>,
        f: impl AsyncFnOnce(&mut Cx<'_, R>, &mut Room) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut room = open.room.take(p, free).await;
        let (room, held) = room.parts();
        self.see_live(p, held, op, async |cx| {
            if !room.live {
                return Err(ErrorKind::InvalidArgument.at("open address space live", 0u8, 0u8));
            }
            if open.epoch != cx.epoch {
                return Err(ErrorKind::Lost.at("open address space", open.epoch, cx.epoch));
            }
            f(cx, room).await
        })
        .await
    }

    /// Ask the live card: `f` sees the whole for as long as it runs, beside
    /// others, and is told the card's number.
    pub async fn ask<P: Platform, T>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        op: Op,
        f: impl AsyncFnOnce(&Whole<R>, &Parts<'_, R>, &mut Token<level::Whole>, u64) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.see_live(p, free, op, async |cx| {
            f(cx.whole, &cx.door, cx.held, cx.epoch).await
        })
        .await
    }

    /// Ask the live card on behalf of `open`, whose space `f` has too.
    pub async fn enter<P: Platform, T>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        op: Op,
        open: &Open<R>,
        f: impl AsyncFnOnce(
            &Whole<R>,
            &Parts<'_, R>,
            &mut Token<level::Whole>,
            &mut Room,
        ) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.see_for(p, free, op, open, async |cx, room| {
            f(cx.whole, &cx.door, cx.held, room).await
        })
        .await
    }

    /// Look at the whole of a card that is up, ended or not, as one that
    /// shows its state does.
    pub async fn look<P: Platform, T>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        f: impl AsyncFnOnce(Option<(&Whole<R>, &Parts<'_, R>)>, &mut Token<level::Whole>) -> T,
    ) -> T {
        let mut body = self.body.see(p, free).await;
        let (body, held) = body.parts();
        let up = matches!(body.state(), State::Live | State::Dead);
        let door = Parts { card: self };
        f(
            body.whole().filter(|_| up).map(|whole| (whole, &door)),
            held,
        )
        .await
    }

    /// As `look`, with no conversation beside it.
    #[cfg(test)]
    pub(super) async fn look_still<P: Platform, T>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        f: impl AsyncFnOnce(Option<(&Whole<R>, &mut Token<level::Whole>)>) -> T,
    ) -> T {
        self.keep(p, free, Op::Show, async |body, held| {
            let up = matches!(body.state(), State::Live | State::Dead);
            f(body.whole().filter(|_| up).map(|whole| (whole, held))).await
        })
        .await
    }

    pub async fn bring_up<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        up: impl FnOnce(&Whole<R>, Showing),
    ) -> Result<(), Error> {
        self.keep(p, free, Op::BringUp, async |body, held| {
            if body.state != State::Down {
                return Err(ErrorKind::InvalidArgument.at("card is down", 0u8, 0u8));
            }
            self.raise(p, body, held, up).await
        })
        .await
    }

    async fn raise<P: Platform>(
        &self,
        p: &P,
        body: &mut Body<R>,
        held: &mut Token<level::Whole>,
        up: impl FnOnce(&Whole<R>, Showing),
    ) -> Result<(), Error> {
        Whole::bring_up_in_place(&mut body.whole, p).await?;
        body.state = State::Live;
        // SAFETY: `bring_up_in_place` filled it.
        let whole = unsafe { body.whole.assume_init_mut() };
        let (shown, hdp) = (whole.showing(), whole.hdp());
        self.pipe.with(held, |pipe, _| *pipe = shown.pipe);
        self.hdp.with(held, |at, _| *at = Some(hdp));
        up(whole, shown);
        Ok(())
    }

    /// End every part: nothing is submitted or flipped from here on.
    fn end_parts(&self, held: &mut Token<level::Whole>) {
        self.pipe.with(held, |pipe, _| *pipe = None);
        self.hdp.with(held, |hdp, _| *hdp = None);
        for ring in &self.rings {
            ring.with(held, |slot, _| slot.end());
        }
        self.video.with(held, |part, _| {
            part.queues.iter_mut().for_each(Slot::end);
            part.ring.end();
        });
    }

    fn clear_parts(&self, held: &mut Token<level::Whole>) {
        for ring in &self.rings {
            ring.with(held, |slot, _| *slot = Slot::Free);
        }
        self.video
            .with(held, |part, _| *part = const { VideoPart::new() });
        (self.slots).with(held, |slots, _| {
            *slots = Slots::clear_below(MAX_GFX_QUEUE_SLOTS);
        });
    }

    /// End the whole in place by `end`. Whether the card was reset, or
    /// was down already, and so reaches no host memory.
    async fn lower<P: Platform>(
        &self,
        p: &P,
        body: &mut Body<R>,
        held: &mut Token<level::Whole>,
        handoff: bool,
    ) -> bool {
        if !body.state.has_whole() {
            return true;
        }
        self.end_parts(held);
        let handoff = handoff && body.state() == State::Live;
        body.state = State::Down;
        let door = Parts { card: self };
        // SAFETY: the whole was there, as the state said; it is not used
        // again until `raise` fills it.
        let res = unsafe {
            match handoff {
                true => Whole::handoff_in_place(&mut body.whole, p, held, &door).await,
                false => Whole::shutdown_in_place(&mut body.whole, p, held, &door).await,
            }
        };
        self.clear_parts(held);
        match res {
            Ok(()) => true,
            Err(e) => {
                let what = if handoff {
                    "handoff, so a shutdown"
                } else {
                    "shutdown"
                };
                p.log(LogLevel::Error, format_args!("{what}: {e}"));
                false
            }
        }
    }

    /// Leave the card as power-on does. False if the reset failed, and
    /// the card may still reach host memory.
    pub async fn shut_down<P: Platform>(&self, p: &P, free: &mut Token<Free>) -> bool {
        self.keep(p, free, Op::ShutDown, async |body, held| {
            self.lower(p, body, held, false).await
        })
        .await
    }

    /// Leave the card running and lit for the next driver to take over;
    /// one that cannot be handed off is shut down instead. False if the
    /// card may still reach host memory.
    pub async fn hand_off<P: Platform>(&self, p: &P, free: &mut Token<Free>) -> bool {
        self.keep(p, free, Op::ShutDown, async |body, held| {
            self.lower(p, body, held, true).await
        })
        .await
    }

    /// For a machine going down: stop the display and take the card off
    /// the bus, with no reset.
    pub async fn halt<P: Platform>(&self, p: &P, free: &mut Token<Free>) {
        self.keep(p, free, Op::ShutDown, async |body, held| {
            self.end_parts(held);
            let Some(whole) = body.whole_mut() else {
                return;
            };
            if let Err(e) = whole.halt(p).await {
                p.log(LogLevel::Error, format_args!("halt: {e}"));
            }
        })
        .await;
    }

    /// The first half of a reset, for a card that ended or faulted: end
    /// its parts, show `note` the whole as it ended and whether it ended
    /// by itself, and give the number of the card that is over. 0 where
    /// no reset is due, as where one has begun. The host takes its own
    /// memory back from the card between this and `finish_reset`.
    pub async fn begin_reset<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        note: impl AsyncFnOnce(&Whole<R>, &Parts<'_, R>, &mut Token<level::Whole>, bool),
    ) -> u64 {
        self.keep(p, free, Op::Reset, async |body, held| {
            let ended = body.state() == State::Dead;
            if !(ended || body.state() == State::Live && self.lost()) {
                return 0;
            }
            self.end_parts(held);
            let _ = self.phase.mark_lost();
            if let Some(whole) = body.whole() {
                let door = Parts { card: self };
                note(whole, &door, held, ended).await;
            }
            let over = self.phase.advance();
            body.state = State::Resetting;
            over
        })
        .await
    }

    /// The second half: shut the card down, which resets it, and bring it
    /// up again, showing `up` what came up. Whether the reset went
    /// through, and the bring-up's result.
    pub async fn finish_reset<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        up: impl FnOnce(&Whole<R>, Showing),
    ) -> (bool, Result<(), Error>) {
        self.keep(p, free, Op::Reset, async |body, held| {
            if body.state != State::Resetting {
                let e = ErrorKind::InvalidArgument.at("card is resetting", 0u8, 0u8);
                return (false, Err(e));
            }
            let reset = self.lower(p, body, held, false).await;
            let raised = self.raise(p, body, held, up).await;
            match raised {
                Ok(()) => self.phase.revive(),
                Err(_) => body.state = State::Failed,
            }
            (reset, raised)
        })
        .await
    }

    /// Open the card at `at`.
    ///
    /// # Safety
    /// `at` is valid for writes. It holds an open once this gives `Ok`,
    /// and nothing to drop otherwise.
    pub async unsafe fn open<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        at: *mut Open<R>,
    ) -> Result<(), Error> {
        self.see_live(p, free, Op::Open, async |cx| {
            // SAFETY: the caller's. The space is made in its place, as it
            // is too large to pass through a stack; it is the last that
            // can fail, so nothing is left to drop where it does.
            unsafe {
                let room = Turn::make(&raw mut (*at).room);
                let space = (&raw mut (*room).space).cast::<MaybeUninit<AddressSpace>>();
                cx.whole
                    .create_address_space_in_place(p, cx.held, &mut *space)?;
                (&raw mut (*room).live).write(true);
                (&raw mut (*at).epoch).write(cx.epoch);
                (&raw mut (*at).pasid).write((*room).space.pasid);
                // What the pasid's last owner did is not this one's.
                _ = self.faulted.take((*room).space.pasid);
                let names = (&raw mut (*at).names).cast::<AtomicU64>();
                for i in 0..MAX_QUEUES {
                    names.add(i).write(AtomicU64::new(0));
                }
                // Every field there is, so that one added is written
                // above.
                let Open {
                    epoch: _,
                    pasid: _,
                    names: _,
                    room: _,
                } = &*at;
                let Room { live: _, space: _ } = &*room;
            }
            Ok(())
        })
        .await
    }

    pub async fn create_queue<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        open: &Open<R>,
        engine: Engine,
        fence: FenceWord,
        named: impl FnOnce(u32, &mut Token<level::Whole>),
    ) -> Result<u32, Error> {
        self.see_for(p, free, Op::QueueCreate, open, async |cx, room| {
            let full = ErrorKind::QueueFull.at("queues per open", 0u8, MAX_QUEUES);
            let none = |name: &&AtomicU64| name.load(Ordering::Acquire) == 0;
            let ids = 0..MAX_QUEUES as u32;
            let (id, place) = ids.zip(&open.names).find(|(_, n)| none(n)).ok_or(full)?;
            let name = match engine {
                Engine::Graphics => {
                    self.create_ring(p, cx, room, QueueKind::Graphics, fence)
                        .await?
                }
                Engine::Compute => {
                    self.create_ring(p, cx, room, QueueKind::Compute, fence)
                        .await?
                }
                Engine::Video => self.create_video(p, cx, room, fence).await?,
            };
            named(id, cx.held);
            place.store(name.pack(), Ordering::Release);
            Ok(id)
        })
        .await
    }

    /// The next queue name's serial, never given before.
    fn serial(&self) -> u64 {
        self.serial.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    }

    async fn create_ring<P: Platform>(
        &self,
        p: &P,
        cx: &mut Cx<'_, R>,
        room: &mut Room,
        kind: QueueKind,
        fence: FenceWord,
    ) -> Result<Name, Error> {
        let full = ErrorKind::QueueFull.at("card queue slots", 0u8, MAX_GFX_QUEUE_SLOTS);
        let slot = (self.slots).with(cx.held, |slots, _| {
            let slot = slots.first_clear(0, MAX_GFX_QUEUE_SLOTS)?;
            slots.set(slot);
            Some(slot)
        });
        let slot = slot.ok_or(full)?;
        let place = self.rings.get(slot as usize).ok_or(full)?;
        let spec = QueueSpec { kind, slot, fence };
        let made = (cx.whole)
            .create_user_queue(p, cx.held, &mut room.space, spec)
            .await;
        let queue = match made {
            Ok(queue) => queue,
            Err(e) => {
                (self.slots).with(cx.held, |slots, _| slots.clear(slot));
                return Err(e);
            }
        };
        let serial = self.serial();
        let work = Ring::new(queue);
        place.with(cx.held, |at, _| {
            *at = Slot::Live(Owned { serial, work });
        });
        Ok(Name {
            video: false,
            slot: slot as u8,
            serial,
        })
    }

    async fn create_video<P: Platform>(
        &self,
        p: &P,
        cx: &mut Cx<'_, R>,
        room: &mut Room,
        fence: FenceWord,
    ) -> Result<Name, Error> {
        let work = (cx.whole)
            .create_video_queue(p, cx.held, &cx.door, &mut room.space, fence)
            .await?;
        let serial = self.serial();
        let put = self.video.with(cx.held, |part, _| {
            let free = |slot: &&mut Slot<VideoQueue>| matches!(slot, Slot::Free);
            let slots = 0..VIDEO_SLOTS as u8;
            let (at, place) = slots.zip(&mut part.queues).find(|(_, s)| free(s))?;
            *place = Slot::Live(Owned { serial, work });
            Some(at)
        });
        match put {
            Some(slot) => Ok(Name {
                video: true,
                slot,
                serial,
            }),
            None => {
                (cx.whole)
                    .destroy_video_queue(p, cx.held, &cx.door, work, &mut room.space)
                    .await?;
                Err(ErrorKind::QueueFull.at("video queues on the card", 0u8, MAX_VIDEO_QUEUES))
            }
        }
    }

    /// Take the state of the queue `name` names out of its place:
    /// nothing more is submitted to it.
    fn take_work(&self, held: &mut Token<level::Whole>, name: Name) -> Result<Work, Error> {
        let at = usize::from(name.slot);
        let work = if name.video {
            self.video.with(held, |part, _| {
                (part.queues.get_mut(at)?.take(name.serial)).map(Work::Video)
            })
        } else {
            self.rings.get(at).and_then(|place| {
                place.with(held, |slot, _| slot.take(name.serial).map(Work::Graphics))
            })
        };
        work.ok_or(gone(name))
    }

    async fn end_work<P: Platform>(
        &self,
        p: &P,
        cx: &mut Cx<'_, R>,
        room: &mut Room,
        name: Name,
    ) -> Result<(), Error> {
        let Cx {
            whole, door, held, ..
        } = cx;
        match self.take_work(held, name)? {
            Work::Video(queue) => {
                (whole.destroy_video_queue(p, *held, door, queue, &mut room.space)).await
            }
            Work::Graphics(ring) => {
                let queue = ring.into_queue();
                let slot = queue.slot;
                (whole.destroy_gfx_queue(p, *held, door, queue, &mut room.space)).await?;
                (self.slots).with(*held, |slots, _| slots.clear(slot.into()));
                Ok(())
            }
        }
    }

    /// `forgot` is told whether the card is off the queue: one that is not
    /// may write its fence word until the card is reset.
    pub async fn destroy_queue<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        open: &Open<R>,
        id: u32,
        forgot: impl FnOnce(bool, &mut Token<level::Whole>),
    ) -> Result<(), Error> {
        self.see_for(p, free, Op::QueueDestroy, open, async |cx, room| {
            let name = open
                .drop_name(id)
                .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, id))?;
            let ended = self.end_work(p, cx, room, name).await;
            forgot(ended.is_ok(), cx.held);
            ended
        })
        .await
    }

    /// Tell `open`'s graphics queues that `elapsed_ms` passed since they
    /// were last watched: whether any has work outstanding. A queue whose
    /// fence stood still with work behind it for `HANG_MS` has hung: the
    /// scheduler takes it off the card, the others left running, it is
    /// destroyed, and `forgot` is told as by `quiesce`. All of a client that
    /// faulted are ended so at once, as the card does not say which did. A
    /// scheduler that does not give one up ends the card. A video queue whose
    /// job the block hung on is destroyed and told of likewise: the block was
    /// powered down when it was found.
    pub async fn watch<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        open: &Open<R>,
        elapsed_ms: u32,
        mut forgot: impl FnMut(u32, bool, &mut Token<level::Whole>),
    ) -> Result<bool, Error> {
        self.see_for(p, free, Op::Watch, open, async |cx, room| {
            let mut busy = false;
            let live = LiveOpen(());
            let faulted = self.faulted.take(open.pasid);
            for (id, name) in open.names() {
                if name.video {
                    let hung = self.video.with(cx.held, |part, _| {
                        let queue = part
                            .queues
                            .get_mut(usize::from(name.slot))?
                            .live(live, name.serial)?;
                        Some(part.ring.hung(queue.fence))
                    });
                    if hung != Some(true) {
                        continue;
                    }
                    p.log(
                        LogLevel::Error,
                        format_args!("video queue hung, and is ended: pasid {}", open.pasid),
                    );
                } else {
                    let Some(place) = self.rings.get(usize::from(name.slot)) else {
                        continue;
                    };
                    let working = place.with(cx.held, |slot, _| {
                        let ring = slot.live(live, name.serial)?;
                        ring.busy().then_some(ring.queue().kind)
                    });
                    let behind = match working {
                        Some(kind) => (cx.whole.behind(p, cx.held, kind, name.slot.into())).await?,
                        None => false,
                    };
                    let judged = cx.whole.condemned(name.slot.into());
                    let watched = place.with(cx.held, |slot, _| {
                        let ring = slot.live(live, name.serial)?;
                        if faulted || judged {
                            ring.condemn();
                        }
                        Some(ring.watch(elapsed_ms, behind))
                    });
                    match watched {
                        None => continue,
                        Some(Ok(outstanding)) => {
                            busy |= outstanding;
                            continue;
                        }
                        Some(Err(_)) if faulted => p.log(
                            LogLevel::Error,
                            format_args!(
                                "queue is taken off the card: pasid {} faulted",
                                open.pasid
                            ),
                        ),
                        Some(Err(_)) if judged => p.log(
                            LogLevel::Error,
                            format_args!(
                                "queue is taken off the card: pasid {} kept others waiting",
                                open.pasid
                            ),
                        ),
                        Some(Err(hung)) => p.log(
                            LogLevel::Error,
                            format_args!("queue is taken off the card: {hung}"),
                        ),
                    }
                }
                open.keep_id(id);
                let ended = self.end_work(p, cx, room, name).await;
                forgot(id, ended.is_ok(), cx.held);
                ended?;
            }
            Ok(busy)
        })
        .await
    }

    /// Destroy every queue `open` has, telling `forgot` each id, and of each
    /// what `destroy_queue` tells. On a
    /// card that is not the open's any more, or not live, the names are
    /// forgotten and the card is asked nothing.
    pub async fn quiesce<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        open: &Open<R>,
        mut forgot: impl FnMut(u32, bool, &mut Token<level::Whole>),
    ) {
        let ended = self
            .see_for(p, free, Op::Close, open, async |cx, room| {
                self.end_queues(p, cx, room, open, &mut forgot).await;
                Ok(())
            })
            .await;
        if ended.is_err() {
            self.forget(p, free, open, forgot).await;
        }
    }

    async fn end_queues<P: Platform>(
        &self,
        p: &P,
        cx: &mut Cx<'_, R>,
        room: &mut Room,
        open: &Open<R>,
        forgot: &mut impl FnMut(u32, bool, &mut Token<level::Whole>),
    ) {
        for id in 0..MAX_QUEUES as u32 {
            let Some(name) = open.drop_name(id) else {
                continue;
            };
            let ended = self.end_work(p, cx, room, name).await;
            forgot(id, ended.is_ok(), cx.held);
            if let Err(e) = ended {
                p.log(LogLevel::Debug, format_args!("close queue: {e}"));
            }
        }
    }

    /// Forget the names of an open the card is asked nothing for.
    async fn forget<P: Platform, K: Before<level::Whole>>(
        &self,
        p: &P,
        held: &mut Token<K>,
        open: &Open<R>,
        mut forgot: impl FnMut(u32, bool, &mut Token<level::Whole>),
    ) {
        let mut body = self.body.see(p, held).await;
        let (_, held) = body.parts();
        for id in 0..MAX_QUEUES as u32 {
            if open.drop_name(id).is_some() {
                forgot(id, false, held);
            }
        }
    }

    /// As `quiesce`, and then give the open's space back to the card. The
    /// open is good for nothing after.
    pub async fn close<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        open: &Open<R>,
        mut forgot: impl FnMut(u32, bool, &mut Token<level::Whole>),
    ) {
        let closed = self
            .see_for(p, free, Op::Close, open, async |cx, room| {
                self.end_queues(p, cx, room, open, &mut forgot).await;
                let freed = (cx.whole).destroy_address_space_in_place(p, cx.held, &mut room.space);
                if let Err(e) = freed {
                    p.log(LogLevel::Error, format_args!("close: {e}"));
                }
                room.live = false;
                Ok(())
            })
            .await;
        if closed.is_err() {
            let mut room = open.room.take(p, free).await;
            let (room, held) = room.parts();
            room.live = false;
            self.forget(p, held, open, forgot).await;
        }
    }

    /// Submit `ibs` on `open`'s queue `id`: the submission's number.
    /// Takes the lock of the queue's ring and nothing else.
    pub fn submit<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        open: &Open<R>,
        id: u32,
        ibs: &[IndirectBuffer],
    ) -> Result<u64, Error> {
        let live = self.live_open(open)?;
        let name = open.name(id)?;
        let at = usize::from(name.slot);
        let began = p.now_ns();
        let seq = if name.video {
            self.video.with(free, |part, _| {
                let VideoPart { ring, queues } = part;
                let queue = queues
                    .get_mut(at)
                    .and_then(|slot| slot.live(live, name.serial));
                queue.ok_or(gone(name))?.submit(p, ring, ibs)
            })
        } else {
            let place = self.rings.get(at).ok_or(gone(name))?;
            place.with(free, |slot, _| {
                (slot.live(live, name.serial).ok_or(gone(name))?).submit(p, ibs)
            })
        };
        (p.ledger()).called(Op::Submit, None, 0, p.now_ns().saturating_sub(began));
        seq
    }

    pub fn queue(&self, free: &mut Token<Free>, open: &Open<R>, id: u32) -> Result<QueueAt, Error> {
        self.queue_at(free, open.name(id)?)
    }

    fn queue_at(&self, free: &mut Token<Free>, name: Name) -> Result<QueueAt, Error> {
        let at = usize::from(name.slot);
        let found = if name.video {
            self.video.with(free, |part, _| {
                let (queue, ended) = part.queues.get(at)?.kept(name.serial)?;
                Some(QueueAt {
                    done: queue.completed(),
                    submitted: queue.submitted(),
                    video: true,
                    stood_ms: None,
                    ended,
                })
            })
        } else {
            self.rings.get(at).and_then(|place| {
                place.with(free, |slot, _| {
                    let (ring, ended) = slot.kept(name.serial)?;
                    Some(QueueAt {
                        done: ring.completed(),
                        submitted: ring.submitted(),
                        video: false,
                        stood_ms: ring.stood_ms(),
                        ended,
                    })
                })
            })
        };
        found.ok_or(gone(name))
    }

    pub fn queue_states(
        &self,
        free: &mut Token<Free>,
        open: &Open<R>,
        mut show: impl FnMut(QueueState),
    ) {
        for (_, name) in open.names() {
            if let Ok(at) = self.queue_at(free, name) {
                show(QueueState {
                    pasid: open.pasid,
                    video: at.video,
                    submitted: at.submitted,
                    done: at.done,
                    stood_ms: at.stood_ms,
                });
            }
        }
    }

    pub fn on_pipe<P: Platform, T>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        op: Op,
        f: impl FnOnce(&Pipe) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let began = p.now_ns();
        let out = self.pipe.with(free, |pipe, _| {
            f(pipe
                .as_ref()
                .ok_or(ErrorKind::Unsupported.at("a lit pipe", 0u8, 0u8))?)
        });
        (p.ledger()).called(op, None, 0, p.now_ns().saturating_sub(began));
        out
    }

    /// Flush the host data path, so the card reads what the cpu wrote to
    /// vram outside a submission.
    pub fn flush_hdp<P: Platform>(&self, p: &P, free: &mut Token<Free>) -> Result<(), Error> {
        if self.lost() {
            return Err(unhealthy());
        }
        self.flush_hdp_now(p, free)
    }

    /// Flush the host data path on behalf of `open`, which must belong to
    /// the current live card.
    pub fn flush_open_hdp<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        open: &Open<R>,
    ) -> Result<(), Error> {
        let _live = self.live_open(open)?;
        self.flush_hdp_now(p, free)
    }

    fn flush_hdp_now<P: Platform>(&self, p: &P, free: &mut Token<Free>) -> Result<(), Error> {
        self.hdp.with(free, |hdp, _| {
            hdp.ok_or(ErrorKind::InvalidArgument.at("card is up", 0u8, 0u8))?
                .flush(p);
            Ok(())
        })
    }

    /// Light the display as `shown` says, or darken it. The pipe is
    /// withdrawn first and shown again as the card then has it. The
    /// settling's own result, and what the display now scans.
    pub async fn settle<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
        shown: Option<(&Mode, Scanout)>,
    ) -> Result<(Result<(), Error>, Option<Scan>), Error> {
        self.pipe.with(free, |pipe, _| *pipe = None);
        self.see_live(p, free, Op::Settle, async |cx| {
            let (settled, now) = cx.whole.settle_display(p, cx.held, shown).await;
            self.pipe.with(cx.held, |pipe, _| *pipe = now.pipe);
            Ok((settled.map(|_| ()), now.scan))
        })
        .await
    }

    /// Hand the video ring its next job, as its interrupt asks: whether a
    /// job runs. A block found hung is powered down.
    pub async fn pump<P: Platform>(&self, p: &P, free: &mut Token<Free>) -> Result<bool, Error> {
        if self.lost() {
            return Err(unhealthy());
        }
        let pumped = vcn5::pump(p, free, &Parts { card: self }).await;
        match pumped {
            Ok(runs) => Ok(runs),
            Err(hung) => {
                self.see_live(p, free, Op::Pump, async |cx| {
                    cx.whole.video_hung(p, cx.held, &cx.door, hung).await
                })
                .await
            }
        }
    }
}

impl<R: RawLock> Drop for Card<R> {
    fn drop(&mut self) {
        let body = self.body.get_mut();
        if body.state.has_whole() {
            body.state = State::Down;
            // SAFETY: the whole was there, as the state said.
            unsafe { body.whole.assume_init_drop() };
        }
    }
}

#[cfg(any(test, feature = "mock"))]
impl Card<super::sync::Solo> {
    pub(super) fn graphics<T>(
        &self,
        free: &mut Token<Free>,
        open: &Open,
        id: u32,
        read: impl FnOnce(&Ring) -> T,
    ) -> Option<T> {
        let name = open.name(id).ok()?;
        if name.video {
            return None;
        }
        self.rings[usize::from(name.slot)].with(free, |slot, _| {
            slot.kept(name.serial).map(|(ring, _)| read(ring))
        })
    }

    #[cfg(test)]
    pub(super) fn on_video_ring<T>(
        &self,
        free: &mut Token<Free>,
        read: impl FnOnce(&VideoRing) -> T,
    ) -> T {
        self.video.with(free, |part, _| read(&part.ring))
    }

    pub fn boxed() -> std::boxed::Box<Self> {
        let mut at = std::boxed::Box::<Self>::new_uninit();
        // SAFETY: the box is the card's place for good.
        unsafe {
            Self::make(at.as_mut_ptr());
            at.assume_init()
        }
    }

    pub async fn open_boxed<P: Platform>(
        &self,
        p: &P,
        free: &mut Token<Free>,
    ) -> Result<std::boxed::Box<Open>, Error> {
        let mut at = std::boxed::Box::<Open>::new_uninit();
        // SAFETY: the box is writable, and holds an open once this is `Ok`.
        unsafe {
            self.open(p, free, at.as_mut_ptr()).await?;
            Ok(at.assume_init())
        }
    }
}
