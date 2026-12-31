use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use stel_compiler::{PixelTailKey, compile_pixel_tail};
use stel_core::error::{Error, ErrorKind};
use stel_core::gc::v12_0_surface::{Dim, Surface, Tiling, layout};
use stel_core::iface::{Blocks, Engine, IndirectBuffer, MemType, MemoryKind, Queue as CoreQueue};
use stel_core::pm4::{MAX_IBS, Pm4Builder};

use super::cmd::{Ended, ended};
use super::draw::Tail;
use super::gfx12::dispatch::ScratchRing;
use super::gfx12::preamble;
use super::handle::{
    dispatchable, dispatchable_mut, drop_dispatchable, drop_handle, handle, new_dispatchable,
    new_handle, own, slice,
};
use super::instance::chained;
use super::internal::COPIES;
use super::memory::{Chunk, Heap, Kind, PAGE, write_words};
use super::physical::{
    COMPUTE_FAMILY, GRAPHICS_FAMILY, PhysicalDevice, QUEUE_FAMILIES, SHARE_HANDLES, VIDEO_FAMILY,
};
use super::pipeline_cache::PipelineCache;
use super::shader::{ComputePipeline, GraphicsPipeline, refusing, upload_code};
use super::sync::{self, Fence, Lies, Look, Point, Semaphore};
use super::vk_defs::{
    VK_ERROR_DEVICE_LOST, VK_ERROR_INITIALIZATION_FAILED, VK_ERROR_INVALID_EXTERNAL_HANDLE,
    VK_ERROR_MEMORY_MAP_FAILED, VK_ERROR_OUT_OF_DEVICE_MEMORY, VK_ERROR_TOO_MANY_OBJECTS,
    VK_ERROR_UNKNOWN, VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT,
    VK_PEER_MEMORY_FEATURE_COPY_DST_BIT, VK_PEER_MEMORY_FEATURE_COPY_SRC_BIT,
    VK_PEER_MEMORY_FEATURE_GENERIC_DST_BIT, VK_PEER_MEMORY_FEATURE_GENERIC_SRC_BIT, VK_SUCCESS,
    VkAllocationCallbacks, VkCommandBuffer, VkDevice, VkDeviceCreateInfo, VkDeviceMemory,
    VkDeviceMemoryOpaqueCaptureAddressInfo, VkDeviceQueueInfo2, VkDeviceSize,
    VkExportMemoryAllocateInfo, VkExternalMemoryHandleTypeFlagBits, VkFence,
    VkImportMemoryFdInfoKHR, VkMappedMemoryRange, VkMemoryAllocateInfo, VkMemoryFdPropertiesKHR,
    VkMemoryGetFdInfoKHR, VkMemoryMapFlags, VkPeerMemoryFeatureFlags, VkPhysicalDevice, VkQueue,
    VkResult, VkSemaphore, VkSubmitInfo, VkSubmitInfo2, VkTimelineSemaphoreSubmitInfo,
};
use super::{File, Shared, advert};

pub(crate) struct CachedTail {
    pub code: Chunk,
    pub num_vgprs: u32,
}

#[derive(Default)]
pub(crate) struct InternalPipelines {
    pub clear_gfx: Option<Box<GraphicsPipeline>>,
    pub copies: [Option<Box<ComputePipeline>>; COPIES],
}

/// A scratch ring and the bytes each wave has of it. Each recording that
/// names the ring shares it, so its memory goes with the last of them.
struct ScratchSlot {
    chunk: Arc<Chunk>,
    ring: ScratchRing,
    bytes_per_wave: u32,
}

#[derive(Default)]
pub(crate) struct ScratchRings {
    compute: Option<ScratchSlot>,
    graphics: Option<ScratchSlot>,
}

pub struct Device {
    pub shared: Arc<Shared>,
    lost: AtomicBool,
    ended: AtomicBool,
    pub(crate) heap: Mutex<Heap>,
    pub queues: [Option<VkQueue>; QUEUE_FAMILIES],
    pub(crate) rings: OnceLock<(Chunk, u32)>,
    pub(crate) scratch: Mutex<ScratchRings>,
    pub(crate) pixel_tails: Mutex<HashMap<PixelTailKey, CachedTail>>,
    pub(crate) shader_cache: PipelineCache,
    pub(crate) internal: Mutex<InternalPipelines>,
}

impl Device {
    pub(crate) fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            lost: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            heap: Mutex::new(Heap::default()),
            queues: [None; QUEUE_FAMILIES],
            rings: OnceLock::new(),
            scratch: Mutex::new(ScratchRings::default()),
            pixel_tails: Mutex::new(HashMap::new()),
            shader_cache: PipelineCache::empty(),
            internal: Mutex::new(InternalPipelines::default()),
        }
    }

    /// Ensures the compute or graphics scratch ring holds at least
    /// `bytes_per_wave` per wave. Growing allocates a fresh ring; the old one
    /// lasts as long as the recordings that name it, which is why the caller
    /// keeps the memory returned (`ac_shader_util.c:ac_get_scratch_tmpring_size`).
    pub(crate) fn ensure_scratch(
        &self,
        compute: bool,
        bytes_per_wave: u32,
    ) -> Result<Option<(ScratchRing, Arc<Chunk>)>, VkResult> {
        if bytes_per_wave == 0 {
            return Ok(None);
        }
        let mut rings = self.scratch.lock().unwrap_or_else(|e| e.into_inner());
        let slot = if compute {
            &mut rings.compute
        } else {
            &mut rings.graphics
        };
        if let Some(held) = slot
            && held.bytes_per_wave >= bytes_per_wave
        {
            return Ok(Some((held.ring, held.chunk.clone())));
        }
        let gc = self.shared.props.gc;
        let num_se = gc.num_shader_engines.max(1);
        let max_waves_per_se = (32 * gc.max_cu_per_sh * gc.num_shader_arrays_per_se).max(32);
        let vram = self.shared.props.vram_size_bytes;
        let budget = (64u64 << 20).min((vram / 8).max(256 << 10));
        let per_se_wave = u64::from(num_se) * u64::from(bytes_per_wave);
        let min_waves = if vram >= (256 << 20) { 32 } else { 1 };
        let budget_waves = (budget / per_se_wave) as u32;
        let waves_per_se = max_waves_per_se.min(budget_waves.max(min_waves)).min(0xfff);
        let total_bytes = per_se_wave * u64::from(waves_per_se);
        let chunk = Arc::new(self.alloc(total_bytes, PAGE)?);
        let ring = ScratchRing::new(chunk.va, waves_per_se, bytes_per_wave);
        if let Some(old) = slot.replace(ScratchSlot {
            chunk: chunk.clone(),
            ring,
            bytes_per_wave,
        }) {
            self.release_scratch(old.chunk);
        }
        Ok(Some((ring, chunk)))
    }

    pub(crate) fn release_scratch(&self, ring: Arc<Chunk>) {
        if let Some(chunk) = Arc::into_inner(ring) {
            self.free(chunk);
        }
    }
}

