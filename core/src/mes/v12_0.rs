use core::mem::size_of;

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
use super::super::mem::{BlockAllocator, PAGE_SIZE, PageCarver};
use super::super::nbif::v6_3_1::flush_hdp;
use super::super::nbif::v6_3_1_regs::{
    AMDGPU_NAVI10_DOORBELL_MES_RING0, AMDGPU_NAVI10_DOORBELL_MES_RING1,
};
use super::super::platform::{LogLevel, Platform, field_set, ring_doorbell, rreg32, wreg32};
use super::super::props::IpTable;
use super::super::reg::Reg;
use super::super::vm::{AddressSpace, MAX_VM_PFN};
use super::v12_api_defs::{
    AMD_PRIORITY_LEVEL_NORMAL, API_FRAME_SIZE_IN_DWORDS, MES_ADD_QUEUE_API_STATUS,
    MES_ADD_QUEUE_DOORBELL_OFFSET, MES_ADD_QUEUE_MAP_LEGACY_KQ, MES_ADD_QUEUE_MQD_ADDR,
    MES_ADD_QUEUE_PAGE_TABLE_BASE_ADDR, MES_ADD_QUEUE_PIPE_ID, MES_ADD_QUEUE_QUEUE_TYPE,
    MES_ADD_QUEUE_VM_CONTEXT_CNTL, MES_ADD_QUEUE_WPTR_ADDR, MES_API_HEADER_DWSIZE,
    MES_API_HEADER_OPCODE, MES_API_HEADER_TYPE, MES_API_TYPE_SCHEDULER, MES_INV_TLBS_API_STATUS,
    MES_INV_TLBS_INV_SEL, MES_QUERY_STATUS_API_STATUS, MES_QUEUE_TYPE_GFX, MES_QUEUE_TYPE_SCHQ,
    MES_REMOVE_QUEUE_API_STATUS, MES_REMOVE_QUEUE_DOORBELL_OFFSET,
    MES_REMOVE_QUEUE_GANG_CONTEXT_ADDR, MES_REMOVE_QUEUE_QUEUE_TYPE, MES_RESUME_API_STATUS,
    MES_RESUME_GANG_CONTEXT_ADDR, MES_RESUME_RESUME_ALL_GANGS, MES_SCH_API_ADD_QUEUE,
    MES_SCH_API_INV_TLBS, MES_SCH_API_QUERY_SCHEDULER_STATUS, MES_SCH_API_REMOVE_QUEUE,
    MES_SCH_API_RESUME, MES_SCH_API_SET_HW_RSRC, MES_SCH_API_SET_HW_RSRC_1, MES_SCH_API_SUSPEND,
    MES_SET_HW_RSRC_1_API_STATUS, MES_SET_HW_RSRC_1_CLEANER_SHADER_FENCE_MC_ADDR,
    MES_SET_HW_RSRC_API_STATUS, MES_SET_HW_RSRC_DISABLE_MES_LOG, MES_SET_HW_RSRC_DISABLE_RESET,
    MES_SET_HW_RSRC_ENABLE_LEVEL_PROCESS_QUANTUM_CHECK, MES_SET_HW_RSRC_ENABLE_REG_ACTIVE_POLL,
    MES_SET_HW_RSRC_FLAGS, MES_SET_HW_RSRC_G_SCH_CTX_GPU_MC_PTR, MES_SET_HW_RSRC_GC_BASE,
    MES_SET_HW_RSRC_UNMAPPED_DOORBELL_HANDLING, MES_SET_HW_RSRC_USE_DIFFERENT_VMID_COMPUTE,
    MES_SUSPEND_API_STATUS, MES_SUSPEND_GANG_CONTEXT_ADDR, MES_SUSPEND_SUSPEND_ALL_GANGS,
    MES_SUSPEND_SUSPEND_FENCE_ADDR,
};

const PIPE_SCHED: usize = 0;
const PIPE_KIQ: usize = 1;
const MES_RING_BYTES: usize = PAGE_SIZE as usize;
const MES_EOP_BYTES: usize = PAGE_SIZE as usize;
const MES_FRAME_BYTES: usize = (API_FRAME_SIZE_IN_DWORDS as usize) * 4;

/// Aggregated doorbell qword base (page 1 = 4 KiB = 512 qwords = 1024 dwords),
/// placed past the kernel doorbell page (`amdgpu_doorbell_mgr.c:162`).
const AGGREGATED_DB_BASE_QWORD: u32 = 0x200;

