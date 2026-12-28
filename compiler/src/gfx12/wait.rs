use alloc::vec::Vec;

use super::decode::{self, Op, Unit};
use super::effects::VGPR_BASE;
use super::encode::sopp;
use super::isa_defs as d;
use super::settle::At;

#[derive(Clone, Copy)]
enum Counter {
    Load,
    Ds,
    Sample,
    Store,
    Km,
    Exp,
}

use Counter::{Ds, Exp, Km, Load, Sample, Store};

struct Wait {
    op: u32,
    most: u8,
}

const WAITS: [Wait; 6] = [
    Wait {
        op: d::OP_S_WAIT_LOADCNT,
        most: 62,
    },
    Wait {
        op: d::OP_S_WAIT_DSCNT,
        most: 62,
    },
    Wait {
        op: d::OP_S_WAIT_SAMPLECNT,
        most: 62,
    },
    Wait {
        op: d::OP_S_WAIT_STORECNT,
        most: 62,
    },
    Wait {
        op: d::OP_S_WAIT_KMCNT,
        most: 30,
    },
    Wait {
        op: d::OP_S_WAIT_EXPCNT,
        most: 6,
    },
];

const REGS: usize = VGPR_BASE as usize + 256;
const NONE: u8 = u8::MAX;
const NO_WAIT: u8 = NONE >> 1;

/// For each counter and register, the operations issued since the one that
/// uses it, shifted left by one. The low bit is set if it only reads.
#[derive(Clone)]
pub(super) struct State([[u8; REGS]; 6]);

impl Default for State {
    fn default() -> Self {
        Self([[NONE; REGS]; 6])
    }
}

impl State {
    pub(super) fn join(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for (a, &b) in self.0.iter_mut().flatten().zip(other.0.iter().flatten()) {
            // The nearer of the two, and read-only only if both are.
            let both = (*a | 1).min(b | 1) & (*a & b | !1);
            changed |= both != *a;
            *a = both;
        }
        changed
    }

    fn issue(&mut self, counter: Counter, writes: &[u16], reads: impl Iterator<Item = u16>) {
        let regs = &mut self.0[counter as usize];
        let most = WAITS[counter as usize].most;
        // Scalar loads return in any order, so only a wait for all of them is
        // enough.
        if !matches!(counter, Km) {
            for x in regs.iter_mut().filter(|x| **x != NONE) {
                *x = ((*x >> 1) + 1).min(most) << 1 | *x & 1;
            }
        }
        writes.iter().for_each(|&r| regs[usize::from(r)] = 0);
        reads.for_each(|r| regs[usize::from(r)] &= 1);
    }

    fn settle(&mut self, counter: usize, left: u8) {
        for x in &mut self.0[counter] {
            if *x >> 1 >= left {
                *x = NONE;
            }
        }
    }

    pub(super) fn step(&mut self, at: &At<'_>, out: &mut Vec<u32>) {
        let inst = at.inst;
        self.settle(Exp as usize, inst.wait_exp);
        let ends = inst.op == Op::SEndpgm;
        let drain = at.drain || ends || inst.op == Op::SSetpcB64;
        let need: [u8; 6] = core::array::from_fn(|counter| {
            let regs = &self.0[counter];
            let held = |r: &u16| regs[usize::from(*r)];
            if drain {
                let flying = regs.iter().any(|&x| x != NONE);
                let left = ends && counter == Exp as usize;
                return if flying && !left { 0 } else { NO_WAIT };
            }
            let reads = at.reads.iter().map(held).filter(|x| x & 1 == 0);
            let least = reads.chain(at.writes.iter().map(held)).min();
            least.map_or(NO_WAIT, |x| x >> 1)
        });
        let [load, ds, ..] = need;
        let both = load != NO_WAIT && ds != NO_WAIT;
        if both {
            let left = u16::from(load) << 8 | u16::from(ds);
            out.push(sopp(d::OP_S_WAIT_LOADCNT_DSCNT, left));
        }
        for (counter, left) in need.into_iter().enumerate() {
            if left != NO_WAIT {
                if !both || counter > Ds as usize {
                    out.push(sopp(WAITS[counter].op, left.into()));
                }
                self.settle(counter, left);
            }
        }
        self.issued_by(at);
    }

    fn issued_by(&mut self, at: &At<'_>) {
        let vgprs = at.reads.iter().copied().filter(|&r| r >= VGPR_BASE);
        match at.inst.unit {
            Unit::Smem => self.issue(Km, at.writes, [].into_iter()),
            Unit::Buffer | Unit::Global | Unit::Scratch | Unit::Image => {
                if at.writes.is_empty() {
                    self.issue(Store, &[], vgprs);
                } else if decode::is_image_sample(at.inst.op) {
                    self.issue(Sample, at.writes, [].into_iter());
                } else {
                    self.issue(Load, at.writes, [].into_iter());
                }
            }
            Unit::Lds => self.issue(Ds, at.writes, vgprs),
            // These read exec late, so exec must wait on them too (ACO's
            // `insert_waitcnt`).
            Unit::LdsDir | Unit::Export => {
                let late = |r: &u16| *r != u16::from(decode::M0);
                self.issue(Exp, at.writes, at.reads.iter().copied().filter(late));
            }
            Unit::Salu | Unit::Sopp | Unit::Valu => {}
        }
    }
}
