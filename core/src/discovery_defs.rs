//! IP discovery signatures, table indices, hardware IP IDs, and table layouts.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/discovery.h`
//! - `drivers/gpu/drm/amd/amdgpu/amdgpu_discovery.h`
//! - `drivers/gpu/drm/amd/include/soc15_hw_ip.h`
//! - `drivers/gpu/drm/amd/amdgpu/amdgpu_discovery.c`
//! - `drivers/gpu/drm/amd/include/asic_reg/bif/bif_4_1_d.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::reg::{Field, RegAt};

pub const BINARY_SIGNATURE: u32 = 0x28211407;
pub const DISCOVERY_TABLE_SIGNATURE: u32 = 0x53445049;
pub const GC_TABLE_ID: u32 = 0x00004347;
pub const IP_DISCOVERY: u32 = 0x00000000;
pub const GC: u32 = 0x00000001;

pub const DISCOVERY_TMR_SIZE: u64 = 0x0000000000002800;
pub const DISCOVERY_TMR_OFFSET: u64 = 0x0000000000010000;

pub const MP1_HWID: u16 = 0x0001;
pub const THM_HWID: u16 = 0x0003;
pub const SMUIO_HWID: u16 = 0x0004;
pub const GC_HWID: u16 = 0x000b;
pub const UVD_HWID: u16 = 0x000c;
pub const DMU_HWID: u16 = 0x010f;
pub const MMHUB_HWID: u16 = 0x0022;
pub const ATHUB_HWID: u16 = 0x0023;
pub const OSSSYS_HWID: u16 = 0x0028;
pub const HDP_HWID: u16 = 0x0029;
pub const SDMA0_HWID: u16 = 0x002a;
pub const SDMA1_HWID: u16 = 0x002b;
pub const DF_HWID: u16 = 0x002e;
pub const PCIE_HWID: u16 = 0x0046;
pub const LSDMA_HWID: u16 = 0x005b;
pub const NBIF_HWID: u16 = 0x006c;
pub const UMC_HWID: u16 = 0x0096;
pub const MP0_HWID: u16 = 0x00ff;

pub const MMRCC_CONFIG_MEMSIZE: RegAt = RegAt::extracted(0x00000de3);
pub const MMMP0_SMN_C2PMSG_33: RegAt = RegAt::extracted(0x00016061);
pub const MMDRIVER_SCRATCH_0: RegAt = RegAt::extracted(0x00000094);
pub const MMDRIVER_SCRATCH_1: RegAt = RegAt::extracted(0x00000095);
pub const MMDRIVER_SCRATCH_2: RegAt = RegAt::extracted(0x00000096);

pub const MM_INDEX: RegAt = RegAt::extracted(0x00000000);
pub const MM_INDEX_HI: RegAt = RegAt::extracted(0x00000006);
pub const MM_DATA: RegAt = RegAt::extracted(0x00000001);

pub const BINARY_HDR_SIZE: usize = 60;
pub const BINARY_HDR_BINARY_SIGNATURE: usize = 0;
pub const BINARY_HDR_VERSION_MAJOR: usize = 4;
pub const BINARY_HDR_VERSION_MINOR: usize = 6;
pub const BINARY_HDR_BINARY_CHECKSUM: usize = 8;
pub const BINARY_HDR_BINARY_SIZE: usize = 10;
pub const BINARY_HDR_TABLE_LIST: usize = 12;
pub const BINARY_HDR_V2_NUM_TABLES: usize = 12;
pub const BINARY_HDR_V2_TABLE_LIST: usize = 16;
pub const TABLE_INFO_SIZE: usize = 8;
pub const TABLE_INFO_OFFSET: usize = 0;
pub const TABLE_INFO_CHECKSUM: usize = 2;
pub const TABLE_INFO_TABLE_SIZE: usize = 4;
pub const IP_DISCOVERY_HDR_SIZE: usize = 80;
pub const IP_DISCOVERY_HDR_SIGNATURE: usize = 0;
pub const IP_DISCOVERY_HDR_VERSION: usize = 4;
pub const IP_DISCOVERY_HDR_TABLE_SIZE: usize = 6;
pub const IP_DISCOVERY_HDR_NUM_DIES: usize = 12;
pub const IP_DISCOVERY_HDR_DIE_INFO: usize = 14;
pub const IP_DISCOVERY_HDR_FLAGS: usize = 78;
pub const IP_DISCOVERY_HDR_BASE_ADDR_64_BIT: Field = Field::extracted(16, 0x00010000);
pub const IP_DISCOVERY_HDR_BASE_ADDR_64_BIT_WORD: usize = 76;
pub const DIE_INFO_SIZE: usize = 4;
pub const DIE_INFO_DIE_ID: usize = 0;
pub const DIE_INFO_DIE_OFFSET: usize = 2;
pub const DIE_HDR_SIZE: usize = 4;
pub const DIE_HDR_DIE_ID: usize = 0;
pub const DIE_HDR_NUM_IPS: usize = 2;
pub const IP_V4_SIZE: usize = 8;
pub const IP_V4_HW_ID: usize = 0;
pub const IP_V4_INSTANCE_NUMBER: usize = 2;
pub const IP_V4_NUM_BASE_ADDRESS: usize = 3;
pub const IP_V4_MAJOR: usize = 4;
pub const IP_V4_MINOR: usize = 5;
pub const IP_V4_REVISION: usize = 6;
pub const IP_V4_BASE_ADDRESS: usize = 8;
pub const GPU_INFO_HDR_SIZE: usize = 12;
pub const GPU_INFO_HDR_TABLE_ID: usize = 0;
pub const GPU_INFO_HDR_VERSION_MAJOR: usize = 4;
pub const GPU_INFO_HDR_VERSION_MINOR: usize = 6;
pub const GPU_INFO_HDR_TABLE_SIZE: usize = 8;
pub const GC_INFO_V1_SIZE: usize = 88;
pub const GC_INFO_V1_NUM_SE: usize = 12;
pub const GC_INFO_V1_NUM_WGP0_PER_SA: usize = 16;
pub const GC_INFO_V1_NUM_WGP1_PER_SA: usize = 20;
pub const GC_INFO_V1_NUM_RB_PER_SE: usize = 24;
pub const GC_INFO_V1_WAVE_SIZE: usize = 56;
pub const GC_INFO_V1_MAX_WAVES_PER_SIMD: usize = 60;
pub const GC_INFO_V1_LDS_SIZE: usize = 68;
pub const GC_INFO_V1_NUM_SA_PER_SE: usize = 76;
pub const GC_INFO_V2_SIZE: usize = 80;
pub const GC_INFO_V2_NUM_SE: usize = 12;
pub const GC_INFO_V2_NUM_CU_PER_SH: usize = 16;
pub const GC_INFO_V2_NUM_SH_PER_SE: usize = 20;
pub const GC_INFO_V2_NUM_RB_PER_SE: usize = 24;
pub const GC_INFO_V2_WAVE_SIZE: usize = 56;
pub const GC_INFO_V2_MAX_WAVES_PER_SIMD: usize = 60;
pub const GC_INFO_V2_LDS_SIZE: usize = 68;
