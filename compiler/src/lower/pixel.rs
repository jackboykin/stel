use alloc::format;
use alloc::vec::Vec;

use super::stage::{UserSgprs, entry_point};
use super::{LowerCtx, LoweredPixel, LoweredVal, Ptr, analyze, insts, reach, spv_scalar_count};
use crate::gfx12::rsrc_defs as d;
use crate::ir::{Bank, Function, Op, Term, Val, ValInfo};
use crate::record::{
    CompileError, InterpMode, MAX_COLOR_TARGETS, MAX_GRAPHICS_USER_SGPRS, PipelineLayoutDesc,
    PixelUserData, PsInput,
};
use crate::spirv::{SpvModule, SpvType};
use crate::spirv_defs as spv;

pub fn lower_pixel(
    spv: &SpvModule,
    entry_name: &str,
    layout: &PipelineLayoutDesc,
) -> Result<LoweredPixel, CompileError> {
    let (ep, spv_fn) = entry_point(spv, spv::EXEC_MODEL_FRAGMENT, "fragment", entry_name)?;
    let analysis = analyze(spv, reach(spv, spv_fn)?)?;
    let referenced_ids = &analysis.referenced;

    let early_fragment_tests = spv
        .exec_modes(ep.func_id)
        .contains(&spv::EXEC_MODE_EARLYFRAGMENTTESTS);

    let mut sgprs = UserSgprs::default();
    let mut uses_frag_coord = false;
    let mut uses_front_facing = false;
    let mut uses_sample_id = false;
    let mut uses_sample_position = false;
    let mut uses_view_index = false;
    let mut ps_inputs: Vec<(u8, u32, usize, InterpMode, At)> = Vec::new();
    // (loc, index, gid, comps)
    let mut ps_outputs: Vec<(u8, u8, u32, usize)> = Vec::new();
    let mut uses_sample_mask = false;
    // What `MRTZ` takes from the shader: its depth, then its sample mask.
    let mut z_gids: [Option<u32>; 2] = [None; 2];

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
        // An input attachment is read at the fragment's pixel, in its view's
        // layer.
        if gvar.storage == spv::STORAGE_UNIFORMCONSTANT && reads_subpass(spv, pointee) {
            uses_frag_coord = true;
            uses_view_index = true;
        }
        match gvar.storage {
            spv::STORAGE_INPUT => {
                if let Some(bi) = dec.and_then(|d| d.builtin) {
                    match bi {
                        spv::BUILTIN_FRAGCOORD => uses_frag_coord = true,
                        spv::BUILTIN_FRONTFACING => uses_front_facing = true,
                        spv::BUILTIN_SAMPLEID => uses_sample_id = true,
                        spv::BUILTIN_SAMPLEPOSITION => uses_sample_position = true,
                        spv::BUILTIN_SAMPLEMASK => uses_sample_mask = true,
                        spv::BUILTIN_VIEWINDEX => uses_view_index = true,
                        _ => {}
                    }
                } else if let Some(loc) = dec.and_then(|d| d.location) {
                    if loc >= 32 {
                        return Err(CompileError::new(format!(
                            "fragment input location {loc} exceeds max 32"
                        )));
                    }
                    let comps = spv_scalar_count(spv, pointee)?;
                    let mode = if dec.is_some_and(|d| d.flat) {
                        InterpMode::Flat
                    } else if dec.is_some_and(|d| d.no_perspective) {
                        InterpMode::NoPerspective
                    } else {
                        InterpMode::Smooth
                    };
                    let at = if dec.is_some_and(|d| d.sample) {
                        At::Sample
                    } else if dec.is_some_and(|d| d.centroid) {
                        At::Centroid
                    } else {
                        At::Center
                    };
                    ps_inputs.push((loc as u8, gid, comps, mode, at));
                }
            }
            spv::STORAGE_OUTPUT => {
                let builtin = dec.and_then(|d| d.builtin);
                if builtin == Some(spv::BUILTIN_FRAGDEPTH) {
                    z_gids[0] = Some(gid);
                } else if builtin == Some(spv::BUILTIN_SAMPLEMASK) {
                    z_gids[1] = Some(gid);
                } else if let Some(loc) = dec.and_then(|d| d.location) {
                    let index = dec.and_then(|d| d.index).unwrap_or(0);
                    if loc >= MAX_COLOR_TARGETS as u32 || index > 1 || (index == 1 && loc != 0) {
                        return Err(CompileError::new(format!(
                            "unsupported fragment output location={loc} index={index}"
                        )));
                    }
                    let comps = spv_scalar_count(spv, pointee)?;
                    ps_outputs.push((loc as u8, index as u8, gid, comps));
                }
            }
            _ => {}
        }
    }
    ps_inputs.sort_by_key(|i| i.0);
    let per_sample =
        uses_sample_id || uses_sample_position || ps_inputs.iter().any(|i| i.4 == At::Sample);
    // A sample's position is the fraction of its coordinate, which sits on
    // the sample when the shader runs once per sample.
    uses_frag_coord |= uses_sample_position;
    ps_outputs.sort_by_key(|&(loc, idx, _, _)| (loc, idx));

    let mut can_discard = false;
    let mut writes_memory = false;
    // Implicit derivatives read the other lanes of the quad, so the shader
    // runs in whole quads, its helper lanes computing what their quad needs.
    // A flat input is its quad's first lane, spread to the rest: that
    // lane must run even where the primitive does not cover it.
    let mut whole_quads = ps_inputs.iter().any(|i| i.3 == InterpMode::Flat);
    // Two sources leave a quad by pairs of its lanes, each lane's with its
    // neighbour's.
    whole_quads |= ps_outputs.iter().any(|o| o.1 == 1);
    for inst in insts(&analysis.funcs) {
        if matches!(
            inst.opcode,
            spv::OPIMAGESAMPLEIMPLICITLOD
                | spv::OPIMAGESAMPLEPROJIMPLICITLOD
                | spv::OPIMAGEQUERYLOD
                | spv::OPDPDX
                | spv::OPDPDY
                | spv::OPFWIDTH
                | spv::OPDPDXFINE
                | spv::OPDPDYFINE
                | spv::OPFWIDTHFINE
                | spv::OPDPDXCOARSE
                | spv::OPDPDYCOARSE
                | spv::OPFWIDTHCOARSE
        ) {
            whole_quads = true;
        }
        if matches!(
            inst.opcode,
            spv::OPKILL | spv::OPTERMINATEINVOCATION | spv::OPDEMOTETOHELPERINVOCATION
        ) {
            can_discard = true;
        }
        if inst.opcode == spv::OPIMAGEWRITE {
            writes_memory = true;
        }
        if matches!(inst.opcode, spv::OPSTORE | spv::OPCOPYMEMORY)
            && let Some(&ptr) = inst.operands.first()
            && analysis.div.reaches_shared(ptr)
        {
            writes_memory = true;
        }
    }

    // Helper lanes must not write memory, and nothing yet takes them out of
    // exec around a write.
    if whole_quads && writes_memory {
        return Err(CompileError::new(
            "a pixel shader that runs in whole quads and writes memory",
        ));
    }

    // SPI_SHADER_USER_DATA_PS_0..31 in s0..s31, the tail's address first; the
    // hardware puts prim_mask in the sgpr after the last.
    let epilog_pc = sgprs.take_va();
    let sets = sgprs.sets();
    let push = sgprs.push(
        layout.push_bytes,
        MAX_GRAPHICS_USER_SGPRS,
        "pixel ",
        "SPI_SHADER_USER_DATA_PS",
    )?;
    let view_index = uses_view_index.then(|| sgprs.take(1));
    let iter_mask = uses_sample_mask.then(|| sgprs.take(1));
    let ud = PixelUserData {
        epilog_pc,
        sets,
        push,
        view_index,
        iter_mask,
        count: sgprs.next,
    };

    // Each set of barycentric weights an input interpolates by, as its
    // `SPI_PS_INPUT_ENA` bit. The card hangs on a pixel shader given no set,
    // and a fragment's w comes only with a perspective set
    // (`radv_compute_spi_ps_input`).
    let mut spi_ps_input_ena = ps_inputs
        .iter()
        .filter_map(|i| barycentrics(i.3, i.4))
        .fold(0u32, |m, bit| m | 1 << bit);
    if (uses_frag_coord && spi_ps_input_ena & PERSP == 0) || spi_ps_input_ena == 0 {
        spi_ps_input_ena |= d::SPI_PS_INPUT_ENA_PERSP_CENTER_ENA.1;
    }
    // The rasterizer fills the vgprs in the order of their enable bits.
    let mut next_vgpr = 0u8;
    let mut ij = [None; 7];
    for (bit, set) in ij.iter_mut().enumerate() {
        if spi_ps_input_ena & 1 << bit != 0 {
            *set = Some((next_vgpr, next_vgpr + 1));
            next_vgpr += 2;
        }
    }
    let frag_coord_vgprs = if uses_frag_coord {
        spi_ps_input_ena |= d::SPI_PS_INPUT_ENA_POS_X_FLOAT_ENA.1
            | d::SPI_PS_INPUT_ENA_POS_Y_FLOAT_ENA.1
            | d::SPI_PS_INPUT_ENA_POS_Z_FLOAT_ENA.1
            | d::SPI_PS_INPUT_ENA_POS_W_FLOAT_ENA.1;
        let v = next_vgpr;
        next_vgpr += 4;
        Some([v, v + 1, v + 2, v + 3])
    } else {
        None
    };
    let front_face_vgpr = if uses_front_facing {
        spi_ps_input_ena |= d::SPI_PS_INPUT_ENA_FRONT_FACE_ENA.1;
        let v = next_vgpr;
        next_vgpr += 1;
        Some(v)
    } else {
        None
    };
    let ancillary_vgpr = if uses_sample_id || uses_sample_mask {
        spi_ps_input_ena |= d::SPI_PS_INPUT_ENA_ANCILLARY_ENA.1;
        let v = next_vgpr;
        next_vgpr += 1;
        Some(v)
    } else {
        None
    };
    let coverage_vgpr = if uses_sample_mask {
        spi_ps_input_ena |= d::SPI_PS_INPUT_ENA_SAMPLE_COVERAGE_ENA.1;
        let v = next_vgpr;
        next_vgpr += 1;
        Some(v)
    } else {
        None
    };

    let mut outputs_written = 0u8;
    let mut dual_src_written = false;
    let mut max_color_slot = 0usize;
    for &(loc, idx, _, _) in &ps_outputs {
        if idx == 1 {
            dual_src_written = true;
            max_color_slot = max_color_slot.max(2);
        } else {
            outputs_written |= 1u8 << loc;
            max_color_slot = max_color_slot.max(loc as usize + 1);
        }
    }
    let writes_depth = z_gids[0].is_some();
    let writes_mask = z_gids[1].is_some();
    let z_vgpr = (max_color_slot * 4) as u8;

    // +1 for hardware prim_mask SGPR
    let min_sgprs = ud.count as u32 + 1;
    let min_vgprs = (next_vgpr as u32).max(1);
    let mut func = Function::new(0, min_sgprs, min_vgprs);

    let mut ctx = LowerCtx::new(
        spv,
        spv_fn,
        layout,
        &mut func,
        analysis,
        Vec::new(),
        ud.push,
    );
    ctx.whole_quads = whole_quads;
    ctx.lower_pixel_entry(
        &ud,
        &ps_inputs,
        &ps_outputs,
        z_gids,
        z_vgpr,
        EntryVgprs {
            ij,
            frag_coord: frag_coord_vgprs,
            front_face: front_face_vgpr,
            ancillary: ancillary_vgpr,
            coverage: coverage_vgpr,
        },
    )?;

    let inputs = ps_inputs
        .iter()
        .map(|&(location, _, _, mode, _)| PsInput { location, mode })
        .collect();

    Ok(LoweredPixel {
        func,
        user_data: ud,
        spi_ps_input_ena,
        inputs,
        outputs_written,
        dual_src_written,
        writes_depth,
        writes_mask,
        z_vgpr,
        can_discard,
        early_fragment_tests,
        writes_memory,
        per_sample,
    })
}

