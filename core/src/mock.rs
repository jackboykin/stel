use std::alloc::Layout;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::string::String;
use std::vec::Vec;
use std::{fmt, format, vec};

use super::dcn::v4_1_0_regs as dcn;
use super::discovery_defs::{DISCOVERY_TMR_OFFSET, MMMP0_SMN_C2PMSG_33, MMRCC_CONFIG_MEMSIZE};
use super::error::{Error, ErrorKind};
use super::gc::v12_0_regs as gc;
use super::gmc::{gfxhub_v12_0_regs as gh, mmhub_v4_1_0_regs as mh};
use super::ledger::{Event, Ledger};
use super::mem::{BLOCK_SIZE, VramAt, VramBlock};
use super::mes::v12_api_defs::MES_QUEUE_TYPE_COMPUTE;
use super::nbif::v6_3_1_regs as nbif;
use super::platform::{Barrier, DmaBuf, Driver, LogLevel, Platform, ScratchBuf};
use super::psp::gfx_if_defs::MBOX_READY_FLAG;
use super::psp::v14_0_regs as psp_r;
use super::reg::{Reg, RegAt};
use super::smu::v14_0_2_defs::SMU_METRICS_SIZE;
use super::smuio::v14_0_2_regs as smuio;
use super::step::{Resume, Until};
use super::vm_defs::{AMDGPU_PTE_READABLE, AMDGPU_PTE_VALID, AMDGPU_PTE_WRITEABLE};

/// A register's address on the mock's card, settled as the mock is built:
/// a register whose base the mock does not list does not compile.
macro_rules! reg_addr {
    ($bases:expr, $reg:expr $(,)?) => {
        const {
            match $reg.at($bases) {
                Some(at) => at.dword(),
                None => panic!("the mock lists no base for the register"),
            }
        }
    };
}

mod aux;
mod choice;
mod firmware;
mod hpd;
mod ih;
mod micro;
mod model;
mod scan;
pub mod sink;
mod staging;
mod tlb;
mod torn;
mod vcn;

pub use choice::{Choice, What, Which, draw};
pub use micro::{MICRO_CAPS, MICRO_VERSION};
#[cfg(test)]
pub(crate) use model::S_BRANCH_TO_ITSELF;
pub use tlb::{Reach, Target, Walker};

/// What runs the shaders the model's command processor launches. It is told
/// each packet the processor meets and does not carry out itself, in the
/// order the queue holds them, with the memory of the queue's address space.
pub trait Shaders {
    fn packet(
        &mut self,
        queue: usize,
        opcode: u32,
        body: &[u32],
        mem: &mut dyn GpuMemory,
    ) -> Result<(), Stopped>;
}

pub enum Stopped {
    /// A shader that never ends: its queue hangs there.
    Endless,
    /// The model notes the first such, runs no more shaders until that is
    /// taken, and goes on with the rest.
    Unmodelled(std::string::String),
}

/// A queue's memory by gpu address, through its page tables as the card
/// walks them. `Err` is the first address that does not translate.
pub trait GpuMemory {
    fn read(&self, va: u64, out: &mut [u8]) -> Result<(), u64>;
    fn write(&mut self, va: u64, data: &[u8]) -> Result<(), u64>;
}

pub const MOCK_VRAM_BYTES: usize = 128 * 1024 * 1024;
pub const MOCK_MC_BASE: u64 = 0x0000_0080_0000_0000;
/// A physical VRAM offset past 4 GiB (`MMMC_VM_FB_OFFSET << 24`) so dropping
/// `fb_offset` from VM PT bases/PDEs or adding it to `mc_base` immediately fails tests.
pub const MOCK_FB_OFFSET: u64 = 0x110 << 24;
pub const MOCK_DOORBELL_BAR: u64 = 0x0000_00fc_0000_0000;
const MOCK_FW_RESERVE_BYTES: u64 = 34 * 1024 * 1024;
const MOCK_FW_RESERVE_EXT_BYTES: u64 = 4 * 1024 * 1024;

pub const NAVI48_DISCOVERY: &[u8] = include_bytes!("../testdata/navi48-discovery.bin");
pub const NAVI48_VBIOS: &[u8] = include_bytes!("../testdata/navi48-vbios.bin");
pub const XFA240_EDID: &[u8] = include_bytes!("../testdata/xfa240-edid.bin");
const MOCK_ROM_OFFSET: u32 = 2;

pub const DMU_LIT: &str = include_str!("../testdata/navi48-dmu-lit.txt");
pub const DMU_PHANTOM: &str = include_str!("../testdata/navi48-dmu-phantom.txt");
pub const DMU_WIPED: &str = include_str!("../testdata/navi48-dmu-wiped.txt");

// Register bases as the card's table lists them (and amdgpu's sysfs
// `ip_discovery` reports), kept here apart from the parser so a parser
// that misreads the table addresses registers the oracle never answers.
const BASE_MP0: &[u32] = &[0x0001_6000, 0x0001_6200, 0x0001_ce00, 0x00dc_0000];
const BASE_MP1: &[u32] = BASE_MP0;
const BASE_GC: &[u32] = &[0x0000_1260, 0x0000_a000, 0x0001_c000, 0x0240_2c00];
const BASE_MMHUB: &[u32] = &[0x0001_a000, 0x0240_8800];
const BASE_NBIF: &[u32] = &[
    0x0000_0000,
    0x0000_0014,
    0x0000_0d20,
    0x0001_0400,
    0x0241_b000,
    0x0404_0000,
];
const BASE_VCN: &[u32] = &[0x0000_7800, 0x0000_7e00];
const BASE_SMUIO: &[u32] = &[0x0001_6800, 0x0001_6a00, 0x0240_1000, 0x0344_0000];
const BASE_OSSSYS: &[u32] = &[0x0000_10a0, 0x0240_a000];
const BASE_DMU: &[u32] = &[0x0000_0012, 0x0000_00c0, 0x0000_34c0, 0x0000_9000];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UserQueueInfo {
    pub qtype: u32,
    pub doorbell_dword: u32,
    pub inprocess_prio: u32,
    pub global_prio: u32,
    pub active: bool,
    pub reset: bool,
}

#[derive(Clone, Copy, Default)]
struct MappedUserQueue {
    qtype: u32,
    inprocess_prio: u32,
    global_prio: u32,
    ring_va: u64,
    rptr_va: u64,
    wptr_va: u64,
    eop_va: u64,
    csa_va: u64,
    shadow_va: u64,
    ring_dwords: u64,
    doorbell_dword: u32,
    root_pd_vram: u64,
    /// Where the ring is in vram, as the queue's tables said when it was added.
    ring_vram: Option<u64>,
    rptr_dw: u64,
    wptr_dw: u64,
    ib_rptr: u64,
    active: bool,
    pasid: u16,
    /// A fault stopped the queue.
    faulted: bool,
    waits: bool,
    endless: bool,
    program: u64,
    moved_us: u64,
    /// The scheduler reset it: it runs nothing more.
    reset: bool,
}