// ---- Wire-format MES 12 API packets (`#pragma pack(push, 8)` in mes_v12_api_def.h) ----

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MesApiStatus {
    fence_addr: u64,
    fence_value: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MesSetHwResources {
    header: u32,
    vmid_mask_mmhub: u32,
    vmid_mask_gfxhub: u32,
    gds_size: u32,
    paging_vmid: u32,
    compute_hqd_mask: [u32; 8],
    gfx_hqd_mask: [u32; 2],
    sdma_hqd_mask: [u32; 2],
    aggregated_doorbells: [u32; 5],
    g_sch_ctx_gpu_mc_ptr: u64,
    query_status_fence_gpu_mc_ptr: u64,
    gc_base: [u32; 8],
    mmhub_base: [u32; 8],
    osssys_base: [u32; 8],
    api_status: MesApiStatus,
    flags: u32,
    oversubscription_timer: u32,
    doorbell_info: u64,
    event_intr_history_gpu_mc_ptr: u64,
    timestamp: u64,
    os_tdr_timeout_in_sec: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MesSetHwResources1 {
    header: u32,
    _pad0: u32,
    api_status: MesApiStatus,
    timestamp: u64,
    flags: u32,
    _pad1: u32,
    mes_debug_ctx_mc_addr: u64,
    mes_debug_ctx_size: u32,
    mes_kiq_unmap_timeout: u32,
    coop_sch_shared_mc_addr: u64,
    cleaner_shader_fence_mc_addr: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MesAddQueue {
    header: u32,
    process_id: u32,
    page_table_base_addr: u64,
    process_va_start: u64,
    process_va_end: u64,
    process_quantum: u64,
    process_context_addr: u64,
    gang_quantum: u64,
    gang_context_addr: u64,
    inprocess_gang_priority: u32,
    gang_global_priority_level: u32,
    doorbell_offset: u32,
    _pad0: u32,
    mqd_addr: u64,
    wptr_addr: u64,
    h_context: u64,
    h_queue: u64,
    queue_type: u32,
    gds_base: u32,
    gds_size: u32,
    gws_base: u32,
    gws_size: u32,
    oa_mask: u32,
    trap_handler_addr: u64,
    vm_context_cntl: u32,
    flags: u32,
    api_status: MesApiStatus,
    tma_addr: u64,
    sch_id: u32,
    _pad1: u32,
    timestamp: u64,
    process_context_array_index: u32,
    gang_context_array_index: u32,
    pipe_id: u32,
    queue_id: u32,
    alignment_mode_setting: u32,
    full_sh_mem_config_data: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MesRemoveQueue {
    header: u32,
    doorbell_offset: u32,
    gang_context_addr: u64,
    flags: u32,
    _pad0: u32,
    api_status: MesApiStatus,
    pipe_id: u32,
    queue_id: u32,
    tf_addr: u64,
    tf_data: u32,
    queue_type: u32,
    timestamp: u64,
    gang_context_array_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MesSuspend {
    header: u32,
    flags: u32,
    gang_context_addr: u64,
    suspend_fence_addr: u64,
    suspend_fence_value: u32,
    _pad0: u32,
    api_status: MesApiStatus,
    sch_id: u32,
    doorbell_offset: u32,
    timestamp: u64,
    legacy_uq_type: u32,
    legacy_uq_priority_level: u32,
    gang_context_array_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MesResume {
    header: u32,
    flags: u32,
    gang_context_addr: u64,
    api_status: MesApiStatus,
    doorbell_offset: u32,
    _pad0: u32,
    timestamp: u64,
    gang_context_array_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MesQueryStatus {
    header: u32,
    subopcode: u32,
    api_status: MesApiStatus,
    timestamp: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MesInvTlbs {
    header: u32,
    _pad0: u32,
    api_status: MesApiStatus,
    inv_sel: u8,
    flush_type: u8,
    inv_sel_id: u16,
    hub_id: u32,
    inv_range_va_start: u64,
    inv_range_size: u64,
    reserved: u64,
}

const _: () = assert!(size_of::<MesSetHwResources>() <= MES_FRAME_BYTES);
const _: () = assert!(size_of::<MesSetHwResources1>() <= MES_FRAME_BYTES);
const _: () = assert!(size_of::<MesAddQueue>() <= MES_FRAME_BYTES);
const _: () = assert!(size_of::<MesRemoveQueue>() <= MES_FRAME_BYTES);
const _: () = assert!(size_of::<MesSuspend>() <= MES_FRAME_BYTES);
const _: () = assert!(size_of::<MesResume>() <= MES_FRAME_BYTES);
const _: () = assert!(size_of::<MesQueryStatus>() <= MES_FRAME_BYTES);
const _: () = assert!(size_of::<MesInvTlbs>() <= MES_FRAME_BYTES);

const _: () = assert!(
    core::mem::offset_of!(MesSetHwResources, g_sch_ctx_gpu_mc_ptr)
        == MES_SET_HW_RSRC_G_SCH_CTX_GPU_MC_PTR
);
const _: () = assert!(core::mem::offset_of!(MesSetHwResources, gc_base) == MES_SET_HW_RSRC_GC_BASE);
const _: () =
    assert!(core::mem::offset_of!(MesSetHwResources, api_status) == MES_SET_HW_RSRC_API_STATUS);
const _: () = assert!(core::mem::offset_of!(MesSetHwResources, flags) == MES_SET_HW_RSRC_FLAGS);
const _: () =
    assert!(core::mem::offset_of!(MesSetHwResources1, api_status) == MES_SET_HW_RSRC_1_API_STATUS);
const _: () = assert!(
    core::mem::offset_of!(MesSetHwResources1, cleaner_shader_fence_mc_addr)
        == MES_SET_HW_RSRC_1_CLEANER_SHADER_FENCE_MC_ADDR
);
const _: () = assert!(
    core::mem::offset_of!(MesAddQueue, page_table_base_addr) == MES_ADD_QUEUE_PAGE_TABLE_BASE_ADDR
);
const _: () =
    assert!(core::mem::offset_of!(MesAddQueue, doorbell_offset) == MES_ADD_QUEUE_DOORBELL_OFFSET);
const _: () = assert!(core::mem::offset_of!(MesAddQueue, mqd_addr) == MES_ADD_QUEUE_MQD_ADDR);
const _: () = assert!(core::mem::offset_of!(MesAddQueue, wptr_addr) == MES_ADD_QUEUE_WPTR_ADDR);
const _: () = assert!(core::mem::offset_of!(MesAddQueue, queue_type) == MES_ADD_QUEUE_QUEUE_TYPE);
const _: () =
    assert!(core::mem::offset_of!(MesAddQueue, vm_context_cntl) == MES_ADD_QUEUE_VM_CONTEXT_CNTL);
const _: () = assert!(core::mem::offset_of!(MesAddQueue, api_status) == MES_ADD_QUEUE_API_STATUS);
const _: () = assert!(core::mem::offset_of!(MesAddQueue, pipe_id) == MES_ADD_QUEUE_PIPE_ID);
const _: () = assert!(
    core::mem::offset_of!(MesRemoveQueue, doorbell_offset) == MES_REMOVE_QUEUE_DOORBELL_OFFSET
);
const _: () = assert!(
    core::mem::offset_of!(MesRemoveQueue, gang_context_addr) == MES_REMOVE_QUEUE_GANG_CONTEXT_ADDR
);
const _: () =
    assert!(core::mem::offset_of!(MesRemoveQueue, api_status) == MES_REMOVE_QUEUE_API_STATUS);
const _: () =
    assert!(core::mem::offset_of!(MesRemoveQueue, queue_type) == MES_REMOVE_QUEUE_QUEUE_TYPE);
const _: () =
    assert!(core::mem::offset_of!(MesSuspend, gang_context_addr) == MES_SUSPEND_GANG_CONTEXT_ADDR);
const _: () = assert!(
    core::mem::offset_of!(MesSuspend, suspend_fence_addr) == MES_SUSPEND_SUSPEND_FENCE_ADDR
);
const _: () = assert!(core::mem::offset_of!(MesSuspend, api_status) == MES_SUSPEND_API_STATUS);
const _: () =
    assert!(core::mem::offset_of!(MesResume, gang_context_addr) == MES_RESUME_GANG_CONTEXT_ADDR);
const _: () = assert!(core::mem::offset_of!(MesResume, api_status) == MES_RESUME_API_STATUS);
const _: () =
    assert!(core::mem::offset_of!(MesQueryStatus, api_status) == MES_QUERY_STATUS_API_STATUS);
const _: () = assert!(core::mem::offset_of!(MesInvTlbs, api_status) == MES_INV_TLBS_API_STATUS);
const _: () = assert!(core::mem::offset_of!(MesInvTlbs, inv_sel) == MES_INV_TLBS_INV_SEL);

#[inline]
const fn mes_header(opcode: u32) -> u32 {
    let mut h = 0u32;
    h = field_set(h, MES_API_HEADER_TYPE, MES_API_TYPE_SCHEDULER);
    h = field_set(h, MES_API_HEADER_OPCODE, opcode);
    field_set(h, MES_API_HEADER_DWSIZE, API_FRAME_SIZE_IN_DWORDS)
}

#[derive(Debug, Clone, Copy, Default)]
struct MesPipeState {
    ring_vram: u64,
    eop_vram: u64,
    mqd_vram: u64,
    rptr_vram: u64,
    wptr_vram: u64,
    fence_vram: u64,
    status_vram: u64,
    sch_ctx_vram: u64,
    query_fence_vram: u64,
    cleaner_fence_vram: u64,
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

#[derive(Debug, Clone, Copy)]
pub struct MesContext {
    pipes: [MesPipeState; 2],
    /// A command went to the firmware and its answer was never read, so what
    /// the firmware holds now is unknown. Nothing more is asked of it: every
    /// later command times out here, and the host resets the card.
    unanswered: bool,
    aggregated_doorbells: [u32; 5],
    pub sched_version: u32,
    pub kiq_version: u32,
}

pub(crate) fn dump_regs<P: Platform>(p: &P, ips: &IpTable) {
    let cntl = ips
        .reg_offset(GC_HWID, CP_MES_CNTL)
        .map(|r| rreg32(p, r))
        .unwrap_or(0xffff_ffff);
    let mut pcs = [0xffff_ffffu32; 2];
    let mut vers = [0xffff_ffffu32; 2];
    for pipe in 0..2usize {
        if grbm_select(p, ips, 3, pipe as u32, 0, 0).is_ok() {
            pcs[pipe] = ips
                .reg_offset(GC_HWID, CP_MES_INSTR_PNTR)
                .map(|r| rreg32(p, r))
                .unwrap_or(0xffff_ffff);
            vers[pipe] = ips
                .reg_offset(GC_HWID, CP_MES_GP3_LO)
                .map(|r| rreg32(p, r))
                .unwrap_or(0xffff_ffff);
        }
    }
    if grbm_select(p, ips, 0, 0, 0, 0).is_err() {
        return;
    }
    p.log(
        LogLevel::Error,
        format_args!(
            "mes dump: CP_MES_CNTL=0x{cntl:08x} P0(pc=0x{:08x} ver=0x{:08x}) P1(pc=0x{:08x} ver=0x{:08x})",
            pcs[0], vers[0], pcs[1], vers[1]
        ),
    );
}

impl MesContext {
    pub fn init<P: Platform>(
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        ucode_start_addr: u64,
    ) -> Result<Self, Error> {
        let mut aggregated_doorbells = [0u32; 5];
        for (i, slot) in aggregated_doorbells.iter_mut().enumerate() {
            *slot = (AGGREGATED_DB_BASE_QWORD + i as u32) << 1;
        }
        let sched = alloc_pipe(p, vram, carver, AMDGPU_NAVI10_DOORBELL_MES_RING0 << 1)?;
        let kiq = match alloc_pipe(p, vram, carver, AMDGPU_NAVI10_DOORBELL_MES_RING1 << 1) {
            Ok(k) => k,
            Err(e) => {
                free_pipe(vram, carver, &sched);
                return Err(e);
            }
        };
        let mut ctx = Self {
            pipes: [sched, kiq],
            unanswered: false,
            aggregated_doorbells,
            sched_version: 0,
            kiq_version: 0,
        };

        if let Err(e) = ctx.init_pipes(p, ips, gmc, ucode_start_addr) {
            dump_regs(p, ips);
            // Halt MES pipes BEFORE freeing their ring/MQD VRAM so no live pipe can UAF.
            if let Err(halt_err) = halt_pipes(p, ips) {
                p.log(
                    LogLevel::Warn,
                    format_args!("mes halt after init failure returned {halt_err}"),
                );
            }
            free_pipe(vram, carver, &ctx.pipes[PIPE_SCHED]);
            free_pipe(vram, carver, &ctx.pipes[PIPE_KIQ]);
            return Err(e);
        }
        Ok(ctx)
    }

    fn init_pipes<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        ucode_start_addr: u64,
    ) -> Result<(), Error> {
        enable_mes_pipes(p, ips, false, ucode_start_addr)?;

        // Configure `RLC_CP_SCHEDULERS` BEFORE enabling MES pipes (`mes_v12_0.c:1961-1985`).
        let sched_reg = ips.reg_offset(GC_HWID, RLC_CP_SCHEDULERS)?;
        let mut sched_val = rreg32(p, sched_reg) & 0xffff_ff00;
        sched_val |= (3 << 5) | (1 << 3) | 0x80;
        wreg32(p, sched_reg, sched_val);

        enable_mes_pipes(p, ips, true, ucode_start_addr)?;

        init_pipe_mqd(p, gmc, &self.pipes[PIPE_KIQ])?;
        init_kiq_hqd_regs(p, ips, &self.pipes[PIPE_KIQ])?;
        self.kiq_version = read_mes_version(p, ips, PIPE_KIQ as u32)?;

        self.set_hw_resources(p, ips, gmc, PIPE_KIQ)?;
        self.set_hw_resources_1(p, ips, gmc, PIPE_KIQ)?;
        enable_unmapped_doorbell(p, ips, true)?;

        init_pipe_mqd(p, gmc, &self.pipes[PIPE_SCHED])?;
        self.map_sched_pipe(p, ips, gmc)?;
        self.sched_version = read_mes_version(p, ips, PIPE_SCHED as u32)?;

        self.set_hw_resources(p, ips, gmc, PIPE_SCHED)?;
        self.set_hw_resources_1(p, ips, gmc, PIPE_SCHED)?;
        init_aggregated_doorbells(p, ips, &self.aggregated_doorbells)?;
        self.query_scheduler_status(p, ips, gmc, PIPE_SCHED)
    }

    pub fn add_gfx_queue<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        params: &AddGfxQueueParams,
    ) -> Result<(), Error> {
        let mut pkt = zeroed::<MesAddQueue>();
        pkt.header = mes_header(MES_SCH_API_ADD_QUEUE);
        pkt.process_id = params.process_id;
        pkt.page_table_base_addr = params.page_table_base_addr;
        pkt.process_va_start = 0;
        pkt.process_va_end = MAX_VM_PFN - 1;
        // 10 ms (100 ns units)
        pkt.process_quantum = 100_000;
        pkt.process_context_addr = params.process_context_mc;
        // 1 ms
        pkt.gang_quantum = 10_000;
        pkt.gang_context_addr = params.gang_context_mc;
        pkt.inprocess_gang_priority = AMD_PRIORITY_LEVEL_NORMAL;
        pkt.gang_global_priority_level = AMD_PRIORITY_LEVEL_NORMAL;
        pkt.doorbell_offset = params.doorbell_dword;
        pkt.mqd_addr = params.mqd_mc;
        pkt.wptr_addr = params.wptr_mc;
        pkt.queue_type = MES_QUEUE_TYPE_GFX;
        pkt.gds_size = params.queue_size_dwords;
        pkt.vm_context_cntl = params.vm_context_cntl;

        let status_off = core::mem::offset_of!(MesAddQueue, api_status);
        self.submit_and_poll(p, ips, gmc, PIPE_SCHED, as_bytes(&pkt), status_off)
    }

    pub fn remove_gfx_queue<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        doorbell_dword: u32,
        gang_context_mc: u64,
    ) -> Result<(), Error> {
        let mut pkt = zeroed::<MesRemoveQueue>();
        pkt.header = mes_header(MES_SCH_API_REMOVE_QUEUE);
        pkt.doorbell_offset = doorbell_dword;
        pkt.gang_context_addr = gang_context_mc;
        pkt.queue_type = MES_QUEUE_TYPE_GFX;

        let status_off = core::mem::offset_of!(MesRemoveQueue, api_status);
        self.submit_and_poll(p, ips, gmc, PIPE_SCHED, as_bytes(&pkt), status_off)
    }

    /// Suspend one gang (or all gangs when `gang_context_mc == 0`).
    pub fn suspend_gang<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        gang_context_mc: u64,
        doorbell_dword: u32,
    ) -> Result<(), Error> {
        let mut pkt = zeroed::<MesSuspend>();
        pkt.header = mes_header(MES_SCH_API_SUSPEND);
        pkt.flags = field_set(
            0,
            MES_SUSPEND_SUSPEND_ALL_GANGS,
            u32::from(gang_context_mc == 0),
        );
        pkt.gang_context_addr = gang_context_mc;
        pkt.doorbell_offset = doorbell_dword;

        let status_off = core::mem::offset_of!(MesSuspend, api_status);
        self.submit_and_poll(p, ips, gmc, PIPE_SCHED, as_bytes(&pkt), status_off)
    }

    /// Resume one gang (or all gangs when `gang_context_mc == 0`).
    pub fn resume_gang<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        gang_context_mc: u64,
        doorbell_dword: u32,
    ) -> Result<(), Error> {
        let mut pkt = zeroed::<MesResume>();
        pkt.header = mes_header(MES_SCH_API_RESUME);
        pkt.flags = field_set(
            0,
            MES_RESUME_RESUME_ALL_GANGS,
            u32::from(gang_context_mc == 0),
        );
        pkt.gang_context_addr = gang_context_mc;
        pkt.doorbell_offset = doorbell_dword;

        let status_off = core::mem::offset_of!(MesResume, api_status);
        // Queues a resume never reached stay suspended, every process's,
        // until the card is reset: a scheduler failure, whatever stopped it.
        self.submit_and_poll(p, ips, gmc, PIPE_SCHED, as_bytes(&pkt), status_off)
            .map_err(|e| match e.kind {
                ErrorKind::MesTimeout | ErrorKind::MesFailed => e,
                _ => Error {
                    kind: ErrorKind::MesFailed,
                    ..e
                },
            })
    }

    /// Ask MES to invalidate TLBs for `pasid` on GFXHUB (`hub_id = 0`).
    ///
    /// Submitted on `PIPE_KIQ` (pipe 1), matching `mes_v12_0.c:1204`.
    pub fn invalidate_tlbs<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        pasid: u16,
    ) -> Result<(), Error> {
        let mut pkt = zeroed::<MesInvTlbs>();
        pkt.header = mes_header(MES_SCH_API_INV_TLBS);
        // by pasid
        pkt.inv_sel = 0;
        // heavyweight
        pkt.flush_type = 2;
        pkt.inv_sel_id = pasid;
        // GFXHUB
        pkt.hub_id = 0;

        let status_off = core::mem::offset_of!(MesInvTlbs, api_status);
        self.submit_and_poll(p, ips, gmc, PIPE_KIQ, as_bytes(&pkt), status_off)
    }

    /// Take `count` blocks' entries from `va` of `space` away from the gpu:
    /// the queues suspended if the space has any, the entries cleared, the
    /// hdp and the tlbs flushed, the queues resumed. This is the one way an
    /// entry the gpu could have walked leaves a space. If any of it fails
    /// the gpu may still reach what was mapped, and the space is lost.
    pub fn revoke<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        space: &mut AddressSpace,
        va: u64,
        count: usize,
    ) -> Result<(), Error> {
        let suspended = space.has_active_queues();
        let mut revoked = if suspended {
            self.suspend_gang(p, ips, gmc, 0, 0)
        } else {
            Ok(())
        };
        if revoked.is_ok() {
            revoked = space
                .unmap_blocks(p, va, count)
                .and_then(|()| flush_hdp(p, ips))
                .and_then(|()| self.invalidate_tlbs(p, ips, gmc, space.pasid));
            // Every process's queues were suspended with this one's, and
            // run again whatever became of the entries.
            if suspended {
                revoked = revoked.and(self.resume_gang(p, ips, gmc, 0, 0));
            }
        }
        if revoked.is_err() {
            space.mark_lost();
        }
        revoked
    }

    pub fn shutdown<P: Platform>(
        self,
        p: &P,
        ips: &IpTable,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
    ) -> Result<(), Error> {
        let res = halt_pipes(p, ips);
        for pipe in &self.pipes {
            free_pipe(vram, carver, pipe);
        }
        res
    }

    fn map_sched_pipe<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
    ) -> Result<(), Error> {
        let sched = self.pipes[PIPE_SCHED];
        let mut pkt = zeroed::<MesAddQueue>();
        pkt.header = mes_header(MES_SCH_API_ADD_QUEUE);
        pkt.pipe_id = 0;
        pkt.queue_id = 0;
        pkt.doorbell_offset = sched.doorbell_dword;
        pkt.mqd_addr = gmc.vram_to_mc(sched.mqd_vram);
        pkt.wptr_addr = gmc.vram_to_mc(sched.wptr_vram);
        pkt.queue_type = MES_QUEUE_TYPE_SCHQ;
        pkt.flags = field_set(0, MES_ADD_QUEUE_MAP_LEGACY_KQ, 1);

        let status_off = core::mem::offset_of!(MesAddQueue, api_status);
        self.submit_and_poll(p, ips, gmc, PIPE_KIQ, as_bytes(&pkt), status_off)
    }

    fn set_hw_resources<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        pipe: usize,
    ) -> Result<(), Error> {
        let mut pkt = zeroed::<MesSetHwResources>();
        pkt.header = mes_header(MES_SCH_API_SET_HW_RSRC);

        if pipe == PIPE_SCHED {
            pkt.vmid_mask_mmhub = 0xff00;
            pkt.vmid_mask_gfxhub = 0xff00;
            pkt.paging_vmid = 0;
            // GC 12.0.1 has 8 GFX queues on pipe 0 (`amdgpu_mes.c:109-111`,
            // `gfx_v12_0.c:1418-1420`) and 4 compute queues per pipe with kernel queues disabled.
            pkt.gfx_hqd_mask[0] = 0xff;
            pkt.compute_hqd_mask[0] = 0x0f;
            pkt.compute_hqd_mask[1] = 0x0f;
            pkt.aggregated_doorbells = self.aggregated_doorbells;
        }

        pkt.g_sch_ctx_gpu_mc_ptr = gmc.vram_to_mc(self.pipes[pipe].sch_ctx_vram);
        pkt.query_status_fence_gpu_mc_ptr = gmc.vram_to_mc(self.pipes[pipe].query_fence_vram);

        copy_ip_bases(ips, GC_HWID, &mut pkt.gc_base);
        copy_ip_bases(ips, MMHUB_HWID, &mut pkt.mmhub_base);
        copy_ip_bases(ips, OSSSYS_HWID, &mut pkt.osssys_base);

        let mut flags = 0u32;
        flags = field_set(flags, MES_SET_HW_RSRC_DISABLE_RESET, 1);
        flags = field_set(flags, MES_SET_HW_RSRC_USE_DIFFERENT_VMID_COMPUTE, 1);
        flags = field_set(flags, MES_SET_HW_RSRC_DISABLE_MES_LOG, 1);
        flags = field_set(flags, MES_SET_HW_RSRC_ENABLE_LEVEL_PROCESS_QUANTUM_CHECK, 1);
        flags = field_set(flags, MES_SET_HW_RSRC_ENABLE_REG_ACTIVE_POLL, 1);
        flags = field_set(flags, MES_SET_HW_RSRC_UNMAPPED_DOORBELL_HANDLING, 2);
        pkt.flags = flags;
        pkt.oversubscription_timer = 50;

        let status_off = core::mem::offset_of!(MesSetHwResources, api_status);
        self.submit_and_poll(p, ips, gmc, pipe, as_bytes(&pkt), status_off)
    }

    fn set_hw_resources_1<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        pipe: usize,
    ) -> Result<(), Error> {
        let mut pkt = zeroed::<MesSetHwResources1>();
        pkt.header = mes_header(MES_SCH_API_SET_HW_RSRC_1);
        pkt.mes_kiq_unmap_timeout = 0x0a;
        pkt.cleaner_shader_fence_mc_addr = gmc.vram_to_mc(self.pipes[pipe].cleaner_fence_vram);

        let status_off = core::mem::offset_of!(MesSetHwResources1, api_status);
        self.submit_and_poll(p, ips, gmc, pipe, as_bytes(&pkt), status_off)
    }

    fn query_scheduler_status<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        pipe: usize,
    ) -> Result<(), Error> {
        let mut pkt = zeroed::<MesQueryStatus>();
        pkt.header = mes_header(MES_SCH_API_QUERY_SCHEDULER_STATUS);
        let status_off = core::mem::offset_of!(MesQueryStatus, api_status);
        self.submit_and_poll(p, ips, gmc, pipe, as_bytes(&pkt), status_off)
    }

    fn submit_and_poll<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        pipe: usize,
        pkt_bytes: &[u8],
        api_status_off: usize,
    ) -> Result<(), Error> {
        if pkt_bytes.len() > MES_FRAME_BYTES || api_status_off + 16 > MES_FRAME_BYTES {
            return Err(ErrorKind::InvalidArgument
                .at("mes packet length", api_status_off, pkt_bytes.len())
                .want(MES_FRAME_BYTES));
        }

        if self.unanswered {
            return Err(ErrorKind::MesTimeout.at("mes answer to an earlier command", pipe, 0u8));
        }
        let ps = &mut self.pipes[pipe];
        let status_mc = gmc.vram_to_mc(ps.status_vram);
        let fence_mc = gmc.vram_to_mc(ps.fence_vram);

        p.vram_write64(ps.status_vram, 0)?;
        let seq = ps.fence_seq.wrapping_add(1);

        let mut frame = [0u8; MES_FRAME_BYTES];
        frame[..pkt_bytes.len()].copy_from_slice(pkt_bytes);
        frame[api_status_off..api_status_off + 8].copy_from_slice(&status_mc.to_le_bytes());
        frame[api_status_off + 8..api_status_off + 16].copy_from_slice(&1u64.to_le_bytes());

        let mut qpkt = zeroed::<MesQueryStatus>();
        qpkt.header = mes_header(MES_SCH_API_QUERY_SCHEDULER_STATUS);
        qpkt.api_status.fence_addr = fence_mc;
        qpkt.api_status.fence_value = seq;
        let mut qframe = [0u8; MES_FRAME_BYTES];
        let qbytes = as_bytes(&qpkt);
        qframe[..qbytes.len()].copy_from_slice(qbytes);

        // The pipe's write pointer and sequence move only once the doorbell
        // has handed both frames to the firmware. A failure before it leaves
        // nothing in the ring that a later command would carry along.
        let frame_dw = API_FRAME_SIZE_IN_DWORDS as u64;
        write_ring_frame(p, ps, ps.wptr_dw, &frame)?;
        write_ring_frame(p, ps, ps.wptr_dw.wrapping_add(frame_dw), &qframe)?;
        let wptr = ps.wptr_dw.wrapping_add(2 * frame_dw);
        p.vram_write64(ps.wptr_vram, wptr)?;
        flush_hdp(p, ips)?;
        ring_doorbell(p, ps.doorbell_dword, wptr)?;
        ps.wptr_dw = wptr;
        ps.fence_seq = seq;

        let (fence_vram, status_vram) = (ps.fence_vram, ps.status_vram);
        // From here the firmware has the command: an answer that cannot be
        // read is one never given.
        self.unanswered = true;
        let unanswered = |e: Error| Error {
            kind: ErrorKind::MesTimeout,
            ..e
        };
        let mut fence = 0;
        for _ in 0..20_000 {
            fence = p.vram_read64(fence_vram).map_err(unanswered)?;
            if fence >= seq {
                break;
            }
            p.delay_us(100);
        }
        if fence < seq {
            return Err(ErrorKind::MesTimeout
                .at("mes fence in vram", fence_vram, fence)
                .want(seq));
        }
        let status = p.vram_read64(status_vram).map_err(unanswered)?;
        self.unanswered = false;
        if (status as u32) == 0 {
            return Err(ErrorKind::MesFailed.at("mes api status in vram", status_vram, status));
        }
        Ok(())
    }
}

