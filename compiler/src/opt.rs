use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use crate::ir::{Bank, BinOp, Function, Inst, Op, Val, ValInfo};

pub fn optimize(func: &mut Function) {
    fold_constants_and_offsets(func);
    dce(func);
    hoist_loads(func);
    sink_stores(func);
    widen_buffer_ops(func);
    dce(func);
}

fn fold_constants_and_offsets(func: &mut Function) {
    let n = func.values.len();
    let mut consts: Vec<Option<u32>> = vec![None; n];
    let mut copies: Vec<Option<Val>> = vec![None; n];
    let mut add_const: Vec<Option<(Val, u32)>> = vec![None; n];
    // Track `v = x << k` (constant shift) and block-local `(base, k) -> val(base << k)`
    // so `((base + C) << k)` folds into `(base << k)` + byte offset `(C << k)` without
    // ever reusing a shift across non-dominating sibling branches.
    let mut shifted_add: Vec<Option<(Val, u32, u32)>> = vec![None; n];
    let mut combines: Vec<Option<Vec<Val>>> = vec![None; n];

    for blk in &mut func.blocks {
        let mut base_shift: BTreeMap<(Val, u32), Val> = BTreeMap::new();
        for inst in &mut blk.insts {
            inst.op.map_uses(|u| {
                while let Some(src) = copies[u.0 as usize] {
                    if func.values[src.0 as usize].bank == func.values[u.0 as usize].bank {
                        *u = src;
                    } else {
                        break;
                    }
                }
            });

            if let Op::Extract(tup, idx) = inst.op
                && let Some(elems) = &combines[tup.0 as usize]
                && let Some(&e) = elems.get(idx as usize)
            {
                inst.op = Op::Copy(e);
            }

            match &mut inst.op {
                Op::BufferLoad { voff, offset, .. } | Op::BufferStore { voff, offset, .. } => {
                    if let Some(vo) = *voff {
                        if let Some(c) = consts[vo.0 as usize]
                            && let Some(sum) = offset.checked_add(c)
                            && sum < (1 << 24)
                        {
                            *offset = sum;
                            *voff = None;
                        } else if let Some((base, c)) = add_const[vo.0 as usize]
                            && func.values[base.0 as usize].bank == Bank::Vgpr
                            && let Some(sum) = offset.checked_add(c)
                            && sum < (1 << 24)
                        {
                            *offset = sum;
                            *voff = Some(base);
                        } else if let Some((base, k, byte_add)) = shifted_add[vo.0 as usize]
                            && let Some(&bs) = base_shift.get(&(base, k))
                            && func.values[bs.0 as usize].bank == Bank::Vgpr
                            && let Some(sum) = offset.checked_add(byte_add)
                            && sum < (1 << 24)
                        {
                            *offset = sum;
                            *voff = Some(bs);
                        }
                    }
                }
                _ => {}
            }

            let Some(dst) = inst.dst else { continue };
            let di = dst.0 as usize;
            let bank = func.values[di].bank;

            match inst.op.clone() {
                Op::Const(c) => {
                    consts[di] = Some(c);
                }
                Op::Copy(s) => {
                    if let Some(c) = consts[s.0 as usize] {
                        consts[di] = Some(c);
                        inst.op = Op::Const(c);
                    } else {
                        copies[di] = Some(s);
                        if let Some(ac) = add_const[s.0 as usize] {
                            add_const[di] = Some(ac);
                        }
                    }
                }
                Op::Combine(vs) => {
                    combines[di] = Some(vs);
                }
                Op::Bin(BinOp::Add, a, b) => {
                    match (consts[a.0 as usize], consts[b.0 as usize]) {
                        (Some(ca), Some(cb)) => {
                            let v = ca.wrapping_add(cb);
                            inst.op = Op::Const(v);
                            consts[di] = Some(v);
                        }
                        (Some(0), None) => {
                            inst.op = Op::Copy(b);
                            copies[di] = Some(b);
                        }
                        (None, Some(0)) => {
                            inst.op = Op::Copy(a);
                            copies[di] = Some(a);
                        }
                        (Some(ca), None) => {
                            add_const[di] = Some((b, ca));
                        }
                        (None, Some(cb)) => {
                            add_const[di] = Some((a, cb));
                        }
                        _ => {}
                    }
                }
                Op::Bin(BinOp::Sub, a, b) => {
                    if let (Some(ca), Some(cb)) = (consts[a.0 as usize], consts[b.0 as usize]) {
                        let v = ca.wrapping_sub(cb);
                        inst.op = Op::Const(v);
                        consts[di] = Some(v);
                    } else if consts[b.0 as usize] == Some(0) {
                        inst.op = Op::Copy(a);
                        copies[di] = Some(a);
                    }
                }
                Op::Bin(BinOp::Mul, a, b) => {
                    match (consts[a.0 as usize], consts[b.0 as usize]) {
                        (Some(ca), Some(cb)) => {
                            let v = ca.wrapping_mul(cb);
                            inst.op = Op::Const(v);
                            consts[di] = Some(v);
                        }
                        (Some(0), _) | (_, Some(0)) => {
                            inst.op = Op::Const(0);
                            consts[di] = Some(0);
                        }
                        (Some(1), None) => {
                            inst.op = Op::Copy(b);
                            copies[di] = Some(b);
                        }
                        (None, Some(1)) => {
                            inst.op = Op::Copy(a);
                            copies[di] = Some(a);
                        }
                        _ => {}
                    }
                }
                Op::Bin(BinOp::Shl, a, b) => {
                    if let (Some(ca), Some(cb)) = (consts[a.0 as usize], consts[b.0 as usize]) {
                        let v = ca.wrapping_shl(cb & 31);
                        inst.op = Op::Const(v);
                        consts[di] = Some(v);
                    } else if consts[b.0 as usize] == Some(0) {
                        inst.op = Op::Copy(a);
                        copies[di] = Some(a);
                    } else if let Some(k) = consts[b.0 as usize]
                        && k < 31
                    {
                        if let Some((base, c)) = add_const[a.0 as usize] {
                            if let Some(byte_add) = c.checked_shl(k) {
                                shifted_add[di] = Some((base, k, byte_add));
                            }
                        } else if let Some(&prev) = base_shift.get(&(a, k))
                            && func.values[prev.0 as usize].bank == bank
                        {
                            inst.op = Op::Copy(prev);
                            copies[di] = Some(prev);
                        } else {
                            base_shift.insert((a, k), dst);
                        }
                    }
                }
                Op::Bin(BinOp::AddF, a, b) if bank == Bank::Vgpr => {
                    if let (Some(ca), Some(cb)) = (consts[a.0 as usize], consts[b.0 as usize]) {
                        let v = (f32::from_bits(ca) + f32::from_bits(cb)).to_bits();
                        inst.op = Op::Const(v);
                        consts[di] = Some(v);
                    }
                }
                Op::Bin(BinOp::MulF, a, b) if bank == Bank::Vgpr => {
                    if let (Some(ca), Some(cb)) = (consts[a.0 as usize], consts[b.0 as usize]) {
                        let v = (f32::from_bits(ca) * f32::from_bits(cb)).to_bits();
                        inst.op = Op::Const(v);
                        consts[di] = Some(v);
                    }
                }
                _ => {}
            }
        }
        blk.term.map_uses(|u| {
            while let Some(src) = copies[u.0 as usize] {
                if func.values[src.0 as usize].bank == func.values[u.0 as usize].bank {
                    *u = src;
                } else {
                    break;
                }
            }
        });
    }
}

