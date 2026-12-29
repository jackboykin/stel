//! MMHUB 4.1.0 VM and aperture registers and extracted L2 cache defaults.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/mmhub/mmhub_4_1_0_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/mmhub/mmhub_4_1_0_sh_mask.h`
//! - `drivers/gpu/drm/amd/amdgpu/mmhub_v4_1_0.c`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::discovery_defs::MMHUB_HWID;
use super::super::reg::{Reg, RegField};

pub(crate) const MMMC_VM_FB_OFFSET: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04c7);
pub(crate) const MMMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04c8);
pub(crate) const MMMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04c9);
pub(crate) const MMVM_L2_CNTL: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04e4);
pub(crate) const MMVM_L2_CNTL2: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04e5);
pub(crate) const MMVM_L2_CNTL3: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04e6);
pub(crate) const MMVM_L2_PROTECTION_FAULT_CNTL2: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04ed);
pub(crate) const MMVM_L2_PROTECTION_FAULT_STATUS_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04f0);
pub(crate) const MMVM_L2_PROTECTION_FAULT_ADDR_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04f2);
pub(crate) const MMVM_L2_PROTECTION_FAULT_ADDR_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04f3);
pub(crate) const MMVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04f4);
pub(crate) const MMVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04f5);
pub(crate) const MMVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04f7);
pub(crate) const MMVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04f8);
pub(crate) const MMVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04f9);
pub(crate) const MMVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04fa);
pub(crate) const MMVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04fb);
pub(crate) const MMVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04fc);
pub(crate) const MMVM_L2_CNTL4: Reg = Reg::extracted(MMHUB_HWID, 0, 0x04fd);
pub(crate) const MMVM_L2_CNTL5: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0503);
pub(crate) const MMMC_VM_FB_LOCATION_BASE: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0554);
pub(crate) const MMMC_VM_AGP_TOP: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0556);
pub(crate) const MMMC_VM_AGP_BOT: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0557);
pub(crate) const MMMC_VM_AGP_BASE: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0558);
pub(crate) const MMMC_VM_SYSTEM_APERTURE_LOW_ADDR: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0559);
pub(crate) const MMMC_VM_SYSTEM_APERTURE_HIGH_ADDR: Reg = Reg::extracted(MMHUB_HWID, 0, 0x055a);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL: Reg = Reg::extracted(MMHUB_HWID, 0, 0x055b);
pub(crate) const MMVM_CONTEXT0_CNTL: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0564).row(16, 0x0001);
pub(crate) const MMVM_CONTEXT1_CNTL: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0565);
pub(crate) const MMVM_INVALIDATE_ENG0_SEM: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0575).row(18, 0x0001);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0587).row(18, 0x0001);
pub(crate) const MMVM_INVALIDATE_ENG1_REQ: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0588);
pub(crate) const MMVM_INVALIDATE_ENG0_ACK: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0599).row(18, 0x0001);
pub(crate) const MMVM_INVALIDATE_ENG0_ADDR_RANGE_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x05ab).row(18, 0x0002);
pub(crate) const MMVM_INVALIDATE_ENG0_ADDR_RANGE_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x05ac).row(18, 0x0002);
pub(crate) const MMVM_INVALIDATE_ENG1_ADDR_RANGE_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x05ad);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x05cf).row(16, 0x0002);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x05d0).row(16, 0x0002);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x05ef).row(16, 0x0002);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x05f0).row(16, 0x0002);
pub(crate) const MMVM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x05f1);
pub(crate) const MMVM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x05f2);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x060f).row(16, 0x0002);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0610).row(16, 0x0002);
pub(crate) const MMVM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0611);
pub(crate) const MMVM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32: Reg = Reg::extracted(MMHUB_HWID, 0, 0x0612);
pub(crate) const MMVM_L2_CNTL_ENABLE_L2_CACHE: RegField = RegField::extracted(MMVM_L2_CNTL, 0, 0x00000001);
pub(crate) const MMVM_L2_CNTL_ENABLE_L2_FRAGMENT_PROCESSING: RegField = RegField::extracted(MMVM_L2_CNTL, 1, 0x00000002);
pub(crate) const MMVM_L2_CNTL_L2_PDE0_CACHE_TAG_GENERATION_MODE: RegField = RegField::extracted(MMVM_L2_CNTL, 8, 0x00000100);
pub(crate) const MMVM_L2_CNTL_ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY: RegField = RegField::extracted(MMVM_L2_CNTL, 11, 0x00000800);
pub(crate) const MMVM_L2_CNTL_PDE_FAULT_CLASSIFICATION: RegField = RegField::extracted(MMVM_L2_CNTL, 18, 0x00040000);
pub(crate) const MMVM_L2_CNTL_CONTEXT1_IDENTITY_ACCESS_MODE: RegField = RegField::extracted(MMVM_L2_CNTL, 19, 0x00180000);
pub(crate) const MMVM_L2_CNTL_IDENTITY_MODE_FRAGMENT_SIZE: RegField = RegField::extracted(MMVM_L2_CNTL, 21, 0x03e00000);
pub(crate) const MMVM_L2_CNTL2_INVALIDATE_ALL_L1_TLBS: RegField = RegField::extracted(MMVM_L2_CNTL2, 0, 0x00000001);
pub(crate) const MMVM_L2_CNTL2_INVALIDATE_L2_CACHE: RegField = RegField::extracted(MMVM_L2_CNTL2, 1, 0x00000002);
pub(crate) const MMVM_L2_CNTL3_BANK_SELECT: RegField = RegField::extracted(MMVM_L2_CNTL3, 0, 0x0000003f);
pub(crate) const MMVM_L2_CNTL3_L2_CACHE_BIGK_FRAGMENT_SIZE: RegField = RegField::extracted(MMVM_L2_CNTL3, 15, 0x000f8000);
pub(crate) const MMVM_L2_PROTECTION_FAULT_CNTL2_ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY: RegField = RegField::extracted(MMVM_L2_PROTECTION_FAULT_CNTL2, 18, 0x00040000);
pub(crate) const MMVM_L2_CNTL4_VMC_TAP_PDE_REQUEST_PHYSICAL: RegField = RegField::extracted(MMVM_L2_CNTL4, 6, 0x00000040);
pub(crate) const MMVM_L2_CNTL4_VMC_TAP_PTE_REQUEST_PHYSICAL: RegField = RegField::extracted(MMVM_L2_CNTL4, 7, 0x00000080);
pub(crate) const MMVM_L2_CNTL5_L2_CACHE_SMALLK_FRAGMENT_SIZE: RegField = RegField::extracted(MMVM_L2_CNTL5, 0, 0x0000001f);
pub(crate) const MMMC_VM_FB_LOCATION_BASE_FB_BASE: RegField = RegField::extracted(MMMC_VM_FB_LOCATION_BASE, 0, 0x00ffffff);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL_ENABLE_L1_TLB: RegField = RegField::extracted(MMMC_VM_MX_L1_TLB_CNTL, 0, 0x00000001);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL_SYSTEM_ACCESS_MODE: RegField = RegField::extracted(MMMC_VM_MX_L1_TLB_CNTL, 3, 0x00000018);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL_SYSTEM_APERTURE_UNMAPPED_ACCESS: RegField = RegField::extracted(MMMC_VM_MX_L1_TLB_CNTL, 5, 0x00000020);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL_ENABLE_ADVANCED_DRIVER_MODEL: RegField = RegField::extracted(MMMC_VM_MX_L1_TLB_CNTL, 6, 0x00000040);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL_MTYPE: RegField = RegField::extracted(MMMC_VM_MX_L1_TLB_CNTL, 11, 0x00001800);
pub(crate) const MMVM_CONTEXT0_CNTL_ENABLE_CONTEXT: RegField = RegField::extracted(MMVM_CONTEXT0_CNTL, 0, 0x00000001);
pub(crate) const MMVM_CONTEXT0_CNTL_PAGE_TABLE_DEPTH: RegField = RegField::extracted(MMVM_CONTEXT0_CNTL, 1, 0x00000006);
pub(crate) const MMVM_CONTEXT0_CNTL_RETRY_PERMISSION_OR_INVALID_PAGE_FAULT: RegField = RegField::extracted(MMVM_CONTEXT0_CNTL, 8, 0x00000100);
pub(crate) const MMVM_INVALIDATE_ENG0_SEM_SEMAPHORE: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_SEM, 0, 0x00000001);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_PER_VMID_INVALIDATE_REQ: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_REQ, 0, 0x0000ffff);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_FLUSH_TYPE: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_REQ, 16, 0x00070000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PTES: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_REQ, 19, 0x00080000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE0: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_REQ, 20, 0x00100000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE1: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_REQ, 21, 0x00200000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE2: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_REQ, 22, 0x00400000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L1_PTES: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_REQ, 23, 0x00800000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_CLEAR_PROTECTION_FAULT_STATUS_ADDR: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_REQ, 24, 0x01000000);
pub(crate) const MMVM_INVALIDATE_ENG0_ACK_PER_VMID_INVALIDATE_ACK: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_ACK, 0, 0x0000ffff);
pub(crate) const MMVM_INVALIDATE_ENG0_ACK_SEMAPHORE: RegField = RegField::extracted(MMVM_INVALIDATE_ENG0_ACK, 16, 0x00010000);
pub(crate) const MMVM_L2_CNTL3_DEFAULT: u32 = 0x80100007;
pub(crate) const MMVM_L2_CNTL4_DEFAULT: u32 = 0x000000c1;
pub(crate) const MMVM_L2_CNTL5_DEFAULT: u32 = 0x00003fe0;
