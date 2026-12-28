//! A list scheduler, a block at a time. It walks forward and takes, of the
//! instructions whose operands are made, the one that keeps live registers
//! under a target, then the one that waits least, then the one the most
//! work hangs from. Latencies are the card's (`CLOCK.md`).
//!
//! What that buys: independent chains come out woven, so one does not wait
//! on itself; loads go out ahead of what reads them while registers last;
//! a compare goes ahead of its branch.
//!
//! What it does not know: the target outranks a stall, so past it a load is
//! held until nothing else is left and then waited on. Walking forward, it
//! cannot put a load exactly its latency ahead of its use; scheduling from
//! the block's end would.

use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use crate::ir::{Addr, Bank, BinOp, Block, Function, Inst, Op, UnOp, Val, ValInfo};

/// Live VGPR dwords past which freeing a register comes before starting a
/// value. 128 is 12 waves a SIMD, and the least measured to keep a block's
/// loads in flight: at 88, ggml's f32 `MUL_MAT` (m=4096 n=512 k=14336) took
/// 29.3 ms where 128 takes 15.9 (Navi 48, `aa40560a`).
const VGPR_BASE_TARGET: i32 = 128;
const VGPR_HEADROOM: i32 = 32;
const VGPR_MAX_TARGET: i32 = 192;

/// The same for SGPRs, well under their 104.
const SGPR_BASE_TARGET: i32 = 72;
const SGPR_HEADROOM: i32 = 8;
const SGPR_MAX_TARGET: i32 = 94;

const BRANCH_SCC_LATENCY: u32 = 9;

#[derive(Clone, Copy)]
struct Edge {
    to: usize,
    lat: u32,
}

#[derive(Clone, Copy)]
struct NodeInfo {
    def_regs: [i32; 2],
    issue: u32,
    lat: u32,
    height: u32,
    ready_at: u32,
    in_deg: u32,
    on_use: bool,
}

pub(crate) fn schedule(func: &mut Function) {
    let live_out = compute_live_out(func);
    let values = func.values.clone();
    let most = [
        i32::from(func.regs.sgprs) - 2 - SGPR_HEADROOM,
        i32::from(func.regs.vgprs) - 2 - VGPR_HEADROOM,
    ];
    for (bi, blk) in func.blocks.iter_mut().enumerate() {
        if blk.insts.len() <= 2 {
            continue;
        }
        schedule_block(blk, &values, &live_out[bi], most);
    }
}

/// Register file index for pressure accounting: 0 = SGPR/VCC, 1 = VGPR.
fn reg_file(values: &[ValInfo], v: Val) -> Option<usize> {
    match values[v.0 as usize].bank {
        Bank::Sgpr | Bank::Vcc => Some(0),
        Bank::Vgpr => Some(1),
        Bank::Scc => None,
    }
}

fn reg_cost(values: &[ValInfo], v: Val) -> [i32; 2] {
    let mut c = [0, 0];
    if let Some(f) = reg_file(values, v) {
        c[f] = i32::from(values[v.0 as usize].width);
    }
    c
}

fn compute_live_out(func: &Function) -> Vec<BTreeSet<Val>> {
    let n = func.blocks.len();
    let mut use_sets: Vec<BTreeSet<Val>> = vec![BTreeSet::new(); n];
    let mut def_sets: Vec<BTreeSet<Val>> = vec![BTreeSet::new(); n];
    let mut phi_defs: Vec<BTreeSet<Val>> = vec![BTreeSet::new(); n];
    let mut phi_uses_on: Vec<Vec<(usize, Val)>> = vec![Vec::new(); n];

    for (bi, blk) in func.blocks.iter().enumerate() {
        collect_block_liveness(
            blk,
            bi,
            &func.values,
            &mut use_sets[bi],
            &mut def_sets[bi],
            &mut phi_defs[bi],
            &mut phi_uses_on,
        );
    }

    let mut live_in: Vec<BTreeSet<Val>> = vec![BTreeSet::new(); n];
    let mut live_out: Vec<BTreeSet<Val>> = vec![BTreeSet::new(); n];
    let mut changed = true;
    while changed {
        changed = false;
        for bi in (0..n).rev() {
            let out = block_live_out(&func.blocks[bi], &live_in, &phi_defs, &phi_uses_on[bi]);
            if out != live_out[bi] {
                live_out[bi] = out;
                changed = true;
            }
            let lin = block_live_in(&use_sets[bi], &def_sets[bi], &phi_defs[bi], &live_out[bi]);
            if lin != live_in[bi] {
                live_in[bi] = lin;
                changed = true;
            }
        }
    }
    live_out
}