#[derive(Clone, Copy)]
struct TraceEntry {
    space: char,
    at: u64,
    val: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RebarRestoreStats {
    pub writes: u32,
    pub written_with_mem_on: bool,
    pub written_after_bar0: bool,
}

#[derive(Clone, Copy)]
struct PspFence {
    at: u64,
    offset: u64,
    value: u32,
}

struct OracleState {
    pci_cfg: [u8; 4096],
    regs: BTreeMap<u32, u32>,
    vram: MockVram,
    /// Dma memory not yet freed, by device address.
    dma: BTreeMap<u64, (*mut u8, Layout)>,
    scratch: BTreeMap<usize, usize>,
    /// A device address freed that was not live.
    dma_freed_dead: Option<u64>,
    dma_freed_reachable: Option<u64>,
    scratch_freed_dead: Option<usize>,
    /// The first bus address the card touched that no live dma memory backs,
    /// and whether it wrote.
    bad_bus_access: core::cell::Cell<Option<(u64, bool)>>,
    next_iova: u64,
    trace: Vec<TraceEntry>,
    choices: choice::Choices,
    /// The first access past the end of vram: the call and where.
    past_vram: Option<(&'static str, u64)>,

    smu_fw_loaded: bool,
    smu_interrupts_ready: bool,
    smu_fw_ready_polls: u32,
    /// The message the smu was handed and has not yet taken up: it answers
    /// while time passes, never as the message is written.
    smu_asked: Option<u32>,
    /// How the driver misused the smu's mailbox, if it did.
    smu_misused: Option<&'static str>,
    aux: [aux::Line; aux::LINES],
    hpd: [hpd::Detector; hpd::DETECTORS],
    hpd_filtering: bool,
    aux_replying: bool,
    rom_at: u32,
    rlc_autoload_triggered: bool,
    rlc_autoloaded: bool,
    gc_touched_before_autoload: bool,
    errors: Vec<String>,
    sh_mem_bases_by_vmid: [Option<u32>; 16],
    rlc_sched_before_mes_enable: bool,
    smu_dpm_mask: u64,
    smu_dram_mc: u64,
    smu_version: u32,
    smu_metrics: Vec<u8>,
    smu_mode1_resets: u32,
    /// The driver has written a register or rung a doorbell since the
    /// card's last reset that went well, or since power-on.
    written: bool,
    scanned_us: u64,
    scan_due: u64,
    dpg_black_active: bool,
    fetching: scan::Fetch,
    last_frame_black: bool,
    smu_dbg_seq: Vec<u8>,
    dal_messages: Vec<u32>,
    reset_sleep_remaining_ms: u32,
    reset_mmio_violated: bool,
    gfxhub_fb_overwritten: bool,

    psp_ring_vram: u64,
    psp_delay_us: u64,
    /// How many times the core has asked for a reset (`Platform::ended`).
    ended_told: u32,
    psp_fence: Option<PspFence>,
    psp_bl_cmds: Vec<u32>,
    psp_loaded_fw: Vec<u32>,

    mes_pipe_ring: [u64; 2],
    mes_pipe_rptr: [u64; 2],
    /// A graphics queue's fault halted the cp, which then lets go of none.
    cp_halted: bool,
    killing: bool,
    kinds_moved_us: [u64; 2],
    mes_waits_since: Option<u64>,
    mes_gives_up_us: u64,
    /// Where each pipe's doorbell last said its commands end.
    mes_pipe_wptr: [u64; 2],
    /// The queues run only when told to, not whenever the cpu waits.
    queues_held: bool,
    /// The queues run as soon as they are rung.
    queues_eager: bool,
    shaders: Option<std::boxed::Box<dyn Shaders>>,
    refused: Option<Refused>,
    mes_pipe_db: [u32; 2],
    mes_opcodes: Vec<(usize, u32)>,
    mes_gfx_hqd_mask: u32,
    mes_compute_hqd_mask: [u32; 2],
    mes_agg_dbs: [u32; 5],
    /// The scheduler firmware has hung: it reads no more commands.
    mes_hung: bool,
    user_queues: Vec<MappedUserQueue>,
    tlb: tlb::Tlb,
    staging: staging::Staging,
    torn: torn::Torn,
    ih: ih::Ih,
    vcn: vcn::Vcn,
    micro: micro::Micro,
    bad_ring_headers: Vec<(u64, u32)>,
    /// The first address the running queue touched and may not, and
    /// whether a fault stopped it.
    fault_va: core::cell::Cell<Option<u64>>,
    fault_stops: core::cell::Cell<bool>,

    shrink_rebar_on_mode1: bool,
    rebar_drift_writable_on_mode1: bool,
    bar0_restored_after_mode1: bool,
    rebar_written_with_mem_on: bool,
    rebar_written_after_bar0: bool,
    rebar_restore_writes: u32,
    /// The card has gone: it reads all ones, takes no write and runs
    /// nothing.
    gone: bool,
    /// It went at a mode1 reset, where the driver must find that out from
    /// config space before it touches a register.
    gone_at_reset: bool,
    mmio_after_lost_reset: bool,
    override_pfp_ver: Option<u32>,
    gpu_clock: u64,
    now_us: u64,
    pixel_pipe_enable: u32,
}

/// The oracle's vram: a shared memory file, so cpu views of scattered blocks
/// are real remappings of the same bytes, as they are of bar0 on the card.
struct MockVram {
    fd: i32,
    ptr: *mut u8,
    len: usize,
}

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_SHARED: i32 = 0x01;
const MAP_PRIVATE: i32 = 0x02;
const MAP_FIXED: i32 = 0x10;
const MAP_ANONYMOUS: i32 = 0x20;

unsafe extern "C" {
    fn memfd_create(name: *const core::ffi::c_char, flags: u32) -> i32;
    fn ftruncate(fd: i32, len: i64) -> i32;
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(addr: *mut core::ffi::c_void, len: usize) -> i32;
}

impl MockVram {
    fn new(len: usize) -> Self {
        // SAFETY: a fresh memory file, sized and mapped whole.
        unsafe {
            let fd = memfd_create(c"stel-mock-vram".as_ptr(), 0);
            assert!(fd >= 0 && ftruncate(fd, len as i64) == 0, "mock vram file");
            let ptr = mmap(
                core::ptr::null_mut(),
                len,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                fd,
                0,
            );
            assert!(ptr as isize != -1, "mock vram map");
            Self { fd, ptr, len }
        }
    }
}

impl Default for MockVram {
    fn default() -> Self {
        Self {
            fd: -1,
            ptr: core::ptr::NonNull::dangling().as_ptr(),
            len: 0,
        }
    }
}

impl core::ops::Deref for MockVram {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        // SAFETY: `ptr` maps `len` bytes for the mock's lifetime.
        unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl core::ops::DerefMut for MockVram {
    fn deref_mut(&mut self) -> &mut [u8] {
        // SAFETY: as above.
        unsafe { core::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

impl Drop for MockVram {
    fn drop(&mut self) {
        if self.fd >= 0 {
            // SAFETY: the mapping and file this value made.
            unsafe {
                munmap(self.ptr.cast(), self.len);
                close(self.fd);
            }
        }
    }
}

unsafe extern "C" {
    fn close(fd: i32) -> i32;
}

impl Default for OracleState {
    fn default() -> Self {
        Self {
            pci_cfg: [0; 4096],
            regs: BTreeMap::new(),
            vram: MockVram::default(),
            dma: BTreeMap::new(),
            scratch: BTreeMap::new(),
            dma_freed_dead: None,
            dma_freed_reachable: None,
            scratch_freed_dead: None,
            bad_bus_access: core::cell::Cell::new(None),
            next_iova: 0,
            trace: Vec::new(),
            choices: choice::Choices::default(),
            past_vram: None,
            smu_fw_loaded: false,
            smu_interrupts_ready: false,
            smu_fw_ready_polls: 0,
            smu_asked: None,
            smu_misused: None,
            aux: Default::default(),
            hpd: Default::default(),
            hpd_filtering: false,
            aux_replying: false,
            rom_at: 0,
            rlc_autoload_triggered: false,
            rlc_autoloaded: false,
            gc_touched_before_autoload: false,
            errors: Vec::new(),
            sh_mem_bases_by_vmid: [None; 16],
            rlc_sched_before_mes_enable: false,
            smu_dpm_mask: 0,
            smu_dram_mc: 0,
            smu_version: 0x0068_5000,
            smu_metrics: vec![0; SMU_METRICS_SIZE],
            smu_mode1_resets: 0,
            written: false,
            scanned_us: 0,
            scan_due: 0,
            dpg_black_active: false,
            fetching: scan::Fetch::default(),
            last_frame_black: false,
            smu_dbg_seq: Vec::new(),
            dal_messages: Vec::new(),
            reset_sleep_remaining_ms: 0,
            reset_mmio_violated: false,
            gfxhub_fb_overwritten: false,
            psp_ring_vram: 0,
            psp_delay_us: 0,
            ended_told: 0,
            psp_fence: None,
            psp_bl_cmds: Vec::new(),
            psp_loaded_fw: Vec::new(),
            mes_pipe_ring: [0; 2],
            mes_pipe_rptr: [0; 2],
            cp_halted: false,
            mes_waits_since: None,
            mes_gives_up_us: 0,
            mes_pipe_wptr: [0; 2],
            queues_eager: false,
            queues_held: false,
            shaders: None,
            refused: None,
            mes_pipe_db: [0; 2],
            mes_opcodes: Vec::new(),
            mes_gfx_hqd_mask: 0,
            mes_compute_hqd_mask: [0; 2],
            mes_agg_dbs: [0; 5],
            killing: false,
            kinds_moved_us: [0; 2],
            mes_hung: false,
            user_queues: Vec::new(),
            tlb: tlb::Tlb::default(),
            staging: staging::Staging::default(),
            torn: torn::Torn::default(),
            ih: ih::Ih::default(),
            vcn: vcn::Vcn::default(),
            micro: micro::Micro::default(),
            fault_va: core::cell::Cell::new(None),
            fault_stops: core::cell::Cell::new(false),
            bad_ring_headers: Vec::new(),
            shrink_rebar_on_mode1: false,
            rebar_drift_writable_on_mode1: false,
            bar0_restored_after_mode1: false,
            rebar_written_with_mem_on: false,
            rebar_written_after_bar0: false,
            rebar_restore_writes: 0,
            gone: false,
            gone_at_reset: false,
            mmio_after_lost_reset: false,
            override_pfp_ver: None,
            gpu_clock: 0,
            now_us: 0,
            pixel_pipe_enable: 0,
        }
    }
}

impl OracleState {
    pub(super) fn refuse(&mut self, why: impl Into<String>) {
        self.refused = Some(Refused {
            why: why.into(),
            video_message: None,
        });
    }

    pub(super) fn refuse_video(&mut self, video_message: Option<u64>, why: impl Into<String>) {
        self.refused.get_or_insert(Refused {
            why: why.into(),
            video_message,
        });
    }
}

pub struct Refused {
    pub why: String,
    pub video_message: Option<u64>,
}

impl OracleState {
    fn dma_ptr(&self, bus: u64, len: usize) -> Option<*mut u8> {
        let (&base, &(ptr, layout)) = self.dma.range(..=bus).next_back()?;
        let off = usize::try_from(bus - base).ok()?;
        if off.checked_add(len).is_some_and(|end| end <= layout.size()) {
            // SAFETY: `ptr` maps `layout.size()` bytes while live in `self.dma`.
            Some(unsafe { ptr.add(off) })
        } else {
            None
        }
    }

    pub(super) fn read_dma_bytes(&self, bus: u64, out: &mut [u8]) -> bool {
        let Some(ptr) = self.dma_ptr(bus, out.len()) else {
            return false;
        };
        // SAFETY: `ptr` spans `out.len()` bytes of a live DMA allocation.
        unsafe { core::ptr::copy_nonoverlapping(ptr, out.as_mut_ptr(), out.len()) };
        true
    }

    pub(super) fn write_dma_bytes(&self, bus: u64, data: &[u8]) -> bool {
        let Some(ptr) = self.dma_ptr(bus, data.len()) else {
            return false;
        };
        // SAFETY: `ptr` spans `data.len()` bytes of a live DMA allocation.
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len()) };
        true
    }
}

#[derive(Clone)]
pub struct MockPlatform {
    state: Rc<RefCell<OracleState>>,
    ledger: Rc<Ledger>,
    resume: Rc<Resume>,
}

/// Where a card's config space begins: its vendor and device ids before it
/// are the host's copy, which vfio goes on answering for a card that has
/// gone (`vfio_pci_config.c`).
const CONFIG_CACHED: usize = 4;

/// More calls than any test makes of the card. A driver that loops without
/// end is stopped here, before the model's record of it fills the machine.
const CALLS_BOUND: usize = 1 << 22;
const ENDLESS: &str = "the driver made more calls than any test asks of the card";

/// The byte at vram offset `offset`, for a test that reaches where the
/// model, not the driver, says something is.
pub fn vram_at(offset: u64) -> VramAt {
    VramBlock::holding(offset).at(offset)
}

impl MockPlatform {
    pub fn dma_alloc(&self, size: usize, align: usize) -> Result<DmaBuf, Error> {
        self.fault("dma_alloc", size as u64)?;
        let align = align.max(4096);
        let alloc_size = size
            .div_ceil(4096)
            .max(1)
            .checked_mul(4096)
            .ok_or(ErrorKind::InvalidArgument.at("mock dma size", size, align))?;
        let layout = Layout::from_size_align(alloc_size, align)
            .ok()
            .filter(|l| l.align() <= BLOCK_SIZE as usize)
            .ok_or(ErrorKind::InvalidArgument.at("mock dma layout", size, align))?;
        // SAFETY: fresh anonymous pages, page aligned and zero, unmapped in
        // `dma_free` by the size kept beside the address.
        let cpu_ptr = unsafe {
            mmap(
                core::ptr::null_mut(),
                layout.size(),
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if cpu_ptr as isize == -1 {
            return Err(ErrorKind::OutOfMemory.at("mock dma alloc", 0u8, size));
        }
        let mut st = self.state.borrow_mut();
        let iova = st.next_iova.div_ceil(align as u64) * align as u64;
        st.next_iova = iova + layout.size() as u64;
        st.dma.insert(iova, (cpu_ptr, layout));
        Ok(DmaBuf {
            cpu_ptr,
            device_addr: iova,
            size: layout.size(),
        })
    }

    #[cfg(test)]
    pub(super) fn video_done_early(&self) {
        self.state.borrow_mut().vcn_fence_early();
    }

    pub fn scratch_alloc(&self, size: usize) -> Result<ScratchBuf, Error> {
        self.fault("scratch_alloc", size as u64)?;
        let alloc_size = size
            .div_ceil(4096)
            .max(1)
            .checked_mul(4096)
            .ok_or(ErrorKind::InvalidArgument.at("mock scratch size", 0u8, size))?;
        // SAFETY: fresh anonymous pages, unmapped in `scratch_free` by the
        // size recorded beside the pointer.
        let ptr = unsafe {
            mmap(
                core::ptr::null_mut(),
                alloc_size,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if ptr as isize == -1 {
            return Err(ErrorKind::OutOfMemory.at("mock scratch alloc", 0u8, size));
        }
        self.state
            .borrow_mut()
            .scratch
            .insert(ptr as usize, alloc_size);
        // SAFETY: `ptr` owns `alloc_size >= size` bytes until `scratch_free`.
        Ok(unsafe { ScratchBuf::from_raw(ptr, size) })
    }

    pub fn load_firmware(&self, name: &str, dst: &mut [u8]) -> Result<usize, Error> {
        self.fault("load_firmware", name.len() as u64)?;
        let pfp_ver = self.state.borrow().override_pfp_ver.unwrap_or(3220);
        let blob = match name {
            "psp_14_0_3_sos.bin" => firmware::psp_package(),
            "smu_14_0_3.bin" => firmware::smc(),
            "sdma_7_0_1.bin" => firmware::sdma_v3(),
            "vcn_5_0_0.bin" => firmware::vcn(),
            "dcn_4_0_1_dmcub.bin" => firmware::micro(),
            "gc_12_0_1_imu.bin" => firmware::imu(),
            "gc_12_0_1_rlc.bin" => firmware::rlc(),
            "gc_12_0_1_pfp.bin" => firmware::rs64(pfp_ver, 0x0000_2000),
            "gc_12_0_1_me.bin" => firmware::rs64(3110, 0x0000_2000),
            "gc_12_0_1_mec.bin" => firmware::rs64(3490, 0x0000_2000),
            "gc_12_0_1_uni_mes.bin" => firmware::uni_mes(0x0097),
            _ => return Err(ErrorKind::FirmwareMissing.at("mock firmware", 0u8, 0u8)),
        };
        if blob.len() > dst.len() {
            return Err(ErrorKind::FirmwareMalformed
                .at("firmware fits staging", 0u8, blob.len())
                .want(dst.len()));
        }
        dst[..blob.len()].copy_from_slice(&blob);
        Ok(blob.len())
    }

    pub fn delay_us(&self, us: u32) {
        let mut st = self.state.borrow_mut();
        st.wait(u64::from(us));
        st.reset_sleep_remaining_ms = st.reset_sleep_remaining_ms.saturating_sub(us / 1000);
    }

    pub fn sleep_ms(&self, ms: u32) {
        let mut st = self.state.borrow_mut();
        st.wait(u64::from(ms) * 1000);
        st.reset_sleep_remaining_ms = st.reset_sleep_remaining_ms.saturating_sub(ms);
    }

    pub fn ended_told(&self) -> u32 {
        self.state.borrow().ended_told
    }

    /// How long the queue whose ring is at `ring` has stood still, and how long
    /// all of its kind have, in ms.
    pub fn stood_ms(&self, ring: u64) -> Option<(u64, u64)> {
        let st = self.state.borrow();
        let since = |at: u64| (st.now_us - at) / 1000;
        let queue = st.user_queues.iter().rfind(|q| q.ring_va == ring)?;
        let kind = usize::from(queue.qtype == MES_QUEUE_TYPE_COMPUTE);
        Some((since(queue.moved_us), since(st.kinds_moved_us[kind])))
    }

    pub fn user_queues(&self) -> Vec<UserQueueInfo> {
        self.state
            .borrow()
            .user_queues
            .iter()
            .map(|q| UserQueueInfo {
                qtype: q.qtype,
                doorbell_dword: q.doorbell_dword,
                inprocess_prio: q.inprocess_prio,
                global_prio: q.global_prio,
                active: q.active,
                reset: q.reset,
            })
            .collect()
    }

    fn note(&self, space: char, at: u64, val: u64) {
        let mut st = self.state.borrow_mut();
        assert!(st.trace.len() < CALLS_BOUND, "{ENDLESS}");
        st.trace.push(TraceEntry { space, at, val });
    }

    /// Which of `ways` the run takes at `what` (`mock/choice.rs`).
    pub fn choose(&self, what: What, ways: u64) -> u64 {
        self.state.borrow_mut().choices.choose(what, ways)
    }

    /// A call the host can fail, which fails if the run chose that.
    fn fault(&self, call: &'static str, about: u64) -> Result<(), Error> {
        match self.choose(What::Host(call, about), 2) {
            0 => Ok(()),
            _ => Err(ErrorKind::InvalidArgument.at("a platform failure the run chose", 0u8, 0u8)),
        }
    }

    /// Whether `len` bytes at `at` lie in vram. An access that does not is
    /// the core's mistake, and is kept for `assert_never_violated`.
    fn in_vram(&self, call: &'static str, at: u64, len: u64) -> bool {
        let mut st = self.state.borrow_mut();
        let fits = at
            .checked_add(len)
            .is_some_and(|end| end <= st.vram.len() as u64);
        if !fits {
            st.past_vram.get_or_insert((call, at));
        }
        fits
    }

    /// Whether vram at `off` already holds `bytes`, so writing them again
    /// changes nothing.
    fn holds(&self, off: u64, bytes: &[u8]) -> bool {
        let st = self.state.borrow();
        let o = off as usize;
        st.vram.get(o..o + bytes.len()) == Some(bytes)
    }

    /// Whether the card is still there for `call` to read.
    fn there(&self, call: &'static str) -> bool {
        self.state.borrow_mut().there(call)
    }

    /// A call that writes to the card, which returns as if it had written
    /// and writes nothing if the run chose that. A vram write of what is
    /// already there is no choice: dropping it could change nothing.
    fn dropped(&self, call: &'static str, at: u64, val: u64) -> bool {
        self.choose(What::Write(call, at, val), 2) == 1
    }

    /// A word of vram as a client's cpu view of it reads, which is not a
    /// call of the driver's and cannot fail.
    pub fn client_read32(&self, at: u64) -> u32 {
        self.state.borrow().cpu_u32_vram(at)
    }

    /// What a client does through the card's memory, or a test does to
    /// look at it: not the driver's doing, so no choice of the run's.
    pub fn aside<T>(&self, doing: impl FnOnce() -> T) -> T {
        let was = core::mem::replace(&mut self.state.borrow_mut().choices.aside, true);
        let done = doing();
        self.state.borrow_mut().choices.aside = was;
        done
    }

    /// Draw the program's choices from `seed`.
    pub fn seeded(&self, seed: u64) {
        self.state.borrow_mut().choices.seed = seed;
    }

    /// Have one choice go `way` instead of as it would.
    pub fn otherwise(&self, which: Which, way: u64) {
        self.state.borrow_mut().choices.other = Some((which, way));
    }

    /// The choice `otherwise` named, once the run has reached it.
    pub fn went_otherwise(&self) -> Option<Choice> {
        self.state.borrow().choices.went
    }

    /// Every choice the run has made, in order.
    pub fn choices(&self) -> Vec<Choice> {
        self.state.borrow().choices.made.clone()
    }

    pub fn choices_made(&self) -> u64 {
        self.state.borrow().choices.made.len() as u64
    }

    pub fn dma_live(&self) -> usize {
        let st = self.state.borrow();
        st.dma.len() + st.scratch.len()
    }

    pub fn trace(&self) -> std::string::String {
        self.state
            .borrow()
            .trace
            .iter()
            .map(|&TraceEntry { space, at, val }| format!("{space} {at:x} {val:x}\n"))
            .collect()
    }

    pub fn new(warm_sos_alive: bool, lit_scanout: bool) -> Self {
        let mut st = OracleState {
            vram: MockVram::new(MOCK_VRAM_BYTES),
            next_iova: 0x1000_0000,
            ..Default::default()
        };

        // PCI Type-0 header for RX 9070 XT (1002:7550 rev 0xc0) + PCIe cap at 0x40.
        st.pci_cfg[0x00..0x02].copy_from_slice(&0x1002u16.to_le_bytes());
        st.pci_cfg[0x02..0x04].copy_from_slice(&0x7550u16.to_le_bytes());
        st.pci_cfg[0x04..0x06].copy_from_slice(&0x0002u16.to_le_bytes());
        // VGA class + rev 0xc0
        st.pci_cfg[0x08..0x0c].copy_from_slice(&0x0300_00c0u32.to_le_bytes());
        // BAR0
        st.pci_cfg[0x10..0x14].copy_from_slice(&0xf800_000cu32.to_le_bytes());
        st.pci_cfg[0x18..0x1c].copy_from_slice(&(MOCK_DOORBELL_BAR as u32).to_le_bytes());
        st.pci_cfg[0x34] = 0x40;
        // PCIe cap
        st.pci_cfg[0x40] = 0x10;
        // PCIe cap v2
        st.pci_cfg[0x42..0x44].copy_from_slice(&0x0002u16.to_le_bytes());
        // DEVCTL
        st.pci_cfg[0x48..0x4a].copy_from_slice(&0x2930u16.to_le_bytes());
        // LNKCTL (ASPM L1)
        st.pci_cfg[0x50..0x52].copy_from_slice(&0x0002u16.to_le_bytes());
        // DEVCTL2
        st.pci_cfg[0x68..0x6a].copy_from_slice(&0x0010u16.to_le_bytes());
        // Resizable BAR extended capability at 0x100: BAR0 = 128 MiB (size code 7).
        st.pci_cfg[0x100..0x104].copy_from_slice(&0x0001_0015u32.to_le_bytes());
        st.pci_cfg[0x104..0x108].copy_from_slice(&0x0000_ff00u32.to_le_bytes());
        // num_bars=1, bar_idx=0, size=128 MiB
        let rebar_ctrl0 = (1u32 << 5) | (7u32 << 8);
        st.pci_cfg[0x108..0x10c].copy_from_slice(&rebar_ctrl0.to_le_bytes());

        // Power-on register defaults from Linux v7.3 headers/sources.
        st.vcn_reset();
        st.regs.insert(
            reg_addr!(BASE_NBIF, nbif::RCC_STRAP0_RCC_DEV0_EPF0_STRAP0),
            1 << 24,
        );
        st.regs.insert(MMMP0_SMN_C2PMSG_33.dword(), 0x8000_0000);
        st.regs
            .insert(MMRCC_CONFIG_MEMSIZE.dword(), (MOCK_VRAM_BYTES >> 20) as u32);
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::MC_VM_FB_LOCATION_BASE),
            (MOCK_MC_BASE >> 24) as u32,
        );
        // Non-zero FB_OFFSET catches any bug that wrongly adds `fb_offset` to `mc_base`
        // OR forgets to add `fb_offset` to physical VRAM page-table addresses.
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::MC_VM_FB_OFFSET),
            (MOCK_FB_OFFSET >> 24) as u32,
        );
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::VM_L2_CNTL3),
            mh::VM_L2_CNTL3_DEFAULT,
        );
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::VM_L2_CNTL4),
            mh::VM_L2_CNTL4_DEFAULT,
        );
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::VM_L2_CNTL5),
            mh::VM_L2_CNTL5_DEFAULT,
        );
        st.regs.insert(
            reg_addr!(BASE_GC, gh::MC_VM_FB_LOCATION_BASE),
            (MOCK_MC_BASE >> 24) as u32,
        );
        st.regs
            .insert(reg_addr!(BASE_GC, gh::VM_L2_CNTL3), gh::VM_L2_CNTL3_DEFAULT);
        st.regs
            .insert(reg_addr!(BASE_GC, gh::VM_L2_CNTL4), gh::VM_L2_CNTL4_DEFAULT);
        st.regs
            .insert(reg_addr!(BASE_GC, gh::VM_L2_CNTL5), gh::VM_L2_CNTL5_DEFAULT);
        st.regs
            .insert(reg_addr!(BASE_GC, gc::GB_ADDR_CONFIG), 0x0000_0345);
        st.regs.insert(reg_addr!(BASE_GC, gc::CP_STAT), 0);
        // Medium grain gating is "disabled by HW by default" (gfx_v12_0.c,
        // `update_medium_grain_clock_gating`): the overrides start set.
        st.regs.insert(
            reg_addr!(BASE_GC, gc::RLC_CGTT_MGCG_OVERRIDE),
            gc::RLC_CGTT_MGCG_OVERRIDE_GFXIP_MGCG_OVERRIDE.mask()
                | gc::RLC_CGTT_MGCG_OVERRIDE_GFXIP_FGCG_OVERRIDE.mask()
                | gc::RLC_CGTT_MGCG_OVERRIDE_GFXIP_CGCG_OVERRIDE.mask(),
        );
        st.regs
            .insert(reg_addr!(BASE_GC, gc::CP_MES_GP3_LO), 0x0000_0097);

        st.regs.insert(
            reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_35),
            MBOX_READY_FLAG,
        );
        st.regs.insert(
            reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_64),
            MBOX_READY_FLAG,
        );
        st.regs.insert(
            reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_81),
            if warm_sos_alive { 0x003a_1214 } else { 0 },
        );
        // Cold SMU starts with C2PMSG_90 = 0 and INTERRUPTS_ENABLED = 0.
        st.regs
            .insert(reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_90), 0);
        st.regs
            .insert(reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_82), 0);

        st.display_as(if lit_scanout { DMU_LIT } else { DMU_WIPED });
        if lit_scanout {
            // The card's surface was at its own address: the mock's is at
            // the start of its vram, and the pipe's fetch already uses it.
            st.regs.insert(
                reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS),
                MOCK_MC_BASE as u32,
            );
            st.regs.insert(
                reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH),
                (MOCK_MC_BASE >> 32) as u32,
            );
            st.regs.insert(
                reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE),
                MOCK_MC_BASE as u32,
            );
            // Firmware that sets its surface once may leave flips immediate.
            st.regs.insert(
                reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_FLIP_CONTROL),
                dcn::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_TYPE.mask(),
            );
            st.regs.insert(
                reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH),
                (MOCK_MC_BASE >> 32) as u32,
            );
            st.vram[0..4].copy_from_slice(&0x5ca0_1234u32.to_le_bytes());
        }

        let tmr_off = MOCK_VRAM_BYTES - (DISCOVERY_TMR_OFFSET as usize);
        st.vram[tmr_off..tmr_off + NAVI48_DISCOVERY.len()].copy_from_slice(NAVI48_DISCOVERY);

        Self {
            state: Rc::new(RefCell::new(st)),
            ledger: Rc::default(),
            resume: Rc::default(),
        }
    }

    pub fn dal_messages(&self) -> Vec<u32> {
        self.state.borrow().dal_messages.clone()
    }

    pub fn display_as(&self, read: &str) {
        self.state.borrow_mut().display_as(read);
    }

    pub fn plug(&self, line: usize, detector: u8, sink: Option<sink::Sink>) {
        let sense = dcn::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE;
        let status = dcn::HPD0_DC_HPD_INT_STATUS
            .after(u32::from(detector) * dcn::HPD0_DC_HPD_INT_STATUS.dwords());
        self.display_reg(status, |word| sense.set(word, sink.is_some().into()));
        self.state.borrow_mut().aux[line].sink = sink;
    }

    pub fn aux_resets(&self, line: usize) -> u32 {
        self.state.borrow().aux[line].resets
    }

    pub fn sink(&self, line: usize) -> Option<sink::Sink> {
        self.state.borrow().aux[line].sink.clone()
    }

    pub fn gc_reg(&self, reg: Reg, word: impl FnOnce(u32) -> u32) -> u32 {
        let Some(at) = reg.at(BASE_GC) else {
            panic!("the mock lists no base for the register");
        };
        let mut st = self.state.borrow_mut();
        let was = st.reg(at.dword());
        st.regs.insert(at.dword(), word(was));
        was
    }

    pub fn display_reg(&self, reg: Reg, word: impl FnOnce(u32) -> u32) {
        let Some(at) = reg.at(BASE_DMU) else {
            panic!("the mock lists no base for the register");
        };
        let mut st = self.state.borrow_mut();
        let was = st.reg(at.dword());
        st.regs.insert(at.dword(), word(was));
        st.hpd_tick();
    }

    pub fn pulse(&self, detector: u8) {
        self.state.borrow_mut().hpd_pulse(detector.into());
    }

    /// Let the card run all it has been handed.
    pub fn run_gpu(&self) {
        let mut st = self.state.borrow_mut();
        st.run_firmware();
        st.run_queues();
    }

    pub fn run_shaders(&self, shaders: std::boxed::Box<dyn Shaders>) {
        self.state.borrow_mut().shaders = Some(shaders);
    }

    pub fn take_refused(&self) -> Option<std::string::String> {
        self.state.borrow_mut().refused.take().map(|r| r.why)
    }

    pub fn take_refused_detail(&self) -> Option<Refused> {
        self.state.borrow_mut().refused.take()
    }

    /// Have the queues run as soon as their doorbell is rung: a card whose
    /// queues read what they are handed as early as they may.
    pub fn eager_queues(&self) {
        self.state.borrow_mut().queues_eager = true;
    }

    /// The host takes the card's interrupt: whether one was raised since
    /// it last did.
    pub fn take_interrupt(&self) -> bool {
        self.state.borrow_mut().ih_take()
    }

    /// Whether an interrupt is raised and not yet taken.
    pub fn interrupt_raised(&self) -> bool {
        self.state.borrow().ih_raised()
    }

    /// Whether the interrupt ring holds entries the driver has not read.
    pub fn interrupts_unread(&self) -> bool {
        self.state.borrow().ih_unread()
    }

    /// How many entries the card has written to its interrupt ring. The
    /// model numbers each in its last source data word.
    pub fn interrupts_raised(&self) -> u64 {
        self.state.borrow().ih_numbered()
    }

    /// Have the queues run only when told to by `run_gpu`, however long the
    /// cpu waits: a card whose queues are as slow as they may be.
    pub fn hold_queues(&self) {
        self.state.borrow_mut().queues_held = true;
    }

    /// The card holds nothing the driver did to it, as at power-on: a
    /// reset that went well came after the last register it wrote and
    /// doorbell it rang, and bus mastering is off.
    pub fn assert_as_at_power_on(&self) {
        let st = self.state.borrow();
        assert!(
            !st.written,
            "the card holds what the driver wrote after its last reset"
        );
        let cmd = u16::from_le_bytes([st.pci_cfg[0x04], st.pci_cfg[0x05]]);
        assert_eq!(
            cmd & 0x0004,
            0,
            "bus mastering on (PCI_COMMAND=0x{cmd:04x})"
        );
        let l = &self.ledger;
        assert_eq!(
            l.count(Event::VideoUp),
            l.count(Event::VideoDown) + l.count(Event::VideoReset),
            "the ledger has the video block powered up more often than down"
        );
    }

    pub fn set_shrink_rebar_on_mode1(&self, v: bool) {
        self.state.borrow_mut().shrink_rebar_on_mode1 = v;
    }

    pub fn set_rebar_drift_writable_on_mode1(&self, v: bool) {
        self.state.borrow_mut().rebar_drift_writable_on_mode1 = v;
    }

    pub fn rebar_restore_stats(&self) -> RebarRestoreStats {
        let st = self.state.borrow();
        RebarRestoreStats {
            writes: st.rebar_restore_writes,
            written_with_mem_on: st.rebar_written_with_mem_on,
            written_after_bar0: st.rebar_written_after_bar0,
        }
    }

    /// Whether the card has gone, which a host's bus tells it.
    pub fn gone(&self) -> bool {
        self.state.borrow().gone
    }

    pub fn set_pci_id_rev(&self, device_id: u16, rev_id: u8) {
        let mut st = self.state.borrow_mut();
        st.pci_cfg[0x02..0x04].copy_from_slice(&device_id.to_le_bytes());
        st.pci_cfg[0x08] = rev_id;
    }

    pub fn set_override_pfp_ver(&self, ver: Option<u32>) {
        self.state.borrow_mut().override_pfp_ver = ver;
    }

    pub fn set_fb_location_base_zero(&self) {
        self.state
            .borrow_mut()
            .regs
            .insert(reg_addr!(BASE_MMHUB, mh::MC_VM_FB_LOCATION_BASE), 0);
    }

    pub fn mmhub_ctx0_written(&self) -> bool {
        self.state
            .borrow()
            .regs
            .contains_key(&reg_addr!(BASE_MMHUB, mh::VM_CONTEXT0_CNTL))
    }

    pub fn errors(&self) -> Vec<String> {
        self.state.borrow().errors.clone()
    }

    pub fn waits(&self) -> (u64, u64) {
        self.ledger.waits()
    }

    pub fn gc_touched_before_autoload(&self) -> bool {
        self.state.borrow().gc_touched_before_autoload
    }

    pub fn measure(&self, (off, width): (usize, usize), val: u32) {
        let metrics = &mut self.state.borrow_mut().smu_metrics;
        metrics[off..off + width].copy_from_slice(&val.to_le_bytes()[..width]);
    }

    pub fn smu_mode1_resets(&self) -> u32 {
        self.state.borrow().smu_mode1_resets
    }

    pub fn psp_bl_cmds(&self) -> Vec<u32> {
        self.state.borrow().psp_bl_cmds.clone()
    }

    pub fn delay_psp_fences(&self, us: u64) {
        self.state.borrow_mut().psp_delay_us = us;
    }

    pub fn psp_loaded_fw_types(&self) -> Vec<u32> {
        self.state.borrow().psp_loaded_fw.clone()
    }

    pub fn mes_opcodes(&self) -> Vec<(usize, u32)> {
        self.state.borrow().mes_opcodes.clone()
    }

    /// Where the gpu would read `va`, or write it, through the page tables
    /// rooted at `root_pd`, by the model's own walk.
    pub fn gpu_sees_target(&self, root_pd: u64, va: u64, write: bool) -> Option<Target> {
        let need = if write {
            AMDGPU_PTE_WRITEABLE
        } else {
            AMDGPU_PTE_READABLE
        };
        let st = self.state.borrow();
        st.staging.unobserved(|| st.translate_va(root_pd, va, need))
    }

    /// Where in vram the gpu would read `va`, or write it, through the page
    /// tables rooted at `root_pd`, by the model's own walk.
    /// The same, where it lands in vram.
    pub fn gpu_sees(&self, root_pd: u64, va: u64, write: bool) -> Option<u64> {
        match self.gpu_sees_target(root_pd, va, write) {
            Some(Target::Vram(off)) => Some(off),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) fn pointers_agree(&self, root: u64, wptr: u64) -> bool {
        let st = self.state.borrow();
        st.user_queues.iter().any(|q| {
            q.active
                && q.root_pd_vram == root
                && q.wptr_va == wptr
                && st.staging.unobserved(|| {
                    st.translate_va(root, wptr, AMDGPU_PTE_READABLE)
                        .is_some_and(|at| st.read_u64_target(at) == q.wptr_dw)
                })
        })
    }

    pub fn dma_freed_reachable(&self) -> Option<u64> {
        self.state.borrow().dma_freed_reachable
    }

    pub fn bad_bus_access(&self) -> Option<(u64, bool)> {
        self.state.borrow().bad_bus_access.get()
    }

    /// Where the card first read vram that a write was still on its way to
    /// (`mock/staging.rs`).
    pub fn read_early(&self) -> Option<u64> {
        self.state.borrow().staging.read_early.get()
    }

    /// Every translation the gpu may hold, at its worst (`mock/tlb.rs`).
    pub fn gpu_may_reach(&self) -> Vec<Reach> {
        self.state.borrow().tlb.reach()
    }

    pub fn bad_ring_headers(&self) -> Vec<(u64, u32)> {
        self.state.borrow().bad_ring_headers.clone()
    }

    pub fn aspm_l1_enabled(&self) -> bool {
        let st = self.state.borrow();
        (u16::from_le_bytes([st.pci_cfg[0x50], st.pci_cfg[0x51]]) & 0x2) != 0
    }

    /// What the driver must never do to the card, whether or not bring-up
    /// got to its end.
    pub fn assert_never_violated(&self) {
        let st = self.state.borrow();
        assert!(
            !st.reset_mmio_violated,
            "MMIO accessed during 1000ms Mode1Reset window"
        );
        assert!(
            !st.gc_touched_before_autoload,
            "GC register accessed before RLC autoload completed"
        );
        assert!(
            !st.mmio_after_lost_reset,
            "a register read after a reset the card did not come back from, \
             before config space had said so"
        );
        assert!(
            !st.gfxhub_fb_overwritten,
            "bare-metal driver overwrote GCMC_VM_FB_LOCATION_*"
        );
        assert_eq!(
            st.past_vram, None,
            "the driver reached past the end of vram"
        );
        assert_eq!(
            st.tlb.unfollowed, None,
            "a page table a queue walks was written other than entry by entry"
        );
        assert_eq!(
            st.staging.read_early.get(),
            None,
            "the card read vram the driver had written and not yet flushed to it"
        );
        assert_eq!(st.smu_misused, None, "the smu's mailbox misused");
        assert!(
            !st.vcn_wedged(),
            "the video block wedged: gated, or out of dynamic gating, while it could work"
        );
        assert_eq!(
            st.dma_freed_dead, None,
            "dma memory freed that was not live"
        );
        assert_eq!(
            st.scratch_freed_dead, None,
            "host scratch memory freed that was not live"
        );
        assert!(
            self.ledger.video_on() <= 1,
            "the ledger has the video block powered up twice over"
        );

        assert_eq!(
            st.dma_freed_reachable, None,
            "dma memory freed while the card could still reach it"
        );
        assert_eq!(
            st.bad_bus_access.get(),
            None,
            "the card accessed a bus address that no live dma allocation backs"
        );
    }

    pub fn assert_all_hardware_invariants(&self) {
        self.assert_never_violated();
        let st = self.state.borrow();
        // A live gfx block has its clocks gated: amdgpu gates them at late init
        // for GC 12.0.1 (`gfx_v12_0_update_gfx_clock_gating`, gfx_v12_0.c:4344;
        // cg_flags in soc24.c:368). Ungated, the card idled at about 270 W
        // with the smu seeing 100% gfx activity; gated, at 7 W.
        let cgcg = st.reg(reg_addr!(BASE_GC, gc::RLC_CGCG_CGLS_CTRL));
        assert!(
            cgcg & gc::RLC_CGCG_CGLS_CTRL_CGCG_EN.mask() != 0
                && cgcg & gc::RLC_CGCG_CGLS_CTRL_CGLS_EN.mask() != 0,
            "gfx coarse grain clock gating off (RLC_CGCG_CGLS_CTRL=0x{cgcg:08x})"
        );
        let overrides = gc::RLC_CGTT_MGCG_OVERRIDE_GFXIP_CGCG_OVERRIDE.mask()
            | gc::RLC_CGTT_MGCG_OVERRIDE_GFXIP_MGCG_OVERRIDE.mask()
            | gc::RLC_CGTT_MGCG_OVERRIDE_GFXIP_FGCG_OVERRIDE.mask();
        let ov = st.reg(reg_addr!(BASE_GC, gc::RLC_CGTT_MGCG_OVERRIDE));
        assert_eq!(
            ov & overrides,
            0,
            "gfx clock gating overridden (RLC_CGTT_MGCG_OVERRIDE=0x{ov:08x})"
        );
        assert_eq!(
            u16::from_le_bytes([st.pci_cfg[0x48], st.pci_cfg[0x49]]),
            0x2930,
            "PCIe DEVCTL not preserved/restored across reset"
        );
        assert_eq!(
            u16::from_le_bytes([st.pci_cfg[0x68], st.pci_cfg[0x69]]),
            0x0010,
            "PCIe DEVCTL2 not preserved/restored across reset"
        );

        assert_eq!(
            st.regs.get(&reg_addr!(
                BASE_NBIF,
                nbif::GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL
            )),
            Some(&0x3000_0007)
        );
        assert_eq!(
            st.regs.get(&reg_addr!(
                BASE_NBIF,
                nbif::GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL
            )),
            Some(&0x3000_000d)
        );
        let p1 = *st
            .regs
            .get(&reg_addr!(
                BASE_NBIF,
                nbif::GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL,
            ))
            .unwrap_or(&0);
        assert_eq!(p1 & 1, 1, "NBIF S2A port 1 (IH) not enabled");
        let hdp_mem = *st
            .regs
            .get(&reg_addr!(
                BASE_NBIF,
                nbif::BIF_BX0_REMAP_HDP_MEM_FLUSH_CNTL
            ))
            .unwrap_or(&0);
        let hdp_reg = *st
            .regs
            .get(&reg_addr!(
                BASE_NBIF,
                nbif::BIF_BX0_REMAP_HDP_REG_FLUSH_CNTL
            ))
            .unwrap_or(&0);
        assert_eq!(hdp_reg, hdp_mem + 4, "HDP reg remap must be mem_flush + 4");
        let ih_dummy = *st
            .regs
            .get(&reg_addr!(BASE_NBIF, nbif::BIF_BX0_INTERRUPT_CNTL2))
            .unwrap_or(&0);
        assert_ne!(ih_dummy, 0, "IH dummy page address must be non-zero");
        let ih_cntl = *st
            .regs
            .get(&reg_addr!(BASE_NBIF, nbif::BIF_BX0_INTERRUPT_CNTL))
            .unwrap_or(&0);
        assert_eq!(
            ih_cntl & nbif::BIF_BX0_INTERRUPT_CNTL_IH_REQ_NONSNOOP_EN.mask(),
            0,
            "IH_REQ_NONSNOOP_EN must be 0 per nbif_v6_3_1.c:406-407"
        );

        let mm_l2_3 = *st
            .regs
            .get(&reg_addr!(BASE_MMHUB, mh::VM_L2_CNTL3))
            .unwrap_or(&0);
        let gc_l2_3 = *st
            .regs
            .get(&reg_addr!(BASE_GC, gh::VM_L2_CNTL3))
            .unwrap_or(&0);
        assert_eq!(
            mm_l2_3 & 0x8010_0000,
            0x8010_0000,
            "MMVM_L2_CNTL3 missing default bits"
        );
        assert_eq!(
            gc_l2_3 & 0x8012_0000,
            0x8012_0000,
            "GCVM_L2_CNTL3 missing default bits"
        );
        let mm_pf_lo = *st
            .regs
            .get(&reg_addr!(
                BASE_MMHUB,
                mh::VM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32,
            ))
            .unwrap_or(&0);
        let gc_pf_lo = *st
            .regs
            .get(&reg_addr!(
                BASE_GC,
                gh::VM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32,
            ))
            .unwrap_or(&0);
        assert_ne!(
            mm_pf_lo, 0,
            "MMHUB fault default addr must not be 0 (scanout)"
        );
        assert_ne!(
            gc_pf_lo, 0,
            "GFXHUB fault default addr must not be 0 (scanout)"
        );
        let mm_pf2 = *st
            .regs
            .get(&reg_addr!(BASE_MMHUB, mh::VM_L2_PROTECTION_FAULT_CNTL2))
            .unwrap_or(&0);
        let gc_pf2 = *st
            .regs
            .get(&reg_addr!(BASE_GC, gh::VM_L2_PROTECTION_FAULT_CNTL2))
            .unwrap_or(&0);
        assert_ne!(mm_pf2 & (1 << 18), 0, "MMHUB FAULT_CNTL2 retry bit not set");
        assert_ne!(
            gc_pf2 & (1 << 18),
            0,
            "GFXHUB FAULT_CNTL2 retry bit not set"
        );
        assert_eq!(
            st.regs.get(&reg_addr!(
                BASE_MMHUB,
                mh::VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32
            )),
            Some(&0)
        );
        assert_eq!(
            st.regs.get(&reg_addr!(
                BASE_MMHUB,
                mh::VM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32
            )),
            Some(&0)
        );
        let mm_ctx0_base = (*st
            .regs
            .get(&reg_addr!(
                BASE_MMHUB,
                mh::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32,
            ))
            .unwrap_or(&0) as u64)
            | ((*st
                .regs
                .get(&reg_addr!(
                    BASE_MMHUB,
                    mh::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32,
                ))
                .unwrap_or(&0) as u64)
                << 32);
        let gc_ctx0_base = (*st
            .regs
            .get(&reg_addr!(
                BASE_GC,
                gh::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32,
            ))
            .unwrap_or(&0) as u64)
            | ((*st
                .regs
                .get(&reg_addr!(
                    BASE_GC,
                    gh::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32,
                ))
                .unwrap_or(&0) as u64)
                << 32);
        for (hub, base) in [("MMHUB", mm_ctx0_base), ("GFXHUB", gc_ctx0_base)] {
            assert_ne!(
                base & AMDGPU_PTE_VALID,
                0,
                "{hub} VMID 0 PT base must carry AMDGPU_PTE_VALID"
            );
            let phys = base & !0xfff;
            assert!(
                phys > MOCK_FB_OFFSET && phys < MOCK_FB_OFFSET + (MOCK_VRAM_BYTES as u64),
                "{hub} VMID 0 PT base 0x{phys:x} must include fb_offset 0x{MOCK_FB_OFFSET:x} and not point at VRAM 0"
            );
        }

        let db_cfg = *st
            .regs
            .get(&reg_addr!(BASE_GC, gc::DB_MEM_CONFIG))
            .unwrap_or(&0);
        assert_eq!(
            db_cfg & 0x8000,
            0x8000,
            "golden_settings_gc_12_0 not applied"
        );
        let grbm_cntl = *st
            .regs
            .get(&reg_addr!(BASE_GC, gc::GRBM_CNTL))
            .unwrap_or(&0);
        assert_eq!(
            grbm_cntl & 0xfff,
            0xff,
            "GRBM_CNTL.READ_TIMEOUT not set to 0xff"
        );
        let sh_cfg = *st
            .regs
            .get(&reg_addr!(BASE_GC, gc::SH_MEM_CONFIG))
            .unwrap_or(&0);
        assert_eq!(
            sh_cfg,
            gc::DEFAULT_SH_MEM_CONFIG,
            "SH_MEM_CONFIG != DEFAULT_SH_MEM_CONFIG"
        );
        assert_eq!(
            st.sh_mem_bases_by_vmid[0], None,
            "VMID 0 SH_MEM_BASES must be left untouched (gfx_v12_0.c:1859)"
        );
        for (vmid, &val) in st.sh_mem_bases_by_vmid.iter().enumerate().skip(1) {
            assert_eq!(
                val,
                Some((0x2000 << 16) | 0x1000),
                "VMID {vmid} SH_MEM_BASES mismatch"
            );
        }
        let csib_len = *st
            .regs
            .get(&reg_addr!(BASE_GC, gc::RLC_CSIB_LENGTH))
            .unwrap_or(&0);
        assert_eq!(csib_len, 75, "RLC_CSIB_LENGTH mismatch");
        let rlc_sched = *st
            .regs
            .get(&reg_addr!(BASE_GC, gc::RLC_CP_SCHEDULERS))
            .unwrap_or(&0);
        assert_ne!(rlc_sched & 0x80, 0, "RLC_CP_SCHEDULERS bit 7 not set");
        assert!(
            st.rlc_sched_before_mes_enable,
            "RLC_CP_SCHEDULERS must be written before enabling MES pipes"
        );

        assert_eq!(st.mes_gfx_hqd_mask, 0xff);
        assert_eq!(st.mes_compute_hqd_mask, [0x0f, 0x0f]);
        assert!(st.mes_agg_dbs.iter().all(|&d| d >= 0x400));
    }
}

