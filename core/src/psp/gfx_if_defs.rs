//! PSP bootloader commands, mailbox masks, KM ring command IDs, and firmware types.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/amdgpu/amdgpu_psp.h`
//! - `drivers/gpu/drm/amd/amdgpu/psp_gfx_if.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

pub(crate) const MBOX_STATUS_MASK: u32 = 0x0000ffff;
pub(crate) const MBOX_READY_FLAG: u32 = 0x80000000;
pub(crate) const MBOX_TOS_READY_FLAG: u32 = 0x80000000;
pub(crate) const MBOX_TOS_READY_MASK: u32 = 0x8000ffff;
pub(crate) const MBOX_TOS_RESP_FLAG: u32 = 0x80000000;
pub(crate) const MBOX_TOS_RESP_MASK: u32 = 0x8000ffff;
pub(crate) const PSP_BL__LOAD_SYSDRV: u32 = 0x00010000;
pub(crate) const PSP_BL__LOAD_SOSDRV: u32 = 0x00020000;
pub(crate) const PSP_BL__LOAD_KEY_DATABASE: u32 = 0x00080000;
pub(crate) const PSP_BL__LOAD_SOCDRV: u32 = 0x000b0000;
pub(crate) const PSP_BL__LOAD_HADDRV: u32 = 0x000c0000;
pub(crate) const PSP_BL__LOAD_INTFDRV: u32 = 0x000d0000;
pub(crate) const PSP_BL__LOAD_RASDRV: u32 = 0x000e0000;
pub(crate) const PSP_BL__LOAD_IPKEYMGRDRV: u32 = 0x000f0000;
pub(crate) const PSP_BL__LOAD_TOS_SPL_TABLE: u32 = 0x10000000;
pub(crate) const PSP_RING_TYPE__KM: u32 = 0x00000002;
pub(crate) const GFX_CTRL_CMD_ID_DESTROY_RINGS: u32 = 0x00030000;
pub(crate) const GFX_CMD_ID_LOAD_IP_FW: u32 = 0x00000006;
pub(crate) const GFX_CMD_ID_LOAD_TOC: u32 = 0x00000020;
pub(crate) const GFX_CMD_ID_AUTOLOAD_RLC: u32 = 0x00000021;
pub(crate) const GFX_CMD_ID_FB_FW_RESERV_ADDR: u32 = 0x00000050;
pub(crate) const GFX_CMD_ID_FB_FW_RESERV_EXT_ADDR: u32 = 0x00000051;
pub(crate) const GFX_FW_TYPE_RLC_G: u32 = 0x00000008;
pub(crate) const GFX_FW_TYPE_VCN: u32 = 0x0000000d;
pub(crate) const GFX_FW_TYPE_SMU: u32 = 0x00000012;
pub(crate) const GFX_FW_TYPE_RLC_RESTORE_LIST_GPM_MEM: u32 = 0x00000014;
pub(crate) const GFX_FW_TYPE_RLC_RESTORE_LIST_SRM_MEM: u32 = 0x00000015;
pub(crate) const GFX_FW_TYPE_RLC_IRAM: u32 = 0x0000001a;
pub(crate) const GFX_FW_TYPE_CP_MES: u32 = 0x00000021;
pub(crate) const GFX_FW_TYPE_MES_STACK: u32 = 0x00000022;
pub(crate) const GFX_FW_TYPE_RLC_DRAM_BOOT: u32 = 0x00000030;
pub(crate) const GFX_FW_TYPE_VCN0_RAM: u32 = 0x00000031;
pub(crate) const GFX_FW_TYPE_DMUB: u32 = 0x00000033;
pub(crate) const GFX_FW_TYPE_REG_LIST: u32 = 0x00000043;
pub(crate) const GFX_FW_TYPE_IMU_I: u32 = 0x00000044;
pub(crate) const GFX_FW_TYPE_IMU_D: u32 = 0x00000045;
pub(crate) const GFX_FW_TYPE_SDMA_UCODE_TH0: u32 = 0x00000047;
pub(crate) const GFX_FW_TYPE_CP_MES_KIQ: u32 = 0x00000051;
pub(crate) const GFX_FW_TYPE_MES_KIQ_STACK: u32 = 0x00000052;
pub(crate) const GFX_FW_TYPE_RS64_PFP: u32 = 0x00000057;
pub(crate) const GFX_FW_TYPE_RS64_ME: u32 = 0x00000058;
pub(crate) const GFX_FW_TYPE_RS64_MEC: u32 = 0x00000059;
pub(crate) const GFX_FW_TYPE_RS64_PFP_P0_STACK: u32 = 0x0000005a;
pub(crate) const GFX_FW_TYPE_RS64_ME_P0_STACK: u32 = 0x0000005c;
pub(crate) const GFX_FW_TYPE_RS64_MEC_P0_STACK: u32 = 0x0000005e;
pub(crate) const GFX_FW_TYPE_RS64_MEC_P1_STACK: u32 = 0x0000005f;
pub(crate) const PSP_CMD_RESP_CMD_ID: u64 = 0x0000000000000008;
pub(crate) const PSP_CMD_RESP_LOAD_TOC_SIZE: u64 = 0x0000000000000024;
pub(crate) const PSP_CMD_RESP_LOAD_IP_FW_ADDR_HI: u64 = 0x0000000000000020;
pub(crate) const PSP_CMD_RESP_LOAD_IP_FW_SIZE: u64 = 0x0000000000000024;
pub(crate) const PSP_CMD_RESP_RESP_TMR_SIZE: u64 = 0x0000000000000370;
pub(crate) const PSP_CMD_RESP_LOAD_IP_FW_ADDR_LO: u64 = 0x000000000000001c;
pub(crate) const PSP_CMD_RESP_LOAD_TOC_ADDR_HI: u64 = 0x0000000000000020;
pub(crate) const PSP_CMD_RESP_RESP_FW_RESERV_HI: u64 = 0x00000000000003a0;
pub(crate) const PSP_CMD_RESP_RESP_FW_RESERV_LO: u64 = 0x00000000000003a4;
pub(crate) const PSP_CMD_RESP_LOAD_TOC_ADDR_LO: u64 = 0x000000000000001c;
pub(crate) const PSP_CMD_RESP_RESP_FW_RESERV_SIZE: u64 = 0x00000000000003a8;
pub(crate) const PSP_CMD_RESP_LOAD_IP_FW_TYPE: u64 = 0x0000000000000028;
pub(crate) const PSP_CMD_RESP_SIZE: u64 = 0x0000000000000400;
pub(crate) const PSP_CMD_RESP_RESP_STATUS: u64 = 0x0000000000000360;
pub(crate) const PSP_RB_FRAME_FENCE_ADDR_HI: u64 = 0x0000000000000010;
pub(crate) const PSP_RB_FRAME_SIZE: u64 = 0x0000000000000040;
pub(crate) const PSP_RB_FRAME_FENCE_ADDR_LO: u64 = 0x000000000000000c;
pub(crate) const PSP_RB_FRAME_FENCE_VALUE: u64 = 0x0000000000000014;
pub(crate) const PSP_RB_FRAME_CMD_BUF_ADDR_HI: u64 = 0x0000000000000004;
pub(crate) const PSP_RB_FRAME_CMD_BUF_ADDR_LO: u64 = 0x0000000000000000;
