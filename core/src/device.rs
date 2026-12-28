use core::cell::UnsafeCell;
use core::fmt::{self, Write};
use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU8, Ordering};

use super::card::level;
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
use super::platform::{DmaBuf, Host, LogLevel, Platform, ScratchBuf, block};
use super::pm4::{GfxQueue, IndirectBuffer, OFF_FENCE, QueueKind, QueueSpec, Ring, Stood};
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
use super::sync::{Before, Free, Lock, RawLock, Solo, Token, Turn, enter};
use super::vbios::{self, Vbios};
use super::vcn::v5_0_0::{
    self as vcn5, Hung, Job, MAX_VIDEO_QUEUES, Pumped, Stop, VIDEO_IDLE_MS, VcnPowered, VideoDoor,
    VideoRing, Wake,
};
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

struct BringUp<'a, P: Platform, R: RawLock, S: Stage> {
    core: &'a mut Core<R>,
    p: &'a P,
    _stage: PhantomData<S>,
}

struct Subsystems<'a> {
    psp: &'a mut MaybeUninit<PspContext>,
    smu: &'a mut MaybeUninit<SmuState>,
    plugs: &'a mut MaybeUninit<Plugs>,
    irq: &'a mut MaybeUninit<IrqHandler>,
    mes: &'a mut MaybeUninit<MesContext>,
}

struct FailedBringUp<'a, R: RawLock> {
    core: &'a mut Core<R>,
    blocks: usize,
    needs_reset: bool,
    error: Error,
}

