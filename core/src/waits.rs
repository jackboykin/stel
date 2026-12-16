use core::fmt;
use core::sync::atomic::Ordering::Relaxed;
use core::sync::atomic::{AtomicU32, AtomicU64};

macro_rules! waits {
    ($($wait:ident: $name:literal),* $(,)?) => {
        #[derive(Clone, Copy)]
        pub enum Wait {
            $($wait),*
        }

        const NAMES: [&str; [$($name),*].len()] = [$($name),*];
    };
}

waits! {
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
}

#[derive(Default)]
struct Counts {
    waits: AtomicU32,
    missed: AtomicU32,
    total_us: AtomicU64,
    most_us: AtomicU32,
}

#[derive(Default)]
pub struct Waits {
    counts: [Counts; NAMES.len()],
}

impl Waits {
    pub fn note(&self, wait: Wait, us: u32, came: bool) {
        let Some(c) = self.counts.get(wait as usize) else {
            return;
        };
        c.waits.fetch_add(1, Relaxed);
        c.missed.fetch_add(u32::from(!came), Relaxed);
        c.total_us.fetch_add(us.into(), Relaxed);
        c.most_us.fetch_max(us, Relaxed);
    }

    pub fn counted(&self) -> (u64, u64) {
        self.counts.iter().fold((0, 0), |(waits, missed), c| {
            let add = |n: u64, m: &AtomicU32| n.saturating_add(m.load(Relaxed).into());
            (add(waits, &c.waits), add(missed, &c.missed))
        })
    }
}

impl fmt::Display for Waits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, c) in NAMES.iter().zip(&self.counts) {
            let waits = u64::from(c.waits.load(Relaxed));
            if waits == 0 {
                continue;
            }
            writeln!(
                f,
                "{name}: {waits} waits, {} missed, {} us mean, {} us most",
                u64::from(c.missed.load(Relaxed)),
                c.total_us.load(Relaxed).checked_div(waits).unwrap_or(0),
                u64::from(c.most_us.load(Relaxed)),
            )?;
        }
        Ok(())
    }
}
