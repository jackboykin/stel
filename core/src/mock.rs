use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::vec::Vec;
use std::{fmt, format};

use super::dcn::v4_1_0_regs as dcn;
use super::discovery_defs::{DISCOVERY_TMR_OFFSET, MMMP0_SMN_C2PMSG_33, MMRCC_CONFIG_MEMSIZE};
use super::error::{Error, ErrorKind};
use super::gc::v12_0_regs as gc;
use super::gmc::{gfxhub_v12_0_regs as gh, mmhub_v4_1_0_regs as mh};
use super::ih::v7_0_regs as ih_r;
use super::mem::{BLOCK_SIZE, VramAt, VramBlock};
use super::nbif::v6_3_1_regs as nbif;
use super::platform::{Barrier, DmaBuf, LogLevel, Platform};
use super::psp::gfx_if_defs::MBOX_READY_FLAG;
use super::psp::v14_0_regs as psp_r;
use super::reg::RegAt;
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

mod firmware;
mod ih;
mod model;
mod staging;
mod tlb;
mod torn;

pub use tlb::Reach;

pub const MOCK_VRAM_BYTES: usize = 128 * 1024 * 1024;
pub const MOCK_MC_BASE: u64 = 0x0000_0080_0000_0000;
/// Non-zero physical VRAM offset (`MMMC_VM_FB_OFFSET << 24 = 256 MiB`) so dropping
/// `fb_offset` from VM PT bases/PDEs or adding it to `mc_base` immediately fails tests.
pub const MOCK_FB_OFFSET: u64 = 0x10 << 24;
pub const MOCK_METRICS_COUNTER: u32 = 0x5eed;
pub const MOCK_DOORBELL_BAR: u64 = 0x0000_00fc_0000_0000;
const MOCK_FW_RESERVE_BYTES: u64 = 34 * 1024 * 1024;
const MOCK_FW_RESERVE_EXT_BYTES: u64 = 4 * 1024 * 1024;

pub const NAVI48_DISCOVERY: &[u8] = include_bytes!("../testdata/navi48-discovery.bin");

// Register bases as the card's table lists them (and amdgpu's sysfs
// `ip_discovery` reports), kept here apart from the parser so a parser
// that misreads the table addresses registers the oracle never answers.
const BASE_MP0: &[u32] = &[0x0001_6000, 0x0001_6200, 0x0001_ce00, 0x00dc_0000];
const BASE_MP1: &[u32] = BASE_MP0;
const BASE_GC: &[u32] = &[0x0000_1260, 0x0000_a000, 0x0001_c000, 0x0240_2c00];
const BASE_MMHUB: &[u32] = &[0x0001_a000, 0x0240_8800];
const BASE_NBIF: &[u32] = &[0x0000_0000, 0x0000_0014, 0x0000_0d20, 0x0001_0400];
const BASE_OSSSYS: &[u32] = &[0x0000_10a0, 0x0240_a000];
const BASE_DMU: &[u32] = &[0x0000_0012, 0x0000_00c0, 0x0000_34c0, 0x0000_9000];

#[derive(Clone, Copy, Default)]
struct MappedUserQueue {
    ring_va: u64,
    wptr_va: u64,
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
}

