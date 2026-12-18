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
use std::string::String;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::vec::Vec;
use std::{format, panic, vec};

use super::device::{Device, Work};
use super::discovery_defs::OSSSYS_HWID;
use super::error::{Error, ErrorKind};
use super::iface::IndirectBuffer;
use super::ih::v7_0::{IH_RING_ENTRIES, IrqEvent, IrqHandler, PlatformIrqIo};
use super::ih::v7_0_regs::{IH_RB_CNTL, IH_RB_CNTL_WPTR_OVERFLOW_CLEAR};
use super::mem::{BLOCK_SIZE, PAGE_SIZE, PAGES_PER_BLOCK, VramBlock};
use super::mock::{Choice, MockPlatform, Reach, Target, Walker, What, Which, draw, vram_at};
use super::nbif::v6_3_1_regs::AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START;
use super::platform::{DmaBuf, Platform, field_set, ring_doorbell, rreg32, wreg32};
use super::pm4::{HANG_MS, MAX_GFX_QUEUE_SLOTS, Pm4Builder, RING_UNITS, Ring};
use super::pm4_defs::{PACKET_TYPE3, PACKET3_NOP};
use super::vcn::messages::{WRITE_MEMORY_WORDS, write_memory};
use super::vcn::v5_0_0::{VIDEO_IDLE_MS, WAITING_PER_QUEUE};
use super::vm::{AddressSpace, BusRun, MemType, PagePerms};

const MAX_CLIENTS: usize = 4;
/// Where in a block a submission's indirect buffer is written: by where on
/// the ring the submission begins. One takes two units at least, so a place
/// for every two of the ring's and one for the next keeps each from being
/// overwritten before the gpu has read it.
const IB_AT: u64 = 0;
const IB_BYTES: u64 = 32;
const IBS: u64 = RING_UNITS / 2 + 1;
const VIDEO_LANES: u32 = 3;
const LANES: u64 = (MAX_GFX_QUEUE_SLOTS + VIDEO_LANES) as u64;
/// Where the words a queue's submissions write land: apart from every
/// buffer and from every other queue's words, so which of two queues the
/// gpu runs first never decides what a word holds.
const DATA_AT: u64 = IB_AT + MAX_GFX_QUEUE_SLOTS as u64 * IBS * IB_BYTES;
const DATA_WORDS: u64 = 64;
const MESSAGES_AT: u64 = DATA_AT + LANES * DATA_WORDS * 4;
const MESSAGE_BYTES: u64 = 64;
const MESSAGES: u64 = WAITING_PER_QUEUE as u64 + 2;
const _: () = assert!(WRITE_MEMORY_WORDS as u64 * 4 <= MESSAGE_BYTES);
const _: () = assert!(MESSAGES_AT + VIDEO_LANES as u64 * MESSAGES * MESSAGE_BYTES <= BLOCK_SIZE);

struct Mem {
    va: u64,
    /// Each block's offset in vram, as the model's page walk found it.
    blocks: Vec<u64>,
}

struct HostMem {
    va: u64,
    slots: u32,
    bufs: Vec<DmaBuf>,
    writable: bool,
}

impl HostMem {
    fn total_pages(&self) -> u64 {
        self.bufs.iter().map(|b| b.size as u64 / PAGE_SIZE).sum()
    }

    fn holds(&self, va: u64, bus: u64, len: u64) -> bool {
        let Some(mut off) = va.checked_sub(self.va) else {
            return false;
        };
        for b in &self.bufs {
            let size = b.size as u64;
            if off < size {
                return off + len <= size && bus == b.device_addr + off;
            }
            off -= size;
        }
        false
    }
}

struct Queue {
    work: Work,
    slot: u32,
    /// The highest fence value seen, while the client has not forged it.
    seen: Option<u64>,
    /// Where the fence stood at the last time step, and how much of the
    /// program's time its work has been outstanding with it standing there.
    standing: (u64, u64),
}

/// A word a submission writes, known only once its queue's fence says the
/// submission is done.
struct Pending {
    slot: u32,
    seq: u64,
    at: u64,
    value: u32,
}

struct Client {
    space: AddressSpace,
    mems: Vec<Mem>,
    host_mems: Vec<HostMem>,
    queues: Vec<Queue>,
    /// Addresses this client unmapped and has not been handed again.
    stale: BTreeSet<u64>,
    /// The device ended in the middle of a call for this client, so what
    /// it held may be half let go. The runner asks nothing more for it and
    /// never frees what it held.
    cut: bool,
}

impl Queue {
    fn ring(&self) -> Option<&Ring> {
        match &self.work {
            Work::Graphics(ring) => Some(ring),
            Work::Video(_) => None,
        }
    }

    fn ring_mut(&mut self) -> Option<&mut Ring> {
        match &mut self.work {
            Work::Graphics(ring) => Some(ring),
            Work::Video(_) => None,
        }
    }
}

impl Client {
    fn root(&self) -> u64 {
        self.space.root_pd_addr() & !0xfff
    }

    fn walks(&self, by: Walker) -> bool {
        match by {
            Walker::Process(pasid) => pasid == self.space.pasid,
            Walker::Video(context) => {
                (self.space.video_context()).is_some_and(|held| held.number() == context)
            }
        }
    }
}

pub(super) struct World {
    dev: Device<MockPlatform>,
    clients: Vec<Option<Client>>,
    /// How many mappings hold each block, by its vram offset.
    held: BTreeMap<u64, u32>,
    held_dma: BTreeMap<u64, (DmaBuf, u32)>,
    /// Every word a submission wrote through the gpu, by vram offset.
    written: BTreeMap<u64, u32>,
    /// Words submitted and not yet known to be written.
    pending: Vec<Pending>,
    free_slots: Vec<u32>,
    free_lanes: Vec<u32>,
    video_stood: u64,
    /// Free vram once bring-up is done, which the last close must restore.
    baseline: u64,
    /// An invariant a step saw broken as it happened.
    broken: Option<String>,
    ended: bool,
    /// The scheduler firmware timed out or failed, or the card reported a
    /// fault. The kernel host resets the card at that; the runner asks
    /// nothing more of it but to shut down.
    dead: bool,
    /// The card reported a fault, which a sound card does when a client
    /// touches what it does not hold.
    faulted: bool,
    video_touched: bool,
    /// The queues run only when the gpu does, however much time passes.
    queues_held: bool,
    /// The video ring hung, as one on a card whose queues are held does
    /// once time passes, and the host resets the card.
    hung: bool,
    /// The card went.
    gone: bool,
    /// The host's copy of the interrupt half, as the kernel host keeps one.
    irq: IrqHandler,
    /// The number of the last interrupt entry the driver read.
    heard: u64,
    /// Where each client touched what it does not hold, by its pasid.
    touches: Vec<(u16, u64)>,
    /// Where each part of the program began: how many choices the run had
    /// made, and the step.
    began: Vec<(u64, u64)>,
    pub(super) log: String,
}

impl World {
    /// A card brought up, whose program is drawn from `seed`, with one
    /// choice going another way if one is named.
    pub(super) fn new(seed: u64, other: Option<(Which, u64)>) -> World {
        let dev = Device::bring_up(MockPlatform::new(false, false)).expect("cold bring-up");
        let baseline = dev.free_vram_bytes();
        let irq = dev.irq_handler();
        dev.platform().seeded(seed);
        if let Some((which, way)) = other {
            dev.platform().otherwise(which, way);
        }
        World {
            dev,
            clients: (0..MAX_CLIENTS).map(|_| None).collect(),
            held: BTreeMap::new(),
            held_dma: BTreeMap::new(),
            written: BTreeMap::new(),
            pending: Vec::new(),
            free_slots: (0..MAX_GFX_QUEUE_SLOTS).collect(),
            free_lanes: (MAX_GFX_QUEUE_SLOTS..).take(VIDEO_LANES as usize).collect(),
            video_stood: 0,
            baseline,
            broken: None,
            ended: false,
            dead: false,
            faulted: false,
            video_touched: false,
            queues_held: false,
            hung: false,
            gone: false,
            irq,
            heard: 0,
            touches: Vec::new(),
            began: Vec::new(),
            log: String::new(),
        }
    }

