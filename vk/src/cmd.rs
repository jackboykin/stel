use core::ffi::c_void;
use std::sync::{Arc, Mutex};

use stel_compiler::PushLoc;
use stel_core::iface::IndirectBuffer;
use stel_core::mem::BLOCK_SIZE;
use stel_core::pm4::{
    DmaCopy, FenceSignal, MAX_IB_DWORDS, Pm4Builder, QueueKind, release_mem_fence64,
};

use super::decode::{self, Coded, Coding, Decode, Parameters, Picture, VideoSession};
use super::descriptor::{self, Set};
use super::device::Device;
use super::draw::{Draw, DrawState, Rendering};
use super::event::Event;
use super::gfx12::dispatch::{DispatchShader, Grid, Groups, ScratchRing, emit_dispatch};
use super::gfx12::draw::EmittedDraw;
use super::handle::{
    dispatchable, dispatchable_mut, drop_dispatchable, drop_handle, handle, handle_mut,
    new_dispatchable, new_handle, slice, slice_mut,
};
use super::instance::find_in_chain;
use super::internal::{ClearSpec, clear_attachments};
use super::memory::{Chunk, PAGE, write_words};
use super::pass::InPass;
use super::physical::{COMPUTE_FAMILY, MAX_BOUND_SETS, MAX_PUSH_CONSTANT_BYTES, VIDEO_FAMILY};
use super::query::{QueryTrack, QueryWrite, end_occlusion, write_timestamp};
use super::render::record_draw_on;
use super::resource::{Buffer, Image};
use super::shader::{ComputePipeline, GraphicsPipeline, Pipeline};
use super::state_defs::MAX_VBS;
use super::sync::Point;
use super::vertex::{Bound, IndexBuffer};
use super::video::{
    CREATE_MESSAGE_BYTES, Codec, MESSAGE_ALIGN, MESSAGE_BYTES, Package, av1 as card_av1,
};
use super::view::ImageView;
use super::vk_defs::{
    VK_ACCESS_2_MEMORY_READ_BIT, VK_ACCESS_2_SHADER_READ_BIT, VK_ACCESS_2_SHADER_SAMPLED_READ_BIT,
    VK_ACCESS_2_SHADER_STORAGE_READ_BIT, VK_ACCESS_2_TRANSFER_READ_BIT,
    VK_ACCESS_2_UNIFORM_READ_BIT, VK_COMMAND_BUFFER_LEVEL_SECONDARY,
    VK_COMMAND_BUFFER_USAGE_RENDER_PASS_CONTINUE_BIT, VK_ERROR_FEATURE_NOT_PRESENT,
    VK_ERROR_UNKNOWN, VK_PIPELINE_BIND_POINT_COMPUTE, VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT,
    VK_PIPELINE_STAGE_2_BLIT_BIT, VK_PIPELINE_STAGE_2_CLEAR_BIT,
    VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_2_COPY_BIT,
    VK_PIPELINE_STAGE_2_HOST_BIT, VK_PIPELINE_STAGE_2_RESOLVE_BIT,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_PICTURE_INFO_KHR,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_DPB_SLOT_INFO_KHR,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PICTURE_INFO_KHR, VK_SUCCESS,
    VK_VIDEO_CODING_CONTROL_RESET_BIT_KHR, VK_WHOLE_SIZE, VkAccessFlags2, VkAllocationCallbacks,
    VkBuffer, VkBufferCopy, VkBufferMemoryBarrier, VkClearRect, VkCommandBuffer,
    VkCommandBufferAllocateInfo, VkCommandBufferBeginInfo, VkCommandBufferResetFlags,
    VkCommandPool, VkCommandPoolCreateInfo, VkCommandPoolResetFlags, VkCommandPoolTrimFlags,
    VkCopyBufferInfo2, VkDependencyFlags, VkDependencyInfo, VkDescriptorSet, VkDevice,
    VkDeviceSize, VkEvent, VkImageMemoryBarrier, VkMemoryBarrier, VkPipeline, VkPipelineBindPoint,
    VkPipelineLayout, VkPipelineStageFlags, VkPipelineStageFlags2, VkQueryPool, VkResult,
    VkShaderStageFlags, VkVideoBeginCodingInfoKHR, VkVideoCodingControlInfoKHR,
    VkVideoDecodeAV1PictureInfoKHR, VkVideoDecodeH264DpbSlotInfoKHR,
    VkVideoDecodeH264PictureInfoKHR, VkVideoDecodeInfoKHR, VkVideoEndCodingInfoKHR,
    VkVideoPictureResourceInfoKHR, VkVideoReferenceSlotInfoKHR,
};
use super::xfb::Xfb;
use super::{dynamic, report};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CmdKind {
    Graphics,
    Compute,
    Video,
}

impl CmdKind {
    fn from_family(family: u32) -> Self {
        match family {
            COMPUTE_FAMILY => Self::Compute,
            VIDEO_FAMILY => Self::Video,
            _ => Self::Graphics,
        }
    }

    pub(crate) fn is_video(self) -> bool {
        self == Self::Video
    }

    pub(crate) fn pm4_kind(self) -> QueueKind {
        match self {
            Self::Compute => QueueKind::Compute,
            Self::Graphics | Self::Video => QueueKind::Graphics,
        }
    }
}

pub(crate) struct CommandPool {
    device: *const Device,
    kind: CmdKind,
    buffers: Vec<VkCommandBuffer>,
}

#[derive(Clone, Copy)]
pub(crate) struct State {
    pub compute: Option<*const ComputePipeline>,
    pub graphics: Option<*const GraphicsPipeline>,
    pub push: [u8; MAX_PUSH_CONSTANT_BYTES as usize],
    pub sets: [u64; MAX_BOUND_SETS as usize],
    pub rendering: Option<Rendering>,
    pub draw: DrawState,
    pub vertex_buffers: [Bound; MAX_VBS as usize],
    pub index: Option<IndexBuffer>,
    pub xfb: Xfb,
    pub active_occlusion_queries: u32,
}

// SAFETY: plain data; what it points at is only read, and outlives the
// recordings that name it.
unsafe impl Send for State {}
// SAFETY: as for `Send`.
unsafe impl Sync for State {}

impl Default for State {
    fn default() -> Self {
        Self {
            compute: None,
            graphics: None,
            push: [0; MAX_PUSH_CONSTANT_BYTES as usize],
            sets: [0; MAX_BOUND_SETS as usize],
            rendering: None,
            draw: DrawState::default(),
            vertex_buffers: [Bound::default(); MAX_VBS as usize],
            index: None,
            xfb: Xfb::default(),
            active_occlusion_queries: 0,
        }
    }
}

const IB_CHUNK_DWORDS: usize = {
    let block = (BLOCK_SIZE / 4) as usize;
    let hw = MAX_IB_DWORDS as usize;
    if block < hw { block } else { hw }
};

