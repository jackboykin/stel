//! Waiting, which the core never does.
//!
//! An operation that has to wait for the card is an `async fn`. Where it
//! would wait it says until when and gives way (`rest`); whoever runs it
//! (`run`) decides what waiting is, and comes back. So the core holds no
//! clock to sleep by and no thread to park: a kernel sleeps between two
//! steps, the model moves its time on or runs another client's step first.
//!
//! What may not wait is then plain to the compiler. A function that is not
//! `async` cannot, and neither can the closure a lock runs (`sync.rs`), as
//! `.await` is no expression there.
//!
//! `Rest` is the one future written by hand, and a future is polled only
//! here (`poll_to_end`, and `interleave` for the model), so none is polled again
//! once it has ended.

use core::cell::Cell;
use core::future::Future;
use core::pin::{Pin, pin};
use core::task::{Context, Poll, Waker};

use super::ledger::Wait;
use super::platform::{Driver, Platform};

/// A time in the platform's µs, or the key of one waiter.
#[derive(Clone, Copy)]
pub enum Until {
    Time(u64),
    Turn(usize),
}

#[derive(Default)]
pub struct Resume(Cell<Option<Until>>);

impl Resume {
    pub const fn new() -> Self {
        Self(Cell::new(None))
    }

    /// What the step just taken asked for. A step that asked for nothing
    /// reads as now.
    pub fn take(&self) -> Until {
        self.0.take().unwrap_or(Until::Time(0))
    }
}

struct Rest<'a> {
    resume: &'a Resume,
    at: Option<Until>,
}

impl Future for Rest<'_> {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        match self.at.take() {
            Some(at) => {
                self.resume.0.set(Some(at));
                Poll::Pending
            }
            None => Poll::Ready(()),
        }
    }
}

/// Give way once. Whoever drives comes back at `at` or sooner, so the
/// caller looks again rather than taking the time as passed.
pub async fn rest(p: &impl Platform, at: u64) {
    Rest {
        resume: p.resume(),
        at: Some(Until::Time(at)),
    }
    .await;
}

pub(super) async fn stand(p: &impl Platform, key: usize) {
    Rest {
        resume: p.resume(),
        at: Some(Until::Turn(key)),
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

/// Count changes before polling, so that a handoff between looking and
/// sleeping ends the wait at once.
pub fn run<T>(driver: &impl Driver, resume: &Resume, task: impl Future<Output = T>) -> T {
    let mut seen = driver.changes();
    poll_to_end(task, || {
        driver.wait(resume.take(), seen);
        seen = driver.changes();
    })
}

#[cfg(test)]
pub(super) fn drive<T>(task: impl Future<Output = T>, wait: impl FnMut()) -> T {
    poll_to_end(task, wait)
}

fn poll_to_end<T>(task: impl Future<Output = T>, mut wait: impl FnMut()) -> T {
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
/// the indices still running, says which of them steps next. This is how
/// the model plays several threads from a seed, since a task can only be
/// overtaken where it gives way.
#[cfg(any(test, feature = "mock"))]
pub fn interleave<'a>(
    tasks: impl IntoIterator<Item = impl Future<Output = ()> + 'a>,
    mut pick: impl FnMut(&[usize]) -> usize,
) {
    use std::boxed::Box;
    use std::vec::Vec;

    let mut tasks: Vec<_> = tasks.into_iter().map(Box::pin).collect();
    let mut running: Vec<_> = (0..tasks.len()).collect();
    let mut cx = Context::from_waker(Waker::noop());
    // Far more steps than tasks that move ever take: tasks that each wait
    // for another stop here rather than turn for ever.
    let mut steps = running.len().saturating_mul(1 << 20);
    while !running.is_empty() {
        let next = pick(&running) % running.len();
        if tasks[running[next]].as_mut().poll(&mut cx).is_ready() {
            running.swap_remove(next);
        }
        assert!(steps != 0, "tasks that never end");
        steps -= 1;
    }
}

#[cfg(test)]
mod tests {
    use std::boxed::Box;

    use super::super::card::level;
    use super::super::mock::MockPlatform;
    use super::super::sync::{Token, Turn};
    use super::*;

    #[test]
    fn dropping_waiters_in_the_middle_and_at_handoff_preserves_fifo() {
        let turn = Turn::<level::Space, ()>::new(());
        let p = MockPlatform::new(false, false);
        let mut free = Token::root();
        let held = drive(turn.take(&p, &mut free), || unreachable!());
        let mut tokens = [const { Token::root() }; 4];
        let [mut head, mut next, mut middle, mut last] =
            tokens.each_mut().map(|t| Box::pin(turn.take(&p, t)));
        let mut cx = Context::from_waker(Waker::noop());
        for task in [&mut head, &mut next, &mut middle, &mut last] {
            assert!(task.as_mut().poll(&mut cx).is_pending());
        }
        drop(middle);
        drop(held);
        drop(head);
        assert!(last.as_mut().poll(&mut cx).is_pending());
        assert!(next.as_mut().poll(&mut cx).is_ready());
        assert!(last.as_mut().poll(&mut cx).is_ready());
    }
}
