use core::fmt::{self, Write};
use core::mem::MaybeUninit;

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
use super::vm::{AddressSpace, MemType, PasidMap};

/// Blocks `unmap_and_free` frees per suspend of the queues; a larger free
/// takes several, keeping the stack bounded.
const FREE_BATCH: usize = 128;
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
/// Constructed in place in caller storage by `Device::bring_up_in_place` (or
/// `Device::bring_up`) and torn down in place by `Device::shutdown_in_place`
/// (or `Device::shutdown`) so the several-KiB device never moves on the stack.
pub struct Device<P: Platform> {
    platform: P,
    stage: BringUpStage,
    props: DeviceProps,
    gmc: GmcConfig,
    vram: BlockAllocator,
    carver: PageCarver,
    psp: Option<PspContext>,
    smu: Option<SmuState>,
    mes: Option<MesContext>,
    irq: Option<IrqHandler>,
    dummy_dma: DmaBuf,
    scratch_page_vram: u64,
    vmid0_pt_vram: u64,
    smu_table_vram: u64,
    csb_vram: u64,
    pasids: PasidMap,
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
    pub fn bring_up(platform: P) -> Result<Self, Error> {
        let mut slot = MaybeUninit::uninit();
        Self::bring_up_in_place(&mut slot, platform)?;
        // SAFETY: `bring_up_in_place` initialized every field on `Ok(())`.
        Ok(unsafe { slot.assume_init() })
    }

    /// Execute the single core bring-up path directly into caller storage `slot`
    /// without placing a `Device<P>` on the stack.
    ///
    /// On `Err`, hardware reached so far is quiesced, temporary DMA is freed,
    /// `platform` is dropped, and `slot` must be treated as uninitialized.
    #[inline(never)]
    pub fn bring_up_in_place(slot: &mut MaybeUninit<Self>, platform: P) -> Result<(), Error> {
        let ptr = slot.as_mut_ptr();
        // SAFETY: initialize every field of `*ptr` in place before forming `&mut Device<P>`.
        // Plain numeric/array sub-structs (`props`, `gmc`, `vram`, `carver`) are
        // zero-valid; `platform` and typed fields are written explicitly so `Option`
        // discriminants and `DeviceProps` defaults are exact.
        unsafe {
            core::ptr::write_bytes(ptr, 0, 1);
            (&raw mut (*ptr).platform).write(platform);
            (&raw mut (*ptr).stage).write(BringUpStage::Discovery);
            (&raw mut (*ptr).props.gc.wave_size).write(32);
            (&raw mut (*ptr).props.gc.lds_size_per_cu_bytes).write(65536);
            (&raw mut (*ptr).props.gc.max_waves_per_simd).write(16);
            (&raw mut (*ptr).props.gc.num_simds_per_cu).write(2);
            (&raw mut (*ptr).psp).write(None);
            (&raw mut (*ptr).smu).write(None);
            (&raw mut (*ptr).mes).write(None);
            (&raw mut (*ptr).irq).write(None);
            (&raw mut (*ptr).dummy_dma).write(DmaBuf {
                cpu_ptr: core::ptr::null_mut(),
                device_addr: 0,
                size: 0,
            });
            (&raw mut (*ptr).pasids).write(PasidMap::new());
            (&raw mut (*ptr).reset_performed).write(false);
        }
        // SAFETY: every field of `*ptr` is now initialized.
        let dev = unsafe { &mut *ptr };
        if let Err(e) = dev.bring_up_body() {
            dump_bringup_error(&dev.platform, &dev.props.ips, dev.stage, e);
            if let Err(t) = dev.teardown_in_place() {
                dev.platform.log(
                    LogLevel::Error,
                    format_args!("teardown after the failed bring-up: {t}"),
                );
            }
            // SAFETY: caller treats `slot` as uninitialized on `Err`.
            unsafe { core::ptr::drop_in_place(ptr) };
            return Err(e);
        }
        Ok(())
    }

