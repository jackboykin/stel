//! PM4 Type-3 packet builder, MES-backed GFX user queue, and its ring.
//!
//! Encodes GFX12 PM4 packets (`NOP`, `WRITE_DATA`, `RELEASE_MEM`, `WAIT_REG_MEM`).
//! A `GfxQueue`'s ring, shadow buffer, CSA, rptr, wptr and fence word live in
//! one 2 MiB VRAM block mapped into the queue's `AddressSpace`. The queue's
//! owner runs work through a `Ring` over the cpu views in its `QueueMap`.

use super::discovery_defs::NBIF_HWID;
use super::error::{Error, ErrorKind};
use super::gc::v12_0_cb_defs::{DI_SRC_SEL_AUTO_INDEX, DI_SRC_SEL_DMA};
use super::gc::v12_0_regs::{
    CP_GFX_HQD_CNTL_DEFAULT, CP_GFX_HQD_CNTL_KMD_QUEUE, CP_GFX_HQD_CNTL_RB_BLKSZ,
    CP_GFX_HQD_CNTL_RB_BUFSZ, CP_GFX_HQD_CNTL_RB_NON_PRIV, CP_GFX_HQD_QUANTUM_DEFAULT,
    CP_GFX_HQD_QUANTUM_QUANTUM_EN, CP_GFX_HQD_QUEUE_PRIORITY_DEFAULT,
    CP_GFX_HQD_QUEUE_PRIORITY_PRIORITY_LEVEL, CP_GFX_HQD_RPTR_DEFAULT, CP_GFX_HQD_VMID_DEFAULT,
    CP_GFX_HQD_VMID_VMID, CP_GFX_MQD_CONTROL_CACHE_POLICY, CP_GFX_MQD_CONTROL_DEFAULT,
    CP_GFX_MQD_CONTROL_PRIV_STATE, CP_GFX_MQD_CONTROL_VMID, CP_RB_DOORBELL_CONTROL_DEFAULT,
    CP_RB_DOORBELL_CONTROL_DOORBELL_EN, CP_RB_DOORBELL_CONTROL_DOORBELL_OFFSET,
    GMQD_CP_GFX_HQD_ACTIVE, GMQD_CP_GFX_HQD_BASE, GMQD_CP_GFX_HQD_BASE_HI, GMQD_CP_GFX_HQD_CNTL,
    GMQD_CP_GFX_HQD_QUANTUM, GMQD_CP_GFX_HQD_QUEUE_PRIORITY, GMQD_CP_GFX_HQD_RPTR,
    GMQD_CP_GFX_HQD_RPTR_ADDR, GMQD_CP_GFX_HQD_RPTR_ADDR_HI, GMQD_CP_GFX_HQD_VMID,
    GMQD_CP_GFX_HQD_WPTR, GMQD_CP_GFX_HQD_WPTR_HI, GMQD_CP_GFX_MQD_CONTROL, GMQD_CP_MQD_BASE_ADDR,
    GMQD_CP_MQD_BASE_ADDR_HI, GMQD_CP_RB_DOORBELL_CONTROL, GMQD_CP_RB_WPTR_POLL_ADDR_HI,
    GMQD_CP_RB_WPTR_POLL_ADDR_LO, GMQD_FENCE_ADDRESS_HI, GMQD_FENCE_ADDRESS_LO,
    GMQD_FW_WORK_AREA_BASE_HI, GMQD_FW_WORK_AREA_BASE_LO, GMQD_SHADOW_BASE_HI, GMQD_SHADOW_BASE_LO,
};
use super::gmc::v12_0::GmcConfig;
use super::mem::{BlockAllocator, PAGE_SIZE, PageCarver, VramBlock};
use super::mes::v12_0::{AddGfxQueueParams, MesContext};
use super::nbif::v6_3_1::flush_hdp;
use super::nbif::v6_3_1_regs::{
    AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START, BIF_BX_PF0_HDP_MEM_COHERENCY_FLUSH_CNTL,
};
use super::platform::{Platform, field_set};
use super::pm4_defs::{
    BOTTOM_OF_PIPE_TS, CACHE_FLUSH_AND_INV_TS_EVENT, CS_PARTIAL_FLUSH, PACKET_TYPE3,
    PACKET3_ACQUIRE_MEM, PACKET3_DMA_DATA, PACKET3_DMA_DATA_CMD_RAW_WAIT, PACKET3_DMA_DATA_CP_SYNC,
    PACKET3_DMA_DATA_DST_SEL_SHIFT, PACKET3_DMA_DATA_SRC_SEL_SHIFT, PACKET3_DRAW_INDEX_2,
    PACKET3_DRAW_INDEX_AUTO, PACKET3_EVENT_WRITE,
    PACKET3_EVENT_WRITE__EVENT_INDEX__CS_PARTIAL_FLUSH, PACKET3_INDIRECT_BUFFER,
    PACKET3_NUM_INSTANCES, PACKET3_RELEASE_MEM, PACKET3_RELEASE_MEM_GCR_GL2_INV,
    PACKET3_RELEASE_MEM_GCR_GL2_WB, PACKET3_RELEASE_MEM_GCR_GLM_WB,
    PACKET3_RELEASE_MEM_GCR_GLV_INV, PACKET3_RELEASE_MEM_GCR_SEQ, PACKET3_WAIT_REG_MEM,
    PACKET3_WRITE_DATA, PACKET3_WRITE_DATA__DST_SEL__MEMORY, PACKET3_WRITE_DATA__DST_SEL__TC_L2,
    WR_CONFIRM,
};
use super::pm4_fields::{
    PFP_ACQUIRE_MEM_PWS_COUNTER_SEL, PFP_ACQUIRE_MEM_PWS_COUNTER_SEL_TS_SELECT,
    PFP_ACQUIRE_MEM_PWS_ENA, PFP_ACQUIRE_MEM_PWS_ENA2, PFP_ACQUIRE_MEM_PWS_STAGE_SEL,
    PFP_ACQUIRE_MEM_PWS_STAGE_SEL_CP_PFP, PFP_EVENT_WRITE_EVENT_INDEX, PFP_INDIRECT_BUFFER_IB_SIZE,
    PFP_INDIRECT_BUFFER_INHERIT_VMID, PFP_RELEASE_MEM_EVENT_INDEX,
    PFP_RELEASE_MEM_EVENT_INDEX_END_OF_PIPE, PFP_RELEASE_MEM_EVENT_TYPE, PFP_RELEASE_MEM_GLK_INV,
    PFP_RELEASE_MEM_PWS_ENABLE,
};
use super::pm4_gcr_defs::{
    GCR_CNTL_GL2_INV, GCR_CNTL_GL2_WB, GCR_CNTL_GLI_INV, GCR_CNTL_GLK_INV, GCR_CNTL_GLV_INV,
    GLI_ALL,
};
use super::props::IpTable;
use super::vm::{AddressSpace, MemType};

