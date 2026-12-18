use super::super::discovery_defs::{GC_HWID, MMHUB_HWID, OSSSYS_HWID};
use super::super::error::{Error, ErrorKind};
use super::super::gc::v12_0::grbm_select;
use super::super::gc::v12_0_regs::{
    CMQD_COMPUTE_MISC_RESERVED, CMQD_COMPUTE_PIPELINESTAT_ENABLE,
    CMQD_COMPUTE_STATIC_THREAD_MGMT_SE0, CMQD_COMPUTE_STATIC_THREAD_MGMT_SE1,
    CMQD_COMPUTE_STATIC_THREAD_MGMT_SE2, CMQD_COMPUTE_STATIC_THREAD_MGMT_SE3, CMQD_CP_HQD_ACTIVE,
    CMQD_CP_HQD_EOP_BASE_ADDR_HI, CMQD_CP_HQD_EOP_BASE_ADDR_LO, CMQD_CP_HQD_EOP_CONTROL,
    CMQD_CP_HQD_IB_CONTROL, CMQD_CP_HQD_IQ_TIMER, CMQD_CP_HQD_PERSISTENT_STATE,
    CMQD_CP_HQD_PQ_BASE_HI, CMQD_CP_HQD_PQ_BASE_LO, CMQD_CP_HQD_PQ_CONTROL,
    CMQD_CP_HQD_PQ_DOORBELL_CONTROL, CMQD_CP_HQD_PQ_RPTR, CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_HI,
    CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_LO, CMQD_CP_HQD_PQ_WPTR_HI, CMQD_CP_HQD_PQ_WPTR_LO,
    CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_HI, CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_LO, CMQD_CP_HQD_QUANTUM,
    CMQD_CP_HQD_VMID, CMQD_CP_MQD_BASE_ADDR_HI, CMQD_CP_MQD_BASE_ADDR_LO, CMQD_CP_MQD_CONTROL,
    CMQD_HEADER, CMQD_RESERVED_184, CP_HQD_ACTIVE, CP_HQD_EOP_CONTROL_DEFAULT,
    CP_HQD_EOP_CONTROL_EOP_SIZE, CP_HQD_GFX_CONTROL, CP_HQD_GFX_CONTROL_DB_UPDATED_MSG_EN,
    CP_HQD_IB_CONTROL_DEFAULT, CP_HQD_IQ_TIMER_DEFAULT, CP_HQD_PERSISTENT_STATE,
    CP_HQD_PERSISTENT_STATE_DEFAULT, CP_HQD_PERSISTENT_STATE_PRELOAD_SIZE, CP_HQD_PQ_BASE,
    CP_HQD_PQ_BASE_HI, CP_HQD_PQ_CONTROL, CP_HQD_PQ_CONTROL_DEFAULT, CP_HQD_PQ_CONTROL_KMD_QUEUE,
    CP_HQD_PQ_CONTROL_NO_UPDATE_RPTR, CP_HQD_PQ_CONTROL_PRIV_STATE, CP_HQD_PQ_CONTROL_QUEUE_SIZE,
    CP_HQD_PQ_CONTROL_RPTR_BLOCK_SIZE, CP_HQD_PQ_CONTROL_TUNNEL_DISPATCH,
    CP_HQD_PQ_CONTROL_UNORD_DISPATCH, CP_HQD_PQ_DOORBELL_CONTROL,
    CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_EN, CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_HIT,
    CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_OFFSET, CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_SOURCE,
    CP_HQD_PQ_RPTR_REPORT_ADDR, CP_HQD_PQ_RPTR_REPORT_ADDR_HI, CP_HQD_PQ_WPTR_POLL_ADDR,
    CP_HQD_PQ_WPTR_POLL_ADDR_HI, CP_HQD_QUANTUM_DEFAULT, CP_HQD_VMID, CP_HQD_VMID_VMID,
    CP_MES_CNTL, CP_MES_CNTL_MES_HALT, CP_MES_CNTL_MES_INVALIDATE_ICACHE,
    CP_MES_CNTL_MES_PIPE0_ACTIVE, CP_MES_CNTL_MES_PIPE0_RESET, CP_MES_CNTL_MES_PIPE1_ACTIVE,
    CP_MES_CNTL_MES_PIPE1_RESET, CP_MES_DOORBELL_CONTROL1, CP_MES_DOORBELL_CONTROL1_DOORBELL_EN,
    CP_MES_DOORBELL_CONTROL1_DOORBELL_HIT, CP_MES_DOORBELL_CONTROL1_DOORBELL_OFFSET,
    CP_MES_DOORBELL_CONTROL2, CP_MES_DOORBELL_CONTROL3, CP_MES_DOORBELL_CONTROL4,
    CP_MES_DOORBELL_CONTROL5, CP_MES_GP3_LO, CP_MES_INSTR_PNTR, CP_MES_PRGRM_CNTR_START,
    CP_MES_PRGRM_CNTR_START_HI, CP_MQD_BASE_ADDR, CP_MQD_BASE_ADDR_HI, CP_MQD_CONTROL,
    CP_MQD_CONTROL_DEFAULT, CP_MQD_CONTROL_VMID, CP_UNMAPPED_DOORBELL, CP_UNMAPPED_DOORBELL_ENABLE,
    CP_UNMAPPED_DOORBELL_PROC_LSB, RLC_CP_SCHEDULERS,
};
use super::super::gmc::v12_0::GmcConfig;
use super::super::ledger::Wait;
use super::super::mem::{PAGE_SIZE, Page};
use super::super::nbif::v6_3_1::Hdp;
use super::super::nbif::v6_3_1_regs::{
    AMDGPU_NAVI10_DOORBELL_MES_RING0, AMDGPU_NAVI10_DOORBELL_MES_RING1,
};
use super::super::platform::{Backoff, Platform, Step, field_set, ring_doorbell, rreg32, wreg32};
use super::super::props::IpTable;
use super::super::reg::Reg;
use super::super::state::{At, Block, Shown, shown};
use super::super::step;
use super::super::vm::MAX_VM_PFN;
use super::v12_api_defs::{
    AMD_PRIORITY_LEVEL_NORMAL, API_FRAME_SIZE_IN_DWORDS, MES_ADD_QUEUE_API_STATUS,
    MES_ADD_QUEUE_DOORBELL_OFFSET, MES_ADD_QUEUE_GANG_CONTEXT_ADDR,
    MES_ADD_QUEUE_GANG_GLOBAL_PRIORITY_LEVEL, MES_ADD_QUEUE_GANG_QUANTUM, MES_ADD_QUEUE_GDS_SIZE,
    MES_ADD_QUEUE_INPROCESS_GANG_PRIORITY, MES_ADD_QUEUE_MAP_LEGACY_KQ,
    MES_ADD_QUEUE_MAP_LEGACY_KQ_WORD, MES_ADD_QUEUE_MQD_ADDR, MES_ADD_QUEUE_PAGE_TABLE_BASE_ADDR,
    MES_ADD_QUEUE_PROCESS_CONTEXT_ADDR, MES_ADD_QUEUE_PROCESS_ID, MES_ADD_QUEUE_PROCESS_QUANTUM,
    MES_ADD_QUEUE_PROCESS_VA_END, MES_ADD_QUEUE_QUEUE_TYPE, MES_ADD_QUEUE_VM_CONTEXT_CNTL,
    MES_ADD_QUEUE_WPTR_ADDR, MES_API_HEADER_DWSIZE, MES_API_HEADER_OPCODE, MES_API_HEADER_TYPE,
    MES_API_TYPE_SCHEDULER, MES_INV_TLBS_API_STATUS, MES_INV_TLBS_FLUSH_TYPE,
    MES_INV_TLBS_INV_SEL_ID, MES_QUERY_STATUS_API_STATUS, MES_QUEUE_TYPE_GFX, MES_QUEUE_TYPE_SCHQ,
    MES_REMOVE_QUEUE_API_STATUS, MES_REMOVE_QUEUE_DOORBELL_OFFSET,
    MES_REMOVE_QUEUE_GANG_CONTEXT_ADDR, MES_REMOVE_QUEUE_QUEUE_TYPE, MES_RESET_API_STATUS,
    MES_RESET_DOORBELL_OFFSET, MES_RESET_QUEUE_TYPE, MES_RESET_RESET_QUEUE_ONLY,
    MES_RESET_RESET_QUEUE_ONLY_WORD, MES_RESUME_API_STATUS, MES_RESUME_DOORBELL_OFFSET,
    MES_RESUME_GANG_CONTEXT_ADDR, MES_RESUME_RESUME_ALL_GANGS, MES_RESUME_RESUME_ALL_GANGS_WORD,
    MES_SCH_API_ADD_QUEUE, MES_SCH_API_INV_TLBS, MES_SCH_API_QUERY_SCHEDULER_STATUS,
    MES_SCH_API_REMOVE_QUEUE, MES_SCH_API_RESET, MES_SCH_API_RESUME, MES_SCH_API_SET_HW_RSRC,
    MES_SCH_API_SET_HW_RSRC_1, MES_SCH_API_SUSPEND, MES_SET_HW_RSRC_1_API_STATUS,
    MES_SET_HW_RSRC_1_CLEANER_SHADER_FENCE_MC_ADDR, MES_SET_HW_RSRC_1_MES_KIQ_UNMAP_TIMEOUT,
    MES_SET_HW_RSRC_AGGREGATED_DOORBELLS, MES_SET_HW_RSRC_API_STATUS,
    MES_SET_HW_RSRC_COMPUTE_HQD_MASK, MES_SET_HW_RSRC_DISABLE_MES_LOG,
    MES_SET_HW_RSRC_DISABLE_RESET, MES_SET_HW_RSRC_ENABLE_LEVEL_PROCESS_QUANTUM_CHECK,
    MES_SET_HW_RSRC_ENABLE_REG_ACTIVE_POLL, MES_SET_HW_RSRC_FLAGS,
    MES_SET_HW_RSRC_G_SCH_CTX_GPU_MC_PTR, MES_SET_HW_RSRC_GC_BASE, MES_SET_HW_RSRC_GFX_HQD_MASK,
    MES_SET_HW_RSRC_MMHUB_BASE, MES_SET_HW_RSRC_OSSSYS_BASE,
    MES_SET_HW_RSRC_OVERSUBSCRIPTION_TIMER, MES_SET_HW_RSRC_QUERY_STATUS_FENCE_GPU_MC_PTR,
    MES_SET_HW_RSRC_UNMAPPED_DOORBELL_HANDLING, MES_SET_HW_RSRC_USE_DIFFERENT_VMID_COMPUTE,
    MES_SET_HW_RSRC_VMID_MASK_GFXHUB, MES_SET_HW_RSRC_VMID_MASK_MMHUB, MES_SUSPEND_API_STATUS,
    MES_SUSPEND_DOORBELL_OFFSET, MES_SUSPEND_GANG_CONTEXT_ADDR, MES_SUSPEND_SUSPEND_ALL_GANGS,
    MES_SUSPEND_SUSPEND_ALL_GANGS_WORD,
};

