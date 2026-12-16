//! More than one submission: batches that wait for semaphores and signal
//! them, fences, and the host's own signals and waits, in a seeded order.
//!
//! The oracle is the queue as the specification has it. Batches begin in
//! the order they were submitted, one begins only once every semaphore it
//! waits for is signalled, and it signals its own, and its submission's
//! fence, when its work is done. What the oracle has run the driver must
//! finish; what it has not, the driver must not have begun.

use std::collections::VecDeque;

use stel_vk_defs::{
    VK_NOT_READY, VK_SUCCESS, VK_TIMEOUT, VkBufferCopy, VkCommandBuffer, VkFence, VkResult,
    VkSemaphore,
};

use crate::seed::Seed;
use crate::vk::{self, Buffer, Command, Gpu};
use crate::{Listed, Verdict};

const CELLS: u64 = 6;
/// Longer than any work here takes: a wait that must end is given this.
const LONG_NS: u64 = 5_000_000_000;
/// Long enough to sleep: a wait that cannot end is given this, or nothing.
const SHORT_NS: u64 = 1_000_000;
/// Past every value a program reaches: the host's signal that lets go of
/// whatever a failed case left held.
const LET_GO: u64 = 1 << 32;

/// What signals a semaphore. A timeline the queue signals takes the host's
/// signals too, above the queue's.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Binary,
    Host,
    Queue,
}

#[derive(Clone, Copy, Debug)]
enum Work {
    Set { cell: u64, word: u32 },
    Copy { from: u64, to: u64 },
}

/// A semaphore is named by its index and goes with its value, which is 0
/// for a binary one.
#[derive(Clone, Debug, Default)]
struct Batch {
    waits: Vec<(usize, u64)>,
    work: Vec<Work>,
    signals: Vec<(usize, u64)>,
}

#[derive(Clone, Debug)]
enum Step {
    Submit {
        batches: Vec<Batch>,
        fence: Option<usize>,
    },
    /// The host's signal: from another thread after `aside` microseconds,
    /// while this one waits for what the signal lets finish.
    Signal {
        semaphore: usize,
        value: u64,
        aside: Option<u64>,
    },
    Reset {
        fences: Vec<usize>,
    },
    /// A wait that is patient is given time: all it needs when it must end,
    /// a little when it cannot.
    WaitFences {
        fences: Vec<usize>,
        all: bool,
        patient: bool,
    },
    WaitSemaphores {
        waits: Vec<(usize, u64)>,
        all: bool,
        patient: bool,
    },
    Look,
}

#[derive(Clone, Debug)]
struct World {
    kinds: Vec<Kind>,
    /// A timeline's value; 1 for a binary semaphore that is signalled.
    values: Vec<u64>,
    fences: Vec<bool>,
    cells: Vec<u32>,
    /// The batches not begun, each with the fence its end signals.
    held: VecDeque<(Batch, Option<usize>)>,
    ran: u64,
}

impl World {
    fn ready(&self, b: &Batch) -> bool {
        b.waits.iter().all(|&(s, value)| match self.kinds[s] {
            Kind::Binary => self.values[s] == 1,
            Kind::Host | Kind::Queue => self.values[s] >= value,
        })
    }

    fn begin(&mut self) -> bool {
        if !self.held.front().is_some_and(|(b, _)| self.ready(b)) {
            return false;
        }
        let Some((b, fence)) = self.held.pop_front() else {
            return false;
        };
        for &(s, _) in &b.waits {
            if self.kinds[s] == Kind::Binary {
                self.values[s] = 0;
            }
        }
        for w in &b.work {
            match *w {
                Work::Set { cell, word } => self.cells[cell as usize] = word,
                Work::Copy { from, to } => self.cells[to as usize] = self.cells[from as usize],
            }
        }
        for &(s, value) in &b.signals {
            self.values[s] = match self.kinds[s] {
                Kind::Binary => 1,
                Kind::Host | Kind::Queue => value,
            };
        }
        if let Some(f) = fence {
            self.fences[f] = true;
        }
        self.ran += 1;
        true
    }

