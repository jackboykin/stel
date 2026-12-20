use core::num::NonZeroU16;

use super::super::discovery_defs::{GC_HWID, MMHUB_HWID};
use super::super::error::{Error, ErrorKind};
use super::super::ledger::Wait;
use super::super::mem::Page;
use super::super::platform::{Platform, field_get, field_set, rreg32, wreg32};
use super::super::props::IpTable;
use super::super::reg::{Field, Reg};
use super::super::state::{At, Block, Shown, shown};
use super::super::step;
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

struct InvRegs {
    sem: Option<Reg>,
    req: Reg,
    ack: Reg,
    range: [Reg; 2],
}

impl InvRegs {
    const fn for_engine(
        sem0: Option<Reg>,
        req0: Reg,
        req1: Reg,
        ack0: Reg,
        range_lo0: Reg,
        range_hi0: Reg,
        range_lo1: Reg,
    ) -> Self {
        let eng = (req1.offset() - req0.offset()) * TLB_INV_ENG;
        let range = (range_lo1.offset() - range_lo0.offset()) * TLB_INV_ENG;
        Self {
            sem: match sem0 {
                Some(sem) => Some(sem.after(eng)),
                None => None,
            },
            req: req0.after(eng),
            ack: ack0.after(eng),
            range: [range_lo0.after(range), range_hi0.after(range)],
        }
    }
}

struct HubRegs {
    hw_id: u16,
    agp_base: Reg,
    agp_bot: Reg,
    agp_top: Reg,
    sys_low: Reg,
    sys_high: Reg,
    sys_default_lsb: Reg,
    sys_default_msb: Reg,
    pf_default_lo: Reg,
    pf_default_hi: Reg,
    pf_cntl2: Reg,
    pf_cntl2_retry: Field,
    l1_cntl: Reg,
    l1_enable: Field,
    l1_sys_access: Field,
    l1_unmapped: Field,
    l1_adv_model: Field,
    l1_mtype: Field,
    l2_cntl: Reg,
    l2_enable: Field,
    l2_frag: Field,
    l2_default_sys: Field,
    l2_pde0_tag: Field,
    l2_pde_fault: Field,
    l2_ctx1_id: Field,
    l2_id_frag: Field,
    l2_cntl2: Reg,
    l2_inv_l1: Field,
    l2_inv_l2: Field,
    l2_cntl3: Reg,
    l2_cntl3_default: u32,
    l2_bank_select: Field,
    l2_bigk_frag: Field,
    l2_cntl4: Reg,
    l2_cntl4_default: u32,
    l2_tap_pde: Field,
    l2_tap_pte: Field,
    l2_cntl5: Reg,
    l2_cntl5_default: u32,
    l2_smallk_frag: Field,
    identity_aperture: [Reg; 6],
    inv: InvRegs,
    ctx0_start_lo: Reg,
    ctx0_start_hi: Reg,
    ctx0_end_lo: Reg,
    ctx0_end_hi: Reg,
    ctx0_base_lo: Reg,
    ctx0_base_hi: Reg,
    ctx0_cntl: Reg,
    ctx0_enable: Field,
    ctx0_depth: Field,
    ctx0_retry: Field,
    ctx1_cntl: Reg,
    ctx1_start_lo: Reg,
    ctx1_start_hi: Reg,
    ctx1_end_lo: Reg,
    ctx1_end_hi: Reg,
}

