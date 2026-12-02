//! Fences and semaphores over the queue's fence sequence numbers.
//!
//! A fence is the sequence number of the submission that signals it. A
//! semaphore, timeline or binary, is a list of (value, sequence number)
//! points plus the last value the host signalled: its value is the highest
//! of those whose submission has completed. Binary semaphores are timelines
//! whose every signal is the next value. A binary semaphore crosses a
//! process as a sync file: one exported is the host's file for the
//! submission that signals it, and one imported is waited out on the cpu.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use stel_core::error::ErrorKind;

use super::device::{Device, Queue};
use super::handle::{dispatchable, drop_handle, handle, new_handle};
use super::instance::find_in_chain;
use super::report;
use super::vk_defs::{
    VK_ERROR_FEATURE_NOT_PRESENT, VK_ERROR_INVALID_EXTERNAL_HANDLE, VK_ERROR_UNKNOWN,
    VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT, VK_FENCE_CREATE_SIGNALED_BIT, VK_NOT_READY,
    VK_SEMAPHORE_IMPORT_TEMPORARY_BIT, VK_SEMAPHORE_TYPE_TIMELINE,
    VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO, VK_SUCCESS, VK_TIMEOUT, VkAllocationCallbacks,
    VkBool32, VkDevice, VkExternalSemaphoreHandleTypeFlagBits, VkFence, VkFenceCreateInfo,
    VkImportSemaphoreFdInfoKHR, VkObjectType, VkPrivateDataSlot, VkPrivateDataSlotCreateInfo,
    VkResult, VkSemaphore, VkSemaphoreCreateInfo, VkSemaphoreGetFdInfoKHR, VkSemaphoreSignalInfo,
    VkSemaphoreTypeCreateInfo, VkSemaphoreWaitInfo,
};

pub(crate) struct Fence {
    queue: *const Queue,
    /// None when not submitted since creation or reset, and 0, which every
    /// queue has passed, for a fence created signalled.
    seq: Mutex<Option<u64>>,
}

// SAFETY: the queue outlives every fence made on its device.
unsafe impl Send for Fence {}
unsafe impl Sync for Fence {}

impl Fence {
    pub(crate) fn submitted(&self, seq: u64) {
        *self.seq() = Some(seq);
    }

    fn seq(&self) -> MutexGuard<'_, Option<u64>> {
        self.seq.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn queue(&self) -> &Queue {
        // SAFETY: see the Send impl.
        unsafe { &*self.queue }
    }

    fn signaled(&self) -> bool {
        let seq = *self.seq();
        seq.is_some_and(|s| self.queue().completed() >= s)
    }
}

pub(crate) struct Semaphore {
    queue: *const Queue,
    timeline: bool,
    state: Mutex<SemState>,
}

// SAFETY: as for Fence.
unsafe impl Send for Semaphore {}
unsafe impl Sync for Semaphore {}

#[derive(Default)]
struct SemState {
    host: u64,
    last: u64,
    points: Vec<(u64, u64)>,
}

