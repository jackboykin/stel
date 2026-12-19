//! MES 12 scheduler API opcodes, version mask, queue types, priority levels, and compiled packet layouts/bitfields.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/amdgpu/amdgpu_mes.h`
//! - `drivers/gpu/drm/amd/include/mes_v12_api_def.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::reg::Field;

pub const AMDGPU_MES_VERSION_MASK: u32 = 0x00000fff;

pub const API_FRAME_SIZE_IN_DWORDS: u32 = 0x00000040;
pub const MES_API_TYPE_SCHEDULER: u32 = 0x00000001;
pub const MES_SCH_API_SET_HW_RSRC: u32 = 0x00000000;
pub const MES_SCH_API_ADD_QUEUE: u32 = 0x00000002;
pub const MES_SCH_API_REMOVE_QUEUE: u32 = 0x00000003;
pub const MES_SCH_API_SUSPEND: u32 = 0x00000006;
pub const MES_SCH_API_RESUME: u32 = 0x00000007;
pub const MES_SCH_API_RESET: u32 = 0x00000008;
pub const MES_SCH_API_QUERY_SCHEDULER_STATUS: u32 = 0x0000000b;
pub const MES_SCH_API_SET_HW_RSRC_1: u32 = 0x00000013;
pub const MES_SCH_API_INV_TLBS: u32 = 0x00000014;
pub const MES_QUEUE_TYPE_GFX: u32 = 0x00000000;
pub const MES_QUEUE_TYPE_COMPUTE: u32 = 0x00000001;
pub const MES_QUEUE_TYPE_SCHQ: u32 = 0x00000003;
pub const AMD_PRIORITY_LEVEL_LOW: u32 = 0x00000000;
pub const AMD_PRIORITY_LEVEL_NORMAL: u32 = 0x00000001;

