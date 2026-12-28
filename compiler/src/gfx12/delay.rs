//! Where `s_delay_alu` goes.
//!
//! A gfx11+ SIMD does not turn to another wave while the one it runs waits
//! on an ALU result: the wave stalls and the ALU idles, unless an
//! `s_delay_alu` before the dependent instruction says what it waits on, in
//! which case the SIMD runs other waves meanwhile. The hint changes no
//! result; only how long the code takes. Alone, a hint costs half a cycle
//! before a VALU instruction; in a crowd it is the whole difference: at
//! 4096 waves a hinted chain of adds moves 4.9 times the work of one
//! without, and multiplies 1.9 times (`stel-clock` on Navi 48, `5ecd5e9a`).
//! This follows the bookkeeping of `aco_insert_delay_alu.cpp`: for each
//! register an ALU instruction wrote, how many VALU or transcendental
//! instructions ago and how many cycles until it is there.

use alloc::vec::Vec;

use super::decode::{self, DecodeError, Dst, Inst, Op, Src, Unit, VCC_HI, VCC_LO};
use super::effects::{VGPR_BASE, collect_reads_writes};
use super::encode::{SALU_CYCLE_1, TRANS32_DEP_1, VALU_DEP_1};
use crate::WaveSize;

/// The instruction field can name a VALU result up to 4 instructions back
/// and a transcendental one up to 3.
const VALU_GONE: u8 = 5;
const TRANS_GONE: u8 = 4;

const VGPR0: u16 = VGPR_BASE;
const SCC: u16 = VGPR0 + 256;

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

#[derive(Clone, Copy)]
struct Alu {
    kind: Kind,
    latency: i8,
    issue: i8,
}

const fn alu(kind: Kind, latency: i8, issue: i8) -> Alu {
    Alu {
        kind,
        latency,
        issue,
    }
}

// Latency and issue, as `stel-clock` reads them on Navi 48 (`5f03844e`):
// VALU, the quarter-rate multiplies (8 and 3.9), TRANS (10 and 3.9), SALU
// and `s_mul_i32` (3 and 2, where ACO has 2 and 1), and the branch, which
// waits 9 on the SCC it reads. The wide and WMMA rows are not measured, and
// wave64 takes wave32's.
const SALU: Alu = alu(Kind::Salu, 2, 1);
const SALU_MUL: Alu = alu(Kind::Salu, 3, 2);
const VALU: Alu = alu(Kind::Valu, 5, 1);
const VALU_QUARTER: Alu = alu(Kind::Valu, 8, 4);
const VALU_WIDE: Alu = alu(Kind::Valu, 22, 16);
const WMMA_HALF: Alu = alu(Kind::Valu, 20, 16);
const WMMA_BYTE: Alu = alu(Kind::Valu, 12, 8);
const TRANS: Alu = alu(Kind::Trans, 10, 4);

const BRANCH: i8 = 9;
const SENDMSG: i8 = 3;

// Every ALU latency fits inside a branch, so one layout-order walk suffices.
const _: () = {
    let all = [
        SALU,
        SALU_MUL,
        VALU,
        VALU_QUARTER,
        VALU_WIDE,
        WMMA_HALF,
        WMMA_BYTE,
        TRANS,
    ];
    let mut k = 0;
    while k < all.len() {
        assert!(all[k].latency - all[k].issue < BRANCH);
        k += 1;
    }
};

