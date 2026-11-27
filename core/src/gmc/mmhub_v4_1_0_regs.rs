//! MMHUB 4.1.0 VM and aperture registers and extracted L2 cache defaults.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/mmhub/mmhub_4_1_0_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/mmhub/mmhub_4_1_0_sh_mask.h`
//! - `drivers/gpu/drm/amd/amdgpu/mmhub_v4_1_0.c`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

pub(crate) const MMMC_VM_FB_LOCATION_BASE: (u8, u32) = (0, 0x0554);
pub(crate) const MMMC_VM_FB_OFFSET: (u8, u32) = (0, 0x04c7);
pub(crate) const MMMC_VM_AGP_BASE: (u8, u32) = (0, 0x0558);
pub(crate) const MMMC_VM_AGP_BOT: (u8, u32) = (0, 0x0557);
pub(crate) const MMMC_VM_AGP_TOP: (u8, u32) = (0, 0x0556);
pub(crate) const MMMC_VM_SYSTEM_APERTURE_LOW_ADDR: (u8, u32) = (0, 0x0559);
pub(crate) const MMMC_VM_SYSTEM_APERTURE_HIGH_ADDR: (u8, u32) = (0, 0x055a);
pub(crate) const MMMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB: (u8, u32) = (0, 0x04c8);
pub(crate) const MMMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB: (u8, u32) = (0, 0x04c9);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL: (u8, u32) = (0, 0x055b);
pub(crate) const MMVM_L2_CNTL: (u8, u32) = (0, 0x04e4);
pub(crate) const MMVM_L2_CNTL2: (u8, u32) = (0, 0x04e5);
pub(crate) const MMVM_L2_CNTL3: (u8, u32) = (0, 0x04e6);
pub(crate) const MMVM_L2_CNTL4: (u8, u32) = (0, 0x04fd);
pub(crate) const MMVM_L2_CNTL5: (u8, u32) = (0, 0x0503);
pub(crate) const MMVM_L2_PROTECTION_FAULT_CNTL2: (u8, u32) = (0, 0x04ed);
pub(crate) const MMVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32: (u8, u32) = (0, 0x04f4);
pub(crate) const MMVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32: (u8, u32) = (0, 0x04f5);
pub(crate) const MMVM_L2_PROTECTION_FAULT_STATUS_LO32: (u8, u32) = (0, 0x04f0);
pub(crate) const MMVM_L2_PROTECTION_FAULT_ADDR_LO32: (u8, u32) = (0, 0x04f2);
pub(crate) const MMVM_L2_PROTECTION_FAULT_ADDR_HI32: (u8, u32) = (0, 0x04f3);
pub(crate) const MMVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_LO32: (u8, u32) = (0, 0x04f7);
pub(crate) const MMVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_HI32: (u8, u32) = (0, 0x04f8);
pub(crate) const MMVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_LO32: (u8, u32) = (0, 0x04f9);
pub(crate) const MMVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_HI32: (u8, u32) = (0, 0x04fa);
pub(crate) const MMVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_LO32: (u8, u32) = (0, 0x04fb);
pub(crate) const MMVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_HI32: (u8, u32) = (0, 0x04fc);
pub(crate) const MMVM_CONTEXT0_CNTL: (u8, u32) = (0, 0x0564);
pub(crate) const MMVM_CONTEXT1_CNTL: (u8, u32) = (0, 0x0565);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32: (u8, u32) = (0, 0x05cf);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32: (u8, u32) = (0, 0x05d0);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32: (u8, u32) = (0, 0x05ef);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32: (u8, u32) = (0, 0x05f0);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32: (u8, u32) = (0, 0x060f);
pub(crate) const MMVM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32: (u8, u32) = (0, 0x0610);
pub(crate) const MMVM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32: (u8, u32) = (0, 0x05f1);
pub(crate) const MMVM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32: (u8, u32) = (0, 0x05f2);
pub(crate) const MMVM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32: (u8, u32) = (0, 0x0611);
pub(crate) const MMVM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32: (u8, u32) = (0, 0x0612);
pub(crate) const MMVM_INVALIDATE_ENG0_SEM: (u8, u32) = (0, 0x0575);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ: (u8, u32) = (0, 0x0587);
pub(crate) const MMVM_INVALIDATE_ENG0_ACK: (u8, u32) = (0, 0x0599);
pub(crate) const MMVM_INVALIDATE_ENG1_REQ: (u8, u32) = (0, 0x0588);