impl<'a, P: Platform, R: RawLock, S: Stage> BringUp<'a, P, R, S> {
    fn advance<Next: Stage>(self) -> BringUp<'a, P, R, Next> {
        BringUp {
            core: self.core,
            p: self.p,
            _stage: PhantomData,
        }
    }

    fn fail(self, error: Error) -> FailedBringUp<'a, R> {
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

    pub fn submit<P: Platform>(
        &mut self,
        p: &P,
        ring: &mut VideoRing,
        ibs: &[IndirectBuffer],
    ) -> Result<u64, Error> {
        let job = Job::new(self.context, ibs, self.block, self.seq.wrapping_add(1))?;
        ring.submit(p, job)?;
        self.seq = job.seq;
        Ok(job.seq)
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

/// What bring-up makes first. All but the books and the screen are set
/// by it and only read after.
struct Core<R: RawLock> {
    props: DeviceProps,
    gmc: GmcConfig,
    books: Lock<level::Part, Books, R>,
    screen: Turn<level::Display, Screen, R>,
    route: Option<Route>,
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

/// What is handed out of the card: its vram, the pages carved from it for
/// tables, and the spaces' pasids.
struct Books {
    vram: BlockAllocator,
    carver: PageCarver,
    pasids: PasidMap,
}

struct Screen {
    lit: Display,
    scan: Option<Scan>,
    micro: Option<Micro>,
    sink: Option<Caps>,
}

impl Screen {
    fn refresh<P: Platform>(
        &mut self,
        p: &P,
        props: &DeviceProps,
        gmc: &GmcConfig,
        route: Option<Route>,
    ) {
        let (fb, vram) = (gmc.fb_base, props.vram_size_bytes);
        let (lit, scan) = route
            .and_then(|route| dcn4::lit_display(p, &props.ips, route, fb, vram))
            .unzip();
        (self.lit, self.scan) = (lit.unwrap_or_default(), scan);
    }
}

struct Video {
    /// The PSP retains the firmware across video power cycles.
    loaded: bool,
    queues: u32,
    idle: Stood,
}

/// Why the card ended: the first word of it, kept, which any task reads.
struct End {
    /// `LIVE`, `TELLING` as the first word is written, or `TOLD`.
    at: AtomicU8,
    why: UnsafeCell<MaybeUninit<Error>>,
}

// SAFETY: `why` is written once, by the one task that moved `at` from
// `LIVE`, and read only once `at` says `TOLD`.
unsafe impl Sync for End {}

impl End {
    const LIVE: u8 = 0;
    const TELLING: u8 = 1;
    const TOLD: u8 = 2;

    const fn new() -> Self {
        Self {
            at: AtomicU8::new(Self::LIVE),
            why: UnsafeCell::new(MaybeUninit::uninit()),
        }
    }

    fn tell(&self, e: Error) {
        let first = self.at.compare_exchange(
            Self::LIVE,
            Self::TELLING,
            Ordering::Acquire,
            Ordering::Relaxed,
        );
        if first.is_ok() {
            // SAFETY: this task alone moved `at` from `LIVE`.
            unsafe { (*self.why.get()).write(e) };
            self.at.store(Self::TOLD, Ordering::Release);
        }
    }

    fn ended(&self) -> bool {
        self.at.load(Ordering::Acquire) != Self::LIVE
    }

    fn why(&self) -> Option<Error> {
        // SAFETY: `TOLD` is stored once `why` is written.
        (self.at.load(Ordering::Acquire) == Self::TOLD)
            .then(|| unsafe { (*self.why.get()).assume_init() })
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

/// The card's live state, without the platform it is reached through: a
/// method that touches the card is handed the platform, and one that waits
/// is `async`, for whoever runs it to do the waiting. Built in place in
/// caller storage and ended in place, so its several KiB never move on the
/// stack.
///
/// Each part the card is asked through is behind a turn of its own, taken
/// in the order of the levels (`card::level`): the display, the video
/// block, the hubs' scheduler and tlbs, the psp, the smu. A task asks one
/// part and stands behind no other's conversation; what is handed out is
/// behind a lock (`Books`), held for a few instructions. Shared, a method
/// takes the turns it needs; whoever holds the whole (`&mut`) has them all.
pub struct Whole<R: RawLock = Solo> {
    core: Core<R>,
    end: End,
    video: Turn<level::Video, Video, R>,
    hub: Turn<level::Hub, MesContext, R>,
    psp: Turn<level::Psp, PspContext, R>,
    smu: Turn<level::Smu, SmuState, R>,
    plugs: Plugs,
    irq: IrqHandler,
}

/// The card owned whole by one thread: its state beside the platform it is
/// reached through. Each method runs `Whole`'s to its end on the caller's
/// thread, pausing where that gives way.
pub struct Device<P: Host> {
    platform: P,
    whole: Whole,
    video: Lock<level::Part, VideoRing, Solo>,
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

impl<R: RawLock> Whole<R> {
    /// Execute the single core bring-up path directly into caller storage `slot`
    /// without placing a `Whole` on the stack.
    ///
    /// On `Err`, the card is left as power-on does, dma is freed, and `slot`
    /// must be treated as uninitialized.
    pub async fn bring_up_in_place<P: Platform>(
        slot: &mut MaybeUninit<Self>,
        p: &P,
    ) -> Result<(), Error> {
        let ptr = slot.as_mut_ptr();
        // SAFETY: initialize `(*ptr).core` in place before forming `&mut Core`;
        // plain numeric/array fields (`props`, `gmc`, `hdp`, the books'
        // `vram` and `carver`) are zero-valid and typed fields are written
        // explicitly.
        unsafe {
            core::ptr::write_bytes(ptr, 0, 1);
            let core_ptr = &raw mut (*ptr).core;
            (&raw mut (*core_ptr).props.gc.wave_size).write(32);
            (&raw mut (*core_ptr).props.gc.lds_size_per_cu_bytes).write(65536);
            (&raw mut (*core_ptr).props.gc.max_waves_per_simd).write(16);
            (&raw mut (*core_ptr).props.gc.num_simds_per_cu).write(2);
            let books = Lock::make(&raw mut (*core_ptr).books);
            (&raw mut (*books).pasids).write(PasidMap::new());
            Turn::make(&raw mut (*core_ptr).screen).write(Screen {
                lit: Display::default(),
                scan: None,
                micro: None,
                sink: None,
            });
            (&raw mut (*core_ptr).route).write(None);
            (&raw mut (*core_ptr).dummy_dma).write(DmaBuf::empty());
            (&raw mut (*core_ptr).found).write(Found::Cold);
            (&raw mut (*ptr).end).write(End::new());
        }
        // SAFETY: every field of `(*ptr).core` is initialized, and the five
        // subsystem slots are disjoint `MaybeUninit`-compatible places in
        // `*ptr`, their turns made around them.
        let (core, subs) = unsafe {
            (
                &mut (*ptr).core,
                Subsystems {
                    psp: &mut *Turn::make(&raw mut (*ptr).psp).cast::<MaybeUninit<PspContext>>(),
                    smu: &mut *Turn::make(&raw mut (*ptr).smu).cast::<MaybeUninit<SmuState>>(),
                    plugs: &mut *(&raw mut (*ptr).plugs).cast::<MaybeUninit<Plugs>>(),
                    irq: &mut *(&raw mut (*ptr).irq).cast::<MaybeUninit<IrqHandler>>(),
                    mes: &mut *Turn::make(&raw mut (*ptr).hub).cast::<MaybeUninit<MesContext>>(),
                },
            )
        };
        let up = BringUp::<'_, P, R, Discovery> {
            core,
            p,
            _stage: PhantomData,
        };
        if let Err(failed) = up.run(subs).await {
            let state = failed.core.state_over(p, Some(failed.error), failed.blocks);
            failed
                .core
                .log_state(p, format_args!("bring-up failed: {}", failed.error), &state);
            if let Err(t) = failed.core.shutdown_core(p, failed.needs_reset).await {
                p.log(
                    LogLevel::Error,
                    format_args!("shutdown after the failed bring-up: {t}"),
                );
            }
            // SAFETY: only `(*ptr).core` is initialized on `Err`; none of the
            // subsystem types have `Drop`, and caller treats `slot` as uninit.
            unsafe { core::ptr::drop_in_place(&raw mut (*ptr).core) };
            return Err(failed.error);
        }
        // SAFETY: `BringUp::run` initialized `psp`, `smu`, `plugs`, `irq`, and `mes`
        // on `Ok`; writing the video's state completes `*ptr`.
        unsafe {
            Turn::make(&raw mut (*ptr).video).write(Video {
                loaded: false,
                queues: 0,
                idle: Stood::UNSEEN,
            });
            let core = &mut (*ptr).core;
            core.props.display = core.screen.get_mut().lit;
        }
        Ok(())
    }

    pub fn props(&self) -> &DeviceProps {
        &self.core.props
    }

    pub fn free_vram_bytes(&self, held: &mut Token<impl Before<level::Part>>) -> u64 {
        self.books(held, |books| books.vram.free_bytes())
    }

    pub fn found(&self) -> Found {
        self.core.found
    }

    /// Flush the HDP write buffer so CPU writes to VRAM are visible to the GPU.
    pub fn flush_hdp<P: Platform>(&self, p: &P) {
        self.core.hdp.flush(p);
    }

    pub(crate) const fn hdp(&self) -> Hdp {
        self.core.hdp
    }

    fn books<K: Before<level::Part>, U>(
        &self,
        held: &mut Token<K>,
        f: impl FnOnce(&mut Books) -> U,
    ) -> U {
        self.core.books.with(held, |books, _| f(books))
    }

    /// A conversation with the scheduler, or the hubs' tlbs, of a card
    /// that has not ended. A scheduler that stops answering ends the card.
    async fn hub<P: Platform, K: Before<level::Hub>, T>(
        &self,
        p: &P,
        held: &mut Token<K>,
        f: impl AsyncFnOnce(&mut MesContext) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.live()?;
        let mut mes = self.hub.take(p, held).await;
        let out = f(&mut mes).await;
        if let Some(e) = mes.cause() {
            self.end.tell(e);
        }
        out
    }

    async fn psp<P: Platform, K: Before<level::Psp>, T>(
        &self,
        p: &P,
        held: &mut Token<K>,
        f: impl AsyncFnOnce(&mut PspContext) -> T,
    ) -> T {
        f(&mut *self.psp.take(p, held).await).await
    }

    async fn smu<P: Platform, K: Before<level::Smu>, T>(
        &self,
        p: &P,
        held: &mut Token<K>,
        f: impl AsyncFnOnce(&mut SmuState) -> T,
    ) -> T {
        f(&mut *self.smu.take(p, held).await).await
    }

    fn shown(&self, lit: Display, scan: Option<Scan>) -> Showing {
        let pipe = (self.live().is_ok() && lit.lit).then_some(Pipe {
            lit,
            route: self.core.route,
            vram: self.scan_vram(),
        });
        Showing { pipe, scan, lit }
    }

    pub async fn display<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Display>>,
    ) -> Showing {
        let screen = self.core.screen.take(p, held).await;
        self.shown(screen.lit, screen.scan)
    }

    pub fn showing(&mut self) -> Showing {
        let screen = self.core.screen.get_mut();
        let (lit, scan) = (screen.lit, screen.scan);
        self.shown(lit, scan)
    }

    fn scan_vram(&self) -> ScanVram {
        ScanVram {
            bytes: self.core.props.vram_size_bytes,
            hdp: self.core.hdp,
            gmc: self.core.gmc,
        }
    }

    /// The sink's edid. A probe begins here, so the sink is read anew after.
    pub async fn edid<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Display>>,
        into: &mut [u8],
    ) -> Result<usize, Error> {
        self.live()?;
        let connector = self.display_connector()?;
        let mut screen = self.core.screen.take(p, held).await;
        screen.sink = None;
        edid::read(&mut self.core.aux(p, connector).await?, into).await
    }

    pub async fn takes<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Display>>,
        mode: &Mode,
    ) -> Result<(), Error> {
        self.live()?;
        let caps = self
            .sink(p, &mut *self.core.screen.take(p, held).await)
            .await?;
        self.links_for(mode, caps, None).map(|_| ())
    }

    /// The display's sink. Its caps change only with a plug or a pulse, and
    /// each is followed by a probe or a settle, which forget it.
    async fn sink<P: Platform>(&self, p: &P, screen: &mut Screen) -> Result<Caps, Error> {
        if let Some(caps) = screen.sink {
            return Ok(caps);
        }
        let connector = self.display_connector()?;
        let caps = Caps::read(&mut self.core.aux(p, connector).await?).await?;
        screen.sink = Some(caps);
        Ok(caps)
    }

    /// The link the display stands on, if the sink holds one.
    async fn standing<P: Platform>(&self, p: &P) -> Result<Option<Link>, Error> {
        let connector = self.display_connector()?;
        if !self.phy_stands(p, connector)? {
            return Ok(None);
        }
        Ok(Link::read(&mut self.core.aux(p, connector).await?)
            .await
            .ok())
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

    async fn settle_pipe<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Display>,
        screen: &mut Screen,
        connector: Connector,
        target: Option<(&Target, Scanout)>,
    ) -> Result<(), Error> {
        let route = self.core.route()?;
        // A picture scaled from another surface, as the firmware may leave,
        // is blanked, for the planner to show the one asked for.
        let ips = &self.core.props.ips;
        if target.is_some()
            && dcn4::timing_mode(p, ips, route)?.is_some()
            && dcn4::picture(p, ips, route)? == Picture::Live
            && !dcn4::unscaled(p, ips, route)?
        {
            dcn4::blank_picture(p, ips, route).await?;
        }
        let mut pipe = DisplayPipe {
            whole: self,
            held,
            screen,
            p,
            connector,
            route,
            surface: target.map(|(_, scanout)| scanout),
        };
        wire::settle(&mut pipe, target.map(|(target, _)| target)).await?;
        // A picture already shown is of another surface.
        match target {
            Some((_, s)) => dcn4::flip(
                p,
                ips,
                route.pipe(),
                self.core.gmc.vram_to_mc(s.vram_offset),
                s.pitch_bytes,
            ),
            None => Ok(()),
        }
    }

    /// Walk the display to `shown`'s mode, showing its surface, or dark when
    /// there is none or no monitor to show it on: whether it is lit, and
    /// what it then shows.
    pub async fn settle_display<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Display>>,
        shown: Option<(&Mode, Scanout)>,
    ) -> (Result<bool, Error>, Showing) {
        let mut screen = self.core.screen.take(p, held).await;
        let (screen, held) = screen.parts();
        let settled = self.settle_screen(p, held, screen, shown).await;
        (settled, self.shown(screen.lit, screen.scan))
    }

    async fn settle_screen<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Display>,
        screen: &mut Screen,
        shown: Option<(&Mode, Scanout)>,
    ) -> Result<bool, Error> {
        self.live()?;
        let connector = self.core.connector(self.display_connector()?)?;
        let plugged = dcn4::plugged(p, &self.core.props.ips, &connector)?;
        let Some((mode, scanout)) = shown.filter(|_| plugged) else {
            self.settle_pipe(p, held, screen, connector, None).await?;
            self.core.refresh_display(p, screen);
            return Ok(false);
        };
        screen.sink = None;
        let caps = self.sink(p, screen).await?;
        let standing = self.standing(p).await?;
        let links = self.links_for(mode, caps, standing)?;
        let t = mode.timing;
        (self.scan_vram()).surface_at(p, [t.h.active, t.v.active], scanout)?;

        let was = if screen.lit.lit {
            dcn4::display_clock_mhz(screen.lit.timing.pixel_clock_hz)
        } else {
            0
        };
        let will = dcn4::display_clock_mhz(mode.timing.pixel_clock_hz);
        if will > was {
            self.display_clocks(p, will).await?;
        }

        let mut refused = None;
        for &link in links.as_slice() {
            let target = Target {
                link,
                caps,
                mode: *mode,
            };
            let to = Some((&target, scanout));
            match self.settle_pipe(p, held, screen, connector, to).await {
                Ok(()) => {
                    self.core.refresh_display(p, screen);
                    if will < was {
                        self.display_clocks(p, will).await?;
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
        if let Err(err) = self.settle_pipe(p, held, screen, connector, None).await {
            p.log(
                LogLevel::Warn,
                format_args!("display dark after link failure: {err}"),
            );
        }
        self.core.refresh_display(p, screen);
        refused.map_or(Ok(false), Err)
    }

    pub fn display_connector(&self) -> Result<usize, Error> {
        self.core.display_connector()
    }

    /// On the display's own mailbox of the smu, not the one the smu's turn
    /// keeps.
    async fn display_clocks<P: Platform>(&self, p: &P, mhz: u16) -> Result<(), Error> {
        for clock in [DisplayClock::Disp, DisplayClock::Dpp] {
            let runs = smu14::display_clock_at_least(p, &self.core.props.ips, clock, mhz).await?;
            let name = match clock {
                DisplayClock::Disp => "display",
                DisplayClock::Dpp => "pipe",
            };
            p.log(
                LogLevel::Info,
                format_args!("{name} clock at least {mhz} MHz, now {}", u64::from(runs)),
            );
        }
        Ok(())
    }

    /// Hand `ibs` to `ring`'s queue (`Ring::submit`).
    pub fn submit<P: Platform>(
        &self,
        p: &P,
        ring: &mut Ring,
        ibs: &[IndirectBuffer],
    ) -> Result<u64, Error> {
        self.live()?;
        ring.submit(p, ibs)
    }

    /// Tell the core `elapsed_ms` passed since `ring` was last watched:
    /// whether work is still outstanding on it. A queue whose fence stands
    /// still with work behind it for `HANG_MS` has hung: the scheduler takes
    /// it off the card, the other queues left running, and it is handed
    /// nothing more, so all that is left to do with it is destroy it. A
    /// scheduler that does not take it ends the device.
    pub async fn watch<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Hub>>,
        ring: &mut Ring,
        elapsed_ms: u32,
    ) -> Result<bool, Error> {
        self.live()?;
        let hung = match ring.watch(p, elapsed_ms) {
            Err(e) if e.kind == ErrorKind::QueueTimeout => e,
            watched => return watched,
        };
        self.take_off(p, held, ring.queue()).await?;
        Err(hung)
    }

    /// Have the scheduler take a hung queue off the card, the others left
    /// running.
    pub async fn take_off<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Hub>>,
        queue: &GfxQueue,
    ) -> Result<(), Error> {
        let gmc = &self.core.gmc;
        self.hub(p, held, async |mes| {
            mes.reset_gfx_queue(p, gmc, queue.kind, queue.doorbell_dword())
                .await
        })
        .await
    }

    pub async fn read_metrics<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Smu>>,
    ) -> Result<SmuMetrics, Error> {
        let ips = &self.core.props.ips;
        self.smu(p, held, async |smu| smu.read_metrics(p, ips).await)
            .await
    }

    pub async fn ensure_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Video>>,
        v: &impl VideoDoor,
    ) -> Result<(), Error> {
        let mut video = self.video.take(p, held).await;
        let (video, held) = video.parts();
        self.wake_video(p, held, video, v).await
    }

    /// Power the video block up, if it is not, under the video's turn.
    async fn wake_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Video>,
        video: &mut Video,
        v: &impl VideoDoor,
    ) -> Result<(), Error> {
        self.live()?;
        match v.ring(held, VideoRing::begin_wake) {
            Wake::Off => {
                if !video.loaded {
                    match self.load_video(p, held).await {
                        Ok(()) => video.loaded = true,
                        Err(e) if e.kind == ErrorKind::PspTimeout => return Err(self.end(e)),
                        Err(e) => {
                            v.ring(held, VideoRing::mark_off);
                            return Err(e);
                        }
                    }
                }
                self.power_video(p, held, video, v).await
            }
            Wake::Down(block) => self.power_video_on(p, held, video, v, block, true).await,
            Wake::Running => Ok(()),
            Wake::Lost => Err(self.end(ErrorKind::Lost.at("video block", 0u8, 0u8))),
        }
    }

    /// The firmware is read before the psp is asked anything.
    async fn load_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Video>,
    ) -> Result<(), Error> {
        let ips = &self.core.props.ips;
        let version = ips
            .version(UVD_HWID, 0)
            .ok_or(ErrorKind::UnsupportedHardware.at("ip block in discovery", UVD_HWID, 0u8))?;
        let name = FwName::format("vcn", version, None)?;
        let mut staging = p.scratch_alloc(FW_STAGING_BYTES).await?;
        let loaded = async {
            let len = load_fw_into(p, &mut staging, name.as_str()).await?;
            let blob = staging.as_mut_slice(len)?;
            let firmware = CommonHeader::parse(blob)?.payload(blob)?;
            let gmc = &self.core.gmc;
            self.psp(p, held, async |psp| {
                psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_VCN, firmware).await
            })
            .await
        }
        .await;
        p.scratch_free(staging);
        loaded
    }

    async fn power_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Video>,
        video: &mut Video,
        v: &impl VideoDoor,
    ) -> Result<(), Error> {
        match self.books(held, |books| books.vram.alloc_block()) {
            Ok(block) => self.power_video_on(p, held, video, v, block, false).await,
            Err(e) => {
                v.ring(held, VideoRing::mark_off);
                Err(e)
            }
        }
    }

    async fn power_video_on<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Video>,
        video: &mut Video,
        v: &impl VideoDoor,
        block: VramBlock,
        keep_down: bool,
    ) -> Result<(), Error> {
        let (ips, gmc) = (&self.core.props.ips, &self.core.gmc);
        let up = self.smu(p, held, async |smu| {
            VcnPowered::power_up(p, ips, smu, block).await
        });
        let powered = match up.await {
            Ok(powered) => powered,
            Err((powered, e)) => {
                return Err(self.rollback_video(p, held, v, powered, keep_down, e).await);
            }
        };
        let gb_addr_config = self.core.props.gc.gb_addr_config;
        let ram = self.psp(p, held, async |psp| {
            powered.load_ram(p, ips, gmc, psp, gb_addr_config).await
        });
        match ram.await {
            Ok(()) => {}
            Err(e) if e.kind == ErrorKind::PspTimeout => return Err(self.end(e)),
            Err(e) => {
                return Err(self.rollback_video(p, held, v, powered, keep_down, e).await);
            }
        }
        match powered.start_ring(p, ips, gmc) {
            Ok(vcn) => {
                v.ring(held, |ring| ring.start(vcn));
                video.idle = Stood::UNSEEN;
                Ok(())
            }
            Err((powered, e)) => Err(self.rollback_video(p, held, v, powered, keep_down, e).await),
        }
    }

    async fn rollback_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Video>,
        v: &impl VideoDoor,
        powered: VcnPowered,
        keep_down: bool,
        e: Error,
    ) -> Error {
        let ips = &self.core.props.ips;
        let res = self
            .smu(p, held, async |smu| powered.power_down(p, ips, smu).await)
            .await;
        match res {
            Ok(block) if keep_down => v.ring(held, |ring| ring.park(block)),
            Ok(block) => {
                self.books(held, |books| books.vram.free_block(block));
                v.ring(held, VideoRing::mark_off);
            }
            Err(stop) => return self.end(stop),
        }
        e
    }

    async fn stop_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Video>,
        v: &impl VideoDoor,
    ) -> Result<(), Error> {
        match v.ring(held, VideoRing::begin_stop) {
            Stop::Running(vcn) => {
                let ips = &self.core.props.ips;
                let res = self
                    .smu(p, held, async |smu| vcn.stop(p, ips, smu).await)
                    .await;
                self.finish_video_stop(held, res)?;
                v.ring(held, VideoRing::mark_off);
            }
            Stop::Off => {}
            Stop::Down(block) => {
                self.books(held, |books| books.vram.free_block(block));
            }
            Stop::Lost => {
                return Err(self.end(ErrorKind::Lost.at("video block", 0u8, 0u8)));
            }
        }
        Ok(())
    }

    /// On failure the block is kept: the video block may still write to it
    /// until the reset frees it.
    fn finish_video_stop(
        &self,
        held: &mut Token<level::Video>,
        res: Result<VramBlock, Error>,
    ) -> Result<(), Error> {
        match res {
            Ok(block) => {
                self.books(held, |books| books.vram.free_block(block));
                Ok(())
            }
            Err(e) => Err(self.end(e)),
        }
    }

    pub async fn start_micro<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Display>>,
    ) -> Result<(), Error> {
        let mut screen = self.core.screen.take(p, held).await;
        let (screen, held) = screen.parts();
        self.micro(p, held, screen).await.map(|_| ())
    }

    async fn micro<'s, P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Display>,
        screen: &'s mut Screen,
    ) -> Result<&'s mut Micro, Error> {
        self.live()?;
        if screen.micro.is_none() {
            screen.micro = Some(self.boot_micro(p, held).await?);
        }
        require_micro(&mut screen.micro)
    }

    async fn boot_micro<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Display>,
    ) -> Result<Micro, Error> {
        let (ips, gmc) = (&self.core.props.ips, &self.core.gmc);
        let block = self.books(held, |books| books.vram.alloc_block())?;
        let started = match p.scratch_alloc(FW_STAGING_BYTES).await {
            Ok(mut staging) => {
                let name = micro::FIRMWARE;
                let started = async {
                    let len = load_fw_into(p, &mut staging, name).await?;
                    let whole = staging.as_mut_slice(FW_STAGING_BYTES)?;
                    let (blob, rest) = whole.split_at_mut_checked(len).ok_or(
                        ErrorKind::InvalidArgument
                            .at("microcontroller firmware length", 0u8, len)
                            .want(FW_STAGING_BYTES),
                    )?;
                    let vbios = Vbios::read(p, ips, rest)?.image()?;
                    let image = MicroImage::parse(blob)?;
                    self.psp(p, held, async |psp| {
                        Micro::start(p, ips, gmc, psp, block, &image, vbios).await
                    })
                    .await
                }
                .await;
                p.scratch_free(staging);
                started
            }
            Err(e) => Err(e),
        };
        match started {
            Ok(micro) => Ok(micro),
            Err(e) => self.halt_micro(p, held, block).await.and(Err(e)),
        }
    }

    pub async fn stop_micro<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Display>>,
    ) -> Result<(), Error> {
        let mut screen = self.core.screen.take(p, held).await;
        let (screen, held) = screen.parts();
        match screen.micro.take() {
            Some(micro) => self.halt_micro(p, held, micro.block()).await,
            None => Ok(()),
        }
    }

    /// On failure the block is kept: the microcontroller may still write it.
    async fn halt_micro<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Display>,
        block: VramBlock,
    ) -> Result<(), Error> {
        Micro::stop(p, &self.core.props.ips).await?;
        self.books(held, |books| books.vram.free_block(block));
        Ok(())
    }

    pub async fn probe_micro<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Display>>,
    ) -> Result<Probe, Error> {
        self.live()?;
        let mut screen = self.core.screen.take(p, held).await;
        let micro = require_micro(&mut screen.micro)?;
        micro.probe(p, &self.core.props.ips).await
    }

    pub async fn create_video_queue<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
        space: &mut AddressSpace,
    ) -> Result<VideoQueue, Error> {
        self.live()?;
        let block = self.books(held, |books| books.vram.alloc_block())?;
        let made = self.create_video_queue_with_block(p, held, v, space, block);
        made.await
            .inspect_err(|_| self.books(held, |books| books.vram.free_block(block)))
    }

    pub async fn create_video_queue_with_block<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Video>>,
        v: &impl VideoDoor,
        space: &mut AddressSpace,
        block: VramBlock,
    ) -> Result<VideoQueue, Error> {
        let mut video = self.video.take(p, held).await;
        let (video, held) = video.parts();
        self.wake_video(p, held, video, v).await?;
        if video.queues >= MAX_VIDEO_QUEUES {
            return Err(ErrorKind::QueueFull
                .at("video queues on the card", 0u8, video.queues)
                .want(MAX_VIDEO_QUEUES));
        }
        let taken = match space.video_context() {
            Some(context) => Ok(context),
            None => {
                self.take_video_context(p, held, v, space.root_pd_addr())
                    .await
            }
        };
        let context = match taken {
            Ok(context) => context,
            Err(e) => {
                if video.queues == 0 {
                    self.stop_video(p, held, v).await?;
                }
                return Err(e);
            }
        };
        video.queues = video.queues.saturating_add(1);
        p.vram_zero(block.at(OFF_FENCE), PAGE_SIZE as usize);
        self.core.hdp.flush(p);
        space.note_video_queue_added(context);
        Ok(VideoQueue {
            block,
            seq: 0,
            context,
        })
    }

    /// A context no space holds, pointed at the tables at `root`.
    async fn take_video_context<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Video>,
        v: &impl VideoDoor,
        root: u64,
    ) -> Result<MmhubContext, Error> {
        let context = v.ring(held, VideoRing::take_context)?;
        let ips = &self.core.props.ips;
        let pointed = self.hub(p, held, async |_| {
            gmc12::point_mmhub_context(p, ips, context, root).await
        });
        if let Err(e) = pointed.await {
            v.ring(held, |ring| ring.free_context(context));
            return Err(e);
        }
        Ok(context)
    }

    pub fn submit_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Part>>,
        v: &impl VideoDoor,
        queue: &mut VideoQueue,
        ibs: &[IndirectBuffer],
    ) -> Result<u64, Error> {
        self.live()?;
        v.ring(held, |ring| queue.submit(p, ring, ibs))
    }

    pub fn submit_work<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Part>>,
        v: &impl VideoDoor,
        work: &mut Work,
        ibs: &[IndirectBuffer],
    ) -> Result<u64, Error> {
        match work {
            Work::Graphics(ring) => self.submit(p, ring, ibs),
            Work::Video(queue) => self.submit_video(p, held, v, queue, ibs),
        }
    }

    pub async fn destroy_work<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
        work: Work,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        match work {
            Work::Graphics(ring) => {
                (self.destroy_gfx_queue(p, held, v, ring.into_queue(), space)).await
            }
            Work::Video(queue) => self.destroy_video_queue(p, held, v, queue, space).await,
        }
    }

    pub async fn pump_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
    ) -> Result<bool, Error> {
        self.live()?;
        match vcn5::pump(p, held, v).await {
            Ok(runs) => Ok(runs),
            Err(hung) => self.video_hung(p, held, v, hung).await,
        }
    }

    pub async fn video_hung<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Video>>,
        v: &impl VideoDoor,
        hung: Hung,
    ) -> Result<bool, Error> {
        self.live()?;
        let mut video = self.video.take(p, held).await;
        let (video, held) = video.parts();
        self.fail_video(p, held, video, v, hung).await?;
        Ok(false)
    }

    async fn fail_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Video>,
        video: &Video,
        v: &impl VideoDoor,
        hung: Hung,
    ) -> Result<(), Error> {
        let Some(vcn) = v.ring(held, |ring| ring.fail(p, hung)) else {
            return Ok(());
        };
        p.log(
            LogLevel::Error,
            format_args!(
                "video job hung, and its block is powered down: {}",
                hung.why
            ),
        );
        let ips = &self.core.props.ips;
        let res = self.smu(p, held, async |smu| vcn.kill(p, ips, smu).await);
        match res.await {
            Ok(block) if video.queues == 0 => {
                self.books(held, |books| books.vram.free_block(block));
                v.ring(held, VideoRing::mark_off);
                Ok(())
            }
            Ok(block) => {
                v.ring(held, |ring| ring.park(block));
                Ok(())
            }
            Err(e) => Err(self.end(e)),
        }
    }

    /// Keep watching while this returns true, even after the last queue closes.
    pub async fn watch_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Video>>,
        v: &impl VideoDoor,
        elapsed_ms: u32,
    ) -> Result<bool, Error> {
        self.live()?;
        let mut video = self.video.take(p, held).await;
        let (video, held) = video.parts();
        if video.queues == 0 && v.ring(held, |r| r.is_down()) {
            self.stop_video(p, held, v).await?;
        }
        if video.queues == 0 && v.ring(held, |r| r.running()) {
            if video.idle.watched((), elapsed_ms) < VIDEO_IDLE_MS {
                return Ok(true);
            }
            self.stop_video(p, held, v).await?;
        }
        if v.ring(held, |r| r.is_off()) {
            return Ok(false);
        }
        let hung = match v.ring(held, |ring| ring.watch(p, elapsed_ms)) {
            Err(hung) => Err(hung),
            Ok(Pumped::Draining(drain)) => drain.wait(p, held, v).await,
            Ok(Pumped::Running) => return Ok(true),
            Ok(Pumped::Idle) => Ok(()),
        };
        if let Err(hung) = hung {
            self.fail_video(p, held, video, v, hung).await?;
        }
        if v.ring(held, |r| r.down()) {
            self.wake_video(p, held, video, v).await?;
        }
        match vcn5::pump(p, held, v).await {
            Ok(runs) => Ok(runs),
            Err(hung) => {
                self.fail_video(p, held, video, v, hung).await?;
                Ok(true)
            }
        }
    }

    /// Flush what the video block read through `context`, if one is given,
    /// with no job on the ring: the one that runs may be reading through
    /// any space's tables.
    async fn flush_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<level::Video>,
        video: &Video,
        v: &impl VideoDoor,
        context: Option<MmhubContext>,
    ) -> Result<(), Error> {
        let still = v.ring(held, VideoRing::still);
        if let Some(drain) = still
            && let Err(hung) = drain.wait(p, held, v).await
        {
            self.fail_video(p, held, video, v, hung).await?;
        }
        if let Some(context) = context {
            let ips = &self.core.props.ips;
            self.hub(p, held, async |_| {
                gmc12::flush_mmhub_tlb(p, ips, context.mask()).await
            })
            .await?;
        }
        if still.is_some() {
            v.ring(held, |ring| ring.release(p));
        }
        Ok(())
    }

    pub async fn destroy_video_queue<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
        queue: VideoQueue,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        let unmapped = self.destroy_video_queue_unmapped(p, held, v, queue, space);
        let block = unmapped.await?;
        self.books(held, |books| books.vram.free_block(block));
        Ok(())
    }

    pub async fn destroy_video_queue_unmapped<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Video>>,
        v: &impl VideoDoor,
        queue: VideoQueue,
        space: &mut AddressSpace,
    ) -> Result<VramBlock, Error> {
        let mut video = self.video.take(p, held).await;
        let (video, held) = video.parts();
        v.ring(held, |ring| ring.forget(queue.block));
        if !self.ended() {
            let last = space.is_last_video_queue();
            let context = space.video_context().filter(|_| last);
            self.flush_video(p, held, video, v, context)
                .await
                .map_err(|e| self.end(e))?;
        }
        if let Some(context) = space.note_video_queue_removed() {
            v.ring(held, |ring| ring.free_context(context));
        }
        video.queues = video.queues.saturating_sub(1);
        video.idle = Stood::UNSEEN;
        if video.queues == 0 && v.ring(held, |r| r.is_down()) {
            self.stop_video(p, held, v).await?;
        }
        Ok(queue.block)
    }

    pub fn irq_handler(&self) -> IrqHandler {
        self.irq
    }

    pub fn plugged<P: Platform>(&self, p: &P, index: usize) -> Result<bool, Error> {
        let connector = self.core.connector(index)?;
        dcn4::plugged(p, &self.core.props.ips, &connector)
    }

    pub async fn aux<'a, P: Platform>(
        &'a self,
        p: &'a P,
        index: usize,
    ) -> Result<impl Channel + 'a, Error> {
        self.core.aux(p, index).await
    }

    pub fn phy_stands<P: Platform>(&self, p: &P, index: usize) -> Result<bool, Error> {
        let connector = self.core.connector(index)?;
        Ok(link::lanes(p, &self.core.props.ips, &connector)?.is_some())
    }

    pub async fn train_link<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Display>>,
        index: usize,
        caps: &Caps,
        link: Link,
    ) -> Result<Drive, Error> {
        self.live()?;
        let connector = self.core.connector(index)?;
        let ips = &self.core.props.ips;
        let mut screen = self.core.screen.take(p, held).await;
        let micro = require_micro(&mut screen.micro)?;
        let mut aux = Aux::open(p, ips, &connector).await?;
        link::enable(p, ips, micro, &connector, link).await?;
        caps::power_up(&mut aux).await?;
        link::train(p, ips, micro, &connector, &mut aux, caps, link).await
    }

    pub async fn link_holds<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Display>>,
        index: usize,
        link: Link,
    ) -> Result<bool, Error> {
        self.live()?;
        let connector = self.core.connector(index)?;
        let _screen = self.core.screen.take(p, held).await;
        if link::lanes(p, &self.core.props.ips, &connector)?.is_none() {
            return Ok(false);
        }
        let mut aux = Aux::open(p, &self.core.props.ips, &connector).await?;
        train::holds(&mut aux, link).await
    }

    pub async fn drop_link<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Display>>,
        index: usize,
    ) -> Result<(), Error> {
        self.live()?;
        let connector = self.core.connector(index)?;
        let ips = &self.core.props.ips;
        let mut screen = self.core.screen.take(p, held).await;
        let sleep = if dcn4::plugged(p, ips, &connector)? {
            async {
                let mut aux = Aux::open(p, ips, &connector).await?;
                caps::power_down(&mut aux).await
            }
            .await
        } else {
            Ok(())
        };
        let micro = require_micro(&mut screen.micro)?;
        let off = link::disable(p, ips, micro, &connector).await;
        off.and(sleep)
    }

    pub fn plugs(&self) -> Plugs {
        self.plugs
    }

    #[inline(never)]
    pub fn create_address_space_in_place<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Part>>,
        slot: &mut MaybeUninit<AddressSpace>,
    ) -> Result<(), Error> {
        self.live()?;
        let gmc = &self.core.gmc;
        self.books(held, |books| {
            let pasid = books.pasids.alloc()?;
            let Books {
                vram,
                carver,
                pasids,
            } = books;
            AddressSpace::init_in_place(slot, p, gmc, vram, carver, pasid)
                .inspect_err(|_| pasids.free(pasid))
        })
    }

    /// Whether the device has ended: the scheduler refused a command or
    /// never answered one, a queue hung (`watch`), or the core found the
    /// card's memory or its own books not as it left them. What the gpu can
    /// still reach is then unknown, so nothing is ever handed out again:
    /// every call that would hand something out, or ask the card for
    /// anything, is refused until the host resets the card. What is given
    /// back to an ended device is simply never reused.
    pub fn ended(&self) -> bool {
        self.end.ended()
    }

    pub fn cause(&self) -> Option<Error> {
        self.end.why()
    }

    /// Reading moves the command processor's packet logs on, so a host reads
    /// it where it would show it, not to look.
    pub async fn state<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Video>>,
        v: &impl VideoDoor,
    ) -> State {
        let mut video = self.video.take(p, held).await;
        let (_, held) = video.parts();
        let blocks = if v.ring(held, |r| r.running()) {
            state::VCN_POWERED
        } else {
            state::GC_POWERED
        };
        self.core.state_over(p, self.cause(), blocks)
    }

    pub fn queue_state<P: Platform>(&self, p: &P, space: &AddressSpace, work: &Work) -> QueueState {
        QueueState {
            pasid: space.pasid,
            video: matches!(work, Work::Video(_)),
            submitted: work.submitted(),
            done: work.completed(p),
            stood_ms: match work {
                Work::Graphics(ring) => ring.stood_ms(),
                Work::Video(_) => None,
            },
        }
    }

    pub fn log_state<P: Platform>(&self, p: &P, heading: fmt::Arguments<'_>, state: &State) {
        self.core.log_state(p, heading, state);
    }

    fn live(&self) -> Result<(), Error> {
        if self.ended() {
            return Err(ErrorKind::Lost.at("card, which ended earlier", 0u8, 0u8));
        }
        Ok(())
    }

    /// End the device over `e`, which is what the caller then returns.
    pub(crate) fn end(&self, e: Error) -> Error {
        self.end.tell(e);
        e
    }

    /// Allocate `count` 2 MiB blocks, wherever they are free or adjacent in
    /// vram when `contiguous`, and map them in order at one new va in
    /// `space`. The page tables are the record of which blocks they are
    /// (`AddressSpace::mapped_block`).
    ///
    /// Everything that can be refused is asked first, and a refusal leaves
    /// nothing behind but tables that hold nothing. Past that the call
    /// fails only as the device ends.
    pub async fn alloc_and_map<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        space: &mut AddressSpace,
        count: u32,
        contiguous: bool,
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.live()?;
        let va = space.reserve_va(count as usize)?;
        self.books(held, |books| {
            let run = space
                .ensure_tables(
                    p,
                    &mut books.vram,
                    &mut books.carver,
                    self.core.hdp,
                    va,
                    count as usize,
                )
                .and_then(|()| reserve_blocks(books, count, contiguous));
            let run = match run {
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
                    None => books.vram.alloc_block().map_err(|e| self.end(e))?,
                };
                space
                    .map_block(p, va + i as u64 * BLOCK_SIZE, block, mtype)
                    .map_err(|e| self.end(e))?;
            }
            Ok(())
        })?;
        self.show_mappings(p, held, space).await?;
        Ok(va)
    }

    /// Let the gpu see the entries just written for `space`.
    async fn show_mappings<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Hub>>,
        space: &AddressSpace,
    ) -> Result<(), Error> {
        self.core.hdp.flush(p);
        let gmc = &self.core.gmc;
        self.hub(p, held, async |mes| {
            mes.invalidate(p, gmc, space.pasid).await
        })
        .await
    }

    /// Unmap and free `count` blocks mapped from `va`, which the page tables
    /// name. If the unmap fails the device has ended and the blocks are not
    /// freed, so the gpu can never reach a block handed out again.
    pub async fn unmap_and_free<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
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
                    .mapped_block(p, at)?
                    .ok_or(ErrorKind::InvalidArgument.at("mapped block at va", at, 0u8))?;
            }
            self.unmap(p, held, v, space, from, batch).await?;
            self.free_blocks(held, &blocks[..batch as usize]);
            done += batch;
        }
        Ok(())
    }

    /// Take `out.len()` free blocks, adjacent in vram when `contiguous`, as
    /// a surface the display scans out must be.
    pub fn alloc_blocks(
        &self,
        held: &mut Token<impl Before<level::Part>>,
        out: &mut [VramBlock],
        contiguous: bool,
    ) -> Result<(), Error> {
        self.live()?;
        self.books(held, |books| {
            let free = books.vram.free_blocks();
            let count = u32::try_from(out.len()).ok().filter(|&n| n <= free).ok_or(
                ErrorKind::OutOfVram
                    .at("free vram blocks", 0u8, free)
                    .want(out.len()),
            )?;
            if contiguous {
                let first = books.vram.alloc_contiguous(count)?;
                for (i, b) in out.iter_mut().enumerate() {
                    *b = VramBlock(first.0 + i as u32);
                }
                return Ok(());
            }
            for slot in out {
                // The free count said these were to be had.
                *slot = books.vram.alloc_block().map_err(|e| self.end(e))?;
            }
            Ok(())
        })
    }

    /// Give `blocks` back, which no space maps any more.
    pub fn free_blocks(&self, held: &mut Token<impl Before<level::Part>>, blocks: &[VramBlock]) {
        self.books(held, |books| {
            for &b in blocks {
                books.vram.free_block(b);
            }
        });
    }

    /// Map `blocks`, which the caller holds, in order at one new va in
    /// `space`. Refused, it leaves nothing behind; past that it fails only
    /// as the device ends.
    pub async fn map<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        space: &mut AddressSpace,
        blocks: &[VramBlock],
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.live()?;
        let va = space.reserve_va(blocks.len())?;
        let tables = self.books(held, |books| {
            space.ensure_tables(
                p,
                &mut books.vram,
                &mut books.carver,
                self.core.hdp,
                va,
                blocks.len(),
            )
        });
        if let Err(e) = tables {
            space.release_va(va, blocks.len());
            return Err(e);
        }
        for (i, &block) in blocks.iter().enumerate() {
            let at = va.saturating_add((i as u64).saturating_mul(BLOCK_SIZE));
            space
                .map_block(p, at, block, mtype)
                .map_err(|e| self.end(e))?;
        }
        self.show_mappings(p, held, space).await?;
        Ok(va)
    }

    /// Map the host pages `runs` names, in order, at one new va. The core
    /// owns none of this memory: the caller keeps every page backed until
    /// `unmap` returns or a reset finishes.
    pub async fn map_bus<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        space: &mut AddressSpace,
        runs: &[BusRun],
        perms: PagePerms,
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.live()?;
        let (slots, ptbs_needed) = validate_bus_runs(runs)?;
        let va = space.reserve_va(slots)?;
        let ready = self.books(held, |books| {
            space.ensure_tables(
                p,
                &mut books.vram,
                &mut books.carver,
                self.core.hdp,
                va,
                slots,
            )?;
            let avail = books.carver.available_pages(&books.vram);
            if avail < ptbs_needed {
                return Err(ErrorKind::OutOfVram
                    .at("ptb pages", 0u8, avail)
                    .want(ptbs_needed));
            }
            Ok(())
        });
        if let Err(e) = ready {
            space.release_va(va, slots);
            return Err(e);
        }
        let mut cursor = BusCursor::new(runs);
        for s in 0..slots {
            let slot_va = va.wrapping_add((s as u64).wrapping_mul(BLOCK_SIZE));
            let mapped = match cursor.take_huge() {
                Some(bus) => space.map_leaf(p, slot_va, Frame::Bus(bus), perms, mtype),
                None => {
                    let ptb = self
                        .books(held, |books| books.carver.alloc_page(&mut books.vram))
                        .map_err(|e| self.end(e))?;
                    let pages = core::iter::from_fn(|| cursor.next_page())
                        .map(|bus| Some((Frame::Bus(bus), perms)));
                    space.map_table(p, slot_va, ptb, mtype, pages)
                }
            };
            mapped.map_err(|e| self.end(e))?;
        }
        self.show_mappings(p, held, space).await?;
        Ok(va)
    }

    pub async fn unmap<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
        space: &mut AddressSpace,
        va: u64,
        count: u32,
    ) -> Result<(), Error> {
        self.live()?;
        check_block_span(va, count as usize)?;
        self.revoke(p, held, v, space, Revoke { va, left: count })
            .await
            .map_err(|e| self.end(e))
    }

    /// Take `range` out of `space`, a batch at a time: its entries cleared
    /// with the queues suspended, and forgotten by both hubs before its
    /// tables and its va are given back.
    async fn revoke<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
        space: &mut AddressSpace,
        mut range: Revoke,
    ) -> Result<(), Error> {
        let gmc = &self.core.gmc;
        while range.left != 0 {
            let mut retired = List::<Page, FREE_BATCH>::new(Page::holding(0));
            let suspended = space.has_active_queues();
            self.hub(p, held, async |mes| {
                if suspended {
                    mes.suspend(p, gmc, 0, 0).await?;
                }
                self.clear_mappings(p, mes, space, range, &mut retired)
                    .await?;
                if suspended {
                    mes.resume(p, gmc, 0, 0).await?;
                }
                Ok(())
            })
            .await?;
            if let Some(context) = space.video_context() {
                let mut video = self.video.take(p, held).await;
                let (video, held) = video.parts();
                self.flush_video(p, held, video, v, Some(context)).await?;
            }
            self.books(held, |books| {
                for &ptb in retired.as_slice() {
                    books.carver.free_page(&mut books.vram, ptb);
                }
            });
            space.release_va(range.va, range.batch());
            range = Revoke {
                va: range.va.wrapping_add(range.batch() as u64 * BLOCK_SIZE),
                left: range.left - range.batch() as u32,
            };
        }
        Ok(())
    }

    async fn clear_mappings<P: Platform>(
        &self,
        p: &P,
        mes: &mut MesContext,
        space: &AddressSpace,
        range: Revoke,
        retired: &mut List<Page, FREE_BATCH>,
    ) -> Result<(), Error> {
        for i in 0..range.batch() {
            if let Some(ptb) = space.mapped_ptb(p, range.va.wrapping_add(i as u64 * BLOCK_SIZE))? {
                retired.push(ptb);
            }
        }
        space.clear_entries(p, range.va, range.batch())?;
        self.core.hdp.flush(p);
        mes.invalidate(p, &self.core.gmc, space.pasid).await
    }

    pub async fn create_gfx_queue<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        space: &mut AddressSpace,
        slot: u32,
    ) -> Result<GfxQueue, Error> {
        self.create_user_queue(p, held, space, QueueKind::Graphics, slot)
            .await
    }

    pub async fn create_user_queue<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        space: &mut AddressSpace,
        kind: QueueKind,
        slot: u32,
    ) -> Result<GfxQueue, Error> {
        self.live()?;
        let block = self.books(held, |books| books.vram.alloc_block())?;
        let made = self.create_user_queue_with_block(p, held, space, kind, slot, block);
        made.await
            .inspect_err(|_| self.books(held, |books| books.vram.free_block(block)))
    }

    pub async fn create_gfx_queue_with_block<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        space: &mut AddressSpace,
        slot: u32,
        block: VramBlock,
    ) -> Result<GfxQueue, Error> {
        self.create_user_queue_with_block(p, held, space, QueueKind::Graphics, slot, block)
            .await
    }

    /// Map caller-owned `block` into `space` as a queue's, and have the
    /// scheduler run it. Refused, it leaves nothing behind and `block` is
    /// the caller's as before. Past that it fails only as the device ends.
    pub async fn create_user_queue_with_block<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        space: &mut AddressSpace,
        kind: QueueKind,
        slot: u32,
        block: VramBlock,
    ) -> Result<GfxQueue, Error> {
        self.live()?;
        let hdp = self.core.hdp;
        let laid = self.books(held, |books| {
            GfxQueue::lay_out(
                p,
                &mut books.vram,
                &mut books.carver,
                hdp,
                space,
                QueueSpec {
                    kind,
                    slot,
                    mem_block: block,
                },
            )
        })?;
        let gmc = &self.core.gmc;
        laid.map(p, gmc, space).map_err(|e| self.end(e))?;
        self.hub(p, held, async |mes| laid.register(p, gmc, mes, space).await)
            .await
    }

    pub fn fault_held<P: Platform>(&self, p: &P) -> bool {
        gmc12::fault_held(p, &self.core.props.ips)
    }

    pub async fn destroy_gfx_queue<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
        queue: GfxQueue,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        let unmapped = self.destroy_gfx_queue_unmapped(p, held, v, queue, space);
        let block = unmapped.await?;
        self.books(held, |books| books.vram.free_block(block));
        Ok(())
    }

    pub async fn destroy_gfx_queue_unmapped<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
        queue: GfxQueue,
        space: &mut AddressSpace,
    ) -> Result<VramBlock, Error> {
        let gmc = &self.core.gmc;
        let removed = self.hub(p, held, async |mes| queue.remove(p, gmc, mes, space).await);
        let removed = removed.await?;
        self.unmap(p, held, v, space, removed.base_va, 1).await?;
        self.live()?;
        Ok(self.books(held, |books| {
            removed.release(&mut books.vram, &mut books.carver)
        }))
    }

    /// A queue walks its space's tables, so a space with queues is not
    /// taken apart: that is refused, unless the device has ended, which
    /// hands nothing out again.
    #[inline(never)]
    pub fn destroy_address_space_in_place<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Part>>,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        if (space.has_active_queues() || space.has_video_queues()) && !self.ended() {
            return Err(ErrorKind::InvalidArgument.at(
                "queues of the address space",
                space.pasid,
                0u8,
            ));
        }
        let ended = self.ended();
        self.books(held, |books| {
            if !ended {
                space.release_ptbs(p, &mut books.vram, &mut books.carver);
            }
            books.pasids.free(core::mem::take(&mut space.pasid));
            space.destroy_in_place(&mut books.vram, &mut books.carver);
        });
        Ok(())
    }

    /// Stop what the card shows and reaches, for a host that is about to
    /// reset or power off the machine: the lit display ends, the card is
    /// taken off the bus, and the device is ended. Nothing is reset; a card
    /// found still running is reset at the next bring-up.
    pub async fn halt<P: Platform>(&mut self, p: &P) -> Result<(), Error> {
        self.core.darken(p).await;
        self.end(ErrorKind::Lost.at("card, halted by its host", 0u8, 0u8));
        nbif6::set_bus_master(p, false)
    }

    /// Leave the card as power-on does and drop the device in place without
    /// moving it on the stack.
    ///
    /// # Safety
    /// `slot` must have been initialized by `bring_up_in_place` and must be
    /// treated as uninitialized after this call returns.
    pub async unsafe fn shutdown_in_place<P: Platform>(
        slot: &mut MaybeUninit<Self>,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
    ) -> Result<(), Error> {
        // SAFETY: the caller's.
        unsafe {
            let res = slot.assume_init_mut().teardown(p, held, v).await;
            core::ptr::drop_in_place(slot.as_mut_ptr());
            res
        }
    }

    /// Leave the card running and lit for the next build to take over, and
    /// drop the device in place; on `Err` it has been shut down instead.
    ///
    /// # Safety
    /// As for `shutdown_in_place`.
    pub async unsafe fn handoff_in_place<P: Platform>(
        slot: &mut MaybeUninit<Self>,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
    ) -> Result<(), Error> {
        // SAFETY: the caller's.
        unsafe {
            let res = slot.assume_init_mut().handoff_or_teardown(p, held, v).await;
            core::ptr::drop_in_place(slot.as_mut_ptr());
            res
        }
    }

    async fn handoff_or_teardown<P: Platform>(
        &mut self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
    ) -> Result<(), Error> {
        if let Err(e) = self.handoff_body(p, held, v).await {
            if let Err(t) = self.teardown(p, held, v).await {
                p.log(
                    LogLevel::Error,
                    format_args!("shutdown after failed handoff: {t}"),
                );
            }
            return Err(e);
        }
        Ok(())
    }

    async fn handoff_body<P: Platform>(
        &mut self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
    ) -> Result<(), Error> {
        self.live()?;
        {
            let mut video = self.video.take(p, held).await;
            let (_, held) = video.parts();
            self.stop_video(p, held, v).await?;
        }
        self.stop_micro(p, held).await?;
        let arena = Arena::at(self.core.props.vram_size_bytes);
        self.plugs.watch(&PlatformIrqIo(p), false);
        ih7::stop(p, &self.core.props.ips)?;
        let scratch_phys = self
            .core
            .gmc
            .vram_to_phys(arena.page(ARENA_PAGE_OWN).offset());
        gmc12::set_dummy_page(p, &self.core.props.ips, scratch_phys)?;

        self.core.leave_handoff(p, arena);
        self.core.free_dummy(p);
        Ok(())
    }

    async fn teardown<P: Platform>(
        &mut self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
    ) -> Result<(), Error> {
        // Only reset can reclaim a block still in use by the PSP.
        {
            let mut video = self.video.take(p, held).await;
            let (_, held) = video.parts();
            if v.ring(held, |r| r.running())
                && let Err(e) = self.stop_video(p, held, v).await
            {
                p.log(
                    LogLevel::Error,
                    format_args!("video block at shutdown: {e}"),
                );
            }
        }
        self.core.screen.get_mut().micro = None;
        self.core.shutdown_core(p, true).await
    }
}

