//! GFX12 buffer and image resource descriptor layouts: sizes in dwords, fields as (shift, mask) within their dword, and enumerant values.
//!
//! Generated mechanically from mesa mesa-26.3.1 (fec8830e9c94b1d67f3d8469467d5529fb2978cd)
//! `src/amd/registers/gfx12-rsrc.json`, AMD's gfx12 resource register database.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

#![allow(dead_code)]

pub const SQ_BUF_RSRC_DWORDS: usize = 4;
pub const SQ_IMG_RSRC_DWORDS: usize = 8;
pub const SQ_IMG_SAMP_DWORDS: usize = 4;
pub const SQ_BUF_RSRC_WORD1_BASE_ADDRESS_HI: (u32, u32) = (0, 0x0000ffff);
pub const SQ_BUF_RSRC_WORD1_STRIDE: (u32, u32) = (16, 0x3fff0000);
pub const SQ_BUF_RSRC_WORD1_SWIZZLE_ENABLE: (u32, u32) = (30, 0xc0000000);
pub const SQ_BUF_RSRC_WORD3_DST_SEL_X: (u32, u32) = (0, 0x00000007);
pub const SQ_BUF_RSRC_WORD3_DST_SEL_Y: (u32, u32) = (3, 0x00000038);
pub const SQ_BUF_RSRC_WORD3_DST_SEL_Z: (u32, u32) = (6, 0x000001c0);
pub const SQ_BUF_RSRC_WORD3_DST_SEL_W: (u32, u32) = (9, 0x00000e00);
pub const SQ_BUF_RSRC_WORD3_FORMAT: (u32, u32) = (12, 0x0003f000);
pub const SQ_BUF_RSRC_WORD3_INDEX_STRIDE: (u32, u32) = (21, 0x00600000);
pub const SQ_BUF_RSRC_WORD3_ADD_TID_ENABLE: (u32, u32) = (23, 0x00800000);
pub const SQ_BUF_RSRC_WORD3_OOB_SELECT: (u32, u32) = (28, 0x30000000);
pub const SQ_BUF_RSRC_WORD3_TYPE: (u32, u32) = (30, 0xc0000000);
pub const SQ_IMG_RSRC_WORD1_BASE_ADDRESS_HI: (u32, u32) = (0, 0x000000ff);
pub const SQ_IMG_RSRC_WORD1_MAX_MIP: (u32, u32) = (12, 0x0001f000);
pub const SQ_IMG_RSRC_WORD1_FORMAT: (u32, u32) = (17, 0x01fe0000);
pub const SQ_IMG_RSRC_WORD1_BASE_LEVEL: (u32, u32) = (25, 0x3e000000);
pub const SQ_IMG_RSRC_WORD1_WIDTH_LO: (u32, u32) = (30, 0xc0000000);
pub const SQ_IMG_RSRC_WORD2_WIDTH_HI: (u32, u32) = (0, 0x00003fff);
pub const SQ_IMG_RSRC_WORD2_HEIGHT: (u32, u32) = (14, 0x3fffc000);
pub const SQ_IMG_RSRC_WORD3_DST_SEL_X: (u32, u32) = (0, 0x00000007);
pub const SQ_IMG_RSRC_WORD3_DST_SEL_Y: (u32, u32) = (3, 0x00000038);
pub const SQ_IMG_RSRC_WORD3_DST_SEL_Z: (u32, u32) = (6, 0x000001c0);
pub const SQ_IMG_RSRC_WORD3_DST_SEL_W: (u32, u32) = (9, 0x00000e00);
pub const SQ_IMG_RSRC_WORD3_LAST_LEVEL: (u32, u32) = (15, 0x000f8000);
pub const SQ_IMG_RSRC_WORD3_SW_MODE: (u32, u32) = (20, 0x01f00000);
pub const SQ_IMG_RSRC_WORD3_BC_SWIZZLE: (u32, u32) = (25, 0x0e000000);
pub const SQ_IMG_RSRC_WORD3_TYPE: (u32, u32) = (28, 0xf0000000);
pub const SQ_IMG_RSRC_WORD4_DEPTH: (u32, u32) = (0, 0x00003fff);
pub const SQ_IMG_RSRC_WORD4_PITCH_MSB: (u32, u32) = (14, 0x0000c000);
pub const SQ_IMG_RSRC_WORD4_BASE_ARRAY: (u32, u32) = (16, 0x3fff0000);
pub const SQ_IMG_RSRC_WORD5_PERF_MOD: (u32, u32) = (20, 0x00700000);
pub const SQ_IMG_RSRC_WORD5_MIN_LOD_LO: (u32, u32) = (26, 0xfc000000);
pub const SQ_IMG_RSRC_WORD6_MIN_LOD_HI: (u32, u32) = (0, 0x0000007f);
pub const SQ_IMG_RSRC_WORD6_MAX_UNCOMPRESSED_BLOCK_SIZE: (u32, u32) = (15, 0x00008000);
pub const SQ_IMG_SAMP_WORD0_CLAMP_X: (u32, u32) = (0, 0x00000007);
pub const SQ_IMG_SAMP_WORD0_CLAMP_Y: (u32, u32) = (3, 0x00000038);
pub const SQ_IMG_SAMP_WORD0_CLAMP_Z: (u32, u32) = (6, 0x000001c0);
pub const SQ_IMG_SAMP_WORD0_MAX_ANISO_RATIO: (u32, u32) = (9, 0x00000e00);
pub const SQ_IMG_SAMP_WORD0_DEPTH_COMPARE_FUNC: (u32, u32) = (12, 0x00007000);
pub const SQ_IMG_SAMP_WORD0_FORCE_UNNORMALIZED: (u32, u32) = (15, 0x00008000);
pub const SQ_IMG_SAMP_WORD0_ANISO_THRESHOLD: (u32, u32) = (16, 0x00070000);
pub const SQ_IMG_SAMP_WORD0_ANISO_BIAS: (u32, u32) = (21, 0x07e00000);
pub const SQ_IMG_SAMP_WORD0_TRUNC_COORD: (u32, u32) = (27, 0x08000000);
pub const SQ_IMG_SAMP_WORD0_DISABLE_CUBE_WRAP: (u32, u32) = (28, 0x10000000);
pub const SQ_IMG_SAMP_WORD0_FILTER_MODE: (u32, u32) = (29, 0x60000000);
pub const SQ_IMG_SAMP_WORD1_MIN_LOD: (u32, u32) = (0, 0x00001fff);
pub const SQ_IMG_SAMP_WORD1_MAX_LOD: (u32, u32) = (13, 0x03ffe000);
pub const SQ_IMG_SAMP_WORD2_LOD_BIAS: (u32, u32) = (0, 0x00003fff);
pub const SQ_IMG_SAMP_WORD2_XY_MAG_FILTER: (u32, u32) = (20, 0x00300000);
pub const SQ_IMG_SAMP_WORD2_XY_MIN_FILTER: (u32, u32) = (22, 0x00c00000);
pub const SQ_IMG_SAMP_WORD2_MIP_FILTER: (u32, u32) = (26, 0x0c000000);
pub const SQ_IMG_SAMP_WORD2_ANISO_OVERRIDE: (u32, u32) = (29, 0x20000000);
pub const SQ_IMG_SAMP_WORD2_PERF_MIP_LO: (u32, u32) = (30, 0xc0000000);
pub const SQ_IMG_SAMP_WORD3_PERF_MIP_HI: (u32, u32) = (0, 0x00000003);
pub const SQ_IMG_SAMP_WORD3_BORDER_COLOR_PTR: (u32, u32) = (18, 0x3ffc0000);
pub const SQ_IMG_SAMP_WORD3_BORDER_COLOR_TYPE: (u32, u32) = (30, 0xc0000000);
pub const SQ_IMG_RSRC_WORD5_UAV3D: (u32, u32) = (4, 0x00000010);
pub const GFX11_FORMAT_32_FLOAT: u32 = 22;
pub const OOB_SELECT_RAW: u32 = 3;
pub const BC_SWIZZLE_XYZW: u32 = 0;
pub const BC_SWIZZLE_XWYZ: u32 = 1;
pub const BC_SWIZZLE_WZYX: u32 = 2;
pub const BC_SWIZZLE_WXYZ: u32 = 3;
pub const BC_SWIZZLE_ZYXW: u32 = 4;
pub const BC_SWIZZLE_YXWZ: u32 = 5;
pub const OOB_SELECT_STRUCTURED: u32 = 1;
pub const OOB_SELECT_STRUCTURED_WITH_OFFSET: u32 = 0;
pub const GFX11_FORMAT_32_32_32_32_FLOAT: u32 = 63;