const MMHUB_REGS: HubRegs = HubRegs {
    hw_id: MMHUB_HWID,
    agp_base: mh::MMMC_VM_AGP_BASE,
    agp_bot: mh::MMMC_VM_AGP_BOT,
    agp_top: mh::MMMC_VM_AGP_TOP,
    sys_low: mh::MMMC_VM_SYSTEM_APERTURE_LOW_ADDR,
    sys_high: mh::MMMC_VM_SYSTEM_APERTURE_HIGH_ADDR,
    sys_default_lsb: mh::MMMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB,
    sys_default_msb: mh::MMMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB,
    pf_default_lo: mh::MMVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32,
    pf_default_hi: mh::MMVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32,
    pf_cntl2: mh::MMVM_L2_PROTECTION_FAULT_CNTL2,
    pf_cntl2_retry: mh::MMVM_L2_PROTECTION_FAULT_CNTL2_ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY,
    l1_cntl: mh::MMMC_VM_MX_L1_TLB_CNTL,
    l1_enable: mh::MMMC_VM_MX_L1_TLB_CNTL_ENABLE_L1_TLB,
    l1_sys_access: mh::MMMC_VM_MX_L1_TLB_CNTL_SYSTEM_ACCESS_MODE,
    l1_unmapped: mh::MMMC_VM_MX_L1_TLB_CNTL_SYSTEM_APERTURE_UNMAPPED_ACCESS,
    l1_adv_model: mh::MMMC_VM_MX_L1_TLB_CNTL_ENABLE_ADVANCED_DRIVER_MODEL,
    l1_mtype: mh::MMMC_VM_MX_L1_TLB_CNTL_MTYPE,
    l2_cntl: mh::MMVM_L2_CNTL,
    l2_enable: mh::MMVM_L2_CNTL_ENABLE_L2_CACHE,
    l2_frag: mh::MMVM_L2_CNTL_ENABLE_L2_FRAGMENT_PROCESSING,
    l2_default_sys: mh::MMVM_L2_CNTL_ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY,
    l2_pde0_tag: mh::MMVM_L2_CNTL_L2_PDE0_CACHE_TAG_GENERATION_MODE,
    l2_pde_fault: mh::MMVM_L2_CNTL_PDE_FAULT_CLASSIFICATION,
    l2_ctx1_id: mh::MMVM_L2_CNTL_CONTEXT1_IDENTITY_ACCESS_MODE,
    l2_id_frag: mh::MMVM_L2_CNTL_IDENTITY_MODE_FRAGMENT_SIZE,
    l2_cntl2: mh::MMVM_L2_CNTL2,
    l2_inv_l1: mh::MMVM_L2_CNTL2_INVALIDATE_ALL_L1_TLBS,
    l2_inv_l2: mh::MMVM_L2_CNTL2_INVALIDATE_L2_CACHE,
    l2_cntl3: mh::MMVM_L2_CNTL3,
    l2_cntl3_default: mh::MMVM_L2_CNTL3_DEFAULT,
    l2_bank_select: mh::MMVM_L2_CNTL3_BANK_SELECT,
    l2_bigk_frag: mh::MMVM_L2_CNTL3_L2_CACHE_BIGK_FRAGMENT_SIZE,
    l2_cntl4: mh::MMVM_L2_CNTL4,
    l2_cntl4_default: mh::MMVM_L2_CNTL4_DEFAULT,
    l2_tap_pde: mh::MMVM_L2_CNTL4_VMC_TAP_PDE_REQUEST_PHYSICAL,
    l2_tap_pte: mh::MMVM_L2_CNTL4_VMC_TAP_PTE_REQUEST_PHYSICAL,
    l2_cntl5: mh::MMVM_L2_CNTL5,
    l2_cntl5_default: mh::MMVM_L2_CNTL5_DEFAULT,
    l2_smallk_frag: mh::MMVM_L2_CNTL5_L2_CACHE_SMALLK_FRAGMENT_SIZE,
    inv: InvRegs::for_engine(
        Some(mh::MMVM_INVALIDATE_ENG0_SEM),
        mh::MMVM_INVALIDATE_ENG0_REQ,
        mh::MMVM_INVALIDATE_ENG1_REQ,
        mh::MMVM_INVALIDATE_ENG0_ACK,
        mh::MMVM_INVALIDATE_ENG0_ADDR_RANGE_LO32,
        mh::MMVM_INVALIDATE_ENG0_ADDR_RANGE_HI32,
        mh::MMVM_INVALIDATE_ENG1_ADDR_RANGE_LO32,
    ),
    identity_aperture: [
        mh::MMVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_LO32,
        mh::MMVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_HI32,
        mh::MMVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_LO32,
        mh::MMVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_HI32,
        mh::MMVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_LO32,
        mh::MMVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_HI32,
    ],
    ctx0_start_lo: mh::MMVM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32,
    ctx0_start_hi: mh::MMVM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32,
    ctx0_end_lo: mh::MMVM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32,
    ctx0_end_hi: mh::MMVM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32,
    ctx0_base_lo: mh::MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32,
    ctx0_base_hi: mh::MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32,
    ctx0_cntl: mh::MMVM_CONTEXT0_CNTL,
    ctx0_enable: mh::MMVM_CONTEXT0_CNTL_ENABLE_CONTEXT,
    ctx0_depth: mh::MMVM_CONTEXT0_CNTL_PAGE_TABLE_DEPTH,
    ctx0_retry: mh::MMVM_CONTEXT0_CNTL_RETRY_PERMISSION_OR_INVALID_PAGE_FAULT,
    ctx1_cntl: mh::MMVM_CONTEXT1_CNTL,
    ctx1_start_lo: mh::MMVM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32,
    ctx1_start_hi: mh::MMVM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32,
    ctx1_end_lo: mh::MMVM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32,
    ctx1_end_hi: mh::MMVM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32,
};

