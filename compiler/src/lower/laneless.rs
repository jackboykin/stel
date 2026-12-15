//! Joins scalar values defined inside exec-skipped blocks with `Op::Undef`
//! on bypassed edges so SSA dominance holds.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use crate::dom::{self, UNREACHED};
use crate::ir::{Bank, BlockId, Function, Op, Phi, Val};

pub(super) fn define(func: &mut Function) {
    let flow = Flow::new(func);
    feed(func, &flow.preds);
    let homes = homes(func);
    let strays = flow.strays(func, &homes);
    let mut found = BTreeMap::new();
    for reads in strays.chunk_by(|a, b| a.0 == b.0) {
        let val = reads[0].0;
        if let Some(home) = homes[val.0 as usize] {
            Web::new(&flow, val, home).join(func, reads, &mut found);
        }
    }
    if !found.is_empty() {
        rename(func, &found);
    }
}

fn scalar(bank: Bank) -> bool {
    match bank {
        Bank::Sgpr | Bank::Vcc => true,
        Bank::Vgpr | Bank::Scc => false,
    }
}

fn feed(func: &mut Function, preds: &[Vec<usize>]) {
    for (b, preds) in preds.iter().enumerate() {
        for k in 0..func.blocks[b].phis.len() {
            let phi = &func.blocks[b].phis[k];
            let info = func.info(phi.dst);
            let fed = |p: &usize| phi.incoming.iter().any(|i| i.0.0 == *p);
            let lacks = |p: &usize| scalar(info.bank) && !fed(p);
            let mut lacking: Vec<usize> = preds.iter().copied().filter(lacks).collect();
            lacking.dedup();
            for p in lacking {
                let undef = func.emit(BlockId(p), info, Op::Undef);
                func.blocks[b].phis[k].incoming.push((BlockId(p), undef));
            }
        }
    }
}

fn homes(func: &Function) -> Vec<Option<usize>> {
    let mut homes = vec![None; func.values.len()];
    for (b, blk) in func.blocks.iter().enumerate() {
        let phis = blk.phis.iter().map(|p| p.dst);
        for v in phis.chain(blk.insts.iter().filter_map(|i| i.dst)) {
            homes[v.0 as usize] = scalar(func.info(v).bank).then_some(b);
        }
    }
    homes
}

struct Flow {
    preds: Vec<Vec<usize>>,
    idom: Vec<usize>,
    frontier: Vec<Vec<usize>>,
}

impl Flow {
    fn new(func: &Function) -> Self {
        let (succs, preds) = dom::edges(func);
        let (idom, num) = dom::dominators(&succs, &preds);
        let mut frontier = vec![Vec::new(); preds.len()];
        for (join, ps) in preds.iter().enumerate() {
            let onward = |p: &usize| idom[*p] != UNREACHED && num[*p] > num[join];
            for mut b in ps.iter().copied().filter(onward) {
                while b != idom[join] && !frontier[b].contains(&join) {
                    frontier[b].push(join);
                    b = idom[b];
                }
            }
        }
        Self {
            preds,
            idom,
            frontier,
        }
    }

    fn joins(&self, home: usize) -> BTreeSet<usize> {
        let mut joins = BTreeSet::new();
        let mut from = vec![home];
        while let Some(b) = from.pop() {
            let new = self.frontier[b].iter().filter(|&&j| joins.insert(j));
            from.extend(new);
        }
        joins
    }

    fn source(&self, home: usize, joins: &BTreeSet<usize>, mut b: usize) -> Option<usize> {
        if self.idom[b] == UNREACHED {
            return None;
        }
        while b != home && !joins.contains(&b) {
            if b == 0 {
                return None;
            }
            b = self.idom[b];
        }
        Some(b)
    }

