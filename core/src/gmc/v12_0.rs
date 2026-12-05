use core::num::NonZeroU16;

use super::super::discovery_defs::{GC_HWID, MMHUB_HWID};
use super::super::error::{Error, ErrorKind};
use super::super::mem::Page;
use super::super::platform::{LogLevel, Platform, field_get, field_set, rreg32, wreg32};
use super::super::props::IpTable;
use super::super::reg::{Reg, RegAt};
use super::super::vm::MAX_VM_PFN;
use super::super::vm_defs::{AMDGPU_PTE_VALID, MTYPE_UC};
use super::{gfxhub_v12_0_regs as gh, mmhub_v4_1_0_regs as mh};

/// 4-level page tables (`PDB2 -> PDB1 -> PDB0 -> PTB`) correspond to `PAGE_TABLE_DEPTH = 3`.
pub(crate) const GFX12_PAGE_TABLE_DEPTH: u32 = 3;

/// TLB invalidation engine index used by bare-metal GMC (`gmc_v12_0.c:211`).
const TLB_INV_ENG: u32 = 17;

/// GMC aperture parameters read from MMHUB hardware registers.
///
/// Centralizes the two hardware VRAM address translations (`gmc_v12_0.c:485-490, 693-708`):
/// - `vram_to_mc`: `fb_base + vram_offset` (flat VMID 0 MC addresses for PSP, SMU, IH, CSB, MES).
/// - `vram_to_phys`: `fb_offset + vram_offset` (physical VRAM addresses for VM page-table
///   bases, PDEs/PTEs, and `SYSTEM_APERTURE_DEFAULT_ADDR`).
#[derive(Debug, Clone, Copy, Default)]
pub struct GmcConfig {
    pub fb_base: u64,
    pub fb_offset: u64,
    pub vram_size: u64,
    pub vm_cntx_cntl: u32,
}

impl GmcConfig {
    /// Translate a VRAM byte offset into its GPU Memory Controller (MC) address (`gmc_v12_0.c:693-708`).
    #[inline]
    pub const fn vram_to_mc(&self, vram_offset: u64) -> u64 {
        self.fb_base + vram_offset
    }

    /// Translate a VRAM byte offset into its physical VRAM address for VM page tables
    /// and default-page registers (`gmc_v12_0.c:485-490, 708`, `amdgpu_vm.c:1354`).
    #[inline]
    pub const fn vram_to_phys(&self, vram_offset: u64) -> u64 {
        self.fb_offset + vram_offset
    }

    /// Where in vram a physical address is, if it is in vram.
    #[inline]
    pub fn phys_to_vram(&self, phys_addr: u64) -> Option<u64> {
        phys_addr
            .checked_sub(self.fb_offset)
            .filter(|&at| at < self.vram_size)
    }
}

pub(crate) fn probe_aperture<P: Platform>(
    p: &P,
    ips: &IpTable,
    vram_size: u64,
) -> Result<GmcConfig, Error> {
    let base_reg = ips.reg_offset(MMHUB_HWID, mh::MMMC_VM_FB_LOCATION_BASE)?;
    let off_reg = ips.reg_offset(MMHUB_HWID, mh::MMMC_VM_FB_OFFSET)?;

    let fb_base =
        (field_get(rreg32(p, base_reg), mh::MMMC_VM_FB_LOCATION_BASE_FB_BASE) as u64) << 24;
    // VMID 0's [0, 4 KiB) page would overlap vram and the scanout if the
    // framebuffer sat at mc 0.
    if fb_base == 0 {
        return Err(ErrorKind::UnsupportedHardware.at(
            "MMMC_VM_FB_LOCATION_BASE nonzero",
            base_reg,
            rreg32(p, base_reg),
        ));
    }
    let fb_offset = (rreg32(p, off_reg) as u64) << 24;

    Ok(GmcConfig {
        fb_base,
        fb_offset,
        vram_size,
        vm_cntx_cntl: build_vm_cntx_cntl(),
    })
}

fn check_hub_inputs(cfg: &GmcConfig, dummy_page_dma_addr: u64) -> Result<(), Error> {
    let inputs = [
        ("framebuffer base", cfg.fb_base),
        ("dummy page", dummy_page_dma_addr),
    ];
    match inputs.iter().find(|i| i.1 == 0) {
        Some(&(what, _)) => Err(ErrorKind::InvalidArgument.at(what, 0u8, 0u8)),
        None => Ok(()),
    }
}

