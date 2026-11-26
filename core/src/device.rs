use core::fmt::{self, Write};

use super::dcn::v4_1_0 as dcn4;
use super::discovery::discover_device;
use super::discovery_defs::{
    DISCOVERY_TMR_OFFSET, GC_HWID, MMHUB_HWID, MP0_HWID, MP1_HWID, NBIF_HWID, OSSSYS_HWID,
    SDMA0_HWID, SDMA1_HWID,
};
use super::error::{Error, ErrorKind};
use super::fw::{GfxRs64Image, ImuImage, MesImage, PspPackage, RlcImage, SdmaImage, SmcImage};
use super::fw_defs::KICKER_DEVICES;
use super::gc::v12_0::{self as gc12, Rs64StartAddrs};
use super::gmc::v12_0::{self as gmc12, GmcConfig};
use super::ih::v7_0::{self as ih7, IrqHandler};
use super::mem::{BLOCK_SIZE, BlockAllocator, PAGE_SIZE, PageCarver, VramBlock};
use super::mes::v12_0::{self as mes12, MesContext};
use super::mes::v12_api_defs::AMDGPU_MES_VERSION_MASK;
use super::nbif::v6_3_1 as nbif6;
use super::platform::{DmaBuf, LogLevel, Platform};
use super::pm4::{GfxQueue, QueueCtx};
use super::props::{DeviceProps, IpTable, IpVersion};
use super::psp::gfx_if_defs::{
    GFX_FW_TYPE_CP_MES, GFX_FW_TYPE_CP_MES_KIQ, GFX_FW_TYPE_IMU_D, GFX_FW_TYPE_IMU_I,
    GFX_FW_TYPE_MES_KIQ_STACK, GFX_FW_TYPE_MES_STACK, GFX_FW_TYPE_RLC_DRAM_BOOT, GFX_FW_TYPE_RLC_G,
    GFX_FW_TYPE_RLC_IRAM, GFX_FW_TYPE_RLC_RESTORE_LIST_GPM_MEM,
    GFX_FW_TYPE_RLC_RESTORE_LIST_SRM_MEM, GFX_FW_TYPE_RS64_ME, GFX_FW_TYPE_RS64_ME_P0_STACK,
    GFX_FW_TYPE_RS64_MEC, GFX_FW_TYPE_RS64_MEC_P0_STACK, GFX_FW_TYPE_RS64_MEC_P1_STACK,
    GFX_FW_TYPE_RS64_PFP, GFX_FW_TYPE_RS64_PFP_P0_STACK, GFX_FW_TYPE_SDMA_UCODE_TH0,
    GFX_FW_TYPE_SMU,
};
use super::psp::v14_0::{self as psp14, PspContext};
use super::smu::v14_0_2::{self as smu14, SmuMetrics, SmuState};
use super::vm::{AddressSpace, MemType};

/// Blocks `unmap_and_free` frees per suspend of the queues; larger frees
/// split, keeping the stack bounded.
const FREE_BATCH: usize = 512;
/// Driver-chosen host staging buffer size for decompressed firmware blobs.
const FW_STAGING_BYTES: usize = 2 * 1024 * 1024;
/// Driver-chosen conservative top-of-VRAM reservation before PSP reports exact bounds.
const DEFAULT_TOP_RESERVE_BYTES: u64 = 80 * 1024 * 1024;
/// Minimum GFX12 firmware versions required for MES user queues (`gfx_v12_0.c:1438-1442`).
const MIN_ME_USERQ_VERSION: u32 = 3090;
const MIN_PFP_USERQ_VERSION: u32 = 3190;
const MIN_MEC_USERQ_VERSION: u32 = 3450;
const MIN_UNI_MES_USERQ_VERSION: u32 = 147;

/// Highest hardware stage reached during `Device::bring_up`.
///
/// Drives both stage-safe error register dumps (never touching unpowered GC or
/// MES) and unified top-down hardware quiesce on failure and `Device::shutdown`
/// so a failed bring-up never leaves live engines behind for the next reset
/// (tinygrad `amdev.py:199-204`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum BringUpStage {
    Discovery,
    AlwaysOn,
    PspRing,
    SmuReady,
    GcPowered,
    CpEnabled,
    IrqEnabled,
    MesStarted,
}

/// Live control-half GPU device state.
///
/// Only constructed by `Device::bring_up`; every sub-context (`psp`, `smu`,
/// `mes`, `irq`, `dummy_dma`) is guaranteed initialized while a `Device` exists.
pub struct Device<P: Platform> {
    platform: P,
    props: DeviceProps,
    gmc: GmcConfig,
    vram: BlockAllocator,
    carver: PageCarver,
    psp: PspContext,
    smu: SmuState,
    mes: MesContext,
    irq: IrqHandler,
    dummy_dma: DmaBuf,
    scratch_page_vram: u64,
    vmid0_pt_vram: u64,
    smu_table_vram: u64,
    csb_vram: u64,
    next_pasid: u32,
    reset_performed: bool,
}

struct FwName {
    buf: [u8; 48],
    len: usize,
}

