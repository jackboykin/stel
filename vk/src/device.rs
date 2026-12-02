use core::ffi::c_void;
use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use stel_compiler::{PixelTailKey, compile_pixel_tail};
use stel_core::error::{Error, ErrorKind};
use stel_core::gc::v12_0_surface::{Dim, Surface, Tiling, layout};
use stel_core::iface::{Blocks, Engine, IndirectBuffer, MemType, Queue as CoreQueue};
use stel_core::pm4::Pm4Builder;

use super::cmd::CommandBuffer;
use super::handle::{
    dispatchable, drop_dispatchable, drop_handle, handle, new_dispatchable, new_handle,
};
use super::instance::find_in_chain;
use super::internal::COPIES;
use super::memory::{Chunk, Heap, PAGE, write_words};
use super::physical::{PhysicalDevice, SHARE_HANDLES};
use super::shader::{ComputePipeline, GraphicsPipeline, upload_code};
use super::sync::{Fence, Semaphore};
use super::view::Borders;
use super::vk_defs::{
    VK_ERROR_DEVICE_LOST, VK_ERROR_INITIALIZATION_FAILED, VK_ERROR_INVALID_EXTERNAL_HANDLE,
    VK_ERROR_OUT_OF_DEVICE_MEMORY, VK_ERROR_TOO_MANY_OBJECTS, VK_ERROR_UNKNOWN,
    VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT, VK_PEER_MEMORY_FEATURE_COPY_DST_BIT,
    VK_PEER_MEMORY_FEATURE_COPY_SRC_BIT, VK_PEER_MEMORY_FEATURE_GENERIC_DST_BIT,
    VK_PEER_MEMORY_FEATURE_GENERIC_SRC_BIT, VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_IMPORT_MEMORY_FD_INFO_KHR, VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO,
    VK_SUCCESS, VK_TIMEOUT, VkAllocationCallbacks, VkDevice, VkDeviceCreateInfo, VkDeviceMemory,
    VkDeviceMemoryOpaqueCaptureAddressInfo, VkDeviceQueueInfo2, VkDeviceSize,
    VkExportMemoryAllocateInfo, VkExternalMemoryHandleTypeFlagBits, VkFence,
    VkImportMemoryFdInfoKHR, VkMappedMemoryRange, VkMemoryAllocateInfo, VkMemoryFdPropertiesKHR,
    VkMemoryGetFdInfoKHR, VkMemoryMapFlags, VkPeerMemoryFeatureFlags, VkPhysicalDevice, VkQueue,
    VkResult, VkSubmitInfo, VkSubmitInfo2, VkTimelineSemaphoreSubmitInfo,
};
use super::{Shared, advert, preamble, report};

pub(crate) struct CachedTail {
    pub va: u64,
    pub _code: Chunk,
    pub num_vgprs: u32,
}

#[derive(Default)]
pub(crate) struct InternalPipelines {
    pub clear_gfx: Option<Box<GraphicsPipeline>>,
    pub copies: [Option<Box<ComputePipeline>>; COPIES],
}

pub(crate) struct Device {
    pub shared: Arc<Shared>,
    pub heap: Mutex<Heap>,
    pub queue: VkQueue,
    pub rings: OnceLock<(Chunk, u32)>,
    pub pixel_tails: Mutex<HashMap<PixelTailKey, CachedTail>>,
    pub internal: Mutex<InternalPipelines>,
    pub borders: Mutex<Borders>,
}

