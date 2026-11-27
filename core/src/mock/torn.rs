//! A ring dword the driver overwrites after the cp was told of it and
//! before the cp read it. The cp fetches ahead as it pleases, so it may
//! read each such dword as it was or as it became, dword by dword. A ring
//! is framed safely only if every mix is: each header the cp may read
//! frames the ring alike and is one the core writes, and an indirect
//! buffer it may read inherits its queue's vmid whatever its control
//! dword reads. The core counts on this when a forged fence lets it wrap
//! over packets the cp has not reached.

use std::collections::BTreeMap;
use std::vec::Vec;

use super::OracleState;

/// What each ring dword held earlier that the cp may still read there.
#[derive(Default)]
pub(super) struct Torn(BTreeMap<u64, Vec<u32>>);

impl OracleState {
    /// The driver is about to write `len` bytes at `off`.
    pub(super) fn torn_before_write(&mut self, off: u64, len: u64) {
        let mut unread = Vec::new();
        for q in self.user_queues.iter().filter(|q| q.active) {
            let Some(ring) = q.ring_vram else { continue };
            let told = q.wptr_dw.saturating_sub(q.rptr_dw);
            let from = off.max(ring) & !3;
            let to = (off + len).min(ring + q.ring_dwords * 4);
            for at in (from..to).step_by(4) {
                let ahead = ((at - ring) / 4).wrapping_sub(q.rptr_dw) & (q.ring_dwords - 1);
                if told >= q.ring_dwords || ahead < told {
                    unread.push(at);
                }
            }
        }
        for at in unread {
            let was = self.cpu_u32_vram(at);
            let earlier = self.torn.0.entry(at).or_default();
            if !earlier.contains(&was) {
                earlier.push(was);
            }
        }
    }

    /// Every value the cp may read at the ring dword at vram offset `at`.
    pub(super) fn torn_reads(&self, at: u64) -> Vec<u32> {
        let mut reads = std::vec![self.cpu_u32_vram(at)];
        reads.extend(self.torn.0.get(&at).into_iter().flatten());
        reads
    }

    /// The cp is past dwords `from..to` of a ring at `ring` in vram,
    /// `dwords` long.
    pub(super) fn torn_passed(&mut self, ring: u64, dwords: u64, from: u64, to: u64) {
        let (start, end) = (from % dwords, to % dwords);
        let spans = if to - from >= dwords {
            [(0, dwords), (0, 0)]
        } else if start <= end {
            [(start, end), (0, 0)]
        } else {
            [(start, dwords), (0, end)]
        };
        for (start, end) in spans {
            let range = ring + start * 4..ring + end * 4;
            let passed: Vec<u64> = self.torn.0.range(range).map(|(&at, _)| at).collect();
            for at in passed {
                self.torn.0.remove(&at);
            }
        }
    }
}
