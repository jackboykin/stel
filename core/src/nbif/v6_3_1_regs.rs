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

use super::super::reg::{Field, Reg};

pub(crate) const BIF_BX_PF0_RSMU_INDEX: Reg = Reg::extracted(1, 0x0000);
pub(crate) const BIF_BX_PF0_RSMU_DATA: Reg = Reg::extracted(1, 0x0001);
pub(crate) const RCC_STRAP0_RCC_DEV0_EPF0_STRAP0: Reg = Reg::extracted(2, 0x001c);
pub(crate) const BIF_BX0_REMAP_HDP_MEM_FLUSH_CNTL: Reg = Reg::extracted(2, 0x012d);
pub(crate) const BIF_BX0_REMAP_HDP_REG_FLUSH_CNTL: Reg = Reg::extracted(2, 0x012e);
pub(crate) const BIF_BX_PF0_HDP_MEM_COHERENCY_FLUSH_CNTL: Reg = Reg::extracted(2, 0x00f7);
pub(crate) const BIF_BX0_BIF_FB_EN: Reg = Reg::extracted(2, 0x0100);
pub(crate) const BIF_BX0_BIF_DOORBELL_INT_CNTL: Reg = Reg::extracted(2, 0x00fe);
pub(crate) const BIF_BX0_INTERRUPT_CNTL: Reg = Reg::extracted(2, 0x00f1);
pub(crate) const BIF_BX0_INTERRUPT_CNTL2: Reg = Reg::extracted(2, 0x00f2);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_LOW: Reg = Reg::extracted(2, 0x00f4);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_HIGH: Reg = Reg::extracted(2, 0x00f3);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL: Reg = Reg::extracted(2, 0x00f5);
pub(crate) const RCC_DEV0_EPF0_RCC_DOORBELL_APER_EN: Reg = Reg::extracted(2, 0x00c0);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL: Reg = Reg::extracted(2, 0x01cb);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL: Reg = Reg::extracted(2, 0x01cc);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL: Reg = Reg::extracted(2, 0x01ce);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL: Reg = Reg::extracted(2, 0x01cf);
pub(crate) const REGS_ROM_OFFSET_CTRL: Reg = Reg::extracted(5, 0xcc23);

pub(crate) const BIF_BX0_BIF_FB_EN_FB_READ_EN: Field = Field::extracted(0, 0x00000001);
pub(crate) const BIF_BX0_BIF_FB_EN_FB_WRITE_EN: Field = Field::extracted(1, 0x00000002);
pub(crate) const RCC_STRAP0_RCC_DEV0_EPF0_STRAP0_STRAP_ATI_REV_ID_DEV0_F0: Field = Field::extracted(24, 0x0f000000);
pub(crate) const BIF_BX0_BIF_DOORBELL_INT_CNTL_DOORBELL_INTERRUPT_DISABLE: Field = Field::extracted(24, 0x01000000);
pub(crate) const BIF_BX0_INTERRUPT_CNTL_IH_DUMMY_RD_OVERRIDE: Field = Field::extracted(0, 0x00000001);
pub(crate) const BIF_BX0_INTERRUPT_CNTL_IH_REQ_NONSNOOP_EN: Field = Field::extracted(3, 0x00000008);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_EN: Field = Field::extracted(0, 0x00000001);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_MODE: Field = Field::extracted(1, 0x00000002);
pub(crate) const BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_SIZE: Field = Field::extracted(8, 0x000fff00);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_ENABLE: Field = Field::extracted(0, 0x00000001);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_AWID: Field = Field::extracted(1, 0x0000003e);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_AWADDR_31_28_VALUE: Field = Field::extracted(28, 0xf0000000);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_ENABLE: Field = Field::extracted(0, 0x00000001);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_AWID: Field = Field::extracted(1, 0x0000003e);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_RANGE_OFFSET: Field = Field::extracted(7, 0x0001ff80);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_RANGE_SIZE: Field = Field::extracted(17, 0x01fe0000);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_AWADDR_31_28_VALUE: Field = Field::extracted(28, 0xf0000000);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_ENABLE: Field = Field::extracted(0, 0x00000001);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_AWID: Field = Field::extracted(1, 0x0000003e);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_AWADDR_31_28_VALUE: Field = Field::extracted(28, 0xf0000000);
pub(crate) const REGS_ROM_OFFSET_CTRL_ROM_OFFSET: Field = Field::extracted(0, 0x0000007f);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_ENABLE: Field = Field::extracted(0, 0x00000001);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_AWID: Field = Field::extracted(1, 0x0000003e);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_RANGE_OFFSET: Field = Field::extracted(7, 0x0001ff80);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_RANGE_SIZE: Field = Field::extracted(17, 0x01fe0000);
pub(crate) const GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_AWADDR_31_28_VALUE: Field = Field::extracted(28, 0xf0000000);

pub(crate) const AMDGPU_NAVI10_DOORBELL_KIQ: u32 = 0x00000000;
pub(crate) const AMDGPU_NAVI10_DOORBELL_GFX_RING0: u32 = 0x0000008b;
pub(crate) const AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START: u32 = 0x0000008d;
pub(crate) const AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_END: u32 = 0x000000ff;
pub(crate) const AMDGPU_NAVI10_DOORBELL_USERQUEUE_START: u32 = 0x0000000d;
pub(crate) const AMDGPU_NAVI10_DOORBELL_USERQUEUE_END: u32 = 0x0000008a;
pub(crate) const AMDGPU_NAVI10_DOORBELL_MES_RING0: u32 = 0x0000000b;
pub(crate) const AMDGPU_NAVI10_DOORBELL_MES_RING1: u32 = 0x0000000c;
pub(crate) const AMDGPU_NAVI10_DOORBELL_IH: u32 = 0x00000178;
pub(crate) const AMDGPU_NAVI10_DOORBELL64_VCN0_1: u32 = 0x00000188;

pub(crate) const KFD_MMIO_REMAP_HDP_REG_FLUSH_CNTL: u32 = 0x00000004;
