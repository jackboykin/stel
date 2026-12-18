use core::fmt::{self, Write};
use core::marker::PhantomData;
use core::mem::MaybeUninit;

use super::dcn::v4_1_0::{self as dcn4, Aux, CursorImage, Route, Scan};
pub use super::dcn::v4_1_0::{CURSOR_SIDE, Plug, Plugs};
use super::dcn::v4_1_0_link as link;
pub use super::dcn::v4_1_0_micro::Probe;
use super::dcn::v4_1_0_micro::{self as micro, Micro};
use super::discovery::discover_device;
use super::discovery_defs::{
    DISCOVERY_TMR_OFFSET, GC_HWID, MMHUB_HWID, MP0_HWID, MP1_HWID, NBIF_HWID, OSSSYS_HWID,
    SDMA0_HWID, SDMA1_HWID, SMUIO_HWID, UVD_HWID,
};
use super::dp::aux::Channel;
use super::dp::caps::{self, Caps, Link};
use super::dp::edid;
use super::dp::train::{self, Drive};
use super::dp::wire::{self, DisplayBlock, Picture, Target};
use super::edid::Mode;
use super::error::{Error, ErrorKind};
use super::fw::{
    CommonHeader, GfxRs64Image, ImuImage, MesImage, MicroImage, PspPackage, RlcImage, SdmaImage,
    SmcImage,
};
use super::fw_defs::KICKER_DEVICES;
use super::gc::v12_0::{self as gc12, Rs64StartAddrs};
use super::gmc::v12_0::{self as gmc12, GmcConfig, MmhubContext};
use super::ih::v7_0::{self as ih7, IrqHandler, PlatformIrqIo};
use super::list::List;
use super::mem::{
    BLOCK_SIZE, BlockAllocator, PAGE_SIZE, PAGES_PER_BLOCK, Page, PageCarver, VramAt, VramBlock,
};
use super::mes::v12_0::{MesContext, PIPE_PAGES};
use super::mes::v12_api_defs::AMDGPU_MES_VERSION_MASK;
use super::nbif::v6_3_1::{self as nbif6, Hdp};
use super::platform::{DmaBuf, LogLevel, Platform, ScratchBuf, Step, block, pause_until};
use super::pm4::{GfxQueue, IndirectBuffer, OFF_FENCE, QueueCtx, Ring, Stood};
use super::props::{Connector, ConnectorKind, DeviceProps, Display, IpTable, IpVersion, Scanout};
use super::psp::gfx_if_defs::{
    GFX_FW_TYPE_CP_MES, GFX_FW_TYPE_CP_MES_KIQ, GFX_FW_TYPE_IMU_D, GFX_FW_TYPE_IMU_I,
    GFX_FW_TYPE_MES_KIQ_STACK, GFX_FW_TYPE_MES_STACK, GFX_FW_TYPE_RLC_DRAM_BOOT, GFX_FW_TYPE_RLC_G,
    GFX_FW_TYPE_RLC_IRAM, GFX_FW_TYPE_RLC_RESTORE_LIST_GPM_MEM,
    GFX_FW_TYPE_RLC_RESTORE_LIST_SRM_MEM, GFX_FW_TYPE_RS64_ME, GFX_FW_TYPE_RS64_ME_P0_STACK,
    GFX_FW_TYPE_RS64_MEC, GFX_FW_TYPE_RS64_MEC_P0_STACK, GFX_FW_TYPE_RS64_MEC_P1_STACK,
    GFX_FW_TYPE_RS64_PFP, GFX_FW_TYPE_RS64_PFP_P0_STACK, GFX_FW_TYPE_SDMA_UCODE_TH0,
    GFX_FW_TYPE_SMU, GFX_FW_TYPE_VCN,
};
use super::psp::v14_0::{self as psp14, FwReserveRegion, PspBacking, PspContext};
use super::smu::v14_0_2::{self as smu14, DisplayClock, SmuMetrics, SmuState};
use super::state::{self, QueueState, State};
use super::vbios::{self, Vbios};
use super::vcn::v5_0_0::{Job, MAX_VIDEO_QUEUES, VIDEO_IDLE_MS, Vcn, VcnPowered, Waiting};
use super::vm::{
    AddressSpace, BusCursor, BusRun, Frame, MemType, PagePerms, PasidMap, check_block_span,
    validate_bus_runs,
};

/// Blocks `unmap_and_free` frees per suspend of the queues; a larger free
/// takes several, keeping the stack bounded.
const FREE_BATCH: usize = 128;
/// Driver-chosen host staging buffer size for decompressed firmware blobs.
const FW_STAGING_BYTES: usize = 2 * 1024 * 1024;
/// Driver-chosen conservative top-of-VRAM reservation before PSP reports exact bounds.
const DEFAULT_TOP_RESERVE_BYTES: u64 = 80 * 1024 * 1024;
const ARENA_BLOCKS: u64 = 2;
const ARENA_BYTES: u64 = ARENA_BLOCKS * BLOCK_SIZE;
const ARENA_PAGE_OWN: usize = 0;
const ARENA_PAGE_PSP: usize = ARENA_PAGE_OWN + 4;
const ARENA_PAGE_IH: usize = ARENA_PAGE_PSP + psp14::PAGES;
const ARENA_PAGE_MES_SCHED: usize = ARENA_PAGE_IH + ih7::PAGES;
const ARENA_PAGE_MES_KIQ: usize = ARENA_PAGE_MES_SCHED + PIPE_PAGES;
const ARENA_PAGE_HANDOFF: usize = ARENA_PAGE_MES_KIQ + PIPE_PAGES;
const ARENA_PAGES: usize = ARENA_PAGE_HANDOFF + 1;
const _: () = assert!(ARENA_PAGES <= PAGES_PER_BLOCK);
const HANDOFF_MAGIC: u64 = 0x5354_454c_4841_4e44;
/// Minimum GFX12 firmware versions required for MES user queues (`gfx_v12_0.c:1438-1442`).
const MIN_ME_USERQ_VERSION: u32 = 3090;
const MIN_PFP_USERQ_VERSION: u32 = 3190;
const MIN_MEC_USERQ_VERSION: u32 = 3450;
const MIN_UNI_MES_USERQ_VERSION: u32 = 147;

trait Stage {
    const BLOCKS: usize;
    const NEEDS_RESET: bool;
}

struct Discovery;
impl Stage for Discovery {
    const BLOCKS: usize = 0;
    const NEEDS_RESET: bool = false;
}

struct AlwaysOn;
impl Stage for AlwaysOn {
    const BLOCKS: usize = state::ALWAYS_ON;
    const NEEDS_RESET: bool = true;
}

struct GcPowered;
impl Stage for GcPowered {
    const BLOCKS: usize = state::GC_POWERED;
    const NEEDS_RESET: bool = true;
}

struct MesStarted;
impl Stage for MesStarted {
    const BLOCKS: usize = state::GC_POWERED;
    const NEEDS_RESET: bool = true;
}

struct BringUp<'a, P: Platform, S: Stage> {
    core: &'a mut Core<P>,
    _stage: PhantomData<S>,
}

struct Subsystems<'a> {
    video: &'a mut MaybeUninit<Video>,
    smu: &'a mut MaybeUninit<SmuState>,
    plugs: &'a mut MaybeUninit<Plugs>,
    irq: &'a mut MaybeUninit<IrqHandler>,
    mes: &'a mut MaybeUninit<MesContext>,
}

struct FailedBringUp<'a, P: Platform> {
    core: &'a mut Core<P>,
    blocks: usize,
    needs_reset: bool,
    error: Error,
}

impl<'a, P: Platform, S: Stage> BringUp<'a, P, S> {
    fn advance<Next: Stage>(self) -> BringUp<'a, P, Next> {
        BringUp {
            core: self.core,
            _stage: PhantomData,
        }
    }

    fn fail(self, error: Error) -> FailedBringUp<'a, P> {
        FailedBringUp {
            core: self.core,
            blocks: S::BLOCKS,
            needs_reset: S::NEEDS_RESET,
            error,
        }
    }
}

/// No process's tables map its block: the card writes the fence through
/// the kernel's hub context, so no work of a process can.
#[derive(Debug, Clone, Copy)]
pub struct VideoQueue {
    pub block: VramBlock,
    seq: u64,
    context: MmhubContext,
}

impl VideoQueue {
    pub const fn submitted(&self) -> u64 {
        self.seq
    }

    pub const fn fence_vram(&self) -> VramAt {
        self.block.at(OFF_FENCE)
    }

    pub fn completed<P: Platform>(&self, p: &P) -> u64 {
        p.vram_read64(self.fence_vram())
    }
}

/// A process's queue: a ring of its own on the graphics block, or a turn
/// on the video block's one ring.
pub enum Work {
    Graphics(Ring),
    Video(VideoQueue),
}

impl Work {
    pub const fn block(&self) -> VramBlock {
        match self {
            Self::Graphics(ring) => ring.queue().mem_block,
            Self::Video(queue) => queue.block,
        }
    }

    pub const fn fence_vram(&self) -> VramAt {
        self.block().at(OFF_FENCE)
    }

    pub const fn submitted(&self) -> u64 {
        match self {
            Self::Graphics(ring) => ring.submitted(),
            Self::Video(queue) => queue.submitted(),
        }
    }

    /// As `Ring::completed`.
    pub fn completed<P: Platform>(&self, p: &P) -> u64 {
        p.vram_read64(self.fence_vram())
    }
}

struct Core<P: Platform> {
    platform: P,
    props: DeviceProps,
    gmc: GmcConfig,
    vram: BlockAllocator,
    carver: PageCarver,
    route: Option<Route>,
    scan: Option<Scan>,
    dummy_dma: DmaBuf,
    hdp: Hdp,
    handoff_hash: u64,
    found: Found,
}

/// What bring-up found the card doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Cold,
    Running,
    HandedOff,
}

/// Stop using this pipe before the next modeset or reset. An ended device
/// still flips through it until the reset begins.
#[derive(Clone, Copy, Debug)]
pub struct Pipe {
    lit: Display,
    route: Option<Route>,
    vram: ScanVram,
}

#[derive(Clone, Copy, Debug)]
struct ScanVram {
    bytes: u64,
    hdp: Hdp,
    gmc: GmcConfig,
}

impl ScanVram {
    fn surface_at<P: Platform>(
        &self,
        p: &P,
        [width, height]: [u16; 2],
        scanout: Scanout,
    ) -> Result<u64, Error> {
        let Scanout {
            vram_offset,
            pitch_bytes,
        } = scanout;
        let row = u32::from(width) * dcn4::PIXEL_BYTES;
        if pitch_bytes < row || !pitch_bytes.is_multiple_of(256) {
            return Err(ErrorKind::InvalidArgument
                .at("a pitch the pipe scans", width, pitch_bytes)
                .want(row));
        }
        let bytes = u64::from(pitch_bytes) * u64::from(height);
        self.scanned(p, "a surface in vram", vram_offset, 256, bytes)
    }

    fn scanned<P: Platform>(
        &self,
        p: &P,
        what: &'static str,
        vram_offset: u64,
        align: u64,
        bytes: u64,
    ) -> Result<u64, Error> {
        let end = vram_offset.checked_add(bytes);
        if !vram_offset.is_multiple_of(align) || end.is_none_or(|end| end > self.bytes) {
            return Err(ErrorKind::InvalidArgument.at(what, 0u8, vram_offset));
        }
        self.hdp.flush(p);
        Ok(self.gmc.vram_to_mc(vram_offset))
    }
}

impl Pipe {
    /// Flip at the next vertical blank. Linear surfaces start on a 256-byte
    /// boundary (`amdgpu_display_verify_plane`).
    pub fn flip<P: Platform>(
        &self,
        p: &P,
        ips: &IpTable,
        vram_offset: u64,
        pitch_bytes: u32,
    ) -> Result<(), Error> {
        let lit = self.lit;
        let size = [lit.surface.width, lit.surface.height];
        let scanout = Scanout {
            vram_offset,
            pitch_bytes,
        };
        let mc_addr = self.vram.surface_at(p, size, scanout)?;
        dcn4::flip(p, ips, lit.pipe, mc_addr, pitch_bytes)
    }

    pub fn cursor<P: Platform>(
        &self,
        p: &P,
        ips: &IpTable,
        at: Option<CursorAt>,
    ) -> Result<(), Error> {
        let route = self
            .route
            .ok_or(ErrorKind::Unsupported.at("a display route", 0u8, 0u8))?;
        let Some(CursorAt { vram_offset, x, y }) = at else {
            return dcn4::cursor(p, ips, route, None);
        };
        let side = u64::from(CURSOR_SIDE);
        let mc_addr =
            (self.vram).scanned(p, "a cursor in vram", vram_offset, 4096, side * side * 4)?;
        let active = [self.lit.timing.h.active, self.lit.timing.v.active];
        let shown = dcn4::place(x, y, active).map(|(at, hot)| CursorImage { mc_addr, at, hot });
        dcn4::cursor(p, ips, route, shown)
    }

    pub fn shows<P: Platform>(
        &self,
        p: &P,
        ips: &IpTable,
        vram_offset: u64,
    ) -> Result<bool, Error> {
        dcn4::shows(p, ips, self.lit.pipe, self.vram.gmc.vram_to_mc(vram_offset))
    }
}

