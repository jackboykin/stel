//! PM4 ACQUIRE_MEM GCR_CNTL bitfields and enumerants.
//!
//! Generated mechanically from mesa mesa-26.3.1 (fec8830e9c94b1d67f3d8469467d5529fb2978cd)
//! `src/amd/registers/pkt3.json`, AMD's PM4 Type-3 packet register database.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::reg::Field;

pub(crate) const GCR_CNTL_GLI_INV: Field = Field::extracted(0, 0x00000003);
pub(crate) const GCR_CNTL_GLK_INV: Field = Field::extracted(7, 0x00000080);
pub(crate) const GCR_CNTL_GLV_INV: Field = Field::extracted(8, 0x00000100);
pub(crate) const GCR_CNTL_GL2_INV: Field = Field::extracted(14, 0x00004000);
pub(crate) const GCR_CNTL_GL2_WB: Field = Field::extracted(15, 0x00008000);
pub(crate) const GLI_ALL: u32 = 1;
