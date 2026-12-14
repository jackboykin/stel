//! Vulkan types, enumerants and commands the driver uses, and every format.
//!
//! Generated mechanically from Vulkan-Headers v1.4.363 (6802bb4733b63ed5efd3adb308a6c885ef180ea1)
//! `registry/vk.xml` and `registry/video.xml` by `tools/extract-vk/extract.py`;
//! layouts are checked against the same pin's `vulkan_core.h` and
//! `vulkan_wayland.h`.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

#![allow(non_camel_case_types, non_snake_case)]

use core::ffi::{c_char, c_void};
use core::mem::{offset_of, size_of};

/// # Safety
/// Every bit of `Self` may validly be zero.
pub unsafe trait Zeroed: Copy {}

pub fn zeroed<T: Zeroed>() -> T {
    // SAFETY: `T: Zeroed` guarantees all-zero is a valid bit pattern.
    unsafe { core::mem::zeroed() }
}

// SAFETY: all-zero is valid for primitive scalars, raw pointers, and arrays of `Zeroed`.
unsafe impl Zeroed for u8 {}
// SAFETY: primitive scalar.
unsafe impl Zeroed for u16 {}
// SAFETY: primitive scalar.
unsafe impl Zeroed for u32 {}
// SAFETY: primitive scalar.
unsafe impl Zeroed for u64 {}
// SAFETY: primitive scalar.
unsafe impl Zeroed for i8 {}
// SAFETY: primitive scalar.
unsafe impl Zeroed for i16 {}
// SAFETY: primitive scalar.
unsafe impl Zeroed for i32 {}
// SAFETY: primitive scalar.
unsafe impl Zeroed for i64 {}
// SAFETY: primitive scalar.
unsafe impl Zeroed for usize {}
// SAFETY: primitive scalar.
unsafe impl Zeroed for f32 {}
// SAFETY: primitive scalar.
unsafe impl Zeroed for f64 {}
// SAFETY: null is valid for raw pointers.
unsafe impl<T: ?Sized> Zeroed for *const T {}
// SAFETY: null is valid for raw pointers.
unsafe impl<T: ?Sized> Zeroed for *mut T {}
// SAFETY: an array of all-zero `Zeroed` elements is valid.
unsafe impl<T: Zeroed, const N: usize> Zeroed for [T; N] {}

pub const VK_MAX_PHYSICAL_DEVICE_NAME_SIZE: u32 = 256;
pub const VK_UUID_SIZE: u32 = 16;
pub const VK_LUID_SIZE: u32 = 8;
pub const VK_MAX_DEVICE_GROUP_SIZE: u32 = 32;
pub const VK_MAX_EXTENSION_NAME_SIZE: u32 = 256;
pub const VK_MAX_MEMORY_TYPES: u32 = 32;
pub const VK_MAX_MEMORY_HEAPS: u32 = 16;
pub const VK_WHOLE_SIZE: u64 = !0;
pub const VK_REMAINING_MIP_LEVELS: u32 = !0;
pub const VK_REMAINING_ARRAY_LAYERS: u32 = !0;
pub const VK_LOD_CLAMP_NONE: f32 = 1000.0;
pub const VK_QUEUE_FAMILY_IGNORED: u32 = !0;
pub const VK_ATTACHMENT_UNUSED: u32 = !0;
pub const VK_MAX_DRIVER_NAME_SIZE: u32 = 256;
pub const VK_MAX_DRIVER_INFO_SIZE: u32 = 256;
pub const VK_MAX_DESCRIPTION_SIZE: u32 = 256;
pub const VK_QUEUE_FAMILY_FOREIGN_EXT: u32 = !2;
pub const VK_MAX_VIDEO_AV1_REFERENCES_PER_FRAME_KHR: u32 = 7;
pub const VK_KHR_GET_PHYSICAL_DEVICE_PROPERTIES_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_get_physical_device_properties2";
pub const VK_KHR_GET_PHYSICAL_DEVICE_PROPERTIES_2_SPEC_VERSION: u32 = 2;
pub const VK_KHR_TIMELINE_SEMAPHORE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_timeline_semaphore";
pub const VK_KHR_TIMELINE_SEMAPHORE_SPEC_VERSION: u32 = 2;
pub const VK_KHR_MAINTENANCE_1_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_maintenance1";
pub const VK_KHR_MAINTENANCE_1_SPEC_VERSION: u32 = 2;
pub const VK_KHR_MAINTENANCE_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_maintenance2";
pub const VK_KHR_MAINTENANCE_2_SPEC_VERSION: u32 = 1;
pub const VK_KHR_MAINTENANCE_3_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_maintenance3";
pub const VK_KHR_MAINTENANCE_3_SPEC_VERSION: u32 = 1;
pub const VK_KHR_MAINTENANCE_5_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_maintenance5";
pub const VK_KHR_MAINTENANCE_5_SPEC_VERSION: u32 = 1;
pub const VK_KHR_DESCRIPTOR_UPDATE_TEMPLATE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_descriptor_update_template";
pub const VK_KHR_DESCRIPTOR_UPDATE_TEMPLATE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_CREATE_RENDERPASS_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_create_renderpass2";
pub const VK_KHR_CREATE_RENDERPASS_2_SPEC_VERSION: u32 = 1;
pub const VK_KHR_DEPTH_STENCIL_RESOLVE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_depth_stencil_resolve";
pub const VK_KHR_DEPTH_STENCIL_RESOLVE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_dynamic_rendering";
pub const VK_KHR_DYNAMIC_RENDERING_SPEC_VERSION: u32 = 1;
pub const VK_KHR_SYNCHRONIZATION_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_synchronization2";
pub const VK_KHR_SYNCHRONIZATION_2_SPEC_VERSION: u32 = 1;
pub const VK_EXT_PRIVATE_DATA_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_private_data";
pub const VK_EXT_PRIVATE_DATA_SPEC_VERSION: u32 = 1;
pub const VK_KHR_ROBUSTNESS_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_robustness2";
pub const VK_KHR_ROBUSTNESS_2_SPEC_VERSION: u32 = 1;
pub const VK_EXT_ROBUSTNESS_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_robustness2";
pub const VK_EXT_ROBUSTNESS_2_SPEC_VERSION: u32 = 1;
pub const VK_EXT_DEPTH_CLIP_ENABLE_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_depth_clip_enable";
pub const VK_EXT_DEPTH_CLIP_ENABLE_SPEC_VERSION: u32 = 1;
pub const VK_EXT_SCALAR_BLOCK_LAYOUT_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_scalar_block_layout";
pub const VK_EXT_SCALAR_BLOCK_LAYOUT_SPEC_VERSION: u32 = 1;
pub const VK_KHR_16BIT_STORAGE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_16bit_storage";
pub const VK_KHR_16BIT_STORAGE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_8BIT_STORAGE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_8bit_storage";
pub const VK_KHR_8BIT_STORAGE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_SHADER_FLOAT16_INT8_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_shader_float16_int8";
pub const VK_KHR_SHADER_FLOAT16_INT8_SPEC_VERSION: u32 = 1;
pub const VK_KHR_SHADER_INTEGER_DOT_PRODUCT_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_shader_integer_dot_product";
pub const VK_KHR_SHADER_INTEGER_DOT_PRODUCT_SPEC_VERSION: u32 = 1;
pub const VK_EXT_SUBGROUP_SIZE_CONTROL_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_subgroup_size_control";
pub const VK_EXT_SUBGROUP_SIZE_CONTROL_SPEC_VERSION: u32 = 2;
pub const VK_AMD_DEVICE_COHERENT_MEMORY_EXTENSION_NAME: &core::ffi::CStr = c"VK_AMD_device_coherent_memory";
pub const VK_AMD_DEVICE_COHERENT_MEMORY_SPEC_VERSION: u32 = 1;
pub const VK_KHR_COOPERATIVE_MATRIX_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_cooperative_matrix";
pub const VK_KHR_COOPERATIVE_MATRIX_SPEC_VERSION: u32 = 2;
pub const VK_EXT_CUSTOM_BORDER_COLOR_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_custom_border_color";
pub const VK_EXT_CUSTOM_BORDER_COLOR_SPEC_VERSION: u32 = 12;
pub const VK_EXT_LINE_RASTERIZATION_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_line_rasterization";
pub const VK_EXT_LINE_RASTERIZATION_SPEC_VERSION: u32 = 1;
pub const VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_vertex_attribute_divisor";
pub const VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_SPEC_VERSION: u32 = 3;
pub const VK_KHR_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_vertex_attribute_divisor";
pub const VK_KHR_VERTEX_ATTRIBUTE_DIVISOR_SPEC_VERSION: u32 = 1;
pub const VK_EXT_TRANSFORM_FEEDBACK_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_transform_feedback";
pub const VK_EXT_TRANSFORM_FEEDBACK_SPEC_VERSION: u32 = 1;
pub const VK_KHR_BIND_MEMORY_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_bind_memory2";
pub const VK_KHR_BIND_MEMORY_2_SPEC_VERSION: u32 = 1;
pub const VK_KHR_GET_MEMORY_REQUIREMENTS_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_get_memory_requirements2";
pub const VK_KHR_GET_MEMORY_REQUIREMENTS_2_SPEC_VERSION: u32 = 1;
pub const VK_KHR_DEDICATED_ALLOCATION_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_dedicated_allocation";
pub const VK_KHR_DEDICATED_ALLOCATION_SPEC_VERSION: u32 = 3;
pub const VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_image_format_list";
pub const VK_KHR_IMAGE_FORMAT_LIST_SPEC_VERSION: u32 = 1;
pub const VK_EXT_EXTENDED_DYNAMIC_STATE_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_extended_dynamic_state";
pub const VK_EXT_EXTENDED_DYNAMIC_STATE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_memory_capabilities";
pub const VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_MEMORY_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_memory";
pub const VK_KHR_EXTERNAL_MEMORY_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_memory_fd";
pub const VK_KHR_EXTERNAL_MEMORY_FD_SPEC_VERSION: u32 = 1;
pub const VK_KHR_MULTIVIEW_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_multiview";
pub const VK_KHR_MULTIVIEW_SPEC_VERSION: u32 = 1;
pub const VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_external_memory_dma_buf";
pub const VK_EXT_EXTERNAL_MEMORY_DMA_BUF_SPEC_VERSION: u32 = 1;
pub const VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_image_drm_format_modifier";
pub const VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_SPEC_VERSION: u32 = 2;
pub const VK_EXT_QUEUE_FAMILY_FOREIGN_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_queue_family_foreign";
pub const VK_EXT_QUEUE_FAMILY_FOREIGN_SPEC_VERSION: u32 = 1;
pub const VK_EXT_PHYSICAL_DEVICE_DRM_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_physical_device_drm";
pub const VK_EXT_PHYSICAL_DEVICE_DRM_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_SEMAPHORE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_semaphore";
pub const VK_KHR_EXTERNAL_SEMAPHORE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_SEMAPHORE_CAPABILITIES_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_semaphore_capabilities";
pub const VK_KHR_EXTERNAL_SEMAPHORE_CAPABILITIES_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_semaphore_fd";
pub const VK_KHR_EXTERNAL_SEMAPHORE_FD_SPEC_VERSION: u32 = 1;
pub const VK_KHR_SURFACE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_surface";
pub const VK_KHR_SURFACE_SPEC_VERSION: u32 = 25;
pub const VK_KHR_WAYLAND_SURFACE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_wayland_surface";
pub const VK_KHR_WAYLAND_SURFACE_SPEC_VERSION: u32 = 6;
pub const VK_KHR_SWAPCHAIN_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_swapchain";
pub const VK_KHR_SWAPCHAIN_SPEC_VERSION: u32 = 70;
pub const VK_EXT_SWAPCHAIN_COLOR_SPACE_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_swapchain_colorspace";
pub const VK_EXT_SWAPCHAIN_COLOR_SPACE_SPEC_VERSION: u32 = 5;
pub const VK_KHR_SWAPCHAIN_MUTABLE_FORMAT_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_swapchain_mutable_format";
pub const VK_KHR_SWAPCHAIN_MUTABLE_FORMAT_SPEC_VERSION: u32 = 1;
pub const VK_KHR_VIDEO_QUEUE_SPEC_VERSION: u32 = 8;
pub const VK_KHR_VIDEO_QUEUE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_video_queue";
pub const VK_KHR_VIDEO_DECODE_QUEUE_SPEC_VERSION: u32 = 8;
pub const VK_KHR_VIDEO_DECODE_QUEUE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_video_decode_queue";
pub const VK_KHR_VIDEO_DECODE_H264_SPEC_VERSION: u32 = 9;
pub const VK_KHR_VIDEO_DECODE_H264_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_video_decode_h264";
pub const STD_VIDEO_H264_CPB_CNT_LIST_SIZE: u32 = 32;
pub const STD_VIDEO_H264_SCALING_LIST_4X4_NUM_LISTS: u32 = 6;
pub const STD_VIDEO_H264_SCALING_LIST_4X4_NUM_ELEMENTS: u32 = 16;
pub const STD_VIDEO_H264_SCALING_LIST_8X8_NUM_LISTS: u32 = 6;
pub const STD_VIDEO_H264_SCALING_LIST_8X8_NUM_ELEMENTS: u32 = 64;
pub const STD_VIDEO_H264_MAX_NUM_LIST_REF: u32 = 32;
pub const STD_VIDEO_H264_MAX_CHROMA_PLANES: u32 = 2;
pub const STD_VIDEO_H264_NO_REFERENCE_PICTURE: u32 = 0xFF;
pub const VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_SPEC_VERSION: u32 = 4194304;
pub const VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_EXTENSION_NAME: &core::ffi::CStr = c"VK_STD_vulkan_video_codec_h264_decode";
pub const STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_LIST_SIZE: u32 = 2;
pub const VK_KHR_VIDEO_DECODE_AV1_SPEC_VERSION: u32 = 1;
pub const VK_KHR_VIDEO_DECODE_AV1_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_video_decode_av1";
pub const VK_STD_VULKAN_VIDEO_CODEC_AV1_DECODE_SPEC_VERSION: u32 = 4194304;
pub const VK_STD_VULKAN_VIDEO_CODEC_AV1_DECODE_EXTENSION_NAME: &core::ffi::CStr = c"VK_STD_vulkan_video_codec_av1_decode";
pub const STD_VIDEO_AV1_NUM_REF_FRAMES: u32 = 8;
pub const STD_VIDEO_AV1_REFS_PER_FRAME: u32 = 7;
pub const STD_VIDEO_AV1_TOTAL_REFS_PER_FRAME: u32 = 8;
pub const STD_VIDEO_AV1_MAX_TILE_COLS: u32 = 64;
pub const STD_VIDEO_AV1_MAX_TILE_ROWS: u32 = 64;
pub const STD_VIDEO_AV1_MAX_SEGMENTS: u32 = 8;
pub const STD_VIDEO_AV1_SEG_LVL_MAX: u32 = 8;
pub const STD_VIDEO_AV1_PRIMARY_REF_NONE: u32 = 7;
pub const STD_VIDEO_AV1_SELECT_INTEGER_MV: u32 = 2;
pub const STD_VIDEO_AV1_SELECT_SCREEN_CONTENT_TOOLS: u32 = 2;
pub const STD_VIDEO_AV1_SKIP_MODE_FRAMES: u32 = 2;
pub const STD_VIDEO_AV1_MAX_LOOP_FILTER_STRENGTHS: u32 = 4;
pub const STD_VIDEO_AV1_LOOP_FILTER_ADJUSTMENTS: u32 = 2;
pub const STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS: u32 = 8;
pub const STD_VIDEO_AV1_MAX_NUM_PLANES: u32 = 3;
pub const STD_VIDEO_AV1_GLOBAL_MOTION_PARAMS: u32 = 6;
pub const STD_VIDEO_AV1_MAX_NUM_Y_POINTS: u32 = 14;
pub const STD_VIDEO_AV1_MAX_NUM_CB_POINTS: u32 = 10;
pub const STD_VIDEO_AV1_MAX_NUM_CR_POINTS: u32 = 10;
pub const STD_VIDEO_AV1_MAX_NUM_POS_LUMA: u32 = 24;
pub const STD_VIDEO_AV1_MAX_NUM_POS_CHROMA: u32 = 25;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBaseOutStructure {
    pub sType: VkStructureType,
    pub pNext: *mut VkBaseOutStructure,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBaseOutStructure {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut VkBaseOutStructure>(); };
pub type VkDeviceAddress = u64;
pub type VkDeviceSize = u64;
pub type VkFlags = u32;
pub type VkBool32 = u32;
pub type VkResult = i32;
pub type VkStructureType = i32;
pub type VkInstance = *mut c_void;
pub type VkPhysicalDevice = *mut c_void;
pub type VkDevice = *mut c_void;
pub type VkQueue = *mut c_void;
pub type VkCommandBuffer = *mut c_void;
pub type VkDeviceMemory = u64;
pub type VkBuffer = u64;
pub type VkImage = u64;
pub type VkImageView = u64;
pub type VkCommandPool = u64;
pub type VkFence = u64;
pub type VkSemaphore = u64;
pub type VkShaderModule = u64;
pub type VkPipelineLayout = u64;
pub type VkPipeline = u64;
pub type VkPipelineCache = u64;
pub type VkDescriptorSetLayout = u64;
pub type VkDescriptorSet = u64;
pub type VkFormat = i32;
pub type VkImageType = i32;
pub type VkImageTiling = i32;
pub type VkImageLayout = i32;
pub type VkImageViewType = i32;
pub type VkComponentSwizzle = i32;
pub type VkSharingMode = i32;
pub type VkSampleCountFlagBits = u32;
pub type VkSampleCountFlags = u32;
pub type VkPhysicalDeviceType = i32;
pub type VkQueueFlagBits = u32;
pub type VkQueueFlags = u32;
pub type VkMemoryPropertyFlagBits = u32;
pub type VkMemoryPropertyFlags = u32;
pub type VkMemoryHeapFlagBits = u32;
pub type VkMemoryHeapFlags = u32;
pub type VkBufferUsageFlags = u32;
pub type VkBufferCreateFlags = u32;
pub type VkImageUsageFlags = u32;
pub type VkImageCreateFlags = u32;
pub type VkImageAspectFlags = u32;
pub type VkImageViewCreateFlags = u32;
pub type VkFormatFeatureFlags = u32;
pub type VkCommandPoolCreateFlags = u32;
pub type VkCommandPoolResetFlags = u32;
pub type VkCommandBufferLevel = i32;
pub type VkCommandBufferUsageFlags = u32;
pub type VkCommandBufferResetFlags = u32;
pub type VkFenceCreateFlagBits = u32;
pub type VkFenceCreateFlags = u32;
pub type VkSemaphoreCreateFlags = u32;
pub type VkSemaphoreType = i32;
pub type VkSemaphoreWaitFlags = u32;
pub type VkPipelineStageFlags = u32;
pub type VkAccessFlagBits = u32;
pub type VkAccessFlags = u32;
pub type VkDependencyFlags = u32;
pub type VkPipelineBindPoint = i32;
pub type VkShaderStageFlagBits = u32;
pub type VkShaderStageFlags = u32;
pub type VkShaderModuleCreateFlags = u32;
pub type VkPipelineLayoutCreateFlags = u32;
pub type VkPipelineCreateFlags = u32;
pub type VkPipelineShaderStageCreateFlags = u32;
pub type VkDescriptorSetLayoutCreateFlags = u32;
pub type VkDescriptorType = i32;
pub type VkInstanceCreateFlags = u32;
pub type VkDeviceCreateFlags = u32;
pub type VkDeviceQueueCreateFlags = u32;
pub type VkMemoryMapFlags = u32;
pub type VkRenderingFlags = u32;
pub type VkAttachmentLoadOp = i32;
pub type VkAttachmentStoreOp = i32;
pub type VkResolveModeFlagBits = u32;
pub type VkSystemAllocationScope = i32;
pub type VkInternalAllocationType = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkApplicationInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub pApplicationName: *const c_char,
    pub applicationVersion: u32,
    pub pEngineName: *const c_char,
    pub engineVersion: u32,
    pub apiVersion: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkApplicationInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<*const c_char>(); z::<u32>(); z::<*const c_char>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkInstanceCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkInstanceCreateFlags,
    pub pApplicationInfo: *const VkApplicationInfo,
    pub enabledLayerCount: u32,
    pub ppEnabledLayerNames: *const *const c_char,
    pub enabledExtensionCount: u32,
    pub ppEnabledExtensionNames: *const *const c_char,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkInstanceCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkInstanceCreateFlags>(); z::<*const VkApplicationInfo>(); z::<u32>(); z::<*const *const c_char>(); z::<u32>(); z::<*const *const c_char>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAllocationCallbacks {
    pub pUserData: *mut c_void,
    pub pfnAllocation: *const c_void,
    pub pfnReallocation: *const c_void,
    pub pfnFree: *const c_void,
    pub pfnInternalAllocation: *const c_void,
    pub pfnInternalFree: *const c_void,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkAllocationCallbacks {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<*mut c_void>(); z::<*const c_void>(); z::<*const c_void>(); z::<*const c_void>(); z::<*const c_void>(); z::<*const c_void>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExtensionProperties {
    pub extensionName: [c_char; VK_MAX_EXTENSION_NAME_SIZE as usize],
    pub specVersion: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExtensionProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<[c_char; VK_MAX_EXTENSION_NAME_SIZE as usize]>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceLimits {
    pub maxImageDimension1D: u32,
    pub maxImageDimension2D: u32,
    pub maxImageDimension3D: u32,
    pub maxImageDimensionCube: u32,
    pub maxImageArrayLayers: u32,
    pub maxTexelBufferElements: u32,
    pub maxUniformBufferRange: u32,
    pub maxStorageBufferRange: u32,
    pub maxPushConstantsSize: u32,
    pub maxMemoryAllocationCount: u32,
    pub maxSamplerAllocationCount: u32,
    pub bufferImageGranularity: u64,
    pub sparseAddressSpaceSize: u64,
    pub maxBoundDescriptorSets: u32,
    pub maxPerStageDescriptorSamplers: u32,
    pub maxPerStageDescriptorUniformBuffers: u32,
    pub maxPerStageDescriptorStorageBuffers: u32,
    pub maxPerStageDescriptorSampledImages: u32,
    pub maxPerStageDescriptorStorageImages: u32,
    pub maxPerStageDescriptorInputAttachments: u32,
    pub maxPerStageResources: u32,
    pub maxDescriptorSetSamplers: u32,
    pub maxDescriptorSetUniformBuffers: u32,
    pub maxDescriptorSetUniformBuffersDynamic: u32,
    pub maxDescriptorSetStorageBuffers: u32,
    pub maxDescriptorSetStorageBuffersDynamic: u32,
    pub maxDescriptorSetSampledImages: u32,
    pub maxDescriptorSetStorageImages: u32,
    pub maxDescriptorSetInputAttachments: u32,
    pub maxVertexInputAttributes: u32,
    pub maxVertexInputBindings: u32,
    pub maxVertexInputAttributeOffset: u32,
    pub maxVertexInputBindingStride: u32,
    pub maxVertexOutputComponents: u32,
    pub maxTessellationGenerationLevel: u32,
    pub maxTessellationPatchSize: u32,
    pub maxTessellationControlPerVertexInputComponents: u32,
    pub maxTessellationControlPerVertexOutputComponents: u32,
    pub maxTessellationControlPerPatchOutputComponents: u32,
    pub maxTessellationControlTotalOutputComponents: u32,
    pub maxTessellationEvaluationInputComponents: u32,
    pub maxTessellationEvaluationOutputComponents: u32,
    pub maxGeometryShaderInvocations: u32,
    pub maxGeometryInputComponents: u32,
    pub maxGeometryOutputComponents: u32,
    pub maxGeometryOutputVertices: u32,
    pub maxGeometryTotalOutputComponents: u32,
    pub maxFragmentInputComponents: u32,
    pub maxFragmentOutputAttachments: u32,
    pub maxFragmentDualSrcAttachments: u32,
    pub maxFragmentCombinedOutputResources: u32,
    pub maxComputeSharedMemorySize: u32,
    pub maxComputeWorkGroupCount: [u32; 3],
    pub maxComputeWorkGroupInvocations: u32,
    pub maxComputeWorkGroupSize: [u32; 3],
    pub subPixelPrecisionBits: u32,
    pub subTexelPrecisionBits: u32,
    pub mipmapPrecisionBits: u32,
    pub maxDrawIndexedIndexValue: u32,
    pub maxDrawIndirectCount: u32,
    pub maxSamplerLodBias: f32,
    pub maxSamplerAnisotropy: f32,
    pub maxViewports: u32,
    pub maxViewportDimensions: [u32; 2],
    pub viewportBoundsRange: [f32; 2],
    pub viewportSubPixelBits: u32,
    pub minMemoryMapAlignment: usize,
    pub minTexelBufferOffsetAlignment: u64,
    pub minUniformBufferOffsetAlignment: u64,
    pub minStorageBufferOffsetAlignment: u64,
    pub minTexelOffset: i32,
    pub maxTexelOffset: u32,
    pub minTexelGatherOffset: i32,
    pub maxTexelGatherOffset: u32,
    pub minInterpolationOffset: f32,
    pub maxInterpolationOffset: f32,
    pub subPixelInterpolationOffsetBits: u32,
    pub maxFramebufferWidth: u32,
    pub maxFramebufferHeight: u32,
    pub maxFramebufferLayers: u32,
    pub framebufferColorSampleCounts: VkSampleCountFlags,
    pub framebufferDepthSampleCounts: VkSampleCountFlags,
    pub framebufferStencilSampleCounts: VkSampleCountFlags,
    pub framebufferNoAttachmentsSampleCounts: VkSampleCountFlags,
    pub maxColorAttachments: u32,
    pub sampledImageColorSampleCounts: VkSampleCountFlags,
    pub sampledImageIntegerSampleCounts: VkSampleCountFlags,
    pub sampledImageDepthSampleCounts: VkSampleCountFlags,
    pub sampledImageStencilSampleCounts: VkSampleCountFlags,
    pub storageImageSampleCounts: VkSampleCountFlags,
    pub maxSampleMaskWords: u32,
    pub timestampComputeAndGraphics: u32,
    pub timestampPeriod: f32,
    pub maxClipDistances: u32,
    pub maxCullDistances: u32,
    pub maxCombinedClipAndCullDistances: u32,
    pub discreteQueuePriorities: u32,
    pub pointSizeRange: [f32; 2],
    pub lineWidthRange: [f32; 2],
    pub pointSizeGranularity: f32,
    pub lineWidthGranularity: f32,
    pub strictLines: u32,
    pub standardSampleLocations: u32,
    pub optimalBufferCopyOffsetAlignment: u64,
    pub optimalBufferCopyRowPitchAlignment: u64,
    pub nonCoherentAtomSize: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceLimits {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u64>(); z::<u64>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<[u32; 3]>(); z::<u32>(); z::<[u32; 3]>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<f32>(); z::<f32>(); z::<u32>(); z::<[u32; 2]>(); z::<[f32; 2]>(); z::<u32>(); z::<usize>(); z::<u64>(); z::<u64>(); z::<u64>(); z::<i32>(); z::<u32>(); z::<i32>(); z::<u32>(); z::<f32>(); z::<f32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<VkSampleCountFlags>(); z::<VkSampleCountFlags>(); z::<VkSampleCountFlags>(); z::<VkSampleCountFlags>(); z::<u32>(); z::<VkSampleCountFlags>(); z::<VkSampleCountFlags>(); z::<VkSampleCountFlags>(); z::<VkSampleCountFlags>(); z::<VkSampleCountFlags>(); z::<u32>(); z::<u32>(); z::<f32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<[f32; 2]>(); z::<[f32; 2]>(); z::<f32>(); z::<f32>(); z::<u32>(); z::<u32>(); z::<u64>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceSparseProperties {
    pub residencyStandard2DBlockShape: u32,
    pub residencyStandard2DMultisampleBlockShape: u32,
    pub residencyStandard3DBlockShape: u32,
    pub residencyAlignedMipSize: u32,
    pub residencyNonResidentStrict: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceSparseProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceProperties {
    pub apiVersion: u32,
    pub driverVersion: u32,
    pub vendorID: u32,
    pub deviceID: u32,
    pub deviceType: VkPhysicalDeviceType,
    pub deviceName: [c_char; VK_MAX_PHYSICAL_DEVICE_NAME_SIZE as usize],
    pub pipelineCacheUUID: [u8; VK_UUID_SIZE as usize],
    pub limits: VkPhysicalDeviceLimits,
    pub sparseProperties: VkPhysicalDeviceSparseProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<VkPhysicalDeviceType>(); z::<[c_char; VK_MAX_PHYSICAL_DEVICE_NAME_SIZE as usize]>(); z::<[u8; VK_UUID_SIZE as usize]>(); z::<VkPhysicalDeviceLimits>(); z::<VkPhysicalDeviceSparseProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceProperties2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub properties: VkPhysicalDeviceProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceProperties2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkPhysicalDeviceProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceFeatures {
    pub robustBufferAccess: u32,
    pub fullDrawIndexUint32: u32,
    pub imageCubeArray: u32,
    pub independentBlend: u32,
    pub geometryShader: u32,
    pub tessellationShader: u32,
    pub sampleRateShading: u32,
    pub dualSrcBlend: u32,
    pub logicOp: u32,
    pub multiDrawIndirect: u32,
    pub drawIndirectFirstInstance: u32,
    pub depthClamp: u32,
    pub depthBiasClamp: u32,
    pub fillModeNonSolid: u32,
    pub depthBounds: u32,
    pub wideLines: u32,
    pub largePoints: u32,
    pub alphaToOne: u32,
    pub multiViewport: u32,
    pub samplerAnisotropy: u32,
    pub textureCompressionETC2: u32,
    pub textureCompressionASTC_LDR: u32,
    pub textureCompressionBC: u32,
    pub occlusionQueryPrecise: u32,
    pub pipelineStatisticsQuery: u32,
    pub vertexPipelineStoresAndAtomics: u32,
    pub fragmentStoresAndAtomics: u32,
    pub shaderTessellationAndGeometryPointSize: u32,
    pub shaderImageGatherExtended: u32,
    pub shaderStorageImageExtendedFormats: u32,
    pub shaderStorageImageMultisample: u32,
    pub shaderStorageImageReadWithoutFormat: u32,
    pub shaderStorageImageWriteWithoutFormat: u32,
    pub shaderUniformBufferArrayDynamicIndexing: u32,
    pub shaderSampledImageArrayDynamicIndexing: u32,
    pub shaderStorageBufferArrayDynamicIndexing: u32,
    pub shaderStorageImageArrayDynamicIndexing: u32,
    pub shaderClipDistance: u32,
    pub shaderCullDistance: u32,
    pub shaderFloat64: u32,
    pub shaderInt64: u32,
    pub shaderInt16: u32,
    pub shaderResourceResidency: u32,
    pub shaderResourceMinLod: u32,
    pub sparseBinding: u32,
    pub sparseResidencyBuffer: u32,
    pub sparseResidencyImage2D: u32,
    pub sparseResidencyImage3D: u32,
    pub sparseResidency2Samples: u32,
    pub sparseResidency4Samples: u32,
    pub sparseResidency8Samples: u32,
    pub sparseResidency16Samples: u32,
    pub sparseResidencyAliased: u32,
    pub variableMultisampleRate: u32,
    pub inheritedQueries: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceFeatures2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub features: VkPhysicalDeviceFeatures,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceFeatures2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkPhysicalDeviceFeatures>(); };
pub type VkDriverId = i32;
pub type VkImageCreateFlagBits = u32;
pub type VkPeerMemoryFeatureFlagBits = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceGroupProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub physicalDeviceCount: u32,
    pub physicalDevices: [VkPhysicalDevice; VK_MAX_DEVICE_GROUP_SIZE as usize],
    pub subsetAllocation: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceGroupProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<[VkPhysicalDevice; VK_MAX_DEVICE_GROUP_SIZE as usize]>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkFormatProperties2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub formatProperties: VkFormatProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkFormatProperties2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkFormatProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkFormatProperties3 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub linearTilingFeatures: VkFormatFeatureFlags2,
    pub optimalTilingFeatures: VkFormatFeatureFlags2,
    pub bufferFeatures: VkFormatFeatureFlags2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkFormatProperties3 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkFormatFeatureFlags2>(); z::<VkFormatFeatureFlags2>(); z::<VkFormatFeatureFlags2>(); };
pub type VkFormatFeatureFlagBits2 = u64;
pub type VkFormatFeatureFlags2 = u64;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceImageFormatInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub format: VkFormat,
    pub type_: VkImageType,
    pub tiling: VkImageTiling,
    pub usage: VkImageUsageFlags,
    pub flags: VkImageCreateFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceImageFormatInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkFormat>(); z::<VkImageType>(); z::<VkImageTiling>(); z::<VkImageUsageFlags>(); z::<VkImageCreateFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageFormatProperties2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub imageFormatProperties: VkImageFormatProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageFormatProperties2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkImageFormatProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceSparseImageFormatInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub format: VkFormat,
    pub type_: VkImageType,
    pub samples: VkSampleCountFlagBits,
    pub usage: VkImageUsageFlags,
    pub tiling: VkImageTiling,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceSparseImageFormatInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkFormat>(); z::<VkImageType>(); z::<VkSampleCountFlagBits>(); z::<VkImageUsageFlags>(); z::<VkImageTiling>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSparseImageFormatProperties2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub properties: VkSparseImageFormatProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSparseImageFormatProperties2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkSparseImageFormatProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceExternalBufferInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkBufferCreateFlags,
    pub usage: VkBufferUsageFlags,
    pub handleType: VkExternalMemoryHandleTypeFlagBits,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceExternalBufferInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkBufferCreateFlags>(); z::<VkBufferUsageFlags>(); z::<VkExternalMemoryHandleTypeFlagBits>(); };
pub type VkExternalMemoryHandleTypeFlagBits = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExternalBufferProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub externalMemoryProperties: VkExternalMemoryProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExternalBufferProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkExternalMemoryProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExternalMemoryProperties {
    pub externalMemoryFeatures: VkExternalMemoryFeatureFlags,
    pub exportFromImportedHandleTypes: VkExternalMemoryHandleTypeFlags,
    pub compatibleHandleTypes: VkExternalMemoryHandleTypeFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExternalMemoryProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkExternalMemoryFeatureFlags>(); z::<VkExternalMemoryHandleTypeFlags>(); z::<VkExternalMemoryHandleTypeFlags>(); };
pub type VkExternalMemoryFeatureFlags = u32;
pub type VkExternalMemoryHandleTypeFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceExternalFenceInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub handleType: VkExternalFenceHandleTypeFlagBits,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceExternalFenceInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkExternalFenceHandleTypeFlagBits>(); };
pub type VkExternalFenceHandleTypeFlagBits = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExternalFenceProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub exportFromImportedHandleTypes: VkExternalFenceHandleTypeFlags,
    pub compatibleHandleTypes: VkExternalFenceHandleTypeFlags,
    pub externalFenceFeatures: VkExternalFenceFeatureFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExternalFenceProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkExternalFenceHandleTypeFlags>(); z::<VkExternalFenceHandleTypeFlags>(); z::<VkExternalFenceFeatureFlags>(); };
pub type VkExternalFenceHandleTypeFlags = u32;
pub type VkExternalFenceFeatureFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceExternalSemaphoreInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub handleType: VkExternalSemaphoreHandleTypeFlagBits,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceExternalSemaphoreInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkExternalSemaphoreHandleTypeFlagBits>(); };
pub type VkExternalSemaphoreHandleTypeFlagBits = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExternalSemaphoreProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub exportFromImportedHandleTypes: VkExternalSemaphoreHandleTypeFlags,
    pub compatibleHandleTypes: VkExternalSemaphoreHandleTypeFlags,
    pub externalSemaphoreFeatures: VkExternalSemaphoreFeatureFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExternalSemaphoreProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkExternalSemaphoreHandleTypeFlags>(); z::<VkExternalSemaphoreHandleTypeFlags>(); z::<VkExternalSemaphoreFeatureFlags>(); };
pub type VkExternalSemaphoreHandleTypeFlags = u32;
pub type VkExternalSemaphoreFeatureFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDeviceQueueInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkDeviceQueueCreateFlags,
    pub queueFamilyIndex: u32,
    pub queueIndex: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDeviceQueueInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDeviceQueueCreateFlags>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageMemoryRequirementsInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub image: VkImage,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageMemoryRequirementsInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImage>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBindImageMemoryInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub image: VkImage,
    pub memory: VkDeviceMemory,
    pub memoryOffset: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBindImageMemoryInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImage>(); z::<VkDeviceMemory>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageSparseMemoryRequirementsInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub image: VkImage,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageSparseMemoryRequirementsInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImage>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSparseImageMemoryRequirements2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub memoryRequirements: VkSparseImageMemoryRequirements,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSparseImageMemoryRequirements2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkSparseImageMemoryRequirements>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSparseImageMemoryRequirements {
    pub formatProperties: VkSparseImageFormatProperties,
    pub imageMipTailFirstLod: u32,
    pub imageMipTailSize: u64,
    pub imageMipTailOffset: u64,
    pub imageMipTailStride: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSparseImageMemoryRequirements {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkSparseImageFormatProperties>(); z::<u32>(); z::<u64>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorSetLayoutSupport {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub supported: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorSetLayoutSupport {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorUpdateTemplateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkDescriptorUpdateTemplateCreateFlags,
    pub descriptorUpdateEntryCount: u32,
    pub pDescriptorUpdateEntries: *const VkDescriptorUpdateTemplateEntry,
    pub templateType: VkDescriptorUpdateTemplateType,
    pub descriptorSetLayout: VkDescriptorSetLayout,
    pub pipelineBindPoint: VkPipelineBindPoint,
    pub pipelineLayout: VkPipelineLayout,
    pub set: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorUpdateTemplateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDescriptorUpdateTemplateCreateFlags>(); z::<u32>(); z::<*const VkDescriptorUpdateTemplateEntry>(); z::<VkDescriptorUpdateTemplateType>(); z::<VkDescriptorSetLayout>(); z::<VkPipelineBindPoint>(); z::<VkPipelineLayout>(); z::<u32>(); };
pub type VkDescriptorUpdateTemplateCreateFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorUpdateTemplateEntry {
    pub dstBinding: u32,
    pub dstArrayElement: u32,
    pub descriptorCount: u32,
    pub descriptorType: VkDescriptorType,
    pub offset: usize,
    pub stride: usize,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorUpdateTemplateEntry {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<u32>(); z::<VkDescriptorType>(); z::<usize>(); z::<usize>(); };
pub type VkDescriptorUpdateTemplateType = i32;
pub type VkDescriptorUpdateTemplate = u64;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSamplerYcbcrConversionCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub format: VkFormat,
    pub ycbcrModel: VkSamplerYcbcrModelConversion,
    pub ycbcrRange: VkSamplerYcbcrRange,
    pub components: VkComponentMapping,
    pub xChromaOffset: VkChromaLocation,
    pub yChromaOffset: VkChromaLocation,
    pub chromaFilter: VkFilter,
    pub forceExplicitReconstruction: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSamplerYcbcrConversionCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkFormat>(); z::<VkSamplerYcbcrModelConversion>(); z::<VkSamplerYcbcrRange>(); z::<VkComponentMapping>(); z::<VkChromaLocation>(); z::<VkChromaLocation>(); z::<VkFilter>(); z::<u32>(); };
pub type VkSamplerYcbcrModelConversion = i32;
pub type VkSamplerYcbcrRange = i32;
pub type VkChromaLocation = i32;
pub type VkSamplerYcbcrConversion = u64;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRenderPassCreateInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkRenderPassCreateFlags,
    pub attachmentCount: u32,
    pub pAttachments: *const VkAttachmentDescription2,
    pub subpassCount: u32,
    pub pSubpasses: *const VkSubpassDescription2,
    pub dependencyCount: u32,
    pub pDependencies: *const VkSubpassDependency2,
    pub correlatedViewMaskCount: u32,
    pub pCorrelatedViewMasks: *const u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkRenderPassCreateInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkRenderPassCreateFlags>(); z::<u32>(); z::<*const VkAttachmentDescription2>(); z::<u32>(); z::<*const VkSubpassDescription2>(); z::<u32>(); z::<*const VkSubpassDependency2>(); z::<u32>(); z::<*const u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAttachmentDescription2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkAttachmentDescriptionFlags,
    pub format: VkFormat,
    pub samples: VkSampleCountFlagBits,
    pub loadOp: VkAttachmentLoadOp,
    pub storeOp: VkAttachmentStoreOp,
    pub stencilLoadOp: VkAttachmentLoadOp,
    pub stencilStoreOp: VkAttachmentStoreOp,
    pub initialLayout: VkImageLayout,
    pub finalLayout: VkImageLayout,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkAttachmentDescription2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkAttachmentDescriptionFlags>(); z::<VkFormat>(); z::<VkSampleCountFlagBits>(); z::<VkAttachmentLoadOp>(); z::<VkAttachmentStoreOp>(); z::<VkAttachmentLoadOp>(); z::<VkAttachmentStoreOp>(); z::<VkImageLayout>(); z::<VkImageLayout>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubpassDescription2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkSubpassDescriptionFlags,
    pub pipelineBindPoint: VkPipelineBindPoint,
    pub viewMask: u32,
    pub inputAttachmentCount: u32,
    pub pInputAttachments: *const VkAttachmentReference2,
    pub colorAttachmentCount: u32,
    pub pColorAttachments: *const VkAttachmentReference2,
    pub pResolveAttachments: *const VkAttachmentReference2,
    pub pDepthStencilAttachment: *const VkAttachmentReference2,
    pub preserveAttachmentCount: u32,
    pub pPreserveAttachments: *const u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubpassDescription2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSubpassDescriptionFlags>(); z::<VkPipelineBindPoint>(); z::<u32>(); z::<u32>(); z::<*const VkAttachmentReference2>(); z::<u32>(); z::<*const VkAttachmentReference2>(); z::<*const VkAttachmentReference2>(); z::<*const VkAttachmentReference2>(); z::<u32>(); z::<*const u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAttachmentReference2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub attachment: u32,
    pub layout: VkImageLayout,
    pub aspectMask: VkImageAspectFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkAttachmentReference2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<VkImageLayout>(); z::<VkImageAspectFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubpassDependency2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcSubpass: u32,
    pub dstSubpass: u32,
    pub srcStageMask: VkPipelineStageFlags,
    pub dstStageMask: VkPipelineStageFlags,
    pub srcAccessMask: VkAccessFlags,
    pub dstAccessMask: VkAccessFlags,
    pub dependencyFlags: VkDependencyFlags,
    pub viewOffset: i32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubpassDependency2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<u32>(); z::<VkPipelineStageFlags>(); z::<VkPipelineStageFlags>(); z::<VkAccessFlags>(); z::<VkAccessFlags>(); z::<VkDependencyFlags>(); z::<i32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubpassBeginInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub contents: VkSubpassContents,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubpassBeginInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSubpassContents>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubpassEndInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubpassEndInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubpassDescriptionDepthStencilResolve {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub depthResolveMode: VkResolveModeFlagBits,
    pub stencilResolveMode: VkResolveModeFlagBits,
    pub pDepthStencilResolveAttachment: *const VkAttachmentReference2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubpassDescriptionDepthStencilResolve {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkResolveModeFlagBits>(); z::<VkResolveModeFlagBits>(); z::<*const VkAttachmentReference2>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryDedicatedRequirements {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub prefersDedicatedAllocation: u32,
    pub requiresDedicatedAllocation: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryDedicatedRequirements {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryDedicatedAllocateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub image: VkImage,
    pub buffer: VkBuffer,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryDedicatedAllocateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImage>(); z::<VkBuffer>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceIDProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub deviceUUID: [u8; VK_UUID_SIZE as usize],
    pub driverUUID: [u8; VK_UUID_SIZE as usize],
    pub deviceLUID: [u8; VK_LUID_SIZE as usize],
    pub deviceNodeMask: u32,
    pub deviceLUIDValid: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceIDProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<[u8; VK_UUID_SIZE as usize]>(); z::<[u8; VK_UUID_SIZE as usize]>(); z::<[u8; VK_LUID_SIZE as usize]>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceSubgroupProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub subgroupSize: u32,
    pub supportedStages: VkShaderStageFlags,
    pub supportedOperations: VkSubgroupFeatureFlags,
    pub quadOperationsInAllStages: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceSubgroupProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<VkShaderStageFlags>(); z::<VkSubgroupFeatureFlags>(); z::<u32>(); };
pub type VkSubgroupFeatureFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDevicePointClippingProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub pointClippingBehavior: VkPointClippingBehavior,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDevicePointClippingProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkPointClippingBehavior>(); };
pub type VkPointClippingBehavior = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceMultiviewProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxMultiviewViewCount: u32,
    pub maxMultiviewInstanceIndex: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceMultiviewProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceMultiviewFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub multiview: u32,
    pub multiviewGeometryShader: u32,
    pub multiviewTessellationShader: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceMultiviewFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceProtectedMemoryProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub protectedNoFault: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceProtectedMemoryProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceProtectedMemoryFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub protectedMemory: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceProtectedMemoryFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceMaintenance3Properties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxPerSetDescriptors: u32,
    pub maxMemoryAllocationSize: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceMaintenance3Properties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceDepthStencilResolveProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub supportedDepthResolveModes: VkResolveModeFlags,
    pub supportedStencilResolveModes: VkResolveModeFlags,
    pub independentResolveNone: u32,
    pub independentResolve: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceDepthStencilResolveProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkResolveModeFlags>(); z::<VkResolveModeFlags>(); z::<u32>(); z::<u32>(); };
pub type VkResolveModeFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDevice16BitStorageFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub storageBuffer16BitAccess: u32,
    pub uniformAndStorageBuffer16BitAccess: u32,
    pub storagePushConstant16: u32,
    pub storageInputOutput16: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDevice16BitStorageFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceVariablePointersFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub variablePointersStorageBuffer: u32,
    pub variablePointers: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceVariablePointersFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceSamplerYcbcrConversionFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub samplerYcbcrConversion: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceSamplerYcbcrConversionFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceShaderDrawParametersFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub shaderDrawParameters: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceShaderDrawParametersFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceDynamicRenderingFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub dynamicRendering: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceDynamicRenderingFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceMaintenance5Features {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maintenance5: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceMaintenance5Features {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceMaintenance5Properties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub earlyFragmentMultisampleCoverageAfterSampleCounting: u32,
    pub earlyFragmentSampleMaskTestBeforeSampleCounting: u32,
    pub depthStencilSwizzleOneSupport: u32,
    pub polygonModePointSize: u32,
    pub nonStrictSinglePixelWideLinesUseParallelogram: u32,
    pub nonStrictWideLinesUseParallelogram: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceMaintenance5Properties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRenderingAreaInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub viewMask: u32,
    pub colorAttachmentCount: u32,
    pub pColorAttachmentFormats: *const VkFormat,
    pub depthAttachmentFormat: VkFormat,
    pub stencilAttachmentFormat: VkFormat,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkRenderingAreaInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<u32>(); z::<*const VkFormat>(); z::<VkFormat>(); z::<VkFormat>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDeviceImageSubresourceInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub pCreateInfo: *const VkImageCreateInfo,
    pub pSubresource: *const VkImageSubresource2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDeviceImageSubresourceInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<*const VkImageCreateInfo>(); z::<*const VkImageSubresource2>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageSubresource2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub imageSubresource: VkImageSubresource,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageSubresource2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkImageSubresource>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubresourceLayout2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub subresourceLayout: VkSubresourceLayout,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubresourceLayout2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkSubresourceLayout>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineCreateFlags2CreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineCreateFlags2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineCreateFlags2CreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineCreateFlags2>(); };
pub type VkPipelineCreateFlags2 = u64;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferUsageFlags2CreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub usage: VkBufferUsageFlags2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferUsageFlags2CreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkBufferUsageFlags2>(); };
pub type VkBufferUsageFlags2 = u64;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceRobustness2FeaturesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub robustBufferAccess2: u32,
    pub robustImageAccess2: u32,
    pub nullDescriptor: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceRobustness2FeaturesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceRobustness2PropertiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub robustStorageBufferAccessSizeAlignment: u64,
    pub robustUniformBufferAccessSizeAlignment: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceRobustness2PropertiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceDepthClipEnableFeaturesEXT {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub depthClipEnable: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceDepthClipEnableFeaturesEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceScalarBlockLayoutFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub scalarBlockLayout: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceScalarBlockLayoutFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceCustomBorderColorFeaturesEXT {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub customBorderColors: u32,
    pub customBorderColorWithoutFormat: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceCustomBorderColorFeaturesEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); };
pub type VkLineRasterizationMode = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceLineRasterizationFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub rectangularLines: u32,
    pub bresenhamLines: u32,
    pub smoothLines: u32,
    pub stippledRectangularLines: u32,
    pub stippledBresenhamLines: u32,
    pub stippledSmoothLines: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceLineRasterizationFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceLineRasterizationProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub lineSubPixelPrecisionBits: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceLineRasterizationProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineRasterizationLineStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub lineRasterizationMode: VkLineRasterizationMode,
    pub stippledLineEnable: u32,
    pub lineStippleFactor: u32,
    pub lineStipplePattern: u16,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineRasterizationLineStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkLineRasterizationMode>(); z::<u32>(); z::<u32>(); z::<u16>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVertexInputBindingDivisorDescription {
    pub binding: u32,
    pub divisor: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVertexInputBindingDivisorDescription {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineVertexInputDivisorStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub vertexBindingDivisorCount: u32,
    pub pVertexBindingDivisors: *const VkVertexInputBindingDivisorDescription,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineVertexInputDivisorStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const VkVertexInputBindingDivisorDescription>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceVertexAttributeDivisorProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxVertexAttribDivisor: u32,
    pub supportsNonZeroFirstInstance: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceVertexAttributeDivisorProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceVertexAttributeDivisorPropertiesEXT {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxVertexAttribDivisor: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceVertexAttributeDivisorPropertiesEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceVertexAttributeDivisorFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub vertexAttributeInstanceRateDivisor: u32,
    pub vertexAttributeInstanceRateZeroDivisor: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceVertexAttributeDivisorFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceTransformFeedbackFeaturesEXT {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub transformFeedback: u32,
    pub geometryStreams: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceTransformFeedbackFeaturesEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceTransformFeedbackPropertiesEXT {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxTransformFeedbackStreams: u32,
    pub maxTransformFeedbackBuffers: u32,
    pub maxTransformFeedbackBufferSize: u64,
    pub maxTransformFeedbackStreamDataSize: u32,
    pub maxTransformFeedbackBufferDataSize: u32,
    pub maxTransformFeedbackBufferDataStride: u32,
    pub transformFeedbackQueries: u32,
    pub transformFeedbackStreamsLinesTriangles: u32,
    pub transformFeedbackRasterizationStreamSelect: u32,
    pub transformFeedbackDraw: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceTransformFeedbackPropertiesEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u64>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceCoherentMemoryFeaturesAMD {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub deviceCoherentMemory: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceCoherentMemoryFeaturesAMD {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineRasterizationStateStreamCreateInfoEXT {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineRasterizationStateStreamCreateFlagsEXT,
    pub rasterizationStream: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineRasterizationStateStreamCreateInfoEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineRasterizationStateStreamCreateFlagsEXT>(); z::<u32>(); };
pub type VkPipelineRasterizationStateStreamCreateFlagsEXT = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceCustomBorderColorPropertiesEXT {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxCustomBorderColorSamplers: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceCustomBorderColorPropertiesEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSamplerCustomBorderColorCreateInfoEXT {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub customBorderColor: VkClearColorValue,
    pub format: VkFormat,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSamplerCustomBorderColorCreateInfoEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkClearColorValue>(); z::<VkFormat>(); };
pub type VkPipelineRasterizationDepthClipStateCreateFlagsEXT = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineRasterizationDepthClipStateCreateInfoEXT {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineRasterizationDepthClipStateCreateFlagsEXT,
    pub depthClipEnable: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineRasterizationDepthClipStateCreateInfoEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineRasterizationDepthClipStateCreateFlagsEXT>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExternalMemoryImageCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub handleTypes: VkExternalMemoryHandleTypeFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExternalMemoryImageCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkExternalMemoryHandleTypeFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExternalMemoryBufferCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub handleTypes: VkExternalMemoryHandleTypeFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExternalMemoryBufferCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkExternalMemoryHandleTypeFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExportMemoryAllocateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub handleTypes: VkExternalMemoryHandleTypeFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExportMemoryAllocateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkExternalMemoryHandleTypeFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImportMemoryFdInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub handleType: VkExternalMemoryHandleTypeFlagBits,
    pub fd: i32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImportMemoryFdInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkExternalMemoryHandleTypeFlagBits>(); z::<i32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryGetFdInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub memory: VkDeviceMemory,
    pub handleType: VkExternalMemoryHandleTypeFlagBits,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryGetFdInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDeviceMemory>(); z::<VkExternalMemoryHandleTypeFlagBits>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryFdPropertiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub memoryTypeBits: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryFdPropertiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExternalImageFormatProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub externalMemoryProperties: VkExternalMemoryProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExternalImageFormatProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkExternalMemoryProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceExternalImageFormatInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub handleType: VkExternalMemoryHandleTypeFlagBits,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceExternalImageFormatInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkExternalMemoryHandleTypeFlagBits>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageFormatListCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub viewFormatCount: u32,
    pub pViewFormats: *const VkFormat,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageFormatListCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const VkFormat>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDrmFormatModifierPropertiesListEXT {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub drmFormatModifierCount: u32,
    pub pDrmFormatModifierProperties: *mut VkDrmFormatModifierPropertiesEXT,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDrmFormatModifierPropertiesListEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<*mut VkDrmFormatModifierPropertiesEXT>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDrmFormatModifierPropertiesEXT {
    pub drmFormatModifier: u64,
    pub drmFormatModifierPlaneCount: u32,
    pub drmFormatModifierTilingFeatures: VkFormatFeatureFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDrmFormatModifierPropertiesEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u64>(); z::<u32>(); z::<VkFormatFeatureFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDrmFormatModifierPropertiesList2EXT {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub drmFormatModifierCount: u32,
    pub pDrmFormatModifierProperties: *mut VkDrmFormatModifierProperties2EXT,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDrmFormatModifierPropertiesList2EXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<*mut VkDrmFormatModifierProperties2EXT>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDrmFormatModifierProperties2EXT {
    pub drmFormatModifier: u64,
    pub drmFormatModifierPlaneCount: u32,
    pub drmFormatModifierTilingFeatures: VkFormatFeatureFlags2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDrmFormatModifierProperties2EXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u64>(); z::<u32>(); z::<VkFormatFeatureFlags2>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceImageDrmFormatModifierInfoEXT {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub drmFormatModifier: u64,
    pub sharingMode: VkSharingMode,
    pub queueFamilyIndexCount: u32,
    pub pQueueFamilyIndices: *const u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceImageDrmFormatModifierInfoEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u64>(); z::<VkSharingMode>(); z::<u32>(); z::<*const u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageDrmFormatModifierListCreateInfoEXT {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub drmFormatModifierCount: u32,
    pub pDrmFormatModifiers: *const u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageDrmFormatModifierListCreateInfoEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageDrmFormatModifierExplicitCreateInfoEXT {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub drmFormatModifier: u64,
    pub drmFormatModifierPlaneCount: u32,
    pub pPlaneLayouts: *const VkSubresourceLayout,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageDrmFormatModifierExplicitCreateInfoEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u64>(); z::<u32>(); z::<*const VkSubresourceLayout>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageDrmFormatModifierPropertiesEXT {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub drmFormatModifier: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageDrmFormatModifierPropertiesEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceDrmPropertiesEXT {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub hasPrimary: u32,
    pub hasRender: u32,
    pub primaryMajor: i64,
    pub primaryMinor: i64,
    pub renderMajor: i64,
    pub renderMinor: i64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceDrmPropertiesEXT {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<i64>(); z::<i64>(); z::<i64>(); z::<i64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExportSemaphoreCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub handleTypes: VkExternalSemaphoreHandleTypeFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExportSemaphoreCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkExternalSemaphoreHandleTypeFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImportSemaphoreFdInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub semaphore: VkSemaphore,
    pub flags: VkSemaphoreImportFlags,
    pub handleType: VkExternalSemaphoreHandleTypeFlagBits,
    pub fd: i32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImportSemaphoreFdInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSemaphore>(); z::<VkSemaphoreImportFlags>(); z::<VkExternalSemaphoreHandleTypeFlagBits>(); z::<i32>(); };
pub type VkSemaphoreImportFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSemaphoreGetFdInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub semaphore: VkSemaphore,
    pub handleType: VkExternalSemaphoreHandleTypeFlagBits,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSemaphoreGetFdInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSemaphore>(); z::<VkExternalSemaphoreHandleTypeFlagBits>(); };
pub type VkSemaphoreImportFlagBits = u32;
pub type VkSemaphoreWaitFlagBits = u32;
pub type VkExternalMemoryFeatureFlagBits = u32;
pub type VkExternalSemaphoreFeatureFlagBits = u32;
pub type VkSubgroupFeatureFlagBits = u32;
pub type VkPeerMemoryFeatureFlags = u32;
pub type VkCommandPoolTrimFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceVulkan12Features {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub samplerMirrorClampToEdge: u32,
    pub drawIndirectCount: u32,
    pub storageBuffer8BitAccess: u32,
    pub uniformAndStorageBuffer8BitAccess: u32,
    pub storagePushConstant8: u32,
    pub shaderBufferInt64Atomics: u32,
    pub shaderSharedInt64Atomics: u32,
    pub shaderFloat16: u32,
    pub shaderInt8: u32,
    pub descriptorIndexing: u32,
    pub shaderInputAttachmentArrayDynamicIndexing: u32,
    pub shaderUniformTexelBufferArrayDynamicIndexing: u32,
    pub shaderStorageTexelBufferArrayDynamicIndexing: u32,
    pub shaderUniformBufferArrayNonUniformIndexing: u32,
    pub shaderSampledImageArrayNonUniformIndexing: u32,
    pub shaderStorageBufferArrayNonUniformIndexing: u32,
    pub shaderStorageImageArrayNonUniformIndexing: u32,
    pub shaderInputAttachmentArrayNonUniformIndexing: u32,
    pub shaderUniformTexelBufferArrayNonUniformIndexing: u32,
    pub shaderStorageTexelBufferArrayNonUniformIndexing: u32,
    pub descriptorBindingUniformBufferUpdateAfterBind: u32,
    pub descriptorBindingSampledImageUpdateAfterBind: u32,
    pub descriptorBindingStorageImageUpdateAfterBind: u32,
    pub descriptorBindingStorageBufferUpdateAfterBind: u32,
    pub descriptorBindingUniformTexelBufferUpdateAfterBind: u32,
    pub descriptorBindingStorageTexelBufferUpdateAfterBind: u32,
    pub descriptorBindingUpdateUnusedWhilePending: u32,
    pub descriptorBindingPartiallyBound: u32,
    pub descriptorBindingVariableDescriptorCount: u32,
    pub runtimeDescriptorArray: u32,
    pub samplerFilterMinmax: u32,
    pub scalarBlockLayout: u32,
    pub imagelessFramebuffer: u32,
    pub uniformBufferStandardLayout: u32,
    pub shaderSubgroupExtendedTypes: u32,
    pub separateDepthStencilLayouts: u32,
    pub hostQueryReset: u32,
    pub timelineSemaphore: u32,
    pub bufferDeviceAddress: u32,
    pub bufferDeviceAddressCaptureReplay: u32,
    pub bufferDeviceAddressMultiDevice: u32,
    pub vulkanMemoryModel: u32,
    pub vulkanMemoryModelDeviceScope: u32,
    pub vulkanMemoryModelAvailabilityVisibilityChains: u32,
    pub shaderOutputViewportIndex: u32,
    pub shaderOutputLayer: u32,
    pub subgroupBroadcastDynamicId: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceVulkan12Features {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceTimelineSemaphoreFeatures {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub timelineSemaphore: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceTimelineSemaphoreFeatures {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceTimelineSemaphoreProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxTimelineSemaphoreValueDifference: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceTimelineSemaphoreProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryType {
    pub propertyFlags: VkMemoryPropertyFlags,
    pub heapIndex: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryType {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkMemoryPropertyFlags>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryHeap {
    pub size: u64,
    pub flags: VkMemoryHeapFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryHeap {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u64>(); z::<VkMemoryHeapFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceMemoryProperties {
    pub memoryTypeCount: u32,
    pub memoryTypes: [VkMemoryType; VK_MAX_MEMORY_TYPES as usize],
    pub memoryHeapCount: u32,
    pub memoryHeaps: [VkMemoryHeap; VK_MAX_MEMORY_HEAPS as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceMemoryProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<[VkMemoryType; VK_MAX_MEMORY_TYPES as usize]>(); z::<u32>(); z::<[VkMemoryHeap; VK_MAX_MEMORY_HEAPS as usize]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceMemoryProperties2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub memoryProperties: VkPhysicalDeviceMemoryProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceMemoryProperties2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkPhysicalDeviceMemoryProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExtent3D {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExtent3D {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExtent2D {
    pub width: u32,
    pub height: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkExtent2D {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkOffset2D {
    pub x: i32,
    pub y: i32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkOffset2D {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<i32>(); z::<i32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRect2D {
    pub offset: VkOffset2D,
    pub extent: VkExtent2D,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkRect2D {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkOffset2D>(); z::<VkExtent2D>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkQueueFamilyProperties {
    pub queueFlags: VkQueueFlags,
    pub queueCount: u32,
    pub timestampValidBits: u32,
    pub minImageTransferGranularity: VkExtent3D,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkQueueFamilyProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkQueueFlags>(); z::<u32>(); z::<u32>(); z::<VkExtent3D>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkQueueFamilyProperties2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub queueFamilyProperties: VkQueueFamilyProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkQueueFamilyProperties2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkQueueFamilyProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkFormatProperties {
    pub linearTilingFeatures: VkFormatFeatureFlags,
    pub optimalTilingFeatures: VkFormatFeatureFlags,
    pub bufferFeatures: VkFormatFeatureFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkFormatProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkFormatFeatureFlags>(); z::<VkFormatFeatureFlags>(); z::<VkFormatFeatureFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDeviceQueueCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkDeviceQueueCreateFlags,
    pub queueFamilyIndex: u32,
    pub queueCount: u32,
    pub pQueuePriorities: *const f32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDeviceQueueCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDeviceQueueCreateFlags>(); z::<u32>(); z::<u32>(); z::<*const f32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDeviceCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkDeviceCreateFlags,
    pub queueCreateInfoCount: u32,
    pub pQueueCreateInfos: *const VkDeviceQueueCreateInfo,
    pub enabledLayerCount: u32,
    pub ppEnabledLayerNames: *const *const c_char,
    pub enabledExtensionCount: u32,
    pub ppEnabledExtensionNames: *const *const c_char,
    pub pEnabledFeatures: *const VkPhysicalDeviceFeatures,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDeviceCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDeviceCreateFlags>(); z::<u32>(); z::<*const VkDeviceQueueCreateInfo>(); z::<u32>(); z::<*const *const c_char>(); z::<u32>(); z::<*const *const c_char>(); z::<*const VkPhysicalDeviceFeatures>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryAllocateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub allocationSize: u64,
    pub memoryTypeIndex: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryAllocateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u64>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryRequirements {
    pub size: u64,
    pub alignment: u64,
    pub memoryTypeBits: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryRequirements {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u64>(); z::<u64>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryRequirements2 {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub memoryRequirements: VkMemoryRequirements,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryRequirements2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkMemoryRequirements>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMappedMemoryRange {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub memory: VkDeviceMemory,
    pub offset: u64,
    pub size: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMappedMemoryRange {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDeviceMemory>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkBufferCreateFlags,
    pub size: u64,
    pub usage: VkBufferUsageFlags,
    pub sharingMode: VkSharingMode,
    pub queueFamilyIndexCount: u32,
    pub pQueueFamilyIndices: *const u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkBufferCreateFlags>(); z::<u64>(); z::<VkBufferUsageFlags>(); z::<VkSharingMode>(); z::<u32>(); z::<*const u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferMemoryRequirementsInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub buffer: VkBuffer,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferMemoryRequirementsInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkBuffer>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBindBufferMemoryInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub buffer: VkBuffer,
    pub memory: VkDeviceMemory,
    pub memoryOffset: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBindBufferMemoryInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkBuffer>(); z::<VkDeviceMemory>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferDeviceAddressInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub buffer: VkBuffer,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferDeviceAddressInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkBuffer>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferCopy {
    pub srcOffset: u64,
    pub dstOffset: u64,
    pub size: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferCopy {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u64>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkImageCreateFlags,
    pub imageType: VkImageType,
    pub format: VkFormat,
    pub extent: VkExtent3D,
    pub mipLevels: u32,
    pub arrayLayers: u32,
    pub samples: VkSampleCountFlagBits,
    pub tiling: VkImageTiling,
    pub usage: VkImageUsageFlags,
    pub sharingMode: VkSharingMode,
    pub queueFamilyIndexCount: u32,
    pub pQueueFamilyIndices: *const u32,
    pub initialLayout: VkImageLayout,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImageCreateFlags>(); z::<VkImageType>(); z::<VkFormat>(); z::<VkExtent3D>(); z::<u32>(); z::<u32>(); z::<VkSampleCountFlagBits>(); z::<VkImageTiling>(); z::<VkImageUsageFlags>(); z::<VkSharingMode>(); z::<u32>(); z::<*const u32>(); z::<VkImageLayout>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkComponentMapping {
    pub r: VkComponentSwizzle,
    pub g: VkComponentSwizzle,
    pub b: VkComponentSwizzle,
    pub a: VkComponentSwizzle,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkComponentMapping {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkComponentSwizzle>(); z::<VkComponentSwizzle>(); z::<VkComponentSwizzle>(); z::<VkComponentSwizzle>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageSubresourceRange {
    pub aspectMask: VkImageAspectFlags,
    pub baseMipLevel: u32,
    pub levelCount: u32,
    pub baseArrayLayer: u32,
    pub layerCount: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageSubresourceRange {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImageAspectFlags>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageViewCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkImageViewCreateFlags,
    pub image: VkImage,
    pub viewType: VkImageViewType,
    pub format: VkFormat,
    pub components: VkComponentMapping,
    pub subresourceRange: VkImageSubresourceRange,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageViewCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImageViewCreateFlags>(); z::<VkImage>(); z::<VkImageViewType>(); z::<VkFormat>(); z::<VkComponentMapping>(); z::<VkImageSubresourceRange>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCommandPoolCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkCommandPoolCreateFlags,
    pub queueFamilyIndex: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCommandPoolCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkCommandPoolCreateFlags>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCommandBufferAllocateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub commandPool: VkCommandPool,
    pub level: VkCommandBufferLevel,
    pub commandBufferCount: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCommandBufferAllocateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkCommandPool>(); z::<VkCommandBufferLevel>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCommandBufferInheritanceInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub renderPass: VkRenderPass,
    pub subpass: u32,
    pub framebuffer: VkFramebuffer,
    pub occlusionQueryEnable: u32,
    pub queryFlags: VkQueryControlFlags,
    pub pipelineStatistics: VkQueryPipelineStatisticFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCommandBufferInheritanceInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkRenderPass>(); z::<u32>(); z::<VkFramebuffer>(); z::<u32>(); z::<VkQueryControlFlags>(); z::<VkQueryPipelineStatisticFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCommandBufferBeginInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkCommandBufferUsageFlags,
    pub pInheritanceInfo: *const VkCommandBufferInheritanceInfo,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCommandBufferBeginInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkCommandBufferUsageFlags>(); z::<*const VkCommandBufferInheritanceInfo>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryBarrier {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcAccessMask: VkAccessFlags,
    pub dstAccessMask: VkAccessFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryBarrier {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkAccessFlags>(); z::<VkAccessFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferMemoryBarrier {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcAccessMask: VkAccessFlags,
    pub dstAccessMask: VkAccessFlags,
    pub srcQueueFamilyIndex: u32,
    pub dstQueueFamilyIndex: u32,
    pub buffer: VkBuffer,
    pub offset: u64,
    pub size: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferMemoryBarrier {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkAccessFlags>(); z::<VkAccessFlags>(); z::<u32>(); z::<u32>(); z::<VkBuffer>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageMemoryBarrier {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcAccessMask: VkAccessFlags,
    pub dstAccessMask: VkAccessFlags,
    pub oldLayout: VkImageLayout,
    pub newLayout: VkImageLayout,
    pub srcQueueFamilyIndex: u32,
    pub dstQueueFamilyIndex: u32,
    pub image: VkImage,
    pub subresourceRange: VkImageSubresourceRange,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageMemoryBarrier {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkAccessFlags>(); z::<VkAccessFlags>(); z::<VkImageLayout>(); z::<VkImageLayout>(); z::<u32>(); z::<u32>(); z::<VkImage>(); z::<VkImageSubresourceRange>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkViewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub minDepth: f32,
    pub maxDepth: f32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkViewport {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<f32>(); z::<f32>(); z::<f32>(); z::<f32>(); z::<f32>(); z::<f32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubmitInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub waitSemaphoreCount: u32,
    pub pWaitSemaphores: *const VkSemaphore,
    pub pWaitDstStageMask: *const VkPipelineStageFlags,
    pub commandBufferCount: u32,
    pub pCommandBuffers: *const VkCommandBuffer,
    pub signalSemaphoreCount: u32,
    pub pSignalSemaphores: *const VkSemaphore,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubmitInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const VkSemaphore>(); z::<*const VkPipelineStageFlags>(); z::<u32>(); z::<*const VkCommandBuffer>(); z::<u32>(); z::<*const VkSemaphore>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkTimelineSemaphoreSubmitInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub waitSemaphoreValueCount: u32,
    pub pWaitSemaphoreValues: *const u64,
    pub signalSemaphoreValueCount: u32,
    pub pSignalSemaphoreValues: *const u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkTimelineSemaphoreSubmitInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const u64>(); z::<u32>(); z::<*const u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkFenceCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkFenceCreateFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkFenceCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkFenceCreateFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSemaphoreCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkSemaphoreCreateFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSemaphoreCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSemaphoreCreateFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSemaphoreTypeCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub semaphoreType: VkSemaphoreType,
    pub initialValue: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSemaphoreTypeCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSemaphoreType>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSemaphoreWaitInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkSemaphoreWaitFlags,
    pub semaphoreCount: u32,
    pub pSemaphores: *const VkSemaphore,
    pub pValues: *const u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSemaphoreWaitInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSemaphoreWaitFlags>(); z::<u32>(); z::<*const VkSemaphore>(); z::<*const u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSemaphoreSignalInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub semaphore: VkSemaphore,
    pub value: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSemaphoreSignalInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSemaphore>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkShaderModuleCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkShaderModuleCreateFlags,
    pub codeSize: usize,
    pub pCode: *const u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkShaderModuleCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkShaderModuleCreateFlags>(); z::<usize>(); z::<*const u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPushConstantRange {
    pub stageFlags: VkShaderStageFlags,
    pub offset: u32,
    pub size: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPushConstantRange {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkShaderStageFlags>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineLayoutCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineLayoutCreateFlags,
    pub setLayoutCount: u32,
    pub pSetLayouts: *const VkDescriptorSetLayout,
    pub pushConstantRangeCount: u32,
    pub pPushConstantRanges: *const VkPushConstantRange,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineLayoutCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineLayoutCreateFlags>(); z::<u32>(); z::<*const VkDescriptorSetLayout>(); z::<u32>(); z::<*const VkPushConstantRange>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSpecializationMapEntry {
    pub constantID: u32,
    pub offset: u32,
    pub size: usize,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSpecializationMapEntry {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<usize>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSpecializationInfo {
    pub mapEntryCount: u32,
    pub pMapEntries: *const VkSpecializationMapEntry,
    pub dataSize: usize,
    pub pData: *const c_void,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSpecializationInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<*const VkSpecializationMapEntry>(); z::<usize>(); z::<*const c_void>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineShaderStageCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineShaderStageCreateFlags,
    pub stage: VkShaderStageFlagBits,
    pub module: VkShaderModule,
    pub pName: *const c_char,
    pub pSpecializationInfo: *const VkSpecializationInfo,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineShaderStageCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineShaderStageCreateFlags>(); z::<VkShaderStageFlagBits>(); z::<VkShaderModule>(); z::<*const c_char>(); z::<*const VkSpecializationInfo>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkComputePipelineCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineCreateFlags,
    pub stage: VkPipelineShaderStageCreateInfo,
    pub layout: VkPipelineLayout,
    pub basePipelineHandle: VkPipeline,
    pub basePipelineIndex: i32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkComputePipelineCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineCreateFlags>(); z::<VkPipelineShaderStageCreateInfo>(); z::<VkPipelineLayout>(); z::<VkPipeline>(); z::<i32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorSetLayoutBinding {
    pub binding: u32,
    pub descriptorType: VkDescriptorType,
    pub descriptorCount: u32,
    pub stageFlags: VkShaderStageFlags,
    pub pImmutableSamplers: *const VkSampler,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorSetLayoutBinding {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<VkDescriptorType>(); z::<u32>(); z::<VkShaderStageFlags>(); z::<*const VkSampler>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorSetLayoutCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkDescriptorSetLayoutCreateFlags,
    pub bindingCount: u32,
    pub pBindings: *const VkDescriptorSetLayoutBinding,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorSetLayoutCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDescriptorSetLayoutCreateFlags>(); z::<u32>(); z::<*const VkDescriptorSetLayoutBinding>(); };
pub type VkSampler = u64;
#[repr(C)]
#[derive(Clone, Copy)]
pub union VkClearColorValue {
    pub float32: [f32; 4],
    pub int32: [i32; 4],
    pub uint32: [u32; 4],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkClearColorValue {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<[f32; 4]>(); z::<[i32; 4]>(); z::<[u32; 4]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkClearDepthStencilValue {
    pub depth: f32,
    pub stencil: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkClearDepthStencilValue {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<f32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub union VkClearValue {
    pub color: VkClearColorValue,
    pub depthStencil: VkClearDepthStencilValue,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkClearValue {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkClearColorValue>(); z::<VkClearDepthStencilValue>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRenderingAttachmentInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub imageView: VkImageView,
    pub imageLayout: VkImageLayout,
    pub resolveMode: VkResolveModeFlagBits,
    pub resolveImageView: VkImageView,
    pub resolveImageLayout: VkImageLayout,
    pub loadOp: VkAttachmentLoadOp,
    pub storeOp: VkAttachmentStoreOp,
    pub clearValue: VkClearValue,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkRenderingAttachmentInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImageView>(); z::<VkImageLayout>(); z::<VkResolveModeFlagBits>(); z::<VkImageView>(); z::<VkImageLayout>(); z::<VkAttachmentLoadOp>(); z::<VkAttachmentStoreOp>(); z::<VkClearValue>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRenderingInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkRenderingFlags,
    pub renderArea: VkRect2D,
    pub layerCount: u32,
    pub viewMask: u32,
    pub colorAttachmentCount: u32,
    pub pColorAttachments: *const VkRenderingAttachmentInfo,
    pub pDepthAttachment: *const VkRenderingAttachmentInfo,
    pub pStencilAttachment: *const VkRenderingAttachmentInfo,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkRenderingInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkRenderingFlags>(); z::<VkRect2D>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<*const VkRenderingAttachmentInfo>(); z::<*const VkRenderingAttachmentInfo>(); z::<*const VkRenderingAttachmentInfo>(); };
pub type VkQueryPipelineStatisticFlags = u32;
pub type VkQueryControlFlags = u32;
pub type VkRenderPass = u64;
pub type VkFramebuffer = u64;
pub type VkStencilFaceFlags = u32;
pub type VkFormatFeatureFlagBits = u32;
pub type VkBufferUsageFlagBits = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageFormatProperties {
    pub maxExtent: VkExtent3D,
    pub maxMipLevels: u32,
    pub maxArrayLayers: u32,
    pub sampleCounts: VkSampleCountFlags,
    pub maxResourceSize: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageFormatProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkExtent3D>(); z::<u32>(); z::<u32>(); z::<VkSampleCountFlags>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSparseImageFormatProperties {
    pub aspectMask: VkImageAspectFlags,
    pub imageGranularity: VkExtent3D,
    pub flags: VkSparseImageFormatFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSparseImageFormatProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImageAspectFlags>(); z::<VkExtent3D>(); z::<VkSparseImageFormatFlags>(); };
pub type VkSparseImageFormatFlags = u32;
pub type VkDescriptorPool = u64;
pub type VkDescriptorPoolCreateFlags = u32;
pub type VkDescriptorPoolResetFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorPoolSize {
    pub type_: VkDescriptorType,
    pub descriptorCount: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorPoolSize {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkDescriptorType>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorPoolCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkDescriptorPoolCreateFlags,
    pub maxSets: u32,
    pub poolSizeCount: u32,
    pub pPoolSizes: *const VkDescriptorPoolSize,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorPoolCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDescriptorPoolCreateFlags>(); z::<u32>(); z::<u32>(); z::<*const VkDescriptorPoolSize>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorSetAllocateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub descriptorPool: VkDescriptorPool,
    pub descriptorSetCount: u32,
    pub pSetLayouts: *const VkDescriptorSetLayout,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorSetAllocateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDescriptorPool>(); z::<u32>(); z::<*const VkDescriptorSetLayout>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorBufferInfo {
    pub buffer: VkBuffer,
    pub offset: u64,
    pub range: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorBufferInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkBuffer>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorImageInfo {
    pub sampler: VkSampler,
    pub imageView: VkImageView,
    pub imageLayout: VkImageLayout,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorImageInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkSampler>(); z::<VkImageView>(); z::<VkImageLayout>(); };
pub type VkBufferView = u64;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkWriteDescriptorSet {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub dstSet: VkDescriptorSet,
    pub dstBinding: u32,
    pub dstArrayElement: u32,
    pub descriptorCount: u32,
    pub descriptorType: VkDescriptorType,
    pub pImageInfo: *const VkDescriptorImageInfo,
    pub pBufferInfo: *const VkDescriptorBufferInfo,
    pub pTexelBufferView: *const VkBufferView,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkWriteDescriptorSet {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDescriptorSet>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<VkDescriptorType>(); z::<*const VkDescriptorImageInfo>(); z::<*const VkDescriptorBufferInfo>(); z::<*const VkBufferView>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCopyDescriptorSet {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcSet: VkDescriptorSet,
    pub srcBinding: u32,
    pub srcArrayElement: u32,
    pub dstSet: VkDescriptorSet,
    pub dstBinding: u32,
    pub dstArrayElement: u32,
    pub descriptorCount: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCopyDescriptorSet {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDescriptorSet>(); z::<u32>(); z::<u32>(); z::<VkDescriptorSet>(); z::<u32>(); z::<u32>(); z::<u32>(); };
pub type VkCullModeFlagBits = u32;
pub type VkCullModeFlags = u32;
pub type VkFrontFace = i32;
pub type VkPrimitiveTopology = i32;
pub type VkFilter = i32;
pub type VkSamplerMipmapMode = i32;
pub type VkSamplerAddressMode = i32;
pub type VkCompareOp = i32;
pub type VkBorderColor = i32;
pub type VkSamplerCreateFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSamplerCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkSamplerCreateFlags,
    pub magFilter: VkFilter,
    pub minFilter: VkFilter,
    pub mipmapMode: VkSamplerMipmapMode,
    pub addressModeU: VkSamplerAddressMode,
    pub addressModeV: VkSamplerAddressMode,
    pub addressModeW: VkSamplerAddressMode,
    pub mipLodBias: f32,
    pub anisotropyEnable: u32,
    pub maxAnisotropy: f32,
    pub compareEnable: u32,
    pub compareOp: VkCompareOp,
    pub minLod: f32,
    pub maxLod: f32,
    pub borderColor: VkBorderColor,
    pub unnormalizedCoordinates: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSamplerCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSamplerCreateFlags>(); z::<VkFilter>(); z::<VkFilter>(); z::<VkSamplerMipmapMode>(); z::<VkSamplerAddressMode>(); z::<VkSamplerAddressMode>(); z::<VkSamplerAddressMode>(); z::<f32>(); z::<u32>(); z::<f32>(); z::<u32>(); z::<VkCompareOp>(); z::<f32>(); z::<f32>(); z::<VkBorderColor>(); z::<u32>(); };
pub type VkSamplerReductionMode = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSamplerReductionModeCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub reductionMode: VkSamplerReductionMode,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSamplerReductionModeCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSamplerReductionMode>(); };
pub type VkBufferViewCreateFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferViewCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkBufferViewCreateFlags,
    pub buffer: VkBuffer,
    pub format: VkFormat,
    pub offset: u64,
    pub range: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferViewCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkBufferViewCreateFlags>(); z::<VkBuffer>(); z::<VkFormat>(); z::<u64>(); z::<u64>(); };
pub type VkDescriptorPoolCreateFlagBits = u32;
pub type VkEventCreateFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkEventCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkEventCreateFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkEventCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkEventCreateFlags>(); };
pub type VkPipelineCacheCreateFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineCacheCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineCacheCreateFlags,
    pub initialDataSize: usize,
    pub pInitialData: *const c_void,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineCacheCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineCacheCreateFlags>(); z::<usize>(); z::<*const c_void>(); };
pub type VkPipelineCacheHeaderVersion = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineCacheHeaderVersionOne {
    pub headerSize: u32,
    pub headerVersion: VkPipelineCacheHeaderVersion,
    pub vendorID: u32,
    pub deviceID: u32,
    pub pipelineCacheUUID: [u8; VK_UUID_SIZE as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineCacheHeaderVersionOne {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<VkPipelineCacheHeaderVersion>(); z::<u32>(); z::<u32>(); z::<[u8; VK_UUID_SIZE as usize]>(); };
pub type VkEvent = u64;
pub type VkPipelineStageFlagBits = u32;
pub type VkImageUsageFlagBits = u32;
pub type VkPolygonMode = i32;
pub type VkStencilOp = i32;
pub type VkLogicOp = i32;
pub type VkBlendOp = i32;
pub type VkBlendFactor = i32;
pub type VkIndexType = i32;
pub type VkStencilFaceFlagBits = u32;
pub type VkVertexInputRate = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVertexInputBindingDescription {
    pub binding: u32,
    pub stride: u32,
    pub inputRate: VkVertexInputRate,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVertexInputBindingDescription {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<VkVertexInputRate>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVertexInputAttributeDescription {
    pub location: u32,
    pub binding: u32,
    pub format: VkFormat,
    pub offset: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVertexInputAttributeDescription {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<VkFormat>(); z::<u32>(); };
pub type VkColorComponentFlagBits = u32;
pub type VkColorComponentFlags = u32;
pub type VkImageAspectFlagBits = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDrawIndirectCommand {
    pub vertexCount: u32,
    pub instanceCount: u32,
    pub firstVertex: u32,
    pub firstInstance: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDrawIndirectCommand {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDrawIndexedIndirectCommand {
    pub indexCount: u32,
    pub instanceCount: u32,
    pub firstIndex: u32,
    pub vertexOffset: i32,
    pub firstInstance: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDrawIndexedIndirectCommand {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<u32>(); z::<i32>(); z::<u32>(); };
pub type VkRenderPassCreateFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRenderPassCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkRenderPassCreateFlags,
    pub attachmentCount: u32,
    pub pAttachments: *const VkAttachmentDescription,
    pub subpassCount: u32,
    pub pSubpasses: *const VkSubpassDescription,
    pub dependencyCount: u32,
    pub pDependencies: *const VkSubpassDependency,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkRenderPassCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkRenderPassCreateFlags>(); z::<u32>(); z::<*const VkAttachmentDescription>(); z::<u32>(); z::<*const VkSubpassDescription>(); z::<u32>(); z::<*const VkSubpassDependency>(); };
pub type VkAttachmentDescriptionFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAttachmentDescription {
    pub flags: VkAttachmentDescriptionFlags,
    pub format: VkFormat,
    pub samples: VkSampleCountFlagBits,
    pub loadOp: VkAttachmentLoadOp,
    pub storeOp: VkAttachmentStoreOp,
    pub stencilLoadOp: VkAttachmentLoadOp,
    pub stencilStoreOp: VkAttachmentStoreOp,
    pub initialLayout: VkImageLayout,
    pub finalLayout: VkImageLayout,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkAttachmentDescription {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkAttachmentDescriptionFlags>(); z::<VkFormat>(); z::<VkSampleCountFlagBits>(); z::<VkAttachmentLoadOp>(); z::<VkAttachmentStoreOp>(); z::<VkAttachmentLoadOp>(); z::<VkAttachmentStoreOp>(); z::<VkImageLayout>(); z::<VkImageLayout>(); };
pub type VkSubpassDescriptionFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubpassDescription {
    pub flags: VkSubpassDescriptionFlags,
    pub pipelineBindPoint: VkPipelineBindPoint,
    pub inputAttachmentCount: u32,
    pub pInputAttachments: *const VkAttachmentReference,
    pub colorAttachmentCount: u32,
    pub pColorAttachments: *const VkAttachmentReference,
    pub pResolveAttachments: *const VkAttachmentReference,
    pub pDepthStencilAttachment: *const VkAttachmentReference,
    pub preserveAttachmentCount: u32,
    pub pPreserveAttachments: *const u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubpassDescription {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkSubpassDescriptionFlags>(); z::<VkPipelineBindPoint>(); z::<u32>(); z::<*const VkAttachmentReference>(); z::<u32>(); z::<*const VkAttachmentReference>(); z::<*const VkAttachmentReference>(); z::<*const VkAttachmentReference>(); z::<u32>(); z::<*const u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAttachmentReference {
    pub attachment: u32,
    pub layout: VkImageLayout,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkAttachmentReference {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<VkImageLayout>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubpassDependency {
    pub srcSubpass: u32,
    pub dstSubpass: u32,
    pub srcStageMask: VkPipelineStageFlags,
    pub dstStageMask: VkPipelineStageFlags,
    pub srcAccessMask: VkAccessFlags,
    pub dstAccessMask: VkAccessFlags,
    pub dependencyFlags: VkDependencyFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubpassDependency {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<VkPipelineStageFlags>(); z::<VkPipelineStageFlags>(); z::<VkAccessFlags>(); z::<VkAccessFlags>(); z::<VkDependencyFlags>(); };
pub type VkFramebufferCreateFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkFramebufferCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkFramebufferCreateFlags,
    pub renderPass: VkRenderPass,
    pub attachmentCount: u32,
    pub pAttachments: *const VkImageView,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkFramebufferCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkFramebufferCreateFlags>(); z::<VkRenderPass>(); z::<u32>(); z::<*const VkImageView>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRenderPassBeginInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub renderPass: VkRenderPass,
    pub framebuffer: VkFramebuffer,
    pub renderArea: VkRect2D,
    pub clearValueCount: u32,
    pub pClearValues: *const VkClearValue,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkRenderPassBeginInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkRenderPass>(); z::<VkFramebuffer>(); z::<VkRect2D>(); z::<u32>(); z::<*const VkClearValue>(); };
pub type VkSubpassContents = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageSubresource {
    pub aspectMask: VkImageAspectFlags,
    pub mipLevel: u32,
    pub arrayLayer: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageSubresource {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImageAspectFlags>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubresourceLayout {
    pub offset: u64,
    pub size: u64,
    pub rowPitch: u64,
    pub arrayPitch: u64,
    pub depthPitch: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubresourceLayout {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u64>(); z::<u64>(); z::<u64>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkOffset3D {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkOffset3D {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<i32>(); z::<i32>(); z::<i32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageSubresourceLayers {
    pub aspectMask: VkImageAspectFlags,
    pub mipLevel: u32,
    pub baseArrayLayer: u32,
    pub layerCount: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageSubresourceLayers {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImageAspectFlags>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferImageCopy {
    pub bufferOffset: u64,
    pub bufferRowLength: u32,
    pub bufferImageHeight: u32,
    pub imageSubresource: VkImageSubresourceLayers,
    pub imageOffset: VkOffset3D,
    pub imageExtent: VkExtent3D,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferImageCopy {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u64>(); z::<u32>(); z::<u32>(); z::<VkImageSubresourceLayers>(); z::<VkOffset3D>(); z::<VkExtent3D>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkClearAttachment {
    pub aspectMask: VkImageAspectFlags,
    pub colorAttachment: u32,
    pub clearValue: VkClearValue,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkClearAttachment {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImageAspectFlags>(); z::<u32>(); z::<VkClearValue>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkClearRect {
    pub rect: VkRect2D,
    pub baseArrayLayer: u32,
    pub layerCount: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkClearRect {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkRect2D>(); z::<u32>(); z::<u32>(); };
pub type VkPipelineVertexInputStateCreateFlags = u32;
pub type VkPipelineInputAssemblyStateCreateFlags = u32;
pub type VkPipelineTessellationStateCreateFlags = u32;
pub type VkPipelineViewportStateCreateFlags = u32;
pub type VkPipelineRasterizationStateCreateFlags = u32;
pub type VkPipelineMultisampleStateCreateFlags = u32;
pub type VkPipelineDepthStencilStateCreateFlags = u32;
pub type VkPipelineColorBlendStateCreateFlags = u32;
pub type VkPipelineDynamicStateCreateFlags = u32;
pub type VkDynamicState = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineVertexInputStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineVertexInputStateCreateFlags,
    pub vertexBindingDescriptionCount: u32,
    pub pVertexBindingDescriptions: *const VkVertexInputBindingDescription,
    pub vertexAttributeDescriptionCount: u32,
    pub pVertexAttributeDescriptions: *const VkVertexInputAttributeDescription,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineVertexInputStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineVertexInputStateCreateFlags>(); z::<u32>(); z::<*const VkVertexInputBindingDescription>(); z::<u32>(); z::<*const VkVertexInputAttributeDescription>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineInputAssemblyStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineInputAssemblyStateCreateFlags,
    pub topology: VkPrimitiveTopology,
    pub primitiveRestartEnable: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineInputAssemblyStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineInputAssemblyStateCreateFlags>(); z::<VkPrimitiveTopology>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineTessellationStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineTessellationStateCreateFlags,
    pub patchControlPoints: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineTessellationStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineTessellationStateCreateFlags>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineViewportStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineViewportStateCreateFlags,
    pub viewportCount: u32,
    pub pViewports: *const VkViewport,
    pub scissorCount: u32,
    pub pScissors: *const VkRect2D,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineViewportStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineViewportStateCreateFlags>(); z::<u32>(); z::<*const VkViewport>(); z::<u32>(); z::<*const VkRect2D>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineRasterizationStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineRasterizationStateCreateFlags,
    pub depthClampEnable: u32,
    pub rasterizerDiscardEnable: u32,
    pub polygonMode: VkPolygonMode,
    pub cullMode: VkCullModeFlags,
    pub frontFace: VkFrontFace,
    pub depthBiasEnable: u32,
    pub depthBiasConstantFactor: f32,
    pub depthBiasClamp: f32,
    pub depthBiasSlopeFactor: f32,
    pub lineWidth: f32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineRasterizationStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineRasterizationStateCreateFlags>(); z::<u32>(); z::<u32>(); z::<VkPolygonMode>(); z::<VkCullModeFlags>(); z::<VkFrontFace>(); z::<u32>(); z::<f32>(); z::<f32>(); z::<f32>(); z::<f32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineMultisampleStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineMultisampleStateCreateFlags,
    pub rasterizationSamples: VkSampleCountFlagBits,
    pub sampleShadingEnable: u32,
    pub minSampleShading: f32,
    pub pSampleMask: *const u32,
    pub alphaToCoverageEnable: u32,
    pub alphaToOneEnable: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineMultisampleStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineMultisampleStateCreateFlags>(); z::<VkSampleCountFlagBits>(); z::<u32>(); z::<f32>(); z::<*const u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineDepthStencilStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineDepthStencilStateCreateFlags,
    pub depthTestEnable: u32,
    pub depthWriteEnable: u32,
    pub depthCompareOp: VkCompareOp,
    pub depthBoundsTestEnable: u32,
    pub stencilTestEnable: u32,
    pub front: VkStencilOpState,
    pub back: VkStencilOpState,
    pub minDepthBounds: f32,
    pub maxDepthBounds: f32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineDepthStencilStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineDepthStencilStateCreateFlags>(); z::<u32>(); z::<u32>(); z::<VkCompareOp>(); z::<u32>(); z::<u32>(); z::<VkStencilOpState>(); z::<VkStencilOpState>(); z::<f32>(); z::<f32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkStencilOpState {
    pub failOp: VkStencilOp,
    pub passOp: VkStencilOp,
    pub depthFailOp: VkStencilOp,
    pub compareOp: VkCompareOp,
    pub compareMask: u32,
    pub writeMask: u32,
    pub reference: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkStencilOpState {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStencilOp>(); z::<VkStencilOp>(); z::<VkStencilOp>(); z::<VkCompareOp>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineColorBlendAttachmentState {
    pub blendEnable: u32,
    pub srcColorBlendFactor: VkBlendFactor,
    pub dstColorBlendFactor: VkBlendFactor,
    pub colorBlendOp: VkBlendOp,
    pub srcAlphaBlendFactor: VkBlendFactor,
    pub dstAlphaBlendFactor: VkBlendFactor,
    pub alphaBlendOp: VkBlendOp,
    pub colorWriteMask: VkColorComponentFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineColorBlendAttachmentState {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<VkBlendFactor>(); z::<VkBlendFactor>(); z::<VkBlendOp>(); z::<VkBlendFactor>(); z::<VkBlendFactor>(); z::<VkBlendOp>(); z::<VkColorComponentFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineColorBlendStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineColorBlendStateCreateFlags,
    pub logicOpEnable: u32,
    pub logicOp: VkLogicOp,
    pub attachmentCount: u32,
    pub pAttachments: *const VkPipelineColorBlendAttachmentState,
    pub blendConstants: [f32; 4],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineColorBlendStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineColorBlendStateCreateFlags>(); z::<u32>(); z::<VkLogicOp>(); z::<u32>(); z::<*const VkPipelineColorBlendAttachmentState>(); z::<[f32; 4]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineDynamicStateCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineDynamicStateCreateFlags,
    pub dynamicStateCount: u32,
    pub pDynamicStates: *const VkDynamicState,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineDynamicStateCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineDynamicStateCreateFlags>(); z::<u32>(); z::<*const VkDynamicState>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkGraphicsPipelineCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPipelineCreateFlags,
    pub stageCount: u32,
    pub pStages: *const VkPipelineShaderStageCreateInfo,
    pub pVertexInputState: *const VkPipelineVertexInputStateCreateInfo,
    pub pInputAssemblyState: *const VkPipelineInputAssemblyStateCreateInfo,
    pub pTessellationState: *const VkPipelineTessellationStateCreateInfo,
    pub pViewportState: *const VkPipelineViewportStateCreateInfo,
    pub pRasterizationState: *const VkPipelineRasterizationStateCreateInfo,
    pub pMultisampleState: *const VkPipelineMultisampleStateCreateInfo,
    pub pDepthStencilState: *const VkPipelineDepthStencilStateCreateInfo,
    pub pColorBlendState: *const VkPipelineColorBlendStateCreateInfo,
    pub pDynamicState: *const VkPipelineDynamicStateCreateInfo,
    pub layout: VkPipelineLayout,
    pub renderPass: VkRenderPass,
    pub subpass: u32,
    pub basePipelineHandle: VkPipeline,
    pub basePipelineIndex: i32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkGraphicsPipelineCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineCreateFlags>(); z::<u32>(); z::<*const VkPipelineShaderStageCreateInfo>(); z::<*const VkPipelineVertexInputStateCreateInfo>(); z::<*const VkPipelineInputAssemblyStateCreateInfo>(); z::<*const VkPipelineTessellationStateCreateInfo>(); z::<*const VkPipelineViewportStateCreateInfo>(); z::<*const VkPipelineRasterizationStateCreateInfo>(); z::<*const VkPipelineMultisampleStateCreateInfo>(); z::<*const VkPipelineDepthStencilStateCreateInfo>(); z::<*const VkPipelineColorBlendStateCreateInfo>(); z::<*const VkPipelineDynamicStateCreateInfo>(); z::<VkPipelineLayout>(); z::<VkRenderPass>(); z::<u32>(); z::<VkPipeline>(); z::<i32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineRenderingCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub viewMask: u32,
    pub colorAttachmentCount: u32,
    pub pColorAttachmentFormats: *const VkFormat,
    pub depthAttachmentFormat: VkFormat,
    pub stencilAttachmentFormat: VkFormat,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineRenderingCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<u32>(); z::<*const VkFormat>(); z::<VkFormat>(); z::<VkFormat>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRenderPassMultiviewCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub subpassCount: u32,
    pub pViewMasks: *const u32,
    pub dependencyCount: u32,
    pub pViewOffsets: *const i32,
    pub correlationMaskCount: u32,
    pub pCorrelationMasks: *const u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkRenderPassMultiviewCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const u32>(); z::<u32>(); z::<*const i32>(); z::<u32>(); z::<*const u32>(); };
pub type VkQueryPool = u64;
pub type VkQueryType = i32;
pub type VkQueryPoolCreateFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkQueryPoolCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkQueryPoolCreateFlags,
    pub queryType: VkQueryType,
    pub queryCount: u32,
    pub pipelineStatistics: VkQueryPipelineStatisticFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkQueryPoolCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkQueryPoolCreateFlags>(); z::<VkQueryType>(); z::<u32>(); z::<VkQueryPipelineStatisticFlags>(); };
pub type VkQueryResultFlagBits = u32;
pub type VkQueryResultFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDeviceMemoryOpaqueCaptureAddressInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub memory: VkDeviceMemory,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDeviceMemoryOpaqueCaptureAddressInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDeviceMemory>(); };
pub type VkFramebufferCreateFlagBits = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRenderPassAttachmentBeginInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub attachmentCount: u32,
    pub pAttachments: *const VkImageView,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkRenderPassAttachmentBeginInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const VkImageView>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAttachmentReferenceStencilLayout {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub stencilLayout: VkImageLayout,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkAttachmentReferenceStencilLayout {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkImageLayout>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkConformanceVersion {
    pub major: u8,
    pub minor: u8,
    pub subminor: u8,
    pub patch: u8,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkConformanceVersion {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); };
pub type VkShaderFloatControlsIndependence = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceVulkan11Properties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub deviceUUID: [u8; VK_UUID_SIZE as usize],
    pub driverUUID: [u8; VK_UUID_SIZE as usize],
    pub deviceLUID: [u8; VK_LUID_SIZE as usize],
    pub deviceNodeMask: u32,
    pub deviceLUIDValid: u32,
    pub subgroupSize: u32,
    pub subgroupSupportedStages: VkShaderStageFlags,
    pub subgroupSupportedOperations: VkSubgroupFeatureFlags,
    pub subgroupQuadOperationsInAllStages: u32,
    pub pointClippingBehavior: VkPointClippingBehavior,
    pub maxMultiviewViewCount: u32,
    pub maxMultiviewInstanceIndex: u32,
    pub protectedNoFault: u32,
    pub maxPerSetDescriptors: u32,
    pub maxMemoryAllocationSize: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceVulkan11Properties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<[u8; VK_UUID_SIZE as usize]>(); z::<[u8; VK_UUID_SIZE as usize]>(); z::<[u8; VK_LUID_SIZE as usize]>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<VkShaderStageFlags>(); z::<VkSubgroupFeatureFlags>(); z::<u32>(); z::<VkPointClippingBehavior>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceVulkan12Properties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub driverID: VkDriverId,
    pub driverName: [c_char; VK_MAX_DRIVER_NAME_SIZE as usize],
    pub driverInfo: [c_char; VK_MAX_DRIVER_INFO_SIZE as usize],
    pub conformanceVersion: VkConformanceVersion,
    pub denormBehaviorIndependence: VkShaderFloatControlsIndependence,
    pub roundingModeIndependence: VkShaderFloatControlsIndependence,
    pub shaderSignedZeroInfNanPreserveFloat16: u32,
    pub shaderSignedZeroInfNanPreserveFloat32: u32,
    pub shaderSignedZeroInfNanPreserveFloat64: u32,
    pub shaderDenormPreserveFloat16: u32,
    pub shaderDenormPreserveFloat32: u32,
    pub shaderDenormPreserveFloat64: u32,
    pub shaderDenormFlushToZeroFloat16: u32,
    pub shaderDenormFlushToZeroFloat32: u32,
    pub shaderDenormFlushToZeroFloat64: u32,
    pub shaderRoundingModeRTEFloat16: u32,
    pub shaderRoundingModeRTEFloat32: u32,
    pub shaderRoundingModeRTEFloat64: u32,
    pub shaderRoundingModeRTZFloat16: u32,
    pub shaderRoundingModeRTZFloat32: u32,
    pub shaderRoundingModeRTZFloat64: u32,
    pub maxUpdateAfterBindDescriptorsInAllPools: u32,
    pub shaderUniformBufferArrayNonUniformIndexingNative: u32,
    pub shaderSampledImageArrayNonUniformIndexingNative: u32,
    pub shaderStorageBufferArrayNonUniformIndexingNative: u32,
    pub shaderStorageImageArrayNonUniformIndexingNative: u32,
    pub shaderInputAttachmentArrayNonUniformIndexingNative: u32,
    pub robustBufferAccessUpdateAfterBind: u32,
    pub quadDivergentImplicitLod: u32,
    pub maxPerStageDescriptorUpdateAfterBindSamplers: u32,
    pub maxPerStageDescriptorUpdateAfterBindUniformBuffers: u32,
    pub maxPerStageDescriptorUpdateAfterBindStorageBuffers: u32,
    pub maxPerStageDescriptorUpdateAfterBindSampledImages: u32,
    pub maxPerStageDescriptorUpdateAfterBindStorageImages: u32,
    pub maxPerStageDescriptorUpdateAfterBindInputAttachments: u32,
    pub maxPerStageUpdateAfterBindResources: u32,
    pub maxDescriptorSetUpdateAfterBindSamplers: u32,
    pub maxDescriptorSetUpdateAfterBindUniformBuffers: u32,
    pub maxDescriptorSetUpdateAfterBindUniformBuffersDynamic: u32,
    pub maxDescriptorSetUpdateAfterBindStorageBuffers: u32,
    pub maxDescriptorSetUpdateAfterBindStorageBuffersDynamic: u32,
    pub maxDescriptorSetUpdateAfterBindSampledImages: u32,
    pub maxDescriptorSetUpdateAfterBindStorageImages: u32,
    pub maxDescriptorSetUpdateAfterBindInputAttachments: u32,
    pub supportedDepthResolveModes: VkResolveModeFlags,
    pub supportedStencilResolveModes: VkResolveModeFlags,
    pub independentResolveNone: u32,
    pub independentResolve: u32,
    pub filterMinmaxSingleComponentFormats: u32,
    pub filterMinmaxImageComponentMapping: u32,
    pub maxTimelineSemaphoreValueDifference: u64,
    pub framebufferIntegerColorSampleCounts: VkSampleCountFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceVulkan12Properties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkDriverId>(); z::<[c_char; VK_MAX_DRIVER_NAME_SIZE as usize]>(); z::<[c_char; VK_MAX_DRIVER_INFO_SIZE as usize]>(); z::<VkConformanceVersion>(); z::<VkShaderFloatControlsIndependence>(); z::<VkShaderFloatControlsIndependence>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<VkResolveModeFlags>(); z::<VkResolveModeFlags>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u64>(); z::<VkSampleCountFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceDriverProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub driverID: VkDriverId,
    pub driverName: [c_char; VK_MAX_DRIVER_NAME_SIZE as usize],
    pub driverInfo: [c_char; VK_MAX_DRIVER_INFO_SIZE as usize],
    pub conformanceVersion: VkConformanceVersion,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceDriverProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkDriverId>(); z::<[c_char; VK_MAX_DRIVER_NAME_SIZE as usize]>(); z::<[c_char; VK_MAX_DRIVER_INFO_SIZE as usize]>(); z::<VkConformanceVersion>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceFloatControlsProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub denormBehaviorIndependence: VkShaderFloatControlsIndependence,
    pub roundingModeIndependence: VkShaderFloatControlsIndependence,
    pub shaderSignedZeroInfNanPreserveFloat16: u32,
    pub shaderSignedZeroInfNanPreserveFloat32: u32,
    pub shaderSignedZeroInfNanPreserveFloat64: u32,
    pub shaderDenormPreserveFloat16: u32,
    pub shaderDenormPreserveFloat32: u32,
    pub shaderDenormPreserveFloat64: u32,
    pub shaderDenormFlushToZeroFloat16: u32,
    pub shaderDenormFlushToZeroFloat32: u32,
    pub shaderDenormFlushToZeroFloat64: u32,
    pub shaderRoundingModeRTEFloat16: u32,
    pub shaderRoundingModeRTEFloat32: u32,
    pub shaderRoundingModeRTEFloat64: u32,
    pub shaderRoundingModeRTZFloat16: u32,
    pub shaderRoundingModeRTZFloat32: u32,
    pub shaderRoundingModeRTZFloat64: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceFloatControlsProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkShaderFloatControlsIndependence>(); z::<VkShaderFloatControlsIndependence>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceDescriptorIndexingProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxUpdateAfterBindDescriptorsInAllPools: u32,
    pub shaderUniformBufferArrayNonUniformIndexingNative: u32,
    pub shaderSampledImageArrayNonUniformIndexingNative: u32,
    pub shaderStorageBufferArrayNonUniformIndexingNative: u32,
    pub shaderStorageImageArrayNonUniformIndexingNative: u32,
    pub shaderInputAttachmentArrayNonUniformIndexingNative: u32,
    pub robustBufferAccessUpdateAfterBind: u32,
    pub quadDivergentImplicitLod: u32,
    pub maxPerStageDescriptorUpdateAfterBindSamplers: u32,
    pub maxPerStageDescriptorUpdateAfterBindUniformBuffers: u32,
    pub maxPerStageDescriptorUpdateAfterBindStorageBuffers: u32,
    pub maxPerStageDescriptorUpdateAfterBindSampledImages: u32,
    pub maxPerStageDescriptorUpdateAfterBindStorageImages: u32,
    pub maxPerStageDescriptorUpdateAfterBindInputAttachments: u32,
    pub maxPerStageUpdateAfterBindResources: u32,
    pub maxDescriptorSetUpdateAfterBindSamplers: u32,
    pub maxDescriptorSetUpdateAfterBindUniformBuffers: u32,
    pub maxDescriptorSetUpdateAfterBindUniformBuffersDynamic: u32,
    pub maxDescriptorSetUpdateAfterBindStorageBuffers: u32,
    pub maxDescriptorSetUpdateAfterBindStorageBuffersDynamic: u32,
    pub maxDescriptorSetUpdateAfterBindSampledImages: u32,
    pub maxDescriptorSetUpdateAfterBindStorageImages: u32,
    pub maxDescriptorSetUpdateAfterBindInputAttachments: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceDescriptorIndexingProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceSamplerFilterMinmaxProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub filterMinmaxSingleComponentFormats: u32,
    pub filterMinmaxImageComponentMapping: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceSamplerFilterMinmaxProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageCopy {
    pub srcSubresource: VkImageSubresourceLayers,
    pub srcOffset: VkOffset3D,
    pub dstSubresource: VkImageSubresourceLayers,
    pub dstOffset: VkOffset3D,
    pub extent: VkExtent3D,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageCopy {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImageSubresourceLayers>(); z::<VkOffset3D>(); z::<VkImageSubresourceLayers>(); z::<VkOffset3D>(); z::<VkExtent3D>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageBlit {
    pub srcSubresource: VkImageSubresourceLayers,
    pub srcOffsets: [VkOffset3D; 2],
    pub dstSubresource: VkImageSubresourceLayers,
    pub dstOffsets: [VkOffset3D; 2],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageBlit {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImageSubresourceLayers>(); z::<[VkOffset3D; 2]>(); z::<VkImageSubresourceLayers>(); z::<[VkOffset3D; 2]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageResolve {
    pub srcSubresource: VkImageSubresourceLayers,
    pub srcOffset: VkOffset3D,
    pub dstSubresource: VkImageSubresourceLayers,
    pub dstOffset: VkOffset3D,
    pub extent: VkExtent3D,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageResolve {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImageSubresourceLayers>(); z::<VkOffset3D>(); z::<VkImageSubresourceLayers>(); z::<VkOffset3D>(); z::<VkExtent3D>(); };
pub type VkSparseMemoryBindFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSparseMemoryBind {
    pub resourceOffset: u64,
    pub size: u64,
    pub memory: VkDeviceMemory,
    pub memoryOffset: u64,
    pub flags: VkSparseMemoryBindFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSparseMemoryBind {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u64>(); z::<u64>(); z::<VkDeviceMemory>(); z::<u64>(); z::<VkSparseMemoryBindFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSparseBufferMemoryBindInfo {
    pub buffer: VkBuffer,
    pub bindCount: u32,
    pub pBinds: *const VkSparseMemoryBind,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSparseBufferMemoryBindInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkBuffer>(); z::<u32>(); z::<*const VkSparseMemoryBind>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSparseImageOpaqueMemoryBindInfo {
    pub image: VkImage,
    pub bindCount: u32,
    pub pBinds: *const VkSparseMemoryBind,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSparseImageOpaqueMemoryBindInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImage>(); z::<u32>(); z::<*const VkSparseMemoryBind>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSparseImageMemoryBind {
    pub subresource: VkImageSubresource,
    pub offset: VkOffset3D,
    pub extent: VkExtent3D,
    pub memory: VkDeviceMemory,
    pub memoryOffset: u64,
    pub flags: VkSparseMemoryBindFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSparseImageMemoryBind {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImageSubresource>(); z::<VkOffset3D>(); z::<VkExtent3D>(); z::<VkDeviceMemory>(); z::<u64>(); z::<VkSparseMemoryBindFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSparseImageMemoryBindInfo {
    pub image: VkImage,
    pub bindCount: u32,
    pub pBinds: *const VkSparseImageMemoryBind,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSparseImageMemoryBindInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkImage>(); z::<u32>(); z::<*const VkSparseImageMemoryBind>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBindSparseInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub waitSemaphoreCount: u32,
    pub pWaitSemaphores: *const VkSemaphore,
    pub bufferBindCount: u32,
    pub pBufferBinds: *const VkSparseBufferMemoryBindInfo,
    pub imageOpaqueBindCount: u32,
    pub pImageOpaqueBinds: *const VkSparseImageOpaqueMemoryBindInfo,
    pub imageBindCount: u32,
    pub pImageBinds: *const VkSparseImageMemoryBindInfo,
    pub signalSemaphoreCount: u32,
    pub pSignalSemaphores: *const VkSemaphore,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBindSparseInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const VkSemaphore>(); z::<u32>(); z::<*const VkSparseBufferMemoryBindInfo>(); z::<u32>(); z::<*const VkSparseImageOpaqueMemoryBindInfo>(); z::<u32>(); z::<*const VkSparseImageMemoryBindInfo>(); z::<u32>(); z::<*const VkSemaphore>(); };
pub type VkSurfaceKHR = u64;
pub type VkSwapchainKHR = u64;
pub type VkSurfaceTransformFlagBitsKHR = u32;
pub type VkSurfaceTransformFlagsKHR = u32;
pub type VkPresentModeKHR = i32;
pub type VkColorSpaceKHR = i32;
pub type VkCompositeAlphaFlagBitsKHR = u32;
pub type VkCompositeAlphaFlagsKHR = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSurfaceCapabilitiesKHR {
    pub minImageCount: u32,
    pub maxImageCount: u32,
    pub currentExtent: VkExtent2D,
    pub minImageExtent: VkExtent2D,
    pub maxImageExtent: VkExtent2D,
    pub maxImageArrayLayers: u32,
    pub supportedTransforms: VkSurfaceTransformFlagsKHR,
    pub currentTransform: VkSurfaceTransformFlagBitsKHR,
    pub supportedCompositeAlpha: VkCompositeAlphaFlagsKHR,
    pub supportedUsageFlags: VkImageUsageFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSurfaceCapabilitiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u32>(); z::<u32>(); z::<VkExtent2D>(); z::<VkExtent2D>(); z::<VkExtent2D>(); z::<u32>(); z::<VkSurfaceTransformFlagsKHR>(); z::<VkSurfaceTransformFlagBitsKHR>(); z::<VkCompositeAlphaFlagsKHR>(); z::<VkImageUsageFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSurfaceFormatKHR {
    pub format: VkFormat,
    pub colorSpace: VkColorSpaceKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSurfaceFormatKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkFormat>(); z::<VkColorSpaceKHR>(); };
pub type VkWaylandSurfaceCreateFlagsKHR = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkWaylandSurfaceCreateInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkWaylandSurfaceCreateFlagsKHR,
    pub display: *mut c_void,
    pub surface: *mut c_void,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkWaylandSurfaceCreateInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkWaylandSurfaceCreateFlagsKHR>(); z::<*mut c_void>(); z::<*mut c_void>(); };
pub type VkSwapchainCreateFlagBitsKHR = u32;
pub type VkSwapchainCreateFlagsKHR = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSwapchainCreateInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkSwapchainCreateFlagsKHR,
    pub surface: VkSurfaceKHR,
    pub minImageCount: u32,
    pub imageFormat: VkFormat,
    pub imageColorSpace: VkColorSpaceKHR,
    pub imageExtent: VkExtent2D,
    pub imageArrayLayers: u32,
    pub imageUsage: VkImageUsageFlags,
    pub imageSharingMode: VkSharingMode,
    pub queueFamilyIndexCount: u32,
    pub pQueueFamilyIndices: *const u32,
    pub preTransform: VkSurfaceTransformFlagBitsKHR,
    pub compositeAlpha: VkCompositeAlphaFlagBitsKHR,
    pub presentMode: VkPresentModeKHR,
    pub clipped: u32,
    pub oldSwapchain: VkSwapchainKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSwapchainCreateInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSwapchainCreateFlagsKHR>(); z::<VkSurfaceKHR>(); z::<u32>(); z::<VkFormat>(); z::<VkColorSpaceKHR>(); z::<VkExtent2D>(); z::<u32>(); z::<VkImageUsageFlags>(); z::<VkSharingMode>(); z::<u32>(); z::<*const u32>(); z::<VkSurfaceTransformFlagBitsKHR>(); z::<VkCompositeAlphaFlagBitsKHR>(); z::<VkPresentModeKHR>(); z::<u32>(); z::<VkSwapchainKHR>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPresentInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub waitSemaphoreCount: u32,
    pub pWaitSemaphores: *const VkSemaphore,
    pub swapchainCount: u32,
    pub pSwapchains: *const VkSwapchainKHR,
    pub pImageIndices: *const u32,
    pub pResults: *mut VkResult,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPresentInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const VkSemaphore>(); z::<u32>(); z::<*const VkSwapchainKHR>(); z::<*const u32>(); z::<*mut VkResult>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAcquireNextImageInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub swapchain: VkSwapchainKHR,
    pub timeout: u64,
    pub semaphore: VkSemaphore,
    pub fence: VkFence,
    pub deviceMask: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkAcquireNextImageInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSwapchainKHR>(); z::<u64>(); z::<VkSemaphore>(); z::<VkFence>(); z::<u32>(); };
pub type VkDeviceGroupPresentModeFlagBitsKHR = u32;
pub type VkDeviceGroupPresentModeFlagsKHR = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDeviceGroupPresentCapabilitiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub presentMask: [u32; VK_MAX_DEVICE_GROUP_SIZE as usize],
    pub modes: VkDeviceGroupPresentModeFlagsKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDeviceGroupPresentCapabilitiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<[u32; VK_MAX_DEVICE_GROUP_SIZE as usize]>(); z::<VkDeviceGroupPresentModeFlagsKHR>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageSwapchainCreateInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub swapchain: VkSwapchainKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageSwapchainCreateInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSwapchainKHR>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBindImageMemorySwapchainInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub swapchain: VkSwapchainKHR,
    pub imageIndex: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBindImageMemorySwapchainInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSwapchainKHR>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageViewUsageCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub usage: VkImageUsageFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageViewUsageCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImageUsageFlags>(); };
pub type VkCommandPoolCreateFlagBits = u32;
pub type VkCommandBufferUsageFlagBits = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceToolProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub name: [c_char; VK_MAX_EXTENSION_NAME_SIZE as usize],
    pub version: [c_char; VK_MAX_EXTENSION_NAME_SIZE as usize],
    pub purposes: VkToolPurposeFlags,
    pub description: [c_char; VK_MAX_DESCRIPTION_SIZE as usize],
    pub layer: [c_char; VK_MAX_EXTENSION_NAME_SIZE as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceToolProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<[c_char; VK_MAX_EXTENSION_NAME_SIZE as usize]>(); z::<[c_char; VK_MAX_EXTENSION_NAME_SIZE as usize]>(); z::<VkToolPurposeFlags>(); z::<[c_char; VK_MAX_DESCRIPTION_SIZE as usize]>(); z::<[c_char; VK_MAX_EXTENSION_NAME_SIZE as usize]>(); };
pub type VkToolPurposeFlags = u32;
pub type VkToolPurposeFlagBits = u32;
pub type VkPrivateDataSlot = u64;
pub type VkPrivateDataSlotCreateFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPrivateDataSlotCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkPrivateDataSlotCreateFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPrivateDataSlotCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPrivateDataSlotCreateFlags>(); };
pub type VkObjectType = i32;
pub type VkPipelineCreateFlagBits = u32;
pub type VkPipelineStageFlagBits2 = u64;
pub type VkPipelineStageFlags2 = u64;
pub type VkAccessFlagBits2 = u64;
pub type VkAccessFlags2 = u64;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryBarrier2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcStageMask: VkPipelineStageFlags2,
    pub srcAccessMask: VkAccessFlags2,
    pub dstStageMask: VkPipelineStageFlags2,
    pub dstAccessMask: VkAccessFlags2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkMemoryBarrier2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineStageFlags2>(); z::<VkAccessFlags2>(); z::<VkPipelineStageFlags2>(); z::<VkAccessFlags2>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferMemoryBarrier2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcStageMask: VkPipelineStageFlags2,
    pub srcAccessMask: VkAccessFlags2,
    pub dstStageMask: VkPipelineStageFlags2,
    pub dstAccessMask: VkAccessFlags2,
    pub srcQueueFamilyIndex: u32,
    pub dstQueueFamilyIndex: u32,
    pub buffer: VkBuffer,
    pub offset: u64,
    pub size: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferMemoryBarrier2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineStageFlags2>(); z::<VkAccessFlags2>(); z::<VkPipelineStageFlags2>(); z::<VkAccessFlags2>(); z::<u32>(); z::<u32>(); z::<VkBuffer>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageMemoryBarrier2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcStageMask: VkPipelineStageFlags2,
    pub srcAccessMask: VkAccessFlags2,
    pub dstStageMask: VkPipelineStageFlags2,
    pub dstAccessMask: VkAccessFlags2,
    pub oldLayout: VkImageLayout,
    pub newLayout: VkImageLayout,
    pub srcQueueFamilyIndex: u32,
    pub dstQueueFamilyIndex: u32,
    pub image: VkImage,
    pub subresourceRange: VkImageSubresourceRange,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageMemoryBarrier2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkPipelineStageFlags2>(); z::<VkAccessFlags2>(); z::<VkPipelineStageFlags2>(); z::<VkAccessFlags2>(); z::<VkImageLayout>(); z::<VkImageLayout>(); z::<u32>(); z::<u32>(); z::<VkImage>(); z::<VkImageSubresourceRange>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDependencyInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub dependencyFlags: VkDependencyFlags,
    pub memoryBarrierCount: u32,
    pub pMemoryBarriers: *const VkMemoryBarrier2,
    pub bufferMemoryBarrierCount: u32,
    pub pBufferMemoryBarriers: *const VkBufferMemoryBarrier2,
    pub imageMemoryBarrierCount: u32,
    pub pImageMemoryBarriers: *const VkImageMemoryBarrier2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDependencyInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkDependencyFlags>(); z::<u32>(); z::<*const VkMemoryBarrier2>(); z::<u32>(); z::<*const VkBufferMemoryBarrier2>(); z::<u32>(); z::<*const VkImageMemoryBarrier2>(); };
pub type VkSubmitFlags = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSemaphoreSubmitInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub semaphore: VkSemaphore,
    pub value: u64,
    pub stageMask: VkPipelineStageFlags2,
    pub deviceIndex: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSemaphoreSubmitInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSemaphore>(); z::<u64>(); z::<VkPipelineStageFlags2>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCommandBufferSubmitInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub commandBuffer: VkCommandBuffer,
    pub deviceMask: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCommandBufferSubmitInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkCommandBuffer>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubmitInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkSubmitFlags,
    pub waitSemaphoreInfoCount: u32,
    pub pWaitSemaphoreInfos: *const VkSemaphoreSubmitInfo,
    pub commandBufferInfoCount: u32,
    pub pCommandBufferInfos: *const VkCommandBufferSubmitInfo,
    pub signalSemaphoreInfoCount: u32,
    pub pSignalSemaphoreInfos: *const VkSemaphoreSubmitInfo,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkSubmitInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkSubmitFlags>(); z::<u32>(); z::<*const VkSemaphoreSubmitInfo>(); z::<u32>(); z::<*const VkCommandBufferSubmitInfo>(); z::<u32>(); z::<*const VkSemaphoreSubmitInfo>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferCopy2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcOffset: u64,
    pub dstOffset: u64,
    pub size: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferCopy2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u64>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCopyBufferInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcBuffer: VkBuffer,
    pub dstBuffer: VkBuffer,
    pub regionCount: u32,
    pub pRegions: *const VkBufferCopy2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCopyBufferInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkBuffer>(); z::<VkBuffer>(); z::<u32>(); z::<*const VkBufferCopy2>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageCopy2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcSubresource: VkImageSubresourceLayers,
    pub srcOffset: VkOffset3D,
    pub dstSubresource: VkImageSubresourceLayers,
    pub dstOffset: VkOffset3D,
    pub extent: VkExtent3D,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageCopy2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImageSubresourceLayers>(); z::<VkOffset3D>(); z::<VkImageSubresourceLayers>(); z::<VkOffset3D>(); z::<VkExtent3D>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCopyImageInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcImage: VkImage,
    pub srcImageLayout: VkImageLayout,
    pub dstImage: VkImage,
    pub dstImageLayout: VkImageLayout,
    pub regionCount: u32,
    pub pRegions: *const VkImageCopy2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCopyImageInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImage>(); z::<VkImageLayout>(); z::<VkImage>(); z::<VkImageLayout>(); z::<u32>(); z::<*const VkImageCopy2>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferImageCopy2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub bufferOffset: u64,
    pub bufferRowLength: u32,
    pub bufferImageHeight: u32,
    pub imageSubresource: VkImageSubresourceLayers,
    pub imageOffset: VkOffset3D,
    pub imageExtent: VkExtent3D,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBufferImageCopy2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u64>(); z::<u32>(); z::<u32>(); z::<VkImageSubresourceLayers>(); z::<VkOffset3D>(); z::<VkExtent3D>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCopyBufferToImageInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcBuffer: VkBuffer,
    pub dstImage: VkImage,
    pub dstImageLayout: VkImageLayout,
    pub regionCount: u32,
    pub pRegions: *const VkBufferImageCopy2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCopyBufferToImageInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkBuffer>(); z::<VkImage>(); z::<VkImageLayout>(); z::<u32>(); z::<*const VkBufferImageCopy2>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCopyImageToBufferInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcImage: VkImage,
    pub srcImageLayout: VkImageLayout,
    pub dstBuffer: VkBuffer,
    pub regionCount: u32,
    pub pRegions: *const VkBufferImageCopy2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCopyImageToBufferInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImage>(); z::<VkImageLayout>(); z::<VkBuffer>(); z::<u32>(); z::<*const VkBufferImageCopy2>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageBlit2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcSubresource: VkImageSubresourceLayers,
    pub srcOffsets: [VkOffset3D; 2],
    pub dstSubresource: VkImageSubresourceLayers,
    pub dstOffsets: [VkOffset3D; 2],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageBlit2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImageSubresourceLayers>(); z::<[VkOffset3D; 2]>(); z::<VkImageSubresourceLayers>(); z::<[VkOffset3D; 2]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBlitImageInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcImage: VkImage,
    pub srcImageLayout: VkImageLayout,
    pub dstImage: VkImage,
    pub dstImageLayout: VkImageLayout,
    pub regionCount: u32,
    pub pRegions: *const VkImageBlit2,
    pub filter: VkFilter,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBlitImageInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImage>(); z::<VkImageLayout>(); z::<VkImage>(); z::<VkImageLayout>(); z::<u32>(); z::<*const VkImageBlit2>(); z::<VkFilter>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageResolve2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcSubresource: VkImageSubresourceLayers,
    pub srcOffset: VkOffset3D,
    pub dstSubresource: VkImageSubresourceLayers,
    pub dstOffset: VkOffset3D,
    pub extent: VkExtent3D,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkImageResolve2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImageSubresourceLayers>(); z::<VkOffset3D>(); z::<VkImageSubresourceLayers>(); z::<VkOffset3D>(); z::<VkExtent3D>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkResolveImageInfo2 {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub srcImage: VkImage,
    pub srcImageLayout: VkImageLayout,
    pub dstImage: VkImage,
    pub dstImageLayout: VkImageLayout,
    pub regionCount: u32,
    pub pRegions: *const VkImageResolve2,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkResolveImageInfo2 {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImage>(); z::<VkImageLayout>(); z::<VkImage>(); z::<VkImageLayout>(); z::<u32>(); z::<*const VkImageResolve2>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDeviceBufferMemoryRequirements {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub pCreateInfo: *const VkBufferCreateInfo,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDeviceBufferMemoryRequirements {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<*const VkBufferCreateInfo>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDeviceImageMemoryRequirements {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub pCreateInfo: *const VkImageCreateInfo,
    pub planeAspect: VkImageAspectFlagBits,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDeviceImageMemoryRequirements {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<*const VkImageCreateInfo>(); z::<VkImageAspectFlagBits>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceVulkan13Properties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub minSubgroupSize: u32,
    pub maxSubgroupSize: u32,
    pub maxComputeWorkgroupSubgroups: u32,
    pub requiredSubgroupSizeStages: VkShaderStageFlags,
    pub maxInlineUniformBlockSize: u32,
    pub maxPerStageDescriptorInlineUniformBlocks: u32,
    pub maxPerStageDescriptorUpdateAfterBindInlineUniformBlocks: u32,
    pub maxDescriptorSetInlineUniformBlocks: u32,
    pub maxDescriptorSetUpdateAfterBindInlineUniformBlocks: u32,
    pub maxInlineUniformTotalSize: u32,
    pub integerDotProduct8BitUnsignedAccelerated: u32,
    pub integerDotProduct8BitSignedAccelerated: u32,
    pub integerDotProduct8BitMixedSignednessAccelerated: u32,
    pub integerDotProduct4x8BitPackedUnsignedAccelerated: u32,
    pub integerDotProduct4x8BitPackedSignedAccelerated: u32,
    pub integerDotProduct4x8BitPackedMixedSignednessAccelerated: u32,
    pub integerDotProduct16BitUnsignedAccelerated: u32,
    pub integerDotProduct16BitSignedAccelerated: u32,
    pub integerDotProduct16BitMixedSignednessAccelerated: u32,
    pub integerDotProduct32BitUnsignedAccelerated: u32,
    pub integerDotProduct32BitSignedAccelerated: u32,
    pub integerDotProduct32BitMixedSignednessAccelerated: u32,
    pub integerDotProduct64BitUnsignedAccelerated: u32,
    pub integerDotProduct64BitSignedAccelerated: u32,
    pub integerDotProduct64BitMixedSignednessAccelerated: u32,
    pub integerDotProductAccumulatingSaturating8BitUnsignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating8BitSignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating8BitMixedSignednessAccelerated: u32,
    pub integerDotProductAccumulatingSaturating4x8BitPackedUnsignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating4x8BitPackedSignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating4x8BitPackedMixedSignednessAccelerated: u32,
    pub integerDotProductAccumulatingSaturating16BitUnsignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating16BitSignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating16BitMixedSignednessAccelerated: u32,
    pub integerDotProductAccumulatingSaturating32BitUnsignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating32BitSignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating32BitMixedSignednessAccelerated: u32,
    pub integerDotProductAccumulatingSaturating64BitUnsignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating64BitSignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating64BitMixedSignednessAccelerated: u32,
    pub storageTexelBufferOffsetAlignmentBytes: u64,
    pub storageTexelBufferOffsetSingleTexelAlignment: u32,
    pub uniformTexelBufferOffsetAlignmentBytes: u64,
    pub uniformTexelBufferOffsetSingleTexelAlignment: u32,
    pub maxBufferSize: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceVulkan13Properties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<VkShaderStageFlags>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u64>(); z::<u32>(); z::<u64>(); z::<u32>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceMaintenance4Properties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxBufferSize: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceMaintenance4Properties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceSubgroupSizeControlProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub minSubgroupSize: u32,
    pub maxSubgroupSize: u32,
    pub maxComputeWorkgroupSubgroups: u32,
    pub requiredSubgroupSizeStages: VkShaderStageFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceSubgroupSizeControlProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<VkShaderStageFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceCooperativeMatrixPropertiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub cooperativeMatrixSupportedStages: VkShaderStageFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceCooperativeMatrixPropertiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkShaderStageFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCooperativeMatrixPropertiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub MSize: u32,
    pub NSize: u32,
    pub KSize: u32,
    pub AType: VkComponentTypeKHR,
    pub BType: VkComponentTypeKHR,
    pub CType: VkComponentTypeKHR,
    pub ResultType: VkComponentTypeKHR,
    pub saturatingAccumulation: u32,
    pub scope: VkScopeKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkCooperativeMatrixPropertiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<VkComponentTypeKHR>(); z::<VkComponentTypeKHR>(); z::<VkComponentTypeKHR>(); z::<VkComponentTypeKHR>(); z::<u32>(); z::<VkScopeKHR>(); };
pub type VkComponentTypeKHR = i32;
pub type VkScopeKHR = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceInlineUniformBlockProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxInlineUniformBlockSize: u32,
    pub maxPerStageDescriptorInlineUniformBlocks: u32,
    pub maxPerStageDescriptorUpdateAfterBindInlineUniformBlocks: u32,
    pub maxDescriptorSetInlineUniformBlocks: u32,
    pub maxDescriptorSetUpdateAfterBindInlineUniformBlocks: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceInlineUniformBlockProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceTexelBufferAlignmentProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub storageTexelBufferOffsetAlignmentBytes: u64,
    pub storageTexelBufferOffsetSingleTexelAlignment: u32,
    pub uniformTexelBufferOffsetAlignmentBytes: u64,
    pub uniformTexelBufferOffsetSingleTexelAlignment: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceTexelBufferAlignmentProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u64>(); z::<u32>(); z::<u64>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceShaderIntegerDotProductProperties {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub integerDotProduct8BitUnsignedAccelerated: u32,
    pub integerDotProduct8BitSignedAccelerated: u32,
    pub integerDotProduct8BitMixedSignednessAccelerated: u32,
    pub integerDotProduct4x8BitPackedUnsignedAccelerated: u32,
    pub integerDotProduct4x8BitPackedSignedAccelerated: u32,
    pub integerDotProduct4x8BitPackedMixedSignednessAccelerated: u32,
    pub integerDotProduct16BitUnsignedAccelerated: u32,
    pub integerDotProduct16BitSignedAccelerated: u32,
    pub integerDotProduct16BitMixedSignednessAccelerated: u32,
    pub integerDotProduct32BitUnsignedAccelerated: u32,
    pub integerDotProduct32BitSignedAccelerated: u32,
    pub integerDotProduct32BitMixedSignednessAccelerated: u32,
    pub integerDotProduct64BitUnsignedAccelerated: u32,
    pub integerDotProduct64BitSignedAccelerated: u32,
    pub integerDotProduct64BitMixedSignednessAccelerated: u32,
    pub integerDotProductAccumulatingSaturating8BitUnsignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating8BitSignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating8BitMixedSignednessAccelerated: u32,
    pub integerDotProductAccumulatingSaturating4x8BitPackedUnsignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating4x8BitPackedSignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating4x8BitPackedMixedSignednessAccelerated: u32,
    pub integerDotProductAccumulatingSaturating16BitUnsignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating16BitSignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating16BitMixedSignednessAccelerated: u32,
    pub integerDotProductAccumulatingSaturating32BitUnsignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating32BitSignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating32BitMixedSignednessAccelerated: u32,
    pub integerDotProductAccumulatingSaturating64BitUnsignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating64BitSignedAccelerated: u32,
    pub integerDotProductAccumulatingSaturating64BitMixedSignednessAccelerated: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceShaderIntegerDotProductProperties {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineShaderStageRequiredSubgroupSizeCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub requiredSubgroupSize: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPipelineShaderStageRequiredSubgroupSizeCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkWriteDescriptorSetInlineUniformBlock {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub dataSize: u32,
    pub pData: *const c_void,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkWriteDescriptorSetInlineUniformBlock {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const c_void>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorPoolInlineUniformBlockCreateInfo {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub maxInlineUniformBlockBindings: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkDescriptorPoolInlineUniformBlockCreateInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); };
pub type VkVideoSessionKHR = u64;
pub type VkVideoSessionParametersKHR = u64;
pub type VkVideoCodecOperationFlagBitsKHR = u32;
pub type VkVideoCodecOperationFlagsKHR = u32;
pub type VkVideoChromaSubsamplingFlagBitsKHR = u32;
pub type VkVideoChromaSubsamplingFlagsKHR = u32;
pub type VkVideoComponentBitDepthFlagBitsKHR = u32;
pub type VkVideoComponentBitDepthFlagsKHR = u32;
pub type VkVideoCapabilityFlagBitsKHR = u32;
pub type VkVideoCapabilityFlagsKHR = u32;
pub type VkVideoSessionCreateFlagBitsKHR = u32;
pub type VkVideoSessionCreateFlagsKHR = u32;
pub type VkVideoSessionParametersCreateFlagBitsKHR = u32;
pub type VkVideoSessionParametersCreateFlagsKHR = u32;
pub type VkVideoBeginCodingFlagsKHR = u32;
pub type VkVideoEndCodingFlagsKHR = u32;
pub type VkVideoCodingControlFlagBitsKHR = u32;
pub type VkVideoCodingControlFlagsKHR = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkQueueFamilyQueryResultStatusPropertiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub queryResultStatusSupport: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkQueueFamilyQueryResultStatusPropertiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); };
pub type VkQueryResultStatusKHR = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkQueueFamilyVideoPropertiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub videoCodecOperations: VkVideoCodecOperationFlagsKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkQueueFamilyVideoPropertiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkVideoCodecOperationFlagsKHR>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoProfileInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub videoCodecOperation: VkVideoCodecOperationFlagBitsKHR,
    pub chromaSubsampling: VkVideoChromaSubsamplingFlagsKHR,
    pub lumaBitDepth: VkVideoComponentBitDepthFlagsKHR,
    pub chromaBitDepth: VkVideoComponentBitDepthFlagsKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoProfileInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkVideoCodecOperationFlagBitsKHR>(); z::<VkVideoChromaSubsamplingFlagsKHR>(); z::<VkVideoComponentBitDepthFlagsKHR>(); z::<VkVideoComponentBitDepthFlagsKHR>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoProfileListInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub profileCount: u32,
    pub pProfiles: *const VkVideoProfileInfoKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoProfileListInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const VkVideoProfileInfoKHR>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoCapabilitiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub flags: VkVideoCapabilityFlagsKHR,
    pub minBitstreamBufferOffsetAlignment: u64,
    pub minBitstreamBufferSizeAlignment: u64,
    pub pictureAccessGranularity: VkExtent2D,
    pub minCodedExtent: VkExtent2D,
    pub maxCodedExtent: VkExtent2D,
    pub maxDpbSlots: u32,
    pub maxActiveReferencePictures: u32,
    pub stdHeaderVersion: VkExtensionProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoCapabilitiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkVideoCapabilityFlagsKHR>(); z::<u64>(); z::<u64>(); z::<VkExtent2D>(); z::<VkExtent2D>(); z::<VkExtent2D>(); z::<u32>(); z::<u32>(); z::<VkExtensionProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceVideoFormatInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub imageUsage: VkImageUsageFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkPhysicalDeviceVideoFormatInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkImageUsageFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoFormatPropertiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub format: VkFormat,
    pub componentMapping: VkComponentMapping,
    pub imageCreateFlags: VkImageCreateFlags,
    pub imageType: VkImageType,
    pub imageTiling: VkImageTiling,
    pub imageUsageFlags: VkImageUsageFlags,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoFormatPropertiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkFormat>(); z::<VkComponentMapping>(); z::<VkImageCreateFlags>(); z::<VkImageType>(); z::<VkImageTiling>(); z::<VkImageUsageFlags>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoPictureResourceInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub codedOffset: VkOffset2D,
    pub codedExtent: VkExtent2D,
    pub baseArrayLayer: u32,
    pub imageViewBinding: VkImageView,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoPictureResourceInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkOffset2D>(); z::<VkExtent2D>(); z::<u32>(); z::<VkImageView>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoReferenceSlotInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub slotIndex: i32,
    pub pPictureResource: *const VkVideoPictureResourceInfoKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoReferenceSlotInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<i32>(); z::<*const VkVideoPictureResourceInfoKHR>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoSessionMemoryRequirementsKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub memoryBindIndex: u32,
    pub memoryRequirements: VkMemoryRequirements,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoSessionMemoryRequirementsKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<u32>(); z::<VkMemoryRequirements>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBindVideoSessionMemoryInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub memoryBindIndex: u32,
    pub memory: VkDeviceMemory,
    pub memoryOffset: u64,
    pub memorySize: u64,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkBindVideoSessionMemoryInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<VkDeviceMemory>(); z::<u64>(); z::<u64>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoSessionCreateInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub queueFamilyIndex: u32,
    pub flags: VkVideoSessionCreateFlagsKHR,
    pub pVideoProfile: *const VkVideoProfileInfoKHR,
    pub pictureFormat: VkFormat,
    pub maxCodedExtent: VkExtent2D,
    pub referencePictureFormat: VkFormat,
    pub maxDpbSlots: u32,
    pub maxActiveReferencePictures: u32,
    pub pStdHeaderVersion: *const VkExtensionProperties,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoSessionCreateInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<VkVideoSessionCreateFlagsKHR>(); z::<*const VkVideoProfileInfoKHR>(); z::<VkFormat>(); z::<VkExtent2D>(); z::<VkFormat>(); z::<u32>(); z::<u32>(); z::<*const VkExtensionProperties>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoSessionParametersCreateInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkVideoSessionParametersCreateFlagsKHR,
    pub videoSessionParametersTemplate: VkVideoSessionParametersKHR,
    pub videoSession: VkVideoSessionKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoSessionParametersCreateInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkVideoSessionParametersCreateFlagsKHR>(); z::<VkVideoSessionParametersKHR>(); z::<VkVideoSessionKHR>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoSessionParametersUpdateInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub updateSequenceCount: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoSessionParametersUpdateInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoBeginCodingInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkVideoBeginCodingFlagsKHR,
    pub videoSession: VkVideoSessionKHR,
    pub videoSessionParameters: VkVideoSessionParametersKHR,
    pub referenceSlotCount: u32,
    pub pReferenceSlots: *const VkVideoReferenceSlotInfoKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoBeginCodingInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkVideoBeginCodingFlagsKHR>(); z::<VkVideoSessionKHR>(); z::<VkVideoSessionParametersKHR>(); z::<u32>(); z::<*const VkVideoReferenceSlotInfoKHR>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoEndCodingInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkVideoEndCodingFlagsKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoEndCodingInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkVideoEndCodingFlagsKHR>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoCodingControlInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkVideoCodingControlFlagsKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoCodingControlInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkVideoCodingControlFlagsKHR>(); };
pub type VkVideoDecodeCapabilityFlagBitsKHR = u32;
pub type VkVideoDecodeCapabilityFlagsKHR = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeCapabilitiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub flags: VkVideoDecodeCapabilityFlagsKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeCapabilitiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<VkVideoDecodeCapabilityFlagsKHR>(); };
pub type VkVideoDecodeUsageFlagBitsKHR = u32;
pub type VkVideoDecodeUsageFlagsKHR = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeUsageInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub videoUsageHints: VkVideoDecodeUsageFlagsKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeUsageInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkVideoDecodeUsageFlagsKHR>(); };
pub type VkVideoDecodeFlagsKHR = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub flags: VkVideoDecodeFlagsKHR,
    pub srcBuffer: VkBuffer,
    pub srcBufferOffset: u64,
    pub srcBufferRange: u64,
    pub dstPictureResource: VkVideoPictureResourceInfoKHR,
    pub pSetupReferenceSlot: *const VkVideoReferenceSlotInfoKHR,
    pub referenceSlotCount: u32,
    pub pReferenceSlots: *const VkVideoReferenceSlotInfoKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<VkVideoDecodeFlagsKHR>(); z::<VkBuffer>(); z::<u64>(); z::<u64>(); z::<VkVideoPictureResourceInfoKHR>(); z::<*const VkVideoReferenceSlotInfoKHR>(); z::<u32>(); z::<*const VkVideoReferenceSlotInfoKHR>(); };
pub type VkVideoDecodeH264PictureLayoutFlagBitsKHR = u32;
pub type VkVideoDecodeH264PictureLayoutFlagsKHR = u32;
pub type StdVideoH264ProfileIdc = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeH264ProfileInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub stdProfileIdc: StdVideoH264ProfileIdc,
    pub pictureLayout: VkVideoDecodeH264PictureLayoutFlagBitsKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeH264ProfileInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<StdVideoH264ProfileIdc>(); z::<VkVideoDecodeH264PictureLayoutFlagBitsKHR>(); };
pub type StdVideoH264LevelIdc = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeH264CapabilitiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxLevelIdc: StdVideoH264LevelIdc,
    pub fieldOffsetGranularity: VkOffset2D,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeH264CapabilitiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<StdVideoH264LevelIdc>(); z::<VkOffset2D>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoH264SpsFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoH264SpsFlags {}

impl StdVideoH264SpsFlags {
    pub const fn constraint_set0_flag(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_constraint_set0_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn constraint_set1_flag(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_constraint_set1_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn constraint_set2_flag(&self) -> bool {
        self.bits0 >> 2 & 1 != 0
    }
    pub const fn with_constraint_set2_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 2) | (value as u32) << 2;
        self
    }
    pub const fn constraint_set3_flag(&self) -> bool {
        self.bits0 >> 3 & 1 != 0
    }
    pub const fn with_constraint_set3_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 3) | (value as u32) << 3;
        self
    }
    pub const fn constraint_set4_flag(&self) -> bool {
        self.bits0 >> 4 & 1 != 0
    }
    pub const fn with_constraint_set4_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 4) | (value as u32) << 4;
        self
    }
    pub const fn constraint_set5_flag(&self) -> bool {
        self.bits0 >> 5 & 1 != 0
    }
    pub const fn with_constraint_set5_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 5) | (value as u32) << 5;
        self
    }
    pub const fn direct_8x8_inference_flag(&self) -> bool {
        self.bits0 >> 6 & 1 != 0
    }
    pub const fn with_direct_8x8_inference_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 6) | (value as u32) << 6;
        self
    }
    pub const fn mb_adaptive_frame_field_flag(&self) -> bool {
        self.bits0 >> 7 & 1 != 0
    }
    pub const fn with_mb_adaptive_frame_field_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 7) | (value as u32) << 7;
        self
    }
    pub const fn frame_mbs_only_flag(&self) -> bool {
        self.bits0 >> 8 & 1 != 0
    }
    pub const fn with_frame_mbs_only_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 8) | (value as u32) << 8;
        self
    }
    pub const fn delta_pic_order_always_zero_flag(&self) -> bool {
        self.bits0 >> 9 & 1 != 0
    }
    pub const fn with_delta_pic_order_always_zero_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 9) | (value as u32) << 9;
        self
    }
    pub const fn separate_colour_plane_flag(&self) -> bool {
        self.bits0 >> 10 & 1 != 0
    }
    pub const fn with_separate_colour_plane_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 10) | (value as u32) << 10;
        self
    }
    pub const fn gaps_in_frame_num_value_allowed_flag(&self) -> bool {
        self.bits0 >> 11 & 1 != 0
    }
    pub const fn with_gaps_in_frame_num_value_allowed_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 11) | (value as u32) << 11;
        self
    }
    pub const fn qpprime_y_zero_transform_bypass_flag(&self) -> bool {
        self.bits0 >> 12 & 1 != 0
    }
    pub const fn with_qpprime_y_zero_transform_bypass_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 12) | (value as u32) << 12;
        self
    }
    pub const fn frame_cropping_flag(&self) -> bool {
        self.bits0 >> 13 & 1 != 0
    }
    pub const fn with_frame_cropping_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 13) | (value as u32) << 13;
        self
    }
    pub const fn seq_scaling_matrix_present_flag(&self) -> bool {
        self.bits0 >> 14 & 1 != 0
    }
    pub const fn with_seq_scaling_matrix_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 14) | (value as u32) << 14;
        self
    }
    pub const fn vui_parameters_present_flag(&self) -> bool {
        self.bits0 >> 15 & 1 != 0
    }
    pub const fn with_vui_parameters_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 15) | (value as u32) << 15;
        self
    }
}
pub type StdVideoH264ChromaFormatIdc = i32;
pub type StdVideoH264PocType = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoH264ScalingLists {
    pub scaling_list_present_mask: u16,
    pub use_default_scaling_matrix_mask: u16,
    pub ScalingList4x4: [[u8; STD_VIDEO_H264_SCALING_LIST_4X4_NUM_ELEMENTS as usize]; STD_VIDEO_H264_SCALING_LIST_4X4_NUM_LISTS as usize],
    pub ScalingList8x8: [[u8; STD_VIDEO_H264_SCALING_LIST_8X8_NUM_ELEMENTS as usize]; STD_VIDEO_H264_SCALING_LIST_8X8_NUM_LISTS as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoH264ScalingLists {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u16>(); z::<u16>(); z::<[[u8; STD_VIDEO_H264_SCALING_LIST_4X4_NUM_ELEMENTS as usize]; STD_VIDEO_H264_SCALING_LIST_4X4_NUM_LISTS as usize]>(); z::<[[u8; STD_VIDEO_H264_SCALING_LIST_8X8_NUM_ELEMENTS as usize]; STD_VIDEO_H264_SCALING_LIST_8X8_NUM_LISTS as usize]>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoH264SpsVuiFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoH264SpsVuiFlags {}

impl StdVideoH264SpsVuiFlags {
    pub const fn aspect_ratio_info_present_flag(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_aspect_ratio_info_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn overscan_info_present_flag(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_overscan_info_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn overscan_appropriate_flag(&self) -> bool {
        self.bits0 >> 2 & 1 != 0
    }
    pub const fn with_overscan_appropriate_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 2) | (value as u32) << 2;
        self
    }
    pub const fn video_signal_type_present_flag(&self) -> bool {
        self.bits0 >> 3 & 1 != 0
    }
    pub const fn with_video_signal_type_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 3) | (value as u32) << 3;
        self
    }
    pub const fn video_full_range_flag(&self) -> bool {
        self.bits0 >> 4 & 1 != 0
    }
    pub const fn with_video_full_range_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 4) | (value as u32) << 4;
        self
    }
    pub const fn color_description_present_flag(&self) -> bool {
        self.bits0 >> 5 & 1 != 0
    }
    pub const fn with_color_description_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 5) | (value as u32) << 5;
        self
    }
    pub const fn chroma_loc_info_present_flag(&self) -> bool {
        self.bits0 >> 6 & 1 != 0
    }
    pub const fn with_chroma_loc_info_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 6) | (value as u32) << 6;
        self
    }
    pub const fn timing_info_present_flag(&self) -> bool {
        self.bits0 >> 7 & 1 != 0
    }
    pub const fn with_timing_info_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 7) | (value as u32) << 7;
        self
    }
    pub const fn fixed_frame_rate_flag(&self) -> bool {
        self.bits0 >> 8 & 1 != 0
    }
    pub const fn with_fixed_frame_rate_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 8) | (value as u32) << 8;
        self
    }
    pub const fn bitstream_restriction_flag(&self) -> bool {
        self.bits0 >> 9 & 1 != 0
    }
    pub const fn with_bitstream_restriction_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 9) | (value as u32) << 9;
        self
    }
    pub const fn nal_hrd_parameters_present_flag(&self) -> bool {
        self.bits0 >> 10 & 1 != 0
    }
    pub const fn with_nal_hrd_parameters_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 10) | (value as u32) << 10;
        self
    }
    pub const fn vcl_hrd_parameters_present_flag(&self) -> bool {
        self.bits0 >> 11 & 1 != 0
    }
    pub const fn with_vcl_hrd_parameters_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 11) | (value as u32) << 11;
        self
    }
}
pub type StdVideoH264AspectRatioIdc = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoH264HrdParameters {
    pub cpb_cnt_minus1: u8,
    pub bit_rate_scale: u8,
    pub cpb_size_scale: u8,
    pub reserved1: u8,
    pub bit_rate_value_minus1: [u32; STD_VIDEO_H264_CPB_CNT_LIST_SIZE as usize],
    pub cpb_size_value_minus1: [u32; STD_VIDEO_H264_CPB_CNT_LIST_SIZE as usize],
    pub cbr_flag: [u8; STD_VIDEO_H264_CPB_CNT_LIST_SIZE as usize],
    pub initial_cpb_removal_delay_length_minus1: u32,
    pub cpb_removal_delay_length_minus1: u32,
    pub dpb_output_delay_length_minus1: u32,
    pub time_offset_length: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoH264HrdParameters {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<[u32; STD_VIDEO_H264_CPB_CNT_LIST_SIZE as usize]>(); z::<[u32; STD_VIDEO_H264_CPB_CNT_LIST_SIZE as usize]>(); z::<[u8; STD_VIDEO_H264_CPB_CNT_LIST_SIZE as usize]>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoH264SequenceParameterSetVui {
    pub flags: StdVideoH264SpsVuiFlags,
    pub aspect_ratio_idc: StdVideoH264AspectRatioIdc,
    pub sar_width: u16,
    pub sar_height: u16,
    pub video_format: u8,
    pub colour_primaries: u8,
    pub transfer_characteristics: u8,
    pub matrix_coefficients: u8,
    pub num_units_in_tick: u32,
    pub time_scale: u32,
    pub max_num_reorder_frames: u8,
    pub max_dec_frame_buffering: u8,
    pub chroma_sample_loc_type_top_field: u8,
    pub chroma_sample_loc_type_bottom_field: u8,
    pub reserved1: u32,
    pub pHrdParameters: *const StdVideoH264HrdParameters,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoH264SequenceParameterSetVui {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoH264SpsVuiFlags>(); z::<StdVideoH264AspectRatioIdc>(); z::<u16>(); z::<u16>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u32>(); z::<u32>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u32>(); z::<*const StdVideoH264HrdParameters>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoH264SequenceParameterSet {
    pub flags: StdVideoH264SpsFlags,
    pub profile_idc: StdVideoH264ProfileIdc,
    pub level_idc: StdVideoH264LevelIdc,
    pub chroma_format_idc: StdVideoH264ChromaFormatIdc,
    pub seq_parameter_set_id: u8,
    pub bit_depth_luma_minus8: u8,
    pub bit_depth_chroma_minus8: u8,
    pub log2_max_frame_num_minus4: u8,
    pub pic_order_cnt_type: StdVideoH264PocType,
    pub offset_for_non_ref_pic: i32,
    pub offset_for_top_to_bottom_field: i32,
    pub log2_max_pic_order_cnt_lsb_minus4: u8,
    pub num_ref_frames_in_pic_order_cnt_cycle: u8,
    pub max_num_ref_frames: u8,
    pub reserved1: u8,
    pub pic_width_in_mbs_minus1: u32,
    pub pic_height_in_map_units_minus1: u32,
    pub frame_crop_left_offset: u32,
    pub frame_crop_right_offset: u32,
    pub frame_crop_top_offset: u32,
    pub frame_crop_bottom_offset: u32,
    pub reserved2: u32,
    pub pOffsetForRefFrame: *const i32,
    pub pScalingLists: *const StdVideoH264ScalingLists,
    pub pSequenceParameterSetVui: *const StdVideoH264SequenceParameterSetVui,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoH264SequenceParameterSet {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoH264SpsFlags>(); z::<StdVideoH264ProfileIdc>(); z::<StdVideoH264LevelIdc>(); z::<StdVideoH264ChromaFormatIdc>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<StdVideoH264PocType>(); z::<i32>(); z::<i32>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<u32>(); z::<*const i32>(); z::<*const StdVideoH264ScalingLists>(); z::<*const StdVideoH264SequenceParameterSetVui>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoH264PpsFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoH264PpsFlags {}

impl StdVideoH264PpsFlags {
    pub const fn transform_8x8_mode_flag(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_transform_8x8_mode_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn redundant_pic_cnt_present_flag(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_redundant_pic_cnt_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn constrained_intra_pred_flag(&self) -> bool {
        self.bits0 >> 2 & 1 != 0
    }
    pub const fn with_constrained_intra_pred_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 2) | (value as u32) << 2;
        self
    }
    pub const fn deblocking_filter_control_present_flag(&self) -> bool {
        self.bits0 >> 3 & 1 != 0
    }
    pub const fn with_deblocking_filter_control_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 3) | (value as u32) << 3;
        self
    }
    pub const fn weighted_pred_flag(&self) -> bool {
        self.bits0 >> 4 & 1 != 0
    }
    pub const fn with_weighted_pred_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 4) | (value as u32) << 4;
        self
    }
    pub const fn bottom_field_pic_order_in_frame_present_flag(&self) -> bool {
        self.bits0 >> 5 & 1 != 0
    }
    pub const fn with_bottom_field_pic_order_in_frame_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 5) | (value as u32) << 5;
        self
    }
    pub const fn entropy_coding_mode_flag(&self) -> bool {
        self.bits0 >> 6 & 1 != 0
    }
    pub const fn with_entropy_coding_mode_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 6) | (value as u32) << 6;
        self
    }
    pub const fn pic_scaling_matrix_present_flag(&self) -> bool {
        self.bits0 >> 7 & 1 != 0
    }
    pub const fn with_pic_scaling_matrix_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 7) | (value as u32) << 7;
        self
    }
}
pub type StdVideoH264WeightedBipredIdc = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoH264PictureParameterSet {
    pub flags: StdVideoH264PpsFlags,
    pub seq_parameter_set_id: u8,
    pub pic_parameter_set_id: u8,
    pub num_ref_idx_l0_default_active_minus1: u8,
    pub num_ref_idx_l1_default_active_minus1: u8,
    pub weighted_bipred_idc: StdVideoH264WeightedBipredIdc,
    pub pic_init_qp_minus26: i8,
    pub pic_init_qs_minus26: i8,
    pub chroma_qp_index_offset: i8,
    pub second_chroma_qp_index_offset: i8,
    pub pScalingLists: *const StdVideoH264ScalingLists,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoH264PictureParameterSet {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoH264PpsFlags>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<StdVideoH264WeightedBipredIdc>(); z::<i8>(); z::<i8>(); z::<i8>(); z::<i8>(); z::<*const StdVideoH264ScalingLists>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeH264SessionParametersAddInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub stdSPSCount: u32,
    pub pStdSPSs: *const StdVideoH264SequenceParameterSet,
    pub stdPPSCount: u32,
    pub pStdPPSs: *const StdVideoH264PictureParameterSet,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeH264SessionParametersAddInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<*const StdVideoH264SequenceParameterSet>(); z::<u32>(); z::<*const StdVideoH264PictureParameterSet>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeH264SessionParametersCreateInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub maxStdSPSCount: u32,
    pub maxStdPPSCount: u32,
    pub pParametersAddInfo: *const VkVideoDecodeH264SessionParametersAddInfoKHR,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeH264SessionParametersCreateInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<u32>(); z::<u32>(); z::<*const VkVideoDecodeH264SessionParametersAddInfoKHR>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoDecodeH264PictureInfoFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoDecodeH264PictureInfoFlags {}

impl StdVideoDecodeH264PictureInfoFlags {
    pub const fn field_pic_flag(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_field_pic_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn is_intra(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_is_intra(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn IdrPicFlag(&self) -> bool {
        self.bits0 >> 2 & 1 != 0
    }
    pub const fn with_IdrPicFlag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 2) | (value as u32) << 2;
        self
    }
    pub const fn bottom_field_flag(&self) -> bool {
        self.bits0 >> 3 & 1 != 0
    }
    pub const fn with_bottom_field_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 3) | (value as u32) << 3;
        self
    }
    pub const fn is_reference(&self) -> bool {
        self.bits0 >> 4 & 1 != 0
    }
    pub const fn with_is_reference(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 4) | (value as u32) << 4;
        self
    }
    pub const fn complementary_field_pair(&self) -> bool {
        self.bits0 >> 5 & 1 != 0
    }
    pub const fn with_complementary_field_pair(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 5) | (value as u32) << 5;
        self
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoDecodeH264PictureInfo {
    pub flags: StdVideoDecodeH264PictureInfoFlags,
    pub seq_parameter_set_id: u8,
    pub pic_parameter_set_id: u8,
    pub reserved1: u8,
    pub reserved2: u8,
    pub frame_num: u16,
    pub idr_pic_id: u16,
    pub PicOrderCnt: [i32; STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_LIST_SIZE as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoDecodeH264PictureInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoDecodeH264PictureInfoFlags>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u16>(); z::<u16>(); z::<[i32; STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_LIST_SIZE as usize]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeH264PictureInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub pStdPictureInfo: *const StdVideoDecodeH264PictureInfo,
    pub sliceCount: u32,
    pub pSliceOffsets: *const u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeH264PictureInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<*const StdVideoDecodeH264PictureInfo>(); z::<u32>(); z::<*const u32>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoDecodeH264ReferenceInfoFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoDecodeH264ReferenceInfoFlags {}

impl StdVideoDecodeH264ReferenceInfoFlags {
    pub const fn top_field_flag(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_top_field_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn bottom_field_flag(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_bottom_field_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn used_for_long_term_reference(&self) -> bool {
        self.bits0 >> 2 & 1 != 0
    }
    pub const fn with_used_for_long_term_reference(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 2) | (value as u32) << 2;
        self
    }
    pub const fn is_non_existing(&self) -> bool {
        self.bits0 >> 3 & 1 != 0
    }
    pub const fn with_is_non_existing(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 3) | (value as u32) << 3;
        self
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoDecodeH264ReferenceInfo {
    pub flags: StdVideoDecodeH264ReferenceInfoFlags,
    pub FrameNum: u16,
    pub reserved: u16,
    pub PicOrderCnt: [i32; STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_LIST_SIZE as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoDecodeH264ReferenceInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoDecodeH264ReferenceInfoFlags>(); z::<u16>(); z::<u16>(); z::<[i32; STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_LIST_SIZE as usize]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeH264DpbSlotInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub pStdReferenceInfo: *const StdVideoDecodeH264ReferenceInfo,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeH264DpbSlotInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<*const StdVideoDecodeH264ReferenceInfo>(); };
pub type StdVideoH264ModificationOfPicNumsIdc = i32;
pub type StdVideoH264MemMgmtControlOp = i32;
pub type StdVideoH264CabacInitIdc = i32;
pub type StdVideoH264DisableDeblockingFilterIdc = i32;
pub type StdVideoH264SliceType = i32;
pub type StdVideoH264PictureType = i32;
pub type StdVideoH264NonVclNaluType = i32;
pub type StdVideoDecodeH264FieldOrderCount = i32;
pub type StdVideoAV1Profile = i32;
pub type StdVideoAV1Level = i32;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoAV1SequenceHeaderFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1SequenceHeaderFlags {}

impl StdVideoAV1SequenceHeaderFlags {
    pub const fn still_picture(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_still_picture(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn reduced_still_picture_header(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_reduced_still_picture_header(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn use_128x128_superblock(&self) -> bool {
        self.bits0 >> 2 & 1 != 0
    }
    pub const fn with_use_128x128_superblock(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 2) | (value as u32) << 2;
        self
    }
    pub const fn enable_filter_intra(&self) -> bool {
        self.bits0 >> 3 & 1 != 0
    }
    pub const fn with_enable_filter_intra(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 3) | (value as u32) << 3;
        self
    }
    pub const fn enable_intra_edge_filter(&self) -> bool {
        self.bits0 >> 4 & 1 != 0
    }
    pub const fn with_enable_intra_edge_filter(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 4) | (value as u32) << 4;
        self
    }
    pub const fn enable_interintra_compound(&self) -> bool {
        self.bits0 >> 5 & 1 != 0
    }
    pub const fn with_enable_interintra_compound(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 5) | (value as u32) << 5;
        self
    }
    pub const fn enable_masked_compound(&self) -> bool {
        self.bits0 >> 6 & 1 != 0
    }
    pub const fn with_enable_masked_compound(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 6) | (value as u32) << 6;
        self
    }
    pub const fn enable_warped_motion(&self) -> bool {
        self.bits0 >> 7 & 1 != 0
    }
    pub const fn with_enable_warped_motion(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 7) | (value as u32) << 7;
        self
    }
    pub const fn enable_dual_filter(&self) -> bool {
        self.bits0 >> 8 & 1 != 0
    }
    pub const fn with_enable_dual_filter(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 8) | (value as u32) << 8;
        self
    }
    pub const fn enable_order_hint(&self) -> bool {
        self.bits0 >> 9 & 1 != 0
    }
    pub const fn with_enable_order_hint(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 9) | (value as u32) << 9;
        self
    }
    pub const fn enable_jnt_comp(&self) -> bool {
        self.bits0 >> 10 & 1 != 0
    }
    pub const fn with_enable_jnt_comp(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 10) | (value as u32) << 10;
        self
    }
    pub const fn enable_ref_frame_mvs(&self) -> bool {
        self.bits0 >> 11 & 1 != 0
    }
    pub const fn with_enable_ref_frame_mvs(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 11) | (value as u32) << 11;
        self
    }
    pub const fn frame_id_numbers_present_flag(&self) -> bool {
        self.bits0 >> 12 & 1 != 0
    }
    pub const fn with_frame_id_numbers_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 12) | (value as u32) << 12;
        self
    }
    pub const fn enable_superres(&self) -> bool {
        self.bits0 >> 13 & 1 != 0
    }
    pub const fn with_enable_superres(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 13) | (value as u32) << 13;
        self
    }
    pub const fn enable_cdef(&self) -> bool {
        self.bits0 >> 14 & 1 != 0
    }
    pub const fn with_enable_cdef(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 14) | (value as u32) << 14;
        self
    }
    pub const fn enable_restoration(&self) -> bool {
        self.bits0 >> 15 & 1 != 0
    }
    pub const fn with_enable_restoration(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 15) | (value as u32) << 15;
        self
    }
    pub const fn film_grain_params_present(&self) -> bool {
        self.bits0 >> 16 & 1 != 0
    }
    pub const fn with_film_grain_params_present(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 16) | (value as u32) << 16;
        self
    }
    pub const fn timing_info_present_flag(&self) -> bool {
        self.bits0 >> 17 & 1 != 0
    }
    pub const fn with_timing_info_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 17) | (value as u32) << 17;
        self
    }
    pub const fn initial_display_delay_present_flag(&self) -> bool {
        self.bits0 >> 18 & 1 != 0
    }
    pub const fn with_initial_display_delay_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 18) | (value as u32) << 18;
        self
    }
    pub const fn reserved(&self) -> u32 {
        self.bits0 >> 19 & 8191
    }
    pub const fn with_reserved(mut self, value: u32) -> Self {
        self.bits0 = self.bits0 & !(8191 << 19) | (value & 8191) << 19;
        self
    }
}
pub type StdVideoAV1ColorPrimaries = i32;
pub type StdVideoAV1TransferCharacteristics = i32;
pub type StdVideoAV1MatrixCoefficients = i32;
pub type StdVideoAV1ChromaSamplePosition = i32;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoAV1ColorConfigFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1ColorConfigFlags {}

impl StdVideoAV1ColorConfigFlags {
    pub const fn mono_chrome(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_mono_chrome(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn color_range(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_color_range(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn separate_uv_delta_q(&self) -> bool {
        self.bits0 >> 2 & 1 != 0
    }
    pub const fn with_separate_uv_delta_q(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 2) | (value as u32) << 2;
        self
    }
    pub const fn color_description_present_flag(&self) -> bool {
        self.bits0 >> 3 & 1 != 0
    }
    pub const fn with_color_description_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 3) | (value as u32) << 3;
        self
    }
    pub const fn reserved(&self) -> u32 {
        self.bits0 >> 4 & 268435455
    }
    pub const fn with_reserved(mut self, value: u32) -> Self {
        self.bits0 = self.bits0 & !(268435455 << 4) | (value & 268435455) << 4;
        self
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1ColorConfig {
    pub flags: StdVideoAV1ColorConfigFlags,
    pub BitDepth: u8,
    pub subsampling_x: u8,
    pub subsampling_y: u8,
    pub reserved1: u8,
    pub color_primaries: StdVideoAV1ColorPrimaries,
    pub transfer_characteristics: StdVideoAV1TransferCharacteristics,
    pub matrix_coefficients: StdVideoAV1MatrixCoefficients,
    pub chroma_sample_position: StdVideoAV1ChromaSamplePosition,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1ColorConfig {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoAV1ColorConfigFlags>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<StdVideoAV1ColorPrimaries>(); z::<StdVideoAV1TransferCharacteristics>(); z::<StdVideoAV1MatrixCoefficients>(); z::<StdVideoAV1ChromaSamplePosition>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoAV1TimingInfoFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1TimingInfoFlags {}

impl StdVideoAV1TimingInfoFlags {
    pub const fn equal_picture_interval(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_equal_picture_interval(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn reserved(&self) -> u32 {
        self.bits0 >> 1 & 2147483647
    }
    pub const fn with_reserved(mut self, value: u32) -> Self {
        self.bits0 = self.bits0 & !(2147483647 << 1) | (value & 2147483647) << 1;
        self
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1TimingInfo {
    pub flags: StdVideoAV1TimingInfoFlags,
    pub num_units_in_display_tick: u32,
    pub time_scale: u32,
    pub num_ticks_per_picture_minus_1: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1TimingInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoAV1TimingInfoFlags>(); z::<u32>(); z::<u32>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1SequenceHeader {
    pub flags: StdVideoAV1SequenceHeaderFlags,
    pub seq_profile: StdVideoAV1Profile,
    pub frame_width_bits_minus_1: u8,
    pub frame_height_bits_minus_1: u8,
    pub max_frame_width_minus_1: u16,
    pub max_frame_height_minus_1: u16,
    pub delta_frame_id_length_minus_2: u8,
    pub additional_frame_id_length_minus_1: u8,
    pub order_hint_bits_minus_1: u8,
    pub seq_force_integer_mv: u8,
    pub seq_force_screen_content_tools: u8,
    pub reserved1: [u8; 5],
    pub pColorConfig: *const StdVideoAV1ColorConfig,
    pub pTimingInfo: *const StdVideoAV1TimingInfo,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1SequenceHeader {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoAV1SequenceHeaderFlags>(); z::<StdVideoAV1Profile>(); z::<u8>(); z::<u8>(); z::<u16>(); z::<u16>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<[u8; 5]>(); z::<*const StdVideoAV1ColorConfig>(); z::<*const StdVideoAV1TimingInfo>(); };
pub type StdVideoAV1FrameType = i32;
pub type StdVideoAV1ReferenceName = i32;
pub type StdVideoAV1InterpolationFilter = i32;
pub type StdVideoAV1TxMode = i32;
pub type StdVideoAV1FrameRestorationType = i32;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoAV1TileInfoFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1TileInfoFlags {}

impl StdVideoAV1TileInfoFlags {
    pub const fn uniform_tile_spacing_flag(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_uniform_tile_spacing_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn reserved(&self) -> u32 {
        self.bits0 >> 1 & 2147483647
    }
    pub const fn with_reserved(mut self, value: u32) -> Self {
        self.bits0 = self.bits0 & !(2147483647 << 1) | (value & 2147483647) << 1;
        self
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1TileInfo {
    pub flags: StdVideoAV1TileInfoFlags,
    pub TileCols: u8,
    pub TileRows: u8,
    pub context_update_tile_id: u16,
    pub tile_size_bytes_minus_1: u8,
    pub reserved1: [u8; 7],
    pub pMiColStarts: *const u16,
    pub pMiRowStarts: *const u16,
    pub pWidthInSbsMinus1: *const u16,
    pub pHeightInSbsMinus1: *const u16,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1TileInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoAV1TileInfoFlags>(); z::<u8>(); z::<u8>(); z::<u16>(); z::<u8>(); z::<[u8; 7]>(); z::<*const u16>(); z::<*const u16>(); z::<*const u16>(); z::<*const u16>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoAV1QuantizationFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1QuantizationFlags {}

impl StdVideoAV1QuantizationFlags {
    pub const fn using_qmatrix(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_using_qmatrix(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn diff_uv_delta(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_diff_uv_delta(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn reserved(&self) -> u32 {
        self.bits0 >> 2 & 1073741823
    }
    pub const fn with_reserved(mut self, value: u32) -> Self {
        self.bits0 = self.bits0 & !(1073741823 << 2) | (value & 1073741823) << 2;
        self
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1Quantization {
    pub flags: StdVideoAV1QuantizationFlags,
    pub base_q_idx: u8,
    pub DeltaQYDc: i8,
    pub DeltaQUDc: i8,
    pub DeltaQUAc: i8,
    pub DeltaQVDc: i8,
    pub DeltaQVAc: i8,
    pub qm_y: u8,
    pub qm_u: u8,
    pub qm_v: u8,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1Quantization {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoAV1QuantizationFlags>(); z::<u8>(); z::<i8>(); z::<i8>(); z::<i8>(); z::<i8>(); z::<i8>(); z::<u8>(); z::<u8>(); z::<u8>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1Segmentation {
    pub FeatureEnabled: [u8; STD_VIDEO_AV1_MAX_SEGMENTS as usize],
    pub FeatureData: [[i16; STD_VIDEO_AV1_SEG_LVL_MAX as usize]; STD_VIDEO_AV1_MAX_SEGMENTS as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1Segmentation {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<[u8; STD_VIDEO_AV1_MAX_SEGMENTS as usize]>(); z::<[[i16; STD_VIDEO_AV1_SEG_LVL_MAX as usize]; STD_VIDEO_AV1_MAX_SEGMENTS as usize]>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoAV1LoopFilterFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1LoopFilterFlags {}

impl StdVideoAV1LoopFilterFlags {
    pub const fn loop_filter_delta_enabled(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_loop_filter_delta_enabled(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn loop_filter_delta_update(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_loop_filter_delta_update(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn reserved(&self) -> u32 {
        self.bits0 >> 2 & 1073741823
    }
    pub const fn with_reserved(mut self, value: u32) -> Self {
        self.bits0 = self.bits0 & !(1073741823 << 2) | (value & 1073741823) << 2;
        self
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1LoopFilter {
    pub flags: StdVideoAV1LoopFilterFlags,
    pub loop_filter_level: [u8; STD_VIDEO_AV1_MAX_LOOP_FILTER_STRENGTHS as usize],
    pub loop_filter_sharpness: u8,
    pub update_ref_delta: u8,
    pub loop_filter_ref_deltas: [i8; STD_VIDEO_AV1_TOTAL_REFS_PER_FRAME as usize],
    pub update_mode_delta: u8,
    pub loop_filter_mode_deltas: [i8; STD_VIDEO_AV1_LOOP_FILTER_ADJUSTMENTS as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1LoopFilter {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoAV1LoopFilterFlags>(); z::<[u8; STD_VIDEO_AV1_MAX_LOOP_FILTER_STRENGTHS as usize]>(); z::<u8>(); z::<u8>(); z::<[i8; STD_VIDEO_AV1_TOTAL_REFS_PER_FRAME as usize]>(); z::<u8>(); z::<[i8; STD_VIDEO_AV1_LOOP_FILTER_ADJUSTMENTS as usize]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1CDEF {
    pub cdef_damping_minus_3: u8,
    pub cdef_bits: u8,
    pub cdef_y_pri_strength: [u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize],
    pub cdef_y_sec_strength: [u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize],
    pub cdef_uv_pri_strength: [u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize],
    pub cdef_uv_sec_strength: [u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1CDEF {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<u8>(); z::<u8>(); z::<[u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize]>(); z::<[u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize]>(); z::<[u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize]>(); z::<[u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1LoopRestoration {
    pub FrameRestorationType: [StdVideoAV1FrameRestorationType; STD_VIDEO_AV1_MAX_NUM_PLANES as usize],
    pub LoopRestorationSize: [u16; STD_VIDEO_AV1_MAX_NUM_PLANES as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1LoopRestoration {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<[StdVideoAV1FrameRestorationType; STD_VIDEO_AV1_MAX_NUM_PLANES as usize]>(); z::<[u16; STD_VIDEO_AV1_MAX_NUM_PLANES as usize]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1GlobalMotion {
    pub GmType: [u8; STD_VIDEO_AV1_NUM_REF_FRAMES as usize],
    pub gm_params: [[i32; STD_VIDEO_AV1_GLOBAL_MOTION_PARAMS as usize]; STD_VIDEO_AV1_NUM_REF_FRAMES as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1GlobalMotion {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<[u8; STD_VIDEO_AV1_NUM_REF_FRAMES as usize]>(); z::<[[i32; STD_VIDEO_AV1_GLOBAL_MOTION_PARAMS as usize]; STD_VIDEO_AV1_NUM_REF_FRAMES as usize]>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoAV1FilmGrainFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1FilmGrainFlags {}

impl StdVideoAV1FilmGrainFlags {
    pub const fn chroma_scaling_from_luma(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_chroma_scaling_from_luma(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn overlap_flag(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_overlap_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn clip_to_restricted_range(&self) -> bool {
        self.bits0 >> 2 & 1 != 0
    }
    pub const fn with_clip_to_restricted_range(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 2) | (value as u32) << 2;
        self
    }
    pub const fn update_grain(&self) -> bool {
        self.bits0 >> 3 & 1 != 0
    }
    pub const fn with_update_grain(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 3) | (value as u32) << 3;
        self
    }
    pub const fn reserved(&self) -> u32 {
        self.bits0 >> 4 & 268435455
    }
    pub const fn with_reserved(mut self, value: u32) -> Self {
        self.bits0 = self.bits0 & !(268435455 << 4) | (value & 268435455) << 4;
        self
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoAV1FilmGrain {
    pub flags: StdVideoAV1FilmGrainFlags,
    pub grain_scaling_minus_8: u8,
    pub ar_coeff_lag: u8,
    pub ar_coeff_shift_minus_6: u8,
    pub grain_scale_shift: u8,
    pub grain_seed: u16,
    pub film_grain_params_ref_idx: u8,
    pub num_y_points: u8,
    pub point_y_value: [u8; STD_VIDEO_AV1_MAX_NUM_Y_POINTS as usize],
    pub point_y_scaling: [u8; STD_VIDEO_AV1_MAX_NUM_Y_POINTS as usize],
    pub num_cb_points: u8,
    pub point_cb_value: [u8; STD_VIDEO_AV1_MAX_NUM_CB_POINTS as usize],
    pub point_cb_scaling: [u8; STD_VIDEO_AV1_MAX_NUM_CB_POINTS as usize],
    pub num_cr_points: u8,
    pub point_cr_value: [u8; STD_VIDEO_AV1_MAX_NUM_CR_POINTS as usize],
    pub point_cr_scaling: [u8; STD_VIDEO_AV1_MAX_NUM_CR_POINTS as usize],
    pub ar_coeffs_y_plus_128: [i8; STD_VIDEO_AV1_MAX_NUM_POS_LUMA as usize],
    pub ar_coeffs_cb_plus_128: [i8; STD_VIDEO_AV1_MAX_NUM_POS_CHROMA as usize],
    pub ar_coeffs_cr_plus_128: [i8; STD_VIDEO_AV1_MAX_NUM_POS_CHROMA as usize],
    pub cb_mult: u8,
    pub cb_luma_mult: u8,
    pub cb_offset: u16,
    pub cr_mult: u8,
    pub cr_luma_mult: u8,
    pub cr_offset: u16,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoAV1FilmGrain {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoAV1FilmGrainFlags>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u16>(); z::<u8>(); z::<u8>(); z::<[u8; STD_VIDEO_AV1_MAX_NUM_Y_POINTS as usize]>(); z::<[u8; STD_VIDEO_AV1_MAX_NUM_Y_POINTS as usize]>(); z::<u8>(); z::<[u8; STD_VIDEO_AV1_MAX_NUM_CB_POINTS as usize]>(); z::<[u8; STD_VIDEO_AV1_MAX_NUM_CB_POINTS as usize]>(); z::<u8>(); z::<[u8; STD_VIDEO_AV1_MAX_NUM_CR_POINTS as usize]>(); z::<[u8; STD_VIDEO_AV1_MAX_NUM_CR_POINTS as usize]>(); z::<[i8; STD_VIDEO_AV1_MAX_NUM_POS_LUMA as usize]>(); z::<[i8; STD_VIDEO_AV1_MAX_NUM_POS_CHROMA as usize]>(); z::<[i8; STD_VIDEO_AV1_MAX_NUM_POS_CHROMA as usize]>(); z::<u8>(); z::<u8>(); z::<u16>(); z::<u8>(); z::<u8>(); z::<u16>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoDecodeAV1PictureInfoFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoDecodeAV1PictureInfoFlags {}

impl StdVideoDecodeAV1PictureInfoFlags {
    pub const fn error_resilient_mode(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_error_resilient_mode(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn disable_cdf_update(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_disable_cdf_update(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn use_superres(&self) -> bool {
        self.bits0 >> 2 & 1 != 0
    }
    pub const fn with_use_superres(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 2) | (value as u32) << 2;
        self
    }
    pub const fn render_and_frame_size_different(&self) -> bool {
        self.bits0 >> 3 & 1 != 0
    }
    pub const fn with_render_and_frame_size_different(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 3) | (value as u32) << 3;
        self
    }
    pub const fn allow_screen_content_tools(&self) -> bool {
        self.bits0 >> 4 & 1 != 0
    }
    pub const fn with_allow_screen_content_tools(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 4) | (value as u32) << 4;
        self
    }
    pub const fn is_filter_switchable(&self) -> bool {
        self.bits0 >> 5 & 1 != 0
    }
    pub const fn with_is_filter_switchable(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 5) | (value as u32) << 5;
        self
    }
    pub const fn force_integer_mv(&self) -> bool {
        self.bits0 >> 6 & 1 != 0
    }
    pub const fn with_force_integer_mv(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 6) | (value as u32) << 6;
        self
    }
    pub const fn frame_size_override_flag(&self) -> bool {
        self.bits0 >> 7 & 1 != 0
    }
    pub const fn with_frame_size_override_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 7) | (value as u32) << 7;
        self
    }
    pub const fn buffer_removal_time_present_flag(&self) -> bool {
        self.bits0 >> 8 & 1 != 0
    }
    pub const fn with_buffer_removal_time_present_flag(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 8) | (value as u32) << 8;
        self
    }
    pub const fn allow_intrabc(&self) -> bool {
        self.bits0 >> 9 & 1 != 0
    }
    pub const fn with_allow_intrabc(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 9) | (value as u32) << 9;
        self
    }
    pub const fn frame_refs_short_signaling(&self) -> bool {
        self.bits0 >> 10 & 1 != 0
    }
    pub const fn with_frame_refs_short_signaling(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 10) | (value as u32) << 10;
        self
    }
    pub const fn allow_high_precision_mv(&self) -> bool {
        self.bits0 >> 11 & 1 != 0
    }
    pub const fn with_allow_high_precision_mv(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 11) | (value as u32) << 11;
        self
    }
    pub const fn is_motion_mode_switchable(&self) -> bool {
        self.bits0 >> 12 & 1 != 0
    }
    pub const fn with_is_motion_mode_switchable(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 12) | (value as u32) << 12;
        self
    }
    pub const fn use_ref_frame_mvs(&self) -> bool {
        self.bits0 >> 13 & 1 != 0
    }
    pub const fn with_use_ref_frame_mvs(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 13) | (value as u32) << 13;
        self
    }
    pub const fn disable_frame_end_update_cdf(&self) -> bool {
        self.bits0 >> 14 & 1 != 0
    }
    pub const fn with_disable_frame_end_update_cdf(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 14) | (value as u32) << 14;
        self
    }
    pub const fn allow_warped_motion(&self) -> bool {
        self.bits0 >> 15 & 1 != 0
    }
    pub const fn with_allow_warped_motion(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 15) | (value as u32) << 15;
        self
    }
    pub const fn reduced_tx_set(&self) -> bool {
        self.bits0 >> 16 & 1 != 0
    }
    pub const fn with_reduced_tx_set(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 16) | (value as u32) << 16;
        self
    }
    pub const fn reference_select(&self) -> bool {
        self.bits0 >> 17 & 1 != 0
    }
    pub const fn with_reference_select(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 17) | (value as u32) << 17;
        self
    }
    pub const fn skip_mode_present(&self) -> bool {
        self.bits0 >> 18 & 1 != 0
    }
    pub const fn with_skip_mode_present(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 18) | (value as u32) << 18;
        self
    }
    pub const fn delta_q_present(&self) -> bool {
        self.bits0 >> 19 & 1 != 0
    }
    pub const fn with_delta_q_present(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 19) | (value as u32) << 19;
        self
    }
    pub const fn delta_lf_present(&self) -> bool {
        self.bits0 >> 20 & 1 != 0
    }
    pub const fn with_delta_lf_present(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 20) | (value as u32) << 20;
        self
    }
    pub const fn delta_lf_multi(&self) -> bool {
        self.bits0 >> 21 & 1 != 0
    }
    pub const fn with_delta_lf_multi(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 21) | (value as u32) << 21;
        self
    }
    pub const fn segmentation_enabled(&self) -> bool {
        self.bits0 >> 22 & 1 != 0
    }
    pub const fn with_segmentation_enabled(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 22) | (value as u32) << 22;
        self
    }
    pub const fn segmentation_update_map(&self) -> bool {
        self.bits0 >> 23 & 1 != 0
    }
    pub const fn with_segmentation_update_map(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 23) | (value as u32) << 23;
        self
    }
    pub const fn segmentation_temporal_update(&self) -> bool {
        self.bits0 >> 24 & 1 != 0
    }
    pub const fn with_segmentation_temporal_update(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 24) | (value as u32) << 24;
        self
    }
    pub const fn segmentation_update_data(&self) -> bool {
        self.bits0 >> 25 & 1 != 0
    }
    pub const fn with_segmentation_update_data(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 25) | (value as u32) << 25;
        self
    }
    pub const fn UsesLr(&self) -> bool {
        self.bits0 >> 26 & 1 != 0
    }
    pub const fn with_UsesLr(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 26) | (value as u32) << 26;
        self
    }
    pub const fn usesChromaLr(&self) -> bool {
        self.bits0 >> 27 & 1 != 0
    }
    pub const fn with_usesChromaLr(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 27) | (value as u32) << 27;
        self
    }
    pub const fn apply_grain(&self) -> bool {
        self.bits0 >> 28 & 1 != 0
    }
    pub const fn with_apply_grain(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 28) | (value as u32) << 28;
        self
    }
    pub const fn reserved(&self) -> u32 {
        self.bits0 >> 29 & 7
    }
    pub const fn with_reserved(mut self, value: u32) -> Self {
        self.bits0 = self.bits0 & !(7 << 29) | (value & 7) << 29;
        self
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoDecodeAV1PictureInfo {
    pub flags: StdVideoDecodeAV1PictureInfoFlags,
    pub frame_type: StdVideoAV1FrameType,
    pub current_frame_id: u32,
    pub OrderHint: u8,
    pub primary_ref_frame: u8,
    pub refresh_frame_flags: u8,
    pub reserved1: u8,
    pub interpolation_filter: StdVideoAV1InterpolationFilter,
    pub TxMode: StdVideoAV1TxMode,
    pub delta_q_res: u8,
    pub delta_lf_res: u8,
    pub SkipModeFrame: [u8; STD_VIDEO_AV1_SKIP_MODE_FRAMES as usize],
    pub coded_denom: u8,
    pub reserved2: [u8; 3],
    pub OrderHints: [u8; STD_VIDEO_AV1_NUM_REF_FRAMES as usize],
    pub expectedFrameId: [u32; STD_VIDEO_AV1_NUM_REF_FRAMES as usize],
    pub pTileInfo: *const StdVideoAV1TileInfo,
    pub pQuantization: *const StdVideoAV1Quantization,
    pub pSegmentation: *const StdVideoAV1Segmentation,
    pub pLoopFilter: *const StdVideoAV1LoopFilter,
    pub pCDEF: *const StdVideoAV1CDEF,
    pub pLoopRestoration: *const StdVideoAV1LoopRestoration,
    pub pGlobalMotion: *const StdVideoAV1GlobalMotion,
    pub pFilmGrain: *const StdVideoAV1FilmGrain,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoDecodeAV1PictureInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoDecodeAV1PictureInfoFlags>(); z::<StdVideoAV1FrameType>(); z::<u32>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<StdVideoAV1InterpolationFilter>(); z::<StdVideoAV1TxMode>(); z::<u8>(); z::<u8>(); z::<[u8; STD_VIDEO_AV1_SKIP_MODE_FRAMES as usize]>(); z::<u8>(); z::<[u8; 3]>(); z::<[u8; STD_VIDEO_AV1_NUM_REF_FRAMES as usize]>(); z::<[u32; STD_VIDEO_AV1_NUM_REF_FRAMES as usize]>(); z::<*const StdVideoAV1TileInfo>(); z::<*const StdVideoAV1Quantization>(); z::<*const StdVideoAV1Segmentation>(); z::<*const StdVideoAV1LoopFilter>(); z::<*const StdVideoAV1CDEF>(); z::<*const StdVideoAV1LoopRestoration>(); z::<*const StdVideoAV1GlobalMotion>(); z::<*const StdVideoAV1FilmGrain>(); };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StdVideoDecodeAV1ReferenceInfoFlags {
    pub bits0: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoDecodeAV1ReferenceInfoFlags {}

impl StdVideoDecodeAV1ReferenceInfoFlags {
    pub const fn disable_frame_end_update_cdf(&self) -> bool {
        self.bits0 & 1 != 0
    }
    pub const fn with_disable_frame_end_update_cdf(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !1 | (value as u32);
        self
    }
    pub const fn segmentation_enabled(&self) -> bool {
        self.bits0 >> 1 & 1 != 0
    }
    pub const fn with_segmentation_enabled(mut self, value: bool) -> Self {
        self.bits0 = self.bits0 & !(1 << 1) | (value as u32) << 1;
        self
    }
    pub const fn reserved(&self) -> u32 {
        self.bits0 >> 2 & 1073741823
    }
    pub const fn with_reserved(mut self, value: u32) -> Self {
        self.bits0 = self.bits0 & !(1073741823 << 2) | (value & 1073741823) << 2;
        self
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StdVideoDecodeAV1ReferenceInfo {
    pub flags: StdVideoDecodeAV1ReferenceInfoFlags,
    pub frame_type: u8,
    pub RefFrameSignBias: u8,
    pub OrderHint: u8,
    pub SavedOrderHints: [u8; STD_VIDEO_AV1_NUM_REF_FRAMES as usize],
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for StdVideoDecodeAV1ReferenceInfo {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<StdVideoDecodeAV1ReferenceInfoFlags>(); z::<u8>(); z::<u8>(); z::<u8>(); z::<[u8; STD_VIDEO_AV1_NUM_REF_FRAMES as usize]>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeAV1ProfileInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub stdProfile: StdVideoAV1Profile,
    pub filmGrainSupport: u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeAV1ProfileInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<StdVideoAV1Profile>(); z::<u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeAV1CapabilitiesKHR {
    pub sType: VkStructureType,
    pub pNext: *mut c_void,
    pub maxLevel: StdVideoAV1Level,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeAV1CapabilitiesKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*mut c_void>(); z::<StdVideoAV1Level>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeAV1SessionParametersCreateInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub pStdSequenceHeader: *const StdVideoAV1SequenceHeader,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeAV1SessionParametersCreateInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<*const StdVideoAV1SequenceHeader>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeAV1PictureInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub pStdPictureInfo: *const StdVideoDecodeAV1PictureInfo,
    pub referenceNameSlotIndices: [i32; VK_MAX_VIDEO_AV1_REFERENCES_PER_FRAME_KHR as usize],
    pub frameHeaderOffset: u32,
    pub tileCount: u32,
    pub pTileOffsets: *const u32,
    pub pTileSizes: *const u32,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeAV1PictureInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<*const StdVideoDecodeAV1PictureInfo>(); z::<[i32; VK_MAX_VIDEO_AV1_REFERENCES_PER_FRAME_KHR as usize]>(); z::<u32>(); z::<u32>(); z::<*const u32>(); z::<*const u32>(); };
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVideoDecodeAV1DpbSlotInfoKHR {
    pub sType: VkStructureType,
    pub pNext: *const c_void,
    pub pStdReferenceInfo: *const StdVideoDecodeAV1ReferenceInfo,
}
// SAFETY: every field is `Zeroed`, checked at compile time below.
unsafe impl Zeroed for VkVideoDecodeAV1DpbSlotInfoKHR {}
const _: fn() = || { fn z<T: Zeroed>() {} z::<VkStructureType>(); z::<*const c_void>(); z::<*const StdVideoDecodeAV1ReferenceInfo>(); };

pub const VK_SUCCESS: VkResult = 0;
pub const VK_NOT_READY: VkResult = 1;
pub const VK_TIMEOUT: VkResult = 2;
pub const VK_INCOMPLETE: VkResult = 5;
pub const VK_ERROR_OUT_OF_DEVICE_MEMORY: VkResult = -2;
pub const VK_ERROR_INITIALIZATION_FAILED: VkResult = -3;
pub const VK_ERROR_DEVICE_LOST: VkResult = -4;
pub const VK_ERROR_FEATURE_NOT_PRESENT: VkResult = -8;
pub const VK_ERROR_EXTENSION_NOT_PRESENT: VkResult = -7;
pub const VK_ERROR_FORMAT_NOT_SUPPORTED: VkResult = -11;
pub const VK_ERROR_UNKNOWN: VkResult = -13;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2: VkStructureType = 1000059000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES: VkStructureType = 1000207000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_PROPERTIES: VkStructureType = 1000207001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VARIABLE_POINTERS_FEATURES: VkStructureType = 1000120000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ID_PROPERTIES: VkStructureType = 1000071004;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTIVIEW_FEATURES: VkStructureType = 1000053001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTIVIEW_PROPERTIES: VkStructureType = 1000053002;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_16BIT_STORAGE_FEATURES: VkStructureType = 1000083000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SUBGROUP_PROPERTIES: VkStructureType = 1000094000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_POINT_CLIPPING_PROPERTIES: VkStructureType = 1000117000;
pub const VK_STRUCTURE_TYPE_MEMORY_DEDICATED_REQUIREMENTS: VkStructureType = 1000127000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SAMPLER_YCBCR_CONVERSION_FEATURES: VkStructureType = 1000156004;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROTECTED_MEMORY_FEATURES: VkStructureType = 1000145001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROTECTED_MEMORY_PROPERTIES: VkStructureType = 1000145002;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_3_PROPERTIES: VkStructureType = 1000168000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_5_FEATURES: VkStructureType = 1000470000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_5_PROPERTIES: VkStructureType = 1000470001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SHADER_DRAW_PARAMETERS_FEATURES: VkStructureType = 1000063000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_STENCIL_RESOLVE_PROPERTIES: VkStructureType = 1000199000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_KHR: VkStructureType = 1000286000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_PROPERTIES_KHR: VkStructureType = 1000286001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_CLIP_ENABLE_FEATURES_EXT: VkStructureType = 1000102000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SCALAR_BLOCK_LAYOUT_FEATURES: VkStructureType = 1000221000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_FEATURES_EXT: VkStructureType = 1000287002;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_LINE_RASTERIZATION_FEATURES: VkStructureType = 1000259000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_LINE_RASTERIZATION_PROPERTIES: VkStructureType = 1000259002;
pub const VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_LINE_STATE_CREATE_INFO: VkStructureType = 1000259001;
pub const VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_DIVISOR_STATE_CREATE_INFO: VkStructureType = 1000190001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_PROPERTIES: VkStructureType = 1000525000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_PROPERTIES_EXT: VkStructureType = 1000190000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_FEATURES: VkStructureType = 1000190002;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_FEATURES_EXT: VkStructureType = 1000028000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_PROPERTIES_EXT: VkStructureType = 1000028001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_COHERENT_MEMORY_FEATURES_AMD: VkStructureType = 1000229000;
pub const VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_STREAM_CREATE_INFO_EXT: VkStructureType = 1000028002;
pub const VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_BUFFER_BIT_EXT: VkBufferUsageFlagBits = 2048;
pub const VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_COUNTER_BUFFER_BIT_EXT: VkBufferUsageFlagBits = 4096;
pub const VK_PIPELINE_STAGE_TRANSFORM_FEEDBACK_BIT_EXT: VkPipelineStageFlagBits = 16777216;
pub const VK_ACCESS_TRANSFORM_FEEDBACK_WRITE_BIT_EXT: VkAccessFlagBits = 33554432;
pub const VK_ACCESS_TRANSFORM_FEEDBACK_COUNTER_READ_BIT_EXT: VkAccessFlagBits = 67108864;
pub const VK_ACCESS_TRANSFORM_FEEDBACK_COUNTER_WRITE_BIT_EXT: VkAccessFlagBits = 134217728;
pub const VK_LINE_RASTERIZATION_MODE_DEFAULT: VkLineRasterizationMode = 0;
pub const VK_LINE_RASTERIZATION_MODE_RECTANGULAR: VkLineRasterizationMode = 1;
pub const VK_LINE_RASTERIZATION_MODE_BRESENHAM: VkLineRasterizationMode = 2;
pub const VK_LINE_RASTERIZATION_MODE_RECTANGULAR_SMOOTH: VkLineRasterizationMode = 3;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_PROPERTIES_EXT: VkStructureType = 1000287001;
pub const VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT: VkStructureType = 1000287000;
pub const VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_DEPTH_CLIP_STATE_CREATE_INFO_EXT: VkStructureType = 1000102001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DYNAMIC_RENDERING_FEATURES: VkStructureType = 1000044003;
pub const VK_DESCRIPTOR_UPDATE_TEMPLATE_TYPE_DESCRIPTOR_SET: VkDescriptorUpdateTemplateType = 0;
pub const VK_RESOLVE_MODE_SAMPLE_ZERO_BIT: VkResolveModeFlagBits = 1;
pub const VK_POINT_CLIPPING_BEHAVIOR_ALL_CLIP_PLANES: VkPointClippingBehavior = 0;
pub const VK_SUBGROUP_FEATURE_BASIC_BIT: VkSubgroupFeatureFlagBits = 1;
pub const VK_SUBGROUP_FEATURE_ARITHMETIC_BIT: VkSubgroupFeatureFlagBits = 4;
pub const VK_SUBGROUP_FEATURE_SHUFFLE_BIT: VkSubgroupFeatureFlagBits = 16;
pub const VK_SUBGROUP_FEATURE_SHUFFLE_RELATIVE_BIT: VkSubgroupFeatureFlagBits = 32;
pub const VK_SUBGROUP_FEATURE_VOTE_BIT: VkSubgroupFeatureFlagBits = 2;
pub const VK_SUBGROUP_FEATURE_BALLOT_BIT: VkSubgroupFeatureFlagBits = 8;
pub const VK_PEER_MEMORY_FEATURE_COPY_SRC_BIT: VkPeerMemoryFeatureFlagBits = 1;
pub const VK_PEER_MEMORY_FEATURE_COPY_DST_BIT: VkPeerMemoryFeatureFlagBits = 2;
pub const VK_PEER_MEMORY_FEATURE_GENERIC_SRC_BIT: VkPeerMemoryFeatureFlagBits = 4;
pub const VK_PEER_MEMORY_FEATURE_GENERIC_DST_BIT: VkPeerMemoryFeatureFlagBits = 8;
pub const VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT: VkImageCreateFlagBits = 8;
pub const VK_IMAGE_CREATE_EXTENDED_USAGE_BIT: VkImageCreateFlagBits = 256;
pub const VK_IMAGE_CREATE_ALIAS_BIT: VkImageCreateFlagBits = 1024;
pub const VK_FORMAT_G8_B8R8_2PLANE_420_UNORM: VkFormat = 1000156003;
pub const VK_SHARING_MODE_CONCURRENT: VkSharingMode = 1;
pub const VK_IMAGE_CREATE_BLOCK_TEXEL_VIEW_COMPATIBLE_BIT: VkImageCreateFlagBits = 128;
pub const VK_IMAGE_CREATE_CUBE_COMPATIBLE_BIT: VkImageCreateFlagBits = 16;
pub const VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO: VkStructureType = 1000207003;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO: VkStructureType = 1000207002;
pub const VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU: VkPhysicalDeviceType = 2;
pub const VK_QUEUE_GRAPHICS_BIT: VkQueueFlagBits = 1;
pub const VK_QUEUE_COMPUTE_BIT: VkQueueFlagBits = 2;
pub const VK_QUEUE_TRANSFER_BIT: VkQueueFlagBits = 4;
pub const VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT: VkMemoryPropertyFlagBits = 1;
pub const VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT: VkMemoryPropertyFlagBits = 2;
pub const VK_MEMORY_PROPERTY_HOST_COHERENT_BIT: VkMemoryPropertyFlagBits = 4;
pub const VK_MEMORY_PROPERTY_HOST_CACHED_BIT: VkMemoryPropertyFlagBits = 8;
pub const VK_MEMORY_PROPERTY_DEVICE_COHERENT_BIT_AMD: VkMemoryPropertyFlagBits = 64;
pub const VK_MEMORY_PROPERTY_DEVICE_UNCACHED_BIT_AMD: VkMemoryPropertyFlagBits = 128;
pub const VK_MEMORY_HEAP_DEVICE_LOCAL_BIT: VkMemoryHeapFlagBits = 1;
pub const VK_ERROR_MEMORY_MAP_FAILED: VkResult = -5;
pub const VK_FENCE_CREATE_SIGNALED_BIT: VkFenceCreateFlagBits = 1;
pub const VK_SEMAPHORE_TYPE_TIMELINE: VkSemaphoreType = 1;
pub const VK_SAMPLE_COUNT_1_BIT: VkSampleCountFlagBits = 1;
pub const VK_SAMPLE_COUNT_2_BIT: VkSampleCountFlagBits = 2;
pub const VK_SAMPLE_COUNT_4_BIT: VkSampleCountFlagBits = 4;
pub const VK_SAMPLE_COUNT_8_BIT: VkSampleCountFlagBits = 8;
pub const VK_IMAGE_TILING_OPTIMAL: VkImageTiling = 0;
pub const VK_IMAGE_TILING_LINEAR: VkImageTiling = 1;
pub const VK_PIPELINE_BIND_POINT_GRAPHICS: VkPipelineBindPoint = 0;
pub const VK_PIPELINE_BIND_POINT_COMPUTE: VkPipelineBindPoint = 1;
pub const VK_FORMAT_R8G8B8A8_UNORM: VkFormat = 37;
pub const VK_FORMAT_B8G8R8A8_UNORM: VkFormat = 44;
pub const VK_FORMAT_R32_UINT: VkFormat = 98;
pub const VK_FORMAT_R32G32B32A32_SFLOAT: VkFormat = 109;
pub const VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BIT: VkFormatFeatureFlagBits = 128;
pub const VK_FORMAT_FEATURE_TRANSFER_SRC_BIT: VkFormatFeatureFlagBits = 16384;
pub const VK_FORMAT_FEATURE_TRANSFER_DST_BIT: VkFormatFeatureFlagBits = 32768;
pub const VK_FORMAT_FEATURE_BLIT_SRC_BIT: VkFormatFeatureFlagBits = 1024;
pub const VK_FORMAT_FEATURE_BLIT_DST_BIT: VkFormatFeatureFlagBits = 2048;
pub const VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT: VkFormatFeatureFlagBits = 2;
pub const VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT: VkFormatFeatureFlagBits = 1;
pub const VK_STRUCTURE_TYPE_APPLICATION_INFO: VkStructureType = 0;
pub const VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO: VkStructureType = 12;
pub const VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO: VkStructureType = 40;
pub const VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO: VkStructureType = 42;
pub const VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO: VkStructureType = 39;
pub const VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO: VkStructureType = 3;
pub const VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO: VkStructureType = 2;
pub const VK_STRUCTURE_TYPE_FENCE_CREATE_INFO: VkStructureType = 8;
pub const VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO: VkStructureType = 1;
pub const VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO: VkStructureType = 5;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO: VkStructureType = 9;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO: VkStructureType = 1000207005;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO: VkStructureType = 1000207004;
pub const VK_STRUCTURE_TYPE_SUBMIT_INFO: VkStructureType = 4;
pub const VK_BUFFER_USAGE_TRANSFER_SRC_BIT: VkBufferUsageFlagBits = 1;
pub const VK_BUFFER_USAGE_TRANSFER_DST_BIT: VkBufferUsageFlagBits = 2;
pub const VK_COMMAND_BUFFER_LEVEL_PRIMARY: VkCommandBufferLevel = 0;
pub const VK_SHARING_MODE_EXCLUSIVE: VkSharingMode = 0;
pub const VK_IMAGE_TYPE_2D: VkImageType = 1;
pub const VK_DESCRIPTOR_TYPE_STORAGE_BUFFER: VkDescriptorType = 7;
pub const VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER: VkDescriptorType = 6;
pub const VK_ERROR_OUT_OF_POOL_MEMORY: VkResult = -1000069000;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO: VkStructureType = 32;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO: VkStructureType = 33;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO: VkStructureType = 34;
pub const VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET: VkStructureType = 35;
pub const VK_CULL_MODE_NONE: VkCullModeFlagBits = 0;
pub const VK_CULL_MODE_FRONT_BIT: VkCullModeFlagBits = 1;
pub const VK_CULL_MODE_BACK_BIT: VkCullModeFlagBits = 2;
pub const VK_FRONT_FACE_COUNTER_CLOCKWISE: VkFrontFace = 0;
pub const VK_FRONT_FACE_CLOCKWISE: VkFrontFace = 1;
pub const VK_PRIMITIVE_TOPOLOGY_POINT_LIST: VkPrimitiveTopology = 0;
pub const VK_PRIMITIVE_TOPOLOGY_LINE_LIST: VkPrimitiveTopology = 1;
pub const VK_PRIMITIVE_TOPOLOGY_LINE_STRIP: VkPrimitiveTopology = 2;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST: VkPrimitiveTopology = 3;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP: VkPrimitiveTopology = 4;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_FAN: VkPrimitiveTopology = 5;
pub const VK_DESCRIPTOR_TYPE_SAMPLER: VkDescriptorType = 0;
pub const VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER: VkDescriptorType = 1;
pub const VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE: VkDescriptorType = 2;
pub const VK_DESCRIPTOR_TYPE_STORAGE_IMAGE: VkDescriptorType = 3;
pub const VK_DESCRIPTOR_TYPE_UNIFORM_TEXEL_BUFFER: VkDescriptorType = 4;
pub const VK_DESCRIPTOR_TYPE_STORAGE_TEXEL_BUFFER: VkDescriptorType = 5;
pub const VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC: VkDescriptorType = 8;
pub const VK_DESCRIPTOR_TYPE_STORAGE_BUFFER_DYNAMIC: VkDescriptorType = 9;
pub const VK_DESCRIPTOR_TYPE_INPUT_ATTACHMENT: VkDescriptorType = 10;
pub const VK_ERROR_FRAGMENTED_POOL: VkResult = -12;
pub const VK_FORMAT_R8_UNORM: VkFormat = 9;
pub const VK_FORMAT_R8_SNORM: VkFormat = 10;
pub const VK_FORMAT_R8_UINT: VkFormat = 13;
pub const VK_FORMAT_R8_SINT: VkFormat = 14;
pub const VK_FORMAT_R8_SRGB: VkFormat = 15;
pub const VK_FORMAT_R8G8_UNORM: VkFormat = 16;
pub const VK_FORMAT_R8G8_SNORM: VkFormat = 17;
pub const VK_FORMAT_R8G8_UINT: VkFormat = 20;
pub const VK_FORMAT_R8G8_SINT: VkFormat = 21;
pub const VK_FORMAT_R8G8B8A8_SNORM: VkFormat = 38;
pub const VK_FORMAT_R8G8B8A8_UINT: VkFormat = 41;
pub const VK_FORMAT_R8G8B8A8_SINT: VkFormat = 42;
pub const VK_FORMAT_R8G8B8A8_SRGB: VkFormat = 43;
pub const VK_FORMAT_B8G8R8A8_SRGB: VkFormat = 50;
pub const VK_FORMAT_A8B8G8R8_UNORM_PACK32: VkFormat = 51;
pub const VK_FORMAT_A8B8G8R8_SNORM_PACK32: VkFormat = 52;
pub const VK_FORMAT_A8B8G8R8_UINT_PACK32: VkFormat = 55;
pub const VK_FORMAT_A8B8G8R8_SINT_PACK32: VkFormat = 56;
pub const VK_FORMAT_A8B8G8R8_SRGB_PACK32: VkFormat = 57;
pub const VK_FORMAT_A2R10G10B10_UNORM_PACK32: VkFormat = 58;
pub const VK_FORMAT_A2B10G10R10_UNORM_PACK32: VkFormat = 64;
pub const VK_FORMAT_A2B10G10R10_UINT_PACK32: VkFormat = 68;
pub const VK_FORMAT_R5G6B5_UNORM_PACK16: VkFormat = 4;
pub const VK_FORMAT_B5G6R5_UNORM_PACK16: VkFormat = 5;
pub const VK_FORMAT_A1R5G5B5_UNORM_PACK16: VkFormat = 8;
pub const VK_FORMAT_R4G4B4A4_UNORM_PACK16: VkFormat = 2;
pub const VK_FORMAT_B4G4R4A4_UNORM_PACK16: VkFormat = 3;
pub const VK_FORMAT_R16_UNORM: VkFormat = 70;
pub const VK_FORMAT_R16_SNORM: VkFormat = 71;
pub const VK_FORMAT_R16_UINT: VkFormat = 74;
pub const VK_FORMAT_R16_SINT: VkFormat = 75;
pub const VK_FORMAT_R16_SFLOAT: VkFormat = 76;
pub const VK_FORMAT_R16G16_UNORM: VkFormat = 77;
pub const VK_FORMAT_R16G16_SNORM: VkFormat = 78;
pub const VK_FORMAT_R16G16_UINT: VkFormat = 81;
pub const VK_FORMAT_R16G16_SINT: VkFormat = 82;
pub const VK_FORMAT_R16G16_SFLOAT: VkFormat = 83;
pub const VK_FORMAT_R16G16B16A16_UNORM: VkFormat = 91;
pub const VK_FORMAT_R16G16B16A16_SNORM: VkFormat = 92;
pub const VK_FORMAT_R16G16B16A16_UINT: VkFormat = 95;
pub const VK_FORMAT_R16G16B16A16_SINT: VkFormat = 96;
pub const VK_FORMAT_R16G16B16A16_SFLOAT: VkFormat = 97;
pub const VK_FORMAT_R32_SINT: VkFormat = 99;
pub const VK_FORMAT_R32_SFLOAT: VkFormat = 100;
pub const VK_FORMAT_R32G32_UINT: VkFormat = 101;
pub const VK_FORMAT_R32G32_SINT: VkFormat = 102;
pub const VK_FORMAT_R32G32_SFLOAT: VkFormat = 103;
pub const VK_FORMAT_R32G32B32_UINT: VkFormat = 104;
pub const VK_FORMAT_R32G32B32_SINT: VkFormat = 105;
pub const VK_FORMAT_R32G32B32_SFLOAT: VkFormat = 106;
pub const VK_FORMAT_R32G32B32A32_UINT: VkFormat = 107;
pub const VK_FORMAT_R32G32B32A32_SINT: VkFormat = 108;
pub const VK_FORMAT_B10G11R11_UFLOAT_PACK32: VkFormat = 122;
pub const VK_FORMAT_E5B9G9R9_UFLOAT_PACK32: VkFormat = 123;
pub const VK_FORMAT_D16_UNORM: VkFormat = 124;
pub const VK_FORMAT_D32_SFLOAT: VkFormat = 126;
pub const VK_FORMAT_S8_UINT: VkFormat = 127;
pub const VK_FORMAT_D24_UNORM_S8_UINT: VkFormat = 129;
pub const VK_FORMAT_D32_SFLOAT_S8_UINT: VkFormat = 130;
pub const VK_FORMAT_BC1_RGB_UNORM_BLOCK: VkFormat = 131;
pub const VK_FORMAT_BC1_RGB_SRGB_BLOCK: VkFormat = 132;
pub const VK_FORMAT_BC1_RGBA_UNORM_BLOCK: VkFormat = 133;
pub const VK_FORMAT_BC1_RGBA_SRGB_BLOCK: VkFormat = 134;
pub const VK_FORMAT_BC2_UNORM_BLOCK: VkFormat = 135;
pub const VK_FORMAT_BC2_SRGB_BLOCK: VkFormat = 136;
pub const VK_FORMAT_BC3_UNORM_BLOCK: VkFormat = 137;
pub const VK_FORMAT_BC3_SRGB_BLOCK: VkFormat = 138;
pub const VK_FORMAT_BC4_UNORM_BLOCK: VkFormat = 139;
pub const VK_FORMAT_BC4_SNORM_BLOCK: VkFormat = 140;
pub const VK_FORMAT_BC5_UNORM_BLOCK: VkFormat = 141;
pub const VK_FORMAT_BC5_SNORM_BLOCK: VkFormat = 142;
pub const VK_FORMAT_BC6H_UFLOAT_BLOCK: VkFormat = 143;
pub const VK_FORMAT_BC6H_SFLOAT_BLOCK: VkFormat = 144;
pub const VK_FORMAT_BC7_UNORM_BLOCK: VkFormat = 145;
pub const VK_FORMAT_BC7_SRGB_BLOCK: VkFormat = 146;
pub const VK_FILTER_NEAREST: VkFilter = 0;
pub const VK_FILTER_LINEAR: VkFilter = 1;
pub const VK_SAMPLER_MIPMAP_MODE_LINEAR: VkSamplerMipmapMode = 1;
pub const VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT: VkSamplerAddressMode = 1;
pub const VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE: VkSamplerAddressMode = 2;
pub const VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER: VkSamplerAddressMode = 3;
pub const VK_QUERY_TYPE_OCCLUSION: VkQueryType = 0;
pub const VK_QUERY_TYPE_TIMESTAMP: VkQueryType = 2;
pub const VK_QUERY_RESULT_64_BIT: VkQueryResultFlagBits = 1;
pub const VK_QUERY_RESULT_WAIT_BIT: VkQueryResultFlagBits = 2;
pub const VK_QUERY_RESULT_WITH_AVAILABILITY_BIT: VkQueryResultFlagBits = 4;
pub const VK_QUERY_RESULT_PARTIAL_BIT: VkQueryResultFlagBits = 8;
pub const VK_FRAMEBUFFER_CREATE_IMAGELESS_BIT: VkFramebufferCreateFlagBits = 1;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_ATTACHMENT_BEGIN_INFO: VkStructureType = 1000108003;
pub const VK_STRUCTURE_TYPE_ATTACHMENT_REFERENCE_STENCIL_LAYOUT: VkStructureType = 1000241001;
pub const VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL: VkImageLayout = 4;
pub const VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL: VkImageLayout = 1000117000;
pub const VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL: VkImageLayout = 1000117001;
pub const VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_OPTIMAL: VkImageLayout = 1000241001;
pub const VK_IMAGE_LAYOUT_STENCIL_READ_ONLY_OPTIMAL: VkImageLayout = 1000241003;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_1_PROPERTIES: VkStructureType = 50;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_PROPERTIES: VkStructureType = 52;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES: VkStructureType = 1000196000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FLOAT_CONTROLS_PROPERTIES: VkStructureType = 1000197000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DESCRIPTOR_INDEXING_PROPERTIES: VkStructureType = 1000161002;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SAMPLER_FILTER_MINMAX_PROPERTIES: VkStructureType = 1000130000;
pub const VK_DRIVER_ID_AMD_OPEN_SOURCE: VkDriverId = 2;
pub const VK_SHADER_FLOAT_CONTROLS_INDEPENDENCE_NONE: VkShaderFloatControlsIndependence = 2;
pub const VK_SAMPLER_ADDRESS_MODE_MIRROR_CLAMP_TO_EDGE: VkSamplerAddressMode = 4;
pub const VK_COMPARE_OP_NEVER: VkCompareOp = 0;
pub const VK_COMPARE_OP_LESS: VkCompareOp = 1;
pub const VK_COMPARE_OP_EQUAL: VkCompareOp = 2;
pub const VK_COMPARE_OP_LESS_OR_EQUAL: VkCompareOp = 3;
pub const VK_COMPARE_OP_GREATER: VkCompareOp = 4;
pub const VK_COMPARE_OP_NOT_EQUAL: VkCompareOp = 5;
pub const VK_COMPARE_OP_GREATER_OR_EQUAL: VkCompareOp = 6;
pub const VK_COMPARE_OP_ALWAYS: VkCompareOp = 7;
pub const VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK: VkBorderColor = 0;
pub const VK_BORDER_COLOR_FLOAT_OPAQUE_BLACK: VkBorderColor = 2;
pub const VK_BORDER_COLOR_INT_OPAQUE_BLACK: VkBorderColor = 3;
pub const VK_BORDER_COLOR_FLOAT_OPAQUE_WHITE: VkBorderColor = 4;
pub const VK_BORDER_COLOR_INT_OPAQUE_WHITE: VkBorderColor = 5;
pub const VK_BORDER_COLOR_FLOAT_CUSTOM_EXT: VkBorderColor = 1000287003;
pub const VK_BORDER_COLOR_INT_CUSTOM_EXT: VkBorderColor = 1000287004;
pub const VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL: VkImageLayout = 7;
pub const VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL: VkImageLayout = 5;
pub const VK_ACCESS_SHADER_READ_BIT: VkAccessFlagBits = 32;
pub const VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT: VkPipelineStageFlagBits = 128;
pub const VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE: VkSamplerReductionMode = 0;
pub const VK_SAMPLER_REDUCTION_MODE_MIN: VkSamplerReductionMode = 1;
pub const VK_SAMPLER_REDUCTION_MODE_MAX: VkSamplerReductionMode = 2;
pub const VK_STRUCTURE_TYPE_SAMPLER_REDUCTION_MODE_CREATE_INFO: VkStructureType = 1000130001;
pub const VK_IMAGE_VIEW_TYPE_2D: VkImageViewType = 1;
pub const VK_IMAGE_VIEW_TYPE_3D: VkImageViewType = 2;
pub const VK_IMAGE_VIEW_TYPE_CUBE: VkImageViewType = 3;
pub const VK_IMAGE_VIEW_TYPE_1D_ARRAY: VkImageViewType = 4;
pub const VK_IMAGE_VIEW_TYPE_2D_ARRAY: VkImageViewType = 5;
pub const VK_IMAGE_VIEW_TYPE_CUBE_ARRAY: VkImageViewType = 6;
pub const VK_COMPONENT_SWIZZLE_IDENTITY: VkComponentSwizzle = 0;
pub const VK_COMPONENT_SWIZZLE_ZERO: VkComponentSwizzle = 1;
pub const VK_COMPONENT_SWIZZLE_ONE: VkComponentSwizzle = 2;
pub const VK_COMPONENT_SWIZZLE_R: VkComponentSwizzle = 3;
pub const VK_COMPONENT_SWIZZLE_G: VkComponentSwizzle = 4;
pub const VK_COMPONENT_SWIZZLE_B: VkComponentSwizzle = 5;
pub const VK_COMPONENT_SWIZZLE_A: VkComponentSwizzle = 6;
pub const VK_IMAGE_TYPE_1D: VkImageType = 0;
pub const VK_IMAGE_TYPE_3D: VkImageType = 2;
pub const VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO: VkStructureType = 14;
pub const VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO: VkStructureType = 15;
pub const VK_STRUCTURE_TYPE_BUFFER_VIEW_CREATE_INFO: VkStructureType = 13;
pub const VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO: VkStructureType = 31;
pub const VK_DESCRIPTOR_POOL_CREATE_FREE_DESCRIPTOR_SET_BIT: VkDescriptorPoolCreateFlagBits = 1;
pub const VK_EVENT_SET: VkResult = 3;
pub const VK_EVENT_RESET: VkResult = 4;
pub const VK_PIPELINE_CACHE_HEADER_VERSION_ONE: VkPipelineCacheHeaderVersion = 1;
pub const VK_STRUCTURE_TYPE_EVENT_CREATE_INFO: VkStructureType = 10;
pub const VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO: VkStructureType = 17;
pub const VK_PIPELINE_STAGE_TRANSFER_BIT: VkPipelineStageFlagBits = 4096;
pub const VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT: VkFormatFeatureFlagBits = 4096;
pub const VK_FORMAT_FEATURE_STORAGE_IMAGE_ATOMIC_BIT: VkFormatFeatureFlagBits = 4;
pub const VK_FORMAT_FEATURE_UNIFORM_TEXEL_BUFFER_BIT: VkFormatFeatureFlagBits = 8;
pub const VK_FORMAT_FEATURE_STORAGE_TEXEL_BUFFER_BIT: VkFormatFeatureFlagBits = 16;
pub const VK_FORMAT_FEATURE_STORAGE_TEXEL_BUFFER_ATOMIC_BIT: VkFormatFeatureFlagBits = 32;
pub const VK_IMAGE_USAGE_SAMPLED_BIT: VkImageUsageFlagBits = 4;
pub const VK_IMAGE_USAGE_STORAGE_BIT: VkImageUsageFlagBits = 8;
pub const VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT: VkImageUsageFlagBits = 16;
pub const VK_BLEND_FACTOR_CONSTANT_ALPHA: VkBlendFactor = 12;
pub const VK_BLEND_FACTOR_CONSTANT_COLOR: VkBlendFactor = 10;
pub const VK_BLEND_FACTOR_DST_ALPHA: VkBlendFactor = 8;
pub const VK_BLEND_FACTOR_DST_COLOR: VkBlendFactor = 4;
pub const VK_BLEND_FACTOR_ONE: VkBlendFactor = 1;
pub const VK_BLEND_FACTOR_ONE_MINUS_CONSTANT_ALPHA: VkBlendFactor = 13;
pub const VK_BLEND_FACTOR_ONE_MINUS_CONSTANT_COLOR: VkBlendFactor = 11;
pub const VK_BLEND_FACTOR_ONE_MINUS_DST_ALPHA: VkBlendFactor = 9;
pub const VK_BLEND_FACTOR_ONE_MINUS_DST_COLOR: VkBlendFactor = 5;
pub const VK_BLEND_FACTOR_ONE_MINUS_SRC1_ALPHA: VkBlendFactor = 18;
pub const VK_BLEND_FACTOR_ONE_MINUS_SRC1_COLOR: VkBlendFactor = 16;
pub const VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA: VkBlendFactor = 7;
pub const VK_BLEND_FACTOR_ONE_MINUS_SRC_COLOR: VkBlendFactor = 3;
pub const VK_BLEND_FACTOR_SRC1_ALPHA: VkBlendFactor = 17;
pub const VK_BLEND_FACTOR_SRC1_COLOR: VkBlendFactor = 15;
pub const VK_BLEND_FACTOR_SRC_ALPHA: VkBlendFactor = 6;
pub const VK_BLEND_FACTOR_SRC_ALPHA_SATURATE: VkBlendFactor = 14;
pub const VK_BLEND_FACTOR_SRC_COLOR: VkBlendFactor = 2;
pub const VK_BLEND_FACTOR_ZERO: VkBlendFactor = 0;
pub const VK_BLEND_OP_ADD: VkBlendOp = 0;
pub const VK_BLEND_OP_MAX: VkBlendOp = 4;
pub const VK_BLEND_OP_MIN: VkBlendOp = 3;
pub const VK_BLEND_OP_REVERSE_SUBTRACT: VkBlendOp = 2;
pub const VK_BLEND_OP_SUBTRACT: VkBlendOp = 1;
pub const VK_INDEX_TYPE_UINT16: VkIndexType = 0;
pub const VK_INDEX_TYPE_UINT32: VkIndexType = 1;
pub const VK_LOGIC_OP_AND: VkLogicOp = 1;
pub const VK_LOGIC_OP_AND_INVERTED: VkLogicOp = 4;
pub const VK_LOGIC_OP_AND_REVERSE: VkLogicOp = 2;
pub const VK_LOGIC_OP_CLEAR: VkLogicOp = 0;
pub const VK_LOGIC_OP_COPY: VkLogicOp = 3;
pub const VK_LOGIC_OP_COPY_INVERTED: VkLogicOp = 12;
pub const VK_LOGIC_OP_EQUIVALENT: VkLogicOp = 9;
pub const VK_LOGIC_OP_INVERT: VkLogicOp = 10;
pub const VK_LOGIC_OP_NAND: VkLogicOp = 14;
pub const VK_LOGIC_OP_NOR: VkLogicOp = 8;
pub const VK_LOGIC_OP_NO_OP: VkLogicOp = 5;
pub const VK_LOGIC_OP_OR: VkLogicOp = 7;
pub const VK_LOGIC_OP_OR_INVERTED: VkLogicOp = 13;
pub const VK_LOGIC_OP_OR_REVERSE: VkLogicOp = 11;
pub const VK_LOGIC_OP_SET: VkLogicOp = 15;
pub const VK_LOGIC_OP_XOR: VkLogicOp = 6;
pub const VK_POLYGON_MODE_FILL: VkPolygonMode = 0;
pub const VK_POLYGON_MODE_LINE: VkPolygonMode = 1;
pub const VK_POLYGON_MODE_POINT: VkPolygonMode = 2;
pub const VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY: VkPrimitiveTopology = 6;
pub const VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY: VkPrimitiveTopology = 7;
pub const VK_PRIMITIVE_TOPOLOGY_PATCH_LIST: VkPrimitiveTopology = 10;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST_WITH_ADJACENCY: VkPrimitiveTopology = 8;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP_WITH_ADJACENCY: VkPrimitiveTopology = 9;
pub const VK_STENCIL_OP_DECREMENT_AND_CLAMP: VkStencilOp = 4;
pub const VK_STENCIL_OP_DECREMENT_AND_WRAP: VkStencilOp = 7;
pub const VK_STENCIL_OP_INCREMENT_AND_CLAMP: VkStencilOp = 3;
pub const VK_STENCIL_OP_INCREMENT_AND_WRAP: VkStencilOp = 6;
pub const VK_STENCIL_OP_INVERT: VkStencilOp = 5;
pub const VK_STENCIL_OP_KEEP: VkStencilOp = 0;
pub const VK_STENCIL_OP_REPLACE: VkStencilOp = 2;
pub const VK_STENCIL_OP_ZERO: VkStencilOp = 1;
pub const VK_STENCIL_FACE_FRONT_BIT: VkStencilFaceFlagBits = 1;
pub const VK_STENCIL_FACE_BACK_BIT: VkStencilFaceFlagBits = 2;
pub const VK_IMAGE_ASPECT_DEPTH_BIT: VkImageAspectFlagBits = 2;
pub const VK_IMAGE_ASPECT_STENCIL_BIT: VkImageAspectFlagBits = 4;
pub const VK_IMAGE_ASPECT_COLOR_BIT: VkImageAspectFlagBits = 1;
pub const VK_VERTEX_INPUT_RATE_VERTEX: VkVertexInputRate = 0;
pub const VK_VERTEX_INPUT_RATE_INSTANCE: VkVertexInputRate = 1;
pub const VK_FORMAT_FEATURE_VERTEX_BUFFER_BIT: VkFormatFeatureFlagBits = 64;
pub const VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BLEND_BIT: VkFormatFeatureFlagBits = 256;
pub const VK_FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT: VkFormatFeatureFlagBits = 512;
pub const VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT: VkImageUsageFlagBits = 32;
pub const VK_STRUCTURE_TYPE_RENDERING_INFO: VkStructureType = 1000044000;
pub const VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO: VkStructureType = 1000044001;
pub const VK_ATTACHMENT_LOAD_OP_LOAD: VkAttachmentLoadOp = 0;
pub const VK_ATTACHMENT_LOAD_OP_CLEAR: VkAttachmentLoadOp = 1;
pub const VK_ATTACHMENT_LOAD_OP_DONT_CARE: VkAttachmentLoadOp = 2;
pub const VK_ATTACHMENT_STORE_OP_STORE: VkAttachmentStoreOp = 0;
pub const VK_ATTACHMENT_STORE_OP_DONT_CARE: VkAttachmentStoreOp = 1;
pub const VK_RESOLVE_MODE_NONE: VkResolveModeFlagBits = 0;
pub const VK_RESOLVE_MODE_AVERAGE_BIT: VkResolveModeFlagBits = 2;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO: VkStructureType = 38;
pub const VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO: VkStructureType = 37;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO: VkStructureType = 43;
pub const VK_SUBPASS_CONTENTS_INLINE: VkSubpassContents = 0;
pub const VK_BUFFER_USAGE_STORAGE_BUFFER_BIT: VkBufferUsageFlagBits = 32;
pub const VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO: VkStructureType = 16;
pub const VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO: VkStructureType = 30;
pub const VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO: VkStructureType = 29;
pub const VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO: VkStructureType = 18;
pub const VK_SHADER_STAGE_VERTEX_BIT: VkShaderStageFlagBits = 1;
pub const VK_SHADER_STAGE_FRAGMENT_BIT: VkShaderStageFlagBits = 16;
pub const VK_SHADER_STAGE_COMPUTE_BIT: VkShaderStageFlagBits = 32;
pub const VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT: VkPipelineStageFlagBits = 1024;
pub const VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT: VkPipelineStageFlagBits = 2048;
pub const VK_PIPELINE_STAGE_HOST_BIT: VkPipelineStageFlagBits = 16384;
pub const VK_ACCESS_SHADER_WRITE_BIT: VkAccessFlagBits = 64;
pub const VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT: VkAccessFlagBits = 256;
pub const VK_ACCESS_TRANSFER_READ_BIT: VkAccessFlagBits = 2048;
pub const VK_ACCESS_TRANSFER_WRITE_BIT: VkAccessFlagBits = 4096;
pub const VK_ACCESS_HOST_READ_BIT: VkAccessFlagBits = 8192;
pub const VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT: VkAccessFlagBits = 1024;
pub const VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT: VkPipelineStageFlagBits = 512;
pub const VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT: VkPipelineStageFlagBits = 256;
pub const VK_PIPELINE_STAGE_ALL_COMMANDS_BIT: VkPipelineStageFlagBits = 65536;
pub const VK_ACCESS_COLOR_ATTACHMENT_READ_BIT: VkAccessFlagBits = 128;
pub const VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_READ_BIT: VkAccessFlagBits = 512;
pub const VK_ACCESS_MEMORY_READ_BIT: VkAccessFlagBits = 32768;
pub const VK_ACCESS_MEMORY_WRITE_BIT: VkAccessFlagBits = 65536;
pub const VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER: VkStructureType = 45;
pub const VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO: VkStructureType = 28;
pub const VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO: VkStructureType = 19;
pub const VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO: VkStructureType = 20;
pub const VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO: VkStructureType = 22;
pub const VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO: VkStructureType = 23;
pub const VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO: VkStructureType = 24;
pub const VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO: VkStructureType = 25;
pub const VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO: VkStructureType = 26;
pub const VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO: VkStructureType = 27;
pub const VK_STRUCTURE_TYPE_MEMORY_BARRIER: VkStructureType = 46;
pub const VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE: VkStructureType = 6;
pub const VK_DYNAMIC_STATE_VIEWPORT: VkDynamicState = 0;
pub const VK_DYNAMIC_STATE_SCISSOR: VkDynamicState = 1;
pub const VK_DYNAMIC_STATE_LINE_WIDTH: VkDynamicState = 2;
pub const VK_DYNAMIC_STATE_DEPTH_BIAS: VkDynamicState = 3;
pub const VK_DYNAMIC_STATE_BLEND_CONSTANTS: VkDynamicState = 4;
pub const VK_DYNAMIC_STATE_DEPTH_BOUNDS: VkDynamicState = 5;
pub const VK_DYNAMIC_STATE_STENCIL_COMPARE_MASK: VkDynamicState = 6;
pub const VK_DYNAMIC_STATE_STENCIL_WRITE_MASK: VkDynamicState = 7;
pub const VK_DYNAMIC_STATE_STENCIL_REFERENCE: VkDynamicState = 8;
pub const VK_IMAGE_USAGE_TRANSFER_SRC_BIT: VkImageUsageFlagBits = 1;
pub const VK_IMAGE_LAYOUT_UNDEFINED: VkImageLayout = 0;
pub const VK_IMAGE_LAYOUT_GENERAL: VkImageLayout = 1;
pub const VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL: VkImageLayout = 2;
pub const VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL: VkImageLayout = 3;
pub const VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL: VkImageLayout = 6;
pub const VK_BUFFER_USAGE_VERTEX_BUFFER_BIT: VkBufferUsageFlagBits = 128;
pub const VK_BUFFER_USAGE_INDEX_BUFFER_BIT: VkBufferUsageFlagBits = 64;
pub const VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT: VkBufferUsageFlagBits = 256;
pub const VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT: VkBufferUsageFlagBits = 16;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES: VkStructureType = 51;
pub const VK_DYNAMIC_STATE_CULL_MODE: VkDynamicState = 1000267000;
pub const VK_DYNAMIC_STATE_FRONT_FACE: VkDynamicState = 1000267001;
pub const VK_DYNAMIC_STATE_PRIMITIVE_TOPOLOGY: VkDynamicState = 1000267002;
pub const VK_DYNAMIC_STATE_VIEWPORT_WITH_COUNT: VkDynamicState = 1000267003;
pub const VK_DYNAMIC_STATE_SCISSOR_WITH_COUNT: VkDynamicState = 1000267004;
pub const VK_DYNAMIC_STATE_VERTEX_INPUT_BINDING_STRIDE: VkDynamicState = 1000267005;
pub const VK_DYNAMIC_STATE_DEPTH_TEST_ENABLE: VkDynamicState = 1000267006;
pub const VK_DYNAMIC_STATE_DEPTH_WRITE_ENABLE: VkDynamicState = 1000267007;
pub const VK_DYNAMIC_STATE_DEPTH_COMPARE_OP: VkDynamicState = 1000267008;
pub const VK_DYNAMIC_STATE_DEPTH_BOUNDS_TEST_ENABLE: VkDynamicState = 1000267009;
pub const VK_DYNAMIC_STATE_STENCIL_TEST_ENABLE: VkDynamicState = 1000267010;
pub const VK_DYNAMIC_STATE_STENCIL_OP: VkDynamicState = 1000267011;
pub const VK_ERROR_INVALID_EXTERNAL_HANDLE: VkResult = -1000072003;
pub const VK_ERROR_TOO_MANY_OBJECTS: VkResult = -10;
pub const VK_STRUCTURE_TYPE_IMPORT_MEMORY_FD_INFO_KHR: VkStructureType = 1000074000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO: VkStructureType = 1000071000;
pub const VK_STRUCTURE_TYPE_EXTERNAL_IMAGE_FORMAT_PROPERTIES: VkStructureType = 1000071001;
pub const VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO: VkStructureType = 1000072002;
pub const VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_IMAGE_CREATE_INFO: VkStructureType = 1000072001;
pub const VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_2: VkStructureType = 1000059002;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_MULTIVIEW_CREATE_INFO: VkStructureType = 1000053000;
pub const VK_STRUCTURE_TYPE_MEMORY_GET_FD_INFO_KHR: VkStructureType = 1000074002;
pub const VK_STRUCTURE_TYPE_MEMORY_FD_PROPERTIES_KHR: VkStructureType = 1000074001;
pub const VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_EXT: VkStructureType = 1000158000;
pub const VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_2_EXT: VkStructureType = 1000158006;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_DRM_FORMAT_MODIFIER_INFO_EXT: VkStructureType = 1000158002;
pub const VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_LIST_CREATE_INFO_EXT: VkStructureType = 1000158003;
pub const VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT: VkStructureType = 1000158004;
pub const VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_PROPERTIES_EXT: VkStructureType = 1000158005;
pub const VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT: VkImageTiling = 1000158000;
pub const VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT: VkExternalMemoryHandleTypeFlagBits = 1;
pub const VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT: VkExternalMemoryHandleTypeFlagBits = 512;
pub const VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT: VkExternalMemoryFeatureFlagBits = 2;
pub const VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT: VkExternalMemoryFeatureFlagBits = 4;
pub const VK_STRUCTURE_TYPE_IMPORT_SEMAPHORE_FD_INFO_KHR: VkStructureType = 1000079000;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_GET_FD_INFO_KHR: VkStructureType = 1000079001;
pub const VK_STRUCTURE_TYPE_EXPORT_SEMAPHORE_CREATE_INFO: VkStructureType = 1000077000;
pub const VK_EXTERNAL_SEMAPHORE_FEATURE_EXPORTABLE_BIT: VkExternalSemaphoreFeatureFlagBits = 1;
pub const VK_EXTERNAL_SEMAPHORE_FEATURE_IMPORTABLE_BIT: VkExternalSemaphoreFeatureFlagBits = 2;
pub const VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT: VkExternalSemaphoreHandleTypeFlagBits = 16;
pub const VK_SEMAPHORE_IMPORT_TEMPORARY_BIT: VkSemaphoreImportFlagBits = 1;
pub const VK_SEMAPHORE_WAIT_ANY_BIT: VkSemaphoreWaitFlagBits = 1;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRM_PROPERTIES_EXT: VkStructureType = 1000353000;
pub const VK_ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT: VkResult = -1000158000;
pub const VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT: VkImageAspectFlagBits = 128;
pub const VK_IMAGE_ASPECT_MEMORY_PLANE_1_BIT_EXT: VkImageAspectFlagBits = 256;
pub const VK_IMAGE_ASPECT_MEMORY_PLANE_2_BIT_EXT: VkImageAspectFlagBits = 512;
pub const VK_IMAGE_ASPECT_PLANE_0_BIT: VkImageAspectFlagBits = 16;
pub const VK_IMAGE_ASPECT_PLANE_1_BIT: VkImageAspectFlagBits = 32;
pub const VK_IMAGE_ASPECT_PLANE_2_BIT: VkImageAspectFlagBits = 64;
pub const VK_STRUCTURE_TYPE_WAYLAND_SURFACE_CREATE_INFO_KHR: VkStructureType = 1000006000;
pub const VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR: VkStructureType = 1000001000;
pub const VK_STRUCTURE_TYPE_PRESENT_INFO_KHR: VkStructureType = 1000001001;
pub const VK_STRUCTURE_TYPE_IMAGE_SWAPCHAIN_CREATE_INFO_KHR: VkStructureType = 1000060008;
pub const VK_STRUCTURE_TYPE_BIND_IMAGE_MEMORY_SWAPCHAIN_INFO_KHR: VkStructureType = 1000060009;
pub const VK_ERROR_OUT_OF_DATE_KHR: VkResult = -1000001004;
pub const VK_ERROR_SURFACE_LOST_KHR: VkResult = -1000000000;
pub const VK_PRESENT_MODE_FIFO_KHR: VkPresentModeKHR = 2;
pub const VK_PRESENT_MODE_MAILBOX_KHR: VkPresentModeKHR = 1;
pub const VK_COLOR_SPACE_SRGB_NONLINEAR_KHR: VkColorSpaceKHR = 0;
pub const VK_COLOR_SPACE_PASS_THROUGH_EXT: VkColorSpaceKHR = 1000104013;
pub const VK_SWAPCHAIN_CREATE_MUTABLE_FORMAT_BIT_KHR: VkSwapchainCreateFlagBitsKHR = 4;
pub const VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR: VkSurfaceTransformFlagBitsKHR = 1;
pub const VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR: VkCompositeAlphaFlagBitsKHR = 1;
pub const VK_COMPOSITE_ALPHA_PRE_MULTIPLIED_BIT_KHR: VkCompositeAlphaFlagBitsKHR = 2;
pub const VK_DEVICE_GROUP_PRESENT_MODE_LOCAL_BIT_KHR: VkDeviceGroupPresentModeFlagBitsKHR = 1;
pub const VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT: VkImageUsageFlagBits = 128;
pub const VK_IMAGE_USAGE_TRANSIENT_ATTACHMENT_BIT: VkImageUsageFlagBits = 64;
pub const VK_IMAGE_USAGE_TRANSFER_DST_BIT: VkImageUsageFlagBits = 2;
pub const VK_FORMAT_UNDEFINED: VkFormat = 0;
pub const VK_STRUCTURE_TYPE_ATTACHMENT_DESCRIPTION_2: VkStructureType = 1000109000;
pub const VK_STRUCTURE_TYPE_ATTACHMENT_REFERENCE_2: VkStructureType = 1000109001;
pub const VK_STRUCTURE_TYPE_BIND_BUFFER_MEMORY_INFO: VkStructureType = 1000157000;
pub const VK_STRUCTURE_TYPE_BIND_IMAGE_MEMORY_INFO: VkStructureType = 1000157001;
pub const VK_STRUCTURE_TYPE_DEVICE_QUEUE_INFO_2: VkStructureType = 1000145003;
pub const VK_STRUCTURE_TYPE_EXTERNAL_BUFFER_PROPERTIES: VkStructureType = 1000071003;
pub const VK_STRUCTURE_TYPE_IMAGE_FORMAT_LIST_CREATE_INFO: VkStructureType = 1000147000;
pub const VK_STRUCTURE_TYPE_IMAGE_FORMAT_PROPERTIES_2: VkStructureType = 1000059003;
pub const VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_3: VkStructureType = 1000360000;
pub const VK_STRUCTURE_TYPE_IMAGE_VIEW_USAGE_CREATE_INFO: VkStructureType = 1000117002;
pub const VK_STRUCTURE_TYPE_MEMORY_DEDICATED_ALLOCATE_INFO: VkStructureType = 1000127001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_BUFFER_INFO: VkStructureType = 1000071002;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_FORMAT_INFO_2: VkStructureType = 1000059004;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2: VkStructureType = 1000059001;
pub const VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO: VkStructureType = 1000044002;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO_2: VkStructureType = 1000109004;
pub const VK_STRUCTURE_TYPE_SUBPASS_BEGIN_INFO: VkStructureType = 1000109005;
pub const VK_STRUCTURE_TYPE_SUBPASS_DESCRIPTION_2: VkStructureType = 1000109002;
pub const VK_STRUCTURE_TYPE_SUBPASS_DESCRIPTION_DEPTH_STENCIL_RESOLVE: VkStructureType = 1000199001;
pub const VK_STRUCTURE_TYPE_SUBPASS_END_INFO: VkStructureType = 1000109006;
pub const VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT: VkCommandPoolCreateFlagBits = 2;
pub const VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT: VkCommandBufferUsageFlagBits = 1;
pub const VK_DYNAMIC_STATE_RASTERIZER_DISCARD_ENABLE: VkDynamicState = 1000377001;
pub const VK_DYNAMIC_STATE_DEPTH_BIAS_ENABLE: VkDynamicState = 1000377002;
pub const VK_DYNAMIC_STATE_PRIMITIVE_RESTART_ENABLE: VkDynamicState = 1000377004;
pub const VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT: VkPipelineCreateFlagBits = 256;
pub const VK_PIPELINE_CREATE_EARLY_RETURN_ON_FAILURE_BIT: VkPipelineCreateFlagBits = 512;
pub const VK_PIPELINE_COMPILE_REQUIRED: VkResult = 1000297000;
pub const VK_PIPELINE_STAGE_2_TOP_OF_PIPE_BIT: VkPipelineStageFlagBits2 = 1;
pub const VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT: VkPipelineStageFlagBits2 = 2048;
pub const VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT: VkPipelineStageFlagBits2 = 4096;
pub const VK_PIPELINE_STAGE_2_COPY_BIT: VkPipelineStageFlagBits2 = 4294967296;
pub const VK_PIPELINE_STAGE_2_BLIT_BIT: VkPipelineStageFlagBits2 = 17179869184;
pub const VK_PIPELINE_STAGE_2_RESOLVE_BIT: VkPipelineStageFlagBits2 = 8589934592;
pub const VK_PIPELINE_STAGE_2_CLEAR_BIT: VkPipelineStageFlagBits2 = 34359738368;
pub const VK_PIPELINE_STAGE_2_HOST_BIT: VkPipelineStageFlagBits2 = 16384;
pub const VK_PIPELINE_STAGE_2_NONE: VkPipelineStageFlagBits2 = 0;
pub const VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK: VkDescriptorType = 1000138000;
pub const VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET_INLINE_UNIFORM_BLOCK: VkStructureType = 1000138002;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_INLINE_UNIFORM_BLOCK_CREATE_INFO: VkStructureType = 1000138003;
pub const VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_REQUIRED_SUBGROUP_SIZE_CREATE_INFO: VkStructureType = 1000225001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_PROPERTIES: VkStructureType = 54;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_4_PROPERTIES: VkStructureType = 1000413001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SUBGROUP_SIZE_CONTROL_PROPERTIES: VkStructureType = 1000225000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_COOPERATIVE_MATRIX_PROPERTIES_KHR: VkStructureType = 1000506002;
pub const VK_STRUCTURE_TYPE_COOPERATIVE_MATRIX_PROPERTIES_KHR: VkStructureType = 1000506001;
pub const VK_COMPONENT_TYPE_FLOAT16_KHR: VkComponentTypeKHR = 0;
pub const VK_COMPONENT_TYPE_FLOAT32_KHR: VkComponentTypeKHR = 1;
pub const VK_COMPONENT_TYPE_SINT8_KHR: VkComponentTypeKHR = 3;
pub const VK_COMPONENT_TYPE_UINT8_KHR: VkComponentTypeKHR = 7;
pub const VK_COMPONENT_TYPE_SINT32_KHR: VkComponentTypeKHR = 5;
pub const VK_COMPONENT_TYPE_UINT32_KHR: VkComponentTypeKHR = 9;
pub const VK_SCOPE_SUBGROUP_KHR: VkScopeKHR = 3;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_INLINE_UNIFORM_BLOCK_PROPERTIES: VkStructureType = 1000138001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TEXEL_BUFFER_ALIGNMENT_PROPERTIES: VkStructureType = 1000281001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SHADER_INTEGER_DOT_PRODUCT_PROPERTIES: VkStructureType = 1000280001;
pub const VK_STRUCTURE_TYPE_VIDEO_PROFILE_INFO_KHR: VkStructureType = 1000023000;
pub const VK_STRUCTURE_TYPE_VIDEO_CAPABILITIES_KHR: VkStructureType = 1000023001;
pub const VK_STRUCTURE_TYPE_VIDEO_PICTURE_RESOURCE_INFO_KHR: VkStructureType = 1000023002;
pub const VK_STRUCTURE_TYPE_VIDEO_SESSION_MEMORY_REQUIREMENTS_KHR: VkStructureType = 1000023003;
pub const VK_STRUCTURE_TYPE_BIND_VIDEO_SESSION_MEMORY_INFO_KHR: VkStructureType = 1000023004;
pub const VK_STRUCTURE_TYPE_VIDEO_SESSION_CREATE_INFO_KHR: VkStructureType = 1000023005;
pub const VK_STRUCTURE_TYPE_VIDEO_SESSION_PARAMETERS_CREATE_INFO_KHR: VkStructureType = 1000023006;
pub const VK_STRUCTURE_TYPE_VIDEO_SESSION_PARAMETERS_UPDATE_INFO_KHR: VkStructureType = 1000023007;
pub const VK_STRUCTURE_TYPE_VIDEO_BEGIN_CODING_INFO_KHR: VkStructureType = 1000023008;
pub const VK_STRUCTURE_TYPE_VIDEO_END_CODING_INFO_KHR: VkStructureType = 1000023009;
pub const VK_STRUCTURE_TYPE_VIDEO_CODING_CONTROL_INFO_KHR: VkStructureType = 1000023010;
pub const VK_STRUCTURE_TYPE_VIDEO_REFERENCE_SLOT_INFO_KHR: VkStructureType = 1000023011;
pub const VK_STRUCTURE_TYPE_QUEUE_FAMILY_VIDEO_PROPERTIES_KHR: VkStructureType = 1000023012;
pub const VK_STRUCTURE_TYPE_VIDEO_PROFILE_LIST_INFO_KHR: VkStructureType = 1000023013;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VIDEO_FORMAT_INFO_KHR: VkStructureType = 1000023014;
pub const VK_STRUCTURE_TYPE_VIDEO_FORMAT_PROPERTIES_KHR: VkStructureType = 1000023015;
pub const VK_STRUCTURE_TYPE_QUEUE_FAMILY_QUERY_RESULT_STATUS_PROPERTIES_KHR: VkStructureType = 1000023016;
pub const VK_OBJECT_TYPE_VIDEO_SESSION_KHR: VkObjectType = 1000023000;
pub const VK_OBJECT_TYPE_VIDEO_SESSION_PARAMETERS_KHR: VkObjectType = 1000023001;
pub const VK_QUERY_TYPE_RESULT_STATUS_ONLY_KHR: VkQueryType = 1000023000;
pub const VK_QUERY_RESULT_WITH_STATUS_BIT_KHR: VkQueryResultFlagBits = 16;
pub const VK_ERROR_IMAGE_USAGE_NOT_SUPPORTED_KHR: VkResult = -1000023000;
pub const VK_ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR: VkResult = -1000023001;
pub const VK_ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR: VkResult = -1000023002;
pub const VK_ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR: VkResult = -1000023003;
pub const VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR: VkResult = -1000023004;
pub const VK_ERROR_VIDEO_STD_VERSION_NOT_SUPPORTED_KHR: VkResult = -1000023005;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_INFO_KHR: VkStructureType = 1000024000;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_CAPABILITIES_KHR: VkStructureType = 1000024001;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_USAGE_INFO_KHR: VkStructureType = 1000024002;
pub const VK_QUEUE_VIDEO_DECODE_BIT_KHR: VkQueueFlagBits = 32;
pub const VK_PIPELINE_STAGE_2_VIDEO_DECODE_BIT_KHR: VkPipelineStageFlagBits2 = 67108864;
pub const VK_ACCESS_2_VIDEO_DECODE_READ_BIT_KHR: VkAccessFlagBits2 = 34359738368;
pub const VK_FORMAT_FEATURE_2_SAMPLED_IMAGE_DEPTH_COMPARISON_BIT: VkFormatFeatureFlagBits2 = 8589934592;
pub const VK_ACCESS_2_VIDEO_DECODE_WRITE_BIT_KHR: VkAccessFlagBits2 = 68719476736;
pub const VK_BUFFER_USAGE_VIDEO_DECODE_SRC_BIT_KHR: VkBufferUsageFlagBits = 8192;
pub const VK_BUFFER_USAGE_VIDEO_DECODE_DST_BIT_KHR: VkBufferUsageFlagBits = 16384;
pub const VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR: VkImageUsageFlagBits = 1024;
pub const VK_IMAGE_USAGE_VIDEO_DECODE_SRC_BIT_KHR: VkImageUsageFlagBits = 2048;
pub const VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR: VkImageUsageFlagBits = 4096;
pub const VK_FORMAT_FEATURE_VIDEO_DECODE_OUTPUT_BIT_KHR: VkFormatFeatureFlagBits = 33554432;
pub const VK_FORMAT_FEATURE_VIDEO_DECODE_DPB_BIT_KHR: VkFormatFeatureFlagBits = 67108864;
pub const VK_IMAGE_LAYOUT_VIDEO_DECODE_DST_KHR: VkImageLayout = 1000024000;
pub const VK_IMAGE_LAYOUT_VIDEO_DECODE_SRC_KHR: VkImageLayout = 1000024001;
pub const VK_IMAGE_LAYOUT_VIDEO_DECODE_DPB_KHR: VkImageLayout = 1000024002;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_CAPABILITIES_KHR: VkStructureType = 1000040000;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PICTURE_INFO_KHR: VkStructureType = 1000040001;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PROFILE_INFO_KHR: VkStructureType = 1000040003;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_CREATE_INFO_KHR: VkStructureType = 1000040004;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_ADD_INFO_KHR: VkStructureType = 1000040005;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_DPB_SLOT_INFO_KHR: VkStructureType = 1000040006;
pub const VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR: VkVideoCodecOperationFlagBitsKHR = 1;
pub const VK_VIDEO_CODEC_OPERATION_NONE_KHR: VkVideoCodecOperationFlagBitsKHR = 0;
pub const VK_VIDEO_CHROMA_SUBSAMPLING_INVALID_KHR: VkVideoChromaSubsamplingFlagBitsKHR = 0;
pub const VK_VIDEO_CHROMA_SUBSAMPLING_MONOCHROME_BIT_KHR: VkVideoChromaSubsamplingFlagBitsKHR = 1;
pub const VK_VIDEO_CHROMA_SUBSAMPLING_420_BIT_KHR: VkVideoChromaSubsamplingFlagBitsKHR = 2;
pub const VK_VIDEO_CHROMA_SUBSAMPLING_422_BIT_KHR: VkVideoChromaSubsamplingFlagBitsKHR = 4;
pub const VK_VIDEO_CHROMA_SUBSAMPLING_444_BIT_KHR: VkVideoChromaSubsamplingFlagBitsKHR = 8;
pub const VK_VIDEO_COMPONENT_BIT_DEPTH_INVALID_KHR: VkVideoComponentBitDepthFlagBitsKHR = 0;
pub const VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR: VkVideoComponentBitDepthFlagBitsKHR = 1;
pub const VK_VIDEO_COMPONENT_BIT_DEPTH_10_BIT_KHR: VkVideoComponentBitDepthFlagBitsKHR = 4;
pub const VK_VIDEO_COMPONENT_BIT_DEPTH_12_BIT_KHR: VkVideoComponentBitDepthFlagBitsKHR = 16;
pub const VK_VIDEO_CAPABILITY_PROTECTED_CONTENT_BIT_KHR: VkVideoCapabilityFlagBitsKHR = 1;
pub const VK_VIDEO_CAPABILITY_SEPARATE_REFERENCE_IMAGES_BIT_KHR: VkVideoCapabilityFlagBitsKHR = 2;
pub const VK_VIDEO_SESSION_CREATE_PROTECTED_CONTENT_BIT_KHR: VkVideoSessionCreateFlagBitsKHR = 1;
pub const VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR: VkVideoDecodeH264PictureLayoutFlagBitsKHR = 0;
pub const VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR: VkVideoDecodeH264PictureLayoutFlagBitsKHR = 1;
pub const VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_SEPARATE_PLANES_BIT_KHR: VkVideoDecodeH264PictureLayoutFlagBitsKHR = 2;
pub const VK_VIDEO_CODING_CONTROL_RESET_BIT_KHR: VkVideoCodingControlFlagBitsKHR = 1;
pub const VK_QUERY_RESULT_STATUS_ERROR_KHR: VkQueryResultStatusKHR = -1;
pub const VK_QUERY_RESULT_STATUS_NOT_READY_KHR: VkQueryResultStatusKHR = 0;
pub const VK_QUERY_RESULT_STATUS_COMPLETE_KHR: VkQueryResultStatusKHR = 1;
pub const VK_VIDEO_DECODE_USAGE_DEFAULT_KHR: VkVideoDecodeUsageFlagBitsKHR = 0;
pub const VK_VIDEO_DECODE_USAGE_TRANSCODING_BIT_KHR: VkVideoDecodeUsageFlagBitsKHR = 1;
pub const VK_VIDEO_DECODE_USAGE_OFFLINE_BIT_KHR: VkVideoDecodeUsageFlagBitsKHR = 2;
pub const VK_VIDEO_DECODE_USAGE_STREAMING_BIT_KHR: VkVideoDecodeUsageFlagBitsKHR = 4;
pub const VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_COINCIDE_BIT_KHR: VkVideoDecodeCapabilityFlagBitsKHR = 1;
pub const VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_DISTINCT_BIT_KHR: VkVideoDecodeCapabilityFlagBitsKHR = 2;
pub const STD_VIDEO_H264_CHROMA_FORMAT_IDC_MONOCHROME: StdVideoH264ChromaFormatIdc = 0;
pub const STD_VIDEO_H264_CHROMA_FORMAT_IDC_420: StdVideoH264ChromaFormatIdc = 1;
pub const STD_VIDEO_H264_CHROMA_FORMAT_IDC_422: StdVideoH264ChromaFormatIdc = 2;
pub const STD_VIDEO_H264_CHROMA_FORMAT_IDC_444: StdVideoH264ChromaFormatIdc = 3;
pub const STD_VIDEO_H264_CHROMA_FORMAT_IDC_INVALID: StdVideoH264ChromaFormatIdc = 2147483647;
pub const STD_VIDEO_H264_PROFILE_IDC_BASELINE: StdVideoH264ProfileIdc = 66;
pub const STD_VIDEO_H264_PROFILE_IDC_MAIN: StdVideoH264ProfileIdc = 77;
pub const STD_VIDEO_H264_PROFILE_IDC_HIGH: StdVideoH264ProfileIdc = 100;
pub const STD_VIDEO_H264_PROFILE_IDC_HIGH_10: StdVideoH264ProfileIdc = 110;
pub const STD_VIDEO_H264_PROFILE_IDC_HIGH_422: StdVideoH264ProfileIdc = 122;
pub const STD_VIDEO_H264_PROFILE_IDC_HIGH_444_PREDICTIVE: StdVideoH264ProfileIdc = 244;
pub const STD_VIDEO_H264_PROFILE_IDC_INVALID: StdVideoH264ProfileIdc = 2147483647;
pub const STD_VIDEO_H264_LEVEL_IDC_1_0: StdVideoH264LevelIdc = 0;
pub const STD_VIDEO_H264_LEVEL_IDC_1_1: StdVideoH264LevelIdc = 1;
pub const STD_VIDEO_H264_LEVEL_IDC_1_2: StdVideoH264LevelIdc = 2;
pub const STD_VIDEO_H264_LEVEL_IDC_1_3: StdVideoH264LevelIdc = 3;
pub const STD_VIDEO_H264_LEVEL_IDC_2_0: StdVideoH264LevelIdc = 4;
pub const STD_VIDEO_H264_LEVEL_IDC_2_1: StdVideoH264LevelIdc = 5;
pub const STD_VIDEO_H264_LEVEL_IDC_2_2: StdVideoH264LevelIdc = 6;
pub const STD_VIDEO_H264_LEVEL_IDC_3_0: StdVideoH264LevelIdc = 7;
pub const STD_VIDEO_H264_LEVEL_IDC_3_1: StdVideoH264LevelIdc = 8;
pub const STD_VIDEO_H264_LEVEL_IDC_3_2: StdVideoH264LevelIdc = 9;
pub const STD_VIDEO_H264_LEVEL_IDC_4_0: StdVideoH264LevelIdc = 10;
pub const STD_VIDEO_H264_LEVEL_IDC_4_1: StdVideoH264LevelIdc = 11;
pub const STD_VIDEO_H264_LEVEL_IDC_4_2: StdVideoH264LevelIdc = 12;
pub const STD_VIDEO_H264_LEVEL_IDC_5_0: StdVideoH264LevelIdc = 13;
pub const STD_VIDEO_H264_LEVEL_IDC_5_1: StdVideoH264LevelIdc = 14;
pub const STD_VIDEO_H264_LEVEL_IDC_5_2: StdVideoH264LevelIdc = 15;
pub const STD_VIDEO_H264_LEVEL_IDC_6_0: StdVideoH264LevelIdc = 16;
pub const STD_VIDEO_H264_LEVEL_IDC_6_1: StdVideoH264LevelIdc = 17;
pub const STD_VIDEO_H264_LEVEL_IDC_6_2: StdVideoH264LevelIdc = 18;
pub const STD_VIDEO_H264_LEVEL_IDC_INVALID: StdVideoH264LevelIdc = 2147483647;
pub const STD_VIDEO_H264_POC_TYPE_0: StdVideoH264PocType = 0;
pub const STD_VIDEO_H264_POC_TYPE_1: StdVideoH264PocType = 1;
pub const STD_VIDEO_H264_POC_TYPE_2: StdVideoH264PocType = 2;
pub const STD_VIDEO_H264_POC_TYPE_INVALID: StdVideoH264PocType = 2147483647;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_UNSPECIFIED: StdVideoH264AspectRatioIdc = 0;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_SQUARE: StdVideoH264AspectRatioIdc = 1;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_12_11: StdVideoH264AspectRatioIdc = 2;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_10_11: StdVideoH264AspectRatioIdc = 3;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_16_11: StdVideoH264AspectRatioIdc = 4;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_40_33: StdVideoH264AspectRatioIdc = 5;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_24_11: StdVideoH264AspectRatioIdc = 6;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_20_11: StdVideoH264AspectRatioIdc = 7;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_32_11: StdVideoH264AspectRatioIdc = 8;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_80_33: StdVideoH264AspectRatioIdc = 9;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_18_11: StdVideoH264AspectRatioIdc = 10;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_15_11: StdVideoH264AspectRatioIdc = 11;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_64_33: StdVideoH264AspectRatioIdc = 12;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_160_99: StdVideoH264AspectRatioIdc = 13;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_4_3: StdVideoH264AspectRatioIdc = 14;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_3_2: StdVideoH264AspectRatioIdc = 15;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_2_1: StdVideoH264AspectRatioIdc = 16;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_EXTENDED_SAR: StdVideoH264AspectRatioIdc = 255;
pub const STD_VIDEO_H264_ASPECT_RATIO_IDC_INVALID: StdVideoH264AspectRatioIdc = 2147483647;
pub const STD_VIDEO_H264_WEIGHTED_BIPRED_IDC_DEFAULT: StdVideoH264WeightedBipredIdc = 0;
pub const STD_VIDEO_H264_WEIGHTED_BIPRED_IDC_EXPLICIT: StdVideoH264WeightedBipredIdc = 1;
pub const STD_VIDEO_H264_WEIGHTED_BIPRED_IDC_IMPLICIT: StdVideoH264WeightedBipredIdc = 2;
pub const STD_VIDEO_H264_WEIGHTED_BIPRED_IDC_INVALID: StdVideoH264WeightedBipredIdc = 2147483647;
pub const STD_VIDEO_H264_MODIFICATION_OF_PIC_NUMS_IDC_SHORT_TERM_SUBTRACT: StdVideoH264ModificationOfPicNumsIdc = 0;
pub const STD_VIDEO_H264_MODIFICATION_OF_PIC_NUMS_IDC_SHORT_TERM_ADD: StdVideoH264ModificationOfPicNumsIdc = 1;
pub const STD_VIDEO_H264_MODIFICATION_OF_PIC_NUMS_IDC_LONG_TERM: StdVideoH264ModificationOfPicNumsIdc = 2;
pub const STD_VIDEO_H264_MODIFICATION_OF_PIC_NUMS_IDC_END: StdVideoH264ModificationOfPicNumsIdc = 3;
pub const STD_VIDEO_H264_MODIFICATION_OF_PIC_NUMS_IDC_INVALID: StdVideoH264ModificationOfPicNumsIdc = 2147483647;
pub const STD_VIDEO_H264_MEM_MGMT_CONTROL_OP_END: StdVideoH264MemMgmtControlOp = 0;
pub const STD_VIDEO_H264_MEM_MGMT_CONTROL_OP_UNMARK_SHORT_TERM: StdVideoH264MemMgmtControlOp = 1;
pub const STD_VIDEO_H264_MEM_MGMT_CONTROL_OP_UNMARK_LONG_TERM: StdVideoH264MemMgmtControlOp = 2;
pub const STD_VIDEO_H264_MEM_MGMT_CONTROL_OP_MARK_LONG_TERM: StdVideoH264MemMgmtControlOp = 3;
pub const STD_VIDEO_H264_MEM_MGMT_CONTROL_OP_SET_MAX_LONG_TERM_INDEX: StdVideoH264MemMgmtControlOp = 4;
pub const STD_VIDEO_H264_MEM_MGMT_CONTROL_OP_UNMARK_ALL: StdVideoH264MemMgmtControlOp = 5;
pub const STD_VIDEO_H264_MEM_MGMT_CONTROL_OP_MARK_CURRENT_AS_LONG_TERM: StdVideoH264MemMgmtControlOp = 6;
pub const STD_VIDEO_H264_MEM_MGMT_CONTROL_OP_INVALID: StdVideoH264MemMgmtControlOp = 2147483647;
pub const STD_VIDEO_H264_CABAC_INIT_IDC_0: StdVideoH264CabacInitIdc = 0;
pub const STD_VIDEO_H264_CABAC_INIT_IDC_1: StdVideoH264CabacInitIdc = 1;
pub const STD_VIDEO_H264_CABAC_INIT_IDC_2: StdVideoH264CabacInitIdc = 2;
pub const STD_VIDEO_H264_CABAC_INIT_IDC_INVALID: StdVideoH264CabacInitIdc = 2147483647;
pub const STD_VIDEO_H264_DISABLE_DEBLOCKING_FILTER_IDC_DISABLED: StdVideoH264DisableDeblockingFilterIdc = 0;
pub const STD_VIDEO_H264_DISABLE_DEBLOCKING_FILTER_IDC_ENABLED: StdVideoH264DisableDeblockingFilterIdc = 1;
pub const STD_VIDEO_H264_DISABLE_DEBLOCKING_FILTER_IDC_PARTIAL: StdVideoH264DisableDeblockingFilterIdc = 2;
pub const STD_VIDEO_H264_DISABLE_DEBLOCKING_FILTER_IDC_INVALID: StdVideoH264DisableDeblockingFilterIdc = 2147483647;
pub const STD_VIDEO_H264_SLICE_TYPE_P: StdVideoH264SliceType = 0;
pub const STD_VIDEO_H264_SLICE_TYPE_B: StdVideoH264SliceType = 1;
pub const STD_VIDEO_H264_SLICE_TYPE_I: StdVideoH264SliceType = 2;
pub const STD_VIDEO_H264_SLICE_TYPE_INVALID: StdVideoH264SliceType = 2147483647;
pub const STD_VIDEO_H264_PICTURE_TYPE_P: StdVideoH264PictureType = 0;
pub const STD_VIDEO_H264_PICTURE_TYPE_B: StdVideoH264PictureType = 1;
pub const STD_VIDEO_H264_PICTURE_TYPE_I: StdVideoH264PictureType = 2;
pub const STD_VIDEO_H264_PICTURE_TYPE_IDR: StdVideoH264PictureType = 5;
pub const STD_VIDEO_H264_PICTURE_TYPE_INVALID: StdVideoH264PictureType = 2147483647;
pub const STD_VIDEO_H264_NON_VCL_NALU_TYPE_SPS: StdVideoH264NonVclNaluType = 0;
pub const STD_VIDEO_H264_NON_VCL_NALU_TYPE_PPS: StdVideoH264NonVclNaluType = 1;
pub const STD_VIDEO_H264_NON_VCL_NALU_TYPE_AUD: StdVideoH264NonVclNaluType = 2;
pub const STD_VIDEO_H264_NON_VCL_NALU_TYPE_PREFIX: StdVideoH264NonVclNaluType = 3;
pub const STD_VIDEO_H264_NON_VCL_NALU_TYPE_END_OF_SEQUENCE: StdVideoH264NonVclNaluType = 4;
pub const STD_VIDEO_H264_NON_VCL_NALU_TYPE_END_OF_STREAM: StdVideoH264NonVclNaluType = 5;
pub const STD_VIDEO_H264_NON_VCL_NALU_TYPE_PRECODED: StdVideoH264NonVclNaluType = 6;
pub const STD_VIDEO_H264_NON_VCL_NALU_TYPE_INVALID: StdVideoH264NonVclNaluType = 2147483647;
pub const STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_TOP: StdVideoDecodeH264FieldOrderCount = 0;
pub const STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_BOTTOM: StdVideoDecodeH264FieldOrderCount = 1;
pub const STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_INVALID: StdVideoDecodeH264FieldOrderCount = 2147483647;
pub const STD_VIDEO_AV1_PROFILE_MAIN: StdVideoAV1Profile = 0;
pub const STD_VIDEO_AV1_PROFILE_HIGH: StdVideoAV1Profile = 1;
pub const STD_VIDEO_AV1_PROFILE_PROFESSIONAL: StdVideoAV1Profile = 2;
pub const STD_VIDEO_AV1_FRAME_TYPE_KEY: StdVideoAV1FrameType = 0;
pub const STD_VIDEO_AV1_FRAME_TYPE_INTER: StdVideoAV1FrameType = 1;
pub const STD_VIDEO_AV1_FRAME_TYPE_INTRA_ONLY: StdVideoAV1FrameType = 2;
pub const STD_VIDEO_AV1_FRAME_TYPE_SWITCH: StdVideoAV1FrameType = 3;
pub const STD_VIDEO_AV1_INTERPOLATION_FILTER_EIGHTTAP: StdVideoAV1InterpolationFilter = 0;
pub const STD_VIDEO_AV1_INTERPOLATION_FILTER_SWITCHABLE: StdVideoAV1InterpolationFilter = 4;
pub const STD_VIDEO_AV1_TX_MODE_ONLY_4X4: StdVideoAV1TxMode = 0;
pub const STD_VIDEO_AV1_TX_MODE_LARGEST: StdVideoAV1TxMode = 1;
pub const STD_VIDEO_AV1_TX_MODE_SELECT: StdVideoAV1TxMode = 2;
pub const STD_VIDEO_AV1_FRAME_RESTORATION_TYPE_NONE: StdVideoAV1FrameRestorationType = 0;
pub const STD_VIDEO_AV1_LEVEL_6_1: StdVideoAV1Level = 17;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_CAPABILITIES_KHR: VkStructureType = 1000512000;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_PICTURE_INFO_KHR: VkStructureType = 1000512001;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_PROFILE_INFO_KHR: VkStructureType = 1000512003;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_SESSION_PARAMETERS_CREATE_INFO_KHR: VkStructureType = 1000512004;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_DPB_SLOT_INFO_KHR: VkStructureType = 1000512005;
pub const VK_VIDEO_CODEC_OPERATION_DECODE_AV1_BIT_KHR: VkVideoCodecOperationFlagBitsKHR = 4;

pub type PFN_vkCreateInstance = unsafe extern "system" fn(pCreateInfo: *const VkInstanceCreateInfo, pAllocator: *const VkAllocationCallbacks, pInstance: *mut VkInstance) -> VkResult;
pub type PFN_vkDestroyInstance = unsafe extern "system" fn(instance: VkInstance, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkEnumerateInstanceExtensionProperties = unsafe extern "system" fn(pLayerName: *const c_char, pPropertyCount: *mut u32, pProperties: *mut VkExtensionProperties) -> VkResult;
pub type PFN_vkEnumerateInstanceVersion = unsafe extern "system" fn(pApiVersion: *mut u32) -> VkResult;
pub type PFN_vkGetInstanceProcAddr = unsafe extern "system" fn(instance: VkInstance, pName: *const c_char) -> *const c_void;
pub type PFN_vkEnumeratePhysicalDevices = unsafe extern "system" fn(instance: VkInstance, pPhysicalDeviceCount: *mut u32, pPhysicalDevices: *mut VkPhysicalDevice) -> VkResult;
pub type PFN_vkGetPhysicalDeviceProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pProperties: *mut VkPhysicalDeviceProperties);
pub type PFN_vkGetPhysicalDeviceProperties2 = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pProperties: *mut VkPhysicalDeviceProperties2);
pub type PFN_vkGetPhysicalDeviceFeatures = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pFeatures: *mut VkPhysicalDeviceFeatures);
pub type PFN_vkGetPhysicalDeviceFeatures2 = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pFeatures: *mut VkPhysicalDeviceFeatures2);
pub type PFN_vkEnumeratePhysicalDeviceGroups = unsafe extern "system" fn(instance: VkInstance, pPhysicalDeviceGroupCount: *mut u32, pPhysicalDeviceGroupProperties: *mut VkPhysicalDeviceGroupProperties) -> VkResult;
pub type PFN_vkEnumeratePhysicalDeviceGroupsKHR = unsafe extern "system" fn(instance: VkInstance, pPhysicalDeviceGroupCount: *mut u32, pPhysicalDeviceGroupProperties: *mut VkPhysicalDeviceGroupProperties) -> VkResult;
pub type PFN_vkGetPhysicalDeviceFormatProperties2 = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, format: VkFormat, pFormatProperties: *mut VkFormatProperties2);
pub type PFN_vkGetPhysicalDeviceFormatProperties2KHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, format: VkFormat, pFormatProperties: *mut VkFormatProperties2);
pub type PFN_vkGetPhysicalDeviceImageFormatProperties2 = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pImageFormatInfo: *const VkPhysicalDeviceImageFormatInfo2, pImageFormatProperties: *mut VkImageFormatProperties2) -> VkResult;
pub type PFN_vkGetPhysicalDeviceImageFormatProperties2KHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pImageFormatInfo: *const VkPhysicalDeviceImageFormatInfo2, pImageFormatProperties: *mut VkImageFormatProperties2) -> VkResult;
pub type PFN_vkGetPhysicalDeviceSparseImageFormatProperties2 = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pFormatInfo: *const VkPhysicalDeviceSparseImageFormatInfo2, pPropertyCount: *mut u32, pProperties: *mut VkSparseImageFormatProperties2);
pub type PFN_vkGetPhysicalDeviceSparseImageFormatProperties2KHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pFormatInfo: *const VkPhysicalDeviceSparseImageFormatInfo2, pPropertyCount: *mut u32, pProperties: *mut VkSparseImageFormatProperties2);
pub type PFN_vkGetPhysicalDeviceExternalBufferProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pExternalBufferInfo: *const VkPhysicalDeviceExternalBufferInfo, pExternalBufferProperties: *mut VkExternalBufferProperties);
pub type PFN_vkGetPhysicalDeviceExternalBufferPropertiesKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pExternalBufferInfo: *const VkPhysicalDeviceExternalBufferInfo, pExternalBufferProperties: *mut VkExternalBufferProperties);
pub type PFN_vkGetPhysicalDeviceExternalFenceProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pExternalFenceInfo: *const VkPhysicalDeviceExternalFenceInfo, pExternalFenceProperties: *mut VkExternalFenceProperties);
pub type PFN_vkGetPhysicalDeviceExternalFencePropertiesKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pExternalFenceInfo: *const VkPhysicalDeviceExternalFenceInfo, pExternalFenceProperties: *mut VkExternalFenceProperties);
pub type PFN_vkGetPhysicalDeviceExternalSemaphoreProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pExternalSemaphoreInfo: *const VkPhysicalDeviceExternalSemaphoreInfo, pExternalSemaphoreProperties: *mut VkExternalSemaphoreProperties);
pub type PFN_vkGetPhysicalDeviceExternalSemaphorePropertiesKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pExternalSemaphoreInfo: *const VkPhysicalDeviceExternalSemaphoreInfo, pExternalSemaphoreProperties: *mut VkExternalSemaphoreProperties);
pub type PFN_vkGetDeviceQueue2 = unsafe extern "system" fn(device: VkDevice, pQueueInfo: *const VkDeviceQueueInfo2, pQueue: *mut VkQueue);
pub type PFN_vkTrimCommandPool = unsafe extern "system" fn(device: VkDevice, commandPool: VkCommandPool, flags: VkCommandPoolTrimFlags);
pub type PFN_vkTrimCommandPoolKHR = unsafe extern "system" fn(device: VkDevice, commandPool: VkCommandPool, flags: VkCommandPoolTrimFlags);
pub type PFN_vkGetImageMemoryRequirements2 = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkImageMemoryRequirementsInfo2, pMemoryRequirements: *mut VkMemoryRequirements2);
pub type PFN_vkGetImageMemoryRequirements2KHR = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkImageMemoryRequirementsInfo2, pMemoryRequirements: *mut VkMemoryRequirements2);
pub type PFN_vkGetBufferMemoryRequirements2KHR = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkBufferMemoryRequirementsInfo2, pMemoryRequirements: *mut VkMemoryRequirements2);
pub type PFN_vkBindImageMemory2 = unsafe extern "system" fn(device: VkDevice, bindInfoCount: u32, pBindInfos: *const VkBindImageMemoryInfo) -> VkResult;
pub type PFN_vkBindImageMemory2KHR = unsafe extern "system" fn(device: VkDevice, bindInfoCount: u32, pBindInfos: *const VkBindImageMemoryInfo) -> VkResult;
pub type PFN_vkBindBufferMemory2KHR = unsafe extern "system" fn(device: VkDevice, bindInfoCount: u32, pBindInfos: *const VkBindBufferMemoryInfo) -> VkResult;
pub type PFN_vkGetImageSparseMemoryRequirements = unsafe extern "system" fn(device: VkDevice, image: VkImage, pSparseMemoryRequirementCount: *mut u32, pSparseMemoryRequirements: *mut VkSparseImageMemoryRequirements);
pub type PFN_vkGetImageSparseMemoryRequirements2 = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkImageSparseMemoryRequirementsInfo2, pSparseMemoryRequirementCount: *mut u32, pSparseMemoryRequirements: *mut VkSparseImageMemoryRequirements2);
pub type PFN_vkGetImageSparseMemoryRequirements2KHR = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkImageSparseMemoryRequirementsInfo2, pSparseMemoryRequirementCount: *mut u32, pSparseMemoryRequirements: *mut VkSparseImageMemoryRequirements2);
pub type PFN_vkGetDescriptorSetLayoutSupport = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkDescriptorSetLayoutCreateInfo, pSupport: *mut VkDescriptorSetLayoutSupport);
pub type PFN_vkGetDescriptorSetLayoutSupportKHR = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkDescriptorSetLayoutCreateInfo, pSupport: *mut VkDescriptorSetLayoutSupport);
pub type PFN_vkGetDeviceGroupPeerMemoryFeatures = unsafe extern "system" fn(device: VkDevice, heapIndex: u32, localDeviceIndex: u32, remoteDeviceIndex: u32, pPeerMemoryFeatures: *mut VkPeerMemoryFeatureFlags);
pub type PFN_vkCmdSetDeviceMask = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, deviceMask: u32);
pub type PFN_vkCmdDispatchBase = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, baseGroupX: u32, baseGroupY: u32, baseGroupZ: u32, groupCountX: u32, groupCountY: u32, groupCountZ: u32);
pub type PFN_vkCreateDescriptorUpdateTemplate = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkDescriptorUpdateTemplateCreateInfo, pAllocator: *const VkAllocationCallbacks, pDescriptorUpdateTemplate: *mut VkDescriptorUpdateTemplate) -> VkResult;
pub type PFN_vkCreateDescriptorUpdateTemplateKHR = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkDescriptorUpdateTemplateCreateInfo, pAllocator: *const VkAllocationCallbacks, pDescriptorUpdateTemplate: *mut VkDescriptorUpdateTemplate) -> VkResult;
pub type PFN_vkDestroyDescriptorUpdateTemplate = unsafe extern "system" fn(device: VkDevice, descriptorUpdateTemplate: VkDescriptorUpdateTemplate, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkDestroyDescriptorUpdateTemplateKHR = unsafe extern "system" fn(device: VkDevice, descriptorUpdateTemplate: VkDescriptorUpdateTemplate, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkUpdateDescriptorSetWithTemplate = unsafe extern "system" fn(device: VkDevice, descriptorSet: VkDescriptorSet, descriptorUpdateTemplate: VkDescriptorUpdateTemplate, pData: *const c_void);
pub type PFN_vkUpdateDescriptorSetWithTemplateKHR = unsafe extern "system" fn(device: VkDevice, descriptorSet: VkDescriptorSet, descriptorUpdateTemplate: VkDescriptorUpdateTemplate, pData: *const c_void);
pub type PFN_vkCreateSamplerYcbcrConversion = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkSamplerYcbcrConversionCreateInfo, pAllocator: *const VkAllocationCallbacks, pYcbcrConversion: *mut VkSamplerYcbcrConversion) -> VkResult;
pub type PFN_vkDestroySamplerYcbcrConversion = unsafe extern "system" fn(device: VkDevice, ycbcrConversion: VkSamplerYcbcrConversion, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkCreateRenderPass2 = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkRenderPassCreateInfo2, pAllocator: *const VkAllocationCallbacks, pRenderPass: *mut VkRenderPass) -> VkResult;
pub type PFN_vkCreateRenderPass2KHR = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkRenderPassCreateInfo2, pAllocator: *const VkAllocationCallbacks, pRenderPass: *mut VkRenderPass) -> VkResult;
pub type PFN_vkCmdBeginRenderPass2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pRenderPassBegin: *const VkRenderPassBeginInfo, pSubpassBeginInfo: *const VkSubpassBeginInfo);
pub type PFN_vkCmdBeginRenderPass2KHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pRenderPassBegin: *const VkRenderPassBeginInfo, pSubpassBeginInfo: *const VkSubpassBeginInfo);
pub type PFN_vkCmdNextSubpass2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pSubpassBeginInfo: *const VkSubpassBeginInfo, pSubpassEndInfo: *const VkSubpassEndInfo);
pub type PFN_vkCmdNextSubpass2KHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pSubpassBeginInfo: *const VkSubpassBeginInfo, pSubpassEndInfo: *const VkSubpassEndInfo);
pub type PFN_vkCmdEndRenderPass2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pSubpassEndInfo: *const VkSubpassEndInfo);
pub type PFN_vkCmdEndRenderPass2KHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pSubpassEndInfo: *const VkSubpassEndInfo);
pub type PFN_vkCmdBeginRenderingKHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pRenderingInfo: *const VkRenderingInfo);
pub type PFN_vkCmdEndRenderingKHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer);
pub type PFN_vkCmdBindIndexBuffer2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, size: u64, indexType: VkIndexType);
pub type PFN_vkCmdBindIndexBuffer2KHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, size: u64, indexType: VkIndexType);
pub type PFN_vkGetRenderingAreaGranularity = unsafe extern "system" fn(device: VkDevice, pRenderingAreaInfo: *const VkRenderingAreaInfo, pGranularity: *mut VkExtent2D);
pub type PFN_vkGetRenderingAreaGranularityKHR = unsafe extern "system" fn(device: VkDevice, pRenderingAreaInfo: *const VkRenderingAreaInfo, pGranularity: *mut VkExtent2D);
pub type PFN_vkGetDeviceImageSubresourceLayout = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkDeviceImageSubresourceInfo, pLayout: *mut VkSubresourceLayout2);
pub type PFN_vkGetDeviceImageSubresourceLayoutKHR = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkDeviceImageSubresourceInfo, pLayout: *mut VkSubresourceLayout2);
pub type PFN_vkGetImageSubresourceLayout2 = unsafe extern "system" fn(device: VkDevice, image: VkImage, pSubresource: *const VkImageSubresource2, pLayout: *mut VkSubresourceLayout2);
pub type PFN_vkGetImageSubresourceLayout2KHR = unsafe extern "system" fn(device: VkDevice, image: VkImage, pSubresource: *const VkImageSubresource2, pLayout: *mut VkSubresourceLayout2);
pub type PFN_vkGetImageSubresourceLayout2EXT = unsafe extern "system" fn(device: VkDevice, image: VkImage, pSubresource: *const VkImageSubresource2, pLayout: *mut VkSubresourceLayout2);
pub type PFN_vkGetMemoryFdKHR = unsafe extern "system" fn(device: VkDevice, pGetFdInfo: *const VkMemoryGetFdInfoKHR, pFd: *mut i32) -> VkResult;
pub type PFN_vkGetMemoryFdPropertiesKHR = unsafe extern "system" fn(device: VkDevice, handleType: VkExternalMemoryHandleTypeFlagBits, fd: i32, pMemoryFdProperties: *mut VkMemoryFdPropertiesKHR) -> VkResult;
pub type PFN_vkGetImageDrmFormatModifierPropertiesEXT = unsafe extern "system" fn(device: VkDevice, image: VkImage, pProperties: *mut VkImageDrmFormatModifierPropertiesEXT) -> VkResult;
pub type PFN_vkGetSemaphoreFdKHR = unsafe extern "system" fn(device: VkDevice, pGetFdInfo: *const VkSemaphoreGetFdInfoKHR, pFd: *mut i32) -> VkResult;
pub type PFN_vkImportSemaphoreFdKHR = unsafe extern "system" fn(device: VkDevice, pImportSemaphoreFdInfo: *const VkImportSemaphoreFdInfoKHR) -> VkResult;
pub type PFN_vkGetPhysicalDeviceMemoryProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pMemoryProperties: *mut VkPhysicalDeviceMemoryProperties);
pub type PFN_vkGetPhysicalDeviceMemoryProperties2 = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pMemoryProperties: *mut VkPhysicalDeviceMemoryProperties2);
pub type PFN_vkGetPhysicalDeviceQueueFamilyProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pQueueFamilyPropertyCount: *mut u32, pQueueFamilyProperties: *mut VkQueueFamilyProperties);
pub type PFN_vkGetPhysicalDeviceQueueFamilyProperties2 = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pQueueFamilyPropertyCount: *mut u32, pQueueFamilyProperties: *mut VkQueueFamilyProperties2);
pub type PFN_vkGetPhysicalDeviceFormatProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, format: VkFormat, pFormatProperties: *mut VkFormatProperties);
pub type PFN_vkEnumerateDeviceExtensionProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pLayerName: *const c_char, pPropertyCount: *mut u32, pProperties: *mut VkExtensionProperties) -> VkResult;
pub type PFN_vkCreateDevice = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pCreateInfo: *const VkDeviceCreateInfo, pAllocator: *const VkAllocationCallbacks, pDevice: *mut VkDevice) -> VkResult;
pub type PFN_vkGetDeviceProcAddr = unsafe extern "system" fn(device: VkDevice, pName: *const c_char) -> *const c_void;
pub type PFN_vkDestroyDevice = unsafe extern "system" fn(device: VkDevice, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetDeviceQueue = unsafe extern "system" fn(device: VkDevice, queueFamilyIndex: u32, queueIndex: u32, pQueue: *mut VkQueue);
pub type PFN_vkDeviceWaitIdle = unsafe extern "system" fn(device: VkDevice) -> VkResult;
pub type PFN_vkQueueWaitIdle = unsafe extern "system" fn(queue: VkQueue) -> VkResult;
pub type PFN_vkQueueSubmit = unsafe extern "system" fn(queue: VkQueue, submitCount: u32, pSubmits: *const VkSubmitInfo, fence: VkFence) -> VkResult;
pub type PFN_vkAllocateMemory = unsafe extern "system" fn(device: VkDevice, pAllocateInfo: *const VkMemoryAllocateInfo, pAllocator: *const VkAllocationCallbacks, pMemory: *mut VkDeviceMemory) -> VkResult;
pub type PFN_vkFreeMemory = unsafe extern "system" fn(device: VkDevice, memory: VkDeviceMemory, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkMapMemory = unsafe extern "system" fn(device: VkDevice, memory: VkDeviceMemory, offset: u64, size: u64, flags: VkMemoryMapFlags, ppData: *mut *mut c_void) -> VkResult;
pub type PFN_vkUnmapMemory = unsafe extern "system" fn(device: VkDevice, memory: VkDeviceMemory);
pub type PFN_vkFlushMappedMemoryRanges = unsafe extern "system" fn(device: VkDevice, memoryRangeCount: u32, pMemoryRanges: *const VkMappedMemoryRange) -> VkResult;
pub type PFN_vkInvalidateMappedMemoryRanges = unsafe extern "system" fn(device: VkDevice, memoryRangeCount: u32, pMemoryRanges: *const VkMappedMemoryRange) -> VkResult;
pub type PFN_vkCreateBuffer = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkBufferCreateInfo, pAllocator: *const VkAllocationCallbacks, pBuffer: *mut VkBuffer) -> VkResult;
pub type PFN_vkDestroyBuffer = unsafe extern "system" fn(device: VkDevice, buffer: VkBuffer, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetBufferMemoryRequirements = unsafe extern "system" fn(device: VkDevice, buffer: VkBuffer, pMemoryRequirements: *mut VkMemoryRequirements);
pub type PFN_vkGetBufferMemoryRequirements2 = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkBufferMemoryRequirementsInfo2, pMemoryRequirements: *mut VkMemoryRequirements2);
pub type PFN_vkBindBufferMemory = unsafe extern "system" fn(device: VkDevice, buffer: VkBuffer, memory: VkDeviceMemory, memoryOffset: u64) -> VkResult;
pub type PFN_vkBindBufferMemory2 = unsafe extern "system" fn(device: VkDevice, bindInfoCount: u32, pBindInfos: *const VkBindBufferMemoryInfo) -> VkResult;
pub type PFN_vkGetBufferDeviceAddress = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkBufferDeviceAddressInfo) -> u64;
pub type PFN_vkGetBufferOpaqueCaptureAddress = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkBufferDeviceAddressInfo) -> u64;
pub type PFN_vkGetDeviceMemoryOpaqueCaptureAddress = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkDeviceMemoryOpaqueCaptureAddressInfo) -> u64;
pub type PFN_vkCreateImage = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkImageCreateInfo, pAllocator: *const VkAllocationCallbacks, pImage: *mut VkImage) -> VkResult;
pub type PFN_vkDestroyImage = unsafe extern "system" fn(device: VkDevice, image: VkImage, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetImageMemoryRequirements = unsafe extern "system" fn(device: VkDevice, image: VkImage, pMemoryRequirements: *mut VkMemoryRequirements);
pub type PFN_vkBindImageMemory = unsafe extern "system" fn(device: VkDevice, image: VkImage, memory: VkDeviceMemory, memoryOffset: u64) -> VkResult;
pub type PFN_vkCreateImageView = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkImageViewCreateInfo, pAllocator: *const VkAllocationCallbacks, pView: *mut VkImageView) -> VkResult;
pub type PFN_vkDestroyImageView = unsafe extern "system" fn(device: VkDevice, imageView: VkImageView, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkCreateCommandPool = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkCommandPoolCreateInfo, pAllocator: *const VkAllocationCallbacks, pCommandPool: *mut VkCommandPool) -> VkResult;
pub type PFN_vkDestroyCommandPool = unsafe extern "system" fn(device: VkDevice, commandPool: VkCommandPool, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkResetCommandPool = unsafe extern "system" fn(device: VkDevice, commandPool: VkCommandPool, flags: VkCommandPoolResetFlags) -> VkResult;
pub type PFN_vkAllocateCommandBuffers = unsafe extern "system" fn(device: VkDevice, pAllocateInfo: *const VkCommandBufferAllocateInfo, pCommandBuffers: *mut VkCommandBuffer) -> VkResult;
pub type PFN_vkFreeCommandBuffers = unsafe extern "system" fn(device: VkDevice, commandPool: VkCommandPool, commandBufferCount: u32, pCommandBuffers: *const VkCommandBuffer);
pub type PFN_vkBeginCommandBuffer = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pBeginInfo: *const VkCommandBufferBeginInfo) -> VkResult;
pub type PFN_vkEndCommandBuffer = unsafe extern "system" fn(commandBuffer: VkCommandBuffer) -> VkResult;
pub type PFN_vkResetCommandBuffer = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, flags: VkCommandBufferResetFlags) -> VkResult;
pub type PFN_vkCmdFillBuffer = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, dstBuffer: VkBuffer, dstOffset: u64, size: u64, data: u32);
pub type PFN_vkCmdCopyBuffer = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, srcBuffer: VkBuffer, dstBuffer: VkBuffer, regionCount: u32, pRegions: *const VkBufferCopy);
pub type PFN_vkCmdPipelineBarrier = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, srcStageMask: VkPipelineStageFlags, dstStageMask: VkPipelineStageFlags, dependencyFlags: VkDependencyFlags, memoryBarrierCount: u32, pMemoryBarriers: *const VkMemoryBarrier, bufferMemoryBarrierCount: u32, pBufferMemoryBarriers: *const VkBufferMemoryBarrier, imageMemoryBarrierCount: u32, pImageMemoryBarriers: *const VkImageMemoryBarrier);
pub type PFN_vkCmdBindPipeline = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pipelineBindPoint: VkPipelineBindPoint, pipeline: VkPipeline);
pub type PFN_vkCmdPushConstants = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, layout: VkPipelineLayout, stageFlags: VkShaderStageFlags, offset: u32, size: u32, pValues: *const c_void);
pub type PFN_vkCmdBindDescriptorSets = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pipelineBindPoint: VkPipelineBindPoint, layout: VkPipelineLayout, firstSet: u32, descriptorSetCount: u32, pDescriptorSets: *const VkDescriptorSet, dynamicOffsetCount: u32, pDynamicOffsets: *const u32);
pub type PFN_vkCmdDispatch = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, groupCountX: u32, groupCountY: u32, groupCountZ: u32);
pub type PFN_vkCmdDraw = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, vertexCount: u32, instanceCount: u32, firstVertex: u32, firstInstance: u32);
pub type PFN_vkCmdBeginRendering = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pRenderingInfo: *const VkRenderingInfo);
pub type PFN_vkCmdEndRendering = unsafe extern "system" fn(commandBuffer: VkCommandBuffer);
pub type PFN_vkCmdSetViewport = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, firstViewport: u32, viewportCount: u32, pViewports: *const VkViewport);
pub type PFN_vkCmdSetScissor = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, firstScissor: u32, scissorCount: u32, pScissors: *const VkRect2D);
pub type PFN_vkCreateFence = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkFenceCreateInfo, pAllocator: *const VkAllocationCallbacks, pFence: *mut VkFence) -> VkResult;
pub type PFN_vkDestroyFence = unsafe extern "system" fn(device: VkDevice, fence: VkFence, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkResetFences = unsafe extern "system" fn(device: VkDevice, fenceCount: u32, pFences: *const VkFence) -> VkResult;
pub type PFN_vkGetFenceStatus = unsafe extern "system" fn(device: VkDevice, fence: VkFence) -> VkResult;
pub type PFN_vkWaitForFences = unsafe extern "system" fn(device: VkDevice, fenceCount: u32, pFences: *const VkFence, waitAll: u32, timeout: u64) -> VkResult;
pub type PFN_vkCreateSemaphore = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkSemaphoreCreateInfo, pAllocator: *const VkAllocationCallbacks, pSemaphore: *mut VkSemaphore) -> VkResult;
pub type PFN_vkDestroySemaphore = unsafe extern "system" fn(device: VkDevice, semaphore: VkSemaphore, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetSemaphoreCounterValue = unsafe extern "system" fn(device: VkDevice, semaphore: VkSemaphore, pValue: *mut u64) -> VkResult;
pub type PFN_vkWaitSemaphores = unsafe extern "system" fn(device: VkDevice, pWaitInfo: *const VkSemaphoreWaitInfo, timeout: u64) -> VkResult;
pub type PFN_vkSignalSemaphore = unsafe extern "system" fn(device: VkDevice, pSignalInfo: *const VkSemaphoreSignalInfo) -> VkResult;
pub type PFN_vkCreateShaderModule = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkShaderModuleCreateInfo, pAllocator: *const VkAllocationCallbacks, pShaderModule: *mut VkShaderModule) -> VkResult;
pub type PFN_vkDestroyShaderModule = unsafe extern "system" fn(device: VkDevice, shaderModule: VkShaderModule, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkCreatePipelineLayout = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkPipelineLayoutCreateInfo, pAllocator: *const VkAllocationCallbacks, pPipelineLayout: *mut VkPipelineLayout) -> VkResult;
pub type PFN_vkDestroyPipelineLayout = unsafe extern "system" fn(device: VkDevice, pipelineLayout: VkPipelineLayout, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkCreateComputePipelines = unsafe extern "system" fn(device: VkDevice, pipelineCache: VkPipelineCache, createInfoCount: u32, pCreateInfos: *const VkComputePipelineCreateInfo, pAllocator: *const VkAllocationCallbacks, pPipelines: *mut VkPipeline) -> VkResult;
pub type PFN_vkDestroyPipeline = unsafe extern "system" fn(device: VkDevice, pipeline: VkPipeline, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkCreateDescriptorSetLayout = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkDescriptorSetLayoutCreateInfo, pAllocator: *const VkAllocationCallbacks, pSetLayout: *mut VkDescriptorSetLayout) -> VkResult;
pub type PFN_vkDestroyDescriptorSetLayout = unsafe extern "system" fn(device: VkDevice, descriptorSetLayout: VkDescriptorSetLayout, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetPhysicalDeviceImageFormatProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, format: VkFormat, type_: VkImageType, tiling: VkImageTiling, usage: VkImageUsageFlags, flags: VkImageCreateFlags, pImageFormatProperties: *mut VkImageFormatProperties) -> VkResult;
pub type PFN_vkGetPhysicalDeviceSparseImageFormatProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, format: VkFormat, type_: VkImageType, samples: VkSampleCountFlagBits, usage: VkImageUsageFlags, tiling: VkImageTiling, pPropertyCount: *mut u32, pProperties: *mut VkSparseImageFormatProperties);
pub type PFN_vkGetPhysicalDeviceProperties2KHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pProperties: *mut VkPhysicalDeviceProperties2);
pub type PFN_vkGetPhysicalDeviceFeatures2KHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pFeatures: *mut VkPhysicalDeviceFeatures2);
pub type PFN_vkGetPhysicalDeviceMemoryProperties2KHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pMemoryProperties: *mut VkPhysicalDeviceMemoryProperties2);
pub type PFN_vkGetPhysicalDeviceQueueFamilyProperties2KHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pQueueFamilyPropertyCount: *mut u32, pQueueFamilyProperties: *mut VkQueueFamilyProperties2);
pub type PFN_vkGetSemaphoreCounterValueKHR = unsafe extern "system" fn(device: VkDevice, semaphore: VkSemaphore, pValue: *mut u64) -> VkResult;
pub type PFN_vkWaitSemaphoresKHR = unsafe extern "system" fn(device: VkDevice, pWaitInfo: *const VkSemaphoreWaitInfo, timeout: u64) -> VkResult;
pub type PFN_vkSignalSemaphoreKHR = unsafe extern "system" fn(device: VkDevice, pSignalInfo: *const VkSemaphoreSignalInfo) -> VkResult;
pub type PFN_vkCreateDescriptorPool = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkDescriptorPoolCreateInfo, pAllocator: *const VkAllocationCallbacks, pDescriptorPool: *mut VkDescriptorPool) -> VkResult;
pub type PFN_vkDestroyDescriptorPool = unsafe extern "system" fn(device: VkDevice, descriptorPool: VkDescriptorPool, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkResetDescriptorPool = unsafe extern "system" fn(device: VkDevice, descriptorPool: VkDescriptorPool, flags: VkDescriptorPoolResetFlags) -> VkResult;
pub type PFN_vkAllocateDescriptorSets = unsafe extern "system" fn(device: VkDevice, pAllocateInfo: *const VkDescriptorSetAllocateInfo, pDescriptorSets: *mut VkDescriptorSet) -> VkResult;
pub type PFN_vkFreeDescriptorSets = unsafe extern "system" fn(device: VkDevice, descriptorPool: VkDescriptorPool, descriptorSetCount: u32, pDescriptorSets: *const VkDescriptorSet) -> VkResult;
pub type PFN_vkUpdateDescriptorSets = unsafe extern "system" fn(device: VkDevice, descriptorWriteCount: u32, pDescriptorWrites: *const VkWriteDescriptorSet, descriptorCopyCount: u32, pDescriptorCopies: *const VkCopyDescriptorSet);
pub type PFN_vkCreateSampler = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkSamplerCreateInfo, pAllocator: *const VkAllocationCallbacks, pSampler: *mut VkSampler) -> VkResult;
pub type PFN_vkDestroySampler = unsafe extern "system" fn(device: VkDevice, sampler: VkSampler, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkCreateBufferView = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkBufferViewCreateInfo, pAllocator: *const VkAllocationCallbacks, pView: *mut VkBufferView) -> VkResult;
pub type PFN_vkDestroyBufferView = unsafe extern "system" fn(device: VkDevice, bufferView: VkBufferView, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkCreateEvent = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkEventCreateInfo, pAllocator: *const VkAllocationCallbacks, pEvent: *mut VkEvent) -> VkResult;
pub type PFN_vkDestroyEvent = unsafe extern "system" fn(device: VkDevice, event: VkEvent, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetEventStatus = unsafe extern "system" fn(device: VkDevice, event: VkEvent) -> VkResult;
pub type PFN_vkSetEvent = unsafe extern "system" fn(device: VkDevice, event: VkEvent) -> VkResult;
pub type PFN_vkResetEvent = unsafe extern "system" fn(device: VkDevice, event: VkEvent) -> VkResult;
pub type PFN_vkCmdSetEvent = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, event: VkEvent, stageMask: VkPipelineStageFlags);
pub type PFN_vkCmdResetEvent = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, event: VkEvent, stageMask: VkPipelineStageFlags);
pub type PFN_vkCmdWaitEvents = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, eventCount: u32, pEvents: *const VkEvent, srcStageMask: VkPipelineStageFlags, dstStageMask: VkPipelineStageFlags, memoryBarrierCount: u32, pMemoryBarriers: *const VkMemoryBarrier, bufferMemoryBarrierCount: u32, pBufferMemoryBarriers: *const VkBufferMemoryBarrier, imageMemoryBarrierCount: u32, pImageMemoryBarriers: *const VkImageMemoryBarrier);
pub type PFN_vkCreatePipelineCache = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkPipelineCacheCreateInfo, pAllocator: *const VkAllocationCallbacks, pPipelineCache: *mut VkPipelineCache) -> VkResult;
pub type PFN_vkDestroyPipelineCache = unsafe extern "system" fn(device: VkDevice, pipelineCache: VkPipelineCache, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetPipelineCacheData = unsafe extern "system" fn(device: VkDevice, pipelineCache: VkPipelineCache, pDataSize: *mut usize, pData: *mut c_void) -> VkResult;
pub type PFN_vkMergePipelineCaches = unsafe extern "system" fn(device: VkDevice, dstCache: VkPipelineCache, srcCacheCount: u32, pSrcCaches: *const VkPipelineCache) -> VkResult;
pub type PFN_vkCmdBindVertexBuffers = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, firstBinding: u32, bindingCount: u32, pBuffers: *const VkBuffer, pOffsets: *const u64);
pub type PFN_vkCmdBindIndexBuffer = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, indexType: VkIndexType);
pub type PFN_vkCmdDrawIndexed = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, indexCount: u32, instanceCount: u32, firstIndex: u32, vertexOffset: i32, firstInstance: u32);
pub type PFN_vkCmdDrawIndirect = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, drawCount: u32, stride: u32);
pub type PFN_vkCmdDrawIndexedIndirect = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, drawCount: u32, stride: u32);
pub type PFN_vkCmdDrawIndirectCount = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, countBuffer: VkBuffer, countBufferOffset: u64, maxDrawCount: u32, stride: u32);
pub type PFN_vkCmdDrawIndexedIndirectCount = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, countBuffer: VkBuffer, countBufferOffset: u64, maxDrawCount: u32, stride: u32);
pub type PFN_vkCmdSetLineWidth = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, lineWidth: f32);
pub type PFN_vkCmdSetDepthBias = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, depthBiasConstantFactor: f32, depthBiasClamp: f32, depthBiasSlopeFactor: f32);
pub type PFN_vkCmdSetBlendConstants = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, blendConstants: *const [f32; 4]);
pub type PFN_vkCmdSetDepthBounds = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, minDepthBounds: f32, maxDepthBounds: f32);
pub type PFN_vkCmdSetStencilCompareMask = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, faceMask: VkStencilFaceFlags, compareMask: u32);
pub type PFN_vkCmdSetStencilWriteMask = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, faceMask: VkStencilFaceFlags, writeMask: u32);
pub type PFN_vkCmdSetStencilReference = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, faceMask: VkStencilFaceFlags, reference: u32);
pub type PFN_vkCreateRenderPass = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkRenderPassCreateInfo, pAllocator: *const VkAllocationCallbacks, pRenderPass: *mut VkRenderPass) -> VkResult;
pub type PFN_vkDestroyRenderPass = unsafe extern "system" fn(device: VkDevice, renderPass: VkRenderPass, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetRenderAreaGranularity = unsafe extern "system" fn(device: VkDevice, renderPass: VkRenderPass, pGranularity: *mut VkExtent2D);
pub type PFN_vkCreateFramebuffer = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkFramebufferCreateInfo, pAllocator: *const VkAllocationCallbacks, pFramebuffer: *mut VkFramebuffer) -> VkResult;
pub type PFN_vkDestroyFramebuffer = unsafe extern "system" fn(device: VkDevice, framebuffer: VkFramebuffer, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkCmdBeginRenderPass = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pRenderPassBegin: *const VkRenderPassBeginInfo, contents: VkSubpassContents);
pub type PFN_vkCmdNextSubpass = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, contents: VkSubpassContents);
pub type PFN_vkCmdEndRenderPass = unsafe extern "system" fn(commandBuffer: VkCommandBuffer);
pub type PFN_vkGetImageSubresourceLayout = unsafe extern "system" fn(device: VkDevice, image: VkImage, pSubresource: *const VkImageSubresource, pLayout: *mut VkSubresourceLayout);
pub type PFN_vkCreateGraphicsPipelines = unsafe extern "system" fn(device: VkDevice, pipelineCache: VkPipelineCache, createInfoCount: u32, pCreateInfos: *const VkGraphicsPipelineCreateInfo, pAllocator: *const VkAllocationCallbacks, pPipelines: *mut VkPipeline) -> VkResult;
pub type PFN_vkCmdCopyImageToBuffer = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, srcImage: VkImage, srcImageLayout: VkImageLayout, dstBuffer: VkBuffer, regionCount: u32, pRegions: *const VkBufferImageCopy);
pub type PFN_vkCmdCopyBufferToImage = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, srcBuffer: VkBuffer, dstImage: VkImage, dstImageLayout: VkImageLayout, regionCount: u32, pRegions: *const VkBufferImageCopy);
pub type PFN_vkCmdClearAttachments = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, attachmentCount: u32, pAttachments: *const VkClearAttachment, rectCount: u32, pRects: *const VkClearRect);
pub type PFN_vkCmdClearColorImage = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, image: VkImage, imageLayout: VkImageLayout, pColor: *const VkClearColorValue, rangeCount: u32, pRanges: *const VkImageSubresourceRange);
pub type PFN_vkCmdClearDepthStencilImage = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, image: VkImage, imageLayout: VkImageLayout, pDepthStencil: *const VkClearDepthStencilValue, rangeCount: u32, pRanges: *const VkImageSubresourceRange);
pub type PFN_vkCmdSetCullMode = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, cullMode: VkCullModeFlags);
pub type PFN_vkCmdSetFrontFace = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, frontFace: VkFrontFace);
pub type PFN_vkCmdSetPrimitiveTopology = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, primitiveTopology: VkPrimitiveTopology);
pub type PFN_vkCmdSetViewportWithCount = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, viewportCount: u32, pViewports: *const VkViewport);
pub type PFN_vkCmdSetScissorWithCount = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, scissorCount: u32, pScissors: *const VkRect2D);
pub type PFN_vkCmdBindVertexBuffers2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, firstBinding: u32, bindingCount: u32, pBuffers: *const VkBuffer, pOffsets: *const u64, pSizes: *const u64, pStrides: *const u64);
pub type PFN_vkCmdSetDepthTestEnable = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, depthTestEnable: u32);
pub type PFN_vkCmdSetDepthWriteEnable = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, depthWriteEnable: u32);
pub type PFN_vkCmdSetDepthCompareOp = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, depthCompareOp: VkCompareOp);
pub type PFN_vkCmdSetDepthBoundsTestEnable = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, depthBoundsTestEnable: u32);
pub type PFN_vkCmdSetStencilTestEnable = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, stencilTestEnable: u32);
pub type PFN_vkCmdSetStencilOp = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, faceMask: VkStencilFaceFlags, failOp: VkStencilOp, passOp: VkStencilOp, depthFailOp: VkStencilOp, compareOp: VkCompareOp);
pub type PFN_vkCmdSetCullModeEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, cullMode: VkCullModeFlags);
pub type PFN_vkCmdSetFrontFaceEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, frontFace: VkFrontFace);
pub type PFN_vkCmdSetPrimitiveTopologyEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, primitiveTopology: VkPrimitiveTopology);
pub type PFN_vkCmdSetViewportWithCountEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, viewportCount: u32, pViewports: *const VkViewport);
pub type PFN_vkCmdSetLineStippleEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, lineStippleFactor: u32, lineStipplePattern: u16);
pub type PFN_vkCmdBindTransformFeedbackBuffersEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, firstBinding: u32, bindingCount: u32, pBuffers: *const VkBuffer, pOffsets: *const u64, pSizes: *const u64);
pub type PFN_vkCmdBeginTransformFeedbackEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, firstCounterBuffer: u32, counterBufferCount: u32, pCounterBuffers: *const VkBuffer, pCounterBufferOffsets: *const u64);
pub type PFN_vkCmdEndTransformFeedbackEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, firstCounterBuffer: u32, counterBufferCount: u32, pCounterBuffers: *const VkBuffer, pCounterBufferOffsets: *const u64);
pub type PFN_vkCmdBeginQueryIndexedEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, query: u32, flags: VkQueryControlFlags, index: u32);
pub type PFN_vkCmdEndQueryIndexedEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, query: u32, index: u32);
pub type PFN_vkCmdDrawIndirectByteCountEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, instanceCount: u32, firstInstance: u32, counterBuffer: VkBuffer, counterBufferOffset: u64, counterOffset: u32, vertexStride: u32);
pub type PFN_vkCmdSetScissorWithCountEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, scissorCount: u32, pScissors: *const VkRect2D);
pub type PFN_vkCmdBindVertexBuffers2EXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, firstBinding: u32, bindingCount: u32, pBuffers: *const VkBuffer, pOffsets: *const u64, pSizes: *const u64, pStrides: *const u64);
pub type PFN_vkCmdSetDepthTestEnableEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, depthTestEnable: u32);
pub type PFN_vkCmdSetDepthWriteEnableEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, depthWriteEnable: u32);
pub type PFN_vkCmdSetDepthCompareOpEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, depthCompareOp: VkCompareOp);
pub type PFN_vkCmdSetDepthBoundsTestEnableEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, depthBoundsTestEnable: u32);
pub type PFN_vkCmdSetStencilTestEnableEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, stencilTestEnable: u32);
pub type PFN_vkCmdSetStencilOpEXT = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, faceMask: VkStencilFaceFlags, failOp: VkStencilOp, passOp: VkStencilOp, depthFailOp: VkStencilOp, compareOp: VkCompareOp);
pub type PFN_vkGetDeviceMemoryCommitment = unsafe extern "system" fn(device: VkDevice, memory: VkDeviceMemory, pCommittedMemoryInBytes: *mut u64);
pub type PFN_vkQueueBindSparse = unsafe extern "system" fn(queue: VkQueue, bindInfoCount: u32, pBindInfo: *const VkBindSparseInfo, fence: VkFence) -> VkResult;
pub type PFN_vkCreateQueryPool = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkQueryPoolCreateInfo, pAllocator: *const VkAllocationCallbacks, pQueryPool: *mut VkQueryPool) -> VkResult;
pub type PFN_vkDestroyQueryPool = unsafe extern "system" fn(device: VkDevice, queryPool: VkQueryPool, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkResetQueryPool = unsafe extern "system" fn(device: VkDevice, queryPool: VkQueryPool, firstQuery: u32, queryCount: u32);
pub type PFN_vkGetQueryPoolResults = unsafe extern "system" fn(device: VkDevice, queryPool: VkQueryPool, firstQuery: u32, queryCount: u32, dataSize: usize, pData: *mut c_void, stride: u64, flags: VkQueryResultFlags) -> VkResult;
pub type PFN_vkCmdCopyImage = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, srcImage: VkImage, srcImageLayout: VkImageLayout, dstImage: VkImage, dstImageLayout: VkImageLayout, regionCount: u32, pRegions: *const VkImageCopy);
pub type PFN_vkCmdBlitImage = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, srcImage: VkImage, srcImageLayout: VkImageLayout, dstImage: VkImage, dstImageLayout: VkImageLayout, regionCount: u32, pRegions: *const VkImageBlit, filter: VkFilter);
pub type PFN_vkCmdResolveImage = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, srcImage: VkImage, srcImageLayout: VkImageLayout, dstImage: VkImage, dstImageLayout: VkImageLayout, regionCount: u32, pRegions: *const VkImageResolve);
pub type PFN_vkCmdUpdateBuffer = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, dstBuffer: VkBuffer, dstOffset: u64, dataSize: u64, pData: *const c_void);
pub type PFN_vkCmdBeginQuery = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, query: u32, flags: VkQueryControlFlags);
pub type PFN_vkCmdEndQuery = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, query: u32);
pub type PFN_vkCmdResetQueryPool = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, firstQuery: u32, queryCount: u32);
pub type PFN_vkCmdWriteTimestamp = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pipelineStage: VkPipelineStageFlagBits, queryPool: VkQueryPool, query: u32);
pub type PFN_vkCmdCopyQueryPoolResults = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, firstQuery: u32, queryCount: u32, dstBuffer: VkBuffer, dstOffset: u64, stride: u64, flags: VkQueryResultFlags);
pub type PFN_vkCmdExecuteCommands = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, commandBufferCount: u32, pCommandBuffers: *const VkCommandBuffer);
pub type PFN_vkCmdDispatchIndirect = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64);
pub type PFN_vkCreateWaylandSurfaceKHR = unsafe extern "system" fn(instance: VkInstance, pCreateInfo: *const VkWaylandSurfaceCreateInfoKHR, pAllocator: *const VkAllocationCallbacks, pSurface: *mut VkSurfaceKHR) -> VkResult;
pub type PFN_vkGetPhysicalDeviceWaylandPresentationSupportKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, queueFamilyIndex: u32, display: *mut c_void) -> u32;
pub type PFN_vkDestroySurfaceKHR = unsafe extern "system" fn(instance: VkInstance, surface: VkSurfaceKHR, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetPhysicalDeviceSurfaceSupportKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, queueFamilyIndex: u32, surface: VkSurfaceKHR, pSupported: *mut u32) -> VkResult;
pub type PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, surface: VkSurfaceKHR, pSurfaceCapabilities: *mut VkSurfaceCapabilitiesKHR) -> VkResult;
pub type PFN_vkGetPhysicalDeviceSurfaceFormatsKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, surface: VkSurfaceKHR, pSurfaceFormatCount: *mut u32, pSurfaceFormats: *mut VkSurfaceFormatKHR) -> VkResult;
pub type PFN_vkGetPhysicalDeviceSurfacePresentModesKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, surface: VkSurfaceKHR, pPresentModeCount: *mut u32, pPresentModes: *mut VkPresentModeKHR) -> VkResult;
pub type PFN_vkCreateSwapchainKHR = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkSwapchainCreateInfoKHR, pAllocator: *const VkAllocationCallbacks, pSwapchain: *mut VkSwapchainKHR) -> VkResult;
pub type PFN_vkDestroySwapchainKHR = unsafe extern "system" fn(device: VkDevice, swapchain: VkSwapchainKHR, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetSwapchainImagesKHR = unsafe extern "system" fn(device: VkDevice, swapchain: VkSwapchainKHR, pSwapchainImageCount: *mut u32, pSwapchainImages: *mut VkImage) -> VkResult;
pub type PFN_vkAcquireNextImageKHR = unsafe extern "system" fn(device: VkDevice, swapchain: VkSwapchainKHR, timeout: u64, semaphore: VkSemaphore, fence: VkFence, pImageIndex: *mut u32) -> VkResult;
pub type PFN_vkQueuePresentKHR = unsafe extern "system" fn(queue: VkQueue, pPresentInfo: *const VkPresentInfoKHR) -> VkResult;
pub type PFN_vkGetDeviceGroupPresentCapabilitiesKHR = unsafe extern "system" fn(device: VkDevice, pDeviceGroupPresentCapabilities: *mut VkDeviceGroupPresentCapabilitiesKHR) -> VkResult;
pub type PFN_vkGetDeviceGroupSurfacePresentModesKHR = unsafe extern "system" fn(device: VkDevice, surface: VkSurfaceKHR, pModes: *mut VkDeviceGroupPresentModeFlagsKHR) -> VkResult;
pub type PFN_vkGetPhysicalDevicePresentRectanglesKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, surface: VkSurfaceKHR, pRectCount: *mut u32, pRects: *mut VkRect2D) -> VkResult;
pub type PFN_vkAcquireNextImage2KHR = unsafe extern "system" fn(device: VkDevice, pAcquireInfo: *const VkAcquireNextImageInfoKHR, pImageIndex: *mut u32) -> VkResult;
pub type PFN_vkGetPhysicalDeviceToolProperties = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pToolCount: *mut u32, pToolProperties: *mut VkPhysicalDeviceToolProperties) -> VkResult;
pub type PFN_vkGetPhysicalDeviceCooperativeMatrixPropertiesKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pPropertyCount: *mut u32, pProperties: *mut VkCooperativeMatrixPropertiesKHR) -> VkResult;
pub type PFN_vkCreatePrivateDataSlot = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkPrivateDataSlotCreateInfo, pAllocator: *const VkAllocationCallbacks, pPrivateDataSlot: *mut VkPrivateDataSlot) -> VkResult;
pub type PFN_vkDestroyPrivateDataSlot = unsafe extern "system" fn(device: VkDevice, privateDataSlot: VkPrivateDataSlot, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkSetPrivateData = unsafe extern "system" fn(device: VkDevice, objectType: VkObjectType, objectHandle: u64, privateDataSlot: VkPrivateDataSlot, data: u64) -> VkResult;
pub type PFN_vkGetPrivateData = unsafe extern "system" fn(device: VkDevice, objectType: VkObjectType, objectHandle: u64, privateDataSlot: VkPrivateDataSlot, pData: *mut u64);
pub type PFN_vkCreatePrivateDataSlotEXT = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkPrivateDataSlotCreateInfo, pAllocator: *const VkAllocationCallbacks, pPrivateDataSlot: *mut VkPrivateDataSlot) -> VkResult;
pub type PFN_vkDestroyPrivateDataSlotEXT = unsafe extern "system" fn(device: VkDevice, privateDataSlot: VkPrivateDataSlot, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkSetPrivateDataEXT = unsafe extern "system" fn(device: VkDevice, objectType: VkObjectType, objectHandle: u64, privateDataSlot: VkPrivateDataSlot, data: u64) -> VkResult;
pub type PFN_vkGetPrivateDataEXT = unsafe extern "system" fn(device: VkDevice, objectType: VkObjectType, objectHandle: u64, privateDataSlot: VkPrivateDataSlot, pData: *mut u64);
pub type PFN_vkCmdPipelineBarrier2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pDependencyInfo: *const VkDependencyInfo);
pub type PFN_vkCmdWriteTimestamp2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, stage: VkPipelineStageFlags2, queryPool: VkQueryPool, query: u32);
pub type PFN_vkQueueSubmit2 = unsafe extern "system" fn(queue: VkQueue, submitCount: u32, pSubmits: *const VkSubmitInfo2, fence: VkFence) -> VkResult;
pub type PFN_vkCmdSetEvent2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, event: VkEvent, pDependencyInfo: *const VkDependencyInfo);
pub type PFN_vkCmdResetEvent2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, event: VkEvent, stageMask: VkPipelineStageFlags2);
pub type PFN_vkCmdWaitEvents2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, eventCount: u32, pEvents: *const VkEvent, pDependencyInfos: *const VkDependencyInfo);
pub type PFN_vkCmdPipelineBarrier2KHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pDependencyInfo: *const VkDependencyInfo);
pub type PFN_vkCmdWriteTimestamp2KHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, stage: VkPipelineStageFlags2, queryPool: VkQueryPool, query: u32);
pub type PFN_vkQueueSubmit2KHR = unsafe extern "system" fn(queue: VkQueue, submitCount: u32, pSubmits: *const VkSubmitInfo2, fence: VkFence) -> VkResult;
pub type PFN_vkCmdSetEvent2KHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, event: VkEvent, pDependencyInfo: *const VkDependencyInfo);
pub type PFN_vkCmdResetEvent2KHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, event: VkEvent, stageMask: VkPipelineStageFlags2);
pub type PFN_vkCmdWaitEvents2KHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, eventCount: u32, pEvents: *const VkEvent, pDependencyInfos: *const VkDependencyInfo);
pub type PFN_vkCmdCopyBuffer2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pCopyBufferInfo: *const VkCopyBufferInfo2);
pub type PFN_vkCmdCopyImage2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pCopyImageInfo: *const VkCopyImageInfo2);
pub type PFN_vkCmdCopyBufferToImage2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pCopyBufferToImageInfo: *const VkCopyBufferToImageInfo2);
pub type PFN_vkCmdCopyImageToBuffer2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pCopyImageToBufferInfo: *const VkCopyImageToBufferInfo2);
pub type PFN_vkCmdBlitImage2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pBlitImageInfo: *const VkBlitImageInfo2);
pub type PFN_vkCmdResolveImage2 = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pResolveImageInfo: *const VkResolveImageInfo2);
pub type PFN_vkGetDeviceBufferMemoryRequirements = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkDeviceBufferMemoryRequirements, pMemoryRequirements: *mut VkMemoryRequirements2);
pub type PFN_vkGetDeviceImageMemoryRequirements = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkDeviceImageMemoryRequirements, pMemoryRequirements: *mut VkMemoryRequirements2);
pub type PFN_vkGetDeviceImageSparseMemoryRequirements = unsafe extern "system" fn(device: VkDevice, pInfo: *const VkDeviceImageMemoryRequirements, pSparseMemoryRequirementCount: *mut u32, pSparseMemoryRequirements: *mut VkSparseImageMemoryRequirements2);
pub type PFN_vkCmdSetRasterizerDiscardEnable = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, rasterizerDiscardEnable: u32);
pub type PFN_vkCmdSetDepthBiasEnable = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, depthBiasEnable: u32);
pub type PFN_vkCmdSetPrimitiveRestartEnable = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, primitiveRestartEnable: u32);
pub type PFN_vkGetPhysicalDeviceVideoCapabilitiesKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pVideoProfile: *const VkVideoProfileInfoKHR, pCapabilities: *mut VkVideoCapabilitiesKHR) -> VkResult;
pub type PFN_vkGetPhysicalDeviceVideoFormatPropertiesKHR = unsafe extern "system" fn(physicalDevice: VkPhysicalDevice, pVideoFormatInfo: *const VkPhysicalDeviceVideoFormatInfoKHR, pVideoFormatPropertyCount: *mut u32, pVideoFormatProperties: *mut VkVideoFormatPropertiesKHR) -> VkResult;
pub type PFN_vkCreateVideoSessionKHR = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkVideoSessionCreateInfoKHR, pAllocator: *const VkAllocationCallbacks, pVideoSession: *mut VkVideoSessionKHR) -> VkResult;
pub type PFN_vkDestroyVideoSessionKHR = unsafe extern "system" fn(device: VkDevice, videoSession: VkVideoSessionKHR, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkGetVideoSessionMemoryRequirementsKHR = unsafe extern "system" fn(device: VkDevice, videoSession: VkVideoSessionKHR, pMemoryRequirementsCount: *mut u32, pMemoryRequirements: *mut VkVideoSessionMemoryRequirementsKHR) -> VkResult;
pub type PFN_vkBindVideoSessionMemoryKHR = unsafe extern "system" fn(device: VkDevice, videoSession: VkVideoSessionKHR, bindSessionMemoryInfoCount: u32, pBindSessionMemoryInfos: *const VkBindVideoSessionMemoryInfoKHR) -> VkResult;
pub type PFN_vkCreateVideoSessionParametersKHR = unsafe extern "system" fn(device: VkDevice, pCreateInfo: *const VkVideoSessionParametersCreateInfoKHR, pAllocator: *const VkAllocationCallbacks, pVideoSessionParameters: *mut VkVideoSessionParametersKHR) -> VkResult;
pub type PFN_vkUpdateVideoSessionParametersKHR = unsafe extern "system" fn(device: VkDevice, videoSessionParameters: VkVideoSessionParametersKHR, pUpdateInfo: *const VkVideoSessionParametersUpdateInfoKHR) -> VkResult;
pub type PFN_vkDestroyVideoSessionParametersKHR = unsafe extern "system" fn(device: VkDevice, videoSessionParameters: VkVideoSessionParametersKHR, pAllocator: *const VkAllocationCallbacks);
pub type PFN_vkCmdBeginVideoCodingKHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pBeginInfo: *const VkVideoBeginCodingInfoKHR);
pub type PFN_vkCmdEndVideoCodingKHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pEndCodingInfo: *const VkVideoEndCodingInfoKHR);
pub type PFN_vkCmdControlVideoCodingKHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pCodingControlInfo: *const VkVideoCodingControlInfoKHR);
pub type PFN_vkCmdDecodeVideoKHR = unsafe extern "system" fn(commandBuffer: VkCommandBuffer, pDecodeInfo: *const VkVideoDecodeInfoKHR);

/// The commands a version or extension (`by`) brings, needed once
/// `depends` holds as well (vk.xml's expression: `,` is or, `+` is and;
/// empty when unconditional). Device commands are those whose first
/// parameter is a device, queue or command buffer.
pub struct Require {
    pub by: &'static str,
    pub depends: &'static str,
    pub instance: &'static [&'static str],
    pub device: &'static [&'static str],
}

pub const REQUIRES: &[Require] = &[
    Require { by: "VK_VERSION_1_0", depends: "", instance: &["vkCreateInstance", "vkDestroyInstance", "vkEnumeratePhysicalDevices", "vkGetPhysicalDeviceFeatures", "vkGetPhysicalDeviceFormatProperties", "vkGetPhysicalDeviceImageFormatProperties", "vkGetPhysicalDeviceProperties", "vkGetPhysicalDeviceQueueFamilyProperties", "vkGetPhysicalDeviceMemoryProperties", "vkGetInstanceProcAddr"], device: &["vkGetDeviceProcAddr"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &["vkCreateDevice"], device: &["vkDestroyDevice"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &["vkEnumerateInstanceExtensionProperties", "vkEnumerateDeviceExtensionProperties"], device: &[] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &["vkEnumerateInstanceLayerProperties", "vkEnumerateDeviceLayerProperties"], device: &[] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkGetDeviceQueue", "vkQueueSubmit", "vkQueueWaitIdle", "vkDeviceWaitIdle"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkAllocateMemory", "vkFreeMemory", "vkMapMemory", "vkUnmapMemory", "vkFlushMappedMemoryRanges", "vkInvalidateMappedMemoryRanges", "vkGetDeviceMemoryCommitment"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkBindBufferMemory", "vkBindImageMemory", "vkGetBufferMemoryRequirements", "vkGetImageMemoryRequirements"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &["vkGetPhysicalDeviceSparseImageFormatProperties"], device: &["vkGetImageSparseMemoryRequirements", "vkQueueBindSparse"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateFence", "vkDestroyFence", "vkResetFences", "vkGetFenceStatus", "vkWaitForFences"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateSemaphore", "vkDestroySemaphore"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateQueryPool", "vkDestroyQueryPool", "vkGetQueryPoolResults"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateBuffer", "vkDestroyBuffer"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateImage", "vkDestroyImage", "vkGetImageSubresourceLayout"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateImageView", "vkDestroyImageView"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateCommandPool", "vkDestroyCommandPool", "vkResetCommandPool"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkAllocateCommandBuffers", "vkFreeCommandBuffers", "vkBeginCommandBuffer", "vkEndCommandBuffer", "vkResetCommandBuffer"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCmdCopyBuffer", "vkCmdCopyImage", "vkCmdCopyBufferToImage", "vkCmdCopyImageToBuffer", "vkCmdUpdateBuffer", "vkCmdFillBuffer", "vkCmdPipelineBarrier", "vkCmdBeginQuery", "vkCmdEndQuery", "vkCmdResetQueryPool", "vkCmdWriteTimestamp", "vkCmdCopyQueryPoolResults", "vkCmdExecuteCommands"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateEvent", "vkDestroyEvent", "vkGetEventStatus", "vkSetEvent", "vkResetEvent"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateBufferView", "vkDestroyBufferView"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateShaderModule", "vkDestroyShaderModule"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreatePipelineCache", "vkDestroyPipelineCache", "vkGetPipelineCacheData", "vkMergePipelineCaches"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateComputePipelines", "vkDestroyPipeline"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreatePipelineLayout", "vkDestroyPipelineLayout"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateSampler", "vkDestroySampler"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateDescriptorSetLayout", "vkDestroyDescriptorSetLayout", "vkCreateDescriptorPool", "vkDestroyDescriptorPool", "vkResetDescriptorPool", "vkAllocateDescriptorSets", "vkFreeDescriptorSets", "vkUpdateDescriptorSets"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCmdBindPipeline", "vkCmdBindDescriptorSets", "vkCmdClearColorImage", "vkCmdDispatch", "vkCmdDispatchIndirect", "vkCmdSetEvent", "vkCmdResetEvent", "vkCmdWaitEvents", "vkCmdPushConstants"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateGraphicsPipelines"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCreateFramebuffer", "vkDestroyFramebuffer", "vkCreateRenderPass", "vkDestroyRenderPass", "vkGetRenderAreaGranularity"] },
    Require { by: "VK_VERSION_1_0", depends: "", instance: &[], device: &["vkCmdSetViewport", "vkCmdSetScissor", "vkCmdSetLineWidth", "vkCmdSetDepthBias", "vkCmdSetBlendConstants", "vkCmdSetDepthBounds", "vkCmdSetStencilCompareMask", "vkCmdSetStencilWriteMask", "vkCmdSetStencilReference", "vkCmdBindIndexBuffer", "vkCmdBindVertexBuffers", "vkCmdDraw", "vkCmdDrawIndexed", "vkCmdDrawIndirect", "vkCmdDrawIndexedIndirect", "vkCmdBlitImage", "vkCmdClearDepthStencilImage", "vkCmdClearAttachments", "vkCmdResolveImage", "vkCmdBeginRenderPass", "vkCmdNextSubpass", "vkCmdEndRenderPass"] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &["vkEnumerateInstanceVersion"], device: &[] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &[], device: &["vkBindBufferMemory2", "vkBindImageMemory2"] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &[], device: &["vkGetDeviceGroupPeerMemoryFeatures", "vkCmdSetDeviceMask"] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &["vkEnumeratePhysicalDeviceGroups"], device: &[] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &[], device: &["vkGetImageMemoryRequirements2", "vkGetBufferMemoryRequirements2", "vkGetImageSparseMemoryRequirements2"] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &["vkGetPhysicalDeviceFeatures2", "vkGetPhysicalDeviceProperties2", "vkGetPhysicalDeviceFormatProperties2", "vkGetPhysicalDeviceImageFormatProperties2", "vkGetPhysicalDeviceQueueFamilyProperties2", "vkGetPhysicalDeviceMemoryProperties2", "vkGetPhysicalDeviceSparseImageFormatProperties2"], device: &[] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &[], device: &["vkTrimCommandPool"] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &[], device: &["vkGetDeviceQueue2"] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &["vkGetPhysicalDeviceExternalBufferProperties"], device: &[] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &["vkGetPhysicalDeviceExternalFenceProperties"], device: &[] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &["vkGetPhysicalDeviceExternalSemaphoreProperties"], device: &[] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &[], device: &["vkCmdDispatchBase"] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &[], device: &["vkCreateDescriptorUpdateTemplate", "vkDestroyDescriptorUpdateTemplate", "vkUpdateDescriptorSetWithTemplate"] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &[], device: &["vkGetDescriptorSetLayoutSupport"] },
    Require { by: "VK_VERSION_1_1", depends: "", instance: &[], device: &["vkCreateSamplerYcbcrConversion", "vkDestroySamplerYcbcrConversion"] },
    Require { by: "VK_VERSION_1_2", depends: "", instance: &[], device: &["vkResetQueryPool"] },
    Require { by: "VK_VERSION_1_2", depends: "", instance: &[], device: &["vkGetSemaphoreCounterValue", "vkWaitSemaphores", "vkSignalSemaphore"] },
    Require { by: "VK_VERSION_1_2", depends: "", instance: &[], device: &["vkGetBufferDeviceAddress", "vkGetBufferOpaqueCaptureAddress", "vkGetDeviceMemoryOpaqueCaptureAddress"] },
    Require { by: "VK_VERSION_1_2", depends: "", instance: &[], device: &["vkCmdDrawIndirectCount", "vkCmdDrawIndexedIndirectCount"] },
    Require { by: "VK_VERSION_1_2", depends: "", instance: &[], device: &["vkCreateRenderPass2", "vkCmdBeginRenderPass2", "vkCmdNextSubpass2", "vkCmdEndRenderPass2"] },
    Require { by: "VK_VERSION_1_3", depends: "", instance: &["vkGetPhysicalDeviceToolProperties"], device: &[] },
    Require { by: "VK_VERSION_1_3", depends: "", instance: &[], device: &["vkCreatePrivateDataSlot", "vkDestroyPrivateDataSlot", "vkSetPrivateData", "vkGetPrivateData"] },
    Require { by: "VK_VERSION_1_3", depends: "", instance: &[], device: &["vkCmdPipelineBarrier2", "vkCmdWriteTimestamp2", "vkQueueSubmit2"] },
    Require { by: "VK_VERSION_1_3", depends: "", instance: &[], device: &["vkCmdCopyBuffer2", "vkCmdCopyImage2", "vkCmdCopyBufferToImage2", "vkCmdCopyImageToBuffer2"] },
    Require { by: "VK_VERSION_1_3", depends: "", instance: &[], device: &["vkGetDeviceBufferMemoryRequirements", "vkGetDeviceImageMemoryRequirements", "vkGetDeviceImageSparseMemoryRequirements"] },
    Require { by: "VK_VERSION_1_3", depends: "", instance: &[], device: &["vkCmdSetEvent2", "vkCmdResetEvent2", "vkCmdWaitEvents2"] },
    Require { by: "VK_VERSION_1_3", depends: "", instance: &[], device: &["vkCmdBlitImage2", "vkCmdResolveImage2"] },
    Require { by: "VK_VERSION_1_3", depends: "", instance: &[], device: &["vkCmdBeginRendering", "vkCmdEndRendering"] },
    Require { by: "VK_VERSION_1_3", depends: "", instance: &[], device: &["vkCmdSetCullMode", "vkCmdSetFrontFace", "vkCmdSetPrimitiveTopology", "vkCmdSetViewportWithCount", "vkCmdSetScissorWithCount", "vkCmdBindVertexBuffers2", "vkCmdSetDepthTestEnable", "vkCmdSetDepthWriteEnable", "vkCmdSetDepthCompareOp", "vkCmdSetDepthBoundsTestEnable", "vkCmdSetStencilTestEnable", "vkCmdSetStencilOp"] },
    Require { by: "VK_VERSION_1_3", depends: "", instance: &[], device: &["vkCmdSetRasterizerDiscardEnable", "vkCmdSetDepthBiasEnable", "vkCmdSetPrimitiveRestartEnable"] },
    Require { by: "VK_VERSION_1_4", depends: "", instance: &[], device: &["vkMapMemory2", "vkUnmapMemory2"] },
    Require { by: "VK_VERSION_1_4", depends: "", instance: &[], device: &["vkGetDeviceImageSubresourceLayout", "vkGetImageSubresourceLayout2"] },
    Require { by: "VK_VERSION_1_4", depends: "", instance: &[], device: &["vkCopyMemoryToImage", "vkCopyImageToMemory", "vkCopyImageToImage", "vkTransitionImageLayout"] },
    Require { by: "VK_VERSION_1_4", depends: "", instance: &[], device: &["vkCmdPushDescriptorSet", "vkCmdPushDescriptorSetWithTemplate"] },
    Require { by: "VK_VERSION_1_4", depends: "", instance: &[], device: &["vkCmdBindDescriptorSets2", "vkCmdPushConstants2", "vkCmdPushDescriptorSet2", "vkCmdPushDescriptorSetWithTemplate2"] },
    Require { by: "VK_VERSION_1_4", depends: "", instance: &[], device: &["vkCmdSetLineStipple"] },
    Require { by: "VK_VERSION_1_4", depends: "", instance: &[], device: &["vkCmdBindIndexBuffer2", "vkGetRenderingAreaGranularity"] },
    Require { by: "VK_VERSION_1_4", depends: "", instance: &[], device: &["vkCmdSetRenderingAttachmentLocations", "vkCmdSetRenderingInputAttachmentIndices"] },
    Require { by: "VK_KHR_surface", depends: "", instance: &["vkDestroySurfaceKHR", "vkGetPhysicalDeviceSurfaceSupportKHR", "vkGetPhysicalDeviceSurfaceCapabilitiesKHR", "vkGetPhysicalDeviceSurfaceFormatsKHR", "vkGetPhysicalDeviceSurfacePresentModesKHR"], device: &[] },
    Require { by: "VK_KHR_swapchain", depends: "", instance: &[], device: &["vkCreateSwapchainKHR", "vkDestroySwapchainKHR", "vkGetSwapchainImagesKHR", "vkAcquireNextImageKHR", "vkQueuePresentKHR"] },
    Require { by: "VK_KHR_swapchain", depends: "VK_VERSION_1_1", instance: &["vkGetPhysicalDevicePresentRectanglesKHR"], device: &["vkGetDeviceGroupPresentCapabilitiesKHR", "vkGetDeviceGroupSurfacePresentModesKHR", "vkAcquireNextImage2KHR"] },
    Require { by: "VK_KHR_wayland_surface", depends: "", instance: &["vkCreateWaylandSurfaceKHR", "vkGetPhysicalDeviceWaylandPresentationSupportKHR"], device: &[] },
    Require { by: "VK_KHR_video_queue", depends: "", instance: &["vkGetPhysicalDeviceVideoCapabilitiesKHR", "vkGetPhysicalDeviceVideoFormatPropertiesKHR"], device: &["vkCreateVideoSessionKHR", "vkDestroyVideoSessionKHR", "vkGetVideoSessionMemoryRequirementsKHR", "vkBindVideoSessionMemoryKHR", "vkCreateVideoSessionParametersKHR", "vkUpdateVideoSessionParametersKHR", "vkDestroyVideoSessionParametersKHR", "vkCmdBeginVideoCodingKHR", "vkCmdEndVideoCodingKHR", "vkCmdControlVideoCodingKHR"] },
    Require { by: "VK_KHR_video_decode_queue", depends: "", instance: &[], device: &["vkCmdDecodeVideoKHR"] },
    Require { by: "VK_EXT_transform_feedback", depends: "", instance: &[], device: &["vkCmdBindTransformFeedbackBuffersEXT", "vkCmdBeginTransformFeedbackEXT", "vkCmdEndTransformFeedbackEXT", "vkCmdBeginQueryIndexedEXT", "vkCmdEndQueryIndexedEXT", "vkCmdDrawIndirectByteCountEXT"] },
    Require { by: "VK_KHR_dynamic_rendering", depends: "", instance: &[], device: &["vkCmdBeginRenderingKHR", "vkCmdEndRenderingKHR"] },
    Require { by: "VK_KHR_get_physical_device_properties2", depends: "", instance: &["vkGetPhysicalDeviceFeatures2KHR", "vkGetPhysicalDeviceProperties2KHR", "vkGetPhysicalDeviceFormatProperties2KHR", "vkGetPhysicalDeviceImageFormatProperties2KHR", "vkGetPhysicalDeviceQueueFamilyProperties2KHR", "vkGetPhysicalDeviceMemoryProperties2KHR", "vkGetPhysicalDeviceSparseImageFormatProperties2KHR"], device: &[] },
    Require { by: "VK_KHR_maintenance1", depends: "", instance: &[], device: &["vkTrimCommandPoolKHR"] },
    Require { by: "VK_KHR_external_memory_capabilities", depends: "", instance: &["vkGetPhysicalDeviceExternalBufferPropertiesKHR"], device: &[] },
    Require { by: "VK_KHR_external_memory_fd", depends: "", instance: &[], device: &["vkGetMemoryFdKHR", "vkGetMemoryFdPropertiesKHR"] },
    Require { by: "VK_KHR_external_semaphore_capabilities", depends: "", instance: &["vkGetPhysicalDeviceExternalSemaphorePropertiesKHR"], device: &[] },
    Require { by: "VK_KHR_external_semaphore_fd", depends: "", instance: &[], device: &["vkImportSemaphoreFdKHR", "vkGetSemaphoreFdKHR"] },
    Require { by: "VK_KHR_descriptor_update_template", depends: "", instance: &[], device: &["vkCreateDescriptorUpdateTemplateKHR", "vkDestroyDescriptorUpdateTemplateKHR", "vkUpdateDescriptorSetWithTemplateKHR"] },
    Require { by: "VK_KHR_descriptor_update_template", depends: "VK_KHR_push_descriptor", instance: &[], device: &["vkCmdPushDescriptorSetWithTemplateKHR"] },
    Require { by: "VK_KHR_create_renderpass2", depends: "", instance: &[], device: &["vkCreateRenderPass2KHR", "vkCmdBeginRenderPass2KHR", "vkCmdNextSubpass2KHR", "vkCmdEndRenderPass2KHR"] },
    Require { by: "VK_KHR_get_memory_requirements2", depends: "", instance: &[], device: &["vkGetImageMemoryRequirements2KHR", "vkGetBufferMemoryRequirements2KHR", "vkGetImageSparseMemoryRequirements2KHR"] },
    Require { by: "VK_KHR_bind_memory2", depends: "", instance: &[], device: &["vkBindBufferMemory2KHR", "vkBindImageMemory2KHR"] },
    Require { by: "VK_EXT_image_drm_format_modifier", depends: "", instance: &[], device: &["vkGetImageDrmFormatModifierPropertiesEXT"] },
    Require { by: "VK_KHR_maintenance3", depends: "", instance: &[], device: &["vkGetDescriptorSetLayoutSupportKHR"] },
    Require { by: "VK_KHR_timeline_semaphore", depends: "", instance: &[], device: &["vkGetSemaphoreCounterValueKHR", "vkWaitSemaphoresKHR", "vkSignalSemaphoreKHR"] },
    Require { by: "VK_EXT_line_rasterization", depends: "", instance: &[], device: &["vkCmdSetLineStippleEXT"] },
    Require { by: "VK_EXT_extended_dynamic_state", depends: "", instance: &[], device: &["vkCmdSetCullModeEXT", "vkCmdSetFrontFaceEXT", "vkCmdSetPrimitiveTopologyEXT", "vkCmdSetViewportWithCountEXT", "vkCmdSetScissorWithCountEXT", "vkCmdBindVertexBuffers2EXT", "vkCmdSetDepthTestEnableEXT", "vkCmdSetDepthWriteEnableEXT", "vkCmdSetDepthCompareOpEXT", "vkCmdSetDepthBoundsTestEnableEXT", "vkCmdSetStencilTestEnableEXT", "vkCmdSetStencilOpEXT"] },
    Require { by: "VK_EXT_private_data", depends: "", instance: &[], device: &["vkCreatePrivateDataSlotEXT", "vkDestroyPrivateDataSlotEXT", "vkSetPrivateDataEXT", "vkGetPrivateDataEXT"] },
    Require { by: "VK_KHR_synchronization2", depends: "", instance: &[], device: &["vkCmdSetEvent2KHR", "vkCmdResetEvent2KHR", "vkCmdWaitEvents2KHR", "vkCmdPipelineBarrier2KHR", "vkCmdWriteTimestamp2KHR", "vkQueueSubmit2KHR"] },
    Require { by: "VK_KHR_maintenance5", depends: "", instance: &[], device: &["vkCmdBindIndexBuffer2KHR", "vkGetRenderingAreaGranularityKHR", "vkGetDeviceImageSubresourceLayoutKHR", "vkGetImageSubresourceLayout2KHR"] },
    Require { by: "VK_KHR_cooperative_matrix", depends: "", instance: &["vkGetPhysicalDeviceCooperativeMatrixPropertiesKHR"], device: &[] },
];

/// What an extension needs beside it, as a vk.xml expression.
pub const EXTENSION_DEPENDS: &[(&str, &str)] = &[
    ("VK_KHR_surface", ""),
    ("VK_KHR_swapchain", "VK_KHR_surface"),
    ("VK_KHR_wayland_surface", "VK_KHR_surface"),
    ("VK_KHR_video_queue", "(VK_VERSION_1_1+VK_KHR_synchronization2),VK_VERSION_1_3"),
    ("VK_KHR_video_decode_queue", "VK_KHR_video_queue+(VK_KHR_synchronization2,VK_VERSION_1_3)"),
    ("VK_EXT_transform_feedback", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_video_decode_h264", "VK_KHR_video_decode_queue"),
    ("VK_KHR_dynamic_rendering", "((VK_KHR_get_physical_device_properties2,VK_VERSION_1_1)+VK_KHR_depth_stencil_resolve),VK_VERSION_1_2"),
    ("VK_KHR_multiview", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_get_physical_device_properties2", ""),
    ("VK_KHR_maintenance1", ""),
    ("VK_KHR_external_memory_capabilities", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_external_memory", "VK_KHR_external_memory_capabilities,VK_VERSION_1_1"),
    ("VK_KHR_external_memory_fd", "VK_KHR_external_memory,VK_VERSION_1_1"),
    ("VK_KHR_external_semaphore_capabilities", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_external_semaphore", "VK_KHR_external_semaphore_capabilities"),
    ("VK_KHR_external_semaphore_fd", "VK_KHR_external_semaphore,VK_VERSION_1_1"),
    ("VK_KHR_shader_float16_int8", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_16bit_storage", "(VK_KHR_get_physical_device_properties2+VK_KHR_storage_buffer_storage_class),VK_VERSION_1_1"),
    ("VK_KHR_descriptor_update_template", ""),
    ("VK_EXT_depth_clip_enable", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_EXT_swapchain_colorspace", "VK_KHR_surface"),
    ("VK_KHR_create_renderpass2", "(VK_KHR_multiview+VK_KHR_maintenance2),VK_VERSION_1_1"),
    ("VK_KHR_maintenance2", ""),
    ("VK_EXT_external_memory_dma_buf", "VK_KHR_external_memory_fd"),
    ("VK_EXT_queue_family_foreign", "VK_KHR_external_memory,VK_VERSION_1_1"),
    ("VK_KHR_dedicated_allocation", "VK_KHR_get_memory_requirements2,VK_VERSION_1_1"),
    ("VK_KHR_get_memory_requirements2", ""),
    ("VK_KHR_image_format_list", ""),
    ("VK_KHR_bind_memory2", ""),
    ("VK_EXT_image_drm_format_modifier", "(((VK_KHR_bind_memory2+VK_KHR_get_physical_device_properties2+VK_KHR_sampler_ycbcr_conversion),VK_VERSION_1_1)+VK_KHR_image_format_list),VK_VERSION_1_2"),
    ("VK_KHR_maintenance3", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_8bit_storage", "(VK_KHR_get_physical_device_properties2+VK_KHR_storage_buffer_storage_class),VK_VERSION_1_1"),
    ("VK_EXT_vertex_attribute_divisor", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_depth_stencil_resolve", "VK_KHR_create_renderpass2,VK_VERSION_1_2"),
    ("VK_KHR_swapchain_mutable_format", "VK_KHR_swapchain+(VK_KHR_maintenance2,VK_VERSION_1_1)+(VK_KHR_image_format_list,VK_VERSION_1_2)"),
    ("VK_KHR_timeline_semaphore", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_EXT_scalar_block_layout", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_EXT_subgroup_size_control", "VK_VERSION_1_1"),
    ("VK_AMD_device_coherent_memory", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_EXT_line_rasterization", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_EXT_extended_dynamic_state", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_shader_integer_dot_product", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_EXT_robustness2", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_EXT_custom_border_color", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_EXT_private_data", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_synchronization2", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_EXT_physical_device_drm", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_maintenance5", "(VK_VERSION_1_1+VK_KHR_dynamic_rendering),VK_VERSION_1_3"),
    ("VK_KHR_cooperative_matrix", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_video_decode_av1", "VK_KHR_video_decode_queue"),
    ("VK_KHR_vertex_attribute_divisor", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
    ("VK_KHR_robustness2", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
];

/// A feature a device may offer, named as the structure member that
/// says it. A member of a version's gathered structure
/// (`VkPhysicalDeviceVulkan12Features`) is the same-named member of the
/// core structure it was gathered from; a vendor's structure whose
/// member's name is in use elsewhere has the vendor after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Feature {
    robustBufferAccess,
    fullDrawIndexUint32,
    imageCubeArray,
    independentBlend,
    geometryShader,
    tessellationShader,
    sampleRateShading,
    dualSrcBlend,
    logicOp,
    multiDrawIndirect,
    drawIndirectFirstInstance,
    depthClamp,
    depthBiasClamp,
    fillModeNonSolid,
    depthBounds,
    wideLines,
    largePoints,
    alphaToOne,
    multiViewport,
    samplerAnisotropy,
    textureCompressionETC2,
    textureCompressionASTC_LDR,
    textureCompressionBC,
    occlusionQueryPrecise,
    pipelineStatisticsQuery,
    vertexPipelineStoresAndAtomics,
    fragmentStoresAndAtomics,
    shaderTessellationAndGeometryPointSize,
    shaderImageGatherExtended,
    shaderStorageImageExtendedFormats,
    shaderStorageImageMultisample,
    shaderStorageImageReadWithoutFormat,
    shaderStorageImageWriteWithoutFormat,
    shaderUniformBufferArrayDynamicIndexing,
    shaderSampledImageArrayDynamicIndexing,
    shaderStorageBufferArrayDynamicIndexing,
    shaderStorageImageArrayDynamicIndexing,
    shaderClipDistance,
    shaderCullDistance,
    shaderFloat64,
    shaderInt64,
    shaderInt16,
    shaderResourceResidency,
    shaderResourceMinLod,
    sparseBinding,
    sparseResidencyBuffer,
    sparseResidencyImage2D,
    sparseResidencyImage3D,
    sparseResidency2Samples,
    sparseResidency4Samples,
    sparseResidency8Samples,
    sparseResidency16Samples,
    sparseResidencyAliased,
    variableMultisampleRate,
    inheritedQueries,
    deviceGeneratedCommands_NV,
    pushConstantBank,
    deviceGeneratedCompute,
    deviceGeneratedComputePipelines,
    deviceGeneratedComputeCaptureReplay,
    privateData,
    privateDataBaseHandle,
    clusterAccelerationStructure,
    variablePointersStorageBuffer,
    variablePointers,
    multiview,
    multiviewGeometryShader,
    multiviewTessellationShader,
    presentId,
    presentId2,
    presentWait,
    presentWait2,
    presentTiming,
    presentAtAbsoluteTime,
    presentAtRelativeTime,
    storageBuffer16BitAccess,
    uniformAndStorageBuffer16BitAccess,
    storagePushConstant16,
    storageInputOutput16,
    shaderSubgroupExtendedTypes,
    samplerYcbcrConversion,
    protectedMemory,
    advancedBlendCoherentOperations,
    multiDraw,
    inlineUniformBlock,
    descriptorBindingInlineUniformBlockUpdateAfterBind,
    maintenance4,
    maintenance5,
    maintenance6,
    maintenance7,
    maintenance8,
    maintenance9,
    maintenance11,
    maintenance10,
    shaderDrawParameters,
    shaderFloat16,
    shaderInt8,
    hostQueryReset,
    elapsedTimerQuery,
    globalPriorityQuery,
    deviceMemoryReport,
    shaderInputAttachmentArrayDynamicIndexing,
    shaderUniformTexelBufferArrayDynamicIndexing,
    shaderStorageTexelBufferArrayDynamicIndexing,
    shaderUniformBufferArrayNonUniformIndexing,
    shaderSampledImageArrayNonUniformIndexing,
    shaderStorageBufferArrayNonUniformIndexing,
    shaderStorageImageArrayNonUniformIndexing,
    shaderInputAttachmentArrayNonUniformIndexing,
    shaderUniformTexelBufferArrayNonUniformIndexing,
    shaderStorageTexelBufferArrayNonUniformIndexing,
    descriptorBindingUniformBufferUpdateAfterBind,
    descriptorBindingSampledImageUpdateAfterBind,
    descriptorBindingStorageImageUpdateAfterBind,
    descriptorBindingStorageBufferUpdateAfterBind,
    descriptorBindingUniformTexelBufferUpdateAfterBind,
    descriptorBindingStorageTexelBufferUpdateAfterBind,
    descriptorBindingUpdateUnusedWhilePending,
    descriptorBindingPartiallyBound,
    descriptorBindingVariableDescriptorCount,
    runtimeDescriptorArray,
    timelineSemaphore,
    storageBuffer8BitAccess,
    uniformAndStorageBuffer8BitAccess,
    storagePushConstant8,
    conditionalRendering,
    inheritedConditionalRendering,
    vulkanMemoryModel,
    vulkanMemoryModelDeviceScope,
    vulkanMemoryModelAvailabilityVisibilityChains,
    shaderBufferInt64Atomics,
    shaderSharedInt64Atomics,
    shaderBufferFloat32Atomics,
    shaderBufferFloat32AtomicAdd,
    shaderBufferFloat64Atomics,
    shaderBufferFloat64AtomicAdd,
    shaderSharedFloat32Atomics,
    shaderSharedFloat32AtomicAdd,
    shaderSharedFloat64Atomics,
    shaderSharedFloat64AtomicAdd,
    shaderImageFloat32Atomics,
    shaderImageFloat32AtomicAdd,
    sparseImageFloat32Atomics,
    sparseImageFloat32AtomicAdd,
    shaderBufferFloat16Atomics,
    shaderBufferFloat16AtomicAdd,
    shaderBufferFloat16AtomicMinMax,
    shaderBufferFloat32AtomicMinMax,
    shaderBufferFloat64AtomicMinMax,
    shaderSharedFloat16Atomics,
    shaderSharedFloat16AtomicAdd,
    shaderSharedFloat16AtomicMinMax,
    shaderSharedFloat32AtomicMinMax,
    shaderSharedFloat64AtomicMinMax,
    shaderImageFloat32AtomicMinMax,
    sparseImageFloat32AtomicMinMax,
    vertexAttributeInstanceRateDivisor,
    vertexAttributeInstanceRateZeroDivisor,
    decodeModeSharedExponent,
    transformFeedback,
    geometryStreams,
    representativeFragmentTest,
    exclusiveScissor,
    cornerSampledImage,
    computeDerivativeGroupQuads,
    computeDerivativeGroupLinear,
    imageFootprint,
    dedicatedAllocationImageAliasing,
    indirectMemoryCopy,
    indirectMemoryToImageCopy,
    indirectCopy,
    memoryDecompression,
    shadingRateImage,
    shadingRateCoarseSampleOrder,
    invocationMask,
    taskShader_NV,
    meshShader_NV,
    taskShader_EXT,
    meshShader_EXT,
    multiviewMeshShader,
    primitiveFragmentShadingRateMeshShader,
    meshShaderQueries,
    accelerationStructure,
    accelerationStructureCaptureReplay,
    accelerationStructureIndirectBuild,
    accelerationStructureHostCommands,
    descriptorBindingAccelerationStructureUpdateAfterBind,
    rayTracingPipeline,
    rayTracingPipelineShaderGroupHandleCaptureReplay,
    rayTracingPipelineShaderGroupHandleCaptureReplayMixed,
    rayTracingPipelineTraceRaysIndirect,
    rayTraversalPrimitiveCulling,
    rayQuery,
    rayTracingMaintenance1,
    rayTracingPipelineTraceRaysIndirect2,
    fragmentDensityMap,
    fragmentDensityMapDynamic,
    fragmentDensityMapNonSubsampledImages,
    fragmentDensityMapDeferred,
    fragmentDensityMapOffset,
    scalarBlockLayout,
    uniformBufferStandardLayout,
    depthClipEnable,
    memoryPriority,
    pageableDeviceLocalMemory,
    bufferDeviceAddress,
    bufferDeviceAddressCaptureReplay,
    bufferDeviceAddressMultiDevice,
    bufferDeviceAddress_EXT,
    bufferDeviceAddressCaptureReplay_EXT,
    bufferDeviceAddressMultiDevice_EXT,
    imagelessFramebuffer,
    textureCompressionASTC_HDR,
    cooperativeMatrix_NV,
    cooperativeMatrixRobustBufferAccess_NV,
    ycbcrImageArrays,
    presentBarrier,
    performanceCounterQueryPools,
    performanceCounterMultipleQueryPools,
    coverageReductionMode,
    shaderIntegerFunctions2,
    shaderSubgroupClock,
    shaderDeviceClock,
    indexTypeUint8,
    shaderSMBuiltins,
    fragmentShaderSampleInterlock,
    fragmentShaderPixelInterlock,
    fragmentShaderShadingRateInterlock,
    separateDepthStencilLayouts,
    primitiveTopologyListRestart,
    primitiveTopologyPatchListRestart,
    pipelineExecutableInfo,
    shaderDemoteToHelperInvocation,
    texelBufferAlignment,
    subgroupSizeControl,
    computeFullSubgroups,
    rectangularLines,
    bresenhamLines,
    smoothLines,
    stippledRectangularLines,
    stippledBresenhamLines,
    stippledSmoothLines,
    pipelineCreationCacheControl,
    samplerMirrorClampToEdge,
    drawIndirectCount,
    descriptorIndexing,
    samplerFilterMinmax,
    shaderOutputViewportIndex,
    shaderOutputLayer,
    subgroupBroadcastDynamicId,
    robustImageAccess,
    shaderTerminateInvocation,
    synchronization2,
    shaderZeroInitializeWorkgroupMemory,
    dynamicRendering,
    shaderIntegerDotProduct,
    shaderSubgroupRotate,
    shaderSubgroupRotateClustered,
    shaderFloatControls2,
    shaderExpectAssume,
    dynamicRenderingLocalRead,
    pipelineProtectedAccess,
    pipelineRobustness,
    hostImageCopy,
    pushDescriptor,
    deviceCoherentMemory,
    perfCounters,
    streamingPerfCounters,
    sqThreadTracing,
    clockModes,
    customBorderColors,
    customBorderColorWithoutFormat,
    borderColorSwizzle,
    borderColorSwizzleFromImage,
    extendedDynamicState,
    extendedDynamicState2,
    extendedDynamicState2LogicOp,
    extendedDynamicState2PatchControlPoints,
    extendedDynamicState3TessellationDomainOrigin,
    extendedDynamicState3DepthClampEnable,
    extendedDynamicState3PolygonMode,
    extendedDynamicState3RasterizationSamples,
    extendedDynamicState3SampleMask,
    extendedDynamicState3AlphaToCoverageEnable,
    extendedDynamicState3AlphaToOneEnable,
    extendedDynamicState3LogicOpEnable,
    extendedDynamicState3ColorBlendEnable,
    extendedDynamicState3ColorBlendEquation,
    extendedDynamicState3ColorWriteMask,
    extendedDynamicState3RasterizationStream,
    extendedDynamicState3ConservativeRasterizationMode,
    extendedDynamicState3ExtraPrimitiveOverestimationSize,
    extendedDynamicState3DepthClipEnable,
    extendedDynamicState3SampleLocationsEnable,
    extendedDynamicState3ColorBlendAdvanced,
    extendedDynamicState3ProvokingVertexMode,
    extendedDynamicState3LineRasterizationMode,
    extendedDynamicState3LineStippleEnable,
    extendedDynamicState3DepthClipNegativeOneToOne,
    extendedDynamicState3ViewportWScalingEnable,
    extendedDynamicState3ViewportSwizzle,
    extendedDynamicState3CoverageToColorEnable,
    extendedDynamicState3CoverageToColorLocation,
    extendedDynamicState3CoverageModulationMode,
    extendedDynamicState3CoverageModulationTableEnable,
    extendedDynamicState3CoverageModulationTable,
    extendedDynamicState3CoverageReductionMode,
    extendedDynamicState3RepresentativeFragmentTestEnable,
    extendedDynamicState3ShadingRateImageEnable,
    extendedFlags,
    partitionedAccelerationStructure,
    diagnosticsConfig,
    shaderSubgroupUniformControlFlow,
    robustBufferAccess2,
    robustImageAccess2,
    nullDescriptor,
    workgroupMemoryExplicitLayout,
    workgroupMemoryExplicitLayoutScalarBlockLayout,
    workgroupMemoryExplicitLayout8BitAccess,
    workgroupMemoryExplicitLayout16BitAccess,
    constantAlphaColorBlendFactors,
    events,
    imageViewFormatReinterpretation,
    imageViewFormatSwizzle,
    imageView2DOn3DImage,
    multisampleArrayImage,
    mutableComparisonSamplers,
    pointPolygons,
    samplerMipLodBias,
    separateStencilMaskRef,
    shaderSampleRateInterpolationFunctions,
    tessellationIsolines,
    tessellationPointMode,
    triangleFans,
    vertexAttributeAccessBeyondStride,
    formatA4R4G4B4,
    formatA4B4G4R4,
    subpassShading,
    clustercullingShader,
    multiviewClusterCullingShader,
    shaderImageInt64Atomics,
    sparseImageInt64Atomics,
    pipelineFragmentShadingRate,
    primitiveFragmentShadingRate,
    attachmentFragmentShadingRate,
    fragmentShadingRateEnums,
    supersampleFragmentShadingRates,
    noInvocationFragmentShadingRates,
    image2DViewOf3D,
    sampler2DViewOf3D,
    imageSlicedViewOf3D,
    attachmentFeedbackLoopDynamicState,
    legacyVertexAttributes,
    mutableDescriptorType,
    depthClipControl,
    zeroInitializeDeviceMemory,
    customResolve,
    deviceGeneratedCommands_EXT,
    dynamicGeneratedPipelineLayout,
    depthClampControl,
    vertexInputDynamicState,
    externalMemoryRDMA,
    shaderRelaxedExtendedInstruction,
    colorWriteEnable,
    unifiedImageLayouts,
    unifiedImageLayoutsVideo,
    primitivesGeneratedQuery,
    primitivesGeneratedQueryWithRasterizerDiscard,
    primitivesGeneratedQueryWithNonZeroStreams,
    legacyDithering,
    multisampledRenderToSingleSampled,
    multisampledRenderToSwapchain,
    videoMaintenance1,
    videoMaintenance2,
    videoDecodeVP9,
    videoEncodeQuantizationMap,
    videoEncodeFeedback2,
    videoEncodeAV1,
    inheritedViewportScissor2D,
    ycbcr2plane444Formats,
    provokingVertexLast,
    transformFeedbackPreservesProvokingVertex,
    videoEncodeIntraRefresh,
    descriptorBuffer,
    descriptorBufferCaptureReplay,
    descriptorBufferImageLayoutIgnored,
    descriptorBufferPushDescriptors,
    fragmentShaderBarycentric,
    shaderFmaFloat16,
    shaderFmaFloat32,
    shaderFmaFloat64,
    rayTracingMotionBlur,
    rayTracingMotionBlurPipelineTraceRaysIndirect,
    rayTracingValidation,
    spheres,
    linearSweptSpheres,
    formatRgba10x6WithoutYCbCrSampler,
    minLod,
    rasterizationOrderColorAttachmentAccess,
    rasterizationOrderDepthAttachmentAccess,
    rasterizationOrderStencilAttachmentAccess,
    linearColorAttachment,
    graphicsPipelineLibrary,
    pipelineBinaries,
    dataGraphNeuralAcceleratorStatistics,
    descriptorSetHostMapping,
    nestedCommandBuffer,
    nestedCommandBufferRendering,
    nestedCommandBufferSimultaneousUse,
    shaderModuleIdentifier,
    imageCompressionControl,
    imageCompressionControlSwapchain,
    subpassMergeFeedback,
    micromap_KHR,
    micromap_EXT,
    micromapCaptureReplay,
    micromapHostCommands,
    displacementMicromap,
    pipelinePropertiesIdentifier,
    shaderEarlyAndLateFragmentTests,
    nonSeamlessCubeMap,
    shaderMultipleWaitQueues,
    textureSampleWeighted,
    textureBoxFilter,
    textureBlockMatch,
    tileProperties,
    amigoProfiling,
    attachmentFeedbackLoopLayout,
    reportAddressBinding,
    opticalFlow,
    deviceFault_EXT,
    deviceFaultVendorBinary_EXT,
    deviceFault_KHR,
    deviceFaultVendorBinary_KHR,
    deviceFaultReportMasked,
    deviceFaultDeviceLostOnMasked,
    pipelineLibraryGroupHandles,
    shaderCoreBuiltins,
    frameBoundary,
    dynamicRenderingUnusedAttachments,
    internallySynchronizedQueues,
    swapchainMaintenance1,
    depthBiasControl,
    leastRepresentableValueForceUnormRepresentation,
    floatRepresentation,
    depthBiasExact,
    rayTracingInvocationReorder_EXT,
    rayTracingInvocationReorder_NV,
    extendedSparseAddressSpace,
    multiviewPerViewViewports,
    rayTracingPositionFetch,
    multiviewPerViewRenderAreas,
    shaderObject,
    shaderTileImageColorReadAccess,
    shaderTileImageDepthReadAccess,
    shaderTileImageStencilReadAccess,
    screenBufferImport,
    cooperativeMatrix_KHR,
    cooperativeMatrixRobustBufferAccess_KHR,
    cooperativeMatrixConversion,
    shaderEnqueue,
    shaderMeshEnqueue,
    antiLag,
    tileMemoryHeap,
    cubicRangeClamp,
    ycbcrDegamma,
    selectableCubicWeights,
    textureBlockMatch2,
    imageGatherLinear,
    imageGatherExtendedModes,
    blockMatchExtendedClampToEdge,
    descriptorPoolOverallocation,
    perStageDescriptorSet,
    dynamicPipelineLayout,
    externalFormatResolve,
    cudaKernelLaunchFeatures,
    schedulingControls,
    relaxedLineRasterization,
    renderPassStriped,
    pipelineOpacityMicromap,
    shaderMaximalReconvergence,
    shaderQuadControl,
    shaderFloat16VectorAtomics,
    memoryMapPlaced,
    memoryMapRangePlaced,
    memoryUnmapReserve,
    shaderBFloat16Type,
    shaderBFloat16DotProduct,
    shaderBFloat16CooperativeMatrix,
    shaderRawAccessChains,
    commandBufferInheritance,
    imageAlignmentControl,
    shaderReplicatedComposites,
    presentModeFifoLatestReady,
    cooperativeMatrixWorkgroupScope,
    cooperativeMatrixFlexibleDimensions,
    cooperativeMatrixReductions_NV,
    cooperativeMatrixConversions_NV,
    cooperativeMatrixPerElementOperations_NV,
    cooperativeMatrixTensorAddressing,
    cooperativeMatrixBlockLoads,
    cooperativeMatrixDecodeVector,
    hdrVivid,
    vertexAttributeRobustness,
    denseGeometryFormat,
    depthClampZeroOne,
    cooperativeVector,
    cooperativeVectorTraining,
    tileShading,
    tileShadingFragmentStage,
    tileShadingColorAttachments,
    tileShadingDepthAttachments,
    tileShadingStencilAttachments,
    tileShadingInputAttachments,
    tileShadingSampledAttachments,
    tileShadingPerTileDraw,
    tileShadingPerTileDispatch,
    tileShadingDispatchTile,
    tileShadingApron,
    tileShadingAnisotropicApron,
    tileShadingAtomicOps,
    tileShadingImageProcessing,
    fragmentDensityMapLayered,
    presentMetering,
    shaderUniformBufferUnsizedArray,
    shaderMixedFloatDotProductFloat16AccFloat32,
    shaderMixedFloatDotProductFloat16AccFloat16,
    shaderMixedFloatDotProductBFloat16Acc,
    shaderMixedFloatDotProductFloat8AccFloat32,
    primitiveRestartIndex,
    formatPack,
    throttleHint,
    tensorNonPacked,
    shaderTensorAccess,
    shaderStorageTensorArrayDynamicIndexing,
    shaderStorageTensorArrayNonUniformIndexing,
    descriptorBindingStorageTensorUpdateAfterBind,
    tensors,
    descriptorBufferTensorDescriptors,
    shaderFloat8,
    shaderFloat8CooperativeMatrix,
    dataGraph,
    dataGraphUpdateAfterBind,
    dataGraphSpecializationConstants,
    dataGraphDescriptorBuffer,
    dataGraphShaderModule,
    pipelineCacheIncrementalMode,
    dataGraphModel,
    shaderUntypedPointers,
    videoEncodeRgbConversion,
    shader64BitIndexing,
    queuePerfHint,
    performanceCountersByRegion,
    computeOccupancyPriority,
    longVector,
    textureCompressionASTC_3D,
    shaderSubgroupPartitioned,
    shaderSplitBarrier,
    descriptorHeap,
    descriptorHeapCaptureReplay,
    shaderInstrumentation,
    deviceAddressCommands,
    shaderConstantData,
    shaderAbort,
    dataGraphOpticalFlow,
    imageTilingControl,
    shaderFloat4,
    shaderFloat6,
    shaderFloat8UnsignedE8M0,
    shaderMXInt8,
    cooperativeMatrixProperties2,
    cooperativeMatrixReductions_EXT,
    cooperativeMatrixConversions_EXT,
    cooperativeMatrixPerElementOperations_EXT,
    cooperativeMatrixGetCoordinate,
    bufferDeviceAddressAllocationAlignment,
}

impl Feature {
    pub const COUNT: usize = 576;
}

use Feature as F;

/// `VkPhysicalDeviceFeatures`, member by member: every one a `VkBool32`.
pub const CORE_FEATURES: &[Feature] = &[F::robustBufferAccess, F::fullDrawIndexUint32, F::imageCubeArray, F::independentBlend, F::geometryShader, F::tessellationShader, F::sampleRateShading, F::dualSrcBlend, F::logicOp, F::multiDrawIndirect, F::drawIndirectFirstInstance, F::depthClamp, F::depthBiasClamp, F::fillModeNonSolid, F::depthBounds, F::wideLines, F::largePoints, F::alphaToOne, F::multiViewport, F::samplerAnisotropy, F::textureCompressionETC2, F::textureCompressionASTC_LDR, F::textureCompressionBC, F::occlusionQueryPrecise, F::pipelineStatisticsQuery, F::vertexPipelineStoresAndAtomics, F::fragmentStoresAndAtomics, F::shaderTessellationAndGeometryPointSize, F::shaderImageGatherExtended, F::shaderStorageImageExtendedFormats, F::shaderStorageImageMultisample, F::shaderStorageImageReadWithoutFormat, F::shaderStorageImageWriteWithoutFormat, F::shaderUniformBufferArrayDynamicIndexing, F::shaderSampledImageArrayDynamicIndexing, F::shaderStorageBufferArrayDynamicIndexing, F::shaderStorageImageArrayDynamicIndexing, F::shaderClipDistance, F::shaderCullDistance, F::shaderFloat64, F::shaderInt64, F::shaderInt16, F::shaderResourceResidency, F::shaderResourceMinLod, F::sparseBinding, F::sparseResidencyBuffer, F::sparseResidencyImage2D, F::sparseResidencyImage3D, F::sparseResidency2Samples, F::sparseResidency4Samples, F::sparseResidency8Samples, F::sparseResidency16Samples, F::sparseResidencyAliased, F::variableMultisampleRate, F::inheritedQueries];

/// Every feature structure a device can be asked for (`structextends`
/// `VkPhysicalDeviceFeatures2`, and that one) by its type, and its
/// members after the header, every one a `VkBool32`.
pub const FEATURE_STRUCTS: &[(VkStructureType, &[Feature])] = &[
    (1000059000, CORE_FEATURES),
    (1000277007, &[F::deviceGeneratedCommands_NV]),
    (1000580001, &[F::pushConstantBank]),
    (1000428000, &[F::deviceGeneratedCompute, F::deviceGeneratedComputePipelines, F::deviceGeneratedComputeCaptureReplay]),
    (1000295000, &[F::privateData]),
    (1000707000, &[F::privateDataBaseHandle]),
    (1000569000, &[F::clusterAccelerationStructure]),
    (1000120000, &[F::variablePointersStorageBuffer, F::variablePointers]),
    (1000053001, &[F::multiview, F::multiviewGeometryShader, F::multiviewTessellationShader]),
    (1000294001, &[F::presentId]),
    (1000479002, &[F::presentId2]),
    (1000248000, &[F::presentWait]),
    (1000480001, &[F::presentWait2]),
    (1000208000, &[F::presentTiming, F::presentAtAbsoluteTime, F::presentAtRelativeTime]),
    (1000083000, &[F::storageBuffer16BitAccess, F::uniformAndStorageBuffer16BitAccess, F::storagePushConstant16, F::storageInputOutput16]),
    (1000175000, &[F::shaderSubgroupExtendedTypes]),
    (1000156004, &[F::samplerYcbcrConversion]),
    (1000145001, &[F::protectedMemory]),
    (1000148000, &[F::advancedBlendCoherentOperations]),
    (1000392000, &[F::multiDraw]),
    (1000138000, &[F::inlineUniformBlock, F::descriptorBindingInlineUniformBlockUpdateAfterBind]),
    (1000413000, &[F::maintenance4]),
    (1000470000, &[F::maintenance5]),
    (1000545000, &[F::maintenance6]),
    (1000562000, &[F::maintenance7]),
    (1000574000, &[F::maintenance8]),
    (1000584000, &[F::maintenance9]),
    (1000657000, &[F::maintenance11]),
    (1000630000, &[F::maintenance10]),
    (1000063000, &[F::shaderDrawParameters]),
    (1000082000, &[F::shaderFloat16, F::shaderInt8]),
    (1000261000, &[F::hostQueryReset]),
    (1000173000, &[F::elapsedTimerQuery]),
    (1000388000, &[F::globalPriorityQuery]),
    (1000284000, &[F::deviceMemoryReport]),
    (1000161001, &[F::shaderInputAttachmentArrayDynamicIndexing, F::shaderUniformTexelBufferArrayDynamicIndexing, F::shaderStorageTexelBufferArrayDynamicIndexing, F::shaderUniformBufferArrayNonUniformIndexing, F::shaderSampledImageArrayNonUniformIndexing, F::shaderStorageBufferArrayNonUniformIndexing, F::shaderStorageImageArrayNonUniformIndexing, F::shaderInputAttachmentArrayNonUniformIndexing, F::shaderUniformTexelBufferArrayNonUniformIndexing, F::shaderStorageTexelBufferArrayNonUniformIndexing, F::descriptorBindingUniformBufferUpdateAfterBind, F::descriptorBindingSampledImageUpdateAfterBind, F::descriptorBindingStorageImageUpdateAfterBind, F::descriptorBindingStorageBufferUpdateAfterBind, F::descriptorBindingUniformTexelBufferUpdateAfterBind, F::descriptorBindingStorageTexelBufferUpdateAfterBind, F::descriptorBindingUpdateUnusedWhilePending, F::descriptorBindingPartiallyBound, F::descriptorBindingVariableDescriptorCount, F::runtimeDescriptorArray]),
    (1000207000, &[F::timelineSemaphore]),
    (1000177000, &[F::storageBuffer8BitAccess, F::uniformAndStorageBuffer8BitAccess, F::storagePushConstant8]),
    (1000081001, &[F::conditionalRendering, F::inheritedConditionalRendering]),
    (1000211000, &[F::vulkanMemoryModel, F::vulkanMemoryModelDeviceScope, F::vulkanMemoryModelAvailabilityVisibilityChains]),
    (1000180000, &[F::shaderBufferInt64Atomics, F::shaderSharedInt64Atomics]),
    (1000260000, &[F::shaderBufferFloat32Atomics, F::shaderBufferFloat32AtomicAdd, F::shaderBufferFloat64Atomics, F::shaderBufferFloat64AtomicAdd, F::shaderSharedFloat32Atomics, F::shaderSharedFloat32AtomicAdd, F::shaderSharedFloat64Atomics, F::shaderSharedFloat64AtomicAdd, F::shaderImageFloat32Atomics, F::shaderImageFloat32AtomicAdd, F::sparseImageFloat32Atomics, F::sparseImageFloat32AtomicAdd]),
    (1000273000, &[F::shaderBufferFloat16Atomics, F::shaderBufferFloat16AtomicAdd, F::shaderBufferFloat16AtomicMinMax, F::shaderBufferFloat32AtomicMinMax, F::shaderBufferFloat64AtomicMinMax, F::shaderSharedFloat16Atomics, F::shaderSharedFloat16AtomicAdd, F::shaderSharedFloat16AtomicMinMax, F::shaderSharedFloat32AtomicMinMax, F::shaderSharedFloat64AtomicMinMax, F::shaderImageFloat32AtomicMinMax, F::sparseImageFloat32AtomicMinMax]),
    (1000190002, &[F::vertexAttributeInstanceRateDivisor, F::vertexAttributeInstanceRateZeroDivisor]),
    (1000067001, &[F::decodeModeSharedExponent]),
    (1000028000, &[F::transformFeedback, F::geometryStreams]),
    (1000166000, &[F::representativeFragmentTest]),
    (1000205002, &[F::exclusiveScissor]),
    (1000050000, &[F::cornerSampledImage]),
    (1000201000, &[F::computeDerivativeGroupQuads, F::computeDerivativeGroupLinear]),
    (1000204000, &[F::imageFootprint]),
    (1000240000, &[F::dedicatedAllocationImageAliasing]),
    (1000549000, &[F::indirectMemoryCopy, F::indirectMemoryToImageCopy]),
    (1000426000, &[F::indirectCopy]),
    (1000427000, &[F::memoryDecompression]),
    (1000164001, &[F::shadingRateImage, F::shadingRateCoarseSampleOrder]),
    (1000370000, &[F::invocationMask]),
    (1000202000, &[F::taskShader_NV, F::meshShader_NV]),
    (1000328000, &[F::taskShader_EXT, F::meshShader_EXT, F::multiviewMeshShader, F::primitiveFragmentShadingRateMeshShader, F::meshShaderQueries]),
    (1000150013, &[F::accelerationStructure, F::accelerationStructureCaptureReplay, F::accelerationStructureIndirectBuild, F::accelerationStructureHostCommands, F::descriptorBindingAccelerationStructureUpdateAfterBind]),
    (1000347000, &[F::rayTracingPipeline, F::rayTracingPipelineShaderGroupHandleCaptureReplay, F::rayTracingPipelineShaderGroupHandleCaptureReplayMixed, F::rayTracingPipelineTraceRaysIndirect, F::rayTraversalPrimitiveCulling]),
    (1000348013, &[F::rayQuery]),
    (1000386000, &[F::rayTracingMaintenance1, F::rayTracingPipelineTraceRaysIndirect2]),
    (1000218000, &[F::fragmentDensityMap, F::fragmentDensityMapDynamic, F::fragmentDensityMapNonSubsampledImages]),
    (1000332000, &[F::fragmentDensityMapDeferred]),
    (1000425000, &[F::fragmentDensityMapOffset]),
    (1000221000, &[F::scalarBlockLayout]),
    (1000253000, &[F::uniformBufferStandardLayout]),
    (1000102000, &[F::depthClipEnable]),
    (1000238000, &[F::memoryPriority]),
    (1000412000, &[F::pageableDeviceLocalMemory]),
    (1000257000, &[F::bufferDeviceAddress, F::bufferDeviceAddressCaptureReplay, F::bufferDeviceAddressMultiDevice]),
    (1000244000, &[F::bufferDeviceAddress_EXT, F::bufferDeviceAddressCaptureReplay_EXT, F::bufferDeviceAddressMultiDevice_EXT]),
    (1000108000, &[F::imagelessFramebuffer]),
    (1000066000, &[F::textureCompressionASTC_HDR]),
    (1000249000, &[F::cooperativeMatrix_NV, F::cooperativeMatrixRobustBufferAccess_NV]),
    (1000252000, &[F::ycbcrImageArrays]),
    (1000292000, &[F::presentBarrier]),
    (1000116000, &[F::performanceCounterQueryPools, F::performanceCounterMultipleQueryPools]),
    (1000250000, &[F::coverageReductionMode]),
    (1000209000, &[F::shaderIntegerFunctions2]),
    (1000181000, &[F::shaderSubgroupClock, F::shaderDeviceClock]),
    (1000265000, &[F::indexTypeUint8]),
    (1000154000, &[F::shaderSMBuiltins]),
    (1000251000, &[F::fragmentShaderSampleInterlock, F::fragmentShaderPixelInterlock, F::fragmentShaderShadingRateInterlock]),
    (1000241000, &[F::separateDepthStencilLayouts]),
    (1000356000, &[F::primitiveTopologyListRestart, F::primitiveTopologyPatchListRestart]),
    (1000269000, &[F::pipelineExecutableInfo]),
    (1000276000, &[F::shaderDemoteToHelperInvocation]),
    (1000281000, &[F::texelBufferAlignment]),
    (1000225002, &[F::subgroupSizeControl, F::computeFullSubgroups]),
    (1000259000, &[F::rectangularLines, F::bresenhamLines, F::smoothLines, F::stippledRectangularLines, F::stippledBresenhamLines, F::stippledSmoothLines]),
    (1000297000, &[F::pipelineCreationCacheControl]),
    (49, &[F::storageBuffer16BitAccess, F::uniformAndStorageBuffer16BitAccess, F::storagePushConstant16, F::storageInputOutput16, F::multiview, F::multiviewGeometryShader, F::multiviewTessellationShader, F::variablePointersStorageBuffer, F::variablePointers, F::protectedMemory, F::samplerYcbcrConversion, F::shaderDrawParameters]),
    (51, &[F::samplerMirrorClampToEdge, F::drawIndirectCount, F::storageBuffer8BitAccess, F::uniformAndStorageBuffer8BitAccess, F::storagePushConstant8, F::shaderBufferInt64Atomics, F::shaderSharedInt64Atomics, F::shaderFloat16, F::shaderInt8, F::descriptorIndexing, F::shaderInputAttachmentArrayDynamicIndexing, F::shaderUniformTexelBufferArrayDynamicIndexing, F::shaderStorageTexelBufferArrayDynamicIndexing, F::shaderUniformBufferArrayNonUniformIndexing, F::shaderSampledImageArrayNonUniformIndexing, F::shaderStorageBufferArrayNonUniformIndexing, F::shaderStorageImageArrayNonUniformIndexing, F::shaderInputAttachmentArrayNonUniformIndexing, F::shaderUniformTexelBufferArrayNonUniformIndexing, F::shaderStorageTexelBufferArrayNonUniformIndexing, F::descriptorBindingUniformBufferUpdateAfterBind, F::descriptorBindingSampledImageUpdateAfterBind, F::descriptorBindingStorageImageUpdateAfterBind, F::descriptorBindingStorageBufferUpdateAfterBind, F::descriptorBindingUniformTexelBufferUpdateAfterBind, F::descriptorBindingStorageTexelBufferUpdateAfterBind, F::descriptorBindingUpdateUnusedWhilePending, F::descriptorBindingPartiallyBound, F::descriptorBindingVariableDescriptorCount, F::runtimeDescriptorArray, F::samplerFilterMinmax, F::scalarBlockLayout, F::imagelessFramebuffer, F::uniformBufferStandardLayout, F::shaderSubgroupExtendedTypes, F::separateDepthStencilLayouts, F::hostQueryReset, F::timelineSemaphore, F::bufferDeviceAddress, F::bufferDeviceAddressCaptureReplay, F::bufferDeviceAddressMultiDevice, F::vulkanMemoryModel, F::vulkanMemoryModelDeviceScope, F::vulkanMemoryModelAvailabilityVisibilityChains, F::shaderOutputViewportIndex, F::shaderOutputLayer, F::subgroupBroadcastDynamicId]),
    (53, &[F::robustImageAccess, F::inlineUniformBlock, F::descriptorBindingInlineUniformBlockUpdateAfterBind, F::pipelineCreationCacheControl, F::privateData, F::shaderDemoteToHelperInvocation, F::shaderTerminateInvocation, F::subgroupSizeControl, F::computeFullSubgroups, F::synchronization2, F::textureCompressionASTC_HDR, F::shaderZeroInitializeWorkgroupMemory, F::dynamicRendering, F::shaderIntegerDotProduct, F::maintenance4]),
    (55, &[F::globalPriorityQuery, F::shaderSubgroupRotate, F::shaderSubgroupRotateClustered, F::shaderFloatControls2, F::shaderExpectAssume, F::rectangularLines, F::bresenhamLines, F::smoothLines, F::stippledRectangularLines, F::stippledBresenhamLines, F::stippledSmoothLines, F::vertexAttributeInstanceRateDivisor, F::vertexAttributeInstanceRateZeroDivisor, F::indexTypeUint8, F::dynamicRenderingLocalRead, F::maintenance5, F::maintenance6, F::pipelineProtectedAccess, F::pipelineRobustness, F::hostImageCopy, F::pushDescriptor]),
    (1000229000, &[F::deviceCoherentMemory]),
    (1000133000, &[F::perfCounters, F::streamingPerfCounters, F::sqThreadTracing, F::clockModes]),
    (1000287002, &[F::customBorderColors, F::customBorderColorWithoutFormat]),
    (1000411000, &[F::borderColorSwizzle, F::borderColorSwizzleFromImage]),
    (1000267000, &[F::extendedDynamicState]),
    (1000377000, &[F::extendedDynamicState2, F::extendedDynamicState2LogicOp, F::extendedDynamicState2PatchControlPoints]),
    (1000455000, &[F::extendedDynamicState3TessellationDomainOrigin, F::extendedDynamicState3DepthClampEnable, F::extendedDynamicState3PolygonMode, F::extendedDynamicState3RasterizationSamples, F::extendedDynamicState3SampleMask, F::extendedDynamicState3AlphaToCoverageEnable, F::extendedDynamicState3AlphaToOneEnable, F::extendedDynamicState3LogicOpEnable, F::extendedDynamicState3ColorBlendEnable, F::extendedDynamicState3ColorBlendEquation, F::extendedDynamicState3ColorWriteMask, F::extendedDynamicState3RasterizationStream, F::extendedDynamicState3ConservativeRasterizationMode, F::extendedDynamicState3ExtraPrimitiveOverestimationSize, F::extendedDynamicState3DepthClipEnable, F::extendedDynamicState3SampleLocationsEnable, F::extendedDynamicState3ColorBlendAdvanced, F::extendedDynamicState3ProvokingVertexMode, F::extendedDynamicState3LineRasterizationMode, F::extendedDynamicState3LineStippleEnable, F::extendedDynamicState3DepthClipNegativeOneToOne, F::extendedDynamicState3ViewportWScalingEnable, F::extendedDynamicState3ViewportSwizzle, F::extendedDynamicState3CoverageToColorEnable, F::extendedDynamicState3CoverageToColorLocation, F::extendedDynamicState3CoverageModulationMode, F::extendedDynamicState3CoverageModulationTableEnable, F::extendedDynamicState3CoverageModulationTable, F::extendedDynamicState3CoverageReductionMode, F::extendedDynamicState3RepresentativeFragmentTestEnable, F::extendedDynamicState3ShadingRateImageEnable]),
    (1000668004, &[F::extendedFlags]),
    (1000570000, &[F::partitionedAccelerationStructure]),
    (1000300000, &[F::diagnosticsConfig]),
    (1000325000, &[F::shaderZeroInitializeWorkgroupMemory]),
    (1000323000, &[F::shaderSubgroupUniformControlFlow]),
    (1000286000, &[F::robustBufferAccess2, F::robustImageAccess2, F::nullDescriptor]),
    (1000335000, &[F::robustImageAccess]),
    (1000336000, &[F::workgroupMemoryExplicitLayout, F::workgroupMemoryExplicitLayoutScalarBlockLayout, F::workgroupMemoryExplicitLayout8BitAccess, F::workgroupMemoryExplicitLayout16BitAccess]),
    (1000163000, &[F::constantAlphaColorBlendFactors, F::events, F::imageViewFormatReinterpretation, F::imageViewFormatSwizzle, F::imageView2DOn3DImage, F::multisampleArrayImage, F::mutableComparisonSamplers, F::pointPolygons, F::samplerMipLodBias, F::separateStencilMaskRef, F::shaderSampleRateInterpolationFunctions, F::tessellationIsolines, F::tessellationPointMode, F::triangleFans, F::vertexAttributeAccessBeyondStride]),
    (1000340000, &[F::formatA4R4G4B4, F::formatA4B4G4R4]),
    (1000369001, &[F::subpassShading]),
    (1000404000, &[F::clustercullingShader, F::multiviewClusterCullingShader]),
    (1000234000, &[F::shaderImageInt64Atomics, F::sparseImageInt64Atomics]),
    (1000226003, &[F::pipelineFragmentShadingRate, F::primitiveFragmentShadingRate, F::attachmentFragmentShadingRate]),
    (1000215000, &[F::shaderTerminateInvocation]),
    (1000326001, &[F::fragmentShadingRateEnums, F::supersampleFragmentShadingRates, F::noInvocationFragmentShadingRates]),
    (1000393000, &[F::image2DViewOf3D, F::sampler2DViewOf3D]),
    (1000418000, &[F::imageSlicedViewOf3D]),
    (1000524000, &[F::attachmentFeedbackLoopDynamicState]),
    (1000495000, &[F::legacyVertexAttributes]),
    (1000351000, &[F::mutableDescriptorType]),
    (1000355000, &[F::depthClipControl]),
    (1000620000, &[F::zeroInitializeDeviceMemory]),
    (1000628000, &[F::customResolve]),
    (1000572000, &[F::deviceGeneratedCommands_EXT, F::dynamicGeneratedPipelineLayout]),
    (1000582000, &[F::depthClampControl]),
    (1000352000, &[F::vertexInputDynamicState]),
    (1000371001, &[F::externalMemoryRDMA]),
    (1000558000, &[F::shaderRelaxedExtendedInstruction]),
    (1000381000, &[F::colorWriteEnable]),
    (1000314007, &[F::synchronization2]),
    (1000527000, &[F::unifiedImageLayouts, F::unifiedImageLayoutsVideo]),
    (1000270000, &[F::hostImageCopy]),
    (1000382000, &[F::primitivesGeneratedQuery, F::primitivesGeneratedQueryWithRasterizerDiscard, F::primitivesGeneratedQueryWithNonZeroStreams]),
    (1000465000, &[F::legacyDithering]),
    (1000376000, &[F::multisampledRenderToSingleSampled]),
    (1000616000, &[F::multisampledRenderToSwapchain]),
    (1000466000, &[F::pipelineProtectedAccess]),
    (1000515000, &[F::videoMaintenance1]),
    (1000586000, &[F::videoMaintenance2]),
    (1000514000, &[F::videoDecodeVP9]),
    (1000553009, &[F::videoEncodeQuantizationMap]),
    (1000598000, &[F::videoEncodeFeedback2]),
    (1000513004, &[F::videoEncodeAV1]),
    (1000278000, &[F::inheritedViewportScissor2D]),
    (1000330000, &[F::ycbcr2plane444Formats]),
    (1000254000, &[F::provokingVertexLast, F::transformFeedbackPreservesProvokingVertex]),
    (1000552004, &[F::videoEncodeIntraRefresh]),
    (1000316002, &[F::descriptorBuffer, F::descriptorBufferCaptureReplay, F::descriptorBufferImageLayoutIgnored, F::descriptorBufferPushDescriptors]),
    (1000280000, &[F::shaderIntegerDotProduct]),
    (1000203000, &[F::fragmentShaderBarycentric]),
    (1000579000, &[F::shaderFmaFloat16, F::shaderFmaFloat32, F::shaderFmaFloat64]),
    (1000327001, &[F::rayTracingMotionBlur, F::rayTracingMotionBlurPipelineTraceRaysIndirect]),
    (1000568000, &[F::rayTracingValidation]),
    (1000429008, &[F::spheres, F::linearSweptSpheres]),
    (1000344000, &[F::formatRgba10x6WithoutYCbCrSampler]),
    (1000044003, &[F::dynamicRendering]),
    (1000391000, &[F::minLod]),
    (1000342000, &[F::rasterizationOrderColorAttachmentAccess, F::rasterizationOrderDepthAttachmentAccess, F::rasterizationOrderStencilAttachmentAccess]),
    (1000430000, &[F::linearColorAttachment]),
    (1000320000, &[F::graphicsPipelineLibrary]),
    (1000483000, &[F::pipelineBinaries]),
    (1000676002, &[F::dataGraphNeuralAcceleratorStatistics]),
    (1000420000, &[F::descriptorSetHostMapping]),
    (1000451000, &[F::nestedCommandBuffer, F::nestedCommandBufferRendering, F::nestedCommandBufferSimultaneousUse]),
    (1000462000, &[F::shaderModuleIdentifier]),
    (1000338000, &[F::imageCompressionControl]),
    (1000437000, &[F::imageCompressionControlSwapchain]),
    (1000458000, &[F::subpassMergeFeedback]),
    (1000623000, &[F::micromap_KHR]),
    (1000396005, &[F::micromap_EXT, F::micromapCaptureReplay, F::micromapHostCommands]),
    (1000397000, &[F::displacementMicromap]),
    (1000372001, &[F::pipelinePropertiesIdentifier]),
    (1000321000, &[F::shaderEarlyAndLateFragmentTests]),
    (1000422000, &[F::nonSeamlessCubeMap]),
    (1000068001, &[F::pipelineRobustness]),
    (1000304000, &[F::shaderMultipleWaitQueues]),
    (1000440000, &[F::textureSampleWeighted, F::textureBoxFilter, F::textureBlockMatch]),
    (1000484000, &[F::tileProperties]),
    (1000485000, &[F::amigoProfiling]),
    (1000339000, &[F::attachmentFeedbackLoopLayout]),
    (1000354000, &[F::reportAddressBinding]),
    (1000464000, &[F::opticalFlow]),
    (1000341000, &[F::deviceFault_EXT, F::deviceFaultVendorBinary_EXT]),
    (1000573000, &[F::deviceFault_KHR, F::deviceFaultVendorBinary_KHR, F::deviceFaultReportMasked, F::deviceFaultDeviceLostOnMasked]),
    (1000498000, &[F::pipelineLibraryGroupHandles]),
    (1000497000, &[F::shaderCoreBuiltins]),
    (1000375000, &[F::frameBoundary]),
    (1000499000, &[F::dynamicRenderingUnusedAttachments]),
    (1000504000, &[F::internallySynchronizedQueues]),
    (1000275000, &[F::swapchainMaintenance1]),
    (1000283000, &[F::depthBiasControl, F::leastRepresentableValueForceUnormRepresentation, F::floatRepresentation, F::depthBiasExact]),
    (1000581000, &[F::rayTracingInvocationReorder_EXT]),
    (1000490000, &[F::rayTracingInvocationReorder_NV]),
    (1000492000, &[F::extendedSparseAddressSpace]),
    (1000488000, &[F::multiviewPerViewViewports]),
    (1000481000, &[F::rayTracingPositionFetch]),
    (1000510000, &[F::multiviewPerViewRenderAreas]),
    (1000482000, &[F::shaderObject]),
    (1000395000, &[F::shaderTileImageColorReadAccess, F::shaderTileImageDepthReadAccess, F::shaderTileImageStencilReadAccess]),
    (1000529004, &[F::screenBufferImport]),
    (1000506000, &[F::cooperativeMatrix_KHR, F::cooperativeMatrixRobustBufferAccess_KHR]),
    (1000172000, &[F::cooperativeMatrixConversion]),
    (1000134000, &[F::shaderEnqueue, F::shaderMeshEnqueue]),
    (1000476000, &[F::antiLag]),
    (1000547000, &[F::tileMemoryHeap]),
    (1000521000, &[F::cubicRangeClamp]),
    (1000520000, &[F::ycbcrDegamma]),
    (1000519001, &[F::selectableCubicWeights]),
    (1000518000, &[F::textureBlockMatch2]),
    (1000303000, &[F::imageGatherLinear, F::imageGatherExtendedModes, F::blockMatchExtendedClampToEdge]),
    (1000546000, &[F::descriptorPoolOverallocation]),
    (1000516000, &[F::perStageDescriptorSet, F::dynamicPipelineLayout]),
    (1000468000, &[F::externalFormatResolve]),
    (1000307003, &[F::cudaKernelLaunchFeatures]),
    (1000417001, &[F::schedulingControls]),
    (1000110000, &[F::relaxedLineRasterization]),
    (1000424000, &[F::renderPassStriped]),
    (1000596000, &[F::pipelineOpacityMicromap]),
    (1000434000, &[F::shaderMaximalReconvergence]),
    (1000416000, &[F::shaderSubgroupRotate, F::shaderSubgroupRotateClustered]),
    (1000544000, &[F::shaderExpectAssume]),
    (1000528000, &[F::shaderFloatControls2]),
    (1000232000, &[F::dynamicRenderingLocalRead]),
    (1000235000, &[F::shaderQuadControl]),
    (1000563000, &[F::shaderFloat16VectorAtomics]),
    (1000272000, &[F::memoryMapPlaced, F::memoryMapRangePlaced, F::memoryUnmapReserve]),
    (1000141000, &[F::shaderBFloat16Type, F::shaderBFloat16DotProduct, F::shaderBFloat16CooperativeMatrix]),
    (1000555000, &[F::shaderRawAccessChains]),
    (1000559000, &[F::commandBufferInheritance]),
    (1000575000, &[F::imageAlignmentControl]),
    (1000564000, &[F::shaderReplicatedComposites]),
    (1000361000, &[F::presentModeFifoLatestReady]),
    (1000593000, &[F::cooperativeMatrixWorkgroupScope, F::cooperativeMatrixFlexibleDimensions, F::cooperativeMatrixReductions_NV, F::cooperativeMatrixConversions_NV, F::cooperativeMatrixPerElementOperations_NV, F::cooperativeMatrixTensorAddressing, F::cooperativeMatrixBlockLoads]),
    (1000689000, &[F::cooperativeMatrixDecodeVector]),
    (1000590000, &[F::hdrVivid]),
    (1000608000, &[F::vertexAttributeRobustness]),
    (1000478000, &[F::denseGeometryFormat]),
    (1000421000, &[F::depthClampZeroOne]),
    (1000491000, &[F::cooperativeVector, F::cooperativeVectorTraining]),
    (1000309000, &[F::tileShading, F::tileShadingFragmentStage, F::tileShadingColorAttachments, F::tileShadingDepthAttachments, F::tileShadingStencilAttachments, F::tileShadingInputAttachments, F::tileShadingSampledAttachments, F::tileShadingPerTileDraw, F::tileShadingPerTileDispatch, F::tileShadingDispatchTile, F::tileShadingApron, F::tileShadingAnisotropicApron, F::tileShadingAtomicOps, F::tileShadingImageProcessing]),
    (1000611000, &[F::fragmentDensityMapLayered]),
    (1000613001, &[F::presentMetering]),
    (1000642000, &[F::shaderUniformBufferUnsizedArray]),
    (1000673000, &[F::shaderMixedFloatDotProductFloat16AccFloat32, F::shaderMixedFloatDotProductFloat16AccFloat16, F::shaderMixedFloatDotProductBFloat16Acc, F::shaderMixedFloatDotProductFloat8AccFloat32]),
    (1000678000, &[F::primitiveRestartIndex]),
    (1000609000, &[F::formatPack]),
    (1000674000, &[F::throttleHint]),
    (1000460009, &[F::tensorNonPacked, F::shaderTensorAccess, F::shaderStorageTensorArrayDynamicIndexing, F::shaderStorageTensorArrayNonUniformIndexing, F::descriptorBindingStorageTensorUpdateAfterBind, F::tensors]),
    (1000460018, &[F::descriptorBufferTensorDescriptors]),
    (1000567000, &[F::shaderFloat8, F::shaderFloat8CooperativeMatrix]),
    (1000507006, &[F::dataGraph, F::dataGraphUpdateAfterBind, F::dataGraphSpecializationConstants, F::dataGraphDescriptorBuffer, F::dataGraphShaderModule]),
    (1000637000, &[F::pipelineCacheIncrementalMode]),
    (1000629000, &[F::dataGraphModel]),
    (1000387000, &[F::shaderUntypedPointers]),
    (1000390000, &[F::videoEncodeRgbConversion]),
    (1000627000, &[F::shader64BitIndexing]),
    (1000302001, &[F::queuePerfHint]),
    (1000605000, &[F::performanceCountersByRegion]),
    (1000645001, &[F::computeOccupancyPriority]),
    (1000635000, &[F::longVector]),
    (1000288000, &[F::textureCompressionASTC_3D]),
    (1000662000, &[F::shaderSubgroupPartitioned]),
    (1000305000, &[F::shaderSplitBarrier]),
    (1000135009, &[F::descriptorHeap, F::descriptorHeapCaptureReplay]),
    (1000607000, &[F::shaderInstrumentation]),
    (1000318006, &[F::deviceAddressCommands]),
    (1000231000, &[F::shaderConstantData]),
    (1000233000, &[F::shaderAbort]),
    (1000631000, &[F::dataGraphOpticalFlow]),
    (1000687000, &[F::imageTilingControl]),
    (1000672000, &[F::shaderFloat4, F::shaderFloat6, F::shaderFloat8UnsignedE8M0, F::shaderMXInt8]),
    (1000659000, &[F::cooperativeMatrixProperties2, F::cooperativeMatrixReductions_EXT, F::cooperativeMatrixConversions_EXT, F::cooperativeMatrixPerElementOperations_EXT, F::cooperativeMatrixGetCoordinate]),
    (1000709000, &[F::bufferDeviceAddressAllocationAlignment]),
];

/// What a mandate waits on: an extension offered, or a feature.
pub enum Term {
    Extension(&'static str),
    Feature(Feature),
}

/// A feature `by` (a version or an extension) makes mandatory: one of
/// `any`, once one of `when` holds, or always when `when` is empty.
pub struct Mandate {
    pub by: &'static str,
    pub when: &'static [Term],
    pub any: &'static [Feature],
}

pub const MANDATES: &[Mandate] = &[
    Mandate { by: "VK_VERSION_1_0", when: &[], any: &[F::robustBufferAccess] },
    Mandate { by: "VK_VERSION_1_1", when: &[], any: &[F::multiview] },
    Mandate { by: "VK_VERSION_1_1", when: &[Term::Feature(F::uniformAndStorageBuffer16BitAccess)], any: &[F::storageBuffer16BitAccess] },
    Mandate { by: "VK_VERSION_1_1", when: &[Term::Extension("VK_KHR_shader_draw_parameters")], any: &[F::shaderDrawParameters] },
    Mandate { by: "VK_VERSION_1_2", when: &[], any: &[F::subgroupBroadcastDynamicId] },
    Mandate { by: "VK_VERSION_1_2", when: &[], any: &[F::imagelessFramebuffer] },
    Mandate { by: "VK_VERSION_1_2", when: &[], any: &[F::uniformBufferStandardLayout] },
    Mandate { by: "VK_VERSION_1_2", when: &[], any: &[F::shaderSubgroupExtendedTypes] },
    Mandate { by: "VK_VERSION_1_2", when: &[], any: &[F::separateDepthStencilLayouts] },
    Mandate { by: "VK_VERSION_1_2", when: &[], any: &[F::hostQueryReset] },
    Mandate { by: "VK_VERSION_1_2", when: &[], any: &[F::timelineSemaphore] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Extension("VK_KHR_sampler_mirror_clamp_to_edge")], any: &[F::samplerMirrorClampToEdge] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Extension("VK_KHR_draw_indirect_count")], any: &[F::drawIndirectCount] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::uniformAndStorageBuffer8BitAccess)], any: &[F::storageBuffer8BitAccess] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::shaderSharedInt64Atomics), Term::Feature(F::shaderBufferInt64Atomics)], any: &[F::shaderInt64] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Extension("VK_EXT_descriptor_indexing")], any: &[F::descriptorIndexing] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::shaderSampledImageArrayDynamicIndexing] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::shaderStorageBufferArrayDynamicIndexing] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::shaderUniformTexelBufferArrayDynamicIndexing] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::shaderStorageTexelBufferArrayDynamicIndexing] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::shaderSampledImageArrayNonUniformIndexing] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::shaderStorageBufferArrayNonUniformIndexing] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::shaderUniformTexelBufferArrayNonUniformIndexing] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::descriptorBindingSampledImageUpdateAfterBind] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::descriptorBindingStorageImageUpdateAfterBind] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::descriptorBindingStorageBufferUpdateAfterBind] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::descriptorBindingUniformTexelBufferUpdateAfterBind] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::descriptorBindingStorageTexelBufferUpdateAfterBind] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::descriptorBindingUpdateUnusedWhilePending] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::descriptorBindingPartiallyBound] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Feature(F::descriptorIndexing)], any: &[F::runtimeDescriptorArray] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Extension("VK_EXT_shader_viewport_index_layer")], any: &[F::shaderOutputViewportIndex] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Extension("VK_EXT_shader_viewport_index_layer")], any: &[F::shaderOutputLayer] },
    Mandate { by: "VK_VERSION_1_2", when: &[Term::Extension("VK_EXT_sampler_filter_minmax")], any: &[F::samplerFilterMinmax] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::shaderTerminateInvocation] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::shaderDemoteToHelperInvocation] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::privateData] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::pipelineCreationCacheControl] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::synchronization2] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::shaderZeroInitializeWorkgroupMemory] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::robustImageAccess] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::subgroupSizeControl] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::computeFullSubgroups] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::dynamicRendering] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::shaderIntegerDotProduct] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::maintenance4] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::vulkanMemoryModel] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::vulkanMemoryModelDeviceScope] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::inlineUniformBlock] },
    Mandate { by: "VK_VERSION_1_3", when: &[], any: &[F::bufferDeviceAddress] },
    Mandate { by: "VK_VERSION_1_3", when: &[Term::Extension("VK_EXT_descriptor_indexing"), Term::Feature(F::descriptorIndexing)], any: &[F::descriptorBindingInlineUniformBlockUpdateAfterBind] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::fullDrawIndexUint32] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::imageCubeArray] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::independentBlend] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::sampleRateShading] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::drawIndirectFirstInstance] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::depthClamp] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::depthBiasClamp] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::samplerAnisotropy] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::fragmentStoresAndAtomics] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderStorageImageExtendedFormats] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderUniformBufferArrayDynamicIndexing] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderSampledImageArrayDynamicIndexing] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderStorageBufferArrayDynamicIndexing] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderStorageImageArrayDynamicIndexing] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderImageGatherExtended] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderInt16] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::largePoints] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::samplerYcbcrConversion] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::storageBuffer16BitAccess] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::variablePointers] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::variablePointersStorageBuffer] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::samplerMirrorClampToEdge] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::scalarBlockLayout] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderUniformTexelBufferArrayDynamicIndexing] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderStorageTexelBufferArrayDynamicIndexing] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderInt8] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::storageBuffer8BitAccess] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::globalPriorityQuery] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderSubgroupRotate] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderSubgroupRotateClustered] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderFloatControls2] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::shaderExpectAssume] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::bresenhamLines] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::vertexAttributeInstanceRateDivisor] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::indexTypeUint8] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::maintenance5] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::pushDescriptor] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::dynamicRenderingLocalRead] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::maintenance6] },
    Mandate { by: "VK_VERSION_1_4", when: &[], any: &[F::pipelineRobustness] },
    Mandate { by: "VK_VERSION_1_4", when: &[Term::Feature(F::protectedMemory)], any: &[F::pipelineProtectedAccess] },
    Mandate { by: "VK_EXT_transform_feedback", when: &[], any: &[F::transformFeedback] },
    Mandate { by: "VK_KHR_dynamic_rendering", when: &[], any: &[F::dynamicRendering] },
    Mandate { by: "VK_KHR_multiview", when: &[], any: &[F::multiview] },
    Mandate { by: "VK_KHR_shader_float16_int8", when: &[], any: &[F::shaderFloat16, F::shaderInt8] },
    Mandate { by: "VK_KHR_16bit_storage", when: &[], any: &[F::storageBuffer16BitAccess] },
    Mandate { by: "VK_EXT_depth_clip_enable", when: &[], any: &[F::depthClipEnable] },
    Mandate { by: "VK_KHR_8bit_storage", when: &[], any: &[F::storageBuffer8BitAccess] },
    Mandate { by: "VK_EXT_vertex_attribute_divisor", when: &[], any: &[F::vertexAttributeInstanceRateDivisor] },
    Mandate { by: "VK_KHR_timeline_semaphore", when: &[], any: &[F::timelineSemaphore] },
    Mandate { by: "VK_EXT_scalar_block_layout", when: &[], any: &[F::scalarBlockLayout] },
    Mandate { by: "VK_EXT_subgroup_size_control", when: &[], any: &[F::subgroupSizeControl] },
    Mandate { by: "VK_EXT_subgroup_size_control", when: &[], any: &[F::computeFullSubgroups] },
    Mandate { by: "VK_AMD_device_coherent_memory", when: &[], any: &[F::deviceCoherentMemory] },
    Mandate { by: "VK_EXT_line_rasterization", when: &[], any: &[F::rectangularLines, F::bresenhamLines, F::smoothLines, F::stippledRectangularLines, F::stippledBresenhamLines, F::stippledSmoothLines] },
    Mandate { by: "VK_EXT_extended_dynamic_state", when: &[], any: &[F::extendedDynamicState] },
    Mandate { by: "VK_KHR_shader_integer_dot_product", when: &[], any: &[F::shaderIntegerDotProduct] },
    Mandate { by: "VK_EXT_robustness2", when: &[], any: &[F::robustBufferAccess2, F::robustImageAccess2, F::nullDescriptor] },
    Mandate { by: "VK_EXT_custom_border_color", when: &[], any: &[F::customBorderColors] },
    Mandate { by: "VK_EXT_private_data", when: &[], any: &[F::privateData] },
    Mandate { by: "VK_KHR_synchronization2", when: &[], any: &[F::synchronization2] },
    Mandate { by: "VK_KHR_maintenance5", when: &[], any: &[F::maintenance5] },
    Mandate { by: "VK_KHR_cooperative_matrix", when: &[], any: &[F::cooperativeMatrix_KHR] },
    Mandate { by: "VK_KHR_vertex_attribute_divisor", when: &[], any: &[F::vertexAttributeInstanceRateDivisor] },
    Mandate { by: "VK_KHR_robustness2", when: &[], any: &[F::robustBufferAccess2, F::robustImageAccess2, F::nullDescriptor] },
];

/// A format as vk.xml's `<formats>` describes it. `block_size` is the
/// bytes of one texel block, which holds `texels_per_block` texels over
/// `block_extent` (width, height, depth; 1, 1, 1 when not compressed).
/// `packed` is the bits of the word a packed format's components share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatDesc {
    pub format: VkFormat,
    pub name: &'static str,
    pub class: &'static str,
    pub block_size: u8,
    pub texels_per_block: u8,
    pub block_extent: [u8; 3],
    pub packed: Option<u8>,
    pub compressed: Option<Compression>,
    pub chroma: Option<Chroma>,
    pub components: &'static [Component],
    pub planes: &'static [Plane],
}

/// One component, in the order vk.xml lists them: a packed format's from
/// the most significant bits down, any other's in memory order. `bits` is
/// `None` for a compressed format; `plane` is the plane that holds it in
/// a multi-planar format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Component {
    pub name: ComponentName,
    pub bits: Option<u8>,
    pub numeric_format: NumericFormat,
    pub plane: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentName {
    R,
    G,
    B,
    A,
    D,
    S,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericFormat {
    Unorm,
    Snorm,
    Uscaled,
    Sscaled,
    Uint,
    Sint,
    Ufloat,
    Sfloat,
    Srgb,
    Sfixed5,
    Bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    Bc,
    Etc2,
    Eac,
    AstcLdr,
    AstcHdr,
    Pvrtc,
}

/// Chroma subsampling: 4:2:0, 4:2:2 or 4:4:4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chroma {
    C420,
    C422,
    C444,
}

/// A plane of a multi-planar format: its extent is the image's divided
/// by the divisors, and its texels are laid out as `compatible`'s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plane {
    pub index: u8,
    pub width_divisor: u8,
    pub height_divisor: u8,
    pub compatible: VkFormat,
}

pub const FORMATS: &[FormatDesc] = &[
    FormatDesc { format: 1, name: "VK_FORMAT_R4G4_UNORM_PACK8", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(8), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 2, name: "VK_FORMAT_R4G4B4A4_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 3, name: "VK_FORMAT_B4G4R4A4_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 4, name: "VK_FORMAT_R5G6B5_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(6), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 5, name: "VK_FORMAT_B5G6R5_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(6), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 6, name: "VK_FORMAT_R5G5B5A1_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: Some(1), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 7, name: "VK_FORMAT_B5G5R5A1_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: Some(1), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 8, name: "VK_FORMAT_A1R5G5B5_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(1), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 9, name: "VK_FORMAT_R8_UNORM", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 10, name: "VK_FORMAT_R8_SNORM", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 11, name: "VK_FORMAT_R8_USCALED", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 12, name: "VK_FORMAT_R8_SSCALED", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 13, name: "VK_FORMAT_R8_UINT", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 14, name: "VK_FORMAT_R8_SINT", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 15, name: "VK_FORMAT_R8_SRGB", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 16, name: "VK_FORMAT_R8G8_UNORM", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 17, name: "VK_FORMAT_R8G8_SNORM", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 18, name: "VK_FORMAT_R8G8_USCALED", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 19, name: "VK_FORMAT_R8G8_SSCALED", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 20, name: "VK_FORMAT_R8G8_UINT", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 21, name: "VK_FORMAT_R8G8_SINT", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 22, name: "VK_FORMAT_R8G8_SRGB", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 23, name: "VK_FORMAT_R8G8B8_UNORM", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 24, name: "VK_FORMAT_R8G8B8_SNORM", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 25, name: "VK_FORMAT_R8G8B8_USCALED", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 26, name: "VK_FORMAT_R8G8B8_SSCALED", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 27, name: "VK_FORMAT_R8G8B8_UINT", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 28, name: "VK_FORMAT_R8G8B8_SINT", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 29, name: "VK_FORMAT_R8G8B8_SRGB", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 30, name: "VK_FORMAT_B8G8R8_UNORM", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 31, name: "VK_FORMAT_B8G8R8_SNORM", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 32, name: "VK_FORMAT_B8G8R8_USCALED", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 33, name: "VK_FORMAT_B8G8R8_SSCALED", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 34, name: "VK_FORMAT_B8G8R8_UINT", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 35, name: "VK_FORMAT_B8G8R8_SINT", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 36, name: "VK_FORMAT_B8G8R8_SRGB", class: "24-bit", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 37, name: "VK_FORMAT_R8G8B8A8_UNORM", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 38, name: "VK_FORMAT_R8G8B8A8_SNORM", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 39, name: "VK_FORMAT_R8G8B8A8_USCALED", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 40, name: "VK_FORMAT_R8G8B8A8_SSCALED", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 41, name: "VK_FORMAT_R8G8B8A8_UINT", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 42, name: "VK_FORMAT_R8G8B8A8_SINT", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 43, name: "VK_FORMAT_R8G8B8A8_SRGB", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 44, name: "VK_FORMAT_B8G8R8A8_UNORM", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 45, name: "VK_FORMAT_B8G8R8A8_SNORM", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 46, name: "VK_FORMAT_B8G8R8A8_USCALED", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 47, name: "VK_FORMAT_B8G8R8A8_SSCALED", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 48, name: "VK_FORMAT_B8G8R8A8_UINT", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 49, name: "VK_FORMAT_B8G8R8A8_SINT", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 50, name: "VK_FORMAT_B8G8R8A8_SRGB", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 51, name: "VK_FORMAT_A8B8G8R8_UNORM_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 52, name: "VK_FORMAT_A8B8G8R8_SNORM_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 53, name: "VK_FORMAT_A8B8G8R8_USCALED_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 54, name: "VK_FORMAT_A8B8G8R8_SSCALED_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 55, name: "VK_FORMAT_A8B8G8R8_UINT_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 56, name: "VK_FORMAT_A8B8G8R8_SINT_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 57, name: "VK_FORMAT_A8B8G8R8_SRGB_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 58, name: "VK_FORMAT_A2R10G10B10_UNORM_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 59, name: "VK_FORMAT_A2R10G10B10_SNORM_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 60, name: "VK_FORMAT_A2R10G10B10_USCALED_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 61, name: "VK_FORMAT_A2R10G10B10_SSCALED_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 62, name: "VK_FORMAT_A2R10G10B10_UINT_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 63, name: "VK_FORMAT_A2R10G10B10_SINT_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 64, name: "VK_FORMAT_A2B10G10R10_UNORM_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 65, name: "VK_FORMAT_A2B10G10R10_SNORM_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 66, name: "VK_FORMAT_A2B10G10R10_USCALED_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 67, name: "VK_FORMAT_A2B10G10R10_SSCALED_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 68, name: "VK_FORMAT_A2B10G10R10_UINT_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 69, name: "VK_FORMAT_A2B10G10R10_SINT_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(2), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 70, name: "VK_FORMAT_R16_UNORM", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 71, name: "VK_FORMAT_R16_SNORM", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 72, name: "VK_FORMAT_R16_USCALED", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 73, name: "VK_FORMAT_R16_SSCALED", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 74, name: "VK_FORMAT_R16_UINT", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 75, name: "VK_FORMAT_R16_SINT", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 76, name: "VK_FORMAT_R16_SFLOAT", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 77, name: "VK_FORMAT_R16G16_UNORM", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 78, name: "VK_FORMAT_R16G16_SNORM", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 79, name: "VK_FORMAT_R16G16_USCALED", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 80, name: "VK_FORMAT_R16G16_SSCALED", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 81, name: "VK_FORMAT_R16G16_UINT", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 82, name: "VK_FORMAT_R16G16_SINT", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 83, name: "VK_FORMAT_R16G16_SFLOAT", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 84, name: "VK_FORMAT_R16G16B16_UNORM", class: "48-bit", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 85, name: "VK_FORMAT_R16G16B16_SNORM", class: "48-bit", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 86, name: "VK_FORMAT_R16G16B16_USCALED", class: "48-bit", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 87, name: "VK_FORMAT_R16G16B16_SSCALED", class: "48-bit", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 88, name: "VK_FORMAT_R16G16B16_UINT", class: "48-bit", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 89, name: "VK_FORMAT_R16G16B16_SINT", class: "48-bit", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 90, name: "VK_FORMAT_R16G16B16_SFLOAT", class: "48-bit", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 91, name: "VK_FORMAT_R16G16B16A16_UNORM", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 92, name: "VK_FORMAT_R16G16B16A16_SNORM", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::A, bits: Some(16), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 93, name: "VK_FORMAT_R16G16B16A16_USCALED", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Uscaled, plane: None }, Component { name: ComponentName::A, bits: Some(16), numeric_format: NumericFormat::Uscaled, plane: None }], planes: &[] },
    FormatDesc { format: 94, name: "VK_FORMAT_R16G16B16A16_SSCALED", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Sscaled, plane: None }, Component { name: ComponentName::A, bits: Some(16), numeric_format: NumericFormat::Sscaled, plane: None }], planes: &[] },
    FormatDesc { format: 95, name: "VK_FORMAT_R16G16B16A16_UINT", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::A, bits: Some(16), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 96, name: "VK_FORMAT_R16G16B16A16_SINT", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::A, bits: Some(16), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 97, name: "VK_FORMAT_R16G16B16A16_SFLOAT", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 98, name: "VK_FORMAT_R32_UINT", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 99, name: "VK_FORMAT_R32_SINT", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 100, name: "VK_FORMAT_R32_SFLOAT", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 101, name: "VK_FORMAT_R32G32_UINT", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(32), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 102, name: "VK_FORMAT_R32G32_SINT", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(32), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 103, name: "VK_FORMAT_R32G32_SFLOAT", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 104, name: "VK_FORMAT_R32G32B32_UINT", class: "96-bit", block_size: 12, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(32), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(32), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 105, name: "VK_FORMAT_R32G32B32_SINT", class: "96-bit", block_size: 12, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(32), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(32), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 106, name: "VK_FORMAT_R32G32B32_SFLOAT", class: "96-bit", block_size: 12, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 107, name: "VK_FORMAT_R32G32B32A32_UINT", class: "128-bit", block_size: 16, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(32), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(32), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::A, bits: Some(32), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 108, name: "VK_FORMAT_R32G32B32A32_SINT", class: "128-bit", block_size: 16, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(32), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(32), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::A, bits: Some(32), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 109, name: "VK_FORMAT_R32G32B32A32_SFLOAT", class: "128-bit", block_size: 16, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 110, name: "VK_FORMAT_R64_UINT", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 111, name: "VK_FORMAT_R64_SINT", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 112, name: "VK_FORMAT_R64_SFLOAT", class: "64-bit", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 113, name: "VK_FORMAT_R64G64_UINT", class: "128-bit", block_size: 16, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(64), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 114, name: "VK_FORMAT_R64G64_SINT", class: "128-bit", block_size: 16, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(64), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 115, name: "VK_FORMAT_R64G64_SFLOAT", class: "128-bit", block_size: 16, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: Some(64), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 116, name: "VK_FORMAT_R64G64B64_UINT", class: "192-bit", block_size: 24, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(64), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(64), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 117, name: "VK_FORMAT_R64G64B64_SINT", class: "192-bit", block_size: 24, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(64), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(64), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 118, name: "VK_FORMAT_R64G64B64_SFLOAT", class: "192-bit", block_size: 24, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: Some(64), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: Some(64), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 119, name: "VK_FORMAT_R64G64B64A64_UINT", class: "256-bit", block_size: 32, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(64), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(64), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::A, bits: Some(64), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 120, name: "VK_FORMAT_R64G64B64A64_SINT", class: "256-bit", block_size: 32, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::G, bits: Some(64), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::B, bits: Some(64), numeric_format: NumericFormat::Sint, plane: None }, Component { name: ComponentName::A, bits: Some(64), numeric_format: NumericFormat::Sint, plane: None }], planes: &[] },
    FormatDesc { format: 121, name: "VK_FORMAT_R64G64B64A64_SFLOAT", class: "256-bit", block_size: 32, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(64), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: Some(64), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: Some(64), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: Some(64), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 122, name: "VK_FORMAT_B10G11R11_UFLOAT_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Ufloat, plane: None }, Component { name: ComponentName::G, bits: Some(11), numeric_format: NumericFormat::Ufloat, plane: None }, Component { name: ComponentName::R, bits: Some(11), numeric_format: NumericFormat::Ufloat, plane: None }], planes: &[] },
    FormatDesc { format: 123, name: "VK_FORMAT_E5B9G9R9_UFLOAT_PACK32", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::B, bits: Some(9), numeric_format: NumericFormat::Ufloat, plane: None }, Component { name: ComponentName::G, bits: Some(9), numeric_format: NumericFormat::Ufloat, plane: None }, Component { name: ComponentName::R, bits: Some(9), numeric_format: NumericFormat::Ufloat, plane: None }], planes: &[] },
    FormatDesc { format: 124, name: "VK_FORMAT_D16_UNORM", class: "D16", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::D, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 125, name: "VK_FORMAT_X8_D24_UNORM_PACK32", class: "D24", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(32), compressed: None, chroma: None, components: &[Component { name: ComponentName::D, bits: Some(24), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 126, name: "VK_FORMAT_D32_SFLOAT", class: "D32", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::D, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 127, name: "VK_FORMAT_S8_UINT", class: "S8", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::S, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 128, name: "VK_FORMAT_D16_UNORM_S8_UINT", class: "D16S8", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::D, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::S, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 129, name: "VK_FORMAT_D24_UNORM_S8_UINT", class: "D24S8", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::D, bits: Some(24), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::S, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 130, name: "VK_FORMAT_D32_SFLOAT_S8_UINT", class: "D32S8", block_size: 5, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::D, bits: Some(32), numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::S, bits: Some(8), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 131, name: "VK_FORMAT_BC1_RGB_UNORM_BLOCK", class: "BC1_RGB", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 132, name: "VK_FORMAT_BC1_RGB_SRGB_BLOCK", class: "BC1_RGB", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 133, name: "VK_FORMAT_BC1_RGBA_UNORM_BLOCK", class: "BC1_RGBA", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 134, name: "VK_FORMAT_BC1_RGBA_SRGB_BLOCK", class: "BC1_RGBA", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 135, name: "VK_FORMAT_BC2_UNORM_BLOCK", class: "BC2", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 136, name: "VK_FORMAT_BC2_SRGB_BLOCK", class: "BC2", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 137, name: "VK_FORMAT_BC3_UNORM_BLOCK", class: "BC3", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 138, name: "VK_FORMAT_BC3_SRGB_BLOCK", class: "BC3", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 139, name: "VK_FORMAT_BC4_UNORM_BLOCK", class: "BC4", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 140, name: "VK_FORMAT_BC4_SNORM_BLOCK", class: "BC4", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 141, name: "VK_FORMAT_BC5_UNORM_BLOCK", class: "BC5", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 142, name: "VK_FORMAT_BC5_SNORM_BLOCK", class: "BC5", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 143, name: "VK_FORMAT_BC6H_UFLOAT_BLOCK", class: "BC6H", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Ufloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Ufloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Ufloat, plane: None }], planes: &[] },
    FormatDesc { format: 144, name: "VK_FORMAT_BC6H_SFLOAT_BLOCK", class: "BC6H", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 145, name: "VK_FORMAT_BC7_UNORM_BLOCK", class: "BC7", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 146, name: "VK_FORMAT_BC7_SRGB_BLOCK", class: "BC7", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Bc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 147, name: "VK_FORMAT_ETC2_R8G8B8_UNORM_BLOCK", class: "ETC2_RGB", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Etc2), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 148, name: "VK_FORMAT_ETC2_R8G8B8_SRGB_BLOCK", class: "ETC2_RGB", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Etc2), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 149, name: "VK_FORMAT_ETC2_R8G8B8A1_UNORM_BLOCK", class: "ETC2_RGBA", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Etc2), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 150, name: "VK_FORMAT_ETC2_R8G8B8A1_SRGB_BLOCK", class: "ETC2_RGBA", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Etc2), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 151, name: "VK_FORMAT_ETC2_R8G8B8A8_UNORM_BLOCK", class: "ETC2_EAC_RGBA", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Etc2), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 152, name: "VK_FORMAT_ETC2_R8G8B8A8_SRGB_BLOCK", class: "ETC2_EAC_RGBA", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Etc2), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 153, name: "VK_FORMAT_EAC_R11_UNORM_BLOCK", class: "EAC_R", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Eac), chroma: None, components: &[Component { name: ComponentName::R, bits: Some(11), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 154, name: "VK_FORMAT_EAC_R11_SNORM_BLOCK", class: "EAC_R", block_size: 8, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Eac), chroma: None, components: &[Component { name: ComponentName::R, bits: Some(11), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 155, name: "VK_FORMAT_EAC_R11G11_UNORM_BLOCK", class: "EAC_RG", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Eac), chroma: None, components: &[Component { name: ComponentName::R, bits: Some(11), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(11), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 156, name: "VK_FORMAT_EAC_R11G11_SNORM_BLOCK", class: "EAC_RG", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Eac), chroma: None, components: &[Component { name: ComponentName::R, bits: Some(11), numeric_format: NumericFormat::Snorm, plane: None }, Component { name: ComponentName::G, bits: Some(11), numeric_format: NumericFormat::Snorm, plane: None }], planes: &[] },
    FormatDesc { format: 157, name: "VK_FORMAT_ASTC_4x4_UNORM_BLOCK", class: "ASTC_4x4", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 158, name: "VK_FORMAT_ASTC_4x4_SRGB_BLOCK", class: "ASTC_4x4", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 159, name: "VK_FORMAT_ASTC_5x4_UNORM_BLOCK", class: "ASTC_5x4", block_size: 16, texels_per_block: 20, block_extent: [5, 4, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 160, name: "VK_FORMAT_ASTC_5x4_SRGB_BLOCK", class: "ASTC_5x4", block_size: 16, texels_per_block: 20, block_extent: [5, 4, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 161, name: "VK_FORMAT_ASTC_5x5_UNORM_BLOCK", class: "ASTC_5x5", block_size: 16, texels_per_block: 25, block_extent: [5, 5, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 162, name: "VK_FORMAT_ASTC_5x5_SRGB_BLOCK", class: "ASTC_5x5", block_size: 16, texels_per_block: 25, block_extent: [5, 5, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 163, name: "VK_FORMAT_ASTC_6x5_UNORM_BLOCK", class: "ASTC_6x5", block_size: 16, texels_per_block: 30, block_extent: [6, 5, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 164, name: "VK_FORMAT_ASTC_6x5_SRGB_BLOCK", class: "ASTC_6x5", block_size: 16, texels_per_block: 30, block_extent: [6, 5, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 165, name: "VK_FORMAT_ASTC_6x6_UNORM_BLOCK", class: "ASTC_6x6", block_size: 16, texels_per_block: 36, block_extent: [6, 6, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 166, name: "VK_FORMAT_ASTC_6x6_SRGB_BLOCK", class: "ASTC_6x6", block_size: 16, texels_per_block: 36, block_extent: [6, 6, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 167, name: "VK_FORMAT_ASTC_8x5_UNORM_BLOCK", class: "ASTC_8x5", block_size: 16, texels_per_block: 40, block_extent: [8, 5, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 168, name: "VK_FORMAT_ASTC_8x5_SRGB_BLOCK", class: "ASTC_8x5", block_size: 16, texels_per_block: 40, block_extent: [8, 5, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 169, name: "VK_FORMAT_ASTC_8x6_UNORM_BLOCK", class: "ASTC_8x6", block_size: 16, texels_per_block: 48, block_extent: [8, 6, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 170, name: "VK_FORMAT_ASTC_8x6_SRGB_BLOCK", class: "ASTC_8x6", block_size: 16, texels_per_block: 48, block_extent: [8, 6, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 171, name: "VK_FORMAT_ASTC_8x8_UNORM_BLOCK", class: "ASTC_8x8", block_size: 16, texels_per_block: 64, block_extent: [8, 8, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 172, name: "VK_FORMAT_ASTC_8x8_SRGB_BLOCK", class: "ASTC_8x8", block_size: 16, texels_per_block: 64, block_extent: [8, 8, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 173, name: "VK_FORMAT_ASTC_10x5_UNORM_BLOCK", class: "ASTC_10x5", block_size: 16, texels_per_block: 50, block_extent: [10, 5, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 174, name: "VK_FORMAT_ASTC_10x5_SRGB_BLOCK", class: "ASTC_10x5", block_size: 16, texels_per_block: 50, block_extent: [10, 5, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 175, name: "VK_FORMAT_ASTC_10x6_UNORM_BLOCK", class: "ASTC_10x6", block_size: 16, texels_per_block: 60, block_extent: [10, 6, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 176, name: "VK_FORMAT_ASTC_10x6_SRGB_BLOCK", class: "ASTC_10x6", block_size: 16, texels_per_block: 60, block_extent: [10, 6, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 177, name: "VK_FORMAT_ASTC_10x8_UNORM_BLOCK", class: "ASTC_10x8", block_size: 16, texels_per_block: 80, block_extent: [10, 8, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 178, name: "VK_FORMAT_ASTC_10x8_SRGB_BLOCK", class: "ASTC_10x8", block_size: 16, texels_per_block: 80, block_extent: [10, 8, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 179, name: "VK_FORMAT_ASTC_10x10_UNORM_BLOCK", class: "ASTC_10x10", block_size: 16, texels_per_block: 100, block_extent: [10, 10, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 180, name: "VK_FORMAT_ASTC_10x10_SRGB_BLOCK", class: "ASTC_10x10", block_size: 16, texels_per_block: 100, block_extent: [10, 10, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 181, name: "VK_FORMAT_ASTC_12x10_UNORM_BLOCK", class: "ASTC_12x10", block_size: 16, texels_per_block: 120, block_extent: [12, 10, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 182, name: "VK_FORMAT_ASTC_12x10_SRGB_BLOCK", class: "ASTC_12x10", block_size: 16, texels_per_block: 120, block_extent: [12, 10, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 183, name: "VK_FORMAT_ASTC_12x12_UNORM_BLOCK", class: "ASTC_12x12", block_size: 16, texels_per_block: 144, block_extent: [12, 12, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 184, name: "VK_FORMAT_ASTC_12x12_SRGB_BLOCK", class: "ASTC_12x12", block_size: 16, texels_per_block: 144, block_extent: [12, 12, 1], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000054000, name: "VK_FORMAT_PVRTC1_2BPP_UNORM_BLOCK_IMG", class: "PVRTC1_2BPP", block_size: 8, texels_per_block: 1, block_extent: [8, 4, 1], packed: None, compressed: Some(Compression::Pvrtc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000054001, name: "VK_FORMAT_PVRTC1_4BPP_UNORM_BLOCK_IMG", class: "PVRTC1_4BPP", block_size: 8, texels_per_block: 1, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Pvrtc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000054002, name: "VK_FORMAT_PVRTC2_2BPP_UNORM_BLOCK_IMG", class: "PVRTC2_2BPP", block_size: 8, texels_per_block: 1, block_extent: [8, 4, 1], packed: None, compressed: Some(Compression::Pvrtc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000054003, name: "VK_FORMAT_PVRTC2_4BPP_UNORM_BLOCK_IMG", class: "PVRTC2_4BPP", block_size: 8, texels_per_block: 1, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Pvrtc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000054004, name: "VK_FORMAT_PVRTC1_2BPP_SRGB_BLOCK_IMG", class: "PVRTC1_2BPP", block_size: 8, texels_per_block: 1, block_extent: [8, 4, 1], packed: None, compressed: Some(Compression::Pvrtc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000054005, name: "VK_FORMAT_PVRTC1_4BPP_SRGB_BLOCK_IMG", class: "PVRTC1_4BPP", block_size: 8, texels_per_block: 1, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Pvrtc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000054006, name: "VK_FORMAT_PVRTC2_2BPP_SRGB_BLOCK_IMG", class: "PVRTC2_2BPP", block_size: 8, texels_per_block: 1, block_extent: [8, 4, 1], packed: None, compressed: Some(Compression::Pvrtc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000054007, name: "VK_FORMAT_PVRTC2_4BPP_SRGB_BLOCK_IMG", class: "PVRTC2_4BPP", block_size: 8, texels_per_block: 1, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::Pvrtc), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000066000, name: "VK_FORMAT_ASTC_4x4_SFLOAT_BLOCK", class: "ASTC_4x4", block_size: 16, texels_per_block: 16, block_extent: [4, 4, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066001, name: "VK_FORMAT_ASTC_5x4_SFLOAT_BLOCK", class: "ASTC_5x4", block_size: 16, texels_per_block: 20, block_extent: [5, 4, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066002, name: "VK_FORMAT_ASTC_5x5_SFLOAT_BLOCK", class: "ASTC_5x5", block_size: 16, texels_per_block: 25, block_extent: [5, 5, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066003, name: "VK_FORMAT_ASTC_6x5_SFLOAT_BLOCK", class: "ASTC_6x5", block_size: 16, texels_per_block: 30, block_extent: [6, 5, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066004, name: "VK_FORMAT_ASTC_6x6_SFLOAT_BLOCK", class: "ASTC_6x6", block_size: 16, texels_per_block: 36, block_extent: [6, 6, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066005, name: "VK_FORMAT_ASTC_8x5_SFLOAT_BLOCK", class: "ASTC_8x5", block_size: 16, texels_per_block: 40, block_extent: [8, 5, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066006, name: "VK_FORMAT_ASTC_8x6_SFLOAT_BLOCK", class: "ASTC_8x6", block_size: 16, texels_per_block: 48, block_extent: [8, 6, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066007, name: "VK_FORMAT_ASTC_8x8_SFLOAT_BLOCK", class: "ASTC_8x8", block_size: 16, texels_per_block: 64, block_extent: [8, 8, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066008, name: "VK_FORMAT_ASTC_10x5_SFLOAT_BLOCK", class: "ASTC_10x5", block_size: 16, texels_per_block: 50, block_extent: [10, 5, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066009, name: "VK_FORMAT_ASTC_10x6_SFLOAT_BLOCK", class: "ASTC_10x6", block_size: 16, texels_per_block: 60, block_extent: [10, 6, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066010, name: "VK_FORMAT_ASTC_10x8_SFLOAT_BLOCK", class: "ASTC_10x8", block_size: 16, texels_per_block: 80, block_extent: [10, 8, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066011, name: "VK_FORMAT_ASTC_10x10_SFLOAT_BLOCK", class: "ASTC_10x10", block_size: 16, texels_per_block: 100, block_extent: [10, 10, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066012, name: "VK_FORMAT_ASTC_12x10_SFLOAT_BLOCK", class: "ASTC_12x10", block_size: 16, texels_per_block: 120, block_extent: [12, 10, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000066013, name: "VK_FORMAT_ASTC_12x12_SFLOAT_BLOCK", class: "ASTC_12x12", block_size: 16, texels_per_block: 144, block_extent: [12, 12, 1], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000156000, name: "VK_FORMAT_G8B8G8R8_422_UNORM", class: "32-bit G8B8G8R8", block_size: 4, texels_per_block: 1, block_extent: [2, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156001, name: "VK_FORMAT_B8G8R8G8_422_UNORM", class: "32-bit B8G8R8G8", block_size: 4, texels_per_block: 1, block_extent: [2, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156002, name: "VK_FORMAT_G8_B8_R8_3PLANE_420_UNORM", class: "8-bit 3-plane 420", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C420), components: &[Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 9 }, Plane { index: 1, width_divisor: 2, height_divisor: 2, compatible: 9 }, Plane { index: 2, width_divisor: 2, height_divisor: 2, compatible: 9 }] },
    FormatDesc { format: 1000156003, name: "VK_FORMAT_G8_B8R8_2PLANE_420_UNORM", class: "8-bit 2-plane 420", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C420), components: &[Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 9 }, Plane { index: 1, width_divisor: 2, height_divisor: 2, compatible: 16 }] },
    FormatDesc { format: 1000156004, name: "VK_FORMAT_G8_B8_R8_3PLANE_422_UNORM", class: "8-bit 3-plane 422", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 9 }, Plane { index: 1, width_divisor: 2, height_divisor: 1, compatible: 9 }, Plane { index: 2, width_divisor: 2, height_divisor: 1, compatible: 9 }] },
    FormatDesc { format: 1000156005, name: "VK_FORMAT_G8_B8R8_2PLANE_422_UNORM", class: "8-bit 2-plane 422", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 9 }, Plane { index: 1, width_divisor: 2, height_divisor: 1, compatible: 16 }] },
    FormatDesc { format: 1000156006, name: "VK_FORMAT_G8_B8_R8_3PLANE_444_UNORM", class: "8-bit 3-plane 444", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C444), components: &[Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 9 }, Plane { index: 1, width_divisor: 1, height_divisor: 1, compatible: 9 }, Plane { index: 2, width_divisor: 1, height_divisor: 1, compatible: 9 }] },
    FormatDesc { format: 1000156007, name: "VK_FORMAT_R10X6_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156008, name: "VK_FORMAT_R10X6G10X6_UNORM_2PACK16", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156009, name: "VK_FORMAT_R10X6G10X6B10X6A10X6_UNORM_4PACK16", class: "64-bit R10G10B10A10", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C444), components: &[Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156010, name: "VK_FORMAT_G10X6B10X6G10X6R10X6_422_UNORM_4PACK16", class: "64-bit G10B10G10R10", block_size: 8, texels_per_block: 1, block_extent: [2, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156011, name: "VK_FORMAT_B10X6G10X6R10X6G10X6_422_UNORM_4PACK16", class: "64-bit B10G10R10G10", block_size: 8, texels_per_block: 1, block_extent: [2, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156012, name: "VK_FORMAT_G10X6_B10X6_R10X6_3PLANE_420_UNORM_3PACK16", class: "10-bit 3-plane 420", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C420), components: &[Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156007 }, Plane { index: 1, width_divisor: 2, height_divisor: 2, compatible: 1000156007 }, Plane { index: 2, width_divisor: 2, height_divisor: 2, compatible: 1000156007 }] },
    FormatDesc { format: 1000156013, name: "VK_FORMAT_G10X6_B10X6R10X6_2PLANE_420_UNORM_3PACK16", class: "10-bit 2-plane 420", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C420), components: &[Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156007 }, Plane { index: 1, width_divisor: 2, height_divisor: 2, compatible: 1000156008 }] },
    FormatDesc { format: 1000156014, name: "VK_FORMAT_G10X6_B10X6_R10X6_3PLANE_422_UNORM_3PACK16", class: "10-bit 3-plane 422", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156007 }, Plane { index: 1, width_divisor: 2, height_divisor: 1, compatible: 1000156007 }, Plane { index: 2, width_divisor: 2, height_divisor: 1, compatible: 1000156007 }] },
    FormatDesc { format: 1000156015, name: "VK_FORMAT_G10X6_B10X6R10X6_2PLANE_422_UNORM_3PACK16", class: "10-bit 2-plane 422", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156007 }, Plane { index: 1, width_divisor: 2, height_divisor: 1, compatible: 1000156008 }] },
    FormatDesc { format: 1000156016, name: "VK_FORMAT_G10X6_B10X6_R10X6_3PLANE_444_UNORM_3PACK16", class: "10-bit 3-plane 444", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C444), components: &[Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156007 }, Plane { index: 1, width_divisor: 1, height_divisor: 1, compatible: 1000156007 }, Plane { index: 2, width_divisor: 1, height_divisor: 1, compatible: 1000156007 }] },
    FormatDesc { format: 1000156017, name: "VK_FORMAT_R12X4_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156018, name: "VK_FORMAT_R12X4G12X4_UNORM_2PACK16", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156019, name: "VK_FORMAT_R12X4G12X4B12X4A12X4_UNORM_4PACK16", class: "64-bit R12G12B12A12", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C444), components: &[Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156020, name: "VK_FORMAT_G12X4B12X4G12X4R12X4_422_UNORM_4PACK16", class: "64-bit G12B12G12R12", block_size: 8, texels_per_block: 1, block_extent: [2, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156021, name: "VK_FORMAT_B12X4G12X4R12X4G12X4_422_UNORM_4PACK16", class: "64-bit B12G12R12G12", block_size: 8, texels_per_block: 1, block_extent: [2, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::B, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156022, name: "VK_FORMAT_G12X4_B12X4_R12X4_3PLANE_420_UNORM_3PACK16", class: "12-bit 3-plane 420", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C420), components: &[Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156017 }, Plane { index: 1, width_divisor: 2, height_divisor: 2, compatible: 1000156017 }, Plane { index: 2, width_divisor: 2, height_divisor: 2, compatible: 1000156017 }] },
    FormatDesc { format: 1000156023, name: "VK_FORMAT_G12X4_B12X4R12X4_2PLANE_420_UNORM_3PACK16", class: "12-bit 2-plane 420", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C420), components: &[Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156017 }, Plane { index: 1, width_divisor: 2, height_divisor: 2, compatible: 1000156018 }] },
    FormatDesc { format: 1000156024, name: "VK_FORMAT_G12X4_B12X4_R12X4_3PLANE_422_UNORM_3PACK16", class: "12-bit 3-plane 422", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156017 }, Plane { index: 1, width_divisor: 2, height_divisor: 1, compatible: 1000156017 }, Plane { index: 2, width_divisor: 2, height_divisor: 1, compatible: 1000156017 }] },
    FormatDesc { format: 1000156025, name: "VK_FORMAT_G12X4_B12X4R12X4_2PLANE_422_UNORM_3PACK16", class: "12-bit 2-plane 422", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156017 }, Plane { index: 1, width_divisor: 2, height_divisor: 1, compatible: 1000156018 }] },
    FormatDesc { format: 1000156026, name: "VK_FORMAT_G12X4_B12X4_R12X4_3PLANE_444_UNORM_3PACK16", class: "12-bit 3-plane 444", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C444), components: &[Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156017 }, Plane { index: 1, width_divisor: 1, height_divisor: 1, compatible: 1000156017 }, Plane { index: 2, width_divisor: 1, height_divisor: 1, compatible: 1000156017 }] },
    FormatDesc { format: 1000156027, name: "VK_FORMAT_G16B16G16R16_422_UNORM", class: "64-bit G16B16G16R16", block_size: 8, texels_per_block: 1, block_extent: [2, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156028, name: "VK_FORMAT_B16G16R16G16_422_UNORM", class: "64-bit B16G16R16G16", block_size: 8, texels_per_block: 1, block_extent: [2, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000156029, name: "VK_FORMAT_G16_B16_R16_3PLANE_420_UNORM", class: "16-bit 3-plane 420", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C420), components: &[Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 70 }, Plane { index: 1, width_divisor: 2, height_divisor: 2, compatible: 70 }, Plane { index: 2, width_divisor: 2, height_divisor: 2, compatible: 70 }] },
    FormatDesc { format: 1000156030, name: "VK_FORMAT_G16_B16R16_2PLANE_420_UNORM", class: "16-bit 2-plane 420", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C420), components: &[Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 70 }, Plane { index: 1, width_divisor: 2, height_divisor: 2, compatible: 77 }] },
    FormatDesc { format: 1000156031, name: "VK_FORMAT_G16_B16_R16_3PLANE_422_UNORM", class: "16-bit 3-plane 422", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 70 }, Plane { index: 1, width_divisor: 2, height_divisor: 1, compatible: 70 }, Plane { index: 2, width_divisor: 2, height_divisor: 1, compatible: 70 }] },
    FormatDesc { format: 1000156032, name: "VK_FORMAT_G16_B16R16_2PLANE_422_UNORM", class: "16-bit 2-plane 422", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 70 }, Plane { index: 1, width_divisor: 2, height_divisor: 1, compatible: 77 }] },
    FormatDesc { format: 1000156033, name: "VK_FORMAT_G16_B16_R16_3PLANE_444_UNORM", class: "16-bit 3-plane 444", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C444), components: &[Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(2) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 70 }, Plane { index: 1, width_divisor: 1, height_divisor: 1, compatible: 70 }, Plane { index: 2, width_divisor: 1, height_divisor: 1, compatible: 70 }] },
    FormatDesc { format: 1000288000, name: "VK_FORMAT_ASTC_3x3x3_UNORM_BLOCK_EXT", class: "ASTC_3x3x3", block_size: 16, texels_per_block: 27, block_extent: [3, 3, 3], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000288001, name: "VK_FORMAT_ASTC_3x3x3_SRGB_BLOCK_EXT", class: "ASTC_3x3x3", block_size: 16, texels_per_block: 27, block_extent: [3, 3, 3], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 1000288002, name: "VK_FORMAT_ASTC_3x3x3_SFLOAT_BLOCK_EXT", class: "ASTC_3x3x3", block_size: 16, texels_per_block: 27, block_extent: [3, 3, 3], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000288003, name: "VK_FORMAT_ASTC_4x3x3_UNORM_BLOCK_EXT", class: "ASTC_4x3x3", block_size: 16, texels_per_block: 36, block_extent: [4, 3, 3], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000288004, name: "VK_FORMAT_ASTC_4x3x3_SRGB_BLOCK_EXT", class: "ASTC_4x3x3", block_size: 16, texels_per_block: 36, block_extent: [4, 3, 3], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 1000288005, name: "VK_FORMAT_ASTC_4x3x3_SFLOAT_BLOCK_EXT", class: "ASTC_4x3x3", block_size: 16, texels_per_block: 36, block_extent: [4, 3, 3], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000288006, name: "VK_FORMAT_ASTC_4x4x3_UNORM_BLOCK_EXT", class: "ASTC_4x4x3", block_size: 16, texels_per_block: 48, block_extent: [4, 4, 3], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000288007, name: "VK_FORMAT_ASTC_4x4x3_SRGB_BLOCK_EXT", class: "ASTC_4x4x3", block_size: 16, texels_per_block: 48, block_extent: [4, 4, 3], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 1000288008, name: "VK_FORMAT_ASTC_4x4x3_SFLOAT_BLOCK_EXT", class: "ASTC_4x4x3", block_size: 16, texels_per_block: 48, block_extent: [4, 4, 3], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000288009, name: "VK_FORMAT_ASTC_4x4x4_UNORM_BLOCK_EXT", class: "ASTC_4x4x4", block_size: 16, texels_per_block: 64, block_extent: [4, 4, 4], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000288010, name: "VK_FORMAT_ASTC_4x4x4_SRGB_BLOCK_EXT", class: "ASTC_4x4x4", block_size: 16, texels_per_block: 64, block_extent: [4, 4, 4], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 1000288011, name: "VK_FORMAT_ASTC_4x4x4_SFLOAT_BLOCK_EXT", class: "ASTC_4x4x4", block_size: 16, texels_per_block: 64, block_extent: [4, 4, 4], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000288012, name: "VK_FORMAT_ASTC_5x4x4_UNORM_BLOCK_EXT", class: "ASTC_5x4x4", block_size: 16, texels_per_block: 80, block_extent: [5, 4, 4], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000288013, name: "VK_FORMAT_ASTC_5x4x4_SRGB_BLOCK_EXT", class: "ASTC_5x4x4", block_size: 16, texels_per_block: 80, block_extent: [5, 4, 4], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 1000288014, name: "VK_FORMAT_ASTC_5x4x4_SFLOAT_BLOCK_EXT", class: "ASTC_5x4x4", block_size: 16, texels_per_block: 80, block_extent: [5, 4, 4], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000288015, name: "VK_FORMAT_ASTC_5x5x4_UNORM_BLOCK_EXT", class: "ASTC_5x5x4", block_size: 16, texels_per_block: 100, block_extent: [5, 5, 4], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000288016, name: "VK_FORMAT_ASTC_5x5x4_SRGB_BLOCK_EXT", class: "ASTC_5x5x4", block_size: 16, texels_per_block: 100, block_extent: [5, 5, 4], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 1000288017, name: "VK_FORMAT_ASTC_5x5x4_SFLOAT_BLOCK_EXT", class: "ASTC_5x5x4", block_size: 16, texels_per_block: 100, block_extent: [5, 5, 4], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000288018, name: "VK_FORMAT_ASTC_5x5x5_UNORM_BLOCK_EXT", class: "ASTC_5x5x5", block_size: 16, texels_per_block: 125, block_extent: [5, 5, 5], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000288019, name: "VK_FORMAT_ASTC_5x5x5_SRGB_BLOCK_EXT", class: "ASTC_5x5x5", block_size: 16, texels_per_block: 125, block_extent: [5, 5, 5], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 1000288020, name: "VK_FORMAT_ASTC_5x5x5_SFLOAT_BLOCK_EXT", class: "ASTC_5x5x5", block_size: 16, texels_per_block: 125, block_extent: [5, 5, 5], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000288021, name: "VK_FORMAT_ASTC_6x5x5_UNORM_BLOCK_EXT", class: "ASTC_6x5x5", block_size: 16, texels_per_block: 150, block_extent: [6, 5, 5], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000288022, name: "VK_FORMAT_ASTC_6x5x5_SRGB_BLOCK_EXT", class: "ASTC_6x5x5", block_size: 16, texels_per_block: 150, block_extent: [6, 5, 5], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 1000288023, name: "VK_FORMAT_ASTC_6x5x5_SFLOAT_BLOCK_EXT", class: "ASTC_6x5x5", block_size: 16, texels_per_block: 150, block_extent: [6, 5, 5], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000288024, name: "VK_FORMAT_ASTC_6x6x5_UNORM_BLOCK_EXT", class: "ASTC_6x6x5", block_size: 16, texels_per_block: 180, block_extent: [6, 6, 5], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000288025, name: "VK_FORMAT_ASTC_6x6x5_SRGB_BLOCK_EXT", class: "ASTC_6x6x5", block_size: 16, texels_per_block: 180, block_extent: [6, 6, 5], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 1000288026, name: "VK_FORMAT_ASTC_6x6x5_SFLOAT_BLOCK_EXT", class: "ASTC_6x6x5", block_size: 16, texels_per_block: 180, block_extent: [6, 6, 5], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000288027, name: "VK_FORMAT_ASTC_6x6x6_UNORM_BLOCK_EXT", class: "ASTC_6x6x6", block_size: 16, texels_per_block: 216, block_extent: [6, 6, 6], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000288028, name: "VK_FORMAT_ASTC_6x6x6_SRGB_BLOCK_EXT", class: "ASTC_6x6x6", block_size: 16, texels_per_block: 216, block_extent: [6, 6, 6], packed: None, compressed: Some(Compression::AstcLdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Srgb, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Srgb, plane: None }], planes: &[] },
    FormatDesc { format: 1000288029, name: "VK_FORMAT_ASTC_6x6x6_SFLOAT_BLOCK_EXT", class: "ASTC_6x6x6", block_size: 16, texels_per_block: 216, block_extent: [6, 6, 6], packed: None, compressed: Some(Compression::AstcHdr), chroma: None, components: &[Component { name: ComponentName::R, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::G, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::B, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }, Component { name: ComponentName::A, bits: None, numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000330000, name: "VK_FORMAT_G8_B8R8_2PLANE_444_UNORM", class: "8-bit 2-plane 444", block_size: 3, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C444), components: &[Component { name: ComponentName::G, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 9 }, Plane { index: 1, width_divisor: 1, height_divisor: 1, compatible: 16 }] },
    FormatDesc { format: 1000330001, name: "VK_FORMAT_G10X6_B10X6R10X6_2PLANE_444_UNORM_3PACK16", class: "10-bit 2-plane 444", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C444), components: &[Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156007 }, Plane { index: 1, width_divisor: 1, height_divisor: 1, compatible: 1000156008 }] },
    FormatDesc { format: 1000330002, name: "VK_FORMAT_G12X4_B12X4R12X4_2PLANE_444_UNORM_3PACK16", class: "12-bit 2-plane 444", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C444), components: &[Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000156017 }, Plane { index: 1, width_divisor: 1, height_divisor: 1, compatible: 1000156018 }] },
    FormatDesc { format: 1000330003, name: "VK_FORMAT_G16_B16R16_2PLANE_444_UNORM", class: "16-bit 2-plane 444", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: Some(Chroma::C444), components: &[Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 70 }, Plane { index: 1, width_divisor: 1, height_divisor: 1, compatible: 77 }] },
    FormatDesc { format: 1000340000, name: "VK_FORMAT_A4R4G4B4_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000340001, name: "VK_FORMAT_A4B4G4R4_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(4), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000460000, name: "VK_FORMAT_R8_BOOL_ARM", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Bool, plane: None }], planes: &[] },
    FormatDesc { format: 1000460001, name: "VK_FORMAT_R16_SFLOAT_FPENCODING_BFLOAT16_ARM", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000460002, name: "VK_FORMAT_R8_SFLOAT_FPENCODING_FLOAT8E4M3_ARM", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000460003, name: "VK_FORMAT_R8_SFLOAT_FPENCODING_FLOAT8E5M2_ARM", class: "8-bit", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(8), numeric_format: NumericFormat::Sfloat, plane: None }], planes: &[] },
    FormatDesc { format: 1000464000, name: "VK_FORMAT_R16G16_SFIXED5_NV", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(16), numeric_format: NumericFormat::Sfixed5, plane: None }, Component { name: ComponentName::G, bits: Some(16), numeric_format: NumericFormat::Sfixed5, plane: None }], planes: &[] },
    FormatDesc { format: 1000470000, name: "VK_FORMAT_A1B5G5R5_UNORM_PACK16", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(1), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::R, bits: Some(5), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000470001, name: "VK_FORMAT_A8_UNORM", class: "8-bit alpha", block_size: 1, texels_per_block: 1, block_extent: [1, 1, 1], packed: None, compressed: None, chroma: None, components: &[Component { name: ComponentName::A, bits: Some(8), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000609000, name: "VK_FORMAT_R10X6_UINT_PACK16_ARM", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 1000609001, name: "VK_FORMAT_R10X6G10X6_UINT_2PACK16_ARM", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 1000609002, name: "VK_FORMAT_R10X6G10X6B10X6A10X6_UINT_4PACK16_ARM", class: "64-bit R10G10B10A10", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::A, bits: Some(10), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 1000609003, name: "VK_FORMAT_R12X4_UINT_PACK16_ARM", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 1000609004, name: "VK_FORMAT_R12X4G12X4_UINT_2PACK16_ARM", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 1000609005, name: "VK_FORMAT_R12X4G12X4B12X4A12X4_UINT_4PACK16_ARM", class: "64-bit R12G12B12A12", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(12), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(12), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(12), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::A, bits: Some(12), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 1000609006, name: "VK_FORMAT_R14X2_UINT_PACK16_ARM", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(14), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 1000609007, name: "VK_FORMAT_R14X2G14X2_UINT_2PACK16_ARM", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(14), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(14), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 1000609008, name: "VK_FORMAT_R14X2G14X2B14X2A14X2_UINT_4PACK16_ARM", class: "64-bit R14G14B14A14", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(14), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::G, bits: Some(14), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::B, bits: Some(14), numeric_format: NumericFormat::Uint, plane: None }, Component { name: ComponentName::A, bits: Some(14), numeric_format: NumericFormat::Uint, plane: None }], planes: &[] },
    FormatDesc { format: 1000609009, name: "VK_FORMAT_R14X2_UNORM_PACK16_ARM", class: "16-bit", block_size: 2, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000609010, name: "VK_FORMAT_R14X2G14X2_UNORM_2PACK16_ARM", class: "32-bit", block_size: 4, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000609011, name: "VK_FORMAT_R14X2G14X2B14X2A14X2_UNORM_4PACK16_ARM", class: "64-bit R14G14B14A14", block_size: 8, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: None, components: &[Component { name: ComponentName::R, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::G, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::B, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: None }, Component { name: ComponentName::A, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: None }], planes: &[] },
    FormatDesc { format: 1000609012, name: "VK_FORMAT_G14X2_B14X2R14X2_2PLANE_420_UNORM_3PACK16_ARM", class: "14-bit 2-plane 420", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C420), components: &[Component { name: ComponentName::G, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000609009 }, Plane { index: 1, width_divisor: 2, height_divisor: 2, compatible: 1000609010 }] },
    FormatDesc { format: 1000609013, name: "VK_FORMAT_G14X2_B14X2R14X2_2PLANE_422_UNORM_3PACK16_ARM", class: "14-bit 2-plane 422", block_size: 6, texels_per_block: 1, block_extent: [1, 1, 1], packed: Some(16), compressed: None, chroma: Some(Chroma::C422), components: &[Component { name: ComponentName::G, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: Some(0) }, Component { name: ComponentName::B, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: Some(1) }, Component { name: ComponentName::R, bits: Some(14), numeric_format: NumericFormat::Unorm, plane: Some(1) }], planes: &[Plane { index: 0, width_divisor: 1, height_divisor: 1, compatible: 1000609009 }, Plane { index: 1, width_divisor: 2, height_divisor: 1, compatible: 1000609010 }] },
];

pub fn format_desc(f: VkFormat) -> Option<&'static FormatDesc> {
    FORMATS
        .binary_search_by_key(&f, |d| d.format)
        .ok()
        .map(|i| &FORMATS[i])
}

const _: () = assert!(size_of::<VkBaseOutStructure>() == 16);
const _: () = assert!(offset_of!(VkBaseOutStructure, sType) == 0);
const _: () = assert!(offset_of!(VkBaseOutStructure, pNext) == 8);
const _: () = assert!(size_of::<VkApplicationInfo>() == 48);
const _: () = assert!(offset_of!(VkApplicationInfo, sType) == 0);
const _: () = assert!(offset_of!(VkApplicationInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkApplicationInfo, pApplicationName) == 16);
const _: () = assert!(offset_of!(VkApplicationInfo, applicationVersion) == 24);
const _: () = assert!(offset_of!(VkApplicationInfo, pEngineName) == 32);
const _: () = assert!(offset_of!(VkApplicationInfo, engineVersion) == 40);
const _: () = assert!(offset_of!(VkApplicationInfo, apiVersion) == 44);
const _: () = assert!(size_of::<VkInstanceCreateInfo>() == 64);
const _: () = assert!(offset_of!(VkInstanceCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkInstanceCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkInstanceCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkInstanceCreateInfo, pApplicationInfo) == 24);
const _: () = assert!(offset_of!(VkInstanceCreateInfo, enabledLayerCount) == 32);
const _: () = assert!(offset_of!(VkInstanceCreateInfo, ppEnabledLayerNames) == 40);
const _: () = assert!(offset_of!(VkInstanceCreateInfo, enabledExtensionCount) == 48);
const _: () = assert!(offset_of!(VkInstanceCreateInfo, ppEnabledExtensionNames) == 56);
const _: () = assert!(size_of::<VkAllocationCallbacks>() == 48);
const _: () = assert!(offset_of!(VkAllocationCallbacks, pUserData) == 0);
const _: () = assert!(offset_of!(VkAllocationCallbacks, pfnAllocation) == 8);
const _: () = assert!(offset_of!(VkAllocationCallbacks, pfnReallocation) == 16);
const _: () = assert!(offset_of!(VkAllocationCallbacks, pfnFree) == 24);
const _: () = assert!(offset_of!(VkAllocationCallbacks, pfnInternalAllocation) == 32);
const _: () = assert!(offset_of!(VkAllocationCallbacks, pfnInternalFree) == 40);
const _: () = assert!(size_of::<VkExtensionProperties>() == 260);
const _: () = assert!(offset_of!(VkExtensionProperties, extensionName) == 0);
const _: () = assert!(offset_of!(VkExtensionProperties, specVersion) == 256);
const _: () = assert!(size_of::<VkPhysicalDeviceLimits>() == 504);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxImageDimension1D) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxImageDimension2D) == 4);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxImageDimension3D) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxImageDimensionCube) == 12);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxImageArrayLayers) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTexelBufferElements) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxUniformBufferRange) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxStorageBufferRange) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxPushConstantsSize) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxMemoryAllocationCount) == 36);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxSamplerAllocationCount) == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, bufferImageGranularity) == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, sparseAddressSpaceSize) == 56);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxBoundDescriptorSets) == 64);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxPerStageDescriptorSamplers) == 68);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxPerStageDescriptorUniformBuffers) == 72);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxPerStageDescriptorStorageBuffers) == 76);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxPerStageDescriptorSampledImages) == 80);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxPerStageDescriptorStorageImages) == 84);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxPerStageDescriptorInputAttachments) == 88);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxPerStageResources) == 92);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxDescriptorSetSamplers) == 96);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxDescriptorSetUniformBuffers) == 100);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxDescriptorSetUniformBuffersDynamic) == 104);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxDescriptorSetStorageBuffers) == 108);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxDescriptorSetStorageBuffersDynamic) == 112);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxDescriptorSetSampledImages) == 116);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxDescriptorSetStorageImages) == 120);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxDescriptorSetInputAttachments) == 124);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxVertexInputAttributes) == 128);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxVertexInputBindings) == 132);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxVertexInputAttributeOffset) == 136);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxVertexInputBindingStride) == 140);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxVertexOutputComponents) == 144);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTessellationGenerationLevel) == 148);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTessellationPatchSize) == 152);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTessellationControlPerVertexInputComponents) == 156);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTessellationControlPerVertexOutputComponents) == 160);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTessellationControlPerPatchOutputComponents) == 164);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTessellationControlTotalOutputComponents) == 168);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTessellationEvaluationInputComponents) == 172);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTessellationEvaluationOutputComponents) == 176);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxGeometryShaderInvocations) == 180);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxGeometryInputComponents) == 184);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxGeometryOutputComponents) == 188);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxGeometryOutputVertices) == 192);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxGeometryTotalOutputComponents) == 196);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxFragmentInputComponents) == 200);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxFragmentOutputAttachments) == 204);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxFragmentDualSrcAttachments) == 208);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxFragmentCombinedOutputResources) == 212);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxComputeSharedMemorySize) == 216);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxComputeWorkGroupCount) == 220);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxComputeWorkGroupInvocations) == 232);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxComputeWorkGroupSize) == 236);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, subPixelPrecisionBits) == 248);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, subTexelPrecisionBits) == 252);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, mipmapPrecisionBits) == 256);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxDrawIndexedIndexValue) == 260);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxDrawIndirectCount) == 264);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxSamplerLodBias) == 268);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxSamplerAnisotropy) == 272);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxViewports) == 276);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxViewportDimensions) == 280);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, viewportBoundsRange) == 288);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, viewportSubPixelBits) == 296);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, minMemoryMapAlignment) == 304);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, minTexelBufferOffsetAlignment) == 312);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, minUniformBufferOffsetAlignment) == 320);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, minStorageBufferOffsetAlignment) == 328);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, minTexelOffset) == 336);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTexelOffset) == 340);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, minTexelGatherOffset) == 344);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxTexelGatherOffset) == 348);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, minInterpolationOffset) == 352);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxInterpolationOffset) == 356);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, subPixelInterpolationOffsetBits) == 360);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxFramebufferWidth) == 364);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxFramebufferHeight) == 368);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxFramebufferLayers) == 372);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, framebufferColorSampleCounts) == 376);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, framebufferDepthSampleCounts) == 380);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, framebufferStencilSampleCounts) == 384);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, framebufferNoAttachmentsSampleCounts) == 388);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxColorAttachments) == 392);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, sampledImageColorSampleCounts) == 396);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, sampledImageIntegerSampleCounts) == 400);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, sampledImageDepthSampleCounts) == 404);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, sampledImageStencilSampleCounts) == 408);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, storageImageSampleCounts) == 412);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxSampleMaskWords) == 416);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, timestampComputeAndGraphics) == 420);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, timestampPeriod) == 424);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxClipDistances) == 428);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxCullDistances) == 432);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, maxCombinedClipAndCullDistances) == 436);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, discreteQueuePriorities) == 440);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, pointSizeRange) == 444);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, lineWidthRange) == 452);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, pointSizeGranularity) == 460);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, lineWidthGranularity) == 464);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, strictLines) == 468);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, standardSampleLocations) == 472);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, optimalBufferCopyOffsetAlignment) == 480);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, optimalBufferCopyRowPitchAlignment) == 488);
const _: () = assert!(offset_of!(VkPhysicalDeviceLimits, nonCoherentAtomSize) == 496);
const _: () = assert!(size_of::<VkPhysicalDeviceSparseProperties>() == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseProperties, residencyStandard2DBlockShape) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseProperties, residencyStandard2DMultisampleBlockShape) == 4);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseProperties, residencyStandard3DBlockShape) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseProperties, residencyAlignedMipSize) == 12);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseProperties, residencyNonResidentStrict) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceProperties>() == 824);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties, apiVersion) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties, driverVersion) == 4);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties, vendorID) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties, deviceID) == 12);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties, deviceType) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties, deviceName) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties, pipelineCacheUUID) == 276);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties, limits) == 296);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties, sparseProperties) == 800);
const _: () = assert!(size_of::<VkPhysicalDeviceProperties2>() == 840);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties2, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties2, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceProperties2, properties) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceFeatures>() == 220);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, robustBufferAccess) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, fullDrawIndexUint32) == 4);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, imageCubeArray) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, independentBlend) == 12);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, geometryShader) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, tessellationShader) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, sampleRateShading) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, dualSrcBlend) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, logicOp) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, multiDrawIndirect) == 36);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, drawIndirectFirstInstance) == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, depthClamp) == 44);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, depthBiasClamp) == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, fillModeNonSolid) == 52);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, depthBounds) == 56);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, wideLines) == 60);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, largePoints) == 64);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, alphaToOne) == 68);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, multiViewport) == 72);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, samplerAnisotropy) == 76);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, textureCompressionETC2) == 80);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, textureCompressionASTC_LDR) == 84);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, textureCompressionBC) == 88);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, occlusionQueryPrecise) == 92);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, pipelineStatisticsQuery) == 96);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, vertexPipelineStoresAndAtomics) == 100);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, fragmentStoresAndAtomics) == 104);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderTessellationAndGeometryPointSize) == 108);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderImageGatherExtended) == 112);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderStorageImageExtendedFormats) == 116);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderStorageImageMultisample) == 120);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderStorageImageReadWithoutFormat) == 124);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderStorageImageWriteWithoutFormat) == 128);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderUniformBufferArrayDynamicIndexing) == 132);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderSampledImageArrayDynamicIndexing) == 136);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderStorageBufferArrayDynamicIndexing) == 140);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderStorageImageArrayDynamicIndexing) == 144);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderClipDistance) == 148);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderCullDistance) == 152);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderFloat64) == 156);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderInt64) == 160);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderInt16) == 164);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderResourceResidency) == 168);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, shaderResourceMinLod) == 172);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, sparseBinding) == 176);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, sparseResidencyBuffer) == 180);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, sparseResidencyImage2D) == 184);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, sparseResidencyImage3D) == 188);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, sparseResidency2Samples) == 192);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, sparseResidency4Samples) == 196);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, sparseResidency8Samples) == 200);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, sparseResidency16Samples) == 204);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, sparseResidencyAliased) == 208);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, variableMultisampleRate) == 212);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures, inheritedQueries) == 216);
const _: () = assert!(size_of::<VkPhysicalDeviceFeatures2>() == 240);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures2, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures2, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceFeatures2, features) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceGroupProperties>() == 288);
const _: () = assert!(offset_of!(VkPhysicalDeviceGroupProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceGroupProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceGroupProperties, physicalDeviceCount) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceGroupProperties, physicalDevices) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceGroupProperties, subsetAllocation) == 280);
const _: () = assert!(size_of::<VkFormatProperties2>() == 32);
const _: () = assert!(offset_of!(VkFormatProperties2, sType) == 0);
const _: () = assert!(offset_of!(VkFormatProperties2, pNext) == 8);
const _: () = assert!(offset_of!(VkFormatProperties2, formatProperties) == 16);
const _: () = assert!(size_of::<VkFormatProperties3>() == 40);
const _: () = assert!(offset_of!(VkFormatProperties3, sType) == 0);
const _: () = assert!(offset_of!(VkFormatProperties3, pNext) == 8);
const _: () = assert!(offset_of!(VkFormatProperties3, linearTilingFeatures) == 16);
const _: () = assert!(offset_of!(VkFormatProperties3, optimalTilingFeatures) == 24);
const _: () = assert!(offset_of!(VkFormatProperties3, bufferFeatures) == 32);
const _: () = assert!(size_of::<VkPhysicalDeviceImageFormatInfo2>() == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageFormatInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageFormatInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageFormatInfo2, format) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageFormatInfo2, type_) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageFormatInfo2, tiling) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageFormatInfo2, usage) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageFormatInfo2, flags) == 32);
const _: () = assert!(size_of::<VkImageFormatProperties2>() == 48);
const _: () = assert!(offset_of!(VkImageFormatProperties2, sType) == 0);
const _: () = assert!(offset_of!(VkImageFormatProperties2, pNext) == 8);
const _: () = assert!(offset_of!(VkImageFormatProperties2, imageFormatProperties) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceSparseImageFormatInfo2>() == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseImageFormatInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseImageFormatInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseImageFormatInfo2, format) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseImageFormatInfo2, type_) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseImageFormatInfo2, samples) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseImageFormatInfo2, usage) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceSparseImageFormatInfo2, tiling) == 32);
const _: () = assert!(size_of::<VkSparseImageFormatProperties2>() == 40);
const _: () = assert!(offset_of!(VkSparseImageFormatProperties2, sType) == 0);
const _: () = assert!(offset_of!(VkSparseImageFormatProperties2, pNext) == 8);
const _: () = assert!(offset_of!(VkSparseImageFormatProperties2, properties) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceExternalBufferInfo>() == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalBufferInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalBufferInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalBufferInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalBufferInfo, usage) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalBufferInfo, handleType) == 24);
const _: () = assert!(size_of::<VkExternalBufferProperties>() == 32);
const _: () = assert!(offset_of!(VkExternalBufferProperties, sType) == 0);
const _: () = assert!(offset_of!(VkExternalBufferProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkExternalBufferProperties, externalMemoryProperties) == 16);
const _: () = assert!(size_of::<VkExternalMemoryProperties>() == 12);
const _: () = assert!(offset_of!(VkExternalMemoryProperties, externalMemoryFeatures) == 0);
const _: () = assert!(offset_of!(VkExternalMemoryProperties, exportFromImportedHandleTypes) == 4);
const _: () = assert!(offset_of!(VkExternalMemoryProperties, compatibleHandleTypes) == 8);
const _: () = assert!(size_of::<VkPhysicalDeviceExternalFenceInfo>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalFenceInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalFenceInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalFenceInfo, handleType) == 16);
const _: () = assert!(size_of::<VkExternalFenceProperties>() == 32);
const _: () = assert!(offset_of!(VkExternalFenceProperties, sType) == 0);
const _: () = assert!(offset_of!(VkExternalFenceProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkExternalFenceProperties, exportFromImportedHandleTypes) == 16);
const _: () = assert!(offset_of!(VkExternalFenceProperties, compatibleHandleTypes) == 20);
const _: () = assert!(offset_of!(VkExternalFenceProperties, externalFenceFeatures) == 24);
const _: () = assert!(size_of::<VkPhysicalDeviceExternalSemaphoreInfo>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalSemaphoreInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalSemaphoreInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalSemaphoreInfo, handleType) == 16);
const _: () = assert!(size_of::<VkExternalSemaphoreProperties>() == 32);
const _: () = assert!(offset_of!(VkExternalSemaphoreProperties, sType) == 0);
const _: () = assert!(offset_of!(VkExternalSemaphoreProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkExternalSemaphoreProperties, exportFromImportedHandleTypes) == 16);
const _: () = assert!(offset_of!(VkExternalSemaphoreProperties, compatibleHandleTypes) == 20);
const _: () = assert!(offset_of!(VkExternalSemaphoreProperties, externalSemaphoreFeatures) == 24);
const _: () = assert!(size_of::<VkDeviceQueueInfo2>() == 32);
const _: () = assert!(offset_of!(VkDeviceQueueInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkDeviceQueueInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkDeviceQueueInfo2, flags) == 16);
const _: () = assert!(offset_of!(VkDeviceQueueInfo2, queueFamilyIndex) == 20);
const _: () = assert!(offset_of!(VkDeviceQueueInfo2, queueIndex) == 24);
const _: () = assert!(size_of::<VkImageMemoryRequirementsInfo2>() == 24);
const _: () = assert!(offset_of!(VkImageMemoryRequirementsInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkImageMemoryRequirementsInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkImageMemoryRequirementsInfo2, image) == 16);
const _: () = assert!(size_of::<VkBindImageMemoryInfo>() == 40);
const _: () = assert!(offset_of!(VkBindImageMemoryInfo, sType) == 0);
const _: () = assert!(offset_of!(VkBindImageMemoryInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkBindImageMemoryInfo, image) == 16);
const _: () = assert!(offset_of!(VkBindImageMemoryInfo, memory) == 24);
const _: () = assert!(offset_of!(VkBindImageMemoryInfo, memoryOffset) == 32);
const _: () = assert!(size_of::<VkImageSparseMemoryRequirementsInfo2>() == 24);
const _: () = assert!(offset_of!(VkImageSparseMemoryRequirementsInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkImageSparseMemoryRequirementsInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkImageSparseMemoryRequirementsInfo2, image) == 16);
const _: () = assert!(size_of::<VkSparseImageMemoryRequirements2>() == 64);
const _: () = assert!(offset_of!(VkSparseImageMemoryRequirements2, sType) == 0);
const _: () = assert!(offset_of!(VkSparseImageMemoryRequirements2, pNext) == 8);
const _: () = assert!(offset_of!(VkSparseImageMemoryRequirements2, memoryRequirements) == 16);
const _: () = assert!(size_of::<VkSparseImageMemoryRequirements>() == 48);
const _: () = assert!(offset_of!(VkSparseImageMemoryRequirements, formatProperties) == 0);
const _: () = assert!(offset_of!(VkSparseImageMemoryRequirements, imageMipTailFirstLod) == 20);
const _: () = assert!(offset_of!(VkSparseImageMemoryRequirements, imageMipTailSize) == 24);
const _: () = assert!(offset_of!(VkSparseImageMemoryRequirements, imageMipTailOffset) == 32);
const _: () = assert!(offset_of!(VkSparseImageMemoryRequirements, imageMipTailStride) == 40);
const _: () = assert!(size_of::<VkDescriptorSetLayoutSupport>() == 24);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutSupport, sType) == 0);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutSupport, pNext) == 8);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutSupport, supported) == 16);
const _: () = assert!(size_of::<VkDescriptorUpdateTemplateCreateInfo>() == 72);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateCreateInfo, descriptorUpdateEntryCount) == 20);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateCreateInfo, pDescriptorUpdateEntries) == 24);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateCreateInfo, templateType) == 32);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateCreateInfo, descriptorSetLayout) == 40);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateCreateInfo, pipelineBindPoint) == 48);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateCreateInfo, pipelineLayout) == 56);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateCreateInfo, set) == 64);
const _: () = assert!(size_of::<VkDescriptorUpdateTemplateEntry>() == 32);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateEntry, dstBinding) == 0);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateEntry, dstArrayElement) == 4);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateEntry, descriptorCount) == 8);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateEntry, descriptorType) == 12);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateEntry, offset) == 16);
const _: () = assert!(offset_of!(VkDescriptorUpdateTemplateEntry, stride) == 24);
const _: () = assert!(size_of::<VkSamplerYcbcrConversionCreateInfo>() == 64);
const _: () = assert!(offset_of!(VkSamplerYcbcrConversionCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSamplerYcbcrConversionCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkSamplerYcbcrConversionCreateInfo, format) == 16);
const _: () = assert!(offset_of!(VkSamplerYcbcrConversionCreateInfo, ycbcrModel) == 20);
const _: () = assert!(offset_of!(VkSamplerYcbcrConversionCreateInfo, ycbcrRange) == 24);
const _: () = assert!(offset_of!(VkSamplerYcbcrConversionCreateInfo, components) == 28);
const _: () = assert!(offset_of!(VkSamplerYcbcrConversionCreateInfo, xChromaOffset) == 44);
const _: () = assert!(offset_of!(VkSamplerYcbcrConversionCreateInfo, yChromaOffset) == 48);
const _: () = assert!(offset_of!(VkSamplerYcbcrConversionCreateInfo, chromaFilter) == 52);
const _: () = assert!(offset_of!(VkSamplerYcbcrConversionCreateInfo, forceExplicitReconstruction) == 56);
const _: () = assert!(size_of::<VkRenderPassCreateInfo2>() == 80);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, flags) == 16);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, attachmentCount) == 20);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, pAttachments) == 24);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, subpassCount) == 32);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, pSubpasses) == 40);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, dependencyCount) == 48);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, pDependencies) == 56);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, correlatedViewMaskCount) == 64);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo2, pCorrelatedViewMasks) == 72);
const _: () = assert!(size_of::<VkAttachmentDescription2>() == 56);
const _: () = assert!(offset_of!(VkAttachmentDescription2, sType) == 0);
const _: () = assert!(offset_of!(VkAttachmentDescription2, pNext) == 8);
const _: () = assert!(offset_of!(VkAttachmentDescription2, flags) == 16);
const _: () = assert!(offset_of!(VkAttachmentDescription2, format) == 20);
const _: () = assert!(offset_of!(VkAttachmentDescription2, samples) == 24);
const _: () = assert!(offset_of!(VkAttachmentDescription2, loadOp) == 28);
const _: () = assert!(offset_of!(VkAttachmentDescription2, storeOp) == 32);
const _: () = assert!(offset_of!(VkAttachmentDescription2, stencilLoadOp) == 36);
const _: () = assert!(offset_of!(VkAttachmentDescription2, stencilStoreOp) == 40);
const _: () = assert!(offset_of!(VkAttachmentDescription2, initialLayout) == 44);
const _: () = assert!(offset_of!(VkAttachmentDescription2, finalLayout) == 48);
const _: () = assert!(size_of::<VkSubpassDescription2>() == 88);
const _: () = assert!(offset_of!(VkSubpassDescription2, sType) == 0);
const _: () = assert!(offset_of!(VkSubpassDescription2, pNext) == 8);
const _: () = assert!(offset_of!(VkSubpassDescription2, flags) == 16);
const _: () = assert!(offset_of!(VkSubpassDescription2, pipelineBindPoint) == 20);
const _: () = assert!(offset_of!(VkSubpassDescription2, viewMask) == 24);
const _: () = assert!(offset_of!(VkSubpassDescription2, inputAttachmentCount) == 28);
const _: () = assert!(offset_of!(VkSubpassDescription2, pInputAttachments) == 32);
const _: () = assert!(offset_of!(VkSubpassDescription2, colorAttachmentCount) == 40);
const _: () = assert!(offset_of!(VkSubpassDescription2, pColorAttachments) == 48);
const _: () = assert!(offset_of!(VkSubpassDescription2, pResolveAttachments) == 56);
const _: () = assert!(offset_of!(VkSubpassDescription2, pDepthStencilAttachment) == 64);
const _: () = assert!(offset_of!(VkSubpassDescription2, preserveAttachmentCount) == 72);
const _: () = assert!(offset_of!(VkSubpassDescription2, pPreserveAttachments) == 80);
const _: () = assert!(size_of::<VkAttachmentReference2>() == 32);
const _: () = assert!(offset_of!(VkAttachmentReference2, sType) == 0);
const _: () = assert!(offset_of!(VkAttachmentReference2, pNext) == 8);
const _: () = assert!(offset_of!(VkAttachmentReference2, attachment) == 16);
const _: () = assert!(offset_of!(VkAttachmentReference2, layout) == 20);
const _: () = assert!(offset_of!(VkAttachmentReference2, aspectMask) == 24);
const _: () = assert!(size_of::<VkSubpassDependency2>() == 48);
const _: () = assert!(offset_of!(VkSubpassDependency2, sType) == 0);
const _: () = assert!(offset_of!(VkSubpassDependency2, pNext) == 8);
const _: () = assert!(offset_of!(VkSubpassDependency2, srcSubpass) == 16);
const _: () = assert!(offset_of!(VkSubpassDependency2, dstSubpass) == 20);
const _: () = assert!(offset_of!(VkSubpassDependency2, srcStageMask) == 24);
const _: () = assert!(offset_of!(VkSubpassDependency2, dstStageMask) == 28);
const _: () = assert!(offset_of!(VkSubpassDependency2, srcAccessMask) == 32);
const _: () = assert!(offset_of!(VkSubpassDependency2, dstAccessMask) == 36);
const _: () = assert!(offset_of!(VkSubpassDependency2, dependencyFlags) == 40);
const _: () = assert!(offset_of!(VkSubpassDependency2, viewOffset) == 44);
const _: () = assert!(size_of::<VkSubpassBeginInfo>() == 24);
const _: () = assert!(offset_of!(VkSubpassBeginInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSubpassBeginInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkSubpassBeginInfo, contents) == 16);
const _: () = assert!(size_of::<VkSubpassEndInfo>() == 16);
const _: () = assert!(offset_of!(VkSubpassEndInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSubpassEndInfo, pNext) == 8);
const _: () = assert!(size_of::<VkSubpassDescriptionDepthStencilResolve>() == 32);
const _: () = assert!(offset_of!(VkSubpassDescriptionDepthStencilResolve, sType) == 0);
const _: () = assert!(offset_of!(VkSubpassDescriptionDepthStencilResolve, pNext) == 8);
const _: () = assert!(offset_of!(VkSubpassDescriptionDepthStencilResolve, depthResolveMode) == 16);
const _: () = assert!(offset_of!(VkSubpassDescriptionDepthStencilResolve, stencilResolveMode) == 20);
const _: () = assert!(offset_of!(VkSubpassDescriptionDepthStencilResolve, pDepthStencilResolveAttachment) == 24);
const _: () = assert!(size_of::<VkMemoryDedicatedRequirements>() == 24);
const _: () = assert!(offset_of!(VkMemoryDedicatedRequirements, sType) == 0);
const _: () = assert!(offset_of!(VkMemoryDedicatedRequirements, pNext) == 8);
const _: () = assert!(offset_of!(VkMemoryDedicatedRequirements, prefersDedicatedAllocation) == 16);
const _: () = assert!(offset_of!(VkMemoryDedicatedRequirements, requiresDedicatedAllocation) == 20);
const _: () = assert!(size_of::<VkMemoryDedicatedAllocateInfo>() == 32);
const _: () = assert!(offset_of!(VkMemoryDedicatedAllocateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkMemoryDedicatedAllocateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkMemoryDedicatedAllocateInfo, image) == 16);
const _: () = assert!(offset_of!(VkMemoryDedicatedAllocateInfo, buffer) == 24);
const _: () = assert!(size_of::<VkPhysicalDeviceIDProperties>() == 64);
const _: () = assert!(offset_of!(VkPhysicalDeviceIDProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceIDProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceIDProperties, deviceUUID) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceIDProperties, driverUUID) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceIDProperties, deviceLUID) == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceIDProperties, deviceNodeMask) == 56);
const _: () = assert!(offset_of!(VkPhysicalDeviceIDProperties, deviceLUIDValid) == 60);
const _: () = assert!(size_of::<VkPhysicalDeviceSubgroupProperties>() == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupProperties, subgroupSize) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupProperties, supportedStages) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupProperties, supportedOperations) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupProperties, quadOperationsInAllStages) == 28);
const _: () = assert!(size_of::<VkPhysicalDevicePointClippingProperties>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDevicePointClippingProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDevicePointClippingProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDevicePointClippingProperties, pointClippingBehavior) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceMultiviewProperties>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceMultiviewProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceMultiviewProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceMultiviewProperties, maxMultiviewViewCount) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceMultiviewProperties, maxMultiviewInstanceIndex) == 20);
const _: () = assert!(size_of::<VkPhysicalDeviceMultiviewFeatures>() == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceMultiviewFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceMultiviewFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceMultiviewFeatures, multiview) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceMultiviewFeatures, multiviewGeometryShader) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceMultiviewFeatures, multiviewTessellationShader) == 24);
const _: () = assert!(size_of::<VkPhysicalDeviceProtectedMemoryProperties>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceProtectedMemoryProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceProtectedMemoryProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceProtectedMemoryProperties, protectedNoFault) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceProtectedMemoryFeatures>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceProtectedMemoryFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceProtectedMemoryFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceProtectedMemoryFeatures, protectedMemory) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceMaintenance3Properties>() == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance3Properties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance3Properties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance3Properties, maxPerSetDescriptors) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance3Properties, maxMemoryAllocationSize) == 24);
const _: () = assert!(size_of::<VkPhysicalDeviceDepthStencilResolveProperties>() == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceDepthStencilResolveProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceDepthStencilResolveProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceDepthStencilResolveProperties, supportedDepthResolveModes) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceDepthStencilResolveProperties, supportedStencilResolveModes) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceDepthStencilResolveProperties, independentResolveNone) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceDepthStencilResolveProperties, independentResolve) == 28);
const _: () = assert!(size_of::<VkPhysicalDevice16BitStorageFeatures>() == 32);
const _: () = assert!(offset_of!(VkPhysicalDevice16BitStorageFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDevice16BitStorageFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDevice16BitStorageFeatures, storageBuffer16BitAccess) == 16);
const _: () = assert!(offset_of!(VkPhysicalDevice16BitStorageFeatures, uniformAndStorageBuffer16BitAccess) == 20);
const _: () = assert!(offset_of!(VkPhysicalDevice16BitStorageFeatures, storagePushConstant16) == 24);
const _: () = assert!(offset_of!(VkPhysicalDevice16BitStorageFeatures, storageInputOutput16) == 28);
const _: () = assert!(size_of::<VkPhysicalDeviceVariablePointersFeatures>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceVariablePointersFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceVariablePointersFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceVariablePointersFeatures, variablePointersStorageBuffer) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceVariablePointersFeatures, variablePointers) == 20);
const _: () = assert!(size_of::<VkPhysicalDeviceSamplerYcbcrConversionFeatures>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceSamplerYcbcrConversionFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceSamplerYcbcrConversionFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceSamplerYcbcrConversionFeatures, samplerYcbcrConversion) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceShaderDrawParametersFeatures>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderDrawParametersFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderDrawParametersFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderDrawParametersFeatures, shaderDrawParameters) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceDynamicRenderingFeatures>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceDynamicRenderingFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceDynamicRenderingFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceDynamicRenderingFeatures, dynamicRendering) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceMaintenance5Features>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Features, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Features, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Features, maintenance5) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceMaintenance5Properties>() == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Properties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Properties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Properties, earlyFragmentMultisampleCoverageAfterSampleCounting) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Properties, earlyFragmentSampleMaskTestBeforeSampleCounting) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Properties, depthStencilSwizzleOneSupport) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Properties, polygonModePointSize) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Properties, nonStrictSinglePixelWideLinesUseParallelogram) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance5Properties, nonStrictWideLinesUseParallelogram) == 36);
const _: () = assert!(size_of::<VkRenderingAreaInfo>() == 40);
const _: () = assert!(offset_of!(VkRenderingAreaInfo, sType) == 0);
const _: () = assert!(offset_of!(VkRenderingAreaInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkRenderingAreaInfo, viewMask) == 16);
const _: () = assert!(offset_of!(VkRenderingAreaInfo, colorAttachmentCount) == 20);
const _: () = assert!(offset_of!(VkRenderingAreaInfo, pColorAttachmentFormats) == 24);
const _: () = assert!(offset_of!(VkRenderingAreaInfo, depthAttachmentFormat) == 32);
const _: () = assert!(offset_of!(VkRenderingAreaInfo, stencilAttachmentFormat) == 36);
const _: () = assert!(size_of::<VkDeviceImageSubresourceInfo>() == 32);
const _: () = assert!(offset_of!(VkDeviceImageSubresourceInfo, sType) == 0);
const _: () = assert!(offset_of!(VkDeviceImageSubresourceInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkDeviceImageSubresourceInfo, pCreateInfo) == 16);
const _: () = assert!(offset_of!(VkDeviceImageSubresourceInfo, pSubresource) == 24);
const _: () = assert!(size_of::<VkImageSubresource2>() == 32);
const _: () = assert!(offset_of!(VkImageSubresource2, sType) == 0);
const _: () = assert!(offset_of!(VkImageSubresource2, pNext) == 8);
const _: () = assert!(offset_of!(VkImageSubresource2, imageSubresource) == 16);
const _: () = assert!(size_of::<VkSubresourceLayout2>() == 56);
const _: () = assert!(offset_of!(VkSubresourceLayout2, sType) == 0);
const _: () = assert!(offset_of!(VkSubresourceLayout2, pNext) == 8);
const _: () = assert!(offset_of!(VkSubresourceLayout2, subresourceLayout) == 16);
const _: () = assert!(size_of::<VkPipelineCreateFlags2CreateInfo>() == 24);
const _: () = assert!(offset_of!(VkPipelineCreateFlags2CreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineCreateFlags2CreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineCreateFlags2CreateInfo, flags) == 16);
const _: () = assert!(size_of::<VkBufferUsageFlags2CreateInfo>() == 24);
const _: () = assert!(offset_of!(VkBufferUsageFlags2CreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkBufferUsageFlags2CreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkBufferUsageFlags2CreateInfo, usage) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceRobustness2FeaturesKHR>() == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceRobustness2FeaturesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceRobustness2FeaturesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceRobustness2FeaturesKHR, robustBufferAccess2) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceRobustness2FeaturesKHR, robustImageAccess2) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceRobustness2FeaturesKHR, nullDescriptor) == 24);
const _: () = assert!(size_of::<VkPhysicalDeviceRobustness2PropertiesKHR>() == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceRobustness2PropertiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceRobustness2PropertiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceRobustness2PropertiesKHR, robustStorageBufferAccessSizeAlignment) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceRobustness2PropertiesKHR, robustUniformBufferAccessSizeAlignment) == 24);
const _: () = assert!(size_of::<VkPhysicalDeviceDepthClipEnableFeaturesEXT>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceDepthClipEnableFeaturesEXT, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceDepthClipEnableFeaturesEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceDepthClipEnableFeaturesEXT, depthClipEnable) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceScalarBlockLayoutFeatures>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceScalarBlockLayoutFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceScalarBlockLayoutFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceScalarBlockLayoutFeatures, scalarBlockLayout) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceCustomBorderColorFeaturesEXT>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceCustomBorderColorFeaturesEXT, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceCustomBorderColorFeaturesEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceCustomBorderColorFeaturesEXT, customBorderColors) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceCustomBorderColorFeaturesEXT, customBorderColorWithoutFormat) == 20);
const _: () = assert!(size_of::<VkPhysicalDeviceLineRasterizationFeatures>() == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationFeatures, rectangularLines) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationFeatures, bresenhamLines) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationFeatures, smoothLines) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationFeatures, stippledRectangularLines) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationFeatures, stippledBresenhamLines) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationFeatures, stippledSmoothLines) == 36);
const _: () = assert!(size_of::<VkPhysicalDeviceLineRasterizationProperties>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceLineRasterizationProperties, lineSubPixelPrecisionBits) == 16);
const _: () = assert!(size_of::<VkPipelineRasterizationLineStateCreateInfo>() == 32);
const _: () = assert!(offset_of!(VkPipelineRasterizationLineStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineRasterizationLineStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineRasterizationLineStateCreateInfo, lineRasterizationMode) == 16);
const _: () = assert!(offset_of!(VkPipelineRasterizationLineStateCreateInfo, stippledLineEnable) == 20);
const _: () = assert!(offset_of!(VkPipelineRasterizationLineStateCreateInfo, lineStippleFactor) == 24);
const _: () = assert!(offset_of!(VkPipelineRasterizationLineStateCreateInfo, lineStipplePattern) == 28);
const _: () = assert!(size_of::<VkVertexInputBindingDivisorDescription>() == 8);
const _: () = assert!(offset_of!(VkVertexInputBindingDivisorDescription, binding) == 0);
const _: () = assert!(offset_of!(VkVertexInputBindingDivisorDescription, divisor) == 4);
const _: () = assert!(size_of::<VkPipelineVertexInputDivisorStateCreateInfo>() == 32);
const _: () = assert!(offset_of!(VkPipelineVertexInputDivisorStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineVertexInputDivisorStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineVertexInputDivisorStateCreateInfo, vertexBindingDivisorCount) == 16);
const _: () = assert!(offset_of!(VkPipelineVertexInputDivisorStateCreateInfo, pVertexBindingDivisors) == 24);
const _: () = assert!(size_of::<VkPhysicalDeviceVertexAttributeDivisorProperties>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorProperties, maxVertexAttribDivisor) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorProperties, supportsNonZeroFirstInstance) == 20);
const _: () = assert!(size_of::<VkPhysicalDeviceVertexAttributeDivisorPropertiesEXT>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorPropertiesEXT, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorPropertiesEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorPropertiesEXT, maxVertexAttribDivisor) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceVertexAttributeDivisorFeatures>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorFeatures, vertexAttributeInstanceRateDivisor) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceVertexAttributeDivisorFeatures, vertexAttributeInstanceRateZeroDivisor) == 20);
const _: () = assert!(size_of::<VkPhysicalDeviceTransformFeedbackFeaturesEXT>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackFeaturesEXT, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackFeaturesEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackFeaturesEXT, transformFeedback) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackFeaturesEXT, geometryStreams) == 20);
const _: () = assert!(size_of::<VkPhysicalDeviceTransformFeedbackPropertiesEXT>() == 64);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, maxTransformFeedbackStreams) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, maxTransformFeedbackBuffers) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, maxTransformFeedbackBufferSize) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, maxTransformFeedbackStreamDataSize) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, maxTransformFeedbackBufferDataSize) == 36);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, maxTransformFeedbackBufferDataStride) == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, transformFeedbackQueries) == 44);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, transformFeedbackStreamsLinesTriangles) == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, transformFeedbackRasterizationStreamSelect) == 52);
const _: () = assert!(offset_of!(VkPhysicalDeviceTransformFeedbackPropertiesEXT, transformFeedbackDraw) == 56);
const _: () = assert!(size_of::<VkPhysicalDeviceCoherentMemoryFeaturesAMD>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceCoherentMemoryFeaturesAMD, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceCoherentMemoryFeaturesAMD, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceCoherentMemoryFeaturesAMD, deviceCoherentMemory) == 16);
const _: () = assert!(size_of::<VkPipelineRasterizationStateStreamCreateInfoEXT>() == 24);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateStreamCreateInfoEXT, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateStreamCreateInfoEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateStreamCreateInfoEXT, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateStreamCreateInfoEXT, rasterizationStream) == 20);
const _: () = assert!(size_of::<VkPhysicalDeviceCustomBorderColorPropertiesEXT>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceCustomBorderColorPropertiesEXT, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceCustomBorderColorPropertiesEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceCustomBorderColorPropertiesEXT, maxCustomBorderColorSamplers) == 16);
const _: () = assert!(size_of::<VkSamplerCustomBorderColorCreateInfoEXT>() == 40);
const _: () = assert!(offset_of!(VkSamplerCustomBorderColorCreateInfoEXT, sType) == 0);
const _: () = assert!(offset_of!(VkSamplerCustomBorderColorCreateInfoEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkSamplerCustomBorderColorCreateInfoEXT, customBorderColor) == 16);
const _: () = assert!(offset_of!(VkSamplerCustomBorderColorCreateInfoEXT, format) == 32);
const _: () = assert!(size_of::<VkPipelineRasterizationDepthClipStateCreateInfoEXT>() == 24);
const _: () = assert!(offset_of!(VkPipelineRasterizationDepthClipStateCreateInfoEXT, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineRasterizationDepthClipStateCreateInfoEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineRasterizationDepthClipStateCreateInfoEXT, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineRasterizationDepthClipStateCreateInfoEXT, depthClipEnable) == 20);
const _: () = assert!(size_of::<VkExternalMemoryImageCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkExternalMemoryImageCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkExternalMemoryImageCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkExternalMemoryImageCreateInfo, handleTypes) == 16);
const _: () = assert!(size_of::<VkExternalMemoryBufferCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkExternalMemoryBufferCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkExternalMemoryBufferCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkExternalMemoryBufferCreateInfo, handleTypes) == 16);
const _: () = assert!(size_of::<VkExportMemoryAllocateInfo>() == 24);
const _: () = assert!(offset_of!(VkExportMemoryAllocateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkExportMemoryAllocateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkExportMemoryAllocateInfo, handleTypes) == 16);
const _: () = assert!(size_of::<VkImportMemoryFdInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkImportMemoryFdInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkImportMemoryFdInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkImportMemoryFdInfoKHR, handleType) == 16);
const _: () = assert!(offset_of!(VkImportMemoryFdInfoKHR, fd) == 20);
const _: () = assert!(size_of::<VkMemoryGetFdInfoKHR>() == 32);
const _: () = assert!(offset_of!(VkMemoryGetFdInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkMemoryGetFdInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkMemoryGetFdInfoKHR, memory) == 16);
const _: () = assert!(offset_of!(VkMemoryGetFdInfoKHR, handleType) == 24);
const _: () = assert!(size_of::<VkMemoryFdPropertiesKHR>() == 24);
const _: () = assert!(offset_of!(VkMemoryFdPropertiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkMemoryFdPropertiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkMemoryFdPropertiesKHR, memoryTypeBits) == 16);
const _: () = assert!(size_of::<VkExternalImageFormatProperties>() == 32);
const _: () = assert!(offset_of!(VkExternalImageFormatProperties, sType) == 0);
const _: () = assert!(offset_of!(VkExternalImageFormatProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkExternalImageFormatProperties, externalMemoryProperties) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceExternalImageFormatInfo>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalImageFormatInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalImageFormatInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceExternalImageFormatInfo, handleType) == 16);
const _: () = assert!(size_of::<VkImageFormatListCreateInfo>() == 32);
const _: () = assert!(offset_of!(VkImageFormatListCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkImageFormatListCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkImageFormatListCreateInfo, viewFormatCount) == 16);
const _: () = assert!(offset_of!(VkImageFormatListCreateInfo, pViewFormats) == 24);
const _: () = assert!(size_of::<VkDrmFormatModifierPropertiesListEXT>() == 32);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesListEXT, sType) == 0);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesListEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesListEXT, drmFormatModifierCount) == 16);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesListEXT, pDrmFormatModifierProperties) == 24);
const _: () = assert!(size_of::<VkDrmFormatModifierPropertiesEXT>() == 16);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesEXT, drmFormatModifier) == 0);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesEXT, drmFormatModifierPlaneCount) == 8);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesEXT, drmFormatModifierTilingFeatures) == 12);
const _: () = assert!(size_of::<VkDrmFormatModifierPropertiesList2EXT>() == 32);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesList2EXT, sType) == 0);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesList2EXT, pNext) == 8);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesList2EXT, drmFormatModifierCount) == 16);
const _: () = assert!(offset_of!(VkDrmFormatModifierPropertiesList2EXT, pDrmFormatModifierProperties) == 24);
const _: () = assert!(size_of::<VkDrmFormatModifierProperties2EXT>() == 24);
const _: () = assert!(offset_of!(VkDrmFormatModifierProperties2EXT, drmFormatModifier) == 0);
const _: () = assert!(offset_of!(VkDrmFormatModifierProperties2EXT, drmFormatModifierPlaneCount) == 8);
const _: () = assert!(offset_of!(VkDrmFormatModifierProperties2EXT, drmFormatModifierTilingFeatures) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceImageDrmFormatModifierInfoEXT>() == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageDrmFormatModifierInfoEXT, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageDrmFormatModifierInfoEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageDrmFormatModifierInfoEXT, drmFormatModifier) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageDrmFormatModifierInfoEXT, sharingMode) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageDrmFormatModifierInfoEXT, queueFamilyIndexCount) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceImageDrmFormatModifierInfoEXT, pQueueFamilyIndices) == 32);
const _: () = assert!(size_of::<VkImageDrmFormatModifierListCreateInfoEXT>() == 32);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierListCreateInfoEXT, sType) == 0);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierListCreateInfoEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierListCreateInfoEXT, drmFormatModifierCount) == 16);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierListCreateInfoEXT, pDrmFormatModifiers) == 24);
const _: () = assert!(size_of::<VkImageDrmFormatModifierExplicitCreateInfoEXT>() == 40);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierExplicitCreateInfoEXT, sType) == 0);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierExplicitCreateInfoEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierExplicitCreateInfoEXT, drmFormatModifier) == 16);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierExplicitCreateInfoEXT, drmFormatModifierPlaneCount) == 24);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierExplicitCreateInfoEXT, pPlaneLayouts) == 32);
const _: () = assert!(size_of::<VkImageDrmFormatModifierPropertiesEXT>() == 24);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierPropertiesEXT, sType) == 0);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierPropertiesEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkImageDrmFormatModifierPropertiesEXT, drmFormatModifier) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceDrmPropertiesEXT>() == 56);
const _: () = assert!(offset_of!(VkPhysicalDeviceDrmPropertiesEXT, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceDrmPropertiesEXT, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceDrmPropertiesEXT, hasPrimary) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceDrmPropertiesEXT, hasRender) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceDrmPropertiesEXT, primaryMajor) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceDrmPropertiesEXT, primaryMinor) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceDrmPropertiesEXT, renderMajor) == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceDrmPropertiesEXT, renderMinor) == 48);
const _: () = assert!(size_of::<VkExportSemaphoreCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkExportSemaphoreCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkExportSemaphoreCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkExportSemaphoreCreateInfo, handleTypes) == 16);
const _: () = assert!(size_of::<VkImportSemaphoreFdInfoKHR>() == 40);
const _: () = assert!(offset_of!(VkImportSemaphoreFdInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkImportSemaphoreFdInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkImportSemaphoreFdInfoKHR, semaphore) == 16);
const _: () = assert!(offset_of!(VkImportSemaphoreFdInfoKHR, flags) == 24);
const _: () = assert!(offset_of!(VkImportSemaphoreFdInfoKHR, handleType) == 28);
const _: () = assert!(offset_of!(VkImportSemaphoreFdInfoKHR, fd) == 32);
const _: () = assert!(size_of::<VkSemaphoreGetFdInfoKHR>() == 32);
const _: () = assert!(offset_of!(VkSemaphoreGetFdInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkSemaphoreGetFdInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkSemaphoreGetFdInfoKHR, semaphore) == 16);
const _: () = assert!(offset_of!(VkSemaphoreGetFdInfoKHR, handleType) == 24);
const _: () = assert!(size_of::<VkPhysicalDeviceVulkan12Features>() == 208);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, samplerMirrorClampToEdge) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, drawIndirectCount) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, storageBuffer8BitAccess) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, uniformAndStorageBuffer8BitAccess) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, storagePushConstant8) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderBufferInt64Atomics) == 36);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderSharedInt64Atomics) == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderFloat16) == 44);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderInt8) == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, descriptorIndexing) == 52);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderInputAttachmentArrayDynamicIndexing) == 56);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderUniformTexelBufferArrayDynamicIndexing) == 60);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderStorageTexelBufferArrayDynamicIndexing) == 64);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderUniformBufferArrayNonUniformIndexing) == 68);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderSampledImageArrayNonUniformIndexing) == 72);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderStorageBufferArrayNonUniformIndexing) == 76);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderStorageImageArrayNonUniformIndexing) == 80);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderInputAttachmentArrayNonUniformIndexing) == 84);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderUniformTexelBufferArrayNonUniformIndexing) == 88);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderStorageTexelBufferArrayNonUniformIndexing) == 92);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, descriptorBindingUniformBufferUpdateAfterBind) == 96);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, descriptorBindingSampledImageUpdateAfterBind) == 100);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, descriptorBindingStorageImageUpdateAfterBind) == 104);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, descriptorBindingStorageBufferUpdateAfterBind) == 108);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, descriptorBindingUniformTexelBufferUpdateAfterBind) == 112);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, descriptorBindingStorageTexelBufferUpdateAfterBind) == 116);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, descriptorBindingUpdateUnusedWhilePending) == 120);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, descriptorBindingPartiallyBound) == 124);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, descriptorBindingVariableDescriptorCount) == 128);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, runtimeDescriptorArray) == 132);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, samplerFilterMinmax) == 136);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, scalarBlockLayout) == 140);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, imagelessFramebuffer) == 144);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, uniformBufferStandardLayout) == 148);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderSubgroupExtendedTypes) == 152);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, separateDepthStencilLayouts) == 156);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, hostQueryReset) == 160);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, timelineSemaphore) == 164);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, bufferDeviceAddress) == 168);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, bufferDeviceAddressCaptureReplay) == 172);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, bufferDeviceAddressMultiDevice) == 176);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, vulkanMemoryModel) == 180);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, vulkanMemoryModelDeviceScope) == 184);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, vulkanMemoryModelAvailabilityVisibilityChains) == 188);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderOutputViewportIndex) == 192);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, shaderOutputLayer) == 196);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Features, subgroupBroadcastDynamicId) == 200);
const _: () = assert!(size_of::<VkPhysicalDeviceTimelineSemaphoreFeatures>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceTimelineSemaphoreFeatures, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceTimelineSemaphoreFeatures, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceTimelineSemaphoreFeatures, timelineSemaphore) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceTimelineSemaphoreProperties>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceTimelineSemaphoreProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceTimelineSemaphoreProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceTimelineSemaphoreProperties, maxTimelineSemaphoreValueDifference) == 16);
const _: () = assert!(size_of::<VkMemoryType>() == 8);
const _: () = assert!(offset_of!(VkMemoryType, propertyFlags) == 0);
const _: () = assert!(offset_of!(VkMemoryType, heapIndex) == 4);
const _: () = assert!(size_of::<VkMemoryHeap>() == 16);
const _: () = assert!(offset_of!(VkMemoryHeap, size) == 0);
const _: () = assert!(offset_of!(VkMemoryHeap, flags) == 8);
const _: () = assert!(size_of::<VkPhysicalDeviceMemoryProperties>() == 520);
const _: () = assert!(offset_of!(VkPhysicalDeviceMemoryProperties, memoryTypeCount) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceMemoryProperties, memoryTypes) == 4);
const _: () = assert!(offset_of!(VkPhysicalDeviceMemoryProperties, memoryHeapCount) == 260);
const _: () = assert!(offset_of!(VkPhysicalDeviceMemoryProperties, memoryHeaps) == 264);
const _: () = assert!(size_of::<VkPhysicalDeviceMemoryProperties2>() == 536);
const _: () = assert!(offset_of!(VkPhysicalDeviceMemoryProperties2, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceMemoryProperties2, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceMemoryProperties2, memoryProperties) == 16);
const _: () = assert!(size_of::<VkExtent3D>() == 12);
const _: () = assert!(offset_of!(VkExtent3D, width) == 0);
const _: () = assert!(offset_of!(VkExtent3D, height) == 4);
const _: () = assert!(offset_of!(VkExtent3D, depth) == 8);
const _: () = assert!(size_of::<VkExtent2D>() == 8);
const _: () = assert!(offset_of!(VkExtent2D, width) == 0);
const _: () = assert!(offset_of!(VkExtent2D, height) == 4);
const _: () = assert!(size_of::<VkOffset2D>() == 8);
const _: () = assert!(offset_of!(VkOffset2D, x) == 0);
const _: () = assert!(offset_of!(VkOffset2D, y) == 4);
const _: () = assert!(size_of::<VkRect2D>() == 16);
const _: () = assert!(offset_of!(VkRect2D, offset) == 0);
const _: () = assert!(offset_of!(VkRect2D, extent) == 8);
const _: () = assert!(size_of::<VkQueueFamilyProperties>() == 24);
const _: () = assert!(offset_of!(VkQueueFamilyProperties, queueFlags) == 0);
const _: () = assert!(offset_of!(VkQueueFamilyProperties, queueCount) == 4);
const _: () = assert!(offset_of!(VkQueueFamilyProperties, timestampValidBits) == 8);
const _: () = assert!(offset_of!(VkQueueFamilyProperties, minImageTransferGranularity) == 12);
const _: () = assert!(size_of::<VkQueueFamilyProperties2>() == 40);
const _: () = assert!(offset_of!(VkQueueFamilyProperties2, sType) == 0);
const _: () = assert!(offset_of!(VkQueueFamilyProperties2, pNext) == 8);
const _: () = assert!(offset_of!(VkQueueFamilyProperties2, queueFamilyProperties) == 16);
const _: () = assert!(size_of::<VkFormatProperties>() == 12);
const _: () = assert!(offset_of!(VkFormatProperties, linearTilingFeatures) == 0);
const _: () = assert!(offset_of!(VkFormatProperties, optimalTilingFeatures) == 4);
const _: () = assert!(offset_of!(VkFormatProperties, bufferFeatures) == 8);
const _: () = assert!(size_of::<VkDeviceQueueCreateInfo>() == 40);
const _: () = assert!(offset_of!(VkDeviceQueueCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkDeviceQueueCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkDeviceQueueCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkDeviceQueueCreateInfo, queueFamilyIndex) == 20);
const _: () = assert!(offset_of!(VkDeviceQueueCreateInfo, queueCount) == 24);
const _: () = assert!(offset_of!(VkDeviceQueueCreateInfo, pQueuePriorities) == 32);
const _: () = assert!(size_of::<VkDeviceCreateInfo>() == 72);
const _: () = assert!(offset_of!(VkDeviceCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkDeviceCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkDeviceCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkDeviceCreateInfo, queueCreateInfoCount) == 20);
const _: () = assert!(offset_of!(VkDeviceCreateInfo, pQueueCreateInfos) == 24);
const _: () = assert!(offset_of!(VkDeviceCreateInfo, enabledLayerCount) == 32);
const _: () = assert!(offset_of!(VkDeviceCreateInfo, ppEnabledLayerNames) == 40);
const _: () = assert!(offset_of!(VkDeviceCreateInfo, enabledExtensionCount) == 48);
const _: () = assert!(offset_of!(VkDeviceCreateInfo, ppEnabledExtensionNames) == 56);
const _: () = assert!(offset_of!(VkDeviceCreateInfo, pEnabledFeatures) == 64);
const _: () = assert!(size_of::<VkMemoryAllocateInfo>() == 32);
const _: () = assert!(offset_of!(VkMemoryAllocateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkMemoryAllocateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkMemoryAllocateInfo, allocationSize) == 16);
const _: () = assert!(offset_of!(VkMemoryAllocateInfo, memoryTypeIndex) == 24);
const _: () = assert!(size_of::<VkMemoryRequirements>() == 24);
const _: () = assert!(offset_of!(VkMemoryRequirements, size) == 0);
const _: () = assert!(offset_of!(VkMemoryRequirements, alignment) == 8);
const _: () = assert!(offset_of!(VkMemoryRequirements, memoryTypeBits) == 16);
const _: () = assert!(size_of::<VkMemoryRequirements2>() == 40);
const _: () = assert!(offset_of!(VkMemoryRequirements2, sType) == 0);
const _: () = assert!(offset_of!(VkMemoryRequirements2, pNext) == 8);
const _: () = assert!(offset_of!(VkMemoryRequirements2, memoryRequirements) == 16);
const _: () = assert!(size_of::<VkMappedMemoryRange>() == 40);
const _: () = assert!(offset_of!(VkMappedMemoryRange, sType) == 0);
const _: () = assert!(offset_of!(VkMappedMemoryRange, pNext) == 8);
const _: () = assert!(offset_of!(VkMappedMemoryRange, memory) == 16);
const _: () = assert!(offset_of!(VkMappedMemoryRange, offset) == 24);
const _: () = assert!(offset_of!(VkMappedMemoryRange, size) == 32);
const _: () = assert!(size_of::<VkBufferCreateInfo>() == 56);
const _: () = assert!(offset_of!(VkBufferCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkBufferCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkBufferCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkBufferCreateInfo, size) == 24);
const _: () = assert!(offset_of!(VkBufferCreateInfo, usage) == 32);
const _: () = assert!(offset_of!(VkBufferCreateInfo, sharingMode) == 36);
const _: () = assert!(offset_of!(VkBufferCreateInfo, queueFamilyIndexCount) == 40);
const _: () = assert!(offset_of!(VkBufferCreateInfo, pQueueFamilyIndices) == 48);
const _: () = assert!(size_of::<VkBufferMemoryRequirementsInfo2>() == 24);
const _: () = assert!(offset_of!(VkBufferMemoryRequirementsInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkBufferMemoryRequirementsInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkBufferMemoryRequirementsInfo2, buffer) == 16);
const _: () = assert!(size_of::<VkBindBufferMemoryInfo>() == 40);
const _: () = assert!(offset_of!(VkBindBufferMemoryInfo, sType) == 0);
const _: () = assert!(offset_of!(VkBindBufferMemoryInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkBindBufferMemoryInfo, buffer) == 16);
const _: () = assert!(offset_of!(VkBindBufferMemoryInfo, memory) == 24);
const _: () = assert!(offset_of!(VkBindBufferMemoryInfo, memoryOffset) == 32);
const _: () = assert!(size_of::<VkBufferDeviceAddressInfo>() == 24);
const _: () = assert!(offset_of!(VkBufferDeviceAddressInfo, sType) == 0);
const _: () = assert!(offset_of!(VkBufferDeviceAddressInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkBufferDeviceAddressInfo, buffer) == 16);
const _: () = assert!(size_of::<VkBufferCopy>() == 24);
const _: () = assert!(offset_of!(VkBufferCopy, srcOffset) == 0);
const _: () = assert!(offset_of!(VkBufferCopy, dstOffset) == 8);
const _: () = assert!(offset_of!(VkBufferCopy, size) == 16);
const _: () = assert!(size_of::<VkImageCreateInfo>() == 88);
const _: () = assert!(offset_of!(VkImageCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkImageCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkImageCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkImageCreateInfo, imageType) == 20);
const _: () = assert!(offset_of!(VkImageCreateInfo, format) == 24);
const _: () = assert!(offset_of!(VkImageCreateInfo, extent) == 28);
const _: () = assert!(offset_of!(VkImageCreateInfo, mipLevels) == 40);
const _: () = assert!(offset_of!(VkImageCreateInfo, arrayLayers) == 44);
const _: () = assert!(offset_of!(VkImageCreateInfo, samples) == 48);
const _: () = assert!(offset_of!(VkImageCreateInfo, tiling) == 52);
const _: () = assert!(offset_of!(VkImageCreateInfo, usage) == 56);
const _: () = assert!(offset_of!(VkImageCreateInfo, sharingMode) == 60);
const _: () = assert!(offset_of!(VkImageCreateInfo, queueFamilyIndexCount) == 64);
const _: () = assert!(offset_of!(VkImageCreateInfo, pQueueFamilyIndices) == 72);
const _: () = assert!(offset_of!(VkImageCreateInfo, initialLayout) == 80);
const _: () = assert!(size_of::<VkComponentMapping>() == 16);
const _: () = assert!(offset_of!(VkComponentMapping, r) == 0);
const _: () = assert!(offset_of!(VkComponentMapping, g) == 4);
const _: () = assert!(offset_of!(VkComponentMapping, b) == 8);
const _: () = assert!(offset_of!(VkComponentMapping, a) == 12);
const _: () = assert!(size_of::<VkImageSubresourceRange>() == 20);
const _: () = assert!(offset_of!(VkImageSubresourceRange, aspectMask) == 0);
const _: () = assert!(offset_of!(VkImageSubresourceRange, baseMipLevel) == 4);
const _: () = assert!(offset_of!(VkImageSubresourceRange, levelCount) == 8);
const _: () = assert!(offset_of!(VkImageSubresourceRange, baseArrayLayer) == 12);
const _: () = assert!(offset_of!(VkImageSubresourceRange, layerCount) == 16);
const _: () = assert!(size_of::<VkImageViewCreateInfo>() == 80);
const _: () = assert!(offset_of!(VkImageViewCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkImageViewCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkImageViewCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkImageViewCreateInfo, image) == 24);
const _: () = assert!(offset_of!(VkImageViewCreateInfo, viewType) == 32);
const _: () = assert!(offset_of!(VkImageViewCreateInfo, format) == 36);
const _: () = assert!(offset_of!(VkImageViewCreateInfo, components) == 40);
const _: () = assert!(offset_of!(VkImageViewCreateInfo, subresourceRange) == 56);
const _: () = assert!(size_of::<VkCommandPoolCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkCommandPoolCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkCommandPoolCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkCommandPoolCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkCommandPoolCreateInfo, queueFamilyIndex) == 20);
const _: () = assert!(size_of::<VkCommandBufferAllocateInfo>() == 32);
const _: () = assert!(offset_of!(VkCommandBufferAllocateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkCommandBufferAllocateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkCommandBufferAllocateInfo, commandPool) == 16);
const _: () = assert!(offset_of!(VkCommandBufferAllocateInfo, level) == 24);
const _: () = assert!(offset_of!(VkCommandBufferAllocateInfo, commandBufferCount) == 28);
const _: () = assert!(size_of::<VkCommandBufferInheritanceInfo>() == 56);
const _: () = assert!(offset_of!(VkCommandBufferInheritanceInfo, sType) == 0);
const _: () = assert!(offset_of!(VkCommandBufferInheritanceInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkCommandBufferInheritanceInfo, renderPass) == 16);
const _: () = assert!(offset_of!(VkCommandBufferInheritanceInfo, subpass) == 24);
const _: () = assert!(offset_of!(VkCommandBufferInheritanceInfo, framebuffer) == 32);
const _: () = assert!(offset_of!(VkCommandBufferInheritanceInfo, occlusionQueryEnable) == 40);
const _: () = assert!(offset_of!(VkCommandBufferInheritanceInfo, queryFlags) == 44);
const _: () = assert!(offset_of!(VkCommandBufferInheritanceInfo, pipelineStatistics) == 48);
const _: () = assert!(size_of::<VkCommandBufferBeginInfo>() == 32);
const _: () = assert!(offset_of!(VkCommandBufferBeginInfo, sType) == 0);
const _: () = assert!(offset_of!(VkCommandBufferBeginInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkCommandBufferBeginInfo, flags) == 16);
const _: () = assert!(offset_of!(VkCommandBufferBeginInfo, pInheritanceInfo) == 24);
const _: () = assert!(size_of::<VkMemoryBarrier>() == 24);
const _: () = assert!(offset_of!(VkMemoryBarrier, sType) == 0);
const _: () = assert!(offset_of!(VkMemoryBarrier, pNext) == 8);
const _: () = assert!(offset_of!(VkMemoryBarrier, srcAccessMask) == 16);
const _: () = assert!(offset_of!(VkMemoryBarrier, dstAccessMask) == 20);
const _: () = assert!(size_of::<VkBufferMemoryBarrier>() == 56);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier, sType) == 0);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier, pNext) == 8);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier, srcAccessMask) == 16);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier, dstAccessMask) == 20);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier, srcQueueFamilyIndex) == 24);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier, dstQueueFamilyIndex) == 28);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier, buffer) == 32);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier, offset) == 40);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier, size) == 48);
const _: () = assert!(size_of::<VkImageMemoryBarrier>() == 72);
const _: () = assert!(offset_of!(VkImageMemoryBarrier, sType) == 0);
const _: () = assert!(offset_of!(VkImageMemoryBarrier, pNext) == 8);
const _: () = assert!(offset_of!(VkImageMemoryBarrier, srcAccessMask) == 16);
const _: () = assert!(offset_of!(VkImageMemoryBarrier, dstAccessMask) == 20);
const _: () = assert!(offset_of!(VkImageMemoryBarrier, oldLayout) == 24);
const _: () = assert!(offset_of!(VkImageMemoryBarrier, newLayout) == 28);
const _: () = assert!(offset_of!(VkImageMemoryBarrier, srcQueueFamilyIndex) == 32);
const _: () = assert!(offset_of!(VkImageMemoryBarrier, dstQueueFamilyIndex) == 36);
const _: () = assert!(offset_of!(VkImageMemoryBarrier, image) == 40);
const _: () = assert!(offset_of!(VkImageMemoryBarrier, subresourceRange) == 48);
const _: () = assert!(size_of::<VkViewport>() == 24);
const _: () = assert!(offset_of!(VkViewport, x) == 0);
const _: () = assert!(offset_of!(VkViewport, y) == 4);
const _: () = assert!(offset_of!(VkViewport, width) == 8);
const _: () = assert!(offset_of!(VkViewport, height) == 12);
const _: () = assert!(offset_of!(VkViewport, minDepth) == 16);
const _: () = assert!(offset_of!(VkViewport, maxDepth) == 20);
const _: () = assert!(size_of::<VkSubmitInfo>() == 72);
const _: () = assert!(offset_of!(VkSubmitInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSubmitInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkSubmitInfo, waitSemaphoreCount) == 16);
const _: () = assert!(offset_of!(VkSubmitInfo, pWaitSemaphores) == 24);
const _: () = assert!(offset_of!(VkSubmitInfo, pWaitDstStageMask) == 32);
const _: () = assert!(offset_of!(VkSubmitInfo, commandBufferCount) == 40);
const _: () = assert!(offset_of!(VkSubmitInfo, pCommandBuffers) == 48);
const _: () = assert!(offset_of!(VkSubmitInfo, signalSemaphoreCount) == 56);
const _: () = assert!(offset_of!(VkSubmitInfo, pSignalSemaphores) == 64);
const _: () = assert!(size_of::<VkTimelineSemaphoreSubmitInfo>() == 48);
const _: () = assert!(offset_of!(VkTimelineSemaphoreSubmitInfo, sType) == 0);
const _: () = assert!(offset_of!(VkTimelineSemaphoreSubmitInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkTimelineSemaphoreSubmitInfo, waitSemaphoreValueCount) == 16);
const _: () = assert!(offset_of!(VkTimelineSemaphoreSubmitInfo, pWaitSemaphoreValues) == 24);
const _: () = assert!(offset_of!(VkTimelineSemaphoreSubmitInfo, signalSemaphoreValueCount) == 32);
const _: () = assert!(offset_of!(VkTimelineSemaphoreSubmitInfo, pSignalSemaphoreValues) == 40);
const _: () = assert!(size_of::<VkFenceCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkFenceCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkFenceCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkFenceCreateInfo, flags) == 16);
const _: () = assert!(size_of::<VkSemaphoreCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkSemaphoreCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSemaphoreCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkSemaphoreCreateInfo, flags) == 16);
const _: () = assert!(size_of::<VkSemaphoreTypeCreateInfo>() == 32);
const _: () = assert!(offset_of!(VkSemaphoreTypeCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSemaphoreTypeCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkSemaphoreTypeCreateInfo, semaphoreType) == 16);
const _: () = assert!(offset_of!(VkSemaphoreTypeCreateInfo, initialValue) == 24);
const _: () = assert!(size_of::<VkSemaphoreWaitInfo>() == 40);
const _: () = assert!(offset_of!(VkSemaphoreWaitInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSemaphoreWaitInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkSemaphoreWaitInfo, flags) == 16);
const _: () = assert!(offset_of!(VkSemaphoreWaitInfo, semaphoreCount) == 20);
const _: () = assert!(offset_of!(VkSemaphoreWaitInfo, pSemaphores) == 24);
const _: () = assert!(offset_of!(VkSemaphoreWaitInfo, pValues) == 32);
const _: () = assert!(size_of::<VkSemaphoreSignalInfo>() == 32);
const _: () = assert!(offset_of!(VkSemaphoreSignalInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSemaphoreSignalInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkSemaphoreSignalInfo, semaphore) == 16);
const _: () = assert!(offset_of!(VkSemaphoreSignalInfo, value) == 24);
const _: () = assert!(size_of::<VkShaderModuleCreateInfo>() == 40);
const _: () = assert!(offset_of!(VkShaderModuleCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkShaderModuleCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkShaderModuleCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkShaderModuleCreateInfo, codeSize) == 24);
const _: () = assert!(offset_of!(VkShaderModuleCreateInfo, pCode) == 32);
const _: () = assert!(size_of::<VkPushConstantRange>() == 12);
const _: () = assert!(offset_of!(VkPushConstantRange, stageFlags) == 0);
const _: () = assert!(offset_of!(VkPushConstantRange, offset) == 4);
const _: () = assert!(offset_of!(VkPushConstantRange, size) == 8);
const _: () = assert!(size_of::<VkPipelineLayoutCreateInfo>() == 48);
const _: () = assert!(offset_of!(VkPipelineLayoutCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineLayoutCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineLayoutCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineLayoutCreateInfo, setLayoutCount) == 20);
const _: () = assert!(offset_of!(VkPipelineLayoutCreateInfo, pSetLayouts) == 24);
const _: () = assert!(offset_of!(VkPipelineLayoutCreateInfo, pushConstantRangeCount) == 32);
const _: () = assert!(offset_of!(VkPipelineLayoutCreateInfo, pPushConstantRanges) == 40);
const _: () = assert!(size_of::<VkSpecializationMapEntry>() == 16);
const _: () = assert!(offset_of!(VkSpecializationMapEntry, constantID) == 0);
const _: () = assert!(offset_of!(VkSpecializationMapEntry, offset) == 4);
const _: () = assert!(offset_of!(VkSpecializationMapEntry, size) == 8);
const _: () = assert!(size_of::<VkSpecializationInfo>() == 32);
const _: () = assert!(offset_of!(VkSpecializationInfo, mapEntryCount) == 0);
const _: () = assert!(offset_of!(VkSpecializationInfo, pMapEntries) == 8);
const _: () = assert!(offset_of!(VkSpecializationInfo, dataSize) == 16);
const _: () = assert!(offset_of!(VkSpecializationInfo, pData) == 24);
const _: () = assert!(size_of::<VkPipelineShaderStageCreateInfo>() == 48);
const _: () = assert!(offset_of!(VkPipelineShaderStageCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineShaderStageCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineShaderStageCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineShaderStageCreateInfo, stage) == 20);
const _: () = assert!(offset_of!(VkPipelineShaderStageCreateInfo, module) == 24);
const _: () = assert!(offset_of!(VkPipelineShaderStageCreateInfo, pName) == 32);
const _: () = assert!(offset_of!(VkPipelineShaderStageCreateInfo, pSpecializationInfo) == 40);
const _: () = assert!(size_of::<VkComputePipelineCreateInfo>() == 96);
const _: () = assert!(offset_of!(VkComputePipelineCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkComputePipelineCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkComputePipelineCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkComputePipelineCreateInfo, stage) == 24);
const _: () = assert!(offset_of!(VkComputePipelineCreateInfo, layout) == 72);
const _: () = assert!(offset_of!(VkComputePipelineCreateInfo, basePipelineHandle) == 80);
const _: () = assert!(offset_of!(VkComputePipelineCreateInfo, basePipelineIndex) == 88);
const _: () = assert!(size_of::<VkDescriptorSetLayoutBinding>() == 24);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutBinding, binding) == 0);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutBinding, descriptorType) == 4);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutBinding, descriptorCount) == 8);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutBinding, stageFlags) == 12);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutBinding, pImmutableSamplers) == 16);
const _: () = assert!(size_of::<VkDescriptorSetLayoutCreateInfo>() == 32);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutCreateInfo, bindingCount) == 20);
const _: () = assert!(offset_of!(VkDescriptorSetLayoutCreateInfo, pBindings) == 24);
const _: () = assert!(size_of::<VkClearColorValue>() == 16);
const _: () = assert!(offset_of!(VkClearColorValue, float32) == 0);
const _: () = assert!(offset_of!(VkClearColorValue, int32) == 0);
const _: () = assert!(offset_of!(VkClearColorValue, uint32) == 0);
const _: () = assert!(size_of::<VkClearDepthStencilValue>() == 8);
const _: () = assert!(offset_of!(VkClearDepthStencilValue, depth) == 0);
const _: () = assert!(offset_of!(VkClearDepthStencilValue, stencil) == 4);
const _: () = assert!(size_of::<VkClearValue>() == 16);
const _: () = assert!(offset_of!(VkClearValue, color) == 0);
const _: () = assert!(offset_of!(VkClearValue, depthStencil) == 0);
const _: () = assert!(size_of::<VkRenderingAttachmentInfo>() == 72);
const _: () = assert!(offset_of!(VkRenderingAttachmentInfo, sType) == 0);
const _: () = assert!(offset_of!(VkRenderingAttachmentInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkRenderingAttachmentInfo, imageView) == 16);
const _: () = assert!(offset_of!(VkRenderingAttachmentInfo, imageLayout) == 24);
const _: () = assert!(offset_of!(VkRenderingAttachmentInfo, resolveMode) == 28);
const _: () = assert!(offset_of!(VkRenderingAttachmentInfo, resolveImageView) == 32);
const _: () = assert!(offset_of!(VkRenderingAttachmentInfo, resolveImageLayout) == 40);
const _: () = assert!(offset_of!(VkRenderingAttachmentInfo, loadOp) == 44);
const _: () = assert!(offset_of!(VkRenderingAttachmentInfo, storeOp) == 48);
const _: () = assert!(offset_of!(VkRenderingAttachmentInfo, clearValue) == 52);
const _: () = assert!(size_of::<VkRenderingInfo>() == 72);
const _: () = assert!(offset_of!(VkRenderingInfo, sType) == 0);
const _: () = assert!(offset_of!(VkRenderingInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkRenderingInfo, flags) == 16);
const _: () = assert!(offset_of!(VkRenderingInfo, renderArea) == 20);
const _: () = assert!(offset_of!(VkRenderingInfo, layerCount) == 36);
const _: () = assert!(offset_of!(VkRenderingInfo, viewMask) == 40);
const _: () = assert!(offset_of!(VkRenderingInfo, colorAttachmentCount) == 44);
const _: () = assert!(offset_of!(VkRenderingInfo, pColorAttachments) == 48);
const _: () = assert!(offset_of!(VkRenderingInfo, pDepthAttachment) == 56);
const _: () = assert!(offset_of!(VkRenderingInfo, pStencilAttachment) == 64);
const _: () = assert!(size_of::<VkImageFormatProperties>() == 32);
const _: () = assert!(offset_of!(VkImageFormatProperties, maxExtent) == 0);
const _: () = assert!(offset_of!(VkImageFormatProperties, maxMipLevels) == 12);
const _: () = assert!(offset_of!(VkImageFormatProperties, maxArrayLayers) == 16);
const _: () = assert!(offset_of!(VkImageFormatProperties, sampleCounts) == 20);
const _: () = assert!(offset_of!(VkImageFormatProperties, maxResourceSize) == 24);
const _: () = assert!(size_of::<VkSparseImageFormatProperties>() == 20);
const _: () = assert!(offset_of!(VkSparseImageFormatProperties, aspectMask) == 0);
const _: () = assert!(offset_of!(VkSparseImageFormatProperties, imageGranularity) == 4);
const _: () = assert!(offset_of!(VkSparseImageFormatProperties, flags) == 16);
const _: () = assert!(size_of::<VkDescriptorPoolSize>() == 8);
const _: () = assert!(offset_of!(VkDescriptorPoolSize, type_) == 0);
const _: () = assert!(offset_of!(VkDescriptorPoolSize, descriptorCount) == 4);
const _: () = assert!(size_of::<VkDescriptorPoolCreateInfo>() == 40);
const _: () = assert!(offset_of!(VkDescriptorPoolCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkDescriptorPoolCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkDescriptorPoolCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkDescriptorPoolCreateInfo, maxSets) == 20);
const _: () = assert!(offset_of!(VkDescriptorPoolCreateInfo, poolSizeCount) == 24);
const _: () = assert!(offset_of!(VkDescriptorPoolCreateInfo, pPoolSizes) == 32);
const _: () = assert!(size_of::<VkDescriptorSetAllocateInfo>() == 40);
const _: () = assert!(offset_of!(VkDescriptorSetAllocateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkDescriptorSetAllocateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkDescriptorSetAllocateInfo, descriptorPool) == 16);
const _: () = assert!(offset_of!(VkDescriptorSetAllocateInfo, descriptorSetCount) == 24);
const _: () = assert!(offset_of!(VkDescriptorSetAllocateInfo, pSetLayouts) == 32);
const _: () = assert!(size_of::<VkDescriptorBufferInfo>() == 24);
const _: () = assert!(offset_of!(VkDescriptorBufferInfo, buffer) == 0);
const _: () = assert!(offset_of!(VkDescriptorBufferInfo, offset) == 8);
const _: () = assert!(offset_of!(VkDescriptorBufferInfo, range) == 16);
const _: () = assert!(size_of::<VkDescriptorImageInfo>() == 24);
const _: () = assert!(offset_of!(VkDescriptorImageInfo, sampler) == 0);
const _: () = assert!(offset_of!(VkDescriptorImageInfo, imageView) == 8);
const _: () = assert!(offset_of!(VkDescriptorImageInfo, imageLayout) == 16);
const _: () = assert!(size_of::<VkWriteDescriptorSet>() == 64);
const _: () = assert!(offset_of!(VkWriteDescriptorSet, sType) == 0);
const _: () = assert!(offset_of!(VkWriteDescriptorSet, pNext) == 8);
const _: () = assert!(offset_of!(VkWriteDescriptorSet, dstSet) == 16);
const _: () = assert!(offset_of!(VkWriteDescriptorSet, dstBinding) == 24);
const _: () = assert!(offset_of!(VkWriteDescriptorSet, dstArrayElement) == 28);
const _: () = assert!(offset_of!(VkWriteDescriptorSet, descriptorCount) == 32);
const _: () = assert!(offset_of!(VkWriteDescriptorSet, descriptorType) == 36);
const _: () = assert!(offset_of!(VkWriteDescriptorSet, pImageInfo) == 40);
const _: () = assert!(offset_of!(VkWriteDescriptorSet, pBufferInfo) == 48);
const _: () = assert!(offset_of!(VkWriteDescriptorSet, pTexelBufferView) == 56);
const _: () = assert!(size_of::<VkCopyDescriptorSet>() == 56);
const _: () = assert!(offset_of!(VkCopyDescriptorSet, sType) == 0);
const _: () = assert!(offset_of!(VkCopyDescriptorSet, pNext) == 8);
const _: () = assert!(offset_of!(VkCopyDescriptorSet, srcSet) == 16);
const _: () = assert!(offset_of!(VkCopyDescriptorSet, srcBinding) == 24);
const _: () = assert!(offset_of!(VkCopyDescriptorSet, srcArrayElement) == 28);
const _: () = assert!(offset_of!(VkCopyDescriptorSet, dstSet) == 32);
const _: () = assert!(offset_of!(VkCopyDescriptorSet, dstBinding) == 40);
const _: () = assert!(offset_of!(VkCopyDescriptorSet, dstArrayElement) == 44);
const _: () = assert!(offset_of!(VkCopyDescriptorSet, descriptorCount) == 48);
const _: () = assert!(size_of::<VkSamplerCreateInfo>() == 80);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, magFilter) == 20);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, minFilter) == 24);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, mipmapMode) == 28);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, addressModeU) == 32);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, addressModeV) == 36);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, addressModeW) == 40);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, mipLodBias) == 44);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, anisotropyEnable) == 48);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, maxAnisotropy) == 52);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, compareEnable) == 56);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, compareOp) == 60);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, minLod) == 64);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, maxLod) == 68);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, borderColor) == 72);
const _: () = assert!(offset_of!(VkSamplerCreateInfo, unnormalizedCoordinates) == 76);
const _: () = assert!(size_of::<VkSamplerReductionModeCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkSamplerReductionModeCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSamplerReductionModeCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkSamplerReductionModeCreateInfo, reductionMode) == 16);
const _: () = assert!(size_of::<VkBufferViewCreateInfo>() == 56);
const _: () = assert!(offset_of!(VkBufferViewCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkBufferViewCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkBufferViewCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkBufferViewCreateInfo, buffer) == 24);
const _: () = assert!(offset_of!(VkBufferViewCreateInfo, format) == 32);
const _: () = assert!(offset_of!(VkBufferViewCreateInfo, offset) == 40);
const _: () = assert!(offset_of!(VkBufferViewCreateInfo, range) == 48);
const _: () = assert!(size_of::<VkEventCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkEventCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkEventCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkEventCreateInfo, flags) == 16);
const _: () = assert!(size_of::<VkPipelineCacheCreateInfo>() == 40);
const _: () = assert!(offset_of!(VkPipelineCacheCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineCacheCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineCacheCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineCacheCreateInfo, initialDataSize) == 24);
const _: () = assert!(offset_of!(VkPipelineCacheCreateInfo, pInitialData) == 32);
const _: () = assert!(size_of::<VkPipelineCacheHeaderVersionOne>() == 32);
const _: () = assert!(offset_of!(VkPipelineCacheHeaderVersionOne, headerSize) == 0);
const _: () = assert!(offset_of!(VkPipelineCacheHeaderVersionOne, headerVersion) == 4);
const _: () = assert!(offset_of!(VkPipelineCacheHeaderVersionOne, vendorID) == 8);
const _: () = assert!(offset_of!(VkPipelineCacheHeaderVersionOne, deviceID) == 12);
const _: () = assert!(offset_of!(VkPipelineCacheHeaderVersionOne, pipelineCacheUUID) == 16);
const _: () = assert!(size_of::<VkVertexInputBindingDescription>() == 12);
const _: () = assert!(offset_of!(VkVertexInputBindingDescription, binding) == 0);
const _: () = assert!(offset_of!(VkVertexInputBindingDescription, stride) == 4);
const _: () = assert!(offset_of!(VkVertexInputBindingDescription, inputRate) == 8);
const _: () = assert!(size_of::<VkVertexInputAttributeDescription>() == 16);
const _: () = assert!(offset_of!(VkVertexInputAttributeDescription, location) == 0);
const _: () = assert!(offset_of!(VkVertexInputAttributeDescription, binding) == 4);
const _: () = assert!(offset_of!(VkVertexInputAttributeDescription, format) == 8);
const _: () = assert!(offset_of!(VkVertexInputAttributeDescription, offset) == 12);
const _: () = assert!(size_of::<VkDrawIndirectCommand>() == 16);
const _: () = assert!(offset_of!(VkDrawIndirectCommand, vertexCount) == 0);
const _: () = assert!(offset_of!(VkDrawIndirectCommand, instanceCount) == 4);
const _: () = assert!(offset_of!(VkDrawIndirectCommand, firstVertex) == 8);
const _: () = assert!(offset_of!(VkDrawIndirectCommand, firstInstance) == 12);
const _: () = assert!(size_of::<VkDrawIndexedIndirectCommand>() == 20);
const _: () = assert!(offset_of!(VkDrawIndexedIndirectCommand, indexCount) == 0);
const _: () = assert!(offset_of!(VkDrawIndexedIndirectCommand, instanceCount) == 4);
const _: () = assert!(offset_of!(VkDrawIndexedIndirectCommand, firstIndex) == 8);
const _: () = assert!(offset_of!(VkDrawIndexedIndirectCommand, vertexOffset) == 12);
const _: () = assert!(offset_of!(VkDrawIndexedIndirectCommand, firstInstance) == 16);
const _: () = assert!(size_of::<VkRenderPassCreateInfo>() == 64);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo, attachmentCount) == 20);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo, pAttachments) == 24);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo, subpassCount) == 32);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo, pSubpasses) == 40);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo, dependencyCount) == 48);
const _: () = assert!(offset_of!(VkRenderPassCreateInfo, pDependencies) == 56);
const _: () = assert!(size_of::<VkAttachmentDescription>() == 36);
const _: () = assert!(offset_of!(VkAttachmentDescription, flags) == 0);
const _: () = assert!(offset_of!(VkAttachmentDescription, format) == 4);
const _: () = assert!(offset_of!(VkAttachmentDescription, samples) == 8);
const _: () = assert!(offset_of!(VkAttachmentDescription, loadOp) == 12);
const _: () = assert!(offset_of!(VkAttachmentDescription, storeOp) == 16);
const _: () = assert!(offset_of!(VkAttachmentDescription, stencilLoadOp) == 20);
const _: () = assert!(offset_of!(VkAttachmentDescription, stencilStoreOp) == 24);
const _: () = assert!(offset_of!(VkAttachmentDescription, initialLayout) == 28);
const _: () = assert!(offset_of!(VkAttachmentDescription, finalLayout) == 32);
const _: () = assert!(size_of::<VkSubpassDescription>() == 72);
const _: () = assert!(offset_of!(VkSubpassDescription, flags) == 0);
const _: () = assert!(offset_of!(VkSubpassDescription, pipelineBindPoint) == 4);
const _: () = assert!(offset_of!(VkSubpassDescription, inputAttachmentCount) == 8);
const _: () = assert!(offset_of!(VkSubpassDescription, pInputAttachments) == 16);
const _: () = assert!(offset_of!(VkSubpassDescription, colorAttachmentCount) == 24);
const _: () = assert!(offset_of!(VkSubpassDescription, pColorAttachments) == 32);
const _: () = assert!(offset_of!(VkSubpassDescription, pResolveAttachments) == 40);
const _: () = assert!(offset_of!(VkSubpassDescription, pDepthStencilAttachment) == 48);
const _: () = assert!(offset_of!(VkSubpassDescription, preserveAttachmentCount) == 56);
const _: () = assert!(offset_of!(VkSubpassDescription, pPreserveAttachments) == 64);
const _: () = assert!(size_of::<VkAttachmentReference>() == 8);
const _: () = assert!(offset_of!(VkAttachmentReference, attachment) == 0);
const _: () = assert!(offset_of!(VkAttachmentReference, layout) == 4);
const _: () = assert!(size_of::<VkSubpassDependency>() == 28);
const _: () = assert!(offset_of!(VkSubpassDependency, srcSubpass) == 0);
const _: () = assert!(offset_of!(VkSubpassDependency, dstSubpass) == 4);
const _: () = assert!(offset_of!(VkSubpassDependency, srcStageMask) == 8);
const _: () = assert!(offset_of!(VkSubpassDependency, dstStageMask) == 12);
const _: () = assert!(offset_of!(VkSubpassDependency, srcAccessMask) == 16);
const _: () = assert!(offset_of!(VkSubpassDependency, dstAccessMask) == 20);
const _: () = assert!(offset_of!(VkSubpassDependency, dependencyFlags) == 24);
const _: () = assert!(size_of::<VkFramebufferCreateInfo>() == 64);
const _: () = assert!(offset_of!(VkFramebufferCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkFramebufferCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkFramebufferCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkFramebufferCreateInfo, renderPass) == 24);
const _: () = assert!(offset_of!(VkFramebufferCreateInfo, attachmentCount) == 32);
const _: () = assert!(offset_of!(VkFramebufferCreateInfo, pAttachments) == 40);
const _: () = assert!(offset_of!(VkFramebufferCreateInfo, width) == 48);
const _: () = assert!(offset_of!(VkFramebufferCreateInfo, height) == 52);
const _: () = assert!(offset_of!(VkFramebufferCreateInfo, layers) == 56);
const _: () = assert!(size_of::<VkRenderPassBeginInfo>() == 64);
const _: () = assert!(offset_of!(VkRenderPassBeginInfo, sType) == 0);
const _: () = assert!(offset_of!(VkRenderPassBeginInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkRenderPassBeginInfo, renderPass) == 16);
const _: () = assert!(offset_of!(VkRenderPassBeginInfo, framebuffer) == 24);
const _: () = assert!(offset_of!(VkRenderPassBeginInfo, renderArea) == 32);
const _: () = assert!(offset_of!(VkRenderPassBeginInfo, clearValueCount) == 48);
const _: () = assert!(offset_of!(VkRenderPassBeginInfo, pClearValues) == 56);
const _: () = assert!(size_of::<VkImageSubresource>() == 12);
const _: () = assert!(offset_of!(VkImageSubresource, aspectMask) == 0);
const _: () = assert!(offset_of!(VkImageSubresource, mipLevel) == 4);
const _: () = assert!(offset_of!(VkImageSubresource, arrayLayer) == 8);
const _: () = assert!(size_of::<VkSubresourceLayout>() == 40);
const _: () = assert!(offset_of!(VkSubresourceLayout, offset) == 0);
const _: () = assert!(offset_of!(VkSubresourceLayout, size) == 8);
const _: () = assert!(offset_of!(VkSubresourceLayout, rowPitch) == 16);
const _: () = assert!(offset_of!(VkSubresourceLayout, arrayPitch) == 24);
const _: () = assert!(offset_of!(VkSubresourceLayout, depthPitch) == 32);
const _: () = assert!(size_of::<VkOffset3D>() == 12);
const _: () = assert!(offset_of!(VkOffset3D, x) == 0);
const _: () = assert!(offset_of!(VkOffset3D, y) == 4);
const _: () = assert!(offset_of!(VkOffset3D, z) == 8);
const _: () = assert!(size_of::<VkImageSubresourceLayers>() == 16);
const _: () = assert!(offset_of!(VkImageSubresourceLayers, aspectMask) == 0);
const _: () = assert!(offset_of!(VkImageSubresourceLayers, mipLevel) == 4);
const _: () = assert!(offset_of!(VkImageSubresourceLayers, baseArrayLayer) == 8);
const _: () = assert!(offset_of!(VkImageSubresourceLayers, layerCount) == 12);
const _: () = assert!(size_of::<VkBufferImageCopy>() == 56);
const _: () = assert!(offset_of!(VkBufferImageCopy, bufferOffset) == 0);
const _: () = assert!(offset_of!(VkBufferImageCopy, bufferRowLength) == 8);
const _: () = assert!(offset_of!(VkBufferImageCopy, bufferImageHeight) == 12);
const _: () = assert!(offset_of!(VkBufferImageCopy, imageSubresource) == 16);
const _: () = assert!(offset_of!(VkBufferImageCopy, imageOffset) == 32);
const _: () = assert!(offset_of!(VkBufferImageCopy, imageExtent) == 44);
const _: () = assert!(size_of::<VkClearAttachment>() == 24);
const _: () = assert!(offset_of!(VkClearAttachment, aspectMask) == 0);
const _: () = assert!(offset_of!(VkClearAttachment, colorAttachment) == 4);
const _: () = assert!(offset_of!(VkClearAttachment, clearValue) == 8);
const _: () = assert!(size_of::<VkClearRect>() == 24);
const _: () = assert!(offset_of!(VkClearRect, rect) == 0);
const _: () = assert!(offset_of!(VkClearRect, baseArrayLayer) == 16);
const _: () = assert!(offset_of!(VkClearRect, layerCount) == 20);
const _: () = assert!(size_of::<VkPipelineVertexInputStateCreateInfo>() == 48);
const _: () = assert!(offset_of!(VkPipelineVertexInputStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineVertexInputStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineVertexInputStateCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineVertexInputStateCreateInfo, vertexBindingDescriptionCount) == 20);
const _: () = assert!(offset_of!(VkPipelineVertexInputStateCreateInfo, pVertexBindingDescriptions) == 24);
const _: () = assert!(offset_of!(VkPipelineVertexInputStateCreateInfo, vertexAttributeDescriptionCount) == 32);
const _: () = assert!(offset_of!(VkPipelineVertexInputStateCreateInfo, pVertexAttributeDescriptions) == 40);
const _: () = assert!(size_of::<VkPipelineInputAssemblyStateCreateInfo>() == 32);
const _: () = assert!(offset_of!(VkPipelineInputAssemblyStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineInputAssemblyStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineInputAssemblyStateCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineInputAssemblyStateCreateInfo, topology) == 20);
const _: () = assert!(offset_of!(VkPipelineInputAssemblyStateCreateInfo, primitiveRestartEnable) == 24);
const _: () = assert!(size_of::<VkPipelineTessellationStateCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkPipelineTessellationStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineTessellationStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineTessellationStateCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineTessellationStateCreateInfo, patchControlPoints) == 20);
const _: () = assert!(size_of::<VkPipelineViewportStateCreateInfo>() == 48);
const _: () = assert!(offset_of!(VkPipelineViewportStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineViewportStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineViewportStateCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineViewportStateCreateInfo, viewportCount) == 20);
const _: () = assert!(offset_of!(VkPipelineViewportStateCreateInfo, pViewports) == 24);
const _: () = assert!(offset_of!(VkPipelineViewportStateCreateInfo, scissorCount) == 32);
const _: () = assert!(offset_of!(VkPipelineViewportStateCreateInfo, pScissors) == 40);
const _: () = assert!(size_of::<VkPipelineRasterizationStateCreateInfo>() == 64);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, depthClampEnable) == 20);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, rasterizerDiscardEnable) == 24);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, polygonMode) == 28);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, cullMode) == 32);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, frontFace) == 36);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, depthBiasEnable) == 40);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, depthBiasConstantFactor) == 44);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, depthBiasClamp) == 48);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, depthBiasSlopeFactor) == 52);
const _: () = assert!(offset_of!(VkPipelineRasterizationStateCreateInfo, lineWidth) == 56);
const _: () = assert!(size_of::<VkPipelineMultisampleStateCreateInfo>() == 48);
const _: () = assert!(offset_of!(VkPipelineMultisampleStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineMultisampleStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineMultisampleStateCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineMultisampleStateCreateInfo, rasterizationSamples) == 20);
const _: () = assert!(offset_of!(VkPipelineMultisampleStateCreateInfo, sampleShadingEnable) == 24);
const _: () = assert!(offset_of!(VkPipelineMultisampleStateCreateInfo, minSampleShading) == 28);
const _: () = assert!(offset_of!(VkPipelineMultisampleStateCreateInfo, pSampleMask) == 32);
const _: () = assert!(offset_of!(VkPipelineMultisampleStateCreateInfo, alphaToCoverageEnable) == 40);
const _: () = assert!(offset_of!(VkPipelineMultisampleStateCreateInfo, alphaToOneEnable) == 44);
const _: () = assert!(size_of::<VkPipelineDepthStencilStateCreateInfo>() == 104);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, depthTestEnable) == 20);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, depthWriteEnable) == 24);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, depthCompareOp) == 28);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, depthBoundsTestEnable) == 32);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, stencilTestEnable) == 36);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, front) == 40);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, back) == 68);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, minDepthBounds) == 96);
const _: () = assert!(offset_of!(VkPipelineDepthStencilStateCreateInfo, maxDepthBounds) == 100);
const _: () = assert!(size_of::<VkStencilOpState>() == 28);
const _: () = assert!(offset_of!(VkStencilOpState, failOp) == 0);
const _: () = assert!(offset_of!(VkStencilOpState, passOp) == 4);
const _: () = assert!(offset_of!(VkStencilOpState, depthFailOp) == 8);
const _: () = assert!(offset_of!(VkStencilOpState, compareOp) == 12);
const _: () = assert!(offset_of!(VkStencilOpState, compareMask) == 16);
const _: () = assert!(offset_of!(VkStencilOpState, writeMask) == 20);
const _: () = assert!(offset_of!(VkStencilOpState, reference) == 24);
const _: () = assert!(size_of::<VkPipelineColorBlendAttachmentState>() == 32);
const _: () = assert!(offset_of!(VkPipelineColorBlendAttachmentState, blendEnable) == 0);
const _: () = assert!(offset_of!(VkPipelineColorBlendAttachmentState, srcColorBlendFactor) == 4);
const _: () = assert!(offset_of!(VkPipelineColorBlendAttachmentState, dstColorBlendFactor) == 8);
const _: () = assert!(offset_of!(VkPipelineColorBlendAttachmentState, colorBlendOp) == 12);
const _: () = assert!(offset_of!(VkPipelineColorBlendAttachmentState, srcAlphaBlendFactor) == 16);
const _: () = assert!(offset_of!(VkPipelineColorBlendAttachmentState, dstAlphaBlendFactor) == 20);
const _: () = assert!(offset_of!(VkPipelineColorBlendAttachmentState, alphaBlendOp) == 24);
const _: () = assert!(offset_of!(VkPipelineColorBlendAttachmentState, colorWriteMask) == 28);
const _: () = assert!(size_of::<VkPipelineColorBlendStateCreateInfo>() == 56);
const _: () = assert!(offset_of!(VkPipelineColorBlendStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineColorBlendStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineColorBlendStateCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineColorBlendStateCreateInfo, logicOpEnable) == 20);
const _: () = assert!(offset_of!(VkPipelineColorBlendStateCreateInfo, logicOp) == 24);
const _: () = assert!(offset_of!(VkPipelineColorBlendStateCreateInfo, attachmentCount) == 28);
const _: () = assert!(offset_of!(VkPipelineColorBlendStateCreateInfo, pAttachments) == 32);
const _: () = assert!(offset_of!(VkPipelineColorBlendStateCreateInfo, blendConstants) == 40);
const _: () = assert!(size_of::<VkPipelineDynamicStateCreateInfo>() == 32);
const _: () = assert!(offset_of!(VkPipelineDynamicStateCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineDynamicStateCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineDynamicStateCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkPipelineDynamicStateCreateInfo, dynamicStateCount) == 20);
const _: () = assert!(offset_of!(VkPipelineDynamicStateCreateInfo, pDynamicStates) == 24);
const _: () = assert!(size_of::<VkGraphicsPipelineCreateInfo>() == 144);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, stageCount) == 20);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pStages) == 24);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pVertexInputState) == 32);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pInputAssemblyState) == 40);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pTessellationState) == 48);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pViewportState) == 56);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pRasterizationState) == 64);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pMultisampleState) == 72);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pDepthStencilState) == 80);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pColorBlendState) == 88);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, pDynamicState) == 96);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, layout) == 104);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, renderPass) == 112);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, subpass) == 120);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, basePipelineHandle) == 128);
const _: () = assert!(offset_of!(VkGraphicsPipelineCreateInfo, basePipelineIndex) == 136);
const _: () = assert!(size_of::<VkPipelineRenderingCreateInfo>() == 40);
const _: () = assert!(offset_of!(VkPipelineRenderingCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineRenderingCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineRenderingCreateInfo, viewMask) == 16);
const _: () = assert!(offset_of!(VkPipelineRenderingCreateInfo, colorAttachmentCount) == 20);
const _: () = assert!(offset_of!(VkPipelineRenderingCreateInfo, pColorAttachmentFormats) == 24);
const _: () = assert!(offset_of!(VkPipelineRenderingCreateInfo, depthAttachmentFormat) == 32);
const _: () = assert!(offset_of!(VkPipelineRenderingCreateInfo, stencilAttachmentFormat) == 36);
const _: () = assert!(size_of::<VkRenderPassMultiviewCreateInfo>() == 64);
const _: () = assert!(offset_of!(VkRenderPassMultiviewCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkRenderPassMultiviewCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkRenderPassMultiviewCreateInfo, subpassCount) == 16);
const _: () = assert!(offset_of!(VkRenderPassMultiviewCreateInfo, pViewMasks) == 24);
const _: () = assert!(offset_of!(VkRenderPassMultiviewCreateInfo, dependencyCount) == 32);
const _: () = assert!(offset_of!(VkRenderPassMultiviewCreateInfo, pViewOffsets) == 40);
const _: () = assert!(offset_of!(VkRenderPassMultiviewCreateInfo, correlationMaskCount) == 48);
const _: () = assert!(offset_of!(VkRenderPassMultiviewCreateInfo, pCorrelationMasks) == 56);
const _: () = assert!(size_of::<VkQueryPoolCreateInfo>() == 32);
const _: () = assert!(offset_of!(VkQueryPoolCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkQueryPoolCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkQueryPoolCreateInfo, flags) == 16);
const _: () = assert!(offset_of!(VkQueryPoolCreateInfo, queryType) == 20);
const _: () = assert!(offset_of!(VkQueryPoolCreateInfo, queryCount) == 24);
const _: () = assert!(offset_of!(VkQueryPoolCreateInfo, pipelineStatistics) == 28);
const _: () = assert!(size_of::<VkDeviceMemoryOpaqueCaptureAddressInfo>() == 24);
const _: () = assert!(offset_of!(VkDeviceMemoryOpaqueCaptureAddressInfo, sType) == 0);
const _: () = assert!(offset_of!(VkDeviceMemoryOpaqueCaptureAddressInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkDeviceMemoryOpaqueCaptureAddressInfo, memory) == 16);
const _: () = assert!(size_of::<VkRenderPassAttachmentBeginInfo>() == 32);
const _: () = assert!(offset_of!(VkRenderPassAttachmentBeginInfo, sType) == 0);
const _: () = assert!(offset_of!(VkRenderPassAttachmentBeginInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkRenderPassAttachmentBeginInfo, attachmentCount) == 16);
const _: () = assert!(offset_of!(VkRenderPassAttachmentBeginInfo, pAttachments) == 24);
const _: () = assert!(size_of::<VkAttachmentReferenceStencilLayout>() == 24);
const _: () = assert!(offset_of!(VkAttachmentReferenceStencilLayout, sType) == 0);
const _: () = assert!(offset_of!(VkAttachmentReferenceStencilLayout, pNext) == 8);
const _: () = assert!(offset_of!(VkAttachmentReferenceStencilLayout, stencilLayout) == 16);
const _: () = assert!(size_of::<VkConformanceVersion>() == 4);
const _: () = assert!(offset_of!(VkConformanceVersion, major) == 0);
const _: () = assert!(offset_of!(VkConformanceVersion, minor) == 1);
const _: () = assert!(offset_of!(VkConformanceVersion, subminor) == 2);
const _: () = assert!(offset_of!(VkConformanceVersion, patch) == 3);
const _: () = assert!(size_of::<VkPhysicalDeviceVulkan11Properties>() == 112);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, deviceUUID) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, driverUUID) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, deviceLUID) == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, deviceNodeMask) == 56);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, deviceLUIDValid) == 60);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, subgroupSize) == 64);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, subgroupSupportedStages) == 68);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, subgroupSupportedOperations) == 72);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, subgroupQuadOperationsInAllStages) == 76);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, pointClippingBehavior) == 80);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, maxMultiviewViewCount) == 84);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, maxMultiviewInstanceIndex) == 88);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, protectedNoFault) == 92);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, maxPerSetDescriptors) == 96);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan11Properties, maxMemoryAllocationSize) == 104);
const _: () = assert!(size_of::<VkPhysicalDeviceVulkan12Properties>() == 736);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, driverID) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, driverName) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, driverInfo) == 276);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, conformanceVersion) == 532);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, denormBehaviorIndependence) == 536);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, roundingModeIndependence) == 540);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderSignedZeroInfNanPreserveFloat16) == 544);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderSignedZeroInfNanPreserveFloat32) == 548);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderSignedZeroInfNanPreserveFloat64) == 552);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderDenormPreserveFloat16) == 556);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderDenormPreserveFloat32) == 560);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderDenormPreserveFloat64) == 564);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderDenormFlushToZeroFloat16) == 568);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderDenormFlushToZeroFloat32) == 572);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderDenormFlushToZeroFloat64) == 576);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderRoundingModeRTEFloat16) == 580);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderRoundingModeRTEFloat32) == 584);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderRoundingModeRTEFloat64) == 588);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderRoundingModeRTZFloat16) == 592);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderRoundingModeRTZFloat32) == 596);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderRoundingModeRTZFloat64) == 600);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxUpdateAfterBindDescriptorsInAllPools) == 604);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderUniformBufferArrayNonUniformIndexingNative) == 608);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderSampledImageArrayNonUniformIndexingNative) == 612);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderStorageBufferArrayNonUniformIndexingNative) == 616);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderStorageImageArrayNonUniformIndexingNative) == 620);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, shaderInputAttachmentArrayNonUniformIndexingNative) == 624);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, robustBufferAccessUpdateAfterBind) == 628);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, quadDivergentImplicitLod) == 632);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxPerStageDescriptorUpdateAfterBindSamplers) == 636);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxPerStageDescriptorUpdateAfterBindUniformBuffers) == 640);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxPerStageDescriptorUpdateAfterBindStorageBuffers) == 644);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxPerStageDescriptorUpdateAfterBindSampledImages) == 648);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxPerStageDescriptorUpdateAfterBindStorageImages) == 652);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxPerStageDescriptorUpdateAfterBindInputAttachments) == 656);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxPerStageUpdateAfterBindResources) == 660);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxDescriptorSetUpdateAfterBindSamplers) == 664);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxDescriptorSetUpdateAfterBindUniformBuffers) == 668);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxDescriptorSetUpdateAfterBindUniformBuffersDynamic) == 672);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxDescriptorSetUpdateAfterBindStorageBuffers) == 676);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxDescriptorSetUpdateAfterBindStorageBuffersDynamic) == 680);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxDescriptorSetUpdateAfterBindSampledImages) == 684);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxDescriptorSetUpdateAfterBindStorageImages) == 688);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxDescriptorSetUpdateAfterBindInputAttachments) == 692);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, supportedDepthResolveModes) == 696);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, supportedStencilResolveModes) == 700);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, independentResolveNone) == 704);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, independentResolve) == 708);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, filterMinmaxSingleComponentFormats) == 712);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, filterMinmaxImageComponentMapping) == 716);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, maxTimelineSemaphoreValueDifference) == 720);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan12Properties, framebufferIntegerColorSampleCounts) == 728);
const _: () = assert!(size_of::<VkPhysicalDeviceDriverProperties>() == 536);
const _: () = assert!(offset_of!(VkPhysicalDeviceDriverProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceDriverProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceDriverProperties, driverID) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceDriverProperties, driverName) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceDriverProperties, driverInfo) == 276);
const _: () = assert!(offset_of!(VkPhysicalDeviceDriverProperties, conformanceVersion) == 532);
const _: () = assert!(size_of::<VkPhysicalDeviceFloatControlsProperties>() == 88);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, denormBehaviorIndependence) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, roundingModeIndependence) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderSignedZeroInfNanPreserveFloat16) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderSignedZeroInfNanPreserveFloat32) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderSignedZeroInfNanPreserveFloat64) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderDenormPreserveFloat16) == 36);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderDenormPreserveFloat32) == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderDenormPreserveFloat64) == 44);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderDenormFlushToZeroFloat16) == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderDenormFlushToZeroFloat32) == 52);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderDenormFlushToZeroFloat64) == 56);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderRoundingModeRTEFloat16) == 60);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderRoundingModeRTEFloat32) == 64);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderRoundingModeRTEFloat64) == 68);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderRoundingModeRTZFloat16) == 72);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderRoundingModeRTZFloat32) == 76);
const _: () = assert!(offset_of!(VkPhysicalDeviceFloatControlsProperties, shaderRoundingModeRTZFloat64) == 80);
const _: () = assert!(size_of::<VkPhysicalDeviceDescriptorIndexingProperties>() == 112);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxUpdateAfterBindDescriptorsInAllPools) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, shaderUniformBufferArrayNonUniformIndexingNative) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, shaderSampledImageArrayNonUniformIndexingNative) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, shaderStorageBufferArrayNonUniformIndexingNative) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, shaderStorageImageArrayNonUniformIndexingNative) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, shaderInputAttachmentArrayNonUniformIndexingNative) == 36);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, robustBufferAccessUpdateAfterBind) == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, quadDivergentImplicitLod) == 44);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxPerStageDescriptorUpdateAfterBindSamplers) == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxPerStageDescriptorUpdateAfterBindUniformBuffers) == 52);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxPerStageDescriptorUpdateAfterBindStorageBuffers) == 56);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxPerStageDescriptorUpdateAfterBindSampledImages) == 60);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxPerStageDescriptorUpdateAfterBindStorageImages) == 64);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxPerStageDescriptorUpdateAfterBindInputAttachments) == 68);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxPerStageUpdateAfterBindResources) == 72);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxDescriptorSetUpdateAfterBindSamplers) == 76);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxDescriptorSetUpdateAfterBindUniformBuffers) == 80);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxDescriptorSetUpdateAfterBindUniformBuffersDynamic) == 84);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxDescriptorSetUpdateAfterBindStorageBuffers) == 88);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxDescriptorSetUpdateAfterBindStorageBuffersDynamic) == 92);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxDescriptorSetUpdateAfterBindSampledImages) == 96);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxDescriptorSetUpdateAfterBindStorageImages) == 100);
const _: () = assert!(offset_of!(VkPhysicalDeviceDescriptorIndexingProperties, maxDescriptorSetUpdateAfterBindInputAttachments) == 104);
const _: () = assert!(size_of::<VkPhysicalDeviceSamplerFilterMinmaxProperties>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceSamplerFilterMinmaxProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceSamplerFilterMinmaxProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceSamplerFilterMinmaxProperties, filterMinmaxSingleComponentFormats) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceSamplerFilterMinmaxProperties, filterMinmaxImageComponentMapping) == 20);
const _: () = assert!(size_of::<VkImageCopy>() == 68);
const _: () = assert!(offset_of!(VkImageCopy, srcSubresource) == 0);
const _: () = assert!(offset_of!(VkImageCopy, srcOffset) == 16);
const _: () = assert!(offset_of!(VkImageCopy, dstSubresource) == 28);
const _: () = assert!(offset_of!(VkImageCopy, dstOffset) == 44);
const _: () = assert!(offset_of!(VkImageCopy, extent) == 56);
const _: () = assert!(size_of::<VkImageBlit>() == 80);
const _: () = assert!(offset_of!(VkImageBlit, srcSubresource) == 0);
const _: () = assert!(offset_of!(VkImageBlit, srcOffsets) == 16);
const _: () = assert!(offset_of!(VkImageBlit, dstSubresource) == 40);
const _: () = assert!(offset_of!(VkImageBlit, dstOffsets) == 56);
const _: () = assert!(size_of::<VkImageResolve>() == 68);
const _: () = assert!(offset_of!(VkImageResolve, srcSubresource) == 0);
const _: () = assert!(offset_of!(VkImageResolve, srcOffset) == 16);
const _: () = assert!(offset_of!(VkImageResolve, dstSubresource) == 28);
const _: () = assert!(offset_of!(VkImageResolve, dstOffset) == 44);
const _: () = assert!(offset_of!(VkImageResolve, extent) == 56);
const _: () = assert!(size_of::<VkSparseMemoryBind>() == 40);
const _: () = assert!(offset_of!(VkSparseMemoryBind, resourceOffset) == 0);
const _: () = assert!(offset_of!(VkSparseMemoryBind, size) == 8);
const _: () = assert!(offset_of!(VkSparseMemoryBind, memory) == 16);
const _: () = assert!(offset_of!(VkSparseMemoryBind, memoryOffset) == 24);
const _: () = assert!(offset_of!(VkSparseMemoryBind, flags) == 32);
const _: () = assert!(size_of::<VkSparseBufferMemoryBindInfo>() == 24);
const _: () = assert!(offset_of!(VkSparseBufferMemoryBindInfo, buffer) == 0);
const _: () = assert!(offset_of!(VkSparseBufferMemoryBindInfo, bindCount) == 8);
const _: () = assert!(offset_of!(VkSparseBufferMemoryBindInfo, pBinds) == 16);
const _: () = assert!(size_of::<VkSparseImageOpaqueMemoryBindInfo>() == 24);
const _: () = assert!(offset_of!(VkSparseImageOpaqueMemoryBindInfo, image) == 0);
const _: () = assert!(offset_of!(VkSparseImageOpaqueMemoryBindInfo, bindCount) == 8);
const _: () = assert!(offset_of!(VkSparseImageOpaqueMemoryBindInfo, pBinds) == 16);
const _: () = assert!(size_of::<VkSparseImageMemoryBind>() == 64);
const _: () = assert!(offset_of!(VkSparseImageMemoryBind, subresource) == 0);
const _: () = assert!(offset_of!(VkSparseImageMemoryBind, offset) == 12);
const _: () = assert!(offset_of!(VkSparseImageMemoryBind, extent) == 24);
const _: () = assert!(offset_of!(VkSparseImageMemoryBind, memory) == 40);
const _: () = assert!(offset_of!(VkSparseImageMemoryBind, memoryOffset) == 48);
const _: () = assert!(offset_of!(VkSparseImageMemoryBind, flags) == 56);
const _: () = assert!(size_of::<VkSparseImageMemoryBindInfo>() == 24);
const _: () = assert!(offset_of!(VkSparseImageMemoryBindInfo, image) == 0);
const _: () = assert!(offset_of!(VkSparseImageMemoryBindInfo, bindCount) == 8);
const _: () = assert!(offset_of!(VkSparseImageMemoryBindInfo, pBinds) == 16);
const _: () = assert!(size_of::<VkBindSparseInfo>() == 96);
const _: () = assert!(offset_of!(VkBindSparseInfo, sType) == 0);
const _: () = assert!(offset_of!(VkBindSparseInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkBindSparseInfo, waitSemaphoreCount) == 16);
const _: () = assert!(offset_of!(VkBindSparseInfo, pWaitSemaphores) == 24);
const _: () = assert!(offset_of!(VkBindSparseInfo, bufferBindCount) == 32);
const _: () = assert!(offset_of!(VkBindSparseInfo, pBufferBinds) == 40);
const _: () = assert!(offset_of!(VkBindSparseInfo, imageOpaqueBindCount) == 48);
const _: () = assert!(offset_of!(VkBindSparseInfo, pImageOpaqueBinds) == 56);
const _: () = assert!(offset_of!(VkBindSparseInfo, imageBindCount) == 64);
const _: () = assert!(offset_of!(VkBindSparseInfo, pImageBinds) == 72);
const _: () = assert!(offset_of!(VkBindSparseInfo, signalSemaphoreCount) == 80);
const _: () = assert!(offset_of!(VkBindSparseInfo, pSignalSemaphores) == 88);
const _: () = assert!(size_of::<VkSurfaceCapabilitiesKHR>() == 52);
const _: () = assert!(offset_of!(VkSurfaceCapabilitiesKHR, minImageCount) == 0);
const _: () = assert!(offset_of!(VkSurfaceCapabilitiesKHR, maxImageCount) == 4);
const _: () = assert!(offset_of!(VkSurfaceCapabilitiesKHR, currentExtent) == 8);
const _: () = assert!(offset_of!(VkSurfaceCapabilitiesKHR, minImageExtent) == 16);
const _: () = assert!(offset_of!(VkSurfaceCapabilitiesKHR, maxImageExtent) == 24);
const _: () = assert!(offset_of!(VkSurfaceCapabilitiesKHR, maxImageArrayLayers) == 32);
const _: () = assert!(offset_of!(VkSurfaceCapabilitiesKHR, supportedTransforms) == 36);
const _: () = assert!(offset_of!(VkSurfaceCapabilitiesKHR, currentTransform) == 40);
const _: () = assert!(offset_of!(VkSurfaceCapabilitiesKHR, supportedCompositeAlpha) == 44);
const _: () = assert!(offset_of!(VkSurfaceCapabilitiesKHR, supportedUsageFlags) == 48);
const _: () = assert!(size_of::<VkSurfaceFormatKHR>() == 8);
const _: () = assert!(offset_of!(VkSurfaceFormatKHR, format) == 0);
const _: () = assert!(offset_of!(VkSurfaceFormatKHR, colorSpace) == 4);
const _: () = assert!(size_of::<VkWaylandSurfaceCreateInfoKHR>() == 40);
const _: () = assert!(offset_of!(VkWaylandSurfaceCreateInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkWaylandSurfaceCreateInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkWaylandSurfaceCreateInfoKHR, flags) == 16);
const _: () = assert!(offset_of!(VkWaylandSurfaceCreateInfoKHR, display) == 24);
const _: () = assert!(offset_of!(VkWaylandSurfaceCreateInfoKHR, surface) == 32);
const _: () = assert!(size_of::<VkSwapchainCreateInfoKHR>() == 104);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, flags) == 16);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, surface) == 24);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, minImageCount) == 32);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, imageFormat) == 36);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, imageColorSpace) == 40);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, imageExtent) == 44);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, imageArrayLayers) == 52);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, imageUsage) == 56);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, imageSharingMode) == 60);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, queueFamilyIndexCount) == 64);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, pQueueFamilyIndices) == 72);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, preTransform) == 80);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, compositeAlpha) == 84);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, presentMode) == 88);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, clipped) == 92);
const _: () = assert!(offset_of!(VkSwapchainCreateInfoKHR, oldSwapchain) == 96);
const _: () = assert!(size_of::<VkPresentInfoKHR>() == 64);
const _: () = assert!(offset_of!(VkPresentInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkPresentInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkPresentInfoKHR, waitSemaphoreCount) == 16);
const _: () = assert!(offset_of!(VkPresentInfoKHR, pWaitSemaphores) == 24);
const _: () = assert!(offset_of!(VkPresentInfoKHR, swapchainCount) == 32);
const _: () = assert!(offset_of!(VkPresentInfoKHR, pSwapchains) == 40);
const _: () = assert!(offset_of!(VkPresentInfoKHR, pImageIndices) == 48);
const _: () = assert!(offset_of!(VkPresentInfoKHR, pResults) == 56);
const _: () = assert!(size_of::<VkAcquireNextImageInfoKHR>() == 56);
const _: () = assert!(offset_of!(VkAcquireNextImageInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkAcquireNextImageInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkAcquireNextImageInfoKHR, swapchain) == 16);
const _: () = assert!(offset_of!(VkAcquireNextImageInfoKHR, timeout) == 24);
const _: () = assert!(offset_of!(VkAcquireNextImageInfoKHR, semaphore) == 32);
const _: () = assert!(offset_of!(VkAcquireNextImageInfoKHR, fence) == 40);
const _: () = assert!(offset_of!(VkAcquireNextImageInfoKHR, deviceMask) == 48);
const _: () = assert!(size_of::<VkDeviceGroupPresentCapabilitiesKHR>() == 152);
const _: () = assert!(offset_of!(VkDeviceGroupPresentCapabilitiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkDeviceGroupPresentCapabilitiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkDeviceGroupPresentCapabilitiesKHR, presentMask) == 16);
const _: () = assert!(offset_of!(VkDeviceGroupPresentCapabilitiesKHR, modes) == 144);
const _: () = assert!(size_of::<VkImageSwapchainCreateInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkImageSwapchainCreateInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkImageSwapchainCreateInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkImageSwapchainCreateInfoKHR, swapchain) == 16);
const _: () = assert!(size_of::<VkBindImageMemorySwapchainInfoKHR>() == 32);
const _: () = assert!(offset_of!(VkBindImageMemorySwapchainInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkBindImageMemorySwapchainInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkBindImageMemorySwapchainInfoKHR, swapchain) == 16);
const _: () = assert!(offset_of!(VkBindImageMemorySwapchainInfoKHR, imageIndex) == 24);
const _: () = assert!(size_of::<VkImageViewUsageCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkImageViewUsageCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkImageViewUsageCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkImageViewUsageCreateInfo, usage) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceToolProperties>() == 1048);
const _: () = assert!(offset_of!(VkPhysicalDeviceToolProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceToolProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceToolProperties, name) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceToolProperties, version) == 272);
const _: () = assert!(offset_of!(VkPhysicalDeviceToolProperties, purposes) == 528);
const _: () = assert!(offset_of!(VkPhysicalDeviceToolProperties, description) == 532);
const _: () = assert!(offset_of!(VkPhysicalDeviceToolProperties, layer) == 788);
const _: () = assert!(size_of::<VkPrivateDataSlotCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkPrivateDataSlotCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPrivateDataSlotCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPrivateDataSlotCreateInfo, flags) == 16);
const _: () = assert!(size_of::<VkMemoryBarrier2>() == 48);
const _: () = assert!(offset_of!(VkMemoryBarrier2, sType) == 0);
const _: () = assert!(offset_of!(VkMemoryBarrier2, pNext) == 8);
const _: () = assert!(offset_of!(VkMemoryBarrier2, srcStageMask) == 16);
const _: () = assert!(offset_of!(VkMemoryBarrier2, srcAccessMask) == 24);
const _: () = assert!(offset_of!(VkMemoryBarrier2, dstStageMask) == 32);
const _: () = assert!(offset_of!(VkMemoryBarrier2, dstAccessMask) == 40);
const _: () = assert!(size_of::<VkBufferMemoryBarrier2>() == 80);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, sType) == 0);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, pNext) == 8);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, srcStageMask) == 16);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, srcAccessMask) == 24);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, dstStageMask) == 32);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, dstAccessMask) == 40);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, srcQueueFamilyIndex) == 48);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, dstQueueFamilyIndex) == 52);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, buffer) == 56);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, offset) == 64);
const _: () = assert!(offset_of!(VkBufferMemoryBarrier2, size) == 72);
const _: () = assert!(size_of::<VkImageMemoryBarrier2>() == 96);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, sType) == 0);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, pNext) == 8);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, srcStageMask) == 16);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, srcAccessMask) == 24);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, dstStageMask) == 32);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, dstAccessMask) == 40);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, oldLayout) == 48);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, newLayout) == 52);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, srcQueueFamilyIndex) == 56);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, dstQueueFamilyIndex) == 60);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, image) == 64);
const _: () = assert!(offset_of!(VkImageMemoryBarrier2, subresourceRange) == 72);
const _: () = assert!(size_of::<VkDependencyInfo>() == 64);
const _: () = assert!(offset_of!(VkDependencyInfo, sType) == 0);
const _: () = assert!(offset_of!(VkDependencyInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkDependencyInfo, dependencyFlags) == 16);
const _: () = assert!(offset_of!(VkDependencyInfo, memoryBarrierCount) == 20);
const _: () = assert!(offset_of!(VkDependencyInfo, pMemoryBarriers) == 24);
const _: () = assert!(offset_of!(VkDependencyInfo, bufferMemoryBarrierCount) == 32);
const _: () = assert!(offset_of!(VkDependencyInfo, pBufferMemoryBarriers) == 40);
const _: () = assert!(offset_of!(VkDependencyInfo, imageMemoryBarrierCount) == 48);
const _: () = assert!(offset_of!(VkDependencyInfo, pImageMemoryBarriers) == 56);
const _: () = assert!(size_of::<VkSemaphoreSubmitInfo>() == 48);
const _: () = assert!(offset_of!(VkSemaphoreSubmitInfo, sType) == 0);
const _: () = assert!(offset_of!(VkSemaphoreSubmitInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkSemaphoreSubmitInfo, semaphore) == 16);
const _: () = assert!(offset_of!(VkSemaphoreSubmitInfo, value) == 24);
const _: () = assert!(offset_of!(VkSemaphoreSubmitInfo, stageMask) == 32);
const _: () = assert!(offset_of!(VkSemaphoreSubmitInfo, deviceIndex) == 40);
const _: () = assert!(size_of::<VkCommandBufferSubmitInfo>() == 32);
const _: () = assert!(offset_of!(VkCommandBufferSubmitInfo, sType) == 0);
const _: () = assert!(offset_of!(VkCommandBufferSubmitInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkCommandBufferSubmitInfo, commandBuffer) == 16);
const _: () = assert!(offset_of!(VkCommandBufferSubmitInfo, deviceMask) == 24);
const _: () = assert!(size_of::<VkSubmitInfo2>() == 64);
const _: () = assert!(offset_of!(VkSubmitInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkSubmitInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkSubmitInfo2, flags) == 16);
const _: () = assert!(offset_of!(VkSubmitInfo2, waitSemaphoreInfoCount) == 20);
const _: () = assert!(offset_of!(VkSubmitInfo2, pWaitSemaphoreInfos) == 24);
const _: () = assert!(offset_of!(VkSubmitInfo2, commandBufferInfoCount) == 32);
const _: () = assert!(offset_of!(VkSubmitInfo2, pCommandBufferInfos) == 40);
const _: () = assert!(offset_of!(VkSubmitInfo2, signalSemaphoreInfoCount) == 48);
const _: () = assert!(offset_of!(VkSubmitInfo2, pSignalSemaphoreInfos) == 56);
const _: () = assert!(size_of::<VkBufferCopy2>() == 40);
const _: () = assert!(offset_of!(VkBufferCopy2, sType) == 0);
const _: () = assert!(offset_of!(VkBufferCopy2, pNext) == 8);
const _: () = assert!(offset_of!(VkBufferCopy2, srcOffset) == 16);
const _: () = assert!(offset_of!(VkBufferCopy2, dstOffset) == 24);
const _: () = assert!(offset_of!(VkBufferCopy2, size) == 32);
const _: () = assert!(size_of::<VkCopyBufferInfo2>() == 48);
const _: () = assert!(offset_of!(VkCopyBufferInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkCopyBufferInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkCopyBufferInfo2, srcBuffer) == 16);
const _: () = assert!(offset_of!(VkCopyBufferInfo2, dstBuffer) == 24);
const _: () = assert!(offset_of!(VkCopyBufferInfo2, regionCount) == 32);
const _: () = assert!(offset_of!(VkCopyBufferInfo2, pRegions) == 40);
const _: () = assert!(size_of::<VkImageCopy2>() == 88);
const _: () = assert!(offset_of!(VkImageCopy2, sType) == 0);
const _: () = assert!(offset_of!(VkImageCopy2, pNext) == 8);
const _: () = assert!(offset_of!(VkImageCopy2, srcSubresource) == 16);
const _: () = assert!(offset_of!(VkImageCopy2, srcOffset) == 32);
const _: () = assert!(offset_of!(VkImageCopy2, dstSubresource) == 44);
const _: () = assert!(offset_of!(VkImageCopy2, dstOffset) == 60);
const _: () = assert!(offset_of!(VkImageCopy2, extent) == 72);
const _: () = assert!(size_of::<VkCopyImageInfo2>() == 56);
const _: () = assert!(offset_of!(VkCopyImageInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkCopyImageInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkCopyImageInfo2, srcImage) == 16);
const _: () = assert!(offset_of!(VkCopyImageInfo2, srcImageLayout) == 24);
const _: () = assert!(offset_of!(VkCopyImageInfo2, dstImage) == 32);
const _: () = assert!(offset_of!(VkCopyImageInfo2, dstImageLayout) == 40);
const _: () = assert!(offset_of!(VkCopyImageInfo2, regionCount) == 44);
const _: () = assert!(offset_of!(VkCopyImageInfo2, pRegions) == 48);
const _: () = assert!(size_of::<VkBufferImageCopy2>() == 72);
const _: () = assert!(offset_of!(VkBufferImageCopy2, sType) == 0);
const _: () = assert!(offset_of!(VkBufferImageCopy2, pNext) == 8);
const _: () = assert!(offset_of!(VkBufferImageCopy2, bufferOffset) == 16);
const _: () = assert!(offset_of!(VkBufferImageCopy2, bufferRowLength) == 24);
const _: () = assert!(offset_of!(VkBufferImageCopy2, bufferImageHeight) == 28);
const _: () = assert!(offset_of!(VkBufferImageCopy2, imageSubresource) == 32);
const _: () = assert!(offset_of!(VkBufferImageCopy2, imageOffset) == 48);
const _: () = assert!(offset_of!(VkBufferImageCopy2, imageExtent) == 60);
const _: () = assert!(size_of::<VkCopyBufferToImageInfo2>() == 48);
const _: () = assert!(offset_of!(VkCopyBufferToImageInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkCopyBufferToImageInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkCopyBufferToImageInfo2, srcBuffer) == 16);
const _: () = assert!(offset_of!(VkCopyBufferToImageInfo2, dstImage) == 24);
const _: () = assert!(offset_of!(VkCopyBufferToImageInfo2, dstImageLayout) == 32);
const _: () = assert!(offset_of!(VkCopyBufferToImageInfo2, regionCount) == 36);
const _: () = assert!(offset_of!(VkCopyBufferToImageInfo2, pRegions) == 40);
const _: () = assert!(size_of::<VkCopyImageToBufferInfo2>() == 56);
const _: () = assert!(offset_of!(VkCopyImageToBufferInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkCopyImageToBufferInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkCopyImageToBufferInfo2, srcImage) == 16);
const _: () = assert!(offset_of!(VkCopyImageToBufferInfo2, srcImageLayout) == 24);
const _: () = assert!(offset_of!(VkCopyImageToBufferInfo2, dstBuffer) == 32);
const _: () = assert!(offset_of!(VkCopyImageToBufferInfo2, regionCount) == 40);
const _: () = assert!(offset_of!(VkCopyImageToBufferInfo2, pRegions) == 48);
const _: () = assert!(size_of::<VkImageBlit2>() == 96);
const _: () = assert!(offset_of!(VkImageBlit2, sType) == 0);
const _: () = assert!(offset_of!(VkImageBlit2, pNext) == 8);
const _: () = assert!(offset_of!(VkImageBlit2, srcSubresource) == 16);
const _: () = assert!(offset_of!(VkImageBlit2, srcOffsets) == 32);
const _: () = assert!(offset_of!(VkImageBlit2, dstSubresource) == 56);
const _: () = assert!(offset_of!(VkImageBlit2, dstOffsets) == 72);
const _: () = assert!(size_of::<VkBlitImageInfo2>() == 64);
const _: () = assert!(offset_of!(VkBlitImageInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkBlitImageInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkBlitImageInfo2, srcImage) == 16);
const _: () = assert!(offset_of!(VkBlitImageInfo2, srcImageLayout) == 24);
const _: () = assert!(offset_of!(VkBlitImageInfo2, dstImage) == 32);
const _: () = assert!(offset_of!(VkBlitImageInfo2, dstImageLayout) == 40);
const _: () = assert!(offset_of!(VkBlitImageInfo2, regionCount) == 44);
const _: () = assert!(offset_of!(VkBlitImageInfo2, pRegions) == 48);
const _: () = assert!(offset_of!(VkBlitImageInfo2, filter) == 56);
const _: () = assert!(size_of::<VkImageResolve2>() == 88);
const _: () = assert!(offset_of!(VkImageResolve2, sType) == 0);
const _: () = assert!(offset_of!(VkImageResolve2, pNext) == 8);
const _: () = assert!(offset_of!(VkImageResolve2, srcSubresource) == 16);
const _: () = assert!(offset_of!(VkImageResolve2, srcOffset) == 32);
const _: () = assert!(offset_of!(VkImageResolve2, dstSubresource) == 44);
const _: () = assert!(offset_of!(VkImageResolve2, dstOffset) == 60);
const _: () = assert!(offset_of!(VkImageResolve2, extent) == 72);
const _: () = assert!(size_of::<VkResolveImageInfo2>() == 56);
const _: () = assert!(offset_of!(VkResolveImageInfo2, sType) == 0);
const _: () = assert!(offset_of!(VkResolveImageInfo2, pNext) == 8);
const _: () = assert!(offset_of!(VkResolveImageInfo2, srcImage) == 16);
const _: () = assert!(offset_of!(VkResolveImageInfo2, srcImageLayout) == 24);
const _: () = assert!(offset_of!(VkResolveImageInfo2, dstImage) == 32);
const _: () = assert!(offset_of!(VkResolveImageInfo2, dstImageLayout) == 40);
const _: () = assert!(offset_of!(VkResolveImageInfo2, regionCount) == 44);
const _: () = assert!(offset_of!(VkResolveImageInfo2, pRegions) == 48);
const _: () = assert!(size_of::<VkDeviceBufferMemoryRequirements>() == 24);
const _: () = assert!(offset_of!(VkDeviceBufferMemoryRequirements, sType) == 0);
const _: () = assert!(offset_of!(VkDeviceBufferMemoryRequirements, pNext) == 8);
const _: () = assert!(offset_of!(VkDeviceBufferMemoryRequirements, pCreateInfo) == 16);
const _: () = assert!(size_of::<VkDeviceImageMemoryRequirements>() == 32);
const _: () = assert!(offset_of!(VkDeviceImageMemoryRequirements, sType) == 0);
const _: () = assert!(offset_of!(VkDeviceImageMemoryRequirements, pNext) == 8);
const _: () = assert!(offset_of!(VkDeviceImageMemoryRequirements, pCreateInfo) == 16);
const _: () = assert!(offset_of!(VkDeviceImageMemoryRequirements, planeAspect) == 24);
const _: () = assert!(size_of::<VkPhysicalDeviceVulkan13Properties>() == 216);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, minSubgroupSize) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, maxSubgroupSize) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, maxComputeWorkgroupSubgroups) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, requiredSubgroupSizeStages) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, maxInlineUniformBlockSize) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, maxPerStageDescriptorInlineUniformBlocks) == 36);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, maxPerStageDescriptorUpdateAfterBindInlineUniformBlocks) == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, maxDescriptorSetInlineUniformBlocks) == 44);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, maxDescriptorSetUpdateAfterBindInlineUniformBlocks) == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, maxInlineUniformTotalSize) == 52);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct8BitUnsignedAccelerated) == 56);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct8BitSignedAccelerated) == 60);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct8BitMixedSignednessAccelerated) == 64);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct4x8BitPackedUnsignedAccelerated) == 68);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct4x8BitPackedSignedAccelerated) == 72);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct4x8BitPackedMixedSignednessAccelerated) == 76);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct16BitUnsignedAccelerated) == 80);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct16BitSignedAccelerated) == 84);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct16BitMixedSignednessAccelerated) == 88);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct32BitUnsignedAccelerated) == 92);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct32BitSignedAccelerated) == 96);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct32BitMixedSignednessAccelerated) == 100);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct64BitUnsignedAccelerated) == 104);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct64BitSignedAccelerated) == 108);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProduct64BitMixedSignednessAccelerated) == 112);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating8BitUnsignedAccelerated) == 116);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating8BitSignedAccelerated) == 120);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating8BitMixedSignednessAccelerated) == 124);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating4x8BitPackedUnsignedAccelerated) == 128);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating4x8BitPackedSignedAccelerated) == 132);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating4x8BitPackedMixedSignednessAccelerated) == 136);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating16BitUnsignedAccelerated) == 140);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating16BitSignedAccelerated) == 144);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating16BitMixedSignednessAccelerated) == 148);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating32BitUnsignedAccelerated) == 152);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating32BitSignedAccelerated) == 156);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating32BitMixedSignednessAccelerated) == 160);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating64BitUnsignedAccelerated) == 164);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating64BitSignedAccelerated) == 168);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, integerDotProductAccumulatingSaturating64BitMixedSignednessAccelerated) == 172);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, storageTexelBufferOffsetAlignmentBytes) == 176);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, storageTexelBufferOffsetSingleTexelAlignment) == 184);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, uniformTexelBufferOffsetAlignmentBytes) == 192);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, uniformTexelBufferOffsetSingleTexelAlignment) == 200);
const _: () = assert!(offset_of!(VkPhysicalDeviceVulkan13Properties, maxBufferSize) == 208);
const _: () = assert!(size_of::<VkPhysicalDeviceMaintenance4Properties>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance4Properties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance4Properties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceMaintenance4Properties, maxBufferSize) == 16);
const _: () = assert!(size_of::<VkPhysicalDeviceSubgroupSizeControlProperties>() == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupSizeControlProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupSizeControlProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupSizeControlProperties, minSubgroupSize) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupSizeControlProperties, maxSubgroupSize) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupSizeControlProperties, maxComputeWorkgroupSubgroups) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceSubgroupSizeControlProperties, requiredSubgroupSizeStages) == 28);
const _: () = assert!(size_of::<VkPhysicalDeviceCooperativeMatrixPropertiesKHR>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceCooperativeMatrixPropertiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceCooperativeMatrixPropertiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceCooperativeMatrixPropertiesKHR, cooperativeMatrixSupportedStages) == 16);
const _: () = assert!(size_of::<VkCooperativeMatrixPropertiesKHR>() == 56);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, MSize) == 16);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, NSize) == 20);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, KSize) == 24);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, AType) == 28);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, BType) == 32);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, CType) == 36);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, ResultType) == 40);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, saturatingAccumulation) == 44);
const _: () = assert!(offset_of!(VkCooperativeMatrixPropertiesKHR, scope) == 48);
const _: () = assert!(size_of::<VkPhysicalDeviceInlineUniformBlockProperties>() == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceInlineUniformBlockProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceInlineUniformBlockProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceInlineUniformBlockProperties, maxInlineUniformBlockSize) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceInlineUniformBlockProperties, maxPerStageDescriptorInlineUniformBlocks) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceInlineUniformBlockProperties, maxPerStageDescriptorUpdateAfterBindInlineUniformBlocks) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceInlineUniformBlockProperties, maxDescriptorSetInlineUniformBlocks) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceInlineUniformBlockProperties, maxDescriptorSetUpdateAfterBindInlineUniformBlocks) == 32);
const _: () = assert!(size_of::<VkPhysicalDeviceTexelBufferAlignmentProperties>() == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceTexelBufferAlignmentProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceTexelBufferAlignmentProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceTexelBufferAlignmentProperties, storageTexelBufferOffsetAlignmentBytes) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceTexelBufferAlignmentProperties, storageTexelBufferOffsetSingleTexelAlignment) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceTexelBufferAlignmentProperties, uniformTexelBufferOffsetAlignmentBytes) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceTexelBufferAlignmentProperties, uniformTexelBufferOffsetSingleTexelAlignment) == 40);
const _: () = assert!(size_of::<VkPhysicalDeviceShaderIntegerDotProductProperties>() == 136);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct8BitUnsignedAccelerated) == 16);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct8BitSignedAccelerated) == 20);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct8BitMixedSignednessAccelerated) == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct4x8BitPackedUnsignedAccelerated) == 28);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct4x8BitPackedSignedAccelerated) == 32);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct4x8BitPackedMixedSignednessAccelerated) == 36);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct16BitUnsignedAccelerated) == 40);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct16BitSignedAccelerated) == 44);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct16BitMixedSignednessAccelerated) == 48);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct32BitUnsignedAccelerated) == 52);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct32BitSignedAccelerated) == 56);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct32BitMixedSignednessAccelerated) == 60);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct64BitUnsignedAccelerated) == 64);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct64BitSignedAccelerated) == 68);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProduct64BitMixedSignednessAccelerated) == 72);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating8BitUnsignedAccelerated) == 76);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating8BitSignedAccelerated) == 80);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating8BitMixedSignednessAccelerated) == 84);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating4x8BitPackedUnsignedAccelerated) == 88);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating4x8BitPackedSignedAccelerated) == 92);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating4x8BitPackedMixedSignednessAccelerated) == 96);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating16BitUnsignedAccelerated) == 100);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating16BitSignedAccelerated) == 104);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating16BitMixedSignednessAccelerated) == 108);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating32BitUnsignedAccelerated) == 112);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating32BitSignedAccelerated) == 116);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating32BitMixedSignednessAccelerated) == 120);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating64BitUnsignedAccelerated) == 124);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating64BitSignedAccelerated) == 128);
const _: () = assert!(offset_of!(VkPhysicalDeviceShaderIntegerDotProductProperties, integerDotProductAccumulatingSaturating64BitMixedSignednessAccelerated) == 132);
const _: () = assert!(size_of::<VkPipelineShaderStageRequiredSubgroupSizeCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkPipelineShaderStageRequiredSubgroupSizeCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkPipelineShaderStageRequiredSubgroupSizeCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkPipelineShaderStageRequiredSubgroupSizeCreateInfo, requiredSubgroupSize) == 16);
const _: () = assert!(size_of::<VkWriteDescriptorSetInlineUniformBlock>() == 32);
const _: () = assert!(offset_of!(VkWriteDescriptorSetInlineUniformBlock, sType) == 0);
const _: () = assert!(offset_of!(VkWriteDescriptorSetInlineUniformBlock, pNext) == 8);
const _: () = assert!(offset_of!(VkWriteDescriptorSetInlineUniformBlock, dataSize) == 16);
const _: () = assert!(offset_of!(VkWriteDescriptorSetInlineUniformBlock, pData) == 24);
const _: () = assert!(size_of::<VkDescriptorPoolInlineUniformBlockCreateInfo>() == 24);
const _: () = assert!(offset_of!(VkDescriptorPoolInlineUniformBlockCreateInfo, sType) == 0);
const _: () = assert!(offset_of!(VkDescriptorPoolInlineUniformBlockCreateInfo, pNext) == 8);
const _: () = assert!(offset_of!(VkDescriptorPoolInlineUniformBlockCreateInfo, maxInlineUniformBlockBindings) == 16);
const _: () = assert!(size_of::<VkQueueFamilyQueryResultStatusPropertiesKHR>() == 24);
const _: () = assert!(offset_of!(VkQueueFamilyQueryResultStatusPropertiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkQueueFamilyQueryResultStatusPropertiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkQueueFamilyQueryResultStatusPropertiesKHR, queryResultStatusSupport) == 16);
const _: () = assert!(size_of::<VkQueueFamilyVideoPropertiesKHR>() == 24);
const _: () = assert!(offset_of!(VkQueueFamilyVideoPropertiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkQueueFamilyVideoPropertiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkQueueFamilyVideoPropertiesKHR, videoCodecOperations) == 16);
const _: () = assert!(size_of::<VkVideoProfileInfoKHR>() == 32);
const _: () = assert!(offset_of!(VkVideoProfileInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoProfileInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoProfileInfoKHR, videoCodecOperation) == 16);
const _: () = assert!(offset_of!(VkVideoProfileInfoKHR, chromaSubsampling) == 20);
const _: () = assert!(offset_of!(VkVideoProfileInfoKHR, lumaBitDepth) == 24);
const _: () = assert!(offset_of!(VkVideoProfileInfoKHR, chromaBitDepth) == 28);
const _: () = assert!(size_of::<VkVideoProfileListInfoKHR>() == 32);
const _: () = assert!(offset_of!(VkVideoProfileListInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoProfileListInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoProfileListInfoKHR, profileCount) == 16);
const _: () = assert!(offset_of!(VkVideoProfileListInfoKHR, pProfiles) == 24);
const _: () = assert!(size_of::<VkVideoCapabilitiesKHR>() == 336);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, flags) == 16);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, minBitstreamBufferOffsetAlignment) == 24);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, minBitstreamBufferSizeAlignment) == 32);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, pictureAccessGranularity) == 40);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, minCodedExtent) == 48);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, maxCodedExtent) == 56);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, maxDpbSlots) == 64);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, maxActiveReferencePictures) == 68);
const _: () = assert!(offset_of!(VkVideoCapabilitiesKHR, stdHeaderVersion) == 72);
const _: () = assert!(size_of::<VkPhysicalDeviceVideoFormatInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkPhysicalDeviceVideoFormatInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkPhysicalDeviceVideoFormatInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkPhysicalDeviceVideoFormatInfoKHR, imageUsage) == 16);
const _: () = assert!(size_of::<VkVideoFormatPropertiesKHR>() == 56);
const _: () = assert!(offset_of!(VkVideoFormatPropertiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoFormatPropertiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoFormatPropertiesKHR, format) == 16);
const _: () = assert!(offset_of!(VkVideoFormatPropertiesKHR, componentMapping) == 20);
const _: () = assert!(offset_of!(VkVideoFormatPropertiesKHR, imageCreateFlags) == 36);
const _: () = assert!(offset_of!(VkVideoFormatPropertiesKHR, imageType) == 40);
const _: () = assert!(offset_of!(VkVideoFormatPropertiesKHR, imageTiling) == 44);
const _: () = assert!(offset_of!(VkVideoFormatPropertiesKHR, imageUsageFlags) == 48);
const _: () = assert!(size_of::<VkVideoPictureResourceInfoKHR>() == 48);
const _: () = assert!(offset_of!(VkVideoPictureResourceInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoPictureResourceInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoPictureResourceInfoKHR, codedOffset) == 16);
const _: () = assert!(offset_of!(VkVideoPictureResourceInfoKHR, codedExtent) == 24);
const _: () = assert!(offset_of!(VkVideoPictureResourceInfoKHR, baseArrayLayer) == 32);
const _: () = assert!(offset_of!(VkVideoPictureResourceInfoKHR, imageViewBinding) == 40);
const _: () = assert!(size_of::<VkVideoReferenceSlotInfoKHR>() == 32);
const _: () = assert!(offset_of!(VkVideoReferenceSlotInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoReferenceSlotInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoReferenceSlotInfoKHR, slotIndex) == 16);
const _: () = assert!(offset_of!(VkVideoReferenceSlotInfoKHR, pPictureResource) == 24);
const _: () = assert!(size_of::<VkVideoSessionMemoryRequirementsKHR>() == 48);
const _: () = assert!(offset_of!(VkVideoSessionMemoryRequirementsKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoSessionMemoryRequirementsKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoSessionMemoryRequirementsKHR, memoryBindIndex) == 16);
const _: () = assert!(offset_of!(VkVideoSessionMemoryRequirementsKHR, memoryRequirements) == 24);
const _: () = assert!(size_of::<VkBindVideoSessionMemoryInfoKHR>() == 48);
const _: () = assert!(offset_of!(VkBindVideoSessionMemoryInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkBindVideoSessionMemoryInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkBindVideoSessionMemoryInfoKHR, memoryBindIndex) == 16);
const _: () = assert!(offset_of!(VkBindVideoSessionMemoryInfoKHR, memory) == 24);
const _: () = assert!(offset_of!(VkBindVideoSessionMemoryInfoKHR, memoryOffset) == 32);
const _: () = assert!(offset_of!(VkBindVideoSessionMemoryInfoKHR, memorySize) == 40);
const _: () = assert!(size_of::<VkVideoSessionCreateInfoKHR>() == 64);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, queueFamilyIndex) == 16);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, flags) == 20);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, pVideoProfile) == 24);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, pictureFormat) == 32);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, maxCodedExtent) == 36);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, referencePictureFormat) == 44);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, maxDpbSlots) == 48);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, maxActiveReferencePictures) == 52);
const _: () = assert!(offset_of!(VkVideoSessionCreateInfoKHR, pStdHeaderVersion) == 56);
const _: () = assert!(size_of::<VkVideoSessionParametersCreateInfoKHR>() == 40);
const _: () = assert!(offset_of!(VkVideoSessionParametersCreateInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoSessionParametersCreateInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoSessionParametersCreateInfoKHR, flags) == 16);
const _: () = assert!(offset_of!(VkVideoSessionParametersCreateInfoKHR, videoSessionParametersTemplate) == 24);
const _: () = assert!(offset_of!(VkVideoSessionParametersCreateInfoKHR, videoSession) == 32);
const _: () = assert!(size_of::<VkVideoSessionParametersUpdateInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoSessionParametersUpdateInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoSessionParametersUpdateInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoSessionParametersUpdateInfoKHR, updateSequenceCount) == 16);
const _: () = assert!(size_of::<VkVideoBeginCodingInfoKHR>() == 56);
const _: () = assert!(offset_of!(VkVideoBeginCodingInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoBeginCodingInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoBeginCodingInfoKHR, flags) == 16);
const _: () = assert!(offset_of!(VkVideoBeginCodingInfoKHR, videoSession) == 24);
const _: () = assert!(offset_of!(VkVideoBeginCodingInfoKHR, videoSessionParameters) == 32);
const _: () = assert!(offset_of!(VkVideoBeginCodingInfoKHR, referenceSlotCount) == 40);
const _: () = assert!(offset_of!(VkVideoBeginCodingInfoKHR, pReferenceSlots) == 48);
const _: () = assert!(size_of::<VkVideoEndCodingInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoEndCodingInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoEndCodingInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoEndCodingInfoKHR, flags) == 16);
const _: () = assert!(size_of::<VkVideoCodingControlInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoCodingControlInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoCodingControlInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoCodingControlInfoKHR, flags) == 16);
const _: () = assert!(size_of::<VkVideoDecodeCapabilitiesKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoDecodeCapabilitiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeCapabilitiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeCapabilitiesKHR, flags) == 16);
const _: () = assert!(size_of::<VkVideoDecodeUsageInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoDecodeUsageInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeUsageInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeUsageInfoKHR, videoUsageHints) == 16);
const _: () = assert!(size_of::<VkVideoDecodeInfoKHR>() == 120);
const _: () = assert!(offset_of!(VkVideoDecodeInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeInfoKHR, flags) == 16);
const _: () = assert!(offset_of!(VkVideoDecodeInfoKHR, srcBuffer) == 24);
const _: () = assert!(offset_of!(VkVideoDecodeInfoKHR, srcBufferOffset) == 32);
const _: () = assert!(offset_of!(VkVideoDecodeInfoKHR, srcBufferRange) == 40);
const _: () = assert!(offset_of!(VkVideoDecodeInfoKHR, dstPictureResource) == 48);
const _: () = assert!(offset_of!(VkVideoDecodeInfoKHR, pSetupReferenceSlot) == 96);
const _: () = assert!(offset_of!(VkVideoDecodeInfoKHR, referenceSlotCount) == 104);
const _: () = assert!(offset_of!(VkVideoDecodeInfoKHR, pReferenceSlots) == 112);
const _: () = assert!(size_of::<VkVideoDecodeH264ProfileInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoDecodeH264ProfileInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeH264ProfileInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeH264ProfileInfoKHR, stdProfileIdc) == 16);
const _: () = assert!(offset_of!(VkVideoDecodeH264ProfileInfoKHR, pictureLayout) == 20);
const _: () = assert!(size_of::<VkVideoDecodeH264CapabilitiesKHR>() == 32);
const _: () = assert!(offset_of!(VkVideoDecodeH264CapabilitiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeH264CapabilitiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeH264CapabilitiesKHR, maxLevelIdc) == 16);
const _: () = assert!(offset_of!(VkVideoDecodeH264CapabilitiesKHR, fieldOffsetGranularity) == 20);
const _: () = assert!(size_of::<StdVideoH264SpsFlags>() == 4);
const _: () = assert!(size_of::<StdVideoH264ScalingLists>() == 484);
const _: () = assert!(offset_of!(StdVideoH264ScalingLists, scaling_list_present_mask) == 0);
const _: () = assert!(offset_of!(StdVideoH264ScalingLists, use_default_scaling_matrix_mask) == 2);
const _: () = assert!(offset_of!(StdVideoH264ScalingLists, ScalingList4x4) == 4);
const _: () = assert!(offset_of!(StdVideoH264ScalingLists, ScalingList8x8) == 100);
const _: () = assert!(size_of::<StdVideoH264SpsVuiFlags>() == 4);
const _: () = assert!(size_of::<StdVideoH264HrdParameters>() == 308);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, cpb_cnt_minus1) == 0);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, bit_rate_scale) == 1);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, cpb_size_scale) == 2);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, reserved1) == 3);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, bit_rate_value_minus1) == 4);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, cpb_size_value_minus1) == 132);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, cbr_flag) == 260);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, initial_cpb_removal_delay_length_minus1) == 292);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, cpb_removal_delay_length_minus1) == 296);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, dpb_output_delay_length_minus1) == 300);
const _: () = assert!(offset_of!(StdVideoH264HrdParameters, time_offset_length) == 304);
const _: () = assert!(size_of::<StdVideoH264SequenceParameterSetVui>() == 40);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, flags) == 0);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, aspect_ratio_idc) == 4);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, sar_width) == 8);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, sar_height) == 10);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, video_format) == 12);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, colour_primaries) == 13);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, transfer_characteristics) == 14);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, matrix_coefficients) == 15);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, num_units_in_tick) == 16);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, time_scale) == 20);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, max_num_reorder_frames) == 24);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, max_dec_frame_buffering) == 25);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, chroma_sample_loc_type_top_field) == 26);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, chroma_sample_loc_type_bottom_field) == 27);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, reserved1) == 28);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSetVui, pHrdParameters) == 32);
const _: () = assert!(size_of::<StdVideoH264SequenceParameterSet>() == 88);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, flags) == 0);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, profile_idc) == 4);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, level_idc) == 8);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, chroma_format_idc) == 12);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, seq_parameter_set_id) == 16);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, bit_depth_luma_minus8) == 17);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, bit_depth_chroma_minus8) == 18);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, log2_max_frame_num_minus4) == 19);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, pic_order_cnt_type) == 20);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, offset_for_non_ref_pic) == 24);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, offset_for_top_to_bottom_field) == 28);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, log2_max_pic_order_cnt_lsb_minus4) == 32);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, num_ref_frames_in_pic_order_cnt_cycle) == 33);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, max_num_ref_frames) == 34);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, reserved1) == 35);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, pic_width_in_mbs_minus1) == 36);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, pic_height_in_map_units_minus1) == 40);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, frame_crop_left_offset) == 44);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, frame_crop_right_offset) == 48);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, frame_crop_top_offset) == 52);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, frame_crop_bottom_offset) == 56);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, reserved2) == 60);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, pOffsetForRefFrame) == 64);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, pScalingLists) == 72);
const _: () = assert!(offset_of!(StdVideoH264SequenceParameterSet, pSequenceParameterSetVui) == 80);
const _: () = assert!(size_of::<StdVideoH264PpsFlags>() == 4);
const _: () = assert!(size_of::<StdVideoH264PictureParameterSet>() == 24);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, flags) == 0);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, seq_parameter_set_id) == 4);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, pic_parameter_set_id) == 5);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, num_ref_idx_l0_default_active_minus1) == 6);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, num_ref_idx_l1_default_active_minus1) == 7);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, weighted_bipred_idc) == 8);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, pic_init_qp_minus26) == 12);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, pic_init_qs_minus26) == 13);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, chroma_qp_index_offset) == 14);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, second_chroma_qp_index_offset) == 15);
const _: () = assert!(offset_of!(StdVideoH264PictureParameterSet, pScalingLists) == 16);
const _: () = assert!(size_of::<VkVideoDecodeH264SessionParametersAddInfoKHR>() == 48);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersAddInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersAddInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersAddInfoKHR, stdSPSCount) == 16);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersAddInfoKHR, pStdSPSs) == 24);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersAddInfoKHR, stdPPSCount) == 32);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersAddInfoKHR, pStdPPSs) == 40);
const _: () = assert!(size_of::<VkVideoDecodeH264SessionParametersCreateInfoKHR>() == 32);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersCreateInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersCreateInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersCreateInfoKHR, maxStdSPSCount) == 16);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersCreateInfoKHR, maxStdPPSCount) == 20);
const _: () = assert!(offset_of!(VkVideoDecodeH264SessionParametersCreateInfoKHR, pParametersAddInfo) == 24);
const _: () = assert!(size_of::<StdVideoDecodeH264PictureInfoFlags>() == 4);
const _: () = assert!(size_of::<StdVideoDecodeH264PictureInfo>() == 20);
const _: () = assert!(offset_of!(StdVideoDecodeH264PictureInfo, flags) == 0);
const _: () = assert!(offset_of!(StdVideoDecodeH264PictureInfo, seq_parameter_set_id) == 4);
const _: () = assert!(offset_of!(StdVideoDecodeH264PictureInfo, pic_parameter_set_id) == 5);
const _: () = assert!(offset_of!(StdVideoDecodeH264PictureInfo, reserved1) == 6);
const _: () = assert!(offset_of!(StdVideoDecodeH264PictureInfo, reserved2) == 7);
const _: () = assert!(offset_of!(StdVideoDecodeH264PictureInfo, frame_num) == 8);
const _: () = assert!(offset_of!(StdVideoDecodeH264PictureInfo, idr_pic_id) == 10);
const _: () = assert!(offset_of!(StdVideoDecodeH264PictureInfo, PicOrderCnt) == 12);
const _: () = assert!(size_of::<VkVideoDecodeH264PictureInfoKHR>() == 40);
const _: () = assert!(offset_of!(VkVideoDecodeH264PictureInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeH264PictureInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeH264PictureInfoKHR, pStdPictureInfo) == 16);
const _: () = assert!(offset_of!(VkVideoDecodeH264PictureInfoKHR, sliceCount) == 24);
const _: () = assert!(offset_of!(VkVideoDecodeH264PictureInfoKHR, pSliceOffsets) == 32);
const _: () = assert!(size_of::<StdVideoDecodeH264ReferenceInfoFlags>() == 4);
const _: () = assert!(size_of::<StdVideoDecodeH264ReferenceInfo>() == 16);
const _: () = assert!(offset_of!(StdVideoDecodeH264ReferenceInfo, flags) == 0);
const _: () = assert!(offset_of!(StdVideoDecodeH264ReferenceInfo, FrameNum) == 4);
const _: () = assert!(offset_of!(StdVideoDecodeH264ReferenceInfo, reserved) == 6);
const _: () = assert!(offset_of!(StdVideoDecodeH264ReferenceInfo, PicOrderCnt) == 8);
const _: () = assert!(size_of::<VkVideoDecodeH264DpbSlotInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoDecodeH264DpbSlotInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeH264DpbSlotInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeH264DpbSlotInfoKHR, pStdReferenceInfo) == 16);
const _: () = assert!(size_of::<StdVideoAV1SequenceHeaderFlags>() == 4);
const _: () = assert!(size_of::<StdVideoAV1ColorConfigFlags>() == 4);
const _: () = assert!(size_of::<StdVideoAV1ColorConfig>() == 24);
const _: () = assert!(offset_of!(StdVideoAV1ColorConfig, flags) == 0);
const _: () = assert!(offset_of!(StdVideoAV1ColorConfig, BitDepth) == 4);
const _: () = assert!(offset_of!(StdVideoAV1ColorConfig, subsampling_x) == 5);
const _: () = assert!(offset_of!(StdVideoAV1ColorConfig, subsampling_y) == 6);
const _: () = assert!(offset_of!(StdVideoAV1ColorConfig, reserved1) == 7);
const _: () = assert!(offset_of!(StdVideoAV1ColorConfig, color_primaries) == 8);
const _: () = assert!(offset_of!(StdVideoAV1ColorConfig, transfer_characteristics) == 12);
const _: () = assert!(offset_of!(StdVideoAV1ColorConfig, matrix_coefficients) == 16);
const _: () = assert!(offset_of!(StdVideoAV1ColorConfig, chroma_sample_position) == 20);
const _: () = assert!(size_of::<StdVideoAV1TimingInfoFlags>() == 4);
const _: () = assert!(size_of::<StdVideoAV1TimingInfo>() == 16);
const _: () = assert!(offset_of!(StdVideoAV1TimingInfo, flags) == 0);
const _: () = assert!(offset_of!(StdVideoAV1TimingInfo, num_units_in_display_tick) == 4);
const _: () = assert!(offset_of!(StdVideoAV1TimingInfo, time_scale) == 8);
const _: () = assert!(offset_of!(StdVideoAV1TimingInfo, num_ticks_per_picture_minus_1) == 12);
const _: () = assert!(size_of::<StdVideoAV1SequenceHeader>() == 40);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, flags) == 0);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, seq_profile) == 4);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, frame_width_bits_minus_1) == 8);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, frame_height_bits_minus_1) == 9);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, max_frame_width_minus_1) == 10);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, max_frame_height_minus_1) == 12);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, delta_frame_id_length_minus_2) == 14);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, additional_frame_id_length_minus_1) == 15);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, order_hint_bits_minus_1) == 16);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, seq_force_integer_mv) == 17);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, seq_force_screen_content_tools) == 18);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, reserved1) == 19);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, pColorConfig) == 24);
const _: () = assert!(offset_of!(StdVideoAV1SequenceHeader, pTimingInfo) == 32);
const _: () = assert!(size_of::<StdVideoAV1TileInfoFlags>() == 4);
const _: () = assert!(size_of::<StdVideoAV1TileInfo>() == 48);
const _: () = assert!(offset_of!(StdVideoAV1TileInfo, flags) == 0);
const _: () = assert!(offset_of!(StdVideoAV1TileInfo, TileCols) == 4);
const _: () = assert!(offset_of!(StdVideoAV1TileInfo, TileRows) == 5);
const _: () = assert!(offset_of!(StdVideoAV1TileInfo, context_update_tile_id) == 6);
const _: () = assert!(offset_of!(StdVideoAV1TileInfo, tile_size_bytes_minus_1) == 8);
const _: () = assert!(offset_of!(StdVideoAV1TileInfo, reserved1) == 9);
const _: () = assert!(offset_of!(StdVideoAV1TileInfo, pMiColStarts) == 16);
const _: () = assert!(offset_of!(StdVideoAV1TileInfo, pMiRowStarts) == 24);
const _: () = assert!(offset_of!(StdVideoAV1TileInfo, pWidthInSbsMinus1) == 32);
const _: () = assert!(offset_of!(StdVideoAV1TileInfo, pHeightInSbsMinus1) == 40);
const _: () = assert!(size_of::<StdVideoAV1QuantizationFlags>() == 4);
const _: () = assert!(size_of::<StdVideoAV1Quantization>() == 16);
const _: () = assert!(offset_of!(StdVideoAV1Quantization, flags) == 0);
const _: () = assert!(offset_of!(StdVideoAV1Quantization, base_q_idx) == 4);
const _: () = assert!(offset_of!(StdVideoAV1Quantization, DeltaQYDc) == 5);
const _: () = assert!(offset_of!(StdVideoAV1Quantization, DeltaQUDc) == 6);
const _: () = assert!(offset_of!(StdVideoAV1Quantization, DeltaQUAc) == 7);
const _: () = assert!(offset_of!(StdVideoAV1Quantization, DeltaQVDc) == 8);
const _: () = assert!(offset_of!(StdVideoAV1Quantization, DeltaQVAc) == 9);
const _: () = assert!(offset_of!(StdVideoAV1Quantization, qm_y) == 10);
const _: () = assert!(offset_of!(StdVideoAV1Quantization, qm_u) == 11);
const _: () = assert!(offset_of!(StdVideoAV1Quantization, qm_v) == 12);
const _: () = assert!(size_of::<StdVideoAV1Segmentation>() == 136);
const _: () = assert!(offset_of!(StdVideoAV1Segmentation, FeatureEnabled) == 0);
const _: () = assert!(offset_of!(StdVideoAV1Segmentation, FeatureData) == 8);
const _: () = assert!(size_of::<StdVideoAV1LoopFilterFlags>() == 4);
const _: () = assert!(size_of::<StdVideoAV1LoopFilter>() == 24);
const _: () = assert!(offset_of!(StdVideoAV1LoopFilter, flags) == 0);
const _: () = assert!(offset_of!(StdVideoAV1LoopFilter, loop_filter_level) == 4);
const _: () = assert!(offset_of!(StdVideoAV1LoopFilter, loop_filter_sharpness) == 8);
const _: () = assert!(offset_of!(StdVideoAV1LoopFilter, update_ref_delta) == 9);
const _: () = assert!(offset_of!(StdVideoAV1LoopFilter, loop_filter_ref_deltas) == 10);
const _: () = assert!(offset_of!(StdVideoAV1LoopFilter, update_mode_delta) == 18);
const _: () = assert!(offset_of!(StdVideoAV1LoopFilter, loop_filter_mode_deltas) == 19);
const _: () = assert!(size_of::<StdVideoAV1CDEF>() == 34);
const _: () = assert!(offset_of!(StdVideoAV1CDEF, cdef_damping_minus_3) == 0);
const _: () = assert!(offset_of!(StdVideoAV1CDEF, cdef_bits) == 1);
const _: () = assert!(offset_of!(StdVideoAV1CDEF, cdef_y_pri_strength) == 2);
const _: () = assert!(offset_of!(StdVideoAV1CDEF, cdef_y_sec_strength) == 10);
const _: () = assert!(offset_of!(StdVideoAV1CDEF, cdef_uv_pri_strength) == 18);
const _: () = assert!(offset_of!(StdVideoAV1CDEF, cdef_uv_sec_strength) == 26);
const _: () = assert!(size_of::<StdVideoAV1LoopRestoration>() == 20);
const _: () = assert!(offset_of!(StdVideoAV1LoopRestoration, FrameRestorationType) == 0);
const _: () = assert!(offset_of!(StdVideoAV1LoopRestoration, LoopRestorationSize) == 12);
const _: () = assert!(size_of::<StdVideoAV1GlobalMotion>() == 200);
const _: () = assert!(offset_of!(StdVideoAV1GlobalMotion, GmType) == 0);
const _: () = assert!(offset_of!(StdVideoAV1GlobalMotion, gm_params) == 8);
const _: () = assert!(size_of::<StdVideoAV1FilmGrainFlags>() == 4);
const _: () = assert!(size_of::<StdVideoAV1FilmGrain>() == 164);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, flags) == 0);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, grain_scaling_minus_8) == 4);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, ar_coeff_lag) == 5);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, ar_coeff_shift_minus_6) == 6);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, grain_scale_shift) == 7);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, grain_seed) == 8);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, film_grain_params_ref_idx) == 10);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, num_y_points) == 11);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, point_y_value) == 12);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, point_y_scaling) == 26);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, num_cb_points) == 40);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, point_cb_value) == 41);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, point_cb_scaling) == 51);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, num_cr_points) == 61);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, point_cr_value) == 62);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, point_cr_scaling) == 72);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, ar_coeffs_y_plus_128) == 82);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, ar_coeffs_cb_plus_128) == 106);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, ar_coeffs_cr_plus_128) == 131);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, cb_mult) == 156);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, cb_luma_mult) == 157);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, cb_offset) == 158);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, cr_mult) == 160);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, cr_luma_mult) == 161);
const _: () = assert!(offset_of!(StdVideoAV1FilmGrain, cr_offset) == 162);
const _: () = assert!(size_of::<StdVideoDecodeAV1PictureInfoFlags>() == 4);
const _: () = assert!(size_of::<StdVideoDecodeAV1PictureInfo>() == 136);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, flags) == 0);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, frame_type) == 4);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, current_frame_id) == 8);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, OrderHint) == 12);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, primary_ref_frame) == 13);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, refresh_frame_flags) == 14);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, reserved1) == 15);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, interpolation_filter) == 16);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, TxMode) == 20);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, delta_q_res) == 24);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, delta_lf_res) == 25);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, SkipModeFrame) == 26);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, coded_denom) == 28);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, reserved2) == 29);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, OrderHints) == 32);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, expectedFrameId) == 40);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, pTileInfo) == 72);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, pQuantization) == 80);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, pSegmentation) == 88);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, pLoopFilter) == 96);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, pCDEF) == 104);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, pLoopRestoration) == 112);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, pGlobalMotion) == 120);
const _: () = assert!(offset_of!(StdVideoDecodeAV1PictureInfo, pFilmGrain) == 128);
const _: () = assert!(size_of::<StdVideoDecodeAV1ReferenceInfoFlags>() == 4);
const _: () = assert!(size_of::<StdVideoDecodeAV1ReferenceInfo>() == 16);
const _: () = assert!(offset_of!(StdVideoDecodeAV1ReferenceInfo, flags) == 0);
const _: () = assert!(offset_of!(StdVideoDecodeAV1ReferenceInfo, frame_type) == 4);
const _: () = assert!(offset_of!(StdVideoDecodeAV1ReferenceInfo, RefFrameSignBias) == 5);
const _: () = assert!(offset_of!(StdVideoDecodeAV1ReferenceInfo, OrderHint) == 6);
const _: () = assert!(offset_of!(StdVideoDecodeAV1ReferenceInfo, SavedOrderHints) == 7);
const _: () = assert!(size_of::<VkVideoDecodeAV1ProfileInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoDecodeAV1ProfileInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeAV1ProfileInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeAV1ProfileInfoKHR, stdProfile) == 16);
const _: () = assert!(offset_of!(VkVideoDecodeAV1ProfileInfoKHR, filmGrainSupport) == 20);
const _: () = assert!(size_of::<VkVideoDecodeAV1CapabilitiesKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoDecodeAV1CapabilitiesKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeAV1CapabilitiesKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeAV1CapabilitiesKHR, maxLevel) == 16);
const _: () = assert!(size_of::<VkVideoDecodeAV1SessionParametersCreateInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoDecodeAV1SessionParametersCreateInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeAV1SessionParametersCreateInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeAV1SessionParametersCreateInfoKHR, pStdSequenceHeader) == 16);
const _: () = assert!(size_of::<VkVideoDecodeAV1PictureInfoKHR>() == 80);
const _: () = assert!(offset_of!(VkVideoDecodeAV1PictureInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeAV1PictureInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeAV1PictureInfoKHR, pStdPictureInfo) == 16);
const _: () = assert!(offset_of!(VkVideoDecodeAV1PictureInfoKHR, referenceNameSlotIndices) == 24);
const _: () = assert!(offset_of!(VkVideoDecodeAV1PictureInfoKHR, frameHeaderOffset) == 52);
const _: () = assert!(offset_of!(VkVideoDecodeAV1PictureInfoKHR, tileCount) == 56);
const _: () = assert!(offset_of!(VkVideoDecodeAV1PictureInfoKHR, pTileOffsets) == 64);
const _: () = assert!(offset_of!(VkVideoDecodeAV1PictureInfoKHR, pTileSizes) == 72);
const _: () = assert!(size_of::<VkVideoDecodeAV1DpbSlotInfoKHR>() == 24);
const _: () = assert!(offset_of!(VkVideoDecodeAV1DpbSlotInfoKHR, sType) == 0);
const _: () = assert!(offset_of!(VkVideoDecodeAV1DpbSlotInfoKHR, pNext) == 8);
const _: () = assert!(offset_of!(VkVideoDecodeAV1DpbSlotInfoKHR, pStdReferenceInfo) == 16);