pub(crate) fn init_mmhub<P: Platform>(
    p: &P,
    ips: &IpTable,
    cfg: &GmcConfig,
    scratch: Page,
    vmid0_pt: Page,
    dummy_page_dma_addr: u64,
) -> Result<(), Error> {
    check_hub_inputs(cfg, dummy_page_dma_addr)?;
    init_mmhub_apertures(p, ips, cfg, scratch, dummy_page_dma_addr)?;
    init_mmhub_cache(p, ips)?;
    init_mmhub_contexts(p, ips, cfg, vmid0_pt)
}

fn init_mmhub_apertures<P: Platform>(
    p: &P,
    ips: &IpTable,
    cfg: &GmcConfig,
    scratch: Page,
    dummy_page_dma_addr: u64,
) -> Result<(), Error> {
    let fb_end = cfg.fb_base + cfg.vram_size - 1;
    // Disable AGP aperture by placing BOT > TOP (matches amdgpu no-AGP).
    wreg32(p, ips.reg_offset(MMHUB_HWID, mh::MMMC_VM_AGP_BASE)?, 0);
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMMC_VM_AGP_BOT)?,
        0x00ff_ffff,
    );
    wreg32(p, ips.reg_offset(MMHUB_HWID, mh::MMMC_VM_AGP_TOP)?, 0);

    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMMC_VM_SYSTEM_APERTURE_LOW_ADDR)?,
        (cfg.fb_base >> 18) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMMC_VM_SYSTEM_APERTURE_HIGH_ADDR)?,
        (fb_end >> 18) as u32,
    );

    let default_addr = cfg.vram_to_phys(scratch.offset());
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB)?,
        (default_addr >> 12) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB)?,
        (default_addr >> 44) as u32,
    );

    // Redirect protection faults to host DMA dummy page (never VRAM 0 / scanout).
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32)?,
        (dummy_page_dma_addr >> 12) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32)?,
        (dummy_page_dma_addr >> 44) as u32,
    );
    let pf2_reg = ips.reg_offset(MMHUB_HWID, mh::MMVM_L2_PROTECTION_FAULT_CNTL2)?;
    let pf2 = field_set(
        rreg32(p, pf2_reg),
        mh::MMVM_L2_PROTECTION_FAULT_CNTL2_ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY,
        1,
    );
    wreg32(p, pf2_reg, pf2);
    Ok(())
}

