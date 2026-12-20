use stel_compiler::{InterpMode, MAX_GRAPHICS_USER_SGPRS, PsSource};
use stel_core::discovery_defs::GC_HWID;
use stel_core::error::{Error, ErrorKind};
use stel_core::gc::v12_0_cb::{ColorTarget, TARGETS, color_target, no_color_target};
use stel_core::gc::v12_0_db::{DepthTarget, depth_target, no_depth_target};
use stel_core::gc::v12_0_rsrc::attr_ring;
use stel_core::gc::{v12_0_cb_defs as e, v12_0_regs as r};
use stel_core::platform::{field_get, field_set};
use stel_core::pm4::Pm4Builder;
use stel_core::pm4_defs::{
    PACKET3_INDEX_BASE, PACKET3_INDEX_BUFFER_SIZE, PACKET3_SET_BASE, PACKET3_SET_CONTEXT_REG,
    PACKET3_SET_CONTEXT_REG_START, PACKET3_SET_SH_REG_START, PACKET3_SET_UCONFIG_REG,
    PACKET3_SET_UCONFIG_REG_INDEX, PACKET3_SET_UCONFIG_REG_START,
};
use stel_core::pm4_fields::{
    PFP_SET_BASE_BASE_INDEX, PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE,
    PFP_SET_UCONFIG_REG_INDEX_INDEX, PFP_SET_UCONFIG_REG_INDEX_INDEX_INDEX_TYPE,
};
use stel_core::props::IpTable;
use stel_core::reg::{Field, Reg};

use super::blend::blend_regs;
use super::depth::{bias_regs, depth_regs};
use super::dispatch::{ScratchRing, Space, UserData, set_regs, set_sh};
use super::export::PixelExportState;
use crate::blend::Blend;
use crate::cmd::State;
use crate::depth::{DepthBias, DepthStencil};
use crate::draw::{Draw, DrawResources, Multisample, Raster, Rendering};
use crate::state_defs::{index_type, polygon_mode, restart_index, topology};
use crate::vertex::IndexBuffer;
use crate::vk_defs::{
    VK_CULL_MODE_BACK_BIT, VK_CULL_MODE_FRONT_BIT, VK_FRONT_FACE_CLOCKWISE, VK_INDEX_TYPE_UINT16,
    VK_LINE_RASTERIZATION_MODE_RECTANGULAR, VK_POLYGON_MODE_LINE, VK_POLYGON_MODE_POINT,
    VK_PRIMITIVE_TOPOLOGY_LINE_LIST, VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY,
    VK_PRIMITIVE_TOPOLOGY_LINE_STRIP, VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY,
    VK_PRIMITIVE_TOPOLOGY_PATCH_LIST, VK_PRIMITIVE_TOPOLOGY_POINT_LIST, VkRect2D, VkViewport,
    zeroed,
};

pub(crate) const CONTEXT: Space = Space {
    packet: PACKET3_SET_CONTEXT_REG,
    start: PACKET3_SET_CONTEXT_REG_START,
};
pub(crate) const UCONFIG: Space = Space {
    packet: PACKET3_SET_UCONFIG_REG,
    start: PACKET3_SET_UCONFIG_REG_START,
};

fn set(p: &mut Pm4Builder, ips: &IpTable, reg: Reg, values: &[u32]) -> Result<(), Error> {
    set_regs(p, ips, CONTEXT, reg, values)
}

fn set_all(p: &mut Pm4Builder, ips: &IpTable, regs: &[(Reg, u32)]) -> Result<(), Error> {
    regs.iter().try_for_each(|&(reg, v)| set(p, ips, reg, &[v]))
}

fn invalid(what: &'static str) -> Error {
    ErrorKind::InvalidArgument.at(what, 0u8, 0u8)
}

/// A rectangle's corners as the scissor registers hold them: x in the low
/// half, y in the high, the bottom-right inclusive.
fn corners(x0: u32, y0: u32, x1: u32, y1: u32) -> [u32; 2] {
    [x0 | y0 << 16, (x1 - 1) | (y1 - 1) << 16]
}

#[derive(Clone, Copy)]
pub(crate) struct EmittedDraw {
    colors: [Option<ColorTarget>; TARGETS],
    depth: Option<DepthTarget>,
    area: VkRect2D,
    blend: Blend,
    depth_stencil: DepthStencil,
    bias: DepthBias,
    viewport: VkViewport,
    scissor: VkRect2D,
    raster: Raster,
    multisample: Multisample,
    pipe: usize,
    scratch: Option<ScratchRing>,
    tail_vgprs: u32,
    export: PixelExportState,
}

fn rect_eq(a: VkRect2D, b: VkRect2D) -> bool {
    a.offset.x == b.offset.x
        && a.offset.y == b.offset.y
        && a.extent.width == b.extent.width
        && a.extent.height == b.extent.height
}

fn vp_eq(a: VkViewport, b: VkViewport) -> bool {
    a.x.to_bits() == b.x.to_bits()
        && a.y.to_bits() == b.y.to_bits()
        && a.width.to_bits() == b.width.to_bits()
        && a.height.to_bits() == b.height.to_bits()
        && a.minDepth.to_bits() == b.minDepth.to_bits()
        && a.maxDepth.to_bits() == b.maxDepth.to_bits()
}