fn collect_block_liveness(
    blk: &Block,
    bi: usize,
    values: &[ValInfo],
    uses: &mut BTreeSet<Val>,
    defs: &mut BTreeSet<Val>,
    phi_defs: &mut BTreeSet<Val>,
    phi_uses_on: &mut [Vec<(usize, Val)>],
) {
    for phi in &blk.phis {
        if reg_file(values, phi.dst).is_some() {
            phi_defs.insert(phi.dst);
        }
        for &(pred, v) in &phi.incoming {
            if reg_file(values, v).is_some() {
                phi_uses_on[pred.0].push((bi, v));
            }
        }
    }
    for inst in &blk.insts {
        inst.op.visit_uses(|v| {
            if reg_file(values, v).is_some() && !defs.contains(&v) {
                uses.insert(v);
            }
        });
        if let Some(d) = inst.dst
            && reg_file(values, d).is_some()
        {
            defs.insert(d);
        }
    }
    blk.term.visit_uses(|v| {
        if reg_file(values, v).is_some() && !defs.contains(&v) {
            uses.insert(v);
        }
    });
}

fn block_live_out(
    blk: &Block,
    live_in: &[BTreeSet<Val>],
    phi_defs: &[BTreeSet<Val>],
    phi_uses: &[(usize, Val)],
) -> BTreeSet<Val> {
    let mut out = BTreeSet::new();
    for succ in blk.term.succs() {
        for &v in &live_in[succ.0] {
            if !phi_defs[succ.0].contains(&v) {
                out.insert(v);
            }
        }
    }
    for &(_, v) in phi_uses {
        out.insert(v);
    }
    out
}

fn block_live_in(
    uses: &BTreeSet<Val>,
    defs: &BTreeSet<Val>,
    phi_defs: &BTreeSet<Val>,
    live_out: &BTreeSet<Val>,
) -> BTreeSet<Val> {
    let mut lin = uses.clone();
    for &v in live_out {
        if !defs.contains(&v) {
            lin.insert(v);
        }
    }
    for &v in phi_defs {
        lin.insert(v);
    }
    lin
}

fn is_full_barrier(op: &Op) -> bool {
    matches!(
        op,
        Op::Barrier { .. }
            | Op::ExecSaveAnd(_)
            | Op::ExecSet(_)
            | Op::ExecOr(_)
            | Op::ExecMaskOff(_)
            | Op::ExecRead
            | Op::ExecWqm
            | Op::Exp { .. }
            | Op::SetM0(_)
            | Op::RowStore { .. }
            | Op::RowLoad { .. }
    )
}

fn is_mem_load(op: &Op) -> bool {
    op.is_load() || matches!(op, Op::ImageSample { .. })
}

fn is_mem_effect(op: &Op) -> bool {
    op.has_side_effects() && !is_full_barrier(op)
}

fn is_alias_op(op: &Op) -> bool {
    matches!(op, Op::Extract(_, _))
}

fn is_materialized_on_use(inst: &Inst, values: &[ValInfo]) -> bool {
    matches!(inst.op, Op::Const(_) | Op::Undef)
        && inst
            .dst
            .is_none_or(|d| values[d.0 as usize].bank != Bank::Vgpr)
}

fn op_timing(inst: &Inst, values: &[ValInfo]) -> (u32, u32) {
    let bank = inst.dst.map(|d| values[d.0 as usize].bank);
    match &inst.op {
        Op::Const(_)
        | Op::Undef
        | Op::UserSgpr { .. }
        | Op::SysSgpr(_)
        | Op::SysVgpr(_)
        | Op::WorkgroupId(_)
        | Op::LocalIdPacked
        | Op::Extract(_, _)
        | Op::Combine(_) => (0, 0),
        Op::Load(from) => match from.at {
            Addr::Scalar { .. } => (27, 2),
            Addr::Shared { .. } => (20, 2),
            Addr::Buffer { .. } | Addr::Global { .. } | Addr::Scratch { .. } => (75, 2),
        },
        Op::BufferLoadFormat { .. } | Op::ImageLoad { .. } | Op::ImageSample { .. } => (75, 2),
        Op::Wmma { .. } => (16, 16),
        Op::Un(
            UnOp::Rcp | UnOp::Rsq | UnOp::Sqrt | UnOp::Exp2 | UnOp::Log2 | UnOp::Sin | UnOp::Cos,
            _,
        ) => (10, 4),
        Op::Bin(BinOp::Mul | BinOp::MulHiU | BinOp::MulHiI, _, _) if bank == Some(Bank::Vgpr) => {
            (8, 4)
        }
        Op::Bin(BinOp::Mul, _, _) => (3, 2),
        Op::Store(to, _) => match to.at {
            Addr::Shared { .. } => (1, 2),
            _ => (1, 6),
        },
        Op::BufferStoreFormat { .. } | Op::ImageStore { .. } => (1, 6),
        Op::DsAtomic { .. } => (1, 2),
        _ if bank == Some(Bank::Vgpr) => (5, 1),
        _ => (2, 1),
    }
}

