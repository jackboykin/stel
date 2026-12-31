use stel_core::error::{Error, ErrorKind};
use stel_core::iface::{Blocks, Interface, MemType, Memory, MemoryKind};
use stel_core::mem::BLOCK_SIZE;

use super::advert::{COHERENT_MEMORY, Status};
use super::vk_defs::{
    VK_MEMORY_PROPERTY_DEVICE_COHERENT_BIT_AMD, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
    VK_MEMORY_PROPERTY_DEVICE_UNCACHED_BIT_AMD, VK_MEMORY_PROPERTY_HOST_CACHED_BIT,
    VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
    VkMemoryPropertyFlags,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Kind {
    pub flags: VkMemoryPropertyFlags,
    pub place: MemoryKind,
    pub mtype: MemType,
    status: Status,
}

pub(crate) const VRAM: Kind = Kind {
    flags: VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT
        | VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT
        | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT,
    place: MemoryKind::Vram,
    mtype: MemType::Nc,
    status: Status::Proven,
};

pub(crate) const HOST: Kind = Kind {
    flags: VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT
        | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT
        | VK_MEMORY_PROPERTY_HOST_CACHED_BIT,
    place: MemoryKind::Host,
    mtype: MemType::Nc,
    status: Status::Proven,
};

const COHERENT: Kind = Kind {
    flags: VRAM.flags
        | VK_MEMORY_PROPERTY_DEVICE_COHERENT_BIT_AMD
        | VK_MEMORY_PROPERTY_DEVICE_UNCACHED_BIT_AMD,
    place: MemoryKind::Vram,
    mtype: MemType::Uc,
    status: COHERENT_MEMORY,
};

/// Vram is type 0 on every card.
const KINDS: [Kind; 3] = [VRAM, HOST, COHERENT];

pub(crate) fn kinds(
    host_memory: bool,
    shown: impl Fn(Status) -> bool,
) -> impl Iterator<Item = Kind> {
    let had = move |k: &Kind| (host_memory || k.place != MemoryKind::Host) && shown(k.status);
    KINDS.into_iter().filter(had)
}

/// Carving granularity: one cpu page, which also meets every alignment the
/// driver hands out so far.
pub(crate) const PAGE: u64 = 4096;
const PAGES: usize = (BLOCK_SIZE / PAGE) as usize;
const WORDS: usize = PAGES / 64;

#[derive(Debug, Clone, Copy)]
pub struct Chunk {
    pub va: u64,
    pub cpu: *mut u8,
    backing: Backing,
}

/// Write `words` to device memory at `cpu`.
///
/// # Safety
/// `cpu` views at least `words.len() * 4` bytes of device memory.
pub(crate) unsafe fn write_words(cpu: *mut u8, words: &[u32]) {
    for (i, &w) in words.iter().enumerate() {
        // SAFETY: per the contract above; vram is written volatile.
        unsafe { cpu.cast::<u32>().add(i).write_volatile(w) };
    }
}

// SAFETY: `cpu` views device memory owned by the chunk until it is freed.
unsafe impl Send for Chunk {}
// SAFETY: `Chunk` holds no unsynchronized interior mutability; callers synchronize GPU/CPU writes.
unsafe impl Sync for Chunk {}

const POOL_CAP: u64 = 16 * BLOCK_SIZE;
const POOL_MAX_ENTRY: u64 = 8 * BLOCK_SIZE;

#[derive(Debug, Clone, Copy)]
enum Backing {
    Own {
        mem: Memory,
        place: Blocks,
        mtype: MemType,
    },
    /// Whole blocks another process may map: allocated adjacent, since any
    /// of them may be scanned out, or accepted from another process.
    Shared(Memory),
    Carved {
        block: u64,
        first: usize,
        count: usize,
    },
}

#[cfg(test)]
impl Chunk {
    pub(crate) fn host(va: u64, cpu: *mut u8, bytes: u64) -> Self {
        Self {
            va,
            cpu,
            backing: Backing::Carved {
                block: 0,
                first: 0,
                count: (bytes / PAGE) as usize,
            },
        }
    }
}

impl Chunk {
    pub(crate) fn shared(mem: Memory) -> Self {
        Self {
            va: mem.va,
            cpu: mem.cpu,
            backing: Backing::Shared(mem),
        }
    }

    pub fn shared_memory(&self) -> Option<&Memory> {
        match &self.backing {
            Backing::Shared(m) => Some(m),
            _ => None,
        }
    }

    pub fn place(&self, at: u64) -> (u64, *mut u8) {
        assert!(at <= self.bytes());
        // SAFETY: `at` lies in the chunk.
        (self.va + at, unsafe { self.cpu.add(at as usize) })
    }

    pub(crate) fn write(&self, at: u64, words: &[u32]) {
        assert!(at + words.len() as u64 * 4 <= self.bytes());
        // SAFETY: the words lie in the chunk.
        unsafe { write_words(self.place(at).1, words) };
    }

    pub(crate) fn read(&self, at: u64, dwords: u32) -> Vec<u32> {
        assert!(at + u64::from(dwords) * 4 <= self.bytes());
        let from = self.place(at).1.cast::<u32>();
        // SAFETY: the words lie in the chunk.
        let word = |i| unsafe { from.add(i as usize).read_volatile() };
        (0..dwords).map(word).collect()
    }

    pub fn put(&self, at: u64, bytes: &[u8]) {
        assert!(at + bytes.len() as u64 <= self.bytes());
        // SAFETY: the bytes lie in the chunk.
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), self.place(at).1, bytes.len());
        }
    }

    /// None where the host has no room for them.
    pub fn get(&self, at: u64, len: usize) -> Option<Vec<u8>> {
        assert!(at + len as u64 <= self.bytes());
        let mut out = room_for(len)?;
        // SAFETY: the bytes lie in the chunk, and `out` has room for them.
        unsafe {
            core::ptr::copy_nonoverlapping(self.place(at).1, out.as_mut_ptr(), len);
            out.set_len(len);
        }
        Some(out)
    }

    pub fn bytes(&self) -> u64 {
        match self.backing {
            Backing::Own { mem, .. } | Backing::Shared(mem) => mem.bytes,
            Backing::Carved { count, .. } => count as u64 * PAGE,
        }
    }
}

