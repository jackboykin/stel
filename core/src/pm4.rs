use super::error::{Error, ErrorKind};
use super::gc::v12_0_cb_defs::{DI_SRC_SEL_AUTO_INDEX, DI_SRC_SEL_DMA};
use super::gc::v12_0_regs::{
    CMQD_COMPUTE_MISC_RESERVED, CMQD_COMPUTE_PIPELINESTAT_ENABLE,
    CMQD_COMPUTE_STATIC_THREAD_MGMT_SE0, CMQD_COMPUTE_STATIC_THREAD_MGMT_SE1,
    CMQD_COMPUTE_STATIC_THREAD_MGMT_SE2, CMQD_COMPUTE_STATIC_THREAD_MGMT_SE3, CMQD_CP_HQD_ACTIVE,
    CMQD_CP_HQD_EOP_BASE_ADDR_HI, CMQD_CP_HQD_EOP_BASE_ADDR_LO, CMQD_CP_HQD_EOP_CONTROL,
    CMQD_CP_HQD_IB_CONTROL, CMQD_CP_HQD_PERSISTENT_STATE, CMQD_CP_HQD_PIPE_PRIORITY,
    CMQD_CP_HQD_PQ_BASE_HI, CMQD_CP_HQD_PQ_BASE_LO, CMQD_CP_HQD_PQ_CONTROL,
    CMQD_CP_HQD_PQ_DOORBELL_CONTROL, CMQD_CP_HQD_PQ_RPTR, CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_HI,
    CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_LO, CMQD_CP_HQD_PQ_WPTR_HI, CMQD_CP_HQD_PQ_WPTR_LO,
    CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_HI, CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_LO, CMQD_CP_HQD_QUANTUM,
    CMQD_CP_HQD_QUEUE_PRIORITY, CMQD_CP_HQD_VMID, CMQD_CP_MQD_BASE_ADDR_HI,
    CMQD_CP_MQD_BASE_ADDR_LO, CMQD_CP_MQD_CONTROL, CMQD_FENCE_ADDRESS_HI, CMQD_FENCE_ADDRESS_LO,
    CMQD_HEADER, CP_GFX_HQD_CNTL_DEFAULT, CP_GFX_HQD_CNTL_KMD_QUEUE, CP_GFX_HQD_CNTL_RB_BLKSZ,
    CP_GFX_HQD_CNTL_RB_BUFSZ, CP_GFX_HQD_CNTL_RB_NON_PRIV, CP_GFX_HQD_QUANTUM_DEFAULT,
    CP_GFX_HQD_QUANTUM_QUANTUM_EN, CP_GFX_HQD_QUEUE_PRIORITY_DEFAULT,
    CP_GFX_HQD_QUEUE_PRIORITY_PRIORITY_LEVEL, CP_GFX_HQD_RPTR_DEFAULT, CP_GFX_HQD_VMID_DEFAULT,
    CP_GFX_HQD_VMID_VMID, CP_GFX_MQD_CONTROL_CACHE_POLICY, CP_GFX_MQD_CONTROL_DEFAULT,
    CP_GFX_MQD_CONTROL_PRIV_STATE, CP_GFX_MQD_CONTROL_VMID, CP_HQD_EOP_CONTROL_DEFAULT,
    CP_HQD_EOP_CONTROL_EOP_SIZE, CP_HQD_IB_CONTROL_DEFAULT, CP_HQD_IB_CONTROL_MIN_IB_AVAIL_SIZE,
    CP_HQD_PERSISTENT_STATE_DEFAULT, CP_HQD_PERSISTENT_STATE_PRELOAD_SIZE,
    CP_HQD_PQ_CONTROL_DEFAULT, CP_HQD_PQ_CONTROL_QUEUE_SIZE, CP_HQD_PQ_CONTROL_RPTR_BLOCK_SIZE,
    CP_HQD_PQ_CONTROL_TUNNEL_DISPATCH, CP_HQD_PQ_CONTROL_UNORD_DISPATCH,
    CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_EN, CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_HIT,
    CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_OFFSET, CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_SOURCE,
    CP_HQD_QUANTUM_QUANTUM_DURATION, CP_HQD_QUANTUM_QUANTUM_EN, CP_HQD_QUANTUM_QUANTUM_SCALE,
    CP_MQD_CONTROL_DEFAULT, CP_MQD_CONTROL_VMID, CP_RB_DOORBELL_CONTROL_DEFAULT,
    CP_RB_DOORBELL_CONTROL_DOORBELL_EN, CP_RB_DOORBELL_CONTROL_DOORBELL_OFFSET,
    GMQD_CP_GFX_HQD_ACTIVE, GMQD_CP_GFX_HQD_BASE, GMQD_CP_GFX_HQD_BASE_HI, GMQD_CP_GFX_HQD_CNTL,
    GMQD_CP_GFX_HQD_QUANTUM, GMQD_CP_GFX_HQD_QUEUE_PRIORITY, GMQD_CP_GFX_HQD_RPTR,
    GMQD_CP_GFX_HQD_RPTR_ADDR, GMQD_CP_GFX_HQD_RPTR_ADDR_HI, GMQD_CP_GFX_HQD_VMID,
    GMQD_CP_GFX_HQD_WPTR, GMQD_CP_GFX_HQD_WPTR_HI, GMQD_CP_GFX_MQD_CONTROL, GMQD_CP_MQD_BASE_ADDR,
    GMQD_CP_MQD_BASE_ADDR_HI, GMQD_CP_RB_DOORBELL_CONTROL, GMQD_CP_RB_WPTR_POLL_ADDR_HI,
    GMQD_CP_RB_WPTR_POLL_ADDR_LO, GMQD_FENCE_ADDRESS_HI, GMQD_FENCE_ADDRESS_LO,
    GMQD_FW_WORK_AREA_BASE_HI, GMQD_FW_WORK_AREA_BASE_LO, GMQD_SHADOW_BASE_HI, GMQD_SHADOW_BASE_LO,
    VGT_DRAW_INITIATOR_USE_OPAQUE,
};
use super::gmc::v12_0::GmcConfig;
use super::mem::{BLOCK_SIZE, BlockAllocator, PAGE_SIZE, Page, PageCarver, VramAt, VramBlock};
pub use super::mes::v12_0::QueueKind;
use super::mes::v12_0::{AddGfxQueueParams, Court, MesContext};
use super::nbif::v6_3_1::Hdp;
use super::nbif::v6_3_1_regs::{
    AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_END, AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START,
    AMDGPU_NAVI10_DOORBELL_USERQUEUE_END, AMDGPU_NAVI10_DOORBELL_USERQUEUE_START,
};
use super::platform::{FenceWord, Platform, ring_doorbell};
use super::pm4_defs::{
    BOTTOM_OF_PIPE_TS, CACHE_FLUSH_AND_INV_TS_EVENT, CS_DONE, CS_PARTIAL_FLUSH, PACKET_TYPE3,
    PACKET3_ACQUIRE_MEM, PACKET3_DMA_DATA, PACKET3_DMA_DATA_CMD_RAW_WAIT, PACKET3_DMA_DATA_CP_SYNC,
    PACKET3_DMA_DATA_DST_SEL_SHIFT, PACKET3_DMA_DATA_SRC_SEL_SHIFT, PACKET3_DRAW_INDEX_2,
    PACKET3_DRAW_INDEX_AUTO, PACKET3_DRAW_INDEX_INDIRECT_MULTI, PACKET3_DRAW_INDIRECT_MULTI,
    PACKET3_EVENT_WRITE, PACKET3_EVENT_WRITE__EVENT_INDEX__CS_PARTIAL_FLUSH,
    PACKET3_INDIRECT_BUFFER, PACKET3_LOAD_CONTEXT_REG_INDEX, PACKET3_NOP, PACKET3_NUM_INSTANCES,
    PACKET3_RELEASE_MEM, PACKET3_RELEASE_MEM_GCR_GL2_INV, PACKET3_RELEASE_MEM_GCR_GL2_WB,
    PACKET3_RELEASE_MEM_GCR_GLV_INV, PACKET3_RELEASE_MEM_GCR_SEQ, PACKET3_WAIT_REG_MEM,
    PACKET3_WRITE_DATA, PACKET3_WRITE_DATA__DST_SEL__MEMORY, PACKET3_WRITE_DATA__DST_SEL__TC_L2,
    WR_CONFIRM,
};
use super::pm4_fields::{
    MEC_ACQUIRE_MEM_COHER_SIZE_HI, MEC_INDIRECT_BUFFER_IB_SIZE, MEC_INDIRECT_BUFFER_INHERIT_VMID,
    MEC_INDIRECT_BUFFER_VALID, PFP_ACQUIRE_MEM_PWS_COUNTER_SEL,
    PFP_ACQUIRE_MEM_PWS_COUNTER_SEL_CS_SELECT, PFP_ACQUIRE_MEM_PWS_COUNTER_SEL_TS_SELECT,
    PFP_ACQUIRE_MEM_PWS_ENA, PFP_ACQUIRE_MEM_PWS_ENA2, PFP_ACQUIRE_MEM_PWS_STAGE_SEL,
    PFP_ACQUIRE_MEM_PWS_STAGE_SEL_CP_ME, PFP_ACQUIRE_MEM_PWS_STAGE_SEL_CP_PFP,
    PFP_DRAW_INDIRECT_MULTI_COUNT_INDIRECT_ENABLE, PFP_DRAW_INDIRECT_MULTI_DRAW_INDEX_ENABLE,
    PFP_DRAW_INDIRECT_MULTI_DRAW_INDEX_LOC, PFP_EVENT_WRITE_EVENT_INDEX,
    PFP_INDIRECT_BUFFER_IB_SIZE, PFP_INDIRECT_BUFFER_INHERIT_VMID, PFP_RELEASE_MEM_DATA_SEL,
    PFP_RELEASE_MEM_DATA_SEL_SEND_64_BIT_DATA, PFP_RELEASE_MEM_DATA_SEL_SEND_GPU_CLOCK_COUNTER,
    PFP_RELEASE_MEM_DST_SEL, PFP_RELEASE_MEM_DST_SEL_MEMORY_CONTROLLER,
    PFP_RELEASE_MEM_EVENT_INDEX, PFP_RELEASE_MEM_EVENT_INDEX_END_OF_PIPE,
    PFP_RELEASE_MEM_EVENT_INDEX_SHADER_DONE, PFP_RELEASE_MEM_EVENT_TYPE, PFP_RELEASE_MEM_GLK_INV,
    PFP_RELEASE_MEM_INT_SEL, PFP_RELEASE_MEM_INT_SEL_SEND_DATA_AND_WRITE_CONFIRM,
    PFP_RELEASE_MEM_INT_SEL_SEND_INTERRUPT_AFTER_WRITE_CONFIRM, PFP_RELEASE_MEM_PWS_ENABLE,
};
use super::pm4_gcr_defs::{
    GCR_CNTL_GL2_INV, GCR_CNTL_GL2_WB, GCR_CNTL_GLI_INV, GCR_CNTL_GLK_INV, GCR_CNTL_GLV_INV,
    GLI_ALL,
};
use super::vm::{AddressSpace, BusRun, Frame, MemType, PagePerms, validate_bus_runs};

