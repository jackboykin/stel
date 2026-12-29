//! GFX12 depth and stencil targets: the `DB_*` register values for one level
//! and a run of layers of a depth, stencil or depth-and-stencil surface.
//!
//! The rules are mesa's for gfx12 (`ac_init_gfx12_ds_surface` in
//! `ac_descriptors.c`) and the registers radv writes from them
//! (`radv_gfx12_emit_fb_ds_state`). The driver uses no hiz, so its
//! registers keep their zero.

use super::super::reg::{Reg, RegField};
use super::v12_0_cb_defs::{ADDR3_64KB_2D, STENCIL_8, STENCIL_INVALID, Z_INVALID};
use super::v12_0_regs as r;

/// A depth/stencil surface bound as the depth target. Depth and stencil are
/// separate planes, both 64 KiB 2d; a stencil-only surface has no depth
/// plane and its stencil plane at its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DepthTarget {
    pub format: u32,
    pub stencil: bool,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub levels: u32,
    pub level: u32,
    pub first_layer: u32,
    pub last_layer: u32,
    pub va: u64,
    pub stencil_va: u64,
    pub depth_read_only: bool,
    pub stencil_read_only: bool,
}

pub fn depth_target(t: &DepthTarget) -> [(Reg, u32); 15] {
    let mut view = r::DB_DEPTH_VIEW_SLICE_START.set(0, t.first_layer);
    view = r::DB_DEPTH_VIEW_SLICE_MAX.set(view, t.last_layer);
    let mut view1 = r::DB_DEPTH_VIEW1_MIPID.set(0, t.level);
    view1 = r::DB_DEPTH_VIEW1_Z_READ_ONLY.set(view1, t.depth_read_only as u32);
    view1 = r::DB_DEPTH_VIEW1_STENCIL_READ_ONLY.set(view1, t.stencil_read_only as u32);
    let mut override2 = r::DB_RENDER_OVERRIDE2_CENTROID_COMPUTATION_MODE.set(0, 1);
    override2 =
        r::DB_RENDER_OVERRIDE2_DECOMPRESS_Z_ON_FLUSH.set(override2, (t.samples >= 4) as u32);
    let mut size = r::DB_DEPTH_SIZE_XY_X_MAX.set(0, t.width - 1);
    size = r::DB_DEPTH_SIZE_XY_Y_MAX.set(size, t.height - 1);
    let mut z = r::DB_Z_INFO_FORMAT.set(0, t.format);
    z = r::DB_Z_INFO_NUM_SAMPLES.set(z, t.samples.max(1).ilog2());
    z = r::DB_Z_INFO_SW_MODE.set(z, ADDR3_64KB_2D);
    z = r::DB_Z_INFO_MAXMIP.set(z, t.levels - 1);
    let stencil_format = if t.stencil {
        STENCIL_8
    } else {
        STENCIL_INVALID
    };
    let mut s = r::DB_STENCIL_INFO_FORMAT.set(0, stencil_format);
    s = r::DB_STENCIL_INFO_SW_MODE.set(s, ADDR3_64KB_2D);
    s = r::DB_STENCIL_INFO_TILE_STENCIL_DISABLE.set(s, 1);
    let (z_base, s_base) = (t.va >> 8, t.stencil_va >> 8);
    let hi = |field: RegField, base: u64| field.set(0, (base >> 32) as u32);
    [
        (r::DB_DEPTH_VIEW, view),
        (r::DB_DEPTH_VIEW1, view1),
        (r::DB_RENDER_OVERRIDE2, override2),
        (r::DB_DEPTH_SIZE_XY, size),
        (r::DB_Z_INFO, z),
        (r::DB_STENCIL_INFO, s),
        (r::DB_Z_READ_BASE, z_base as u32),
        (
            r::DB_Z_READ_BASE_HI,
            hi(r::DB_Z_READ_BASE_HI_BASE_HI, z_base),
        ),
        (r::DB_Z_WRITE_BASE, z_base as u32),
        (
            r::DB_Z_WRITE_BASE_HI,
            hi(r::DB_Z_WRITE_BASE_HI_BASE_HI, z_base),
        ),
        (r::DB_STENCIL_READ_BASE, s_base as u32),
        (
            r::DB_STENCIL_READ_BASE_HI,
            hi(r::DB_STENCIL_READ_BASE_HI_BASE_HI, s_base),
        ),
        (r::DB_STENCIL_WRITE_BASE, s_base as u32),
        (
            r::DB_STENCIL_WRITE_BASE_HI,
            hi(r::DB_STENCIL_WRITE_BASE_HI_BASE_HI, s_base),
        ),
        (r::PA_SC_HIZ_INFO, 0),
    ]
}

/// No depth target, as radv's gfx12 null depth state: both formats
/// invalid, stencil tiling and hiz off.
pub fn no_depth_target() -> [(Reg, u32); 4] {
    let mut s = r::DB_STENCIL_INFO_FORMAT.set(0, STENCIL_INVALID);
    s = r::DB_STENCIL_INFO_TILE_STENCIL_DISABLE.set(s, 1);
    [
        (r::DB_Z_INFO, r::DB_Z_INFO_FORMAT.set(0, Z_INVALID)),
        (r::DB_STENCIL_INFO, s),
        (r::PA_SC_HIZ_INFO, 0),
        (
            r::DB_RENDER_OVERRIDE2,
            r::DB_RENDER_OVERRIDE2_CENTROID_COMPUTATION_MODE.set(0, 1),
        ),
    ]
}