pub const MES_API_HEADER_TYPE: Field = Field::extracted(0, 0x0000000f);
pub const MES_API_HEADER_TYPE_WORD: usize = 0;
pub const MES_API_HEADER_OPCODE: Field = Field::extracted(4, 0x00000ff0);
pub const MES_API_HEADER_OPCODE_WORD: usize = 0;
pub const MES_API_HEADER_DWSIZE: Field = Field::extracted(12, 0x000ff000);
pub const MES_API_HEADER_DWSIZE_WORD: usize = 0;
pub const MES_SET_HW_RSRC_SIZE: usize = 256;
pub const MES_SET_HW_RSRC_VMID_MASK_MMHUB: usize = 4;
pub const MES_SET_HW_RSRC_VMID_MASK_GFXHUB: usize = 8;
pub const MES_SET_HW_RSRC_COMPUTE_HQD_MASK: usize = 20;
pub const MES_SET_HW_RSRC_GFX_HQD_MASK: usize = 52;
pub const MES_SET_HW_RSRC_AGGREGATED_DOORBELLS: usize = 68;
pub const MES_SET_HW_RSRC_G_SCH_CTX_GPU_MC_PTR: usize = 88;
pub const MES_SET_HW_RSRC_QUERY_STATUS_FENCE_GPU_MC_PTR: usize = 96;
pub const MES_SET_HW_RSRC_GC_BASE: usize = 104;
pub const MES_SET_HW_RSRC_MMHUB_BASE: usize = 136;
pub const MES_SET_HW_RSRC_OSSSYS_BASE: usize = 168;
pub const MES_SET_HW_RSRC_API_STATUS: usize = 200;
pub const MES_SET_HW_RSRC_FLAGS: usize = 216;
pub const MES_SET_HW_RSRC_OVERSUBSCRIPTION_TIMER: usize = 220;
pub const MES_SET_HW_RSRC_DOORBELL_INFO: usize = 224;
pub const MES_SET_HW_RSRC_OS_TDR_TIMEOUT_IN_SEC: usize = 248;
pub const MES_SET_HW_RSRC_DISABLE_RESET: Field = Field::extracted(0, 0x00000001);
pub const MES_SET_HW_RSRC_DISABLE_RESET_WORD: usize = 216;
pub const MES_SET_HW_RSRC_USE_DIFFERENT_VMID_COMPUTE: Field = Field::extracted(1, 0x00000002);
pub const MES_SET_HW_RSRC_USE_DIFFERENT_VMID_COMPUTE_WORD: usize = 216;
pub const MES_SET_HW_RSRC_DISABLE_MES_LOG: Field = Field::extracted(2, 0x00000004);
pub const MES_SET_HW_RSRC_DISABLE_MES_LOG_WORD: usize = 216;
pub const MES_SET_HW_RSRC_ENABLE_LEVEL_PROCESS_QUANTUM_CHECK: Field = Field::extracted(6, 0x00000040);
pub const MES_SET_HW_RSRC_ENABLE_LEVEL_PROCESS_QUANTUM_CHECK_WORD: usize = 216;
pub const MES_SET_HW_RSRC_ENABLE_REG_ACTIVE_POLL: Field = Field::extracted(10, 0x00000400);
pub const MES_SET_HW_RSRC_ENABLE_REG_ACTIVE_POLL_WORD: usize = 216;
pub const MES_SET_HW_RSRC_UNMAPPED_DOORBELL_HANDLING: Field = Field::extracted(19, 0x00180000);
pub const MES_SET_HW_RSRC_UNMAPPED_DOORBELL_HANDLING_WORD: usize = 216;
pub const MES_SET_HW_RSRC_1_SIZE: usize = 256;
pub const MES_SET_HW_RSRC_1_API_STATUS: usize = 8;
pub const MES_SET_HW_RSRC_1_TIMESTAMP: usize = 24;
pub const MES_SET_HW_RSRC_1_MES_KIQ_UNMAP_TIMEOUT: usize = 52;
pub const MES_SET_HW_RSRC_1_CLEANER_SHADER_FENCE_MC_ADDR: usize = 64;
pub const MES_ADD_QUEUE_SIZE: usize = 256;
pub const MES_ADD_QUEUE_PROCESS_ID: usize = 4;
pub const MES_ADD_QUEUE_PAGE_TABLE_BASE_ADDR: usize = 8;
pub const MES_ADD_QUEUE_PROCESS_VA_END: usize = 24;
pub const MES_ADD_QUEUE_PROCESS_QUANTUM: usize = 32;
pub const MES_ADD_QUEUE_PROCESS_CONTEXT_ADDR: usize = 40;
pub const MES_ADD_QUEUE_GANG_QUANTUM: usize = 48;
pub const MES_ADD_QUEUE_GANG_CONTEXT_ADDR: usize = 56;
pub const MES_ADD_QUEUE_INPROCESS_GANG_PRIORITY: usize = 64;
pub const MES_ADD_QUEUE_GANG_GLOBAL_PRIORITY_LEVEL: usize = 68;
pub const MES_ADD_QUEUE_DOORBELL_OFFSET: usize = 72;
pub const MES_ADD_QUEUE_MQD_ADDR: usize = 80;
pub const MES_ADD_QUEUE_WPTR_ADDR: usize = 88;
pub const MES_ADD_QUEUE_QUEUE_TYPE: usize = 112;
pub const MES_ADD_QUEUE_GDS_SIZE: usize = 120;
pub const MES_ADD_QUEUE_VM_CONTEXT_CNTL: usize = 144;
pub const MES_ADD_QUEUE_API_STATUS: usize = 152;
pub const MES_ADD_QUEUE_PIPE_ID: usize = 200;
pub const MES_ADD_QUEUE_QUEUE_ID: usize = 204;
pub const MES_ADD_QUEUE_MAP_LEGACY_KQ: Field = Field::extracted(13, 0x00002000);
pub const MES_ADD_QUEUE_MAP_LEGACY_KQ_WORD: usize = 148;
pub const MES_REMOVE_QUEUE_SIZE: usize = 256;
pub const MES_REMOVE_QUEUE_DOORBELL_OFFSET: usize = 4;
pub const MES_REMOVE_QUEUE_GANG_CONTEXT_ADDR: usize = 8;
pub const MES_REMOVE_QUEUE_API_STATUS: usize = 24;
pub const MES_REMOVE_QUEUE_QUEUE_TYPE: usize = 60;
pub const MES_SUSPEND_SIZE: usize = 256;
pub const MES_SUSPEND_GANG_CONTEXT_ADDR: usize = 8;
pub const MES_SUSPEND_SUSPEND_FENCE_ADDR: usize = 16;
pub const MES_SUSPEND_API_STATUS: usize = 32;
pub const MES_SUSPEND_DOORBELL_OFFSET: usize = 52;
pub const MES_SUSPEND_SUSPEND_ALL_GANGS: Field = Field::extracted(0, 0x00000001);
pub const MES_SUSPEND_SUSPEND_ALL_GANGS_WORD: usize = 4;
pub const MES_RESUME_SIZE: usize = 256;
pub const MES_RESUME_GANG_CONTEXT_ADDR: usize = 8;
pub const MES_RESUME_API_STATUS: usize = 16;
pub const MES_RESUME_DOORBELL_OFFSET: usize = 32;
pub const MES_RESUME_RESUME_ALL_GANGS: Field = Field::extracted(0, 0x00000001);
pub const MES_RESUME_RESUME_ALL_GANGS_WORD: usize = 4;
pub const MES_RESET_SIZE: usize = 256;
pub const MES_RESET_DOORBELL_OFFSET: usize = 16;
pub const MES_RESET_QUEUE_TYPE: usize = 32;
pub const MES_RESET_API_STATUS: usize = 112;
pub const MES_RESET_RESET_QUEUE_ONLY: Field = Field::extracted(0, 0x00000001);
pub const MES_RESET_RESET_QUEUE_ONLY_WORD: usize = 4;
pub const MES_QUERY_STATUS_SIZE: usize = 256;
pub const MES_QUERY_STATUS_SUBOPCODE: usize = 4;
pub const MES_QUERY_STATUS_API_STATUS: usize = 8;
pub const MES_QUERY_STATUS_TIMESTAMP: usize = 24;
pub const MES_INV_TLBS_SIZE: usize = 256;
pub const MES_INV_TLBS_API_STATUS: usize = 8;
pub const MES_INV_TLBS_INV_SEL: usize = 24;
pub const MES_INV_TLBS_FLUSH_TYPE: usize = 25;
pub const MES_INV_TLBS_INV_SEL_ID: usize = 26;
pub const MES_INV_TLBS_HUB_ID: usize = 28;