fn emit_shaders_and_draw(
    p: &mut Pm4Builder,
    ips: &IpTable,
    st: &State,
    res: &DrawResources,
    draw: Draw,
    prev: Option<&EmittedDraw>,
) -> Result<(), Error> {
    let pipe = res.pipe;
    let pipe_addr = pipe as *const _ as usize;
    let vs = &pipe.vs;
    let ps = &pipe.ps;

    let vs_dirty = prev.is_none_or(|e| e.pipe != pipe_addr);
    let topo_dirty = vs_dirty || prev.is_none_or(|e| e.raster.topology != st.draw.raster.topology);
    let ps_dirty = vs_dirty || prev.is_none_or(|e| e.tail_vgprs != res.tail_vgprs);
    let export_dirty = vs_dirty || prev.is_none_or(|e| e.export != res.export);

    if let Some(sr) = res.scratch
        && prev.is_none_or(|e| e.scratch != res.scratch)
    {
        set(
            p,
            ips,
            r::SPI_TMPRING_SIZE,
            &[sr.tmpring_size, (sr.va >> 8) as u32, (sr.va >> 40) as u32],
        )?;
    }
    if vs_dirty {
        let vs_va = pipe.vs_code.va;
        set_sh(p, ips, r::SPI_SHADER_PGM_HI_ES, &[(vs_va >> 40) as u32])?;
        set_sh(p, ips, r::SPI_SHADER_PGM_LO_ES, &[(vs_va >> 8) as u32])?;
        set_sh(p, ips, r::SPI_SHADER_PGM_RSRC1_GS, &vs.rsrc[..2])?;
        set_sh(p, ips, r::SPI_SHADER_PGM_RSRC4_GS, &[vs.rsrc[2]])?;

        let mut gs_out_cfg = field_set(
            0,
            r::SPI_SHADER_GS_OUT_CONFIG_PS_VS_EXPORT_COUNT,
            vs.outputs.len().max(1) as u32 - 1,
        );
        gs_out_cfg = field_set(
            gs_out_cfg,
            r::SPI_SHADER_GS_OUT_CONFIG_PS_PRIM_EXPORT_COUNT,
            vs.prim_param.is_some() as u32,
        );
        gs_out_cfg = field_set(
            gs_out_cfg,
            r::SPI_SHADER_GS_OUT_CONFIG_PS_NO_PC_EXPORT,
            (vs.outputs.is_empty() && vs.prim_param.is_none()) as u32,
        );
        gs_out_cfg = field_set(
            gs_out_cfg,
            r::SPI_SHADER_GS_OUT_CONFIG_PS_NUM_INTERP,
            ps.inputs.len() as u32,
        );
        set_sh(p, ips, r::SPI_SHADER_GS_OUT_CONFIG_PS, &[gs_out_cfg])?;

        let stages_en = field_set(0, r::VGT_SHADER_STAGES_EN_GS_EN, 0)
            | field_set(0, r::VGT_SHADER_STAGES_EN_GS_W32_EN, 1)
            | field_set(0, r::VGT_SHADER_STAGES_EN_PRIMGEN_PASSTHRU_NO_MSG, 1)
            | field_set(
                0,
                r::VGT_SHADER_STAGES_EN_NGG_WAVE_ID_EN,
                vs.user_data.xfb.is_some() as u32,
            );
        set(p, ips, r::VGT_SHADER_STAGES_EN, &[stages_en])?;
        set(p, ips, r::PA_CL_VS_OUT_CNTL, &[0])?;
        let gs_inst = field_set(0, r::VGT_GS_INSTANCE_CNT_CNT, 1)
            | field_set(0, r::VGT_GS_INSTANCE_CNT_ENABLE, 0);
        set(p, ips, r::VGT_GS_INSTANCE_CNT, &[gs_inst])?;
        set(
            p,
            ips,
            r::SPI_SHADER_IDX_FORMAT,
            &[field_set(
                0,
                r::SPI_SHADER_IDX_FORMAT_IDX0_EXPORT_FORMAT,
                e::SPI_SHADER_1COMP,
            )],
        )?;
        set(
            p,
            ips,
            r::SPI_SHADER_POS_FORMAT,
            &[field_set(
                0,
                r::SPI_SHADER_POS_FORMAT_POS0_EXPORT_FORMAT,
                e::SPI_SHADER_4COMP,
            )],
        )?;
        set(
            p,
            ips,
            r::GE_MAX_OUTPUT_PER_SUBGROUP,
            &[field_set(
                0,
                r::GE_MAX_OUTPUT_PER_SUBGROUP_MAX_VERTS_PER_SUBGROUP,
                vs.subgroup_verts,
            )],
        )?;
        set(
            p,
            ips,
            r::GE_NGG_SUBGRP_CNTL,
            &[field_set(0, r::GE_NGG_SUBGRP_CNTL_PRIM_AMP_FACTOR, 1)],
        )?;

        let mut ge_cntl = field_set(0, r::GE_CNTL_PRIMS_PER_SUBGRP, vs.subgroup_verts);
        ge_cntl = field_set(ge_cntl, r::GE_CNTL_VERTS_PER_SUBGRP, vs.subgroup_verts);
        ge_cntl = field_set(ge_cntl, r::GE_CNTL_PRIM_GRP_SIZE, 256);
        ge_cntl = field_set(ge_cntl, r::GE_CNTL_DIS_PG_SIZE_ADJUST_FOR_STRIP, 1);
        set_regs(p, ips, UCONFIG, r::GE_CNTL, &[ge_cntl])?;
        set_regs(p, ips, UCONFIG, r::VGT_PRIMITIVEID_EN, &[0])?;
    }
    if topo_dirty {
        let out_prim = match st.draw.raster.topology {
            VK_PRIMITIVE_TOPOLOGY_POINT_LIST => e::POINTLIST,
            VK_PRIMITIVE_TOPOLOGY_LINE_LIST
            | VK_PRIMITIVE_TOPOLOGY_LINE_STRIP
            | VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY
            | VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY => e::LINESTRIP,
            _ => e::TRISTRIP,
        };
        set_regs(
            p,
            ips,
            UCONFIG,
            r::VGT_GS_OUT_PRIM_TYPE,
            &[field_set(0, r::VGT_GS_OUT_PRIM_TYPE_OUTPRIM_TYPE, out_prim)],
        )?;
    }

    // The hardware loads these into s8 on.
    let user = UserData {
        reg0: r::SPI_SHADER_USER_DATA_GS_0,
        count: MAX_GRAPHICS_USER_SGPRS,
    };
    let ud = &vs.user_data;
    if ud.attr_ring.is_some() {
        let params = vs
            .prim_param
            .map_or(vs.outputs.len() as u32, |slot| u32::from(slot) + 1);
        let desc = attr_ring(res.rings_va, res.rings_bytes, params);
        user.set(p, ips, ud.attr_ring, &desc)?;
    }
    user.set_sets(p, ips, &ud.sets, st)?;
    user.set_va(p, ips, ud.vertex_table, res.vertex_table_va)?;
    user.set_va(p, ips, ud.xfb, res.xfb_table_va)?;
    let (base_vertex, base_instance) = match draw {
        Draw::Direct {
            first_vertex,
            first_instance,
            ..
        } => (first_vertex, first_instance),
        Draw::Indexed {
            vertex_offset,
            first_instance,
            ..
        } => (vertex_offset as u32, first_instance),
        Draw::Indirect { .. } => (0, 0),
        Draw::ByteCount { first_instance, .. } => (0, first_instance),
    };
    user.set(p, ips, Some(ud.base_vertex), &[base_vertex])?;
    user.set(p, ips, ud.base_instance, &[base_instance])?;
    // Where an indirect draw has the card write them, counted in dwords
    // from the first shader register; none for the instance is 0.
    let sh_dword = |sgpr: u8| -> Result<u32, Error> {
        let at = ips.reg_offset(GC_HWID, user.reg0.after(sgpr.into()))?;
        Ok(at.dword() - PACKET3_SET_SH_REG_START)
    };
    let first_vertex_reg = sh_dword(ud.base_vertex)?;
    let first_instance_reg = ud.base_instance.map(sh_dword).transpose()?.unwrap_or(0);
    user.set(p, ips, ud.view_index, &[res.view])?;
    user.set_push(p, ips, ud.push, st, res.vs_push_va)?;

    if ps_dirty {
        let ps_va = pipe.ps_code.va;
        let combined_vgprs = ps.num_vgprs.max(res.tail_vgprs);
        let vgprs_field = (combined_vgprs.max(1).div_ceil(8) - 1) & 0x3f;
        let rsrc1_ps = (ps.rsrc[0] & !0x3f) | vgprs_field;
        set_sh(
            p,
            ips,
            r::SPI_SHADER_PGM_LO_PS,
            &[(ps_va >> 8) as u32, (ps_va >> 40) as u32],
        )?;
        set_sh(p, ips, r::SPI_SHADER_PGM_RSRC1_PS, &[rsrc1_ps, ps.rsrc[1]])?;
        set_sh(p, ips, r::SPI_SHADER_PGM_RSRC4_PS, &[ps.rsrc[2]])?;
    }
    if vs_dirty {
        set(
            p,
            ips,
            r::SPI_PS_IN_CONTROL,
            &[field_set(0, r::SPI_PS_IN_CONTROL_PS_W32_EN, 1)],
        )?;
        set(p, ips, r::SPI_PS_INPUT_ENA, &[ps.spi_ps_input_ena])?;
        set(p, ips, r::SPI_PS_INPUT_ADDR, &[ps.spi_ps_input_ena])?;
        // An input the vertex stage does not give reads as the default
        // (`radv_emit_ps_inputs`, `offset_to_ps_input`).
        let absent = field_set(0, r::SPI_PS_INPUT_CNTL_0_OFFSET, 0x20)
            | field_set(0, r::SPI_PS_INPUT_CNTL_0_DEFAULT_VAL, 3);
        for (i, inp) in ps.inputs.iter().enumerate() {
            let slot = |slot: u32| field_set(0, r::SPI_PS_INPUT_CNTL_0_OFFSET, slot);
            let given = match inp.from {
                PsSource::Location(at) => vs.outputs.iter().position(|&loc| loc == at).map(|at| {
                    let flat = (inp.mode == InterpMode::Flat) as u32;
                    slot(at as u32) | field_set(0, r::SPI_PS_INPUT_CNTL_0_FLAT_SHADE, flat)
                }),
                PsSource::PointCoord => {
                    Some(slot(0x20) | field_set(0, r::SPI_PS_INPUT_CNTL_0_PT_SPRITE_TEX, 1))
                }
                PsSource::PrimitiveId => vs.prim_param.map(|at| {
                    slot(u32::from(at)) | field_set(0, r::SPI_PS_INPUT_CNTL_0_PRIM_ATTR, 1)
                }),
            };
            let cntl = given.unwrap_or(absent);
            set(p, ips, r::SPI_PS_INPUT_CNTL_0.after(i as u32), &[cntl])?;
        }
    }
    if export_dirty {
        set(
            p,
            ips,
            r::SPI_SHADER_Z_FORMAT,
            &[field_set(
                0,
                r::SPI_SHADER_Z_FORMAT_Z_EXPORT_FORMAT,
                res.export.z_format,
            )],
        )?;
        set(p, ips, r::SPI_SHADER_COL_FORMAT, &[res.export.col_format])?;
        set(p, ips, r::CB_SHADER_MASK, &[res.export.cb_shader_mask])?;
        set(
            p,
            ips,
            r::SX_PS_DOWNCONVERT,
            &[res.export.sx_ps_downconvert],
        )?;
        set(
            p,
            ips,
            r::SX_BLEND_OPT_EPSILON,
            &[res.export.sx_blend_opt_epsilon],
        )?;
        set(
            p,
            ips,
            r::SX_BLEND_OPT_CONTROL,
            &[res.export.sx_blend_opt_control],
        )?;

        let z_order = if ps.early_fragment_tests || !ps.writes_memory {
            e::EARLY_Z_THEN_LATE_Z
        } else {
            e::LATE_Z
        };
        let mut db_shader = field_set(
            0,
            r::DB_SHADER_CONTROL_Z_EXPORT_ENABLE,
            ps.writes_depth as u32,
        );
        let tail = &res.export.tail_key;
        db_shader = field_set(
            db_shader,
            r::DB_SHADER_CONTROL_MASK_EXPORT_ENABLE,
            (ps.writes_mask && !tail.mask_kills) as u32,
        );
        db_shader = field_set(
            db_shader,
            r::DB_SHADER_CONTROL_KILL_ENABLE,
            (ps.can_discard || tail.mask_kills) as u32,
        );
        db_shader = field_set(db_shader, r::DB_SHADER_CONTROL_Z_ORDER, z_order);
        db_shader = field_set(
            db_shader,
            r::DB_SHADER_CONTROL_DEPTH_BEFORE_SHADER,
            ps.early_fragment_tests as u32,
        );
        db_shader = field_set(
            db_shader,
            r::DB_SHADER_CONTROL_EXEC_ON_HIER_FAIL,
            ps.writes_memory as u32,
        );
        db_shader = field_set(
            db_shader,
            r::DB_SHADER_CONTROL_EXEC_ON_NOOP,
            ps.writes_memory as u32,
        );
        set(p, ips, r::DB_SHADER_CONTROL, &[db_shader])?;
        set(
            p,
            ips,
            r::PA_SC_HISZ_CONTROL,
            &[field_set(0, r::PA_SC_HISZ_CONTROL_ROUND, 2)],
        )?;
    }

    let user = UserData {
        reg0: r::SPI_SHADER_USER_DATA_PS_0,
        count: MAX_GRAPHICS_USER_SGPRS,
    };
    let ud = &ps.user_data;
    user.set_va(p, ips, Some(ud.epilog_pc), res.tail_va)?;
    user.set_sets(p, ips, &ud.sets, st)?;
    user.set_push(p, ips, ud.push, st, res.ps_push_va)?;
    user.set(p, ips, ud.view_index, &[res.view])?;
    let ms = &st.draw.multisample;
    user.set(p, ips, ud.iter_mask, &[ms.iter_mask()])?;
    user.set(p, ips, ud.sample_locs, &sample_locs(ms.samples.max(1)))?;

    match draw {
        Draw::Direct {
            vertices,
            instances,
            ..
        } => {
            p.num_instances(instances)?;
            p.draw_index_auto(vertices)
        }
        Draw::Indexed {
            indices,
            instances,
            first_index,
            ..
        } => {
            let ib = st
                .index
                .ok_or_else(|| invalid("an indexed draw without indices"))?;
            let elem = if ib.ty == VK_INDEX_TYPE_UINT16 { 2 } else { 4 };
            let max_count = (ib.bytes / elem).saturating_sub(first_index as u64);
            let start = ib.va + first_index as u64 * elem;
            p.num_instances(instances)?;
            p.draw_index_2(max_count.min(u32::MAX as u64) as u32, start, indices)
        }
        Draw::Indirect {
            indexed,
            count,
            stride,
            count_va,
            ..
        } => p.draw_indirect_multi(
            indexed,
            (first_vertex_reg, first_instance_reg),
            count,
            stride,
            count_va,
        ),
        Draw::ByteCount {
            instances,
            counter_va,
            counter_offset,
            stride,
            ..
        } => {
            set_all(
                p,
                ips,
                &[
                    (r::VGT_STRMOUT_DRAW_OPAQUE_VERTEX_STRIDE, stride),
                    (r::VGT_STRMOUT_DRAW_OPAQUE_OFFSET, counter_offset),
                ],
            )?;
            let filled = ips
                .reg_offset(GC_HWID, r::VGT_STRMOUT_DRAW_OPAQUE_BUFFER_FILLED_SIZE)?
                .dword()
                - PACKET3_SET_CONTEXT_REG_START;
            p.load_context_reg_index(filled, 1, counter_va)?;
            p.num_instances(instances)?;
            p.draw_index_auto_opaque()?;
            for _ in 0..3 {
                p.event_write(e::SQ_NON_EVENT, 0)?;
            }
            Ok(())
        }
    }
}