pub fn room_for<T>(n: usize) -> Option<Vec<T>> {
    let mut room = Vec::new();
    room.try_reserve_exact(n).ok()?;
    Some(room)
}

struct Slab {
    mem: Memory,
    place: Blocks,
    mtype: MemType,
    used: [u64; WORDS],
}

struct Pooled {
    mem: Memory,
    place: Blocks,
    mtype: MemType,
}

#[derive(Default)]
pub(crate) struct Heap {
    slabs: Vec<Slab>,
    pool: Vec<Pooled>,
    pool_bytes: u64,
    #[cfg(test)]
    pub asked: (u64, u64),
}

impl Heap {
    fn take_pooled(
        &mut self,
        bytes: u64,
        align: u64,
        place: Blocks,
        mtype: MemType,
    ) -> Option<Memory> {
        let align = align.max(1);
        let i = self.pool.iter().position(|p| {
            p.place == place
                && p.mtype == mtype
                && p.mem.bytes == bytes
                && p.mem.va.is_multiple_of(align)
        })?;
        let p = self.pool.swap_remove(i);
        self.pool_bytes = self.pool_bytes.saturating_sub(p.mem.bytes);
        Some(p.mem)
    }

    fn alloc_blocks(
        &mut self,
        card: &mut dyn Interface,
        bytes: u64,
        align: u64,
        place: Blocks,
        mtype: MemType,
    ) -> Result<Memory, Error> {
        let need = bytes.next_multiple_of(BLOCK_SIZE).max(BLOCK_SIZE);
        if let Some(mem) = self.take_pooled(need, align, place, mtype) {
            return Ok(mem);
        }
        match card.alloc(need, place, mtype) {
            Ok(mem) => Ok(mem),
            Err(e) if e.kind != ErrorKind::Lost && !self.pool.is_empty() => {
                self.drain_pool(card)?;
                card.alloc(need, place, mtype)
            }
            Err(e) => Err(e),
        }
    }

    fn recycle(
        &mut self,
        card: &mut dyn Interface,
        mem: Memory,
        place: Blocks,
        mtype: MemType,
    ) -> Result<(), Error> {
        if mem.bytes <= POOL_MAX_ENTRY && self.pool_bytes.saturating_add(mem.bytes) <= POOL_CAP {
            self.pool_bytes += mem.bytes;
            self.pool.push(Pooled { mem, place, mtype });
            return Ok(());
        }
        card.free(mem)
    }

    fn drain_pool(&mut self, card: &mut dyn Interface) -> Result<(), Error> {
        self.pool_bytes = 0;
        release_blocks(card, self.pool.drain(..).map(|p| p.mem))
    }