    fn take(&mut self, step: &Step) {
        match step {
            Step::Submit { batches, fence } => {
                let last = batches.len().wrapping_sub(1);
                for (n, b) in batches.iter().enumerate() {
                    let fence = fence.filter(|_| n == last);
                    self.held.push_back((b.clone(), fence));
                }
                if let (true, Some(f)) = (batches.is_empty(), fence) {
                    self.fences[*f] = true;
                }
            }
            Step::Signal {
                semaphore, value, ..
            } => self.values[*semaphore] = *value,
            Step::Reset { fences } => {
                for &f in fences {
                    self.fences[f] = false;
                }
            }
            Step::WaitFences { .. } | Step::WaitSemaphores { .. } | Step::Look => {}
        }
    }

    fn apply(&mut self, step: &Step) {
        self.take(step);
        while self.begin() {}
    }

    fn fences_met(&self, fences: &[usize], all: bool) -> bool {
        let met = |f: &usize| self.fences[*f];
        if all {
            fences.iter().all(met)
        } else {
            fences.iter().any(met)
        }
    }

    fn values_met(&self, waits: &[(usize, u64)], all: bool) -> bool {
        let met = |w: &(usize, u64)| self.values[w.0] >= w.1;
        if all {
            waits.iter().all(met)
        } else {
            waits.iter().any(met)
        }
    }
}

struct Drawn {
    world: World,
    /// The highest value a timeline has been signalled or is to be.
    top: Vec<u64>,
    /// The highest value of a timeline that a batch waits for. One above
    /// `top` is the host's to signal.
    need: Vec<u64>,
    /// Whether a binary semaphore is signalled once all submitted has run.
    after: Vec<bool>,
    /// The fences a submission was given, until they are reset.
    busy: Vec<bool>,
}

fn pick(s: &mut Seed, n: usize) -> usize {
    s.below(n as u64) as usize
}

impl Drawn {
    /// A batch whose every wait is for a signal that will come. On a timeline
    /// that is one submitted before it or the host's, a value above all the
    /// queue is to give; the queue then gives that timeline no more until the
    /// host has, as a signal behind the wait would be held with it. A binary
    /// semaphore is signalled in `soon`, the world as the batches before
    /// leave it, with no batch held there waiting for it
    /// (`VUID-vkQueueSubmit-pWaitSemaphores-03238`).
    fn batch(&mut self, s: &mut Seed, soon: &World) -> Batch {
        let mut b = Batch::default();
        for _ in 0..s.below(3) {
            let sem = pick(s, self.top.len());
            if b.waits.iter().any(|w| w.0 == sem) {
                continue;
            }
            let waited = |(held, _): &(Batch, _)| held.waits.contains(&(sem, 0));
            match self.world.kinds[sem] {
                Kind::Binary if soon.values[sem] == 1 && !soon.held.iter().any(waited) => {
                    self.after[sem] = false;
                    b.waits.push((sem, 0));
                }
                Kind::Host | Kind::Queue => {
                    let value = s.below(self.top[sem] + 3) + 1;
                    self.need[sem] = self.need[sem].max(value);
                    b.waits.push((sem, value));
                }
                Kind::Binary => {}
            }
        }
        for _ in 0..s.below(3) {
            let (cell, other) = (s.below(CELLS), s.below(CELLS - 1));
            b.work.push(match s.below(2) {
                0 => Work::Set {
                    cell,
                    word: s.word(),
                },
                _ => Work::Copy {
                    from: (cell + 1 + other) % CELLS,
                    to: cell,
                },
            });
        }
        for _ in 0..s.below(3) {
            let sem = pick(s, self.top.len());
            if b.signals.iter().any(|g| g.0 == sem) {
                continue;
            }
            match self.world.kinds[sem] {
                Kind::Binary if !self.after[sem] => {
                    self.after[sem] = true;
                    b.signals.push((sem, 0));
                }
                Kind::Queue if self.need[sem] <= self.top[sem] => {
                    self.top[sem] += s.below(2) + 1;
                    b.signals.push((sem, self.top[sem]));
                }
                Kind::Binary | Kind::Host | Kind::Queue => {}
            }
        }
        b
    }

