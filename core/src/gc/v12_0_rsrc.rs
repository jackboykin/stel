//! GFX12 resource descriptors: the bytes a shader reads to reach memory.
//!
//! Layouts come from AMD's gfx12 resource database as mesa ships it
//! (`v12_0_rsrc_defs.rs`); swizzle, image type, filter and clamp values from
//! the kernel's `soc24_enum.h`, which agrees with mesa where both define them.
//! The rules are mesa's for gfx12 (`ac_descriptors.c`), cited at each.

use super::super::platform::{field_get, field_set};
use super::v12_0_cb_defs::{ADDR3_64KB_2D, ADDR3_LINEAR};
use super::v12_0_regs::{SQ_OOB_COMPLETE, SQ_SEL_0, SQ_SEL_1, SQ_SEL_X};
use super::v12_0_rsrc_defs as d;
pub use super::v12_0_rsrc_defs::{SQ_BUF_RSRC_DWORDS, SQ_IMG_RSRC_DWORDS, SQ_IMG_SAMP_DWORDS};
use super::v12_0_surface::Tiling;

/// Where a component comes from, in mesa's `pipe_swizzle` numbering: 0 to 3
/// a stored channel x, y, z, w; 4 zero; 5 one; 6 none.
pub type Swizzle = u8;
pub const SWIZZLE_0: Swizzle = 4;
pub const SWIZZLE_1: Swizzle = 5;
pub const SWIZZLE_NONE: Swizzle = 6;

/// The hardware's selector for a swizzle (`ac_map_swizzle`): channels map in
/// order from `SQ_SEL_X`, and none reads as x.
pub fn sel(s: Swizzle) -> u32 {
    match s {
        0..=3 => SQ_SEL_X + s as u32,
        SWIZZLE_0 => SQ_SEL_0,
        SWIZZLE_1 => SQ_SEL_1,
        _ => SQ_SEL_X,
    }
}

/// A buffer descriptor (`ac_build_buffer_descriptor` for gfx12): `records`
/// elements of `stride` bytes (or bytes, when the stride is 0) at `va`, read
/// as image format `format` through `swizzle`, bounds checked as `oob`.
fn buffer(
    va: u64,
    records: u32,
    stride: u32,
    format: u32,
    swizzle: [Swizzle; 4],
    oob: u32,
) -> [u32; SQ_BUF_RSRC_DWORDS] {
    let mut w1 = field_set(0, d::SQ_BUF_RSRC_WORD1_BASE_ADDRESS_HI, (va >> 32) as u32);
    w1 = field_set(w1, d::SQ_BUF_RSRC_WORD1_STRIDE, stride);
    let sels = [
        d::SQ_BUF_RSRC_WORD3_DST_SEL_X,
        d::SQ_BUF_RSRC_WORD3_DST_SEL_Y,
        d::SQ_BUF_RSRC_WORD3_DST_SEL_Z,
        d::SQ_BUF_RSRC_WORD3_DST_SEL_W,
    ];
    let mut w3 = 0;
    for (f, s) in sels.into_iter().zip(swizzle) {
        w3 = field_set(w3, f, sel(s));
    }
    w3 = field_set(w3, d::SQ_BUF_RSRC_WORD3_FORMAT, format);
    w3 = field_set(w3, d::SQ_BUF_RSRC_WORD3_OOB_SELECT, oob);
    [va as u32, w1, records, w3]
}

/// A buffer descriptor for raw byte access to `bytes` at `va`: no stride,
/// one 32-bit element per access, bounds checked against the byte count.
/// This is the descriptor storage and uniform buffers use, built as mesa's
/// `ac_build_raw_buffer_descriptor` builds it for gfx12.
pub fn raw_buffer(va: u64, bytes: u32) -> [u32; SQ_BUF_RSRC_DWORDS] {
    buffer(
        va,
        bytes,
        0,
        d::GFX11_FORMAT_32_FLOAT,
        [0, 1, 2, 3],
        SQ_OOB_COMPLETE,
    )
}