struct Dag {
    succs: Vec<Vec<Edge>>,
    nodes: Vec<NodeInfo>,
    reg_reads: Vec<Vec<Val>>,
    on_use_deps: Vec<Vec<usize>>,
}

fn add_edge(succs: &mut [Vec<Edge>], nodes: &mut [NodeInfo], from: usize, to: usize, lat: u32) {
    if from >= to {
        return;
    }
    if let Some(e) = succs[from].iter_mut().find(|e| e.to == to) {
        e.lat = e.lat.max(lat);
    } else {
        succs[from].push(Edge { to, lat });
        nodes[to].in_deg += 1;
    }
}

fn build_dag(blk: &Block, values: &[ValInfo]) -> Dag {
    let n = blk.insts.len();
    let mut succs: Vec<Vec<Edge>> = vec![Vec::new(); n];
    let mut nodes: Vec<NodeInfo> = Vec::with_capacity(n);
    let mut reg_reads: Vec<Vec<Val>> = Vec::with_capacity(n);
    let mut on_use_deps: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut def_at: Vec<Option<usize>> = vec![None; values.len()];
    let mut scc_uses: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut term_reads: BTreeSet<Val> = BTreeSet::new();
    blk.term.visit_uses(|v| {
        term_reads.insert(v);
    });

    for (i, inst) in blk.insts.iter().enumerate() {
        let (lat, issue) = op_timing(inst, values);
        let on_use = is_materialized_on_use(inst, values);
        let def_regs = if on_use || is_alias_op(&inst.op) {
            [0, 0]
        } else {
            inst.dst.map_or([0, 0], |d| reg_cost(values, d))
        };
        nodes.push(NodeInfo {
            def_regs,
            issue,
            lat,
            height: 0,
            ready_at: 0,
            in_deg: 0,
            on_use,
        });
        if let Some(d) = inst.dst {
            def_at[d.0 as usize] = Some(i);
        }
        let mut reads = Vec::new();
        inst.op.visit_uses(|v| {
            let root = resolve_alias(blk, &def_at, v);
            let skip = def_at[root.0 as usize].is_some_and(|d| nodes[d].on_use);
            if !skip && reg_file(values, root).is_some() && !reads.contains(&root) {
                reads.push(root);
            }
        });
        reg_reads.push(if is_alias_op(&inst.op) {
            Vec::new()
        } else {
            reads
        });
    }

    add_data_edges(
        blk,
        values,
        &def_at,
        &mut succs,
        &mut nodes,
        &mut on_use_deps,
        &mut scc_uses,
    );
    add_mem_edges(blk, &mut succs, &mut nodes);
    add_scc_edges(blk, values, &scc_uses, &mut succs, &mut nodes);

    for i in (0..n).rev() {
        let mut h = 0u32;
        if let Some(d) = blk.insts[i].dst
            && term_reads.contains(&d)
        {
            h = if values[d.0 as usize].bank == Bank::Scc {
                BRANCH_SCC_LATENCY
            } else {
                nodes[i].lat
            };
        }
        for e in &succs[i] {
            h = h.max(e.lat + nodes[e.to].height);
        }
        nodes[i].height = h;
    }

    Dag {
        succs,
        nodes,
        reg_reads,
        on_use_deps,
    }
}

fn resolve_alias(blk: &Block, def_at: &[Option<usize>], mut v: Val) -> Val {
    while let Some(d) = def_at[v.0 as usize] {
        if let Op::Extract(whole, _) = blk.insts[d].op {
            v = whole;
        } else {
            break;
        }
    }
    v
}

fn add_data_edges(
    blk: &Block,
    values: &[ValInfo],
    def_at: &[Option<usize>],
    succs: &mut [Vec<Edge>],
    nodes: &mut [NodeInfo],
    on_use_deps: &mut [Vec<usize>],
    scc_uses: &mut [Vec<usize>],
) {
    for (i, inst) in blk.insts.iter().enumerate() {
        if nodes[i].on_use {
            continue;
        }
        inst.op.visit_uses(|v| {
            let Some(def) = def_at[v.0 as usize] else {
                return;
            };
            if nodes[def].on_use {
                if !on_use_deps[i].contains(&def) {
                    on_use_deps[i].push(def);
                }
                return;
            }
            let lat = nodes[def].lat;
            add_edge(succs, nodes, def, i, lat);
            if values[v.0 as usize].bank == Bank::Scc {
                scc_uses[def].push(i);
            }
        });
    }
}