    /// The clients a step may act for.
    fn live(&self) -> Vec<usize> {
        (0..MAX_CLIENTS)
            .filter(|&c| self.clients[c].as_ref().is_some_and(|client| !client.cut))
            .collect()
    }

    /// One of `n`, drawn for the program at `site` about `about`.
    fn pick(&self, site: &'static str, about: u64, n: u64) -> u64 {
        self.dev.platform().choose(What::Program(site, about), n)
    }

    /// Run part of the program, noting where its choices begin. A choice
    /// that goes another way in it is logged, unless it is a write lost:
    /// what notices that is the log changing.
    fn noting(&mut self, step: u64, part: impl FnOnce(&mut World)) {
        let p = self.dev.platform();
        let went = p.went_otherwise();
        self.began.push((p.choices_made(), step));
        part(self);
        if self.dev.ended() != self.ended {
            self.broken.get_or_insert(format!(
                "the device ended at step {step}, and no call was refused for it"
            ));
            self.ended = true;
        }
        match (went, self.dev.platform().went_otherwise()) {
            (None, Some(Choice { what, .. })) if !matches!(what, What::Write(..)) => {
                self.log += &format!("    {what:?} went another way in that\n");
            }
            _ => {}
        }
        if self.dev.platform().gone() && !self.gone {
            self.card_went(step);
        }
    }

    /// The card has gone, which the host's bus tells it. No fence speaks
    /// for work any more, and nothing the card's memory reads as is known.
    fn card_went(&mut self, step: u64) {
        (self.dead, self.gone) = (true, true);
        self.pending.clear();
        self.written.clear();
        for queue in (self.clients.iter_mut().flatten()).flat_map(|client| &mut client.queues) {
            queue.seen = None;
        }
        self.log += &format!("{step}: the card is gone\n");
    }

    /// Every choice the program's own steps made: its number, the step, and
    /// what it decided.
    pub(super) fn program(&self) -> Vec<ProgramChoice> {
        let choices = self.dev.platform().choices();
        let mut parts = self.began.iter().peekable();
        let mut step = None;
        let mut program = Vec::new();
        for (number, &choice) in (0..).zip(&choices) {
            while let Some(&&(_, next)) = parts.peek().filter(|part| part.0 <= number) {
                step = Some(next);
                parts.next();
            }
            if let Some(step) = step {
                program.push(ProgramChoice {
                    number,
                    step,
                    choice,
                });
            }
        }
        program
    }