// Bare-metal GFXHUB leaves GCMC_VM_FB_LOCATION_BASE/TOP/OFFSET as programmed
// by VBIOS/IFWI (`gfxhub_v12_0.c:368` writes them only under SR-IOV).
const GFXHUB_REGS: HubRegs = HubRegs {
    hw_id: GC_HWID,
    agp_base: gh::GCMC_VM_AGP_BASE,
    agp_bot: gh::GCMC_VM_AGP_BOT,
    agp_top: gh::GCMC_VM_AGP_TOP,
    sys_low: gh::GCMC_VM_SYSTEM_APERTURE_LOW_ADDR,
    sys_high: gh::GCMC_VM_SYSTEM_APERTURE_HIGH_ADDR,
    sys_default_lsb: gh::GCMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB,
    sys_default_msb: gh::GCMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB,
    pf_default_lo: gh::GCVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32,
    pf_default_hi: gh::GCVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32,
    pf_cntl2: gh::GCVM_L2_PROTECTION_FAULT_CNTL2,
    pf_cntl2_retry: gh::GCVM_L2_PROTECTION_FAULT_CNTL2_ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY,
    l1_cntl: gh::GCMC_VM_MX_L1_TLB_CNTL,
    l1_enable: gh::GCMC_VM_MX_L1_TLB_CNTL_ENABLE_L1_TLB,
    l1_sys_access: gh::GCMC_VM_MX_L1_TLB_CNTL_SYSTEM_ACCESS_MODE,
    l1_unmapped: gh::GCMC_VM_MX_L1_TLB_CNTL_SYSTEM_APERTURE_UNMAPPED_ACCESS,
    l1_adv_model: gh::GCMC_VM_MX_L1_TLB_CNTL_ENABLE_ADVANCED_DRIVER_MODEL,
    l1_mtype: gh::GCMC_VM_MX_L1_TLB_CNTL_MTYPE,
    l2_cntl: gh::GCVM_L2_CNTL,
    l2_enable: gh::GCVM_L2_CNTL_ENABLE_L2_CACHE,
    l2_frag: gh::GCVM_L2_CNTL_ENABLE_L2_FRAGMENT_PROCESSING,
    l2_default_sys: gh::GCVM_L2_CNTL_ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY,
    l2_pde0_tag: gh::GCVM_L2_CNTL_L2_PDE0_CACHE_TAG_GENERATION_MODE,
    l2_pde_fault: gh::GCVM_L2_CNTL_PDE_FAULT_CLASSIFICATION,
    l2_ctx1_id: gh::GCVM_L2_CNTL_CONTEXT1_IDENTITY_ACCESS_MODE,
    l2_id_frag: gh::GCVM_L2_CNTL_IDENTITY_MODE_FRAGMENT_SIZE,
    l2_cntl2: gh::GCVM_L2_CNTL2,
    l2_inv_l1: gh::GCVM_L2_CNTL2_INVALIDATE_ALL_L1_TLBS,
    l2_inv_l2: gh::GCVM_L2_CNTL2_INVALIDATE_L2_CACHE,
    l2_cntl3: gh::GCVM_L2_CNTL3,
    l2_cntl3_default: gh::GCVM_L2_CNTL3_DEFAULT,
    l2_bank_select: gh::GCVM_L2_CNTL3_BANK_SELECT,
    l2_bigk_frag: gh::GCVM_L2_CNTL3_L2_CACHE_BIGK_FRAGMENT_SIZE,
    l2_cntl4: gh::GCVM_L2_CNTL4,
    l2_cntl4_default: gh::GCVM_L2_CNTL4_DEFAULT,
    l2_tap_pde: gh::GCVM_L2_CNTL4_VMC_TAP_PDE_REQUEST_PHYSICAL,
    l2_tap_pte: gh::GCVM_L2_CNTL4_VMC_TAP_PTE_REQUEST_PHYSICAL,
    l2_cntl5: gh::GCVM_L2_CNTL5,
    l2_cntl5_default: gh::GCVM_L2_CNTL5_DEFAULT,
    l2_smallk_frag: gh::GCVM_L2_CNTL5_L2_CACHE_SMALLK_FRAGMENT_SIZE,
    inv: InvRegs::for_engine(
        None,
        gh::GCVM_INVALIDATE_ENG0_REQ,
        gh::GCVM_INVALIDATE_ENG1_REQ,
        gh::GCVM_INVALIDATE_ENG0_ACK,
        gh::GCVM_INVALIDATE_ENG0_ADDR_RANGE_LO32,
        gh::GCVM_INVALIDATE_ENG0_ADDR_RANGE_HI32,
        gh::GCVM_INVALIDATE_ENG1_ADDR_RANGE_LO32,
    ),
    identity_aperture: [
        gh::GCVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_LO32,
        gh::GCVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_HI32,
        gh::GCVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_LO32,
        gh::GCVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_HI32,
        gh::GCVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_LO32,
        gh::GCVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_HI32,
    ],
    ctx0_start_lo: gh::GCVM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32,
    ctx0_start_hi: gh::GCVM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32,
    ctx0_end_lo: gh::GCVM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32,
    ctx0_end_hi: gh::GCVM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32,
    ctx0_base_lo: gh::GCVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32,
    ctx0_base_hi: gh::GCVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32,
    ctx0_cntl: gh::GCVM_CONTEXT0_CNTL,
    ctx0_enable: gh::GCVM_CONTEXT0_CNTL_ENABLE_CONTEXT,
    ctx0_depth: gh::GCVM_CONTEXT0_CNTL_PAGE_TABLE_DEPTH,
    ctx0_retry: gh::GCVM_CONTEXT0_CNTL_RETRY_PERMISSION_OR_INVALID_PAGE_FAULT,
    ctx1_cntl: gh::GCVM_CONTEXT1_CNTL,
    ctx1_start_lo: gh::GCVM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32,
    ctx1_start_hi: gh::GCVM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32,
    ctx1_end_lo: gh::GCVM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32,
    ctx1_end_hi: gh::GCVM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32,
};