fn add_mem_edges(blk: &Block, succs: &mut [Vec<Edge>], nodes: &mut [NodeInfo]) {
    let mut last_barrier: Option<usize> = None;
    let mut since_barrier: Vec<usize> = Vec::new();
    let mut last_effect: Option<usize> = None;
    let mut loads_since_effect: Vec<usize> = Vec::new();

    for (i, inst) in blk.insts.iter().enumerate() {
        if nodes[i].on_use {
            continue;
        }
        if let Some(b) = last_barrier {
            add_edge(succs, nodes, b, i, 0);
        }
        if is_full_barrier(&inst.op) {
            for prev in since_barrier.drain(..) {
                add_edge(succs, nodes, prev, i, 0);
            }
            loads_since_effect.clear();
            last_effect = None;
            last_barrier = Some(i);
            continue;
        }
        if is_mem_effect(&inst.op) {
            if let Some(e) = last_effect {
                add_edge(succs, nodes, e, i, 0);
            }
            for l in loads_since_effect.drain(..) {
                add_edge(succs, nodes, l, i, 0);
            }
            last_effect = Some(i);
        } else if is_mem_load(&inst.op) {
            if let Some(e) = last_effect {
                add_edge(succs, nodes, e, i, 0);
            }
            loads_since_effect.push(i);
        }
        since_barrier.push(i);
    }
}

fn add_scc_edges(
    blk: &Block,
    values: &[ValInfo],
    scc_uses: &[Vec<usize>],
    succs: &mut [Vec<Edge>],
    nodes: &mut [NodeInfo],
) {
    let mut prev_writers: Vec<usize> = Vec::new();
    let mut last_scc_def: Option<usize> = None;
    for (i, inst) in blk.insts.iter().enumerate() {
        let dst_bank = inst.dst.map(|d| values[d.0 as usize].bank);
        let defs_scc = dst_bank == Some(Bank::Scc);
        let writes_scc = defs_scc || crate::gfx12::clobbers_scc(&inst.op, dst_bank);
        if !writes_scc {
            continue;
        }
        if let Some(prev) = last_scc_def {
            link_scc_users(prev, i, &scc_uses[prev], succs, nodes);
        }
        if defs_scc {
            for w in prev_writers.drain(..) {
                add_edge(succs, nodes, w, i, 0);
            }
            last_scc_def = Some(i);
        }
        prev_writers.push(i);
    }
}

fn link_scc_users(
    prev: usize,
    writer: usize,
    uses: &[usize],
    succs: &mut [Vec<Edge>],
    nodes: &mut [NodeInfo],
) {
    if uses.is_empty() {
        add_edge(succs, nodes, prev, writer, 0);
        return;
    }
    for &u in uses {
        if u < writer {
            add_edge(succs, nodes, u, writer, 0);
        }
    }
}

struct Pressure {
    cur: [i32; 2],
    target: [i32; 2],
}

