//! SMUIO 14.0.2 registers that read the card's rom.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/smuio/smuio_14_0_2_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/smuio/smuio_14_0_2_sh_mask.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::discovery_defs::SMUIO_HWID;
use super::super::reg::Reg;

pub(crate) const ROM_INDEX: Reg = Reg::extracted(SMUIO_HWID, 0, 0x00e4);
pub(crate) const ROM_DATA: Reg = Reg::extracted(SMUIO_HWID, 0, 0x00e5);
