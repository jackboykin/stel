use super::super::card::level;
use super::super::discovery_defs::UVD_HWID;
use super::super::error::{Error, ErrorKind};
use super::super::gmc::v12_0::{GmcConfig, MmhubContext};
use super::super::ledger::{Event, Wait};
use super::super::list::List;
use super::super::mem::{PAGE_SIZE, VramBlock};
use super::super::mes::v12_0::MES_VMIDS;
use super::super::nbif::v6_3_1::{Hdp, VCN_DOORBELLS, flush_hdp, route_vcn_doorbells};
use super::super::platform::{
    LogLevel, Platform, field_get, field_set, flush_mmio_read, ring_doorbell32, rreg32, wreg32,
};
use super::super::pm4::{HANG_MS, IndirectBuffer, OFF_FENCE, Stood};
use super::super::props::IpTable;
use super::super::psp::gfx_if_defs::GFX_FW_TYPE_VCN0_RAM;
use super::super::psp::v14_0::PspContext;
use super::super::reg::{Reg, RegAt};
use super::super::smu::v14_0_2::SmuState;
use super::super::smu::v14_0_2_defs::{PPSMC_MSG_POWERDOWNVCN, PPSMC_MSG_POWERUPVCN};
use super::super::state::{At, Block, Shown, shown};
use super::super::step;
use super::super::sync::{Before, Token};
use super::v5_0_0_regs::{
    AMDGPU_FW_SHARED_FLAG_0_UNIFIED_QUEUE, AMDGPU_VCN_CONTEXT_SIZE,
    AMDGPU_VCN_SMU_DPM_INTERFACE_FLAG, AMDGPU_VCN_STACK_SIZE, FW_QUEUE_DPG_HOLD_OFF,
    FW_QUEUE_RING_RESET, FW_SHARED_PRESENT_FLAG_0, FW_SHARED_SIZE, FW_SHARED_SQ_IS_ENABLED,
    FW_SHARED_SQ_QUEUE_MODE, UVD_GFX10_ADDR_CONFIG, UVD_LMI_CTRL, UVD_LMI_CTRL_CRC_RESET,
    UVD_LMI_CTRL_DATA_COHERENCY_EN, UVD_LMI_CTRL_MASK_MC_URGENT, UVD_LMI_CTRL_REQ_MODE,
    UVD_LMI_CTRL_VCPU_DATA_COHERENCY_EN, UVD_LMI_CTRL_WRITE_CLEAN_TIMER,
    UVD_LMI_CTRL_WRITE_CLEAN_TIMER_EN, UVD_LMI_CTRL2, UVD_LMI_CTRL2_RE_OFLD_MIF_WR_REQ_NUM,
    UVD_LMI_VCPU_CACHE_64BIT_BAR_HIGH, UVD_LMI_VCPU_CACHE_64BIT_BAR_LOW,
    UVD_LMI_VCPU_CACHE1_64BIT_BAR_HIGH, UVD_LMI_VCPU_CACHE1_64BIT_BAR_LOW,
    UVD_LMI_VCPU_CACHE2_64BIT_BAR_HIGH, UVD_LMI_VCPU_CACHE2_64BIT_BAR_LOW,
    UVD_LMI_VCPU_NC0_64BIT_BAR_HIGH, UVD_LMI_VCPU_NC0_64BIT_BAR_LOW, UVD_MASTINT_EN,
    UVD_MASTINT_EN_VCPU_EN, UVD_POWER_STATUS, UVD_POWER_STATUS__UVD_POWER_STATUS_TILES_OFF,
    UVD_POWER_STATUS_UVD_PG_EN, UVD_POWER_STATUS_UVD_PG_MODE, UVD_POWER_STATUS_UVD_POWER_STATUS,
    UVD_RB_BASE_HI, UVD_RB_BASE_LO, UVD_RB_RPTR, UVD_RB_SIZE, UVD_RB_WPTR, UVD_RB_WPTR_RB_WPTR,
    UVD_STATUS, UVD_VCPU_CACHE_OFFSET0, UVD_VCPU_CACHE_OFFSET1, UVD_VCPU_CACHE_OFFSET2,
    UVD_VCPU_CACHE_SIZE0, UVD_VCPU_CACHE_SIZE1, UVD_VCPU_CACHE_SIZE2, UVD_VCPU_CNTL,
    UVD_VCPU_CNTL_BLK_RST, UVD_VCPU_CNTL_CLK_EN, UVD_VCPU_CNTL_PRB_TIMEOUT_VAL,
    UVD_VCPU_NONCACHE_OFFSET0, UVD_VCPU_NONCACHE_SIZE0, VCN_AON_IP_ADDRESS, VCN_AON_SOC_ADDRESS,
    VCN_ENC_CMD_END, VCN_ENC_CMD_FENCE, VCN_ENC_CMD_IB, VCN_ENC_CMD_NO_OP, VCN_ENC_CMD_TRAP,
    VCN_RB_ENABLE, VCN_RB_ENABLE_RB1_EN, VCN_RB1_DB_CTRL, VCN_RB1_DB_CTRL_EN,
    VCN_RB1_DB_CTRL_OFFSET, VCN_VID_IP_ADDRESS, VCN_VID_SOC_ADDRESS,
};