/// A command that reads the rendering it is in.
#[derive(Clone, Copy)]
pub(crate) enum InRendering {
    Draw(Draw),
    Clear(VkClearRect, ClearSpec),
    EndQuery(VkQueryPool, u32),
    WriteTimestamp(VkQueryPool, u32),
}

impl InRendering {
    fn record(self, c: &mut CommandBuffer) {
        match self {
            Self::Draw(draw) => record_draw_on(c, draw),
            Self::Clear(rect, clear) => clear_attachments(c, &rect, &clear),
            Self::EndQuery(pool, query) => end_occlusion(c, pool, query),
            Self::WriteTimestamp(pool, query) => write_timestamp(c, pool, query),
        }
    }
}

/// A command a secondary could not record, for want of the rendering: the
/// state bound when it came, and how many of the buffers come before it.
struct Late {
    after: usize,
    state: Arc<State>,
    op: InRendering,
}

/// The state bound, and the copy the last late command kept of it, which
/// serves the next ones until something is bound again.
#[derive(Default)]
pub(crate) struct Tracked {
    state: State,
    kept: Option<Arc<State>>,
}

impl Tracked {
    fn keep(&mut self) -> Arc<State> {
        Arc::clone(self.kept.get_or_insert_with(|| Arc::new(self.state)))
    }
}

impl core::ops::Deref for Tracked {
    type Target = State;
    fn deref(&self) -> &State {
        &self.state
    }
}

impl core::ops::DerefMut for Tracked {
    fn deref_mut(&mut self) -> &mut State {
        self.kept = None;
        &mut self.state
    }
}

pub(crate) struct CommandBuffer {
    device: *const Device,
    pub kind: CmdKind,
    secondary: bool,
    /// A secondary all inside a pass or a rendering that the primary
    /// executing it began.
    continues: bool,
    late: Vec<Late>,
    pub pass: Option<InPass>,
    words: Vec<u32>,
    ibs: Vec<IndirectBuffer>,
    /// The memory of `ibs`, apart from `upload`, whose last piece is
    /// still being filled.
    ib_memory: Vec<Chunk>,
    pub state: Tracked,
    pub emitted: Option<EmittedDraw>,
    /// Pending `compute_acquire(invalidate_l0)` paired with a `compute_release`
    /// already emitted, deferred so upcoming compute register writes overlap
    /// with draining waves.
    pending_compute: Option<bool>,
    upload: Vec<Chunk>,
    upload_used: u64,
    scratch: Vec<Arc<Chunk>>,
    query_writes: Vec<QueryWrite>,
    executed: Vec<Arc<Ended>>,
    ended: Option<Arc<Ended>>,
    coding: Option<Coding>,
    error: Option<VkResult>,
}

// SAFETY: the device outlives its pools and buffers.
unsafe impl Send for CommandBuffer {}

/// What a recording leaves when it ends: its buffers in the order the card
/// runs them, and what they read. One that executed others holds them, with
/// their buffers among its own, so a recording is executed as it is
/// submitted: by its buffers taking their place in the order. Between them
/// go the commands of a secondary that waited for the rendering, which the
/// primary records as its own.
pub(crate) struct Ended {
    device: *const Device,
    pub ibs: Vec<IndirectBuffer>,
    memory: Vec<Chunk>,
    scratch: Vec<Arc<Chunk>>,
    query_writes: Vec<QueryWrite>,
    executed: Vec<Arc<Ended>>,
    late: Vec<Late>,
    last: Mutex<Option<Point>>,
}

// SAFETY: the device, and the queue a point names, outlive the recordings
// made on it; the rest is plain data.
unsafe impl Send for Ended {}
// SAFETY: as for `Send`; the point is behind its lock.
unsafe impl Sync for Ended {}

impl Ended {
    pub(crate) fn queued(&self) {
        for w in &self.query_writes {
            w.track.queued(w.first, w.count);
        }
        for e in &self.executed {
            e.queued();
        }
    }

    pub(crate) fn submitted(&self, at: Point) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Some(at);
        for w in &self.query_writes {
            w.track.submitted(w.first, w.count, at);
        }
        for e in &self.executed {
            e.submitted(at);
        }
    }

    pub(crate) fn abandoned(&self) {
        for w in &self.query_writes {
            w.track.abandoned(w.first, w.count);
        }
        for e in &self.executed {
            e.abandoned();
        }
    }
}

impl Drop for Ended {
    fn drop(&mut self) {
        let last = *self.last.get_mut().unwrap_or_else(|e| e.into_inner());
        if let Err(r) = last.map_or(Ok(true), |p| p.wait(u64::MAX)) {
            eprintln!(
                "[stel-vk] lost the queue while freeing a command buffer ({r}); its memory stays reserved"
            );
            return;
        }
        for c in self.memory.drain(..) {
            // SAFETY: see the Send impl.
            unsafe { (*self.device).free(c) };
        }
        for r in self.scratch.drain(..) {
            // SAFETY: see the Send impl.
            unsafe { (*self.device).release_scratch(r) };
        }
    }
}

impl CommandBuffer {
    pub(crate) fn device(&self) -> &Device {
        // SAFETY: see the Send impl.
        unsafe { &*self.device }
    }

    pub(crate) fn note_query(&mut self, track: &Arc<QueryTrack>, first: u32, count: u32) {
        if count == 0 {
            return;
        }
        if let Some(last) = self.query_writes.last_mut()
            && Arc::ptr_eq(&last.track, track)
            && last.first.saturating_add(last.count) == first
        {
            last.count = last.count.saturating_add(count);
            return;
        }
        self.query_writes.push(QueryWrite {
            track: Arc::clone(track),
            first,
            count,
        });
    }

    fn reset(&mut self) {
        self.ended = None;
        for c in self.upload.drain(..).chain(self.ib_memory.drain(..)) {
            // SAFETY: see the Send impl.
            unsafe { (*self.device).free(c) };
        }
        self.upload_used = 0;
        for r in self.scratch.drain(..) {
            // SAFETY: see the Send impl.
            unsafe { (*self.device).release_scratch(r) };
        }
        self.coding = None;
        self.pass = None;
        self.emitted = None;
        self.pending_compute = None;
        self.query_writes.clear();
        self.executed.clear();
        self.late.clear();
        self.continues = false;
        self.words.clear();
        self.ibs.clear();
        *self.state = State::default();
        self.error = None;
    }

    fn flush_ib(&mut self) -> Result<(), VkResult> {
        if self.words.is_empty() {
            return Ok(());
        }
        dump_ib(&self.words);
        let bytes = self.words.len() as u64 * 4;
        let chunk = self.device().alloc(bytes, PAGE)?;
        // SAFETY: the chunk holds `bytes`.
        unsafe { write_words(chunk.cpu, &self.words) };
        self.ibs.push(IndirectBuffer {
            va: chunk.va,
            dwords: self.words.len() as u32,
        });
        self.ib_memory.push(chunk);
        self.words.clear();
        Ok(())
    }

