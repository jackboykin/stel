//! Structured control flow under the wave's exec mask.
//!
//! One rule covers every construct. Exec always holds exactly the lanes
//! whose own execution is at the current point of the linear program. Every
//! other live lane waits at one join ahead in layout: a merge, a continue
//! target, a loop's latch or exit, the next case, or the function's exit.
//!
//! - A split computes each region's lane mask up front; a switch instead tracks
//!   unclaimed lanes and claims each case's mask on entry.
//! - An arrival at a join that is not next in layout adds exec to that
//!   join's waiting mask and leaves exec empty; the program then goes to
//!   the next point where waiting lanes resume. Entering a join ORs its
//!   waiting mask into exec.
//! - Nothing is ever restored from a saved copy, so lanes that left through
//!   break, continue, return or kill never reappear before their join.
//! - A uniform split leaves exec alone and branches. An arrival is a plain
//!   branch when no lanes can be waiting between it and its join.
//! - Code is skipped when exec is empty, which is exactly what running it
//!   would have left behind.
//!
//! Because waiting lanes are inactive until their join, a vector register
//! keeps, per lane, the value written while that lane last ran. So vector
//! phis are logical: copies sit at the end of the block where the lanes of
//! that edge are exec, and the waiting lanes keep them. Scalar values are
//! shared by the whole wave, so scalar phis follow the linear branches, and
//! a scalar value that lanes leave a loop with at different iterations is
//! copied into a vector register on each exit edge.

use alloc::collections::BTreeSet;
use alloc::vec::Vec;
use alloc::{format, vec};

