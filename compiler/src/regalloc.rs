use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use alloc::{format, vec};
use core::ops::Range;

use crate::gfx12::encode::MAX_VGPRS;
use crate::ir::{Bank, BlockId, Function, Inst, Op, Val, ValInfo};
pub use crate::ir::{EdgeCopy, PhysLoc, RegAlloc};
use crate::record::CompileError;

pub fn allocate(func: &Function) -> Result<RegAlloc, CompileError> {
    allocate_inner(func).map_err(|(_, e)| e)
}

pub fn allocate_or_spill(func: &mut Function) -> Result<RegAlloc, CompileError> {
    let mut spiller = crate::spill::Spiller::default();
    let limit = [sgpr_limit(func).into(), crate::spill::vgpr_limit(func)];
    let mut target = limit;
    for _ in 0..32 {
        match allocate_inner(func) {
            Ok(ra) => return Ok(ra),
            Err((None, e)) => return Err(e),
            Err((Some(bank), e)) => {
                let file = usize::from(bank == Bank::Vgpr);
                let (target, limit) = (&mut target[file], limit[file]);
                *target = target.saturating_sub(8).max(limit.min(64) / 2);
                if !spiller.spill(func, bank, *target)? {
                    return Err(e);
                }
            }
        }
    }
    allocate(func)
}

/// The scalars values may take: all but the register that breaks a cycle of
/// copies and the one after it, and never fewer than launch loads.
fn sgpr_limit(func: &Function) -> u8 {
    let card = crate::spec::Regs::default().sgprs - 2;
    let launch = func.min_sgprs.min(card.into()) as u8;
    func.regs.sgprs.saturating_sub(2).max(launch)
}

