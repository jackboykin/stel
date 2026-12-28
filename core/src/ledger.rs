//! Counts are independent: a read during an update is not a snapshot.
//! Hardware waits are in microseconds; a call's times are in nanoseconds;
//! energy is in 2^-16 kJ, as the smu counts it.

use core::fmt;
use core::sync::atomic::Ordering::Relaxed;
use core::sync::atomic::{AtomicU8, AtomicU64};

macro_rules! named {
    ($kind:ident { $($v:ident: $name:literal),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $kind {
            $($v),*
        }

        impl $kind {
            pub const NAMES: [&'static str; [$($name),*].len()] = [$($name),*];
            pub const ALL: [Self; Self::NAMES.len()] = [$(Self::$v),*];
        }
    };
}

named! {
    Wait {
        PspFence: "psp fence",
        MesFence: "mes fence",
        TlbInvalidate: "tlb invalidate",
        HubSemaphore: "hub semaphore",
        RlcSafeMode: "rlc safe mode",
        RlcAutoload: "rlc autoload",
        VideoRing: "video ring",
        VideoPower: "video power",
        Aux: "aux",
        Display: "display",
        Micro: "display microcontroller",
        SmuMessage: "smu message",
        ClockFloor: "display clock floor",
        SmuBoot: "smu boot",
        PspBoot: "psp boot",
        Recovery: "mode1 recovery",
        Ifwi: "ifwi",
    }
}

named! {
    Op {
        BringUp: "bring up",
        Reset: "reset",
        ShutDown: "shut down",
        Edid: "edid",
        Plugged: "plugged",
        Takes: "takes a mode",
        Settle: "settle display",
        Flip: "flip",
        Cursor: "cursor",
        Open: "open",
        Close: "close",
        Watch: "watch",
        Pump: "pump video",
        Alloc: "alloc",
        Free: "free",
        Map: "map",
        Unmap: "unmap",
        QueueCreate: "queue create",
        QueueDestroy: "queue destroy",
        Submit: "submit",
        Look: "look up",
        Sense: "sense",
        Show: "show",
    }
}

named! {
    Event {
        Reset: "card reset",
        Fault: "gfx vm fault heard",
        Overflow: "interrupt ring overflow",
        VideoUp: "video powered up",
        VideoDown: "video powered down",
        VideoReset: "video powered down by a reset",
    }
}

#[derive(Default)]
struct Span {
    n: AtomicU64,
    sum: AtomicU64,
    most: AtomicU64,
}

impl Span {
    fn cells(&self) -> [&AtomicU64; 3] {
        [&self.n, &self.sum, &self.most]
    }

    fn note(&self, v: u64) {
        self.n.fetch_add(1, Relaxed);
        self.sum.fetch_add(v, Relaxed);
        self.most.fetch_max(v, Relaxed);
    }

    fn read(&self) -> Read {
        let n = self.n.load(Relaxed);
        Read {
            n,
            mean: self.sum.load(Relaxed).checked_div(n).unwrap_or(0),
            most: self.most.load(Relaxed),
        }
    }
}

struct Read {
    n: u64,
    mean: u64,
    most: u64,
}

#[derive(Default)]
struct Locked {
    waited: Span,
    held: Span,
    behind: [AtomicU64; Op::NAMES.len()],
}

/// Which call keeps the whole card, as one that asks for it finds: its
/// wait is put to that call, though another may keep it before it does.
#[derive(Default)]
pub struct Holder(AtomicU8);

const _: () = assert!(Op::NAMES.len() < u8::MAX as usize);

impl Holder {
    pub fn set(&self, op: Option<Op>) {
        self.0.store(op.map_or(0, |op| op as u8 + 1), Relaxed);
    }

    pub fn get(&self) -> Option<Op> {
        let i = usize::from(self.0.load(Relaxed)).checked_sub(1)?;
        Op::ALL.get(i).copied()
    }
}

#[derive(Default)]
pub struct Ledger {
    waits: [Span; Wait::NAMES.len()],
    missed: [AtomicU64; Wait::NAMES.len()],
    ops: [Locked; Op::NAMES.len()],
    events: [AtomicU64; Event::NAMES.len()],
    energy: AtomicU64,
}

pub const WORDS: usize =
    1 + 4 * Wait::NAMES.len() + (6 + Op::NAMES.len()) * Op::NAMES.len() + Event::NAMES.len() + 1;

const LISTS: u64 = lists(&[&Wait::NAMES, &Op::NAMES, &Event::NAMES]);

/// FNV-1a over each name and the ends of names and lists.
const fn lists(lists: &[&[&str]]) -> u64 {
    const fn fold(mut h: u64, bytes: &[u8]) -> u64 {
        let mut i = 0;
        while i < bytes.len() {
            h = (h ^ bytes[i] as u64).wrapping_mul(0x100_0000_01b3);
            i += 1;
        }
        h
    }
    let mut h = 0xcbf2_9ce4_8422_2325;
    let mut l = 0;
    while l < lists.len() {
        let mut n = 0;
        while n < lists[l].len() {
            h = fold(fold(h, lists[l][n].as_bytes()), &[0]);
            n += 1;
        }
        h = fold(h, &[0xff]);
        l += 1;
    }
    h
}

impl Ledger {
    fn cells(&self) -> impl Iterator<Item = &AtomicU64> {
        let waits = self
            .waits
            .iter()
            .zip(&self.missed)
            .flat_map(|(span, missed)| span.cells().into_iter().chain([missed]));
        let ops = self.ops.iter().flat_map(|op| {
            op.waited
                .cells()
                .into_iter()
                .chain(op.held.cells())
                .chain(&op.behind)
        });
        waits.chain(ops).chain(&self.events).chain([&self.energy])
    }

    pub fn words(&self) -> impl Iterator<Item = u64> {
        let cells = self.cells().map(|c| c.load(Relaxed));
        core::iter::once(LISTS).chain(cells)
    }

    pub fn fill(&self, words: &[u64; WORDS]) -> bool {
        let Some((&lists, rest)) = words.split_first() else {
            return false;
        };
        if lists != LISTS {
            return false;
        }
        for (cell, &w) in self.cells().zip(rest) {
            cell.store(w, Relaxed);
        }
        true
    }

    pub fn waited(&self, wait: Wait, us: u32, came: bool) {
        self.waits[wait as usize].note(us.into());
        self.missed[wait as usize].fetch_add(u64::from(!came), Relaxed);
    }

    /// A call of `op`: how long it stood for the card, behind which call
    /// that kept it whole, and how long it then took. A call that stands
    /// for nothing stood for none.
    pub fn called(&self, op: Op, holder: Option<Op>, waited_ns: u64, held_ns: u64) {
        let l = &self.ops[op as usize];
        l.waited.note(waited_ns);
        l.held.note(held_ns);
        if let Some(h) = holder {
            l.behind[h as usize].fetch_add(waited_ns, Relaxed);
        }
    }

    pub fn befell(&self, event: Event) -> u64 {
        self.events[event as usize].fetch_add(1, Relaxed)
    }

    pub fn reset(&self) {
        _ = self.befell(Event::Reset);
        let on = self.video_on() > 0;
        self.events[Event::VideoReset as usize].fetch_add(on.into(), Relaxed);
    }

    pub fn video_on(&self) -> u64 {
        let off = self
            .count(Event::VideoDown)
            .saturating_add(self.count(Event::VideoReset));
        self.count(Event::VideoUp).saturating_sub(off)
    }

    pub fn count(&self, event: Event) -> u64 {
        self.events[event as usize].load(Relaxed)
    }

    pub fn spent(&self, energy: u32) {
        self.energy.fetch_add(energy.into(), Relaxed);
    }

    /// A unit is 2^-16 kJ, 15625/1024 mJ, as no header says: at 173 W by the
    /// smu's own mean the counter gains 11,400 a second (navi 48, 0x685000).
    pub fn energy_uj(&self) -> u64 {
        let units = self.energy.load(Relaxed);
        let uj = |units: u64| units.saturating_mul(15_625_000);
        uj(units / 1024).saturating_add(uj(units % 1024) / 1024)
    }

    pub fn waits(&self) -> (u64, u64) {
        let sum = |a: u64, b: u64| a.saturating_add(b);
        let waits = self.waits.iter().map(|s| s.n.load(Relaxed)).fold(0, sum);
        let missed = self.missed.iter().map(|m| m.load(Relaxed)).fold(0, sum);
        (waits, missed)
    }
}

impl fmt::Display for Ledger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for ((name, s), missed) in Wait::NAMES.iter().zip(&self.waits).zip(&self.missed) {
            let Read { n, mean, most } = s.read();
            if n > 0 {
                let missed = missed.load(Relaxed);
                writeln!(
                    f,
                    "{name}: {n} waits, {missed} missed, {mean} us mean, {most} us most"
                )?;
            }
        }
        for (name, l) in Op::NAMES.iter().zip(&self.ops) {
            let (waited, held) = (l.waited.read(), l.held.read());
            if waited.n > 0 {
                let us = |ns: u64| ns / 1000;
                writeln!(
                    f,
                    "{name}: {} calls, stood {} us mean {} us most, took {} us mean {} us most",
                    waited.n,
                    us(waited.mean),
                    us(waited.most),
                    us(held.mean),
                    us(held.most),
                )?;
                for (holder, ns) in Op::NAMES.iter().zip(&l.behind) {
                    let ns = ns.load(Relaxed);
                    if ns >= 1000 {
                        writeln!(f, "  behind {holder}: {} us", us(ns))?;
                    }
                }
            }
        }
        for (name, n) in Event::NAMES.iter().zip(&self.events) {
            let n = n.load(Relaxed);
            if n > 0 {
                writeln!(f, "{name}: {n}")?;
            }
        }
        let joules = self.energy_uj() / 1_000_000;
        if joules > 0 {
            writeln!(f, "energy: {joules} J")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_carries_each_count_to_its_place() {
        let l = Ledger::default();
        assert_eq!(1 + l.cells().count(), WORDS);
        for (n, cell) in (1..).zip(l.cells()) {
            cell.store(n, Relaxed);
        }
        let mut words = [0; WORDS];
        for (to, w) in words.iter_mut().zip(l.words()) {
            *to = w;
        }
        assert_eq!(l.words().count(), WORDS);
        let back = Ledger::default();
        assert!(back.fill(&words), "the same lists");
        assert!(back.words().eq(words));
        let mut other = words;
        other[0] ^= 1;
        assert!(!Ledger::default().fill(&other), "other lists are refused");
    }

    #[test]
    fn a_wait_goes_down_to_its_holder() {
        let (l, h) = (Ledger::default(), Holder::default());
        assert_eq!(h.get(), None);
        l.called(Op::Submit, h.get(), 0, 5);
        h.set(Some(Op::QueueCreate));
        l.called(Op::Submit, h.get(), 7, 1);
        h.set(None);
        let behind = &l.ops[Op::Submit as usize].behind;
        assert_eq!(behind[Op::QueueCreate as usize].load(Relaxed), 7);
        assert_eq!(behind.iter().map(|b| b.load(Relaxed)).sum::<u64>(), 7);
        for op in Op::ALL {
            h.set(Some(op));
            assert_eq!(h.get(), Some(op));
        }
    }

    #[test]
    fn the_lists_word_tells_each_change() {
        let base = lists(&[&["a", "b"], &["c"]]);
        for other in [
            lists(&[&["b", "a"], &["c"]]),
            lists(&[&["a", "bc"], &[]]),
            lists(&[&["a"], &["b", "c"]]),
            lists(&[&["ab"], &["c"]]),
        ] {
            assert_ne!(base, other);
        }
    }
}