fn init_mmhub_cache<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    let l1_reg = ips.reg_offset(MMHUB_HWID, mh::MMMC_VM_MX_L1_TLB_CNTL)?;
    let mut l1 = rreg32(p, l1_reg);
    l1 = field_set(l1, mh::MMMC_VM_MX_L1_TLB_CNTL_ENABLE_L1_TLB, 1);
    l1 = field_set(l1, mh::MMMC_VM_MX_L1_TLB_CNTL_SYSTEM_ACCESS_MODE, 3);
    l1 = field_set(
        l1,
        mh::MMMC_VM_MX_L1_TLB_CNTL_SYSTEM_APERTURE_UNMAPPED_ACCESS,
        0,
    );
    l1 = field_set(
        l1,
        mh::MMMC_VM_MX_L1_TLB_CNTL_ENABLE_ADVANCED_DRIVER_MODEL,
        1,
    );
    l1 = field_set(l1, mh::MMMC_VM_MX_L1_TLB_CNTL_MTYPE, MTYPE_UC as u32);
    wreg32(p, l1_reg, l1);

    let l2_reg = ips.reg_offset(MMHUB_HWID, mh::MMVM_L2_CNTL)?;
    let mut l2 = rreg32(p, l2_reg);
    l2 = field_set(l2, mh::MMVM_L2_CNTL_ENABLE_L2_CACHE, 1);
    l2 = field_set(l2, mh::MMVM_L2_CNTL_ENABLE_L2_FRAGMENT_PROCESSING, 0);
    l2 = field_set(
        l2,
        mh::MMVM_L2_CNTL_ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY,
        1,
    );
    l2 = field_set(l2, mh::MMVM_L2_CNTL_L2_PDE0_CACHE_TAG_GENERATION_MODE, 0);
    l2 = field_set(l2, mh::MMVM_L2_CNTL_PDE_FAULT_CLASSIFICATION, 0);
    l2 = field_set(l2, mh::MMVM_L2_CNTL_CONTEXT1_IDENTITY_ACCESS_MODE, 1);
    l2 = field_set(l2, mh::MMVM_L2_CNTL_IDENTITY_MODE_FRAGMENT_SIZE, 0);
    wreg32(p, l2_reg, l2);

    let l2_2_reg = ips.reg_offset(MMHUB_HWID, mh::MMVM_L2_CNTL2)?;
    let mut l2_2 = rreg32(p, l2_2_reg);
    l2_2 = field_set(l2_2, mh::MMVM_L2_CNTL2_INVALIDATE_ALL_L1_TLBS, 1);
    l2_2 = field_set(l2_2, mh::MMVM_L2_CNTL2_INVALIDATE_L2_CACHE, 1);
    wreg32(p, l2_2_reg, l2_2);

    let mut l2_3 = mh::MMVM_L2_CNTL3_DEFAULT;
    l2_3 = field_set(l2_3, mh::MMVM_L2_CNTL3_BANK_SELECT, 9);
    l2_3 = field_set(l2_3, mh::MMVM_L2_CNTL3_L2_CACHE_BIGK_FRAGMENT_SIZE, 6);
    wreg32(p, ips.reg_offset(MMHUB_HWID, mh::MMVM_L2_CNTL3)?, l2_3);

    let mut l2_4 = mh::MMVM_L2_CNTL4_DEFAULT;
    l2_4 = field_set(l2_4, mh::MMVM_L2_CNTL4_VMC_TAP_PDE_REQUEST_PHYSICAL, 0);
    l2_4 = field_set(l2_4, mh::MMVM_L2_CNTL4_VMC_TAP_PTE_REQUEST_PHYSICAL, 0);
    wreg32(p, ips.reg_offset(MMHUB_HWID, mh::MMVM_L2_CNTL4)?, l2_4);

    let l2_5 = field_set(
        mh::MMVM_L2_CNTL5_DEFAULT,
        mh::MMVM_L2_CNTL5_L2_CACHE_SMALLK_FRAGMENT_SIZE,
        0,
    );
    wreg32(p, ips.reg_offset(MMHUB_HWID, mh::MMVM_L2_CNTL5)?, l2_5);

    disable_identity_aperture(
        p,
        ips,
        MMHUB_HWID,
        [
            mh::MMVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_LO32,
            mh::MMVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_HI32,
            mh::MMVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_LO32,
            mh::MMVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_HI32,
            mh::MMVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_LO32,
            mh::MMVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_HI32,
        ],
    )
}

fn init_mmhub_contexts<P: Platform>(
    p: &P,
    ips: &IpTable,
    cfg: &GmcConfig,
    vmid0_pt: Page,
) -> Result<(), Error> {
    // Point VMID 0 at a real zeroed 4 KiB flat page table (`START=0, END=0`,
    // `PAGE_TABLE_DEPTH=0`, `BASE=vram_to_phys(vmid0_pt) | VALID`), matching
    // `mmhub_v4_1_0.c:135-150` and `amdgpu_gmc_pd_addr` (`gmc_v12_0.c:488-490`).
    // VRAM MC addresses in `[fb_base, fb_end]` stay outside `[0, 4 KiB)` and hit flat VRAM.
    let pt_base = cfg.vram_to_phys(vmid0_pt.offset()) | AMDGPU_PTE_VALID;
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32)?,
        0,
    );
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32)?,
        0,
    );
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32)?,
        0,
    );
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32)?,
        0,
    );
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32)?,
        pt_base as u32,
    );
    wreg32(
        p,
        ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32)?,
        (pt_base >> 32) as u32,
    );

    let ctx0_reg = ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT0_CNTL)?;
    let mut ctx0 = rreg32(p, ctx0_reg);
    ctx0 = field_set(ctx0, mh::MMVM_CONTEXT0_CNTL_ENABLE_CONTEXT, 1);
    ctx0 = field_set(ctx0, mh::MMVM_CONTEXT0_CNTL_PAGE_TABLE_DEPTH, 0);
    ctx0 = field_set(
        ctx0,
        mh::MMVM_CONTEXT0_CNTL_RETRY_PERMISSION_OR_INVALID_PAGE_FAULT,
        0,
    );
    wreg32(p, ctx0_reg, ctx0);

    let ctx1_base = ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT1_CNTL)?;
    let start_lo = ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32)?;
    let start_hi = ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32)?;
    let end_lo = ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32)?;
    let end_hi = ips.reg_offset(MMHUB_HWID, mh::MMVM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32)?;
    let max_pfn = MAX_VM_PFN - 1;

    for i in 0..15u32 {
        wreg32(p, ctx1_base.after(i), cfg.vm_cntx_cntl);
        wreg32(p, start_lo.after(i * 2), 0);
        wreg32(p, start_hi.after(i * 2), 0);
        wreg32(p, end_lo.after(i * 2), max_pfn as u32);
        wreg32(p, end_hi.after(i * 2), (max_pfn >> 32) as u32);
    }
    Ok(())
}