fn cost(i: &Inst) -> Result<Alu, i8> {
    match i.unit {
        Unit::Salu => Ok(match i.op {
            Op::SMulI32 => SALU_MUL,
            _ => SALU,
        }),
        Unit::Valu => match i.op {
            Op::VNop => Err(0),
            op if op.is(decode::TRANS) => Ok(TRANS),
            Op::VMulLoU32 | Op::VMulHiU32 | Op::VMulHiI32 => Ok(VALU_QUARTER),
            Op::VWmmaF3216x16x16F16 => Ok(WMMA_HALF),
            Op::VWmmaI3216x16x16Iu8
            | Op::VWmmaF3216x16x16Fp8Fp8
            | Op::VWmmaF3216x16x16Fp8Bf8
            | Op::VWmmaF3216x16x16Bf8Fp8
            | Op::VWmmaF3216x16x16Bf8Bf8 => Ok(WMMA_BYTE),
            op if op.dwords() != (1, [1; 3]) => Ok(VALU_WIDE),
            _ => Ok(VALU),
        },
        Unit::Sopp => Err(match i.op {
            Op::SBranch
            | Op::SCbranchScc0
            | Op::SCbranchScc1
            | Op::SCbranchVccz
            | Op::SCbranchVccnz
            | Op::SCbranchExecz
            | Op::SCbranchExecnz => BRANCH,
            Op::SSendmsg => SENDMSG,
            _ => 0,
        }),
        _ => Err(1),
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

    fn overwritten(&mut self, regs: &[u16]) {
        self.0.retain(|e| !regs.contains(&e.0));
    }

    fn needed_by(&self, i: &Inst, wave: WaveSize) -> Wait {
        let (_, source) = i.op.dwords_in(wave);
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
        if i.op == Op::VSwapB32
            && let Dst::Vgpr(r) = i.dst
            && let Some(w) = self.of(VGPR0 + u16::from(r))
        {
            need.join(w);
        }
        if let Some(y) = i.dual {
            for &s in &y.src {
                if let Some(reg) = src_reg(s)
                    && let Some(w) = self.of(reg)
                {
                    need.join(w);
                }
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

    fn written_by(&mut self, i: &Inst, alu: Alu, wave: WaveSize) {
        let (result, _) = i.op.dwords_in(wave);
        let kind = alu.kind;
        let mut w = Wait {
            forwarded: false,
            ..Wait::NONE
        };
        match kind {
            Kind::Trans => (w.trans_ago, w.trans_cycles) = (0, alu.latency),
            Kind::Valu => (w.valu_ago, w.valu_cycles) = (0, alu.latency),
            Kind::Salu => w.salu_cycles = alu.latency,
        }
        if let Dst::Vgpr(r) = i.dst {
            for k in 0..u16::from(result) {
                self.wrote(VGPR0 + u16::from(r) + k, w);
            }
        }
        if let Some(y) = i.dual {
            self.wrote(VGPR0 + u16::from(y.dst), w);
        }
        if i.op == Op::VSwapB32
            && let Src::Vgpr(r) = i.src[0]
        {
            self.wrote(VGPR0 + u16::from(r), w);
        }
        let mask = Wait {
            forwarded: kind != Kind::Salu
                && !matches!(i.op, Op::VReadfirstlaneB32 | Op::VReadlaneB32),
            ..w
        };
        let lanes = wave.mask_dwords();
        for (d, dwords) in [(i.dst, i.op.dwords().0), (i.sdst, lanes)] {
            let Dst::Sgpr(r) = d else { continue };
            for k in 0..u16::from(dwords) {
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

fn src_reg(s: Src) -> Option<u16> {
    match s {
        Src::Sgpr(r) => Some(u16::from(r)),
        Src::Vgpr(r) => Some(VGPR0 + u16::from(r)),
        Src::Scc => Some(SCC),
        Src::Inline(_) | Src::Lit(_) => None,
    }
}

/// Each place in `code` an `s_delay_alu` belongs before, in order, with its fields.
pub(super) fn plan(code: &[u32], wave: WaveSize) -> Result<Vec<(usize, u16)>, DecodeError> {
    let mut out = Vec::new();
    let mut pending = Pending::default();
    let (mut reads, mut writes) = (Vec::new(), Vec::new());
    for inst in decode::insts(code) {
        let (pc, i) = inst?;
        if i.op == Op::SWaitAlu {
            pending.front_end_wait(i.imm);
        }
        match cost(&i) {
            Ok(alu) => {
                let need = pending.needed_by(&i, wave);
                if !need.none() {
                    out.push((pc, need.imm()));
                    pending.waited_for(need);
                }
                pending.written_by(&i, alu, wave);
                let trans = alu.kind == Kind::Trans;
                pending.pass(alu.kind != Kind::Salu, trans, alu.issue);
            }
            Err(issue) => {
                collect_reads_writes(&i, wave, &mut reads, &mut writes);
                pending.overwritten(&writes);
                pending.pass(false, false, issue);
            }
        }
        if matches!(i.op, Op::SEndpgm | Op::SSetpcB64) {
            pending.0.clear();
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx12::encode::{Asm, sopp};
    use crate::gfx12::inst::{Cpol, Mem, Src as S};

    fn hints(build: impl FnOnce(&mut Asm)) -> Vec<(usize, u16)> {
        let mut a = Asm::new();
        build(&mut a);
        let bare = a.dwords().to_vec();
        a.delay_alu(WaveSize::W32).unwrap();
        let hint = sopp(Op::SDelayAlu, 0);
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
            a.vop2(Op::VAddNcU32, 1, S::Vgpr(0), 0);
            a.vop2(Op::VXorB32, 2, S::Vgpr(1), 1);
            a.vop2(Op::VOrB32, 3, S::Vgpr(1), 0);
            a.vop2(Op::VAndB32, 4, S::Vgpr(0), 0);
            a.vop2(Op::VAndB32, 5, S::Vgpr(3), 0);
        });
        assert_eq!(got, [(1, VALU_DEP_1), (4, VALU_DEP_1 + 1)]);
    }

    #[test]
    fn a_scalar_result_is_waited_on_by_cycles() {
        let got = hints(|a| {
            a.sop2(Op::SAddCoU32, Dst::Sgpr(2), S::Sgpr(2), S::Sgpr(3));
            a.sop2(Op::SLshlB32, Dst::Sgpr(4), S::Sgpr(2), S::Sgpr(3));
        });
        assert_eq!(got, [(1, SALU_CYCLE_1)]);
    }

    #[test]
    fn a_branch_outlasts_what_was_on_its_way() {
        for branch in [Op::SCbranchScc0, Op::SCbranchScc1] {
            let got = hints(|a| {
                let over = a.new_label();
                a.vop1(Op::VSqrtF32, 1, S::Vgpr(0));
                a.sopp_branch(branch, over);
                a.vop2(Op::VXorB32, 2, S::Vgpr(1), 1);
                a.bind(over);
                a.vop2(Op::VOrB32, 3, S::Vgpr(1), 1);
            });
            assert_eq!(got, []);
        }
    }

    #[test]
    fn nothing_is_on_its_way_where_no_instruction_falls() {
        let got = hints(|a| {
            a.vop2(Op::VAddNcU32, 1, S::Vgpr(0), 0);
            a.sopp(Op::SEndpgm, 0);
            a.vop2(Op::VXorB32, 2, S::Vgpr(1), 1);
        });
        assert_eq!(got, []);
    }

    #[test]
    fn a_scalar_multiply_is_there_in_three_cycles_and_issues_for_two() {
        let got = hints(|a| {
            a.sop2(Op::SMulI32, Dst::Sgpr(2), S::Sgpr(2), S::Sgpr(3));
            a.sop2(Op::SLshlB32, Dst::Sgpr(4), S::Sgpr(2), S::Sgpr(3));
        });
        assert_eq!(got, [(1, SALU_CYCLE_1)]);
        let after_two = |op: Op| {
            hints(|a| {
                a.vop2(Op::VAddNcU32, 1, S::Vgpr(0), 0);
                a.sop2(op, Dst::Sgpr(2), S::Sgpr(3), S::Sgpr(3));
                a.sop2(op, Dst::Sgpr(4), S::Sgpr(3), S::Sgpr(3));
                a.vop2(Op::VXorB32, 2, S::Vgpr(1), 1);
            })
        };
        assert_eq!(after_two(Op::SAddCoU32), [(3, VALU_DEP_1)]);
        assert_eq!(after_two(Op::SMulI32), []);
    }

    #[test]
    fn a_load_over_a_register_ends_the_wait_on_what_it_held() {
        let load = |a: &mut Asm, vdata: u8| {
            a.mem(
                Op::BufferLoadB32,
                Dst::None,
                Mem {
                    base: 4,
                    vaddr: 0,
                    data: vdata,
                    offen: false,
                    ..Mem::default()
                },
                Cpol::DEFAULT,
            );
        };
        let read_after_load_to = |vdata: u8| {
            hints(|a| {
                a.vop2(Op::VAddNcU32, 1, S::Vgpr(0), 0);
                load(a, vdata);
                a.sopp(Op::SWaitLoadcnt, 0);
                a.vop2(Op::VXorB32, 2, S::Vgpr(1), 1);
            })
        };
        assert_eq!(read_after_load_to(3), [(5, VALU_DEP_1)]);
        assert_eq!(read_after_load_to(1), []);
        let got = hints(|a| {
            a.vop2(Op::VAddNcU32, 26, S::Vgpr(0), 0);
            a.mem(
                Op::SLoadB32,
                Dst::Sgpr(26),
                Mem {
                    base: 0,
                    ..Mem::default()
                },
                Cpol::DEFAULT,
            );
            a.vop2(Op::VXorB32, 2, S::Vgpr(26), 26);
        });
        assert_eq!(got, [(3, VALU_DEP_1)]);
    }
}