/// Layout inside the queue's single 2 MiB VRAM block (driver-chosen, 4 KiB page aligned).
pub const GFX_RING_BYTES: u64 = 64 * 1024;
const OFF_RING: u64 = 0x0000_0000;
const OFF_RPTR: u64 = 0x0001_0000;
const OFF_WPTR: u64 = 0x0001_1000;
/// The queue's `FenceWord` is mapped here, and not the block.
const OFF_FENCE: u64 = 0x0001_2000;
// >= 484 bytes (`MQD_FWWORKAREA_SIZE`)
const OFF_CSA: u64 = 0x0001_3000;
const OFF_EOP: u64 = OFF_CSA;
// >= 73728 bytes (72 KiB, `MQD_SHADOW_BASE_SIZE`)
const OFF_SHADOW: u64 = 0x0002_0000;
const SHADOW_BYTES: u64 = 72 * 1024;

/// GFX user-queue doorbell slots reserved below `CP_RB_DOORBELL_RANGE`'s upper
/// bound (`0x8d..=0xff`, disjoint from MES aggregated doorbells at `0x200..`).
pub const MAX_GFX_QUEUE_SLOTS: u32 =
    AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_END - AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START + 1;
const _: () = assert!(
    AMDGPU_NAVI10_DOORBELL_USERQUEUE_START + MAX_GFX_QUEUE_SLOTS - 1
        <= AMDGPU_NAVI10_DOORBELL_USERQUEUE_END
);
const COMPUTE_EOP_BYTES: u32 = 2048;
const _: () = assert!(COMPUTE_EOP_BYTES as u64 <= PAGE_SIZE);

struct QueueRegion {
    offset: u64,
    end: u64,
    perms: PagePerms,
}

impl QueueRegion {
    const fn new(offset: u64, len: u64, perms: PagePerms) -> Self {
        Self {
            offset,
            end: offset + len,
            perms,
        }
    }
}

/// GPU permissions for each 4 KiB region of the queue's 2 MiB of addresses.
///
/// The ring and wptr are mapped without write permission so no indirect buffer
/// in the process's address space can rewrite upcoming ring words or tamper
/// with the write pointer. Unused pages stay unmapped.
const GFX_QUEUE_REGIONS: &[QueueRegion] = &[
    QueueRegion::new(OFF_RING, GFX_RING_BYTES, PagePerms::Rx),
    QueueRegion::new(OFF_RPTR, PAGE_SIZE, PagePerms::Rw),
    QueueRegion::new(OFF_WPTR, PAGE_SIZE, PagePerms::Ro),
    QueueRegion::new(OFF_FENCE, PAGE_SIZE, PagePerms::Rw),
    QueueRegion::new(OFF_CSA, PAGE_SIZE, PagePerms::Rw),
    QueueRegion::new(OFF_SHADOW, SHADOW_BYTES, PagePerms::Rw),
];

const COMPUTE_QUEUE_REGIONS: &[QueueRegion] = &[
    QueueRegion::new(OFF_RING, GFX_RING_BYTES, PagePerms::Rx),
    QueueRegion::new(OFF_RPTR, PAGE_SIZE, PagePerms::Rw),
    QueueRegion::new(OFF_WPTR, PAGE_SIZE, PagePerms::Ro),
    QueueRegion::new(OFF_FENCE, PAGE_SIZE, PagePerms::Rw),
    // The cp fetches this ring as instructions.
    QueueRegion::new(OFF_EOP, PAGE_SIZE, PagePerms::Rwx),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FenceSignal {
    Silent,
    Interrupt,
}

/// `RELEASE_MEM`'s event: the colour and depth caches flushed at end of pipe.
const EOP_FLUSH_EVENT: u32 = PFP_RELEASE_MEM_EVENT_INDEX.1.set(
    PFP_RELEASE_MEM_EVENT_TYPE
        .1
        .set(0, CACHE_FLUSH_AND_INV_TS_EVENT),
    PFP_RELEASE_MEM_EVENT_INDEX_END_OF_PIPE,
);

pub struct Pm4Builder<'a> {
    buf: &'a mut [u32],
    len: usize,
}

impl<'a> Pm4Builder<'a> {
    pub fn new(buf: &'a mut [u32]) -> Self {
        Self { buf, len: 0 }
    }

    pub fn dwords(&self) -> &[u32] {
        &self.buf[..self.len]
    }

    /// Encode a Type-3 PM4 header (`count` is body dwords minus 1).
    #[inline]
    pub const fn type3_header(opcode: u32, body_dwords: usize) -> u32 {
        (PACKET_TYPE3 << 30)
            | (((body_dwords as u32).saturating_sub(1) & 0x3fff) << 16)
            | ((opcode & 0xff) << 8)
    }

    /// Encode a Type-3 PM4 header with `SHADER_TYPE = 1` (`nvd.h: PACKET3_COMPUTE`),
    /// required for compute dispatch packets on a GFX queue.
    #[inline]
    pub const fn type3_compute_header(opcode: u32, body_dwords: usize) -> u32 {
        Self::type3_header(opcode, body_dwords) | (1 << 1)
    }

