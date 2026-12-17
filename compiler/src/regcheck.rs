use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use alloc::{format, vec};
use core::fmt;

use crate::gfx12::encode::{MAX_SGPRS, MAX_VGPRS};
use crate::ir::{
    Bank, BinOp, BlockId, EdgeCopy, Function, Inst, Lane, Op, Phi, PhysLoc, RegAlloc, Term, UnOp,
    Val,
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
    /// What a register holds for the lanes that are not running, where the
    /// running lanes' copies for a join further on have taken it. The
    /// running lanes read the copy there until exec is next written.
    away: BTreeMap<u8, Vec<SlotVal>>,
}

impl RegMap {
    fn get(&self, r: u8) -> &[SlotVal] {
        self.regs.get(&r).map_or(&[], Vec::as_slice)
    }

    fn set_single(&mut self, r: u8, sv: SlotVal) {
        self.away.remove(&r);
        self.regs.insert(r, vec![sv]);
    }

    fn insert(&mut self, r: u8, sv: SlotVal) {
        set_insert(self.regs.entry(r).or_default(), sv);
    }

    /// The running lanes' copies wrote `written`, leaving there what
    /// `taken` holds; what was there is kept for the lanes away.
    fn take_for_running_lanes(&mut self, written: &BTreeSet<u8>, taken: &Self) {
        for &r in written {
            let held = self.regs.remove(&r).unwrap_or_default();
            self.away.insert(r, held);
            self.copy_from_slice_kept(r, taken.get(r));
        }
    }

    /// Exec is written: the lanes that run from here are taken to be the
    /// ones that were away. A write that keeps the copying lanes running (an
    /// `if` inside a uniform loop) would make that wrong. Keeping every copy
    /// clear of all that is live after its block is sound whatever the
    /// lowering does, and took
    /// `more_values_than_fit_twice_carried_past_a_divergent_continue` from
    /// 0.6 s to 7.2 s.
    fn lanes_change(&mut self) {
        for (r, held) in core::mem::take(&mut self.away) {
            self.copy_from_slice_kept(r, &held);
        }
    }

    fn copy_from_slice(&mut self, dst: u8, src_vals: &[SlotVal]) {
        self.away.remove(&dst);
        self.copy_from_slice_kept(dst, src_vals);
    }

    fn copy_from_slice_kept(&mut self, dst: u8, src_vals: &[SlotVal]) {
        if src_vals.is_empty() {
            self.regs.remove(&dst);
        } else {
            self.regs.insert(dst, src_vals.to_vec());
        }
    }

    fn clear(&mut self, r: u8) {
        self.away.remove(&r);
        self.regs.remove(&r);
    }

    fn remove_val(&mut self, val: Val) {
        for held in [&mut self.regs, &mut self.away] {
            held.retain(|_, vs| {
                vs.retain(|sv| sv.val != val);
                !vs.is_empty()
            });
        }
    }

