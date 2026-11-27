//! DCN 4.1.0 display registers used to detect the firmware scanout framebuffer.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/dcn/dcn_4_1_0_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/dcn/dcn_4_1_0_sh_mask.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::reg::{Field, Reg};

pub(crate) const OTG0_OTG_CONTROL: Reg = Reg::extracted(2, 0x1b43);
pub(crate) const HUBP0_DCHUBP_CNTL: Reg = Reg::extracted(2, 0x05f4);
pub(crate) const HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION: Reg = Reg::extracted(2, 0x05eb);
pub(crate) const HUBPREQ0_DCSURF_SURFACE_PITCH: Reg = Reg::extracted(2, 0x0607);
pub(crate) const HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS: Reg = Reg::extracted(2, 0x060a);
pub(crate) const HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH: Reg = Reg::extracted(2, 0x060b);
pub(crate) const HUBP1_DCHUBP_CNTL: Reg = Reg::extracted(2, 0x06d0);
pub(crate) const HUBP1_DCSURF_PRI_VIEWPORT_DIMENSION: Reg = Reg::extracted(2, 0x06c7);
pub(crate) const HUBPREQ1_DCSURF_SURFACE_PITCH: Reg = Reg::extracted(2, 0x06e3);
pub(crate) const HUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS: Reg = Reg::extracted(2, 0x06e6);
pub(crate) const HUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH: Reg = Reg::extracted(2, 0x06e7);
pub(crate) const HUBP2_DCHUBP_CNTL: Reg = Reg::extracted(2, 0x07ac);
pub(crate) const HUBP2_DCSURF_PRI_VIEWPORT_DIMENSION: Reg = Reg::extracted(2, 0x07a3);
pub(crate) const HUBPREQ2_DCSURF_SURFACE_PITCH: Reg = Reg::extracted(2, 0x07bf);
pub(crate) const HUBPREQ2_DCSURF_PRIMARY_SURFACE_ADDRESS: Reg = Reg::extracted(2, 0x07c2);
pub(crate) const HUBPREQ2_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH: Reg = Reg::extracted(2, 0x07c3);
pub(crate) const HUBP3_DCHUBP_CNTL: Reg = Reg::extracted(2, 0x0888);
pub(crate) const HUBP3_DCSURF_PRI_VIEWPORT_DIMENSION: Reg = Reg::extracted(2, 0x087f);
pub(crate) const HUBPREQ3_DCSURF_SURFACE_PITCH: Reg = Reg::extracted(2, 0x089b);
pub(crate) const HUBPREQ3_DCSURF_PRIMARY_SURFACE_ADDRESS: Reg = Reg::extracted(2, 0x089e);
pub(crate) const HUBPREQ3_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH: Reg = Reg::extracted(2, 0x089f);

pub(crate) const OTG0_OTG_CONTROL_OTG_MASTER_EN: Field = Field::extracted(0, 0x00000001);
pub(crate) const HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN: Field = Field::extracted(0, 0x00000001);
pub(crate) const HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH: Field = Field::extracted(0, 0x00003fff);
pub(crate) const HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT: Field = Field::extracted(16, 0x3fff0000);
pub(crate) const HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH: Field = Field::extracted(0, 0x0000ffff);
