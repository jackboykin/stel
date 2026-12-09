//! PSP TOC/SOS binary entry types, firmware header layouts, what the display microcontroller's image says of itself, and kicker PCI list.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/amdgpu/amdgpu_ucode.h`
//! - `drivers/gpu/drm/amd/display/dmub/dmub_srv.h`
//! - `drivers/gpu/drm/amd/display/dmub/inc/dmub_cmd.h`
//! - `drivers/gpu/drm/amd/amdgpu/amdgpu_ucode.c`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

pub const PSP_FW_TYPE_PSP_SOS: u32 = 0x00000001;
pub const PSP_FW_TYPE_PSP_SYS_DRV: u32 = 0x00000002;
pub const PSP_FW_TYPE_PSP_KDB: u32 = 0x00000003;
pub const PSP_FW_TYPE_PSP_TOC: u32 = 0x00000004;
pub const PSP_FW_TYPE_PSP_SPL: u32 = 0x00000005;
pub const PSP_FW_TYPE_PSP_RL: u32 = 0x00000006;
pub const PSP_FW_TYPE_PSP_SOC_DRV: u32 = 0x00000007;
pub const PSP_FW_TYPE_PSP_INTF_DRV: u32 = 0x00000008;
pub const PSP_FW_TYPE_PSP_DBG_DRV: u32 = 0x00000009;
pub const PSP_FW_TYPE_PSP_RAS_DRV: u32 = 0x0000000a;
pub const PSP_FW_TYPE_PSP_IPKEYMGR_DRV: u32 = 0x0000000b;

pub const PSP_HEADER_BYTES_256: usize = 0x00000100;
pub const PSP_FOOTER_BYTES_256: usize = 0x00000100;

pub const DMUB_FW_META_MAGIC: u32 = 0x444d5542;

pub const KICKER_DEVICES: &[(u16, u8)] = &[
    (0x744b, 0x00),
    (0x7551, 0xc8),
];

pub const COMMON_HDR_SIZE: usize = 32;
pub const COMMON_HDR_SIZE_BYTES: usize = 0;
pub const COMMON_HDR_HEADER_SIZE_BYTES: usize = 4;
pub const COMMON_HDR_HEADER_VERSION_MAJOR: usize = 8;
pub const COMMON_HDR_HEADER_VERSION_MINOR: usize = 10;
pub const COMMON_HDR_IP_VERSION_MAJOR: usize = 12;
pub const COMMON_HDR_IP_VERSION_MINOR: usize = 14;
pub const COMMON_HDR_UCODE_VERSION: usize = 16;
pub const COMMON_HDR_UCODE_SIZE_BYTES: usize = 20;
pub const COMMON_HDR_UCODE_ARRAY_OFFSET_BYTES: usize = 24;
pub const COMMON_HDR_CRC32: usize = 28;
pub const PSP_BIN_DESC_SIZE: usize = 16;
pub const PSP_BIN_DESC_FW_TYPE: usize = 0;
pub const PSP_BIN_DESC_FW_VERSION: usize = 4;
pub const PSP_BIN_DESC_OFFSET_BYTES: usize = 8;
pub const PSP_BIN_DESC_SIZE_BYTES: usize = 12;
pub const PSP_HDR_V2_0_PSP_FW_BIN_COUNT: usize = 32;
pub const PSP_HDR_V2_0_PSP_FW_BIN: usize = 36;
pub const PSP_HDR_V2_1_PSP_FW_BIN_COUNT: usize = 32;
pub const PSP_HDR_V2_1_PSP_FW_BIN: usize = 40;
pub const SDMA_HDR_V2_0_CTX_UCODE_SIZE_BYTES: usize = 36;
pub const SDMA_HDR_V2_0_CTL_UCODE_OFFSET: usize = 48;
pub const SDMA_HDR_V2_0_CTL_UCODE_SIZE_BYTES: usize = 52;
pub const SDMA_HDR_V3_0_UCODE_OFFSET_BYTES: usize = 36;
pub const SDMA_HDR_V3_0_UCODE_SIZE_BYTES: usize = 40;
pub const IMU_HDR_V1_0_IMU_IRAM_UCODE_SIZE_BYTES: usize = 32;
pub const IMU_HDR_V1_0_IMU_DRAM_UCODE_SIZE_BYTES: usize = 40;
pub const RLC_HDR_V2_1_SAVE_RESTORE_LIST_GPM_SIZE_BYTES: usize = 132;
pub const RLC_HDR_V2_1_SAVE_RESTORE_LIST_GPM_OFFSET_BYTES: usize = 136;
pub const RLC_HDR_V2_1_SAVE_RESTORE_LIST_SRM_SIZE_BYTES: usize = 148;
pub const RLC_HDR_V2_1_SAVE_RESTORE_LIST_SRM_OFFSET_BYTES: usize = 152;
pub const RLC_HDR_V2_2_RLC_IRAM_UCODE_SIZE_BYTES: usize = 156;
pub const RLC_HDR_V2_2_RLC_IRAM_UCODE_OFFSET_BYTES: usize = 160;
pub const RLC_HDR_V2_2_RLC_DRAM_UCODE_SIZE_BYTES: usize = 164;
pub const RLC_HDR_V2_2_RLC_DRAM_UCODE_OFFSET_BYTES: usize = 168;
pub const GFX_HDR_V2_0_UCODE_SIZE_BYTES: usize = 36;
pub const GFX_HDR_V2_0_UCODE_OFFSET_BYTES: usize = 40;
pub const GFX_HDR_V2_0_DATA_SIZE_BYTES: usize = 44;
pub const GFX_HDR_V2_0_DATA_OFFSET_BYTES: usize = 48;
pub const GFX_HDR_V2_0_UCODE_START_ADDR_LO: usize = 52;
pub const GFX_HDR_V2_0_UCODE_START_ADDR_HI: usize = 56;
pub const MES_HDR_V1_0_MES_UCODE_VERSION: usize = 32;
pub const MES_HDR_V1_0_MES_UCODE_SIZE_BYTES: usize = 36;
pub const MES_HDR_V1_0_MES_UCODE_OFFSET_BYTES: usize = 40;
pub const MES_HDR_V1_0_MES_UCODE_DATA_SIZE_BYTES: usize = 48;
pub const MES_HDR_V1_0_MES_UCODE_DATA_OFFSET_BYTES: usize = 52;
pub const MES_HDR_V1_0_MES_UC_START_ADDR_LO: usize = 56;
pub const MES_HDR_V1_0_MES_UC_START_ADDR_HI: usize = 60;
pub const MES_HDR_V1_0_MES_DATA_START_ADDR_LO: usize = 64;
pub const MES_HDR_V1_0_MES_DATA_START_ADDR_HI: usize = 68;
pub const DMCUB_HDR_V1_0_INST_CONST_BYTES: usize = 32;
pub const DMCUB_HDR_V1_0_BSS_DATA_BYTES: usize = 36;

pub const DMUB_FW_META_MAGIC_VALUE: usize = 0;
pub const DMUB_FW_META_FW_REGION_SIZE: usize = 4;
pub const DMUB_FW_META_TRACE_BUFFER_SIZE: usize = 8;
pub const DMUB_FW_META_FW_VERSION: usize = 12;
pub const DMUB_FW_META_SHARED_STATE_SIZE: usize = 20;
pub const DMUB_FW_META_SIZE: usize = 64;
