use super::device::{Device, Work};
use super::error::{Error, ErrorKind};
use super::mem::{BLOCK_SIZE, PAGES_PER_BLOCK, VramBlock};
use super::platform::{DmaBuf, Host, LogLevel, block};
pub use super::pm4::IndirectBuffer;
use super::pm4::{GFX_RING_BYTES, OFF_FENCE, Ring};
use super::props::DeviceProps;
use super::step;
pub use super::vm::MemType;
use super::vm::{AddressSpace, BusRun, PagePerms};

const RING_FULL_WAIT_NS: u64 = 5_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub va: u64,
    pub bytes: u64,
    pub cpu: *mut u8,
    pub handle: u64,
    pub kind: MemoryKind,
}

// SAFETY: `cpu` views device memory that lives until `free`.
unsafe impl Send for Memory {}

impl Memory {
    fn holds(&self, at: usize, bytes: usize) -> bool {
        !self.cpu.is_null()
            && at
                .checked_add(bytes)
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
    Host,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryKind {
    Vram,
    Host,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrmNodes {
    pub primary: Option<(u32, u32)>,
    pub render: Option<(u32, u32)>,
}

pub trait Interface {
    fn props(&self) -> &DeviceProps;
    fn free_vram(&mut self) -> u64;
    fn host_memory(&self) -> u64 {
        0
    }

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
    /// The kind of memory `name` shares, if `accept` would map it. The name
    /// stays the caller's.
    fn accepts(&mut self, _name: u64) -> Option<MemoryKind> {
        None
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

pub trait Sleep {
    fn wait(&self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error>;
    /// Sleep until the sync file `name` (another party's work; under Linux
    /// a sync_file fd) signals, and release it. The name is consumed when
    /// this succeeds and stays the caller's when it fails.
    fn wait_file(&self, name: u64) -> Result<(), Error>;
}

/// Per open, which all of a process's devices share.
pub const MAX_QUEUES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Graphics,
    Compute,
    /// The video block. Its indirect buffers are the block's messages, not
    /// packets.
    Video,
}

pub struct Local<P: Host> {
    dev: Device<P>,
    space: AddressSpace,
    queues: [Option<(Work, *mut u8)>; MAX_QUEUES],
}

impl<P: Host> Local<P> {
    pub fn open(platform: P) -> Result<Self, Error> {
        Self::from_device(Device::bring_up(platform)?)
    }

    pub fn from_device(mut dev: Device<P>) -> Result<Self, Error> {
        let space = match dev.create_address_space() {
            Ok(s) => s,
            Err(e) => {
                dev.shutdown_logging("shutdown after the failed open");
                return Err(e);
            }
        };
        Ok(Self {
            dev,
            space,
            queues: [const { None }; MAX_QUEUES],
        })
    }

    pub fn close(mut self) -> Result<P, Error> {
        let mut first = None;
        for (work, view) in self.queues.into_iter().flatten() {
            self.dev.platform().vram_unview(view, 1);
            if let Err(e) = self.dev.destroy_work(work, &mut self.space) {
                first.get_or_insert(e);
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

    pub fn try_submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        let (work, _) = self
            .queues
            .get_mut(queue.id as usize)
            .and_then(Option::as_mut)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, queue.id))?;
        self.dev.submit_work(work, ibs)
    }

    pub fn read_ring(&self, queue: &Queue, dst: &mut [u8]) -> Result<(), Error> {
        if dst.len() != GFX_RING_BYTES as usize {
            return Err(ErrorKind::InvalidArgument
                .at("ring dump byte length", 0u8, dst.len())
                .want(GFX_RING_BYTES));
        }
        let Some(Some((Work::Graphics(ring), _))) = self.queues.get(queue.id as usize) else {
            return Err(ErrorKind::InvalidArgument.at("queue id", 0u8, queue.id));
        };
        self.dev
            .platform()
            .vram_read_bytes(ring.queue().ring_dword(0), dst);
        Ok(())
    }
}

impl<P: Host> Local<P> {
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

impl<P: Host> Interface for Local<P> {
    fn props(&self) -> &DeviceProps {
        self.dev.props()
    }

    fn free_vram(&mut self) -> u64 {
        self.dev.free_vram_bytes()
    }

    fn alloc(&mut self, bytes: u64, placed: Blocks, mtype: MemType) -> Result<Memory, Error> {
        let blocks = bytes.div_ceil(BLOCK_SIZE).max(1);
        if placed == Blocks::Host {
            let alloc_bytes = blocks
                .checked_mul(BLOCK_SIZE)
                .and_then(|b| usize::try_from(b).ok())
                .ok_or(ErrorKind::OutOfMemory.at("host allocation bytes", bytes, 0u8))?;
            let pages = u32::try_from(blocks.saturating_mul(PAGES_PER_BLOCK as u64))
                .map_err(|_| ErrorKind::OutOfMemory.at("host allocation pages", blocks, 0u8))?;
            // One piece of order 9 or more, which a host whose memory has
            // fragmented refuses, and the queue that wanted it is not made.
            // The card reaches host pages through its own tables, so the
            // runs need not be one.
            let p = self.dev.platform();
            let dma = block(p, p.dma_alloc(alloc_bytes, BLOCK_SIZE as usize))?;
            let runs = [BusRun::new(dma.device_addr, pages)];
            match self
                .dev
                .map_bus(&mut self.space, &runs, PagePerms::Rwx, mtype)
            {
                Ok(va) => {
                    return Ok(Memory {
                        va,
                        bytes: dma.size as u64,
                        cpu: dma.cpu_ptr,
                        handle: dma.device_addr,
                        kind: MemoryKind::Host,
                    });
                }
                Err(e) => {
                    self.dev.platform_mut().dma_free(dma);
                    return Err(e);
                }
            }
        }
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
                kind: MemoryKind::Vram,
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
        match mem.kind {
            MemoryKind::Host => {
                let slots = mem.bytes.div_ceil(BLOCK_SIZE).max(1) as u32;
                let res = self.dev.unmap(&mut self.space, mem.va, slots);
                if res.is_ok() {
                    self.dev.platform_mut().dma_free(DmaBuf {
                        cpu_ptr: mem.cpu,
                        device_addr: mem.handle,
                        size: mem.bytes as usize,
                    });
                }
                res
            }
            MemoryKind::Vram => {
                let blocks = (mem.bytes / BLOCK_SIZE) as u32;
                self.dev.platform().vram_unview(mem.cpu, blocks as usize);
                self.dev.unmap_and_free(&mut self.space, mem.va, blocks)
            }
        }
    }

    fn create_queue(&mut self, engine: Engine) -> Result<Queue, Error> {
        let slot = self
            .queues
            .iter()
            .position(Option::is_none)
            .ok_or(ErrorKind::QueueFull.at("queues per open", 0u8, MAX_QUEUES))?;
        let work = match engine {
            Engine::Graphics => {
                let q = self.dev.create_gfx_queue(&mut self.space, slot as u32)?;
                Work::Graphics(Ring::new(q))
            }
            Engine::Compute => {
                let q = self
                    .dev
                    .create_compute_queue(&mut self.space, slot as u32)?;
                Work::Graphics(Ring::new(q))
            }
            Engine::Video => Work::Video(self.dev.create_video_queue(&mut self.space)?),
        };
        let p = self.dev.platform();
        let view = p.vram_view(1).and_then(|v| {
            p.vram_view_block(v, 0, work.block().offset())
                .map(|_| v)
                .inspect_err(|_| p.vram_unview(v, 1))
        });
        match view {
            Ok(v) => {
                self.queues[slot] = Some((work, v));
                // SAFETY: `v` maps the queue's 2 MiB block until `destroy_queue`;
                // `OFF_FENCE` is 8-byte aligned within it.
                Ok(unsafe { Queue::from_raw(slot as u32, v.add(OFF_FENCE as usize).cast()) })
            }
            Err(e) => {
                if let Err(d) = self.dev.destroy_work(work, &mut self.space) {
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
        let (work, view) = self
            .queues
            .get_mut(queue.id as usize)
            .and_then(Option::take)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, queue.id))?;
        self.dev.platform().vram_unview(view, 1);
        self.dev.destroy_work(work, &mut self.space)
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
        // The fence word lives in the process's writable queue page, so a
        // process's own indirect buffers can forge it. It speaks only for that
        // process's work; the core never trusts it for memory reclamation or
        // cross-process isolation.
        let (work, _) = self
            .queues
            .get_mut(queue.id as usize)
            .and_then(Option::as_mut)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, queue.id))?;
        if value > work.submitted() {
            return Err(ErrorKind::InvalidArgument
                .at("wait seq submitted", 0u8, value)
                .want(work.submitted()));
        }
        // No interrupts under this host: poll every 20 us, and watch the
        // queue after each millisecond of polling. A poll takes at least its
        // 20 us, so a hang is never judged sooner than it is. The video
        // ring is handed its next job as it is polled.
        for _ in 0..timeout_ns.div_ceil(1_000_000) {
            for _ in 0..50 {
                if work.completed(self.dev.platform()) >= value {
                    return Ok(true);
                }
                if let Work::Video(queue) = work {
                    self.dev.pump_video()?;
                    if self.dev.video_hung(queue) {
                        return Err(ErrorKind::QueueTimeout.at("video job", value, 0u8));
                    }
                }
                let p = self.dev.platform();
                block(p, step::pause_us(p, 20));
            }
            match work {
                Work::Graphics(ring) => self.dev.watch(ring, 1)?,
                Work::Video(queue) => {
                    let busy = self.dev.watch_video(1)?;
                    if self.dev.video_hung(queue) {
                        return Err(ErrorKind::QueueTimeout.at("video job", value, 0u8));
                    }
                    busy
                }
            };
        }
        Ok(work.completed(self.dev.platform()) >= value)
    }

    fn flush_hdp(&mut self) -> Result<(), Error> {
        self.dev.flush_hdp();
        Ok(())
    }
}