fn widen_buffer_ops(func: &mut Function) {
    let blk_count = func.blocks.len();
    for bi in 0..blk_count {
        let old = core::mem::take(&mut func.blocks[bi].insts);
        let mut out: Vec<Inst> = Vec::with_capacity(old.len());
        let mut i = 0;
        while i < old.len() {
            if let Some(dst0) = old[i].dst
                && let Op::BufferLoad {
                    rsrc,
                    voff,
                    offset,
                    width: 1,
                    coherent,
                } = old[i].op
            {
                let mut run = vec![dst0];
                let mut j = i + 1;
                while j < old.len() && run.len() < 4 {
                    if let Some(dj) = old[j].dst
                        && let Op::BufferLoad {
                            rsrc: rj,
                            voff: vj,
                            offset: oj,
                            width: 1,
                            coherent: cj,
                        } = old[j].op
                        && rj == rsrc
                        && vj == voff
                        && cj == coherent
                        && oj == offset + (run.len() as u32) * 4
                    {
                        run.push(dj);
                        j += 1;
                    } else {
                        break;
                    }
                }
                let take = if run.len() == 4 {
                    4
                } else if run.len() >= 2 {
                    2
                } else {
                    1
                };
                if take > 1 {
                    let wide = func.new_val(ValInfo::vgpr(take as u8));
                    out.push(Inst {
                        dst: Some(wide),
                        op: Op::BufferLoad {
                            rsrc,
                            voff,
                            offset,
                            width: take as u8,
                            coherent,
                        },
                    });
                    for (k, &dk) in run.iter().take(take).enumerate() {
                        out.push(Inst {
                            dst: Some(dk),
                            op: Op::Extract(wide, k as u8),
                        });
                    }
                    i += take;
                    continue;
                }
            }

            if let Op::BufferStore {
                rsrc,
                voff,
                data: d0,
                offset,
                width: 1,
                coherent,
            } = old[i].op
            {
                let mut run = vec![d0];
                let mut j = i + 1;
                while j < old.len() && run.len() < 4 {
                    if let Op::BufferStore {
                        rsrc: rj,
                        voff: vj,
                        data: dj,
                        offset: oj,
                        width: 1,
                        coherent: cj,
                    } = old[j].op
                        && rj == rsrc
                        && vj == voff
                        && cj == coherent
                        && oj == offset + (run.len() as u32) * 4
                    {
                        run.push(dj);
                        j += 1;
                    } else {
                        break;
                    }
                }
                let take = if run.len() == 4 {
                    4
                } else if run.len() >= 2 {
                    2
                } else {
                    1
                };
                if take > 1 {
                    let wide = func.new_val(ValInfo::vgpr(take as u8));
                    out.push(Inst {
                        dst: Some(wide),
                        op: Op::Combine(run[..take].to_vec()),
                    });
                    out.push(Inst {
                        dst: None,
                        op: Op::BufferStore {
                            rsrc,
                            voff,
                            data: wide,
                            offset,
                            width: take as u8,
                            coherent,
                        },
                    });
                    i += take;
                    continue;
                }
            }

            out.push(old[i].clone());
            i += 1;
        }
        func.blocks[bi].insts = out;
    }
}

