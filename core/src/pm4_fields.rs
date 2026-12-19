//! PM4 packet field layouts, as (dword counted from the header, shift, mask), packet enumerants, and the byte ranges of the register spaces packets write.
//!
//! Generated mechanically from mesa mesa-26.3.1 (fec8830e9c94b1d67f3d8469467d5529fb2978cd)
//! `src/amd/packets/cp_pm4_table_data_gfx12.json`, AMD's gfx12 PM4 packet table, and mesa's `sid.h`.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::reg::Field;

pub const PFP_INDIRECT_BUFFER_IB_SIZE: (usize, Field) = (3, Field::extracted(0, 0x000fffff));
pub const PFP_INDIRECT_BUFFER_INHERIT_VMID: (usize, Field) = (3, Field::extracted(22, 0x00400000));
pub const MEC_INDIRECT_BUFFER_IB_SIZE: (usize, Field) = (3, Field::extracted(0, 0x000fffff));
pub const MEC_INDIRECT_BUFFER_VALID: (usize, Field) = (3, Field::extracted(23, 0x00800000));
pub const MEC_INDIRECT_BUFFER_INHERIT_VMID: (usize, Field) = (3, Field::extracted(30, 0x40000000));
pub const MEC_ACQUIRE_MEM_COHER_SIZE_HI: (usize, Field) = (3, Field::extracted(0, 0x000000ff));
pub const PFP_SET_UCONFIG_REG_INDEX_INDEX: (usize, Field) = (1, Field::extracted(28, 0xf0000000));
pub const PFP_SET_SH_REG_INDEX_INDEX: (usize, Field) = (1, Field::extracted(28, 0xf0000000));
pub const PFP_CONTEXT_CONTROL_LOAD_GLOBAL_CONFIG: (usize, Field) = (1, Field::extracted(0, 0x00000001));
pub const PFP_CONTEXT_CONTROL_LOAD_PER_CONTEXT_STATE: (usize, Field) = (1, Field::extracted(1, 0x00000002));
pub const PFP_CONTEXT_CONTROL_LOAD_GLOBAL_UCONFIG: (usize, Field) = (1, Field::extracted(15, 0x00008000));
pub const PFP_CONTEXT_CONTROL_LOAD_GFX_SH_REGS: (usize, Field) = (1, Field::extracted(16, 0x00010000));
pub const PFP_CONTEXT_CONTROL_LOAD_CS_SH_REGS: (usize, Field) = (1, Field::extracted(24, 0x01000000));
pub const PFP_CONTEXT_CONTROL_UPDATE_LOAD_ENABLES: (usize, Field) = (1, Field::extracted(31, 0x80000000));
pub const PFP_CONTEXT_CONTROL_SHADOW_GLOBAL_CONFIG: (usize, Field) = (2, Field::extracted(0, 0x00000001));
pub const PFP_CONTEXT_CONTROL_SHADOW_PER_CONTEXT_STATE: (usize, Field) = (2, Field::extracted(1, 0x00000002));
pub const PFP_CONTEXT_CONTROL_SHADOW_GLOBAL_UCONFIG: (usize, Field) = (2, Field::extracted(15, 0x00008000));
pub const PFP_CONTEXT_CONTROL_SHADOW_GFX_SH_REGS: (usize, Field) = (2, Field::extracted(16, 0x00010000));
pub const PFP_CONTEXT_CONTROL_SHADOW_CS_SH_REGS: (usize, Field) = (2, Field::extracted(24, 0x01000000));
pub const PFP_CONTEXT_CONTROL_UPDATE_SHADOW_ENABLES: (usize, Field) = (2, Field::extracted(31, 0x80000000));
pub const PFP_EVENT_WRITE_EVENT_TYPE: (usize, Field) = (1, Field::extracted(0, 0x0000003f));
pub const PFP_EVENT_WRITE_EVENT_INDEX: (usize, Field) = (1, Field::extracted(8, 0x00000f00));
pub const PFP_EVENT_WRITE_COUNTER_ID: (usize, Field) = (2, Field::extracted(3, 0x000001f8));
pub const PFP_EVENT_WRITE_STRIDE: (usize, Field) = (2, Field::extracted(9, 0x00000600));
pub const PFP_EVENT_WRITE_INSTANCE_ENABLE: (usize, Field) = (2, Field::extracted(11, 0x07fff800));
pub const PFP_SET_BASE_BASE_INDEX: (usize, Field) = (1, Field::extracted(0, 0x0000000f));
pub const PFP_ACQUIRE_MEM_PWS_STAGE_SEL: (usize, Field) = (1, Field::extracted(11, 0x00003800));
pub const PFP_ACQUIRE_MEM_PWS_COUNTER_SEL: (usize, Field) = (1, Field::extracted(14, 0x0000c000));
pub const PFP_ACQUIRE_MEM_PWS_ENA2: (usize, Field) = (1, Field::extracted(17, 0x00020000));
pub const PFP_ACQUIRE_MEM_PWS_COUNT: (usize, Field) = (1, Field::extracted(18, 0x00fc0000));
pub const PFP_ACQUIRE_MEM_PWS_ENA: (usize, Field) = (6, Field::extracted(31, 0x80000000));
pub const PFP_RELEASE_MEM_EVENT_TYPE: (usize, Field) = (1, Field::extracted(0, 0x0000003f));
pub const PFP_RELEASE_MEM_EVENT_INDEX: (usize, Field) = (1, Field::extracted(8, 0x00000f00));
pub const PFP_RELEASE_MEM_GCR_CNTL: (usize, Field) = (1, Field::extracted(12, 0x01fff000));
pub const PFP_RELEASE_MEM_GLK_INV: (usize, Field) = (1, Field::extracted(30, 0x40000000));
pub const PFP_RELEASE_MEM_PWS_ENABLE: (usize, Field) = (1, Field::extracted(31, 0x80000000));
pub const PFP_RELEASE_MEM_DST_SEL: (usize, Field) = (2, Field::extracted(16, 0x00030000));
pub const PFP_RELEASE_MEM_INT_SEL: (usize, Field) = (2, Field::extracted(24, 0x07000000));
pub const PFP_RELEASE_MEM_DATA_SEL: (usize, Field) = (2, Field::extracted(29, 0xe0000000));
pub const PFP_DRAW_INDIRECT_MULTI_COUNT_INDIRECT_ENABLE: (usize, Field) = (4, Field::extracted(30, 0x40000000));
pub const PFP_EVENT_WRITE_EVENT_INDEX_PIXEL_PIPE_STAT_CONTROL_OR_DUMP: u32 = 1;
pub const PFP_EVENT_WRITE_COUNTER_ID_PIXEL_PIPE_OCCLUSION_COUNT_0: u32 = 0;
pub const PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE: u32 = 1;
pub const PFP_SET_UCONFIG_REG_INDEX_INDEX_INDEX_TYPE: u32 = 2;
pub const PFP_ACQUIRE_MEM_PWS_STAGE_SEL_CP_PFP: u32 = 4;
pub const PFP_ACQUIRE_MEM_PWS_STAGE_SEL_CP_ME: u32 = 5;
pub const PFP_ACQUIRE_MEM_PWS_COUNTER_SEL_TS_SELECT: u32 = 0;
pub const PFP_ACQUIRE_MEM_PWS_COUNTER_SEL_CS_SELECT: u32 = 2;
pub const PFP_RELEASE_MEM_EVENT_INDEX_END_OF_PIPE: u32 = 5;
pub const PFP_RELEASE_MEM_EVENT_INDEX_SHADER_DONE: u32 = 6;
pub const PFP_RELEASE_MEM_DST_SEL_MEMORY_CONTROLLER: u32 = 0;
pub const PFP_RELEASE_MEM_INT_SEL_SEND_INTERRUPT_AFTER_WRITE_CONFIRM: u32 = 2;
pub const PFP_RELEASE_MEM_INT_SEL_SEND_DATA_AND_WRITE_CONFIRM: u32 = 3;
pub const PFP_RELEASE_MEM_DATA_SEL_SEND_64_BIT_DATA: u32 = 2;
pub const PFP_RELEASE_MEM_DATA_SEL_SEND_GPU_CLOCK_COUNTER: u32 = 3;
pub const SI_SH_REG_OFFSET: u32 = 0x0000b000;
pub const SI_SH_REG_END: u32 = 0x0000c000;
pub const SI_CONTEXT_REG_OFFSET: u32 = 0x00028000;
pub const SI_CONTEXT_REG_END: u32 = 0x00030000;
pub const CIK_UCONFIG_REG_OFFSET: u32 = 0x00030000;
pub const CIK_UCONFIG_REG_END: u32 = 0x00040000;