fn init_queue(
    dev: &Device,
    queue: &Queue,
    preamble: &[u32],
    drain: &[u32],
) -> Result<(), VkResult> {
    let ib = dev.alloc((preamble.len() * 4) as u64, PAGE)?;
    // SAFETY: `ib` holds `preamble.len() * 4` bytes of live VRAM.
    unsafe { write_words(ib.cpu, preamble) };
    super::cmd::dump_ib(|| preamble.to_vec());
    let seq = match queue.submit(&[IndirectBuffer {
        va: ib.va,
        dwords: preamble.len() as u32,
    }]) {
        Ok(s) => s,
        Err(r) => {
            dev.free(ib);
            return Err(r);
        }
    };
    if !queue.wait(seq, u64::MAX)? {
        dev.free(ib);
        return Err(VK_ERROR_DEVICE_LOST);
    }
    dev.free(ib);

    let drain_mem = dev.alloc((drain.len() * 4) as u64, PAGE)?;
    // SAFETY: `drain_mem` holds the barrier's words; it lives as the device does.
    unsafe { write_words(drain_mem.cpu, drain) };
    queue
        .drain
        .set(IndirectBuffer {
            va: drain_mem.va,
            dwords: drain.len() as u32,
        })
        .map_err(|_| VK_ERROR_INITIALIZATION_FAILED)
}

/// Give the queue its rings and run its preamble, before anything else is
/// submitted. The rings stay for the device's life.
fn start_graphics_queue(dev: &Device, queue: &Queue) -> Result<(), VkResult> {
    let gc = dev.shared.props.gc;
    let ring_info = preamble::rings(&gc);
    let rings = dev.alloc(ring_info.bytes, 64 << 10)?;
    let rings_va = rings.va;
    dev.rings
        .set((rings, ring_info.bytes as u32))
        .map_err(|_| VK_ERROR_INITIALIZATION_FAILED)?;
    let words = preamble::build(&preamble::Env {
        gc,
        rings_va,
        borders_va: dev.shared.borders().va(),
    })
    .map_err(|e| {
        dev.shared.report("building the queue preamble", &e);
        VK_ERROR_INITIALIZATION_FAILED
    })?;
    let mut drain = [0u32; 32];
    let mut p = Pm4Builder::new(&mut drain);
    p.graphics_barrier().map_err(|e| {
        dev.shared.report("building the drain", &e);
        VK_ERROR_INITIALIZATION_FAILED
    })?;
    init_queue(dev, queue, &words, p.dwords())
}

fn start_compute_queue(dev: &Device, queue: &Queue) -> Result<(), VkResult> {
    let words = preamble::build_compute(dev.shared.borders().va()).map_err(|e| {
        dev.shared.report("building the compute queue preamble", &e);
        VK_ERROR_INITIALIZATION_FAILED
    })?;
    let mut drain = [0u32; 32];
    let mut p = Pm4Builder::new(&mut drain);
    p.mec_barrier(Pm4Builder::EVERY_CACHE).map_err(|e| {
        dev.shared.report("building the compute drain", &e);
        VK_ERROR_INITIALIZATION_FAILED
    })?;
    init_queue(dev, queue, &words, p.dwords())
}

pub struct Queue {
    pub handle: CoreQueue,
    device: *const Device,
    last_seq: AtomicU64,
    /// A buffer holding one barrier as `vkCmdPipelineBarrier` makes it of
    /// every stage, which a submission that waits on a semaphore runs first.
    drain: OnceLock<IndirectBuffer>,
    held: Mutex<VecDeque<Batch>>,
}

/// One batch of a `vkQueueSubmit`, from the call until the card is given
/// it. Batches go in the order they were submitted, each once every signal
/// it waits for is met (`Semaphore::blocks`), so one that waits holds all
/// behind it. A batch owns what it names, so one the application destroys
/// first is still there when the batch goes.
pub(crate) struct Batch {
    waits: Vec<(Arc<Semaphore>, u64)>,
    ibs: Vec<IndirectBuffer>,
    recordings: Vec<Arc<Ended>>,
    signals: Vec<(Arc<Semaphore>, u64)>,
    fence: Option<Arc<Fence>>,
    submitted: bool,
}

impl Drop for Batch {
    fn drop(&mut self) {
        if !self.submitted {
            for r in &self.recordings {
                r.abandoned();
            }
        }
    }
}

impl Batch {
    fn of(recordings: Vec<Arc<Ended>>) -> Batch {
        for r in &recordings {
            r.queued();
        }
        Batch {
            waits: Vec::new(),
            ibs: (recordings.iter())
                .flat_map(|r| r.ibs.iter().copied())
                .collect(),
            recordings,
            signals: Vec::new(),
            fence: None,
            submitted: false,
        }
    }

    /// # Safety
    /// The handles are this driver's and live.
    unsafe fn new(
        queue: &Queue,
        waits: impl Iterator<Item = (VkSemaphore, Option<u64>)>,
        buffers: impl Iterator<Item = VkCommandBuffer>,
        signals: impl Iterator<Item = (VkSemaphore, Option<u64>)>,
    ) -> Batch {
        // SAFETY: per the contract above.
        unsafe {
            let waits = waits
                .map(|(s, value)| {
                    let s = own::<Semaphore>(s);
                    let value = s.awaited(value);
                    (s, value)
                })
                .collect();
            let mut batch = Batch::of(buffers.filter_map(|b| ended(b)).collect());
            batch.waits = waits;
            // Work after a semaphore's signal runs after the work before it,
            // which consecutive submissions on one ring do not: the cp
            // starts the next before the last has finished
            // (`radv_queue.c`, the full flush preamble for a submission
            // that waits).
            let drain = queue.drain.get().filter(|_| !batch.waits.is_empty());
            if let (false, Some(drain)) = (batch.ibs.is_empty(), drain) {
                batch.ibs.insert(0, *drain);
            }
            batch.signals = signals
                .map(|(s, value)| {
                    let s = own::<Semaphore>(s);
                    let value = s.promised(value);
                    (s, value)
                })
                .collect();
            batch
        }
    }

    fn ready(&self, queue: &Queue) -> bool {
        let lies = |(s, value): &(Arc<Semaphore>, u64)| s.blocks(*value, queue);
        self.waits.iter().all(|w| matches!(lies(w), Lies::Done))
    }

    fn forsaken(&self) -> bool {
        self.waits.iter().any(|(s, value)| s.forsaken(*value))
    }