pub(crate) fn emit_draw(
    p: &mut Pm4Builder,
    ips: &IpTable,
    gb_addr_config: u32,
    st: &State,
    res: &DrawResources,
    draw: Draw,
    prev: Option<&EmittedDraw>,
) -> Result<EmittedDraw, Error> {
    let tile_pipes = 1 << field_get(gb_addr_config, r::GB_ADDR_CONFIG_NUM_PIPES);
    let (vp, sc) = emit_inputs(p, ips, tile_pipes, st, &res.rendering, draw, prev)?;
    emit_shaders_and_draw(p, ips, st, res, draw, prev)?;
    Ok(EmittedDraw {
        colors: res.rendering.colors,
        depth: res.rendering.depth,
        area: res.rendering.area,
        blend: st.draw.blend,
        depth_stencil: st.draw.depth,
        bias: st.draw.bias,
        viewport: vp,
        scissor: sc,
        raster: st.draw.raster,
        multisample: st.draw.multisample,
        pipe: res.pipe as *const _ as usize,
        scratch: res.scratch.or_else(|| prev.and_then(|e| e.scratch)),
        tail_vgprs: res.tail_vgprs,
        export: res.export,
    })
}

fn emit_inputs(
    p: &mut Pm4Builder,
    ips: &IpTable,
    tile_pipes: u32,
    st: &State,
    rendering: &Rendering,
    draw: Draw,
    prev: Option<&EmittedDraw>,
) -> Result<(VkViewport, VkRect2D), Error> {
    let vp_sc = emit_state(p, ips, tile_pipes, st, rendering, prev)?;
    emit_index(p, ips, st, draw)?;
    if let Draw::Indirect { va, .. } = draw {
        // The base the indirect draw packet's offsets count from (radv
        // writes the command's own address and offset 0).
        p.push(Pm4Builder::type3_header(PACKET3_SET_BASE, 3))?;
        p.push(field_set(
            0,
            PFP_SET_BASE_BASE_INDEX.1,
            PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE,
        ))?;
        p.push(va as u32)?;
        p.push((va >> 32) as u32)?;
    }
    Ok(vp_sc)
}

fn emit_state(
    p: &mut Pm4Builder,
    ips: &IpTable,
    tile_pipes: u32,
    st: &State,
    rendering: &Rendering,
    prev: Option<&EmittedDraw>,
) -> Result<(VkViewport, VkRect2D), Error> {
    // A draw that rasterizes nothing is placed nowhere, and its pipeline
    // need say no place: an empty one serves.
    let nowhere = st
        .draw
        .raster
        .discard
        .then_some((zeroed::<VkViewport>(), zeroed::<VkRect2D>()));
    let vp =
        (st.draw.viewport.or(nowhere.map(|n| n.0))).ok_or(invalid("a draw without a viewport"))?;
    let sc =
        (st.draw.scissor.or(nowhere.map(|n| n.1))).ok_or(invalid("a draw without a scissor"))?;
    let colors_dirty = prev.is_none_or(|e| e.colors != rendering.colors);
    let depth_dirty = prev.is_none_or(|e| e.depth != rendering.depth);
    let blend_dirty = colors_dirty || prev.is_none_or(|e| e.blend != st.draw.blend);
    let depth_regs_dirty = depth_dirty || prev.is_none_or(|e| e.depth_stencil != st.draw.depth);
    let bias_dirty = depth_dirty || prev.is_none_or(|e| e.bias != st.draw.bias);
    let area_dirty = prev.is_none_or(|e| !rect_eq(e.area, rendering.area));
    let vp_changed = prev.is_none_or(|e| !vp_eq(e.viewport, vp));
    let raster_changed = prev.is_none_or(|e| e.raster != st.draw.raster);
    let scissor_dirty = vp_changed || prev.is_none_or(|e| !rect_eq(e.scissor, sc));
    let ms_dirty = prev.is_none_or(|e| e.multisample != st.draw.multisample);

    if colors_dirty {
        for (i, t) in rendering.colors.iter().enumerate() {
            match t {
                Some(t) => set_all(p, ips, &color_target(t, i))?,
                None => set_all(p, ips, &[no_color_target(i)])?,
            }
        }
    }
    if blend_dirty {
        let blend = blend_regs(&st.draw.blend, &rendering.colors).ok_or(invalid("blend state"))?;
        set_all(p, ips, &blend)?;
    }
    let depth = rendering.depth.as_ref();
    if depth_dirty {
        match depth {
            Some(t) => set_all(p, ips, &depth_target(t))?,
            None => set_all(p, ips, &no_depth_target())?,
        }
    }
    if depth_regs_dirty {
        let tests = depth_regs(&st.draw.depth, depth).ok_or(invalid("stencil op"))?;
        set_all(p, ips, &tests)?;
    }
    if bias_dirty {
        let (bias, fmt) = bias_regs(&st.draw.bias, depth);
        set(p, ips, r::PA_SU_POLY_OFFSET_CLAMP, &bias)?;
        set(p, ips, r::PA_SU_POLY_OFFSET_DB_FMT_CNTL, &[fmt])?;
    }
    if area_dirty {
        emit_area(p, ips, rendering)?;
    }
    if vp_changed || raster_changed || depth_dirty {
        emit_viewport(p, ips, &vp, &st.draw.raster, depth)?;
    }
    if vp_changed || raster_changed {
        emit_guardband(p, ips, &vp, &st.draw.raster)?;
    }
    if scissor_dirty {
        emit_scissor(p, ips, &sc, &vp)?;
    }
    if raster_changed {
        emit_raster(p, ips, &st.draw.raster)?;
    }
    if ms_dirty {
        emit_coverage(p, ips, tile_pipes, &st.draw.multisample)?;
    }
    Ok((vp, sc))
}

const fn pack_locs(locs: [(i8, i8); 4]) -> u32 {
    let mut v = 0u32;
    let mut i = 0;
    while i < 4 {
        let (x, y) = locs[i];
        v |= ((x as u32) & 0xf) << (i * 8);
        v |= ((y as u32) & 0xf) << (i * 8 + 4);
        i += 1;
    }
    v
}

/// Vulkan's standard sample locations, four samples a word, as a pixel's
/// `PA_SC_AA_SAMPLE_LOCS_PIXEL_*_0` and `_1` hold them.
fn sample_locs(samples: u32) -> [u32; 2] {
    match samples {
        2 => [pack_locs([(4, 4), (-4, -4), (0, 0), (0, 0)]); 2],
        4 => [pack_locs([(-2, -6), (6, -2), (-6, 2), (2, 6)]); 2],
        8 => [
            pack_locs([(1, -3), (-1, 3), (5, 1), (-3, -5)]),
            pack_locs([(-5, 5), (-7, -1), (3, 7), (7, -7)]),
        ],
        _ => [0; 2],
    }
}

/// Default Vulkan sample locations and centroid priorities, as
/// `radv_emit_default_sample_locations` emits them on gfx12.
fn emit_sample_locations(p: &mut Pm4Builder, ips: &IpTable, samples: u32) -> Result<(), Error> {
    let centroid: u64 = match samples {
        2 => 0x1010_1010_1010_1010,
        4 => 0x3210_3210_3210_3210,
        8 => 0x7654_3210_7654_3210,
        _ => 0,
    };
    let [w0, w1] = sample_locs(samples);
    if samples == 8 {
        let seq = [w0, w1, 0, 0, w0, w1, 0, 0, w0, w1, 0, 0, w0, w1];
        set(p, ips, r::PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y0_0, &seq)?;
    } else {
        for reg in [
            r::PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y0_0,
            r::PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y0_0,
            r::PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y1_0,
            r::PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y1_0,
        ] {
            set(p, ips, reg, &[w0])?;
        }
    }
    set(
        p,
        ips,
        r::PA_SC_CENTROID_PRIORITY_0,
        &[centroid as u32, (centroid >> 32) as u32],
    )
}