    fn submit(&mut self, s: &mut Seed) -> Option<Step> {
        let mut soon = self.world.clone();
        let mut batches = Vec::new();
        for _ in 0..s.below(4) {
            let b = self.batch(s, &soon);
            soon.held.push_back((b.clone(), None));
            while soon.begin() {}
            batches.push(b);
        }
        let free: Vec<usize> = (0..self.busy.len()).filter(|&f| !self.busy[f]).collect();
        let fence = (!free.is_empty() && s.below(2) == 0).then(|| free[pick(s, free.len())]);
        // A fence alone is signalled at once or after what is held, as the
        // driver likes, so it is given one only when nothing is held.
        if batches.is_empty() && (fence.is_none() || !self.world.held.is_empty()) {
            return None;
        }
        if let Some(f) = fence {
            self.busy[f] = true;
        }
        Some(Step::Submit { batches, fence })
    }

    /// The host's signal, which must be above the timeline's value and
    /// below every signal a batch still has to give: so on a timeline the
    /// queue signals, only when it has none to give.
    fn signal(&mut self, s: &mut Seed) -> Option<Step> {
        let sem = pick(s, self.top.len());
        let settled = self.world.values[sem] == self.top[sem];
        match self.world.kinds[sem] {
            Kind::Host => {}
            Kind::Queue if settled => {}
            Kind::Binary | Kind::Queue => return None,
        }
        self.top[sem] += s.below(2) + 1;
        let aside = [None, None, Some(0), Some(50), Some(300)][pick(s, 5)];
        Some(Step::Signal {
            semaphore: sem,
            value: self.top[sem],
            aside,
        })
    }

    fn wait(&mut self, s: &mut Seed) -> Option<Step> {
        let (all, patient) = (s.below(2) == 0, s.below(2) == 0);
        if s.below(2) == 0 {
            let mut fences: Vec<usize> = (0..self.busy.len()).filter(|_| s.below(2) == 0).collect();
            if fences.is_empty() {
                fences.extend((!self.busy.is_empty()).then(|| pick(s, self.busy.len())));
            }
            return (!fences.is_empty()).then_some(Step::WaitFences {
                fences,
                all,
                patient,
            });
        }
        let mut waits: Vec<(usize, u64)> = Vec::new();
        for _ in 0..s.below(3) + 1 {
            let sem = pick(s, self.top.len());
            if self.world.kinds[sem] != Kind::Binary && waits.iter().all(|w| w.0 != sem) {
                waits.push((sem, (self.world.values[sem] + s.below(4)).saturating_sub(1)));
            }
        }
        (!waits.is_empty()).then_some(Step::WaitSemaphores {
            waits,
            all,
            patient,
        })
    }

    fn reset(&mut self, s: &mut Seed) -> Option<Step> {
        let signalled = |f: &usize| self.world.fences[*f];
        let mut fences: Vec<usize> = (0..self.busy.len()).filter(signalled).collect();
        fences.retain(|_| s.below(3) != 0);
        for &f in &fences {
            self.busy[f] = false;
        }
        (!fences.is_empty()).then_some(Step::Reset { fences })
    }
}