/// Layout inside the queue's single 2 MiB VRAM block (driver-chosen, 256-byte aligned).
pub const GFX_RING_BYTES: u64 = 64 * 1024; // 64 KiB = 16384 dwords
const OFF_RING: u64 = 0x0000_0000;
const OFF_RPTR: u64 = 0x0001_0000;
const OFF_WPTR: u64 = 0x0001_1000;
const OFF_FENCE: u64 = 0x0001_2000;
const OFF_CSA: u64 = 0x0001_3000; // >= 484 bytes
const OFF_SHADOW: u64 = 0x0002_0000; // >= 73728 bytes (72 KiB)

/// EOP event index for `RELEASE_MEM` (`nvd.h`: `EVENT_INDEX(5)`).
const EVENT_INDEX_EOP: u32 = 5;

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

    /// Emit `PACKET3_INDIRECT_BUFFER` on a gfx queue, running `dwords` of
    /// packets at `va` in the queue's own vmid. The gfx front end's layout
    /// differs from compute's: bit 22 inherits the vmid and bit 23, compute's
    /// valid bit, is reserved (AMD's gfx12 pm4 table). Without inheriting,
    /// the card fetched the buffer in vmid 0 and faulted.
    pub fn indirect_buffer(&mut self, va: u64, dwords: u32) -> Result<(), Error> {
        let size = PFP_INDIRECT_BUFFER_IB_SIZE;
        if va & 3 != 0 || dwords == 0 || dwords > size.2 >> size.1 {
            return Err(ErrorKind::InvalidArgument.at("indirect buffer dwords at va", va, dwords));
        }
        self.push(Self::type3_header(PACKET3_INDIRECT_BUFFER, 3))?;
        self.push(va as u32)?;
        self.push((va >> 32) as u32)?;
        self.push(field_set(0, (size.1, size.2), dwords) | PFP_INDIRECT_BUFFER_INHERIT_VMID.2)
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

    pub fn release_mem_fence64(&mut self, fence_va: u64, value: u64) -> Result<(), Error> {
        if (fence_va & 7) != 0 {
            return Err(ErrorKind::InvalidArgument.at(
                "8-byte aligned fence va",
                fence_va,
                fence_va & 7,
            ));
        }
        let event_dw = BOTTOM_OF_PIPE_TS
            | (EVENT_INDEX_EOP << 8)
            | PACKET3_RELEASE_MEM_GCR_GL2_WB
            | PACKET3_RELEASE_MEM_GCR_GLM_WB
            | PACKET3_RELEASE_MEM_GCR_SEQ;
        // dw2: dst_sel=0 (MEM), int_sel=0 (none), data_sel=2 (64-bit immediate)
        let data_dw = 2u32 << 29;
        self.push(Self::type3_header(PACKET3_RELEASE_MEM, 7))?;
        self.push(event_dw)?;
        self.push(data_dw)?;
        self.push((fence_va as u32) & 0xffff_fff8)?;
        self.push((fence_va >> 32) as u32)?;
        self.push(value as u32)?;
        self.push((value >> 32) as u32)?;
        self.push(0)?;
        Ok(())
    }

    pub fn event_write(&mut self, event_type: u32, event_index: u32) -> Result<(), Error> {
        let (_, shift, mask) = PFP_EVENT_WRITE_EVENT_INDEX;
        let ev = (event_type & 0x3f) | field_set(0, (shift, mask), event_index);
        self.push(Self::type3_header(PACKET3_EVENT_WRITE, 1))?;
        self.push(ev)
    }

    /// Emit GFX12 `PACKET3_ACQUIRE_MEM` executing cache flush/invalidate bits
    /// `gcr_cntl` in the ME over the full address space (`ac_emit_cp_acquire_mem`).
    pub fn acquire_mem_gcr(&mut self, gcr_cntl: u32) -> Result<(), Error> {
        self.push(Self::type3_header(PACKET3_ACQUIRE_MEM, 7))?;
        self.push(0)?; // ENGINE_SEL = 0 (ME)
        self.push(0xffff_ffff)?; // CP_COHER_SIZE
        self.push(0x00ff_ffff)?; // CP_COHER_SIZE_HI (GFX11+ GFX ring)
        self.push(0)?; // CP_COHER_BASE
        self.push(0)?; // CP_COHER_BASE_HI
        self.push(0x0000_000a)?; // POLL_INTERVAL
        self.push(gcr_cntl)
    }

    /// Emit a full GFX12 compute barrier: wait for all in-flight compute waves
    /// (`CS_PARTIAL_FLUSH`), then write back and invalidate L2 and invalidate
    /// L0 vector/scalar and instruction caches (`ac_gfx10_emit_barrier` for GFX12).
    pub fn compute_barrier(&mut self) -> Result<(), Error> {
        self.event_write(
            CS_PARTIAL_FLUSH,
            PACKET3_EVENT_WRITE__EVENT_INDEX__CS_PARTIAL_FLUSH,
        )?;
        let mut gcr = 0u32;
        gcr = field_set(gcr, GCR_CNTL_GLI_INV, GLI_ALL);
        gcr = field_set(gcr, GCR_CNTL_GLK_INV, 1);
        gcr = field_set(gcr, GCR_CNTL_GLV_INV, 1);
        gcr = field_set(gcr, GCR_CNTL_GL2_INV, 1);
        gcr = field_set(gcr, GCR_CNTL_GL2_WB, 1);
        self.acquire_mem_gcr(gcr)
    }

    /// Emit a full GFX12 graphics + compute barrier using PWS
    /// (`ac_emit_cp_release_mem_pws` + `ac_emit_cp_acquire_mem_pws` for GFX12):
    /// drain compute waves, flush and invalidate CB/DB and L2/L0/K$ at EOP via
    /// `CACHE_FLUSH_AND_INV_TS_EVENT`, then stall PFP until the event finishes
    /// and invalidate instruction cache.
    pub fn graphics_barrier(&mut self) -> Result<(), Error> {
        self.event_write(
            CS_PARTIAL_FLUSH,
            PACKET3_EVENT_WRITE__EVENT_INDEX__CS_PARTIAL_FLUSH,
        )?;
        let (_, ev_s, ev_m) = PFP_RELEASE_MEM_EVENT_TYPE;
        let (_, idx_s, idx_m) = PFP_RELEASE_MEM_EVENT_INDEX;
        let (_, glk_s, glk_m) = PFP_RELEASE_MEM_GLK_INV;
        let (_, pws_s, pws_m) = PFP_RELEASE_MEM_PWS_ENABLE;
        let mut rel_dw1 = field_set(0, (ev_s, ev_m), CACHE_FLUSH_AND_INV_TS_EVENT);
        rel_dw1 = field_set(
            rel_dw1,
            (idx_s, idx_m),
            PFP_RELEASE_MEM_EVENT_INDEX_END_OF_PIPE,
        );
        rel_dw1 |= PACKET3_RELEASE_MEM_GCR_GLV_INV
            | PACKET3_RELEASE_MEM_GCR_GL2_INV
            | PACKET3_RELEASE_MEM_GCR_GL2_WB
            | PACKET3_RELEASE_MEM_GCR_SEQ;
        rel_dw1 = field_set(rel_dw1, (glk_s, glk_m), 1);
        rel_dw1 = field_set(rel_dw1, (pws_s, pws_m), 1);
        self.push(Self::type3_header(PACKET3_RELEASE_MEM, 7))?;
        self.push(rel_dw1)?;
        for _ in 0..6 {
            self.push(0)?;
        }

        let (_, stg_s, stg_m) = PFP_ACQUIRE_MEM_PWS_STAGE_SEL;
        let (_, cnt_s, cnt_m) = PFP_ACQUIRE_MEM_PWS_COUNTER_SEL;
        let (_, ena2_s, ena2_m) = PFP_ACQUIRE_MEM_PWS_ENA2;
        let (_, ena_s, ena_m) = PFP_ACQUIRE_MEM_PWS_ENA;
        let mut acq_dw1 = field_set(0, (stg_s, stg_m), PFP_ACQUIRE_MEM_PWS_STAGE_SEL_CP_PFP);
        acq_dw1 = field_set(
            acq_dw1,
            (cnt_s, cnt_m),
            PFP_ACQUIRE_MEM_PWS_COUNTER_SEL_TS_SELECT,
        );
        acq_dw1 = field_set(acq_dw1, (ena2_s, ena2_m), 1);
        let acq_dw6 = field_set(0, (ena_s, ena_m), 1);
        let gcr = field_set(0, GCR_CNTL_GLI_INV, GLI_ALL);

        self.push(Self::type3_header(PACKET3_ACQUIRE_MEM, 7))?;
        self.push(acq_dw1)?;
        self.push(0xffff_ffff)?;
        self.push(0x01ff_ffff)?;
        self.push(0)?;
        self.push(0)?;
        self.push(acq_dw6)?;
        self.push(gcr)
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

#[derive(Debug, Clone, Copy)]
pub struct GfxQueue {
    pub mem_block: VramBlock,
    pub base_va: u64,
    pub mqd_vram: u64,
    pub gang_ctx_vram: u64,
    /// Doorbell dword index (`qword_index * 2`).
    pub doorbell_dword: u32,
}

/// What a queue's owner writes to run work: cpu views of the queue's ring,
/// write pointer and fence word in vram, its doorbell, and the hdp flush that
/// makes cpu writes to vram visible to the gpu before the doorbell.
#[derive(Debug, Clone, Copy)]
pub struct QueueMap {
    pub id: u32,
    pub ring: *mut u32,
    pub ring_dwords: u32,
    pub wptr: *mut u64,
    pub fence: *const u64,
    pub fence_va: u64,
    pub doorbell: *mut u64,
    pub hdp_flush: *mut u32,
}

// SAFETY: the views are to device memory and registers, valid for the
// queue's lifetime whichever thread holds them.
unsafe impl Send for QueueMap {}

const RING_INFLIGHT: usize = 64;

/// A queue's owner side: writes packets into the ring, ends each submission
/// with a fence write of its sequence number, and rings the doorbell.
pub struct Ring {
    map: QueueMap,
    wptr: u64,
    seq: u64,
    ends: [u64; RING_INFLIGHT],
}

impl Ring {
    pub const fn new(map: QueueMap) -> Self {
        Self {
            map,
            wptr: 0,
            seq: 0,
            ends: [0; RING_INFLIGHT],
        }
    }

    pub const fn map(&self) -> &QueueMap {
        &self.map
    }

    /// The highest sequence number the gpu has finished.
    pub fn completed(&self) -> u64 {
        // SAFETY: `fence` is the queue's fence word, live with the queue.
        unsafe { core::ptr::read_volatile(self.map.fence) }
    }

    /// The sequence number the next `submit` will signal.
    pub const fn next_seq(&self) -> u64 {
        self.seq + 1
    }

    /// Write `packets` and a trailing fence write, flush the hdp and ring the
    /// doorbell. Returns the submission's sequence number. A full ring is an
    /// error the caller answers by waiting on an earlier sequence number.
    pub fn submit(&mut self, packets: &[u32]) -> Result<u64, Error> {
        let seq = self.seq + 1;
        let mut tail_buf = [0u32; 8];
        let mut tail = Pm4Builder::new(&mut tail_buf);
        tail.release_mem_fence64(self.map.fence_va, seq)?;

        let done = self.completed();
        if self.seq - done >= RING_INFLIGHT as u64 {
            return Err(ErrorKind::QueueFull
                .at("submissions in flight", done, self.seq - done)
                .want(RING_INFLIGHT - 1));
        }
        let consumed = if done == 0 {
            0
        } else {
            self.ends[done as usize % RING_INFLIGHT]
        };
        let free = self.map.ring_dwords as u64 - (self.wptr - consumed);
        let need = (packets.len() + tail.dwords().len()) as u64;
        if need > free {
            return Err(ErrorKind::QueueFull
                .at("ring dwords free", self.wptr, free)
                .want(need));
        }

        let mask = self.map.ring_dwords as u64 - 1;
        for &dw in packets.iter().chain(tail.dwords()) {
            // SAFETY: the slot is masked into the ring.
            unsafe {
                core::ptr::write_volatile(self.map.ring.add((self.wptr & mask) as usize), dw)
            };
            self.wptr += 1;
        }
        self.seq = seq;
        self.ends[seq as usize % RING_INFLIGHT] = self.wptr;
        // SAFETY: the views are the queue's, live with it.
        unsafe {
            core::ptr::write_volatile(self.map.wptr, self.wptr);
            core::ptr::write_volatile(self.map.hdp_flush, 0);
            core::ptr::read_volatile(self.map.hdp_flush);
            core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
            core::ptr::write_volatile(self.map.doorbell, self.wptr);
        }
        Ok(seq)
    }
}

pub struct QueueCtx<'a, P: Platform> {
    pub p: &'a P,
    pub ips: &'a IpTable,
    pub gmc: &'a GmcConfig,
    pub vram: &'a mut BlockAllocator,
    pub carver: &'a mut PageCarver,
    pub mes: &'a mut MesContext,
}

impl GfxQueue {
    pub fn create<P: Platform>(
        ctx: &mut QueueCtx<'_, P>,
        space: &mut AddressSpace,
        queue_slot: u32,
    ) -> Result<Self, Error> {
        let mem_block = ctx.vram.alloc_block()?;
        let base_va = match space.reserve_va(1) {
            Ok(va) => va,
            Err(e) => {
                ctx.vram.free_block(mem_block);
                return Err(e);
            }
        };

        // Uncached (MTYPE_UC) so CPU-polled rptr/fence and GPU-polled wptr stay coherent.
        if let Err(e) = space.map_blocks(
            ctx.p,
            ctx.vram,
            ctx.carver,
            base_va,
            &[mem_block],
            MemType::Uc,
        ) {
            ctx.vram.free_block(mem_block);
            // Nothing was mapped: this only returns the va.
            let _ = space.unmap_blocks(ctx.p, base_va, 1);
            return Err(e);
        }

        let mqd_vram = match ctx.carver.alloc_page(ctx.vram) {
            Ok(o) => o,
            Err(e) => {
                rollback_block_map(ctx, space, base_va, mem_block);
                return Err(e);
            }
        };
        let gang_ctx_vram = match ctx.carver.alloc_page(ctx.vram) {
            Ok(o) => o,
            Err(e) => {
                ctx.carver.free_pages(ctx.vram, mqd_vram, 1);
                rollback_block_map(ctx, space, base_va, mem_block);
                return Err(e);
            }
        };

        let q = Self {
            mem_block,
            base_va,
            mqd_vram,
            gang_ctx_vram,
            doorbell_dword: (AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START + queue_slot) << 1,
        };

        if let Err(e) = register_queue(ctx, space, &q) {
            ctx.carver.free_pages(ctx.vram, gang_ctx_vram, 1);
            ctx.carver.free_pages(ctx.vram, mqd_vram, 1);
            rollback_block_map(ctx, space, base_va, mem_block);
            return Err(e);
        }

        space.note_queue_added();
        Ok(q)
    }

    #[inline]
    pub const fn fence_va(&self) -> u64 {
        self.base_va + OFF_FENCE
    }

    #[inline]
    pub const fn fence_vram(&self) -> u64 {
        self.mem_block.offset() + OFF_FENCE
    }

    /// The cpu views its owner needs to run work on this queue.
    ///
    /// # Safety
    /// `view` is a live cpu view of the queue's block.
    pub unsafe fn map<P: Platform>(
        &self,
        p: &P,
        ips: &IpTable,
        id: u32,
        view: *mut u8,
    ) -> Result<QueueMap, Error> {
        let hdp = ips.reg_offset(NBIF_HWID, BIF_BX_PF0_HDP_MEM_COHERENCY_FLUSH_CNTL)? as usize * 4;
        if hdp + 4 > p.mmio_size() {
            return Err(ErrorKind::Unsupported.at(
                "hdp flush register within the register bar",
                hdp,
                p.mmio_size(),
            ));
        }
        // SAFETY: the offsets lie in this queue's block and the host's bar views.
        unsafe {
            Ok(QueueMap {
                id,
                ring: view.add(OFF_RING as usize).cast(),
                ring_dwords: (GFX_RING_BYTES / 4) as u32,
                wptr: view.add(OFF_WPTR as usize).cast(),
                fence: view.add(OFF_FENCE as usize).cast(),
                fence_va: self.fence_va(),
                doorbell: p
                    .doorbell_cpu()
                    .add(self.doorbell_dword as usize * 4)
                    .cast(),
                hdp_flush: p.mmio_cpu().add(hdp).cast(),
            })
        }
    }

    /// Unmap the queue from MES, clear its mapping, flush TLBs, and release its
    /// VRAM. If MES removal or TLB invalidation fails, VRAM is intentionally
    /// leaked rather than reused while the GPU may still touch it.
    pub fn destroy<P: Platform>(
        self,
        ctx: &mut QueueCtx<'_, P>,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        ctx.mes.remove_gfx_queue(
            ctx.p,
            ctx.ips,
            ctx.gmc,
            self.doorbell_dword,
            ctx.gmc.vram_to_mc(self.gang_ctx_vram),
        )?;
        space.note_queue_removed();

        space.unmap_blocks(ctx.p, self.base_va, 1)?;
        flush_hdp(ctx.p, ctx.ips)?;
        ctx.mes
            .invalidate_tlbs(ctx.p, ctx.ips, ctx.gmc, space.pasid as u16)?;

        ctx.carver.free_pages(ctx.vram, self.gang_ctx_vram, 1);
        ctx.carver.free_pages(ctx.vram, self.mqd_vram, 1);
        ctx.vram.free_block(self.mem_block);
        Ok(())
    }
}

