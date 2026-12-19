//! Who may touch a part of the card, and in what order parts are taken.
//!
//! Two things keep a part to one task at a time, and they differ in what
//! the holder may do. A `Lock` keeps memory: it is held for the closure it
//! runs, which is not `async` and so cannot wait (`step.rs`). A `Turn`
//! keeps a conversation with the card, which is nothing but waits: it is
//! held across them, and those behind are served in the order they came.
//! So what a task can be kept from by a lock is a few instructions of
//! another's, and by a turn the card's own answer. A `Share` admits
//! consecutive readers together; none can pass a waiting writer.
//!
//! Each has a level, and the levels have one order (`order!`). A task
//! holds a `Token` of the last level it took; taking a part asks for the
//! token of an earlier level and lends it out for as long as the part is
//! held, handing back the part's own. Two tasks that each hold what the
//! other wants would have taken them in opposite orders, and one of the
//! two does not compile.
//!
//! Whoever has the whole (`&mut`) needs neither: `get_mut`.
//!
//! What may wait for nothing at all, the interrupt half above all, can
//! take neither, as a lock is waited for. It meets the tasks at a `Slot`,
//! where nobody waits for a writer: whoever finds one there is refused.
//!
//! Out of order:
//!
//! ```compile_fail,E0277
//! # use stel_core::sync::{Before, Free, Level, Lock, RawLock, Token};
//! # struct A; struct B;
//! # impl Level for A {} impl Level for B {}
//! # impl Before<A> for Free {} impl Before<B> for Free {} impl Before<B> for A {}
//! fn f<R: RawLock>(a: &Lock<A, u8, R>, b: &Lock<B, u8, R>, free: &mut Token<Free>) {
//!     b.with(free, |_, held| a.with(held, |_, _| ()));
//! }
//! ```
//!
//! With the token lent out:
//!
//! ```compile_fail,E0500,E0501
//! # use stel_core::sync::{Before, Free, Level, Lock, RawLock, Token};
//! # struct A; struct B;
//! # impl Level for A {} impl Level for B {}
//! # impl Before<A> for Free {} impl Before<B> for Free {} impl Before<B> for A {}
//! fn f<R: RawLock>(a: &Lock<A, u8, R>, b: &Lock<B, u8, R>, free: &mut Token<Free>) {
//!     a.with(free, |_, _| b.with(free, |_, _| ()));
//! }
//! ```
//!
//! Waiting under a lock:
//!
//! ```compile_fail,E0728
//! # use stel_core::sync::{Before, Free, Level, Lock, RawLock, Token};
//! # use stel_core::{platform::Platform, step};
//! # struct A;
//! # impl Level for A {}
//! # impl Before<A> for Free {}
//! async fn f<P: Platform, R: RawLock>(p: &P, a: &Lock<A, u8, R>, free: &mut Token<Free>) {
//!     a.with(free, |_, _| step::pause_us(p, 1).await);
//! }
//! ```
//!
//! Running a task to its end under a lock, which would wait where the
//! task does: an operation is handed a `Platform`, and only a `Host` waits.
//!
//! ```compile_fail,E0277
//! # use stel_core::sync::{Before, Free, Level, Lock, RawLock, Token};
//! # use stel_core::{platform::{Platform, block}, step};
//! # struct A;
//! # impl Level for A {}
//! # impl Before<A> for Free {}
//! fn f<P: Platform, R: RawLock>(p: &P, a: &Lock<A, u8, R>, free: &mut Token<Free>) {
//!     a.with(free, |_, _| block(p, step::pause_us(p, 1)));
//! }
//! ```
//!
//! Asking the host for what it may sleep to give, under a lock:
//!
//! ```compile_fail,E0277
//! # use stel_core::sync::{Before, Free, Level, Lock, RawLock, Token};
//! # use stel_core::{error::Error, platform::Platform};
//! # struct A;
//! # impl Level for A {}
//! # impl Before<A> for Free {}
//! fn f<P: Platform, R: RawLock>(p: &P, a: &Lock<A, u8, R>, free: &mut Token<Free>) {
//!     _ = a.with(free, |_, _| -> Result<(), Error> {
//!         p.scratch_free(p.scratch_alloc(64)?);
//!         Ok(())
//!     });
//! }
//! ```
//!
//! Sharing a held turn whose value cannot be shared:
//!
//! ```compile_fail,E0277
//! # use core::cell::Cell;
//! # use stel_core::sync::{Before, Free, Held, Level, RawLock};
//! # use stel_core::platform::Platform;
//! # struct A;
//! # impl Level for A {}
//! # impl Before<A> for Free {}
//! fn shared<T: Sync>(_: &T) {}
//! fn f<P: Platform + Sync, R: RawLock + Sync>(held: &Held<'_, P, A, Cell<u8>, R>) {
//!     shared(held);
//! }
//! ```
//!
//! And in order, which compiles:
//!
//! ```
//! # use stel_core::sync::{Before, Free, Level, Lock, RawLock, Token, Turn};
//! # use stel_core::{platform::Platform, step};
//! # struct A; struct B;
//! # impl Level for A {} impl Level for B {}
//! # impl Before<A> for Free {} impl Before<B> for Free {} impl Before<B> for A {}
//! async fn f<P: Platform, R: RawLock>(
//!     p: &P,
//!     a: &Turn<A, u8>,
//!     b: &Lock<B, u8, R>,
//!     free: &mut Token<Free>,
//! ) {
//!     let mut a = a.take(p, free).await;
//!     let (said, held) = a.parts();
//!     step::pause_us(p, 1).await;
//!     b.with(held, |heard, _| *heard = *said);
//! }
//! ```