/// The world a program begins in, and its steps. It ends with the host's
/// signals that meet every wait still unmet, so nothing is left held.
fn draw(s: &mut Seed) -> (World, Vec<Step>) {
    let kinds: Vec<Kind> = (0..s.below(4) + 1)
        .map(|_| [Kind::Binary, Kind::Host, Kind::Queue][pick(s, 3)])
        .collect();
    let values: Vec<u64> = kinds
        .iter()
        .map(|k| match k {
            Kind::Binary => 0,
            Kind::Host | Kind::Queue => [0, 0, 1, 7][pick(s, 4)],
        })
        .collect();
    let start = World {
        fences: vec![false; pick(s, 4)],
        cells: (0..CELLS).map(|_| s.word()).collect(),
        held: VecDeque::new(),
        ran: 0,
        values: values.clone(),
        kinds,
    };
    let mut d = Drawn {
        top: values,
        need: vec![0; start.kinds.len()],
        after: vec![false; start.kinds.len()],
        busy: vec![false; start.fences.len()],
        world: start.clone(),
    };
    let mut steps = Vec::new();
    for _ in 0..s.below(12) + 1 {
        let step = match s.below(10) {
            0..=4 => d.submit(s),
            5 | 6 => d.signal(s),
            7 => d.wait(s),
            8 => d.reset(s),
            _ => Some(Step::Look),
        };
        if let Some(step) = step {
            d.world.apply(&step);
            steps.push(step);
        }
    }
    let owed = |d: &Drawn| {
        (0..d.top.len()).find(|&s| d.need[s] > d.top[s] && d.world.values[s] == d.top[s])
    };
    while let Some(semaphore) = owed(&d) {
        d.top[semaphore] = d.need[semaphore];
        let step = Step::Signal {
            semaphore,
            value: d.top[semaphore],
            aside: None,
        };
        d.world.apply(&step);
        steps.push(step);
    }
    steps.push(Step::Look);
    (start, steps)
}

struct Live {
    semaphores: Vec<VkSemaphore>,
    fences: Vec<VkFence>,
    cells: Buffer,
    /// A timeline of the case's own: each batch signals it with how many
    /// batches were submitted up to it, so its value is how many are done.
    progress: VkSemaphore,
    submitted: u64,
    world: World,
}

/// What a step found wrong, if anything; an error is the driver refusing
/// what the case needs to go on.
type Found = Result<Option<String>, String>;

fn expect(what: &str, got: VkResult, want: VkResult) -> Option<String> {
    (got != want).then(|| format!("{what} answered VkResult {got}, not {want}"))
}

impl Live {
    fn new(gpu: &mut Gpu, start: &World) -> Result<Live, String> {
        let cells = gpu.buffer(CELLS as usize * 4)?;
        let bytes: Vec<u8> = start.cells.iter().flat_map(|w| w.to_le_bytes()).collect();
        gpu.write(cells, &bytes);
        let mut semaphores = Vec::new();
        for (kind, &value) in start.kinds.iter().zip(&start.values) {
            semaphores.push(gpu.semaphore((*kind != Kind::Binary).then_some(value))?);
        }
        let mut fences = Vec::new();
        for _ in &start.fences {
            fences.push(gpu.fence()?);
        }
        Ok(Live {
            semaphores,
            fences,
            cells,
            progress: gpu.semaphore(Some(0))?,
            submitted: 0,
            world: start.clone(),
        })
    }

    fn command(&self, w: &Work) -> Command {
        match *w {
            Work::Set { cell, word } => Command::Update {
                to: self.cells,
                at: cell * 4,
                data: word.to_le_bytes().to_vec(),
            },
            Work::Copy { from, to } => Command::Copy {
                from: self.cells,
                to: self.cells,
                regions: vec![VkBufferCopy {
                    srcOffset: from * 4,
                    dstOffset: to * 4,
                    size: 4,
                }],
            },
        }
    }

