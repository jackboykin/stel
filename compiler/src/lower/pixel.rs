use alloc::format;
use alloc::vec::Vec;

use super::stage::{Located, UserSgprs, entry_point, located};
use super::{
    Interpolant, LocalVarInfo, LowerCtx, LoweredPixel, LoweredVal, Ptr, analyze, insts, need_op,
    reach,
};
use crate::gfx12::rsrc_defs as d;
use crate::ir::{BinOp, BlockId, CmpOp, Function, Op, Term, UnOp, Val, ValInfo};
use crate::record::{
    CompileError, InterpMode, MAX_COLOR_TARGETS, MAX_GRAPHICS_USER_SGPRS, PipelineLayoutDesc,
    PixelUserData, PsInput, PsSource,
};
use crate::spirv::{SpvModule, SpvType};
use crate::spirv_defs as spv;

pub fn lower_pixel(
    spv: &SpvModule,
    entry_name: &str,
    layout: &PipelineLayoutDesc,
    rows: u8,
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
    let mut primitive_id = false;
    let mut point_coord = false;
    let mut uses_view_index = false;
    let mut ps_inputs: Vec<PixelInputSpec> = Vec::new();
    let mut ps_outputs: Vec<PixelOutputSpec> = Vec::new();
    let mut uses_sample_mask = false;
    let mut asks_helper = false;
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
                        spv::BUILTIN_PRIMITIVEID => primitive_id = true,
                        spv::BUILTIN_POINTCOORD => point_coord = true,
                        spv::BUILTIN_SAMPLEMASK => uses_sample_mask = true,
                        spv::BUILTIN_HELPERINVOCATION => asks_helper = true,
                        spv::BUILTIN_VIEWINDEX => uses_view_index = true,
                        _ => {}
                    }
                } else {
                    let shares = located(spv, "fragment input", gid, pointee)?;
                    ps_inputs.extend(shares.into_iter().map(PixelInputSpec::of));
                }
            }
            spv::STORAGE_OUTPUT => {
                let builtin = dec.and_then(|d| d.builtin);
                if builtin == Some(spv::BUILTIN_FRAGDEPTH) {
                    z_gids[0] = Some(gid);
                } else if builtin == Some(spv::BUILTIN_SAMPLEMASK) {
                    z_gids[1] = Some(gid);
                } else {
                    let index = dec.and_then(|d| d.index).unwrap_or(0);
                    let shares = located(spv, "fragment output", gid, pointee)?;
                    let outputs = shares.into_iter().map(|s| PixelOutputSpec::of(s, index));
                    ps_outputs.extend(outputs.collect::<Result<Vec<_>, _>>()?);
                }
            }
            _ => {}
        }
    }
    ps_inputs.sort_by_key(|i| i.share.location);
    let per_sample =
        uses_sample_id || uses_sample_position || ps_inputs.iter().any(|i| i.at == At::Sample);
    // A sample's position is the fraction of its coordinate, which sits on
    // the sample when the shader runs once per sample.
    uses_frag_coord |= uses_sample_position;
    ps_outputs.sort_by_key(|o| (o.share.location, o.index));

    let mut can_discard = false;
    let mut demotes = false;
    let mut writes_memory = false;
    let mut interp_at_centroid = false;
    let mut interp_at_sample = false;
    let mut interp_moved = false;
    // Implicit derivatives read the other lanes of the quad, so the shader
    // runs in whole quads, its helper lanes computing what their quad needs.
    // A flat input is its quad's first lane, spread to the rest: that
    // lane must run even where the primitive does not cover it.
    let mut whole_quads = primitive_id || ps_inputs.iter().any(|i| i.mode == InterpMode::Flat);
    // Two sources leave a quad by pairs of its lanes, each lane's with its
    // neighbour's.
    whole_quads |= ps_outputs.iter().any(|o| o.index == 1);
    for inst in insts(&analysis.funcs) {
        if matches!(
            inst.opcode,
            spv::OPIMAGESAMPLEIMPLICITLOD
                | spv::OPIMAGESAMPLEPROJIMPLICITLOD
                | spv::OPIMAGESAMPLEDREFIMPLICITLOD
                | spv::OPIMAGESAMPLEPROJDREFIMPLICITLOD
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
        demotes |= inst.opcode == spv::OPDEMOTETOHELPERINVOCATION;
        asks_helper |= inst.opcode == spv::OPISHELPERINVOCATIONEXT;
        if matches!(
            inst.opcode,
            spv::OPIMAGEWRITE
                | spv::OPATOMICSTORE
                | spv::OPATOMICEXCHANGE
                | spv::OPATOMICCOMPAREEXCHANGE
                | spv::OPATOMICIINCREMENT
                | spv::OPATOMICIDECREMENT
                | spv::OPATOMICIADD
                | spv::OPATOMICISUB
                | spv::OPATOMICSMIN
                | spv::OPATOMICUMIN
                | spv::OPATOMICSMAX
                | spv::OPATOMICUMAX
                | spv::OPATOMICAND
                | spv::OPATOMICOR
                | spv::OPATOMICXOR
        ) {
            writes_memory = true;
        }
        if inst.opcode == spv::OPEXTINST && inst.operands.first().copied() == spv.glsl_std_450 {
            match inst.operands.get(1).copied() {
                Some(spv::GLSL_STD_450_INTERPOLATEATCENTROID) => interp_at_centroid = true,
                Some(spv::GLSL_STD_450_INTERPOLATEATSAMPLE) => {
                    interp_at_sample = true;
                    interp_moved = true;
                }
                Some(spv::GLSL_STD_450_INTERPOLATEATOFFSET) => interp_moved = true,
                _ => {}
            }
        }
        if matches!(inst.opcode, spv::OPSTORE | spv::OPCOPYMEMORY)
            && let Some(&ptr) = inst.operands.first()
            && analysis.div.reaches_shared(ptr)
        {
            writes_memory = true;
        }
    }

    // Weights moved off the center follow their slopes across the quad.
    whole_quads |= interp_moved;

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
    let sample_locs = interp_at_sample.then(|| sgprs.take(2));
    let ud = PixelUserData {
        epilog_pc,
        sets,
        push,
        view_index,
        iter_mask,
        sample_locs,
        count: sgprs.next,
    };

    // Each set of barycentric weights an input interpolates by, as its
    // `SPI_PS_INPUT_ENA` bit. The card hangs on a pixel shader given no set,
    // and a fragment's w comes only with a perspective set
    // (`radv_compute_spi_ps_input`).
    // The place in a point is interpolated as a smooth input is.
    let in_point = point_coord.then_some((InterpMode::Smooth, At::Center));
    let mut spi_ps_input_ena = (ps_inputs.iter().map(|i| (i.mode, i.at)))
        .chain(in_point)
        .filter_map(|(mode, at)| barycentrics(mode, at))
        .fold(0u32, |m, bit| m | 1 << bit);
    // An input interpolated again takes its mode's weights at the centroid,
    // or at the center to move them from.
    for mode in [InterpMode::Smooth, InterpMode::NoPerspective] {
        if ps_inputs.iter().any(|i| i.mode == mode) {
            for (wanted, at) in [
                (interp_at_centroid, At::Centroid),
                (interp_moved, At::Center),
            ] {
                if let (true, Some(bit)) = (wanted, barycentrics(mode, at)) {
                    spi_ps_input_ena |= 1 << bit;
                }
            }
        }
    }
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
    for out in &ps_outputs {
        if out.index == 1 {
            dual_src_written = true;
            max_color_slot = max_color_slot.max(2);
        } else {
            outputs_written |= 1u8 << out.share.location;
            max_color_slot = max_color_slot.max(out.share.location as usize + 1);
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
    ctx.rows = (rows > 0).then_some(0);
    ctx.most_rows = rows;
    ctx.whole_quads = whole_quads;
    let tracks_helpers = whole_quads && (demotes || asks_helper);
    ctx.mask_helpers = whole_quads && writes_memory || tracks_helpers;
    ctx.helper = tracks_helpers.then(|| {
        ctx.local_vars.push(LocalVarInfo {
            info: ValInfo::V1,
            rows: None,
            scratch: None,
        });
        ctx.local_vars.len() - 1
    });
    let mut inputs: Vec<PsInput> = ps_inputs
        .iter()
        .map(|i| PsInput {
            from: PsSource::Location(i.share.location),
            mode: i.mode,
        })
        .collect();
    inputs.dedup_by_key(|i| i.from);
    let mut also = |read: bool, from, mode| {
        read.then(|| {
            inputs.push(PsInput { from, mode });
            inputs.len() as u8 - 1
        })
    };
    let point_attr = also(point_coord, PsSource::PointCoord, InterpMode::Smooth);
    let primitive_attr = also(primitive_id, PsSource::PrimitiveId, InterpMode::Flat);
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
            point_attr,
            primitive_attr,
        },
    )?;
    ctx.settle_phis();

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
    /// The inputs the place in a point and the primitive's id are, if the
    /// shader reads them.
    point_attr: Option<u8>,
    primitive_attr: Option<u8>,
}