pub(crate) const MES_VMIDS: u16 = 0xff00;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pipe {
    Sched = 0,
    Kiq = 1,
}

const MES_RING_BYTES: usize = PAGE_SIZE as usize;
const MES_EOP_BYTES: usize = PAGE_SIZE as usize;
const MES_FRAME_BYTES: usize = (API_FRAME_SIZE_IN_DWORDS as usize) * 4;

/// Aggregated doorbell qword base (page 1 = 4 KiB = 512 qwords = 1024 dwords),
/// placed past the kernel doorbell page (`amdgpu_doorbell_mgr.c:162`).
const AGGREGATED_DB_BASE_QWORD: u32 = 0x200;

/// One command to the scheduler: a frame of zeros under its header, each
/// field written where AMD's header lays it and as wide as its value.
struct Frame([u8; MES_FRAME_BYTES]);

impl Frame {
    fn new(opcode: u32) -> Self {
        let mut frame = Self([0; MES_FRAME_BYTES]);
        frame.put(0, mes_header(opcode).to_le_bytes());
        frame
    }

    fn put<const N: usize>(&mut self, at: usize, bytes: [u8; N]) {
        for (to, byte) in self.0.iter_mut().skip(at).zip(bytes) {
            *to = byte;
        }
    }

    fn put_words(&mut self, at: usize, words: impl IntoIterator<Item = u32>) {
        let bytes = words.into_iter().flat_map(u32::to_le_bytes);
        for (to, byte) in self.0.iter_mut().skip(at).zip(bytes) {
            *to = byte;
        }
    }
}

const fn mes_header(opcode: u32) -> u32 {
    let mut h = 0u32;
    h = field_set(h, MES_API_HEADER_TYPE, MES_API_TYPE_SCHEDULER);
    h = field_set(h, MES_API_HEADER_OPCODE, opcode);
    field_set(h, MES_API_HEADER_DWSIZE, API_FRAME_SIZE_IN_DWORDS)
}

