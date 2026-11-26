//! Devices, their one queue, device memory, and submission.
//!
//! There is one kind of queue: a mes gfx queue whose ring the
//! driver writes itself. A submission puts one indirect-buffer packet per
//! command buffer on the ring; the ring ends it with a fence write of its
//! sequence number, which fences and semaphores are expressed in.

use core::ffi::c_void;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use stel_compiler::{PixelTailKey, compile_pixel_tail};
use stel_core::error::{Error, ErrorKind};
use stel_core::gc::v12_0_surface::{Dim, Surface, Tiling, layout};
use stel_core::pm4::{Pm4Builder, QueueMap, Ring};

use super::cmd::CommandBuffer;
use super::handle::{
    dispatchable, drop_dispatchable, drop_handle, handle, new_dispatchable, new_handle,
};
use super::instance::find_in_chain;
use super::internal::COPIES;
use super::memory::{Chunk, Heap, PAGE};
use super::physical::PhysicalDevice;
use super::preamble;
use super::shader::{ComputePipeline, GraphicsPipeline, upload_code};
use super::sync::{Fence, Semaphore};
use super::vk_defs::*;
use super::{Shared, advert, report};

/// How long a submission waits for room on a full ring before giving up.
const RING_FULL_WAIT_NS: u64 = 5_000_000_000;

pub struct CachedTail {
    pub va: u64,
    pub _code: Chunk,
    pub num_vgprs: u32,
}

#[derive(Default)]
pub struct InternalPipelines {
    pub clear_gfx: Option<Box<GraphicsPipeline>>,
    pub copies: [Option<Box<ComputePipeline>>; COPIES],
}

pub struct Device {
    pub shared: Arc<Shared>,
    pub heap: Mutex<Heap>,
    pub queue: VkQueue,
    pub rings: OnceLock<(u64, u32)>,
    pub pixel_tails: Mutex<HashMap<PixelTailKey, CachedTail>>,
    pub internal: Mutex<InternalPipelines>,
}

/// Give the queue its rings and run its preamble, before anything else is
/// submitted. The rings stay for the device's life; destroying the device
/// releases them with the rest of its memory.
fn start_queue(dev: &Device) -> Result<(), VkResult> {
    let gc = dev.shared.props.gc;
    let ring_info = preamble::rings(&gc);
    let rings = dev.alloc(ring_info.bytes, 64 << 10)?;
    let _ = dev.rings.set((rings.va, ring_info.bytes as u32));
    let words = preamble::build(&preamble::Env {
        gc,
        rings_va: rings.va,
    })
    .map_err(|e| {
        report("building the queue preamble", &e);
        VK_ERROR_INITIALIZATION_FAILED
    })?;
    super::cmd::dump_ib(&words);
    dev.queue().submit(&words).map(drop)
}

pub struct Queue {
    pub shared: Arc<Shared>,
    pub map: QueueMap,
    pub ring: Mutex<Ring>,
}

impl Device {
    pub fn heap(&self) -> MutexGuard<'_, Heap> {
        self.heap.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn queue(&self) -> &Queue {
        // SAFETY: the device's queue lives as long as the device.
        unsafe { dispatchable::<Queue>(self.queue) }
    }

    pub fn alloc(&self, bytes: u64, align: u64) -> Result<Chunk, VkResult> {
        let mut card = self.shared.card();
        self.heap().alloc(&mut **card, bytes, align).map_err(|e| {
            report("allocating device memory", &e);
            VK_ERROR_OUT_OF_DEVICE_MEMORY
        })
    }

    pub fn free(&self, chunk: Chunk) {
        let mut card = self.shared.card();
        if let Err(e) = self.heap().free(&mut **card, chunk) {
            report("freeing device memory", &e);
        }
    }

    pub fn pixel_tail(&self, key: PixelTailKey) -> Result<(u64, u32), Error> {
        let mut cache = self.pixel_tails.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = cache.get(&key) {
            return Ok((t.va, t.num_vgprs));
        }
        let tail = compile_pixel_tail(&key).map_err(|e| {
            eprintln!("[stel-vk] compiler (pixel tail): {e}");
            ErrorKind::Unsupported.at("compiling pixel export tail", 0u8, 0u8)
        })?;
        let chunk = upload_code(self, &tail.code)
            .map_err(|_| ErrorKind::OutOfMemory.at("uploading pixel export tail", 0u8, 0u8))?;
        let va = chunk.va;
        let num_vgprs = tail.num_vgprs;
        cache.insert(
            key,
            CachedTail {
                va,
                _code: chunk,
                num_vgprs,
            },
        );
        Ok((va, num_vgprs))
    }
}

