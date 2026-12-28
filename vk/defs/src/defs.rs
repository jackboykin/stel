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

use super::{
    Chroma, Component, ComponentName, Compression, FormatDesc, Mandate, NumericFormat, Plane,
    Require, Term,
};

pub const VK_MAX_PHYSICAL_DEVICE_NAME_SIZE: u32 = 256;
pub const VK_UUID_SIZE: u32 = 16;
pub const VK_LUID_SIZE: u32 = 8;
pub const VK_MAX_EXTENSION_NAME_SIZE: u32 = 256;
pub const VK_MAX_DESCRIPTION_SIZE: u32 = 256;
pub const VK_MAX_MEMORY_TYPES: u32 = 32;
pub const VK_MAX_MEMORY_HEAPS: u32 = 16;
pub const VK_REMAINING_MIP_LEVELS: u32 = !0;
pub const VK_REMAINING_ARRAY_LAYERS: u32 = !0;
pub const VK_WHOLE_SIZE: u64 = !0;
pub const VK_ATTACHMENT_UNUSED: u32 = !0;
pub const VK_QUEUE_FAMILY_IGNORED: u32 = !0;
pub const VK_MAX_DEVICE_GROUP_SIZE: u32 = 32;
pub const VK_MAX_DRIVER_NAME_SIZE: u32 = 256;
pub const VK_MAX_DRIVER_INFO_SIZE: u32 = 256;
pub const VK_MAX_VIDEO_AV1_REFERENCES_PER_FRAME_KHR: u32 = 7;
pub const VK_KHR_SURFACE_SPEC_VERSION: u32 = 25;
pub const VK_KHR_SURFACE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_surface";
pub const VK_KHR_SWAPCHAIN_SPEC_VERSION: u32 = 70;
pub const VK_KHR_SWAPCHAIN_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_swapchain";
pub const VK_KHR_WAYLAND_SURFACE_SPEC_VERSION: u32 = 6;
pub const VK_KHR_WAYLAND_SURFACE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_wayland_surface";
pub const VK_KHR_VIDEO_QUEUE_SPEC_VERSION: u32 = 8;
pub const VK_KHR_VIDEO_QUEUE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_video_queue";
pub const VK_KHR_VIDEO_DECODE_QUEUE_SPEC_VERSION: u32 = 8;
pub const VK_KHR_VIDEO_DECODE_QUEUE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_video_decode_queue";
pub const VK_EXT_TRANSFORM_FEEDBACK_SPEC_VERSION: u32 = 1;
pub const VK_EXT_TRANSFORM_FEEDBACK_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_transform_feedback";
pub const VK_KHR_VIDEO_DECODE_H264_SPEC_VERSION: u32 = 9;
pub const VK_KHR_VIDEO_DECODE_H264_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_video_decode_h264";
pub const VK_KHR_DYNAMIC_RENDERING_SPEC_VERSION: u32 = 1;
pub const VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_dynamic_rendering";
pub const VK_KHR_MULTIVIEW_SPEC_VERSION: u32 = 1;
pub const VK_KHR_MULTIVIEW_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_multiview";
pub const VK_KHR_GET_PHYSICAL_DEVICE_PROPERTIES_2_SPEC_VERSION: u32 = 2;
pub const VK_KHR_GET_PHYSICAL_DEVICE_PROPERTIES_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_get_physical_device_properties2";
pub const VK_KHR_MAINTENANCE_1_SPEC_VERSION: u32 = 2;
pub const VK_KHR_MAINTENANCE_1_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_maintenance1";
pub const VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_memory_capabilities";
pub const VK_KHR_EXTERNAL_MEMORY_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_MEMORY_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_memory";
pub const VK_KHR_EXTERNAL_MEMORY_FD_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_memory_fd";
pub const VK_KHR_EXTERNAL_SEMAPHORE_CAPABILITIES_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_SEMAPHORE_CAPABILITIES_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_semaphore_capabilities";
pub const VK_KHR_EXTERNAL_SEMAPHORE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_SEMAPHORE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_semaphore";
pub const VK_KHR_EXTERNAL_SEMAPHORE_FD_SPEC_VERSION: u32 = 1;
pub const VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_external_semaphore_fd";
pub const VK_KHR_SHADER_FLOAT16_INT8_SPEC_VERSION: u32 = 1;
pub const VK_KHR_SHADER_FLOAT16_INT8_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_shader_float16_int8";
pub const VK_KHR_16BIT_STORAGE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_16BIT_STORAGE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_16bit_storage";
pub const VK_KHR_DESCRIPTOR_UPDATE_TEMPLATE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_DESCRIPTOR_UPDATE_TEMPLATE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_descriptor_update_template";
pub const VK_EXT_DEPTH_CLIP_ENABLE_SPEC_VERSION: u32 = 1;
pub const VK_EXT_DEPTH_CLIP_ENABLE_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_depth_clip_enable";
pub const VK_EXT_SWAPCHAIN_COLOR_SPACE_SPEC_VERSION: u32 = 5;
pub const VK_EXT_SWAPCHAIN_COLOR_SPACE_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_swapchain_colorspace";
pub const VK_KHR_CREATE_RENDERPASS_2_SPEC_VERSION: u32 = 1;
pub const VK_KHR_CREATE_RENDERPASS_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_create_renderpass2";
pub const VK_KHR_MAINTENANCE_2_SPEC_VERSION: u32 = 1;
pub const VK_KHR_MAINTENANCE_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_maintenance2";
pub const VK_EXT_EXTERNAL_MEMORY_DMA_BUF_SPEC_VERSION: u32 = 1;
pub const VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_external_memory_dma_buf";
pub const VK_EXT_QUEUE_FAMILY_FOREIGN_SPEC_VERSION: u32 = 1;
pub const VK_EXT_QUEUE_FAMILY_FOREIGN_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_queue_family_foreign";
pub const VK_KHR_DEDICATED_ALLOCATION_SPEC_VERSION: u32 = 3;
pub const VK_KHR_DEDICATED_ALLOCATION_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_dedicated_allocation";
pub const VK_KHR_GET_MEMORY_REQUIREMENTS_2_SPEC_VERSION: u32 = 1;
pub const VK_KHR_GET_MEMORY_REQUIREMENTS_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_get_memory_requirements2";
pub const VK_KHR_IMAGE_FORMAT_LIST_SPEC_VERSION: u32 = 1;
pub const VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_image_format_list";
pub const VK_KHR_BIND_MEMORY_2_SPEC_VERSION: u32 = 1;
pub const VK_KHR_BIND_MEMORY_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_bind_memory2";
pub const VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_SPEC_VERSION: u32 = 2;
pub const VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_image_drm_format_modifier";
pub const VK_KHR_MAINTENANCE_3_SPEC_VERSION: u32 = 1;
pub const VK_KHR_MAINTENANCE_3_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_maintenance3";
pub const VK_KHR_8BIT_STORAGE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_8BIT_STORAGE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_8bit_storage";
pub const VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_SPEC_VERSION: u32 = 3;
pub const VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_vertex_attribute_divisor";
pub const VK_KHR_DEPTH_STENCIL_RESOLVE_SPEC_VERSION: u32 = 1;
pub const VK_KHR_DEPTH_STENCIL_RESOLVE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_depth_stencil_resolve";
pub const VK_KHR_SWAPCHAIN_MUTABLE_FORMAT_SPEC_VERSION: u32 = 1;
pub const VK_KHR_SWAPCHAIN_MUTABLE_FORMAT_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_swapchain_mutable_format";
pub const VK_KHR_TIMELINE_SEMAPHORE_SPEC_VERSION: u32 = 2;
pub const VK_KHR_TIMELINE_SEMAPHORE_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_timeline_semaphore";
pub const VK_EXT_SCALAR_BLOCK_LAYOUT_SPEC_VERSION: u32 = 1;
pub const VK_EXT_SCALAR_BLOCK_LAYOUT_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_scalar_block_layout";
pub const VK_EXT_SUBGROUP_SIZE_CONTROL_SPEC_VERSION: u32 = 2;
pub const VK_EXT_SUBGROUP_SIZE_CONTROL_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_subgroup_size_control";
pub const VK_AMD_DEVICE_COHERENT_MEMORY_SPEC_VERSION: u32 = 1;
pub const VK_AMD_DEVICE_COHERENT_MEMORY_EXTENSION_NAME: &core::ffi::CStr = c"VK_AMD_device_coherent_memory";
pub const VK_EXT_LINE_RASTERIZATION_SPEC_VERSION: u32 = 1;
pub const VK_EXT_LINE_RASTERIZATION_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_line_rasterization";
pub const VK_EXT_EXTENDED_DYNAMIC_STATE_SPEC_VERSION: u32 = 1;
pub const VK_EXT_EXTENDED_DYNAMIC_STATE_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_extended_dynamic_state";
pub const VK_KHR_SHADER_INTEGER_DOT_PRODUCT_SPEC_VERSION: u32 = 1;
pub const VK_KHR_SHADER_INTEGER_DOT_PRODUCT_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_shader_integer_dot_product";
pub const VK_EXT_ROBUSTNESS_2_SPEC_VERSION: u32 = 1;
pub const VK_EXT_ROBUSTNESS_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_robustness2";
pub const VK_EXT_CUSTOM_BORDER_COLOR_SPEC_VERSION: u32 = 12;
pub const VK_EXT_CUSTOM_BORDER_COLOR_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_custom_border_color";
pub const VK_EXT_PRIVATE_DATA_SPEC_VERSION: u32 = 1;
pub const VK_EXT_PRIVATE_DATA_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_private_data";
pub const VK_KHR_SYNCHRONIZATION_2_SPEC_VERSION: u32 = 1;
pub const VK_KHR_SYNCHRONIZATION_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_synchronization2";
pub const VK_EXT_PHYSICAL_DEVICE_DRM_SPEC_VERSION: u32 = 1;
pub const VK_EXT_PHYSICAL_DEVICE_DRM_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_physical_device_drm";
pub const VK_KHR_MAINTENANCE_5_SPEC_VERSION: u32 = 1;
pub const VK_KHR_MAINTENANCE_5_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_maintenance5";
pub const VK_KHR_COOPERATIVE_MATRIX_SPEC_VERSION: u32 = 2;
pub const VK_KHR_COOPERATIVE_MATRIX_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_cooperative_matrix";
pub const VK_KHR_VIDEO_DECODE_AV1_SPEC_VERSION: u32 = 1;
pub const VK_KHR_VIDEO_DECODE_AV1_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_video_decode_av1";
pub const VK_KHR_VERTEX_ATTRIBUTE_DIVISOR_SPEC_VERSION: u32 = 1;
pub const VK_KHR_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_vertex_attribute_divisor";
pub const VK_EXT_SHADER_FLOAT8_SPEC_VERSION: u32 = 1;
pub const VK_EXT_SHADER_FLOAT8_EXTENSION_NAME: &core::ffi::CStr = c"VK_EXT_shader_float8";
pub const VK_KHR_ROBUSTNESS_2_SPEC_VERSION: u32 = 1;
pub const VK_KHR_ROBUSTNESS_2_EXTENSION_NAME: &core::ffi::CStr = c"VK_KHR_robustness2";
pub const STD_VIDEO_H264_CPB_CNT_LIST_SIZE: u32 = 32;
pub const STD_VIDEO_H264_SCALING_LIST_4X4_NUM_LISTS: u32 = 6;
pub const STD_VIDEO_H264_SCALING_LIST_4X4_NUM_ELEMENTS: u32 = 16;
pub const STD_VIDEO_H264_SCALING_LIST_8X8_NUM_LISTS: u32 = 6;
pub const STD_VIDEO_H264_SCALING_LIST_8X8_NUM_ELEMENTS: u32 = 64;
pub const VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_SPEC_VERSION: u32 = 4194304;
pub const VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_EXTENSION_NAME: &core::ffi::CStr = c"VK_STD_vulkan_video_codec_h264_decode";
pub const STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_LIST_SIZE: u32 = 2;
pub const STD_VIDEO_AV1_NUM_REF_FRAMES: u32 = 8;
pub const STD_VIDEO_AV1_REFS_PER_FRAME: u32 = 7;
pub const STD_VIDEO_AV1_TOTAL_REFS_PER_FRAME: u32 = 8;
pub const STD_VIDEO_AV1_MAX_SEGMENTS: u32 = 8;
pub const STD_VIDEO_AV1_SEG_LVL_MAX: u32 = 8;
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
pub const VK_STD_VULKAN_VIDEO_CODEC_AV1_DECODE_SPEC_VERSION: u32 = 4194304;
pub const VK_STD_VULKAN_VIDEO_CODEC_AV1_DECODE_EXTENSION_NAME: &core::ffi::CStr = c"VK_STD_vulkan_video_codec_av1_decode";

pub type VkBool32 = u32;
pub type VkDeviceSize = u64;
pub type VkDeviceAddress = u64;
pub type VkFramebufferCreateFlags = u32;
pub type VkQueryPoolCreateFlags = u32;
pub type VkRenderPassCreateFlags = u32;
pub type VkSamplerCreateFlags = u32;
pub type VkPipelineLayoutCreateFlags = u32;
pub type VkPipelineCacheCreateFlags = u32;
pub type VkPipelineDepthStencilStateCreateFlags = u32;
pub type VkPipelineDynamicStateCreateFlags = u32;
pub type VkPipelineColorBlendStateCreateFlags = u32;
pub type VkPipelineMultisampleStateCreateFlags = u32;
pub type VkPipelineRasterizationStateCreateFlags = u32;
pub type VkPipelineViewportStateCreateFlags = u32;
pub type VkPipelineTessellationStateCreateFlags = u32;
pub type VkPipelineInputAssemblyStateCreateFlags = u32;
pub type VkPipelineVertexInputStateCreateFlags = u32;
pub type VkPipelineShaderStageCreateFlags = u32;
pub type VkDescriptorSetLayoutCreateFlags = u32;
pub type VkBufferViewCreateFlags = u32;
pub type VkInstanceCreateFlags = u32;
pub type VkDeviceCreateFlags = u32;
pub type VkDeviceQueueCreateFlags = u32;
pub type VkQueueFlags = u32;
pub type VkMemoryPropertyFlags = u32;
pub type VkMemoryHeapFlags = u32;
pub type VkAccessFlags = u32;
pub type VkBufferUsageFlags = u32;
pub type VkBufferCreateFlags = u32;
pub type VkShaderStageFlags = u32;
pub type VkImageUsageFlags = u32;
pub type VkImageCreateFlags = u32;
pub type VkImageViewCreateFlags = u32;
pub type VkPipelineCreateFlags = u32;
pub type VkColorComponentFlags = u32;
pub type VkFenceCreateFlags = u32;
pub type VkSemaphoreCreateFlags = u32;
pub type VkFormatFeatureFlags = u32;
pub type VkQueryControlFlags = u32;
pub type VkQueryResultFlags = u32;
pub type VkShaderModuleCreateFlags = u32;
pub type VkEventCreateFlags = u32;
pub type VkCommandPoolCreateFlags = u32;
pub type VkCommandPoolResetFlags = u32;
pub type VkCommandBufferResetFlags = u32;
pub type VkCommandBufferUsageFlags = u32;
pub type VkQueryPipelineStatisticFlags = u32;
pub type VkMemoryMapFlags = u32;
pub type VkImageAspectFlags = u32;
pub type VkSparseMemoryBindFlags = u32;
pub type VkSparseImageFormatFlags = u32;
pub type VkSubpassDescriptionFlags = u32;
pub type VkPipelineStageFlags = u32;
pub type VkSampleCountFlags = u32;
pub type VkAttachmentDescriptionFlags = u32;
pub type VkStencilFaceFlags = u32;
pub type VkCullModeFlags = u32;
pub type VkDescriptorPoolCreateFlags = u32;
pub type VkDescriptorPoolResetFlags = u32;
pub type VkDependencyFlags = u32;
pub type VkSubgroupFeatureFlags = u32;
pub type VkPrivateDataSlotCreateFlags = u32;
pub type VkDescriptorUpdateTemplateCreateFlags = u32;
pub type VkSemaphoreWaitFlags = u32;
pub type VkAccessFlags2 = u64;
pub type VkPipelineStageFlags2 = u64;
pub type VkFormatFeatureFlags2 = u64;
pub type VkRenderingFlags = u32;
pub type VkCompositeAlphaFlagsKHR = u32;
pub type VkSurfaceTransformFlagsKHR = u32;
pub type VkSwapchainCreateFlagsKHR = u32;
pub type VkWaylandSurfaceCreateFlagsKHR = u32;
pub type VkPeerMemoryFeatureFlags = u32;
pub type VkDeviceGroupPresentModeFlagsKHR = u32;
pub type VkCommandPoolTrimFlags = u32;
pub type VkExternalMemoryHandleTypeFlags = u32;
pub type VkExternalMemoryFeatureFlags = u32;
pub type VkExternalSemaphoreHandleTypeFlags = u32;
pub type VkExternalSemaphoreFeatureFlags = u32;
pub type VkSemaphoreImportFlags = u32;
pub type VkExternalFenceHandleTypeFlags = u32;
pub type VkExternalFenceFeatureFlags = u32;
pub type VkResolveModeFlags = u32;
pub type VkPipelineRasterizationDepthClipStateCreateFlagsEXT = u32;
pub type VkToolPurposeFlags = u32;
pub type VkSubmitFlags = u32;
pub type VkVideoCodecOperationFlagsKHR = u32;
pub type VkVideoCapabilityFlagsKHR = u32;
pub type VkVideoSessionCreateFlagsKHR = u32;
pub type VkVideoSessionParametersCreateFlagsKHR = u32;
pub type VkVideoBeginCodingFlagsKHR = u32;
pub type VkVideoEndCodingFlagsKHR = u32;
pub type VkVideoCodingControlFlagsKHR = u32;
pub type VkVideoDecodeCapabilityFlagsKHR = u32;
pub type VkVideoDecodeFlagsKHR = u32;
pub type VkVideoChromaSubsamplingFlagsKHR = u32;
pub type VkVideoComponentBitDepthFlagsKHR = u32;
pub type VkInstance = *mut c_void;
pub type VkPhysicalDevice = *mut c_void;
pub type VkDevice = *mut c_void;
pub type VkQueue = *mut c_void;
pub type VkCommandBuffer = *mut c_void;
pub type VkDeviceMemory = u64;
pub type VkCommandPool = u64;
pub type VkBuffer = u64;
pub type VkBufferView = u64;
pub type VkImage = u64;
pub type VkImageView = u64;
pub type VkShaderModule = u64;
pub type VkPipeline = u64;
pub type VkPipelineLayout = u64;
pub type VkSampler = u64;
pub type VkDescriptorSet = u64;
pub type VkDescriptorSetLayout = u64;
pub type VkDescriptorPool = u64;
pub type VkFence = u64;
pub type VkSemaphore = u64;
pub type VkEvent = u64;
pub type VkQueryPool = u64;
pub type VkFramebuffer = u64;
pub type VkRenderPass = u64;
pub type VkPipelineCache = u64;
pub type VkDescriptorUpdateTemplate = u64;
pub type VkSamplerYcbcrConversion = u64;
pub type VkPrivateDataSlot = u64;
pub type VkSurfaceKHR = u64;
pub type VkSwapchainKHR = u64;
pub type VkVideoSessionKHR = u64;
pub type VkVideoSessionParametersKHR = u64;
pub type VkAttachmentLoadOp = i32;
pub type VkAttachmentStoreOp = i32;
pub type VkBlendFactor = i32;
pub type VkBlendOp = i32;
pub type VkBorderColor = i32;
pub type VkFramebufferCreateFlagBits = u32;
pub type VkPipelineCacheHeaderVersion = i32;
pub type VkBufferUsageFlagBits = u32;
pub type VkComponentSwizzle = i32;
pub type VkCommandPoolCreateFlagBits = u32;
pub type VkCommandBufferLevel = i32;
pub type VkCommandBufferUsageFlagBits = u32;
pub type VkCompareOp = i32;
pub type VkCullModeFlagBits = u32;
pub type VkDescriptorType = i32;
pub type VkDynamicState = i32;
pub type VkFenceCreateFlagBits = u32;
pub type VkPolygonMode = i32;
pub type VkFormat = i32;
pub type VkFormatFeatureFlagBits = u32;
pub type VkFrontFace = i32;
pub type VkImageAspectFlagBits = u32;
pub type VkImageCreateFlagBits = u32;
pub type VkImageLayout = i32;
pub type VkImageTiling = i32;
pub type VkImageType = i32;
pub type VkImageUsageFlagBits = u32;
pub type VkImageViewType = i32;
pub type VkSharingMode = i32;
pub type VkIndexType = i32;
pub type VkLogicOp = i32;
pub type VkMemoryHeapFlagBits = u32;
pub type VkAccessFlagBits = u32;
pub type VkMemoryPropertyFlagBits = u32;
pub type VkPhysicalDeviceType = i32;
pub type VkPipelineBindPoint = i32;
pub type VkPipelineCreateFlagBits = u32;
pub type VkPrimitiveTopology = i32;
pub type VkQueryResultFlagBits = u32;
pub type VkQueryType = i32;
pub type VkQueueFlagBits = u32;
pub type VkSubpassContents = i32;
pub type VkResult = i32;
pub type VkShaderStageFlagBits = u32;
pub type VkStencilFaceFlagBits = u32;
pub type VkStencilOp = i32;
pub type VkStructureType = i32;
pub type VkSamplerAddressMode = i32;
pub type VkFilter = i32;
pub type VkSamplerMipmapMode = i32;
pub type VkVertexInputRate = i32;
pub type VkPipelineStageFlagBits = u32;
pub type VkSampleCountFlagBits = u32;
pub type VkObjectType = i32;
pub type VkDescriptorUpdateTemplateType = i32;
pub type VkPointClippingBehavior = i32;
pub type VkResolveModeFlagBits = u32;
pub type VkSemaphoreType = i32;
pub type VkSemaphoreWaitFlagBits = u32;
pub type VkLineRasterizationMode = i32;
pub type VkAccessFlagBits2 = u64;
pub type VkPipelineStageFlagBits2 = u64;
pub type VkFormatFeatureFlagBits2 = u64;
pub type VkRenderingFlagBits = u32;
pub type VkScopeKHR = i32;
pub type VkComponentTypeKHR = i32;
pub type VkColorSpaceKHR = i32;
pub type VkCompositeAlphaFlagBitsKHR = u32;
pub type VkPresentModeKHR = i32;
pub type VkSurfaceTransformFlagBitsKHR = u32;
pub type VkExternalMemoryHandleTypeFlagBits = u32;
pub type VkExternalMemoryFeatureFlagBits = u32;
pub type VkExternalSemaphoreHandleTypeFlagBits = u32;
pub type VkExternalSemaphoreFeatureFlagBits = u32;
pub type VkSemaphoreImportFlagBits = u32;
pub type VkExternalFenceHandleTypeFlagBits = u32;
pub type VkPeerMemoryFeatureFlagBits = u32;
pub type VkDeviceGroupPresentModeFlagBitsKHR = u32;
pub type VkSwapchainCreateFlagBitsKHR = u32;
pub type VkSubgroupFeatureFlagBits = u32;
pub type VkSamplerYcbcrModelConversion = i32;
pub type VkSamplerYcbcrRange = i32;
pub type VkChromaLocation = i32;
pub type VkSamplerReductionMode = i32;
pub type VkShaderFloatControlsIndependence = i32;
pub type VkDriverId = i32;
pub type VkVideoCodecOperationFlagBitsKHR = u32;
pub type VkVideoChromaSubsamplingFlagBitsKHR = u32;
pub type VkVideoComponentBitDepthFlagBitsKHR = u32;
pub type VkVideoCapabilityFlagBitsKHR = u32;
pub type VkVideoCodingControlFlagBitsKHR = u32;
pub type VkVideoDecodeCapabilityFlagBitsKHR = u32;
pub type VkVideoDecodeH264PictureLayoutFlagBitsKHR = u32;
pub type StdVideoH264ProfileIdc = i32;
pub type StdVideoH264LevelIdc = i32;
pub type StdVideoAV1Profile = i32;
pub type StdVideoAV1Level = i32;
pub type StdVideoH264ChromaFormatIdc = i32;
pub type StdVideoH264PocType = i32;
pub type StdVideoH264AspectRatioIdc = i32;
pub type StdVideoH264WeightedBipredIdc = i32;
pub type StdVideoAV1FrameType = i32;
pub type StdVideoAV1InterpolationFilter = i32;
pub type StdVideoAV1TxMode = i32;
pub type StdVideoAV1FrameRestorationType = i32;
pub type StdVideoAV1ColorPrimaries = i32;
pub type StdVideoAV1TransferCharacteristics = i32;
pub type StdVideoAV1MatrixCoefficients = i32;
pub type StdVideoAV1ChromaSamplePosition = i32;