pub(crate) const PIPE_PAGES: usize = 10;

#[derive(Debug, Clone, Copy)]
struct MesPipeState {
    ring_vram: Page,
    eop_vram: Page,
    mqd_vram: Page,
    rptr_vram: Page,
    wptr_vram: Page,
    fence_vram: Page,
    status_vram: Page,
    sch_ctx_vram: Page,
    query_fence_vram: Page,
    cleaner_fence_vram: Page,
    doorbell_dword: u32,
    wptr_dw: u64,
    fence_seq: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct AddGfxQueueParams {
    pub process_id: u32,
    pub page_table_base_addr: u64,
    pub process_context_mc: u64,
    pub gang_context_mc: u64,
    pub mqd_mc: u64,
    pub wptr_mc: u64,
    pub doorbell_dword: u32,
    pub queue_size_dwords: u32,
    pub vm_context_cntl: u32,
}

enum State {
    Idle,
    Pending {
        fence_vram: Page,
        status_vram: Page,
        seq: u64,
        poll: Backoff,
    },
    Ended(Error),
}

pub struct MesContext {
    pipes: [MesPipeState; 2],
    hdp: Hdp,
    state: State,
    aggregated_doorbells: [u32; 5],
    pub sched_version: u32,
    pub kiq_version: u32,
}

pub(crate) const SHOWN: Block = Block::new(
    "mes",
    &[
        shown!(GC_HWID, CP_MES_CNTL),
        shown!(me 3, CP_MES_INSTR_PNTR, 2),
        shown!(me 3, CP_MES_GP3_LO, 2),
    ],
);

impl MesContext {
    pub(crate) const fn hdp(&self) -> Hdp {
        self.hdp
    }

    pub(crate) const fn cause(&self) -> Option<Error> {
        match self.state {
            State::Ended(e) => Some(e),
            _ => None,
        }
    }

    pub(crate) const fn ended(&self) -> bool {
        self.cause().is_some()
    }

    pub(crate) fn end(&mut self, e: Error) {
        if !self.ended() {
            self.state = State::Ended(e);
        }
    }

    fn new(ips: &IpTable, pipes: [MesPipeState; 2]) -> Result<Self, Error> {
        let mut aggregated_doorbells = [0u32; 5];
        for (i, slot) in aggregated_doorbells.iter_mut().enumerate() {
            *slot = (AGGREGATED_DB_BASE_QWORD + i as u32) << 1;
        }
        Ok(Self {
            pipes,
            hdp: Hdp::find(ips)?,
            state: State::Idle,
            aggregated_doorbells,
            sched_version: 0,
            kiq_version: 0,
        })
    }

    pub fn adopt<P: Platform>(
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        [sched, kiq]: [[Page; PIPE_PAGES]; 2],
    ) -> Result<Option<Self>, Error> {
        let sched = adopt_pipe(p, sched, AMDGPU_NAVI10_DOORBELL_MES_RING0 << 1);
        let kiq = adopt_pipe(p, kiq, AMDGPU_NAVI10_DOORBELL_MES_RING1 << 1);
        let mqd_mc = gmc.vram_to_mc(kiq.mqd_vram.offset());
        let mqd_lo = ips.reg_offset(GC_HWID, CP_MQD_BASE_ADDR)?;
        let mqd_hi = ips.reg_offset(GC_HWID, CP_MQD_BASE_ADDR_HI)?;
        grbm_select(p, ips, 3, Pipe::Kiq as u32, 0, 0)?;
        let lo = rreg32(p, mqd_lo);
        let hi = rreg32(p, mqd_hi);
        grbm_select(p, ips, 0, 0, 0, 0)?;
        if lo != mqd_mc as u32 || hi != (mqd_mc >> 32) as u32 {
            return Ok(None);
        }
        let mut ctx = Self::new(ips, [sched, kiq])?;
        ctx.kiq_version = read_mes_version(p, ips, Pipe::Kiq as u32)?;
        ctx.sched_version = read_mes_version(p, ips, Pipe::Sched as u32)?;
        Ok(Some(ctx))
    }

    pub async fn init<P: Platform>(
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        [sched, kiq]: [[Page; PIPE_PAGES]; 2],
        ucode_start_addr: u64,
    ) -> Result<Self, Error> {
        let mut ctx = Self::new(
            ips,
            [
                init_pipe(p, sched, AMDGPU_NAVI10_DOORBELL_MES_RING0 << 1),
                init_pipe(p, kiq, AMDGPU_NAVI10_DOORBELL_MES_RING1 << 1),
            ],
        )?;
        ctx.init_pipes(p, ips, gmc, ucode_start_addr).await?;
        Ok(ctx)
    }

    async fn init_pipes<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        ucode_start_addr: u64,
    ) -> Result<(), Error> {
        enable_mes_pipes(p, ips, false, ucode_start_addr).await?;

        // Configure `RLC_CP_SCHEDULERS` BEFORE enabling MES pipes (`mes_v12_0.c:1961-1985`).
        let sched_reg = ips.reg_offset(GC_HWID, RLC_CP_SCHEDULERS)?;
        let mut sched_val = rreg32(p, sched_reg) & 0xffff_ff00;
        sched_val |= (3 << 5) | (1 << 3) | 0x80;
        wreg32(p, sched_reg, sched_val);

        enable_mes_pipes(p, ips, true, ucode_start_addr).await?;

        init_pipe_mqd(p, gmc, &self.pipes[Pipe::Kiq as usize]);
        init_kiq_hqd_regs(p, ips, &self.pipes[Pipe::Kiq as usize])?;
        self.kiq_version = read_mes_version(p, ips, Pipe::Kiq as u32)?;

        self.set_hw_resources(p, ips, gmc, Pipe::Kiq).await?;
        self.set_hw_resources_1(p, gmc, Pipe::Kiq).await?;
        enable_unmapped_doorbell(p, ips, true)?;

        init_pipe_mqd(p, gmc, &self.pipes[Pipe::Sched as usize]);
        self.map_sched_pipe(p, gmc).await?;
        self.sched_version = read_mes_version(p, ips, Pipe::Sched as u32)?;

        self.set_hw_resources(p, ips, gmc, Pipe::Sched).await?;
        self.set_hw_resources_1(p, gmc, Pipe::Sched).await?;
        init_aggregated_doorbells(p, ips, &self.aggregated_doorbells)?;
        self.query_scheduler_status(p, gmc, Pipe::Sched).await
    }

