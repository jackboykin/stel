//! NBIF 6.3.1 registers for doorbell aperture, HDP remap, SMN indirect access, PCIe setup, and where the rom holds the vbios.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/nbif/nbif_6_3_1_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/nbif/nbif_6_3_1_sh_mask.h`
//! - `drivers/gpu/drm/amd/amdgpu/amdgpu_doorbell.h`
//! - `include/uapi/linux/kfd_ioctl.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::discovery_defs::NBIF_HWID;
use super::super::reg::{Reg, RegField};

pub(crate) const BIF_BX_PF0_RSMU_INDEX: Reg = Reg::extracted(NBIF_HWID, 1, 0x0000);
pub(crate) const BIF_BX_PF0_RSMU_DATA: Reg = Reg::extracted(NBIF_HWID, 1, 0x0001);
pub(crate) const BIF_BX0_INTERRUPT_CNTL: Reg = Reg::extracted(NBIF_HWID, 2, 0x00f1);
pub(crate) const BIF_BX0_INTERRUPT_CNTL2: Reg = Reg::extracted(NBIF_HWID, 2, 0x00f2);
pub(crate) const BIF_BX0_BIF_DOORBELL_INT_CNTL: Reg = Reg::extracted(NBIF_HWID, 2, 0x00fe);
pub(crate) const BIF_BX0_BIF_FB_EN: Reg = Reg::extracted(NBIF_HWID, 2, 0x0100);
pub(crate) const BIF_BX0_REMAP_HDP_MEM_FLUSH_CNTL: Reg = Reg::extracted(NBIF_HWID, 2, 0x012d);
pub(crate) const BIF_BX0_REMAP_HDP_REG_FLUSH_CNTL: Reg = Reg::extracted(NBIF_HWID, 2, 0x012e);
pub(crate) const RCC_STRAP0_RCC_DEV0_EPF0_STRAP0: Reg = Reg::extracted(NBIF_HWID, 2, 0x001c).row(2, 0x000f);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_HIGH: Reg = Reg::extracted(NBIF_HWID, 2, 0x00f3);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_LOW: Reg = Reg::extracted(NBIF_HWID, 2, 0x00f4);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL: Reg = Reg::extracted(NBIF_HWID, 2, 0x00f5);
pub(crate) const BIF_BX_PF0_HDP_MEM_COHERENCY_FLUSH_CNTL: Reg = Reg::extracted(NBIF_HWID, 2, 0x00f7);
pub(crate) const RCC_DEV0_EPF0_RCC_DOORBELL_APER_EN: Reg = Reg::extracted(NBIF_HWID, 2, 0x00c0);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL: Reg = Reg::extracted(NBIF_HWID, 2, 0x01cb).row(16, 0x0001);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL: Reg = Reg::extracted(NBIF_HWID, 2, 0x01cc);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL: Reg = Reg::extracted(NBIF_HWID, 2, 0x01ce);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL: Reg = Reg::extracted(NBIF_HWID, 2, 0x01cf);
pub(crate) const REGS_ROM_OFFSET_CTRL: Reg = Reg::extracted(NBIF_HWID, 5, 0xcc23);
pub(crate) const BIF_BX0_INTERRUPT_CNTL_IH_DUMMY_RD_OVERRIDE: RegField = RegField::extracted(BIF_BX0_INTERRUPT_CNTL, 0, 0x00000001);
pub(crate) const BIF_BX0_INTERRUPT_CNTL_IH_REQ_NONSNOOP_EN: RegField = RegField::extracted(BIF_BX0_INTERRUPT_CNTL, 3, 0x00000008);
pub(crate) const BIF_BX0_BIF_DOORBELL_INT_CNTL_DOORBELL_INTERRUPT_DISABLE: RegField = RegField::extracted(BIF_BX0_BIF_DOORBELL_INT_CNTL, 24, 0x01000000);
pub(crate) const BIF_BX0_BIF_FB_EN_FB_READ_EN: RegField = RegField::extracted(BIF_BX0_BIF_FB_EN, 0, 0x00000001);
pub(crate) const BIF_BX0_BIF_FB_EN_FB_WRITE_EN: RegField = RegField::extracted(BIF_BX0_BIF_FB_EN, 1, 0x00000002);
pub(crate) const RCC_STRAP0_RCC_DEV0_EPF0_STRAP0_STRAP_ATI_REV_ID_DEV0_F0: RegField = RegField::extracted(RCC_STRAP0_RCC_DEV0_EPF0_STRAP0, 24, 0x0f000000);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_EN: RegField = RegField::extracted(BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL, 0, 0x00000001);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_MODE: RegField = RegField::extracted(BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL, 1, 0x00000002);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_SIZE: RegField = RegField::extracted(BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL, 8, 0x000fff00);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_ENABLE: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL, 0, 0x00000001);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_AWID: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL, 1, 0x0000003e);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_AWADDR_31_28_VALUE: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL, 28, 0xf0000000);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_ENABLE: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL, 0, 0x00000001);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_AWID: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL, 1, 0x0000003e);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_RANGE_OFFSET: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL, 7, 0x0001ff80);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_RANGE_SIZE: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL, 17, 0x01fe0000);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_AWADDR_31_28_VALUE: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL, 28, 0xf0000000);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_ENABLE: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL, 0, 0x00000001);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_AWID: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL, 1, 0x0000003e);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_AWADDR_31_28_VALUE: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL, 28, 0xf0000000);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_ENABLE: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL, 0, 0x00000001);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_AWID: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL, 1, 0x0000003e);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_RANGE_OFFSET: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL, 7, 0x0001ff80);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_RANGE_SIZE: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL, 17, 0x01fe0000);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_AWADDR_31_28_VALUE: RegField = RegField::extracted(GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL, 28, 0xf0000000);
pub(crate) const REGS_ROM_OFFSET_CTRL_ROM_OFFSET: RegField = RegField::extracted(REGS_ROM_OFFSET_CTRL, 0, 0x0000007f);
pub(crate) const AMDGPU_NAVI10_DOORBELL_KIQ: u32 = 0x00000000;
pub(crate) const AMDGPU_NAVI10_DOORBELL_MES_RING0: u32 = 0x0000000b;
pub(crate) const AMDGPU_NAVI10_DOORBELL_MES_RING1: u32 = 0x0000000c;
pub(crate) const AMDGPU_NAVI10_DOORBELL_USERQUEUE_START: u32 = 0x0000000d;
pub(crate) const AMDGPU_NAVI10_DOORBELL_USERQUEUE_END: u32 = 0x0000008a;
pub(crate) const AMDGPU_NAVI10_DOORBELL_GFX_RING0: u32 = 0x0000008b;
pub(crate) const AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START: u32 = 0x0000008d;
pub(crate) const AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_END: u32 = 0x000000ff;
pub(crate) const AMDGPU_NAVI10_DOORBELL_IH: u32 = 0x00000178;
pub(crate) const AMDGPU_NAVI10_DOORBELL64_VCN0_1: u32 = 0x00000188;
pub(crate) const KFD_MMIO_REMAP_HDP_REG_FLUSH_CNTL: u32 = 0x00000004;