pub(crate) fn init_gfxhub<P: Platform>(
    p: &P,
    ips: &IpTable,
    cfg: &GmcConfig,
    scratch: Page,
    vmid0_pt: Page,
    dummy_page_dma_addr: u64,
) -> Result<(), Error> {
    check_hub_inputs(cfg, dummy_page_dma_addr)?;
    init_gfxhub_apertures(p, ips, cfg, scratch, dummy_page_dma_addr)?;
    init_gfxhub_cache(p, ips)?;
    init_gfxhub_contexts(p, ips, cfg, vmid0_pt)?;
    flush_gfxhub_tlb(p, ips, 0xffff)
}

fn init_gfxhub_apertures<P: Platform>(
    p: &P,
    ips: &IpTable,
    cfg: &GmcConfig,
    scratch: Page,
    dummy_page_dma_addr: u64,
) -> Result<(), Error> {
    // Bare-metal GFXHUB leaves GCMC_VM_FB_LOCATION_BASE/TOP/OFFSET as programmed
    // by VBIOS/IFWI (`gfxhub_v12_0.c:368` writes them only under SR-IOV).
    let fb_end = cfg.fb_base + cfg.vram_size - 1;
    wreg32(p, ips.reg_offset(GC_HWID, gh::GCMC_VM_AGP_BASE)?, 0);
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCMC_VM_AGP_BOT)?,
        0x00ff_ffff,
    );
    wreg32(p, ips.reg_offset(GC_HWID, gh::GCMC_VM_AGP_TOP)?, 0);

    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCMC_VM_SYSTEM_APERTURE_LOW_ADDR)?,
        (cfg.fb_base >> 18) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCMC_VM_SYSTEM_APERTURE_HIGH_ADDR)?,
        (fb_end >> 18) as u32,
    );

    let default_addr = cfg.vram_to_phys(scratch.offset());
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB)?,
        (default_addr >> 12) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB)?,
        (default_addr >> 44) as u32,
    );

    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32)?,
        (dummy_page_dma_addr >> 12) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32)?,
        (dummy_page_dma_addr >> 44) as u32,
    );
    let pf2_reg = ips.reg_offset(GC_HWID, gh::GCVM_L2_PROTECTION_FAULT_CNTL2)?;
    let pf2 = field_set(
        rreg32(p, pf2_reg),
        gh::GCVM_L2_PROTECTION_FAULT_CNTL2_ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY,
        1,
    );
    wreg32(p, pf2_reg, pf2);
    Ok(())
}

