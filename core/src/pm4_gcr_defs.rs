//! PM4 ACQUIRE_MEM GCR_CNTL bitfields and enumerants.
//!
//! Generated mechanically from mesa mesa-26.3.1 (fec8830e9c94b1d67f3d8469467d5529fb2978cd)
//! `src/amd/registers/pkt3.json`, AMD's PM4 Type-3 packet register database.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

#![allow(dead_code)]

pub const GCR_CNTL_GLI_INV: (u32, u32) = (0, 0x00000003);
pub const GCR_CNTL_GLK_WB: (u32, u32) = (6, 0x00000040);
pub const GCR_CNTL_GLK_INV: (u32, u32) = (7, 0x00000080);
pub const GCR_CNTL_GLV_INV: (u32, u32) = (8, 0x00000100);
pub const GCR_CNTL_GL2_INV: (u32, u32) = (14, 0x00004000);
pub const GCR_CNTL_GL2_WB: (u32, u32) = (15, 0x00008000);
pub const GCR_CNTL_SEQ: (u32, u32) = (16, 0x00030000);
pub const GLI_ALL: u32 = 1;