layouts! {
    struct VkBaseOutStructure 16 {
        sType: VkStructureType = 0,
        pNext: *mut VkBaseOutStructure = 8,
    }
    struct VkOffset2D 8 + PartialEq {
        x: i32 = 0,
        y: i32 = 4,
    }
    struct VkOffset3D 12 + PartialEq {
        x: i32 = 0,
        y: i32 = 4,
        z: i32 = 8,
    }
    struct VkExtent2D 8 + PartialEq {
        width: u32 = 0,
        height: u32 = 4,
    }
    struct VkExtent3D 12 + PartialEq {
        width: u32 = 0,
        height: u32 = 4,
        depth: u32 = 8,
    }
    struct VkViewport 24 + PartialEq {
        x: f32 = 0,
        y: f32 = 4,
        width: f32 = 8,
        height: f32 = 12,
        minDepth: f32 = 16,
        maxDepth: f32 = 20,
    }
    struct VkRect2D 16 + PartialEq {
        offset: VkOffset2D = 0,
        extent: VkExtent2D = 8,
    }
    struct VkClearRect 24 + PartialEq {
        rect: VkRect2D = 0,
        baseArrayLayer: u32 = 16,
        layerCount: u32 = 20,
    }
    struct VkComponentMapping 16 {
        r: VkComponentSwizzle = 0,
        g: VkComponentSwizzle = 4,
        b: VkComponentSwizzle = 8,
        a: VkComponentSwizzle = 12,
    }
    struct VkPhysicalDeviceProperties 824 {
        apiVersion: u32 = 0,
        driverVersion: u32 = 4,
        vendorID: u32 = 8,
        deviceID: u32 = 12,
        deviceType: VkPhysicalDeviceType = 16,
        deviceName: [c_char; VK_MAX_PHYSICAL_DEVICE_NAME_SIZE as usize] = 20,
        pipelineCacheUUID: [u8; VK_UUID_SIZE as usize] = 276,
        limits: VkPhysicalDeviceLimits = 296,
        sparseProperties: VkPhysicalDeviceSparseProperties = 800,
    }
    struct VkExtensionProperties 260 {
        extensionName: [c_char; VK_MAX_EXTENSION_NAME_SIZE as usize] = 0,
        specVersion: u32 = 256,
    }
    struct VkApplicationInfo 48 as 0 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        pApplicationName: *const c_char = 16,
        applicationVersion: u32 = 24,
        pEngineName: *const c_char = 32,
        engineVersion: u32 = 40,
        apiVersion: u32 = 44,
    }
    struct VkAllocationCallbacks 48 {
        pUserData: *mut c_void = 0,
        pfnAllocation: *const c_void = 8,
        pfnReallocation: *const c_void = 16,
        pfnFree: *const c_void = 24,
        pfnInternalAllocation: *const c_void = 32,
        pfnInternalFree: *const c_void = 40,
    }
    struct VkDeviceQueueCreateInfo 40 as 2 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkDeviceQueueCreateFlags = 16,
        queueFamilyIndex: u32 = 20,
        queueCount: u32 = 24,
        pQueuePriorities: *const f32 = 32,
    }
    struct VkDeviceCreateInfo 72 as 3 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkDeviceCreateFlags = 16,
        queueCreateInfoCount: u32 = 20,
        pQueueCreateInfos: *const VkDeviceQueueCreateInfo = 24,
        enabledLayerCount: u32 = 32,
        ppEnabledLayerNames: *const *const c_char = 40,
        enabledExtensionCount: u32 = 48,
        ppEnabledExtensionNames: *const *const c_char = 56,
        pEnabledFeatures: *const VkPhysicalDeviceFeatures = 64,
    }
    struct VkInstanceCreateInfo 64 as 1 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkInstanceCreateFlags = 16,
        pApplicationInfo: *const VkApplicationInfo = 24,
        enabledLayerCount: u32 = 32,
        ppEnabledLayerNames: *const *const c_char = 40,
        enabledExtensionCount: u32 = 48,
        ppEnabledExtensionNames: *const *const c_char = 56,
    }
    struct VkQueueFamilyProperties 24 {
        queueFlags: VkQueueFlags = 0,
        queueCount: u32 = 4,
        timestampValidBits: u32 = 8,
        minImageTransferGranularity: VkExtent3D = 12,
    }
    struct VkPhysicalDeviceMemoryProperties 520 {
        memoryTypeCount: u32 = 0,
        memoryTypes: [VkMemoryType; VK_MAX_MEMORY_TYPES as usize] = 4,
        memoryHeapCount: u32 = 260,
        memoryHeaps: [VkMemoryHeap; VK_MAX_MEMORY_HEAPS as usize] = 264,
    }
    struct VkMemoryAllocateInfo 32 as 5 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        allocationSize: u64 = 16,
        memoryTypeIndex: u32 = 24,
    }
    struct VkMemoryRequirements 24 + PartialEq {
        size: u64 = 0,
        alignment: u64 = 8,
        memoryTypeBits: u32 = 16,
    }
    struct VkSparseImageFormatProperties 20 {
        aspectMask: VkImageAspectFlags = 0,
        imageGranularity: VkExtent3D = 4,
        flags: VkSparseImageFormatFlags = 16,
    }
    struct VkSparseImageMemoryRequirements 48 {
        formatProperties: VkSparseImageFormatProperties = 0,
        imageMipTailFirstLod: u32 = 20,
        imageMipTailSize: u64 = 24,
        imageMipTailOffset: u64 = 32,
        imageMipTailStride: u64 = 40,
    }
    struct VkMemoryType 8 {
        propertyFlags: VkMemoryPropertyFlags = 0,
        heapIndex: u32 = 4,
    }
    struct VkMemoryHeap 16 {
        size: u64 = 0,
        flags: VkMemoryHeapFlags = 8,
    }
    struct VkMappedMemoryRange 40 as 6 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        memory: VkDeviceMemory = 16,
        offset: u64 = 24,
        size: u64 = 32,
    }
    struct VkFormatProperties 12 {
        linearTilingFeatures: VkFormatFeatureFlags = 0,
        optimalTilingFeatures: VkFormatFeatureFlags = 4,
        bufferFeatures: VkFormatFeatureFlags = 8,
    }
    struct VkImageFormatProperties 32 {
        maxExtent: VkExtent3D = 0,
        maxMipLevels: u32 = 12,
        maxArrayLayers: u32 = 16,
        sampleCounts: VkSampleCountFlags = 20,
        maxResourceSize: u64 = 24,
    }
    struct VkDescriptorBufferInfo 24 {
        buffer: VkBuffer = 0,
        offset: u64 = 8,
        range: u64 = 16,
    }
    struct VkDescriptorImageInfo 24 {
        sampler: VkSampler = 0,
        imageView: VkImageView = 8,
        imageLayout: VkImageLayout = 16,
    }
    struct VkWriteDescriptorSet 64 as 35 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        dstSet: VkDescriptorSet = 16,
        dstBinding: u32 = 24,
        dstArrayElement: u32 = 28,
        descriptorCount: u32 = 32,
        descriptorType: VkDescriptorType = 36,
        pImageInfo: *const VkDescriptorImageInfo = 40,
        pBufferInfo: *const VkDescriptorBufferInfo = 48,
        pTexelBufferView: *const VkBufferView = 56,
    }
    struct VkCopyDescriptorSet 56 as 36 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcSet: VkDescriptorSet = 16,
        srcBinding: u32 = 24,
        srcArrayElement: u32 = 28,
        dstSet: VkDescriptorSet = 32,
        dstBinding: u32 = 40,
        dstArrayElement: u32 = 44,
        descriptorCount: u32 = 48,
    }
    struct VkBufferCreateInfo 56 as 12 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkBufferCreateFlags = 16,
        size: u64 = 24,
        usage: VkBufferUsageFlags = 32,
        sharingMode: VkSharingMode = 36,
        queueFamilyIndexCount: u32 = 40,
        pQueueFamilyIndices: *const u32 = 48,
    }
    struct VkBufferViewCreateInfo 56 as 13 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkBufferViewCreateFlags = 16,
        buffer: VkBuffer = 24,
        format: VkFormat = 32,
        offset: u64 = 40,
        range: u64 = 48,
    }
    struct VkImageSubresource 12 {
        aspectMask: VkImageAspectFlags = 0,
        mipLevel: u32 = 4,
        arrayLayer: u32 = 8,
    }
    struct VkImageSubresourceLayers 16 {
        aspectMask: VkImageAspectFlags = 0,
        mipLevel: u32 = 4,
        baseArrayLayer: u32 = 8,
        layerCount: u32 = 12,
    }
    struct VkImageSubresourceRange 20 {
        aspectMask: VkImageAspectFlags = 0,
        baseMipLevel: u32 = 4,
        levelCount: u32 = 8,
        baseArrayLayer: u32 = 12,
        layerCount: u32 = 16,
    }
    struct VkMemoryBarrier 24 as 46 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcAccessMask: VkAccessFlags = 16,
        dstAccessMask: VkAccessFlags = 20,
    }
    struct VkBufferMemoryBarrier 56 as 44 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcAccessMask: VkAccessFlags = 16,
        dstAccessMask: VkAccessFlags = 20,
        srcQueueFamilyIndex: u32 = 24,
        dstQueueFamilyIndex: u32 = 28,
        buffer: VkBuffer = 32,
        offset: u64 = 40,
        size: u64 = 48,
    }
    struct VkImageMemoryBarrier 72 as 45 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcAccessMask: VkAccessFlags = 16,
        dstAccessMask: VkAccessFlags = 20,
        oldLayout: VkImageLayout = 24,
        newLayout: VkImageLayout = 28,
        srcQueueFamilyIndex: u32 = 32,
        dstQueueFamilyIndex: u32 = 36,
        image: VkImage = 40,
        subresourceRange: VkImageSubresourceRange = 48,
    }
    struct VkImageCreateInfo 88 as 14 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkImageCreateFlags = 16,
        imageType: VkImageType = 20,
        format: VkFormat = 24,
        extent: VkExtent3D = 28,
        mipLevels: u32 = 40,
        arrayLayers: u32 = 44,
        samples: VkSampleCountFlagBits = 48,
        tiling: VkImageTiling = 52,
        usage: VkImageUsageFlags = 56,
        sharingMode: VkSharingMode = 60,
        queueFamilyIndexCount: u32 = 64,
        pQueueFamilyIndices: *const u32 = 72,
        initialLayout: VkImageLayout = 80,
    }
    struct VkSubresourceLayout 40 + PartialEq {
        offset: u64 = 0,
        size: u64 = 8,
        rowPitch: u64 = 16,
        arrayPitch: u64 = 24,
        depthPitch: u64 = 32,
    }
    struct VkImageViewCreateInfo 80 as 15 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkImageViewCreateFlags = 16,
        image: VkImage = 24,
        viewType: VkImageViewType = 32,
        format: VkFormat = 36,
        components: VkComponentMapping = 40,
        subresourceRange: VkImageSubresourceRange = 56,
    }
    struct VkBufferCopy 24 + PartialEq {
        srcOffset: u64 = 0,
        dstOffset: u64 = 8,
        size: u64 = 16,
    }
    struct VkSparseMemoryBind 40 {
        resourceOffset: u64 = 0,
        size: u64 = 8,
        memory: VkDeviceMemory = 16,
        memoryOffset: u64 = 24,
        flags: VkSparseMemoryBindFlags = 32,
    }
    struct VkSparseImageMemoryBind 64 {
        subresource: VkImageSubresource = 0,
        offset: VkOffset3D = 12,
        extent: VkExtent3D = 24,
        memory: VkDeviceMemory = 40,
        memoryOffset: u64 = 48,
        flags: VkSparseMemoryBindFlags = 56,
    }
    struct VkSparseBufferMemoryBindInfo 24 {
        buffer: VkBuffer = 0,
        bindCount: u32 = 8,
        pBinds: *const VkSparseMemoryBind = 16,
    }
    struct VkSparseImageOpaqueMemoryBindInfo 24 {
        image: VkImage = 0,
        bindCount: u32 = 8,
        pBinds: *const VkSparseMemoryBind = 16,
    }
    struct VkSparseImageMemoryBindInfo 24 {
        image: VkImage = 0,
        bindCount: u32 = 8,
        pBinds: *const VkSparseImageMemoryBind = 16,
    }
    struct VkBindSparseInfo 96 as 7 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        waitSemaphoreCount: u32 = 16,
        pWaitSemaphores: *const VkSemaphore = 24,
        bufferBindCount: u32 = 32,
        pBufferBinds: *const VkSparseBufferMemoryBindInfo = 40,
        imageOpaqueBindCount: u32 = 48,
        pImageOpaqueBinds: *const VkSparseImageOpaqueMemoryBindInfo = 56,
        imageBindCount: u32 = 64,
        pImageBinds: *const VkSparseImageMemoryBindInfo = 72,
        signalSemaphoreCount: u32 = 80,
        pSignalSemaphores: *const VkSemaphore = 88,
    }
    struct VkImageCopy 68 {
        srcSubresource: VkImageSubresourceLayers = 0,
        srcOffset: VkOffset3D = 16,
        dstSubresource: VkImageSubresourceLayers = 28,
        dstOffset: VkOffset3D = 44,
        extent: VkExtent3D = 56,
    }
    struct VkImageBlit 80 {
        srcSubresource: VkImageSubresourceLayers = 0,
        srcOffsets: [VkOffset3D; 2] = 16,
        dstSubresource: VkImageSubresourceLayers = 40,
        dstOffsets: [VkOffset3D; 2] = 56,
    }
    struct VkBufferImageCopy 56 {
        bufferOffset: u64 = 0,
        bufferRowLength: u32 = 8,
        bufferImageHeight: u32 = 12,
        imageSubresource: VkImageSubresourceLayers = 16,
        imageOffset: VkOffset3D = 32,
        imageExtent: VkExtent3D = 44,
    }
    struct VkImageResolve 68 {
        srcSubresource: VkImageSubresourceLayers = 0,
        srcOffset: VkOffset3D = 16,
        dstSubresource: VkImageSubresourceLayers = 28,
        dstOffset: VkOffset3D = 44,
        extent: VkExtent3D = 56,
    }
    struct VkShaderModuleCreateInfo 40 as 16 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkShaderModuleCreateFlags = 16,
        codeSize: usize = 24,
        pCode: *const u32 = 32,
    }
    struct VkDescriptorSetLayoutBinding 24 {
        binding: u32 = 0,
        descriptorType: VkDescriptorType = 4,
        descriptorCount: u32 = 8,
        stageFlags: VkShaderStageFlags = 12,
        pImmutableSamplers: *const VkSampler = 16,
    }
    struct VkDescriptorSetLayoutCreateInfo 32 as 32 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkDescriptorSetLayoutCreateFlags = 16,
        bindingCount: u32 = 20,
        pBindings: *const VkDescriptorSetLayoutBinding = 24,
    }
    struct VkDescriptorPoolSize 8 {
        type_: VkDescriptorType = 0,
        descriptorCount: u32 = 4,
    }
    struct VkDescriptorPoolCreateInfo 40 as 33 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkDescriptorPoolCreateFlags = 16,
        maxSets: u32 = 20,
        poolSizeCount: u32 = 24,
        pPoolSizes: *const VkDescriptorPoolSize = 32,
    }
    struct VkDescriptorSetAllocateInfo 40 as 34 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        descriptorPool: VkDescriptorPool = 16,
        descriptorSetCount: u32 = 24,
        pSetLayouts: *const VkDescriptorSetLayout = 32,
    }
    struct VkSpecializationMapEntry 16 + PartialEq {
        constantID: u32 = 0,
        offset: u32 = 4,
        size: usize = 8,
    }
    struct VkSpecializationInfo 32 {
        mapEntryCount: u32 = 0,
        pMapEntries: *const VkSpecializationMapEntry = 8,
        dataSize: usize = 16,
        pData: *const c_void = 24,
    }
    struct VkPipelineShaderStageCreateInfo 48 as 18 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineShaderStageCreateFlags = 16,
        stage: VkShaderStageFlagBits = 20,
        module: VkShaderModule = 24,
        pName: *const c_char = 32,
        pSpecializationInfo: *const VkSpecializationInfo = 40,
    }
    struct VkComputePipelineCreateInfo 96 as 29 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineCreateFlags = 16,
        stage: VkPipelineShaderStageCreateInfo = 24,
        layout: VkPipelineLayout = 72,
        basePipelineHandle: VkPipeline = 80,
        basePipelineIndex: i32 = 88,
    }
    struct VkVertexInputBindingDescription 12 {
        binding: u32 = 0,
        stride: u32 = 4,
        inputRate: VkVertexInputRate = 8,
    }
    struct VkVertexInputAttributeDescription 16 {
        location: u32 = 0,
        binding: u32 = 4,
        format: VkFormat = 8,
        offset: u32 = 12,
    }
    struct VkPipelineVertexInputStateCreateInfo 48 as 19 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineVertexInputStateCreateFlags = 16,
        vertexBindingDescriptionCount: u32 = 20,
        pVertexBindingDescriptions: *const VkVertexInputBindingDescription = 24,
        vertexAttributeDescriptionCount: u32 = 32,
        pVertexAttributeDescriptions: *const VkVertexInputAttributeDescription = 40,
    }
    struct VkPipelineInputAssemblyStateCreateInfo 32 as 20 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineInputAssemblyStateCreateFlags = 16,
        topology: VkPrimitiveTopology = 20,
        primitiveRestartEnable: u32 = 24,
    }
    struct VkPipelineTessellationStateCreateInfo 24 as 21 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineTessellationStateCreateFlags = 16,
        patchControlPoints: u32 = 20,
    }
    struct VkPipelineViewportStateCreateInfo 48 as 22 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineViewportStateCreateFlags = 16,
        viewportCount: u32 = 20,
        pViewports: *const VkViewport = 24,
        scissorCount: u32 = 32,
        pScissors: *const VkRect2D = 40,
    }
    struct VkPipelineRasterizationStateCreateInfo 64 as 23 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineRasterizationStateCreateFlags = 16,
        depthClampEnable: u32 = 20,
        rasterizerDiscardEnable: u32 = 24,
        polygonMode: VkPolygonMode = 28,
        cullMode: VkCullModeFlags = 32,
        frontFace: VkFrontFace = 36,
        depthBiasEnable: u32 = 40,
        depthBiasConstantFactor: f32 = 44,
        depthBiasClamp: f32 = 48,
        depthBiasSlopeFactor: f32 = 52,
        lineWidth: f32 = 56,
    }
    struct VkPipelineMultisampleStateCreateInfo 48 as 24 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineMultisampleStateCreateFlags = 16,
        rasterizationSamples: VkSampleCountFlagBits = 20,
        sampleShadingEnable: u32 = 24,
        minSampleShading: f32 = 28,
        pSampleMask: *const u32 = 32,
        alphaToCoverageEnable: u32 = 40,
        alphaToOneEnable: u32 = 44,
    }
    struct VkPipelineColorBlendAttachmentState 32 {
        blendEnable: u32 = 0,
        srcColorBlendFactor: VkBlendFactor = 4,
        dstColorBlendFactor: VkBlendFactor = 8,
        colorBlendOp: VkBlendOp = 12,
        srcAlphaBlendFactor: VkBlendFactor = 16,
        dstAlphaBlendFactor: VkBlendFactor = 20,
        alphaBlendOp: VkBlendOp = 24,
        colorWriteMask: VkColorComponentFlags = 28,
    }
    struct VkPipelineColorBlendStateCreateInfo 56 as 26 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineColorBlendStateCreateFlags = 16,
        logicOpEnable: u32 = 20,
        logicOp: VkLogicOp = 24,
        attachmentCount: u32 = 28,
        pAttachments: *const VkPipelineColorBlendAttachmentState = 32,
        blendConstants: [f32; 4] = 40,
    }
    struct VkPipelineDynamicStateCreateInfo 32 as 27 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineDynamicStateCreateFlags = 16,
        dynamicStateCount: u32 = 20,
        pDynamicStates: *const VkDynamicState = 24,
    }
    struct VkStencilOpState 28 {
        failOp: VkStencilOp = 0,
        passOp: VkStencilOp = 4,
        depthFailOp: VkStencilOp = 8,
        compareOp: VkCompareOp = 12,
        compareMask: u32 = 16,
        writeMask: u32 = 20,
        reference: u32 = 24,
    }
    struct VkPipelineDepthStencilStateCreateInfo 104 as 25 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineDepthStencilStateCreateFlags = 16,
        depthTestEnable: u32 = 20,
        depthWriteEnable: u32 = 24,
        depthCompareOp: VkCompareOp = 28,
        depthBoundsTestEnable: u32 = 32,
        stencilTestEnable: u32 = 36,
        front: VkStencilOpState = 40,
        back: VkStencilOpState = 68,
        minDepthBounds: f32 = 96,
        maxDepthBounds: f32 = 100,
    }
    struct VkGraphicsPipelineCreateInfo 144 as 28 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineCreateFlags = 16,
        stageCount: u32 = 20,
        pStages: *const VkPipelineShaderStageCreateInfo = 24,
        pVertexInputState: *const VkPipelineVertexInputStateCreateInfo = 32,
        pInputAssemblyState: *const VkPipelineInputAssemblyStateCreateInfo = 40,
        pTessellationState: *const VkPipelineTessellationStateCreateInfo = 48,
        pViewportState: *const VkPipelineViewportStateCreateInfo = 56,
        pRasterizationState: *const VkPipelineRasterizationStateCreateInfo = 64,
        pMultisampleState: *const VkPipelineMultisampleStateCreateInfo = 72,
        pDepthStencilState: *const VkPipelineDepthStencilStateCreateInfo = 80,
        pColorBlendState: *const VkPipelineColorBlendStateCreateInfo = 88,
        pDynamicState: *const VkPipelineDynamicStateCreateInfo = 96,
        layout: VkPipelineLayout = 104,
        renderPass: VkRenderPass = 112,
        subpass: u32 = 120,
        basePipelineHandle: VkPipeline = 128,
        basePipelineIndex: i32 = 136,
    }
    struct VkPipelineCacheCreateInfo 40 as 17 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineCacheCreateFlags = 16,
        initialDataSize: usize = 24,
        pInitialData: *const c_void = 32,
    }
    struct VkPipelineCacheHeaderVersionOne 32 {
        headerSize: u32 = 0,
        headerVersion: VkPipelineCacheHeaderVersion = 4,
        vendorID: u32 = 8,
        deviceID: u32 = 12,
        pipelineCacheUUID: [u8; VK_UUID_SIZE as usize] = 16,
    }
    struct VkPushConstantRange 12 {
        stageFlags: VkShaderStageFlags = 0,
        offset: u32 = 4,
        size: u32 = 8,
    }
    struct VkPipelineLayoutCreateInfo 48 as 30 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineLayoutCreateFlags = 16,
        setLayoutCount: u32 = 20,
        pSetLayouts: *const VkDescriptorSetLayout = 24,
        pushConstantRangeCount: u32 = 32,
        pPushConstantRanges: *const VkPushConstantRange = 40,
    }
    struct VkSamplerCreateInfo 80 as 31 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkSamplerCreateFlags = 16,
        magFilter: VkFilter = 20,
        minFilter: VkFilter = 24,
        mipmapMode: VkSamplerMipmapMode = 28,
        addressModeU: VkSamplerAddressMode = 32,
        addressModeV: VkSamplerAddressMode = 36,
        addressModeW: VkSamplerAddressMode = 40,
        mipLodBias: f32 = 44,
        anisotropyEnable: u32 = 48,
        maxAnisotropy: f32 = 52,
        compareEnable: u32 = 56,
        compareOp: VkCompareOp = 60,
        minLod: f32 = 64,
        maxLod: f32 = 68,
        borderColor: VkBorderColor = 72,
        unnormalizedCoordinates: u32 = 76,
    }
    struct VkCommandPoolCreateInfo 24 as 39 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkCommandPoolCreateFlags = 16,
        queueFamilyIndex: u32 = 20,
    }
    struct VkCommandBufferAllocateInfo 32 as 40 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        commandPool: VkCommandPool = 16,
        level: VkCommandBufferLevel = 24,
        commandBufferCount: u32 = 28,
    }
    struct VkCommandBufferInheritanceInfo 56 as 41 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        renderPass: VkRenderPass = 16,
        subpass: u32 = 24,
        framebuffer: VkFramebuffer = 32,
        occlusionQueryEnable: u32 = 40,
        queryFlags: VkQueryControlFlags = 44,
        pipelineStatistics: VkQueryPipelineStatisticFlags = 48,
    }
    struct VkCommandBufferBeginInfo 32 as 42 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkCommandBufferUsageFlags = 16,
        pInheritanceInfo: *const VkCommandBufferInheritanceInfo = 24,
    }
    struct VkRenderPassBeginInfo 64 as 43 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        renderPass: VkRenderPass = 16,
        framebuffer: VkFramebuffer = 24,
        renderArea: VkRect2D = 32,
        clearValueCount: u32 = 48,
        pClearValues: *const VkClearValue = 56,
    }
    union VkClearColorValue 16 {
        float32: [f32; 4] = 0,
        int32: [i32; 4] = 0,
        uint32: [u32; 4] = 0,
    }
    struct VkClearDepthStencilValue 8 + PartialEq {
        depth: f32 = 0,
        stencil: u32 = 4,
    }
    union VkClearValue 16 {
        color: VkClearColorValue = 0,
        depthStencil: VkClearDepthStencilValue = 0,
    }
    struct VkClearAttachment 24 {
        aspectMask: VkImageAspectFlags = 0,
        colorAttachment: u32 = 4,
        clearValue: VkClearValue = 8,
    }
    struct VkAttachmentDescription 36 {
        flags: VkAttachmentDescriptionFlags = 0,
        format: VkFormat = 4,
        samples: VkSampleCountFlagBits = 8,
        loadOp: VkAttachmentLoadOp = 12,
        storeOp: VkAttachmentStoreOp = 16,
        stencilLoadOp: VkAttachmentLoadOp = 20,
        stencilStoreOp: VkAttachmentStoreOp = 24,
        initialLayout: VkImageLayout = 28,
        finalLayout: VkImageLayout = 32,
    }
    struct VkAttachmentReference 8 {
        attachment: u32 = 0,
        layout: VkImageLayout = 4,
    }
    struct VkSubpassDescription 72 {
        flags: VkSubpassDescriptionFlags = 0,
        pipelineBindPoint: VkPipelineBindPoint = 4,
        inputAttachmentCount: u32 = 8,
        pInputAttachments: *const VkAttachmentReference = 16,
        colorAttachmentCount: u32 = 24,
        pColorAttachments: *const VkAttachmentReference = 32,
        pResolveAttachments: *const VkAttachmentReference = 40,
        pDepthStencilAttachment: *const VkAttachmentReference = 48,
        preserveAttachmentCount: u32 = 56,
        pPreserveAttachments: *const u32 = 64,
    }
    struct VkSubpassDependency 28 {
        srcSubpass: u32 = 0,
        dstSubpass: u32 = 4,
        srcStageMask: VkPipelineStageFlags = 8,
        dstStageMask: VkPipelineStageFlags = 12,
        srcAccessMask: VkAccessFlags = 16,
        dstAccessMask: VkAccessFlags = 20,
        dependencyFlags: VkDependencyFlags = 24,
    }
    struct VkRenderPassCreateInfo 64 as 38 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkRenderPassCreateFlags = 16,
        attachmentCount: u32 = 20,
        pAttachments: *const VkAttachmentDescription = 24,
        subpassCount: u32 = 32,
        pSubpasses: *const VkSubpassDescription = 40,
        dependencyCount: u32 = 48,
        pDependencies: *const VkSubpassDependency = 56,
    }
    struct VkEventCreateInfo 24 as 10 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkEventCreateFlags = 16,
    }
    struct VkFenceCreateInfo 24 as 8 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkFenceCreateFlags = 16,
    }
    struct VkPhysicalDeviceFeatures 220 + PartialEq {
        robustBufferAccess: u32 = 0,
        fullDrawIndexUint32: u32 = 4,
        imageCubeArray: u32 = 8,
        independentBlend: u32 = 12,
        geometryShader: u32 = 16,
        tessellationShader: u32 = 20,
        sampleRateShading: u32 = 24,
        dualSrcBlend: u32 = 28,
        logicOp: u32 = 32,
        multiDrawIndirect: u32 = 36,
        drawIndirectFirstInstance: u32 = 40,
        depthClamp: u32 = 44,
        depthBiasClamp: u32 = 48,
        fillModeNonSolid: u32 = 52,
        depthBounds: u32 = 56,
        wideLines: u32 = 60,
        largePoints: u32 = 64,
        alphaToOne: u32 = 68,
        multiViewport: u32 = 72,
        samplerAnisotropy: u32 = 76,
        textureCompressionETC2: u32 = 80,
        textureCompressionASTC_LDR: u32 = 84,
        textureCompressionBC: u32 = 88,
        occlusionQueryPrecise: u32 = 92,
        pipelineStatisticsQuery: u32 = 96,
        vertexPipelineStoresAndAtomics: u32 = 100,
        fragmentStoresAndAtomics: u32 = 104,
        shaderTessellationAndGeometryPointSize: u32 = 108,
        shaderImageGatherExtended: u32 = 112,
        shaderStorageImageExtendedFormats: u32 = 116,
        shaderStorageImageMultisample: u32 = 120,
        shaderStorageImageReadWithoutFormat: u32 = 124,
        shaderStorageImageWriteWithoutFormat: u32 = 128,
        shaderUniformBufferArrayDynamicIndexing: u32 = 132,
        shaderSampledImageArrayDynamicIndexing: u32 = 136,
        shaderStorageBufferArrayDynamicIndexing: u32 = 140,
        shaderStorageImageArrayDynamicIndexing: u32 = 144,
        shaderClipDistance: u32 = 148,
        shaderCullDistance: u32 = 152,
        shaderFloat64: u32 = 156,
        shaderInt64: u32 = 160,
        shaderInt16: u32 = 164,
        shaderResourceResidency: u32 = 168,
        shaderResourceMinLod: u32 = 172,
        sparseBinding: u32 = 176,
        sparseResidencyBuffer: u32 = 180,
        sparseResidencyImage2D: u32 = 184,
        sparseResidencyImage3D: u32 = 188,
        sparseResidency2Samples: u32 = 192,
        sparseResidency4Samples: u32 = 196,
        sparseResidency8Samples: u32 = 200,
        sparseResidency16Samples: u32 = 204,
        sparseResidencyAliased: u32 = 208,
        variableMultisampleRate: u32 = 212,
        inheritedQueries: u32 = 216,
    }
    struct VkPhysicalDeviceSparseProperties 20 + PartialEq {
        residencyStandard2DBlockShape: u32 = 0,
        residencyStandard2DMultisampleBlockShape: u32 = 4,
        residencyStandard3DBlockShape: u32 = 8,
        residencyAlignedMipSize: u32 = 12,
        residencyNonResidentStrict: u32 = 16,
    }
    struct VkPhysicalDeviceLimits 504 {
        maxImageDimension1D: u32 = 0,
        maxImageDimension2D: u32 = 4,
        maxImageDimension3D: u32 = 8,
        maxImageDimensionCube: u32 = 12,
        maxImageArrayLayers: u32 = 16,
        maxTexelBufferElements: u32 = 20,
        maxUniformBufferRange: u32 = 24,
        maxStorageBufferRange: u32 = 28,
        maxPushConstantsSize: u32 = 32,
        maxMemoryAllocationCount: u32 = 36,
        maxSamplerAllocationCount: u32 = 40,
        bufferImageGranularity: u64 = 48,
        sparseAddressSpaceSize: u64 = 56,
        maxBoundDescriptorSets: u32 = 64,
        maxPerStageDescriptorSamplers: u32 = 68,
        maxPerStageDescriptorUniformBuffers: u32 = 72,
        maxPerStageDescriptorStorageBuffers: u32 = 76,
        maxPerStageDescriptorSampledImages: u32 = 80,
        maxPerStageDescriptorStorageImages: u32 = 84,
        maxPerStageDescriptorInputAttachments: u32 = 88,
        maxPerStageResources: u32 = 92,
        maxDescriptorSetSamplers: u32 = 96,
        maxDescriptorSetUniformBuffers: u32 = 100,
        maxDescriptorSetUniformBuffersDynamic: u32 = 104,
        maxDescriptorSetStorageBuffers: u32 = 108,
        maxDescriptorSetStorageBuffersDynamic: u32 = 112,
        maxDescriptorSetSampledImages: u32 = 116,
        maxDescriptorSetStorageImages: u32 = 120,
        maxDescriptorSetInputAttachments: u32 = 124,
        maxVertexInputAttributes: u32 = 128,
        maxVertexInputBindings: u32 = 132,
        maxVertexInputAttributeOffset: u32 = 136,
        maxVertexInputBindingStride: u32 = 140,
        maxVertexOutputComponents: u32 = 144,
        maxTessellationGenerationLevel: u32 = 148,
        maxTessellationPatchSize: u32 = 152,
        maxTessellationControlPerVertexInputComponents: u32 = 156,
        maxTessellationControlPerVertexOutputComponents: u32 = 160,
        maxTessellationControlPerPatchOutputComponents: u32 = 164,
        maxTessellationControlTotalOutputComponents: u32 = 168,
        maxTessellationEvaluationInputComponents: u32 = 172,
        maxTessellationEvaluationOutputComponents: u32 = 176,
        maxGeometryShaderInvocations: u32 = 180,
        maxGeometryInputComponents: u32 = 184,
        maxGeometryOutputComponents: u32 = 188,
        maxGeometryOutputVertices: u32 = 192,
        maxGeometryTotalOutputComponents: u32 = 196,
        maxFragmentInputComponents: u32 = 200,
        maxFragmentOutputAttachments: u32 = 204,
        maxFragmentDualSrcAttachments: u32 = 208,
        maxFragmentCombinedOutputResources: u32 = 212,
        maxComputeSharedMemorySize: u32 = 216,
        maxComputeWorkGroupCount: [u32; 3] = 220,
        maxComputeWorkGroupInvocations: u32 = 232,
        maxComputeWorkGroupSize: [u32; 3] = 236,
        subPixelPrecisionBits: u32 = 248,
        subTexelPrecisionBits: u32 = 252,
        mipmapPrecisionBits: u32 = 256,
        maxDrawIndexedIndexValue: u32 = 260,
        maxDrawIndirectCount: u32 = 264,
        maxSamplerLodBias: f32 = 268,
        maxSamplerAnisotropy: f32 = 272,
        maxViewports: u32 = 276,
        maxViewportDimensions: [u32; 2] = 280,
        viewportBoundsRange: [f32; 2] = 288,
        viewportSubPixelBits: u32 = 296,
        minMemoryMapAlignment: usize = 304,
        minTexelBufferOffsetAlignment: u64 = 312,
        minUniformBufferOffsetAlignment: u64 = 320,
        minStorageBufferOffsetAlignment: u64 = 328,
        minTexelOffset: i32 = 336,
        maxTexelOffset: u32 = 340,
        minTexelGatherOffset: i32 = 344,
        maxTexelGatherOffset: u32 = 348,
        minInterpolationOffset: f32 = 352,
        maxInterpolationOffset: f32 = 356,
        subPixelInterpolationOffsetBits: u32 = 360,
        maxFramebufferWidth: u32 = 364,
        maxFramebufferHeight: u32 = 368,
        maxFramebufferLayers: u32 = 372,
        framebufferColorSampleCounts: VkSampleCountFlags = 376,
        framebufferDepthSampleCounts: VkSampleCountFlags = 380,
        framebufferStencilSampleCounts: VkSampleCountFlags = 384,
        framebufferNoAttachmentsSampleCounts: VkSampleCountFlags = 388,
        maxColorAttachments: u32 = 392,
        sampledImageColorSampleCounts: VkSampleCountFlags = 396,
        sampledImageIntegerSampleCounts: VkSampleCountFlags = 400,
        sampledImageDepthSampleCounts: VkSampleCountFlags = 404,
        sampledImageStencilSampleCounts: VkSampleCountFlags = 408,
        storageImageSampleCounts: VkSampleCountFlags = 412,
        maxSampleMaskWords: u32 = 416,
        timestampComputeAndGraphics: u32 = 420,
        timestampPeriod: f32 = 424,
        maxClipDistances: u32 = 428,
        maxCullDistances: u32 = 432,
        maxCombinedClipAndCullDistances: u32 = 436,
        discreteQueuePriorities: u32 = 440,
        pointSizeRange: [f32; 2] = 444,
        lineWidthRange: [f32; 2] = 452,
        pointSizeGranularity: f32 = 460,
        lineWidthGranularity: f32 = 464,
        strictLines: u32 = 468,
        standardSampleLocations: u32 = 472,
        optimalBufferCopyOffsetAlignment: u64 = 480,
        optimalBufferCopyRowPitchAlignment: u64 = 488,
        nonCoherentAtomSize: u64 = 496,
    }
    struct VkSemaphoreCreateInfo 24 as 9 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkSemaphoreCreateFlags = 16,
    }
    struct VkQueryPoolCreateInfo 32 as 11 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkQueryPoolCreateFlags = 16,
        queryType: VkQueryType = 20,
        queryCount: u32 = 24,
        pipelineStatistics: VkQueryPipelineStatisticFlags = 28,
    }
    struct VkFramebufferCreateInfo 64 as 37 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkFramebufferCreateFlags = 16,
        renderPass: VkRenderPass = 24,
        attachmentCount: u32 = 32,
        pAttachments: *const VkImageView = 40,
        width: u32 = 48,
        height: u32 = 52,
        layers: u32 = 56,
    }
    struct VkSubmitInfo 72 as 4 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        waitSemaphoreCount: u32 = 16,
        pWaitSemaphores: *const VkSemaphore = 24,
        pWaitDstStageMask: *const VkPipelineStageFlags = 32,
        commandBufferCount: u32 = 40,
        pCommandBuffers: *const VkCommandBuffer = 48,
        signalSemaphoreCount: u32 = 56,
        pSignalSemaphores: *const VkSemaphore = 64,
    }
    struct VkSurfaceCapabilitiesKHR 52 {
        minImageCount: u32 = 0,
        maxImageCount: u32 = 4,
        currentExtent: VkExtent2D = 8,
        minImageExtent: VkExtent2D = 16,
        maxImageExtent: VkExtent2D = 24,
        maxImageArrayLayers: u32 = 32,
        supportedTransforms: VkSurfaceTransformFlagsKHR = 36,
        currentTransform: VkSurfaceTransformFlagBitsKHR = 40,
        supportedCompositeAlpha: VkCompositeAlphaFlagsKHR = 44,
        supportedUsageFlags: VkImageUsageFlags = 48,
    }
    struct VkWaylandSurfaceCreateInfoKHR 40 as 1000006000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkWaylandSurfaceCreateFlagsKHR = 16,
        display: *mut c_void = 24,
        surface: *mut c_void = 32,
    }
    struct VkSurfaceFormatKHR 8 {
        format: VkFormat = 0,
        colorSpace: VkColorSpaceKHR = 4,
    }
    struct VkSwapchainCreateInfoKHR 104 as 1000001000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkSwapchainCreateFlagsKHR = 16,
        surface: VkSurfaceKHR = 24,
        minImageCount: u32 = 32,
        imageFormat: VkFormat = 36,
        imageColorSpace: VkColorSpaceKHR = 40,
        imageExtent: VkExtent2D = 44,
        imageArrayLayers: u32 = 52,
        imageUsage: VkImageUsageFlags = 56,
        imageSharingMode: VkSharingMode = 60,
        queueFamilyIndexCount: u32 = 64,
        pQueueFamilyIndices: *const u32 = 72,
        preTransform: VkSurfaceTransformFlagBitsKHR = 80,
        compositeAlpha: VkCompositeAlphaFlagBitsKHR = 84,
        presentMode: VkPresentModeKHR = 88,
        clipped: u32 = 92,
        oldSwapchain: VkSwapchainKHR = 96,
    }
    struct VkPresentInfoKHR 64 as 1000001001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        waitSemaphoreCount: u32 = 16,
        pWaitSemaphores: *const VkSemaphore = 24,
        swapchainCount: u32 = 32,
        pSwapchains: *const VkSwapchainKHR = 40,
        pImageIndices: *const u32 = 48,
        pResults: *mut VkResult = 56,
    }
    struct VkPrivateDataSlotCreateInfo 24 as 1000295002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPrivateDataSlotCreateFlags = 16,
    }
    struct VkPhysicalDeviceFeatures2 240 as 1000059000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        features: VkPhysicalDeviceFeatures = 16,
    }
    struct VkPhysicalDeviceProperties2 840 as 1000059001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        properties: VkPhysicalDeviceProperties = 16,
    }
    struct VkFormatProperties2 32 as 1000059002 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        formatProperties: VkFormatProperties = 16,
    }
    struct VkImageFormatProperties2 48 as 1000059003 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        imageFormatProperties: VkImageFormatProperties = 16,
    }
    struct VkPhysicalDeviceImageFormatInfo2 40 as 1000059004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        format: VkFormat = 16,
        type_: VkImageType = 20,
        tiling: VkImageTiling = 24,
        usage: VkImageUsageFlags = 28,
        flags: VkImageCreateFlags = 32,
    }
    struct VkQueueFamilyProperties2 40 as 1000059005 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        queueFamilyProperties: VkQueueFamilyProperties = 16,
    }
    struct VkPhysicalDeviceMemoryProperties2 536 as 1000059006 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        memoryProperties: VkPhysicalDeviceMemoryProperties = 16,
    }
    struct VkSparseImageFormatProperties2 40 as 1000059007 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        properties: VkSparseImageFormatProperties = 16,
    }
    struct VkPhysicalDeviceSparseImageFormatInfo2 40 as 1000059008 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        format: VkFormat = 16,
        type_: VkImageType = 20,
        samples: VkSampleCountFlagBits = 24,
        usage: VkImageUsageFlags = 28,
        tiling: VkImageTiling = 32,
    }
    struct VkConformanceVersion 4 + PartialEq {
        major: u8 = 0,
        minor: u8 = 1,
        subminor: u8 = 2,
        patch: u8 = 3,
    }
    struct VkPhysicalDeviceDriverProperties 536 as 1000196000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        driverID: VkDriverId = 16,
        driverName: [c_char; VK_MAX_DRIVER_NAME_SIZE as usize] = 20,
        driverInfo: [c_char; VK_MAX_DRIVER_INFO_SIZE as usize] = 276,
        conformanceVersion: VkConformanceVersion = 532,
    }
    struct VkExternalMemoryProperties 12 {
        externalMemoryFeatures: VkExternalMemoryFeatureFlags = 0,
        exportFromImportedHandleTypes: VkExternalMemoryHandleTypeFlags = 4,
        compatibleHandleTypes: VkExternalMemoryHandleTypeFlags = 8,
    }
    struct VkPhysicalDeviceExternalImageFormatInfo 24 as 1000071000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        handleType: VkExternalMemoryHandleTypeFlagBits = 16,
    }
    struct VkExternalImageFormatProperties 32 as 1000071001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        externalMemoryProperties: VkExternalMemoryProperties = 16,
    }
    struct VkPhysicalDeviceExternalBufferInfo 32 as 1000071002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkBufferCreateFlags = 16,
        usage: VkBufferUsageFlags = 20,
        handleType: VkExternalMemoryHandleTypeFlagBits = 24,
    }
    struct VkExternalBufferProperties 32 as 1000071003 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        externalMemoryProperties: VkExternalMemoryProperties = 16,
    }
    struct VkPhysicalDeviceIDProperties 64 as 1000071004 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        deviceUUID: [u8; VK_UUID_SIZE as usize] = 16,
        driverUUID: [u8; VK_UUID_SIZE as usize] = 32,
        deviceLUID: [u8; VK_LUID_SIZE as usize] = 48,
        deviceNodeMask: u32 = 56,
        deviceLUIDValid: u32 = 60,
    }
    struct VkExternalMemoryImageCreateInfo 24 as 1000072001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        handleTypes: VkExternalMemoryHandleTypeFlags = 16,
    }
    struct VkExportMemoryAllocateInfo 24 as 1000072002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        handleTypes: VkExternalMemoryHandleTypeFlags = 16,
    }
    struct VkImportMemoryFdInfoKHR 24 as 1000074000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        handleType: VkExternalMemoryHandleTypeFlagBits = 16,
        fd: i32 = 20,
    }
    struct VkMemoryFdPropertiesKHR 24 as 1000074001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        memoryTypeBits: u32 = 16,
    }
    struct VkMemoryGetFdInfoKHR 32 as 1000074002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        memory: VkDeviceMemory = 16,
        handleType: VkExternalMemoryHandleTypeFlagBits = 24,
    }
    struct VkPhysicalDeviceExternalSemaphoreInfo 24 as 1000076000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        handleType: VkExternalSemaphoreHandleTypeFlagBits = 16,
    }
    struct VkExternalSemaphoreProperties 32 as 1000076001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        exportFromImportedHandleTypes: VkExternalSemaphoreHandleTypeFlags = 16,
        compatibleHandleTypes: VkExternalSemaphoreHandleTypeFlags = 20,
        externalSemaphoreFeatures: VkExternalSemaphoreFeatureFlags = 24,
    }
    struct VkImportSemaphoreFdInfoKHR 40 as 1000079000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        semaphore: VkSemaphore = 16,
        flags: VkSemaphoreImportFlags = 24,
        handleType: VkExternalSemaphoreHandleTypeFlagBits = 28,
        fd: i32 = 32,
    }
    struct VkSemaphoreGetFdInfoKHR 32 as 1000079001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        semaphore: VkSemaphore = 16,
        handleType: VkExternalSemaphoreHandleTypeFlagBits = 24,
    }
    struct VkPhysicalDeviceExternalFenceInfo 24 as 1000112000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        handleType: VkExternalFenceHandleTypeFlagBits = 16,
    }
    struct VkExternalFenceProperties 32 as 1000112001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        exportFromImportedHandleTypes: VkExternalFenceHandleTypeFlags = 16,
        compatibleHandleTypes: VkExternalFenceHandleTypeFlags = 20,
        externalFenceFeatures: VkExternalFenceFeatureFlags = 24,
    }
    struct VkPhysicalDeviceMultiviewProperties 24 as 1000053002 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxMultiviewViewCount: u32 = 16,
        maxMultiviewInstanceIndex: u32 = 20,
    }
    struct VkRenderPassMultiviewCreateInfo 64 as 1000053000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        subpassCount: u32 = 16,
        pViewMasks: *const u32 = 24,
        dependencyCount: u32 = 32,
        pViewOffsets: *const i32 = 40,
        correlationMaskCount: u32 = 48,
        pCorrelationMasks: *const u32 = 56,
    }
    struct VkPhysicalDeviceGroupProperties 288 as 1000070000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        physicalDeviceCount: u32 = 16,
        physicalDevices: [VkPhysicalDevice; VK_MAX_DEVICE_GROUP_SIZE as usize] = 24,
        subsetAllocation: u32 = 280,
    }
    struct VkBindBufferMemoryInfo 40 as 1000157000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        buffer: VkBuffer = 16,
        memory: VkDeviceMemory = 24,
        memoryOffset: u64 = 32,
    }
    struct VkBindImageMemoryInfo 40 as 1000157001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        image: VkImage = 16,
        memory: VkDeviceMemory = 24,
        memoryOffset: u64 = 32,
    }
    struct VkDeviceGroupPresentCapabilitiesKHR 152 as 1000060007 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        presentMask: [u32; VK_MAX_DEVICE_GROUP_SIZE as usize] = 16,
        modes: VkDeviceGroupPresentModeFlagsKHR = 144,
    }
    struct VkImageSwapchainCreateInfoKHR 24 as 1000060008 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        swapchain: VkSwapchainKHR = 16,
    }
    struct VkBindImageMemorySwapchainInfoKHR 32 as 1000060009 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        swapchain: VkSwapchainKHR = 16,
        imageIndex: u32 = 24,
    }
    struct VkAcquireNextImageInfoKHR 56 as 1000060010 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        swapchain: VkSwapchainKHR = 16,
        timeout: u64 = 24,
        semaphore: VkSemaphore = 32,
        fence: VkFence = 40,
        deviceMask: u32 = 48,
    }
    struct VkDescriptorUpdateTemplateEntry 32 {
        dstBinding: u32 = 0,
        dstArrayElement: u32 = 4,
        descriptorCount: u32 = 8,
        descriptorType: VkDescriptorType = 12,
        offset: usize = 16,
        stride: usize = 24,
    }
    struct VkDescriptorUpdateTemplateCreateInfo 72 as 1000085000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkDescriptorUpdateTemplateCreateFlags = 16,
        descriptorUpdateEntryCount: u32 = 20,
        pDescriptorUpdateEntries: *const VkDescriptorUpdateTemplateEntry = 24,
        templateType: VkDescriptorUpdateTemplateType = 32,
        descriptorSetLayout: VkDescriptorSetLayout = 40,
        pipelineBindPoint: VkPipelineBindPoint = 48,
        pipelineLayout: VkPipelineLayout = 56,
        set: u32 = 64,
    }
    struct VkPhysicalDeviceSubgroupProperties 32 as 1000094000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        subgroupSize: u32 = 16,
        supportedStages: VkShaderStageFlags = 20,
        supportedOperations: VkSubgroupFeatureFlags = 24,
        quadOperationsInAllStages: u32 = 28,
    }
    struct VkBufferMemoryRequirementsInfo2 24 as 1000146000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        buffer: VkBuffer = 16,
    }
    struct VkDeviceBufferMemoryRequirements 24 as 1000413002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        pCreateInfo: *const VkBufferCreateInfo = 16,
    }
    struct VkImageMemoryRequirementsInfo2 24 as 1000146001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        image: VkImage = 16,
    }
    struct VkImageSparseMemoryRequirementsInfo2 24 as 1000146002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        image: VkImage = 16,
    }
    struct VkDeviceImageMemoryRequirements 32 as 1000413003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        pCreateInfo: *const VkImageCreateInfo = 16,
        planeAspect: VkImageAspectFlagBits = 24,
    }
    struct VkMemoryRequirements2 40 as 1000146003 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        memoryRequirements: VkMemoryRequirements = 16,
    }
    struct VkSparseImageMemoryRequirements2 64 as 1000146004 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        memoryRequirements: VkSparseImageMemoryRequirements = 16,
    }
    struct VkPhysicalDevicePointClippingProperties 24 as 1000117000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        pointClippingBehavior: VkPointClippingBehavior = 16,
    }
    struct VkMemoryDedicatedRequirements 24 as 1000127000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        prefersDedicatedAllocation: u32 = 16,
        requiresDedicatedAllocation: u32 = 20,
    }
    struct VkSamplerYcbcrConversionCreateInfo 64 as 1000156000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        format: VkFormat = 16,
        ycbcrModel: VkSamplerYcbcrModelConversion = 20,
        ycbcrRange: VkSamplerYcbcrRange = 24,
        components: VkComponentMapping = 28,
        xChromaOffset: VkChromaLocation = 44,
        yChromaOffset: VkChromaLocation = 48,
        chromaFilter: VkFilter = 52,
        forceExplicitReconstruction: u32 = 56,
    }
    struct VkPhysicalDeviceProtectedMemoryProperties 24 as 1000145002 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        protectedNoFault: u32 = 16,
    }
    struct VkDeviceQueueInfo2 32 as 1000145003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkDeviceQueueCreateFlags = 16,
        queueFamilyIndex: u32 = 20,
        queueIndex: u32 = 24,
    }
    struct VkPhysicalDeviceSamplerFilterMinmaxProperties 24 as 1000130000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        filterMinmaxSingleComponentFormats: u32 = 16,
        filterMinmaxImageComponentMapping: u32 = 20,
    }
    struct VkSamplerReductionModeCreateInfo 24 as 1000130001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        reductionMode: VkSamplerReductionMode = 16,
    }
    struct VkPhysicalDeviceInlineUniformBlockProperties 40 as 1000138001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxInlineUniformBlockSize: u32 = 16,
        maxPerStageDescriptorInlineUniformBlocks: u32 = 20,
        maxPerStageDescriptorUpdateAfterBindInlineUniformBlocks: u32 = 24,
        maxDescriptorSetInlineUniformBlocks: u32 = 28,
        maxDescriptorSetUpdateAfterBindInlineUniformBlocks: u32 = 32,
    }
    struct VkWriteDescriptorSetInlineUniformBlock 32 as 1000138002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        dataSize: u32 = 16,
        pData: *const c_void = 24,
    }
    struct VkDescriptorPoolInlineUniformBlockCreateInfo 24 as 1000138003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        maxInlineUniformBlockBindings: u32 = 16,
    }
    struct VkImageFormatListCreateInfo 32 as 1000147000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        viewFormatCount: u32 = 16,
        pViewFormats: *const VkFormat = 24,
    }
    struct VkPhysicalDeviceMaintenance3Properties 32 as 1000168000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxPerSetDescriptors: u32 = 16,
        maxMemoryAllocationSize: u64 = 24,
    }
    struct VkPhysicalDeviceMaintenance4Properties 24 as 1000413001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxBufferSize: u64 = 16,
    }
    struct VkPhysicalDeviceMaintenance5Properties 40 as 1000470001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        earlyFragmentMultisampleCoverageAfterSampleCounting: u32 = 16,
        earlyFragmentSampleMaskTestBeforeSampleCounting: u32 = 20,
        depthStencilSwizzleOneSupport: u32 = 24,
        polygonModePointSize: u32 = 28,
        nonStrictSinglePixelWideLinesUseParallelogram: u32 = 32,
        nonStrictWideLinesUseParallelogram: u32 = 36,
    }
    struct VkRenderingAreaInfo 40 as 1000470003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        viewMask: u32 = 16,
        colorAttachmentCount: u32 = 20,
        pColorAttachmentFormats: *const VkFormat = 24,
        depthAttachmentFormat: VkFormat = 32,
        stencilAttachmentFormat: VkFormat = 36,
    }
    struct VkDescriptorSetLayoutSupport 24 as 1000168001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        supported: u32 = 16,
    }
    struct VkPhysicalDeviceFloatControlsProperties 88 as 1000197000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        denormBehaviorIndependence: VkShaderFloatControlsIndependence = 16,
        roundingModeIndependence: VkShaderFloatControlsIndependence = 20,
        shaderSignedZeroInfNanPreserveFloat16: u32 = 24,
        shaderSignedZeroInfNanPreserveFloat32: u32 = 28,
        shaderSignedZeroInfNanPreserveFloat64: u32 = 32,
        shaderDenormPreserveFloat16: u32 = 36,
        shaderDenormPreserveFloat32: u32 = 40,
        shaderDenormPreserveFloat64: u32 = 44,
        shaderDenormFlushToZeroFloat16: u32 = 48,
        shaderDenormFlushToZeroFloat32: u32 = 52,
        shaderDenormFlushToZeroFloat64: u32 = 56,
        shaderRoundingModeRTEFloat16: u32 = 60,
        shaderRoundingModeRTEFloat32: u32 = 64,
        shaderRoundingModeRTEFloat64: u32 = 68,
        shaderRoundingModeRTZFloat16: u32 = 72,
        shaderRoundingModeRTZFloat32: u32 = 76,
        shaderRoundingModeRTZFloat64: u32 = 80,
    }
    struct VkPhysicalDeviceDescriptorIndexingProperties 112 as 1000161002 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxUpdateAfterBindDescriptorsInAllPools: u32 = 16,
        shaderUniformBufferArrayNonUniformIndexingNative: u32 = 20,
        shaderSampledImageArrayNonUniformIndexingNative: u32 = 24,
        shaderStorageBufferArrayNonUniformIndexingNative: u32 = 28,
        shaderStorageImageArrayNonUniformIndexingNative: u32 = 32,
        shaderInputAttachmentArrayNonUniformIndexingNative: u32 = 36,
        robustBufferAccessUpdateAfterBind: u32 = 40,
        quadDivergentImplicitLod: u32 = 44,
        maxPerStageDescriptorUpdateAfterBindSamplers: u32 = 48,
        maxPerStageDescriptorUpdateAfterBindUniformBuffers: u32 = 52,
        maxPerStageDescriptorUpdateAfterBindStorageBuffers: u32 = 56,
        maxPerStageDescriptorUpdateAfterBindSampledImages: u32 = 60,
        maxPerStageDescriptorUpdateAfterBindStorageImages: u32 = 64,
        maxPerStageDescriptorUpdateAfterBindInputAttachments: u32 = 68,
        maxPerStageUpdateAfterBindResources: u32 = 72,
        maxDescriptorSetUpdateAfterBindSamplers: u32 = 76,
        maxDescriptorSetUpdateAfterBindUniformBuffers: u32 = 80,
        maxDescriptorSetUpdateAfterBindUniformBuffersDynamic: u32 = 84,
        maxDescriptorSetUpdateAfterBindStorageBuffers: u32 = 88,
        maxDescriptorSetUpdateAfterBindStorageBuffersDynamic: u32 = 92,
        maxDescriptorSetUpdateAfterBindSampledImages: u32 = 96,
        maxDescriptorSetUpdateAfterBindStorageImages: u32 = 100,
        maxDescriptorSetUpdateAfterBindInputAttachments: u32 = 104,
    }
    struct VkAttachmentDescription2 56 as 1000109000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkAttachmentDescriptionFlags = 16,
        format: VkFormat = 20,
        samples: VkSampleCountFlagBits = 24,
        loadOp: VkAttachmentLoadOp = 28,
        storeOp: VkAttachmentStoreOp = 32,
        stencilLoadOp: VkAttachmentLoadOp = 36,
        stencilStoreOp: VkAttachmentStoreOp = 40,
        initialLayout: VkImageLayout = 44,
        finalLayout: VkImageLayout = 48,
    }
    struct VkAttachmentReference2 32 as 1000109001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        attachment: u32 = 16,
        layout: VkImageLayout = 20,
        aspectMask: VkImageAspectFlags = 24,
    }
    struct VkSubpassDescription2 88 as 1000109002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkSubpassDescriptionFlags = 16,
        pipelineBindPoint: VkPipelineBindPoint = 20,
        viewMask: u32 = 24,
        inputAttachmentCount: u32 = 28,
        pInputAttachments: *const VkAttachmentReference2 = 32,
        colorAttachmentCount: u32 = 40,
        pColorAttachments: *const VkAttachmentReference2 = 48,
        pResolveAttachments: *const VkAttachmentReference2 = 56,
        pDepthStencilAttachment: *const VkAttachmentReference2 = 64,
        preserveAttachmentCount: u32 = 72,
        pPreserveAttachments: *const u32 = 80,
    }
    struct VkSubpassDependency2 48 as 1000109003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcSubpass: u32 = 16,
        dstSubpass: u32 = 20,
        srcStageMask: VkPipelineStageFlags = 24,
        dstStageMask: VkPipelineStageFlags = 28,
        srcAccessMask: VkAccessFlags = 32,
        dstAccessMask: VkAccessFlags = 36,
        dependencyFlags: VkDependencyFlags = 40,
        viewOffset: i32 = 44,
    }
    struct VkRenderPassCreateInfo2 80 as 1000109004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkRenderPassCreateFlags = 16,
        attachmentCount: u32 = 20,
        pAttachments: *const VkAttachmentDescription2 = 24,
        subpassCount: u32 = 32,
        pSubpasses: *const VkSubpassDescription2 = 40,
        dependencyCount: u32 = 48,
        pDependencies: *const VkSubpassDependency2 = 56,
        correlatedViewMaskCount: u32 = 64,
        pCorrelatedViewMasks: *const u32 = 72,
    }
    struct VkSubpassBeginInfo 24 as 1000109005 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        contents: VkSubpassContents = 16,
    }
    struct VkSubpassEndInfo 16 as 1000109006 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
    }
    struct VkPhysicalDeviceTimelineSemaphoreFeatures 24 as 1000207000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        timelineSemaphore: u32 = 16,
    }
    struct VkPhysicalDeviceTimelineSemaphoreProperties 24 as 1000207001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxTimelineSemaphoreValueDifference: u64 = 16,
    }
    struct VkSemaphoreTypeCreateInfo 32 as 1000207002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        semaphoreType: VkSemaphoreType = 16,
        initialValue: u64 = 24,
    }
    struct VkTimelineSemaphoreSubmitInfo 48 as 1000207003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        waitSemaphoreValueCount: u32 = 16,
        pWaitSemaphoreValues: *const u64 = 24,
        signalSemaphoreValueCount: u32 = 32,
        pSignalSemaphoreValues: *const u64 = 40,
    }
    struct VkSemaphoreWaitInfo 40 as 1000207004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkSemaphoreWaitFlags = 16,
        semaphoreCount: u32 = 20,
        pSemaphores: *const VkSemaphore = 24,
        pValues: *const u64 = 32,
    }
    struct VkSemaphoreSignalInfo 32 as 1000207005 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        semaphore: VkSemaphore = 16,
        value: u64 = 24,
    }
    struct VkVertexInputBindingDivisorDescription 8 + PartialEq {
        binding: u32 = 0,
        divisor: u32 = 4,
    }
    struct VkPipelineVertexInputDivisorStateCreateInfo 32 as 1000190001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        vertexBindingDivisorCount: u32 = 16,
        pVertexBindingDivisors: *const VkVertexInputBindingDivisorDescription = 24,
    }
    struct VkPhysicalDeviceVertexAttributeDivisorPropertiesEXT 24 as 1000190000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxVertexAttribDivisor: u32 = 16,
    }
    struct VkPhysicalDeviceVertexAttributeDivisorProperties 24 as 1000525000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxVertexAttribDivisor: u32 = 16,
        supportsNonZeroFirstInstance: u32 = 20,
    }
    struct VkPhysicalDeviceDepthStencilResolveProperties 32 as 1000199000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        supportedDepthResolveModes: VkResolveModeFlags = 16,
        supportedStencilResolveModes: VkResolveModeFlags = 20,
        independentResolveNone: u32 = 24,
        independentResolve: u32 = 28,
    }
    struct VkSubpassDescriptionDepthStencilResolve 32 as 1000199001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        depthResolveMode: VkResolveModeFlagBits = 16,
        stencilResolveMode: VkResolveModeFlagBits = 20,
        pDepthStencilResolveAttachment: *const VkAttachmentReference2 = 24,
    }
    struct VkPhysicalDeviceTransformFeedbackPropertiesEXT 64 as 1000028001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxTransformFeedbackStreams: u32 = 16,
        maxTransformFeedbackBuffers: u32 = 20,
        maxTransformFeedbackBufferSize: u64 = 24,
        maxTransformFeedbackStreamDataSize: u32 = 32,
        maxTransformFeedbackBufferDataSize: u32 = 36,
        maxTransformFeedbackBufferDataStride: u32 = 40,
        transformFeedbackQueries: u32 = 44,
        transformFeedbackStreamsLinesTriangles: u32 = 48,
        transformFeedbackRasterizationStreamSelect: u32 = 52,
        transformFeedbackDraw: u32 = 56,
    }
    struct VkDrmFormatModifierPropertiesListEXT 32 as 1000158000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        drmFormatModifierCount: u32 = 16,
        pDrmFormatModifierProperties: *mut VkDrmFormatModifierPropertiesEXT = 24,
    }
    struct VkDrmFormatModifierPropertiesEXT 16 {
        drmFormatModifier: u64 = 0,
        drmFormatModifierPlaneCount: u32 = 8,
        drmFormatModifierTilingFeatures: VkFormatFeatureFlags = 12,
    }
    struct VkPhysicalDeviceImageDrmFormatModifierInfoEXT 40 as 1000158002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        drmFormatModifier: u64 = 16,
        sharingMode: VkSharingMode = 24,
        queueFamilyIndexCount: u32 = 28,
        pQueueFamilyIndices: *const u32 = 32,
    }
    struct VkImageDrmFormatModifierListCreateInfoEXT 32 as 1000158003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        drmFormatModifierCount: u32 = 16,
        pDrmFormatModifiers: *const u64 = 24,
    }
    struct VkImageDrmFormatModifierExplicitCreateInfoEXT 40 as 1000158004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        drmFormatModifier: u64 = 16,
        drmFormatModifierPlaneCount: u32 = 24,
        pPlaneLayouts: *const VkSubresourceLayout = 32,
    }
    struct VkImageDrmFormatModifierPropertiesEXT 24 as 1000158005 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        drmFormatModifier: u64 = 16,
    }
    struct VkPipelineRasterizationDepthClipStateCreateInfoEXT 24 as 1000102001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkPipelineRasterizationDepthClipStateCreateFlagsEXT = 16,
        depthClipEnable: u32 = 20,
    }
    struct VkBufferDeviceAddressInfo 24 as 1000244001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        buffer: VkBuffer = 16,
    }
    struct VkRenderPassAttachmentBeginInfo 32 as 1000108003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        attachmentCount: u32 = 16,
        pAttachments: *const VkImageView = 24,
    }
    struct VkAttachmentReferenceStencilLayout 24 as 1000241001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        stencilLayout: VkImageLayout = 16,
    }
    struct VkPhysicalDeviceTexelBufferAlignmentProperties 48 as 1000281001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        storageTexelBufferOffsetAlignmentBytes: u64 = 16,
        storageTexelBufferOffsetSingleTexelAlignment: u32 = 24,
        uniformTexelBufferOffsetAlignmentBytes: u64 = 32,
        uniformTexelBufferOffsetSingleTexelAlignment: u32 = 40,
    }
    struct VkPhysicalDeviceSubgroupSizeControlProperties 32 as 1000225000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        minSubgroupSize: u32 = 16,
        maxSubgroupSize: u32 = 20,
        maxComputeWorkgroupSubgroups: u32 = 24,
        requiredSubgroupSizeStages: VkShaderStageFlags = 28,
    }
    struct VkPipelineShaderStageRequiredSubgroupSizeCreateInfo 24 as 1000225001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        requiredSubgroupSize: u32 = 16,
    }
    struct VkDeviceMemoryOpaqueCaptureAddressInfo 24 as 1000257004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        memory: VkDeviceMemory = 16,
    }
    struct VkPhysicalDeviceLineRasterizationProperties 24 as 1000259002 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        lineSubPixelPrecisionBits: u32 = 16,
    }
    struct VkPipelineRasterizationLineStateCreateInfo 32 as 1000259001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        lineRasterizationMode: VkLineRasterizationMode = 16,
        stippledLineEnable: u32 = 20,
        lineStippleFactor: u32 = 24,
        lineStipplePattern: u16 = 28,
    }
    struct VkPhysicalDeviceVulkan11Properties 112 as 50 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        deviceUUID: [u8; VK_UUID_SIZE as usize] = 16,
        driverUUID: [u8; VK_UUID_SIZE as usize] = 32,
        deviceLUID: [u8; VK_LUID_SIZE as usize] = 48,
        deviceNodeMask: u32 = 56,
        deviceLUIDValid: u32 = 60,
        subgroupSize: u32 = 64,
        subgroupSupportedStages: VkShaderStageFlags = 68,
        subgroupSupportedOperations: VkSubgroupFeatureFlags = 72,
        subgroupQuadOperationsInAllStages: u32 = 76,
        pointClippingBehavior: VkPointClippingBehavior = 80,
        maxMultiviewViewCount: u32 = 84,
        maxMultiviewInstanceIndex: u32 = 88,
        protectedNoFault: u32 = 92,
        maxPerSetDescriptors: u32 = 96,
        maxMemoryAllocationSize: u64 = 104,
    }
    struct VkPhysicalDeviceVulkan12Features 208 as 51 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        samplerMirrorClampToEdge: u32 = 16,
        drawIndirectCount: u32 = 20,
        storageBuffer8BitAccess: u32 = 24,
        uniformAndStorageBuffer8BitAccess: u32 = 28,
        storagePushConstant8: u32 = 32,
        shaderBufferInt64Atomics: u32 = 36,
        shaderSharedInt64Atomics: u32 = 40,
        shaderFloat16: u32 = 44,
        shaderInt8: u32 = 48,
        descriptorIndexing: u32 = 52,
        shaderInputAttachmentArrayDynamicIndexing: u32 = 56,
        shaderUniformTexelBufferArrayDynamicIndexing: u32 = 60,
        shaderStorageTexelBufferArrayDynamicIndexing: u32 = 64,
        shaderUniformBufferArrayNonUniformIndexing: u32 = 68,
        shaderSampledImageArrayNonUniformIndexing: u32 = 72,
        shaderStorageBufferArrayNonUniformIndexing: u32 = 76,
        shaderStorageImageArrayNonUniformIndexing: u32 = 80,
        shaderInputAttachmentArrayNonUniformIndexing: u32 = 84,
        shaderUniformTexelBufferArrayNonUniformIndexing: u32 = 88,
        shaderStorageTexelBufferArrayNonUniformIndexing: u32 = 92,
        descriptorBindingUniformBufferUpdateAfterBind: u32 = 96,
        descriptorBindingSampledImageUpdateAfterBind: u32 = 100,
        descriptorBindingStorageImageUpdateAfterBind: u32 = 104,
        descriptorBindingStorageBufferUpdateAfterBind: u32 = 108,
        descriptorBindingUniformTexelBufferUpdateAfterBind: u32 = 112,
        descriptorBindingStorageTexelBufferUpdateAfterBind: u32 = 116,
        descriptorBindingUpdateUnusedWhilePending: u32 = 120,
        descriptorBindingPartiallyBound: u32 = 124,
        descriptorBindingVariableDescriptorCount: u32 = 128,
        runtimeDescriptorArray: u32 = 132,
        samplerFilterMinmax: u32 = 136,
        scalarBlockLayout: u32 = 140,
        imagelessFramebuffer: u32 = 144,
        uniformBufferStandardLayout: u32 = 148,
        shaderSubgroupExtendedTypes: u32 = 152,
        separateDepthStencilLayouts: u32 = 156,
        hostQueryReset: u32 = 160,
        timelineSemaphore: u32 = 164,
        bufferDeviceAddress: u32 = 168,
        bufferDeviceAddressCaptureReplay: u32 = 172,
        bufferDeviceAddressMultiDevice: u32 = 176,
        vulkanMemoryModel: u32 = 180,
        vulkanMemoryModelDeviceScope: u32 = 184,
        vulkanMemoryModelAvailabilityVisibilityChains: u32 = 188,
        shaderOutputViewportIndex: u32 = 192,
        shaderOutputLayer: u32 = 196,
        subgroupBroadcastDynamicId: u32 = 200,
    }
    struct VkPhysicalDeviceVulkan12Properties 736 as 52 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        driverID: VkDriverId = 16,
        driverName: [c_char; VK_MAX_DRIVER_NAME_SIZE as usize] = 20,
        driverInfo: [c_char; VK_MAX_DRIVER_INFO_SIZE as usize] = 276,
        conformanceVersion: VkConformanceVersion = 532,
        denormBehaviorIndependence: VkShaderFloatControlsIndependence = 536,
        roundingModeIndependence: VkShaderFloatControlsIndependence = 540,
        shaderSignedZeroInfNanPreserveFloat16: u32 = 544,
        shaderSignedZeroInfNanPreserveFloat32: u32 = 548,
        shaderSignedZeroInfNanPreserveFloat64: u32 = 552,
        shaderDenormPreserveFloat16: u32 = 556,
        shaderDenormPreserveFloat32: u32 = 560,
        shaderDenormPreserveFloat64: u32 = 564,
        shaderDenormFlushToZeroFloat16: u32 = 568,
        shaderDenormFlushToZeroFloat32: u32 = 572,
        shaderDenormFlushToZeroFloat64: u32 = 576,
        shaderRoundingModeRTEFloat16: u32 = 580,
        shaderRoundingModeRTEFloat32: u32 = 584,
        shaderRoundingModeRTEFloat64: u32 = 588,
        shaderRoundingModeRTZFloat16: u32 = 592,
        shaderRoundingModeRTZFloat32: u32 = 596,
        shaderRoundingModeRTZFloat64: u32 = 600,
        maxUpdateAfterBindDescriptorsInAllPools: u32 = 604,
        shaderUniformBufferArrayNonUniformIndexingNative: u32 = 608,
        shaderSampledImageArrayNonUniformIndexingNative: u32 = 612,
        shaderStorageBufferArrayNonUniformIndexingNative: u32 = 616,
        shaderStorageImageArrayNonUniformIndexingNative: u32 = 620,
        shaderInputAttachmentArrayNonUniformIndexingNative: u32 = 624,
        robustBufferAccessUpdateAfterBind: u32 = 628,
        quadDivergentImplicitLod: u32 = 632,
        maxPerStageDescriptorUpdateAfterBindSamplers: u32 = 636,
        maxPerStageDescriptorUpdateAfterBindUniformBuffers: u32 = 640,
        maxPerStageDescriptorUpdateAfterBindStorageBuffers: u32 = 644,
        maxPerStageDescriptorUpdateAfterBindSampledImages: u32 = 648,
        maxPerStageDescriptorUpdateAfterBindStorageImages: u32 = 652,
        maxPerStageDescriptorUpdateAfterBindInputAttachments: u32 = 656,
        maxPerStageUpdateAfterBindResources: u32 = 660,
        maxDescriptorSetUpdateAfterBindSamplers: u32 = 664,
        maxDescriptorSetUpdateAfterBindUniformBuffers: u32 = 668,
        maxDescriptorSetUpdateAfterBindUniformBuffersDynamic: u32 = 672,
        maxDescriptorSetUpdateAfterBindStorageBuffers: u32 = 676,
        maxDescriptorSetUpdateAfterBindStorageBuffersDynamic: u32 = 680,
        maxDescriptorSetUpdateAfterBindSampledImages: u32 = 684,
        maxDescriptorSetUpdateAfterBindStorageImages: u32 = 688,
        maxDescriptorSetUpdateAfterBindInputAttachments: u32 = 692,
        supportedDepthResolveModes: VkResolveModeFlags = 696,
        supportedStencilResolveModes: VkResolveModeFlags = 700,
        independentResolveNone: u32 = 704,
        independentResolve: u32 = 708,
        filterMinmaxSingleComponentFormats: u32 = 712,
        filterMinmaxImageComponentMapping: u32 = 716,
        maxTimelineSemaphoreValueDifference: u64 = 720,
        framebufferIntegerColorSampleCounts: VkSampleCountFlags = 728,
    }
    struct VkPhysicalDeviceVulkan13Properties 216 as 54 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        minSubgroupSize: u32 = 16,
        maxSubgroupSize: u32 = 20,
        maxComputeWorkgroupSubgroups: u32 = 24,
        requiredSubgroupSizeStages: VkShaderStageFlags = 28,
        maxInlineUniformBlockSize: u32 = 32,
        maxPerStageDescriptorInlineUniformBlocks: u32 = 36,
        maxPerStageDescriptorUpdateAfterBindInlineUniformBlocks: u32 = 40,
        maxDescriptorSetInlineUniformBlocks: u32 = 44,
        maxDescriptorSetUpdateAfterBindInlineUniformBlocks: u32 = 48,
        maxInlineUniformTotalSize: u32 = 52,
        integerDotProduct8BitUnsignedAccelerated: u32 = 56,
        integerDotProduct8BitSignedAccelerated: u32 = 60,
        integerDotProduct8BitMixedSignednessAccelerated: u32 = 64,
        integerDotProduct4x8BitPackedUnsignedAccelerated: u32 = 68,
        integerDotProduct4x8BitPackedSignedAccelerated: u32 = 72,
        integerDotProduct4x8BitPackedMixedSignednessAccelerated: u32 = 76,
        integerDotProduct16BitUnsignedAccelerated: u32 = 80,
        integerDotProduct16BitSignedAccelerated: u32 = 84,
        integerDotProduct16BitMixedSignednessAccelerated: u32 = 88,
        integerDotProduct32BitUnsignedAccelerated: u32 = 92,
        integerDotProduct32BitSignedAccelerated: u32 = 96,
        integerDotProduct32BitMixedSignednessAccelerated: u32 = 100,
        integerDotProduct64BitUnsignedAccelerated: u32 = 104,
        integerDotProduct64BitSignedAccelerated: u32 = 108,
        integerDotProduct64BitMixedSignednessAccelerated: u32 = 112,
        integerDotProductAccumulatingSaturating8BitUnsignedAccelerated: u32 = 116,
        integerDotProductAccumulatingSaturating8BitSignedAccelerated: u32 = 120,
        integerDotProductAccumulatingSaturating8BitMixedSignednessAccelerated: u32 = 124,
        integerDotProductAccumulatingSaturating4x8BitPackedUnsignedAccelerated: u32 = 128,
        integerDotProductAccumulatingSaturating4x8BitPackedSignedAccelerated: u32 = 132,
        integerDotProductAccumulatingSaturating4x8BitPackedMixedSignednessAccelerated: u32 = 136,
        integerDotProductAccumulatingSaturating16BitUnsignedAccelerated: u32 = 140,
        integerDotProductAccumulatingSaturating16BitSignedAccelerated: u32 = 144,
        integerDotProductAccumulatingSaturating16BitMixedSignednessAccelerated: u32 = 148,
        integerDotProductAccumulatingSaturating32BitUnsignedAccelerated: u32 = 152,
        integerDotProductAccumulatingSaturating32BitSignedAccelerated: u32 = 156,
        integerDotProductAccumulatingSaturating32BitMixedSignednessAccelerated: u32 = 160,
        integerDotProductAccumulatingSaturating64BitUnsignedAccelerated: u32 = 164,
        integerDotProductAccumulatingSaturating64BitSignedAccelerated: u32 = 168,
        integerDotProductAccumulatingSaturating64BitMixedSignednessAccelerated: u32 = 172,
        storageTexelBufferOffsetAlignmentBytes: u64 = 176,
        storageTexelBufferOffsetSingleTexelAlignment: u32 = 184,
        uniformTexelBufferOffsetAlignmentBytes: u64 = 192,
        uniformTexelBufferOffsetSingleTexelAlignment: u32 = 200,
        maxBufferSize: u64 = 208,
    }
    struct VkPhysicalDeviceToolProperties 1048 as 1000245000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        name: [c_char; VK_MAX_EXTENSION_NAME_SIZE as usize] = 16,
        version: [c_char; VK_MAX_EXTENSION_NAME_SIZE as usize] = 272,
        purposes: VkToolPurposeFlags = 528,
        description: [c_char; VK_MAX_DESCRIPTION_SIZE as usize] = 532,
        layer: [c_char; VK_MAX_EXTENSION_NAME_SIZE as usize] = 788,
    }
    struct VkSamplerCustomBorderColorCreateInfoEXT 40 as 1000287000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        customBorderColor: VkClearColorValue = 16,
        format: VkFormat = 32,
    }
    struct VkPhysicalDeviceCustomBorderColorPropertiesEXT 24 as 1000287001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxCustomBorderColorSamplers: u32 = 16,
    }
    struct VkPhysicalDeviceRobustness2PropertiesKHR 32 as 1000286001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        robustStorageBufferAccessSizeAlignment: u64 = 16,
        robustUniformBufferAccessSizeAlignment: u64 = 24,
    }
    struct VkBufferCopy2 40 as 1000337006 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcOffset: u64 = 16,
        dstOffset: u64 = 24,
        size: u64 = 32,
    }
    struct VkImageCopy2 88 as 1000337007 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcSubresource: VkImageSubresourceLayers = 16,
        srcOffset: VkOffset3D = 32,
        dstSubresource: VkImageSubresourceLayers = 44,
        dstOffset: VkOffset3D = 60,
        extent: VkExtent3D = 72,
    }
    struct VkImageBlit2 96 as 1000337008 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcSubresource: VkImageSubresourceLayers = 16,
        srcOffsets: [VkOffset3D; 2] = 32,
        dstSubresource: VkImageSubresourceLayers = 56,
        dstOffsets: [VkOffset3D; 2] = 72,
    }
    struct VkBufferImageCopy2 72 as 1000337009 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        bufferOffset: u64 = 16,
        bufferRowLength: u32 = 24,
        bufferImageHeight: u32 = 28,
        imageSubresource: VkImageSubresourceLayers = 32,
        imageOffset: VkOffset3D = 48,
        imageExtent: VkExtent3D = 60,
    }
    struct VkImageResolve2 88 as 1000337010 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcSubresource: VkImageSubresourceLayers = 16,
        srcOffset: VkOffset3D = 32,
        dstSubresource: VkImageSubresourceLayers = 44,
        dstOffset: VkOffset3D = 60,
        extent: VkExtent3D = 72,
    }
    struct VkCopyBufferInfo2 48 as 1000337000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcBuffer: VkBuffer = 16,
        dstBuffer: VkBuffer = 24,
        regionCount: u32 = 32,
        pRegions: *const VkBufferCopy2 = 40,
    }
    struct VkCopyImageInfo2 56 as 1000337001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcImage: VkImage = 16,
        srcImageLayout: VkImageLayout = 24,
        dstImage: VkImage = 32,
        dstImageLayout: VkImageLayout = 40,
        regionCount: u32 = 44,
        pRegions: *const VkImageCopy2 = 48,
    }
    struct VkBlitImageInfo2 64 as 1000337004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcImage: VkImage = 16,
        srcImageLayout: VkImageLayout = 24,
        dstImage: VkImage = 32,
        dstImageLayout: VkImageLayout = 40,
        regionCount: u32 = 44,
        pRegions: *const VkImageBlit2 = 48,
        filter: VkFilter = 56,
    }
    struct VkCopyBufferToImageInfo2 48 as 1000337002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcBuffer: VkBuffer = 16,
        dstImage: VkImage = 24,
        dstImageLayout: VkImageLayout = 32,
        regionCount: u32 = 36,
        pRegions: *const VkBufferImageCopy2 = 40,
    }
    struct VkCopyImageToBufferInfo2 56 as 1000337003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcImage: VkImage = 16,
        srcImageLayout: VkImageLayout = 24,
        dstBuffer: VkBuffer = 32,
        regionCount: u32 = 40,
        pRegions: *const VkBufferImageCopy2 = 48,
    }
    struct VkResolveImageInfo2 56 as 1000337005 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcImage: VkImage = 16,
        srcImageLayout: VkImageLayout = 24,
        dstImage: VkImage = 32,
        dstImageLayout: VkImageLayout = 40,
        regionCount: u32 = 44,
        pRegions: *const VkImageResolve2 = 48,
    }
    struct VkMemoryBarrier2 48 as 1000314000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcStageMask: VkPipelineStageFlags2 = 16,
        srcAccessMask: VkAccessFlags2 = 24,
        dstStageMask: VkPipelineStageFlags2 = 32,
        dstAccessMask: VkAccessFlags2 = 40,
    }
    struct VkImageMemoryBarrier2 96 as 1000314002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcStageMask: VkPipelineStageFlags2 = 16,
        srcAccessMask: VkAccessFlags2 = 24,
        dstStageMask: VkPipelineStageFlags2 = 32,
        dstAccessMask: VkAccessFlags2 = 40,
        oldLayout: VkImageLayout = 48,
        newLayout: VkImageLayout = 52,
        srcQueueFamilyIndex: u32 = 56,
        dstQueueFamilyIndex: u32 = 60,
        image: VkImage = 64,
        subresourceRange: VkImageSubresourceRange = 72,
    }
    struct VkBufferMemoryBarrier2 80 as 1000314001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        srcStageMask: VkPipelineStageFlags2 = 16,
        srcAccessMask: VkAccessFlags2 = 24,
        dstStageMask: VkPipelineStageFlags2 = 32,
        dstAccessMask: VkAccessFlags2 = 40,
        srcQueueFamilyIndex: u32 = 48,
        dstQueueFamilyIndex: u32 = 52,
        buffer: VkBuffer = 56,
        offset: u64 = 64,
        size: u64 = 72,
    }
    struct VkDependencyInfo 64 as 1000314003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        dependencyFlags: VkDependencyFlags = 16,
        memoryBarrierCount: u32 = 20,
        pMemoryBarriers: *const VkMemoryBarrier2 = 24,
        bufferMemoryBarrierCount: u32 = 32,
        pBufferMemoryBarriers: *const VkBufferMemoryBarrier2 = 40,
        imageMemoryBarrierCount: u32 = 48,
        pImageMemoryBarriers: *const VkImageMemoryBarrier2 = 56,
    }
    struct VkSemaphoreSubmitInfo 48 as 1000314005 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        semaphore: VkSemaphore = 16,
        value: u64 = 24,
        stageMask: VkPipelineStageFlags2 = 32,
        deviceIndex: u32 = 40,
    }
    struct VkCommandBufferSubmitInfo 32 as 1000314006 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        commandBuffer: VkCommandBuffer = 16,
        deviceMask: u32 = 24,
    }
    struct VkSubmitInfo2 64 as 1000314004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkSubmitFlags = 16,
        waitSemaphoreInfoCount: u32 = 20,
        pWaitSemaphoreInfos: *const VkSemaphoreSubmitInfo = 24,
        commandBufferInfoCount: u32 = 32,
        pCommandBufferInfos: *const VkCommandBufferSubmitInfo = 40,
        signalSemaphoreInfoCount: u32 = 48,
        pSignalSemaphoreInfos: *const VkSemaphoreSubmitInfo = 56,
    }
    struct VkQueueFamilyVideoPropertiesKHR 24 as 1000023012 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        videoCodecOperations: VkVideoCodecOperationFlagsKHR = 16,
    }
    struct VkQueueFamilyQueryResultStatusPropertiesKHR 24 as 1000023016 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        queryResultStatusSupport: u32 = 16,
    }
    struct VkVideoProfileListInfoKHR 32 as 1000023013 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        profileCount: u32 = 16,
        pProfiles: *const VkVideoProfileInfoKHR = 24,
    }
    struct VkPhysicalDeviceVideoFormatInfoKHR 24 as 1000023014 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        imageUsage: VkImageUsageFlags = 16,
    }
    struct VkVideoFormatPropertiesKHR 56 as 1000023015 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        format: VkFormat = 16,
        componentMapping: VkComponentMapping = 20,
        imageCreateFlags: VkImageCreateFlags = 36,
        imageType: VkImageType = 40,
        imageTiling: VkImageTiling = 44,
        imageUsageFlags: VkImageUsageFlags = 48,
    }
    struct VkVideoProfileInfoKHR 32 as 1000023000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        videoCodecOperation: VkVideoCodecOperationFlagBitsKHR = 16,
        chromaSubsampling: VkVideoChromaSubsamplingFlagsKHR = 20,
        lumaBitDepth: VkVideoComponentBitDepthFlagsKHR = 24,
        chromaBitDepth: VkVideoComponentBitDepthFlagsKHR = 28,
    }
    struct VkVideoCapabilitiesKHR 336 as 1000023001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        flags: VkVideoCapabilityFlagsKHR = 16,
        minBitstreamBufferOffsetAlignment: u64 = 24,
        minBitstreamBufferSizeAlignment: u64 = 32,
        pictureAccessGranularity: VkExtent2D = 40,
        minCodedExtent: VkExtent2D = 48,
        maxCodedExtent: VkExtent2D = 56,
        maxDpbSlots: u32 = 64,
        maxActiveReferencePictures: u32 = 68,
        stdHeaderVersion: VkExtensionProperties = 72,
    }
    struct VkVideoSessionMemoryRequirementsKHR 48 as 1000023003 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        memoryBindIndex: u32 = 16,
        memoryRequirements: VkMemoryRequirements = 24,
    }
    struct VkBindVideoSessionMemoryInfoKHR 48 as 1000023004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        memoryBindIndex: u32 = 16,
        memory: VkDeviceMemory = 24,
        memoryOffset: u64 = 32,
        memorySize: u64 = 40,
    }
    struct VkVideoPictureResourceInfoKHR 48 as 1000023002 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        codedOffset: VkOffset2D = 16,
        codedExtent: VkExtent2D = 24,
        baseArrayLayer: u32 = 32,
        imageViewBinding: VkImageView = 40,
    }
    struct VkVideoReferenceSlotInfoKHR 32 as 1000023011 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        slotIndex: i32 = 16,
        pPictureResource: *const VkVideoPictureResourceInfoKHR = 24,
    }
    struct VkVideoDecodeCapabilitiesKHR 24 as 1000024001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        flags: VkVideoDecodeCapabilityFlagsKHR = 16,
    }
    struct VkVideoDecodeInfoKHR 120 as 1000024000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkVideoDecodeFlagsKHR = 16,
        srcBuffer: VkBuffer = 24,
        srcBufferOffset: u64 = 32,
        srcBufferRange: u64 = 40,
        dstPictureResource: VkVideoPictureResourceInfoKHR = 48,
        pSetupReferenceSlot: *const VkVideoReferenceSlotInfoKHR = 96,
        referenceSlotCount: u32 = 104,
        pReferenceSlots: *const VkVideoReferenceSlotInfoKHR = 112,
    }
    struct StdVideoDecodeH264PictureInfo 20 {
        flags: StdVideoDecodeH264PictureInfoFlags = 0,
        seq_parameter_set_id: u8 = 4,
        pic_parameter_set_id: u8 = 5,
        reserved1: u8 = 6,
        reserved2: u8 = 7,
        frame_num: u16 = 8,
        idr_pic_id: u16 = 10,
        PicOrderCnt: [i32; STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_LIST_SIZE as usize] = 12,
    }
    struct StdVideoDecodeH264ReferenceInfo 16 {
        flags: StdVideoDecodeH264ReferenceInfoFlags = 0,
        FrameNum: u16 = 4,
        reserved: u16 = 6,
        PicOrderCnt: [i32; STD_VIDEO_DECODE_H264_FIELD_ORDER_COUNT_LIST_SIZE as usize] = 8,
    }
    struct VkVideoDecodeH264ProfileInfoKHR 24 as 1000040003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        stdProfileIdc: StdVideoH264ProfileIdc = 16,
        pictureLayout: VkVideoDecodeH264PictureLayoutFlagBitsKHR = 20,
    }
    struct VkVideoDecodeH264CapabilitiesKHR 32 as 1000040000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxLevelIdc: StdVideoH264LevelIdc = 16,
        fieldOffsetGranularity: VkOffset2D = 20,
    }
    struct StdVideoH264SequenceParameterSet 88 {
        flags: StdVideoH264SpsFlags = 0,
        profile_idc: StdVideoH264ProfileIdc = 4,
        level_idc: StdVideoH264LevelIdc = 8,
        chroma_format_idc: StdVideoH264ChromaFormatIdc = 12,
        seq_parameter_set_id: u8 = 16,
        bit_depth_luma_minus8: u8 = 17,
        bit_depth_chroma_minus8: u8 = 18,
        log2_max_frame_num_minus4: u8 = 19,
        pic_order_cnt_type: StdVideoH264PocType = 20,
        offset_for_non_ref_pic: i32 = 24,
        offset_for_top_to_bottom_field: i32 = 28,
        log2_max_pic_order_cnt_lsb_minus4: u8 = 32,
        num_ref_frames_in_pic_order_cnt_cycle: u8 = 33,
        max_num_ref_frames: u8 = 34,
        reserved1: u8 = 35,
        pic_width_in_mbs_minus1: u32 = 36,
        pic_height_in_map_units_minus1: u32 = 40,
        frame_crop_left_offset: u32 = 44,
        frame_crop_right_offset: u32 = 48,
        frame_crop_top_offset: u32 = 52,
        frame_crop_bottom_offset: u32 = 56,
        reserved2: u32 = 60,
        pOffsetForRefFrame: *const i32 = 64,
        pScalingLists: *const StdVideoH264ScalingLists = 72,
        pSequenceParameterSetVui: *const StdVideoH264SequenceParameterSetVui = 80,
    }
    struct StdVideoH264PictureParameterSet 24 {
        flags: StdVideoH264PpsFlags = 0,
        seq_parameter_set_id: u8 = 4,
        pic_parameter_set_id: u8 = 5,
        num_ref_idx_l0_default_active_minus1: u8 = 6,
        num_ref_idx_l1_default_active_minus1: u8 = 7,
        weighted_bipred_idc: StdVideoH264WeightedBipredIdc = 8,
        pic_init_qp_minus26: i8 = 12,
        pic_init_qs_minus26: i8 = 13,
        chroma_qp_index_offset: i8 = 14,
        second_chroma_qp_index_offset: i8 = 15,
        pScalingLists: *const StdVideoH264ScalingLists = 16,
    }
    struct VkVideoDecodeH264SessionParametersAddInfoKHR 48 as 1000040005 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        stdSPSCount: u32 = 16,
        pStdSPSs: *const StdVideoH264SequenceParameterSet = 24,
        stdPPSCount: u32 = 32,
        pStdPPSs: *const StdVideoH264PictureParameterSet = 40,
    }
    struct VkVideoDecodeH264SessionParametersCreateInfoKHR 32 as 1000040004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        maxStdSPSCount: u32 = 16,
        maxStdPPSCount: u32 = 20,
        pParametersAddInfo: *const VkVideoDecodeH264SessionParametersAddInfoKHR = 24,
    }
    struct VkVideoDecodeH264PictureInfoKHR 40 as 1000040001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        pStdPictureInfo: *const StdVideoDecodeH264PictureInfo = 16,
        sliceCount: u32 = 24,
        pSliceOffsets: *const u32 = 32,
    }
    struct VkVideoDecodeH264DpbSlotInfoKHR 24 as 1000040006 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        pStdReferenceInfo: *const StdVideoDecodeH264ReferenceInfo = 16,
    }
    struct StdVideoAV1SequenceHeader 40 {
        flags: StdVideoAV1SequenceHeaderFlags = 0,
        seq_profile: StdVideoAV1Profile = 4,
        frame_width_bits_minus_1: u8 = 8,
        frame_height_bits_minus_1: u8 = 9,
        max_frame_width_minus_1: u16 = 10,
        max_frame_height_minus_1: u16 = 12,
        delta_frame_id_length_minus_2: u8 = 14,
        additional_frame_id_length_minus_1: u8 = 15,
        order_hint_bits_minus_1: u8 = 16,
        seq_force_integer_mv: u8 = 17,
        seq_force_screen_content_tools: u8 = 18,
        reserved1: [u8; 5] = 19,
        pColorConfig: *const StdVideoAV1ColorConfig = 24,
        pTimingInfo: *const StdVideoAV1TimingInfo = 32,
    }
    struct StdVideoDecodeAV1PictureInfo 136 {
        flags: StdVideoDecodeAV1PictureInfoFlags = 0,
        frame_type: StdVideoAV1FrameType = 4,
        current_frame_id: u32 = 8,
        OrderHint: u8 = 12,
        primary_ref_frame: u8 = 13,
        refresh_frame_flags: u8 = 14,
        reserved1: u8 = 15,
        interpolation_filter: StdVideoAV1InterpolationFilter = 16,
        TxMode: StdVideoAV1TxMode = 20,
        delta_q_res: u8 = 24,
        delta_lf_res: u8 = 25,
        SkipModeFrame: [u8; STD_VIDEO_AV1_SKIP_MODE_FRAMES as usize] = 26,
        coded_denom: u8 = 28,
        reserved2: [u8; 3] = 29,
        OrderHints: [u8; STD_VIDEO_AV1_NUM_REF_FRAMES as usize] = 32,
        expectedFrameId: [u32; STD_VIDEO_AV1_NUM_REF_FRAMES as usize] = 40,
        pTileInfo: *const StdVideoAV1TileInfo = 72,
        pQuantization: *const StdVideoAV1Quantization = 80,
        pSegmentation: *const StdVideoAV1Segmentation = 88,
        pLoopFilter: *const StdVideoAV1LoopFilter = 96,
        pCDEF: *const StdVideoAV1CDEF = 104,
        pLoopRestoration: *const StdVideoAV1LoopRestoration = 112,
        pGlobalMotion: *const StdVideoAV1GlobalMotion = 120,
        pFilmGrain: *const StdVideoAV1FilmGrain = 128,
    }
    struct VkVideoDecodeAV1ProfileInfoKHR 24 as 1000512003 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        stdProfile: StdVideoAV1Profile = 16,
        filmGrainSupport: u32 = 20,
    }
    struct VkVideoDecodeAV1CapabilitiesKHR 24 as 1000512000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        maxLevel: StdVideoAV1Level = 16,
    }
    struct VkVideoDecodeAV1SessionParametersCreateInfoKHR 24 as 1000512004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        pStdSequenceHeader: *const StdVideoAV1SequenceHeader = 16,
    }
    struct VkVideoDecodeAV1PictureInfoKHR 80 as 1000512001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        pStdPictureInfo: *const StdVideoDecodeAV1PictureInfo = 16,
        referenceNameSlotIndices: [i32; VK_MAX_VIDEO_AV1_REFERENCES_PER_FRAME_KHR as usize] = 24,
        frameHeaderOffset: u32 = 52,
        tileCount: u32 = 56,
        pTileOffsets: *const u32 = 64,
        pTileSizes: *const u32 = 72,
    }
    struct VkVideoSessionCreateInfoKHR 64 as 1000023005 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        queueFamilyIndex: u32 = 16,
        flags: VkVideoSessionCreateFlagsKHR = 20,
        pVideoProfile: *const VkVideoProfileInfoKHR = 24,
        pictureFormat: VkFormat = 32,
        maxCodedExtent: VkExtent2D = 36,
        referencePictureFormat: VkFormat = 44,
        maxDpbSlots: u32 = 48,
        maxActiveReferencePictures: u32 = 52,
        pStdHeaderVersion: *const VkExtensionProperties = 56,
    }
    struct VkVideoSessionParametersCreateInfoKHR 40 as 1000023006 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkVideoSessionParametersCreateFlagsKHR = 16,
        videoSessionParametersTemplate: VkVideoSessionParametersKHR = 24,
        videoSession: VkVideoSessionKHR = 32,
    }
    struct VkVideoSessionParametersUpdateInfoKHR 24 as 1000023007 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        updateSequenceCount: u32 = 16,
    }
    struct VkVideoBeginCodingInfoKHR 56 as 1000023008 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkVideoBeginCodingFlagsKHR = 16,
        videoSession: VkVideoSessionKHR = 24,
        videoSessionParameters: VkVideoSessionParametersKHR = 32,
        referenceSlotCount: u32 = 40,
        pReferenceSlots: *const VkVideoReferenceSlotInfoKHR = 48,
    }
    struct VkVideoEndCodingInfoKHR 24 as 1000023009 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkVideoEndCodingFlagsKHR = 16,
    }
    struct VkVideoCodingControlInfoKHR 24 as 1000023010 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkVideoCodingControlFlagsKHR = 16,
    }
    struct VkPhysicalDeviceShaderIntegerDotProductProperties 136 as 1000280001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        integerDotProduct8BitUnsignedAccelerated: u32 = 16,
        integerDotProduct8BitSignedAccelerated: u32 = 20,
        integerDotProduct8BitMixedSignednessAccelerated: u32 = 24,
        integerDotProduct4x8BitPackedUnsignedAccelerated: u32 = 28,
        integerDotProduct4x8BitPackedSignedAccelerated: u32 = 32,
        integerDotProduct4x8BitPackedMixedSignednessAccelerated: u32 = 36,
        integerDotProduct16BitUnsignedAccelerated: u32 = 40,
        integerDotProduct16BitSignedAccelerated: u32 = 44,
        integerDotProduct16BitMixedSignednessAccelerated: u32 = 48,
        integerDotProduct32BitUnsignedAccelerated: u32 = 52,
        integerDotProduct32BitSignedAccelerated: u32 = 56,
        integerDotProduct32BitMixedSignednessAccelerated: u32 = 60,
        integerDotProduct64BitUnsignedAccelerated: u32 = 64,
        integerDotProduct64BitSignedAccelerated: u32 = 68,
        integerDotProduct64BitMixedSignednessAccelerated: u32 = 72,
        integerDotProductAccumulatingSaturating8BitUnsignedAccelerated: u32 = 76,
        integerDotProductAccumulatingSaturating8BitSignedAccelerated: u32 = 80,
        integerDotProductAccumulatingSaturating8BitMixedSignednessAccelerated: u32 = 84,
        integerDotProductAccumulatingSaturating4x8BitPackedUnsignedAccelerated: u32 = 88,
        integerDotProductAccumulatingSaturating4x8BitPackedSignedAccelerated: u32 = 92,
        integerDotProductAccumulatingSaturating4x8BitPackedMixedSignednessAccelerated: u32 = 96,
        integerDotProductAccumulatingSaturating16BitUnsignedAccelerated: u32 = 100,
        integerDotProductAccumulatingSaturating16BitSignedAccelerated: u32 = 104,
        integerDotProductAccumulatingSaturating16BitMixedSignednessAccelerated: u32 = 108,
        integerDotProductAccumulatingSaturating32BitUnsignedAccelerated: u32 = 112,
        integerDotProductAccumulatingSaturating32BitSignedAccelerated: u32 = 116,
        integerDotProductAccumulatingSaturating32BitMixedSignednessAccelerated: u32 = 120,
        integerDotProductAccumulatingSaturating64BitUnsignedAccelerated: u32 = 124,
        integerDotProductAccumulatingSaturating64BitSignedAccelerated: u32 = 128,
        integerDotProductAccumulatingSaturating64BitMixedSignednessAccelerated: u32 = 132,
    }
    struct VkPhysicalDeviceDrmPropertiesEXT 56 as 1000353000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        hasPrimary: u32 = 16,
        hasRender: u32 = 20,
        primaryMajor: i64 = 24,
        primaryMinor: i64 = 32,
        renderMajor: i64 = 40,
        renderMinor: i64 = 48,
    }
    struct VkFormatProperties3 40 as 1000360000 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        linearTilingFeatures: VkFormatFeatureFlags2 = 16,
        optimalTilingFeatures: VkFormatFeatureFlags2 = 24,
        bufferFeatures: VkFormatFeatureFlags2 = 32,
    }
    struct VkDrmFormatModifierPropertiesList2EXT 32 as 1000158006 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        drmFormatModifierCount: u32 = 16,
        pDrmFormatModifierProperties: *mut VkDrmFormatModifierProperties2EXT = 24,
    }
    struct VkDrmFormatModifierProperties2EXT 24 {
        drmFormatModifier: u64 = 0,
        drmFormatModifierPlaneCount: u32 = 8,
        drmFormatModifierTilingFeatures: VkFormatFeatureFlags2 = 16,
    }
    struct VkRenderingInfo 72 as 1000044000 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        flags: VkRenderingFlags = 16,
        renderArea: VkRect2D = 20,
        layerCount: u32 = 36,
        viewMask: u32 = 40,
        colorAttachmentCount: u32 = 44,
        pColorAttachments: *const VkRenderingAttachmentInfo = 48,
        pDepthAttachment: *const VkRenderingAttachmentInfo = 56,
        pStencilAttachment: *const VkRenderingAttachmentInfo = 64,
    }
    struct VkRenderingAttachmentInfo 72 as 1000044001 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        imageView: VkImageView = 16,
        imageLayout: VkImageLayout = 24,
        resolveMode: VkResolveModeFlagBits = 28,
        resolveImageView: VkImageView = 32,
        resolveImageLayout: VkImageLayout = 40,
        loadOp: VkAttachmentLoadOp = 44,
        storeOp: VkAttachmentStoreOp = 48,
        clearValue: VkClearValue = 52,
    }
    struct VkImageSubresource2 32 as 1000338003 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        imageSubresource: VkImageSubresource = 16,
    }
    struct VkSubresourceLayout2 56 as 1000338002 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        subresourceLayout: VkSubresourceLayout = 16,
    }
    struct VkDeviceImageSubresourceInfo 32 as 1000470004 {
        sType: VkStructureType = 0,
        pNext: *const c_void = 8,
        pCreateInfo: *const VkImageCreateInfo = 16,
        pSubresource: *const VkImageSubresource2 = 24,
    }
    struct VkCooperativeMatrixPropertiesKHR 56 as 1000506001 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        MSize: u32 = 16,
        NSize: u32 = 20,
        KSize: u32 = 24,
        AType: VkComponentTypeKHR = 28,
        BType: VkComponentTypeKHR = 32,
        CType: VkComponentTypeKHR = 36,
        ResultType: VkComponentTypeKHR = 40,
        saturatingAccumulation: u32 = 44,
        scope: VkScopeKHR = 48,
    }
    struct VkPhysicalDeviceCooperativeMatrixPropertiesKHR 24 as 1000506002 {
        sType: VkStructureType = 0,
        pNext: *mut c_void = 8,
        cooperativeMatrixSupportedStages: VkShaderStageFlags = 16,
    }
    struct StdVideoH264HrdParameters 308 {
        cpb_cnt_minus1: u8 = 0,
        bit_rate_scale: u8 = 1,
        cpb_size_scale: u8 = 2,
        reserved1: u8 = 3,
        bit_rate_value_minus1: [u32; STD_VIDEO_H264_CPB_CNT_LIST_SIZE as usize] = 4,
        cpb_size_value_minus1: [u32; STD_VIDEO_H264_CPB_CNT_LIST_SIZE as usize] = 132,
        cbr_flag: [u8; STD_VIDEO_H264_CPB_CNT_LIST_SIZE as usize] = 260,
        initial_cpb_removal_delay_length_minus1: u32 = 292,
        cpb_removal_delay_length_minus1: u32 = 296,
        dpb_output_delay_length_minus1: u32 = 300,
        time_offset_length: u32 = 304,
    }
    struct StdVideoH264SequenceParameterSetVui 40 {
        flags: StdVideoH264SpsVuiFlags = 0,
        aspect_ratio_idc: StdVideoH264AspectRatioIdc = 4,
        sar_width: u16 = 8,
        sar_height: u16 = 10,
        video_format: u8 = 12,
        colour_primaries: u8 = 13,
        transfer_characteristics: u8 = 14,
        matrix_coefficients: u8 = 15,
        num_units_in_tick: u32 = 16,
        time_scale: u32 = 20,
        max_num_reorder_frames: u8 = 24,
        max_dec_frame_buffering: u8 = 25,
        chroma_sample_loc_type_top_field: u8 = 26,
        chroma_sample_loc_type_bottom_field: u8 = 27,
        reserved1: u32 = 28,
        pHrdParameters: *const StdVideoH264HrdParameters = 32,
    }
    struct StdVideoH264ScalingLists 484 {
        scaling_list_present_mask: u16 = 0,
        use_default_scaling_matrix_mask: u16 = 2,
        ScalingList4x4: [[u8; STD_VIDEO_H264_SCALING_LIST_4X4_NUM_ELEMENTS as usize]; STD_VIDEO_H264_SCALING_LIST_4X4_NUM_LISTS as usize] = 4,
        ScalingList8x8: [[u8; STD_VIDEO_H264_SCALING_LIST_8X8_NUM_ELEMENTS as usize]; STD_VIDEO_H264_SCALING_LIST_8X8_NUM_LISTS as usize] = 100,
    }
    struct StdVideoAV1ColorConfig 24 {
        flags: StdVideoAV1ColorConfigFlags = 0,
        BitDepth: u8 = 4,
        subsampling_x: u8 = 5,
        subsampling_y: u8 = 6,
        reserved1: u8 = 7,
        color_primaries: StdVideoAV1ColorPrimaries = 8,
        transfer_characteristics: StdVideoAV1TransferCharacteristics = 12,
        matrix_coefficients: StdVideoAV1MatrixCoefficients = 16,
        chroma_sample_position: StdVideoAV1ChromaSamplePosition = 20,
    }
    struct StdVideoAV1TimingInfo 16 {
        flags: StdVideoAV1TimingInfoFlags = 0,
        num_units_in_display_tick: u32 = 4,
        time_scale: u32 = 8,
        num_ticks_per_picture_minus_1: u32 = 12,
    }
    struct StdVideoAV1LoopFilter 24 {
        flags: StdVideoAV1LoopFilterFlags = 0,
        loop_filter_level: [u8; STD_VIDEO_AV1_MAX_LOOP_FILTER_STRENGTHS as usize] = 4,
        loop_filter_sharpness: u8 = 8,
        update_ref_delta: u8 = 9,
        loop_filter_ref_deltas: [i8; STD_VIDEO_AV1_TOTAL_REFS_PER_FRAME as usize] = 10,
        update_mode_delta: u8 = 18,
        loop_filter_mode_deltas: [i8; STD_VIDEO_AV1_LOOP_FILTER_ADJUSTMENTS as usize] = 19,
    }
    struct StdVideoAV1Quantization 16 {
        flags: StdVideoAV1QuantizationFlags = 0,
        base_q_idx: u8 = 4,
        DeltaQYDc: i8 = 5,
        DeltaQUDc: i8 = 6,
        DeltaQUAc: i8 = 7,
        DeltaQVDc: i8 = 8,
        DeltaQVAc: i8 = 9,
        qm_y: u8 = 10,
        qm_u: u8 = 11,
        qm_v: u8 = 12,
    }
    struct StdVideoAV1Segmentation 136 {
        FeatureEnabled: [u8; STD_VIDEO_AV1_MAX_SEGMENTS as usize] = 0,
        FeatureData: [[i16; STD_VIDEO_AV1_SEG_LVL_MAX as usize]; STD_VIDEO_AV1_MAX_SEGMENTS as usize] = 8,
    }
    struct StdVideoAV1TileInfo 48 {
        flags: StdVideoAV1TileInfoFlags = 0,
        TileCols: u8 = 4,
        TileRows: u8 = 5,
        context_update_tile_id: u16 = 6,
        tile_size_bytes_minus_1: u8 = 8,
        reserved1: [u8; 7] = 9,
        pMiColStarts: *const u16 = 16,
        pMiRowStarts: *const u16 = 24,
        pWidthInSbsMinus1: *const u16 = 32,
        pHeightInSbsMinus1: *const u16 = 40,
    }
    struct StdVideoAV1CDEF 34 {
        cdef_damping_minus_3: u8 = 0,
        cdef_bits: u8 = 1,
        cdef_y_pri_strength: [u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize] = 2,
        cdef_y_sec_strength: [u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize] = 10,
        cdef_uv_pri_strength: [u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize] = 18,
        cdef_uv_sec_strength: [u8; STD_VIDEO_AV1_MAX_CDEF_FILTER_STRENGTHS as usize] = 26,
    }
    struct StdVideoAV1LoopRestoration 20 {
        FrameRestorationType: [StdVideoAV1FrameRestorationType; STD_VIDEO_AV1_MAX_NUM_PLANES as usize] = 0,
        LoopRestorationSize: [u16; STD_VIDEO_AV1_MAX_NUM_PLANES as usize] = 12,
    }
    struct StdVideoAV1GlobalMotion 200 {
        GmType: [u8; STD_VIDEO_AV1_NUM_REF_FRAMES as usize] = 0,
        gm_params: [[i32; STD_VIDEO_AV1_GLOBAL_MOTION_PARAMS as usize]; STD_VIDEO_AV1_NUM_REF_FRAMES as usize] = 8,
    }
    struct StdVideoAV1FilmGrain 164 {
        flags: StdVideoAV1FilmGrainFlags = 0,
        grain_scaling_minus_8: u8 = 4,
        ar_coeff_lag: u8 = 5,
        ar_coeff_shift_minus_6: u8 = 6,
        grain_scale_shift: u8 = 7,
        grain_seed: u16 = 8,
        film_grain_params_ref_idx: u8 = 10,
        num_y_points: u8 = 11,
        point_y_value: [u8; STD_VIDEO_AV1_MAX_NUM_Y_POINTS as usize] = 12,
        point_y_scaling: [u8; STD_VIDEO_AV1_MAX_NUM_Y_POINTS as usize] = 26,
        num_cb_points: u8 = 40,
        point_cb_value: [u8; STD_VIDEO_AV1_MAX_NUM_CB_POINTS as usize] = 41,
        point_cb_scaling: [u8; STD_VIDEO_AV1_MAX_NUM_CB_POINTS as usize] = 51,
        num_cr_points: u8 = 61,
        point_cr_value: [u8; STD_VIDEO_AV1_MAX_NUM_CR_POINTS as usize] = 62,
        point_cr_scaling: [u8; STD_VIDEO_AV1_MAX_NUM_CR_POINTS as usize] = 72,
        ar_coeffs_y_plus_128: [i8; STD_VIDEO_AV1_MAX_NUM_POS_LUMA as usize] = 82,
        ar_coeffs_cb_plus_128: [i8; STD_VIDEO_AV1_MAX_NUM_POS_CHROMA as usize] = 106,
        ar_coeffs_cr_plus_128: [i8; STD_VIDEO_AV1_MAX_NUM_POS_CHROMA as usize] = 131,
        cb_mult: u8 = 156,
        cb_luma_mult: u8 = 157,
        cb_offset: u16 = 158,
        cr_mult: u8 = 160,
        cr_luma_mult: u8 = 161,
        cr_offset: u16 = 162,
    }
}