fn write_pf_default<P: Platform>(
    r: &HubRegs,
    p: &P,
    ips: &IpTable,
    addr: u64,
) -> Result<(), Error> {
    wreg32(
        p,
        ips.reg_offset(r.hw_id, r.pf_default_lo)?,
        (addr >> 12) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(r.hw_id, r.pf_default_hi)?,
        (addr >> 44) as u32,
    );
    Ok(())
}

pub(crate) fn set_dummy_page<P: Platform>(
    p: &P,
    ips: &IpTable,
    dummy_page_addr: u64,
) -> Result<(), Error> {
    if dummy_page_addr == 0 {
        return Err(ErrorKind::InvalidArgument.at("dummy page dma address", 0u8, 0u8));
    }
    for r in [&MMHUB_REGS, &GFXHUB_REGS] {
        write_pf_default(r, p, ips, dummy_page_addr)?;
    }
    Ok(())
}

pub(crate) async fn init_mmhub<P: Platform>(
    p: &P,
    ips: &IpTable,
    cfg: &GmcConfig,
    scratch: Page,
    vmid0_pt: Page,
    dummy_page_dma_addr: u64,
) -> Result<(), Error> {
    init_hub(
        &MMHUB_REGS,
        p,
        ips,
        cfg,
        scratch,
        vmid0_pt,
        dummy_page_dma_addr,
    )?;
    flush_mmhub_tlb(p, ips, 1).await
}