    fn push_words(&mut self, dwords: &[u32]) {
        if !self.words.is_empty()
            && self.words.len() + dwords.len() > IB_CHUNK_DWORDS
            && let Err(r) = self.flush_ib()
        {
            self.fail(r, "no memory for indirect buffer");
            return;
        }
        self.words.extend_from_slice(dwords);
    }

    fn close_run(&mut self) -> Result<(), VkResult> {
        self.flush_pending_compute();
        if let Some(r) = self.error {
            return Err(r);
        }
        self.flush_ib()
            .inspect_err(|&r| self.fail(r, "no memory for indirect buffer"))
    }

    /// Buffers recorded elsewhere take their place after what is recorded
    /// here so far. What they left in the card's registers is not known.
    fn splice(&mut self, ibs: &[IndirectBuffer]) {
        if ibs.is_empty() || self.close_run().is_err() {
            return;
        }
        self.ibs.extend_from_slice(ibs);
        self.emitted = None;
    }

    /// What a pass that began here hands a secondary is the rendering and
    /// the queries counting; everything else bound is the secondary's own.
    fn execute(&mut self, e: Arc<Ended>) {
        let mut from = 0;
        for l in &e.late {
            self.splice(&e.ibs[from..l.after]);
            from = l.after;
            let queries = self.state.active_occlusion_queries;
            let st = State {
                rendering: self.state.rendering,
                active_occlusion_queries: queries + l.state.active_occlusion_queries,
                ..*l.state
            };
            self.with_state(st, |c| c.in_rendering(l.op));
        }
        self.splice(&e.ibs[from..]);
        self.executed.push(e);
    }

    /// Record a command that reads the rendering. A secondary that
    /// continues a pass has none until a primary executes it: it keeps the
    /// command, and the primary records it then.
    pub(crate) fn in_rendering(&mut self, op: InRendering) {
        if !self.continues {
            return op.record(self);
        }
        if self.close_run().is_err() {
            return;
        }
        self.late.push(Late {
            after: self.ibs.len(),
            state: self.state.keep(),
            op,
        });
    }

    fn flush_pending_compute(&mut self) {
        if let Some(inv_l0) = self.pending_compute.take() {
            self.emit_raw(|p, _| p.compute_acquire(inv_l0));
        }
    }

    pub(crate) fn emit(
        &mut self,
        f: impl FnOnce(&mut Pm4Builder) -> Result<(), stel_core::error::Error>,
    ) {
        self.emit_from_state(|p, _| f(p));
    }

    pub(crate) fn with_state(&mut self, st: State, f: impl FnOnce(&mut Self)) {
        let bound = core::mem::replace(&mut *self.state, st);
        f(self);
        *self.state = bound;
    }

    /// Append the packets `f` builds from the current state, recording the
    /// first failure. Room for the largest group: a draw with every target.
    /// The video block takes no packets: a command needing them there fails.
    pub(crate) fn emit_from_state(
        &mut self,
        f: impl FnOnce(&mut Pm4Builder, &State) -> Result<(), stel_core::error::Error>,
    ) {
        self.flush_pending_compute();
        self.emit_raw(f);
    }

    pub(crate) fn emit_full_barrier(&mut self) {
        match self.kind {
            CmdKind::Video => {}
            CmdKind::Compute => self.emit(|p| p.mec_barrier(Pm4Builder::EVERY_CACHE)),
            CmdKind::Graphics => self.emit(|p| p.graphics_barrier()),
        }
    }

    pub(crate) fn emit_compute_barrier(&mut self) {
        match self.kind {
            CmdKind::Video => {}
            CmdKind::Compute => self.emit(|p| p.mec_barrier(Pm4Builder::LANE_CACHES)),
            CmdKind::Graphics => self.emit(|p| p.compute_barrier()),
        }
    }

    pub(crate) fn emit_cp_dma(&mut self, copies: impl IntoIterator<Item = DmaCopy>) {
        let kind = self.kind.pm4_kind();
        self.emit(|p| p.cp_dma_for(kind, copies));
    }

    fn emit_raw(
        &mut self,
        f: impl FnOnce(&mut Pm4Builder, &State) -> Result<(), stel_core::error::Error>,
    ) {
        if self.kind.is_video() {
            return self.fail(
                VK_ERROR_FEATURE_NOT_PRESENT,
                "a command the video queue has no package for",
            );
        }
        let mut buf = [0u32; 1024];
        let mut pm4 = Pm4Builder::new(&mut buf);
        match f(&mut pm4, &self.state) {
            Ok(()) => self.push_words(pm4.dwords()),
            Err(e) => {
                report("recording", &e);
                self.error.get_or_insert(VK_ERROR_UNKNOWN);
            }
        }
    }

    pub(crate) fn upload(&mut self, bytes: u64) -> Result<(u64, *mut u8), VkResult> {
        self.upload_on(bytes, UPLOAD_ALIGN)
    }

    fn upload_on(&mut self, bytes: u64, align: u64) -> Result<(u64, *mut u8), VkResult> {
        struct UploadSpan {
            offset: u64,
            va: u64,
            cpu: *mut u8,
        }
        let at = self.upload_used.next_multiple_of(align);
        let span = match self.upload.last() {
            Some(c) if at + bytes <= c.bytes() => UploadSpan {
                offset: at,
                va: c.va,
                cpu: c.cpu,
            },
            _ => {
                let chunk = self.device().alloc(bytes.max(UPLOAD_CHUNK), PAGE)?;
                let start = UploadSpan {
                    offset: 0,
                    va: chunk.va,
                    cpu: chunk.cpu,
                };
                self.upload.push(chunk);
                start
            }
        };
        self.upload_used = span.offset + bytes;
        // SAFETY: `span.offset + bytes` lies inside the chunk.
        Ok((span.va + span.offset, unsafe {
            span.cpu.add(span.offset as usize)
        }))
    }

    pub(crate) fn upload_words(&mut self, words: &[u32]) -> Result<u64, VkResult> {
        let (va, cpu) = self.upload(words.len() as u64 * 4)?;
        // SAFETY: the upload holds the words.
        unsafe { write_words(cpu, words) };
        Ok(va)
    }

    pub(crate) fn upload_push(&mut self, loc: PushLoc) -> Result<Option<u64>, ()> {
        let PushLoc::Indirect { .. } = loc else {
            return Ok(None);
        };
        let bytes = self.state.push.as_chunks::<4>().0;
        let words: [u32; MAX_PUSH_CONSTANT_BYTES as usize / 4] =
            core::array::from_fn(|i| u32::from_le_bytes(bytes[i]));
        match self.upload_words(&words) {
            Ok(va) => Ok(Some(va)),
            Err(r) => {
                self.fail(r, "no memory for indirect push constants");
                Err(())
            }
        }
    }