const CONTEXT_AT: u64 = AMDGPU_VCN_STACK_SIZE as u64;
const SHARED_AT: u64 = CONTEXT_AT + AMDGPU_VCN_CONTEXT_SIZE as u64;
const SHARED_BYTES: u64 = FW_SHARED_SIZE.next_multiple_of(PAGE_SIZE);
const RING_AT: u64 = SHARED_AT + SHARED_BYTES;
const RING_WORDS: u32 = (PAGE_SIZE / 4) as u32;

/// The ring's pointers have no bits below this many words, so every
/// submission is padded to it.
const SUBMIT_WORDS: u32 = 1 << UVD_RB_WPTR_RB_WPTR.shift();

const START_REGS: usize = 23;

const DOORBELL: u32 = VCN_DOORBELLS + 2;

/// The mmhub contexts the scheduler is not given. Each space with a video
/// queue holds one of its own: the block keeps what it read through a
/// context from one job to the next, so two spaces cannot share one.
const CONTEXTS: u16 = !MES_VMIDS & !1;

pub(crate) const MAX_IBS: usize = 8;

const JOB_WORDS: usize = 5 * MAX_IBS + 2 * 4 + 2;

pub(crate) const MAX_VIDEO_QUEUES: u32 = 16;

/// Match `VCN_IDLE_TIMEOUT` in amdgpu to avoid cycling power between streams.
pub(crate) const VIDEO_IDLE_MS: u32 = 1000;
pub(crate) const WAITING_PER_QUEUE: usize = 2;
const WAITING: usize = MAX_VIDEO_QUEUES as usize * WAITING_PER_QUEUE;

#[derive(Clone, Copy)]
pub(crate) struct Job {
    pub context: u32,
    pub ibs: List<IndirectBuffer, MAX_IBS>,
    pub queue: VramBlock,
    pub seq: u64,
}

impl Job {
    pub(crate) fn new(
        context: MmhubContext,
        ibs: &[IndirectBuffer],
        queue: VramBlock,
        seq: u64,
    ) -> Result<Self, Error> {
        let mut list = List::new(IndirectBuffer { va: 0, dwords: 0 });
        if !list.extend(ibs) {
            return Err(ErrorKind::InvalidArgument
                .at("indirect buffers per video job", 0u8, ibs.len())
                .want(MAX_IBS));
        }
        if let Some(ib) = ibs.iter().find(|ib| ib.va & 3 != 0 || ib.dwords == 0) {
            return Err(ErrorKind::InvalidArgument.at(
                "indirect buffer dwords at va",
                ib.va,
                ib.dwords,
            ));
        }
        Ok(Self {
            context: context.number(),
            ibs: list,
            queue,
            seq,
        })
    }
}

/// An entry whose count is 0 is free.
pub(crate) struct Waiting {
    jobs: [(u64, Job); WAITING],
    came: u64,
}

impl Waiting {
    pub(crate) fn push(&mut self, job: Job) -> Result<(), Error> {
        let theirs = |&&(came, j): &&(u64, Job)| came != 0 && j.queue == job.queue;
        let full = self
            .jobs
            .iter()
            .filter(theirs)
            .nth(WAITING_PER_QUEUE - 1)
            .is_some();
        let free = self.jobs.iter_mut().find(|(came, _)| *came == 0);
        match free {
            Some(entry) if !full => {
                self.came = self.came.saturating_add(1);
                *entry = (self.came, job);
                Ok(())
            }
            _ => Err(ErrorKind::QueueFull
                .at("video jobs waiting, of the queue at", 0u8, job.queue.0)
                .want(WAITING_PER_QUEUE)),
        }
    }

    fn oldest(&mut self) -> Option<&mut (u64, Job)> {
        (self.jobs.iter_mut())
            .filter(|(came, _)| *came != 0)
            .min_by_key(|(came, _)| *came)
    }

    pub(crate) fn forget(&mut self, queue: VramBlock) {
        for (came, job) in &mut self.jobs {
            if job.queue == queue {
                *came = 0;
            }
        }
    }
}