flags! {
    StdVideoH264SpsVuiFlags 4 {
        aspect_ratio_info_present_flag with_aspect_ratio_info_present_flag 0,
        overscan_info_present_flag with_overscan_info_present_flag 1,
        overscan_appropriate_flag with_overscan_appropriate_flag 2,
        video_signal_type_present_flag with_video_signal_type_present_flag 3,
        video_full_range_flag with_video_full_range_flag 4,
        color_description_present_flag with_color_description_present_flag 5,
        chroma_loc_info_present_flag with_chroma_loc_info_present_flag 6,
        timing_info_present_flag with_timing_info_present_flag 7,
        fixed_frame_rate_flag with_fixed_frame_rate_flag 8,
        bitstream_restriction_flag with_bitstream_restriction_flag 9,
        nal_hrd_parameters_present_flag with_nal_hrd_parameters_present_flag 10,
        vcl_hrd_parameters_present_flag with_vcl_hrd_parameters_present_flag 11,
    }
    StdVideoH264SpsFlags 4 {
        constraint_set0_flag with_constraint_set0_flag 0,
        constraint_set1_flag with_constraint_set1_flag 1,
        constraint_set2_flag with_constraint_set2_flag 2,
        constraint_set3_flag with_constraint_set3_flag 3,
        constraint_set4_flag with_constraint_set4_flag 4,
        constraint_set5_flag with_constraint_set5_flag 5,
        direct_8x8_inference_flag with_direct_8x8_inference_flag 6,
        mb_adaptive_frame_field_flag with_mb_adaptive_frame_field_flag 7,
        frame_mbs_only_flag with_frame_mbs_only_flag 8,
        delta_pic_order_always_zero_flag with_delta_pic_order_always_zero_flag 9,
        separate_colour_plane_flag with_separate_colour_plane_flag 10,
        gaps_in_frame_num_value_allowed_flag with_gaps_in_frame_num_value_allowed_flag 11,
        qpprime_y_zero_transform_bypass_flag with_qpprime_y_zero_transform_bypass_flag 12,
        frame_cropping_flag with_frame_cropping_flag 13,
        seq_scaling_matrix_present_flag with_seq_scaling_matrix_present_flag 14,
        vui_parameters_present_flag with_vui_parameters_present_flag 15,
    }
    StdVideoH264PpsFlags 4 {
        transform_8x8_mode_flag with_transform_8x8_mode_flag 0,
        redundant_pic_cnt_present_flag with_redundant_pic_cnt_present_flag 1,
        constrained_intra_pred_flag with_constrained_intra_pred_flag 2,
        deblocking_filter_control_present_flag with_deblocking_filter_control_present_flag 3,
        weighted_pred_flag with_weighted_pred_flag 4,
        bottom_field_pic_order_in_frame_present_flag with_bottom_field_pic_order_in_frame_present_flag 5,
        entropy_coding_mode_flag with_entropy_coding_mode_flag 6,
        pic_scaling_matrix_present_flag with_pic_scaling_matrix_present_flag 7,
    }
    StdVideoDecodeH264PictureInfoFlags 4 {
        field_pic_flag with_field_pic_flag 0,
        is_intra with_is_intra 1,
        IdrPicFlag with_IdrPicFlag 2,
        bottom_field_flag with_bottom_field_flag 3,
        is_reference with_is_reference 4,
        complementary_field_pair with_complementary_field_pair 5,
    }
    StdVideoDecodeH264ReferenceInfoFlags 4 {
        top_field_flag with_top_field_flag 0,
        bottom_field_flag with_bottom_field_flag 1,
        used_for_long_term_reference with_used_for_long_term_reference 2,
        is_non_existing with_is_non_existing 3,
    }
    StdVideoAV1ColorConfigFlags 4 {
        mono_chrome with_mono_chrome 0,
        color_range with_color_range 1,
        separate_uv_delta_q with_separate_uv_delta_q 2,
        color_description_present_flag with_color_description_present_flag 3,
        reserved with_reserved 4 28,
    }
    StdVideoAV1TimingInfoFlags 4 {
        equal_picture_interval with_equal_picture_interval 0,
        reserved with_reserved 1 31,
    }
    StdVideoAV1SequenceHeaderFlags 4 {
        still_picture with_still_picture 0,
        reduced_still_picture_header with_reduced_still_picture_header 1,
        use_128x128_superblock with_use_128x128_superblock 2,
        enable_filter_intra with_enable_filter_intra 3,
        enable_intra_edge_filter with_enable_intra_edge_filter 4,
        enable_interintra_compound with_enable_interintra_compound 5,
        enable_masked_compound with_enable_masked_compound 6,
        enable_warped_motion with_enable_warped_motion 7,
        enable_dual_filter with_enable_dual_filter 8,
        enable_order_hint with_enable_order_hint 9,
        enable_jnt_comp with_enable_jnt_comp 10,
        enable_ref_frame_mvs with_enable_ref_frame_mvs 11,
        frame_id_numbers_present_flag with_frame_id_numbers_present_flag 12,
        enable_superres with_enable_superres 13,
        enable_cdef with_enable_cdef 14,
        enable_restoration with_enable_restoration 15,
        film_grain_params_present with_film_grain_params_present 16,
        timing_info_present_flag with_timing_info_present_flag 17,
        initial_display_delay_present_flag with_initial_display_delay_present_flag 18,
        reserved with_reserved 19 13,
    }
    StdVideoAV1LoopFilterFlags 4 {
        loop_filter_delta_enabled with_loop_filter_delta_enabled 0,
        loop_filter_delta_update with_loop_filter_delta_update 1,
        reserved with_reserved 2 30,
    }
    StdVideoAV1QuantizationFlags 4 {
        using_qmatrix with_using_qmatrix 0,
        diff_uv_delta with_diff_uv_delta 1,
        reserved with_reserved 2 30,
    }
    StdVideoAV1TileInfoFlags 4 {
        uniform_tile_spacing_flag with_uniform_tile_spacing_flag 0,
        reserved with_reserved 1 31,
    }
    StdVideoAV1FilmGrainFlags 4 {
        chroma_scaling_from_luma with_chroma_scaling_from_luma 0,
        overlap_flag with_overlap_flag 1,
        clip_to_restricted_range with_clip_to_restricted_range 2,
        update_grain with_update_grain 3,
        reserved with_reserved 4 28,
    }
    StdVideoDecodeAV1PictureInfoFlags 4 {
        error_resilient_mode with_error_resilient_mode 0,
        disable_cdf_update with_disable_cdf_update 1,
        use_superres with_use_superres 2,
        render_and_frame_size_different with_render_and_frame_size_different 3,
        allow_screen_content_tools with_allow_screen_content_tools 4,
        is_filter_switchable with_is_filter_switchable 5,
        force_integer_mv with_force_integer_mv 6,
        frame_size_override_flag with_frame_size_override_flag 7,
        buffer_removal_time_present_flag with_buffer_removal_time_present_flag 8,
        allow_intrabc with_allow_intrabc 9,
        frame_refs_short_signaling with_frame_refs_short_signaling 10,
        allow_high_precision_mv with_allow_high_precision_mv 11,
        is_motion_mode_switchable with_is_motion_mode_switchable 12,
        use_ref_frame_mvs with_use_ref_frame_mvs 13,
        disable_frame_end_update_cdf with_disable_frame_end_update_cdf 14,
        allow_warped_motion with_allow_warped_motion 15,
        reduced_tx_set with_reduced_tx_set 16,
        reference_select with_reference_select 17,
        skip_mode_present with_skip_mode_present 18,
        delta_q_present with_delta_q_present 19,
        delta_lf_present with_delta_lf_present 20,
        delta_lf_multi with_delta_lf_multi 21,
        segmentation_enabled with_segmentation_enabled 22,
        segmentation_update_map with_segmentation_update_map 23,
        segmentation_temporal_update with_segmentation_temporal_update 24,
        segmentation_update_data with_segmentation_update_data 25,
        UsesLr with_UsesLr 26,
        usesChromaLr with_usesChromaLr 27,
        apply_grain with_apply_grain 28,
        reserved with_reserved 29 3,
    }
}

