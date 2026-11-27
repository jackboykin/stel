//! GFXHUB 12.0 VM and aperture registers (under GC block) and extracted L2 cache defaults.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/gc/gc_12_0_0_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/gc/gc_12_0_0_sh_mask.h`
//! - `drivers/gpu/drm/amd/amdgpu/gfxhub_v12_0.c`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::reg::{Field, Reg};

#[cfg(any(test, feature = "mock"))]
pub(crate) const GCMC_VM_FB_LOCATION_BASE: Reg = Reg::extracted(0, 0x1614);
#[cfg(any(test, feature = "mock"))]
pub(crate) const GCMC_VM_FB_LOCATION_TOP: Reg = Reg::extracted(0, 0x1615);
#[cfg(any(test, feature = "mock"))]
pub(crate) const GCMC_VM_FB_OFFSET: Reg = Reg::extracted(0, 0x15a7);
pub(crate) const GCMC_VM_AGP_BASE: Reg = Reg::extracted(0, 0x1618);
pub(crate) const GCMC_VM_AGP_BOT: Reg = Reg::extracted(0, 0x1617);
pub(crate) const GCMC_VM_AGP_TOP: Reg = Reg::extracted(0, 0x1616);
pub(crate) const GCMC_VM_SYSTEM_APERTURE_LOW_ADDR: Reg = Reg::extracted(0, 0x1619);
pub(crate) const GCMC_VM_SYSTEM_APERTURE_HIGH_ADDR: Reg = Reg::extracted(0, 0x161a);
pub(crate) const GCMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB: Reg = Reg::extracted(0, 0x15a8);
pub(crate) const GCMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB: Reg = Reg::extracted(0, 0x15a9);
pub(crate) const GCMC_VM_MX_L1_TLB_CNTL: Reg = Reg::extracted(0, 0x161b);
pub(crate) const GCVM_L2_CNTL: Reg = Reg::extracted(0, 0x15c4);
pub(crate) const GCVM_L2_CNTL2: Reg = Reg::extracted(0, 0x15c5);
pub(crate) const GCVM_L2_CNTL3: Reg = Reg::extracted(0, 0x15c6);
pub(crate) const GCVM_L2_CNTL4: Reg = Reg::extracted(0, 0x15dd);
pub(crate) const GCVM_L2_CNTL5: Reg = Reg::extracted(0, 0x15e3);
pub(crate) const GCVM_L2_PROTECTION_FAULT_CNTL2: Reg = Reg::extracted(0, 0x15cd);
pub(crate) const GCVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32: Reg = Reg::extracted(0, 0x15d4);
pub(crate) const GCVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32: Reg = Reg::extracted(0, 0x15d5);
pub(crate) const GCVM_L2_PROTECTION_FAULT_STATUS_LO32: Reg = Reg::extracted(0, 0x15d0);
pub(crate) const GCVM_L2_PROTECTION_FAULT_ADDR_LO32: Reg = Reg::extracted(0, 0x15d2);
pub(crate) const GCVM_L2_PROTECTION_FAULT_ADDR_HI32: Reg = Reg::extracted(0, 0x15d3);
pub(crate) const GCVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_LO32: Reg = Reg::extracted(0, 0x15d7);
pub(crate) const GCVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_HI32: Reg = Reg::extracted(0, 0x15d8);
pub(crate) const GCVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_LO32: Reg = Reg::extracted(0, 0x15d9);
pub(crate) const GCVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_HI32: Reg = Reg::extracted(0, 0x15da);
pub(crate) const GCVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_LO32: Reg = Reg::extracted(0, 0x15db);
pub(crate) const GCVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_HI32: Reg = Reg::extracted(0, 0x15dc);
pub(crate) const GCVM_CONTEXT0_CNTL: Reg = Reg::extracted(0, 0x1624);
pub(crate) const GCVM_CONTEXT1_CNTL: Reg = Reg::extracted(0, 0x1625);
pub(crate) const GCVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32: Reg = Reg::extracted(0, 0x168f);
pub(crate) const GCVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32: Reg = Reg::extracted(0, 0x1690);
pub(crate) const GCVM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32: Reg = Reg::extracted(0, 0x16af);
pub(crate) const GCVM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32: Reg = Reg::extracted(0, 0x16b0);
pub(crate) const GCVM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32: Reg = Reg::extracted(0, 0x16cf);
pub(crate) const GCVM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32: Reg = Reg::extracted(0, 0x16d0);
pub(crate) const GCVM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32: Reg = Reg::extracted(0, 0x16b1);
pub(crate) const GCVM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32: Reg = Reg::extracted(0, 0x16b2);
pub(crate) const GCVM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32: Reg = Reg::extracted(0, 0x16d1);
pub(crate) const GCVM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32: Reg = Reg::extracted(0, 0x16d2);
pub(crate) const GCVM_INVALIDATE_ENG0_REQ: Reg = Reg::extracted(0, 0x1647);
pub(crate) const GCVM_INVALIDATE_ENG0_ACK: Reg = Reg::extracted(0, 0x1659);
pub(crate) const GCVM_INVALIDATE_ENG0_ADDR_RANGE_LO32: Reg = Reg::extracted(0, 0x166b);
pub(crate) const GCVM_INVALIDATE_ENG0_ADDR_RANGE_HI32: Reg = Reg::extracted(0, 0x166c);
pub(crate) const GCVM_INVALIDATE_ENG1_REQ: Reg = Reg::extracted(0, 0x1648);
pub(crate) const GCVM_INVALIDATE_ENG1_ADDR_RANGE_LO32: Reg = Reg::extracted(0, 0x166d);

