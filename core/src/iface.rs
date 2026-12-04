use super::device::{Device, VideoQueue};
use super::error::{Error, ErrorKind};
use super::mem::{BLOCK_SIZE, VramBlock};
use super::platform::{LogLevel, Platform};
pub use super::pm4::IndirectBuffer;
use super::pm4::{GFX_RING_BYTES, OFF_FENCE, Ring};
use super::props::DeviceProps;
use super::vm::AddressSpace;
pub use super::vm::MemType;

const RING_FULL_WAIT_NS: u64 = 5_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub va: u64,
    pub bytes: u64,
    pub cpu: *mut u8,
    pub handle: u64,
}

// SAFETY: `cpu` views device memory that lives until `free`.
unsafe impl Send for Memory {}

impl Memory {
    fn holds(&self, at: usize, bytes: usize) -> bool {
        at.checked_add(bytes)
            .is_some_and(|end| end as u64 <= self.bytes)
    }

    /// Whether the bytes lay within the memory, and so were written.
    #[must_use]
    pub fn write(&self, at: usize, bytes: &[u8]) -> bool {
        let holds = self.holds(at, bytes.len());
        if holds {
            // SAFETY: the memory is live and its cpu view spans `self.bytes`, as checked.
            unsafe {
                core::ptr::copy_nonoverlapping(bytes.as_ptr(), self.cpu.add(at), bytes.len())
            };
        }
        holds
    }

    /// Whether `out` lay within the memory, and so was filled.
    #[must_use]
    pub fn read(&self, at: usize, out: &mut [u8]) -> bool {
        let holds = self.holds(at, out.len());
        if holds {
            // SAFETY: as in `write`.
            unsafe {
                core::ptr::copy_nonoverlapping(self.cpu.add(at), out.as_mut_ptr(), out.len())
            };
        }
        holds
    }
}

/// A live queue handle above the interface.
///
/// Carries only the queue's id and a read-only view of its fence word; no
/// ring, write pointer, doorbell or hdp pointer crosses the interface.
#[derive(Debug, Clone, Copy)]
pub struct Queue {
    pub id: u32,
    fence: *const u64,
}

// SAFETY: `fence` is a read-only view of device memory live until `destroy_queue`.
unsafe impl Send for Queue {}
// SAFETY: `fence` is only read via volatile loads.
unsafe impl Sync for Queue {}

impl Queue {
    /// Construct a queue handle from its id and a read-only view of its fence word.
    ///
    /// # Safety
    /// `fence` must point to a live, 8-byte aligned, readable fence word until
    /// `destroy_queue` is called.
    pub const unsafe fn from_raw(id: u32, fence: *const u64) -> Self {
        Self { id, fence }
    }