    fn submit(&mut self, gpu: &mut Gpu, batches: &[Batch], fence: Option<usize>) -> Found {
        struct OwnedBatch {
            waits: Vec<(VkSemaphore, u64)>,
            commands: Option<VkCommandBuffer>,
            signals: Vec<(VkSemaphore, u64)>,
        }
        let named = |list: &[(usize, u64)]| -> Vec<(VkSemaphore, u64)> {
            list.iter().map(|&(s, v)| (self.semaphores[s], v)).collect()
        };
        let mut lists = Vec::new();
        for b in batches {
            let commands: Vec<Command> = b.work.iter().map(|w| self.command(w)).collect();
            let commands = match commands.is_empty() {
                true => None,
                false => Some(gpu.recorded(&commands)?),
            };
            self.submitted += 1;
            let mut signals = named(&b.signals);
            signals.push((self.progress, self.submitted));
            lists.push(OwnedBatch {
                waits: named(&b.waits),
                commands,
                signals,
            });
        }
        let batches: Vec<vk::Batch> = lists
            .iter()
            .map(|b| vk::Batch {
                waits: &b.waits,
                commands: b.commands,
                signals: &b.signals,
            })
            .collect();
        let r = gpu.submit(&batches, fence.map(|f| self.fences[f]));
        Ok(expect("vkQueueSubmit", r, VK_SUCCESS))
    }

    fn signal(
        &self,
        gpu: &Gpu,
        step: &Step,
        semaphore: usize,
        value: u64,
        aside: Option<u64>,
    ) -> Found {
        let h = self.semaphores[semaphore];
        let mut next = self.world.clone();
        next.apply(step);
        let signalled = |f: &usize| next.fences[*f] && !self.world.fences[*f];
        let fences: Vec<VkFence> = (0..self.fences.len())
            .filter(signalled)
            .map(|f| self.fences[f])
            .collect();
        let (r, waited) = gpu.signal(h, value, aside, || match (aside, fences.is_empty()) {
            (None, _) => VK_SUCCESS,
            (Some(_), true) => gpu.wait_semaphores(&[(h, value)], true, LONG_NS),
            (Some(_), false) => gpu.wait_fences(&fences, true, LONG_NS),
        });
        let what = "the wait another thread's signal ends";
        Ok(expect("vkSignalSemaphore", r, VK_SUCCESS).or(expect(what, waited, VK_SUCCESS)))
    }

    fn look(&self, gpu: &Gpu) -> Found {
        let w = &self.world;
        let r = gpu.wait_semaphores(&[(self.progress, w.ran)], true, LONG_NS);
        if r != VK_SUCCESS {
            return Ok(Some(format!(
                "batch {} can run, and was not finished: VkResult {r}",
                w.ran
            )));
        }
        let done = gpu.value(self.progress)?;
        if done != w.ran {
            return Ok(Some(format!(
                "{done} batches are finished, and only {} could begin",
                w.ran
            )));
        }
        for (f, (&h, &signalled)) in self.fences.iter().zip(&w.fences).enumerate() {
            let waited = match signalled {
                true => gpu.wait_fences(&[h], true, LONG_NS),
                false => VK_SUCCESS,
            };
            let want = if signalled { VK_SUCCESS } else { VK_NOT_READY };
            let said = expect("the wait for a signalled fence", waited, VK_SUCCESS).or(expect(
                "vkGetFenceStatus",
                gpu.fence_status(h),
                want,
            ));
            if let Some(said) = said {
                return Ok(Some(format!("fence {f}: {said}")));
            }
        }
        for (s, (&h, &want)) in self.semaphores.iter().zip(&w.values).enumerate() {
            if w.kinds[s] == Kind::Binary {
                continue;
            }
            let r = gpu.wait_semaphores(&[(h, want)], true, LONG_NS);
            if let Some(said) = expect("the wait for a value reached", r, VK_SUCCESS) {
                return Ok(Some(format!("semaphore {s}: {said}")));
            }
            let got = gpu.value(h)?;
            if got != want {
                return Ok(Some(format!("semaphore {s} is at {got}, not {want}")));
            }
        }
        let got = gpu.read(self.cells);
        let got: Vec<u32> = (got.as_chunks().0.iter())
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        Ok((got != w.cells).then(|| format!("the cells are {got:x?}, not {:x?}", w.cells)))
    }

