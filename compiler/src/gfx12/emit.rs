use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use alloc::{format, vec};

use super::rsrc::{
    ComputeRsrcConfig, compute_pgm_rsrc, compute_resource_limits, gs_pgm_rsrc, ps_pgm_rsrc,
};
use crate::WaveSize;
use crate::gfx12::encode::{
    Asm, BARRIER_WORKGROUP_IMM, BARRIER_WORKGROUP_SRC, Label, MAX_SGPRS, MAX_VGPRS, Vop3Mods,
    Vop3pMods,
};
use crate::gfx12::inst::{Cpol, Dst, EXEC_HI, Img, M0, Mem, NULL, Src, TTMP0};
use crate::gfx12::isa_defs as d;
use crate::ir::{
    Atomic, Bank, BinOp, BlockId, BufAtomic, CmpOp, Factors, Function, Lane, Op, Part, Term, UnOp,
    Val,
};
use crate::lower::{LoweredCompute, LoweredPixel, LoweredVertex};
use crate::record::{CompileError, ComputeShader, PixelShader, VertexShader};
use crate::regalloc::{self, EdgeCopy, PhysLoc, RegAlloc};

fn own_sgpr(r: u8) -> Result<u8, CompileError> {
    if r < MAX_SGPRS {
        return Ok(r);
    }
    Err(CompileError::new(format!(
        "gfx12 emit: s{r} is not the allocator's to give"
    )))
}

fn read(at: PhysLoc) -> Result<Src, CompileError> {
    match at {
        PhysLoc::Sgpr(r) => Ok(Src::Sgpr(own_sgpr(r)?)),
        PhysLoc::Vgpr(r) => Ok(Src::Vgpr(r)),
        PhysLoc::Scc => Err(CompileError::new(
            "gfx12 emit: cannot read Scc directly as Src",
        )),
    }
}

/// The operands `op`'s instruction reads from a register and can never take
/// inline.
fn each_register_operand(op: &Op, mut f: impl FnMut(Val)) {
    match op {
        Op::BufferStore { data, voff, .. }
        | Op::BufferAtomic { data, voff, .. }
        | Op::ScratchStore { data, voff, .. } => {
            f(*data);
            voff.iter().for_each(|v| f(*v));
        }
        Op::BufferLoad { voff: Some(v), .. }
        | Op::GlobalLoad { addr: v, .. }
        | Op::ScratchLoad { voff: Some(v), .. }
        | Op::DsLoad { vaddr: v, .. }
        | Op::ReadFirstLane(v)
        | Op::Extract(v, _)
        | Op::ReadLane { src: v, .. }
        | Op::BufferLoadFormat { vindex: v, .. } => f(*v),
        Op::DsStore { vaddr, data, .. }
        | Op::DsAtomic { vaddr, data, .. }
        | Op::Bpermute {
            addr: vaddr, data, ..
        }
        | Op::GlobalStore {
            addr: vaddr, data, ..
        }
        | Op::GlobalAtomic {
            addr: vaddr, data, ..
        } => {
            f(*vaddr);
            f(*data);
        }
        Op::BufferStoreFormat {
            vindex,
            soffset,
            data,
            ..
        } => {
            f(*vindex);
            f(*soffset);
            f(*data);
        }
        Op::ImageLoad { coords, .. } | Op::ImageSample { coords, .. } => {
            coords.iter().for_each(|v| f(*v));
        }
        Op::ImageStore { coords, data, .. } | Op::ImageAtomic { coords, data, .. } => {
            coords.iter().for_each(|v| f(*v));
            f(*data);
        }
        Op::Exp { srcs, .. } => srcs.iter().flatten().for_each(|v| f(*v)),
        Op::Wmma { a, b, acc, .. } => [a, b, acc].into_iter().for_each(|v| f(*v)),
        _ => {}
    }
}

pub fn emit_compute(lc: &LoweredCompute, ra: &RegAlloc) -> Result<ComputeShader, CompileError> {
    let func = &lc.func;
    let scratch_bytes_per_wave = func.scratch_bytes_per_wave()?;
    let EmittedCode {
        code,
        exec_size,
        num_sgprs,
        num_vgprs,
    } = emit_raw(func, ra)?;
    let rsrc = compute_pgm_rsrc(&ComputeRsrcConfig {
        wave: func.wave,
        num_vgprs,
        user_sgprs: lc.user_data.count as u32,
        uses_tgid: func.uses_tgid,
        uses_tidig: func.uses_tidig,
        lds_bytes: func.lds_bytes,
        scratch: scratch_bytes_per_wave > 0,
        exec_size_bytes: exec_size,
    });
    let resource_limits = compute_resource_limits(func.workgroup, func.wave);

    Ok(ComputeShader {
        wave: func.wave,
        code,
        exec_size,
        rsrc,
        resource_limits,
        workgroup: func.workgroup,
        user_data: lc.user_data,
        lds_bytes: func.lds_bytes,
        scratch_bytes_per_wave,
        num_sgprs,
        num_vgprs,
    })
}

pub fn emit_vertex(lv: &LoweredVertex, ra: &RegAlloc) -> Result<VertexShader, CompileError> {
    let scratch_bytes_per_wave = lv.func.scratch_bytes_per_wave()?;
    let EmittedCode {
        code,
        exec_size,
        num_sgprs,
        num_vgprs,
    } = emit_raw(&lv.func, ra)?;
    let user_sgprs = lv.user_data.count as u32;
    let rsrc = gs_pgm_rsrc(
        num_vgprs,
        user_sgprs,
        lv.uses_instance_id,
        lv.prim_param.is_some(),
        lv.func.lds_bytes,
        scratch_bytes_per_wave > 0,
        exec_size,
    );
    Ok(VertexShader {
        code,
        exec_size,
        rsrc,
        user_data: lv.user_data,
        inputs: lv.inputs,
        outputs: lv.outputs.clone(),
        prim_param: lv.prim_param,
        subgroup_verts: lv.subgroup_verts,
        scratch_bytes_per_wave,
        num_sgprs,
        num_vgprs,
    })
}

pub fn emit_pixel(lp: &LoweredPixel, ra: &RegAlloc) -> Result<PixelShader, CompileError> {
    let scratch_bytes_per_wave = lp.func.scratch_bytes_per_wave()?;
    let EmittedCode {
        code,
        exec_size,
        num_sgprs,
        num_vgprs,
    } = emit_raw(&lp.func, ra)?;
    let rsrc = ps_pgm_rsrc(
        num_vgprs,
        lp.user_data.count as u32,
        scratch_bytes_per_wave > 0,
        exec_size,
    );
    Ok(PixelShader {
        code,
        exec_size,
        rsrc,
        user_data: lp.user_data,
        spi_ps_input_ena: lp.spi_ps_input_ena,
        inputs: lp.inputs.clone(),
        outputs_written: lp.outputs_written,
        dual_src_written: lp.dual_src_written,
        writes_depth: lp.writes_depth,
        writes_mask: lp.writes_mask,
        z_vgpr: lp.z_vgpr,
        can_discard: lp.can_discard,
        early_fragment_tests: lp.early_fragment_tests,
        writes_memory: lp.writes_memory,
        per_sample: lp.per_sample,
        scratch_bytes_per_wave,
        num_sgprs,
        num_vgprs,
    })
}

struct EmittedCode {
    code: Vec<u32>,
    exec_size: usize,
    num_sgprs: u32,
    num_vgprs: u32,
}

fn emit_raw(func: &Function, ra: &RegAlloc) -> Result<EmittedCode, CompileError> {
    let mut e = Emitter::new(func, ra);
    e.emit_function()?;
    let used_scratch_vgpr = e.used_scratch_vgpr;
    let used_scratch_sgpr = e.used_scratch_sgpr;
    let assembled = |err| CompileError::new(format!("gfx12 assembly failed: {err}"));
    e.asm.settle(func.wave).map_err(assembled)?;
    e.asm.pair_vopd(func.wave).map_err(assembled)?;
    e.asm.delay_alu(func.wave).map_err(assembled)?;
    let (code, exec_size) = e.asm.finish().map_err(assembled)?;

    let num_vgprs = if used_scratch_vgpr {
        ra.num_vgprs.max(ra.scratch_vgpr as u32 + 1)
    } else {
        ra.num_vgprs
    }
    .max(1);
    let num_sgprs = if used_scratch_sgpr {
        ra.num_sgprs.max(ra.scratch_sgpr as u32 + 1)
    } else {
        ra.num_sgprs
    }
    .max(1);
    if num_vgprs > u32::from(MAX_VGPRS) {
        return Err(CompileError::new(format!(
            "gfx12 emit: VGPR count {num_vgprs} exceeds hardware limit {MAX_VGPRS}"
        )));
    }
    if num_sgprs > u32::from(MAX_SGPRS) {
        return Err(CompileError::new(format!(
            "gfx12 emit: SGPR count {num_sgprs} exceeds hardware limit {MAX_SGPRS}"
        )));
    }
    Ok(EmittedCode {
        code,
        exec_size,
        num_sgprs,
        num_vgprs,
    })
}

/// Move each loop header (and its single-entry exit shim) to the bottom of its
/// loop so the body falls into the test and each turn takes one branch.
fn layout(func: &Function) -> Vec<usize> {
    let n = func.blocks.len();
    let succs = |b: usize| func.blocks[b].term.succs().into_iter().map(|s| s.0);
    let mut entries = vec![0usize; n];
    (0..n).flat_map(succs).for_each(|s| entries[s] += 1);
    let mut order: Vec<usize> = (0..n).collect();
    for h in (1..n).rev() {
        let back = |t: &usize| matches!(func.blocks[*t].term, Term::Branch(to) if to.0 == h);
        let Some(last) = (h + 1..n).rev().find(back) else {
            continue;
        };
        let way_out = |b: usize| match func.blocks[b].term {
            Term::Branch(to) => entries[b] == 1 && !(h..=last).contains(&to.0),
            _ => false,
        };
        let stays = |b: usize| (h + 1..=last).contains(&b) && !way_out(b);
        let [a, b] = func.blocks[h].term.succs()[..] else {
            continue;
        };
        let exit = match (stays(a.0), stays(b.0)) {
            (true, false) => b.0,
            (false, true) => a.0,
            _ => continue,
        };
        let (mut body, mut end): (Vec<usize>, Vec<usize>) =
            order[h..=last].iter().partition(|&&b| b != h && b != exit);
        end.sort_by_key(|&b| b != h);
        body.append(&mut end);
        order[h..=last].copy_from_slice(&body);
    }
    order
}

