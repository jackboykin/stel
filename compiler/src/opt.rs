use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use crate::ir::{
    Bank, BinOp, Block, BlockId, CmpOp, Function, GlobalAddrMut, Inst, Op, Part, Term, TernOp,
    UnOp, Val, ValInfo,
};

pub fn optimize(func: &mut Function) {
    merge_straight_blocks(func);
    fold_constants_and_offsets(func);
    bytes_reassembled(func);
    share_values(func);
    fold_constants_and_offsets(func);
    global_addresses(func);
    fold_constants_and_offsets(func);
    widen_loads(func);
    bytes_reassembled(func);
    fold_constants_and_offsets(func);
    share_values(func);
    dce(func);
    fuse_valu_ops(func);
    fuse_fma_mix(func);
    sink_loads(func);
    hoist_loads(func);
    sink_stores(func);
    widen_stores(func);
    dce(func);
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
                let empty = Block {
                    id: BlockId(t),
                    phis: Vec::new(),
                    insts: Vec::new(),
                    term: Term::EndPgm,
                };
                let taken = core::mem::replace(&mut func.blocks[t], empty);
                let copies = (taken.phis.into_iter()).map(|p| Inst {
                    dst: Some(p.dst),
                    op: Op::Copy(p.incoming[0].1),
                });
                func.blocks[b].insts.extend(copies.chain(taken.insts));
                func.blocks[b].term = taken.term;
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
    }
    let kept: Vec<BlockId> = (0..n)
        .filter(|&b| into[b] == Some(b))
        .map(BlockId)
        .collect();
    if kept.len() < n {
        func.reorder_blocks(&kept);
    }
}

/// What the pass knows of a value from its one definition.
#[derive(Clone)]
enum Known {
    Nothing,
    Const(u32),
    /// `base + c`.
    Plus(Val, u32),
    /// `(base + c) << k`, held as the base, `k` and the bytes `c << k`.
    ShiftedPlus(Val, u32, u32),
    /// The parts a `Combine` made.
    Parts(Vec<Val>),
    /// The part an `Extract` took, of the whole it took it from.
    Part(Val, u8),
    Found(bool),
}

struct Fold {
    known: Vec<Known>,
    copy_of: Vec<Option<Val>>,
    /// `(base, k)` to the value `base << k` defined in this block, so
    /// `(base + c) << k` folds to it and the byte offset `c << k` without
    /// reusing a shift across sibling branches that do not dominate.
    shifts: BTreeMap<(Val, u32), Val>,
}