    /// The compute or graphics scratch ring with `bytes_per_wave` for each
    /// wave, kept until this recording and its last submission are gone.
    pub(crate) fn scratch(
        &mut self,
        compute: bool,
        bytes_per_wave: u32,
    ) -> Result<Option<ScratchRing>, VkResult> {
        let Some((ring, chunk)) = self.device().ensure_scratch(compute, bytes_per_wave)? else {
            return Ok(None);
        };
        if !self.scratch.iter().any(|c| Arc::ptr_eq(c, &chunk)) {
            self.scratch.push(chunk);
        }
        Ok(Some(ring))
    }

    pub(crate) fn fail(&mut self, r: VkResult, why: &str) {
        if self.error.is_none() {
            eprintln!("[stel-vk] recording: {why}");
            self.error = Some(r);
        }
    }
}

/// # Safety
/// `h` is this driver's command buffer, not being recorded or reset.
pub(crate) unsafe fn ended(h: VkCommandBuffer) -> Option<Arc<Ended>> {
    // SAFETY: per the contract above.
    unsafe { dispatchable::<CommandBuffer>(h) }.ended.clone()
}

/// # Safety
/// `h` is this driver's command buffer, exclusively accessible.
pub(crate) unsafe fn cb<'a>(h: VkCommandBuffer) -> &'a mut CommandBuffer {
    // SAFETY: per the contract above.
    unsafe { dispatchable_mut::<CommandBuffer>(h) }
}

