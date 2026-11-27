//! MP0/MPASP 14.0.2/14.0.3 mailbox registers and MP1 firmware status SMN address.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/mp/mp_14_0_2_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/mp/mp_14_0_2_sh_mask.h`
//! - `drivers/gpu/drm/amd/pm/swsmu/inc/smu_v14_0.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

#![allow(dead_code)]

pub const MPASP_SMN_C2PMSG_33: (u8, u32) = (0, 0x0061);
pub const MPASP_SMN_C2PMSG_35: (u8, u32) = (0, 0x0063);
pub const MPASP_SMN_C2PMSG_36: (u8, u32) = (0, 0x0064);
pub const MPASP_SMN_C2PMSG_64: (u8, u32) = (0, 0x0080);
pub const MPASP_SMN_C2PMSG_67: (u8, u32) = (0, 0x0083);
pub const MPASP_SMN_C2PMSG_69: (u8, u32) = (0, 0x0085);
pub const MPASP_SMN_C2PMSG_70: (u8, u32) = (0, 0x0086);
pub const MPASP_SMN_C2PMSG_71: (u8, u32) = (0, 0x0087);
pub const MPASP_SMN_C2PMSG_81: (u8, u32) = (0, 0x0091);
pub const MP1_SMN_C2PMSG_53: (u8, u32) = (1, 0x0075);
pub const MP1_SMN_C2PMSG_54: (u8, u32) = (1, 0x0076);
pub const MP1_SMN_C2PMSG_66: (u8, u32) = (1, 0x0082);
pub const MP1_SMN_C2PMSG_75: (u8, u32) = (1, 0x008b);
pub const MP1_SMN_C2PMSG_82: (u8, u32) = (1, 0x0092);
pub const MP1_SMN_C2PMSG_90: (u8, u32) = (1, 0x009a);

pub const MP1_CRU1_MP1_FIRMWARE_FLAGS_INTERRUPTS_ENABLED: (u32, u32) = (0, 0x00000001);

pub const MP1_PUBLIC: u32 = 0x03b00000;
pub const SMNMP1_FIRMWARE_FLAGS: u32 = 0x03010024;