impl Queue {
    pub fn ring(&self) -> MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Make host writes to device memory reach the gpu now, as each
    /// submission does: the hdp flush (`Ring::submit`).
    pub fn make_host_writes_visible(&self) {
        let ring = self.ring();
        // SAFETY: the flush register's view lives with the queue.
        unsafe {
            core::ptr::write_volatile(ring.map().hdp_flush, 0);
            core::ptr::read_volatile(ring.map().hdp_flush);
        }
    }

    pub fn completed(&self) -> u64 {
        self.ring().completed()
    }

    pub fn wait(&self, seq: u64, timeout_ns: u64) -> Result<bool, VkResult> {
        if seq == 0 || self.completed() >= seq {
            return Ok(true);
        }
        self.shared
            .card()
            .wait(&self.map, seq, timeout_ns)
            .map_err(|e| {
                report("waiting on the queue", &e);
                VK_ERROR_DEVICE_LOST
            })
    }

    /// Put `packets` on the ring, waiting for room if it is full.
    fn submit(&self, packets: &[u32]) -> Result<u64, VkResult> {
        let mut ring = self.ring();
        loop {
            match ring.submit(packets) {
                Ok(seq) => return Ok(seq),
                Err(e) if e.kind == ErrorKind::QueueFull => {
                    let next = ring.completed() + 1;
                    drop(ring);
                    if !self.wait(next, RING_FULL_WAIT_NS)? {
                        report("waiting for ring space", &e);
                        return Err(VK_ERROR_DEVICE_LOST);
                    }
                    ring = self.ring();
                }
                Err(e) => {
                    report("submitting", &e);
                    return Err(VK_ERROR_DEVICE_LOST);
                }
            }
        }
    }
}

pub unsafe extern "system" fn create_device(
    phys: VkPhysicalDevice,
    info: *const VkDeviceCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkDevice,
) -> VkResult {
    // SAFETY: a valid create info.
    if let Some((r, why)) = unsafe { advert::refusal(&*info) } {
        eprintln!("[stel-vk] vkCreateDevice: {why}");
        return r;
    }
    // SAFETY: this driver's physical device.
    let shared = Arc::clone(&unsafe { dispatchable::<PhysicalDevice>(phys) }.shared);
    let map = match shared.card().create_queue() {
        Ok(m) => m,
        Err(e) => {
            report("creating the queue", &e);
            return VK_ERROR_INITIALIZATION_FAILED;
        }
    };
    let queue = new_dispatchable(Queue {
        shared: Arc::clone(&shared),
        map,
        ring: Mutex::new(Ring::new(map)),
    });
    let device = Device {
        shared,
        heap: Mutex::new(Heap::default()),
        queue,
        rings: OnceLock::new(),
        pixel_tails: Mutex::new(HashMap::new()),
        internal: Mutex::new(InternalPipelines::default()),
    };
    let h = new_dispatchable(device);
    // SAFETY: just made.
    if let Err(r) = start_queue(unsafe { dispatchable::<Device>(h) }) {
        // SAFETY: as above; nothing has run on the queue that needs waiting.
        unsafe { destroy_device(h, core::ptr::null()) };
        return r;
    }
    // SAFETY: valid out pointer.
    unsafe { *out = h };
    VK_SUCCESS
}

pub unsafe extern "system" fn destroy_device(h: VkDevice, _alloc: *const VkAllocationCallbacks) {
    if h.is_null() {
        return;
    }
    // SAFETY: this driver's device; the application has no work in flight.
    unsafe {
        let dev = dispatchable::<Device>(h);
        let map = dev.queue().map;
        let mut card = dev.shared.card();
        if let Err(e) = card.destroy_queue(map) {
            // If the queue hung and MES could not unmap it, skip per-block
            // `heap.release` (which would call `mes.suspend_gang` on each
            // block) so `Opened::drop` halts MES and CP immediately.
            report("destroying the queue", &e);
        } else {
            dev.heap().release(&mut **card);
        }
        drop(card);
        drop_dispatchable::<Queue>(dev.queue);
        drop_dispatchable::<Device>(h);
    }
}

pub unsafe extern "system" fn get_device_queue(
    h: VkDevice,
    _family: u32,
    _index: u32,
    out: *mut VkQueue,
) {
    // SAFETY: this driver's device; valid out pointer.
    unsafe { *out = dispatchable::<Device>(h).queue };
}