fn write_ring_frame<P: Platform>(
    p: &P,
    ps: &MesPipeState,
    at_dw: u64,
    frame: &[u8; MES_FRAME_BYTES],
) -> Result<(), Error> {
    let ring_dw_mask = ((MES_RING_BYTES / 4) - 1) as u64;
    p.vram_write_bytes(ps.ring_vram + (at_dw & ring_dw_mask) * 4, frame)
}

fn alloc_pipe<P: Platform>(
    p: &P,
    vram: &mut BlockAllocator,
    carver: &mut PageCarver,
    doorbell_dword: u32,
) -> Result<MesPipeState, Error> {
    let mut pages = [0u64; 10];
    for i in 0..pages.len() {
        match carver.alloc_page(vram) {
            Ok(off) => pages[i] = off,
            Err(e) => {
                for &prev in &pages[..i] {
                    carver.free_pages(vram, prev, 1);
                }
                return Err(e);
            }
        }
    }
    for &off in &pages {
        p.vram_zero(off, PAGE_SIZE as usize)?;
    }
    Ok(MesPipeState {
        ring_vram: pages[0],
        eop_vram: pages[1],
        mqd_vram: pages[2],
        rptr_vram: pages[3],
        wptr_vram: pages[4],
        fence_vram: pages[5],
        status_vram: pages[6],
        sch_ctx_vram: pages[7],
        query_fence_vram: pages[8],
        cleaner_fence_vram: pages[9],
        doorbell_dword,
        wptr_dw: 0,
        fence_seq: 0,
    })
}