    fn meet_with(&mut self, other: &Self) {
        // Where one side's lanes took no register, the lanes away hold what
        // the running ones do. A register known to be taken stays so, even
        // with nothing known of what it held.
        let taken: BTreeSet<u8> = self.away.keys().chain(other.away.keys()).copied().collect();
        for r in taken {
            let theirs = other.away.get(&r).map_or(other.get(r), Vec::as_slice);
            let ours = self.away.get(&r).map_or(self.get(r), Vec::as_slice);
            let mut both = ours.to_vec();
            set_intersect(&mut both, theirs);
            self.away.insert(r, both);
        }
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
struct WaveState {
    scalar: ScalarState,
    vector: VectorState,
}

impl WaveState {
    fn top() -> Self {
        Self {
            scalar: ScalarState::Top,
            vector: VectorState::Top,
        }
    }

    fn reachable(&self) -> bool {
        self.scalar != ScalarState::Top || self.vector != VectorState::Top
    }

    fn meet_with(&mut self, other: &Self) -> bool {
        let mut changed = self.scalar.meet_with(&other.scalar);
        changed |= self.vector.meet_with(&other.vector);
        changed
    }
}

/// Wave state split by hardware `EXEC`: `active` (`exec != 0`, with whether
/// `exec` may still be zero on entry to `CondBranchExecZ`) and `zero`
/// (`exec == 0`, where scalar ops run and vector ops are masked off).
#[derive(Debug, Clone, PartialEq, Eq)]
struct BlockState {
    active: WaveState,
    may_be_zero: bool,
    zero: WaveState,
}

impl BlockState {
    fn top() -> Self {
        Self {
            active: WaveState::top(),
            may_be_zero: false,
            zero: WaveState::top(),
        }
    }

    fn reachable(&self) -> bool {
        self.active.reachable() || self.zero.reachable()
    }

    fn meet_active(&mut self, wave: &WaveState, may_be_zero: bool) -> bool {
        let mut changed = self.active.meet_with(wave);
        if wave.reachable() && may_be_zero && !self.may_be_zero {
            self.may_be_zero = true;
            changed = true;
        }
        changed
    }
}

struct CfgInfo {
    lin_succs: Vec<Vec<BlockId>>,
    scalar_phis: Vec<Vec<usize>>,
    vector_phis: Vec<Vec<usize>>,
    vec_phi_preds: Vec<BTreeSet<BlockId>>,
    logical_targets: Vec<Vec<BlockId>>,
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
        cfg: build_cfg(func, ra),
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
    validate_edge_copies_static(func, ra)?;
    Ok((entry_s, entry_v))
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
        Op::SLoad {
            base,
            soffset,
            width,
            ..
        } => {
            let base_align = match func.info(*base).width {
                4 => 4,
                _ => 2,
            };
            require_sgpr(func, ra, block, site, *base, base_align)?;
            if let Some(s) = soffset {
                require_sgpr(func, ra, block, site, *s, 1)?;
            }
            if let Some(d) = inst.dst {
                let dst_align = match *width {
                    0 | 1 => 1,
                    2 => 2,
                    _ => 4,
                };
                require_sgpr(func, ra, block, site, d, dst_align)?;
            }
        }
        Op::BufferLoad { rsrc, voff, .. } => {
            require_sgpr(func, ra, block, site, *rsrc, 4)?;
            if let Some(v) = voff {
                require_vgpr(func, ra, block, site, *v)?;
            }
        }
        Op::BufferStore {
            rsrc, voff, data, ..
        } => {
            require_sgpr(func, ra, block, site, *rsrc, 4)?;
            if let Some(v) = voff {
                require_vgpr(func, ra, block, site, *v)?;
            }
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
        Op::Derivative { src, .. } | Op::DsLoad { vaddr: src, .. } => {
            require_vgpr(func, ra, block, site, *src)?;
        }
        Op::DsStore { vaddr, data, .. }
        | Op::Bpermute {
            addr: vaddr, data, ..
        } => {
            require_vgpr(func, ra, block, site, *vaddr)?;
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
        Op::GlobalLoad { base, addr, .. } => global_address(func, ra, block, site, *base, *addr)?,
        Op::GlobalStore {
            base, addr, data, ..
        } => {
            global_address(func, ra, block, site, *base, *addr)?;
            require_vgpr(func, ra, block, site, *data)?;
        }
        Op::ScratchLoad { voff, .. } => {
            if let Some(v) = voff {
                require_vgpr(func, ra, block, site, *v)?;
            }
        }
        Op::ScratchStore { voff, data, .. } => {
            if let Some(v) = voff {
                require_vgpr(func, ra, block, site, *v)?;
            }
            require_vgpr(func, ra, block, site, *data)?;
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

fn build_cfg(func: &Function, ra: &RegAlloc) -> CfgInfo {
    let n = func.blocks.len();
    let lin_succs: Vec<Vec<BlockId>> = func.blocks.iter().map(|b| b.term.succs()).collect();
    let mut scalar_phis = vec![Vec::new(); n];
    let mut vector_phis = vec![Vec::new(); n];
    let mut vec_phi_preds = vec![BTreeSet::new(); n];
    let mut const_zero = vec![false; func.values.len()];
    let mut undef = vec![false; func.values.len()];

    for (bi, blk) in func.blocks.iter().enumerate() {
        for (pi, phi) in blk.phis.iter().enumerate() {
            if func.info(phi.dst).bank == Bank::Vgpr {
                vector_phis[bi].push(pi);
                vec_phi_preds[bi].extend(phi.incoming.iter().map(|&(pred, _)| pred));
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
    let phi_edges = vec_phi_preds
        .iter()
        .enumerate()
        .flat_map(|(to, preds)| preds.iter().map(move |&from| (from, BlockId(to))));
    let mut logical_sets = vec![BTreeSet::new(); n];
    for (from, to) in phi_edges.chain(ra.edge_copies.keys().copied()) {
        if !lin_succs[from.0].contains(&to) {
            logical_sets[from.0].insert(to);
        }
    }
    let logical_targets = logical_sets
        .into_iter()
        .map(|s| s.into_iter().collect())
        .collect();
    CfgInfo {
        lin_succs,
        scalar_phis,
        vector_phis,
        vec_phi_preds,
        logical_targets,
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
                sk.sgpr.copy_from_slice(d + k, &vals);
            }
        }
    }
}

fn apply_vector_copies(vk: &mut RegMap, sk: Option<&ScalarKnown>, copies: &[EdgeCopy]) {
    for &c in copies {
        match (c.dst, c.src) {
            (PhysLoc::Vgpr(d), PhysLoc::Vgpr(s)) => {
                for k in 0..c.width {
                    let vals = vk.get(s + k).to_vec();
                    vk.copy_from_slice(d + k, &vals);
                }
            }
            (PhysLoc::Vgpr(d), PhysLoc::Sgpr(s)) => {
                for k in 0..c.width {
                    let vals = sk.map_or(&[][..], |x| x.sgpr.get(s + k));
                    vk.copy_from_slice(d + k, vals);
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
        | Op::SLoad { .. }
        | Op::BufferLoad { .. }
        | Op::BufferStore { .. }
        | Op::BufferLoadFormat { .. }
        | Op::BufferStoreFormat { .. }
        | Op::ImageLoad { .. }
        | Op::ImageStore { .. }
        | Op::ImageAtomic { .. }
        | Op::ImageSample { .. }
        | Op::Derivative { .. }
        | Op::GlobalAtomic { .. }
        | Op::GlobalLoad { .. }
        | Op::GlobalStore { .. }
        | Op::ScratchLoad { .. }
        | Op::ScratchStore { .. }
        | Op::DsLoad { .. }
        | Op::DsStore { .. }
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
        | Op::SLoad { .. }
        | Op::BufferLoad { .. }
        | Op::BufferStore { .. }
        | Op::BufferAtomic { .. }
        | Op::BufferLoadFormat { .. }
        | Op::BufferStoreFormat { .. }
        | Op::ImageLoad { .. }
        | Op::ImageStore { .. }
        | Op::ImageAtomic { .. }
        | Op::ImageSample { .. }
        | Op::Derivative { .. }
        | Op::GlobalAtomic { .. }
        | Op::GlobalLoad { .. }
        | Op::GlobalStore { .. }
        | Op::ScratchLoad { .. }
        | Op::ScratchStore { .. }
        | Op::DsLoad { .. }
        | Op::DsStore { .. }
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
        st: &mut BlockState,
        cur: &mut BTreeMap<Val, PhysLoc>,
        block: BlockId,
        ii: usize,
    ) {
        let Some(reloc) = self.ra.inst_relocs.get(&(block, ii)) else {
            return;
        };
        for wave in [&mut st.active, &mut st.zero] {
            if let ScalarState::Known(sk) = &mut wave.scalar {
                apply_scalar_copies(sk, &reloc.copies);
            }
        }
        for &(v, l) in &reloc.moves {
            cur.insert(v, l);
        }
    }

    fn step_inst(
        &self,
        state: &mut BlockState,
        block: BlockId,
        inst: &Inst,
        cur: &BTreeMap<Val, PhysLoc>,
    ) {
        if self.func.fixed_loc(&inst.op).is_some() {
            return;
        }
        let dst_bank = inst.dst.map(|d| self.func.info(d).bank);
        if let Some(dst) = inst.dst
            && let Some(dst_loc) = self.ra.loc[dst.0 as usize]
        {
            self.apply_def(&mut state.active, inst, dst, dst_loc, cur, true);
            self.apply_def(&mut state.zero, inst, dst, dst_loc, cur, false);
        }
        let clob = op_clobbers(&inst.op, dst_bank);
        for (wave, run_vec) in [(&mut state.active, true), (&mut state.zero, false)] {
            if let ScalarState::Known(sk) = &mut wave.scalar {
                if clob.scc {
                    sk.scc.clear();
                }
                if clob.scratch_sgpr {
                    sk.sgpr.clear(self.ra.scratch_sgpr);
                }
            }
            if run_vec
                && clob.scratch_vgpr
                && let VectorState::Known(vk) = &mut wave.vector
            {
                vk.clear(self.ra.scratch_vgpr);
            }
        }
        self.step_exec(state, block, &inst.op);
    }

    fn step_exec(&self, state: &mut BlockState, block: BlockId, op: &Op) {
        let writes = matches!(
            op,
            Op::ExecSet(_) | Op::ExecOr(_) | Op::ExecSaveAnd(_) | Op::ExecMaskOff(_) | Op::ExecWqm
        );
        if let (true, VectorState::Known(vk)) = (writes, &mut state.active.vector) {
            vk.lanes_change();
        }
        match *op {
            Op::ExecSet(mask) => {
                if self.cfg.const_zero[mask.0 as usize] {
                    state.zero.meet_with(&state.active);
                    state.active = WaveState::top();
                    state.may_be_zero = false;
                } else {
                    state.active.meet_with(&state.zero);
                    if state.active.reachable() {
                        state.may_be_zero = true;
                    }
                    state.zero = WaveState::top();
                }
            }
            Op::ExecOr(_) => {
                state.active.scalar.meet_with(&state.zero.scalar);
                if self.cfg.vector_phis[block.0].is_empty() {
                    state.active.vector.meet_with(&state.zero.vector);
                }
                if state.active.reachable() {
                    state.may_be_zero = true;
                }
                state.zero = WaveState::top();
            }
            Op::ExecSaveAnd(_) | Op::ExecMaskOff(_) if state.active.reachable() => {
                state.may_be_zero = true;
            }
            _ => {}
        }
    }

    fn apply_def(
        &self,
        wave: &mut WaveState,
        inst: &Inst,
        dst: Val,
        dst_loc: PhysLoc,
        cur: &BTreeMap<Val, PhysLoc>,
        run_vec: bool,
    ) {
        if !run_vec && matches!(dst_loc, PhysLoc::Vgpr(_)) {
            return;
        }
        let w = self.func.info(dst).width;
        let loc = |v: Val| self.loc_in(cur, v);
        let alias_src: Option<Vec<(PhysLoc, u8)>> = match inst.op {
            Op::Copy(s) => loc(s).map(|l| (0..w).map(|sub| (l, sub)).collect()),
            Op::Extract(tup, idx) => loc(tup).map(|l| (0..w).map(|sub| (l, idx + sub)).collect()),
            Op::Combine(ref parts) => parts.iter().map(|&p| Some((loc(p)?, 0))).collect(),
            _ => None,
        };
        let copied: Vec<Vec<SlotVal>> = (alias_src.into_iter().flatten())
            .map(|(src_loc, sub)| read_slot_vals(&wave.scalar, &wave.vector, src_loc, sub))
            .collect();
        if let ScalarState::Known(sk) = &mut wave.scalar {
            sk.remove_val(dst);
        }
        if run_vec && let VectorState::Known(vk) = &mut wave.vector {
            vk.remove_val(dst);
        }
        for sub in 0..w {
            let sv = SlotVal { val: dst, sub };
            let preserved = copied.get(sub as usize);
            match dst_loc {
                PhysLoc::Sgpr(r) => {
                    if let ScalarState::Known(sk) = &mut wave.scalar {
                        if let Some(vals) = preserved {
                            sk.sgpr.copy_from_slice(r + sub, vals);
                            sk.sgpr.insert(r + sub, sv);
                        } else {
                            sk.sgpr.set_single(r + sub, sv);
                        }
                    }
                }
                PhysLoc::Vgpr(r) => {
                    if let VectorState::Known(vk) = &mut wave.vector {
                        if let Some(vals) = preserved {
                            vk.copy_from_slice(r + sub, vals);
                            vk.insert(r + sub, sv);
                        } else {
                            vk.set_single(r + sub, sv);
                        }
                    }
                }
                PhysLoc::Scc => {
                    if let ScalarState::Known(sk) = &mut wave.scalar {
                        sk.scc = vec![sv];
                    }
                }
            }
        }
    }

    fn analyze(&self, entry_s: ScalarKnown, entry_v: RegMap) -> Vec<BlockState> {
        let n = self.func.blocks.len();
        let mut states = vec![BlockState::top(); n];
        states[0] = BlockState {
            active: WaveState {
                scalar: ScalarState::Known(entry_s),
                vector: VectorState::Known(entry_v),
            },
            may_be_zero: true,
            zero: WaveState::top(),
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
                self.step_inst(&mut st, bi, inst, &cur);
            }
            self.propagate_block(bi, &st, &mut states, &mut queue, &mut in_queue);
        }
        states
    }

    fn step_scalar_edge(&self, s: &ScalarState, bi: BlockId, succ: BlockId) -> ScalarState {
        let ScalarState::Known(sk) = s else {
            return ScalarState::Top;
        };
        let copies = self
            .ra
            .edge_copies
            .get(&(bi, succ))
            .map_or(&[][..], Vec::as_slice);
        let mut s_edge = sk.clone();
        apply_scalar_copies(&mut s_edge, copies);
        let pairs = phi_pairs_for_edge(
            &self.func.blocks[succ.0].phis,
            &self.cfg.scalar_phis[succ.0],
            bi,
        );
        self.rename(&mut s_edge.sgpr, &pairs);
        ScalarState::Known(s_edge)
    }

    fn step_active_vec_edge(&self, wave: &WaveState, bi: BlockId, succ: BlockId) -> VectorState {
        let carries =
            self.cfg.vector_phis[succ.0].is_empty() || self.cfg.vec_phi_preds[succ.0].contains(&bi);
        if !carries {
            return VectorState::Top;
        }
        let VectorState::Known(vk) = &wave.vector else {
            return VectorState::Top;
        };
        let s_ref = match &wave.scalar {
            ScalarState::Known(sk) => Some(sk),
            ScalarState::Top => None,
        };
        let copies = self
            .ra
            .edge_copies
            .get(&(bi, succ))
            .map_or(&[][..], Vec::as_slice);
        let mut v_edge = vk.clone();
        apply_vector_copies(&mut v_edge, s_ref, copies);
        let pairs = phi_pairs_for_edge(
            &self.func.blocks[succ.0].phis,
            &self.cfg.vector_phis[succ.0],
            bi,
        );
        self.rename(&mut v_edge, &pairs);
        // The block's lanes ran their copies for the joins further on, and
        // run on down this branch.
        let mut left = vk.clone();
        let mut written = BTreeSet::new();
        for &target in &self.cfg.logical_targets[bi.0] {
            let copies = self.ra.edge_copies.get(&(bi, target));
            let copies = copies.map_or(&[][..], Vec::as_slice);
            apply_vector_copies(&mut left, s_ref, copies);
            for c in copies {
                if let PhysLoc::Vgpr(d) = c.dst {
                    written.extend(d..d + c.width);
                }
            }
        }
        v_edge.take_for_running_lanes(&written, &left);
        VectorState::Known(v_edge)
    }

    fn propagate_block(
        &self,
        bi: BlockId,
        st: &BlockState,
        states: &mut [BlockState],
        queue: &mut Vec<BlockId>,
        in_queue: &mut [bool],
    ) {
        let mut enqueue = |t: BlockId| {
            if !in_queue[t.0] {
                in_queue[t.0] = true;
                queue.push(t);
            }
        };

        for &succ in &self.cfg.lin_succs[bi.0] {
            let mut changed = false;
            match self.func.blocks[bi.0].term {
                Term::CondBranchExecZ {
                    if_zero,
                    if_nonzero,
                } => {
                    if succ == if_zero {
                        let mut z = st.zero.clone();
                        if st.may_be_zero {
                            z.meet_with(&st.active);
                        }
                        if z.reachable() {
                            let z_edge = WaveState {
                                scalar: self.step_scalar_edge(&z.scalar, bi, succ),
                                vector: z.vector,
                            };
                            changed |= states[succ.0].zero.meet_with(&z_edge);
                        }
                    }
                    if succ == if_nonzero && st.active.reachable() {
                        let a_edge = WaveState {
                            scalar: self.step_scalar_edge(&st.active.scalar, bi, succ),
                            vector: self.step_active_vec_edge(&st.active, bi, succ),
                        };
                        changed |= states[succ.0].meet_active(&a_edge, false);
                    }
                }
                Term::Branch(_)
                | Term::CondBranchScc { .. }
                | Term::TailJump { .. }
                | Term::EndPgm => {
                    if st.active.reachable() {
                        let a_edge = WaveState {
                            scalar: self.step_scalar_edge(&st.active.scalar, bi, succ),
                            vector: self.step_active_vec_edge(&st.active, bi, succ),
                        };
                        changed |= states[succ.0].meet_active(&a_edge, st.may_be_zero);
                    }
                    if st.zero.reachable() {
                        let z_edge = WaveState {
                            scalar: self.step_scalar_edge(&st.zero.scalar, bi, succ),
                            vector: st.zero.vector.clone(),
                        };
                        changed |= states[succ.0].zero.meet_with(&z_edge);
                    }
                }
            }
            if changed {
                enqueue(succ);
            }
        }

        if !self.cfg.logical_targets[bi.0].is_empty()
            && let VectorState::Known(vk) = &st.active.vector
        {
            let s_ref = match &st.active.scalar {
                ScalarState::Known(sk) => Some(sk),
                ScalarState::Top => None,
            };
            let mut v_log = vk.clone();
            for &target in &self.cfg.logical_targets[bi.0] {
                if let Some(copies) = self.ra.edge_copies.get(&(bi, target)) {
                    apply_vector_copies(&mut v_log, s_ref, copies);
                }
            }
            for &target in &self.cfg.logical_targets[bi.0] {
                let mut v_edge = v_log.clone();
                let pairs = phi_pairs_for_edge(
                    &self.func.blocks[target.0].phis,
                    &self.cfg.vector_phis[target.0],
                    bi,
                );
                self.rename(&mut v_edge, &pairs);
                if states[target.0]
                    .active
                    .vector
                    .meet_with(&VectorState::Known(v_edge))
                {
                    enqueue(target);
                }
            }
        }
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
        let is_vec = matches!(loc, PhysLoc::Vgpr(_));
        let check_one = |s: &ScalarState, v: &VectorState| match sub_only {
            Some(_) if self.cfg.undef[val.0 as usize] => Ok(()),
            Some(sub) => check_slot_present(s, v, block, site, SlotVal { val, sub }, loc),
            None => self.check_val_present(s, v, cur, block, site, val),
        };
        if is_vec {
            if st.active.reachable() {
                check_one(&st.active.scalar, &st.active.vector)?;
            }
        } else {
            if st.active.scalar != ScalarState::Top {
                check_one(&st.active.scalar, &st.active.vector)?;
            }
            if st.zero.scalar != ScalarState::Top {
                check_one(&st.zero.scalar, &st.zero.vector)?;
            }
            if st.active.scalar == ScalarState::Top && st.zero.scalar == ScalarState::Top {
                check_one(&ScalarState::Top, &VectorState::Top)?;
            }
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
                self.step_inst(&mut st, block, inst, &cur);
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
            let copies = self
                .ra
                .edge_copies
                .get(&(from, succ))
                .map_or(&[][..], Vec::as_slice);
            let (check_active, check_zero) = match self.func.blocks[from.0].term {
                Term::CondBranchExecZ {
                    if_zero,
                    if_nonzero,
                } => (
                    succ == if_nonzero && st.active.reachable(),
                    succ == if_zero && (st.zero.reachable() || st.may_be_zero),
                ),
                Term::Branch(_)
                | Term::CondBranchScc { .. }
                | Term::TailJump { .. }
                | Term::EndPgm => (st.active.reachable(), st.zero.reachable()),
            };
            if check_active {
                if st.active.scalar != ScalarState::Top {
                    self.verify_scalar_phi_edge(from, succ, &st.active, cur, copies)?;
                }
                if self.cfg.vec_phi_preds[succ.0].contains(&from)
                    && st.active.vector != VectorState::Top
                {
                    self.verify_vector_phi_edge(from, succ, &st.active, cur, copies)?;
                }
            }
            if check_zero {
                let mut z = st.zero.clone();
                if matches!(self.func.blocks[from.0].term, Term::CondBranchExecZ { .. })
                    && st.may_be_zero
                {
                    z.meet_with(&st.active);
                }
                if z.scalar != ScalarState::Top {
                    self.verify_scalar_phi_edge(from, succ, &z, cur, copies)?;
                }
            }
        }
        self.verify_logical_edges(from, st, cur)
    }

    /// Checks the edges a divergent branch takes for its vector phis, which
    /// the linear successors do not name.
    fn verify_logical_edges(
        &self,
        from: BlockId,
        st: &BlockState,
        cur: &BTreeMap<Val, PhysLoc>,
    ) -> Result<(), CheckError> {
        let targets = &self.cfg.logical_targets[from.0];
        let VectorState::Known(vk) = &st.active.vector else {
            return Ok(());
        };
        if targets.is_empty() {
            return Ok(());
        }
        let s_ref = match &st.active.scalar {
            ScalarState::Known(sk) => Some(sk),
            ScalarState::Top => None,
        };
        let mut v_log = vk.clone();
        for &target in targets {
            let site = Site::Edge(target);
            for &pi in &self.cfg.vector_phis[target.0] {
                let phi = &self.func.blocks[target.0].phis[pi];
                for &(pred, iv) in &phi.incoming {
                    if pred == from {
                        self.check_val_present(
                            &st.active.scalar,
                            &st.active.vector,
                            cur,
                            from,
                            site,
                            iv,
                        )?;
                    }
                }
            }
            if let Some(copies) = self.ra.edge_copies.get(&(from, target)) {
                apply_vector_copies(&mut v_log, s_ref, copies);
            }
        }
        let empty = BTreeMap::new();
        for &target in targets {
            let mut v_edge = v_log.clone();
            let pairs = phi_pairs_for_edge(
                &self.func.blocks[target.0].phis,
                &self.cfg.vector_phis[target.0],
                from,
            );
            self.rename(&mut v_edge, &pairs);
            let v_state = VectorState::Known(v_edge);
            for &(dst, _) in &pairs {
                self.check_val_present(
                    &st.active.scalar,
                    &v_state,
                    &empty,
                    from,
                    Site::Edge(target),
                    dst,
                )?;
            }
        }
        Ok(())
    }

    fn verify_scalar_phi_edge(
        &self,
        from: BlockId,
        succ: BlockId,
        wave: &WaveState,
        cur: &BTreeMap<Val, PhysLoc>,
        copies: &[EdgeCopy],
    ) -> Result<(), CheckError> {
        let indices = &self.cfg.scalar_phis[succ.0];
        if indices.is_empty() {
            return Ok(());
        }
        let site = Site::Edge(succ);
        let mut pairs = Vec::with_capacity(indices.len());
        for &pi in indices {
            let phi = &self.func.blocks[succ.0].phis[pi];
            let mut found = None;
            for &(pred, iv) in &phi.incoming {
                if pred == from {
                    if let Some(prev) = found
                        && prev != iv
                    {
                        return Err(CheckError::InvalidOperand {
                            block: from,
                            site,
                            msg: "conflicting phi incoming values on one edge",
                        });
                    }
                    found = Some(iv);
                }
            }
            let iv = found.ok_or(CheckError::MissingPhiIncoming {
                from,
                to: succ,
                phi_dst: phi.dst,
            })?;
            self.check_val_present(&wave.scalar, &wave.vector, cur, from, site, iv)?;
            pairs.push((phi.dst, iv));
        }
        let mut s_edge = match &wave.scalar {
            ScalarState::Known(sk) => sk.clone(),
            ScalarState::Top => ScalarKnown::empty(),
        };
        apply_scalar_copies(&mut s_edge, copies);
        self.rename(&mut s_edge.sgpr, &pairs);
        let s_state = ScalarState::Known(s_edge);
        let empty = BTreeMap::new();
        for &(dst, _) in &pairs {
            self.check_val_present(&s_state, &wave.vector, &empty, from, site, dst)?;
        }
        Ok(())
    }

    fn verify_vector_phi_edge(
        &self,
        from: BlockId,
        succ: BlockId,
        wave: &WaveState,
        cur: &BTreeMap<Val, PhysLoc>,
        copies: &[EdgeCopy],
    ) -> Result<(), CheckError> {
        let indices = &self.cfg.vector_phis[succ.0];
        let site = Site::Edge(succ);
        let mut pairs = Vec::with_capacity(indices.len());
        for &pi in indices {
            let phi = &self.func.blocks[succ.0].phis[pi];
            let mut found = None;
            for &(pred, iv) in &phi.incoming {
                if pred == from {
                    if let Some(prev) = found
                        && prev != iv
                    {
                        return Err(CheckError::InvalidOperand {
                            block: from,
                            site,
                            msg: "conflicting phi incoming values on one edge",
                        });
                    }
                    found = Some(iv);
                }
            }
            if let Some(iv) = found {
                self.check_val_present(&wave.scalar, &wave.vector, cur, from, site, iv)?;
                pairs.push((phi.dst, iv));
            }
        }
        let s_ref = match &wave.scalar {
            ScalarState::Known(sk) => Some(sk),
            ScalarState::Top => None,
        };
        let mut v_edge = match &wave.vector {
            VectorState::Known(vk) => vk.clone(),
            VectorState::Top => RegMap::default(),
        };
        apply_vector_copies(&mut v_edge, s_ref, copies);
        self.rename(&mut v_edge, &pairs);
        let v_state = VectorState::Known(v_edge);
        let empty = BTreeMap::new();
        for &(dst, _) in &pairs {
            self.check_val_present(&wave.scalar, &v_state, &empty, from, site, dst)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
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
            Op::BufferLoad {
                rsrc,
                voff: Some(lid),
                offset: 0,
                width: 4,
                part: crate::ir::Part::Dwords,
                coherent: false,
            },
        );
        let clob = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, live, c1));
        func.emit_void(
            b0,
            Op::BufferStore {
                rsrc,
                voff: Some(clob),
                data: wide,
                offset: 0,
                width: 4,
                part: crate::ir::Part::Dwords,
                coherent: false,
            },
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
            Op::SLoad {
                base: base_p,
                soffset: None,
                offset: 0,
                width: 1,
                part: crate::ir::Part::Dwords,
                coherent: false,
            },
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
            Op::SLoad {
                base: pair,
                soffset: None,
                offset: 0,
                width: 1,
                part: crate::ir::Part::Dwords,
                coherent: false,
            },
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
            Op::BufferLoad {
                rsrc,
                voff: Some(lid),
                offset: 0,
                width: 2,
                part: crate::ir::Part::Dwords,
                coherent: false,
            },
        );
        func.blocks[b0.0].term = Term::Branch(b1);

        let phi_w = func.new_val(ValInfo::V2);
        func.blocks[b1.0].phis.push(Phi {
            dst: phi_w,
            incoming: vec![(b0, wide)],
        });
        func.emit_void(
            b1,
            Op::BufferStore {
                rsrc,
                voff: Some(lid),
                data: phi_w,
                offset: 0,
                width: 2,
                part: crate::ir::Part::Dwords,
                coherent: false,
            },
        );
        func.blocks[b1.0].term = Term::EndPgm;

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

    /// Lanes that leave for a join run their copies and then run on down
    /// the branch until exec is written. A copy may take the register of
    /// what only the other lanes read, which is read after that write and
    /// not before it.
    #[test]
    fn a_register_lanes_copied_into_is_theirs_until_exec_is_written() {
        let planted = |early: bool| {
            let mut func = Function::new(0, 1, 1);
            let [b0, b_then, b_else, b_join] = [(); 4].map(|()| func.new_block());
            let lid = func.emit(b0, ValInfo::V1, Op::LocalIdPacked);
            let c0 = func.emit(b0, ValInfo::S1, Op::Const(0));
            let c1 = func.emit(b0, ValInfo::S1, Op::Const(1));
            let keep = func.emit(b0, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1));
            let mask = func.emit(b0, func.vcc(), Op::Cmp(CmpOp::EqU32, lid, c0));
            let saved = func.emit(b0, func.mask(), Op::ExecSaveAnd(mask));
            let else_m = func.emit(b0, func.mask(), Op::Bin(BinOp::AndN2, saved, mask));
            func.blocks[b0.0].term = Term::CondBranchExecZ {
                if_zero: b_else,
                if_nonzero: b_then,
            };
            let v_then = func.emit(b_then, ValInfo::V1, Op::Bin(BinOp::Add, lid, c1));
            func.blocks[b_then.0].term = Term::Branch(b_else);
            if early {
                func.emit(b_else, ValInfo::V1, Op::Bin(BinOp::Add, keep, c1));
            }
            func.emit_void(b_else, Op::ExecSet(else_m));
            let v_else = func.emit(b_else, ValInfo::V1, Op::Bin(BinOp::Add, keep, c1));
            func.blocks[b_else.0].term = Term::Branch(b_join);
            let phi_v = func.new_val(ValInfo::V1);
            func.blocks[b_join.0].phis.push(Phi {
                dst: phi_v,
                incoming: vec![(b_then, v_then), (b_else, v_else)],
            });
            func.emit_void(b_join, Op::ExecOr(saved));
            func.emit(b_join, ValInfo::V1, Op::Bin(BinOp::Add, phi_v, c1));
            func.blocks[b_join.0].term = Term::EndPgm;

            // The join's value in the register of what the other lanes keep.
            let mut ra = regalloc::allocate(&func).unwrap();
            let home = ra.loc[keep.0 as usize];
            ra.loc[phi_v.0 as usize] = home;
            for (from, v) in [(b_then, v_then), (b_else, v_else)] {
                let copy = EdgeCopy {
                    dst: home.unwrap(),
                    src: ra.loc[v.0 as usize].unwrap(),
                    width: 1,
                };
                ra.edge_copies.insert((from, b_join), vec![copy]);
            }
            (check(&func, &ra), keep)
        };
        assert_eq!(planted(false).0, Ok(()));
        let (read_early, keep) = planted(true);
        assert!(
            matches!(read_early, Err(CheckError::MissingValue { val, .. }) if val == keep),
            "{read_early:?}"
        );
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