#[derive(Clone, Copy)]
pub struct Showing {
    pub pipe: Option<Pipe>,
    pub scan: Option<Scan>,
    pub lit: Display,
}

/// The last of a mapping that can be refused: the tables that lead to it,
/// and the blocks, taken now if they must be adjacent and counted if not.
fn reserve_blocks(
    books: &mut Books,
    count: u32,
    contiguous: bool,
) -> Result<Option<VramBlock>, Error> {
    if contiguous {
        return books.vram.alloc_contiguous(count).map(Some);
    }
    if count > books.vram.free_blocks() {
        return Err(ErrorKind::OutOfVram
            .at("free vram blocks", 0u8, books.vram.free_blocks())
            .want(count));
    }
    Ok(None)
}

impl<R: RawLock> VideoDoor for Lock<level::Part, VideoRing, R> {
    fn ring<K: Before<level::Part>, U>(
        &self,
        held: &mut Token<K>,
        f: impl FnOnce(&mut VideoRing) -> U,
    ) -> U {
        self.with(held, |ring, _| f(ring))
    }
}

impl<P: Host> Device<P> {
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
        // SAFETY: `platform` is written before it is borrowed, and `whole` is
        // a disjoint `MaybeUninit`-compatible field of `*ptr`.
        let (p, whole) = unsafe {
            (&raw mut (*ptr).platform).write(platform);
            (&raw mut (*ptr).video).write(Lock::new(VideoRing::new()));
            (
                &(*ptr).platform,
                &mut *(&raw mut (*ptr).whole).cast::<MaybeUninit<Whole>>(),
            )
        };
        let res = block(p, Whole::bring_up_in_place(whole, p));
        if res.is_err() {
            // SAFETY: only `(*ptr).platform` and `(*ptr).video` are
            // initialized on `Err`.
            unsafe {
                core::ptr::drop_in_place(&raw mut (*ptr).video);
                core::ptr::drop_in_place(&raw mut (*ptr).platform);
            }
        }
        res
    }

    fn run<T>(
        &mut self,
        task: impl AsyncFnOnce(&P, &Whole, &Lock<level::Part, VideoRing, Solo>, &mut Token<Free>) -> T,
    ) -> T {
        let Self {
            platform,
            whole,
            video,
        } = self;
        enter(platform, |p, free| block(p, task(p, whole, video, free)))
    }

    pub fn props(&self) -> &DeviceProps {
        self.whole.props()
    }

    pub fn platform(&self) -> &P {
        &self.platform
    }

    pub fn platform_mut(&mut self) -> &mut P {
        &mut self.platform
    }

    pub fn free_vram_bytes(&mut self) -> u64 {
        self.run(async |_, whole, _, free| whole.free_vram_bytes(free))
    }

    pub fn found(&self) -> Found {
        self.whole.found()
    }

    pub fn flush_hdp(&self) {
        self.whole.flush_hdp(&self.platform);
    }

    pub fn display(&mut self) -> Showing {
        self.run(async |p, whole, _, free| whole.display(p, free).await)
    }

    pub fn pipe(&mut self) -> Result<Pipe, Error> {
        (self.display().pipe).ok_or(ErrorKind::Unsupported.at("a lit pipe", 0u8, 0u8))
    }

    pub fn flip(&mut self, vram_offset: u64, pitch_bytes: u32) -> Result<(), Error> {
        let pipe = self.pipe()?;
        pipe.flip(
            &self.platform,
            &self.whole.props().ips,
            vram_offset,
            pitch_bytes,
        )
    }

    pub fn cursor(&mut self, at: Option<CursorAt>) -> Result<(), Error> {
        let pipe = self.pipe()?;
        pipe.cursor(&self.platform, &self.whole.props().ips, at)
    }

    pub fn shows(&mut self, vram_offset: u64) -> Result<bool, Error> {
        let pipe = self.pipe()?;
        pipe.shows(&self.platform, &self.whole.props().ips, vram_offset)
    }

    pub fn edid(&mut self, into: &mut [u8]) -> Result<usize, Error> {
        self.run(async |p, whole, _, free| whole.edid(p, free, into).await)
    }

    pub fn takes(&mut self, mode: &Mode) -> Result<(), Error> {
        self.run(async |p, whole, _, free| whole.takes(p, free, mode).await)
    }

    pub fn settle_display(&mut self, shown: Option<(&Mode, Scanout)>) -> Result<bool, Error> {
        self.run(async |p, whole, _, free| whole.settle_display(p, free, shown).await.0)
    }

    pub fn display_connector(&self) -> Result<usize, Error> {
        self.whole.display_connector()
    }

    pub fn submit(&self, ring: &mut Ring, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        self.whole.submit(&self.platform, ring, ibs)
    }

    pub fn watch(&mut self, ring: &mut Ring, elapsed_ms: u32) -> Result<bool, Error> {
        self.run(async |p, whole, _, free| whole.watch(p, free, ring, elapsed_ms).await)
    }

    pub fn read_metrics(&mut self) -> Result<SmuMetrics, Error> {
        self.run(async |p, whole, _, free| whole.read_metrics(p, free).await)
    }

    pub fn ensure_video(&mut self) -> Result<(), Error> {
        self.run(async |p, whole, v, free| whole.ensure_video(p, free, v).await)
    }

    pub fn start_micro(&mut self) -> Result<(), Error> {
        self.run(async |p, whole, _, free| whole.start_micro(p, free).await)
    }

    pub fn stop_micro(&mut self) -> Result<(), Error> {
        self.run(async |p, whole, _, free| whole.stop_micro(p, free).await)
    }

    pub fn probe_micro(&mut self) -> Result<Probe, Error> {
        self.run(async |p, whole, _, free| whole.probe_micro(p, free).await)
    }

    pub fn create_video_queue(&mut self, space: &mut AddressSpace) -> Result<VideoQueue, Error> {
        self.run(async |p, whole, v, free| whole.create_video_queue(p, free, v, space).await)
    }

    pub fn create_video_queue_with_block(
        &mut self,
        space: &mut AddressSpace,
        block: VramBlock,
    ) -> Result<VideoQueue, Error> {
        self.run(async |p, whole, v, free| {
            (whole.create_video_queue_with_block(p, free, v, space, block)).await
        })
    }

    pub fn submit_video(
        &mut self,
        queue: &mut VideoQueue,
        ibs: &[IndirectBuffer],
    ) -> Result<u64, Error> {
        self.run(async |p, whole, v, free| whole.submit_video(p, free, v, queue, ibs))
    }

    pub fn submit_work(&mut self, work: &mut Work, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        self.run(async |p, whole, v, free| whole.submit_work(p, free, v, work, ibs))
    }

    pub fn destroy_work(&mut self, work: Work, space: &mut AddressSpace) -> Result<(), Error> {
        self.run(async |p, whole, v, free| whole.destroy_work(p, free, v, work, space).await)
    }

    pub fn pump_video(&mut self) -> Result<bool, Error> {
        self.run(async |p, whole, v, free| whole.pump_video(p, free, v).await)
    }

    pub fn watch_video(&mut self, elapsed_ms: u32) -> Result<bool, Error> {
        self.run(async |p, whole, v, free| whole.watch_video(p, free, v, elapsed_ms).await)
    }

    pub fn video_hung(&mut self, queue: &VideoQueue) -> bool {
        self.run(async |_, _, v, free| v.ring(free, |ring| ring.hung(queue.block)))
    }

    #[cfg(test)]
    pub(crate) fn video_hung_report(&mut self, hung: Hung) -> Result<bool, Error> {
        self.run(async |p, whole, v, free| whole.video_hung(p, free, v, hung).await)
    }

    pub fn destroy_video_queue(
        &mut self,
        queue: VideoQueue,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        self.run(async |p, whole, v, free| {
            (whole.destroy_video_queue(p, free, v, queue, space)).await
        })
    }

    pub fn destroy_video_queue_unmapped(
        &mut self,
        queue: VideoQueue,
        space: &mut AddressSpace,
    ) -> Result<VramBlock, Error> {
        self.run(async |p, whole, v, free| {
            (whole.destroy_video_queue_unmapped(p, free, v, queue, space)).await
        })
    }

    pub fn irq_handler(&self) -> IrqHandler {
        self.whole.irq_handler()
    }

    pub fn plugged(&self, index: usize) -> Result<bool, Error> {
        self.whole.plugged(&self.platform, index)
    }

    pub fn aux(&mut self, index: usize) -> Result<impl Channel + '_, Error> {
        block(&self.platform, self.whole.aux(&self.platform, index))
    }

    pub fn phy_stands(&self, index: usize) -> Result<bool, Error> {
        self.whole.phy_stands(&self.platform, index)
    }

    pub fn train_link(&mut self, index: usize, caps: &Caps, link: Link) -> Result<Drive, Error> {
        self.run(async |p, whole, _, free| whole.train_link(p, free, index, caps, link).await)
    }

    pub fn link_holds(&mut self, index: usize, link: Link) -> Result<bool, Error> {
        self.run(async |p, whole, _, free| whole.link_holds(p, free, index, link).await)
    }

    pub fn drop_link(&mut self, index: usize) -> Result<(), Error> {
        self.run(async |p, whole, _, free| whole.drop_link(p, free, index).await)
    }

    pub fn scan(&mut self) -> Option<Scan> {
        self.display().scan
    }

    pub fn plugs(&self) -> Plugs {
        self.whole.plugs()
    }

    pub fn create_address_space(&mut self) -> Result<AddressSpace, Error> {
        let mut slot = MaybeUninit::uninit();
        self.create_address_space_in_place(&mut slot)?;
        // SAFETY: `create_address_space_in_place` initialized `slot` on `Ok(())`.
        Ok(unsafe { slot.assume_init() })
    }

    pub fn create_address_space_in_place(
        &mut self,
        slot: &mut MaybeUninit<AddressSpace>,
    ) -> Result<(), Error> {
        self.run(async |p, whole, _, free| whole.create_address_space_in_place(p, free, slot))
    }

    pub fn ended(&self) -> bool {
        self.whole.ended()
    }

    pub fn cause(&self) -> Option<Error> {
        self.whole.cause()
    }

    pub fn state(&mut self) -> State {
        self.run(async |p, whole, v, free| whole.state(p, free, v).await)
    }

    pub fn queue_state(&self, space: &AddressSpace, work: &Work) -> QueueState {
        self.whole.queue_state(&self.platform, space, work)
    }

    pub fn log_state(&self, heading: fmt::Arguments<'_>, state: &State) {
        self.whole.log_state(&self.platform, heading, state);
    }

    pub fn alloc_and_map(
        &mut self,
        space: &mut AddressSpace,
        count: u32,
        contiguous: bool,
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.run(async |p, whole, _, free| {
            (whole.alloc_and_map(p, free, space, count, contiguous, mtype)).await
        })
    }

    pub fn unmap_and_free(
        &mut self,
        space: &mut AddressSpace,
        va: u64,
        count: u32,
    ) -> Result<(), Error> {
        self.run(async |p, whole, v, free| {
            (whole.unmap_and_free(p, free, v, space, va, count)).await
        })
    }

    pub fn alloc_blocks(&mut self, out: &mut [VramBlock], contiguous: bool) -> Result<(), Error> {
        self.run(async |_, whole, _, free| whole.alloc_blocks(free, out, contiguous))
    }

    pub fn free_blocks(&mut self, blocks: &[VramBlock]) {
        self.run(async |_, whole, _, free| whole.free_blocks(free, blocks));
    }

    pub fn map(
        &mut self,
        space: &mut AddressSpace,
        blocks: &[VramBlock],
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.run(async |p, whole, _, free| whole.map(p, free, space, blocks, mtype).await)
    }

    pub fn map_bus(
        &mut self,
        space: &mut AddressSpace,
        runs: &[BusRun],
        perms: PagePerms,
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.run(async |p, whole, _, free| {
            (whole.map_bus(p, free, space, runs, perms, mtype)).await
        })
    }

    pub fn unmap(&mut self, space: &mut AddressSpace, va: u64, count: u32) -> Result<(), Error> {
        self.run(async |p, whole, v, free| whole.unmap(p, free, v, space, va, count).await)
    }

    pub fn create_gfx_queue(
        &mut self,
        space: &mut AddressSpace,
        slot: u32,
    ) -> Result<GfxQueue, Error> {
        self.run(async |p, whole, _, free| whole.create_gfx_queue(p, free, space, slot).await)
    }

    pub fn create_compute_queue(
        &mut self,
        space: &mut AddressSpace,
        slot: u32,
    ) -> Result<GfxQueue, Error> {
        self.run(async |p, whole, _, free| {
            (whole.create_user_queue(p, free, space, QueueKind::Compute, slot)).await
        })
    }

    pub fn create_gfx_queue_with_block(
        &mut self,
        space: &mut AddressSpace,
        slot: u32,
        mem_block: VramBlock,
    ) -> Result<GfxQueue, Error> {
        self.run(async |p, whole, _, free| {
            (whole.create_gfx_queue_with_block(p, free, space, slot, mem_block)).await
        })
    }

    pub fn fault_held(&self) -> bool {
        self.whole.fault_held(&self.platform)
    }

    pub fn destroy_gfx_queue(
        &mut self,
        queue: GfxQueue,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        self.run(async |p, whole, v, free| {
            (whole.destroy_gfx_queue(p, free, v, queue, space)).await
        })
    }

    pub fn destroy_gfx_queue_unmapped(
        &mut self,
        queue: GfxQueue,
        space: &mut AddressSpace,
    ) -> Result<VramBlock, Error> {
        self.run(async |p, whole, v, free| {
            (whole.destroy_gfx_queue_unmapped(p, free, v, queue, space)).await
        })
    }

    pub fn destroy_address_space(&mut self, mut space: AddressSpace) -> Result<(), Error> {
        self.destroy_address_space_in_place(&mut space)
    }

    pub fn destroy_address_space_in_place(
        &mut self,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        self.run(async |p, whole, _, free| whole.destroy_address_space_in_place(p, free, space))
    }

    /// End the whole by `end`, with the platform and the video ring beside it.
    fn end_with(
        &mut self,
        end: impl AsyncFnOnce(
            &mut Whole,
            &P,
            &Lock<level::Part, VideoRing, Solo>,
            &mut Token<Free>,
        ) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let Self {
            platform,
            whole,
            video,
        } = self;
        enter(platform, |p, free| block(p, end(whole, p, video, free)))
    }

    pub fn shutdown(mut self) -> Result<P, Error> {
        self.end_with(async |whole, p, v, free| whole.teardown(p, free, v).await)?;
        Ok(self.platform)
    }

    pub fn handoff(mut self) -> Result<P, Error> {
        self.end_with(async |whole, p, v, free| whole.handoff_or_teardown(p, free, v).await)?;
        Ok(self.platform)
    }

    pub(crate) fn shutdown_logging(mut self, what: &str) {
        if let Err(t) = self.end_with(async |whole, p, v, free| whole.teardown(p, free, v).await) {
            self.platform
                .log(LogLevel::Error, format_args!("{what}: {t}"));
        }
    }

    pub fn halt(&mut self) -> Result<(), Error> {
        self.end_with(async |whole, p, _, _| whole.halt(p).await)
    }

    /// # Safety
    /// `slot` must have been initialized by `bring_up_in_place` and must be
    /// treated as uninitialized after this call returns.
    pub unsafe fn shutdown_in_place(slot: &mut MaybeUninit<Self>) -> Result<(), Error> {
        // SAFETY: the caller's.
        unsafe {
            Self::end_in_place(slot, async |whole, p, v, free| {
                Whole::shutdown_in_place(whole, p, free, v).await
            })
        }
    }

    /// # Safety
    /// As for `shutdown_in_place`.
    pub unsafe fn handoff_in_place(slot: &mut MaybeUninit<Self>) -> Result<(), Error> {
        // SAFETY: the caller's.
        unsafe {
            Self::end_in_place(slot, async |whole, p, v, free| {
                Whole::handoff_in_place(whole, p, free, v).await
            })
        }
    }

    /// # Safety
    /// As for `shutdown_in_place`.
    #[inline(never)]
    unsafe fn end_in_place(
        slot: &mut MaybeUninit<Self>,
        end: impl AsyncFnOnce(
            &mut MaybeUninit<Whole>,
            &P,
            &Lock<level::Part, VideoRing, Solo>,
            &mut Token<Free>,
        ) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let ptr = slot.as_mut_ptr();
        // SAFETY: the caller's: `slot` is initialized, its fields are
        // disjoint, and it is not used after.
        unsafe {
            let whole = &mut *(&raw mut (*ptr).whole).cast::<MaybeUninit<Whole>>();
            let (platform, video) = (&mut (*ptr).platform, &(*ptr).video);
            let res = enter(platform, |p, free| block(p, end(whole, p, video, free)));
            core::ptr::drop_in_place(&raw mut (*ptr).video);
            core::ptr::drop_in_place(&raw mut (*ptr).platform);
            res
        }
    }
}