pub(crate) const MMMC_VM_FB_LOCATION_BASE_FB_BASE: (u32, u32) = (0, 0x00ffffff);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL_ENABLE_L1_TLB: (u32, u32) = (0, 0x00000001);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL_SYSTEM_ACCESS_MODE: (u32, u32) = (3, 0x00000018);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL_SYSTEM_APERTURE_UNMAPPED_ACCESS: (u32, u32) = (5, 0x00000020);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL_ENABLE_ADVANCED_DRIVER_MODEL: (u32, u32) = (6, 0x00000040);
pub(crate) const MMMC_VM_MX_L1_TLB_CNTL_MTYPE: (u32, u32) = (11, 0x00001800);
pub(crate) const MMVM_L2_CNTL_ENABLE_L2_CACHE: (u32, u32) = (0, 0x00000001);
pub(crate) const MMVM_L2_CNTL_ENABLE_L2_FRAGMENT_PROCESSING: (u32, u32) = (1, 0x00000002);
pub(crate) const MMVM_L2_CNTL_ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY: (u32, u32) = (11, 0x00000800);
pub(crate) const MMVM_L2_CNTL_L2_PDE0_CACHE_TAG_GENERATION_MODE: (u32, u32) = (8, 0x00000100);
pub(crate) const MMVM_L2_CNTL_PDE_FAULT_CLASSIFICATION: (u32, u32) = (18, 0x00040000);
pub(crate) const MMVM_L2_CNTL_CONTEXT1_IDENTITY_ACCESS_MODE: (u32, u32) = (19, 0x00180000);
pub(crate) const MMVM_L2_CNTL_IDENTITY_MODE_FRAGMENT_SIZE: (u32, u32) = (21, 0x03e00000);
pub(crate) const MMVM_L2_CNTL2_INVALIDATE_ALL_L1_TLBS: (u32, u32) = (0, 0x00000001);
pub(crate) const MMVM_L2_CNTL2_INVALIDATE_L2_CACHE: (u32, u32) = (1, 0x00000002);
pub(crate) const MMVM_L2_CNTL3_BANK_SELECT: (u32, u32) = (0, 0x0000003f);
pub(crate) const MMVM_L2_CNTL3_L2_CACHE_BIGK_FRAGMENT_SIZE: (u32, u32) = (15, 0x000f8000);
pub(crate) const MMVM_L2_CNTL4_VMC_TAP_PDE_REQUEST_PHYSICAL: (u32, u32) = (6, 0x00000040);
pub(crate) const MMVM_L2_CNTL4_VMC_TAP_PTE_REQUEST_PHYSICAL: (u32, u32) = (7, 0x00000080);
pub(crate) const MMVM_L2_CNTL5_L2_CACHE_SMALLK_FRAGMENT_SIZE: (u32, u32) = (0, 0x0000001f);
pub(crate) const MMVM_L2_PROTECTION_FAULT_CNTL2_ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY: (u32, u32) = (18, 0x00040000);
pub(crate) const MMVM_CONTEXT0_CNTL_ENABLE_CONTEXT: (u32, u32) = (0, 0x00000001);
pub(crate) const MMVM_CONTEXT0_CNTL_PAGE_TABLE_DEPTH: (u32, u32) = (1, 0x00000006);
pub(crate) const MMVM_CONTEXT0_CNTL_RETRY_PERMISSION_OR_INVALID_PAGE_FAULT: (u32, u32) = (8, 0x00000100);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_PER_VMID_INVALIDATE_REQ: (u32, u32) = (0, 0x0000ffff);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_FLUSH_TYPE: (u32, u32) = (16, 0x00070000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PTES: (u32, u32) = (19, 0x00080000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE0: (u32, u32) = (20, 0x00100000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE1: (u32, u32) = (21, 0x00200000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE2: (u32, u32) = (22, 0x00400000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L1_PTES: (u32, u32) = (23, 0x00800000);
pub(crate) const MMVM_INVALIDATE_ENG0_REQ_CLEAR_PROTECTION_FAULT_STATUS_ADDR: (u32, u32) = (24, 0x01000000);

pub(crate) const MMVM_L2_CNTL3_DEFAULT: u32 = 0x80100007;
pub(crate) const MMVM_L2_CNTL4_DEFAULT: u32 = 0x000000c1;
pub(crate) const MMVM_L2_CNTL5_DEFAULT: u32 = 0x00003fe0;
