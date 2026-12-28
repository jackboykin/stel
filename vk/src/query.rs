use core::ffi::c_void;
use std::sync::{Arc, Mutex};

use stel_core::gc::v12_0_cb_defs::PIXEL_PIPE_STAT_DUMP;
use stel_core::pm4::DmaCopy;
use stel_core::pm4_defs::{CS_PARTIAL_FLUSH, PACKET3_EVENT_WRITE__EVENT_INDEX__CS_PARTIAL_FLUSH};
use stel_core::pm4_fields::PFP_EVENT_WRITE_EVENT_INDEX_PIXEL_PIPE_STAT_CONTROL_OR_DUMP;

use super::cmd::{CommandBuffer, InRendering, cb};
use super::device::Device;
use super::gfx12::emit_occlusion_counting;
use super::handle::{dispatchable, drop_handle, handle, new_handle};
use super::internal::dispatch_query_copy;
use super::memory::{Chunk, PAGE};
use super::resource::Buffer;
use super::sync::{self, Look, Point};
use super::vk_defs::{
    VK_ERROR_FEATURE_NOT_PRESENT, VK_NOT_READY, VK_QUERY_RESULT_64_BIT,
    VK_QUERY_RESULT_PARTIAL_BIT, VK_QUERY_RESULT_WAIT_BIT, VK_QUERY_RESULT_WITH_AVAILABILITY_BIT,
    VK_QUERY_TYPE_OCCLUSION, VK_QUERY_TYPE_TIMESTAMP, VK_SUCCESS, VkAllocationCallbacks, VkBuffer,
    VkCommandBuffer, VkDevice, VkDeviceSize, VkPipelineStageFlagBits, VkPipelineStageFlags2,
    VkQueryControlFlags, VkQueryPool, VkQueryPoolCreateInfo, VkQueryResultFlags, VkQueryType,
    VkResult,
};

const TIMESTAMP_NOT_READY: u64 = u64::MAX;
const AVAIL_BIT: u64 = 1 << 63;
const DMA_CHUNK: u64 = 1 << 24;

#[derive(Clone, Copy, Default)]
struct Slot {
    pending: u32,
    last: Option<Point>,
}

#[derive(Default)]
pub(crate) struct QueryTrack {
    slots: Mutex<Vec<Slot>>,
}

// SAFETY: a device's queues outlive the query pools and command buffers made
// on it, so every `Point` stored here stays valid while referenced.
unsafe impl Send for QueryTrack {}
// SAFETY: as above; all access goes through the mutex.
unsafe impl Sync for QueryTrack {}

impl QueryTrack {
    fn visit(&self, first: u32, count: u32, mut f: impl FnMut(&mut Slot)) {
        let end = first.saturating_add(count) as usize;
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        if slots.len() < end {
            slots.resize(end, Slot::default());
        }
        for slot in &mut slots[first as usize..end] {
            f(slot);
        }
    }

    pub(crate) fn queued(&self, first: u32, count: u32) {
        self.visit(first, count, |s| s.pending = s.pending.saturating_add(1));
    }

    pub(crate) fn submitted(&self, first: u32, count: u32, at: Point) {
        self.visit(first, count, |s| {
            s.pending = s.pending.saturating_sub(1);
            s.last = Some(at);
        });
    }

    pub(crate) fn abandoned(&self, first: u32, count: u32) {
        self.visit(first, count, |s| s.pending = s.pending.saturating_sub(1));
    }

    fn clear_last(&self, first: u32, count: u32) {
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let start = (first as usize).min(slots.len());
        let end = first.saturating_add(count).min(slots.len() as u32) as usize;
        for slot in &mut slots[start..end] {
            slot.last = None;
        }
    }

    fn state(&self, query: u32) -> Slot {
        let slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        slots.get(query as usize).copied().unwrap_or_default()
    }
}

pub(crate) struct QueryWrite {
    pub(crate) track: Arc<QueryTrack>,
    pub(crate) first: u32,
    pub(crate) count: u32,
}

pub(crate) struct QueryPool {
    kind: VkQueryType,
    count: u32,
    stride: u64,
    rbs: u32,
    mem: Chunk,
    track: Arc<QueryTrack>,
}

impl QueryPool {
    fn slot_va(&self, query: u32) -> u64 {
        self.mem.va + u64::from(query) * self.stride
    }