impl Platform for MockPlatform {
    fn pci_read_u16(&self, offset: u16) -> Result<u16, Error> {
        self.fault("pci_read_u16", offset.into())?;
        let mut st = self.state.borrow_mut();
        let o = offset as usize;
        if o + 2 > st.pci_cfg.len() {
            return Err(ErrorKind::InvalidArgument.at("mock access", o, 0u8));
        }
        if !st.there("pci_read_u16") && o >= CONFIG_CACHED {
            return Ok(!0);
        }
        Ok(u16::from_le_bytes([st.pci_cfg[o], st.pci_cfg[o + 1]]))
    }

    fn pci_read_u32(&self, offset: u16) -> Result<u32, Error> {
        self.fault("pci_read_u32", offset.into())?;
        let mut st = self.state.borrow_mut();
        let o = offset as usize;
        if !st.there("pci_read_u32") && o >= CONFIG_CACHED {
            return Ok(!0);
        }
        let Some(bytes) = st.pci_cfg.get(o..).and_then(<[u8]>::first_chunk) else {
            return Err(ErrorKind::InvalidArgument.at("mock access", o, 0u8));
        };
        Ok(u32::from_le_bytes(*bytes))
    }

    fn pci_write_u16(&self, offset: u16, val: u16) -> Result<(), Error> {
        self.fault("pci_write_u16", offset.into())?;
        if self.dropped("pci_write_u16", offset.into(), val.into()) || self.gone() {
            return Ok(());
        }
        self.note('c', offset as u64, val as u64);
        let mut st = self.state.borrow_mut();
        let o = offset as usize;
        if o + 2 > st.pci_cfg.len() {
            return Err(ErrorKind::InvalidArgument.at("mock access", o, 0u8));
        }
        st.pci_cfg[o..o + 2].copy_from_slice(&val.to_le_bytes());
        Ok(())
    }