    fn blockers(&self, queue: &Queue) -> Option<Vec<Point>> {
        if self.forsaken() {
            return None;
        }
        let (mut points, mut blocked) = (Vec::new(), false);
        for (s, value) in &self.waits {
            match s.blocks(*value, queue) {
                Lies::Done => {}
                Lies::At(p) => {
                    points.push(p);
                    blocked = true;
                }
                Lies::Unsent => blocked = true,
            }
        }
        blocked.then_some(points)
    }
}

/// Proof that a device (and the card open beneath it) has not been lost.
/// Submitting and waiting require one; once the device or its open sees
/// `Lost`, no `Live` is minted again.
#[derive(Clone, Copy)]
pub(crate) struct Live<'a>(&'a Device);

impl Live<'_> {
    fn submit(self, queue: &CoreQueue, ibs: &[IndirectBuffer]) -> Result<u64, VkResult> {
        let mut card = self.0.shared.card();
        if self.0.ended.load(Ordering::Relaxed) {
            return Err(VK_ERROR_DEVICE_LOST);
        }
        card.submit(queue, ibs)
            .map_err(|e| self.0.failed("submitting", &e))
    }

    fn wait(self, queue: &CoreQueue, seq: u64, timeout_ns: u64) -> Result<bool, VkResult> {
        self.0
            .shared
            .wait(queue, seq, timeout_ns)
            .map_err(|e| self.0.failed("waiting on the queue", &e))
    }
}

impl Device {
    /// A hung queue is found here too, so one who only polls hears of it.
    pub(crate) fn live(&self) -> Result<Live<'_>, VkResult> {
        if self.lost.load(Ordering::Acquire) || self.shared.is_lost() {
            return Err(VK_ERROR_DEVICE_LOST);
        }
        if let Some(q) = self.queues().find(|q| q.completed().is_none()) {
            let e = ErrorKind::QueueTimeout.at("a queue that hung", 0u8, q.handle.id);
            return Err(self.failed("looking at the queues", &e));
        }
        Ok(Live(self))
    }

    pub fn is_lost(&self) -> bool {
        self.live().is_err()
    }

    pub fn end_queues(&self) {
        let mut card = self.shared.card();
        if self.ended.swap(true, Ordering::Relaxed) {
            return;
        }
        for q in self.queues() {
            card.destroy_queue(q.handle).unwrap_or(());
        }
    }

    pub(crate) fn heap(&self) -> MutexGuard<'_, Heap> {
        self.heap.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn queue(&self, family: u32) -> Option<&Queue> {
        let q = *self.queues.get(family as usize)?;
        // SAFETY: the device's queues live as long as the device.
        q.map(|q| unsafe { dispatchable::<Queue>(q) })
    }

    pub fn any_queue(&self) -> Option<&Queue> {
        self.queues().next()
    }

    pub(crate) fn queues(&self) -> impl Iterator<Item = &Queue> {
        // SAFETY: as in `queue`.
        self.queues
            .iter()
            .flatten()
            .map(|&q| unsafe { dispatchable::<Queue>(q) })
    }

    /// Whatever may release a batch calls this: a submission, a signal from
    /// the host, and every look at a point.
    pub(crate) fn pump(&self) -> Result<(), VkResult> {
        let live = self.live()?;
        let mut lost = Ok(());
        loop {
            let mut moved = false;
            for q in self.queues() {
                let (m, r) = q.pump(live);
                moved |= m;
                lost = lost.and(r);
            }
            if !moved {
                return lost;
            }
        }
    }

    /// None when a held batch may go now, so its caller pumps again rather
    /// than sleep on what has already come.
    pub(crate) fn blockers(&self) -> Option<Vec<Point>> {
        let mut points = Vec::new();
        for q in self.queues() {
            if let Some(b) = q.held().front() {
                points.extend(b.blockers(q)?);
            }
        }
        Some(points)
    }

    /// After a call that may have given a sleeper its work.
    pub(crate) fn signalled(&self) -> Result<(), VkResult> {
        let lost = self.pump();
        self.shared.turn.pass();
        lost
    }

    fn failed(&self, what: &str, e: &Error) -> VkResult {
        self.shared.report(what, e);
        match e.kind {
            ErrorKind::Unsupported => return VK_ERROR_UNKNOWN,
            ErrorKind::Lost => {}
            _ => {
                self.lost.store(true, Ordering::Release);
                self.shared.turn.pass();
            }
        }
        VK_ERROR_DEVICE_LOST
    }

    pub(crate) fn make_host_writes_visible(&self) {
        if let Err(e) = self.shared.card().flush_hdp() {
            self.shared.report("flushing host writes", &e);
        }
    }

    pub fn wait_idle(&self) -> Result<(), VkResult> {
        self.queues().try_for_each(Queue::wait_idle)
    }

    /// Memory the gpu reaches through its l2, as all its work's should.
    pub fn alloc(&self, bytes: u64, align: u64) -> Result<Chunk, VkResult> {
        self.alloc_placed(bytes, align, Blocks::Any, MemType::Nc)
    }

    pub fn alloc_host(&self, bytes: u64, align: u64) -> Result<Chunk, VkResult> {
        self.alloc_placed(bytes, align, Blocks::Host, MemType::Nc)
    }

    /// Memory the gpu reaches around its l2: a word the cpu and the gpu
    /// pass to each other while work runs, which an l2 line would hide
    /// from the one that did not write it (`Interface::alloc`).
    pub fn alloc_uncached(&self, bytes: u64, align: u64) -> Result<Chunk, VkResult> {
        self.alloc_placed(bytes, align, Blocks::Any, MemType::Uc)
    }

    fn alloc_placed(
        &self,
        bytes: u64,
        align: u64,
        place: Blocks,
        mtype: MemType,
    ) -> Result<Chunk, VkResult> {
        let mut card = self.shared.card();
        self.heap()
            .alloc(&mut **card, bytes, align, place, mtype)
            .map_err(|e| {
                self.shared.report("allocating device memory", &e);
                VK_ERROR_OUT_OF_DEVICE_MEMORY
            })
    }

    pub fn free(&self, chunk: Chunk) {
        let mut card = self.shared.card();
        if let Err(e) = self.heap().free(&mut **card, chunk) {
            self.shared.report("freeing device memory", &e);
        }
    }

    pub(crate) fn pixel_tail(&self, key: PixelTailKey) -> Result<Tail, Error> {
        let mut cache = self.pixel_tails.lock().unwrap_or_else(|e| e.into_inner());
        let at = |va, num_vgprs| Tail { key, va, num_vgprs };
        if let Some(t) = cache.get(&key) {
            return Ok(at(t.code.va, t.num_vgprs));
        }
        let tail = refusing(|| compile_pixel_tail(&key)).map_err(|e| {
            say!("compiler (pixel tail): {e}");
            ErrorKind::Unsupported.at("compiling pixel export tail", 0u8, 0u8)
        })?;
        let code = upload_code(self, &tail.code)
            .map_err(|_| ErrorKind::OutOfMemory.at("uploading pixel export tail", 0u8, 0u8))?;
        let made = at(code.va, tail.num_vgprs);
        let num_vgprs = tail.num_vgprs;
        cache.insert(key, CachedTail { code, num_vgprs });
        Ok(made)
    }
}