struct Emitter<'a> {
    func: &'a Function,
    ra: &'a RegAlloc,
    asm: Asm,
    labels: Vec<Label>,
    used_scratch_sgpr: bool,
    used_scratch_vgpr: bool,
    inline_consts: Vec<Option<u32>>,
    materialized_consts: Vec<bool>,
    cur_locs: BTreeMap<Val, PhysLoc>,
}

impl<'a> Emitter<'a> {
    fn new(func: &'a Function, ra: &'a RegAlloc) -> Self {
        let mut asm = Asm::new();
        asm.set_data(func.data.clone());
        let labels = (0..func.blocks.len()).map(|_| asm.new_label()).collect();
        let n = func.values.len();
        let mut inline_consts = vec![None; n];
        let mut materialized_consts = vec![false; n];
        for blk in &func.blocks {
            for inst in &blk.insts {
                // 64-bit scalar ops take inline constants only, not 32-bit literals.
                if let (Some(d), Op::Const(c)) = (inst.dst, &inst.op) {
                    let inline = func.info(d).width == 1 || Src::imm_u32(*c).lit().is_none();
                    inline_consts[d.0 as usize] = inline.then_some(*c);
                    materialized_consts[d.0 as usize] = !inline;
                }
            }
        }
        // A constant that feeds a phi, or an operand an instruction reads only
        // from a register, is put in its allocated register.
        let mut materialize = |v: Val| {
            materialized_consts[v.0 as usize] |= inline_consts[v.0 as usize].is_some();
        };
        for blk in &func.blocks {
            for phi in &blk.phis {
                phi.incoming.iter().for_each(|&(_, v)| materialize(v));
            }
            for inst in &blk.insts {
                each_register_operand(&inst.op, &mut materialize);
            }
        }
        Self {
            func,
            ra,
            asm,
            labels,
            used_scratch_sgpr: false,
            used_scratch_vgpr: false,
            inline_consts,
            materialized_consts,
            cur_locs: BTreeMap::new(),
        }
    }

    fn need_dst(dst: Option<Val>, what: &str) -> Result<Val, CompileError> {
        dst.ok_or_else(|| CompileError::new(format!("gfx12 emit: {what} missing destination")))
    }

    fn loc_of(&self, v: Val) -> Result<PhysLoc, CompileError> {
        if let Some(&loc) = self.cur_locs.get(&v) {
            return Ok(loc);
        }
        self.ra.get(v)
    }

    fn src_of(&self, v: Val) -> Result<Src, CompileError> {
        if let Some(c) = self.inline_consts[v.0 as usize] {
            return Ok(Src::imm_u32(c));
        }
        read(self.loc_of(v)?)
    }

    fn rests(&self, v: Val, at: PhysLoc) -> Result<bool, CompileError> {
        Ok(self.inline_consts[v.0 as usize].is_none() && self.loc_of(v)? == at)
    }

    fn lane_src(&self, lane: Lane) -> Result<Src, CompileError> {
        match lane {
            Lane::Imm(l) => {
                if u32::from(l) >= self.func.wave.lanes() {
                    return Err(CompileError::new(format!(
                        "gfx12 emit: row lane {l} out of range for wave of {}",
                        self.func.wave.lanes()
                    )));
                }
                Ok(Src::imm_u32(u32::from(l)))
            }
            Lane::Val(v) => self.src_of(v),
        }
    }

    fn read_lane(&mut self, v: u8, l: Src, dst: Option<Val>) -> Result<(), CompileError> {
        let v = Src::Vgpr(v);
        let sd = self.sdst(dst, "a lane read")?;
        let (op, unread) = (d::Op::VReadlaneB32, Src::Sgpr(0));
        self.asm.vop3(op, sd, [v, l, unread], Vop3Mods::default());
        Ok(())
    }

    fn sgpr(&self, v: Val) -> Result<u8, CompileError> {
        match self.loc_of(v)? {
            PhysLoc::Sgpr(r) => own_sgpr(r),
            other => Err(CompileError::new(format!(
                "gfx12 emit: expected Sgpr for {v:?}, got {other:?}"
            ))),
        }
    }

    fn vgpr(&self, v: Val) -> Result<u8, CompileError> {
        match self.loc_of(v)? {
            PhysLoc::Vgpr(r) => Ok(r),
            other => Err(CompileError::new(format!(
                "gfx12 emit: expected Vgpr for {v:?}, got {other:?}"
            ))),
        }
    }

    fn sdst(&self, dst: Option<Val>, what: &str) -> Result<Dst, CompileError> {
        Ok(Dst::Sgpr(self.sgpr(Self::need_dst(dst, what)?)?))
    }

    fn vdst(&self, dst: Option<Val>, what: &str) -> Result<u8, CompileError> {
        self.vgpr(Self::need_dst(dst, what)?)
    }

    fn sgpr_or_null(&self, v: Option<Val>) -> Result<u8, CompileError> {
        v.map_or(Ok(NULL), |v| self.sgpr(v))
    }

    fn coords(&self, coords: &[Val]) -> Result<[u8; 5], CompileError> {
        let mut at = [0; 5];
        for (at, &c) in at.iter_mut().zip(coords) {
            *at = self.vgpr(c)?;
        }
        Ok(at)
    }

    fn emit_move_into(&mut self, d: Val, src: Src) -> Result<(), CompileError> {
        match self.loc_of(d)? {
            PhysLoc::Sgpr(r) => {
                let w = self.func.info(d).width;
                if src != Src::Sgpr(r) {
                    self.asm
                        .sop1(over(&SOP1, d::Op::SMovB32, w)?, Dst::Sgpr(r), src);
                }
            }
            PhysLoc::Vgpr(r) => {
                if src != Src::Vgpr(r) {
                    self.emit_v_mov(r, src);
                }
            }
            PhysLoc::Scc => {
                return Err(CompileError::new("gfx12 emit: a move cannot target Scc"));
            }
        }
        Ok(())
    }

    fn scratch_vgpr(&mut self) -> u8 {
        self.used_scratch_vgpr = true;
        self.ra.scratch_vgpr
    }

    fn emit_v_mov(&mut self, vdst: u8, src: Src) {
        self.asm.vop1(d::Op::VMovB32, vdst, src);
    }

    fn emit_s_mov(&mut self, dst: Dst, src: Src) {
        self.asm.sop1(d::Op::SMovB32, dst, src);
    }

    fn on_lanes(&self, twins: &[Twin], op: d::Op) -> Result<d::Op, CompileError> {
        over(twins, op, self.func.wave.mask_dwords())
    }

    /// A scalar instruction takes one literal: a second, distinct one goes
    /// through the scratch sgpr first.
    fn one_literal(&mut self, a: Src, b: Src) -> Src {
        match (a.lit(), b.lit()) {
            (Some(x), Some(y)) if x != y => {
                self.used_scratch_sgpr = true;
                let scratch = self.ra.scratch_sgpr;
                self.emit_s_mov(Dst::Sgpr(scratch), b);
                Src::Sgpr(scratch)
            }
            _ => b,
        }
    }

    fn emit_sop2(&mut self, op: d::Op, dst: Dst, a: Src, b: Src) {
        let b = self.one_literal(a, b);
        self.asm.sop2(op, dst, a, b);
    }

    fn emit_sopc(&mut self, op: d::Op, a: Src, b: Src) {
        let b = self.one_literal(a, b);
        self.asm.sopc(op, a, b);
    }

    fn emit_valu_bin(&mut self, vop2_op: d::Op, vdst: u8, a: Src, b: Src, commutative: bool) {
        if let Some(vb) = b.vgpr_index() {
            self.asm.vop2(vop2_op, vdst, a, vb);
        } else if commutative && let Some(va) = a.vgpr_index() {
            self.asm.vop2(vop2_op, vdst, b, va);
        } else {
            self.emit_vop3(vop2_op, vdst, a, b, Src::imm_u32(0), Vop3Mods::default());
        }
    }

    /// Emit VOP3 ensuring GFX12 constant-bus legality (at most 2 distinct SGPRs
    /// and at most 1 literal). An operand that breaks it is moved to the
    /// scratch vgpr. Only three distinct literals need a second move, and
    /// that one goes to the scratch sgpr, which the bus then has room for.
    /// The third operand may be a lane mask (`v_cndmask_b32`), which must stay
    /// scalar, so it takes its place on the bus first.
    fn emit_vop3(&mut self, vop3_op: d::Op, dst: u8, a: Src, b: Src, c: Src, mods: Vop3Mods) {
        let [a, b, c] = self.valu_sources([a, b, c]);
        self.asm.vop3(vop3_op, Dst::Vgpr(dst), [a, b, c], mods);
    }

    fn valu_sources(&mut self, [mut a, mut b, mut c]: [Src; 3]) -> [Src; 3] {
        let is_const_bus = |s: Src| match s {
            Src::Sgpr(r) => !matches!(r, NULL | M0 | EXEC_HI),
            Src::Lit(_) => true,
            Src::Vgpr(_) | Src::Inline(_) | Src::Scc => false,
        };
        let mut bus_count = 0;
        let mut lit_val: Option<u32> = None;
        let mut moved = false;
        for s in [&mut c, &mut a, &mut b] {
            let other_lit = s.lit().is_some_and(|lv| *lit_val.get_or_insert(lv) != lv);
            let over = other_lit || is_const_bus(*s) && bus_count == 2;
            if over && !moved {
                moved = true;
                let sv = self.scratch_vgpr();
                self.emit_v_mov(sv, *s);
                *s = Src::Vgpr(sv);
            } else if over {
                self.used_scratch_sgpr = true;
                let ss = self.ra.scratch_sgpr;
                self.emit_s_mov(Dst::Sgpr(ss), *s);
                *s = Src::Sgpr(ss);
            }
            bus_count += is_const_bus(*s) as u32;
        }
        [a, b, c]
    }

    /// Put each output in the vgpr the tail expects, registers as one
    /// parallel copy and constants after, then jump to `pc`.
    fn emit_tail_jump(&mut self, pc: Val, outputs: &[(u8, Val)]) -> Result<(), CompileError> {
        let mut reg_moves: Vec<regalloc::ParallelMove<PhysLoc, u8>> = Vec::new();
        let mut const_moves: Vec<(u8, u32)> = Vec::new();
        for &(dst_v, val) in outputs {
            if let Some(c) = self.inline_consts[val.0 as usize] {
                const_moves.push((dst_v, c));
                continue;
            }
            let src_loc = self.loc_of(val)?;
            let dst_loc = PhysLoc::Vgpr(dst_v);
            if src_loc != dst_loc {
                reg_moves.push(regalloc::ParallelMove {
                    dst: dst_loc,
                    src: src_loc,
                    payload: 1,
                });
            }
        }
        let ordered = regalloc::order_parallel_copies(
            reg_moves,
            self.ra.scratch_sgpr,
            self.ra.scratch_vgpr,
            &mut self.used_scratch_sgpr,
            &mut self.used_scratch_vgpr,
        )?;
        self.emit_copy_list(&ordered)?;
        for (dst_v, c) in const_moves {
            self.emit_v_mov(dst_v, Src::imm_u32(c));
        }
        let pc_sgpr = self.sgpr(pc)?;
        self.asm
            .sop1(d::Op::SSetpcB64, Dst::Sgpr(0), Src::Sgpr(pc_sgpr));
        Ok(())
    }

