//! Wave32 VOPD dual-issue pairing over straight-line VALU runs.
//!
//! Pairs independent VOPD-eligible VALU instructions inside each straight-line
//! segment (never crossing a label target, branch, wait, SALU, memory, or
//! non-VOPD instruction) using a local dependency DAG with `u128` bitmasks.

use alloc::vec;
use alloc::vec::Vec;

use super::decode::{self, Dst, Inst, Op, Src as DSrc, Unit};
use super::encode::{Src as ESrc, VopdOp, vopd_words};
use super::isa_defs as d;

const WINDOW: usize = 128;

#[derive(Clone, Copy)]
struct Node {
    pc: usize,
    words: usize,
    forms: [Option<VopdOp>; 2],
    opy_only: bool,
    write_v: u8,
    read_v: [Option<u8>; 3],
}

fn enc_src(s: DSrc) -> Option<ESrc> {
    Some(match s {
        DSrc::Sgpr(r @ 0..=105) => ESrc::Sgpr(r),
        DSrc::Sgpr(106) => ESrc::VccLo,
        DSrc::Sgpr(107) => ESrc::VccHi,
        DSrc::Sgpr(r @ 108..=123) => ESrc::Ttmp(r - 108),
        DSrc::Sgpr(124) => ESrc::Null,
        DSrc::Sgpr(125) => ESrc::M0,
        DSrc::Sgpr(126) => ESrc::ExecLo,
        DSrc::Sgpr(127) => ESrc::ExecHi,
        DSrc::Sgpr(_) | DSrc::Scc => return None,
        DSrc::Vgpr(v) => ESrc::Vgpr(v),
        DSrc::Inline(c) => ESrc::Inline(c),
        DSrc::Lit(k) => ESrc::Lit(k),
    })
}

fn dual_opcode(op: Op) -> Option<(u32, Option<u32>)> {
    Some(match op {
        Op::VFmacF32 => (d::OP_V_DUAL_FMAC_F32, Some(d::OP_V_DUAL_FMAC_F32)),
        Op::VMulF32 => (d::OP_V_DUAL_MUL_F32, Some(d::OP_V_DUAL_MUL_F32)),
        Op::VAddF32 => (d::OP_V_DUAL_ADD_F32, Some(d::OP_V_DUAL_ADD_F32)),
        Op::VSubF32 => (d::OP_V_DUAL_SUB_F32, Some(d::OP_V_DUAL_SUBREV_F32)),
        Op::VSubrevF32 => (d::OP_V_DUAL_SUBREV_F32, Some(d::OP_V_DUAL_SUB_F32)),
        Op::VMovB32 => (d::OP_V_DUAL_MOV_B32, None),
        Op::VMaxNumF32 => (d::OP_V_DUAL_MAX_NUM_F32, Some(d::OP_V_DUAL_MAX_NUM_F32)),
        Op::VMinNumF32 => (d::OP_V_DUAL_MIN_NUM_F32, Some(d::OP_V_DUAL_MIN_NUM_F32)),
        Op::VAddNcU32 => (d::OP_V_DUAL_ADD_NC_U32, Some(d::OP_V_DUAL_ADD_NC_U32)),
        Op::VLshlrevB32 => (d::OP_V_DUAL_LSHLREV_B32, None),
        Op::VAndB32 => (d::OP_V_DUAL_AND_B32, Some(d::OP_V_DUAL_AND_B32)),
        _ => return None,
    })
}

fn candidate(pc: usize, inst: &Inst) -> Option<Node> {
    if inst.unit != Unit::Valu
        || inst.dual.is_some()
        || inst.neg != 0
        || inst.abs != 0
        || inst.clamp
        || inst.omod != 0
        || inst.opsel != 0
        || inst.dpp
        || inst.sdst != Dst::None
    {
        return None;
    }
    let Dst::Vgpr(vdst) = inst.dst else {
        return None;
    };
    let (op, swapped_op) = dual_opcode(inst.op)?;
    let s0 = enc_src(inst.src[0])?;
    let is_mov = inst.op == Op::VMovB32;
    let form0 = if is_mov {
        Some(VopdOp {
            op,
            vdst,
            src0: s0,
            vsrc1: 0,
        })
    } else if let DSrc::Vgpr(v1) = inst.src[1] {
        Some(VopdOp {
            op,
            vdst,
            src0: s0,
            vsrc1: v1,
        })
    } else {
        None
    };
    let form1 = if let (Some(sop), DSrc::Vgpr(v0)) = (swapped_op, inst.src[0]) {
        enc_src(inst.src[1]).map(|s1| VopdOp {
            op: sop,
            vdst,
            src0: s1,
            vsrc1: v0,
        })
    } else {
        None
    };
    let forms = match (form0, form1) {
        (Some(f0), f1) => [Some(f0), f1],
        (None, Some(f1)) => [Some(f1), None],
        (None, None) => return None,
    };
    let r0 = match inst.src[0] {
        DSrc::Vgpr(r) => Some(r),
        _ => None,
    };
    let r1 = if is_mov {
        None
    } else if let DSrc::Vgpr(r) = inst.src[1] {
        Some(r)
    } else {
        None
    };
    let r2 = (inst.op == Op::VFmacF32).then_some(vdst);
    Some(Node {
        pc,
        words: usize::from(inst.words),
        forms,
        opy_only: op >= 16,
        write_v: vdst,
        read_v: [r0, r1, r2],
    })
}