pub(crate) async fn init_gfxhub<P: Platform>(
    p: &P,
    ips: &IpTable,
    cfg: &GmcConfig,
    scratch: Page,
    vmid0_pt: Page,
    dummy_page_dma_addr: u64,
) -> Result<(), Error> {
    init_hub(
        &GFXHUB_REGS,
        p,
        ips,
        cfg,
        scratch,
        vmid0_pt,
        dummy_page_dma_addr,
    )?;
    flush_gfxhub_tlb(p, ips, 0xffff).await
}

fn init_hub<P: Platform>(
    r: &HubRegs,
    p: &P,
    ips: &IpTable,
    cfg: &GmcConfig,
    scratch: Page,
    vmid0_pt: Page,
    dummy_page_dma_addr: u64,
) -> Result<(), Error> {
    check_hub_inputs(cfg, dummy_page_dma_addr)?;
    init_hub_apertures(r, p, ips, cfg, scratch, dummy_page_dma_addr)?;
    init_hub_cache(r, p, ips)?;
    init_hub_invalidation(r, p, ips)?;
    init_hub_contexts(r, p, ips, cfg, vmid0_pt)
}

pub(crate) fn adopt_invalidation<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    init_hub_invalidation(&MMHUB_REGS, p, ips)?;
    init_hub_invalidation(&GFXHUB_REGS, p, ips)
}

/// Give the engine the driver invalidates with all of memory as its range
/// (`mmhub_v4_1_0_program_invalidation`). An engine forgets only within
/// its range, and answers all the same: left as a reset leaves it, every
/// invalidation is acknowledged and none is done.
fn init_hub_invalidation<P: Platform>(r: &HubRegs, p: &P, ips: &IpTable) -> Result<(), Error> {
    let [lo, hi] = r.inv.range;
    wreg32(p, ips.reg_offset(r.hw_id, lo)?, 0xffff_ffff);
    wreg32(p, ips.reg_offset(r.hw_id, hi)?, 0x0000_001f);
    Ok(())
}

fn init_hub_apertures<P: Platform>(
    r: &HubRegs,
    p: &P,
    ips: &IpTable,
    cfg: &GmcConfig,
    scratch: Page,
    dummy_page_dma_addr: u64,
) -> Result<(), Error> {
    let fb_end = cfg.fb_base + cfg.vram_size - 1;
    // Disable AGP aperture by placing BOT > TOP (matches amdgpu no-AGP).
    wreg32(p, ips.reg_offset(r.hw_id, r.agp_base)?, 0);
    wreg32(p, ips.reg_offset(r.hw_id, r.agp_bot)?, 0x00ff_ffff);
    wreg32(p, ips.reg_offset(r.hw_id, r.agp_top)?, 0);

    wreg32(
        p,
        ips.reg_offset(r.hw_id, r.sys_low)?,
        (cfg.fb_base >> 18) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(r.hw_id, r.sys_high)?,
        (fb_end >> 18) as u32,
    );

    let default_addr = cfg.vram_to_phys(scratch.offset());
    wreg32(
        p,
        ips.reg_offset(r.hw_id, r.sys_default_lsb)?,
        (default_addr >> 12) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(r.hw_id, r.sys_default_msb)?,
        (default_addr >> 44) as u32,
    );

    // Redirect protection faults to host DMA dummy page (never VRAM 0 / scanout).
    write_pf_default(r, p, ips, dummy_page_dma_addr)?;
    let pf2_reg = ips.reg_offset(r.hw_id, r.pf_cntl2)?;
    let pf2 = field_set(rreg32(p, pf2_reg), r.pf_cntl2_retry, 1);
    wreg32(p, pf2_reg, pf2);
    Ok(())
}