use core::cell::{Cell, UnsafeCell};
use core::hint::spin_loop;
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicU32, Ordering};

use super::platform::{Driver, Platform};
use super::step;

/// A place in the order.
pub trait Level {}

/// `Self` comes before `L`: a task whose last-taken level is `Self` may
/// take `L`.
pub trait Before<L: Level>: Level {}

/// Before every level: what a task holds that has taken nothing.
pub struct Free;

impl Level for Free {}

/// Name the levels, first to last: each is a type, and each is `Before`
/// every one after it and after `Free`. `Level`, `Before` and `Free` are
/// in scope where it is written.
#[macro_export]
macro_rules! order {
    ($first:ident $(, $rest:ident)* $(,)?) => {
        pub struct $first;
        impl Level for $first {}
        impl Before<$first> for Free {}
        order!(@after $first $(, $rest)*);
        order!($($rest),*);
    };
    (@after $first:ident $(, $rest:ident)*) => {
        $(impl Before<$rest> for $first {})*
    };
    () => {};
}
pub use order;

/// That its task's last-taken level is `L`.
pub struct Token<L: Level>(PhantomData<fn() -> L>);

impl<L: Level> Token<L> {
    const fn made() -> Self {
        Self(PhantomData)
    }
}

/// Lend the entry's token. No second task can start on this driver until
/// the first has returned it.
pub fn enter<D: Driver, T>(driver: &mut D, task: impl FnOnce(&D, &mut Token<Free>) -> T) -> T {
    task(driver, &mut Token::made())
}

#[cfg(test)]
impl Token<Free> {
    pub(super) const fn root() -> Self {
        Self::made()
    }
}

/// A host's lock, for a few instructions.
///
/// # Safety
/// `locked` runs its closure exactly once, without failing or unwinding
/// on its own: dropping a waiter relies on it to unlink the waiter. Each
/// closure happens before the next one on the same lock.
pub unsafe trait RawLock {
    /// Make a lock at `at`.
    ///
    /// # Safety
    /// `at` is valid for writes, and the lock is used only there: what
    /// holds it does not move while it is shared.
    unsafe fn make(at: *mut Self);