fn free_pipe(vram: &mut BlockAllocator, carver: &mut PageCarver, ps: &MesPipeState) {
    let pages = [
        ps.ring_vram,
        ps.eop_vram,
        ps.mqd_vram,
        ps.rptr_vram,
        ps.wptr_vram,
        ps.fence_vram,
        ps.status_vram,
        ps.sch_ctx_vram,
        ps.query_fence_vram,
        ps.cleaner_fence_vram,
    ];
    for off in pages {
        if off != 0 {
            carver.free_pages(vram, off, 1);
        }
    }
}

pub(crate) fn halt_pipes<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    enable_mes_pipes(p, ips, false, 0)
}

fn enable_mes_pipes<P: Platform>(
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
    p.delay_us(500);
    Ok(())
}

fn init_pipe_mqd<P: Platform>(p: &P, gmc: &GmcConfig, ps: &MesPipeState) -> Result<(), Error> {
    let m = ps.mqd_vram;
    p.vram_zero(m, PAGE_SIZE as usize)?;

    let eop_mc = gmc.vram_to_mc(ps.eop_vram) >> 8;
    let mqd_mc = gmc.vram_to_mc(ps.mqd_vram);
    let ring_mc = gmc.vram_to_mc(ps.ring_vram) >> 8;
    let rptr_mc = gmc.vram_to_mc(ps.rptr_vram);
    let wptr_mc = gmc.vram_to_mc(ps.wptr_vram);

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

    p.vram_write32(m + CMQD_HEADER, 0xc031_0800)?;
    p.vram_write32(m + CMQD_COMPUTE_PIPELINESTAT_ENABLE, 1)?;
    p.vram_write32(m + CMQD_COMPUTE_STATIC_THREAD_MGMT_SE0, 0xffff_ffff)?;
    p.vram_write32(m + CMQD_COMPUTE_STATIC_THREAD_MGMT_SE1, 0xffff_ffff)?;
    p.vram_write32(m + CMQD_COMPUTE_STATIC_THREAD_MGMT_SE2, 0xffff_ffff)?;
    p.vram_write32(m + CMQD_COMPUTE_STATIC_THREAD_MGMT_SE3, 0xffff_ffff)?;
    p.vram_write32(m + CMQD_COMPUTE_MISC_RESERVED, 7)?;
    p.vram_write32(m + CMQD_CP_HQD_EOP_BASE_ADDR_LO, eop_mc as u32)?;
    p.vram_write32(m + CMQD_CP_HQD_EOP_BASE_ADDR_HI, (eop_mc >> 32) as u32)?;
    p.vram_write32(m + CMQD_CP_HQD_EOP_CONTROL, eop_cntl)?;
    p.vram_write32(m + CMQD_CP_MQD_BASE_ADDR_LO, (mqd_mc as u32) & 0xffff_fffc)?;
    p.vram_write32(m + CMQD_CP_MQD_BASE_ADDR_HI, (mqd_mc >> 32) as u32)?;
    p.vram_write32(m + CMQD_CP_MQD_CONTROL, mqd_cntl)?;
    p.vram_write32(m + CMQD_CP_HQD_PQ_BASE_LO, ring_mc as u32)?;
    p.vram_write32(m + CMQD_CP_HQD_PQ_BASE_HI, (ring_mc >> 32) as u32)?;
    p.vram_write32(m + CMQD_CP_HQD_PQ_RPTR, 0)?;
    p.vram_write32(m + CMQD_CP_HQD_PQ_WPTR_LO, 0)?;
    p.vram_write32(m + CMQD_CP_HQD_PQ_WPTR_HI, 0)?;
    p.vram_write32(
        m + CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_LO,
        (rptr_mc as u32) & 0xffff_fffc,
    )?;
    p.vram_write32(
        m + CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_HI,
        ((rptr_mc >> 32) as u32) & 0xffff,
    )?;
    p.vram_write32(
        m + CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_LO,
        (wptr_mc as u32) & 0xffff_fff8,
    )?;
    p.vram_write32(
        m + CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_HI,
        ((wptr_mc >> 32) as u32) & 0xffff,
    )?;
    p.vram_write32(m + CMQD_CP_HQD_PQ_CONTROL, pq_cntl)?;
    p.vram_write32(m + CMQD_CP_HQD_PQ_DOORBELL_CONTROL, db_cntl)?;
    p.vram_write32(m + CMQD_CP_HQD_VMID, 0)?;
    p.vram_write32(m + CMQD_CP_HQD_ACTIVE, 1)?;
    p.vram_write32(m + CMQD_CP_HQD_PERSISTENT_STATE, persistent)?;
    p.vram_write32(m + CMQD_CP_HQD_IB_CONTROL, CP_HQD_IB_CONTROL_DEFAULT)?;
    p.vram_write32(m + CMQD_CP_HQD_IQ_TIMER, CP_HQD_IQ_TIMER_DEFAULT)?;
    p.vram_write32(m + CMQD_CP_HQD_QUANTUM, CP_HQD_QUANTUM_DEFAULT)?;
    p.vram_write32(m + CMQD_RESERVED_184, 1 << 15)
}

