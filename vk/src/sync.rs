//! Fences and semaphores, as places in a queue's work.
//!
//! A point is a queue and the number the card gave one of its
//! submissions, and is done when the queue's fence word has reached that
//! number. A fence is the point of the submission that signals it. A
//! semaphore, timeline or binary, is the highest value signalled whose
//! signal is done, and the points of the signals still to finish; a binary
//! one is a timeline whose every signal takes the next value. A point is
//! given when the card is handed the work, which is when the batch is
//! submitted or later (`device::Batch`), so a signal may have none yet.
//!
//! A binary semaphore crosses a process as a sync file: one exported is
//! the host's file for the submission that signals it, and one imported is
//! waited out on the cpu.

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use stel_core::error::ErrorKind;

use super::device::{Device, Queue};
use super::handle::{dispatchable, drop_handle, handle, new_handle};
use super::instance::find_in_chain;
use super::report;
use super::vk_defs::{
    VK_ERROR_INVALID_EXTERNAL_HANDLE, VK_ERROR_UNKNOWN,
    VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT, VK_FENCE_CREATE_SIGNALED_BIT, VK_NOT_READY,
    VK_SEMAPHORE_IMPORT_TEMPORARY_BIT, VK_SEMAPHORE_TYPE_TIMELINE, VK_SEMAPHORE_WAIT_ANY_BIT,
    VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO, VK_SUCCESS, VK_TIMEOUT, VkAllocationCallbacks,
    VkBool32, VkDevice, VkExternalSemaphoreHandleTypeFlagBits, VkFence, VkFenceCreateInfo,
    VkImportSemaphoreFdInfoKHR, VkObjectType, VkPrivateDataSlot, VkPrivateDataSlotCreateInfo,
    VkResult, VkSemaphore, VkSemaphoreCreateInfo, VkSemaphoreGetFdInfoKHR, VkSemaphoreSignalInfo,
    VkSemaphoreTypeCreateInfo, VkSemaphoreWaitInfo,
};

/// How long a sleep on one queue lasts when the wait can also end elsewhere.
const SLICE_NS: u64 = 1_000_000;

#[derive(Clone, Copy)]
pub(crate) struct Point {
    queue: *const Queue,
    seq: u64,
}

impl Point {
    pub(crate) fn new(queue: &Queue, seq: u64) -> Point {
        Point { queue, seq }
    }

    pub(crate) fn seq(&self) -> u64 {
        self.seq
    }

    fn queue(&self) -> &Queue {
        // SAFETY: a device's queues outlive the fences and semaphores made
        // on it, which are all that keep a point.
        unsafe { &*self.queue }
    }

    fn done(&self) -> bool {
        self.queue().completed() >= self.seq
    }
}

enum Lies {
    Done,
    At(Point),
    Unsent,
}

/// What a device's sleepers wake on when no queue has their work: a count
/// of the calls that may have given it one, or signalled it outright.
#[derive(Default)]
pub(crate) struct Turn {
    /// The count, and how many sleep on it.
    count: Mutex<(u64, u32)>,
    moved: Condvar,
}

impl Turn {
    fn count(&self) -> MutexGuard<'_, (u64, u32)> {
        self.count.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn now(&self) -> u64 {
        self.count().0
    }

    pub(crate) fn pass(&self) {
        let mut count = self.count();
        count.0 += 1;
        if count.1 > 0 {
            self.moved.notify_all();
        }
    }

    /// Sleep until the count is past `seen` or `left` runs out. A sleeper
    /// reads the count before it looks at what it waits for, so a call
    /// between the look and the sleep is not missed.
    pub(crate) fn wait(&self, seen: u64, left: Option<Duration>) {
        let mut count = self.count();
        if count.0 != seen {
            return;
        }
        count.1 += 1;
        let mut count = match left {
            None => self.moved.wait(count).unwrap_or_else(|e| e.into_inner()),
            Some(left) => {
                let woken = self.moved.wait_timeout(count, left);
                woken.unwrap_or_else(|e| e.into_inner()).0
            }
        };
        count.1 -= 1;
    }
}

fn wait(
    dev: &Device,
    n: usize,
    lies: &dyn Fn(usize) -> Lies,
    all: bool,
    end: Option<Instant>,
) -> VkResult {
    if !all {
        return wait_any(dev, n, lies, end);
    }
    for i in 0..n {
        let r = wait_any(dev, 1, &|_| lies(i), end);
        if r != VK_SUCCESS {
            return r;
        }
    }
    VK_SUCCESS
}

