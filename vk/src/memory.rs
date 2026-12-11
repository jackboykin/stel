use stel_core::error::Error;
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
pub(crate) struct Chunk {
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

#[derive(Debug, Clone, Copy)]
enum Backing {
    Own(Memory),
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
    pub(crate) fn host(va: u64, cpu: *mut u8) -> Self {
        Self {
            va,
            cpu,
            backing: Backing::Carved {
                block: 0,
                first: 0,
                count: 0,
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

    pub(crate) fn shared_memory(&self) -> Option<&Memory> {
        match &self.backing {
            Backing::Shared(m) => Some(m),
            _ => None,
        }
    }

    pub(crate) fn bytes(&self) -> u64 {
        match self.backing {
            Backing::Own(m) | Backing::Shared(m) => m.bytes,
            Backing::Carved { count, .. } => count as u64 * PAGE,
        }
    }
}

struct Slab {
    mem: Memory,
    place: Blocks,
    mtype: MemType,
    used: [u64; WORDS],
}

#[derive(Default)]
pub(crate) struct Heap {
    slabs: Vec<Slab>,
}

impl Heap {
    pub(crate) fn alloc(
        &mut self,
        card: &mut dyn Interface,
        bytes: u64,
        align: u64,
        place: Blocks,
        mtype: MemType,
    ) -> Result<Chunk, Error> {
        if bytes > BLOCK_SIZE / 2 || align > BLOCK_SIZE / 2 {
            let mem = card.alloc(bytes, place, mtype)?;
            return Ok(Chunk {
                va: mem.va,
                cpu: mem.cpu,
                backing: Backing::Own(mem),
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
                self.slabs.push(Slab {
                    mem: card.alloc(BLOCK_SIZE, place, mtype)?,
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
        match chunk.backing {
            Backing::Own(mem) | Backing::Shared(mem) => card.free(mem),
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
                    card.free(slab.mem)?;
                }
                Ok(())
            }
        }
    }

    pub(crate) fn release(&mut self, card: &mut dyn Interface) {
        for slab in self.slabs.drain(..) {
            // The device is going away; a slab that will not free keeps its
            // blocks reserved, which is the safe side.
            let va = slab.mem.va;
            if let Err(e) = card.free(slab.mem) {
                eprintln!("[stel-vk] releasing the slab at {va:#x}: {e}");
            }
        }
    }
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
            fn free_vram(&self) -> u64 {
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
        assert_eq!(card.freed.len(), 2);
    }
}
