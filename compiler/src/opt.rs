use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use crate::dom::{UNREACHED, dominates, dominators, edges, meet};
use crate::ir::{
    Bank, BinOp, Block, BlockId, CmpOp, Function, GlobalAddrMut, Inst, Op, Part, Term, TernOp,
    UnOp, Val, ValInfo,
};

pub fn optimize(func: &mut Function) {
    merge_straight_blocks(func);
    eliminate_trivial_phis(func);
    fold_constants(func);
    bytes_reassembled(func);
    share_values(func);
    fold_constants(func);
    split_addresses(func);
    share_addresses(func);
    fold_constants(func);
    widen_loads(func);
    bytes_reassembled(func);
    fold_constants(func);
    hoist_invariant(func);
    share_values(func);
    dce(func);
    fuse_valu_ops(func);
    fuse_fma_mix(func);
    sink_loads(func);
    sink_stores(func);
    widen_stores(func);
    dce(func);
    crate::sched::schedule(func);
}

fn merge_straight_blocks(func: &mut Function) {
    let n = func.blocks.len();
    let mut reached = vec![false; n];
    let mut work = vec![0];
    while let Some(b) = work.pop() {
        if !core::mem::replace(&mut reached[b], true) {
            work.extend(func.blocks[b].term.succs().into_iter().map(|s| s.0));
        }
    }
    for blk in &mut func.blocks {
        for p in &mut blk.phis {
            p.incoming.retain(|w| reached[w.0.0]);
        }
    }
    let mut entries = vec![0usize; n];
    for b in (0..n).filter(|&b| reached[b]) {
        for s in func.blocks[b].term.succs() {
            entries[s.0] += 1;
        }
    }
    // A phi may still choose among blocks before its edge, and its copy runs
    // under the lanes of the block it names, so a block joins the one before
    // only with phis of one way and the same lanes.
    let single = |b: &Block| b.phis.iter().all(|p| p.incoming.len() == 1);
    let same_lanes = |b: &Block| !b.insts.iter().any(|i| i.op.writes_exec());
    let mut into: Vec<Option<usize>> = (0..n).map(|b| reached[b].then_some(b)).collect();
    let mut b = 0;
    while b < n {
        let next = (b + 1..n).find(|&k| reached[k]);
        match (func.blocks[b].term.clone(), next) {
            (Term::Branch(BlockId(t)), Some(k))
                if t == k
                    && entries[t] == 1
                    && single(&func.blocks[t])
                    && same_lanes(&func.blocks[t]) =>
            {
                let taken = core::mem::replace(&mut func.blocks[t], Block::new(BlockId(t)));
                let copies = (taken.phis.into_iter()).map(|p| Inst {
                    dst: Some(p.dst),
                    op: Op::Copy(p.incoming[0].1),
                });
                func.blocks[b].insts.extend(copies.chain(taken.insts));
                func.blocks[b].term = taken.term;
                func.blocks[b].lanes.retain(|l| l.0 != t);
                func.blocks[b].lanes.extend(taken.lanes);
                reached[t] = false;
                into[t] = Some(b);
            }
            (_, next) => b = next.unwrap_or(n),
        }
    }
    // A phi names the block that now holds its way's code.
    let home = |mut b: usize| {
        while let Some(i) = into[b].filter(|&i| i != b) {
            b = i;
        }
        into[b].map(BlockId)
    };
    for blk in &mut func.blocks {
        for p in &mut blk.phis {
            let ways = core::mem::take(&mut p.incoming).into_iter();
            p.incoming = ways.filter_map(|(b, v)| Some((home(b.0)?, v))).collect();
        }
        blk.lanes = blk.lanes.iter().filter_map(|l| home(l.0)).collect();
        blk.lanes.sort_unstable();
        blk.lanes.dedup();
    }
    let kept: Vec<BlockId> = (0..n)
        .filter(|&b| into[b] == Some(b))
        .map(BlockId)
        .collect();
    if kept.len() < n {
        func.reorder_blocks(&kept);
    }
}

fn unique_phi_input(phi: &crate::ir::Phi, instead: &[Option<Val>]) -> Option<Val> {
    let mut same: Option<Val> = None;
    for &(_, raw) in &phi.incoming {
        let mut v = raw;
        while let Some(next) = instead[v.0 as usize] {
            v = next;
        }
        if v == phi.dst {
            continue;
        }
        match same {
            None => same = Some(v),
            Some(u) if u == v => {}
            Some(_) => return None,
        }
    }
    same
}

fn defining_blocks(func: &Function, mut instruction: impl FnMut(Val, &Op)) -> Vec<Option<usize>> {
    let mut def_block = vec![None; func.values.len()];
    for (bi, blk) in func.blocks.iter().enumerate() {
        for p in &blk.phis {
            def_block[p.dst.0 as usize] = Some(bi);
        }
        for i in &blk.insts {
            if let Some(d) = i.dst {
                def_block[d.0 as usize] = Some(bi);
                instruction(d, &i.op);
            }
        }
    }
    def_block
}

