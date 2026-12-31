use stel_compiler::{
    InterpMode, MAX_GRAPHICS_USER_SGPRS, PixelShader, Prim, PsSource, VertexShader,
};
use stel_core::error::{Error, ErrorKind};
use stel_core::gc::v12_0_cb::{ColorTarget, TARGETS, color_target, no_color_target};
use stel_core::gc::v12_0_db::{DepthTarget, depth_target, no_depth_target};
use stel_core::gc::v12_0_rsrc::attr_ring;
use stel_core::gc::{v12_0_cb_defs as e, v12_0_regs as r};
use stel_core::pm4::Pm4Builder;
use stel_core::pm4_defs::{PACKET3_INDEX_BASE, PACKET3_INDEX_BUFFER_SIZE, PACKET3_SET_BASE};
use stel_core::pm4_fields::{
    PFP_SET_BASE_BASE_INDEX, PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE,
    PFP_SET_UCONFIG_REG_INDEX_INDEX_INDEX_TYPE,
};

use super::blend::blend_regs;
use super::depth::{bias_regs, depth_regs};
use super::dispatch::UserData;
use super::export::PixelExportState;
use super::regs::{Regs, Shadow, fields};
use crate::blend::Blend;
use crate::cmd::State;
use crate::depth::{DepthBias, DepthStencil};
use crate::draw::{Draw, DrawResources, Multisample, Raster, Rendering, rasterized_prim};
use crate::shader::{GraphicsPipeline, Held};
use crate::state_defs::{index_type, polygon_mode, restart_index, topology};
use crate::vertex::IndexBuffer;
use crate::vk_defs::{
    VK_CULL_MODE_BACK_BIT, VK_CULL_MODE_FRONT_BIT, VK_FRONT_FACE_CLOCKWISE, VK_INDEX_TYPE_UINT16,
    VK_LINE_RASTERIZATION_MODE_RECTANGULAR, VK_POLYGON_MODE_LINE, VK_POLYGON_MODE_POINT,
    VK_PRIMITIVE_TOPOLOGY_LINE_LIST, VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY,
    VK_PRIMITIVE_TOPOLOGY_PATCH_LIST, VkRect2D, VkViewport, zeroed,
};

fn invalid(what: &'static str) -> Error {
    ErrorKind::InvalidArgument.at(what, 0u8, 0u8)
}

/// A rectangle's corners as the scissor registers hold them: x in the low
/// half, y in the high, the bottom-right inclusive.
fn corners(x0: u32, y0: u32, x1: u32, y1: u32) -> [u32; 2] {
    [x0 | y0 << 16, (x1 - 1) | (y1 - 1) << 16]
}

type Colors = [Option<ColorTarget>; TARGETS];

#[derive(Clone, Copy, PartialEq)]
struct Targets {
    colors: Colors,
    depth: Option<DepthTarget>,
    area: VkRect2D,
}

#[derive(Clone, Copy, PartialEq)]
struct Blending {
    blend: Blend,
    colors: Colors,
}

#[derive(Clone, Copy, PartialEq)]
struct Tests {
    tests: DepthStencil,
    bias: DepthBias,
    target: Option<DepthTarget>,
}

#[derive(Clone, Copy, PartialEq)]
struct Rasterized {
    raster: Raster,
    prim: Prim,
}