/// The PSP retains the firmware across video power cycles.
enum Video {
    Cold(PspContext),
    Loading(Load, psp14::Pending),
    Off(PspContext),
    On(PspContext, Vcn),
    Lost,
}

enum Load {
    Firmware,
    Ram(VcnPowered),
}

pub enum VideoStep<T = ()> {
    Read(VideoFile),
    RetryAt(u64),
    Ready(T),
}

pub struct VideoFile(FwName);

impl VideoFile {
    /// The host frees the staging buffer after `supply_video_fw`.
    pub fn read(self, p: &mut impl Platform) -> Result<(ScratchBuf, usize), Error> {
        let mut staging = p.scratch_alloc(FW_STAGING_BYTES)?;
        match load_fw_into(p, &mut staging, self.0.as_str()) {
            Ok(len) => Ok((staging, len)),
            Err(e) => {
                p.scratch_free(staging);
                Err(e)
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Revoke {
    va: u64,
    left: u32,
}

impl Revoke {
    fn batch(self) -> usize {
        (self.left as usize).min(FREE_BATCH)
    }
}

#[derive(Clone, Copy)]
enum After {
    Publish,
    Clear(Revoke),
    Resume(Revoke),
    Release(Revoke),
}

struct Change {
    pasid: u16,
    after: After,
}

/// Live control-half GPU device state.
///
/// Constructed in place in caller storage by `Device::bring_up_in_place` (or
/// `Device::bring_up`) and torn down in place by `Device::shutdown_in_place`
/// (or `Device::shutdown`) so the several-KiB device never moves on the stack.
pub struct Device<P: Platform> {
    core: Core<P>,
    video: Video,
    smu: SmuState,
    plugs: Plugs,
    irq: IrqHandler,
    mes: MesContext,
    change: Option<Change>,
    retired: List<Page, FREE_BATCH>,
    micro: Option<Micro>,
    video_jobs: Waiting,
    video_queues: u32,
    video_idle: Stood,
    /// The display's sink as last read (`sink`).
    sink: Option<Caps>,
    pasids: PasidMap,
}

struct FwName(List<u8, 48>);

impl FwName {
    fn format(prefix: &str, v: IpVersion, suffix: Option<&str>) -> Result<Self, Error> {
        let mut out = Self(List::new(0));
        let res = match suffix {
            Some(s) => write!(
                out,
                "{prefix}_{}_{}_{}_{s}.bin",
                v.major, v.minor, v.revision
            ),
            None => write!(out, "{prefix}_{}_{}_{}.bin", v.major, v.minor, v.revision),
        };
        res.map_err(|_| {
            ErrorKind::InvalidArgument.at("firmware name length", 0u8, out.0.as_slice().len())
        })?;
        Ok(out)
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(self.0.as_slice()).unwrap_or("")
    }
}

impl Write for FwName {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.0.extend(s.as_bytes()) {
            Ok(())
        } else {
            Err(fmt::Error)
        }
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

impl FwStep {
    fn name(&self, ips: &IpTable) -> Result<Option<FwName>, Error> {
        match ips.version(self.hw_id, 0) {
            Some(ver) => FwName::format(self.prefix, ver, self.suffix).map(Some),
            None if self.optional_ip => Ok(None),
            None => {
                Err(ErrorKind::UnsupportedHardware.at("ip block in discovery", self.hw_id, 0u8))
            }
        }
    }
}

fn sos_name(ips: &IpTable) -> Result<FwName, Error> {
    let mp0_ver = ips
        .version(MP0_HWID, 0)
        .ok_or(ErrorKind::UnsupportedHardware.at("ip block in discovery", MP0_HWID, 0u8))?;
    FwName::format("psp", mp0_ver, Some("sos"))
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorAt {
    pub vram_offset: u64,
    pub x: i32,
    pub y: i32,
}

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
    /// On `Err`, the card is left as power-on does, dma is freed, `platform` is
    /// dropped, and `slot` must be treated as uninitialized.
    #[inline(never)]
    pub fn bring_up_in_place(slot: &mut MaybeUninit<Self>, platform: P) -> Result<(), Error> {
        let ptr = slot.as_mut_ptr();
        // SAFETY: initialize `(*ptr).core` in place before forming `&mut Core<P>`;
        // plain numeric/array fields (`props`, `gmc`, `hdp`, `vram`, `carver`,
        // `video_jobs`) are zero-valid and typed fields are written explicitly.
        unsafe {
            core::ptr::write_bytes(ptr, 0, 1);
            let core_ptr = &raw mut (*ptr).core;
            (&raw mut (*core_ptr).platform).write(platform);
            (&raw mut (*core_ptr).props.gc.wave_size).write(32);
            (&raw mut (*core_ptr).props.gc.lds_size_per_cu_bytes).write(65536);
            (&raw mut (*core_ptr).props.gc.max_waves_per_simd).write(16);
            (&raw mut (*core_ptr).props.gc.num_simds_per_cu).write(2);
            (&raw mut (*core_ptr).route).write(None);
            (&raw mut (*core_ptr).scan).write(None);
            (&raw mut (*core_ptr).dummy_dma).write(DmaBuf::empty());
            (&raw mut (*core_ptr).found).write(Found::Cold);
        }
        // SAFETY: every field of `(*ptr).core` is initialized, and the five
        // subsystem slots are disjoint `MaybeUninit`-compatible fields of `*ptr`.
        let (core, subs) = unsafe {
            (
                &mut (*ptr).core,
                Subsystems {
                    video: &mut *(&raw mut (*ptr).video).cast::<MaybeUninit<Video>>(),
                    smu: &mut *(&raw mut (*ptr).smu).cast::<MaybeUninit<SmuState>>(),
                    plugs: &mut *(&raw mut (*ptr).plugs).cast::<MaybeUninit<Plugs>>(),
                    irq: &mut *(&raw mut (*ptr).irq).cast::<MaybeUninit<IrqHandler>>(),
                    mes: &mut *(&raw mut (*ptr).mes).cast::<MaybeUninit<MesContext>>(),
                },
            )
        };
        let up = BringUp::<'_, P, Discovery> {
            core,
            _stage: PhantomData,
        };
        if let Err(failed) = up.run(subs) {
            let state = failed.core.state_over(Some(failed.error), failed.blocks);
            failed
                .core
                .log_state(format_args!("bring-up failed: {}", failed.error), &state);
            if let Err(t) = failed.core.shutdown_core(failed.needs_reset) {
                failed.core.platform.log(
                    LogLevel::Error,
                    format_args!("shutdown after the failed bring-up: {t}"),
                );
            }
            // SAFETY: only `(*ptr).core` is initialized on `Err`; none of the
            // subsystem types have `Drop`, and caller treats `slot` as uninit.
            unsafe { core::ptr::drop_in_place(&raw mut (*ptr).core) };
            return Err(failed.error);
        }
        // SAFETY: `BringUp::run` initialized `video`, `smu`, `plugs`, `irq`, and `mes`
        // on `Ok`; writing the remaining empty fields completes `*ptr`.
        unsafe {
            (&raw mut (*ptr).micro).write(None);
            (&raw mut (*ptr).video_queues).write(0);
            (&raw mut (*ptr).video_idle).write(Stood::UNSEEN);
            (&raw mut (*ptr).change).write(None);
            (&raw mut (*ptr).retired).write(List::new(Page::holding(0)));
            (&raw mut (*ptr).sink).write(None);
            (&raw mut (*ptr).pasids).write(PasidMap::new());
        }
        Ok(())
    }

    pub fn props(&self) -> &DeviceProps {
        &self.core.props
    }

    pub fn platform(&self) -> &P {
        &self.core.platform
    }

    pub fn platform_mut(&mut self) -> &mut P {
        &mut self.core.platform
    }

    pub fn free_vram_bytes(&self) -> u64 {
        self.core.vram.free_bytes()
    }

    pub fn found(&self) -> Found {
        self.core.found
    }

    /// Flush the HDP write buffer so CPU writes to VRAM are visible to the GPU.
    pub fn flush_hdp(&self) {
        self.core.hdp.flush(&self.core.platform);
    }

    pub fn pipe(&self) -> Result<Pipe, Error> {
        self.live()?;
        Ok(Pipe {
            lit: self.lit()?,
            route: self.core.route,
            vram: self.scan_vram(),
        })
    }

    fn scan_vram(&self) -> ScanVram {
        ScanVram {
            bytes: self.core.props.vram_size_bytes,
            hdp: self.core.hdp,
            gmc: self.core.gmc,
        }
    }

    pub fn flip(&mut self, vram_offset: u64, pitch_bytes: u32) -> Result<(), Error> {
        (self.pipe()?).flip(
            &self.core.platform,
            &self.core.props.ips,
            vram_offset,
            pitch_bytes,
        )
    }

    pub fn cursor(&mut self, at: Option<CursorAt>) -> Result<(), Error> {
        (self.pipe()?).cursor(&self.core.platform, &self.core.props.ips, at)
    }

    pub fn shows(&self, vram_offset: u64) -> Result<bool, Error> {
        (self.pipe()?).shows(&self.core.platform, &self.core.props.ips, vram_offset)
    }

    /// The sink's edid. A probe begins here, so the sink is read anew after.
    pub fn edid(&mut self, into: &mut [u8]) -> Result<usize, Error> {
        self.live()?;
        let connector = self.display_connector()?;
        self.sink = None;
        edid::read(&mut self.aux(connector)?, into)
    }

    pub fn takes(&mut self, mode: &Mode) -> Result<(), Error> {
        self.live()?;
        let caps = self.sink()?;
        self.links_for(mode, caps, None).map(|_| ())
    }

    /// The display's sink. Its caps change only with a plug or a pulse, and
    /// each is followed by a probe or a settle, which forget it.
    fn sink(&mut self) -> Result<Caps, Error> {
        if let Some(caps) = self.sink {
            return Ok(caps);
        }
        let connector = self.display_connector()?;
        let caps = Caps::read(&mut self.aux(connector)?)?;
        self.sink = Some(caps);
        Ok(caps)
    }

    /// The link the display stands on, if the sink holds one.
    fn standing(&mut self) -> Result<Option<Link>, Error> {
        let connector = self.display_connector()?;
        if !self.phy_stands(connector)? {
            return Ok(None);
        }
        Ok(Link::read(&mut self.aux(connector)?).ok())
    }

    fn links_for(
        &self,
        mode: &Mode,
        caps: Caps,
        standing: Option<Link>,
    ) -> Result<List<Link, { train::TRIES }>, Error> {
        let route = self.core.route()?;
        let connector = self.core.connector(self.display_connector()?)?;
        let t = mode.timing;
        dcn4::validate_timing(route, mode)?;
        let bits = dcn4::PIXEL_BITS;
        let source = Link {
            lane_mbps: connector.max_mhz.min(8100),
            lanes: 4,
        };
        let links = train::tries(&caps, source, standing, t.pixel_clock_hz, bits);
        if links.as_slice().is_empty() {
            return Err(ErrorKind::InvalidArgument
                .at("a pixel rate the link carries", t.pixel_clock_hz, bits)
                .want(caps.lane_mbps.saturating_mul(caps.lanes.into())));
        }
        Ok(links)
    }

    fn settle_pipe(
        &mut self,
        connector: Connector,
        route: Route,
        target: Option<(&Target, Scanout)>,
    ) -> Result<(), Error> {
        // A picture scaled from another surface, as the firmware may leave,
        // is blanked, for the planner to show the one asked for.
        let (p, ips) = (&self.core.platform, &self.core.props.ips);
        if target.is_some()
            && dcn4::timing_mode(p, ips, route)?.is_some()
            && dcn4::picture(p, ips, route)? == Picture::Live
            && !dcn4::unscaled(p, ips, route)?
        {
            dcn4::blank_picture(p, ips, route)?;
        }
        let mut pipe = DisplayPipe {
            dev: self,
            connector,
            route,
            surface: target.map(|(_, scanout)| scanout),
        };
        wire::settle(&mut pipe, target.map(|(target, _)| target))?;
        // A picture already shown is of another surface.
        match target {
            Some((_, s)) => dcn4::flip(
                &self.core.platform,
                &self.core.props.ips,
                route.pipe(),
                self.core.gmc.vram_to_mc(s.vram_offset),
                s.pitch_bytes,
            ),
            None => Ok(()),
        }
    }

    /// Walk the display to `shown`'s mode, showing its surface, or dark when
    /// there is none or no monitor to show it on.
    pub fn settle_display(&mut self, shown: Option<(&Mode, Scanout)>) -> Result<bool, Error> {
        self.live()?;
        let route = self.core.route()?;
        let connector = self.core.connector(self.display_connector()?)?;
        let plugged = dcn4::plugged(&self.core.platform, &self.core.props.ips, &connector)?;
        let Some((mode, scanout)) = shown.filter(|_| plugged) else {
            self.settle_pipe(connector, route, None)?;
            self.core.refresh_display();
            return Ok(false);
        };
        self.sink = None;
        let caps = self.sink()?;
        let standing = self.standing()?;
        let links = self.links_for(mode, caps, standing)?;
        let t = mode.timing;
        (self.scan_vram()).surface_at(&self.core.platform, [t.h.active, t.v.active], scanout)?;

        let was = if self.core.props.display.lit {
            dcn4::display_clock_mhz(self.core.props.display.timing.pixel_clock_hz)
        } else {
            0
        };
        let will = dcn4::display_clock_mhz(mode.timing.pixel_clock_hz);
        if will > was {
            self.display_clocks(will)?;
        }

        let mut refused = None;
        for &link in links.as_slice() {
            let target = Target {
                link,
                caps,
                mode: *mode,
            };
            match self.settle_pipe(connector, route, Some((&target, scanout))) {
                Ok(()) => {
                    self.core.refresh_display();
                    if will < was {
                        self.display_clocks(will)?;
                    }
                    return Ok(true);
                }
                Err(err) => {
                    refused.get_or_insert(err);
                    if err.kind != ErrorKind::LinkFailed {
                        break;
                    }
                }
            }
        }
        if let Err(err) = self.settle_pipe(connector, route, None) {
            self.core.platform.log(
                LogLevel::Warn,
                format_args!("display dark after link failure: {err}"),
            );
        }
        self.core.refresh_display();
        refused.map_or(Ok(false), Err)
    }

    pub fn display_connector(&self) -> Result<usize, Error> {
        self.core.display_connector()
    }

    fn display_clocks(&self, mhz: u16) -> Result<(), Error> {
        for clock in [DisplayClock::Disp, DisplayClock::Dpp] {
            let runs = block(
                &self.core.platform,
                smu14::display_clock_at_least(
                    &self.core.platform,
                    &self.core.props.ips,
                    clock,
                    mhz,
                ),
            )?;
            let name = match clock {
                DisplayClock::Disp => "display",
                DisplayClock::Dpp => "pipe",
            };
            self.core.platform.log(
                LogLevel::Info,
                format_args!("{name} clock at least {mhz} MHz, now {}", u64::from(runs)),
            );
        }
        Ok(())
    }

    fn lit(&self) -> Result<Display, Error> {
        let lit = self.core.props.display;
        if !lit.lit {
            return Err(ErrorKind::Unsupported.at("a lit pipe", 0u8, 0u8));
        }
        Ok(lit)
    }

    /// Hand `ibs` to `ring`'s queue (`Ring::submit`).
    pub fn submit(&self, ring: &mut Ring, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        ring.submit(&self.core.platform, self.core.hdp, ibs)
    }

    /// Tell the core `elapsed_ms` passed since `ring` was last watched:
    /// whether work is still outstanding on it. A queue whose fence stands
    /// still with work behind it for `HANG_MS` has hung: the scheduler takes
    /// it off the card, the other queues left running, and it is handed
    /// nothing more, so all that is left to do with it is destroy it. A
    /// scheduler that does not take it ends the device.
    pub fn watch(&mut self, ring: &mut Ring, elapsed_ms: u32) -> Result<bool, Error> {
        self.live()?;
        if self.change.is_some() {
            return Ok(true);
        }
        let hung = match ring.watch(&self.core.platform, elapsed_ms) {
            Err(e) if e.kind == ErrorKind::QueueTimeout => e,
            watched => return watched,
        };
        let doorbell = ring.queue().doorbell_dword();
        block(
            &self.core.platform,
            self.mes
                .reset_gfx_queue(&self.core.platform, &self.core.gmc, doorbell),
        )?;
        Err(hung)
    }

    pub fn read_metrics(&mut self) -> Result<SmuMetrics, Error> {
        block(
            &self.core.platform,
            self.smu
                .read_metrics(&self.core.platform, &self.core.props.ips),
        )
    }

    pub fn ensure_video(&mut self) -> Result<VideoStep, Error> {
        self.live()?;
        loop {
            let (p, ips) = (&self.core.platform, &self.core.props.ips);
            match core::mem::replace(&mut self.video, Video::Lost) {
                Video::Cold(psp) => {
                    self.video = Video::Cold(psp);
                    let version =
                        ips.version(UVD_HWID, 0)
                            .ok_or(ErrorKind::UnsupportedHardware.at(
                                "ip block in discovery",
                                UVD_HWID,
                                0u8,
                            ))?;
                    return Ok(VideoStep::Read(VideoFile(FwName::format(
                        "vcn", version, None,
                    )?)));
                }
                Video::Off(psp) => self.power_video(psp)?,
                Video::Loading(load, cmd) => {
                    let (psp, status) = match cmd.try_complete(p) {
                        Err(e) => return Err(self.end(e)),
                        Ok(psp14::Completion::RetryAt(at, cmd)) => {
                            self.video = Video::Loading(load, cmd);
                            return Ok(VideoStep::RetryAt(at));
                        }
                        Ok(psp14::Completion::Done(psp, status)) => (psp, status),
                    };
                    match load {
                        Load::Firmware => {
                            if let Err(e) = status {
                                self.video = Video::Cold(psp);
                                return Err(e);
                            }
                            self.video = Video::Off(psp);
                        }
                        Load::Ram(powered) => {
                            if let Err(e) = status {
                                return Err(self.rollback_video(psp, powered, e));
                            }
                            match powered.start_ring(p, ips, &self.core.gmc) {
                                Ok(vcn) => {
                                    self.video = Video::On(psp, vcn);
                                    self.video_idle = Stood::UNSEEN;
                                }
                                Err((powered, e)) => {
                                    return Err(self.rollback_video(psp, powered, e));
                                }
                            }
                        }
                    }
                }
                on @ Video::On(..) => {
                    self.video = on;
                    return Ok(VideoStep::Ready(()));
                }
                Video::Lost => return Err(self.end(ErrorKind::Lost.at("video block", 0u8, 0u8))),
            }
        }
    }

    fn power_video(&mut self, psp: PspContext) -> Result<(), Error> {
        let block = match self.core.vram.alloc_block() {
            Ok(block) => block,
            Err(e) => {
                self.video = Video::Off(psp);
                return Err(e);
            }
        };
        let (p, ips) = (&self.core.platform, &self.core.props.ips);
        let up = VcnPowered::power_up(p, ips, &mut self.smu, block);
        let powered = match super::platform::block(p, up) {
            Ok(powered) => powered,
            Err((powered, e)) => return Err(self.rollback_video(psp, powered, e)),
        };
        match powered.load_ram(
            p,
            ips,
            &self.core.gmc,
            psp,
            self.core.props.gc.gb_addr_config,
        ) {
            Ok(cmd) => self.video = Video::Loading(Load::Ram(powered), cmd),
            Err((psp, e)) => return Err(self.rollback_video(psp, powered, e)),
        }
        Ok(())
    }

    fn rollback_video(&mut self, psp: PspContext, powered: VcnPowered, e: Error) -> Error {
        let res = block(
            &self.core.platform,
            powered.power_down(&self.core.platform, &self.core.props.ips, &mut self.smu),
        );
        if let Err(stop) = self.finish_video_stop(res) {
            return stop;
        }
        self.video = Video::Off(psp);
        e
    }

    pub fn supply_video_fw(&mut self, staging: &mut ScratchBuf, len: usize) -> Result<(), Error> {
        self.live()?;
        let blob = staging.as_mut_slice(len)?;
        let firmware = CommonHeader::parse(blob)?.payload(blob)?;
        match core::mem::replace(&mut self.video, Video::Lost) {
            Video::Cold(psp) => match psp.issue_ip_fw(
                &self.core.platform,
                &self.core.props.ips,
                &self.core.gmc,
                GFX_FW_TYPE_VCN,
                firmware,
            ) {
                Ok(cmd) => self.video = Video::Loading(Load::Firmware, cmd),
                Err((psp, e)) => {
                    self.video = Video::Cold(psp);
                    return Err(e);
                }
            },
            other => self.video = other,
        }
        Ok(())
    }

    fn stop_video(&mut self) -> Result<(), Error> {
        match core::mem::replace(&mut self.video, Video::Lost) {
            Video::On(psp, vcn) => {
                let res = block(
                    &self.core.platform,
                    vcn.stop(&self.core.platform, &self.core.props.ips, &mut self.smu),
                );
                self.finish_video_stop(res)?;
                self.video = Video::Off(psp);
            }
            idle @ (Video::Cold(_) | Video::Off(_)) => self.video = idle,
            _ => return Err(self.end(ErrorKind::Lost.at("video start unfinished", 0u8, 0u8))),
        }
        Ok(())
    }

    /// On failure the block is kept: the video block may still write to it
    /// until the reset frees it.
    fn finish_video_stop(&mut self, res: Result<VramBlock, Error>) -> Result<(), Error> {
        match res {
            Ok(block) => {
                self.core.vram.free_block(block);
                Ok(())
            }
            Err(e) => Err(self.end(e)),
        }
    }

    pub fn start_micro(&mut self) -> Result<(), Error> {
        self.live()?;
        if self.micro.is_some() {
            return Ok(());
        }
        // The display controller boots through the PSP too.
        while matches!(self.video, Video::Loading(..)) {
            if let VideoStep::RetryAt(at) = self.ensure_video()? {
                pause_until(&self.core.platform, at);
            }
        }
        let (Video::Cold(psp) | Video::Off(psp) | Video::On(psp, _)) = &mut self.video else {
            return Err(ErrorKind::Lost.at("idle psp", 0u8, 0u8));
        };
        let ips = &self.core.props.ips;
        let block = self.core.vram.alloc_block()?;
        let staging = self.core.platform.scratch_alloc(FW_STAGING_BYTES);
        let started = staging.and_then(|mut staging| {
            let name = micro::FIRMWARE;
            let started = load_fw_into(&self.core.platform, &mut staging, name).and_then(|len| {
                let whole = staging.as_mut_slice(FW_STAGING_BYTES)?;
                let (blob, rest) = whole.split_at_mut_checked(len).ok_or(
                    ErrorKind::InvalidArgument
                        .at("microcontroller firmware length", 0u8, len)
                        .want(FW_STAGING_BYTES),
                )?;
                let vbios = Vbios::read(&self.core.platform, ips, rest)?.image()?;
                let image = MicroImage::parse(blob)?;
                Micro::start(
                    &self.core.platform,
                    ips,
                    &self.core.gmc,
                    psp,
                    block,
                    &image,
                    vbios,
                )
            });
            self.core.platform.scratch_free(staging);
            started
        });
        match started {
            Ok(micro) => self.micro = Some(micro),
            Err(e) => return self.halt_micro(block).and(Err(e)),
        }
        Ok(())
    }

    pub fn stop_micro(&mut self) -> Result<(), Error> {
        match self.micro.take() {
            Some(micro) => self.halt_micro(micro.block()),
            None => Ok(()),
        }
    }

    /// On failure the block is kept: the microcontroller may still write it.
    fn halt_micro(&mut self, block: VramBlock) -> Result<(), Error> {
        Micro::stop(&self.core.platform, &self.core.props.ips)?;
        self.core.vram.free_block(block);
        Ok(())
    }

    pub fn probe_micro(&mut self) -> Result<Probe, Error> {
        self.live()?;
        let micro = require_micro(&mut self.micro)?;
        micro.probe(&self.core.platform, &self.core.props.ips)
    }

    pub fn create_video_queue(&mut self, space: &mut AddressSpace) -> Result<VideoQueue, Error> {
        self.live()?;
        let block = self.core.vram.alloc_block()?;
        self.create_video_queue_with_block(space, block)
            .inspect_err(|_| self.core.vram.free_block(block))
    }

    pub fn create_video_queue_with_block(
        &mut self,
        space: &mut AddressSpace,
        block: VramBlock,
    ) -> Result<VideoQueue, Error> {
        loop {
            match self.try_create_video_queue_with_block(space, block)? {
                VideoStep::Ready(queue) => return Ok(queue),
                VideoStep::RetryAt(at) => pause_until(&self.core.platform, at),
                VideoStep::Read(file) => {
                    let (mut staging, len) = file.read(&mut self.core.platform)?;
                    let r = self.supply_video_fw(&mut staging, len);
                    self.core.platform.scratch_free(staging);
                    r?;
                }
            }
        }
    }

    pub fn try_create_video_queue_with_block(
        &mut self,
        space: &mut AddressSpace,
        block: VramBlock,
    ) -> Result<VideoStep<VideoQueue>, Error> {
        match self.ensure_video()? {
            VideoStep::Read(file) => return Ok(VideoStep::Read(file)),
            VideoStep::RetryAt(at) => return Ok(VideoStep::RetryAt(at)),
            VideoStep::Ready(()) => {}
        }
        if self.video_queues >= MAX_VIDEO_QUEUES {
            return Err(ErrorKind::QueueFull
                .at("video queues on the card", 0u8, self.video_queues)
                .want(MAX_VIDEO_QUEUES));
        }
        let Video::On(_, vcn) = &mut self.video else {
            return Err(ErrorKind::InvalidArgument.at("video block live", 0u8, 0u8));
        };
        let held = match space.video_context() {
            Some(context) => Ok(context),
            None => super::platform::block(
                &self.core.platform,
                vcn.hold(
                    &self.core.platform,
                    &self.core.props.ips,
                    space.root_pd_addr(),
                ),
            ),
        };
        let context = match held {
            Ok(context) => context,
            Err(e) => {
                if self.video_queues == 0 {
                    self.stop_video()?;
                }
                return Err(e);
            }
        };
        self.video_queues = self.video_queues.saturating_add(1);
        self.core
            .platform
            .vram_zero(block.at(OFF_FENCE), PAGE_SIZE as usize);
        self.core.hdp.flush(&self.core.platform);
        space.note_video_queue_added(context);
        Ok(VideoStep::Ready(VideoQueue {
            block,
            seq: 0,
            context,
        }))
    }

    pub fn submit_video(
        &mut self,
        queue: &mut VideoQueue,
        ibs: &[IndirectBuffer],
    ) -> Result<u64, Error> {
        self.live()?;
        let job = Job::new(queue.context, ibs, queue.block, queue.seq.wrapping_add(1))?;
        if !matches!(self.video, Video::On(..)) {
            return Err(ErrorKind::InvalidArgument.at("video block live", 0u8, 0u8));
        }
        self.video_jobs.push(job)?;
        self.pump_video()?;
        queue.seq = job.seq;
        Ok(job.seq)
    }

    pub fn submit_work(&mut self, work: &mut Work, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        match work {
            Work::Graphics(ring) => self.submit(ring, ibs),
            Work::Video(queue) => self.submit_video(queue, ibs),
        }
    }

    pub fn destroy_work(&mut self, work: Work, space: &mut AddressSpace) -> Result<(), Error> {
        match work {
            Work::Graphics(ring) => self.destroy_gfx_queue(ring.into_queue(), space),
            Work::Video(queue) => self.destroy_video_queue(queue, space),
        }
    }

    pub fn pump_video(&mut self) -> Result<bool, Error> {
        self.live()?;
        let Video::On(_, vcn) = &mut self.video else {
            return Ok(false);
        };
        let (p, ips) = (&self.core.platform, &self.core.props.ips);
        block(p, vcn.pump(p, ips, &self.core.gmc, &mut self.video_jobs)).map_err(|e| self.end(e))
    }

    /// Keep watching while this returns true, even after the last queue closes.
    pub fn watch_video(&mut self, elapsed_ms: u32) -> Result<bool, Error> {
        self.live()?;
        if matches!(self.video, Video::Loading(..)) {
            self.ensure_video()?;
            return Ok(true);
        }
        if matches!(self.video, Video::On(..)) && self.video_queues == 0 {
            if self.video_idle.watched((), elapsed_ms) < VIDEO_IDLE_MS {
                return Ok(true);
            }
            self.stop_video()?;
        }
        let Video::On(_, vcn) = &mut self.video else {
            return Ok(false);
        };
        let (p, ips) = (&self.core.platform, &self.core.props.ips);
        block(
            p,
            vcn.watch(p, ips, &self.core.gmc, &mut self.video_jobs, elapsed_ms),
        )
        .map_err(|e| self.end(e))
    }

    /// Wait for the video ring's job, which may be reading through any
    /// space's tables. A ring that does not finish has hung, which ends the
    /// device.
    pub fn settle_video(&mut self) -> Result<(), Error> {
        let Video::On(_, vcn) = &self.video else {
            return Ok(());
        };
        block(
            &self.core.platform,
            vcn.drain(&self.core.platform, &self.core.props.ips),
        )
        .map_err(|e| self.end(e))
    }

    pub fn destroy_video_queue(
        &mut self,
        queue: VideoQueue,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        let block = self.destroy_video_queue_unmapped(queue, space)?;
        self.core.vram.free_block(block);
        Ok(())
    }

    pub fn destroy_video_queue_unmapped(
        &mut self,
        queue: VideoQueue,
        space: &mut AddressSpace,
    ) -> Result<VramBlock, Error> {
        self.video_jobs.forget(queue.block);
        if !self.ended() {
            self.settle_video()?;
        }
        if space.is_last_video_queue()
            && let Some(context) = space.video_context()
            && !self.ended()
            && matches!(self.video, Video::On(..))
        {
            block(
                &self.core.platform,
                gmc12::flush_mmhub_tlb(&self.core.platform, &self.core.props.ips, context.mask()),
            )
            .map_err(|e| self.end(e))?;
        }
        if let Some(context) = space.note_video_queue_removed()
            && let Video::On(_, vcn) = &mut self.video
        {
            vcn.release(context);
        }
        self.video_queues = self.video_queues.saturating_sub(1);
        self.video_idle = Stood::UNSEEN;
        Ok(queue.block)
    }

    pub fn irq_handler(&self) -> IrqHandler {
        self.irq
    }

    pub fn plugged(&self, index: usize) -> Result<bool, Error> {
        let connector = self.core.connector(index)?;
        dcn4::plugged(&self.core.platform, &self.core.props.ips, &connector)
    }

    pub fn aux(&mut self, index: usize) -> Result<impl Channel + '_, Error> {
        self.core.aux(index)
    }

    pub fn phy_stands(&self, index: usize) -> Result<bool, Error> {
        let connector = self.core.connector(index)?;
        Ok(link::lanes(&self.core.platform, &self.core.props.ips, &connector)?.is_some())
    }

    pub fn train_link(&mut self, index: usize, caps: &Caps, link: Link) -> Result<Drive, Error> {
        self.live()?;
        let connector = self.core.connector(index)?;
        let micro = require_micro(&mut self.micro)?;
        let mut aux = Aux::open(&self.core.platform, &self.core.props.ips, &connector)?;
        link::enable(
            &self.core.platform,
            &self.core.props.ips,
            micro,
            &connector,
            link,
        )?;
        caps::power_up(&mut aux)?;
        link::train(
            &self.core.platform,
            &self.core.props.ips,
            micro,
            &connector,
            &mut aux,
            caps,
            link,
        )
    }

    pub fn link_holds(&mut self, index: usize, link: Link) -> Result<bool, Error> {
        self.live()?;
        let connector = self.core.connector(index)?;
        if link::lanes(&self.core.platform, &self.core.props.ips, &connector)?.is_none() {
            return Ok(false);
        }
        let mut aux = Aux::open(&self.core.platform, &self.core.props.ips, &connector)?;
        train::holds(&mut aux, link)
    }

    pub fn drop_link(&mut self, index: usize) -> Result<(), Error> {
        self.live()?;
        let connector = self.core.connector(index)?;
        let sleep = if dcn4::plugged(&self.core.platform, &self.core.props.ips, &connector)? {
            Aux::open(&self.core.platform, &self.core.props.ips, &connector)
                .and_then(|mut aux| caps::power_down(&mut aux))
        } else {
            Ok(())
        };
        let micro = require_micro(&mut self.micro)?;
        let off = link::disable(&self.core.platform, &self.core.props.ips, micro, &connector);
        off.and(sleep)
    }

    pub fn scan(&self) -> Option<Scan> {
        self.core.scan
    }

    pub fn plugs(&self) -> Plugs {
        self.plugs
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
        self.live()?;
        let pasid = self.pasids.alloc()?;
        AddressSpace::init_in_place(
            slot,
            &self.core.platform,
            &self.core.gmc,
            &mut self.core.vram,
            &mut self.core.carver,
            pasid,
        )
        .inspect_err(|_| self.pasids.free(pasid))
    }

    /// Whether the device has ended: the scheduler refused a command or
    /// never answered one, a queue hung (`watch`), or the core found the
    /// card's memory or its own books not as it left them. What the gpu can
    /// still reach is then unknown, so nothing is ever handed out again:
    /// every call that would hand something out, or ask the card for
    /// anything, is refused until the host resets the card. What is given
    /// back to an ended device is simply never reused.
    pub fn ended(&self) -> bool {
        self.mes.ended()
    }

    pub fn cause(&self) -> Option<Error> {
        self.mes.cause()
    }

    /// Reading moves the command processor's packet logs on, so a host reads
    /// it where it would show it, not to look.
    pub fn state(&self) -> State {
        let blocks = if matches!(self.video, Video::On(..) | Video::Loading(Load::Ram(_), _)) {
            state::VCN_POWERED
        } else {
            state::GC_POWERED
        };
        self.core.state_over(self.cause(), blocks)
    }

    pub fn queue_state(&self, space: &AddressSpace, work: &Work) -> QueueState {
        QueueState {
            pasid: space.pasid,
            video: matches!(work, Work::Video(_)),
            submitted: work.submitted(),
            done: work.completed(&self.core.platform),
            stood_ms: match work {
                Work::Graphics(ring) => ring.stood_ms(),
                Work::Video(_) => None,
            },
        }
    }

    pub fn log_state(&self, heading: fmt::Arguments<'_>, state: &State) {
        self.core.log_state(heading, state);
    }

    fn live(&self) -> Result<(), Error> {
        if self.ended() {
            return Err(ErrorKind::Lost.at("card, which ended earlier", 0u8, 0u8));
        }
        Ok(())
    }

    /// End the device over `e`, which is what the caller then returns.
    fn end(&mut self, e: Error) -> Error {
        self.mes.end(e);
        e
    }

    /// What a queue is made and unmade with, of a device that has not ended.
    fn queue_ctx(&mut self) -> Result<QueueCtx<'_, P>, Error> {
        self.scheduler_idle()?;
        Ok(QueueCtx {
            p: &self.core.platform,
            gmc: &self.core.gmc,
            vram: &mut self.core.vram,
            carver: &mut self.core.carver,
            mes: &mut self.mes,
        })
    }

    /// Allocate `count` 2 MiB blocks, wherever they are free or adjacent in
    /// vram when `contiguous`, and map them in order at one new va in
    /// `space`. The page tables are the record of which blocks they are
    /// (`AddressSpace::mapped_block`).
    ///
    /// Everything that can be refused is asked first, and a refusal leaves
    /// nothing behind but tables that hold nothing. Past that the call
    /// fails only as the device ends.
    pub fn alloc_and_map(
        &mut self,
        space: &mut AddressSpace,
        count: u32,
        contiguous: bool,
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.scheduler_idle()?;
        let va = space.reserve_va(count as usize)?;
        let run = match self.reserve_blocks(space, va, count, contiguous) {
            Ok(run) => run,
            Err(e) => {
                space.release_va(va, count as usize);
                return Err(e);
            }
        };
        for i in 0..count {
            // The free count said these were to be had.
            let block = match run {
                Some(first) => VramBlock(first.0 + i),
                None => self.core.vram.alloc_block().map_err(|e| self.end(e))?,
            };
            space
                .map_block(
                    &self.core.platform,
                    va + i as u64 * BLOCK_SIZE,
                    block,
                    mtype,
                )
                .map_err(|e| self.end(e))?;
        }
        self.show_mappings(space)?;
        self.finish_vm(space)?;
        Ok(va)
    }

    /// The last of a mapping that can be refused: the tables that lead to
    /// it, and the blocks, taken now if they must be adjacent and counted
    /// if not.
    fn reserve_blocks(
        &mut self,
        space: &mut AddressSpace,
        va: u64,
        count: u32,
        contiguous: bool,
    ) -> Result<Option<VramBlock>, Error> {
        space.ensure_tables(
            &self.core.platform,
            &mut self.core.vram,
            &mut self.core.carver,
            va,
            count as usize,
        )?;
        if contiguous {
            return self.core.vram.alloc_contiguous(count).map(Some);
        }
        if count > self.core.vram.free_blocks() {
            return Err(ErrorKind::OutOfVram
                .at("free vram blocks", 0u8, self.core.vram.free_blocks())
                .want(count));
        }
        Ok(None)
    }

    /// Let the gpu see the entries just written for `space`.
    fn show_mappings(&mut self, space: &AddressSpace) -> Result<(), Error> {
        self.core.hdp.flush(&self.core.platform);
        self.mes
            .begin_invalidate(&self.core.platform, &self.core.gmc, space.pasid)?;
        self.change = Some(Change {
            pasid: space.pasid,
            after: After::Publish,
        });
        Ok(())
    }

    /// Unmap and free `count` blocks mapped from `va`, which the page tables
    /// name. If the unmap fails the device has ended and the blocks are not
    /// freed, so the gpu can never reach a block handed out again.
    pub fn unmap_and_free(
        &mut self,
        space: &mut AddressSpace,
        va: u64,
        count: u32,
    ) -> Result<(), Error> {
        self.live()?;
        let mut done = 0;
        while done < count {
            let batch = (count - done).min(FREE_BATCH as u32);
            let from = va + done as u64 * BLOCK_SIZE;
            // The blocks are read from the page tables before the entries go.
            let mut blocks = [VramBlock(0); FREE_BATCH];
            for (i, slot) in blocks.iter_mut().take(batch as usize).enumerate() {
                let at = from + i as u64 * BLOCK_SIZE;
                *slot = space
                    .mapped_block(&self.core.platform, at)?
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
        self.live()?;
        let free = self.core.vram.free_blocks();
        let count = u32::try_from(out.len()).ok().filter(|&n| n <= free).ok_or(
            ErrorKind::OutOfVram
                .at("free vram blocks", 0u8, free)
                .want(out.len()),
        )?;
        if contiguous {
            let first = self.core.vram.alloc_contiguous(count)?;
            for (i, b) in out.iter_mut().enumerate() {
                *b = VramBlock(first.0 + i as u32);
            }
            return Ok(());
        }
        for slot in out {
            // The free count said these were to be had.
            *slot = self.core.vram.alloc_block().map_err(|e| self.end(e))?;
        }
        Ok(())
    }

    /// Give `blocks` back, which no space maps any more.
    pub fn free_blocks(&mut self, blocks: &[VramBlock]) {
        for &b in blocks {
            self.core.vram.free_block(b);
        }
    }

    /// Map `blocks`, which the caller holds, in order at one new va in
    /// `space`. Refused, it leaves nothing behind; past that it fails only
    /// as the device ends.
    pub fn map(
        &mut self,
        space: &mut AddressSpace,
        blocks: &[VramBlock],
        mtype: MemType,
    ) -> Result<u64, Error> {
        let va = self.begin_map(space, blocks, mtype)?;
        self.finish_vm(space)?;
        Ok(va)
    }

    /// Keep the blocks and the VA private until `poll_vm` returns ready.
    pub fn begin_map(
        &mut self,
        space: &mut AddressSpace,
        blocks: &[VramBlock],
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.scheduler_idle()?;
        let va = space.reserve_va(blocks.len())?;
        let tables = space.ensure_tables(
            &self.core.platform,
            &mut self.core.vram,
            &mut self.core.carver,
            va,
            blocks.len(),
        );
        if let Err(e) = tables {
            space.release_va(va, blocks.len());
            return Err(e);
        }
        for (i, &block) in blocks.iter().enumerate() {
            space
                .map_block(
                    &self.core.platform,
                    va + i as u64 * BLOCK_SIZE,
                    block,
                    mtype,
                )
                .map_err(|e| self.end(e))?;
        }
        self.show_mappings(space)?;
        Ok(va)
    }

    /// Map the host pages `runs` names, in order, at one new va. The core
    /// owns none of this memory: the caller keeps every page backed until
    /// `unmap` returns or a reset finishes.
    pub fn map_bus(
        &mut self,
        space: &mut AddressSpace,
        runs: &[BusRun],
        perms: PagePerms,
        mtype: MemType,
    ) -> Result<u64, Error> {
        let va = self.begin_map_bus(space, runs, perms, mtype)?;
        self.finish_vm(space)?;
        Ok(va)
    }

    /// As `begin_map`, with host pages backed through unmap or reset.
    pub fn begin_map_bus(
        &mut self,
        space: &mut AddressSpace,
        runs: &[BusRun],
        perms: PagePerms,
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.scheduler_idle()?;
        let (slots, ptbs_needed) = validate_bus_runs(runs)?;
        let va = space.reserve_va(slots)?;
        let ready = space
            .ensure_tables(
                &self.core.platform,
                &mut self.core.vram,
                &mut self.core.carver,
                va,
                slots,
            )
            .and_then(|()| {
                let avail = self.core.carver.available_pages(&self.core.vram);
                if avail < ptbs_needed {
                    Err(ErrorKind::OutOfVram
                        .at("ptb pages", 0u8, avail)
                        .want(ptbs_needed))
                } else {
                    Ok(())
                }
            });
        if let Err(e) = ready {
            space.release_va(va, slots);
            return Err(e);
        }
        let mut cursor = BusCursor::new(runs);
        for s in 0..slots {
            let slot_va = va.wrapping_add((s as u64) * BLOCK_SIZE);
            let mapped = match cursor.take_huge() {
                Some(bus) => {
                    space.map_leaf(&self.core.platform, slot_va, Frame::Bus(bus), perms, mtype)
                }
                None => {
                    let ptb = self
                        .core
                        .carver
                        .alloc_page(&mut self.core.vram)
                        .map_err(|e| self.end(e))?;
                    let pages = core::iter::from_fn(|| cursor.next_page())
                        .map(|bus| Some((Frame::Bus(bus), perms)));
                    space.map_table(&self.core.platform, slot_va, ptb, mtype, pages)
                }
            };
            mapped.map_err(|e| self.end(e))?;
        }
        self.show_mappings(space)?;
        Ok(va)
    }

    pub fn unmap(&mut self, space: &mut AddressSpace, va: u64, count: u32) -> Result<(), Error> {
        self.begin_unmap(space, va, count)?;
        self.finish_vm(space)
    }

    fn scheduler_idle(&self) -> Result<(), Error> {
        self.live()?;
        if let Some(change) = &self.change {
            return Err(ErrorKind::QueueFull.at("pending address space change", change.pasid, 0u8));
        }
        Ok(())
    }

    fn finish_vm(&mut self, space: &mut AddressSpace) -> Result<(), Error> {
        while let Step::RetryAt(at) = self.poll_vm(space)? {
            pause_until(&self.core.platform, at);
        }
        Ok(())
    }

    /// Keep the backing alive through `poll_vm` or the reset that retires
    /// this device. The VA stays reserved even after its entries are clear.
    pub fn begin_unmap(
        &mut self,
        space: &mut AddressSpace,
        va: u64,
        count: u32,
    ) -> Result<(), Error> {
        self.scheduler_idle()?;
        check_block_span(va, count as usize)?;
        if count == 0 {
            return Ok(());
        }
        self.revoke(space, Revoke { va, left: count })
            .map_err(|e| self.end(e))
    }

    fn revoke(&mut self, space: &AddressSpace, range: Revoke) -> Result<(), Error> {
        if space.has_active_queues() {
            self.mes
                .begin_suspend(&self.core.platform, &self.core.gmc, 0, 0)?;
            self.change = Some(Change {
                pasid: space.pasid,
                after: After::Clear(range),
            });
            Ok(())
        } else {
            self.clear_mappings(space, range, false)
        }
    }

    fn clear_mappings(
        &mut self,
        space: &AddressSpace,
        range: Revoke,
        suspended: bool,
    ) -> Result<(), Error> {
        let p = &self.core.platform;
        for i in 0..range.batch() {
            if let Some(ptb) = space.mapped_ptb(p, range.va.wrapping_add(i as u64 * BLOCK_SIZE))? {
                self.retired.push(ptb);
            }
        }
        space.clear_entries(p, range.va, range.batch())?;
        self.core.hdp.flush(p);
        self.mes.begin_invalidate(p, &self.core.gmc, space.pasid)?;
        let after = if suspended {
            After::Resume(range)
        } else {
            After::Release(range)
        };
        self.change = Some(Change {
            pasid: space.pasid,
            after,
        });
        Ok(())
    }

    /// Only the owner loops here, with the space that began the change.
    /// A watch visits every space once: on another PASID, `RetryAt` tells
    /// it to keep watching, not to wait for a command it cannot advance.
    pub fn poll_vm(&mut self, space: &mut AddressSpace) -> Result<Step, Error> {
        self.live()?;
        while let Some(change) = &self.change {
            if change.pasid != space.pasid {
                return Ok(Step::RetryAt(self.core.platform.now_us().saturating_add(1)));
            }
            match self.mes.poll(&self.core.platform) {
                Step::RetryAt(at) => return Ok(Step::RetryAt(at)),
                Step::Ready(r) => r?,
            }
            let after = change.after;
            self.change = None;
            self.advance_vm(space, after).map_err(|e| self.end(e))?;
        }
        Ok(Step::Ready(()))
    }

    fn advance_vm(&mut self, space: &mut AddressSpace, after: After) -> Result<(), Error> {
        match after {
            After::Publish => (),
            After::Clear(range) => self.clear_mappings(space, range, true)?,
            After::Resume(range) => {
                self.mes
                    .begin_resume(&self.core.platform, &self.core.gmc, 0, 0)?;
                self.change = Some(Change {
                    pasid: space.pasid,
                    after: After::Release(range),
                });
            }
            After::Release(range) => {
                if let Some(context) = space.video_context() {
                    self.settle_video()?;
                    block(
                        &self.core.platform,
                        gmc12::flush_mmhub_tlb(
                            &self.core.platform,
                            &self.core.props.ips,
                            context.mask(),
                        ),
                    )?;
                }
                for &ptb in self.retired.as_slice() {
                    self.core.carver.free_page(&mut self.core.vram, ptb);
                }
                self.retired.clear();
                space.release_va(range.va, range.batch());
                let left = range.left - range.batch() as u32;
                if left != 0 {
                    self.revoke(
                        space,
                        Revoke {
                            va: range.va.wrapping_add(range.batch() as u64 * BLOCK_SIZE),
                            left,
                        },
                    )?;
                }
            }
        }
        Ok(())
    }

    pub fn create_gfx_queue(
        &mut self,
        space: &mut AddressSpace,
        slot: u32,
    ) -> Result<GfxQueue, Error> {
        let mut ctx = self.queue_ctx()?;
        block(ctx.p, GfxQueue::create(&mut ctx, space, slot))
    }

    pub fn create_gfx_queue_with_block(
        &mut self,
        space: &mut AddressSpace,
        slot: u32,
        mem_block: VramBlock,
    ) -> Result<GfxQueue, Error> {
        let mut ctx = self.queue_ctx()?;
        block(
            ctx.p,
            GfxQueue::create_with_block(&mut ctx, space, slot, mem_block),
        )
    }

    pub fn fault_held(&self) -> bool {
        gmc12::fault_held(&self.core.platform, &self.core.props.ips)
    }

    pub fn destroy_gfx_queue(
        &mut self,
        queue: GfxQueue,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        let block = self.destroy_gfx_queue_unmapped(queue, space)?;
        self.core.vram.free_block(block);
        Ok(())
    }

    pub fn destroy_gfx_queue_unmapped(
        &mut self,
        queue: GfxQueue,
        space: &mut AddressSpace,
    ) -> Result<VramBlock, Error> {
        let mut ctx = self.queue_ctx()?;
        let removed = block(ctx.p, queue.remove(&mut ctx, space))?;
        self.unmap(space, removed.base_va, 1)?;
        Ok(removed.release(&mut self.queue_ctx()?))
    }

    /// Give back a space's tables and its pasid. Refused, the space keeps
    /// them.
    pub fn destroy_address_space(&mut self, mut space: AddressSpace) -> Result<(), Error> {
        self.destroy_address_space_in_place(&mut space)
    }

    /// A queue walks its space's tables, so a space with queues is not
    /// taken apart: that is refused, unless the device has ended, which
    /// hands nothing out again.
    #[inline(never)]
    pub fn destroy_address_space_in_place(
        &mut self,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        if self
            .change
            .as_ref()
            .is_some_and(|change| change.pasid == space.pasid)
            && !self.ended()
        {
            return Err(ErrorKind::QueueFull.at("pending address space change", space.pasid, 0u8));
        }
        if (space.has_active_queues() || space.has_video_queues()) && !self.ended() {
            return Err(ErrorKind::InvalidArgument.at(
                "queues of the address space",
                space.pasid,
                0u8,
            ));
        }
        if !self.ended() {
            space.release_ptbs(
                &self.core.platform,
                &mut self.core.vram,
                &mut self.core.carver,
            );
        }
        self.pasids.free(core::mem::take(&mut space.pasid));
        space.destroy_in_place(&mut self.core.vram, &mut self.core.carver);
        Ok(())
    }

    pub fn shutdown(mut self) -> Result<P, Error> {
        self.teardown()?;
        Ok(self.core.platform)
    }

    pub fn handoff(mut self) -> Result<P, Error> {
        self.handoff_or_teardown()?;
        Ok(self.core.platform)
    }

    pub(crate) fn shutdown_logging(mut self, what: &str) {
        if let Err(t) = self.teardown() {
            self.core
                .platform
                .log(LogLevel::Error, format_args!("{what}: {t}"));
        }
    }

    /// Stop what the card shows and reaches, for a host that is about to
    /// reset or power off the machine: the lit display ends, the card is
    /// taken off the bus, and the device is ended. Nothing is reset; a card
    /// found still running is reset at the next bring-up.
    pub fn halt(&mut self) -> Result<(), Error> {
        self.core.scan = None;
        self.core.darken();
        self.mes
            .end(ErrorKind::Lost.at("card, halted by its host", 0u8, 0u8));
        nbif6::set_bus_master(&self.core.platform, false)
    }

    /// Leave the card as power-on does and drop the device in place without
    /// moving it on the stack.
    ///
    /// # Safety
    /// `slot` must have been initialized by `bring_up_in_place` and must be
    /// treated as uninitialized after this call returns.
    pub unsafe fn shutdown_in_place(slot: &mut MaybeUninit<Self>) -> Result<(), Error> {
        // SAFETY: the caller's.
        unsafe { Self::end_in_place(slot, Self::teardown) }
    }

    /// Leave the card running and lit for the next build to take over, and
    /// drop the device in place; on `Err` it has been shut down instead.
    ///
    /// # Safety
    /// As for `shutdown_in_place`.
    pub unsafe fn handoff_in_place(slot: &mut MaybeUninit<Self>) -> Result<(), Error> {
        // SAFETY: the caller's.
        unsafe { Self::end_in_place(slot, Self::handoff_or_teardown) }
    }

    /// # Safety
    /// As for `shutdown_in_place`.
    #[inline(never)]
    unsafe fn end_in_place(
        slot: &mut MaybeUninit<Self>,
        end: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<(), Error> {
        // SAFETY: the caller's: `slot` is initialized, and not used after.
        unsafe {
            let res = end(slot.assume_init_mut());
            core::ptr::drop_in_place(slot.as_mut_ptr());
            res
        }
    }

    #[inline(never)]
    fn handoff_or_teardown(&mut self) -> Result<(), Error> {
        if let Err(e) = self.handoff_body() {
            if let Err(t) = self.teardown() {
                self.core.platform.log(
                    LogLevel::Error,
                    format_args!("shutdown after failed handoff: {t}"),
                );
            }
            return Err(e);
        }
        Ok(())
    }

    #[inline(never)]
    fn handoff_body(&mut self) -> Result<(), Error> {
        self.scheduler_idle()?;
        self.stop_video()?;
        if self.micro.is_some() {
            self.stop_micro()?;
        }
        let arena = Arena::at(self.core.props.vram_size_bytes);
        self.plugs.watch(&PlatformIrqIo(&self.core.platform), false);
        ih7::stop(&self.core.platform, &self.core.props.ips)?;
        let scratch_phys = self
            .core
            .gmc
            .vram_to_phys(arena.page(ARENA_PAGE_OWN).offset());
        gmc12::set_dummy_page(&self.core.platform, &self.core.props.ips, scratch_phys)?;

        self.core.leave_handoff(arena);
        self.core.free_dummy();
        Ok(())
    }

    #[inline(never)]
    fn teardown(&mut self) -> Result<(), Error> {
        // Only reset can reclaim a block still in use by the PSP.
        if matches!(self.video, Video::On(..))
            && let Err(e) = self.stop_video()
        {
            self.core.platform.log(
                LogLevel::Error,
                format_args!("video block at shutdown: {e}"),
            );
        }
        self.micro = None;
        self.core.shutdown_core(true)
    }
}

impl<P: Platform> Core<P> {
    fn connector(&self, index: usize) -> Result<Connector, Error> {
        let connectors = self.props.connectors.as_slice();
        connectors.get(index).copied().ok_or(
            ErrorKind::InvalidArgument
                .at("connector index", 0u8, index)
                .want(connectors.len()),
        )
    }

    fn aux(&mut self, index: usize) -> Result<Aux<'_, P>, Error> {
        let connector = self.connector(index)?;
        Aux::open(&self.platform, &self.props.ips, &connector)
    }

    fn route(&self) -> Result<Route, Error> {
        self.route
            .ok_or(ErrorKind::Unsupported.at("a display route", 0u8, 0u8))
    }

    fn display_connector(&self) -> Result<usize, Error> {
        let be = self.route()?.be;
        (self.props.connectors.as_slice().iter())
            .position(|c| c.phy == be)
            .ok_or(ErrorKind::Unsupported.at("a connector on the display's route", be, 0u8))
    }

    fn refresh_display(&mut self) {
        let (p, ips) = (&self.platform, &self.props.ips);
        let (fb, vram) = (self.gmc.fb_base, self.props.vram_size_bytes);
        let (lit, scan) = (self.route)
            .and_then(|route| dcn4::lit_display(p, ips, route, fb, vram))
            .unzip();
        (self.props.display, self.scan) = (lit.unwrap_or_default(), scan);
    }

    /// The route of the first displayport a monitor is plugged into, else
    /// of the first displayport.
    fn display_route(&self) -> Option<Route> {
        let (p, ips) = (&self.platform, &self.props.ips);
        let mut ports = (self.props.connectors.as_slice().iter())
            .filter(|c| c.kind == ConnectorKind::DisplayPort);
        let first = ports.clone().next();
        let plugged = ports.find(|c| dcn4::plugged(p, ips, c).unwrap_or(false));
        plugged.or(first).map(|c| Route::of(c.phy))
    }

    fn state_over(&self, cause: Option<Error>, blocks: usize) -> State {
        let blocks = if self.props.ips.entries().is_empty() {
            0
        } else {
            blocks
        };
        State::read(&self.platform, &self.props.ips, cause, blocks)
    }

    fn log_state(&self, heading: fmt::Arguments<'_>, state: &State) {
        let p = &self.platform;
        p.log(LogLevel::Error, heading);
        for line in state.lines() {
            p.log(LogLevel::Error, format_args!("{line}"));
        }
    }

    fn darken(&mut self) {
        if !core::mem::take(&mut self.props.display).lit {
            return;
        }
        if let Err(e) = self.end_display() {
            self.platform.log(
                LogLevel::Warn,
                format_args!("the lit display was not ended cleanly: {e}"),
            );
        }
    }

    /// The dark plan short of the phy, which needs the microcontroller: a step
    /// runs only once those it needs are done.
    fn end_display(&mut self) -> Result<(), Error> {
        let route = self.route()?;
        dcn4::blank_picture(&self.platform, &self.props.ips, route)?;
        dcn4::stop_stream(&self.platform, &self.props.ips, route)?;
        let slept = self
            .display_connector()
            .and_then(|c| caps::power_down(&mut self.aux(c)?));
        dcn4::stop_timing(&self.platform, &self.props.ips, route)?;
        slept
    }

    #[inline(never)]
    fn shutdown_core(&mut self, needs_reset: bool) -> Result<(), Error> {
        self.scan = None;
        self.darken();
        self.route = None;
        let reset = if needs_reset {
            block(
                &self.platform,
                smu14::mode1_reset(&self.platform, &self.props.ips),
            )
        } else {
            Ok(())
        };
        self.free_dummy();
        reset
    }

    fn free_dummy(&mut self) {
        let dummy = core::mem::replace(&mut self.dummy_dma, DmaBuf::empty());
        self.platform.dma_free(dummy);
    }

    fn leave_handoff(&self, arena: Arena) {
        let record = arena.handoff_page();
        self.platform.vram_write64(record.at(0), HANDOFF_MAGIC);
        self.platform.vram_write64(record.at(8), self.handoff_hash);
        self.hdp.flush(&self.platform);
    }

    fn take_handoff(&mut self, arena: Arena) -> Result<Option<u64>, Error> {
        let record = arena.handoff_page();
        if self.platform.vram_read64(record.at(0)) != HANDOFF_MAGIC {
            return Ok(None);
        }
        let hash = self.platform.vram_read64(record.at(8));
        self.platform.vram_write64(record.at(0), 0);
        self.hdp = Hdp::find(&self.props.ips)?;
        self.hdp.flush(&self.platform);
        Ok(Some(hash))
    }

    fn settle_display(&mut self, arena: Arena) -> Result<(), Error> {
        dcn4::guard_bus(&self.platform, &self.props.ips);
        let lit = dcn4::lit_route(&self.platform, &self.props.ips);
        self.route = lit.or_else(|| self.display_route());
        self.refresh_display();
        if self.props.display.lit && arena.overlaps_surface(self.props.display.surface) {
            self.scan = None;
            self.darken();
        } else if let Some(route) = lit {
            dcn4::adopt(&self.platform, &self.props.ips, route)?;
        }
        init_vram_reservations(&mut self.vram, &self.props, arena)
    }
}

impl<'a, P: Platform> BringUp<'a, P, Discovery> {
    #[inline(never)]
    fn run(self, subs: Subsystems<'_>) -> Result<BringUp<'a, P, MesStarted>, FailedBringUp<'a, P>> {
        let mut staging = match self.core.platform.scratch_alloc(FW_STAGING_BYTES) {
            Ok(s) => s,
            Err(e) => return Err(self.fail(e)),
        };
        let dummy_dma = match self
            .core
            .platform
            .dma_alloc(PAGE_SIZE as usize, PAGE_SIZE as usize)
        {
            Ok(d) => d,
            Err(e) => {
                self.core.platform.scratch_free(staging);
                return Err(self.fail(e));
            }
        };
        if let Err(e) = dummy_dma.zero(0, PAGE_SIZE as usize) {
            self.core.platform.dma_free(dummy_dma);
            self.core.platform.scratch_free(staging);
            return Err(self.fail(e));
        }
        self.core.dummy_dma = dummy_dma;

        let res = self.run_stages(&mut staging, subs);
        match res {
            Ok(done) => {
                done.core.platform.scratch_free(staging);
                Ok(done)
            }
            Err(failed) => {
                failed.core.platform.scratch_free(staging);
                Err(failed)
            }
        }
    }

    fn run_stages(
        self,
        staging: &mut ScratchBuf,
        subs: Subsystems<'_>,
    ) -> Result<BringUp<'a, P, MesStarted>, FailedBringUp<'a, P>> {
        let always_on = self.discover_and_check(staging)?;
        let done = match always_on.try_adopt(staging, subs)? {
            AdoptOutcome::Adopted(done) => done,
            AdoptOutcome::Cold(always_on, subs) => {
                let gc = always_on
                    .reset_if_sos_alive(staging)?
                    .bring_up_always_on(staging, subs.video, subs.smu, subs.plugs)?;
                gc.up
                    .bring_up_gc_ih_mes(gc.fw_out, gc.arena, gc.own, gc.plugs, subs.irq, subs.mes)?
            }
        };
        done.core.platform.log(
            LogLevel::Info,
            format_args!(
                "bring-up complete{}: {} MiB VRAM ({} MiB free), GFXCLK {}..{} MHz, UCLK {}..{} MHz, MES sched=0x{:x} kiq=0x{:x}",
                if done.core.found == Found::HandedOff { " (adopted)" } else { "" },
                done.core.props.vram_size_bytes >> 20,
                done.core.vram.free_bytes() >> 20,
                done.core.props.clocks.gfxclk.min_mhz,
                done.core.props.clocks.gfxclk.max_mhz,
                done.core.props.clocks.uclk.min_mhz,
                done.core.props.clocks.uclk.max_mhz,
                done.core.props.mes_sched_version,
                done.core.props.mes_kiq_version,
            ),
        );
        Ok(done)
    }

    fn discover_and_check(
        self,
        staging: &mut ScratchBuf,
    ) -> Result<BringUp<'a, P, AlwaysOn>, FailedBringUp<'a, P>> {
        if let Err(e) = discover_into(&self.core.platform, staging, &mut self.core.props)
            .and_then(|()| check_supported_device(&self.core.props))
        {
            return Err(self.fail(e));
        }
        Ok(self.advance())
    }
}

struct GcReady<'a, P: Platform> {
    up: BringUp<'a, P, GcPowered>,
    fw_out: FwLoadOut,
    arena: Arena,
    own: OwnPages,
    plugs: Plugs,
}

enum AdoptOutcome<'a, 'b, P: Platform> {
    Adopted(BringUp<'a, P, MesStarted>),
    Cold(BringUp<'a, P, AlwaysOn>, Subsystems<'b>),
}

impl<'a, P: Platform> BringUp<'a, P, AlwaysOn> {
    fn try_adopt<'b>(
        self,
        staging: &mut ScratchBuf,
        mut subs: Subsystems<'b>,
    ) -> Result<AdoptOutcome<'a, 'b, P>, FailedBringUp<'a, P>> {
        let alive = match psp14::is_sos_alive(&self.core.platform, &self.core.props.ips) {
            Ok(a) => a,
            Err(e) => return Err(self.fail(e)),
        };
        if !alive {
            return Ok(AdoptOutcome::Cold(self, subs));
        }
        let arena = Arena::at(self.core.props.vram_size_bytes);
        let recorded = match self.core.take_handoff(arena) {
            Ok(Some(hash)) => hash,
            Ok(None) => return Ok(AdoptOutcome::Cold(self, subs)),
            Err(e) => return Err(self.fail(e)),
        };
        let fw = match hash_bring_up_firmware(&self.core.platform, staging, &self.core.props) {
            Ok(fw) => fw,
            Err(_) => return Ok(AdoptOutcome::Cold(self, subs)),
        };
        if recorded != fw.hash {
            self.core.platform.log(
                LogLevel::Info,
                format_args!("handoff hash mismatch; falling back to mode1 reset"),
            );
            return Ok(AdoptOutcome::Cold(self, subs));
        }
        match self.core.adopt_body(staging, fw, &mut subs) {
            Ok(true) => {}
            Ok(false) => {
                self.core.platform.log(
                    LogLevel::Info,
                    format_args!("the card runs another's rings; falling back to mode1 reset"),
                );
                return Ok(AdoptOutcome::Cold(self, subs));
            }
            Err(e) => return Err(self.fail(e)),
        }
        self.core.found = Found::HandedOff;
        Ok(AdoptOutcome::Adopted(self.advance()))
    }

    /// Single entry path: if PSP sOS is alive, issue SMU Mode1Reset (without
    /// touching potentially power-gated GC registers) and re-run IP discovery.
    fn reset_if_sos_alive(
        self,
        staging: &mut ScratchBuf,
    ) -> Result<BringUp<'a, P, AlwaysOn>, FailedBringUp<'a, P>> {
        let alive = match psp14::is_sos_alive(&self.core.platform, &self.core.props.ips) {
            Ok(a) => a,
            Err(e) => return Err(self.fail(e)),
        };
        if !alive {
            return Ok(self);
        }
        self.core.platform.log(
            LogLevel::Info,
            format_args!("psp sOS already alive (MPASP C2PMSG_81 != 0); issuing mode1 reset"),
        );
        let reset = self.advance::<Discovery>();
        if let Err(e) = block(
            &reset.core.platform,
            smu14::mode1_reset(&reset.core.platform, &reset.core.props.ips),
        ) {
            return Err(reset.fail(e));
        }
        reset.core.found = Found::Running;
        reset.discover_and_check(staging)
    }

    #[inline(never)]
    fn bring_up_always_on(
        self,
        staging: &mut ScratchBuf,
        video_slot: &mut MaybeUninit<Video>,
        smu_slot: &mut MaybeUninit<SmuState>,
        plugs_slot: &mut MaybeUninit<Plugs>,
    ) -> Result<GcReady<'a, P>, FailedBringUp<'a, P>> {
        match self
            .core
            .bring_up_always_on_body(staging, video_slot, smu_slot, plugs_slot)
        {
            Ok(out) => Ok(GcReady {
                up: self.advance(),
                fw_out: out.fw_out,
                arena: out.arena,
                own: out.own,
                plugs: out.plugs,
            }),
            Err(e) => Err(self.fail(e)),
        }
    }
}

impl<'a, P: Platform> BringUp<'a, P, GcPowered> {
    #[inline(never)]
    fn bring_up_gc_ih_mes(
        self,
        fw_out: FwLoadOut,
        arena: Arena,
        own: OwnPages,
        plugs: Plugs,
        irq_slot: &mut MaybeUninit<IrqHandler>,
        mes_slot: &mut MaybeUninit<MesContext>,
    ) -> Result<BringUp<'a, P, MesStarted>, FailedBringUp<'a, P>> {
        if let Err(e) = self
            .core
            .bring_up_gc_and_ih(fw_out, arena, own, plugs, irq_slot)
        {
            return Err(self.fail(e));
        }
        let mes_started = self.advance::<MesStarted>();
        if let Err(e) = mes_started.core.bring_up_mes(fw_out, arena, mes_slot) {
            return Err(mes_started.fail(e));
        }
        Ok(mes_started)
    }
}

struct AlwaysOnOut {
    fw_out: FwLoadOut,
    arena: Arena,
    own: OwnPages,
    plugs: Plugs,
}

impl<P: Platform> Core<P> {
    #[inline(never)]
    fn adopt_body(
        &mut self,
        staging: &mut ScratchBuf,
        fw: HashedFirmware,
        subs: &mut Subsystems<'_>,
    ) -> Result<bool, Error> {
        let arena = Arena::at(self.props.vram_size_bytes);
        let (p, ips) = (&self.platform, &self.props.ips);
        self.gmc = gmc12::probe_aperture(p, ips, self.props.vram_size_bytes)?;
        let Some(mut psp) = PspContext::adopt(p, ips, &self.gmc, arena.psp_backing())? else {
            return Ok(false);
        };
        let Some(mes) = MesContext::adopt(p, ips, &self.gmc, arena.mes_pipes())? else {
            return Ok(false);
        };

        self.props.psp_sos_version = fw.psp_ucode_version;
        let reserves = block(
            &self.platform,
            psp.query_fw_reserves_for_ver(
                &self.platform,
                &self.props.ips,
                &self.gmc,
                fw.psp_sos_version,
            ),
        )?;
        subs.video.write(Video::Cold(psp));
        self.handoff_hash = fw.hash;

        read_connectors(&self.platform, staging, &mut self.props)?;
        let plugs = dcn4::plugs(&self.props.ips, self.props.connectors.as_slice())?;
        subs.plugs.write(plugs);

        self.settle_display(arena)?;
        reserve_fw_regions(&mut self.vram, arena, reserves)?;

        gmc12::set_dummy_page(&self.platform, &self.props.ips, self.dummy_dma.device_addr)?;

        let smu_init = block(
            &self.platform,
            smu14::adopt(&self.platform, &self.props.ips, arena.smu_table()),
        )?;
        subs.smu.write(smu_init.smu);
        self.props.smu_version = smu_init.version;
        self.props.clocks = smu_init.clocks;

        self.read_gc_config()?;
        self.start_interrupts(arena, plugs, &mut *subs.irq)?;

        self.props.mes_sched_version = mes.sched_version;
        self.props.mes_kiq_version = mes.kiq_version;
        subs.mes.write(mes);
        Ok(true)
    }

    fn bring_up_always_on_body(
        &mut self,
        staging: &mut ScratchBuf,
        video_slot: &mut MaybeUninit<Video>,
        smu_slot: &mut MaybeUninit<SmuState>,
        plugs_slot: &mut MaybeUninit<Plugs>,
    ) -> Result<AlwaysOnOut, Error> {
        nbif6::init(&self.platform, &self.props.ips)?;
        read_connectors(&self.platform, staging, &mut self.props)?;
        let plugs = dcn4::plugs(&self.props.ips, self.props.connectors.as_slice())?;
        plugs_slot.write(plugs);
        self.hdp = Hdp::find(&self.props.ips)?;
        self.gmc =
            gmc12::probe_aperture(&self.platform, &self.props.ips, self.props.vram_size_bytes)?;
        let arena = Arena::at(self.props.vram_size_bytes);
        self.settle_display(arena)?;

        let own = OwnPages::init(&self.platform, arena);

        block(
            &self.platform,
            gmc12::init_mmhub(
                &self.platform,
                &self.props.ips,
                &self.gmc,
                own.scratch,
                own.vmid0_pt,
                self.dummy_dma.device_addr,
            ),
        )?;

        let mut hasher = HandoffHasher::for_layout(self.props.vram_size_bytes);
        let (mut psp, sos_name) = boot_psp_package(
            &self.platform,
            staging,
            &mut self.props,
            &self.gmc,
            &mut self.vram,
            arena,
            &mut hasher,
        )?;
        let fw_out = load_ip_firmware_table(
            &self.platform,
            staging,
            &self.props,
            &self.gmc,
            &mut psp,
            &mut hasher,
        )?;
        self.handoff_hash = hasher.finish();
        block(
            &self.platform,
            psp.autoload_rlc(&self.platform, &self.props.ips, &self.gmc),
        )?;
        load_psp_reg_list(
            &self.platform,
            staging,
            &self.props.ips,
            &self.gmc,
            &mut psp,
            sos_name.as_str(),
        )?;
        video_slot.write(Video::Cold(psp));

        let smu_init = block(
            &self.platform,
            smu14::init_and_enable_dpm(&self.platform, &self.props.ips, &self.gmc, own.smu_table),
        )?;
        smu_slot.write(smu_init.smu);
        self.props.smu_version = smu_init.version;
        self.props.clocks = smu_init.clocks;

        block(
            &self.platform,
            gc12::wait_rlc_autoload(&self.platform, &self.props.ips),
        )?;
        Ok(AlwaysOnOut {
            fw_out,
            arena,
            own,
            plugs,
        })
    }

    fn bring_up_gc_and_ih(
        &mut self,
        fw_out: FwLoadOut,
        arena: Arena,
        own: OwnPages,
        plugs: Plugs,
        irq_slot: &mut MaybeUninit<IrqHandler>,
    ) -> Result<(), Error> {
        self.read_gc_config()?;
        let p = &self.platform;
        let rev_strap = nbif6::read_rev_id(p, &self.props.ips)?;
        gc12::init_golden_and_constants(p, &self.props.ips, rev_strap)?;
        gc12::init_csb(p, &self.props.ips, &self.gmc, own.csb)?;
        gc12::config_rs64(p, &self.props.ips, fw_out.rs64)?;
        block(
            p,
            gmc12::init_gfxhub(
                p,
                &self.props.ips,
                &self.gmc,
                own.scratch,
                own.vmid0_pt,
                self.dummy_dma.device_addr,
            ),
        )?;
        block(p, gc12::finish_init(p, &self.props.ips))?;
        self.start_interrupts(arena, plugs, irq_slot)
    }

    fn read_gc_config(&mut self) -> Result<(), Error> {
        let (p, ips) = (&self.platform, &self.props.ips);
        self.props.gc.gb_addr_config = gc12::read_gb_addr_config(p, ips)?;
        self.props.gc.conformant_trunc_coord = gc12::read_conformant_trunc_coord(p, ips)?;
        Ok(())
    }

    fn start_interrupts(
        &mut self,
        arena: Arena,
        plugs: Plugs,
        irq_slot: &mut MaybeUninit<IrqHandler>,
    ) -> Result<(), Error> {
        let (p, ips) = (&self.platform, &self.props.ips);
        nbif6::init_ih_control(p, ips, self.dummy_dma.device_addr)?;
        irq_slot.write(ih7::init(p, ips, &self.gmc, arena.ih_pages())?);
        if let Some(scan) = self.scan {
            scan.watch_flips(&PlatformIrqIo(p));
        }
        plugs.watch(&PlatformIrqIo(p), true);
        Ok(())
    }

    fn bring_up_mes(
        &mut self,
        fw_out: FwLoadOut,
        arena: Arena,
        mes_slot: &mut MaybeUninit<MesContext>,
    ) -> Result<(), Error> {
        let p = &self.platform;
        let mes = block(
            p,
            MesContext::init(
                p,
                &self.props.ips,
                &self.gmc,
                arena.mes_pipes(),
                fw_out.mes_uc_start,
            ),
        )?;
        self.props.mes_sched_version = mes.sched_version;
        self.props.mes_kiq_version = mes.kiq_version;
        mes_slot.write(mes);

        // amdgpu gates gfx clocks at late init, once every engine is up.
        block(
            p,
            gc12::enable_clock_gating(
                p,
                &self.props.ips,
                self.props.ips.find(SDMA1_HWID, 0).is_some(),
            ),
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
    staging: &mut ScratchBuf,
    props: &mut DeviceProps,
) -> Result<(), Error> {
    let buf = staging.as_mut_slice(16 * 1024)?;
    block(p, discover_device(p, buf, props))
}

#[inline(never)]
fn read_connectors<P: Platform>(
    p: &P,
    staging: &mut ScratchBuf,
    props: &mut DeviceProps,
) -> Result<(), Error> {
    let buf = staging.as_mut_slice(vbios::MAX_BYTES)?;
    let vbios = Vbios::read(p, &props.ips, buf)?;
    dcn4::connectors(&props.ips, &vbios, &mut props.connectors)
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
    check(SMUIO_HWID, 14, 0)?;
    Ok(())
}

#[derive(Clone, Copy)]
struct Arena {
    base: VramBlock,
}

impl Arena {
    /// The middle of vram: as far as it can be from the firmware's surface,
    /// which grows up from the bottom, and its reservations, which grow down
    /// from the top.
    const fn at(total: u64) -> Self {
        Self {
            base: VramBlock::holding(total / 2 / BLOCK_SIZE * BLOCK_SIZE),
        }
    }

    const fn range(self) -> core::ops::Range<u64> {
        let start = self.base.offset();
        start..start.saturating_add(ARENA_BYTES)
    }

    const fn fw_pri(self) -> VramBlock {
        self.base
    }

    const fn smu_table(self) -> Page {
        self.page(ARENA_PAGE_OWN + 3)
    }

    const fn page(self, slot: usize) -> Page {
        VramBlock(self.base.0.wrapping_add(1)).page(slot)
    }

    fn pages<const N: usize>(self, from: usize) -> [Page; N] {
        core::array::from_fn(|i| self.page(from + i))
    }

    const fn overlaps(self, start: u64, bytes: u64) -> bool {
        let range = self.range();
        let end = start.saturating_add(bytes);
        start < range.end && end > range.start
    }

    const fn overlaps_surface(self, surface: super::props::Surface) -> bool {
        self.overlaps(surface.vram_offset, surface.bytes())
    }

    fn psp_backing(self) -> PspBacking {
        let [ring, cmd, fence] = self.pages(ARENA_PAGE_PSP);
        PspBacking {
            fw_pri: self.fw_pri(),
            ring,
            cmd,
            fence,
        }
    }

    fn ih_pages(self) -> [Page; ih7::PAGES] {
        self.pages(ARENA_PAGE_IH)
    }

    const fn handoff_page(self) -> Page {
        self.page(ARENA_PAGE_HANDOFF)
    }

    fn mes_pipes(self) -> [[Page; PIPE_PAGES]; 2] {
        [
            self.pages(ARENA_PAGE_MES_SCHED),
            self.pages(ARENA_PAGE_MES_KIQ),
        ]
    }
}

#[cfg(test)]
pub(crate) const fn handoff_record(vram_bytes: u64) -> Page {
    Arena::at(vram_bytes).handoff_page()
}

fn init_vram_reservations(
    vram: &mut BlockAllocator,
    props: &DeviceProps,
    arena: Arena,
) -> Result<(), Error> {
    let total = props.vram_size_bytes;
    vram.init(total)?;

    let range = arena.range();
    let top_reserve = DEFAULT_TOP_RESERVE_BYTES
        .max(DISCOVERY_TMR_OFFSET)
        .min(total / 4);
    let top_start = total.saturating_sub(top_reserve);
    if range.end > top_start {
        return Err(ErrorKind::UnsupportedHardware
            .at(
                "bring-up arena clear of top reserve",
                range.start,
                range.end,
            )
            .want(top_start));
    }

    let surface = props.display.surface;
    if props.display.lit {
        vram.reserve_range(surface.vram_offset, surface.bytes());
    } else {
        vram.reserve_range(0, 2 * 1024 * 1024);
    }

    vram.reserve_range(top_start, top_reserve);
    vram.reserve_range(range.start, ARENA_BYTES);
    Ok(())
}

#[derive(Clone, Copy)]
struct OwnPages {
    scratch: Page,
    vmid0_pt: Page,
    smu_table: Page,
    csb: Page,
}

impl OwnPages {
    fn init<P: Platform>(p: &P, arena: Arena) -> Self {
        let zeroed = |slot| {
            let page = arena.page(slot);
            p.vram_zero(page.at(0), PAGE_SIZE as usize);
            page
        };
        Self {
            scratch: zeroed(ARENA_PAGE_OWN),
            vmid0_pt: zeroed(ARENA_PAGE_OWN + 1),
            csb: zeroed(ARENA_PAGE_OWN + 2),
            smu_table: zeroed(ARENA_PAGE_OWN + 3),
        }
    }
}

struct HandoffHasher(u64);

impl HandoffHasher {
    const FNV_PRIME: u64 = 0x100_0000_01b3;

    fn for_layout(total_vram: u64) -> Self {
        let mut h = Self(0xcbf2_9ce4_8422_2325);
        for v in [
            total_vram,
            BLOCK_SIZE,
            PAGE_SIZE,
            ARENA_BLOCKS,
            ARENA_PAGE_OWN as u64,
            ARENA_PAGE_PSP as u64,
            ARENA_PAGE_IH as u64,
            ARENA_PAGE_MES_SCHED as u64,
            ARENA_PAGE_MES_KIQ as u64,
            ARENA_PAGE_HANDOFF as u64,
            ARENA_PAGES as u64,
        ] {
            h.mix_u64(v);
        }
        h
    }

    fn mix_u64(&mut self, v: u64) {
        self.mix_bytes(&v.to_le_bytes());
    }

    fn mix_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(Self::FNV_PRIME);
        }
    }

    fn mix_blob(&mut self, name: &str, blob: &[u8]) {
        self.mix_u64(name.len() as u64);
        self.mix_bytes(name.as_bytes());
        self.mix_u64(blob.len() as u64);
        self.mix_bytes(blob);
    }

    const fn finish(self) -> u64 {
        self.0
    }
}

struct HashedFirmware {
    psp_ucode_version: u32,
    psp_sos_version: u32,
    hash: u64,
}

#[inline(never)]
fn hash_bring_up_firmware<P: Platform>(
    p: &P,
    staging: &mut ScratchBuf,
    props: &DeviceProps,
) -> Result<HashedFirmware, Error> {
    let mut hasher = HandoffHasher::for_layout(props.vram_size_bytes);
    let sos_name = sos_name(&props.ips)?;
    let sos_len = load_fw_into(p, staging, sos_name.as_str())?;
    let (psp_ucode_version, psp_sos_version) = {
        let blob = staging.as_mut_slice(sos_len)?;
        hasher.mix_blob(sos_name.as_str(), blob);
        let pkg = PspPackage::parse(blob)?;
        (
            pkg.common.ucode_version,
            PspContext::sos_fw_version(&pkg, blob),
        )
    };

    for step in IP_FW_TABLE {
        let Some(name) = step.name(&props.ips)? else {
            continue;
        };
        let len = load_fw_into(p, staging, name.as_str())?;
        let blob = staging.as_mut_slice(len)?;
        hasher.mix_blob(name.as_str(), blob);
    }

    Ok(HashedFirmware {
        psp_ucode_version,
        psp_sos_version,
        hash: hasher.finish(),
    })
}

fn reserve_fw_regions(
    vram: &mut BlockAllocator,
    arena: Arena,
    reserves: Option<[FwReserveRegion; 2]>,
) -> Result<(), Error> {
    for resv in reserves.into_iter().flatten() {
        if arena.overlaps(resv.vram_offset, resv.size) {
            return Err(ErrorKind::UnsupportedHardware
                .at(
                    "firmware reservation clear of the bring-up arena",
                    resv.vram_offset,
                    resv.vram_offset.saturating_add(resv.size),
                )
                .want(arena.range().start));
        }
        vram.reserve_range(resv.vram_offset, resv.size);
    }
    Ok(())
}

#[inline(never)]
fn boot_psp_package<P: Platform>(
    p: &P,
    staging: &mut ScratchBuf,
    props: &mut DeviceProps,
    gmc: &GmcConfig,
    vram: &mut BlockAllocator,
    arena: Arena,
    hasher: &mut HandoffHasher,
) -> Result<(PspContext, FwName), Error> {
    let sos_name = sos_name(&props.ips)?;
    let sos_len = load_fw_into(p, staging, sos_name.as_str())?;
    let blob = staging.as_mut_slice(sos_len)?;
    hasher.mix_blob(sos_name.as_str(), blob);
    let pkg = PspPackage::parse(blob)?;
    props.psp_sos_version = pkg.common.ucode_version;
    let (psp, reserves) = block(
        p,
        PspContext::start(p, &props.ips, gmc, arena.psp_backing(), blob, &pkg),
    )?;
    reserve_fw_regions(vram, arena, reserves)?;
    Ok((psp, sos_name))
}

#[inline(never)]
fn load_psp_reg_list<P: Platform>(
    p: &P,
    staging: &mut ScratchBuf,
    ips: &IpTable,
    gmc: &GmcConfig,
    psp: &mut PspContext,
    sos_name: &str,
) -> Result<(), Error> {
    let sos_len = load_fw_into(p, staging, sos_name)?;
    let sos_slice = staging.as_mut_slice(sos_len)?;
    let sos_pkg = PspPackage::parse(sos_slice)?;
    block(p, psp.load_reg_list(p, ips, gmc, sos_slice, &sos_pkg))
}

#[inline(never)]
fn load_ip_firmware_table<P: Platform>(
    p: &P,
    staging: &mut ScratchBuf,
    props: &DeviceProps,
    gmc: &GmcConfig,
    psp: &mut PspContext,
    hasher: &mut HandoffHasher,
) -> Result<FwLoadOut, Error> {
    let mut out = FwLoadOut::default();

    for step in IP_FW_TABLE {
        let Some(name) = step.name(&props.ips)? else {
            continue;
        };
        let len = load_fw_into(p, staging, name.as_str())?;
        let blob = staging.as_mut_slice(len)?;
        hasher.mix_blob(name.as_str(), blob);
        block(
            p,
            dispatch_fw_step(p, &props.ips, gmc, psp, step.kind, blob, &mut out),
        )?;
    }

    Ok(out)
}

async fn dispatch_fw_step<P: Platform>(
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
                .await
        }
        FwKind::Sdma => {
            let img = SdmaImage::parse(blob)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_SDMA_UCODE_TH0, img.th0)
                .await
        }
        FwKind::Imu => {
            let img = ImuImage::parse(blob)?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_IMU_I, img.iram)
                .await?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_IMU_D, img.dram)
                .await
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
                    psp.load_ip_fw(p, ips, gmc, fw_type, bytes).await?;
                }
            }
            Ok(())
        }
        FwKind::Rs64Pfp => {
            let img = GfxRs64Image::parse(blob)?;
            require_fw_version("pfp", img.common.ucode_version, MIN_PFP_USERQ_VERSION)?;
            out.rs64.pfp = img.ucode_start_addr;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_PFP, img.code)
                .await?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_PFP_P0_STACK, img.data)
                .await
        }
        FwKind::Rs64Me => {
            let img = GfxRs64Image::parse(blob)?;
            require_fw_version("me", img.common.ucode_version, MIN_ME_USERQ_VERSION)?;
            out.rs64.me = img.ucode_start_addr;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_ME, img.code)
                .await?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_ME_P0_STACK, img.data)
                .await
        }
        FwKind::Rs64Mec => {
            let img = GfxRs64Image::parse(blob)?;
            require_fw_version("mec", img.common.ucode_version, MIN_MEC_USERQ_VERSION)?;
            out.rs64.mec = img.ucode_start_addr;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_MEC, img.code)
                .await?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_MEC_P0_STACK, img.data)
                .await?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_RS64_MEC_P1_STACK, img.data)
                .await
        }
        FwKind::UniMes => {
            let img = MesImage::parse(blob)?;
            require_fw_version(
                "uni_mes",
                img.mes_ucode_version & AMDGPU_MES_VERSION_MASK,
                MIN_UNI_MES_USERQ_VERSION,
            )?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_CP_MES, img.code)
                .await?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_MES_STACK, img.data)
                .await?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_CP_MES_KIQ, img.code)
                .await?;
            psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_MES_KIQ_STACK, img.data)
                .await?;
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

