//! PM4 packet field layouts, as (dword counted from the header, shift, mask), packet enumerants, and the byte ranges of the register spaces packets write.
//!
//! Generated mechanically from mesa mesa-26.3.1 (fec8830e9c94b1d67f3d8469467d5529fb2978cd)
//! `src/amd/packets/cp_pm4_table_data_gfx12.json`, AMD's gfx12 PM4 packet table, and mesa's `sid.h`.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

#![allow(dead_code)]

pub const PFP_INDIRECT_BUFFER_IB_SIZE: (usize, u32, u32) = (3, 0, 0x000fffff);
pub const PFP_INDIRECT_BUFFER_INHERIT_VMID: (usize, u32, u32) = (3, 22, 0x00400000);
pub const PFP_SET_UCONFIG_REG_INDEX_INDEX: (usize, u32, u32) = (1, 28, 0xf0000000);
pub const PFP_SET_SH_REG_INDEX_INDEX: (usize, u32, u32) = (1, 28, 0xf0000000);
pub const PFP_CONTEXT_CONTROL_LOAD_GLOBAL_CONFIG: (usize, u32, u32) = (1, 0, 0x00000001);
pub const PFP_CONTEXT_CONTROL_LOAD_PER_CONTEXT_STATE: (usize, u32, u32) = (1, 1, 0x00000002);
pub const PFP_CONTEXT_CONTROL_LOAD_GLOBAL_UCONFIG: (usize, u32, u32) = (1, 15, 0x00008000);
pub const PFP_CONTEXT_CONTROL_LOAD_GFX_SH_REGS: (usize, u32, u32) = (1, 16, 0x00010000);
pub const PFP_CONTEXT_CONTROL_LOAD_CS_SH_REGS: (usize, u32, u32) = (1, 24, 0x01000000);
pub const PFP_CONTEXT_CONTROL_UPDATE_LOAD_ENABLES: (usize, u32, u32) = (1, 31, 0x80000000);
pub const PFP_CONTEXT_CONTROL_SHADOW_GLOBAL_CONFIG: (usize, u32, u32) = (2, 0, 0x00000001);
pub const PFP_CONTEXT_CONTROL_SHADOW_PER_CONTEXT_STATE: (usize, u32, u32) = (2, 1, 0x00000002);
pub const PFP_CONTEXT_CONTROL_SHADOW_GLOBAL_UCONFIG: (usize, u32, u32) = (2, 15, 0x00008000);
pub const PFP_CONTEXT_CONTROL_SHADOW_GFX_SH_REGS: (usize, u32, u32) = (2, 16, 0x00010000);
pub const PFP_CONTEXT_CONTROL_SHADOW_CS_SH_REGS: (usize, u32, u32) = (2, 24, 0x01000000);
pub const PFP_CONTEXT_CONTROL_UPDATE_SHADOW_ENABLES: (usize, u32, u32) = (2, 31, 0x80000000);
pub const PFP_EVENT_WRITE_EVENT_TYPE: (usize, u32, u32) = (1, 0, 0x0000003f);
pub const PFP_EVENT_WRITE_EVENT_INDEX: (usize, u32, u32) = (1, 8, 0x00000f00);
pub const PFP_EVENT_WRITE_COUNTER_ID: (usize, u32, u32) = (2, 3, 0x000001f8);
pub const PFP_EVENT_WRITE_STRIDE: (usize, u32, u32) = (2, 9, 0x00000600);
pub const PFP_EVENT_WRITE_INSTANCE_ENABLE: (usize, u32, u32) = (2, 11, 0x07fff800);
pub const PFP_SET_BASE_BASE_INDEX: (usize, u32, u32) = (1, 0, 0x0000000f);
pub const PFP_ACQUIRE_MEM_PWS_STAGE_SEL: (usize, u32, u32) = (1, 11, 0x00003800);
pub const PFP_ACQUIRE_MEM_PWS_COUNTER_SEL: (usize, u32, u32) = (1, 14, 0x0000c000);
pub const PFP_ACQUIRE_MEM_PWS_ENA2: (usize, u32, u32) = (1, 17, 0x00020000);
pub const PFP_ACQUIRE_MEM_PWS_COUNT: (usize, u32, u32) = (1, 18, 0x00fc0000);
pub const PFP_ACQUIRE_MEM_PWS_ENA: (usize, u32, u32) = (6, 31, 0x80000000);
pub const PFP_RELEASE_MEM_EVENT_TYPE: (usize, u32, u32) = (1, 0, 0x0000003f);
pub const PFP_RELEASE_MEM_EVENT_INDEX: (usize, u32, u32) = (1, 8, 0x00000f00);
pub const PFP_RELEASE_MEM_GCR_CNTL: (usize, u32, u32) = (1, 12, 0x01fff000);
pub const PFP_RELEASE_MEM_GLK_INV: (usize, u32, u32) = (1, 30, 0x40000000);
pub const PFP_RELEASE_MEM_PWS_ENABLE: (usize, u32, u32) = (1, 31, 0x80000000);
pub const PFP_RELEASE_MEM_DST_SEL: (usize, u32, u32) = (2, 16, 0x00030000);
pub const PFP_RELEASE_MEM_INT_SEL: (usize, u32, u32) = (2, 24, 0x07000000);
pub const PFP_RELEASE_MEM_DATA_SEL: (usize, u32, u32) = (2, 29, 0xe0000000);
pub const PFP_EVENT_WRITE_EVENT_INDEX_PIXEL_PIPE_STAT_CONTROL_OR_DUMP: u32 = 1;
pub const PFP_EVENT_WRITE_COUNTER_ID_PIXEL_PIPE_OCCLUSION_COUNT_0: u32 = 0;
pub const PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE: u32 = 1;
pub const PFP_SET_UCONFIG_REG_INDEX_INDEX_INDEX_TYPE: u32 = 2;
pub const PFP_ACQUIRE_MEM_PWS_STAGE_SEL_CP_PFP: u32 = 4;
pub const PFP_ACQUIRE_MEM_PWS_STAGE_SEL_CP_ME: u32 = 5;
pub const PFP_ACQUIRE_MEM_PWS_COUNTER_SEL_TS_SELECT: u32 = 0;
pub const PFP_RELEASE_MEM_EVENT_INDEX_END_OF_PIPE: u32 = 5;
pub const PFP_RELEASE_MEM_DST_SEL_MEMORY_CONTROLLER: u32 = 0;
pub const PFP_RELEASE_MEM_INT_SEL_SEND_INTERRUPT_AFTER_WRITE_CONFIRM: u32 = 2;
pub const PFP_RELEASE_MEM_DATA_SEL_SEND_64_BIT_DATA: u32 = 2;
pub const SI_SH_REG_OFFSET: u32 = 0x0000b000;
pub const SI_SH_REG_END: u32 = 0x0000c000;
pub const SI_CONTEXT_REG_OFFSET: u32 = 0x00028000;
pub const SI_CONTEXT_REG_END: u32 = 0x00030000;
pub const CIK_UCONFIG_REG_OFFSET: u32 = 0x00030000;
pub const CIK_UCONFIG_REG_END: u32 = 0x00040000;