pub const VK_IMAGE_LAYOUT_UNDEFINED: VkImageLayout = 0;
pub const VK_IMAGE_LAYOUT_GENERAL: VkImageLayout = 1;
pub const VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL: VkImageLayout = 4;
pub const VK_ATTACHMENT_LOAD_OP_LOAD: VkAttachmentLoadOp = 0;
pub const VK_ATTACHMENT_LOAD_OP_CLEAR: VkAttachmentLoadOp = 1;
pub const VK_ATTACHMENT_LOAD_OP_DONT_CARE: VkAttachmentLoadOp = 2;
pub const VK_ATTACHMENT_STORE_OP_STORE: VkAttachmentStoreOp = 0;
pub const VK_IMAGE_TYPE_1D: VkImageType = 0;
pub const VK_IMAGE_TYPE_2D: VkImageType = 1;
pub const VK_IMAGE_TYPE_3D: VkImageType = 2;
pub const VK_IMAGE_TILING_OPTIMAL: VkImageTiling = 0;
pub const VK_IMAGE_TILING_LINEAR: VkImageTiling = 1;
pub const VK_IMAGE_VIEW_TYPE_2D: VkImageViewType = 1;
pub const VK_IMAGE_VIEW_TYPE_3D: VkImageViewType = 2;
pub const VK_IMAGE_VIEW_TYPE_CUBE: VkImageViewType = 3;
pub const VK_IMAGE_VIEW_TYPE_1D_ARRAY: VkImageViewType = 4;
pub const VK_IMAGE_VIEW_TYPE_2D_ARRAY: VkImageViewType = 5;
pub const VK_IMAGE_VIEW_TYPE_CUBE_ARRAY: VkImageViewType = 6;
pub const VK_COMMAND_BUFFER_LEVEL_PRIMARY: VkCommandBufferLevel = 0;
pub const VK_COMMAND_BUFFER_LEVEL_SECONDARY: VkCommandBufferLevel = 1;
pub const VK_COMPONENT_SWIZZLE_IDENTITY: VkComponentSwizzle = 0;
pub const VK_COMPONENT_SWIZZLE_ZERO: VkComponentSwizzle = 1;
pub const VK_COMPONENT_SWIZZLE_ONE: VkComponentSwizzle = 2;
pub const VK_COMPONENT_SWIZZLE_R: VkComponentSwizzle = 3;
pub const VK_COMPONENT_SWIZZLE_G: VkComponentSwizzle = 4;
pub const VK_COMPONENT_SWIZZLE_B: VkComponentSwizzle = 5;
pub const VK_COMPONENT_SWIZZLE_A: VkComponentSwizzle = 6;
pub const VK_DESCRIPTOR_TYPE_SAMPLER: VkDescriptorType = 0;
pub const VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER: VkDescriptorType = 1;
pub const VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE: VkDescriptorType = 2;
pub const VK_DESCRIPTOR_TYPE_STORAGE_IMAGE: VkDescriptorType = 3;
pub const VK_DESCRIPTOR_TYPE_UNIFORM_TEXEL_BUFFER: VkDescriptorType = 4;
pub const VK_DESCRIPTOR_TYPE_STORAGE_TEXEL_BUFFER: VkDescriptorType = 5;
pub const VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER: VkDescriptorType = 6;
pub const VK_DESCRIPTOR_TYPE_STORAGE_BUFFER: VkDescriptorType = 7;
pub const VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC: VkDescriptorType = 8;
pub const VK_DESCRIPTOR_TYPE_STORAGE_BUFFER_DYNAMIC: VkDescriptorType = 9;
pub const VK_DESCRIPTOR_TYPE_INPUT_ATTACHMENT: VkDescriptorType = 10;
pub const VK_QUERY_TYPE_OCCLUSION: VkQueryType = 0;
pub const VK_QUERY_TYPE_TIMESTAMP: VkQueryType = 2;
pub const VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK: VkBorderColor = 0;
pub const VK_BORDER_COLOR_FLOAT_OPAQUE_BLACK: VkBorderColor = 2;
pub const VK_BORDER_COLOR_INT_OPAQUE_BLACK: VkBorderColor = 3;
pub const VK_BORDER_COLOR_FLOAT_OPAQUE_WHITE: VkBorderColor = 4;
pub const VK_BORDER_COLOR_INT_OPAQUE_WHITE: VkBorderColor = 5;
pub const VK_PIPELINE_BIND_POINT_COMPUTE: VkPipelineBindPoint = 1;
pub const VK_PIPELINE_CACHE_HEADER_VERSION_ONE: VkPipelineCacheHeaderVersion = 1;
pub const VK_PRIMITIVE_TOPOLOGY_POINT_LIST: VkPrimitiveTopology = 0;
pub const VK_PRIMITIVE_TOPOLOGY_LINE_LIST: VkPrimitiveTopology = 1;
pub const VK_PRIMITIVE_TOPOLOGY_LINE_STRIP: VkPrimitiveTopology = 2;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST: VkPrimitiveTopology = 3;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP: VkPrimitiveTopology = 4;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_FAN: VkPrimitiveTopology = 5;
pub const VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY: VkPrimitiveTopology = 6;
pub const VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY: VkPrimitiveTopology = 7;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST_WITH_ADJACENCY: VkPrimitiveTopology = 8;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP_WITH_ADJACENCY: VkPrimitiveTopology = 9;
pub const VK_PRIMITIVE_TOPOLOGY_PATCH_LIST: VkPrimitiveTopology = 10;
pub const VK_SHARING_MODE_EXCLUSIVE: VkSharingMode = 0;
pub const VK_INDEX_TYPE_UINT16: VkIndexType = 0;
pub const VK_INDEX_TYPE_UINT32: VkIndexType = 1;
pub const VK_FILTER_NEAREST: VkFilter = 0;
pub const VK_FILTER_LINEAR: VkFilter = 1;
pub const VK_SAMPLER_MIPMAP_MODE_LINEAR: VkSamplerMipmapMode = 1;
pub const VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT: VkSamplerAddressMode = 1;
pub const VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE: VkSamplerAddressMode = 2;
pub const VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER: VkSamplerAddressMode = 3;
pub const VK_COMPARE_OP_NEVER: VkCompareOp = 0;
pub const VK_COMPARE_OP_LESS: VkCompareOp = 1;
pub const VK_COMPARE_OP_EQUAL: VkCompareOp = 2;
pub const VK_COMPARE_OP_LESS_OR_EQUAL: VkCompareOp = 3;
pub const VK_COMPARE_OP_GREATER: VkCompareOp = 4;
pub const VK_COMPARE_OP_NOT_EQUAL: VkCompareOp = 5;
pub const VK_COMPARE_OP_GREATER_OR_EQUAL: VkCompareOp = 6;
pub const VK_COMPARE_OP_ALWAYS: VkCompareOp = 7;
pub const VK_POLYGON_MODE_FILL: VkPolygonMode = 0;
pub const VK_POLYGON_MODE_LINE: VkPolygonMode = 1;
pub const VK_POLYGON_MODE_POINT: VkPolygonMode = 2;
pub const VK_FRONT_FACE_COUNTER_CLOCKWISE: VkFrontFace = 0;
pub const VK_FRONT_FACE_CLOCKWISE: VkFrontFace = 1;
pub const VK_BLEND_FACTOR_ZERO: VkBlendFactor = 0;
pub const VK_BLEND_FACTOR_ONE: VkBlendFactor = 1;
pub const VK_BLEND_FACTOR_SRC_COLOR: VkBlendFactor = 2;
pub const VK_BLEND_FACTOR_ONE_MINUS_SRC_COLOR: VkBlendFactor = 3;
pub const VK_BLEND_FACTOR_DST_COLOR: VkBlendFactor = 4;
pub const VK_BLEND_FACTOR_ONE_MINUS_DST_COLOR: VkBlendFactor = 5;
pub const VK_BLEND_FACTOR_SRC_ALPHA: VkBlendFactor = 6;
pub const VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA: VkBlendFactor = 7;
pub const VK_BLEND_FACTOR_DST_ALPHA: VkBlendFactor = 8;
pub const VK_BLEND_FACTOR_ONE_MINUS_DST_ALPHA: VkBlendFactor = 9;
pub const VK_BLEND_FACTOR_CONSTANT_COLOR: VkBlendFactor = 10;
pub const VK_BLEND_FACTOR_ONE_MINUS_CONSTANT_COLOR: VkBlendFactor = 11;
pub const VK_BLEND_FACTOR_CONSTANT_ALPHA: VkBlendFactor = 12;
pub const VK_BLEND_FACTOR_ONE_MINUS_CONSTANT_ALPHA: VkBlendFactor = 13;
pub const VK_BLEND_FACTOR_SRC_ALPHA_SATURATE: VkBlendFactor = 14;
pub const VK_BLEND_FACTOR_SRC1_COLOR: VkBlendFactor = 15;
pub const VK_BLEND_FACTOR_ONE_MINUS_SRC1_COLOR: VkBlendFactor = 16;
pub const VK_BLEND_FACTOR_SRC1_ALPHA: VkBlendFactor = 17;
pub const VK_BLEND_FACTOR_ONE_MINUS_SRC1_ALPHA: VkBlendFactor = 18;
pub const VK_BLEND_OP_ADD: VkBlendOp = 0;
pub const VK_BLEND_OP_SUBTRACT: VkBlendOp = 1;
pub const VK_BLEND_OP_REVERSE_SUBTRACT: VkBlendOp = 2;
pub const VK_BLEND_OP_MIN: VkBlendOp = 3;
pub const VK_BLEND_OP_MAX: VkBlendOp = 4;
pub const VK_STENCIL_OP_KEEP: VkStencilOp = 0;
pub const VK_STENCIL_OP_ZERO: VkStencilOp = 1;
pub const VK_STENCIL_OP_REPLACE: VkStencilOp = 2;
pub const VK_STENCIL_OP_INCREMENT_AND_CLAMP: VkStencilOp = 3;
pub const VK_STENCIL_OP_DECREMENT_AND_CLAMP: VkStencilOp = 4;
pub const VK_STENCIL_OP_INVERT: VkStencilOp = 5;
pub const VK_STENCIL_OP_INCREMENT_AND_WRAP: VkStencilOp = 6;
pub const VK_STENCIL_OP_DECREMENT_AND_WRAP: VkStencilOp = 7;
pub const VK_LOGIC_OP_CLEAR: VkLogicOp = 0;
pub const VK_LOGIC_OP_AND: VkLogicOp = 1;
pub const VK_LOGIC_OP_AND_REVERSE: VkLogicOp = 2;
pub const VK_LOGIC_OP_COPY: VkLogicOp = 3;
pub const VK_LOGIC_OP_AND_INVERTED: VkLogicOp = 4;
pub const VK_LOGIC_OP_NO_OP: VkLogicOp = 5;
pub const VK_LOGIC_OP_XOR: VkLogicOp = 6;
pub const VK_LOGIC_OP_OR: VkLogicOp = 7;
pub const VK_LOGIC_OP_NOR: VkLogicOp = 8;
pub const VK_LOGIC_OP_EQUIVALENT: VkLogicOp = 9;
pub const VK_LOGIC_OP_INVERT: VkLogicOp = 10;
pub const VK_LOGIC_OP_OR_REVERSE: VkLogicOp = 11;
pub const VK_LOGIC_OP_COPY_INVERTED: VkLogicOp = 12;
pub const VK_LOGIC_OP_OR_INVERTED: VkLogicOp = 13;
pub const VK_LOGIC_OP_NAND: VkLogicOp = 14;
pub const VK_LOGIC_OP_SET: VkLogicOp = 15;
pub const VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU: VkPhysicalDeviceType = 2;
pub const VK_VERTEX_INPUT_RATE_INSTANCE: VkVertexInputRate = 1;
pub const VK_FORMAT_R4G4B4A4_UNORM_PACK16: VkFormat = 2;
pub const VK_FORMAT_B4G4R4A4_UNORM_PACK16: VkFormat = 3;
pub const VK_FORMAT_R5G6B5_UNORM_PACK16: VkFormat = 4;
pub const VK_FORMAT_B5G6R5_UNORM_PACK16: VkFormat = 5;
pub const VK_FORMAT_A1R5G5B5_UNORM_PACK16: VkFormat = 8;
pub const VK_FORMAT_R8_UNORM: VkFormat = 9;
pub const VK_FORMAT_R8_SNORM: VkFormat = 10;
pub const VK_FORMAT_R8_UINT: VkFormat = 13;
pub const VK_FORMAT_R8_SINT: VkFormat = 14;
pub const VK_FORMAT_R8_SRGB: VkFormat = 15;
pub const VK_FORMAT_R8G8_UNORM: VkFormat = 16;
pub const VK_FORMAT_R8G8_SNORM: VkFormat = 17;
pub const VK_FORMAT_R8G8_UINT: VkFormat = 20;
pub const VK_FORMAT_R8G8_SINT: VkFormat = 21;
pub const VK_FORMAT_R8G8B8A8_UNORM: VkFormat = 37;
pub const VK_FORMAT_R8G8B8A8_SNORM: VkFormat = 38;
pub const VK_FORMAT_R8G8B8A8_UINT: VkFormat = 41;
pub const VK_FORMAT_R8G8B8A8_SINT: VkFormat = 42;
pub const VK_FORMAT_R8G8B8A8_SRGB: VkFormat = 43;
pub const VK_FORMAT_B8G8R8A8_UNORM: VkFormat = 44;
pub const VK_FORMAT_B8G8R8A8_SRGB: VkFormat = 50;
pub const VK_FORMAT_A8B8G8R8_UNORM_PACK32: VkFormat = 51;
pub const VK_FORMAT_A8B8G8R8_SNORM_PACK32: VkFormat = 52;
pub const VK_FORMAT_A8B8G8R8_UINT_PACK32: VkFormat = 55;
pub const VK_FORMAT_A8B8G8R8_SINT_PACK32: VkFormat = 56;
pub const VK_FORMAT_A8B8G8R8_SRGB_PACK32: VkFormat = 57;
pub const VK_FORMAT_A2R10G10B10_UNORM_PACK32: VkFormat = 58;
pub const VK_FORMAT_A2B10G10R10_UNORM_PACK32: VkFormat = 64;
pub const VK_FORMAT_A2B10G10R10_UINT_PACK32: VkFormat = 68;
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
pub const VK_FORMAT_R32_UINT: VkFormat = 98;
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
pub const VK_FORMAT_R32G32B32A32_SFLOAT: VkFormat = 109;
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
pub const VK_STRUCTURE_TYPE_APPLICATION_INFO: VkStructureType = 0;
pub const VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO: VkStructureType = 1;
pub const VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO: VkStructureType = 2;
pub const VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO: VkStructureType = 3;
pub const VK_STRUCTURE_TYPE_SUBMIT_INFO: VkStructureType = 4;
pub const VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO: VkStructureType = 5;
pub const VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE: VkStructureType = 6;
pub const VK_STRUCTURE_TYPE_FENCE_CREATE_INFO: VkStructureType = 8;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO: VkStructureType = 9;
pub const VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO: VkStructureType = 12;
pub const VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO: VkStructureType = 14;
pub const VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO: VkStructureType = 15;
pub const VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO: VkStructureType = 16;
pub const VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO: VkStructureType = 18;
pub const VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO: VkStructureType = 29;
pub const VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO: VkStructureType = 30;
pub const VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO: VkStructureType = 31;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO: VkStructureType = 32;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO: VkStructureType = 33;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO: VkStructureType = 34;
pub const VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET: VkStructureType = 35;
pub const VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO: VkStructureType = 39;
pub const VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO: VkStructureType = 40;
pub const VK_STRUCTURE_TYPE_COMMAND_BUFFER_INHERITANCE_INFO: VkStructureType = 41;
pub const VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO: VkStructureType = 42;
pub const VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER: VkStructureType = 45;
pub const VK_STRUCTURE_TYPE_MEMORY_BARRIER: VkStructureType = 46;
pub const VK_SUCCESS: VkResult = 0;
pub const VK_NOT_READY: VkResult = 1;
pub const VK_TIMEOUT: VkResult = 2;
pub const VK_EVENT_SET: VkResult = 3;
pub const VK_EVENT_RESET: VkResult = 4;
pub const VK_INCOMPLETE: VkResult = 5;
pub const VK_ERROR_OUT_OF_DEVICE_MEMORY: VkResult = -2;
pub const VK_ERROR_INITIALIZATION_FAILED: VkResult = -3;
pub const VK_ERROR_DEVICE_LOST: VkResult = -4;
pub const VK_ERROR_MEMORY_MAP_FAILED: VkResult = -5;
pub const VK_ERROR_EXTENSION_NOT_PRESENT: VkResult = -7;
pub const VK_ERROR_FEATURE_NOT_PRESENT: VkResult = -8;
pub const VK_ERROR_TOO_MANY_OBJECTS: VkResult = -10;
pub const VK_ERROR_FORMAT_NOT_SUPPORTED: VkResult = -11;
pub const VK_ERROR_FRAGMENTED_POOL: VkResult = -12;
pub const VK_ERROR_UNKNOWN: VkResult = -13;
pub const VK_DYNAMIC_STATE_VIEWPORT: VkDynamicState = 0;
pub const VK_DYNAMIC_STATE_SCISSOR: VkDynamicState = 1;
pub const VK_DYNAMIC_STATE_LINE_WIDTH: VkDynamicState = 2;
pub const VK_DYNAMIC_STATE_DEPTH_BIAS: VkDynamicState = 3;
pub const VK_DYNAMIC_STATE_BLEND_CONSTANTS: VkDynamicState = 4;
pub const VK_DYNAMIC_STATE_DEPTH_BOUNDS: VkDynamicState = 5;
pub const VK_DYNAMIC_STATE_STENCIL_COMPARE_MASK: VkDynamicState = 6;
pub const VK_DYNAMIC_STATE_STENCIL_WRITE_MASK: VkDynamicState = 7;
pub const VK_DYNAMIC_STATE_STENCIL_REFERENCE: VkDynamicState = 8;
pub const VK_DESCRIPTOR_UPDATE_TEMPLATE_TYPE_DESCRIPTOR_SET: VkDescriptorUpdateTemplateType = 0;
pub const VK_QUEUE_GRAPHICS_BIT: VkQueueFlagBits = 1;
pub const VK_QUEUE_COMPUTE_BIT: VkQueueFlagBits = 2;
pub const VK_QUEUE_TRANSFER_BIT: VkQueueFlagBits = 4;
pub const VK_CULL_MODE_NONE: VkCullModeFlagBits = 0;
pub const VK_CULL_MODE_FRONT_BIT: VkCullModeFlagBits = 1;
pub const VK_CULL_MODE_BACK_BIT: VkCullModeFlagBits = 2;
pub const VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT: VkMemoryPropertyFlagBits = 1;
pub const VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT: VkMemoryPropertyFlagBits = 2;
pub const VK_MEMORY_PROPERTY_HOST_COHERENT_BIT: VkMemoryPropertyFlagBits = 4;
pub const VK_MEMORY_PROPERTY_HOST_CACHED_BIT: VkMemoryPropertyFlagBits = 8;
pub const VK_MEMORY_HEAP_DEVICE_LOCAL_BIT: VkMemoryHeapFlagBits = 1;
pub const VK_ACCESS_SHADER_WRITE_BIT: VkAccessFlagBits = 64;
pub const VK_ACCESS_HOST_READ_BIT: VkAccessFlagBits = 8192;
pub const VK_ACCESS_MEMORY_READ_BIT: VkAccessFlagBits = 32768;
pub const VK_ACCESS_MEMORY_WRITE_BIT: VkAccessFlagBits = 65536;
pub const VK_BUFFER_USAGE_TRANSFER_SRC_BIT: VkBufferUsageFlagBits = 1;
pub const VK_BUFFER_USAGE_TRANSFER_DST_BIT: VkBufferUsageFlagBits = 2;
pub const VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT: VkBufferUsageFlagBits = 16;
pub const VK_BUFFER_USAGE_STORAGE_BUFFER_BIT: VkBufferUsageFlagBits = 32;
pub const VK_SHADER_STAGE_VERTEX_BIT: VkShaderStageFlagBits = 1;
pub const VK_SHADER_STAGE_FRAGMENT_BIT: VkShaderStageFlagBits = 16;
pub const VK_SHADER_STAGE_COMPUTE_BIT: VkShaderStageFlagBits = 32;
pub const VK_IMAGE_USAGE_TRANSFER_SRC_BIT: VkImageUsageFlagBits = 1;
pub const VK_IMAGE_USAGE_TRANSFER_DST_BIT: VkImageUsageFlagBits = 2;
pub const VK_IMAGE_USAGE_SAMPLED_BIT: VkImageUsageFlagBits = 4;
pub const VK_IMAGE_USAGE_STORAGE_BIT: VkImageUsageFlagBits = 8;
pub const VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT: VkImageUsageFlagBits = 16;
pub const VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT: VkImageUsageFlagBits = 32;
pub const VK_IMAGE_USAGE_TRANSIENT_ATTACHMENT_BIT: VkImageUsageFlagBits = 64;
pub const VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT: VkImageUsageFlagBits = 128;
pub const VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT: VkImageCreateFlagBits = 8;
pub const VK_IMAGE_CREATE_CUBE_COMPATIBLE_BIT: VkImageCreateFlagBits = 16;
pub const VK_FENCE_CREATE_SIGNALED_BIT: VkFenceCreateFlagBits = 1;
pub const VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT: VkFormatFeatureFlagBits = 1;
pub const VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT: VkFormatFeatureFlagBits = 2;
pub const VK_FORMAT_FEATURE_STORAGE_IMAGE_ATOMIC_BIT: VkFormatFeatureFlagBits = 4;
pub const VK_FORMAT_FEATURE_UNIFORM_TEXEL_BUFFER_BIT: VkFormatFeatureFlagBits = 8;
pub const VK_FORMAT_FEATURE_STORAGE_TEXEL_BUFFER_BIT: VkFormatFeatureFlagBits = 16;
pub const VK_FORMAT_FEATURE_STORAGE_TEXEL_BUFFER_ATOMIC_BIT: VkFormatFeatureFlagBits = 32;
pub const VK_FORMAT_FEATURE_VERTEX_BUFFER_BIT: VkFormatFeatureFlagBits = 64;
pub const VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BIT: VkFormatFeatureFlagBits = 128;
pub const VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BLEND_BIT: VkFormatFeatureFlagBits = 256;
pub const VK_FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT: VkFormatFeatureFlagBits = 512;
pub const VK_FORMAT_FEATURE_BLIT_SRC_BIT: VkFormatFeatureFlagBits = 1024;
pub const VK_FORMAT_FEATURE_BLIT_DST_BIT: VkFormatFeatureFlagBits = 2048;
pub const VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT: VkFormatFeatureFlagBits = 4096;
pub const VK_QUERY_RESULT_64_BIT: VkQueryResultFlagBits = 1;
pub const VK_QUERY_RESULT_WAIT_BIT: VkQueryResultFlagBits = 2;
pub const VK_QUERY_RESULT_WITH_AVAILABILITY_BIT: VkQueryResultFlagBits = 4;
pub const VK_QUERY_RESULT_PARTIAL_BIT: VkQueryResultFlagBits = 8;
pub const VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT: VkCommandBufferUsageFlagBits = 1;
pub const VK_COMMAND_BUFFER_USAGE_RENDER_PASS_CONTINUE_BIT: VkCommandBufferUsageFlagBits = 2;
pub const VK_IMAGE_ASPECT_COLOR_BIT: VkImageAspectFlagBits = 1;
pub const VK_IMAGE_ASPECT_DEPTH_BIT: VkImageAspectFlagBits = 2;
pub const VK_IMAGE_ASPECT_STENCIL_BIT: VkImageAspectFlagBits = 4;
pub const VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT: VkPipelineStageFlagBits = 2048;
pub const VK_PIPELINE_STAGE_TRANSFER_BIT: VkPipelineStageFlagBits = 4096;
pub const VK_PIPELINE_STAGE_HOST_BIT: VkPipelineStageFlagBits = 16384;
pub const VK_PIPELINE_STAGE_ALL_COMMANDS_BIT: VkPipelineStageFlagBits = 65536;
pub const VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT: VkCommandPoolCreateFlagBits = 2;
pub const VK_SAMPLE_COUNT_1_BIT: VkSampleCountFlagBits = 1;
pub const VK_SAMPLE_COUNT_2_BIT: VkSampleCountFlagBits = 2;
pub const VK_SAMPLE_COUNT_4_BIT: VkSampleCountFlagBits = 4;
pub const VK_SAMPLE_COUNT_8_BIT: VkSampleCountFlagBits = 8;
pub const VK_STENCIL_FACE_FRONT_BIT: VkStencilFaceFlagBits = 1;
pub const VK_STENCIL_FACE_BACK_BIT: VkStencilFaceFlagBits = 2;
pub const VK_SEMAPHORE_TYPE_TIMELINE: VkSemaphoreType = 1;
pub const VK_SEMAPHORE_WAIT_ANY_BIT: VkSemaphoreWaitFlagBits = 1;
pub const VK_PRESENT_MODE_MAILBOX_KHR: VkPresentModeKHR = 1;
pub const VK_PRESENT_MODE_FIFO_KHR: VkPresentModeKHR = 2;
pub const VK_COLOR_SPACE_SRGB_NONLINEAR_KHR: VkColorSpaceKHR = 0;
pub const VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR: VkCompositeAlphaFlagBitsKHR = 1;
pub const VK_COMPOSITE_ALPHA_PRE_MULTIPLIED_BIT_KHR: VkCompositeAlphaFlagBitsKHR = 2;
pub const VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR: VkSurfaceTransformFlagBitsKHR = 1;
pub const VK_SUBGROUP_FEATURE_BASIC_BIT: VkSubgroupFeatureFlagBits = 1;
pub const VK_SUBGROUP_FEATURE_VOTE_BIT: VkSubgroupFeatureFlagBits = 2;
pub const VK_SUBGROUP_FEATURE_ARITHMETIC_BIT: VkSubgroupFeatureFlagBits = 4;
pub const VK_SUBGROUP_FEATURE_BALLOT_BIT: VkSubgroupFeatureFlagBits = 8;
pub const VK_SUBGROUP_FEATURE_SHUFFLE_BIT: VkSubgroupFeatureFlagBits = 16;
pub const VK_SUBGROUP_FEATURE_SHUFFLE_RELATIVE_BIT: VkSubgroupFeatureFlagBits = 32;
pub const VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT: VkExternalMemoryHandleTypeFlagBits = 1;
pub const VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT: VkExternalMemoryFeatureFlagBits = 2;
pub const VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT: VkExternalMemoryFeatureFlagBits = 4;
pub const VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT: VkExternalSemaphoreHandleTypeFlagBits = 16;
pub const VK_EXTERNAL_SEMAPHORE_FEATURE_EXPORTABLE_BIT: VkExternalSemaphoreFeatureFlagBits = 1;
pub const VK_EXTERNAL_SEMAPHORE_FEATURE_IMPORTABLE_BIT: VkExternalSemaphoreFeatureFlagBits = 2;
pub const VK_SEMAPHORE_IMPORT_TEMPORARY_BIT: VkSemaphoreImportFlagBits = 1;
pub const VK_PEER_MEMORY_FEATURE_COPY_SRC_BIT: VkPeerMemoryFeatureFlagBits = 1;
pub const VK_PEER_MEMORY_FEATURE_COPY_DST_BIT: VkPeerMemoryFeatureFlagBits = 2;
pub const VK_PEER_MEMORY_FEATURE_GENERIC_SRC_BIT: VkPeerMemoryFeatureFlagBits = 4;
pub const VK_PEER_MEMORY_FEATURE_GENERIC_DST_BIT: VkPeerMemoryFeatureFlagBits = 8;
pub const VK_DEVICE_GROUP_PRESENT_MODE_LOCAL_BIT_KHR: VkDeviceGroupPresentModeFlagBitsKHR = 1;
pub const VK_POINT_CLIPPING_BEHAVIOR_ALL_CLIP_PLANES: VkPointClippingBehavior = 0;
pub const VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE: VkSamplerReductionMode = 0;
pub const VK_SAMPLER_REDUCTION_MODE_MIN: VkSamplerReductionMode = 1;
pub const VK_SAMPLER_REDUCTION_MODE_MAX: VkSamplerReductionMode = 2;
pub const VK_DRIVER_ID_AMD_OPEN_SOURCE: VkDriverId = 2;
pub const VK_RESOLVE_MODE_NONE: VkResolveModeFlagBits = 0;
pub const VK_RESOLVE_MODE_SAMPLE_ZERO_BIT: VkResolveModeFlagBits = 1;
pub const VK_RESOLVE_MODE_AVERAGE_BIT: VkResolveModeFlagBits = 2;
pub const VK_SHADER_FLOAT_CONTROLS_INDEPENDENCE_NONE: VkShaderFloatControlsIndependence = 2;
pub const VK_LINE_RASTERIZATION_MODE_DEFAULT: VkLineRasterizationMode = 0;
pub const VK_LINE_RASTERIZATION_MODE_RECTANGULAR: VkLineRasterizationMode = 1;
pub const VK_ACCESS_2_UNIFORM_READ_BIT: VkAccessFlagBits2 = 8;
pub const VK_ACCESS_2_SHADER_READ_BIT: VkAccessFlagBits2 = 32;
pub const VK_ACCESS_2_TRANSFER_READ_BIT: VkAccessFlagBits2 = 2048;
pub const VK_ACCESS_2_MEMORY_READ_BIT: VkAccessFlagBits2 = 32768;
pub const VK_ACCESS_2_SHADER_SAMPLED_READ_BIT: VkAccessFlagBits2 = 4294967296;
pub const VK_ACCESS_2_SHADER_STORAGE_READ_BIT: VkAccessFlagBits2 = 8589934592;
pub const VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT: VkPipelineStageFlagBits2 = 2048;
pub const VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT: VkPipelineStageFlagBits2 = 4096;
pub const VK_PIPELINE_STAGE_2_HOST_BIT: VkPipelineStageFlagBits2 = 16384;
pub const VK_PIPELINE_STAGE_2_COPY_BIT: VkPipelineStageFlagBits2 = 4294967296;
pub const VK_PIPELINE_STAGE_2_RESOLVE_BIT: VkPipelineStageFlagBits2 = 8589934592;
pub const VK_PIPELINE_STAGE_2_BLIT_BIT: VkPipelineStageFlagBits2 = 17179869184;
pub const VK_PIPELINE_STAGE_2_CLEAR_BIT: VkPipelineStageFlagBits2 = 34359738368;
pub const VK_VIDEO_CHROMA_SUBSAMPLING_420_BIT_KHR: VkVideoChromaSubsamplingFlagBitsKHR = 2;
pub const VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR: VkVideoComponentBitDepthFlagBitsKHR = 1;
pub const VK_VIDEO_CAPABILITY_SEPARATE_REFERENCE_IMAGES_BIT_KHR: VkVideoCapabilityFlagBitsKHR = 2;
pub const VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR: VkVideoDecodeH264PictureLayoutFlagBitsKHR = 0;
pub const VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR: VkVideoDecodeH264PictureLayoutFlagBitsKHR = 1;
pub const VK_VIDEO_CODING_CONTROL_RESET_BIT_KHR: VkVideoCodingControlFlagBitsKHR = 1;
pub const VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_DISTINCT_BIT_KHR: VkVideoDecodeCapabilityFlagBitsKHR = 2;
pub const VK_FORMAT_FEATURE_2_SAMPLED_IMAGE_DEPTH_COMPARISON_BIT: VkFormatFeatureFlagBits2 = 8589934592;
pub const VK_RENDERING_SUSPENDING_BIT: VkRenderingFlagBits = 2;
pub const VK_RENDERING_RESUMING_BIT: VkRenderingFlagBits = 4;
pub const VK_SCOPE_SUBGROUP_KHR: VkScopeKHR = 3;
pub const VK_COMPONENT_TYPE_FLOAT16_KHR: VkComponentTypeKHR = 0;
pub const VK_COMPONENT_TYPE_FLOAT32_KHR: VkComponentTypeKHR = 1;
pub const VK_COMPONENT_TYPE_SINT8_KHR: VkComponentTypeKHR = 3;
pub const VK_COMPONENT_TYPE_SINT32_KHR: VkComponentTypeKHR = 5;
pub const VK_COMPONENT_TYPE_UINT8_KHR: VkComponentTypeKHR = 7;
pub const VK_COMPONENT_TYPE_UINT32_KHR: VkComponentTypeKHR = 9;
pub const VK_IMAGE_CREATE_ALIAS_BIT: VkImageCreateFlagBits = 1024;
pub const VK_STRUCTURE_TYPE_MEMORY_DEDICATED_REQUIREMENTS: VkStructureType = 1000127000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2: VkStructureType = 1000059000;
pub const VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_2: VkStructureType = 1000059002;
pub const VK_ERROR_OUT_OF_POOL_MEMORY: VkResult = -1000069000;
pub const VK_FORMAT_FEATURE_TRANSFER_SRC_BIT: VkFormatFeatureFlagBits = 16384;
pub const VK_FORMAT_FEATURE_TRANSFER_DST_BIT: VkFormatFeatureFlagBits = 32768;
pub const VK_IMAGE_CREATE_BLOCK_TEXEL_VIEW_COMPATIBLE_BIT: VkImageCreateFlagBits = 128;
pub const VK_IMAGE_CREATE_EXTENDED_USAGE_BIT: VkImageCreateFlagBits = 256;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROTECTED_MEMORY_PROPERTIES: VkStructureType = 1000145002;
pub const VK_FORMAT_G8_B8R8_2PLANE_420_UNORM: VkFormat = 1000156003;
pub const VK_IMAGE_ASPECT_PLANE_0_BIT: VkImageAspectFlagBits = 16;
pub const VK_IMAGE_ASPECT_PLANE_1_BIT: VkImageAspectFlagBits = 32;
pub const VK_IMAGE_ASPECT_PLANE_2_BIT: VkImageAspectFlagBits = 64;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO: VkStructureType = 1000071000;
pub const VK_STRUCTURE_TYPE_EXTERNAL_IMAGE_FORMAT_PROPERTIES: VkStructureType = 1000071001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ID_PROPERTIES: VkStructureType = 1000071004;
pub const VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_IMAGE_CREATE_INFO: VkStructureType = 1000072001;
pub const VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO: VkStructureType = 1000072002;
pub const VK_ERROR_INVALID_EXTERNAL_HANDLE: VkResult = -1000072003;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SUBGROUP_PROPERTIES: VkStructureType = 1000094000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_3_PROPERTIES: VkStructureType = 1000168000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_POINT_CLIPPING_PROPERTIES: VkStructureType = 1000117000;
pub const VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL: VkImageLayout = 1000117000;
pub const VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL: VkImageLayout = 1000117001;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_MULTIVIEW_CREATE_INFO: VkStructureType = 1000053000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTIVIEW_PROPERTIES: VkStructureType = 1000053002;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES: VkStructureType = 1000196000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_1_PROPERTIES: VkStructureType = 50;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES: VkStructureType = 51;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_PROPERTIES: VkStructureType = 52;
pub const VK_STRUCTURE_TYPE_IMAGE_FORMAT_LIST_CREATE_INFO: VkStructureType = 1000147000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES: VkStructureType = 1000207000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_PROPERTIES: VkStructureType = 1000207001;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO: VkStructureType = 1000207002;
pub const VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO: VkStructureType = 1000207003;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO: VkStructureType = 1000207004;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO: VkStructureType = 1000207005;
pub const VK_SAMPLER_ADDRESS_MODE_MIRROR_CLAMP_TO_EDGE: VkSamplerAddressMode = 4;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FLOAT_CONTROLS_PROPERTIES: VkStructureType = 1000197000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DESCRIPTOR_INDEXING_PROPERTIES: VkStructureType = 1000161002;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SAMPLER_FILTER_MINMAX_PROPERTIES: VkStructureType = 1000130000;
pub const VK_STRUCTURE_TYPE_SAMPLER_REDUCTION_MODE_CREATE_INFO: VkStructureType = 1000130001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_STENCIL_RESOLVE_PROPERTIES: VkStructureType = 1000199000;
pub const VK_STRUCTURE_TYPE_SUBPASS_DESCRIPTION_DEPTH_STENCIL_RESOLVE: VkStructureType = 1000199001;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_ATTACHMENT_BEGIN_INFO: VkStructureType = 1000108003;
pub const VK_FRAMEBUFFER_CREATE_IMAGELESS_BIT: VkFramebufferCreateFlagBits = 1;
pub const VK_STRUCTURE_TYPE_ATTACHMENT_REFERENCE_STENCIL_LAYOUT: VkStructureType = 1000241001;
pub const VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_OPTIMAL: VkImageLayout = 1000241001;
pub const VK_IMAGE_LAYOUT_STENCIL_READ_ONLY_OPTIMAL: VkImageLayout = 1000241003;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_PROPERTIES: VkStructureType = 54;
pub const VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_3: VkStructureType = 1000360000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_4_PROPERTIES: VkStructureType = 1000413001;
pub const VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT: VkPipelineCreateFlagBits = 256;
pub const VK_PIPELINE_CREATE_EARLY_RETURN_ON_FAILURE_BIT: VkPipelineCreateFlagBits = 512;
pub const VK_PIPELINE_COMPILE_REQUIRED: VkResult = 1000297000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SUBGROUP_SIZE_CONTROL_PROPERTIES: VkStructureType = 1000225000;
pub const VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_REQUIRED_SUBGROUP_SIZE_CREATE_INFO: VkStructureType = 1000225001;
pub const VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK: VkDescriptorType = 1000138000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_INLINE_UNIFORM_BLOCK_PROPERTIES: VkStructureType = 1000138001;
pub const VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET_INLINE_UNIFORM_BLOCK: VkStructureType = 1000138002;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_INLINE_UNIFORM_BLOCK_CREATE_INFO: VkStructureType = 1000138003;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SHADER_INTEGER_DOT_PRODUCT_PROPERTIES: VkStructureType = 1000280001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TEXEL_BUFFER_ALIGNMENT_PROPERTIES: VkStructureType = 1000281001;
pub const VK_STRUCTURE_TYPE_RENDERING_INFO: VkStructureType = 1000044000;
pub const VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO: VkStructureType = 1000044001;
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
pub const VK_DYNAMIC_STATE_RASTERIZER_DISCARD_ENABLE: VkDynamicState = 1000377001;
pub const VK_DYNAMIC_STATE_DEPTH_BIAS_ENABLE: VkDynamicState = 1000377002;
pub const VK_DYNAMIC_STATE_PRIMITIVE_RESTART_ENABLE: VkDynamicState = 1000377004;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_5_PROPERTIES: VkStructureType = 1000470001;
pub const VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_LINE_STATE_CREATE_INFO: VkStructureType = 1000259001;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_LINE_RASTERIZATION_PROPERTIES: VkStructureType = 1000259002;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_PROPERTIES: VkStructureType = 1000525000;
pub const VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_DIVISOR_STATE_CREATE_INFO: VkStructureType = 1000190001;
pub const VK_ERROR_SURFACE_LOST_KHR: VkResult = -1000000000;
pub const VK_ERROR_OUT_OF_DATE_KHR: VkResult = -1000001004;
pub const VK_STRUCTURE_TYPE_IMAGE_SWAPCHAIN_CREATE_INFO_KHR: VkStructureType = 1000060008;
pub const VK_STRUCTURE_TYPE_BIND_IMAGE_MEMORY_SWAPCHAIN_INFO_KHR: VkStructureType = 1000060009;
pub const VK_STRUCTURE_TYPE_VIDEO_PROFILE_INFO_KHR: VkStructureType = 1000023000;
pub const VK_STRUCTURE_TYPE_VIDEO_CAPABILITIES_KHR: VkStructureType = 1000023001;
pub const VK_STRUCTURE_TYPE_VIDEO_PICTURE_RESOURCE_INFO_KHR: VkStructureType = 1000023002;
pub const VK_STRUCTURE_TYPE_VIDEO_SESSION_MEMORY_REQUIREMENTS_KHR: VkStructureType = 1000023003;
pub const VK_STRUCTURE_TYPE_BIND_VIDEO_SESSION_MEMORY_INFO_KHR: VkStructureType = 1000023004;
pub const VK_STRUCTURE_TYPE_VIDEO_SESSION_CREATE_INFO_KHR: VkStructureType = 1000023005;
pub const VK_STRUCTURE_TYPE_VIDEO_SESSION_PARAMETERS_CREATE_INFO_KHR: VkStructureType = 1000023006;
pub const VK_STRUCTURE_TYPE_VIDEO_BEGIN_CODING_INFO_KHR: VkStructureType = 1000023008;
pub const VK_STRUCTURE_TYPE_VIDEO_END_CODING_INFO_KHR: VkStructureType = 1000023009;
pub const VK_STRUCTURE_TYPE_VIDEO_CODING_CONTROL_INFO_KHR: VkStructureType = 1000023010;
pub const VK_STRUCTURE_TYPE_VIDEO_REFERENCE_SLOT_INFO_KHR: VkStructureType = 1000023011;
pub const VK_STRUCTURE_TYPE_QUEUE_FAMILY_VIDEO_PROPERTIES_KHR: VkStructureType = 1000023012;
pub const VK_STRUCTURE_TYPE_VIDEO_PROFILE_LIST_INFO_KHR: VkStructureType = 1000023013;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VIDEO_FORMAT_INFO_KHR: VkStructureType = 1000023014;
pub const VK_STRUCTURE_TYPE_VIDEO_FORMAT_PROPERTIES_KHR: VkStructureType = 1000023015;
pub const VK_STRUCTURE_TYPE_QUEUE_FAMILY_QUERY_RESULT_STATUS_PROPERTIES_KHR: VkStructureType = 1000023016;
pub const VK_ERROR_IMAGE_USAGE_NOT_SUPPORTED_KHR: VkResult = -1000023000;
pub const VK_ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR: VkResult = -1000023001;
pub const VK_ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR: VkResult = -1000023002;
pub const VK_ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR: VkResult = -1000023003;
pub const VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR: VkResult = -1000023004;
pub const VK_ERROR_VIDEO_STD_VERSION_NOT_SUPPORTED_KHR: VkResult = -1000023005;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_INFO_KHR: VkStructureType = 1000024000;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_CAPABILITIES_KHR: VkStructureType = 1000024001;
pub const VK_QUEUE_VIDEO_DECODE_BIT_KHR: VkQueueFlagBits = 32;
pub const VK_BUFFER_USAGE_VIDEO_DECODE_SRC_BIT_KHR: VkBufferUsageFlagBits = 8192;
pub const VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR: VkImageUsageFlagBits = 1024;
pub const VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR: VkImageUsageFlagBits = 4096;
pub const VK_FORMAT_FEATURE_VIDEO_DECODE_OUTPUT_BIT_KHR: VkFormatFeatureFlagBits = 33554432;
pub const VK_FORMAT_FEATURE_VIDEO_DECODE_DPB_BIT_KHR: VkFormatFeatureFlagBits = 67108864;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_PROPERTIES_EXT: VkStructureType = 1000028001;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_CAPABILITIES_KHR: VkStructureType = 1000040000;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PICTURE_INFO_KHR: VkStructureType = 1000040001;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PROFILE_INFO_KHR: VkStructureType = 1000040003;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_CREATE_INFO_KHR: VkStructureType = 1000040004;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_ADD_INFO_KHR: VkStructureType = 1000040005;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_DPB_SLOT_INFO_KHR: VkStructureType = 1000040006;
pub const VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR: VkVideoCodecOperationFlagBitsKHR = 1;
pub const VK_STRUCTURE_TYPE_IMPORT_MEMORY_FD_INFO_KHR: VkStructureType = 1000074000;
pub const VK_STRUCTURE_TYPE_MEMORY_GET_FD_INFO_KHR: VkStructureType = 1000074002;
pub const VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_DEPTH_CLIP_STATE_CREATE_INFO_EXT: VkStructureType = 1000102001;
pub const VK_COLOR_SPACE_PASS_THROUGH_EXT: VkColorSpaceKHR = 1000104013;
pub const VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT: VkExternalMemoryHandleTypeFlagBits = 512;
pub const VK_ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT: VkResult = -1000158000;
pub const VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_EXT: VkStructureType = 1000158000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_DRM_FORMAT_MODIFIER_INFO_EXT: VkStructureType = 1000158002;
pub const VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_LIST_CREATE_INFO_EXT: VkStructureType = 1000158003;
pub const VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT: VkStructureType = 1000158004;
pub const VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_PROPERTIES_EXT: VkStructureType = 1000158005;
pub const VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT: VkImageTiling = 1000158000;
pub const VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT: VkImageAspectFlagBits = 128;
pub const VK_IMAGE_ASPECT_MEMORY_PLANE_1_BIT_EXT: VkImageAspectFlagBits = 256;
pub const VK_IMAGE_ASPECT_MEMORY_PLANE_2_BIT_EXT: VkImageAspectFlagBits = 512;
pub const VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_2_EXT: VkStructureType = 1000158006;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_PROPERTIES_EXT: VkStructureType = 1000190000;
pub const VK_SWAPCHAIN_CREATE_MUTABLE_FORMAT_BIT_KHR: VkSwapchainCreateFlagBitsKHR = 4;
pub const VK_MEMORY_PROPERTY_DEVICE_COHERENT_BIT_AMD: VkMemoryPropertyFlagBits = 64;
pub const VK_MEMORY_PROPERTY_DEVICE_UNCACHED_BIT_AMD: VkMemoryPropertyFlagBits = 128;
pub const VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT: VkStructureType = 1000287000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_PROPERTIES_EXT: VkStructureType = 1000287001;
pub const VK_BORDER_COLOR_FLOAT_CUSTOM_EXT: VkBorderColor = 1000287003;
pub const VK_BORDER_COLOR_INT_CUSTOM_EXT: VkBorderColor = 1000287004;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRM_PROPERTIES_EXT: VkStructureType = 1000353000;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_COOPERATIVE_MATRIX_PROPERTIES_KHR: VkStructureType = 1000506002;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_CAPABILITIES_KHR: VkStructureType = 1000512000;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_PICTURE_INFO_KHR: VkStructureType = 1000512001;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_PROFILE_INFO_KHR: VkStructureType = 1000512003;
pub const VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_SESSION_PARAMETERS_CREATE_INFO_KHR: VkStructureType = 1000512004;
pub const VK_VIDEO_CODEC_OPERATION_DECODE_AV1_BIT_KHR: VkVideoCodecOperationFlagBitsKHR = 4;
pub const VK_COMPONENT_TYPE_FLOAT8_E4M3_EXT: VkComponentTypeKHR = 1000491002;
pub const VK_COMPONENT_TYPE_FLOAT8_E5M2_EXT: VkComponentTypeKHR = 1000491003;
pub const VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_PROPERTIES_KHR: VkStructureType = 1000286001;
pub const STD_VIDEO_H264_PROFILE_IDC_BASELINE: StdVideoH264ProfileIdc = 66;
pub const STD_VIDEO_H264_LEVEL_IDC_5_2: StdVideoH264LevelIdc = 15;
pub const STD_VIDEO_H264_POC_TYPE_0: StdVideoH264PocType = 0;
pub const STD_VIDEO_H264_POC_TYPE_1: StdVideoH264PocType = 1;
pub const STD_VIDEO_AV1_PROFILE_MAIN: StdVideoAV1Profile = 0;
pub const STD_VIDEO_AV1_LEVEL_6_1: StdVideoAV1Level = 17;
pub const STD_VIDEO_AV1_FRAME_TYPE_INTRA_ONLY: StdVideoAV1FrameType = 2;