/// Give the queue its rings and run its preamble, before anything else is
/// submitted. The rings stay for the device's life; the temporary preamble IB
/// is freed once it finishes so it holds no memory or address space afterward.
fn start_queue(dev: &Device) -> Result<(), VkResult> {
    let gc = dev.shared.props.gc;
    let ring_info = preamble::rings(&gc);
    let rings = dev.alloc(ring_info.bytes, 64 << 10)?;
    let rings_va = rings.va;
    dev.rings
        .set((rings, ring_info.bytes as u32))
        .map_err(|_| VK_ERROR_INITIALIZATION_FAILED)?;
    let borders = dev.alloc(Borders::BYTES, PAGE)?;
    let borders_va = borders.va;
    dev.borders.lock().unwrap_or_else(|e| e.into_inner()).table = Some(borders);
    let words = preamble::build(&preamble::Env {
        gc,
        rings_va,
        borders_va,
    })
    .map_err(|e| {
        report("building the queue preamble", &e);
        VK_ERROR_INITIALIZATION_FAILED
    })?;
    let ib = dev.alloc((words.len() * 4) as u64, PAGE)?;
    // SAFETY: `ib` holds `words.len() * 4` bytes of live VRAM.
    unsafe { write_words(ib.cpu, &words) };
    super::cmd::dump_ib(&words);
    let seq = match dev.queue().submit(&[IndirectBuffer {
        va: ib.va,
        dwords: words.len() as u32,
    }]) {
        Ok(s) => s,
        Err(r) => {
            dev.free(ib);
            return Err(r);
        }
    };
    if !dev.queue().wait(seq, u64::MAX)? {
        return Err(VK_ERROR_DEVICE_LOST);
    }
    dev.free(ib);

    let mut words = [0u32; 32];
    let mut p = Pm4Builder::new(&mut words);
    p.graphics_barrier().map_err(|e| {
        report("building the drain", &e);
        VK_ERROR_INITIALIZATION_FAILED
    })?;
    let drain = dev.alloc((p.dwords().len() * 4) as u64, PAGE)?;
    // SAFETY: `drain` holds the barrier's words; it lives as the device does.
    unsafe { write_words(drain.cpu, p.dwords()) };
    dev.queue()
        .drain
        .set(IndirectBuffer {
            va: drain.va,
            dwords: p.dwords().len() as u32,
        })
        .map_err(|_| VK_ERROR_INITIALIZATION_FAILED)
}

pub(crate) struct Queue {
    pub shared: Arc<Shared>,
    pub handle: CoreQueue,
    last_seq: AtomicU64,
    /// A buffer holding one barrier as `vkCmdPipelineBarrier` makes it of
    /// every stage, which a submission that waits on a semaphore runs first.
    drain: OnceLock<IndirectBuffer>,
}

impl Device {
    pub(crate) fn heap(&self) -> MutexGuard<'_, Heap> {
        self.heap.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn queue(&self) -> &Queue {
        // SAFETY: the device's queue lives as long as the device.
        unsafe { dispatchable::<Queue>(self.queue) }
    }

    /// Memory the gpu reaches through its l2, as all its work's should.
    pub(crate) fn alloc(&self, bytes: u64, align: u64) -> Result<Chunk, VkResult> {
        self.alloc_as(bytes, align, MemType::Nc)
    }

    /// Memory the gpu reaches around its l2: a word the cpu and the gpu
    /// pass to each other while work runs, which an l2 line would hide
    /// from the one that did not write it (`Interface::alloc`).
    pub(crate) fn alloc_uncached(&self, bytes: u64, align: u64) -> Result<Chunk, VkResult> {
        self.alloc_as(bytes, align, MemType::Uc)
    }

    fn alloc_as(&self, bytes: u64, align: u64, mtype: MemType) -> Result<Chunk, VkResult> {
        let mut card = self.shared.card();
        self.heap()
            .alloc(&mut **card, bytes, align, mtype)
            .map_err(|e| {
                report("allocating device memory", &e);
                VK_ERROR_OUT_OF_DEVICE_MEMORY
            })
    }

    pub(crate) fn free(&self, chunk: Chunk) {
        let mut card = self.shared.card();
        if let Err(e) = self.heap().free(&mut **card, chunk) {
            report("freeing device memory", &e);
        }
    }

