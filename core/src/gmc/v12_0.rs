use core::num::NonZeroU16;

use super::super::bus::Bus;
use super::super::error::{Error, ErrorKind};
use super::super::ledger::Wait;
use super::super::mem::Page;
use super::super::platform::{Platform, rreg32, wreg32};
use super::super::reg::{Reg, RegField};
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
    bus: Bus<'_, P>,
    vram_size: u64,
) -> Result<GmcConfig, Error> {
    let base = mh::MC_VM_FB_LOCATION_BASE_FB_BASE;
    let fb_base = u64::from(bus.get(base)?) << 24;
    // VMID 0's [0, 4 KiB) page would overlap vram and the scanout if the
    // framebuffer sat at mc 0.
    if fb_base == 0 {
        return Err(ErrorKind::UnsupportedHardware.at(
            "MMMC_VM_FB_LOCATION_BASE nonzero",
            bus.at(base.reg())?,
            bus.read(base.reg())?,
        ));
    }
    let fb_offset = u64::from(bus.read(mh::MC_VM_FB_OFFSET)?) << 24;

    Ok(GmcConfig {
        fb_base,
        fb_offset,
        vram_size,
        vm_cntx_cntl: build_vm_cntx_cntl(),
    })
}

pub(crate) struct Hub {
    /// Off when the bottom is above the top.
    agp: [(RegField, u32); 3],
    aperture: [Reg; 2],
    default: [Reg; 2],
    fault: [Reg; 2],
    fault_retry: RegField,
    kept: [(RegField, u32); 14],
    whole: [(RegField, u32); 9],
    context0: [(RegField, u32); 4],
    context0_base: [Reg; 2],
    context0_cntl: [(RegField, u32); 3],
    context1_cntl: Reg,
    context1: [Reg; 4],
    semaphore: Option<Reg>,
    request: Reg,
    ack: Reg,
    range: [Reg; 2],
}