    fn pci_write_u32(&self, offset: u16, val: u32) -> Result<(), Error> {
        self.fault("pci_write_u32", offset.into())?;
        if self.dropped("pci_write_u32", offset.into(), val.into()) || self.gone() {
            return Ok(());
        }
        self.note('C', offset as u64, val as u64);
        let mut st = self.state.borrow_mut();
        let o = offset as usize;
        if o + 4 > st.pci_cfg.len() {
            return Err(ErrorKind::InvalidArgument.at("mock access", o, 0u8));
        }
        if o == 0x10 && st.smu_mode1_resets > 0 {
            st.bar0_restored_after_mode1 = true;
        }
        if o == 0x108 {
            let cmd = u16::from_le_bytes([st.pci_cfg[0x04], st.pci_cfg[0x05]]);
            if (cmd & 0x0002) != 0 {
                st.rebar_written_with_mem_on = true;
            }
            if st.bar0_restored_after_mode1 {
                st.rebar_written_after_bar0 = true;
            }
            st.rebar_restore_writes += 1;
            // Model VFIO silently dropping writes to Resizable BAR ext cap (`vfio_pci_config.c:669-670`).
            if st.shrink_rebar_on_mode1 {
                return Ok(());
            }
        }
        st.pci_cfg[o..o + 4].copy_from_slice(&val.to_le_bytes());
        Ok(())
    }