    pub async fn add_gfx_queue<P: Platform>(
        &mut self,
        p: &P,
        gmc: &GmcConfig,
        params: &AddGfxQueueParams,
    ) -> Result<(), Error> {
        let mut pkt = Frame::new(MES_SCH_API_ADD_QUEUE);
        pkt.put(MES_ADD_QUEUE_PROCESS_ID, params.process_id.to_le_bytes());
        pkt.put(
            MES_ADD_QUEUE_PAGE_TABLE_BASE_ADDR,
            params.page_table_base_addr.to_le_bytes(),
        );
        pkt.put(MES_ADD_QUEUE_PROCESS_VA_END, (MAX_VM_PFN - 1).to_le_bytes());
        // 10 ms (100 ns units)
        pkt.put(MES_ADD_QUEUE_PROCESS_QUANTUM, 100_000u64.to_le_bytes());
        pkt.put(
            MES_ADD_QUEUE_PROCESS_CONTEXT_ADDR,
            params.process_context_mc.to_le_bytes(),
        );
        // 1 ms
        pkt.put(MES_ADD_QUEUE_GANG_QUANTUM, 10_000u64.to_le_bytes());
        pkt.put(
            MES_ADD_QUEUE_GANG_CONTEXT_ADDR,
            params.gang_context_mc.to_le_bytes(),
        );
        let normal = AMD_PRIORITY_LEVEL_NORMAL.to_le_bytes();
        pkt.put(MES_ADD_QUEUE_INPROCESS_GANG_PRIORITY, normal);
        pkt.put(MES_ADD_QUEUE_GANG_GLOBAL_PRIORITY_LEVEL, normal);
        pkt.put(
            MES_ADD_QUEUE_DOORBELL_OFFSET,
            params.doorbell_dword.to_le_bytes(),
        );
        pkt.put(MES_ADD_QUEUE_MQD_ADDR, params.mqd_mc.to_le_bytes());
        pkt.put(MES_ADD_QUEUE_WPTR_ADDR, params.wptr_mc.to_le_bytes());
        pkt.put(MES_ADD_QUEUE_QUEUE_TYPE, MES_QUEUE_TYPE_GFX.to_le_bytes());
        pkt.put(
            MES_ADD_QUEUE_GDS_SIZE,
            params.queue_size_dwords.to_le_bytes(),
        );
        pkt.put(
            MES_ADD_QUEUE_VM_CONTEXT_CNTL,
            params.vm_context_cntl.to_le_bytes(),
        );
        self.submit_and_poll(p, gmc, Pipe::Sched, pkt, MES_ADD_QUEUE_API_STATUS)
            .await
    }

    pub async fn remove_gfx_queue<P: Platform>(
        &mut self,
        p: &P,
        gmc: &GmcConfig,
        doorbell_dword: u32,
        gang_context_mc: u64,
    ) -> Result<(), Error> {
        let mut pkt = Frame::new(MES_SCH_API_REMOVE_QUEUE);
        pkt.put(
            MES_REMOVE_QUEUE_DOORBELL_OFFSET,
            doorbell_dword.to_le_bytes(),
        );
        pkt.put(
            MES_REMOVE_QUEUE_GANG_CONTEXT_ADDR,
            gang_context_mc.to_le_bytes(),
        );
        pkt.put(
            MES_REMOVE_QUEUE_QUEUE_TYPE,
            MES_QUEUE_TYPE_GFX.to_le_bytes(),
        );
        self.submit_and_poll(p, gmc, Pipe::Sched, pkt, MES_REMOVE_QUEUE_API_STATUS)
            .await
    }

    /// Take one graphics queue off the card whatever it is running, the
    /// others left as they are (`mes_userq_reset`). The queue is still the
    /// scheduler's to remove.
    pub async fn reset_gfx_queue<P: Platform>(
        &mut self,
        p: &P,
        gmc: &GmcConfig,
        doorbell_dword: u32,
    ) -> Result<(), Error> {
        let mut pkt = Frame::new(MES_SCH_API_RESET);
        let only = field_set(0, MES_RESET_RESET_QUEUE_ONLY, 1);
        pkt.put(MES_RESET_RESET_QUEUE_ONLY_WORD, only.to_le_bytes());
        pkt.put(MES_RESET_DOORBELL_OFFSET, doorbell_dword.to_le_bytes());
        pkt.put(MES_RESET_QUEUE_TYPE, MES_QUEUE_TYPE_GFX.to_le_bytes());
        self.submit_and_poll(p, gmc, Pipe::Sched, pkt, MES_RESET_API_STATUS)
            .await
    }

    /// Suspend one gang (or all gangs when `gang_context_mc == 0`).
    pub(crate) fn begin_suspend<P: Platform>(
        &mut self,
        p: &P,
        gmc: &GmcConfig,
        gang_context_mc: u64,
        doorbell_dword: u32,
    ) -> Result<(), Error> {
        let mut pkt = Frame::new(MES_SCH_API_SUSPEND);
        let all = field_set(
            0,
            MES_SUSPEND_SUSPEND_ALL_GANGS,
            u32::from(gang_context_mc == 0),
        );
        pkt.put(MES_SUSPEND_SUSPEND_ALL_GANGS_WORD, all.to_le_bytes());
        pkt.put(MES_SUSPEND_GANG_CONTEXT_ADDR, gang_context_mc.to_le_bytes());
        pkt.put(MES_SUSPEND_DOORBELL_OFFSET, doorbell_dword.to_le_bytes());
        self.issue(p, gmc, Pipe::Sched, pkt, MES_SUSPEND_API_STATUS)
    }

    /// Resume one gang (or all gangs when `gang_context_mc == 0`).
    pub(crate) fn begin_resume<P: Platform>(
        &mut self,
        p: &P,
        gmc: &GmcConfig,
        gang_context_mc: u64,
        doorbell_dword: u32,
    ) -> Result<(), Error> {
        let mut pkt = Frame::new(MES_SCH_API_RESUME);
        let all = field_set(
            0,
            MES_RESUME_RESUME_ALL_GANGS,
            u32::from(gang_context_mc == 0),
        );
        pkt.put(MES_RESUME_RESUME_ALL_GANGS_WORD, all.to_le_bytes());
        pkt.put(MES_RESUME_GANG_CONTEXT_ADDR, gang_context_mc.to_le_bytes());
        pkt.put(MES_RESUME_DOORBELL_OFFSET, doorbell_dword.to_le_bytes());
        self.issue(p, gmc, Pipe::Sched, pkt, MES_RESUME_API_STATUS)
    }