/// The sleep is on the earliest point, which is the first that can be done
/// when every wait is at a point of one queue. With a wait elsewhere it is
/// a slice long, and with no point at all it is for the device's turn.
fn wait_any(
    dev: &Device,
    n: usize,
    lies: &dyn Fn(usize) -> Lies,
    end: Option<Instant>,
) -> VkResult {
    if n == 0 {
        return VK_SUCCESS;
    }
    loop {
        let turn = dev.turn.now();
        let (mut first, mut alone) = (None::<Point>, true);
        for i in 0..n {
            match (lies(i), first) {
                (Lies::Done, _) => return VK_SUCCESS,
                (Lies::At(p), None) => first = Some(p),
                (Lies::At(p), Some(f)) if core::ptr::eq(p.queue, f.queue) => {
                    first = Some(if p.seq < f.seq { p } else { f });
                }
                (Lies::At(_) | Lies::Unsent, _) => alone = false,
            }
        }
        let left = end.map(|d| d.saturating_duration_since(Instant::now()));
        if left == Some(Duration::ZERO) {
            return VK_TIMEOUT;
        }
        let Some(p) = first else {
            dev.turn.wait(turn, left);
            continue;
        };
        let ns = left.map_or(u64::MAX, |d| d.as_nanos().min(u64::MAX as u128) as u64);
        let ns = if alone { ns } else { ns.min(SLICE_NS) };
        if let Err(r) = p.queue().wait(p.seq, ns) {
            return r;
        }
    }
}

pub(crate) struct Fence {
    at: Mutex<Option<Point>>,
}

impl Fence {
    pub(crate) fn set(&self, at: Option<Point>) {
        *self.at.lock().unwrap_or_else(|e| e.into_inner()) = at;
    }

    fn lies(&self) -> Lies {
        match *self.at.lock().unwrap_or_else(|e| e.into_inner()) {
            None => Lies::Unsent,
            Some(p) if p.done() => Lies::Done,
            Some(p) => Lies::At(p),
        }
    }
}

pub(crate) struct Semaphore {
    timeline: bool,
    state: Mutex<SemState>,
}

#[derive(Default)]
struct SemState {
    reached: u64,
    /// How many signals a binary semaphore has been given or promised: the
    /// value its latest takes, and the one a wait is for.
    signals: u64,
    points: Vec<(u64, Point)>,
}

impl Semaphore {
    fn settled(&self) -> MutexGuard<'_, SemState> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let SemState {
            reached, points, ..
        } = &mut *st;
        points.retain(|&(value, p)| {
            let done = p.done();
            if done {
                *reached = (*reached).max(value);
            }
            !done
        });
        st
    }

    pub(crate) fn awaited(&self, named: Option<u64>) -> u64 {
        if self.timeline {
            named.unwrap_or(0)
        } else {
            self.settled().signals
        }
    }

    pub(crate) fn promised(&self, named: Option<u64>) -> u64 {
        if self.timeline {
            return named.unwrap_or(0);
        }
        let mut st = self.settled();
        st.signals += 1;
        st.signals
    }

    pub(crate) fn sent(&self, value: u64, at: Point) {
        self.settled().points.push((value, at));
    }

    pub(crate) fn signal(&self, named: Option<u64>) {
        let value = self.promised(named);
        let mut st = self.settled();
        st.reached = st.reached.max(value);
    }

    /// Whether work given to `queue` now runs after `value` is signalled:
    /// it is done, or it is that queue's earlier work.
    pub(crate) fn met(&self, value: u64, queue: &Queue) -> bool {
        let st = self.settled();
        let earlier = |&(v, p): &(u64, Point)| v >= value && core::ptr::eq(p.queue, queue);
        st.reached >= value || st.points.iter().any(earlier)
    }

    fn lies(&self, value: u64) -> Lies {
        let st = self.settled();
        if st.reached >= value {
            return Lies::Done;
        }
        let sent = st.points.iter().filter(|p| p.0 >= value);
        sent.min_by_key(|p| p.0)
            .map_or(Lies::Unsent, |p| Lies::At(p.1))
    }
}

fn deadline(timeout_ns: u64) -> Option<Instant> {
    Instant::now().checked_add(Duration::from_nanos(timeout_ns))
}

