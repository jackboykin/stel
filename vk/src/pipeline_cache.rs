//! Pipeline caches: objects with nothing in them yet. Their data is the
//! header Vulkan requires and no more, so merging caches changes nothing,
//! and initial data, ours or another device's, is not read.

use core::ffi::c_void;

use super::device::Device;
use super::handle::{dispatchable, drop_handle, handle, new_handle};
use super::physical::properties;
use super::vk_defs::{
    VK_INCOMPLETE, VK_PIPELINE_CACHE_HEADER_VERSION_ONE, VK_SUCCESS, VkAllocationCallbacks,
    VkDevice, VkPipelineCache, VkPipelineCacheCreateInfo, VkPipelineCacheHeaderVersionOne,
    VkResult,
};

pub(crate) struct PipelineCache {
    header: VkPipelineCacheHeaderVersionOne,
}

pub(crate) unsafe extern "system" fn create_pipeline_cache(
    h: VkDevice,
    _info: *const VkPipelineCacheCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkPipelineCache,
) -> VkResult {
    // SAFETY: this driver's device.
    let p = properties(&unsafe { dispatchable::<Device>(h) }.shared);
    let header = VkPipelineCacheHeaderVersionOne {
        headerSize: size_of::<VkPipelineCacheHeaderVersionOne>() as u32,
        headerVersion: VK_PIPELINE_CACHE_HEADER_VERSION_ONE,
        vendorID: p.vendorID,
        deviceID: p.deviceID,
        pipelineCacheUUID: p.pipelineCacheUUID,
    };
    // SAFETY: valid out pointer.
    unsafe { *out = new_handle(PipelineCache { header }) };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_pipeline_cache(
    _h: VkDevice,
    c: VkPipelineCache,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's cache, or null.
    unsafe { drop_handle::<PipelineCache>(c) };
}

pub(crate) unsafe extern "system" fn get_pipeline_cache_data(
    _h: VkDevice,
    c: VkPipelineCache,
    size: *mut usize,
    data: *mut c_void,
) -> VkResult {
    // SAFETY: this driver's cache; `data`, when given, holds `*size` bytes.
    unsafe {
        let header = &handle::<PipelineCache>(c).header;
        let bytes = header.headerSize as usize;
        if data.is_null() {
            *size = bytes;
            return VK_SUCCESS;
        }
        // The spec writes nothing when even the header does not fit.
        if *size < bytes {
            *size = 0;
            return VK_INCOMPLETE;
        }
        core::ptr::copy_nonoverlapping(
            (header as *const VkPipelineCacheHeaderVersionOne).cast(),
            data.cast::<u8>(),
            bytes,
        );
        *size = bytes;
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn merge_pipeline_caches(
    _h: VkDevice,
    _dst: VkPipelineCache,
    _n: u32,
    _src: *const VkPipelineCache,
) -> VkResult {
    VK_SUCCESS
}