fn load_fw_into<P: Platform>(p: &P, staging: &mut ScratchBuf, name: &str) -> Result<usize, Error> {
    let len = staging.len();
    let dst = staging.as_mut_slice(len)?;
    let res = p.load_firmware(name, dst);
    if let Err(e) = res {
        // The error cannot hold a name; the log can.
        p.log(LogLevel::Error, format_args!("firmware {name}: {e}"));
    }
    res
}

fn require_micro(micro: &mut Option<Micro>) -> Result<&mut Micro, Error> {
    micro
        .as_mut()
        .ok_or(ErrorKind::InvalidArgument.at("microcontroller started", 0u8, 0u8))
}

impl<P: Platform> Device<P> {
    fn with_micro<R>(
        &mut self,
        f: impl FnOnce(&P, &IpTable, &mut Micro) -> Result<R, Error>,
    ) -> Result<R, Error> {
        self.start_micro()?;
        let micro = require_micro(&mut self.micro)?;
        f(&self.core.platform, &self.core.props.ips, micro)
    }
}

struct DisplayPipe<'a, P: Platform> {
    dev: &'a mut Device<P>,
    connector: Connector,
    route: Route,
    surface: Option<Scanout>,
}

impl<P: Platform> DisplayBlock for DisplayPipe<'_, P> {
    type Aux<'a>
        = Aux<'a, P>
    where
        Self: 'a;

    fn plugged(&mut self) -> Result<bool, Error> {
        dcn4::plugged(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            &self.connector,
        )
    }

    fn aux(&mut self) -> Result<Aux<'_, P>, Error> {
        Aux::open(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            &self.connector,
        )
    }

    fn timing_mode(&mut self) -> Result<Option<Mode>, Error> {
        dcn4::timing_mode(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            self.route,
        )
    }

    fn picture(&mut self) -> Result<Picture, Error> {
        dcn4::picture(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            self.route,
        )
    }

    fn stream_on(&mut self) -> Result<bool, Error> {
        dcn4::stream_on(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            self.route,
        )
    }

    fn phy_lanes(&mut self) -> Result<Option<u8>, Error> {
        link::lanes(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            &self.connector,
        )
    }

    fn phy_trained(&mut self) -> Result<bool, Error> {
        link::training_complete(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            &self.connector,
        )
    }

    /// A reset leaves the pipe gated and the block's clocks free to stop
    /// (`DMU_CLK_CNTL`); the microcontroller sets the block up as it boots,
    /// as amdgpu boots it first, so it starts before the pipe powers up.
    fn start_timing(&mut self, mode: &Mode) -> Result<(), Error> {
        if dcn4::gated(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            self.route,
        )? {
            self.dev.start_micro()?;
        }
        dcn4::start_timing(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            self.route,
            mode,
        )
    }

    fn stop_timing(&mut self) -> Result<(), Error> {
        dcn4::stop_timing(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            self.route,
        )
    }

    fn blank_picture(&mut self) -> Result<(), Error> {
        dcn4::blank_picture(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            self.route,
        )
    }

    fn show_picture(&mut self) -> Result<(), Error> {
        let s = self.surface.ok_or(ErrorKind::InvalidArgument.at(
            "a surface to show",
            self.route.be,
            0u8,
        ))?;
        let mc_addr = self.dev.core.gmc.vram_to_mc(s.vram_offset);
        let (p, ips) = (&self.dev.core.platform, &self.dev.core.props.ips);
        dcn4::show_picture(p, ips, self.route, mc_addr, s.pitch_bytes)
    }

    fn start_stream(&mut self, mode: &Mode, link: Link) -> Result<(), Error> {
        dcn4::start_stream(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            self.route,
            mode,
            link.lane_mbps,
        )
    }

    fn stop_stream(&mut self) -> Result<(), Error> {
        dcn4::stop_stream(
            &self.dev.core.platform,
            &self.dev.core.props.ips,
            self.route,
        )
    }

    fn enable_phy(&mut self, link: Link) -> Result<(), Error> {
        let c = self.connector;
        self.dev
            .with_micro(|p, ips, micro| link::enable(p, ips, micro, &c, link))
    }

    fn disable_phy(&mut self) -> Result<(), Error> {
        let (c, route) = (self.connector, self.route);
        self.dev.with_micro(|p, ips, micro| {
            link::disable(p, ips, micro, &c)?;
            dcn4::disable_stream_encoder(p, ips, route)
        })
    }

    fn train_link(&mut self, caps: &Caps, link: Link) -> Result<(), Error> {
        let c = self.connector;
        self.dev.with_micro(|p, ips, micro| {
            let mut aux = Aux::open(p, ips, &c)?;
            link::train(p, ips, micro, &c, &mut aux, caps, link).map(|_| ())
        })
    }
}