fn init_gfxhub_cache<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    let l1_reg = ips.reg_offset(GC_HWID, gh::GCMC_VM_MX_L1_TLB_CNTL)?;
    let mut l1 = rreg32(p, l1_reg);
    l1 = field_set(l1, gh::GCMC_VM_MX_L1_TLB_CNTL_ENABLE_L1_TLB, 1);
    l1 = field_set(l1, gh::GCMC_VM_MX_L1_TLB_CNTL_SYSTEM_ACCESS_MODE, 3);
    l1 = field_set(
        l1,
        gh::GCMC_VM_MX_L1_TLB_CNTL_SYSTEM_APERTURE_UNMAPPED_ACCESS,
        0,
    );
    l1 = field_set(
        l1,
        gh::GCMC_VM_MX_L1_TLB_CNTL_ENABLE_ADVANCED_DRIVER_MODEL,
        1,
    );
    l1 = field_set(l1, gh::GCMC_VM_MX_L1_TLB_CNTL_MTYPE, MTYPE_UC as u32);
    wreg32(p, l1_reg, l1);

    let l2_reg = ips.reg_offset(GC_HWID, gh::GCVM_L2_CNTL)?;
    let mut l2 = rreg32(p, l2_reg);
    l2 = field_set(l2, gh::GCVM_L2_CNTL_ENABLE_L2_CACHE, 1);
    l2 = field_set(l2, gh::GCVM_L2_CNTL_ENABLE_L2_FRAGMENT_PROCESSING, 0);
    l2 = field_set(
        l2,
        gh::GCVM_L2_CNTL_ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY,
        1,
    );
    l2 = field_set(l2, gh::GCVM_L2_CNTL_L2_PDE0_CACHE_TAG_GENERATION_MODE, 0);
    l2 = field_set(l2, gh::GCVM_L2_CNTL_PDE_FAULT_CLASSIFICATION, 0);
    l2 = field_set(l2, gh::GCVM_L2_CNTL_CONTEXT1_IDENTITY_ACCESS_MODE, 1);
    l2 = field_set(l2, gh::GCVM_L2_CNTL_IDENTITY_MODE_FRAGMENT_SIZE, 0);
    wreg32(p, l2_reg, l2);

    let l2_2_reg = ips.reg_offset(GC_HWID, gh::GCVM_L2_CNTL2)?;
    let mut l2_2 = rreg32(p, l2_2_reg);
    l2_2 = field_set(l2_2, gh::GCVM_L2_CNTL2_INVALIDATE_ALL_L1_TLBS, 1);
    l2_2 = field_set(l2_2, gh::GCVM_L2_CNTL2_INVALIDATE_L2_CACHE, 1);
    wreg32(p, l2_2_reg, l2_2);

    let mut l2_3 = gh::GCVM_L2_CNTL3_DEFAULT;
    l2_3 = field_set(l2_3, gh::GCVM_L2_CNTL3_BANK_SELECT, 9);
    l2_3 = field_set(l2_3, gh::GCVM_L2_CNTL3_L2_CACHE_BIGK_FRAGMENT_SIZE, 6);
    wreg32(p, ips.reg_offset(GC_HWID, gh::GCVM_L2_CNTL3)?, l2_3);

    let mut l2_4 = gh::GCVM_L2_CNTL4_DEFAULT;
    l2_4 = field_set(l2_4, gh::GCVM_L2_CNTL4_VMC_TAP_PDE_REQUEST_PHYSICAL, 0);
    l2_4 = field_set(l2_4, gh::GCVM_L2_CNTL4_VMC_TAP_PTE_REQUEST_PHYSICAL, 0);
    wreg32(p, ips.reg_offset(GC_HWID, gh::GCVM_L2_CNTL4)?, l2_4);

    let l2_5 = field_set(
        gh::GCVM_L2_CNTL5_DEFAULT,
        gh::GCVM_L2_CNTL5_L2_CACHE_SMALLK_FRAGMENT_SIZE,
        0,
    );
    wreg32(p, ips.reg_offset(GC_HWID, gh::GCVM_L2_CNTL5)?, l2_5);

    disable_identity_aperture(
        p,
        ips,
        GC_HWID,
        [
            gh::GCVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_LO32,
            gh::GCVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_HI32,
            gh::GCVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_LO32,
            gh::GCVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_HI32,
            gh::GCVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_LO32,
            gh::GCVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_HI32,
        ],
    )
}

fn disable_identity_aperture<P: Platform>(
    p: &P,
    ips: &IpTable,
    hw_id: u16,
    regs: [Reg; 6],
) -> Result<(), Error> {
    const VALS: [u32; 6] = [0xffff_ffff, 0x0000_000f, 0, 0, 0, 0];
    for (reg, val) in regs.into_iter().zip(VALS) {
        wreg32(p, ips.reg_offset(hw_id, reg)?, val);
    }
    Ok(())
}