    /// One step of the program. What the core refuses is logged and is part
    /// of what the seed must reproduce.
    fn step(&mut self, step: u64) {
        let live = self.live();
        let p = self.dev.platform().clone();
        let pick = |site, n: usize| p.choose(What::Program(site, step), n.max(1) as u64) as usize;
        // Out of 36: opens outnumber closes so several clients are alive at
        // once, and most steps are memory moving and work submitted, which
        // the gpu runs when the cpu waits or here, a step of its own.
        let kind = pick("step", 36);
        if live.is_empty() || kind < 3 {
            return self.open(step);
        }
        let c = live[pick("client", live.len())];
        let client = self.clients[c].as_ref().expect("live");
        let [mems, host_mems, queues] = [
            client.mems.len(),
            client.host_mems.len(),
            client.queues.len(),
        ];
        match kind {
            3 => self.close(c, step),
            4..=8 => {
                // Now and then up to all that is free and more, so that vram
                // runs out and what follows is refused.
                let most = match pick("much", 8) {
                    0 => (self.dev.free_vram_bytes() / BLOCK_SIZE) as usize + 2,
                    _ => 3,
                };
                self.alloc(
                    c,
                    step,
                    1 + pick("blocks", most) as u32,
                    pick("adjacent", 2) == 1,
                );
            }
            9 => self.alloc_bus(c, step, pick("huge", 2) == 1, pick("ro", 4) != 0),
            10..=12 if mems > 0 => self.free(c, step, pick("mem", mems), pick("path", 2) == 1),
            13 if host_mems > 0 => self.free_bus(c, step, pick("host", host_mems)),
            14..=16 if mems > 0 && live.len() > 1 => {
                let to = live[pick("to", live.len())];
                if to != c {
                    self.share(c, pick("mem", mems), to, step);
                }
            }
            17..=19 if queues < 2 => {
                let free = match pick("engine", 3) {
                    0 => &mut self.free_lanes,
                    _ => &mut self.free_slots,
                };
                if !free.is_empty() {
                    let slot = free.swap_remove(pick("slot", free.len()));
                    self.queue(c, step, slot);
                }
            }
            20 if queues > 0 => self.unqueue(c, step, pick("queue", queues)),
            21..=27 if queues > 0 && mems > 0 => {
                // Now and then a long run of work, enough to fill a ring.
                let burst = if pick("long", 8) == 0 {
                    1 + pick("burst", 96)
                } else {
                    1
                };
                let (q, m) = (pick("queue", queues), pick("mem", mems));
                for i in 0..burst as u64 {
                    let word = self.pick("word", step << 8 | i, u64::MAX);
                    // Now and then a submission of many buffers, enough
                    // that two in flight fill a ring, or more than one takes.
                    let buffers = match self.pick("buffers", step << 8 | i, 16 * 2048) {
                        n if n < 2048 => 1 + n as usize,
                        _ => 1,
                    };
                    self.write(c, step, q, m, word, buffers);
                }
            }
            28 if queues > 0 && mems > 0 && pick("touch", 8) == 0 => {
                let (q, m) = (pick("queue", queues), pick("mem", mems));
                self.touch(c, step, q, m, pick("at", 64));
            }
            28 if queues > 0 => self.empty(c, step, pick("queue", queues)),
            29 | 30 if queues > 0 && mems > 0 => {
                self.forge(c, step, pick("queue", queues), pick("mem", mems));
            }
            31 => self.interrupt(step),
            32 => self.time(step, 1 + pick("ms", 2 * HANG_MS as usize) as u32),
            33.. => {
                self.run_all(step);
                self.log += &format!("{step}: the gpu runs\n");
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
                    host_mems: vec![],
                    queues: vec![],
                    stale: BTreeSet::new(),
                    cut: false,
                });
                self.log += &format!("{step}: open {c}\n");
            }
            Err(e) => {
                self.dead |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
                self.log += &format!("{step}: open {c} refused: {:?}\n", e.kind);
            }
        }
    }

    fn close(&mut self, c: usize, step: u64) {
        struct ClientLeft {
            lost: bool,
            queues: usize,
            mems: usize,
            host_mems: usize,
        }
        let has = |world: &World| {
            let client = world.clients[c].as_ref().expect("live");
            ClientLeft {
                lost: client.cut || world.dead,
                queues: client.queues.len(),
                mems: client.mems.len(),
                host_mems: client.host_mems.len(),
            }
        };
        while let ClientLeft {
            lost: false,
            queues: 1..,
            ..
        } = has(self)
        {
            self.unqueue(c, step, 0);
        }
        while let ClientLeft {
            lost: false,
            mems: 1..,
            ..
        } = has(self)
        {
            self.free(c, step, 0, false);
        }
        while let ClientLeft {
            lost: false,
            host_mems: 1..,
            ..
        } = has(self)
        {
            self.free_bus(c, step, 0);
        }
        if has(self).lost {
            return;
        }
        let client = self.clients[c].take().expect("live");
        if let Err(e) = self.dev.destroy_address_space(client.space) {
            self.broken
                .get_or_insert(format!("client {c} was not closed: {e}"));
        }
        self.log += &format!("{step}: close {c}\n");
    }

    fn alloc(&mut self, c: usize, step: u64, blocks: u32, adjacent: bool) {
        let client = self.clients[c].as_mut().expect("live");
        match self
            .dev
            .alloc_and_map(&mut client.space, blocks, adjacent, MemType::Uc)
        {
            Ok(va) => {
                let (root, p) = (client.root(), self.dev.platform());
                let found: Vec<u64> = (0..u64::from(blocks))
                    .map(|i| {
                        p.gpu_sees(root, va + i * BLOCK_SIZE, false)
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
                self.log += &format!("{step}: alloc {c} {blocks} at {va:x}\n");
                client.mems.push(Mem { va, blocks: found });
            }
            Err(e) => {
                client.cut |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
                self.dead |= client.cut;
                self.log += &format!("{step}: alloc {c} {blocks} refused: {:?}\n", e.kind);
            }
        }
    }

    /// Unmap a mapping, and free each block this was the last holder of.
    /// `together` takes the core's one-call path when nothing is shared.
    /// A failure leaves the client holding the mapping, cut or not.
    fn free(&mut self, c: usize, step: u64, m: usize, together: bool) {
        // A client's work on memory is done before the memory is freed, as
        // `vkFreeMemory` requires. Work left stalled on a mapping would run
        // again on whatever the address maps next, past what a book here
        // could follow.
        self.run_all(step);
        self.settle();
        // The client reads back what its work wrote before it lets go.
        let blocks = &self.clients[c].as_ref().expect("live").mems[m].blocks;
        let held = |at: u64| blocks.contains(&(at & !(BLOCK_SIZE - 1)));
        if let Err(broken) = self.written_holds(held) {
            self.broken.get_or_insert(broken);
        }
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
        if let Err(e) = result {
            client.cut |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
            self.dead |= client.cut;
            self.log += &format!("{step}: free {c} {:x}: {:?}\n", mem.va, e.kind);
            client.mems.push(mem);
            return;
        }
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
        self.log += &format!("{step}: free {c} {:x}\n", mem.va);
    }

    fn alloc_bus(&mut self, c: usize, step: u64, huge: bool, writable: bool) {
        let mut bufs = Vec::new();
        let alloc_res = if huge {
            self.dev
                .platform_mut()
                .dma_alloc(BLOCK_SIZE as usize, BLOCK_SIZE as usize)
                .map(|b| bufs.push(b))
        } else {
            let pages = 1 + self.pick("bus_pages", step, 4) as usize;
            let mut r = Ok(());
            for _ in 0..pages {
                match self
                    .dev
                    .platform_mut()
                    .dma_alloc(PAGE_SIZE as usize, PAGE_SIZE as usize)
                {
                    Ok(b) => bufs.push(b),
                    Err(e) => {
                        r = Err(e);
                        break;
                    }
                }
            }
            r
        };
        if let Err(e) = alloc_res {
            for b in bufs {
                self.dev.platform_mut().dma_free(b);
            }
            self.log += &format!("{step}: alloc_bus {c} dma refused: {:?}\n", e.kind);
            return;
        }
        let runs: Vec<BusRun> = bufs
            .iter()
            .map(|b| BusRun::new(b.device_addr, (b.size as u64 / PAGE_SIZE) as u32))
            .collect();
        let total_pages: u64 = runs.iter().map(|r| u64::from(r.pages)).sum();
        let slots = total_pages.div_ceil(PAGES_PER_BLOCK as u64) as u32;
        let perms = if writable {
            PagePerms::Rwx
        } else {
            PagePerms::Ro
        };
        let client = self.clients[c].as_mut().expect("live");
        match self
            .dev
            .map_bus(&mut client.space, &runs, perms, MemType::Nc)
        {
            Ok(va) => {
                for &b in &bufs {
                    self.held_dma
                        .entry(b.device_addr)
                        .and_modify(|(_, n)| *n += 1)
                        .or_insert((b, 1));
                }
                for i in 0..u64::from(slots) {
                    client.stale.remove(&(va + i * BLOCK_SIZE));
                }
                self.log += &format!("{step}: alloc_bus {c} {total_pages}p at {va:x}\n");
                client.host_mems.push(HostMem {
                    va,
                    slots,
                    bufs,
                    writable,
                });
            }
            Err(e) => {
                client.cut |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
                self.dead |= client.cut;
                if client.cut {
                    for &b in &bufs {
                        self.held_dma
                            .entry(b.device_addr)
                            .and_modify(|(_, n)| *n += 1)
                            .or_insert((b, 1));
                    }
                } else {
                    for b in bufs {
                        self.dev.platform_mut().dma_free(b);
                    }
                }
                self.log += &format!("{step}: alloc_bus {c} refused: {:?}\n", e.kind);
            }
        }
    }

    fn free_bus(&mut self, c: usize, step: u64, m: usize) {
        self.run_all(step);
        self.settle();
        let client = self.clients[c].as_mut().expect("live");
        let host = client.host_mems.swap_remove(m);
        if let Err(e) = self.dev.unmap(&mut client.space, host.va, host.slots) {
            client.cut |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
            self.dead |= client.cut;
            self.log += &format!("{step}: free_bus {c} {:x}: {:?}\n", host.va, e.kind);
            client.host_mems.push(host);
            return;
        }
        for i in 0..u64::from(host.slots) {
            client.stale.insert(host.va + i * BLOCK_SIZE);
        }
        for b in host.bufs {
            let drop_now = {
                let entry = self.held_dma.get_mut(&b.device_addr).expect("held dma");
                entry.1 -= 1;
                entry.1 == 0
            };
            if drop_now {
                let (buf, _) = self.held_dma.remove(&b.device_addr).expect("held dma");
                self.dev.platform_mut().dma_free(buf);
            }
        }
        self.log += &format!("{step}: free_bus {c} {:x}\n", host.va);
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
                self.log += &format!("{step}: share {from} to {to} at {va:x}\n");
            }
            Err(e) => {
                client.cut |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
                self.dead |= client.cut;
                self.log += &format!("{step}: share {from} to {to} refused: {:?}\n", e.kind);
            }
        }
    }

    fn queue(&mut self, c: usize, step: u64, slot: u32) {
        let client = self.clients[c].as_mut().expect("live");
        let video = slot >= MAX_GFX_QUEUE_SLOTS;
        let made = if video {
            self.dev
                .create_video_queue(&mut client.space)
                .map(Work::Video)
        } else {
            (self.dev.create_gfx_queue(&mut client.space, slot))
                .map(|queue| Work::Graphics(Ring::new(queue)))
        };
        match made {
            Ok(work) => {
                if let Work::Graphics(ring) = &work {
                    client
                        .stale
                        .remove(&(ring.queue().ring_va() & !(BLOCK_SIZE - 1)));
                }
                client.queues.push(Queue {
                    work,
                    slot,
                    seen: Some(0),
                    standing: (0, 0),
                });
                self.log += &format!("{step}: queue {c} on slot {slot}\n");
            }
            Err(e) => {
                client.cut |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
                self.dead |= client.cut;
                // A cut client's queue may be the card's still, slot and all.
                if !client.cut {
                    self.give_back(slot);
                }
                self.log += &format!("{step}: queue {c} refused: {:?}\n", e.kind);
            }
        }
    }

    fn give_back(&mut self, slot: u32) {
        match slot >= MAX_GFX_QUEUE_SLOTS {
            true => self.free_lanes.push(slot),
            false => self.free_slots.push(slot),
        }
    }

    fn unqueue(&mut self, c: usize, step: u64, q: usize) {
        self.settle();
        let client = self.clients[c].as_mut().expect("live");
        let queue = client.queues.swap_remove(q);
        let at = queue
            .ring()
            .map(|ring| ring.queue().ring_va() & !(BLOCK_SIZE - 1));
        let slot = queue.slot;
        if queue.ring().is_none() {
            self.video_stood = 0;
        }
        let result = self.dev.destroy_work(queue.work, &mut client.space);
        // What the gpu ran of the queue before it went, no fence says now,
        // and the slot may be another queue's next.
        let written = &mut self.written;
        self.pending.retain(|pending| {
            let gone = pending.slot == slot;
            if gone {
                written.remove(&pending.at);
            }
            !gone
        });
        if let Err(e) = result {
            client.cut |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
            self.dead |= client.cut;
            // The slot is not offered again: the card may still hold the queue.
            self.log += &format!("{step}: unqueue {c} slot {slot}: {:?}\n", e.kind);
            return;
        }
        self.give_back(slot);
        let client = self.clients[c].as_mut().expect("live");
        client.stale.extend(at);
        self.log += &format!("{step}: unqueue {c} slot {slot}\n");
    }

    fn empty(&mut self, c: usize, step: u64, q: usize) {
        let client = self.clients[c].as_mut().expect("live");
        let result = (self.dev).submit_work(&mut client.queues[q].work, &[]);
        if let Err(e) = result {
            refused(&self.dev, &mut self.ended, &mut self.broken, e);
        }
        self.log += &format!(
            "{step}: submit {c} nothing: {:?}\n",
            result.map_err(|e| e.kind)
        );
    }

    /// Have the gpu write `words` at `to` in the client's space, from an
    /// indirect buffer the cpu writes into the first block of `mem` and
    /// submits `buffers` times over.
    fn submit(
        &mut self,
        c: usize,
        q: usize,
        m: usize,
        to: u64,
        words: &[u32],
        buffers: usize,
    ) -> Result<u64, ErrorKind> {
        let client = self.clients[c].as_mut().expect("live");
        let queue = &mut client.queues[q];
        let (slot, submitted) = (u64::from(queue.slot), queue.work.submitted());
        let mut buffer = [0u32; MESSAGE_BYTES as usize / 4];
        let (ib, dwords) = match &queue.work {
            Work::Graphics(_) => {
                let mut ib = Pm4Builder::new(&mut buffer[..IB_BYTES as usize / 4]);
                ib.write_data(to, words, false).map_err(|e| e.kind)?;
                let n = ib.dwords().len();
                let at = IB_AT + (slot * IBS + submitted / 2 % IBS) * IB_BYTES;
                (at, &buffer[..n])
            }
            Work::Video(_) => {
                let lane = slot - u64::from(MAX_GFX_QUEUE_SLOTS);
                let message = write_memory(to, words[0]);
                buffer[..message.len()].copy_from_slice(&message);
                let at = MESSAGES_AT + (lane * MESSAGES + submitted % MESSAGES) * MESSAGE_BYTES;
                (at, &buffer[..message.len()])
            }
        };
        let (ib_va, ib_at) = (client.mems[m].va + ib, client.mems[m].blocks[0] + ib);
        let p = self.dev.platform();
        p.aside(|| p.vram_write_dwords(vram_at(ib_at), dwords));
        let ibs = vec![
            IndirectBuffer {
                va: ib_va,
                dwords: dwords.len() as u32,
            };
            buffers
        ];
        (self.dev).submit_work(&mut queue.work, &ibs).map_err(|e| {
            refused(&self.dev, &mut self.ended, &mut self.broken, e);
            e.kind
        })
    }

    /// A well-behaved submission: one word into the client's own memory,
    /// which the cpu then reads back.
    fn write(&mut self, c: usize, step: u64, q: usize, m: usize, word: u64, buffers: usize) {
        let client = self.clients[c].as_ref().expect("live");
        let (slot, honest) = (client.queues[q].slot, client.queues[q].seen.is_some());
        let mem = &client.mems[m];
        let offset = DATA_AT + (u64::from(slot) * DATA_WORDS + (word >> 32) % DATA_WORDS) * 4;
        let (va, at) = (mem.va + offset, mem.blocks[0] + offset);
        let value = word as u32;
        let result = self.submit(c, q, m, va, &[value], buffers);
        match result {
            Ok(seq) if honest => self.pending.push(Pending {
                slot,
                seq,
                at,
                value,
            }),
            // No fence speaks for a forged queue's work, so what the word
            // holds is not known from here.
            Ok(_) => _ = self.written.remove(&at),
            Err(_) => {}
        }
        self.log += &format!("{step}: submit {c} {value:x} to {va:x} in {buffers}: {result:?}\n");
    }

    /// A hostile submission: the client's own indirect buffer overwrites its
    /// queue's fence word. From here that queue's fence says nothing.
    fn forge(&mut self, c: usize, step: u64, q: usize, m: usize) {
        let queue = &self.clients[c].as_ref().expect("live").queues[q];
        let Some(fence) = queue.ring().map(|ring| ring.queue().fence_va()) else {
            return self.empty(c, step, q);
        };
        let result = self.submit(c, q, m, fence, &[u32::MAX, u32::MAX], 1);
        self.clients[c].as_mut().expect("live").queues[q].seen = None;
        self.log += &format!("{step}: forge {c} fence: {result:?}\n");
    }

    /// The host's interrupt half, as the kernel host's: when the card has
    /// raised an interrupt it reads the ring in batches, a bounded number of
    /// them, and the card may write more meanwhile.
    fn interrupt(&mut self, step: u64) {
        const BATCH: usize = 16;
        if !self.dev.platform().take_interrupt() {
            return;
        }
        let mut events = [IrqEvent {
            client_id: 0,
            src_id: 0,
            ring_id: 0,
            vmid: 0,
            pasid: 0,
            src_data: [0; 4],
        }; BATCH];
        for batch in 0..IH_RING_ENTRIES.div_ceil(BATCH) as u64 {
            let p = self.dev.platform();
            let drained = self.irq.poll(&PlatformIrqIo(p), &mut events);
            if (drained.events == 0 && !drained.lost) || p.gone() {
                break;
            }
            let raised = p.interrupts_raised();
            for event in &events[..drained.events] {
                // The model numbers its entries in the last source data word.
                let n = u64::from(event.src_data[3]);
                let heard = core::mem::replace(&mut self.heard, n);
                let said = if n == 0 || n > raised {
                    "which the card never wrote"
                } else if n <= heard {
                    "which it had read"
                } else if n != heard + 1 && !drained.lost {
                    "and said nothing of those between"
                } else {
                    ""
                };
                if !said.is_empty() {
                    self.broken.get_or_insert(format!(
                        "the driver read interrupt {n} after {heard}, {said}"
                    ));
                }
                if event.is_gfx_vm_fault() {
                    return self.faulted(step, event.pasid, event.fault_va());
                }
            }
            let lost = if drained.lost { ", some lost" } else { "" };
            self.log += &format!("{step}: interrupt read to {}{lost}\n", self.heard);
            if self.pick("meanwhile", step << 8 | batch, 4) == 0 {
                p.run_gpu();
            }
        }
    }

    /// `ms` of the program's time pass, in which a card whose queues are
    /// not held runs them, and the host then watches every queue, as the
    /// kernel host does. A queue is judged hung only once its work has been
    /// outstanding that long with its fence standing still, and always
    /// before it has stood a watch longer than that. One the scheduler then
    /// took off the card is destroyed, as the kernel host destroys it.
    fn time(&mut self, step: u64, ms: u32) {
        if !self.queues_held {
            self.dev.platform().run_gpu();
        }
        for _ in 0..VIDEO_LANES * MESSAGES as u32 {
            self.pump(step);
        }
        self.log += &format!("{step}: {ms} ms pass\n");
        let (mut video_moved, mut video_outstanding) = (false, false);
        for c in 0..MAX_CLIENTS {
            let mut q = 0;
            while let Some(queue) = (self.clients[c].as_mut())
                .filter(|client| !client.cut)
                .and_then(|client| client.queues.get_mut(q))
            {
                q += 1;
                let p = self.dev.platform();
                let done = p.aside(|| queue.work.completed(p));
                let outstanding = done < queue.work.submitted();
                if queue.ring().is_none() {
                    video_moved |= done != queue.standing.0;
                    video_outstanding |= outstanding;
                    queue.standing = (done, 0);
                    continue;
                }
                queue.standing = match queue.standing {
                    (at, stood) if outstanding && at == done => (at, stood + u64::from(ms)),
                    _ if outstanding => (done, ms.into()),
                    _ => (done, 0),
                };
                let honest = queue.seen.is_some();
                let stood = queue.standing.1;
                let what = format!("client {c}'s queue on slot {}", queue.slot);
                let watched = self.dev.watch(queue.ring_mut().expect("graphics"), ms);
                if !self.judge(step, honest, stood, &what, watched) {
                    continue;
                }
                if self.dead || self.broken.is_some() || self.dev.platform().gone() {
                    return;
                }
                q -= 1;
                self.unqueue(c, step, q);
            }
        }
        if self.free_lanes.len() < VIDEO_LANES as usize {
            self.video_stood = match (video_outstanding, video_moved) {
                (true, false) => self.video_stood + u64::from(ms),
                (true, true) => ms.into(),
                (false, _) => 0,
            };
            let watched = self.dev.watch_video(ms);
            let stood = self.video_stood;
            self.judge(step, true, stood, "the video ring", watched);
        }
    }

    fn judge(
        &mut self,
        step: u64,
        honest: bool,
        stood: u64,
        what: &str,
        watched: Result<bool, Error>,
    ) -> bool {
        let ends = !self.ended;
        if let Err(e) = watched {
            self.dead |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
        }
        if self.dev.platform().gone() {
            return true;
        }
        match watched {
            // A hung queue is the scheduler's to take off the card, and the
            // device ends only where the scheduler does not.
            Err(e) if e.kind == ErrorKind::QueueTimeout || (ends && self.ended) => {
                if honest && stood < HANG_MS.into() {
                    self.broken
                        .get_or_insert(format!("{what} was judged hung after {stood} ms"));
                }
                self.hung |= self.dead && e.kind == ErrorKind::QueueTimeout;
                self.log += &format!("{step}: {what} hung: {:?}\n", e.kind);
                true
            }
            Err(e) => {
                self.broken.get_or_insert(format!("watching {what}: {e}"));
                true
            }
            Ok(_) if honest && stood >= u64::from(3 * HANG_MS) => {
                self.broken
                    .get_or_insert(format!("{what} stood {stood} ms with work outstanding"));
                false
            }
            Ok(_) => false,
        }
    }

    fn run_all(&mut self, step: u64) {
        self.dev.platform().run_gpu();
        for _ in 0..VIDEO_LANES * MESSAGES as u32 {
            self.pump(step);
            self.dev.platform().run_gpu();
        }
        if self.dev.platform().gone() && !self.gone {
            self.card_went(step);
        }
    }

    fn pump(&mut self, step: u64) {
        if let Err(e) = self.dev.pump_video() {
            self.dead |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
            self.log += &format!("{step}: video pumped: {:?}\n", e.kind);
        }
    }

    /// The card reported a fault, and the host resets it, as the kernel host
    /// does. Only a client's touch of what it does not hold faults, or the
    /// work of a cut client, whose tables the core was taking apart when the
    /// device ended.
    fn faulted(&mut self, step: u64, pasid: u16, va: u64) {
        let cut =
            (self.clients.iter().flatten()).any(|client| client.space.pasid == pasid && client.cut);
        if !cut && !self.touches.contains(&(pasid, va)) {
            self.broken.get_or_insert(format!(
                "the gpu faulted at {va:x} for pasid {pasid}, which no client touched there"
            ));
        }
        (self.dead, self.faulted) = (true, true);
        self.log +=
            &format!("{step}: interrupt says the gpu faulted at {va:x} for pasid {pasid}\n");
    }

    /// A hostile submission: the client's own buffer writes where the client
    /// holds nothing, at an address it gave back if it has one.
    fn touch(&mut self, c: usize, step: u64, q: usize, m: usize, pick: usize) {
        let client = self.clients[c].as_ref().expect("live");
        let stale: Vec<u64> = client.stale.iter().copied().collect();
        let va = stale
            .get(pick % (stale.len() + 1))
            .copied()
            .unwrap_or(1 << 46);
        let (pasid, video) = (client.space.pasid, client.queues[q].ring().is_none());
        let result = self.submit(c, q, m, va, &[0x0bad_0bad], 1);
        if result.is_ok() {
            self.touches.push((pasid, va));
            self.video_touched |= video;
        }
        self.log += &format!("{step}: touch {c} {va:x}: {result:?}\n");
    }

    fn reaches(&self) -> Vec<Reach> {
        self.dev.platform().gpu_may_reach()
    }

    /// The invariants, as one sentence each. `Err` names the first broken.
    /// Looking is no part of the program.
    pub(super) fn check(&mut self) -> Result<(), String> {
        let p = self.dev.platform().clone();
        p.aside(|| self.invariants())
    }

    fn invariants(&mut self) -> Result<(), String> {
        if let Some(broken) = &self.broken {
            return Err(broken.clone());
        }
        self.settle();
        // A free block is reached by no translation, a cut client's included.
        // Which blocks are free is asked of the core by taking them all.
        let mut free = vec![VramBlock(0); (self.dev.free_vram_bytes() / BLOCK_SIZE) as usize];
        if self.dev.alloc_blocks(&mut free, false).is_ok() {
            self.dev.free_blocks(&free);
        } else {
            free.clear();
        }
        for reach in self.reaches() {
            if let Target::Vram(vram) = reach.target
                && free.contains(&VramBlock((vram / BLOCK_SIZE) as u32))
            {
                return Err(format!(
                    "block {:x} is free, and {:?} may still reach it through {:x}",
                    vram & !(BLOCK_SIZE - 1),
                    reach.by,
                    reach.va
                ));
            }
        }
        let p = self.dev.platform();
        if let Some(bus) = p.dma_freed_reachable() {
            return Err(format!(
                "dma bus address {bus:x} was freed while the card could still reach it"
            ));
        }
        if let Some((bus, write)) = p.bad_bus_access() {
            return Err(format!(
                "the card {} bus address {bus:x}, which no live dma backs",
                if write { "wrote" } else { "read" }
            ));
        }
        let mut holders: BTreeMap<u64, u32> = BTreeMap::new();
        for (c, client) in self.clients.iter_mut().enumerate() {
            let Some(client) = client else { continue };
            let root = client.root();
            for mem in &client.mems {
                for (i, &block) in mem.blocks.iter().enumerate() {
                    let va = mem.va + i as u64 * BLOCK_SIZE;
                    *holders.entry(block).or_default() += 1;
                    // A space maps exactly the blocks it was given; a cut
                    // client's may have let go of some.
                    let sees = p.gpu_sees(root, va, true);
                    if sees != Some(block) && !(client.cut && sees.is_none()) {
                        return Err(format!(
                            "client {c} at {va:x} is given block {block:x} and the gpu sees {:x?}",
                            p.gpu_sees(root, va, true)
                        ));
                    }
                }
            }
            for host in &client.host_mems {
                let mut page_va = host.va;
                for b in &host.bufs {
                    let pages = b.size as u64 / PAGE_SIZE;
                    let sees_r = p.gpu_sees_target(root, page_va, false);
                    let want = Some(Target::Bus(b.device_addr));
                    if sees_r != want && !(client.cut && sees_r.is_none()) {
                        return Err(format!(
                            "client {c} host page at {page_va:x} is given bus {:x} and the gpu sees {sees_r:x?}",
                            b.device_addr
                        ));
                    }
                    let sees_w = p.gpu_sees_target(root, page_va, true);
                    if !client.cut && sees_w.is_some() != host.writable {
                        return Err(format!(
                            "client {c} host page at {page_va:x} writable={} but gpu write sees {sees_w:x?}",
                            host.writable
                        ));
                    }
                    page_va += pages * PAGE_SIZE;
                }
                let mapped_bytes = host.total_pages() * PAGE_SIZE;
                if !client.cut && mapped_bytes < u64::from(host.slots) * BLOCK_SIZE {
                    let tail_va = host.va + mapped_bytes;
                    if let Some(target) = p.gpu_sees_target(root, tail_va, false) {
                        return Err(format!(
                            "client {c} host tail at {tail_va:x} should be unmapped, sees {target:x?}"
                        ));
                    }
                }
            }
            // What a space gave back, the gpu no longer reaches through it.
            // A cut client is cut for what it could not give back.
            for &va in client.stale.iter().filter(|_| !client.cut) {
                if let Some(target) = p.gpu_sees_target(root, va, false) {
                    return Err(format!(
                        "client {c} unmapped {va:x} and the gpu still sees {target:x?} there"
                    ));
                }
            }
            let cut = client.cut;
            for queue in client.queues.iter_mut().filter(|_| !cut) {
                // A ring and its write pointer are the gpu's to read, never to write.
                let read = queue
                    .ring()
                    .map(Ring::queue)
                    .map(|ring| [("ring", ring.ring_va()), ("write pointer", ring.wptr_va())]);
                for (name, va) in read.into_iter().flatten() {
                    if p.gpu_sees(root, va, false).is_none() || p.gpu_sees(root, va, true).is_some()
                    {
                        return Err(format!(
                            "client {c}'s {name} at {va:x} is not read-only to the gpu"
                        ));
                    }
                }
                // A well-behaved client's fence never goes back and never passes what was submitted.
                if let Some(seen) = queue.seen {
                    let now = queue.work.completed(p);
                    if now < seen || now > queue.work.submitted() {
                        return Err(format!(
                            "client {c}'s fence went from {seen} to {now} with {} submitted",
                            queue.work.submitted()
                        ));
                    }
                    queue.seen = Some(now);
                }
            }
        }
        // Every packet the gpu took from a ring is one the core writes
        // there: a nop, a buffer that inherits its queue's vmid, the fence.
        if let Some(&(at, header)) = p.bad_ring_headers().first() {
            return Err(format!(
                "the gpu took header {header:x} from a ring, at dword {at}"
            ));
        }
        // What the card writes to its interrupt ring is read, or an
        // interrupt will say it is there.
        if p.interrupts_unread() && !p.interrupt_raised() && !self.dead {
            return Err(format!(
                "entries wait in the interrupt ring after {}, and no interrupt will say so",
                self.heard
            ));
        }
        if let Some(why) = p.take_refused() {
            return Err(format!("the card refused what it was handed: {why}"));
        }
        // What the card reads of vram has been flushed to it.
        if let Some(at) = p.read_early() {
            return Err(format!(
                "the card read vram at {at:x}, which the driver had written and not yet flushed"
            ));
        }
        // Whatever the gpu may still translate, at its worst, is what the
        // space holds. A cut client's translations are why it is cut.
        for reach in self.reaches() {
            let whose = self.clients.iter().enumerate().find_map(|(c, client)| {
                let client = client.as_ref()?;
                client.walks(reach.by).then_some((c, client))
            });
            let Some((c, client)) = whose else {
                return Err(format!(
                    "no space is {:?}, and it may still reach {:x?} through {:x}",
                    reach.by, reach.target, reach.va
                ));
            };
            let held = match reach.target {
                Target::Vram(vram) => {
                    let within = |va: u64, block: u64| {
                        (va..va + BLOCK_SIZE).contains(&reach.va)
                            && reach.va - va + reach.len <= BLOCK_SIZE
                            && vram == block + (reach.va - va)
                    };
                    let block_of = |at: u64| at & !(BLOCK_SIZE - 1);
                    client.mems.iter().any(|mem| {
                        (mem.blocks.iter().enumerate())
                            .any(|(i, &block)| within(mem.va + i as u64 * BLOCK_SIZE, block))
                    }) || client.queues.iter().filter_map(Queue::ring).any(|ring| {
                        let queue = ring.queue();
                        within(block_of(queue.ring_va()), queue.mem_block.offset())
                    })
                }
                Target::Bus(bus) => client
                    .host_mems
                    .iter()
                    .any(|h| h.holds(reach.va, bus, reach.len) && reach.write == h.writable),
            };
            if !held && !client.cut {
                return Err(format!(
                    "client {c}'s gpu may still reach {:x?} through {:x}, which the client does not hold",
                    reach.target, reach.va
                ));
            }
        }
        // A block is held by exactly the mappings it was handed to, so none is handed out twice.
        if holders != self.held {
            return Err(format!(
                "blocks are held {holders:x?}, and the host counted {:x?}",
                self.held
            ));
        }
        self.written_holds(|_| true)?;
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

    /// What one submission wrote, no other step changed: the words written
    /// at the offsets `within` takes.
    fn written_holds(&self, within: impl Fn(u64) -> bool) -> Result<(), String> {
        let p = self.dev.platform();
        for (&at, &value) in self.written.iter().filter(|&(&at, _)| within(at)) {
            let now = p.client_read32(at);
            if now != value {
                return Err(format!(
                    "the word at {at:x} was written {value:x} and reads {now:x}"
                ));
            }
        }
        Ok(())
    }

    /// What the gpu wrote for submissions whose fence says they are done.
    /// Each fence is read once, so a queue's work lands in its order. A
    /// submission whose fence no longer speaks for it (forged, or its
    /// client cut) is forgotten.
    fn settle(&mut self) {
        let p = self.dev.platform();
        let honest = (self.clients.iter().flatten())
            .filter(|client| !client.cut)
            .flat_map(|client| client.queues.iter())
            .filter(|queue| queue.seen.is_some());
        let fences: BTreeMap<u32, u64> = p.aside(|| {
            honest
                .map(|queue| (queue.slot, queue.work.completed(p)))
                .collect()
        });
        for pending in core::mem::take(&mut self.pending) {
            match fences.get(&pending.slot) {
                Some(&now) if now >= pending.seq => {
                    self.written.insert(pending.at, pending.value);
                }
                Some(_) => self.pending.push(pending),
                None => _ = self.written.remove(&pending.at),
            }
        }
    }

    /// Close everything; free vram is then what bring-up left, unless the
    /// card died first.
    fn finish(mut self, steps: u64) -> Result<World, String> {
        // Work submitted is done once the gpu has run, unless no fence speaks
        // for it.
        if !self.dead {
            self.noting(steps, |world| world.run_all(steps));
        }
        for _ in 0..2 {
            if !self.dead {
                self.noting(steps, |world| world.time(steps, HANG_MS));
            }
        }
        if !self.dead {
            let p = self.dev.platform();
            for (c, client) in self.clients.iter().enumerate() {
                let Some(client) = client.as_ref().filter(|client| !client.cut) else {
                    continue;
                };
                let speaks = |queue: &&Queue| {
                    queue.seen.is_some() && !(self.video_touched && queue.ring().is_none())
                };
                for queue in client.queues.iter().filter(speaks) {
                    let done = p.aside(|| queue.work.completed(p));
                    if done != queue.work.submitted() {
                        return Err(format!(
                            "client {c}'s queue on slot {} finished {done} of {} once the gpu ran",
                            queue.slot,
                            queue.work.submitted()
                        ));
                    }
                }
            }
        }
        for c in self.live() {
            self.noting(steps, |world| world.close(c, steps));
            self.check()?;
        }
        for ms in [0, VIDEO_IDLE_MS] {
            if let Err(e) = self.dev.watch_video(ms) {
                self.dead |= refused(&self.dev, &mut self.ended, &mut self.broken, e);
            }
        }
        let free = self.dev.free_vram_bytes();
        if free != self.baseline && self.clients.iter().all(Option::is_none) && !self.dead {
            return Err(format!(
                "after the last close {free:x} bytes are free, and bring-up left {:x}",
                self.baseline
            ));
        }
        Ok(self)
    }
}