/// The GFX12 NGG attribute ring buffer descriptor (`ac_build_attr_ring_descriptor`,
/// `radv_queue.c:337`): 16B swizzled, 32-element index stride, `32_32_32_32_FLOAT`,
/// `OOB_SELECT_STRUCTURED_WITH_OFFSET`, for a shader that stores `params`
/// vec4 parameters per vertex. A vertex's parameters are one element, so the
/// stride is 16 bytes each, counting at least one because the hardware
/// always assumes one (radv ors this stride in at `load_ring_attr_amd`).
pub fn attr_ring(va: u64, bytes: u32, params: u32) -> [u32; SQ_BUF_RSRC_DWORDS] {
    let mut desc = buffer(
        va,
        bytes,
        16 * params.max(1),
        d::GFX11_FORMAT_32_32_32_32_FLOAT,
        [0, 1, 2, 3],
        d::OOB_SELECT_STRUCTURED_WITH_OFFSET,
    );
    desc[1] = field_set(desc[1], d::SQ_BUF_RSRC_WORD1_SWIZZLE_ENABLE, 3);
    desc[3] = field_set(desc[3], d::SQ_BUF_RSRC_WORD3_INDEX_STRIDE, 2);
    desc
}

pub fn raw_buffer_va(b: &[u32; SQ_BUF_RSRC_DWORDS]) -> u64 {
    b[0] as u64 | (field_get(b[1], d::SQ_BUF_RSRC_WORD1_BASE_ADDRESS_HI) as u64) << 32
}

/// A texel buffer: `bytes` at `va` as elements of `stride` bytes in image
/// format `format`, as radv's `radv_make_texel_buffer_descriptor` builds it
/// (the format's own swizzle, structured bounds checks by element).
pub fn texel_buffer(
    va: u64,
    bytes: u32,
    stride: u32,
    format: u32,
    swizzle: [Swizzle; 4],
) -> [u32; SQ_BUF_RSRC_DWORDS] {
    let oob = d::OOB_SELECT_STRUCTURED;
    buffer(va, bytes / stride, stride, format, swizzle, oob)
}

/// A vertex attribute's buffer: `records` vertices `stride` bytes apart
/// at `va`, read as image format `format` through `swizzle`; bounds are
/// checked by vertex index, or by byte when the stride is 0
/// (`radv_write_vertex_descriptor` for gfx10 and later).
pub fn vertex_buffer(
    va: u64,
    records: u32,
    stride: u32,
    format: u32,
    swizzle: [Swizzle; 4],
) -> [u32; SQ_BUF_RSRC_DWORDS] {
    let oob = if stride != 0 {
        d::OOB_SELECT_STRUCTURED
    } else {
        d::OOB_SELECT_RAW
    };
    buffer(va, records, stride, format, swizzle, oob)
}