impl Queue {
    fn new(device: &Device, handle: CoreQueue) -> Self {
        Self {
            handle,
            device,
            last_seq: AtomicU64::new(0),
            drain: OnceLock::new(),
            held: Mutex::new(VecDeque::new()),
        }
    }

    pub(crate) fn device(&self) -> &Device {
        // SAFETY: a device outlives its queues.
        unsafe { &*self.device }
    }

    pub(crate) fn completed(&self) -> Option<u64> {
        self.handle.completed()
    }

    pub(crate) fn done(&self) -> Point {
        Point::new(self, self.completed().unwrap_or(0))
    }

    pub(crate) fn held(&self) -> MutexGuard<'_, VecDeque<Batch>> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn submit_one(&self, recording: Arc<Ended>) -> Result<(), VkResult> {
        self.take(core::iter::once(Batch::of(vec![recording])), 0)
    }

    fn take(&self, batches: impl Iterator<Item = Batch>, fence: VkFence) -> Result<(), VkResult> {
        let _live = self.device().live()?;
        let mut held = self.held();
        held.extend(batches);
        if fence != 0 {
            // SAFETY: this driver's fence.
            let fence = unsafe { own::<Fence>(fence) };
            let mut last = Batch::of(Vec::new());
            last.fence = Some(fence);
            held.push_back(last);
        }
        drop(held);
        self.device().signalled()
    }

    /// A batch with no work, or one the card refuses, takes the point of the
    /// work before it, and so does everything held behind a refused one, and
    /// a forsaken one with its work not run: what waited for them must still
    /// end.
    fn pump(&self, _live: Live<'_>) -> (bool, Result<(), VkResult>) {
        let mut held = self.held();
        let mut moved = false;
        let mut lost = Ok(());
        let mut skip = false;
        let go = |b: &mut Batch, skip: &mut bool, lost: bool| {
            *skip = lost || b.forsaken();
            *skip || b.ready(self)
        };
        while let Some(mut b) = held.pop_front_if(|b| go(b, &mut skip, lost.is_err())) {
            moved = true;
            let before = self.last_seq.load(Ordering::Acquire);
            let sent = match b.ibs.is_empty() || skip {
                true => Ok(before),
                false => self.submit(&b.ibs),
            };
            let at = Point::new(self, sent.unwrap_or(before));
            b.submitted = true;
            for r in &b.recordings {
                r.submitted(at);
            }
            for (s, value) in &b.signals {
                s.sent(*value, at);
            }
            if let Some(f) = &b.fence {
                f.set(Some(at));
            }
            lost = lost.and(sent.map(drop));
        }
        drop(held);
        if moved {
            self.device().shared.turn.pass();
        }
        (moved, lost)
    }

    pub(crate) fn wait(&self, seq: u64, timeout_ns: u64) -> Result<bool, VkResult> {
        let live = self.device().live()?;
        if seq == 0 || self.completed() >= Some(seq) {
            return Ok(true);
        }
        live.wait(&self.handle, seq, timeout_ns)
    }

    pub(crate) fn wait_given(&self) -> Result<(), VkResult> {
        self.wait(self.last_seq.load(Ordering::Acquire), u64::MAX)
            .map(drop)
    }

    pub fn wait_idle(&self) -> Result<(), VkResult> {
        let look = || match self.held().is_empty() {
            true => Look::Found(()),
            false => Look::Wait(Vec::new(), true),
        };
        sync::until(self.device(), None, look)?;
        self.wait_given()
    }

    fn submit(&self, ibs: &[IndirectBuffer]) -> Result<u64, VkResult> {
        let dev = self.device();
        let mut rest = ibs;
        loop {
            let live = dev.live()?;
            let (chunk, tail) = rest.split_at(rest.len().min(MAX_IBS));
            let seq = live.submit(&self.handle, chunk)?;
            self.last_seq.fetch_max(seq, Ordering::Release);
            if tail.is_empty() {
                return Ok(seq);
            }
            rest = tail;
        }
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
        say!("vkCreateDevice: {why}");
        return r;
    }
    // SAFETY: this driver's physical device.
    let shared = match unsafe { dispatchable::<PhysicalDevice>(phys) }.card() {
        Ok(shared) => shared,
        Err(e) => {
            crate::report("opening the card again", &e);
            return VK_ERROR_DEVICE_LOST;
        }
    };
    // SAFETY: a valid create info, whose queue infos hold their count.
    let asked = unsafe { slice((*info).pQueueCreateInfos, (*info).queueCreateInfoCount) };
    let family_limit = 2 + advert::shown(advert::VIDEO) as u32;
    let mut want = [false; QUEUE_FAMILIES];
    for q in asked {
        if q.queueFamilyIndex >= family_limit {
            return VK_ERROR_INITIALIZATION_FAILED;
        }
        want[q.queueFamilyIndex as usize] = true;
    }
    match open(shared, want) {
        Ok(h) => {
            // SAFETY: valid out pointer.
            unsafe { *out = h };
            VK_SUCCESS
        }
        Err(r) => r,
    }
}

fn open(shared: Arc<Shared>, mut want: [bool; QUEUE_FAMILIES]) -> Result<VkDevice, VkResult> {
    let h = new_dispatchable(Device::new(shared));
    // SAFETY: just made; it stays where it is until destroyed.
    let dev = unsafe { dispatchable_mut::<Device>(h) };
    if !want.iter().any(|&w| w) {
        want[GRAPHICS_FAMILY as usize] = true;
    }
    let engines = [
        (GRAPHICS_FAMILY, Engine::Graphics),
        (COMPUTE_FAMILY, Engine::Compute),
        (VIDEO_FAMILY, Engine::Video),
    ];
    let opened = engines.iter().try_for_each(|&(family, engine)| {
        if !want[family as usize] {
            return Ok(());
        }
        let handle = dev.shared.card().create_queue(engine).map_err(|e| {
            dev.shared.report("creating a queue", &e);
            VK_ERROR_INITIALIZATION_FAILED
        })?;
        dev.queues[family as usize] = Some(new_dispatchable(Queue::new(dev, handle)));
        Ok(())
    });
    let started = opened.and_then(|()| {
        if let Some(q) = dev.queue(GRAPHICS_FAMILY) {
            start_graphics_queue(dev, q)?;
        }
        if let Some(q) = dev.queue(COMPUTE_FAMILY) {
            start_compute_queue(dev, q)?;
        }
        Ok(())
    });
    if let Err(r) = started {
        // SAFETY: freshly made; nothing has run on a queue that needs waiting.
        unsafe { destroy_device(h, core::ptr::null()) };
        return Err(r);
    }
    Ok(h)
}

