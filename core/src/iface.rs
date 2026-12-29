use super::error::{Error, ErrorKind};
use super::platform::{FencePage, FenceWord};
pub use super::pm4::IndirectBuffer;
use super::props::DeviceProps;
pub use super::vm::MemType;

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
/// Carries only the queue's id and a read-only view of its fence page; no
/// ring, write pointer, doorbell or hdp pointer crosses the interface.
#[derive(Debug, Clone, Copy)]
pub struct Queue {
    pub id: u32,
    fence: *const FencePage,
}

// SAFETY: `fence` is a page that is only read, live until `destroy_queue`.
unsafe impl Send for Queue {}
// SAFETY: as above, and it is atomic.
unsafe impl Sync for Queue {}

impl Queue {
    /// Construct a queue handle from its id and a read-only view of its fence page.
    ///
    /// # Safety
    /// `fence` must point to a live, 8-byte aligned, readable fence page until
    /// `destroy_queue` is called.
    pub const unsafe fn from_raw(id: u32, fence: *const FencePage) -> Self {
        Self { id, fence }
    }

    pub const fn new(id: u32, fence: &FenceWord) -> Self {
        // SAFETY: the word's own contract, as above.
        unsafe { Self::from_raw(id, fence.page().cpu_ptr.cast()) }
    }

    /// The highest sequence number written to this queue's fence word, or
    /// none once the queue hung: its work was killed, whatever the word says.
    ///
    /// A process's own indirect buffers can write this word, so it speaks only
    /// for its own process's work.
    pub fn completed(&self) -> Option<u64> {
        // SAFETY: `fence` is the queue's fence page, live until `destroy_queue`.
        unsafe { &*self.fence }.completed()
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