    pub(crate) fn alloc(
        &mut self,
        card: &mut dyn Interface,
        bytes: u64,
        align: u64,
        place: Blocks,
        mtype: MemType,
    ) -> Result<Chunk, Error> {
        #[cfg(test)]
        {
            self.asked.0 += 1;
        }
        if bytes > BLOCK_SIZE / 2 || align > BLOCK_SIZE / 2 {
            let mem = self.alloc_blocks(card, bytes, align, place, mtype)?;
            return Ok(Chunk {
                va: mem.va,
                cpu: mem.cpu,
                backing: Backing::Own { mem, place, mtype },
            });
        }
        let count = bytes.div_ceil(PAGE).max(1) as usize;
        let step = (align / PAGE).max(1) as usize;
        let found = self
            .slabs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.place == place && s.mtype == mtype)
            .find_map(|(i, s)| free_run(&s.used, PAGES, count, step).map(|first| (i, first)));
        let (i, first) = match found {
            Some(f) => f,
            None => {
                let mem = self.alloc_blocks(card, BLOCK_SIZE, PAGE, place, mtype)?;
                self.slabs.push(Slab {
                    mem,
                    place,
                    mtype,
                    used: [0; WORDS],
                });
                (self.slabs.len() - 1, 0)
            }
        };
        let slab = &mut self.slabs[i];
        mark(&mut slab.used, first, count, true);
        let off = first as u64 * PAGE;
        Ok(Chunk {
            va: slab.mem.va + off,
            // SAFETY: the pages lie inside the slab's block.
            cpu: unsafe { slab.mem.cpu.add(off as usize) },
            backing: Backing::Carved {
                block: slab.mem.va,
                first,
                count,
            },
        })
    }

    pub(crate) fn free(&mut self, card: &mut dyn Interface, chunk: Chunk) -> Result<(), Error> {
        #[cfg(test)]
        {
            self.asked.1 += 1;
        }
        match chunk.backing {
            Backing::Own { mem, place, mtype } => self.recycle(card, mem, place, mtype),
            Backing::Shared(mem) => card.free(mem),
            Backing::Carved {
                block,
                first,
                count,
            } => {
                let Some(i) = self.slabs.iter().position(|s| s.mem.va == block) else {
                    return Ok(());
                };
                mark(&mut self.slabs[i].used, first, count, false);
                if self.slabs[i].used.iter().all(|&w| w == 0) {
                    let slab = self.slabs.swap_remove(i);
                    self.recycle(card, slab.mem, slab.place, slab.mtype)?;
                }
                Ok(())
            }
        }
    }

    pub(crate) fn release(&mut self, card: &mut dyn Interface) -> Result<(), Error> {
        let slabs = release_blocks(card, self.slabs.drain(..).map(|s| s.mem));
        slabs.and(self.drain_pool(card))
    }
}

fn release_blocks(
    card: &mut dyn Interface,
    blocks: impl Iterator<Item = Memory>,
) -> Result<(), Error> {
    let mut result = Ok(());
    for mem in blocks {
        let va = mem.va;
        if let Err(e) = card.free(mem) {
            if e.kind == ErrorKind::Lost {
                result = Err(e);
            } else {
                say!("releasing block at {va:#x}: {e}");
            }
        }
    }
    result
}

fn is_used(used: &[u64], bit: usize) -> bool {
    used[bit / 64] & (1 << (bit % 64)) != 0
}

pub(crate) fn mark(used: &mut [u64], first: usize, count: usize, on: bool) {
    for b in first..first + count {
        if on {
            used[b / 64] |= 1 << (b % 64);
        } else {
            used[b / 64] &= !(1 << (b % 64));
        }
    }
}