pub struct Owned(VkDevice);

// SAFETY: a device is reached through its own locks.
unsafe impl Send for Owned {}
// SAFETY: as for `Send`.
unsafe impl Sync for Owned {}

impl Owned {
    pub fn open(shared: Arc<Shared>) -> Result<Arc<Self>, VkResult> {
        Ok(Arc::new(Self(open(shared, Default::default())?)))
    }
}

impl core::ops::Deref for Owned {
    type Target = Device;
    fn deref(&self) -> &Device {
        // SAFETY: made by `open`, and destroyed as this drops.
        unsafe { dispatchable(self.0) }
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        self.wait_idle().unwrap_or(());
        // SAFETY: made by `open`, and named by no one now.
        unsafe { destroy_device(self.0, core::ptr::null()) };
    }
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
        let dev = dispatchable_mut::<Device>(h);
        // A batch still held is let go before the memory it holds goes.
        for q in dev.queues() {
            drop(core::mem::take(&mut *q.held()));
        }
        let mut card = dev.shared.card();
        let mut hung = false;
        let ended = dev.ended.load(Ordering::Relaxed);
        for q in dev.queues().filter(|_| !ended) {
            if let Err(e) = card.destroy_queue(q.handle) {
                dev.shared.report("destroying a queue", &e);
                hung = true;
            }
        }
        // If a queue hung and could not be unmapped, skip per-block
        // `heap.release` (which would call `mes.suspend_gang` on each
        // block) so `Opened::drop` halts MES and CP immediately. The host's
        // mappings and drm's gem handles then stay until the card is closed.
        if !hung {
            if let Some((rings, _)) = dev.rings.take()
                && let Err(e) = dev.heap().free(&mut **card, rings)
            {
                dev.shared.report("freeing the geometry rings", &e);
            }
            let scratch =
                core::mem::take(&mut *dev.scratch.lock().unwrap_or_else(|e| e.into_inner()));
            for slot in [scratch.compute, scratch.graphics].into_iter().flatten() {
                if let Some(chunk) = Arc::into_inner(slot.chunk)
                    && let Err(e) = dev.heap().free(&mut **card, chunk)
                {
                    dev.shared.report("freeing a scratch ring", &e);
                }
            }
            if let Err(e) = dev.heap().release(&mut **card) {
                dev.shared.report("releasing device memory", &e);
            }
        }
        drop(card);
        for q in dev.queues.into_iter().flatten() {
            drop_dispatchable::<Queue>(q);
        }
        drop_dispatchable::<Device>(h);
    }
}

pub(crate) unsafe extern "system" fn get_device_queue(
    h: VkDevice,
    family: u32,
    _index: u32,
    out: *mut VkQueue,
) {
    // SAFETY: this driver's device, made with the family; valid out pointer.
    unsafe {
        *out = dispatchable::<Device>(h)
            .queues
            .get(family as usize)
            .and_then(|q| *q)
            .unwrap_or(core::ptr::null_mut());
    };
}

pub(crate) unsafe extern "system" fn get_device_queue2(
    h: VkDevice,
    info: *const VkDeviceQueueInfo2,
    out: *mut VkQueue,
) {
    // SAFETY: valid info; no queue is protected, so no flag changes which.
    unsafe { get_device_queue(h, (*info).queueFamilyIndex, (*info).queueIndex, out) };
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
        let import = chained::<VkImportMemoryFdInfoKHR>((*info).pNext);
        let import = import.filter(|i| i.handleType != 0);
        let export = chained::<VkExportMemoryAllocateInfo>((*info).pNext);
        let export = export.is_some_and(|e| e.handleTypes != 0);
        let chunk = match import {
            Some(i) if i.handleType & !SHARE_HANDLES != 0 => Err(VK_ERROR_INVALID_EXTERNAL_HANDLE),
            Some(i) => dev.accept(i.fd).inspect(|_| drop(File::own(i.fd))),
            None => {
                let index = (*info).memoryTypeIndex as usize;
                let Some(kind) = dev.shared.memory_kinds().nth(index) else {
                    return VK_ERROR_OUT_OF_DEVICE_MEMORY;
                };
                let bytes = (*info).allocationSize;
                let place = match (kind.place, export) {
                    (MemoryKind::Host, _) => Blocks::Host,
                    (MemoryKind::Vram, true) => Blocks::Adjacent,
                    (MemoryKind::Vram, false) => Blocks::Any,
                };
                if export {
                    dev.alloc_shared(bytes, place, kind.mtype)
                } else {
                    dev.alloc_placed(bytes, max_resource_align(), place, kind.mtype)
                }
            }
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
    /// Memory another process may map. Vram comes in adjacent blocks of its
    /// own: any of it may become a surface the display scans out.
    fn alloc_shared(&self, bytes: u64, place: Blocks, mtype: MemType) -> Result<Chunk, VkResult> {
        let mem = self.shared.card().alloc(bytes, place, mtype);
        mem.map(Chunk::shared).map_err(|e| {
            self.shared.report("allocating shareable memory", &e);
            VK_ERROR_OUT_OF_DEVICE_MEMORY
        })
    }

    pub fn share(&self, bytes: u64) -> Result<Chunk, VkResult> {
        self.alloc_shared(bytes, Blocks::Adjacent, MemType::Nc)
    }

    /// The memory another process shared as `fd`, which stays the caller's.
    pub fn accept(&self, fd: i32) -> Result<Chunk, VkResult> {
        let mem = self.shared.card().accept(fd as u32 as u64);
        mem.map(Chunk::shared).map_err(|e| {
            if e.kind != ErrorKind::Unsupported {
                self.shared.report("importing memory", &e);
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
            say!("getting a memory fd: the memory was not made shareable");
            return VK_ERROR_TOO_MANY_OBJECTS;
        };
        let dev = dispatchable::<Device>(h);
        match dev.shared.card().share(&mem) {
            Ok(name) => {
                *fd = name as i32;
                VK_SUCCESS
            }
            Err(e) => {
                dev.shared.report("sharing memory", &e);
                VK_ERROR_TOO_MANY_OBJECTS
            }
        }
    }
}

/// A dma-buf this driver can import is of the type its memory is in.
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
        let Some(kind) = dev.shared.card().accepts(fd as u32 as u64) else {
            return VK_ERROR_INVALID_EXTERNAL_HANDLE;
        };
        let of = |k: Kind| k.place == kind && k.mtype == MemType::Nc;
        (*out).memoryTypeBits = 1 << dev.shared.memory_kinds().position(of).unwrap_or(0);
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
    // An import whose exporter refuses to be mapped has no pointer.
    // SAFETY: this driver's memory; valid out pointer.
    unsafe {
        let cpu = handle::<Chunk>(mem).cpu;
        if cpu.is_null() {
            return VK_ERROR_MEMORY_MAP_FAILED;
        }
        *out = cpu.add(offset as usize).cast();
    }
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
    // SAFETY: this driver's queue; `submits` holds `count` infos, each
    // valid and naming this driver's objects.
    let (queue, submits) = unsafe { (dispatchable::<Queue>(q), slice(submits, count)) };
    let batches = submits.iter().map(|s| {
        // SAFETY: `s` is a valid submit info naming this driver's objects.
        unsafe {
            let timeline = chained::<VkTimelineSemaphoreSubmitInfo>(s.pNext);
            let waited = timeline.map_or(&[][..], |t| {
                slice(t.pWaitSemaphoreValues, t.waitSemaphoreValueCount)
            });
            let signalled = timeline.map_or(&[][..], |t| {
                slice(t.pSignalSemaphoreValues, t.signalSemaphoreValueCount)
            });
            Batch::new(
                queue,
                named(slice(s.pWaitSemaphores, s.waitSemaphoreCount), waited),
                slice(s.pCommandBuffers, s.commandBufferCount)
                    .iter()
                    .copied(),
                named(
                    slice(s.pSignalSemaphores, s.signalSemaphoreCount),
                    signalled,
                ),
            )
        }
    });
    queue.take(batches, fence).err().unwrap_or(VK_SUCCESS)
}

fn named<'a>(
    semaphores: &'a [VkSemaphore],
    values: &'a [u64],
) -> impl Iterator<Item = (VkSemaphore, Option<u64>)> + 'a {
    let values = values.iter().copied().map(Some);
    semaphores
        .iter()
        .copied()
        .zip(values.chain(core::iter::repeat(None)))
}

