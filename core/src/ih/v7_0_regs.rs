//! OSSSYS 7.0.0 interrupt handler registers.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/oss/osssys_7_0_0_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/oss/osssys_7_0_0_sh_mask.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

#![allow(dead_code)]

pub const IH_RB_CNTL: (u8, u32) = (0, 0x0080);
pub const IH_RB_BASE: (u8, u32) = (0, 0x0083);
pub const IH_RB_BASE_HI: (u8, u32) = (0, 0x0084);
pub const IH_RB_RPTR: (u8, u32) = (0, 0x0081);
pub const IH_RB_WPTR: (u8, u32) = (0, 0x0082);
pub const IH_RB_WPTR_ADDR_LO: (u8, u32) = (0, 0x0086);
pub const IH_RB_WPTR_ADDR_HI: (u8, u32) = (0, 0x0085);
pub const IH_DOORBELL_RPTR: (u8, u32) = (0, 0x0087);
pub const IH_CNTL2: (u8, u32) = (0, 0x00c1);
pub const IH_CHICKEN: (u8, u32) = (0, 0x018a);
pub const IH_STORM_CLIENT_LIST_CNTL: (u8, u32) = (0, 0x00aa);
pub const IH_INT_FLOOD_CNTL: (u8, u32) = (0, 0x00d5);

pub const IH_RB_CNTL_RB_ENABLE: (u32, u32) = (0, 0x00000001);
pub const IH_RB_CNTL_RB_SIZE: (u32, u32) = (1, 0x0000003e);
pub const IH_RB_CNTL_WPTR_WRITEBACK_ENABLE: (u32, u32) = (8, 0x00000100);
pub const IH_RB_CNTL_WPTR_OVERFLOW_CLEAR: (u32, u32) = (31, 0x80000000);
pub const IH_RB_CNTL_WPTR_OVERFLOW_ENABLE: (u32, u32) = (16, 0x00010000);
pub const IH_RB_CNTL_MC_SPACE: (u32, u32) = (28, 0x70000000);
pub const IH_RB_CNTL_MC_SNOOP: (u32, u32) = (20, 0x00100000);
pub const IH_RB_CNTL_MC_RO: (u32, u32) = (22, 0x00400000);
pub const IH_RB_CNTL_MC_VMID: (u32, u32) = (24, 0x0f000000);
pub const IH_RB_CNTL_ENABLE_INTR: (u32, u32) = (17, 0x00020000);
pub const IH_RB_CNTL_RPTR_REARM: (u32, u32) = (21, 0x00200000);
pub const IH_RB_WPTR_RB_OVERFLOW: (u32, u32) = (0, 0x00000001);
pub const IH_DOORBELL_RPTR_OFFSET: (u32, u32) = (0, 0x03ffffff);
pub const IH_DOORBELL_RPTR_ENABLE: (u32, u32) = (28, 0x10000000);
pub const IH_CHICKEN_MC_SPACE_GPA_ENABLE: (u32, u32) = (4, 0x00000010);
pub const IH_STORM_CLIENT_LIST_CNTL_CLIENT18_IS_STORM_CLIENT: (u32, u32) = (18, 0x00040000);
pub const IH_INT_FLOOD_CNTL_FLOOD_CNTL_ENABLE: (u32, u32) = (3, 0x00000008);