fn init_hub_cache<P: Platform>(r: &HubRegs, p: &P, ips: &IpTable) -> Result<(), Error> {
    let l1_reg = ips.reg_offset(r.hw_id, r.l1_cntl)?;
    let mut l1 = rreg32(p, l1_reg);
    l1 = field_set(l1, r.l1_enable, 1);
    l1 = field_set(l1, r.l1_sys_access, 3);
    l1 = field_set(l1, r.l1_unmapped, 0);
    l1 = field_set(l1, r.l1_adv_model, 1);
    l1 = field_set(l1, r.l1_mtype, MTYPE_UC as u32);
    wreg32(p, l1_reg, l1);

    let l2_reg = ips.reg_offset(r.hw_id, r.l2_cntl)?;
    let mut l2 = rreg32(p, l2_reg);
    l2 = field_set(l2, r.l2_enable, 1);
    l2 = field_set(l2, r.l2_frag, 0);
    l2 = field_set(l2, r.l2_default_sys, 1);
    l2 = field_set(l2, r.l2_pde0_tag, 0);
    l2 = field_set(l2, r.l2_pde_fault, 0);
    l2 = field_set(l2, r.l2_ctx1_id, 1);
    l2 = field_set(l2, r.l2_id_frag, 0);
    wreg32(p, l2_reg, l2);

    let l2_2_reg = ips.reg_offset(r.hw_id, r.l2_cntl2)?;
    let mut l2_2 = rreg32(p, l2_2_reg);
    l2_2 = field_set(l2_2, r.l2_inv_l1, 1);
    l2_2 = field_set(l2_2, r.l2_inv_l2, 1);
    wreg32(p, l2_2_reg, l2_2);

    let mut l2_3 = r.l2_cntl3_default;
    l2_3 = field_set(l2_3, r.l2_bank_select, 9);
    l2_3 = field_set(l2_3, r.l2_bigk_frag, 6);
    wreg32(p, ips.reg_offset(r.hw_id, r.l2_cntl3)?, l2_3);

    let mut l2_4 = r.l2_cntl4_default;
    l2_4 = field_set(l2_4, r.l2_tap_pde, 0);
    l2_4 = field_set(l2_4, r.l2_tap_pte, 0);
    wreg32(p, ips.reg_offset(r.hw_id, r.l2_cntl4)?, l2_4);

    let l2_5 = field_set(r.l2_cntl5_default, r.l2_smallk_frag, 0);
    wreg32(p, ips.reg_offset(r.hw_id, r.l2_cntl5)?, l2_5);

    const VALS: [u32; 6] = [0xffff_ffff, 0x0000_000f, 0, 0, 0, 0];
    for (reg, val) in r.identity_aperture.into_iter().zip(VALS) {
        wreg32(p, ips.reg_offset(r.hw_id, reg)?, val);
    }
    Ok(())
}