    /// Append a whole packet, or nothing if it does not fit.
    pub fn put(&mut self, words: &[u32]) -> Result<(), Error> {
        let end = self.len + words.len();
        let Some(room) = self.buf.get_mut(self.len..end) else {
            return Err(ErrorKind::InvalidArgument
                .at("pm4 builder length", self.len, words.len())
                .want(self.buf.len()));
        };
        room.copy_from_slice(words);
        self.len = end;
        Ok(())
    }

    pub fn push(&mut self, dw: u32) -> Result<(), Error> {
        if self.len >= self.buf.len() {
            return Err(ErrorKind::InvalidArgument
                .at("pm4 builder length", 0u8, self.len)
                .want(self.buf.len()));
        }
        self.buf[self.len] = dw;
        self.len += 1;
        Ok(())
    }

    pub fn write_data(&mut self, dst_va: u64, data: &[u32], via_l2: bool) -> Result<(), Error> {
        if data.is_empty() || (dst_va & 3) != 0 {
            return Err(ErrorKind::InvalidArgument.at(
                "write_data dwords to va",
                dst_va,
                data.len(),
            ));
        }
        let dst_sel = if via_l2 {
            PACKET3_WRITE_DATA__DST_SEL__TC_L2
        } else {
            PACKET3_WRITE_DATA__DST_SEL__MEMORY
        };
        let ctrl = ((dst_sel & 0xf) << 8) | WR_CONFIRM;
        let body = 3 + data.len();
        self.push(Self::type3_header(PACKET3_WRITE_DATA, body))?;
        self.push(ctrl)?;
        self.push((dst_va as u32) & 0xffff_fffc)?;
        self.push((dst_va >> 32) as u32)?;
        for &w in data {
            self.push(w)?;
        }
        Ok(())
    }

    /// Emit `PACKET3_DMA_DATA`: the CP copies `bytes` from `src` to `dst`
    /// through L2, or fills them with `src`'s low dword when `fill` is set.
    /// `sync` makes the CP wait for the transfer before later packets.
    pub fn dma_data(
        &mut self,
        dst: u64,
        src: u64,
        bytes: u32,
        fill: bool,
        sync: bool,
    ) -> Result<(), Error> {
        // Byte count is 26 bits (`nvd.h`: COMMAND [31:26] | BYTE_COUNT [25:0]).
        if bytes == 0 || bytes >= 1 << 26 || (fill && (bytes & 3 != 0 || dst & 3 != 0)) {
            return Err(ErrorKind::InvalidArgument.at("dma_data bytes to va", dst, bytes));
        }
        const L2: u32 = 3;
        const DATA: u32 = 2;
        let src_sel = if fill { DATA } else { L2 };
        let mut control =
            (L2 << PACKET3_DMA_DATA_DST_SEL_SHIFT) | (src_sel << PACKET3_DMA_DATA_SRC_SEL_SHIFT);
        if sync {
            control |= PACKET3_DMA_DATA_CP_SYNC;
        }
        self.push(Self::type3_header(PACKET3_DMA_DATA, 6))?;
        self.push(control)?;
        self.push(src as u32)?;
        self.push(if fill { 0 } else { (src >> 32) as u32 })?;
        self.push(dst as u32)?;
        self.push((dst >> 32) as u32)?;
        self.push(bytes | PACKET3_DMA_DATA_CMD_RAW_WAIT)
    }

    pub fn event_write(&mut self, event_type: u32, event_index: u32) -> Result<(), Error> {
        let ev = (event_type & 0x3f) | PFP_EVENT_WRITE_EVENT_INDEX.1.set(0, event_index);
        self.push(Self::type3_header(PACKET3_EVENT_WRITE, 1))?;
        self.push(ev)
    }

    pub fn event_write_addr(
        &mut self,
        event_type: u32,
        event_index: u32,
        va: u64,
    ) -> Result<(), Error> {
        let ev = (event_type & 0x3f) | PFP_EVENT_WRITE_EVENT_INDEX.1.set(0, event_index);
        self.push(Self::type3_header(PACKET3_EVENT_WRITE, 3))?;
        self.push(ev)?;
        self.push(va as u32)?;
        self.push((va >> 32) as u32)
    }

    pub fn write_timestamp(&mut self, dst_va: u64) -> Result<(), Error> {
        if (dst_va & 7) != 0 {
            return Err(ErrorKind::InvalidArgument.at("write_timestamp va", dst_va, 8u8));
        }
        let event = PFP_RELEASE_MEM_EVENT_TYPE.1.set(0, BOTTOM_OF_PIPE_TS)
            | PFP_RELEASE_MEM_EVENT_INDEX
                .1
                .set(0, PFP_RELEASE_MEM_EVENT_INDEX_END_OF_PIPE);
        let data = PFP_RELEASE_MEM_DST_SEL
            .1
            .set(0, PFP_RELEASE_MEM_DST_SEL_MEMORY_CONTROLLER)
            | PFP_RELEASE_MEM_INT_SEL
                .1
                .set(0, PFP_RELEASE_MEM_INT_SEL_SEND_DATA_AND_WRITE_CONFIRM)
            | PFP_RELEASE_MEM_DATA_SEL
                .1
                .set(0, PFP_RELEASE_MEM_DATA_SEL_SEND_GPU_CLOCK_COUNTER);
        self.put(&[
            Self::type3_header(PACKET3_RELEASE_MEM, 7),
            event,
            data,
            dst_va as u32,
            (dst_va >> 32) as u32,
            0,
            0,
            0,
        ])
    }

    /// The caches a compute unit reads through ahead of the l2, where
    /// shaders meet (`ac_barrier.c`).
    pub const LANE_CACHES: u32 = {
        let gcr = GCR_CNTL_GLK_INV.set(0, 1);
        GCR_CNTL_GLV_INV.set(gcr, 1)
    };

    pub const L2_OUT: u32 = GCR_CNTL_GL2_WB.set(0, 1);

    pub const L2_THROUGH: u32 = GCR_CNTL_GL2_INV.set(Self::L2_OUT, 1);

    pub const EVERY_CACHE: u32 =
        GCR_CNTL_GLI_INV.set(Self::LANE_CACHES | Self::L2_THROUGH, GLI_ALL);

    fn pws_release(&mut self, event: u32) -> Result<(), Error> {
        let dw1 = PFP_RELEASE_MEM_PWS_ENABLE.1.set(event, 1);
        self.put(&[
            Self::type3_header(PACKET3_RELEASE_MEM, 7),
            dw1,
            0,
            0,
            0,
            0,
            0,
            0,
        ])
    }

    fn pws_acquire(&mut self, stage: u32, counter: u32, gcr: u32) -> Result<(), Error> {
        let mut dw1 = PFP_ACQUIRE_MEM_PWS_STAGE_SEL.1.set(0, stage);
        dw1 = PFP_ACQUIRE_MEM_PWS_COUNTER_SEL.1.set(dw1, counter);
        dw1 = PFP_ACQUIRE_MEM_PWS_ENA2.1.set(dw1, 1);
        let dw6 = PFP_ACQUIRE_MEM_PWS_ENA.1.set(0, 1);
        self.put(&[
            Self::type3_header(PACKET3_ACQUIRE_MEM, 7),
            dw1,
            0xffff_ffff,
            0x01ff_ffff,
            0,
            0,
            dw6,
            gcr,
        ])
    }

    /// Marks prior compute waves for PWS tracking (`RELEASE_MEM` with
    /// `CS_DONE` and `PWS_ENABLE`). Non-blocking: upcoming shader register
    /// writes can be processed before `compute_acquire` waits on `CS_SELECT`.
    pub fn compute_release(&mut self) -> Result<(), Error> {
        let mut event = PFP_RELEASE_MEM_EVENT_TYPE.1.set(0, CS_DONE);
        event = PFP_RELEASE_MEM_EVENT_INDEX
            .1
            .set(event, PFP_RELEASE_MEM_EVENT_INDEX_SHADER_DONE);
        self.pws_release(event)
    }

    /// Waits in the micro-engine (`CP_ME`, without stalling the prefetch
    /// parser) for the last `compute_release` on `CS_SELECT`, then drops the
    /// vector and scalar L0 caches if `invalidate_l0` is set. On GFX12,
    /// `RELEASE_MEM(CS_DONE)` ignores GCR bits, so the L0 invalidation rides
    /// on this `ACQUIRE_MEM` instead.
    pub fn compute_acquire(&mut self, invalidate_l0: bool) -> Result<(), Error> {
        let gcr = if invalidate_l0 { Self::LANE_CACHES } else { 0 };
        self.pws_acquire(
            PFP_ACQUIRE_MEM_PWS_STAGE_SEL_CP_ME,
            PFP_ACQUIRE_MEM_PWS_COUNTER_SEL_CS_SELECT,
            gcr,
        )
    }