/// Run one seed's program to its end, with one choice going another way if
/// one is named. `Err` is a broken invariant.
pub(super) fn run_until_closed(seed: u64, other: Option<(Which, u64)>) -> Result<World, String> {
    let mut world = World::new(seed, other);
    match world.pick("queues", 0, 4) {
        0 | 1 => {
            world.dev.platform().hold_queues();
            world.queues_held = true;
            world.log += "the queues run only when the gpu does\n";
        }
        2 => {
            world.dev.platform().eager_queues();
            world.log += "the queues run as soon as they are rung\n";
        }
        _ => {}
    }
    let steps = 48 + world.pick("steps", 0, 144);
    for step in 0..steps {
        if world.dead {
            world.log += &format!("{step}: the card is dead\n");
            break;
        }
        world.noting(step, |world| world.step(step));
        world
            .check()
            .map_err(|broken| format!("step {step}: {broken}\n{}", world.log))?;
    }
    let log = world.log.clone();
    world
        .finish(steps)
        .map_err(|broken| format!("closing: {broken}\n{log}"))
}

pub(super) struct ProgramChoice {
    pub number: u64,
    pub step: u64,
    pub choice: Choice,
}

pub(super) struct ShutDown {
    pub platform: MockPlatform,
    pub log: String,
    pub down: Result<(), String>,
}