fn fold_constants_and_offsets(func: &mut Function) {
    let n = func.values.len();
    let mut fold = Fold {
        known: vec![Known::Nothing; n],
        copy_of: vec![None; n],
        shifts: BTreeMap::new(),
    };
    for bi in 0..func.blocks.len() {
        fold.shifts.clear();
        let old = core::mem::take(&mut func.blocks[bi].insts);
        let mut out = Vec::with_capacity(old.len());
        for mut inst in old {
            inst.op.map_uses(|u| *u = fold.source(&func.values, *u));
            fold.offset(&func.values, &mut inst.op);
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

impl Fold {
    fn emit_const(&mut self, func: &mut Function, out: &mut Vec<Inst>, c: u32) -> Val {
        let v = func.new_val(ValInfo::S1);
        self.known.push(Known::Const(c));
        self.copy_of.push(None);
        out.push(Inst {
            dst: Some(v),
            op: Op::Const(c),
        });
        v
    }

    fn known(&self, v: Val) -> &Known {
        &self.known[v.0 as usize]
    }

    fn constant(&self, v: Val) -> Option<u32> {
        match *self.known(v) {
            Known::Const(c) => Some(c),
            _ => None,
        }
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

    fn offset(&self, values: &[ValInfo], op: &mut Op) {
        let bank = |v: Val| values[v.0 as usize].bank;
        if let Op::SLoad {
            soffset, offset, ..
        } = op
        {
            let Some(so) = *soffset else { return };
            let sgpr = |v: Val| bank(v) == Bank::Sgpr;
            let (base, bytes) = match *self.known(so) {
                Known::Const(c) => (None, c),
                Known::Plus(base, c) if sgpr(base) => (Some(base), c),
                Known::ShiftedPlus(base, k, bytes) => match self.shifts.get(&(base, k)) {
                    Some(&shifted) if sgpr(shifted) => (Some(shifted), bytes),
                    _ => return,
                },
                _ => return,
            };
            if let Ok(add) = i32::try_from(bytes)
                && let Some(sum) = offset.checked_add(add)
                && (0..1 << 23).contains(&sum)
            {
                *offset = sum;
                *soffset = base;
            }
            return;
        }
        if let Op::GlobalLoad {
            base: Some(_),
            addr,
            offset,
            ..
        }
        | Op::GlobalStore {
            base: Some(_),
            addr,
            offset,
            ..
        } = op
        {
            let vgpr = |v: Val| bank(v) == Bank::Vgpr;
            let (base, bytes) = match *self.known(*addr) {
                Known::Plus(base, c) if vgpr(base) => (base, c),
                Known::ShiftedPlus(base, k, bytes) => match self.shifts.get(&(base, k)) {
                    Some(&shifted) if vgpr(shifted) => (shifted, bytes),
                    _ => return,
                },
                _ => return,
            };
            if let Ok(add) = i32::try_from(bytes)
                && let Some(sum) = offset.checked_add(add)
                && (0..1 << 23).contains(&sum)
            {
                *offset = sum;
                *addr = base;
            }
            return;
        }
        if let Op::DsLoad { vaddr, offset, .. } | Op::DsStore { vaddr, offset, .. } = op {
            let vgpr = |v: Val| bank(v) == Bank::Vgpr;
            let (base, bytes) = match *self.known(*vaddr) {
                Known::Plus(base, c) if vgpr(base) => (base, c),
                Known::ShiftedPlus(base, k, bytes) => match self.shifts.get(&(base, k)) {
                    Some(&shifted) if vgpr(shifted) => (shifted, bytes),
                    _ => return,
                },
                _ => return,
            };
            if let Ok(add) = u16::try_from(bytes)
                && let Some(sum) = offset.checked_add(add)
            {
                *offset = sum;
                *vaddr = base;
            }
            return;
        }
        if let Op::ScratchLoad { voff, offset, .. } | Op::ScratchStore { voff, offset, .. } = op {
            let Some(vo) = *voff else { return };
            let vgpr = |v: Val| bank(v) == Bank::Vgpr;
            let (base, bytes) = match *self.known(vo) {
                Known::Const(c) => (None, c),
                Known::Plus(base, c) if vgpr(base) => (Some(base), c),
                Known::ShiftedPlus(base, k, bytes) => match self.shifts.get(&(base, k)) {
                    Some(&shifted) if vgpr(shifted) => (Some(shifted), bytes),
                    _ => return,
                },
                _ => return,
            };
            if let Ok(add) = i32::try_from(bytes)
                && let Some(sum) = offset.checked_add(add)
                && (0..1 << 23).contains(&sum)
            {
                *offset = sum;
                *voff = base;
            }
            return;
        }
        let (Op::BufferLoad { voff, offset, .. } | Op::BufferStore { voff, offset, .. }) = op
        else {
            return;
        };
        let Some(vo) = *voff else { return };
        let vgpr = |v: Val| bank(v) == Bank::Vgpr;
        let (base, bytes) = match *self.known(vo) {
            Known::Const(c) => (None, c),
            Known::Plus(base, c) if vgpr(base) => (Some(base), c),
            Known::ShiftedPlus(base, k, bytes) => match self.shifts.get(&(base, k)) {
                Some(&shifted) if vgpr(shifted) => (Some(shifted), bytes),
                _ => return,
            },
            _ => return,
        };
        if let Some(sum) = offset.checked_add(bytes)
            && sum < (1 << 24)
        {
            *offset = sum;
            *voff = base;
        }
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
        if let (Some(x), Some(y)) = (ca, cb) {
            return fold_bin_const(bank, bin, x, y).map(Op::Const);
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
            (BinOp::Add, None, Some(c2)) => {
                let Known::Plus(x, c1) = *self.known(a) else {
                    return None;
                };
                if bank == Bank::Vgpr || func.values[x.0 as usize].bank == bank {
                    let sum = self.emit_const(func, out, c1.wrapping_add(c2));
                    Some(Op::Bin(BinOp::Add, x, sum))
                } else {
                    None
                }
            }
            (BinOp::Add, Some(c2), None) => {
                let Known::Plus(x, c1) = *self.known(b) else {
                    return None;
                };
                if bank == Bank::Vgpr || func.values[x.0 as usize].bank == bank {
                    let sum = self.emit_const(func, out, c1.wrapping_add(c2));
                    Some(Op::Bin(BinOp::Add, x, sum))
                } else {
                    None
                }
            }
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
            (BinOp::Shl, _, Some(k)) if k < 31 && !matches!(self.known(a), Known::Plus(..)) => {
                let &prev = self.shifts.get(&(a, k))?;
                (func.values[prev.0 as usize].bank == bank).then_some(Op::Copy(prev))
            }
            _ => None,
        }
    }

    /// Records what `op`, as simple as it will get, says of `dst`.
    fn learn(&mut self, values: &[ValInfo], dst: Val, op: &Op) {
        let known = match *op {
            Op::Const(c) => Known::Const(c),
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
            Op::Bin(BinOp::Add, a, b) => match (self.constant(a), self.constant(b)) {
                (Some(c), None) => Known::Plus(b, c),
                (None, Some(c)) => Known::Plus(a, c),
                _ => Known::Nothing,
            },
            Op::Bin(BinOp::Shl, a, b) => match (self.known(a), self.constant(b)) {
                (&Known::Plus(base, c), Some(k)) if k < 31 => c
                    .checked_shl(k)
                    .map_or(Known::Nothing, |bytes| Known::ShiftedPlus(base, k, bytes)),
                (_, Some(k)) if k < 31 => {
                    self.shifts.insert((a, k), dst);
                    Known::Nothing
                }
                _ => Known::Nothing,
            },
            _ => Known::Nothing,
        };
        self.known[dst.0 as usize] = known;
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
    for blk in &mut func.blocks {
        for phi in &blk.phis {
            let of = |v: Val| bytes[v.0 as usize].unwrap_or_else(|| own(v));
            let mut ways = phi.incoming.iter().map(|&(_, v)| of(v));
            let first = ways.next().unwrap_or_else(|| own(phi.dst));
            let common = ways.fold(first, |c, w| kept(c, |i| c[i] == w[i], Byte::Unknown));
            bytes[phi.dst.0 as usize] = Some(common);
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
            let whole = match found[0] {
                Byte::Of(w, 0) if found == of(w) => Some(w),
                _ => None,
            };
            bytes[d.0 as usize] = Some(found);
            let Some(w) = whole else { continue };
            let (wi, di) = (&func.values[w.0 as usize], &func.values[d.0 as usize]);
            let fits = wi.width == 1 && (di.bank == Bank::Vgpr || wi.bank == di.bank);
            if w != d && fits {
                inst.op = Op::Copy(w);
            }
        }
    }
}

struct Address {
    root: [Val; 2],
    word: Option<Val>,
    offset: i32,
}

fn global_addresses(func: &mut Function) {
    let mut def: Vec<Option<Op>> = vec![None; func.values.len()];
    for inst in func.blocks.iter().flat_map(|b| &b.insts) {
        if let Some(d) = inst.dst {
            def[d.0 as usize] = Some(inst.op.clone());
        }
    }
    let op = |v: Val| def[v.0 as usize].as_ref();
    let uniform = |v: Val| func.values[v.0 as usize].bank == Bank::Sgpr;
    let konst = |v: Val| match op(v) {
        Some(&Op::Const(k)) => Some(k),
        _ => None,
    };
    let scalar = |v: Val| match op(v) {
        Some(&Op::Copy(s)) if uniform(s) => s,
        _ => v,
    };
    let widened = |v: Val| match op(v) {
        Some(&Op::AddU64(a, b)) => [(a, b), (b, a)]
            .into_iter()
            .find_map(|(x, [y, g])| (konst(g) == Some(0)).then_some((x, y))),
        _ => None,
    };
    let halves = |lo: Val, hi: Val| match (op(lo), op(hi)) {
        (Some(&Op::Extract(s, 0)), Some(&Op::Extract(t, 1))) if s == t => Some(s),
        _ => None,
    };
    let found = |addr: Val, offset: i32| -> Option<Address> {
        let (mut root, mut sum) = match op(addr) {
            Some(Op::Combine(parts)) => {
                let &[lo, hi] = &parts[..] else { return None };
                let root = [scalar(lo), scalar(hi)];
                (Some(root), halves(root[0], root[1]))
            }
            Some(Op::AddU64(..)) => (None, Some(addr)),
            _ => return None,
        };
        let mut offset = offset;
        while let Some((x, y)) = sum.and_then(widened) {
            let x = x.map(scalar);
            match konst(y).and_then(|c| offset.checked_add(i32::try_from(c).ok()?)) {
                Some(o) if o < 1 << 23 => {
                    root = Some(x);
                    sum = halves(x[0], x[1]);
                    offset = o;
                }
                _ if uniform(x[0]) && uniform(x[1]) => {
                    return Some(Address {
                        root: x,
                        word: Some(y),
                        offset,
                    });
                }
                _ => break,
            }
        }
        Some(Address {
            root: root?,
            word: None,
            offset,
        })
    };
    let mut plans = Vec::new();
    let mut splans = Vec::new();
    for (b, blk) in func.blocks.iter_mut().enumerate() {
        for (i, inst) in blk.insts.iter_mut().enumerate() {
            if let Some(GlobalAddrMut {
                base: None,
                addr: &mut addr,
                offset: &mut offset,
            }) = inst.op.global_address()
                && let Some(at) = found(addr, offset)
            {
                plans.push(AddressPlan {
                    block: b,
                    inst: i,
                    address: at,
                });
            } else if let Op::SLoad {
                base,
                soffset: None,
                offset,
                ..
            } = inst.op
                && func.values[base.0 as usize].width == 2
                && let Some(at) = found(base, offset)
                && (at.word.is_some() || at.offset != offset)
                && at.root.iter().all(|&v| uniform(v))
                && at.word.is_none_or(uniform)
            {
                splans.push(AddressPlan {
                    block: b,
                    inst: i,
                    address: at,
                });
            }
        }
    }
    readdressed(func, plans, splans);
}

struct AddressPlan {
    block: usize,
    inst: usize,
    address: Address,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct MadeKey {
    block: usize,
    scalar: bool,
    parts: Vec<Val>,
}

struct PendingInsert {
    block: usize,
    inst_idx: usize,
    inst: Inst,
}

#[derive(Default)]
struct Made {
    vals: BTreeMap<MadeKey, Val>,
    inserts: Vec<PendingInsert>,
}

impl Made {
    fn of(
        &mut self,
        func: &mut Function,
        (b, i): (usize, usize),
        scalar: bool,
        parts: Vec<Val>,
    ) -> Val {
        *self
            .vals
            .entry(MadeKey {
                block: b,
                scalar,
                parts: parts.clone(),
            })
            .or_insert_with(|| {
                let width = parts.len().max(1) as u8;
                let v = func.new_val(if scalar {
                    ValInfo::sgpr(width)
                } else {
                    ValInfo::vgpr(width)
                });
                let op = match parts[..] {
                    [] => Op::Const(0),
                    [one] => Op::Copy(one),
                    _ => Op::Combine(parts),
                };
                self.inserts.push(PendingInsert {
                    block: b,
                    inst_idx: i,
                    inst: Inst { dst: Some(v), op },
                });
                v
            })
    }
}

fn readdressed(func: &mut Function, plans: Vec<AddressPlan>, splans: Vec<AddressPlan>) {
    struct GlobalEdit {
        block: usize,
        inst: usize,
        base: Option<Val>,
        addr: Val,
        offset: i32,
    }
    struct SLoadEdit {
        block: usize,
        inst: usize,
        base: Val,
        soffset: Option<Val>,
        offset: i32,
    }
    let mut made = Made::default();
    let mut edits = Vec::new();
    for AddressPlan {
        block: b,
        inst: i,
        address: at,
    } in plans
    {
        let bank = |func: &Function, v: Val| func.values[v.0 as usize].bank;
        let root = at.root.to_vec();
        let (base, addr) = match at.word {
            Some(w) => {
                let base = made.of(func, (b, i), true, root);
                let w = if bank(func, w) == Bank::Vgpr {
                    w
                } else {
                    made.of(func, (b, i), false, vec![w])
                };
                (Some(base), w)
            }
            None if at.root.iter().all(|&v| bank(func, v) == Bank::Sgpr) => (
                Some(made.of(func, (b, i), true, root)),
                made.of(func, (b, i), false, Vec::new()),
            ),
            None => (None, made.of(func, (b, i), false, root)),
        };
        edits.push(GlobalEdit {
            block: b,
            inst: i,
            base,
            addr,
            offset: at.offset,
        });
    }
    let mut sedits = Vec::new();
    for AddressPlan {
        block: b,
        inst: i,
        address: at,
    } in splans
    {
        let base = made.of(func, (b, i), true, at.root.to_vec());
        sedits.push(SLoadEdit {
            block: b,
            inst: i,
            base,
            soffset: at.word,
            offset: at.offset,
        });
    }
    for edit in edits {
        if let Some(GlobalAddrMut { base, addr, offset }) =
            func.blocks[edit.block].insts[edit.inst].op.global_address()
        {
            *base = edit.base;
            *addr = edit.addr;
            *offset = edit.offset;
        }
    }
    for edit in sedits {
        if let Op::SLoad {
            base,
            soffset,
            offset,
            ..
        } = &mut func.blocks[edit.block].insts[edit.inst].op
        {
            *base = edit.base;
            *soffset = edit.soffset;
            *offset = edit.offset;
        }
    }
    made.inserts.sort_by_key(|ins| (ins.block, ins.inst_idx));
    for ins in made.inserts.into_iter().rev() {
        func.blocks[ins.block].insts.insert(ins.inst_idx, ins.inst);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LoadKey {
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
    SLoad {
        base: Val,
        soffset: Option<Val>,
        coherent: bool,
    },
}

impl LoadKey {
    fn valid_offset(self, off: i64) -> bool {
        match self {
            Self::Global { .. } => (-(1 << 23)..(1 << 23)).contains(&off),
            Self::Buffer { .. } => (0..(1 << 24)).contains(&off),
            Self::Ds { .. } => (0..=i64::from(u16::MAX)).contains(&off),
            Self::Scratch { .. } => (0..(1 << 23)).contains(&off),
            Self::SLoad { .. } => (0..(1 << 23)).contains(&off),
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

    fn make_op(self, offset: i64, part: Part, width: u8) -> Op {
        match self {
            Self::Global {
                base,
                addr,
                coherent,
            } => Op::GlobalLoad {
                base,
                addr,
                offset: offset as i32,
                width,
                part,
                coherent,
            },
            Self::Buffer {
                rsrc,
                voff,
                coherent,
            } => Op::BufferLoad {
                rsrc,
                voff,
                offset: offset as u32,
                width,
                part,
                coherent,
            },
            Self::Ds { vaddr } => Op::DsLoad {
                vaddr,
                offset: offset as u16,
                width,
                part,
            },
            Self::Scratch { voff } => Op::ScratchLoad {
                voff,
                offset: offset as i32,
                width,
                part,
            },
            Self::SLoad {
                base,
                soffset,
                coherent,
            } => Op::SLoad {
                base,
                soffset,
                offset: offset as i32,
                width,
                part,
                coherent,
            },
        }
    }

    fn val_info(self, width: u8) -> ValInfo {
        match self {
            Self::SLoad { .. } => ValInfo::sgpr(width),
            Self::Global { .. } | Self::Buffer { .. } | Self::Ds { .. } | Self::Scratch { .. } => {
                ValInfo::vgpr(width)
            }
        }
    }
}

#[derive(Clone, Copy)]
struct LoadInfo {
    key: LoadKey,
    offset: i64,
    bytes: u32,
    part: Part,
    width: u8,
}

fn part_bytes(part: Part, width: u8) -> u32 {
    match part {
        Part::Byte => 1,
        Part::Half => 2,
        Part::Dwords => 4 * u32::from(width),
    }
}

fn load_info(op: &Op) -> Option<LoadInfo> {
    let make = |key: LoadKey, offset: i64, part: Part, width: u8| LoadInfo {
        key,
        offset,
        bytes: part_bytes(part, width),
        part,
        width,
    };
    match *op {
        Op::GlobalLoad {
            base,
            addr,
            offset,
            width,
            part,
            coherent,
        } => Some(make(
            LoadKey::Global {
                base,
                addr,
                coherent,
            },
            i64::from(offset),
            part,
            width,
        )),
        Op::BufferLoad {
            rsrc,
            voff,
            offset,
            width,
            part,
            coherent,
        } => Some(make(
            LoadKey::Buffer {
                rsrc,
                voff,
                coherent,
            },
            i64::from(offset),
            part,
            width,
        )),
        Op::DsLoad {
            vaddr,
            offset,
            width,
            part,
        } => Some(make(LoadKey::Ds { vaddr }, i64::from(offset), part, width)),
        Op::ScratchLoad {
            voff,
            offset,
            width,
            part,
        } => Some(make(
            LoadKey::Scratch { voff },
            i64::from(offset),
            part,
            width,
        )),
        Op::SLoad {
            base,
            soffset,
            offset,
            width,
            part: Part::Dwords,
            coherent,
        } if width <= 4 => Some(make(
            LoadKey::SLoad {
                base,
                soffset,
                coherent,
            },
            i64::from(offset),
            Part::Dwords,
            width,
        )),
        _ => None,
    }
}

fn no_straddle(run: &[(usize, LoadInfo)], start: i64) -> bool {
    run.iter().all(|&(_, d)| {
        let rel = (d.offset - start) as u32;
        match d.part {
            Part::Dwords => rel.is_multiple_of(4),
            Part::Half => rel % 4 <= 2,
            Part::Byte => true,
        }
    })
}

struct WideSpan {
    key: LoadKey,
    offset: i64,
    part: Part,
    width: u8,
}

fn load_run(insts: &[Inst], i: usize) -> Option<(Vec<usize>, WideSpan)> {
    let first = load_info(&insts[i].op)?;
    if first.bytes >= 16 {
        return None;
    }
    let reach = insts[i + 1..].iter().position(|x| x.op.has_side_effects());
    let end = reach.map_or(insts.len(), |n| i + 1 + n);
    let mut start = first.offset;
    let mut len = first.bytes;
    let mut run = vec![(i, first)];
    let mut best: Option<(Vec<usize>, WideSpan)> = None;
    while len < 16 {
        let next = (i + 1..end).find_map(|j| {
            let d = load_info(&insts[j].op)
                .filter(|d| d.key == first.key && !run.iter().any(|&(k, _)| k == j))?;
            let fits = len + d.bytes <= 16;
            let after = d.offset == start + i64::from(len);
            let before = d.offset + i64::from(d.bytes) == start;
            (fits && (after || before)).then_some((j, d))
        });
        let Some((j, d)) = next else { break };
        start = start.min(d.offset);
        len += d.bytes;
        run.push((j, d));
        if first.key.valid_offset(start)
            && let Some((part, width)) = first.key.valid_span(len)
            && no_straddle(&run, start)
        {
            let idxs = run.iter().map(|&(k, _)| k).collect();
            best = Some((
                idxs,
                WideSpan {
                    key: first.key,
                    offset: start,
                    part,
                    width,
                },
            ));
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
    span: &WideSpan,
    d: LoadInfo,
    dst: Val,
) {
    let rel = (d.offset - span.offset) as u32;
    let word = (rel / 4) as u8;
    let bit_off = ((rel % 4) * 8) as u8;
    let elem_info = span.key.val_info(1);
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
    span: WideSpan,
) -> Vec<Inst> {
    let wide = func.new_val(span.key.val_info(span.width));
    let mut out = Vec::with_capacity(insts.len() + 2 * run.len());
    for (j, inst) in insts.into_iter().enumerate() {
        let (Some(d), Some(dst)) = (load_info(&inst.op).filter(|_| run.contains(&j)), inst.dst)
        else {
            out.push(inst);
            continue;
        };
        if j == run[0] {
            out.push(Inst {
                dst: Some(wide),
                op: span.key.make_op(span.offset, span.part, span.width),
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

fn edges(func: &Function) -> (Vec<Vec<BlockId>>, Vec<Vec<usize>>) {
    let succs: Vec<_> = func.blocks.iter().map(|b| b.term.succs()).collect();
    let mut preds = vec![Vec::new(); succs.len()];
    for (b, to) in succs.iter().enumerate() {
        to.iter().for_each(|s| preds[s.0].push(b));
    }
    (succs, preds)
}

const UNREACHED: usize = usize::MAX;

fn meet(idom: &[usize], num: &[usize], mut a: usize, mut b: usize) -> usize {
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

fn dominators(succs: &[Vec<BlockId>], preds: &[Vec<usize>]) -> (Vec<usize>, Vec<usize>) {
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

fn looped(succs: &[Vec<BlockId>], preds: &[Vec<usize>], idom: &[usize]) -> Vec<bool> {
    let n = succs.len();
    let dominates = |head: usize, mut b: usize| {
        while b != head && b != 0 {
            b = idom[b];
        }
        b == head
    };
    let mut looped = vec![false; n];
    for latch in (0..n).filter(|&b| idom[b] != UNREACHED) {
        for head in &succs[latch] {
            if !dominates(head.0, latch) {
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

/// A load goes out ahead of loads that wait on a load, into registers to spare.
fn hoist_loads(func: &mut Function) {
    let room = MOST_IN_FLIGHT.min(crate::regalloc::spare_vgprs(func));
    let banks: Vec<Bank> = func.values.iter().map(|v| v.bank).collect();
    let widths: Vec<u8> = func.values.iter().map(|v| v.width).collect();
    let mut waits = vec![0u32; func.values.len()];
    for blk in &mut func.blocks {
        let made: Vec<Val> = blk.insts.iter().filter_map(|i| i.dst).collect();
        for inst in &blk.insts {
            let mut most = 0;
            inst.op.visit_uses(|u| most = most.max(waits[u.0 as usize]));
            if let Some(d) = inst.dst {
                waits[d.0 as usize] = most + u32::from(inst.op.is_load());
            }
        }
        let mut term_reads = Vec::new();
        blk.term.visit_uses(|u| term_reads.push(u));
        let mut i = 0;
        while i < blk.insts.len() {
            if blk.insts[i].op.is_load() {
                hoist_cone(
                    &mut blk.insts,
                    i,
                    room,
                    &widths,
                    &banks,
                    &waits,
                    &term_reads,
                );
            }
            i += 1;
        }
        made.iter().for_each(|d| waits[d.0 as usize] = 0);
    }
}

/// Past this many dwords waiting, a hoist holds more registers than it
const MOST_IN_FLIGHT: usize = 64;

fn in_flight(insts: &[Inst], at: usize, widths: &[u8]) -> usize {
    let mut read = BTreeSet::new();
    let mut dwords = 0;
    for inst in insts[..at].iter().rev() {
        if let Some(d) = inst.dst.filter(|d| inst.op.is_load() && !read.contains(d)) {
            dwords += usize::from(widths[d.0 as usize]);
        }
        inst.op.visit_uses(|u| {
            read.insert(u);
        });
    }
    dwords
}

fn scc_kept(window: &[&Inst], later: &BTreeSet<Val>, banks: &[Bank]) -> bool {
    let in_scc = |v: Val| banks[v.0 as usize] == Bank::Scc;
    let mut pending: BTreeMap<Val, usize> = BTreeMap::new();
    for inst in window {
        inst.op.visit_uses(|u| {
            if in_scc(u) {
                *pending.entry(u).or_default() += 1;
            }
        });
    }
    for &v in later.iter().filter(|&&v| in_scc(v)) {
        *pending.entry(v).or_default() += 1;
    }
    let made: BTreeSet<Val> = window.iter().filter_map(|i| i.dst).collect();
    let mut live: Option<Val> = pending.keys().copied().find(|v| !made.contains(v));
    for inst in window {
        inst.op.visit_uses(|u| {
            if let Some(n) = pending.get_mut(&u) {
                *n -= 1;
            }
        });
        let open = live.is_some_and(|v| pending.get(&v).is_some_and(|&n| n > 0));
        let dst = inst.dst.map(|d| banks[d.0 as usize]);
        let writes = dst == Some(Bank::Scc) || crate::gfx12::clobbers_scc(&inst.op, dst);
        if writes && open {
            return false;
        }
        if dst == Some(Bank::Scc) {
            live = inst.dst;
        }
    }
    true
}

fn hoist_cone(
    insts: &mut Vec<Inst>,
    i: usize,
    room: usize,
    widths: &[u8],
    banks: &[Bank],
    waits: &[u32],
    term_reads: &[Val],
) {
    let wait = |x: &Inst| x.dst.map_or(0, |d| waits[d.0 as usize]);
    let mine = wait(&insts[i]);
    let fence = |x: &Inst| x.op.has_side_effects() || x.op.is_load() && wait(x) <= mine;
    let start = insts[..i].iter().rposition(fence).map_or(0, |k| k + 1);
    let width = insts[i]
        .dst
        .map_or(0, |d| usize::from(widths[d.0 as usize]));
    if in_flight(insts, start, widths) + width > room {
        return;
    }
    let mut needed: Vec<Val> = Vec::new();
    insts[i].op.visit_uses(|u| needed.push(u));
    let mut cone = vec![false; i - start];
    for k in (start..i).rev() {
        if insts[k].dst.is_some_and(|d| needed.contains(&d)) {
            cone[k - start] = true;
            insts[k].op.visit_uses(|u| needed.push(u));
        }
    }
    if cone.iter().all(|&c| c) {
        return;
    }
    let first = |k: usize| k == i - start || cone[k];
    let order: Vec<usize> = (0..=i - start)
        .filter(|&k| first(k))
        .chain((0..=i - start).filter(|&k| !first(k)))
        .collect();
    let mut later: BTreeSet<Val> = term_reads.iter().copied().collect();
    for inst in &insts[i + 1..] {
        inst.op.visit_uses(|u| {
            later.insert(u);
        });
    }
    let window: Vec<&Inst> = order.iter().map(|&k| &insts[start + k]).collect();
    if !scc_kept(&window, &later, banks) {
        return;
    }
    let mut taken: Vec<Option<Inst>> = insts.drain(start..=i).map(Some).collect();
    let moved = order.iter().filter_map(|&k| taken[k].take());
    insts.splice(start..start, moved.collect::<Vec<_>>());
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
    let dominates = |a: usize, mut b: usize| {
        while b != a && b != 0 && b != UNREACHED {
            b = idom[b];
        }
        b == a
    };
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
                dominates(first.block, b)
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

fn is_u24_op(op: &Op, u24: &[bool], konst: &[Option<u32>]) -> bool {
    let small = |v: Val| u24[v.0 as usize];
    match *op {
        Op::Const(c) => c <= 0xff_ffff,
        Op::LaneId | Op::Un(UnOp::BitCount, _) => true,
        Op::Copy(x) => small(x),
        Op::BfeU32 { width, .. } => width <= 24,
        Op::Bin(BinOp::And | BinOp::MinU, x, y) => small(x) || small(y),
        Op::Bin(BinOp::Or | BinOp::Xor | BinOp::MaxU, x, y) => small(x) && small(y),
        Op::Bin(BinOp::Lshr, _, k) => konst[k.0 as usize].is_some_and(|s| s >= 8),
        Op::Select {
            if_true, if_false, ..
        } => small(if_true) && small(if_false),
        Op::SLoad { part, .. }
        | Op::BufferLoad { part, .. }
        | Op::GlobalLoad { part, .. }
        | Op::ScratchLoad { part, .. }
        | Op::DsLoad { part, .. } => matches!(part, Part::Byte | Part::Half),
        _ => false,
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
    u24: Vec<bool>,
    bin: Vec<Option<BinDef>>,
}

impl ValuInfo {
    fn analyze(func: &Function) -> Self {
        let n = func.values.len();
        let mut info = Self {
            uses: vec![0; n],
            konst: vec![None; n],
            u24: vec![false; n],
            bin: vec![None; n],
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
                if is_u24_op(&inst.op, &info.u24, &info.konst) {
                    info.u24[d.0 as usize] = true;
                }
                if let Op::Bin(op, lhs, rhs) = inst.op {
                    info.bin[d.0 as usize] = Some(BinDef { op, lhs, rhs });
                }
            }
            blk.term.visit_uses(|u| info.uses[u.0 as usize] += 1);
        }
        info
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
                    if self.u24[a.0 as usize]
                        && self.u24[b.0 as usize]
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
                BinOp::Mul if info.u24[x.0 as usize] && info.u24[y.0 as usize] => {
                    Some(Op::Bin(BinOp::MulU24, x, y))
                }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum StoreKey {
    Buffer {
        rsrc: Val,
        voff: Option<Val>,
        coherent: bool,
    },
    Global {
        base: Option<Val>,
        addr: Val,
        coherent: bool,
    },
    Scratch {
        voff: Option<Val>,
    },
}

#[derive(Clone, Copy)]
struct NarrowStore {
    key: StoreKey,
    offset: i64,
    data: Val,
}

fn narrow_store(inst: &Inst) -> Option<NarrowStore> {
    match inst.op {
        Op::BufferStore {
            rsrc,
            voff,
            data,
            offset,
            width: 1,
            part: Part::Dwords,
            coherent,
        } => Some(NarrowStore {
            key: StoreKey::Buffer {
                rsrc,
                voff,
                coherent,
            },
            offset: i64::from(offset),
            data,
        }),
        Op::GlobalStore {
            base,
            addr,
            data,
            offset,
            width: 1,
            part: Part::Dwords,
            coherent,
        } => Some(NarrowStore {
            key: StoreKey::Global {
                base,
                addr,
                coherent,
            },
            offset: i64::from(offset),
            data,
        }),
        Op::ScratchStore {
            voff,
            data,
            offset,
            width: 1,
            part: Part::Dwords,
        } => Some(NarrowStore {
            key: StoreKey::Scratch { voff },
            offset: i64::from(offset),
            data,
        }),
        _ => None,
    }
}

fn widen_stores(func: &mut Function) {
    for bi in 0..func.blocks.len() {
        let old = core::mem::take(&mut func.blocks[bi].insts);
        let mut out: Vec<Inst> = Vec::with_capacity(old.len());
        let mut i = 0;
        while i < old.len() {
            let Some(NarrowStore {
                key,
                offset,
                data: first,
            }) = narrow_store(&old[i])
            else {
                out.push(old[i].clone());
                i += 1;
                continue;
            };
            let mut vals = vec![first];
            for inst in old[i + 1..].iter().take(3) {
                match narrow_store(inst) {
                    Some(NarrowStore {
                        key: k,
                        offset: o,
                        data: v,
                    }) if k == key && o == offset + vals.len() as i64 * 4 => {
                        vals.push(v);
                    }
                    _ => break,
                }
            }
            if vals.len() == 1 {
                out.push(old[i].clone());
                i += 1;
                continue;
            }
            i += vals.len();
            let width = vals.len() as u8;
            let wide = func.new_val(ValInfo::vgpr(width));
            out.push(Inst {
                dst: Some(wide),
                op: Op::Combine(vals),
            });
            let op = match key {
                StoreKey::Buffer {
                    rsrc,
                    voff,
                    coherent,
                } => Op::BufferStore {
                    rsrc,
                    voff,
                    data: wide,
                    offset: offset as u32,
                    width,
                    part: Part::Dwords,
                    coherent,
                },
                StoreKey::Global {
                    base,
                    addr,
                    coherent,
                } => Op::GlobalStore {
                    base,
                    addr,
                    data: wide,
                    offset: offset as i32,
                    width,
                    part: Part::Dwords,
                    coherent,
                },
                StoreKey::Scratch { voff } => Op::ScratchStore {
                    voff,
                    data: wide,
                    offset: offset as i32,
                    width,
                    part: Part::Dwords,
                },
            };
            out.push(Inst { dst: None, op });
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
        hoist_loads(&mut f);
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
        hoist_loads(&mut f);
        let at = |v: Val| f.blocks[0].insts.iter().position(|i| i.dst == Some(v));
        assert!(
            at(first) < at(plain) && at(plain) < at(gathered),
            "a load whose address is ready waits behind one that reads a load"
        );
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
        let cond = f.emit(b, ValInfo::VCC, Op::Cmp(CmpOp::LtU32, zero, one));
        let pick = Op::Select {
            cond,
            if_true: x,
            if_false: y,
        };
        let picked = f.emit(b, ValInfo::V1, pick);
        fold_constants_and_offsets(&mut f);
        let made = f.blocks[0].insts.iter().find(|i| i.dst == Some(picked));
        assert_eq!(made.map(|i| &i.op), Some(&Op::Copy(x)));
    }

    #[test]
    fn a_sum_is_shared_by_the_lanes_it_was_made_for() {
        let mut f = Function::new(0, 0, 0);
        let b = f.new_block();
        let x = f.emit(b, ValInfo::V1, Op::LaneId);
        let twice = |f: &mut Function| f.emit(b, ValInfo::V1, Op::Bin(BinOp::Add, x, x));
        let some = f.emit(b, ValInfo::VCC, Op::Cmp(CmpOp::LtU32, x, x));
        let all = f.emit(b, ValInfo::S1, Op::ExecSaveAnd(some));
        let [few, again] = [0; 2].map(|_| twice(&mut f));
        f.emit_void(b, Op::ExecSet(all));
        let every = twice(&mut f);
        share_values(&mut f);
        let made = |v: Val| f.blocks[0].insts.iter().any(|i| i.dst == Some(v));
        assert!(made(few) && !made(again), "made twice for the same lanes");
        assert!(made(every), "lanes that were off are handed nothing");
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
}