macro_rules! hub {
    ($r:ident, $semaphore:expr) => {{
        let engine = ($r::VM_INVALIDATE_ENG1_REQ.offset() - $r::VM_INVALIDATE_ENG0_REQ.offset())
            * TLB_INV_ENG;
        let range = ($r::VM_INVALIDATE_ENG1_ADDR_RANGE_LO32.offset()
            - $r::VM_INVALIDATE_ENG0_ADDR_RANGE_LO32.offset())
            * TLB_INV_ENG;
        let semaphore: Option<Reg> = $semaphore;
        Hub {
            agp: [
                ($r::MC_VM_AGP_BASE.whole(), 0),
                ($r::MC_VM_AGP_BOT.whole(), 0x00ff_ffff),
                ($r::MC_VM_AGP_TOP.whole(), 0),
            ],
            aperture: [
                $r::MC_VM_SYSTEM_APERTURE_LOW_ADDR,
                $r::MC_VM_SYSTEM_APERTURE_HIGH_ADDR,
            ],
            default: [
                $r::MC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB,
                $r::MC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB,
            ],
            fault: [
                $r::VM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32,
                $r::VM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32,
            ],
            fault_retry: $r::VM_L2_PROTECTION_FAULT_CNTL2_ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY,
            kept: [
                ($r::MC_VM_MX_L1_TLB_CNTL_ENABLE_L1_TLB, 1),
                ($r::MC_VM_MX_L1_TLB_CNTL_SYSTEM_ACCESS_MODE, 3),
                ($r::MC_VM_MX_L1_TLB_CNTL_SYSTEM_APERTURE_UNMAPPED_ACCESS, 0),
                ($r::MC_VM_MX_L1_TLB_CNTL_ENABLE_ADVANCED_DRIVER_MODEL, 1),
                ($r::MC_VM_MX_L1_TLB_CNTL_MTYPE, MTYPE_UC as u32),
                ($r::VM_L2_CNTL_ENABLE_L2_CACHE, 1),
                ($r::VM_L2_CNTL_ENABLE_L2_FRAGMENT_PROCESSING, 0),
                ($r::VM_L2_CNTL_ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY, 1),
                ($r::VM_L2_CNTL_L2_PDE0_CACHE_TAG_GENERATION_MODE, 0),
                ($r::VM_L2_CNTL_PDE_FAULT_CLASSIFICATION, 0),
                ($r::VM_L2_CNTL_CONTEXT1_IDENTITY_ACCESS_MODE, 1),
                ($r::VM_L2_CNTL_IDENTITY_MODE_FRAGMENT_SIZE, 0),
                ($r::VM_L2_CNTL2_INVALIDATE_ALL_L1_TLBS, 1),
                ($r::VM_L2_CNTL2_INVALIDATE_L2_CACHE, 1),
            ],
            whole: [
                (
                    $r::VM_L2_CNTL3.whole(),
                    $r::VM_L2_CNTL3_L2_CACHE_BIGK_FRAGMENT_SIZE.set(
                        $r::VM_L2_CNTL3_BANK_SELECT.set($r::VM_L2_CNTL3_DEFAULT, 9),
                        6,
                    ),
                ),
                (
                    $r::VM_L2_CNTL4.whole(),
                    $r::VM_L2_CNTL4_VMC_TAP_PTE_REQUEST_PHYSICAL.set(
                        $r::VM_L2_CNTL4_VMC_TAP_PDE_REQUEST_PHYSICAL
                            .set($r::VM_L2_CNTL4_DEFAULT, 0),
                        0,
                    ),
                ),
                (
                    $r::VM_L2_CNTL5.whole(),
                    $r::VM_L2_CNTL5_L2_CACHE_SMALLK_FRAGMENT_SIZE.set($r::VM_L2_CNTL5_DEFAULT, 0),
                ),
                (
                    $r::VM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_LO32.whole(),
                    0xffff_ffff,
                ),
                (
                    $r::VM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_HI32.whole(),
                    0x0000_000f,
                ),
                (
                    $r::VM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_LO32.whole(),
                    0,
                ),
                (
                    $r::VM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_HI32.whole(),
                    0,
                ),
                ($r::VM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_LO32.whole(), 0),
                ($r::VM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_HI32.whole(), 0),
            ],
            context0: [
                ($r::VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32.whole(), 0),
                ($r::VM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32.whole(), 0),
                ($r::VM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32.whole(), 0),
                ($r::VM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32.whole(), 0),
            ],
            context0_base: [
                $r::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32,
                $r::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32,
            ],
            context0_cntl: [
                ($r::VM_CONTEXT0_CNTL_ENABLE_CONTEXT, 1),
                ($r::VM_CONTEXT0_CNTL_PAGE_TABLE_DEPTH, 0),
                (
                    $r::VM_CONTEXT0_CNTL_RETRY_PERMISSION_OR_INVALID_PAGE_FAULT,
                    0,
                ),
            ],
            context1_cntl: $r::VM_CONTEXT1_CNTL,
            context1: [
                $r::VM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32,
                $r::VM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32,
                $r::VM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32,
                $r::VM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32,
            ],
            semaphore: match semaphore {
                Some(first) => Some(first.after(engine)),
                None => None,
            },
            request: $r::VM_INVALIDATE_ENG0_REQ.after(engine),
            ack: $r::VM_INVALIDATE_ENG0_ACK.after(engine),
            range: [
                $r::VM_INVALIDATE_ENG0_ADDR_RANGE_LO32.after(range),
                $r::VM_INVALIDATE_ENG0_ADDR_RANGE_HI32.after(range),
            ],
        }
    }};
}

pub(crate) const MMHUB: Hub = hub!(mh, Some(mh::VM_INVALIDATE_ENG0_SEM));
/// On bare metal the firmware programs GCMC_VM_FB_LOCATION_BASE, TOP and
/// OFFSET (`gfxhub_v12_0.c:368` writes them only under SR-IOV).
pub(crate) const GFXHUB: Hub = hub!(gh, None);

fn halves([lo, hi]: [Reg; 2], addr: u64, shift: u32) -> [(RegField, u32); 2] {
    let addr = addr >> shift;
    [(lo.whole(), addr as u32), (hi.whole(), (addr >> 32) as u32)]
}

pub(crate) fn set_dummy_page<P: Platform>(bus: Bus<'_, P>, dummy: u64) -> Result<(), Error> {
    if dummy == 0 {
        return Err(ErrorKind::InvalidArgument.at("dummy page dma address", 0u8, 0u8));
    }
    bus.set(&halves(MMHUB.fault, dummy, 12))?;
    bus.set(&halves(GFXHUB.fault, dummy, 12))
}

pub(crate) fn adopt_invalidation<P: Platform>(bus: Bus<'_, P>) -> Result<(), Error> {
    MMHUB.invalidate_all_of_memory(bus)?;
    GFXHUB.invalidate_all_of_memory(bus)
}