fn register_queue<P: Platform>(
    ctx: &mut QueueCtx<'_, P>,
    space: &AddressSpace,
    q: &GfxQueue,
) -> Result<(), Error> {
    let blk_off = q.mem_block.offset();
    // Covers 0..256 KiB (ring + ptrs + CSA + 72 KiB shadow).
    ctx.p.vram_zero(blk_off, 0x40000)?;
    ctx.p.vram_zero(q.mqd_vram, PAGE_SIZE as usize)?;
    ctx.p.vram_zero(q.gang_ctx_vram, PAGE_SIZE as usize)?;

    init_gfx_mqd(ctx.p, ctx.gmc, q)?;
    flush_hdp(ctx.p, ctx.ips)?;

    let params = AddGfxQueueParams {
        process_id: space.pasid,
        page_table_base_addr: space.root_pd_addr(),
        process_context_mc: ctx.gmc.vram_to_mc(space.proc_ctx_vram_offset),
        gang_context_mc: ctx.gmc.vram_to_mc(q.gang_ctx_vram),
        mqd_mc: ctx.gmc.vram_to_mc(q.mqd_vram),
        wptr_mc: ctx.gmc.vram_to_mc(blk_off + OFF_WPTR),
        doorbell_dword: q.doorbell_dword,
        queue_size_dwords: (GFX_RING_BYTES / 4) as u32,
        vm_context_cntl: ctx.gmc.vm_cntx_cntl,
    };
    ctx.mes.add_gfx_queue(ctx.p, ctx.ips, ctx.gmc, &params)
}