use super::{LowerCtx, LoweredVal, need_op, need_result, need_ty};
use crate::ir::{Bank, BinOp, BlockId, CmpOp, Op, Phi, Term, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::{SpvInst, SpvType};
use crate::spirv_defs as spv;
use crate::structure::{Body, End, If, Item, Loop, Merge, Switch, Target};

pub(super) struct Join {
    pub blk: BlockId,
    /// The block its edges reach logically: the join itself, or for a
    /// latch the loop header that the back edge carries lanes to.
    lblk: BlockId,
    label: Option<u32>,
    wait: usize,
    banked: bool,
    depth: usize,
    edges: Vec<(u32, BlockId)>,
    lin_edges: Vec<(u32, BlockId)>,
}

#[derive(Clone, Copy)]
pub(super) enum Frame {
    Sel(bool),
    Loop(usize),
}

#[derive(Clone, Copy, Default)]
pub(super) struct Ret {
    join: usize,
    slot: Option<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct LoopJoins {
    exit: usize,
    cont: usize,
    latch: usize,
}

type HeaderPhi = (Vec<Val>, Vec<[u32; 2]>);

#[derive(Clone, Copy)]
struct Flow {
    join: usize,
    adjacent: bool,
    fall: Option<(usize, bool)>,
}

impl LowerCtx<'_> {
    pub(super) fn place(&mut self, b: BlockId) {
        self.placed.push(b);
    }

    pub(super) fn leave(&mut self, from: BlockId, term: Term) {
        for to in term.succs() {
            self.add_ir_pred(to, from);
            self.lpred(to, from);
        }
        self.func.blocks[from.0].term = term;
    }

    fn link(&mut self, from: BlockId, to: BlockId) {
        self.func.blocks[from.0].term = Term::Branch(to);
        self.add_ir_pred(to, from);
    }

    fn link_execz(&mut self, from: BlockId, zero: BlockId, nonzero: BlockId) {
        self.func.blocks[from.0].term = Term::CondBranchExecZ {
            if_zero: zero,
            if_nonzero: nonzero,
        };
        self.add_ir_pred(zero, from);
        self.add_ir_pred(nonzero, from);
    }

    pub(super) fn lpred(&mut self, blk: BlockId, pred: BlockId) {
        let ps = self.lpreds.entry(blk).or_default();
        if !ps.contains(&pred) {
            ps.push(pred);
        }
    }

    fn open(&mut self, from: BlockId) -> BlockId {
        let b = self.func.new_block();
        self.lpred(b, from);
        b
    }

    pub(super) fn enter(&mut self, b: BlockId) {
        self.place(b);
        self.seal_block(b);
    }

    fn new_join(&mut self, label: Option<u32>, init_at: BlockId) -> usize {
        let blk = self.func.new_block();
        let wait = self.alloc_local_var(init_at, self.func.mask(), 1, Some(0));
        self.joins.push(Join {
            blk,
            lblk: blk,
            label,
            wait,
            banked: false,
            depth: self.frames.len(),
            edges: Vec::new(),
            lin_edges: Vec::new(),
        });
        self.joins.len() - 1
    }

    fn resume_point(&self) -> BlockId {
        self.resume.last().map_or(self.joins[0].blk, |r| r.0)
    }

    fn after(&self, flow: Flow) -> BlockId {
        if flow.adjacent {
            self.joins[flow.join].blk
        } else {
            self.resume_point()
        }
    }

    fn direct(&self, j: usize) -> bool {
        let depth = self.joins[j].depth;
        self.frames[depth.min(self.frames.len())..]
            .iter()
            .all(|f| match *f {
                Frame::Sel(d) => !d,
                Frame::Loop(id) => self.loop_quiet(id, j),
            })
    }

    fn loop_quiet(&self, id: usize, j: usize) -> bool {
        let Some(lj) = self.loop_joins.get(&id).copied() else {
            return true;
        };
        if j == lj.cont || j == lj.latch {
            return true;
        }
        let held = self.joins[lj.cont].banked || self.joins[lj.latch].banked;
        if j == lj.exit {
            return !held;
        }
        !held && !self.joins[lj.exit].banked && !self.analysis.div.split_exit.contains(&id)
    }

    fn arrive(
        &mut self,
        cur: BlockId,
        j: usize,
        from: Option<u32>,
        adjacent: bool,
    ) -> Result<(), CompileError> {
        let (jb, lb) = (self.joins[j].blk, self.joins[j].lblk);
        if let Some(f) = from {
            self.joins[j].edges.push((f, cur));
        }
        self.lpred(lb, cur);
        if adjacent || self.direct(j) {
            if let Some(f) = from {
                self.joins[j].lin_edges.push((f, cur));
            }
            self.link(cur, jb);
            return Ok(());
        }
        let a = self.func.new_block();
        self.link(cur, a);
        self.enter(a);
        self.bank(a, j);
        self.bank_log.push(j);
        let (r, absolute) = self
            .resume
            .last()
            .copied()
            .unwrap_or((self.joins[0].blk, false));
        if !absolute {
            let zero = self.emit_const_lanes(a, 0);
            self.func.emit_void(a, Op::ExecSet(zero));
        }
        self.link(a, r);
        Ok(())
    }

    fn bank(&mut self, blk: BlockId, j: usize) {
        let slot = self.joins[j].wait;
        let w = self.read_var(blk, slot, 0);
        let e = self.func.emit(blk, self.func.mask(), Op::ExecRead);
        let w2 = if self.consts.get(&w) == Some(&0) {
            e
        } else {
            self.func
                .emit(blk, self.func.mask(), Op::Bin(BinOp::Or, w, e))
        };
        self.write_var(blk, slot, 0, w2);
        self.joins[j].banked = true;
    }

    fn enter_join(&mut self, j: usize) -> Result<BlockId, CompileError> {
        let b = self.joins[j].blk;
        self.enter(b);
        if self.joins[j].banked {
            let w = self.read_var(b, self.joins[j].wait, 0);
            self.func.emit_void(b, Op::ExecOr(w));
        }
        if let Some(l) = self.joins[j].label {
            let (edges, lin) = (self.joins[j].edges.clone(), self.joins[j].lin_edges.clone());
            self.resolve_phis(l, b, &edges, &lin)?;
        }
        Ok(b)
    }

    /// When lanes may have left the construct begun at `log_mark`, whose own
    /// joins are numbered from `outside` up, skip the rest of `flow`'s body
    /// if none remain.
    fn skip_if_empty(
        &mut self,
        b: BlockId,
        log_mark: usize,
        outside: usize,
        flow: Flow,
    ) -> BlockId {
        if !self.bank_log[log_mark..].iter().any(|&j| j < outside) {
            return b;
        }
        let next = self.open(b);
        let after = self.after(flow);
        self.link_execz(b, after, next);
        self.enter(next);
        next
    }

    pub(super) fn lower_body_after(&mut self, entry: BlockId) -> Result<(), CompileError> {
        if self.placed.is_empty() {
            self.layout_base = self.func.blocks.len();
        }
        let first = self.open(entry);
        self.link(entry, first);
        self.lower_body_top(first)?;
        Ok(())
    }

    pub(super) fn finish_layout(&mut self) {
        for (&to, from) in &self.lpreds {
            for from in from {
                self.func.blocks[from.0].lanes.push(to);
            }
        }
        let n = self.func.blocks.len();
        let mut placed = vec![false; n];
        let mut order: Vec<BlockId> = (0..self.layout_base.min(n)).map(BlockId).collect();
        for b in &order {
            placed[b.0] = true;
        }
        for &b in &self.placed {
            if !placed[b.0] {
                placed[b.0] = true;
                order.push(b);
            }
        }
        order.extend((0..n).filter(|&i| !placed[i]).map(BlockId));
        self.func.reorder_blocks(&order);
    }

    fn lower_body_top(&mut self, first: BlockId) -> Result<BlockId, CompileError> {
        let tree = self.analysis.tree(self.spv_fn.id)?;
        let exit = self.new_join(None, first);
        self.exit_blk = self.joins[exit].blk;
        self.func.blocks[self.exit_blk.0].term = Term::EndPgm;
        self.enter(first);
        let flow = Flow {
            join: exit,
            adjacent: true,
            fall: None,
        };
        self.body(&tree, first, flow)?;
        self.enter_join(exit)
    }

    fn body(&mut self, b: &Body, mut cur: BlockId, flow: Flow) -> Result<(), CompileError> {
        let base = self.frames.len();
        for item in &b.items {
            let next = match item {
                Item::Block(l) => Some(self.block(cur, *l, flow)?),
                Item::If(i) => self.lower_if(cur, i, flow)?,
                Item::Loop(lp) => self.lower_loop(cur, lp, flow)?,
                Item::Switch(s) => self.lower_switch(cur, s, flow)?,
                Item::CondJump {
                    from,
                    cond,
                    when,
                    to,
                } => Some(self.cond_jump(cur, *from, *cond, *when, *to, flow)?),
            };
            match next {
                Some(n) => cur = n,
                None => {
                    self.frames.truncate(base);
                    return Ok(());
                }
            }
        }
        let fall_adj = |j: usize| flow.fall.is_some_and(|(f, a)| a && f == j);
        match b.end {
            End::Flow { from } => {
                self.arrive(cur, flow.join, Some(from), flow.adjacent)?;
            }
            End::Jump { from, to } => {
                let j = self.target(to, flow)?;
                let adj = (flow.adjacent && j == flow.join) || fall_adj(j);
                self.arrive(cur, j, Some(from), adj)?;
            }
            End::Return { from } => {
                let Ret { join, slot } = self.ret;
                if let Some(slot) = slot {
                    self.returned(cur, from, slot)?;
                }
                let adj = flow.adjacent && flow.join == join;
                self.arrive(cur, join, Some(from), adj)?;
            }
            End::Kill { .. } => {
                let zero = self.emit_const_lanes(cur, 0);
                self.func.emit_void(cur, Op::ExecSet(zero));
                self.bank_log.push(0);
                let after = self.after(flow);
                self.link(cur, after);
            }
            End::Unreachable => {
                let zero = self.emit_const_lanes(cur, 0);
                self.func.emit_void(cur, Op::ExecSet(zero));
                let after = self.after(flow);
                self.link(cur, after);
            }
            End::Joined => {}
        }
        self.frames.truncate(base);
        Ok(())
    }

    fn target(&self, t: Target, flow: Flow) -> Result<usize, CompileError> {
        let lj = |id: usize| {
            self.loop_joins
                .get(&id)
                .copied()
                .ok_or_else(|| CompileError::new(format!("jump to unknown construct {id}")))
        };
        Ok(match t {
            Target::Break(id) => match self.switch_exits.get(&id) {
                Some(&j) => j,
                None => lj(id)?.exit,
            },
            Target::Continue(id) => lj(id)?.cont,
            Target::Back(id) => lj(id)?.latch,
            Target::Fall => flow
                .fall
                .map(|f| f.0)
                .ok_or_else(|| CompileError::new("case fallthrough outside a switch"))?,
            Target::Flow => flow.join,
        })
    }

    fn block(&mut self, cur: BlockId, l: u32, flow: Flow) -> Result<BlockId, CompileError> {
        let insts = self.analysis.insts(l)?;
        let mut cur = cur;
        let body_len = insts.len().saturating_sub(1);
        let resolved = self.phis_resolved[l as usize];
        for inst in &insts[..body_len] {
            match inst.opcode {
                spv::OPNOP
                | spv::OPLINE
                | spv::OPNOLINE
                | spv::OPVARIABLE
                | spv::OPSELECTIONMERGE
                | spv::OPLOOPMERGE => {}
                spv::OPPHI if resolved => {}
                spv::OPPHI => {
                    let res = need_result(inst, "OpPhi")?;
                    if inst.operands.len() != 2 {
                        return Err(CompileError::new(format!(
                            "OpPhi %{res} in %{l}, which is not a join, has several incoming values"
                        )));
                    }
                    let v = self.get_val(cur, need_op(&inst.operands, 0, "OpPhi")?)?;
                    self.set_val(res, v);
                }
                spv::OPFUNCTIONCALL => cur = self.call(cur, inst, flow)?,
                _ => cur = self.lower_inst(cur, inst)?,
            }
        }
        Ok(cur)
    }

    fn call(&mut self, cur: BlockId, inst: &SpvInst, flow: Flow) -> Result<BlockId, CompileError> {
        let f = need_op(&inst.operands, 0, "OpFunctionCall")?;
        let f = (self.spv.function(f))
            .ok_or_else(|| CompileError::new("a call of what is no function"))?;
        let tree = self.analysis.tree(f.id)?;
        for (p, &a) in f.params.iter().zip(&inst.operands[1..]) {
            let v = self.get_val(cur, a)?;
            self.set_val(p.id, v);
        }
        for b in &f.blocks {
            self.phis_resolved[b.label as usize] = false;
            for r in b.insts.iter().filter_map(|i| i.result) {
                self.vals[r as usize] = None;
            }
        }
        let rows = self.rows;
        self.register_function_vars(cur, f)?;
        let mark = self.bank_log.len();
        let outside = self.joins.len();
        let join = self.new_join(None, cur);
        let res = need_result(inst, "OpFunctionCall")?;
        let comps = self.spv.components(need_ty(inst, "OpFunctionCall")?)?;
        let info = ValInfo {
            bank: self.bank_of(res),
            width: 1,
        };
        let slot = self.alloc_local_var(cur, info, comps, None);
        let ret = Ret {
            join,
            slot: Some(slot),
        };
        let outer = core::mem::replace(&mut self.ret, ret);
        self.resume.push((self.joins[join].blk, false));
        let within = Flow {
            join,
            adjacent: true,
            fall: None,
        };
        self.body(&tree, cur, within)?;
        self.resume.pop();
        self.ret = outer;
        self.rows = rows;
        let b = self.enter_join(join)?;
        let vs = (0..comps).map(|c| self.read_var(b, slot, c)).collect();
        self.set_val(res, LoweredVal::from_components(vs));
        Ok(self.skip_if_empty(b, mark, outside, flow))
    }

    fn returned(&mut self, cur: BlockId, from: u32, slot: usize) -> Result<(), CompileError> {
        let Some(end) = self.analysis.insts(from)?.last() else {
            return Ok(());
        };
        if end.opcode != spv::OPRETURNVALUE {
            return Ok(());
        }
        let v = self.get_val(cur, need_op(&end.operands, 0, "OpReturnValue")?)?;
        for (c, v) in v.as_components()?.into_iter().enumerate() {
            self.write_var(cur, slot, c, v);
        }
        Ok(())
    }

    fn resolve_phis(
        &mut self,
        l: u32,
        at: BlockId,
        edges: &[(u32, BlockId)],
        lin: &[(u32, BlockId)],
    ) -> Result<(), CompileError> {
        self.phis_resolved[l as usize] = true;
        let insts = self.analysis.insts(l)?;
        for inst in insts.iter().filter(|i| i.opcode == spv::OPPHI) {
            let dsts = self.phi_dst(inst)?;
            self.phis(at, inst.operands.as_chunks::<2>().0, &dsts, edges, lin)?;
        }
        Ok(())
    }

    fn phi_dst(&mut self, inst: &SpvInst) -> Result<Vec<Val>, CompileError> {
        let res = need_result(inst, "OpPhi")?;
        let bank = self.bank_of(res);
        let n = self.spv.components(need_ty(inst, "OpPhi")?)?;
        let dsts: Vec<Val> = (0..n)
            .map(|_| self.func.new_val(ValInfo { bank, width: 1 }))
            .collect();
        self.set_val(res, LoweredVal::from_components(dsts.clone()));
        Ok(dsts)
    }

    fn phis(
        &mut self,
        at: BlockId,
        pairs: &[[u32; 2]],
        dsts: &[Val],
        edges: &[(u32, BlockId)],
        lin: &[(u32, BlockId)],
    ) -> Result<(), CompileError> {
        let Some(&first) = dsts.first() else {
            return Ok(());
        };
        let bank = self.func.info(first).bank;
        let via = if bank == Bank::Vgpr { edges } else { lin };
        let mut incoming = vec![Vec::new(); dsts.len()];
        for &[val, pred] in pairs {
            if bank != Bank::Vgpr
                && edges.iter().filter(|e| e.0 == pred).count()
                    != via.iter().filter(|e| e.0 == pred).count()
            {
                return Err(CompileError::new(format!(
                    "uniform phi %{first:?} reached from %{pred} by lanes that diverged"
                )));
            }
            // A value comes to its phi's bank where its lanes arrive, not
            // where the wave's branches do: by then the lanes' copies for
            // the join have run, and may have taken a vector's register.
            let arrivals = edges.iter().filter(|e| e.0 == pred);
            for (&(_, b), &(_, arrival)) in via.iter().filter(|e| e.0 == pred).zip(arrivals) {
                let vs = self.get_val(arrival, val)?.as_components()?;
                if vs.len() != dsts.len() {
                    return Err(CompileError::new(format!(
                        "a phi of {} components is handed {}",
                        dsts.len(),
                        vs.len()
                    )));
                }
                for (incoming, v) in incoming.iter_mut().zip(vs) {
                    incoming.push((b, self.ensure_bank(arrival, v, bank)));
                }
            }
        }
        for (&dst, incoming) in dsts.iter().zip(incoming) {
            self.func.blocks[at.0].phis.push(Phi { dst, incoming });
        }
        Ok(())
    }

    /// The condition and whether it is divergent. The analysis decides, since
    /// the banks of the phis at the join follow it; a uniform value that
    /// lowering placed in vector registers is read from the first active lane.
    fn divergent_cond(&mut self, cur: BlockId, cond: u32) -> Result<(Val, bool), CompileError> {
        let v = self.get_val(cur, cond)?.as_scalar()?;
        if self.analysis.div.is_divergent(cond) {
            return Ok((v, true));
        }
        let v = match self.func.info(v).bank {
            Bank::Vgpr => self.ensure_bank(cur, v, Bank::Sgpr),
            Bank::Sgpr | Bank::Vcc | Bank::Scc => v,
        };
        Ok((v, false))
    }

    pub(super) fn scc_cond(&mut self, cur: BlockId, v: Val) -> Result<Val, CompileError> {
        match self.func.info(v).bank {
            Bank::Scc => self.remat_scc(cur, v).ok_or_else(|| {
                CompileError::new(
                    "uniform branch condition was computed in scc and is no longer there",
                )
            }),
            Bank::Vcc => Ok(self.ensure_bank(cur, v, Bank::Scc)),
            Bank::Sgpr | Bank::Vgpr => {
                let s = self.ensure_bank(cur, v, Bank::Sgpr);
                let zero = self.emit_const_s(cur, 0);
                Ok(self
                    .func
                    .emit(cur, ValInfo::SCC, Op::Cmp(CmpOp::NeU32, s, zero)))
            }
        }
    }

    pub(super) fn remat_scc(&mut self, cur: BlockId, v: Val) -> Option<Val> {
        if self.scc_holds(cur, v) {
            return Some(v);
        }
        let def = self
            .func
            .blocks
            .iter()
            .flat_map(|b| b.insts.iter())
            .find(|i| i.dst == Some(v))
            .map(|i| i.op.clone());
        match def {
            Some(op @ Op::Cmp(..)) => Some(self.func.emit(cur, ValInfo::SCC, op)),
            _ => None,
        }
    }

    fn scc_holds(&self, cur: BlockId, v: Val) -> bool {
        for inst in self.func.blocks[cur.0].insts.iter().rev() {
            if inst.dst == Some(v) {
                return true;
            }
            let dst_bank = inst.dst.map(|d| self.func.info(d).bank);
            if dst_bank == Some(Bank::Scc) || crate::gfx12::clobbers_scc(&inst.op, dst_bank) {
                return false;
            }
        }
        false
    }

    fn merge_join(
        &mut self,
        m: Merge,
        flow: Flow,
        init_at: BlockId,
    ) -> Result<usize, CompileError> {
        Ok(match m {
            Merge::Own(l) => self.new_join(Some(l), init_at),
            Merge::Flow => flow.join,
            Merge::To(t) => self.target(t, flow)?,
        })
    }

    fn last_flow(m: Merge, j: usize, flow: Flow) -> Flow {
        match m {
            Merge::Own(_) => Flow {
                join: j,
                adjacent: true,
                fall: flow.fall.map(|(f, _)| (f, false)),
            },
            Merge::Flow => flow,
            Merge::To(_) => Flow {
                join: j,
                adjacent: false,
                fall: flow.fall.map(|(f, _)| (f, false)),
            },
        }
    }

    fn inner_flow(j: usize, flow: Flow) -> Flow {
        Flow {
            join: j,
            adjacent: false,
            fall: flow.fall.map(|(f, _)| (f, false)),
        }
    }

    fn finish(
        &mut self,
        m: Merge,
        j: usize,
        mark: usize,
        outside: usize,
        flow: Flow,
    ) -> Result<Option<BlockId>, CompileError> {
        match m {
            Merge::Own(_) => {
                let b = self.enter_join(j)?;
                Ok(Some(self.skip_if_empty(b, mark, outside, flow)))
            }
            Merge::Flow | Merge::To(_) => Ok(None),
        }
    }

    fn lower_if(
        &mut self,
        b0: BlockId,
        i: &If,
        flow: Flow,
    ) -> Result<Option<BlockId>, CompileError> {
        let mark = self.bank_log.len();
        let outside = self.joins.len();
        let j = self.merge_join(i.merge, flow, b0)?;
        let last = Self::last_flow(i.merge, j, flow);
        let else_blk = self.open(b0);
        let els = if i.then.dead() || i.els.dead() {
            // No lane takes a dead side, so every lane here takes the other.
            self.link(b0, else_blk);
            self.frames.push(Frame::Sel(false));
            if i.els.dead() { &i.then } else { &i.els }
        } else {
            self.split(b0, i, j, else_blk, flow, last)?;
            &i.els
        };
        self.enter(else_blk);
        let own = matches!(i.merge, Merge::Own(_));
        if own {
            self.resume.push((self.joins[j].blk, false));
        }
        self.body(els, else_blk, last)?;
        if own {
            self.resume.pop();
        }
        self.frames.pop();
        self.finish(i.merge, j, mark, outside, flow)
    }

    /// Send the lanes of `i.then` through it, and leave those of its other
    /// side to enter `else_blk`.
    fn split(
        &mut self,
        b0: BlockId,
        i: &If,
        j: usize,
        else_blk: BlockId,
        flow: Flow,
        last: Flow,
    ) -> Result<(), CompileError> {
        let (c, divergent) = self.divergent_cond(b0, i.cond)?;
        let then_blk = self.open(b0);
        if divergent {
            let c = self.ensure_vcc(b0, c);
            let saved = self.func.emit(b0, self.func.mask(), Op::ExecSaveAnd(c));
            let else_mask = self
                .func
                .emit(b0, self.func.mask(), Op::Bin(BinOp::AndN2, saved, c));
            let else_entry = self.func.new_block();
            self.link_execz(b0, else_entry, then_blk);
            self.frames.push(Frame::Sel(true));
            self.enter(then_blk);
            // The else entry sets exec outright, so arrivals need not empty it.
            self.resume.push((else_entry, true));
            self.body(&i.then, then_blk, Self::inner_flow(j, flow))?;
            self.resume.pop();
            self.enter(else_entry);
            self.func.emit_void(else_entry, Op::ExecSet(else_mask));
            if i.els.items.is_empty() {
                self.link(else_entry, else_blk);
            } else {
                let after = self.after(last);
                self.link_execz(else_entry, after, else_blk);
            }
        } else {
            let scc = self.scc_cond(b0, c)?;
            self.func.blocks[b0.0].term = Term::CondBranchScc {
                cond: scc,
                if_true: then_blk,
                if_false: else_blk,
            };
            self.add_ir_pred(then_blk, b0);
            self.add_ir_pred(else_blk, b0);
            self.frames.push(Frame::Sel(false));
            self.enter(then_blk);
            self.body(&i.then, then_blk, Self::inner_flow(j, flow))?;
        }
        Ok(())
    }

    fn cond_jump(
        &mut self,
        cur: BlockId,
        from: u32,
        cond: u32,
        when: bool,
        to: Target,
        flow: Flow,
    ) -> Result<BlockId, CompileError> {
        let j = self.target(to, flow)?;
        let (c, divergent) = self.divergent_cond(cur, cond)?;
        let stay = self.open(cur);
        let xj = self.open(cur);
        if divergent {
            let c = self.ensure_vcc(cur, c);
            let jc = if when {
                c
            } else {
                self.func.emit(cur, self.func.vcc(), Op::Un(UnOp::Not, c))
            };
            let saved = self.func.emit(cur, self.func.mask(), Op::ExecSaveAnd(jc));
            let stay_mask = self
                .func
                .emit(cur, self.func.mask(), Op::Bin(BinOp::AndN2, saved, jc));
            let aj = self.func.new_block();
            self.link_execz(cur, aj, xj);
            self.enter(xj);
            self.joins[j].edges.push((from, xj));
            let lb = self.joins[j].lblk;
            self.lpred(lb, xj);
            self.link(xj, aj);
            self.enter(aj);
            self.bank(aj, j);
            self.bank_log.push(j);
            self.func.emit_void(aj, Op::ExecSet(stay_mask));
            let after = self.after(flow);
            self.link_execz(aj, after, stay);
        } else {
            let scc = self.scc_cond(cur, c)?;
            let (if_true, if_false) = if when { (xj, stay) } else { (stay, xj) };
            self.func.blocks[cur.0].term = Term::CondBranchScc {
                cond: scc,
                if_true,
                if_false,
            };
            self.add_ir_pred(xj, cur);
            self.add_ir_pred(stay, cur);
            self.enter(xj);
            self.arrive(xj, j, Some(from), false)?;
        }
        self.enter(stay);
        self.frames.push(Frame::Sel(divergent));
        Ok(stay)
    }

    fn lower_loop(
        &mut self,
        pre: BlockId,
        lp: &Loop,
        flow: Flow,
    ) -> Result<Option<BlockId>, CompileError> {
        let mark = self.bank_log.len();
        let depth = self.frames.len();
        let outside = self.joins.len();
        let exit = self.merge_join(lp.merge, flow, pre)?;
        let h = self.func.new_block();
        self.link(pre, h);
        self.lpred(h, pre);
        self.place(h);
        let latch = self.new_join(None, h);
        self.joins[latch].lblk = h;
        let cont = match lp.cont_label {
            Some(c) => self.new_join(Some(c), h),
            None => latch,
        };
        self.joins[latch].depth = depth + 1;
        self.joins[cont].depth = depth + 1;
        self.loop_joins
            .insert(lp.id, LoopJoins { exit, cont, latch });
        let header_phis = self.header_phis(lp.header)?;
        self.frames.push(Frame::Loop(lp.id));
        let body_flow = Flow {
            join: cont,
            adjacent: true,
            fall: None,
        };
        self.resume.push((self.joins[cont].blk, false));
        self.body(&lp.body, h, body_flow)?;
        self.resume.pop();
        let after = match lp.merge {
            Merge::Own(_) => self.joins[exit].blk,
            _ => self.after(flow),
        };
        let mut looked = mark;
        let left = |cx: &Self, since: usize| cx.bank_log[since..].iter().any(|&b| b < latch);
        if let Some(c) = &lp.cont {
            let mut cb = self.enter_join(cont)?;
            if left(self, looked) {
                let next = self.open(cb);
                self.link_execz(cb, after, next);
                self.enter(next);
                cb = next;
            }
            looked = self.bank_log.len();
            self.resume.push((self.joins[latch].blk, false));
            let f = Flow {
                join: latch,
                ..body_flow
            };
            self.body(c, cb, f)?;
            self.resume.pop();
        }
        let lb = self.enter_join(latch)?;
        if left(self, looked) {
            self.link_execz(lb, after, h);
        } else {
            self.link(lb, h);
        }
        self.seal_block(h);
        self.fill_header_phis(lp, pre, lb, latch, &header_phis)?;
        self.frames.pop();
        match lp.merge {
            Merge::Own(_) => {
                let b = self.enter_join(exit)?;
                self.lcssa(lp, exit)?;
                Ok(Some(self.skip_if_empty(b, mark, outside, flow)))
            }
            Merge::Flow | Merge::To(_) => {
                self.lcssa(lp, exit)?;
                Ok(None)
            }
        }
    }

    fn header_phis(&mut self, header: u32) -> Result<Vec<HeaderPhi>, CompileError> {
        self.phis_resolved[header as usize] = true;
        let insts = self.analysis.insts(header)?;
        let mut phis = Vec::new();
        for inst in insts.iter().filter(|i| i.opcode == spv::OPPHI) {
            phis.push((
                self.phi_dst(inst)?,
                inst.operands.as_chunks::<2>().0.to_vec(),
            ));
        }
        Ok(phis)
    }

    fn fill_header_phis(
        &mut self,
        lp: &Loop,
        pre: BlockId,
        lb: BlockId,
        latch: usize,
        phis: &[HeaderPhi],
    ) -> Result<(), CompileError> {
        let h = self.func.blocks[lb.0].term.succs().into_iter().last();
        let Some(h) = h else {
            return Err(CompileError::new("loop latch has no back edge"));
        };
        let mut edges = self.joins[latch].edges.clone();
        let mut lin: Vec<(u32, BlockId)> = edges.iter().map(|&(f, _)| (f, lb)).collect();
        lin.dedup();
        if let Some(p) = lp.pre {
            edges.push((p, pre));
            lin.push((p, pre));
        } else if !phis.is_empty() {
            return Err(CompileError::new(format!(
                "phi at loop header %{} that is entered from several blocks",
                lp.header
            )));
        }
        for (dsts, pairs) in phis {
            self.phis(h, pairs, dsts, &edges, &lin)?;
        }
        Ok(())
    }

    /// Scalar values that lanes leave a loop with at different iterations are
    /// snapshotted into vector registers on each exit edge.
    fn lcssa(&mut self, lp: &Loop, exit: usize) -> Result<(), CompileError> {
        if !self.analysis.div.split_exit.contains(&lp.id) {
            return Ok(());
        }
        let ids = self
            .analysis
            .div
            .live_out
            .get(&lp.id)
            .cloned()
            .unwrap_or_default();
        let edges: Vec<BlockId> = {
            let mut seen = BTreeSet::new();
            self.joins[exit]
                .edges
                .iter()
                .map(|e| e.1)
                .filter(|b| seen.insert(*b))
                .collect()
        };
        let own = matches!(lp.merge, Merge::Own(_));
        for id in ids {
            let (comps, passed) = match self.val(id) {
                Some(LoweredVal::Scalar(v)) => (vec![*v], None),
                Some(LoweredVal::Vec(vs)) => (vs.clone(), None),
                Some(LoweredVal::Addr(at, passed)) => (at.to_vec(), Some(*passed)),
                Some(LoweredVal::Ptr(_)) => {
                    return Err(CompileError::new(format!(
                        "pointer %{id} is used after a loop that lanes leave at different iterations"
                    )));
                }
                None => continue,
            };
            if comps.iter().all(|&v| self.func.info(v).bank == Bank::Vgpr) {
                continue;
            }
            if !own {
                return Err(CompileError::new(format!(
                    "%{id} leaves a divergent loop whose merge is not its own"
                )));
            }
            let at = self.joins[exit].blk;
            let mut out = Vec::with_capacity(comps.len());
            for v in comps {
                let dst = self.func.new_val(ValInfo::V1);
                let mut incoming = Vec::with_capacity(edges.len());
                for &b in &edges {
                    incoming.push((b, self.ensure_vgpr(b, v)));
                }
                self.func.blocks[at.0].phis.push(Phi { dst, incoming });
                out.push(dst);
            }
            let out = match passed {
                Some(passed) => LoweredVal::Addr([out[0], out[1]], passed),
                None => LoweredVal::from_components(out),
            };
            self.set_val(id, out);
        }
        Ok(())
    }

    fn lower_switch(
        &mut self,
        b0: BlockId,
        s: &Switch,
        flow: Flow,
    ) -> Result<Option<BlockId>, CompileError> {
        let (mut sel, divergent) = self.divergent_cond(b0, s.sel)?;
        if let Some(SpvType::Int { bits, signed }) = self.narrow_scalar(self.ty_of(s.sel)?) {
            sel = self.extend(b0, sel, bits, signed);
        }
        let mark = self.bank_log.len();
        let outside = self.joins.len();
        let j = self.merge_join(s.merge, flow, b0)?;
        self.switch_exits.insert(s.id, j);
        let label = |c: &crate::structure::Case| (!divergent).then_some(c.label);
        let entries: Vec<usize> = s
            .cases
            .iter()
            .map(|c| self.new_join(label(c), b0))
            .collect();
        if divergent {
            // Lanes falling into a case meet its own lanes one block in.
            for &e in &entries {
                self.joins[e].lblk = self.func.new_block();
            }
        }
        self.frames.push(Frame::Sel(divergent));
        let unclaimed = if divergent {
            Some(self.switch_head(b0, s, sel, &entries, j))
        } else {
            self.switch_chain(b0, s, sel, &entries, j)?;
            None
        };
        let last = Self::last_flow(s.merge, j, flow);
        for (k, c) in s.cases.iter().enumerate() {
            let next = entries.get(k + 1).copied();
            let cb = match unclaimed {
                Some(unclaimed) => {
                    let skip = next.map_or(self.after(last), |n| self.joins[n].blk);
                    self.resume.push((skip, false));
                    let case = CaseEntry {
                        of: s,
                        k,
                        unclaimed,
                        merge: j,
                    };
                    let from = match k {
                        0 => b0,
                        _ => self.joins[entries[k - 1]].blk,
                    };
                    self.case_entry(entries[k], case, from, skip)?
                }
                None => {
                    // Lanes that break out of a uniform switch wait at its
                    // merge, so a case its lanes run out of goes on there:
                    // no lane is left for the cases it would fall into.
                    self.resume.push((self.after(last), false));
                    self.enter_join(entries[k])?
                }
            };
            let f = Flow {
                fall: next.map(|n| (n, true)),
                ..if next.is_none() {
                    last
                } else {
                    Self::inner_flow(j, flow)
                }
            };
            self.body(&c.body, cb, f)?;
            self.resume.pop();
        }
        self.frames.pop();
        self.finish(s.merge, j, mark, outside, flow)
    }

    fn switch_head(
        &mut self,
        b0: BlockId,
        s: &Switch,
        sel: Val,
        entries: &[usize],
        merge: usize,
    ) -> Unclaimed {
        let sel = self.ensure_vgpr(b0, sel);
        let all = self.func.emit(b0, self.func.mask(), Op::ExecRead);
        let left = self.alloc_local_var(b0, self.func.mask(), 1, None);
        self.write_var(b0, left, 0, all);
        match entries.first() {
            Some(&e) => self.link(b0, self.joins[e].blk),
            None => {
                let xm = self.open(b0);
                self.link(b0, xm);
                self.enter(xm);
                let am = self.head_to_merge(xm, s.from, merge);
                self.link(am, self.joins[merge].blk);
            }
        }
        Unclaimed { sel, left }
    }

    fn head_to_merge(&mut self, at: BlockId, from: u32, merge: usize) -> BlockId {
        self.joins[merge].edges.push((from, at));
        let lb = self.joins[merge].lblk;
        self.lpred(lb, at);
        let am = self.open(at);
        self.link(at, am);
        self.enter(am);
        self.bank(am, merge);
        am
    }

    fn case_lanes(&mut self, b: BlockId, case: CaseEntry) -> Val {
        let CaseEntry {
            of, k, unclaimed, ..
        } = case;
        let own = &of.cases[k];
        let ahead = of.cases[k + 1..].iter().flat_map(|c| &c.lits);
        let lits: Vec<u32> = if own.default {
            ahead.chain(&of.merge_lits).copied().collect()
        } else {
            own.lits.clone()
        };
        let left = self.read_var(b, unclaimed.left, 0);
        if k > 0 && !lits.is_empty() {
            self.func.emit_void(b, Op::ExecSet(left));
        }
        let mut picked: Option<Val> = None;
        for lit in lits {
            let lit = self.emit_const_s(b, lit);
            let eq = Op::Cmp(CmpOp::EqU32, unclaimed.sel, lit);
            let eq = self.func.emit(b, self.func.vcc(), eq);
            let eq = self.func.emit(b, self.func.mask(), Op::Copy(eq));
            picked = Some(picked.map_or(eq, |p| {
                self.func
                    .emit(b, self.func.mask(), Op::Bin(BinOp::Or, p, eq))
            }));
        }
        let (mine, left) = match (picked, own.default) {
            (Some(picked), default) => {
                let rest = Op::Bin(BinOp::AndN2, left, picked);
                let rest = self.func.emit(b, self.func.mask(), rest);
                if default {
                    (rest, picked)
                } else {
                    (picked, rest)
                }
            }
            (None, true) => (left, self.emit_const_lanes(b, 0)),
            (None, false) => (self.emit_const_lanes(b, 0), left),
        };
        self.write_var(b, unclaimed.left, 0, left);
        mine
    }

    fn case_entry(
        &mut self,
        e: usize,
        case: CaseEntry,
        from: BlockId,
        skip: BlockId,
    ) -> Result<BlockId, CompileError> {
        let CaseEntry { of, k, merge, .. } = case;
        let y = self.joins[e].lblk;
        let falls = self.joins[e].banked || !self.joins[e].edges.is_empty();
        let mut b = self.enter_join(e)?;
        self.lpred(b, from);
        let fallen = (k > 0 && falls).then(|| self.func.emit(b, self.func.mask(), Op::ExecRead));
        let mine = self.case_lanes(b, case);
        let to_merge = of.merge_default || !of.merge_lits.is_empty();
        if k + 1 == of.cases.len() && to_merge {
            let left = self.read_var(b, case.unclaimed.left, 0);
            self.func.emit_void(b, Op::ExecSet(left));
            b = self.head_to_merge(b, of.from, merge);
        }
        self.func.emit_void(b, Op::ExecSet(mine));
        self.lpred(y, b);
        self.link(b, y);
        self.enter(y);
        let mut edges = vec![(of.from, b)];
        edges.extend(self.joins[e].edges.iter().copied());
        self.resolve_phis(of.cases[k].label, y, &edges, &[])?;
        if let Some(f) = fallen {
            self.func.emit_void(y, Op::ExecOr(f));
        }
        let body = self.open(y);
        self.link_execz(y, skip, body);
        self.enter(body);
        Ok(body)
    }

    fn switch_chain(
        &mut self,
        b0: BlockId,
        s: &Switch,
        sel: Val,
        entries: &[usize],
        merge: usize,
    ) -> Result<(), CompileError> {
        let sel = self.ensure_bank(b0, sel, Bank::Sgpr);
        let mut t = b0;
        let tests = s
            .cases
            .iter()
            .zip(entries)
            .flat_map(|(c, &e)| c.lits.iter().map(move |&l| (l, e)))
            .chain(s.merge_lits.iter().map(|&l| (l, merge)));
        for (lit, e) in tests.collect::<Vec<_>>() {
            let k = self.emit_const_s(t, lit);
            let scc = self
                .func
                .emit(t, ValInfo::SCC, Op::Cmp(CmpOp::EqU32, sel, k));
            let next = self.open(t);
            let eb = self.joins[e].blk;
            self.func.blocks[t.0].term = Term::CondBranchScc {
                cond: scc,
                if_true: eb,
                if_false: next,
            };
            self.add_ir_pred(eb, t);
            self.add_ir_pred(next, t);
            self.record_edge(e, s.from, t);
            self.enter(next);
            t = next;
        }
        let default = s
            .cases
            .iter()
            .zip(entries)
            .find(|(c, _)| c.default)
            .map_or(merge, |(_, &e)| e);
        self.record_edge(default, s.from, t);
        let db = self.joins[default].blk;
        self.link(t, db);
        Ok(())
    }

    fn record_edge(&mut self, j: usize, from: u32, b: BlockId) {
        self.joins[j].edges.push((from, b));
        self.joins[j].lin_edges.push((from, b));
        let jb = self.joins[j].blk;
        self.lpred(jb, b);
    }
}

#[derive(Clone, Copy)]
struct Unclaimed {
    sel: Val,
    left: usize,
}

#[derive(Clone, Copy)]
struct CaseEntry<'a> {
    of: &'a Switch,
    k: usize,
    unclaimed: Unclaimed,
    merge: usize,
}