    fn emit_function(&mut self) -> Result<(), CompileError> {
        let order = layout(self.func);
        for (at, &bi) in order.iter().enumerate() {
            self.asm.bind(self.labels[bi]);
            let blk = &self.func.blocks[bi];
            let cur = BlockId(bi);
            self.cur_locs = self.ra.block_entry(cur);
            for (ii, inst) in blk.insts.iter().enumerate() {
                if let Some(reloc) = self.ra.inst_relocs.get(&(cur, ii)) {
                    let copies = reloc.copies.clone();
                    self.emit_copy_list(&copies)?;
                    for &(v, l) in &reloc.moves {
                        self.cur_locs.insert(v, l);
                    }
                }
                self.emit_inst(inst.dst, &inst.op)?;
            }

            self.emit_logical_copies(cur)?;
            let next_fallthrough = order.get(at + 1).map(|&b| BlockId(b));

            match &blk.term {
                Term::EndPgm => {
                    self.asm.sopp(d::Op::SEndpgm, 0);
                }
                Term::TailJump { pc, outputs } => self.emit_tail_jump(*pc, outputs)?,
                Term::Branch(target) => {
                    let target = *target;
                    self.emit_edge_copies(cur, target)?;
                    if next_fallthrough != Some(target) {
                        self.asm.sopp_branch(d::Op::SBranch, self.labels[target.0]);
                    }
                }
                Term::CondBranchScc {
                    if_true, if_false, ..
                } => self.emit_cond_branch(
                    cur,
                    next_fallthrough,
                    (d::Op::SCbranchScc1, *if_true),
                    (d::Op::SCbranchScc0, *if_false),
                )?,
                Term::CondBranchExecZ {
                    if_zero,
                    if_nonzero,
                } => self.emit_cond_branch(
                    cur,
                    next_fallthrough,
                    (d::Op::SCbranchExecz, *if_zero),
                    (d::Op::SCbranchExecnz, *if_nonzero),
                )?,
            }
        }
        Ok(())
    }

    /// A two-way branch: `a` and `b` each name the conditional branch that
    /// goes its way and its block. With nothing to copy on either edge one
    /// branch is enough when the other block is next. Copies go between the
    /// test and the jump, on a path of their own, so they cannot disturb
    /// what the branch tests.
    fn emit_cond_branch(
        &mut self,
        cur: BlockId,
        next: Option<BlockId>,
        a: (d::Op, BlockId),
        b: (d::Op, BlockId),
    ) -> Result<(), CompileError> {
        let copies_a = self.ra.edge_copies.get(&(cur, a.1)).cloned();
        let copies_b = self.ra.edge_copies.get(&(cur, b.1)).cloned();
        let (label_a, label_b) = (self.labels[a.1.0], self.labels[b.1.0]);
        if copies_a.is_none() && copies_b.is_none() {
            if next == Some(b.1) {
                self.asm.sopp_branch(a.0, label_a);
            } else if next == Some(a.1) {
                self.asm.sopp_branch(b.0, label_b);
            } else {
                self.asm.sopp_branch(a.0, label_a);
                self.asm.sopp_branch(d::Op::SBranch, label_b);
            }
            return Ok(());
        }
        let on_b = self.asm.new_label();
        self.asm.sopp_branch(b.0, on_b);
        if let Some(cs) = copies_a {
            self.emit_copy_list(&cs)?;
        }
        self.asm.sopp_branch(d::Op::SBranch, label_a);
        self.asm.bind(on_b);
        if let Some(cs) = copies_b {
            self.emit_copy_list(&cs)?;
        }
        if next != Some(b.1) {
            self.asm.sopp_branch(d::Op::SBranch, label_b);
        }
        Ok(())
    }

    /// Copies for phis that `from` reaches only logically: the lanes of that
    /// edge are exec at the end of `from`, so they go before its terminator.
    fn emit_logical_copies(&mut self, from: BlockId) -> Result<(), CompileError> {
        let succs = self.func.blocks[from.0].term.succs();
        let mut targets: Vec<BlockId> = self
            .ra
            .edge_copies
            .keys()
            .filter(|(f, t)| *f == from && !succs.contains(t))
            .map(|&(_, t)| t)
            .collect();
        targets.sort();
        for t in targets {
            self.emit_edge_copies(from, t)?;
        }
        Ok(())
    }

    fn emit_edge_copies(&mut self, from: BlockId, to: BlockId) -> Result<(), CompileError> {
        if let Some(copies) = self.ra.edge_copies.get(&(from, to)).cloned() {
            self.emit_copy_list(&copies)?;
        }
        Ok(())
    }

