use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use alloc::{format, vec};
use core::fmt;

use crate::gfx12::encode::{MAX_SGPRS, MAX_VGPRS};
use crate::ir::{
    Addr, Bank, BinOp, BlockId, EdgeCopy, Function, Inst, Lane, Op, Phi, PhysLoc, RegAlloc, Term,
    UnOp, Val,
};
use crate::record::CompileError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SlotVal {
    pub val: Val,
    pub sub: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    Inst(usize),
    Term,
    Edge(BlockId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    Unallocated {
        val: Val,
    },
    OutOfRange {
        val: Val,
        loc: PhysLoc,
        width: u8,
    },
    BankMismatch {
        val: Val,
        bank: Bank,
        loc: PhysLoc,
    },
    FixedLocMismatch {
        block: BlockId,
        inst: usize,
        val: Val,
        expected: PhysLoc,
        actual: PhysLoc,
    },
    Misaligned {
        block: BlockId,
        site: Site,
        val: Val,
        loc: PhysLoc,
        align: u8,
    },
    InvalidOperand {
        block: BlockId,
        site: Site,
        msg: &'static str,
    },
    ScratchOutOfRange {
        loc: PhysLoc,
    },
    RowsOutOfRange {
        base: u8,
        count: u8,
    },
    IllegalEdgeCopy {
        from: BlockId,
        to: BlockId,
        copy: EdgeCopy,
    },
    KeptWritten {
        loc: PhysLoc,
    },
    MissingPhiIncoming {
        from: BlockId,
        to: BlockId,
        phi_dst: Val,
    },
    MissingValue {
        block: BlockId,
        site: Site,
        val: Val,
        sub: u8,
        loc: PhysLoc,
        actual: Vec<SlotVal>,
    },
    ScratchOverlapTailOutput {
        block: BlockId,
        vgpr: u8,
    },
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unallocated { val } => write!(f, "regcheck: unallocated {val:?}"),
            Self::OutOfRange { val, loc, width } => {
                write!(f, "regcheck: {val:?} at {loc:?} width {width} out of range")
            }
            Self::BankMismatch { val, bank, loc } => {
                write!(f, "regcheck: {val:?} ({bank:?}) allocated to {loc:?}")
            }
            Self::FixedLocMismatch {
                block,
                inst,
                val,
                expected,
                actual,
            } => write!(
                f,
                "regcheck: bb{} inst {inst}: {val:?} must be at {expected:?}, got {actual:?}",
                block.0
            ),
            Self::Misaligned {
                block,
                site,
                val,
                loc,
                align,
            } => write!(
                f,
                "regcheck: bb{} {site:?}: {val:?} at {loc:?} requires {align}-alignment",
                block.0
            ),
            Self::InvalidOperand { block, site, msg } => {
                write!(f, "regcheck: bb{} {site:?}: {msg}", block.0)
            }
            Self::ScratchOutOfRange { loc } => {
                write!(f, "regcheck: scratch {loc:?} out of range")
            }
            Self::RowsOutOfRange { base, count } => {
                write!(f, "regcheck: {count} rows at v{base} out of range")
            }
            Self::KeptWritten { loc } => {
                write!(f, "regcheck: a write to {loc:?}, which the program keeps")
            }
            Self::IllegalEdgeCopy { from, to, copy } => write!(
                f,
                "regcheck: illegal edge copy bb{}->bb{}: {copy:?}",
                from.0, to.0
            ),
            Self::MissingPhiIncoming { from, to, phi_dst } => write!(
                f,
                "regcheck: phi {phi_dst:?} in bb{} missing incoming from bb{}",
                to.0, from.0
            ),
            Self::MissingValue {
                block,
                site,
                val,
                sub,
                loc,
                actual,
            } => write!(
                f,
                "regcheck: bb{} {site:?}: expected ({val:?}, {sub}) in {loc:?}, found {actual:?}",
                block.0
            ),
            Self::ScratchOverlapTailOutput { block, vgpr } => write!(
                f,
                "regcheck: bb{}: tail output v{vgpr} overlaps scratch_vgpr",
                block.0
            ),
        }
    }
}

impl From<CheckError> for CompileError {
    fn from(e: CheckError) -> Self {
        Self::new(format!("{e}"))
    }
}

fn set_insert(set: &mut Vec<SlotVal>, sv: SlotVal) {
    if let Err(pos) = set.binary_search(&sv) {
        set.insert(pos, sv);
    }
}