fn allocate_inner(func: &Function) -> Result<RegAlloc, (Option<Bank>, CompileError)> {
    let vgprs = func.regs.vgprs.saturating_sub(func.rows.into());
    let flow = Flow::new(func);
    let sgprs = sgpr_limit(func);
    let sgpr_limit = u32::from(sgprs);
    if let Some(live) = flow.over_limit(false, sgpr_limit) {
        return Err((
            Some(Bank::Sgpr),
            CompileError::new(format!(
                "out of SGPR registers: at least {live} live at once (limit {sgpr_limit}, no spilling)"
            )),
        ));
    }
    let vgpr_limit = u32::from(vgprs.saturating_sub(2));
    if let Some(live) = flow.over_limit(true, vgpr_limit) {
        return Err((
            Some(Bank::Vgpr),
            CompileError::new(format!(
                "out of VGPR registers: at least {live} live at once (limit {vgpr_limit}, no spilling)"
            )),
        ));
    }
    let webs = Webs::new(&flow);
    let mut loc = flow.fixed.clone();
    let kept = (0..32u8).filter(|r| func.kept_sgprs >> r & 1 != 0);
    let mut max = [0u32; 2];
    for (v, l) in loc.iter().enumerate() {
        let w = u32::from(func.values[v].width);
        match *l {
            Some(PhysLoc::Sgpr(r)) => max[0] = max[0].max(u32::from(r) + w),
            Some(PhysLoc::Vgpr(r)) => max[1] = max[1].max(u32::from(r) + w),
            Some(PhysLoc::Scc) | None => {}
        }
    }
    for r in kept.clone() {
        max[0] = max[0].max(u32::from(r) + 1);
    }
    let defs = func.blocks.iter().flat_map(|b| {
        let phis = b.phis.iter().map(|p| p.dst);
        phis.chain(b.insts.iter().filter_map(|i| i.dst))
    });
    for d in defs.filter(|d| flow.fixed[d.0 as usize].is_none()) {
        let v = d.0 as usize;
        if loc[v].is_some() {
            continue;
        }
        struct BankFile {
            index: usize,
            limit: u8,
            name: &'static str,
            wrap: fn(u8) -> PhysLoc,
        }
        let BankFile {
            index: f,
            limit,
            name,
            wrap,
        } = match func.values[v].bank {
            Bank::Sgpr | Bank::Vcc => BankFile {
                index: 0,
                limit: sgprs,
                name: "SGPR",
                wrap: PhysLoc::Sgpr,
            },
            Bank::Vgpr => BankFile {
                index: 1,
                limit: vgprs.saturating_sub(2) as u8,
                name: "VGPR",
                wrap: PhysLoc::Vgpr,
            },
            Bank::Scc => continue,
        };
        let web = &webs.members[webs.home[v].0 as usize];
        let taken: Vec<[bool; 256]> = (web.iter())
            .map(|&m| {
                let mut busy = [false; 256];
                let mut take = |r: u8, w: u8| {
                    let to = (usize::from(r) + usize::from(w)).min(busy.len());
                    busy[usize::from(r)..to].fill(true);
                };
                if f == 0 {
                    kept.clone().for_each(|r| take(r, 1));
                }
                for &u in &webs.near[m as usize] {
                    if let Some(PhysLoc::Sgpr(r) | PhysLoc::Vgpr(r)) = loc[u as usize] {
                        take(r, func.values[u as usize].width);
                    }
                }
                busy
            })
            .collect();
        let fits = |base: u16| {
            web.iter().zip(&taken).all(|(&m, busy)| {
                let width = func.values[m as usize].width;
                let r = base + webs.home[m as usize].1;
                r.is_multiple_of(u16::from(align(func.values[m as usize])))
                    && r + u16::from(width) <= u16::from(limit)
                    && (r..r + u16::from(width)).all(|k| !busy[usize::from(k)])
            })
        };
        let mut wished = Vec::new();
        for &m in web {
            for &(u, by) in &webs.wish[m as usize] {
                if let Some(PhysLoc::Sgpr(r) | PhysLoc::Vgpr(r)) = loc[u as usize] {
                    let base = i32::from(r) + by - i32::from(webs.home[m as usize].1);
                    wished.extend(u16::try_from(base));
                }
            }
        }
        let ends = |b: u16| {
            let end =
                |&m: &u32| b + webs.home[m as usize].1 + u16::from(func.values[m as usize].width);
            web.iter().map(end).max().unwrap_or(b)
        };
        let granted = wished
            .into_iter()
            .find(|&b| fits(b) && u32::from(ends(b)) <= max[f]);
        let first = || (0..=u16::from(limit)).find(|&b| fits(b));
        let base = granted.or_else(first).ok_or_else(|| {
            (
                Some([Bank::Sgpr, Bank::Vgpr][f]),
                CompileError::new(format!(
                    "out of {name} registers: {} live at once (limit {limit}, no spilling)",
                    flow.peak(f == 1)
                )),
            )
        })?;
        for &m in web {
            let reg = (base + webs.home[m as usize].1) as u8;
            loc[m as usize] = Some(wrap(reg));
            max[f] = max[f].max(u32::from(reg) + u32::from(func.values[m as usize].width));
        }
    }
    let [max_sgpr, max_vgpr] = max;

    // Rows and scratch registers go just above the high-water mark, so small
    // shaders keep their occupancy.
    let mut min_vgpr = func.min_vgprs.max(1);
    for blk in &func.blocks {
        if let crate::ir::Term::TailJump { outputs, .. } = &blk.term {
            for &(v, _) in outputs {
                min_vgpr = min_vgpr.max(v as u32 + 1);
            }
        }
    }
    let scratch_sgpr_u32 = max_sgpr.max(func.min_sgprs);
    let row_base_u32 = max_vgpr.max(min_vgpr);
    let scratch_vgpr_u32 = row_base_u32 + u32::from(func.rows);
    let max_scratch_sgpr = u32::from(sgprs + 1);
    let max_scratch_vgpr = u32::from(func.regs.vgprs.saturating_sub(1));
    if scratch_sgpr_u32 >= max_scratch_sgpr {
        return Err((
            Some(Bank::Sgpr),
            CompileError::new(format!(
                "SGPR register allocation exhausted: needed {scratch_sgpr_u32} + scratch (limit {max_scratch_sgpr}, no spilling)"
            )),
        ));
    }
    if scratch_vgpr_u32 >= max_scratch_vgpr {
        return Err((
            Some(Bank::Vgpr),
            CompileError::new(format!(
                "VGPR register allocation exhausted: needed {scratch_vgpr_u32} + scratch (limit {max_scratch_vgpr}, no spilling)"
            )),
        ));
    }
    let scratch_sgpr = scratch_sgpr_u32 as u8;
    let row_base = row_base_u32 as u8;
    let scratch_vgpr = scratch_vgpr_u32 as u8;

    // An undefined value is whatever its phi's register holds: no copy.
    let mut undef = vec![false; func.values.len()];
    for inst in func.blocks.iter().flat_map(|b| &b.insts) {
        if let (Some(d), Op::Undef) = (inst.dst, &inst.op) {
            undef[d.0 as usize] = true;
        }
    }
    let mut edge_copies: BTreeMap<(BlockId, BlockId), Vec<EdgeCopy>> = BTreeMap::new();
    let mut used_scratch_s = false;
    let mut used_scratch_v = false;

    for (bi, blk) in func.blocks.iter().enumerate() {
        if blk.phis.is_empty() {
            continue;
        }
        let succ = BlockId(bi);
        let mut by_pred: BTreeMap<BlockId, Vec<ParallelMove<PhysLoc, u8>>> = BTreeMap::new();
        for phi in &blk.phis {
            let Some(dst_loc) = loc[phi.dst.0 as usize] else {
                continue;
            };
            let width = func.info(phi.dst).width;
            for &(pred, iv) in &phi.incoming {
                let src_loc = loc[iv.0 as usize].ok_or_else(|| {
                    (
                        None,
                        CompileError::new(format!(
                            "regalloc: unallocated phi incoming {iv:?} for {:?} in bb{bi} from bb{}",
                            phi.dst, pred.0
                        )),
                    )
                })?;
                if dst_loc != src_loc && !undef[iv.0 as usize] {
                    by_pred.entry(pred).or_default().push(ParallelMove {
                        dst: dst_loc,
                        src: src_loc,
                        payload: width,
                    });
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
            )
            .map_err(|e| (None, e))?;
            if !ordered.is_empty() {
                edge_copies.insert((pred, succ), ordered);
            }
        }
    }

    let num_sgprs = (max_sgpr.max(func.min_sgprs) + u32::from(used_scratch_s)).max(1);
    let num_vgprs = (scratch_vgpr_u32 + u32::from(used_scratch_v)).max(1);

    Ok(RegAlloc {
        loc,
        edge_copies,
        inst_relocs: BTreeMap::new(),
        entry_locs: BTreeMap::new(),
        num_sgprs,
        num_vgprs,
        scratch_sgpr,
        scratch_vgpr,
        row_base,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ParallelMove<L, W> {
    pub dst: L,
    pub src: L,
    pub payload: W,
}

/// Put parallel moves in an order in which no move
/// overwrites a source another still has to read. Where every pending move
/// is blocked the moves form a cycle, and the first one's source goes to
/// `scratch(src, payload)` first.
pub(crate) fn order_parallel_moves<L: Copy + PartialEq, W: Copy>(
    mut pending: Vec<ParallelMove<L, W>>,
    mut scratch: impl FnMut(L, W) -> Result<L, CompileError>,
) -> Result<Vec<ParallelMove<L, W>>, CompileError> {
    let mut out = Vec::new();
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .position(|m| !pending.iter().any(|other| other.src == m.dst));
        if let Some(pos) = ready {
            out.push(pending.swap_remove(pos));
        } else {
            let ParallelMove {
                src, payload: w, ..
            } = pending[0];
            let tmp = scratch(src, w)?;
            out.push(ParallelMove {
                dst: tmp,
                src,
                payload: w,
            });
            for m in &mut pending {
                if m.src == src {
                    m.src = tmp;
                }
            }
        }
    }
    Ok(out)
}

pub(crate) fn order_parallel_copies(
    pending: Vec<ParallelMove<PhysLoc, u8>>,
    scratch_sgpr: u8,
    scratch_vgpr: u8,
    used_scratch_s: &mut bool,
    used_scratch_v: &mut bool,
) -> Result<Vec<EdgeCopy>, CompileError> {
    let dwords = |m: ParallelMove<PhysLoc, u8>| {
        (0..m.payload).map(move |k| ParallelMove {
            dst: m.dst.above(k),
            src: m.src.above(k),
            payload: 1,
        })
    };
    let pending = pending.into_iter().flat_map(dwords).collect();
    let ordered = order_parallel_moves(pending, |src, _| match src {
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
    })?;
    let copy = |m: ParallelMove<PhysLoc, u8>| EdgeCopy {
        dst: m.dst,
        src: m.src,
        width: m.payload,
    };
    Ok(ordered.into_iter().map(copy).collect())
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Set(Vec<u64>);

impl Set {
    fn new(n: usize) -> Self {
        Self(vec![0; n.div_ceil(64)])
    }

    fn put(&mut self, v: usize) {
        self.0[v / 64] |= 1 << (v % 64);
    }

    fn drop(&mut self, v: usize) {
        self.0[v / 64] &= !(1 << (v % 64));
    }

    pub(crate) fn has(&self, v: usize) -> bool {
        self.0[v / 64] >> (v % 64) & 1 != 0
    }

    fn join(&mut self, o: &Self) {
        self.0.iter_mut().zip(&o.0).for_each(|(a, b)| *a |= b);
    }

    fn keep(&mut self, o: &Self) {
        self.0.iter_mut().zip(&o.0).for_each(|(a, b)| *a &= b);
    }

    fn cut(&mut self, o: &Self) {
        self.0.iter_mut().zip(&o.0).for_each(|(a, b)| *a &= !b);
    }

    pub(crate) fn ones(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().flat_map(|(i, &w)| {
            let rest = |&w: &u64| Some(w & (w - 1)).filter(|&w| w != 0);
            core::iter::successors(Some(w).filter(|&w| w != 0), rest)
                .map(move |w| i * 64 + w.trailing_zeros() as usize)
        })
    }
}

/// Only scalar tuples are aligned: a pair on an even register, three or
/// more on a fourth (aco's `get_stride`; `s_load_b96` needs 4-alignment).
fn align(v: ValInfo) -> u8 {
    match (v.bank, v.width) {
        (Bank::Vgpr, _) => 1,
        (_, 2) => 2,
        (_, w) if w >= 3 => 4,
        _ => 1,
    }
}

struct Tie {
    part: Val,
    whole: Val,
    at: u8,
}

fn repeats(inst: &Inst) -> Vec<Tie> {
    let Some(d) = inst.dst else {
        return Vec::new();
    };
    let tie = |part, whole, at| Tie { part, whole, at };
    match inst.op {
        Op::Copy(s) => vec![tie(d, s, 0)],
        Op::Extract(t, i) => vec![tie(d, t, i)],
        Op::Combine(ref parts) => (0..).zip(parts).map(|(i, &p)| tie(p, d, i)).collect(),
        Op::Wmma { acc, .. } => vec![tie(d, acc, 0)],
        _ => Vec::new(),
    }
}

fn wishes(func: &Function) -> Vec<Tie> {
    let phis = func.blocks.iter().flat_map(|b| &b.phis);
    let ties = phis.flat_map(|phi| {
        phi.incoming.iter().map(|&(_, x)| Tie {
            part: x,
            whole: phi.dst,
            at: 0,
        })
    });
    ties.collect()
}

struct Webs {
    near: Vec<Vec<u32>>,
    home: Vec<(u32, u16)>,
    members: Vec<Vec<u32>>,
    wish: Vec<Vec<(u32, i32)>>,
}

impl Webs {
    fn new(flow: &Flow) -> Self {
        let func = flow.func;
        let n = func.values.len();
        let mut made: Vec<Option<&Op>> = vec![None; n];
        for inst in func.blocks.iter().flat_map(|b| &b.insts) {
            if let Some(d) = inst.dst {
                made[d.0 as usize] = Some(&inst.op);
            }
        }
        let bank = |v: Val| func.info(v).bank;
        let free = |v: Val| {
            let held = !matches!(made[v.0 as usize], Some(Op::Const(_) | Op::Undef));
            held && flow.fixed[v.0 as usize].is_none()
        };
        let apt = |t: &Tie| {
            let within = u16::from(t.at) + u16::from(func.info(t.part).width)
                <= u16::from(func.info(t.whole).width);
            let file = matches!(bank(t.part), Bank::Sgpr | Bank::Vgpr);
            file && bank(t.part) == bank(t.whole) && within && free(t.part) && free(t.whole)
        };
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        struct TieKey {
            part: u32,
            whole: u32,
            at: u8,
        }
        let tie_range = |part: u32, whole: u32| {
            TieKey { part, whole, at: 0 }..=TieKey {
                part,
                whole,
                at: u8::MAX,
            }
        };
        let insts = func.blocks.iter().flat_map(|b| &b.insts);
        let same: BTreeSet<TieKey> = (insts.flat_map(repeats).filter(apt))
            .map(|t| TieKey {
                part: t.part.0,
                whole: t.whole.0,
                at: t.at,
            })
            .collect();
        let near = flow.interference(|d, v| match made[d as usize] {
            Some(Op::Combine(_)) => same.range(tie_range(v, d)).next().is_some(),
            Some(Op::Copy(_) | Op::Extract(..)) => same.range(tie_range(d, v)).next().is_some(),
            _ => false,
        });
        let mut webs = Self {
            near,
            home: (0..n as u32).map(|v| (v, 0)).collect(),
            members: (0..n as u32).map(|v| vec![v]).collect(),
            wish: vec![Vec::new(); n],
        };
        let aligned = |x: u32, y: u32, by: i32| {
            let places = |p, w| same.range(tie_range(p, w)).map(|t| i32::from(t.at));
            let (mut down, mut up) = (places(x, y), places(y, x));
            let tied = down.clone().chain(up.clone()).next().is_some();
            !tied || down.any(|at| at == by) || up.any(|at| at == -by)
        };
        let insts = func.blocks.iter().flat_map(|b| &b.insts);
        for t in insts.flat_map(repeats).filter(apt) {
            webs.tie(func, &t, &aligned);
        }
        for t in wishes(func).iter().filter(|t| apt(t)) {
            let p = t.part.0;
            let w = t.whole.0;
            let by = i32::from(t.at);
            webs.wish[p as usize].push((w, by));
            webs.wish[w as usize].push((p, -by));
        }
        for &TieKey {
            part: p, whole: w, ..
        } in &same
        {
            if webs.home[p as usize].0 != webs.home[w as usize].0 {
                webs.near[p as usize].push(w);
                webs.near[w as usize].push(p);
            }
        }
        webs
    }

    fn tie(&mut self, func: &Function, t: &Tie, aligned: &impl Fn(u32, u32, i32) -> bool) {
        let (from, at) = self.home[t.part.0 as usize];
        let (to, whole) = self.home[t.whole.0 as usize];
        if from == to {
            return;
        }
        let shift = i32::from(whole) + i32::from(t.at) - i32::from(at);
        let lift = (-shift).max(0);
        let spans = |web: u32, by: i32| -> Vec<(u32, Range<i32>)> {
            let span = |&v: &u32| {
                let r = i32::from(self.home[v as usize].1) + by;
                (v, r..r + i32::from(func.values[v as usize].width))
            };
            self.members[web as usize].iter().map(span).collect()
        };
        let (joining, there) = (spans(from, shift + lift), spans(to, lift));
        let apart = |(x, rx): &(u32, Range<i32>), (y, ry): &(u32, Range<i32>)| {
            let strangers = self.near[*x as usize].binary_search(y).is_err();
            rx.end <= ry.start
                || ry.end <= rx.start
                || (strangers && aligned(*x, *y, rx.start - ry.start))
        };
        let all = || joining.iter().chain(&there);
        let room = all().all(|(_, r)| r.end <= i32::from(MAX_VGPRS));
        let rung = |b: i32, (v, r): &(u32, Range<i32>)| {
            (b + r.start) % i32::from(align(func.values[*v as usize])) == 0
        };
        let lines = (0..4).any(|b| all().all(|m| rung(b, m)));
        if !room || !lines || !joining.iter().all(|x| there.iter().all(|y| apart(x, y))) {
            return;
        }
        self.members[from as usize].clear();
        self.members[to as usize] = all().map(|m| m.0).collect();
        for (v, r) in joining.into_iter().chain(there) {
            self.home[v as usize] = (to, r.start as u16);
        }
    }
}

/// Where each value is live, as the lanes carry it.
///
/// A scalar value follows the branches the wave takes. A vector value follows
/// the lanes: into a join with vector phis only from the blocks that name it,
/// whose copies run as the last thing their lanes do before waiting there
/// (`lower::flow`). Copies on an edge end what they overwrite on that edge.
/// Lanes leaving for a join further on are the only ones running at their
/// copies, so those copies keep clear of what those lanes carry there and
/// nothing else: the waiting lanes' registers are not theirs to write. The
/// lanes run on down the wave's branch until exec is written, and nothing
/// there may read for them what a copy took (`regcheck` holds it to that).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PhiCopy {
    dst: Val,
    target: BlockId,
    src: Val,
}

pub(crate) struct Flow<'a> {
    func: &'a Function,
    pub(crate) fixed: Vec<Option<PhysLoc>>,
    /// Each block's copies into phis.
    copies: Vec<Vec<PhiCopy>>,
    pub(crate) vgprs: Set,
    live_in: Vec<Set>,
}

impl<'a> Flow<'a> {
    pub(crate) fn new(func: &'a Function) -> Self {
        let n = func.values.len();
        let mut fixed = vec![None; n];
        let mut vgprs = Set::new(n);
        for (v, info) in func.values.iter().enumerate() {
            match info.bank {
                Bank::Vgpr => vgprs.put(v),
                Bank::Scc => fixed[v] = Some(PhysLoc::Scc),
                Bank::Sgpr | Bank::Vcc => {}
            }
        }
        for inst in func.blocks.iter().flat_map(|b| &b.insts) {
            if let (Some(d), Some(at)) = (inst.dst, func.fixed_loc(&inst.op)) {
                fixed[d.0 as usize] = Some(at);
            }
        }
        let mut copies = vec![Vec::new(); func.blocks.len()];
        for b in &func.blocks {
            for p in &b.phis {
                for &(from, x) in &p.incoming {
                    copies[from.0].push(PhiCopy {
                        dst: p.dst,
                        target: b.id,
                        src: x,
                    });
                }
            }
        }
        let defined = Self::defined(func, &fixed, &copies);
        let mut flow = Self {
            func,
            fixed,
            copies,
            vgprs,
            live_in: vec![Set::new(n); func.blocks.len()],
        };
        let mut changed = true;
        while changed {
            changed = false;
            for bi in (0..func.blocks.len()).rev() {
                let mut at = flow.walk(bi, |_, _, _| {});
                at.keep(&defined[bi]);
                changed |= at != flow.live_in[bi];
                flow.live_in[bi] = at;
            }
        }
        flow
    }

    /// The values some path defines before each block. A value is live only
    /// there: a phi's copy can name a value on an edge it is not defined
    /// on, for no lanes, as when exec is empty and the program skips the
    /// region that defines it. An undefined value is defined nowhere: a
    /// read of it may find whatever its register holds.
    fn defined(func: &Function, fixed: &[Option<PhysLoc>], copies: &[Vec<PhiCopy>]) -> Vec<Set> {
        let n = func.values.len();
        let mut from_launch = Set::new(n);
        (0..n)
            .filter(|&v| fixed[v].is_some())
            .for_each(|v| from_launch.put(v));
        let mut at = vec![from_launch; func.blocks.len()];
        let mut changed = true;
        while changed {
            changed = false;
            for (bi, blk) in func.blocks.iter().enumerate() {
                let mut out = at[bi].clone();
                blk.phis.iter().for_each(|p| out.put(p.dst.0 as usize));
                let made = blk.insts.iter().filter(|i| !matches!(i.op, Op::Undef));
                made.filter_map(|i| i.dst)
                    .for_each(|d| out.put(d.0 as usize));
                let lanes = copies[bi].iter().map(|c| c.target);
                for to in blk.term.succs().into_iter().chain(lanes) {
                    let mut next = at[to.0].clone();
                    next.join(&out);
                    changed |= next != at[to.0];
                    at[to.0] = next;
                }
            }
        }
        for (bi, blk) in func.blocks.iter().enumerate() {
            blk.phis.iter().for_each(|p| at[bi].put(p.dst.0 as usize));
        }
        at
    }

    fn interference(&self, spared: impl Fn(u32, u32) -> bool) -> Vec<Vec<u32>> {
        let vals = &self.func.values;
        let file = |v: usize| match vals[v].bank {
            Bank::Sgpr | Bank::Vcc => Some(false),
            Bank::Vgpr => Some(true),
            Bank::Scc => None,
        };
        let mut near = vec![Vec::new(); vals.len()];
        for bi in 0..self.func.blocks.len() {
            self.walk(bi, |d, live, _| {
                let d = d.0 as usize;
                let near_d = live.ones().filter(|&v| v != d && file(v) == file(d));
                for v in near_d.filter(|&v| !spared(d as u32, v as u32)) {
                    near[d].push(v as u32);
                    near[v].push(d as u32);
                }
            });
        }
        for n in &mut near {
            n.sort_unstable();
            n.dedup();
        }
        near
    }

    /// Lower bound on simultaneously live values that cannot coalesce
    /// (excluding copies, extracts, combines, wmma, constants and undefs).
    /// Stops at the first count past `limit` so huge shaders refuse at once.
    fn over_limit(&self, vector: bool, limit: u32) -> Option<u32> {
        let vals = &self.func.values;
        let mut independent = Set::new(vals.len());
        for (v, info) in vals.iter().enumerate() {
            if self.vgprs.has(v) == vector && info.bank != Bank::Scc {
                independent.put(v);
            }
        }
        for inst in self.func.blocks.iter().flat_map(|b| &b.insts) {
            if let Some(d) = inst.dst
                && matches!(
                    inst.op,
                    Op::Copy(_)
                        | Op::Extract(..)
                        | Op::Combine(_)
                        | Op::Wmma { .. }
                        | Op::Const(_)
                        | Op::Undef
                )
            {
                independent.drop(d.0 as usize);
            }
        }
        let mut over = None;
        for bi in 0..self.func.blocks.len() {
            self.walk(bi, |_, live, at_inst| {
                if !at_inst || over.is_some() {
                    return;
                }
                let mut count = 0u32;
                for v in live.ones().filter(|&v| independent.has(v)) {
                    count += u32::from(vals[v].width);
                    if count > limit {
                        over = Some(count);
                        return;
                    }
                }
            });
            if over.is_some() {
                return over;
            }
        }
        None
    }

    fn peak(&self, vector: bool) -> u32 {
        let vals = &self.func.values;
        let mut most = 0;
        for bi in 0..self.func.blocks.len() {
            self.walk(bi, |_, live, _| {
                let held = live.ones().filter(|&v| self.vgprs.has(v) == vector);
                let held = held.filter(|&v| vals[v].bank != Bank::Scc);
                most = most.max(held.map(|v| u32::from(vals[v].width)).sum());
            });
        }
        most
    }

    /// Walks block `bi` backward from its end, telling `def` each value it
    /// defines with the values live just after, and returns what is live at
    /// its start. A value with a fixed place holds it from launch, so nothing
    /// before its last use ends it.
    pub(crate) fn walk(&self, bi: usize, mut def: impl FnMut(Val, &Set, bool)) -> Set {
        let blk = &self.func.blocks[bi];
        let copies = &self.copies[bi];
        let succs = blk.term.succs();
        let mut lanes: Vec<BlockId> = copies.iter().map(|c| c.target).collect();
        lanes.retain(|t| !succs.contains(t));
        lanes.sort();
        lanes.dedup();
        let ways = succs.iter().map(|&s| (s, false));
        let mut after = Set::new(self.func.values.len());
        let mut leaving = after.clone();
        let mut live = after.clone();
        for (to, logical) in ways.chain(lanes.iter().map(|&t| (t, true))) {
            let into = copies.iter().filter(|c| c.target == to);
            let named = into.clone().any(|c| self.vgprs.has(c.dst.0 as usize));
            let phis = &self.func.blocks[to.0].phis;
            let waits = phis.iter().any(|p| self.vgprs.has(p.dst.0 as usize));
            let mut way = self.live_in[to.0].clone();
            if logical {
                way.keep(&self.vgprs);
                leaving.join(&way);
            } else if waits && !named {
                way.cut(&self.vgprs);
            }
            after.join(&way);
            into.for_each(|c| way.drop(c.dst.0 as usize));
            live.join(&way);
        }
        blk.term.visit_uses(|u| after.put(u.0 as usize));
        blk.term.visit_uses(|u| live.put(u.0 as usize));
        blk.term.visit_uses(|u| leaving.put(u.0 as usize));
        for c in copies {
            after.put(c.dst.0 as usize);
            leaving.put(c.dst.0 as usize);
        }
        for c in copies {
            def(
                c.dst,
                if lanes.contains(&c.target) {
                    &leaving
                } else {
                    &after
                },
                false,
            );
        }
        copies.iter().for_each(|c| live.put(c.src.0 as usize));
        for inst in blk.insts.iter().rev() {
            if let Some(d) = inst.dst.filter(|d| self.fixed[d.0 as usize].is_none()) {
                live.drop(d.0 as usize);
                if let Op::Wmma { a, b, .. } = inst.op {
                    [a, b].iter().for_each(|u| live.put(u.0 as usize));
                }
                if let Op::ImageAtomic { ref coords, .. } = inst.op {
                    coords.iter().for_each(|u| live.put(u.0 as usize));
                }
                def(d, &live, true);
            }
            inst.op.visit_uses(|u| live.put(u.0 as usize));
        }
        live
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{BinOp, CmpOp, Factors, Phi, Term, ValInfo};
    use crate::regcheck;

    fn reg(ra: &RegAlloc, v: Val) -> u8 {
        match ra.loc[v.0 as usize] {
            Some(PhysLoc::Sgpr(r) | PhysLoc::Vgpr(r)) => r,
            at => panic!("{v:?} is at {at:?}"),
        }
    }

    fn moved(moves: &[[u8; 3]]) -> (Vec<u8>, bool) {
        let pair = |&[dst, src, width]: &[u8; 3]| ParallelMove {
            dst: PhysLoc::Sgpr(dst),
            src: PhysLoc::Sgpr(src),
            payload: width,
        };
        let pending = moves.iter().map(pair).collect();
        let (mut scratch_s, mut scratch_v) = (false, false);
        let copies = order_parallel_copies(pending, 9, 9, &mut scratch_s, &mut scratch_v).unwrap();
        let mut regs: Vec<u8> = (0..10).collect();
        for c in copies {
            let (PhysLoc::Sgpr(d), PhysLoc::Sgpr(s)) = (c.dst, c.src) else {
                panic!("{c:?} left the scalar registers");
            };
            assert_eq!(c.width, 1);
            regs[usize::from(d)] = regs[usize::from(s)];
        }
        assert!(!scratch_v);
        (regs, scratch_s)
    }

    #[test]
    fn a_cycle_of_pairs_goes_round_one_scratch_register() {
        let (regs, scratch) = moved(&[[4, 6, 2], [6, 4, 2]]);
        assert_eq!(regs[4..8], [6, 7, 4, 5]);
        assert!(scratch);
    }

    #[test]
    fn a_pair_moves_over_its_own_upper_half() {
        let (regs, scratch) = moved(&[[4, 3, 2]]);
        assert_eq!(regs[3..6], [3, 3, 4]);
        assert!(!scratch);
        let (regs, _) = moved(&[[3, 4, 2], [5, 2, 1]]);
        assert_eq!(regs[2..6], [2, 4, 5, 2]);
    }

    #[test]
    fn a_part_and_its_whole_share_registers() {
        let mut func = Function::new(0, 0, 1);
        let b0 = func.new_block();
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let a = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, lid));
        let b = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Mul, lid, a));
        let t = func.emit(b0, ValInfo::V2, Op::Combine(vec![a, b]));
        let e = func.emit(b0, ValInfo::V1, Op::Extract(t, 1));
        func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, e, e));
        func.blocks[b0.0].term = Term::EndPgm;

        let ra = allocate(&func).unwrap();
        assert_eq!(regcheck::check(&func, &ra), Ok(()));
        assert_eq!(reg(&ra, a), reg(&ra, t));
        assert_eq!(reg(&ra, b), reg(&ra, t) + 1);
        assert_eq!(reg(&ra, e), reg(&ra, b));
    }

    #[test]
    fn a_part_sits_in_one_of_two_live_wholes() {
        let mut func = Function::new(0, 0, 1);
        let b0 = func.new_block();
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let p = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, lid));
        let q = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Mul, lid, p));
        let t = func.emit(b0, ValInfo::V2, Op::Combine(vec![p, q]));
        let u = func.emit(b0, ValInfo::V2, Op::Combine(vec![q, p]));
        let x = func.emit(b0, ValInfo::V1, Op::Extract(t, 0));
        let y = func.emit(b0, ValInfo::V1, Op::Extract(u, 0));
        func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, x, y));
        func.blocks[b0.0].term = Term::EndPgm;

        let ra = allocate(&func).unwrap();
        assert_eq!(regcheck::check(&func, &ra), Ok(()));
        assert!(reg(&ra, t).abs_diff(reg(&ra, u)) >= 2);
    }

    #[test]
    fn a_wmma_sums_over_an_accumulator_read_no_more() {
        let mut func = Function::new(0, 0, 1);
        let b0 = func.new_block();
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let wide = |func: &mut Function, n: u8| {
            let part = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, lid));
            func.emit(
                b0,
                ValInfo::vgpr(n),
                Op::Combine(vec![part; usize::from(n)]),
            )
        };
        let (a, b) = (wide(&mut func, 4), wide(&mut func, 4));
        let (kept, spent) = (wide(&mut func, 8), wide(&mut func, 8));
        let wmma = |func: &mut Function, acc| {
            let of = Factors::Halves;
            func.emit(b0, ValInfo::vgpr(8), Op::Wmma { a, b, acc, of })
        };
        let apart = wmma(&mut func, kept);
        let over = wmma(&mut func, spent);
        let last = wmma(&mut func, over);
        func.emit(b0, ValInfo::V1, Op::Extract(kept, 0));
        func.emit(b0, ValInfo::V1, Op::Extract(apart, 0));
        func.emit(b0, ValInfo::V1, Op::Extract(last, 0));
        func.blocks[b0.0].term = Term::EndPgm;

        let ra = allocate(&func).unwrap();
        assert_eq!(regcheck::check(&func, &ra), Ok(()));
        assert!(reg(&ra, apart).abs_diff(reg(&ra, kept)) >= 8);
        assert_eq!(reg(&ra, over), reg(&ra, spent));
        assert_eq!(reg(&ra, last), reg(&ra, spent));
    }

    #[test]
    fn a_phi_takes_the_register_of_what_it_carries() {
        let mut func = Function::new(0, 1, 1);
        let b0 = func.new_block();
        let b1 = func.new_block();
        let b2 = func.new_block();
        let s0 = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
        let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
        let low = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Add, s0, c1));
        let first = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Add, low, s0));
        func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Xor, low, first));
        func.blocks[b0.0].term = Term::Branch(b1);

        let i = func.new_val(ValInfo::S1);
        let next = func.emit(b1, ValInfo::S1, Op::Bin(BinOp::Add, i, c1));
        let incoming = vec![(b0, first), (b1, next)];
        func.blocks[b1.0].phis.push(Phi { dst: i, incoming });
        let done = func.emit(b1, ValInfo::SCC, Op::Cmp(CmpOp::EqU32, next, s0));
        func.blocks[b1.0].term = Term::CondBranchScc {
            cond: done,
            if_true: b2,
            if_false: b1,
        };
        func.blocks[b2.0].term = Term::EndPgm;

        let ra = allocate(&func).unwrap();
        assert_eq!(regcheck::check(&func, &ra), Ok(()));
        assert_eq!(reg(&ra, first), reg(&ra, i));
        assert_eq!(reg(&ra, next), reg(&ra, i));
        assert!(ra.edge_copies.is_empty());
    }

    #[test]
    fn huge_register_pressure_refuses_immediately() {
        let mut func = Function::new(0, 0, 1);
        let b0 = func.new_block();
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
        let mut vals = Vec::with_capacity(4096);
        for _ in 0..4096 {
            vals.push(func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1)));
        }
        let mut acc = vals[0];
        for &v in &vals[1..] {
            acc = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, acc, v));
        }
        let _ = acc;
        func.blocks[b0.0].term = Term::EndPgm;
        let err = allocate(&func).err().expect("4096 live VGPRs must fail");
        assert!(err.msg.contains("VGPR"), "got: {}", err.msg);
    }
}