    /// Ask MES to invalidate TLBs for `pasid` on GFXHUB (`hub_id = 0`).
    ///
    /// Submitted on `Pipe::Kiq` (pipe 1), matching `mes_v12_0.c:1204`.
    pub(crate) fn begin_invalidate<P: Platform>(
        &mut self,
        p: &P,
        gmc: &GmcConfig,
        pasid: u16,
    ) -> Result<(), Error> {
        // By pasid, which is selector 0, on GFXHUB, which is hub 0.
        let mut pkt = Frame::new(MES_SCH_API_INV_TLBS);
        // heavyweight
        pkt.put(MES_INV_TLBS_FLUSH_TYPE, [2u8]);
        pkt.put(MES_INV_TLBS_INV_SEL_ID, pasid.to_le_bytes());
        self.issue(p, gmc, Pipe::Kiq, pkt, MES_INV_TLBS_API_STATUS)
    }

    async fn map_sched_pipe<P: Platform>(&mut self, p: &P, gmc: &GmcConfig) -> Result<(), Error> {
        let sched = self.pipes[Pipe::Sched as usize];
        // Pipe 0's queue 0, which a frame of zeros names.
        let mut pkt = Frame::new(MES_SCH_API_ADD_QUEUE);
        pkt.put(
            MES_ADD_QUEUE_DOORBELL_OFFSET,
            sched.doorbell_dword.to_le_bytes(),
        );
        let mqd = gmc.vram_to_mc(sched.mqd_vram.offset());
        pkt.put(MES_ADD_QUEUE_MQD_ADDR, mqd.to_le_bytes());
        let wptr = gmc.vram_to_mc(sched.wptr_vram.offset());
        pkt.put(MES_ADD_QUEUE_WPTR_ADDR, wptr.to_le_bytes());
        pkt.put(MES_ADD_QUEUE_QUEUE_TYPE, MES_QUEUE_TYPE_SCHQ.to_le_bytes());
        let legacy = field_set(0, MES_ADD_QUEUE_MAP_LEGACY_KQ, 1);
        pkt.put(MES_ADD_QUEUE_MAP_LEGACY_KQ_WORD, legacy.to_le_bytes());
        self.submit_and_poll(p, gmc, Pipe::Kiq, pkt, MES_ADD_QUEUE_API_STATUS)
            .await
    }