fn set_intersect(a: &mut Vec<SlotVal>, b: &[SlotVal]) {
    a.retain(|sv| b.binary_search(sv).is_ok());
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct RegMap {
    regs: BTreeMap<u8, Vec<SlotVal>>,
}

impl RegMap {
    fn get(&self, r: u8) -> &[SlotVal] {
        self.regs.get(&r).map_or(&[], Vec::as_slice)
    }

    fn insert(&mut self, r: u8, sv: SlotVal) {
        set_insert(self.regs.entry(r).or_default(), sv);
    }

    fn put(&mut self, dst: u8, vals: Vec<SlotVal>) {
        if vals.is_empty() {
            self.regs.remove(&dst);
        } else {
            self.regs.insert(dst, vals);
        }
    }

    fn clear(&mut self, r: u8) {
        self.regs.remove(&r);
    }

    fn remove_val(&mut self, val: Val) {
        self.regs.retain(|_, vs| {
            vs.retain(|sv| sv.val != val);
            !vs.is_empty()
        });
    }

    fn meet_with(&mut self, other: &Self) {
        self.regs.retain(|r, vs| match other.regs.get(r) {
            Some(ov) => {
                set_intersect(vs, ov);
                !vs.is_empty()
            }
            None => false,
        });
    }

    fn parallel_rename(&mut self, pairs: &[(Val, Val)], func: &Function) {
        if pairs.is_empty() {
            return;
        }
        let mut deletions: BTreeSet<Val> = BTreeSet::new();
        let mut additions: BTreeMap<SlotVal, Vec<SlotVal>> = BTreeMap::new();
        for &(dst, src) in pairs {
            deletions.insert(dst);
            let w = func.info(dst).width;
            for sub in 0..w {
                additions
                    .entry(SlotVal { val: src, sub })
                    .or_default()
                    .push(SlotVal { val: dst, sub });
            }
        }
        self.regs.retain(|_, vs| {
            let mut added = Vec::new();
            for sv in vs.iter() {
                if let Some(dsts) = additions.get(sv) {
                    added.extend_from_slice(dsts);
                }
            }
            vs.retain(|sv| !deletions.contains(&sv.val));
            for sv in added {
                set_insert(vs, sv);
            }
            !vs.is_empty()
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ScalarKnown {
    sgpr: RegMap,
    scc: Vec<SlotVal>,
}

impl ScalarKnown {
    fn empty() -> Self {
        Self {
            sgpr: RegMap::default(),
            scc: Vec::new(),
        }
    }

    fn remove_val(&mut self, val: Val) {
        self.sgpr.remove_val(val);
        self.scc.retain(|sv| sv.val != val);
    }

    fn meet_with(&mut self, other: &Self) {
        self.sgpr.meet_with(&other.sgpr);
        set_intersect(&mut self.scc, &other.scc);
    }
}

trait Meet: Clone + PartialEq {
    fn meet_with(&mut self, other: &Self);
}

impl Meet for RegMap {
    fn meet_with(&mut self, other: &Self) {
        RegMap::meet_with(self, other);
    }
}

impl Meet for ScalarKnown {
    fn meet_with(&mut self, other: &Self) {
        ScalarKnown::meet_with(self, other);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Lattice<T> {
    Top,
    Known(T),
}

impl<T: Meet> Lattice<T> {
    fn meet_with(&mut self, other: &Self) -> bool {
        match (self, other) {
            (_, Self::Top) => false,
            (this @ Self::Top, Self::Known(ok)) => {
                *this = Self::Known(ok.clone());
                true
            }
            (Self::Known(me), Self::Known(ok)) => {
                let before = me.clone();
                me.meet_with(ok);
                *me != before
            }
        }
    }
}

type ScalarState = Lattice<ScalarKnown>;
type VectorState = Lattice<RegMap>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct BlockState {
    active: ScalarState,
    may_be_zero: bool,
    zero: ScalarState,
    lane: VectorState,
    parked: VectorState,
    gone: BTreeSet<BlockId>,
}

impl BlockState {
    fn top() -> Self {
        Self {
            active: ScalarState::Top,
            may_be_zero: false,
            zero: ScalarState::Top,
            lane: VectorState::Top,
            parked: VectorState::Top,
            gone: BTreeSet::new(),
        }
    }

    fn reachable(&self) -> bool {
        self.active != ScalarState::Top || self.zero != ScalarState::Top
    }
}

fn raise(flag: &mut bool, to: bool) -> bool {
    to && !core::mem::replace(flag, *flag || to)
}

struct CfgInfo {
    lin_succs: Vec<Vec<BlockId>>,
    scalar_phis: Vec<Vec<usize>>,
    vector_phis: Vec<Vec<usize>>,
    const_zero: Vec<bool>,
    undef: Vec<bool>,
}

struct Ctx<'a> {
    func: &'a Function,
    ra: &'a RegAlloc,
    cfg: CfgInfo,
}

/// Symbolically verify that `ra` preserves the dataflow of `func` across every
/// control-flow path, parallel phi edge, implicit clobber and hardware rule.
pub fn check(func: &Function, ra: &RegAlloc) -> Result<(), CheckError> {
    if func.blocks.is_empty() {
        return Ok(());
    }
    let (entry_s, entry_v) = validate_static(func, ra)?;
    let ctx = Ctx {
        func,
        ra,
        cfg: build_cfg(func),
    };
    let states = ctx.analyze(entry_s, entry_v);
    ctx.verify_blocks(&states)
}

fn overlaps_rows(func: &Function, ra: &RegAlloc, start: u8, width: u8) -> bool {
    if func.rows == 0 {
        return false;
    }
    let r0 = u32::from(ra.row_base);
    let r1 = r0 + u32::from(func.rows);
    let s0 = u32::from(start);
    let s1 = s0 + u32::from(width);
    s0 < r1 && s1 > r0
}

#[derive(Clone, Copy)]
struct At<'a> {
    ra: &'a RegAlloc,
    cur: &'a BTreeMap<Val, PhysLoc>,
}

fn check_loc_valid(
    func: &Function,
    ra: &RegAlloc,
    val: Val,
    loc: PhysLoc,
) -> Result<PhysLoc, CheckError> {
    let idx = val.0 as usize;
    if idx >= func.values.len() {
        return Err(CheckError::Unallocated { val });
    }
    let info = func.info(val);
    if info.width == 0 {
        return Err(CheckError::OutOfRange { val, loc, width: 0 });
    }
    match (info.bank, loc) {
        (Bank::Sgpr | Bank::Vcc, PhysLoc::Sgpr(r)) => {
            let end = u32::from(r) + u32::from(info.width);
            if end > u32::from(MAX_SGPRS) || end > ra.num_sgprs {
                return Err(CheckError::OutOfRange {
                    val,
                    loc,
                    width: info.width,
                });
            }
        }
        (Bank::Vgpr, PhysLoc::Vgpr(r)) => {
            let end = u32::from(r) + u32::from(info.width);
            if end > u32::from(MAX_VGPRS)
                || end > ra.num_vgprs
                || overlaps_rows(func, ra, r, info.width)
            {
                return Err(CheckError::OutOfRange {
                    val,
                    loc,
                    width: info.width,
                });
            }
        }
        (Bank::Scc, PhysLoc::Scc) => {
            if info.width != 1 {
                return Err(CheckError::OutOfRange {
                    val,
                    loc,
                    width: info.width,
                });
            }
        }
        _ => {
            return Err(CheckError::BankMismatch {
                val,
                bank: info.bank,
                loc,
            });
        }
    }
    Ok(loc)
}

fn check_val_loc(func: &Function, at: At<'_>, val: Val) -> Result<PhysLoc, CheckError> {
    let idx = val.0 as usize;
    let loc = at
        .cur
        .get(&val)
        .copied()
        .or_else(|| at.ra.loc.get(idx).and_then(|&x| x))
        .ok_or(CheckError::Unallocated { val })?;
    check_loc_valid(func, at.ra, val, loc)
}

fn check_kept(func: &Function, ra: &RegAlloc) -> Result<(), CheckError> {
    let kept = |r: u8| r < 32 && func.kept_sgprs >> r & 1 != 0;
    let written = |loc: PhysLoc, width: u8| match loc {
        PhysLoc::Sgpr(r) if (r..r.saturating_add(width)).any(kept) => {
            Err(CheckError::KeptWritten { loc })
        }
        _ => Ok(()),
    };
    written(PhysLoc::Sgpr(ra.scratch_sgpr), 1)?;
    let made = func.blocks.iter().flat_map(|b| {
        let insts = b.insts.iter().filter(|i| func.fixed_loc(&i.op).is_none());
        (b.phis.iter().map(|p| p.dst)).chain(insts.filter_map(|i| i.dst))
    });
    for v in made {
        if let Some(&Some(loc)) = ra.loc.get(v.0 as usize) {
            written(loc, func.info(v).width)?;
        }
    }
    let relocs = ra.inst_relocs.values().flat_map(|r| &r.copies);
    for c in ra.edge_copies.values().flatten().chain(relocs) {
        written(c.dst, c.width)?;
    }
    Ok(())
}

fn validate_static(func: &Function, ra: &RegAlloc) -> Result<(ScalarKnown, RegMap), CheckError> {
    check_kept(func, ra)?;
    if ra.scratch_sgpr >= MAX_SGPRS || ra.num_sgprs > u32::from(MAX_SGPRS) {
        return Err(CheckError::ScratchOutOfRange {
            loc: PhysLoc::Sgpr(ra.scratch_sgpr),
        });
    }
    let rows_end = u32::from(ra.row_base) + u32::from(func.rows);
    if func.rows > 0 && (rows_end > ra.num_vgprs || rows_end > u32::from(MAX_VGPRS)) {
        return Err(CheckError::RowsOutOfRange {
            base: ra.row_base,
            count: func.rows,
        });
    }
    if u16::from(ra.scratch_vgpr) >= MAX_VGPRS
        || ra.num_vgprs > u32::from(MAX_VGPRS)
        || overlaps_rows(func, ra, ra.scratch_vgpr, 1)
    {
        return Err(CheckError::ScratchOutOfRange {
            loc: PhysLoc::Vgpr(ra.scratch_vgpr),
        });
    }
    let empty = BTreeMap::new();
    for (&blk, entries) in &ra.entry_locs {
        if blk.0 >= func.blocks.len() {
            return Err(CheckError::InvalidOperand {
                block: blk,
                site: Site::Inst(0),
                msg: "entry_locs names a block that does not exist",
            });
        }
        for &(v, loc) in entries {
            check_loc_valid(func, ra, v, loc)?;
        }
    }
    for (&(blk, ii), reloc) in &ra.inst_relocs {
        if blk.0 >= func.blocks.len() || ii >= func.blocks[blk.0].insts.len() {
            return Err(CheckError::InvalidOperand {
                block: blk,
                site: Site::Inst(ii),
                msg: "inst_relocs names an instruction that does not exist",
            });
        }
        for &copy in &reloc.copies {
            let ok = copy.width >= 1
                && match (copy.dst, copy.src) {
                    (PhysLoc::Sgpr(d), PhysLoc::Sgpr(s)) => {
                        u32::from(d) + u32::from(copy.width) <= ra.num_sgprs
                            && u32::from(s) + u32::from(copy.width) <= ra.num_sgprs
                    }
                    (PhysLoc::Vgpr(d), PhysLoc::Vgpr(s)) => {
                        u32::from(d) + u32::from(copy.width) <= ra.num_vgprs
                            && u32::from(s) + u32::from(copy.width) <= ra.num_vgprs
                            && !overlaps_rows(func, ra, d, copy.width)
                            && !overlaps_rows(func, ra, s, copy.width)
                    }
                    _ => false,
                };
            if !ok {
                return Err(CheckError::IllegalEdgeCopy {
                    from: blk,
                    to: blk,
                    copy,
                });
            }
        }
        for &(v, loc) in &reloc.moves {
            check_loc_valid(func, ra, v, loc)?;
        }
    }
    let mut entry_s = ScalarKnown::empty();
    let mut entry_v = RegMap::default();
    for (bi, blk) in func.blocks.iter().enumerate() {
        let block = BlockId(bi);
        validate_phis_static(func, At { ra, cur: &empty }, block, &blk.phis)?;
        let mut cur = ra.block_entry(block);
        for (ii, inst) in blk.insts.iter().enumerate() {
            if let Some(reloc) = ra.inst_relocs.get(&(block, ii)) {
                for &(v, l) in &reloc.moves {
                    cur.insert(v, l);
                }
            }
            validate_inst_static(
                func,
                At { ra, cur: &cur },
                block,
                ii,
                inst,
                &mut entry_s,
                &mut entry_v,
            )?;
        }
        validate_term_static(func, At { ra, cur: &cur }, block, &blk.term)?;
    }
    validate_ways(func)?;
    validate_edge_copies_static(func, ra)?;
    Ok((entry_s, entry_v))
}

fn validate_ways(func: &Function) -> Result<(), CheckError> {
    let n = func.blocks.len();
    let mut wave = vec![BTreeSet::new(); n];
    let mut lanes = wave.clone();
    for blk in &func.blocks {
        for to in blk.term.succs() {
            wave[to.0].insert(blk.id);
        }
        for to in &blk.lanes {
            lanes[to.0].insert(blk.id);
        }
    }
    for blk in &func.blocks {
        for phi in &blk.phis {
            let vector = func.info(phi.dst).bank == Bank::Vgpr;
            let ways = if vector { &lanes } else { &wave };
            let mut named = BTreeMap::new();
            for &(from, iv) in &phi.incoming {
                if named.insert(from, iv).is_some_and(|other| other != iv) {
                    return Err(CheckError::InvalidOperand {
                        block: from,
                        site: Site::Edge(blk.id),
                        msg: "conflicting phi incoming values on one edge",
                    });
                }
            }
            if let Some(&from) = ways[blk.id.0].iter().find(|from| !named.contains_key(from)) {
                return Err(CheckError::MissingPhiIncoming {
                    from,
                    to: blk.id,
                    phi_dst: phi.dst,
                });
            }
            if let Some(&from) = named.keys().find(|from| !ways[blk.id.0].contains(from)) {
                return Err(CheckError::InvalidOperand {
                    block: from,
                    site: Site::Edge(blk.id),
                    msg: "a phi names a block that does not lead to its own",
                });
            }
        }
    }
    Ok(())
}

fn validate_phis_static(
    func: &Function,
    ra: At<'_>,
    block: BlockId,
    phis: &[Phi],
) -> Result<(), CheckError> {
    for phi in phis {
        let loc = check_val_loc(func, ra, phi.dst)?;
        if loc == PhysLoc::Scc {
            return Err(CheckError::InvalidOperand {
                block,
                site: Site::Inst(0),
                msg: "scc cannot be a phi destination",
            });
        }
        let w = func.info(phi.dst).width;
        for &(_, iv) in &phi.incoming {
            check_val_loc(func, ra, iv)?;
            if func.info(iv).width != w {
                return Err(CheckError::InvalidOperand {
                    block,
                    site: Site::Inst(0),
                    msg: "phi incoming width mismatch",
                });
            }
        }
    }
    Ok(())
}

fn validate_inst_static(
    func: &Function,
    ra: At<'_>,
    block: BlockId,
    ii: usize,
    inst: &Inst,
    entry_s: &mut ScalarKnown,
    entry_v: &mut RegMap,
) -> Result<(), CheckError> {
    let mut first_err = None;
    inst.op.visit_uses(|u| {
        if first_err.is_none()
            && let Err(e) = check_val_loc(func, ra, u)
        {
            first_err = Some(e);
        }
    });
    if let Some(e) = first_err {
        return Err(e);
    }
    if let Some(dst) = inst.dst {
        let loc = ra
            .ra
            .loc
            .get(dst.0 as usize)
            .copied()
            .flatten()
            .ok_or(CheckError::Unallocated { val: dst })?;
        check_loc_valid(func, ra.ra, dst, loc)?;
        if let Some(expected) = func.fixed_loc(&inst.op) {
            if loc != expected {
                return Err(CheckError::FixedLocMismatch {
                    block,
                    inst: ii,
                    val: dst,
                    expected,
                    actual: loc,
                });
            }
            let w = func.info(dst).width;
            if let Op::UserSgpr { width, .. } = inst.op
                && w != width
            {
                return Err(CheckError::InvalidOperand {
                    block,
                    site: Site::Inst(ii),
                    msg: "UserSgpr width mismatch",
                });
            }
            for sub in 0..w {
                let sv = SlotVal { val: dst, sub };
                match loc {
                    PhysLoc::Sgpr(r) => entry_s.sgpr.insert(r + sub, sv),
                    PhysLoc::Vgpr(r) => entry_v.insert(r + sub, sv),
                    PhysLoc::Scc => set_insert(&mut entry_s.scc, sv),
                }
            }
        }
    }
    check_inst_constraints(func, ra, block, ii, inst)
}

fn address(
    func: &Function,
    ra: At<'_>,
    block: BlockId,
    site: Site,
    at: Addr,
) -> Result<(), CheckError> {
    let word = |v: Option<Val>| match v {
        Some(v) => require_vgpr(func, ra, block, site, v).map(drop),
        None => Ok(()),
    };
    match at {
        Addr::Scalar { base, soffset } => {
            let align = if func.info(base).width == 4 { 4 } else { 2 };
            require_sgpr(func, ra, block, site, base, align)?;
            if let Some(s) = soffset {
                require_sgpr(func, ra, block, site, s, 1)?;
            }
            Ok(())
        }
        Addr::Buffer { rsrc, voff } => {
            require_sgpr(func, ra, block, site, rsrc, 4)?;
            word(voff)
        }
        Addr::Global { base, addr } => global_address(func, ra, block, site, base, addr),
        Addr::Scratch { voff } => word(voff),
        Addr::Shared { addr } => word(Some(addr)),
    }
}

fn global_address(
    func: &Function,
    ra: At<'_>,
    block: BlockId,
    site: Site,
    base: Option<Val>,
    addr: Val,
) -> Result<(), CheckError> {
    if let Some(base) = base {
        require_sgpr(func, ra, block, site, base, 2)?;
    }
    require_vgpr(func, ra, block, site, addr)?;
    if func.info(addr).width != if base.is_some() { 1 } else { 2 } {
        return Err(CheckError::InvalidOperand {
            block,
            site,
            msg: "a global address is a dword under a base and two without",
        });
    }
    Ok(())
}

fn require_sgpr(
    func: &Function,
    ra: At<'_>,
    block: BlockId,
    site: Site,
    val: Val,
    align: u8,
) -> Result<u8, CheckError> {
    let loc = check_val_loc(func, ra, val)?;
    match loc {
        PhysLoc::Sgpr(r) => {
            if align > 1 && r % align != 0 {
                return Err(CheckError::Misaligned {
                    block,
                    site,
                    val,
                    loc,
                    align,
                });
            }
            Ok(r)
        }
        PhysLoc::Vgpr(_) | PhysLoc::Scc => Err(CheckError::InvalidOperand {
            block,
            site,
            msg: "expected sgpr operand",
        }),
    }
}

fn require_vgpr(
    func: &Function,
    ra: At<'_>,
    block: BlockId,
    site: Site,
    val: Val,
) -> Result<u8, CheckError> {
    match check_val_loc(func, ra, val)? {
        PhysLoc::Vgpr(r) => Ok(r),
        PhysLoc::Sgpr(_) | PhysLoc::Scc => Err(CheckError::InvalidOperand {
            block,
            site,
            msg: "expected vgpr operand",
        }),
    }
}

fn require_scc(
    func: &Function,
    ra: At<'_>,
    block: BlockId,
    site: Site,
    val: Val,
) -> Result<(), CheckError> {
    match check_val_loc(func, ra, val)? {
        PhysLoc::Scc => Ok(()),
        PhysLoc::Sgpr(_) | PhysLoc::Vgpr(_) => Err(CheckError::InvalidOperand {
            block,
            site,
            msg: "expected scc operand",
        }),
    }
}

fn widths_agree(func: &Function, inst: &Inst) -> bool {
    let w = |v: Val| func.info(v).width;
    let dst = inst.dst.map_or(1, w);
    let lanes = func.wave.mask_dwords();
    if inst.dst.is_some_and(|d| func.info(d).bank == Bank::Vcc) && dst != lanes {
        return false;
    }
    match inst.op {
        Op::Un(UnOp::CvtF64I32 | UnOp::CvtF64U32 | UnOp::CvtF64F32, a) => (dst, w(a)) == (2, 1),
        Op::Un(UnOp::CvtI32F64 | UnOp::CvtU32F64 | UnOp::CvtF32F64, a) => (dst, w(a)) == (1, 2),
        Op::Un(UnOp::FrexpExp, _) => dst == 1,
        Op::Un(UnOp::Ctz | UnOp::Clz | UnOp::BitCount, a) => {
            dst == 1 && (w(a) == 1 || func.info(a).bank != Bank::Vgpr)
        }
        Op::Un(_, a) | Op::Copy(a) => w(a) == dst,
        Op::Bin(BinOp::Ldexp | BinOp::Shl | BinOp::Lshr, a, b) => w(a) == dst && w(b) == 1,
        Op::Bin(_, a, b) => w(a) == dst && w(b) == dst,
        Op::Select {
            if_true, if_false, ..
        } => w(if_true) == dst && w(if_false) == dst,
        Op::ExecSaveAnd(m) => [w(m), dst] == [lanes; 2],
        Op::ExecSet(m) | Op::ExecOr(m) | Op::ExecMaskOff(m) => w(m) == lanes,
        Op::ExecRead => dst == lanes,
        Op::AddU64(a, b) => dst == 2 && a.iter().chain(&b).all(|&v| w(v) == 1),
        Op::VFma(a, b, c) => [a, b, c].iter().all(|&v| w(v) == dst),
        Op::VFmaMix { src, .. } => src.iter().all(|&v| w(v) == 1) && dst == 1,
        Op::Dot4 { a, b, acc, .. } => [a, b, acc].iter().all(|&v| w(v) == 1) && dst == 1,
        Op::Wmma { a, b, acc, of } => {
            let (n, whole) = (of.dwords(func.wave), func.wave.matrix_elems() as u8);
            [w(a), w(b), w(acc), dst] == [n, n, whole, whole]
        }
        Op::Cmp(_, a, b) => w(a) == w(b),
        _ => true,
    }
}

fn check_inst_constraints(
    func: &Function,
    ra: At<'_>,
    block: BlockId,
    ii: usize,
    inst: &Inst,
) -> Result<(), CheckError> {
    let site = Site::Inst(ii);
    let dst_bank = inst.dst.map(|d| func.info(d).bank);
    let is_scalar_dst = matches!(dst_bank, Some(Bank::Sgpr | Bank::Vcc));
    if !widths_agree(func, inst) {
        return Err(CheckError::InvalidOperand {
            block,
            site,
            msg: "an operand is not as wide as its operation reads it",
        });
    }
    match &inst.op {
        Op::Copy(s) => {
            if is_scalar_dst {
                require_sgpr(func, ra, block, site, *s, 1)?;
            }
        }
        Op::ReadFirstLane(s) => {
            require_vgpr(func, ra, block, site, *s)?;
            if let Some(d) = inst.dst {
                require_sgpr(func, ra, block, site, d, 1)?;
            }
        }
        Op::ReadLane { src, lane } => {
            require_vgpr(func, ra, block, site, *src)?;
            require_sgpr(func, ra, block, site, *lane, 1)?;
            if let Some(d) = inst.dst {
                require_sgpr(func, ra, block, site, d, 1)?;
            }
        }
        Op::RowLoad { row, lane } | Op::RowStore { row, lane, .. } => {
            if *row >= func.rows {
                return Err(CheckError::InvalidOperand {
                    block,
                    site,
                    msg: "a row the program does not hold",
                });
            }
            match *lane {
                Lane::Imm(l) => {
                    if u32::from(l) >= func.wave.lanes() {
                        return Err(CheckError::InvalidOperand {
                            block,
                            site,
                            msg: "row lane out of wave",
                        });
                    }
                }
                Lane::Val(v) => {
                    require_sgpr(func, ra, block, site, v, 1)?;
                }
            }
            let other = match inst.op {
                Op::RowStore { data, .. } => Some(data),
                _ => inst.dst,
            };
            if let Some(v) = other {
                require_sgpr(func, ra, block, site, v, 1)?;
            }
        }
        Op::Combine(elems) => {
            if let Some(d) = inst.dst
                && usize::from(func.info(d).width) != elems.len()
            {
                return Err(CheckError::InvalidOperand {
                    block,
                    site,
                    msg: "Combine width mismatch",
                });
            }
            if is_scalar_dst {
                for &e in elems {
                    require_sgpr(func, ra, block, site, e, 1)?;
                }
            }
        }
        Op::Extract(tup, idx) => {
            if *idx >= func.info(*tup).width {
                return Err(CheckError::InvalidOperand {
                    block,
                    site,
                    msg: "Extract index out of bounds",
                });
            }
            if is_scalar_dst {
                require_sgpr(func, ra, block, site, *tup, 1)?;
            }
        }
        Op::Un(_, a) | Op::BfeU32 { src: a, .. } | Op::BfeI32 { src: a, .. } => {
            if is_scalar_dst {
                require_sgpr(func, ra, block, site, *a, 1)?;
            }
        }
        Op::Bin(_, a, b) => {
            if is_scalar_dst {
                require_sgpr(func, ra, block, site, *a, 1)?;
                require_sgpr(func, ra, block, site, *b, 1)?;
            }
        }
        Op::AddU64(a, b) => {
            if is_scalar_dst {
                for &v in a.iter().chain(b) {
                    require_sgpr(func, ra, block, site, v, 1)?;
                }
            }
        }
        Op::Cmp(_, a, b) => {
            if dst_bank == Some(Bank::Scc) {
                require_sgpr(func, ra, block, site, *a, 1)?;
                require_sgpr(func, ra, block, site, *b, 1)?;
            }
        }
        Op::Select {
            cond,
            if_true,
            if_false,
        } => {
            if is_scalar_dst {
                require_scc(func, ra, block, site, *cond)?;
                require_sgpr(func, ra, block, site, *if_true, 1)?;
                require_sgpr(func, ra, block, site, *if_false, 1)?;
            } else {
                require_sgpr(func, ra, block, site, *cond, 1)?;
            }
        }
        Op::Load(from) => {
            address(func, ra, block, site, from.at)?;
            if let (Addr::Scalar { .. }, Some(d)) = (from.at, inst.dst) {
                let dst_align = match from.width {
                    0 | 1 => 1,
                    2 => 2,
                    _ => 4,
                };
                require_sgpr(func, ra, block, site, d, dst_align)?;
            }
        }
        Op::Store(to, data) => {
            address(func, ra, block, site, to.at)?;
            require_vgpr(func, ra, block, site, *data)?;
        }
        Op::BufferAtomic {
            op,
            rsrc,
            voff,
            data,
            ..
        } => {
            require_sgpr(func, ra, block, site, *rsrc, 4)?;
            if let Some(v) = voff {
                require_vgpr(func, ra, block, site, *v)?;
            }
            require_vgpr(func, ra, block, site, *data)?;
            let w = op.dwords();
            let ret = inst.dst.is_none_or(|d| func.info(d).width == w);
            if func.info(*data).width != w || !ret {
                return Err(CheckError::InvalidOperand {
                    block,
                    site,
                    msg: "BufferAtomic width differs from its operation's",
                });
            }
        }
        Op::BufferLoadFormat { rsrc, vindex, .. } => {
            require_sgpr(func, ra, block, site, *rsrc, 4)?;
            require_vgpr(func, ra, block, site, *vindex)?;
        }
        Op::BufferStoreFormat {
            rsrc,
            vindex,
            soffset,
            data,
            ..
        } => {
            require_sgpr(func, ra, block, site, *rsrc, 4)?;
            require_sgpr(func, ra, block, site, *soffset, 1)?;
            require_vgpr(func, ra, block, site, *vindex)?;
            require_vgpr(func, ra, block, site, *data)?;
        }
        Op::ImageLoad { rsrc, coords, .. } => {
            require_sgpr(func, ra, block, site, *rsrc, 4)?;
            for &c in coords {
                require_vgpr(func, ra, block, site, c)?;
            }
        }
        Op::ImageStore {
            rsrc, coords, data, ..
        } => {
            require_sgpr(func, ra, block, site, *rsrc, 4)?;
            for &c in coords {
                require_vgpr(func, ra, block, site, c)?;
            }
            require_vgpr(func, ra, block, site, *data)?;
        }
        Op::ImageAtomic {
            op,
            rsrc,
            coords,
            data,
            ..
        } => {
            require_sgpr(func, ra, block, site, *rsrc, 4)?;
            require_vgpr(func, ra, block, site, *data)?;
            let w = op.dwords();
            let mut held = [Some(*data), inst.dst].into_iter().flatten();
            if held.any(|v| func.info(v).width != w) {
                return Err(CheckError::InvalidOperand {
                    block,
                    site,
                    msg: "ImageAtomic width differs from its operation's",
                });
            }
            let lands = inst.dst.map(|v| require_vgpr(func, ra, block, site, v));
            let lands = lands.transpose()?;
            for &c in coords {
                let c = require_vgpr(func, ra, block, site, c)?;
                if lands.is_some_and(|d| (d..d + w).contains(&c)) {
                    return Err(CheckError::InvalidOperand {
                        block,
                        site,
                        msg: "an image atomic's result lands on a coordinate it reads",
                    });
                }
            }
        }
        Op::ImageSample {
            rsrc, samp, coords, ..
        } => {
            require_sgpr(func, ra, block, site, *rsrc, 4)?;
            require_sgpr(func, ra, block, site, *samp, 4)?;
            for &c in coords {
                require_vgpr(func, ra, block, site, c)?;
            }
        }
        Op::Derivative { src, .. } => {
            require_vgpr(func, ra, block, site, *src)?;
        }
        Op::Bpermute { addr, data } => {
            require_vgpr(func, ra, block, site, *addr)?;
            require_vgpr(func, ra, block, site, *data)?;
        }
        Op::DsAtomic {
            op, vaddr, data, ..
        } => {
            require_vgpr(func, ra, block, site, *vaddr)?;
            require_vgpr(func, ra, block, site, *data)?;
            let ret = inst.dst.is_some_and(|d| func.info(d).width == 1);
            if func.info(*data).width != op.dwords() || !ret {
                return Err(CheckError::InvalidOperand {
                    block,
                    site,
                    msg: "DsAtomic width differs from its operation's",
                });
            }
        }
        Op::GlobalAtomic {
            op,
            base,
            addr,
            data,
            ..
        } => {
            global_address(func, ra, block, site, *base, *addr)?;
            require_vgpr(func, ra, block, site, *data)?;
            let ret = inst.dst.is_none_or(|d| func.info(d).width == op.returned());
            if func.info(*data).width != op.dwords() || !ret {
                return Err(CheckError::InvalidOperand {
                    block,
                    site,
                    msg: "GlobalAtomic width differs from its operation's",
                });
            }
        }
        Op::Wmma { a, b, acc, of } => {
            let at = |v: Val| require_vgpr(func, ra, block, site, v).map(u16::from);
            let a = at(*a)?;
            let b = at(*b)?;
            let acc = at(*acc)?;
            let d = inst.dst.map_or(Ok(acc), at)?;
            let whole = func.wave.matrix_elems() as u16;
            let apart = |r: u16, n: u16| r + n <= d || d + whole <= r;
            let n = u16::from(of.dwords(func.wave));
            if !(apart(a, n) && apart(b, n) && (acc == d || apart(acc, whole))) {
                return Err(CheckError::InvalidOperand {
                    block,
                    site,
                    msg: "v_wmma writes over a matrix it reads",
                });
            }
        }
        Op::VInterpP10 { p, i } => {
            require_vgpr(func, ra, block, site, *p)?;
            require_vgpr(func, ra, block, site, *i)?;
        }
        Op::VInterpP2 { p, j, acc } => {
            require_vgpr(func, ra, block, site, *p)?;
            require_vgpr(func, ra, block, site, *j)?;
            require_vgpr(func, ra, block, site, *acc)?;
        }
        Op::Exp { srcs, .. } => {
            for v in srcs.iter().flatten() {
                require_vgpr(func, ra, block, site, *v)?;
            }
        }
        Op::SetM0(s) | Op::ExecSaveAnd(s) | Op::ExecSet(s) | Op::ExecOr(s) | Op::ExecMaskOff(s) => {
            require_sgpr(func, ra, block, site, *s, 1)?;
        }
        Op::Const(_)
        | Op::Undef
        | Op::UserSgpr { .. }
        | Op::SysSgpr(_)
        | Op::SysVgpr(_)
        | Op::WorkgroupId(_)
        | Op::LocalIdPacked
        | Op::LaneId
        | Op::DataAddr
        | Op::VLshlAddU32 { .. }
        | Op::VTern(_, _, _, _)
        | Op::VFma(_, _, _)
        | Op::VFmaMix { .. }
        | Op::Dot4 { .. }
        | Op::LdsParamLoad { .. }
        | Op::LdsParamRaw { .. }
        | Op::Barrier { .. }
        | Op::ExecRead
        | Op::ExecWqm => {}
    }
    Ok(())
}

fn validate_term_static(
    func: &Function,
    ra: At<'_>,
    block: BlockId,
    term: &Term,
) -> Result<(), CheckError> {
    let site = Site::Term;
    match term {
        Term::CondBranchScc { cond, .. } => require_scc(func, ra, block, site, *cond),
        Term::TailJump { pc, outputs } => {
            require_sgpr(func, ra, block, site, *pc, 2)?;
            for &(dst_v, val) in outputs {
                if u32::from(dst_v) >= ra.ra.num_vgprs || overlaps_rows(func, ra.ra, dst_v, 1) {
                    return Err(CheckError::OutOfRange {
                        val,
                        loc: PhysLoc::Vgpr(dst_v),
                        width: 1,
                    });
                }
                if dst_v == ra.ra.scratch_vgpr {
                    return Err(CheckError::ScratchOverlapTailOutput { block, vgpr: dst_v });
                }
                if check_val_loc(func, ra, val)? == PhysLoc::Scc {
                    return Err(CheckError::InvalidOperand {
                        block,
                        site,
                        msg: "tail output cannot read scc",
                    });
                }
            }
            Ok(())
        }
        Term::Branch(_) | Term::CondBranchExecZ { .. } | Term::EndPgm => Ok(()),
    }
}

fn validate_edge_copies_static(func: &Function, ra: &RegAlloc) -> Result<(), CheckError> {
    let nblks = func.blocks.len();
    for (&(from, to), copies) in &ra.edge_copies {
        if from.0 >= nblks || to.0 >= nblks {
            if let Some(&copy) = copies.first() {
                return Err(CheckError::IllegalEdgeCopy { from, to, copy });
            }
            continue;
        }
        let is_linear = func.blocks[from.0].term.succs().contains(&to);
        for &copy in copies {
            let ok = copy.width >= 1
                && match (copy.dst, copy.src) {
                    (PhysLoc::Sgpr(d), PhysLoc::Sgpr(s)) => {
                        is_linear
                            && u32::from(d) + u32::from(copy.width) <= ra.num_sgprs
                            && u32::from(s) + u32::from(copy.width) <= ra.num_sgprs
                    }
                    (PhysLoc::Vgpr(d), PhysLoc::Vgpr(s)) => {
                        u32::from(d) + u32::from(copy.width) <= ra.num_vgprs
                            && u32::from(s) + u32::from(copy.width) <= ra.num_vgprs
                            && !overlaps_rows(func, ra, d, copy.width)
                            && !overlaps_rows(func, ra, s, copy.width)
                    }
                    (PhysLoc::Vgpr(d), PhysLoc::Sgpr(s)) => {
                        u32::from(d) + u32::from(copy.width) <= ra.num_vgprs
                            && u32::from(s) + u32::from(copy.width) <= ra.num_sgprs
                            && !overlaps_rows(func, ra, d, copy.width)
                    }
                    _ => false,
                };
            if !ok {
                return Err(CheckError::IllegalEdgeCopy { from, to, copy });
            }
        }
    }
    Ok(())
}

fn build_cfg(func: &Function) -> CfgInfo {
    let n = func.blocks.len();
    let lin_succs: Vec<Vec<BlockId>> = func.blocks.iter().map(|b| b.term.succs()).collect();
    let mut scalar_phis = vec![Vec::new(); n];
    let mut vector_phis = vec![Vec::new(); n];
    let mut const_zero = vec![false; func.values.len()];
    let mut undef = vec![false; func.values.len()];

    for (bi, blk) in func.blocks.iter().enumerate() {
        for (pi, phi) in blk.phis.iter().enumerate() {
            if func.info(phi.dst).bank == Bank::Vgpr {
                vector_phis[bi].push(pi);
            } else {
                scalar_phis[bi].push(pi);
            }
        }
        for inst in &blk.insts {
            if let (Some(d), Op::Const(0)) = (inst.dst, &inst.op) {
                const_zero[d.0 as usize] = true;
            }
            if let (Some(d), Op::Undef) = (inst.dst, &inst.op) {
                undef[d.0 as usize] = true;
            }
        }
    }
    CfgInfo {
        lin_succs,
        scalar_phis,
        vector_phis,
        const_zero,
        undef,
    }
}

fn read_slot_vals(
    scalar: &ScalarState,
    vector: &VectorState,
    loc: PhysLoc,
    sub: u8,
) -> Vec<SlotVal> {
    match loc {
        PhysLoc::Sgpr(r) => match scalar {
            ScalarState::Known(sk) => sk.sgpr.get(r + sub).to_vec(),
            ScalarState::Top => Vec::new(),
        },
        PhysLoc::Vgpr(r) => match vector {
            VectorState::Known(vk) => vk.get(r + sub).to_vec(),
            VectorState::Top => Vec::new(),
        },
        PhysLoc::Scc => match scalar {
            ScalarState::Known(sk) => sk.scc.clone(),
            ScalarState::Top => Vec::new(),
        },
    }
}

fn apply_scalar_copies(sk: &mut ScalarKnown, copies: &[EdgeCopy]) {
    for &c in copies {
        if let (PhysLoc::Sgpr(d), PhysLoc::Sgpr(s)) = (c.dst, c.src) {
            for k in 0..c.width {
                let vals = sk.sgpr.get(s + k).to_vec();
                sk.sgpr.put(d + k, vals);
            }
        }
    }
}

fn copied_lane(lane: &VectorState, scalar: &ScalarState, copies: &[EdgeCopy]) -> VectorState {
    let VectorState::Known(vk) = lane else {
        return VectorState::Top;
    };
    let mut vk = vk.clone();
    let sk = match scalar {
        ScalarState::Known(sk) => Some(sk),
        ScalarState::Top => None,
    };
    apply_vector_copies(&mut vk, sk, copies);
    VectorState::Known(vk)
}

fn apply_vector_copies(vk: &mut RegMap, sk: Option<&ScalarKnown>, copies: &[EdgeCopy]) {
    for &c in copies {
        match (c.dst, c.src) {
            (PhysLoc::Vgpr(d), PhysLoc::Vgpr(s)) => {
                for k in 0..c.width {
                    let vals = vk.get(s + k).to_vec();
                    vk.put(d + k, vals);
                }
            }
            (PhysLoc::Vgpr(d), PhysLoc::Sgpr(s)) => {
                for k in 0..c.width {
                    let vals = sk.map_or(&[][..], |x| x.sgpr.get(s + k));
                    vk.put(d + k, vals.to_vec());
                }
            }
            _ => {}
        }
    }
}

fn check_slot_present(
    scalar: &ScalarState,
    vector: &VectorState,
    block: BlockId,
    site: Site,
    want: SlotVal,
    loc: PhysLoc,
) -> Result<(), CheckError> {
    let actual = read_slot_vals(scalar, vector, loc, want.sub);
    if actual.binary_search(&want).is_err() {
        let reg_loc = match loc {
            PhysLoc::Sgpr(r) => PhysLoc::Sgpr(r + want.sub),
            PhysLoc::Vgpr(r) => PhysLoc::Vgpr(r + want.sub),
            PhysLoc::Scc => PhysLoc::Scc,
        };
        return Err(CheckError::MissingValue {
            block,
            site,
            val: want.val,
            sub: want.sub,
            loc: reg_loc,
            actual,
        });
    }
    Ok(())
}

fn phi_pairs_for_edge(phis: &[Phi], indices: &[usize], from: BlockId) -> Vec<(Val, Val)> {
    let mut pairs = Vec::with_capacity(indices.len());
    for &pi in indices {
        let phi = &phis[pi];
        if let Some(&(_, iv)) = phi.incoming.iter().find(|&&(p, _)| p == from) {
            pairs.push((phi.dst, iv));
        }
    }
    pairs
}

/// Physical state an IR operation overwrites on GFX12 besides its explicit destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Clobbers {
    scc: bool,
    scratch_sgpr: bool,
    scratch_vgpr: bool,
}

/// Implicit register writes of each IR op under GFX12 lowering.
fn op_clobbers(op: &Op, dst_bank: Option<Bank>) -> Clobbers {
    let is_vgpr = dst_bank == Some(Bank::Vgpr);
    let scratch_sgpr = matches!(*op, Op::Combine(_) | Op::AddU64(_, _)) && !is_vgpr;
    let scratch_vgpr = match *op {
        Op::Un(UnOp::Abs, _) => is_vgpr,
        Op::Bin(_, _, _)
        | Op::AddU64(_, _)
        | Op::BfeU32 { .. }
        | Op::BfeI32 { .. }
        | Op::Select { .. }
        | Op::Combine(_) => is_vgpr,
        Op::Cmp(_, _, _) => dst_bank != Some(Bank::Scc),
        Op::VFma(_, _, _)
        | Op::VFmaMix { .. }
        | Op::Dot4 { .. }
        | Op::VLshlAddU32 { .. }
        | Op::VTern(_, _, _, _)
        | Op::BufferAtomic { .. } => true,
        Op::Un(_, _)
        | Op::Const(_)
        | Op::Undef
        | Op::UserSgpr { .. }
        | Op::SysSgpr(_)
        | Op::SysVgpr(_)
        | Op::WorkgroupId(_)
        | Op::LocalIdPacked
        | Op::LaneId
        | Op::DataAddr
        | Op::Copy(_)
        | Op::ReadFirstLane(_)
        | Op::Extract(_, _)
        | Op::Wmma { .. }
        | Op::Load(_)
        | Op::Store(..)
        | Op::BufferLoadFormat { .. }
        | Op::BufferStoreFormat { .. }
        | Op::ImageLoad { .. }
        | Op::ImageStore { .. }
        | Op::ImageAtomic { .. }
        | Op::ImageSample { .. }
        | Op::Derivative { .. }
        | Op::GlobalAtomic { .. }
        | Op::DsAtomic { .. }
        | Op::Bpermute { .. }
        | Op::ReadLane { .. }
        | Op::RowLoad { .. }
        | Op::RowStore { .. }
        | Op::SetM0(_)
        | Op::LdsParamLoad { .. }
        | Op::LdsParamRaw { .. }
        | Op::VInterpP10 { .. }
        | Op::VInterpP2 { .. }
        | Op::Exp { .. }
        | Op::Barrier { .. }
        | Op::ExecSaveAnd(_)
        | Op::ExecSet(_)
        | Op::ExecOr(_)
        | Op::ExecMaskOff(_)
        | Op::ExecRead
        | Op::ExecWqm => false,
    };
    Clobbers {
        scc: writes_scc(op, dst_bank),
        scratch_sgpr,
        scratch_vgpr,
    }
}

/// Whether the code emit writes for `op` overwrites scc, a `Bank::Scc`
/// destination aside. Each scalar alu instruction it picks does, but
/// `s_mov_b32`, the multiplies, `s_cselect_b32`, the bit scans and
/// `s_brev_b32`; a workgroup id's y and z are an `s_bfe_u32`, its x an
/// `s_mov_b32`.
// Kept apart from gfx12::clobbers_scc: lowering keeps a condition in scc by
// that table, and this one checks it.
fn writes_scc(op: &Op, dst_bank: Option<Bank>) -> bool {
    let salu = dst_bank != Some(Bank::Vgpr);
    match *op {
        Op::WorkgroupId(axis) => axis != 0,
        Op::Un(un, _) => salu && matches!(un, UnOp::Not | UnOp::Neg | UnOp::BitCount),
        Op::Bin(bin, _, _) => salu && !matches!(bin, BinOp::Mul | BinOp::MulHiU | BinOp::MulHiI),
        Op::AddU64(_, _) | Op::BfeU32 { .. } | Op::BfeI32 { .. } => salu,
        Op::ExecSaveAnd(_) | Op::ExecOr(_) | Op::ExecMaskOff(_) | Op::ExecWqm | Op::DataAddr => {
            true
        }
        Op::Const(_)
        | Op::Undef
        | Op::UserSgpr { .. }
        | Op::SysSgpr(_)
        | Op::SysVgpr(_)
        | Op::LocalIdPacked
        | Op::LaneId
        | Op::Copy(_)
        | Op::ReadFirstLane(_)
        | Op::Combine(_)
        | Op::Extract(_, _)
        | Op::Cmp(_, _, _)
        | Op::Select { .. }
        | Op::VLshlAddU32 { .. }
        | Op::VTern(_, _, _, _)
        | Op::VFma(_, _, _)
        | Op::VFmaMix { .. }
        | Op::Dot4 { .. }
        | Op::Wmma { .. }
        | Op::Load(_)
        | Op::Store(..)
        | Op::BufferAtomic { .. }
        | Op::BufferLoadFormat { .. }
        | Op::BufferStoreFormat { .. }
        | Op::ImageLoad { .. }
        | Op::ImageStore { .. }
        | Op::ImageAtomic { .. }
        | Op::ImageSample { .. }
        | Op::Derivative { .. }
        | Op::GlobalAtomic { .. }
        | Op::DsAtomic { .. }
        | Op::Bpermute { .. }
        | Op::ReadLane { .. }
        | Op::RowLoad { .. }
        | Op::RowStore { .. }
        | Op::SetM0(_)
        | Op::LdsParamLoad { .. }
        | Op::LdsParamRaw { .. }
        | Op::VInterpP10 { .. }
        | Op::VInterpP2 { .. }
        | Op::Exp { .. }
        | Op::Barrier { .. }
        | Op::ExecSet(_)
        | Op::ExecRead => false,
    }
}

impl Ctx<'_> {
    fn loc_in(&self, cur: &BTreeMap<Val, PhysLoc>, val: Val) -> Option<PhysLoc> {
        cur.get(&val)
            .copied()
            .or_else(|| self.ra.loc[val.0 as usize])
    }

    fn apply_inst_reloc(
        &self,
        state: &mut BlockState,
        cur: &mut BTreeMap<Val, PhysLoc>,
        block: BlockId,
        ii: usize,
    ) {
        let Some(reloc) = self.ra.inst_relocs.get(&(block, ii)) else {
            return;
        };
        state.lane = copied_lane(&state.lane, &state.active, &reloc.copies);
        for scalar in [&mut state.active, &mut state.zero] {
            if let ScalarState::Known(sk) = scalar {
                apply_scalar_copies(sk, &reloc.copies);
            }
        }
        cur.extend(reloc.moves.iter().copied());
    }

    fn step_inst(&self, state: &mut BlockState, inst: &Inst, cur: &BTreeMap<Val, PhysLoc>) {
        if self.func.fixed_loc(&inst.op).is_some() {
            return;
        }
        let dst_bank = inst.dst.map(|d| self.func.info(d).bank);
        if let Some(dst) = inst.dst
            && let Some(at) = self.ra.loc[dst.0 as usize]
        {
            self.apply_def(&mut state.active, &mut state.lane, inst, dst, cur);
            if !matches!(at, PhysLoc::Vgpr(_)) {
                self.apply_def(&mut state.zero, &mut VectorState::Top, inst, dst, cur);
            }
        }
        let clob = op_clobbers(&inst.op, dst_bank);
        for scalar in [&mut state.active, &mut state.zero] {
            if let ScalarState::Known(sk) = scalar {
                if clob.scc {
                    sk.scc.clear();
                }
                if clob.scratch_sgpr {
                    sk.sgpr.clear(self.ra.scratch_sgpr);
                }
            }
        }
        if clob.scratch_vgpr
            && let VectorState::Known(vk) = &mut state.lane
        {
            vk.clear(self.ra.scratch_vgpr);
        }
    }

    fn lessens(&self, block: BlockId, mask: Val) -> bool {
        let insts = &self.func.blocks[block.0].insts;
        let made = insts.iter().find(|i| i.dst == Some(mask));
        made.is_some_and(|i| match i.op {
            Op::Cmp(..) | Op::Bin(BinOp::AndN2, ..) => true,
            Op::Const(lanes) => lanes == 0,
            Op::Copy(of) => self.lessens(block, of),
            Op::Bin(BinOp::Or, a, b) => self.lessens(block, a) && self.lessens(block, b),
            _ => false,
        })
    }

    fn step_exec(&self, state: &mut BlockState, block: BlockId, op: &Op) {
        let reachable = state.active != ScalarState::Top;
        let parks = match *op {
            Op::ExecSet(mask) => self.lessens(block, mask),
            Op::ExecSaveAnd(_) | Op::ExecMaskOff(_) => true,
            _ => false,
        };
        if parks {
            state.parked.meet_with(&state.lane);
        }
        match *op {
            Op::ExecSet(mask) if self.cfg.const_zero[mask.0 as usize] => {
                state.zero.meet_with(&state.active);
                state.active = ScalarState::Top;
                state.may_be_zero = false;
                state.gone.clear();
            }
            Op::ExecSet(_) => {
                state.active.meet_with(&state.zero);
                state.may_be_zero |= state.active != ScalarState::Top;
                state.zero = ScalarState::Top;
                state.gone.clear();
            }
            Op::ExecOr(_) => {
                state.active.meet_with(&state.zero);
                state.may_be_zero |= state.active != ScalarState::Top;
                state.zero = ScalarState::Top;
            }
            Op::ExecSaveAnd(_) | Op::ExecMaskOff(_) if reachable => state.may_be_zero = true,
            _ => {}
        }
    }

    fn apply_def(
        &self,
        scalar: &mut ScalarState,
        lane: &mut VectorState,
        inst: &Inst,
        dst: Val,
        cur: &BTreeMap<Val, PhysLoc>,
    ) {
        let Some(at) = self.ra.loc[dst.0 as usize] else {
            return;
        };
        let w = self.func.info(dst).width;
        let loc = |v: Val| self.loc_in(cur, v);
        let from: Option<Vec<(PhysLoc, u8)>> = match inst.op {
            Op::Copy(s) => loc(s).map(|l| (0..w).map(|sub| (l, sub)).collect()),
            Op::Extract(tup, idx) => loc(tup).map(|l| (0..w).map(|sub| (l, idx + sub)).collect()),
            Op::Combine(ref parts) => parts.iter().map(|&p| Some((loc(p)?, 0))).collect(),
            _ => None,
        };
        let mut held: Vec<Vec<SlotVal>> = (from.into_iter().flatten())
            .map(|(at, sub)| read_slot_vals(scalar, lane, at, sub))
            .collect();
        held.resize(w.into(), Vec::new());
        if let ScalarState::Known(sk) = scalar {
            sk.remove_val(dst);
        }
        if let VectorState::Known(vk) = lane {
            vk.remove_val(dst);
        }
        for (sub, mut vals) in (0..w).zip(held) {
            vals.retain(|sv| sv.val != dst);
            set_insert(&mut vals, SlotVal { val: dst, sub });
            match (at, &mut *scalar, &mut *lane) {
                (PhysLoc::Sgpr(r), ScalarState::Known(sk), _) => sk.sgpr.put(r + sub, vals),
                (PhysLoc::Scc, ScalarState::Known(sk), _) => sk.scc = vals,
                (PhysLoc::Vgpr(r), _, VectorState::Known(vk)) => vk.put(r + sub, vals),
                _ => {}
            }
        }
    }

    fn analyze(&self, entry_s: ScalarKnown, entry_v: RegMap) -> Vec<BlockState> {
        let n = self.func.blocks.len();
        let mut states = vec![BlockState::top(); n];
        states[0] = BlockState {
            active: ScalarState::Known(entry_s),
            may_be_zero: true,
            lane: VectorState::Known(entry_v),
            ..BlockState::top()
        };

        let mut queue = vec![BlockId(0)];
        let mut in_queue = vec![false; n];
        in_queue[0] = true;

        while let Some(bi) = queue.pop() {
            in_queue[bi.0] = false;
            let mut st = states[bi.0].clone();
            let mut cur = self.ra.block_entry(bi);
            for (ii, inst) in self.func.blocks[bi.0].insts.iter().enumerate() {
                self.apply_inst_reloc(&mut st, &mut cur, bi, ii);
                self.step_inst(&mut st, inst, &cur);
                self.step_exec(&mut st, bi, &inst.op);
            }
            for to in self.propagate(bi, &st, &mut states) {
                if !core::mem::replace(&mut in_queue[to.0], true) {
                    queue.push(to);
                }
            }
        }
        states
    }

    fn copies(&self, from: BlockId, to: BlockId) -> &[EdgeCopy] {
        let copies = self.ra.edge_copies.get(&(from, to));
        copies.map_or(&[][..], Vec::as_slice)
    }

    fn scalar_edge(&self, s: &ScalarState, from: BlockId, to: BlockId) -> ScalarState {
        let ScalarState::Known(sk) = s else {
            return ScalarState::Top;
        };
        let mut sk = sk.clone();
        apply_scalar_copies(&mut sk, self.copies(from, to));
        let phis = &self.cfg.scalar_phis[to.0];
        let pairs = phi_pairs_for_edge(&self.func.blocks[to.0].phis, phis, from);
        self.rename(&mut sk.sgpr, &pairs);
        ScalarState::Known(sk)
    }

    fn held(&self, st: &BlockState, from: BlockId) -> impl Iterator<Item = &BlockId> {
        let near = &self.cfg.lin_succs[from.0];
        let whole = st.parked == VectorState::Top;
        let phis = &self.cfg.vector_phis;
        let lanes = self.func.blocks[from.0].lanes.iter();
        lanes.filter(move |t| !near.contains(t) && (whole || !phis[t.0].is_empty()))
    }

    fn lane_edge(&self, st: &BlockState, from: BlockId, to: BlockId) -> VectorState {
        let near = self.cfg.lin_succs[from.0].contains(&to);
        let waits = near && self.held(st, from).next().is_some() && st.parked != VectorState::Top;
        let mut lane = if waits { &st.parked } else { &st.lane }.clone();
        for &t in self
            .held(st, from)
            .filter(|_| !waits)
            .chain(near.then_some(&to))
        {
            lane = copied_lane(&lane, &st.active, self.copies(from, t));
        }
        if let VectorState::Known(vk) = &mut lane {
            let phis = &self.cfg.vector_phis[to.0];
            let pairs = phi_pairs_for_edge(&self.func.blocks[to.0].phis, phis, from);
            self.rename(vk, &pairs);
        }
        lane
    }

    fn propagate(&self, from: BlockId, st: &BlockState, states: &mut [BlockState]) -> Vec<BlockId> {
        let mut to_do = Vec::new();
        let blk = &self.func.blocks[from.0];
        for &succ in &self.cfg.lin_succs[from.0] {
            let (active, zero) = self.ways(st, from, succ);
            let next = &mut states[succ.0];
            let mut changed = next.zero.meet_with(&self.scalar_edge(&zero, from, succ));
            if active != ScalarState::Top {
                changed |= next
                    .active
                    .meet_with(&self.scalar_edge(&active, from, succ));
                let by_exec = matches!(blk.term, Term::CondBranchExecZ { .. });
                changed |= raise(&mut next.may_be_zero, st.may_be_zero && !by_exec);
                let left = st.lane != VectorState::Top && !blk.lanes.contains(&succ);
                let left = blk.lanes.iter().filter(|_| left).chain(self.held(st, from));
                for &to in st.gone.iter().chain(left).filter(|&&to| to != succ) {
                    changed |= next.gone.insert(to);
                }
            }
            if changed {
                to_do.push(succ);
            }
        }
        for &to in &blk.lanes {
            let lane = self.lane_edge(st, from, to);
            if states[to.0].lane.meet_with(&lane) {
                to_do.push(to);
            }
        }
        to_do
    }

    fn ways(&self, st: &BlockState, from: BlockId, succ: BlockId) -> (ScalarState, ScalarState) {
        let (mut active, mut zero) = (st.active.clone(), st.zero.clone());
        if let Term::CondBranchExecZ {
            if_zero,
            if_nonzero,
        } = self.func.blocks[from.0].term
        {
            if st.may_be_zero {
                zero.meet_with(&st.active);
            }
            if succ != if_zero {
                zero = ScalarState::Top;
            }
            if succ != if_nonzero {
                active = ScalarState::Top;
            }
        }
        (active, zero)
    }

    fn rename(&self, regs: &mut RegMap, pairs: &[(Val, Val)]) {
        regs.parallel_rename(pairs, self.func);
        for &(dst, src) in pairs {
            let home = self.ra.loc[dst.0 as usize];
            if let (true, Some(PhysLoc::Sgpr(r) | PhysLoc::Vgpr(r))) =
                (self.cfg.undef[src.0 as usize], home)
            {
                for sub in 0..self.func.info(dst).width {
                    regs.insert(r + sub, SlotVal { val: dst, sub });
                }
            }
        }
    }

    fn check_val_present(
        &self,
        scalar: &ScalarState,
        vector: &VectorState,
        cur: &BTreeMap<Val, PhysLoc>,
        block: BlockId,
        site: Site,
        val: Val,
    ) -> Result<(), CheckError> {
        if self.cfg.undef[val.0 as usize] {
            return Ok(());
        }
        let loc = self
            .loc_in(cur, val)
            .ok_or(CheckError::Unallocated { val })?;
        let w = self.func.info(val).width;
        for sub in 0..w {
            check_slot_present(scalar, vector, block, site, SlotVal { val, sub }, loc)?;
        }
        Ok(())
    }

    fn check_use_in_state(
        &self,
        st: &BlockState,
        cur: &BTreeMap<Val, PhysLoc>,
        block: BlockId,
        site: Site,
        val: Val,
        sub_only: Option<u8>,
    ) -> Result<(), CheckError> {
        let loc = self
            .loc_in(cur, val)
            .ok_or(CheckError::Unallocated { val })?;
        let check_one = |s: &ScalarState, v: &VectorState| match sub_only {
            Some(_) if self.cfg.undef[val.0 as usize] => Ok(()),
            Some(sub) => check_slot_present(s, v, block, site, SlotVal { val, sub }, loc),
            None => self.check_val_present(s, v, cur, block, site, val),
        };
        if matches!(loc, PhysLoc::Vgpr(_)) {
            if st.active != ScalarState::Top {
                check_one(&st.active, &st.lane)?;
            }
            return Ok(());
        }
        for scalar in [&st.active, &st.zero] {
            if *scalar != ScalarState::Top {
                check_one(scalar, &st.lane)?;
            }
        }
        Ok(())
    }

    fn check_lanes_here(
        &self,
        st: &BlockState,
        block: BlockId,
        ii: usize,
        inst: &Inst,
    ) -> Result<(), CheckError> {
        let vector = |v: Val| self.func.info(v).bank == Bank::Vgpr;
        let mut touches = inst.dst.is_some_and(vector);
        inst.op.visit_uses(|u| touches |= vector(u));
        let free = matches!(inst.op, Op::Const(_) | Op::Undef);
        if !touches || free || st.active == ScalarState::Top {
            return Ok(());
        }
        let refuse = |msg| CheckError::InvalidOperand {
            block,
            site: Site::Inst(ii),
            msg,
        };
        if st.lane == VectorState::Top {
            return Err(refuse("a vector instruction where no lane comes"));
        }
        if !st.gone.is_empty() {
            return Err(refuse("a vector instruction under lanes that have gone on"));
        }
        Ok(())
    }

    fn verify_blocks(&self, states: &[BlockState]) -> Result<(), CheckError> {
        for (bi, blk) in self.func.blocks.iter().enumerate() {
            if !states[bi].reachable() {
                continue;
            }
            let block = BlockId(bi);
            let mut st = states[bi].clone();
            let mut cur = self.ra.block_entry(block);

            for (ii, inst) in blk.insts.iter().enumerate() {
                self.apply_inst_reloc(&mut st, &mut cur, block, ii);
                let site = Site::Inst(ii);
                self.check_lanes_here(&st, block, ii, inst)?;
                if self.func.fixed_loc(&inst.op).is_some()
                    && let Some(dst) = inst.dst
                {
                    self.check_use_in_state(&st, &cur, block, site, dst, None)?;
                }
                if let Op::Extract(tup, idx) = inst.op {
                    self.check_use_in_state(&st, &cur, block, site, tup, Some(idx))?;
                } else {
                    let mut err = None;
                    inst.op.visit_uses(|u| {
                        if err.is_none()
                            && let Err(e) = self.check_use_in_state(&st, &cur, block, site, u, None)
                        {
                            err = Some(e);
                        }
                    });
                    if let Some(e) = err {
                        return Err(e);
                    }
                }
                self.step_inst(&mut st, inst, &cur);
                self.step_exec(&mut st, block, &inst.op);
            }

            let mut term_err = None;
            blk.term.visit_uses(|u| {
                if term_err.is_none()
                    && let Err(e) = self.check_use_in_state(&st, &cur, block, Site::Term, u, None)
                {
                    term_err = Some(e);
                }
            });
            if let Some(e) = term_err {
                return Err(e);
            }

            self.verify_edges(block, &st, &cur)?;
        }
        Ok(())
    }

    fn verify_edges(
        &self,
        from: BlockId,
        st: &BlockState,
        cur: &BTreeMap<Val, PhysLoc>,
    ) -> Result<(), CheckError> {
        for &succ in &self.cfg.lin_succs[from.0] {
            let (active, zero) = self.ways(st, from, succ);
            for scalar in [active, zero] {
                if scalar != ScalarState::Top {
                    let after = self.scalar_edge(&scalar, from, succ);
                    let phis = &self.cfg.scalar_phis[succ.0];
                    self.verify_phis(
                        from,
                        succ,
                        phis,
                        (&scalar, &st.lane),
                        (&after, &st.lane),
                        cur,
                    )?;
                }
            }
        }
        let blk = &self.func.blocks[from.0];
        let runs = st.lane != VectorState::Top && st.active != ScalarState::Top;
        if runs && blk.lanes.is_empty() && !blk.term.succs().is_empty() {
            return Err(CheckError::InvalidOperand {
                block: from,
                site: Site::Term,
                msg: "the program goes on, and its lanes nowhere",
            });
        }
        if st.lane != VectorState::Top {
            for &to in &self.func.blocks[from.0].lanes {
                let after = self.lane_edge(st, from, to);
                let phis = &self.cfg.vector_phis[to.0];
                self.verify_phis(
                    from,
                    to,
                    phis,
                    (&st.active, &st.lane),
                    (&st.active, &after),
                    cur,
                )?;
            }
        }
        Ok(())
    }

    fn verify_phis(
        &self,
        from: BlockId,
        to: BlockId,
        phis: &[usize],
        before: (&ScalarState, &VectorState),
        after: (&ScalarState, &VectorState),
        cur: &BTreeMap<Val, PhysLoc>,
    ) -> Result<(), CheckError> {
        let site = Site::Edge(to);
        let home = BTreeMap::new();
        for (dst, iv) in phi_pairs_for_edge(&self.func.blocks[to.0].phis, phis, from) {
            self.check_val_present(before.0, before.1, cur, from, site, iv)?;
            self.check_val_present(after.0, after.1, &home, from, site, dst)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;

    use super::*;
    use crate::ir::{BinOp, CmpOp, UnOp, ValInfo};
    use crate::regalloc;

    struct AddFuncFixture {
        func: Function,
        a: Val,
        b: Val,
    }

    fn add_func() -> AddFuncFixture {
        let mut func = Function::new(0, 0, 1);
        let b0 = func.new_block();
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
        let a = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1));
        let b = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Mul, a, c1));
        let sum = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, a, b));
        func.blocks[b0.0].term = Term::EndPgm;
        let _ = sum;
        AddFuncFixture { func, a, b }
    }

    fn lanes_go(func: &mut Function, ways: &[(BlockId, &[BlockId])]) {
        for (from, to) in ways {
            func.blocks[from.0].lanes = to.to_vec();
        }
    }

    #[test]
    fn plant_wrong_register_on_use() {
        let AddFuncFixture { func, a, b } = add_func();
        let mut ra = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));

        // Point `a` to the same VGPR as `b`, so `a`'s register is overwritten before `a + b`.
        let b_loc = ra.loc[b.0 as usize].unwrap();
        ra.loc[a.0 as usize] = Some(b_loc);
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::MissingValue { val, .. }) if val == a
        ));
    }

    #[test]
    fn plant_value_clobbered_across_wide_instruction() {
        let mut func = Function::new(0, 4, 1);
        let b0 = func.new_block();
        let rsrc = func.emit(b0, ValInfo::S4, Op::UserSgpr { idx: 0, width: 4 });
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
        let live = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1));
        let wide = func.emit(
            b0,
            ValInfo::V4,
            Op::Load(
                Addr::Buffer {
                    rsrc,
                    voff: Some(lid),
                }
                .dwords(0, 4),
            ),
        );
        let clob = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, live, c1));
        func.emit_void(
            b0,
            Op::Store(
                Addr::Buffer {
                    rsrc,
                    voff: Some(clob),
                }
                .dwords(0, 4),
                wide,
            ),
        );
        func.blocks[b0.0].term = Term::EndPgm;

        let base = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &base), Ok(()));

        // Plant 1: wide V4 load overwrites `live` in its middle register.
        let mut ra = regalloc::allocate(&func).unwrap();
        let PhysLoc::Vgpr(w_base) = ra.loc[wide.0 as usize].unwrap() else {
            panic!("expected Vgpr for wide");
        };
        ra.loc[live.0 as usize] = Some(PhysLoc::Vgpr(w_base + 2));
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::MissingValue { val, sub: 0, .. }) if val == live
        ));

        // Plant 2: single-VGPR `clob` overwrites sub-register 2 of live V4 `wide` before store.
        let mut ra2 = regalloc::allocate(&func).unwrap();
        ra2.loc[clob.0 as usize] = Some(PhysLoc::Vgpr(w_base + 2));
        assert!(matches!(
            check(&func, &ra2),
            Err(CheckError::MissingValue { val, sub: 2, .. }) if val == wide
        ));
    }

    #[test]
    fn plant_scc_clobbered_across_scalar_op() {
        let mut func = Function::new(0, 2, 1);
        let b0 = func.new_block();
        let s0 = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
        let s1 = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 1, width: 1 });
        let cmp = func.emit(b0, ValInfo::SCC, Op::Cmp(CmpOp::EqU32, s0, s1));
        // Scalar Add writes SCC on GFX12, clobbering `cmp` before Select reads it.
        let _clobber = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Add, s0, s1));
        let _sel = func.emit(
            b0,
            ValInfo::S1,
            Op::Select {
                cond: cmp,
                if_true: s0,
                if_false: s1,
            },
        );
        func.blocks[b0.0].term = Term::EndPgm;

        let ra = regalloc::allocate(&func).unwrap();
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::MissingValue {
                val,
                loc: PhysLoc::Scc,
                ..
            }) if val == cmp
        ));
    }

    #[test]
    fn row_ops_take_inline_lanes_within_the_wave() {
        use crate::WaveSize;
        use crate::gfx12::{decode, emit};
        use crate::lower::LoweredCompute;
        use crate::record::ComputeUserData;

        let make = |wave: WaveSize, lane: u8| {
            let mut func = Function::new(0, 1, 1);
            func.wave = wave;
            func.rows = 1;
            let b0 = func.new_block();
            let s0 = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
            func.emit_void(
                b0,
                Op::RowStore {
                    row: 0,
                    lane: Lane::Imm(lane),
                    data: s0,
                },
            );
            let _ = func.emit(
                b0,
                ValInfo::S1,
                Op::RowLoad {
                    row: 0,
                    lane: Lane::Imm(lane),
                },
            );
            func.blocks[b0.0].term = Term::EndPgm;
            func
        };

        for wave in [WaveSize::W32, WaveSize::W64] {
            let bad_lane = wave.lanes() as u8;
            let ok_lane = bad_lane - 1;
            let func = make(wave, ok_lane);
            let ra = regalloc::allocate(&func).unwrap();
            assert_eq!(check(&func, &ra), Ok(()));
            let sh = emit::emit_compute(
                &LoweredCompute {
                    func,
                    user_data: ComputeUserData::default(),
                },
                &ra,
            )
            .unwrap();
            let insts: Vec<_> = decode::insts(&sh.code[..sh.exec_size / 4])
                .map(|r| r.unwrap().1)
                .collect();
            let want = decode::Src::Inline(0x80 + ok_lane);
            let row_v = ra.row_vgpr(0);
            assert!(sh.num_vgprs < 16, "one row must not inflate to 256 vgprs");
            assert!(insts.iter().any(|i| {
                i.op == decode::Op::VWritelaneB32
                    && i.dst == decode::Dst::Vgpr(row_v)
                    && i.src[1] == want
            }));
            assert!(insts.iter().any(|i| {
                i.op == decode::Op::VReadlaneB32
                    && i.src[0] == decode::Src::Vgpr(row_v)
                    && i.src[1] == want
            }));

            let bad = make(wave, bad_lane);
            let ra = regalloc::allocate(&bad).unwrap();
            assert!(matches!(
                check(&bad, &ra),
                Err(CheckError::InvalidOperand {
                    msg: "row lane out of wave",
                    ..
                })
            ));
        }
    }

    #[test]
    fn rows_sit_above_values_and_stay_clear_of_scratch() {
        let AddFuncFixture { mut func, a, .. } = add_func();
        func.rows = 1;
        let ra_small = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra_small), Ok(()));
        assert_eq!(ra_small.num_vgprs, u32::from(ra_small.row_base) + 1);
        assert!(ra_small.num_vgprs < 16);
        assert_eq!(ra_small.scratch_vgpr, ra_small.row_base + 1);

        func.rows = 250;
        let mut ra = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));
        assert_eq!(ra.num_vgprs, u32::from(ra.row_base) + 250);
        assert!(ra.num_vgprs < u32::from(MAX_VGPRS));

        let row = Some(PhysLoc::Vgpr(ra.row_vgpr(249)));
        let below = core::mem::replace(&mut ra.loc[a.0 as usize], row);
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::OutOfRange { val, .. }) if val == a
        ));
        ra.loc[a.0 as usize] = below;
        let row0 = ra.row_vgpr(0);
        let scratch = core::mem::replace(&mut ra.scratch_vgpr, row0);
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::ScratchOutOfRange { .. })
        ));
        ra.scratch_vgpr = scratch;
        ra.num_vgprs -= 1;
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::RowsOutOfRange { count: 250, .. })
        ));

        func.rows = 254;
        assert!(regalloc::allocate(&func).is_err());
        (func.rows, func.min_vgprs) = (250, 8);
        assert!(regalloc::allocate(&func).is_err());

        func.rows = 10;
        func.min_vgprs = 1;
        func.regs.vgprs = 16;
        let ra_cap = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra_cap), Ok(()));
        assert!(ra_cap.num_vgprs < 16);
        func.rows = 14;
        assert!(regalloc::allocate(&func).is_err());
    }

    #[test]
    fn plant_scratch_vgpr_clobbered_across_abs() {
        let mut func = Function::new(0, 0, 1);
        let b0 = func.new_block();
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
        let keep = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1));
        let abs_v = func.emit(b0, ValInfo::V1, Op::Un(UnOp::Abs, lid));
        let _sum = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, keep, abs_v));
        func.blocks[b0.0].term = Term::EndPgm;

        let mut ra = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));

        // Put `scratch_vgpr` on top of `keep`, which is live across `UnOp::Abs`.
        let PhysLoc::Vgpr(keep_r) = ra.loc[keep.0 as usize].unwrap() else {
            panic!("expected Vgpr for keep");
        };
        ra.scratch_vgpr = keep_r;
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::MissingValue { val, .. }) if val == keep
        ));
    }

    #[test]
    fn plant_precolored_input_clobbered_before_use() {
        let mut func = Function::new(0, 2, 1);
        let b0 = func.new_block();
        let c = func.emit(b0, ValInfo::S1, Op::Const(7));
        let u = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
        let _sum = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Add, c, u));
        func.blocks[b0.0].term = Term::EndPgm;

        let mut ra = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));

        // Overwrite s0 (where UserSgpr 0 arrived at entry) with `c` before `u` is read.
        ra.loc[c.0 as usize] = Some(PhysLoc::Sgpr(0));
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::MissingValue { val, .. }) if val == u
        ));
    }

    #[test]
    fn an_undefined_value_reaches_a_phi_with_no_copy() {
        let mut func = Function::new(0, 2, 1);
        let [b0, b1, b2, b3] = core::array::from_fn(|_| func.new_block());

        let s0 = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
        let s1 = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 1, width: 1 });
        let cmp = func.emit(b0, ValInfo::SCC, Op::Cmp(CmpOp::EqU32, s0, s1));
        func.blocks[b0.0].term = Term::CondBranchScc {
            cond: cmp,
            if_true: b1,
            if_false: b2,
        };

        let none = func.emit(b1, ValInfo::S1, Op::Undef);
        func.blocks[b1.0].term = Term::Branch(b3);

        let c20 = func.emit(b2, ValInfo::S1, Op::Const(20));
        let some = func.emit(b2, ValInfo::S1, Op::Bin(BinOp::Add, s1, c20));
        func.blocks[b2.0].term = Term::Branch(b3);

        let dst = func.new_val(ValInfo::S1);
        let incoming = vec![(b1, none), (b2, some)];
        func.blocks[b3.0].phis.push(Phi { dst, incoming });
        func.emit(b3, ValInfo::S1, Op::Bin(BinOp::Add, dst, s0));
        func.blocks[b3.0].term = Term::EndPgm;

        regalloc::tests::lanes_with_the_wave(&mut func);
        let mut ra = regalloc::allocate(&func).unwrap();
        assert_eq!(ra.edge_copies.get(&(b1, b3)), None);
        assert_eq!(check(&func, &ra), Ok(()));

        let away = PhysLoc::Sgpr(9);
        ra.num_sgprs = ra.num_sgprs.max(10);
        ra.loc[dst.0 as usize] = Some(away);
        ra.edge_copies.remove(&(b2, b3));
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::MissingValue { val, .. }) if val == dst
        ));
    }

    #[test]
    fn plant_move_dropped_at_join() {
        let mut func = Function::new(0, 2, 1);
        let b0 = func.new_block();
        let b1 = func.new_block();
        let b2 = func.new_block();
        let b3 = func.new_block();

        let s0 = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
        let s1 = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 1, width: 1 });
        let cmp = func.emit(b0, ValInfo::SCC, Op::Cmp(CmpOp::EqU32, s0, s1));
        func.blocks[b0.0].term = Term::CondBranchScc {
            cond: cmp,
            if_true: b1,
            if_false: b2,
        };

        let c10 = func.emit(b1, ValInfo::S1, Op::Const(10));
        let x1 = func.emit(b1, ValInfo::S1, Op::Bin(BinOp::Add, s0, c10));
        func.blocks[b1.0].term = Term::Branch(b3);

        let c20 = func.emit(b2, ValInfo::S1, Op::Const(20));
        let x2 = func.emit(b2, ValInfo::S1, Op::Bin(BinOp::Add, s1, c20));
        // Keep `x1` vs `x2` in distinct registers by making `s1` live across `x2`.
        let x2b = func.emit(b2, ValInfo::S1, Op::Bin(BinOp::Xor, x2, s1));
        func.blocks[b2.0].term = Term::Branch(b3);

        let phi_dst = func.new_val(ValInfo::S1);
        func.blocks[b3.0].phis.push(Phi {
            dst: phi_dst,
            incoming: vec![(b1, x1), (b2, x2b)],
        });
        let _use_phi = func.emit(b3, ValInfo::S1, Op::Bin(BinOp::Add, phi_dst, s0));
        func.blocks[b3.0].term = Term::EndPgm;

        regalloc::tests::lanes_with_the_wave(&mut func);
        let mut ra = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));

        // Force `phi_dst` to differ from `x1` if needed and drop the edge copy on `(b1, b3)`.
        if ra.edge_copies.remove(&(b1, b3)).is_none() {
            let x1_loc = ra.loc[x1.0 as usize].unwrap();
            let other = match x1_loc {
                PhysLoc::Sgpr(r) => PhysLoc::Sgpr(r + 1),
                _ => panic!("expected Sgpr"),
            };
            ra.num_sgprs = ra.num_sgprs.max(10);
            ra.loc[phi_dst.0 as usize] = Some(other);
        }
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::MissingValue { val, .. }) if val == phi_dst
        ));
    }

    #[test]
    fn plant_back_edge_carries_wrong_value_and_broken_swap_cycle() {
        let mut func = Function::new(0, 1, 1);
        let b0 = func.new_block();
        let b1 = func.new_block();
        let b2 = func.new_block();

        let s0 = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
        let init_a = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1));
        let init_b = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Mul, init_a, c1));
        func.blocks[b0.0].term = Term::Branch(b1);

        let a = func.new_val(ValInfo::V1);
        let b = func.new_val(ValInfo::V1);
        func.blocks[b1.0].phis.push(Phi {
            dst: a,
            incoming: vec![(b0, init_a), (b1, b)],
        });
        func.blocks[b1.0].phis.push(Phi {
            dst: b,
            incoming: vec![(b0, init_b), (b1, a)],
        });
        let _mix = func.emit(b1, ValInfo::V1, Op::Bin(BinOp::Add, a, b));
        let zero = func.emit(b1, ValInfo::S1, Op::Const(0));
        let cmp = func.emit(b1, ValInfo::SCC, Op::Cmp(CmpOp::NeU32, s0, zero));
        func.blocks[b1.0].term = Term::CondBranchScc {
            cond: cmp,
            if_true: b1,
            if_false: b2,
        };
        func.blocks[b2.0].term = Term::EndPgm;
        lanes_go(&mut func, &[(b0, &[b1]), (b1, &[b1, b2])]);

        let base = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &base), Ok(()));
        assert!(
            base.edge_copies
                .get(&(b1, b1))
                .is_some_and(|c| c.len() == 3),
            "2-way swap cycle should emit 3 moves via scratch"
        );

        // Plant 1: break the swap cycle by removing the scratch move (sequential overwrite).
        let mut ra_cycle = regalloc::allocate(&func).unwrap();
        let a_loc = ra_cycle.loc[a.0 as usize].unwrap();
        let b_loc = ra_cycle.loc[b.0 as usize].unwrap();
        ra_cycle.edge_copies.insert(
            (b1, b1),
            vec![
                EdgeCopy {
                    dst: a_loc,
                    src: b_loc,
                    width: 1,
                },
                EdgeCopy {
                    dst: b_loc,
                    src: a_loc,
                    width: 1,
                },
            ],
        );
        assert!(matches!(
            check(&func, &ra_cycle),
            Err(CheckError::MissingValue { val, .. }) if val == a || val == b
        ));

        // Plant 2: back-edge carries the wrong value (copies `a` into both `a` and `b`).
        let mut ra_wrong = regalloc::allocate(&func).unwrap();
        ra_wrong.edge_copies.insert(
            (b1, b1),
            vec![EdgeCopy {
                dst: b_loc,
                src: a_loc,
                width: 1,
            }],
        );
        assert!(matches!(
            check(&func, &ra_wrong),
            Err(CheckError::MissingValue { val, .. }) if val == a
        ));
    }

    #[test]
    fn plant_static_hardware_constraints() {
        // Misaligned SLoad base (odd SGPR).
        let mut f_sload = Function::new(0, 2, 1);
        let b0 = f_sload.new_block();
        let base_p = f_sload.emit(b0, ValInfo::S2, Op::UserSgpr { idx: 0, width: 2 });
        let _ld = f_sload.emit(
            b0,
            ValInfo::S1,
            Op::Load(
                Addr::Scalar {
                    base: base_p,
                    soffset: None,
                }
                .dwords(0, 1),
            ),
        );
        f_sload.blocks[b0.0].term = Term::EndPgm;
        let mut ra = regalloc::allocate(&f_sload).unwrap();
        assert_eq!(check(&f_sload, &ra), Ok(()));

        // FixedLocMismatch on UserSgpr.
        ra.num_sgprs = 4;
        ra.loc[base_p.0 as usize] = Some(PhysLoc::Sgpr(2));
        assert!(matches!(
            check(&f_sload, &ra),
            Err(CheckError::FixedLocMismatch { val, .. }) if val == base_p
        ));

        // Misaligned SLoad base (non-precolored S2).
        let mut f_align = Function::new(0, 0, 1);
        let b0 = f_align.new_block();
        let lo = f_align.emit(b0, ValInfo::S1, Op::Const(0));
        let hi = f_align.emit(b0, ValInfo::S1, Op::Const(0));
        let pair = f_align.emit(b0, ValInfo::S2, Op::Combine(vec![lo, hi]));
        let _ld = f_align.emit(
            b0,
            ValInfo::S1,
            Op::Load(
                Addr::Scalar {
                    base: pair,
                    soffset: None,
                }
                .dwords(0, 1),
            ),
        );
        f_align.blocks[b0.0].term = Term::EndPgm;
        let mut ra = regalloc::allocate(&f_align).unwrap();
        assert_eq!(check(&f_align, &ra), Ok(()));
        ra.num_sgprs = 6;
        ra.loc[pair.0 as usize] = Some(PhysLoc::Sgpr(1));
        assert!(matches!(
            check(&f_align, &ra),
            Err(CheckError::Misaligned { align: 2, .. })
        ));

        // BankMismatch and OutOfRange.
        let AddFuncFixture { func, a, .. } = add_func();
        let mut ra = regalloc::allocate(&func).unwrap();
        ra.num_sgprs = 4;
        ra.loc[a.0 as usize] = Some(PhysLoc::Sgpr(0));
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::BankMismatch { val, .. }) if val == a
        ));
        ra.loc[a.0 as usize] = Some(PhysLoc::Vgpr(255));
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::OutOfRange { val, .. }) if val == a
        ));

        // Illegal edge copy (Vgpr -> Sgpr).
        let mut ra = regalloc::allocate(&func).unwrap();
        ra.num_sgprs = 4;
        ra.edge_copies.insert(
            (BlockId(0), BlockId(0)),
            vec![EdgeCopy {
                dst: PhysLoc::Sgpr(0),
                src: PhysLoc::Vgpr(0),
                width: 1,
            }],
        );
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::IllegalEdgeCopy { .. })
        ));

        // TailJump output overlapping scratch_vgpr.
        let mut f_tail = Function::new(0, 2, 1);
        let b0 = f_tail.new_block();
        let pc = f_tail.emit(b0, ValInfo::S2, Op::UserSgpr { idx: 0, width: 2 });
        let lid = f_tail.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        f_tail.blocks[b0.0].term = Term::TailJump {
            pc,
            outputs: vec![(0, lid)],
        };
        let mut ra = regalloc::allocate(&f_tail).unwrap();
        assert_eq!(check(&f_tail, &ra), Ok(()));
        ra.scratch_vgpr = 0;
        assert!(matches!(
            check(&f_tail, &ra),
            Err(CheckError::ScratchOverlapTailOutput { vgpr: 0, .. })
        ));
    }

    #[test]
    fn plant_image_atomic_result_on_a_coordinate() {
        let mut func = Function::new(0, 8, 1);
        let b0 = func.new_block();
        let rsrc = func.emit(b0, ValInfo::sgpr(8), Op::UserSgpr { idx: 0, width: 8 });
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
        let x = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1));
        let y = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Mul, lid, c1));
        let data = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, x, y));
        let atomic = Op::ImageAtomic {
            op: crate::ir::BufAtomic::AddU32,
            rsrc,
            coords: vec![x, y],
            data,
            dim: 1,
        };
        let held = func.emit(b0, ValInfo::V1, atomic);
        func.blocks[b0.0].term = Term::EndPgm;
        let mut ra = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));

        ra.loc[held.0 as usize] = ra.loc[y.0 as usize];
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::InvalidOperand {
                msg: "an image atomic's result lands on a coordinate it reads",
                ..
            })
        ));
    }

    #[test]
    fn plant_overlapping_wide_edge_copy() {
        let mut func = Function::new(0, 4, 1);
        let b0 = func.new_block();
        let b1 = func.new_block();
        let rsrc = func.emit(b0, ValInfo::S4, Op::UserSgpr { idx: 0, width: 4 });
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let wide = func.emit(
            b0,
            ValInfo::V2,
            Op::Load(
                Addr::Buffer {
                    rsrc,
                    voff: Some(lid),
                }
                .dwords(0, 2),
            ),
        );
        func.blocks[b0.0].term = Term::Branch(b1);

        let phi_w = func.new_val(ValInfo::V2);
        func.blocks[b1.0].phis.push(Phi {
            dst: phi_w,
            incoming: vec![(b0, wide)],
        });
        func.emit_void(
            b1,
            Op::Store(
                Addr::Buffer {
                    rsrc,
                    voff: Some(lid),
                }
                .dwords(0, 2),
                phi_w,
            ),
        );
        func.blocks[b1.0].term = Term::EndPgm;
        lanes_go(&mut func, &[(b0, &[b1])]);

        let mut ra = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));

        // Shift `phi_w` by +1 so `EdgeCopy { dst: v+1, src: v, width: 2 }` clobbers sub-slot 1
        // before reading it (emitter copies k = 0..width low-to-high).
        let PhysLoc::Vgpr(base) = ra.loc[wide.0 as usize].unwrap() else {
            panic!("expected Vgpr");
        };
        ra.num_vgprs = ra.num_vgprs.max(u32::from(base) + 4);
        ra.loc[phi_w.0 as usize] = Some(PhysLoc::Vgpr(base + 1));
        ra.edge_copies.insert(
            (b0, b1),
            vec![EdgeCopy {
                dst: PhysLoc::Vgpr(base + 1),
                src: PhysLoc::Vgpr(base),
                width: 2,
            }],
        );
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::MissingValue { val, sub: 1, .. }) if val == phi_w
        ));
    }

    fn early_return() -> Function {
        let mut func = Function::new(0, 1, 1);
        let [b0, stay, leave, on, exit] = [(); 5].map(|()| func.new_block());
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let c0 = func.emit(b0, ValInfo::S1, Op::Const(0));
        let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
        let keep = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1));
        let mask = func.emit(b0, func.vcc(), Op::Cmp(CmpOp::EqU32, lid, c0));
        let saved = func.emit(b0, func.mask(), Op::ExecSaveAnd(mask));
        let others = func.emit(b0, func.mask(), Op::Bin(BinOp::AndN2, saved, mask));
        func.blocks[b0.0].term = Term::CondBranchExecZ {
            if_zero: leave,
            if_nonzero: stay,
        };
        let made = func.emit(stay, ValInfo::V1, Op::Bin(BinOp::Add, keep, c1));
        func.blocks[stay.0].term = Term::Branch(leave);
        func.emit_void(leave, Op::ExecSet(others));
        func.emit(leave, ValInfo::V1, Op::Bin(BinOp::Mul, keep, c1));
        func.blocks[leave.0].term = Term::Branch(on);
        func.emit_void(on, Op::ExecSet(mask));
        func.emit(on, ValInfo::V1, Op::Bin(BinOp::Add, made, keep));
        func.blocks[on.0].term = Term::Branch(exit);
        func.emit_void(exit, Op::ExecOr(saved));
        func.blocks[exit.0].term = Term::EndPgm;
        let split: &[BlockId] = &[stay, leave];
        let ways = [(b0, split), (stay, &[on]), (leave, &[exit]), (on, &[exit])];
        lanes_go(&mut func, &ways);
        func
    }

    #[test]
    fn what_some_lanes_made_outlives_those_that_return() {
        let func = early_return();
        let ra = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));
    }

    #[test]
    fn a_way_the_lanes_go_that_is_not_named_is_refused() {
        let whole = early_return();
        for (bi, blk) in whole.blocks.iter().enumerate() {
            for (k, to) in blk.lanes.iter().enumerate().filter(|(_, to)| to.0 != 4) {
                let mut func = whole.clone();
                func.blocks[bi].lanes.remove(k);
                let ra = regalloc::allocate(&func).unwrap();
                let refused = check(&func, &ra).unwrap_err().to_string();
                let rules = ["no lane comes", "gone on", "lanes nowhere"];
                assert!(
                    rules.iter().any(|r| refused.contains(r)),
                    "bb{bi} to {to:?}: {refused}"
                );
            }
        }
    }

    #[test]
    fn nothing_runs_under_lanes_that_have_gone_on() {
        let mut func = early_return();
        let read = func.blocks[2].insts.remove(1);
        func.blocks[2].insts.insert(0, read);
        let ra = regalloc::allocate(&func).unwrap();
        let refused = check(&func, &ra).unwrap_err().to_string();
        assert!(refused.contains("gone on"), "{refused}");
    }

    fn copies_past_then(narrow: bool) -> Result<(), CheckError> {
        let mut func = Function::new(0, 1, 1);
        let [b0, mid, then, join] = [(); 4].map(|()| func.new_block());
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let c0 = func.emit(b0, ValInfo::S1, Op::Const(0));
        let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
        let keep = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1));
        let past = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Mul, lid, c1));
        let all = func.emit(b0, func.mask(), Op::ExecRead);
        let mask = func.emit(b0, func.vcc(), Op::Cmp(CmpOp::EqU32, lid, c0));
        let others = func.emit(b0, func.mask(), Op::Bin(BinOp::AndN2, all, mask));
        func.emit_void(b0, Op::ExecSet(if narrow { others } else { all }));
        func.blocks[b0.0].term = Term::Branch(mid);
        func.emit_void(mid, Op::ExecSet(mask));
        func.blocks[mid.0].term = Term::CondBranchExecZ {
            if_zero: join,
            if_nonzero: then,
        };
        let made = func.emit(then, ValInfo::V1, Op::Bin(BinOp::Add, keep, c1));
        func.blocks[then.0].term = Term::Branch(join);
        let phi_v = func.new_val(ValInfo::V1);
        func.blocks[join.0].phis.push(Phi {
            dst: phi_v,
            incoming: vec![(b0, past), (then, made)],
        });
        func.emit_void(join, Op::ExecOr(others));
        func.emit(join, ValInfo::V1, Op::Bin(BinOp::Add, phi_v, c1));
        func.blocks[join.0].term = Term::EndPgm;
        let split: &[BlockId] = &[mid, join];
        lanes_go(&mut func, &[(b0, split), (mid, &[then]), (then, &[join])]);

        let mut ra = regalloc::allocate(&func).unwrap();
        let home = ra.loc[keep.0 as usize];
        ra.loc[phi_v.0 as usize] = home;
        for (from, v) in [(b0, past), (then, made)] {
            let copy = EdgeCopy {
                dst: home.unwrap(),
                src: ra.loc[v.0 as usize].unwrap(),
                width: 1,
            };
            ra.edge_copies.insert((from, join), vec![copy]);
        }
        check(&func, &ra)
    }

    #[test]
    fn copies_of_lanes_that_go_on_spare_only_those_out_of_exec() {
        assert_eq!(copies_past_then(true), Ok(()));
        let refused = copies_past_then(false).unwrap_err();
        assert!(
            matches!(refused, CheckError::MissingValue { .. }),
            "{refused:?}"
        );
    }

    #[test]
    fn lanes_still_in_exec_have_not_gone_on() {
        let mut func = Function::new(0, 1, 1);
        let [b0, test, then, join] = [(); 4].map(|()| func.new_block());
        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        func.blocks[b0.0].term = Term::Branch(test);
        let c0 = func.emit(test, ValInfo::S1, Op::Const(0));
        let mask = func.emit(test, func.vcc(), Op::Cmp(CmpOp::EqU32, lid, c0));
        let saved = func.emit(test, func.mask(), Op::ExecSaveAnd(mask));
        func.blocks[test.0].term = Term::CondBranchExecZ {
            if_zero: join,
            if_nonzero: then,
        };
        func.blocks[then.0].term = Term::Branch(join);
        func.emit_void(join, Op::ExecOr(saved));
        func.emit(join, ValInfo::V1, Op::Bin(BinOp::Add, lid, c0));
        func.blocks[join.0].term = Term::EndPgm;

        let split: &[BlockId] = &[then, join];
        lanes_go(&mut func, &[(b0, &[test]), (test, split), (then, &[join])]);
        let ra = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));

        let early: &[BlockId] = &[test, join];
        lanes_go(&mut func, &[(b0, early), (test, &[then])]);
        let ra = regalloc::allocate(&func).unwrap();
        let refused = check(&func, &ra).unwrap_err().to_string();
        assert!(refused.contains("gone on"), "{refused}");
    }

    #[test]
    fn plant_logical_edge_move_dropped_and_sgpr_copy_rejected() {
        let mut func = Function::new(0, 1, 1);
        let b0 = func.new_block();
        let b_then = func.new_block();
        let b_else = func.new_block();
        let b_join = func.new_block();

        let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
        let c0 = func.emit(b0, ValInfo::S1, Op::Const(0));
        let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
        let mask = func.emit(b0, func.vcc(), Op::Cmp(CmpOp::EqU32, lid, c0));
        let saved = func.emit(b0, func.mask(), Op::ExecSaveAnd(mask));
        let else_m = func.emit(b0, func.mask(), Op::Bin(BinOp::AndN2, saved, mask));
        func.blocks[b0.0].term = Term::CondBranchExecZ {
            if_zero: b_else,
            if_nonzero: b_then,
        };

        // `b_then` branches linearly to `b_else`, reaching `b_join` only logically.
        let v_then = func.emit(b_then, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1));
        func.blocks[b_then.0].term = Term::Branch(b_else);

        func.emit_void(b_else, Op::ExecSet(else_m));
        let c2 = func.emit(b_else, ValInfo::S1, Op::Const(2));
        let v_else = func.emit(b_else, ValInfo::V1, Op::Bin(BinOp::Add, lid, c2));
        func.blocks[b_else.0].term = Term::Branch(b_join);

        let phi_v = func.new_val(ValInfo::V1);
        func.blocks[b_join.0].phis.push(Phi {
            dst: phi_v,
            incoming: vec![(b_then, v_then), (b_else, v_else)],
        });
        func.emit_void(b_join, Op::ExecOr(saved));
        let _use_v = func.emit(b_join, ValInfo::V1, Op::Bin(BinOp::Add, phi_v, c1));
        func.blocks[b_join.0].term = Term::EndPgm;
        let split: &[BlockId] = &[b_then, b_else];
        let ways = [(b0, split), (b_then, &[b_join]), (b_else, &[b_join])];
        lanes_go(&mut func, &ways);

        let mut ra = regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));

        // Plant 1: drop the logical-only copy on `(b_then, b_join)` after ensuring distinct regs.
        let PhysLoc::Vgpr(r_then) = ra.loc[v_then.0 as usize].unwrap() else {
            panic!("expected Vgpr");
        };
        ra.num_vgprs = ra.num_vgprs.max(u32::from(r_then) + 3);
        ra.loc[phi_v.0 as usize] = Some(PhysLoc::Vgpr(r_then + 2));
        ra.edge_copies.remove(&(b_then, b_join));
        assert!(matches!(
            check(&func, &ra),
            Err(CheckError::MissingValue { val, .. }) if val == phi_v
        ));

        // Plant 2: an SGPR copy on a logical-only edge is rejected.
        let mut ra2 = regalloc::allocate(&func).unwrap();
        ra2.edge_copies.insert(
            (b_then, b_join),
            vec![EdgeCopy {
                dst: PhysLoc::Sgpr(0),
                src: PhysLoc::Sgpr(0),
                width: 1,
            }],
        );
        assert!(matches!(
            check(&func, &ra2),
            Err(CheckError::IllegalEdgeCopy {
                from,
                to,
                ..
            }) if from == b_then && to == b_join
        ));
    }

    #[test]
    fn a_write_to_a_kept_register_is_refused() {
        let mut func = Function::new(0, 1, 1);
        let b0 = func.new_block();
        let s0 = func.emit(b0, ValInfo::S1, Op::UserSgpr { idx: 0, width: 1 });
        let sum = func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Add, s0, s0));
        func.emit(b0, ValInfo::S1, Op::Bin(BinOp::Xor, sum, s0));
        func.blocks[b0.0].term = Term::EndPgm;
        let ra = crate::regalloc::allocate(&func).unwrap();
        assert_eq!(check(&func, &ra), Ok(()));

        func.kept_sgprs = 1 << 31;
        assert_eq!(check(&func, &ra), Ok(()));
        let Some(PhysLoc::Sgpr(r)) = ra.loc[sum.0 as usize] else {
            panic!("the sum is in no scalar register");
        };
        func.kept_sgprs = 1 << r;
        let loc = PhysLoc::Sgpr(r);
        assert_eq!(check(&func, &ra), Err(CheckError::KeptWritten { loc }));
    }
}
