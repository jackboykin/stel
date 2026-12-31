use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use stel_vk::cmd::CommandBuffer;
pub(crate) use stel_vk::device::Owned as Gpu;
use stel_vk::memory::Chunk;
use stel_vk::query::stamp;
use stel_vk::render::end_rendering_on;
use stel_vk::sync::{Point, now_ns};
use stel_vk::{File, Shared};

use crate::framebuffer::lock;
use crate::report;

pub(crate) fn open() -> Option<Arc<Gpu>> {
    static OPEN: Mutex<Weak<Gpu>> = Mutex::new(Weak::new());
    let mut open = lock(&OPEN);
    if let Some(gpu) = open.upgrade() {
        if !gpu.is_lost() {
            return Some(gpu);
        }
        gpu.end_queues();
    }
    // `stands` notices a reset, after which `open` makes a new one.
    let shared = Shared::open().and_then(|shared| match shared.stands() {
        true => Ok(shared),
        false => Shared::open(),
    });
    let shared = shared.map_err(|e| report(&format!("opening the card: {e}")));
    let gpu = Gpu::open(shared.ok()?).map_err(|r| report(&format!("no device: {r}")));
    let gpu = gpu.ok()?;
    *open = Arc::downgrade(&gpu);
    Some(gpu)
}

pub(crate) fn same_memory(a: &Gpu, b: &Gpu) -> bool {
    Arc::ptr_eq(&a.shared, &b.shared)
}

#[derive(Default)]
pub(crate) struct Live(Mutex<Option<Arc<Gpu>>>);

impl Live {
    pub(crate) fn open(&self) -> bool {
        *lock(&self.0) = open();
        self.get().is_some()
    }

    pub(crate) fn close(&self) {
        *lock(&self.0) = None;
    }

    pub(crate) fn get(&self) -> Option<Arc<Gpu>> {
        let mut held = lock(&self.0);
        if held.as_ref()?.is_lost() {
            *held = open();
        }
        held.clone()
    }
}

pub(crate) struct Mem {
    pub gpu: Arc<Gpu>,
    pub chunk: Chunk,
}

impl Drop for Mem {
    fn drop(&mut self) {
        self.gpu.free(self.chunk);
    }
}

impl Mem {
    pub(crate) fn of(gpu: &Arc<Gpu>, chunk: Chunk) -> Arc<Self> {
        let gpu = Arc::clone(gpu);
        Arc::new(Self { gpu, chunk })
    }

    pub(crate) fn new(gpu: &Arc<Gpu>, bytes: u64, align: u64) -> Option<Arc<Self>> {
        let chunk = gpu.alloc(bytes + 16, align.max(4096)).ok()?;
        Some(Self::of(gpu, chunk))
    }

    pub(crate) fn host(gpu: &Arc<Gpu>, bytes: u64) -> Option<Arc<Self>> {
        let chunk = gpu.alloc_host(bytes, 4096).ok()?;
        Some(Self::of(gpu, chunk))
    }

    pub(crate) fn words(gpu: &Arc<Gpu>, words: usize) -> Option<Arc<Self>> {
        let chunk = gpu.alloc_uncached(words as u64 * 8, 4096).ok()?;
        let mem = Self::of(gpu, chunk);
        (0..words).for_each(|i| mem.forget(i));
        Some(mem)
    }

    pub(crate) fn word_va(&self, i: usize) -> u64 {
        self.chunk.va + 8 * i as u64
    }

    pub(crate) fn word(&self, i: usize) -> Option<u64> {
        let mut bytes = [0; 8];
        bytes.copy_from_slice(&self.chunk.get(8 * i as u64, 8)?);
        Some(u64::from_le_bytes(bytes)).filter(|&w| w != 0)
    }

    fn forget(&self, i: usize) {
        self.chunk.put(8 * i as u64, &[0; 8]);
    }
}

const MOST_IN_FLIGHT: usize = 8;
pub(crate) const TICK_NS: u64 = 10;
const LONGEST_WAIT_NS: u64 = 100_000_000;

/// When a recording ends on the card, once it has been submitted.
pub(crate) type Run = OnceLock<Point>;

/// The card's clock in the cpu's time, which nothing reports. A recording
/// begins no earlier than it was submitted, so the smallest gap among the last
/// few is taken for the difference between the two.
struct Clock {
    began: Arc<Mem>,
    given: [u64; Self::KEPT],
}

impl Clock {
    const KEPT: usize = 2 * MOST_IN_FLIGHT;

    fn cpu_ns(&self, ticks: u64) -> Option<u64> {
        let ns = |ticks: u64| i128::from(ticks) * i128::from(TICK_NS);
        let apart = |(i, &given): (usize, &u64)| Some(i128::from(given) - ns(self.began.word(i)?));
        let apart = self.given.iter().enumerate().filter_map(apart).max()?;
        u64::try_from(ns(ticks) + apart).ok()
    }
}