fn try_encode_pair(a: &Node, b: &Node) -> Option<([u32; 3], usize)> {
    for fa in a.forms.into_iter().flatten() {
        for fb in b.forms.into_iter().flatten() {
            if let Some(enc) = vopd_words(fa, fb) {
                return Some(enc);
            }
            if let Some(enc) = vopd_words(fb, fa) {
                return Some(enc);
            }
        }
    }
    None
}

fn build_deps(run: &[Node]) -> ([u128; WINDOW], [u128; WINDOW]) {
    let mut raw_waw = [0u128; WINDOW];
    let mut deps = [0u128; WINDOW];
    for (j, nj) in run.iter().enumerate() {
        for (i, ni) in run[..j].iter().enumerate() {
            let bit = 1u128 << i;
            let raw = nj.read_v.contains(&Some(ni.write_v));
            let waw = ni.write_v == nj.write_v;
            let war = ni.read_v.contains(&Some(nj.write_v));
            if raw || waw {
                raw_waw[j] |= bit;
                deps[j] |= bit;
            } else if war {
                deps[j] |= bit;
            }
        }
    }
    (raw_waw, deps)
}

#[derive(Clone, Copy)]
struct Pair {
    a: usize,
    b: usize,
    words: [u32; 3],
    len: usize,
}

#[derive(Clone, Copy)]
struct Choice {
    stall: u16,
    mix: u8,
    pair: Pair,
}

struct Window<'a> {
    run: &'a [Node],
    raw_waw: [u128; WINDOW],
    deps: [u128; WINDOW],
    avail: [u16; 256],
    step: u16,
}

impl Window<'_> {
    fn stall(&self, idx: usize) -> u16 {
        let mut s = 0;
        for r in self.run[idx].read_v.into_iter().flatten() {
            s = s.max(self.avail[usize::from(r)].saturating_sub(self.step));
        }
        s
    }

    fn find_partner(&self, a: usize, remaining: u128) -> Option<Choice> {
        let without_a = remaining & !(1u128 << a);
        let bit_a = 1u128 << a;
        let sa = self.stall(a);
        let mut best: Option<Choice> = None;
        let mut cand = without_a;
        while cand != 0 {
            let b = cand.trailing_zeros() as usize;
            cand &= cand - 1;
            if (self.deps[b] & without_a) != 0 || (self.raw_waw[b] & bit_a) != 0 {
                continue;
            }
            let Some((words, len)) = try_encode_pair(&self.run[a], &self.run[b]) else {
                continue;
            };
            let stall = sa.max(self.stall(b));
            let mix = u8::from(self.run[a].opy_only != self.run[b].opy_only);
            let better = best.is_none_or(|c| stall < c.stall || (stall == c.stall && mix > c.mix));
            if better {
                best = Some(Choice {
                    stall,
                    mix,
                    pair: Pair { a, b, words, len },
                });
                if stall == 0 && mix == 1 {
                    break;
                }
            }
        }
        best
    }

    fn pick_pair(&self, ready: u128, remaining: u128) -> Option<Choice> {
        // Prefer zero-stall pairs first, then mixing OPY-only with OPX-capable
        // instructions so scarce OPX partners are not spent before OPY-only ones.
        let mut best: Option<Choice> = None;
        for pass in 0..2 {
            let mut r = ready;
            while r != 0 {
                let a = r.trailing_zeros() as usize;
                r &= r - 1;
                if pass == 0 && !self.run[a].opy_only {
                    continue;
                }
                let Some(c) = self.find_partner(a, remaining) else {
                    continue;
                };
                let better =
                    best.is_none_or(|b| c.stall < b.stall || (c.stall == b.stall && c.mix > b.mix));
                if better {
                    best = Some(c);
                    if c.stall == 0 && c.mix == 1 {
                        return Some(c);
                    }
                }
            }
        }
        best
    }

    fn best_single(&self, ready: u128) -> (u16, usize) {
        let mut r = ready;
        let first = r.trailing_zeros() as usize;
        let mut best = (self.stall(first), first);
        r &= r - 1;
        while r != 0 {
            let i = r.trailing_zeros() as usize;
            r &= r - 1;
            let s = self.stall(i);
            if s < best.0 {
                best = (s, i);
            }
        }
        best
    }
}