    fn locked<U>(&self, f: impl FnOnce() -> U) -> U;
}

/// The lock of a host with one thread, which finds it free every time: a
/// task that takes a lock twice has broken the order, and stops here.
#[derive(Default)]
pub struct Solo(Cell<bool>);

// SAFETY: a second closure before the first returns is not begun.
unsafe impl RawLock for Solo {
    unsafe fn make(at: *mut Self) {
        // SAFETY: the caller's.
        unsafe { at.write(Self::default()) };
    }

    fn locked<U>(&self, f: impl FnOnce() -> U) -> U {
        assert!(!self.0.replace(true), "a lock taken while it is held");
        let out = f();
        self.0.set(false);
        out
    }
}

/// `T`, to one task at a time for as long as a closure runs.
pub struct Lock<L: Level, T, R: RawLock> {
    raw: R,
    value: UnsafeCell<T>,
    level: PhantomData<fn() -> L>,
}

// SAFETY: `with` gives `T` out only under the raw lock, so sharing the lock
// shares `T` no more than sending it from holder to holder does.
unsafe impl<L: Level, T: Send, R: RawLock + Sync> Sync for Lock<L, T, R> {}

impl<L: Level, T, R: RawLock> Lock<L, T, R> {
    /// Make a lock at `at`, and give the place of what it keeps, for the
    /// caller to fill there.
    ///
    /// # Safety
    /// As `RawLock::make`, and the place given is filled before the lock
    /// is used.
    pub unsafe fn make(at: *mut Self) -> *mut T {
        // SAFETY: the caller's; `level` has no bytes to write.
        unsafe {
            R::make(&raw mut (*at).raw);
            UnsafeCell::raw_get(&raw const (*at).value)
        }
    }

    /// Run `f` on what the lock keeps. It is handed the lock's own token,
    /// for what comes after.
    pub fn with<K: Before<L>, U>(
        &self,
        _held: &mut Token<K>,
        f: impl FnOnce(&mut T, &mut Token<L>) -> U,
    ) -> U {
        // SAFETY: the raw lock runs this closure alone, and `T` is reached
        // nowhere else while the lock is shared.
        (self.raw).locked(|| f(unsafe { &mut *self.value.get() }, &mut Token::made()))
    }

    pub fn get_mut(&mut self) -> &mut T {
        self.value.get_mut()
    }

    pub fn into_inner(self) -> T {
        self.value.into_inner()
    }
}

impl<L: Level, T> Lock<L, T, Solo> {
    pub fn new(value: T) -> Self {
        Self {
            raw: Solo::default(),
            value: UnsafeCell::new(value),
            level: PhantomData,
        }
    }
}

/// `T`, to one task at a time for as long as it keeps the turn, waits
/// included. Only the head of the line can take a free turn.
pub struct Turn<L: Level, T, R: RawLock = Solo> {
    raw: R,
    line: UnsafeCell<Line>,
    value: UnsafeCell<T>,
    level: PhantomData<fn() -> L>,
}

#[derive(Default)]
struct Line {
    taken: bool,
    readers: usize,
    first: *mut Links,
    last: *mut Links,
}

#[derive(Default)]
struct Links {
    read: bool,
    prev: *mut Links,
    next: *mut Links,
}

// SAFETY: the links live in pinned tasks. Only the line's lock touches them.
unsafe impl Send for Line {}

impl Line {
    fn admits(&self, read: bool) -> bool {
        // A forgotten guard still counts, even after its task is gone.
        !self.taken && (self.readers == 0 || (read && self.readers < usize::MAX))
    }

    fn wake(&self) -> Option<usize> {
        // SAFETY: under the lock a non-null head is still linked.
        let first = unsafe { self.first.as_ref() }?;
        self.admits(first.read).then_some(self.first.addr())
    }