fn init_hub_contexts<P: Platform>(
    r: &HubRegs,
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
    wreg32(p, ips.reg_offset(r.hw_id, r.ctx0_start_lo)?, 0);
    wreg32(p, ips.reg_offset(r.hw_id, r.ctx0_start_hi)?, 0);
    wreg32(p, ips.reg_offset(r.hw_id, r.ctx0_end_lo)?, 0);
    wreg32(p, ips.reg_offset(r.hw_id, r.ctx0_end_hi)?, 0);
    wreg32(p, ips.reg_offset(r.hw_id, r.ctx0_base_lo)?, pt_base as u32);
    wreg32(
        p,
        ips.reg_offset(r.hw_id, r.ctx0_base_hi)?,
        (pt_base >> 32) as u32,
    );

    let ctx0_reg = ips.reg_offset(r.hw_id, r.ctx0_cntl)?;
    let mut ctx0 = rreg32(p, ctx0_reg);
    ctx0 = field_set(ctx0, r.ctx0_enable, 1);
    ctx0 = field_set(ctx0, r.ctx0_depth, 0);
    ctx0 = field_set(ctx0, r.ctx0_retry, 0);
    wreg32(p, ctx0_reg, ctx0);

    let ctx1_base = ips.reg_offset(r.hw_id, r.ctx1_cntl)?;
    let start_lo = ips.reg_offset(r.hw_id, r.ctx1_start_lo)?;
    let start_hi = ips.reg_offset(r.hw_id, r.ctx1_start_hi)?;
    let end_lo = ips.reg_offset(r.hw_id, r.ctx1_end_lo)?;
    let end_hi = ips.reg_offset(r.hw_id, r.ctx1_end_hi)?;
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
pub(crate) async fn flush_gfxhub_tlb<P: Platform>(
    p: &P,
    ips: &IpTable,
    vmid_mask: u16,
) -> Result<(), Error> {
    flush_hub_tlb(&GFXHUB_REGS, p, ips, vmid_mask).await
}

pub(crate) async fn point_mmhub_context<P: Platform>(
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
    flush_mmhub_tlb(p, ips, context.mask()).await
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

pub(crate) async fn flush_mmhub_tlb<P: Platform>(
    p: &P,
    ips: &IpTable,
    vmid_mask: u16,
) -> Result<(), Error> {
    flush_hub_tlb(&MMHUB_REGS, p, ips, vmid_mask).await
}

async fn flush_hub_tlb<P: Platform>(
    r: &HubRegs,
    p: &P,
    ips: &IpTable,
    vmid_mask: u16,
) -> Result<(), Error> {
    let sem = r
        .inv
        .sem
        .map(|reg| ips.reg_offset(r.hw_id, reg))
        .transpose()?;
    let req = ips.reg_offset(r.hw_id, r.inv.req)?;
    let ack = ips.reg_offset(r.hw_id, r.inv.ack)?;
    // A gone card reads all ones, which no answer can be.
    let held = |got: u32| got == mh::MMVM_INVALIDATE_ENG0_SEM_SEMAPHORE.mask();
    let fields = mh::MMVM_INVALIDATE_ENG0_ACK_PER_VMID_INVALIDATE_ACK.mask()
        | mh::MMVM_INVALIDATE_ENG0_ACK_SEMAPHORE.mask();
    let want = vmid_mask as u32;
    let acked = |got: u32| got & !fields == 0 && got & want == want;

    if let Some(sem_reg) = sem {
        step::until(
            p,
            Wait::HubSemaphore,
            (1, 10_000),
            || rreg32(p, sem_reg),
            held,
        )
        .await
        .map_err(|got| ErrorKind::GmcTimeout.at("tlb invalidate semaphore", sem_reg, got))?;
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

    let answer = step::until(
        p,
        Wait::TlbInvalidate,
        (1, 10_000),
        || rreg32(p, ack),
        acked,
    )
    .await;
    if let Some(sem_reg) = sem {
        wreg32(p, sem_reg, 0);
    }

    if let Err(got) = answer {
        return Err(ErrorKind::GmcTimeout
            .at("tlb invalidate ack", ack, got)
            .want(want));
    }
    Ok(())
}

pub(crate) const MMHUB_SHOWN: Block = Block::new(
    "mmhub",
    &[
        shown!(MMHUB_HWID, mh::MMVM_L2_PROTECTION_FAULT_STATUS_LO32),
        shown!(MMHUB_HWID, mh::MMVM_L2_PROTECTION_FAULT_ADDR_HI32),
        shown!(MMHUB_HWID, mh::MMVM_L2_PROTECTION_FAULT_ADDR_LO32),
    ],
);

pub(crate) const GFXHUB_SHOWN: Block = Block::new(
    "gfxhub",
    &[
        shown!(GC_HWID, gh::GCVM_L2_PROTECTION_FAULT_STATUS_LO32),
        shown!(GC_HWID, gh::GCVM_L2_PROTECTION_FAULT_ADDR_HI32),
        shown!(GC_HWID, gh::GCVM_L2_PROTECTION_FAULT_ADDR_LO32),
    ],
);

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
