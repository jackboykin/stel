use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use alloc::{format, vec};

use super::rsrc::{
    ComputeRsrcConfig, compute_pgm_rsrc, compute_resource_limits, gs_pgm_rsrc, ps_pgm_rsrc,
};
use crate::WaveSize;
use crate::gfx12::encode::{
    Asm, BARRIER_WORKGROUP_IMM, BARRIER_WORKGROUP_SRC, Cpol, Label, MAX_SGPRS, MAX_VGPRS, Sdst,
    Src, VBuffer, VGlobal, VImage, VSample, VScratch, Vop3Mods, Vop3pMods,
};
use crate::gfx12::isa_defs as d;
use crate::ir::{
    Atomic, Bank, BinOp, BlockId, BufAtomic, CmpOp, Factors, Function, Lane, Op, Part, Term, UnOp,
    Val,
};
use crate::lower::{LoweredCompute, LoweredPixel, LoweredVertex};
use crate::record::{CompileError, ComputeShader, PixelShader, VertexShader};
use crate::regalloc::{self, EdgeCopy, PhysLoc, RegAlloc};

fn read(at: PhysLoc) -> Result<Src, CompileError> {
    match at {
        PhysLoc::Sgpr(r) => Ok(Src::Sgpr(r)),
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
        let (op, unread) = (d::OP_V_READLANE_B32, Src::Sgpr(0));
        self.asm
            .vop3(op, sd.enc() as u8, v, l, unread, Vop3Mods::default());
        Ok(())
    }

    fn sgpr(&self, v: Val) -> Result<u8, CompileError> {
        match self.loc_of(v)? {
            PhysLoc::Sgpr(r) => Ok(r),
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

    fn sdst(&self, dst: Option<Val>, what: &str) -> Result<Sdst, CompileError> {
        Ok(Sdst::Sgpr(self.sgpr(Self::need_dst(dst, what)?)?))
    }

    fn vdst(&self, dst: Option<Val>, what: &str) -> Result<u8, CompileError> {
        self.vgpr(Self::need_dst(dst, what)?)
    }

    fn base(&self, base: Option<Val>) -> Result<Sdst, CompileError> {
        base.map_or(Ok(Sdst::Null), |b| Ok(Sdst::Sgpr(self.sgpr(b)?)))
    }

    fn coords<const N: usize>(&self, coords: &[Val]) -> Result<[u8; N], CompileError> {
        let mut at = [0; N];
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
                        .sop1(over(&SOP1, d::OP_S_MOV_B32, w)?, Sdst::Sgpr(r), src);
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
        self.asm.vop1(d::OP_V_MOV_B32, vdst, src);
    }

    fn emit_s_mov(&mut self, dst: Sdst, src: Src) {
        self.asm.sop1(d::OP_S_MOV_B32, dst, src);
    }

    fn on_lanes(&self, twins: &[Twin], op: u32) -> Result<u32, CompileError> {
        over(twins, op, self.func.wave.mask_dwords())
    }

    /// A scalar instruction takes one literal: a second, distinct one goes
    /// through the scratch sgpr first.
    fn one_literal(&mut self, a: Src, b: Src) -> Src {
        match (a.lit(), b.lit()) {
            (Some(x), Some(y)) if x != y => {
                self.used_scratch_sgpr = true;
                let scratch = self.ra.scratch_sgpr;
                self.emit_s_mov(Sdst::Sgpr(scratch), b);
                Src::Sgpr(scratch)
            }
            _ => b,
        }
    }

    fn emit_sop2(&mut self, op: u32, dst: Sdst, a: Src, b: Src) {
        let b = self.one_literal(a, b);
        self.asm.sop2(op, dst, a, b);
    }

    fn emit_sopc(&mut self, op: u32, a: Src, b: Src) {
        let b = self.one_literal(a, b);
        self.asm.sopc(op, a, b);
    }

    /// Emit a binary VALU op whose VOP2 opcode is `vop2_op` (and VOP3 opcode is
    /// `vop2_op + d::VOP3_FROM_VOP2`). Uses VOP2 when `b` is a VGPR, else promotes to VOP3.
    fn emit_valu_bin(&mut self, vop2_op: u32, vdst: u8, a: Src, b: Src, commutative: bool) {
        if let Some(vb) = b.vgpr_index() {
            self.asm.vop2(vop2_op, vdst, a, vb);
        } else if commutative && let Some(va) = a.vgpr_index() {
            self.asm.vop2(vop2_op, vdst, b, va);
        } else {
            self.emit_vop3(
                vop2_op + d::VOP3_FROM_VOP2,
                vdst,
                a,
                b,
                Src::imm_u32(0),
                Vop3Mods::default(),
            );
        }
    }

    /// Emit VOP3 ensuring GFX12 constant-bus legality (at most 2 distinct SGPRs
    /// and at most 1 literal). An operand that breaks it is moved to the
    /// scratch vgpr. Only three distinct literals need a second move, and
    /// that one goes to the scratch sgpr, which the bus then has room for.
    /// The third operand may be a lane mask (`v_cndmask_b32`), which must stay
    /// scalar, so it takes its place on the bus first.
    fn emit_vop3(&mut self, vop3_op: u32, dst: u8, a: Src, b: Src, c: Src, mods: Vop3Mods) {
        let [a, b, c] = self.valu_sources([a, b, c]);
        self.asm.vop3(vop3_op, dst, a, b, c, mods);
    }

    fn valu_sources(&mut self, [mut a, mut b, mut c]: [Src; 3]) -> [Src; 3] {
        let is_const_bus = |s: Src| {
            matches!(
                s,
                Src::Sgpr(_) | Src::VccLo | Src::VccHi | Src::Ttmp(_) | Src::ExecLo | Src::Lit(_)
            )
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
                self.emit_s_mov(Sdst::Sgpr(ss), *s);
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
            .sop1(d::OP_S_SETPC_B64, Sdst::Sgpr(0), Src::Sgpr(pc_sgpr));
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
                    self.asm.sopp(d::OP_S_ENDPGM, 0);
                }
                Term::TailJump { pc, outputs } => self.emit_tail_jump(*pc, outputs)?,
                Term::Branch(target) => {
                    let target = *target;
                    self.emit_edge_copies(cur, target)?;
                    if next_fallthrough != Some(target) {
                        self.asm.sopp_branch(d::OP_S_BRANCH, self.labels[target.0]);
                    }
                }
                Term::CondBranchScc {
                    if_true, if_false, ..
                } => self.emit_cond_branch(
                    cur,
                    next_fallthrough,
                    (d::OP_S_CBRANCH_SCC1, *if_true),
                    (d::OP_S_CBRANCH_SCC0, *if_false),
                )?,
                Term::CondBranchExecZ {
                    if_zero,
                    if_nonzero,
                } => self.emit_cond_branch(
                    cur,
                    next_fallthrough,
                    (d::OP_S_CBRANCH_EXECZ, *if_zero),
                    (d::OP_S_CBRANCH_EXECNZ, *if_nonzero),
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
        a: (u32, BlockId),
        b: (u32, BlockId),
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
                self.asm.sopp_branch(d::OP_S_BRANCH, label_b);
            }
            return Ok(());
        }
        let on_b = self.asm.new_label();
        self.asm.sopp_branch(b.0, on_b);
        if let Some(cs) = copies_a {
            self.emit_copy_list(&cs)?;
        }
        self.asm.sopp_branch(d::OP_S_BRANCH, label_a);
        self.asm.bind(on_b);
        if let Some(cs) = copies_b {
            self.emit_copy_list(&cs)?;
        }
        if next != Some(b.1) {
            self.asm.sopp_branch(d::OP_S_BRANCH, label_b);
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
                        self.emit_s_mov(Sdst::Sgpr(d + k), Src::Sgpr(s + k));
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
                self.emit_vop3(d::OP_V_MBCNT_LO_U32_B32, vd, all, zero, zero, mods);
                if self.func.wave == WaveSize::W64 {
                    let low = Src::Vgpr(vd);
                    self.emit_vop3(d::OP_V_MBCNT_HI_U32_B32, vd, all, low, zero, mods);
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
                        self.emit_s_mov(Sdst::Sgpr(r), Src::imm_u32(c));
                        if w == 2 {
                            let sign = Src::imm_u32((c as i32 >> 31) as u32);
                            self.emit_s_mov(Sdst::Sgpr(r + 1), sign);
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
                self.asm.sop1(d::OP_S_SEXT_I32_I16, Sdst::Sgpr(r + 1), hi);
                self.asm.add_data_offset(r, from);
                self.emit_sop2(
                    d::OP_S_ADD_CO_CI_U32,
                    Sdst::Sgpr(r + 1),
                    hi,
                    Src::Inline(0x80),
                );
            }
            Op::WorkgroupId(axis) => {
                // GFX12: workgroup IDs arrive in read-only trap-temp registers:
                // X = ttmp9[31:0], Y = ttmp7[15:0], Z = ttmp7[31:16].
                let sd = self.sdst(dst, "WorkgroupId")?;
                match axis {
                    0 => self.emit_s_mov(sd, Src::Ttmp(9)),
                    1 => self.emit_sop2(d::OP_S_BFE_U32, sd, Src::Ttmp(7), Src::Lit(0x0010_0000)),
                    2 => self.emit_sop2(d::OP_S_BFE_U32, sd, Src::Ttmp(7), Src::Lit(0x0010_0010)),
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
                let (op, unread) = (d::OP_V_WRITELANE_B32, Src::Sgpr(0));
                let mods = Vop3Mods::default();
                self.asm.vop3(op, self.ra.row_vgpr(row), x, l, unread, mods);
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
                        Src::Sgpr(r) => self.emit_s_mov(Sdst::Sgpr(r), from),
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
                            UnOp::Floor => d::OP_V_FLOOR_F64,
                            UnOp::Ceil => d::OP_V_CEIL_F64,
                            UnOp::Trunc => d::OP_V_TRUNC_F64,
                            UnOp::Rndne => d::OP_V_RNDNE_F64,
                            UnOp::FrexpMant => d::OP_V_FREXP_MANT_F64,
                            UnOp::CvtF64I32 => d::OP_V_CVT_F64_I32,
                            UnOp::CvtF64U32 => d::OP_V_CVT_F64_U32,
                            UnOp::CvtF64F32 => d::OP_V_CVT_F64_F32,
                            _ => return Err(no_form("double", op)),
                        },
                        UnOp::Neg => {
                            self.emit_valu_bin(d::OP_V_SUB_NC_U32, vd, zero, sa, false);
                            return Ok(());
                        }
                        UnOp::Abs => {
                            let sv = self.scratch_vgpr();
                            self.emit_valu_bin(d::OP_V_SUB_NC_U32, sv, zero, sa, false);
                            self.emit_valu_bin(d::OP_V_MAX_I32, vd, sa, Src::Vgpr(sv), true);
                            return Ok(());
                        }
                        UnOp::NegF => {
                            self.emit_valu_bin(
                                d::OP_V_XOR_B32,
                                vd,
                                Src::Lit(0x8000_0000),
                                sa,
                                true,
                            );
                            return Ok(());
                        }
                        UnOp::AbsF => {
                            self.emit_valu_bin(
                                d::OP_V_AND_B32,
                                vd,
                                Src::Lit(0x7fff_ffff),
                                sa,
                                true,
                            );
                            return Ok(());
                        }
                        // The half-precision side is the low half of its
                        // register, which only the VOP3 form names for all
                        // 256 VGPRs; a constant there would read as f16, so
                        // one comes in through a VGPR.
                        UnOp::CvtF16F32 => {
                            let op = d::OP_V_CVT_F16_F32 + d::VOP3_FROM_VOP1;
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
                                UnOp::CvtF32F16 => d::OP_V_CVT_F32_F16,
                                UnOp::CvtF32Fp8 => d::OP_V_CVT_F32_FP8,
                                _ => d::OP_V_CVT_F32_BF8,
                            };
                            let op = base + d::VOP3_FROM_VOP1;
                            self.emit_vop3(op, vd, sa, zero, zero, Vop3Mods::default());
                            return Ok(());
                        }
                        UnOp::CvtFp8F32 | UnOp::CvtBf8F32 => {
                            let hw = match op {
                                UnOp::CvtFp8F32 => d::OP_V_CVT_PK_FP8_F32,
                                _ => d::OP_V_CVT_PK_BF8_F32,
                            };
                            self.emit_vop3(hw, vd, sa, sa, zero, Vop3Mods::default());
                            return Ok(());
                        }
                        UnOp::BitCount => {
                            self.emit_vop3(
                                d::OP_V_BCNT_U32_B32,
                                vd,
                                sa,
                                Src::Inline(0x80),
                                Src::Inline(0x80),
                                Vop3Mods::default(),
                            );
                            return Ok(());
                        }
                        UnOp::BitReverse => d::OP_V_BFREV_B32,
                        UnOp::Ctz => d::OP_V_CTZ_I32_B32,
                        UnOp::Clz => d::OP_V_CLZ_I32_U32,
                        UnOp::Not => d::OP_V_NOT_B32,
                        UnOp::Rcp => d::OP_V_RCP_F32,
                        UnOp::Rsq => d::OP_V_RSQ_F32,
                        UnOp::Sqrt => d::OP_V_SQRT_F32,
                        UnOp::Exp2 => d::OP_V_EXP_F32,
                        UnOp::Log2 => d::OP_V_LOG_F32,
                        UnOp::Sin => d::OP_V_SIN_F32,
                        UnOp::Cos => d::OP_V_COS_F32,
                        UnOp::Floor => d::OP_V_FLOOR_F32,
                        UnOp::Ceil => d::OP_V_CEIL_F32,
                        UnOp::Trunc => d::OP_V_TRUNC_F32,
                        UnOp::Rndne => d::OP_V_RNDNE_F32,
                        UnOp::FrexpMant => d::OP_V_FREXP_MANT_F32,
                        UnOp::FrexpExp if self.func.info(a).width == 2 => d::OP_V_FREXP_EXP_I32_F64,
                        UnOp::FrexpExp => d::OP_V_FREXP_EXP_I32_F32,
                        UnOp::CvtF32I32 => d::OP_V_CVT_F32_I32,
                        UnOp::CvtF32U32 => d::OP_V_CVT_F32_U32,
                        UnOp::CvtF32Ubyte(k) => d::OP_V_CVT_F32_UBYTE0 + u32::from(k),
                        UnOp::CvtI32F32 => d::OP_V_CVT_I32_F32,
                        UnOp::CvtU32F32 => d::OP_V_CVT_U32_F32,
                        UnOp::CvtI32F64 => d::OP_V_CVT_I32_F64,
                        UnOp::CvtU32F64 => d::OP_V_CVT_U32_F64,
                        UnOp::CvtF32F64 => d::OP_V_CVT_F32_F64,
                        UnOp::CvtF64I32 | UnOp::CvtF64U32 | UnOp::CvtF64F32 => {
                            return Err(no_form("single", op));
                        }
                    };
                    self.asm.vop1(vop1, vd, sa);
                } else {
                    let sd = Sdst::Sgpr(self.sgpr(d)?);
                    let sop1 = match op {
                        UnOp::Not => d::OP_S_NOT_B32,
                        UnOp::Ctz => d::OP_S_CTZ_I32_B32,
                        UnOp::Clz => d::OP_S_CLZ_I32_U32,
                        UnOp::BitCount => d::OP_S_BCNT1_I32_B32,
                        UnOp::BitReverse => d::OP_S_BREV_B32,
                        UnOp::Neg if self.func.info(a).width == 1 => {
                            self.emit_sop2(d::OP_S_SUB_CO_I32, sd, Src::imm_u32(0), sa);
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
                            BinOp::AddF => self.emit_valu_bin(d::OP_V_ADD_F64, vd, sa, sb, true),
                            BinOp::SubF => {
                                let op = d::OP_V_ADD_F64 + d::VOP3_FROM_VOP2;
                                let neg = [false, true, false];
                                self.emit_vop3(op, vd, sa, sb, zero, Vop3Mods { neg, ..mods });
                            }
                            BinOp::MulF => self.emit_valu_bin(d::OP_V_MUL_F64, vd, sa, sb, true),
                            BinOp::MinF => {
                                self.emit_valu_bin(d::OP_V_MIN_NUM_F64, vd, sa, sb, true)
                            }
                            BinOp::MaxF => {
                                self.emit_valu_bin(d::OP_V_MAX_NUM_F64, vd, sa, sb, true)
                            }
                            BinOp::Ldexp => {
                                self.emit_vop3(d::OP_V_LDEXP_F64, vd, sa, sb, zero, mods)
                            }
                            _ => return Err(no_form("double", op)),
                        },
                        BinOp::Add => self.emit_valu_bin(d::OP_V_ADD_NC_U32, vd, sa, sb, true),
                        BinOp::Sub => {
                            self.emit_v_sub(d::OP_V_SUB_NC_U32, d::OP_V_SUBREV_NC_U32, vd, sa, sb)
                        }
                        BinOp::Mul => self.emit_vop3(d::OP_V_MUL_LO_U32, vd, sa, sb, zero, mods),
                        BinOp::MulU24 => self.emit_valu_bin(d::OP_V_MUL_U32_U24, vd, sa, sb, true),
                        BinOp::MulHiU => self.emit_vop3(d::OP_V_MUL_HI_U32, vd, sa, sb, zero, mods),
                        BinOp::MulHiI => self.emit_vop3(d::OP_V_MUL_HI_I32, vd, sa, sb, zero, mods),
                        BinOp::Ldexp => self.emit_vop3(d::OP_V_LDEXP_F32, vd, sa, sb, zero, mods),
                        BinOp::And => self.emit_valu_bin(d::OP_V_AND_B32, vd, sa, sb, true),
                        BinOp::Or => self.emit_valu_bin(d::OP_V_OR_B32, vd, sa, sb, true),
                        BinOp::Xor => self.emit_valu_bin(d::OP_V_XOR_B32, vd, sa, sb, true),
                        // The vector shifts take the shift first, the value second.
                        BinOp::Shl => self.emit_valu_bin(d::OP_V_LSHLREV_B32, vd, sb, sa, false),
                        BinOp::Lshr => self.emit_valu_bin(d::OP_V_LSHRREV_B32, vd, sb, sa, false),
                        BinOp::Ashr => self.emit_valu_bin(d::OP_V_ASHRREV_I32, vd, sb, sa, false),
                        BinOp::MinI => self.emit_valu_bin(d::OP_V_MIN_I32, vd, sa, sb, true),
                        BinOp::MaxI => self.emit_valu_bin(d::OP_V_MAX_I32, vd, sa, sb, true),
                        BinOp::MinU => self.emit_valu_bin(d::OP_V_MIN_U32, vd, sa, sb, true),
                        BinOp::MaxU => self.emit_valu_bin(d::OP_V_MAX_U32, vd, sa, sb, true),
                        BinOp::AddF => self.emit_valu_bin(d::OP_V_ADD_F32, vd, sa, sb, true),
                        BinOp::SubF => {
                            self.emit_v_sub(d::OP_V_SUB_F32, d::OP_V_SUBREV_F32, vd, sa, sb)
                        }
                        BinOp::MulF => self.emit_valu_bin(d::OP_V_MUL_F32, vd, sa, sb, true),
                        BinOp::MinF => self.emit_valu_bin(d::OP_V_MIN_NUM_F32, vd, sa, sb, true),
                        BinOp::MaxF => self.emit_valu_bin(d::OP_V_MAX_NUM_F32, vd, sa, sb, true),
                        BinOp::AndN2 => return Err(no_form("vector", op)),
                    }
                } else {
                    let sd = Sdst::Sgpr(self.sgpr(d)?);
                    let sop2 = match op {
                        BinOp::Add => d::OP_S_ADD_CO_U32,
                        BinOp::Sub => d::OP_S_SUB_CO_U32,
                        BinOp::Mul | BinOp::MulU24 => d::OP_S_MUL_I32,
                        BinOp::MulHiU => d::OP_S_MUL_HI_U32,
                        BinOp::MulHiI => d::OP_S_MUL_HI_I32,
                        BinOp::And => d::OP_S_AND_B32,
                        BinOp::Or => d::OP_S_OR_B32,
                        BinOp::Xor => d::OP_S_XOR_B32,
                        BinOp::AndN2 => d::OP_S_AND_NOT1_B32,
                        BinOp::Shl => d::OP_S_LSHL_B32,
                        BinOp::Lshr => d::OP_S_LSHR_B32,
                        BinOp::Ashr => d::OP_S_ASHR_I32,
                        BinOp::MinI => d::OP_S_MIN_I32,
                        BinOp::MaxI => d::OP_S_MAX_I32,
                        BinOp::MinU => d::OP_S_MIN_U32,
                        BinOp::MaxU => d::OP_S_MAX_U32,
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
                    self.asm.vop3_sdst(d::OP_V_ADD_CO_U32, lo, Sdst::VccLo, low);
                    let ci = d::OP_V_ADD_CO_CI_U32;
                    let in_vgpr = |a: Src, b: Src| Some((a, b.vgpr_index()?));
                    if let Some((s0, v1)) = in_vgpr(h, g).or(in_vgpr(g, h)) {
                        self.asm.vop2(ci, vd + 1, s0, v1);
                    } else {
                        let srcs = self.valu_sources([h, g, Src::VccLo]);
                        let ci = ci + d::VOP3_FROM_VOP2;
                        self.asm.vop3_sdst(ci, vd + 1, Sdst::VccLo, srcs);
                    }
                    if clash {
                        self.emit_v_mov(vd, Src::Vgpr(lo));
                    }
                } else {
                    let sd = self.sgpr(d)?;
                    let clash = [h, g].contains(&Src::Sgpr(sd));
                    let lo = if clash { self.ra.scratch_sgpr } else { sd };
                    self.used_scratch_sgpr |= clash;
                    self.emit_sop2(d::OP_S_ADD_CO_U32, Sdst::Sgpr(lo), x, y);
                    self.emit_sop2(d::OP_S_ADD_CO_CI_U32, Sdst::Sgpr(sd + 1), h, g);
                    if clash {
                        self.emit_s_mov(Sdst::Sgpr(sd), Src::Sgpr(lo));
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
                        d::OP_V_BFE_I32
                    } else {
                        d::OP_V_BFE_U32
                    };
                    let (off, len) = (Src::imm_u32(offset as u32), Src::imm_u32(width as u32));
                    self.emit_vop3(vop3, vd, sa, off, len, Vop3Mods::default());
                } else {
                    let sd = Sdst::Sgpr(self.sgpr(d)?);
                    let sop2 = if signed {
                        d::OP_S_BFE_I32
                    } else {
                        d::OP_S_BFE_U32
                    };
                    let imm = (offset as u32) | ((width as u32) << 16);
                    self.emit_sop2(sop2, sd, sa, Src::imm_u32(imm));
                }
            }
            Op::VLshlAddU32 { a, shift, b } => {
                let (sa, sb) = (self.src_of(a)?, self.src_of(b)?);
                let vd = self.vdst(dst, "VLshlAddU32")?;
                self.emit_vop3(
                    d::OP_V_LSHL_ADD_U32,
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
                    crate::ir::TernOp::Add3 => d::OP_V_ADD3_U32,
                    crate::ir::TernOp::Or3 => d::OP_V_OR3_B32,
                    crate::ir::TernOp::AndOr => d::OP_V_AND_OR_B32,
                    crate::ir::TernOp::LshlOr => d::OP_V_LSHL_OR_B32,
                    crate::ir::TernOp::AddLshl => d::OP_V_ADD_LSHL_U32,
                    crate::ir::TernOp::MadU24 => d::OP_V_MAD_U32_U24,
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
                self.asm.vop3p(d::OP_V_DOT4_I32_IU8, vd, src, mods);
            }
            Op::Wmma { a, b, acc, of } => {
                let va = self.vgpr(a)?;
                let vb = self.vgpr(b)?;
                let vc = self.vgpr(acc)?;
                let vd = self.vdst(dst, "Wmma")?;
                let src = [va, vb, vc].map(Src::Vgpr);
                let (op, neg_lo) = match of {
                    Factors::Halves => (d::OP_V_WMMA_F32_16X16X16_F16, [false; 3]),
                    Factors::Bytes { signed: [a, b] } => {
                        (d::OP_V_WMMA_I32_16X16X16_IU8, [a, b, false])
                    }
                    Factors::Fp8 {
                        bf8: [false, false],
                    } => (d::OP_V_WMMA_F32_16X16X16_FP8_FP8, [false; 3]),
                    Factors::Fp8 { bf8: [false, true] } => {
                        (d::OP_V_WMMA_F32_16X16X16_FP8_BF8, [false; 3])
                    }
                    Factors::Fp8 { bf8: [true, false] } => {
                        (d::OP_V_WMMA_F32_16X16X16_BF8_FP8, [false; 3])
                    }
                    Factors::Fp8 { bf8: [true, true] } => {
                        (d::OP_V_WMMA_F32_16X16X16_BF8_BF8, [false; 3])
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
                    self.emit_vop3(d::OP_V_FMA_F64, vd, sa, sb, sc, Vop3Mods::default());
                } else if sc.vgpr_index() == Some(vd)
                    && (sb.vgpr_index().is_some() || sa.vgpr_index().is_some())
                {
                    self.emit_valu_bin(d::OP_V_FMAC_F32, vd, sa, sb, true);
                } else {
                    self.emit_vop3(d::OP_V_FMA_F32, vd, sa, sb, sc, Vop3Mods::default());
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
                self.asm.vop3p(d::OP_V_FMA_MIX_F32, vd, srcs, mods);
            }
            Op::Cmp(cmp, a, b) => {
                let (sa, sb) = (self.src_of(a)?, self.src_of(b)?);
                let d = Self::need_dst(dst, "Cmp")?;
                if self.func.info(d).bank == Bank::Scc {
                    let sopc_op = match cmp {
                        CmpOp::EqI32 => d::OP_S_CMP_EQ_I32,
                        CmpOp::NeI32 => d::OP_S_CMP_LG_I32,
                        CmpOp::LtI32 => d::OP_S_CMP_LT_I32,
                        CmpOp::LeI32 => d::OP_S_CMP_LE_I32,
                        CmpOp::GtI32 => d::OP_S_CMP_GT_I32,
                        CmpOp::GeI32 => d::OP_S_CMP_GE_I32,
                        CmpOp::EqU32 => d::OP_S_CMP_EQ_U32,
                        CmpOp::NeU32 => d::OP_S_CMP_LG_U32,
                        CmpOp::LtU32 => d::OP_S_CMP_LT_U32,
                        CmpOp::LeU32 => d::OP_S_CMP_LE_U32,
                        CmpOp::GtU32 => d::OP_S_CMP_GT_U32,
                        CmpOp::GeU32 => d::OP_S_CMP_GE_U32,
                        _ => return Err(CompileError::new("float compare requires VALU")),
                    };
                    self.emit_sopc(over(&SOPC, sopc_op, self.func.info(a).width)?, sa, sb);
                    return Ok(());
                }
                let sd = Sdst::Sgpr(self.sgpr(d)?);
                let vopc_op = match cmp {
                    _ if self.func.info(a).width == 2 => match cmp {
                        CmpOp::EqF | CmpOp::UnordEqF => d::OP_V_CMP_EQ_F64,
                        CmpOp::NeF => d::OP_V_CMP_LG_F64,
                        CmpOp::UnordNeF => d::OP_V_CMP_NEQ_F64,
                        CmpOp::LtF | CmpOp::UnordLtF => d::OP_V_CMP_LT_F64,
                        CmpOp::LeF | CmpOp::UnordLeF => d::OP_V_CMP_LE_F64,
                        CmpOp::GtF | CmpOp::UnordGtF => d::OP_V_CMP_GT_F64,
                        CmpOp::GeF | CmpOp::UnordGeF => d::OP_V_CMP_GE_F64,
                        _ => return Err(no_form("double", cmp)),
                    },
                    CmpOp::EqI32 => d::OP_V_CMP_EQ_I32,
                    CmpOp::NeI32 => d::OP_V_CMP_NE_I32,
                    CmpOp::LtI32 => d::OP_V_CMP_LT_I32,
                    CmpOp::LeI32 => d::OP_V_CMP_LE_I32,
                    CmpOp::GtI32 => d::OP_V_CMP_GT_I32,
                    CmpOp::GeI32 => d::OP_V_CMP_GE_I32,
                    CmpOp::EqU32 => d::OP_V_CMP_EQ_U32,
                    CmpOp::NeU32 => d::OP_V_CMP_NE_U32,
                    CmpOp::LtU32 => d::OP_V_CMP_LT_U32,
                    CmpOp::LeU32 => d::OP_V_CMP_LE_U32,
                    CmpOp::GtU32 => d::OP_V_CMP_GT_U32,
                    CmpOp::GeU32 => d::OP_V_CMP_GE_U32,
                    CmpOp::EqF => d::OP_V_CMP_EQ_F32,
                    CmpOp::NeF => d::OP_V_CMP_LG_F32,
                    CmpOp::LtF => d::OP_V_CMP_LT_F32,
                    CmpOp::LeF => d::OP_V_CMP_LE_F32,
                    CmpOp::GtF => d::OP_V_CMP_GT_F32,
                    CmpOp::GeF => d::OP_V_CMP_GE_F32,
                    CmpOp::UnordEqF => d::OP_V_CMP_EQ_F32,
                    CmpOp::UnordNeF => d::OP_V_CMP_NEQ_F32,
                    CmpOp::UnordLtF => d::OP_V_CMP_LT_F32,
                    CmpOp::UnordLeF => d::OP_V_CMP_LE_F32,
                    CmpOp::UnordGtF => d::OP_V_CMP_GT_F32,
                    CmpOp::UnordGeF => d::OP_V_CMP_GE_F32,
                };
                // The VOP3 form writes the mask to any sgpr and takes any operand mix.
                self.emit_vop3(
                    vopc_op,
                    sd.enc() as u8,
                    sa,
                    sb,
                    Src::imm_u32(0),
                    Vop3Mods::default(),
                );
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
                    let op = d::OP_V_CNDMASK_B32 + d::VOP3_FROM_VOP2;
                    self.asm.vop3(op, vd, sf, st, sc, Vop3Mods::default());
                } else {
                    let (st, sf) = (self.src_of(if_true)?, self.src_of(if_false)?);
                    let sd = Sdst::Sgpr(self.sgpr(d)?);
                    let op = over(&SOP2, d::OP_S_CSELECT_B32, self.func.info(d).width)?;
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
                let sbase = self.sgpr(base)?;
                let buffer = self.func.info(base).width == 4;
                let soff = match soffset {
                    Some(s) => Sdst::Sgpr(self.sgpr(s)?),
                    None => Sdst::Null,
                };
                let sdst = self.sgpr(Self::need_dst(dst, "SLoad")?)?;
                let smem_op = match (buffer, part, width) {
                    (false, Part::Dwords, 8) => d::OP_S_LOAD_B256,
                    (false, Part::Dwords, 16) => d::OP_S_LOAD_B512,
                    (true, Part::Dwords, 8) => d::OP_S_BUFFER_LOAD_B256,
                    (true, Part::Dwords, 16) => d::OP_S_BUFFER_LOAD_B512,
                    (false, ..) => moving(part, width, "SMEM load", S_LOAD)?,
                    (true, ..) => moving(part, width, "SMEM buffer load", S_BUFFER_LOAD)?,
                };
                let cpol = cpol(coherent);
                self.asm.smem_load(smem_op, sdst, sbase, offset, soff, cpol);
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
                let i = VBuffer {
                    op: sized(width, "buffer format load", &BUFFER_LOAD_FORMAT)?,
                    vdata: self.vdst(dst, "BufferLoadFormat")?,
                    vaddr: self.vgpr(vindex)?,
                    srsrc: self.sgpr(rsrc)?,
                    offset,
                    idxen: true,
                    ..VBuffer::default()
                };
                self.asm.vbuffer(i);
            }
            Op::BufferStoreFormat {
                rsrc,
                vindex,
                soffset,
                data,
                offset,
                coherent,
            } => {
                let i = VBuffer {
                    op: d::OP_BUFFER_STORE_FORMAT_XYZW,
                    vdata: self.vgpr(data)?,
                    vaddr: self.vgpr(vindex)?,
                    srsrc: self.sgpr(rsrc)?,
                    soffset: Sdst::Sgpr(self.sgpr(soffset)?),
                    offset,
                    offen: false,
                    idxen: true,
                    cpol: cpol(coherent),
                };
                self.asm.vbuffer(i);
            }
            Op::ImageLoad {
                op,
                rsrc,
                ref coords,
                dim,
                dmask,
                coherent,
            } => {
                let i = VImage {
                    op,
                    vdata: self.vdst(dst, "ImageLoad")?,
                    vaddrs: self.coords(coords)?,
                    srsrc: self.sgpr(rsrc)?,
                    dmask,
                    dim,
                    cpol: cpol(coherent),
                };
                self.asm.vimage(i);
            }
            Op::ImageStore {
                rsrc,
                ref coords,
                data,
                dim,
                dmask,
                coherent,
            } => {
                let i = VImage {
                    op: d::OP_IMAGE_STORE,
                    vdata: self.vgpr(data)?,
                    vaddrs: self.coords(coords)?,
                    srsrc: self.sgpr(rsrc)?,
                    dmask,
                    dim,
                    cpol: cpol(coherent),
                };
                self.asm.vimage(i);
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
                let i = VImage {
                    op: image_atomic(op),
                    vdata,
                    vaddrs: self.coords(coords)?,
                    srsrc: self.sgpr(rsrc)?,
                    dmask: (1 << op.dwords()) - 1,
                    dim,
                    cpol,
                };
                self.copy_vgpr_range(vdata, from, op.dwords());
                self.asm.vimage(i);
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
                let i = VSample {
                    op,
                    vdata: self.vdst(dst, "ImageSample")?,
                    vaddrs: self.coords(coords)?,
                    srsrc: self.sgpr(rsrc)?,
                    ssamp: self.sgpr(samp)?,
                    dmask,
                    dim,
                };
                self.asm.vsample(i);
            }
            Op::Derivative { src, sub, spread } => {
                let s = self.vgpr(src)?;
                let vd = self.vdst(dst, "Derivative")?;
                self.asm.vop2_dpp(d::OP_V_SUBREV_F32, vd, s, s, sub);
                self.asm.vop1_dpp(d::OP_V_MOV_B32, vd, vd, spread);
            }
            Op::ExecWqm => self.asm.sop1(d::OP_S_WQM_B32, Sdst::ExecLo, Src::ExecLo),
            Op::SetM0(s) => {
                let ss = self.src_of(s)?;
                self.emit_s_mov(Sdst::M0, ss);
            }
            Op::LdsParamLoad { attr, chan } => {
                let vd = self.vdst(dst, "LdsParamLoad")?;
                self.asm.lds_param_load(vd, attr, chan, 0, false);
                self.asm.vop1_dpp(d::OP_V_MOV_B32, vd, vd, 0x00);
            }
            Op::LdsParamRaw { attr, chan } => {
                let vd = self.vdst(dst, "LdsParamRaw")?;
                self.asm.lds_param_load(vd, attr, chan, 0, false);
            }
            Op::VInterpP10 { p, i } => {
                // `v_interp_inreg` encodes `wait_exp: 0`, draining `expcnt` before operands.
                let vp = self.vgpr(p)?;
                let vi = self.vgpr(i)?;
                let vd = self.vdst(dst, "VInterpP10")?;
                self.asm
                    .v_interp_inreg(d::OP_V_INTERP_P10_F32, vd, vp, vi, vp);
            }
            Op::VInterpP2 { p, j, acc } => {
                // `v_interp_inreg` encodes `wait_exp: 0`, draining `expcnt` before operands.
                let vp = self.vgpr(p)?;
                let vj = self.vgpr(j)?;
                let vacc = self.vgpr(acc)?;
                let vd = self.vdst(dst, "VInterpP2")?;
                self.asm
                    .v_interp_inreg(d::OP_V_INTERP_P2_F32, vd, vp, vj, vacc);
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
                self.asm.exp(dest, vsrcs, enabled_mask, done, false);
            }
            Op::GlobalAtomic {
                op,
                base,
                addr,
                data,
                offset,
            } => {
                let (vdst, cpol) = match dst {
                    Some(d) => (self.vgpr(d)?, Cpol::ATOMIC_RETURN),
                    None => (0, Cpol::DEFAULT),
                };
                let i = VGlobal {
                    op: global_atomic(op),
                    vdst,
                    vaddr: self.vgpr(addr)?,
                    vsrc: self.vgpr(data)?,
                    saddr: self.base(base)?,
                    offset,
                    cpol,
                };
                self.asm.vglobal(i);
            }
            Op::GlobalLoad {
                base,
                addr,
                offset,
                width,
                part,
                coherent,
            } => {
                let i = VGlobal {
                    op: moving(part, width, "global load", GLOBAL_LOAD)?,
                    vdst: self.vdst(dst, "GlobalLoad")?,
                    vaddr: self.vgpr(addr)?,
                    vsrc: 0,
                    saddr: self.base(base)?,
                    offset,
                    cpol: cpol(coherent),
                };
                self.asm.vglobal(i);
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
                let i = VGlobal {
                    op: moving(part, width, "global store", GLOBAL_STORE)?,
                    vdst: 0,
                    vaddr: self.vgpr(addr)?,
                    vsrc: self.vgpr(data)?,
                    saddr: self.base(base)?,
                    offset,
                    cpol: cpol(coherent),
                };
                self.asm.vglobal(i);
            }
            Op::ScratchLoad {
                voff,
                offset,
                width,
                part,
            } => {
                let i = VScratch {
                    op: moving(part, width, "scratch load", SCRATCH_LOAD)?,
                    vdst: self.vdst(dst, "ScratchLoad")?,
                    vaddr: voff.map(|v| self.vgpr(v)).transpose()?,
                    offset,
                    ..VScratch::default()
                };
                self.asm.vscratch(i);
            }
            Op::ScratchStore {
                voff,
                data,
                offset,
                width,
                part,
            } => {
                let i = VScratch {
                    op: moving(part, width, "scratch store", SCRATCH_STORE)?,
                    vaddr: voff.map(|v| self.vgpr(v)).transpose()?,
                    vsrc: self.vgpr(data)?,
                    offset,
                    ..VScratch::default()
                };
                self.asm.vscratch(i);
            }
            Op::DsLoad {
                vaddr,
                offset,
                width,
                part,
            } => {
                let op = moving(part, width, "LDS load", DS_LOAD)?;
                let (vd, va) = (self.vdst(dst, "DsLoad")?, self.vgpr(vaddr)?);
                self.asm.ds(op, vd, va, [0; 2], offset);
            }
            Op::Bpermute { addr, data } => {
                let (vd, va) = (self.vdst(dst, "Bpermute")?, self.vgpr(addr)?);
                let data = [self.vgpr(data)?, 0];
                self.asm.ds(d::OP_DS_BPERMUTE_B32, vd, va, data, 0);
            }
            Op::DsStore {
                vaddr,
                data,
                offset,
                width,
                part,
            } => {
                let op = moving(part, width, "LDS store", DS_STORE)?;
                let (va, data) = (self.vgpr(vaddr)?, [self.vgpr(data)?, 0]);
                self.asm.ds(op, 0, va, data, offset);
            }
            Op::DsAtomic {
                op,
                vaddr,
                data,
                offset,
            } => {
                let (vd, va) = (self.vdst(dst, "DsAtomic")?, self.vgpr(vaddr)?);
                let from = self.vgpr(data)?;
                // Only compare-and-swap reads a second data register; llvm rejects non-zero on the rest.
                let second = if op.dwords() > 1 { from + 1 } else { 0 };
                self.asm.ds(ds_atomic(op), vd, va, [from, second], offset);
            }

            // aco waits the same counters out at a memory barrier
            // (`aco_insert_waitcnt.cpp`, `setup_barrier`), per storage class;
            // this waits for all of them.
            Op::Barrier { meet } => {
                self.asm.drain();
                if meet {
                    self.asm
                        .sop1(d::OP_S_BARRIER_SIGNAL, Sdst::Sgpr(0), BARRIER_WORKGROUP_SRC);
                    self.asm.sopp(d::OP_S_BARRIER_WAIT, BARRIER_WORKGROUP_IMM);
                }
            }
            Op::ExecSaveAnd(mask) => {
                let sm = self.src_of(mask)?;
                let sd = self.sdst(dst, "ExecSaveAnd")?;
                let op = self.on_lanes(&SOP1, d::OP_S_AND_SAVEEXEC_B32)?;
                self.asm.sop1(op, sd, sm);
            }
            Op::ExecSet(mask) => {
                let ss = self.src_of(mask)?;
                let op = self.on_lanes(&SOP1, d::OP_S_MOV_B32)?;
                self.asm.sop1(op, Sdst::ExecLo, ss);
            }
            Op::ExecOr(mask) => {
                let ss = self.src_of(mask)?;
                let op = self.on_lanes(&SOP2, d::OP_S_OR_B32)?;
                self.emit_sop2(op, Sdst::ExecLo, Src::ExecLo, ss);
            }
            Op::ExecMaskOff(mask) => {
                let sm = self.src_of(mask)?;
                let op = self.on_lanes(&SOP2, d::OP_S_AND_NOT1_B32)?;
                self.emit_sop2(op, Sdst::ExecLo, Src::ExecLo, sm);
            }
            Op::ExecRead => {
                let sd = self.sdst(dst, "ExecRead")?;
                let op = self.on_lanes(&SOP1, d::OP_S_MOV_B32)?;
                self.asm.sop1(op, sd, Src::ExecLo);
            }
        }
        Ok(())
    }

    fn raw_buffer(
        &mut self,
        op: u32,
        vdata: u8,
        vaddr: Option<u8>,
        rsrc: Val,
        offset: u32,
        cpol: Cpol,
    ) -> Result<(), CompileError> {
        let srsrc = self.sgpr(rsrc)?;
        self.asm.vbuffer(VBuffer {
            op,
            vdata,
            vaddr: vaddr.unwrap_or(0),
            srsrc,
            offset,
            offen: vaddr.is_some(),
            cpol,
            ..VBuffer::default()
        });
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
    fn emit_v_sub(&mut self, sub: u32, subrev: u32, vd: u8, a: Src, b: Src) {
        if let Some(vb) = b.vgpr_index() {
            self.asm.vop2(sub, vd, a, vb);
        } else if let Some(va) = a.vgpr_index() {
            self.asm.vop2(subrev, vd, b, va);
        } else {
            let zero = Src::imm_u32(0);
            self.emit_vop3(sub + d::VOP3_FROM_VOP2, vd, a, b, zero, Vop3Mods::default());
        }
    }
}

const S_LOAD: Row = [
    d::OP_S_LOAD_B32,
    d::OP_S_LOAD_B64,
    d::OP_S_LOAD_B96,
    d::OP_S_LOAD_B128,
    d::OP_S_LOAD_U16,
    d::OP_S_LOAD_U8,
];
const S_BUFFER_LOAD: Row = [
    d::OP_S_BUFFER_LOAD_B32,
    d::OP_S_BUFFER_LOAD_B64,
    d::OP_S_BUFFER_LOAD_B96,
    d::OP_S_BUFFER_LOAD_B128,
    d::OP_S_BUFFER_LOAD_U16,
    d::OP_S_BUFFER_LOAD_U8,
];
const BUFFER_LOAD: Row = [
    d::OP_BUFFER_LOAD_B32,
    d::OP_BUFFER_LOAD_B64,
    d::OP_BUFFER_LOAD_B96,
    d::OP_BUFFER_LOAD_B128,
    d::OP_BUFFER_LOAD_U16,
    d::OP_BUFFER_LOAD_U8,
];
const BUFFER_STORE: Row = [
    d::OP_BUFFER_STORE_B32,
    d::OP_BUFFER_STORE_B64,
    d::OP_BUFFER_STORE_B96,
    d::OP_BUFFER_STORE_B128,
    d::OP_BUFFER_STORE_B16,
    d::OP_BUFFER_STORE_B8,
];
const BUFFER_LOAD_FORMAT: [u32; 4] = [
    d::OP_BUFFER_LOAD_FORMAT_X,
    d::OP_BUFFER_LOAD_FORMAT_XY,
    d::OP_BUFFER_LOAD_FORMAT_XYZ,
    d::OP_BUFFER_LOAD_FORMAT_XYZW,
];
const GLOBAL_LOAD: Row = [
    d::OP_GLOBAL_LOAD_B32,
    d::OP_GLOBAL_LOAD_B64,
    d::OP_GLOBAL_LOAD_B96,
    d::OP_GLOBAL_LOAD_B128,
    d::OP_GLOBAL_LOAD_U16,
    d::OP_GLOBAL_LOAD_U8,
];
const GLOBAL_STORE: Row = [
    d::OP_GLOBAL_STORE_B32,
    d::OP_GLOBAL_STORE_B64,
    d::OP_GLOBAL_STORE_B96,
    d::OP_GLOBAL_STORE_B128,
    d::OP_GLOBAL_STORE_B16,
    d::OP_GLOBAL_STORE_B8,
];
const SCRATCH_LOAD: Row = [
    d::OP_SCRATCH_LOAD_B32,
    d::OP_SCRATCH_LOAD_B64,
    d::OP_SCRATCH_LOAD_B96,
    d::OP_SCRATCH_LOAD_B128,
    d::OP_SCRATCH_LOAD_U16,
    d::OP_SCRATCH_LOAD_U8,
];
const SCRATCH_STORE: Row = [
    d::OP_SCRATCH_STORE_B32,
    d::OP_SCRATCH_STORE_B64,
    d::OP_SCRATCH_STORE_B96,
    d::OP_SCRATCH_STORE_B128,
    d::OP_SCRATCH_STORE_B16,
    d::OP_SCRATCH_STORE_B8,
];
const DS_LOAD: Row = [
    d::OP_DS_LOAD_B32,
    d::OP_DS_LOAD_B64,
    d::OP_DS_LOAD_B96,
    d::OP_DS_LOAD_B128,
    d::OP_DS_LOAD_U16,
    d::OP_DS_LOAD_U8,
];
const DS_STORE: Row = [
    d::OP_DS_STORE_B32,
    d::OP_DS_STORE_B64,
    d::OP_DS_STORE_B96,
    d::OP_DS_STORE_B128,
    d::OP_DS_STORE_B16,
    d::OP_DS_STORE_B8,
];

/// The ops that move one to four dwords, then a half, then a byte.
type Row = [u32; 6];

fn moving(part: Part, width: u8, what: &str, row: Row) -> Result<u32, CompileError> {
    match part {
        Part::Dwords => sized(width, what, &row[..4]),
        Part::Half => Ok(row[4]),
        Part::Byte => Ok(row[5]),
    }
}

fn sized(width: u8, what: &str, ops: &[u32]) -> Result<u32, CompileError> {
    let op = usize::from(width).checked_sub(1).and_then(|k| ops.get(k));
    op.copied()
        .ok_or_else(|| CompileError::new(format!("unsupported {what} width {width}")))
}

fn buffer_atomic(op: BufAtomic) -> u32 {
    match op {
        BufAtomic::Swap => d::OP_BUFFER_ATOMIC_SWAP_B32,
        BufAtomic::Cmpswap => d::OP_BUFFER_ATOMIC_CMPSWAP_B32,
        BufAtomic::AddU32 => d::OP_BUFFER_ATOMIC_ADD_U32,
        BufAtomic::SubU32 => d::OP_BUFFER_ATOMIC_SUB_U32,
        BufAtomic::MinI32 => d::OP_BUFFER_ATOMIC_MIN_I32,
        BufAtomic::MaxI32 => d::OP_BUFFER_ATOMIC_MAX_I32,
        BufAtomic::MinU32 => d::OP_BUFFER_ATOMIC_MIN_U32,
        BufAtomic::MaxU32 => d::OP_BUFFER_ATOMIC_MAX_U32,
        BufAtomic::And => d::OP_BUFFER_ATOMIC_AND_B32,
        BufAtomic::Or => d::OP_BUFFER_ATOMIC_OR_B32,
        BufAtomic::Xor => d::OP_BUFFER_ATOMIC_XOR_B32,
    }
}

fn global_atomic(op: Atomic) -> u32 {
    match op {
        Atomic::Dword(BufAtomic::Swap) => d::OP_GLOBAL_ATOMIC_SWAP_B32,
        Atomic::Dword(BufAtomic::Cmpswap) => d::OP_GLOBAL_ATOMIC_CMPSWAP_B32,
        Atomic::Dword(BufAtomic::AddU32) => d::OP_GLOBAL_ATOMIC_ADD_U32,
        Atomic::Dword(BufAtomic::SubU32) => d::OP_GLOBAL_ATOMIC_SUB_U32,
        Atomic::Dword(BufAtomic::MinI32) => d::OP_GLOBAL_ATOMIC_MIN_I32,
        Atomic::Dword(BufAtomic::MaxI32) => d::OP_GLOBAL_ATOMIC_MAX_I32,
        Atomic::Dword(BufAtomic::MinU32) => d::OP_GLOBAL_ATOMIC_MIN_U32,
        Atomic::Dword(BufAtomic::MaxU32) => d::OP_GLOBAL_ATOMIC_MAX_U32,
        Atomic::Dword(BufAtomic::And) => d::OP_GLOBAL_ATOMIC_AND_B32,
        Atomic::Dword(BufAtomic::Or) => d::OP_GLOBAL_ATOMIC_OR_B32,
        Atomic::Dword(BufAtomic::Xor) => d::OP_GLOBAL_ATOMIC_XOR_B32,
        Atomic::OrderedAddB64 => d::OP_GLOBAL_ATOMIC_ORDERED_ADD_B64,
    }
}

fn ds_atomic(op: BufAtomic) -> u32 {
    match op {
        BufAtomic::Swap => d::OP_DS_STOREXCHG_RTN_B32,
        BufAtomic::Cmpswap => d::OP_DS_CMPSTORE_RTN_B32,
        BufAtomic::AddU32 => d::OP_DS_ADD_RTN_U32,
        BufAtomic::SubU32 => d::OP_DS_SUB_RTN_U32,
        BufAtomic::MinI32 => d::OP_DS_MIN_RTN_I32,
        BufAtomic::MaxI32 => d::OP_DS_MAX_RTN_I32,
        BufAtomic::MinU32 => d::OP_DS_MIN_RTN_U32,
        BufAtomic::MaxU32 => d::OP_DS_MAX_RTN_U32,
        BufAtomic::And => d::OP_DS_AND_RTN_B32,
        BufAtomic::Or => d::OP_DS_OR_RTN_B32,
        BufAtomic::Xor => d::OP_DS_XOR_RTN_B32,
    }
}

fn image_atomic(op: BufAtomic) -> u32 {
    match op {
        BufAtomic::Swap => d::OP_IMAGE_ATOMIC_SWAP,
        BufAtomic::Cmpswap => d::OP_IMAGE_ATOMIC_CMPSWAP,
        BufAtomic::AddU32 => d::OP_IMAGE_ATOMIC_ADD_UINT,
        BufAtomic::SubU32 => d::OP_IMAGE_ATOMIC_SUB_UINT,
        BufAtomic::MinI32 => d::OP_IMAGE_ATOMIC_MIN_INT,
        BufAtomic::MaxI32 => d::OP_IMAGE_ATOMIC_MAX_INT,
        BufAtomic::MinU32 => d::OP_IMAGE_ATOMIC_MIN_UINT,
        BufAtomic::MaxU32 => d::OP_IMAGE_ATOMIC_MAX_UINT,
        BufAtomic::And => d::OP_IMAGE_ATOMIC_AND,
        BufAtomic::Or => d::OP_IMAGE_ATOMIC_OR,
        BufAtomic::Xor => d::OP_IMAGE_ATOMIC_XOR,
    }
}

fn cpol(coherent: bool) -> Cpol {
    if coherent {
        Cpol::DEVICE_COHERENT
    } else {
        Cpol::DEFAULT
    }
}

type Twin = (u32, u32);

const SOP1: [Twin; 6] = [
    (d::OP_S_MOV_B32, d::OP_S_MOV_B64),
    (d::OP_S_NOT_B32, d::OP_S_NOT_B64),
    (d::OP_S_AND_SAVEEXEC_B32, d::OP_S_AND_SAVEEXEC_B64),
    (d::OP_S_CTZ_I32_B32, d::OP_S_CTZ_I32_B64),
    (d::OP_S_CLZ_I32_U32, d::OP_S_CLZ_I32_U64),
    (d::OP_S_BCNT1_I32_B32, d::OP_S_BCNT1_I32_B64),
];

const SOP2: [Twin; 7] = [
    (d::OP_S_AND_B32, d::OP_S_AND_B64),
    (d::OP_S_OR_B32, d::OP_S_OR_B64),
    (d::OP_S_XOR_B32, d::OP_S_XOR_B64),
    (d::OP_S_AND_NOT1_B32, d::OP_S_AND_NOT1_B64),
    (d::OP_S_CSELECT_B32, d::OP_S_CSELECT_B64),
    (d::OP_S_LSHL_B32, d::OP_S_LSHL_B64),
    (d::OP_S_LSHR_B32, d::OP_S_LSHR_B64),
];

const SOPC: [Twin; 2] = [
    (d::OP_S_CMP_EQ_U32, d::OP_S_CMP_EQ_U64),
    (d::OP_S_CMP_LG_U32, d::OP_S_CMP_LG_U64),
];

fn over(twins: &[Twin], op: u32, dwords: u8) -> Result<u32, CompileError> {
    match (dwords, twins.iter().find(|t| t.0 == op)) {
        (1, _) => Ok(op),
        (2, Some(t)) => Ok(t.1),
        _ => Err(CompileError::new(format!(
            "gfx12 emit: no scalar form of opcode {op} over {dwords} registers"
        ))),
    }
}

fn no_form(bank: &str, op: impl core::fmt::Debug) -> CompileError {
    CompileError::new(format!("gfx12 emit: {op:?} has no {bank} form"))
}
