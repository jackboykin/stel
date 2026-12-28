use alloc::vec;
use alloc::vec::Vec;

use crate::ir::{
    Bank, Block, BlockId, Function, Inst, Lane, Op, Part, PhysLoc, Term, Val, ValInfo,
};
use crate::record::CompileError;
use crate::regalloc::Flow;

#[derive(Default)]
pub(crate) struct Spiller {
    /// The values spilling made, each alive for one use.
    unspillable: Vec<bool>,
    tails: Vec<Tail>,
    /// The first row of scalar slots and how many are taken. A slot is a
    /// lane of a row.
    slots: Option<(u8, u32)>,
}

enum Home {
    Recipe(Op),
    Slots(u32),
}

/// What a block's lanes do last, for the joins they go to: reload into the
/// phis that kept a register, then move into the slots of the spilled ones.
/// The moves of an edge are one parallel copy between slots. They are kept
/// here and written again after each round, a slot at a time through one
/// register, so no round's order of spilling leaves every reload of an edge
/// alive at once.
#[derive(Default)]
struct Tail {
    /// Where the block's own instructions end and these begin.
    at: usize,
    loads: Vec<(Val, i32)>,
    moves: Vec<Move>,
}

#[derive(Clone, Copy)]
struct Move {
    slot: i32,
    width: u8,
    src: Src,
}

#[derive(Clone, Copy)]
struct PhiIncomingSite {
    block: usize,
    phi: usize,
    incoming: usize,
    pred: BlockId,
}

#[derive(Clone, Copy, PartialEq)]
enum Src {
    Val(Val),
    Slot(i32),
    Const(u32),
}

impl Spiller {
    /// Takes values out of `bank`'s registers until at most `target` are live
    /// at once, or, if that already holds, the best single candidate, to
    /// relieve fragmentation. Returns whether any value left.
    pub(crate) fn spill(
        &mut self,
        func: &mut Function,
        bank: Bank,
        target: u32,
    ) -> Result<bool, CompileError> {
        self.unspillable.resize(func.values.len(), false);
        let victims = pick_victims(func, bank == Bank::Vgpr, target, &self.unspillable);
        if victims.is_empty() {
            return Ok(false);
        }
        for (blk, tail) in func.blocks.iter_mut().zip(&self.tails) {
            blk.insts.truncate(tail.at);
        }
        for v in victims {
            self.spill_one(func, v)?;
        }
        self.tails.resize_with(func.blocks.len(), Tail::default);
        for (bi, tail) in self.tails.iter_mut().enumerate() {
            tail.at = func.blocks[bi].insts.len();
            let mut out = Vec::new();
            tail.emit(func, &mut out, &mut self.unspillable);
            func.blocks[bi].insts.extend(out);
        }
        Ok(true)
    }

    fn tail(&mut self, blk: BlockId) -> &mut Tail {
        if self.tails.len() <= blk.0 {
            self.tails.resize_with(blk.0 + 1, Tail::default);
        }
        &mut self.tails[blk.0]
    }

    fn resource(&mut self, v: Val, src: Src) {
        let moves = self.tails.iter_mut().flat_map(|t| &mut t.moves);
        moves
            .filter(|m| m.src == Src::Val(v))
            .for_each(|m| m.src = src);
    }
}

impl Tail {
    fn emit(&self, func: &mut Function, out: &mut Vec<Inst>, unspillable: &mut Vec<bool>) {
        for &(r, slot) in &self.loads {
            load_into(func, out, r, slot, unspillable);
        }
        let mut left: Vec<Move> = self.moves.clone();
        while !left.is_empty() {
            let read = |slot: i32| left.iter().any(|m| m.src == Src::Slot(slot));
            let Some(free) = left.iter().position(|m| !read(m.slot)) else {
                // Every slot left is read by another move: a cycle. One slot
                // waits in a register for the move that reads it.
                let Move { slot, width, .. } = left[0];
                let held = emit_scratch_load(func, out, slot, width, unspillable);
                let reads = left.iter_mut().filter(|m| m.src == Src::Slot(slot));
                reads.for_each(|m| m.src = Src::Val(held));
                continue;
            };
            let Move { slot, width, src } = left.remove(free);
            let data = match src {
                Src::Val(v) => v,
                Src::Slot(from) => emit_scratch_load(func, out, from, width, unspillable),
                Src::Const(c) => {
                    let r = func.new_val(ValInfo::V1);
                    unspillable.push(true);
                    let op = Op::Const(c);
                    out.push(Inst { dst: Some(r), op });
                    r
                }
            };
            emit_scratch_store(func, out, data, slot, width, unspillable);
        }
    }
}