    async fn set_hw_resources<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        pipe: Pipe,
    ) -> Result<(), Error> {
        let mut pkt = Frame::new(MES_SCH_API_SET_HW_RSRC);

        // The paging vmid is 0, as a frame of zeros says.
        if pipe == Pipe::Sched {
            let vmids = u32::from(MES_VMIDS).to_le_bytes();
            pkt.put(MES_SET_HW_RSRC_VMID_MASK_MMHUB, vmids);
            pkt.put(MES_SET_HW_RSRC_VMID_MASK_GFXHUB, vmids);
            // GC 12.0.1 has 8 GFX queues on pipe 0 (`amdgpu_mes.c:109-111`,
            // `gfx_v12_0.c:1418-1420`) and 4 compute queues per pipe with kernel queues disabled.
            pkt.put_words(MES_SET_HW_RSRC_GFX_HQD_MASK, [0xff]);
            pkt.put_words(MES_SET_HW_RSRC_COMPUTE_HQD_MASK, [0x0f, 0x0f]);
            pkt.put_words(
                MES_SET_HW_RSRC_AGGREGATED_DOORBELLS,
                self.aggregated_doorbells,
            );
        }

        let sch_ctx = gmc.vram_to_mc(self.pipes[pipe as usize].sch_ctx_vram.offset());
        pkt.put(MES_SET_HW_RSRC_G_SCH_CTX_GPU_MC_PTR, sch_ctx.to_le_bytes());
        let fence = gmc.vram_to_mc(self.pipes[pipe as usize].query_fence_vram.offset());
        pkt.put(
            MES_SET_HW_RSRC_QUERY_STATUS_FENCE_GPU_MC_PTR,
            fence.to_le_bytes(),
        );

        for (hw_id, at) in [
            (GC_HWID, MES_SET_HW_RSRC_GC_BASE),
            (MMHUB_HWID, MES_SET_HW_RSRC_MMHUB_BASE),
            (OSSSYS_HWID, MES_SET_HW_RSRC_OSSSYS_BASE),
        ] {
            if let Some(entry) = ips.find(hw_id, 0) {
                let n = (entry.num_bases as usize).min(5);
                pkt.put_words(at, entry.bases.into_iter().take(n));
            }
        }

        let mut flags = 0u32;
        flags = field_set(flags, MES_SET_HW_RSRC_DISABLE_RESET, 1);
        flags = field_set(flags, MES_SET_HW_RSRC_USE_DIFFERENT_VMID_COMPUTE, 1);
        flags = field_set(flags, MES_SET_HW_RSRC_DISABLE_MES_LOG, 1);
        flags = field_set(flags, MES_SET_HW_RSRC_ENABLE_LEVEL_PROCESS_QUANTUM_CHECK, 1);
        flags = field_set(flags, MES_SET_HW_RSRC_ENABLE_REG_ACTIVE_POLL, 1);
        flags = field_set(flags, MES_SET_HW_RSRC_UNMAPPED_DOORBELL_HANDLING, 2);
        pkt.put(MES_SET_HW_RSRC_FLAGS, flags.to_le_bytes());
        pkt.put(MES_SET_HW_RSRC_OVERSUBSCRIPTION_TIMER, 50u32.to_le_bytes());
        self.submit_and_poll(p, gmc, pipe, pkt, MES_SET_HW_RSRC_API_STATUS)
            .await
    }

    async fn set_hw_resources_1<P: Platform>(
        &mut self,
        p: &P,
        gmc: &GmcConfig,
        pipe: Pipe,
    ) -> Result<(), Error> {
        let mut pkt = Frame::new(MES_SCH_API_SET_HW_RSRC_1);
        pkt.put(
            MES_SET_HW_RSRC_1_MES_KIQ_UNMAP_TIMEOUT,
            0x0au32.to_le_bytes(),
        );
        let fence = gmc.vram_to_mc(self.pipes[pipe as usize].cleaner_fence_vram.offset());
        pkt.put(
            MES_SET_HW_RSRC_1_CLEANER_SHADER_FENCE_MC_ADDR,
            fence.to_le_bytes(),
        );
        self.submit_and_poll(p, gmc, pipe, pkt, MES_SET_HW_RSRC_1_API_STATUS)
            .await
    }

    async fn query_scheduler_status<P: Platform>(
        &mut self,
        p: &P,
        gmc: &GmcConfig,
        pipe: Pipe,
    ) -> Result<(), Error> {
        let pkt = Frame::new(MES_SCH_API_QUERY_SCHEDULER_STATUS);
        self.submit_and_poll(p, gmc, pipe, pkt, MES_QUERY_STATUS_API_STATUS)
            .await
    }

    async fn submit_and_poll<P: Platform>(
        &mut self,
        p: &P,
        gmc: &GmcConfig,
        pipe: Pipe,
        frame: Frame,
        api_status: usize,
    ) -> Result<(), Error> {
        self.issue(p, gmc, pipe, frame, api_status)?;
        loop {
            match self.poll(p) {
                Step::Ready(r) => break r,
                Step::RetryAt(at) => step::rest(p, at).await,
            }
        }
    }

    fn issue<P: Platform>(
        &mut self,
        p: &P,
        gmc: &GmcConfig,
        pipe: Pipe,
        mut frame: Frame,
        api_status: usize,
    ) -> Result<(), Error> {
        if !matches!(self.state, State::Idle) {
            return Err(ErrorKind::Lost.at("idle scheduler", pipe as usize, 0u8));
        }
        let ps = &mut self.pipes[pipe as usize];
        let status_mc = gmc.vram_to_mc(ps.status_vram.offset());
        let fence_mc = gmc.vram_to_mc(ps.fence_vram.offset());

        p.vram_write64(ps.status_vram.at(0), 0);
        let seq = ps.fence_seq.wrapping_add(1);

        // A status is where to answer, then the value to answer with.
        frame.put(api_status, status_mc.to_le_bytes());
        frame.put(api_status.saturating_add(8), 1u64.to_le_bytes());
        let mut query = Frame::new(MES_SCH_API_QUERY_SCHEDULER_STATUS);
        query.put(MES_QUERY_STATUS_API_STATUS, fence_mc.to_le_bytes());
        query.put(MES_QUERY_STATUS_API_STATUS + 8, seq.to_le_bytes());

        // The pipe's write pointer and sequence move only once the doorbell
        // has handed both frames to the firmware. A failure before it leaves
        // nothing in the ring that a later command would carry along.
        let frame_dw = API_FRAME_SIZE_IN_DWORDS as u64;
        write_ring_frame(p, ps, ps.wptr_dw, &frame.0);
        write_ring_frame(p, ps, ps.wptr_dw.wrapping_add(frame_dw), &query.0);
        let wptr = ps.wptr_dw.wrapping_add(2 * frame_dw);
        p.vram_write64(ps.wptr_vram.at(0), wptr);
        self.hdp.flush(p);
        ring_doorbell(p, ps.doorbell_dword, wptr);
        ps.wptr_dw = wptr;
        ps.fence_seq = seq;

        self.state = State::Pending {
            fence_vram: ps.fence_vram,
            status_vram: ps.status_vram,
            seq,
            poll: Backoff::new(p, Wait::MesFence, (100, 2_000_000)),
        };
        Ok(())
    }

    pub(crate) fn poll(&mut self, p: &impl Platform) -> Step<Result<(), Error>> {
        let State::Pending {
            fence_vram,
            status_vram,
            seq,
            poll,
        } = &mut self.state
        else {
            return Step::Ready(Err(ErrorKind::Lost.at(
                "pending scheduler command",
                0u8,
                0u8,
            )));
        };
        let read = || p.vram_read64(fence_vram.at(0));
        let result = match poll.probe(p, read, |fence| fence == *seq) {
            Step::RetryAt(at) => return Step::RetryAt(at),
            Step::Ready(Err(fence)) => Err(ErrorKind::MesTimeout
                .at("mes fence in vram", fence_vram.offset(), fence)
                .want(*seq)),
            Step::Ready(Ok(_)) => {
                let status = p.vram_read64(status_vram.at(0));
                if status as u32 == 1 {
                    Ok(())
                } else {
                    Err(ErrorKind::MesFailed
                        .at("mes api status in vram", status_vram.offset(), status)
                        .want(1u8))
                }
            }
        };
        self.state = match result {
            Ok(()) => State::Idle,
            Err(e) => State::Ended(e),
        };
        Step::Ready(result)
    }
}

/// Write a frame at dword `at_dw` of a pipe's ring. The ring is one page,
/// so it wraps as the page does.
fn write_ring_frame<P: Platform>(
    p: &P,
    ps: &MesPipeState,
    at_dw: u64,
    frame: &[u8; MES_FRAME_BYTES],
) {
    p.vram_write_bytes(ps.ring_vram.at(at_dw.wrapping_mul(4)), frame);
}

fn pipe_from_pages(pages: [Page; PIPE_PAGES], doorbell_dword: u32) -> MesPipeState {
    let [
        ring_vram,
        eop_vram,
        mqd_vram,
        rptr_vram,
        wptr_vram,
        fence_vram,
        status_vram,
        sch_ctx_vram,
        query_fence_vram,
        cleaner_fence_vram,
    ] = pages;
    MesPipeState {
        ring_vram,
        eop_vram,
        mqd_vram,
        rptr_vram,
        wptr_vram,
        fence_vram,
        status_vram,
        sch_ctx_vram,
        query_fence_vram,
        cleaner_fence_vram,
        doorbell_dword,
        wptr_dw: 0,
        fence_seq: 0,
    }
}

fn adopt_pipe<P: Platform>(p: &P, pages: [Page; PIPE_PAGES], doorbell_dword: u32) -> MesPipeState {
    let mut ps = pipe_from_pages(pages, doorbell_dword);
    ps.wptr_dw = p.vram_read64(ps.wptr_vram.at(0));
    ps.fence_seq = p.vram_read64(ps.fence_vram.at(0));
    ps
}

fn init_pipe<P: Platform>(p: &P, pages: [Page; PIPE_PAGES], doorbell_dword: u32) -> MesPipeState {
    for page in pages {
        p.vram_zero(page.at(0), PAGE_SIZE as usize);
    }
    pipe_from_pages(pages, doorbell_dword)
}