fn init_kiq_hqd_regs<P: Platform>(p: &P, ips: &IpTable, ps: &MesPipeState) -> Result<(), Error> {
    let m = ps.mqd_vram;
    grbm_select(p, ips, 3, PIPE_KIQ as u32, 0, 0)?;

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
        p.vram_read32(m + CMQD_CP_MQD_BASE_ADDR_LO)?,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_MQD_BASE_ADDR_HI)?,
        p.vram_read32(m + CMQD_CP_MQD_BASE_ADDR_HI)?,
    );
    wreg32(p, ips.reg_offset(GC_HWID, CP_MQD_CONTROL)?, 0);
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_BASE)?,
        p.vram_read32(m + CMQD_CP_HQD_PQ_BASE_LO)?,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_BASE_HI)?,
        p.vram_read32(m + CMQD_CP_HQD_PQ_BASE_HI)?,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_RPTR_REPORT_ADDR)?,
        p.vram_read32(m + CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_LO)?,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_RPTR_REPORT_ADDR_HI)?,
        p.vram_read32(m + CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_HI)?,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_CONTROL)?,
        p.vram_read32(m + CMQD_CP_HQD_PQ_CONTROL)?,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_WPTR_POLL_ADDR)?,
        p.vram_read32(m + CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_LO)?,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PQ_WPTR_POLL_ADDR_HI)?,
        p.vram_read32(m + CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_HI)?,
    );
    wreg32(
        p,
        db_reg,
        p.vram_read32(m + CMQD_CP_HQD_PQ_DOORBELL_CONTROL)?,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_HQD_PERSISTENT_STATE)?,
        p.vram_read32(m + CMQD_CP_HQD_PERSISTENT_STATE)?,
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

fn copy_ip_bases(ips: &IpTable, hw_id: u16, dst: &mut [u32; 8]) {
    if let Some(entry) = ips.find(hw_id, 0) {
        let n = (entry.num_bases as usize).min(5);
        dst[..n].copy_from_slice(&entry.bases[..n]);
    }
}

fn zeroed<T: Copy>() -> T {
    // SAFETY: all MES wire structs here are plain integer POD types where all-zeros is valid.
    unsafe { core::mem::zeroed() }
}

fn as_bytes<T>(val: &T) -> &[u8] {
    // SAFETY: plain `#[repr(C)]` integer POD structs initialized with zeroed padding.
    unsafe { core::slice::from_raw_parts((val as *const T).cast::<u8>(), size_of::<T>()) }
}
