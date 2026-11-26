//! The interface above the core: the calls a Vulkan driver makes on a card.
//!
//! One trait, implemented in-process here by `Local` over a `Device`, and by
//! a system call later; the caller cannot tell which it has. Each open has one
//! address space. Memory is whole 2 MiB blocks at a gpu address the call
//! chooses, with one contiguous cpu view; it never moves. Queues belong to
//! their creator, who writes the ring and rings the doorbell itself through
//! the queue's `QueueMap`; the interface only waits on its fence word.

use super::device::Device;
use super::error::{Error, ErrorKind};
use super::mem::{BLOCK_SIZE, VramBlock};
use super::platform::Platform;
use super::pm4::{GfxQueue, QueueMap};
use super::props::DeviceProps;
use super::vm::{AddressSpace, MemType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub va: u64,
    pub bytes: u64,
    pub cpu: *mut u8,
    pub handle: u64,
}

// SAFETY: `cpu` views device memory that lives until `free`.
unsafe impl Send for Memory {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub pitch_pixels: u32,
}

pub trait Interface {
    fn props(&self) -> &DeviceProps;
    fn free_vram(&self) -> u64;

    fn alloc(&mut self, bytes: u64) -> Result<Memory, Error>;
    /// Unmap and release `mem`; the caller has no work still using it.
    fn free(&mut self, mem: Memory) -> Result<(), Error>;
    /// A name another process can `accept` to map the same blocks.
    fn share(&mut self, mem: &Memory) -> Result<u64, Error>;
    fn accept(&mut self, name: u64) -> Result<Memory, Error>;

    fn create_queue(&mut self) -> Result<QueueMap, Error>;
    fn destroy_queue(&mut self, queue: QueueMap) -> Result<(), Error>;
    /// Sleep until `queue`'s fence word reaches `value` or `timeout_ns`
    /// passes; true if it was reached.
    fn wait(&mut self, queue: &QueueMap, value: u64, timeout_ns: u64) -> Result<bool, Error>;

    fn mode(&self) -> Option<Mode>;
    fn flip(&mut self, va: u64) -> Result<(), Error>;
}

pub const MAX_QUEUES: usize = 8;

/// The interface in-process: the core and the caller share one process, as
/// under the vfio host. It owns the device and this open's address space.
pub struct Local<P: Platform> {
    dev: Device<P>,
    space: AddressSpace,
    /// Each live queue with the cpu view of its block.
    queues: [Option<(GfxQueue, *mut u8)>; MAX_QUEUES],
}

impl<P: Platform> Local<P> {
    pub fn open(platform: P) -> Result<Self, Error> {
        Self::from_device(Device::bring_up(platform)?)
    }

    pub fn from_device(mut dev: Device<P>) -> Result<Self, Error> {
        let space = match dev.create_address_space() {
            Ok(s) => s,
            Err(e) => {
                // Shutdown errors are logged by teardown; the open error is returned.
                let _ = dev.shutdown();
                return Err(e);
            }
        };
        Ok(Self {
            dev,
            space,
            queues: [None; MAX_QUEUES],
        })
    }

    pub fn close(mut self) -> Result<P, Error> {
        let mut first = None;
        for slot in 0..MAX_QUEUES {
            if let Some((q, view)) = self.queues[slot].take() {
                self.dev.platform().vram_unview(view, 1);
                if let Err(e) = self.dev.destroy_gfx_queue(q, &mut self.space) {
                    first.get_or_insert(e);
                }
            }
        }
        self.dev.destroy_address_space(self.space);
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

    fn alloc(&mut self, bytes: u64) -> Result<Memory, Error> {
        let blocks = bytes.div_ceil(BLOCK_SIZE).max(1);
        let va = self
            .dev
            .alloc_and_map(&mut self.space, blocks as u32, MemType::Uc)?;
        match self.view(va, blocks as usize) {
            Ok(cpu) => Ok(Memory {
                va,
                bytes: blocks * BLOCK_SIZE,
                cpu,
                handle: va,
            }),
            Err(e) => {
                let _ = self.dev.unmap_and_free(&mut self.space, va, blocks as u32);
                Err(e)
            }
        }
    }

    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        let blocks = (mem.bytes / BLOCK_SIZE) as u32;
        self.dev.platform().vram_unview(mem.cpu, blocks as usize);
        self.dev.unmap_and_free(&mut self.space, mem.va, blocks)
    }

    fn share(&mut self, mem: &Memory) -> Result<u64, Error> {
        // One process holds the card under this host; there is no other to share with.
        Err(ErrorKind::Unsupported.at("share memory in-process", mem.va, 0u8))
    }

    fn accept(&mut self, name: u64) -> Result<Memory, Error> {
        Err(ErrorKind::Unsupported.at("accept memory in-process", name, 0u8))
    }

    fn create_queue(&mut self) -> Result<QueueMap, Error> {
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
        let map = view.and_then(|v| {
            // SAFETY: `v` is a view of the queue's block, made just above.
            unsafe { q.map(p, &self.dev.props().ips, slot as u32, v) }
                .inspect_err(|_| p.vram_unview(v, 1))
                .map(|m| (m, v))
        });
        match map {
            Ok((m, v)) => {
                self.queues[slot] = Some((q, v));
                Ok(m)
            }
            Err(e) => {
                let _ = self.dev.destroy_gfx_queue(q, &mut self.space);
                Err(e)
            }
        }
    }

    fn destroy_queue(&mut self, queue: QueueMap) -> Result<(), Error> {
        let (q, view) = self
            .queues
            .get_mut(queue.id as usize)
            .and_then(Option::take)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, queue.id))?;
        self.dev.platform().vram_unview(view, 1);
        self.dev.destroy_gfx_queue(q, &mut self.space)
    }

    fn wait(&mut self, queue: &QueueMap, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        let q = self
            .queues
            .get(queue.id as usize)
            .copied()
            .flatten()
            .map(|(q, _)| q)
            .ok_or(ErrorKind::InvalidArgument.at("queue id", 0u8, queue.id))?;
        // No interrupts under this host: poll every 20 us.
        let steps = (timeout_ns / 20_000).max(1);
        for _ in 0..steps {
            if self.dev.platform().vram_read64(q.fence_vram())? >= value {
                return Ok(true);
            }
            self.dev.platform().delay_us(20);
        }
        Ok(self.dev.platform().vram_read64(q.fence_vram())? >= value)
    }

    fn mode(&self) -> Option<Mode> {
        // This host renders offscreen and flips nothing.
        None
    }

    fn flip(&mut self, va: u64) -> Result<(), Error> {
        // A flip is unproven on the card, so no host flips yet.
        Err(ErrorKind::Unsupported.at("flip", va, 0u8))
    }
}
