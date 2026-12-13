use alloc::vec;
use alloc::vec::Vec;

use crate::gfx12::encode::MAX_VGPRS;
use crate::ir::{Bank, Block, BlockId, Function, Inst, Op, Part, Term, Val, ValInfo};
use crate::record::CompileError;
use crate::regalloc::Flow;

/// Spills VGPR values to per-lane scratch memory until peak live VGPR pressure
/// drops to `target` (or, if already `<= target`, spills the best single
/// candidate to relieve coloring fragmentation). Returns `Ok(true)` if at
/// least one value was spilled.
pub(crate) fn spill_vgprs(
    func: &mut Function,
    target: u32,
    unspillable: &mut Vec<bool>,
) -> Result<bool, CompileError> {
    if unspillable.len() < func.values.len() {
        unspillable.resize(func.values.len(), false);
    }
    let victims = pick_victims(func, target, unspillable);
    if victims.is_empty() {
        return Ok(false);
    }
    for v in victims {
        spill_one(func, v, unspillable)?;
    }
    Ok(true)
}

pub(crate) fn vgpr_limit(func: &Function) -> u32 {
    u32::from((MAX_VGPRS - u16::from(func.rows)).saturating_sub(2))
}

struct Stats {
    uses: Vec<u32>,
    is_const: Vec<Option<u32>>,
    eligible: Vec<bool>,
}

fn collect_stats(func: &Function, flow: &Flow<'_>, unspillable: &[bool]) -> Stats {
    let n = func.values.len();
    let mut uses = vec![0u32; n];
    let mut is_undef = vec![false; n];
    let mut is_const = vec![None; n];
    for blk in &func.blocks {
        for phi in &blk.phis {
            for &(_, v) in &phi.incoming {
                uses[v.0 as usize] = uses[v.0 as usize].saturating_add(1);
            }
        }
        for inst in &blk.insts {
            inst.op
                .visit_uses(|u| uses[u.0 as usize] = uses[u.0 as usize].saturating_add(1));
            let Some(d) = inst.dst else { continue };
            match inst.op {
                Op::Undef => is_undef[d.0 as usize] = true,
                Op::Const(c) => is_const[d.0 as usize] = Some(c),
                _ => {}
            }
        }
        blk.term
            .visit_uses(|u| uses[u.0 as usize] = uses[u.0 as usize].saturating_add(1));
    }
    let eligible = (0..n)
        .map(|v| {
            func.values[v].bank == Bank::Vgpr
                && !is_undef[v]
                && !unspillable[v]
                && flow.fixed[v].is_none()
        })
        .collect();
    Stats {
        uses,
        is_const,
        eligible,
    }
}

fn pick_victims(func: &Function, target: u32, unspillable: &[bool]) -> Vec<Val> {
    let flow = Flow::new(func);
    let stats = collect_stats(func, &flow, unspillable);
    let n = func.values.len();
    let mut all_hits = vec![0u32; n];
    let mut over_hits = vec![0u32; n];
    let mut sites: Vec<(u32, Vec<u32>)> = Vec::new();
    for bi in 0..func.blocks.len() {
        flow.walk(bi, |_, live, at_inst| {
            if !at_inst {
                return;
            }
            let mut total = 0u32;
            for v in live.ones().filter(|&v| flow.vgprs.has(v)) {
                total += u32::from(func.values[v].width);
                if stats.eligible[v] {
                    all_hits[v] = all_hits[v].saturating_add(1);
                }
            }
            if total <= target {
                return;
            }
            let mut members = Vec::new();
            for v in live.ones().filter(|&v| stats.eligible[v]) {
                over_hits[v] = over_hits[v].saturating_add(1);
                members.push(v as u32);
            }
            sites.push((total - target, members));
        });
    }
    let score = |v: usize, hits: u32| -> u64 {
        let w = u64::from(func.values[v].width);
        let bonus = if stats.is_const[v].is_some() { 4 } else { 1 };
        u64::from(hits) * w * 1024 * bonus / u64::from(stats.uses[v] + 1)
    };
    if sites.is_empty() {
        let best = (0..n)
            .filter(|&v| stats.eligible[v] && all_hits[v] > 0)
            .max_by_key(|&v| (score(v, all_hits[v]), all_hits[v]));
        return best.into_iter().map(|v| Val(v as u32)).collect();
    }
    let mut chosen = vec![false; n];
    let mut victims = Vec::new();
    while let Some(best) = (0..n)
        .filter(|&v| stats.eligible[v] && !chosen[v] && over_hits[v] > 0)
        .max_by_key(|&v| (score(v, over_hits[v]), over_hits[v]))
    {
        chosen[best] = true;
        victims.push(Val(best as u32));
        let w = u32::from(func.values[best].width);
        for (excess, members) in &mut sites {
            if *excess == 0 || members.binary_search(&(best as u32)).is_err() {
                continue;
            }
            *excess = excess.saturating_sub(w);
            if *excess == 0 {
                for &m in members.iter() {
                    over_hits[m as usize] = over_hits[m as usize].saturating_sub(1);
                }
            }
        }
        if sites.iter().all(|(e, _)| *e == 0) {
            break;
        }
    }
    victims
}