    fn slot_cpu(&self, query: u32) -> *mut u64 {
        let byte = (u64::from(query) * self.stride) as usize;
        // SAFETY: `query < self.count`, and `self.mem` holds `count * stride` bytes, 8-byte aligned.
        unsafe { self.mem.cpu.add(byte).cast::<u64>() }
    }

    fn fill_word(&self) -> u32 {
        match self.kind {
            VK_QUERY_TYPE_TIMESTAMP => u32::MAX,
            _ => 0,
        }
    }

    fn kind_code(&self) -> u32 {
        match self.kind {
            VK_QUERY_TYPE_TIMESTAMP => 0,
            _ => 1,
        }
    }

    fn host_reset(&self, dev: &Device, first: u32, count: u32) {
        if count == 0 {
            return;
        }
        let fill = u64::from(self.fill_word()) | (u64::from(self.fill_word()) << 32);
        let qwords = (u64::from(count) * self.stride / 8) as usize;
        let ptr = self.slot_cpu(first);
        dev.make_host_writes_visible();
        for i in 0..qwords {
            // SAFETY: `first + count <= self.count`, so `i` stays inside `self.mem`.
            unsafe { ptr.add(i).write_volatile(fill) };
        }
        dev.make_host_writes_visible();
        self.track.clear_last(first, count);
    }
}

pub(crate) fn set_occlusion_counting(c: &mut CommandBuffer, enable: bool) {
    let ips = c.device().shared.props.ips;
    c.emit(|p| emit_occlusion_counting(p, &ips, enable));
}