fn rollback_block_map<P: Platform>(
    ctx: &mut QueueCtx<'_, P>,
    space: &mut AddressSpace,
    va: u64,
    block: VramBlock,
) {
    // Only called before `add_gfx_queue` succeeds, so no GPU queue can observe `block`.
    if space.unmap_blocks(ctx.p, va, 1).is_ok() {
        ctx.vram.free_block(block);
    }
}

fn init_gfx_mqd<P: Platform>(p: &P, gmc: &GmcConfig, q: &GfxQueue) -> Result<(), Error> {
    let m = q.mqd_vram;
    let mqd_mc = gmc.vram_to_mc(q.mqd_vram);
    let ring_va = (q.base_va + OFF_RING) >> 8;
    let rptr_va = q.base_va + OFF_RPTR;
    let wptr_va = q.base_va + OFF_WPTR;
    let shadow_va = q.base_va + OFF_SHADOW;
    let csa_va = q.base_va + OFF_CSA;
    let fence_va = q.fence_va();

    let mut mqd_cntl = CP_GFX_MQD_CONTROL_DEFAULT;
    mqd_cntl = field_set(mqd_cntl, CP_GFX_MQD_CONTROL_VMID, 0);
    mqd_cntl = field_set(mqd_cntl, CP_GFX_MQD_CONTROL_PRIV_STATE, 1);
    mqd_cntl = field_set(mqd_cntl, CP_GFX_MQD_CONTROL_CACHE_POLICY, 0);

    let vmid = field_set(CP_GFX_HQD_VMID_DEFAULT, CP_GFX_HQD_VMID_VMID, 0);
    let prio = field_set(
        CP_GFX_HQD_QUEUE_PRIORITY_DEFAULT,
        CP_GFX_HQD_QUEUE_PRIORITY_PRIORITY_LEVEL,
        0,
    );
    let quantum = field_set(CP_GFX_HQD_QUANTUM_DEFAULT, CP_GFX_HQD_QUANTUM_QUANTUM_EN, 1);

    let rb_bufsz = (GFX_RING_BYTES as u32 / 4).trailing_zeros() - 1;
    let mut hqd_cntl = CP_GFX_HQD_CNTL_DEFAULT;
    hqd_cntl = field_set(hqd_cntl, CP_GFX_HQD_CNTL_RB_BUFSZ, rb_bufsz);
    hqd_cntl = field_set(
        hqd_cntl,
        CP_GFX_HQD_CNTL_RB_BLKSZ,
        rb_bufsz.saturating_sub(2),
    );
    hqd_cntl = field_set(hqd_cntl, CP_GFX_HQD_CNTL_KMD_QUEUE, 0);
    hqd_cntl = field_set(hqd_cntl, CP_GFX_HQD_CNTL_RB_NON_PRIV, 1);

    let mut db_cntl = CP_RB_DOORBELL_CONTROL_DEFAULT;
    db_cntl = field_set(
        db_cntl,
        CP_RB_DOORBELL_CONTROL_DOORBELL_OFFSET,
        q.doorbell_dword,
    );
    db_cntl = field_set(db_cntl, CP_RB_DOORBELL_CONTROL_DOORBELL_EN, 1);

    p.vram_write32(m + GMQD_SHADOW_BASE_LO, shadow_va as u32)?;
    p.vram_write32(m + GMQD_SHADOW_BASE_HI, (shadow_va >> 32) as u32)?;
    p.vram_write32(m + GMQD_FW_WORK_AREA_BASE_LO, csa_va as u32)?;
    p.vram_write32(m + GMQD_FW_WORK_AREA_BASE_HI, (csa_va >> 32) as u32)?;
    p.vram_write32(m + GMQD_CP_MQD_BASE_ADDR, (mqd_mc as u32) & 0xffff_fffc)?;
    p.vram_write32(m + GMQD_CP_MQD_BASE_ADDR_HI, (mqd_mc >> 32) as u32)?;
    p.vram_write32(m + GMQD_CP_GFX_MQD_CONTROL, mqd_cntl)?;
    p.vram_write32(m + GMQD_CP_GFX_HQD_VMID, vmid)?;
    p.vram_write32(m + GMQD_CP_GFX_HQD_QUEUE_PRIORITY, prio)?;
    p.vram_write32(m + GMQD_CP_GFX_HQD_QUANTUM, quantum)?;
    p.vram_write32(m + GMQD_CP_GFX_HQD_BASE, ring_va as u32)?;
    p.vram_write32(m + GMQD_CP_GFX_HQD_BASE_HI, (ring_va >> 32) as u32)?;
    p.vram_write32(
        m + GMQD_CP_GFX_HQD_RPTR_ADDR,
        (rptr_va as u32) & 0xffff_fffc,
    )?;
    p.vram_write32(
        m + GMQD_CP_GFX_HQD_RPTR_ADDR_HI,
        ((rptr_va >> 32) as u32) & 0xffff,
    )?;
    p.vram_write32(
        m + GMQD_CP_RB_WPTR_POLL_ADDR_LO,
        (wptr_va as u32) & 0xffff_fffc,
    )?;
    p.vram_write32(
        m + GMQD_CP_RB_WPTR_POLL_ADDR_HI,
        ((wptr_va >> 32) as u32) & 0xffff,
    )?;
    p.vram_write32(m + GMQD_CP_GFX_HQD_CNTL, hqd_cntl)?;
    p.vram_write32(m + GMQD_CP_RB_DOORBELL_CONTROL, db_cntl)?;
    p.vram_write32(m + GMQD_CP_GFX_HQD_RPTR, CP_GFX_HQD_RPTR_DEFAULT)?;
    p.vram_write32(m + GMQD_CP_GFX_HQD_WPTR, 0)?;
    p.vram_write32(m + GMQD_CP_GFX_HQD_WPTR_HI, 0)?;
    p.vram_write32(m + GMQD_CP_GFX_HQD_ACTIVE, 1)?;
    p.vram_write32(m + GMQD_FENCE_ADDRESS_LO, fence_va as u32)?;
    p.vram_write32(m + GMQD_FENCE_ADDRESS_HI, (fence_va >> 32) as u32)
}