    /// Waits for prior compute waves via PWS `CS_DONE` in the micro-engine,
    /// then drops the L0 caches (`GLK_INV | GLV_INV`). The L2 is kept: the
    /// CP's DMA, the one writer past it, keeps it in step itself (`cp_dma`).
    pub fn compute_barrier(&mut self) -> Result<(), Error> {
        self.compute_release()?;
        self.compute_acquire(true)
    }

    pub fn mec_barrier(&mut self, gcr_cntl: u32) -> Result<(), Error> {
        self.event_write(
            CS_PARTIAL_FLUSH,
            PACKET3_EVENT_WRITE__EVENT_INDEX__CS_PARTIAL_FLUSH,
        )?;
        if gcr_cntl != 0 {
            self.put(&acquire_mem_gcr_for(QueueKind::Compute, gcr_cntl))?;
        }
        Ok(())
    }

    /// The cp's dma reads and writes at system scope, past the l2
    /// (`cp_sdma_ge_use_system_memory_scope`): the l2 is written back before
    /// `copies` and dropped after. Only the last copy is waited for.
    pub fn cp_dma(&mut self, copies: impl IntoIterator<Item = DmaCopy>) -> Result<(), Error> {
        self.cp_dma_for(QueueKind::Graphics, copies)
    }

    pub fn cp_dma_for(
        &mut self,
        kind: QueueKind,
        copies: impl IntoIterator<Item = DmaCopy>,
    ) -> Result<(), Error> {
        self.put(&acquire_mem_gcr_for(kind, Self::L2_OUT))?;
        let mut copies = copies.into_iter().flat_map(DmaCopy::pieces).peekable();
        while let Some(c) = copies.next() {
            // A compute queue always syncs, and the bit is reserved there.
            let sync = kind == QueueKind::Graphics && copies.peek().is_none();
            self.dma_data(c.dst, c.src, c.bytes as u32, c.fill, sync)?;
        }
        self.put(&acquire_mem_gcr_for(kind, Self::L2_THROUGH))
    }

    /// Emit a full GFX12 graphics + compute barrier using PWS
    /// (`ac_emit_cp_release_mem_pws` + `ac_emit_cp_acquire_mem_pws` for GFX12):
    /// drain compute waves, flush and invalidate CB/DB and L2/L0/K$ at EOP via
    /// `CACHE_FLUSH_AND_INV_TS_EVENT`, then stall PFP until the event finishes.
    pub fn graphics_barrier(&mut self) -> Result<(), Error> {
        self.event_write(
            CS_PARTIAL_FLUSH,
            PACKET3_EVENT_WRITE__EVENT_INDEX__CS_PARTIAL_FLUSH,
        )?;
        let mut event = EOP_FLUSH_EVENT
            | PACKET3_RELEASE_MEM_GCR_GLV_INV
            | PACKET3_RELEASE_MEM_GCR_GL2_INV
            | PACKET3_RELEASE_MEM_GCR_GL2_WB
            | PACKET3_RELEASE_MEM_GCR_SEQ;
        event = PFP_RELEASE_MEM_GLK_INV.1.set(event, 1);
        self.pws_release(event)?;
        self.pws_acquire(
            PFP_ACQUIRE_MEM_PWS_STAGE_SEL_CP_PFP,
            PFP_ACQUIRE_MEM_PWS_COUNTER_SEL_TS_SELECT,
            0,
        )
    }

    pub fn num_instances(&mut self, count: u32) -> Result<(), Error> {
        self.push(Self::type3_header(PACKET3_NUM_INSTANCES, 1))?;
        self.push(count)
    }

    pub fn draw_index_auto(&mut self, vertex_count: u32) -> Result<(), Error> {
        self.push(Self::type3_header(PACKET3_DRAW_INDEX_AUTO, 2))?;
        self.push(vertex_count)?;
        self.push(DI_SRC_SEL_AUTO_INDEX)
    }

    pub fn draw_index_auto_opaque(&mut self) -> Result<(), Error> {
        self.push(Self::type3_header(PACKET3_DRAW_INDEX_AUTO, 2))?;
        self.push(0)?;
        self.push(DI_SRC_SEL_AUTO_INDEX | VGT_DRAW_INITIATOR_USE_OPAQUE.mask())
    }

    pub fn load_context_reg_index(
        &mut self,
        reg_dwords: u32,
        count: u32,
        va: u64,
    ) -> Result<(), Error> {
        self.push(Self::type3_header(PACKET3_LOAD_CONTEXT_REG_INDEX, 4))?;
        self.push(va as u32)?;
        self.push((va >> 32) as u32)?;
        self.push(reg_dwords)?;
        self.push(count)
    }

    /// Up to `count` draws whose arguments the card reads from memory,
    /// `stride` bytes apart from the base `SET_BASE` named; when `count_va`
    /// is given, the card reads the draw count from that address and caps it
    /// at `count`. Writes each draw's first vertex and first instance to the
    /// shader registers named, as dwords past the first shader register; 0
    /// for the instance names none.
    pub fn draw_indirect_multi(
        &mut self,
        indexed: bool,
        regs: (u32, u32),
        draw_index: Option<u32>,
        count: u32,
        stride: u32,
        count_va: Option<u64>,
    ) -> Result<(), Error> {
        let (op, from) = if indexed {
            (PACKET3_DRAW_INDEX_INDIRECT_MULTI, DI_SRC_SEL_DMA)
        } else {
            (PACKET3_DRAW_INDIRECT_MULTI, DI_SRC_SEL_AUTO_INDEX)
        };
        let mut flags = PFP_DRAW_INDIRECT_MULTI_COUNT_INDIRECT_ENABLE
            .1
            .set(0, count_va.is_some() as u32);
        if let Some(reg) = draw_index {
            flags = PFP_DRAW_INDIRECT_MULTI_DRAW_INDEX_ENABLE.1.set(flags, 1);
            flags = PFP_DRAW_INDIRECT_MULTI_DRAW_INDEX_LOC.1.set(flags, reg);
        }
        let addr = count_va.unwrap_or(0);
        self.push(Self::type3_header(op, 9))?;
        let body = [
            0,
            regs.0,
            regs.1,
            flags,
            count,
            addr as u32,
            (addr >> 32) as u32,
            stride,
            from,
        ];
        body.into_iter().try_for_each(|word| self.push(word))
    }

    pub fn draw_index_2(
        &mut self,
        max_index_count: u32,
        index_va: u64,
        index_count: u32,
    ) -> Result<(), Error> {
        self.push(Self::type3_header(PACKET3_DRAW_INDEX_2, 5))?;
        self.push(max_index_count)?;
        self.push(index_va as u32)?;
        self.push((index_va >> 32) as u32)?;
        self.push(index_count)?;
        self.push(DI_SRC_SEL_DMA)
    }

    pub fn wait_mem_geq(&mut self, addr_va: u64, reference: u32, mask: u32) -> Result<(), Error> {
        if (addr_va & 3) != 0 {
            return Err(ErrorKind::InvalidArgument.at(
                "4-byte aligned wait va",
                addr_va,
                addr_va & 3,
            ));
        }
        // function = 5 (GEQ), mem_space = 1 (memory), operation = 0 (wait)
        let ctrl = 5u32 | (1u32 << 4);
        self.push(Self::type3_header(PACKET3_WAIT_REG_MEM, 6))?;
        self.push(ctrl)?;
        self.push((addr_va as u32) & 0xffff_fffc)?;
        self.push((addr_va >> 32) as u32)?;
        self.push(reference)?;
        self.push(mask)?;
        self.push(10)?;
        Ok(())
    }
}

#[derive(Debug)]
pub struct Active;

/// In the tables, not yet run: the table its block is mapped through.
#[derive(Debug)]
pub struct Laid {
    ptb: Page,
}

#[derive(Debug)]
pub struct Removed;