fn init_gfxhub_contexts<P: Platform>(
    p: &P,
    ips: &IpTable,
    cfg: &GmcConfig,
    vmid0_pt: Page,
) -> Result<(), Error> {
    let pt_base = cfg.vram_to_phys(vmid0_pt.offset()) | AMDGPU_PTE_VALID;
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32)?,
        0,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32)?,
        0,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32)?,
        0,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32)?,
        0,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32)?,
        pt_base as u32,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32)?,
        (pt_base >> 32) as u32,
    );

    let ctx0_reg = ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT0_CNTL)?;
    let mut ctx0 = rreg32(p, ctx0_reg);
    ctx0 = field_set(ctx0, gh::GCVM_CONTEXT0_CNTL_ENABLE_CONTEXT, 1);
    ctx0 = field_set(ctx0, gh::GCVM_CONTEXT0_CNTL_PAGE_TABLE_DEPTH, 0);
    ctx0 = field_set(
        ctx0,
        gh::GCVM_CONTEXT0_CNTL_RETRY_PERMISSION_OR_INVALID_PAGE_FAULT,
        0,
    );
    wreg32(p, ctx0_reg, ctx0);

    let ctx1_base = ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT1_CNTL)?;
    let start_lo = ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32)?;
    let start_hi = ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32)?;
    let end_lo = ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32)?;
    let end_hi = ips.reg_offset(GC_HWID, gh::GCVM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32)?;
    let max_pfn = MAX_VM_PFN - 1;

    for i in 0..15u32 {
        wreg32(p, ctx1_base.after(i), cfg.vm_cntx_cntl);
        wreg32(p, start_lo.after(i * 2), 0);
        wreg32(p, start_hi.after(i * 2), 0);
        wreg32(p, end_lo.after(i * 2), max_pfn as u32);
        wreg32(p, end_hi.after(i * 2), (max_pfn >> 32) as u32);
    }
    Ok(())
}

/// Invalidate TLBs for `vmid_mask` on GFXHUB 12.0 using engine 17 without semaphore
/// (`gmc_v12_0_use_invalidate_semaphore` returns false for GFXHUB).
pub(crate) fn flush_gfxhub_tlb<P: Platform>(
    p: &P,
    ips: &IpTable,
    vmid_mask: u16,
) -> Result<(), Error> {
    let eng_dist = gh::GCVM_INVALIDATE_ENG1_REQ.offset() - gh::GCVM_INVALIDATE_ENG0_REQ.offset();
    let addr_dist = gh::GCVM_INVALIDATE_ENG1_ADDR_RANGE_LO32.offset()
        - gh::GCVM_INVALIDATE_ENG0_ADDR_RANGE_LO32.offset();
    let eng = |reg, dist: u32| Ok(ips.reg_offset(GC_HWID, reg)?.after(dist * TLB_INV_ENG));
    let req = eng(gh::GCVM_INVALIDATE_ENG0_REQ, eng_dist)?;
    let ack = eng(gh::GCVM_INVALIDATE_ENG0_ACK, eng_dist)?;
    let lo = eng(gh::GCVM_INVALIDATE_ENG0_ADDR_RANGE_LO32, addr_dist)?;
    let hi = eng(gh::GCVM_INVALIDATE_ENG0_ADDR_RANGE_HI32, addr_dist)?;

    flush_hub_tlb(p, None, req, ack, Some((lo, hi)), vmid_mask)
}

pub(crate) fn point_mmhub_context<P: Platform>(
    p: &P,
    ips: &IpTable,
    context: MmhubContext,
    base: u64,
) -> Result<(), Error> {
    let mm = |reg| ips.reg_offset(MMHUB_HWID, reg);
    let pair = 2 * context.number();
    wreg32(
        p,
        mm(mh::MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32)?.after(pair),
        base as u32,
    );
    wreg32(
        p,
        mm(mh::MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32)?.after(pair),
        (base >> 32) as u32,
    );
    flush_mmhub_tlb(p, ips, context.mask())
}

#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MmhubContext(NonZeroU16);