pub unsafe extern "system" fn get_device_queue2(
    h: VkDevice,
    _info: *const VkDeviceQueueInfo2,
    out: *mut VkQueue,
) {
    // SAFETY: this driver's device; no queue is protected, so the one
    // queue is the only one asked for.
    unsafe { *out = dispatchable::<Device>(h).queue };
}

/// One device in its group: it reaches its own memory every way.
pub unsafe extern "system" fn get_peer_memory_features(
    _h: VkDevice,
    _heap: u32,
    _local: u32,
    _remote: u32,
    out: *mut VkPeerMemoryFeatureFlags,
) {
    // SAFETY: valid out pointer.
    unsafe {
        *out = VK_PEER_MEMORY_FEATURE_COPY_SRC_BIT
            | VK_PEER_MEMORY_FEATURE_COPY_DST_BIT
            | VK_PEER_MEMORY_FEATURE_GENERIC_SRC_BIT
            | VK_PEER_MEMORY_FEATURE_GENERIC_DST_BIT
    };
}

pub unsafe extern "system" fn allocate_memory(
    h: VkDevice,
    info: *const VkMemoryAllocateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkDeviceMemory,
) -> VkResult {
    // SAFETY: this driver's device; valid info and out pointer.
    unsafe {
        // No handle type is offered, so nothing can be imported, nor
        // allocated for export.
        let next = (*info).pNext as *mut c_void;
        let import = find_in_chain(next, VK_STRUCTURE_TYPE_IMPORT_MEMORY_FD_INFO_KHR)
            .is_some_and(|i| (*i.cast::<VkImportMemoryFdInfoKHR>()).handleType != 0);
        let export = find_in_chain(next, VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO)
            .is_some_and(|e| (*e.cast::<VkExportMemoryAllocateInfo>()).handleTypes != 0);
        if import || export {
            eprintln!("[stel-vk] allocating memory: no external handle type is offered");
            return VK_ERROR_INVALID_EXTERNAL_HANDLE;
        }
        match dispatchable::<Device>(h).alloc((*info).allocationSize, max_resource_align()) {
            Ok(chunk) => {
                *out = new_handle(chunk);
                VK_SUCCESS
            }
            Err(r) => r,
        }
    }
}

/// The largest alignment any resource asks of its memory: a bind offset is
/// relative to the allocation, so the allocation starts on it. That is one
/// swizzle block of a tiled image.
fn max_resource_align() -> u64 {
    let one = Surface {
        tiling: Tiling::Swizzle64K2d,
        dim: Dim::D2,
        bpe: 4,
        samples: 1,
        width: 1,
        height: 1,
        layers: 1,
        levels: 1,
    };
    layout(one).map_or(PAGE, |l| l.align.max(PAGE))
}

/// No allocation is exportable (`allocate_memory`), so there is never a
/// handle to give.
pub unsafe extern "system" fn get_memory_fd(
    _h: VkDevice,
    _info: *const VkMemoryGetFdInfoKHR,
    _fd: *mut i32,
) -> VkResult {
    eprintln!("[stel-vk] getting a memory fd: no external handle type is offered");
    VK_ERROR_TOO_MANY_OBJECTS
}

/// No handle type is offered, so no fd names memory this device can use.
pub unsafe extern "system" fn get_memory_fd_properties(
    _h: VkDevice,
    _ty: VkExternalMemoryHandleTypeFlagBits,
    _fd: i32,
    _out: *mut VkMemoryFdPropertiesKHR,
) -> VkResult {
    VK_ERROR_INVALID_EXTERNAL_HANDLE
}

pub unsafe extern "system" fn free_memory(
    h: VkDevice,
    mem: VkDeviceMemory,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's device and memory.
    unsafe {
        if let Some(chunk) = drop_handle::<Chunk>(mem) {
            dispatchable::<Device>(h).free(chunk);
        }
    }
}

/// No memory type is lazily allocated, so nothing is committed lazily.
pub unsafe extern "system" fn get_device_memory_commitment(
    _h: VkDevice,
    _mem: VkDeviceMemory,
    out: *mut VkDeviceSize,
) {
    // SAFETY: valid out pointer.
    unsafe { *out = 0 };
}

pub unsafe extern "system" fn map_memory(
    _h: VkDevice,
    mem: VkDeviceMemory,
    offset: VkDeviceSize,
    _size: VkDeviceSize,
    _flags: VkMemoryMapFlags,
    out: *mut *mut c_void,
) -> VkResult {
    // Memory is always mapped: the one heap is host-visible.
    // SAFETY: this driver's memory; valid out pointer.
    unsafe { *out = handle::<Chunk>(mem).cpu.add(offset as usize).cast() };
    VK_SUCCESS
}

