//! Where `s_delay_alu` goes.
//!
//! A gfx11+ SIMD does not turn to another wave while the one it runs waits
//! on an ALU result: the wave stalls and the ALU idles, unless an
//! `s_delay_alu` before the dependent instruction says what it waits on, in
//! which case the SIMD runs other waves meanwhile. The hint changes no
//! result; only how long the code takes.
//! This follows the bookkeeping of `aco_insert_delay_alu.cpp`: for each
//! register an ALU instruction wrote, how many VALU or transcendental
//! instructions ago and how many cycles until it is there.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::decode::{self, DecodeError, Dst, Inst, Op, Src, Unit, VCC_HI, VCC_LO};

/// The instruction field can name a VALU result up to 4 instructions back
/// and a transcendental one up to 3.
const VALU_GONE: u8 = 5;
const TRANS_GONE: u8 = 4;

const VALU_DEP_1: u16 = 1;
const TRANS32_DEP_1: u16 = 5;
const SALU_CYCLE_1: u16 = 9;

const BRANCH: i8 = 3;

const SCC: u16 = 128;
const VGPR0: u16 = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Wait {
    valu_ago: u8,
    valu_cycles: i8,
    trans_ago: u8,
    trans_cycles: i8,
    salu_cycles: i8,
    /// A lane mask a VALU compare wrote, which `v_cndmask` takes without waiting.
    forwarded: bool,
}

impl Wait {
    const NONE: Wait = Wait {
        valu_ago: VALU_GONE,
        valu_cycles: 0,
        trans_ago: TRANS_GONE,
        trans_cycles: 0,
        salu_cycles: 0,
        forwarded: true,
    };

    fn join(&mut self, o: Wait) {
        self.valu_ago = self.valu_ago.min(o.valu_ago);
        self.trans_ago = self.trans_ago.min(o.trans_ago);
        self.valu_cycles = self.valu_cycles.max(o.valu_cycles);
        self.trans_cycles = self.trans_cycles.max(o.trans_cycles);
        self.salu_cycles = self.salu_cycles.max(o.salu_cycles);
        self.forwarded &= o.forwarded;
    }

    fn settle(&mut self) -> bool {
        if self.valu_ago >= VALU_GONE || self.valu_cycles <= 0 {
            (self.valu_ago, self.valu_cycles) = (VALU_GONE, 0);
        }
        if self.trans_ago >= TRANS_GONE || self.trans_cycles <= 0 {
            (self.trans_ago, self.trans_cycles) = (TRANS_GONE, 0);
        }
        self.salu_cycles = self.salu_cycles.max(0);
        self.none()
    }

    fn none(&self) -> bool {
        self.valu_ago == VALU_GONE && self.trans_ago == TRANS_GONE && self.salu_cycles == 0
    }

    fn cycles(&self) -> i8 {
        self.valu_cycles
            .max(self.trans_cycles)
            .max(self.salu_cycles)
    }

    /// The instruction's two fields, both about the instruction after it.
    /// With three things to wait on the SALU one is left out.
    fn imm(&self) -> u16 {
        let mut imm = 0;
        if self.trans_ago != TRANS_GONE {
            imm = TRANS32_DEP_1 + u16::from(self.trans_ago) - 1;
        }
        let second = |imm: u16, v: u16| imm | v << if imm == 0 { 0 } else { 7 };
        if self.valu_ago != VALU_GONE {
            imm = second(imm, VALU_DEP_1 + u16::from(self.valu_ago) - 1);
        }
        if self.salu_cycles > 0 && imm <= 0xf {
            imm = second(imm, SALU_CYCLE_1 + (self.salu_cycles.min(3) as u16) - 1);
        }
        imm
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Valu,
    Trans,
    Salu,
}

/// What an instruction is to the ALUs: its kind and cycles to its result if
/// it is one of theirs, and the cycles it holds the issue stage
/// (`aco_statistics.cpp:get_perf_info`, gfx10 and later).
fn cost(i: &Inst) -> (Option<(Kind, i8)>, i8) {
    match i.unit {
        Unit::Salu => (Some((Kind::Salu, 2)), 1),
        Unit::Valu => match i.op {
            Op::VNop => (None, 0),
            Op::VExpF32
            | Op::VLogF32
            | Op::VRcpF32
            | Op::VRsqF32
            | Op::VSqrtF32
            | Op::VSinF32
            | Op::VCosF32 => (Some((Kind::Trans, 10)), 4),
            Op::VMulLoU32 | Op::VMulHiU32 | Op::VMulHiI32 => (Some((Kind::Valu, 8)), 4),
            Op::VWmmaF32F16 => (Some((Kind::Valu, 20)), 16),
            Op::VWmmaI32Iu8 => (Some((Kind::Valu, 12)), 8),
            op if op.valu_dwords() != (1, [1; 3]) => (Some((Kind::Valu, 22)), 16),
            _ => (Some((Kind::Valu, 5)), 1),
        },
        Unit::Sopp => match i.op {
            Op::SBranch
            | Op::SCbranchScc0
            | Op::SCbranchScc1
            | Op::SCbranchVccz
            | Op::SCbranchVccnz
            | Op::SCbranchExecz
            | Op::SCbranchExecnz
            | Op::SSendmsg => (None, BRANCH),
            _ => (None, 0),
        },
        _ => (None, 1),
    }
}

#[derive(Default)]
struct Pending(Vec<(u16, Wait)>);

impl Pending {
    fn of(&self, reg: u16) -> Option<Wait> {
        self.0.iter().find(|e| e.0 == reg).map(|e| e.1)
    }