async fn enable_mes_pipes<P: Platform>(
    p: &P,
    ips: &IpTable,
    enable: bool,
    ucode_start_addr: u64,
) -> Result<(), Error> {
    let cntl_reg = ips.reg_offset(GC_HWID, CP_MES_CNTL)?;
    if !enable {
        let mut data = rreg32(p, cntl_reg);
        data = field_set(data, CP_MES_CNTL_MES_PIPE0_ACTIVE, 0);
        data = field_set(data, CP_MES_CNTL_MES_PIPE1_ACTIVE, 0);
        data = field_set(data, CP_MES_CNTL_MES_INVALIDATE_ICACHE, 1);
        data = field_set(data, CP_MES_CNTL_MES_PIPE0_RESET, 1);
        data = field_set(data, CP_MES_CNTL_MES_PIPE1_RESET, 1);
        data = field_set(data, CP_MES_CNTL_MES_HALT, 1);
        wreg32(p, cntl_reg, data);
        return Ok(());
    }

    let start_lo = ips.reg_offset(GC_HWID, CP_MES_PRGRM_CNTR_START)?;
    let start_hi = ips.reg_offset(GC_HWID, CP_MES_PRGRM_CNTR_START_HI)?;
    let pc = ucode_start_addr >> 2;

    for pipe in 0..2u32 {
        grbm_select(p, ips, 3, pipe, 0, 0)?;
        let mut data = rreg32(p, cntl_reg);
        data = if pipe == 0 {
            field_set(data, CP_MES_CNTL_MES_PIPE0_RESET, 1)
        } else {
            field_set(data, CP_MES_CNTL_MES_PIPE1_RESET, 1)
        };
        wreg32(p, cntl_reg, data);

        wreg32(p, start_lo, pc as u32);
        wreg32(p, start_hi, (pc >> 32) as u32);

        let mut active = field_set(0, CP_MES_CNTL_MES_PIPE0_ACTIVE, 1);
        if pipe == 1 {
            active = field_set(active, CP_MES_CNTL_MES_PIPE1_ACTIVE, 1);
        }
        wreg32(p, cntl_reg, active);
    }
    grbm_select(p, ips, 0, 0, 0, 0)?;
    step::pause_us(p, 500).await;
    Ok(())
}

fn init_pipe_mqd<P: Platform>(p: &P, gmc: &GmcConfig, ps: &MesPipeState) {
    let m = ps.mqd_vram;
    p.vram_zero(m.at(0), PAGE_SIZE as usize);

    let eop_mc = gmc.vram_to_mc(ps.eop_vram.offset()) >> 8;
    let mqd_mc = gmc.vram_to_mc(ps.mqd_vram.offset());
    let ring_mc = gmc.vram_to_mc(ps.ring_vram.offset()) >> 8;
    let rptr_mc = gmc.vram_to_mc(ps.rptr_vram.offset());
    let wptr_mc = gmc.vram_to_mc(ps.wptr_vram.offset());

    let eop_size = (MES_EOP_BYTES / 4).trailing_zeros() - 1;
    let eop_cntl = field_set(
        CP_HQD_EOP_CONTROL_DEFAULT,
        CP_HQD_EOP_CONTROL_EOP_SIZE,
        eop_size,
    );
    let mqd_cntl = field_set(CP_MQD_CONTROL_DEFAULT, CP_MQD_CONTROL_VMID, 0);

    let q_size = (MES_RING_BYTES / 4).trailing_zeros() - 1;
    let rptr_blk = ((PAGE_SIZE as usize / 4).trailing_zeros() - 1) << 8;
    let mut pq_cntl = CP_HQD_PQ_CONTROL_DEFAULT;
    pq_cntl = field_set(pq_cntl, CP_HQD_PQ_CONTROL_QUEUE_SIZE, q_size);
    pq_cntl = field_set(pq_cntl, CP_HQD_PQ_CONTROL_RPTR_BLOCK_SIZE, rptr_blk);
    pq_cntl = field_set(pq_cntl, CP_HQD_PQ_CONTROL_UNORD_DISPATCH, 1);
    pq_cntl = field_set(pq_cntl, CP_HQD_PQ_CONTROL_TUNNEL_DISPATCH, 0);
    pq_cntl = field_set(pq_cntl, CP_HQD_PQ_CONTROL_PRIV_STATE, 1);
    pq_cntl = field_set(pq_cntl, CP_HQD_PQ_CONTROL_KMD_QUEUE, 1);
    pq_cntl = field_set(pq_cntl, CP_HQD_PQ_CONTROL_NO_UPDATE_RPTR, 1);

    let mut db_cntl = 0u32;
    db_cntl = field_set(
        db_cntl,
        CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_OFFSET,
        ps.doorbell_dword,
    );
    db_cntl = field_set(db_cntl, CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_EN, 1);
    db_cntl = field_set(db_cntl, CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_SOURCE, 0);
    db_cntl = field_set(db_cntl, CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_HIT, 0);

    let persistent = field_set(
        CP_HQD_PERSISTENT_STATE_DEFAULT,
        CP_HQD_PERSISTENT_STATE_PRELOAD_SIZE,
        0x55,
    );

    p.vram_write32(m.at(CMQD_HEADER), 0xc031_0800);
    p.vram_write32(m.at(CMQD_COMPUTE_PIPELINESTAT_ENABLE), 1);
    p.vram_write32(m.at(CMQD_COMPUTE_STATIC_THREAD_MGMT_SE0), 0xffff_ffff);
    p.vram_write32(m.at(CMQD_COMPUTE_STATIC_THREAD_MGMT_SE1), 0xffff_ffff);
    p.vram_write32(m.at(CMQD_COMPUTE_STATIC_THREAD_MGMT_SE2), 0xffff_ffff);
    p.vram_write32(m.at(CMQD_COMPUTE_STATIC_THREAD_MGMT_SE3), 0xffff_ffff);
    p.vram_write32(m.at(CMQD_COMPUTE_MISC_RESERVED), 7);
    p.vram_write32(m.at(CMQD_CP_HQD_EOP_BASE_ADDR_LO), eop_mc as u32);
    p.vram_write32(m.at(CMQD_CP_HQD_EOP_BASE_ADDR_HI), (eop_mc >> 32) as u32);
    p.vram_write32(m.at(CMQD_CP_HQD_EOP_CONTROL), eop_cntl);
    p.vram_write32(
        m.at(CMQD_CP_MQD_BASE_ADDR_LO),
        (mqd_mc as u32) & 0xffff_fffc,
    );
    p.vram_write32(m.at(CMQD_CP_MQD_BASE_ADDR_HI), (mqd_mc >> 32) as u32);
    p.vram_write32(m.at(CMQD_CP_MQD_CONTROL), mqd_cntl);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_BASE_LO), ring_mc as u32);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_BASE_HI), (ring_mc >> 32) as u32);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_RPTR), 0);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_WPTR_LO), 0);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_WPTR_HI), 0);
    p.vram_write32(
        m.at(CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_LO),
        (rptr_mc as u32) & 0xffff_fffc,
    );
    p.vram_write32(
        m.at(CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_HI),
        ((rptr_mc >> 32) as u32) & 0xffff,
    );
    p.vram_write32(
        m.at(CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_LO),
        (wptr_mc as u32) & 0xffff_fff8,
    );
    p.vram_write32(
        m.at(CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_HI),
        ((wptr_mc >> 32) as u32) & 0xffff,
    );
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_CONTROL), pq_cntl);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_DOORBELL_CONTROL), db_cntl);
    p.vram_write32(m.at(CMQD_CP_HQD_VMID), 0);
    p.vram_write32(m.at(CMQD_CP_HQD_ACTIVE), 1);
    p.vram_write32(m.at(CMQD_CP_HQD_PERSISTENT_STATE), persistent);
    p.vram_write32(m.at(CMQD_CP_HQD_IB_CONTROL), CP_HQD_IB_CONTROL_DEFAULT);
    p.vram_write32(m.at(CMQD_CP_HQD_IQ_TIMER), CP_HQD_IQ_TIMER_DEFAULT);
    p.vram_write32(m.at(CMQD_CP_HQD_QUANTUM), CP_HQD_QUANTUM_DEFAULT);
    p.vram_write32(m.at(CMQD_RESERVED_184), 1 << 15);
}