pub unsafe extern "system" fn unmap_memory(_h: VkDevice, _mem: VkDeviceMemory) {}

/// The heap is coherent: cpu writes reach the gpu through the hdp flush every
/// submission makes, and gpu writes are written back by its fence.
pub unsafe extern "system" fn flush_mapped_ranges(
    _h: VkDevice,
    _n: u32,
    _r: *const VkMappedMemoryRange,
) -> VkResult {
    VK_SUCCESS
}

pub unsafe extern "system" fn queue_submit(
    q: VkQueue,
    count: u32,
    submits: *const VkSubmitInfo,
    fence: VkFence,
) -> VkResult {
    // SAFETY: this driver's queue; `submits` holds `count` infos.
    let queue = unsafe { dispatchable::<Queue>(q) };
    let submits = if count == 0 {
        &[][..]
    } else {
        unsafe { core::slice::from_raw_parts(submits, count as usize) }
    };
    let mut last = 0;
    for s in submits {
        match unsafe { submit_one(queue, s) } {
            Ok(seq) => last = seq,
            Err(r) => return r,
        }
    }
    if fence != 0 {
        // A fence with nothing before it still needs a sequence number of its own.
        if last == 0 {
            match queue.submit(&[]) {
                Ok(seq) => last = seq,
                Err(r) => return r,
            }
        }
        // SAFETY: this driver's fence.
        unsafe { handle::<Fence>(fence) }.submitted(last);
    }
    VK_SUCCESS
}

/// # Safety
/// `s` is a valid VkSubmitInfo naming this driver's objects.
unsafe fn submit_one(queue: &Queue, s: &VkSubmitInfo) -> Result<u64, VkResult> {
    // SAFETY: per the contract above.
    unsafe {
        let timeline = super::instance::find_in_chain(
            s.pNext as *mut c_void,
            VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO,
        )
        .map(|t| &*t.cast::<VkTimelineSemaphoreSubmitInfo>());
        let wait_values = timeline.map_or(core::ptr::null(), |t| t.pWaitSemaphoreValues);
        for i in 0..s.waitSemaphoreCount as usize {
            let sem = handle::<Semaphore>(*s.pWaitSemaphores.add(i));
            let value = if wait_values.is_null() {
                None
            } else {
                Some(*wait_values.add(i))
            };
            sem.gpu_wait(value)?;
        }

        let mut packets = Vec::with_capacity(4 * s.commandBufferCount as usize);
        for i in 0..s.commandBufferCount as usize {
            let cb = dispatchable::<CommandBuffer>(*s.pCommandBuffers.add(i));
            let mut buf = [0u32; 4];
            let mut pm4 = Pm4Builder::new(&mut buf);
            let Some((va, dwords)) = cb.ib() else {
                continue;
            };
            pm4.indirect_buffer(va, dwords).map_err(|e| {
                report("recording the indirect buffer", &e);
                VK_ERROR_UNKNOWN
            })?;
            packets.extend_from_slice(pm4.dwords());
        }
        let seq = queue.submit(&packets)?;
        for i in 0..s.commandBufferCount as usize {
            dispatchable::<CommandBuffer>(*s.pCommandBuffers.add(i)).submitted(seq);
        }

        let signal_values = timeline.map_or(core::ptr::null(), |t| t.pSignalSemaphoreValues);
        for i in 0..s.signalSemaphoreCount as usize {
            let sem = handle::<Semaphore>(*s.pSignalSemaphores.add(i));
            let value = if signal_values.is_null() {
                None
            } else {
                Some(*signal_values.add(i))
            };
            sem.signal_at(value, seq);
        }
        Ok(seq)
    }
}

pub unsafe extern "system" fn queue_wait_idle(q: VkQueue) -> VkResult {
    // SAFETY: this driver's queue.
    let queue = unsafe { dispatchable::<Queue>(q) };
    let last = queue.ring().next_seq() - 1;
    match queue.wait(last, u64::MAX) {
        Ok(true) => VK_SUCCESS,
        Ok(false) => VK_TIMEOUT,
        Err(r) => r,
    }
}

pub unsafe extern "system" fn device_wait_idle(h: VkDevice) -> VkResult {
    // SAFETY: this driver's device.
    unsafe { queue_wait_idle(dispatchable::<Device>(h).queue) }
}
