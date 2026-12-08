//! The gpu's translation cache, at its worst for the driver. While a queue of
//! a process is registered, the process's own buffers can touch any address,
//! so a translation counts as cached from the moment the walker could read
//! it, and stays cached until the process's translations are invalidated.
//! What is cached is what the gpu may still reach, whatever the tables say
//! by then.
//!
//! The model follows the tables as the driver writes them, from the root
//! each queue was registered with: PDB2, PDB1, PDB0, then a 2 MiB leaf or a
//! PTB of 4 KiB leaves (`amdgpu_vm.h:57-68`, `gmc_v12_0.c:450-483`). Only
//! leaves are cached, not the directory entries on the way to them. An entry
//! counts from when it is written, not from when it is flushed: nothing
//! says a write cannot arrive early.

use std::collections::BTreeMap;
use std::vec::Vec;

use super::super::vm_defs::{
    AMDGPU_PDE_PTE_GFX12, AMDGPU_PTE_SYSTEM, AMDGPU_PTE_VALID, AMDGPU_PTE_WRITEABLE,
};
use super::{MOCK_FB_OFFSET, OracleState};

const TABLE_BYTES: u64 = 4096;
const ENTRIES: u64 = TABLE_BYTES / 8;
const ROOT_SHIFT: u8 = 39;
const HUGE_SHIFT: u8 = 21;
const PAGE_SHIFT: u8 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Walker {
    Process(u16),
    Video(u32),
}

#[derive(Clone, Copy)]
struct Table {
    by: Walker,
    shift: u8,
    va: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Vram(u64),
    Bus(u64),
}

impl Target {
    pub const fn add(self, off: u64) -> Self {
        match self {
            Self::Vram(at) => Self::Vram(at + off),
            Self::Bus(at) => Self::Bus(at + off),
        }
    }
}

enum Entry {
    Absent,
    Table(u64),
    Leaf { target: Target, write: bool },
}

