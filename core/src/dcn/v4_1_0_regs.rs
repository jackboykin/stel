//! DCN 4.1.0 display registers used to detect the firmware scanout framebuffer.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/dcn/dcn_4_1_0_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/dcn/dcn_4_1_0_sh_mask.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

#![allow(dead_code)]

pub const OTG0_OTG_CONTROL: (u8, u32) = (2, 0x1b43);
pub const HUBP0_DCHUBP_CNTL: (u8, u32) = (2, 0x05f4);
pub const HUBP0_DCSURF_SURFACE_CONFIG: (u8, u32) = (2, 0x05e5);
pub const HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION: (u8, u32) = (2, 0x05eb);
pub const HUBPREQ0_DCSURF_SURFACE_PITCH: (u8, u32) = (2, 0x0607);
pub const HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS: (u8, u32) = (2, 0x060a);
pub const HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH: (u8, u32) = (2, 0x060b);
pub const HUBP1_DCHUBP_CNTL: (u8, u32) = (2, 0x06d0);
pub const HUBP1_DCSURF_SURFACE_CONFIG: (u8, u32) = (2, 0x06c1);
pub const HUBP1_DCSURF_PRI_VIEWPORT_DIMENSION: (u8, u32) = (2, 0x06c7);
pub const HUBPREQ1_DCSURF_SURFACE_PITCH: (u8, u32) = (2, 0x06e3);
pub const HUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS: (u8, u32) = (2, 0x06e6);
pub const HUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH: (u8, u32) = (2, 0x06e7);
pub const HUBP2_DCHUBP_CNTL: (u8, u32) = (2, 0x07ac);
pub const HUBP2_DCSURF_SURFACE_CONFIG: (u8, u32) = (2, 0x079d);
pub const HUBP2_DCSURF_PRI_VIEWPORT_DIMENSION: (u8, u32) = (2, 0x07a3);
pub const HUBPREQ2_DCSURF_SURFACE_PITCH: (u8, u32) = (2, 0x07bf);
pub const HUBPREQ2_DCSURF_PRIMARY_SURFACE_ADDRESS: (u8, u32) = (2, 0x07c2);
pub const HUBPREQ2_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH: (u8, u32) = (2, 0x07c3);
pub const HUBP3_DCHUBP_CNTL: (u8, u32) = (2, 0x0888);
pub const HUBP3_DCSURF_SURFACE_CONFIG: (u8, u32) = (2, 0x0879);
pub const HUBP3_DCSURF_PRI_VIEWPORT_DIMENSION: (u8, u32) = (2, 0x087f);
pub const HUBPREQ3_DCSURF_SURFACE_PITCH: (u8, u32) = (2, 0x089b);
pub const HUBPREQ3_DCSURF_PRIMARY_SURFACE_ADDRESS: (u8, u32) = (2, 0x089e);
pub const HUBPREQ3_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH: (u8, u32) = (2, 0x089f);

pub const OTG0_OTG_CONTROL_OTG_MASTER_EN: (u32, u32) = (0, 0x00000001);
pub const HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN: (u32, u32) = (0, 0x00000001);
pub const HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH: (u32, u32) = (0, 0x00003fff);
pub const HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT: (u32, u32) = (16, 0x3fff0000);
pub const HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH: (u32, u32) = (0, 0x0000ffff);
