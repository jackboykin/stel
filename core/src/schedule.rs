//! The core under seeded schedules. A seed draws a program: several clients
//! that open, allocate, share, queue, submit and close in any order, over the
//! model of the card. After every step the invariants below are checked
//! against what the model's own page walk and memory say, and a seed run
//! twice must write the same log.
//!
//! The runner plays the host's part, as the kernel host does: it owns the
//! doorbell slots, and it counts who holds a shared block so a block is freed
//! by its last holder.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::string::String;
use std::vec::Vec;
use std::{format, vec};

use super::device::Device;
use super::error::ErrorKind;
use super::iface::IndirectBuffer;
use super::mem::{BLOCK_SIZE, VramBlock};
use super::mock::MockPlatform;
use super::platform::Platform;
use super::pm4::{MAX_GFX_QUEUE_SLOTS, Pm4Builder, Ring};
use super::vm::{AddressSpace, MemType};

const MAX_CLIENTS: usize = 4;
/// Where in a block's first page a submission's indirect buffer is written,
/// and where the words it writes land: apart, so neither overwrites the other.
const IB_AT: u64 = 0;
const DATA_AT: u64 = 0x1000;
const DATA_WORDS: u64 = 64;

/// One draw of the seed, named by what it decides and what it is about, so a
/// change that adds a draw elsewhere moves no other (splitmix64 over a hash
/// of the site).
fn draw(seed: u64, site: &str, about: u64) -> u64 {
    let mut x = seed ^ about.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for b in site.bytes() {
        x = (x ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

struct Mem {
    va: u64,
    /// Each block's offset in vram, as the model's page walk found it.
    blocks: Vec<u64>,
}

struct Queue {
    ring: Ring,
    slot: u32,
    /// The highest fence value seen, while the client has not forged it.
    seen: Option<u64>,
}

struct Client {
    space: AddressSpace,
    mems: Vec<Mem>,
    queues: Vec<Queue>,
    /// Addresses this client unmapped and has not been handed again.
    stale: BTreeSet<u64>,
}

impl Client {
    fn root(&self) -> u64 {
        self.space.root_pd_addr() & !0xfff
    }
}

pub(super) struct World {
    dev: Device<MockPlatform>,
    clients: Vec<Option<Client>>,
    /// How many mappings hold each block, by its vram offset.
    held: BTreeMap<u64, u32>,
    /// Every word a submission wrote through the gpu, by vram offset.
    written: BTreeMap<u64, u32>,
    free_slots: Vec<u32>,
    /// Free vram once bring-up is done, which the last close must restore.
    baseline: u64,
    /// An invariant a step saw broken as it happened.
    broken: Option<String>,
    log: String,
}

impl World {
    pub(super) fn new() -> World {
        let dev = Device::bring_up(MockPlatform::new(false, false)).expect("cold bring-up");
        let baseline = dev.free_vram_bytes();
        World {
            dev,
            clients: (0..MAX_CLIENTS).map(|_| None).collect(),
            held: BTreeMap::new(),
            written: BTreeMap::new(),
            free_slots: (0..MAX_GFX_QUEUE_SLOTS).collect(),
            baseline,
            broken: None,
            log: String::new(),
        }
    }

    fn live(&self) -> Vec<usize> {
        (0..MAX_CLIENTS)
            .filter(|&c| self.clients[c].is_some())
            .collect()
    }

    /// One step of the program. What the core refuses is logged and is part
    /// of what the seed must reproduce.
    fn step(&mut self, seed: u64, step: u64) {
        let live = self.live();
        let pick = |site: &str, n: usize| (draw(seed, site, step) % n.max(1) as u64) as usize;
        // Out of 32: opens outnumber closes so several clients are alive at
        // once, and most steps are memory moving and work submitted.
        let kind = draw(seed, "step", step) % 32;
        if live.is_empty() || (kind < 3 && live.len() < MAX_CLIENTS) {
            return self.open(step);
        }
        let c = live[pick("client", live.len())];
        let (mems, queues) = {
            let client = self.clients[c].as_ref().expect("live");
            (client.mems.len(), client.queues.len())
        };
        match kind {
            3 => self.close(c, step),
            4..=9 => self.alloc(
                c,
                step,
                1 + pick("blocks", 3) as u32,
                pick("adjacent", 2) == 1,
            ),
            10..=13 if mems > 0 => self.free(c, step, pick("mem", mems), pick("path", 2) == 1),
            14..=16 if mems > 0 && live.len() > 1 => {
                let to = live[pick("to", live.len())];
                if to != c {
                    self.share(c, pick("mem", mems), to, step);
                }
            }
            17..=19 if queues < 2 && !self.free_slots.is_empty() => {
                let slot = self
                    .free_slots
                    .swap_remove(pick("slot", self.free_slots.len()));
                self.queue(c, step, slot);
            }
            20 if queues > 0 => self.unqueue(c, step, pick("queue", queues)),
            21..=27 if queues > 0 && mems > 0 => {
                let word = draw(seed, "word", step);
                self.write(c, step, pick("queue", queues), pick("mem", mems), word);
            }
            28 if queues > 0 => self.empty(c, step, pick("queue", queues)),
            29 | 30 if queues > 0 && mems > 0 => {
                self.forge(c, step, pick("queue", queues), pick("mem", mems));
            }
            _ => {}
        }
    }

    fn open(&mut self, step: u64) {
        let Some(c) = (0..MAX_CLIENTS).find(|&c| self.clients[c].is_none()) else {
            return;
        };
        match self.dev.create_address_space() {
            Ok(space) => {
                self.clients[c] = Some(Client {
                    space,
                    mems: vec![],
                    queues: vec![],
                    stale: BTreeSet::new(),
                });
                let _ = writeln!(self.log, "{step}: open {c}");
            }
            Err(e) => {
                let _ = writeln!(self.log, "{step}: open {c} refused: {:?}", e.kind);
            }
        }
    }

    fn close(&mut self, c: usize, step: u64) {
        while !self.clients[c].as_ref().expect("live").queues.is_empty() {
            self.unqueue(c, step, 0);
        }
        while !self.clients[c].as_ref().expect("live").mems.is_empty() {
            self.free(c, step, 0, false);
        }
        let client = self.clients[c].take().expect("live");
        self.dev.destroy_address_space(client.space);
        let _ = writeln!(self.log, "{step}: close {c}");
    }

    fn alloc(&mut self, c: usize, step: u64, blocks: u32, adjacent: bool) {
        let client = self.clients[c].as_mut().expect("live");
        match self
            .dev
            .alloc_and_map(&mut client.space, blocks, adjacent, MemType::Uc)
        {
            Ok(va) => {
                let root = client.root();
                let found: Vec<u64> = (0..u64::from(blocks))
                    .map(|i| {
                        self.dev
                            .platform()
                            .gpu_sees(root, va + i * BLOCK_SIZE, false)
                            .unwrap_or(u64::MAX)
                    })
                    .collect();
                for &block in &found {
                    // A block is handed out to one allocation at a time.
                    if self.held.contains_key(&block) {
                        self.broken.get_or_insert(format!(
                            "client {c} was allocated block {block:x}, which is still held"
                        ));
                    }
                    *self.held.entry(block).or_default() += 1;
                }
                for i in 0..u64::from(blocks) {
                    client.stale.remove(&(va + i * BLOCK_SIZE));
                }
                let _ = writeln!(self.log, "{step}: alloc {c} {blocks} at {va:x}");
                client.mems.push(Mem { va, blocks: found });
            }
            Err(e) => {
                let _ = writeln!(self.log, "{step}: alloc {c} {blocks} refused: {:?}", e.kind);
            }
        }
    }

    /// Unmap a mapping, and free each block this was the last holder of.
    /// `together` takes the core's one-call path when nothing is shared.
    fn free(&mut self, c: usize, step: u64, m: usize, together: bool) {
        let client = self.clients[c].as_mut().expect("live");
        let mem = client.mems.swap_remove(m);
        let count = mem.blocks.len() as u32;
        let last: Vec<VramBlock> = mem
            .blocks
            .iter()
            .filter(|b| self.held[*b] == 1)
            .map(|b| VramBlock((b / BLOCK_SIZE) as u32))
            .collect();
        let result = if together && last.len() == mem.blocks.len() {
            self.dev.unmap_and_free(&mut client.space, mem.va, count)
        } else {
            self.dev
                .unmap(&mut client.space, mem.va, count)
                .map(|()| self.dev.free_blocks(&last))
        };
        for (i, block) in mem.blocks.iter().enumerate() {
            client.stale.insert(mem.va + i as u64 * BLOCK_SIZE);
            let holders = self.held.get_mut(block).expect("held");
            *holders -= 1;
            if *holders == 0 {
                self.held.remove(block);
                self.written
                    .retain(|at, _| at / BLOCK_SIZE != block / BLOCK_SIZE);
            }
        }
        let _ = writeln!(
            self.log,
            "{step}: free {c} {:x}: {:?}",
            mem.va,
            result.map_err(|e| e.kind)
        );
    }

    fn share(&mut self, from: usize, m: usize, to: usize, step: u64) {
        let blocks = self.clients[from].as_ref().expect("live").mems[m]
            .blocks
            .clone();
        let named: Vec<VramBlock> = blocks
            .iter()
            .map(|b| VramBlock((b / BLOCK_SIZE) as u32))
            .collect();
        let client = self.clients[to].as_mut().expect("live");
        match self.dev.map(&mut client.space, &named, MemType::Uc) {
            Ok(va) => {
                for (i, block) in blocks.iter().enumerate() {
                    *self.held.entry(*block).or_default() += 1;
                    client.stale.remove(&(va + i as u64 * BLOCK_SIZE));
                }
                client.mems.push(Mem { va, blocks });
                let _ = writeln!(self.log, "{step}: share {from} to {to} at {va:x}");
            }
            Err(e) => {
                let _ = writeln!(
                    self.log,
                    "{step}: share {from} to {to} refused: {:?}",
                    e.kind
                );
            }
        }
    }

    fn queue(&mut self, c: usize, step: u64, slot: u32) {
        let client = self.clients[c].as_mut().expect("live");
        match self.dev.create_gfx_queue(&mut client.space, slot) {
            Ok(queue) => {
                // The core maps the queue's own block where it chooses.
                client.stale.remove(&(queue.ring_va() & !(BLOCK_SIZE - 1)));
                client.queues.push(Queue {
                    ring: Ring::new(queue),
                    slot,
                    seen: Some(0),
                });
                let _ = writeln!(self.log, "{step}: queue {c} on slot {slot}");
            }
            Err(e) => {
                self.free_slots.push(slot);
                let _ = writeln!(self.log, "{step}: queue {c} refused: {:?}", e.kind);
            }
        }
    }

    fn unqueue(&mut self, c: usize, step: u64, q: usize) {
        let client = self.clients[c].as_mut().expect("live");
        let queue = client.queues.swap_remove(q);
        self.free_slots.push(queue.slot);
        client
            .stale
            .insert(queue.ring.queue().ring_va() & !(BLOCK_SIZE - 1));
        let result = self
            .dev
            .destroy_gfx_queue(queue.ring.into_queue(), &mut client.space);
        let _ = writeln!(
            self.log,
            "{step}: unqueue {c} slot {}: {:?}",
            queue.slot,
            result.map_err(|e| e.kind)
        );
    }

    fn empty(&mut self, c: usize, step: u64, q: usize) {
        let client = self.clients[c].as_mut().expect("live");
        let ring = &mut client.queues[q].ring;
        let result = ring.submit(self.dev.platform(), &self.dev.props().ips, &[]);
        let _ = writeln!(
            self.log,
            "{step}: submit {c} nothing: {:?}",
            result.map_err(|e| e.kind)
        );
    }

    /// Have the gpu write `words` at `to` in the client's space, from an
    /// indirect buffer the cpu writes into the first block of `mem`.
    fn submit(
        &mut self,
        c: usize,
        q: usize,
        m: usize,
        to: u64,
        words: &[u32],
    ) -> Result<u64, ErrorKind> {
        let client = self.clients[c].as_mut().expect("live");
        let (ib_va, ib_at) = (client.mems[m].va + IB_AT, client.mems[m].blocks[0] + IB_AT);
        let mut buffer = [0u32; 16];
        let mut ib = Pm4Builder::new(&mut buffer);
        ib.write_data(to, words, false).map_err(|e| e.kind)?;
        let p = self.dev.platform();
        for (i, &word) in ib.dwords().iter().enumerate() {
            p.vram_write32(ib_at + i as u64 * 4, word)
                .map_err(|e| e.kind)?;
        }
        let ibs = [IndirectBuffer {
            va: ib_va,
            dwords: ib.dwords().len() as u32,
        }];
        client.queues[q]
            .ring
            .submit(p, &self.dev.props().ips, &ibs)
            .map_err(|e| e.kind)
    }

    /// A well-behaved submission: one word into the client's own memory,
    /// which the cpu then reads back.
    fn write(&mut self, c: usize, step: u64, q: usize, m: usize, word: u64) {
        let (va, at) = {
            let mem = &self.clients[c].as_ref().expect("live").mems[m];
            let offset = DATA_AT + (word >> 32) % DATA_WORDS * 4;
            (mem.va + offset, mem.blocks[0] + offset)
        };
        let value = word as u32;
        let result = self.submit(c, q, m, va, &[value]);
        if result.is_ok() {
            self.written.insert(at, value);
        }
        let _ = writeln!(
            self.log,
            "{step}: submit {c} {value:x} to {va:x}: {result:?}"
        );
    }

    /// A hostile submission: the client's own indirect buffer overwrites its
    /// queue's fence word. From here that queue's fence says nothing.
    fn forge(&mut self, c: usize, step: u64, q: usize, m: usize) {
        let fence = self.clients[c].as_ref().expect("live").queues[q]
            .ring
            .queue()
            .fence_va();
        let result = self.submit(c, q, m, fence, &[u32::MAX, u32::MAX]);
        self.clients[c].as_mut().expect("live").queues[q].seen = None;
        let _ = writeln!(self.log, "{step}: forge {c} fence: {result:?}");
    }

    /// The invariants, as one sentence each. `Err` names the first broken.
    pub(super) fn check(&mut self) -> Result<(), String> {
        if let Some(broken) = &self.broken {
            return Err(broken.clone());
        }
        let p = self.dev.platform();
        let mut holders: BTreeMap<u64, u32> = BTreeMap::new();
        for (c, client) in self.clients.iter_mut().enumerate() {
            let Some(client) = client else { continue };
            let root = client.root();
            for mem in &client.mems {
                for (i, &block) in mem.blocks.iter().enumerate() {
                    let va = mem.va + i as u64 * BLOCK_SIZE;
                    *holders.entry(block).or_default() += 1;
                    // A space maps exactly the blocks it was given.
                    if p.gpu_sees(root, va, true) != Some(block) {
                        return Err(format!(
                            "client {c} at {va:x} is given block {block:x} and the gpu sees {:x?}",
                            p.gpu_sees(root, va, true)
                        ));
                    }
                }
            }
            // What a space gave back, the gpu no longer reaches through it.
            for &va in &client.stale {
                if let Some(block) = p.gpu_sees(root, va, false) {
                    return Err(format!(
                        "client {c} unmapped {va:x} and the gpu still sees block {block:x} there"
                    ));
                }
            }
            for queue in &mut client.queues {
                let ring = queue.ring.queue();
                // A ring and its write pointer are the gpu's to read, never to write.
                for (name, va) in [("ring", ring.ring_va()), ("write pointer", ring.wptr_va())] {
                    if p.gpu_sees(root, va, false).is_none() || p.gpu_sees(root, va, true).is_some()
                    {
                        return Err(format!(
                            "client {c}'s {name} at {va:x} is not read-only to the gpu"
                        ));
                    }
                }
                // A well-behaved client's fence never goes back and never passes what was submitted.
                if let Some(seen) = queue.seen {
                    let now = queue.ring.completed(p).map_err(|e| format!("fence: {e}"))?;
                    if now < seen || now > queue.ring.submitted() {
                        return Err(format!(
                            "client {c}'s fence went from {seen} to {now} with {} submitted",
                            queue.ring.submitted()
                        ));
                    }
                    queue.seen = Some(now);
                }
            }
        }
        // A block is held by exactly the mappings it was handed to, so none is handed out twice.
        if holders != self.held {
            return Err(format!(
                "blocks are held {holders:x?}, and the host counted {:x?}",
                self.held
            ));
        }
        // What one submission wrote, no other step changed.
        for (&at, &value) in &self.written {
            let now = p.vram_read32(at).map_err(|e| format!("read back: {e}"))?;
            if now != value {
                return Err(format!(
                    "the word at {at:x} was written {value:x} and reads {now:x}"
                ));
            }
        }
        // The core's own tables aside, vram is free unless a client holds it.
        let free = self.dev.free_vram_bytes();
        let held = self.held.len() as u64 * BLOCK_SIZE;
        if free + held > self.baseline {
            return Err(format!(
                "{free:x} bytes are free with {held:x} held, of {:x}",
                self.baseline
            ));
        }
        Ok(())
    }

    /// Close everything; free vram is then what bring-up left.
    fn finish(mut self, steps: u64) -> Result<String, String> {
        for c in self.live() {
            self.close(c, steps);
            self.check()?;
        }
        let free = self.dev.free_vram_bytes();
        if free != self.baseline {
            return Err(format!(
                "after the last close {free:x} bytes are free, and bring-up left {:x}",
                self.baseline
            ));
        }
        let p = self.dev.shutdown().map_err(|e| format!("shutdown: {e}"))?;
        p.assert_all_hardware_invariants();
        let _ = writeln!(self.log, "trace {:x}", draw(0, &p.trace(), 0));
        Ok(self.log)
    }
}

/// Run one seed's program to its end and return its log.
pub(super) fn run(seed: u64) -> Result<String, String> {
    let mut world = World::new();
    let steps = 48 + draw(seed, "steps", 0) % 144;
    for step in 0..steps {
        world.step(seed, step);
        world
            .check()
            .map_err(|broken| format!("step {step}: {broken}\n{}", world.log))?;
    }
    world.finish(steps)
}

/// `STEL_SEED` replays one seed and prints its log; `STEL_SEEDS` sets how
/// many run, from `STEL_SEEDS_FROM` on.
#[test]
fn every_seed_keeps_the_invariants_and_writes_one_log() {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let (from, count) = match number("STEL_SEED") {
        Some(seed) => (seed, 1),
        None => (
            number("STEL_SEEDS_FROM").unwrap_or(0),
            number("STEL_SEEDS").unwrap_or(64),
        ),
    };
    for seed in from..from + count {
        let replay = format!(
            "replay with STEL_SEED={seed} cargo test -p stel-core every_seed -- --nocapture"
        );
        let first = run(seed).unwrap_or_else(|broken| panic!("seed {seed}, {broken}{replay}"));
        let second =
            run(seed).unwrap_or_else(|broken| panic!("seed {seed}, second run, {broken}{replay}"));
        assert!(
            first == second,
            "seed {seed} wrote two logs:\n{first}\n{second}\n{replay}"
        );
        if count == 1 {
            std::println!("{first}");
        }
    }
}

/// A world with one client that has two blocks, a queue, and one word
/// written through the gpu, which every invariant holds for.
fn small_world() -> World {
    let mut world = World::new();
    world.open(0);
    world.alloc(0, 1, 2, false);
    world.queue(0, 2, 5);
    world.write(0, 3, 0, 0, 0x0000_0003_1234_5678);
    world.check().expect("a sound world");
    world
}

/// Each invariant says no to the state it forbids, made here behind the
/// runner's back as a broken core would make it.
#[test]
fn each_invariant_refuses_what_it_forbids() {
    let broken = |world: &mut World, what: &str| {
        let said = world.check().expect_err(what);
        assert!(said.contains(what), "wanted `{what}`, got `{said}`");
    };

    // A block freed while it is still held: the next allocations are handed it again.
    let mut world = small_world();
    let block = world.clients[0].as_ref().unwrap().mems[0].blocks[1];
    world
        .dev
        .free_blocks(&[VramBlock((block / BLOCK_SIZE) as u32)]);
    for step in 0..8 {
        world.alloc(0, step, 3, false);
    }
    broken(&mut world, "which is still held");

    // A mapping that outlives its unmap.
    let mut world = small_world();
    let client = world.clients[0].as_mut().unwrap();
    let (va, block) = (client.mems[0].va, client.mems[0].blocks[0]);
    world.free(0, 4, 0, true);
    let client = world.clients[0].as_mut().unwrap();
    let again = world.dev.map(
        &mut client.space,
        &[VramBlock((block / BLOCK_SIZE) as u32)],
        MemType::Uc,
    );
    assert_eq!(again.ok(), Some(va), "the address is reused");
    broken(&mut world, "the gpu still sees");

    // A space that maps another block than it was given.
    let mut world = small_world();
    world.clients[0].as_mut().unwrap().mems[0].blocks.swap(0, 1);
    broken(&mut world, "is given block");

    // A block handed to two mappings the host counted as one.
    let mut world = small_world();
    let block = world.clients[0].as_ref().unwrap().mems[0].blocks[0];
    world.held.insert(block, 2);
    broken(&mut world, "blocks are held");

    // A word some other step changed.
    let mut world = small_world();
    let at = *world.written.keys().next().unwrap();
    world.dev.platform().vram_write32(at, 0).unwrap();
    broken(&mut world, "was written");

    // A fence past what was submitted, and one that went back.
    let mut world = small_world();
    let fence = world.clients[0].as_ref().unwrap().queues[0]
        .ring
        .queue()
        .fence_vram();
    world.dev.platform().vram_write64(fence, 9).unwrap();
    broken(&mut world, "fence went from");
    world.dev.platform().vram_write64(fence, 0).unwrap();
    broken(&mut world, "fence went from");
}
