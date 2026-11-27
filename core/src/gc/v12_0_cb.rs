//! GFX12 colour targets: the `CB_COLORn_*` register values for one level
//! and a run of layers of a 2d single-sample surface, and the registers they
//! go to for each of the eight targets.
//!
//! The rules are mesa's for gfx12 (`ac_init_cb_surface`,
//! `ac_init_gfx12_cb_surface` and `ac_set_mutable_cb_surface_fields` in
//! `ac_descriptors.c`), with the format's swap and number type as
//! `ac_translate_colorswap` and `ac_get_cb_number_type` give them. The
//! driver uses no dcc, so its fields keep their zero.

use super::super::platform::field_set;
use super::super::reg::Reg;
use super::v12_0_cb_defs::{
    ADDR_RSRC_TEX_2D, ADDR3_64KB_2D, ADDR3_LINEAR, COLOR_8_24, COLOR_24_8, COLOR_INVALID,
    COLOR_X24_8_32_FLOAT, NUMBER_SINT, NUMBER_SNORM, NUMBER_SRGB, NUMBER_UINT, NUMBER_UNORM,
};
use super::v12_0_regs as r;
use super::v12_0_surface::Tiling;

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
    pub tiling: Tiling,
    /// The row pitch in texels a linear surface of one level and one layer
    /// has of its own (`Layout::custom_pitch`).
    pub pitch: Option<u32>,
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub layers: u32,
    pub level: u32,
    pub first_layer: u32,
    pub last_layer: u32,
    pub va: u64,
}

pub const TARGETS: usize = 8;

/// Each target's registers, in the order `color_target` gives values.
const TARGET_REGS: [[Reg; 9]; TARGETS] = [
    [
        r::CB_COLOR0_BASE,
        r::CB_COLOR0_VIEW,
        r::CB_COLOR0_VIEW2,
        r::CB_COLOR0_ATTRIB,
        r::CB_COLOR0_FDCC_CONTROL,
        r::CB_COLOR0_ATTRIB2,
        r::CB_COLOR0_ATTRIB3,
        r::CB_COLOR0_BASE_EXT,
        r::CB_COLOR0_INFO,
    ],
    [
        r::CB_COLOR1_BASE,
        r::CB_COLOR1_VIEW,
        r::CB_COLOR1_VIEW2,
        r::CB_COLOR1_ATTRIB,
        r::CB_COLOR1_FDCC_CONTROL,
        r::CB_COLOR1_ATTRIB2,
        r::CB_COLOR1_ATTRIB3,
        r::CB_COLOR1_BASE_EXT,
        r::CB_COLOR1_INFO,
    ],
    [
        r::CB_COLOR2_BASE,
        r::CB_COLOR2_VIEW,
        r::CB_COLOR2_VIEW2,
        r::CB_COLOR2_ATTRIB,
        r::CB_COLOR2_FDCC_CONTROL,
        r::CB_COLOR2_ATTRIB2,
        r::CB_COLOR2_ATTRIB3,
        r::CB_COLOR2_BASE_EXT,
        r::CB_COLOR2_INFO,
    ],
    [
        r::CB_COLOR3_BASE,
        r::CB_COLOR3_VIEW,
        r::CB_COLOR3_VIEW2,
        r::CB_COLOR3_ATTRIB,
        r::CB_COLOR3_FDCC_CONTROL,
        r::CB_COLOR3_ATTRIB2,
        r::CB_COLOR3_ATTRIB3,
        r::CB_COLOR3_BASE_EXT,
        r::CB_COLOR3_INFO,
    ],
    [
        r::CB_COLOR4_BASE,
        r::CB_COLOR4_VIEW,
        r::CB_COLOR4_VIEW2,
        r::CB_COLOR4_ATTRIB,
        r::CB_COLOR4_FDCC_CONTROL,
        r::CB_COLOR4_ATTRIB2,
        r::CB_COLOR4_ATTRIB3,
        r::CB_COLOR4_BASE_EXT,
        r::CB_COLOR4_INFO,
    ],
    [
        r::CB_COLOR5_BASE,
        r::CB_COLOR5_VIEW,
        r::CB_COLOR5_VIEW2,
        r::CB_COLOR5_ATTRIB,
        r::CB_COLOR5_FDCC_CONTROL,
        r::CB_COLOR5_ATTRIB2,
        r::CB_COLOR5_ATTRIB3,
        r::CB_COLOR5_BASE_EXT,
        r::CB_COLOR5_INFO,
    ],
    [
        r::CB_COLOR6_BASE,
        r::CB_COLOR6_VIEW,
        r::CB_COLOR6_VIEW2,
        r::CB_COLOR6_ATTRIB,
        r::CB_COLOR6_FDCC_CONTROL,
        r::CB_COLOR6_ATTRIB2,
        r::CB_COLOR6_ATTRIB3,
        r::CB_COLOR6_BASE_EXT,
        r::CB_COLOR6_INFO,
    ],
    [
        r::CB_COLOR7_BASE,
        r::CB_COLOR7_VIEW,
        r::CB_COLOR7_VIEW2,
        r::CB_COLOR7_ATTRIB,
        r::CB_COLOR7_FDCC_CONTROL,
        r::CB_COLOR7_ATTRIB2,
        r::CB_COLOR7_ATTRIB3,
        r::CB_COLOR7_BASE_EXT,
        r::CB_COLOR7_INFO,
    ],
];