pub(crate) const SHOWN: Block = Block::new(
    "vcn",
    &[
        shown!(UVD_HWID, UVD_POWER_STATUS),
        shown!(UVD_HWID, UVD_STATUS),
        shown!(UVD_HWID, UVD_RB_RPTR),
        shown!(UVD_HWID, UVD_RB_WPTR),
        shown!(UVD_HWID, VCN_RB_ENABLE),
        shown!(UVD_HWID, VCN_RB1_DB_CTRL),
    ],
);

/// Where the ring's last job ends: the ring is free once it has read to
/// there, or moved on to another job or state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Drain {
    end: u32,
    pub(crate) start: u32,
    handed: u64,
}

impl Drain {
    /// Wait for the ring to have read to `self.end`, or for the ring to
    /// have moved past this job. One that stays on it past `HANG_MS` has
    /// hung.
    pub(crate) async fn wait<P: Platform>(
        self,
        p: &P,
        held: &mut Token<impl Before<level::Part>>,
        v: &impl VideoDoor,
    ) -> Result<(), Hung> {
        let pace = (20_000, HANG_MS * 1000);
        match step::until(
            p,
            Wait::VideoRing,
            pace,
            || v.ring(held, |ring| ring.draining(p, self)),
            |r| r.is_none(),
        )
        .await
        {
            Ok(_) => Ok(()),
            Err(read) => Err(Hung {
                start: self.start,
                handed: self.handed,
                why: ErrorKind::QueueTimeout
                    .at("video ring read to", self.end, read.unwrap_or(u32::MAX))
                    .want(self.end),
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pumped {
    Idle,
    Running,
    /// The job handed last has written its fence, and the ring has not
    /// read to its end: the card passes over a job handed before it has,
    /// so none is.
    Draining(Drain),
}

#[derive(Clone, Copy, Debug)]
pub struct Hung {
    pub start: u32,
    pub handed: u64,
    pub why: Error,
}

pub(crate) enum Wake {
    Off,
    Down(VramBlock),
    Running,
    Lost,
}

pub(crate) enum Stop {
    Off,
    Running(Vcn),
    Down(VramBlock),
    Lost,
}

enum RingState {
    Off,
    Running(Vcn),
    Down(Option<VramBlock>),
    Lost,
}

/// The video block's ring once it is started, and the jobs that wait for
/// it. A submission touches nothing else of the card, so this is kept
/// apart from the rest: a submit adds its job and hands over the oldest
/// if the ring is free, in a few instructions, whatever the card is
/// being asked meanwhile.
pub struct VideoRing {
    state: RingState,
    waiting: Waiting,
    /// How many tasks hold the ring still, to change what its jobs read
    /// through: none is handed while one does.
    stills: u32,
    free: u16,
    starts: u32,
    hung: List<VramBlock, { MAX_VIDEO_QUEUES as usize }>,
}

/// The way to the video ring, which a lock keeps.
pub trait VideoDoor {
    fn ring<K: Before<level::Part>, U>(
        &self,
        held: &mut Token<K>,
        f: impl FnOnce(&mut VideoRing) -> U,
    ) -> U;
}

/// Hand the ring its next job, waiting out the end of the last where the
/// card needs that. Whether a job runs.
pub(crate) async fn pump<P: Platform>(
    p: &P,
    held: &mut Token<impl Before<level::Part>>,
    v: &impl VideoDoor,
) -> Result<bool, Hung> {
    loop {
        match v.ring(held, |ring| ring.look(p)) {
            Pumped::Draining(drain) => drain.wait(p, held, v).await?,
            Pumped::Running => return Ok(true),
            Pumped::Idle => return Ok(false),
        }
    }
}

impl Default for VideoRing {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoRing {
    pub const fn new() -> Self {
        let none = Job {
            context: 0,
            ibs: List::new(IndirectBuffer { va: 0, dwords: 0 }),
            queue: VramBlock(0),
            seq: 0,
        };
        Self {
            state: RingState::Off,
            waiting: Waiting {
                jobs: [(0, none); WAITING],
                came: 0,
            },
            stills: 0,
            free: CONTEXTS,
            starts: 0,
            hung: List::new(VramBlock(0)),
        }
    }

    pub(crate) fn start(&mut self, vcn: Vcn) {
        self.starts = self.starts.wrapping_add(1);
        self.state = RingState::Running(vcn);
    }

    pub(crate) fn fail<P: Platform>(&mut self, p: &P, hung: Hung) -> Option<Vcn> {
        if self.starts != hung.start {
            return None;
        }
        let vcn = match core::mem::replace(&mut self.state, RingState::Down(None)) {
            RingState::Running(vcn)
                if vcn.handed == hung.handed && rreg32(p, vcn.rptr) != vcn.wptr =>
            {
                vcn
            }
            other => {
                self.state = other;
                return None;
            }
        };
        if let Some((queue, _)) = vcn.ran {
            self.waiting.forget(queue);
            if !self.hung(queue) {
                _ = self.hung.push(queue);
            }
        }
        Some(vcn)
    }

    pub(crate) fn park(&mut self, block: VramBlock) {
        self.state = RingState::Down(Some(block));
    }

    pub(crate) fn mark_off(&mut self) {
        self.state = RingState::Off;
    }

    pub(crate) fn running(&self) -> bool {
        matches!(self.state, RingState::Running(_))
    }

    pub(crate) fn is_off(&self) -> bool {
        matches!(self.state, RingState::Off)
    }

    pub(crate) fn is_down(&self) -> bool {
        matches!(self.state, RingState::Down(_))
    }

    pub(crate) fn down(&self) -> bool {
        matches!(self.state, RingState::Down(_))
            && self.waiting.jobs.iter().any(|(came, _)| *came != 0)
    }

    pub(crate) fn begin_wake(&mut self) -> Wake {
        match core::mem::replace(&mut self.state, RingState::Lost) {
            RingState::Off => Wake::Off,
            RingState::Down(Some(block)) => {
                self.state = RingState::Down(None);
                Wake::Down(block)
            }
            RingState::Running(vcn) => {
                self.state = RingState::Running(vcn);
                Wake::Running
            }
            other @ (RingState::Down(None) | RingState::Lost) => {
                self.state = other;
                Wake::Lost
            }
        }
    }

    pub(crate) fn begin_stop(&mut self) -> Stop {
        match core::mem::replace(&mut self.state, RingState::Lost) {
            RingState::Off => {
                self.state = RingState::Off;
                Stop::Off
            }
            RingState::Running(vcn) => Stop::Running(vcn),
            RingState::Down(Some(block)) => {
                self.state = RingState::Off;
                Stop::Down(block)
            }
            other @ (RingState::Down(None) | RingState::Lost) => {
                self.state = other;
                Stop::Lost
            }
        }
    }

    pub(crate) fn draining<P: Platform>(&self, p: &P, drain: Drain) -> Option<u32> {
        let RingState::Running(vcn) = &self.state else {
            return None;
        };
        if self.starts != drain.start || vcn.handed != drain.handed {
            return None;
        }
        let rptr = rreg32(p, vcn.rptr);
        (rptr != drain.end).then_some(rptr)
    }

    #[cfg(test)]
    pub(crate) const fn starts(&self) -> u32 {
        self.starts
    }

    #[cfg(test)]
    pub(crate) fn hung_queues(&self) -> &[VramBlock] {
        self.hung.as_slice()
    }

    pub fn hung(&self, queue: VramBlock) -> bool {
        self.hung.as_slice().contains(&queue)
    }

    /// Hand nothing more, whatever waits: the card this ring is on is
    /// over.
    pub(crate) fn end(&mut self) {
        self.waiting = const { VideoRing::new() }.waiting;
    }

    /// Add `job` behind its queue's others, and hand over the oldest if
    /// the ring is free for it.
    pub(crate) fn submit<P: Platform>(&mut self, p: &P, job: Job) -> Result<Pumped, Error> {
        if matches!(self.state, RingState::Off | RingState::Lost) {
            return Err(ErrorKind::InvalidArgument.at("video block live", 0u8, 0u8));
        }
        if self.hung(job.queue) {
            return Err(ErrorKind::QueueTimeout.at("video queue hung, at", 0u8, job.queue.0));
        }
        self.waiting.push(job)?;
        Ok(self.look(p))
    }

    pub(crate) fn forget(&mut self, queue: VramBlock) {
        self.waiting.forget(queue);
        if let RingState::Running(vcn) = &mut self.state {
            vcn.ran = vcn.ran.filter(|&(ran, _)| ran != queue);
        }
        let mut kept = List::new(VramBlock(0));
        for &other in self.hung.as_slice().iter().filter(|&&q| q != queue) {
            _ = kept.push(other);
        }
        self.hung = kept;
    }

    /// Hand the oldest waiting job to a ring that is free and not held
    /// still.
    pub(crate) fn look<P: Platform>(&mut self, p: &P) -> Pumped {
        let starts = self.starts;
        let RingState::Running(vcn) = &mut self.state else {
            return Pumped::Idle;
        };
        match vcn.stands(p, starts) {
            Pumped::Idle if self.stills == 0 && vcn.hand_next(p, &mut self.waiting) => {
                Pumped::Running
            }
            stands => stands,
        }
    }

    /// As `look`, told that `elapsed_ms` passed since the last: a job
    /// that has stood on the ring for `HANG_MS` is the error.
    pub(crate) fn watch<P: Platform>(&mut self, p: &P, elapsed_ms: u32) -> Result<Pumped, Hung> {
        let starts = self.starts;
        let RingState::Running(vcn) = &mut self.state else {
            return Ok(Pumped::Idle);
        };
        if vcn.stands(p, starts) != Pumped::Running {
            return Ok(self.look(p));
        }
        let stood = vcn.stood.watched(vcn.handed, elapsed_ms);
        if stood < HANG_MS {
            return Ok(Pumped::Running);
        }
        Err(Hung {
            start: self.starts,
            handed: vcn.handed,
            why: ErrorKind::QueueTimeout
                .at("video job on the ring, ms", vcn.wptr, stood)
                .want(HANG_MS),
        })
    }

    /// Hold the ring still: nothing more is handed until `release`. What
    /// to wait for, for the job that runs to have ended, or nothing if
    /// the ring is not started.
    pub(crate) fn still(&mut self) -> Option<Drain> {
        let RingState::Running(vcn) = &self.state else {
            return None;
        };
        self.stills = self.stills.saturating_add(1);
        Some(vcn.drain(self.starts))
    }

    pub(crate) fn release<P: Platform>(&mut self, p: &P) -> Pumped {
        self.stills = self.stills.saturating_sub(1);
        self.look(p)
    }

    /// A context no queue's space holds, taken; `free_context` gives it
    /// back.
    pub(crate) fn take_context(&mut self) -> Result<MmhubContext, Error> {
        let full = ErrorKind::QueueFull
            .at("video contexts on the card", 0u8, CONTEXTS.count_ones())
            .want(CONTEXTS.count_ones());
        if !matches!(self.state, RingState::Running(_)) {
            return Err(full);
        }
        let context = MmhubContext::lowest(self.free).ok_or(full)?;
        self.free &= !context.mask();
        Ok(context)
    }

    pub(crate) const fn free_context(&mut self, context: MmhubContext) {
        self.free |= context.mask();
    }
}

pub(crate) struct Vcn {
    block: VramBlock,
    gmc: GmcConfig,
    hdp: Hdp,
    rptr: RegAt,
    wptr: u32,
    handed: u64,
    stood: Stood<u64>,
    ran: Option<(VramBlock, u64)>,
}

/// A register's word as the ram the psp loads names it.
fn within(ips: &IpTable, reg: Reg) -> Result<u32, Error> {
    let addr = ips.reg_offset(UVD_HWID, reg)?.dword() << 2;
    let window =
        |soc: u32, len: u32, ip: u32| (soc..soc + len).contains(&addr).then(|| addr - soc + ip);
    window(VCN_VID_SOC_ADDRESS, 0x2600, VCN_VID_IP_ADDRESS)
        .or_else(|| window(VCN_AON_SOC_ADDRESS, 0x600, VCN_AON_IP_ADDRESS))
        .map(|byte| byte >> 2)
        .ok_or(ErrorKind::UnsupportedHardware.at(
            "video register in the block's windows",
            addr,
            0u8,
        ))
}

pub(crate) struct VcnPowered {
    block: VramBlock,
}

impl VcnPowered {
    pub(crate) async fn power_up<P: Platform>(
        p: &P,
        ips: &IpTable,
        smu: &mut SmuState,
        block: VramBlock,
    ) -> Result<Self, (Self, Error)> {
        p.vram_zero(block.at(0), (RING_AT + PAGE_SIZE) as usize);
        p.vram_write32(
            block.at(SHARED_AT + FW_SHARED_PRESENT_FLAG_0),
            AMDGPU_FW_SHARED_FLAG_0_UNIFIED_QUEUE | AMDGPU_VCN_SMU_DPM_INTERFACE_FLAG,
        );
        p.vram_write_bytes(block.at(SHARED_AT + FW_SHARED_SQ_IS_ENABLED), &[1]);
        let powered = Self { block };
        match smu
            .send_told(p, ips, PPSMC_MSG_POWERUPVCN, Some(0), Event::VideoUp)
            .await
        {
            Ok(_) => Ok(powered),
            Err(e) => Err((powered, e)),
        }
    }

    pub(crate) async fn load_ram<P: Platform>(
        &self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        psp: &mut PspContext,
        gb_addr_config: u32,
    ) -> Result<(), Error> {
        let sram = self.ram(p, ips, gmc, gb_addr_config)?;
        psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_VCN0_RAM, &sram)
            .await
    }

    pub(crate) fn start_ring(
        self,
        p: &impl Platform,
        ips: &IpTable,
        gmc: &GmcConfig,
    ) -> Result<Vcn, (Self, Error)> {
        match Vcn::start_ring(p, ips, gmc, self.block) {
            Ok(vcn) => Ok(vcn),
            Err(e) => Err((self, e)),
        }
    }

    pub(crate) async fn power_down<P: Platform>(
        self,
        p: &P,
        ips: &IpTable,
        smu: &mut SmuState,
    ) -> Result<VramBlock, Error> {
        power_down_vcn(p, ips, smu).await?;
        Ok(self.block)
    }
}

fn write_queue_mode<P: Platform>(
    p: &P,
    ips: &IpTable,
    block: VramBlock,
    mode: u8,
) -> Result<(), Error> {
    p.vram_write_bytes(block.at(SHARED_AT + FW_SHARED_SQ_QUEUE_MODE), &[mode]);
    flush_hdp(p, ips)
}

async fn power_down_vcn<P: Platform>(
    p: &P,
    ips: &IpTable,
    smu: &mut SmuState,
) -> Result<(), Error> {
    let power = ips.reg_offset(UVD_HWID, UVD_POWER_STATUS)?;
    wreg32(
        p,
        power,
        rreg32(p, power) & !UVD_POWER_STATUS_UVD_PG_MODE.mask(),
    );
    flush_mmio_read(p, ips.reg_offset(UVD_HWID, UVD_STATUS)?);
    smu.send_told(p, ips, PPSMC_MSG_POWERDOWNVCN, Some(0), Event::VideoDown)
        .await
        .map(|_| ())
}

impl Vcn {
    pub(crate) async fn stop<P: Platform>(
        self,
        p: &P,
        ips: &IpTable,
        smu: &mut SmuState,
    ) -> Result<VramBlock, Error> {
        write_queue_mode(p, ips, self.block, FW_QUEUE_DPG_HOLD_OFF)?;
        if let Err(e) = self.rest(p, ips).await {
            if e.kind != ErrorKind::QueueTimeout {
                return Err(e);
            }
            p.log(
                LogLevel::Error,
                format_args!("video block powered down hung: {e}"),
            );
        }
        power_down_vcn(p, ips, smu).await?;
        Ok(self.block)
    }

    pub(crate) async fn kill<P: Platform>(
        self,
        p: &P,
        ips: &IpTable,
        smu: &mut SmuState,
    ) -> Result<VramBlock, Error> {
        write_queue_mode(p, ips, self.block, FW_QUEUE_DPG_HOLD_OFF)?;
        power_down_vcn(p, ips, smu).await?;
        Ok(self.block)
    }

    async fn rest<P: Platform>(&self, p: &P, ips: &IpTable) -> Result<(), Error> {
        let power = ips.reg_offset(UVD_HWID, UVD_POWER_STATUS)?;
        // A gone card reads all ones, whose low bit is also 1.
        let tiles_off = |got: u32| {
            got != u32::MAX
                && field_get(got, UVD_POWER_STATUS_UVD_POWER_STATUS)
                    == UVD_POWER_STATUS__UVD_POWER_STATUS_TILES_OFF
        };
        if let Err(got) = step::until(
            p,
            Wait::VideoPower,
            (100, HANG_MS * 1000),
            || rreg32(p, power),
            tiles_off,
        )
        .await
        {
            return Err(ErrorKind::QueueTimeout
                .at("video block power status", power, got)
                .want(UVD_POWER_STATUS__UVD_POWER_STATUS_TILES_OFF));
        }
        let wptr = rreg32(p, ips.reg_offset(UVD_HWID, UVD_RB_WPTR)?);
        if wptr == u32::MAX {
            return Err(ErrorKind::Lost.at("video ring write pointer", self.wptr, wptr));
        }
        let pace = (20_000, HANG_MS * 1000);
        match step::until(
            p,
            Wait::VideoRing,
            pace,
            || rreg32(p, self.rptr),
            |r| r == wptr,
        )
        .await
        {
            Ok(_) => Ok(()),
            Err(read) => Err(ErrorKind::QueueTimeout
                .at("video ring read to", wptr, read)
                .want(wptr)),
        }
    }
}

impl VcnPowered {
    fn ram(
        &self,
        p: &impl Platform,
        ips: &IpTable,
        gmc: &GmcConfig,
        gb_addr_config: u32,
    ) -> Result<[u8; START_REGS * 8], Error> {
        let reg = |r: Reg| ips.reg_offset(UVD_HWID, r);
        let mc = |at: u64| gmc.vram_to_mc(self.block.offset() + at);
        let power = reg(UVD_POWER_STATUS)?;
        wreg32(
            p,
            power,
            field_set(rreg32(p, power), UVD_POWER_STATUS_UVD_POWER_STATUS, 1),
        );
        wreg32(
            p,
            power,
            rreg32(p, power)
                | UVD_POWER_STATUS_UVD_PG_MODE.mask()
                | UVD_POWER_STATUS_UVD_PG_EN.mask(),
        );

        let vcpu = field_set(0, UVD_VCPU_CNTL_PRB_TIMEOUT_VAL, 0xff) | UVD_VCPU_CNTL_CLK_EN.mask();
        let (context, shared) = (mc(CONTEXT_AT), mc(SHARED_AT));
        // The host cannot write these registers itself: only the psp can.
        let regs: [(Reg, u32); START_REGS] = [
            (UVD_VCPU_CNTL, vcpu | UVD_VCPU_CNTL_BLK_RST.mask()),
            (UVD_MASTINT_EN, 0),
            (
                UVD_LMI_CTRL,
                UVD_LMI_CTRL_WRITE_CLEAN_TIMER_EN.mask()
                    | UVD_LMI_CTRL_REQ_MODE.mask()
                    | UVD_LMI_CTRL_CRC_RESET.mask()
                    | UVD_LMI_CTRL_MASK_MC_URGENT.mask()
                    | UVD_LMI_CTRL_DATA_COHERENCY_EN.mask()
                    | UVD_LMI_CTRL_VCPU_DATA_COHERENCY_EN.mask()
                    | field_set(0, UVD_LMI_CTRL_WRITE_CLEAN_TIMER, 8)
                    | 0x0010_0000,
            ),
            (UVD_LMI_VCPU_CACHE_64BIT_BAR_LOW, 0),
            (UVD_LMI_VCPU_CACHE_64BIT_BAR_HIGH, 0),
            (UVD_VCPU_CACHE_OFFSET0, 0),
            (UVD_VCPU_CACHE_SIZE0, 0),
            (UVD_LMI_VCPU_CACHE1_64BIT_BAR_LOW, 0),
            (UVD_LMI_VCPU_CACHE1_64BIT_BAR_HIGH, 0),
            (UVD_VCPU_CACHE_OFFSET1, 0),
            (UVD_VCPU_CACHE_SIZE1, AMDGPU_VCN_STACK_SIZE),
            (UVD_LMI_VCPU_CACHE2_64BIT_BAR_LOW, context as u32),
            (UVD_LMI_VCPU_CACHE2_64BIT_BAR_HIGH, (context >> 32) as u32),
            (UVD_VCPU_CACHE_OFFSET2, 0),
            (UVD_VCPU_CACHE_SIZE2, AMDGPU_VCN_CONTEXT_SIZE),
            (UVD_LMI_VCPU_NC0_64BIT_BAR_LOW, shared as u32),
            (UVD_LMI_VCPU_NC0_64BIT_BAR_HIGH, (shared >> 32) as u32),
            (UVD_VCPU_NONCACHE_OFFSET0, 0),
            (UVD_VCPU_NONCACHE_SIZE0, SHARED_BYTES as u32),
            (UVD_GFX10_ADDR_CONFIG, gb_addr_config),
            (UVD_VCPU_CNTL, vcpu),
            (
                UVD_LMI_CTRL2,
                field_set(0, UVD_LMI_CTRL2_RE_OFLD_MIF_WR_REQ_NUM, 0x1f),
            ),
            (UVD_MASTINT_EN, UVD_MASTINT_EN_VCPU_EN.mask()),
        ];
        let mut sram = [0u8; START_REGS * 8];
        for (pair, (r, value)) in sram.as_chunks_mut::<8>().0.iter_mut().zip(regs) {
            pair[..4].copy_from_slice(&within(ips, r)?.to_le_bytes());
            pair[4..].copy_from_slice(&value.to_le_bytes());
        }
        Ok(sram)
    }
}

impl Vcn {
    fn start_ring(
        p: &impl Platform,
        ips: &IpTable,
        gmc: &GmcConfig,
        block: VramBlock,
    ) -> Result<Self, Error> {
        let reg = |r: Reg| ips.reg_offset(UVD_HWID, r);
        let hdp = Hdp::find(ips)?;
        let ring = gmc.vram_to_mc(block.offset() + RING_AT);
        wreg32(p, reg(UVD_RB_BASE_LO)?, ring as u32);
        wreg32(p, reg(UVD_RB_BASE_HI)?, (ring >> 32) as u32);
        wreg32(p, reg(UVD_RB_SIZE)?, RING_WORDS);
        let enable = reg(VCN_RB_ENABLE)?;
        let rptr_reg = reg(UVD_RB_RPTR)?;
        let wptr_reg = reg(UVD_RB_WPTR)?;
        wreg32(p, enable, rreg32(p, enable) & !VCN_RB_ENABLE_RB1_EN.mask());
        write_queue_mode(p, ips, block, FW_QUEUE_RING_RESET)?;
        wreg32(p, rptr_reg, 0);
        let rptr = rreg32(p, rptr_reg);
        wreg32(p, wptr_reg, rptr);
        let wptr = rreg32(p, wptr_reg);
        if wptr >= RING_WORDS {
            return Err(ErrorKind::Lost
                .at("video ring write pointer", wptr_reg, wptr)
                .want(RING_WORDS));
        }
        wreg32(p, enable, rreg32(p, enable) | VCN_RB_ENABLE_RB1_EN.mask());
        write_queue_mode(p, ips, block, 0)?;
        route_vcn_doorbells(p, ips)?;
        wreg32(
            p,
            reg(VCN_RB1_DB_CTRL)?,
            field_set(0, VCN_RB1_DB_CTRL_OFFSET, DOORBELL) | VCN_RB1_DB_CTRL_EN.mask(),
        );
        flush_mmio_read(p, reg(UVD_STATUS)?);
        Ok(Self {
            block,
            gmc: *gmc,
            hdp,
            rptr: rptr_reg,
            wptr,
            handed: 0,
            stood: Stood::UNSEEN,
            ran: None,
        })
    }

    /// Whether a job was there to hand.
    fn hand_next<P: Platform>(&mut self, p: &P, waiting: &mut Waiting) -> bool {
        let Some((came, job)) = waiting.oldest() else {
            return false;
        };
        *came = 0;
        self.hand(p, job);
        true
    }

    fn hand<P: Platform>(&mut self, p: &P, job: &Job) {
        let mut words = Words::new();
        for ib in job.ibs.as_slice() {
            words.put(&[
                VCN_ENC_CMD_IB,
                job.context,
                ib.va as u32,
                (ib.va >> 32) as u32,
                ib.dwords,
            ]);
        }
        // The low half first: a reader between the two sees a number that is
        // behind, never one that is ahead.
        let fence = self.gmc.vram_to_mc(job.queue.at(OFF_FENCE).offset());
        for (at, half) in [
            (fence, job.seq as u32),
            (fence.wrapping_add(4), (job.seq >> 32) as u32),
        ] {
            words.put(&[VCN_ENC_CMD_FENCE, at as u32, (at >> 32) as u32, half]);
        }
        words.put(&[VCN_ENC_CMD_TRAP, VCN_ENC_CMD_END]);

        let need = (words.len as u32).wrapping_add(SUBMIT_WORDS - 1) & !(SUBMIT_WORDS - 1);
        for (i, &word) in (0..need).zip(&words.words) {
            p.vram_write32(
                self.block
                    .at(RING_AT + u64::from(self.wptr.wrapping_add(i) % RING_WORDS) * 4),
                word,
            );
        }
        self.hdp.flush(p);
        self.wptr = self.wptr.wrapping_add(need) % RING_WORDS;
        self.handed = self.handed.wrapping_add(1);
        self.ran = Some((job.queue, job.seq));
        ring_doorbell32(p, DOORBELL, self.wptr);
    }

    const fn drain(&self, start: u32) -> Drain {
        Drain {
            end: self.wptr,
            start,
            handed: self.handed,
        }
    }

    fn stands<P: Platform>(&self, p: &P, start: u32) -> Pumped {
        if rreg32(p, self.rptr) == self.wptr {
            return Pumped::Idle;
        }
        let done = |(queue, seq): (VramBlock, u64)| p.vram_read64(queue.at(OFF_FENCE)) >= seq;
        match self.ran.is_some_and(done) {
            true => Pumped::Draining(self.drain(start)),
            false => Pumped::Running,
        }
    }
}

struct Words {
    words: [u32; JOB_WORDS.next_multiple_of(SUBMIT_WORDS as usize)],
    len: usize,
}

impl Words {
    const fn new() -> Self {
        Self {
            words: [VCN_ENC_CMD_NO_OP; JOB_WORDS.next_multiple_of(SUBMIT_WORDS as usize)],
            len: 0,
        }
    }

    fn put(&mut self, more: &[u32]) {
        let room = self.words.get_mut(self.len..).unwrap_or_default();
        for (word, &put) in room.iter_mut().zip(more) {
            *word = put;
        }
        self.len = self.len.saturating_add(more.len());
    }
}