    fn strays(&self, func: &Function, homes: &[Option<usize>]) -> Vec<(Val, usize)> {
        let none = BTreeSet::new();
        let mut strays = BTreeSet::new();
        let mut read = |v: Val, b: usize| {
            let stray = |d| self.idom[b] != UNREACHED && self.source(d, &none, b) != Some(d);
            if homes[v.0 as usize].is_some_and(stray) {
                strays.insert((v, b));
            }
        };
        for (b, blk) in func.blocks.iter().enumerate() {
            let incoming = blk.phis.iter().flat_map(|p| &p.incoming);
            incoming.for_each(|&(from, v)| read(v, from.0));
            blk.insts
                .iter()
                .for_each(|i| i.op.visit_uses(|v| read(v, b)));
            blk.term.visit_uses(|v| read(v, b));
        }
        strays.into_iter().collect()
    }
}

struct Web<'a> {
    flow: &'a Flow,
    val: Val,
    home: usize,
    joins: BTreeSet<usize>,
    phis: BTreeMap<usize, Val>,
    unfed: Vec<(usize, Val)>,
}

impl<'a> Web<'a> {
    fn new(flow: &'a Flow, val: Val, home: usize) -> Self {
        Self {
            flow,
            val,
            home,
            joins: flow.joins(home),
            phis: BTreeMap::new(),
            unfed: Vec::new(),
        }
    }

    fn leaving(&mut self, func: &mut Function, b: usize) -> Option<Val> {
        let from = self.flow.source(self.home, &self.joins, b)?;
        if from == self.home {
            return Some(self.val);
        }
        let phi = self.phis.entry(from).or_insert_with(|| {
            let dst = func.new_val(func.info(self.val));
            self.unfed.push((from, dst));
            dst
        });
        Some(*phi)
    }

    fn join(
        mut self,
        func: &mut Function,
        reads: &[(Val, usize)],
        found: &mut BTreeMap<(Val, usize), Val>,
    ) {
        for &read in reads {
            if let Some(phi) = self.leaving(func, read.1) {
                found.insert(read, phi);
            }
        }
        while let Some((join, dst)) = self.unfed.pop() {
            let mut preds = self.flow.preds[join].clone();
            preds.dedup();
            let mut incoming = Vec::with_capacity(preds.len());
            for p in preds {
                let v = match self.leaving(func, p) {
                    Some(v) => v,
                    None => func.emit(BlockId(p), func.info(self.val), Op::Undef),
                };
                incoming.push((BlockId(p), v));
            }
            func.blocks[join].phis.push(Phi { dst, incoming });
        }
    }
}

