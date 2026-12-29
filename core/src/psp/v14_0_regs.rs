//! MP0/MPASP 14.0.2/14.0.3 mailbox registers and MP1 firmware status SMN address.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/mp/mp_14_0_2_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/mp/mp_14_0_2_sh_mask.h`
//! - `drivers/gpu/drm/amd/pm/swsmu/inc/smu_v14_0.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::discovery_defs::{MP0_HWID, MP1_HWID};
use super::super::reg::{Reg, RegField};

pub(crate) const MP1_SMN_C2PMSG_51: Reg = Reg::extracted(MP1_HWID, 1, 0x0073);
pub(crate) const MP1_SMN_C2PMSG_52: Reg = Reg::extracted(MP1_HWID, 1, 0x0074);
pub(crate) const MP1_SMN_C2PMSG_53: Reg = Reg::extracted(MP1_HWID, 1, 0x0075);
pub(crate) const MP1_SMN_C2PMSG_54: Reg = Reg::extracted(MP1_HWID, 1, 0x0076);
pub(crate) const MP1_SMN_C2PMSG_66: Reg = Reg::extracted(MP1_HWID, 1, 0x0082);
pub(crate) const MP1_SMN_C2PMSG_74: Reg = Reg::extracted(MP1_HWID, 1, 0x008a);
pub(crate) const MP1_SMN_C2PMSG_75: Reg = Reg::extracted(MP1_HWID, 1, 0x008b);
pub(crate) const MP1_SMN_C2PMSG_82: Reg = Reg::extracted(MP1_HWID, 1, 0x0092);
pub(crate) const MP1_SMN_C2PMSG_90: Reg = Reg::extracted(MP1_HWID, 1, 0x009a);
pub(crate) const MPASP_SMN_C2PMSG_33: Reg = Reg::extracted(MP0_HWID, 0, 0x0061);
pub(crate) const MPASP_SMN_C2PMSG_35: Reg = Reg::extracted(MP0_HWID, 0, 0x0063);
pub(crate) const MPASP_SMN_C2PMSG_36: Reg = Reg::extracted(MP0_HWID, 0, 0x0064);
pub(crate) const MPASP_SMN_C2PMSG_64: Reg = Reg::extracted(MP0_HWID, 0, 0x0080);
pub(crate) const MPASP_SMN_C2PMSG_67: Reg = Reg::extracted(MP0_HWID, 0, 0x0083);
pub(crate) const MPASP_SMN_C2PMSG_69: Reg = Reg::extracted(MP0_HWID, 0, 0x0085);
pub(crate) const MPASP_SMN_C2PMSG_70: Reg = Reg::extracted(MP0_HWID, 0, 0x0086);
pub(crate) const MPASP_SMN_C2PMSG_71: Reg = Reg::extracted(MP0_HWID, 0, 0x0087);
pub(crate) const MPASP_SMN_C2PMSG_81: Reg = Reg::extracted(MP0_HWID, 0, 0x0091);
pub(crate) const MP1_CRU1_MP1_FIRMWARE_FLAGS: Reg = Reg::extracted(MP1_HWID, 7, 0x4009);
pub(crate) const MP1_CRU1_MP1_FIRMWARE_FLAGS_INTERRUPTS_ENABLED: RegField = RegField::extracted(MP1_CRU1_MP1_FIRMWARE_FLAGS, 0, 0x00000001);
pub(crate) const MP1_PUBLIC: u32 = 0x03b00000;
pub(crate) const SMNMP1_FIRMWARE_FLAGS: u32 = 0x03010024;