/// Pass 4: Hoist memory loads as early as their operand definitions and any
/// preceding memory store / barrier / EXEC mutation allow within each block,
/// letting memory latency overlap with ALU before the first consumer's waitcnt.
fn hoist_loads(func: &mut Function) {
    for blk in &mut func.blocks {
        let mut i = 0;
        while i < blk.insts.len() {
            if !blk.insts[i].op.is_load() {
                i += 1;
                continue;
            }
            let mut deps = Vec::new();
            blk.insts[i].op.visit_uses(|u| {
                deps.push(u);
            });
            let mut target = i;
            let mut k = i;
            while k > 0 {
                k -= 1;
                let prev = &blk.insts[k];
                if prev.op.has_side_effects() {
                    break;
                }
                if let Some(d) = prev.dst
                    && deps.contains(&d)
                {
                    break;
                }
                // Keep relative order of loads so waitcnt FIFO counters stay monotonic.
                if prev.op.is_load() {
                    break;
                }
                target = k;
            }
            if target < i {
                let inst = blk.insts.remove(i);
                blk.insts.insert(target, inst);
            }
            i += 1;
        }
    }
}

/// Pass 4b: Sink buffer stores past subsequent pure ALU instructions within
/// each block (never past loads, other stores, barriers, or EXEC mutations) so
/// adjacent stores cluster together for `b64`/`b128` widening.
fn sink_stores(func: &mut Function) {
    for blk in &mut func.blocks {
        let mut i = blk.insts.len();
        while i > 0 {
            i -= 1;
            if !matches!(blk.insts[i].op, Op::BufferStore { .. }) {
                continue;
            }
            let mut target = i;
            let mut k = i + 1;
            while k < blk.insts.len() {
                let next = &blk.insts[k];
                if next.op.has_side_effects() || next.op.is_load() {
                    break;
                }
                target = k;
                k += 1;
            }
            if target > i {
                let inst = blk.insts.remove(i);
                blk.insts.insert(target, inst);
            }
        }
    }
}

fn dce(func: &mut Function) {
    let n = func.values.len();
    let mut used: Vec<bool> = vec![false; n];
    let mut worklist: Vec<Val> = Vec::new();
    let mut def_map: Vec<Option<(usize, usize)>> = vec![None; n];
    let mut phi_map: Vec<Option<(usize, usize)>> = vec![None; n];

    let mark = |u: Val, used: &mut [bool], worklist: &mut Vec<Val>| {
        if !used[u.0 as usize] {
            used[u.0 as usize] = true;
            worklist.push(u);
        }
    };

    for (bi, blk) in func.blocks.iter().enumerate() {
        for (pi, phi) in blk.phis.iter().enumerate() {
            phi_map[phi.dst.0 as usize] = Some((bi, pi));
        }
        for (ii, inst) in blk.insts.iter().enumerate() {
            if let Some(d) = inst.dst {
                def_map[d.0 as usize] = Some((bi, ii));
            }
            if inst.op.has_side_effects() {
                inst.op.visit_uses(|u| mark(u, &mut used, &mut worklist));
            }
        }
        blk.term.visit_uses(|u| mark(u, &mut used, &mut worklist));
    }

    while let Some(v) = worklist.pop() {
        if let Some((bi, ii)) = def_map[v.0 as usize] {
            func.blocks[bi].insts[ii]
                .op
                .visit_uses(|u| mark(u, &mut used, &mut worklist));
        } else if let Some((bi, pi)) = phi_map[v.0 as usize] {
            for &(_, iv) in &func.blocks[bi].phis[pi].incoming {
                mark(iv, &mut used, &mut worklist);
            }
        }
    }

    for blk in &mut func.blocks {
        blk.phis.retain(|p| used[p.dst.0 as usize]);
        blk.insts.retain(|inst| {
            inst.op.has_side_effects() || inst.dst.is_some_and(|d| used[d.0 as usize])
        });
    }
}