pub(crate) fn free_run(used: &[u64], len: usize, count: usize, step: usize) -> Option<usize> {
    (0..len)
        .step_by(step)
        .take_while(|&s| s + count <= len)
        .find(|&s| (s..s + count).all(|b| !is_used(used, b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AROUND: VkMemoryPropertyFlags =
        VK_MEMORY_PROPERTY_DEVICE_COHERENT_BIT_AMD | VK_MEMORY_PROPERTY_DEVICE_UNCACHED_BIT_AMD;

    #[test]
    fn memory_types_run_in_vulkans_order() {
        for (host, unproven) in [(false, false), (false, true), (true, false), (true, true)] {
            let shown = |s| unproven || s == Status::Proven;
            let kinds: Vec<Kind> = kinds(host, shown).collect();
            assert_eq!(kinds[0], VRAM);
            assert_eq!(kinds.contains(&HOST), host);
            assert_eq!(kinds.contains(&COHERENT), shown(COHERENT_MEMORY));
            for (k, later) in kinds.iter().enumerate() {
                for earlier in &kinds[..k] {
                    let within = later.flags & earlier.flags == later.flags;
                    assert!(!within, "{later:?} is told after {earlier:?}");
                    let around = earlier.flags & AROUND != 0 && later.flags & AROUND == 0;
                    assert!(!around, "{later:?} is told after {earlier:?}");
                }
            }
        }
    }

    #[test]
    fn a_coherent_type_is_mapped_around_the_l2() {
        for kind in KINDS {
            let says = kind.flags & AROUND;
            assert!(says == 0 || says == AROUND, "{kind:?}");
            assert_eq!(says != 0, kind.mtype == MemType::Uc, "{kind:?}");
        }
    }

    #[test]
    fn free_run_respects_use_and_alignment() {
        let mut used = [0u64; WORDS];
        mark(&mut used, 0, 3, true);
        assert_eq!(free_run(&used, PAGES, 2, 1), Some(3));
        assert_eq!(free_run(&used, PAGES, 2, 4), Some(4));
        mark(&mut used, 4, 1, true);
        assert_eq!(free_run(&used, PAGES, 4, 4), Some(8));
        mark(&mut used, 0, PAGES, true);
        assert_eq!(free_run(&used, PAGES, 1, 1), None);
    }

    #[test]
    fn heap_slabs_separate_vram_and_host_placements() {
        use stel_core::iface::{Engine, IndirectBuffer, MemoryKind, Queue};
        use stel_core::props::DeviceProps;

        struct StubCard {
            props: DeviceProps,
            next_va: u64,
            allocs: Vec<(Blocks, u64)>,
            freed: Vec<u64>,
        }
        impl Interface for StubCard {
            fn props(&self) -> &DeviceProps {
                &self.props
            }
            fn free_vram(&mut self) -> u64 {
                0
            }
            fn alloc(
                &mut self,
                bytes: u64,
                blocks: Blocks,
                _mtype: MemType,
            ) -> Result<Memory, Error> {
                let va = self.next_va;
                self.next_va += bytes.next_multiple_of(BLOCK_SIZE);
                self.allocs.push((blocks, va));
                Ok(Memory {
                    va,
                    bytes,
                    cpu: core::ptr::null_mut(),
                    handle: va,
                    kind: if blocks == Blocks::Host {
                        MemoryKind::Host
                    } else {
                        MemoryKind::Vram
                    },
                })
            }
            fn free(&mut self, mem: Memory) -> Result<(), Error> {
                self.freed.push(mem.va);
                Ok(())
            }
            fn create_queue(&mut self, _engine: Engine) -> Result<Queue, Error> {
                unreachable!()
            }
            fn destroy_queue(&mut self, _queue: Queue) -> Result<(), Error> {
                unreachable!()
            }
            fn submit(&mut self, _queue: &Queue, _ibs: &[IndirectBuffer]) -> Result<u64, Error> {
                unreachable!()
            }
            fn wait(
                &mut self,
                _queue: &Queue,
                _value: u64,
                _timeout_ns: u64,
            ) -> Result<bool, Error> {
                unreachable!()
            }
            fn flush_hdp(&mut self) -> Result<(), Error> {
                Ok(())
            }
        }

        let mut card = StubCard {
            props: DeviceProps::new(),
            next_va: BLOCK_SIZE,
            allocs: Vec::new(),
            freed: Vec::new(),
        };
        let mut heap = Heap::default();
        let a = heap
            .alloc(&mut card, 4096, 4096, Blocks::Any, MemType::Nc)
            .unwrap();
        let b = heap
            .alloc(&mut card, 4096, 4096, Blocks::Host, MemType::Nc)
            .unwrap();
        let c = heap
            .alloc(&mut card, 4096, 4096, Blocks::Host, MemType::Nc)
            .unwrap();
        assert_eq!(card.allocs.len(), 2);
        assert_eq!(card.allocs[0].0, Blocks::Any);
        assert_eq!(card.allocs[1].0, Blocks::Host);
        assert_eq!(b.va / BLOCK_SIZE, c.va / BLOCK_SIZE);
        assert_ne!(a.va / BLOCK_SIZE, b.va / BLOCK_SIZE);
        heap.free(&mut card, a).unwrap();
        heap.free(&mut card, b).unwrap();
        heap.free(&mut card, c).unwrap();
        assert_eq!(card.freed.len(), 0);
        let a2 = heap
            .alloc(&mut card, 4096, 4096, Blocks::Any, MemType::Nc)
            .unwrap();
        assert_eq!(a2.va, a.va);
        assert_eq!(card.allocs.len(), 2);
        heap.free(&mut card, a2).unwrap();
        let big = heap
            .alloc(&mut card, 2 * BLOCK_SIZE, PAGE, Blocks::Any, MemType::Nc)
            .unwrap();
        assert_eq!(card.allocs.len(), 3);
        heap.free(&mut card, big).unwrap();
        let big2 = heap
            .alloc(&mut card, 2 * BLOCK_SIZE, PAGE, Blocks::Any, MemType::Nc)
            .unwrap();
        assert_eq!(big2.va, big.va);
        assert_eq!(card.allocs.len(), 3);
        heap.free(&mut card, big2).unwrap();
        heap.release(&mut card).unwrap();
        assert_eq!(card.freed.len(), 3);
    }
}