pub(crate) unsafe extern "system" fn queue_submit2(
    q: VkQueue,
    count: u32,
    submits: *const VkSubmitInfo2,
    fence: VkFence,
) -> VkResult {
    // SAFETY: this driver's queue; `submits` holds `count` infos, each
    // valid and naming this driver's objects.
    let (queue, submits) = unsafe { (dispatchable::<Queue>(q), slice(submits, count)) };
    let batches = submits.iter().map(|s| {
        // SAFETY: `s` is a valid submit info naming this driver's objects.
        unsafe {
            let waits = slice(s.pWaitSemaphoreInfos, s.waitSemaphoreInfoCount);
            let buffers = slice(s.pCommandBufferInfos, s.commandBufferInfoCount);
            let signals = slice(s.pSignalSemaphoreInfos, s.signalSemaphoreInfoCount);
            Batch::new(
                queue,
                waits.iter().map(|w| (w.semaphore, Some(w.value))),
                buffers.iter().map(|b| b.commandBuffer),
                signals.iter().map(|g| (g.semaphore, Some(g.value))),
            )
        }
    });
    queue.take(batches, fence).err().unwrap_or(VK_SUCCESS)
}

pub(crate) unsafe extern "system" fn queue_wait_idle(q: VkQueue) -> VkResult {
    // SAFETY: this driver's queue.
    let queue = unsafe { dispatchable::<Queue>(q) };
    queue.wait_idle().err().unwrap_or(VK_SUCCESS)
}

pub(crate) unsafe extern "system" fn device_wait_idle(h: VkDevice) -> VkResult {
    // SAFETY: this driver's device.
    let dev = unsafe { dispatchable::<Device>(h) };
    dev.wait_idle().err().unwrap_or(VK_SUCCESS)
}

#[cfg(test)]
pub(crate) mod tests {
    use core::ptr::{null, null_mut};

    use stel_core::iface::{Interface, Memory};
    use stel_core::mem::BLOCK_SIZE;
    use stel_core::platform::FencePage;
    use stel_core::props::DeviceProps;