    fn glance(&self, gpu: &Gpu) -> Found {
        for (s, (&h, &most)) in self.semaphores.iter().zip(&self.world.values).enumerate() {
            if self.world.kinds[s] == Kind::Binary {
                continue;
            }
            let got = gpu.value(h)?;
            if got > most {
                return Ok(Some(format!("semaphore {s} is at {got}, past {most}")));
            }
            let r = gpu.wait_semaphores(&[(h, got)], true, 0);
            if let Some(said) = expect("a wait for the value it is at", r, VK_SUCCESS) {
                return Ok(Some(format!("semaphore {s}, at {got}: {said}")));
            }
        }
        Ok(None)
    }

    fn step(&mut self, gpu: &mut Gpu, step: &Step) -> Found {
        if let Some(found) = self.glance(gpu)? {
            return Ok(Some(found));
        }
        let wait = |met: bool, patient: bool| match (met, patient) {
            (_, false) => 0,
            (true, true) => LONG_NS,
            (false, true) => SHORT_NS,
        };
        let answer = |met: bool| if met { VK_SUCCESS } else { VK_TIMEOUT };
        let found = match step {
            Step::Submit { batches, fence } => self.submit(gpu, batches, *fence)?,
            Step::Signal {
                semaphore,
                value,
                aside,
            } => {
                // On a timeline the queue signals, the host's signal has to
                // find every one of the queue's given: finished, not begun.
                let settled = match self.world.kinds[*semaphore] {
                    Kind::Queue => self.look(gpu)?,
                    Kind::Binary | Kind::Host => None,
                };
                match settled {
                    Some(found) => Some(found),
                    None => self.signal(gpu, step, *semaphore, *value, *aside)?,
                }
            }
            Step::Reset { fences } => {
                let handles: Vec<VkFence> = fences.iter().map(|&f| self.fences[f]).collect();
                let reset = || expect("vkResetFences", gpu.reset_fences(&handles), VK_SUCCESS);
                self.look(gpu)?.or_else(reset)
            }
            Step::WaitFences {
                fences,
                all,
                patient,
            } => {
                let handles: Vec<VkFence> = fences.iter().map(|&f| self.fences[f]).collect();
                let met = self.world.fences_met(fences, *all);
                let waited = || gpu.wait_fences(&handles, *all, wait(met, *patient));
                self.look(gpu)?
                    .or_else(|| expect("vkWaitForFences", waited(), answer(met)))
            }
            Step::WaitSemaphores {
                waits,
                all,
                patient,
            } => {
                let named: Vec<(VkSemaphore, u64)> = (waits.iter())
                    .map(|&(s, v)| (self.semaphores[s], v))
                    .collect();
                let met = self.world.values_met(waits, *all);
                let waited = || gpu.wait_semaphores(&named, *all, wait(met, *patient));
                self.look(gpu)?
                    .or_else(|| expect("vkWaitSemaphores", waited(), answer(met)))
            }
            Step::Look => self.look(gpu)?,
        };
        self.world.apply(step);
        Ok(found)
    }

    fn let_go(&self, gpu: &Gpu) {
        for (&h, kind) in self.semaphores.iter().zip(&self.world.kinds) {
            if *kind == Kind::Host {
                gpu.signal(h, LET_GO, None, || ());
            }
        }
    }
}

pub(crate) fn cases(gpu: &Gpu) -> Listed {
    if !gpu.timelines() {
        let mut l = Listed::default();
        l.unoffered("no timeline semaphores".into());
        return l;
    }
    crate::numbered(2000, case)
}