/// Coverage and the scan converter's walk, as radv writes them for 1 to 8
/// samples per pixel, no sample shading, conservative rasterization, line
/// stipple, discard rectangles, hiz or vrs attachment
/// (`radv_emit_msaa_state`, `radv_emit_default_sample_locations`,
/// `radv_get_disabled_binning_state`).
fn emit_coverage(
    p: &mut Pm4Builder,
    ips: &IpTable,
    tile_pipes: u32,
    ms: &Multisample,
) -> Result<(), Error> {
    let all = |fs: &[(Field, u32)]| fs.iter().fold(0, |m, &(f, v)| field_set(m, f, v));
    let samples = ms.samples.max(1);
    let log_samples = samples.ilog2().min(3);
    let msaa = samples > 1;
    let per_sample = ms.invocations() > 1;
    let half = ms.mask & 0xffff;
    let mask = half | (half << 16);
    set(p, ips, r::PA_SC_AA_MASK_X0Y0_X1Y0, &[mask, mask])?;
    let aa_config = if msaa {
        all(&[
            (r::PA_SC_AA_CONFIG_MSAA_NUM_SAMPLES, log_samples),
            (r::PA_SC_AA_CONFIG_MSAA_EXPOSED_SAMPLES, log_samples),
            (r::PA_SC_AA_CONFIG_PS_ITER_SAMPLES, ms.invocations().ilog2()),
        ])
    } else {
        0
    };
    set(p, ips, r::PA_SC_AA_CONFIG, &[aa_config])?;
    let mode0 = all(&[
        (r::PA_SC_MODE_CNTL_0_ALTERNATE_RBS_PER_TILE, 1),
        (r::PA_SC_MODE_CNTL_0_VPORT_SCISSOR_ENABLE, 1),
        (r::PA_SC_MODE_CNTL_0_MSAA_ENABLE, msaa as u32),
    ]);
    set(p, ips, r::PA_SC_MODE_CNTL_0, &[mode0])?;
    // radv's dithered alpha-to-coverage offsets, written whether or not it is on.
    let a2m = all(&[
        (
            r::DB_ALPHA_TO_MASK_ALPHA_TO_MASK_ENABLE,
            ms.alpha_to_coverage as u32,
        ),
        (r::DB_ALPHA_TO_MASK_ALPHA_TO_MASK_OFFSET0, 3),
        (r::DB_ALPHA_TO_MASK_ALPHA_TO_MASK_OFFSET1, 1),
        (r::DB_ALPHA_TO_MASK_ALPHA_TO_MASK_OFFSET2, 0),
        (r::DB_ALPHA_TO_MASK_ALPHA_TO_MASK_OFFSET3, 2),
        (r::DB_ALPHA_TO_MASK_OFFSET_ROUND, 1),
    ]);
    set(p, ips, r::DB_ALPHA_TO_MASK, &[a2m])?;
    let max_dist = [0, 4, 6, 7][log_samples as usize];
    set(
        p,
        ips,
        r::PA_SC_SAMPLE_PROPERTIES,
        &[field_set(
            0,
            r::PA_SC_SAMPLE_PROPERTIES_MAX_SAMPLE_DIST,
            max_dist,
        )],
    )?;
    let mut eqaa = all(&[
        (r::DB_EQAA_HIGH_QUALITY_INTERSECTIONS, 1),
        (r::DB_EQAA_STATIC_ANCHOR_ASSOCIATIONS, 1),
    ]);
    if msaa {
        eqaa = field_set(eqaa, r::DB_EQAA_MASK_EXPORT_NUM_SAMPLES, log_samples);
        eqaa = field_set(eqaa, r::DB_EQAA_ALPHA_TO_MASK_NUM_SAMPLES, log_samples);
    }
    set(p, ips, r::DB_EQAA, &[eqaa])?;
    emit_sample_locations(p, ips, samples)?;
    let conservative = field_set(
        0,
        r::PA_SC_CONSERVATIVE_RASTERIZATION_CNTL_NULL_SQUAD_AA_MASK_ENABLE,
        1,
    );
    set(
        p,
        ips,
        r::PA_SC_CONSERVATIVE_RASTERIZATION_CNTL,
        &[conservative],
    )?;
    // Each bit is one combination of the four cliprects; all pass when none is set.
    set(p, ips, r::PA_SC_CLIPRECT_RULE, &[0xffff])?;
    let mode1 = all(&[
        (r::PA_SC_MODE_CNTL_1_WALK_FENCE_ENABLE, 1),
        (
            r::PA_SC_MODE_CNTL_1_WALK_FENCE_SIZE,
            if tile_pipes == 2 { 2 } else { 3 },
        ),
        (r::PA_SC_MODE_CNTL_1_SUPERTILE_WALK_ORDER_ENABLE, 1),
        (r::PA_SC_MODE_CNTL_1_TILE_WALK_ORDER_ENABLE, 1),
        (
            r::PA_SC_MODE_CNTL_1_MULTI_SHADER_ENGINE_PRIM_DISCARD_ENABLE,
            1,
        ),
        (r::PA_SC_MODE_CNTL_1_FORCE_EOV_CNTDWN_ENABLE, 1),
        (r::PA_SC_MODE_CNTL_1_FORCE_EOV_REZ_ENABLE, 1),
        (r::PA_SC_MODE_CNTL_1_WALK_ALIGN8_PRIM_FITS_ST, 1),
        (r::PA_SC_MODE_CNTL_1_PS_ITER_SAMPLE, per_sample as u32),
    ]);
    set(p, ips, r::PA_SC_MODE_CNTL_1, &[mode1])?;
    // A fragment's coordinate is its center's, or, shaded per sample, its
    // sample's.
    let baryc = all(&[
        (
            r::SPI_BARYC_CNTL_POS_FLOAT_LOCATION,
            if per_sample { 2 } else { 0 },
        ),
        (r::SPI_BARYC_CNTL_FRONT_FACE_ALL_BITS, 1),
    ]);
    set(p, ips, r::SPI_BARYC_CNTL, &[baryc])?;
    // The rate the card shades at is its shading-rate combiners'; sample
    // shading overrides it with `PS_ITER_SAMPLES` (`radv_emit_fsr_state`).
    let vrs = if per_sample {
        e::SC_VRS_COMB_MODE_OVERRIDE
    } else {
        0
    };
    set(
        p,
        ips,
        r::PA_CL_VRS_CNTL,
        &[field_set(
            0,
            r::PA_CL_VRS_CNTL_SAMPLE_ITER_COMBINER_MODE,
            vrs,
        )],
    )?;
    // Binning off; gfx12 still wants 128x128 bins named (2 = log2(128) - 5).
    let binner = all(&[
        (r::PA_SC_BINNER_CNTL_0_BINNING_MODE, e::BINNING_DISABLED),
        (r::PA_SC_BINNER_CNTL_0_BIN_SIZE_X_EXTEND, 2),
        (r::PA_SC_BINNER_CNTL_0_BIN_SIZE_Y_EXTEND, 2),
        (r::PA_SC_BINNER_CNTL_0_DISABLE_START_OF_PRIM, 1),
        (r::PA_SC_BINNER_CNTL_0_FPOVS_PER_BATCH, 63),
        (r::PA_SC_BINNER_CNTL_0_OPTIMAL_BIN_SELECTION, 1),
        (r::PA_SC_BINNER_CNTL_0_FLUSH_ON_BINNING_TRANSITION, 1),
    ]);
    set(p, ips, r::PA_SC_BINNER_CNTL_0, &[binner])
}

/// The guard band: how far past the viewport, in clip space, primitives
/// are kept whole rather than clipped, and the screen offset that centres
/// the viewport in the rasterizer's 16.8 fixed-point range
/// (`radv_emit_guardband_state` over mesa's `ac_compute_guardband`).
fn emit_guardband(
    p: &mut Pm4Builder,
    ips: &IpTable,
    v: &VkViewport,
    ra: &Raster,
) -> Result<(), Error> {
    let g = guardband(v, ra);
    set(
        p,
        ips,
        r::PA_CL_GB_VERT_CLIP_ADJ,
        &[g.clip[1], g.discard[1], g.clip[0], g.discard[0]].map(f32::to_bits),
    )?;
    let offset = field_set(
        0,
        r::PA_SU_HARDWARE_SCREEN_OFFSET_HW_SCREEN_OFFSET_X,
        g.offset[0] >> 4,
    ) | field_set(
        0,
        r::PA_SU_HARDWARE_SCREEN_OFFSET_HW_SCREEN_OFFSET_Y,
        g.offset[1] >> 4,
    );
    set(p, ips, r::PA_SU_HARDWARE_SCREEN_OFFSET, &[offset])
}

#[derive(Debug, PartialEq)]
struct Guardband {
    clip: [f32; 2],
    discard: [f32; 2],
    offset: [u32; 2],
}