    fn mmio_read32(&self, at: RegAt) -> u32 {
        let dword_offset = at.dword();
        let mut st = self.state.borrow_mut();
        if st.reset_sleep_remaining_ms > 0 {
            st.reset_mmio_violated = true;
            return u32::MAX;
        }
        st.mmio_after_lost_reset |= st.gone_at_reset;
        if !st.there("mmio_read32") || !st.pci_mmio_decoded() {
            return u32::MAX;
        }
        if !st.rlc_autoloaded && st.is_gc_reg(dword_offset) {
            st.gc_touched_before_autoload = true;
        }
        if let Some(word) = st.scan_read(dword_offset) {
            return word;
        }
        if let Some(word) = st.vcn_read(dword_offset) {
            return word;
        }
        if let Some(word) = st.rom_read(dword_offset) {
            return word;
        }
        if let Some(word) = st.aux_read(dword_offset) {
            return word;
        }
        if let Some(word) = st.hpd_read(dword_offset) {
            return word;
        }
        if let Some(word) = st.hqd_read(dword_offset) {
            return word;
        }
        st.smu_read(dword_offset);
        *st.regs.get(&dword_offset).unwrap_or(&0)
    }

    fn mmio_write32(&self, at: RegAt, val: u32) {
        let dword_offset = at.dword();
        if self.dropped("mmio_write32", dword_offset.into(), val.into()) {
            return;
        }
        self.note('r', dword_offset as u64, val as u64);
        self.state.borrow_mut().handle_mmio_write(dword_offset, val);
    }