impl Hub {
    pub(crate) async fn init<P: Platform>(
        &self,
        bus: Bus<'_, P>,
        cfg: &GmcConfig,
        scratch: Page,
        vmid0_pt: Page,
        dummy: u64,
        flushed: u16,
    ) -> Result<(), Error> {
        for (what, at) in [("framebuffer base", cfg.fb_base), ("dummy page", dummy)] {
            if at == 0 {
                return Err(ErrorKind::InvalidArgument.at(what, 0u8, 0u8));
            }
        }
        let [low, high] = self.aperture.map(Reg::whole);
        bus.set(&self.agp)?;
        bus.set(&[
            (low, (cfg.fb_base >> 18) as u32),
            (high, ((cfg.fb_base + cfg.vram_size - 1) >> 18) as u32),
        ])?;
        bus.set(&halves(
            self.default,
            cfg.vram_to_phys(scratch.offset()),
            12,
        ))?;
        // Redirect protection faults to host DMA dummy page (never VRAM 0 / scanout).
        bus.set(&halves(self.fault, dummy, 12))?;
        bus.update(&[(self.fault_retry, 1)])?;

        bus.update(&self.kept)?;
        bus.set(&self.whole)?;
        self.invalidate_all_of_memory(bus)?;

        // Point VMID 0 at a real zeroed 4 KiB flat page table (`START=0, END=0`,
        // `PAGE_TABLE_DEPTH=0`, `BASE=vram_to_phys(vmid0_pt) | VALID`), matching
        // `mmhub_v4_1_0.c:135-150` and `amdgpu_gmc_pd_addr` (`gmc_v12_0.c:488-490`).
        // VRAM MC addresses in `[fb_base, fb_end]` stay outside `[0, 4 KiB)` and hit flat VRAM.
        let table = cfg.vram_to_phys(vmid0_pt.offset()) | AMDGPU_PTE_VALID;
        bus.set(&self.context0)?;
        bus.set(&halves(self.context0_base, table, 0))?;
        bus.update(&self.context0_cntl)?;

        let last = MAX_VM_PFN - 1;
        let ends = [0, 0, last as u32, (last >> 32) as u32];
        for i in 0..15u32 {
            bus.write(self.context1_cntl.after(i), cfg.vm_cntx_cntl)?;
            for (reg, word) in self.context1.into_iter().zip(ends) {
                bus.write(reg.after(i * 2), word)?;
            }
        }
        self.flush_tlb(bus, flushed).await
    }

    /// Give the engine the driver invalidates with all of memory as its range
    /// (`mmhub_v4_1_0_program_invalidation`). An engine forgets only within
    /// its range, and answers all the same: left as a reset leaves it, every
    /// invalidation is acknowledged and none is done.
    fn invalidate_all_of_memory<P: Platform>(&self, bus: Bus<'_, P>) -> Result<(), Error> {
        bus.set(&halves(self.range, 0x1f_ffff_ffff, 0))
    }

    pub(crate) async fn flush_tlb<P: Platform>(
        &self,
        bus: Bus<'_, P>,
        vmids: u16,
    ) -> Result<(), Error> {
        let p = bus.p;
        let semaphore = self.semaphore.map(|reg| bus.at(reg)).transpose()?;
        let ack = bus.at(self.ack)?;
        // A gone card reads all ones, which no answer can be.
        let held = |got: u32| got == mh::VM_INVALIDATE_ENG0_SEM_SEMAPHORE.mask();
        let fields = mh::VM_INVALIDATE_ENG0_ACK_PER_VMID_INVALIDATE_ACK.mask()
            | mh::VM_INVALIDATE_ENG0_ACK_SEMAPHORE.mask();
        let want = u32::from(vmids);
        let acked = |got: u32| got & !fields == 0 && got & want == want;

        if let Some(at) = semaphore {
            step::until(p, Wait::HubSemaphore, (1, 10_000), || rreg32(p, at), held)
                .await
                .map_err(|got| ErrorKind::GmcTimeout.at("tlb invalidate semaphore", at, got))?;
        }
        let request = [
            (mh::VM_INVALIDATE_ENG0_REQ_PER_VMID_INVALIDATE_REQ, want),
            (mh::VM_INVALIDATE_ENG0_REQ_FLUSH_TYPE, 0),
            (mh::VM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PTES, 1),
            (mh::VM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE0, 1),
            (mh::VM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE1, 1),
            (mh::VM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE2, 1),
            (mh::VM_INVALIDATE_ENG0_REQ_INVALIDATE_L1_PTES, 1),
            (
                mh::VM_INVALIDATE_ENG0_REQ_CLEAR_PROTECTION_FAULT_STATUS_ADDR,
                0,
            ),
        ];
        bus.set(&request.map(|(field, value)| (field.of(self.request), value)))?;

        let answer = step::until(
            p,
            Wait::TlbInvalidate,
            (1, 10_000),
            || rreg32(p, ack),
            acked,
        )
        .await;
        if let Some(at) = semaphore {
            wreg32(p, at, 0);
        }
        match answer {
            Ok(_) => Ok(()),
            Err(got) => Err(ErrorKind::GmcTimeout
                .at("tlb invalidate ack", ack, got)
                .want(want)),
        }
    }
}

