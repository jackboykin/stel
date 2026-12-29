//! GFX12 colour targets: the `CB_COLORn_*` register values for one level
//! and a run of layers of a 2d single-sample surface, and the registers they
//! go to for each of the eight targets.
//!
//! The rules are mesa's for gfx12 (`ac_init_cb_surface`,
//! `ac_init_gfx12_cb_surface` and `ac_set_mutable_cb_surface_fields` in
//! `ac_descriptors.c`), with the format's swap and number type as
//! `ac_translate_colorswap` and `ac_get_cb_number_type` give them. The
//! driver uses no dcc, so its fields keep their zero.

use super::super::reg::Reg;
use super::v12_0_cb_defs::{
    ADDR_RSRC_TEX_1D, ADDR_RSRC_TEX_2D, ADDR_RSRC_TEX_3D, COLOR_8_24, COLOR_24_8, COLOR_INVALID,
    COLOR_X24_8_32_FLOAT, NUMBER_SINT, NUMBER_SNORM, NUMBER_SRGB, NUMBER_UINT, NUMBER_UNORM,
};
use super::v12_0_regs as r;
use super::v12_0_surface::{Dim, Tiling};

/// How the colour block reads a format: `CB_COLOR0_INFO`'s format, number
/// type and swap as mesa gives them (`ac_get_cb_format`,
/// `ac_get_cb_number_type`, `ac_translate_colorswap`), and whether the
/// format has no alpha, so blending reads destination alpha as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorEncoding {
    pub format: u32,
    pub number: u32,
    pub swap: u32,
    pub no_alpha: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorTarget {
    pub format: ColorEncoding,
    pub dim: Dim,
    pub tiling: Tiling,
    /// The row pitch in texels a linear surface of one level and one layer
    /// has of its own (`Layout::custom_pitch`).
    pub pitch: Option<u32>,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub levels: u32,
    pub layers: u32,
    pub level: u32,
    pub first_layer: u32,
    pub last_layer: u32,
    pub va: u64,
}

pub const TARGETS: usize = r::CB_COLOR0_BASE.instances() as usize;

const fn on_target(reg: Reg, i: usize) -> Reg {
    match reg.nth(i as u8) {
        Some(reg) if i < TARGETS => reg,
        _ => panic!("a colour target past the last"),
    }
}

/// Target `i`'s registers, in the order `color_target` gives values.
const fn target_regs(i: usize) -> [Reg; 9] {
    [
        on_target(r::CB_COLOR0_BASE, i),
        on_target(r::CB_COLOR0_VIEW, i),
        on_target(r::CB_COLOR0_VIEW2, i),
        on_target(r::CB_COLOR0_ATTRIB, i),
        on_target(r::CB_COLOR0_FDCC_CONTROL, i),
        on_target(r::CB_COLOR0_ATTRIB2, i),
        on_target(r::CB_COLOR0_ATTRIB3, i),
        on_target(r::CB_COLOR0_BASE_EXT, i),
        on_target(r::CB_COLOR0_INFO, i),
    ]
}

/// Target `i`'s blend control register.
pub const fn blend_reg(i: usize) -> Reg {
    on_target(r::CB_BLEND0_CONTROL, i)
}

pub fn no_color_target(i: usize) -> (Reg, u32) {
    let info = r::CB_COLOR0_INFO_FORMAT.set(0, COLOR_INVALID);
    (on_target(r::CB_COLOR0_INFO, i), info)
}

