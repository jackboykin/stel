//! The memory a recording fills. Indirect buffers go from the bottom of a
//! chunk up and what they read from its top down, so one allocation serves
//! both; where the two meet, a chunk of twice the size takes what follows.

use stel_core::iface::IndirectBuffer;
use stel_core::mem::BLOCK_SIZE;
use stel_core::pm4::MAX_IB_DWORDS;

use super::cmd::dump_ib;
use super::memory::Chunk;

/// Where an indirect buffer may start: the video block's rule, which holds
/// the 32 bytes of the other rings (`amdgpu_kms.c`, `ib_start_alignment`).
const IB_ALIGN: u64 = 256;
const FIRST: u64 = 64 * 1024;
const _: () = assert!(BLOCK_SIZE / 4 <= MAX_IB_DWORDS as u64);

#[derive(Default)]
pub(crate) struct Arena {
    /// The last is the one being filled, and none is larger.
    pub chunks: Vec<Chunk>,
    /// In the last chunk: the open indirect buffer's start and end, and the
    /// lowest upload.
    start: u64,
    low: u64,
    high: u64,
}

impl Arena {
    pub(crate) fn next(&self, bytes: u64) -> u64 {
        let last = self.chunks.last().map(|c| (c.bytes() * 2).min(BLOCK_SIZE));
        last.unwrap_or(FIRST).max(bytes)
    }

    pub(crate) fn add(&mut self, chunk: Chunk) {
        self.start = 0;
        self.low = 0;
        self.high = chunk.bytes();
        self.chunks.push(chunk);
    }

    pub(crate) fn push(&mut self, words: &[u32]) -> Option<()> {
        let end = self.low + words.len() as u64 * 4;
        let chunk = self.chunks.last().filter(|_| end <= self.high)?;
        chunk.write(self.low, words);
        self.low = end;
        Some(())
    }

    pub(crate) fn upload(&mut self, bytes: u64, align: u64) -> Option<(u64, *mut u8)> {
        let at = self.high.checked_sub(bytes)? & !(align - 1);
        let chunk = self.chunks.last().filter(|_| at >= self.low)?;
        self.high = at;
        Some(chunk.place(at))
    }

    pub(crate) fn close(&mut self) -> Option<IndirectBuffer> {
        let chunk = self.chunks.last().filter(|_| self.low > self.start)?;
        let ib = IndirectBuffer {
            va: chunk.va + self.start,
            dwords: ((self.low - self.start) / 4) as u32,
        };
        dump_ib(|| chunk.read(self.start, ib.dwords));
        self.low = self.low.next_multiple_of(IB_ALIGN);
        self.start = self.low;
        Some(ib)
    }

    pub(crate) fn rewind(&mut self) -> Vec<Chunk> {
        let last = self.chunks.pop();
        let rest = core::mem::take(self).chunks;
        last.into_iter().for_each(|c| self.add(c));
        rest
    }

    pub(crate) fn idle(&self) -> bool {
        self.low == 0 && self.chunks.last().is_none_or(|c| c.bytes() == self.high)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_ends_never_meet() {
        let mut memory = vec![0u32; FIRST as usize / 4];
        let cpu = memory.as_mut_ptr().cast();
        let mut a = Arena::default();
        assert!(a.push(&[1]).is_none() && a.upload(1, 1).is_none());
        a.add(Chunk::host(FIRST, cpu, FIRST));
        let words = FIRST / 4 - 128;
        a.push(&vec![1; words as usize]).unwrap();
        let (va, _) = a.upload(100, 256).unwrap();
        assert_eq!(va, 2 * FIRST - 256);
        assert!(a.push(&[2; 65]).is_none() && a.upload(257, 1).is_none());
        let ib = a.close().unwrap();
        assert_eq!((ib.va, u64::from(ib.dwords)), (FIRST, words));
        a.push(&[2; 64]).unwrap();
        assert_eq!(a.close().unwrap().va, 2 * FIRST - 512);
        assert!(a.close().is_none() && a.push(&[3]).is_none() && a.upload(1, 1).is_none());
        assert_eq!((a.next(4), a.next(3 * FIRST)), (2 * FIRST, 3 * FIRST));
        assert!(!a.idle() && a.rewind().is_empty() && a.idle());
        a.push(&[4]).unwrap();
        assert!(!a.idle());
        assert_eq!(a.close().unwrap().va, FIRST);
    }
}