fn slot(first_row: u8, lanes: u32, n: u32) -> (u8, Lane) {
    (first_row + (n / lanes) as u8, Lane::Imm((n % lanes) as u8))
}

pub(crate) fn vgpr_limit(func: &Function) -> u32 {
    u32::from((func.regs.vgprs.saturating_sub(func.rows.into())).saturating_sub(2))
}

struct Stats {
    uses: Vec<u32>,
    remade: Vec<bool>,
    eligible: Vec<bool>,
}

fn made(func: &Function) -> Vec<Option<&Op>> {
    let mut made = vec![None; func.values.len()];
    for inst in func.blocks.iter().flat_map(|b| &b.insts) {
        if let Some(d) = inst.dst {
            made[d.0 as usize] = Some(&inst.op);
        }
    }
    made
}

/// What makes `v` again wherever it is read, if anything does. A raw
/// attribute has no other home: it lies in lanes that may not run, where a
/// store to scratch would not take it.
fn recipe(made: &[Option<&Op>], v: Val) -> Option<Op> {
    let load = |v: Val| match made[v.0 as usize] {
        Some(
            op @ Op::SLoad {
                coherent: false, ..
            },
        ) => Some(op.clone()),
        _ => None,
    };
    match *made[v.0 as usize]? {
        Op::Const(c) => Some(Op::Const(c)),
        ref op @ (Op::LdsParamLoad { .. } | Op::LdsParamRaw { .. }) => Some(op.clone()),
        Op::Extract(whole, i) => dword(&load(whole)?, i),
        _ => load(v),
    }
}

fn dword(load: &Op, i: u8) -> Option<Op> {
    match *load {
        Op::SLoad {
            base,
            soffset,
            offset,
            width,
            part: Part::Dwords,
            coherent,
        } if i < width && offset + 4 * i32::from(i) < 1 << 23 => Some(Op::SLoad {
            base,
            soffset,
            offset: offset + 4 * i32::from(i),
            width: 1,
            part: Part::Dwords,
            coherent,
        }),
        _ => None,
    }
}

fn collect_stats(func: &Function, flow: &Flow<'_>, unspillable: &[bool]) -> Stats {
    let n = func.values.len();
    let mut uses = vec![0u32; n];
    let mut is_undef = vec![false; n];
    let made = made(func);
    for blk in &func.blocks {
        for phi in &blk.phis {
            for &(_, v) in &phi.incoming {
                uses[v.0 as usize] = uses[v.0 as usize].saturating_add(1);
            }
        }
        for inst in &blk.insts {
            inst.op
                .visit_uses(|u| uses[u.0 as usize] = uses[u.0 as usize].saturating_add(1));
            if let (Some(d), Op::Undef) = (inst.dst, &inst.op) {
                is_undef[d.0 as usize] = true;
            }
        }
        blk.term
            .visit_uses(|u| uses[u.0 as usize] = uses[u.0 as usize].saturating_add(1));
    }
    let eligible = (0..n)
        .map(|v| {
            let kept_fixed = matches!(flow.fixed[v], Some(PhysLoc::Sgpr(r)) if r < 32 && (func.kept_sgprs >> r) & 1 != 0);
            let leaves = match func.values[v].bank {
                Bank::Vgpr => !is_undef[v] && flow.fixed[v].is_none(),
                Bank::Sgpr => !is_undef[v] && !kept_fixed,
                Bank::Vcc | Bank::Scc => false,
            };
            leaves && !unspillable[v]
        })
        .collect();
    Stats {
        uses,
        remade: (0..n)
            .map(|v| recipe(&made, Val(v as u32)).is_some())
            .collect(),
        eligible,
    }
}