enum DefSite {
    Inst { blk: usize, idx: usize },
    Phi { blk: usize, idx: usize },
}

fn find_def(func: &Function, v: Val) -> Option<DefSite> {
    for (bi, blk) in func.blocks.iter().enumerate() {
        if let Some(idx) = blk.phis.iter().position(|p| p.dst == v) {
            return Some(DefSite::Phi { blk: bi, idx });
        }
        if let Some(idx) = blk.insts.iter().position(|i| i.dst == Some(v)) {
            return Some(DefSite::Inst { blk: bi, idx });
        }
    }
    None
}

fn is_undef_val(func: &Function, v: Val) -> bool {
    func.blocks
        .iter()
        .flat_map(|b| &b.insts)
        .any(|i| i.dst == Some(v) && matches!(i.op, Op::Undef))
}

fn spill_one(func: &mut Function, v: Val, unspillable: &mut Vec<bool>) -> Result<(), CompileError> {
    let Some(def) = find_def(func, v) else {
        return Ok(());
    };
    let width = func.values[v.0 as usize].width;
    if let DefSite::Inst { blk, idx } = def
        && let Op::Const(c) = func.blocks[blk].insts[idx].op
    {
        rematerialize_const(func, v, c, unspillable);
        return Ok(());
    }
    let slot = func.alloc_scratch(4 * u32::from(width))?;
    match def {
        DefSite::Inst { blk, idx } => {
            rewrite_uses_with_reload(func, v, slot, width, None, unspillable);
            let mut stores = Vec::new();
            emit_scratch_store(func, &mut stores, v, slot, width, unspillable);
            let at = func.blocks[blk]
                .insts
                .iter()
                .position(|i| i.dst == Some(v))
                .unwrap_or(idx);
            func.blocks[blk].insts.splice(at + 1..at + 1, stores);
        }
        DefSite::Phi { blk, idx } => {
            rewrite_uses_with_reload(func, v, slot, width, Some((blk, idx)), unspillable);
            let phi = func.blocks[blk].phis.remove(idx);
            let def_blk = BlockId(blk);
            for (pred, incoming_val) in phi.incoming {
                if incoming_val == v || is_undef_val(func, incoming_val) {
                    continue;
                }
                let target = store_block_for_edge(func, pred, def_blk);
                let mut stores = Vec::new();
                emit_scratch_store(func, &mut stores, incoming_val, slot, width, unspillable);
                func.blocks[target.0].insts.extend(stores);
            }
        }
    }
    Ok(())
}