#[derive(Clone, Copy, PartialEq)]
struct Placed {
    viewport: VkViewport,
    scissor: VkRect2D,
    raster: Rasterized,
    has_depth: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Coverage {
    ms: Multisample,
    tile_pipes: u32,
}

#[derive(Clone, Copy, PartialEq)]
struct Program {
    pipe: Held<GraphicsPipeline>,
    tail_vgprs: u32,
    export: PixelExportState,
}

#[derive(Default)]
pub(crate) struct Made {
    targets: Option<Targets>,
    blend: Option<Blending>,
    tests: Option<Tests>,
    raster: Option<Rasterized>,
    placed: Option<Placed>,
    coverage: Option<Coverage>,
    program: Option<Program>,
}

#[derive(Default)]
pub(crate) struct Known {
    pub packets: [[u32; 32]; 32],
    pub shadow: Shadow,
    pub made: Made,
}

impl Known {
    pub(crate) fn forget(&mut self) {
        self.shadow.forget();
        self.made = Made::default();
    }
}

pub(crate) fn emit_draw(
    w: &mut Regs,
    made: &mut Made,
    gb_addr_config: u32,
    st: &State,
    rendering: &Rendering,
    res: &DrawResources,
    draw: Draw,
) -> Result<(), Error> {
    let tile_pipes = 1 << r::GB_ADDR_CONFIG_NUM_PIPES.get(gb_addr_config);
    let prim = rasterized_prim(res.pipe.vs.gives, st.draw.raster.topology);
    emit_state(w, made, tile_pipes, st, prim, rendering)?;
    let program = Program {
        pipe: res.pipe,
        tail_vgprs: res.tail.num_vgprs,
        export: res.export,
    };
    w.made(&mut made.program, program, |w, k| {
        emit_vertex_program(w, &k.pipe)?;
        emit_pixel_program(w, &k.pipe, k.tail_vgprs)?;
        emit_exports(w, &k.pipe.ps, &k.export)
    })?;
    emit_packets(w, st, res, draw)
}

fn emit_state(
    w: &mut Regs,
    made: &mut Made,
    tile_pipes: u32,
    st: &State,
    prim: Prim,
    rendering: &Rendering,
) -> Result<(), Error> {
    let &Rendering {
        colors,
        depth,
        area,
        ..
    } = rendering;
    let d = &st.draw;
    // A draw that rasterizes nothing is placed nowhere, and its pipeline
    // need say no place: an empty one serves.
    let nowhere = d.raster.discard;
    let viewport = d.viewport.or(nowhere.then(zeroed));
    let scissor = d.scissor.or(nowhere.then(zeroed));

    let targets = Targets {
        colors,
        depth,
        area,
    };
    w.made(&mut made.targets, targets, emit_targets)?;
    let blend = Blending {
        blend: d.blend,
        colors,
    };
    w.made(&mut made.blend, blend, |w, k| {
        w.set_all(&blend_regs(&k.blend, &k.colors).ok_or(invalid("blend state"))?)
    })?;
    let tests = Tests {
        tests: d.depth,
        bias: d.bias,
        target: depth,
    };
    w.made(&mut made.tests, tests, |w, k| {
        let target = k.target.as_ref();
        w.set_all(&depth_regs(&k.tests, target).ok_or(invalid("stencil op"))?)?;
        let (bias, fmt) = bias_regs(&k.bias, target);
        w.set(r::PA_SU_POLY_OFFSET_CLAMP, &bias)?;
        w.set(r::PA_SU_POLY_OFFSET_DB_FMT_CNTL, &[fmt])
    })?;
    let raster = Rasterized {
        raster: d.raster,
        prim,
    };
    w.made(&mut made.raster, raster, emit_raster)?;
    let placed = Placed {
        viewport: viewport.ok_or(invalid("a draw without a viewport"))?,
        scissor: scissor.ok_or(invalid("a draw without a scissor"))?,
        raster,
        has_depth: depth.is_some_and(|t| t.format != e::Z_INVALID),
    };
    w.made(&mut made.placed, placed, |w, k| {
        emit_viewport(w, &k.viewport, &k.raster.raster, k.has_depth)?;
        emit_guardband(w, &k.viewport, &k.raster)?;
        emit_scissor(w, &k.scissor, &k.viewport)
    })?;
    let coverage = Coverage {
        ms: d.multisample,
        tile_pipes,
    };
    w.made(&mut made.coverage, coverage, emit_coverage)
}

fn emit_targets(w: &mut Regs, k: &Targets) -> Result<(), Error> {
    for (i, t) in k.colors.iter().enumerate() {
        match t {
            Some(t) => w.set_all(&color_target(t, i))?,
            None => w.set_all(&[no_color_target(i)])?,
        }
    }
    match &k.depth {
        Some(t) => w.set_all(&depth_target(t))?,
        None => w.set_all(&no_depth_target())?,
    }
    emit_area(w, k)
}

fn emit_vertex_program(w: &mut Regs, pipe: &GraphicsPipeline) -> Result<(), Error> {
    let vs = &pipe.vs;
    let va = pipe.vs_code.va;
    w.set(r::SPI_SHADER_PGM_HI_ES, &[(va >> 40) as u32])?;
    w.set(r::SPI_SHADER_PGM_LO_ES, &[(va >> 8) as u32])?;
    w.set(r::SPI_SHADER_PGM_RSRC1_GS, &vs.rsrc[..2])?;
    w.set(r::SPI_SHADER_PGM_RSRC4_GS, &[vs.rsrc[2]])?;
    emit_subgroups(w, vs, pipe.ps.inputs.len() as u32)
}

fn emit_subgroups(w: &mut Regs, vs: &VertexShader, interpolated: u32) -> Result<(), Error> {
    let (g, geometry) = (&vs.subgroup, vs.gives.is_some());
    let id = u32::from(vs.prim_param.is_some());
    // A geometry shader gives the id with each vertex.
    let (by_vertex, by_prim) = if geometry { (id, 0) } else { (0, id) };
    let params = vs.outputs.len() as u32 + by_vertex;
    let [layered, exports_size] = [vs.layered as u32, vs.exports_size as u32];
    let misc = layered | exports_size;
    if geometry {
        w.set(r::VGT_GS_MAX_VERT_OUT, &[g.max_verts])?;
    }
    w.set_all(&[
        (
            r::SPI_SHADER_GS_OUT_CONFIG_PS,
            fields(&[
                (
                    r::SPI_SHADER_GS_OUT_CONFIG_PS_VS_EXPORT_COUNT,
                    params.max(1) - 1,
                ),
                (r::SPI_SHADER_GS_OUT_CONFIG_PS_PRIM_EXPORT_COUNT, by_prim),
                (
                    r::SPI_SHADER_GS_OUT_CONFIG_PS_NO_PC_EXPORT,
                    (params + by_prim == 0) as u32,
                ),
                (r::SPI_SHADER_GS_OUT_CONFIG_PS_NUM_INTERP, interpolated),
            ]),
        ),
        (
            r::VGT_SHADER_STAGES_EN,
            fields(&[
                (r::VGT_SHADER_STAGES_EN_GS_EN, geometry as u32),
                (r::VGT_SHADER_STAGES_EN_GS_W32_EN, 1),
                (
                    r::VGT_SHADER_STAGES_EN_PRIMGEN_PASSTHRU_NO_MSG,
                    !geometry as u32,
                ),
                (
                    r::VGT_SHADER_STAGES_EN_NGG_WAVE_ID_EN,
                    vs.user_data.xfb.is_some() as u32,
                ),
            ]),
        ),
        (
            r::PA_CL_VS_OUT_CNTL,
            fields(&[
                (r::PA_CL_VS_OUT_CNTL_USE_VTX_POINT_SIZE, exports_size),
                (r::PA_CL_VS_OUT_CNTL_USE_VTX_RENDER_TARGET_INDX, layered),
                (r::PA_CL_VS_OUT_CNTL_VS_OUT_MISC_VEC_ENA, misc),
                (r::PA_CL_VS_OUT_CNTL_VS_OUT_MISC_SIDE_BUS_ENA, misc),
            ]),
        ),
        (
            r::VGT_GS_INSTANCE_CNT,
            fields(&[
                (r::VGT_GS_INSTANCE_CNT_CNT, g.invocations),
                (r::VGT_GS_INSTANCE_CNT_ENABLE, (g.invocations > 1) as u32),
                (
                    r::VGT_GS_INSTANCE_CNT_EN_MAX_VERT_OUT_PER_GS_INSTANCE,
                    g.apart as u32,
                ),
            ]),
        ),
        (
            r::SPI_SHADER_IDX_FORMAT,
            fields(&[(
                r::SPI_SHADER_IDX_FORMAT_IDX0_EXPORT_FORMAT,
                e::SPI_SHADER_1COMP,
            )]),
        ),
        (
            r::SPI_SHADER_POS_FORMAT,
            fields(&[
                (
                    r::SPI_SHADER_POS_FORMAT_POS0_EXPORT_FORMAT,
                    e::SPI_SHADER_4COMP,
                ),
                (
                    r::SPI_SHADER_POS_FORMAT_POS1_EXPORT_FORMAT,
                    misc * e::SPI_SHADER_4COMP,
                ),
            ]),
        ),
        (
            r::GE_MAX_OUTPUT_PER_SUBGROUP,
            fields(&[(
                r::GE_MAX_OUTPUT_PER_SUBGROUP_MAX_VERTS_PER_SUBGROUP,
                g.verts_out,
            )]),
        ),
        (
            r::GE_NGG_SUBGRP_CNTL,
            fields(&[(r::GE_NGG_SUBGRP_CNTL_PRIM_AMP_FACTOR, g.max_verts)]),
        ),
        (
            r::GE_CNTL,
            fields(&[
                (r::GE_CNTL_PRIMS_PER_SUBGRP, g.prims_in),
                (r::GE_CNTL_VERTS_PER_SUBGRP, g.verts_in),
                (r::GE_CNTL_PRIM_GRP_SIZE, 256),
                (r::GE_CNTL_DIS_PG_SIZE_ADJUST_FOR_STRIP, 1),
            ]),
        ),
        (r::VGT_PRIMITIVEID_EN, 0),
    ])
}

fn emit_pixel_program(w: &mut Regs, pipe: &GraphicsPipeline, tail_vgprs: u32) -> Result<(), Error> {
    let (vs, ps) = (&pipe.vs, &pipe.ps);
    let va = pipe.ps_code.va;
    let vgprs = ps.num_vgprs.max(tail_vgprs).max(1);
    let rsrc1 = (ps.rsrc[0] & !0x3f) | ((vgprs.div_ceil(8) - 1) & 0x3f);
    w.set(
        r::SPI_SHADER_PGM_LO_PS,
        &[(va >> 8) as u32, (va >> 40) as u32],
    )?;
    w.set(r::SPI_SHADER_PGM_RSRC1_PS, &[rsrc1, ps.rsrc[1]])?;
    w.set(r::SPI_SHADER_PGM_RSRC4_PS, &[ps.rsrc[2]])?;
    let control = fields(&[(r::SPI_PS_IN_CONTROL_PS_W32_EN, 1)]);
    w.set(r::SPI_PS_IN_CONTROL, &[control])?;
    w.set(r::SPI_PS_INPUT_ENA, &[ps.spi_ps_input_ena])?;
    w.set(r::SPI_PS_INPUT_ADDR, &[ps.spi_ps_input_ena])?;
    // An input the vertex stage does not give reads as the default
    // (`radv_emit_ps_inputs`, `offset_to_ps_input`).
    let slot = |slot: u32, how, v: u32| fields(&[(r::SPI_PS_INPUT_CNTL_0_OFFSET, slot), (how, v)]);
    let absent = slot(0x20, r::SPI_PS_INPUT_CNTL_0_DEFAULT_VAL, 3);
    for (i, inp) in ps.inputs.iter().enumerate() {
        let given = match inp.from {
            PsSource::Location(at) => vs.outputs.iter().position(|&loc| loc == at).map(|at| {
                let flat = (inp.mode == InterpMode::Flat) as u32;
                slot(at as u32, r::SPI_PS_INPUT_CNTL_0_FLAT_SHADE, flat)
            }),
            PsSource::PointCoord => Some(slot(0x20, r::SPI_PS_INPUT_CNTL_0_PT_SPRITE_TEX, 1)),
            PsSource::PrimitiveId => vs.prim_param.map(|at| {
                let how = match vs.gives {
                    Some(_) => r::SPI_PS_INPUT_CNTL_0_FLAT_SHADE,
                    None => r::SPI_PS_INPUT_CNTL_0_PRIM_ATTR,
                };
                slot(at.into(), how, 1)
            }),
        };
        let cntl = given.unwrap_or(absent);
        w.set(r::SPI_PS_INPUT_CNTL_0.after(i as u32), &[cntl])?;
    }
    Ok(())
}

fn emit_exports(w: &mut Regs, ps: &PixelShader, x: &PixelExportState) -> Result<(), Error> {
    let z_order = if ps.early_fragment_tests || !ps.writes_memory {
        e::EARLY_Z_THEN_LATE_Z
    } else {
        e::LATE_Z
    };
    let kills = x.tail_key.mask_kills;
    let shader = fields(&[
        (r::DB_SHADER_CONTROL_Z_EXPORT_ENABLE, ps.writes_depth as u32),
        (
            r::DB_SHADER_CONTROL_MASK_EXPORT_ENABLE,
            (ps.writes_mask && !kills) as u32,
        ),
        (
            r::DB_SHADER_CONTROL_KILL_ENABLE,
            (ps.can_discard || kills) as u32,
        ),
        (r::DB_SHADER_CONTROL_Z_ORDER, z_order),
        (
            r::DB_SHADER_CONTROL_DEPTH_BEFORE_SHADER,
            ps.early_fragment_tests as u32,
        ),
        (
            r::DB_SHADER_CONTROL_EXEC_ON_HIER_FAIL,
            ps.writes_memory as u32,
        ),
        (r::DB_SHADER_CONTROL_EXEC_ON_NOOP, ps.writes_memory as u32),
    ]);
    w.set_all(&[
        (
            r::SPI_SHADER_Z_FORMAT,
            fields(&[(r::SPI_SHADER_Z_FORMAT_Z_EXPORT_FORMAT, x.z_format)]),
        ),
        (r::SPI_SHADER_COL_FORMAT, x.col_format),
        (r::CB_SHADER_MASK, x.cb_shader_mask),
        (r::SX_PS_DOWNCONVERT, x.sx_ps_downconvert),
        (r::SX_BLEND_OPT_EPSILON, x.sx_blend_opt_epsilon),
        (r::SX_BLEND_OPT_CONTROL, x.sx_blend_opt_control),
        (r::DB_SHADER_CONTROL, shader),
        (
            r::PA_SC_HISZ_CONTROL,
            fields(&[(r::PA_SC_HISZ_CONTROL_ROUND, 2)]),
        ),
    ])
}

fn emit_packets(w: &mut Regs, st: &State, res: &DrawResources, draw: Draw) -> Result<(), Error> {
    if let Some(sr) = res.scratch {
        let ring = [sr.tmpring_size, (sr.va >> 8) as u32, (sr.va >> 40) as u32];
        w.set(r::SPI_TMPRING_SIZE, &ring)?;
    }
    emit_source(w, st, draw)?;

    // The hardware loads these into s8 on.
    let user = UserData {
        reg0: r::SPI_SHADER_USER_DATA_GS_0,
        count: MAX_GRAPHICS_USER_SGPRS,
    };
    let vs = &res.pipe.vs;
    let ud = &vs.user_data;
    if ud.attr_ring.is_some() {
        let params = vs
            .prim_param
            .map_or(vs.outputs.len() as u32, |slot| u32::from(slot) + 1);
        let desc = attr_ring(res.rings_va, res.rings_bytes, params);
        user.set(w, ud.attr_ring, &desc)?;
    }
    user.set_sets(w, &ud.sets, &st.graphics_sets)?;
    user.set_va(w, ud.vertex_table, res.vertex_table_va)?;
    user.set_va(w, ud.xfb, res.xfb_table_va)?;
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
    user.set(w, Some(ud.base_vertex), &[base_vertex])?;
    user.set(w, ud.base_instance, &[base_instance])?;
    user.set(w, ud.draw_index, &[0])?;
    user.set(w, ud.view_index, &[res.view])?;
    user.set_push(w, ud.push, st, res.vs_push_va)?;
    let first = |sgpr: u8| user.reg0.after(sgpr.into());
    let (first_vertex, first_instance) = (first(ud.base_vertex), ud.base_instance.map(first));
    let draw_index = ud.draw_index.map(first);

    let user = UserData {
        reg0: r::SPI_SHADER_USER_DATA_PS_0,
        count: MAX_GRAPHICS_USER_SGPRS,
    };
    let ud = &res.pipe.ps.user_data;
    user.set_va(w, Some(ud.epilog_pc), res.tail.va)?;
    user.set_sets(w, &ud.sets, &st.graphics_sets)?;
    user.set_push(w, ud.push, st, res.ps_push_va)?;
    user.set(w, ud.view_index, &[res.view])?;
    let ms = &st.draw.multisample;
    user.set(w, ud.iter_mask, &[ms.iter_mask()])?;
    user.set(w, ud.sample_locs, &sample_locs(ms.samples.max(1)))?;

    match draw {
        Draw::Direct {
            vertices,
            instances,
            ..
        } => {
            w.p.num_instances(instances)?;
            w.p.draw_index_auto(vertices)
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
            w.p.num_instances(instances)?;
            w.p.draw_index_2(max_count.min(u32::MAX as u64) as u32, start, indices)
        }
        Draw::Indirect {
            indexed,
            count,
            stride,
            count_va,
            ..
        } => {
            let vertex = w.given_away(first_vertex, 1)?;
            let instance = first_instance.map(|reg| w.given_away(reg, 1));
            let regs = (vertex, instance.transpose()?.unwrap_or(0));
            let index = draw_index.map(|reg| w.given_away(reg, 1)).transpose()?;
            w.p.draw_indirect_multi(indexed, regs, index, count, stride, count_va)
        }
        Draw::ByteCount {
            instances,
            counter_va,
            counter_offset,
            stride,
            ..
        } => {
            w.set_all(&[
                (r::VGT_STRMOUT_DRAW_OPAQUE_VERTEX_STRIDE, stride),
                (r::VGT_STRMOUT_DRAW_OPAQUE_OFFSET, counter_offset),
            ])?;
            let filled = w.given_away(r::VGT_STRMOUT_DRAW_OPAQUE_BUFFER_FILLED_SIZE, 1)?;
            w.p.load_context_reg_index(filled, 1, counter_va)?;
            w.p.num_instances(instances)?;
            w.p.draw_index_auto_opaque()?;
            for _ in 0..3 {
                w.p.event_write(e::SQ_NON_EVENT, 0)?;
            }
            Ok(())
        }
    }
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
fn emit_sample_locations(w: &mut Regs, samples: u32) -> Result<(), Error> {
    let centroid: u64 = match samples {
        2 => 0x1010_1010_1010_1010,
        4 => 0x3210_3210_3210_3210,
        8 => 0x7654_3210_7654_3210,
        _ => 0,
    };
    let [w0, w1] = sample_locs(samples);
    if samples == 8 {
        let seq = [w0, w1, 0, 0, w0, w1, 0, 0, w0, w1, 0, 0, w0, w1];
        w.set(r::PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y0_0, &seq)?;
    } else {
        for reg in [
            r::PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y0_0,
            r::PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y0_0,
            r::PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y1_0,
            r::PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y1_0,
        ] {
            w.set(reg, &[w0])?;
        }
    }
    w.set(
        r::PA_SC_CENTROID_PRIORITY_0,
        &[centroid as u32, (centroid >> 32) as u32],
    )
}

/// Coverage and the scan converter's walk, as radv writes them for 1 to 8
/// samples per pixel, no sample shading, conservative rasterization, line
/// stipple, discard rectangles, hiz or vrs attachment
/// (`radv_emit_msaa_state`, `radv_emit_default_sample_locations`,
/// `radv_get_disabled_binning_state`).
fn emit_coverage(w: &mut Regs, k: &Coverage) -> Result<(), Error> {
    let &Coverage { ms, tile_pipes } = k;
    let samples = ms.samples.max(1);
    let log_samples = samples.ilog2().min(3);
    let msaa = samples > 1;
    let per_sample = ms.invocations() > 1;
    let half = ms.mask & 0xffff;
    let mask = half | (half << 16);
    w.set(r::PA_SC_AA_MASK_X0Y0_X1Y0, &[mask, mask])?;
    let aa_config = if msaa {
        fields(&[
            (r::PA_SC_AA_CONFIG_MSAA_NUM_SAMPLES, log_samples),
            (r::PA_SC_AA_CONFIG_MSAA_EXPOSED_SAMPLES, log_samples),
            (r::PA_SC_AA_CONFIG_PS_ITER_SAMPLES, ms.invocations().ilog2()),
        ])
    } else {
        0
    };
    w.set(r::PA_SC_AA_CONFIG, &[aa_config])?;
    let mode0 = fields(&[
        (r::PA_SC_MODE_CNTL_0_ALTERNATE_RBS_PER_TILE, 1),
        (r::PA_SC_MODE_CNTL_0_VPORT_SCISSOR_ENABLE, 1),
        (r::PA_SC_MODE_CNTL_0_MSAA_ENABLE, msaa as u32),
    ]);
    w.set(r::PA_SC_MODE_CNTL_0, &[mode0])?;
    // radv's dithered alpha-to-coverage offsets, written whether or not it is on.
    let a2m = fields(&[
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
    w.set(r::DB_ALPHA_TO_MASK, &[a2m])?;
    let max_dist = [0, 4, 6, 7][log_samples as usize];
    w.set(
        r::PA_SC_SAMPLE_PROPERTIES,
        &[r::PA_SC_SAMPLE_PROPERTIES_MAX_SAMPLE_DIST.set(0, max_dist)],
    )?;
    let mut eqaa = fields(&[
        (r::DB_EQAA_HIGH_QUALITY_INTERSECTIONS, 1),
        (r::DB_EQAA_STATIC_ANCHOR_ASSOCIATIONS, 1),
    ]);
    if msaa {
        eqaa = r::DB_EQAA_MASK_EXPORT_NUM_SAMPLES.set(eqaa, log_samples);
        eqaa = r::DB_EQAA_ALPHA_TO_MASK_NUM_SAMPLES.set(eqaa, log_samples);
    }
    w.set(r::DB_EQAA, &[eqaa])?;
    emit_sample_locations(w, samples)?;
    let conservative = r::PA_SC_CONSERVATIVE_RASTERIZATION_CNTL_NULL_SQUAD_AA_MASK_ENABLE.set(0, 1);
    w.set(r::PA_SC_CONSERVATIVE_RASTERIZATION_CNTL, &[conservative])?;
    // Each bit is one combination of the four cliprects; all pass when none is set.
    w.set(r::PA_SC_CLIPRECT_RULE, &[0xffff])?;
    let mode1 = fields(&[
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
    w.set(r::PA_SC_MODE_CNTL_1, &[mode1])?;
    // A fragment's coordinate is its center's, or, shaded per sample, its
    // sample's.
    let baryc = fields(&[
        (
            r::SPI_BARYC_CNTL_POS_FLOAT_LOCATION,
            if per_sample { 2 } else { 0 },
        ),
        (r::SPI_BARYC_CNTL_FRONT_FACE_ALL_BITS, 1),
    ]);
    w.set(r::SPI_BARYC_CNTL, &[baryc])?;
    // The rate the card shades at is its shading-rate combiners'; sample
    // shading overrides it with `PS_ITER_SAMPLES` (`radv_emit_fsr_state`).
    let vrs = if per_sample {
        e::SC_VRS_COMB_MODE_OVERRIDE
    } else {
        0
    };
    w.set(
        r::PA_CL_VRS_CNTL,
        &[r::PA_CL_VRS_CNTL_SAMPLE_ITER_COMBINER_MODE.set(0, vrs)],
    )?;
    // Binning off; gfx12 still wants 128x128 bins named (2 = log2(128) - 5).
    let binner = fields(&[
        (r::PA_SC_BINNER_CNTL_0_BINNING_MODE, e::BINNING_DISABLED),
        (r::PA_SC_BINNER_CNTL_0_BIN_SIZE_X_EXTEND, 2),
        (r::PA_SC_BINNER_CNTL_0_BIN_SIZE_Y_EXTEND, 2),
        (r::PA_SC_BINNER_CNTL_0_DISABLE_START_OF_PRIM, 1),
        (r::PA_SC_BINNER_CNTL_0_FPOVS_PER_BATCH, 63),
        (r::PA_SC_BINNER_CNTL_0_OPTIMAL_BIN_SELECTION, 1),
        (r::PA_SC_BINNER_CNTL_0_FLUSH_ON_BINNING_TRANSITION, 1),
    ]);
    w.set(r::PA_SC_BINNER_CNTL_0, &[binner])
}

/// The guard band: how far past the viewport, in clip space, primitives
/// are kept whole rather than clipped, and the screen offset that centres
/// the viewport in the rasterizer's 16.8 fixed-point range
/// (`radv_emit_guardband_state` over mesa's `ac_compute_guardband`).
fn emit_guardband(w: &mut Regs, v: &VkViewport, ra: &Rasterized) -> Result<(), Error> {
    let g = guardband(v, ra);
    w.set(
        r::PA_CL_GB_VERT_CLIP_ADJ,
        &[g.clip[1], g.discard[1], g.clip[0], g.discard[0]].map(f32::to_bits),
    )?;
    let offset = r::PA_SU_HARDWARE_SCREEN_OFFSET_HW_SCREEN_OFFSET_X.set(0, g.offset[0] >> 4)
        | r::PA_SU_HARDWARE_SCREEN_OFFSET_HW_SCREEN_OFFSET_Y.set(0, g.offset[1] >> 4);
    w.set(r::PA_SU_HARDWARE_SCREEN_OFFSET, &[offset])
}

#[derive(Debug, PartialEq)]
struct Guardband {
    clip: [f32; 2],
    discard: [f32; 2],
    offset: [u32; 2],
}

fn guardband(v: &VkViewport, &Rasterized { raster: ra, prim }: &Rasterized) -> Guardband {
    // The viewport's pixel bounds (`radv_scissor_from_viewport`).
    let bounds = |at: f32, size: f32| {
        let (mid, half) = (at + size / 2.0, (size / 2.0).abs());
        ((mid - half) as i32, (mid + half).ceil() as i32)
    };
    let x = bounds(v.x, v.width);
    let y = bounds(v.y, v.height);
    // Wide points and lines reach past their vertices (mesa's discard distance).
    let reach = match prim {
        Prim::Point => 8191.875,
        Prim::Line => ra.line_width,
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
fn emit_area(w: &mut Regs, k: &Targets) -> Result<(), Error> {
    let a = k.area;
    let (x, y) = (a.offset.x.max(0) as u32, a.offset.y.max(0) as u32);
    let (x1, y1) = (x + a.extent.width, y + a.extent.height);
    if x1 <= x || y1 <= y {
        return Err(ErrorKind::InvalidArgument.at(
            "an empty render area",
            a.extent.width,
            a.extent.height,
        ));
    }
    w.set(r::PA_SC_WINDOW_SCISSOR_TL, &corners(x, y, x1, y1))?;
    let colors = k.colors.iter().flatten().map(|t| (t.width, t.height));
    let depth = k.depth.iter().map(|t| (t.width, t.height));
    let (width, height) = colors
        .chain(depth)
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1)))
        .unwrap_or((x1, y1));
    w.set(r::PA_SC_SCREEN_SCISSOR_TL, &[0, width | height << 16])
}

/// Viewport 0 as radv's transform gives it: x and y scale by half the
/// extent about its centre, z scales by the depth range from its minimum.
/// The eight registers are one run on gfx12, from `PA_CL_VPORT_XSCALE` to
/// `PA_SC_VPORT_ZMAX_0`. Depth is clamped to the viewport's range when
/// clamping is on and to 0..1 when not; a depth target clamps to 0..1 as
/// well (no unrestricted depth range), and keeps the hardware's clamp on.
fn emit_viewport(w: &mut Regs, v: &VkViewport, ra: &Raster, has_depth: bool) -> Result<(), Error> {
    let (sx, sy) = (v.width / 2.0, v.height / 2.0);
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
    w.set(r::PA_CL_VPORT_XSCALE, &values.map(f32::to_bits))?;
    let off = !ra.depth_clamp && !has_depth;
    let control = r::DB_VIEWPORT_CONTROL_DISABLE_VIEWPORT_CLAMP.set(0, off as u32);
    w.set(r::DB_VIEWPORT_CONTROL, &[control])
}

/// Scissor 0, cut to the viewport's bounds as radv cuts it (the viewport's
/// left and top edges truncated, its right and bottom rounded up). An empty
/// scissor is written as radv writes it on gfx12, whose bottom-right is
/// inclusive: top-left 1,1 and bottom-right 0,0.
fn emit_scissor(w: &mut Regs, s: &VkRect2D, v: &VkViewport) -> Result<(), Error> {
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
    w.set(r::PA_SC_VPORT_SCISSOR_0_TL, &regs)
}

/// Culling, winding, polygon mode, depth bias, lines, clipping and the
/// primitive type (`radv_emit_raster_state`). Clip space is Vulkan's (z
/// from 0 to 1) and depth is clipped unless clamped; the viewport transform
/// being always on, with w exported as w, is the queue preamble's
/// (`PA_CL_VTE_CNTL`).
fn emit_raster(w: &mut Regs, k: &Rasterized) -> Result<(), Error> {
    let ra = &k.raster;
    let fill = polygon_mode(ra.polygon_mode).ok_or(invalid("polygon mode"))?;
    let bias = ra.depth_bias as u32;
    let cull = |bit| (ra.cull & bit != 0) as u32;
    let mode = fields(&[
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
            r::PA_SU_SC_MODE_CNTL_PROVOKING_VTX_LAST,
            ra.flat_from_last as u32,
        ),
        (
            r::PA_SU_SC_MODE_CNTL_POLY_MODE,
            (fill != e::X_DRAW_TRIANGLES) as u32,
        ),
        (r::PA_SU_SC_MODE_CNTL_POLYMODE_FRONT_PTYPE, fill),
        (r::PA_SU_SC_MODE_CNTL_POLYMODE_BACK_PTYPE, fill),
    ]);

    w.set(r::PA_SU_SC_MODE_CNTL, &[mode])?;

    // Line width in eighths of a pixel.
    let width = (ra.line_width * 8.0).clamp(0.0, 65535.0) as u32;
    let line = r::PA_SU_LINE_CNTL_WIDTH.set(0, width);
    w.set(r::PA_SU_LINE_CNTL, &[line])?;
    // A rectangular line ends square to its direction; every other kind
    // ends along an axis, as the card's own lines do.
    let square = ra.line_mode == VK_LINE_RASTERIZATION_MODE_RECTANGULAR;
    let ends = r::PA_SC_LINE_CNTL_PERPENDICULAR_ENDCAP_ENA.set(0, square as u32);
    w.set(r::PA_SC_LINE_CNTL, &[ends])?;
    // Stippling restarts with each line of a list, and with each strip.
    let list = ra.topology == VK_PRIMITIVE_TOPOLOGY_LINE_LIST
        || ra.topology == VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY;
    let reset = r::PA_SC_LINE_STIPPLE_RESET_AUTO_RESET_CNTL.set(0, if list { 1 } else { 2 });
    w.set(r::PA_SC_LINE_STIPPLE_RESET, &[reset])?;

    let unclipped = !ra.depth_clip as u32;
    let clip = fields(&[
        (r::PA_CL_CLIP_CNTL_DX_CLIP_SPACE_DEF, 1),
        (r::PA_CL_CLIP_CNTL_DX_LINEAR_ATTR_CLIP_ENA, 1),
        (r::PA_CL_CLIP_CNTL_ZCLIP_NEAR_DISABLE, unclipped),
        (r::PA_CL_CLIP_CNTL_ZCLIP_FAR_DISABLE, unclipped),
        (r::PA_CL_CLIP_CNTL_DX_RASTERIZATION_KILL, ra.discard as u32),
    ]);

    w.set(r::PA_CL_CLIP_CNTL, &[clip])?;

    let out = match k.prim {
        Prim::Point => e::POINTLIST,
        Prim::Line => e::LINESTRIP,
        Prim::Triangle => e::TRISTRIP,
    };
    let out = fields(&[(r::VGT_GS_OUT_PRIM_TYPE_OUTPRIM_TYPE, out)]);
    w.set(r::VGT_GS_OUT_PRIM_TYPE, &[out])?;

    // Patch lists need tessellation shaders, which do not exist.
    let prim = topology(ra.topology)
        .filter(|_| ra.topology != VK_PRIMITIVE_TOPOLOGY_PATCH_LIST)
        .ok_or(invalid("primitive topology"))?;
    // mesa writes the primitive type with index 1 on every gfx9 and later
    // (`ac_cmdbuf_set_ucfg_reg_idx`); AMD's gfx12 packet table calls that
    // index reserved. mesa is what has run on the card, so it is followed.
    let prim = r::VGT_PRIMITIVE_TYPE_PRIM_TYPE.set(0, prim);
    w.set_index(r::VGT_PRIMITIVE_TYPE, 1, prim)?;

    // Draws without indices ignore restarting (radv keeps the hardware's
    // switch for that set rather than turning restart off per draw).
    let restart = fields(&[
        (
            r::GE_MULTI_PRIM_IB_RESET_EN_RESET_EN,
            ra.primitive_restart as u32,
        ),
        (r::GE_MULTI_PRIM_IB_RESET_EN_DISABLE_FOR_AUTO_INDEX, 1),
    ]);

    w.set(r::GE_MULTI_PRIM_IB_RESET_EN, &[restart])
}

fn emit_source(w: &mut Regs, st: &State, draw: Draw) -> Result<(), Error> {
    emit_index(w, st, draw)?;
    if let Draw::Indirect { va, .. } = draw {
        // The base the indirect draw packet's offsets count from (radv
        // writes the command's own address and offset 0).
        let base = (PFP_SET_BASE_BASE_INDEX.1).set(0, PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE);
        let header = Pm4Builder::type3_header(PACKET3_SET_BASE, 3);
        w.p.put(&[header, base, va as u32, (va >> 32) as u32])?;
    }
    Ok(())
}

/// An indexed draw's index buffer (`radv_emit_index_buffer`, and the index
/// type and restart index of `radv_emit_draw_registers`): the type, where
/// the indices start and how many lie between there and the buffer's end.
fn emit_index(w: &mut Regs, st: &State, draw: Draw) -> Result<(), Error> {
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
    let value = r::VGT_INDEX_TYPE_INDEX_TYPE.set(0, hw);
    let index = PFP_SET_UCONFIG_REG_INDEX_INDEX_INDEX_TYPE;
    w.set_index(r::VGT_INDEX_TYPE, index, value)?;
    if st.draw.raster.primitive_restart {
        let at = restart_index(ty).ok_or(invalid("index type"))?;
        w.set(r::VGT_MULTI_PRIM_IB_RESET_INDX, &[at])?;
    }
    w.p.push(Pm4Builder::type3_header(PACKET3_INDEX_BASE, 2))?;
    w.p.push(start as u32)?;
    w.p.push((start >> 32) as u32)?;
    w.p.push(Pm4Builder::type3_header(PACKET3_INDEX_BUFFER_SIZE, 1))?;
    w.p.push(count.min(u32::MAX as u64) as u32)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use stel_core::gc::v12_0_cb::{ColorEncoding, ColorTarget, TARGETS};
    use stel_core::gc::v12_0_cb_defs::{COLOR_8_8_8_8, NUMBER_UNORM, SWAP_ALT};
    use stel_core::gc::v12_0_surface::{Dim, Tiling};
    use stel_core::pm4_defs::{
        PACKET3_SET_CONTEXT_REG, PACKET3_SET_CONTEXT_REG_START, PACKET3_SET_UCONFIG_REG,
        PACKET3_SET_UCONFIG_REG_INDEX, PACKET3_SET_UCONFIG_REG_START,
    };
    use stel_core::props::IpTable;
    use stel_core::reg::{Reg, RegField};

    use super::*;
    use crate::blend::Attachment;
    use crate::depth::{DepthBias, DepthStencil, StencilFace};
    use crate::draw::DrawState;
    use crate::testing::{navi48, packets, recorded};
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
            self.regs[&self.ips.reg_at(reg).unwrap().dword()]
        }
    }

    fn placed(known: &mut Known, st: &State, draw: Draw) -> Vec<u32> {
        let Known { shadow, made, .. } = known;
        recorded(shadow, |w| {
            let prim = rasterized_prim(None, st.draw.raster.topology);
            emit_state(w, made, 16, st, prim, &st.rendering.unwrap())?;
            emit_source(w, st, draw)
        })
    }

    fn written(st: &State, draw: Draw) -> Written {
        let (mut regs, mut others) = (HashMap::new(), Vec::new());
        for pkt in packets(&placed(&mut Known::default(), st, draw)) {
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
            ips: navi48().ips,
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
            (r::CB_COLOR0_INFO.nth(1).unwrap(), 0),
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
        let of = |raster: Raster| Rasterized {
            raster,
            prim: rasterized_prim(None, raster.topology),
        };
        let g = guardband(&v, &of(tri));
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
        assert_eq!(guardband(&v, &of(line)).discard, [1.0625, 1.0625]);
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
            field: RegField,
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
                assert_eq!(fe.field.get(w.reg(fe.reg)), fe.want, "{:?}", fe.reg);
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
    fn a_draw_writes_only_what_the_last_left_otherwise() {
        let mut known = Known::default();
        let mut st = state(rect(0, 0, 64, 64));
        assert!(placed(&mut known, &st, DIRECT_TEST).len() > 100);
        assert_eq!(placed(&mut known, &st, DIRECT_TEST), []);
        st.draw.scissor = Some(rect(4, 4, 32, 32));
        assert_eq!(placed(&mut known, &st, DIRECT_TEST).len(), 4);
        known.forget();
        assert!(placed(&mut known, &st, DIRECT_TEST).len() > 100);

        let reg = r::SPI_SHADER_USER_DATA_GS_0;
        let mut set = || recorded(&mut known.shadow, |w| w.set(reg, &[7])).len();
        assert_eq!((set(), set()), (3, 0));
        recorded(&mut known.shadow, |w| w.given_away(reg, 1).map(drop));
        assert_eq!(recorded(&mut known.shadow, |w| w.set(reg, &[7])).len(), 3);
    }
}
