//! Every place a run could go more than one way, asked of one function. A
//! run is the model, a seed, and at most one choice made otherwise: the
//! program's choices are drawn from the seed, and everything else takes its
//! first way, which is a sound card on a sound host with a driver whose
//! every write lands. What a test explores is which one choice goes another
//! way.

use std::vec::Vec;

use super::{CALLS_BOUND, ENDLESS};

/// What a choice decides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    /// What the program does next, at a site and about a step of it.
    Program(&'static str, u64),
    /// Whether a call the host can fail does, and what it was asked: the
    /// first way is that it works.
    Host(&'static str, u64),
    /// How the scheduler firmware takes a command, by its opcode: well;
    /// or refused, not carried out or carried out; or never answered, not
    /// carried out or carried out.
    Scheduler(u32),
    /// How a firmware answers what its mailbox is handed, by whose it is
    /// and the command: well, with a refusal, or never.
    Firmware(&'static str, u32),
    /// Whether the video block reads the work its ring was handed: it
    /// does, or it never does.
    Video,
    /// Whether a queue's work reads as done once the scheduler has killed
    /// it: it does not, or the cp runs on past the killed waves and writes
    /// the fence.
    Killed,
    /// How a mode1 reset goes: well; with the secure os still there; or
    /// with the card not come back.
    Reset,
    /// Whether the card is still there when a call reads it. One that has
    /// gone reads all ones from then on and takes no write.
    There(&'static str),
    /// Whether a write of the driver's reaches the card: the call, where
    /// and what. The other way is a driver that never made it.
    Write(&'static str, u64, u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Choice {
    pub what: What,
    pub ways: u64,
}

/// Which choice goes another way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    /// The one made after this many others.
    Number(u64),
    /// The next one that decides this.
    Next(What),
}

/// One draw of a seed, named by what it decides and what it is about, so a
/// change that adds a draw elsewhere moves no other (splitmix64 over a hash
/// of the site).
pub fn draw(seed: u64, site: &str, about: u64) -> u64 {
    let mut x = seed ^ about.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for b in site.bytes() {
        x = (x ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[derive(Default)]
pub(super) struct Choices {
    pub(super) seed: u64,
    pub(super) made: Vec<Choice>,
    pub(super) other: Option<(Which, u64)>,
    /// The choice that went the other way, once it has.
    pub(super) went: Option<Choice>,
    /// What happens meanwhile is not the run's: a client's own writes
    /// through the card's memory are no call of the driver's.
    pub(super) aside: bool,
}

impl Choices {
    /// Which of `ways` the run takes here.
    pub(super) fn choose(&mut self, what: What, ways: u64) -> u64 {
        if self.aside {
            return 0;
        }
        assert!(self.made.len() < CALLS_BOUND, "{ENDLESS}");
        let n = self.made.len() as u64;
        let choice = Choice { what, ways };
        self.made.push(choice);
        match self.other {
            Some((which, way)) if which == Which::Number(n) || which == Which::Next(what) => {
                assert!(
                    way < ways,
                    "{what:?} has {ways} ways, and way {way} was asked"
                );
                (self.other, self.went) = (None, Some(choice));
                way
            }
            _ => match what {
                What::Program(site, about) => draw(self.seed, site, about) % ways,
                What::Host(..)
                | What::Scheduler(_)
                | What::Firmware(..)
                | What::Reset
                | What::Video
                | What::Killed
                | What::There(_)
                | What::Write(..) => 0,
            },
        }
    }
}