fn schedule_block(blk: &mut Block, values: &[ValInfo], live_out: &BTreeSet<Val>, most: [i32; 2]) {
    let n = blk.insts.len();
    let mut dag = build_dag(blk, values);

    let mut rem_uses: Vec<u32> = vec![0; values.len()];
    let mut def_in_block: Vec<bool> = vec![false; values.len()];
    for inst in &blk.insts {
        if let Some(d) = inst.dst
            && reg_file(values, d).is_some()
        {
            def_in_block[d.0 as usize] = true;
        }
    }
    for reads in &dag.reg_reads {
        for &v in reads {
            rem_uses[v.0 as usize] += 1;
        }
    }
    for &v in live_out {
        rem_uses[v.0 as usize] += 1;
    }

    let mut cur = [0i32; 2];
    for (vi, &cnt) in rem_uses.iter().enumerate() {
        if cnt > 0
            && !def_in_block[vi]
            && let Some(f) = reg_file(values, Val(vi as u32))
        {
            cur[f] += i32::from(values[vi].width);
        }
    }
    let mut pressure = Pressure {
        cur,
        target: [
            (cur[0] + SGPR_HEADROOM)
                .clamp(SGPR_BASE_TARGET, SGPR_MAX_TARGET)
                .min(most[0]),
            (cur[1] + VGPR_HEADROOM)
                .clamp(VGPR_BASE_TARGET, VGPR_MAX_TARGET)
                .min(most[1]),
        ],
    };

    let mut ready: Vec<usize> = (0..n)
        .filter(|&i| !dag.nodes[i].on_use && dag.nodes[i].in_deg == 0)
        .collect();
    let mut emitted_on_use = vec![false; n];
    let mut order: Vec<usize> = Vec::with_capacity(n);
    let mut cycle: u32 = 0;

    while !ready.is_empty() {
        let best_pos = pick_best(&ready, &dag, values, &rem_uses, &pressure, cycle);
        let i = ready.swap_remove(best_pos);
        for &c in &dag.on_use_deps[i] {
            if !emitted_on_use[c] {
                emitted_on_use[c] = true;
                order.push(c);
            }
        }
        order.push(i);

        let info = dag.nodes[i];
        cycle = cycle.max(info.ready_at).saturating_add(info.issue);

        for &v in &dag.reg_reads[i] {
            let slot = &mut rem_uses[v.0 as usize];
            *slot = slot.saturating_sub(1);
            if *slot == 0
                && let Some(f) = reg_file(values, v)
            {
                pressure.cur[f] -= i32::from(values[v.0 as usize].width);
            }
        }
        if !is_alias_op(&blk.insts[i].op)
            && let Some(d) = blk.insts[i].dst
            && let Some(f) = reg_file(values, d)
            && rem_uses[d.0 as usize] > 0
        {
            pressure.cur[f] += i32::from(values[d.0 as usize].width);
        }

        let finish = cycle;
        for &e in &dag.succs[i] {
            let need = finish.saturating_sub(info.issue).saturating_add(e.lat);
            let dst = &mut dag.nodes[e.to];
            dst.ready_at = dst.ready_at.max(need);
            dst.in_deg -= 1;
            if dst.in_deg == 0 {
                ready.push(e.to);
            }
        }
    }

    for (i, node) in dag.nodes.iter().enumerate() {
        if node.on_use && !emitted_on_use[i] {
            order.push(i);
        }
    }

    let mut taken: Vec<Option<Inst>> = blk.insts.drain(..).map(Some).collect();
    for i in order {
        if let Some(inst) = taken[i].take() {
            blk.insts.push(inst);
        }
    }
}

fn reg_delta(
    i: usize,
    dag: &Dag,
    values: &[ValInfo],
    rem_uses: &[u32],
    def_regs: [i32; 2],
) -> [i32; 2] {
    let mut freed = [0i32; 2];
    for &v in &dag.reg_reads[i] {
        if rem_uses[v.0 as usize] == 1
            && let Some(f) = reg_file(values, v)
        {
            freed[f] += i32::from(values[v.0 as usize].width);
        }
    }
    [def_regs[0] - freed[0], def_regs[1] - freed[1]]
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Score {
    sgpr_pressure: u8,
    vgpr_pressure: u8,
    stall: u32,
    neg_height: u32,
    delta: i32,
    index: usize,
}

fn file_pressure(cur: i32, target: i32, delta: i32) -> u8 {
    if cur >= target {
        if delta < 0 {
            0
        } else if delta == 0 {
            1
        } else {
            2
        }
    } else if cur + delta > target {
        1
    } else {
        0
    }
}

fn pick_best(
    ready: &[usize],
    dag: &Dag,
    values: &[ValInfo],
    rem_uses: &[u32],
    pressure: &Pressure,
    cycle: u32,
) -> usize {
    let mut best_pos = 0;
    let mut best_score = score_of(ready[0], dag, values, rem_uses, pressure, cycle);
    for (pos, &i) in ready.iter().enumerate().skip(1) {
        let s = score_of(i, dag, values, rem_uses, pressure, cycle);
        if s < best_score {
            best_score = s;
            best_pos = pos;
        }
    }
    best_pos
}

fn score_of(
    i: usize,
    dag: &Dag,
    values: &[ValInfo],
    rem_uses: &[u32],
    pressure: &Pressure,
    cycle: u32,
) -> Score {
    let info = dag.nodes[i];
    let delta = reg_delta(i, dag, values, rem_uses, info.def_regs);
    let stall = info.ready_at.saturating_sub(cycle);
    Score {
        sgpr_pressure: file_pressure(pressure.cur[0], pressure.target[0], delta[0]),
        vgpr_pressure: file_pressure(pressure.cur[1], pressure.target[1], delta[1]),
        stall,
        neg_height: u32::MAX - info.height,
        delta: delta[1] + delta[0],
        index: i,
    }
}