fn eliminate_trivial_phis(func: &mut Function) {
    let (succs, preds) = edges(func);
    let (idom, _) = dominators(&succs, &preds);
    let def_block = defining_blocks(func, |_, _| {});
    let mut instead: Vec<Option<Val>> = vec![None; func.values.len()];
    let mut changed = true;
    while changed {
        changed = false;
        for (bi, blk) in func.blocks.iter().enumerate() {
            if idom[bi] == UNREACHED {
                continue;
            }
            for phi in &blk.phis {
                if instead[phi.dst.0 as usize].is_some() {
                    continue;
                }
                if let Some(u) = unique_phi_input(phi, &instead)
                    && func.values[u.0 as usize] == func.values[phi.dst.0 as usize]
                    && def_block[u.0 as usize]
                        .is_some_and(|db| db != bi && dominates(&idom, db, bi))
                {
                    instead[phi.dst.0 as usize] = Some(u);
                    changed = true;
                }
            }
        }
    }
    if !instead.iter().any(Option::is_some) {
        return;
    }
    for v in 0..instead.len() {
        if let Some(mut u) = instead[v] {
            while let Some(next) = instead[u.0 as usize] {
                u = next;
            }
            instead[v] = Some(u);
        }
    }
    let read = |v: &mut Val| *v = instead[v.0 as usize].unwrap_or(*v);
    for blk in &mut func.blocks {
        blk.phis.retain(|p| instead[p.dst.0 as usize].is_none());
        for phi in &mut blk.phis {
            phi.incoming.iter_mut().for_each(|(_, v)| read(v));
        }
        blk.insts.iter_mut().for_each(|i| i.op.map_uses(read));
        blk.term.map_uses(read);
    }
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Affine {
    terms: Terms,
    add: u32,
}

type Terms = Vec<(Val, u32)>;

const MOST_TERMS: usize = 8;

impl Affine {
    fn of(v: Val) -> Self {
        Self {
            terms: vec![(v, 1)],
            add: 0,
        }
    }

    fn constant(add: u32) -> Self {
        Self {
            terms: Vec::new(),
            add,
        }
    }

    fn times(mut self, by: u32) -> Self {
        for term in &mut self.terms {
            term.1 = term.1.wrapping_mul(by);
        }
        self.terms.retain(|term| term.1 != 0);
        self.add = self.add.wrapping_mul(by);
        self
    }

    fn plus(mut self, other: Self) -> Self {
        for (v, by) in other.terms {
            match self.terms.binary_search_by_key(&v, |term| term.0) {
                Ok(at) => self.terms[at].1 = self.terms[at].1.wrapping_add(by),
                Err(at) => self.terms.insert(at, (v, by)),
            }
        }
        self.terms.retain(|term| term.1 != 0);
        self.add = self.add.wrapping_add(other.add);
        self
    }
}

/// What the pass knows of a value from its one definition.
#[derive(Clone)]
enum Known {
    Nothing,
    Sum(Affine),
    /// The parts a `Combine` made.
    Parts(Vec<Val>),
    /// The part an `Extract` took, of the whole it took it from.
    Part(Val, u8),
    Found(bool),
}

struct Fold {
    known: Vec<Known>,
    copy_of: Vec<Option<Val>>,
    most: Vec<u32>,
}

fn fold_constants(func: &mut Function) {
    let mut fold = Fold::new(func.values.len());
    for bi in 0..func.blocks.len() {
        let old = core::mem::take(&mut func.blocks[bi].insts);
        let mut out = Vec::with_capacity(old.len());
        for mut inst in old {
            inst.op.map_uses(|u| *u = fold.source(&func.values, *u));
            let Some(dst) = inst.dst else {
                out.push(inst);
                continue;
            };
            while let Some(simpler) = fold.simplify(func, &mut out, dst, &inst.op) {
                inst.op = simpler;
            }
            fold.learn(&func.values, dst, &inst.op);
            out.push(inst);
        }
        func.blocks[bi].insts = out;
        func.blocks[bi]
            .term
            .map_uses(|u| *u = fold.source(&func.values, *u));
    }
}

fn dword(values: &[ValInfo], v: Val) -> bool {
    let info = values[v.0 as usize];
    info.width == 1 && matches!(info.bank, Bank::Sgpr | Bank::Vgpr)
}

impl Fold {
    fn new(values: usize) -> Self {
        Self {
            known: vec![Known::Nothing; values],
            copy_of: vec![None; values],
            most: vec![u32::MAX; values],
        }
    }

    fn learned(func: &Function) -> Self {
        let mut fold = Self::new(func.values.len());
        for inst in func.blocks.iter().flat_map(|b| &b.insts) {
            if let Some(dst) = inst.dst {
                fold.learn(&func.values, dst, &inst.op);
            }
        }
        fold
    }

    fn emit(&mut self, func: &mut Function, out: &mut Vec<Inst>, info: ValInfo, op: Op) -> Val {
        let v = func.new_val(info);
        self.known.push(Known::Nothing);
        self.copy_of.push(None);
        self.most.push(u32::MAX);
        self.learn(&func.values, v, &op);
        out.push(Inst { dst: Some(v), op });
        v
    }

    fn emit_const(&mut self, func: &mut Function, out: &mut Vec<Inst>, c: u32) -> Val {
        self.emit(func, out, ValInfo::S1, Op::Const(c))
    }

    fn known(&self, v: Val) -> &Known {
        &self.known[v.0 as usize]
    }

    fn sum(&self, mut v: Val) -> Affine {
        loop {
            match (self.known(v), self.copy_of[v.0 as usize]) {
                (Known::Sum(sum), _) => return sum.clone(),
                (_, Some(src)) => v = src,
                (_, None) => return Affine::of(v),
            }
        }
    }

    fn constant(&self, v: Val) -> Option<u32> {
        match self.known(v) {
            Known::Sum(sum) if sum.terms.is_empty() => Some(sum.add),
            _ => None,
        }
    }

    /// True when splitting `low` out of `sum` cannot change 32-bit carry into a wider address.
    fn carries_none(&self, sum: &Affine, low: u32) -> bool {
        let terms = sum.terms.iter();
        let most = terms.fold(u64::from(sum.add), |most, &(v, by)| {
            most.saturating_add(u64::from(by) * u64::from(self.most[v.0 as usize]))
        });
        let fits = most <= u64::from(u32::MAX);
        let zeros = sum.terms.iter().map(|term| term.1.trailing_zeros()).min();
        let under = zeros.is_some_and(|zeros| (sum.add ^ low) >> zeros == 0);
        low <= sum.add && (fits || under)
    }

    /// The value `v` copies, through every copy within its bank.
    fn source(&self, values: &[ValInfo], mut v: Val) -> Val {
        while let Some(src) = self.copy_of[v.0 as usize]
            && values[src.0 as usize].bank == values[v.0 as usize].bank
        {
            v = src;
        }
        v
    }

    fn whole(&self, values: &[ValInfo], dst: Val, parts: &[Val]) -> Option<Val> {
        let &Known::Part(whole, 0) = self.known(*parts.first()?) else {
            return None;
        };
        let in_order = (0..).zip(parts).all(|(k, &p)| match *self.known(p) {
            Known::Part(of, at) => (of, at) == (whole, k),
            _ => false,
        });
        (in_order && values[whole.0 as usize] == values[dst.0 as usize]).then_some(whole)
    }

    fn summed(&self, values: &[ValInfo], dst: Val, op: &Op) -> Option<Affine> {
        let mut dwords = dword(values, dst);
        op.visit_uses(|u| dwords &= dword(values, u));
        if !dwords {
            return None;
        }
        let sum = match *op {
            Op::Bin(BinOp::Add, a, b) => self.sum(a).plus(self.sum(b)),
            Op::Bin(BinOp::Sub, a, b) => self.sum(a).plus(self.sum(b).times(u32::MAX)),
            Op::Bin(BinOp::Mul, a, b) => match (self.constant(a), self.constant(b)) {
                (Some(by), _) => self.sum(b).times(by),
                (None, by) => self.sum(a).times(by?),
            },
            Op::Bin(BinOp::Shl, a, by) => self.sum(a).times(1 << (self.constant(by)? & 31)),
            Op::VLshlAddU32 { a, shift, b } => {
                self.sum(a).times(1 << (shift & 31)).plus(self.sum(b))
            }
            _ => return None,
        };
        (sum.terms.len() <= MOST_TERMS).then_some(sum)
    }

    /// An op that computes what `op` does more simply, if there is one.
    fn simplify(
        &mut self,
        func: &mut Function,
        out: &mut Vec<Inst>,
        dst: Val,
        op: &Op,
    ) -> Option<Op> {
        let bank = func.values[dst.0 as usize].bank;
        match *op {
            Op::Copy(s) => Some(Op::Const(self.constant(s)?)),
            Op::Un(UnOp::CvtF32F16, h) => Some(Op::Const(single_of_half(self.constant(h)?))),
            Op::Extract(tup, idx) => match self.known(tup) {
                Known::Parts(parts) => Some(Op::Copy(*parts.get(idx as usize)?)),
                _ => None,
            },
            Op::Select {
                cond,
                if_true,
                if_false,
            } => {
                let &Known::Found(found) = self.known(cond) else {
                    return None;
                };
                let picked = if found { if_true } else { if_false };
                let fits = func.values[picked.0 as usize] == func.values[dst.0 as usize];
                (fits || bank != Bank::Vcc && self.constant(picked).is_some())
                    .then_some(Op::Copy(picked))
            }
            Op::Bin(bin, a, b) => self.simplify_bin(func, out, dst, bin, a, b),
            _ => None,
        }
    }

    fn simplify_bin(
        &mut self,
        func: &mut Function,
        out: &mut Vec<Inst>,
        dst: Val,
        bin: BinOp,
        a: Val,
        b: Val,
    ) -> Option<Op> {
        let bank = func.values[dst.0 as usize].bank;
        let (ca, cb) = (self.constant(a), self.constant(b));
        let bitwise = matches!(bin, BinOp::And | BinOp::Or | BinOp::Xor);
        if let (Some(x), Some(y)) = (ca, cb) {
            let whole = func.values[dst.0 as usize].width == 1 || bitwise;
            return fold_bin_const(bank, bin, x, y)
                .filter(|_| whole)
                .map(Op::Const);
        }
        if a == b && func.values[dst.0 as usize].width == 1 {
            match bin {
                BinOp::Sub | BinOp::Xor => return Some(Op::Const(0)),
                BinOp::And | BinOp::Or => return Some(Op::Copy(a)),
                _ => {}
            }
        }
        match (bin, ca, cb) {
            (BinOp::Mul | BinOp::And, Some(0), _) | (BinOp::Mul | BinOp::And, _, Some(0)) => {
                Some(Op::Const(0))
            }
            (BinOp::Or, Some(u32::MAX), _) | (BinOp::Or, _, Some(u32::MAX)) => {
                Some(Op::Const(u32::MAX))
            }
            (BinOp::Add | BinOp::Or | BinOp::Xor, Some(0), None)
            | (BinOp::Mul, Some(1), None)
            | (BinOp::And, Some(u32::MAX), None) => Some(Op::Copy(b)),
            (
                BinOp::Add
                | BinOp::Sub
                | BinOp::Or
                | BinOp::Xor
                | BinOp::Shl
                | BinOp::Lshr
                | BinOp::Ashr,
                None,
                Some(0),
            )
            | (BinOp::Mul, None, Some(1))
            | (BinOp::And, None, Some(u32::MAX)) => Some(Op::Copy(a)),
            (BinOp::Add | BinOp::Sub, _, _) => self.one_step(func, out, dst, &Op::Bin(bin, a, b)),
            (BinOp::Mul, Some(m), None) | (BinOp::Mul, None, Some(m)) if m.is_power_of_two() => {
                let x = if ca.is_some() { b } else { a };
                let sh = self.emit_const(func, out, m.trailing_zeros());
                Some(Op::Bin(BinOp::Shl, x, sh))
            }
            (BinOp::Mul, Some(m), None) | (BinOp::Mul, None, Some(m))
                if bank == Bank::Vgpr && matches!(m, 3 | 5 | 9 | 17) =>
            {
                let x = if ca.is_some() { b } else { a };
                Some(Op::VLshlAddU32 {
                    a: x,
                    shift: (m - 1).trailing_zeros() as u8,
                    b: x,
                })
            }
            _ => None,
        }
    }

    fn one_step(
        &mut self,
        func: &mut Function,
        out: &mut Vec<Inst>,
        dst: Val,
        op: &Op,
    ) -> Option<Op> {
        let sum = self.summed(&func.values, dst, op)?;
        let &[(x, 1)] = &sum.terms[..] else {
            return sum.terms.is_empty().then_some(Op::Const(sum.add));
        };
        let mut direct = false;
        op.visit_uses(|u| direct |= u == x);
        let bank = func.values[dst.0 as usize].bank;
        if direct || bank != Bank::Vgpr && func.values[x.0 as usize].bank != bank {
            return None;
        }
        if sum.add == 0 {
            return Some(Op::Copy(x));
        }
        let add = self.emit_const(func, out, sum.add);
        Some(Op::Bin(BinOp::Add, x, add))
    }

    /// Records what `op`, as simple as it will get, says of `dst`.
    fn learn(&mut self, values: &[ValInfo], dst: Val, op: &Op) {
        let known = match *op {
            Op::Const(c) => Known::Sum(Affine::constant(c)),
            Op::Copy(s) => {
                self.copy_of[dst.0 as usize] = Some(s);
                self.known(s).clone()
            }
            Op::Combine(ref parts) => {
                if let Some(whole) = self.whole(values, dst, parts) {
                    self.copy_of[dst.0 as usize] = Some(whole);
                }
                Known::Parts(parts.clone())
            }
            Op::Extract(tup, idx) => Known::Part(tup, idx),
            Op::Cmp(cmp, a, b) => match (self.constant(a), self.constant(b)) {
                (Some(x), Some(y)) => found(cmp, x, y).map_or(Known::Nothing, Known::Found),
                _ => Known::Nothing,
            },
            _ => (self.summed(values, dst, op)).map_or(Known::Nothing, Known::Sum),
        };
        self.known[dst.0 as usize] = known;
        let top = most(op, |v| self.most[v.0 as usize], |v| self.constant(v));
        self.most[dst.0 as usize] = top;
    }
}

fn most(op: &Op, of: impl Fn(Val) -> u32, k: impl Fn(Val) -> Option<u32>) -> u32 {
    let below = |bits: u32| 1u32.checked_shl(bits).map_or(u32::MAX, |b| b - 1);
    match *op {
        Op::Const(c) => c,
        Op::LaneId => 63,
        Op::Un(UnOp::BitCount, _) => 64,
        Op::Copy(x) => of(x),
        Op::BfeU32 { width, .. } => below(width.into()),
        Op::Bin(BinOp::And | BinOp::MinU, x, y) => of(x).min(of(y)),
        Op::Bin(BinOp::Or | BinOp::Xor, x, y) => below(32 - (of(x) | of(y)).leading_zeros()),
        Op::Bin(BinOp::MaxU, x, y) => of(x).max(of(y)),
        Op::Bin(BinOp::Lshr, x, by) => k(by).map_or(of(x), |by| of(x) >> (by & 31)),
        Op::Select {
            if_true, if_false, ..
        } => of(if_true).max(of(if_false)),
        Op::SLoad { part, .. }
        | Op::BufferLoad { part, .. }
        | Op::GlobalLoad { part, .. }
        | Op::ScratchLoad { part, .. }
        | Op::DsLoad { part, .. } => match part {
            Part::Byte => 0xff,
            Part::Half => 0xffff,
            Part::Dwords => u32::MAX,
        },
        _ => u32::MAX,
    }
}

fn fold_bin_const(bank: Bank, bin: BinOp, x: u32, y: u32) -> Option<u32> {
    Some(match bin {
        BinOp::Add => x.wrapping_add(y),
        BinOp::Sub => x.wrapping_sub(y),
        BinOp::Mul => x.wrapping_mul(y),
        BinOp::And => x & y,
        BinOp::Or => x | y,
        BinOp::Xor => x ^ y,
        BinOp::Shl => x.wrapping_shl(y & 31),
        BinOp::Lshr => x.wrapping_shr(y & 31),
        BinOp::Ashr => ((x as i32).wrapping_shr(y & 31)) as u32,
        BinOp::MinI => (x as i32).min(y as i32) as u32,
        BinOp::MaxI => (x as i32).max(y as i32) as u32,
        BinOp::MinU => x.min(y),
        BinOp::MaxU => x.max(y),
        BinOp::AddF if bank == Bank::Vgpr => (f32::from_bits(x) + f32::from_bits(y)).to_bits(),
        BinOp::MulF if bank == Bank::Vgpr => (f32::from_bits(x) * f32::from_bits(y)).to_bits(),
        _ => return None,
    })
}

fn found(cmp: CmpOp, x: u32, y: u32) -> Option<bool> {
    let (i, j) = (x as i32, y as i32);
    Some(match cmp {
        CmpOp::EqI32 | CmpOp::EqU32 => x == y,
        CmpOp::NeI32 | CmpOp::NeU32 => x != y,
        CmpOp::LtI32 => i < j,
        CmpOp::LeI32 => i <= j,
        CmpOp::GtI32 => i > j,
        CmpOp::GeI32 => i >= j,
        CmpOp::LtU32 => x < y,
        CmpOp::LeU32 => x <= y,
        CmpOp::GtU32 => x > y,
        CmpOp::GeU32 => x >= y,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Byte {
    Zero,
    Of(Val, u8),
    Unknown,
}

type Bytes = [Byte; 4];

fn own(v: Val) -> Bytes {
    [0, 1, 2, 3].map(|k| Byte::Of(v, k))
}

fn shifted(x: Bytes, by: i32, fill: Byte) -> Bytes {
    core::array::from_fn(|i| {
        let from = i as i32 - by;
        if (0..4).contains(&from) {
            x[from as usize]
        } else {
            fill
        }
    })
}

fn kept(x: Bytes, keep: impl Fn(usize) -> bool, fill: Byte) -> Bytes {
    core::array::from_fn(|i| if keep(i) { x[i] } else { fill })
}

fn bytes_of(op: &Op, of: impl Fn(Val) -> Bytes, k: impl Fn(Val) -> Option<u32>) -> Option<Bytes> {
    let byte = |c: u32, i: usize| c >> (8 * i) & 0xff;
    let whole = |bits: u32| bits.is_multiple_of(8) && bits < 32;
    match *op {
        Op::Const(c) => Some(kept([Byte::Zero; 4], |i| byte(c, i) == 0, Byte::Unknown)),
        Op::Copy(x) => Some(of(x)),
        Op::Bin(BinOp::And, x, y) => {
            let (x, m) = match (k(x), k(y)) {
                (_, Some(m)) => (x, m),
                (m, None) => (y, m?),
            };
            let bytewise = (0..4).all(|i| matches!(byte(m, i), 0 | 0xff));
            bytewise.then(|| kept(of(x), |i| byte(m, i) != 0, Byte::Zero))
        }
        Op::Bin(op @ (BinOp::Shl | BinOp::Lshr | BinOp::Ashr), x, by) => {
            let by = k(by).filter(|&b| whole(b))? as i32 / 8;
            Some(match op {
                BinOp::Shl => shifted(of(x), by, Byte::Zero),
                BinOp::Lshr => shifted(of(x), -by, Byte::Zero),
                _ => shifted(of(x), -by, Byte::Unknown),
            })
        }
        Op::BfeU32 { src, offset, width } | Op::BfeI32 { src, offset, width } => {
            let (offset, width) = (u32::from(offset), u32::from(width));
            if !(whole(offset) && width.is_multiple_of(8) && offset + width <= 32) {
                return None;
            }
            let fill = if matches!(op, Op::BfeU32 { .. }) {
                Byte::Zero
            } else {
                Byte::Unknown
            };
            let low = shifted(of(src), -(offset as i32 / 8), Byte::Zero);
            Some(kept(low, |i| i < width as usize / 8, fill))
        }
        Op::Bin(BinOp::Or, x, y) => {
            let (x, y) = (of(x), of(y));
            Some(core::array::from_fn(|i| match (x[i], y[i]) {
                (Byte::Zero, b) | (b, Byte::Zero) => b,
                (a, b) if a == b => a,
                _ => Byte::Unknown,
            }))
        }
        // A sum of two words that share no byte is their or.
        Op::VLshlAddU32 { a, shift, b } if whole(shift.into()) => {
            let (x, y) = (shifted(of(a), i32::from(shift) / 8, Byte::Zero), of(b));
            (0..4)
                .all(|i| x[i] == Byte::Zero || y[i] == Byte::Zero)
                .then(|| core::array::from_fn(|i| if x[i] == Byte::Zero { y[i] } else { x[i] }))
        }
        _ => None,
    }
}

/// The low bytes a narrow load fills. The card zeroes the rest.
fn loaded_bytes(op: &Op) -> Option<usize> {
    let (Op::SLoad { part, .. }
    | Op::BufferLoad { part, .. }
    | Op::GlobalLoad { part, .. }
    | Op::ScratchLoad { part, .. }
    | Op::DsLoad { part, .. }) = *op
    else {
        return None;
    };
    match part {
        Part::Dwords => None,
        Part::Half => Some(2),
        Part::Byte => Some(1),
    }
}

fn bytes_reassembled(func: &mut Function) {
    let n = func.values.len();
    let mut konst: Vec<Option<u32>> = vec![None; n];
    let mut bytes: Vec<Option<Bytes>> = vec![None; n];
    let own_unknown = |b: Bytes, dst: Val| {
        core::array::from_fn(|i| match b[i] {
            Byte::Unknown => Byte::Of(dst, i as u8),
            x => x,
        })
    };
    for blk in &mut func.blocks {
        for phi in &blk.phis {
            let of = |v: Val| bytes[v.0 as usize].unwrap_or_else(|| own(v));
            let mut ways = phi.incoming.iter().map(|&(_, v)| of(v));
            let first = ways.next().unwrap_or_else(|| own(phi.dst));
            let common = ways.fold(first, |c, w| kept(c, |i| c[i] == w[i], Byte::Unknown));
            bytes[phi.dst.0 as usize] = Some(own_unknown(common, phi.dst));
        }
        for inst in &mut blk.insts {
            let Some(d) = inst.dst.filter(|d| func.values[d.0 as usize].width == 1) else {
                continue;
            };
            if let Op::Const(c) = inst.op {
                konst[d.0 as usize] = Some(c);
            }
            let of = |v: Val| bytes[v.0 as usize].unwrap_or_else(|| own(v));
            let found = match loaded_bytes(&inst.op) {
                Some(n) => Some(kept(own(d), |i| i < n, Byte::Zero)),
                None => bytes_of(&inst.op, of, |v| konst[v.0 as usize]),
            };
            let Some(found) = found else { continue };
            let found = own_unknown(found, d);
            let whole = found
                .iter()
                .find_map(|b| match *b {
                    Byte::Of(w, _) => Some(w),
                    _ => None,
                })
                .filter(|&w| w != d && found == of(w));
            bytes[d.0 as usize] = Some(found);
            let Some(w) = whole else { continue };
            let (wi, di) = (&func.values[w.0 as usize], &func.values[d.0 as usize]);
            let fits = wi.width == 1 && (di.bank == Bank::Vgpr || wi.bank == di.bank);
            if fits {
                inst.op = Op::Copy(w);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Global {
        base: Option<Val>,
        addr: Val,
        coherent: bool,
    },
    Buffer {
        rsrc: Val,
        voff: Option<Val>,
        coherent: bool,
    },
    Ds {
        vaddr: Val,
    },
    Scratch {
        voff: Option<Val>,
    },
    Smem {
        base: Val,
        soffset: Option<Val>,
        coherent: bool,
    },
}

impl Place {
    fn word(self) -> Option<Val> {
        match self {
            Self::Global { base, addr, .. } => base.map(|_| addr),
            Self::Buffer { voff: word, .. }
            | Self::Scratch { voff: word }
            | Self::Smem { soffset: word, .. } => word,
            Self::Ds { vaddr } => Some(vaddr),
        }
    }

    fn at(self, word: Option<Val>) -> Option<Self> {
        Some(match self {
            Self::Global { base, coherent, .. } => Self::Global {
                base,
                addr: word?,
                coherent,
            },
            Self::Buffer { rsrc, coherent, .. } => Self::Buffer {
                rsrc,
                voff: word,
                coherent,
            },
            Self::Ds { .. } => Self::Ds { vaddr: word? },
            Self::Scratch { .. } => Self::Scratch { voff: word },
            Self::Smem { base, coherent, .. } => Self::Smem {
                base,
                soffset: word,
                coherent,
            },
        })
    }

    /// Buffer and LDS add offsets in 32 bits; global, scratch, and SMEM zero-extend first.
    fn wraps(self) -> bool {
        match self {
            Self::Buffer { .. } | Self::Ds { .. } => true,
            Self::Global { .. } | Self::Scratch { .. } | Self::Smem { .. } => false,
        }
    }

    fn bank(self) -> Bank {
        match self {
            Self::Smem { .. } => Bank::Sgpr,
            Self::Global { .. } | Self::Buffer { .. } | Self::Ds { .. } | Self::Scratch { .. } => {
                Bank::Vgpr
            }
        }
    }

    fn valid_offset(self, off: i64) -> bool {
        match self {
            Self::Global { .. } => (-(1 << 23)..(1 << 23)).contains(&off),
            Self::Buffer { .. } => (0..(1 << 24)).contains(&off),
            Self::Ds { .. } => (0..=i64::from(u16::MAX)).contains(&off),
            Self::Scratch { .. } | Self::Smem { .. } => (0..(1 << 23)).contains(&off),
        }
    }

    fn valid_span(self, bytes: u32) -> Option<(Part, u8)> {
        match (self, bytes) {
            (
                Self::Global { .. } | Self::Buffer { .. } | Self::Ds { .. } | Self::Scratch { .. },
                2,
            ) => Some((Part::Half, 1)),
            (_, 4) => Some((Part::Dwords, 1)),
            (_, 8) => Some((Part::Dwords, 2)),
            (_, 12) => Some((Part::Dwords, 3)),
            (_, 16) => Some((Part::Dwords, 4)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Access {
    place: Place,
    offset: i64,
    part: Part,
    width: u8,
    data: Option<Val>,
}

fn part_bytes(part: Part, width: u8) -> u32 {
    match part {
        Part::Byte => 1,
        Part::Half => 2,
        Part::Dwords => 4 * u32::from(width),
    }
}

fn access(op: &Op) -> Option<Access> {
    let moved = |place, offset: i64, part, width, data| Access {
        place,
        offset,
        part,
        width,
        data,
    };
    Some(match *op {
        Op::GlobalLoad {
            base,
            addr,
            offset,
            width,
            part,
            coherent,
        } => {
            let place = Place::Global {
                base,
                addr,
                coherent,
            };
            moved(place, offset.into(), part, width, None)
        }
        Op::GlobalStore {
            base,
            addr,
            data,
            offset,
            width,
            part,
            coherent,
        } => {
            let place = Place::Global {
                base,
                addr,
                coherent,
            };
            moved(place, offset.into(), part, width, Some(data))
        }
        Op::BufferLoad {
            rsrc,
            voff,
            offset,
            width,
            part,
            coherent,
        } => {
            let place = Place::Buffer {
                rsrc,
                voff,
                coherent,
            };
            moved(place, offset.into(), part, width, None)
        }
        Op::BufferStore {
            rsrc,
            voff,
            data,
            offset,
            width,
            part,
            coherent,
        } => {
            let place = Place::Buffer {
                rsrc,
                voff,
                coherent,
            };
            moved(place, offset.into(), part, width, Some(data))
        }
        Op::DsLoad {
            vaddr,
            offset,
            width,
            part,
        } => moved(Place::Ds { vaddr }, offset.into(), part, width, None),
        Op::DsStore {
            vaddr,
            data,
            offset,
            width,
            part,
        } => moved(Place::Ds { vaddr }, offset.into(), part, width, Some(data)),
        Op::ScratchLoad {
            voff,
            offset,
            width,
            part,
        } => moved(Place::Scratch { voff }, offset.into(), part, width, None),
        Op::ScratchStore {
            voff,
            data,
            offset,
            width,
            part,
        } => moved(
            Place::Scratch { voff },
            offset.into(),
            part,
            width,
            Some(data),
        ),
        Op::SLoad {
            base,
            soffset,
            offset,
            width,
            part,
            coherent,
        } => {
            let place = Place::Smem {
                base,
                soffset,
                coherent,
            };
            moved(place, offset.into(), part, width, None)
        }
        _ => return None,
    })
}

impl Access {
    fn bytes(&self) -> u32 {
        part_bytes(self.part, self.width)
    }

    fn op(self) -> Op {
        let Self {
            offset,
            part,
            width,
            ..
        } = self;
        match (self.place, self.data) {
            (
                Place::Global {
                    base,
                    addr,
                    coherent,
                },
                None,
            ) => Op::GlobalLoad {
                base,
                addr,
                offset: offset as i32,
                width,
                part,
                coherent,
            },
            (
                Place::Global {
                    base,
                    addr,
                    coherent,
                },
                Some(data),
            ) => Op::GlobalStore {
                base,
                addr,
                data,
                offset: offset as i32,
                width,
                part,
                coherent,
            },
            (
                Place::Buffer {
                    rsrc,
                    voff,
                    coherent,
                },
                None,
            ) => Op::BufferLoad {
                rsrc,
                voff,
                offset: offset as u32,
                width,
                part,
                coherent,
            },
            (
                Place::Buffer {
                    rsrc,
                    voff,
                    coherent,
                },
                Some(data),
            ) => Op::BufferStore {
                rsrc,
                voff,
                data,
                offset: offset as u32,
                width,
                part,
                coherent,
            },
            (Place::Ds { vaddr }, None) => Op::DsLoad {
                vaddr,
                offset: offset as u16,
                width,
                part,
            },
            (Place::Ds { vaddr }, Some(data)) => Op::DsStore {
                vaddr,
                data,
                offset: offset as u16,
                width,
                part,
            },
            (Place::Scratch { voff }, None) => Op::ScratchLoad {
                voff,
                offset: offset as i32,
                width,
                part,
            },
            (Place::Scratch { voff }, Some(data)) => Op::ScratchStore {
                voff,
                data,
                offset: offset as i32,
                width,
                part,
            },
            (
                Place::Smem {
                    base,
                    soffset,
                    coherent,
                },
                _,
            ) => Op::SLoad {
                base,
                soffset,
                offset: offset as i32,
                width,
                part,
                coherent,
            },
        }
    }
}

fn scc_held(blk: &Block, values: &[ValInfo]) -> Vec<bool> {
    let n = blk.insts.len();
    let mut held = vec![false; n];
    for (made, inst) in blk.insts.iter().enumerate() {
        let scc = |d: &Val| values[d.0 as usize].bank == Bank::Scc;
        let Some(flag) = inst.dst.filter(scc) else {
            continue;
        };
        let reads = |op: &Op| {
            let mut reads = false;
            op.visit_uses(|u| reads |= u == flag);
            reads
        };
        let mut leaves = false;
        blk.term.visit_uses(|u| leaves |= u == flag);
        let until = match blk.insts.iter().rposition(|i| reads(&i.op)) {
            Some(last) if !leaves => last + 1,
            _ => n,
        };
        held[made + 1..until.max(made + 1)].fill(true);
    }
    held
}

struct Chain {
    root: [Val; 2],
    steps: Vec<Step>,
}

struct Step {
    word: Val,
    sum: Val,
}

#[derive(Clone, Copy)]
enum Pair {
    Whole(Val),
    Halves([Val; 2]),
}

struct Split {
    from: Pair,
    more: Vec<Val>,
    word: Option<Val>,
    offset: i64,
    uniform: bool,
}

struct Sums<'a> {
    def: &'a [Option<Op>],
    values: &'a [ValInfo],
}

impl Sums<'_> {
    fn op(&self, v: Val) -> Option<&Op> {
        self.def[v.0 as usize].as_ref()
    }

    fn uniform(&self, v: Val) -> bool {
        self.values[v.0 as usize].bank == Bank::Sgpr
    }

    fn konst(&self, v: Val) -> Option<u32> {
        match self.op(v) {
            Some(&Op::Const(k)) => Some(k),
            _ => None,
        }
    }

    fn scalar(&self, v: Val) -> Val {
        match self.op(v) {
            Some(&Op::Copy(s)) if self.uniform(s) => s,
            _ => v,
        }
    }

    fn halves(&self, [lo, hi]: [Val; 2]) -> Option<Val> {
        match (self.op(lo), self.op(hi)) {
            (Some(&Op::Extract(s, 0)), Some(&Op::Extract(t, 1))) if s == t => Some(s),
            _ => None,
        }
    }

    fn widened(&self, sum: Val) -> Option<([Val; 2], Val)> {
        let Some(&Op::AddU64(a, b)) = self.op(sum) else {
            return None;
        };
        let sides = [(a, b), (b, a)].into_iter();
        let mut widened = sides.filter(|&(_, [_, high])| self.konst(high) == Some(0));
        widened.next().map(|(x, [y, _])| (x, y))
    }

    fn chain(&self, addr: Val) -> Option<Chain> {
        let (mut root, mut sum) = match self.op(addr) {
            Some(Op::Combine(parts)) => {
                let &[lo, hi] = &parts[..] else { return None };
                let root = [lo, hi].map(|v| self.scalar(v));
                (Some(root), self.halves(root))
            }
            Some(Op::AddU64(..)) => (None, Some(addr)),
            _ => return None,
        };
        let mut steps = Vec::new();
        while let Some(at) = sum
            && let Some((x, y)) = self.widened(at)
        {
            let word = self.scalar(y);
            steps.push(Step { word, sum: at });
            let x = x.map(|v| self.scalar(v));
            root = Some(x);
            sum = self.halves(x);
        }
        steps.reverse();
        Some(Chain { root: root?, steps })
    }

    fn bytes(&self, step: &Step) -> Option<i64> {
        let small = self.konst(step.word).filter(|&c| c < 1 << 23);
        small.map(i64::from)
    }

    fn split(&self, chain: &Chain, offset: i64) -> Option<Split> {
        let Chain { root, steps } = chain;
        let word = |k: usize| self.bytes(&steps[k]).is_none();
        let apart = |&k: &usize| word(k) && !self.uniform(steps[k].word);
        let lanes: Vec<usize> = (0..steps.len()).filter(apart).collect();
        let uniform = root.iter().all(|&v| self.uniform(v)) && lanes.len() <= 1;
        let pick = match lanes.first() {
            Some(&k) if uniform => Some(k),
            _ if uniform => (0..steps.len()).rev().find(|&k| word(k)),
            _ => None,
        };
        let constant = (steps.iter().rev()).take_while(|s| self.bytes(s).is_some());
        let kept = match pick {
            Some(k) => Some(k).filter(|&k| self.shared(steps, k)).unwrap_or(0),
            None if uniform => 0,
            None => steps.len() - constant.count(),
        };
        if !uniform && kept == steps.len() {
            return None;
        }
        let from = match kept.checked_sub(1) {
            Some(below) => Pair::Whole(steps[below].sum),
            None => Pair::Halves(*root),
        };
        let rest = || (kept..steps.len()).filter(|&k| Some(k) != pick);
        let more = rest().filter(|&k| word(k)).map(|k| steps[k].word);
        let bytes: i64 = rest().filter_map(|k| self.bytes(&steps[k])).sum();
        Some(Split {
            from,
            more: more.collect(),
            word: pick.map(|k| steps[k].word),
            offset: offset + bytes,
            uniform,
        })
    }

    fn shared(&self, steps: &[Step], k: usize) -> bool {
        let below = k.checked_sub(1).map(|below| steps[below].sum);
        below.is_some_and(|sum| self.values[sum.0 as usize] == ValInfo::sgpr(2))
    }

    fn plan(&self, op: &Op) -> Option<Split> {
        match *op {
            Op::GlobalLoad {
                base: None,
                addr,
                offset,
                ..
            }
            | Op::GlobalStore {
                base: None,
                addr,
                offset,
                ..
            }
            | Op::GlobalAtomic {
                base: None,
                addr,
                offset,
                ..
            } => {
                let split = self.split(&self.chain(addr)?, offset.into())?;
                (-(1 << 23)..1 << 23)
                    .contains(&split.offset)
                    .then_some(split)
            }
            Op::SLoad {
                base,
                soffset: None,
                offset,
                ..
            } if self.values[base.0 as usize].width == 2 => {
                let chain = self.chain(base)?;
                let split = self.split(&chain, offset.into())?;
                let scalar = split.uniform && split.word.is_none_or(|w| self.uniform(w));
                let fits = (0..1 << 23).contains(&split.offset);
                (scalar && fits && !chain.steps.is_empty()).then_some(split)
            }
            _ => None,
        }
    }
}

struct Maker<'a> {
    func: &'a mut Function,
    out: Vec<Inst>,
    made: BTreeMap<(ValInfo, Op), Val>,
}

impl Maker<'_> {
    fn emit(&mut self, info: ValInfo, op: Op) -> Val {
        let Self { func, out, made } = self;
        *made.entry((info, op)).or_insert_with_key(|(_, op)| {
            let v = func.new_val(info);
            out.push(Inst {
                dst: Some(v),
                op: op.clone(),
            });
            v
        })
    }

    fn pair(&mut self, from: Pair, bank: Bank) -> Val {
        match from {
            Pair::Whole(v) => v,
            Pair::Halves(parts) => self.emit(ValInfo { bank, width: 2 }, Op::Combine(parts.into())),
        }
    }

    fn base(&mut self, split: &Split) -> Val {
        let mut base = self.pair(split.from, Bank::Sgpr);
        for &word in &split.more {
            let halves = [0, 1].map(|k| self.emit(ValInfo::S1, Op::Extract(base, k)));
            let zero = self.emit(ValInfo::S1, Op::Const(0));
            base = self.emit(ValInfo::sgpr(2), Op::AddU64(halves, [word, zero]));
        }
        base
    }

    fn readdress(&mut self, op: &mut Op, split: &Split) {
        if let Op::SLoad {
            base,
            soffset,
            offset,
            ..
        } = op
        {
            *base = self.base(split);
            *soffset = split.word;
            *offset = split.offset as i32;
            return;
        }
        let (shared, word) = if split.uniform {
            let lanes = |w: &Val| self.func.values[w.0 as usize].bank == Bank::Vgpr;
            let word = match split.word {
                Some(w) if lanes(&w) => w,
                Some(w) => self.emit(ValInfo::V1, Op::Copy(w)),
                None => self.emit(ValInfo::V1, Op::Const(0)),
            };
            (Some(self.base(split)), word)
        } else {
            (None, self.pair(split.from, Bank::Vgpr))
        };
        if let Some(GlobalAddrMut { base, addr, offset }) = op.global_address() {
            *base = shared;
            *addr = word;
            *offset = split.offset as i32;
        }
    }
}

fn split_addresses(func: &mut Function) {
    let mut def: Vec<Option<Op>> = vec![None; func.values.len()];
    for inst in func.blocks.iter().flat_map(|b| &b.insts) {
        if let Some(d) = inst.dst {
            def[d.0 as usize] = Some(inst.op.clone());
        }
    }
    for b in 0..func.blocks.len() {
        let held = scc_held(&func.blocks[b], &func.values);
        let old = core::mem::take(&mut func.blocks[b].insts);
        let sums = Sums {
            def: &def,
            values: &func.values,
        };
        let plans: Vec<Option<Split>> = old.iter().map(|i| sums.plan(&i.op)).collect();
        let mut maker = Maker {
            func,
            out: Vec::with_capacity(old.len()),
            made: BTreeMap::new(),
        };
        for (i, (mut inst, plan)) in old.into_iter().zip(plans).enumerate() {
            if let Some(split) = plan.filter(|s| s.more.is_empty() || !held[i]) {
                maker.readdress(&mut inst.op, &split);
            }
            if inst.op.writes_exec() {
                maker.made.clear();
            }
            maker.out.push(inst);
        }
        let out = maker.out;
        func.blocks[b].insts = out;
    }
}

#[derive(Clone, Copy)]
struct Anchor {
    reg: Val,
    add: u32,
}

#[derive(Default)]
struct Near {
    least: BTreeMap<Terms, u32>,
    holds: BTreeMap<(Bank, Affine), Val>,
    anchors: BTreeMap<(Bank, Terms), Anchor>,
}

struct Sharing<'a> {
    func: &'a mut Function,
    fold: Fold,
    out: Vec<Inst>,
    near: Near,
}

impl Sharing<'_> {
    fn stretch(&mut self, rest: &[Inst]) {
        self.near = Near::default();
        let stretch = rest.iter().take_while(|i| !i.op.writes_exec());
        let words = stretch.filter_map(|i| access(&i.op)?.place.word());
        for word in words {
            let sum = self.fold.sum(word);
            let least = self.near.least.entry(sum.terms).or_insert(sum.add);
            if (sum.add as i32) < (*least as i32) {
                *least = sum.add;
            }
        }
    }

    fn holds(&self, bank: Bank, terms: &Terms, add: u32) -> Option<Val> {
        if let (&[(v, 1)], 0) = (&terms[..], add)
            && self.func.values[v.0 as usize].bank == bank
        {
            return Some(v);
        }
        let sum = Affine {
            terms: terms.clone(),
            add,
        };
        self.near.holds.get(&(bank, sum)).copied()
    }

    fn anchor(&mut self, bank: Bank, sum: &Affine, word: Val, may_sum: bool) -> Option<Anchor> {
        let key = (bank, sum.terms.clone());
        if let Some(&anchor) = self.near.anchors.get(&key) {
            return Some(anchor);
        }
        let least = *self.near.least.get(&sum.terms)?;
        let low = if (least as i32) < 0 { least } else { 0 };
        let at_hand = [low, least].into_iter().find_map(|add| {
            let reg = self.holds(bank, &sum.terms, add)?;
            Some(Anchor { reg, add })
        });
        let anchor = match at_hand {
            Some(anchor) => anchor,
            None if sum.add == least => Anchor {
                reg: word,
                add: least,
            },
            None if may_sum => {
                let Self {
                    func, fold, out, ..
                } = self;
                let back = fold.emit_const(func, out, least.wrapping_sub(sum.add));
                let lower = Op::Bin(BinOp::Add, word, back);
                let reg = fold.emit(func, out, ValInfo { bank, width: 1 }, lower);
                Anchor { reg, add: least }
            }
            None => return None,
        };
        self.near.anchors.insert(key, anchor);
        Some(anchor)
    }

    fn reached(&mut self, a: Access, scc_held: bool) -> Option<Op> {
        let word = a.place.word()?;
        let sum = self.fold.sum(word);
        if sum.terms.is_empty()
            && let Some(place) = a.place.at(None)
        {
            let offset = a.offset + i64::from(sum.add);
            let bare = Access { place, offset, ..a };
            return place.valid_offset(offset).then(|| bare.op());
        }
        let bank = a.place.bank();
        let wraps = a.place.wraps();
        let least = self.near.least.get(&sum.terms).copied();
        let reaches = |low: u32| wraps || self.fold.carries_none(&sum, low);
        let may_sum = !(bank == Bank::Sgpr && scc_held) && least.is_some_and(reaches);
        let anchor = self.anchor(bank, &sum, word, may_sum)?;
        let offset = a.offset + i64::from(sum.add.wrapping_sub(anchor.add));
        let place = a.place.at(Some(anchor.reg))?;
        let sound = wraps || self.fold.carries_none(&sum, anchor.add);
        let near = Access { place, offset, ..a };
        (sound && place.valid_offset(offset)).then(|| near.op())
    }
}

fn share_addresses(func: &mut Function) {
    let mut sharing = Sharing {
        fold: Fold::learned(func),
        func,
        out: Vec::new(),
        near: Near::default(),
    };
    for b in 0..sharing.func.blocks.len() {
        let scc_held = scc_held(&sharing.func.blocks[b], &sharing.func.values);
        let old = core::mem::take(&mut sharing.func.blocks[b].insts);
        let mut fresh = true;
        for (i, inst) in old.iter().enumerate() {
            if core::mem::take(&mut fresh) {
                sharing.stretch(&old[i..]);
            }
            let mut inst = inst.clone();
            if let Some(near) = access(&inst.op).and_then(|a| sharing.reached(a, scc_held[i])) {
                inst.op = near;
            }
            if let Some(d) = inst.dst.filter(|&d| dword(&sharing.func.values, d)) {
                let held = (sharing.func.values[d.0 as usize].bank, sharing.fold.sum(d));
                sharing.near.holds.entry(held).or_insert(d);
            }
            fresh = inst.op.writes_exec();
            sharing.out.push(inst);
        }
        sharing.func.blocks[b].insts = core::mem::take(&mut sharing.out);
    }
}

fn load(op: &Op) -> Option<Access> {
    let whole = |a: &Access| a.place.bank() == Bank::Vgpr || a.part == Part::Dwords;
    access(op).filter(|a| a.data.is_none() && whole(a))
}

fn no_straddle(run: &[(usize, Access)], start: i64) -> bool {
    run.iter().all(|&(_, d)| {
        let rel = (d.offset - start) as u32;
        match d.part {
            Part::Dwords => rel.is_multiple_of(4),
            Part::Half => rel % 4 <= 2,
            Part::Byte => true,
        }
    })
}

fn load_run(insts: &[Inst], i: usize) -> Option<(Vec<usize>, Access)> {
    let first = load(&insts[i].op)?;
    if first.bytes() >= 16 {
        return None;
    }
    let reach = insts[i + 1..].iter().position(|x| x.op.has_side_effects());
    let end = reach.map_or(insts.len(), |n| i + 1 + n);
    let mut start = first.offset;
    let mut len = first.bytes();
    let mut run = vec![(i, first)];
    let mut best: Option<(Vec<usize>, Access)> = None;
    while len < 16 {
        let next = (i + 1..end).find_map(|j| {
            let d = load(&insts[j].op)
                .filter(|d| d.place == first.place && !run.iter().any(|&(k, _)| k == j))?;
            let fits = len + d.bytes() <= 16;
            let after = d.offset == start + i64::from(len);
            let before = d.offset + i64::from(d.bytes()) == start;
            (fits && (after || before)).then_some((j, d))
        });
        let Some((j, d)) = next else { break };
        start = start.min(d.offset);
        len += d.bytes();
        run.push((j, d));
        if first.place.valid_offset(start)
            && let Some((part, width)) = first.place.valid_span(len)
            && no_straddle(&run, start)
        {
            let idxs = run.iter().map(|&(k, _)| k).collect();
            let wide = Access {
                offset: start,
                part,
                width,
                ..first
            };
            best = Some((idxs, wide));
        }
    }
    best
}

/// Unaligned mode (`SH_MEM_CONFIG`) lets a vector load start at any byte.
fn widen_loads(func: &mut Function) {
    for b in 0..func.blocks.len() {
        let mut i = 0;
        while i < func.blocks[b].insts.len() {
            if let Some((run, span)) = load_run(&func.blocks[b].insts, i) {
                let insts = core::mem::take(&mut func.blocks[b].insts);
                func.blocks[b].insts = emit_widened_load(func, insts, &run, span);
            }
            i += 1;
        }
    }
}

fn extract_widened_part(
    func: &mut Function,
    out: &mut Vec<Inst>,
    wide: Val,
    span: &Access,
    d: Access,
    dst: Val,
) {
    let rel = (d.offset - span.offset) as u32;
    let word = (rel / 4) as u8;
    let bit_off = ((rel % 4) * 8) as u8;
    let elem_info = ValInfo {
        bank: span.place.bank(),
        width: 1,
    };
    match d.part {
        Part::Dwords if d.width == 1 => {
            let op = if span.width == 1 {
                Op::Copy(wide)
            } else {
                Op::Extract(wide, word)
            };
            out.push(Inst { dst: Some(dst), op });
        }
        Part::Dwords => {
            let parts: Vec<Val> = (word..word + d.width)
                .map(|k| {
                    let part = func.new_val(elem_info);
                    out.push(Inst {
                        dst: Some(part),
                        op: Op::Extract(wide, k),
                    });
                    part
                })
                .collect();
            out.push(Inst {
                dst: Some(dst),
                op: Op::Combine(parts),
            });
        }
        Part::Byte | Part::Half => {
            let src = if span.width == 1 {
                wide
            } else {
                let part = func.new_val(elem_info);
                out.push(Inst {
                    dst: Some(part),
                    op: Op::Extract(wide, word),
                });
                part
            };
            let bits = if d.part == Part::Byte { 8 } else { 16 };
            out.push(Inst {
                dst: Some(dst),
                op: Op::BfeU32 {
                    src,
                    offset: bit_off,
                    width: bits,
                },
            });
        }
    }
}

fn emit_widened_load(
    func: &mut Function,
    insts: Vec<Inst>,
    run: &[usize],
    span: Access,
) -> Vec<Inst> {
    let wide = func.new_val(ValInfo {
        bank: span.place.bank(),
        width: span.width,
    });
    let mut out = Vec::with_capacity(insts.len() + 2 * run.len());
    for (j, inst) in insts.into_iter().enumerate() {
        let (Some(d), Some(dst)) = (load(&inst.op).filter(|_| run.contains(&j)), inst.dst) else {
            out.push(inst);
            continue;
        };
        if j == run[0] {
            out.push(Inst {
                dst: Some(wide),
                op: span.op(),
            });
        }
        extract_widened_part(func, &mut out, wide, &span, d, dst);
    }
    out
}

pub(crate) fn single_of_half(h: u32) -> u32 {
    let sign = (h & 0x8000) << 16;
    let exp = (h >> 10) & 31;
    let frac = h & 0x3ff;
    sign | match (exp, frac) {
        (0, 0) => 0,
        // A subnormal half is `frac * 2^-24`; shifted up until its top bit
        // is the implied one, it is a normal single.
        (0, _) => {
            let up = frac.leading_zeros() - 21;
            (113 - up) << 23 | (frac << up & 0x3ff) << 13
        }
        (31, _) => 0x7f80_0000 | frac << 13,
        _ => (exp + 112) << 23 | frac << 13,
    }
}

fn looped(succs: &[Vec<BlockId>], preds: &[Vec<usize>], idom: &[usize]) -> Vec<bool> {
    let n = succs.len();
    let mut looped = vec![false; n];
    for latch in (0..n).filter(|&b| idom[b] != UNREACHED) {
        for head in &succs[latch] {
            if !dominates(idom, head.0, latch) {
                continue;
            }
            looped[head.0] = true;
            let mut work = vec![latch];
            while let Some(b) = work.pop() {
                if b != head.0 && !core::mem::replace(&mut looped[b], true) {
                    work.extend(&preds[b]);
                }
            }
        }
    }
    looped
}

/// A load left where the program starts holds its registers across
/// everything before its use.
fn sink_loads(func: &mut Function) {
    let n = func.values.len();
    let (succs, preds) = edges(func);
    let (idom, num) = dominators(&succs, &preds);
    let looped = looped(&succs, &preds, &idom);
    let mut home = vec![UNREACHED; n];
    for (b, blk) in func.blocks.iter().enumerate() {
        for inst in &blk.insts {
            let constant = matches!(
                inst.op,
                Op::SLoad {
                    coherent: false,
                    ..
                }
            );
            if let (Some(d), true) = (inst.dst, constant && idom[b] != UNREACHED) {
                home[d.0 as usize] = b;
            }
        }
    }
    let mut near = vec![UNREACHED; n];
    let mut first = vec![UNREACHED; n];
    let mut used = |v: Val, b: usize| {
        let v = v.0 as usize;
        if home[v] == UNREACHED {
            return;
        }
        near[v] = match (near[v], idom[b]) {
            (_, UNREACHED) => home[v],
            (UNREACHED, _) => b,
            (a, _) => meet(&idom, &num, a, b),
        };
        first[v] = first[v].min(b);
    };
    for (b, blk) in func.blocks.iter().enumerate() {
        for phi in &blk.phis {
            for &(pred, v) in &phi.incoming {
                used(v, pred.0);
            }
        }
        for inst in &blk.insts {
            inst.op.visit_uses(|v| used(v, b));
        }
        blk.term.visit_uses(|v| used(v, b));
    }
    for v in 0..n {
        let (home, mut to) = (home[v], near[v]);
        if to == UNREACHED {
            near[v] = home;
            continue;
        }
        while to != home && (looped[to] || !(home..=first[v]).contains(&to)) {
            to = if to == 0 { home } else { idom[to] };
        }
        near[v] = to;
    }
    let sinks = |inst: &Inst| {
        inst.dst
            .is_some_and(|d| near[d.0 as usize] != home[d.0 as usize])
    };
    let mut sunk = Vec::new();
    for blk in &mut func.blocks {
        sunk.extend(blk.insts.extract_if(.., |inst| sinks(inst)));
    }
    for load in sunk {
        let Some(dst) = load.dst else { continue };
        let insts = &mut func.blocks[near[dst.0 as usize]].insts;
        let reads = |inst: &Inst| {
            let mut reads = false;
            inst.op.visit_uses(|u| reads |= u == dst);
            reads
        };
        let at = insts.iter().position(reads).unwrap_or(insts.len());
        insts.insert(at, load);
    }
}

/// Sinks each store past the pure ALU instructions after it, so stores
/// that are neighbours in memory meet and widen.
fn sink_stores(func: &mut Function) {
    for blk in &mut func.blocks {
        let mut i = blk.insts.len();
        while i > 0 {
            i -= 1;
            if !matches!(
                blk.insts[i].op,
                Op::BufferStore { .. } | Op::GlobalStore { .. } | Op::ScratchStore { .. }
            ) {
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

enum Reach {
    Dominated,
    Lanes,
    Exec,
}

fn reach(op: &Op, dst: Bank, bank: impl Fn(Val) -> Bank) -> Option<Reach> {
    let decided_by_operands = matches!(
        op,
        Op::Const(_)
            | Op::WorkgroupId(_)
            | Op::LaneId
            | Op::DataAddr
            | Op::Copy(_)
            | Op::ReadFirstLane(_)
            | Op::Combine(_)
            | Op::Extract(_, _)
            | Op::Un(_, _)
            | Op::Bin(_, _, _)
            | Op::Cmp(_, _, _)
            | Op::Select { .. }
            | Op::BfeU32 { .. }
            | Op::BfeI32 { .. }
            | Op::VLshlAddU32 { .. }
            | Op::VTern(_, _, _, _)
            | Op::VFma(_, _, _)
            | Op::VFmaMix { .. }
            | Op::Dot4 { .. }
            | Op::SLoad {
                coherent: false,
                ..
            }
    );
    if !decided_by_operands {
        return None;
    }
    if dst == Bank::Vgpr {
        return Some(Reach::Lanes);
    }
    let mut lanes = match op {
        Op::Cmp(_, _, _) => dst == Bank::Vcc,
        _ => matches!(op, Op::ReadFirstLane(_)),
    };
    op.visit_uses(|u| lanes |= bank(u) == Bank::Vgpr);
    Some(if lanes { Reach::Exec } else { Reach::Dominated })
}

struct First {
    val: Val,
    block: usize,
    stretch: usize,
}

/// Computes once what the program would compute again.
fn share_values(func: &mut Function) {
    let (succs, preds) = edges(func);
    let (idom, _) = dominators(&succs, &preds);
    let Function { values, blocks, .. } = func;
    let bank = |v: Val| values[v.0 as usize].bank;
    let mut again: Vec<Option<Val>> = vec![None; values.len()];
    let mut instead = again.clone();
    let mut firsts: BTreeMap<(ValInfo, Op), Vec<First>> = BTreeMap::new();
    let mut left: Vec<Option<usize>> = vec![None; blocks.len()];
    let mut among: Vec<Option<usize>> = Vec::new();
    for (b, blk) in blocks.iter_mut().enumerate() {
        let joined = blk.phis.iter().any(|p| bank(p.dst) == Bank::Vgpr);
        let mut now = match preds[b][..] {
            [p] if !joined => left[p],
            _ => None,
        }
        .unwrap_or_else(|| {
            among.push(None);
            among.len() - 1
        });
        for inst in &mut blk.insts {
            let mut kind = inst.op.clone();
            kind.map_uses(|u| *u = again[u.0 as usize].unwrap_or(*u));
            if kind.writes_exec() {
                let fewer = matches!(kind, Op::ExecSaveAnd(_) | Op::ExecMaskOff(_));
                among.push(fewer.then_some(now));
                now = among.len() - 1;
            }
            let Some(dst) = inst.dst else { continue };
            let Some(reach) = reach(&kind, bank(dst), bank) else {
                continue;
            };
            let reaches = |first: &&First| {
                dominates(&idom, first.block, b)
                    && match reach {
                        Reach::Dominated => true,
                        Reach::Lanes => core::iter::successors(Some(now), |&s| among[s])
                            .any(|s| s == first.stretch),
                        Reach::Exec => first.stretch == now,
                    }
            };
            let shared = bank(dst) != Bank::Scc && !matches!(kind, Op::Const(_));
            let firsts = firsts.entry((values[dst.0 as usize], kind)).or_default();
            match firsts.iter().find(reaches) {
                Some(first) => {
                    again[dst.0 as usize] = Some(first.val);
                    instead[dst.0 as usize] = shared.then_some(first.val);
                }
                None => firsts.push(First {
                    val: dst,
                    block: b,
                    stretch: now,
                }),
            }
        }
        left[b] = Some(now);
    }
    let read = |v: &mut Val| *v = instead[v.0 as usize].unwrap_or(*v);
    for blk in blocks {
        blk.insts
            .retain(|i| i.dst.is_none_or(|d| instead[d.0 as usize].is_none()));
        for phi in &mut blk.phis {
            phi.incoming.iter_mut().for_each(|(_, v)| read(v));
        }
        blk.insts.iter_mut().for_each(|i| i.op.map_uses(read));
        blk.term.map_uses(read);
    }
}

/// True when the three operands fit in one GFX12 VOP3 instruction without
/// needing a scratch move (at most 1 non-inline literal and at most 2
/// distinct constant-bus entries).
fn fits_vop3(ops: [Val; 3], values: &[ValInfo], konst: &[Option<u32>]) -> bool {
    let mut lits = [None; 2];
    let mut lit_count = 0usize;
    let mut sgprs = [None; 3];
    let mut sgpr_count = 0usize;
    for v in ops {
        let info = values[v.0 as usize];
        if info.width != 1 || !matches!(info.bank, Bank::Sgpr | Bank::Vgpr) {
            return false;
        }
        if let Some(c) = konst[v.0 as usize] {
            if !(-16..=64).contains(&(c as i32)) && !lits[..lit_count].contains(&Some(c)) {
                if lit_count >= 1 {
                    return false;
                }
                lits[lit_count] = Some(c);
                lit_count += 1;
            }
        } else if info.bank == Bank::Sgpr && !sgprs[..sgpr_count].contains(&Some(v)) {
            sgprs[sgpr_count] = Some(v);
            sgpr_count += 1;
        }
    }
    sgpr_count + lit_count <= 2
}

#[derive(Clone, Copy)]
struct BinDef {
    op: BinOp,
    lhs: Val,
    rhs: Val,
}

struct ValuInfo {
    uses: Vec<u32>,
    konst: Vec<Option<u32>>,
    most: Vec<u32>,
    bin: Vec<Option<BinDef>>,
    byte: Vec<Option<(Val, u8)>>,
}

impl ValuInfo {
    fn analyze(func: &Function) -> Self {
        let n = func.values.len();
        let mut info = Self {
            uses: vec![0; n],
            konst: vec![None; n],
            most: vec![u32::MAX; n],
            bin: vec![None; n],
            byte: vec![None; n],
        };
        for blk in &func.blocks {
            for phi in &blk.phis {
                for &(_, v) in &phi.incoming {
                    info.uses[v.0 as usize] += 1;
                }
            }
            for inst in &blk.insts {
                inst.op.visit_uses(|u| info.uses[u.0 as usize] += 1);
                let Some(d) = inst.dst else { continue };
                if let Op::Const(c) = inst.op {
                    info.konst[d.0 as usize] = Some(c);
                }
                let top = most(
                    &inst.op,
                    |v| info.most[v.0 as usize],
                    |v| info.konst[v.0 as usize],
                );
                info.most[d.0 as usize] = top;
                if let Op::Bin(op, lhs, rhs) = inst.op {
                    info.bin[d.0 as usize] = Some(BinDef { op, lhs, rhs });
                }
                let k = |v: Val| info.konst[v.0 as usize];
                info.byte[d.0 as usize] = match inst.op {
                    Op::BfeU32 {
                        src,
                        offset,
                        width: 8,
                    } if offset % 8 == 0 => Some((src, offset / 8)),
                    Op::Bin(BinOp::And, s, m) if k(m) == Some(0xff) => Some((s, 0)),
                    Op::Bin(BinOp::And, m, s) if k(m) == Some(0xff) => Some((s, 0)),
                    Op::Bin(BinOp::Lshr, s, by) if k(by) == Some(24) => Some((s, 3)),
                    _ => None,
                }
                .filter(|&(s, _)| func.values[s.0 as usize].width == 1);
            }
            blk.term.visit_uses(|u| info.uses[u.0 as usize] += 1);
        }
        info
    }

    fn u24(&self, v: Val) -> bool {
        self.most[v.0 as usize] <= 0xff_ffff
    }

    fn single_bin(&self, v: Val) -> Option<BinDef> {
        (self.uses[v.0 as usize] == 1)
            .then(|| self.bin[v.0 as usize])
            .flatten()
    }

    fn fuse_add(&self, values: &[ValInfo], x: Val, y: Val) -> Option<Op> {
        for (s, other) in [(x, y), (y, x)] {
            let Some(BinDef { op, lhs: a, rhs: b }) = self.single_bin(s) else {
                continue;
            };
            match op {
                BinOp::Shl => {
                    let Some(shift) = self.konst[b.0 as usize].filter(|&k| k < 32) else {
                        continue;
                    };
                    if fits_vop3([a, b, other], values, &self.konst) {
                        return Some(Op::VLshlAddU32 {
                            a,
                            shift: shift as u8,
                            b: other,
                        });
                    }
                }
                BinOp::Mul | BinOp::MulU24
                    if self.u24(a)
                        && self.u24(b)
                        && fits_vop3([a, b, other], values, &self.konst) =>
                {
                    return Some(Op::VTern(TernOp::MadU24, a, b, other));
                }
                BinOp::Add if fits_vop3([a, b, other], values, &self.konst) => {
                    return Some(Op::VTern(TernOp::Add3, a, b, other));
                }
                _ => {}
            }
        }
        None
    }

    fn fuse_or(&self, values: &[ValInfo], x: Val, y: Val) -> Option<Op> {
        for (s, other) in [(x, y), (y, x)] {
            let Some(BinDef { op, lhs: a, rhs: b }) = self.single_bin(s) else {
                continue;
            };
            let tern = match op {
                BinOp::Shl => TernOp::LshlOr,
                BinOp::And => TernOp::AndOr,
                BinOp::Or => TernOp::Or3,
                _ => continue,
            };
            if fits_vop3([a, b, other], values, &self.konst) {
                return Some(Op::VTern(tern, a, b, other));
            }
        }
        None
    }
}

fn fuse_valu_ops(func: &mut Function) {
    let mut info = ValuInfo::analyze(func);
    for blk in &mut func.blocks {
        for inst in &mut blk.insts {
            let Some(d) = inst.dst else { continue };
            if func.values[d.0 as usize] != ValInfo::V1 {
                continue;
            }
            if let Op::Un(UnOp::CvtF32U32, x) = inst.op
                && info.uses[x.0 as usize] == 1
                && let Some((src, k)) = info.byte[x.0 as usize]
            {
                inst.op = Op::Un(UnOp::CvtF32Ubyte(k), src);
                info.uses[x.0 as usize] -= 1;
                info.uses[src.0 as usize] += 1;
                continue;
            }
            let Op::Bin(op, x, y) = inst.op else {
                continue;
            };
            let fused = match op {
                BinOp::Add => info.fuse_add(&func.values, x, y),
                BinOp::Or => info.fuse_or(&func.values, x, y),
                BinOp::Shl => info.single_bin(x).and_then(
                    |BinDef {
                         op: inner,
                         lhs: a,
                         rhs: b,
                     }| {
                        (inner == BinOp::Add && fits_vop3([a, b, y], &func.values, &info.konst))
                            .then_some(Op::VTern(TernOp::AddLshl, a, b, y))
                    },
                ),
                BinOp::Mul if info.u24(x) && info.u24(y) => Some(Op::Bin(BinOp::MulU24, x, y)),
                _ => None,
            };
            if let Some(new_op) = fused {
                inst.op = new_op;
                if !matches!(inst.op, Op::Bin(..)) {
                    info.bin[d.0 as usize] = None;
                }
            }
        }
    }
}

fn fuse_fma_mix(func: &mut Function) {
    let n = func.values.len();
    let mut konst: Vec<Option<u32>> = vec![None; n];
    let mut lo16: Vec<Option<Val>> = vec![None; n];
    let mut hi16: Vec<Option<Val>> = vec![None; n];
    let mut cvt_f16: Vec<Option<(Val, bool)>> = vec![None; n];
    let reg = |v: Val, values: &[ValInfo]| {
        values[v.0 as usize].width == 1
            && matches!(values[v.0 as usize].bank, Bank::Sgpr | Bank::Vgpr)
    };
    for blk in &func.blocks {
        for inst in &blk.insts {
            let Some(d) = inst.dst else { continue };
            match inst.op {
                Op::Const(c) => konst[d.0 as usize] = Some(c),
                Op::Bin(BinOp::Lshr, w, k)
                    if konst[k.0 as usize] == Some(16)
                        && reg(w, &func.values)
                        && konst[w.0 as usize].is_none() =>
                {
                    hi16[d.0 as usize] = Some(w);
                }
                Op::BfeU32 {
                    src: w,
                    offset: 16,
                    width: 16,
                } if reg(w, &func.values) && konst[w.0 as usize].is_none() => {
                    hi16[d.0 as usize] = Some(w);
                }
                Op::BfeU32 {
                    src: w,
                    offset: 0,
                    width: 16,
                } if reg(w, &func.values) && konst[w.0 as usize].is_none() => {
                    lo16[d.0 as usize] = Some(w);
                }
                Op::Bin(BinOp::And, x, y) => {
                    let w = if konst[y.0 as usize] == Some(0xffff) {
                        Some(x)
                    } else if konst[x.0 as usize] == Some(0xffff) {
                        Some(y)
                    } else {
                        None
                    };
                    if let Some(w) = w
                        && reg(w, &func.values)
                        && konst[w.0 as usize].is_none()
                    {
                        lo16[d.0 as usize] = Some(w);
                    }
                }
                Op::Un(UnOp::CvtF32F16, h) if konst[h.0 as usize].is_none() => {
                    if let Some(w) = hi16[h.0 as usize] {
                        cvt_f16[d.0 as usize] = Some((w, true));
                    } else if let Some(w) = lo16[h.0 as usize] {
                        cvt_f16[d.0 as usize] = Some((w, false));
                    } else if reg(h, &func.values) {
                        cvt_f16[d.0 as usize] = Some((h, false));
                    }
                }
                _ => {}
            }
        }
    }
    let mix = |ops: [Val; 3]| -> Option<Op> {
        let mut src = ops;
        let mut f16 = 0u8;
        let mut hi = 0u8;
        for (k, v) in src.iter_mut().enumerate() {
            if let Some((w, is_hi)) = cvt_f16.get(v.0 as usize).copied().flatten() {
                *v = w;
                f16 |= 1 << k;
                if is_hi {
                    hi |= 1 << k;
                }
            }
        }
        (f16 != 0).then_some(Op::VFmaMix { src, f16, hi })
    };
    for bi in 0..func.blocks.len() {
        let old = core::mem::take(&mut func.blocks[bi].insts);
        let mut out = Vec::with_capacity(old.len());
        for mut inst in old {
            let v1 = inst
                .dst
                .is_some_and(|d| func.values[d.0 as usize] == ValInfo::V1);
            if !v1 {
                out.push(inst);
                continue;
            }
            match inst.op {
                Op::Un(UnOp::CvtF32F16, h) if lo16[h.0 as usize].is_some() => {
                    if let Some(w) = lo16[h.0 as usize] {
                        inst.op = Op::Un(UnOp::CvtF32F16, w);
                    }
                }
                Op::VFma(a, b, c) => {
                    if let Some(op) = mix([a, b, c]) {
                        inst.op = op;
                    }
                }
                Op::Bin(BinOp::AddF, a, b)
                    if cvt_f16[a.0 as usize].is_some() || cvt_f16[b.0 as usize].is_some() =>
                {
                    let one = func.new_val(ValInfo::S1);
                    out.push(Inst {
                        dst: Some(one),
                        op: Op::Const(1.0f32.to_bits()),
                    });
                    if let Some(op) = mix([a, one, b]) {
                        inst.op = op;
                    }
                }
                _ => {}
            }
            out.push(inst);
        }
        func.blocks[bi].insts = out;
    }
}

fn store(op: &Op) -> Option<Access> {
    access(op).filter(|a| a.data.is_some() && a.part == Part::Dwords && a.width == 1)
}

fn widen_stores(func: &mut Function) {
    for bi in 0..func.blocks.len() {
        let old = core::mem::take(&mut func.blocks[bi].insts);
        let mut out: Vec<Inst> = Vec::with_capacity(old.len());
        let mut i = 0;
        while i < old.len() {
            let Some(first) = store(&old[i].op) else {
                out.push(old[i].clone());
                i += 1;
                continue;
            };
            let same = |inst: &Inst| store(&inst.op).filter(|a| a.place == first.place);
            let mut run: Vec<Access> = old[i..].iter().map_while(same).collect();
            let given = &old[i..i + run.len()];
            i += run.len();
            run.sort_by_key(|a| a.offset);
            if run.windows(2).any(|w| w[1].offset - w[0].offset < 4) {
                out.extend_from_slice(given);
                continue;
            }
            let rows = run.chunk_by(|a, b| b.offset == a.offset + 4);
            for row in rows.flat_map(|row| row.chunks(4)) {
                let data: Vec<Val> = row.iter().filter_map(|a| a.data).collect();
                let wide = match data[..] {
                    [one] => one,
                    _ => {
                        let wide = func.new_val(ValInfo::vgpr(data.len() as u8));
                        out.push(Inst {
                            dst: Some(wide),
                            op: Op::Combine(data),
                        });
                        wide
                    }
                };
                let store = Access {
                    data: Some(wide),
                    width: row.len() as u8,
                    ..row[0]
                };
                out.push(Inst {
                    dst: None,
                    op: store.op(),
                });
            }
        }
        func.blocks[bi].insts = out;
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

struct NaturalLoop {
    head: usize,
    pre: usize,
    body: Vec<bool>,
    blocks: Vec<usize>,
}

fn natural_loops(func: &Function) -> Vec<NaturalLoop> {
    let (succs, preds) = edges(func);
    let (idom, _) = dominators(&succs, &preds);
    let n = func.blocks.len();
    let mut latches: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for latch in (0..n).filter(|&b| idom[b] != UNREACHED) {
        for &s in &succs[latch] {
            if dominates(&idom, s.0, latch) {
                latches.entry(s.0).or_default().push(latch);
            }
        }
    }
    let mut loops = Vec::new();
    for (head, back) in latches {
        let mut body = vec![false; n];
        body[head] = true;
        let mut work = back;
        while let Some(b) = work.pop() {
            if !core::mem::replace(&mut body[b], true) {
                work.extend(preds[b].iter().copied().filter(|&p| idom[p] != UNREACHED));
            }
        }
        let mut outside = preds[head]
            .iter()
            .copied()
            .filter(|&p| idom[p] != UNREACHED && !body[p]);
        let Some(pre) = outside.next() else { continue };
        if outside.next().is_some() {
            continue;
        }
        if !matches!(func.blocks[pre].term, Term::Branch(t) if t.0 == head) {
            continue;
        }
        let blocks: Vec<usize> = (0..n).filter(|&b| body[b]).collect();
        if blocks.iter().any(|&b| pre >= b) {
            continue;
        }
        loops.push(NaturalLoop {
            head,
            pre,
            body,
            blocks,
        });
    }
    // Innermost loops first so hoisted values cascade outward.
    loops.sort_by_key(|l| (l.blocks.len(), l.head));
    loops
}

fn is_hoistable_pure(op: &Op, info: ValInfo) -> bool {
    if info.width != 1 || !matches!(info.bank, Bank::Sgpr | Bank::Vgpr) {
        return false;
    }
    matches!(
        op,
        Op::WorkgroupId(_)
            | Op::LaneId
            | Op::Copy(_)
            | Op::Un(_, _)
            | Op::Bin(_, _, _)
            | Op::BfeU32 { .. }
            | Op::BfeI32 { .. }
            | Op::VLshlAddU32 { .. }
            | Op::VTern(_, _, _, _)
            | Op::VFma(_, _, _)
            | Op::VFmaMix { .. }
            | Op::Dot4 { .. }
    ) || (matches!(op, Op::Select { .. }) && info.bank == Bank::Vgpr)
}

fn scc_live_out(func: &Function, blk: usize) -> bool {
    let mut scc_defs = Vec::new();
    for inst in &func.blocks[blk].insts {
        if let Some(d) = inst.dst
            && func.values[d.0 as usize].bank == Bank::Scc
        {
            scc_defs.push(d);
        }
    }
    if scc_defs.is_empty() {
        return false;
    }
    let mut used = false;
    func.blocks[blk]
        .term
        .visit_uses(|u| used |= scc_defs.contains(&u));
    if used {
        return true;
    }
    for (bi, b) in func.blocks.iter().enumerate() {
        if bi == blk {
            continue;
        }
        for phi in &b.phis {
            for &(_, v) in &phi.incoming {
                if scc_defs.contains(&v) {
                    return true;
                }
            }
        }
        for inst in &b.insts {
            inst.op.visit_uses(|u| used |= scc_defs.contains(&u));
            if used {
                return true;
            }
        }
        b.term.visit_uses(|u| used |= scc_defs.contains(&u));
        if used {
            return true;
        }
    }
    false
}

/// Hoists loop-invariant pure arithmetic and address bases into each natural
/// loop's unique unconditional preheader.
fn hoist_invariant(func: &mut Function) {
    let loops = natural_loops(func);
    if loops.is_empty() {
        return;
    }
    let mut konst = vec![None; func.values.len()];
    let block = defining_blocks(func, |d, op| {
        if let Op::Const(c) = op {
            konst[d.0 as usize] = Some(*c);
        }
    });
    let mut defs = Defs { block, konst };

    for lp in loops {
        if lp.blocks.iter().any(|&b| {
            func.blocks[b]
                .insts
                .iter()
                .any(|i| matches!(i.op, Op::ExecWqm))
        }) {
            continue;
        }
        let mut pre_consts: BTreeMap<(ValInfo, u32), Val> = BTreeMap::new();
        for inst in &func.blocks[lp.pre].insts {
            if let (Some(d), Op::Const(c)) = (inst.dst, &inst.op) {
                pre_consts.insert((func.values[d.0 as usize], *c), d);
            }
        }
        hoist_pure_in_loop(func, &lp, &mut defs, &mut pre_consts);
        reassociate_invariant_adds(func, &lp, &mut defs, &mut pre_consts);
        hoist_pure_in_loop(func, &lp, &mut defs, &mut pre_consts);
    }
}

/// The block each value is defined in and the constant it is, for every
/// value of the function: one made while the loops are worked on comes
/// from `make`, which tells both.
struct Defs {
    block: Vec<Option<usize>>,
    konst: Vec<Option<u32>>,
}

impl Defs {
    fn make(&mut self, func: &mut Function, info: ValInfo, at: usize, konst: Option<u32>) -> Val {
        self.block.push(Some(at));
        self.konst.push(konst);
        func.new_val(info)
    }
}

fn ensure_pre_const(
    func: &mut Function,
    pre: usize,
    info: ValInfo,
    c: u32,
    defs: &mut Defs,
    pre_consts: &mut BTreeMap<(ValInfo, u32), Val>,
) -> Val {
    if let Some(&v) = pre_consts.get(&(info, c)) {
        return v;
    }
    let v = defs.make(func, info, pre, Some(c));
    func.blocks[pre].insts.push(Inst {
        dst: Some(v),
        op: Op::Const(c),
    });
    pre_consts.insert((info, c), v);
    v
}

fn hoist_pure_in_loop(
    func: &mut Function,
    lp: &NaturalLoop,
    defs: &mut Defs,
    pre_consts: &mut BTreeMap<(ValInfo, u32), Val>,
) {
    let pre_scc_live = scc_live_out(func, lp.pre);
    let mut changed = true;
    while changed {
        changed = false;
        for &b in &lp.blocks {
            let old = core::mem::take(&mut func.blocks[b].insts);
            let mut kept = Vec::with_capacity(old.len());
            for mut inst in old {
                let Some(d) = inst.dst else {
                    kept.push(inst);
                    continue;
                };
                let info = func.values[d.0 as usize];
                if !is_hoistable_pure(&inst.op, info)
                    || (pre_scc_live && crate::gfx12::clobbers_scc(&inst.op, Some(info.bank)))
                {
                    kept.push(inst);
                    continue;
                }
                let mut inv = true;
                inst.op.visit_uses(|u| {
                    let in_lp = defs.block[u.0 as usize].is_some_and(|db| lp.body[db]);
                    if in_lp && defs.konst[u.0 as usize].is_none() {
                        inv = false;
                    }
                });
                if !inv {
                    kept.push(inst);
                    continue;
                }
                inst.op.map_uses(|u| {
                    let in_lp = defs.block[u.0 as usize].is_some_and(|db| lp.body[db]);
                    if in_lp && let Some(c) = defs.konst[u.0 as usize] {
                        let info = func.values[u.0 as usize];
                        *u = ensure_pre_const(func, lp.pre, info, c, defs, pre_consts);
                    }
                });
                defs.block[d.0 as usize] = Some(lp.pre);
                func.blocks[lp.pre].insts.push(inst);
                changed = true;
            }
            func.blocks[b].insts = kept;
        }
    }
}

fn reassociate_invariant_adds(
    func: &mut Function,
    lp: &NaturalLoop,
    defs: &mut Defs,
    pre_consts: &mut BTreeMap<(ValInfo, u32), Val>,
) {
    // The sums in the loop, by the value each makes.
    let mut add_in_loop: BTreeMap<u32, (Val, Val)> = BTreeMap::new();
    for &b in &lp.blocks {
        for inst in &func.blocks[b].insts {
            if let (Some(d), Op::Bin(BinOp::Add, x, y)) = (inst.dst, &inst.op)
                && matches!(func.values[d.0 as usize].bank, Bank::Sgpr | Bank::Vgpr)
                && func.values[d.0 as usize].width == 1
            {
                add_in_loop.insert(d.0, (*x, *y));
            }
        }
    }

    let pre_scc_live = scc_live_out(func, lp.pre);
    for &b in &lp.blocks {
        let held = scc_held(&func.blocks[b], &func.values);
        let old = core::mem::take(&mut func.blocks[b].insts);
        let mut out = Vec::with_capacity(old.len());
        for (i, mut inst) in old.into_iter().enumerate() {
            let (Some(d), Op::Bin(BinOp::Add, x, y)) = (inst.dst, inst.op.clone()) else {
                out.push(inst);
                continue;
            };
            let dst_info = func.values[d.0 as usize];
            if dst_info.width != 1 || !matches!(dst_info.bank, Bank::Sgpr | Bank::Vgpr) {
                out.push(inst);
                continue;
            }
            let mut inv = Vec::new();
            let mut var = Vec::new();
            let mut stack = vec![y, x];
            let mut steps = 0usize;
            while let Some(v) = stack.pop() {
                steps += 1;
                if steps > 32 {
                    inv.clear();
                    break;
                }
                let in_lp = defs.block[v.0 as usize].is_some_and(|db| lp.body[db]);
                if !in_lp || defs.konst[v.0 as usize].is_some() {
                    inv.push(v);
                } else if let Some(&(a, b)) = add_in_loop.get(&v.0) {
                    stack.push(b);
                    stack.push(a);
                } else {
                    var.push(v);
                }
            }
            if inv.len() < 2 || var.is_empty() {
                out.push(inst);
                continue;
            }
            if (var.len() > 1 && dst_info.bank == Bank::Sgpr && held[i])
                || (pre_scc_live && dst_info.bank == Bank::Sgpr)
            {
                out.push(inst);
                continue;
            }
            // Sum all invariant terms in the preheader.
            let mut inv_mapped: Vec<Val> = Vec::with_capacity(inv.len());
            let mut const_acc = 0u32;
            let mut has_const = false;
            for u in inv {
                if let Some(c) = defs.konst[u.0 as usize] {
                    const_acc = const_acc.wrapping_add(c);
                    has_const = true;
                } else {
                    inv_mapped.push(u);
                }
            }
            if has_const && (const_acc != 0 || inv_mapped.is_empty()) {
                let c_val =
                    ensure_pre_const(func, lp.pre, ValInfo::S1, const_acc, defs, pre_consts);
                inv_mapped.push(c_val);
            }
            // Sort invariant non-const terms so identical bases match in share_values.
            inv_mapped.sort_by_key(|v| (func.values[v.0 as usize].bank != Bank::Sgpr, v.0));
            let mut acc = inv_mapped[0];
            for &next in &inv_mapped[1..] {
                let bank = if pre_scc_live
                    || func.values[acc.0 as usize].bank == Bank::Vgpr
                    || func.values[next.0 as usize].bank == Bank::Vgpr
                {
                    Bank::Vgpr
                } else {
                    Bank::Sgpr
                };
                let sum = defs.make(func, ValInfo { bank, width: 1 }, lp.pre, None);
                func.blocks[lp.pre].insts.push(Inst {
                    dst: Some(sum),
                    op: Op::Bin(BinOp::Add, acc, next),
                });
                acc = sum;
            }
            // Combine variant terms with the single hoisted base.
            let mut cur = var[0];
            for &next in &var[1..] {
                let both_sgpr = func.values[cur.0 as usize].bank == Bank::Sgpr
                    && func.values[next.0 as usize].bank == Bank::Sgpr;
                let bank = if dst_info.bank == Bank::Sgpr || (both_sgpr && !held[i]) {
                    Bank::Sgpr
                } else {
                    Bank::Vgpr
                };
                let tmp = defs.make(func, ValInfo { bank, width: 1 }, b, None);
                out.push(Inst {
                    dst: Some(tmp),
                    op: Op::Bin(BinOp::Add, cur, next),
                });
                cur = tmp;
            }
            inst.op = Op::Bin(BinOp::Add, cur, acc);
            add_in_loop.insert(d.0, (cur, acc));
            out.push(inst);
        }
        func.blocks[b].insts = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{CmpOp, Phi};

    fn load(f: &mut Function, b: BlockId, base: Val, addr: Val) -> Val {
        let op = Op::GlobalLoad {
            base: Some(base),
            addr,
            offset: 0,
            width: 1,
            part: Part::Dwords,
            coherent: false,
        };
        f.emit(b, ValInfo::V1, op)
    }

    fn dword_in_lanes(f: &mut Function, b: BlockId, idx: u8) -> Val {
        let s = f.emit(b, ValInfo::S1, Op::UserSgpr { idx, width: 1 });
        f.emit(b, ValInfo::V1, Op::Copy(s))
    }

    fn konst(f: &mut Function, b: BlockId, c: u32) -> Val {
        f.emit(b, ValInfo::S1, Op::Const(c))
    }

    fn plus(f: &mut Function, b: BlockId, x: Val, c: u32) -> Val {
        let c = konst(f, b, c);
        f.emit(b, ValInfo::V1, Op::Bin(BinOp::Add, x, c))
    }

    fn shl(f: &mut Function, b: BlockId, x: Val, by: u32) -> Val {
        let by = konst(f, b, by);
        f.emit(b, ValInfo::V1, Op::Bin(BinOp::Shl, x, by))
    }

    fn buffer_load(f: &mut Function, b: BlockId, rsrc: Val, voff: Val) -> Val {
        let op = Op::BufferLoad {
            rsrc,
            voff: Some(voff),
            offset: 0,
            width: 1,
            part: Part::Dwords,
            coherent: false,
        };
        f.emit(b, ValInfo::V1, op)
    }

    fn buffer_store(f: &mut Function, b: BlockId, rsrc: Val, voff: Val, offset: u32) {
        let op = Op::BufferStore {
            rsrc,
            voff: Some(voff),
            data: voff,
            offset,
            width: 1,
            part: Part::Dwords,
            coherent: false,
        };
        f.emit_void(b, op);
    }

    fn rsrc(f: &mut Function, b: BlockId, idx: u8) -> Val {
        f.emit(b, ValInfo::sgpr(4), Op::UserSgpr { idx, width: 4 })
    }

    fn widened(f: &mut Function, b: BlockId, pair: Val, word: Val) -> Val {
        let bank = f.values[pair.0 as usize]
            .bank
            .max(f.values[word.0 as usize].bank);
        let half = f.values[pair.0 as usize].bank;
        let halves = [0, 1].map(|k| {
            let info = ValInfo {
                bank: half,
                width: 1,
            };
            f.emit(b, info, Op::Extract(pair, k))
        });
        let zero = konst(f, b, 0);
        let info = ValInfo { bank, width: 2 };
        f.emit(b, info, Op::AddU64(halves, [word, zero]))
    }

    fn whole_load(f: &mut Function, b: BlockId, addr: Val) -> Val {
        let op = Op::GlobalLoad {
            base: None,
            addr,
            offset: 0,
            width: 1,
            part: Part::Dwords,
            coherent: false,
        };
        f.emit(b, ValInfo::V1, op)
    }

    fn accesses(f: &Function) -> Vec<Access> {
        let insts = f.blocks.iter().flat_map(|b| &b.insts);
        insts.filter_map(|i| access(&i.op)).collect()
    }

    fn spans(f: &Function) -> Vec<(i64, u8)> {
        accesses(f).iter().map(|a| (a.offset, a.width)).collect()
    }

    #[test]
    fn a_base_every_lane_shares_takes_in_no_dword_the_lanes_differ_in() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let root = f.emit(b, ValInfo::sgpr(2), Op::UserSgpr { idx: 0, width: 2 });
        let own = f.emit(b, ValInfo::V1, Op::LaneId);
        let shared = f.emit(b, ValInfo::S1, Op::UserSgpr { idx: 3, width: 1 });
        let eight = konst(&mut f, b, 8);
        let sum = widened(&mut f, b, root, own);
        let sum = widened(&mut f, b, sum, eight);
        let sum = widened(&mut f, b, sum, shared);
        whole_load(&mut f, b, sum);
        split_addresses(&mut f);
        let Some(&Access {
            place:
                Place::Global {
                    base: Some(base),
                    addr,
                    ..
                },
            offset: 8,
            ..
        }) = accesses(&f).first()
        else {
            panic!("the address was not split");
        };
        assert_eq!(
            addr, own,
            "the dword the lanes differ in is the one widened"
        );
        let mut reads = vec![base];
        let mut at = 0;
        while let Some(&v) = reads.get(at) {
            at += 1;
            assert_eq!(
                f.values[v.0 as usize].bank,
                Bank::Sgpr,
                "the base reads {v:?}"
            );
            let made = f.blocks[0].insts.iter().find(|i| i.dst == Some(v));
            made.inspect(|i| i.op.visit_uses(|u| reads.push(u)));
        }
        assert!(reads.contains(&shared), "the shared dword was left out");
    }

    #[test]
    fn a_base_two_dwords_differ_in_stays_a_pair_in_each_lane() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let root = f.emit(b, ValInfo::sgpr(2), Op::UserSgpr { idx: 0, width: 2 });
        let [x, y] = [0; 2].map(|_| f.emit(b, ValInfo::V1, Op::LaneId));
        let eight = konst(&mut f, b, 8);
        let sum = widened(&mut f, b, root, x);
        let both = widened(&mut f, b, sum, y);
        let sum = widened(&mut f, b, both, eight);
        whole_load(&mut f, b, sum);
        split_addresses(&mut f);
        let reached = accesses(&f).first().map(|a| (a.place.word(), a.offset));
        assert_eq!(reached, Some((None, 8)));
        let Some(Place::Global { base, addr, .. }) = accesses(&f).first().map(|a| a.place) else {
            panic!("the load is gone");
        };
        assert_eq!((base, addr), (None, both));
    }

    #[test]
    fn a_dword_sum_that_may_wrap_keeps_its_constant_from_a_wider_sum() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let base = f.emit(b, ValInfo::sgpr(2), Op::UserSgpr { idx: 0, width: 2 });
        let rsrc = rsrc(&mut f, b, 2);
        let x = dword_in_lanes(&mut f, b, 6);
        let next = plus(&mut f, b, x, 4);
        load(&mut f, b, base, x);
        let wide = load(&mut f, b, base, next);
        buffer_load(&mut f, b, rsrc, x);
        let wraps = buffer_load(&mut f, b, rsrc, next);
        share_addresses(&mut f);
        let op = |v: Val| f.blocks[0].insts.iter().find(|i| i.dst == Some(v));
        let reached = |v: Val| op(v).and_then(|i| access(&i.op));
        let reached = [wide, wraps].map(|v| reached(v).map(|a| (a.place.word(), a.offset)));
        assert_eq!(reached[0], Some((Some(next), 0)), "a 64-bit sum took it");
        assert_eq!(reached[1], Some((Some(x), 4)), "a 32-bit sum left it");
    }

    #[test]
    fn a_dword_sum_that_cannot_wrap_gives_a_wider_sum_its_constant() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let base = f.emit(b, ValInfo::sgpr(2), Op::UserSgpr { idx: 0, width: 2 });
        let x = dword_in_lanes(&mut f, b, 2);
        let row = shl(&mut f, b, x, 4);
        let within = plus(&mut f, b, row, 12);
        let beyond = plus(&mut f, b, row, 16);
        let mask = konst(&mut f, b, 0xffff);
        let small = f.emit(b, ValInfo::V1, Op::Bin(BinOp::And, x, mask));
        let bounded = plus(&mut f, b, small, 4);
        let loads = [row, within, beyond, small, bounded].map(|at| load(&mut f, b, base, at));
        share_addresses(&mut f);
        let op = |v: Val| f.blocks[0].insts.iter().find(|i| i.dst == Some(v));
        let reached = |v: Val| op(v).and_then(|i| access(&i.op));
        let reached = loads.map(|v| reached(v).map(|a| (a.place.word(), a.offset)));
        let through = |word: Val, offset: i64| Some((Some(word), offset));
        assert_eq!(reached[1], through(row, 12));
        assert_eq!(reached[2], through(beyond, 0), "sixteen more may carry");
        assert_eq!(reached[4], through(small, 4));
    }

    #[test]
    fn a_hoist_leaves_scc_until_it_is_read() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let [s0, s1] = [0, 1].map(|idx| f.emit(b, ValInfo::S1, Op::UserSgpr { idx, width: 1 }));
        let base = f.emit(b, ValInfo::sgpr(2), Op::UserSgpr { idx: 2, width: 2 });
        let zero = f.emit(b, ValInfo::V1, Op::Const(0));
        let c = f.emit(b, ValInfo::SCC, Op::Cmp(CmpOp::LtU32, s0, s1));
        let store = Op::GlobalStore {
            base: Some(base),
            addr: zero,
            data: zero,
            offset: 0,
            width: 1,
            part: Part::Dwords,
            coherent: false,
        };
        f.emit_void(b, store);
        load(&mut f, b, base, zero);
        let pick = Op::Select {
            cond: c,
            if_true: s0,
            if_false: s1,
        };
        let picked = f.emit(b, ValInfo::S1, pick);
        let sum = f.emit(b, ValInfo::S1, Op::Bin(BinOp::Add, s0, s1));
        let word = f.emit(b, ValInfo::V1, Op::Copy(sum));
        load(&mut f, b, base, word);
        crate::sched::schedule(&mut f);
        let at = |v: Val| f.blocks[0].insts.iter().position(|i| i.dst == Some(v));
        let [made, read] = [c, picked].map(|v| at(v).unwrap_or(0));
        let between = &f.blocks[0].insts[made + 1..read];
        let writes = |i: &Inst| {
            crate::gfx12::clobbers_scc(&i.op, i.dst.map(|d| f.values[d.0 as usize].bank))
        };
        assert!(
            !between.iter().any(writes),
            "scc is written before it is read"
        );
    }

    #[test]
    fn a_load_goes_out_ahead_of_one_that_waits_on_a_load() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let base = f.emit(b, ValInfo::sgpr(2), Op::UserSgpr { idx: 0, width: 2 });
        let [x, y] = [0, 4].map(|k| f.emit(b, ValInfo::V1, Op::Const(k)));
        let first = load(&mut f, b, base, x);
        let gathered = load(&mut f, b, base, first);
        let plain = load(&mut f, b, base, y);
        crate::sched::schedule(&mut f);
        let at = |v: Val| f.blocks[0].insts.iter().position(|i| i.dst == Some(v));
        assert!(
            at(first) < at(plain) && at(plain) < at(gathered),
            "a load whose address is ready waits behind one that reads a load"
        );
    }

    #[test]
    fn a_load_past_a_store_is_not_one_with_a_load_before_it() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let [from, to] = [0, 4].map(|idx| rsrc(&mut f, b, idx));
        let x = dword_in_lanes(&mut f, b, 8);
        let next = plus(&mut f, b, x, 4);
        buffer_load(&mut f, b, from, x);
        buffer_store(&mut f, b, to, x, 0);
        buffer_load(&mut f, b, from, next);
        share_addresses(&mut f);
        widen_loads(&mut f);
        assert_eq!(spans(&f), [(0, 1), (0, 1), (4, 1)]);
    }

    #[test]
    fn a_narrow_load_is_its_own_low_bits() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let at = f.emit(b, ValInfo::V1, Op::Const(0));
        let half = Op::DsLoad {
            vaddr: at,
            offset: 0,
            width: 1,
            part: Part::Half,
        };
        let half = f.emit(b, ValInfo::V1, half);
        let [low, byte] = [16, 8].map(|width| {
            let src = half;
            f.emit(
                b,
                ValInfo::V1,
                Op::BfeU32 {
                    src,
                    offset: 0,
                    width,
                },
            )
        });
        bytes_reassembled(&mut f);
        let op = |v: Val| {
            f.blocks[0]
                .insts
                .iter()
                .find(|i| i.dst == Some(v))
                .map(|i| &i.op)
        };
        assert_eq!(op(low), Some(&Op::Copy(half)));
        assert!(
            matches!(op(byte), Some(Op::BfeU32 { .. })),
            "{:?}",
            op(byte)
        );
    }

    #[test]
    fn a_select_on_a_compare_of_constants_is_the_side_it_picks() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let [zero, one] = [0, 1].map(|c| f.emit(b, ValInfo::S1, Op::Const(c)));
        let [x, y] = [0; 2].map(|_| f.emit(b, ValInfo::V1, Op::LaneId));
        let cond = f.emit(b, f.vcc(), Op::Cmp(CmpOp::LtU32, zero, one));
        let pick = Op::Select {
            cond,
            if_true: x,
            if_false: y,
        };
        let picked = f.emit(b, ValInfo::V1, pick);
        fold_constants(&mut f);
        let made = f.blocks[0].insts.iter().find(|i| i.dst == Some(picked));
        assert_eq!(made.map(|i| &i.op), Some(&Op::Copy(x)));
    }

    #[test]
    fn loads_in_a_row_are_one_load_however_their_dwords_were_summed() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let rsrc = rsrc(&mut f, b, 0);
        let [x, y] = [4, 5].map(|idx| dword_in_lanes(&mut f, b, idx));
        let add = |f: &mut Function, a, b2| f.emit(b, ValInfo::V1, Op::Bin(BinOp::Add, a, b2));
        let at = add(&mut f, x, y);
        let at = plus(&mut f, b, at, 2);
        let at = shl(&mut f, b, at, 2);
        let third = buffer_load(&mut f, b, rsrc, at);
        let [x4, y4] = [x, y].map(|v| shl(&mut f, b, v, 2));
        let at = add(&mut f, y4, x4);
        let first = buffer_load(&mut f, b, rsrc, at);
        let at = plus(&mut f, b, y, 3);
        let at = add(&mut f, at, x);
        let at = shl(&mut f, b, at, 2);
        let fourth = buffer_load(&mut f, b, rsrc, at);
        let at = plus(&mut f, b, x4, 4);
        let at = add(&mut f, at, y4);
        let second = buffer_load(&mut f, b, rsrc, at);
        share_addresses(&mut f);
        widen_loads(&mut f);
        assert_eq!(spans(&f), [(0, 4)]);
        let wide = f.blocks[0].insts.iter().find(|i| i.op.is_load());
        let wide = wide.and_then(|i| i.dst);
        let op = |v: Val| f.blocks[0].insts.iter().find(|i| i.dst == Some(v));
        let part = |v: Val| op(v).map(|i| i.op.clone());
        let parts = [first, second, third, fourth].map(part);
        let taken = [0, 1, 2, 3].map(|k| wide.map(|w| Op::Extract(w, k)));
        assert_eq!(parts, taken);
    }

    #[test]
    fn loads_that_overlap_or_stand_apart_stay_as_they_were() {
        for apart in [2, 8] {
            let mut f = Function::new(0, 0, 0);
            let b = f.new_block();
            let rsrc = rsrc(&mut f, b, 0);
            let x = dword_in_lanes(&mut f, b, 4);
            let next = plus(&mut f, b, x, apart);
            buffer_load(&mut f, b, rsrc, x);
            buffer_load(&mut f, b, rsrc, next);
            share_addresses(&mut f);
            widen_loads(&mut f);
            assert_eq!(spans(&f), [(0, 1), (apart.into(), 1)]);
        }
    }

    #[test]
    fn stores_in_a_row_are_one_store_whatever_their_order() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let rsrc = rsrc(&mut f, b, 0);
        let at = dword_in_lanes(&mut f, b, 4);
        let data = [4, 5, 6, 7].map(|idx| dword_in_lanes(&mut f, b, idx));
        for k in [3, 1, 0, 2] {
            let op = Op::BufferStore {
                rsrc,
                voff: Some(at),
                data: data[k],
                offset: 4 * k as u32,
                width: 1,
                part: Part::Dwords,
                coherent: false,
            };
            f.emit_void(b, op);
        }
        widen_stores(&mut f);
        let stored = accesses(&f).first().and_then(|a| a.data);
        let made = f.blocks[0].insts.iter().find(|i| i.dst == stored);
        assert_eq!(made.map(|i| &i.op), Some(&Op::Combine(data.into())));
        assert_eq!(spans(&f), [(0, 4)]);
    }

    #[test]
    fn stores_that_overlap_or_stand_apart_stay_as_they_were() {
        for apart in [2, 8] {
            let mut f = Function::new(0, 0, 0);
            let b = f.new_block();
            let rsrc = rsrc(&mut f, b, 0);
            let x = dword_in_lanes(&mut f, b, 4);
            buffer_store(&mut f, b, rsrc, x, apart);
            buffer_store(&mut f, b, rsrc, x, 0);
            widen_stores(&mut f);
            let mut stores = spans(&f);
            if apart < 4 {
                assert_eq!(stores[1], (0, 1), "the later store no longer writes last");
            }
            stores.sort_unstable();
            assert_eq!(stores, [(0, 1), (apart.into(), 1)]);
        }
    }

    #[test]
    fn a_sum_is_shared_by_the_lanes_it_was_made_for() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let x = f.emit(b, ValInfo::V1, Op::LaneId);
        let twice = |f: &mut Function| f.emit(b, ValInfo::V1, Op::Bin(BinOp::Add, x, x));
        let some = f.emit(b, f.vcc(), Op::Cmp(CmpOp::LtU32, x, x));
        let all = f.emit(b, f.mask(), Op::ExecSaveAnd(some));
        let [few, again] = [0; 2].map(|_| twice(&mut f));
        f.emit_void(b, Op::ExecSet(all));
        let every = twice(&mut f);
        share_values(&mut f);
        let made = |v: Val| f.blocks[0].insts.iter().any(|i| i.dst == Some(v));
        assert!(made(few) && !made(again), "made twice for the same lanes");
        assert!(made(every), "lanes that were off are handed nothing");
    }

    #[test]
    fn a_store_elsewhere_between_two_keeps_them_apart() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let [to, other] = [0, 4].map(|idx| rsrc(&mut f, b, idx));
        let x = dword_in_lanes(&mut f, b, 8);
        buffer_store(&mut f, b, to, x, 4);
        buffer_store(&mut f, b, other, x, 4);
        buffer_store(&mut f, b, to, x, 0);
        widen_stores(&mut f);
        assert_eq!(spans(&f), [(4, 1), (4, 1), (0, 1)]);
    }

    #[test]
    fn a_way_from_nowhere_keeps_no_blocks_apart() {
        let mut f = Function::new(0, 0, 0);
        let [first, dead, join] = [0; 3].map(|_| f.new_block());
        let [x, y] = [first, dead].map(|b| f.emit(b, ValInfo::V1, Op::Const(b.0 as u32)));
        f.blocks[first.0].term = Term::Branch(join);
        f.blocks[dead.0].term = Term::Branch(join);
        let p = f.new_val(ValInfo::V1);
        let incoming = vec![(first, x), (dead, y)];
        f.blocks[join.0].phis.push(Phi { dst: p, incoming });
        merge_straight_blocks(&mut f);
        assert_eq!(f.blocks.len(), 1, "blocks kept apart");
        let copied = f.blocks[0]
            .insts
            .iter()
            .any(|i| i.dst == Some(p) && matches!(i.op, Op::Copy(v) if v == x));
        assert!(copied, "the phi is not what the one way hands it");
    }

    #[test]
    fn invariant_address_math_hoists_to_preheader() {
        let mut f = Function::new(0, 0, 0);
        let [pre, body, head, exit] = [0; 4].map(|_| f.new_block());
        let stride = f.emit(pre, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
        let bound = f.emit(pre, ValInfo::S1, Op::UserSgpr { idx: 1, width: 1 });
        let zero = f.emit(pre, ValInfo::S1, Op::Const(0));
        let row = f.emit(pre, ValInfo::S1, Op::WorkgroupId(0));
        f.blocks[pre.0].term = Term::Branch(head);

        let k = f.new_val(ValInfo::S1);
        let one = f.emit(body, ValInfo::S1, Op::Const(1));
        let lane = f.emit(body, ValInfo::V1, Op::LaneId);
        let row_s = f.emit(body, ValInfo::S1, Op::Bin(BinOp::Mul, row, stride));
        let lane_s = f.emit(body, ValInfo::V1, Op::Bin(BinOp::Mul, lane, stride));
        let k_row = f.emit(body, ValInfo::S1, Op::Bin(BinOp::Add, row_s, k));
        let addr = f.emit(body, ValInfo::V1, Op::Bin(BinOp::Add, k_row, lane_s));
        let rsrc = rsrc(&mut f, pre, 4);
        let loaded = f.emit(
            body,
            ValInfo::V1,
            Op::BufferLoad {
                rsrc,
                voff: Some(addr),
                offset: 0,
                part: Part::Dwords,
                width: 1,
                coherent: false,
            },
        );
        f.emit_void(
            body,
            Op::BufferStore {
                rsrc,
                voff: Some(addr),
                offset: 0,
                data: loaded,
                part: Part::Dwords,
                width: 1,
                coherent: false,
            },
        );
        let k_next = f.emit(body, ValInfo::S1, Op::Bin(BinOp::Add, k, one));
        f.blocks[body.0].term = Term::Branch(head);

        f.blocks[head.0].phis.push(Phi {
            dst: k,
            incoming: vec![(pre, zero), (body, k_next)],
        });
        let cond = f.emit(head, ValInfo::SCC, Op::Cmp(CmpOp::LtU32, k, bound));
        f.blocks[head.0].term = Term::CondBranchScc {
            cond,
            if_true: body,
            if_false: exit,
        };
        f.blocks[exit.0].term = Term::EndPgm;

        hoist_invariant(&mut f);
        dce(&mut f);
        let in_body =
            |op_check: fn(&Op) -> bool| f.blocks[body.0].insts.iter().any(|i| op_check(&i.op));
        assert!(
            !in_body(|o| matches!(o, Op::LaneId)),
            "LaneId stayed in loop"
        );
        assert!(
            !in_body(|o| matches!(o, Op::Bin(BinOp::Mul, _, _))),
            "invariant Mul stayed in loop"
        );
        let adds_in_body = f.blocks[body.0]
            .insts
            .iter()
            .filter(|i| matches!(i.op, Op::Bin(BinOp::Add, _, _)))
            .count();
        assert_eq!(adds_in_body, 2, "expected only k+1 and k+base in loop");
    }

    #[test]
    fn trivial_self_phi_is_eliminated_and_uses_hoist() {
        let mut f = Function::new(0, 0, 0);
        let [pre, head, body, exit] = [0; 4].map(|_| f.new_block());
        let bound = f.emit(pre, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
        let zero = f.emit(pre, ValInfo::S1, Op::Const(0));
        let inv = f.emit(pre, ValInfo::V1, Op::LaneId);
        let rsrc = rsrc(&mut f, pre, 4);
        f.blocks[pre.0].term = Term::Branch(head);

        let k = f.new_val(ValInfo::S1);
        let inv_phi = f.new_val(ValInfo::V1);
        let one = f.emit(body, ValInfo::S1, Op::Const(1));
        let c7 = f.emit(body, ValInfo::S1, Op::Const(7));
        let shifted = f.emit(body, ValInfo::V1, Op::Bin(BinOp::Add, inv_phi, c7));
        f.emit_void(
            body,
            Op::BufferStore {
                rsrc,
                voff: Some(shifted),
                offset: 0,
                data: shifted,
                part: Part::Dwords,
                width: 1,
                coherent: false,
            },
        );
        let k_next = f.emit(body, ValInfo::S1, Op::Bin(BinOp::Add, k, one));
        f.blocks[body.0].term = Term::Branch(head);

        f.blocks[head.0].phis.push(Phi {
            dst: k,
            incoming: vec![(pre, zero), (body, k_next)],
        });
        f.blocks[head.0].phis.push(Phi {
            dst: inv_phi,
            incoming: vec![(pre, inv), (body, inv_phi)],
        });
        let cond = f.emit(head, ValInfo::SCC, Op::Cmp(CmpOp::LtU32, k, bound));
        f.blocks[head.0].term = Term::CondBranchScc {
            cond,
            if_true: body,
            if_false: exit,
        };
        f.blocks[exit.0].term = Term::EndPgm;

        eliminate_trivial_phis(&mut f);
        hoist_invariant(&mut f);
        dce(&mut f);
        assert_eq!(f.blocks[head.0].phis.len(), 1, "trivial self-phi remained");
        assert!(
            !f.blocks[body.0]
                .insts
                .iter()
                .any(|i| i.dst == Some(shifted)),
            "invariant op using trivial phi stayed in loop"
        );
    }

    #[test]
    fn bytes_reassembled_preserves_identity_through_or() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let x = f.emit(b, ValInfo::V1, Op::LaneId);
        let y = f.emit(b, ValInfo::V1, Op::WorkgroupId(0));
        let d = f.emit(b, ValInfo::V1, Op::Bin(BinOp::Or, x, y));
        let ff = f.emit(b, ValInfo::S1, Op::Const(0xff));
        let s8 = f.emit(b, ValInfo::S1, Op::Const(8));
        let s16 = f.emit(b, ValInfo::S1, Op::Const(16));
        let s24 = f.emit(b, ValInfo::S1, Op::Const(24));
        let b0 = f.emit(b, ValInfo::V1, Op::Bin(BinOp::And, d, ff));
        let t1 = f.emit(b, ValInfo::V1, Op::Bin(BinOp::Lshr, d, s8));
        let b1 = f.emit(b, ValInfo::V1, Op::Bin(BinOp::And, t1, ff));
        let t2 = f.emit(b, ValInfo::V1, Op::Bin(BinOp::Lshr, d, s16));
        let b2 = f.emit(b, ValInfo::V1, Op::Bin(BinOp::And, t2, ff));
        let b3 = f.emit(b, ValInfo::V1, Op::Bin(BinOp::Lshr, d, s24));
        let w = f.emit(
            b,
            ValInfo::V1,
            Op::VLshlAddU32 {
                a: b3,
                shift: 8,
                b: b2,
            },
        );
        let w = f.emit(
            b,
            ValInfo::V1,
            Op::VLshlAddU32 {
                a: w,
                shift: 8,
                b: b1,
            },
        );
        let w = f.emit(
            b,
            ValInfo::V1,
            Op::VLshlAddU32 {
                a: w,
                shift: 8,
                b: b0,
            },
        );
        f.blocks[b.0].term = Term::EndPgm;

        bytes_reassembled(&mut f);
        let last = f.blocks[b.0]
            .insts
            .iter()
            .find(|i| i.dst == Some(w))
            .unwrap();
        assert!(
            matches!(last.op, Op::Copy(v) if v == d),
            "expected reassembly of Or result to collapse to Copy({d:?}), got {:?}",
            last.op
        );
    }

    #[test]
    fn eliminate_trivial_phis_does_not_replace_with_same_block_inst() {
        let mut f = Function::new(0, 0, 0);
        let b0 = f.new_block();
        let p = f.new_val(ValInfo::V1);
        let c1 = f.emit(b0, ValInfo::V1, Op::Const(1));
        let use_p = f.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, p, c1));
        let u = f.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, c1, c1));
        f.blocks[b0.0].phis.push(Phi {
            dst: p,
            incoming: vec![(b0, u)],
        });
        f.blocks[b0.0].term = Term::Branch(b0);

        eliminate_trivial_phis(&mut f);
        assert_eq!(
            f.blocks[b0.0].phis.len(),
            1,
            "same-block instruction cannot replace phi before its definition"
        );
        let kept = f.blocks[b0.0]
            .insts
            .iter()
            .find(|i| i.dst == Some(use_p))
            .unwrap();
        assert!(matches!(kept.op, Op::Bin(BinOp::Add, a, _) if a == p));
    }

    #[test]
    fn hoist_invariant_preserves_preheader_scc_liveness() {
        let mut f = Function::new(0, 0, 0);
        let pre = f.new_block();
        let head = f.new_block();
        let body = f.new_block();
        let exit = f.new_block();

        let s0 = f.emit(pre, ValInfo::S1, Op::WorkgroupId(0));
        let s1 = f.emit(pre, ValInfo::S1, Op::Const(7));
        let s2 = f.emit(pre, ValInfo::S1, Op::Const(3));
        let bound = f.emit(pre, ValInfo::S1, Op::Const(10));
        let zero = f.emit(pre, ValInfo::S1, Op::Const(0));
        let one = f.emit(pre, ValInfo::S1, Op::Const(1));
        let flag = f.emit(pre, ValInfo::SCC, Op::Cmp(CmpOp::LtU32, s0, s1));
        f.blocks[pre.0].term = Term::Branch(head);

        let k = f.new_val(ValInfo::S1);
        let k_next = f.emit(body, ValInfo::S1, Op::Bin(BinOp::Add, k, one));
        let sum = f.emit(body, ValInfo::S1, Op::Bin(BinOp::Add, s0, s2));
        let sel = f.emit(
            body,
            ValInfo::S1,
            Op::Select {
                cond: flag,
                if_true: sum,
                if_false: s1,
            },
        );
        let _keep = f.emit(body, ValInfo::V1, Op::Copy(sel));
        f.blocks[body.0].term = Term::Branch(head);

        f.blocks[head.0].phis.push(Phi {
            dst: k,
            incoming: vec![(pre, zero), (body, k_next)],
        });
        let cond = f.emit(head, ValInfo::SCC, Op::Cmp(CmpOp::LtU32, k, bound));
        f.blocks[head.0].term = Term::CondBranchScc {
            cond,
            if_true: body,
            if_false: exit,
        };
        f.blocks[exit.0].term = Term::EndPgm;

        hoist_invariant(&mut f);
        let pre_insts = &f.blocks[pre.0].insts;
        let flag_pos = pre_insts.iter().position(|i| i.dst == Some(flag)).unwrap();
        let clobbered = pre_insts[flag_pos + 1..]
            .iter()
            .any(|i| crate::gfx12::clobbers_scc(&i.op, i.dst.map(|d| f.values[d.0 as usize].bank)));
        assert!(!clobbered, "hoist clobbered live SCC at end of preheader");
        let hoisted_sel = pre_insts.iter().any(|i| i.dst == Some(sel));
        assert!(
            !hoisted_sel,
            "hoist moved scalar SCC-reading Select into preheader"
        );
    }
}