impl<R: RawLock> Core<R> {
    fn connector(&self, index: usize) -> Result<Connector, Error> {
        let connectors = self.props.connectors.as_slice();
        connectors.get(index).copied().ok_or(
            ErrorKind::InvalidArgument
                .at("connector index", 0u8, index)
                .want(connectors.len()),
        )
    }

    async fn aux<'a, P: Platform>(&'a self, p: &'a P, index: usize) -> Result<Aux<'a, P>, Error> {
        let connector = self.connector(index)?;
        Aux::open(p, &self.props.ips, &connector).await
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

    fn refresh_display<P: Platform>(&self, p: &P, screen: &mut Screen) {
        screen.refresh(p, &self.props, &self.gmc, self.route);
    }

    /// The route of the first displayport a monitor is plugged into, else
    /// of the first displayport.
    fn display_route<P: Platform>(&self, p: &P) -> Option<Route> {
        let ips = &self.props.ips;
        let mut ports = (self.props.connectors.as_slice().iter())
            .filter(|c| c.kind == ConnectorKind::DisplayPort);
        let first = ports.clone().next();
        let plugged = ports.find(|c| dcn4::plugged(p, ips, c).unwrap_or(false));
        plugged.or(first).map(|c| Route::of(c.phy))
    }

    fn state_over<P: Platform>(&self, p: &P, cause: Option<Error>, blocks: usize) -> State {
        let blocks = if self.props.ips.entries().is_empty() {
            0
        } else {
            blocks
        };
        State::read(p, &self.props.ips, cause, blocks)
    }

    fn log_state<P: Platform>(&self, p: &P, heading: fmt::Arguments<'_>, state: &State) {
        p.log(LogLevel::Error, heading);
        for line in state.lines() {
            p.log(LogLevel::Error, format_args!("{line}"));
        }
    }

    async fn darken<P: Platform>(&mut self, p: &P) {
        let screen = self.screen.get_mut();
        screen.scan = None;
        if !core::mem::take(&mut screen.lit).lit {
            return;
        }
        if let Err(e) = self.end_display(p).await {
            p.log(
                LogLevel::Warn,
                format_args!("the lit display was not ended cleanly: {e}"),
            );
        }
    }

    /// The dark plan short of the phy, which needs the microcontroller: a step
    /// runs only once those it needs are done.
    async fn end_display<P: Platform>(&mut self, p: &P) -> Result<(), Error> {
        let route = self.route()?;
        dcn4::blank_picture(p, &self.props.ips, route).await?;
        dcn4::stop_stream(p, &self.props.ips, route).await?;
        let slept = async {
            let c = self.display_connector()?;
            caps::power_down(&mut self.aux(p, c).await?).await
        }
        .await;
        dcn4::stop_timing(p, &self.props.ips, route).await?;
        slept
    }

    async fn shutdown_core<P: Platform>(&mut self, p: &P, needs_reset: bool) -> Result<(), Error> {
        self.darken(p).await;
        self.route = None;
        let reset = if needs_reset {
            smu14::mode1_reset(p, &self.props.ips).await
        } else {
            Ok(())
        };
        self.free_dummy(p);
        reset
    }

    fn free_dummy<P: Platform>(&mut self, p: &P) {
        let dummy = core::mem::replace(&mut self.dummy_dma, DmaBuf::empty());
        p.dma_free(dummy);
    }

    fn leave_handoff<P: Platform>(&self, p: &P, arena: Arena) {
        let record = arena.handoff_page();
        p.vram_write64(record.at(0), HANDOFF_MAGIC);
        p.vram_write64(record.at(8), self.handoff_hash);
        self.hdp.flush(p);
    }

    fn take_handoff<P: Platform>(&mut self, p: &P, arena: Arena) -> Result<Option<u64>, Error> {
        let record = arena.handoff_page();
        if p.vram_read64(record.at(0)) != HANDOFF_MAGIC {
            return Ok(None);
        }
        let hash = p.vram_read64(record.at(8));
        p.vram_write64(record.at(0), 0);
        self.hdp = Hdp::find(&self.props.ips)?;
        self.hdp.flush(p);
        Ok(Some(hash))
    }

    async fn settle_display<P: Platform>(&mut self, p: &P, arena: Arena) -> Result<(), Error> {
        dcn4::guard_bus(p, &self.props.ips);
        let lit = dcn4::lit_route(p, &self.props.ips);
        self.route = lit.or_else(|| self.display_route(p));
        let screen = self.screen.get_mut();
        screen.refresh(p, &self.props, &self.gmc, self.route);
        let shown = screen.lit;
        if shown.lit && arena.overlaps_surface(shown.surface) {
            self.darken(p).await;
        } else if let Some(route) = lit {
            dcn4::adopt(p, &self.props.ips, route).await?;
        }
        init_vram_reservations(&mut self.books.get_mut().vram, &self.props, arena)
    }
}

impl<'a, P: Platform, R: RawLock> BringUp<'a, P, R, Discovery> {
    async fn run(
        self,
        subs: Subsystems<'_>,
    ) -> Result<BringUp<'a, P, R, MesStarted>, FailedBringUp<'a, R>> {
        let p = self.p;
        let mut staging = match p.scratch_alloc(FW_STAGING_BYTES).await {
            Ok(s) => s,
            Err(e) => return Err(self.fail(e)),
        };
        let dummy_dma = match p.dma_alloc(PAGE_SIZE as usize, PAGE_SIZE as usize).await {
            Ok(d) => d,
            Err(e) => {
                p.scratch_free(staging);
                return Err(self.fail(e));
            }
        };
        if let Err(e) = dummy_dma.zero(0, PAGE_SIZE as usize) {
            p.dma_free(dummy_dma);
            p.scratch_free(staging);
            return Err(self.fail(e));
        }
        self.core.dummy_dma = dummy_dma;

        let res = self.run_stages(&mut staging, subs).await;
        match res {
            Ok(done) => {
                p.scratch_free(staging);
                Ok(done)
            }
            Err(failed) => {
                p.scratch_free(staging);
                Err(failed)
            }
        }
    }