pub(crate) unsafe extern "system" fn create_command_pool(
    h: VkDevice,
    info: *const VkCommandPoolCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkCommandPool,
) -> VkResult {
    // SAFETY: this driver's device; valid info and out pointer.
    unsafe {
        *out = new_handle(CommandPool {
            device: dispatchable::<Device>(h),
            kind: CmdKind::from_family((*info).queueFamilyIndex),
            buffers: Vec::new(),
        })
    };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_command_pool(
    _h: VkDevice,
    p: VkCommandPool,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's pool and its buffers.
    unsafe {
        if let Some(pool) = drop_handle::<CommandPool>(p) {
            for b in pool.buffers {
                cb(b).reset();
                drop_dispatchable::<CommandBuffer>(b);
            }
        }
    }
}

/// A pool keeps no memory its buffers do not hold, so there is nothing to
/// trim.
pub(crate) unsafe extern "system" fn trim_command_pool(
    _h: VkDevice,
    _p: VkCommandPool,
    _flags: VkCommandPoolTrimFlags,
) {
}

/// The group has one device, so the mask is always that device.
pub(crate) unsafe extern "system" fn cmd_set_device_mask(_h: VkCommandBuffer, _mask: u32) {}

pub(crate) unsafe extern "system" fn reset_command_pool(
    _h: VkDevice,
    p: VkCommandPool,
    _flags: VkCommandPoolResetFlags,
) -> VkResult {
    // SAFETY: this driver's pool and its buffers.
    unsafe {
        for &b in &handle::<CommandPool>(p).buffers {
            cb(b).reset();
        }
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn allocate_command_buffers(
    _h: VkDevice,
    info: *const VkCommandBufferAllocateInfo,
    out: *mut VkCommandBuffer,
) -> VkResult {
    // SAFETY: valid info naming this driver's pool; `out` holds the count.
    unsafe {
        let pool = handle_mut::<CommandPool>((*info).commandPool);
        for i in 0..(*info).commandBufferCount as usize {
            let b = new_dispatchable(CommandBuffer {
                device: pool.device,
                kind: pool.kind,
                secondary: (*info).level == VK_COMMAND_BUFFER_LEVEL_SECONDARY,
                continues: false,
                late: Vec::new(),
                pass: None,
                words: Vec::new(),
                ibs: Vec::new(),
                ib_memory: Vec::new(),
                state: Tracked::default(),
                emitted: None,
                pending_compute: None,
                upload: Vec::new(),
                upload_used: 0,
                scratch: Vec::new(),
                query_writes: Vec::new(),
                executed: Vec::new(),
                ended: None,
                coding: None,
                error: None,
            });
            pool.buffers.push(b);
            *out.add(i) = b;
        }
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn free_command_buffers(
    _h: VkDevice,
    p: VkCommandPool,
    n: u32,
    bufs: *const VkCommandBuffer,
) {
    // SAFETY: this driver's pool; `bufs` holds `n` of its buffers.
    unsafe {
        let pool = handle_mut::<CommandPool>(p);
        for i in 0..n as usize {
            let b = *bufs.add(i);
            if b.is_null() {
                continue;
            }
            cb(b).reset();
            pool.buffers.retain(|&x| x != b);
            drop_dispatchable::<CommandBuffer>(b);
        }
    }
}

pub(crate) unsafe extern "system" fn begin_command_buffer(
    h: VkCommandBuffer,
    info: *const VkCommandBufferBeginInfo,
) -> VkResult {
    // SAFETY: this driver's command buffer; valid begin info.
    let (c, flags) = unsafe { (cb(h), (*info).flags) };
    c.reset();
    c.continues = c.secondary && flags & VK_COMMAND_BUFFER_USAGE_RENDER_PASS_CONTINUE_BIT != 0;
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn reset_command_buffer(
    h: VkCommandBuffer,
    _flags: VkCommandBufferResetFlags,
) -> VkResult {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).reset() };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn end_command_buffer(h: VkCommandBuffer) -> VkResult {
    // SAFETY: this driver's command buffer.
    let c = unsafe { cb(h) };
    if let Err(r) = c.close_run() {
        return r;
    }
    let mut memory = core::mem::take(&mut c.upload);
    memory.append(&mut c.ib_memory);
    let ibs = core::mem::take(&mut c.ibs);
    let scratch = core::mem::take(&mut c.scratch);
    let query_writes = core::mem::take(&mut c.query_writes);
    let executed = core::mem::take(&mut c.executed);
    let late = core::mem::take(&mut c.late);
    c.ended = Some(Arc::new(Ended {
        device: c.device,
        ibs,
        memory,
        scratch,
        query_writes,
        executed,
        late,
        last: Mutex::new(None),
    }));
    VK_SUCCESS
}

/// With `STEL_DUMP_IB` naming a directory, the queue preamble and every
/// recording that ends are written there as `ib-N.bin`, raw dwords in
/// order, for a pm4 decoder.
pub(crate) fn dump_ib(words: &[u32]) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQ: AtomicU32 = AtomicU32::new(0);
    dump("STEL_DUMP_IB", || {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let bytes = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        vec![(format!("ib-{n}.bin"), bytes)]
    });
}

pub(crate) fn asked(var: &str) -> bool {
    std::env::var_os(var).is_some()
}

pub(crate) fn said(var: &str) -> Option<String> {
    std::env::var(var).ok()
}

pub(crate) fn dump(var: &str, made: impl FnOnce() -> Vec<(String, Vec<u8>)>) {
    let Some(dir) = std::env::var_os(var) else {
        return;
    };
    for (name, bytes) in made() {
        let path = std::path::Path::new(&dir).join(name);
        if let Err(e) = std::fs::write(&path, bytes) {
            eprintln!("[stel-vk] dump {}: {e}", path.display());
        }
    }
}

/// Upload memory comes in pieces of this size, or one piece as large as a
/// single request that does not fit.
const UPLOAD_CHUNK: u64 = 64 * 1024;
/// Everything uploaded starts on a descriptor slot, which also meets the
/// shader's scalar loads.
const UPLOAD_ALIGN: u64 = descriptor::SLOT;

/// CP dma moves at most this many bytes per packet (`nvd.h`: 26-bit count),
/// rounded down to dwords.
const DMA_MAX: u64 = ((1 << 26) - 1) & !3;

pub(crate) unsafe extern "system" fn cmd_fill_buffer(
    h: VkCommandBuffer,
    dst: VkBuffer,
    offset: VkDeviceSize,
    size: VkDeviceSize,
    data: u32,
) {
    // SAFETY: this driver's command buffer and buffer.
    let (c, b) = unsafe { (cb(h), handle::<Buffer>(dst)) };
    let size = if size == VK_WHOLE_SIZE {
        (b.size - offset) & !3
    } else {
        size
    };
    let chunks = (0..size).step_by(DMA_MAX as usize);
    let fills = chunks.map(|done| {
        let n = (size - done).min(DMA_MAX);
        DmaCopy {
            dst: b.va + offset + done,
            src: data as u64,
            bytes: n as u32,
            fill: true,
        }
    });
    c.emit_cp_dma(fills);
}

pub(crate) unsafe extern "system" fn cmd_copy_buffer(
    h: VkCommandBuffer,
    src: VkBuffer,
    dst: VkBuffer,
    n: u32,
    regions: *const VkBufferCopy,
) {
    // SAFETY: this driver's command buffer.
    let c = unsafe { cb(h) };
    // SAFETY: this driver's buffers.
    let (s, d) = unsafe { (handle::<Buffer>(src), handle::<Buffer>(dst)) };
    // SAFETY: `regions` holds `n` copies.
    let regions = unsafe { slice(regions, n) };
    let copies = regions.iter().flat_map(|r| {
        (0..r.size).step_by(DMA_MAX as usize).map(move |done| {
            let len = (r.size - done).min(DMA_MAX);
            DmaCopy {
                dst: d.va + r.dstOffset + done,
                src: s.va + r.srcOffset + done,
                bytes: len as u32,
                fill: false,
            }
        })
    });
    c.emit_cp_dma(copies);
}

pub(crate) unsafe extern "system" fn cmd_copy_buffer2(
    h: VkCommandBuffer,
    info: *const VkCopyBufferInfo2,
) {
    // SAFETY: valid info naming this driver's buffers and `regionCount` regions.
    unsafe {
        let info = &*info;
        let regions: Vec<VkBufferCopy> = (0..info.regionCount as usize)
            .map(|i| {
                let r = &*info.pRegions.add(i);
                VkBufferCopy {
                    srcOffset: r.srcOffset,
                    dstOffset: r.dstOffset,
                    size: r.size,
                }
            })
            .collect();
        cmd_copy_buffer(
            h,
            info.srcBuffer,
            info.dstBuffer,
            regions.len() as u32,
            regions.as_ptr(),
        );
    }
}

pub(crate) unsafe extern "system" fn cmd_update_buffer(
    h: VkCommandBuffer,
    dst: VkBuffer,
    offset: VkDeviceSize,
    size: VkDeviceSize,
    data: *const c_void,
) {
    // SAFETY: this driver's command buffer and buffer.
    let (c, b) = unsafe { (cb(h), handle::<Buffer>(dst)) };
    let from = match c.upload(size) {
        Ok((va, cpu)) => {
            // SAFETY: `data` holds `size` bytes (at most 65536), and so
            // does the upload.
            unsafe { core::ptr::copy_nonoverlapping(data.cast::<u8>(), cpu, size as usize) };
            va
        }
        Err(r) => return c.fail(r, "no memory for buffer update data"),
    };
    let to = b.va + offset;
    c.emit_cp_dma([DmaCopy {
        dst: to,
        src: from,
        bytes: size as u32,
        fill: false,
    }]);
}

/// Emit a GFX12 pipeline barrier: split PWS `CS_DONE` barrier for pure
/// compute/transfer synchronization, and full PWS CB/DB + L2/L0 graphics
/// barrier whenever any graphics stage or catch-all stage is involved.
pub(crate) unsafe extern "system" fn cmd_pipeline_barrier(
    h: VkCommandBuffer,
    src: VkPipelineStageFlags,
    dst: VkPipelineStageFlags,
    _dep: VkDependencyFlags,
    nm: u32,
    m: *const VkMemoryBarrier,
    nb: u32,
    b: *const VkBufferMemoryBarrier,
    ni: u32,
    i: *const VkImageMemoryBarrier,
) {
    // SAFETY: this driver's command buffer; barrier arrays hold their counts.
    let (c, dst_access) = unsafe { (cb(h), barrier_dst_access(nm, m, nb, b, ni, i)) };
    barrier(c, (src | dst).into(), dst_access);
}

/// # Safety
/// `m`, `b`, `i` hold `nm`, `nb`, `ni` entries respectively when non-zero.
unsafe fn barrier_dst_access(
    nm: u32,
    m: *const VkMemoryBarrier,
    nb: u32,
    b: *const VkBufferMemoryBarrier,
    ni: u32,
    i: *const VkImageMemoryBarrier,
) -> VkAccessFlags2 {
    let mut dst = 0u64;
    // SAFETY: per the contract above.
    unsafe {
        for x in slice(m, nm) {
            dst |= VkAccessFlags2::from(x.dstAccessMask);
        }
        for x in slice(b, nb) {
            dst |= VkAccessFlags2::from(x.dstAccessMask);
        }
        for x in slice(i, ni) {
            dst |= VkAccessFlags2::from(x.dstAccessMask);
        }
    }
    dst
}

/// Everything recorded before is done and its writes seen by what follows,
/// through the stages `stages` names. The first stage and access flags are
/// the low bits of the second.
fn barrier(c: &mut CommandBuffer, stages: VkPipelineStageFlags2, dst_access: VkAccessFlags2) {
    const PURE_COMPUTE_OR_TRANSFER: VkPipelineStageFlags2 = VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT
        | VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT
        | VK_PIPELINE_STAGE_2_COPY_BIT
        | VK_PIPELINE_STAGE_2_BLIT_BIT
        | VK_PIPELINE_STAGE_2_RESOLVE_BIT
        | VK_PIPELINE_STAGE_2_CLEAR_BIT
        | VK_PIPELINE_STAGE_2_HOST_BIT;
    const COMPUTE_READ_ACCESS: VkAccessFlags2 = VK_ACCESS_2_UNIFORM_READ_BIT
        | VK_ACCESS_2_SHADER_READ_BIT
        | VK_ACCESS_2_TRANSFER_READ_BIT
        | VK_ACCESS_2_MEMORY_READ_BIT
        | VK_ACCESS_2_SHADER_SAMPLED_READ_BIT
        | VK_ACCESS_2_SHADER_STORAGE_READ_BIT;
    let pure_compute = stages != 0 && (stages & !PURE_COMPUTE_OR_TRANSFER) == 0;
    let inv_l0 = (dst_access & COMPUTE_READ_ACCESS) != 0;
    emit_barrier(c, pure_compute, inv_l0);
}

/// The video block runs its packages in order, so it needs none.
fn emit_barrier(c: &mut CommandBuffer, pure_compute: bool, inv_l0: bool) {
    match c.kind {
        CmdKind::Video => {}
        CmdKind::Compute => {
            let gcr = if pure_compute {
                if inv_l0 { Pm4Builder::LANE_CACHES } else { 0 }
            } else {
                Pm4Builder::EVERY_CACHE
            };
            c.emit(|p| p.mec_barrier(gcr));
        }
        CmdKind::Graphics => {
            if pure_compute {
                if let Some(pending) = &mut c.pending_compute {
                    *pending |= inv_l0;
                } else {
                    c.emit_raw(|p, _| p.compute_release());
                    c.pending_compute = Some(inv_l0);
                }
            } else {
                c.emit(|p| p.graphics_barrier());
            }
        }
    }
}

fn dep_info(dep: &VkDependencyInfo) -> (VkPipelineStageFlags2, VkAccessFlags2) {
    let mut stages = 0u64;
    let mut dst_access = 0u64;
    // SAFETY: `dep`'s barrier arrays hold their counts.
    unsafe {
        for i in 0..dep.memoryBarrierCount as usize {
            let b = &*dep.pMemoryBarriers.add(i);
            stages |= b.srcStageMask | b.dstStageMask;
            dst_access |= b.dstAccessMask;
        }
        for i in 0..dep.bufferMemoryBarrierCount as usize {
            let b = &*dep.pBufferMemoryBarriers.add(i);
            stages |= b.srcStageMask | b.dstStageMask;
            dst_access |= b.dstAccessMask;
        }
        for i in 0..dep.imageMemoryBarrierCount as usize {
            let b = &*dep.pImageMemoryBarriers.add(i);
            stages |= b.srcStageMask | b.dstStageMask;
            dst_access |= b.dstAccessMask;
        }
    }
    (stages, dst_access)
}

pub(crate) unsafe extern "system" fn cmd_pipeline_barrier2(
    h: VkCommandBuffer,
    dep: *const VkDependencyInfo,
) {
    // SAFETY: this driver's command buffer; valid dependency info.
    let (stages, dst_access) = unsafe { dep_info(&*dep) };
    // SAFETY: this driver's command buffer.
    barrier(unsafe { cb(h) }, stages, dst_access);
}

pub(crate) unsafe extern "system" fn cmd_bind_pipeline(
    h: VkCommandBuffer,
    point: VkPipelineBindPoint,
    p: VkPipeline,
) {
    // SAFETY: this driver's command buffer and pipeline.
    unsafe {
        let pipe = handle::<Pipeline>(p);
        let st = &mut cb(h).state;
        match (point, pipe) {
            (VK_PIPELINE_BIND_POINT_COMPUTE, Pipeline::Compute(c)) => {
                st.compute = Some(c);
            }
            (_, Pipeline::Graphics(g)) => {
                let g: &GraphicsPipeline = g;
                st.graphics = Some(g);
                st.draw = dynamic::bind(&st.draw, &g.draw, g.dynamic);
            }
            _ => {
                cb(h).fail(VK_ERROR_UNKNOWN, "pipeline bind point mismatch");
            }
        }
    }
}

pub(crate) unsafe extern "system" fn cmd_push_constants(
    h: VkCommandBuffer,
    _layout: VkPipelineLayout,
    _stages: VkShaderStageFlags,
    offset: u32,
    size: u32,
    values: *const c_void,
) {
    // SAFETY: this driver's command buffer; `values` holds `size` bytes.
    unsafe {
        let c = cb(h);
        let end = offset as usize + size as usize;
        if end > c.state.push.len() {
            return c.fail(VK_ERROR_UNKNOWN, "push constants past the limit");
        }
        core::ptr::copy_nonoverlapping(
            values.cast::<u8>(),
            c.state.push[offset as usize..].as_mut_ptr(),
            size as usize,
        );
    }
}

pub(crate) unsafe extern "system" fn cmd_dispatch(h: VkCommandBuffer, x: u32, y: u32, z: u32) {
    // SAFETY: this driver's command buffer.
    unsafe { dispatch(h, [x, y, z].into()) }
}

pub(crate) unsafe extern "system" fn cmd_dispatch_base(
    h: VkCommandBuffer,
    bx: u32,
    by: u32,
    bz: u32,
    x: u32,
    y: u32,
    z: u32,
) {
    let grid = Grid {
        base: [bx, by, bz],
        count: [x, y, z],
    };
    // SAFETY: this driver's command buffer.
    unsafe { dispatch(h, Groups::Given(grid)) }
}

pub(crate) unsafe extern "system" fn cmd_dispatch_indirect(
    h: VkCommandBuffer,
    buffer: VkBuffer,
    offset: VkDeviceSize,
) {
    // SAFETY: this driver's command buffer and buffer.
    unsafe { dispatch(h, Groups::At(handle::<Buffer>(buffer).va + offset)) }
}

pub(crate) unsafe extern "system" fn cmd_execute_commands(
    h: VkCommandBuffer,
    n: u32,
    buffers: *const VkCommandBuffer,
) {
    // SAFETY: this driver's recording primary and `n` executable secondaries.
    let (c, buffers) = unsafe { (cb(h), slice(buffers, n)) };
    for &b in buffers {
        // SAFETY: as above.
        match unsafe { ended(b) } {
            Some(e) => c.execute(e),
            None => c.fail(
                VK_ERROR_UNKNOWN,
                "executing a command buffer whose recording has not ended",
            ),
        }
    }
}

/// # Safety
/// `h` is this driver's command buffer.
unsafe fn dispatch(h: VkCommandBuffer, groups: Groups) {
    // SAFETY: per the contract above.
    let c = unsafe { cb(h) };
    let Some(pipe) = c.state.compute else {
        return c.fail(VK_ERROR_UNKNOWN, "dispatch without a compute pipeline");
    };
    // SAFETY: a bound pipeline outlives the recording that uses it.
    let pipe = unsafe { &*pipe };
    let Ok(push_va) = c.upload_push(pipe.shader.user_data.push) else {
        return;
    };
    let scratch = match c.scratch(true, pipe.shader.scratch_bytes_per_wave) {
        Ok(s) => s,
        Err(r) => return c.fail(r, "no memory for compute scratch ring"),
    };
    let ips = c.device().shared.props.ips;
    let state = *c.state;
    let ds = DispatchShader {
        code_va: pipe.code.va,
        shader: &pipe.shader,
        push_va,
        scratch,
    };
    c.emitted = None;
    let kind = c.kind.pm4_kind();
    let pending = c.pending_compute.take();
    c.emit_raw(|p, _| emit_dispatch(p, &ips, kind, &ds, &state, groups, pending));
}

pub(crate) unsafe extern "system" fn cmd_bind_descriptor_sets(
    h: VkCommandBuffer,
    _point: VkPipelineBindPoint,
    _layout: VkPipelineLayout,
    first: u32,
    n: u32,
    sets: *const VkDescriptorSet,
    ndyn: u32,
    dyn_offsets: *const u32,
) {
    // SAFETY: this driver's command buffer; `sets` holds `n` of its sets and
    // `dyn_offsets` `ndyn` offsets.
    let (c, offsets) = unsafe { (cb(h), slice(dyn_offsets, ndyn)) };
    let mut taken = 0;
    for i in 0..n as usize {
        if first as usize + i >= c.state.sets.len() {
            return c.fail(VK_ERROR_UNKNOWN, "descriptor set index past the limit");
        }
        // SAFETY: as above.
        let set = unsafe { handle::<Set>(*sets.add(i)) };
        let k = set.dynamic_count();
        let Some(mine) = offsets.get(taken..taken + k) else {
            return c.fail(
                VK_ERROR_UNKNOWN,
                "fewer dynamic offsets than dynamic buffers",
            );
        };
        taken += k;
        // A set with dynamic buffers is bound as a copy with each moved by
        // its offset, so the shader finds every binding where it always does.
        let va = if k == 0 {
            set.va
        } else {
            let mut words = vec![0; (set.bytes() / 4) as usize];
            if let Err(why) = set.with_offsets(mine, &mut words) {
                return c.fail(VK_ERROR_UNKNOWN, why);
            }
            match c.upload_words(&words) {
                Ok(va) => va,
                Err(r) => return c.fail(r, "no memory for a dynamic set's copy"),
            }
        };
        c.state.sets[first as usize + i] = va;
    }
}

/// Set or reset an event once all work recorded before it has finished: an
/// end-of-pipe write, whatever the stage mask (later is always correct). On
/// the video queue, the block's write after the packages before it.
fn cmd_write_event(h: VkCommandBuffer, e: VkEvent, value: u64) {
    // SAFETY: this driver's command buffer and event.
    let (c, va) = unsafe { (cb(h), handle::<Event>(e).va()) };
    if c.kind.is_video() {
        c.push_words(&stel_core::vcn::messages::write_memory(va, value as u32));
        return;
    }
    c.emit(|p| p.put(&release_mem_fence64(va, value, FenceSignal::Silent)));
}

/// The video block cannot wait: it runs its packages in order, so an event
/// set before on its queue is met, and one set elsewhere is not waited for.
fn wait_event(c: &mut CommandBuffer, va: u64) {
    if !c.kind.is_video() {
        c.emit(|p| p.wait_mem_geq(va, 1, u32::MAX));
    }
}

pub(crate) unsafe extern "system" fn cmd_set_event(
    h: VkCommandBuffer,
    e: VkEvent,
    _stages: VkPipelineStageFlags,
) {
    cmd_write_event(h, e, 1);
}

pub(crate) unsafe extern "system" fn cmd_reset_event(
    h: VkCommandBuffer,
    e: VkEvent,
    _stages: VkPipelineStageFlags,
) {
    cmd_write_event(h, e, 0);
}

/// The command processor waits for every event to be set, then a barrier
/// as `cmd_pipeline_barrier`'s: what the host or earlier work wrote before
/// setting one may sit stale in a cache this work reads through.
pub(crate) unsafe extern "system" fn cmd_wait_events(
    h: VkCommandBuffer,
    n: u32,
    events: *const VkEvent,
    src: VkPipelineStageFlags,
    dst: VkPipelineStageFlags,
    nm: u32,
    m: *const VkMemoryBarrier,
    nb: u32,
    b: *const VkBufferMemoryBarrier,
    ni: u32,
    i: *const VkImageMemoryBarrier,
) {
    // SAFETY: this driver's command buffer; `events` holds `n` of its events.
    let c = unsafe { cb(h) };
    for idx in 0..n as usize {
        // SAFETY: as above.
        let va = unsafe { handle::<Event>(*events.add(idx)) }.va();
        wait_event(c, va);
    }
    // SAFETY: barrier arrays hold their counts.
    let dst_access = unsafe { barrier_dst_access(nm, m, nb, b, ni, i) };
    barrier(c, (src | dst).into(), dst_access);
}

pub(crate) unsafe extern "system" fn cmd_set_event2(
    h: VkCommandBuffer,
    e: VkEvent,
    _dep: *const VkDependencyInfo,
) {
    cmd_write_event(h, e, 1);
}

pub(crate) unsafe extern "system" fn cmd_reset_event2(
    h: VkCommandBuffer,
    e: VkEvent,
    _stage: VkPipelineStageFlags2,
) {
    cmd_write_event(h, e, 0);
}

pub(crate) unsafe extern "system" fn cmd_wait_events2(
    h: VkCommandBuffer,
    n: u32,
    events: *const VkEvent,
    deps: *const VkDependencyInfo,
) {
    // SAFETY: this driver's command buffer; `events` and `deps` hold `n` entries.
    let c = unsafe { cb(h) };
    let mut stages = 0u64;
    let mut dst_access = 0u64;
    for i in 0..n as usize {
        // SAFETY: as above.
        unsafe {
            let va = handle::<Event>(*events.add(i)).va();
            wait_event(c, va);
            let (s, a) = dep_info(&*deps.add(i));
            stages |= s;
            dst_access |= a;
        }
    }
    barrier(c, stages, dst_access);
}

pub(crate) unsafe extern "system" fn cmd_begin_video_coding(
    h: VkCommandBuffer,
    info: *const VkVideoBeginCodingInfoKHR,
) {
    // SAFETY: this driver's command buffer; a valid begin info, its slots
    // holding their count.
    unsafe {
        let i = &*info;
        let slots = slice(i.pReferenceSlots, i.referenceSlotCount);
        cb(h).coding = Some(Coding {
            session: i.videoSession,
            parameters: i.videoSessionParameters,
            bound: slots
                .iter()
                .filter_map(|s| 1u32.checked_shl(u32::try_from(s.slotIndex).ok()?))
                .fold(0, |bound, slot| bound | slot),
        });
    }
}

pub(crate) unsafe extern "system" fn cmd_end_video_coding(
    h: VkCommandBuffer,
    _info: *const VkVideoEndCodingInfoKHR,
) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).coding = None };
}

pub(crate) unsafe extern "system" fn cmd_control_video_coding(
    h: VkCommandBuffer,
    info: *const VkVideoCodingControlInfoKHR,
) {
    // SAFETY: this driver's command buffer; a valid control info.
    unsafe {
        if (*info).flags & VK_VIDEO_CODING_CONTROL_RESET_BIT_KHR == 0 {
            return;
        }
        let c = cb(h);
        let Some(session) = c.coding.map(|k| k.session) else {
            return c.fail(VK_ERROR_UNKNOWN, "a video control outside a coding scope");
        };
        let session = handle::<VideoSession>(session);
        record_video(c, CREATE_MESSAGE_BYTES, |va, message| {
            decode::reset(session, va, message)
        });
    }
}

/// # Safety
/// `r` is valid and names this driver's view, of this driver's image.
unsafe fn picture_of(r: &VkVideoPictureResourceInfoKHR) -> Option<Picture> {
    // SAFETY: per the contract above.
    unsafe {
        let view = handle::<ImageView>(r.imageViewBinding);
        decode::picture(handle::<Image>(view.image))
    }
}

pub(crate) unsafe extern "system" fn cmd_decode_video(
    h: VkCommandBuffer,
    info: *const VkVideoDecodeInfoKHR,
) {
    // SAFETY: this driver's command buffer; a valid decode info, with its
    // chain, slots and pictures, naming this driver's objects.
    unsafe {
        let c = cb(h);
        let Some(coding) = c.coding else {
            return c.fail(VK_ERROR_UNKNOWN, "a decode outside a coding scope");
        };
        decode_video(c, coding, &*info);
    }
}

/// # Safety
/// As `cmd_decode_video`'s; `coding`'s session and parameters this driver's.
unsafe fn decode_video(c: &mut CommandBuffer, coding: Coding, i: &VkVideoDecodeInfoKHR) {
    // SAFETY: per the contract above; each picture info's pointers valid,
    // its lists holding their counts.
    unsafe {
        let session = handle::<VideoSession>(coding.session);
        if coding.parameters == 0 {
            return c.fail(VK_ERROR_UNKNOWN, "a decode without session parameters");
        }
        let params = handle::<Parameters>(coding.parameters);
        let codec = session.card.codec;
        let slot = |s: &VkVideoReferenceSlotInfoKHR| {
            let index = u8::try_from(s.slotIndex)
                .ok()
                .filter(|&i| i < codec.slot_end())?;
            Some((index, picture_of(&*s.pPictureResource)?))
        };
        let setup = match i.pSetupReferenceSlot.as_ref() {
            None => Some(None),
            Some(s) => slot(s).map(Some),
        };
        let slots = slice(i.pReferenceSlots, i.referenceSlotCount);
        let refs: Option<Vec<(u8, Picture)>> = slots.iter().map(slot).collect();
        let invalid = "a decode naming a picture that is not nv12, or a slot past the last";
        let Some(target) = picture_of(&i.dstPictureResource) else {
            return c.fail(VK_ERROR_UNKNOWN, invalid);
        };
        let (Some(setup), Some(refs)) = (setup, refs) else {
            return c.fail(VK_ERROR_UNKNOWN, invalid);
        };
        let coded = match codec {
            Codec::H264 => {
                let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PICTURE_INFO_KHR;
                let Some(h264) = find_in_chain(i.pNext as *mut c_void, ty) else {
                    return c.fail(VK_ERROR_UNKNOWN, "a decode without its H.264 picture info");
                };
                let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_DPB_SLOT_INFO_KHR;
                let info = |s: &VkVideoReferenceSlotInfoKHR| {
                    let dpb = find_in_chain(s.pNext as *mut c_void, ty)?;
                    Some(*(*dpb.cast::<VkVideoDecodeH264DpbSlotInfoKHR>()).pStdReferenceInfo)
                };
                let Some(infos) = slots.iter().map(info).collect() else {
                    return c.fail(VK_ERROR_UNKNOWN, "a reference without its H.264 info");
                };
                let h264 = &*h264.cast::<VkVideoDecodeH264PictureInfoKHR>();
                Coded::H264(&*h264.pStdPictureInfo, infos)
            }
            Codec::Av1 => {
                let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_PICTURE_INFO_KHR;
                let Some(av1) = find_in_chain(i.pNext as *mut c_void, ty) else {
                    return c.fail(VK_ERROR_UNKNOWN, "a decode without its AV1 picture info");
                };
                let av1 = &*av1.cast::<VkVideoDecodeAV1PictureInfoKHR>();
                let std = &*av1.pStdPictureInfo;
                let tile_info = &*std.pTileInfo;
                Coded::Av1 {
                    frame: card_av1::Frame {
                        info: std,
                        tile_info,
                        tile_sbs: (
                            slice(tile_info.pWidthInSbsMinus1, tile_info.TileCols),
                            slice(tile_info.pHeightInSbsMinus1, tile_info.TileRows),
                        ),
                        quantization: &*std.pQuantization,
                        segmentation: std.pSegmentation.as_ref(),
                        loop_filter: &*std.pLoopFilter,
                        cdef: std.pCDEF.as_ref(),
                        restoration: std.pLoopRestoration.as_ref(),
                        global_motion: std.pGlobalMotion.as_ref(),
                        film_grain: std.pFilmGrain.as_ref(),
                        tiles: (
                            slice(av1.pTileOffsets, av1.tileCount),
                            slice(av1.pTileSizes, av1.tileCount),
                        ),
                    },
                    names: av1.referenceNameSlotIndices,
                    extent: i.dstPictureResource.codedExtent,
                }
            }
        };
        let src = handle::<Buffer>(i.srcBuffer);
        let d = Decode {
            bitstream: (src.va + i.srcBufferOffset, i.srcBufferRange as u32),
            target,
            setup,
            refs: &refs,
            bound: coding.bound,
            coded,
        };
        record_video(c, MESSAGE_BYTES, |va, message| {
            decode::decode(session, params, &d, va, message)
        });
    }
}

/// `f` writes a message of `bytes` where the block will read it.
fn record_video(
    c: &mut CommandBuffer,
    bytes: usize,
    f: impl FnOnce(u64, &mut [u8]) -> Result<Package, &'static str>,
) {
    let (va, cpu) = match c.upload_on(bytes as u64, MESSAGE_ALIGN) {
        Ok(at) => at,
        Err(r) => return c.fail(r, "no memory for a video message"),
    };
    // SAFETY: the upload is `bytes` long, and this recording's alone.
    let message = unsafe { slice_mut(cpu, bytes) };
    match f(va, message) {
        Ok(package) => c.push_words(&package),
        Err(why) => c.fail(VK_ERROR_UNKNOWN, why),
    }
}