    use super::*;
    use crate::cmd;
    use crate::handle::create;
    use crate::vk_defs::{
        VK_COMMAND_BUFFER_LEVEL_PRIMARY, VK_COMMAND_BUFFER_LEVEL_SECONDARY, VK_NOT_READY,
        VkCommandBufferAllocateInfo, VkCommandBufferLevel, VkCommandPool, VkCommandPoolCreateInfo,
        VkDeviceQueueCreateInfo, zeroed,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum Call {
        Submit,
        Wait,
        Alloc,
        Flush,
    }

    #[derive(Default)]
    pub(crate) struct Probe {
        pub fail: Option<Call>,
        pub submits: u64,
        pub waits: u64,
        pub created: Vec<Engine>,
        pub fence: Arc<FencePage>,
    }

    struct FakeCard {
        props: DeviceProps,
        fence: Arc<FencePage>,
        blocks: Vec<Vec<u64>>,
        next_va: u64,
        probe: Arc<Mutex<Probe>>,
    }

    pub(crate) fn shared(probe: &Arc<Mutex<Probe>>) -> Arc<Shared> {
        Arc::new(Shared::from_card(card(probe)).unwrap())
    }

    fn card(probe: &Arc<Mutex<Probe>>) -> crate::Card {
        let card = FakeCard {
            props: DeviceProps::new(),
            fence: Arc::clone(&probe.lock().unwrap().fence),
            blocks: Vec::new(),
            next_va: BLOCK_SIZE,
            probe: Arc::clone(probe),
        };
        crate::Card {
            calls: Box::new(card),
            sleep: None,
        }
    }

    impl FakeCard {
        fn call(&self, call: Call) -> Result<u64, Error> {
            let mut probe = self.probe.lock().unwrap();
            match call {
                Call::Submit => probe.submits += 1,
                Call::Wait => probe.waits += 1,
                Call::Alloc | Call::Flush => {}
            }
            if probe.fail == Some(call) {
                probe.fail = None;
                return Err(ErrorKind::Lost.at("one call", 0u8, 0u8));
            }
            Ok(probe.submits)
        }
    }

    impl Interface for FakeCard {
        fn props(&self) -> &DeviceProps {
            &self.props
        }
        fn free_vram(&mut self) -> u64 {
            0
        }
        fn alloc(&mut self, bytes: u64, _b: Blocks, _m: MemType) -> Result<Memory, Error> {
            self.call(Call::Alloc)?;
            let mut block = vec![0; bytes.div_ceil(8) as usize];
            let (cpu, va) = (block.as_mut_ptr().cast(), self.next_va);
            self.blocks.push(block);
            self.next_va += bytes.next_multiple_of(BLOCK_SIZE);
            Ok(Memory {
                va,
                bytes,
                cpu,
                handle: va,
                kind: MemoryKind::Vram,
            })
        }
        fn free(&mut self, _mem: Memory) -> Result<(), Error> {
            Ok(())
        }
        fn create_queue(&mut self, engine: Engine) -> Result<CoreQueue, Error> {
            self.probe.lock().unwrap().created.push(engine);
            // SAFETY: the page is shared, and the card outlives its queues.
            Ok(unsafe { CoreQueue::from_raw(0, Arc::as_ptr(&self.fence)) })
        }
        fn destroy_queue(&mut self, _queue: CoreQueue) -> Result<(), Error> {
            Ok(())
        }
        fn submit(&mut self, _queue: &CoreQueue, _ibs: &[IndirectBuffer]) -> Result<u64, Error> {
            self.call(Call::Submit)
        }
        fn wait(&mut self, _queue: &CoreQueue, value: u64, _ns: u64) -> Result<bool, Error> {
            self.call(Call::Wait)?;
            self.fence.word.store(value, Ordering::Release);
            Ok(true)
        }
        fn flush_hdp(&mut self) -> Result<(), Error> {
            self.call(Call::Flush).map(drop)
        }
    }

    fn device(probe: &Arc<Mutex<Probe>>) -> Device {
        Device::new(shared(probe))
    }

    #[test]
    fn losing_an_open_wakes_a_sibling_waiting_without_a_point() {
        let probe = Arc::default();
        let dev = device(&probe);
        let sibling = Device::new(dev.shared.clone());
        let result = sync::until(&sibling, None, || {
            let seen = sibling.shared.turn.now();
            probe.lock().unwrap().fail = Some(Call::Flush);
            dev.make_host_writes_visible();
            assert_ne!(sibling.shared.turn.now(), seen);
            Look::<()>::Wait(Vec::new(), true)
        });
        assert_eq!(result, Err(VK_ERROR_DEVICE_LOST));
    }

    #[test]
    fn lost_device_refuses_every_submit() {
        let ib = [IndirectBuffer {
            va: 0x1000,
            dwords: 4,
        }];
        for trigger in [Call::Submit, Call::Wait, Call::Alloc, Call::Flush] {
            let probe = Arc::default();
            let dev = device(&probe);
            let handle = dev.shared.card().create_queue(Engine::Graphics).unwrap();
            let q = Queue::new(&dev, handle);
            let seq = q.submit(&ib).unwrap();
            probe.lock().unwrap().fail = Some(trigger);
            match trigger {
                Call::Submit => assert_eq!(q.submit(&ib), Err(VK_ERROR_DEVICE_LOST)),
                Call::Wait => assert_eq!(q.wait(seq, 1), Err(VK_ERROR_DEVICE_LOST)),
                Call::Alloc => assert_eq!(
                    dev.alloc(4096, 4096).err(),
                    Some(VK_ERROR_OUT_OF_DEVICE_MEMORY)
                ),
                Call::Flush => dev.make_host_writes_visible(),
            }

            // Even after the underlying interface looks healthy again, the lost
            // device refuses every submit and wait without ever calling submit.
            let calls_before = probe.lock().unwrap().submits;
            assert_eq!(q.submit(&ib), Err(VK_ERROR_DEVICE_LOST));
            assert_eq!(q.take(core::iter::empty(), 0), Err(VK_ERROR_DEVICE_LOST));
            assert_eq!(q.wait(0, 0), Err(VK_ERROR_DEVICE_LOST));
            assert_eq!(
                probe.lock().unwrap().submits,
                calls_before,
                "submit reached the card after {trigger:?} lost the open"
            );
            assert!(
                dev.shared.is_lost(),
                "{trigger:?} did not mark the open lost"
            );
        }
    }

    #[test]
    fn a_physical_device_outlives_the_open_a_reset_ended() {
        let rig = Rig::new();
        rig.probe.lock().unwrap().fail = Some(Call::Flush);
        let again = Arc::default();
        crate::testing::CARD.set(Some(card(&again)));
        let dev = compute_device(rig.phys);
        // SAFETY: just made.
        assert!(unsafe { dispatchable::<Device>(dev) }.live().is_ok());
        assert_eq!(again.lock().unwrap().created, [Engine::Compute]);
        // SAFETY: as above, and nothing runs on it.
        unsafe { destroy_device(dev, null()) };
    }

    fn compute_device(phys: VkPhysicalDevice) -> VkDevice {
        let prio = 1.0f32;
        let mut qci: VkDeviceQueueCreateInfo = zeroed();
        qci.queueFamilyIndex = COMPUTE_FAMILY;
        qci.queueCount = 1;
        qci.pQueuePriorities = &prio;
        let mut dci: VkDeviceCreateInfo = zeroed();
        dci.queueCreateInfoCount = 1;
        dci.pQueueCreateInfos = &qci;
        let mut dev = null_mut();
        // SAFETY: a physical device of a test's, a valid info and out pointer.
        let made = unsafe { create_device(phys, &dci, null(), &mut dev) };
        assert_eq!(made, VK_SUCCESS);
        dev
    }

    struct Rig {
        probe: Arc<Mutex<Probe>>,
        phys: VkPhysicalDevice,
        dev: VkDevice,
        queue: VkQueue,
        pool: VkCommandPool,
    }

    impl Rig {
        fn new() -> Self {
            let probe = Arc::default();
            let shared = shared(&probe);
            let phys = new_dispatchable(PhysicalDevice { shared });
            let dev = compute_device(phys);
            let mut queue = null_mut();
            let mut pool = 0;
            let mut pci: VkCommandPoolCreateInfo = zeroed();
            pci.queueFamilyIndex = COMPUTE_FAMILY;
            // SAFETY: valid test handles, a create info and out pointers.
            unsafe {
                get_device_queue(dev, COMPUTE_FAMILY, 0, &mut queue);
                create::<_, cmd::CommandPool>(dev, &pci, null(), &mut pool);
            }
            Self {
                probe,
                phys,
                dev,
                queue,
                pool,
            }
        }

        fn device(&self) -> &Device {
            // SAFETY: live until the rig is dropped.
            unsafe { dispatchable(self.dev) }
        }

        fn asked(&self) -> (u64, u64) {
            self.device().heap().asked
        }

        fn buffer(&self, level: VkCommandBufferLevel) -> VkCommandBuffer {
            let mut info: VkCommandBufferAllocateInfo = zeroed();
            info.commandPool = self.pool;
            info.commandBufferCount = 1;
            info.level = level;
            let mut b = null_mut();
            // SAFETY: a valid info and out pointer.
            unsafe { cmd::allocate_command_buffers(self.dev, &info, &mut b) };
            b
        }

        fn record(&self, b: VkCommandBuffer, mark: u32) -> Recorded {
            // SAFETY: this rig's buffer, and a valid info.
            unsafe {
                cmd::begin_command_buffer(b, &zeroed());
                let c = cmd::cb(b);
                let (va, cpu) = c.upload(64, 64).unwrap();
                write_words(cpu, &[mark; 16]);
                c.emit(|p| p.put(&[mark; 16]));
                assert_eq!(cmd::end_command_buffer(b), VK_SUCCESS);
                let ib = cmd::ended(b).unwrap().ibs[0];
                let words = cpu.offset(ib.va as isize - va as isize);
                Recorded {
                    va: [va, ib.va],
                    cpu: [cpu.cast(), words.cast()],
                    mark,
                }
            }
        }

        fn submit(&self, b: VkCommandBuffer) {
            let mut info: VkSubmitInfo = zeroed();
            info.commandBufferCount = 1;
            info.pCommandBuffers = &b;
            // SAFETY: this rig's queue and buffer.
            assert_eq!(unsafe { queue_submit(self.queue, 1, &info, 0) }, VK_SUCCESS);
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            // SAFETY: nothing uses the handles after this.
            unsafe {
                cmd::destroy_command_pool(self.dev, self.pool, null());
                destroy_device(self.dev, null());
                drop_dispatchable::<PhysicalDevice>(self.phys);
            }
        }
    }

    struct Recorded {
        va: [u64; 2],
        cpu: [*const [u32; 16]; 2],
        mark: u32,
    }

    impl Recorded {
        fn stands(&self) -> bool {
            // SAFETY: the fake card keeps its memory as long as it lives.
            let words = self.cpu.map(|c| unsafe { c.read_volatile() });
            words == [[self.mark; 16]; 2]
        }
    }

    #[test]
    fn killed_work_is_a_lost_device_to_whoever_asks() {
        for landed in [false, true] {
            for waits in [false, true] {
                let rig = Rig::new();
                let b = rig.buffer(VK_COMMAND_BUFFER_LEVEL_PRIMARY);
                rig.record(b, 1);
                let mut fence = 0;
                // SAFETY: a valid info and out pointer.
                unsafe { sync::create_fence(rig.dev, &zeroed(), null(), &mut fence) };
                let mut info: VkSubmitInfo = zeroed();
                info.commandBufferCount = 1;
                info.pCommandBuffers = &b;
                // SAFETY: this rig's queue, buffer and fence.
                let sent = unsafe { queue_submit(rig.queue, 1, &info, fence) };
                assert_eq!(sent, VK_SUCCESS);
                // SAFETY: this rig's device and fence.
                let polled = || unsafe { sync::get_fence_status(rig.dev, fence) };
                assert_eq!(polled(), VK_NOT_READY);

                let page = Arc::clone(&rig.probe.lock().unwrap().fence);
                page.hung.store(1, Ordering::Release);
                if landed {
                    page.word.store(u64::MAX, Ordering::Release);
                }
                let told = match waits {
                    // SAFETY: as above.
                    true => unsafe { sync::wait_for_fences(rig.dev, 1, &fence, 1, 0) },
                    false => polled(),
                };
                assert_eq!(told, VK_ERROR_DEVICE_LOST, "landed {landed}, waits {waits}");
                // SAFETY: this rig's fence, not used again.
                unsafe { sync::destroy_fence(rig.dev, fence, null()) };
            }
        }
    }

    #[test]
    fn memory_the_card_may_still_read_is_not_written_again() {
        let rig = Rig::new();
        let b = rig.buffer(VK_COMMAND_BUFFER_LEVEL_PRIMARY);
        let first = rig.record(b, 1);
        rig.submit(b);
        let waited = rig.probe.lock().unwrap().waits;
        let second = rig.record(b, 2);
        assert_eq!(rig.probe.lock().unwrap().waits, waited + 1);
        assert_eq!(first.va, second.va);
        rig.submit(b);
        rig.probe.lock().unwrap().fail = Some(Call::Wait);
        let third = rig.record(b, 3);
        assert_ne!(second.va, third.va);
        assert!(second.stands() && third.stands());
    }

    #[test]
    fn a_secondary_a_primary_holds_is_not_written_again() {
        let rig = Rig::new();
        let primary = rig.buffer(VK_COMMAND_BUFFER_LEVEL_PRIMARY);
        let secondary = rig.buffer(VK_COMMAND_BUFFER_LEVEL_SECONDARY);
        let held = rig.record(secondary, 1);
        // SAFETY: this rig's buffers.
        unsafe {
            cmd::begin_command_buffer(primary, &zeroed());
            cmd::cmd_execute_commands(primary, 1, &secondary);
            cmd::end_command_buffer(primary);
        }
        let next = rig.record(secondary, 2);
        assert_ne!(held.va, next.va);
        assert!(held.stands() && next.stands());
    }

    #[test]
    fn a_frame_like_the_last_asks_for_no_memory() {
        let rig = Rig::new();
        let b = rig.buffer(VK_COMMAND_BUFFER_LEVEL_PRIMARY);
        let frame = |mark| {
            rig.record(b, mark);
            rig.submit(b);
            // SAFETY: this rig's queue and pool.
            unsafe {
                queue_wait_idle(rig.queue);
                cmd::reset_command_pool(rig.dev, rig.pool, 0);
            }
        };
        let before = rig.asked();
        frame(1);
        let kept = rig.asked();
        assert_eq!(kept, (before.0 + 1, before.1));
        frame(2);
        assert_eq!(rig.asked(), kept);
        // SAFETY: this rig's pool.
        let trim = || unsafe { cmd::trim_command_pool(rig.dev, rig.pool, 0) };
        trim();
        assert_eq!(rig.asked(), (kept.0, kept.1 + 1));
        let recorded = rig.record(b, 3);
        trim();
        assert_eq!(rig.asked(), (kept.0 + 1, kept.1 + 1));
        assert!(recorded.stands());
        // SAFETY: this rig's buffer, not used again.
        unsafe { cmd::free_command_buffers(rig.dev, rig.pool, 1, &b) };
        assert_eq!(rig.asked(), (kept.0 + 1, kept.1 + 2));
    }

    #[test]
    fn compute_only_device_uses_only_compute_queue() {
        let rig = Rig::new();
        assert_eq!(rig.probe.lock().unwrap().created, [Engine::Compute]);
        let dev = rig.device();
        assert!(dev.queue(GRAPHICS_FAMILY).is_none());
        assert!(dev.rings.get().is_none());
        assert!(dev.queue(COMPUTE_FAMILY).unwrap().drain.get().is_some());
    }
}