pub(crate) async fn point_mmhub_context<P: Platform>(
    bus: Bus<'_, P>,
    context: MmhubContext,
    base: u64,
) -> Result<(), Error> {
    let pair = 2 * context.number();
    bus.set(&halves(
        MMHUB.context0_base.map(|reg| reg.after(pair)),
        base,
        0,
    ))?;
    MMHUB.flush_tlb(bus, context.mask()).await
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

pub(crate) const MMHUB_SHOWN: Block = Block::new(
    "mmhub",
    &[
        shown!(mh::VM_L2_PROTECTION_FAULT_STATUS_LO32),
        shown!(mh::VM_L2_PROTECTION_FAULT_ADDR_HI32),
        shown!(mh::VM_L2_PROTECTION_FAULT_ADDR_LO32),
    ],
);

pub(crate) const GFXHUB_SHOWN: Block = Block::new(
    "gfxhub",
    &[
        shown!(gh::VM_L2_PROTECTION_FAULT_STATUS_LO32),
        shown!(gh::VM_L2_PROTECTION_FAULT_ADDR_HI32),
        shown!(gh::VM_L2_PROTECTION_FAULT_ADDR_LO32),
    ],
);

/// Whether either hub holds a protection fault. The status latches the first
/// fault until `PROTECTION_FAULT_CNTL`'s clear bit is written, as amdgpu does
/// once it has read it (`gmc_v12_0_process_interrupt`). A status that cannot
/// be read counts as held. Only call once GC is powered.
pub(crate) fn fault_held<P: Platform>(bus: Bus<'_, P>) -> bool {
    [
        mh::VM_L2_PROTECTION_FAULT_STATUS_LO32,
        gh::VM_L2_PROTECTION_FAULT_STATUS_LO32,
    ]
    .into_iter()
    .any(|reg| bus.read(reg) != Ok(0))
}

const fn build_vm_cntx_cntl() -> u32 {
    let ones = [
        gh::VM_CONTEXT1_CNTL_ENABLE_CONTEXT,
        gh::VM_CONTEXT1_CNTL_RANGE_PROTECTION_FAULT_ENABLE_INTERRUPT,
        gh::VM_CONTEXT1_CNTL_RANGE_PROTECTION_FAULT_ENABLE_DEFAULT,
        gh::VM_CONTEXT1_CNTL_DUMMY_PAGE_PROTECTION_FAULT_ENABLE_INTERRUPT,
        gh::VM_CONTEXT1_CNTL_DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT,
        gh::VM_CONTEXT1_CNTL_PDE0_PROTECTION_FAULT_ENABLE_INTERRUPT,
        gh::VM_CONTEXT1_CNTL_PDE0_PROTECTION_FAULT_ENABLE_DEFAULT,
        gh::VM_CONTEXT1_CNTL_VALID_PROTECTION_FAULT_ENABLE_INTERRUPT,
        gh::VM_CONTEXT1_CNTL_VALID_PROTECTION_FAULT_ENABLE_DEFAULT,
        gh::VM_CONTEXT1_CNTL_READ_PROTECTION_FAULT_ENABLE_INTERRUPT,
        gh::VM_CONTEXT1_CNTL_READ_PROTECTION_FAULT_ENABLE_DEFAULT,
        gh::VM_CONTEXT1_CNTL_WRITE_PROTECTION_FAULT_ENABLE_INTERRUPT,
        gh::VM_CONTEXT1_CNTL_WRITE_PROTECTION_FAULT_ENABLE_DEFAULT,
        gh::VM_CONTEXT1_CNTL_EXECUTE_PROTECTION_FAULT_ENABLE_INTERRUPT,
        gh::VM_CONTEXT1_CNTL_EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT,
    ];
    let mut word = gh::VM_CONTEXT1_CNTL_PAGE_TABLE_DEPTH.set(0, GFX12_PAGE_TABLE_DEPTH);
    let mut i = 0;
    while i < ones.len() {
        word = ones[i].set(word, 1);
        i += 1;
    }
    word
}