    fn wrote(&mut self, reg: u16, w: Wait) {
        match self.0.iter_mut().find(|e| e.0 == reg) {
            Some(e) => e.1.join(w),
            None => self.0.push((reg, w)),
        }
    }

    fn each(&mut self, mut f: impl FnMut(u16, &mut Wait)) {
        self.0.retain_mut(|(reg, w)| {
            f(*reg, w);
            !w.settle()
        });
    }

    fn pass(&mut self, valu: bool, trans: bool, cycles: i8) {
        self.each(|_, w| {
            w.valu_ago += u8::from(valu);
            w.trans_ago += u8::from(trans);
            w.valu_cycles -= cycles;
            w.trans_cycles -= cycles;
            w.salu_cycles -= cycles;
        });
    }

    fn join(&mut self, other: &Pending) {
        for &(reg, w) in &other.0 {
            self.wrote(reg, w);
        }
    }

    fn needed_by(&self, i: &Inst) -> Wait {
        let (_, source) = dwords(i);
        let mut need = Wait::NONE;
        for (k, &s) in i.src.iter().enumerate() {
            let Some(first) = src_reg(s) else { continue };
            let mut read = Wait::NONE;
            for w in (first..first + u16::from(source[k])).filter_map(|reg| self.of(reg)) {
                read.join(w);
            }
            if !(i.op == Op::VCndmaskB32 && k == 2 && read.forwarded) {
                need.join(read);
            }
        }
        need
    }

    /// The wave has waited for `need`: what else is on its way kept
    /// coming, and nothing older than what it waited for is still out.
    fn waited_for(&mut self, need: Wait) {
        self.pass(false, false, need.cycles());
        self.each(|_, w| {
            if need.valu_ago <= w.valu_ago {
                w.valu_ago = VALU_GONE;
            }
            if need.trans_ago <= w.trans_ago {
                w.trans_ago = TRANS_GONE;
            }
        });
    }

    fn written_by(&mut self, i: &Inst, kind: Kind, latency: i8) {
        let (result, _) = dwords(i);
        let mut w = Wait {
            forwarded: false,
            ..Wait::NONE
        };
        match kind {
            Kind::Trans => (w.trans_ago, w.trans_cycles) = (0, latency),
            Kind::Valu => (w.valu_ago, w.valu_cycles) = (0, latency),
            Kind::Salu => w.salu_cycles = latency,
        }
        if let Dst::Vgpr(r) = i.dst {
            for k in 0..u16::from(result) {
                self.wrote(VGPR0 + u16::from(r) + k, w);
            }
        }
        let mask = Wait {
            forwarded: kind != Kind::Salu
                && !matches!(i.op, Op::VReadfirstlaneB32 | Op::VReadlaneB32),
            ..w
        };
        for d in [i.dst, i.sdst] {
            let Dst::Sgpr(r) = d else { continue };
            for k in 0..u16::from(i.op.sdst_width()) {
                self.wrote(u16::from(r) + k, mask);
            }
        }
        if kind == Kind::Salu {
            self.wrote(SCC, w);
        }
    }