#[derive(Clone, Copy)]
struct PixelInputSpec {
    share: Located,
    mode: InterpMode,
    at: At,
}

#[derive(Clone, Copy)]
struct PixelOutputSpec {
    index: u8,
    share: Located,
}

impl PixelInputSpec {
    fn of(share: Located) -> Self {
        let mode = if share.flat {
            InterpMode::Flat
        } else if share.no_perspective {
            InterpMode::NoPerspective
        } else {
            InterpMode::Smooth
        };
        let at = if share.sample {
            At::Sample
        } else if share.centroid {
            At::Centroid
        } else {
            At::Center
        };
        Self { share, mode, at }
    }
}

impl PixelOutputSpec {
    fn of(share: Located, index: u32) -> Result<Self, CompileError> {
        let loc = u32::from(share.location);
        if loc >= MAX_COLOR_TARGETS as u32 || index > 1 || (index == 1 && loc != 0) {
            return Err(CompileError::new(format!(
                "unsupported fragment output location={loc} index={index}"
            )));
        }
        Ok(Self {
            index: index as u8,
            share,
        })
    }
}

#[derive(Clone, Copy)]
struct ColorSlot {
    mrt_slot: u8,
    local: usize,
    share: Located,
}

impl LowerCtx<'_> {
    fn lower_pixel_entry(
        &mut self,
        ud: &PixelUserData,
        ps_inputs: &[PixelInputSpec],
        ps_outputs: &[PixelOutputSpec],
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
            point_attr,
            primitive_attr,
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
        let read = !ps_inputs.is_empty() || point_attr.is_some() || primitive_attr.is_some();
        let prim_mask = if read {
            Some(self.func.emit(entry, ValInfo::S1, Op::SysSgpr(ud.count)))
        } else {
            None
        };

        self.ps_ij = ij.map(|set| {
            set.map(|(vi, vj)| {
                (
                    self.func.emit(entry, ValInfo::V1, Op::SysVgpr(vi)),
                    self.func.emit(entry, ValInfo::V1, Op::SysVgpr(vj)),
                )
            })
        });
        self.ps_sample_locs = ud.sample_locs.map(|s| {
            [s, s + 1].map(|idx| {
                self.func
                    .emit(entry, ValInfo::S1, Op::UserSgpr { idx, width: 1 })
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
            if self.mask_helpers {
                self.live_lanes = Some(self.func.emit(entry, self.func.mask(), Op::ExecRead));
            }
            self.func.emit_void(entry, Op::ExecWqm);
        }
        if let (Some(slot), Some(live)) = (self.helper, self.live_lanes) {
            let zero = self.emit_const_s(entry, 0);
            let one = self.emit_const_s(entry, 1);
            let helper = Op::Select {
                cond: live,
                if_true: zero,
                if_false: one,
            };
            let helper = self.func.emit(entry, ValInfo::V1, helper);
            self.write_var(entry, slot, 0, helper);
        }
        if let Some(pm) = prim_mask {
            self.func.emit_void(entry, Op::SetM0(pm));
            // Variables may share a location, each with components of its own.
            let mut attr = 0u8;
            for (n, &PixelInputSpec { share, mode, at }) in ps_inputs.iter().enumerate() {
                attr += u8::from(n > 0 && ps_inputs[n - 1].share.location != share.location);
                let comps = share.comps;
                let weights = barycentrics(mode, at)
                    .map(|bit| {
                        self.ps_ij[bit as usize].ok_or_else(|| {
                            CompileError::new("internal: PS input without its barycentrics")
                        })
                    })
                    .transpose()?;
                let mut vals = Vec::with_capacity(comps);
                let mut params = Vec::new();
                for chan in 0..comps {
                    let chan = (share.component + chan) as u8;
                    let (v, p) = self.ps_channel(entry, attr, chan, weights);
                    params.extend(p);
                    vals.push(v);
                }
                if !share.whole {
                    let slot = self.stage_var(entry, &share, None)?;
                    for (c, v) in vals.into_iter().enumerate() {
                        self.write_var(entry, slot, share.first + c, v);
                    }
                    continue;
                }
                let interp = weights.map(|_| Interpolant {
                    params,
                    perspective: mode == InterpMode::Smooth,
                });
                self.set_val(
                    share.gid,
                    LoweredVal::Ptr(Ptr::StageInput {
                        vals,
                        comp: None,
                        interp,
                    }),
                );
            }
            if let Some(attr) = point_attr {
                let bit = barycentrics(InterpMode::Smooth, At::Center);
                let weights = bit.and_then(|bit| self.ps_ij[bit as usize]);
                let weights = weights.ok_or_else(|| {
                    CompileError::new("internal: PointCoord without its barycentrics")
                })?;
                let st = [0, 1].map(|chan| self.ps_channel(entry, attr, chan, Some(weights)).0);
                self.ps_point_coord = Some(st);
            }
            self.ps_primitive_id =
                primitive_attr.map(|attr| self.ps_channel(entry, attr, 0, None).0);
        }

        let mut color_slots: Vec<ColorSlot> = Vec::with_capacity(ps_outputs.len());
        for &PixelOutputSpec { index, share } in ps_outputs {
            color_slots.push(ColorSlot {
                mrt_slot: if index == 1 { 1 } else { share.location },
                local: self.stage_var(entry, &share, Some(0))?,
                share,
            });
        }
        // A mask the shader never writes keeps every sample.
        let z_slots = [(z_gids[0], 0), (z_gids[1], u32::MAX)].map(|(gid, init)| {
            let gid = gid?;
            let local = self.alloc_local_var(entry, ValInfo::V1, 1, Some(init));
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
        for (gid, slot) in z_gids.into_iter().zip(z_slots) {
            if let (Some(gid), Some(slot)) = (gid, slot) {
                self.initialize(entry, gid, slot)?;
            }
        }

        self.declare_vars(entry)?;

        self.sealed.insert(entry);
        self.lower_body_after(entry)?;

        let exit = self.exit_blk;
        self.leave_demoted(exit);
        let mut tail_outputs: Vec<(u8, Val)> = Vec::new();
        let zero_s = self.emit_const_s(exit, 0);
        let zero_v = self.ensure_vgpr(exit, zero_s);
        // A target takes each component from the variable that names it,
        // and zero where none does: several variables may share a target,
        // each with components of its own.
        let mut targets: Vec<(u8, [Val; 4])> = Vec::new();
        for ColorSlot {
            mrt_slot,
            local,
            share,
        } in color_slots
        {
            let at = match targets.iter().position(|&(slot, _)| slot == mrt_slot) {
                Some(at) => at,
                None => {
                    targets.push((mrt_slot, [zero_v; 4]));
                    targets.len() - 1
                }
            };
            for c in 0..share.comps {
                let raw = self.read_var(exit, local, share.first + c);
                targets[at].1[share.component + c] = self.ensure_vgpr(exit, raw);
            }
        }
        for (mrt_slot, vals) in targets {
            for (c, v) in (0u8..).zip(vals) {
                tail_outputs.push((mrt_slot * 4 + c, v));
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

    /// Channel `chan` of input `attr`: by `weights`, with the parameter they
    /// weigh, or as the primitive's first vertex gives it.
    fn ps_channel(
        &mut self,
        entry: BlockId,
        attr: u8,
        chan: u8,
        weights: Option<(Val, Val)>,
    ) -> (Val, Option<Val>) {
        let Some((i, j)) = weights else {
            let flat = Op::LdsParamLoad { attr, chan };
            return (self.func.emit(entry, ValInfo::V1, flat), None);
        };
        let p = Op::LdsParamRaw { attr, chan };
        let p = self.func.emit(entry, ValInfo::V1, p);
        let t = self.func.emit(entry, ValInfo::V1, Op::VInterpP10 { p, i });
        let v = Op::VInterpP2 { p, j, acc: t };
        (self.func.emit(entry, ValInfo::V1, v), Some(p))
    }

    /// `InterpolateAtCentroid`, `InterpolateAtSample` and
    /// `InterpolateAtOffset`: the input again, by the weights at the
    /// centroid, or at the center moved along their slopes across the quad
    /// (`emit_interp_center`). A flat input is the same anywhere.
    pub(super) fn interpolate_at(
        &mut self,
        blk: BlockId,
        ext_op: u32,
        args: &[u32],
    ) -> Result<LoweredVal, CompileError> {
        let LoweredVal::Ptr(Ptr::StageInput { vals, comp, interp }) =
            self.get_val(blk, need_op(args, 0, "an interpolation")?)?
        else {
            return Err(CompileError::new("an interpolation of no pixel input"));
        };
        let comps = match comp {
            Some(c) => c..c + 1,
            None => 0..vals.len(),
        };
        let Some(interp) = interp else {
            return Ok(LoweredVal::from_components(vals[comps].to_vec()));
        };
        let mode = if interp.perspective {
            InterpMode::Smooth
        } else {
            InterpMode::NoPerspective
        };
        let set = |ctx: &Self, at| {
            barycentrics(mode, at)
                .and_then(|bit| ctx.ps_ij[bit as usize])
                .ok_or_else(|| CompileError::new("internal: an interpolation without its weights"))
        };
        let (i, j) = if ext_op == spv::GLSL_STD_450_INTERPOLATEATCENTROID {
            set(self, At::Centroid)?
        } else {
            let by = need_op(args, 1, "an interpolation")?;
            let [dx, dy] = if ext_op == spv::GLSL_STD_450_INTERPOLATEATSAMPLE {
                self.sample_offset(blk, by)?
            } else {
                let o = self.get_val(blk, by)?.as_components()?;
                [o[0], o[1]]
            };
            let (i, j) = set(self, At::Center)?;
            (self.moved(blk, i, dx, dy), self.moved(blk, j, dx, dy))
        };
        let out = comps
            .map(|c| {
                let p = interp.params[c];
                let t = self.func.emit(blk, ValInfo::V1, Op::VInterpP10 { p, i });
                self.func
                    .emit(blk, ValInfo::V1, Op::VInterpP2 { p, j, acc: t })
            })
            .collect();
        Ok(LoweredVal::from_components(out))
    }

    /// A weight at the center moved by `dx`, `dy` pixels, by its slopes from
    /// the quad's first lane.
    fn moved(&mut self, blk: BlockId, w: Val, dx: Val, dy: Val) -> Val {
        let mut slope = |spread| {
            self.func.emit(
                blk,
                ValInfo::V1,
                Op::Derivative {
                    src: w,
                    sub: 0x00,
                    spread,
                },
            )
        };
        let (sx, sy) = (slope(0x55), slope(0xaa));
        let x = self.bin(blk, ValInfo::V1, BinOp::MulF, sx, dx);
        let y = self.bin(blk, ValInfo::V1, BinOp::MulF, sy, dy);
        let w = self.bin(blk, ValInfo::V1, BinOp::AddF, w, x);
        self.bin(blk, ValInfo::V1, BinOp::AddF, w, y)
    }

    /// Sample `n`'s offset from the center in pixels: its nibbles of the
    /// rasterizer's locations, in sixteenths, four samples a word.
    fn sample_offset(&mut self, blk: BlockId, n: u32) -> Result<[Val; 2], CompileError> {
        let [lo, hi] = self
            .ps_sample_locs
            .ok_or_else(|| CompileError::new("internal: no sample locations"))?;
        let n = self.get_val(blk, n)?.first()?;
        let n = self.ensure_vgpr(blk, n);
        let four = self.emit_const_s(blk, 4);
        let first = self
            .func
            .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::LtU32, n, four));
        let word = self.func.emit(
            blk,
            ValInfo::V1,
            Op::Select {
                cond: first,
                if_true: lo,
                if_false: hi,
            },
        );
        let three = self.emit_const_s(blk, 3);
        let k = self.bin(blk, ValInfo::V1, BinOp::And, n, three);
        let shift = self.bin(blk, ValInfo::V1, BinOp::Shl, k, three);
        let at = self.bin(blk, ValInfo::V1, BinOp::Lshr, word, shift);
        let sixteenth = self.emit_const_s(blk, (1.0f32 / 16.0).to_bits());
        Ok([0, 4].map(|offset| {
            let q = self.func.emit(
                blk,
                ValInfo::V1,
                Op::BfeI32 {
                    src: at,
                    offset,
                    width: 4,
                },
            );
            let f = self.un(blk, ValInfo::V1, UnOp::CvtF32I32, q);
            self.bin(blk, ValInfo::V1, BinOp::MulF, f, sixteenth)
        }))
    }
}