pub(crate) unsafe extern "system" fn create_fence(
    h: VkDevice,
    info: *const VkFenceCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkFence,
) -> VkResult {
    // SAFETY: this driver's device; valid info and out pointer.
    unsafe {
        let signaled = (*info).flags & VK_FENCE_CREATE_SIGNALED_BIT != 0;
        let done = dispatchable::<Device>(h).queue().done();
        *out = new_handle(Fence {
            at: Mutex::new(signaled.then_some(done)),
        });
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_fence(
    _h: VkDevice,
    f: VkFence,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's fence.
    unsafe { drop_handle::<Fence>(f) };
}

pub(crate) unsafe extern "system" fn reset_fences(
    _h: VkDevice,
    n: u32,
    fences: *const VkFence,
) -> VkResult {
    for i in 0..n as usize {
        // SAFETY: `fences` holds `n` of this driver's fences.
        unsafe { handle::<Fence>(*fences.add(i)) }.set(None);
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn get_fence_status(_h: VkDevice, f: VkFence) -> VkResult {
    // SAFETY: this driver's fence.
    match unsafe { handle::<Fence>(f) }.lies() {
        Lies::Done => VK_SUCCESS,
        Lies::At(_) | Lies::Unsent => VK_NOT_READY,
    }
}

pub(crate) unsafe extern "system" fn wait_for_fences(
    h: VkDevice,
    n: u32,
    fences: *const VkFence,
    wait_all: VkBool32,
    timeout_ns: u64,
) -> VkResult {
    // SAFETY: this driver's device; `fences` holds `n` of its fences.
    let (dev, lies) = unsafe {
        let lies = move |i: usize| handle::<Fence>(*fences.add(i)).lies();
        (dispatchable::<Device>(h), lies)
    };
    wait(dev, n as usize, &lies, wait_all != 0, deadline(timeout_ns))
}

pub(crate) unsafe extern "system" fn create_semaphore(
    _h: VkDevice,
    info: *const VkSemaphoreCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkSemaphore,
) -> VkResult {
    // SAFETY: valid info chain and out pointer.
    unsafe {
        let ty = find_in_chain(
            (*info).pNext as *mut _,
            VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO,
        )
        .map(|t| &*t.cast::<VkSemaphoreTypeCreateInfo>());
        let timeline = ty.is_some_and(|t| t.semaphoreType == VK_SEMAPHORE_TYPE_TIMELINE);
        *out = new_handle(Semaphore {
            timeline,
            state: Mutex::new(SemState {
                reached: ty.map_or(0, |t| t.initialValue),
                ..SemState::default()
            }),
        });
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_semaphore(
    _h: VkDevice,
    s: VkSemaphore,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's semaphore.
    unsafe { drop_handle::<Semaphore>(s) };
}

pub(crate) unsafe extern "system" fn get_semaphore_counter_value(
    _h: VkDevice,
    s: VkSemaphore,
    out: *mut u64,
) -> VkResult {
    // SAFETY: this driver's semaphore; valid out pointer.
    unsafe { *out = handle::<Semaphore>(s).settled().reached };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn wait_semaphores(
    h: VkDevice,
    info: *const VkSemaphoreWaitInfo,
    timeout_ns: u64,
) -> VkResult {
    // SAFETY: this driver's device; valid info naming its semaphores, each
    // with its value.
    let (dev, info) = unsafe { (dispatchable::<Device>(h), &*info) };
    let lies = |i: usize| unsafe {
        handle::<Semaphore>(*info.pSemaphores.add(i)).lies(*info.pValues.add(i))
    };
    let all = info.flags & VK_SEMAPHORE_WAIT_ANY_BIT == 0;
    let n = info.semaphoreCount as usize;
    wait(dev, n, &lies, all, deadline(timeout_ns))
}

pub(crate) const SYNC_FD: VkExternalSemaphoreHandleTypeFlagBits =
    VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT;

/// The payload goes out as the host's sync file for the submission that
/// signals it, a copy: the semaphore keeps no hold on it, and as a binary
/// semaphore's wait, the export changes nothing here, since the next signal
/// is the next value anyway. A signal the card has not been given has no
/// file yet, and is waited for until it has. A payload with no submission
/// still to come goes out as a sync file of work the queue has finished,
/// which reads signalled: the spec allows `-1` for it (Vulkan 1.4.363,
/// `synchronization.adoc:5233-5238`, a note), but EGL hands `-1` on as a
/// failure. A host with no sync files (vfio) has the signal waited out
/// here and gives `-1`.
pub(crate) unsafe extern "system" fn get_semaphore_fd(
    h: VkDevice,
    info: *const VkSemaphoreGetFdInfoKHR,
    fd: *mut i32,
) -> VkResult {
    // SAFETY: this driver's device; valid info naming its semaphore; valid
    // out pointer.
    unsafe {
        let dev = dispatchable::<Device>(h);
        let s = handle::<Semaphore>((*info).semaphore);
        let latest = s.awaited(None);
        let at = loop {
            let turn = dev.turn.now();
            match s.lies(latest) {
                Lies::Done => break dev.queue().done(),
                Lies::At(p) => break p,
                Lies::Unsent => dev.turn.wait(turn, None),
            }
        };
        let q = at.queue();
        // Bound alone, so the card is free again for the wait below.
        let file = q.shared.card().sync_file(&q.handle, at.seq);
        match file {
            Ok(file) => {
                *fd = file as i32;
                VK_SUCCESS
            }
            Err(e) if e.kind == ErrorKind::Unsupported => {
                match wait(dev, 1, &|_| s.lies(latest), true, None) {
                    VK_SUCCESS => {
                        *fd = -1;
                        VK_SUCCESS
                    }
                    r => r,
                }
            }
            Err(e) => {
                report("exporting a sync file", &e);
                VK_ERROR_UNKNOWN
            }
        }
    }
}

/// A sync file's payload, imported temporarily, is waited out at once: a
/// sync file stands for work already submitted, which finishes without
/// anything this process does next. `-1` is a payload already signalled.
pub(crate) unsafe extern "system" fn import_semaphore_fd(
    h: VkDevice,
    info: *const VkImportSemaphoreFdInfoKHR,
) -> VkResult {
    // SAFETY: this driver's device; valid info naming its semaphore.
    unsafe {
        let (dev, i) = (dispatchable::<Device>(h), &*info);
        if i.handleType != SYNC_FD || i.flags & VK_SEMAPHORE_IMPORT_TEMPORARY_BIT == 0 {
            return VK_ERROR_INVALID_EXTERNAL_HANDLE;
        }
        if i.fd >= 0
            && let Err(e) = dev.shared.card().wait_file(i.fd as u64)
        {
            report("waiting on an imported sync file", &e);
            return VK_ERROR_INVALID_EXTERNAL_HANDLE;
        }
        handle::<Semaphore>(i.semaphore).signal(None);
        dev.turn.pass();
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn signal_semaphore(
    h: VkDevice,
    info: *const VkSemaphoreSignalInfo,
) -> VkResult {
    // SAFETY: this driver's device; valid info naming its semaphore.
    let (dev, s, value) = unsafe {
        let s = handle::<Semaphore>((*info).semaphore);
        (dispatchable::<Device>(h), s, (*info).value)
    };
    s.signal(Some(value));
    let queue = dev.queue();
    queue.pump(queue.held()).err().unwrap_or(VK_SUCCESS)
}

struct PrivateDataSlot {
    entries: Mutex<BTreeMap<(VkObjectType, u64), u64>>,
}

pub(crate) unsafe extern "system" fn create_private_data_slot(
    _h: VkDevice,
    _info: *const VkPrivateDataSlotCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkPrivateDataSlot,
) -> VkResult {
    // SAFETY: valid out pointer.
    unsafe {
        *out = new_handle(PrivateDataSlot {
            entries: Mutex::new(BTreeMap::new()),
        });
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_private_data_slot(
    _h: VkDevice,
    slot: VkPrivateDataSlot,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's slot.
    unsafe { drop_handle::<PrivateDataSlot>(slot) };
}

pub(crate) unsafe extern "system" fn set_private_data(
    _h: VkDevice,
    object_type: VkObjectType,
    object_handle: u64,
    slot: VkPrivateDataSlot,
    data: u64,
) -> VkResult {
    // SAFETY: this driver's slot.
    let s = unsafe { handle::<PrivateDataSlot>(slot) };
    s.entries
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert((object_type, object_handle), data);
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn get_private_data(
    _h: VkDevice,
    object_type: VkObjectType,
    object_handle: u64,
    slot: VkPrivateDataSlot,
    out: *mut u64,
) {
    // SAFETY: this driver's slot; valid out pointer.
    let s = unsafe { handle::<PrivateDataSlot>(slot) };
    let val = s
        .entries
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&(object_type, object_handle))
        .copied()
        .unwrap_or(0);
    // SAFETY: valid out pointer.
    unsafe { *out = val };
}