pub(crate) const GCMC_VM_MX_L1_TLB_CNTL_ENABLE_L1_TLB: Field = Field::extracted(0, 0x00000001);
pub(crate) const GCMC_VM_MX_L1_TLB_CNTL_SYSTEM_ACCESS_MODE: Field = Field::extracted(3, 0x00000018);
pub(crate) const GCMC_VM_MX_L1_TLB_CNTL_SYSTEM_APERTURE_UNMAPPED_ACCESS: Field = Field::extracted(5, 0x00000020);
pub(crate) const GCMC_VM_MX_L1_TLB_CNTL_ENABLE_ADVANCED_DRIVER_MODEL: Field = Field::extracted(6, 0x00000040);
pub(crate) const GCMC_VM_MX_L1_TLB_CNTL_MTYPE: Field = Field::extracted(11, 0x00001800);
pub(crate) const GCVM_L2_CNTL_ENABLE_L2_CACHE: Field = Field::extracted(0, 0x00000001);
pub(crate) const GCVM_L2_CNTL_ENABLE_L2_FRAGMENT_PROCESSING: Field = Field::extracted(1, 0x00000002);
pub(crate) const GCVM_L2_CNTL_ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY: Field = Field::extracted(11, 0x00000800);
pub(crate) const GCVM_L2_CNTL_L2_PDE0_CACHE_TAG_GENERATION_MODE: Field = Field::extracted(8, 0x00000100);
pub(crate) const GCVM_L2_CNTL_PDE_FAULT_CLASSIFICATION: Field = Field::extracted(18, 0x00040000);
pub(crate) const GCVM_L2_CNTL_CONTEXT1_IDENTITY_ACCESS_MODE: Field = Field::extracted(19, 0x00180000);
pub(crate) const GCVM_L2_CNTL_IDENTITY_MODE_FRAGMENT_SIZE: Field = Field::extracted(21, 0x03e00000);
pub(crate) const GCVM_L2_CNTL2_INVALIDATE_ALL_L1_TLBS: Field = Field::extracted(0, 0x00000001);
pub(crate) const GCVM_L2_CNTL2_INVALIDATE_L2_CACHE: Field = Field::extracted(1, 0x00000002);
pub(crate) const GCVM_L2_CNTL3_BANK_SELECT: Field = Field::extracted(0, 0x0000003f);
pub(crate) const GCVM_L2_CNTL3_L2_CACHE_BIGK_FRAGMENT_SIZE: Field = Field::extracted(15, 0x000f8000);
pub(crate) const GCVM_L2_CNTL4_VMC_TAP_PDE_REQUEST_PHYSICAL: Field = Field::extracted(6, 0x00000040);
pub(crate) const GCVM_L2_CNTL4_VMC_TAP_PTE_REQUEST_PHYSICAL: Field = Field::extracted(7, 0x00000080);
pub(crate) const GCVM_L2_CNTL5_L2_CACHE_SMALLK_FRAGMENT_SIZE: Field = Field::extracted(0, 0x0000001f);
pub(crate) const GCVM_L2_PROTECTION_FAULT_CNTL2_ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY: Field = Field::extracted(18, 0x00040000);
pub(crate) const GCVM_CONTEXT0_CNTL_ENABLE_CONTEXT: Field = Field::extracted(0, 0x00000001);
pub(crate) const GCVM_CONTEXT0_CNTL_PAGE_TABLE_DEPTH: Field = Field::extracted(1, 0x00000006);
pub(crate) const GCVM_CONTEXT0_CNTL_RETRY_PERMISSION_OR_INVALID_PAGE_FAULT: Field = Field::extracted(8, 0x00000100);
pub(crate) const GCVM_CONTEXT1_CNTL_ENABLE_CONTEXT: Field = Field::extracted(0, 0x00000001);
pub(crate) const GCVM_CONTEXT1_CNTL_PAGE_TABLE_DEPTH: Field = Field::extracted(1, 0x00000006);
pub(crate) const GCVM_CONTEXT1_CNTL_RANGE_PROTECTION_FAULT_ENABLE_INTERRUPT: Field = Field::extracted(10, 0x00000400);
pub(crate) const GCVM_CONTEXT1_CNTL_RANGE_PROTECTION_FAULT_ENABLE_DEFAULT: Field = Field::extracted(11, 0x00000800);
pub(crate) const GCVM_CONTEXT1_CNTL_DUMMY_PAGE_PROTECTION_FAULT_ENABLE_INTERRUPT: Field = Field::extracted(12, 0x00001000);
pub(crate) const GCVM_CONTEXT1_CNTL_DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT: Field = Field::extracted(13, 0x00002000);
pub(crate) const GCVM_CONTEXT1_CNTL_PDE0_PROTECTION_FAULT_ENABLE_INTERRUPT: Field = Field::extracted(14, 0x00004000);
pub(crate) const GCVM_CONTEXT1_CNTL_PDE0_PROTECTION_FAULT_ENABLE_DEFAULT: Field = Field::extracted(15, 0x00008000);
pub(crate) const GCVM_CONTEXT1_CNTL_VALID_PROTECTION_FAULT_ENABLE_INTERRUPT: Field = Field::extracted(16, 0x00010000);
pub(crate) const GCVM_CONTEXT1_CNTL_VALID_PROTECTION_FAULT_ENABLE_DEFAULT: Field = Field::extracted(17, 0x00020000);
pub(crate) const GCVM_CONTEXT1_CNTL_READ_PROTECTION_FAULT_ENABLE_INTERRUPT: Field = Field::extracted(18, 0x00040000);
pub(crate) const GCVM_CONTEXT1_CNTL_READ_PROTECTION_FAULT_ENABLE_DEFAULT: Field = Field::extracted(19, 0x00080000);
pub(crate) const GCVM_CONTEXT1_CNTL_WRITE_PROTECTION_FAULT_ENABLE_INTERRUPT: Field = Field::extracted(20, 0x00100000);
pub(crate) const GCVM_CONTEXT1_CNTL_WRITE_PROTECTION_FAULT_ENABLE_DEFAULT: Field = Field::extracted(21, 0x00200000);
pub(crate) const GCVM_CONTEXT1_CNTL_EXECUTE_PROTECTION_FAULT_ENABLE_INTERRUPT: Field = Field::extracted(22, 0x00400000);
pub(crate) const GCVM_CONTEXT1_CNTL_EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT: Field = Field::extracted(23, 0x00800000);
pub(crate) const GCVM_CONTEXT1_CNTL_PAGE_TABLE_BLOCK_SIZE: Field = Field::extracted(4, 0x000000f0);
pub(crate) const GCVM_CONTEXT1_CNTL_RETRY_PERMISSION_OR_INVALID_PAGE_FAULT: Field = Field::extracted(8, 0x00000100);

pub(crate) const GCVM_L2_CNTL3_DEFAULT: u32 = 0x80120007;
pub(crate) const GCVM_L2_CNTL4_DEFAULT: u32 = 0x000000c1;
pub(crate) const GCVM_L2_CNTL5_DEFAULT: u32 = 0x00003fe0;