fn rename(func: &mut Function, found: &BTreeMap<(Val, usize), Val>) {
    let to = |v: &mut Val, b: usize| *v = found.get(&(*v, b)).copied().unwrap_or(*v);
    for (b, blk) in func.blocks.iter_mut().enumerate() {
        let incoming = blk.phis.iter_mut().flat_map(|p| &mut p.incoming);
        incoming.for_each(|(from, v)| to(v, from.0));
        blk.insts
            .iter_mut()
            .for_each(|i| i.op.map_uses(|v| to(v, b)));
        blk.term.map_uses(|v| to(v, b));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{BinOp, Term, ValInfo};

    fn blocks(n: usize) -> (Function, Val) {
        let mut func = Function::new(0, 0, 1);
        for _ in 0..n {
            func.new_block();
        }
        let one = func.emit(BlockId(0), ValInfo::S1, Op::Const(1));
        (func, one)
    }

    fn go(func: &mut Function, from: usize, to: usize) {
        func.blocks[from].term = Term::Branch(BlockId(to));
    }

    fn skip(func: &mut Function, from: usize, past: usize, next: usize) {
        func.blocks[from].term = Term::CondBranchExecZ {
            if_zero: BlockId(past),
            if_nonzero: BlockId(next),
        };
    }

    fn add(func: &mut Function, b: usize, x: Val, y: Val) -> Val {
        func.emit(BlockId(b), ValInfo::S1, Op::Bin(BinOp::Add, x, y))
    }

    fn undefs(func: &Function, b: usize) -> Vec<Val> {
        let undef = |i: &crate::ir::Inst| i.dst.filter(|_| i.op == Op::Undef);
        func.blocks[b].insts.iter().filter_map(undef).collect()
    }

    fn incoming(func: &Function, b: usize) -> Vec<Vec<(BlockId, Val)>> {
        let phis = func.blocks[b].phis.iter();
        phis.map(|p| p.incoming.clone()).collect()
    }

    #[test]
    fn a_read_past_skipped_code_reads_a_phi_of_the_value_and_nothing() {
        let (mut func, one) = blocks(3);
        skip(&mut func, 0, 2, 1);
        let made = add(&mut func, 1, one, one);
        go(&mut func, 1, 2);
        let read = add(&mut func, 2, made, one);
        define(&mut func);
        let nothing = undefs(&func, 0)[0];
        assert_eq!(
            incoming(&func, 2),
            [[(BlockId(0), nothing), (BlockId(1), made)]]
        );
        let phi = func.blocks[2].phis[0].dst;
        assert_eq!(func.info(phi), ValInfo::S1);
        let reads = &func.blocks[2].insts;
        assert_eq!(reads[0].dst, Some(read));
        assert_eq!(reads[0].op, Op::Bin(BinOp::Add, phi, one));
    }

    #[test]
    fn a_loop_past_the_join_reads_the_phi_there_and_carries_none() {
        let (mut func, one) = blocks(5);
        skip(&mut func, 0, 2, 1);
        let made = add(&mut func, 1, one, one);
        go(&mut func, 1, 2);
        go(&mut func, 2, 3);
        add(&mut func, 3, made, one);
        skip(&mut func, 3, 4, 3);
        define(&mut func);
        let phi = func.blocks[2].phis[0].dst;
        assert!(func.blocks[3].phis.is_empty());
        assert_eq!(func.blocks[3].insts[0].op, Op::Bin(BinOp::Add, phi, one));
    }

    #[test]
    fn a_loop_carries_what_its_skipped_end_made_through_a_phi_at_the_latch() {
        let (mut func, one) = blocks(5);
        go(&mut func, 0, 1);
        let count = func.new_val(ValInfo::S1);
        skip(&mut func, 1, 3, 2);
        let next = add(&mut func, 2, count, one);
        go(&mut func, 2, 3);
        skip(&mut func, 3, 4, 1);
        func.blocks[1].phis.push(Phi {
            dst: count,
            incoming: Vec::from([(BlockId(0), one), (BlockId(3), next)]),
        });
        define(&mut func);
        let nothing = undefs(&func, 1)[0];
        let latch = &func.blocks[3].phis[0];
        assert_eq!(latch.incoming, [(BlockId(1), nothing), (BlockId(2), next)]);
        assert_eq!(
            incoming(&func, 1),
            [[(BlockId(0), one), (BlockId(3), latch.dst)]]
        );
    }

    #[test]
    fn a_scalar_phi_is_fed_nothing_by_a_branch_that_gave_it_none() {
        let (mut func, one) = blocks(3);
        skip(&mut func, 0, 2, 1);
        let lanes = func.emit(BlockId(1), ValInfo::V1, Op::Copy(one));
        go(&mut func, 1, 2);
        for (info, v) in [(ValInfo::S1, one), (ValInfo::V1, lanes)] {
            let dst = func.new_val(info);
            let incoming = Vec::from([(BlockId(1), v)]);
            func.blocks[2].phis.push(Phi { dst, incoming });
        }
        define(&mut func);
        let nothing = undefs(&func, 0);
        assert_eq!(nothing.len(), 1);
        let fed = Vec::from([(BlockId(1), one), (BlockId(0), nothing[0])]);
        assert_eq!(incoming(&func, 2), [fed, Vec::from([(BlockId(1), lanes)])]);
    }

    #[test]
    fn a_read_no_path_from_the_value_reaches_is_left_alone() {
        let (mut func, one) = blocks(3);
        skip(&mut func, 0, 2, 1);
        let made = add(&mut func, 1, one, one);
        add(&mut func, 2, made, one);
        define(&mut func);
        assert!(func.blocks.iter().all(|b| b.phis.is_empty()));
        assert!((0..3).all(|b| undefs(&func, b).is_empty()));
        assert_eq!(func.blocks[2].insts[0].op, Op::Bin(BinOp::Add, made, one));
    }
}