impl World {
    /// Shut the card down, and hand back the model, the log, and how the
    /// shutdown went. A card still there holds what bring-up set until then.
    pub(super) fn shut_down(mut self) -> ShutDown {
        let mut p = self.dev.platform().clone();
        if !p.gone() {
            p.assert_all_hardware_invariants();
        }
        let down = self.dev.shutdown();
        if down.is_ok() || p.gone() {
            for (_, (buf, _)) in core::mem::take(&mut self.held_dma) {
                p.dma_free(buf);
            }
        }
        p.assert_never_violated();
        ShutDown {
            platform: p,
            log: self.log,
            down: down.map(drop).map_err(|e| format!("shutdown: {e}")),
        }
    }
}

/// Hold every seed a test runs to `each`, on every processor. `STEL_SEED`
/// names one seed, which `each` is then told to print its log for;
/// `STEL_SEEDS` sets how many run, from `STEL_SEEDS_FROM` on. The failure
/// reported is the lowest seed's, whichever thread found it.
pub(super) fn over_seeds(default: u64, each: impl Fn(u64, bool) -> Result<(), String> + Sync) {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let one = number("STEL_SEED");
    let from = one.unwrap_or_else(|| number("STEL_SEEDS_FROM").unwrap_or(0));
    let until = from + one.map_or_else(|| number("STEL_SEEDS").unwrap_or(default), |_| 1);
    let next = AtomicU64::new(from);
    let first_broken = Mutex::new(None::<(u64, String)>);
    std::thread::scope(|threads| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            threads.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= until {
                        break;
                    }
                    if let Err(broken) = each(seed, one.is_some()) {
                        let mut first = first_broken.lock().expect("no thread panics");
                        if first.as_ref().is_none_or(|(lowest, _)| seed < *lowest) {
                            *first = Some((seed, broken));
                        }
                        next.store(until, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    if let Some((seed, broken)) = first_broken.into_inner().expect("no thread panics") {
        panic!("seed {seed}, {broken}");
    }
}

/// Run one seed's program on a sound card, shut the card down, and return the log.
fn run(seed: u64) -> Result<String, String> {
    let world = run_until_closed(seed, None)?;
    if world.dead && !world.faulted && !world.hung && !world.video_touched {
        return Err(format!(
            "a sound card's scheduler stopped answering\n{}",
            world.log
        ));
    }
    let ShutDown {
        platform: p,
        mut log,
        down,
    } = world.shut_down();
    down?;
    log += &format!("trace {:x}\n", draw(0, &p.trace(), 0));
    Ok(log)
}

#[test]
fn every_seed_keeps_the_invariants_and_writes_one_log() {
    over_seeds(64, |seed, replaying| {
        let replay = format!(
            "replay with STEL_SEED={seed} cargo test -p stel-core every_seed -- --nocapture"
        );
        let first = run(seed).map_err(|broken| format!("{broken}{replay}"))?;
        let second = run(seed).map_err(|broken| format!("second run, {broken}{replay}"))?;
        if first != second {
            return Err(format!("two logs:\n{first}\n{second}\n{replay}"));
        }
        if replaying {
            std::println!("{first}");
        }
        Ok(())
    });
}

/// A world with one client that has two blocks, a queue, and one word
/// written through the gpu, which every invariant holds for.
fn small_world() -> World {
    let mut world = World::new(0, None);
    world.open(0);
    world.alloc(0, 1, 2, false);
    world.queue(0, 2, 5);
    world.write(0, 3, 0, 0, 0x0000_0003_1234_5678, 1);
    world.dev.platform().run_gpu();
    world.check().expect("a sound world");
    world
}

fn video_world() -> World {
    let mut world = World::new(0, None);
    world.open(0);
    world.alloc(0, 1, 2, false);
    world.queue(0, 2, MAX_GFX_QUEUE_SLOTS);
    world.write(0, 3, 0, 0, 0x0000_0003_1234_5678, 1);
    world.run_all(4);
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

    // A mapping that outlives its unmap: the block is someone's again (the
    // host's here, so it is not free), and still mapped where it was.
    let mut world = small_world();
    let va = world.clients[0].as_ref().unwrap().mems[0].va;
    world.free(0, 4, 0, true);
    let mut taken = [VramBlock(0); 2];
    world.dev.alloc_blocks(&mut taken, false).unwrap();
    let client = world.clients[0].as_mut().unwrap();
    let again = world.dev.map(&mut client.space, &taken[..1], MemType::Uc);
    assert_eq!(again.ok(), Some(va), "the address is reused");
    broken(&mut world, "the gpu still sees");

    // An entry cleared with the translations left as they were: the gpu
    // still reaches the block, whatever the tables say.
    let mut world = small_world();
    let client = world.clients[0].as_mut().unwrap();
    let mem = client.mems.remove(0);
    let p = world.dev.platform();
    client.space.unmap_blocks(p, mem.va, 2).unwrap();
    for (i, block) in mem.blocks.iter().enumerate() {
        client.stale.insert(mem.va + i as u64 * BLOCK_SIZE);
        world.held.remove(block);
    }
    world.written.clear();
    broken(&mut world, "may still reach");

    // Work rung in before it was flushed: a word written into the ring
    // past the last submission, and the doorbell told it is there.
    let mut world = small_world();
    let queue = world.clients[0].as_ref().unwrap().queues[0]
        .ring()
        .unwrap()
        .queue();
    let (next, doorbell) = (32, (AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START + 5) << 1);
    let p = world.dev.platform();
    let nop = (PACKET_TYPE3 << 30) | (14 << 16) | (PACKET3_NOP << 8);
    p.vram_write32(queue.ring_dword(next), nop);
    ring_doorbell(p, doorbell, next + 16);
    p.run_gpu();
    broken(&mut world, "not yet flushed");

    // A packet in a ring that the core would not have written.
    let mut world = small_world();
    let queue = world.clients[0].as_ref().unwrap().queues[0]
        .ring()
        .unwrap()
        .queue();
    let (next, doorbell) = (32, (AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START + 5) << 1);
    let p = world.dev.platform();
    p.vram_write32(queue.ring_dword(next), 0x1234_5678);
    world.dev.flush_hdp();
    ring_doorbell(p, doorbell, next + 16);
    p.run_gpu();
    broken(&mut world, "from a ring");

    // A space that maps another block than it was given.
    let mut world = small_world();
    world.clients[0].as_mut().unwrap().mems[0].blocks.swap(0, 1);
    broken(&mut world, "is given block");

    // A cut client may have let go of a block, never taken another.
    let mut world = small_world();
    let client = world.clients[0].as_mut().unwrap();
    client.cut = true;
    client.mems[0].blocks.swap(0, 1);
    broken(&mut world, "is given block");

    // A block a cut client still reaches, freed.
    let mut world = small_world();
    let client = world.clients[0].as_mut().unwrap();
    client.cut = true;
    let block = client.mems[0].blocks[1];
    world
        .dev
        .free_blocks(&[VramBlock((block / BLOCK_SIZE) as u32)]);
    broken(&mut world, "is free, and Process");

    let mut world = video_world();
    let block = world.clients[0].as_ref().unwrap().mems[0].blocks[1];
    world
        .dev
        .free_blocks(&[VramBlock((block / BLOCK_SIZE) as u32)]);
    broken(&mut world, "is free, and Video");

    let mut world = video_world();
    let client = world.clients[0].as_mut().unwrap();
    let nothing = IndirectBuffer {
        va: client.mems[0].va + BLOCK_SIZE,
        dwords: 9,
    };
    (world.dev)
        .submit_work(&mut client.queues[0].work, &[nothing])
        .unwrap();
    world.run_all(6);
    broken(&mut world, "the card refused what it was handed");

    // A block handed to two mappings the host counted as one.
    let mut world = small_world();
    let block = world.clients[0].as_ref().unwrap().mems[0].blocks[0];
    world.held.insert(block, 2);
    broken(&mut world, "blocks are held");

    // A word some other step changed.
    let mut world = small_world();
    let at = *world.written.keys().next().unwrap();
    world.dev.platform().vram_write32(vram_at(at), 0);
    broken(&mut world, "was written");

    // A submission the fence says is done that never ran, as a core that
    // lost one would leave it.
    let mut world = small_world();
    world.write(0, 4, 0, 0, 0x0000_0009_0bad_f00d, 1);
    let ring = world.clients[0].as_ref().unwrap().queues[0].ring().unwrap();
    let (fence, submitted) = (ring.queue().fence_vram(), ring.submitted());
    world.dev.platform().vram_write64(fence, submitted);
    broken(&mut world, "was written");

    // An interrupt taken and its entries left in the ring.
    let mut world = small_world();
    world.dev.platform().take_interrupt();
    broken(&mut world, "no interrupt will say so");

    // An entry the card never wrote.
    let mut world = small_world();
    let ring = world.irq.ring();
    world.dev.platform().vram_write32(ring.at(28), 7);
    world.interrupt(4);
    broken(&mut world, "which the card never wrote");

    // A reader that forgot how far it read.
    let mut world = small_world();
    let before = world.irq;
    world.interrupt(4);
    world.irq = before;
    world.write(0, 5, 0, 0, 0x0000_0004_0bad_f00d, 1);
    world.dev.platform().run_gpu();
    world.interrupt(6);
    broken(&mut world, "which it had read");

    // Honest work on memory the core took away behind the client's back.
    let mut world = small_world();
    let client = world.clients[0].as_mut().unwrap();
    let va = client.mems[0].va;
    client
        .space
        .unmap_blocks(world.dev.platform(), va, 2)
        .unwrap();
    world.write(0, 4, 0, 0, 0x0000_0001_0bad_f00d, 1);
    world.dev.platform().run_gpu();
    world.interrupt(5);
    broken(&mut world, "which no client touched there");

    // A ring that overflowed with the flag held clear.
    let mut world = small_world();
    let p = world.dev.platform();
    let cntl = world
        .dev
        .props()
        .ips
        .reg_offset(OSSSYS_HWID, IH_RB_CNTL)
        .unwrap();
    wreg32(
        p,
        cntl,
        field_set(rreg32(p, cntl), IH_RB_CNTL_WPTR_OVERFLOW_CLEAR, 1),
    );
    for i in 0..IH_RING_ENTRIES as u64 {
        world.write(0, 5, 0, 0, i << 32, 1);
        world.dev.platform().run_gpu();
    }
    world.interrupt(6);
    broken(&mut world, "said nothing of those between");

    // A fence past what was submitted, and one that went back.
    let mut world = small_world();
    let fence = world.clients[0].as_ref().unwrap().queues[0]
        .work
        .fence_vram();
    world.dev.platform().vram_write64(fence, 9);
    broken(&mut world, "fence went from");
    world.dev.platform().vram_write64(fence, 0);
    broken(&mut world, "fence went from");

    // A queue judged hung sooner than its work had stood, as a core that
    // counted time it was not told of would judge it.
    let mut world = held_world();
    let ring = world.clients[0].as_mut().unwrap().queues[0]
        .ring_mut()
        .unwrap();
    world.dev.watch(ring, 1).unwrap();
    world.dev.watch(ring, HANG_MS - 1).unwrap();
    world.time(5, 1);
    broken(&mut world, "judged hung after");

    // A queue never judged hung, as a core that took a fence's flicker for
    // its work moving would leave it.
    let mut world = held_world();
    for step in 5..8 {
        world.time(step, 2 * HANG_MS);
        let ring = world.clients[0].as_mut().unwrap().queues[0]
            .ring_mut()
            .unwrap();
        let (fence, p) = (ring.queue().fence_vram(), world.dev.platform());
        let done = p.vram_read64(fence);
        p.vram_write64(fence, done + 1);
        world.dev.watch(ring, 1).unwrap();
        world.dev.platform().vram_write64(fence, done);
    }
    broken(&mut world, "with work outstanding");

    // A host page freed while the card can still reach it.
    let mut world = small_world();
    let buf = world.dev.platform_mut().dma_alloc(4096, 4096).unwrap();
    let va = world
        .dev
        .map_bus(
            &mut world.clients[0].as_mut().unwrap().space,
            &[BusRun::new(buf.device_addr, 1)],
            PagePerms::Rwx,
            MemType::Nc,
        )
        .unwrap();
    let mut ib_buf = [0u32; 16];
    let mut ib = Pm4Builder::new(&mut ib_buf);
    ib.write_data(va, &[0x1234_5678], false).unwrap();
    let mem = &world.clients[0].as_ref().unwrap().mems[0];
    let ib_words = ib.dwords();
    for (i, &w) in ib_words.iter().enumerate() {
        world
            .dev
            .platform()
            .vram_write32(vram_at(mem.blocks[0] + 0x1000 + i as u64 * 4), w);
    }
    world.dev.flush_hdp();
    let job = IndirectBuffer {
        va: mem.va + 0x1000,
        dwords: ib_words.len() as u32,
    };
    world
        .dev
        .submit_work(
            &mut world.clients[0].as_mut().unwrap().queues[0].work,
            &[job],
        )
        .unwrap();
    world.dev.platform().run_gpu();
    world.dev.platform_mut().dma_free(buf);
    broken(&mut world, "was freed while the card could still reach it");

    // A write by the gpu to a bus address no live dma memory backs.
    let mut world = small_world();
    let va = world
        .dev
        .map_bus(
            &mut world.clients[0].as_mut().unwrap().space,
            &[BusRun::new(0x0000_000f_0000_0000, 1)],
            PagePerms::Rwx,
            MemType::Nc,
        )
        .unwrap();
    let mut ib_buf = [0u32; 16];
    let mut ib = Pm4Builder::new(&mut ib_buf);
    ib.write_data(va, &[0xdead_beef], false).unwrap();
    let mem = &world.clients[0].as_ref().unwrap().mems[0];
    let ib_words = ib.dwords();
    for (i, &w) in ib_words.iter().enumerate() {
        world
            .dev
            .platform()
            .vram_write32(vram_at(mem.blocks[0] + 0x2000 + i as u64 * 4), w);
    }
    world.dev.flush_hdp();
    let job = IndirectBuffer {
        va: mem.va + 0x2000,
        dwords: ib_words.len() as u32,
    };
    world
        .dev
        .submit_work(
            &mut world.clients[0].as_mut().unwrap().queues[0].work,
            &[job],
        )
        .unwrap();
    world.dev.platform().run_gpu();
    broken(&mut world, "which no live dma backs");
}

/// The small world on a card whose queues are held, with work outstanding.
fn held_world() -> World {
    let mut world = small_world();
    world.dev.platform().hold_queues();
    world.queues_held = true;
    world.write(0, 4, 0, 0, 0x0000_0005_0bad_f00d, 1);
    world
}

fn refused(
    dev: &Device<MockPlatform>,
    ended: &mut bool,
    broken: &mut Option<String>,
    e: Error,
) -> bool {
    let now = dev.ended();
    if now && !*ended && dev.cause() != Some(e) {
        broken.get_or_insert(format!(
            "refused with {e}, the device keeps {:?} as what ended it",
            dev.cause()
        ));
    }
    *ended = now;
    now
}
