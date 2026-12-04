use super::super::discovery_defs::{MMHUB_HWID, UVD_HWID};
use super::super::error::{Error, ErrorKind};
use super::super::gmc::mmhub_v4_1_0_regs::{
    MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32, MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32,
    MMVM_INVALIDATE_ENG0_ACK, MMVM_INVALIDATE_ENG0_REQ,
    MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L1_PTES, MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE0,
    MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE1, MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE2,
    MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PTES, MMVM_INVALIDATE_ENG0_REQ_PER_VMID_INVALIDATE_REQ,
    MMVM_INVALIDATE_ENG0_SEM,
};
use super::super::gmc::v12_0::GmcConfig;
use super::super::list::List;
use super::super::mem::{BlockAllocator, PAGE_SIZE, VramBlock};
use super::super::nbif::v6_3_1::{VCN_DOORBELLS, flush_hdp, route_vcn_doorbells};
use super::super::platform::{Platform, field_set, ring_doorbell32, rreg32, wreg32};
use super::super::pm4::{HANG_MS, IndirectBuffer, OFF_FENCE};
use super::super::props::IpTable;
use super::super::psp::gfx_if_defs::GFX_FW_TYPE_VCN0_RAM;
use super::super::psp::v14_0::PspContext;
use super::super::reg::{Reg, RegAt};
use super::super::smu::v14_0_2::SmuState;
use super::super::smu::v14_0_2_defs::{PPSMC_MSG_POWERDOWNVCN, PPSMC_MSG_POWERUPVCN};
use super::v5_0_0_regs::{
    AMDGPU_FW_SHARED_FLAG_0_UNIFIED_QUEUE, AMDGPU_VCN_CONTEXT_SIZE,
    AMDGPU_VCN_SMU_DPM_INTERFACE_FLAG, AMDGPU_VCN_STACK_SIZE, FW_SHARED_PRESENT_FLAG_0,
    FW_SHARED_SIZE, FW_SHARED_SQ_IS_ENABLED, UVD_GFX10_ADDR_CONFIG, UVD_LMI_CTRL,
    UVD_LMI_CTRL_CRC_RESET, UVD_LMI_CTRL_DATA_COHERENCY_EN, UVD_LMI_CTRL_MASK_MC_URGENT,
    UVD_LMI_CTRL_REQ_MODE, UVD_LMI_CTRL_VCPU_DATA_COHERENCY_EN, UVD_LMI_CTRL_WRITE_CLEAN_TIMER,
    UVD_LMI_CTRL_WRITE_CLEAN_TIMER_EN, UVD_LMI_CTRL2, UVD_LMI_CTRL2_RE_OFLD_MIF_WR_REQ_NUM,
    UVD_LMI_VCPU_CACHE_64BIT_BAR_HIGH, UVD_LMI_VCPU_CACHE_64BIT_BAR_LOW,
    UVD_LMI_VCPU_CACHE1_64BIT_BAR_HIGH, UVD_LMI_VCPU_CACHE1_64BIT_BAR_LOW,
    UVD_LMI_VCPU_CACHE2_64BIT_BAR_HIGH, UVD_LMI_VCPU_CACHE2_64BIT_BAR_LOW,
    UVD_LMI_VCPU_NC0_64BIT_BAR_HIGH, UVD_LMI_VCPU_NC0_64BIT_BAR_LOW, UVD_MASTINT_EN,
    UVD_MASTINT_EN_VCPU_EN, UVD_POWER_STATUS, UVD_POWER_STATUS_UVD_PG_EN,
    UVD_POWER_STATUS_UVD_PG_MODE, UVD_POWER_STATUS_UVD_POWER_STATUS, UVD_RB_BASE_HI,
    UVD_RB_BASE_LO, UVD_RB_RPTR, UVD_RB_SIZE, UVD_RB_WPTR, UVD_RB_WPTR_RB_WPTR,
    UVD_VCPU_CACHE_OFFSET0, UVD_VCPU_CACHE_OFFSET1, UVD_VCPU_CACHE_OFFSET2, UVD_VCPU_CACHE_SIZE0,
    UVD_VCPU_CACHE_SIZE1, UVD_VCPU_CACHE_SIZE2, UVD_VCPU_CNTL, UVD_VCPU_CNTL_BLK_RST,
    UVD_VCPU_CNTL_CLK_EN, UVD_VCPU_CNTL_PRB_TIMEOUT_VAL, UVD_VCPU_NONCACHE_OFFSET0,
    UVD_VCPU_NONCACHE_SIZE0, VCN_AON_IP_ADDRESS, VCN_AON_SOC_ADDRESS, VCN_ENC_CMD_END,
    VCN_ENC_CMD_FENCE, VCN_ENC_CMD_IB, VCN_ENC_CMD_NO_OP, VCN_ENC_CMD_REG_WAIT,
    VCN_ENC_CMD_REG_WRITE, VCN_ENC_CMD_TRAP, VCN_RB_ENABLE, VCN_RB_ENABLE_RB1_EN, VCN_RB1_DB_CTRL,
    VCN_RB1_DB_CTRL_EN, VCN_RB1_DB_CTRL_OFFSET, VCN_VID_IP_ADDRESS, VCN_VID_SOC_ADDRESS,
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

#[derive(Clone, Copy)]
struct Hub {
    base_lo: u32,
    base_hi: u32,
    sem: u32,
    req: u32,
    ack: u32,
}

const CONTEXT: u32 = 1;

pub(crate) const MAX_IBS: usize = 8;

const JOB_WORDS: usize = 2 * 20 + 5 * MAX_IBS + 2 * 4 + 2;

pub(crate) const MAX_VIDEO_QUEUES: u32 = 16;
pub(crate) const WAITING_PER_QUEUE: usize = 2;
const WAITING: usize = MAX_VIDEO_QUEUES as usize * WAITING_PER_QUEUE;

#[derive(Clone, Copy)]
pub(crate) struct Job {
    pub root: u64,
    pub ibs: List<IndirectBuffer, MAX_IBS>,
    pub queue: VramBlock,
    pub seq: u64,
}

impl Job {
    pub(crate) fn new(
        root: u64,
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
            root,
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

pub(crate) struct Vcn {
    block: VramBlock,
    hub: Hub,
    wptr: u32,
    /// From the first watch that finds the job, so it is never judged to
    /// have stood longer than it has.
    stood_ms: Option<u32>,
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

impl Vcn {
    pub(crate) fn start<P: Platform>(
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        psp: &mut PspContext,
        smu: &mut SmuState,
        vram: &mut BlockAllocator,
        gb_addr_config: u32,
    ) -> Result<Self, Error> {
        let block = vram.alloc_block()?;
        p.vram_zero(block.at(0), (RING_AT + PAGE_SIZE) as usize);
        p.vram_write32(
            block.at(SHARED_AT + FW_SHARED_PRESENT_FLAG_0),
            AMDGPU_FW_SHARED_FLAG_0_UNIFIED_QUEUE | AMDGPU_VCN_SMU_DPM_INTERFACE_FLAG,
        );
        p.vram_write_bytes(block.at(SHARED_AT + FW_SHARED_SQ_IS_ENABLED), &[1]);
        smu.send_msg(p, ips, PPSMC_MSG_POWERUPVCN, Some(0))?;
        let started = Self::start_powered(p, ips, gmc, psp, block, gb_addr_config);
        if started.is_err() {
            Self::stop(p, ips, smu).ok();
            vram.free_block(block);
        }
        started
    }

    pub(crate) const fn block(&self) -> VramBlock {
        self.block
    }

    pub(crate) fn stop<P: Platform>(p: &P, ips: &IpTable, smu: &mut SmuState) -> Result<(), Error> {
        let power = ips.reg_offset(UVD_HWID, UVD_POWER_STATUS)?;
        wreg32(
            p,
            power,
            rreg32(p, power) & !UVD_POWER_STATUS_UVD_PG_MODE.mask(),
        );
        smu.send_msg(p, ips, PPSMC_MSG_POWERDOWNVCN, Some(0))
            .map(|_| ())
    }

    fn start_powered<P: Platform>(
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        psp: &mut PspContext,
        block: VramBlock,
        gb_addr_config: u32,
    ) -> Result<Self, Error> {
        let reg = |r: Reg| ips.reg_offset(UVD_HWID, r);
        let mc = |at: u64| gmc.vram_to_mc(block.offset() + at);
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
        psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_VCN0_RAM, &sram)?;

        let ring = mc(RING_AT);
        wreg32(p, reg(UVD_RB_BASE_LO)?, ring as u32);
        wreg32(p, reg(UVD_RB_BASE_HI)?, (ring >> 32) as u32);
        wreg32(p, reg(UVD_RB_SIZE)?, RING_WORDS);
        let enable = reg(VCN_RB_ENABLE)?;
        wreg32(p, enable, rreg32(p, enable) & !VCN_RB_ENABLE_RB1_EN.mask());
        wreg32(p, reg(UVD_RB_RPTR)?, 0);
        wreg32(p, reg(UVD_RB_WPTR)?, 0);
        wreg32(p, enable, rreg32(p, enable) | VCN_RB_ENABLE_RB1_EN.mask());
        route_vcn_doorbells(p, ips)?;
        wreg32(
            p,
            reg(VCN_RB1_DB_CTRL)?,
            field_set(0, VCN_RB1_DB_CTRL_OFFSET, DOORBELL) | VCN_RB1_DB_CTRL_EN.mask(),
        );
        let hub = |r: Reg| ips.reg_offset(MMHUB_HWID, r).map(RegAt::dword);
        Ok(Self {
            block,
            hub: Hub {
                base_lo: hub(MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32)?.wrapping_add(2 * CONTEXT),
                base_hi: hub(MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32)?.wrapping_add(2 * CONTEXT),
                sem: hub(MMVM_INVALIDATE_ENG0_SEM)?,
                req: hub(MMVM_INVALIDATE_ENG0_REQ)?,
                ack: hub(MMVM_INVALIDATE_ENG0_ACK)?,
            },
            wptr: 0,
            stood_ms: None,
            ran: None,
        })
    }

    pub(crate) fn pump<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        waiting: &mut Waiting,
    ) -> Result<bool, Error> {
        if !self.free(p, ips)? {
            return Ok(true);
        }
        self.hand_next(p, ips, gmc, waiting)
    }

    fn hand_next<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        waiting: &mut Waiting,
    ) -> Result<bool, Error> {
        let Some((came, job)) = waiting.oldest() else {
            return Ok(false);
        };
        *came = 0;
        self.hand(p, ips, gmc, job)?;
        Ok(true)
    }

    fn hand<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        job: &Job,
    ) -> Result<(), Error> {
        let mut words = Words::new();
        self.hub.point(&mut words, job.root);
        for ib in job.ibs.as_slice() {
            words.put(&[
                VCN_ENC_CMD_IB,
                CONTEXT,
                ib.va as u32,
                (ib.va >> 32) as u32,
                ib.dwords,
            ]);
        }
        self.hub.point(&mut words, 0);
        // The low half first: a reader between the two sees a number that is
        // behind, never one that is ahead.
        let fence = gmc.vram_to_mc(job.queue.at(OFF_FENCE).offset());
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
        flush_hdp(p, ips)?;
        self.wptr = self.wptr.wrapping_add(need) % RING_WORDS;
        self.stood_ms = None;
        self.ran = Some((job.queue, job.seq));
        ring_doorbell32(p, DOORBELL, self.wptr);
        Ok(())
    }

    pub(crate) fn idle<P: Platform>(&self, p: &P, ips: &IpTable) -> Result<bool, Error> {
        Ok(rreg32(p, ips.reg_offset(UVD_HWID, UVD_RB_RPTR)?) == self.wptr)
    }

    /// The card passes over a job handed to the ring while it runs.
    fn free<P: Platform>(&self, p: &P, ips: &IpTable) -> Result<bool, Error> {
        if self.idle(p, ips)? {
            return Ok(true);
        }
        let done = |(queue, seq): (VramBlock, u64)| p.vram_read64(queue.at(OFF_FENCE)) >= seq;
        if !self.ran.is_some_and(done) {
            return Ok(false);
        }
        self.drain(p, ips)?;
        Ok(true)
    }

    pub(crate) fn watch<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        waiting: &mut Waiting,
        elapsed_ms: u32,
    ) -> Result<bool, Error> {
        if self.free(p, ips)? {
            return self.hand_next(p, ips, gmc, waiting);
        }
        let stood = self.stood_ms.map_or(0, |ms| ms.saturating_add(elapsed_ms));
        self.stood_ms = Some(stood);
        if stood < HANG_MS {
            return Ok(true);
        }
        Err(ErrorKind::QueueTimeout
            .at("video job on the ring, ms", self.wptr, stood)
            .want(HANG_MS))
    }

    pub(crate) fn drain<P: Platform>(&self, p: &P, ips: &IpTable) -> Result<(), Error> {
        let rptr = ips.reg_offset(UVD_HWID, UVD_RB_RPTR)?;
        for _ in 0..HANG_MS * 50 {
            if rreg32(p, rptr) == self.wptr {
                return Ok(());
            }
            p.delay_us(20);
        }
        Err(ErrorKind::QueueTimeout
            .at("video ring read to", self.wptr, rreg32(p, rptr))
            .want(self.wptr))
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

impl Hub {
    /// Point the borrowed context at `base` and drop what the hub cached
    /// under the old one. The semaphore keeps the hub awake until it has
    /// answered.
    fn point(self, words: &mut Words, base: u64) {
        let context = 1 << CONTEXT;
        let invalidate = MMVM_INVALIDATE_ENG0_REQ_PER_VMID_INVALIDATE_REQ.set(0, context)
            | MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PTES.mask()
            | MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE0.mask()
            | MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE1.mask()
            | MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L2_PDE2.mask()
            | MMVM_INVALIDATE_ENG0_REQ_INVALIDATE_L1_PTES.mask();
        words.put(&[VCN_ENC_CMD_REG_WAIT, self.sem << 2, 1, 1]);
        words.put(&[VCN_ENC_CMD_REG_WRITE, self.base_lo << 2, base as u32]);
        words.put(&[
            VCN_ENC_CMD_REG_WRITE,
            self.base_hi << 2,
            (base >> 32) as u32,
        ]);
        words.put(&[VCN_ENC_CMD_REG_WRITE, self.req << 2, invalidate]);
        words.put(&[VCN_ENC_CMD_REG_WAIT, self.ack << 2, context, context]);
        words.put(&[VCN_ENC_CMD_REG_WRITE, self.sem << 2, 0]);
    }
}