impl Semaphore {
    fn queue(&self) -> &Queue {
        // SAFETY: as for Fence.
        unsafe { &*self.queue }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SemState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn value(&self) -> u64 {
        let done = self.queue().completed();
        let mut st = self.lock();
        let reached = st
            .points
            .iter()
            .filter(|p| p.1 <= done)
            .map(|p| p.0)
            .max()
            .unwrap_or(0);
        st.points.retain(|p| p.1 > done);
        st.host = st.host.max(reached);
        st.host
    }

    pub(crate) fn signal_at(&self, value: Option<u64>, seq: u64) {
        let mut st = self.lock();
        let v = if self.timeline {
            value.unwrap_or(0)
        } else {
            st.last + 1
        };
        st.last = st.last.max(v);
        st.points.push((v, seq));
    }

    /// A submission waits for `value` (the last signal if binary). The one
    /// queue runs in order, so a value an earlier submission signals is met;
    /// one only the host could signal later is not supported yet.
    pub(crate) fn gpu_wait(&self, value: Option<u64>) -> Result<(), VkResult> {
        let target = if self.timeline {
            value.unwrap_or(0)
        } else {
            self.lock().last
        };
        let current = self.value();
        let promised = self.lock().points.iter().any(|p| p.0 >= target);
        if current >= target || promised {
            return Ok(());
        }
        // A client that waits on the queue for a value the host signals later
        // will need the submission held back and released by that signal:
        // a deferred list on the queue, flushed from vkSignalSemaphore.
        eprintln!(
            "[stel-vk] a queue wait on a value only the host can signal is not supported yet"
        );
        Err(VK_ERROR_FEATURE_NOT_PRESENT)
    }

    fn point(&self, target: u64) -> Option<u64> {
        self.lock()
            .points
            .iter()
            .filter(|p| p.0 >= target)
            .map(|p| p.1)
            .min()
    }

    fn host_wait(&self, target: u64, deadline: Option<Instant>) -> Result<bool, VkResult> {
        loop {
            if self.value() >= target {
                return Ok(true);
            }
            let left = deadline.map(|d| d.saturating_duration_since(Instant::now()));
            if left == Some(Duration::ZERO) {
                return Ok(false);
            }
            match self.point(target) {
                Some(seq) => {
                    let ns = left.map_or(u64::MAX, |d| d.as_nanos() as u64);
                    if !self.queue().wait(seq, ns)? {
                        return Ok(false);
                    }
                }
                None => std::thread::sleep(Duration::from_micros(100)),
            }
        }
    }
}

/// # Safety
/// `h` is this driver's device.
unsafe fn queue_of(h: VkDevice) -> *const Queue {
    // SAFETY: per the contract above.
    unsafe { dispatchable::<Device>(h).queue() }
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
        *out = new_handle(Fence {
            queue: queue_of(h),
            seq: Mutex::new(signaled.then_some(0)),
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
        let f = unsafe { handle::<Fence>(*fences.add(i)) };
        *f.seq() = None;
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn get_fence_status(_h: VkDevice, f: VkFence) -> VkResult {
    // SAFETY: this driver's fence.
    if unsafe { handle::<Fence>(f) }.signaled() {
        VK_SUCCESS
    } else {
        VK_NOT_READY
    }
}

pub(crate) unsafe extern "system" fn wait_for_fences(
    _h: VkDevice,
    n: u32,
    fences: *const VkFence,
    wait_all: VkBool32,
    timeout_ns: u64,
) -> VkResult {
    // SAFETY: `fences` holds `n` of this driver's fences.
    let fences: Vec<&Fence> = (0..n as usize)
        .map(|i| &*unsafe { handle::<Fence>(*fences.add(i)) })
        .collect();
    let end = deadline(timeout_ns);
    loop {
        let done = fences.iter().filter(|f| f.signaled()).count();
        if (wait_all != 0 && done == fences.len()) || (wait_all == 0 && done > 0) {
            return VK_SUCCESS;
        }
        let left = end.map(|d| d.saturating_duration_since(Instant::now()));
        if left == Some(Duration::ZERO) {
            return VK_TIMEOUT;
        }
        // Sleep on the first unsignalled submitted fence; one never submitted
        // can only be waited out.
        let next = fences.iter().find_map(|f| f.seq().filter(|&s| s != 0));
        let ns = left.map_or(u64::MAX, |d| d.as_nanos() as u64);
        match next {
            Some(seq) => match fences[0].queue().wait(seq, ns) {
                Ok(_) => {}
                Err(r) => return r,
            },
            None => std::thread::sleep(
                left.unwrap_or(Duration::from_millis(1))
                    .min(Duration::from_millis(1)),
            ),
        }
    }
}

pub(crate) unsafe extern "system" fn create_semaphore(
    h: VkDevice,
    info: *const VkSemaphoreCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkSemaphore,
) -> VkResult {
    // SAFETY: this driver's device; valid info chain and out pointer.
    unsafe {
        let ty = find_in_chain(
            (*info).pNext as *mut _,
            VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO,
        )
        .map(|t| &*t.cast::<VkSemaphoreTypeCreateInfo>());
        let timeline = ty.is_some_and(|t| t.semaphoreType == VK_SEMAPHORE_TYPE_TIMELINE);
        let initial = ty.map_or(0, |t| t.initialValue);
        *out = new_handle(Semaphore {
            queue: queue_of(h),
            timeline,
            state: Mutex::new(SemState {
                host: initial,
                last: initial,
                points: Vec::new(),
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
    unsafe { *out = handle::<Semaphore>(s).value() };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn wait_semaphores(
    _h: VkDevice,
    info: *const VkSemaphoreWaitInfo,
    timeout_ns: u64,
) -> VkResult {
    // SAFETY: valid info naming this driver's semaphores.
    let info = unsafe { &*info };
    let end = deadline(timeout_ns);
    // VK_SEMAPHORE_WAIT_ANY_BIT
    let any = info.flags & 1 != 0;
    let all: Vec<(&Semaphore, u64)> = (0..info.semaphoreCount as usize)
        .map(|i| unsafe {
            (
                &*handle::<Semaphore>(*info.pSemaphores.add(i)),
                *info.pValues.add(i),
            )
        })
        .collect();
    if any {
        loop {
            if all.iter().any(|(s, v)| s.value() >= *v) {
                return VK_SUCCESS;
            }
            if end.is_some_and(|d| Instant::now() >= d) {
                return VK_TIMEOUT;
            }
            std::thread::sleep(Duration::from_micros(100));
        }
    }
    for (s, v) in all {
        match s.host_wait(v, end) {
            Ok(true) => {}
            Ok(false) => return VK_TIMEOUT,
            Err(r) => return r,
        }
    }
    VK_SUCCESS
}

pub(crate) const SYNC_FD: VkExternalSemaphoreHandleTypeFlagBits =
    VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT;

/// The payload goes out as the host's sync file for the submission that
/// signals it, a copy: the semaphore keeps no hold on it, and as a binary
/// semaphore's wait, the export changes nothing here, since the next signal
/// is the next value anyway. A payload with no submission still to come
/// goes out as a sync file of work the queue has finished, which reads
/// signalled: the spec allows `-1` for it (Vulkan 1.4.363,
/// `synchronization.adoc:5233-5238`, a note), but EGL hands `-1` on as a
/// failure. A host with no sync files (vfio) has the signal waited out
/// here and gives `-1`.
pub(crate) unsafe extern "system" fn get_semaphore_fd(
    _h: VkDevice,
    info: *const VkSemaphoreGetFdInfoKHR,
    fd: *mut i32,
) -> VkResult {
    // SAFETY: valid info naming this driver's semaphore; valid out pointer.
    unsafe {
        let s = handle::<Semaphore>((*info).semaphore);
        let last = s.lock().last;
        let pending = if s.value() < last {
            s.point(last)
        } else {
            None
        };
        let q = s.queue();
        let seq = pending.unwrap_or_else(|| q.completed());
        // Bound alone, so the card is free again for the wait below.
        let file = q.shared.card().sync_file(&q.handle, seq);
        match file {
            Ok(file) => {
                *fd = file as i32;
                VK_SUCCESS
            }
            Err(e) if e.kind == ErrorKind::Unsupported => match s.host_wait(last, None) {
                Ok(_) => {
                    *fd = -1;
                    VK_SUCCESS
                }
                Err(r) => r,
            },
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
        let i = &*info;
        if i.handleType != SYNC_FD || i.flags & VK_SEMAPHORE_IMPORT_TEMPORARY_BIT == 0 {
            return VK_ERROR_INVALID_EXTERNAL_HANDLE;
        }
        if i.fd >= 0
            && let Err(e) = dispatchable::<Device>(h)
                .shared
                .card()
                .wait_file(i.fd as u64)
        {
            report("waiting on an imported sync file", &e);
            return VK_ERROR_INVALID_EXTERNAL_HANDLE;
        }
        let mut st = handle::<Semaphore>(i.semaphore).lock();
        st.last += 1;
        st.host = st.last;
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn signal_semaphore(
    _h: VkDevice,
    info: *const VkSemaphoreSignalInfo,
) -> VkResult {
    // SAFETY: valid info naming this driver's semaphore.
    unsafe {
        let s = handle::<Semaphore>((*info).semaphore);
        let mut st = s.lock();
        st.host = st.host.max((*info).value);
        st.last = st.last.max((*info).value);
    }
    VK_SUCCESS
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