    fn vram_size(&self) -> u64 {
        MOCK_VRAM_BYTES as u64
    }

    fn vram_read32(&self, at: VramAt) -> u32 {
        let byte_offset = at.offset();
        if !self.in_vram("vram_read32", byte_offset, 4) || !self.there("vram_read32") {
            return !0;
        }
        self.state.borrow().cpu_u32_vram(byte_offset)
    }

    fn vram_write_dwords(&self, at: VramAt, src: &[u32]) {
        let byte_offset = at.offset();
        let len = src.len() as u64 * 4;
        if !self.in_vram("vram_write_dwords", byte_offset, len) {
            return;
        }
        let first = src.first().copied().unwrap_or(0);
        let bytes: Vec<u8> = src.iter().flat_map(|dw| dw.to_le_bytes()).collect();
        if !self.holds(byte_offset, &bytes)
            && self.dropped("vram_write_dwords", byte_offset, first.into())
            || self.gone()
        {
            return;
        }
        let mut st = self.state.borrow_mut();
        st.tlb_before_other_write(byte_offset, len);
        st.staging.wrote(byte_offset, len);
        st.torn_before_write(byte_offset, len);
        for (at, &dw) in (byte_offset..).step_by(4).zip(src) {
            st.trace.push(TraceEntry {
                space: 'v',
                at,
                val: dw as u64,
            });
            st.write_u32_vram(at, dw);
        }
    }

