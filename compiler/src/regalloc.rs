use alloc::collections::BTreeMap;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

use crate::ir::{Bank, BlockId, Function, Op, Val};
use crate::record::CompileError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhysLoc {
    Sgpr(u8),
    Vgpr(u8),
    Scc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeCopy {
    pub dst: PhysLoc,
    pub src: PhysLoc,
    pub width: u8,
}

pub struct RegAlloc {
    pub loc: Vec<Option<PhysLoc>>,
    pub edge_copies: BTreeMap<(BlockId, BlockId), Vec<EdgeCopy>>,
    pub num_sgprs: u32,
    pub num_vgprs: u32,
    pub scratch_sgpr: u8,
    pub scratch_vgpr: u8,
}

impl RegAlloc {
    pub fn get(&self, v: Val) -> Result<PhysLoc, CompileError> {
        self.loc
            .get(v.0 as usize)
            .and_then(|&x| x)
            .ok_or_else(|| CompileError::new(format!("regalloc: unallocated SSA value {v:?}")))
    }
}

pub fn allocate(func: &Function) -> Result<RegAlloc, CompileError> {
    let nvals = func.values.len();
    let nblks = func.blocks.len();

    let mut blk_start = vec![0usize; nblks];
    let mut blk_end = vec![0usize; nblks];
    let mut pos = 0usize;
    for (bi, blk) in func.blocks.iter().enumerate() {
        blk_start[bi] = pos;
        pos += 1; // phi point
        pos += blk.insts.len();
        pos += 1; // terminator point
        blk_end[bi] = pos;
    }

    let mut def_pos = vec![usize::MAX; nvals];
    let mut last_use = vec![0usize; nvals];
    let mut precolored: Vec<Option<PhysLoc>> = vec![None; nvals];

    for (bi, blk) in func.blocks.iter().enumerate() {
        let p_phi = blk_start[bi];
        for phi in &blk.phis {
            let idx = phi.dst.0 as usize;
            def_pos[idx] = def_pos[idx].min(p_phi);
            last_use[idx] = last_use[idx].max(p_phi);
            for &(pred, iv) in &phi.incoming {
                // Incoming phi value must be live where `pred`'s edge copies
                // run: its terminator point, not the next block's start, or
                // a loop entry value would look live around the loop.
                let p_edge = blk_end[pred.0] - 1;
                let iv_i = iv.0 as usize;
                last_use[iv_i] = last_use[iv_i].max(p_edge);
            }
        }
        for (ii, inst) in blk.insts.iter().enumerate() {
            let p = blk_start[bi] + 1 + ii;
            if let Some(d) = inst.dst {
                let idx = d.0 as usize;
                def_pos[idx] = def_pos[idx].min(p);
                last_use[idx] = last_use[idx].max(p);
                match inst.op {
                    Op::UserSgpr { idx: s, .. } => {
                        precolored[idx] = Some(PhysLoc::Sgpr(func.user_sgpr_base + s))
                    }
                    Op::SysSgpr(s) => precolored[idx] = Some(PhysLoc::Sgpr(s)),
                    Op::SysVgpr(v) => precolored[idx] = Some(PhysLoc::Vgpr(v)),
                    Op::LocalIdPacked => precolored[idx] = Some(PhysLoc::Vgpr(0)),
                    _ => {}
                }
            }
            inst.op.visit_uses(|u| {
                let ui = u.0 as usize;
                last_use[ui] = last_use[ui].max(p);
            });
        }
        let p_term = blk_end[bi] - 1;
        blk.term.visit_uses(|u| {
            let ui = u.0 as usize;
            last_use[ui] = last_use[ui].max(p_term);
        });
    }

    // Extend live intervals across loop back-edges (iterative fixed point):
    // if a block `bi` jumps back to an earlier block `target <= bi`, any value
    // defined before `blk_start[target]` and used at or after `blk_start[target]`
    // (or live into the loop) must stay live through `blk_end[bi]`.
    let mut back_edges = Vec::new();
    for (bi, blk) in func.blocks.iter().enumerate() {
        for s in blk.term.succs() {
            if s.0 <= bi {
                back_edges.push((s.0, bi));
            }
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for &(hdr, latch) in &back_edges {
            let h_start = blk_start[hdr];
            let l_end = blk_end[latch];
            for v in 0..nvals {
                if def_pos[v] < h_start && last_use[v] >= h_start && last_use[v] < l_end {
                    last_use[v] = l_end;
                    changed = true;
                }
            }
        }
    }

    let mut sgpr_intervals: Vec<(usize, usize, usize, u8)> = Vec::new();
    let mut vgpr_intervals: Vec<(usize, usize, usize, u8)> = Vec::new();
    let mut loc: Vec<Option<PhysLoc>> = vec![None; nvals];

    for v in 0..nvals {
        if def_pos[v] == usize::MAX {
            continue;
        }
        let info = func.values[v];
        match info.bank {
            Bank::Scc => {
                loc[v] = Some(PhysLoc::Scc);
            }
            Bank::Sgpr | Bank::Vcc => {
                if let Some(p) = precolored[v] {
                    loc[v] = Some(p);
                } else {
                    sgpr_intervals.push((def_pos[v], last_use[v], v, info.width));
                }
            }
            Bank::Vgpr => {
                if let Some(p) = precolored[v] {
                    loc[v] = Some(p);
                } else {
                    vgpr_intervals.push((def_pos[v], last_use[v], v, info.width));
                }
            }
        }
    }

    let mut fixed_sgprs: Vec<(usize, usize, u8, u8)> = Vec::new();
    let mut fixed_vgprs: Vec<(usize, usize, u8, u8)> = Vec::new();
    for v in 0..nvals {
        if let Some(p) = precolored[v] {
            let w = func.values[v].width;
            match p {
                PhysLoc::Sgpr(r) => fixed_sgprs.push((0, last_use[v], r, w)),
                PhysLoc::Vgpr(r) => fixed_vgprs.push((0, last_use[v], r, w)),
                PhysLoc::Scc => {}
            }
        }
    }

    let max_sgpr = linear_scan(
        &mut sgpr_intervals,
        &fixed_sgprs,
        104, // reserve s104 for phi-cycle scratch (GFX12 max 106 SGPRs)
        "SGPR",
        &mut loc,
        PhysLoc::Sgpr,
    )?;
    let max_vgpr = linear_scan(
        &mut vgpr_intervals,
        &fixed_vgprs,
        254, // reserve v254 for scratch (GFX12 max 256 VGPRs)
        "VGPR",
        &mut loc,
        PhysLoc::Vgpr,
    )?;

    // Place scratch registers immediately above the allocated high-water mark so
    // small shaders keep minimal VGPR/SGPR footprint and maximal CU occupancy.
    let mut min_vgpr = func.min_vgprs.max(1);
    for blk in &func.blocks {
        if let crate::ir::Term::TailJump { outputs, .. } = &blk.term {
            for &(v, _) in outputs {
                min_vgpr = min_vgpr.max(v as u32 + 1);
            }
        }
    }
    let scratch_sgpr_u32 = max_sgpr.max(func.min_sgprs);
    let scratch_vgpr_u32 = max_vgpr.max(min_vgpr);
    if scratch_sgpr_u32 >= 105 {
        return Err(CompileError::new(format!(
            "SGPR register allocation exhausted: needed {scratch_sgpr_u32} + scratch (limit 105, no spilling)"
        )));
    }
    if scratch_vgpr_u32 >= 255 {
        return Err(CompileError::new(format!(
            "VGPR register allocation exhausted: needed {scratch_vgpr_u32} + scratch (limit 255, no spilling)"
        )));
    }
    let scratch_sgpr = scratch_sgpr_u32 as u8;
    let scratch_vgpr = scratch_vgpr_u32 as u8;

    let mut edge_copies: BTreeMap<(BlockId, BlockId), Vec<EdgeCopy>> = BTreeMap::new();
    let mut used_scratch_s = false;
    let mut used_scratch_v = false;

    for (bi, blk) in func.blocks.iter().enumerate() {
        if blk.phis.is_empty() {
            continue;
        }
        let succ = BlockId(bi);
        let mut by_pred: BTreeMap<BlockId, Vec<(PhysLoc, PhysLoc, u8)>> = BTreeMap::new();
        for phi in &blk.phis {
            let Some(dst_loc) = loc[phi.dst.0 as usize] else {
                continue;
            };
            let width = func.info(phi.dst).width;
            for &(pred, iv) in &phi.incoming {
                let Some(src_loc) = loc[iv.0 as usize] else {
                    continue;
                };
                if dst_loc != src_loc {
                    by_pred
                        .entry(pred)
                        .or_default()
                        .push((dst_loc, src_loc, width));
                }
            }
        }
        for (pred, moves) in by_pred {
            let ordered = order_parallel_copies(
                moves,
                scratch_sgpr,
                scratch_vgpr,
                &mut used_scratch_s,
                &mut used_scratch_v,
            )?;
            if !ordered.is_empty() {
                edge_copies.insert((pred, succ), ordered);
            }
        }
    }

    let num_sgprs = (max_sgpr.max(func.min_sgprs) + u32::from(used_scratch_s)).max(1);
    let num_vgprs = (max_vgpr.max(min_vgpr) + u32::from(used_scratch_v)).max(1);

    Ok(RegAlloc {
        loc,
        edge_copies,
        num_sgprs,
        num_vgprs,
        scratch_sgpr,
        scratch_vgpr,
    })
}

fn linear_scan(
    intervals: &mut [(usize, usize, usize, u8)],
    fixed: &[(usize, usize, u8, u8)],
    limit: u8,
    bank_name: &str,
    loc: &mut [Option<PhysLoc>],
    wrap: fn(u8) -> PhysLoc,
) -> Result<u32, CompileError> {
    intervals.sort_by_key(|&(start, end, v, _)| (start, end, v));
    // Active intervals: `(end, reg, width)`.
    let mut active: Vec<(usize, u8, u8)> = Vec::new();
    let mut max_used = 0u32;
    for &(_, _, r, w) in fixed {
        max_used = max_used.max((r as u32) + (w as u32));
    }

    for &(start, end, v, width) in intervals.iter() {
        active.retain(|&(a_end, _, _)| a_end > start);

        let align: u16 = if width >= 3 {
            4
        } else if width == 2 {
            2
        } else {
            1
        };

        let mut busy = [false; 256];
        for &(_, r, w) in &active {
            for k in 0..w {
                let idx = (r as usize) + (k as usize);
                if idx < busy.len() {
                    busy[idx] = true;
                }
            }
        }
        for &(f_start, f_end, r, w) in fixed {
            if f_start <= end && f_end >= start {
                for k in 0..w {
                    let idx = (r as usize) + (k as usize);
                    if idx < busy.len() {
                        busy[idx] = true;
                    }
                }
            }
        }

        let mut chosen = None;
        let mut r = 0u16;
        while r + (width as u16) <= limit as u16 {
            if (0..width as u16).all(|k| !busy[(r + k) as usize]) {
                chosen = Some(r as u8);
                break;
            }
            r += align;
        }

        let reg = chosen.ok_or_else(|| {
            CompileError::new(format!(
                "out of {bank_name} registers allocating width-{width} interval [{start}..{end}] (limit {limit}, no spilling)"
            ))
        })?;
        loc[v] = Some(wrap(reg));
        active.push((end, reg, width));
        max_used = max_used.max((reg as u32) + (width as u32));
    }

    Ok(max_used)
}

/// Put parallel moves `(dst, src, payload)` in an order in which no move
/// overwrites a source another still has to read. Where every pending move
/// is blocked the moves form a cycle, and the first one's source goes to
/// `scratch(src, payload)` first.
pub(crate) fn order_parallel_moves<L: Copy + PartialEq, W: Copy>(
    mut pending: Vec<(L, L, W)>,
    mut scratch: impl FnMut(L, W) -> Result<L, CompileError>,
) -> Result<Vec<(L, L, W)>, CompileError> {
    let mut out = Vec::new();
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .position(|&(d, ..)| !pending.iter().any(|&(_, s, _)| s == d));
        if let Some(pos) = ready {
            out.push(pending.swap_remove(pos));
        } else {
            let (_, src, w) = pending[0];
            let tmp = scratch(src, w)?;
            out.push((tmp, src, w));
            for m in &mut pending {
                if m.1 == src {
                    m.1 = tmp;
                }
            }
        }
    }
    Ok(out)
}

pub(crate) fn order_parallel_copies(
    pending: Vec<(PhysLoc, PhysLoc, u8)>,
    scratch_sgpr: u8,
    scratch_vgpr: u8,
    used_scratch_s: &mut bool,
    used_scratch_v: &mut bool,
) -> Result<Vec<EdgeCopy>, CompileError> {
    let ordered = order_parallel_moves(pending, |src, width| {
        if width > 1 {
            return Err(CompileError::new(format!(
                "regalloc: width-{width} phi copy cycle requires multi-register scratch"
            )));
        }
        match src {
            PhysLoc::Sgpr(_) => {
                *used_scratch_s = true;
                Ok(PhysLoc::Sgpr(scratch_sgpr))
            }
            PhysLoc::Vgpr(_) => {
                *used_scratch_v = true;
                Ok(PhysLoc::Vgpr(scratch_vgpr))
            }
            PhysLoc::Scc => Err(CompileError::new(
                "regalloc: Scc cannot participate in a phi copy cycle",
            )),
        }
    })?;
    let copy = |(dst, src, width)| EdgeCopy { dst, src, width };
    Ok(ordered.into_iter().map(copy).collect())
}
