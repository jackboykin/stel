//! The core under seeded schedules. A seed draws a program: several clients
//! that open, allocate, share, queue, submit and close in any order, over the
//! model of the card. After every step the invariants below are checked
//! against what the model's own page walk and memory say, and a seed run
//! twice must write the same log.
//!
//! A task borrows the book only between waits. On return it records the
//! result before another task can run. Checks take the whole's turn, so
//! they never compare half an unmap with the last committed mapping.

use std::boxed::Box;
use std::cell::{Ref, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::string::String;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::vec::Vec;
use std::{format, panic, vec};

use super::card::{Card, Open, level};
use super::device::Whole;
use super::error::{Error, ErrorKind};
use super::iface::{Engine, IndirectBuffer, MAX_QUEUES};
use super::ih::v7_0::{IH_RING_ENTRIES, IrqEvent, IrqHandler, PlatformIrqIo};
use super::ih::v7_0_regs::{IH_RB_CNTL, IH_RB_CNTL_WPTR_OVERFLOW_CLEAR};
use super::ledger::Op;
use super::mem::{BLOCK_SIZE, PAGE_SIZE, PAGES_PER_BLOCK, VramBlock};
use super::mock::{Choice, MockPlatform, Reach, Target, Walker, What, Which, draw, vram_at};
use super::nbif::v6_3_1_regs::AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START;
use super::platform::{DmaBuf, FenceWord, Platform, block, ring_doorbell, rreg32, wreg32};
use super::pm4::{HANG_MS, Pm4Builder, RING_UNITS};
use super::pm4_defs::{PACKET_TYPE3, PACKET3_NOP};
use super::sync::{Solo, Token};
use super::vcn::messages::{WRITE_MEMORY_WORDS, write_memory};
use super::vcn::v5_0_0::{VIDEO_IDLE_MS, WAITING_PER_QUEUE};
use super::vm::{BusRun, MemType, PagePerms};
use super::{shared, step};

const MAX_CLIENTS: usize = 4;
/// Where in a block a submission's indirect buffer is written: by where on
/// the ring the submission begins. One takes two units at least, so a place
/// for every two of the ring's and one for the next keeps each from being
/// overwritten before the gpu has read it.
const IB_AT: u64 = 0;
const IB_BYTES: u64 = 32;
const IBS: u64 = RING_UNITS / 2 + 1;
const LANES: u64 = (MAX_CLIENTS * MAX_QUEUES) as u64;
/// Where the words a queue's submissions write land: apart from every
/// buffer and from every other queue's words, so which of two queues the
/// gpu runs first never decides what a word holds.
const DATA_AT: u64 = IB_AT + LANES * IBS * IB_BYTES;
const DATA_WORDS: u64 = 64;
const MESSAGES_AT: u64 = DATA_AT + LANES * DATA_WORDS * 4;
const MESSAGE_BYTES: u64 = 64;
const MESSAGES: u64 = WAITING_PER_QUEUE as u64 + 2;
const _: () = assert!(WRITE_MEMORY_WORDS as u64 * 4 <= MESSAGE_BYTES);
const _: () = assert!(MESSAGES_AT + LANES * MESSAGES * MESSAGE_BYTES <= BLOCK_SIZE);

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

struct Graphics {
    block: VramBlock,
    ring: u64,
    wptr: u64,
    fence: u64,
}

struct Queue {
    id: u32,
    fence: FenceWord,
    graphics: Option<Graphics>,
    submitted: u64,
    lane: u32,
    /// The highest fence value seen, while the client has not forged it.
    seen: Option<u64>,
    /// Where the fence stood at the last time step, and how much of the
    /// program's time its work has been outstanding with it standing there.
    standing: (u64, u64),
    /// A video queue handed a job that reads what its client does not
    /// hold: the block hangs on it, and the queue is ended.
    touched: bool,
}

/// A word a submission writes, known only once its queue's fence says the
/// submission is done.
struct Pending {
    lane: u32,
    seq: u64,
    at: u64,
    value: u32,
}

struct Client {
    open: Rc<Open>,
    root: u64,
    pasid: u16,
    /// The host heard that it touched what it does not hold, and the next
    /// watch is to end its queues.
    faulted: bool,
    video: Option<u32>,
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

fn lane_of(va: u64) -> Option<u32> {
    let at = (va % BLOCK_SIZE).checked_sub(MESSAGES_AT)?;
    u32::try_from(at / MESSAGE_BYTES / MESSAGES).ok()
}

impl Client {
    fn walks(&self, by: Walker) -> bool {
        match by {
            Walker::Process(pasid) => pasid == self.pasid,
            Walker::Video(context) => self.video == Some(context),
        }
    }

    fn refresh(&mut self) {
        let space = Rc::get_mut(&mut self.open)
            .expect("queue changes have the open to themselves")
            .space();
        self.video = space.video_context().map(|v| v.number());
    }
}

pub(super) struct World {
    card: Box<Card<Solo>>,
    p: MockPlatform,
    book: RefCell<Book>,
}

struct Book {
    p: MockPlatform,
    clients: Vec<Option<Client>>,
    /// How many mappings hold each block, by its vram offset.
    held: BTreeMap<u64, u32>,
    held_dma: BTreeMap<u64, (DmaBuf, u32)>,
    /// Every word a submission wrote through the gpu, by vram offset.
    written: BTreeMap<u64, u32>,
    /// Words submitted and not yet known to be written.
    pending: Vec<Pending>,
    video_stood: u64,
    /// Free vram once bring-up is done, which the last close must restore.
    baseline: u64,
    /// An invariant a step saw broken as it happened.
    broken: Option<String>,
    ended: Option<Error>,
    /// The scheduler firmware timed out or failed. The kernel host resets
    /// the card at that; the runner asks nothing more of it but to shut
    /// down.
    dead: bool,
    /// Lanes of the video queues whose client freed memory while a job of
    /// theirs stood behind another's that hung: that job alone may read
    /// garbage.
    touched_video: BTreeSet<u32>,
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
    log: String,
}

impl World {
    fn new(seed: u64, other: Option<(Which, u64)>) -> Self {
        let p = MockPlatform::new(false, false);
        let card = Card::boxed();
        let mut irq = None;
        let up = |whole: &Whole, _| irq = Some(whole.irq_handler());
        block(&p, card.bring_up(&p, &mut Token::root(), up)).expect("cold bring-up");
        let (irq, baseline) = (irq.unwrap(), shared::free_vram(&p, &card));
        p.seeded(seed);
        if let Some((which, way)) = other {
            p.otherwise(which, way);
        }
        let book = Book {
            p: p.clone(),
            clients: (0..MAX_CLIENTS).map(|_| None).collect(),
            held: BTreeMap::new(),
            held_dma: BTreeMap::new(),
            written: BTreeMap::new(),
            pending: Vec::new(),
            video_stood: 0,
            baseline,
            broken: None,
            ended: None,
            dead: false,
            touched_video: BTreeSet::new(),
            queues_held: false,
            hung: false,
            gone: false,
            irq,
            heard: 0,
            touches: Vec::new(),
            began: Vec::new(),
            log: String::new(),
        };
        Self {
            p,
            card,
            book: RefCell::new(book),
        }
    }

    pub(super) fn log(&self) -> Ref<'_, String> {
        Ref::map(self.book.borrow(), |b| &b.log)
    }

    fn pick(&self, site: &'static str, about: u64, n: u64) -> u64 {
        self.p.choose(What::Program(site, about), n)
    }

    fn open_of(&self, c: usize) -> Rc<Open> {
        self.book.borrow().client(c).open.clone()
    }

    async fn open(&self, c: usize, step: u64) {
        let result = self.card.open_boxed(&self.p, &mut Token::root()).await;
        let b = &mut *self.book.borrow_mut();
        match result {
            Ok(mut open) => {
                let space = open.space();
                b.clients[c] = Some(Client {
                    root: space.root_pd_addr() & !0xfff,
                    pasid: space.pasid,
                    faulted: false,
                    video: None,
                    open: Rc::from(open),
                    mems: vec![],
                    host_mems: vec![],
                    queues: vec![],
                    stale: BTreeSet::new(),
                    cut: false,
                });
                b.log += &format!("{step}: open {c}\n");
            }
            Err(e) => {
                b.refused(None, e);
                b.log += &format!("{step}: open {c} refused: {:?}\n", e.kind);
            }
        }
    }

    async fn alloc(&self, c: usize, step: u64, blocks: u32, adjacent: bool) {
        let result = self
            .card
            .enter(
                &self.p,
                &mut Token::root(),
                Op::Map,
                &self.open_of(c),
                async |whole, _, held, room| {
                    whole
                        .alloc_and_map(
                            &self.p,
                            held,
                            &mut room.space,
                            blocks,
                            adjacent,
                            MemType::Uc,
                        )
                        .await
                },
            )
            .await;
        let b = &mut *self.book.borrow_mut();
        match result {
            Ok(va) => {
                let client = b.clients[c].as_mut().unwrap();
                let (root, p) = (client.root, &self.p);
                let found: Vec<u64> = (0..u64::from(blocks))
                    .map(|i| {
                        p.gpu_sees(root, va + i * BLOCK_SIZE, false)
                            .unwrap_or(u64::MAX)
                    })
                    .collect();
                for &block in &found {
                    // A block is handed out to one allocation at a time.
                    if b.held.contains_key(&block) {
                        b.broken.get_or_insert(format!(
                            "client {c} was allocated block {block:x}, which is still held"
                        ));
                    }
                    *b.held.entry(block).or_default() += 1;
                }
                for i in 0..u64::from(blocks) {
                    client.stale.remove(&(va + i * BLOCK_SIZE));
                }
                b.log += &format!("{step}: alloc {c} {blocks} at {va:x}\n");
                client.mems.push(Mem { va, blocks: found });
            }
            Err(e) => {
                b.refused(Some(c), e);
                b.log += &format!("{step}: alloc {c} {blocks} refused: {:?}\n", e.kind);
            }
        }
    }

    async fn alloc_bus(&self, c: usize, step: u64, huge: bool, writable: bool) {
        let mut bufs = Vec::new();
        let (pages, size) = if huge {
            (1, BLOCK_SIZE)
        } else {
            (1 + self.pick("bus_pages", step, 4), PAGE_SIZE)
        };
        for _ in 0..pages {
            match self.p.dma_alloc(size as usize, size as usize) {
                Ok(buf) => bufs.push(buf),
                Err(e) => {
                    for buf in bufs {
                        self.p.dma_free(buf);
                    }
                    self.book.borrow_mut().log +=
                        &format!("{step}: alloc_bus {c} dma refused: {:?}\n", e.kind);
                    return;
                }
            }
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
        let result = self
            .card
            .enter(
                &self.p,
                &mut Token::root(),
                Op::Map,
                &self.open_of(c),
                async |whole, _, held, room| {
                    whole
                        .map_bus(&self.p, held, &mut room.space, &runs, perms, MemType::Nc)
                        .await
                },
            )
            .await;
        let b = &mut *self.book.borrow_mut();
        if result.is_ok() || self.card.lost() {
            for &buf in &bufs {
                b.held_dma.entry(buf.device_addr).or_insert((buf, 0)).1 += 1;
            }
        }
        match result {
            Ok(va) => {
                let client = b.client_mut(c);
                for i in 0..u64::from(slots) {
                    client.stale.remove(&(va + i * BLOCK_SIZE));
                }
                client.host_mems.push(HostMem {
                    va,
                    slots,
                    bufs,
                    writable,
                });
                b.log += &format!("{step}: alloc_bus {c} {total_pages}p at {va:x}\n");
            }
            Err(e) => {
                if !b.refused(Some(c), e) {
                    for buf in bufs {
                        self.p.dma_free(buf);
                    }
                }
                b.log += &format!("{step}: alloc_bus {c} refused: {:?}\n", e.kind);
            }
        }
    }

    async fn queue(&self, c: usize, step: u64, engine: Engine) {
        let made = self.make_queue(&self.open_of(c), engine).await;
        let b = &mut *self.book.borrow_mut();
        match made {
            Ok((id, fence)) => {
                let client = b.client_mut(c);
                client.refresh();
                let graphics = self
                    .card
                    .graphics(&mut Token::root(), &client.open, id, |ring| {
                        let q = ring.queue();
                        Graphics {
                            block: q.mem_block,
                            ring: q.ring_va(),
                            wptr: q.wptr_va(),
                            fence: q.fence_va(),
                        }
                    });
                assert_eq!(graphics.is_some(), engine != Engine::Video);
                if let Some(gfx) = &graphics {
                    client.stale.remove(&(gfx.ring & !(BLOCK_SIZE - 1)));
                }
                let lane = (c * MAX_QUEUES) as u32 + id;
                b.touched_video.remove(&lane);
                let client = b.client_mut(c);
                client.queues.push(Queue {
                    id,
                    fence,
                    graphics,
                    submitted: 0,
                    lane,
                    seen: (!self.p.gone()).then_some(0),
                    standing: (0, 0),
                    touched: false,
                });
                b.log += &format!("{step}: queue {c} {engine:?} on lane {lane}\n");
            }
            Err(e) => {
                b.refused(Some(c), e);
                b.log += &format!("{step}: queue {c} refused: {:?}\n", e.kind);
            }
        }
    }

    async fn make_queue(&self, open: &Open, engine: Engine) -> Result<(u32, FenceWord), Error> {
        let fence = FenceWord::alloc(&self.p).await?;
        let page = fence.page();
        (self.book.borrow_mut().held_dma).insert(page.device_addr, (page, 1));
        let free = &mut Token::root();
        let made = (self
            .card
            .create_queue(&self.p, free, open, engine, fence, |_, _| ()))
        .await;
        if made.is_err() {
            self.let_go(fence, self.card.check_open(open).is_ok());
        }
        Ok((made?, fence))
    }

    fn let_go(&self, fence: FenceWord, off: bool) {
        if off {
            let page = fence.page();
            self.book.borrow_mut().held_dma.remove(&page.device_addr);
            self.p.dma_free(page);
        }
    }

    async fn unqueue(&self, c: usize, step: u64, q: usize) {
        let id = {
            let mut b = self.book.borrow_mut();
            b.settle();
            b.client(c).queues[q].id
        };
        let mut forgotten = None;
        let result = self
            .card
            .destroy_queue(
                &self.p,
                &mut Token::root(),
                &self.open_of(c),
                id,
                |off, _| forgotten = Some(off),
            )
            .await;
        match forgotten {
            Some(off) => self.retire(c, step, id, off, result),
            None => _ = (self.book.borrow_mut()).refused(Some(c), result.unwrap_err()),
        }
    }

    fn retire(&self, c: usize, step: u64, id: u32, off: bool, result: Result<(), Error>) {
        let fence = {
            let b = &mut *self.book.borrow_mut();
            let client = b.client_mut(c);
            let q = client.queues.iter().position(|q| q.id == id).unwrap();
            let queue = client.queues.swap_remove(q);
            client.refresh();
            if let Some(gfx) = queue.graphics {
                client.stale.insert(gfx.ring & !(BLOCK_SIZE - 1));
            } else {
                b.video_stood = 0;
            }
            let lane = queue.lane;
            b.pending.retain(|pending| {
                if pending.lane == lane {
                    b.written.remove(&pending.at);
                    false
                } else {
                    true
                }
            });
            if let Err(e) = result {
                b.refused(Some(c), e);
                b.log += &format!("{step}: unqueue {c} lane {lane}: {:?}\n", e.kind);
            } else {
                b.log += &format!("{step}: unqueue {c} lane {lane}\n");
            }
            queue.fence
        };
        self.let_go(fence, off);
    }

    async fn free(&self, c: usize, step: u64, m: usize, together: bool) {
        let (va, blocks) = {
            let b = self.book.borrow();
            let mem = &b.client(c).mems[m];
            (mem.va, mem.blocks.clone())
        };
        let count = blocks.len() as u32;
        // A block this alone holds is claimed, its count taken to 0 so no
        // share picks it; the others are let go once unmapped. Neither
        // waits between the count and what it decides.
        let mut claimed = Vec::new();
        let result = self
            .card
            .enter(
                &self.p,
                &mut Token::root(),
                Op::Unmap,
                &self.open_of(c),
                async |whole, v, held, room| {
                    // Drain with the queues running: an unmap beside this
                    // one may hold them all still.
                    while self.p.queues_suspended() && !self.card.lost() {
                        step::rest(&self.p, 0).await;
                    }
                    self.p.run_gpu();
                    for _ in 0..self.video_budget() {
                        whole.pump_video(&self.p, held, v).await?;
                        self.p.run_gpu();
                    }
                    whole.pump_video(&self.p, held, v).await?;
                    {
                        let b = &mut *self.book.borrow_mut();
                        b.settle();
                        let mut touched = Vec::new();
                        for queue in b
                            .client_mut(c)
                            .queues
                            .iter_mut()
                            .filter(|queue| queue.graphics.is_none())
                        {
                            let left = queue.fence.read() < queue.submitted;
                            if left {
                                queue.touched = true;
                                touched.push(queue.lane);
                            }
                        }
                        b.touched_video.extend(touched);
                        let ours = |at: u64| blocks.contains(&(at & !(BLOCK_SIZE - 1)));
                        if let Err(broken) = b.written_holds(ours) {
                            b.broken.get_or_insert(broken);
                        }
                        for at in &blocks {
                            let holders = b.held.get_mut(at).expect("held");
                            if *holders == 1 {
                                *holders = 0;
                                claimed.push(*at);
                            }
                        }
                    }
                    if together && claimed.len() == blocks.len() {
                        return whole
                            .unmap_and_free(&self.p, held, v, &mut room.space, va, count)
                            .await;
                    }
                    (whole.unmap(&self.p, held, v, &mut room.space, va, count)).await?;
                    let last: Vec<_> = {
                        let b = &mut *self.book.borrow_mut();
                        let mut last = claimed.clone();
                        for at in blocks.iter().filter(|at| !claimed.contains(at)) {
                            let holders = b.held.get_mut(at).expect("held");
                            *holders -= 1;
                            if *holders == 0 {
                                last.push(*at);
                            }
                        }
                        last.into_iter().map(VramBlock::holding).collect()
                    };
                    whole.free_blocks(held, &last);
                    Ok(())
                },
            )
            .await;
        let b = &mut *self.book.borrow_mut();
        if let Err(e) = result {
            for at in &claimed {
                *b.held.get_mut(at).expect("held") = 1;
            }
            b.refused(Some(c), e);
            b.log += &format!("{step}: free {c}: {:?}\n", e.kind);
            return;
        }
        let client = b.clients[c].as_mut().unwrap();
        let mem = client.mems.swap_remove(m);
        for (i, block) in mem.blocks.iter().enumerate() {
            client.stale.insert(mem.va + i as u64 * BLOCK_SIZE);
            if b.held.get(block) == Some(&0) {
                b.held.remove(block);
                b.written
                    .retain(|at, _| at / BLOCK_SIZE != block / BLOCK_SIZE);
            }
        }
        b.log += &format!("{step}: free {c} {:x}\n", mem.va);
    }

    async fn free_bus(&self, c: usize, step: u64, m: usize) {
        let (va, slots) = {
            let b = self.book.borrow();
            let h = &b.client(c).host_mems[m];
            (h.va, h.slots)
        };
        let result = self
            .card
            .enter(
                &self.p,
                &mut Token::root(),
                Op::Unmap,
                &self.open_of(c),
                async |whole, v, held, room| {
                    whole
                        .unmap(&self.p, held, v, &mut room.space, va, slots)
                        .await
                },
            )
            .await;
        let book = &mut *self.book.borrow_mut();
        if let Err(e) = result {
            book.refused(Some(c), e);
            book.log += &format!("{step}: free_bus {c} {va:x}: {:?}\n", e.kind);
            return;
        }
        let client = book.client_mut(c);
        let host = client.host_mems.swap_remove(m);
        for i in 0..u64::from(host.slots) {
            client.stale.insert(host.va + i * BLOCK_SIZE);
        }
        for b in host.bufs {
            let drop_now = {
                let entry = book.held_dma.get_mut(&b.device_addr).expect("held dma");
                entry.1 -= 1;
                entry.1 == 0
            };
            if drop_now {
                let (buf, _) = book.held_dma.remove(&b.device_addr).expect("held dma");
                self.p.dma_free(buf);
            }
        }
        book.log += &format!("{step}: free_bus {c} {:x}\n", host.va);
    }

    async fn share(&self, from: usize, to: usize, step: u64) {
        // The source may have closed or given the memory back while we
        // waited. The blocks are held as they are picked, with no wait
        // between, as a free beside this one may be letting them go.
        let mut taken = None;
        let result = self
            .card
            .enter(
                &self.p,
                &mut Token::root(),
                Op::Map,
                &self.open_of(to),
                async |whole, _, held, room| {
                    let blocks = {
                        let b = &mut *self.book.borrow_mut();
                        let Some(src) = b.clients[from].as_ref() else {
                            return Ok(None);
                        };
                        let holds = |at: &u64| b.held.get(at).is_some_and(|&n| n > 0);
                        let mems: Vec<_> = (src.mems.iter())
                            .filter(|mem| mem.blocks.iter().all(holds))
                            .collect();
                        if mems.is_empty() {
                            return Ok(None);
                        }
                        let m = self.pick("mem", step, mems.len() as u64) as usize;
                        let blocks = mems[m].blocks.clone();
                        for at in &blocks {
                            *b.held.get_mut(at).expect("held") += 1;
                        }
                        taken = Some(blocks.clone());
                        blocks
                    };
                    let named: Vec<_> = blocks.iter().copied().map(VramBlock::holding).collect();
                    let va = whole
                        .map(&self.p, held, &mut room.space, &named, MemType::Uc)
                        .await?;
                    Ok(Some(Mem { va, blocks }))
                },
            )
            .await;
        let last = {
            let b = &mut *self.book.borrow_mut();
            match result {
                Ok(Some(mem)) => {
                    let client = b.clients[to].as_mut().unwrap();
                    for i in 0..mem.blocks.len() {
                        client.stale.remove(&(mem.va + i as u64 * BLOCK_SIZE));
                    }
                    b.log += &format!("{step}: share {from} to {to} at {:x}\n", mem.va);
                    client.mems.push(mem);
                    return;
                }
                Ok(None) => return,
                Err(e) => {
                    b.refused(Some(to), e);
                    b.log += &format!("{step}: share {from} to {to} refused: {:?}\n", e.kind);
                }
            }
            let mut last = Vec::new();
            for at in taken.unwrap_or_default() {
                let holders = b.held.get_mut(&at).expect("held");
                *holders -= 1;
                if *holders == 0 {
                    b.held.remove(&at);
                    b.written.retain(|w, _| w / BLOCK_SIZE != at / BLOCK_SIZE);
                    last.push(at);
                }
            }
            last
        };
        // The source let go while this held them: they are this one's to
        // give back.
        for at in last {
            if !self.card.lost() {
                let back = shared::give_back(&self.p, &self.card, VramBlock::holding(at));
                if let Err(e) = back.await {
                    self.book.borrow_mut().refused(None, e);
                }
            }
        }
    }

    async fn close(&self, c: usize, step: u64) {
        loop {
            if self.book.borrow().dead {
                return;
            }
            let [mems, host_mems, queues] = self.sizes(c).expect("live");
            if queues > 0 {
                self.unqueue(c, step, 0).await;
            } else if mems > 0 {
                self.free(c, step, 0, false).await;
            } else if host_mems > 0 {
                self.free_bus(c, step, 0).await;
            } else {
                break;
            }
        }
        self.card
            .close(&self.p, &mut Token::root(), &self.open_of(c), |_, _, _| {
                panic!("queue left")
            })
            .await;
        let mut b = self.book.borrow_mut();
        if !self.card.lost() {
            b.clients[c] = None;
        }
        b.log += &format!("{step}: close {c}\n");
    }

    fn send(&self, c: usize, q: usize, ibs: &[IndirectBuffer]) -> Result<u64, ErrorKind> {
        let mut b = self.book.borrow_mut();
        let client = b.client_mut(c);
        let queue = &mut client.queues[q];
        let free = &mut Token::root();
        let result = self.card.submit(&self.p, free, &client.open, queue.id, ibs);
        if let Ok(seq) = result {
            assert!(seq > queue.submitted);
            queue.submitted = seq;
            // Polling and ringing must agree before either can hide a lost write.
            if let Some(gfx) = &queue.graphics
                && !self.p.gone()
            {
                assert!(
                    self.p.pointers_agree(client.root, gfx.wptr),
                    "client {c} queue {q}: polled and rung write pointers differ"
                );
            }
        }
        let at = self
            .card
            .queue(free, &client.open, queue.id)
            .expect("live queue");
        if at.submitted != queue.submitted || at.video != queue.graphics.is_none() {
            b.broken.get_or_insert(format!(
                "client {c}'s queue {q} no longer matches what was submitted"
            ));
        }
        result.map_err(|e| {
            if !b.refused(None, e) && e.kind == ErrorKind::Lost {
                b.broken
                    .get_or_insert(format!("client {c}'s live queue {q} refused a submit: {e}"));
            }
            e.kind
        })
    }

    fn empty(&self, c: usize, step: u64, q: usize) {
        let result = self.send(c, q, &[]);
        self.book.borrow_mut().log += &format!("{step}: submit {c} nothing: {result:?}\n");
    }
    /// Have the gpu write `words` at `to` in the client's space, from an
    /// indirect buffer the cpu writes into the first block of `mem` and
    /// submits `buffers` times over.
    fn submit(
        &self,
        c: usize,
        q: usize,
        m: usize,
        to: u64,
        words: &[u32],
        buffers: usize,
    ) -> Result<u64, ErrorKind> {
        let b = self.book.borrow();
        let client = b.client(c);
        let queue = &client.queues[q];
        let (lane, submitted) = (u64::from(queue.lane), queue.submitted);
        let mut buffer = [0u32; MESSAGE_BYTES as usize / 4];
        let (ib, dwords) = match &queue.graphics {
            Some(_) => {
                let mut ib = Pm4Builder::new(&mut buffer[..IB_BYTES as usize / 4]);
                ib.write_data(to, words, false).map_err(|e| e.kind)?;
                let n = ib.dwords().len();
                let at = IB_AT + (lane * IBS + submitted / 2 % IBS) * IB_BYTES;
                (at, &buffer[..n])
            }
            None => {
                let message = write_memory(to, words[0]);
                buffer[..message.len()].copy_from_slice(&message);
                let at = MESSAGES_AT + (lane * MESSAGES + submitted % MESSAGES) * MESSAGE_BYTES;
                (at, &buffer[..message.len()])
            }
        };
        let (ib_va, ib_at) = (client.mems[m].va + ib, client.mems[m].blocks[0] + ib);
        let p = &self.p;
        p.aside(|| p.vram_write_dwords(vram_at(ib_at), dwords));
        let ibs = vec![
            IndirectBuffer {
                va: ib_va,
                dwords: dwords.len() as u32,
            };
            buffers
        ];
        drop(b);
        self.send(c, q, &ibs)
    }

    /// A well-behaved submission: one word into the client's own memory,
    /// which the cpu then reads back.
    fn write(&self, c: usize, step: u64, q: usize, m: usize, word: u64, buffers: usize) {
        let b = self.book.borrow();
        let client = b.client(c);
        let (lane, honest) = (client.queues[q].lane, client.queues[q].seen.is_some());
        let mem = &client.mems[m];
        let offset = DATA_AT + (u64::from(lane) * DATA_WORDS + (word >> 32) % DATA_WORDS) * 4;
        let (va, at) = (mem.va + offset, mem.blocks[0] + offset);
        let value = word as u32;
        drop(b);
        let result = self.submit(c, q, m, va, &[value], buffers);
        let mut b = self.book.borrow_mut();
        match result {
            Ok(seq) if honest => b.pending.push(Pending {
                lane,
                seq,
                at,
                value,
            }),
            // No fence speaks for a forged queue's work, so what the word
            // holds is not known from here.
            Ok(_) => _ = b.written.remove(&at),
            Err(_) => {}
        }
        b.log += &format!("{step}: submit {c} {value:x} to {va:x} in {buffers}: {result:?}\n");
    }

    /// A hostile submission: the client's own indirect buffer overwrites its
    /// queue's fence word. From here that queue's fence says nothing.
    fn forge(&self, c: usize, step: u64, q: usize, m: usize) {
        let fence = self.book.borrow().client(c).queues[q]
            .graphics
            .as_ref()
            .map(|g| g.fence);
        let Some(fence) = fence else {
            return self.empty(c, step, q);
        };
        let result = self.submit(c, q, m, fence, &[u32::MAX, u32::MAX], 1);
        let mut b = self.book.borrow_mut();
        b.client_mut(c).queues[q].seen = None;
        b.log += &format!("{step}: forge {c} fence: {result:?}\n");
    }
    /// A hostile submission: the client's own buffer writes where the client
    /// holds nothing, at an address it gave back if it has one.
    fn touch(&self, c: usize, step: u64, q: usize, m: usize, pick: usize) {
        let b = self.book.borrow();
        let client = b.client(c);
        let stale: Vec<u64> = client.stale.iter().copied().collect();
        let va = stale
            .get(pick % (stale.len() + 1))
            .copied()
            .unwrap_or(1 << 46);
        let (pasid, video) = (client.pasid, client.queues[q].graphics.is_none());
        drop(b);
        let result = self.submit(c, q, m, va, &[0x0bad_0bad], 1);
        let mut b = self.book.borrow_mut();
        if result.is_ok() {
            b.touches.push((pasid, va));
            b.client_mut(c).queues[q].touched |= video;
        }
        b.log += &format!("{step}: touch {c} {va:x}: {result:?}\n");
    }

    /// The host's interrupt, which tells the card who faulted.
    fn interrupt(&self, step: u64) {
        let faulted = self.book.borrow_mut().hear(step);
        for pasid in faulted {
            self.card.fault(pasid);
        }
    }

    async fn pump(&self, step: u64) {
        if let Err(e) = self.card.pump(&self.p, &mut Token::root()).await {
            let mut b = self.book.borrow_mut();
            b.refused(None, e);
            b.log += &format!("{step}: video pumped: {:?}\n", e.kind);
        }
    }
    fn hung_video(&self) -> Vec<FenceWord> {
        (self.card).on_video_ring(&mut Token::root(), |ring| ring.hung_queues())
    }

    fn video_budget(&self) -> usize {
        self.book
            .borrow()
            .clients
            .iter()
            .flatten()
            .flat_map(|cl| &cl.queues)
            .filter(|q| q.graphics.is_none())
            .count()
            * MESSAGES as usize
    }

    async fn run_all(&self, step: u64) {
        self.p.run_gpu();
        for _ in 0..self.video_budget() {
            self.pump(step).await;
            self.p.run_gpu();
        }
    }
    async fn sense(&self, step: u64) {
        let sensed = shared::metrics(&self.p, &self.card).await;
        if let Err(e) = sensed {
            let b = &mut *self.book.borrow_mut();
            b.refused(None, e);
            b.log += &format!("{step}: metrics unread: {:?}\n", e.kind);
        }
    }

    async fn watch_video(&self, ms: u32) -> Result<bool, Error> {
        self.card
            .ask(
                &self.p,
                &mut Token::root(),
                Op::Watch,
                async |whole, v, held, _| whole.watch_video(&self.p, held, v, ms).await,
            )
            .await
    }
    async fn time(&self, step: u64, ms: u32) {
        if !self.book.borrow().queues_held {
            self.p.run_gpu();
        }
        for _ in 0..self.video_budget() {
            self.pump(step).await;
        }
        self.book.borrow_mut().log += &format!("{step}: pass {ms} ms\n");
        let live = self.book.borrow().live();
        for c in live {
            if self.book.borrow().dead {
                return;
            }
            {
                let mut b = self.book.borrow_mut();
                b.settle();
                for queue in &mut b.client_mut(c).queues {
                    let done = queue.fence.read();
                    let outstanding = done < queue.submitted;
                    if queue.graphics.is_none() {
                        continue;
                    }
                    queue.standing = match queue.standing {
                        (at, stood) if outstanding && at == done => (at, stood + u64::from(ms)),
                        _ if outstanding => (done, ms.into()),
                        _ => (done, 0),
                    };
                }
            }
            let mut removed = BTreeMap::new();
            let watched = self
                .card
                .watch(
                    &self.p,
                    &mut Token::root(),
                    &self.open_of(c),
                    ms,
                    |id, off, _| _ = removed.insert(id, off),
                )
                .await;
            {
                let b = &mut *self.book.borrow_mut();
                let mut broken = None;
                let faulted = core::mem::take(&mut b.client_mut(c).faulted);
                for q in &b.client(c).queues {
                    if q.graphics.is_none() || q.seen.is_none() || self.p.gone() {
                        continue;
                    }
                    let stood = q.standing.1;
                    let what = format!("client {c}'s queue on lane {}", q.lane);
                    if faulted && watched.is_ok() && !removed.contains_key(&q.id) {
                        broken = Some(format!("{what} outlived its client's fault"));
                    }
                    if removed.contains_key(&q.id) && !faulted && stood < u64::from(HANG_MS) {
                        broken = Some(format!("{what} was judged hung after {stood} ms"));
                    }
                    if watched.is_ok()
                        && !removed.contains_key(&q.id)
                        && stood >= u64::from(3 * HANG_MS)
                    {
                        broken = Some(format!("{what} stood {stood} ms with work outstanding"));
                    }
                }
                if let Some(why) = broken {
                    b.broken.get_or_insert(why);
                }
            }
            for (id, off) in removed {
                self.retire(c, step, id, off, watched.map(drop));
            }
            if let Err(e) = watched {
                self.book.borrow_mut().refused(Some(c), e);
                return;
            }
        }
        let seen = || {
            (self.card).on_video_ring(&mut Token::root(), |ring| {
                (ring.hung_queues().len(), ring.starts())
            })
        };
        let before = seen();
        let watched = self.watch_video(ms).await;
        let after = seen();
        let judged = after.0 > before.0;
        let began = after.1 != before.1;
        // The video work as the pass leaves it: a job the card ran within
        // the pass did not stand through it.
        let (mut video_moved, mut video_outstanding) = (false, false);
        let b = &mut *self.book.borrow_mut();
        b.settle();
        for c in b.live() {
            let queues = b.client_mut(c).queues.iter_mut();
            for queue in queues.filter(|queue| queue.graphics.is_none()) {
                let done = queue.fence.read();
                video_moved |= done != queue.standing.0;
                video_outstanding |= done < queue.submitted;
                queue.standing = (done, 0);
            }
        }
        b.video_stood = match (video_outstanding, video_moved) {
            (true, false) => b.video_stood + u64::from(ms),
            (true, true) => ms.into(),
            (false, _) => 0,
        };
        let stood = b.video_stood;
        if (judged || watched.is_err())
            && video_outstanding
            && !self.p.gone()
            && stood < u64::from(HANG_MS)
        {
            b.broken
                .get_or_insert(format!("the video ring was judged hung after {stood} ms"));
        }
        if let Err(e) = watched {
            b.refused(None, e);
            b.log += &format!("{step}: video watched: {:?}\n", e.kind);
        } else if judged || began {
            b.video_stood = 0;
            if judged {
                b.log += &format!("{step}: video job hung\n");
            }
        } else if stood >= u64::from(3 * HANG_MS) {
            b.broken.get_or_insert(format!(
                "the video ring stood {stood} ms with work outstanding"
            ));
        }
    }

    async fn check(&self) -> Result<(), String> {
        self.card
            .look_still(&self.p, &mut Token::root(), async |whole| {
                self.p.aside(|| {
                    let (whole, held) = whole.unwrap();
                    self.book.borrow_mut().invariants(whole, held)
                })
            })
            .await
    }

    fn sizes(&self, c: usize) -> Option<[usize; 3]> {
        self.book.borrow().clients[c]
            .as_ref()
            .map(|cl| [cl.mems.len(), cl.host_mems.len(), cl.queues.len()])
    }

    async fn step(&self, c: usize, step: u64, kinds: &[u64]) {
        let pick = |site, n: usize| self.pick(site, step, n.max(1) as u64) as usize;
        let kind = kinds[c];
        let Some([mems, host_mems, queues]) = self.sizes(c) else {
            return self.open(c, step).await;
        };
        match kind {
            0..=2 => {
                let other = pick("alongside", kinds.len());
                if matches!(kinds[other], 4..=16) && self.sizes(other).is_some() {
                    self.alloc(other, step, 1, false).await;
                }
            }
            3 => self.close(c, step).await,
            4..=8 => {
                let most = if pick("much", 8) == 0 {
                    self.card
                        .look_still(&self.p, &mut Token::root(), async |whole| {
                            let (whole, held) = whole.unwrap();
                            (whole.free_vram_bytes(held) / BLOCK_SIZE) as usize + 2
                        })
                        .await
                } else {
                    3
                };
                self.alloc(
                    c,
                    step,
                    1 + pick("blocks", most) as u32,
                    pick("adjacent", 2) == 1,
                )
                .await;
            }
            9 => {
                self.alloc_bus(c, step, pick("huge", 2) == 1, pick("ro", 4) != 0)
                    .await
            }
            10..=12 if mems > 0 => {
                self.free(c, step, pick("mem", mems), pick("path", 2) == 1)
                    .await
            }
            13 if host_mems > 0 => self.free_bus(c, step, pick("host", host_mems)).await,
            14..=16 => {
                let from = pick("from", MAX_CLIENTS);
                if from != c {
                    self.share(from, c, step).await;
                }
            }
            17..=19 if queues < 2 => {
                let engine = match pick("engine", 3) {
                    0 => Engine::Video,
                    1 => Engine::Graphics,
                    _ => Engine::Compute,
                };
                self.queue(c, step, engine).await;
            }
            20 if queues > 0 => self.unqueue(c, step, pick("queue", queues)).await,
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
            32 => self.sense(step).await,
            33.. => {
                self.run_all(step).await;
                self.book.borrow_mut().log += &format!("{step}: the gpu runs\n");
            }
            _ => {}
        }
    }

    fn round(
        &self,
        seed: u64,
        base: u64,
        count: usize,
        act: impl AsyncFn(usize, u64),
    ) -> Result<(), String> {
        let task = async |c: usize| {
            if self.book.borrow().dead {
                return;
            }
            let step = base + c as u64;
            act(c, step).await;
            self.book.borrow_mut().observe_bus();
            if let Err(why) = self.check().await {
                self.book.borrow_mut().broken.get_or_insert(why);
            }
        };
        shared::play(&self.p, (0..count).map(task), |turn, running| {
            let pick = draw(seed, "poll", base << 32 | turn) as usize % running.len();
            let mut b = self.book.borrow_mut();
            b.observe_bus();
            b.began
                .push((self.p.choices_made(), base + running[pick] as u64));
            pick
        });
        let b = self.book.borrow();
        if let Some(why) = &b.broken {
            return Err(format!("round starting at {base}: {why}\n{}", b.log));
        }
        Ok(())
    }

    /// Every choice the program's own steps made: its number, the step, and
    /// what it decided.
    pub(super) fn program(&self) -> Vec<ProgramChoice> {
        let choices = self.p.choices();
        let b = self.book.borrow();
        let mut parts = b.began.iter().peekable();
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

    async fn drain(&self, steps: u64) -> Result<(), String> {
        self.book
            .borrow_mut()
            .began
            .push((self.p.choices_made(), steps));
        let hangs = {
            let b = self.book.borrow();
            let queues = b.clients.iter().flatten().flat_map(|cl| &cl.queues);
            queues.filter(|queue| queue.touched).count()
        };
        for _ in 0..=hangs {
            if !self.book.borrow().dead {
                self.run_all(steps).await;
                self.book.borrow_mut().observe_bus();
            }
            for _ in 0..2 {
                if !self.book.borrow().dead {
                    self.time(steps, HANG_MS).await;
                    self.book.borrow_mut().observe_bus();
                }
            }
        }
        if !self.book.borrow().dead {
            self.run_all(steps).await;
            self.book.borrow_mut().observe_bus();
        }
        self.check().await?;
        let hung = self.hung_video();
        self.book.borrow().finished(&hung)
    }

    async fn idle(&self, steps: u64) -> Result<(), String> {
        self.book
            .borrow_mut()
            .began
            .push((self.p.choices_made(), steps));
        for ms in [0, VIDEO_IDLE_MS] {
            if self.book.borrow().dead {
                break;
            }
            if let Err(e) = self.watch_video(ms).await {
                let mut b = self.book.borrow_mut();
                b.refused(None, e);
                b.log += &format!("{steps}: video watched: {:?}\n", e.kind);
            }
            self.book.borrow_mut().observe_bus();
        }
        let free = self
            .card
            .look_still(&self.p, &mut Token::root(), async |whole| {
                let (whole, held) = whole.unwrap();
                whole.free_vram_bytes(held)
            })
            .await;
        let b = self.book.borrow();
        if free != b.baseline && !b.dead {
            return Err(format!(
                "after the last close {free:x} bytes are free, and bring-up left {:x}",
                b.baseline
            ));
        }
        Ok(())
    }
}

impl Book {
    fn client(&self, c: usize) -> &Client {
        self.clients[c].as_ref().expect("live")
    }
    fn client_mut(&mut self, c: usize) -> &mut Client {
        self.clients[c].as_mut().expect("live")
    }
    fn refused(&mut self, c: Option<usize>, e: Error) -> bool {
        if self.p.ended_told() == 0 {
            return false;
        }
        self.ended.get_or_insert(e);
        self.dead = true;
        // A ring judged hung, by whichever conversation waited on it.
        self.hung |= e.kind == ErrorKind::QueueTimeout;
        if let Some(c) = c {
            self.client_mut(c).cut = true;
        }
        true
    }
    /// The clients a step may act for.
    fn live(&self) -> Vec<usize> {
        (0..MAX_CLIENTS)
            .filter(|&c| self.clients[c].as_ref().is_some_and(|client| !client.cut))
            .collect()
    }

    /// The card has gone, which the host's bus tells it. No fence speaks
    /// for work any more, and nothing the card's memory reads as is known.
    fn observe_bus(&mut self) {
        if self.gone || !self.p.gone() {
            return;
        }
        let step = self.began.last().map_or(0, |&(_, step)| step);
        (self.dead, self.gone) = (true, true);
        self.pending.clear();
        self.written.clear();
        for queue in (self.clients.iter_mut().flatten()).flat_map(|client| &mut client.queues) {
            queue.seen = None;
        }
        self.log += &format!("{step}: the card is gone\n");
    }

    /// The host's interrupt half, as the kernel host's: when the card has
    /// raised an interrupt it reads the ring in batches, a bounded number of
    /// them, and the card may write more meanwhile.
    fn hear(&mut self, step: u64) -> Vec<u16> {
        const BATCH: usize = 16;
        let mut faulted = Vec::new();
        if !self.p.take_interrupt() {
            return Vec::new();
        }
        let mut events = [IrqEvent::default(); BATCH];
        for batch in 0..IH_RING_ENTRIES.div_ceil(BATCH) as u64 {
            let p = &self.p;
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
                    faulted.push((event.pasid, event.fault_va()));
                }
            }
            let lost = if drained.lost { ", some lost" } else { "" };
            self.log += &format!("{step}: interrupt read to {}{lost}\n", self.heard);
            if p.choose(What::Program("meanwhile", step << 8 | batch), 4) == 0 {
                p.run_gpu();
            }
        }
        for &(pasid, va) in &faulted {
            self.faulted(step, pasid, va);
        }
        faulted.into_iter().map(|(pasid, _)| pasid).collect()
    }
    /// The card reported a fault. Only a client's touch of what it does not hold faults, or the
    /// work of a cut client, whose tables the core was taking apart when the
    /// device ended.
    fn faulted(&mut self, step: u64, pasid: u16, va: u64) {
        let cut = (self.clients.iter().flatten()).any(|client| client.pasid == pasid && client.cut);
        if !cut && !self.touches.contains(&(pasid, va)) {
            self.broken.get_or_insert(format!(
                "the gpu faulted at {va:x} for pasid {pasid}, which no client touched there"
            ));
        }
        for client in self.clients.iter_mut().flatten() {
            client.faulted |= client.pasid == pasid;
        }
        self.log +=
            &format!("{step}: interrupt says the gpu faulted at {va:x} for pasid {pasid}\n");
    }

    fn reaches(&self) -> Vec<Reach> {
        self.p.gpu_may_reach()
    }

    fn invariants(&mut self, whole: &Whole, held: &mut Token<level::Whole>) -> Result<(), String> {
        if whole.ended() != self.ended.is_some() || whole.cause() != self.ended {
            return Err(format!(
                "refused with {:?}, the device keeps {:?} as what ended it",
                self.ended,
                whole.cause()
            ));
        }
        if let Some(broken) = &self.broken {
            return Err(broken.clone());
        }
        self.settle();
        // A free block is reached by no translation, a cut client's included.
        // Which blocks are free is asked of the core by taking them all.
        let mut free = vec![VramBlock(0); (whole.free_vram_bytes(held) / BLOCK_SIZE) as usize];
        if whole.alloc_blocks(held, &mut free, false).is_ok() {
            whole.free_blocks(held, &free);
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
        let p = &self.p;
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
            let root = client.root;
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
                    .graphics
                    .as_ref()
                    .map(|g| [("ring", g.ring), ("write pointer", g.wptr)]);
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
                    let now = queue.fence.read();
                    if now < seen || now > queue.submitted {
                        return Err(format!(
                            "client {c}'s fence went from {seen} to {now} with {} submitted",
                            queue.submitted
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
        if let Some(refused) = p.take_refused_detail()
            && !(refused.video_message.and_then(lane_of))
                .is_some_and(|lane| self.touched_video.contains(&lane))
        {
            return Err(format!(
                "the card refused what it was handed: {}",
                refused.why
            ));
        }
        // What the card reads of vram has been flushed to it.
        if let Some(at) = p.read_early() {
            return Err(format!(
                "the card read vram at {at:x}, which the driver had written and not yet flushed"
            ));
        }
        // Whatever the gpu may still translate, at its worst, is what the
        // space holds. A cut client's translations are why it is cut, and
        // a card that ended may keep what a conversation beside the end
        // gave back without flushing.
        for reach in self.reaches() {
            let whose = self.clients.iter().enumerate().find_map(|(c, client)| {
                let client = client.as_ref()?;
                client.walks(reach.by).then_some((c, client))
            });
            if whose.is_none() && self.dead {
                continue;
            }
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
                    }) || client.queues.iter().any(|q| {
                        q.graphics
                            .as_ref()
                            .is_some_and(|g| within(block_of(g.ring), g.block.offset()))
                    })
                }
                Target::Bus(bus) => {
                    (client.host_mems.iter())
                        .any(|h| h.holds(reach.va, bus, reach.len) && reach.write == h.writable)
                        || client.queues.iter().any(|q| {
                            let at = q.graphics.as_ref().map(|g| g.fence);
                            (at, q.fence.page().device_addr) == (Some(reach.va), bus)
                                && reach.len == PAGE_SIZE
                        })
                }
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
        let free = whole.free_vram_bytes(held);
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
    /// at the offsets `within` takes. One not yet known done may have
    /// written all the same, as a video job has until the ring is pumped.
    fn written_holds(&self, within: impl Fn(u64) -> bool) -> Result<(), String> {
        let p = &self.p;
        for (&at, &value) in self.written.iter().filter(|&(&at, _)| within(at)) {
            let now = p.client_read32(at);
            let landed = |by: &Pending| (by.at, by.value) == (at, now);
            if now != value && !self.pending.iter().any(landed) {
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
        self.observe_bus();
        let p = &self.p;
        let honest = (self.clients.iter().flatten())
            .filter(|client| !client.cut)
            .flat_map(|client| client.queues.iter())
            .filter(|queue| queue.seen.is_some());
        let fences: BTreeMap<u32, u64> = p.aside(|| {
            honest
                .map(|queue| (queue.lane, queue.fence.read()))
                .collect()
        });
        for pending in core::mem::take(&mut self.pending) {
            match fences.get(&pending.lane) {
                Some(&now) if now >= pending.seq => {
                    self.written.insert(pending.at, pending.value);
                }
                Some(_) => self.pending.push(pending),
                None => _ = self.written.remove(&pending.at),
            }
        }
    }

    fn finished(&self, hung: &[FenceWord]) -> Result<(), String> {
        if !self.dead {
            for (c, client) in self.clients.iter().enumerate() {
                let Some(client) = client.as_ref().filter(|client| !client.cut) else {
                    continue;
                };
                let speaks = |queue: &&Queue| {
                    queue.seen.is_some() && !queue.touched && !hung.contains(&queue.fence)
                };
                for queue in client.queues.iter().filter(speaks) {
                    let done = queue.fence.read();
                    if done != queue.submitted {
                        return Err(format!(
                            "client {c}'s queue on lane {} finished {done} of {} once the gpu ran",
                            queue.lane, queue.submitted
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

pub(super) fn run_until_closed(seed: u64, other: Option<(Which, u64)>) -> Result<World, String> {
    let world = World::new(seed, other);
    match world.pick("queues", 0, 4) {
        0 | 1 => {
            world.p.hold_queues();
            world.book.borrow_mut().queues_held = true;
            world.book.borrow_mut().log += "the queues run only when the gpu does\n";
        }
        2 => {
            world.p.eager_queues();
            world.book.borrow_mut().log += "the queues run as soon as they are rung\n";
        }
        _ => {}
    }
    let steps = 48 + world.pick("steps", 0, 144);
    for base in (0..steps).step_by(MAX_CLIENTS) {
        if world.book.borrow().dead {
            break;
        }
        let count = MAX_CLIENTS.min((steps - base) as usize);
        let mut kinds = [0; MAX_CLIENTS];
        let kinds = &mut kinds[..count];
        for (i, kind) in kinds.iter_mut().enumerate() {
            *kind = world.pick("step", base + i as u64, 36);
        }
        world.round(seed, base, count, async |c, step| {
            world.step(c, step, kinds).await
        })?;
        if !world.book.borrow().dead && world.pick("watch", base, 9) == 0 {
            let watch = steps + base;
            world
                .book
                .borrow_mut()
                .began
                .push((world.p.choices_made(), watch));
            let ms = 1 + world.pick("ms", base, u64::from(2 * HANG_MS)) as u32;
            block(&world.p, world.time(watch, ms));
            world.book.borrow_mut().observe_bus();
            block(&world.p, world.check())
                .map_err(|why| format!("watching at {watch}: {why}\n{}", world.log()))?;
        }
    }
    let drain = 2 * steps;
    block(&world.p, world.drain(drain))
        .map_err(|why| format!("draining: {why}\n{}", world.log()))?;
    world.round(seed, drain + 1, MAX_CLIENTS, async |c, step| {
        if world.sizes(c).is_some() {
            world.close(c, step).await;
        }
    })?;
    block(&world.p, world.idle(drain + 1 + MAX_CLIENTS as u64))
        .map_err(|why| format!("closing: {why}\n{}", world.log()))?;
    Ok(world)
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
    pub(super) fn shut_down(self) -> ShutDown {
        let p = self.p;
        let b = self.book.into_inner();
        if !p.gone() {
            p.assert_all_hardware_invariants();
        }
        let down = block(&p, self.card.shut_down(&p, &mut Token::root()));
        if down || p.gone() {
            for (_, (buf, _)) in b.held_dma {
                p.dma_free(buf);
            }
        }
        p.assert_never_violated();
        ShutDown {
            platform: p,
            log: b.log,
            down: if down {
                Ok(())
            } else {
                Err(String::from("shutdown failed"))
            },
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
                    let ran =
                        panic::catch_unwind(panic::AssertUnwindSafe(|| each(seed, one.is_some())));
                    if let Err(broken) =
                        ran.unwrap_or_else(|_| Err(String::from("the model panicked")))
                    {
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
    let b = world.book.borrow();
    if b.dead && !b.hung {
        return Err(format!(
            "a sound card's scheduler stopped answering\n{}",
            b.log
        ));
    }
    drop(b);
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

fn small_world() -> World {
    with_queue(Engine::Graphics)
}

fn with_queue(engine: Engine) -> World {
    let world = World::new(0, None);
    block(&world.p, async {
        world.open(0, 0).await;
        world.alloc(0, 1, 2, false).await;
        world.queue(0, 2, engine).await;
        world.write(0, 3, 0, 0, 0x0000_0003_1234_5678, 1);
        world.run_all(4).await;
        world.check().await.expect("a sound world");
    });
    world
}

fn held_world() -> World {
    let world = small_world();
    world.p.hold_queues();
    world.book.borrow_mut().queues_held = true;
    world.write(0, 4, 0, 0, 0x0000_0005_0bad_f00d, 1);
    world
}

impl World {
    fn change<T>(&self, f: impl FnOnce(&Whole, &mut Token<level::Whole>) -> T) -> T {
        let change = async |whole: Option<(&Whole, &mut Token<level::Whole>)>| {
            let (whole, held) = whole.unwrap();
            f(whole, held)
        };
        block(
            &self.p,
            self.card.look_still(&self.p, &mut Token::root(), change),
        )
    }
    fn ring_write(&self, word: u32, flush: bool) {
        let open = self.open_of(0);
        let (at, slot) = self
            .card
            .graphics(&mut Token::root(), &open, 0, |ring| {
                (ring.queue().ring_dword(32), ring.queue().slot)
            })
            .unwrap();
        let doorbell = (AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START + u32::from(slot)) << 1;
        self.p.vram_write32(at, word);
        if flush {
            self.card.flush_hdp(&self.p, &mut Token::root()).unwrap();
        }
        ring_doorbell(&self.p, doorbell, 48);
        self.p.run_gpu();
    }
    fn watch(&self, ms: u32) {
        block(
            &self.p,
            self.card.watch(
                &self.p,
                &mut Token::root(),
                &self.open_of(0),
                ms,
                |_, _, _| panic!("not hung"),
            ),
        )
        .unwrap();
    }
    fn write_bus(&self, bus: u64) {
        let va = block(
            &self.p,
            self.card.enter(
                &self.p,
                &mut Token::root(),
                Op::Map,
                &self.open_of(0),
                async |whole, _, held, room| {
                    whole
                        .map_bus(
                            &self.p,
                            held,
                            &mut room.space,
                            &[BusRun::new(bus, 1)],
                            PagePerms::Rwx,
                            MemType::Nc,
                        )
                        .await
                },
            ),
        )
        .unwrap();
        self.submit(0, 0, 0, va, &[0xdead_beef], 1).unwrap();
        self.p.run_gpu();
    }
}

/// Each invariant says no to the state it forbids, made here behind the
/// runner's back as a broken core would make it.
#[test]
fn each_invariant_refuses_what_it_forbids() {
    let broken = |world: &mut World, what: &str| {
        let said = block(&world.p, world.check()).expect_err(what);
        assert!(said.contains(what), "wanted `{what}`, got `{said}`");
    };

    // A block freed while it is still held: the next allocations are handed it again.
    let mut world = small_world();
    let at = world.book.get_mut().client(0).mems[0].blocks[1];
    world.change(|whole, held| whole.free_blocks(held, &[VramBlock::holding(at)]));
    for step in 0..8 {
        block(&world.p, world.alloc(0, step, 3, false));
    }
    broken(&mut world, "which is still held");

    // A mapping that outlives its unmap: the block is someone's again (the
    // host's here, so it is not free), and still mapped where it was.
    let mut world = small_world();
    let va = world.book.get_mut().client(0).mems[0].va;
    block(&world.p, world.free(0, 4, 0, true));
    let mut taken = [VramBlock(0); 2];
    world
        .change(|whole, held| whole.alloc_blocks(held, &mut taken, false))
        .unwrap();
    let again = block(
        &world.p,
        world.card.enter(
            &world.p,
            &mut Token::root(),
            Op::Map,
            &world.open_of(0),
            async |whole, _, held, room| {
                whole
                    .map(&world.p, held, &mut room.space, &taken[..1], MemType::Uc)
                    .await
            },
        ),
    );
    assert_eq!(again.ok(), Some(va), "the address is reused");
    broken(&mut world, "the gpu still sees");

    // An entry cleared with the translations left as they were: the gpu
    // still reaches the block, whatever the tables say.
    let mut world = small_world();
    let book = world.book.get_mut();
    let client = book.clients[0].as_mut().unwrap();
    let mem = client.mems.remove(0);
    Rc::get_mut(&mut client.open)
        .unwrap()
        .space()
        .unmap_blocks(&world.p, mem.va, 2)
        .unwrap();
    for (i, block) in mem.blocks.iter().enumerate() {
        client.stale.insert(mem.va + i as u64 * BLOCK_SIZE);
        book.held.remove(block);
    }
    book.written.clear();
    broken(&mut world, "may still reach");

    // Work rung in before it was flushed: a word written into the ring
    // past the last submission, and the doorbell told it is there.
    let mut world = small_world();
    let nop = (PACKET_TYPE3 << 30) | (14 << 16) | (PACKET3_NOP << 8);
    world.ring_write(nop, false);
    broken(&mut world, "not yet flushed");

    // A packet in a ring that the core would not have written.
    let mut world = small_world();
    world.ring_write(0x1234_5678, true);
    broken(&mut world, "from a ring");

    // A space that maps another block than it was given.
    let mut world = small_world();
    world.book.get_mut().client_mut(0).mems[0].blocks.swap(0, 1);
    broken(&mut world, "is given block");

    // A cut client may have let go of a block, never taken another.
    let mut world = small_world();
    let client = world.book.get_mut().client_mut(0);
    client.cut = true;
    client.mems[0].blocks.swap(0, 1);
    broken(&mut world, "is given block");

    // A block a cut client still reaches, freed.
    let mut world = small_world();
    let client = world.book.get_mut().client_mut(0);
    client.cut = true;
    let at = client.mems[0].blocks[1];
    world.change(|whole, held| whole.free_blocks(held, &[VramBlock::holding(at)]));
    broken(&mut world, "is free, and Process");

    let mut world = with_queue(Engine::Video);
    let at = world.book.get_mut().client(0).mems[0].blocks[1];
    world.change(|whole, held| whole.free_blocks(held, &[VramBlock::holding(at)]));
    broken(&mut world, "is free, and Video");

    let mut world = with_queue(Engine::Video);
    let client = world.book.get_mut().client_mut(0);
    let nothing = IndirectBuffer {
        va: client.mems[0].va + BLOCK_SIZE,
        dwords: 9,
    };
    world.send(0, 0, &[nothing]).unwrap();
    block(&world.p, world.run_all(6));
    broken(&mut world, "the card refused what it was handed");

    let mut world = with_queue(Engine::Video);
    block(&world.p, world.queue(0, 10, Engine::Video));
    let touched = world.book.get_mut().client(0).queues[0].lane;
    world.book.get_mut().touched_video.insert(touched);
    world.book.get_mut().client_mut(0).queues[0].touched = true;
    let nothing = IndirectBuffer {
        va: world.book.get_mut().client(0).mems[0].va + BLOCK_SIZE,
        dwords: 9,
    };
    world.send(0, 1, &[nothing]).unwrap();
    block(&world.p, world.run_all(12));
    broken(&mut world, "the card refused what it was handed");

    // A block handed to two mappings the host counted as one.
    let mut world = small_world();
    let at = world.book.get_mut().client(0).mems[0].blocks[0];
    world.book.get_mut().held.insert(at, 2);
    broken(&mut world, "blocks are held");

    // A word some other step changed.
    let mut world = small_world();
    let at = *world.book.get_mut().written.keys().next().unwrap();
    world.p.vram_write32(vram_at(at), 0);
    broken(&mut world, "was written");

    // A submission the fence says is done that never ran, as a core that
    // lost one would leave it.
    let mut world = small_world();
    world.write(0, 4, 0, 0, 0x0000_0009_0bad_f00d, 1);
    let queue = &world.book.get_mut().client(0).queues[0];
    let (fence, submitted) = (queue.fence, queue.submitted);
    fence.write(submitted);
    broken(&mut world, "was written");

    // An interrupt taken and its entries left in the ring.
    let mut world = small_world();
    world.p.take_interrupt();
    broken(&mut world, "no interrupt will say so");

    // An entry the card never wrote.
    let mut world = small_world();
    let ring = world.book.get_mut().irq.ring();
    world.p.vram_write32(ring.at(28), 7);
    world.interrupt(4);
    broken(&mut world, "which the card never wrote");

    // A reader that forgot how far it read.
    let mut world = small_world();
    let before = world.book.get_mut().irq;
    world.interrupt(4);
    world.book.get_mut().irq = before;
    world.write(0, 5, 0, 0, 0x0000_0004_0bad_f00d, 1);
    world.p.run_gpu();
    world.interrupt(6);
    broken(&mut world, "which it had read");

    // Honest work on memory the core took away behind the client's back.
    let mut world = small_world();
    let client = world.book.get_mut().client_mut(0);
    let va = client.mems[0].va;
    Rc::get_mut(&mut client.open)
        .unwrap()
        .space()
        .unmap_blocks(&world.p, va, 2)
        .unwrap();
    world.write(0, 4, 0, 0, 0x0000_0001_0bad_f00d, 1);
    world.p.run_gpu();
    world.interrupt(5);
    broken(&mut world, "which no client touched there");

    // A ring that overflowed with the flag held clear.
    let mut world = small_world();
    let p = &world.p;
    let cntl = world.change(|whole, _| whole.props().ips.reg_at(IH_RB_CNTL).unwrap());
    wreg32(
        p,
        cntl,
        IH_RB_CNTL_WPTR_OVERFLOW_CLEAR.set(rreg32(p, cntl), 1),
    );
    for i in 0..IH_RING_ENTRIES as u64 {
        world.write(0, 5, 0, 0, i << 32, 1);
        world.p.run_gpu();
    }
    world.interrupt(6);
    broken(&mut world, "said nothing of those between");

    // A fence past what was submitted, and one that went back.
    let mut world = small_world();
    let fence = world.book.get_mut().client(0).queues[0].fence;
    fence.write(9);
    broken(&mut world, "fence went from");
    fence.write(0);
    broken(&mut world, "fence went from");

    // A queue judged hung sooner than its work had stood, as a core that
    // counted time it was not told of would judge it.
    let mut world = held_world();
    world.watch(1);
    world.watch(HANG_MS - 1);
    block(&world.p, world.time(5, 1));
    broken(&mut world, "judged hung after");

    // A queue never judged hung, as a core that took a fence's flicker for
    // its work moving would leave it.
    let mut world = held_world();
    for step in 5..8 {
        block(&world.p, world.time(step, 2 * HANG_MS));
        let fence = world.book.get_mut().client(0).queues[0].fence;
        let done = fence.read();
        fence.write(done + 1);
        world.watch(1);
        fence.write(done);
    }
    broken(&mut world, "with work outstanding");

    // A host page freed while the card can still reach it.
    let mut world = small_world();
    let buf = world.p.dma_alloc(4096, 4096).unwrap();
    world.write_bus(buf.device_addr);
    world.p.dma_free(buf);
    broken(&mut world, "was freed while the card could still reach it");

    // A write by the gpu to a bus address no live dma memory backs.
    let mut world = small_world();
    world.write_bus(0x0000_000f_0000_0000);
    broken(&mut world, "which no live dma backs");
}