fn init_kiq_hqd_regs<P: Platform>(p: &P, ips: &IpTable, ps: &MesPipeState) -> Result<(), Error> {
    let m = ps.mqd_vram;
    grbm_select(p, ips, 3, Pipe::Kiq as u32, 0, 0)?;

    let vmid_reg = ips.reg_offset(GC_HWID, CP_HQD_VMID)?;
    wreg32(
        p,
        vmid_reg,
        field_set(rreg32(p, vmid_reg), CP_HQD_VMID_VMID, 0),
    );

    let db_reg = ips.reg_offset(GC_HWID, CP_HQD_PQ_DOORBELL_CONTROL)?;
    wreg32(
        p,
        db_reg,
        field_set(rreg32(p, db_reg), CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_EN, 0),
    );

    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_MQD_BASE_ADDR)?,
        p.vram_read32(m.at(CMQD_CP_MQD_BASE_ADDR_LO)),
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_MQD_BASE_ADDR_HI)?,
        p.vram_read32(m.at(CMQD_CP_MQD_BASE_ADDR_HI)),
    );
    wreg32(p, ips.reg_offset(GC_HWID, CP_MQD_CONTROL)?, 0);
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_BASE)?,
        p.vram_read32(m.at(CMQD_CP_HQD_PQ_BASE_LO)),
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_BASE_HI)?,
        p.vram_read32(m.at(CMQD_CP_HQD_PQ_BASE_HI)),
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_RPTR_REPORT_ADDR)?,
        p.vram_read32(m.at(CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_LO)),
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_RPTR_REPORT_ADDR_HI)?,
        p.vram_read32(m.at(CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_HI)),
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_CONTROL)?,
        p.vram_read32(m.at(CMQD_CP_HQD_PQ_CONTROL)),
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_WPTR_POLL_ADDR)?,
        p.vram_read32(m.at(CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_LO)),
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_WPTR_POLL_ADDR_HI)?,
        p.vram_read32(m.at(CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_HI)),
    );
    wreg32(
        p,
        db_reg,
        p.vram_read32(m.at(CMQD_CP_HQD_PQ_DOORBELL_CONTROL)),
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PERSISTENT_STATE)?,
        p.vram_read32(m.at(CMQD_CP_HQD_PERSISTENT_STATE)),
    );
    wreg32(p, ips.reg_offset(GC_HWID, CP_HQD_ACTIVE)?, 1);

    grbm_select(p, ips, 0, 0, 0, 0)
}

fn init_aggregated_doorbells<P: Platform>(
    p: &P,
    ips: &IpTable,
    dbs: &[u32; 5],
) -> Result<(), Error> {
    const REGS: [Reg; 5] = [
        CP_MES_DOORBELL_CONTROL1,
        CP_MES_DOORBELL_CONTROL2,
        CP_MES_DOORBELL_CONTROL3,
        CP_MES_DOORBELL_CONTROL4,
        CP_MES_DOORBELL_CONTROL5,
    ];
    for (reg, &db) in REGS.iter().zip(dbs.iter()) {
        let off = ips.reg_offset(GC_HWID, *reg)?;
        let mut val = rreg32(p, off);
        val = field_set(val, CP_MES_DOORBELL_CONTROL1_DOORBELL_OFFSET, db);
        val = field_set(val, CP_MES_DOORBELL_CONTROL1_DOORBELL_EN, 1);
        val = field_set(val, CP_MES_DOORBELL_CONTROL1_DOORBELL_HIT, 0);
        wreg32(p, off, val);
    }
    let gfx_ctl = ips.reg_offset(GC_HWID, CP_HQD_GFX_CONTROL)?;
    wreg32(
        p,
        gfx_ctl,
        field_set(0, CP_HQD_GFX_CONTROL_DB_UPDATED_MSG_EN, 1),
    );
    Ok(())
}

fn enable_unmapped_doorbell<P: Platform>(p: &P, ips: &IpTable, enable: bool) -> Result<(), Error> {
    let reg = ips.reg_offset(GC_HWID, CP_UNMAPPED_DOORBELL)?;
    let mut val = rreg32(p, reg);
    val = field_set(val, CP_UNMAPPED_DOORBELL_PROC_LSB, 0xd);
    val = field_set(val, CP_UNMAPPED_DOORBELL_ENABLE, u32::from(enable));
    wreg32(p, reg, val);
    Ok(())
}

fn read_mes_version<P: Platform>(p: &P, ips: &IpTable, pipe: u32) -> Result<u32, Error> {
    grbm_select(p, ips, 3, pipe, 0, 0)?;
    let ver = rreg32(p, ips.reg_offset(GC_HWID, CP_MES_GP3_LO)?);
    grbm_select(p, ips, 0, 0, 0, 0)?;
    Ok(ver)
}