/// Whether a uniform of type `ty` is an input attachment, or an array of them.
fn reads_subpass(spv: &SpvModule, ty: u32) -> bool {
    match spv.ty(ty) {
        Some(&(SpvType::Array { elem, .. } | SpvType::RuntimeArray { elem })) => {
            reads_subpass(spv, elem)
        }
        Some(&SpvType::Image { dim, .. }) => dim == spv::DIM_SUBPASSDATA,
        _ => false,
    }
}

/// Where in the pixel an input is interpolated, in the order of the
/// hardware's barycentric sets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Sample,
    Center,
    Centroid,
}

/// The perspective sets' `SPI_PS_INPUT_ENA` bits.
const PERSP: u32 = d::SPI_PS_INPUT_ENA_PERSP_SAMPLE_ENA.1
    | d::SPI_PS_INPUT_ENA_PERSP_CENTER_ENA.1
    | d::SPI_PS_INPUT_ENA_PERSP_CENTROID_ENA.1;

/// The `SPI_PS_INPUT_ENA` bit of the barycentric set an input of `mode`
/// interpolates by at `at`; none for a flat input.
fn barycentrics(mode: InterpMode, at: At) -> Option<u32> {
    let sample = match mode {
        InterpMode::Flat => return None,
        InterpMode::Smooth => d::SPI_PS_INPUT_ENA_PERSP_SAMPLE_ENA.0,
        InterpMode::NoPerspective => d::SPI_PS_INPUT_ENA_LINEAR_SAMPLE_ENA.0,
    };
    Some(sample + at as u32)
}