    /// An `s_wait_alu` holds the wave at the front end until the results
    /// its fields name are there, and the rest go on meanwhile.
    fn front_end_wait(&mut self, imm: u16) {
        let sa_sdst = imm & 1 == 0;
        let va_vcc = imm & 2 == 0;
        let va_sdst = imm >> 9 & 7 == 0;
        let va_vdst = imm >> 12 == 0;
        let mut waited = 0;
        self.each(|reg, w| {
            let sgpr = reg < u16::from(VCC_LO);
            let vcc = (u16::from(VCC_LO)..=u16::from(VCC_HI)).contains(&reg);
            if va_vdst || (sgpr && va_sdst) || (vcc && va_vcc) {
                waited = waited.max(w.valu_cycles).max(w.trans_cycles);
                (w.valu_cycles, w.trans_cycles) = (0, 0);
            }
            if sa_sdst && (reg <= u16::from(VCC_HI) || reg == SCC) {
                waited = waited.max(w.salu_cycles);
                w.salu_cycles = 0;
            }
        });
        if waited != 0 {
            self.pass(false, false, waited);
        }
    }
}

fn dwords(i: &Inst) -> (u8, [u8; 3]) {
    match i.unit {
        Unit::Valu => i.op.valu_dwords(),
        _ => (i.op.sdst_width(), [i.op.sdst_width(); 3]),
    }
}

fn src_reg(s: Src) -> Option<u16> {
    match s {
        Src::Sgpr(r) => Some(u16::from(r)),
        Src::Vgpr(r) => Some(VGPR0 + u16::from(r)),
        Src::Scc => Some(SCC),
        Src::Inline(_) | Src::Lit(_) => None,
    }
}

/// Each place in `code` an `s_delay_alu` belongs before, in order, with
/// its fields. `jumps` names each branch and where it goes: what is on its
/// way at a branch is on its way where the branch lands.
pub(super) fn plan(
    code: &[u32],
    jumps: &BTreeMap<usize, usize>,
) -> Result<Vec<(usize, u16)>, DecodeError> {
    let (_, loops) = scan(code, jumps, &BTreeMap::new())?;
    Ok(scan(code, jumps, &loops)?.0)
}

type Landings = BTreeMap<usize, Pending>;

/// One walk in layout order, joining at each instruction what falls into
/// it with what jumps to it. What a backward jump carries is known only
/// after a walk, so `loops` is what the walk before this one returned.
fn scan(
    code: &[u32],
    jumps: &BTreeMap<usize, usize>,
    loops: &Landings,
) -> Result<(Vec<(usize, u16)>, Landings), DecodeError> {
    let mut out = Vec::new();
    let (mut ahead, mut behind) = (Landings::new(), Landings::new());
    let mut pending = Pending::default();
    for inst in decode::insts(code) {
        let (pc, i) = inst?;
        for from in ahead.remove(&pc).iter().chain(loops.get(&pc)) {
            pending.join(from);
        }
        if i.op == Op::SWaitAlu {
            pending.front_end_wait(i.imm);
        }
        let (alu, issue) = cost(&i);
        if let Some((kind, latency)) = alu {
            let need = pending.needed_by(&i);
            if !need.none() {
                out.push((pc, need.imm()));
                pending.waited_for(need);
            }
            pending.written_by(&i, kind, latency);
        }
        let valu = matches!(alu, Some((Kind::Valu | Kind::Trans, _)));
        let trans = matches!(alu, Some((Kind::Trans, _)));
        pending.pass(valu, trans, issue);
        if let Some(&target) = jumps.get(&pc) {
            let lands = if target > pc { &mut ahead } else { &mut behind };
            lands.entry(target).or_default().join(&pending);
        }
        if matches!(i.op, Op::SBranch | Op::SEndpgm) {
            pending.0.clear();
        }
    }
    Ok((out, behind))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx12::encode::{Asm, Sdst, Src as S};
    use crate::gfx12::isa_defs as d;

    fn hints(build: impl FnOnce(&mut Asm)) -> Vec<(usize, u16)> {
        let mut a = Asm::new();
        build(&mut a);
        let bare = a.dwords().to_vec();
        a.delay_alu().unwrap();
        let hint = (0b101111111u32 << 23) | (d::OP_S_DELAY_ALU << 16);
        let mut out = Vec::new();
        for &w in a.dwords() {
            if w & 0xffff_0000 == hint {
                out.push((0, w as u16));
            } else if let Some(last) = out.last_mut().filter(|l| l.0 == 0) {
                last.0 = bare.iter().position(|&b| b == w).unwrap() + 1;
            }
        }
        out.iter().map(|&(at, imm)| (at - 1, imm)).collect()
    }

    #[test]
    fn an_instruction_waits_on_the_results_it_reads_and_no_others() {
        let got = hints(|a| {
            a.vop2(d::OP_V_ADD_NC_U32, 1, S::Vgpr(0), 0);
            a.vop2(d::OP_V_XOR_B32, 2, S::Vgpr(1), 1);
            a.vop2(d::OP_V_OR_B32, 3, S::Vgpr(1), 0);
            a.vop2(d::OP_V_AND_B32, 4, S::Vgpr(0), 0);
            a.vop2(d::OP_V_AND_B32, 5, S::Vgpr(3), 0);
        });
        assert_eq!(got, [(1, VALU_DEP_1), (4, VALU_DEP_1 + 1)]);
    }

    #[test]
    fn a_scalar_result_is_waited_on_by_cycles() {
        let got = hints(|a| {
            a.sop2(d::OP_S_ADD_CO_U32, Sdst::Sgpr(2), S::Sgpr(2), S::Sgpr(3));
            a.sop2(d::OP_S_LSHL_B32, Sdst::Sgpr(4), S::Sgpr(2), S::Sgpr(3));
        });
        assert_eq!(got, [(1, SALU_CYCLE_1)]);
    }

    #[test]
    fn what_a_jump_leaves_behind_is_waited_on_where_it_lands() {
        let got = hints(|a| {
            let (over, end) = (a.new_label(), a.new_label());
            a.vop2(d::OP_V_ADD_NC_U32, 1, S::Vgpr(0), 0);
            a.sopp_branch(d::OP_S_CBRANCH_SCC1, over);
            a.sopp_branch(d::OP_S_BRANCH, end);
            a.bind(over);
            a.vop2(d::OP_V_XOR_B32, 2, S::Vgpr(1), 1);
            a.bind(end);
        });
        assert_eq!(got, [(3, VALU_DEP_1)]);
    }
}