#[derive(Debug)]
pub struct GfxQueue<S = Active> {
    pub kind: QueueKind,
    pub mem_block: VramBlock,
    pub fence: FenceWord,
    pub base_va: u64,
    pub mqd: Page,
    pub gang_ctx: Page,
    /// The doorbell slot it was made on, below `MAX_GFX_QUEUE_SLOTS`.
    pub slot: u8,
    hdp: Hdp,
    state: S,
}
const _: () = assert!(MAX_GFX_QUEUE_SLOTS <= 1 << u8::BITS);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaCopy {
    pub dst: u64,
    pub src: u64,
    pub bytes: u64,
    pub fill: bool,
}

impl DmaCopy {
    /// What one packet's 26 bits of byte count hold, in whole dwords.
    const MOST: u64 = (1 << 26) - 4;

    fn pieces(self) -> impl Iterator<Item = Self> {
        let starts = (0..self.bytes).step_by(Self::MOST as usize);
        starts.map(move |done| Self {
            dst: self.dst + done,
            src: if self.fill { self.src } else { self.src + done },
            bytes: (self.bytes - done).min(Self::MOST),
            fill: self.fill,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndirectBuffer {
    pub va: u64,
    pub dwords: u32,
}

/// Without these the card fetches the buffer in vmid 0 and faults (AMD's
/// gfx12 pm4 table).
const fn ib_control_flags(kind: QueueKind) -> u32 {
    match kind {
        QueueKind::Graphics => PFP_INDIRECT_BUFFER_INHERIT_VMID.1.mask(),
        QueueKind::Compute => {
            MEC_INDIRECT_BUFFER_VALID.1.mask() | MEC_INDIRECT_BUFFER_INHERIT_VMID.1.mask()
        }
    }
}

/// `PACKET3_INDIRECT_BUFFER`, running `dwords` of packets at `va` in the
/// queue's own vmid.
const fn indirect_buffer(kind: QueueKind, va: u64, dwords: u32) -> [u32; 4] {
    let size_field = match kind {
        QueueKind::Graphics => PFP_INDIRECT_BUFFER_IB_SIZE.1,
        QueueKind::Compute => MEC_INDIRECT_BUFFER_IB_SIZE.1,
    };
    [
        Pm4Builder::type3_header(PACKET3_INDIRECT_BUFFER, 3),
        va as u32,
        (va >> 32) as u32,
        size_field.set(0, dwords) | ib_control_flags(kind),
    ]
}

/// `PACKET3_RELEASE_MEM` writing the 64-bit `value` to `fence_va`, which is
/// 8-byte aligned (its low three bits are dropped). Once the
/// color and depth caches are flushed into it, what the work stored is
/// written back from the l2 before the word lands, as amdgpu's fence does
/// (`gfx_v12_0_ring_emit_fence`), so the cpu and the display read it from
/// vram.
pub const fn release_mem_fence64(fence_va: u64, value: u64, signal: FenceSignal) -> [u32; 8] {
    let int_sel = match signal {
        FenceSignal::Silent => 0,
        FenceSignal::Interrupt => PFP_RELEASE_MEM_INT_SEL_SEND_INTERRUPT_AFTER_WRITE_CONFIRM,
    };
    let data = PFP_RELEASE_MEM_DST_SEL
        .1
        .set(0, PFP_RELEASE_MEM_DST_SEL_MEMORY_CONTROLLER)
        | PFP_RELEASE_MEM_INT_SEL.1.set(0, int_sel)
        | PFP_RELEASE_MEM_DATA_SEL
            .1
            .set(0, PFP_RELEASE_MEM_DATA_SEL_SEND_64_BIT_DATA);
    [
        Pm4Builder::type3_header(PACKET3_RELEASE_MEM, 7),
        EOP_FLUSH_EVENT | PACKET3_RELEASE_MEM_GCR_GL2_WB | PACKET3_RELEASE_MEM_GCR_SEQ,
        data,
        (fence_va as u32) & 0xffff_fff8,
        (fence_va >> 32) as u32,
        value as u32,
        (value >> 32) as u32,
        0,
    ]
}

/// GFX12 `PACKET3_ACQUIRE_MEM` executing cache flush/invalidate bits
/// `gcr_cntl` over the full address space (`ac_emit_cp_acquire_mem`). On a
/// graphics queue the prefetch parser runs it, and fetches nothing past it
/// until they are done.
const fn acquire_mem_gcr_for(kind: QueueKind, gcr_cntl: u32) -> [u32; 8] {
    let coher_size_hi = match kind {
        QueueKind::Graphics => 0x00ff_ffff,
        QueueKind::Compute => MEC_ACQUIRE_MEM_COHER_SIZE_HI.1.mask(),
    };
    [
        Pm4Builder::type3_header(PACKET3_ACQUIRE_MEM, 7),
        0,
        // CP_COHER_SIZE
        0xffff_ffff,
        // CP_COHER_SIZE_HI
        coher_size_hi,
        // CP_COHER_BASE
        0,
        // CP_COHER_BASE_HI
        0,
        // POLL_INTERVAL
        0x0000_000a,
        gcr_cntl,
    ]
}

/// One unit of the ring, packets of 4, 4 and 8 dwords: see `UNIT_DWORDS`.
const fn unit(a: [u32; 4], b: [u32; 4], c: [u32; 8]) -> [u32; UNIT_DWORDS as usize] {
    let mut u = [0; UNIT_DWORDS as usize];
    let mut i = 0;
    while i < 4 {
        u[i] = a[i];
        u[4 + i] = b[i];
        i += 1;
    }
    let mut i = 0;
    while i < 8 {
        u[8 + i] = c[i];
        i += 1;
    }
    u
}

/// How long a queue's fence may stand still with work behind it before the
/// queue is judged hung: amdgpu's default for every queue
/// (`amdgpu_device_get_job_timeout_settings`, amdgpu_device.c:3581-3583).
pub const HANG_MS: u32 = 2000;

/// The first observation starts the clock. Time before it does not count.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stood<K = ()>(Option<(K, u32)>);

impl<K: Copy + PartialEq> Stood<K> {
    pub(crate) const UNSEEN: Self = Self(None);

    pub(crate) fn watched(&mut self, at: K, elapsed_ms: u32) -> u32 {
        let ms = match self.0 {
            Some((was, ms)) if was == at => ms.saturating_add(elapsed_ms),
            _ => 0,
        };
        self.0 = Some((at, ms));
        ms
    }

    pub(crate) fn ms(&self) -> Option<u32> {
        self.0.map(|(_, ms)| ms)
    }

    pub(crate) fn at(&self) -> Option<K> {
        self.0.map(|(at, _)| at)
    }
}

/// Fixed ring unit size in dwords: `[IB|NOP4, IB|NOP4, RELEASE_MEM|ACQUIRE_MEM|NOP8]`.
/// A submission is a unit of two `NOP4`s and the `ACQUIRE_MEM` that drops the
/// caches, then units of its buffers, the last ending in the fence.
///
/// `UNIT_DWORDS` divides `GFX_RING_BYTES / 4`, so every packet boundary of any
/// old lap (`0, 4, 8 mod 16`) is a packet boundary of every new lap and holds
/// only a core-chosen Type-3 header (`INDIRECT_BUFFER` with `INHERIT_VMID`,
/// `RELEASE_MEM`, `ACQUIRE_MEM`, or a `NOP` of the same length). Caller-chosen words (`va`,
/// `dwords`) only ever occupy body offsets `1..3` and `5..7 mod 16`, and even
/// a padded 4-dword `NOP` keeps `INHERIT_VMID` set in its 4th word so a torn
/// overwrite can never drop it. A process forging its own fence word and
/// wrapping the ring can therefore only skip or replay its own indirect
/// buffers in its own VMID.
const UNIT_DWORDS: u64 = 16;
pub(crate) const RING_UNITS: u64 = GFX_RING_BYTES / 4 / UNIT_DWORDS;
/// The units that may stand unread, and so the most a submission may take:
/// all the ring's but one, which keeps a full ring apart from an empty one.
const MAX_UNITS: usize = RING_UNITS as usize - 1;
/// The indirect buffers one submission may carry: two to a unit, after the
/// preamble's.
pub const MAX_IBS: usize = (MAX_UNITS - 1) * 2;
pub const MAX_IB_DWORDS: u32 =
    PFP_INDIRECT_BUFFER_IB_SIZE.1.mask() >> PFP_INDIRECT_BUFFER_IB_SIZE.1.shift();
const _: () = assert!((GFX_RING_BYTES / 4).is_multiple_of(UNIT_DWORDS));

const fn nop4(kind: QueueKind) -> [u32; 4] {
    [
        Pm4Builder::type3_header(PACKET3_NOP, 3),
        0,
        0,
        ib_control_flags(kind),
    ]
}
const NOP8: [u32; 8] = [
    Pm4Builder::type3_header(PACKET3_NOP, 7),
    0,
    0,
    0,
    0,
    0,
    0,
    0,
];

/// Core-owned queue submission state: writes top-level `INDIRECT_BUFFER`
/// packets (always with `INHERIT_VMID` set) and a trailing fence write onto
/// the ring, advances the write pointer, flushes HDP and rings the doorbell.
pub struct Ring {
    queue: GfxQueue,
    /// The units written since the queue was made. A submission's sequence
    /// number is this as it ends, so the fence word is how far the cp has
    /// read.
    units: u64,
    /// The fence value the last watch found with work behind it, and how
    /// long it has stood there.
    still: Stood<u64>,
    hung: bool,
}

impl Ring {
    pub const fn new(queue: GfxQueue) -> Self {
        Self {
            queue,
            units: 0,
            still: Stood::UNSEEN,
            hung: false,
        }
    }

    pub const fn queue(&self) -> &GfxQueue {
        &self.queue
    }

    /// The queue, to be ended. Work still outstanding is killed with it, and
    /// so judged hung.
    pub fn into_queue(mut self) -> GfxQueue {
        if self.completed() < self.units {
            self.condemn();
        }
        self.queue
    }

    pub const fn submitted(&self) -> u64 {
        self.units
    }

    pub fn stood_ms(&self) -> Option<u32> {
        self.still.ms()
    }

    /// The highest sequence number written to this queue's fence word.
    ///
    /// A process's own indirect buffers can write this word, so it speaks only
    /// for its own process's work.
    pub fn completed(&self) -> u64 {
        self.queue.fence.read()
    }

    pub fn busy(&self) -> bool {
        self.completed() < self.units
    }

    /// Note that `elapsed_ms` passed since the last watch: whether work is
    /// outstanding, or the error of a queue whose fence has stood still with
    /// work behind it for `HANG_MS`, not counting the time `behind` another.
    pub fn watch(&mut self, elapsed_ms: u32, behind: bool) -> Result<bool, Error> {
        self.sound()?;
        let done = self.completed().min(self.units);
        if done == self.units || behind {
            self.still = Stood::UNSEEN;
            return Ok(done < self.units);
        }
        let stood = self.still.watched(done, elapsed_ms);
        if stood >= HANG_MS {
            self.condemn();
            return Err(ErrorKind::QueueTimeout
                .at("queue fence standing ms", done, stood)
                .want(HANG_MS));
        }
        Ok(true)
    }

    /// Judge the queue hung: none of its work reads as done, and it is
    /// handed nothing more.
    pub(crate) fn condemn(&mut self) {
        self.hung = true;
        self.queue.fence.condemn();
    }

    fn sound(&self) -> Result<(), Error> {
        match self.hung {
            true => Err(ErrorKind::Lost.at("queue, which hung", self.queue.slot, 0u8)),
            false => Ok(()),
        }
    }

    pub(crate) fn submit<P: Platform>(
        &mut self,
        p: &P,
        ibs: &[IndirectBuffer],
    ) -> Result<u64, Error> {
        self.sound()?;
        if ibs.len() > MAX_IBS {
            return Err(ErrorKind::InvalidArgument
                .at("indirect buffers per submission", 0u8, ibs.len())
                .want(MAX_IBS));
        }
        for ib in ibs {
            if ib.va & 3 != 0 || ib.dwords == 0 || ib.dwords > MAX_IB_DWORDS {
                return Err(ErrorKind::InvalidArgument.at(
                    "indirect buffer dwords at va",
                    ib.va,
                    ib.dwords,
                ));
            }
        }

        // A process's indirect buffer can forge its own fence word ahead of
        // `self.units` or back to 0; `done` is clamped and the room saturates,
        // so ring accounting never underflows. Even if the fence is forged
        // and the ring wraps over packets the CP has not reached, fixed
        // 16-dword `[4, 4, 8]` units keep every resume point a core header.
        let done = self.completed().min(self.units);
        let free = (MAX_UNITS as u64).saturating_sub(self.units - done);
        // The preamble, then the buffers two to a unit, one unit at least:
        // at most `MAX_UNITS` by the bound above.
        let units = 1 + ibs.len().div_ceil(2).max(1) as u64;
        if units > free {
            return Err(ErrorKind::QueueFull
                .at("ring units free", self.units, free)
                .want(units));
        }
        let seq = self.units + units;
        // Waiters sleep on this word, so its landing raises the cp's
        // end-of-pipe interrupt.
        let fence = release_mem_fence64(self.queue.fence_va(), seq, FenceSignal::Interrupt);

        let kind = self.queue.kind;
        let pad4 = nop4(kind);
        let slot = |i: u64| {
            ibs.get(i as usize)
                .map_or(pad4, |ib| indirect_buffer(kind, ib.va, ib.dwords))
        };
        for u in 0..units {
            let words = match u.checked_sub(1) {
                // A submission begins with the caches the gpu reads memory
                // through dropped, so it reads what the cpu wrote since the
                // last: the hdp flush below takes that to vram, and no further.
                None => unit(
                    pad4,
                    pad4,
                    acquire_mem_gcr_for(kind, Pm4Builder::EVERY_CACHE),
                ),
                Some(k) => {
                    let end = if u + 1 == units { fence } else { NOP8 };
                    unit(slot(k * 2), slot(k * 2 + 1), end)
                }
            };
            // A unit never straddles the ring's end, since it divides the
            // ring; and the ring divides what a pointer wraps at.
            let at = (self.units + u).wrapping_mul(UNIT_DWORDS);
            p.vram_write_dwords(self.queue.ring_dword(at), &words);
        }

        // The write pointer in memory is where the scheduler resumes the
        // queue from: once it is written the submission stands, and nothing
        // after it can fail.
        let wptr = seq.wrapping_mul(UNIT_DWORDS);
        p.vram_write64(self.queue.wptr_vram(), wptr);
        self.units = seq;
        self.queue.hdp.flush(p);
        ring_doorbell(p, self.queue.doorbell_dword(), wptr);
        Ok(seq)
    }
}

pub struct QueueSpec {
    pub kind: QueueKind,
    pub slot: u32,
    pub fence: FenceWord,
}

impl GfxQueue<Laid> {
    pub(crate) fn lay_out<P: Platform>(
        p: &P,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        hdp: Hdp,
        space: &mut AddressSpace,
        spec: QueueSpec,
    ) -> Result<Self, Error> {
        if spec.slot >= MAX_GFX_QUEUE_SLOTS {
            return Err(ErrorKind::QueueFull
                .at("user queue doorbell slot", 0u8, spec.slot)
                .want(MAX_GFX_QUEUE_SLOTS));
        }
        validate_bus_runs(&[BusRun::new(spec.fence.page().device_addr, 1)])?;
        let mem_block = vram.alloc_block()?;
        let base_va = match space.reserve_va(1) {
            Ok(va) => va,
            Err(e) => {
                vram.free_block(mem_block);
                return Err(e);
            }
        };
        let pages = space
            .ensure_tables(p, vram, carver, hdp, base_va, 1)
            .and_then(|()| carver.alloc_pages(vram));
        let [mqd, gang_ctx, ptb] = match pages {
            Ok(pages) => pages,
            Err(e) => {
                space.release_va(base_va, 1);
                vram.free_block(mem_block);
                return Err(e);
            }
        };
        Ok(Self {
            kind: spec.kind,
            mem_block,
            fence: spec.fence,
            base_va,
            mqd,
            gang_ctx,
            slot: spec.slot as u8,
            hdp,
            state: Laid { ptb },
        })
    }

    pub fn map<P: Platform>(
        &self,
        p: &P,
        gmc: &GmcConfig,
        space: &AddressSpace,
    ) -> Result<(), Error> {
        // Uncached (MTYPE_UC) 4 KiB PTEs so CPU-polled rptr/fence and GPU-polled
        // wptr stay coherent while ring and wptr stay read-only to the GPU.
        let frame = |at| match at {
            OFF_FENCE => Frame::Bus(self.fence.page().device_addr),
            _ => Frame::Vram(self.mem_block.offset() + at),
        };
        let regions = match self.kind {
            QueueKind::Graphics => GFX_QUEUE_REGIONS,
            QueueKind::Compute => COMPUTE_QUEUE_REGIONS,
        };
        let pages = (0..BLOCK_SIZE / PAGE_SIZE).map(|page| {
            let at = page * PAGE_SIZE;
            (regions.iter())
                .find(|r| (r.offset..r.end).contains(&at))
                .map(|r| (frame(at), r.perms))
        });
        space.map_table(p, self.base_va, self.state.ptb, MemType::Uc, pages)?;
        p.vram_zero(self.mem_block.at(0), 0x40000);
        p.vram_zero(self.mqd.at(0), PAGE_SIZE as usize);
        p.vram_zero(self.gang_ctx.at(0), PAGE_SIZE as usize);
        match self.kind {
            QueueKind::Graphics => init_gfx_mqd(p, gmc, self),
            QueueKind::Compute => init_compute_mqd(p, gmc, self),
        }
        self.hdp.flush(p);
        Ok(())
    }

    pub async fn register<P: Platform>(
        self,
        court: Court<'_, P>,
        gmc: &GmcConfig,
        mes: &mut MesContext,
        space: &mut AddressSpace,
    ) -> Result<GfxQueue, Error> {
        let q = GfxQueue {
            kind: self.kind,
            mem_block: self.mem_block,
            fence: self.fence,
            base_va: self.base_va,
            mqd: self.mqd,
            gang_ctx: self.gang_ctx,
            slot: self.slot,
            hdp: self.hdp,
            state: Active,
        };
        let params = AddGfxQueueParams {
            kind: q.kind,
            process_id: space.pasid.into(),
            page_table_base_addr: space.root_pd_addr(),
            process_context_mc: gmc.vram_to_mc(space.proc_ctx.offset()),
            gang_context_mc: gmc.vram_to_mc(q.gang_ctx.offset()),
            mqd_mc: gmc.vram_to_mc(q.mqd.offset()),
            wptr_mc: gmc.vram_to_mc(q.wptr_vram().offset()),
            doorbell_dword: q.doorbell_dword(),
            queue_size_dwords: (GFX_RING_BYTES / 4) as u32,
            vm_context_cntl: gmc.vm_cntx_cntl,
        };
        court.fences.note(self.slot.into(), &self.fence);
        mes.add_gfx_queue(court, gmc, &params).await?;
        space.note_queue_added();
        Ok(q)
    }
}

impl<S> GfxQueue<S> {
    #[inline]
    pub const fn doorbell_dword(&self) -> u32 {
        self.kind.doorbell_dword(self.slot as u32)
    }

    #[inline]
    pub const fn fence_va(&self) -> u64 {
        self.base_va + OFF_FENCE
    }
}

impl GfxQueue {
    #[inline]
    pub const fn ring_va(&self) -> u64 {
        self.base_va + OFF_RING
    }

    /// Dword `index` of the ring, which wraps at its end.
    #[inline]
    pub const fn ring_dword(&self, index: u64) -> VramAt {
        self.mem_block
            .at(OFF_RING + (index % (GFX_RING_BYTES / 4)) * 4)
    }

    #[inline]
    pub const fn wptr_va(&self) -> u64 {
        self.base_va + OFF_WPTR
    }

    #[inline]
    pub const fn wptr_vram(&self) -> VramAt {
        self.mem_block.at(OFF_WPTR)
    }

    pub async fn remove<P: Platform>(
        self,
        court: Court<'_, P>,
        gmc: &GmcConfig,
        mes: &mut MesContext,
        space: &mut AddressSpace,
    ) -> Result<GfxQueue<Removed>, Error> {
        let gang_mc = gmc.vram_to_mc(self.gang_ctx.offset());
        (mes.remove_queue(court, gmc, self.kind, self.slot.into(), gang_mc)).await?;
        court.fences.forget(self.slot.into());
        space.note_queue_removed();
        Ok(GfxQueue {
            kind: self.kind,
            mem_block: self.mem_block,
            fence: self.fence,
            base_va: self.base_va,
            mqd: self.mqd,
            gang_ctx: self.gang_ctx,
            slot: self.slot,
            hdp: self.hdp,
            state: Removed,
        })
    }
}

impl GfxQueue<Removed> {
    pub fn release(self, vram: &mut BlockAllocator, carver: &mut PageCarver) {
        for page in [self.gang_ctx, self.mqd] {
            carver.free_page(vram, page);
        }
        vram.free_block(self.mem_block);
    }
}

fn init_compute_mqd<P: Platform, S>(p: &P, gmc: &GmcConfig, q: &GfxQueue<S>) {
    let m = q.mqd;
    let mqd_mc = gmc.vram_to_mc(q.mqd.offset());
    let ring_va = q.base_va.saturating_add(OFF_RING) >> 8;
    let rptr_va = q.base_va.saturating_add(OFF_RPTR);
    let wptr_va = q.base_va.saturating_add(OFF_WPTR);
    let eop_va = q.base_va.saturating_add(OFF_EOP) >> 8;
    let fence_va = q.fence_va();

    let eop_cntl = CP_HQD_EOP_CONTROL_EOP_SIZE.set(
        CP_HQD_EOP_CONTROL_DEFAULT,
        (COMPUTE_EOP_BYTES / 4).trailing_zeros() - 1,
    );
    let mqd_cntl = CP_MQD_CONTROL_VMID.set(CP_MQD_CONTROL_DEFAULT, 0);

    let mut pq_cntl = CP_HQD_PQ_CONTROL_DEFAULT;
    pq_cntl =
        CP_HQD_PQ_CONTROL_QUEUE_SIZE.set(pq_cntl, (GFX_RING_BYTES as u32 / 4).trailing_zeros() - 1);
    pq_cntl =
        CP_HQD_PQ_CONTROL_RPTR_BLOCK_SIZE.set(pq_cntl, (PAGE_SIZE as u32 / 4).trailing_zeros() - 1);
    pq_cntl = CP_HQD_PQ_CONTROL_UNORD_DISPATCH.set(pq_cntl, 1);
    pq_cntl = CP_HQD_PQ_CONTROL_TUNNEL_DISPATCH.set(pq_cntl, 0);

    let mut db_cntl = 0u32;
    db_cntl = CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_OFFSET.set(db_cntl, q.doorbell_dword());
    db_cntl = CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_EN.set(db_cntl, 1);
    db_cntl = CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_SOURCE.set(db_cntl, 0);
    db_cntl = CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_HIT.set(db_cntl, 0);

    let persistent =
        CP_HQD_PERSISTENT_STATE_PRELOAD_SIZE.set(CP_HQD_PERSISTENT_STATE_DEFAULT, 0x55);
    let ib_cntl = CP_HQD_IB_CONTROL_MIN_IB_AVAIL_SIZE.set(CP_HQD_IB_CONTROL_DEFAULT, 3);
    let mut quantum = CP_HQD_QUANTUM_QUANTUM_EN.set(0, 1);
    quantum = CP_HQD_QUANTUM_QUANTUM_SCALE.set(quantum, 1);
    quantum = CP_HQD_QUANTUM_QUANTUM_DURATION.set(quantum, 1);

    p.vram_write32(m.at(CMQD_HEADER), 0xc031_0800);
    p.vram_write32(m.at(CMQD_COMPUTE_PIPELINESTAT_ENABLE), 1);
    p.vram_write32(m.at(CMQD_COMPUTE_STATIC_THREAD_MGMT_SE0), 0xffff_ffff);
    p.vram_write32(m.at(CMQD_COMPUTE_STATIC_THREAD_MGMT_SE1), 0xffff_ffff);
    p.vram_write32(m.at(CMQD_COMPUTE_STATIC_THREAD_MGMT_SE2), 0xffff_ffff);
    p.vram_write32(m.at(CMQD_COMPUTE_STATIC_THREAD_MGMT_SE3), 0xffff_ffff);
    p.vram_write32(m.at(CMQD_COMPUTE_MISC_RESERVED), 7);
    p.vram_write32(m.at(CMQD_CP_HQD_EOP_BASE_ADDR_LO), eop_va as u32);
    p.vram_write32(m.at(CMQD_CP_HQD_EOP_BASE_ADDR_HI), (eop_va >> 32) as u32);
    p.vram_write32(m.at(CMQD_CP_HQD_EOP_CONTROL), eop_cntl);
    p.vram_write32(
        m.at(CMQD_CP_MQD_BASE_ADDR_LO),
        (mqd_mc as u32) & 0xffff_fffc,
    );
    p.vram_write32(m.at(CMQD_CP_MQD_BASE_ADDR_HI), (mqd_mc >> 32) as u32);
    p.vram_write32(m.at(CMQD_CP_MQD_CONTROL), mqd_cntl);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_BASE_LO), ring_va as u32);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_BASE_HI), (ring_va >> 32) as u32);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_CONTROL), pq_cntl);
    p.vram_write32(
        m.at(CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_LO),
        (rptr_va as u32) & 0xffff_fffc,
    );
    p.vram_write32(
        m.at(CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_HI),
        ((rptr_va >> 32) as u32) & 0xffff,
    );
    p.vram_write32(
        m.at(CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_LO),
        (wptr_va as u32) & 0xffff_fffc,
    );
    p.vram_write32(
        m.at(CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_HI),
        ((wptr_va >> 32) as u32) & 0xffff,
    );
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_DOORBELL_CONTROL), db_cntl);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_RPTR), 0);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_WPTR_LO), 0);
    p.vram_write32(m.at(CMQD_CP_HQD_PQ_WPTR_HI), 0);
    p.vram_write32(m.at(CMQD_CP_HQD_VMID), 0);
    p.vram_write32(m.at(CMQD_CP_HQD_PERSISTENT_STATE), persistent);
    p.vram_write32(m.at(CMQD_CP_HQD_IB_CONTROL), ib_cntl);
    // `AMDGPU_GFX_PIPE_PRIO_NORMAL`, `AMDGPU_GFX_QUEUE_PRIORITY_MINIMUM`
    p.vram_write32(m.at(CMQD_CP_HQD_PIPE_PRIORITY), 1);
    p.vram_write32(m.at(CMQD_CP_HQD_QUEUE_PRIORITY), 0);
    p.vram_write32(m.at(CMQD_CP_HQD_QUANTUM), quantum);
    p.vram_write32(m.at(CMQD_CP_HQD_ACTIVE), 0);
    p.vram_write32(m.at(CMQD_FENCE_ADDRESS_LO), fence_va as u32);
    p.vram_write32(m.at(CMQD_FENCE_ADDRESS_HI), (fence_va >> 32) as u32);
}