pub fn color_target(t: &ColorTarget, i: usize) -> [(Reg, u32); 9] {
    let e = t.format;
    // mesa's rules: normalized types clamp blends; integer types and the
    // depth-stencil-like formats bypass blending instead; all but the
    // normalized types and the 24-bit pairs round.
    let norm = [NUMBER_UNORM, NUMBER_SNORM, NUMBER_SRGB].contains(&e.number);
    let pair = [COLOR_8_24, COLOR_24_8].contains(&e.format);
    let bypass =
        [NUMBER_UINT, NUMBER_SINT].contains(&e.number) || pair || e.format == COLOR_X24_8_32_FLOAT;
    let mut info = 0;
    info = r::CB_COLOR0_INFO_FORMAT.set(info, e.format);
    info = r::CB_COLOR0_INFO_COMP_SWAP.set(info, e.swap);
    info = r::CB_COLOR0_INFO_NUMBER_TYPE.set(info, e.number);
    info = r::CB_COLOR0_INFO_BLEND_CLAMP.set(info, (norm && !bypass) as u32);
    info = r::CB_COLOR0_INFO_BLEND_BYPASS.set(info, bypass as u32);
    info = r::CB_COLOR0_INFO_SIMPLE_FLOAT.set(info, 1);
    info = r::CB_COLOR0_INFO_ROUND_MODE.set(info, !(norm || pair) as u32);

    // A linear surface of one level and one layer has rows of its own
    // pitch (mesa's custom pitch, a 256-byte multiple where gfx12 needs
    // 128), stated as its width; any other is addressed from its true width.
    let width = t.pitch.unwrap_or(t.width);
    let mut attrib2 = r::CB_COLOR0_ATTRIB2_MIP0_HEIGHT.set(0, t.height - 1);
    attrib2 = r::CB_COLOR0_ATTRIB2_MIP0_WIDTH.set(attrib2, width - 1);
    // MIP0_DEPTH is the surface's last layer index and MAX_MIP its last
    // level's; the view picks the level and layers within them.
    let mut attrib3 = r::CB_COLOR0_ATTRIB3_MIP0_DEPTH.set(0, t.layers - 1);
    attrib3 = r::CB_COLOR0_ATTRIB3_MAX_MIP.set(attrib3, t.levels - 1);
    attrib3 = r::CB_COLOR0_ATTRIB3_RESOURCE_TYPE.set(
        attrib3,
        match t.dim {
            Dim::D1 => ADDR_RSRC_TEX_1D,
            Dim::D2 => ADDR_RSRC_TEX_2D,
            Dim::D3 => ADDR_RSRC_TEX_3D,
        },
    );
    attrib3 = r::CB_COLOR0_ATTRIB3_COLOR_SW_MODE.set(attrib3, t.tiling.swizzle());
    let max_comp = match t.samples {
        8.. => 3,
        4.. => 2,
        _ => 0,
    };
    let mut fdcc = r::CB_COLOR0_FDCC_CONTROL_MAX_UNCOMPRESSED_BLOCK_SIZE.set(0, 1);
    fdcc = r::CB_COLOR0_FDCC_CONTROL_ENABLE_MAX_COMP_FRAG_OVERRIDE.set(fdcc, 1);
    fdcc = r::CB_COLOR0_FDCC_CONTROL_MAX_COMP_FRAGS.set(fdcc, max_comp);
    let mut attrib = r::CB_COLOR0_ATTRIB_NUM_FRAGMENTS.set(0, t.samples.max(1).ilog2());
    attrib = r::CB_COLOR0_ATTRIB_FORCE_DST_ALPHA_1.set(attrib, e.no_alpha as u32);

    let mut view = r::CB_COLOR0_VIEW_SLICE_START.set(0, t.first_layer);
    view = r::CB_COLOR0_VIEW_SLICE_MAX.set(view, t.last_layer);

    // Every target's fields sit where target 0's do.
    let values = [
        (t.va >> 8) as u32,
        view,
        r::CB_COLOR0_VIEW2_MIP_LEVEL.set(0, t.level),
        attrib,
        fdcc,
        attrib2,
        attrib3,
        r::CB_COLOR0_BASE_EXT_BASE_256B.set(0, (t.va >> 40) as u32),
        info,
    ];
    let regs = target_regs(i);
    core::array::from_fn(|k| (regs[k], values[k]))
}
