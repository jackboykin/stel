//! Where a byte the driver wrote to vram is before the gpu can read it.
//! The vram bar is mapped write-combined (`hosts/linux/glue.c`,
//! `devm_ioremap_wc`), so a write sits first in the cpu's write-combining
//! buffers, until a barrier, and then in the card's host data path, until
//! the hdp flush. amdgpu orders the two so wherever the cpu writes what the
//! gpu will read: `mb()`, then `amdgpu_device_flush_hdp`
//! (`amdgpu_gart.c:499-501`, `amdgpu_vm_cpu.c`). A flush before the barrier
//! flushes a path the bytes have not reached.
//!
//! A gpu read of a byte still on its way reads what was there before, and
//! is recorded. Bytes written through a cpu view of vram are not seen here.

use core::cell::Cell;
use std::collections::BTreeMap;

/// Byte ranges, kept apart and in order: start to end.
#[derive(Default)]
struct Spans(BTreeMap<u64, u64>);

impl Spans {
    fn add(&mut self, mut start: u64, mut end: u64) {
        // Every span touching the new one joins it.
        let joined: std::vec::Vec<u64> = self
            .0
            .range(..=end)
            .filter(|&(_, &e)| e >= start)
            .map(|(&s, _)| s)
            .collect();
        for s in joined {
            let e = self.0.remove(&s).unwrap_or(s);
            start = start.min(s);
            end = end.max(e);
        }
        self.0.insert(start, end);
    }

    fn overlaps(&self, start: u64, end: u64) -> bool {
        self.0
            .range(..end)
            .next_back()
            .is_some_and(|(_, &e)| e > start)
    }
}

#[derive(Default)]
pub(super) struct Staging {
    combining: Spans,
    path: Spans,
    /// The first vram offset the gpu read while a write to it was on its way.
    pub(super) read_early: Cell<Option<u64>>,
}

impl Staging {
    /// The driver wrote `len` bytes at `off`.
    pub(super) fn wrote(&mut self, off: u64, len: u64) {
        if len > 0 {
            self.combining.add(off, off + len);
        }
    }

    /// The write barrier: the combining buffers drain into the data path.
    pub(super) fn barrier(&mut self) {
        for (start, end) in core::mem::take(&mut self.combining.0) {
            self.path.add(start, end);
        }
    }

    /// The hdp flush: what reached the data path reaches vram.
    pub(super) fn flush(&mut self) {
        self.path.0.clear();
    }

    /// Run a walk of the oracle's own, which reads as the card does and is
    /// not the card reading.
    pub(super) fn unobserved<T>(&self, walk: impl FnOnce() -> T) -> T {
        let before = self.read_early.get();
        let found = walk();
        self.read_early.set(before);
        found
    }

    /// The gpu or its firmware reads `len` bytes at `off`.
    pub(super) fn read(&self, off: u64, len: u64) {
        let on_its_way =
            self.combining.overlaps(off, off + len) || self.path.overlaps(off, off + len);
        if on_its_way && self.read_early.get().is_none() {
            self.read_early.set(Some(off));
        }
    }
}
