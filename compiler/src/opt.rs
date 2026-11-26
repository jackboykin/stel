use std::collections::{HashMap, HashSet};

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
    let mut consts: HashMap<Val, u32> = HashMap::new();
    let mut copies: HashMap<Val, Val> = HashMap::new();
    let mut add_const: HashMap<Val, (Val, u32)> = HashMap::new();
    // Track `v = x << k` (constant shift) and block-local `(base, k) -> val(base << k)`
    // so `((base + C) << k)` folds into `(base << k)` + byte offset `(C << k)` without
    // ever reusing a shift across non-dominating sibling branches.
    let mut shifted_add: HashMap<Val, (Val, u32, u32)> = HashMap::new();
    let mut combines: HashMap<Val, Vec<Val>> = HashMap::new();

    for blk in &mut func.blocks {
        let mut base_shift: HashMap<(Val, u32), Val> = HashMap::new();
        for inst in &mut blk.insts {
            inst.op.map_uses(|u| {
                while let Some(&src) = copies.get(u) {
                    if func.values[src.0 as usize].bank == func.values[u.0 as usize].bank {
                        *u = src;
                    } else {
                        break;
                    }
                }
            });

            if let Op::Extract(tup, idx) = inst.op
                && let Some(elems) = combines.get(&tup)
                && let Some(&e) = elems.get(idx as usize)
            {
                inst.op = Op::Copy(e);
            }

            match &mut inst.op {
                Op::BufferLoad { voff, offset, .. } | Op::BufferStore { voff, offset, .. } => {
                    if let Some(vo) = *voff {
                        if let Some(&c) = consts.get(&vo)
                            && let Some(sum) = offset.checked_add(c)
                            && sum < (1 << 24)
                        {
                            *offset = sum;
                            *voff = None;
                        } else if let Some(&(base, c)) = add_const.get(&vo)
                            && func.values[base.0 as usize].bank == Bank::Vgpr
                            && let Some(sum) = offset.checked_add(c)
                            && sum < (1 << 24)
                        {
                            *offset = sum;
                            *voff = Some(base);
                        } else if let Some(&(base, k, byte_add)) = shifted_add.get(&vo)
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
            let bank = func.values[dst.0 as usize].bank;

            match inst.op.clone() {
                Op::Const(c) => {
                    consts.insert(dst, c);
                }
                Op::Copy(s) => {
                    if let Some(&c) = consts.get(&s) {
                        consts.insert(dst, c);
                        inst.op = Op::Const(c);
                    } else {
                        copies.insert(dst, s);
                        if let Some(&ac) = add_const.get(&s) {
                            add_const.insert(dst, ac);
                        }
                    }
                }
                Op::Combine(vs) => {
                    combines.insert(dst, vs);
                }
                Op::Bin(BinOp::Add, a, b) => {
                    match (consts.get(&a).copied(), consts.get(&b).copied()) {
                        (Some(ca), Some(cb)) => {
                            let v = ca.wrapping_add(cb);
                            inst.op = Op::Const(v);
                            consts.insert(dst, v);
                        }
                        (Some(0), None) => {
                            inst.op = Op::Copy(b);
                            copies.insert(dst, b);
                        }
                        (None, Some(0)) => {
                            inst.op = Op::Copy(a);
                            copies.insert(dst, a);
                        }
                        (Some(ca), None) => {
                            add_const.insert(dst, (b, ca));
                        }
                        (None, Some(cb)) => {
                            add_const.insert(dst, (a, cb));
                        }
                        _ => {}
                    }
                }
                Op::Bin(BinOp::Sub, a, b) => {
                    if let (Some(ca), Some(cb)) = (consts.get(&a).copied(), consts.get(&b).copied())
                    {
                        let v = ca.wrapping_sub(cb);
                        inst.op = Op::Const(v);
                        consts.insert(dst, v);
                    } else if consts.get(&b) == Some(&0) {
                        inst.op = Op::Copy(a);
                        copies.insert(dst, a);
                    }
                }
                Op::Bin(BinOp::Mul, a, b) => {
                    match (consts.get(&a).copied(), consts.get(&b).copied()) {
                        (Some(ca), Some(cb)) => {
                            let v = ca.wrapping_mul(cb);
                            inst.op = Op::Const(v);
                            consts.insert(dst, v);
                        }
                        (Some(0), _) | (_, Some(0)) => {
                            inst.op = Op::Const(0);
                            consts.insert(dst, 0);
                        }
                        (Some(1), None) => {
                            inst.op = Op::Copy(b);
                            copies.insert(dst, b);
                        }
                        (None, Some(1)) => {
                            inst.op = Op::Copy(a);
                            copies.insert(dst, a);
                        }
                        _ => {}
                    }
                }
                Op::Bin(BinOp::Shl, a, b) => {
                    if let (Some(ca), Some(cb)) = (consts.get(&a).copied(), consts.get(&b).copied())
                    {
                        let v = ca.wrapping_shl(cb & 31);
                        inst.op = Op::Const(v);
                        consts.insert(dst, v);
                    } else if consts.get(&b) == Some(&0) {
                        inst.op = Op::Copy(a);
                        copies.insert(dst, a);
                    } else if let Some(k) = consts.get(&b).copied()
                        && k < 31
                    {
                        if let Some(&(base, c)) = add_const.get(&a) {
                            if let Some(byte_add) = c.checked_shl(k) {
                                shifted_add.insert(dst, (base, k, byte_add));
                            }
                        } else if let Some(&prev) = base_shift.get(&(a, k))
                            && func.values[prev.0 as usize].bank == bank
                        {
                            inst.op = Op::Copy(prev);
                            copies.insert(dst, prev);
                        } else {
                            base_shift.insert((a, k), dst);
                        }
                    }
                }
                Op::Bin(BinOp::AddF, a, b) if bank == Bank::Vgpr => {
                    if let (Some(ca), Some(cb)) = (consts.get(&a).copied(), consts.get(&b).copied())
                    {
                        let v = (f32::from_bits(ca) + f32::from_bits(cb)).to_bits();
                        inst.op = Op::Const(v);
                        consts.insert(dst, v);
                    }
                }
                Op::Bin(BinOp::MulF, a, b) if bank == Bank::Vgpr => {
                    if let (Some(ca), Some(cb)) = (consts.get(&a).copied(), consts.get(&b).copied())
                    {
                        let v = (f32::from_bits(ca) * f32::from_bits(cb)).to_bits();
                        inst.op = Op::Const(v);
                        consts.insert(dst, v);
                    }
                }
                _ => {}
            }
        }
        blk.term.map_uses(|u| {
            while let Some(&src) = copies.get(u) {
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
            let mut deps = HashSet::new();
            blk.insts[i].op.visit_uses(|u| {
                deps.insert(u);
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
    let mut used: HashSet<Val> = HashSet::new();
    let mut worklist: Vec<Val> = Vec::new();
    let mut def_map: HashMap<Val, (usize, usize)> = HashMap::new();
    let mut phi_map: HashMap<Val, (usize, usize)> = HashMap::new();

    for (bi, blk) in func.blocks.iter().enumerate() {
        for (pi, phi) in blk.phis.iter().enumerate() {
            phi_map.insert(phi.dst, (bi, pi));
        }
        for (ii, inst) in blk.insts.iter().enumerate() {
            if let Some(d) = inst.dst {
                def_map.insert(d, (bi, ii));
            }
            if inst.op.has_side_effects() {
                inst.op.visit_uses(|u| {
                    if used.insert(u) {
                        worklist.push(u);
                    }
                });
            }
        }
        blk.term.visit_uses(|u| {
            if used.insert(u) {
                worklist.push(u);
            }
        });
    }

    while let Some(v) = worklist.pop() {
        if let Some(&(bi, ii)) = def_map.get(&v) {
            func.blocks[bi].insts[ii].op.visit_uses(|u| {
                if used.insert(u) {
                    worklist.push(u);
                }
            });
        } else if let Some(&(bi, pi)) = phi_map.get(&v) {
            for &(_, iv) in &func.blocks[bi].phis[pi].incoming {
                if used.insert(iv) {
                    worklist.push(iv);
                }
            }
        }
    }

    for blk in &mut func.blocks {
        blk.phis.retain(|p| used.contains(&p.dst));
        blk.insts.retain(|inst| {
            inst.op.has_side_effects() || inst.dst.is_some_and(|d| used.contains(&d))
        });
    }
}