impl MmhubContext {
    pub(crate) const fn lowest(mask: u16) -> Option<Self> {
        match NonZeroU16::new(mask.isolate_lowest_one()) {
            Some(bit) => Some(Self(bit)),
            None => None,
        }
    }

    pub(crate) const fn mask(self) -> u16 {
        self.0.get()
    }

    pub(crate) const fn number(self) -> u32 {
        self.0.trailing_zeros()
    }
}

pub(crate) fn flush_mmhub_tlb<P: Platform>(
    p: &P,
    ips: &IpTable,
    vmid_mask: u16,
) -> Result<(), Error> {
    let eng_dist = mh::MMVM_INVALIDATE_ENG1_REQ.offset() - mh::MMVM_INVALIDATE_ENG0_REQ.offset();
    let eng = |reg| {
        Ok(ips
            .reg_offset(MMHUB_HWID, reg)?
            .after(eng_dist * TLB_INV_ENG))
    };
    let sem = eng(mh::MMVM_INVALIDATE_ENG0_SEM)?;
    let req = eng(mh::MMVM_INVALIDATE_ENG0_REQ)?;
    let ack = eng(mh::MMVM_INVALIDATE_ENG0_ACK)?;
    flush_hub_tlb(p, Some(sem), req, ack, None, vmid_mask)
}

fn flush_hub_tlb<P: Platform>(
    p: &P,
    sem: Option<RegAt>,
    req: RegAt,
    ack: RegAt,
    range: Option<(RegAt, RegAt)>,
    vmid_mask: u16,
) -> Result<(), Error> {
    // A gone card reads all ones, which no answer can be.
    let held = |got: u32| got == mh::MMVM_INVALIDATE_ENG0_SEM_SEMAPHORE.mask();
    let fields = mh::MMVM_INVALIDATE_ENG0_ACK_PER_VMID_INVALIDATE_ACK.mask()
        | mh::MMVM_INVALIDATE_ENG0_ACK_SEMAPHORE.mask();
    let want = vmid_mask as u32;
    let acked = |got: u32| got & !fields == 0 && got & want == want;

    if let Some(sem_reg) = sem {
        let mut got = 0;
        for _ in 0..10_000 {
            got = rreg32(p, sem_reg);
            if held(got) {
                break;
            }
            p.delay_us(1);
        }
        if !held(got) {
            return Err(ErrorKind::GmcTimeout.at("tlb invalidate semaphore", sem_reg, got));
        }
    }

    if let Some((lo, hi)) = range {
        wreg32(p, lo, 0xffff_ffff);
        wreg32(p, hi, 0x0000_001f);
    }

    let mut req_val = 0u32;
    req_val = field_set(
        req_val,
        mh::MMVM_INVALIDATE_ENG0_REQ_PER_VMID_INVALIDATE_REQ,
        vmid_mask as u32,
    );
    req_val = field_set(req_val, mh::MMVM_INVALIDATE_ENG0_REQ_FLUSH_TYPE, 0);
    req_val = field_set(req_val, mh::MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PTES, 1);
    req_val = field_set(req_val, mh::MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE0, 1);
    req_val = field_set(req_val, mh::MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE1, 1);
    req_val = field_set(req_val, mh::MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE2, 1);
    req_val = field_set(req_val, mh::MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L1_PTES, 1);
    req_val = field_set(
        req_val,
        mh::MMVM_INVALIDATE_ENG0_REQ_CLEAR_PROTECTION_FAULT_STATUS_ADDR,
        0,
    );
    wreg32(p, req, req_val);

    let mut got = 0;
    for _ in 0..10_000 {
        got = rreg32(p, ack);
        if acked(got) {
            break;
        }
        p.delay_us(1);
    }
    if let Some(sem_reg) = sem {
        wreg32(p, sem_reg, 0);
    }

    if !acked(got) {
        return Err(ErrorKind::GmcTimeout
            .at("tlb invalidate ack", ack, got)
            .want(want));
    }
    Ok(())
}