    fn vram_read64(&self, at: VramAt) -> u64 {
        let byte_offset = at.offset();
        if !self.in_vram("vram_read64", byte_offset, 8) || !self.there("vram_read64") {
            return !0;
        }
        self.state.borrow().cpu_u64_vram(byte_offset)
    }

    fn vram_write64(&self, at: VramAt, val: u64) {
        let byte_offset = at.offset();
        if !self.in_vram("vram_write64", byte_offset, 8) {
            return;
        }
        if !self.holds(byte_offset, &val.to_le_bytes())
            && self.dropped("vram_write64", byte_offset, val)
            || self.gone()
        {
            return;
        }
        self.note('V', byte_offset, val);
        let mut st = self.state.borrow_mut();
        st.tlb_before_write64(byte_offset, val);
        st.staging.wrote(byte_offset, 8);
        st.torn_before_write(byte_offset, 8);
        st.write_u64_vram(byte_offset, val);
    }

    fn vram_read_bytes(&self, at: VramAt, dst: &mut [u8]) {
        let byte_offset = at.offset();
        if !self.in_vram("vram_read_bytes", byte_offset, dst.len() as u64)
            || !self.there("vram_read_bytes")
        {
            dst.fill(!0);
            return;
        }
        let st = self.state.borrow();
        let o = byte_offset as usize;
        dst.copy_from_slice(&st.vram[o..o + dst.len()]);
    }