    pub(crate) fn pixel_tail(&self, key: PixelTailKey) -> Result<(u64, u32), Error> {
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
    pub(crate) fn make_host_writes_visible(&self) {
        if let Err(e) = self.shared.card().flush_hdp() {
            report("flushing host writes", &e);
        }
    }

    pub(crate) fn completed(&self) -> u64 {
        self.handle.completed()
    }

    pub(crate) fn wait(&self, seq: u64, timeout_ns: u64) -> Result<bool, VkResult> {
        if seq == 0 || self.completed() >= seq {
            return Ok(true);
        }
        self.shared
            .card()
            .wait(&self.handle, seq, timeout_ns)
            .map_err(|e| {
                report("waiting on the queue", &e);
                VK_ERROR_DEVICE_LOST
            })
    }

    pub(crate) fn wait_idle(&self) -> Result<(), VkResult> {
        self.wait(self.last_seq.load(Ordering::Acquire), u64::MAX)
            .map(|_| ())
    }

    fn submit(&self, ibs: &[IndirectBuffer]) -> Result<u64, VkResult> {
        let seq = self.shared.card().submit(&self.handle, ibs).map_err(|e| {
            report("submitting", &e);
            // A host that does not take the work has lost nothing.
            if e.kind == ErrorKind::Unsupported {
                VK_ERROR_UNKNOWN
            } else {
                VK_ERROR_DEVICE_LOST
            }
        })?;
        self.last_seq.fetch_max(seq, Ordering::Relaxed);
        Ok(seq)
    }
}

pub(crate) unsafe extern "system" fn create_device(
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
    let handle = match shared.card().create_queue(Engine::Graphics) {
        Ok(q) => q,
        Err(e) => {
            report("creating the queue", &e);
            return VK_ERROR_INITIALIZATION_FAILED;
        }
    };
    let queue = new_dispatchable(Queue {
        shared: Arc::clone(&shared),
        handle,
        last_seq: AtomicU64::new(0),
        drain: OnceLock::new(),
    });
    let device = Device {
        shared,
        heap: Mutex::new(Heap::default()),
        queue,
        rings: OnceLock::new(),
        pixel_tails: Mutex::new(HashMap::new()),
        internal: Mutex::new(InternalPipelines::default()),
        borders: Mutex::new(Borders::default()),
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

pub(crate) unsafe extern "system" fn destroy_device(
    h: VkDevice,
    _alloc: *const VkAllocationCallbacks,
) {
    if h.is_null() {
        return;
    }
    // SAFETY: this driver's device; the application has no work in flight.
    unsafe {
        let dev = dispatchable::<Device>(h);
        let q = dev.queue().handle;
        let mut card = dev.shared.card();
        if let Err(e) = card.destroy_queue(q) {
            // If the queue hung and MES could not unmap it, skip per-block
            // `heap.release` (which would call `mes.suspend_gang` on each
            // block) so `Opened::drop` halts MES and CP immediately.
            report("destroying the queue", &e);
        } else {
            if let Some((rings, _)) = dev.rings.take()
                && let Err(e) = dev.heap().free(&mut **card, rings)
            {
                report("freeing the geometry rings", &e);
            }
            dev.heap().release(&mut **card);
        }
        drop(card);
        drop_dispatchable::<Queue>(dev.queue);
        drop_dispatchable::<Device>(h);
    }
}

pub(crate) unsafe extern "system" fn get_device_queue(
    h: VkDevice,
    _family: u32,
    _index: u32,
    out: *mut VkQueue,
) {
    // SAFETY: this driver's device; valid out pointer.
    unsafe { *out = dispatchable::<Device>(h).queue };
}

pub(crate) unsafe extern "system" fn get_device_queue2(
    h: VkDevice,
    _info: *const VkDeviceQueueInfo2,
    out: *mut VkQueue,
) {
    // SAFETY: this driver's device; no queue is protected, so the one
    // queue is the only one asked for.
    unsafe { *out = dispatchable::<Device>(h).queue };
}

/// One device in its group: it reaches its own memory every way.
pub(crate) unsafe extern "system" fn get_peer_memory_features(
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

pub(crate) unsafe extern "system" fn allocate_memory(
    h: VkDevice,
    info: *const VkMemoryAllocateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkDeviceMemory,
) -> VkResult {
    // SAFETY: this driver's device; valid info chain and out pointer.
    unsafe {
        let dev = dispatchable::<Device>(h);
        let next = (*info).pNext as *mut c_void;
        let import = find_in_chain(next, VK_STRUCTURE_TYPE_IMPORT_MEMORY_FD_INFO_KHR)
            .map(|i| &*i.cast::<VkImportMemoryFdInfoKHR>())
            .filter(|i| i.handleType != 0);
        let export = find_in_chain(next, VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO)
            .is_some_and(|e| (*e.cast::<VkExportMemoryAllocateInfo>()).handleTypes != 0);
        let chunk = match import {
            Some(i) if i.handleType & !SHARE_HANDLES != 0 => Err(VK_ERROR_INVALID_EXTERNAL_HANDLE),
            Some(i) => dev.accept(i.fd),
            None if export => dev.alloc_shared((*info).allocationSize),
            None => dev.alloc((*info).allocationSize, max_resource_align()),
        };
        match chunk {
            Ok(chunk) => {
                *out = new_handle(chunk);
                VK_SUCCESS
            }
            Err(r) => r,
        }
    }
}

impl Device {
    /// Memory another process may map, in adjacent blocks of its own: any
    /// of it may become a surface the display scans out.
    fn alloc_shared(&self, bytes: u64) -> Result<Chunk, VkResult> {
        let mem = self
            .shared
            .card()
            .alloc(bytes, Blocks::Adjacent, MemType::Nc);
        mem.map(Chunk::shared).map_err(|e| {
            report("allocating shareable memory", &e);
            VK_ERROR_OUT_OF_DEVICE_MEMORY
        })
    }

    /// The memory another process shared as `fd`, which this takes on
    /// success.
    fn accept(&self, fd: i32) -> Result<Chunk, VkResult> {
        let mem = self.shared.card().accept(fd as u32 as u64);
        mem.map(Chunk::shared).map_err(|e| {
            if e.kind != ErrorKind::Unsupported {
                report("importing memory", &e);
            }
            match e.kind {
                ErrorKind::OutOfVram => VK_ERROR_OUT_OF_DEVICE_MEMORY,
                _ => VK_ERROR_INVALID_EXTERNAL_HANDLE,
            }
        })
    }
}

pub(crate) unsafe extern "system" fn get_memory_fd(
    h: VkDevice,
    info: *const VkMemoryGetFdInfoKHR,
    fd: *mut i32,
) -> VkResult {
    // SAFETY: this driver's device and memory; valid pointers.
    unsafe {
        let Some(mem) = handle::<Chunk>((*info).memory).shared_memory().copied() else {
            eprintln!("[stel-vk] getting a memory fd: the memory was not made shareable");
            return VK_ERROR_TOO_MANY_OBJECTS;
        };
        match dispatchable::<Device>(h).shared.card().share(&mem) {
            Ok(name) => {
                *fd = name as i32;
                VK_SUCCESS
            }
            Err(e) => {
                report("sharing memory", &e);
                VK_ERROR_TOO_MANY_OBJECTS
            }
        }
    }
}

/// Any dma-buf this driver can import is in the one memory type.
pub(crate) unsafe extern "system" fn get_memory_fd_properties(
    h: VkDevice,
    ty: VkExternalMemoryHandleTypeFlagBits,
    fd: i32,
    out: *mut VkMemoryFdPropertiesKHR,
) -> VkResult {
    if ty != VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT {
        return VK_ERROR_INVALID_EXTERNAL_HANDLE;
    }
    // SAFETY: this driver's device, and a valid out pointer.
    unsafe {
        let dev = dispatchable::<Device>(h);
        if !dev.shared.card().accepts(fd as u32 as u64) {
            return VK_ERROR_INVALID_EXTERNAL_HANDLE;
        }
        (*out).memoryTypeBits = 1;
    }
    VK_SUCCESS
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

pub(crate) unsafe extern "system" fn free_memory(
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
pub(crate) unsafe extern "system" fn get_device_memory_commitment(
    _h: VkDevice,
    _mem: VkDeviceMemory,
    out: *mut VkDeviceSize,
) {
    // SAFETY: valid out pointer.
    unsafe { *out = 0 };
}

pub(crate) unsafe extern "system" fn get_device_memory_opaque_capture_address(
    _h: VkDevice,
    info: *const VkDeviceMemoryOpaqueCaptureAddressInfo,
) -> u64 {
    // SAFETY: valid info naming this driver's memory.
    unsafe { handle::<Chunk>((*info).memory).va }
}

pub(crate) unsafe extern "system" fn map_memory(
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

pub(crate) unsafe extern "system" fn unmap_memory(_h: VkDevice, _mem: VkDeviceMemory) {}

/// The heap is coherent: cpu writes reach the gpu through the hdp flush every
/// submission makes, and gpu writes are written back by its fence.
pub(crate) unsafe extern "system" fn flush_mapped_ranges(
    _h: VkDevice,
    _n: u32,
    _r: *const VkMappedMemoryRange,
) -> VkResult {
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn queue_submit(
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

        // Work after a semaphore's signal runs after the work before it, which
        // consecutive submissions on one ring do not: the cp starts the next
        // before the last has finished (`radv_queue.c`, the full flush
        // preamble for a submission that waits).
        let mut ibs = Vec::with_capacity(1 + s.commandBufferCount as usize);
        if s.waitSemaphoreCount > 0 {
            ibs.extend(queue.drain.get().copied());
        }
        for i in 0..s.commandBufferCount as usize {
            let cb = dispatchable::<CommandBuffer>(*s.pCommandBuffers.add(i));
            let Some((va, dwords)) = cb.ib() else {
                continue;
            };
            ibs.push(IndirectBuffer { va, dwords });
        }
        let seq = queue.submit(&ibs)?;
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

pub(crate) unsafe extern "system" fn queue_submit2(
    q: VkQueue,
    count: u32,
    submits: *const VkSubmitInfo2,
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
        // SAFETY: valid submit info naming this driver's objects.
        match unsafe { submit_one2(queue, s) } {
            Ok(seq) => last = seq,
            Err(r) => return r,
        }
    }
    if fence != 0 {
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
/// `s` is a valid VkSubmitInfo2 naming this driver's objects.
unsafe fn submit_one2(queue: &Queue, s: &VkSubmitInfo2) -> Result<u64, VkResult> {
    // SAFETY: per the contract above.
    unsafe {
        for i in 0..s.waitSemaphoreInfoCount as usize {
            let w = &*s.pWaitSemaphoreInfos.add(i);
            handle::<Semaphore>(w.semaphore).gpu_wait(Some(w.value))?;
        }
        let mut ibs = Vec::with_capacity(1 + s.commandBufferInfoCount as usize);
        if s.waitSemaphoreInfoCount > 0 {
            ibs.extend(queue.drain.get().copied());
        }
        for i in 0..s.commandBufferInfoCount as usize {
            let cbi = &*s.pCommandBufferInfos.add(i);
            let cb = dispatchable::<CommandBuffer>(cbi.commandBuffer);
            if let Some((va, dwords)) = cb.ib() {
                ibs.push(IndirectBuffer { va, dwords });
            }
        }
        let seq = queue.submit(&ibs)?;
        for i in 0..s.commandBufferInfoCount as usize {
            let cbi = &*s.pCommandBufferInfos.add(i);
            dispatchable::<CommandBuffer>(cbi.commandBuffer).submitted(seq);
        }
        for i in 0..s.signalSemaphoreInfoCount as usize {
            let sig = &*s.pSignalSemaphoreInfos.add(i);
            handle::<Semaphore>(sig.semaphore).signal_at(Some(sig.value), seq);
        }
        Ok(seq)
    }
}

pub(crate) unsafe extern "system" fn queue_wait_idle(q: VkQueue) -> VkResult {
    // SAFETY: this driver's queue.
    let queue = unsafe { dispatchable::<Queue>(q) };
    let last = queue.last_seq.load(Ordering::Relaxed);
    match queue.wait(last, u64::MAX) {
        Ok(true) => VK_SUCCESS,
        Ok(false) => VK_TIMEOUT,
        Err(r) => r,
    }
}

pub(crate) unsafe extern "system" fn device_wait_idle(h: VkDevice) -> VkResult {
    // SAFETY: this driver's device.
    unsafe { queue_wait_idle(dispatchable::<Device>(h).queue) }
}