    // SAFETY: `node` is in this line, under its lock.
    unsafe fn unlink(&mut self, node: *mut Links) {
        // SAFETY: both neighbours, if present, are still on the line.
        unsafe {
            let Links { prev, next, .. } = *node;
            if prev.is_null() {
                self.first = next;
            } else {
                (*prev).next = next;
            }
            if next.is_null() {
                self.last = prev;
            } else {
                (*next).prev = prev;
            }
        }
    }
}

struct Waiting<'a, P: Platform, L: Level, T, R: RawLock> {
    turn: &'a Turn<L, T, R>,
    p: &'a P,
    links: &'a UnsafeCell<Links>,
    queued: bool,
}

impl<P: Platform, L: Level, T, R: RawLock> Drop for Waiting<'_, P, L, T, R> {
    fn drop(&mut self) {
        if self.queued {
            let node = self.links.get();
            let wake = self.turn.line(|line| {
                let first = line.first == node;
                // SAFETY: only this task removes its node.
                unsafe { line.unlink(node) };
                if first { line.wake() } else { None }
            });
            if let Some(key) = wake {
                self.p.changed(key);
            }
        }
    }
}

// SAFETY: the raw lock protects the line. Only `Share` lets readers in,
// and only when no `Held` owns `T`.
unsafe impl<L: Level, T: Send, R: RawLock + Sync> Sync for Turn<L, T, R> {}

impl<L: Level, T> Turn<L, T> {
    pub fn new(value: T) -> Self {
        Self {
            raw: Solo::default(),
            line: UnsafeCell::default(),
            value: UnsafeCell::new(value),
            level: PhantomData,
        }
    }
}

impl<L: Level, T, R: RawLock> Turn<L, T, R> {
    fn line<U>(&self, f: impl FnOnce(&mut Line) -> U) -> U {
        // SAFETY: only inside this lock is the line touched.
        self.raw.locked(|| f(unsafe { &mut *self.line.get() }))
    }

    /// Make a turn at `at`, and give the place of what it keeps, for the
    /// caller to fill there: a value too large to pass through a stack.
    ///
    /// # Safety
    /// As `RawLock::make`, and the place given is filled before use.
    pub unsafe fn make(at: *mut Self) -> *mut T {
        // SAFETY: the caller's; `level` has no bytes to write.
        unsafe {
            R::make(&raw mut (*at).raw);
            (&raw mut (*at).line).write(UnsafeCell::default());
            UnsafeCell::raw_get(&raw const (*at).value)
        }
    }

    pub async fn take<'a, P: Platform, K: Before<L>>(
        &'a self,
        p: &'a P,
        _held: &'a mut Token<K>,
    ) -> Held<'a, P, L, T, R> {
        self.join(p, false).await;
        Held {
            turn: self,
            p,
            token: Token::made(),
            value: PhantomData,
        }
    }

    async fn join(&self, p: &impl Platform, read: bool) {
        let links = core::pin::pin!(UnsafeCell::new(Links {
            read,
            ..Links::default()
        }));
        let mut waiting = Waiting {
            turn: self,
            p,
            links: &links,
            queued: false,
        };
        let node = links.get();
        let mut wake = None;
        while !self.line(|line| {
            if line.admits(read) && (line.first.is_null() || line.first == node) {
                if waiting.queued {
                    // SAFETY: only this task removes its node.
                    unsafe { line.unlink(node) };
                    waiting.queued = false;
                }
                if read {
                    line.readers = line.readers.wrapping_add(1);
                    wake = line.wake();
                } else {
                    line.taken = true;
                }
                return true;
            }
            if !waiting.queued {
                // SAFETY: `links` lives in this pinned future. `waiting` borrows
                // it and unlinks it before it can die, even on cancellation.
                // The previous tail, if any, is still linked under this lock.
                unsafe {
                    (*node).prev = line.last;
                    if line.last.is_null() {
                        line.first = node;
                    } else {
                        (*line.last).next = node;
                    }
                }
                line.last = node;
                waiting.queued = true;
            }
            false
        }) {
            step::stand(p, node.addr()).await;
        }
        if let Some(key) = wake {
            p.changed(key);
        }
    }

    pub fn get_mut(&mut self) -> &mut T {
        self.value.get_mut()
    }

    pub fn into_inner(self) -> T {
        self.value.into_inner()
    }
}