fn rematerialize_const(func: &mut Function, v: Val, c: u32, unspillable: &mut Vec<bool>) {
    let mut phi_reloads: Vec<(usize, usize, usize, BlockId)> = Vec::new();
    for (bi, blk) in func.blocks.iter().enumerate() {
        for (pi, phi) in blk.phis.iter().enumerate() {
            for (ii, &(pred, iv)) in phi.incoming.iter().enumerate() {
                if iv == v {
                    phi_reloads.push((bi, pi, ii, pred));
                }
            }
        }
    }
    for (bi, pi, ii, pred) in phi_reloads {
        let r = func.new_val(ValInfo::V1);
        unspillable.push(true);
        func.blocks[pred.0].insts.push(Inst {
            dst: Some(r),
            op: Op::Const(c),
        });
        func.blocks[bi].phis[pi].incoming[ii].1 = r;
    }
    for bi in 0..func.blocks.len() {
        let old = core::mem::take(&mut func.blocks[bi].insts);
        let mut out = Vec::with_capacity(old.len());
        for mut inst in old {
            let mut reads = false;
            inst.op.visit_uses(|u| reads |= u == v);
            if reads {
                let r = func.new_val(ValInfo::V1);
                unspillable.push(true);
                out.push(Inst {
                    dst: Some(r),
                    op: Op::Const(c),
                });
                inst.op.map_uses(|u| {
                    if *u == v {
                        *u = r;
                    }
                });
            }
            out.push(inst);
        }
        let mut term_reads = false;
        func.blocks[bi].term.visit_uses(|u| term_reads |= u == v);
        if term_reads {
            let r = func.new_val(ValInfo::V1);
            unspillable.push(true);
            out.push(Inst {
                dst: Some(r),
                op: Op::Const(c),
            });
            func.blocks[bi].term.map_uses(|u| {
                if *u == v {
                    *u = r;
                }
            });
        }
        func.blocks[bi].insts = out;
    }
}

fn rewrite_uses_with_reload(
    func: &mut Function,
    v: Val,
    slot: i32,
    width: u8,
    skip_phi: Option<(usize, usize)>,
    unspillable: &mut Vec<bool>,
) {
    let mut phi_uses: Vec<(usize, usize, usize, BlockId)> = Vec::new();
    for (bi, blk) in func.blocks.iter().enumerate() {
        for (pi, phi) in blk.phis.iter().enumerate() {
            if skip_phi == Some((bi, pi)) {
                continue;
            }
            for (ii, &(pred, iv)) in phi.incoming.iter().enumerate() {
                if iv == v {
                    phi_uses.push((bi, pi, ii, pred));
                }
            }
        }
    }
    for (bi, pi, ii, pred) in phi_uses {
        let mut loads = Vec::new();
        let r = emit_scratch_load(func, &mut loads, slot, width, unspillable);
        func.blocks[pred.0].insts.extend(loads);
        func.blocks[bi].phis[pi].incoming[ii].1 = r;
    }
    for bi in 0..func.blocks.len() {
        let old = core::mem::take(&mut func.blocks[bi].insts);
        let mut out = Vec::with_capacity(old.len());
        for mut inst in old {
            let mut reads = false;
            inst.op.visit_uses(|u| reads |= u == v);
            if reads {
                let r = emit_scratch_load(func, &mut out, slot, width, unspillable);
                inst.op.map_uses(|u| {
                    if *u == v {
                        *u = r;
                    }
                });
            }
            out.push(inst);
        }
        let mut term_reads = false;
        func.blocks[bi].term.visit_uses(|u| term_reads |= u == v);
        if term_reads {
            let r = emit_scratch_load(func, &mut out, slot, width, unspillable);
            func.blocks[bi].term.map_uses(|u| {
                if *u == v {
                    *u = r;
                }
            });
        }
        func.blocks[bi].insts = out;
    }
}

/// Returns the block where a phi-spill store for `(pred -> def_blk)` belongs,
/// splitting critical conditional-branch edges so stores only run on the edge
/// taken.
fn store_block_for_edge(func: &mut Function, pred: BlockId, def_blk: BlockId) -> BlockId {
    let succs = func.blocks[pred.0].term.succs();
    if succs.len() <= 1 || !succs.contains(&def_blk) {
        return pred;
    }
    let edge = BlockId(func.blocks.len());
    func.blocks.push(Block {
        id: edge,
        phis: Vec::new(),
        insts: Vec::new(),
        term: Term::Branch(def_blk),
    });
    match &mut func.blocks[pred.0].term {
        Term::CondBranchScc {
            if_true, if_false, ..
        } => {
            if *if_true == def_blk {
                *if_true = edge;
            }
            if *if_false == def_blk {
                *if_false = edge;
            }
        }
        Term::CondBranchExecZ {
            if_zero,
            if_nonzero,
        } => {
            if *if_zero == def_blk {
                *if_zero = edge;
            }
            if *if_nonzero == def_blk {
                *if_nonzero = edge;
            }
        }
        Term::Branch(_) | Term::TailJump { .. } | Term::EndPgm => {}
    }
    for phi in &mut func.blocks[def_blk.0].phis {
        for (p, _) in &mut phi.incoming {
            if *p == pred {
                *p = edge;
            }
        }
    }
    edge
}