    /// The highest sequence number written to this queue's fence word.
    ///
    /// A process's own indirect buffers can write this word, so it speaks only
    /// for its own process's work.
    pub fn completed(&self) -> u64 {
        // SAFETY: `fence` is the queue's fence word, live until `destroy_queue`.
        unsafe { core::ptr::read_volatile(self.fence) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub pitch_pixels: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocks {
    Any,
    /// Adjacent, as a surface the display scans out of the framebuffer
    /// aperture must be. Only the Vulkan driver knows which memory another
    /// process may scan out, so it asks for this on all it may share.
    Adjacent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrmNodes {
    pub primary: Option<(u32, u32)>,
    pub render: Option<(u32, u32)>,
}

pub trait Interface {
    fn props(&self) -> &DeviceProps;
    fn free_vram(&self) -> u64;

    /// Whole blocks, placed as `blocks` says, which the gpu reaches through
    /// its l2 or around it as `mtype` says. Through it (`MemType::Nc`) is
    /// what work should use: the l2 is dropped as work begins and written
    /// back as it ends. Around it (`MemType::Uc`) is for a word the cpu and
    /// the gpu pass to each other while work runs, as an event is.
    fn alloc(&mut self, bytes: u64, blocks: Blocks, mtype: MemType) -> Result<Memory, Error>;
    /// Unmap and release `mem`; the caller has no work still using it.
    fn free(&mut self, mem: Memory) -> Result<(), Error>;
    /// A new name another process can `accept` to map the same blocks
    /// (under Linux, a dma-buf fd), which the caller owns.
    fn share(&mut self, mem: &Memory) -> Result<u64, Error> {
        Err(ErrorKind::Unsupported.at("share memory", mem.va, 0u8))
    }
    /// Map the blocks `name` shares into this open. The name is consumed
    /// when this succeeds and stays the caller's when it fails.
    fn accept(&mut self, name: u64) -> Result<Memory, Error> {
        Err(ErrorKind::Unsupported.at("accept memory", name, 0u8))
    }
    /// Whether `accept` would map what `name` shares. The name stays the
    /// caller's.
    fn accepts(&mut self, _name: u64) -> bool {
        false
    }
    /// Sleep until the sync file `name` (another party's work; under Linux
    /// a sync_file fd) signals, and release it. The name is consumed when
    /// this succeeds and stays the caller's when it fails.
    fn wait_file(&mut self, name: u64) -> Result<(), Error> {
        Err(ErrorKind::Unsupported.at("wait on a sync file", name, 0u8))
    }
    /// A new sync file (under Linux, a sync_file fd), which the caller owns,
    /// that signals once `queue` reaches `seq`, a number `submit` returned.
    /// Like the fence word, it speaks only for this process's work.
    fn sync_file(&mut self, queue: &Queue, seq: u64) -> Result<u64, Error> {
        Err(ErrorKind::Unsupported.at("sync file for a queue point", seq, queue.id))
    }
    fn drm(&self) -> Option<DrmNodes> {
        None
    }

    fn create_queue(&mut self, engine: Engine) -> Result<Queue, Error>;
    fn destroy_queue(&mut self, queue: Queue) -> Result<(), Error>;
    /// Submit `ibs` in order on `queue`, end with a fence write, and return
    /// the submission's sequence number. An empty slice is a submission too.
    /// Waits for ring space if the ring is full.
    fn submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error>;
    /// Sleep until `queue`'s fence word reaches `value`, a number `submit`
    /// returned, or `timeout_ns` passes; true if it was reached.
    ///
    /// A process's indirect buffers can write its own fence word, so this word
    /// speaks only for its own process's work.
    fn wait(&mut self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error>;
    /// Flush the host data path write buffer so CPU writes to VRAM made
    /// outside a submission (such as setting an event) are visible to the GPU.
    fn flush_hdp(&mut self) -> Result<(), Error>;

    fn mode(&self) -> Option<Mode> {
        None
    }
    fn flip(&mut self, va: u64) -> Result<(), Error> {
        Err(ErrorKind::Unsupported.at("flip", va, 0u8))
    }
}

pub const MAX_QUEUES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Graphics,
    /// The video block. Its indirect buffers are the block's messages, not
    /// packets.
    Video,
}

pub struct Local<P: Platform> {
    dev: Device<P>,
    space: AddressSpace,
    queues: [Option<(Ring, *mut u8)>; MAX_QUEUES],
    /// The video queues, whose ids follow the graphics queues'.
    video: [Option<(VideoQueue, *mut u8)>; MAX_QUEUES],
}

fn video_slot(queue: &Queue) -> Option<usize> {
    (queue.id as usize).checked_sub(MAX_QUEUES)
}

impl<P: Platform> Local<P> {
    pub fn open(platform: P) -> Result<Self, Error> {
        Self::from_device(Device::bring_up(platform)?)
    }

    pub fn from_device(mut dev: Device<P>) -> Result<Self, Error> {
        let space = match dev.create_address_space() {
            Ok(s) => s,
            Err(e) => {
                if let Err(t) = dev.shutdown_in_place() {
                    dev.platform().log(
                        LogLevel::Error,
                        format_args!("shutdown after the failed open: {t}"),
                    );
                }
                return Err(e);
            }
        };
        Ok(Self {
            dev,
            space,
            queues: [const { None }; MAX_QUEUES],
            video: [const { None }; MAX_QUEUES],
        })
    }

    pub fn close(mut self) -> Result<P, Error> {
        let mut first = None;
        for slot in 0..MAX_QUEUES {
            if let Some((ring, view)) = self.queues[slot].take() {
                self.dev.platform().vram_unview(view, 1);
                if let Err(e) = self
                    .dev
                    .destroy_gfx_queue(ring.into_queue(), &mut self.space)
                {
                    first.get_or_insert(e);
                }
            }
            if let Some((queue, view)) = self.video[slot].take() {
                self.dev.platform().vram_unview(view, 1);
                if let Err(e) = self.dev.destroy_video_queue(queue, &mut self.space) {
                    first.get_or_insert(e);
                }
            }
        }
        if let Err(e) = self.dev.destroy_address_space(self.space) {
            first.get_or_insert(e);
        }
        let p = self.dev.shutdown()?;
        match first {
            Some(e) => Err(e),
            None => Ok(p),
        }
    }

    pub fn block_at(&self, va: u64) -> Result<Option<VramBlock>, Error> {
        self.space.mapped_block(self.dev.platform(), va)
    }

    pub fn device(&mut self) -> &mut Device<P> {
        &mut self.dev
    }

    fn create_video_queue(&mut self) -> Result<Queue, Error> {
        let slot = self
            .video
            .iter()
            .position(Option::is_none)
            .ok_or(ErrorKind::QueueFull.at("video queues per open", 0u8, MAX_QUEUES))?;
        let q = self.dev.create_video_queue(&mut self.space)?;
        let p = self.dev.platform();
        let view = p.vram_view(1).and_then(|v| {
            p.vram_view_block(v, 0, q.block.offset())
                .map(|_| v)
                .inspect_err(|_| p.vram_unview(v, 1))
        });
        match view {
            Ok(v) => {
                self.video[slot] = Some((q, v));
                // SAFETY: `v` maps the queue's 2 MiB block until `destroy_queue`;
                // `OFF_FENCE` is 8-byte aligned within it.
                let fence = unsafe { v.add(OFF_FENCE as usize).cast() };
                // SAFETY: as above.
                Ok(unsafe { Queue::from_raw((MAX_QUEUES + slot) as u32, fence) })
            }
            Err(e) => {
                if let Err(d) = self.dev.destroy_video_queue(q, &mut self.space) {
                    self.dev.platform().log(
                        LogLevel::Error,
                        format_args!("destroying a video queue after its view failed: {d}"),
                    );
                }
                Err(e)
            }
        }
    }

    fn wait_video(
        &mut self,
        queue: VideoQueue,
        value: u64,
        timeout_ns: u64,
    ) -> Result<bool, Error> {
        if value > queue.submitted() {
            return Err(ErrorKind::InvalidArgument
                .at("wait seq submitted", 0u8, value)
                .want(queue.submitted()));
        }
        // No interrupts under this host: the ring is handed its next job as
        // it is polled.
        for _ in 0..timeout_ns.div_ceil(1_000_000) {
            for _ in 0..50 {
                if queue.completed(self.dev.platform()) >= value {
                    return Ok(true);
                }
                self.dev.pump_video()?;
                self.dev.platform().delay_us(20);
            }
            self.dev.watch_video(1)?;
        }
        Ok(queue.completed(self.dev.platform()) >= value)
    }

    pub fn try_submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        if let Some((video, _)) = video_slot(queue).and_then(|s| self.video.get_mut(s)?.as_mut()) {
            return self.dev.submit_video(&self.space, video, ibs);
        }
        let (ring, _) = self
            .queues
            .get_mut(queue.id as usize)
            .and_then(Option::as_mut)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, queue.id))?;
        self.dev.submit(ring, ibs)
    }

    pub fn read_ring(&self, queue: &Queue, dst: &mut [u8]) -> Result<(), Error> {
        if dst.len() != GFX_RING_BYTES as usize {
            return Err(ErrorKind::InvalidArgument
                .at("ring dump byte length", 0u8, dst.len())
                .want(GFX_RING_BYTES));
        }
        let (ring, _) = self
            .queues
            .get(queue.id as usize)
            .and_then(Option::as_ref)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, queue.id))?;
        self.dev
            .platform()
            .vram_read_bytes(ring.queue().ring_dword(0), dst);
        Ok(())
    }
}