fn init_gfx_mqd<P: Platform, S>(p: &P, gmc: &GmcConfig, q: &GfxQueue<S>) {
    let m = q.mqd;
    let mqd_mc = gmc.vram_to_mc(q.mqd.offset());
    let ring_va = q.base_va.saturating_add(OFF_RING) >> 8;
    let rptr_va = q.base_va.saturating_add(OFF_RPTR);
    let wptr_va = q.base_va.saturating_add(OFF_WPTR);
    let shadow_va = q.base_va.saturating_add(OFF_SHADOW);
    let csa_va = q.base_va.saturating_add(OFF_CSA);
    let fence_va = q.fence_va();

    let mut mqd_cntl = CP_GFX_MQD_CONTROL_DEFAULT;
    mqd_cntl = CP_GFX_MQD_CONTROL_VMID.set(mqd_cntl, 0);
    mqd_cntl = CP_GFX_MQD_CONTROL_PRIV_STATE.set(mqd_cntl, 1);
    mqd_cntl = CP_GFX_MQD_CONTROL_CACHE_POLICY.set(mqd_cntl, 0);

    let vmid = CP_GFX_HQD_VMID_VMID.set(CP_GFX_HQD_VMID_DEFAULT, 0);
    let prio = CP_GFX_HQD_QUEUE_PRIORITY_PRIORITY_LEVEL.set(CP_GFX_HQD_QUEUE_PRIORITY_DEFAULT, 0);
    let quantum = CP_GFX_HQD_QUANTUM_QUANTUM_EN.set(CP_GFX_HQD_QUANTUM_DEFAULT, 1);

    let rb_bufsz = (GFX_RING_BYTES as u32 / 4).trailing_zeros() - 1;
    let mut hqd_cntl = CP_GFX_HQD_CNTL_DEFAULT;
    hqd_cntl = CP_GFX_HQD_CNTL_RB_BUFSZ.set(hqd_cntl, rb_bufsz);
    hqd_cntl = CP_GFX_HQD_CNTL_RB_BLKSZ.set(hqd_cntl, rb_bufsz.saturating_sub(2));
    hqd_cntl = CP_GFX_HQD_CNTL_KMD_QUEUE.set(hqd_cntl, 0);
    hqd_cntl = CP_GFX_HQD_CNTL_RB_NON_PRIV.set(hqd_cntl, 1);

    let mut db_cntl = CP_RB_DOORBELL_CONTROL_DEFAULT;
    db_cntl = CP_RB_DOORBELL_CONTROL_DOORBELL_OFFSET.set(db_cntl, q.doorbell_dword());
    db_cntl = CP_RB_DOORBELL_CONTROL_DOORBELL_EN.set(db_cntl, 1);

    p.vram_write32(m.at(GMQD_SHADOW_BASE_LO), shadow_va as u32);
    p.vram_write32(m.at(GMQD_SHADOW_BASE_HI), (shadow_va >> 32) as u32);
    p.vram_write32(m.at(GMQD_FW_WORK_AREA_BASE_LO), csa_va as u32);
    p.vram_write32(m.at(GMQD_FW_WORK_AREA_BASE_HI), (csa_va >> 32) as u32);
    p.vram_write32(m.at(GMQD_CP_MQD_BASE_ADDR), (mqd_mc as u32) & 0xffff_fffc);
    p.vram_write32(m.at(GMQD_CP_MQD_BASE_ADDR_HI), (mqd_mc >> 32) as u32);
    p.vram_write32(m.at(GMQD_CP_GFX_MQD_CONTROL), mqd_cntl);
    p.vram_write32(m.at(GMQD_CP_GFX_HQD_VMID), vmid);
    p.vram_write32(m.at(GMQD_CP_GFX_HQD_QUEUE_PRIORITY), prio);
    p.vram_write32(m.at(GMQD_CP_GFX_HQD_QUANTUM), quantum);
    p.vram_write32(m.at(GMQD_CP_GFX_HQD_BASE), ring_va as u32);
    p.vram_write32(m.at(GMQD_CP_GFX_HQD_BASE_HI), (ring_va >> 32) as u32);
    p.vram_write32(
        m.at(GMQD_CP_GFX_HQD_RPTR_ADDR),
        (rptr_va as u32) & 0xffff_fffc,
    );
    p.vram_write32(
        m.at(GMQD_CP_GFX_HQD_RPTR_ADDR_HI),
        ((rptr_va >> 32) as u32) & 0xffff,
    );
    p.vram_write32(
        m.at(GMQD_CP_RB_WPTR_POLL_ADDR_LO),
        (wptr_va as u32) & 0xffff_fffc,
    );
    p.vram_write32(
        m.at(GMQD_CP_RB_WPTR_POLL_ADDR_HI),
        ((wptr_va >> 32) as u32) & 0xffff,
    );
    p.vram_write32(m.at(GMQD_CP_GFX_HQD_CNTL), hqd_cntl);
    p.vram_write32(m.at(GMQD_CP_RB_DOORBELL_CONTROL), db_cntl);
    p.vram_write32(m.at(GMQD_CP_GFX_HQD_RPTR), CP_GFX_HQD_RPTR_DEFAULT);
    p.vram_write32(m.at(GMQD_CP_GFX_HQD_WPTR), 0);
    p.vram_write32(m.at(GMQD_CP_GFX_HQD_WPTR_HI), 0);
    p.vram_write32(m.at(GMQD_CP_GFX_HQD_ACTIVE), 1);
    p.vram_write32(m.at(GMQD_FENCE_ADDRESS_LO), fence_va as u32);
    p.vram_write32(m.at(GMQD_FENCE_ADDRESS_HI), (fence_va >> 32) as u32);
}