pub const BLEND_CONTROL: [Reg; TARGETS] = [
    r::CB_BLEND0_CONTROL,
    r::CB_BLEND1_CONTROL,
    r::CB_BLEND2_CONTROL,
    r::CB_BLEND3_CONTROL,
    r::CB_BLEND4_CONTROL,
    r::CB_BLEND5_CONTROL,
    r::CB_BLEND6_CONTROL,
    r::CB_BLEND7_CONTROL,
];

pub fn no_color_target(i: usize) -> (Reg, u32) {
    let info = field_set(0, r::CB_COLOR0_INFO_FORMAT, COLOR_INVALID);
    (TARGET_REGS[i][8], info)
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
    info = field_set(info, r::CB_COLOR0_INFO_FORMAT, e.format);
    info = field_set(info, r::CB_COLOR0_INFO_COMP_SWAP, e.swap);
    info = field_set(info, r::CB_COLOR0_INFO_NUMBER_TYPE, e.number);
    info = field_set(
        info,
        r::CB_COLOR0_INFO_BLEND_CLAMP,
        (norm && !bypass) as u32,
    );
    info = field_set(info, r::CB_COLOR0_INFO_BLEND_BYPASS, bypass as u32);
    info = field_set(info, r::CB_COLOR0_INFO_SIMPLE_FLOAT, 1);
    info = field_set(info, r::CB_COLOR0_INFO_ROUND_MODE, !(norm || pair) as u32);

    // A linear surface of one level and one layer has rows of its own
    // pitch (mesa's custom pitch, a 256-byte multiple where gfx12 needs
    // 128), stated as its width; any other is addressed from its true width.
    let sw_mode = match t.tiling {
        Tiling::Linear => ADDR3_LINEAR,
        Tiling::Swizzle64K2d => ADDR3_64KB_2D,
    };
    let width = t.pitch.unwrap_or(t.width);
    let mut attrib2 = field_set(0, r::CB_COLOR0_ATTRIB2_MIP0_HEIGHT, t.height - 1);
    attrib2 = field_set(attrib2, r::CB_COLOR0_ATTRIB2_MIP0_WIDTH, width - 1);
    // MIP0_DEPTH is the surface's last layer index and MAX_MIP its last
    // level's; the view picks the level and layers within them.
    let mut attrib3 = field_set(0, r::CB_COLOR0_ATTRIB3_MIP0_DEPTH, t.layers - 1);
    attrib3 = field_set(attrib3, r::CB_COLOR0_ATTRIB3_MAX_MIP, t.levels - 1);
    attrib3 = field_set(
        attrib3,
        r::CB_COLOR0_ATTRIB3_RESOURCE_TYPE,
        ADDR_RSRC_TEX_2D,
    );
    attrib3 = field_set(attrib3, r::CB_COLOR0_ATTRIB3_COLOR_SW_MODE, sw_mode);
    let mut fdcc = field_set(0, r::CB_COLOR0_FDCC_CONTROL_MAX_UNCOMPRESSED_BLOCK_SIZE, 1);
    fdcc = field_set(
        fdcc,
        r::CB_COLOR0_FDCC_CONTROL_ENABLE_MAX_COMP_FRAG_OVERRIDE,
        1,
    );
    let attrib = field_set(0, r::CB_COLOR0_ATTRIB_FORCE_DST_ALPHA_1, e.no_alpha as u32);

    let mut view = field_set(0, r::CB_COLOR0_VIEW_SLICE_START, t.first_layer);
    view = field_set(view, r::CB_COLOR0_VIEW_SLICE_MAX, t.last_layer);

    // Every target's fields sit where target 0's do.
    let values = [
        (t.va >> 8) as u32,
        view,
        field_set(0, r::CB_COLOR0_VIEW2_MIP_LEVEL, t.level),
        attrib,
        fdcc,
        attrib2,
        attrib3,
        field_set(0, r::CB_COLOR0_BASE_EXT_BASE_256B, (t.va >> 40) as u32),
        info,
    ];
    let regs = TARGET_REGS[i];
    core::array::from_fn(|k| (regs[k], values[k]))
}