struct OracleState {
    pci_cfg: [u8; 4096],
    regs: BTreeMap<u32, u32>,
    vram: MockVram,
    /// Dma memory not yet freed, by device address.
    dma: BTreeMap<u64, Layout>,
    /// A device address freed that was not live.
    dma_freed_dead: Option<u64>,
    next_iova: u64,
    trace: Vec<(char, u64, u64)>,
    /// What can fail, counted: a call the host can fail is one, a command
    /// the firmware answers is one for each way it can go wrong. The one
    /// numbered `fail_at` does.
    fallible_calls: u64,
    fail_at: Option<u64>,
    failed: Option<&'static str>,
    /// The first access past the end of vram: the call and where.
    past_vram: Option<(&'static str, u64)>,
    /// Calls that write to the card, counted; the one numbered `drop_at` is
    /// dropped.
    writes: u64,
    drop_at: Option<u64>,
    dropped: Option<(&'static str, u64, u64)>,
    client_writing: bool,
    write_log: Vec<(&'static str, u64, u64)>,

    smu_fw_loaded: bool,
    smu_interrupts_ready: bool,
    smu_fw_ready_polls: u32,
    rlc_autoload_triggered: bool,
    rlc_autoloaded: bool,
    gc_touched_before_autoload: bool,
    sh_mem_bases_by_vmid: [Option<u32>; 16],
    rlc_sched_before_mes_enable: bool,
    smu_dpm_mask: u64,
    smu_dram_mc: u64,
    smu_unloaded: bool,
    smu_mode1_resets: u32,
    smu_dbg_seq: Vec<u8>,
    reset_sleep_remaining_ms: u32,
    reset_mmio_violated: bool,
    gfxhub_fb_overwritten: bool,

    psp_ring_vram: u64,
    psp_bl_cmds: Vec<u32>,
    psp_loaded_fw: Vec<u32>,

    mes_pipe_ring: [u64; 2],
    mes_pipe_rptr: [u64; 2],
    /// Where each pipe's doorbell last said its commands end.
    mes_pipe_wptr: [u64; 2],
    /// The queues run only when told to, not whenever the cpu waits.
    queues_held: bool,
    /// The queues run as soon as they are rung.
    queues_eager: bool,
    mes_pipe_db: [u32; 2],
    mes_opcodes: Vec<(usize, u32)>,
    mes_gfx_hqd_mask: u32,
    mes_compute_hqd_mask: [u32; 2],
    mes_agg_dbs: [u32; 5],
    mes_suspended: bool,
    /// The scheduler firmware has hung: it reads no more commands.
    mes_hung: bool,
    user_queues: Vec<MappedUserQueue>,
    tlb: tlb::Tlb,
    staging: staging::Staging,
    torn: torn::Torn,
    ih: ih::Ih,
    bad_ring_headers: Vec<(u64, u32)>,
    /// The first address the running queue touched and may not, and
    /// whether a fault stopped it.
    fault_va: core::cell::Cell<Option<u64>>,
    fault_stops: core::cell::Cell<bool>,

    fail_next_mes_inv_tlbs: bool,
    fail_mes_set_hw_rsrc: bool,
    reject_psp_bl_stage: Option<u32>,
    stall_mode1_c81: bool,
    shrink_rebar_on_mode1: bool,
    rebar_drift_writable_on_mode1: bool,
    bar0_restored_after_mode1: bool,
    rebar_written_with_mem_on: bool,
    rebar_written_after_bar0: bool,
    rebar_restore_writes: u32,
    wedge_pci_on_mode1: bool,
    wedged_post_reset: bool,
    mmio_while_wedged: bool,
    override_pfp_ver: Option<u32>,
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
            dma_freed_dead: None,
            next_iova: 0,
            trace: Vec::new(),
            fallible_calls: 0,
            writes: 0,
            drop_at: None,
            write_log: Vec::new(),
            client_writing: false,
            dropped: None,
            fail_at: None,
            past_vram: None,
            failed: None,
            smu_fw_loaded: false,
            smu_interrupts_ready: false,
            smu_fw_ready_polls: 0,
            rlc_autoload_triggered: false,
            rlc_autoloaded: false,
            gc_touched_before_autoload: false,
            sh_mem_bases_by_vmid: [None; 16],
            rlc_sched_before_mes_enable: false,
            smu_dpm_mask: 0,
            smu_dram_mc: 0,
            smu_unloaded: false,
            smu_mode1_resets: 0,
            smu_dbg_seq: Vec::new(),
            reset_sleep_remaining_ms: 0,
            reset_mmio_violated: false,
            gfxhub_fb_overwritten: false,
            psp_ring_vram: 0,
            psp_bl_cmds: Vec::new(),
            psp_loaded_fw: Vec::new(),
            mes_pipe_ring: [0; 2],
            mes_pipe_rptr: [0; 2],
            mes_pipe_wptr: [0; 2],
            queues_eager: false,
            queues_held: false,
            mes_pipe_db: [0; 2],
            mes_opcodes: Vec::new(),
            mes_gfx_hqd_mask: 0,
            mes_compute_hqd_mask: [0; 2],
            mes_agg_dbs: [0; 5],
            mes_suspended: false,
            mes_hung: false,
            user_queues: Vec::new(),
            tlb: tlb::Tlb::default(),
            staging: staging::Staging::default(),
            torn: torn::Torn::default(),
            ih: ih::Ih::default(),
            fault_va: core::cell::Cell::new(None),
            fault_stops: core::cell::Cell::new(false),
            bad_ring_headers: Vec::new(),
            fail_next_mes_inv_tlbs: false,
            fail_mes_set_hw_rsrc: false,
            reject_psp_bl_stage: None,
            stall_mode1_c81: false,
            shrink_rebar_on_mode1: false,
            rebar_drift_writable_on_mode1: false,
            bar0_restored_after_mode1: false,
            rebar_written_with_mem_on: false,
            rebar_written_after_bar0: false,
            rebar_restore_writes: 0,
            wedge_pci_on_mode1: false,
            wedged_post_reset: false,
            mmio_while_wedged: false,
            override_pfp_ver: None,
        }
    }
}

#[derive(Clone)]
pub struct MockPlatform {
    state: Rc<RefCell<OracleState>>,
}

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
    fn note(&self, space: char, at: u64, val: u64) {
        let mut st = self.state.borrow_mut();
        assert!(st.trace.len() < CALLS_BOUND, "{ENDLESS}");
        st.trace.push((space, at, val));
    }