    async fn run_stages(
        self,
        staging: &mut ScratchBuf,
        subs: Subsystems<'_>,
    ) -> Result<BringUp<'a, P, R, MesStarted>, FailedBringUp<'a, R>> {
        let p = self.p;
        let always_on = self.discover_and_check(staging).await?;
        let done = match always_on.try_adopt(staging, subs).await? {
            AdoptOutcome::Adopted(done) => done,
            AdoptOutcome::Cold(always_on, subs) => {
                let gc = always_on
                    .reset_if_sos_alive(staging)
                    .await?
                    .bring_up_always_on(staging, subs.psp, subs.smu, subs.plugs)
                    .await?;
                gc.up
                    .bring_up_gc_ih_mes(gc.fw_out, gc.arena, gc.own, gc.plugs, subs.irq, subs.mes)
                    .await?
            }
        };
        p.log(
            LogLevel::Info,
            format_args!(
                "bring-up complete{}: {} MiB VRAM ({} MiB free), GFXCLK {}..{} MHz, UCLK {}..{} MHz, MES sched=0x{:x} kiq=0x{:x}",
                if done.core.found == Found::HandedOff { " (adopted)" } else { "" },
                done.core.props.vram_size_bytes >> 20,
                done.core.books.get_mut().vram.free_bytes() >> 20,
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

    async fn discover_and_check(
        self,
        staging: &mut ScratchBuf,
    ) -> Result<BringUp<'a, P, R, AlwaysOn>, FailedBringUp<'a, R>> {
        let p = self.p;
        if let Err(e) = discover_into(p, staging, &mut self.core.props)
            .await
            .and_then(|()| check_supported_device(&self.core.props))
        {
            return Err(self.fail(e));
        }
        Ok(self.advance())
    }
}

struct GcReady<'a, P: Platform, R: RawLock> {
    up: BringUp<'a, P, R, GcPowered>,
    fw_out: FwLoadOut,
    arena: Arena,
    own: OwnPages,
    plugs: Plugs,
}

enum AdoptOutcome<'a, 'b, P: Platform, R: RawLock> {
    Adopted(BringUp<'a, P, R, MesStarted>),
    Cold(BringUp<'a, P, R, AlwaysOn>, Subsystems<'b>),
}

impl<'a, P: Platform, R: RawLock> BringUp<'a, P, R, AlwaysOn> {
    async fn try_adopt<'b>(
        self,
        staging: &mut ScratchBuf,
        mut subs: Subsystems<'b>,
    ) -> Result<AdoptOutcome<'a, 'b, P, R>, FailedBringUp<'a, R>> {
        let p = self.p;
        let alive = match psp14::is_sos_alive(p, &self.core.props.ips) {
            Ok(a) => a,
            Err(e) => return Err(self.fail(e)),
        };
        if !alive {
            return Ok(AdoptOutcome::Cold(self, subs));
        }
        let arena = Arena::at(self.core.props.vram_size_bytes);
        let recorded = match self.core.take_handoff(p, arena) {
            Ok(Some(hash)) => hash,
            Ok(None) => return Ok(AdoptOutcome::Cold(self, subs)),
            Err(e) => return Err(self.fail(e)),
        };
        let fw = match hash_bring_up_firmware(p, staging, &self.core.props).await {
            Ok(fw) => fw,
            Err(_) => return Ok(AdoptOutcome::Cold(self, subs)),
        };
        if recorded != fw.hash {
            p.log(
                LogLevel::Info,
                format_args!("handoff hash mismatch; falling back to mode1 reset"),
            );
            return Ok(AdoptOutcome::Cold(self, subs));
        }
        match self.core.adopt_body(p, staging, fw, &mut subs).await {
            Ok(true) => {}
            Ok(false) => {
                p.log(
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
    async fn reset_if_sos_alive(
        self,
        staging: &mut ScratchBuf,
    ) -> Result<BringUp<'a, P, R, AlwaysOn>, FailedBringUp<'a, R>> {
        let p = self.p;
        let alive = match psp14::is_sos_alive(p, &self.core.props.ips) {
            Ok(a) => a,
            Err(e) => return Err(self.fail(e)),
        };
        if !alive {
            return Ok(self);
        }
        p.log(
            LogLevel::Info,
            format_args!("psp sOS already alive (MPASP C2PMSG_81 != 0); issuing mode1 reset"),
        );
        let reset = self.advance::<Discovery>();
        if let Err(e) = smu14::mode1_reset(p, &reset.core.props.ips).await {
            return Err(reset.fail(e));
        }
        reset.core.found = Found::Running;
        reset.discover_and_check(staging).await
    }

    async fn bring_up_always_on(
        self,
        staging: &mut ScratchBuf,
        psp_slot: &mut MaybeUninit<PspContext>,
        smu_slot: &mut MaybeUninit<SmuState>,
        plugs_slot: &mut MaybeUninit<Plugs>,
    ) -> Result<GcReady<'a, P, R>, FailedBringUp<'a, R>> {
        let p = self.p;
        match self
            .core
            .bring_up_always_on_body(p, staging, psp_slot, smu_slot, plugs_slot)
            .await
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

impl<'a, P: Platform, R: RawLock> BringUp<'a, P, R, GcPowered> {
    async fn bring_up_gc_ih_mes(
        self,
        fw_out: FwLoadOut,
        arena: Arena,
        own: OwnPages,
        plugs: Plugs,
        irq_slot: &mut MaybeUninit<IrqHandler>,
        mes_slot: &mut MaybeUninit<MesContext>,
    ) -> Result<BringUp<'a, P, R, MesStarted>, FailedBringUp<'a, R>> {
        let p = self.p;
        if let Err(e) = self
            .core
            .bring_up_gc_and_ih(p, fw_out, arena, own, plugs, irq_slot)
            .await
        {
            return Err(self.fail(e));
        }
        let mes_started = self.advance::<MesStarted>();
        if let Err(e) = mes_started
            .core
            .bring_up_mes(p, fw_out, arena, mes_slot)
            .await
        {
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

impl<R: RawLock> Core<R> {
    async fn adopt_body<P: Platform>(
        &mut self,
        p: &P,
        staging: &mut ScratchBuf,
        fw: HashedFirmware,
        subs: &mut Subsystems<'_>,
    ) -> Result<bool, Error> {
        let arena = Arena::at(self.props.vram_size_bytes);
        let ips = &self.props.ips;
        self.gmc = gmc12::probe_aperture(p, ips, self.props.vram_size_bytes)?;
        let Some(mut psp) = PspContext::adopt(p, ips, &self.gmc, arena.psp_backing())? else {
            return Ok(false);
        };
        let Some(mes) = MesContext::adopt(p, ips, &self.gmc, arena.mes_pipes())? else {
            return Ok(false);
        };

        self.props.psp_sos_version = fw.psp_ucode_version;
        let reserves = psp
            .query_fw_reserves_for_ver(p, &self.props.ips, &self.gmc, fw.psp_sos_version)
            .await?;
        subs.psp.write(psp);
        self.handoff_hash = fw.hash;

        read_connectors(p, staging, &mut self.props)?;
        let plugs = dcn4::plugs(&self.props.ips, self.props.connectors.as_slice())?;
        subs.plugs.write(plugs);

        self.settle_display(p, arena).await?;
        reserve_fw_regions(&mut self.books.get_mut().vram, arena, reserves)?;

        gmc12::set_dummy_page(p, &self.props.ips, self.dummy_dma.device_addr)?;
        gmc12::adopt_invalidation(p, &self.props.ips)?;

        let smu_init = smu14::adopt(p, &self.props.ips, arena.smu_table()).await?;
        subs.smu.write(smu_init.smu);
        self.props.smu_version = smu_init.version;
        self.props.clocks = smu_init.clocks;

        self.read_gc_config(p)?;
        self.start_interrupts(p, arena, plugs, &mut *subs.irq)?;

        self.props.mes_sched_version = mes.sched_version;
        self.props.mes_kiq_version = mes.kiq_version;
        subs.mes.write(mes);
        Ok(true)
    }

    async fn bring_up_always_on_body<P: Platform>(
        &mut self,
        p: &P,
        staging: &mut ScratchBuf,
        psp_slot: &mut MaybeUninit<PspContext>,
        smu_slot: &mut MaybeUninit<SmuState>,
        plugs_slot: &mut MaybeUninit<Plugs>,
    ) -> Result<AlwaysOnOut, Error> {
        nbif6::init(p, &self.props.ips)?;
        read_connectors(p, staging, &mut self.props)?;
        let plugs = dcn4::plugs(&self.props.ips, self.props.connectors.as_slice())?;
        plugs_slot.write(plugs);
        self.hdp = Hdp::find(&self.props.ips)?;
        self.gmc = gmc12::probe_aperture(p, &self.props.ips, self.props.vram_size_bytes)?;
        let arena = Arena::at(self.props.vram_size_bytes);
        self.settle_display(p, arena).await?;

        let own = OwnPages::init(p, arena);

        gmc12::init_mmhub(
            p,
            &self.props.ips,
            &self.gmc,
            own.scratch,
            own.vmid0_pt,
            self.dummy_dma.device_addr,
        )
        .await?;

        let mut hasher = HandoffHasher::for_layout(self.props.vram_size_bytes);
        let (mut psp, sos_name) = boot_psp_package(
            p,
            staging,
            &mut self.props,
            &self.gmc,
            &mut self.books.get_mut().vram,
            arena,
            &mut hasher,
        )
        .await?;
        let fw_out =
            load_ip_firmware_table(p, staging, &self.props, &self.gmc, &mut psp, &mut hasher)
                .await?;
        self.handoff_hash = hasher.finish();
        psp.autoload_rlc(p, &self.props.ips, &self.gmc).await?;
        load_psp_reg_list(
            p,
            staging,
            &self.props.ips,
            &self.gmc,
            &mut psp,
            sos_name.as_str(),
        )
        .await?;
        psp_slot.write(psp);

        let smu_init =
            smu14::init_and_enable_dpm(p, &self.props.ips, &self.gmc, own.smu_table).await?;
        smu_slot.write(smu_init.smu);
        self.props.smu_version = smu_init.version;
        self.props.clocks = smu_init.clocks;

        gc12::wait_rlc_autoload(p, &self.props.ips).await?;
        Ok(AlwaysOnOut {
            fw_out,
            arena,
            own,
            plugs,
        })
    }

    async fn bring_up_gc_and_ih<P: Platform>(
        &mut self,
        p: &P,
        fw_out: FwLoadOut,
        arena: Arena,
        own: OwnPages,
        plugs: Plugs,
        irq_slot: &mut MaybeUninit<IrqHandler>,
    ) -> Result<(), Error> {
        self.read_gc_config(p)?;
        let rev_strap = nbif6::read_rev_id(p, &self.props.ips)?;
        gc12::init_golden_and_constants(p, &self.props.ips, rev_strap)?;
        gc12::init_csb(p, &self.props.ips, &self.gmc, own.csb)?;
        gc12::config_rs64(p, &self.props.ips, fw_out.rs64)?;
        gmc12::init_gfxhub(
            p,
            &self.props.ips,
            &self.gmc,
            own.scratch,
            own.vmid0_pt,
            self.dummy_dma.device_addr,
        )
        .await?;
        gc12::finish_init(p, &self.props.ips).await?;
        self.start_interrupts(p, arena, plugs, irq_slot)
    }

    fn read_gc_config<P: Platform>(&mut self, p: &P) -> Result<(), Error> {
        let ips = &self.props.ips;
        self.props.gc.gb_addr_config = gc12::read_gb_addr_config(p, ips)?;
        self.props.gc.conformant_trunc_coord = gc12::read_conformant_trunc_coord(p, ips)?;
        Ok(())
    }

    fn start_interrupts<P: Platform>(
        &mut self,
        p: &P,
        arena: Arena,
        plugs: Plugs,
        irq_slot: &mut MaybeUninit<IrqHandler>,
    ) -> Result<(), Error> {
        let ips = &self.props.ips;
        nbif6::init_ih_control(p, ips, self.dummy_dma.device_addr)?;
        irq_slot.write(ih7::init(p, ips, &self.gmc, arena.ih_pages())?);
        gc12::watch_fences(p, ips)?;
        gc12::reserve_graphics_waves(p, ips)?;
        if let Some(scan) = self.screen.get_mut().scan {
            scan.watch_flips(&PlatformIrqIo(p));
        }
        plugs.watch(&PlatformIrqIo(p), true);
        Ok(())
    }

    async fn bring_up_mes<P: Platform>(
        &mut self,
        p: &P,
        fw_out: FwLoadOut,
        arena: Arena,
        mes_slot: &mut MaybeUninit<MesContext>,
    ) -> Result<(), Error> {
        let mes = MesContext::init(
            p,
            &self.props.ips,
            &self.gmc,
            arena.mes_pipes(),
            fw_out.mes_uc_start,
        )
        .await?;
        self.props.mes_sched_version = mes.sched_version;
        self.props.mes_kiq_version = mes.kiq_version;
        mes_slot.write(mes);

        // amdgpu gates gfx clocks at late init, once every engine is up.
        gc12::enable_clock_gating(
            p,
            &self.props.ips,
            self.props.ips.find(SDMA1_HWID, 0).is_some(),
        )
        .await
    }
}

#[derive(Clone, Copy, Default)]
struct FwLoadOut {
    rs64: Rs64StartAddrs,
    mes_uc_start: u64,
}

async fn discover_into<P: Platform>(
    p: &P,
    staging: &mut ScratchBuf,
    props: &mut DeviceProps,
) -> Result<(), Error> {
    let buf = staging.as_mut_slice(16 * 1024)?;
    discover_device(p, buf, props).await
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
async fn hash_bring_up_firmware<P: Platform>(
    p: &P,
    staging: &mut ScratchBuf,
    props: &DeviceProps,
) -> Result<HashedFirmware, Error> {
    let mut hasher = HandoffHasher::for_layout(props.vram_size_bytes);
    let sos_name = sos_name(&props.ips)?;
    let sos_len = load_fw_into(p, staging, sos_name.as_str()).await?;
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
        let len = load_fw_into(p, staging, name.as_str()).await?;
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

async fn boot_psp_package<P: Platform>(
    p: &P,
    staging: &mut ScratchBuf,
    props: &mut DeviceProps,
    gmc: &GmcConfig,
    vram: &mut BlockAllocator,
    arena: Arena,
    hasher: &mut HandoffHasher,
) -> Result<(PspContext, FwName), Error> {
    let sos_name = sos_name(&props.ips)?;
    let sos_len = load_fw_into(p, staging, sos_name.as_str()).await?;
    let blob = staging.as_mut_slice(sos_len)?;
    hasher.mix_blob(sos_name.as_str(), blob);
    let pkg = PspPackage::parse(blob)?;
    props.psp_sos_version = pkg.common.ucode_version;
    let (psp, reserves) =
        PspContext::start(p, &props.ips, gmc, arena.psp_backing(), blob, &pkg).await?;
    reserve_fw_regions(vram, arena, reserves)?;
    Ok((psp, sos_name))
}

async fn load_psp_reg_list<P: Platform>(
    p: &P,
    staging: &mut ScratchBuf,
    ips: &IpTable,
    gmc: &GmcConfig,
    psp: &mut PspContext,
    sos_name: &str,
) -> Result<(), Error> {
    let sos_len = load_fw_into(p, staging, sos_name).await?;
    let sos_slice = staging.as_mut_slice(sos_len)?;
    let sos_pkg = PspPackage::parse(sos_slice)?;
    psp.load_reg_list(p, ips, gmc, sos_slice, &sos_pkg).await
}

async fn load_ip_firmware_table<P: Platform>(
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
        let len = load_fw_into(p, staging, name.as_str()).await?;
        let blob = staging.as_mut_slice(len)?;
        hasher.mix_blob(name.as_str(), blob);
        dispatch_fw_step(p, &props.ips, gmc, psp, step.kind, blob, &mut out).await?;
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

async fn load_fw_into<P: Platform>(
    p: &P,
    staging: &mut ScratchBuf,
    name: &str,
) -> Result<usize, Error> {
    let len = staging.len();
    let dst = staging.as_mut_slice(len)?;
    let res = p.load_firmware(name, dst).await;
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

struct DisplayPipe<'a, P: Platform, R: RawLock> {
    whole: &'a Whole<R>,
    held: &'a mut Token<level::Display>,
    screen: &'a mut Screen,
    p: &'a P,
    connector: Connector,
    route: Route,
    surface: Option<Scanout>,
}

impl<P: Platform, R: RawLock> DisplayPipe<'_, P, R> {
    async fn with_micro<T>(
        &mut self,
        f: impl AsyncFnOnce(&P, &IpTable, &mut Micro) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let micro = self.whole.micro(self.p, self.held, self.screen).await?;
        f(self.p, &self.whole.core.props.ips, micro).await
    }
}

impl<P: Platform, R: RawLock> DisplayBlock for DisplayPipe<'_, P, R> {
    type Aux<'a>
        = Aux<'a, P>
    where
        Self: 'a;

    fn plugged(&mut self) -> Result<bool, Error> {
        dcn4::plugged(self.p, &self.whole.core.props.ips, &self.connector)
    }

    async fn aux(&mut self) -> Result<Aux<'_, P>, Error> {
        Aux::open(self.p, &self.whole.core.props.ips, &self.connector).await
    }

    fn timing_mode(&mut self) -> Result<Option<Mode>, Error> {
        dcn4::timing_mode(self.p, &self.whole.core.props.ips, self.route)
    }

    fn picture(&mut self) -> Result<Picture, Error> {
        dcn4::picture(self.p, &self.whole.core.props.ips, self.route)
    }

    fn stream_on(&mut self) -> Result<bool, Error> {
        dcn4::stream_on(self.p, &self.whole.core.props.ips, self.route)
    }

    fn phy_lanes(&mut self) -> Result<Option<u8>, Error> {
        link::lanes(self.p, &self.whole.core.props.ips, &self.connector)
    }

    fn phy_trained(&mut self) -> Result<bool, Error> {
        link::training_complete(self.p, &self.whole.core.props.ips, &self.connector)
    }

    /// A reset leaves the pipe gated and the block's clocks free to stop
    /// (`DMU_CLK_CNTL`); the microcontroller sets the block up as it boots,
    /// as amdgpu boots it first, so it starts before the pipe powers up.
    async fn start_timing(&mut self, mode: &Mode) -> Result<(), Error> {
        if dcn4::gated(self.p, &self.whole.core.props.ips, self.route)? {
            (self.whole).micro(self.p, self.held, self.screen).await?;
        }
        dcn4::start_timing(self.p, &self.whole.core.props.ips, self.route, mode).await
    }

    async fn stop_timing(&mut self) -> Result<(), Error> {
        dcn4::stop_timing(self.p, &self.whole.core.props.ips, self.route).await
    }

    async fn blank_picture(&mut self) -> Result<(), Error> {
        dcn4::blank_picture(self.p, &self.whole.core.props.ips, self.route).await
    }

    fn show_picture(&mut self) -> Result<(), Error> {
        let s = self.surface.ok_or(ErrorKind::InvalidArgument.at(
            "a surface to show",
            self.route.be,
            0u8,
        ))?;
        let mc_addr = self.whole.core.gmc.vram_to_mc(s.vram_offset);
        let (p, ips) = (self.p, &self.whole.core.props.ips);
        dcn4::show_picture(p, ips, self.route, mc_addr, s.pitch_bytes)
    }

    async fn start_stream(&mut self, mode: &Mode, link: Link) -> Result<(), Error> {
        let (p, ips) = (self.p, &self.whole.core.props.ips);
        dcn4::start_stream(p, ips, self.route, mode, link.lane_mbps).await
    }

    async fn stop_stream(&mut self) -> Result<(), Error> {
        dcn4::stop_stream(self.p, &self.whole.core.props.ips, self.route).await
    }

    async fn enable_phy(&mut self, link: Link) -> Result<(), Error> {
        let c = self.connector;
        self.with_micro(async |p, ips, micro| link::enable(p, ips, micro, &c, link).await)
            .await
    }

    async fn disable_phy(&mut self) -> Result<(), Error> {
        let (c, route) = (self.connector, self.route);
        self.with_micro(async |p, ips, micro| {
            link::disable(p, ips, micro, &c).await?;
            dcn4::disable_stream_encoder(p, ips, route)
        })
        .await
    }

    async fn train_link(&mut self, caps: &Caps, link: Link) -> Result<(), Error> {
        let c = self.connector;
        self.with_micro(async |p, ips, micro| {
            let mut aux = Aux::open(p, ips, &c).await?;
            link::train(p, ips, micro, &c, &mut aux, caps, link)
                .await
                .map(|_| ())
        })
        .await
    }
}