    #[inline(never)]
    fn bring_up_body(&mut self) -> Result<(), Error> {
        let mut staging = self
            .platform
            .dma_alloc(FW_STAGING_BYTES, PAGE_SIZE as usize)?;
        let dummy_dma = match self
            .platform
            .dma_alloc(PAGE_SIZE as usize, PAGE_SIZE as usize)
        {
            Ok(d) => d,
            Err(e) => {
                self.platform.dma_free(staging);
                return Err(e);
            }
        };
        if let Err(e) = dummy_dma.zero(0, PAGE_SIZE as usize) {
            self.platform.dma_free(dummy_dma);
            self.platform.dma_free(staging);
            return Err(e);
        }
        self.dummy_dma = dummy_dma;

        let res = self.bring_up_stages(&mut staging);
        self.platform.dma_free(staging);
        res?;

        if self.psp.is_none() || self.smu.is_none() || self.irq.is_none() || self.mes.is_none() {
            return Err(ErrorKind::InvalidArgument.at(
                "bring-up finished every stage",
                0u8,
                self.stage as u8,
            ));
        }
        Ok(())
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
        let smu =
            self.smu
                .as_mut()
                .ok_or(ErrorKind::InvalidArgument.at("smu context live", 0u8, 0u8))?;
        smu.read_metrics(&self.platform, &self.props.ips, self.smu_table_vram)
    }

    pub fn irq_handler(&self) -> Result<IrqHandler, Error> {
        self.irq
            .ok_or(ErrorKind::InvalidArgument.at("irq handler live", 0u8, 0u8))
    }

    pub fn create_address_space(&mut self) -> Result<AddressSpace, Error> {
        let mut slot = MaybeUninit::uninit();
        self.create_address_space_in_place(&mut slot)?;
        // SAFETY: `create_address_space_in_place` initialized `slot` on `Ok(())`.
        Ok(unsafe { slot.assume_init() })
    }

    #[inline(never)]
    pub fn create_address_space_in_place(
        &mut self,
        slot: &mut MaybeUninit<AddressSpace>,
    ) -> Result<(), Error> {
        let pasid = self.pasids.alloc()?;
        AddressSpace::init_in_place(
            slot,
            &self.platform,
            &self.gmc,
            &mut self.vram,
            &mut self.carver,
            pasid,
        )
        .inspect_err(|_| self.pasids.free(pasid))
    }