pub(crate) unsafe extern "system" fn create_query_pool(
    h: VkDevice,
    info: *const VkQueryPoolCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkQueryPool,
) -> VkResult {
    // SAFETY: this driver's device and valid create info.
    let (dev, info) = unsafe { (dispatchable::<Device>(h), &*info) };
    let rbs = dev.shared.props.gc.num_rb_pipes.max(1);
    let stride = match info.queryType {
        VK_QUERY_TYPE_TIMESTAMP => 8u64,
        VK_QUERY_TYPE_OCCLUSION => 16 * u64::from(rbs),
        _ => return VK_ERROR_FEATURE_NOT_PRESENT,
    };
    let bytes = (stride * u64::from(info.queryCount)).max(8);
    let mem = match dev.alloc_uncached(bytes, PAGE) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let pool = QueryPool {
        kind: info.queryType,
        count: info.queryCount,
        stride,
        rbs,
        mem,
        track: Arc::new(QueryTrack::default()),
    };
    pool.host_reset(dev, 0, pool.count);
    // SAFETY: valid out pointer.
    unsafe { *out = new_handle(pool) };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_query_pool(
    h: VkDevice,
    pool: VkQueryPool,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's device and query pool, no longer in use.
    unsafe {
        if let Some(p) = drop_handle::<QueryPool>(pool) {
            dispatchable::<Device>(h).free(p.mem);
        }
    }
}

pub(crate) unsafe extern "system" fn reset_query_pool(
    h: VkDevice,
    pool: VkQueryPool,
    first: u32,
    count: u32,
) {
    // SAFETY: this driver's device and query pool.
    let (dev, pool) = unsafe { (dispatchable::<Device>(h), handle::<QueryPool>(pool)) };
    pool.host_reset(dev, first, count);
}

fn read_once(pool: &QueryPool, query: u32) -> (u64, bool) {
    let ptr = pool.slot_cpu(query);
    if pool.kind == VK_QUERY_TYPE_TIMESTAMP {
        // SAFETY: `query < pool.count`; uncached VRAM read volatile.
        let v = unsafe { ptr.read_volatile() };
        return if v == TIMESTAMP_NOT_READY {
            (0, false)
        } else {
            (v, true)
        };
    }
    let mut sum = 0u64;
    let mut avail = true;
    for i in 0..pool.rbs as usize {
        // SAFETY: `pool.stride == 16 * pool.rbs`, so `2 * i + 1` stays in slot.
        let (start, end) = unsafe {
            (
                ptr.add(2 * i).read_volatile(),
                ptr.add(2 * i + 1).read_volatile(),
            )
        };
        if (start & AVAIL_BIT) == 0 || (end & AVAIL_BIT) == 0 {
            avail = false;
        } else {
            sum = sum.wrapping_add(end.wrapping_sub(start));
        }
    }
    (sum, avail)
}

fn read_query(
    dev: &Device,
    pool: &QueryPool,
    query: u32,
    wait: bool,
) -> Result<(u64, bool), VkResult> {
    let (val, avail) = read_once(pool, query);
    if avail || !wait {
        return Ok((val, avail));
    }
    // Whether the work is done is asked before the slot is read: asked
    // after, work that ended between the two would leave a stale read
    // standing as the answer.
    sync::until(dev, None, || {
        let slot = pool.track.state(query);
        let running = slot.last.filter(|point| !point.done());
        let (val, avail) = read_once(pool, query);
        match running {
            _ if avail => Look::Found((val, true)),
            _ if slot.pending > 0 => Look::Wait(Vec::new(), true),
            Some(point) => Look::Wait(vec![point], false),
            None => Look::Found((val, false)),
        }
    })
}

/// # Safety
/// `dst` is aligned to 8 bytes when `is64` is set, else 4 bytes, and writable.
unsafe fn write_word(dst: *mut u8, is64: bool, value: u64) -> *mut u8 {
    // SAFETY: per the contract above.
    unsafe {
        if is64 {
            dst.cast::<u64>().write(value);
            dst.add(8)
        } else {
            dst.cast::<u32>().write(value as u32);
            dst.add(4)
        }
    }
}

pub(crate) unsafe extern "system" fn get_query_pool_results(
    h: VkDevice,
    pool: VkQueryPool,
    first: u32,
    count: u32,
    _size: usize,
    data: *mut c_void,
    stride: VkDeviceSize,
    flags: VkQueryResultFlags,
) -> VkResult {
    // SAFETY: this driver's device and query pool.
    let (dev, pool) = unsafe { (dispatchable::<Device>(h), handle::<QueryPool>(pool)) };
    if let Err(r) = dev.pump() {
        return r;
    }
    let is64 = flags & VK_QUERY_RESULT_64_BIT != 0;
    let wait = flags & VK_QUERY_RESULT_WAIT_BIT != 0;
    let with_avail = flags & VK_QUERY_RESULT_WITH_AVAILABILITY_BIT != 0;
    let partial = flags & VK_QUERY_RESULT_PARTIAL_BIT != 0;
    let mut status = VK_SUCCESS;
    for i in 0..count {
        let (val, avail) = match read_query(dev, pool, first + i, wait) {
            Ok(r) => r,
            Err(r) => return r,
        };
        if !avail && !partial {
            status = VK_NOT_READY;
        }
        let base = (i as u64 * stride) as usize;
        // SAFETY: caller's output buffer holds `count` elements spaced by `stride`.
        let mut dst = unsafe { data.cast::<u8>().add(base) };
        if avail || partial {
            // SAFETY: caller's alignment obeys Vulkan's 4/8-byte rule.
            dst = unsafe { write_word(dst, is64, val) };
        } else {
            // SAFETY: advancing past the unwritten value to the availability slot.
            dst = unsafe { dst.add(if is64 { 8 } else { 4 }) };
        }
        if with_avail {
            // SAFETY: caller's buffer includes the availability word.
            unsafe { write_word(dst, is64, u64::from(avail)) };
        }
    }
    status
}

pub(crate) unsafe extern "system" fn cmd_begin_query(
    h: VkCommandBuffer,
    pool: VkQueryPool,
    query: u32,
    flags: VkQueryControlFlags,
) {
    // SAFETY: forwarded as received.
    unsafe { cmd_begin_query_indexed(h, pool, query, flags, 0) }
}

pub(crate) unsafe extern "system" fn cmd_end_query(
    h: VkCommandBuffer,
    pool: VkQueryPool,
    query: u32,
) {
    // SAFETY: forwarded as received.
    unsafe { cmd_end_query_indexed(h, pool, query, 0) }
}

pub(crate) unsafe extern "system" fn cmd_begin_query_indexed(
    h: VkCommandBuffer,
    pool: VkQueryPool,
    query: u32,
    _flags: VkQueryControlFlags,
    index: u32,
) {
    // SAFETY: this driver's command buffer and query pool.
    let (c, pool) = unsafe { (cb(h), handle::<QueryPool>(pool)) };
    if pool.kind != VK_QUERY_TYPE_OCCLUSION || index != 0 {
        return c.fail(VK_ERROR_FEATURE_NOT_PRESENT, "unsupported query type");
    }
    if c.state.active_occlusion_queries == 0 {
        set_occlusion_counting(c, true);
    }
    c.state.active_occlusion_queries += 1;
    let va = pool.slot_va(query);
    c.emit(|p| {
        p.event_write_addr(
            PIXEL_PIPE_STAT_DUMP,
            PFP_EVENT_WRITE_EVENT_INDEX_PIXEL_PIPE_STAT_CONTROL_OR_DUMP,
            va,
        )
    });
}

pub(crate) unsafe extern "system" fn cmd_end_query_indexed(
    h: VkCommandBuffer,
    p: VkQueryPool,
    query: u32,
    index: u32,
) {
    // SAFETY: this driver's command buffer and query pool.
    let (c, pool) = unsafe { (cb(h), handle::<QueryPool>(p)) };
    if pool.kind != VK_QUERY_TYPE_OCCLUSION || index != 0 {
        return c.fail(VK_ERROR_FEATURE_NOT_PRESENT, "unsupported query type");
    }
    c.state.active_occlusion_queries = c.state.active_occlusion_queries.saturating_sub(1);
    c.in_rendering(InRendering::EndQuery(p, query));
    if c.state.active_occlusion_queries == 0 {
        set_occlusion_counting(c, false);
    }
}

/// The end of query `query` of `p`, and under multiview one query more
/// for each further view of the rendering.
pub(crate) fn end_occlusion(c: &mut CommandBuffer, p: VkQueryPool, query: u32) {
    // SAFETY: this driver's query pool, alive while it is recorded.
    let pool = unsafe { handle::<QueryPool>(p) };
    let views = c
        .state
        .rendering
        .map_or(1, |r| r.view_mask.count_ones().max(1));
    let va = pool.slot_va(query);
    c.emit(|p| {
        p.event_write_addr(
            PIXEL_PIPE_STAT_DUMP,
            PFP_EVENT_WRITE_EVENT_INDEX_PIXEL_PIPE_STAT_CONTROL_OR_DUMP,
            va + 8,
        )?;
        for k in 1..views {
            let slot = pool.slot_va(query + k);
            p.event_write_addr(
                PIXEL_PIPE_STAT_DUMP,
                PFP_EVENT_WRITE_EVENT_INDEX_PIXEL_PIPE_STAT_CONTROL_OR_DUMP,
                slot,
            )?;
            p.event_write_addr(
                PIXEL_PIPE_STAT_DUMP,
                PFP_EVENT_WRITE_EVENT_INDEX_PIXEL_PIPE_STAT_CONTROL_OR_DUMP,
                slot + 8,
            )?;
        }
        Ok(())
    });
    c.note_query(&pool.track, query, views);
}

pub(crate) unsafe extern "system" fn cmd_reset_query_pool(
    h: VkCommandBuffer,
    pool: VkQueryPool,
    first: u32,
    count: u32,
) {
    // SAFETY: this driver's command buffer and query pool.
    let (c, pool) = unsafe { (cb(h), handle::<QueryPool>(pool)) };
    if count == 0 {
        return;
    }
    let (at, bytes) = (pool.slot_va(first), u64::from(count) * pool.stride);
    let fill = u64::from(pool.fill_word());
    let fills = (0..bytes).step_by(DMA_CHUNK as usize).map(|done| {
        let chunk = (bytes - done).min(DMA_CHUNK);
        DmaCopy {
            dst: at + done,
            src: fill,
            bytes: chunk as u32,
            fill: true,
        }
    });
    c.emit(|p| {
        p.graphics_barrier()?;
        p.cp_dma(fills)?;
        p.compute_barrier()
    });
}

pub(crate) unsafe extern "system" fn cmd_write_timestamp(
    h: VkCommandBuffer,
    _stage: VkPipelineStageFlagBits,
    pool: VkQueryPool,
    query: u32,
) {
    // SAFETY: this driver's command buffer and query pool.
    unsafe { queue_timestamp(cb(h), pool, query) };
}

pub(crate) unsafe extern "system" fn cmd_write_timestamp2(
    h: VkCommandBuffer,
    _stage: VkPipelineStageFlags2,
    pool: VkQueryPool,
    query: u32,
) {
    // SAFETY: this driver's command buffer and query pool.
    unsafe { queue_timestamp(cb(h), pool, query) };
}

unsafe fn queue_timestamp(c: &mut CommandBuffer, p: VkQueryPool, query: u32) {
    // SAFETY: this driver's query pool.
    let pool = unsafe { handle::<QueryPool>(p) };
    if pool.kind != VK_QUERY_TYPE_TIMESTAMP {
        return c.fail(
            VK_ERROR_FEATURE_NOT_PRESENT,
            "timestamp on non-timestamp pool",
        );
    }
    c.in_rendering(InRendering::WriteTimestamp(p, query));
}

pub(crate) fn write_timestamp(c: &mut CommandBuffer, p: VkQueryPool, query: u32) {
    // SAFETY: this driver's query pool, alive while it is recorded.
    let pool = unsafe { handle::<QueryPool>(p) };
    let views = c
        .state
        .rendering
        .map_or(1, |r| r.view_mask.count_ones().max(1));
    c.emit(|p| {
        p.event_write(
            CS_PARTIAL_FLUSH,
            PACKET3_EVENT_WRITE__EVENT_INDEX__CS_PARTIAL_FLUSH,
        )?;
        for k in 0..views {
            p.write_timestamp(pool.slot_va(query + k))?;
        }
        Ok(())
    });
    c.note_query(&pool.track, query, views);
}

pub(crate) unsafe extern "system" fn cmd_copy_query_pool_results(
    h: VkCommandBuffer,
    pool: VkQueryPool,
    first: u32,
    count: u32,
    dst: VkBuffer,
    offset: VkDeviceSize,
    stride: VkDeviceSize,
    flags: VkQueryResultFlags,
) {
    // SAFETY: this driver's command buffer.
    let c = unsafe { cb(h) };
    // SAFETY: this driver's query pool and buffer.
    let (pool, buf) = unsafe { (handle::<QueryPool>(pool), handle::<Buffer>(dst)) };
    if count == 0 {
        return;
    }
    let src_va = pool.slot_va(first);
    let src_bytes = (u64::from(count) * pool.stride).min(u64::from(u32::MAX)) as u32;
    let dst_va = buf.va + offset;
    let dst_bytes = (buf.va + buf.size)
        .saturating_sub(dst_va)
        .min(u64::from(u32::MAX)) as u32;
    let push = [
        count,
        pool.kind_code(),
        flags,
        (pool.stride / 4) as u32,
        (stride / 4) as u32,
        pool.rbs,
    ];
    dispatch_query_copy(c, src_va, src_bytes, dst_va, dst_bytes, push);
}

#[cfg(test)]
mod tests {
    use core::ptr::{null, null_mut};

    use stel_core::error::Error;
    use stel_core::iface::{
        Blocks, Engine, IndirectBuffer, Interface, MemType, Memory, MemoryKind, Queue as CoreQueue,
    };
    use stel_core::props::DeviceProps;

    use super::*;
    use crate::Shared;
    use crate::cmd::{
        allocate_command_buffers, begin_command_buffer, cmd_execute_commands, create_command_pool,
        destroy_command_pool, end_command_buffer, ended,
    };
    use crate::device::Device;
    use crate::draw::Rendering;
    use crate::handle::{drop_dispatchable, new_dispatchable};
    use crate::vk_defs::{
        VK_COMMAND_BUFFER_LEVEL_PRIMARY, VK_COMMAND_BUFFER_LEVEL_SECONDARY,
        VK_COMMAND_BUFFER_USAGE_RENDER_PASS_CONTINUE_BIT, VkCommandBufferAllocateInfo,
        VkCommandBufferBeginInfo, VkCommandBufferInheritanceInfo, VkCommandPool,
        VkCommandPoolCreateInfo, zeroed,
    };

    struct MemCard {
        props: DeviceProps,
        bufs: Vec<Vec<u8>>,
    }

    impl Interface for MemCard {
        fn props(&self) -> &DeviceProps {
            &self.props
        }
        fn free_vram(&mut self) -> u64 {
            1 << 24
        }
        fn alloc(&mut self, bytes: u64, _b: Blocks, _m: MemType) -> Result<Memory, Error> {
            let mut buf = vec![0u8; bytes as usize];
            let cpu = buf.as_mut_ptr();
            let handle = self.bufs.len() as u64 + 1;
            let va = 0x10000 + handle * 0x10_0000;
            self.bufs.push(buf);
            Ok(Memory {
                va,
                bytes,
                cpu,
                handle,
                kind: MemoryKind::Vram,
            })
        }
        fn free(&mut self, _mem: Memory) -> Result<(), Error> {
            Ok(())
        }
        fn create_queue(&mut self, _engine: Engine) -> Result<CoreQueue, Error> {
            unreachable!()
        }
        fn destroy_queue(&mut self, _queue: CoreQueue) -> Result<(), Error> {
            Ok(())
        }
        fn submit(&mut self, _queue: &CoreQueue, _ibs: &[IndirectBuffer]) -> Result<u64, Error> {
            Ok(1)
        }
        fn wait(&mut self, _queue: &CoreQueue, _value: u64, _ns: u64) -> Result<bool, Error> {
            Ok(true)
        }
        fn flush_hdp(&mut self) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    fn timestamp_in_continuing_secondary_writes_one_query_per_view() {
        let card = MemCard {
            props: DeviceProps::new(),
            bufs: Vec::new(),
        };
        let dev = new_dispatchable(Device::new(Arc::new(
            Shared::from_card(crate::Card {
                calls: Box::new(card),
                sleep: None,
            })
            .unwrap(),
        )));

        let mut qci: VkQueryPoolCreateInfo = zeroed();
        qci.queryType = VK_QUERY_TYPE_TIMESTAMP;
        qci.queryCount = 4;
        let mut qpool: VkQueryPool = 0;
        let mut cpci: VkCommandPoolCreateInfo = zeroed();
        cpci.queueFamilyIndex = 0;
        let mut cpool: VkCommandPool = 0;
        let mut primary: VkCommandBuffer = null_mut();
        let mut secondary: VkCommandBuffer = null_mut();
        // SAFETY: valid Vulkan objects owned by this test.
        unsafe {
            assert_eq!(create_query_pool(dev, &qci, null(), &mut qpool), VK_SUCCESS);
            assert_eq!(
                create_command_pool(dev, &cpci, null(), &mut cpool),
                VK_SUCCESS
            );
            let mut ai: VkCommandBufferAllocateInfo = zeroed();
            ai.commandPool = cpool;
            ai.commandBufferCount = 1;
            ai.level = VK_COMMAND_BUFFER_LEVEL_PRIMARY;
            assert_eq!(allocate_command_buffers(dev, &ai, &mut primary), VK_SUCCESS);
            ai.level = VK_COMMAND_BUFFER_LEVEL_SECONDARY;
            assert_eq!(
                allocate_command_buffers(dev, &ai, &mut secondary),
                VK_SUCCESS
            );

            let inh: VkCommandBufferInheritanceInfo = zeroed();
            let mut bi: VkCommandBufferBeginInfo = zeroed();
            bi.flags = VK_COMMAND_BUFFER_USAGE_RENDER_PASS_CONTINUE_BIT;
            bi.pInheritanceInfo = &inh;
            assert_eq!(begin_command_buffer(secondary, &bi), VK_SUCCESS);
            cmd_write_timestamp(secondary, 0, qpool, 0);
            assert_eq!(end_command_buffer(secondary), VK_SUCCESS);

            let pbi: VkCommandBufferBeginInfo = zeroed();
            assert_eq!(begin_command_buffer(primary, &pbi), VK_SUCCESS);
            cb(primary).state.rendering = Some(Rendering {
                colors: [None; 8],
                depth: None,
                resolves: [None; 10],
                area: zeroed(),
                layers: 1,
                view_mask: 0b111,
            });
            cmd_execute_commands(primary, 1, &secondary);
            cb(primary).state.rendering = None;
            assert_eq!(end_command_buffer(primary), VK_SUCCESS);

            let e = ended(primary).expect("ended primary");
            e.queued();
            let track = &handle::<QueryPool>(qpool).track;
            let pending: Vec<u32> = track
                .slots
                .lock()
                .unwrap()
                .iter()
                .map(|s| s.pending)
                .collect();
            e.abandoned();
            drop(e);
            assert_eq!(
                pending,
                vec![1, 1, 1],
                "expected 3 views' timestamps tracked"
            );

            destroy_command_pool(dev, cpool, null());
            destroy_query_pool(dev, qpool, null());
            drop_dispatchable::<Device>(dev);
        }
    }
}