fn case(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
    let (start, steps) = draw(&mut Seed::new(seed));
    let mut live = Live::new(gpu, &start)?;
    for (n, step) in steps.iter().enumerate() {
        let found = live.step(gpu, step).inspect_err(|_| live.let_go(gpu))?;
        if let Some(found) = found {
            live.let_go(gpu);
            return Ok(Verdict::Fail(format!(
                "step {n}, {step:?}: {found}; kinds {:?} from {:?}, program {steps:?}",
                start.kinds, start.values
            )));
        }
    }
    Ok(Verdict::Pass)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replay(start: &World, steps: &[Step]) -> World {
        let mut w = start.clone();
        for step in steps {
            match step {
                Step::Submit { batches, fence } => {
                    if let Some(f) = fence {
                        assert!(!w.fences[*f]);
                        assert!(w.held.iter().all(|(_, held)| held != &Some(*f)));
                    }
                    assert!(!batches.is_empty() || (fence.is_some() && w.held.is_empty()));
                    let mut soon = w.clone();
                    for b in batches {
                        for &(s, _) in &b.waits {
                            let waited = |(held, _): &(Batch, _)| held.waits.contains(&(s, 0));
                            let binary = soon.kinds[s] == Kind::Binary;
                            assert!(
                                !binary || (soon.values[s] == 1 && !soon.held.iter().any(waited))
                            );
                        }
                        soon.held.push_back((b.clone(), None));
                        while soon.begin() {}
                    }
                }
                Step::Signal {
                    semaphore, value, ..
                } => {
                    assert!(w.kinds[*semaphore] != Kind::Binary && *value > w.values[*semaphore]);
                    let later = w.held.iter().flat_map(|(b, _)| &b.signals);
                    assert!(later.filter(|g| g.0 == *semaphore).all(|g| g.1 > *value));
                }
                Step::Reset { fences } => assert!(fences.iter().all(|&f| w.fences[f])),
                Step::WaitFences { fences, .. } => assert!(!fences.is_empty()),
                Step::WaitSemaphores { waits, .. } => {
                    assert!(waits.iter().all(|x| w.kinds[x.0] != Kind::Binary));
                }
                Step::Look => {}
            }
            w.take(step);
            while let Some((b, _)) = w.held.front().filter(|(b, _)| w.ready(b)).cloned() {
                for &(s, value) in &b.signals {
                    match w.kinds[s] {
                        Kind::Binary => assert!(w.values[s] == 0 || b.waits.contains(&(s, 0))),
                        Kind::Host | Kind::Queue => assert!(value > w.values[s]),
                    }
                }
                for work in &b.work {
                    match *work {
                        Work::Set { cell, .. } => assert!(cell < CELLS),
                        Work::Copy { from, to } => assert!(from != to && from.max(to) < CELLS),
                    }
                }
                assert!(w.begin());
            }
        }
        w
    }

    #[test]
    fn drawn_programs_keep_to_valid_usage_and_leave_nothing_held() {
        let (mut held, mut asides) = (0, 0);
        for seed in 0..4000 {
            let (start, steps) = draw(&mut Seed::new(seed));
            let mut w = start.clone();
            for step in &steps {
                w.apply(step);
                held += !w.held.is_empty() as u32;
                asides += matches!(step, Step::Signal { aside: Some(_), .. }) as u32;
            }
            let end = replay(&start, &steps);
            assert!(end.held.is_empty(), "seed {seed}: {steps:?}");
            assert_eq!((end.ran, &end.cells), (w.ran, &w.cells));
        }
        assert!(held > 2000 && asides > 500, "{held} held, {asides} aside");
    }

    #[test]
    fn the_oracle_holds_a_batch_until_its_wait_is_met() {
        let mut w = World {
            kinds: vec![Kind::Host],
            values: vec![0],
            fences: vec![false],
            cells: vec![0; CELLS as usize],
            held: VecDeque::new(),
            ran: 0,
        };
        let waiting = Batch {
            waits: vec![(0, 2)],
            work: vec![Work::Set { cell: 1, word: 9 }],
            signals: vec![],
        };
        let behind = Batch {
            work: vec![Work::Copy { from: 1, to: 0 }],
            ..Batch::default()
        };
        w.apply(&Step::Submit {
            batches: vec![waiting, behind],
            fence: Some(0),
        });
        assert_eq!((w.ran, w.cells[0], w.fences[0]), (0, 0, false));
        let signal = |value| Step::Signal {
            semaphore: 0,
            value,
            aside: None,
        };
        w.apply(&signal(1));
        assert_eq!(w.ran, 0);
        w.apply(&signal(2));
        assert_eq!((w.ran, w.cells[0], w.fences[0]), (2, 9, true));
    }
}