/// The same line as a turn, but consecutive readers may see `T` together.
/// Sharing this turn shares `T` itself, hence the `PhantomData`.
pub struct Share<L: Level, T, R: RawLock = Solo>(Turn<L, T, R>, PhantomData<T>);

impl<L: Level, T> Share<L, T> {
    pub fn new(value: T) -> Self {
        Self(Turn::new(value), PhantomData)
    }
}

impl<L: Level, T, R: RawLock> Share<L, T, R> {
    /// # Safety
    /// As `Turn::make`.
    pub unsafe fn make(at: *mut Self) -> *mut T {
        // SAFETY: the caller's; `PhantomData` has no bytes to write.
        unsafe { Turn::make(&raw mut (*at).0) }
    }

    pub fn get_mut(&mut self) -> &mut T {
        self.0.get_mut()
    }

    pub async fn keep<'a, P: Platform, K: Before<L>>(
        &'a self,
        p: &'a P,
        held: &'a mut Token<K>,
    ) -> Held<'a, P, L, T, R> {
        self.0.take(p, held).await
    }

    pub async fn see<'a, P: Platform, K: Before<L>>(
        &'a self,
        p: &'a P,
        _held: &'a mut Token<K>,
    ) -> Seen<'a, P, L, T, R> {
        self.0.join(p, true).await;
        Seen {
            share: self,
            p,
            token: Token::made(),
        }
    }
}

pub struct Seen<'a, P: Platform, L: Level, T, R: RawLock = Solo> {
    share: &'a Share<L, T, R>,
    p: &'a P,
    token: Token<L>,
}

impl<P: Platform, L: Level, T, R: RawLock> Seen<'_, P, L, T, R> {
    pub fn parts(&mut self) -> (&T, &mut Token<L>) {
        // SAFETY: as `deref`.
        (unsafe { &*self.share.0.value.get() }, &mut self.token)
    }
}

impl<P: Platform, L: Level, T, R: RawLock> Deref for Seen<'_, P, L, T, R> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: no writer is admitted until the last reader leaves.
        unsafe { &*self.share.0.value.get() }
    }
}

impl<P: Platform, L: Level, T, R: RawLock> Drop for Seen<'_, P, L, T, R> {
    fn drop(&mut self) {
        let wake = self.share.0.line(|line| {
            let before = line.readers;
            line.readers = before.wrapping_sub(1);
            if before == 1 || before == usize::MAX {
                line.wake()
            } else {
                None
            }
        });
        if let Some(key) = wake {
            self.p.changed(key);
        }
    }
}

pub struct Held<'a, P: Platform, L: Level, T, R: RawLock = Solo> {
    turn: &'a Turn<L, T, R>,
    p: &'a P,
    token: Token<L>,
    /// It lends `T` out as `&mut T` does, and is sent and shared as one.
    value: PhantomData<&'a mut T>,
}

impl<P: Platform, L: Level, T, R: RawLock> Held<'_, P, L, T, R> {
    pub fn parts(&mut self) -> (&mut T, &mut Token<L>) {
        // SAFETY: as `deref_mut`.
        (unsafe { &mut *self.turn.value.get() }, &mut self.token)
    }
}

impl<P: Platform, L: Level, T, R: RawLock> Deref for Held<'_, P, L, T, R> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: this `Held` is the turn being served, and the only one.
        unsafe { &*self.turn.value.get() }
    }
}

impl<P: Platform, L: Level, T, R: RawLock> DerefMut for Held<'_, P, L, T, R> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as `deref`, and `self` is borrowed whole.
        unsafe { &mut *self.turn.value.get() }
    }
}