    /// Allocate `count` 2 MiB blocks, wherever they are free or adjacent in
    /// vram when `contiguous`, and map them in order at one new va in
    /// `space`. The page tables are the record of which blocks they are
    /// (`AddressSpace::mapped_block`).
    pub fn alloc_and_map(
        &mut self,
        space: &mut AddressSpace,
        count: u32,
        contiguous: bool,
        mtype: MemType,
    ) -> Result<u64, Error> {
        space.usable()?;
        if count > self.vram.free_blocks() {
            return Err(ErrorKind::OutOfVram
                .at("free vram blocks", 0u8, self.vram.free_blocks())
                .want(count));
        }
        let va = space.reserve_va(count as usize)?;
        let run = match contiguous.then(|| self.vram.alloc_contiguous(count)) {
            Some(Err(e)) => {
                space.release_va(va, count as usize);
                return Err(e);
            }
            run => run.and_then(Result::ok),
        };
        for i in 0..count {
            let at = va + i as u64 * BLOCK_SIZE;
            let block = match run {
                Some(first) => Ok(VramBlock(first.0 + i)),
                None => self.vram.alloc_block(),
            };
            let mapped = block.and_then(|blk| {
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
                // The rest of the run was never mapped, nor the address past here.
                if let Some(first) = run {
                    (i + 1..count).for_each(|j| self.vram.free_block(VramBlock(first.0 + j)));
                }
                space.release_va(at, (count - i) as usize);
                self.take_back(space, va, i);
                return Err(e);
            }
        }
        if let Err(e) = self.show_mappings(space) {
            self.take_back(space, va, count);
            return Err(e);
        }
        Ok(va)
    }

    /// Let the gpu see the entries just written for `space`.
    fn show_mappings(&mut self, space: &AddressSpace) -> Result<(), Error> {
        nbif6::flush_hdp(&self.platform, &self.props.ips)?;
        let mes =
            self.mes
                .as_mut()
                .ok_or(ErrorKind::InvalidArgument.at("mes context live", 0u8, 0u8))?;
        mes.invalidate_tlbs(&self.platform, &self.props.ips, &self.gmc, space.pasid)
    }

    /// Undo a mapping whose address was never handed out. A client's buffer
    /// can touch any address of its space, so the gpu may have walked the
    /// entries all the same: they go as any mapping goes, and the blocks are
    /// free only once they have. If they cannot, the space is lost and
    /// keeps them.
    fn take_back(&mut self, space: &mut AddressSpace, va: u64, count: u32) {
        if let Err(e) = self.unmap_and_free(space, va, count) {
            self.platform.log(
                LogLevel::Error,
                format_args!("a mapping left half made could not be undone: {e}"),
            );
            space.mark_lost();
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
        space.usable()?;
        let mut done = 0;
        while done < count {
            let batch = (count - done).min(FREE_BATCH as u32);
            let from = va + done as u64 * BLOCK_SIZE;
            // The blocks are read from the page tables before the entries go.
            let mut blocks = [VramBlock(0); FREE_BATCH];
            for (i, slot) in blocks.iter_mut().take(batch as usize).enumerate() {
                let at = from + i as u64 * BLOCK_SIZE;
                *slot = space
                    .mapped_block(&self.platform, at)?
                    .ok_or(ErrorKind::InvalidArgument.at("mapped block at va", at, 0u8))?;
            }
            self.unmap(space, from, batch)?;
            self.free_blocks(&blocks[..batch as usize]);
            done += batch;
        }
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
        space.usable()?;
        let va = space.reserve_va(blocks.len())?;
        let mapped = space.map_blocks(
            &self.platform,
            &mut self.vram,
            &mut self.carver,
            va,
            blocks,
            mtype,
        );
        if let Err(e) = mapped.and_then(|()| self.show_mappings(space)) {
            // The blocks leave with the caller, who frees none of them if
            // undoing this lost the space.
            if let Err(undo) = self.unmap(space, va, blocks.len() as u32) {
                self.platform.log(
                    LogLevel::Error,
                    format_args!("a mapping left half made could not be undone: {undo}"),
                );
            }
            return Err(e);
        }
        Ok(va)
    }

    /// Take the entries of `count` blocks from `va` away from the gpu
    /// (`MesContext::revoke`). The blocks stay allocated; once no space maps
    /// them they may be freed. On an error the space is lost.
    pub fn unmap(&mut self, space: &mut AddressSpace, va: u64, count: u32) -> Result<(), Error> {
        space.usable()?;
        let mes =
            self.mes
                .as_mut()
                .ok_or(ErrorKind::InvalidArgument.at("mes context live", 0u8, 0u8))?;
        mes.revoke(
            &self.platform,
            &self.props.ips,
            &self.gmc,
            space,
            va,
            count as usize,
        )
    }

    pub fn create_gfx_queue(
        &mut self,
        space: &mut AddressSpace,
        slot: u32,
    ) -> Result<GfxQueue, Error> {
        space.usable()?;
        let mes =
            self.mes
                .as_mut()
                .ok_or(ErrorKind::InvalidArgument.at("mes context live", 0u8, 0u8))?;
        let mut ctx = QueueCtx {
            p: &self.platform,
            ips: &self.props.ips,
            gmc: &self.gmc,
            vram: &mut self.vram,
            carver: &mut self.carver,
            mes,
        };
        GfxQueue::create(&mut ctx, space, slot)
    }

    pub fn create_gfx_queue_with_block(
        &mut self,
        space: &mut AddressSpace,
        slot: u32,
        mem_block: VramBlock,
    ) -> Result<GfxQueue, Error> {
        space.usable()?;
        let mes =
            self.mes
                .as_mut()
                .ok_or(ErrorKind::InvalidArgument.at("mes context live", 0u8, 0u8))?;
        let mut ctx = QueueCtx {
            p: &self.platform,
            ips: &self.props.ips,
            gmc: &self.gmc,
            vram: &mut self.vram,
            carver: &mut self.carver,
            mes,
        };
        GfxQueue::create_with_block(&mut ctx, space, slot, mem_block)
    }

    pub fn fault_held(&self) -> bool {
        gmc12::fault_held(&self.platform, &self.props.ips)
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
        space.usable()?;
        let mes =
            self.mes
                .as_mut()
                .ok_or(ErrorKind::InvalidArgument.at("mes context live", 0u8, 0u8))?;
        let mut ctx = QueueCtx {
            p: &self.platform,
            ips: &self.props.ips,
            gmc: &self.gmc,
            vram: &mut self.vram,
            carver: &mut self.carver,
            mes,
        };
        queue.destroy(&mut ctx, space)
    }

    pub fn destroy_gfx_queue_unmapped(
        &mut self,
        queue: GfxQueue,
        space: &mut AddressSpace,
    ) -> Result<VramBlock, Error> {
        space.usable()?;
        let mes =
            self.mes
                .as_mut()
                .ok_or(ErrorKind::InvalidArgument.at("mes context live", 0u8, 0u8))?;
        let mut ctx = QueueCtx {
            p: &self.platform,
            ips: &self.props.ips,
            gmc: &self.gmc,
            vram: &mut self.vram,
            carver: &mut self.carver,
            mes,
        };
        queue.destroy_unmapped(&mut ctx, space)
    }

    /// Give back a space's tables and its pasid. A lost space keeps both:
    /// the gpu may still walk the tables, under that pasid.
    pub fn destroy_address_space(&mut self, mut space: AddressSpace) {
        self.destroy_address_space_in_place(&mut space);
    }

    #[inline(never)]
    pub fn destroy_address_space_in_place(&mut self, space: &mut AddressSpace) {
        if space.is_lost() {
            return;
        }
        self.pasids.free(space.pasid);
        space.destroy_in_place(&mut self.vram, &mut self.carver);
    }

    pub fn shutdown(mut self) -> Result<P, Error> {
        self.shutdown_in_place()?;
        Ok(self.platform)
    }

    #[inline(never)]
    pub fn shutdown_in_place(&mut self) -> Result<(), Error> {
        self.teardown_in_place()
    }

    #[inline(never)]
    fn teardown_in_place(&mut self) -> Result<(), Error> {
        let ips = &self.props.ips;
        let mut first_err: Option<Error> = None;
        let p = &self.platform;
        let mut record = |r: Result<(), Error>| {
            if let Err(e) = r {
                p.log(LogLevel::Error, format_args!("teardown: {e}"));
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
            &mut self.scratch_page_vram,
            &mut self.vmid0_pt_vram,
            &mut self.smu_table_vram,
            &mut self.csb_vram,
        ] {
            if *off != 0 {
                self.carver.free_pages(&mut self.vram, *off, 1);
                *off = 0;
            }
        }
        let dummy = core::mem::replace(
            &mut self.dummy_dma,
            DmaBuf {
                cpu_ptr: core::ptr::null_mut(),
                device_addr: 0,
                size: 0,
            },
        );
        self.platform.dma_free(dummy);
        self.stage = BringUpStage::Discovery;

        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    #[inline(never)]
    fn bring_up_stages(&mut self, staging: &mut DmaBuf) -> Result<(), Error> {
        discover_into(&self.platform, staging, &mut self.props)?;
        check_supported_device(&self.props)?;
        self.stage = BringUpStage::AlwaysOn;

        // Single entry path: if PSP sOS is alive, issue SMU Mode1Reset (without
        // touching potentially power-gated GC registers) and re-run IP discovery.
        if psp14::is_sos_alive(&self.platform, &self.props.ips)? {
            self.platform.log(
                LogLevel::Info,
                format_args!("psp sOS already alive (MPASP C2PMSG_81 != 0); issuing mode1 reset"),
            );
            self.stage = BringUpStage::Discovery;
            smu14::mode1_reset(&self.platform, &self.props.ips)?;
            self.reset_performed = true;
            discover_into(&self.platform, staging, &mut self.props)?;
            check_supported_device(&self.props)?;
            self.stage = BringUpStage::AlwaysOn;
        }

        nbif6::init(&self.platform, &self.props.ips)?;
        self.gmc =
            gmc12::probe_aperture(&self.platform, &self.props.ips, self.props.vram_size_bytes)?;
        self.props.scanout = dcn4::detect_live_scanout(
            &self.platform,
            &self.props.ips,
            self.gmc.fb_base,
            self.props.vram_size_bytes,
        );
        init_vram_reservations(&mut self.vram, &self.props)?;

        self.scratch_page_vram =
            alloc_zeroed_page(&self.platform, &mut self.vram, &mut self.carver)?;
        self.vmid0_pt_vram = alloc_zeroed_page(&self.platform, &mut self.vram, &mut self.carver)?;
        self.smu_table_vram = alloc_zeroed_page(&self.platform, &mut self.vram, &mut self.carver)?;
        self.csb_vram = alloc_zeroed_page(&self.platform, &mut self.vram, &mut self.carver)?;

        gmc12::init_mmhub(
            &self.platform,
            &self.props.ips,
            &self.gmc,
            self.scratch_page_vram,
            self.vmid0_pt_vram,
            self.dummy_dma.device_addr,
        )?;

        let sos_name = boot_psp_package(
            &self.platform,
            staging,
            &mut self.props,
            &self.gmc,
            &mut self.vram,
            &mut self.carver,
            &mut self.psp,
        )?;
        self.stage = BringUpStage::PspRing;

        let fw_out = {
            let psp = self.psp.as_mut().ok_or(ErrorKind::InvalidArgument.at(
                "psp context after start",
                0u8,
                0u8,
            ))?;
            let out = load_ip_firmware_table(&self.platform, staging, &self.props, &self.gmc, psp)?;
            psp.autoload_rlc(&self.platform, &self.props.ips, &self.gmc)?;
            load_psp_reg_list(
                &self.platform,
                staging,
                &self.props.ips,
                &self.gmc,
                psp,
                sos_name.as_str(),
            )?;
            out
        };

        let (smu, smu_ver, clocks) = smu14::init_and_enable_dpm(
            &self.platform,
            &self.props.ips,
            &self.gmc,
            self.smu_table_vram,
        )?;
        self.smu = Some(smu);
        self.stage = BringUpStage::SmuReady;
        self.props.smu_version = smu_ver;
        self.props.clocks = clocks;

        gc12::wait_rlc_autoload(&self.platform, &self.props.ips)?;
        self.stage = BringUpStage::GcPowered;

        self.bring_up_gc_ih_mes(fw_out)?;

        self.platform.log(
            LogLevel::Info,
            format_args!(
                "bring-up complete: {} MiB VRAM ({} MiB free), GFXCLK {}..{} MHz, UCLK {}..{} MHz, MES sched=0x{:x} kiq=0x{:x}",
                self.props.vram_size_bytes >> 20,
                self.vram.free_bytes() >> 20,
                self.props.clocks.gfxclk.min_mhz,
                self.props.clocks.gfxclk.max_mhz,
                self.props.clocks.uclk.min_mhz,
                self.props.clocks.uclk.max_mhz,
                self.props.mes_sched_version,
                self.props.mes_kiq_version,
            ),
        );
        Ok(())
    }

    #[inline(never)]
    fn bring_up_gc_ih_mes(&mut self, fw_out: FwLoadOut) -> Result<(), Error> {
        let p = &self.platform;
        self.props.gc.gb_addr_config = gc12::read_gb_addr_config(p, &self.props.ips)?;
        self.props.gc.conformant_trunc_coord =
            gc12::read_conformant_trunc_coord(p, &self.props.ips)?;
        let rev_strap = nbif6::read_rev_id(p, &self.props.ips)?;
        gc12::init_golden_and_constants(p, &self.props.ips, rev_strap)?;
        gc12::init_csb(p, &self.props.ips, &self.gmc, self.csb_vram)?;
        gc12::config_rs64(p, &self.props.ips, fw_out.rs64)?;
        gmc12::init_gfxhub(
            p,
            &self.props.ips,
            &self.gmc,
            self.scratch_page_vram,
            self.vmid0_pt_vram,
            self.dummy_dma.device_addr,
        )?;
        self.stage = BringUpStage::CpEnabled;
        gc12::finish_init(p, &self.props.ips)?;

        nbif6::init_ih_control(p, &self.props.ips, self.dummy_dma.device_addr)?;
        self.stage = BringUpStage::IrqEnabled;
        self.irq = Some(ih7::init(
            p,
            &self.props.ips,
            &self.gmc,
            &mut self.vram,
            &mut self.carver,
        )?);

        self.stage = BringUpStage::MesStarted;
        let mes = MesContext::init(
            p,
            &self.props.ips,
            &self.gmc,
            &mut self.vram,
            &mut self.carver,
            fw_out.mes_uc_start,
        )?;
        self.props.mes_sched_version = mes.sched_version;
        self.props.mes_kiq_version = mes.kiq_version;
        self.mes = Some(mes);

        // amdgpu gates gfx clocks at late init, once every engine is up.
        gc12::enable_clock_gating(
            p,
            &self.props.ips,
            self.props.ips.find(SDMA1_HWID, 0).is_some(),
        )
    }
}

#[derive(Clone, Copy, Default)]
struct FwLoadOut {
    rs64: Rs64StartAddrs,
    mes_uc_start: u64,
}

#[inline(never)]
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

#[inline(never)]
fn boot_psp_package<P: Platform>(
    p: &P,
    staging: &mut DmaBuf,
    props: &mut DeviceProps,
    gmc: &GmcConfig,
    vram: &mut BlockAllocator,
    carver: &mut PageCarver,
    psp_slot: &mut Option<PspContext>,
) -> Result<FwName, Error> {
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
    *psp_slot = Some(psp);
    for resv in reserves.into_iter().flatten() {
        vram.reserve_range(resv.vram_offset, resv.size);
    }
    Ok(sos_name)
}

#[inline(never)]
fn load_psp_reg_list<P: Platform>(
    p: &P,
    staging: &mut DmaBuf,
    ips: &IpTable,
    gmc: &GmcConfig,
    psp: &mut PspContext,
    sos_name: &str,
) -> Result<(), Error> {
    let sos_len = load_fw_into(p, staging, sos_name)?;
    // SAFETY: exclusive host staging access.
    let sos_slice = unsafe { staging.as_mut_slice(sos_len)? };
    let sos_pkg = PspPackage::parse(sos_slice)?;
    psp.load_reg_list(p, ips, gmc, sos_slice, &sos_pkg)
}

#[inline(never)]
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

#[inline(never)]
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