/// Log a hub's protection fault status and the faulting va, which the hub
/// keeps as a page number in `FAULT_ADDR_HI32:LO32` (tinygrad `ip.py`).
fn dump_hub_fault<P: Platform>(p: &P, ips: &IpTable, hub: u16, regs: [Reg; 3]) {
    let rd = |reg| {
        ips.reg_offset(hub, reg)
            .map(|r| rreg32(p, r))
            .unwrap_or(0xffff_ffff)
    };
    let [status, hi, lo] = regs.map(rd);
    let va = (((hi as u64) << 32) | lo as u64) << 12;
    let name = if hub == GC_HWID { "gfxhub" } else { "mmhub" };
    p.log(
        LogLevel::Error,
        format_args!("gmc dump: {name} fault status {status:#010x} va {va:#x}"),
    );
}

/// Safe whenever MMHUB is alive.
pub(crate) fn dump_mmhub_fault_reg<P: Platform>(p: &P, ips: &IpTable) {
    dump_hub_fault(
        p,
        ips,
        MMHUB_HWID,
        [
            mh::MMVM_L2_PROTECTION_FAULT_STATUS_LO32,
            mh::MMVM_L2_PROTECTION_FAULT_ADDR_HI32,
            mh::MMVM_L2_PROTECTION_FAULT_ADDR_LO32,
        ],
    );
}

/// Only call once GC is powered.
pub(crate) fn dump_gfxhub_fault_reg<P: Platform>(p: &P, ips: &IpTable) {
    dump_hub_fault(
        p,
        ips,
        GC_HWID,
        [
            gh::GCVM_L2_PROTECTION_FAULT_STATUS_LO32,
            gh::GCVM_L2_PROTECTION_FAULT_ADDR_HI32,
            gh::GCVM_L2_PROTECTION_FAULT_ADDR_LO32,
        ],
    );
}

/// Whether either hub holds a protection fault. The status latches the first
/// fault until `PROTECTION_FAULT_CNTL`'s clear bit is written, as amdgpu does
/// once it has read it (`gmc_v12_0_process_interrupt`). A status that cannot
/// be read counts as held. Only call once GC is powered.
pub(crate) fn fault_held<P: Platform>(p: &P, ips: &IpTable) -> bool {
    [
        (MMHUB_HWID, mh::MMVM_L2_PROTECTION_FAULT_STATUS_LO32),
        (GC_HWID, gh::GCVM_L2_PROTECTION_FAULT_STATUS_LO32),
    ]
    .into_iter()
    .any(|(hub, reg)| ips.reg_offset(hub, reg).map(|r| rreg32(p, r)).ok() != Some(0))
}

pub(crate) fn dump_fault_regs<P: Platform>(p: &P, ips: &IpTable) {
    dump_mmhub_fault_reg(p, ips);
    dump_gfxhub_fault_reg(p, ips);
}

pub(crate) const fn build_vm_cntx_cntl() -> u32 {
    let mut v = 0u32;
    v = field_set(v, gh::GCVM_CONTEXT1_CNTL_ENABLE_CONTEXT, 1);
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_PAGE_TABLE_DEPTH,
        GFX12_PAGE_TABLE_DEPTH,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_RANGE_PROTECTION_FAULT_ENABLE_INTERRUPT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_RANGE_PROTECTION_FAULT_ENABLE_DEFAULT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_DUMMY_PAGE_PROTECTION_FAULT_ENABLE_INTERRUPT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_PDE0_PROTECTION_FAULT_ENABLE_INTERRUPT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_PDE0_PROTECTION_FAULT_ENABLE_DEFAULT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_VALID_PROTECTION_FAULT_ENABLE_INTERRUPT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_VALID_PROTECTION_FAULT_ENABLE_DEFAULT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_READ_PROTECTION_FAULT_ENABLE_INTERRUPT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_READ_PROTECTION_FAULT_ENABLE_DEFAULT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_WRITE_PROTECTION_FAULT_ENABLE_INTERRUPT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_WRITE_PROTECTION_FAULT_ENABLE_DEFAULT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_EXECUTE_PROTECTION_FAULT_ENABLE_INTERRUPT,
        1,
    );
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT,
        1,
    );
    v = field_set(v, gh::GCVM_CONTEXT1_CNTL_PAGE_TABLE_BLOCK_SIZE, 0);
    v = field_set(
        v,
        gh::GCVM_CONTEXT1_CNTL_RETRY_PERMISSION_OR_INVALID_PAGE_FAULT,
        0,
    );
    v
}