impl<P: Platform, L: Level, T, R: RawLock> Drop for Held<'_, P, L, T, R> {
    fn drop(&mut self) {
        let wake = self.turn.line(|line| {
            line.taken = false;
            line.wake()
        });
        if let Some(key) = wake {
            self.p.changed(key);
        }
    }
}

/// `T`, seen by readers together and had by a writer alone, with no lock:
/// a reader, or a writer that tries, is refused while a writer has it. A
/// writer that may wait (`write`) refuses readers from then on, and waits
/// only for those inside, who can do nothing there but read.
pub struct Slot<T> {
    /// The readers inside, and `WRITER` while a writer has it or waits.
    state: AtomicU32,
    value: UnsafeCell<T>,
}

const WRITER: u32 = 1 << 31;

// SAFETY: readers share `&T` from any thread, and a writer takes `&mut T`.
unsafe impl<T: Send + Sync> Sync for Slot<T> {}

impl<T> Slot<T> {
    pub const fn new(value: T) -> Self {
        Self {
            state: AtomicU32::new(0),
            value: UnsafeCell::new(value),
        }
    }

    pub fn read(&self) -> Option<Reading<'_, T>> {
        if self.state.fetch_add(1, Ordering::Acquire) & WRITER != 0 {
            self.state.fetch_sub(1, Ordering::Release);
            return None;
        }
        Some(Reading(self))
    }

    pub fn try_write(&self) -> Option<Writing<'_, T>> {
        (self.state)
            .compare_exchange(0, WRITER, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        Some(Writing(self))
    }

    pub fn write(&self) -> Writing<'_, T> {
        while self.state.fetch_or(WRITER, Ordering::Acquire) & WRITER != 0 {
            spin_loop();
        }
        while self.state.load(Ordering::Acquire) != WRITER {
            spin_loop();
        }
        Writing(self)
    }

    pub fn get_mut(&mut self) -> &mut T {
        self.value.get_mut()
    }
}

pub struct Reading<'a, T>(&'a Slot<T>);

impl<T> Deref for Reading<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: no writer has it until the last reader has left.
        unsafe { &*self.0.value.get() }
    }
}

impl<T> Drop for Reading<'_, T> {
    fn drop(&mut self) {
        self.0.state.fetch_sub(1, Ordering::Release);
    }
}

pub struct Writing<'a, T>(&'a Slot<T>);

impl<T> Deref for Writing<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: this writer has it, and nobody else.
        unsafe { &*self.0.value.get() }
    }
}

impl<T> DerefMut for Writing<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as `deref`, and `self` is borrowed whole.
        unsafe { &mut *self.0.value.get() }
    }
}

