use alloc::vec::Vec;
use alloc::{format, vec};

use super::stage::{Located, UserSgprs, entry_point, located};
use super::xfb::{Capture, Source, Wave};
use super::{LowerCtx, LoweredVal, LoweredVertex, Ptr, analyze, reach};
use crate::gfx12::encode::{EXP_POS0, EXP_PRIM};
use crate::ir::{BinOp, BlockId, CmpOp, Function, Op, Term, Val, ValInfo};
use crate::record::{
    CompileError, MAX_GRAPHICS_USER_SGPRS, PipelineLayoutDesc, VERTEX_ENTRY_DWORDS, VertexUserData,
};
use crate::spirv::{SpvModule, SpvType};
use crate::spirv_defs as spv;

pub fn lower_vertex(
    spv: &SpvModule,
    entry_name: &str,
    layout: &PipelineLayoutDesc,
    rows: u8,
    primitive_id: bool,
) -> Result<LoweredVertex, CompileError> {
    let (ep, spv_fn) = entry_point(spv, spv::EXEC_MODEL_VERTEX, "vertex", entry_name)?;
    let analysis = analyze(spv, reach(spv, spv_fn)?)?;
    let referenced_ids = &analysis.referenced;
    let capture = Capture::parse(spv, ep.func_id, referenced_ids)?;

    let mut sgprs = UserSgprs::default();
    let mut uses_instance_index = false;
    let mut uses_view_index = false;
    let mut input_locs: Vec<Located> = Vec::new();
    let mut output_locs: Vec<Located> = Vec::new();

    for gvar in spv.globals.iter().flatten() {
        let gid = gvar.id;
        if !referenced_ids[gid as usize] {
            continue;
        }
        let dec = spv.decoration(gid);
        let pointee = match spv.ty(gvar.ptr_ty) {
            Some(SpvType::Pointer { pointee, .. }) => *pointee,
            _ => continue,
        };
        sgprs.note_global(gvar.storage, dec)?;
        match gvar.storage {
            spv::STORAGE_INPUT => {
                if let Some(bi) = dec.and_then(|d| d.builtin) {
                    match bi {
                        spv::BUILTIN_INSTANCEINDEX => uses_instance_index = true,
                        spv::BUILTIN_VIEWINDEX => uses_view_index = true,
                        _ => {}
                    }
                } else {
                    input_locs.append(&mut located(spv, "vertex input", gid, pointee)?);
                }
            }
            spv::STORAGE_OUTPUT if dec.and_then(|d| d.builtin).is_none() => {
                output_locs.append(&mut located(spv, "vertex output", gid, pointee)?);
            }
            _ => {}
        }
    }
    input_locs.sort_by_key(|spec| spec.location);
    output_locs.sort_by_key(|spec| spec.location);

    let inputs_mask = input_locs
        .iter()
        .fold(0u32, |m, spec| m | (1u32 << spec.location));
    // Variables may share a location, each with components of its own.
    let mut outputs: Vec<u8> = output_locs.iter().map(|spec| spec.location).collect();
    outputs.dedup();
    let has_inputs = inputs_mask != 0;
    // A primitive's parameters come after its vertices', of which the card
    // takes there to be one at least (`radv_set_vs_output_param`).
    let prim_param = primitive_id.then(|| outputs.len().max(1) as u8);
    let has_outputs = !outputs.is_empty() || primitive_id;
    let uses_instance_id = uses_instance_index || has_inputs;

    // SPI_SHADER_USER_DATA_GS_0..31, which the hardware loads into s8..s39.
    // The attribute ring's descriptor is four dwords and must be 4-aligned, so it goes first.
    let attr_ring = has_outputs.then(|| sgprs.take(4));
    let sets = sgprs.sets();
    let vertex_table = has_inputs.then(|| sgprs.take_va());
    let base_vertex = sgprs.take(1);
    let base_instance = uses_instance_id.then(|| sgprs.take(1));
    let view_index = uses_view_index.then(|| sgprs.take(1));
    let xfb = (!capture.dwords.is_empty()).then(|| sgprs.take_va());
    let push = sgprs.push(
        layout.push_bytes,
        MAX_GRAPHICS_USER_SGPRS,
        "vertex ",
        "SPI_SHADER_USER_DATA_GS",
    )?;
    let ud = VertexUserData {
        attr_ring,
        sets,
        push,
        vertex_table,
        base_vertex,
        base_instance,
        view_index,
        xfb,
        count: sgprs.next,
    };

    // Hardware preloads s0..s7 + user_sgprs; v0..v3 (or v0..v4 with instance_id).
    let min_sgprs = 8 + ud.count as u32;
    let min_vgprs = if uses_instance_id { 5 } else { 4 };
    let mut func = Function::new(8, min_sgprs, min_vgprs);
    func.lds_bytes = capture.lds_bytes();

    let mut ctx = LowerCtx::new(
        spv,
        spv_fn,
        layout,
        &mut func,
        analysis,
        Vec::new(),
        ud.push,
    );
    ctx.rows = (rows > 0).then_some(0);
    ctx.most_rows = rows;
    ctx.lower_vertex_entry(&ud, &input_locs, &output_locs, &capture, prim_param)?;
    ctx.settle_phis();

    Ok(LoweredVertex {
        func,
        user_data: ud,
        inputs: inputs_mask,
        outputs,
        prim_param,
        uses_instance_id,
        subgroup_verts: capture.subgroup_verts(),
    })
}