commands! {
    PFN_vkCreateInstance(pCreateInfo: *const VkInstanceCreateInfo, pAllocator: *const VkAllocationCallbacks, pInstance: *mut VkInstance) -> VkResult;
    PFN_vkDestroyInstance(instance: VkInstance, pAllocator: *const VkAllocationCallbacks);
    PFN_vkEnumeratePhysicalDevices(instance: VkInstance, pPhysicalDeviceCount: *mut u32, pPhysicalDevices: *mut VkPhysicalDevice) -> VkResult;
    PFN_vkGetDeviceProcAddr(device: VkDevice, pName: *const c_char) -> *const c_void;
    PFN_vkGetInstanceProcAddr(instance: VkInstance, pName: *const c_char) -> *const c_void;
    PFN_vkGetPhysicalDeviceProperties(physicalDevice: VkPhysicalDevice, pProperties: *mut VkPhysicalDeviceProperties);
    PFN_vkGetPhysicalDeviceQueueFamilyProperties(physicalDevice: VkPhysicalDevice, pQueueFamilyPropertyCount: *mut u32, pQueueFamilyProperties: *mut VkQueueFamilyProperties);
    PFN_vkGetPhysicalDeviceMemoryProperties(physicalDevice: VkPhysicalDevice, pMemoryProperties: *mut VkPhysicalDeviceMemoryProperties);
    PFN_vkGetPhysicalDeviceFeatures(physicalDevice: VkPhysicalDevice, pFeatures: *mut VkPhysicalDeviceFeatures);
    PFN_vkGetPhysicalDeviceFormatProperties(physicalDevice: VkPhysicalDevice, format: VkFormat, pFormatProperties: *mut VkFormatProperties);
    PFN_vkGetPhysicalDeviceImageFormatProperties(physicalDevice: VkPhysicalDevice, format: VkFormat, type_: VkImageType, tiling: VkImageTiling, usage: VkImageUsageFlags, flags: VkImageCreateFlags, pImageFormatProperties: *mut VkImageFormatProperties) -> VkResult;
    PFN_vkCreateDevice(physicalDevice: VkPhysicalDevice, pCreateInfo: *const VkDeviceCreateInfo, pAllocator: *const VkAllocationCallbacks, pDevice: *mut VkDevice) -> VkResult;
    PFN_vkDestroyDevice(device: VkDevice, pAllocator: *const VkAllocationCallbacks);
    PFN_vkEnumerateInstanceVersion(pApiVersion: *mut u32) -> VkResult;
    PFN_vkEnumerateInstanceExtensionProperties(pLayerName: *const c_char, pPropertyCount: *mut u32, pProperties: *mut VkExtensionProperties) -> VkResult;
    PFN_vkEnumerateDeviceExtensionProperties(physicalDevice: VkPhysicalDevice, pLayerName: *const c_char, pPropertyCount: *mut u32, pProperties: *mut VkExtensionProperties) -> VkResult;
    PFN_vkGetDeviceQueue(device: VkDevice, queueFamilyIndex: u32, queueIndex: u32, pQueue: *mut VkQueue);
    PFN_vkQueueSubmit(queue: VkQueue, submitCount: u32, pSubmits: *const VkSubmitInfo, fence: VkFence) -> VkResult;
    PFN_vkQueueWaitIdle(queue: VkQueue) -> VkResult;
    PFN_vkDeviceWaitIdle(device: VkDevice) -> VkResult;
    PFN_vkAllocateMemory(device: VkDevice, pAllocateInfo: *const VkMemoryAllocateInfo, pAllocator: *const VkAllocationCallbacks, pMemory: *mut VkDeviceMemory) -> VkResult;
    PFN_vkFreeMemory(device: VkDevice, memory: VkDeviceMemory, pAllocator: *const VkAllocationCallbacks);
    PFN_vkMapMemory(device: VkDevice, memory: VkDeviceMemory, offset: u64, size: u64, flags: VkMemoryMapFlags, ppData: *mut *mut c_void) -> VkResult;
    PFN_vkUnmapMemory(device: VkDevice, memory: VkDeviceMemory);
    PFN_vkFlushMappedMemoryRanges(device: VkDevice, memoryRangeCount: u32, pMemoryRanges: *const VkMappedMemoryRange) -> VkResult;
    PFN_vkInvalidateMappedMemoryRanges(device: VkDevice, memoryRangeCount: u32, pMemoryRanges: *const VkMappedMemoryRange) -> VkResult;
    PFN_vkGetDeviceMemoryCommitment(device: VkDevice, memory: VkDeviceMemory, pCommittedMemoryInBytes: *mut u64);
    PFN_vkGetBufferMemoryRequirements(device: VkDevice, buffer: VkBuffer, pMemoryRequirements: *mut VkMemoryRequirements);
    PFN_vkBindBufferMemory(device: VkDevice, buffer: VkBuffer, memory: VkDeviceMemory, memoryOffset: u64) -> VkResult;
    PFN_vkGetImageMemoryRequirements(device: VkDevice, image: VkImage, pMemoryRequirements: *mut VkMemoryRequirements);
    PFN_vkBindImageMemory(device: VkDevice, image: VkImage, memory: VkDeviceMemory, memoryOffset: u64) -> VkResult;
    PFN_vkGetImageSparseMemoryRequirements(device: VkDevice, image: VkImage, pSparseMemoryRequirementCount: *mut u32, pSparseMemoryRequirements: *mut VkSparseImageMemoryRequirements);
    PFN_vkGetPhysicalDeviceSparseImageFormatProperties(physicalDevice: VkPhysicalDevice, format: VkFormat, type_: VkImageType, samples: VkSampleCountFlagBits, usage: VkImageUsageFlags, tiling: VkImageTiling, pPropertyCount: *mut u32, pProperties: *mut VkSparseImageFormatProperties);
    PFN_vkQueueBindSparse(queue: VkQueue, bindInfoCount: u32, pBindInfo: *const VkBindSparseInfo, fence: VkFence) -> VkResult;
    PFN_vkCreateFence(device: VkDevice, pCreateInfo: *const VkFenceCreateInfo, pAllocator: *const VkAllocationCallbacks, pFence: *mut VkFence) -> VkResult;
    PFN_vkDestroyFence(device: VkDevice, fence: VkFence, pAllocator: *const VkAllocationCallbacks);
    PFN_vkResetFences(device: VkDevice, fenceCount: u32, pFences: *const VkFence) -> VkResult;
    PFN_vkGetFenceStatus(device: VkDevice, fence: VkFence) -> VkResult;
    PFN_vkWaitForFences(device: VkDevice, fenceCount: u32, pFences: *const VkFence, waitAll: u32, timeout: u64) -> VkResult;
    PFN_vkCreateSemaphore(device: VkDevice, pCreateInfo: *const VkSemaphoreCreateInfo, pAllocator: *const VkAllocationCallbacks, pSemaphore: *mut VkSemaphore) -> VkResult;
    PFN_vkDestroySemaphore(device: VkDevice, semaphore: VkSemaphore, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreateEvent(device: VkDevice, pCreateInfo: *const VkEventCreateInfo, pAllocator: *const VkAllocationCallbacks, pEvent: *mut VkEvent) -> VkResult;
    PFN_vkDestroyEvent(device: VkDevice, event: VkEvent, pAllocator: *const VkAllocationCallbacks);
    PFN_vkGetEventStatus(device: VkDevice, event: VkEvent) -> VkResult;
    PFN_vkSetEvent(device: VkDevice, event: VkEvent) -> VkResult;
    PFN_vkResetEvent(device: VkDevice, event: VkEvent) -> VkResult;
    PFN_vkCreateQueryPool(device: VkDevice, pCreateInfo: *const VkQueryPoolCreateInfo, pAllocator: *const VkAllocationCallbacks, pQueryPool: *mut VkQueryPool) -> VkResult;
    PFN_vkDestroyQueryPool(device: VkDevice, queryPool: VkQueryPool, pAllocator: *const VkAllocationCallbacks);
    PFN_vkGetQueryPoolResults(device: VkDevice, queryPool: VkQueryPool, firstQuery: u32, queryCount: u32, dataSize: usize, pData: *mut c_void, stride: u64, flags: VkQueryResultFlags) -> VkResult;
    PFN_vkResetQueryPool(device: VkDevice, queryPool: VkQueryPool, firstQuery: u32, queryCount: u32);
    PFN_vkCreateBuffer(device: VkDevice, pCreateInfo: *const VkBufferCreateInfo, pAllocator: *const VkAllocationCallbacks, pBuffer: *mut VkBuffer) -> VkResult;
    PFN_vkDestroyBuffer(device: VkDevice, buffer: VkBuffer, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreateBufferView(device: VkDevice, pCreateInfo: *const VkBufferViewCreateInfo, pAllocator: *const VkAllocationCallbacks, pView: *mut VkBufferView) -> VkResult;
    PFN_vkDestroyBufferView(device: VkDevice, bufferView: VkBufferView, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreateImage(device: VkDevice, pCreateInfo: *const VkImageCreateInfo, pAllocator: *const VkAllocationCallbacks, pImage: *mut VkImage) -> VkResult;
    PFN_vkDestroyImage(device: VkDevice, image: VkImage, pAllocator: *const VkAllocationCallbacks);
    PFN_vkGetImageSubresourceLayout(device: VkDevice, image: VkImage, pSubresource: *const VkImageSubresource, pLayout: *mut VkSubresourceLayout);
    PFN_vkCreateImageView(device: VkDevice, pCreateInfo: *const VkImageViewCreateInfo, pAllocator: *const VkAllocationCallbacks, pView: *mut VkImageView) -> VkResult;
    PFN_vkDestroyImageView(device: VkDevice, imageView: VkImageView, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreateShaderModule(device: VkDevice, pCreateInfo: *const VkShaderModuleCreateInfo, pAllocator: *const VkAllocationCallbacks, pShaderModule: *mut VkShaderModule) -> VkResult;
    PFN_vkDestroyShaderModule(device: VkDevice, shaderModule: VkShaderModule, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreatePipelineCache(device: VkDevice, pCreateInfo: *const VkPipelineCacheCreateInfo, pAllocator: *const VkAllocationCallbacks, pPipelineCache: *mut VkPipelineCache) -> VkResult;
    PFN_vkDestroyPipelineCache(device: VkDevice, pipelineCache: VkPipelineCache, pAllocator: *const VkAllocationCallbacks);
    PFN_vkGetPipelineCacheData(device: VkDevice, pipelineCache: VkPipelineCache, pDataSize: *mut usize, pData: *mut c_void) -> VkResult;
    PFN_vkMergePipelineCaches(device: VkDevice, dstCache: VkPipelineCache, srcCacheCount: u32, pSrcCaches: *const VkPipelineCache) -> VkResult;
    PFN_vkCreateGraphicsPipelines(device: VkDevice, pipelineCache: VkPipelineCache, createInfoCount: u32, pCreateInfos: *const VkGraphicsPipelineCreateInfo, pAllocator: *const VkAllocationCallbacks, pPipelines: *mut VkPipeline) -> VkResult;
    PFN_vkCreateComputePipelines(device: VkDevice, pipelineCache: VkPipelineCache, createInfoCount: u32, pCreateInfos: *const VkComputePipelineCreateInfo, pAllocator: *const VkAllocationCallbacks, pPipelines: *mut VkPipeline) -> VkResult;
    PFN_vkDestroyPipeline(device: VkDevice, pipeline: VkPipeline, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreatePipelineLayout(device: VkDevice, pCreateInfo: *const VkPipelineLayoutCreateInfo, pAllocator: *const VkAllocationCallbacks, pPipelineLayout: *mut VkPipelineLayout) -> VkResult;
    PFN_vkDestroyPipelineLayout(device: VkDevice, pipelineLayout: VkPipelineLayout, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreateSampler(device: VkDevice, pCreateInfo: *const VkSamplerCreateInfo, pAllocator: *const VkAllocationCallbacks, pSampler: *mut VkSampler) -> VkResult;
    PFN_vkDestroySampler(device: VkDevice, sampler: VkSampler, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreateDescriptorSetLayout(device: VkDevice, pCreateInfo: *const VkDescriptorSetLayoutCreateInfo, pAllocator: *const VkAllocationCallbacks, pSetLayout: *mut VkDescriptorSetLayout) -> VkResult;
    PFN_vkDestroyDescriptorSetLayout(device: VkDevice, descriptorSetLayout: VkDescriptorSetLayout, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreateDescriptorPool(device: VkDevice, pCreateInfo: *const VkDescriptorPoolCreateInfo, pAllocator: *const VkAllocationCallbacks, pDescriptorPool: *mut VkDescriptorPool) -> VkResult;
    PFN_vkDestroyDescriptorPool(device: VkDevice, descriptorPool: VkDescriptorPool, pAllocator: *const VkAllocationCallbacks);
    PFN_vkResetDescriptorPool(device: VkDevice, descriptorPool: VkDescriptorPool, flags: VkDescriptorPoolResetFlags) -> VkResult;
    PFN_vkAllocateDescriptorSets(device: VkDevice, pAllocateInfo: *const VkDescriptorSetAllocateInfo, pDescriptorSets: *mut VkDescriptorSet) -> VkResult;
    PFN_vkFreeDescriptorSets(device: VkDevice, descriptorPool: VkDescriptorPool, descriptorSetCount: u32, pDescriptorSets: *const VkDescriptorSet) -> VkResult;
    PFN_vkUpdateDescriptorSets(device: VkDevice, descriptorWriteCount: u32, pDescriptorWrites: *const VkWriteDescriptorSet, descriptorCopyCount: u32, pDescriptorCopies: *const VkCopyDescriptorSet);
    PFN_vkCreateFramebuffer(device: VkDevice, pCreateInfo: *const VkFramebufferCreateInfo, pAllocator: *const VkAllocationCallbacks, pFramebuffer: *mut VkFramebuffer) -> VkResult;
    PFN_vkDestroyFramebuffer(device: VkDevice, framebuffer: VkFramebuffer, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreateRenderPass(device: VkDevice, pCreateInfo: *const VkRenderPassCreateInfo, pAllocator: *const VkAllocationCallbacks, pRenderPass: *mut VkRenderPass) -> VkResult;
    PFN_vkDestroyRenderPass(device: VkDevice, renderPass: VkRenderPass, pAllocator: *const VkAllocationCallbacks);
    PFN_vkGetRenderAreaGranularity(device: VkDevice, renderPass: VkRenderPass, pGranularity: *mut VkExtent2D);
    PFN_vkGetRenderingAreaGranularity(device: VkDevice, pRenderingAreaInfo: *const VkRenderingAreaInfo, pGranularity: *mut VkExtent2D);
    PFN_vkCreateCommandPool(device: VkDevice, pCreateInfo: *const VkCommandPoolCreateInfo, pAllocator: *const VkAllocationCallbacks, pCommandPool: *mut VkCommandPool) -> VkResult;
    PFN_vkDestroyCommandPool(device: VkDevice, commandPool: VkCommandPool, pAllocator: *const VkAllocationCallbacks);
    PFN_vkResetCommandPool(device: VkDevice, commandPool: VkCommandPool, flags: VkCommandPoolResetFlags) -> VkResult;
    PFN_vkAllocateCommandBuffers(device: VkDevice, pAllocateInfo: *const VkCommandBufferAllocateInfo, pCommandBuffers: *mut VkCommandBuffer) -> VkResult;
    PFN_vkFreeCommandBuffers(device: VkDevice, commandPool: VkCommandPool, commandBufferCount: u32, pCommandBuffers: *const VkCommandBuffer);
    PFN_vkBeginCommandBuffer(commandBuffer: VkCommandBuffer, pBeginInfo: *const VkCommandBufferBeginInfo) -> VkResult;
    PFN_vkEndCommandBuffer(commandBuffer: VkCommandBuffer) -> VkResult;
    PFN_vkResetCommandBuffer(commandBuffer: VkCommandBuffer, flags: VkCommandBufferResetFlags) -> VkResult;
    PFN_vkCmdBindPipeline(commandBuffer: VkCommandBuffer, pipelineBindPoint: VkPipelineBindPoint, pipeline: VkPipeline);
    PFN_vkCmdSetViewport(commandBuffer: VkCommandBuffer, firstViewport: u32, viewportCount: u32, pViewports: *const VkViewport);
    PFN_vkCmdSetScissor(commandBuffer: VkCommandBuffer, firstScissor: u32, scissorCount: u32, pScissors: *const VkRect2D);
    PFN_vkCmdSetLineWidth(commandBuffer: VkCommandBuffer, lineWidth: f32);
    PFN_vkCmdSetDepthBias(commandBuffer: VkCommandBuffer, depthBiasConstantFactor: f32, depthBiasClamp: f32, depthBiasSlopeFactor: f32);
    PFN_vkCmdSetBlendConstants(commandBuffer: VkCommandBuffer, blendConstants: *const [f32; 4]);
    PFN_vkCmdSetDepthBounds(commandBuffer: VkCommandBuffer, minDepthBounds: f32, maxDepthBounds: f32);
    PFN_vkCmdSetStencilCompareMask(commandBuffer: VkCommandBuffer, faceMask: VkStencilFaceFlags, compareMask: u32);
    PFN_vkCmdSetStencilWriteMask(commandBuffer: VkCommandBuffer, faceMask: VkStencilFaceFlags, writeMask: u32);
    PFN_vkCmdSetStencilReference(commandBuffer: VkCommandBuffer, faceMask: VkStencilFaceFlags, reference: u32);
    PFN_vkCmdBindDescriptorSets(commandBuffer: VkCommandBuffer, pipelineBindPoint: VkPipelineBindPoint, layout: VkPipelineLayout, firstSet: u32, descriptorSetCount: u32, pDescriptorSets: *const VkDescriptorSet, dynamicOffsetCount: u32, pDynamicOffsets: *const u32);
    PFN_vkCmdBindIndexBuffer(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, indexType: VkIndexType);
    PFN_vkCmdBindVertexBuffers(commandBuffer: VkCommandBuffer, firstBinding: u32, bindingCount: u32, pBuffers: *const VkBuffer, pOffsets: *const u64);
    PFN_vkCmdDraw(commandBuffer: VkCommandBuffer, vertexCount: u32, instanceCount: u32, firstVertex: u32, firstInstance: u32);
    PFN_vkCmdDrawIndexed(commandBuffer: VkCommandBuffer, indexCount: u32, instanceCount: u32, firstIndex: u32, vertexOffset: i32, firstInstance: u32);
    PFN_vkCmdDrawIndirect(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, drawCount: u32, stride: u32);
    PFN_vkCmdDrawIndexedIndirect(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, drawCount: u32, stride: u32);
    PFN_vkCmdDispatch(commandBuffer: VkCommandBuffer, groupCountX: u32, groupCountY: u32, groupCountZ: u32);
    PFN_vkCmdDispatchIndirect(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64);
    PFN_vkCmdCopyBuffer(commandBuffer: VkCommandBuffer, srcBuffer: VkBuffer, dstBuffer: VkBuffer, regionCount: u32, pRegions: *const VkBufferCopy);
    PFN_vkCmdCopyImage(commandBuffer: VkCommandBuffer, srcImage: VkImage, srcImageLayout: VkImageLayout, dstImage: VkImage, dstImageLayout: VkImageLayout, regionCount: u32, pRegions: *const VkImageCopy);
    PFN_vkCmdBlitImage(commandBuffer: VkCommandBuffer, srcImage: VkImage, srcImageLayout: VkImageLayout, dstImage: VkImage, dstImageLayout: VkImageLayout, regionCount: u32, pRegions: *const VkImageBlit, filter: VkFilter);
    PFN_vkCmdCopyBufferToImage(commandBuffer: VkCommandBuffer, srcBuffer: VkBuffer, dstImage: VkImage, dstImageLayout: VkImageLayout, regionCount: u32, pRegions: *const VkBufferImageCopy);
    PFN_vkCmdCopyImageToBuffer(commandBuffer: VkCommandBuffer, srcImage: VkImage, srcImageLayout: VkImageLayout, dstBuffer: VkBuffer, regionCount: u32, pRegions: *const VkBufferImageCopy);
    PFN_vkCmdUpdateBuffer(commandBuffer: VkCommandBuffer, dstBuffer: VkBuffer, dstOffset: u64, dataSize: u64, pData: *const c_void);
    PFN_vkCmdFillBuffer(commandBuffer: VkCommandBuffer, dstBuffer: VkBuffer, dstOffset: u64, size: u64, data: u32);
    PFN_vkCmdClearColorImage(commandBuffer: VkCommandBuffer, image: VkImage, imageLayout: VkImageLayout, pColor: *const VkClearColorValue, rangeCount: u32, pRanges: *const VkImageSubresourceRange);
    PFN_vkCmdClearDepthStencilImage(commandBuffer: VkCommandBuffer, image: VkImage, imageLayout: VkImageLayout, pDepthStencil: *const VkClearDepthStencilValue, rangeCount: u32, pRanges: *const VkImageSubresourceRange);
    PFN_vkCmdClearAttachments(commandBuffer: VkCommandBuffer, attachmentCount: u32, pAttachments: *const VkClearAttachment, rectCount: u32, pRects: *const VkClearRect);
    PFN_vkCmdResolveImage(commandBuffer: VkCommandBuffer, srcImage: VkImage, srcImageLayout: VkImageLayout, dstImage: VkImage, dstImageLayout: VkImageLayout, regionCount: u32, pRegions: *const VkImageResolve);
    PFN_vkCmdSetEvent(commandBuffer: VkCommandBuffer, event: VkEvent, stageMask: VkPipelineStageFlags);
    PFN_vkCmdResetEvent(commandBuffer: VkCommandBuffer, event: VkEvent, stageMask: VkPipelineStageFlags);
    PFN_vkCmdWaitEvents(commandBuffer: VkCommandBuffer, eventCount: u32, pEvents: *const VkEvent, srcStageMask: VkPipelineStageFlags, dstStageMask: VkPipelineStageFlags, memoryBarrierCount: u32, pMemoryBarriers: *const VkMemoryBarrier, bufferMemoryBarrierCount: u32, pBufferMemoryBarriers: *const VkBufferMemoryBarrier, imageMemoryBarrierCount: u32, pImageMemoryBarriers: *const VkImageMemoryBarrier);
    PFN_vkCmdPipelineBarrier(commandBuffer: VkCommandBuffer, srcStageMask: VkPipelineStageFlags, dstStageMask: VkPipelineStageFlags, dependencyFlags: VkDependencyFlags, memoryBarrierCount: u32, pMemoryBarriers: *const VkMemoryBarrier, bufferMemoryBarrierCount: u32, pBufferMemoryBarriers: *const VkBufferMemoryBarrier, imageMemoryBarrierCount: u32, pImageMemoryBarriers: *const VkImageMemoryBarrier);
    PFN_vkCmdBeginQuery(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, query: u32, flags: VkQueryControlFlags);
    PFN_vkCmdEndQuery(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, query: u32);
    PFN_vkCmdResetQueryPool(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, firstQuery: u32, queryCount: u32);
    PFN_vkCmdWriteTimestamp(commandBuffer: VkCommandBuffer, pipelineStage: VkPipelineStageFlagBits, queryPool: VkQueryPool, query: u32);
    PFN_vkCmdCopyQueryPoolResults(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, firstQuery: u32, queryCount: u32, dstBuffer: VkBuffer, dstOffset: u64, stride: u64, flags: VkQueryResultFlags);
    PFN_vkCmdPushConstants(commandBuffer: VkCommandBuffer, layout: VkPipelineLayout, stageFlags: VkShaderStageFlags, offset: u32, size: u32, pValues: *const c_void);
    PFN_vkCmdBeginRenderPass(commandBuffer: VkCommandBuffer, pRenderPassBegin: *const VkRenderPassBeginInfo, contents: VkSubpassContents);
    PFN_vkCmdNextSubpass(commandBuffer: VkCommandBuffer, contents: VkSubpassContents);
    PFN_vkCmdEndRenderPass(commandBuffer: VkCommandBuffer);
    PFN_vkCmdExecuteCommands(commandBuffer: VkCommandBuffer, commandBufferCount: u32, pCommandBuffers: *const VkCommandBuffer);
    PFN_vkDestroySurfaceKHR(instance: VkInstance, surface: VkSurfaceKHR, pAllocator: *const VkAllocationCallbacks);
    PFN_vkGetPhysicalDeviceSurfaceSupportKHR(physicalDevice: VkPhysicalDevice, queueFamilyIndex: u32, surface: VkSurfaceKHR, pSupported: *mut u32) -> VkResult;
    PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR(physicalDevice: VkPhysicalDevice, surface: VkSurfaceKHR, pSurfaceCapabilities: *mut VkSurfaceCapabilitiesKHR) -> VkResult;
    PFN_vkGetPhysicalDeviceSurfaceFormatsKHR(physicalDevice: VkPhysicalDevice, surface: VkSurfaceKHR, pSurfaceFormatCount: *mut u32, pSurfaceFormats: *mut VkSurfaceFormatKHR) -> VkResult;
    PFN_vkGetPhysicalDeviceSurfacePresentModesKHR(physicalDevice: VkPhysicalDevice, surface: VkSurfaceKHR, pPresentModeCount: *mut u32, pPresentModes: *mut VkPresentModeKHR) -> VkResult;
    PFN_vkCreateSwapchainKHR(device: VkDevice, pCreateInfo: *const VkSwapchainCreateInfoKHR, pAllocator: *const VkAllocationCallbacks, pSwapchain: *mut VkSwapchainKHR) -> VkResult;
    PFN_vkDestroySwapchainKHR(device: VkDevice, swapchain: VkSwapchainKHR, pAllocator: *const VkAllocationCallbacks);
    PFN_vkGetSwapchainImagesKHR(device: VkDevice, swapchain: VkSwapchainKHR, pSwapchainImageCount: *mut u32, pSwapchainImages: *mut VkImage) -> VkResult;
    PFN_vkAcquireNextImageKHR(device: VkDevice, swapchain: VkSwapchainKHR, timeout: u64, semaphore: VkSemaphore, fence: VkFence, pImageIndex: *mut u32) -> VkResult;
    PFN_vkQueuePresentKHR(queue: VkQueue, pPresentInfo: *const VkPresentInfoKHR) -> VkResult;
    PFN_vkCreateWaylandSurfaceKHR(instance: VkInstance, pCreateInfo: *const VkWaylandSurfaceCreateInfoKHR, pAllocator: *const VkAllocationCallbacks, pSurface: *mut VkSurfaceKHR) -> VkResult;
    PFN_vkGetPhysicalDeviceWaylandPresentationSupportKHR(physicalDevice: VkPhysicalDevice, queueFamilyIndex: u32, display: *mut c_void) -> u32;
    PFN_vkGetPhysicalDeviceFeatures2(physicalDevice: VkPhysicalDevice, pFeatures: *mut VkPhysicalDeviceFeatures2);
    PFN_vkGetPhysicalDeviceProperties2(physicalDevice: VkPhysicalDevice, pProperties: *mut VkPhysicalDeviceProperties2);
    PFN_vkGetPhysicalDeviceFormatProperties2(physicalDevice: VkPhysicalDevice, format: VkFormat, pFormatProperties: *mut VkFormatProperties2);
    PFN_vkGetPhysicalDeviceImageFormatProperties2(physicalDevice: VkPhysicalDevice, pImageFormatInfo: *const VkPhysicalDeviceImageFormatInfo2, pImageFormatProperties: *mut VkImageFormatProperties2) -> VkResult;
    PFN_vkGetPhysicalDeviceQueueFamilyProperties2(physicalDevice: VkPhysicalDevice, pQueueFamilyPropertyCount: *mut u32, pQueueFamilyProperties: *mut VkQueueFamilyProperties2);
    PFN_vkGetPhysicalDeviceMemoryProperties2(physicalDevice: VkPhysicalDevice, pMemoryProperties: *mut VkPhysicalDeviceMemoryProperties2);
    PFN_vkGetPhysicalDeviceSparseImageFormatProperties2(physicalDevice: VkPhysicalDevice, pFormatInfo: *const VkPhysicalDeviceSparseImageFormatInfo2, pPropertyCount: *mut u32, pProperties: *mut VkSparseImageFormatProperties2);
    PFN_vkTrimCommandPool(device: VkDevice, commandPool: VkCommandPool, flags: VkCommandPoolTrimFlags);
    PFN_vkGetPhysicalDeviceExternalBufferProperties(physicalDevice: VkPhysicalDevice, pExternalBufferInfo: *const VkPhysicalDeviceExternalBufferInfo, pExternalBufferProperties: *mut VkExternalBufferProperties);
    PFN_vkGetMemoryFdKHR(device: VkDevice, pGetFdInfo: *const VkMemoryGetFdInfoKHR, pFd: *mut i32) -> VkResult;
    PFN_vkGetMemoryFdPropertiesKHR(device: VkDevice, handleType: VkExternalMemoryHandleTypeFlagBits, fd: i32, pMemoryFdProperties: *mut VkMemoryFdPropertiesKHR) -> VkResult;
    PFN_vkGetPhysicalDeviceExternalSemaphoreProperties(physicalDevice: VkPhysicalDevice, pExternalSemaphoreInfo: *const VkPhysicalDeviceExternalSemaphoreInfo, pExternalSemaphoreProperties: *mut VkExternalSemaphoreProperties);
    PFN_vkGetSemaphoreFdKHR(device: VkDevice, pGetFdInfo: *const VkSemaphoreGetFdInfoKHR, pFd: *mut i32) -> VkResult;
    PFN_vkImportSemaphoreFdKHR(device: VkDevice, pImportSemaphoreFdInfo: *const VkImportSemaphoreFdInfoKHR) -> VkResult;
    PFN_vkGetPhysicalDeviceExternalFenceProperties(physicalDevice: VkPhysicalDevice, pExternalFenceInfo: *const VkPhysicalDeviceExternalFenceInfo, pExternalFenceProperties: *mut VkExternalFenceProperties);
    PFN_vkEnumeratePhysicalDeviceGroups(instance: VkInstance, pPhysicalDeviceGroupCount: *mut u32, pPhysicalDeviceGroupProperties: *mut VkPhysicalDeviceGroupProperties) -> VkResult;
    PFN_vkGetDeviceGroupPeerMemoryFeatures(device: VkDevice, heapIndex: u32, localDeviceIndex: u32, remoteDeviceIndex: u32, pPeerMemoryFeatures: *mut VkPeerMemoryFeatureFlags);
    PFN_vkBindBufferMemory2(device: VkDevice, bindInfoCount: u32, pBindInfos: *const VkBindBufferMemoryInfo) -> VkResult;
    PFN_vkBindImageMemory2(device: VkDevice, bindInfoCount: u32, pBindInfos: *const VkBindImageMemoryInfo) -> VkResult;
    PFN_vkCmdSetDeviceMask(commandBuffer: VkCommandBuffer, deviceMask: u32);
    PFN_vkGetDeviceGroupPresentCapabilitiesKHR(device: VkDevice, pDeviceGroupPresentCapabilities: *mut VkDeviceGroupPresentCapabilitiesKHR) -> VkResult;
    PFN_vkGetDeviceGroupSurfacePresentModesKHR(device: VkDevice, surface: VkSurfaceKHR, pModes: *mut VkDeviceGroupPresentModeFlagsKHR) -> VkResult;
    PFN_vkAcquireNextImage2KHR(device: VkDevice, pAcquireInfo: *const VkAcquireNextImageInfoKHR, pImageIndex: *mut u32) -> VkResult;
    PFN_vkCmdDispatchBase(commandBuffer: VkCommandBuffer, baseGroupX: u32, baseGroupY: u32, baseGroupZ: u32, groupCountX: u32, groupCountY: u32, groupCountZ: u32);
    PFN_vkGetPhysicalDevicePresentRectanglesKHR(physicalDevice: VkPhysicalDevice, surface: VkSurfaceKHR, pRectCount: *mut u32, pRects: *mut VkRect2D) -> VkResult;
    PFN_vkCreateDescriptorUpdateTemplate(device: VkDevice, pCreateInfo: *const VkDescriptorUpdateTemplateCreateInfo, pAllocator: *const VkAllocationCallbacks, pDescriptorUpdateTemplate: *mut VkDescriptorUpdateTemplate) -> VkResult;
    PFN_vkDestroyDescriptorUpdateTemplate(device: VkDevice, descriptorUpdateTemplate: VkDescriptorUpdateTemplate, pAllocator: *const VkAllocationCallbacks);
    PFN_vkUpdateDescriptorSetWithTemplate(device: VkDevice, descriptorSet: VkDescriptorSet, descriptorUpdateTemplate: VkDescriptorUpdateTemplate, pData: *const c_void);
    PFN_vkGetBufferMemoryRequirements2(device: VkDevice, pInfo: *const VkBufferMemoryRequirementsInfo2, pMemoryRequirements: *mut VkMemoryRequirements2);
    PFN_vkGetImageMemoryRequirements2(device: VkDevice, pInfo: *const VkImageMemoryRequirementsInfo2, pMemoryRequirements: *mut VkMemoryRequirements2);
    PFN_vkGetImageSparseMemoryRequirements2(device: VkDevice, pInfo: *const VkImageSparseMemoryRequirementsInfo2, pSparseMemoryRequirementCount: *mut u32, pSparseMemoryRequirements: *mut VkSparseImageMemoryRequirements2);
    PFN_vkGetDeviceBufferMemoryRequirements(device: VkDevice, pInfo: *const VkDeviceBufferMemoryRequirements, pMemoryRequirements: *mut VkMemoryRequirements2);
    PFN_vkGetDeviceImageMemoryRequirements(device: VkDevice, pInfo: *const VkDeviceImageMemoryRequirements, pMemoryRequirements: *mut VkMemoryRequirements2);
    PFN_vkGetDeviceImageSparseMemoryRequirements(device: VkDevice, pInfo: *const VkDeviceImageMemoryRequirements, pSparseMemoryRequirementCount: *mut u32, pSparseMemoryRequirements: *mut VkSparseImageMemoryRequirements2);
    PFN_vkCreateSamplerYcbcrConversion(device: VkDevice, pCreateInfo: *const VkSamplerYcbcrConversionCreateInfo, pAllocator: *const VkAllocationCallbacks, pYcbcrConversion: *mut VkSamplerYcbcrConversion) -> VkResult;
    PFN_vkDestroySamplerYcbcrConversion(device: VkDevice, ycbcrConversion: VkSamplerYcbcrConversion, pAllocator: *const VkAllocationCallbacks);
    PFN_vkGetDeviceQueue2(device: VkDevice, pQueueInfo: *const VkDeviceQueueInfo2, pQueue: *mut VkQueue);
    PFN_vkGetDescriptorSetLayoutSupport(device: VkDevice, pCreateInfo: *const VkDescriptorSetLayoutCreateInfo, pSupport: *mut VkDescriptorSetLayoutSupport);
    PFN_vkCreateRenderPass2(device: VkDevice, pCreateInfo: *const VkRenderPassCreateInfo2, pAllocator: *const VkAllocationCallbacks, pRenderPass: *mut VkRenderPass) -> VkResult;
    PFN_vkCmdBeginRenderPass2(commandBuffer: VkCommandBuffer, pRenderPassBegin: *const VkRenderPassBeginInfo, pSubpassBeginInfo: *const VkSubpassBeginInfo);
    PFN_vkCmdNextSubpass2(commandBuffer: VkCommandBuffer, pSubpassBeginInfo: *const VkSubpassBeginInfo, pSubpassEndInfo: *const VkSubpassEndInfo);
    PFN_vkCmdEndRenderPass2(commandBuffer: VkCommandBuffer, pSubpassEndInfo: *const VkSubpassEndInfo);
    PFN_vkGetSemaphoreCounterValue(device: VkDevice, semaphore: VkSemaphore, pValue: *mut u64) -> VkResult;
    PFN_vkWaitSemaphores(device: VkDevice, pWaitInfo: *const VkSemaphoreWaitInfo, timeout: u64) -> VkResult;
    PFN_vkSignalSemaphore(device: VkDevice, pSignalInfo: *const VkSemaphoreSignalInfo) -> VkResult;
    PFN_vkCmdDrawIndirectCount(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, countBuffer: VkBuffer, countBufferOffset: u64, maxDrawCount: u32, stride: u32);
    PFN_vkCmdDrawIndexedIndirectCount(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, countBuffer: VkBuffer, countBufferOffset: u64, maxDrawCount: u32, stride: u32);
    PFN_vkCmdBindTransformFeedbackBuffersEXT(commandBuffer: VkCommandBuffer, firstBinding: u32, bindingCount: u32, pBuffers: *const VkBuffer, pOffsets: *const u64, pSizes: *const u64);
    PFN_vkCmdBeginTransformFeedbackEXT(commandBuffer: VkCommandBuffer, firstCounterBuffer: u32, counterBufferCount: u32, pCounterBuffers: *const VkBuffer, pCounterBufferOffsets: *const u64);
    PFN_vkCmdEndTransformFeedbackEXT(commandBuffer: VkCommandBuffer, firstCounterBuffer: u32, counterBufferCount: u32, pCounterBuffers: *const VkBuffer, pCounterBufferOffsets: *const u64);
    PFN_vkCmdBeginQueryIndexedEXT(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, query: u32, flags: VkQueryControlFlags, index: u32);
    PFN_vkCmdEndQueryIndexedEXT(commandBuffer: VkCommandBuffer, queryPool: VkQueryPool, query: u32, index: u32);
    PFN_vkCmdDrawIndirectByteCountEXT(commandBuffer: VkCommandBuffer, instanceCount: u32, firstInstance: u32, counterBuffer: VkBuffer, counterBufferOffset: u64, counterOffset: u32, vertexStride: u32);
    PFN_vkGetImageDrmFormatModifierPropertiesEXT(device: VkDevice, image: VkImage, pProperties: *mut VkImageDrmFormatModifierPropertiesEXT) -> VkResult;
    PFN_vkGetBufferOpaqueCaptureAddress(device: VkDevice, pInfo: *const VkBufferDeviceAddressInfo) -> u64;
    PFN_vkGetBufferDeviceAddress(device: VkDevice, pInfo: *const VkBufferDeviceAddressInfo) -> u64;
    PFN_vkGetDeviceMemoryOpaqueCaptureAddress(device: VkDevice, pInfo: *const VkDeviceMemoryOpaqueCaptureAddressInfo) -> u64;
    PFN_vkGetPhysicalDeviceToolProperties(physicalDevice: VkPhysicalDevice, pToolCount: *mut u32, pToolProperties: *mut VkPhysicalDeviceToolProperties) -> VkResult;
    PFN_vkCmdSetCullMode(commandBuffer: VkCommandBuffer, cullMode: VkCullModeFlags);
    PFN_vkCmdSetFrontFace(commandBuffer: VkCommandBuffer, frontFace: VkFrontFace);
    PFN_vkCmdSetPrimitiveTopology(commandBuffer: VkCommandBuffer, primitiveTopology: VkPrimitiveTopology);
    PFN_vkCmdSetViewportWithCount(commandBuffer: VkCommandBuffer, viewportCount: u32, pViewports: *const VkViewport);
    PFN_vkCmdSetScissorWithCount(commandBuffer: VkCommandBuffer, scissorCount: u32, pScissors: *const VkRect2D);
    PFN_vkCmdBindIndexBuffer2(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, size: u64, indexType: VkIndexType);
    PFN_vkCmdBindVertexBuffers2(commandBuffer: VkCommandBuffer, firstBinding: u32, bindingCount: u32, pBuffers: *const VkBuffer, pOffsets: *const u64, pSizes: *const u64, pStrides: *const u64);
    PFN_vkCmdSetDepthTestEnable(commandBuffer: VkCommandBuffer, depthTestEnable: u32);
    PFN_vkCmdSetDepthWriteEnable(commandBuffer: VkCommandBuffer, depthWriteEnable: u32);
    PFN_vkCmdSetDepthCompareOp(commandBuffer: VkCommandBuffer, depthCompareOp: VkCompareOp);
    PFN_vkCmdSetDepthBoundsTestEnable(commandBuffer: VkCommandBuffer, depthBoundsTestEnable: u32);
    PFN_vkCmdSetStencilTestEnable(commandBuffer: VkCommandBuffer, stencilTestEnable: u32);
    PFN_vkCmdSetStencilOp(commandBuffer: VkCommandBuffer, faceMask: VkStencilFaceFlags, failOp: VkStencilOp, passOp: VkStencilOp, depthFailOp: VkStencilOp, compareOp: VkCompareOp);
    PFN_vkCmdSetRasterizerDiscardEnable(commandBuffer: VkCommandBuffer, rasterizerDiscardEnable: u32);
    PFN_vkCmdSetDepthBiasEnable(commandBuffer: VkCommandBuffer, depthBiasEnable: u32);
    PFN_vkCmdSetPrimitiveRestartEnable(commandBuffer: VkCommandBuffer, primitiveRestartEnable: u32);
    PFN_vkCreatePrivateDataSlot(device: VkDevice, pCreateInfo: *const VkPrivateDataSlotCreateInfo, pAllocator: *const VkAllocationCallbacks, pPrivateDataSlot: *mut VkPrivateDataSlot) -> VkResult;
    PFN_vkDestroyPrivateDataSlot(device: VkDevice, privateDataSlot: VkPrivateDataSlot, pAllocator: *const VkAllocationCallbacks);
    PFN_vkSetPrivateData(device: VkDevice, objectType: VkObjectType, objectHandle: u64, privateDataSlot: VkPrivateDataSlot, data: u64) -> VkResult;
    PFN_vkGetPrivateData(device: VkDevice, objectType: VkObjectType, objectHandle: u64, privateDataSlot: VkPrivateDataSlot, pData: *mut u64);
    PFN_vkCmdCopyBuffer2(commandBuffer: VkCommandBuffer, pCopyBufferInfo: *const VkCopyBufferInfo2);
    PFN_vkCmdCopyImage2(commandBuffer: VkCommandBuffer, pCopyImageInfo: *const VkCopyImageInfo2);
    PFN_vkCmdBlitImage2(commandBuffer: VkCommandBuffer, pBlitImageInfo: *const VkBlitImageInfo2);
    PFN_vkCmdCopyBufferToImage2(commandBuffer: VkCommandBuffer, pCopyBufferToImageInfo: *const VkCopyBufferToImageInfo2);
    PFN_vkCmdCopyImageToBuffer2(commandBuffer: VkCommandBuffer, pCopyImageToBufferInfo: *const VkCopyImageToBufferInfo2);
    PFN_vkCmdResolveImage2(commandBuffer: VkCommandBuffer, pResolveImageInfo: *const VkResolveImageInfo2);
    PFN_vkCmdSetEvent2(commandBuffer: VkCommandBuffer, event: VkEvent, pDependencyInfo: *const VkDependencyInfo);
    PFN_vkCmdResetEvent2(commandBuffer: VkCommandBuffer, event: VkEvent, stageMask: VkPipelineStageFlags2);
    PFN_vkCmdWaitEvents2(commandBuffer: VkCommandBuffer, eventCount: u32, pEvents: *const VkEvent, pDependencyInfos: *const VkDependencyInfo);
    PFN_vkCmdPipelineBarrier2(commandBuffer: VkCommandBuffer, pDependencyInfo: *const VkDependencyInfo);
    PFN_vkQueueSubmit2(queue: VkQueue, submitCount: u32, pSubmits: *const VkSubmitInfo2, fence: VkFence) -> VkResult;
    PFN_vkCmdWriteTimestamp2(commandBuffer: VkCommandBuffer, stage: VkPipelineStageFlags2, queryPool: VkQueryPool, query: u32);
    PFN_vkGetPhysicalDeviceVideoCapabilitiesKHR(physicalDevice: VkPhysicalDevice, pVideoProfile: *const VkVideoProfileInfoKHR, pCapabilities: *mut VkVideoCapabilitiesKHR) -> VkResult;
    PFN_vkGetPhysicalDeviceVideoFormatPropertiesKHR(physicalDevice: VkPhysicalDevice, pVideoFormatInfo: *const VkPhysicalDeviceVideoFormatInfoKHR, pVideoFormatPropertyCount: *mut u32, pVideoFormatProperties: *mut VkVideoFormatPropertiesKHR) -> VkResult;
    PFN_vkCreateVideoSessionKHR(device: VkDevice, pCreateInfo: *const VkVideoSessionCreateInfoKHR, pAllocator: *const VkAllocationCallbacks, pVideoSession: *mut VkVideoSessionKHR) -> VkResult;
    PFN_vkDestroyVideoSessionKHR(device: VkDevice, videoSession: VkVideoSessionKHR, pAllocator: *const VkAllocationCallbacks);
    PFN_vkCreateVideoSessionParametersKHR(device: VkDevice, pCreateInfo: *const VkVideoSessionParametersCreateInfoKHR, pAllocator: *const VkAllocationCallbacks, pVideoSessionParameters: *mut VkVideoSessionParametersKHR) -> VkResult;
    PFN_vkUpdateVideoSessionParametersKHR(device: VkDevice, videoSessionParameters: VkVideoSessionParametersKHR, pUpdateInfo: *const VkVideoSessionParametersUpdateInfoKHR) -> VkResult;
    PFN_vkDestroyVideoSessionParametersKHR(device: VkDevice, videoSessionParameters: VkVideoSessionParametersKHR, pAllocator: *const VkAllocationCallbacks);
    PFN_vkGetVideoSessionMemoryRequirementsKHR(device: VkDevice, videoSession: VkVideoSessionKHR, pMemoryRequirementsCount: *mut u32, pMemoryRequirements: *mut VkVideoSessionMemoryRequirementsKHR) -> VkResult;
    PFN_vkBindVideoSessionMemoryKHR(device: VkDevice, videoSession: VkVideoSessionKHR, bindSessionMemoryInfoCount: u32, pBindSessionMemoryInfos: *const VkBindVideoSessionMemoryInfoKHR) -> VkResult;
    PFN_vkCmdDecodeVideoKHR(commandBuffer: VkCommandBuffer, pDecodeInfo: *const VkVideoDecodeInfoKHR);
    PFN_vkCmdBeginVideoCodingKHR(commandBuffer: VkCommandBuffer, pBeginInfo: *const VkVideoBeginCodingInfoKHR);
    PFN_vkCmdControlVideoCodingKHR(commandBuffer: VkCommandBuffer, pCodingControlInfo: *const VkVideoCodingControlInfoKHR);
    PFN_vkCmdEndVideoCodingKHR(commandBuffer: VkCommandBuffer, pEndCodingInfo: *const VkVideoEndCodingInfoKHR);
    PFN_vkCmdBeginRendering(commandBuffer: VkCommandBuffer, pRenderingInfo: *const VkRenderingInfo);
    PFN_vkCmdEndRendering(commandBuffer: VkCommandBuffer);
    PFN_vkGetImageSubresourceLayout2(device: VkDevice, image: VkImage, pSubresource: *const VkImageSubresource2, pLayout: *mut VkSubresourceLayout2);
    PFN_vkGetDeviceImageSubresourceLayout(device: VkDevice, pInfo: *const VkDeviceImageSubresourceInfo, pLayout: *mut VkSubresourceLayout2);
    PFN_vkGetPhysicalDeviceCooperativeMatrixPropertiesKHR(physicalDevice: VkPhysicalDevice, pPropertyCount: *mut u32, pProperties: *mut VkCooperativeMatrixPropertiesKHR) -> VkResult;
    PFN_vkGetRenderingAreaGranularityKHR(device: VkDevice, pRenderingAreaInfo: *const VkRenderingAreaInfo, pGranularity: *mut VkExtent2D);
    PFN_vkGetPhysicalDeviceFeatures2KHR(physicalDevice: VkPhysicalDevice, pFeatures: *mut VkPhysicalDeviceFeatures2);
    PFN_vkGetPhysicalDeviceProperties2KHR(physicalDevice: VkPhysicalDevice, pProperties: *mut VkPhysicalDeviceProperties2);
    PFN_vkGetPhysicalDeviceFormatProperties2KHR(physicalDevice: VkPhysicalDevice, format: VkFormat, pFormatProperties: *mut VkFormatProperties2);
    PFN_vkGetPhysicalDeviceImageFormatProperties2KHR(physicalDevice: VkPhysicalDevice, pImageFormatInfo: *const VkPhysicalDeviceImageFormatInfo2, pImageFormatProperties: *mut VkImageFormatProperties2) -> VkResult;
    PFN_vkGetPhysicalDeviceQueueFamilyProperties2KHR(physicalDevice: VkPhysicalDevice, pQueueFamilyPropertyCount: *mut u32, pQueueFamilyProperties: *mut VkQueueFamilyProperties2);
    PFN_vkGetPhysicalDeviceMemoryProperties2KHR(physicalDevice: VkPhysicalDevice, pMemoryProperties: *mut VkPhysicalDeviceMemoryProperties2);
    PFN_vkGetPhysicalDeviceSparseImageFormatProperties2KHR(physicalDevice: VkPhysicalDevice, pFormatInfo: *const VkPhysicalDeviceSparseImageFormatInfo2, pPropertyCount: *mut u32, pProperties: *mut VkSparseImageFormatProperties2);
    PFN_vkTrimCommandPoolKHR(device: VkDevice, commandPool: VkCommandPool, flags: VkCommandPoolTrimFlags);
    PFN_vkGetPhysicalDeviceExternalBufferPropertiesKHR(physicalDevice: VkPhysicalDevice, pExternalBufferInfo: *const VkPhysicalDeviceExternalBufferInfo, pExternalBufferProperties: *mut VkExternalBufferProperties);
    PFN_vkGetPhysicalDeviceExternalSemaphorePropertiesKHR(physicalDevice: VkPhysicalDevice, pExternalSemaphoreInfo: *const VkPhysicalDeviceExternalSemaphoreInfo, pExternalSemaphoreProperties: *mut VkExternalSemaphoreProperties);
    PFN_vkGetPhysicalDeviceExternalFencePropertiesKHR(physicalDevice: VkPhysicalDevice, pExternalFenceInfo: *const VkPhysicalDeviceExternalFenceInfo, pExternalFenceProperties: *mut VkExternalFenceProperties);
    PFN_vkEnumeratePhysicalDeviceGroupsKHR(instance: VkInstance, pPhysicalDeviceGroupCount: *mut u32, pPhysicalDeviceGroupProperties: *mut VkPhysicalDeviceGroupProperties) -> VkResult;
    PFN_vkBindBufferMemory2KHR(device: VkDevice, bindInfoCount: u32, pBindInfos: *const VkBindBufferMemoryInfo) -> VkResult;
    PFN_vkBindImageMemory2KHR(device: VkDevice, bindInfoCount: u32, pBindInfos: *const VkBindImageMemoryInfo) -> VkResult;
    PFN_vkCreateDescriptorUpdateTemplateKHR(device: VkDevice, pCreateInfo: *const VkDescriptorUpdateTemplateCreateInfo, pAllocator: *const VkAllocationCallbacks, pDescriptorUpdateTemplate: *mut VkDescriptorUpdateTemplate) -> VkResult;
    PFN_vkDestroyDescriptorUpdateTemplateKHR(device: VkDevice, descriptorUpdateTemplate: VkDescriptorUpdateTemplate, pAllocator: *const VkAllocationCallbacks);
    PFN_vkUpdateDescriptorSetWithTemplateKHR(device: VkDevice, descriptorSet: VkDescriptorSet, descriptorUpdateTemplate: VkDescriptorUpdateTemplate, pData: *const c_void);
    PFN_vkGetBufferMemoryRequirements2KHR(device: VkDevice, pInfo: *const VkBufferMemoryRequirementsInfo2, pMemoryRequirements: *mut VkMemoryRequirements2);
    PFN_vkGetImageMemoryRequirements2KHR(device: VkDevice, pInfo: *const VkImageMemoryRequirementsInfo2, pMemoryRequirements: *mut VkMemoryRequirements2);
    PFN_vkGetImageSparseMemoryRequirements2KHR(device: VkDevice, pInfo: *const VkImageSparseMemoryRequirementsInfo2, pSparseMemoryRequirementCount: *mut u32, pSparseMemoryRequirements: *mut VkSparseImageMemoryRequirements2);
    PFN_vkGetDescriptorSetLayoutSupportKHR(device: VkDevice, pCreateInfo: *const VkDescriptorSetLayoutCreateInfo, pSupport: *mut VkDescriptorSetLayoutSupport);
    PFN_vkCreateRenderPass2KHR(device: VkDevice, pCreateInfo: *const VkRenderPassCreateInfo2, pAllocator: *const VkAllocationCallbacks, pRenderPass: *mut VkRenderPass) -> VkResult;
    PFN_vkCmdBeginRenderPass2KHR(commandBuffer: VkCommandBuffer, pRenderPassBegin: *const VkRenderPassBeginInfo, pSubpassBeginInfo: *const VkSubpassBeginInfo);
    PFN_vkCmdNextSubpass2KHR(commandBuffer: VkCommandBuffer, pSubpassBeginInfo: *const VkSubpassBeginInfo, pSubpassEndInfo: *const VkSubpassEndInfo);
    PFN_vkCmdEndRenderPass2KHR(commandBuffer: VkCommandBuffer, pSubpassEndInfo: *const VkSubpassEndInfo);
    PFN_vkGetSemaphoreCounterValueKHR(device: VkDevice, semaphore: VkSemaphore, pValue: *mut u64) -> VkResult;
    PFN_vkWaitSemaphoresKHR(device: VkDevice, pWaitInfo: *const VkSemaphoreWaitInfo, timeout: u64) -> VkResult;
    PFN_vkSignalSemaphoreKHR(device: VkDevice, pSignalInfo: *const VkSemaphoreSignalInfo) -> VkResult;
    PFN_vkCmdSetLineStippleEXT(commandBuffer: VkCommandBuffer, lineStippleFactor: u32, lineStipplePattern: u16);
    PFN_vkCmdSetCullModeEXT(commandBuffer: VkCommandBuffer, cullMode: VkCullModeFlags);
    PFN_vkCmdSetFrontFaceEXT(commandBuffer: VkCommandBuffer, frontFace: VkFrontFace);
    PFN_vkCmdSetPrimitiveTopologyEXT(commandBuffer: VkCommandBuffer, primitiveTopology: VkPrimitiveTopology);
    PFN_vkCmdSetViewportWithCountEXT(commandBuffer: VkCommandBuffer, viewportCount: u32, pViewports: *const VkViewport);
    PFN_vkCmdSetScissorWithCountEXT(commandBuffer: VkCommandBuffer, scissorCount: u32, pScissors: *const VkRect2D);
    PFN_vkCmdBindIndexBuffer2KHR(commandBuffer: VkCommandBuffer, buffer: VkBuffer, offset: u64, size: u64, indexType: VkIndexType);
    PFN_vkCmdBindVertexBuffers2EXT(commandBuffer: VkCommandBuffer, firstBinding: u32, bindingCount: u32, pBuffers: *const VkBuffer, pOffsets: *const u64, pSizes: *const u64, pStrides: *const u64);
    PFN_vkCmdSetDepthTestEnableEXT(commandBuffer: VkCommandBuffer, depthTestEnable: u32);
    PFN_vkCmdSetDepthWriteEnableEXT(commandBuffer: VkCommandBuffer, depthWriteEnable: u32);
    PFN_vkCmdSetDepthCompareOpEXT(commandBuffer: VkCommandBuffer, depthCompareOp: VkCompareOp);
    PFN_vkCmdSetDepthBoundsTestEnableEXT(commandBuffer: VkCommandBuffer, depthBoundsTestEnable: u32);
    PFN_vkCmdSetStencilTestEnableEXT(commandBuffer: VkCommandBuffer, stencilTestEnable: u32);
    PFN_vkCmdSetStencilOpEXT(commandBuffer: VkCommandBuffer, faceMask: VkStencilFaceFlags, failOp: VkStencilOp, passOp: VkStencilOp, depthFailOp: VkStencilOp, compareOp: VkCompareOp);
    PFN_vkCreatePrivateDataSlotEXT(device: VkDevice, pCreateInfo: *const VkPrivateDataSlotCreateInfo, pAllocator: *const VkAllocationCallbacks, pPrivateDataSlot: *mut VkPrivateDataSlot) -> VkResult;
    PFN_vkDestroyPrivateDataSlotEXT(device: VkDevice, privateDataSlot: VkPrivateDataSlot, pAllocator: *const VkAllocationCallbacks);
    PFN_vkSetPrivateDataEXT(device: VkDevice, objectType: VkObjectType, objectHandle: u64, privateDataSlot: VkPrivateDataSlot, data: u64) -> VkResult;
    PFN_vkGetPrivateDataEXT(device: VkDevice, objectType: VkObjectType, objectHandle: u64, privateDataSlot: VkPrivateDataSlot, pData: *mut u64);
    PFN_vkCmdSetEvent2KHR(commandBuffer: VkCommandBuffer, event: VkEvent, pDependencyInfo: *const VkDependencyInfo);
    PFN_vkCmdResetEvent2KHR(commandBuffer: VkCommandBuffer, event: VkEvent, stageMask: VkPipelineStageFlags2);
    PFN_vkCmdWaitEvents2KHR(commandBuffer: VkCommandBuffer, eventCount: u32, pEvents: *const VkEvent, pDependencyInfos: *const VkDependencyInfo);
    PFN_vkCmdPipelineBarrier2KHR(commandBuffer: VkCommandBuffer, pDependencyInfo: *const VkDependencyInfo);
    PFN_vkQueueSubmit2KHR(queue: VkQueue, submitCount: u32, pSubmits: *const VkSubmitInfo2, fence: VkFence) -> VkResult;
    PFN_vkCmdWriteTimestamp2KHR(commandBuffer: VkCommandBuffer, stage: VkPipelineStageFlags2, queryPool: VkQueryPool, query: u32);
    PFN_vkCmdBeginRenderingKHR(commandBuffer: VkCommandBuffer, pRenderingInfo: *const VkRenderingInfo);
    PFN_vkCmdEndRenderingKHR(commandBuffer: VkCommandBuffer);
    PFN_vkGetImageSubresourceLayout2KHR(device: VkDevice, image: VkImage, pSubresource: *const VkImageSubresource2, pLayout: *mut VkSubresourceLayout2);
    PFN_vkGetImageSubresourceLayout2EXT(device: VkDevice, image: VkImage, pSubresource: *const VkImageSubresource2, pLayout: *mut VkSubresourceLayout2);
    PFN_vkGetDeviceImageSubresourceLayoutKHR(device: VkDevice, pInfo: *const VkDeviceImageSubresourceInfo, pLayout: *mut VkSubresourceLayout2);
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

/// Each command in `REQUIRES` that is another by an older name, and that
/// one, in order.
pub const ALIASES: &[(&str, &str)] = &[
    ("vkBindBufferMemory2KHR", "vkBindBufferMemory2"),
    ("vkBindImageMemory2KHR", "vkBindImageMemory2"),
    ("vkCmdBeginRenderPass2KHR", "vkCmdBeginRenderPass2"),
    ("vkCmdBeginRenderingKHR", "vkCmdBeginRendering"),
    ("vkCmdBindIndexBuffer2KHR", "vkCmdBindIndexBuffer2"),
    ("vkCmdBindVertexBuffers2EXT", "vkCmdBindVertexBuffers2"),
    ("vkCmdEndRenderPass2KHR", "vkCmdEndRenderPass2"),
    ("vkCmdEndRenderingKHR", "vkCmdEndRendering"),
    ("vkCmdNextSubpass2KHR", "vkCmdNextSubpass2"),
    ("vkCmdPipelineBarrier2KHR", "vkCmdPipelineBarrier2"),
    ("vkCmdPushDescriptorSetWithTemplateKHR", "vkCmdPushDescriptorSetWithTemplate"),
    ("vkCmdResetEvent2KHR", "vkCmdResetEvent2"),
    ("vkCmdSetCullModeEXT", "vkCmdSetCullMode"),
    ("vkCmdSetDepthBoundsTestEnableEXT", "vkCmdSetDepthBoundsTestEnable"),
    ("vkCmdSetDepthCompareOpEXT", "vkCmdSetDepthCompareOp"),
    ("vkCmdSetDepthTestEnableEXT", "vkCmdSetDepthTestEnable"),
    ("vkCmdSetDepthWriteEnableEXT", "vkCmdSetDepthWriteEnable"),
    ("vkCmdSetEvent2KHR", "vkCmdSetEvent2"),
    ("vkCmdSetFrontFaceEXT", "vkCmdSetFrontFace"),
    ("vkCmdSetLineStippleEXT", "vkCmdSetLineStipple"),
    ("vkCmdSetPrimitiveTopologyEXT", "vkCmdSetPrimitiveTopology"),
    ("vkCmdSetScissorWithCountEXT", "vkCmdSetScissorWithCount"),
    ("vkCmdSetStencilOpEXT", "vkCmdSetStencilOp"),
    ("vkCmdSetStencilTestEnableEXT", "vkCmdSetStencilTestEnable"),
    ("vkCmdSetViewportWithCountEXT", "vkCmdSetViewportWithCount"),
    ("vkCmdWaitEvents2KHR", "vkCmdWaitEvents2"),
    ("vkCmdWriteTimestamp2KHR", "vkCmdWriteTimestamp2"),
    ("vkCreateDescriptorUpdateTemplateKHR", "vkCreateDescriptorUpdateTemplate"),
    ("vkCreatePrivateDataSlotEXT", "vkCreatePrivateDataSlot"),
    ("vkCreateRenderPass2KHR", "vkCreateRenderPass2"),
    ("vkDestroyDescriptorUpdateTemplateKHR", "vkDestroyDescriptorUpdateTemplate"),
    ("vkDestroyPrivateDataSlotEXT", "vkDestroyPrivateDataSlot"),
    ("vkGetBufferMemoryRequirements2KHR", "vkGetBufferMemoryRequirements2"),
    ("vkGetDescriptorSetLayoutSupportKHR", "vkGetDescriptorSetLayoutSupport"),
    ("vkGetDeviceImageSubresourceLayoutKHR", "vkGetDeviceImageSubresourceLayout"),
    ("vkGetImageMemoryRequirements2KHR", "vkGetImageMemoryRequirements2"),
    ("vkGetImageSparseMemoryRequirements2KHR", "vkGetImageSparseMemoryRequirements2"),
    ("vkGetImageSubresourceLayout2KHR", "vkGetImageSubresourceLayout2"),
    ("vkGetPhysicalDeviceExternalBufferPropertiesKHR", "vkGetPhysicalDeviceExternalBufferProperties"),
    ("vkGetPhysicalDeviceExternalSemaphorePropertiesKHR", "vkGetPhysicalDeviceExternalSemaphoreProperties"),
    ("vkGetPhysicalDeviceFeatures2KHR", "vkGetPhysicalDeviceFeatures2"),
    ("vkGetPhysicalDeviceFormatProperties2KHR", "vkGetPhysicalDeviceFormatProperties2"),
    ("vkGetPhysicalDeviceImageFormatProperties2KHR", "vkGetPhysicalDeviceImageFormatProperties2"),
    ("vkGetPhysicalDeviceMemoryProperties2KHR", "vkGetPhysicalDeviceMemoryProperties2"),
    ("vkGetPhysicalDeviceProperties2KHR", "vkGetPhysicalDeviceProperties2"),
    ("vkGetPhysicalDeviceQueueFamilyProperties2KHR", "vkGetPhysicalDeviceQueueFamilyProperties2"),
    ("vkGetPhysicalDeviceSparseImageFormatProperties2KHR", "vkGetPhysicalDeviceSparseImageFormatProperties2"),
    ("vkGetPrivateDataEXT", "vkGetPrivateData"),
    ("vkGetRenderingAreaGranularityKHR", "vkGetRenderingAreaGranularity"),
    ("vkGetSemaphoreCounterValueKHR", "vkGetSemaphoreCounterValue"),
    ("vkQueueSubmit2KHR", "vkQueueSubmit2"),
    ("vkSetPrivateDataEXT", "vkSetPrivateData"),
    ("vkSignalSemaphoreKHR", "vkSignalSemaphore"),
    ("vkTrimCommandPoolKHR", "vkTrimCommandPool"),
    ("vkUpdateDescriptorSetWithTemplateKHR", "vkUpdateDescriptorSetWithTemplate"),
    ("vkWaitSemaphoresKHR", "vkWaitSemaphores"),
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
    ("VK_EXT_shader_float8", "VK_KHR_get_physical_device_properties2,VK_VERSION_1_1"),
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
    Mandate { by: "VK_EXT_shader_float8", when: &[], any: &[F::shaderFloat8] },
    Mandate { by: "VK_KHR_robustness2", when: &[], any: &[F::robustBufferAccess2, F::robustImageAccess2, F::nullDescriptor] },
];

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
