use alloc::vec;
use alloc::vec::Vec;

use crate::ir::{BlockId, Function};

pub(crate) fn edges(func: &Function) -> (Vec<Vec<BlockId>>, Vec<Vec<usize>>) {
    both_ways(func.blocks.iter().map(|b| b.term.succs()).collect())
}

pub(crate) fn lane_edges(func: &Function) -> (Vec<Vec<BlockId>>, Vec<Vec<usize>>) {
    both_ways(func.blocks.iter().map(|b| b.lanes.clone()).collect())
}

pub(crate) fn both_ways(succs: Vec<Vec<BlockId>>) -> (Vec<Vec<BlockId>>, Vec<Vec<usize>>) {
    let mut preds = vec![Vec::new(); succs.len()];
    for (b, to) in succs.iter().enumerate() {
        for s in to {
            preds[s.0].push(b);
        }
    }
    (succs, preds)
}

pub(crate) const UNREACHED: usize = usize::MAX;

pub(crate) fn dominates(idom: &[usize], a: usize, mut b: usize) -> bool {
    while b != a && b != 0 && b != UNREACHED {
        b = idom[b];
    }
    b == a
}

pub(crate) fn meet(idom: &[usize], num: &[usize], mut a: usize, mut b: usize) -> usize {
    while a != b {
        while num[a] < num[b] {
            a = idom[a];
        }
        while num[b] < num[a] {
            b = idom[b];
        }
    }
    a
}

pub(crate) fn dominators(succs: &[Vec<BlockId>], preds: &[Vec<usize>]) -> (Vec<usize>, Vec<usize>) {
    let n = succs.len();
    let mut order = Vec::with_capacity(n);
    let mut num = vec![UNREACHED; n];
    let mut seen = vec![false; n];
    let mut stack = vec![(0, 0)];
    seen[0] = true;
    while let Some((b, k)) = stack.last_mut() {
        if let Some(s) = succs[*b].get(*k) {
            *k += 1;
            if !core::mem::replace(&mut seen[s.0], true) {
                stack.push((s.0, 0));
            }
        } else {
            num[*b] = order.len();
            order.push(*b);
            stack.pop();
        }
    }
    let mut idom = vec![UNREACHED; n];
    idom[0] = 0;
    let mut changed = true;
    while changed {
        changed = false;
        for &b in order.iter().rev().skip(1) {
            let known = preds[b].iter().filter(|&&p| idom[p] != UNREACHED);
            let new = known
                .copied()
                .reduce(|a, p| meet(&idom, &num, a, p))
                .unwrap_or(UNREACHED);
            changed |= idom[b] != new;
            idom[b] = new;
        }
    }
    (idom, num)
}

pub(crate) fn frontiers(
    preds: &[Vec<usize>],
    idom: &[usize],
    along: impl Fn(usize, usize) -> bool,
) -> Vec<Vec<usize>> {
    let mut frontiers = vec![Vec::new(); preds.len()];
    for (join, ps) in preds.iter().enumerate() {
        let taken = |p: &usize| idom[*p] != UNREACHED && along(*p, join);
        for mut b in ps.iter().copied().filter(taken) {
            while b != idom[join] && !frontiers[b].contains(&join) {
                frontiers[b].push(join);
                b = idom[b];
            }
        }
    }
    frontiers
}