pub(crate) struct Recorder {
    gpu: Arc<Gpu>,
    pub cb: Box<CommandBuffer>,
    pub serial: u64,
    begun: bool,
    waits: Vec<File>,
    run: Arc<Run>,
    in_flight: VecDeque<Box<CommandBuffer>>,
    pub last: Option<Point>,
    clock: Option<Clock>,
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.flush();
        self.finish();
    }
}

impl Recorder {
    pub(crate) fn new(gpu: Arc<Gpu>) -> Self {
        Self {
            cb: Box::new(CommandBuffer::owned(&gpu)),
            gpu,
            serial: 0,
            begun: false,
            waits: Vec::new(),
            run: Arc::default(),
            in_flight: VecDeque::new(),
            last: None,
            clock: None,
        }
    }

    pub(crate) fn hold<T: Send + Sync + 'static>(&mut self, x: &Arc<T>) {
        self.begin();
        self.cb.keep(x);
    }

    pub(crate) fn run(&self) -> Arc<Run> {
        Arc::clone(&self.run)
    }

    fn begin(&mut self) {
        if core::mem::replace(&mut self.begun, true) {
            return;
        }
        if let Some(clock) = &self.clock {
            let i = self.serial as usize % Clock::KEPT;
            clock.began.forget(i);
            self.cb.keep(&clock.began);
            stamp(&mut self.cb, [clock.began.word_va(i)]);
        }
    }

    pub(crate) fn keep_clock(&mut self) {
        if self.clock.is_none() {
            self.flush();
            self.clock = Mem::words(&self.gpu, Clock::KEPT).map(|began| Clock {
                began,
                given: [0; Clock::KEPT],
            });
        }
    }

    pub(crate) fn cpu_ns(&self, ticks: u64) -> Option<u64> {
        self.clock.as_ref()?.cpu_ns(ticks)
    }

    pub(crate) fn wait_for(&mut self, file: File) {
        self.waits.push(file);
    }

    pub(crate) fn abandon(&mut self) {
        self.cb.reset();
        self.waits.clear();
        self.run = Arc::default();
        self.begun = false;
    }

    pub(crate) fn end_rendering(&mut self) {
        if self.cb.state.rendering.is_some() {
            end_rendering_on(&mut self.cb);
        }
    }

    pub(crate) fn flush(&mut self) {
        if !self.begun {
            return;
        }
        self.end_rendering();
        self.cb.emit_full_barrier();
        // The card cannot wait for a sync file, and whoever made this one may
        // never signal it.
        let until = now_ns() + LONGEST_WAIT_NS;
        for file in self.waits.drain(..) {
            let left = until.saturating_sub(now_ns());
            match self.gpu.shared.wait_file(&file, left) {
                Ok(true) => {}
                Ok(false) => report("another's work took too long to wait for"),
                Err(e) => report(&format!("waiting for another's work: {e}")),
            }
        }
        if let Some(clock) = &mut self.clock {
            clock.given[self.serial as usize % Clock::KEPT] = now_ns();
        }
        let given = self.cb.end().and_then(|ended| {
            let queue = self.gpu.any_queue();
            queue.map_or(Ok(()), |q| q.submit_one(ended))
        });
        if let Err(r) = given
            && !self.gpu.is_lost()
        {
            report(&format!("submitting: {r}"));
        }
        let run = core::mem::take(&mut self.run);
        if let Some(at) = self.cb.point() {
            self.last = Some(*run.get_or_init(|| at));
        }
        for cb in &mut self.in_flight {
            match cb.point() {
                Some(p) if p.done() => cb.reset(),
                Some(_) => break,
                None => {}
            }
        }
        let first = self
            .in_flight
            .front()
            .is_some_and(|cb| cb.point().is_none());
        let mut next = match first || self.in_flight.len() == MOST_IN_FLIGHT {
            true => self.in_flight.pop_front(),
            false => None,
        }
        .unwrap_or_else(|| Box::new(CommandBuffer::owned(&self.gpu)));
        next.reset();
        self.in_flight
            .push_back(core::mem::replace(&mut self.cb, next));
        self.serial += 1;
        self.begun = false;
    }

    pub(crate) fn mark(&mut self) -> Option<Point> {
        if self.last.is_none() {
            self.begin();
        }
        self.flush();
        self.last
    }

    pub(crate) fn has_run_within(&mut self, n: u64, ns: u64) -> bool {
        if n == self.serial {
            self.flush();
        }
        let back = (self.serial - n) as usize;
        let sent = self.in_flight.len().checked_sub(back);
        let at = sent.and_then(|i| self.in_flight.get(i)?.point());
        at.is_none_or(|p| p.wait(ns).unwrap_or(true))
    }

    pub(crate) fn finish(&mut self) {
        self.in_flight.iter_mut().for_each(|cb| cb.reset());
    }
}
