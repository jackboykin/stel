//! Events: one 64-bit word in device memory, 1 when set and 0 when reset.
//!
//! The host reads and writes the word directly; a command buffer sets or
//! resets it with an end-of-pipe write once all work before it is done
//! (correct for any source stage, if later than the stage asked for), and
//! waits for it with the command processor polling it. Each event takes
//! the smallest device allocation, a page; events are few.

use super::device::Device;
use super::handle::{dispatchable, drop_handle, handle, new_handle};
use super::memory::{Chunk, PAGE};
use super::vk_defs::{
    VK_EVENT_RESET, VK_EVENT_SET, VK_SUCCESS, VkAllocationCallbacks, VkDevice, VkEvent,
    VkEventCreateInfo, VkResult,
};

pub(crate) struct Event {
    word: Chunk,
}

impl Event {
    pub(crate) fn va(&self) -> u64 {
        self.word.va
    }

    /// What the host wrote before reaches the card first, then the word:
    /// write-combined, a later word may otherwise land before an earlier
    /// one, and work waiting on the event read what was not yet there.
    fn write(&self, dev: &Device, v: u64) {
        dev.queue().make_host_writes_visible();
        // SAFETY: the chunk holds the word; vram is written volatile.
        unsafe { self.word.cpu.cast::<u64>().write_volatile(v) };
        dev.queue().make_host_writes_visible();
    }

    fn read(&self) -> u64 {
        // SAFETY: as in `write`.
        unsafe { self.word.cpu.cast::<u64>().read_volatile() }
    }
}

pub(crate) unsafe extern "system" fn create_event(
    h: VkDevice,
    _info: *const VkEventCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkEvent,
) -> VkResult {
    // SAFETY: this driver's device.
    let dev = unsafe { dispatchable::<Device>(h) };
    match dev.alloc_uncached(8, PAGE) {
        Ok(word) => {
            let e = Event { word };
            e.write(dev, 0);
            // SAFETY: valid out pointer.
            unsafe { *out = new_handle(e) };
            VK_SUCCESS
        }
        Err(r) => r,
    }
}

pub(crate) unsafe extern "system" fn destroy_event(
    h: VkDevice,
    e: VkEvent,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's device and event, no longer in use.
    unsafe {
        if let Some(e) = drop_handle::<Event>(e) {
            dispatchable::<Device>(h).free(e.word);
        }
    }
}

pub(crate) unsafe extern "system" fn get_event_status(_h: VkDevice, e: VkEvent) -> VkResult {
    // SAFETY: this driver's event.
    match unsafe { handle::<Event>(e) }.read() {
        0 => VK_EVENT_RESET,
        _ => VK_EVENT_SET,
    }
}

pub(crate) unsafe extern "system" fn set_event(h: VkDevice, e: VkEvent) -> VkResult {
    // SAFETY: this driver's device and event.
    unsafe { handle::<Event>(e).write(dispatchable::<Device>(h), 1) };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn reset_event(h: VkDevice, e: VkEvent) -> VkResult {
    // SAFETY: as above.
    unsafe { handle::<Event>(e).write(dispatchable::<Device>(h), 0) };
    VK_SUCCESS
}