impl FwName {
    fn format(prefix: &str, v: IpVersion, suffix: Option<&str>) -> Result<Self, Error> {
        let mut out = Self {
            buf: [0; 48],
            len: 0,
        };
        let res = match suffix {
            Some(s) => write!(
                out,
                "{prefix}_{}_{}_{}_{s}.bin",
                v.major, v.minor, v.revision
            ),
            None => write!(out, "{prefix}_{}_{}_{}.bin", v.major, v.minor, v.revision),
        };
        res.map_err(|_| ErrorKind::InvalidArgument.at("firmware name length", 0u8, out.len))?;
        Ok(out)
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl Write for FwName {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        if self.len + bytes.len() > self.buf.len() {
            return Err(fmt::Error);
        }
        self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        self.len += bytes.len();
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum FwKind {
    Smc,
    Sdma,
    Imu,
    Rlc,
    Rs64Pfp,
    Rs64Me,
    Rs64Mec,
    UniMes,
}

#[derive(Clone, Copy)]
struct FwStep {
    hw_id: u16,
    prefix: &'static str,
    suffix: Option<&'static str>,
    kind: FwKind,
    optional_ip: bool,
}

/// The psp is handed firmware in the order amdgpu and tinygrad both use:
/// smu, sdma, the cp's pfp/me/mec, mes, then imu and rlc with RLC_G last,
/// after which autoload starts (`AMDGPU_UCODE_ID` order in
/// `psp_load_non_psp_fw`; `amdev.py` descriptor order). The two disagree
/// only on interleaving cp code with its stack, so that part is free.
const IP_FW_TABLE: &[FwStep] = &[
    FwStep {
        hw_id: MP1_HWID,
        prefix: "smu",
        suffix: None,
        kind: FwKind::Smc,
        optional_ip: false,
    },
    FwStep {
        hw_id: SDMA0_HWID,
        prefix: "sdma",
        suffix: None,
        kind: FwKind::Sdma,
        optional_ip: true,
    },
    FwStep {
        hw_id: GC_HWID,
        prefix: "gc",
        suffix: Some("pfp"),
        kind: FwKind::Rs64Pfp,
        optional_ip: false,
    },
    FwStep {
        hw_id: GC_HWID,
        prefix: "gc",
        suffix: Some("me"),
        kind: FwKind::Rs64Me,
        optional_ip: false,
    },
    FwStep {
        hw_id: GC_HWID,
        prefix: "gc",
        suffix: Some("mec"),
        kind: FwKind::Rs64Mec,
        optional_ip: false,
    },
    FwStep {
        hw_id: GC_HWID,
        prefix: "gc",
        suffix: Some("uni_mes"),
        kind: FwKind::UniMes,
        optional_ip: false,
    },
    FwStep {
        hw_id: GC_HWID,
        prefix: "gc",
        suffix: Some("imu"),
        kind: FwKind::Imu,
        optional_ip: false,
    },
    FwStep {
        hw_id: GC_HWID,
        prefix: "gc",
        suffix: Some("rlc"),
        kind: FwKind::Rlc,
        optional_ip: false,
    },
];

impl<P: Platform> Device<P> {
    pub fn bring_up(mut platform: P) -> Result<Self, Error> {
        let mut staging = platform.dma_alloc(FW_STAGING_BYTES, PAGE_SIZE as usize)?;
        let dummy_dma = match platform.dma_alloc(PAGE_SIZE as usize, PAGE_SIZE as usize) {
            Ok(d) => d,
            Err(e) => {
                platform.dma_free(staging);
                return Err(e);
            }
        };
        if let Err(e) = dummy_dma.zero(0, PAGE_SIZE as usize) {
            platform.dma_free(dummy_dma);
            platform.dma_free(staging);
            return Err(e);
        }

        let mut props = DeviceProps::new();
        let mut progress = BringUpProgress::new();
        let res = bring_up_inner(
            &platform,
            &mut staging,
            dummy_dma.device_addr,
            &mut props,
            &mut progress,
        );
        platform.dma_free(staging);

        match res {
            Ok(()) => {
                let (Some(psp), Some(smu), Some(irq), Some(mes)) =
                    (progress.psp, progress.smu, progress.irq, progress.mes)
                else {
                    return Err(ErrorKind::InvalidArgument.at(
                        "bring-up finished every stage",
                        0u8,
                        progress.stage as u8,
                    ));
                };
                Ok(Self {
                    platform,
                    props,
                    gmc: progress.gmc,
                    vram: progress.vram,
                    carver: progress.carver,
                    psp,
                    smu,
                    mes,
                    irq,
                    dummy_dma,
                    scratch_page_vram: progress.scratch_page_vram,
                    vmid0_pt_vram: progress.vmid0_pt_vram,
                    smu_table_vram: progress.smu_table_vram,
                    csb_vram: progress.csb_vram,
                    next_pasid: 1,
                    reset_performed: progress.reset_performed,
                })
            }
            Err(e) => {
                dump_bringup_error(&platform, &props.ips, progress.stage, e);
                // Teardown logs each error it meets; the bring-up error is returned.
                let _ = progress.teardown(&mut platform, &props.ips, dummy_dma);
                Err(e)
            }
        }
    }

    pub fn props(&self) -> &DeviceProps {
        &self.props
    }

    pub fn platform(&self) -> &P {
        &self.platform
    }

    pub fn free_vram_bytes(&self) -> u64 {
        self.vram.free_bytes()
    }

    pub fn reset_performed(&self) -> bool {
        self.reset_performed
    }

    /// Flush the HDP write buffer so CPU writes to VRAM are visible to the GPU.
    pub fn flush_hdp(&self) -> Result<(), Error> {
        nbif6::flush_hdp(&self.platform, &self.props.ips)
    }

    pub fn read_metrics(&mut self) -> Result<SmuMetrics, Error> {
        self.smu
            .read_metrics(&self.platform, &self.props.ips, self.smu_table_vram)
    }

    pub fn irq_handler(&self) -> IrqHandler {
        self.irq
    }

    pub fn create_address_space(&mut self) -> Result<AddressSpace, Error> {
        let pasid = self.next_pasid;
        self.next_pasid = self.next_pasid.wrapping_add(1).max(1);
        AddressSpace::init(
            &self.platform,
            &self.gmc,
            &mut self.vram,
            &mut self.carver,
            pasid,
        )
    }

    /// Allocate `count` 2 MiB blocks, wherever they are free, and map them in
    /// order at one new va in `space`. The page tables are the record of
    /// which blocks they are (`AddressSpace::mapped_block`).
    pub fn alloc_and_map(
        &mut self,
        space: &mut AddressSpace,
        count: u32,
        mtype: MemType,
    ) -> Result<u64, Error> {
        if count > self.vram.free_blocks() {
            return Err(ErrorKind::OutOfVram
                .at("free vram blocks", 0u8, self.vram.free_blocks())
                .want(count));
        }
        let va = space.reserve_va(count as usize)?;
        for i in 0..count {
            let at = va + i as u64 * BLOCK_SIZE;
            let mapped = self.vram.alloc_block().and_then(|blk| {
                space
                    .map_blocks(
                        &self.platform,
                        &mut self.vram,
                        &mut self.carver,
                        at,
                        &[blk],
                        mtype,
                    )
                    .inspect_err(|_| self.vram.free_block(blk))
            });
            if let Err(e) = mapped {
                // Nothing has used the mapping yet; its blocks go straight
                // back, and the va it did not reach with them.
                self.release_mapped(space, va, i);
                let rest = va + i as u64 * BLOCK_SIZE;
                let _ = space.unmap_blocks(&self.platform, rest, (count - i) as usize);
                return Err(e);
            }
        }

        nbif6::flush_hdp(&self.platform, &self.props.ips)?;
        self.mes.invalidate_tlbs(
            &self.platform,
            &self.props.ips,
            &self.gmc,
            space.pasid as u16,
        )?;
        Ok(va)
    }

    fn release_mapped(&mut self, space: &mut AddressSpace, va: u64, count: u32) {
        for i in 0..count {
            let at = va + i as u64 * BLOCK_SIZE;
            if let Ok(Some(blk)) = space.mapped_block(&self.platform, at)
                && space.unmap_blocks(&self.platform, at, 1).is_ok()
            {
                self.vram.free_block(blk);
            }
        }
    }

    /// Unmap and free `count` blocks mapped from `va`, which the page tables
    /// name. If the unmap fails, the blocks are not freed, so the gpu can
    /// never reach a block handed out again.
    pub fn unmap_and_free(
        &mut self,
        space: &mut AddressSpace,
        va: u64,
        count: u32,
    ) -> Result<(), Error> {
        if count as usize > FREE_BATCH {
            let half = count / 2;
            self.unmap_and_free(space, va, half)?;
            return self.unmap_and_free(space, va + half as u64 * BLOCK_SIZE, count - half);
        }
        // The blocks are read from the page tables before the entries go.
        let mut blocks = [VramBlock(0); FREE_BATCH];
        for (i, slot) in blocks.iter_mut().take(count as usize).enumerate() {
            let at = va + i as u64 * BLOCK_SIZE;
            *slot = space
                .mapped_block(&self.platform, at)?
                .ok_or(ErrorKind::InvalidArgument.at("mapped block at va", at, 0u8))?;
        }
        self.unmap(space, va, count)?;
        self.free_blocks(&blocks[..count as usize]);
        Ok(())
    }

    /// Take `out.len()` free blocks, adjacent in vram when `contiguous`, as
    /// a surface the display scans out must be.
    pub fn alloc_blocks(&mut self, out: &mut [VramBlock], contiguous: bool) -> Result<(), Error> {
        let free = self.vram.free_blocks();
        let count = u32::try_from(out.len()).ok().filter(|&n| n <= free).ok_or(
            ErrorKind::OutOfVram
                .at("free vram blocks", 0u8, free)
                .want(out.len()),
        )?;
        if contiguous {
            let first = self.vram.alloc_contiguous(count)?;
            for (i, b) in out.iter_mut().enumerate() {
                *b = VramBlock(first.0 + i as u32);
            }
            return Ok(());
        }
        for i in 0..out.len() {
            match self.vram.alloc_block() {
                Ok(b) => out[i] = b,
                Err(e) => {
                    self.free_blocks(&out[..i]);
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    pub fn free_blocks(&mut self, blocks: &[VramBlock]) {
        for &b in blocks {
            self.vram.free_block(b);
        }
    }

    pub fn map(
        &mut self,
        space: &mut AddressSpace,
        blocks: &[VramBlock],
        mtype: MemType,
    ) -> Result<u64, Error> {
        let va = space.reserve_va(blocks.len())?;
        let mapped = space.map_blocks(
            &self.platform,
            &mut self.vram,
            &mut self.carver,
            va,
            blocks,
            mtype,
        );
        if let Err(e) = mapped {
            // Nothing has used the mapping yet; its entries go straight away.
            let _ = space.unmap_blocks(&self.platform, va, blocks.len());
            return Err(e);
        }
        nbif6::flush_hdp(&self.platform, &self.props.ips)?;
        self.mes.invalidate_tlbs(
            &self.platform,
            &self.props.ips,
            &self.gmc,
            space.pasid as u16,
        )?;
        Ok(va)
    }

    /// Suspend the queues, clear the entries of `count` blocks from `va`,
    /// flush the hdp and tlbs, resume.
    /// The blocks stay allocated; once no space maps them they may be freed.
    pub fn unmap(&mut self, space: &mut AddressSpace, va: u64, count: u32) -> Result<(), Error> {
        let suspended = space.has_active_queues();
        if suspended {
            self.mes
                .suspend_gang(&self.platform, &self.props.ips, &self.gmc, 0, 0)?;
        }

        let unmap_flush_res = (|| -> Result<(), Error> {
            space.unmap_blocks(&self.platform, va, count as usize)?;
            nbif6::flush_hdp(&self.platform, &self.props.ips)?;
            self.mes.invalidate_tlbs(
                &self.platform,
                &self.props.ips,
                &self.gmc,
                space.pasid as u16,
            )
        })();

        let resume_res = if suspended {
            self.mes
                .resume_gang(&self.platform, &self.props.ips, &self.gmc, 0, 0)
        } else {
            Ok(())
        };
        unmap_flush_res?;
        resume_res
    }

    pub fn create_gfx_queue(
        &mut self,
        space: &mut AddressSpace,
        slot: u32,
    ) -> Result<GfxQueue, Error> {
        let mut ctx = QueueCtx {
            p: &self.platform,
            ips: &self.props.ips,
            gmc: &self.gmc,
            vram: &mut self.vram,
            carver: &mut self.carver,
            mes: &mut self.mes,
        };
        GfxQueue::create(&mut ctx, space, slot)
    }

    pub fn create_gfx_queue_with_block(
        &mut self,
        space: &mut AddressSpace,
        slot: u32,
        mem_block: VramBlock,
    ) -> Result<GfxQueue, Error> {
        let mut ctx = QueueCtx {
            p: &self.platform,
            ips: &self.props.ips,
            gmc: &self.gmc,
            vram: &mut self.vram,
            carver: &mut self.carver,
            mes: &mut self.mes,
        };
        GfxQueue::create_with_block(&mut ctx, space, slot, mem_block)
    }

    pub fn dump_engines(&self) {
        gc12::dump_regs(&self.platform, &self.props.ips);
        gmc12::dump_fault_regs(&self.platform, &self.props.ips);
        mes12::dump_regs(&self.platform, &self.props.ips);
    }

    pub fn destroy_gfx_queue(
        &mut self,
        queue: GfxQueue,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        let mut ctx = QueueCtx {
            p: &self.platform,
            ips: &self.props.ips,
            gmc: &self.gmc,
            vram: &mut self.vram,
            carver: &mut self.carver,
            mes: &mut self.mes,
        };
        queue.destroy(&mut ctx, space)
    }

    pub fn destroy_gfx_queue_unmapped(
        &mut self,
        queue: GfxQueue,
        space: &mut AddressSpace,
    ) -> Result<VramBlock, Error> {
        let mut ctx = QueueCtx {
            p: &self.platform,
            ips: &self.props.ips,
            gmc: &self.gmc,
            vram: &mut self.vram,
            carver: &mut self.carver,
            mes: &mut self.mes,
        };
        queue.destroy_unmapped(&mut ctx, space)
    }

    pub fn destroy_address_space(&mut self, space: AddressSpace) {
        space.destroy(&mut self.vram, &mut self.carver);
    }

    pub fn shutdown(mut self) -> Result<P, Error> {
        let progress = BringUpProgress {
            stage: BringUpStage::MesStarted,
            gmc: self.gmc,
            vram: self.vram,
            carver: self.carver,
            psp: Some(self.psp),
            smu: Some(self.smu),
            irq: Some(self.irq),
            mes: Some(self.mes),
            scratch_page_vram: self.scratch_page_vram,
            vmid0_pt_vram: self.vmid0_pt_vram,
            smu_table_vram: self.smu_table_vram,
            csb_vram: self.csb_vram,
            reset_performed: self.reset_performed,
        };
        progress.teardown(&mut self.platform, &self.props.ips, self.dummy_dma)?;
        Ok(self.platform)
    }
}

struct BringUpProgress {
    stage: BringUpStage,
    gmc: GmcConfig,
    vram: BlockAllocator,
    carver: PageCarver,
    psp: Option<PspContext>,
    smu: Option<SmuState>,
    irq: Option<IrqHandler>,
    mes: Option<MesContext>,
    scratch_page_vram: u64,
    vmid0_pt_vram: u64,
    smu_table_vram: u64,
    csb_vram: u64,
    reset_performed: bool,
}

impl BringUpProgress {
    const fn new() -> Self {
        Self {
            stage: BringUpStage::Discovery,
            gmc: GmcConfig {
                fb_base: 0,
                fb_offset: 0,
                vram_size: 0,
                vm_cntx_cntl: 0,
            },
            vram: BlockAllocator::new(),
            carver: PageCarver::new(),
            psp: None,
            smu: None,
            irq: None,
            mes: None,
            scratch_page_vram: 0,
            vmid0_pt_vram: 0,
            smu_table_vram: 0,
            csb_vram: 0,
            reset_performed: false,
        }
    }

    /// Single top-down quiesce and resource release path shared by bring-up
    /// error recovery and `Device::shutdown`.
    fn teardown<P: Platform>(
        mut self,
        p: &mut P,
        ips: &IpTable,
        dummy_dma: DmaBuf,
    ) -> Result<(), Error> {
        // Every failure is logged; the first is returned.
        let mut first_err: Option<Error> = None;
        let log = &*p;
        let mut record = |r: Result<(), Error>| {
            if let Err(e) = r {
                log.log(LogLevel::Error, format_args!("teardown: {e}"));
                first_err.get_or_insert(e);
            }
        };

        if self.stage >= BringUpStage::MesStarted {
            if let Some(mes) = self.mes.take() {
                record(mes.shutdown(p, ips, &mut self.vram, &mut self.carver));
            } else {
                record(mes12::halt_pipes(p, ips));
            }
        }
        if self.stage >= BringUpStage::CpEnabled {
            record(gc12::set_cp_halt(p, ips, true));
        }
        if self.stage >= BringUpStage::IrqEnabled {
            record(ih7::disable(p, ips));
            if let Some(irq) = self.irq.take() {
                self.carver
                    .free_pages(&mut self.vram, irq.ring_vram_offset(), 1);
                self.carver
                    .free_pages(&mut self.vram, irq.wptr_vram_offset(), 1);
            }
        }
        if self.stage >= BringUpStage::PspRing
            && let Some(psp) = self.psp.take()
        {
            record(psp.shutdown(p, ips, &mut self.vram, &mut self.carver));
        }
        if self.stage >= BringUpStage::SmuReady
            && let Some(mut smu) = self.smu.take()
        {
            record(smu14::prepare_for_unload(&mut smu, p, ips));
        }

        for off in [
            self.scratch_page_vram,
            self.vmid0_pt_vram,
            self.smu_table_vram,
            self.csb_vram,
        ] {
            if off != 0 {
                self.carver.free_pages(&mut self.vram, off, 1);
            }
        }
        p.dma_free(dummy_dma);

        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

fn bring_up_inner<P: Platform>(
    p: &P,
    staging: &mut DmaBuf,
    dummy_dma_addr: u64,
    props: &mut DeviceProps,
    prog: &mut BringUpProgress,
) -> Result<(), Error> {
    discover_into(p, staging, props)?;
    check_supported_device(props)?;
    prog.stage = BringUpStage::AlwaysOn;

    // Single entry path: if PSP sOS is alive, issue SMU Mode1Reset (without
    // touching potentially power-gated GC registers) and re-run IP discovery.
    if psp14::is_sos_alive(p, &props.ips)? {
        p.log(
            LogLevel::Info,
            format_args!("psp sOS already alive (MPASP C2PMSG_81 != 0); issuing mode1 reset"),
        );
        prog.stage = BringUpStage::Discovery;
        smu14::mode1_reset(p, &props.ips)?;
        prog.reset_performed = true;
        discover_into(p, staging, props)?;
        check_supported_device(props)?;
        prog.stage = BringUpStage::AlwaysOn;
    }

    nbif6::init(p, &props.ips)?;
    prog.gmc = gmc12::probe_aperture(p, &props.ips, props.vram_size_bytes)?;
    props.scanout =
        dcn4::detect_live_scanout(p, &props.ips, prog.gmc.fb_base, props.vram_size_bytes);
    init_vram_reservations(&mut prog.vram, props)?;

    prog.scratch_page_vram = alloc_zeroed_page(p, &mut prog.vram, &mut prog.carver)?;
    prog.vmid0_pt_vram = alloc_zeroed_page(p, &mut prog.vram, &mut prog.carver)?;
    prog.smu_table_vram = alloc_zeroed_page(p, &mut prog.vram, &mut prog.carver)?;
    prog.csb_vram = alloc_zeroed_page(p, &mut prog.vram, &mut prog.carver)?;

    gmc12::init_mmhub(
        p,
        &props.ips,
        &prog.gmc,
        prog.scratch_page_vram,
        prog.vmid0_pt_vram,
        dummy_dma_addr,
    )?;

    // The psp loads every firmware, starts RLC autoload and loads the register
    // list; the smu then enables its features, and only after that does RLC
    // autoload finish. amdgpu runs psp, smu, then gfx's autoload wait
    // (`amdgpu_device_fw_loading`, then phase-2 hw_init), and so does tinygrad.
    let (psp, sos_pkg, sos_name) = boot_psp_package(
        p,
        staging,
        props,
        &prog.gmc,
        &mut prog.vram,
        &mut prog.carver,
    )?;
    prog.psp = Some(psp);
    prog.stage = BringUpStage::PspRing;

    let fw_out = {
        let psp = prog.psp.as_mut().ok_or(ErrorKind::InvalidArgument.at(
            "psp context after start",
            0u8,
            0u8,
        ))?;
        let out = load_ip_firmware_table(p, staging, props, &prog.gmc, psp)?;
        psp.autoload_rlc(p, &props.ips, &prog.gmc)?;
        load_psp_reg_list(
            p,
            staging,
            &props.ips,
            &prog.gmc,
            psp,
            sos_name.as_str(),
            &sos_pkg,
        )?;
        out
    };

    let (smu, smu_ver, clocks) =
        smu14::init_and_enable_dpm(p, &props.ips, &prog.gmc, prog.smu_table_vram)?;
    prog.smu = Some(smu);
    prog.stage = BringUpStage::SmuReady;
    props.smu_version = smu_ver;
    props.clocks = clocks;

    gc12::wait_rlc_autoload(p, &props.ips)?;
    prog.stage = BringUpStage::GcPowered;

    // Bring up GC 12.0.x, GFXHUB 12.0, IH 7.0, and unified MES 12.0.
    bring_up_gc_ih_mes(p, props, prog, dummy_dma_addr, fw_out)?;

    p.log(
        LogLevel::Info,
        format_args!(
            "bring-up complete: {} MiB VRAM ({} MiB free), GFXCLK {}..{} MHz, UCLK {}..{} MHz, MES sched=0x{:x} kiq=0x{:x}",
            props.vram_size_bytes >> 20,
            prog.vram.free_bytes() >> 20,
            props.clocks.gfxclk.min_mhz,
            props.clocks.gfxclk.max_mhz,
            props.clocks.uclk.min_mhz,
            props.clocks.uclk.max_mhz,
            props.mes_sched_version,
            props.mes_kiq_version,
        ),
    );
    Ok(())
}

#[derive(Clone, Copy, Default)]
struct FwLoadOut {
    rs64: Rs64StartAddrs,
    mes_uc_start: u64,
}

fn bring_up_gc_ih_mes<P: Platform>(
    p: &P,
    props: &mut DeviceProps,
    prog: &mut BringUpProgress,
    dummy_dma_addr: u64,
    fw_out: FwLoadOut,
) -> Result<(), Error> {
    props.gc.gb_addr_config = gc12::read_gb_addr_config(p, &props.ips)?;
    props.gc.conformant_trunc_coord = gc12::read_conformant_trunc_coord(p, &props.ips)?;
    let rev_strap = nbif6::read_rev_id(p, &props.ips)?;
    gc12::init_golden_and_constants(p, &props.ips, rev_strap)?;
    gc12::init_csb(p, &props.ips, &prog.gmc, prog.csb_vram)?;
    gc12::config_rs64(p, &props.ips, fw_out.rs64)?;
    gmc12::init_gfxhub(
        p,
        &props.ips,
        &prog.gmc,
        prog.scratch_page_vram,
        prog.vmid0_pt_vram,
        dummy_dma_addr,
    )?;
    prog.stage = BringUpStage::CpEnabled;
    gc12::finish_init(p, &props.ips)?;

    nbif6::init_ih_control(p, &props.ips, dummy_dma_addr)?;
    prog.stage = BringUpStage::IrqEnabled;
    prog.irq = Some(ih7::init(
        p,
        &props.ips,
        &prog.gmc,
        &mut prog.vram,
        &mut prog.carver,
    )?);

    prog.stage = BringUpStage::MesStarted;
    let mes = MesContext::init(
        p,
        &props.ips,
        &prog.gmc,
        &mut prog.vram,
        &mut prog.carver,
        fw_out.mes_uc_start,
    )?;
    props.mes_sched_version = mes.sched_version;
    props.mes_kiq_version = mes.kiq_version;
    prog.mes = Some(mes);

    // amdgpu gates gfx clocks at late init, once every engine is up.
    gc12::enable_clock_gating(p, &props.ips, props.ips.find(SDMA1_HWID, 0).is_some())
}

fn discover_into<P: Platform>(
    p: &P,
    staging: &mut DmaBuf,
    props: &mut DeviceProps,
) -> Result<(), Error> {
    // SAFETY: host staging buffer is exclusively owned here.
    let buf = unsafe { staging.as_mut_slice(16 * 1024)? };
    discover_device(p, buf, props)
}

fn check_supported_device(props: &DeviceProps) -> Result<(), Error> {
    // Kicker SKUs require `*_k_*.bin` firmware names (`amdgpu_ucode.c:33-36`).
    // Refuse them explicitly rather than silently loading the wrong blob.
    if KICKER_DEVICES
        .iter()
        .any(|&(did, rev)| did == props.device_id && rev == props.revision_id)
    {
        return Err(ErrorKind::UnsupportedHardware.at(
            "kicker sku (device, revision)",
            props.device_id,
            props.revision_id,
        ));
    }
    let ips = &props.ips;
    let check = |hw_id: u16, major: u8, minor: u8| -> Result<(), Error> {
        let have = ips
            .version(hw_id, 0)
            .map_or(0, |v| u16::from_be_bytes([v.major, v.minor]));
        let want = u16::from_be_bytes([major, minor]);
        if have != want {
            return Err(ErrorKind::UnsupportedHardware
                .at("ip major.minor for hw id", hw_id, have)
                .want(want));
        }
        Ok(())
    };
    check(MP0_HWID, 14, 0)?;
    check(MP1_HWID, 14, 0)?;
    check(GC_HWID, 12, 0)?;
    check(MMHUB_HWID, 4, 1)?;
    check(NBIF_HWID, 6, 3)?;
    check(OSSSYS_HWID, 7, 0)?;
    Ok(())
}

fn init_vram_reservations(vram: &mut BlockAllocator, props: &DeviceProps) -> Result<(), Error> {
    let total = props.vram_size_bytes;
    vram.init(total)?;

    if props.scanout.active {
        vram.reserve_range(props.scanout.fb_offset, props.scanout.fb_size);
    } else {
        vram.reserve_range(0, 2 * 1024 * 1024);
    }

    let top_reserve = DEFAULT_TOP_RESERVE_BYTES
        .max(DISCOVERY_TMR_OFFSET)
        .min(total / 4);
    vram.reserve_range(total.saturating_sub(top_reserve), top_reserve);
    Ok(())
}

fn alloc_zeroed_page<P: Platform>(
    p: &P,
    vram: &mut BlockAllocator,
    carver: &mut PageCarver,
) -> Result<u64, Error> {
    let off = carver.alloc_page(vram)?;
    p.vram_zero(off, PAGE_SIZE as usize)?;
    Ok(off)
}

fn boot_psp_package<P: Platform>(
    p: &P,
    staging: &mut DmaBuf,
    props: &mut DeviceProps,
    gmc: &GmcConfig,
    vram: &mut BlockAllocator,
    carver: &mut PageCarver,
) -> Result<(PspContext, PspPackage, FwName), Error> {
    let mp0_ver = props
        .ips
        .version(MP0_HWID, 0)
        .ok_or(ErrorKind::UnsupportedHardware.at("ip block in discovery", MP0_HWID, 0u8))?;
    let sos_name = FwName::format("psp", mp0_ver, Some("sos"))?;
    let sos_len = load_fw_into(p, staging, sos_name.as_str())?;
    // SAFETY: exclusive host staging access.
    let blob = unsafe { staging.as_mut_slice(sos_len)? };
    let pkg = PspPackage::parse(blob)?;
    props.psp_sos_version = pkg.common.ucode_version;
    let (psp, reserves) = PspContext::start(p, &props.ips, gmc, vram, carver, blob, &pkg)?;
    for resv in reserves.into_iter().flatten() {
        if resv.size > 0 && resv.vram_offset < props.vram_size_bytes {
            vram.reserve_range(resv.vram_offset, resv.size);
        }
    }
    Ok((psp, pkg, sos_name))
}

fn load_psp_reg_list<P: Platform>(
    p: &P,
    staging: &mut DmaBuf,
    ips: &IpTable,
    gmc: &GmcConfig,
    psp: &mut PspContext,
    sos_name: &str,
    sos_pkg: &PspPackage,
) -> Result<(), Error> {
    let sos_len = load_fw_into(p, staging, sos_name)?;
    // SAFETY: exclusive host staging access.
    let sos_slice = unsafe { staging.as_mut_slice(sos_len)? };
    psp.load_reg_list(p, ips, gmc, sos_slice, sos_pkg)
}

fn load_ip_firmware_table<P: Platform>(
    p: &P,
    staging: &mut DmaBuf,
    props: &DeviceProps,
    gmc: &GmcConfig,
    psp: &mut PspContext,
) -> Result<FwLoadOut, Error> {
    let mut out = FwLoadOut::default();

    for step in IP_FW_TABLE {
        let Some(ver) = props.ips.version(step.hw_id, 0) else {
            if step.optional_ip {
                continue;
            }
            return Err(ErrorKind::UnsupportedHardware.at(
                "ip block in discovery",
                step.hw_id,
                0u8,
            ));
        };
        let name = FwName::format(step.prefix, ver, step.suffix)?;
        let len = load_fw_into(p, staging, name.as_str())?;
        // SAFETY: exclusive host staging access.
        let blob = unsafe { staging.as_mut_slice(len)? };
        dispatch_fw_step(p, &props.ips, gmc, psp, step.kind, blob, &mut out)?;
    }

    Ok(out)
}

fn dispatch_fw_step<P: Platform>(
    p: &P,
    ips: &IpTable,
    gmc: &GmcConfig,
    psp: &mut PspContext,
    kind: FwKind,
    blob: &[u8],
    out: &mut FwLoadOut,
) -> Result<(), Error> {
    match kind {
        FwKind::Smc => {
            let img = SmcImage::parse(blob)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_SMU, img.payload)
        }
        FwKind::Sdma => {
            let img = SdmaImage::parse(blob)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_SDMA_UCODE_TH0, img.th0)
        }
        FwKind::Imu => {
            let img = ImuImage::parse(blob)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_IMU_I, img.iram)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_IMU_D, img.dram)
        }
        FwKind::Rlc => {
            let img = RlcImage::parse(blob)?;
            let parts = [
                (GFX_FW_TYPE_RLC_RESTORE_LIST_GPM_MEM, img.gpm),
                (GFX_FW_TYPE_RLC_RESTORE_LIST_SRM_MEM, img.srm),
                (GFX_FW_TYPE_RLC_IRAM, img.iram),
                (GFX_FW_TYPE_RLC_DRAM_BOOT, img.dram_boot),
                (GFX_FW_TYPE_RLC_G, Some(img.rlc_g)),
            ];
            for (fw_type, slice) in parts {
                if let Some(bytes) = slice {
                    psp.load_ip_fw(p, ips, gmc, fw_type, bytes)?;
                }
            }
            Ok(())
        }
        FwKind::Rs64Pfp => {
            let img = GfxRs64Image::parse(blob)?;
            require_fw_version("pfp", img.common.ucode_version, MIN_PFP_USERQ_VERSION)?;
            out.rs64.pfp = img.ucode_start_addr;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_PFP, img.code)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_PFP_P0_STACK, img.data)
        }
        FwKind::Rs64Me => {
            let img = GfxRs64Image::parse(blob)?;
            require_fw_version("me", img.common.ucode_version, MIN_ME_USERQ_VERSION)?;
            out.rs64.me = img.ucode_start_addr;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_ME, img.code)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_ME_P0_STACK, img.data)
        }
        FwKind::Rs64Mec => {
            let img = GfxRs64Image::parse(blob)?;
            require_fw_version("mec", img.common.ucode_version, MIN_MEC_USERQ_VERSION)?;
            out.rs64.mec = img.ucode_start_addr;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_MEC, img.code)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_MEC_P0_STACK, img.data)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_MEC_P1_STACK, img.data)
        }
        FwKind::UniMes => {
            let img = MesImage::parse(blob)?;
            require_fw_version(
                "uni_mes",
                img.mes_ucode_version & AMDGPU_MES_VERSION_MASK,
                MIN_UNI_MES_USERQ_VERSION,
            )?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_CP_MES, img.code)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_MES_STACK, img.data)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_CP_MES_KIQ, img.code)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_MES_KIQ_STACK, img.data)?;
            out.mes_uc_start = img.ucode_start_addr;
            Ok(())
        }
    }
}