fn schedule_window(run: &[Node], src_code: &[u32], out: &mut Vec<u32>) {
    let n = run.len();
    let (raw_waw, deps) = build_deps(run);
    let mut win = Window {
        run,
        raw_waw,
        deps,
        avail: [0u16; 256],
        step: 0,
    };
    let mut remaining: u128 = if n == 128 {
        u128::MAX
    } else {
        (1u128 << n) - 1
    };
    while remaining != 0 {
        let mut ready = 0u128;
        let mut rem = remaining;
        while rem != 0 {
            let i = rem.trailing_zeros() as usize;
            rem &= rem - 1;
            if (win.deps[i] & remaining) == 0 {
                ready |= 1u128 << i;
            }
        }
        let pair = win.pick_pair(ready, remaining);
        let single = win.best_single(ready);
        // Only take a stalling pair if no zero-stall single op can fill the
        // pipeline latency first.
        if let Some(c) = pair
            && (c.stall == 0 || single.0 > 0)
        {
            out.extend_from_slice(&c.pair.words[..c.pair.len]);
            win.step += c.stall + 1;
            win.avail[usize::from(run[c.pair.a].write_v)] = win.step + 4;
            win.avail[usize::from(run[c.pair.b].write_v)] = win.step + 4;
            remaining &= !((1u128 << c.pair.a) | (1u128 << c.pair.b));
        } else {
            let (ss, a) = single;
            out.extend_from_slice(&src_code[run[a].pc..run[a].pc + run[a].words]);
            win.step += ss + 1;
            win.avail[usize::from(run[a].write_v)] = win.step + 4;
            remaining &= !(1u128 << a);
        }
    }
}

/// Rewrites `code` by pairing independent wave32 VALU instructions into VOPD,
/// never moving instructions across any position marked in `boundaries`.
/// Returns `(new_code, pc_map)` where `pc_map[old_pc]` is the new dword offset
/// for every boundary, non-VOPD instruction word, and `code.len()`.
pub(super) fn pair_code(
    code: &[u32],
    boundaries: &[bool],
) -> Result<(Vec<u32>, Vec<usize>), decode::DecodeError> {
    let mut out = Vec::with_capacity(code.len());
    let mut pc_map = vec![0usize; code.len() + 1];
    let mut run: Vec<Node> = Vec::new();
    let flush = |run: &mut Vec<Node>, out: &mut Vec<u32>| {
        if !run.is_empty() {
            for chunk in run.chunks(WINDOW) {
                schedule_window(chunk, code, out);
            }
            run.clear();
        }
    };

    for item in decode::insts(code) {
        let (pc, inst) = item?;
        if boundaries[pc] {
            flush(&mut run, &mut out);
        }
        if let Some(node) = candidate(pc, &inst) {
            if run.is_empty() {
                pc_map[pc] = out.len();
            }
            run.push(node);
            if run.len() == WINDOW {
                flush(&mut run, &mut out);
            }
        } else {
            flush(&mut run, &mut out);
            let w = usize::from(inst.words);
            for k in 0..w {
                pc_map[pc + k] = out.len() + k;
            }
            out.extend_from_slice(&code[pc..pc + w]);
        }
    }
    flush(&mut run, &mut out);
    pc_map[code.len()] = out.len();
    Ok((out, pc_map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WaveSize;
    use crate::gfx12::encode::{Asm, Src};

    #[test]
    fn pairs_fmac_with_add_and_respects_raw_while_allowing_war() {
        let mut a = Asm::new();
        // v2 = fma(v4, v8, v2); v3 = v5 + v9 -> independent, should pair!
        a.vop2(d::OP_V_FMAC_F32, 2, Src::Vgpr(4), 8);
        a.vop2(d::OP_V_ADD_NC_U32, 3, Src::Vgpr(5), 9);
        // v10 = fma(v6, v3, v10) -> RAW on v3, must come after!
        // v11 = v7 + v10 -> RAW on v10, must come after!
        a.vop2(d::OP_V_FMAC_F32, 10, Src::Vgpr(6), 3);
        a.vop2(d::OP_V_ADD_NC_U32, 11, Src::Vgpr(7), 10);
        // v12 = fma(v14, v11, v12); v11 = v15 + v13 -> WAR on v11, safe to pair!
        a.vop2(d::OP_V_FMAC_F32, 12, Src::Vgpr(14), 11);
        a.vop2(d::OP_V_ADD_NC_U32, 11, Src::Vgpr(15), 13);
        a.sopp(d::OP_S_ENDPGM, 0);
        a.pair_vopd(WaveSize::W32).unwrap();
        let insts: Vec<_> = decode::insts(a.dwords()).map(|r| r.unwrap().1).collect();
        let duals = insts.iter().filter(|i| i.dual.is_some()).count();
        assert_eq!(
            duals, 2,
            "expected 2 VOPD pairs (first + WAR), got {insts:?}"
        );
        // Raw chain v3 -> v10 -> v11 must stay ordered.
        assert_eq!(insts[1].dst, Dst::Vgpr(10));
        assert!(insts[1].dual.is_none());
        assert_eq!(insts[2].dst, Dst::Vgpr(11));
        assert!(insts[2].dual.is_none());
    }
}