/// What the walker makes of `e` in a table whose entries span `1 << shift`.
/// A leaf above PDB0 is not walked, and a PTB entry is one only when marked.
fn entry(shift: u8, e: u64) -> Entry {
    if e & AMDGPU_PTE_VALID == 0 {
        return Entry::Absent;
    }
    let leaf = e & AMDGPU_PDE_PTE_GFX12 != 0;
    let system = e & AMDGPU_PTE_SYSTEM != 0;
    let address = match (shift, leaf) {
        (PAGE_SHIFT, true) | (_, false) => e & 0x0000_ffff_ffff_f000,
        (HUGE_SHIFT, true) => e & 0x0000_ffff_ffe0_0000,
        _ => return Entry::Absent,
    };
    let write = e & AMDGPU_PTE_WRITEABLE != 0;
    if leaf && system {
        return Entry::Leaf {
            target: Target::Bus(address),
            write,
        };
    }
    match (address.checked_sub(MOCK_FB_OFFSET), shift, leaf, system) {
        (Some(vram), _, true, false) => Entry::Leaf {
            target: Target::Vram(vram),
            write,
        },
        (Some(page), HUGE_SHIFT.., false, false) => Entry::Table(page),
        _ => Entry::Absent,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    pub by: Walker,
    pub va: u64,
    pub target: Target,
    pub len: u64,
    pub write: bool,
}

#[derive(Default)]
pub(super) struct Tlb {
    /// Each root table a queue is registered with: whose, and how many queues.
    roots: BTreeMap<u64, (u16, u32)>,
    /// Every table a walk from one of those roots reaches now.
    tables: BTreeMap<u64, Table>,
    cached: BTreeMap<(Walker, u64), Reach>,
    video: BTreeMap<u32, u64>,
    /// A write into a followed table that was neither a whole entry nor a
    /// zeroing: the model lost track of that table.
    pub(super) unfollowed: Option<u64>,
}

impl Tlb {
    pub(super) fn reach(&self) -> Vec<Reach> {
        self.cached.values().copied().collect()
    }

    pub(super) fn reset(&mut self) {
        self.roots.clear();
        self.tables.clear();
        self.cached.clear();
        self.video.clear();
    }

    pub(super) fn reaches_bus(&self, base: u64, len: u64) -> Option<u64> {
        let end = base.saturating_add(len);
        self.cached.values().find_map(|r| match r.target {
            Target::Bus(b) if b < end && b.saturating_add(r.len) > base => Some(b),
            _ => None,
        })
    }
}

impl OracleState {
    /// The gpu can walk the table at `page` from here on: its leaves are
    /// cached and its tables followed.
    fn tlb_follow(&mut self, page: u64, table: Table) {
        if page as usize + TABLE_BYTES as usize > self.vram.len() {
            return;
        }
        self.tlb.tables.insert(page, table);
        for index in 0..ENTRIES {
            let e = self.cpu_u64_vram(page + index * 8);
            self.tlb_see(table, index, e, true);
        }
    }

    fn tlb_see(&mut self, table: Table, index: u64, e: u64, follow: bool) {
        let va = table.va + (index << table.shift);
        match entry(table.shift, e) {
            Entry::Absent => {}
            Entry::Leaf { target, write } => {
                let reach = Reach {
                    by: table.by,
                    va,
                    target,
                    len: 1 << table.shift,
                    write,
                };
                self.tlb.cached.insert((table.by, va), reach);
            }
            Entry::Table(page) => {
                let below = Table {
                    shift: table.shift - 9,
                    va,
                    ..table
                };
                match follow {
                    true => self.tlb_follow(page, below),
                    false => self.tlb_read(page, below),
                }
            }
        }
    }

    fn tlb_read(&mut self, page: u64, table: Table) {
        if page as usize + TABLE_BYTES as usize > self.vram.len() {
            return;
        }
        for index in 0..ENTRIES {
            let e = self.cpu_u64_vram(page + index * 8);
            self.tlb_see(table, index, e, false);
        }
    }

    pub(super) fn tlb_video_walk(&mut self, context: u32, root: u64) -> Result<(), &'static str> {
        if self
            .tlb
            .video
            .insert(context, root)
            .is_some_and(|held| held != root)
        {
            return Err(
                "a video job read through a context the block still held another space's tables of",
            );
        }
        let table = Table {
            by: Walker::Video(context),
            shift: ROOT_SHIFT,
            va: 0,
        };
        self.tlb_read(root, table);
        Ok(())
    }

    pub(super) fn tlb_video_invalidated(&mut self, contexts: u32) {
        let kept = |c: u32| contexts & 1 << c == 0;
        self.tlb.video.retain(|&c, _| kept(c));
        (self.tlb.cached).retain(|&(by, _), _| !matches!(by, Walker::Video(c) if !kept(c)));
    }

    /// No walk reaches the table at `page` any more, nor what hangs from it.
    fn tlb_forget(&mut self, page: u64) {
        let Some(table) = self.tlb.tables.remove(&page) else {
            return;
        };
        for index in 0..ENTRIES {
            if let Entry::Table(below) = entry(table.shift, self.cpu_u64_vram(page + index * 8)) {
                self.tlb_forget(below);
            }
        }
    }

    fn tlb_follow_root(&mut self, root: u64, pasid: u16) {
        let table = Table {
            by: Walker::Process(pasid),
            shift: ROOT_SHIFT,
            va: 0,
        };
        self.tlb_follow(root, table);
    }

    /// The driver is about to write the entry `val` at `off`. With the
    /// queues suspended nothing walks, and the resume looks again.
    pub(super) fn tlb_before_write64(&mut self, off: u64, val: u64) {
        let Some(&table) = self.tlb.tables.get(&(off & !(TABLE_BYTES - 1))) else {
            return;
        };
        if self.mes_suspended {
            return;
        }
        if !off.is_multiple_of(8) {
            self.tlb.unfollowed = Some(off);
            return;
        }
        if let Entry::Table(below) = entry(table.shift, self.cpu_u64_vram(off)) {
            self.tlb_forget(below);
        }
        self.tlb_see(table, (off & (TABLE_BYTES - 1)) / 8, val, true);
    }

    /// The driver is about to zero `len` bytes at `off`.
    pub(super) fn tlb_before_zero(&mut self, off: u64, len: u64) {
        let mut at = off;
        while at < off + len {
            let page = at & !(TABLE_BYTES - 1);
            let end = (page + TABLE_BYTES).min(off + len);
            if self.tlb.tables.contains_key(&page) {
                for entry_off in (at..end).step_by(8) {
                    self.tlb_before_write64(entry_off, 0);
                }
            }
            at = end;
        }
    }

    /// The driver is about to write `len` bytes at `off` in some other way,
    /// which no table is written by.
    pub(super) fn tlb_before_other_write(&mut self, off: u64, len: u64) {
        let first = off & !(TABLE_BYTES - 1);
        if self.tlb.tables.range(first..off + len).next().is_some() {
            self.tlb.unfollowed = Some(off);
        }
    }

    pub(super) fn tlb_queue_added(&mut self, root: u64, pasid: u16) {
        let queues = &mut self.tlb.roots.entry(root).or_insert((pasid, 0)).1;
        *queues += 1;
        if *queues == 1 && !self.mes_suspended {
            self.tlb_follow_root(root, pasid);
        }
    }

    pub(super) fn tlb_queue_removed(&mut self, root: u64) {
        let Some((_, queues)) = self.tlb.roots.get_mut(&root) else {
            return;
        };
        *queues -= 1;
        if *queues == 0 {
            self.tlb.roots.remove(&root);
            self.tlb_forget(root);
        }
    }

    /// The process's translations are dropped; with a queue registered, its
    /// buffers touch everything still mapped at once.
    pub(super) fn tlb_invalidated(&mut self, pasid: u16) {
        (self.tlb.cached).retain(|&(by, _), _| by != Walker::Process(pasid));
        if !self.mes_suspended {
            self.tlb_walk_roots(Some(pasid));
        }
    }

    /// The queues run again, and walk whatever the tables became meanwhile.
    pub(super) fn tlb_resumed(&mut self) {
        self.tlb.tables.clear();
        self.tlb_walk_roots(None);
    }

    fn tlb_walk_roots(&mut self, only: Option<u16>) {
        let roots: Vec<(u64, u16)> = self
            .tlb
            .roots
            .iter()
            .map(|(&root, &(pasid, _))| (root, pasid))
            .filter(|&(_, pasid)| only.is_none_or(|only| only == pasid))
            .collect();
        for (root, pasid) in roots {
            self.tlb_follow_root(root, pasid);
        }
    }
}