fn guardband(v: &VkViewport, ra: &Raster) -> Guardband {
    // The viewport's pixel bounds (`radv_scissor_from_viewport`).
    let bounds = |at: f32, size: f32| {
        let (mid, half) = (at + size / 2.0, (size / 2.0).abs());
        ((mid - half) as i32, (mid + half).ceil() as i32)
    };
    let x = bounds(v.x, v.width);
    let y = bounds(v.y, v.height);
    // Wide points and lines reach past their vertices (mesa's discard distance).
    let reach = match ra.topology {
        VK_PRIMITIVE_TOPOLOGY_POINT_LIST => 8191.875,
        VK_PRIMITIVE_TOPOLOGY_LINE_LIST
        | VK_PRIMITIVE_TOPOLOGY_LINE_STRIP
        | VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY
        | VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY => ra.line_width,
        _ if ra.polygon_mode == VK_POLYGON_MODE_POINT => 8191.875,
        _ if ra.polygon_mode == VK_POLYGON_MODE_LINE => ra.line_width,
        _ => 0.0,
    };
    struct GuardbandAxis {
        clip: f32,
        discard: f32,
        offset: u32,
    }
    let axis = |(min, max): (i32, i32)| {
        // gfx11+ aligns the offset to 32 pixels; gfx12 lets it reach 32768.
        let offset = ((min + max) / 2).clamp(0, 32768) as u32 & !31;
        let (min, max) = ((min - offset as i32) as f32, (max - offset as i32) as f32);
        let translate = (min + max) / 2.0;
        let scale = if min == max { 0.5 } else { max - translate };
        // 16.8 fixed point holds [-32769, 32768].
        let range = 65536.0 / 2.0;
        let lo = (-range - 1.0 - translate) / scale;
        let hi = (range - translate) / scale;
        let clip = (-lo).min(hi).max(1.0);
        // mesa widens this sum to double.
        let discard = ((1.0 + f64::from(reach) / (2.0 * f64::from(scale))) as f32).min(clip);
        GuardbandAxis {
            clip,
            discard,
            offset,
        }
    };
    let gx = axis(x);
    let gy = axis(y);
    Guardband {
        clip: [gx.clip, gy.clip],
        discard: [gx.discard, gy.discard],
        offset: [gx.offset, gy.offset],
    }
}

/// The window scissor is the render area; the screen scissor is the
/// smallest bound target (radv: the framebuffer, which is no larger than
/// any attachment). Without a target the screen is the render area's far
/// corner.
fn emit_area(p: &mut Pm4Builder, ips: &IpTable, rendering: &Rendering) -> Result<(), Error> {
    let a = rendering.area;
    let (x, y) = (a.offset.x.max(0) as u32, a.offset.y.max(0) as u32);
    let (x1, y1) = (x + a.extent.width, y + a.extent.height);
    if x1 <= x || y1 <= y {
        return Err(ErrorKind::InvalidArgument.at(
            "an empty render area",
            a.extent.width,
            a.extent.height,
        ));
    }
    set(p, ips, r::PA_SC_WINDOW_SCISSOR_TL, &corners(x, y, x1, y1))?;
    let colors = rendering
        .colors
        .iter()
        .flatten()
        .map(|t| (t.width, t.height));
    let depth = rendering.depth.iter().map(|t| (t.width, t.height));
    let (w, h) = colors
        .chain(depth)
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1)))
        .unwrap_or((x1, y1));
    set(p, ips, r::PA_SC_SCREEN_SCISSOR_TL, &[0, w | h << 16])
}

/// Viewport 0 as radv's transform gives it: x and y scale by half the
/// extent about its centre, z scales by the depth range from its minimum.
/// The eight registers are one run on gfx12, from `PA_CL_VPORT_XSCALE` to
/// `PA_SC_VPORT_ZMAX_0`. Depth is clamped to the viewport's range when
/// clamping is on and to 0..1 when not; a depth target clamps to 0..1 as
/// well (no unrestricted depth range), and keeps the hardware's clamp on.
fn emit_viewport(
    p: &mut Pm4Builder,
    ips: &IpTable,
    v: &VkViewport,
    ra: &Raster,
    depth: Option<&DepthTarget>,
) -> Result<(), Error> {
    let (sx, sy) = (v.width / 2.0, v.height / 2.0);
    let has_depth = depth.is_some_and(|t| t.format != e::Z_INVALID);
    let (mut zmin, mut zmax) = if ra.depth_clamp {
        (v.minDepth.min(v.maxDepth), v.minDepth.max(v.maxDepth))
    } else {
        (0.0, 1.0)
    };
    if has_depth {
        (zmin, zmax) = (zmin.clamp(0.0, 1.0), zmax.clamp(0.0, 1.0));
    }
    let values = [
        sx,
        v.x + sx,
        sy,
        v.y + sy,
        v.maxDepth - v.minDepth,
        v.minDepth,
        zmin,
        zmax,
    ];
    set(p, ips, r::PA_CL_VPORT_XSCALE, &values.map(f32::to_bits))?;
    let off = !ra.depth_clamp && !has_depth;
    let control = field_set(0, r::DB_VIEWPORT_CONTROL_DISABLE_VIEWPORT_CLAMP, off as u32);
    set(p, ips, r::DB_VIEWPORT_CONTROL, &[control])
}

/// Scissor 0, cut to the viewport's bounds as radv cuts it (the viewport's
/// left and top edges truncated, its right and bottom rounded up). An empty
/// scissor is written as radv writes it on gfx12, whose bottom-right is
/// inclusive: top-left 1,1 and bottom-right 0,0.
fn emit_scissor(
    p: &mut Pm4Builder,
    ips: &IpTable,
    s: &VkRect2D,
    v: &VkViewport,
) -> Result<(), Error> {
    let edges = |at: f32, size: f32| {
        let (mid, half) = (at + size / 2.0, (size / 2.0).abs());
        ((mid - half) as i64, (mid + half).ceil() as i64)
    };
    let (vx0, vx1) = edges(v.x, v.width);
    let (vy0, vy1) = edges(v.y, v.height);
    let (sx, sy) = (s.offset.x as i64, s.offset.y as i64);
    let x0 = sx.max(vx0).max(0);
    let y0 = sy.max(vy0).max(0);
    let x1 = (sx + s.extent.width as i64).min(vx1);
    let y1 = (sy + s.extent.height as i64).min(vy1);
    let regs = if x1 <= x0 || y1 <= y0 {
        corners(1, 1, 1, 1)
    } else {
        corners(x0 as u32, y0 as u32, x1 as u32, y1 as u32)
    };
    set(p, ips, r::PA_SC_VPORT_SCISSOR_0_TL, &regs)
}

/// Culling, winding, polygon mode, depth bias, lines, clipping and the
/// primitive type (`radv_emit_raster_state`). Clip space is Vulkan's (z
/// from 0 to 1) and depth is clipped unless clamped; the viewport transform
/// being always on, with w exported as w, is the queue preamble's
/// (`PA_CL_VTE_CNTL`).
fn emit_raster(p: &mut Pm4Builder, ips: &IpTable, ra: &Raster) -> Result<(), Error> {
    let fill = polygon_mode(ra.polygon_mode).ok_or(invalid("polygon mode"))?;
    let bias = ra.depth_bias as u32;
    let cull = |bit| (ra.cull & bit != 0) as u32;
    let fields = [
        (
            r::PA_SU_SC_MODE_CNTL_CULL_FRONT,
            cull(VK_CULL_MODE_FRONT_BIT),
        ),
        (r::PA_SU_SC_MODE_CNTL_CULL_BACK, cull(VK_CULL_MODE_BACK_BIT)),
        (
            r::PA_SU_SC_MODE_CNTL_FACE,
            (ra.front_face == VK_FRONT_FACE_CLOCKWISE) as u32,
        ),
        (r::PA_SU_SC_MODE_CNTL_POLY_OFFSET_FRONT_ENABLE, bias),
        (r::PA_SU_SC_MODE_CNTL_POLY_OFFSET_BACK_ENABLE, bias),
        (r::PA_SU_SC_MODE_CNTL_POLY_OFFSET_PARA_ENABLE, bias),
        (
            r::PA_SU_SC_MODE_CNTL_POLY_MODE,
            (fill != e::X_DRAW_TRIANGLES) as u32,
        ),
        (r::PA_SU_SC_MODE_CNTL_POLYMODE_FRONT_PTYPE, fill),
        (r::PA_SU_SC_MODE_CNTL_POLYMODE_BACK_PTYPE, fill),
    ];
    let mode = fields.iter().fold(0, |m, &(f, v)| field_set(m, f, v));
    set(p, ips, r::PA_SU_SC_MODE_CNTL, &[mode])?;

    // Line width in eighths of a pixel.
    let width = (ra.line_width * 8.0).clamp(0.0, 65535.0) as u32;
    let line = field_set(0, r::PA_SU_LINE_CNTL_WIDTH, width);
    set(p, ips, r::PA_SU_LINE_CNTL, &[line])?;
    // A rectangular line ends square to its direction; every other kind
    // ends along an axis, as the card's own lines do.
    let square = ra.line_mode == VK_LINE_RASTERIZATION_MODE_RECTANGULAR;
    let ends = field_set(
        0,
        r::PA_SC_LINE_CNTL_PERPENDICULAR_ENDCAP_ENA,
        square as u32,
    );
    set(p, ips, r::PA_SC_LINE_CNTL, &[ends])?;
    // Stippling restarts with each line of a list, and with each strip.
    let list = ra.topology == VK_PRIMITIVE_TOPOLOGY_LINE_LIST
        || ra.topology == VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY;
    let reset = field_set(
        0,
        r::PA_SC_LINE_STIPPLE_RESET_AUTO_RESET_CNTL,
        if list { 1 } else { 2 },
    );
    set(p, ips, r::PA_SC_LINE_STIPPLE_RESET, &[reset])?;

    let unclipped = !ra.depth_clip as u32;
    let fields = [
        (r::PA_CL_CLIP_CNTL_DX_CLIP_SPACE_DEF, 1),
        (r::PA_CL_CLIP_CNTL_DX_LINEAR_ATTR_CLIP_ENA, 1),
        (r::PA_CL_CLIP_CNTL_ZCLIP_NEAR_DISABLE, unclipped),
        (r::PA_CL_CLIP_CNTL_ZCLIP_FAR_DISABLE, unclipped),
        (r::PA_CL_CLIP_CNTL_DX_RASTERIZATION_KILL, ra.discard as u32),
    ];
    let clip = fields.iter().fold(0, |m, &(f, v)| field_set(m, f, v));
    set(p, ips, r::PA_CL_CLIP_CNTL, &[clip])?;

    // Patch lists need tessellation shaders, which do not exist.
    let prim = topology(ra.topology)
        .filter(|_| ra.topology != VK_PRIMITIVE_TOPOLOGY_PATCH_LIST)
        .ok_or(invalid("primitive topology"))?;
    // mesa writes the primitive type with index 1 on every gfx9 and later
    // (`ac_cmdbuf_set_ucfg_reg_idx`); AMD's gfx12 packet table calls that
    // index reserved. mesa is what has run on the card, so it is followed.
    let prim = field_set(0, r::VGT_PRIMITIVE_TYPE_PRIM_TYPE, prim);
    set_uconfig_index(p, ips, r::VGT_PRIMITIVE_TYPE, 1, prim)?;

    // Draws without indices ignore restarting (radv keeps the hardware's
    // switch for that set rather than turning restart off per draw).
    let fields = [
        (
            r::GE_MULTI_PRIM_IB_RESET_EN_RESET_EN,
            ra.primitive_restart as u32,
        ),
        (r::GE_MULTI_PRIM_IB_RESET_EN_DISABLE_FOR_AUTO_INDEX, 1),
    ];
    let restart = fields.iter().fold(0, |m, &(f, v)| field_set(m, f, v));
    set_regs(p, ips, UCONFIG, r::GE_MULTI_PRIM_IB_RESET_EN, &[restart])
}