struct VertexAttrRsrc<'a> {
    shares: &'a [Located],
    rsrc: Val,
    step: Val,
}

impl LowerCtx<'_> {
    /// The index an attribute is fetched at (the spec's vertex input
    /// address calculation): the vertex's, or for one that steps per
    /// instance, the first instance's plus the instance's place in the
    /// draw divided by the binding's divisor, by the entry's `step` words.
    fn attribute_index(
        &mut self,
        blk: BlockId,
        step: Val,
        vertex: Val,
        iid: Val,
        base: Val,
    ) -> Val {
        let mut word = |k| self.func.emit(blk, ValInfo::S1, Op::Extract(step, k));
        let multiplier = word(0);
        let increment = word(1);
        let shift = word(2);
        let per_instance = word(3);
        let mut bin = |op, a, b| self.func.emit(blk, ValInfo::V1, Op::Bin(op, a, b));
        let n = bin(BinOp::Add, iid, increment);
        let q = bin(BinOp::MulHiU, n, multiplier);
        let q = bin(BinOp::Lshr, q, shift);
        let instance = bin(BinOp::Add, q, base);
        let zero = self.emit_const_s(blk, 0);
        let stepped = Op::Cmp(CmpOp::NeU32, per_instance, zero);
        let stepped = self.func.emit(blk, ValInfo::SCC, stepped);
        let all = self.emit_const_s(blk, u32::MAX);
        let lanes = Op::Select {
            cond: stepped,
            if_true: all,
            if_false: zero,
        };
        let lanes = self.func.emit(blk, self.func.vcc(), lanes);
        let pick = Op::Select {
            cond: lanes,
            if_false: vertex,
            if_true: instance,
        };
        self.func.emit(blk, ValInfo::V1, pick)
    }

    fn lower_vertex_entry(
        &mut self,
        ud: &VertexUserData,
        input_locs: &[Located],
        output_locs: &[Located],
        cap: &Capture,
        prim_param: Option<u8>,
    ) -> Result<(), CompileError> {
        let entry = self.func.new_block();
        self.entry_blk = entry;
        let es_setup_blk = self.func.new_block();
        let prim_check_blk = self.func.new_block();
        let prim_blk = self.func.new_block();
        let end_blk = self.func.new_block();
        self.func.blocks[end_blk.0].term = Term::EndPgm;

        // Hardware preloaded system registers on GFX12 NGG merged ES+GS:
        // s3 = merged_wave_info, s5 = gs_attr_offset, v0 = packed passthrough prim,
        // v3 = vertex_id, v4 = instance_id.
        let merged_info = self.func.emit(entry, ValInfo::S1, Op::SysSgpr(3));
        let gs_attr_off = if ud.attr_ring.is_some() {
            Some(self.func.emit(entry, ValInfo::S1, Op::SysSgpr(5)))
        } else {
            None
        };
        let prim_v0 = self.func.emit(entry, ValInfo::V1, Op::SysVgpr(0));
        let prim_id =
            prim_param.map(|slot| (slot, self.func.emit(entry, ValInfo::V1, Op::SysVgpr(1))));
        let raw_vid = self.func.emit(entry, ValInfo::V1, Op::SysVgpr(3));
        let raw_iid = if ud.base_instance.is_some() {
            Some(self.func.emit(entry, ValInfo::V1, Op::SysVgpr(4)))
        } else {
            None
        };

        let attr_ring_rsrc = ud.attr_ring.map(|s| {
            self.func
                .emit(entry, ValInfo::S4, Op::UserSgpr { idx: s, width: 4 })
        });
        self.emit_common_user_sgprs(entry, &ud.sets, ud.push);
        self.view_index = ud.view_index.map(|s| {
            self.func
                .emit(entry, ValInfo::S1, Op::UserSgpr { idx: s, width: 1 })
        });
        let vtx_table_va = ud.vertex_table.map(|s| {
            self.func
                .emit(entry, ValInfo::S2, Op::UserSgpr { idx: s, width: 2 })
        });
        let base_vertex_sgpr = self.func.emit(
            entry,
            ValInfo::S1,
            Op::UserSgpr {
                idx: ud.base_vertex,
                width: 1,
            },
        );
        let base_instance_sgpr = ud.base_instance.map(|s| {
            self.func
                .emit(entry, ValInfo::S1, Op::UserSgpr { idx: s, width: 1 })
        });

        self.register_common_globals()?;

        // Each location's entry: its descriptor, then how it steps.
        let mut vtx_rsrcs = Vec::with_capacity(input_locs.len());
        if let Some(vt_va) = vtx_table_va {
            for shares in input_locs.chunk_by(|a, b| a.location == b.location) {
                let at = i32::from(shares[0].location) * VERTEX_ENTRY_DWORDS as i32 * 4;
                let mut load = |offset| {
                    self.func.emit(
                        entry,
                        ValInfo::S4,
                        Op::SLoad {
                            base: vt_va,
                            soffset: None,
                            offset,
                            width: 4,
                            part: crate::ir::Part::Dwords,
                            coherent: false,
                        },
                    )
                };
                let rsrc = load(at);
                let step = load(at + 16);
                vtx_rsrcs.push(VertexAttrRsrc { shares, rsrc, step });
            }
        }

        // Vertices first: lanes below the vertex count run the body and
        // export a position. The primitive export comes last, as mesa
        // orders it on gfx11 and later (`has_ngg_early_prim_export`); a
        // primitive exported first, with `done`, leaves the vertices'
        // positions unsent and nothing is rasterized. With
        // `PRIMGEN_PASSTHRU_NO_MSG` no `GS_ALLOC_REQ` message is sent.
        //
        // The wave's lanes are given by the counts, not by the exec it
        // launches with: on the card that is one lane (seen on navi 48), and a
        // compare under it would leave every other vertex unexported. So
        // exec holds every lane before the counts are compared, as mesa sets
        // it from the counts alone (`s_bfm_b64` into exec).
        let all = self.emit_const_s(entry, u32::MAX);
        self.func.emit_void(entry, Op::ExecSet(all));
        let lane = self.func.emit(entry, ValInfo::V1, Op::LaneId);
        let feed = ud
            .xfb
            .map(|table| self.load_feed(entry, cap, table, merged_info, lane));
        let num_es = self.func.emit(
            entry,
            ValInfo::S1,
            Op::BfeU32 {
                src: merged_info,
                offset: 0,
                width: 8,
            },
        );
        let is_es = self
            .func
            .emit(entry, self.func.vcc(), Op::Cmp(CmpOp::LtU32, lane, num_es));
        let wave_exec = self
            .func
            .emit(entry, self.func.mask(), Op::ExecSaveAnd(is_es));
        self.sealed.insert(entry);

        let vtx_idx = self.func.emit(
            es_setup_blk,
            ValInfo::V1,
            Op::Bin(BinOp::Add, raw_vid, base_vertex_sgpr),
        );
        self.vs_vertex_index = Some(vtx_idx);

        if let (Some(ri), Some(bi)) = (raw_iid, base_instance_sgpr) {
            let v = Op::Bin(BinOp::Add, ri, bi);
            self.vs_instance_index = Some(self.func.emit(es_setup_blk, ValInfo::V1, v));
        }

        for VertexAttrRsrc { shares, rsrc, step } in vtx_rsrcs {
            let width = shares
                .iter()
                .map(|s| s.component + s.comps)
                .max()
                .unwrap_or(1) as u8;
            let idx = match (raw_iid, base_instance_sgpr) {
                (Some(iid), Some(base)) => {
                    self.attribute_index(es_setup_blk, step, vtx_idx, iid, base)
                }
                _ => vtx_idx,
            };
            let loaded = self.func.emit(
                es_setup_blk,
                ValInfo::vgpr(width),
                Op::BufferLoadFormat {
                    rsrc,
                    vindex: idx,
                    offset: 0,
                    width,
                },
            );
            for share in shares {
                let vals = if width == 1 {
                    vec![loaded]
                } else {
                    (share.component..share.component + share.comps)
                        .map(|c| {
                            self.func
                                .emit(es_setup_blk, ValInfo::V1, Op::Extract(loaded, c as u8))
                        })
                        .collect()
                };
                if share.whole {
                    let input = Ptr::StageInput {
                        vals,
                        comp: None,
                        interp: None,
                    };
                    self.set_val(share.gid, LoweredVal::Ptr(input));
                    continue;
                }
                let slot = self.stage_var(es_setup_blk, share, None)?;
                for (c, v) in vals.into_iter().enumerate() {
                    self.write_var(es_setup_blk, slot, share.first + c, v);
                }
            }
        }

        let pos_slot = self.alloc_local_var(es_setup_blk, ValInfo::V1, 4, Some(0));
        self.vs_pos_slot = Some(pos_slot);
        let psize_slot = self.alloc_local_var(es_setup_blk, ValInfo::V1, 1, Some(1.0f32.to_bits()));
        self.vs_psize_slot = Some(psize_slot);
        let clip = cap.dwords.iter().filter_map(|d| match d.from {
            Source::Builtin {
                builtin: spv::BUILTIN_CLIPDISTANCE,
                comp,
            } => Some(comp as usize + 1),
            _ => None,
        });
        if let Some(n) = clip.max() {
            self.vs_clip_slot = Some(self.alloc_local_var(es_setup_blk, ValInfo::V1, n, Some(0)));
        }

        // Each location's variable, and where in it the location's scalars are.
        let mut out_slots: Vec<(usize, Located)> = Vec::with_capacity(output_locs.len());
        for share in output_locs {
            let slot = self.stage_var(es_setup_blk, share, Some(0))?;
            out_slots.push((slot, *share));
        }

        for gvar in self.spv.globals.iter().flatten() {
            let gid = gvar.id;
            if gvar.storage != spv::STORAGE_OUTPUT || self.val(gid).is_some() {
                continue;
            }
            let pointee = match self.spv.ty(gvar.ptr_ty) {
                Some(SpvType::Pointer { pointee, .. }) => *pointee,
                _ => continue,
            };
            if gvar.init.is_some() {
                return Err(CompileError::new(
                    "an initializer on a built-in vertex output is not lowered",
                ));
            }
            let builtin = self.spv.decoration(gid).and_then(|d| d.builtin);
            if let Some(slot) = builtin.and_then(|b| self.vs_builtin_slot(b)) {
                self.set_val(
                    gid,
                    LoweredVal::Ptr(Ptr::LocalVar {
                        slot,
                        base: 0,
                        pointee_ty: pointee,
                    }),
                );
            } else if matches!(self.spv.ty(pointee), Some(SpvType::Struct { .. })) {
                self.set_val(
                    gid,
                    LoweredVal::Ptr(Ptr::OutputStruct { struct_ty: pointee }),
                );
            }
        }

        self.declare_vars(es_setup_blk)?;

        self.sealed.insert(es_setup_blk);

        self.lower_body_after(es_setup_blk)?;

        let after_es = match &feed {
            Some(feed) => {
                let wave = Wave {
                    all: wave_exec,
                    lane,
                    prim: prim_v0,
                };
                self.capture(cap, feed, &wave, prim_check_blk)?
            }
            None => prim_check_blk,
        };
        self.func.blocks[entry.0].term = Term::CondBranchExecZ {
            if_zero: after_es,
            if_nonzero: es_setup_blk,
        };
        self.add_ir_pred(after_es, entry);
        self.add_ir_pred(es_setup_blk, entry);

        let exit = self.exit_blk;
        let px = self.read_var(exit, pos_slot, 0);
        let py = self.read_var(exit, pos_slot, 1);
        let pz = self.read_var(exit, pos_slot, 2);
        let pw = self.read_var(exit, pos_slot, 3);
        self.func.emit_void(
            exit,
            Op::Exp {
                dest: EXP_POS0,
                srcs: [Some(px), Some(py), Some(pz), Some(pw)],
                enabled_mask: 0xf,
                done: true,
            },
        );

        if let Some(feed) = &feed {
            let vals = self.captured(exit, cap, &out_slots)?;
            self.store_vertex(exit, cap, feed, &vals);
        }

        if let (Some(ar_rsrc), Some(raw_attr_off)) = (attr_ring_rsrc, gs_attr_off)
            && !out_slots.is_empty()
        {
            let (attr_byte_off, vindex) =
                self.attr_ring_place(exit, raw_attr_off, merged_info, lane);
            let zero_s = self.emit_const_s(exit, 0);
            let zero_v = self.ensure_vgpr(exit, zero_s);
            let at_one = |a: &(usize, Located), b: &(usize, Located)| a.1.location == b.1.location;
            for (param_idx, shares) in out_slots.chunk_by(at_one).enumerate() {
                let mut vec4 = vec![zero_v; 4];
                for &(slot, share) in shares {
                    for c in 0..share.comps {
                        let v = self.read_var(exit, slot, share.first + c);
                        vec4[share.component + c] = self.ensure_vgpr(exit, v);
                    }
                }
                let data = self.func.emit(exit, ValInfo::V4, Op::Combine(vec4));
                self.func.emit_void(
                    exit,
                    Op::BufferStoreFormat {
                        rsrc: ar_rsrc,
                        vindex,
                        soffset: attr_byte_off,
                        data,
                        offset: (param_idx as u32) * 16,
                        coherent: true,
                    },
                );
            }
        }
        self.func.blocks[exit.0].term = Term::Branch(after_es);
        self.add_ir_pred(after_es, exit);
        self.sealed.insert(prim_check_blk);

        self.func.emit_void(prim_check_blk, Op::ExecSet(wave_exec));
        let num_gs = self.func.emit(
            prim_check_blk,
            ValInfo::S1,
            Op::BfeU32 {
                src: merged_info,
                offset: 8,
                width: 8,
            },
        );
        let is_gs = self.func.emit(
            prim_check_blk,
            self.func.vcc(),
            Op::Cmp(CmpOp::LtU32, lane, num_gs),
        );
        self.func
            .emit(prim_check_blk, self.func.mask(), Op::ExecSaveAnd(is_gs));
        self.func.blocks[prim_check_blk.0].term = Term::CondBranchExecZ {
            if_zero: end_blk,
            if_nonzero: prim_blk,
        };
        self.add_ir_pred(end_blk, prim_check_blk);
        self.add_ir_pred(prim_blk, prim_check_blk);
        // Each primitive's id, where the pixel stage finds it: in the ring
        // as the vertices' parameters are, at the primitive's lane
        // (`emit_ngg_nogs_prim_id_store_per_prim_to_attr_ring`).
        if let (Some((slot, id)), Some((rsrc, raw_attr_off))) =
            (prim_id, attr_ring_rsrc.zip(gs_attr_off))
        {
            let (soffset, vindex) = self.attr_ring_place(prim_blk, raw_attr_off, merged_info, lane);
            let zero_s = self.emit_const_s(prim_blk, 0);
            let zero_v = self.ensure_vgpr(prim_blk, zero_s);
            let data = vec![id, zero_v, zero_v, zero_v];
            let data = self.func.emit(prim_blk, ValInfo::V4, Op::Combine(data));
            self.func.emit_void(
                prim_blk,
                Op::BufferStoreFormat {
                    rsrc,
                    vindex,
                    soffset,
                    data,
                    offset: u32::from(slot) * 16,
                    coherent: true,
                },
            );
        }
        self.func.emit_void(
            prim_blk,
            Op::Exp {
                dest: EXP_PRIM,
                srcs: [Some(prim_v0), None, None, None],
                enabled_mask: 0x1,
                done: true,
            },
        );
        self.func.blocks[prim_blk.0].term = Term::EndPgm;
        self.sealed.insert(prim_blk);
        self.sealed.insert(end_blk);
        self.finish_layout();
        Ok(())
    }

    /// Where a lane's parameters go in the attribute ring: the byte offset
    /// of its subgroup's, and its own index among them.
    fn attr_ring_place(
        &mut self,
        blk: BlockId,
        raw_attr_off: Val,
        merged_info: Val,
        lane: Val,
    ) -> (Val, Val) {
        // `ac_nir_lower_intrinsics_to_args.c:312`: (gs_attr_offset & 0x7fff) << 9 (512B increments).
        let off_lo = self.func.emit(
            blk,
            ValInfo::S1,
            Op::BfeU32 {
                src: raw_attr_off,
                offset: 0,
                width: 15,
            },
        );
        let nine = self.emit_const_s(blk, 9);
        let attr_byte_off = self
            .func
            .emit(blk, ValInfo::S1, Op::Bin(BinOp::Shl, off_lo, nine));
        // `local_invocation_index` = (subgroup_id << 5) | lane_id.
        let subgrp_id = self.func.emit(
            blk,
            ValInfo::S1,
            Op::BfeU32 {
                src: merged_info,
                offset: 24,
                width: 4,
            },
        );
        let subgrp_v = self.ensure_vgpr(blk, subgrp_id);
        let vindex = self.func.emit(
            blk,
            ValInfo::V1,
            Op::VLshlAddU32 {
                a: subgrp_v,
                shift: 5,
                b: lane,
            },
        );
        (attr_byte_off, vindex)
    }

    pub(super) fn vs_builtin_slot(&self, builtin: u32) -> Option<usize> {
        match builtin {
            spv::BUILTIN_POSITION => self.vs_pos_slot,
            spv::BUILTIN_POINTSIZE => self.vs_psize_slot,
            spv::BUILTIN_CLIPDISTANCE => self.vs_clip_slot,
            _ => None,
        }
    }

    /// The values of the dwords `cap` takes, as the shader leaves them at
    /// `exit`.
    fn captured(
        &mut self,
        exit: BlockId,
        cap: &Capture,
        out_slots: &[(usize, Located)],
    ) -> Result<Vec<Val>, CompileError> {
        let mut vals = Vec::with_capacity(cap.dwords.len());
        for d in &cap.dwords {
            let (slot, comp) = match d.from {
                Source::Var { var, comp } => {
                    let &(slot, _) =
                        out_slots
                            .iter()
                            .find(|(_, s)| s.gid == var)
                            .ok_or_else(|| {
                                CompileError::new(format!("captured output {var} has no location"))
                            })?;
                    (slot, comp)
                }
                Source::Builtin { builtin, comp } => {
                    let slot = self.vs_builtin_slot(builtin).ok_or_else(|| {
                        CompileError::new(format!("captured built-in {builtin} is not kept"))
                    })?;
                    (slot, comp)
                }
            };
            vals.push(self.read_var(exit, slot, comp as usize));
        }
        Ok(vals)
    }
}