impl<P: Platform> Local<P> {
    fn view(&self, va: u64, blocks: usize) -> Result<*mut u8, Error> {
        let p = self.dev.platform();
        let view = p.vram_view(blocks)?;
        for i in 0..blocks {
            let at = va + (i as u64) * BLOCK_SIZE;
            let shown = self
                .space
                .mapped_block(p, at)?
                .ok_or(ErrorKind::InvalidArgument.at("mapped block at va", at, 0u8))
                .and_then(|b| p.vram_view_block(view, i, b.offset()));
            if let Err(e) = shown {
                p.vram_unview(view, blocks);
                return Err(e);
            }
        }
        Ok(view)
    }
}

impl<P: Platform> Interface for Local<P> {
    fn props(&self) -> &DeviceProps {
        self.dev.props()
    }

    fn free_vram(&self) -> u64 {
        self.dev.free_vram_bytes()
    }

    fn alloc(&mut self, bytes: u64, placed: Blocks, mtype: MemType) -> Result<Memory, Error> {
        let blocks = bytes.div_ceil(BLOCK_SIZE).max(1);
        let va = self.dev.alloc_and_map(
            &mut self.space,
            blocks as u32,
            placed == Blocks::Adjacent,
            mtype,
        )?;
        match self.view(va, blocks as usize) {
            Ok(cpu) => Ok(Memory {
                va,
                bytes: blocks * BLOCK_SIZE,
                cpu,
                handle: va,
            }),
            Err(e) => {
                if let Err(u) = self.dev.unmap_and_free(&mut self.space, va, blocks as u32) {
                    self.dev.platform().log(
                        LogLevel::Error,
                        format_args!("unmapping {va:#x} after its view failed: {u}"),
                    );
                }
                Err(e)
            }
        }
    }

    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        let blocks = (mem.bytes / BLOCK_SIZE) as u32;
        self.dev.platform().vram_unview(mem.cpu, blocks as usize);
        self.dev.unmap_and_free(&mut self.space, mem.va, blocks)
    }

    fn create_queue(&mut self, engine: Engine) -> Result<Queue, Error> {
        if engine == Engine::Video {
            return self.create_video_queue();
        }
        let slot = self
            .queues
            .iter()
            .position(Option::is_none)
            .ok_or(ErrorKind::QueueFull.at("queues per open", 0u8, MAX_QUEUES))?;
        let q = self.dev.create_gfx_queue(&mut self.space, slot as u32)?;
        let p = self.dev.platform();
        let view = p.vram_view(1).and_then(|v| {
            p.vram_view_block(v, 0, q.mem_block.offset())
                .map(|_| v)
                .inspect_err(|_| p.vram_unview(v, 1))
        });
        match view {
            Ok(v) => {
                // SAFETY: `v` maps the queue's 2 MiB block until `destroy_queue`;
                // `OFF_FENCE` is 8-byte aligned within it.
                let handle =
                    unsafe { Queue::from_raw(slot as u32, v.add(OFF_FENCE as usize).cast()) };
                self.queues[slot] = Some((Ring::new(q), v));
                Ok(handle)
            }
            Err(e) => {
                if let Err(d) = self.dev.destroy_gfx_queue(q, &mut self.space) {
                    self.dev.platform().log(
                        LogLevel::Error,
                        format_args!("destroying a queue after its view failed: {d}"),
                    );
                }
                Err(e)
            }
        }
    }

    fn destroy_queue(&mut self, queue: Queue) -> Result<(), Error> {
        if let Some((video, view)) = video_slot(&queue).and_then(|s| self.video.get_mut(s)?.take())
        {
            self.dev.platform().vram_unview(view, 1);
            return self.dev.destroy_video_queue(video, &mut self.space);
        }
        let (ring, view) = self
            .queues
            .get_mut(queue.id as usize)
            .and_then(Option::take)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, queue.id))?;
        self.dev.platform().vram_unview(view, 1);
        self.dev
            .destroy_gfx_queue(ring.into_queue(), &mut self.space)
    }

    fn submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        loop {
            match self.try_submit(queue, ibs) {
                Ok(seq) => return Ok(seq),
                Err(e) if e.kind == ErrorKind::QueueFull => {
                    let next = queue.completed().saturating_add(1);
                    if !self.wait(queue, next, RING_FULL_WAIT_NS)? {
                        return Err(e);
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn wait(&mut self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        if let Some(&(video, _)) = video_slot(queue).and_then(|s| self.video.get(s)?.as_ref()) {
            return self.wait_video(video, value, timeout_ns);
        }
        // The fence word lives in the process's writable queue page, so a
        // process's own indirect buffers can forge it. It speaks only for that
        // process's work; the core never trusts it for memory reclamation or
        // cross-process isolation.
        let (ring, _) = self
            .queues
            .get_mut(queue.id as usize)
            .and_then(Option::as_mut)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, queue.id))?;
        if value > ring.submitted() {
            return Err(ErrorKind::InvalidArgument
                .at("wait seq submitted", 0u8, value)
                .want(ring.submitted()));
        }
        // No interrupts under this host: poll every 20 us, and watch the
        // queue after each millisecond of polling. A poll takes at least its
        // 20 us, so a hang is never judged sooner than it is.
        for _ in 0..timeout_ns.div_ceil(1_000_000) {
            for _ in 0..50 {
                if ring.completed(self.dev.platform()) >= value {
                    return Ok(true);
                }
                self.dev.platform().delay_us(20);
            }
            self.dev.watch(ring, 1)?;
        }
        Ok(ring.completed(self.dev.platform()) >= value)
    }

    fn flush_hdp(&mut self) -> Result<(), Error> {
        self.dev.flush_hdp();
        Ok(())
    }
}