fn set_uconfig_index(
    p: &mut Pm4Builder,
    ips: &IpTable,
    reg: Reg,
    index: u32,
    value: u32,
) -> Result<(), Error> {
    let at = ips.reg_offset(GC_HWID, reg)?.dword() - PACKET3_SET_UCONFIG_REG_START;
    p.push(Pm4Builder::type3_header(PACKET3_SET_UCONFIG_REG_INDEX, 2))?;
    p.push(field_set(at, PFP_SET_UCONFIG_REG_INDEX_INDEX.1, index))?;
    p.push(value)
}

/// An indexed draw's index buffer (`radv_emit_index_buffer`, and the index
/// type and restart index of `radv_emit_draw_registers`): the type, where
/// the indices start and how many lie between there and the buffer's end.
fn emit_index(p: &mut Pm4Builder, ips: &IpTable, st: &State, draw: Draw) -> Result<(), Error> {
    let first = match draw {
        Draw::Indexed { first_index, .. } => first_index,
        Draw::Indirect { indexed: true, .. } => 0,
        Draw::Direct { .. } | Draw::Indirect { indexed: false, .. } | Draw::ByteCount { .. } => {
            return Ok(());
        }
    };
    let IndexBuffer { va, bytes, ty } =
        st.index.ok_or(invalid("an indexed draw without indices"))?;
    let hw = index_type(ty).ok_or(invalid("index type"))?;
    let size = if ty == VK_INDEX_TYPE_UINT16 { 2 } else { 4 };
    let count = (bytes / size).saturating_sub(first as u64);
    let start = va + first as u64 * size;
    let value = field_set(0, r::VGT_INDEX_TYPE_INDEX_TYPE, hw);
    let index = PFP_SET_UCONFIG_REG_INDEX_INDEX_INDEX_TYPE;
    set_uconfig_index(p, ips, r::VGT_INDEX_TYPE, index, value)?;
    if st.draw.raster.primitive_restart {
        let at = restart_index(ty).ok_or(invalid("index type"))?;
        set(p, ips, r::VGT_MULTI_PRIM_IB_RESET_INDX, &[at])?;
    }
    p.push(Pm4Builder::type3_header(PACKET3_INDEX_BASE, 2))?;
    p.push(start as u32)?;
    p.push((start >> 32) as u32)?;
    p.push(Pm4Builder::type3_header(PACKET3_INDEX_BUFFER_SIZE, 1))?;
    p.push(count.min(u32::MAX as u64) as u32)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use stel_core::gc::v12_0_cb::{ColorEncoding, ColorTarget, TARGETS};
    use stel_core::gc::v12_0_cb_defs::{COLOR_8_8_8_8, NUMBER_UNORM, SWAP_ALT};
    use stel_core::gc::v12_0_surface::{Dim, Tiling};

    use super::*;
    use crate::blend::Attachment;
    use crate::depth::{DepthBias, DepthStencil, StencilFace};
    use crate::draw::DrawState;
    use crate::testing::{navi48, packets};
    use crate::vk_defs::{
        VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA, VK_BLEND_FACTOR_SRC_ALPHA, VK_BLEND_OP_ADD,
        VK_COMPARE_OP_EQUAL, VK_COMPARE_OP_LESS, VK_COMPARE_OP_NOT_EQUAL,
        VK_STENCIL_OP_DECREMENT_AND_WRAP, VK_STENCIL_OP_INCREMENT_AND_CLAMP, VK_STENCIL_OP_INVERT,
        VK_STENCIL_OP_KEEP, VK_STENCIL_OP_REPLACE, VK_STENCIL_OP_ZERO, VkExtent2D, VkOffset2D,
    };

    struct Written {
        regs: HashMap<u32, u32>,
        packets: Vec<(u32, Vec<u32>)>,
        ips: IpTable,
    }

    impl Written {
        fn reg(&self, reg: Reg) -> u32 {
            self.regs[&self.ips.reg_offset(GC_HWID, reg).unwrap().dword()]
        }
    }

    fn written(st: &State, draw: Draw) -> Written {
        let ips = navi48().ips;
        let mut buf = [0u32; 1024];
        let mut pm4 = Pm4Builder::new(&mut buf);
        emit_inputs(&mut pm4, &ips, 16, st, &st.rendering.unwrap(), draw, None).unwrap();
        let (mut regs, mut others) = (HashMap::new(), Vec::new());
        for pkt in packets(pm4.dwords()) {
            let start = match pkt.op {
                PACKET3_SET_CONTEXT_REG => Some(PACKET3_SET_CONTEXT_REG_START),
                PACKET3_SET_UCONFIG_REG | PACKET3_SET_UCONFIG_REG_INDEX => {
                    Some(PACKET3_SET_UCONFIG_REG_START)
                }
                _ => None,
            };
            match start {
                Some(start) => {
                    let at = start + (pkt.body[0] & 0xffff);
                    for (k, &v) in pkt.body[1..].iter().enumerate() {
                        assert!(regs.insert(at + k as u32, v).is_none(), "written twice");
                    }
                }
                None => others.push((pkt.op, pkt.body.to_vec())),
            }
        }
        Written {
            regs,
            packets: others,
            ips,
        }
    }

    fn target() -> ColorTarget {
        ColorTarget {
            format: ColorEncoding {
                format: COLOR_8_8_8_8,
                number: NUMBER_UNORM,
                swap: SWAP_ALT,
                no_alpha: false,
            },
            dim: Dim::D2,
            tiling: Tiling::Linear,
            pitch: Some(128),
            width: 100,
            height: 60,
            samples: 1,
            levels: 1,
            layers: 1,
            level: 0,
            first_layer: 0,
            last_layer: 0,
            va: 0x8123_4567_8900,
        }
    }

    fn state(scissor: VkRect2D) -> State {
        let mut colors = [None; TARGETS];
        colors[0] = Some(target());
        State {
            rendering: Some(Rendering {
                colors,
                depth: None,
                resolves: [None; TARGETS + 2],
                area: rect(0, 0, 100, 60),
                layers: 1,
                view_mask: 0,
            }),
            draw: DrawState {
                viewport: Some(VkViewport {
                    x: 10.0,
                    y: 20.0,
                    width: 64.0,
                    height: 32.0,
                    minDepth: 0.0,
                    maxDepth: 1.0,
                }),
                scissor: Some(scissor),
                ..DrawState::default()
            },
            ..State::default()
        }
    }

    fn rect(x: i32, y: i32, width: u32, height: u32) -> VkRect2D {
        VkRect2D {
            offset: VkOffset2D { x, y },
            extent: VkExtent2D { width, height },
        }
    }

    /// For a 100x60 linear bgra8 target, a 64x32 viewport at 10,20 and a
    /// 50x50 scissor at the origin, the draw state is what radv's gfx12 rules
    /// give, worked by hand: the viewport scales by 32 and 16 about 42,36
    /// with depth 0..1, unclamped (no clamp asked, no depth target); the
    /// scissor is cut to the viewport's 10..74 by 20..52 and its bottom-right
    /// made inclusive (10,20 to 49,49); the window is the render area (0,0 to
    /// 99,59) and the screen the target (100x60); colour mode normal (1 at
    /// bit 4) with rop copy (0xcc at bit 16), target 1 invalid; filled
    /// triangles both ways (2 at bits 5 and 8); Vulkan's clip space and
    /// linear attribute clipping (bits 19 and 24); a triangle list (4); no
    /// depth, stencil tiling off (bit 29), tests passing always (7 at bits 4,
    /// 8 and 20); lines one pixel (8 eighths), stipple reset per strip (2);
    /// restart off but disabled for draws without indices (bit 2).
    const DIRECT_TEST: Draw = Draw::Direct {
        vertices: 3,
        instances: 1,
        first_vertex: 0,
        first_instance: 0,
    };

    #[test]
    fn draw_state_matches_radvs_gfx12_rules() {
        let w = written(&state(rect(0, 0, 50, 50)), DIRECT_TEST);
        let floats = [32.0f32, 42.0, 16.0, 36.0, 1.0, 0.0, 0.0, 1.0];
        let vport = [
            r::PA_CL_VPORT_XSCALE,
            r::PA_CL_VPORT_XOFFSET,
            r::PA_CL_VPORT_YSCALE,
            r::PA_CL_VPORT_YOFFSET,
            r::PA_CL_VPORT_ZSCALE,
            r::PA_CL_VPORT_ZOFFSET,
            r::PA_SC_VPORT_ZMIN_0,
            r::PA_SC_VPORT_ZMAX_0,
        ];
        for (r, f) in vport.into_iter().zip(floats) {
            assert_eq!(w.reg(r), f.to_bits(), "{r:?}");
        }
        let expect = [
            (r::DB_VIEWPORT_CONTROL, 1),
            (r::PA_SC_VPORT_SCISSOR_0_TL, 0x0014_000a),
            (r::PA_SC_VPORT_SCISSOR_0_BR, 0x0031_0031),
            (r::PA_SC_WINDOW_SCISSOR_TL, 0),
            (r::PA_SC_WINDOW_SCISSOR_BR, 0x003b_0063),
            (r::PA_SC_SCREEN_SCISSOR_TL, 0),
            (r::PA_SC_SCREEN_SCISSOR_BR, 0x003c_0064),
            (r::CB_COLOR0_INFO, 0x0002_880a),
            (r::CB_COLOR0_BASE, 0x2345_6789),
            (r::CB_COLOR0_INFO.after(r::CB_COLOR_EXT_INSTANCE_DWORDS), 0),
            (r::CB_TARGET_MASK, 0xf),
            (r::CB_COLOR_CONTROL, 0x00cc_0010),
            (r::CB_BLEND0_CONTROL, 0),
            (r::PA_SU_SC_MODE_CNTL, 0x240),
            (r::PA_CL_CLIP_CNTL, 0x0108_0000),
            (r::VGT_PRIMITIVE_TYPE, 4),
            (r::DB_Z_INFO, 0),
            (r::DB_STENCIL_INFO, 0x2000_0000),
            (r::DB_DEPTH_CONTROL, 0x0070_0770),
            (r::PA_SU_LINE_CNTL, 8),
            (r::PA_SC_LINE_CNTL, 0),
            (r::PA_SC_LINE_STIPPLE_RESET, 2),
            (r::GE_MULTI_PRIM_IB_RESET_EN, 4),
        ];
        for (r, v) in expect {
            assert_eq!(w.reg(r), v, "{r:?}");
        }
        assert!(w.packets.is_empty(), "a direct draw reads no indices");
    }

    /// A scissor that misses the viewport is radv's empty form on gfx12:
    /// top-left 1,1 and an inclusive bottom-right of 0,0.
    #[test]
    fn an_empty_scissor_is_radvs_empty_form() {
        let w = written(&state(rect(80, 0, 10, 10)), DIRECT_TEST);
        assert_eq!(w.reg(r::PA_SC_VPORT_SCISSOR_0_TL), 0x0001_0001);
        assert_eq!(w.reg(r::PA_SC_VPORT_SCISSOR_0_BR), 0);
    }

    /// Depth, stencil, bias, blending and lines, worked by hand from radv's
    /// gfx12 rules with mesa's register database. A d32s8 target: stencil
    /// read forced (bit 12); depth clamped to 0..1 with the clamp on. Depth
    /// test less (1 at bit 4) with writes, bounds 0.25..0.75, stencil on
    /// both faces (bits 0 and 7), front equal (2 at bit 8), back not equal
    /// (5 at bit 20). Front ops keep, replace-test (3), add-clamp (5); back
    /// zero (1), invert (7), sub-wrap (9), four bits each. References,
    /// compare and write masks front in the low byte. Bias: clamp 0.5, slope
    /// 1.5 as 24 sixteenths, constant 2, a float32 target counting 23 bits
    /// (0xe9) as float (bit 8); the three offset enables (bits 11 to 13).
    /// Lines drawn as lines (1, with poly mode at bit 3), 2.5 pixels wide
    /// (20 eighths), a line list restarting its stipple per line (1).
    /// Source-alpha blending: enable (bit 30), src alpha (4), one minus src
    /// alpha (5 at bit 8), add (0); red, green and blue written (7).
    #[test]
    fn depth_stencil_bias_and_blend_match_radvs_gfx12_rules() {
        let mut st = state(rect(0, 0, 50, 50));
        st.rendering.as_mut().unwrap().depth = Some(DepthTarget {
            format: e::Z_32_FLOAT,
            stencil: true,
            width: 100,
            height: 60,
            samples: 1,
            levels: 1,
            level: 0,
            first_layer: 0,
            last_layer: 0,
            va: 0x10_0000_0000,
            stencil_va: 0x10_0010_0000,
            depth_read_only: false,
            stencil_read_only: false,
        });
        st.draw.depth = DepthStencil {
            depth_test: true,
            depth_write: true,
            compare: VK_COMPARE_OP_LESS,
            bounds_test: true,
            bounds: [0.25, 0.75],
            stencil_test: true,
            front: StencilFace {
                fail: VK_STENCIL_OP_KEEP,
                pass: VK_STENCIL_OP_REPLACE,
                depth_fail: VK_STENCIL_OP_INCREMENT_AND_CLAMP,
                compare: VK_COMPARE_OP_EQUAL,
                compare_mask: 0xff,
                write_mask: 0x0f,
                reference: 0x80,
            },
            back: StencilFace {
                fail: VK_STENCIL_OP_ZERO,
                pass: VK_STENCIL_OP_INVERT,
                depth_fail: VK_STENCIL_OP_DECREMENT_AND_WRAP,
                compare: VK_COMPARE_OP_NOT_EQUAL,
                compare_mask: 1,
                write_mask: 2,
                reference: 3,
            },
        };
        st.draw.bias = DepthBias {
            constant: 2.0,
            clamp: 0.5,
            slope: 1.5,
        };
        st.draw.raster.depth_bias = true;
        st.draw.raster.polygon_mode = VK_POLYGON_MODE_LINE;
        st.draw.raster.line_width = 2.5;
        st.draw.raster.line_mode = VK_LINE_RASTERIZATION_MODE_RECTANGULAR;
        st.draw.raster.topology = VK_PRIMITIVE_TOPOLOGY_LINE_LIST;
        st.draw.blend.attachments[0] = Attachment {
            enable: true,
            src_color: VK_BLEND_FACTOR_SRC_ALPHA,
            dst_color: VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
            color_op: VK_BLEND_OP_ADD,
            src_alpha: VK_BLEND_FACTOR_SRC_ALPHA,
            dst_alpha: VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
            alpha_op: VK_BLEND_OP_ADD,
            write_mask: 7,
        };
        let w = written(&st, DIRECT_TEST);
        let expect = [
            (r::DB_RENDER_OVERRIDE, 0x1000),
            (r::DB_DEPTH_CONTROL, 0x0050_029f),
            (r::DB_STENCIL_CONTROL, 0x0097_1530),
            (r::DB_STENCIL_REF, 0x0380),
            (r::DB_STENCIL_READ_MASK, 0x01ff),
            (r::DB_STENCIL_WRITE_MASK, 0x020f),
            (r::DB_DEPTH_BOUNDS_MIN, 0.25f32.to_bits()),
            (r::DB_DEPTH_BOUNDS_MAX, 0.75f32.to_bits()),
            (r::PA_SC_VPORT_ZMIN_0, 0),
            (r::PA_SC_VPORT_ZMAX_0, 1.0f32.to_bits()),
            (r::DB_VIEWPORT_CONTROL, 0),
            (r::PA_SU_POLY_OFFSET_CLAMP, 0.5f32.to_bits()),
            (r::PA_SU_POLY_OFFSET_FRONT_SCALE, 24.0f32.to_bits()),
            (r::PA_SU_POLY_OFFSET_FRONT_OFFSET, 2.0f32.to_bits()),
            (r::PA_SU_POLY_OFFSET_BACK_SCALE, 24.0f32.to_bits()),
            (r::PA_SU_POLY_OFFSET_BACK_OFFSET, 2.0f32.to_bits()),
            (r::PA_SU_POLY_OFFSET_DB_FMT_CNTL, 0x1e9),
            (r::PA_SU_SC_MODE_CNTL, 0x3928),
            (r::PA_SU_LINE_CNTL, 20),
            (r::PA_SC_LINE_CNTL, 0x800),
            (r::PA_SC_LINE_STIPPLE_RESET, 1),
            (r::VGT_PRIMITIVE_TYPE, e::DI_PT_LINELIST),
            (r::CB_BLEND0_CONTROL, 0x4000_0504),
            (r::CB_TARGET_MASK, 7),
        ];
        for (r, v) in expect {
            assert_eq!(w.reg(r), v, "{r:?}");
        }
    }

    /// An indexed draw from index 10 of 1000 bytes of 16-bit indices at
    /// 0x1_0000_0100 with restart on: type 16-bit (0, uconfig index 2),
    /// restart at 0xffff and enabled (bit 0), the indices from
    /// 0x1_0000_0114 and 490 of them (radv's index base and buffer size
    /// packets). An indirect draw sets the patch table base (1) to its
    /// command.
    #[test]
    fn indexed_and_indirect_draws_record_radvs_packets() {
        let mut st = state(rect(0, 0, 50, 50));
        st.index = Some(IndexBuffer {
            va: 0x1_0000_0100,
            bytes: 1000,
            ty: VK_INDEX_TYPE_UINT16,
        });
        st.draw.raster.primitive_restart = true;
        let w = written(
            &st,
            Draw::Indexed {
                indices: 3,
                instances: 1,
                first_index: 10,
                vertex_offset: 0,
                first_instance: 0,
            },
        );
        assert_eq!(w.reg(r::VGT_INDEX_TYPE), 0);
        assert_eq!(w.reg(r::VGT_MULTI_PRIM_IB_RESET_INDX), 0xffff);
        assert_eq!(w.reg(r::GE_MULTI_PRIM_IB_RESET_EN), 5);
        assert_eq!(
            w.packets,
            [
                (PACKET3_INDEX_BASE, vec![0x0000_0114, 1]),
                (PACKET3_INDEX_BUFFER_SIZE, vec![490])
            ]
        );
        let w = written(
            &st,
            Draw::Indirect {
                va: 0x2_0000_0040,
                indexed: false,
                count: 1,
                stride: 16,
                count_va: None,
            },
        );
        assert_eq!(w.packets, [(PACKET3_SET_BASE, vec![1, 0x40, 2])]);
    }

    /// radv's own guard band for a 64x64 viewport, as its command stream
    /// held it on this card (`RADV_DEBUG=dumpibs`): clip 1024, discard 1,
    /// screen offset 32 (written as 2), for triangles; lines reach out by
    /// half their width.
    #[test]
    fn guardband_is_radvs() {
        let v = VkViewport {
            x: 0.0,
            y: 0.0,
            width: 64.0,
            height: 64.0,
            minDepth: 0.0,
            maxDepth: 1.0,
        };
        let tri = Raster::default();
        let g = guardband(&v, &tri);
        assert_eq!(
            g,
            Guardband {
                clip: [1024.0, 1024.0],
                discard: [1.0, 1.0],
                offset: [32, 32],
            }
        );
        let line = Raster {
            topology: VK_PRIMITIVE_TOPOLOGY_LINE_LIST,
            line_width: 4.0,
            ..tri
        };
        assert_eq!(guardband(&v, &line).discard, [1.0625, 1.0625]);
    }

    #[test]
    fn clear_draws_emit_expected_gfx12_state() {
        use crate::internal::{ClearSpec, clear_draws};

        let mut col = target();
        col.samples = 8;
        let ds_target = DepthTarget {
            format: e::Z_32_FLOAT,
            stencil: true,
            width: 100,
            height: 60,
            samples: 8,
            levels: 1,
            level: 0,
            first_layer: 0,
            last_layer: 0,
            va: 0x10_0000_0000,
            stencil_va: 0x10_0010_0000,
            depth_read_only: false,
            stencil_read_only: false,
        };
        let mut colors = [None; TARGETS];
        colors[0] = Some(col);
        let base = Rendering {
            colors,
            depth: Some(ds_target),
            resolves: [None; TARGETS + 2],
            area: rect(0, 0, 100, 60),
            layers: 1,
            view_mask: 0,
        };
        #[derive(Clone, Copy)]
        struct FieldExpect {
            reg: Reg,
            field: Field,
            want: u32,
        }
        let f_exp = |reg, field, want| FieldExpect { reg, field, want };
        let check = |area, spec: &ClearSpec, regs: &[(Reg, u32)], fields: &[FieldExpect]| {
            let mut draws = Vec::new();
            clear_draws(&base, area, spec, |clear| draws.push(clear));
            assert_eq!(draws.len(), 1);
            let clear = draws[0];
            let st = State {
                rendering: Some(clear.rendering),
                draw: clear.draw,
                ..State::default()
            };
            let w = written(&st, DIRECT_TEST);
            for &(reg, want) in regs {
                assert_eq!(w.reg(reg), want, "{reg:?}");
            }
            for &fe in fields {
                assert_eq!(field_get(w.reg(fe.reg), fe.field), fe.want, "{:?}", fe.reg);
            }
            clear.push
        };

        check(
            rect(0, 0, 100, 60),
            &ClearSpec {
                stencil: Some(0x5a),
                ..ClearSpec::default()
            },
            &[
                (r::DB_STENCIL_CONTROL, 0x0033_3333),
                (r::DB_STENCIL_REF, 0x5a5a),
                (r::DB_STENCIL_READ_MASK, 0xffff),
                (r::DB_STENCIL_WRITE_MASK, 0xffff),
                (r::CB_TARGET_MASK, 0),
            ],
            &[
                f_exp(r::DB_DEPTH_CONTROL, r::DB_DEPTH_CONTROL_Z_ENABLE, 0),
                f_exp(r::DB_DEPTH_CONTROL, r::DB_DEPTH_CONTROL_Z_WRITE_ENABLE, 0),
                f_exp(r::DB_DEPTH_CONTROL, r::DB_DEPTH_CONTROL_STENCIL_ENABLE, 1),
                f_exp(r::DB_DEPTH_CONTROL, r::DB_DEPTH_CONTROL_BACKFACE_ENABLE, 1),
                f_exp(r::PA_SC_MODE_CNTL_0, r::PA_SC_MODE_CNTL_0_MSAA_ENABLE, 1),
                f_exp(
                    r::DB_RENDER_OVERRIDE2,
                    r::DB_RENDER_OVERRIDE2_DECOMPRESS_Z_ON_FLUSH,
                    1,
                ),
            ],
        );

        let push = check(
            rect(0, 0, 100, 60),
            &ClearSpec {
                depth: Some(0.75),
                ..ClearSpec::default()
            },
            &[(r::CB_TARGET_MASK, 0)],
            &[
                f_exp(r::DB_DEPTH_CONTROL, r::DB_DEPTH_CONTROL_Z_ENABLE, 1),
                f_exp(r::DB_DEPTH_CONTROL, r::DB_DEPTH_CONTROL_Z_WRITE_ENABLE, 1),
                f_exp(r::DB_DEPTH_CONTROL, r::DB_DEPTH_CONTROL_STENCIL_ENABLE, 0),
            ],
        );
        assert_eq!(push[4], 0.75);

        let mut combined = ClearSpec {
            depth: Some(0.25),
            stencil: Some(0x12),
            ..ClearSpec::default()
        };
        combined.colors[0] = Some([0.2, 0.4, 0.6, 0.8]);
        let push = check(
            rect(10, 20, 30, 15),
            &combined,
            &[
                (r::CB_TARGET_MASK, 0xf),
                (r::DB_STENCIL_REF, 0x1212),
                (r::PA_SC_WINDOW_SCISSOR_TL, 0x0014_000a),
                (r::PA_SC_WINDOW_SCISSOR_BR, 0x0022_0027),
                (r::PA_SC_VPORT_SCISSOR_0_TL, 0x0014_000a),
                (r::PA_SC_VPORT_SCISSOR_0_BR, 0x0022_0027),
            ],
            &[
                f_exp(r::DB_DEPTH_CONTROL, r::DB_DEPTH_CONTROL_Z_WRITE_ENABLE, 1),
                f_exp(r::DB_DEPTH_CONTROL, r::DB_DEPTH_CONTROL_STENCIL_ENABLE, 1),
            ],
        );
        assert_eq!(push, [0.2, 0.4, 0.6, 0.8, 0.25]);
    }

    #[test]
    fn unchanged_draw_state_emits_no_redundant_registers() {
        let ips = navi48().ips;
        let mut st = state(rect(0, 0, 64, 64));
        let rendering = st.rendering.unwrap();
        let draw = Draw::Direct {
            vertices: 3,
            instances: 1,
            first_vertex: 0,
            first_instance: 0,
        };
        let mut buf1 = [0u32; 1024];
        let mut pm4_1 = Pm4Builder::new(&mut buf1);
        let (vp, sc) = emit_inputs(&mut pm4_1, &ips, 16, &st, &rendering, draw, None).unwrap();
        let first_len = pm4_1.dwords().len();
        assert!(first_len > 100);
        let emitted = EmittedDraw {
            colors: rendering.colors,
            depth: rendering.depth,
            area: rendering.area,
            blend: st.draw.blend,
            depth_stencil: st.draw.depth,
            bias: st.draw.bias,
            viewport: vp,
            scissor: sc,
            raster: st.draw.raster,
            multisample: st.draw.multisample,
            pipe: 0,
            scratch: None,
            tail_vgprs: 0,
            export: PixelExportState {
                tail_key: Default::default(),
                col_format: 0,
                z_format: 0,
                cb_shader_mask: 0,
                sx_ps_downconvert: 0,
                sx_blend_opt_epsilon: 0,
                sx_blend_opt_control: 0,
            },
        };

        let mut buf2 = [0u32; 1024];
        let mut pm4_2 = Pm4Builder::new(&mut buf2);
        emit_inputs(&mut pm4_2, &ips, 16, &st, &rendering, draw, Some(&emitted)).unwrap();
        assert_eq!(pm4_2.dwords().len(), 0);

        st.draw.scissor = Some(rect(4, 4, 32, 32));
        let mut buf3 = [0u32; 1024];
        let mut pm4_3 = Pm4Builder::new(&mut buf3);
        emit_inputs(&mut pm4_3, &ips, 16, &st, &rendering, draw, Some(&emitted)).unwrap();
        assert!(!pm4_3.dwords().is_empty() && pm4_3.dwords().len() <= 8);
    }
}
