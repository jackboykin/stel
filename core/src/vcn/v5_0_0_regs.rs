//! VCN 5.0.0 registers for power, the memory controller and the unified ring, with the ring's commands, the firmware's memory sizes, the page it shares with the driver and the block's indirect address windows.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/vcn/vcn_5_0_0_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/vcn/vcn_5_0_0_sh_mask.h`
//! - `drivers/gpu/drm/amd/amdgpu/amdgpu_vcn.h`
//! - `drivers/gpu/drm/amd/amdgpu/vcn_v5_0_0.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::discovery_defs::UVD_HWID;
use super::super::reg::{Reg, RegField};

pub(crate) const UVD_MASTINT_EN: Reg = Reg::extracted(UVD_HWID, 1, 0x0121);
pub(crate) const UVD_RB_BASE_LO: Reg = Reg::extracted(UVD_HWID, 1, 0x012a);
pub(crate) const UVD_RB_BASE_HI: Reg = Reg::extracted(UVD_HWID, 1, 0x012b);
pub(crate) const UVD_RB_SIZE: Reg = Reg::extracted(UVD_HWID, 1, 0x012c);
pub(crate) const UVD_STATUS: Reg = Reg::extracted(UVD_HWID, 1, 0x0183);
pub(crate) const UVD_VCPU_CACHE_OFFSET0: Reg = Reg::extracted(UVD_HWID, 1, 0x01c0);
pub(crate) const UVD_VCPU_CACHE_SIZE0: Reg = Reg::extracted(UVD_HWID, 1, 0x01c1);
pub(crate) const UVD_VCPU_CACHE_OFFSET1: Reg = Reg::extracted(UVD_HWID, 1, 0x01c2);
pub(crate) const UVD_VCPU_CACHE_SIZE1: Reg = Reg::extracted(UVD_HWID, 1, 0x01c3);
pub(crate) const UVD_VCPU_CACHE_OFFSET2: Reg = Reg::extracted(UVD_HWID, 1, 0x01c4);
pub(crate) const UVD_VCPU_CACHE_SIZE2: Reg = Reg::extracted(UVD_HWID, 1, 0x01c5);
pub(crate) const UVD_VCPU_NONCACHE_OFFSET0: Reg = Reg::extracted(UVD_HWID, 1, 0x01d2);
pub(crate) const UVD_VCPU_NONCACHE_SIZE0: Reg = Reg::extracted(UVD_HWID, 1, 0x01d3);
pub(crate) const UVD_VCPU_CNTL: Reg = Reg::extracted(UVD_HWID, 1, 0x01d6);
pub(crate) const UVD_LMI_VCPU_NC0_64BIT_BAR_LOW: Reg = Reg::extracted(UVD_HWID, 1, 0x02cb).row(2, 0x0002);
pub(crate) const UVD_LMI_VCPU_NC0_64BIT_BAR_HIGH: Reg = Reg::extracted(UVD_HWID, 1, 0x02cc).row(2, 0x0002);
pub(crate) const UVD_LMI_VCPU_CACHE_64BIT_BAR_LOW: Reg = Reg::extracted(UVD_HWID, 1, 0x02cf);
pub(crate) const UVD_LMI_VCPU_CACHE_64BIT_BAR_HIGH: Reg = Reg::extracted(UVD_HWID, 1, 0x02d0);
pub(crate) const UVD_LMI_VCPU_CACHE1_64BIT_BAR_LOW: Reg = Reg::extracted(UVD_HWID, 1, 0x02fb);
pub(crate) const UVD_LMI_VCPU_CACHE1_64BIT_BAR_HIGH: Reg = Reg::extracted(UVD_HWID, 1, 0x02fc);
pub(crate) const UVD_LMI_VCPU_CACHE2_64BIT_BAR_LOW: Reg = Reg::extracted(UVD_HWID, 1, 0x02ff);
pub(crate) const UVD_LMI_VCPU_CACHE2_64BIT_BAR_HIGH: Reg = Reg::extracted(UVD_HWID, 1, 0x0300);
pub(crate) const UVD_LMI_CTRL2: Reg = Reg::extracted(UVD_HWID, 1, 0x032e);
pub(crate) const UVD_LMI_CTRL: Reg = Reg::extracted(UVD_HWID, 1, 0x0330);
pub(crate) const UVD_POWER_STATUS: Reg = Reg::extracted(UVD_HWID, 1, 0x0002);
pub(crate) const UVD_GFX10_ADDR_CONFIG: Reg = Reg::extracted(UVD_HWID, 1, 0x0042);
pub(crate) const VCN_RB1_DB_CTRL: Reg = Reg::extracted(UVD_HWID, 1, 0x0072);
pub(crate) const VCN_RB_ENABLE: Reg = Reg::extracted(UVD_HWID, 1, 0x0085);
pub(crate) const UVD_RB_RPTR: Reg = Reg::extracted(UVD_HWID, 1, 0x00ac);
pub(crate) const UVD_RB_WPTR: Reg = Reg::extracted(UVD_HWID, 1, 0x00ad);
pub(crate) const UVD_MASTINT_EN_VCPU_EN: RegField = RegField::extracted(UVD_MASTINT_EN, 1, 0x00000002);
pub(crate) const UVD_VCPU_CNTL_CLK_EN: RegField = RegField::extracted(UVD_VCPU_CNTL, 9, 0x00000200);
pub(crate) const UVD_VCPU_CNTL_PRB_TIMEOUT_VAL: RegField = RegField::extracted(UVD_VCPU_CNTL, 20, 0x0ff00000);
pub(crate) const UVD_VCPU_CNTL_BLK_RST: RegField = RegField::extracted(UVD_VCPU_CNTL, 28, 0x10000000);
pub(crate) const UVD_LMI_CTRL2_RE_OFLD_MIF_WR_REQ_NUM: RegField = RegField::extracted(UVD_LMI_CTRL2, 17, 0x01fe0000);
pub(crate) const UVD_LMI_CTRL_WRITE_CLEAN_TIMER: RegField = RegField::extracted(UVD_LMI_CTRL, 0, 0x000000ff);
pub(crate) const UVD_LMI_CTRL_WRITE_CLEAN_TIMER_EN: RegField = RegField::extracted(UVD_LMI_CTRL, 8, 0x00000100);
pub(crate) const UVD_LMI_CTRL_REQ_MODE: RegField = RegField::extracted(UVD_LMI_CTRL, 9, 0x00000200);
pub(crate) const UVD_LMI_CTRL_MASK_MC_URGENT: RegField = RegField::extracted(UVD_LMI_CTRL, 12, 0x00001000);
pub(crate) const UVD_LMI_CTRL_DATA_COHERENCY_EN: RegField = RegField::extracted(UVD_LMI_CTRL, 13, 0x00002000);
pub(crate) const UVD_LMI_CTRL_CRC_RESET: RegField = RegField::extracted(UVD_LMI_CTRL, 14, 0x00004000);
pub(crate) const UVD_LMI_CTRL_VCPU_DATA_COHERENCY_EN: RegField = RegField::extracted(UVD_LMI_CTRL, 21, 0x00200000);
pub(crate) const UVD_POWER_STATUS_UVD_POWER_STATUS: RegField = RegField::extracted(UVD_POWER_STATUS, 0, 0x00000001);
pub(crate) const UVD_POWER_STATUS_UVD_PG_MODE: RegField = RegField::extracted(UVD_POWER_STATUS, 2, 0x00000004);
pub(crate) const UVD_POWER_STATUS_UVD_PG_EN: RegField = RegField::extracted(UVD_POWER_STATUS, 8, 0x00000100);
pub(crate) const VCN_RB1_DB_CTRL_OFFSET: RegField = RegField::extracted(VCN_RB1_DB_CTRL, 2, 0x0ffffffc);
pub(crate) const VCN_RB1_DB_CTRL_EN: RegField = RegField::extracted(VCN_RB1_DB_CTRL, 30, 0x40000000);
pub(crate) const VCN_RB_ENABLE_RB1_EN: RegField = RegField::extracted(VCN_RB_ENABLE, 2, 0x00000004);
pub(crate) const UVD_RB_WPTR_RB_WPTR: RegField = RegField::extracted(UVD_RB_WPTR, 4, 0x007ffff0);
pub(crate) const FW_QUEUE_RING_RESET: u8 = 0x01;
pub(crate) const FW_QUEUE_DPG_HOLD_OFF: u8 = 0x02;
pub(crate) const AMDGPU_VCN_STACK_SIZE: u32 = 0x00020000;
pub(crate) const AMDGPU_VCN_CONTEXT_SIZE: u32 = 0x00080000;
pub(crate) const VCN_ENC_CMD_NO_OP: u32 = 0x00000000;
pub(crate) const VCN_ENC_CMD_END: u32 = 0x00000001;
pub(crate) const VCN_ENC_CMD_IB: u32 = 0x00000002;
pub(crate) const VCN_ENC_CMD_FENCE: u32 = 0x00000003;
pub(crate) const VCN_ENC_CMD_TRAP: u32 = 0x00000004;
#[cfg(any(test, feature = "mock"))]
pub(crate) const VCN_ENC_CMD_REG_WRITE: u32 = 0x0000000b;
#[cfg(any(test, feature = "mock"))]
pub(crate) const VCN_ENC_CMD_REG_WAIT: u32 = 0x0000000c;
pub(crate) const AMDGPU_FW_SHARED_FLAG_0_UNIFIED_QUEUE: u32 = 0x00000004;
pub(crate) const AMDGPU_VCN_SMU_DPM_INTERFACE_FLAG: u32 = 0x00000800;
pub(crate) const UVD_POWER_STATUS__UVD_POWER_STATUS_TILES_OFF: u32 = 0x00000001;
pub(crate) const VCN_VID_SOC_ADDRESS: u32 = 0x0001fc00;
pub(crate) const VCN_AON_SOC_ADDRESS: u32 = 0x0001f800;
pub(crate) const VCN_VID_IP_ADDRESS: u32 = 0x00000000;
pub(crate) const VCN_AON_IP_ADDRESS: u32 = 0x00030000;
pub(crate) const FW_SHARED_SIZE: u64 = 0x0000000000000214;
pub(crate) const FW_SHARED_PRESENT_FLAG_0: u64 = 0x0000000000000000;
pub(crate) const FW_SHARED_SQ_IS_ENABLED: u64 = 0x0000000000000010;
pub(crate) const FW_SHARED_SQ_QUEUE_MODE: u64 = 0x0000000000000011;