/// The border colour swizzle for a format's swizzle
/// (`ac_border_color_swizzle`): where alpha sits decides it, as the
/// predefined border colours are the same in every colour channel.
pub fn border_swizzle(s: [Swizzle; 4]) -> u32 {
    let (x, y) = (0, 1);
    if s[3] == x {
        if s[2] == y {
            d::BC_SWIZZLE_WZYX
        } else {
            d::BC_SWIZZLE_WXYZ
        }
    } else if s[0] == x {
        if s[1] == y {
            d::BC_SWIZZLE_XYZW
        } else {
            d::BC_SWIZZLE_XWYZ
        }
    } else if s[1] == x {
        d::BC_SWIZZLE_YXWZ
    } else if s[2] == x {
        d::BC_SWIZZLE_ZYXW
    } else {
        d::BC_SWIZZLE_XYZW
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageView {
    pub va: u64,
    pub tiling: Tiling,
    pub format: u32,
    /// What x, y, z and w read: the view's mapping composed with the format's.
    pub swizzle: [Swizzle; 4],
    pub border_swizzle: u32,
    pub dim: u32,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub levels: u32,
    pub base_level: u32,
    pub last_level: u32,
    pub base_layer: u32,
    pub last_layer: u32,
    /// A 3d storage view: its slices are addressed as layers of the level
    /// (`UAV3D`, which radv sets as its array pitch).
    pub uav3d: bool,
    /// Levels halve the base level's size rounding up, as the surface lays
    /// them out (`NO_EDGE_CLAMP`): a view in an uncompressed format of a
    /// compressed surface of many levels, whose last block of a row or
    /// column halving rounded down would leave out.
    pub no_edge_clamp: bool,
    /// Row pitch in texels when the layout gives a linear surface one of its
    /// own (one level, one layer); the hardware derives it otherwise.
    pub pitch: Option<u32>,
}

/// An image descriptor, as `ac_build_gfx12_texture_descriptor` and
/// `ac_set_mutable_tex_desc_fields` build it with no dcc, no minimum lod
/// and no tile swizzle.
pub fn image(v: &ImageView) -> [u32; SQ_IMG_RSRC_DWORDS] {
    let msaa = v.samples > 1;
    let log_samples = v.samples.max(1).ilog2();
    let max_mip = if msaa { log_samples } else { v.levels - 1 };
    let base_level = if msaa { 0 } else { v.base_level };
    let last_level = if msaa { log_samples } else { v.last_level };
    let mut w1 = field_set(0, d::SQ_IMG_RSRC_WORD1_BASE_ADDRESS_HI, (v.va >> 40) as u32);
    w1 = field_set(w1, d::SQ_IMG_RSRC_WORD1_MAX_MIP, max_mip);
    w1 = field_set(w1, d::SQ_IMG_RSRC_WORD1_FORMAT, v.format);
    w1 = field_set(w1, d::SQ_IMG_RSRC_WORD1_BASE_LEVEL, base_level);
    w1 = field_set(w1, d::SQ_IMG_RSRC_WORD1_WIDTH_LO, v.width - 1);
    let mut w2 = field_set(0, d::SQ_IMG_RSRC_WORD2_WIDTH_HI, (v.width - 1) >> 2);
    w2 = field_set(w2, d::SQ_IMG_RSRC_WORD2_HEIGHT, v.height - 1);
    let sels = [
        d::SQ_IMG_RSRC_WORD3_DST_SEL_X,
        d::SQ_IMG_RSRC_WORD3_DST_SEL_Y,
        d::SQ_IMG_RSRC_WORD3_DST_SEL_Z,
        d::SQ_IMG_RSRC_WORD3_DST_SEL_W,
    ];
    let mut w3 = 0;
    for (f, s) in sels.into_iter().zip(v.swizzle) {
        w3 = field_set(w3, f, sel(s));
    }
    let sw_mode = match v.tiling {
        Tiling::Linear => ADDR3_LINEAR,
        Tiling::Swizzle64K2d => ADDR3_64KB_2D,
    };
    w3 = field_set(
        w3,
        d::SQ_IMG_RSRC_WORD3_NO_EDGE_CLAMP,
        v.no_edge_clamp as u32,
    );
    w3 = field_set(w3, d::SQ_IMG_RSRC_WORD3_LAST_LEVEL, last_level);
    w3 = field_set(w3, d::SQ_IMG_RSRC_WORD3_SW_MODE, sw_mode);
    w3 = field_set(w3, d::SQ_IMG_RSRC_WORD3_BC_SWIZZLE, v.border_swizzle);
    w3 = field_set(w3, d::SQ_IMG_RSRC_WORD3_TYPE, v.dim);
    // DEPTH is the last layer; with a pitch of the surface's own it carries
    // the pitch's low bits instead, and PITCH_MSB the rest.
    let mut w4 = field_set(0, d::SQ_IMG_RSRC_WORD4_BASE_ARRAY, v.base_layer);
    w4 = match v.pitch {
        Some(p) => {
            let w = field_set(w4, d::SQ_IMG_RSRC_WORD4_DEPTH, p - 1);
            field_set(w, d::SQ_IMG_RSRC_WORD4_PITCH_MSB, (p - 1) >> 14)
        }
        None => field_set(w4, d::SQ_IMG_RSRC_WORD4_DEPTH, v.last_layer),
    };
    let mut w5 = field_set(0, d::SQ_IMG_RSRC_WORD5_PERF_MOD, 4);
    w5 = field_set(w5, d::SQ_IMG_RSRC_WORD5_UAV3D, v.uav3d as u32);
    let w6 = field_set(0, d::SQ_IMG_RSRC_WORD6_MAX_UNCOMPRESSED_BLOCK_SIZE, 1);
    [(v.va >> 8) as u32, w1, w2, w3, w4, w5, w6, 0]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sampler {
    pub clamp: [u32; 3],
    /// log2 of the anisotropy, 0 when off.
    pub max_aniso_ratio: u32,
    pub depth_compare: u32,
    pub unnormalized: bool,
    pub cube_wrap: bool,
    pub trunc_coord: bool,
    pub filter_mode: u32,
    pub mag_filter: u32,
    pub min_filter: u32,
    pub mip_filter: u32,
    /// The three lods are fixed point, in 256ths of a level.
    pub min_lod: i32,
    pub max_lod: i32,
    pub lod_bias: i32,
    pub border_color_type: u32,
    /// The colour's place in the border colour table, read when the type
    /// is `SQ_TEX_BORDER_COLOR_REGISTER`.
    pub border_color_ptr: u32,
}

/// The lod fields hold 0 to 17 levels, and the bias -32 to 31
/// (`ac_build_sampler_descriptor`).
const LOD_MAX: i32 = 17 << 8;
const LOD_BIAS_MIN: i32 = -32 << 8;
const LOD_BIAS_MAX: i32 = 31 << 8;

/// A sampler descriptor, as `ac_build_sampler_descriptor` builds it for
/// gfx12, with single-level anisotropy.
pub fn sampler(s: &Sampler) -> [u32; SQ_IMG_SAMP_DWORDS] {
    let perf_mip = if s.max_aniso_ratio != 0 {
        s.max_aniso_ratio + 6
    } else {
        0
    };
    let mut w0 = field_set(0, d::SQ_IMG_SAMP_WORD0_CLAMP_X, s.clamp[0]);
    w0 = field_set(w0, d::SQ_IMG_SAMP_WORD0_CLAMP_Y, s.clamp[1]);
    w0 = field_set(w0, d::SQ_IMG_SAMP_WORD0_CLAMP_Z, s.clamp[2]);
    w0 = field_set(w0, d::SQ_IMG_SAMP_WORD0_MAX_ANISO_RATIO, s.max_aniso_ratio);
    w0 = field_set(w0, d::SQ_IMG_SAMP_WORD0_DEPTH_COMPARE_FUNC, s.depth_compare);
    w0 = field_set(
        w0,
        d::SQ_IMG_SAMP_WORD0_FORCE_UNNORMALIZED,
        s.unnormalized as u32,
    );
    w0 = field_set(
        w0,
        d::SQ_IMG_SAMP_WORD0_ANISO_THRESHOLD,
        s.max_aniso_ratio >> 1,
    );
    w0 = field_set(w0, d::SQ_IMG_SAMP_WORD0_ANISO_BIAS, s.max_aniso_ratio);
    w0 = field_set(
        w0,
        d::SQ_IMG_SAMP_WORD0_DISABLE_CUBE_WRAP,
        !s.cube_wrap as u32,
    );
    w0 = field_set(w0, d::SQ_IMG_SAMP_WORD0_TRUNC_COORD, s.trunc_coord as u32);
    w0 = field_set(w0, d::SQ_IMG_SAMP_WORD0_FILTER_MODE, s.filter_mode);
    let mut w1 = field_set(
        0,
        d::SQ_IMG_SAMP_WORD1_MIN_LOD,
        s.min_lod.clamp(0, LOD_MAX) as u32,
    );
    w1 = field_set(
        w1,
        d::SQ_IMG_SAMP_WORD1_MAX_LOD,
        s.max_lod.clamp(0, LOD_MAX) as u32,
    );
    let bias = s.lod_bias.clamp(LOD_BIAS_MIN, LOD_BIAS_MAX) as u32;
    let mut w2 = field_set(0, d::SQ_IMG_SAMP_WORD2_LOD_BIAS, bias);
    w2 = field_set(w2, d::SQ_IMG_SAMP_WORD2_XY_MAG_FILTER, s.mag_filter);
    w2 = field_set(w2, d::SQ_IMG_SAMP_WORD2_XY_MIN_FILTER, s.min_filter);
    w2 = field_set(w2, d::SQ_IMG_SAMP_WORD2_MIP_FILTER, s.mip_filter);
    w2 = field_set(w2, d::SQ_IMG_SAMP_WORD2_ANISO_OVERRIDE, 1);
    w2 = field_set(w2, d::SQ_IMG_SAMP_WORD2_PERF_MIP_LO, perf_mip);
    let mut w3 = field_set(0, d::SQ_IMG_SAMP_WORD3_PERF_MIP_HI, perf_mip >> 2);
    w3 = field_set(
        w3,
        d::SQ_IMG_SAMP_WORD3_BORDER_COLOR_TYPE,
        s.border_color_type,
    );
    w3 = field_set(
        w3,
        d::SQ_IMG_SAMP_WORD3_BORDER_COLOR_PTR,
        s.border_color_ptr,
    );
    [w0, w1, w2, w3]
}
