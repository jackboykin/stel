//! OSSSYS 7.0.0 interrupt handler registers, clients and sources.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/oss/osssys_7_0_0_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/oss/osssys_7_0_0_sh_mask.h`
//! - `drivers/gpu/drm/amd/include/soc15_ih_clientid.h`
//! - `drivers/gpu/drm/amd/include/ivsrcid/gfx/irqsrcs_gfx_12_0_0.h`
//! - `drivers/gpu/drm/amd/include/ivsrcid/vcn/irqsrcs_vcn_5_0.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::discovery_defs::OSSSYS_HWID;
use super::super::reg::{Reg, RegField};

pub(crate) const IH_RB_CNTL: Reg = Reg::extracted(OSSSYS_HWID, 0, 0x0080);
pub(crate) const IH_RB_RPTR: Reg = Reg::extracted(OSSSYS_HWID, 0, 0x0081);
pub(crate) const IH_RB_WPTR: Reg = Reg::extracted(OSSSYS_HWID, 0, 0x0082);
pub(crate) const IH_RB_BASE: Reg = Reg::extracted(OSSSYS_HWID, 0, 0x0083);
pub(crate) const IH_RB_BASE_HI: Reg = Reg::extracted(OSSSYS_HWID, 0, 0x0084);
pub(crate) const IH_RB_WPTR_ADDR_HI: Reg = Reg::extracted(OSSSYS_HWID, 0, 0x0085);
pub(crate) const IH_RB_WPTR_ADDR_LO: Reg = Reg::extracted(OSSSYS_HWID, 0, 0x0086);
pub(crate) const IH_DOORBELL_RPTR: Reg = Reg::extracted(OSSSYS_HWID, 0, 0x0087);
pub(crate) const IH_STORM_CLIENT_LIST_CNTL: Reg = Reg::extracted(OSSSYS_HWID, 0, 0x00aa);
pub(crate) const IH_INT_FLOOD_CNTL: Reg = Reg::extracted(OSSSYS_HWID, 0, 0x00d5);
pub(crate) const IH_RB_CNTL_RB_ENABLE: RegField = RegField::extracted(IH_RB_CNTL, 0, 0x00000001);
pub(crate) const IH_RB_CNTL_RB_SIZE: RegField = RegField::extracted(IH_RB_CNTL, 1, 0x0000003e);
pub(crate) const IH_RB_CNTL_WPTR_WRITEBACK_ENABLE: RegField = RegField::extracted(IH_RB_CNTL, 8, 0x00000100);
pub(crate) const IH_RB_CNTL_WPTR_OVERFLOW_ENABLE: RegField = RegField::extracted(IH_RB_CNTL, 16, 0x00010000);
pub(crate) const IH_RB_CNTL_ENABLE_INTR: RegField = RegField::extracted(IH_RB_CNTL, 17, 0x00020000);
pub(crate) const IH_RB_CNTL_MC_SNOOP: RegField = RegField::extracted(IH_RB_CNTL, 20, 0x00100000);
pub(crate) const IH_RB_CNTL_RPTR_REARM: RegField = RegField::extracted(IH_RB_CNTL, 21, 0x00200000);
pub(crate) const IH_RB_CNTL_MC_RO: RegField = RegField::extracted(IH_RB_CNTL, 22, 0x00400000);
pub(crate) const IH_RB_CNTL_MC_VMID: RegField = RegField::extracted(IH_RB_CNTL, 24, 0x0f000000);
pub(crate) const IH_RB_CNTL_MC_SPACE: RegField = RegField::extracted(IH_RB_CNTL, 28, 0x70000000);
pub(crate) const IH_RB_CNTL_WPTR_OVERFLOW_CLEAR: RegField = RegField::extracted(IH_RB_CNTL, 31, 0x80000000);
pub(crate) const IH_RB_WPTR_RB_OVERFLOW: RegField = RegField::extracted(IH_RB_WPTR, 0, 0x00000001);
pub(crate) const IH_DOORBELL_RPTR_OFFSET: RegField = RegField::extracted(IH_DOORBELL_RPTR, 0, 0x03ffffff);
pub(crate) const IH_DOORBELL_RPTR_ENABLE: RegField = RegField::extracted(IH_DOORBELL_RPTR, 28, 0x10000000);
pub(crate) const IH_STORM_CLIENT_LIST_CNTL_CLIENT18_IS_STORM_CLIENT: RegField = RegField::extracted(IH_STORM_CLIENT_LIST_CNTL, 18, 0x00040000);
pub(crate) const IH_INT_FLOOD_CNTL_FLOOD_CNTL_ENABLE: RegField = RegField::extracted(IH_INT_FLOOD_CNTL, 3, 0x00000008);
pub(crate) const SOC15_IH_CLIENTID_DCE: u8 = 0x04;
pub(crate) const SOC21_IH_CLIENTID_GFX: u8 = 0x0a;
pub(crate) const SOC21_IH_CLIENTID_VCN: u8 = 0x10;
#[cfg(any(test, feature = "mock"))]
pub(crate) const SOC21_IH_CLIENTID_GRBM_CP: u8 = 0x14;
pub(crate) const GFX_12_0_0__SRCID__UTCL2_FAULT: u8 = 0x00;
#[cfg(any(test, feature = "mock"))]
pub(crate) const GFX_12_0_0__SRCID__CP_EOP_INTERRUPT: u8 = 0xb5;
pub(crate) const VCN_5_0__SRCID__UVD_ENC_GENERAL_PURPOSE: u8 = 0x77;