    /// Counts a call the host can fail, and fails the one `fail_at` chose.
    fn fault(&self, call: &'static str) -> Result<(), Error> {
        let mut st = self.state.borrow_mut();
        let n = st.fallible_calls;
        match st.failure(call, 1) {
            Some(_) => Err(ErrorKind::InvalidArgument.at("injected platform failure", n, 0u8)),
            None => Ok(()),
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

    /// Counts a call that writes to the card, and drops the one `drop_at`
    /// chose: the call returns as if it had written. A vram write of what is
    /// already there is not counted: dropping it could change nothing.
    fn dropped(&self, call: &'static str, at: u64, val: u64) -> bool {
        let mut st = self.state.borrow_mut();
        if st.client_writing {
            return false;
        }
        let n = st.writes;
        st.writes += 1;
        assert!(st.write_log.len() < CALLS_BOUND, "{ENDLESS}");
        st.write_log.push((call, at, val));
        let drop = st.drop_at == Some(n);
        if drop {
            st.dropped = Some((call, at, val));
        }
        drop
    }

    /// A word of vram as a client's cpu view of it reads, which is not a
    /// call of the driver's and cannot fail.
    pub fn client_read32(&self, at: u64) -> u32 {
        self.state.borrow().cpu_u32_vram(at)
    }

    /// Writes a client makes through the card's memory, not the driver's:
    /// they are not counted or dropped.
    pub fn as_client<T>(&self, writes: impl FnOnce() -> T) -> T {
        self.state.borrow_mut().client_writing = true;
        let done = writes();
        self.state.borrow_mut().client_writing = false;
        done
    }

    /// Drop the `n`th call that writes to the card, counting from the first.
    pub fn drop_at(&self, n: u64) {
        self.state.borrow_mut().drop_at = Some(n);
    }

    pub fn writes(&self) -> u64 {
        self.state.borrow().writes
    }

    /// Every write counted, in order: the call, where and what.
    pub fn write_log(&self) -> Vec<(&'static str, u64, u64)> {
        self.state.borrow().write_log.clone()
    }

    /// The write `drop_at` dropped, once it has: the call, where and what.
    pub fn dropped_write(&self) -> Option<(&'static str, u64, u64)> {
        self.state.borrow().dropped
    }

    /// Fail the `n`th of what can fail, counting from the card's first.
    pub fn fail_at(&self, n: u64) {
        self.state.borrow_mut().fail_at = Some(n);
    }

    pub fn fallible_calls(&self) -> u64 {
        self.state.borrow().fallible_calls
    }

    /// The call `fail_at` failed, once it has.
    pub fn failed(&self) -> Option<&'static str> {
        self.state.borrow().failed
    }

    /// Dma allocations not yet freed.
    pub fn dma_live(&self) -> usize {
        self.state.borrow().dma.len()
    }

    pub fn trace(&self) -> std::string::String {
        self.state
            .borrow()
            .trace
            .iter()
            .map(|&(space, at, val)| format!("{space} {at:x} {val:x}\n"))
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
        st.regs.insert(
            reg_addr!(BASE_NBIF, nbif::RCC_STRAP0_RCC_DEV0_EPF0_STRAP0),
            1 << 24,
        );
        st.regs.insert(MMMP0_SMN_C2PMSG_33.dword(), 0x8000_0000);
        st.regs
            .insert(MMRCC_CONFIG_MEMSIZE.dword(), (MOCK_VRAM_BYTES >> 20) as u32);
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::MMMC_VM_FB_LOCATION_BASE),
            (MOCK_MC_BASE >> 24) as u32,
        );
        // Non-zero FB_OFFSET catches any bug that wrongly adds `fb_offset` to `mc_base`
        // OR forgets to add `fb_offset` to physical VRAM page-table addresses.
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::MMMC_VM_FB_OFFSET),
            (MOCK_FB_OFFSET >> 24) as u32,
        );
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::MMVM_L2_CNTL3),
            mh::MMVM_L2_CNTL3_DEFAULT,
        );
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::MMVM_L2_CNTL4),
            mh::MMVM_L2_CNTL4_DEFAULT,
        );
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::MMVM_L2_CNTL5),
            mh::MMVM_L2_CNTL5_DEFAULT,
        );
        st.regs.insert(
            reg_addr!(BASE_GC, gh::GCMC_VM_FB_LOCATION_BASE),
            (MOCK_MC_BASE >> 24) as u32,
        );
        st.regs.insert(
            reg_addr!(BASE_GC, gh::GCVM_L2_CNTL3),
            gh::GCVM_L2_CNTL3_DEFAULT,
        );
        st.regs.insert(
            reg_addr!(BASE_GC, gh::GCVM_L2_CNTL4),
            gh::GCVM_L2_CNTL4_DEFAULT,
        );
        st.regs.insert(
            reg_addr!(BASE_GC, gh::GCVM_L2_CNTL5),
            gh::GCVM_L2_CNTL5_DEFAULT,
        );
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

        let mm_eng_dist =
            mh::MMVM_INVALIDATE_ENG1_REQ.offset() - mh::MMVM_INVALIDATE_ENG0_REQ.offset();
        st.regs.insert(
            reg_addr!(BASE_MMHUB, mh::MMVM_INVALIDATE_ENG0_SEM) + mm_eng_dist * 17,
            1,
        );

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

        if lit_scanout {
            st.regs
                .insert(reg_addr!(BASE_DMU, dcn::OTG0_OTG_CONTROL), 1);
            st.regs
                .insert(reg_addr!(BASE_DMU, dcn::HUBP0_DCHUBP_CNTL), 0);
            st.regs.insert(
                reg_addr!(BASE_DMU, dcn::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION),
                3840 | (2160 << 16),
            );
            st.regs.insert(
                reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_SURFACE_PITCH),
                3839,
            );
            st.regs.insert(
                reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS),
                MOCK_MC_BASE as u32,
            );
            st.regs.insert(
                reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH),
                (MOCK_MC_BASE >> 32) as u32,
            );
            st.vram[0..4].copy_from_slice(&0x5ca0_1234u32.to_le_bytes());
        } else {
            st.regs
                .insert(reg_addr!(BASE_DMU, dcn::OTG0_OTG_CONTROL), 0);
            st.regs
                .insert(reg_addr!(BASE_DMU, dcn::HUBP0_DCHUBP_CNTL), 1 << 1);
        }

        let tmr_off = MOCK_VRAM_BYTES - (DISCOVERY_TMR_OFFSET as usize);
        st.vram[tmr_off..tmr_off + NAVI48_DISCOVERY.len()].copy_from_slice(NAVI48_DISCOVERY);

        Self {
            state: Rc::new(RefCell::new(st)),
        }
    }

    /// Let the card run all it has been handed.
    pub fn run_gpu(&self) {
        let mut st = self.state.borrow_mut();
        st.run_firmware();
        st.run_queues();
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

    pub fn set_fail_next_mes_inv_tlbs(&self, v: bool) {
        self.state.borrow_mut().fail_next_mes_inv_tlbs = v;
    }

    pub fn set_fail_mes_set_hw_rsrc(&self, v: bool) {
        self.state.borrow_mut().fail_mes_set_hw_rsrc = v;
    }

    pub fn assert_engines_quiesced(&self) {
        let st = self.state.borrow();
        let mes_cntl = *st
            .regs
            .get(&reg_addr!(BASE_GC, gc::CP_MES_CNTL))
            .unwrap_or(&0);
        assert_ne!(
            mes_cntl & gc::CP_MES_CNTL_MES_HALT.mask(),
            0,
            "MES must be halted on teardown (CP_MES_CNTL=0x{mes_cntl:08x})"
        );
        assert_eq!(
            mes_cntl
                & (gc::CP_MES_CNTL_MES_PIPE0_ACTIVE.mask()
                    | gc::CP_MES_CNTL_MES_PIPE1_ACTIVE.mask()),
            0,
            "MES pipes must be inactive on teardown (CP_MES_CNTL=0x{mes_cntl:08x})"
        );

        let me_cntl = *st
            .regs
            .get(&reg_addr!(BASE_GC, gc::CP_ME_CNTL))
            .unwrap_or(&0);
        assert_eq!(
            me_cntl & (gc::CP_ME_CNTL_PFP_HALT.mask() | gc::CP_ME_CNTL_ME_HALT.mask()),
            gc::CP_ME_CNTL_PFP_HALT.mask() | gc::CP_ME_CNTL_ME_HALT.mask(),
            "CP PFP/ME must be halted on teardown (CP_ME_CNTL=0x{me_cntl:08x})"
        );

        let mec_cntl = *st
            .regs
            .get(&reg_addr!(BASE_GC, gc::CP_MEC_RS64_CNTL))
            .unwrap_or(&0);
        assert_ne!(
            mec_cntl & gc::CP_MEC_RS64_CNTL_MEC_HALT.mask(),
            0,
            "CP MEC must be halted on teardown (CP_MEC_RS64_CNTL=0x{mec_cntl:08x})"
        );

        let ih_cntl = *st
            .regs
            .get(&reg_addr!(BASE_OSSSYS, ih_r::IH_RB_CNTL))
            .unwrap_or(&0);
        assert_eq!(
            ih_cntl & ih_r::IH_RB_CNTL_RB_ENABLE.mask(),
            0,
            "IH ring must be disabled on teardown (IH_RB_CNTL=0x{ih_cntl:08x})"
        );

        let psp_ring_sz = *st
            .regs
            .get(&reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_71))
            .unwrap_or(&0);
        assert_eq!(psp_ring_sz, 0, "PSP KM ring must be destroyed on teardown");
        assert!(
            st.smu_unloaded,
            "SMU PrepareMp1ForUnload must be sent on teardown"
        );
    }

    pub fn set_reject_psp_bl_stage(&self, bl_cmd: Option<u32>) {
        self.state.borrow_mut().reject_psp_bl_stage = bl_cmd;
    }

    pub fn set_stall_mode1_c81(&self, v: bool) {
        self.state.borrow_mut().stall_mode1_c81 = v;
    }

    pub fn set_shrink_rebar_on_mode1(&self, v: bool) {
        self.state.borrow_mut().shrink_rebar_on_mode1 = v;
    }

    pub fn set_rebar_drift_writable_on_mode1(&self, v: bool) {
        self.state.borrow_mut().rebar_drift_writable_on_mode1 = v;
    }

    pub fn rebar_restore_stats(&self) -> (u32, bool, bool) {
        let st = self.state.borrow();
        (
            st.rebar_restore_writes,
            st.rebar_written_with_mem_on,
            st.rebar_written_after_bar0,
        )
    }

    pub fn set_wedge_pci_on_mode1(&self, v: bool) {
        self.state.borrow_mut().wedge_pci_on_mode1 = v;
    }

    pub fn mmio_while_wedged(&self) -> bool {
        self.state.borrow().mmio_while_wedged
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
            .insert(reg_addr!(BASE_MMHUB, mh::MMMC_VM_FB_LOCATION_BASE), 0);
    }

    pub fn mmhub_ctx0_written(&self) -> bool {
        self.state
            .borrow()
            .regs
            .contains_key(&reg_addr!(BASE_MMHUB, mh::MMVM_CONTEXT0_CNTL))
    }

    pub fn gc_touched_before_autoload(&self) -> bool {
        self.state.borrow().gc_touched_before_autoload
    }

    pub fn smu_mode1_resets(&self) -> u32 {
        self.state.borrow().smu_mode1_resets
    }

    pub fn psp_bl_cmds(&self) -> Vec<u32> {
        self.state.borrow().psp_bl_cmds.clone()
    }

    pub fn psp_loaded_fw_types(&self) -> Vec<u32> {
        self.state.borrow().psp_loaded_fw.clone()
    }

    pub fn mes_opcodes(&self) -> Vec<(usize, u32)> {
        self.state.borrow().mes_opcodes.clone()
    }

    /// Where in vram the gpu would read `va`, or write it, through the page
    /// tables rooted at `root_pd`, by the model's own walk.
    pub fn gpu_sees(&self, root_pd: u64, va: u64, write: bool) -> Option<u64> {
        let need = if write {
            AMDGPU_PTE_WRITEABLE
        } else {
            AMDGPU_PTE_READABLE
        };
        let st = self.state.borrow();
        st.staging.unobserved(|| st.translate_va(root_pd, va, need))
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
        assert_eq!(
            st.dma_freed_dead, None,
            "dma memory freed that was not live"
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
            .get(&reg_addr!(BASE_MMHUB, mh::MMVM_L2_CNTL3))
            .unwrap_or(&0);
        let gc_l2_3 = *st
            .regs
            .get(&reg_addr!(BASE_GC, gh::GCVM_L2_CNTL3))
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
                mh::MMVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32,
            ))
            .unwrap_or(&0);
        let gc_pf_lo = *st
            .regs
            .get(&reg_addr!(
                BASE_GC,
                gh::GCVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32,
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
            .get(&reg_addr!(BASE_MMHUB, mh::MMVM_L2_PROTECTION_FAULT_CNTL2))
            .unwrap_or(&0);
        let gc_pf2 = *st
            .regs
            .get(&reg_addr!(BASE_GC, gh::GCVM_L2_PROTECTION_FAULT_CNTL2))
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
                mh::MMVM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32
            )),
            Some(&0)
        );
        assert_eq!(
            st.regs.get(&reg_addr!(
                BASE_MMHUB,
                mh::MMVM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32
            )),
            Some(&0)
        );
        let mm_ctx0_base = (*st
            .regs
            .get(&reg_addr!(
                BASE_MMHUB,
                mh::MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32,
            ))
            .unwrap_or(&0) as u64)
            | ((*st
                .regs
                .get(&reg_addr!(
                    BASE_MMHUB,
                    mh::MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32,
                ))
                .unwrap_or(&0) as u64)
                << 32);
        let gc_ctx0_base = (*st
            .regs
            .get(&reg_addr!(
                BASE_GC,
                gh::GCVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32,
            ))
            .unwrap_or(&0) as u64)
            | ((*st
                .regs
                .get(&reg_addr!(
                    BASE_GC,
                    gh::GCVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32,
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
        self.fault("pci_read_u16")?;
        let st = self.state.borrow();
        let o = offset as usize;
        if o + 2 > st.pci_cfg.len() {
            return Err(ErrorKind::InvalidArgument.at("mock access", o, 0u8));
        }
        Ok(u16::from_le_bytes([st.pci_cfg[o], st.pci_cfg[o + 1]]))
    }

    fn pci_read_u32(&self, offset: u16) -> Result<u32, Error> {
        self.fault("pci_read_u32")?;
        let st = self.state.borrow();
        let o = offset as usize;
        let Some(bytes) = st.pci_cfg.get(o..).and_then(<[u8]>::first_chunk) else {
            return Err(ErrorKind::InvalidArgument.at("mock access", o, 0u8));
        };
        Ok(u32::from_le_bytes(*bytes))
    }

    fn pci_write_u16(&self, offset: u16, val: u16) -> Result<(), Error> {
        self.fault("pci_write_u16")?;
        if self.dropped("pci_write_u16", offset.into(), val.into()) {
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
        self.fault("pci_write_u32")?;
        if self.dropped("pci_write_u32", offset.into(), val.into()) {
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

    fn mmio_size(&self) -> usize {
        512 * 1024
    }

    fn mmio_read32(&self, at: RegAt) -> u32 {
        let dword_offset = at.dword();
        let mut st = self.state.borrow_mut();
        if st.reset_sleep_remaining_ms > 0 {
            st.reset_mmio_violated = true;
            return u32::MAX;
        }
        if st.wedged_post_reset {
            st.mmio_while_wedged = true;
            return u32::MAX;
        }
        if !st.pci_mmio_decoded() {
            return u32::MAX;
        }
        if !st.rlc_autoloaded && st.is_gc_reg(dword_offset) {
            st.gc_touched_before_autoload = true;
        }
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
        if !self.in_vram("vram_read32", byte_offset, 4) {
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
        {
            return;
        }
        let mut st = self.state.borrow_mut();
        st.tlb_before_other_write(byte_offset, len);
        st.staging.wrote(byte_offset, len);
        st.torn_before_write(byte_offset, len);
        for (at, &dw) in (byte_offset..).step_by(4).zip(src) {
            st.trace.push(('v', at, dw as u64));
            st.write_u32_vram(at, dw);
        }
    }

    fn vram_read64(&self, at: VramAt) -> u64 {
        let byte_offset = at.offset();
        if !self.in_vram("vram_read64", byte_offset, 8) {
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
        if !self.in_vram("vram_read_bytes", byte_offset, dst.len() as u64) {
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
        self.fault("vram_view")?;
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
        self.fault("vram_view_block")?;
        let st = self.state.borrow();
        if vram_offset as usize + BLOCK_SIZE as usize > st.vram.len() {
            return Err(ErrorKind::InvalidArgument.at("mock view block", vram_offset, 0u8));
        }
        // SAFETY: maps the vram file's block over the view's slot.
        let at = view.wrapping_add(index * BLOCK_SIZE as usize);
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

    fn write_barrier(&self) {
        if self.dropped("write_barrier", 0, 0) {
            return;
        }
        self.state.borrow_mut().staging.barrier();
    }

    fn dma_alloc(&mut self, size: usize, align: usize) -> Result<DmaBuf, Error> {
        self.fault("dma_alloc")?;
        let layout = Layout::from_size_align(size.max(4096), align.max(4096))
            .map_err(|_| ErrorKind::InvalidArgument.at("mock dma layout", size, align))?;
        let cpu_ptr = unsafe { alloc_zeroed(layout) };
        if cpu_ptr.is_null() {
            return Err(ErrorKind::OutOfMemory.at("mock dma alloc", 0u8, size));
        }
        let mut st = self.state.borrow_mut();
        let iova = st.next_iova;
        st.next_iova += layout.size() as u64;
        st.dma.insert(iova, layout);
        Ok(DmaBuf {
            cpu_ptr,
            device_addr: iova,
            size: layout.size(),
        })
    }

    fn dma_free(&mut self, buf: DmaBuf) {
        if buf.cpu_ptr.is_null() {
            return;
        }
        let mut st = self.state.borrow_mut();
        match st.dma.remove(&buf.device_addr) {
            Some(layout) => unsafe { dealloc(buf.cpu_ptr, layout) },
            None => st.dma_freed_dead = Some(buf.device_addr),
        }
    }

    fn delay_us(&self, _us: u32) {
        self.state.borrow_mut().wait();
    }

    fn sleep_ms(&self, ms: u32) {
        let mut st = self.state.borrow_mut();
        st.wait();
        st.reset_sleep_remaining_ms = st.reset_sleep_remaining_ms.saturating_sub(ms);
    }

    fn load_firmware(&self, name: &str, dst: &mut [u8]) -> Result<usize, Error> {
        self.fault("load_firmware")?;
        let pfp_ver = self.state.borrow().override_pfp_ver.unwrap_or(3220);
        let blob = match name {
            "psp_14_0_3_sos.bin" => firmware::psp_package(),
            "smu_14_0_3.bin" => firmware::smc(),
            "sdma_7_0_1.bin" => firmware::sdma_v3(),
            "gc_12_0_1_imu.bin" => firmware::imu(),
            "gc_12_0_1_rlc.bin" => firmware::rlc(),
            "gc_12_0_1_pfp.bin" => firmware::rs64(pfp_ver, 0x0000_2000),
            "gc_12_0_1_me.bin" => firmware::rs64(3110, 0x0000_2000),
            "gc_12_0_1_mec.bin" => firmware::rs64(3490, 0x0000_2000),
            "gc_12_0_1_uni_mes.bin" => firmware::uni_mes(0x0097),
            _ => return Err(ErrorKind::FirmwareMissing.at("mock firmware", 0u8, 0u8)),
        };
        if blob.len() > dst.len() {
            return Err(ErrorKind::OutOfMemory.at("mock firmware size", 0u8, blob.len()));
        }
        dst[..blob.len()].copy_from_slice(&blob);
        Ok(blob.len())
    }

    fn log(&self, _level: LogLevel, _args: fmt::Arguments<'_>) {}
}
