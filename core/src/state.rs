use core::fmt;

use super::discovery_defs::GC_HWID;
use super::error::Error;
use super::gc::v12_0::grbm_select;
use super::nbif::v6_3_1::rreg32_smn;
use super::platform::{Platform, rreg32};
use super::props::IpTable;
use super::reg::Reg;

#[derive(Clone, Copy)]
pub(crate) enum At {
    Reg(u16, Reg),
    Pipes { me: u8, reg: Reg },
    Smn(u32),
}

pub(crate) struct Shown {
    name: &'static str,
    at: At,
    reads: u8,
}

impl Shown {
    pub(crate) const fn new(name: &'static str, at: At, reads: u8) -> Self {
        Self { name, at, reads }
    }
}

macro_rules! shown {
    (me $me:literal, $($reg:ident)::+, $pipes:literal) => {
        Shown::new(shown!(@last $($reg)+), At::Pipes { me: $me, reg: $($reg)::+ }, $pipes)
    };
    ($hwid:expr, $($reg:ident)::+) => {
        shown!($hwid, $($reg)::+, 1)
    };
    ($hwid:expr, $($reg:ident)::+, $reads:literal) => {
        Shown::new(shown!(@last $($reg)+), At::Reg($hwid, $($reg)::+), $reads)
    };
    (@last $name:ident) => {
        stringify!($name)
    };
    (@last $_:ident $($rest:ident)+) => {
        shown!(@last $($rest)+)
    };
}
pub(crate) use shown;

pub(crate) struct Block {
    name: &'static str,
    shown: &'static [Shown],
    words: usize,
}

impl Block {
    pub(crate) const fn new(name: &'static str, shown: &'static [Shown]) -> Self {
        let mut words = 0;
        let mut i = 0;
        while i < shown.len() {
            words += shown[i].reads as usize;
            i += 1;
        }
        Self { name, shown, words }
    }
}

/// In the order bring-up powers them, so the blocks safe to read at any
/// stage are a prefix.
pub(crate) const BLOCKS: [&Block; 7] = [
    &super::psp::v14_0::SHOWN,
    &super::smu::v14_0_2::SHOWN,
    &super::gmc::v12_0::MMHUB_SHOWN,
    &super::gmc::v12_0::GFXHUB_SHOWN,
    &super::gc::v12_0::SHOWN,
    &super::mes::v12_0::SHOWN,
    &super::vcn::v5_0_0::SHOWN,
];

pub(crate) const ALWAYS_ON: usize = 3;
pub(crate) const GC_POWERED: usize = 6;
pub(crate) const VCN_POWERED: usize = BLOCKS.len();

const WORDS: usize = {
    let mut n = 0;
    let mut i = 0;
    while i < BLOCKS.len() {
        n += BLOCKS[i].words;
        i += 1;
    }
    n
};

const UNREAD: u32 = u32::MAX;

#[derive(Clone, Copy)]
pub struct State {
    pub cause: Option<Error>,
    blocks: &'static [&'static Block],
    words: [u32; WORDS],
}

impl State {
    pub(crate) fn read<P: Platform>(
        p: &P,
        ips: &IpTable,
        cause: Option<Error>,
        blocks: usize,
    ) -> Self {
        let all: &'static [&'static Block; BLOCKS.len()] = &BLOCKS;
        let blocks = all.get(..blocks).unwrap_or(all);
        let mut words = [UNREAD; WORDS];
        let mut rest = words.as_mut_slice();
        for shown in blocks.iter().flat_map(|b| b.shown) {
            let taken = core::mem::take(&mut rest).split_at_mut_checked(shown.reads.into());
            let Some((these, after)) = taken else { break };
            rest = after;
            for (n, word) in (0..shown.reads).zip(these) {
                *word = match shown.at {
                    At::Reg(hwid, reg) => {
                        ips.reg_offset(hwid, reg).map_or(UNREAD, |r| rreg32(p, r))
                    }
                    At::Pipes { me, reg } => {
                        let word = grbm_select(p, ips, me.into(), n.into(), 0, 0)
                            .and_then(|()| ips.reg_offset(GC_HWID, reg))
                            .map_or(UNREAD, |r| rreg32(p, r));
                        _ = grbm_select(p, ips, 0, 0, 0, 0);
                        word
                    }
                    At::Smn(addr) => rreg32_smn(p, ips, addr).unwrap_or(UNREAD),
                };
            }
        }
        Self {
            cause,
            blocks,
            words,
        }
    }

    pub fn lines(&self) -> impl Iterator<Item = impl fmt::Display + '_> {
        let mut rest = self.words.as_slice();
        self.blocks.iter().map(move |&block| {
            let (words, after) = rest.split_at_checked(block.words).unwrap_or((rest, &[]));
            rest = after;
            Line { block, words }
        })
    }
}

struct Line<'a> {
    block: &'static Block,
    words: &'a [u32],
}

impl fmt::Display for Line<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.block.name)?;
        let mut rest = self.words;
        for shown in self.block.shown {
            let (words, after) = rest
                .split_at_checked(shown.reads.into())
                .unwrap_or((rest, &[]));
            rest = after;
            write!(f, " {}=", shown.name)?;
            match words {
                [word] => write!(f, "{word:#010x}")?,
                [first, rest @ ..] => {
                    write!(f, "[{first:08x}")?;
                    rest.iter().try_for_each(|w| write!(f, " {w:08x}"))?;
                    f.write_str("]")?;
                }
                [] => {}
            }
        }
        Ok(())
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.cause {
            Some(e) => write!(f, "ended by {e}")?,
            None => f.write_str("running")?,
        }
        self.lines().try_for_each(|line| write!(f, "\n{line}"))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct QueueState {
    pub pasid: u16,
    pub video: bool,
    pub submitted: u64,
    pub done: u64,
    pub stood_ms: Option<u32>,
}

impl fmt::Display for QueueState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let engine = if self.video { "video" } else { "graphics" };
        write!(
            f,
            "pasid {} {engine} queue: {} of {} done",
            self.pasid, self.done, self.submitted
        )?;
        match self.stood_ms {
            Some(ms) => write!(f, ", standing {} ms", u64::from(ms)),
            None => Ok(()),
        }
    }
}