fn pick_victims(func: &Function, vector: bool, target: u32, unspillable: &[bool]) -> Vec<Val> {
    let flow = Flow::new(func);
    let mut stats = collect_stats(func, &flow, unspillable);
    let held = |v: usize| flow.vgprs.has(v) == vector && func.values[v].bank != Bank::Scc;
    (0..func.values.len()).for_each(|v| stats.eligible[v] &= held(v));
    let n = func.values.len();
    let mut all_hits = vec![0u32; n];
    let mut over_hits = vec![0u32; n];
    let mut sites: Vec<(u32, Vec<u32>)> = Vec::new();
    for bi in 0..func.blocks.len() {
        flow.walk(bi, |d, live, at_inst| {
            if !at_inst {
                return;
            }
            let d_idx = d.0 as usize;
            let mut total = if held(d_idx) {
                u32::from(func.values[d_idx].width)
            } else {
                0
            };
            for v in live.ones().filter(|&v| held(v)) {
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
        let bonus = if stats.remade[v] { 4 } else { 1 };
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

impl Spiller {
    fn spill_one(&mut self, func: &mut Function, v: Val) -> Result<(), CompileError> {
        let Some(def) = find_def(func, v) else {
            return Ok(());
        };
        let width = func.values[v.0 as usize].width;
        if let Some(op) = recipe(&made(func), v) {
            self.reread(func, v, &Home::Recipe(op));
            return Ok(());
        }
        if func.info(v).bank != Bank::Vgpr {
            self.unspillable[v.0 as usize] = true;
            let first = self.slots(func, width)?;
            self.reread(func, v, &Home::Slots(first));
            let mut stores = Vec::new();
            for k in 0..width {
                let data = if width == 1 {
                    v
                } else {
                    let part = func.new_val(ValInfo::S1);
                    self.unspillable.push(true);
                    let op = Op::Extract(v, k);
                    stores.push(Inst {
                        dst: Some(part),
                        op,
                    });
                    part
                };
                let (row, lane) = self.slot(func, first + u32::from(k));
                let op = Op::RowStore { row, lane, data };
                stores.push(Inst { dst: None, op });
            }
            let (blk, at) = match find_def(func, v) {
                Some(DefSite::Inst { blk, idx }) => (blk, idx + 1),
                Some(DefSite::Phi { blk, .. }) => (blk, 0),
                None => return Ok(()),
            };
            func.blocks[blk].insts.splice(at..at, stores);
            return Ok(());
        }
        let slot = func.alloc_scratch(4 * u32::from(width))?;
        match def {
            DefSite::Inst { blk, idx } => {
                self.rewrite_uses_with_reload(func, v, slot, width, None);
                let mut stores = Vec::new();
                emit_scratch_store(func, &mut stores, v, slot, width, &mut self.unspillable);
                let at = func.blocks[blk]
                    .insts
                    .iter()
                    .position(|i| i.dst == Some(v))
                    .unwrap_or(idx);
                func.blocks[blk].insts.splice(at + 1..at + 1, stores);
            }
            DefSite::Phi { blk, idx } => {
                self.rewrite_uses_with_reload(func, v, slot, width, Some((blk, idx)));
                let phi = func.blocks[blk].phis.remove(idx);
                let def_blk = BlockId(blk);
                for (pred, incoming_val) in phi.incoming {
                    if incoming_val == v || is_undef_val(func, incoming_val) {
                        continue;
                    }
                    let loads = &mut self.tail(pred).loads;
                    let src = match loads.iter().position(|l| l.0 == incoming_val) {
                        Some(at) => Src::Slot(loads.remove(at).1),
                        None => Src::Val(incoming_val),
                    };
                    let target = self.store_block_for_edge(func, pred, def_blk);
                    self.tail(target).moves.push(Move { slot, width, src });
                }
            }
        }
        Ok(())
    }

    fn slots(&mut self, func: &mut Function, width: u8) -> Result<u32, CompileError> {
        let (first, taken) = self.slots.unwrap_or((func.rows, 0));
        let end = taken + u32::from(width);
        let rows = u32::from(first) + end.div_ceil(func.wave.lanes());
        func.rows = u8::try_from(rows)
            .map_err(|_| CompileError::new("more scalars out of registers than rows hold"))?;
        self.slots = Some((first, end));
        Ok(taken)
    }

    fn slot(&self, func: &Function, n: u32) -> (u8, Lane) {
        let (first, _) = self.slots.unwrap_or_default();
        slot(first, func.wave.lanes(), n)
    }

    /// Brings `v` from its home before each read of it. What is brought may
    /// itself leave again as later values spill.
    fn reread(&mut self, func: &mut Function, v: Val, home: &Home) {
        let info = func.info(v);
        let settled = matches!(home, Home::Recipe(_));
        if let Home::Recipe(op) = home {
            // Remaking `op` at distant uses can stretch its operands' live ranges.
            op.visit_uses(|u| self.unspillable[u.0 as usize] = false);
        }
        if let Home::Recipe(Op::Const(c)) = *home {
            self.resource(v, Src::Const(c));
        }
        let (rows, lanes) = (self.slots.unwrap_or_default().0, func.wave.lanes());
        let unspillable = &mut self.unspillable;
        let mut again = |func: &mut Function, out: &mut Vec<Inst>, settled: bool| {
            let mut make = |func: &mut Function, info: ValInfo, settled: bool, op: Op| {
                let r = func.new_val(info);
                unspillable.push(settled);
                out.push(Inst { dst: Some(r), op });
                r
            };
            match *home {
                Home::Recipe(ref op) => make(func, info, settled, op.clone()),
                Home::Slots(first) => {
                    let mut load = |func: &mut Function, k: u8, settled: bool| {
                        let (row, lane) = slot(rows, lanes, first + u32::from(k));
                        let info = if info.width == 1 { info } else { ValInfo::S1 };
                        make(func, info, settled, Op::RowLoad { row, lane })
                    };
                    if info.width == 1 {
                        return load(func, 0, settled);
                    }
                    let parts = (0..info.width).map(|k| load(func, k, true)).collect();
                    make(func, info, settled, Op::Combine(parts))
                }
            }
        };
        let kept = matches!(home, Home::Slots(_));
        for bi in 0..func.blocks.len() {
            for pi in 0..func.blocks[bi].phis.len() {
                for ii in 0..func.blocks[bi].phis[pi].incoming.len() {
                    let (pred, x) = func.blocks[bi].phis[pi].incoming[ii];
                    if x == v {
                        let mut out = core::mem::take(&mut func.blocks[pred.0].insts);
                        let r = again(func, &mut out, true);
                        func.blocks[pred.0].insts = out;
                        func.blocks[bi].phis[pi].incoming[ii].1 = r;
                    }
                }
            }
        }
        for bi in 0..func.blocks.len() {
            let old = core::mem::take(&mut func.blocks[bi].insts);
            let mut out = Vec::with_capacity(old.len());
            for mut inst in old.into_iter().filter(|i| kept || i.dst != Some(v)) {
                if let Op::Extract(whole, k) = inst.op
                    && whole == v
                    && let Some(op) = match *home {
                        Home::Recipe(ref load) => dword(load, k),
                        Home::Slots(first) => {
                            let (row, lane) = slot(rows, lanes, first + u32::from(k));
                            Some(Op::RowLoad { row, lane })
                        }
                    }
                {
                    inst.op = op;
                    out.push(inst);
                    continue;
                }
                let mut reads = false;
                inst.op.visit_uses(|u| reads |= u == v);
                if reads {
                    let r = again(func, &mut out, settled);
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
                let r = again(func, &mut out, true);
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
        &mut self,
        func: &mut Function,
        v: Val,
        slot: i32,
        width: u8,
        skip_phi: Option<(usize, usize)>,
    ) {
        self.resource(v, Src::Slot(slot));
        let mut phi_uses: Vec<PhiIncomingSite> = Vec::new();
        for (bi, blk) in func.blocks.iter().enumerate() {
            for (pi, phi) in blk.phis.iter().enumerate() {
                if skip_phi == Some((bi, pi)) {
                    continue;
                }
                for (ii, &(pred, iv)) in phi.incoming.iter().enumerate() {
                    if iv == v {
                        phi_uses.push(PhiIncomingSite {
                            block: bi,
                            phi: pi,
                            incoming: ii,
                            pred,
                        });
                    }
                }
            }
        }
        for site in phi_uses {
            let r = func.new_val(ValInfo::vgpr(width));
            self.unspillable.push(true);
            self.tail(site.pred).loads.push((r, slot));
            func.blocks[site.block].phis[site.phi].incoming[site.incoming].1 = r;
        }
        let unspillable = &mut self.unspillable;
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
}

impl Spiller {
    /// Returns the block where a phi-spill store for `(pred -> def_blk)` belongs,
    /// splitting critical conditional-branch edges so stores only run on the edge
    /// taken. The reloads `pred` made for that edge go with it.
    fn store_block_for_edge(
        &mut self,
        func: &mut Function,
        pred: BlockId,
        def_blk: BlockId,
    ) -> BlockId {
        let succs = func.blocks[pred.0].term.succs();
        if succs.len() <= 1 || !succs.contains(&def_blk) {
            return pred;
        }
        let edge = BlockId(func.blocks.len());
        func.blocks.push(Block::new(edge));
        func.blocks[edge.0].term = Term::Branch(def_blk);
        for to in &mut func.blocks[pred.0].lanes {
            if *to == def_blk {
                *to = edge;
            }
        }
        if func.blocks[pred.0].lanes.contains(&edge) {
            func.blocks[edge.0].lanes.push(def_blk);
        }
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
        let mut across = Vec::new();
        for phi in &mut func.blocks[def_blk.0].phis {
            for (p, x) in &mut phi.incoming {
                if *p == pred {
                    *p = edge;
                    across.push(*x);
                }
            }
        }
        let loads = &mut self.tail(pred).loads;
        let moved = loads.extract_if(.., |l| across.contains(&l.0)).collect();
        self.tail(edge).loads = moved;
        edge
    }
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
    let r = func.new_val(ValInfo::vgpr(width));
    unspillable.push(true);
    load_into(func, out, r, slot, unspillable);
    r
}

fn load_into(
    func: &mut Function,
    out: &mut Vec<Inst>,
    whole: Val,
    slot: i32,
    unspillable: &mut Vec<bool>,
) {
    let width = func.values[whole.0 as usize].width;
    if width <= 4 {
        out.push(Inst {
            dst: Some(whole),
            op: Op::ScratchLoad {
                voff: None,
                offset: slot,
                width,
                part: Part::Dwords,
            },
        });
        return;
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
    out.push(Inst {
        dst: Some(whole),
        op: Op::Combine(parts),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::BinOp;
    use crate::{regalloc, regcheck};

    fn run_tail(moves: &[(i32, Src)]) -> (Vec<u32>, usize) {
        let mut func = Function::new(0, 0, 1);
        let kept = func.new_val(ValInfo::V1);
        let moves = moves.iter().map(|&(slot, src)| Move {
            slot,
            width: 1,
            src: if src == Src::Val(Val(0)) {
                Src::Val(kept)
            } else {
                src
            },
        });
        let tail = Tail {
            at: 0,
            loads: Vec::new(),
            moves: moves.collect(),
        };
        let mut out = Vec::new();
        tail.emit(&mut func, &mut out, &mut Vec::new());
        let mut slots: Vec<u32> = (0..8).map(|i| 4 * i).collect();
        let mut vals = vec![0u32; func.values.len()];
        vals[kept.0 as usize] = 99;
        let (mut live, mut peak) = (0usize, 0usize);
        for inst in &out {
            match inst.op {
                Op::ScratchLoad { offset, .. } => {
                    vals[inst.dst.unwrap().0 as usize] = slots[offset as usize / 4];
                    live += 1;
                }
                Op::Const(c) => {
                    vals[inst.dst.unwrap().0 as usize] = c;
                    live += 1;
                }
                Op::ScratchStore { data, offset, .. } => {
                    slots[offset as usize / 4] = vals[data.0 as usize];
                    live -= usize::from(data != kept);
                }
                ref op => panic!("unexpected {op:?}"),
            }
            peak = peak.max(live);
        }
        (slots, peak)
    }

    #[test]
    fn a_tail_moves_its_slots_as_one_parallel_copy_through_two_registers() {
        let (slots, peak) = run_tail(&[
            (0, Src::Slot(4)),
            (4, Src::Slot(8)),
            (8, Src::Slot(0)),
            (12, Src::Slot(0)),
            (16, Src::Slot(20)),
            (20, Src::Slot(16)),
            (24, Src::Const(7)),
            (28, Src::Val(Val(0))),
        ]);
        assert_eq!(slots, [4, 8, 0, 0, 20, 16, 7, 99]);
        assert!(peak <= 2, "{peak} registers at once");
    }

    #[test]
    fn scalar_loads_past_the_registers_are_made_again_where_read() {
        let mut func = Function::new(0, 2, 1);
        let b0 = func.new_block();
        let base = func.emit(b0, ValInfo::S2, Op::UserSgpr { idx: 0, width: 2 });
        let mut rows = Vec::new();
        for k in 0..40 {
            let load = Op::SLoad {
                base,
                soffset: None,
                offset: 16 * k,
                width: 4,
                part: Part::Dwords,
                coherent: false,
            };
            rows.push(func.emit(b0, ValInfo::sgpr(4), load));
        }
        let mut acc = func.emit(b0, ValInfo::S1, Op::Extract(rows[0], 0));
        for &row in &rows {
            let e = func.emit(b0, ValInfo::S1, Op::Extract(row, 3));
            acc = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Xor, acc, e));
        }
        func.blocks[b0.0].term = Term::EndPgm;

        assert!(regalloc::allocate(&func).is_err());
        let ra = regalloc::allocate_or_spill(&mut func).expect("loads are made again");
        assert_eq!(regcheck::check(&func, &ra), Ok(()));
        assert_eq!(func.scratch_bytes, 0);
    }

    #[test]
    fn scalars_past_the_registers_wait_in_the_lanes_of_rows() {
        let mut func = Function::new(0, 2, 1);
        let b0 = func.new_block();
        let seed = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
        let mut held = Vec::new();
        for k in 0..70 {
            let c = func.emit(b0, ValInfo::S1, Op::Const(k));
            let low = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Add, seed, c));
            let high = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Xor, seed, c));
            held.push(func.emit(b0, ValInfo::S2, Op::Combine(vec![low, high])));
        }
        let mut acc = seed;
        for &pair in &held {
            let e = func.emit(b0, ValInfo::S1, Op::Extract(pair, 1));
            acc = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Add, acc, e));
        }
        func.blocks[b0.0].term = Term::EndPgm;

        assert!(regalloc::allocate(&func).is_err());
        let ra = regalloc::allocate_or_spill(&mut func).expect("scalars take slots");
        assert_eq!(regcheck::check(&func, &ra), Ok(()));
        assert!(func.rows > 0);
        assert_eq!(func.scratch_bytes, 0);
    }

    #[test]
    fn raw_attributes_past_the_registers_are_loaded_again_not_stored() {
        let mut func = Function::new(0, 0, 1);
        let b0 = func.new_block();
        let i = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let raw = |func: &mut Function, n: u16| {
            let (attr, chan) = ((n / 4) as u8, (n % 4) as u8);
            func.emit(b0, ValInfo::V1, Op::LdsParamRaw { attr, chan })
        };
        let params: Vec<Val> = (0..300).map(|n| raw(&mut func, n)).collect();
        let mut acc = i;
        for &p in &params {
            let t = func.emit(b0, ValInfo::V1, Op::VInterpP10 { p, i });
            acc = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Xor, acc, t));
        }
        func.blocks[b0.0].term = Term::EndPgm;

        assert!(regalloc::allocate(&func).is_err());
        let ra = regalloc::allocate_or_spill(&mut func).expect("attributes load again");
        assert_eq!(regcheck::check(&func, &ra), Ok(()));
        assert_eq!(func.scratch_bytes, 0);
    }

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

    #[test]
    fn fixed_scalar_spills_to_row_slot_under_tight_cap() {
        let mut func = Function::new(0, 0, 1);
        func.regs.sgprs = 16;
        let b0 = func.new_block();
        let u0 = func.emit(b0, ValInfo::S2, Op::UserSgpr { idx: 0, width: 2 });
        let u1 = func.emit(b0, ValInfo::S2, Op::UserSgpr { idx: 2, width: 2 });
        let u2 = func.emit(b0, ValInfo::S2, Op::UserSgpr { idx: 4, width: 2 });
        let samp = func.emit(
            b0,
            ValInfo::sgpr(4),
            Op::SLoad {
                base: u2,
                soffset: None,
                offset: 0,
                width: 4,
                part: Part::Dwords,
                coherent: false,
            },
        );
        let img = func.emit(
            b0,
            ValInfo::sgpr(8),
            Op::SLoad {
                base: u2,
                soffset: None,
                offset: 16,
                width: 8,
                part: Part::Dwords,
                coherent: false,
            },
        );
        let i0 = func.emit(b0, ValInfo::S1, Op::Extract(img, 0));
        let s0 = func.emit(b0, ValInfo::S1, Op::Extract(samp, 0));
        let a = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Add, i0, s0));
        let u0_lo = func.emit(b0, ValInfo::S1, Op::Extract(u0, 0));
        let u1_lo = func.emit(b0, ValInfo::S1, Op::Extract(u1, 0));
        let b = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Add, a, u0_lo));
        func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Add, b, u1_lo));
        func.blocks[b0.0].term = Term::EndPgm;

        let ra = regalloc::allocate_or_spill(&mut func).expect("fixed scalars spill to rows");
        assert!(func.rows > 0);
        assert_eq!(regcheck::check(&func, &ra), Ok(()));
    }
}