    fn vram_write_bytes(&self, at: VramAt, src: &[u8]) {
        let byte_offset = at.offset();
        if !self.in_vram("vram_write_bytes", byte_offset, src.len() as u64) {
            return;
        }
        if !self.holds(byte_offset, src)
            && self.dropped("vram_write_bytes", byte_offset, src.len() as u64)
            || self.gone()
        {
            return;
        }
        let sum = src.iter().fold(src.len() as u64, |h, &b| {
            h.wrapping_mul(0x100_0000_01b3) ^ b as u64
        });
        self.note('b', byte_offset, sum);
        let mut st = self.state.borrow_mut();
        let o = byte_offset as usize;
        st.tlb_before_other_write(byte_offset, src.len() as u64);
        st.staging.wrote(byte_offset, src.len() as u64);
        st.torn_before_write(byte_offset, src.len() as u64);
        st.vram[o..o + src.len()].copy_from_slice(src);
    }

    fn vram_zero(&self, at: VramAt, len: usize) {
        let byte_offset = at.offset();
        if !self.in_vram("vram_zero", byte_offset, len as u64) {
            return;
        }
        if !self.holds(byte_offset, &std::vec![0; len])
            && self.dropped("vram_zero", byte_offset, len as u64)
            || self.gone()
        {
            return;
        }
        self.note('z', byte_offset, len as u64);
        let mut st = self.state.borrow_mut();
        let o = byte_offset as usize;
        st.tlb_before_zero(byte_offset, len as u64);
        st.staging.wrote(byte_offset, len as u64);
        st.torn_before_write(byte_offset, len as u64);
        st.vram[o..o + len].fill(0);
    }

    fn vram_view(&self, blocks: usize) -> Result<*mut u8, Error> {
        self.fault("vram_view", blocks as u64)?;
        let len = blocks * BLOCK_SIZE as usize;
        // SAFETY: an anonymous inaccessible reservation.
        let base = unsafe {
            mmap(
                core::ptr::null_mut(),
                len,
                0,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if base as isize == -1 {
            return Err(ErrorKind::OutOfMemory.at("mock view reservation", 0u8, len));
        }
        Ok(base)
    }

    fn vram_view_block(&self, view: *mut u8, index: usize, vram_offset: u64) -> Result<(), Error> {
        self.fault("vram_view_block", index as u64)?;
        let st = self.state.borrow();
        if vram_offset as usize + BLOCK_SIZE as usize > st.vram.len() {
            return Err(ErrorKind::InvalidArgument.at("mock view block", vram_offset, 0u8));
        }
        let at = view.wrapping_add(index * BLOCK_SIZE as usize);
        // SAFETY: maps the vram file's block over the view's slot.
        let got = unsafe {
            mmap(
                at,
                BLOCK_SIZE as usize,
                PROT_READ | PROT_WRITE,
                MAP_SHARED | MAP_FIXED,
                st.vram.fd,
                vram_offset as i64,
            )
        };
        if got != at {
            return Err(ErrorKind::OutOfMemory.at("mock view block map", vram_offset, 0u8));
        }
        Ok(())
    }

    fn vram_unview(&self, view: *mut u8, blocks: usize) {
        // SAFETY: a view this mock made.
        unsafe { munmap(view.cast(), blocks * BLOCK_SIZE as usize) };
    }

    fn doorbell_bar_addr(&self) -> u64 {
        MOCK_DOORBELL_BAR
    }

    fn doorbell_bar_size(&self) -> u64 {
        8 * 1024 * 1024
    }

    fn doorbell_write64(&self, dword_index: u32, val: u64, _after: Barrier) {
        if self.dropped("doorbell_write64", dword_index.into(), val) {
            return;
        }
        self.note('d', dword_index as u64, val);
        self.state.borrow_mut().handle_doorbell(dword_index, val);
    }

    fn doorbell_write32(&self, dword_index: u32, val: u32, after: Barrier) {
        self.doorbell_write64(dword_index, val.into(), after);
    }

    fn write_barrier(&self) {
        if self.dropped("write_barrier", 0, 0) {
            return;
        }
        self.state.borrow_mut().staging.barrier();
    }

    async fn dma_alloc(&self, size: usize, align: usize) -> Result<DmaBuf, Error> {
        Self::dma_alloc(self, size, align)
    }

    fn dma_free(&self, buf: DmaBuf) {
        if buf.cpu_ptr.is_null() {
            return;
        }
        let mut st = self.state.borrow_mut();
        match st.dma.remove(&buf.device_addr) {
            Some((cpu_ptr, layout)) => {
                if !st.gone
                    && let Some(bus) = st.tlb.reaches_bus(buf.device_addr, layout.size() as u64)
                {
                    st.dma_freed_reachable.get_or_insert(bus);
                }
                // SAFETY: mapped by `dma_alloc` at this size.
                unsafe { _ = munmap(cpu_ptr.cast(), layout.size()) };
            }
            None => st.dma_freed_dead = Some(buf.device_addr),
        }
    }

    async fn scratch_alloc(&self, size: usize) -> Result<ScratchBuf, Error> {
        Self::scratch_alloc(self, size)
    }

    fn scratch_free(&self, buf: ScratchBuf) {
        if buf.is_empty() {
            return;
        }
        let key = buf.as_ptr() as usize;
        let mut st = self.state.borrow_mut();
        match st.scratch.remove(&key) {
            Some(alloc_size) => {
                // SAFETY: mapped by `scratch_alloc` at `alloc_size`.
                unsafe { _ = munmap(buf.as_ptr().cast(), alloc_size) };
            }
            None => st.scratch_freed_dead = Some(key),
        }
    }

    fn now_us(&self) -> u64 {
        self.state.borrow().now_us
    }

    async fn load_firmware(&self, name: &str, dst: &mut [u8]) -> Result<usize, Error> {
        Self::load_firmware(self, name, dst)
    }

    fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    fn resume(&self) -> &Resume {
        &self.resume
    }

    fn changed(&self, _key: usize) {}

    fn ended(&self) {
        self.state.borrow_mut().ended_told += 1;
    }

    fn log(&self, level: LogLevel, args: fmt::Arguments<'_>) {
        if level == LogLevel::Error {
            self.state.borrow_mut().errors.push(format!("{args}"));
        }
    }
}

impl Driver for MockPlatform {
    fn wait(&self, until: Until, _seen: u64) {
        let Until::Time(at) = until else {
            panic!("a task waits for a turn no other task is there to give up");
        };
        let left = at.saturating_sub(self.now_us());
        self.delay_us(u32::try_from(left).unwrap_or(u32::MAX));
    }

    fn changes(&self) -> u64 {
        0
    }
}