impl<T> Drop for Writing<'_, T> {
    fn drop(&mut self) {
        self.0.state.fetch_and(!WRITER, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::vec::Vec;

    use super::super::mock::MockPlatform;
    use super::*;

    order!(Outer, Inner);

    #[test]
    fn a_lock_hands_its_value_to_one_closure_and_its_token_to_the_next() {
        let outer = Lock::<Outer, _, Solo>::new(1u32);
        let inner = Lock::<Inner, _, Solo>::new(2u32);
        let mut free = Token::root();
        let sum = outer.with(&mut free, |a, held| {
            *a += 10;
            inner.with(held, |b, _| *a + *b)
        });
        assert_eq!(sum, 13);
        assert_eq!(outer.into_inner(), 11);
    }

    #[test]
    #[should_panic(expected = "a lock taken while it is held")]
    fn the_solo_lock_stops_a_task_that_takes_it_twice() {
        let lock = Lock::<Outer, _, Solo>::new(());
        lock.with(&mut Token::root(), |(), _| {
            lock.with(&mut Token::root(), |(), _| ())
        });
    }

    #[test]
    fn a_turn_is_kept_across_waits_and_served_in_the_order_asked() {
        for seed in 0..64u64 {
            let p = MockPlatform::new(false, false);
            let turn = Turn::<Outer, u32>::new(0);
            let served = RefCell::new(Vec::new());
            let asked = RefCell::new(Vec::new());
            let task = async |id: u32| {
                let mut free = Token::root();
                step::rest(&p, 0).await;
                asked.borrow_mut().push(id);
                let mut held = turn.take(&p, &mut free).await;
                served.borrow_mut().push(id);
                *held = id;
                for _ in 0..3 {
                    step::rest(&p, 0).await;
                    assert_eq!(*held, id, "another task wrote during the turn");
                }
            };
            let tasks = [task(1), task(2), task(3), task(4)];
            let mut step = 0;
            step::interleave(tasks, |_| {
                step += 1;
                super::super::mock::draw(seed, "turn", step) as usize
            });
            assert_eq!(*served.borrow(), *asked.borrow(), "seed {seed}");
            assert_eq!(served.borrow().len(), 4);
        }
    }

    #[test]
    fn a_slot_refuses_whoever_finds_a_writer_there() {
        let slot = Slot::new(1u32);
        {
            let (a, b) = (slot.read(), slot.read());
            assert_eq!(a.as_deref().zip(b.as_deref()), Some((&1, &1)));
            assert!(slot.try_write().is_none(), "written while read");
        }
        let mut written = slot.write();
        *written = 2;
        assert!(slot.read().is_none(), "read while written");
        assert!(slot.try_write().is_none(), "written by two");
        drop(written);
        assert_eq!(slot.try_write().as_deref(), Some(&2));
    }

    #[test]
    fn a_slot_read_on_one_thread_is_never_seen_half_written() {
        let slot = Slot::new([0u64; 32]);
        std::thread::scope(|threads| {
            let read = || {
                let mut seen = 0;
                while seen < 30_000 {
                    if let Some(words) = slot.read() {
                        assert!(words.iter().all(|&w| w == words[0]), "torn: {:?}", *words);
                        seen += 1;
                    }
                }
            };
            let readers: Vec<_> = (0..3).map(|_| threads.spawn(read)).collect();
            for n in 1.. {
                if readers.iter().all(|reader| reader.is_finished()) {
                    break;
                }
                *slot.write() = [n; 32];
            }
        });
    }

    #[test]
    fn a_share_is_seen_by_many_and_kept_by_one_alone() {
        let mut together = 0;
        for seed in 0..64u64 {
            let p = MockPlatform::new(false, false);
            let share = Share::<Outer, Cell<u32>>::new(Cell::new(0));
            let seeing = Cell::new(0u32);
            let most = Cell::new(0u32);
            let task = async |id: u32| {
                let mut free = Token::root();
                step::rest(&p, 0).await;
                if id.is_multiple_of(2) {
                    let kept = share.keep(&p, &mut free).await;
                    assert_eq!(seeing.get(), 0, "kept while seen");
                    kept.set(id);
                    step::rest(&p, 0).await;
                    assert_eq!(kept.get(), id, "another wrote while kept");
                } else {
                    let seen = share.see(&p, &mut free).await;
                    seeing.set(seeing.get() + 1);
                    most.set(most.get().max(seeing.get()));
                    let was = seen.get();
                    for _ in 0..3 {
                        step::rest(&p, 0).await;
                        assert_eq!(seen.get(), was, "written while seen");
                    }
                    seeing.set(seeing.get() - 1);
                }
            };
            let tasks = [task(1), task(2), task(3), task(4), task(5), task(6)];
            let mut step = 0;
            step::interleave(tasks, |_| {
                step += 1;
                super::super::mock::draw(seed, "share", step) as usize
            });
            assert_eq!(seeing.get(), 0);
            together += u32::from(most.get() > 1);
        }
        assert!(together > 0, "never seen by two at once");
    }
}
