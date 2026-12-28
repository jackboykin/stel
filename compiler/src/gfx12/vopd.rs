//! Wave32 VOPD dual-issue pairing over straight-line VALU runs.
//!
//! Pairs independent VOPD-eligible VALU instructions inside each straight-line
//! segment (never crossing a label target, branch, wait, SALU, memory, or
//! non-VOPD instruction) using a local dependency DAG with `u128` bitmasks.

use alloc::vec;
use alloc::vec::Vec;

use super::decode::{self, Dst, Dual, Inst, Op, Src, Unit};
use super::isa_defs::Enc;

const WINDOW: usize = 128;

#[derive(Clone, Copy)]
struct Node {
    pc: usize,
    words: usize,
    forms: [Option<Dual>; 2],
    opy_only: bool,
    write_v: u8,
    read_v: [Option<u8>; 3],
}

fn swapped(op: Op) -> Option<Op> {
    match op {
        Op::VSubF32 => Some(Op::VSubrevF32),
        Op::VSubrevF32 => Some(Op::VSubF32),
        Op::VMovB32 | Op::VLshlrevB32 => None,
        other => Some(other),
    }
}

fn second_only(op: Op) -> bool {
    op.dual().is_none_or(|o| o.code() >= 16)
}

fn pair(x: Dual, y: Dual) -> Option<Inst> {
    let one_bank = |a: Src, b: Src| match (a, b) {
        (Src::Vgpr(a), Src::Vgpr(b)) => a != b && a & 3 == b & 3,
        _ => false,
    };
    let two_literals = x.src[0].lit().zip(y.src[0].lit());
    if second_only(x.op)
        || x.dst & 1 == y.dst & 1
        || one_bank(x.src[0], y.src[0])
        || one_bank(x.src[1], y.src[1])
        || y.src[..2].contains(&Src::Vgpr(x.dst))
        || two_literals.is_some_and(|(a, b)| a != b)
    {
        return None;
    }
    Some(Inst {
        enc: Enc::VOPDXY,
        dst: Dst::Vgpr(x.dst),
        src: x.src,
        dual: Some(y),
        ..Inst::new(x.op)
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
    let op = inst.op;
    op.dual()?;
    if inst.src.contains(&Src::Scc) {
        return None;
    }
    let is_mov = op == Op::VMovB32;
    let [s0, s1, _] = inst.src;
    let form = |op, a, b: Src| {
        (is_mov || b.vgpr_index().is_some()).then_some(Dual {
            op,
            dst: vdst,
            src: [a, b, Src::ZERO],
        })
    };
    let plain = form(op, s0, s1);
    let turned = swapped(op).and_then(|op| form(op, s1, s0));
    let forms = if plain.is_some() {
        [plain, turned]
    } else {
        [turned, None]
    };
    forms[0]?;
    let accumulates = op == Op::VFmacF32;
    Some(Node {
        pc,
        words: usize::from(inst.words),
        forms,
        opy_only: second_only(op),
        write_v: vdst,
        read_v: [
            s0.vgpr_index(),
            s1.vgpr_index(),
            accumulates.then_some(vdst),
        ],
    })
}

fn try_pair(a: &Node, b: &Node) -> Option<Inst> {
    let forms = |n: &Node| n.forms.into_iter().flatten();
    forms(a)
        .flat_map(|fa| forms(b).map(move |fb| (fa, fb)))
        .find_map(|(fa, fb)| pair(fa, fb).or_else(|| pair(fb, fa)))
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

fn indices(mut mask: u128) -> impl Iterator<Item = usize> {
    core::iter::from_fn(move || {
        if mask == 0 {
            return None;
        }
        let i = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        Some(i)
    })
}

struct Pair {
    a: usize,
    b: usize,
    inst: Inst,
    stall: u16,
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

    fn pick_pair(&self, ready: u128, remaining: u128) -> Option<Pair> {
        let mut best = None;
        let mut rank = (u16::MAX, true);
        for opy_only in [true, false] {
            for a in indices(ready) {
                if self.run[a].opy_only != opy_only {
                    continue;
                }
                let bit_a = 1u128 << a;
                let without_a = remaining & !bit_a;
                let sa = self.stall(a);
                for b in indices(without_a) {
                    if self.deps[b] & without_a != 0 || self.raw_waw[b] & bit_a != 0 {
                        continue;
                    }
                    let stall = sa.max(self.stall(b));
                    let score = (stall, opy_only == self.run[b].opy_only);
                    if score >= rank {
                        continue;
                    }
                    let Some(inst) = try_pair(&self.run[a], &self.run[b]) else {
                        continue;
                    };
                    best = Some(Pair { a, b, inst, stall });
                    rank = score;
                    if rank == (0, false) {
                        return best;
                    }
                }
            }
        }
        best
    }
}

fn schedule_window(
    run: &[Node],
    src_code: &[u32],
    out: &mut Vec<u32>,
) -> Result<(), decode::DecodeError> {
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
        let mut single = (u16::MAX, 0);
        for i in indices(remaining) {
            if win.deps[i] & remaining == 0 {
                ready |= 1u128 << i;
                single = single.min((win.stall(i), i));
            }
        }
        let pair = win.pick_pair(ready, remaining);
        // Only take a stalling pair if no zero-stall single op can fill the
        // pipeline latency first.
        if let Some(p) = pair
            && (p.stall == 0 || single.0 > 0)
        {
            let (words, len) = p.inst.encode().map_err(|e| decode::DecodeError(e.into()))?;
            out.extend_from_slice(&words[..len]);
            win.step += p.stall + 1;
            win.avail[usize::from(run[p.a].write_v)] = win.step + 4;
            win.avail[usize::from(run[p.b].write_v)] = win.step + 4;
            remaining &= !((1u128 << p.a) | (1u128 << p.b));
        } else {
            let (ss, a) = single;
            out.extend_from_slice(&src_code[run[a].pc..run[a].pc + run[a].words]);
            win.step += ss + 1;
            win.avail[usize::from(run[a].write_v)] = win.step + 4;
            remaining &= !(1u128 << a);
        }
    }
    Ok(())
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
        let done = if run.is_empty() {
            Ok(())
        } else {
            schedule_window(run, code, out)
        };
        run.clear();
        done
    };

    for item in decode::insts(code) {
        let (pc, inst) = item?;
        if boundaries[pc] {
            flush(&mut run, &mut out)?;
        }
        if let Some(node) = candidate(pc, &inst) {
            if run.is_empty() {
                pc_map[pc] = out.len();
            }
            run.push(node);
            if run.len() == WINDOW {
                flush(&mut run, &mut out)?;
            }
        } else {
            flush(&mut run, &mut out)?;
            let w = usize::from(inst.words);
            for k in 0..w {
                pc_map[pc + k] = out.len() + k;
            }
            out.extend_from_slice(&code[pc..pc + w]);
        }
    }
    flush(&mut run, &mut out)?;
    pc_map[code.len()] = out.len();
    Ok((out, pc_map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WaveSize;
    use crate::gfx12::encode::Asm;

    #[test]
    fn pairs_fmac_with_add_and_respects_raw_while_allowing_war() {
        let mut a = Asm::new();
        // v2 = fma(v4, v8, v2); v3 = v5 + v9 -> independent, should pair!
        a.vop2(Op::VFmacF32, 2, Src::Vgpr(4), 8);
        a.vop2(Op::VAddNcU32, 3, Src::Vgpr(5), 9);
        // v10 = fma(v6, v3, v10) -> RAW on v3, must come after!
        // v11 = v7 + v10 -> RAW on v10, must come after!
        a.vop2(Op::VFmacF32, 10, Src::Vgpr(6), 3);
        a.vop2(Op::VAddNcU32, 11, Src::Vgpr(7), 10);
        // v12 = fma(v14, v11, v12); v11 = v15 + v13 -> WAR on v11, safe to pair!
        a.vop2(Op::VFmacF32, 12, Src::Vgpr(14), 11);
        a.vop2(Op::VAddNcU32, 11, Src::Vgpr(15), 13);
        a.sopp(Op::SEndpgm, 0);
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

    #[test]
    fn vopd_forbids_opx_overwriting_opy_source() {
        let x = Dual {
            op: Op::VFmacF32,
            dst: 11,
            src: [Src::Vgpr(15), Src::Vgpr(13), Src::ZERO],
        };
        let y = Dual {
            op: Op::VAddNcU32,
            dst: 12,
            src: [Src::Vgpr(14), Src::Vgpr(11), Src::ZERO],
        };
        assert!(pair(x, y).is_none(), "OPX overwriting OPY vsrc1");
        let y_src0 = Dual {
            op: Op::VAddNcU32,
            dst: 12,
            src: [Src::Vgpr(11), Src::Vgpr(14), Src::ZERO],
        };
        assert!(pair(x, y_src0).is_none(), "OPX overwriting OPY src0");

        let mut a = Asm::new();
        a.vop2(Op::VAddNcU32, 12, Src::Vgpr(14), 11);
        a.vop2(Op::VFmacF32, 11, Src::Vgpr(15), 13);
        a.sopp(Op::SEndpgm, 0);
        a.pair_vopd(WaveSize::W32).unwrap();
        let insts: Vec<_> = decode::insts(a.dwords()).map(|r| r.unwrap().1).collect();
        let duals = insts.iter().filter(|i| i.dual.is_some()).count();
        assert_eq!(duals, 0, "flipped WAR pair into OPX: {insts:?}");
    }
}
