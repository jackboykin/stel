//! Waiting, which the core never does.
//!
//! An operation that has to wait for the card is an `async fn`. Where it
//! would wait it says until when and gives way (`rest`); whoever runs it
//! (`drive`) decides what waiting is, and comes back. So the core holds no
//! clock to sleep by and no thread to park: a kernel sleeps between two
//! steps, the model moves its time on or runs another client's step first.
//!
//! What may not wait is then plain to the compiler. A function that is not
//! `async` cannot, and neither can the closure a lock runs (`sync.rs`), as
//! `.await` is no expression there.
//!
//! `Rest` is the one future written by hand, and a future is polled only
//! here (`drive`, and `interleave` for the model), so none is polled again
//! once it has ended.

use core::cell::Cell;
use core::future::Future;
use core::pin::{Pin, pin};
use core::task::{Context, Poll, Waker};

use super::ledger::Wait;
use super::platform::Platform;

/// Until when the task last stepped has nothing to do, in the platform's µs.
#[derive(Default)]
pub struct Resume(Cell<u64>);

impl Resume {
    /// Not before something changes: a turn given up, an interrupt.
    pub const CHANGE: u64 = u64::MAX;

    pub const fn new() -> Self {
        Self(Cell::new(0))
    }

    /// What the step just taken asked for. A step that asked for nothing
    /// reads as now.
    pub fn take(&self) -> u64 {
        self.0.take()
    }
}

struct Rest<'a> {
    resume: &'a Resume,
    at: Option<u64>,
}

impl Future for Rest<'_> {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        match self.at.take() {
            Some(at) => {
                self.resume.0.set(at);
                Poll::Pending
            }
            None => Poll::Ready(()),
        }
    }
}

/// Give way once. Whoever drives comes back at `at` or sooner, so the
/// caller looks again rather than taking the time as passed.
pub async fn rest(p: &impl Platform, at: u64) {
    let resume = p.resume();
    Rest {
        resume,
        at: Some(at),
    }
    .await;
}

pub async fn pause_until(p: &impl Platform, at: u64) {
    while p.now_us() < at {
        rest(p, at).await;
    }
}

pub async fn pause_us(p: &impl Platform, us: u32) {
    pause_until(p, p.now_us().saturating_add(us.into())).await;
}

/// Read until `done` or the budget is spent: what was read, as `Ok` if it
/// came.
pub fn until<P: Platform, T: Copy>(
    p: &P,
    wait: Wait,
    pace: (u32, u32),
    mut read: impl FnMut() -> T,
    done: impl Fn(T) -> bool,
) -> impl Future<Output = Result<T, T>> {
    until_async(p, wait, pace, async move || read(), done)
}

pub(crate) async fn until_async<P: Platform, T: Copy>(
    p: &P,
    wait: Wait,
    (every, budget): (u32, u32),
    mut read: impl AsyncFnMut() -> T,
    done: impl Fn(T) -> bool,
) -> Result<T, T> {
    let began = p.now_us();
    let deadline = began.saturating_add(u64::from(budget));
    let mut pause = 1u32;
    loop {
        let got = read().await;
        let now = p.now_us();
        let came = done(got);
        if came || now >= deadline {
            let waited = u32::try_from(now.saturating_sub(began)).unwrap_or(u32::MAX);
            p.ledger().waited(wait, waited, came);
            return if came { Ok(got) } else { Err(got) };
        }
        let next = now.saturating_add(u64::from(pause)).min(deadline);
        pause = pause.saturating_mul(2).min(every.max(1));
        pause_until(p, next).await;
    }
}

pub fn drive<T>(task: impl Future<Output = T>, mut wait: impl FnMut()) -> T {
    let mut task = pin!(task);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        match task.as_mut().poll(&mut cx) {
            Poll::Ready(out) => return out,
            Poll::Pending => wait(),
        }
    }
}

/// Run every task to its end, one step of one task at a time: `pick`, told
/// how many are still running, says which of them steps next. This is how
/// the model plays several threads from a seed, since a task can only be
/// overtaken where it gives way.
#[cfg(any(test, feature = "mock"))]
pub fn interleave<'a>(
    tasks: impl IntoIterator<Item = impl Future<Output = ()> + 'a>,
    mut pick: impl FnMut(usize) -> usize,
) {
    use std::boxed::Box;
    use std::vec::Vec;

    let mut running: Vec<Pin<Box<dyn Future<Output = ()> + 'a>>> = tasks
        .into_iter()
        .map(|task| Box::pin(task) as Pin<Box<dyn Future<Output = ()> + 'a>>)
        .collect();
    let mut cx = Context::from_waker(Waker::noop());
    // Far more steps than tasks that move ever take: tasks that each wait
    // for another stop here rather than turn for ever.
    let mut steps = running.len().saturating_mul(1 << 20);
    while !running.is_empty() {
        let next = pick(running.len()) % running.len();
        if running[next].as_mut().poll(&mut cx).is_ready() {
            drop(running.swap_remove(next));
        }
        assert!(steps != 0, "tasks that never end");
        steps -= 1;
    }
}