/// The vgprs the rasterizer fills before a pixel shader's first instruction,
/// each present when its `SPI_PS_INPUT_ENA` bits are set.
struct EntryVgprs {
    /// Each set of barycentric weights, by its `SPI_PS_INPUT_ENA` bit.
    ij: [Option<(u8, u8)>; 7],
    frag_coord: Option<[u8; 4]>,
    front_face: Option<u8>,
    ancillary: Option<u8>,
    coverage: Option<u8>,
}

impl LowerCtx<'_> {
    fn lower_pixel_entry(
        &mut self,
        ud: &PixelUserData,
        ps_inputs: &[(u8, u32, usize, InterpMode, At)],
        ps_outputs: &[(u8, u8, u32, usize)],
        z_gids: [Option<u32>; 2],
        z_vgpr: u8,
        vgprs: EntryVgprs,
    ) -> Result<(), CompileError> {
        let EntryVgprs {
            ij,
            frag_coord,
            front_face,
            ancillary,
            coverage,
        } = vgprs;
        let entry = self.func.new_block();
        self.entry_blk = entry;

        let epilog_pc = self.func.emit(
            entry,
            ValInfo::S2,
            Op::UserSgpr {
                idx: ud.epilog_pc,
                width: 2,
            },
        );
        self.emit_common_user_sgprs(entry, &ud.sets, ud.push);
        self.view_index = ud.view_index.map(|s| {
            self.func
                .emit(entry, ValInfo::S1, Op::UserSgpr { idx: s, width: 1 })
        });
        let prim_mask = if !ps_inputs.is_empty() {
            Some(self.func.emit(entry, ValInfo::S1, Op::SysSgpr(ud.count)))
        } else {
            None
        };

        let ij = ij.map(|set| {
            set.map(|(vi, vj)| {
                (
                    self.func.emit(entry, ValInfo::V1, Op::SysVgpr(vi)),
                    self.func.emit(entry, ValInfo::V1, Op::SysVgpr(vj)),
                )
            })
        });
        if let Some([vx, vy, vz, vw]) = frag_coord {
            self.ps_frag_coord = Some([
                self.func.emit(entry, ValInfo::V1, Op::SysVgpr(vx)),
                self.func.emit(entry, ValInfo::V1, Op::SysVgpr(vy)),
                self.func.emit(entry, ValInfo::V1, Op::SysVgpr(vz)),
                self.func.emit(entry, ValInfo::V1, Op::SysVgpr(vw)),
            ]);
        }
        if let Some(vf) = front_face {
            self.ps_front_face = Some(self.func.emit(entry, ValInfo::V1, Op::SysVgpr(vf)));
        }
        if let Some(va) = ancillary {
            self.ps_ancillary = Some(self.func.emit(entry, ValInfo::V1, Op::SysVgpr(va)));
        }
        if let Some(vc) = coverage {
            self.ps_coverage = Some(self.func.emit(entry, ValInfo::V1, Op::SysVgpr(vc)));
        }
        self.ps_iter_mask = ud.iter_mask.map(|s| {
            self.func
                .emit(entry, ValInfo::S1, Op::UserSgpr { idx: s, width: 1 })
        });

        self.register_common_globals()?;

        // The wave launches with exactly its covered lanes in exec; whole
        // quads come first, so that helper lanes interpolate too.
        if self.whole_quads {
            self.func.emit_void(entry, Op::ExecWqm);
        }
        if let Some(pm) = prim_mask {
            self.func.emit_void(entry, Op::SetM0(pm));
            for (attr_idx, &(_loc, gid, comps, mode, at)) in ps_inputs.iter().enumerate() {
                let weights = barycentrics(mode, at)
                    .map(|bit| {
                        ij[bit as usize].ok_or_else(|| {
                            CompileError::new("internal: PS input without its barycentrics")
                        })
                    })
                    .transpose()?;
                let mut vals = Vec::with_capacity(comps);
                for chan in 0..comps {
                    let (attr, chan) = (attr_idx as u8, chan as u8);
                    let v = match weights {
                        None => self
                            .func
                            .emit(entry, ValInfo::V1, Op::LdsParamLoad { attr, chan }),
                        Some((i, j)) => {
                            let p =
                                self.func
                                    .emit(entry, ValInfo::V1, Op::LdsParamRaw { attr, chan });
                            let t = self.func.emit(entry, ValInfo::V1, Op::VInterpP10 { p, i });
                            self.func
                                .emit(entry, ValInfo::V1, Op::VInterpP2 { p, j, acc: t })
                        }
                    };
                    vals.push(v);
                }
                self.set_val(gid, LoweredVal::Ptr(Ptr::StageInput { vals, comp: None }));
            }
        }

        let mut color_slots: Vec<(u8, usize, usize)> = Vec::with_capacity(ps_outputs.len());
        for &(loc, idx, gid, comps) in ps_outputs {
            let slot_idx = if idx == 1 { 1u8 } else { loc };
            let local = self.alloc_local_var(entry, Bank::Vgpr, comps, Some(0));
            let pointee = match self.spv.global(gid).and_then(|g| self.spv.ty(g.ptr_ty)) {
                Some(SpvType::Pointer { pointee, .. }) => *pointee,
                _ => 0,
            };
            self.set_val(
                gid,
                LoweredVal::Ptr(Ptr::LocalVar {
                    slot: local,
                    base: 0,
                    pointee_ty: pointee,
                }),
            );
            color_slots.push((slot_idx, local, comps));
        }
        // A mask the shader never writes keeps every sample.
        let z_slots = [(z_gids[0], 0), (z_gids[1], u32::MAX)].map(|(gid, init)| {
            let gid = gid?;
            let local = self.alloc_local_var(entry, Bank::Vgpr, 1, Some(init));
            let pointee = match self.spv.global(gid).and_then(|g| self.spv.ty(g.ptr_ty)) {
                Some(SpvType::Pointer { pointee, .. }) => *pointee,
                _ => 0,
            };
            self.set_val(
                gid,
                LoweredVal::Ptr(Ptr::LocalVar {
                    slot: local,
                    base: 0,
                    pointee_ty: pointee,
                }),
            );
            Some(local)
        });

        self.declare_vars(entry)?;

        self.sealed.insert(entry);
        self.lower_body_after(entry)?;

        let exit = self.exit_blk;
        let mut tail_outputs: Vec<(u8, Val)> = Vec::new();
        let zero_s = self.emit_const_s(exit, 0);
        let zero_v = self.ensure_vgpr(exit, zero_s);
        for (mrt_slot, local, comps) in color_slots {
            for c in 0..4 {
                let v = if c < comps {
                    let raw = self.read_var(exit, local, c);
                    self.ensure_vgpr(exit, raw)
                } else {
                    zero_v
                };
                tail_outputs.push((mrt_slot * 4 + c as u8, v));
            }
        }
        for (at, slot) in (z_vgpr..).zip(z_slots) {
            if let Some(slot) = slot {
                let v = self.read_var(exit, slot, 0);
                let v = self.ensure_vgpr(exit, v);
                tail_outputs.push((at, v));
            }
        }
        self.func.blocks[exit.0].term = Term::TailJump {
            pc: epilog_pc,
            outputs: tail_outputs,
        };
        self.finish_layout();
        Ok(())
    }
}