fn emit_scratch_store(
    func: &mut Function,
    out: &mut Vec<Inst>,
    data: Val,
    slot: i32,
    width: u8,
    unspillable: &mut Vec<bool>,
) {
    if width <= 4 {
        out.push(Inst {
            dst: None,
            op: Op::ScratchStore {
                voff: None,
                data,
                offset: slot,
                width,
                part: Part::Dwords,
            },
        });
        return;
    }
    let mut at = 0u8;
    while at < width {
        let chunk = (width - at).min(4);
        let mut parts = Vec::with_capacity(usize::from(chunk));
        for k in at..at + chunk {
            let p = func.new_val(ValInfo::V1);
            unspillable.push(true);
            out.push(Inst {
                dst: Some(p),
                op: Op::Extract(data, k),
            });
            parts.push(p);
        }
        let pack = if chunk == 1 {
            parts[0]
        } else {
            let c = func.new_val(ValInfo::vgpr(chunk));
            unspillable.push(true);
            out.push(Inst {
                dst: Some(c),
                op: Op::Combine(parts),
            });
            c
        };
        out.push(Inst {
            dst: None,
            op: Op::ScratchStore {
                voff: None,
                data: pack,
                offset: slot + 4 * i32::from(at),
                width: chunk,
                part: Part::Dwords,
            },
        });
        at += chunk;
    }
}

fn emit_scratch_load(
    func: &mut Function,
    out: &mut Vec<Inst>,
    slot: i32,
    width: u8,
    unspillable: &mut Vec<bool>,
) -> Val {
    if width <= 4 {
        let r = func.new_val(ValInfo::vgpr(width));
        unspillable.push(true);
        out.push(Inst {
            dst: Some(r),
            op: Op::ScratchLoad {
                voff: None,
                offset: slot,
                width,
                part: Part::Dwords,
            },
        });
        return r;
    }
    let mut parts = Vec::with_capacity(usize::from(width));
    let mut at = 0u8;
    while at < width {
        let chunk = (width - at).min(4);
        let loaded = func.new_val(ValInfo::vgpr(chunk));
        unspillable.push(true);
        out.push(Inst {
            dst: Some(loaded),
            op: Op::ScratchLoad {
                voff: None,
                offset: slot + 4 * i32::from(at),
                width: chunk,
                part: Part::Dwords,
            },
        });
        if chunk == 1 {
            parts.push(loaded);
        } else {
            for k in 0..chunk {
                let p = func.new_val(ValInfo::V1);
                unspillable.push(true);
                out.push(Inst {
                    dst: Some(p),
                    op: Op::Extract(loaded, k),
                });
                parts.push(p);
            }
        }
        at += chunk;
    }
    let whole = func.new_val(ValInfo::vgpr(width));
    unspillable.push(true);
    out.push(Inst {
        dst: Some(whole),
        op: Op::Combine(parts),
    });
    whole
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::BinOp;
    use crate::{regalloc, regcheck};

    #[test]
    fn allocate_or_spill_handles_300_live_vgprs_including_wide_tuples() {
        let mut func = Function::new(0, 0, 1);
        let b0 = func.new_block();
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let mut wide = Vec::new();
        for i in 0..40u32 {
            let mut parts = Vec::with_capacity(8);
            for k in 0..8u32 {
                let c = func.emit(b0, ValInfo::S1, Op::Const(i * 8 + k));
                parts.push(func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, c)));
            }
            wide.push(func.emit(b0, ValInfo::vgpr(8), Op::Combine(parts)));
        }
        let mut acc = func.emit(b0, ValInfo::V1, Op::Extract(wide[0], 0));
        for &w in &wide {
            let e = func.emit(b0, ValInfo::V1, Op::Extract(w, 7));
            acc = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Xor, acc, e));
        }
        let _ = acc;
        func.blocks[b0.0].term = Term::EndPgm;

        let ra = regalloc::allocate_or_spill(&mut func).expect("spilling must succeed");
        assert!(func.scratch_bytes > 0);
        assert_eq!(regcheck::check(&func, &ra), Ok(()));
    }
}