    fn emit_copy_list(&mut self, copies: &[EdgeCopy]) -> Result<(), CompileError> {
        for &c in copies {
            for k in 0..c.width {
                match (c.dst, c.src) {
                    (PhysLoc::Sgpr(d), PhysLoc::Sgpr(s)) => {
                        self.emit_s_mov(Dst::Sgpr(d + k), Src::Sgpr(s + k));
                    }
                    (PhysLoc::Vgpr(d), PhysLoc::Vgpr(s)) => {
                        self.emit_v_mov(d + k, Src::Vgpr(s + k));
                    }
                    (PhysLoc::Vgpr(d), PhysLoc::Sgpr(s)) => {
                        self.emit_v_mov(d + k, Src::Sgpr(s + k));
                    }
                    other => {
                        return Err(CompileError::new(format!(
                            "gfx12 emit: illegal edge copy {other:?}"
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    fn emit_inst(&mut self, dst: Option<Val>, op: &Op) -> Result<(), CompileError> {
        match *op {
            Op::UserSgpr { .. }
            | Op::SysSgpr(_)
            | Op::SysVgpr(_)
            | Op::LocalIdPacked
            | Op::Undef => {}
            Op::LaneId => {
                let vd = self.vdst(dst, "LaneId")?;
                let (all, zero) = (Src::imm_u32(!0), Src::imm_u32(0));
                let mods = Vop3Mods::default();
                self.emit_vop3(d::Op::VMbcntLoU32B32, vd, all, zero, zero, mods);
                if self.func.wave == WaveSize::W64 {
                    let low = Src::Vgpr(vd);
                    self.emit_vop3(d::Op::VMbcntHiU32B32, vd, all, low, zero, mods);
                }
            }
            Op::Const(c) => {
                let d = Self::need_dst(dst, "Const")?;
                if !self.materialized_consts[d.0 as usize] {
                    return Ok(());
                }
                match self.loc_of(d)? {
                    PhysLoc::Sgpr(r) => {
                        let w = self.func.info(d).width;
                        self.emit_s_mov(Dst::Sgpr(r), Src::imm_u32(c));
                        if w == 2 {
                            let sign = Src::imm_u32((c as i32 >> 31) as u32);
                            self.emit_s_mov(Dst::Sgpr(r + 1), sign);
                        }
                    }
                    PhysLoc::Vgpr(r) => {
                        self.emit_v_mov(r, Src::imm_u32(c));
                    }
                    PhysLoc::Scc => {}
                }
            }
            Op::DataAddr => {
                let v = Self::need_dst(dst, "DataAddr")?;
                let PhysLoc::Sgpr(r) = self.loc_of(v)? else {
                    return Err(CompileError::new("DataAddr outside scalar registers"));
                };
                // s_getpc_b64 gives 48 bits, which GFX12 leaves unextended.
                let from = self.asm.getpc(r);
                let hi = Src::Sgpr(r + 1);
                self.asm.sop1(d::Op::SSextI32I16, Dst::Sgpr(r + 1), hi);
                self.asm.add_data_offset(r, from);
                self.emit_sop2(d::Op::SAddCoCiU32, Dst::Sgpr(r + 1), hi, Src::Inline(0x80));
            }
            Op::WorkgroupId(axis) => {
                // GFX12: workgroup IDs arrive in read-only trap-temp registers:
                // X = ttmp9[31:0], Y = ttmp7[15:0], Z = ttmp7[31:16].
                let sd = self.sdst(dst, "WorkgroupId")?;
                match axis {
                    0 => self.emit_s_mov(sd, Src::Sgpr(TTMP0 + 9)),
                    1 => self.emit_sop2(
                        d::Op::SBfeU32,
                        sd,
                        Src::Sgpr(TTMP0 + 7),
                        Src::Lit(0x0010_0000),
                    ),
                    2 => self.emit_sop2(
                        d::Op::SBfeU32,
                        sd,
                        Src::Sgpr(TTMP0 + 7),
                        Src::Lit(0x0010_0010),
                    ),
                    other => {
                        return Err(CompileError::new(format!(
                            "gfx12 emit: invalid WorkgroupId axis {other}"
                        )));
                    }
                }
            }
            Op::Copy(s) => {
                let d = Self::need_dst(dst, "Copy")?;
                if !self.rests(s, self.loc_of(d)?)? {
                    let src = self.src_of(s)?;
                    self.emit_move_into(d, src)?;
                }
            }
            Op::ReadFirstLane(s) => {
                let v = self.vgpr(s)?;
                let sd = self.sdst(dst, "ReadFirstLane")?;
                self.asm.v_readfirstlane(sd, v);
            }
            Op::ReadLane { src, lane } => {
                let (v, l) = (self.vgpr(src)?, self.src_of(lane)?);
                self.read_lane(v, l, dst)?;
            }
            Op::RowLoad { row, lane } => {
                let l = self.lane_src(lane)?;
                self.read_lane(self.ra.row_vgpr(row), l, dst)?;
            }
            Op::RowStore { row, lane, data } => {
                let (x, l) = (self.src_of(data)?, self.lane_src(lane)?);
                let (op, unread) = (d::Op::VWritelaneB32, Src::Sgpr(0));
                let mods = Vop3Mods::default();
                self.asm
                    .vop3(op, Dst::Vgpr(self.ra.row_vgpr(row)), [x, l, unread], mods);
            }
            Op::Combine(ref elems) => {
                // The elements move into `base + i` in parallel: one may sit where
                // another has to go (`Combine([v1, v2, v3, v4])` into `v[4:7]` is a shift).
                let d = Self::need_dst(dst, "Combine")?;
                let (base, vector) = match self.loc_of(d)? {
                    PhysLoc::Vgpr(base) => (base, true),
                    PhysLoc::Sgpr(base) => (base, false),
                    PhysLoc::Scc => {
                        return Err(CompileError::new("gfx12 emit: Combine cannot target Scc"));
                    }
                };
                let reg = |r| if vector { Src::Vgpr(r) } else { Src::Sgpr(r) };
                let at = |r| {
                    if vector {
                        PhysLoc::Vgpr(r)
                    } else {
                        PhysLoc::Sgpr(r)
                    }
                };
                let mut moves = Vec::new();
                for (r, &ev) in (base..).zip(elems) {
                    if self.rests(ev, at(r))? {
                        continue;
                    }
                    moves.push(regalloc::ParallelMove {
                        dst: reg(r),
                        src: self.src_of(ev)?,
                        payload: (),
                    });
                }
                let (scratch, used) = if vector {
                    (self.ra.scratch_vgpr, &mut self.used_scratch_vgpr)
                } else {
                    (self.ra.scratch_sgpr, &mut self.used_scratch_sgpr)
                };
                let ordered = regalloc::order_parallel_moves(moves, |_, _| {
                    *used = true;
                    Ok(reg(scratch))
                })?;
                for regalloc::ParallelMove {
                    dst: to, src: from, ..
                } in ordered
                {
                    match to {
                        Src::Vgpr(r) => self.emit_v_mov(r, from),
                        Src::Sgpr(r) => self.emit_s_mov(Dst::Sgpr(r), from),
                        _ => return Err(CompileError::new("gfx12 emit: move into a constant")),
                    }
                }
            }
            Op::Extract(tup, idx) => {
                let d = Self::need_dst(dst, "Extract")?;
                let part = self.loc_of(tup)?.above(idx);
                if self.loc_of(d)? != part {
                    let src = read(part)?;
                    self.emit_move_into(d, src)?;
                }
            }

            Op::Un(op, a) => {
                let sa = self.src_of(a)?;
                let d = Self::need_dst(dst, "Un")?;
                if self.func.info(d).bank == Bank::Vgpr {
                    let vd = self.vgpr(d)?;
                    let zero = Src::imm_u32(0);
                    let vop1 = match op {
                        _ if self.func.info(d).width == 2 => match op {
                            UnOp::Floor => d::Op::VFloorF64,
                            UnOp::Ceil => d::Op::VCeilF64,
                            UnOp::Trunc => d::Op::VTruncF64,
                            UnOp::Rndne => d::Op::VRndneF64,
                            UnOp::FrexpMant => d::Op::VFrexpMantF64,
                            UnOp::CvtF64I32 => d::Op::VCvtF64I32,
                            UnOp::CvtF64U32 => d::Op::VCvtF64U32,
                            UnOp::CvtF64F32 => d::Op::VCvtF64F32,
                            _ => return Err(no_form("double", op)),
                        },
                        UnOp::Neg => {
                            self.emit_valu_bin(d::Op::VSubNcU32, vd, zero, sa, false);
                            return Ok(());
                        }
                        UnOp::Abs => {
                            let sv = self.scratch_vgpr();
                            self.emit_valu_bin(d::Op::VSubNcU32, sv, zero, sa, false);
                            self.emit_valu_bin(d::Op::VMaxI32, vd, sa, Src::Vgpr(sv), true);
                            return Ok(());
                        }
                        UnOp::NegF => {
                            self.emit_valu_bin(d::Op::VXorB32, vd, Src::Lit(0x8000_0000), sa, true);
                            return Ok(());
                        }
                        UnOp::AbsF => {
                            self.emit_valu_bin(d::Op::VAndB32, vd, Src::Lit(0x7fff_ffff), sa, true);
                            return Ok(());
                        }
                        // The half-precision side is the low half of its
                        // register, which only the VOP3 form names for all
                        // 256 VGPRs; a constant there would read as f16, so
                        // one comes in through a VGPR.
                        UnOp::CvtF16F32 => {
                            let op = d::Op::VCvtF16F32;
                            self.emit_vop3(op, vd, sa, zero, zero, Vop3Mods::default());
                            return Ok(());
                        }
                        UnOp::CvtF32F16 | UnOp::CvtF32Fp8 | UnOp::CvtF32Bf8 => {
                            let mut sa = sa;
                            if !matches!(sa, Src::Vgpr(_) | Src::Sgpr(_)) {
                                let sv = self.scratch_vgpr();
                                self.emit_v_mov(sv, sa);
                                sa = Src::Vgpr(sv);
                            }
                            let base = match op {
                                UnOp::CvtF32F16 => d::Op::VCvtF32F16,
                                UnOp::CvtF32Fp8 => d::Op::VCvtF32Fp8,
                                _ => d::Op::VCvtF32Bf8,
                            };
                            let op = base;
                            self.emit_vop3(op, vd, sa, zero, zero, Vop3Mods::default());
                            return Ok(());
                        }
                        UnOp::CvtFp8F32 | UnOp::CvtBf8F32 => {
                            let hw = match op {
                                UnOp::CvtFp8F32 => d::Op::VCvtPkFp8F32,
                                _ => d::Op::VCvtPkBf8F32,
                            };
                            self.emit_vop3(hw, vd, sa, sa, zero, Vop3Mods::default());
                            return Ok(());
                        }
                        UnOp::BitCount => {
                            self.emit_vop3(
                                d::Op::VBcntU32B32,
                                vd,
                                sa,
                                Src::Inline(0x80),
                                Src::Inline(0x80),
                                Vop3Mods::default(),
                            );
                            return Ok(());
                        }
                        UnOp::BitReverse => d::Op::VBfrevB32,
                        UnOp::Ctz => d::Op::VCtzI32B32,
                        UnOp::Clz => d::Op::VClzI32U32,
                        UnOp::Not => d::Op::VNotB32,
                        UnOp::Rcp => d::Op::VRcpF32,
                        UnOp::Rsq => d::Op::VRsqF32,
                        UnOp::Sqrt => d::Op::VSqrtF32,
                        UnOp::Exp2 => d::Op::VExpF32,
                        UnOp::Log2 => d::Op::VLogF32,
                        UnOp::Sin => d::Op::VSinF32,
                        UnOp::Cos => d::Op::VCosF32,
                        UnOp::Floor => d::Op::VFloorF32,
                        UnOp::Ceil => d::Op::VCeilF32,
                        UnOp::Trunc => d::Op::VTruncF32,
                        UnOp::Rndne => d::Op::VRndneF32,
                        UnOp::FrexpMant => d::Op::VFrexpMantF32,
                        UnOp::FrexpExp if self.func.info(a).width == 2 => d::Op::VFrexpExpI32F64,
                        UnOp::FrexpExp => d::Op::VFrexpExpI32F32,
                        UnOp::CvtF32I32 => d::Op::VCvtF32I32,
                        UnOp::CvtF32U32 => d::Op::VCvtF32U32,
                        UnOp::CvtF32Ubyte(k) => match k {
                            0 => d::Op::VCvtF32Ubyte0,
                            1 => d::Op::VCvtF32Ubyte1,
                            2 => d::Op::VCvtF32Ubyte2,
                            _ => d::Op::VCvtF32Ubyte3,
                        },
                        UnOp::CvtI32F32 => d::Op::VCvtI32F32,
                        UnOp::CvtU32F32 => d::Op::VCvtU32F32,
                        UnOp::CvtI32F64 => d::Op::VCvtI32F64,
                        UnOp::CvtU32F64 => d::Op::VCvtU32F64,
                        UnOp::CvtF32F64 => d::Op::VCvtF32F64,
                        UnOp::CvtF64I32 | UnOp::CvtF64U32 | UnOp::CvtF64F32 => {
                            return Err(no_form("single", op));
                        }
                    };
                    self.asm.vop1(vop1, vd, sa);
                } else {
                    let sd = Dst::Sgpr(self.sgpr(d)?);
                    let sop1 = match op {
                        UnOp::Not => d::Op::SNotB32,
                        UnOp::Ctz => d::Op::SCtzI32B32,
                        UnOp::Clz => d::Op::SClzI32U32,
                        UnOp::BitCount => d::Op::SBcnt1I32B32,
                        UnOp::BitReverse => d::Op::SBrevB32,
                        UnOp::Neg if self.func.info(a).width == 1 => {
                            self.emit_sop2(d::Op::SSubCoI32, sd, Src::imm_u32(0), sa);
                            return Ok(());
                        }
                        _ => return Err(no_form("scalar", op)),
                    };
                    self.asm
                        .sop1(over(&SOP1, sop1, self.func.info(a).width)?, sd, sa);
                }
            }
            Op::Bin(op, a, b) => {
                let (sa, sb) = (self.src_of(a)?, self.src_of(b)?);
                let d = Self::need_dst(dst, "Bin")?;
                if self.func.info(d).bank == Bank::Vgpr {
                    let vd = self.vgpr(d)?;
                    let zero = Src::imm_u32(0);
                    let mods = Vop3Mods::default();
                    match op {
                        _ if self.func.info(d).width == 2 => match op {
                            BinOp::AddF => self.emit_valu_bin(d::Op::VAddF64, vd, sa, sb, true),
                            BinOp::SubF => {
                                let op = d::Op::VAddF64;
                                let neg = [false, true, false];
                                self.emit_vop3(op, vd, sa, sb, zero, Vop3Mods { neg, ..mods });
                            }
                            BinOp::MulF => self.emit_valu_bin(d::Op::VMulF64, vd, sa, sb, true),
                            BinOp::MinF => self.emit_valu_bin(d::Op::VMinNumF64, vd, sa, sb, true),
                            BinOp::MaxF => self.emit_valu_bin(d::Op::VMaxNumF64, vd, sa, sb, true),
                            BinOp::Ldexp => {
                                self.emit_vop3(d::Op::VLdexpF64, vd, sa, sb, zero, mods)
                            }
                            _ => return Err(no_form("double", op)),
                        },
                        BinOp::Add => self.emit_valu_bin(d::Op::VAddNcU32, vd, sa, sb, true),
                        BinOp::Sub => {
                            self.emit_v_sub(d::Op::VSubNcU32, d::Op::VSubrevNcU32, vd, sa, sb)
                        }
                        BinOp::Mul => self.emit_vop3(d::Op::VMulLoU32, vd, sa, sb, zero, mods),
                        BinOp::MulU24 => self.emit_valu_bin(d::Op::VMulU32U24, vd, sa, sb, true),
                        BinOp::MulHiU => self.emit_vop3(d::Op::VMulHiU32, vd, sa, sb, zero, mods),
                        BinOp::MulHiI => self.emit_vop3(d::Op::VMulHiI32, vd, sa, sb, zero, mods),
                        BinOp::Ldexp => self.emit_vop3(d::Op::VLdexpF32, vd, sa, sb, zero, mods),
                        BinOp::And => self.emit_valu_bin(d::Op::VAndB32, vd, sa, sb, true),
                        BinOp::Or => self.emit_valu_bin(d::Op::VOrB32, vd, sa, sb, true),
                        BinOp::Xor => self.emit_valu_bin(d::Op::VXorB32, vd, sa, sb, true),
                        // The vector shifts take the shift first, the value second.
                        BinOp::Shl => self.emit_valu_bin(d::Op::VLshlrevB32, vd, sb, sa, false),
                        BinOp::Lshr => self.emit_valu_bin(d::Op::VLshrrevB32, vd, sb, sa, false),
                        BinOp::Ashr => self.emit_valu_bin(d::Op::VAshrrevI32, vd, sb, sa, false),
                        BinOp::MinI => self.emit_valu_bin(d::Op::VMinI32, vd, sa, sb, true),
                        BinOp::MaxI => self.emit_valu_bin(d::Op::VMaxI32, vd, sa, sb, true),
                        BinOp::MinU => self.emit_valu_bin(d::Op::VMinU32, vd, sa, sb, true),
                        BinOp::MaxU => self.emit_valu_bin(d::Op::VMaxU32, vd, sa, sb, true),
                        BinOp::AddF => self.emit_valu_bin(d::Op::VAddF32, vd, sa, sb, true),
                        BinOp::SubF => {
                            self.emit_v_sub(d::Op::VSubF32, d::Op::VSubrevF32, vd, sa, sb)
                        }
                        BinOp::MulF => self.emit_valu_bin(d::Op::VMulF32, vd, sa, sb, true),
                        BinOp::MinF => self.emit_valu_bin(d::Op::VMinNumF32, vd, sa, sb, true),
                        BinOp::MaxF => self.emit_valu_bin(d::Op::VMaxNumF32, vd, sa, sb, true),
                        BinOp::AndN2 => return Err(no_form("vector", op)),
                    }
                } else {
                    let sd = Dst::Sgpr(self.sgpr(d)?);
                    let sop2 = match op {
                        BinOp::Add => d::Op::SAddCoU32,
                        BinOp::Sub => d::Op::SSubCoU32,
                        BinOp::Mul | BinOp::MulU24 => d::Op::SMulI32,
                        BinOp::MulHiU => d::Op::SMulHiU32,
                        BinOp::MulHiI => d::Op::SMulHiI32,
                        BinOp::And => d::Op::SAndB32,
                        BinOp::Or => d::Op::SOrB32,
                        BinOp::Xor => d::Op::SXorB32,
                        BinOp::AndN2 => d::Op::SAndNot1B32,
                        BinOp::Shl => d::Op::SLshlB32,
                        BinOp::Lshr => d::Op::SLshrB32,
                        BinOp::Ashr => d::Op::SAshrI32,
                        BinOp::MinI => d::Op::SMinI32,
                        BinOp::MaxI => d::Op::SMaxI32,
                        BinOp::MinU => d::Op::SMinU32,
                        BinOp::MaxU => d::Op::SMaxU32,
                        _ => return Err(no_form("scalar", op)),
                    };
                    self.emit_sop2(over(&SOP2, sop2, self.func.info(d).width)?, sd, sa, sb);
                }
            }
            Op::AddU64(a, b) => {
                let d = Self::need_dst(dst, "AddU64")?;
                let x = self.src_of(a[0])?;
                let y = self.src_of(b[0])?;
                let h = self.src_of(a[1])?;
                let g = self.src_of(b[1])?;
                if self.func.info(d).bank == Bank::Vgpr {
                    let vd = self.vgpr(d)?;
                    // The high add reads its sources after the low sum lands.
                    let clash = [h, g].contains(&Src::Vgpr(vd));
                    let lo = if clash { self.scratch_vgpr() } else { vd };
                    let low = self.valu_sources([x, y, Src::imm_u32(0)]);
                    self.asm.vop3_sdst(d::Op::VAddCoU32, lo, Dst::VCC, low);
                    let ci = d::Op::VAddCoCiU32;
                    let in_vgpr = |a: Src, b: Src| Some((a, b.vgpr_index()?));
                    if let Some((s0, v1)) = in_vgpr(h, g).or(in_vgpr(g, h)) {
                        self.asm.vop2(ci, vd + 1, s0, v1);
                    } else {
                        let srcs = self.valu_sources([h, g, Src::VCC]);
                        self.asm.vop3_sdst(ci, vd + 1, Dst::VCC, srcs);
                    }
                    if clash {
                        self.emit_v_mov(vd, Src::Vgpr(lo));
                    }
                } else {
                    let sd = self.sgpr(d)?;
                    let clash = [h, g].contains(&Src::Sgpr(sd));
                    let lo = if clash { self.ra.scratch_sgpr } else { sd };
                    self.used_scratch_sgpr |= clash;
                    self.emit_sop2(d::Op::SAddCoU32, Dst::Sgpr(lo), x, y);
                    self.emit_sop2(d::Op::SAddCoCiU32, Dst::Sgpr(sd + 1), h, g);
                    if clash {
                        self.emit_s_mov(Dst::Sgpr(sd), Src::Sgpr(lo));
                    }
                }
            }
            Op::BfeU32 { src, offset, width } | Op::BfeI32 { src, offset, width } => {
                let signed = matches!(op, Op::BfeI32 { .. });
                let sa = self.src_of(src)?;
                let d = Self::need_dst(dst, "Bfe")?;
                if self.func.info(d).bank == Bank::Vgpr {
                    let vd = self.vgpr(d)?;
                    let vop3 = if signed {
                        d::Op::VBfeI32
                    } else {
                        d::Op::VBfeU32
                    };
                    let (off, len) = (Src::imm_u32(offset as u32), Src::imm_u32(width as u32));
                    self.emit_vop3(vop3, vd, sa, off, len, Vop3Mods::default());
                } else {
                    let sd = Dst::Sgpr(self.sgpr(d)?);
                    let sop2 = if signed {
                        d::Op::SBfeI32
                    } else {
                        d::Op::SBfeU32
                    };
                    let imm = (offset as u32) | ((width as u32) << 16);
                    self.emit_sop2(sop2, sd, sa, Src::imm_u32(imm));
                }
            }
            Op::VLshlAddU32 { a, shift, b } => {
                let (sa, sb) = (self.src_of(a)?, self.src_of(b)?);
                let vd = self.vdst(dst, "VLshlAddU32")?;
                self.emit_vop3(
                    d::Op::VLshlAddU32,
                    vd,
                    sa,
                    Src::imm_u32(shift as u32),
                    sb,
                    Vop3Mods::default(),
                );
            }
            Op::VTern(op, a, b, c) => {
                let sa = self.src_of(a)?;
                let sb = self.src_of(b)?;
                let sc = self.src_of(c)?;
                let vd = self.vdst(dst, "VTern")?;
                let hw = match op {
                    crate::ir::TernOp::Add3 => d::Op::VAdd3U32,
                    crate::ir::TernOp::Or3 => d::Op::VOr3B32,
                    crate::ir::TernOp::AndOr => d::Op::VAndOrB32,
                    crate::ir::TernOp::LshlOr => d::Op::VLshlOrB32,
                    crate::ir::TernOp::AddLshl => d::Op::VAddLshlU32,
                    crate::ir::TernOp::MadU24 => d::Op::VMadU32U24,
                };
                self.emit_vop3(hw, vd, sa, sb, sc, Vop3Mods::default());
            }
            Op::Dot4 { a, b, acc, signed } => {
                let src = [self.src_of(a)?, self.src_of(b)?, self.src_of(acc)?];
                let vd = self.vdst(dst, "Dot4")?;
                let src = self.valu_sources(src);
                let mods = Vop3pMods {
                    neg_lo: [signed[0], signed[1], false],
                    ..Vop3pMods::default()
                };
                self.asm.vop3p(d::Op::VDot4I32Iu8, vd, src, mods);
            }
            Op::Wmma { a, b, acc, of } => {
                let va = self.vgpr(a)?;
                let vb = self.vgpr(b)?;
                let vc = self.vgpr(acc)?;
                let vd = self.vdst(dst, "Wmma")?;
                let src = [va, vb, vc].map(Src::Vgpr);
                let (op, neg_lo) = match of {
                    Factors::Halves => (d::Op::VWmmaF3216x16x16F16, [false; 3]),
                    Factors::Bytes { signed: [a, b] } => {
                        (d::Op::VWmmaI3216x16x16Iu8, [a, b, false])
                    }
                    Factors::Fp8 {
                        bf8: [false, false],
                    } => (d::Op::VWmmaF3216x16x16Fp8Fp8, [false; 3]),
                    Factors::Fp8 { bf8: [false, true] } => {
                        (d::Op::VWmmaF3216x16x16Fp8Bf8, [false; 3])
                    }
                    Factors::Fp8 { bf8: [true, false] } => {
                        (d::Op::VWmmaF3216x16x16Bf8Fp8, [false; 3])
                    }
                    Factors::Fp8 { bf8: [true, true] } => {
                        (d::Op::VWmmaF3216x16x16Bf8Bf8, [false; 3])
                    }
                };
                let mods = Vop3pMods {
                    neg_lo,
                    ..Vop3pMods::default()
                };
                self.asm.vop3p(op, vd, src, mods);
            }
            Op::VFma(a, b, c) => {
                let sa = self.src_of(a)?;
                let sb = self.src_of(b)?;
                let sc = self.src_of(c)?;
                let d = Self::need_dst(dst, "VFma")?;
                let vd = self.vgpr(d)?;
                if self.func.info(d).width == 2 {
                    self.emit_vop3(d::Op::VFmaF64, vd, sa, sb, sc, Vop3Mods::default());
                } else if sc.vgpr_index() == Some(vd)
                    && (sb.vgpr_index().is_some() || sa.vgpr_index().is_some())
                {
                    self.emit_valu_bin(d::Op::VFmacF32, vd, sa, sb, true);
                } else {
                    self.emit_vop3(d::Op::VFmaF32, vd, sa, sb, sc, Vop3Mods::default());
                }
            }
            Op::VFmaMix { src, f16, hi } => {
                let srcs = [
                    self.src_of(src[0])?,
                    self.src_of(src[1])?,
                    self.src_of(src[2])?,
                ];
                let vd = self.vdst(dst, "VFmaMix")?;
                let srcs = self.valu_sources(srcs);
                let bit = |m: u8, k: u8| m >> k & 1 != 0;
                let mods = Vop3pMods {
                    op_sel: [bit(hi, 0), bit(hi, 1), bit(hi, 2)],
                    op_sel_hi: [bit(f16, 0), bit(f16, 1), bit(f16, 2)],
                    ..Vop3pMods::default()
                };
                self.asm.vop3p(d::Op::VFmaMixF32, vd, srcs, mods);
            }
            Op::Cmp(cmp, a, b) => {
                let (sa, sb) = (self.src_of(a)?, self.src_of(b)?);
                let d = Self::need_dst(dst, "Cmp")?;
                if self.func.info(d).bank == Bank::Scc {
                    let sopc_op = match cmp {
                        CmpOp::EqI32 => d::Op::SCmpEqI32,
                        CmpOp::NeI32 => d::Op::SCmpLgI32,
                        CmpOp::LtI32 => d::Op::SCmpLtI32,
                        CmpOp::LeI32 => d::Op::SCmpLeI32,
                        CmpOp::GtI32 => d::Op::SCmpGtI32,
                        CmpOp::GeI32 => d::Op::SCmpGeI32,
                        CmpOp::EqU32 => d::Op::SCmpEqU32,
                        CmpOp::NeU32 => d::Op::SCmpLgU32,
                        CmpOp::LtU32 => d::Op::SCmpLtU32,
                        CmpOp::LeU32 => d::Op::SCmpLeU32,
                        CmpOp::GtU32 => d::Op::SCmpGtU32,
                        CmpOp::GeU32 => d::Op::SCmpGeU32,
                        _ => return Err(CompileError::new("float compare requires VALU")),
                    };
                    self.emit_sopc(over(&SOPC, sopc_op, self.func.info(a).width)?, sa, sb);
                    return Ok(());
                }
                let sd = Dst::Sgpr(self.sgpr(d)?);
                let vopc_op = match cmp {
                    _ if self.func.info(a).width == 2 => match cmp {
                        CmpOp::EqF | CmpOp::UnordEqF => d::Op::VCmpEqF64,
                        CmpOp::NeF => d::Op::VCmpLgF64,
                        CmpOp::UnordNeF => d::Op::VCmpNeqF64,
                        CmpOp::LtF | CmpOp::UnordLtF => d::Op::VCmpLtF64,
                        CmpOp::LeF | CmpOp::UnordLeF => d::Op::VCmpLeF64,
                        CmpOp::GtF | CmpOp::UnordGtF => d::Op::VCmpGtF64,
                        CmpOp::GeF | CmpOp::UnordGeF => d::Op::VCmpGeF64,
                        _ => return Err(no_form("double", cmp)),
                    },
                    CmpOp::EqI32 => d::Op::VCmpEqI32,
                    CmpOp::NeI32 => d::Op::VCmpNeI32,
                    CmpOp::LtI32 => d::Op::VCmpLtI32,
                    CmpOp::LeI32 => d::Op::VCmpLeI32,
                    CmpOp::GtI32 => d::Op::VCmpGtI32,
                    CmpOp::GeI32 => d::Op::VCmpGeI32,
                    CmpOp::EqU32 => d::Op::VCmpEqU32,
                    CmpOp::NeU32 => d::Op::VCmpNeU32,
                    CmpOp::LtU32 => d::Op::VCmpLtU32,
                    CmpOp::LeU32 => d::Op::VCmpLeU32,
                    CmpOp::GtU32 => d::Op::VCmpGtU32,
                    CmpOp::GeU32 => d::Op::VCmpGeU32,
                    CmpOp::EqF => d::Op::VCmpEqF32,
                    CmpOp::NeF => d::Op::VCmpLgF32,
                    CmpOp::LtF => d::Op::VCmpLtF32,
                    CmpOp::LeF => d::Op::VCmpLeF32,
                    CmpOp::GtF => d::Op::VCmpGtF32,
                    CmpOp::GeF => d::Op::VCmpGeF32,
                    CmpOp::UnordEqF => d::Op::VCmpEqF32,
                    CmpOp::UnordNeF => d::Op::VCmpNeqF32,
                    CmpOp::UnordLtF => d::Op::VCmpLtF32,
                    CmpOp::UnordLeF => d::Op::VCmpLeF32,
                    CmpOp::UnordGtF => d::Op::VCmpGtF32,
                    CmpOp::UnordGeF => d::Op::VCmpGeF32,
                };
                // The VOP3 form writes the mask to any sgpr and takes any operand mix.
                let src = self.valu_sources([sa, sb, Src::ZERO]);
                self.asm.vop3(vopc_op, sd, src, Vop3Mods::default());
            }
            Op::Select {
                cond,
                if_true,
                if_false,
            } => {
                let d = Self::need_dst(dst, "Select")?;
                if self.func.info(d).bank == Bank::Vgpr {
                    let sc = self.src_of(cond)?;
                    let sf = self.src_of(if_false)?;
                    let st = self.src_of(if_true)?;
                    let vd = self.vgpr(d)?;
                    let [sf, st, sc] = self.valu_sources([sf, st, sc]);
                    let op = d::Op::VCndmaskB32;
                    self.asm
                        .vop3(op, Dst::Vgpr(vd), [sf, st, sc], Vop3Mods::default());
                } else {
                    let (st, sf) = (self.src_of(if_true)?, self.src_of(if_false)?);
                    let sd = Dst::Sgpr(self.sgpr(d)?);
                    let op = over(&SOP2, d::Op::SCselectB32, self.func.info(d).width)?;
                    self.emit_sop2(op, sd, st, sf);
                }
            }

            Op::SLoad {
                base,
                soffset,
                offset,
                width,
                part,
                coherent,
            } => {
                let buffer = self.func.info(base).width == 4;
                let smem_op = match (buffer, part, width) {
                    (false, Part::Dwords, 8) => d::Op::SLoadB256,
                    (false, Part::Dwords, 16) => d::Op::SLoadB512,
                    (true, Part::Dwords, 8) => d::Op::SBufferLoadB256,
                    (true, Part::Dwords, 16) => d::Op::SBufferLoadB512,
                    (false, ..) => moving(part, width, "SMEM load", S_LOAD)?,
                    (true, ..) => moving(part, width, "SMEM buffer load", S_BUFFER_LOAD)?,
                };
                let mem = Mem {
                    base: self.sgpr(base)?,
                    soffset: self.sgpr_or_null(soffset)?,
                    offset: offset as u32,
                    ..Mem::default()
                };
                let to = self.sdst(dst, "SLoad")?;
                self.asm.mem(smem_op, to, mem, cpol(coherent));
            }
            Op::BufferLoad {
                rsrc,
                voff,
                offset,
                width,
                part,
                coherent,
            } => {
                let op = moving(part, width, "buffer load", BUFFER_LOAD)?;
                let (vdata, cpol) = (self.vdst(dst, "BufferLoad")?, cpol(coherent));
                let vaddr = voff.map(|v| self.vgpr(v)).transpose()?;
                self.raw_buffer(op, vdata, vaddr, rsrc, offset, cpol)?;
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
                let op = moving(part, width, "buffer store", BUFFER_STORE)?;
                let vaddr = voff.map(|v| self.vgpr(v)).transpose()?;
                self.raw_buffer(op, self.vgpr(data)?, vaddr, rsrc, offset, cpol(coherent))?;
            }
            Op::BufferAtomic {
                op,
                rsrc,
                voff,
                data,
                offset,
            } => {
                let mut vaddr = voff.map(|v| self.vgpr(v)).transpose()?;
                let from = self.vgpr(data)?;
                let w = op.dwords();
                let (vdata, cpol) = self.exchanged(dst, from)?;
                if let Some(v) = vaddr
                    && dst.is_some()
                    && (vdata..vdata + w).contains(&v)
                {
                    let sv = self.scratch_vgpr();
                    self.emit_v_mov(sv, Src::Vgpr(v));
                    vaddr = Some(sv);
                }
                self.copy_vgpr_range(vdata, from, w);
                self.raw_buffer(buffer_atomic(op), vdata, vaddr, rsrc, offset, cpol)?;
            }
            Op::BufferLoadFormat {
                rsrc,
                vindex,
                offset,
                width,
            } => {
                let mem = Mem {
                    base: self.sgpr(rsrc)?,
                    vaddr: self.vgpr(vindex)?,
                    data: self.vdst(dst, "BufferLoadFormat")?,
                    offset,
                    idxen: true,
                    ..Mem::default()
                };
                self.asm.mem(
                    sized(width, "buffer format load", &BUFFER_LOAD_FORMAT)?,
                    Dst::None,
                    mem,
                    Cpol::DEFAULT,
                );
            }
            Op::BufferStoreFormat {
                rsrc,
                vindex,
                soffset,
                data,
                offset,
                coherent,
            } => {
                let mem = Mem {
                    base: self.sgpr(rsrc)?,
                    soffset: self.sgpr(soffset)?,
                    vaddr: self.vgpr(vindex)?,
                    data: self.vgpr(data)?,
                    offset,
                    idxen: true,
                    ..Mem::default()
                };
                self.asm
                    .mem(d::Op::BufferStoreFormatXyzw, Dst::None, mem, cpol(coherent));
            }
            Op::ImageLoad {
                op,
                rsrc,
                ref coords,
                dim,
                dmask,
                coherent,
            } => {
                let img = Img {
                    rsrc: self.sgpr(rsrc)?,
                    addr: self.coords(coords)?,
                    data: self.vdst(dst, "ImageLoad")?,
                    dmask,
                    dim,
                    ..Img::default()
                };
                self.asm
                    .image(image_op(op, d::Enc::VIMAGE)?, img, cpol(coherent));
            }
            Op::ImageStore {
                rsrc,
                ref coords,
                data,
                dim,
                dmask,
                coherent,
            } => {
                let img = Img {
                    rsrc: self.sgpr(rsrc)?,
                    addr: self.coords(coords)?,
                    data: self.vgpr(data)?,
                    dmask,
                    dim,
                    ..Img::default()
                };
                self.asm.image(d::Op::ImageStore, img, cpol(coherent));
            }
            Op::ImageAtomic {
                op,
                rsrc,
                ref coords,
                data,
                dim,
            } => {
                let from = self.vgpr(data)?;
                let (vdata, cpol) = self.exchanged(dst, from)?;
                self.copy_vgpr_range(vdata, from, op.dwords());
                let img = Img {
                    rsrc: self.sgpr(rsrc)?,
                    addr: self.coords(coords)?,
                    data: vdata,
                    dmask: (1 << op.dwords()) - 1,
                    dim,
                    ..Img::default()
                };
                self.asm.image(image_atomic(op), img, cpol);
            }
            Op::ImageSample {
                op,
                rsrc,
                samp,
                ref coords,
                dim,
                dmask,
            } => {
                if coords.len() > 4 {
                    return Err(CompileError::new("a sample takes at most 4 addresses"));
                }
                let img = Img {
                    rsrc: self.sgpr(rsrc)?,
                    samp: self.sgpr(samp)?,
                    addr: self.coords(coords)?,
                    data: self.vdst(dst, "ImageSample")?,
                    dmask,
                    dim,
                    ..Img::default()
                };
                self.asm
                    .image(image_op(op, d::Enc::VSAMPLE)?, img, Cpol::DEFAULT);
            }
            Op::Derivative { src, sub, spread } => {
                let s = self.vgpr(src)?;
                let vd = self.vdst(dst, "Derivative")?;
                self.asm.vop2_dpp(d::Op::VSubrevF32, vd, s, s, sub);
                self.asm.vop1_dpp(d::Op::VMovB32, vd, vd, spread);
            }
            Op::ExecWqm => self.asm.sop1(d::Op::SWqmB32, Dst::EXEC, Src::EXEC),
            Op::SetM0(s) => {
                let ss = self.src_of(s)?;
                self.emit_s_mov(Dst::Sgpr(M0), ss);
            }
            Op::LdsParamLoad { attr, chan } => {
                let vd = self.vdst(dst, "LdsParamLoad")?;
                self.asm.lds_param_load(vd, attr, chan);
                self.asm.vop1_dpp(d::Op::VMovB32, vd, vd, 0x00);
            }
            Op::LdsParamRaw { attr, chan } => {
                let vd = self.vdst(dst, "LdsParamRaw")?;
                self.asm.lds_param_load(vd, attr, chan);
            }
            Op::VInterpP10 { p, i } => {
                // `v_interp_inreg` encodes `wait_exp: 0`, draining `expcnt` before operands.
                let vp = self.vgpr(p)?;
                let vi = self.vgpr(i)?;
                let vd = self.vdst(dst, "VInterpP10")?;
                self.asm
                    .v_interp_inreg(d::Op::VInterpP10F32, vd, [vp, vi, vp]);
            }
            Op::VInterpP2 { p, j, acc } => {
                // `v_interp_inreg` encodes `wait_exp: 0`, draining `expcnt` before operands.
                let vp = self.vgpr(p)?;
                let vj = self.vgpr(j)?;
                let vacc = self.vgpr(acc)?;
                let vd = self.vdst(dst, "VInterpP2")?;
                self.asm
                    .v_interp_inreg(d::Op::VInterpP2F32, vd, [vp, vj, vacc]);
            }
            Op::Exp {
                dest,
                srcs,
                enabled_mask,
                done,
            } => {
                let mut vsrcs = [0u8; 4];
                for (i, s) in srcs.iter().enumerate() {
                    if let Some(v) = *s {
                        vsrcs[i] = self.vgpr(v)?;
                    }
                }
                self.asm.exp(dest, vsrcs, enabled_mask, done);
            }
            Op::GlobalAtomic {
                op,
                base,
                addr,
                data,
                offset,
            } => {
                let (dst, cpol) = match dst {
                    Some(d) => (Dst::Vgpr(self.vgpr(d)?), Cpol::ATOMIC_RETURN),
                    None => (Dst::None, Cpol::DEFAULT),
                };
                let mem = Mem {
                    base: self.sgpr_or_null(base)?,
                    vaddr: self.vgpr(addr)?,
                    data: self.vgpr(data)?,
                    offset: offset as u32,
                    ..Mem::default()
                };
                self.asm.mem(global_atomic(op), dst, mem, cpol);
            }
            Op::GlobalLoad {
                base,
                addr,
                offset,
                width,
                part,
                coherent,
            } => {
                let mem = Mem {
                    base: self.sgpr_or_null(base)?,
                    vaddr: self.vgpr(addr)?,
                    offset: offset as u32,
                    ..Mem::default()
                };
                self.asm.mem(
                    moving(part, width, "global load", GLOBAL_LOAD)?,
                    Dst::Vgpr(self.vdst(dst, "GlobalLoad")?),
                    mem,
                    cpol(coherent),
                );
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
                let mem = Mem {
                    base: self.sgpr_or_null(base)?,
                    vaddr: self.vgpr(addr)?,
                    data: self.vgpr(data)?,
                    offset: offset as u32,
                    ..Mem::default()
                };
                self.asm.mem(
                    moving(part, width, "global store", GLOBAL_STORE)?,
                    Dst::None,
                    mem,
                    cpol(coherent),
                );
            }
            Op::ScratchLoad {
                voff,
                offset,
                width,
                part,
            } => {
                let vaddr = voff.map(|v| self.vgpr(v)).transpose()?;
                let mem = Mem {
                    vaddr: vaddr.unwrap_or(0),
                    offset: offset as u32,
                    offen: vaddr.is_some(),
                    ..Mem::default()
                };
                self.asm.mem(
                    moving(part, width, "scratch load", SCRATCH_LOAD)?,
                    Dst::Vgpr(self.vdst(dst, "ScratchLoad")?),
                    mem,
                    Cpol::DEFAULT,
                );
            }
            Op::ScratchStore {
                voff,
                data,
                offset,
                width,
                part,
            } => {
                let vaddr = voff.map(|v| self.vgpr(v)).transpose()?;
                let mem = Mem {
                    vaddr: vaddr.unwrap_or(0),
                    data: self.vgpr(data)?,
                    offset: offset as u32,
                    offen: vaddr.is_some(),
                    ..Mem::default()
                };
                self.asm.mem(
                    moving(part, width, "scratch store", SCRATCH_STORE)?,
                    Dst::None,
                    mem,
                    Cpol::DEFAULT,
                );
            }
            Op::DsLoad {
                vaddr,
                offset,
                width,
                part,
            } => {
                let op = moving(part, width, "LDS load", DS_LOAD)?;
                let to = Dst::Vgpr(self.vdst(dst, "DsLoad")?);
                self.shared(op, to, vaddr, [0; 2], offset)?;
            }
            Op::Bpermute { addr, data } => {
                let to = Dst::Vgpr(self.vdst(dst, "Bpermute")?);
                self.shared(d::Op::DsBpermuteB32, to, addr, [self.vgpr(data)?, 0], 0)?;
            }
            Op::DsStore {
                vaddr,
                data,
                offset,
                width,
                part,
            } => {
                let op = moving(part, width, "LDS store", DS_STORE)?;
                self.shared(op, Dst::None, vaddr, [self.vgpr(data)?, 0], offset)?;
            }
            Op::DsAtomic {
                op,
                vaddr,
                data,
                offset,
            } => {
                let to = Dst::Vgpr(self.vdst(dst, "DsAtomic")?);
                let from = self.vgpr(data)?;
                // Only compare-and-swap reads a second data register; llvm rejects non-zero on the rest.
                let second = if op.dwords() > 1 { from + 1 } else { 0 };
                self.shared(ds_atomic(op), to, vaddr, [from, second], offset)?;
            }

            // aco waits the same counters out at a memory barrier
            // (`aco_insert_waitcnt.cpp`, `setup_barrier`), per storage class;
            // this waits for all of them.
            Op::Barrier { meet } => {
                self.asm.drain();
                if meet {
                    self.asm
                        .sop1(d::Op::SBarrierSignal, Dst::Sgpr(0), BARRIER_WORKGROUP_SRC);
                    self.asm.sopp(d::Op::SBarrierWait, BARRIER_WORKGROUP_IMM);
                }
            }
            Op::ExecSaveAnd(mask) => {
                let sm = self.src_of(mask)?;
                let sd = self.sdst(dst, "ExecSaveAnd")?;
                let op = self.on_lanes(&SOP1, d::Op::SAndSaveexecB32)?;
                self.asm.sop1(op, sd, sm);
            }
            Op::ExecSet(mask) => {
                let ss = self.src_of(mask)?;
                let op = self.on_lanes(&SOP1, d::Op::SMovB32)?;
                self.asm.sop1(op, Dst::EXEC, ss);
            }
            Op::ExecOr(mask) => {
                let ss = self.src_of(mask)?;
                let op = self.on_lanes(&SOP2, d::Op::SOrB32)?;
                self.emit_sop2(op, Dst::EXEC, Src::EXEC, ss);
            }
            Op::ExecMaskOff(mask) => {
                let sm = self.src_of(mask)?;
                let op = self.on_lanes(&SOP2, d::Op::SAndNot1B32)?;
                self.emit_sop2(op, Dst::EXEC, Src::EXEC, sm);
            }
            Op::ExecRead => {
                let sd = self.sdst(dst, "ExecRead")?;
                let op = self.on_lanes(&SOP1, d::Op::SMovB32)?;
                self.asm.sop1(op, sd, Src::EXEC);
            }
        }
        Ok(())
    }

    fn raw_buffer(
        &mut self,
        op: d::Op,
        vdata: u8,
        vaddr: Option<u8>,
        rsrc: Val,
        offset: u32,
        cpol: Cpol,
    ) -> Result<(), CompileError> {
        let mem = Mem {
            base: self.sgpr(rsrc)?,
            vaddr: vaddr.unwrap_or(0),
            data: vdata,
            offset,
            offen: vaddr.is_some(),
            ..Mem::default()
        };
        self.asm.mem(op, Dst::None, mem, cpol);
        Ok(())
    }

    fn shared(
        &mut self,
        op: d::Op,
        dst: Dst,
        vaddr: Val,
        [data, data1]: [u8; 2],
        offset: u16,
    ) -> Result<(), CompileError> {
        let mem = Mem {
            base: self.vgpr(vaddr)?,
            data,
            data1,
            offset: offset.into(),
            ..Mem::default()
        };
        self.asm.mem(op, dst, mem, Cpol::DEFAULT);
        Ok(())
    }

    fn exchanged(&self, dst: Option<Val>, from: u8) -> Result<(u8, Cpol), CompileError> {
        Ok(match dst {
            Some(d) => (self.vgpr(d)?, Cpol { scope: 2, th: 1 }),
            None => (from, Cpol::DEVICE_COHERENT),
        })
    }

    fn copy_vgpr_range(&mut self, dst: u8, src: u8, width: u8) {
        if dst == src {
            return;
        }
        if dst > src && dst < src + width {
            for k in (0..width).rev() {
                self.emit_v_mov(dst + k, Src::Vgpr(src + k));
            }
        } else {
            for k in 0..width {
                self.emit_v_mov(dst + k, Src::Vgpr(src + k));
            }
        }
    }

    /// `a - b` per lane. The two-operand form wants a vgpr second, so with only
    /// `a` in one it is `v_subrev`, which computes its second operand minus its first.
    fn emit_v_sub(&mut self, sub: d::Op, subrev: d::Op, vd: u8, a: Src, b: Src) {
        if let Some(vb) = b.vgpr_index() {
            self.asm.vop2(sub, vd, a, vb);
        } else if let Some(va) = a.vgpr_index() {
            self.asm.vop2(subrev, vd, b, va);
        } else {
            let zero = Src::imm_u32(0);
            self.emit_vop3(sub, vd, a, b, zero, Vop3Mods::default());
        }
    }
}

const S_LOAD: Row = [
    d::Op::SLoadB32,
    d::Op::SLoadB64,
    d::Op::SLoadB96,
    d::Op::SLoadB128,
    d::Op::SLoadU16,
    d::Op::SLoadU8,
];
const S_BUFFER_LOAD: Row = [
    d::Op::SBufferLoadB32,
    d::Op::SBufferLoadB64,
    d::Op::SBufferLoadB96,
    d::Op::SBufferLoadB128,
    d::Op::SBufferLoadU16,
    d::Op::SBufferLoadU8,
];
const BUFFER_LOAD: Row = [
    d::Op::BufferLoadB32,
    d::Op::BufferLoadB64,
    d::Op::BufferLoadB96,
    d::Op::BufferLoadB128,
    d::Op::BufferLoadU16,
    d::Op::BufferLoadU8,
];
const BUFFER_STORE: Row = [
    d::Op::BufferStoreB32,
    d::Op::BufferStoreB64,
    d::Op::BufferStoreB96,
    d::Op::BufferStoreB128,
    d::Op::BufferStoreB16,
    d::Op::BufferStoreB8,
];
const BUFFER_LOAD_FORMAT: [d::Op; 4] = [
    d::Op::BufferLoadFormatX,
    d::Op::BufferLoadFormatXy,
    d::Op::BufferLoadFormatXyz,
    d::Op::BufferLoadFormatXyzw,
];
const GLOBAL_LOAD: Row = [
    d::Op::GlobalLoadB32,
    d::Op::GlobalLoadB64,
    d::Op::GlobalLoadB96,
    d::Op::GlobalLoadB128,
    d::Op::GlobalLoadU16,
    d::Op::GlobalLoadU8,
];
const GLOBAL_STORE: Row = [
    d::Op::GlobalStoreB32,
    d::Op::GlobalStoreB64,
    d::Op::GlobalStoreB96,
    d::Op::GlobalStoreB128,
    d::Op::GlobalStoreB16,
    d::Op::GlobalStoreB8,
];
const SCRATCH_LOAD: Row = [
    d::Op::ScratchLoadB32,
    d::Op::ScratchLoadB64,
    d::Op::ScratchLoadB96,
    d::Op::ScratchLoadB128,
    d::Op::ScratchLoadU16,
    d::Op::ScratchLoadU8,
];
const SCRATCH_STORE: Row = [
    d::Op::ScratchStoreB32,
    d::Op::ScratchStoreB64,
    d::Op::ScratchStoreB96,
    d::Op::ScratchStoreB128,
    d::Op::ScratchStoreB16,
    d::Op::ScratchStoreB8,
];
const DS_LOAD: Row = [
    d::Op::DsLoadB32,
    d::Op::DsLoadB64,
    d::Op::DsLoadB96,
    d::Op::DsLoadB128,
    d::Op::DsLoadU16,
    d::Op::DsLoadU8,
];
const DS_STORE: Row = [
    d::Op::DsStoreB32,
    d::Op::DsStoreB64,
    d::Op::DsStoreB96,
    d::Op::DsStoreB128,
    d::Op::DsStoreB16,
    d::Op::DsStoreB8,
];

/// The ops that move one to four dwords, then a half, then a byte.
type Row = [d::Op; 6];

fn moving(part: Part, width: u8, what: &str, row: Row) -> Result<d::Op, CompileError> {
    match part {
        Part::Dwords => sized(width, what, &row[..4]),
        Part::Half => Ok(row[4]),
        Part::Byte => Ok(row[5]),
    }
}

fn sized(width: u8, what: &str, ops: &[d::Op]) -> Result<d::Op, CompileError> {
    let op = usize::from(width).checked_sub(1).and_then(|k| ops.get(k));
    op.copied()
        .ok_or_else(|| CompileError::new(format!("unsupported {what} width {width}")))
}

fn buffer_atomic(op: BufAtomic) -> d::Op {
    match op {
        BufAtomic::Swap => d::Op::BufferAtomicSwapB32,
        BufAtomic::Cmpswap => d::Op::BufferAtomicCmpswapB32,
        BufAtomic::AddU32 => d::Op::BufferAtomicAddU32,
        BufAtomic::SubU32 => d::Op::BufferAtomicSubU32,
        BufAtomic::MinI32 => d::Op::BufferAtomicMinI32,
        BufAtomic::MaxI32 => d::Op::BufferAtomicMaxI32,
        BufAtomic::MinU32 => d::Op::BufferAtomicMinU32,
        BufAtomic::MaxU32 => d::Op::BufferAtomicMaxU32,
        BufAtomic::And => d::Op::BufferAtomicAndB32,
        BufAtomic::Or => d::Op::BufferAtomicOrB32,
        BufAtomic::Xor => d::Op::BufferAtomicXorB32,
    }
}

fn global_atomic(op: Atomic) -> d::Op {
    match op {
        Atomic::Dword(BufAtomic::Swap) => d::Op::GlobalAtomicSwapB32,
        Atomic::Dword(BufAtomic::Cmpswap) => d::Op::GlobalAtomicCmpswapB32,
        Atomic::Dword(BufAtomic::AddU32) => d::Op::GlobalAtomicAddU32,
        Atomic::Dword(BufAtomic::SubU32) => d::Op::GlobalAtomicSubU32,
        Atomic::Dword(BufAtomic::MinI32) => d::Op::GlobalAtomicMinI32,
        Atomic::Dword(BufAtomic::MaxI32) => d::Op::GlobalAtomicMaxI32,
        Atomic::Dword(BufAtomic::MinU32) => d::Op::GlobalAtomicMinU32,
        Atomic::Dword(BufAtomic::MaxU32) => d::Op::GlobalAtomicMaxU32,
        Atomic::Dword(BufAtomic::And) => d::Op::GlobalAtomicAndB32,
        Atomic::Dword(BufAtomic::Or) => d::Op::GlobalAtomicOrB32,
        Atomic::Dword(BufAtomic::Xor) => d::Op::GlobalAtomicXorB32,
        Atomic::OrderedAddB64 => d::Op::GlobalAtomicOrderedAddB64,
    }
}

fn ds_atomic(op: BufAtomic) -> d::Op {
    match op {
        BufAtomic::Swap => d::Op::DsStorexchgRtnB32,
        BufAtomic::Cmpswap => d::Op::DsCmpstoreRtnB32,
        BufAtomic::AddU32 => d::Op::DsAddRtnU32,
        BufAtomic::SubU32 => d::Op::DsSubRtnU32,
        BufAtomic::MinI32 => d::Op::DsMinRtnI32,
        BufAtomic::MaxI32 => d::Op::DsMaxRtnI32,
        BufAtomic::MinU32 => d::Op::DsMinRtnU32,
        BufAtomic::MaxU32 => d::Op::DsMaxRtnU32,
        BufAtomic::And => d::Op::DsAndRtnB32,
        BufAtomic::Or => d::Op::DsOrRtnB32,
        BufAtomic::Xor => d::Op::DsXorRtnB32,
    }
}

fn image_op(code: u32, enc: d::Enc) -> Result<d::Op, CompileError> {
    d::Op::find(enc, code)
        .ok_or_else(|| CompileError::new(format!("gfx12 emit: no image opcode {code:#x}")))
}

fn image_atomic(op: BufAtomic) -> d::Op {
    match op {
        BufAtomic::Swap => d::Op::ImageAtomicSwap,
        BufAtomic::Cmpswap => d::Op::ImageAtomicCmpswap,
        BufAtomic::AddU32 => d::Op::ImageAtomicAddUint,
        BufAtomic::SubU32 => d::Op::ImageAtomicSubUint,
        BufAtomic::MinI32 => d::Op::ImageAtomicMinInt,
        BufAtomic::MaxI32 => d::Op::ImageAtomicMaxInt,
        BufAtomic::MinU32 => d::Op::ImageAtomicMinUint,
        BufAtomic::MaxU32 => d::Op::ImageAtomicMaxUint,
        BufAtomic::And => d::Op::ImageAtomicAnd,
        BufAtomic::Or => d::Op::ImageAtomicOr,
        BufAtomic::Xor => d::Op::ImageAtomicXor,
    }
}

fn cpol(coherent: bool) -> Cpol {
    if coherent {
        Cpol::DEVICE_COHERENT
    } else {
        Cpol::DEFAULT
    }
}

type Twin = (d::Op, d::Op);

const SOP1: [Twin; 6] = [
    (d::Op::SMovB32, d::Op::SMovB64),
    (d::Op::SNotB32, d::Op::SNotB64),
    (d::Op::SAndSaveexecB32, d::Op::SAndSaveexecB64),
    (d::Op::SCtzI32B32, d::Op::SCtzI32B64),
    (d::Op::SClzI32U32, d::Op::SClzI32U64),
    (d::Op::SBcnt1I32B32, d::Op::SBcnt1I32B64),
];

const SOP2: [Twin; 7] = [
    (d::Op::SAndB32, d::Op::SAndB64),
    (d::Op::SOrB32, d::Op::SOrB64),
    (d::Op::SXorB32, d::Op::SXorB64),
    (d::Op::SAndNot1B32, d::Op::SAndNot1B64),
    (d::Op::SCselectB32, d::Op::SCselectB64),
    (d::Op::SLshlB32, d::Op::SLshlB64),
    (d::Op::SLshrB32, d::Op::SLshrB64),
];

const SOPC: [Twin; 2] = [
    (d::Op::SCmpEqU32, d::Op::SCmpEqU64),
    (d::Op::SCmpLgU32, d::Op::SCmpLgU64),
];

fn over(twins: &[Twin], op: d::Op, dwords: u8) -> Result<d::Op, CompileError> {
    match (dwords, twins.iter().find(|t| t.0 == op)) {
        (1, _) => Ok(op),
        (2, Some(t)) => Ok(t.1),
        _ => Err(CompileError::new(format!(
            "gfx12 emit: no scalar form of {} over {dwords} registers",
            op.name()
        ))),
    }
}

fn no_form(bank: &str, op: impl core::fmt::Debug) -> CompileError {
    CompileError::new(format!("gfx12 emit: {op:?} has no {bank} form"))
}