fn require_fw_version(what: &'static str, have: u32, min: u32) -> Result<(), Error> {
    if have < min {
        return Err(ErrorKind::UnsupportedHardware.at(what, 0u8, have).want(min));
    }
    Ok(())
}

fn load_fw_into<P: Platform>(p: &P, staging: &mut DmaBuf, name: &str) -> Result<usize, Error> {
    // SAFETY: staging buffer is exclusively owned during firmware load.
    let dst = unsafe { staging.as_mut_slice(staging.size)? };
    let res = p.load_firmware(name, dst);
    if let Err(e) = res {
        // The error cannot hold a name; the log can.
        p.log(LogLevel::Error, format_args!("firmware {name}: {e}"));
    }
    res
}

fn dump_bringup_error<P: Platform>(p: &P, ips: &IpTable, stage: BringUpStage, err: Error) {
    p.log(LogLevel::Error, format_args!("bring-up failed: {err}"));
    if stage < BringUpStage::AlwaysOn || ips.entries().is_empty() {
        return;
    }
    psp14::dump_regs(p, ips);
    smu14::dump_regs(p, ips);
    gmc12::dump_mmhub_fault_reg(p, ips);
    if stage >= BringUpStage::GcPowered {
        gmc12::dump_gfxhub_fault_reg(p, ips);
        gc12::dump_regs(p, ips);
    }
    if stage >= BringUpStage::MesStarted {
        mes12::dump_regs(p, ips);
    }
}
