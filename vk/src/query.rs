//! Query pools, not built: creating one is refused, so no valid program
//! reaches the other commands, and each one that is reached anyway fails
//! the recording rather than letting a query read as answered.

use super::cmd::cb;
use super::vk_defs::{
    VK_ERROR_FEATURE_NOT_PRESENT, VkAllocationCallbacks, VkBuffer, VkCommandBuffer, VkDevice,
    VkDeviceSize, VkPipelineStageFlagBits, VkQueryControlFlags, VkQueryPool, VkQueryPoolCreateInfo,
    VkQueryResultFlags, VkResult,
};

pub(crate) unsafe extern "system" fn create_query_pool(
    _h: VkDevice,
    _info: *const VkQueryPoolCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    _out: *mut VkQueryPool,
) -> VkResult {
    VK_ERROR_FEATURE_NOT_PRESENT
}

pub(crate) unsafe extern "system" fn destroy_query_pool(
    _h: VkDevice,
    _pool: VkQueryPool,
    _alloc: *const VkAllocationCallbacks,
) {
}

pub(crate) unsafe extern "system" fn get_query_pool_results(
    _h: VkDevice,
    _pool: VkQueryPool,
    _first: u32,
    _count: u32,
    _size: usize,
    _data: *mut core::ffi::c_void,
    _stride: VkDeviceSize,
    _flags: VkQueryResultFlags,
) -> VkResult {
    VK_ERROR_FEATURE_NOT_PRESENT
}

/// # Safety
/// `h` is this driver's command buffer.
unsafe fn refuse(h: VkCommandBuffer) {
    // SAFETY: per the contract above.
    unsafe { cb(h) }.fail(VK_ERROR_FEATURE_NOT_PRESENT, "queries");
}

pub(crate) unsafe extern "system" fn cmd_begin_query(
    h: VkCommandBuffer,
    _pool: VkQueryPool,
    _query: u32,
    _flags: VkQueryControlFlags,
) {
    // SAFETY: this driver's command buffer.
    unsafe { refuse(h) }
}

pub(crate) unsafe extern "system" fn cmd_end_query(
    h: VkCommandBuffer,
    _pool: VkQueryPool,
    _query: u32,
) {
    // SAFETY: this driver's command buffer.
    unsafe { refuse(h) }
}

pub(crate) unsafe extern "system" fn cmd_begin_query_indexed(
    h: VkCommandBuffer,
    _pool: VkQueryPool,
    _query: u32,
    _flags: VkQueryControlFlags,
    _index: u32,
) {
    // SAFETY: this driver's command buffer.
    unsafe { refuse(h) }
}

pub(crate) unsafe extern "system" fn cmd_end_query_indexed(
    h: VkCommandBuffer,
    _pool: VkQueryPool,
    _query: u32,
    _index: u32,
) {
    // SAFETY: this driver's command buffer.
    unsafe { refuse(h) }
}

pub(crate) unsafe extern "system" fn cmd_reset_query_pool(
    h: VkCommandBuffer,
    _pool: VkQueryPool,
    _first: u32,
    _count: u32,
) {
    // SAFETY: this driver's command buffer.
    unsafe { refuse(h) }
}

pub(crate) unsafe extern "system" fn cmd_write_timestamp(
    h: VkCommandBuffer,
    _stage: VkPipelineStageFlagBits,
    _pool: VkQueryPool,
    _query: u32,
) {
    // SAFETY: this driver's command buffer.
    unsafe { refuse(h) }
}

pub(crate) unsafe extern "system" fn cmd_copy_query_pool_results(
    h: VkCommandBuffer,
    _pool: VkQueryPool,
    _first: u32,
    _count: u32,
    _dst: VkBuffer,
    _offset: VkDeviceSize,
    _stride: VkDeviceSize,
    _flags: VkQueryResultFlags,
) {
    // SAFETY: this driver's command buffer.
    unsafe { refuse(h) }
}
