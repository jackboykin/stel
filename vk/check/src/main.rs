use core::ffi::{CStr, c_char, c_void};
use std::process::ExitCode;
use std::ptr::{null, null_mut};

use stel_vk_defs::{
    PFN_vkAllocateCommandBuffers, PFN_vkAllocateDescriptorSets, PFN_vkAllocateMemory,
    PFN_vkBeginCommandBuffer, PFN_vkBindBufferMemory, PFN_vkBindBufferMemory2,
    PFN_vkBindBufferMemory2KHR, PFN_vkBindImageMemory, PFN_vkBindImageMemory2KHR,
    PFN_vkCmdBeginRenderPass, PFN_vkCmdBeginRenderPass2KHR, PFN_vkCmdBeginRendering,
    PFN_vkCmdBeginRenderingKHR, PFN_vkCmdBeginTransformFeedbackEXT, PFN_vkCmdBindDescriptorSets,
    PFN_vkCmdBindIndexBuffer, PFN_vkCmdBindIndexBuffer2KHR, PFN_vkCmdBindPipeline,
    PFN_vkCmdBindTransformFeedbackBuffersEXT, PFN_vkCmdBindVertexBuffers, PFN_vkCmdCopyBuffer,
    PFN_vkCmdCopyBufferToImage, PFN_vkCmdCopyImageToBuffer, PFN_vkCmdDispatch,
    PFN_vkCmdDispatchIndirect, PFN_vkCmdDraw, PFN_vkCmdDrawIndexed, PFN_vkCmdDrawIndexedIndirect,
    PFN_vkCmdDrawIndirect, PFN_vkCmdEndRenderPass, PFN_vkCmdEndRenderPass2KHR,
    PFN_vkCmdEndRendering, PFN_vkCmdEndRenderingKHR, PFN_vkCmdEndTransformFeedbackEXT,
    PFN_vkCmdFillBuffer, PFN_vkCmdPipelineBarrier, PFN_vkCmdPushConstants,
    PFN_vkCmdSetBlendConstants, PFN_vkCmdSetDepthBias, PFN_vkCmdSetDepthBounds, PFN_vkCmdSetEvent,
    PFN_vkCmdSetLineWidth, PFN_vkCmdSetScissor, PFN_vkCmdSetStencilCompareMask,
    PFN_vkCmdSetStencilReference, PFN_vkCmdSetStencilWriteMask, PFN_vkCmdSetViewport,
    PFN_vkCmdWaitEvents, PFN_vkCreateBuffer, PFN_vkCreateBufferView, PFN_vkCreateCommandPool,
    PFN_vkCreateComputePipelines, PFN_vkCreateDescriptorPool, PFN_vkCreateDescriptorSetLayout,
    PFN_vkCreateDevice, PFN_vkCreateEvent, PFN_vkCreateFence, PFN_vkCreateFramebuffer,
    PFN_vkCreateGraphicsPipelines, PFN_vkCreateImage, PFN_vkCreateImageView, PFN_vkCreateInstance,
    PFN_vkCreatePipelineCache, PFN_vkCreatePipelineLayout, PFN_vkCreateRenderPass,
    PFN_vkCreateRenderPass2KHR, PFN_vkCreateSampler, PFN_vkCreateSemaphore,
    PFN_vkCreateShaderModule, PFN_vkDestroyBuffer, PFN_vkDestroyBufferView,
    PFN_vkDestroyCommandPool, PFN_vkDestroyDescriptorPool, PFN_vkDestroyDescriptorSetLayout,
    PFN_vkDestroyDevice, PFN_vkDestroyEvent, PFN_vkDestroyFence, PFN_vkDestroyFramebuffer,
    PFN_vkDestroyImage, PFN_vkDestroyImageView, PFN_vkDestroyInstance, PFN_vkDestroyPipeline,
    PFN_vkDestroyPipelineCache, PFN_vkDestroyPipelineLayout, PFN_vkDestroyRenderPass,
    PFN_vkDestroySampler, PFN_vkDestroySemaphore, PFN_vkDestroyShaderModule,
    PFN_vkEndCommandBuffer, PFN_vkEnumerateDeviceExtensionProperties,
    PFN_vkEnumerateInstanceExtensionProperties, PFN_vkEnumeratePhysicalDevices,
    PFN_vkFreeDescriptorSets, PFN_vkFreeMemory, PFN_vkGetBufferMemoryRequirements,
    PFN_vkGetDeviceQueue, PFN_vkGetDeviceQueue2, PFN_vkGetEventStatus, PFN_vkGetFenceStatus,
    PFN_vkGetImageMemoryRequirements, PFN_vkGetImageSubresourceLayout, PFN_vkGetMemoryFdKHR,
    PFN_vkGetPhysicalDeviceExternalBufferPropertiesKHR, PFN_vkGetPhysicalDeviceFeatures2,
    PFN_vkGetPhysicalDeviceFeatures2KHR, PFN_vkGetPhysicalDeviceImageFormatProperties2KHR,
    PFN_vkGetPhysicalDeviceMemoryProperties, PFN_vkGetPhysicalDeviceProperties,
    PFN_vkGetPhysicalDeviceProperties2KHR, PFN_vkGetPhysicalDeviceQueueFamilyProperties,
    PFN_vkGetPipelineCacheData, PFN_vkGetSemaphoreCounterValueKHR, PFN_vkMapMemory,
    PFN_vkQueueSubmit, PFN_vkQueueWaitIdle, PFN_vkResetCommandBuffer, PFN_vkResetEvent,
    PFN_vkResetFences, PFN_vkSetEvent, PFN_vkSignalSemaphoreKHR, PFN_vkUpdateDescriptorSets,
    PFN_vkWaitForFences, PFN_vkWaitSemaphoresKHR, VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
    VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT, VK_ACCESS_HOST_READ_BIT,
    VK_ACCESS_SHADER_READ_BIT, VK_ACCESS_SHADER_WRITE_BIT, VK_ACCESS_TRANSFER_READ_BIT,
    VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_TRANSFORM_FEEDBACK_COUNTER_WRITE_BIT_EXT,
    VK_ACCESS_TRANSFORM_FEEDBACK_WRITE_BIT_EXT, VK_AMD_DEVICE_COHERENT_MEMORY_EXTENSION_NAME,
    VK_ATTACHMENT_LOAD_OP_CLEAR, VK_ATTACHMENT_LOAD_OP_DONT_CARE, VK_ATTACHMENT_LOAD_OP_LOAD,
    VK_ATTACHMENT_STORE_OP_DONT_CARE, VK_ATTACHMENT_STORE_OP_STORE, VK_BLEND_FACTOR_ONE,
    VK_BLEND_FACTOR_ZERO, VK_BLEND_OP_ADD, VK_BORDER_COLOR_FLOAT_CUSTOM_EXT,
    VK_BORDER_COLOR_FLOAT_OPAQUE_WHITE, VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK,
    VK_BUFFER_USAGE_INDEX_BUFFER_BIT, VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT,
    VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, VK_BUFFER_USAGE_TRANSFER_DST_BIT,
    VK_BUFFER_USAGE_TRANSFER_SRC_BIT, VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_BUFFER_BIT_EXT,
    VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_COUNTER_BUFFER_BIT_EXT, VK_BUFFER_USAGE_VERTEX_BUFFER_BIT,
    VK_COMMAND_BUFFER_LEVEL_PRIMARY, VK_COMPARE_OP_ALWAYS, VK_COMPARE_OP_LESS, VK_CULL_MODE_NONE,
    VK_DESCRIPTOR_POOL_CREATE_FREE_DESCRIPTOR_SET_BIT, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
    VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER_DYNAMIC,
    VK_DESCRIPTOR_TYPE_UNIFORM_TEXEL_BUFFER, VK_ERROR_OUT_OF_POOL_MEMORY, VK_ERROR_UNKNOWN,
    VK_EVENT_RESET, VK_EVENT_SET, VK_EXT_CUSTOM_BORDER_COLOR_EXTENSION_NAME,
    VK_EXT_DEPTH_CLIP_ENABLE_EXTENSION_NAME, VK_EXT_LINE_RASTERIZATION_EXTENSION_NAME,
    VK_EXT_ROBUSTNESS_2_EXTENSION_NAME, VK_EXT_SCALAR_BLOCK_LAYOUT_EXTENSION_NAME,
    VK_EXT_TRANSFORM_FEEDBACK_EXTENSION_NAME, VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME,
    VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT, VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT,
    VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT, VK_FILTER_LINEAR, VK_FILTER_NEAREST,
    VK_FORMAT_D16_UNORM, VK_FORMAT_D32_SFLOAT, VK_FORMAT_D32_SFLOAT_S8_UINT,
    VK_FORMAT_R8G8B8A8_SRGB, VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R32_UINT, VK_FORMAT_R32G32_SFLOAT,
    VK_FORMAT_R32G32B32A32_SFLOAT, VK_FORMAT_UNDEFINED, VK_FRONT_FACE_COUNTER_CLOCKWISE,
    VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT,
    VK_IMAGE_CREATE_EXTENDED_USAGE_BIT, VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT,
    VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL, VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
    VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
    VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
    VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_TILING_LINEAR, VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_2D,
    VK_IMAGE_TYPE_3D, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
    VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, VK_IMAGE_USAGE_SAMPLED_BIT,
    VK_IMAGE_USAGE_STORAGE_BIT, VK_IMAGE_USAGE_TRANSFER_DST_BIT, VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
    VK_IMAGE_VIEW_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D_ARRAY, VK_INDEX_TYPE_UINT32,
    VK_KHR_BIND_MEMORY_2_EXTENSION_NAME, VK_KHR_CREATE_RENDERPASS_2_EXTENSION_NAME,
    VK_KHR_DEDICATED_ALLOCATION_EXTENSION_NAME, VK_KHR_DEPTH_STENCIL_RESOLVE_EXTENSION_NAME,
    VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME, VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_EXTENSION_NAME,
    VK_KHR_EXTERNAL_MEMORY_EXTENSION_NAME, VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME,
    VK_KHR_GET_MEMORY_REQUIREMENTS_2_EXTENSION_NAME,
    VK_KHR_GET_PHYSICAL_DEVICE_PROPERTIES_2_EXTENSION_NAME,
    VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME, VK_KHR_MAINTENANCE_1_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_2_EXTENSION_NAME, VK_KHR_MAINTENANCE_5_EXTENSION_NAME,
    VK_KHR_MULTIVIEW_EXTENSION_NAME, VK_KHR_ROBUSTNESS_2_EXTENSION_NAME,
    VK_KHR_TIMELINE_SEMAPHORE_EXTENSION_NAME, VK_LINE_RASTERIZATION_MODE_BRESENHAM,
    VK_LINE_RASTERIZATION_MODE_RECTANGULAR, VK_LOD_CLAMP_NONE, VK_LOGIC_OP_COPY,
    VK_MEMORY_PROPERTY_DEVICE_COHERENT_BIT_AMD, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
    VK_MEMORY_PROPERTY_DEVICE_UNCACHED_BIT_AMD, VK_MEMORY_PROPERTY_HOST_COHERENT_BIT,
    VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT, VK_PIPELINE_BIND_POINT_COMPUTE,
    VK_PIPELINE_BIND_POINT_GRAPHICS, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
    VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT,
    VK_PIPELINE_STAGE_HOST_BIT, VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT,
    VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_TRANSFORM_FEEDBACK_BIT_EXT,
    VK_POLYGON_MODE_FILL, VK_PRIMITIVE_TOPOLOGY_LINE_LIST, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
    VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, VK_QUEUE_FAMILY_IGNORED, VK_REMAINING_ARRAY_LAYERS,
    VK_REMAINING_MIP_LEVELS, VK_RESOLVE_MODE_NONE, VK_RESOLVE_MODE_SAMPLE_ZERO_BIT,
    VK_SAMPLE_COUNT_1_BIT, VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER,
    VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE, VK_SEMAPHORE_TYPE_TIMELINE, VK_SHADER_STAGE_COMPUTE_BIT,
    VK_SHADER_STAGE_FRAGMENT_BIT, VK_SHADER_STAGE_VERTEX_BIT, VK_SHARING_MODE_EXCLUSIVE,
    VK_STENCIL_FACE_BACK_BIT, VK_STENCIL_FACE_FRONT_BIT, VK_STENCIL_OP_KEEP, VK_STENCIL_OP_REPLACE,
    VK_STRUCTURE_TYPE_APPLICATION_INFO, VK_STRUCTURE_TYPE_ATTACHMENT_DESCRIPTION_2,
    VK_STRUCTURE_TYPE_ATTACHMENT_REFERENCE_2, VK_STRUCTURE_TYPE_BIND_BUFFER_MEMORY_INFO,
    VK_STRUCTURE_TYPE_BIND_IMAGE_MEMORY_INFO, VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
    VK_STRUCTURE_TYPE_BUFFER_VIEW_CREATE_INFO, VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
    VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
    VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
    VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_QUEUE_INFO_2,
    VK_STRUCTURE_TYPE_EVENT_CREATE_INFO, VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_EXTERNAL_BUFFER_PROPERTIES,
    VK_STRUCTURE_TYPE_EXTERNAL_IMAGE_FORMAT_PROPERTIES, VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
    VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO, VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
    VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, VK_STRUCTURE_TYPE_IMAGE_FORMAT_LIST_CREATE_INFO,
    VK_STRUCTURE_TYPE_IMAGE_FORMAT_PROPERTIES_2, VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
    VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, VK_STRUCTURE_TYPE_IMAGE_VIEW_USAGE_CREATE_INFO,
    VK_STRUCTURE_TYPE_IMPORT_MEMORY_FD_INFO_KHR, VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
    VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, VK_STRUCTURE_TYPE_MEMORY_BARRIER,
    VK_STRUCTURE_TYPE_MEMORY_DEDICATED_ALLOCATE_INFO, VK_STRUCTURE_TYPE_MEMORY_GET_FD_INFO_KHR,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_COHERENT_MEMORY_FEATURES_AMD,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_FEATURES_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_CLIP_ENABLE_FEATURES_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_STENCIL_RESOLVE_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DYNAMIC_RENDERING_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_BUFFER_INFO,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_FORMAT_INFO_2,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_LINE_RASTERIZATION_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_5_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTIVIEW_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_KHR,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SCALAR_BLOCK_LAYOUT_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_FEATURES_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_FEATURES,
    VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_DEPTH_CLIP_STATE_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_LINE_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_DIVISOR_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO, VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
    VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO_2,
    VK_STRUCTURE_TYPE_RENDER_PASS_MULTIVIEW_CREATE_INFO,
    VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, VK_STRUCTURE_TYPE_RENDERING_INFO,
    VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO,
    VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO,
    VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO, VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO,
    VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, VK_STRUCTURE_TYPE_SUBMIT_INFO,
    VK_STRUCTURE_TYPE_SUBPASS_BEGIN_INFO, VK_STRUCTURE_TYPE_SUBPASS_DESCRIPTION_2,
    VK_STRUCTURE_TYPE_SUBPASS_DESCRIPTION_DEPTH_STENCIL_RESOLVE,
    VK_STRUCTURE_TYPE_SUBPASS_END_INFO, VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO,
    VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, VK_SUBPASS_CONTENTS_INLINE, VK_SUCCESS, VK_TIMEOUT,
    VK_VERTEX_INPUT_RATE_INSTANCE, VK_VERTEX_INPUT_RATE_VERTEX, VK_WHOLE_SIZE, VkAccessFlags,
    VkApplicationInfo, VkAttachmentDescription, VkAttachmentDescription2, VkAttachmentReference,
    VkAttachmentReference2, VkBaseOutStructure, VkBindBufferMemoryInfo, VkBindImageMemoryInfo,
    VkBool32, VkBorderColor, VkBuffer, VkBufferCopy, VkBufferCreateInfo, VkBufferImageCopy,
    VkBufferUsageFlags, VkBufferViewCreateInfo, VkClearColorValue, VkClearDepthStencilValue,
    VkClearValue, VkCommandBuffer, VkCommandBufferAllocateInfo, VkCommandBufferBeginInfo,
    VkCommandPoolCreateInfo, VkComputePipelineCreateInfo, VkDescriptorBufferInfo,
    VkDescriptorImageInfo, VkDescriptorPool, VkDescriptorPoolCreateInfo, VkDescriptorPoolSize,
    VkDescriptorSet, VkDescriptorSetAllocateInfo, VkDescriptorSetLayout,
    VkDescriptorSetLayoutBinding, VkDescriptorSetLayoutCreateInfo, VkDevice, VkDeviceCreateInfo,
    VkDeviceMemory, VkDeviceQueueCreateInfo, VkDeviceQueueInfo2, VkEventCreateInfo,
    VkExportMemoryAllocateInfo, VkExtensionProperties, VkExtent2D, VkExtent3D,
    VkExternalBufferProperties, VkExternalImageFormatProperties, VkFence, VkFenceCreateInfo,
    VkFilter, VkFormat, VkFramebuffer, VkFramebufferCreateInfo, VkGraphicsPipelineCreateInfo,
    VkImage, VkImageAspectFlags, VkImageCreateInfo, VkImageFormatListCreateInfo,
    VkImageFormatProperties2, VkImageLayout, VkImageMemoryBarrier, VkImageSubresource,
    VkImageSubresourceLayers, VkImageTiling, VkImageUsageFlags, VkImageView, VkImageViewCreateInfo,
    VkImageViewUsageCreateInfo, VkImportMemoryFdInfoKHR, VkInstance, VkInstanceCreateInfo,
    VkLineRasterizationMode, VkMemoryAllocateInfo, VkMemoryBarrier, VkMemoryDedicatedAllocateInfo,
    VkMemoryGetFdInfoKHR, VkMemoryPropertyFlags, VkMemoryRequirements, VkOffset2D, VkOffset3D,
    VkPhysicalDevice, VkPhysicalDeviceCoherentMemoryFeaturesAMD,
    VkPhysicalDeviceCustomBorderColorFeaturesEXT, VkPhysicalDeviceDepthClipEnableFeaturesEXT,
    VkPhysicalDeviceDepthStencilResolveProperties, VkPhysicalDeviceDynamicRenderingFeatures,
    VkPhysicalDeviceExternalBufferInfo, VkPhysicalDeviceExternalImageFormatInfo,
    VkPhysicalDeviceFeatures, VkPhysicalDeviceFeatures2, VkPhysicalDeviceImageFormatInfo2,
    VkPhysicalDeviceLineRasterizationFeatures, VkPhysicalDeviceMaintenance5Features,
    VkPhysicalDeviceMemoryProperties, VkPhysicalDeviceMultiviewFeatures,
    VkPhysicalDeviceProperties, VkPhysicalDeviceProperties2,
    VkPhysicalDeviceRobustness2FeaturesKHR, VkPhysicalDeviceScalarBlockLayoutFeatures,
    VkPhysicalDeviceTransformFeedbackFeaturesEXT, VkPhysicalDeviceVertexAttributeDivisorFeatures,
    VkPipeline, VkPipelineCacheCreateInfo, VkPipelineCacheHeaderVersionOne,
    VkPipelineColorBlendAttachmentState, VkPipelineColorBlendStateCreateInfo,
    VkPipelineDepthStencilStateCreateInfo, VkPipelineInputAssemblyStateCreateInfo,
    VkPipelineLayout, VkPipelineLayoutCreateInfo, VkPipelineMultisampleStateCreateInfo,
    VkPipelineRasterizationDepthClipStateCreateInfoEXT, VkPipelineRasterizationLineStateCreateInfo,
    VkPipelineRasterizationStateCreateInfo, VkPipelineRenderingCreateInfo,
    VkPipelineShaderStageCreateInfo, VkPipelineStageFlags,
    VkPipelineVertexInputDivisorStateCreateInfo, VkPipelineVertexInputStateCreateInfo,
    VkPipelineViewportStateCreateInfo, VkPushConstantRange, VkQueue, VkQueueFamilyProperties,
    VkRect2D, VkRenderPass, VkRenderPassBeginInfo, VkRenderPassCreateInfo, VkRenderPassCreateInfo2,
    VkRenderPassMultiviewCreateInfo, VkRenderingAttachmentInfo, VkRenderingInfo, VkResult,
    VkSampler, VkSamplerCreateInfo, VkSamplerCustomBorderColorCreateInfoEXT, VkSemaphoreCreateInfo,
    VkSemaphoreSignalInfo, VkSemaphoreTypeCreateInfo, VkSemaphoreWaitInfo, VkShaderModule,
    VkShaderModuleCreateInfo, VkShaderStageFlagBits, VkShaderStageFlags, VkStencilOpState,
    VkSubmitInfo, VkSubpassBeginInfo, VkSubpassDescription, VkSubpassDescription2,
    VkSubpassDescriptionDepthStencilResolve, VkSubpassEndInfo, VkSubresourceLayout,
    VkTimelineSemaphoreSubmitInfo, VkVertexInputAttributeDescription,
    VkVertexInputBindingDescription, VkVertexInputBindingDivisorDescription, VkViewport,
    VkWriteDescriptorSet,
};

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}
const RTLD_NOW: i32 = 2;

type GetProc = unsafe extern "system" fn(VkInstance, *const c_char) -> *const c_void;

struct Vk {
    gipa: GetProc,
    instance: VkInstance,
    device: VkDevice,
    mem_props: VkPhysicalDeviceMemoryProperties,
    queue: VkQueue,
    cbuf: VkCommandBuffer,
    fence: VkFence,
    multiview: bool,
    phys: VkPhysicalDevice,
    api: u32,
    enabled: Vec<&'static CStr>,
    dynamic_rendering: bool,
    maintenance5: bool,
    null_descriptor: bool,
    depth_clamp: bool,
    depth_clip: bool,
    scalar_layout: bool,
    custom_borders: bool,
    line_modes: bool,
    divisor: bool,
    xfb: bool,
    coherent_memory: bool,
}

impl Vk {
    fn has(&self, extension: &CStr) -> bool {
        self.enabled.contains(&extension)
    }
}

macro_rules! cmd {
    ($vk:expr, $pfn:ident) => {{
        let name = concat!(stringify!($pfn), "\0");
        let f = ($vk.gipa)($vk.instance, name["PFN_".len()..].as_ptr().cast());
        assert!(!f.is_null(), "{} not found", name);
        core::mem::transmute::<*const c_void, $pfn>(f)
    }};
}

impl Drop for Vk {
    fn drop(&mut self) {
        // The device and instance go on every way out, an early error or a
        // timeout included, so the host closes the card and leaves no engine running.
        // SAFETY: non-null device and instance handles are destroyed once on drop.
        unsafe {
            if !self.device.is_null() {
                cmd!(self, PFN_vkDestroyDevice)(self.device, null());
            }
            if !self.instance.is_null() {
                cmd!(self, PFN_vkDestroyInstance)(self.instance, null());
            }
        }
    }
}

macro_rules! spv {
    ($name:literal) => {
        include_bytes!(concat!("../shaders/", $name, ".spv")).as_slice()
    };
}

const INSTANCE_EXTENSIONS: [&CStr; 2] = [
    VK_KHR_GET_PHYSICAL_DEVICE_PROPERTIES_2_EXTENSION_NAME,
    VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_EXTENSION_NAME,
];
const DEVICE_EXTENSIONS: [&CStr; 23] = [
    VK_AMD_DEVICE_COHERENT_MEMORY_EXTENSION_NAME,
    VK_EXT_LINE_RASTERIZATION_EXTENSION_NAME,
    VK_EXT_TRANSFORM_FEEDBACK_EXTENSION_NAME,
    VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME,
    VK_EXT_CUSTOM_BORDER_COLOR_EXTENSION_NAME,
    VK_EXT_SCALAR_BLOCK_LAYOUT_EXTENSION_NAME,
    VK_EXT_DEPTH_CLIP_ENABLE_EXTENSION_NAME,
    VK_KHR_TIMELINE_SEMAPHORE_EXTENSION_NAME,
    VK_KHR_MULTIVIEW_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_1_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_2_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_5_EXTENSION_NAME,
    VK_KHR_BIND_MEMORY_2_EXTENSION_NAME,
    VK_KHR_GET_MEMORY_REQUIREMENTS_2_EXTENSION_NAME,
    VK_KHR_DEDICATED_ALLOCATION_EXTENSION_NAME,
    VK_KHR_CREATE_RENDERPASS_2_EXTENSION_NAME,
    VK_KHR_DEPTH_STENCIL_RESOLVE_EXTENSION_NAME,
    VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME,
    VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME,
    VK_KHR_ROBUSTNESS_2_EXTENSION_NAME,
    VK_EXT_ROBUSTNESS_2_EXTENSION_NAME,
    VK_KHR_EXTERNAL_MEMORY_EXTENSION_NAME,
    VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME,
];

const VK_API_VERSION_1_1: u32 = (1 << 22) | (1 << 12);

unsafe fn offered(
    enumerate: &dyn Fn(*mut u32, *mut VkExtensionProperties) -> VkResult,
    wanted: &[&'static CStr],
) -> Result<Vec<&'static CStr>, String> {
    let mut n = 0;
    vk_ok(enumerate(&mut n, null_mut()), "extension count")?;
    // SAFETY: plain data.
    let mut all = vec![unsafe { core::mem::zeroed::<VkExtensionProperties>() }; n as usize];
    vk_ok(enumerate(&mut n, all.as_mut_ptr()), "extensions")?;
    // SAFETY: each name the enumeration wrote is nul-terminated.
    let names: Vec<_> = all[..n as usize]
        .iter()
        .map(|e| unsafe { CStr::from_ptr(e.extensionName.as_ptr()) })
        .collect();
    Ok(wanted
        .iter()
        .copied()
        .filter(|w| names.contains(w))
        .collect())
}

const W: u32 = 64;
const H: u32 = 64;
const AREA: VkRect2D = VkRect2D {
    offset: VkOffset2D { x: 0, y: 0 },
    extent: VkExtent2D {
        width: W,
        height: H,
    },
};

const HOST_MEMORY: VkMemoryPropertyFlags =
    VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;

fn check(ok: bool, what: &str, failures: &mut u32) {
    println!("{} {what}", if ok { "pass" } else { "FAIL" });
    if !ok {
        *failures += 1;
    }
}

fn vk_ok(r: VkResult, what: &str) -> Result<(), String> {
    if r == VK_SUCCESS {
        Ok(())
    } else {
        Err(format!("{what} returned {r}"))
    }
}

struct Buf {
    buffer: VkBuffer,
    cpu: *mut u32,
    words: usize,
}

fn main() -> ExitCode {
    match run() {
        Ok(0) => ExitCode::SUCCESS,
        Ok(n) => {
            println!("{n} checks failed");
            ExitCode::FAILURE
        }
        Err(e) => {
            println!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

struct RunOpts {
    stress_secs: u64,
    graphics_only: bool,
    dump_dir: Option<String>,
    compare_dir: Option<String>,
}

fn run() -> Result<u32, String> {
    let mut args = std::env::args().skip(1);
    let mut loader = None;
    let mut icd = None;
    let mut opts = RunOpts {
        stress_secs: 0,
        graphics_only: false,
        dump_dir: None,
        compare_dir: None,
    };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--loader" => loader = args.next(),
            "--icd" => icd = args.next(),
            "--stress-secs" => {
                let s = args.next().ok_or("--stress-secs needs a value")?;
                opts.stress_secs = s.parse().map_err(|_| format!("bad --stress-secs {s}"))?;
            }
            "--graphics-only" => opts.graphics_only = true,
            "--dump-dir" => {
                opts.dump_dir = Some(args.next().ok_or("--dump-dir needs a path")?);
            }
            "--dump-ib" => {
                let dir = args.next().ok_or("--dump-ib needs a path")?;
                std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir {dir}: {e}"))?;
                // SAFETY: single-threaded so far; the driver reads it at each recording's end.
                unsafe { std::env::set_var("STEL_DUMP_IB", &dir) };
            }
            "--compare-dir" => {
                opts.compare_dir = Some(args.next().ok_or("--compare-dir needs a path")?);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let loader = loader.ok_or("--loader <libvulkan.so.1> is required")?;
    let icd = icd.ok_or("--icd <stel_icd.json> is required")?;
    // SAFETY: single-threaded so far; the loader reads this when it starts.
    unsafe { std::env::set_var("VK_DRIVER_FILES", &icd) };

    let path = std::ffi::CString::new(loader.clone()).map_err(|_| "bad loader path")?;
    // SAFETY: dlopen with a valid path; dlsym on the handle it returned.
    let gipa = unsafe {
        let lib = dlopen(path.as_ptr(), RTLD_NOW);
        if lib.is_null() {
            return Err(format!("dlopen {loader}: {:?}", CStr::from_ptr(dlerror())));
        }
        let f = dlsym(lib, c"vkGetInstanceProcAddr".as_ptr());
        if f.is_null() {
            return Err("vkGetInstanceProcAddr missing".into());
        }
        core::mem::transmute::<*mut c_void, GetProc>(f)
    };
    let mut vk = Vk {
        gipa,
        instance: null_mut(),
        device: null_mut(),
        // SAFETY: plain integers; `exercise` fills it before anything reads it.
        mem_props: unsafe { core::mem::zeroed() },
        queue: null_mut(),
        cbuf: null_mut(),
        fence: 0,
        multiview: false,
        phys: null_mut(),
        api: 0,
        enabled: Vec::new(),
        dynamic_rendering: false,
        maintenance5: false,
        null_descriptor: false,
        depth_clamp: false,
        depth_clip: false,
        scalar_layout: false,
        custom_borders: false,
        line_modes: false,
        divisor: false,
        xfb: false,
        coherent_memory: false,
    };
    // SAFETY: every call below follows the Vulkan API with valid arguments.
    unsafe { exercise(&mut vk, &opts) }
}

unsafe fn exercise(vk: &mut Vk, opts: &RunOpts) -> Result<u32, String> {
    let mut failures = 0;
    // SAFETY: Vulkan C ABI calls use handles, pointers, and mappings valid for this run.
    unsafe {
        let app = VkApplicationInfo {
            sType: VK_STRUCTURE_TYPE_APPLICATION_INFO,
            pNext: null(),
            pApplicationName: c"stel-vk-check".as_ptr(),
            applicationVersion: 1,
            pEngineName: null(),
            engineVersion: 0,
            apiVersion: VK_API_VERSION_1_1,
        };
        let enumerate =
            |n: *mut u32, p| cmd!(vk, PFN_vkEnumerateInstanceExtensionProperties)(null(), n, p);
        vk.enabled = offered(&enumerate, &INSTANCE_EXTENSIONS)?;
        let names: Vec<_> = vk.enabled.iter().map(|n| n.as_ptr()).collect();
        let ici = VkInstanceCreateInfo {
            sType: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            pApplicationInfo: &app,
            enabledLayerCount: 0,
            ppEnabledLayerNames: null(),
            enabledExtensionCount: names.len() as u32,
            ppEnabledExtensionNames: names.as_ptr(),
        };
        vk_ok(
            cmd!(vk, PFN_vkCreateInstance)(&ici, null(), &mut vk.instance),
            "vkCreateInstance",
        )?;

        let mut n = 0u32;
        vk_ok(
            cmd!(vk, PFN_vkEnumeratePhysicalDevices)(vk.instance, &mut n, null_mut()),
            "enumerate",
        )?;
        check(
            n == 1,
            &format!("one physical device (found {n})"),
            &mut failures,
        );
        let mut phys = null_mut();
        n = 1;
        vk_ok(
            cmd!(vk, PFN_vkEnumeratePhysicalDevices)(vk.instance, &mut n, &mut phys),
            "enumerate",
        )?;

        let mut props: VkPhysicalDeviceProperties = core::mem::zeroed();
        cmd!(vk, PFN_vkGetPhysicalDeviceProperties)(phys, &mut props);
        let name = CStr::from_ptr(props.deviceName.as_ptr()).to_string_lossy();
        println!(
            "device: {name}, vendor {:04x} device {:04x}, api {}.{}, shared memory {} KiB, max workgroup {}",
            props.vendorID,
            props.deviceID,
            props.apiVersion >> 22,
            (props.apiVersion >> 12) & 0x3ff,
            props.limits.maxComputeSharedMemorySize >> 10,
            props.limits.maxComputeWorkGroupInvocations
        );
        check(props.vendorID == 0x1002, "vendor is amd", &mut failures);

        cmd!(vk, PFN_vkGetPhysicalDeviceMemoryProperties)(phys, &mut vk.mem_props);
        let mem_props = &vk.mem_props;
        let flags = mem_props.memoryTypes[0].propertyFlags;
        println!(
            "memory: {} type(s), {} heap(s), heap 0 {} MiB, type 0 flags {flags:#x}",
            mem_props.memoryTypeCount,
            mem_props.memoryHeapCount,
            mem_props.memoryHeaps[0].size >> 20
        );
        let want = VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT | VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT;
        if !opts.graphics_only {
            check(
                flags & want == want,
                "type 0 device-local and host-visible",
                &mut failures,
            );
        }

        let mut qn = 1u32;
        let mut family: VkQueueFamilyProperties = core::mem::zeroed();
        cmd!(vk, PFN_vkGetPhysicalDeviceQueueFamilyProperties)(phys, &mut qn, &mut family);
        println!(
            "queue family: flags {:#x}, {} queue(s)",
            family.queueFlags, family.queueCount
        );

        vk.phys = phys;
        vk.api = props.apiVersion;
        let enumerate =
            |n: *mut u32, p| cmd!(vk, PFN_vkEnumerateDeviceExtensionProperties)(phys, null(), n, p);
        let wanted: &[_] = if opts.graphics_only {
            &[]
        } else {
            &DEVICE_EXTENSIONS
        };
        let device_extensions = offered(&enumerate, wanted)?;
        let names: Vec<_> = device_extensions.iter().map(|n| n.as_ptr()).collect();
        vk.enabled.extend(device_extensions);

        let mut mv: VkPhysicalDeviceMultiviewFeatures = core::mem::zeroed();
        mv.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTIVIEW_FEATURES;
        let mut dr: VkPhysicalDeviceDynamicRenderingFeatures = core::mem::zeroed();
        dr.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DYNAMIC_RENDERING_FEATURES;
        let mut m5: VkPhysicalDeviceMaintenance5Features = core::mem::zeroed();
        m5.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_5_FEATURES;
        let mut rb: VkPhysicalDeviceRobustness2FeaturesKHR = core::mem::zeroed();
        rb.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_KHR;
        let mut dc: VkPhysicalDeviceDepthClipEnableFeaturesEXT = core::mem::zeroed();
        dc.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_CLIP_ENABLE_FEATURES_EXT;
        mv.pNext = (&raw mut dr).cast();
        dr.pNext = (&raw mut m5).cast();
        m5.pNext = (&raw mut rb).cast();
        let mut sl: VkPhysicalDeviceScalarBlockLayoutFeatures = core::mem::zeroed();
        sl.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SCALAR_BLOCK_LAYOUT_FEATURES;
        rb.pNext = (&raw mut dc).cast();
        let mut bc: VkPhysicalDeviceCustomBorderColorFeaturesEXT = core::mem::zeroed();
        bc.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_FEATURES_EXT;
        dc.pNext = (&raw mut sl).cast();
        let mut lr: VkPhysicalDeviceLineRasterizationFeatures = core::mem::zeroed();
        lr.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_LINE_RASTERIZATION_FEATURES;
        sl.pNext = (&raw mut bc).cast();
        bc.pNext = (&raw mut lr).cast();
        let mut vd: VkPhysicalDeviceVertexAttributeDivisorFeatures = core::mem::zeroed();
        vd.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_FEATURES;
        lr.pNext = (&raw mut vd).cast();
        let mut tf: VkPhysicalDeviceTransformFeedbackFeaturesEXT = core::mem::zeroed();
        tf.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_FEATURES_EXT;
        vd.pNext = (&raw mut tf).cast();
        let mut cm: VkPhysicalDeviceCoherentMemoryFeaturesAMD = core::mem::zeroed();
        cm.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_COHERENT_MEMORY_FEATURES_AMD;
        tf.pNext = (&raw mut cm).cast();
        let mut f2: VkPhysicalDeviceFeatures2 = core::mem::zeroed();
        f2.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2;
        f2.pNext = (&raw mut mv).cast();
        cmd!(vk, PFN_vkGetPhysicalDeviceFeatures2KHR)(phys, &mut f2);
        vk.multiview = mv.multiview != 0;
        vk.dynamic_rendering =
            dr.dynamicRendering != 0 && vk.has(VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME);
        vk.maintenance5 = m5.maintenance5 != 0 && vk.has(VK_KHR_MAINTENANCE_5_EXTENSION_NAME);
        vk.null_descriptor = rb.nullDescriptor != 0
            && (vk.has(VK_KHR_ROBUSTNESS_2_EXTENSION_NAME)
                || vk.has(VK_EXT_ROBUSTNESS_2_EXTENSION_NAME));
        vk.depth_clip = dc.depthClipEnable != 0 && vk.has(VK_EXT_DEPTH_CLIP_ENABLE_EXTENSION_NAME);
        vk.depth_clamp = f2.features.depthClamp != 0;
        vk.line_modes = lr.rectangularLines != 0
            && lr.bresenhamLines != 0
            && vk.has(VK_EXT_LINE_RASTERIZATION_EXTENSION_NAME);
        // Only the two modes the scenes draw are asked for.
        (lr.smoothLines, lr.stippledRectangularLines) = (0, 0);
        (lr.stippledBresenhamLines, lr.stippledSmoothLines) = (0, 0);
        vk.custom_borders =
            bc.customBorderColors != 0 && vk.has(VK_EXT_CUSTOM_BORDER_COLOR_EXTENSION_NAME);
        vk.scalar_layout =
            sl.scalarBlockLayout != 0 && vk.has(VK_EXT_SCALAR_BLOCK_LAYOUT_EXTENSION_NAME);
        vk.divisor = vd.vertexAttributeInstanceRateDivisor != 0
            && vd.vertexAttributeInstanceRateZeroDivisor != 0
            && vk.has(VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME);
        vk.xfb = tf.transformFeedback != 0 && vk.has(VK_EXT_TRANSFORM_FEEDBACK_EXTENSION_NAME);
        tf.geometryStreams = 0;
        vk.coherent_memory =
            cm.deviceCoherentMemory != 0 && vk.has(VK_AMD_DEVICE_COHERENT_MEMORY_EXTENSION_NAME);
        let mut core_features: VkPhysicalDeviceFeatures = core::mem::zeroed();
        core_features.depthClamp = f2.features.depthClamp;
        let mut features: *mut VkBaseOutStructure = null_mut();
        for (s, on) in [
            ((&raw mut mv).cast::<VkBaseOutStructure>(), vk.multiview),
            ((&raw mut dr).cast(), vk.dynamic_rendering),
            ((&raw mut m5).cast(), vk.maintenance5),
            ((&raw mut rb).cast(), vk.null_descriptor),
            ((&raw mut dc).cast(), vk.depth_clip),
            ((&raw mut sl).cast(), vk.scalar_layout),
            ((&raw mut bc).cast(), vk.custom_borders),
            ((&raw mut lr).cast(), vk.line_modes),
            ((&raw mut vd).cast(), vk.divisor),
            ((&raw mut tf).cast(), vk.xfb),
            ((&raw mut cm).cast(), vk.coherent_memory),
        ] {
            if on {
                (*s).pNext = features;
                features = s;
            }
        }

        let prio = 1.0f32;
        let qci = VkDeviceQueueCreateInfo {
            sType: VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            queueFamilyIndex: 0,
            queueCount: 1,
            pQueuePriorities: &prio,
        };
        let dci = VkDeviceCreateInfo {
            sType: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
            pNext: features.cast(),
            flags: 0,
            queueCreateInfoCount: 1,
            pQueueCreateInfos: &qci,
            enabledLayerCount: 0,
            ppEnabledLayerNames: null(),
            enabledExtensionCount: names.len() as u32,
            ppEnabledExtensionNames: names.as_ptr(),
            pEnabledFeatures: &core_features,
        };
        vk_ok(
            cmd!(vk, PFN_vkCreateDevice)(phys, &dci, null(), &mut vk.device),
            "vkCreateDevice",
        )?;
        cmd!(vk, PFN_vkGetDeviceQueue)(vk.device, 0, 0, &mut vk.queue);

        let pool_ci = VkCommandPoolCreateInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
            pNext: null(),
            // VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT = 2
            flags: 2,
            queueFamilyIndex: 0,
        };
        let mut pool = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateCommandPool)(vk.device, &pool_ci, null(), &mut pool),
            "command pool",
        )?;
        let cb_ai = VkCommandBufferAllocateInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
            pNext: null(),
            commandPool: pool,
            level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
            commandBufferCount: 1,
        };
        vk_ok(
            cmd!(vk, PFN_vkAllocateCommandBuffers)(vk.device, &cb_ai, &mut vk.cbuf),
            "command buffer",
        )?;
        let fence_ci = VkFenceCreateInfo {
            sType: VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
            pNext: null(),
            flags: 0,
        };
        vk_ok(
            cmd!(vk, PFN_vkCreateFence)(vk.device, &fence_ci, null(), &mut vk.fence),
            "fence",
        )?;
        let queue = vk.queue;
        let cbuf = vk.cbuf;
        let fence = vk.fence;

        if opts.graphics_only {
            failures += graphics_scenes(vk, opts)?;
            cmd!(vk, PFN_vkDestroyFence)(vk.device, fence, null());
            cmd!(vk, PFN_vkDestroyCommandPool)(vk.device, pool, null());
            return Ok(failures);
        }

        let small = alloc(vk, 64 << 10)?;
        let big = alloc(vk, 8 << 20)?;
        let a = buffer(vk, small, 0, 16 << 10)?;
        let b = buffer(vk, small, 16 << 10, 16 << 10)?;
        let c = buffer(vk, big, 0, 8 << 20)?;
        for i in 0..a.words {
            a.cpu.add(i).write_volatile(0x1000_0000 + i as u32);
            b.cpu.add(i).write_volatile(0);
        }

        // Fill the big buffer, copy a to b, then copy the fill's first 4 KiB
        // back over a: the second copy must see the fill.
        begin(vk, cbuf)?;
        cmd!(vk, PFN_vkCmdFillBuffer)(cbuf, c.buffer, 0, VK_WHOLE_SIZE, 0xc0ff_ee00);
        let whole_a = VkBufferCopy {
            srcOffset: 0,
            dstOffset: 0,
            size: 16 << 10,
        };
        cmd!(vk, PFN_vkCmdCopyBuffer)(cbuf, a.buffer, b.buffer, 1, &whole_a);
        cmd!(vk, PFN_vkCmdPipelineBarrier)(cbuf, 0, 0, 0, 0, null(), 0, null(), 0, null());
        let head_c = VkBufferCopy {
            srcOffset: 0,
            dstOffset: 0,
            size: 4 << 10,
        };
        cmd!(vk, PFN_vkCmdCopyBuffer)(cbuf, c.buffer, a.buffer, 1, &head_c);
        vk_ok(cmd!(vk, PFN_vkEndCommandBuffer)(cbuf), "end")?;
        let tl_ci = VkSemaphoreTypeCreateInfo {
            sType: VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO,
            pNext: null(),
            semaphoreType: VK_SEMAPHORE_TYPE_TIMELINE,
            initialValue: 0,
        };
        let sem_ci = VkSemaphoreCreateInfo {
            sType: VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO,
            pNext: (&tl_ci as *const VkSemaphoreTypeCreateInfo).cast(),
            flags: 0,
        };
        let mut sem = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateSemaphore)(vk.device, &sem_ci, null(), &mut sem),
            "semaphore",
        )?;

        let five = 5u64;
        let tl_submit = VkTimelineSemaphoreSubmitInfo {
            sType: VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO,
            pNext: null(),
            waitSemaphoreValueCount: 0,
            pWaitSemaphoreValues: null(),
            signalSemaphoreValueCount: 1,
            pSignalSemaphoreValues: &five,
        };
        let signalling = VkSubmitInfo {
            sType: VK_STRUCTURE_TYPE_SUBMIT_INFO,
            pNext: (&tl_submit as *const VkTimelineSemaphoreSubmitInfo).cast(),
            waitSemaphoreCount: 0,
            pWaitSemaphores: null(),
            pWaitDstStageMask: null(),
            commandBufferCount: 1,
            pCommandBuffers: &cbuf,
            signalSemaphoreCount: 1,
            pSignalSemaphores: &sem,
        };
        vk_ok(
            cmd!(vk, PFN_vkQueueSubmit)(queue, 1, &signalling, fence),
            "submit",
        )?;

        let wait = VkSemaphoreWaitInfo {
            sType: VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO,
            pNext: null(),
            flags: 0,
            semaphoreCount: 1,
            pSemaphores: &sem,
            pValues: &five,
        };
        let r = cmd!(vk, PFN_vkWaitSemaphoresKHR)(vk.device, &wait, 2_000_000_000);
        check(
            r == VK_SUCCESS,
            &format!("timeline semaphore reaches 5 (result {r})"),
            &mut failures,
        );
        if r != VK_SUCCESS {
            return Ok(failures);
        }
        let r = cmd!(vk, PFN_vkWaitForFences)(vk.device, 1, &fence, 1, 2_000_000_000);
        check(
            r == VK_SUCCESS,
            &format!("fence signals (result {r})"),
            &mut failures,
        );
        check(
            cmd!(vk, PFN_vkGetFenceStatus)(vk.device, fence) == VK_SUCCESS,
            "fence status is signalled",
            &mut failures,
        );

        let copied = (0..b.words).all(|i| b.cpu.add(i).read_volatile() == 0x1000_0000 + i as u32);
        check(copied, "copy a -> b: 16 KiB arrive intact", &mut failures);
        let filled_tail = c.cpu.add(c.words - 1).read_volatile() == 0xc0ff_ee00;
        check(
            filled_tail,
            "fill: the last dword of 8 MiB holds the pattern",
            &mut failures,
        );
        let filled_head = (0..1024).all(|i| a.cpu.add(i).read_volatile() == 0xc0ff_ee00);
        let kept = (1024..a.words).all(|i| a.cpu.add(i).read_volatile() == 0x1000_0000 + i as u32);
        check(
            filled_head && kept,
            "copy after fill: a's first 4 KiB took the fill, the rest kept",
            &mut failures,
        );

        begin(vk, cbuf)?;
        cmd!(vk, PFN_vkCmdFillBuffer)(cbuf, b.buffer, 0, VK_WHOLE_SIZE, 7);
        vk_ok(cmd!(vk, PFN_vkEndCommandBuffer)(cbuf), "end again")?;
        submit(vk, 0)?;
        vk_ok(cmd!(vk, PFN_vkQueueWaitIdle)(queue), "queue wait idle")?;
        check(
            (0..b.words).all(|i| b.cpu.add(i).read_volatile() == 7),
            "second submission: b filled with 7",
            &mut failures,
        );

        let signal = VkSemaphoreSignalInfo {
            sType: VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO,
            pNext: null(),
            semaphore: sem,
            value: 20,
        };
        vk_ok(
            cmd!(vk, PFN_vkSignalSemaphoreKHR)(vk.device, &signal),
            "host signal",
        )?;
        let mut value = 0;
        vk_ok(
            cmd!(vk, PFN_vkGetSemaphoreCounterValueKHR)(vk.device, sem, &mut value),
            "counter value",
        )?;
        check(
            value == 20,
            &format!("host signal sets the timeline to 20 (reads {value})"),
            &mut failures,
        );

        failures += descriptors(vk, &b)?;
        failures += events(vk, &b)?;
        failures += pipeline_cache(vk)?;
        failures += draw_state(vk, &b)?;
        failures += compute_shaders(vk)?;
        failures += mailbox(vk, spv!("mailbox"), "a coherent block")?;
        failures += mailbox(vk, spv!("mailbox_plain"), "a plain block")?;
        failures += graphics_scenes(vk, opts)?;
        if opts.stress_secs > 0 {
            failures += stress_compute(vk, opts.stress_secs)?;
        }

        cmd!(vk, PFN_vkDestroySemaphore)(vk.device, sem, null());
        cmd!(vk, PFN_vkDestroyFence)(vk.device, fence, null());
        cmd!(vk, PFN_vkDestroyCommandPool)(vk.device, pool, null());
        for buf in [a.buffer, b.buffer, c.buffer] {
            cmd!(vk, PFN_vkDestroyBuffer)(vk.device, buf, null());
        }
        cmd!(vk, PFN_vkFreeMemory)(vk.device, small.0, null());
        cmd!(vk, PFN_vkFreeMemory)(vk.device, big.0, null());
    }
    Ok(failures)
}

unsafe fn events(vk: &Vk, b: &Buf) -> Result<u32, String> {
    let (queue, cbuf) = (vk.queue, vk.cbuf);
    let mut failures = 0;
    // SAFETY: `vk` and `b` hold live handles and mapped memory; Vulkan C ABI arguments are valid.
    unsafe {
        let info = VkEventCreateInfo {
            sType: VK_STRUCTURE_TYPE_EVENT_CREATE_INFO,
            pNext: null(),
            flags: 0,
        };
        let (mut host, mut gpu) = (0, 0);
        vk_ok(
            cmd!(vk, PFN_vkCreateEvent)(vk.device, &info, null(), &mut host),
            "event",
        )?;
        vk_ok(
            cmd!(vk, PFN_vkCreateEvent)(vk.device, &info, null(), &mut gpu),
            "event",
        )?;
        let status = |e| cmd!(vk, PFN_vkGetEventStatus)(vk.device, e);
        let fresh = status(host) == VK_EVENT_RESET;
        vk_ok(cmd!(vk, PFN_vkSetEvent)(vk.device, host), "set event")?;
        let set = status(host) == VK_EVENT_SET;
        vk_ok(cmd!(vk, PFN_vkResetEvent)(vk.device, host), "reset event")?;
        check(
            fresh && set && status(host) == VK_EVENT_RESET,
            "event starts reset, host sets and resets it",
            &mut failures,
        );

        begin(vk, cbuf)?;
        let stage = VK_PIPELINE_STAGE_TRANSFER_BIT;
        cmd!(vk, PFN_vkCmdWaitEvents)(
            cbuf,
            1,
            &host,
            stage,
            stage,
            0,
            null(),
            0,
            null(),
            0,
            null(),
        );
        cmd!(vk, PFN_vkCmdFillBuffer)(cbuf, b.buffer, 0, VK_WHOLE_SIZE, 9);
        cmd!(vk, PFN_vkCmdSetEvent)(cbuf, gpu, stage);
        vk_ok(cmd!(vk, PFN_vkEndCommandBuffer)(cbuf), "end events")?;
        submit(vk, 0)?;
        let held = status(gpu) == VK_EVENT_RESET && b.cpu.read_volatile() != 9;
        vk_ok(cmd!(vk, PFN_vkSetEvent)(vk.device, host), "set event")?;
        vk_ok(cmd!(vk, PFN_vkQueueWaitIdle)(queue), "wait events")?;
        check(
            held && status(gpu) == VK_EVENT_SET
                && (0..b.words).all(|i| b.cpu.add(i).read_volatile() == 9),
            "gpu waits for an event the host sets after submitting, then sets one",
            &mut failures,
        );
        cmd!(vk, PFN_vkDestroyEvent)(vk.device, host, null());
        cmd!(vk, PFN_vkDestroyEvent)(vk.device, gpu, null());
    }
    Ok(failures)
}

unsafe fn pipeline_cache(vk: &Vk) -> Result<u32, String> {
    let mut failures = 0;
    // SAFETY: `vk.device` is live and `h` is a POD header struct matching the queried size.
    unsafe {
        let info = VkPipelineCacheCreateInfo {
            sType: VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            initialDataSize: 0,
            pInitialData: null(),
        };
        let mut cache = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreatePipelineCache)(vk.device, &info, null(), &mut cache),
            "cache",
        )?;
        let mut size = 0;
        vk_ok(
            cmd!(vk, PFN_vkGetPipelineCacheData)(vk.device, cache, &mut size, null_mut()),
            "size",
        )?;
        let mut h: VkPipelineCacheHeaderVersionOne = core::mem::zeroed();
        let mut room = size_of_val(&h);
        vk_ok(
            cmd!(vk, PFN_vkGetPipelineCacheData)(vk.device, cache, &mut room, (&raw mut h).cast()),
            "data",
        )?;
        check(
            size == 32
                && room == 32
                && h.headerSize == 32
                && h.headerVersion == 1
                && h.vendorID == 0x1002,
            "pipeline cache data is a header for this device",
            &mut failures,
        );
        cmd!(vk, PFN_vkDestroyPipelineCache)(vk.device, cache, null());
    }
    Ok(failures)
}

unsafe fn opaque_fd_roundtrip(vk: &Vk) -> u32 {
    // SAFETY: `vk.device` is live; exported and imported memory pointers stay within the allocation.
    unsafe {
        let export = VkExportMemoryAllocateInfo {
            sType: VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO,
            pNext: null(),
            handleTypes: VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT,
        };
        let req = VkMemoryRequirements {
            size: 1 << 21,
            alignment: 0,
            memoryTypeBits: 1,
        };
        let Ok((a, a_cpu)) = alloc_for(vk, &req, HOST_MEMORY, true, (&raw const export).cast())
        else {
            println!("FAIL external memory: exportable memory is allocated");
            return 1;
        };
        a_cpu.cast::<u32>().write_volatile(0x5e1_f00d);
        let get = VkMemoryGetFdInfoKHR {
            sType: VK_STRUCTURE_TYPE_MEMORY_GET_FD_INFO_KHR,
            pNext: null(),
            memory: a,
            handleType: VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT,
        };
        let mut fd = -1;
        let failed = if cmd!(vk, PFN_vkGetMemoryFdKHR)(vk.device, &get, &mut fd) != VK_SUCCESS {
            println!("skip external memory: this host shares no memory");
            0
        } else {
            let import = VkImportMemoryFdInfoKHR {
                sType: VK_STRUCTURE_TYPE_IMPORT_MEMORY_FD_INFO_KHR,
                pNext: null(),
                handleType: VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT,
                fd,
            };
            let made = alloc_for(vk, &req, HOST_MEMORY, true, (&raw const import).cast());
            let seen = made
                .as_ref()
                .map(|(_, cpu)| cpu.cast::<u32>().read_volatile());
            let ok = seen == Ok(0x5e1_f00d);
            println!(
                "{} external memory: an imported fd reads back its export ({seen:x?})",
                if ok { "pass" } else { "FAIL" }
            );
            if let Ok((b, _)) = made {
                cmd!(vk, PFN_vkFreeMemory)(vk.device, b, null());
            }
            !ok as u32
        };
        cmd!(vk, PFN_vkFreeMemory)(vk.device, a, null());
        failed
    }
}

unsafe fn alloc_for(
    vk: &Vk,
    req: &VkMemoryRequirements,
    want: VkMemoryPropertyFlags,
    map: bool,
    next: *const c_void,
) -> Result<(VkDeviceMemory, *mut u8), String> {
    // SAFETY: caller provides a live `vk.device` and a valid `next` chain for `vkAllocateMemory`.
    unsafe {
        let types = &vk.mem_props.memoryTypes;
        let idx = (0..vk.mem_props.memoryTypeCount)
            .find(|&i| {
                req.memoryTypeBits & (1 << i) != 0 && types[i as usize].propertyFlags & want == want
            })
            .ok_or_else(|| {
                format!(
                    "no memory type matching bits={:#x} flags={want:#x}",
                    req.memoryTypeBits
                )
            })?;
        let ai = VkMemoryAllocateInfo {
            sType: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
            pNext: next,
            allocationSize: req.size,
            memoryTypeIndex: idx,
        };
        let mut mem = 0;
        vk_ok(
            cmd!(vk, PFN_vkAllocateMemory)(vk.device, &ai, null(), &mut mem),
            "allocate",
        )?;
        let mut cpu = null_mut();
        if map {
            vk_ok(
                cmd!(vk, PFN_vkMapMemory)(vk.device, mem, 0, VK_WHOLE_SIZE, 0, &mut cpu),
                "map",
            )?;
        }
        Ok((mem, cpu.cast()))
    }
}

unsafe fn alloc(vk: &Vk, bytes: u64) -> Result<(VkDeviceMemory, *mut u8), String> {
    let req = VkMemoryRequirements {
        size: bytes,
        alignment: 0,
        memoryTypeBits: 1,
    };
    // SAFETY: caller provides a live `vk.device` and `next` is null.
    unsafe { alloc_for(vk, &req, 0, true, null()) }
}

unsafe fn buffer(
    vk: &Vk,
    mem: (VkDeviceMemory, *mut u8),
    offset: u64,
    bytes: u64,
) -> Result<Buf, String> {
    // SAFETY: caller provides a live `vk.device` and `mem` with at least `offset + bytes` mapped.
    unsafe {
        let ci = VkBufferCreateInfo {
            sType: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
            pNext: null(),
            flags: 0,
            size: bytes,
            usage: VK_BUFFER_USAGE_TRANSFER_SRC_BIT
                | VK_BUFFER_USAGE_TRANSFER_DST_BIT
                | VK_BUFFER_USAGE_STORAGE_BUFFER_BIT,
            sharingMode: VK_SHARING_MODE_EXCLUSIVE,
            queueFamilyIndexCount: 0,
            pQueueFamilyIndices: null(),
        };
        let mut buffer = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateBuffer)(vk.device, &ci, null(), &mut buffer),
            "buffer",
        )?;
        let mut req: VkMemoryRequirements = core::mem::zeroed();
        cmd!(vk, PFN_vkGetBufferMemoryRequirements)(vk.device, buffer, &mut req);
        if !offset.is_multiple_of(req.alignment) || req.size > bytes {
            return Err(format!(
                "buffer requirements {} bytes aligned {} do not fit",
                req.size, req.alignment
            ));
        }
        vk_ok(
            cmd!(vk, PFN_vkBindBufferMemory)(vk.device, buffer, mem.0, offset),
            "bind",
        )?;
        Ok(Buf {
            buffer,
            cpu: mem.1.add(offset as usize).cast(),
            words: (bytes / 4) as usize,
        })
    }
}

unsafe fn descriptors(vk: &Vk, buf: &Buf) -> Result<u32, String> {
    let mut failures = 0;
    // SAFETY: `vk.device` and `buf` are live; all Vulkan C ABI handles and descriptors are valid.
    unsafe {
        let d = vk.device;
        let mut ici = image_info(
            VK_FORMAT_R8G8B8A8_UNORM,
            300,
            200,
            VK_IMAGE_TILING_OPTIMAL,
            0,
        );
        ici.mipLevels = 9;
        ici.arrayLayers = 6;
        let (image, req) = image(vk, &ici)?;
        // mesa's addrlib lays this image out as six layers of a 64 KiB
        // tail and levels of 6, 2 and 1 blocks: 3,932,160 bytes.
        check(
            req.size == 3_932_160 && req.alignment == 65536,
            &format!("image: {} bytes aligned {}", req.size, req.alignment),
            &mut failures,
        );
        let (img_mem, _) = alloc(vk, req.size)?;
        vk_ok(
            cmd!(vk, PFN_vkBindImageMemory)(d, image, img_mem, 0),
            "bind image",
        )?;
        let mut vci: VkImageViewCreateInfo = core::mem::zeroed();
        vci.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO;
        vci.image = image;
        vci.viewType = VK_IMAGE_VIEW_TYPE_2D_ARRAY;
        vci.format = VK_FORMAT_R8G8B8A8_SRGB;
        vci.subresourceRange.levelCount = VK_REMAINING_MIP_LEVELS;
        vci.subresourceRange.layerCount = VK_REMAINING_ARRAY_LAYERS;
        let mut view = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateImageView)(d, &vci, null(), &mut view),
            "image view",
        )?;
        let mut bci: VkBufferViewCreateInfo = core::mem::zeroed();
        bci.sType = VK_STRUCTURE_TYPE_BUFFER_VIEW_CREATE_INFO;
        bci.buffer = buf.buffer;
        bci.format = VK_FORMAT_R32_UINT;
        bci.range = VK_WHOLE_SIZE;
        let mut bview = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateBufferView)(d, &bci, null(), &mut bview),
            "buffer view",
        )?;
        let mut sci: VkSamplerCreateInfo = core::mem::zeroed();
        sci.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO;
        sci.magFilter = VK_FILTER_LINEAR;
        sci.maxLod = VK_LOD_CLAMP_NONE;
        let mut sampler = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateSampler)(d, &sci, null(), &mut sampler),
            "sampler",
        )?;

        let binding = |b, ty| VkDescriptorSetLayoutBinding {
            binding: b,
            descriptorType: ty,
            descriptorCount: 1,
            stageFlags: 0,
            pImmutableSamplers: null(),
        };
        let bindings = [
            binding(0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER),
            binding(1, VK_DESCRIPTOR_TYPE_UNIFORM_TEXEL_BUFFER),
            binding(2, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER_DYNAMIC),
        ];
        let lci = VkDescriptorSetLayoutCreateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
            pNext: null(),
            flags: 0,
            bindingCount: 3,
            pBindings: bindings.as_ptr(),
        };
        let mut layout = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateDescriptorSetLayout)(d, &lci, null(), &mut layout),
            "set layout",
        )?;
        let size = |ty| VkDescriptorPoolSize {
            type_: ty,
            descriptorCount: 2,
        };
        let sizes = [
            size(VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER),
            size(VK_DESCRIPTOR_TYPE_UNIFORM_TEXEL_BUFFER),
            size(VK_DESCRIPTOR_TYPE_STORAGE_BUFFER_DYNAMIC),
        ];
        let pci = VkDescriptorPoolCreateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
            pNext: null(),
            flags: VK_DESCRIPTOR_POOL_CREATE_FREE_DESCRIPTOR_SET_BIT,
            maxSets: 2,
            poolSizeCount: 3,
            pPoolSizes: sizes.as_ptr(),
        };
        let mut pool = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateDescriptorPool)(d, &pci, null(), &mut pool),
            "pool",
        )?;
        let layouts = [layout, layout, layout];
        let mut ai = VkDescriptorSetAllocateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
            pNext: null(),
            descriptorPool: pool,
            descriptorSetCount: 3,
            pSetLayouts: layouts.as_ptr(),
        };
        let mut sets = [0u64; 3];
        let over = cmd!(vk, PFN_vkAllocateDescriptorSets)(d, &ai, sets.as_mut_ptr());
        check(
            over == VK_ERROR_OUT_OF_POOL_MEMORY && sets == [0; 3],
            "a third set does not fit, and nothing is left allocated",
            &mut failures,
        );
        ai.descriptorSetCount = 2;
        vk_ok(
            cmd!(vk, PFN_vkAllocateDescriptorSets)(d, &ai, sets.as_mut_ptr()),
            "two sets",
        )?;
        vk_ok(
            cmd!(vk, PFN_vkFreeDescriptorSets)(d, pool, 1, sets.as_ptr()),
            "free one",
        )?;
        ai.descriptorSetCount = 1;
        vk_ok(
            cmd!(vk, PFN_vkAllocateDescriptorSets)(d, &ai, sets.as_mut_ptr()),
            "its room again",
        )?;

        let ii = VkDescriptorImageInfo {
            sampler,
            imageView: view,
            imageLayout: 0,
        };
        let bi = VkDescriptorBufferInfo {
            buffer: buf.buffer,
            offset: 0,
            range: 256,
        };
        let mut w: [VkWriteDescriptorSet; 3] = core::mem::zeroed();
        for (i, (ty, b)) in [
            (VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 0),
            (VK_DESCRIPTOR_TYPE_UNIFORM_TEXEL_BUFFER, 1),
            (VK_DESCRIPTOR_TYPE_STORAGE_BUFFER_DYNAMIC, 2),
        ]
        .into_iter()
        .enumerate()
        {
            w[i].sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET;
            w[i].dstSet = sets[0];
            w[i].dstBinding = b;
            w[i].descriptorCount = 1;
            w[i].descriptorType = ty;
            w[i].pImageInfo = &ii;
            w[i].pTexelBufferView = &bview;
            w[i].pBufferInfo = &bi;
        }
        cmd!(vk, PFN_vkUpdateDescriptorSets)(d, 3, w.as_ptr(), 0, null());

        let pool_ci = VkCommandPoolCreateInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
            pNext: null(),
            flags: 0,
            queueFamilyIndex: 0,
        };
        let mut cpool = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateCommandPool)(d, &pool_ci, null(), &mut cpool),
            "command pool",
        )?;
        let cai = VkCommandBufferAllocateInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
            pNext: null(),
            commandPool: cpool,
            level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
            commandBufferCount: 1,
        };
        let mut cb = null_mut();
        vk_ok(
            cmd!(vk, PFN_vkAllocateCommandBuffers)(d, &cai, &mut cb),
            "command buffer",
        )?;
        begin(vk, cb)?;
        let offset = 64u32;
        cmd!(vk, PFN_vkCmdBindDescriptorSets)(
            cb,
            VK_PIPELINE_BIND_POINT_COMPUTE,
            0,
            0,
            1,
            sets.as_ptr(),
            1,
            &offset,
        );
        vk_ok(
            cmd!(vk, PFN_vkEndCommandBuffer)(cb),
            "a dynamic set binds with its offset",
        )?;

        cmd!(vk, PFN_vkDestroyCommandPool)(d, cpool, null());
        cmd!(vk, PFN_vkDestroyDescriptorPool)(d, pool, null());
        cmd!(vk, PFN_vkDestroyDescriptorSetLayout)(d, layout, null());
        cmd!(vk, PFN_vkDestroySampler)(d, sampler, null());
        cmd!(vk, PFN_vkDestroyBufferView)(d, bview, null());
        cmd!(vk, PFN_vkDestroyImageView)(d, view, null());
        cmd!(vk, PFN_vkDestroyImage)(d, image, null());
        cmd!(vk, PFN_vkFreeMemory)(d, img_mem, null());
    }
    Ok(failures)
}

unsafe fn draw_state(vk: &Vk, b: &Buf) -> Result<u32, String> {
    let mut failures = 0;
    // SAFETY: `vk` and `b` hold live handles; all Vulkan C ABI structs and pointers are valid.
    unsafe {
        let (d, cbuf) = (vk.device, vk.cbuf);
        let ici = image_info(
            VK_FORMAT_D32_SFLOAT_S8_UINT,
            1920,
            1080,
            VK_IMAGE_TILING_OPTIMAL,
            VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT,
        );
        let (img, req) = image(vk, &ici)?;
        // addrlib: a 32-bit depth plane of 8,847,360 bytes, then an 8-bit
        // stencil plane of 2,621,440, both in 64 KiB blocks.
        check(
            req.size == 11_468_800 && req.alignment == 65536,
            &format!("d32s8 image: {} bytes aligned {}", req.size, req.alignment),
            &mut failures,
        );
        let (img_mem, _) = alloc(vk, req.size)?;
        vk_ok(
            cmd!(vk, PFN_vkBindImageMemory)(d, img, img_mem, 0),
            "bind depth image",
        )?;
        let aspect = VK_IMAGE_ASPECT_DEPTH_BIT | VK_IMAGE_ASPECT_STENCIL_BIT;
        let view = view(vk, img, ici.format, aspect)?;

        begin(vk, cbuf)?;
        let mut att: VkRenderingAttachmentInfo = core::mem::zeroed();
        att.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO;
        att.imageView = view;
        let mut ri: VkRenderingInfo = core::mem::zeroed();
        ri.sType = VK_STRUCTURE_TYPE_RENDERING_INFO;
        ri.renderArea.extent = VkExtent2D {
            width: 1920,
            height: 1080,
        };
        ri.layerCount = 1;
        ri.pDepthAttachment = &att;
        ri.pStencilAttachment = &att;
        cmd!(vk, PFN_vkCmdBeginRendering)(cbuf, &ri);
        let offset = 0u64;
        cmd!(vk, PFN_vkCmdBindVertexBuffers)(cbuf, 0, 1, &b.buffer, &offset);
        cmd!(vk, PFN_vkCmdBindIndexBuffer)(cbuf, b.buffer, 0, VK_INDEX_TYPE_UINT32);
        let vp = VkViewport {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
            minDepth: 0.0,
            maxDepth: 1.0,
        };
        cmd!(vk, PFN_vkCmdSetViewport)(cbuf, 0, 1, &vp);
        cmd!(vk, PFN_vkCmdSetScissor)(cbuf, 0, 1, &ri.renderArea);
        cmd!(vk, PFN_vkCmdSetLineWidth)(cbuf, 2.0);
        cmd!(vk, PFN_vkCmdSetDepthBias)(cbuf, 1.0, 0.0, 1.0);
        cmd!(vk, PFN_vkCmdSetBlendConstants)(cbuf, &[0.5; 4]);
        cmd!(vk, PFN_vkCmdSetDepthBounds)(cbuf, 0.0, 1.0);
        let both = VK_STENCIL_FACE_FRONT_BIT | VK_STENCIL_FACE_BACK_BIT;
        cmd!(vk, PFN_vkCmdSetStencilCompareMask)(cbuf, both, 0xff);
        cmd!(vk, PFN_vkCmdSetStencilWriteMask)(cbuf, both, 0xff);
        cmd!(vk, PFN_vkCmdSetStencilReference)(cbuf, both, 1);
        cmd!(vk, PFN_vkCmdDrawIndexed)(cbuf, 3, 1, 0, 0, 0);
        cmd!(vk, PFN_vkCmdEndRendering)(cbuf);
        let end = cmd!(vk, PFN_vkEndCommandBuffer)(cbuf);
        check(
            end == VK_ERROR_UNKNOWN,
            &format!("a depth-tested indexed draw records to the shader stop (end returns {end})"),
            &mut failures,
        );
        vk_ok(cmd!(vk, PFN_vkResetCommandBuffer)(cbuf, 0), "reset")?;

        let mut ad: VkAttachmentDescription = core::mem::zeroed();
        ad.format = ici.format;
        ad.samples = VK_SAMPLE_COUNT_1_BIT;
        ad.loadOp = VK_ATTACHMENT_LOAD_OP_LOAD;
        ad.stencilLoadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE;
        let r = VkAttachmentReference {
            attachment: 0,
            layout: 0,
        };
        let mut sd: VkSubpassDescription = core::mem::zeroed();
        sd.pDepthStencilAttachment = &r;
        let mut rpi: VkRenderPassCreateInfo = core::mem::zeroed();
        rpi.sType = VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO;
        rpi.attachmentCount = 1;
        rpi.pAttachments = &ad;
        rpi.subpassCount = 1;
        rpi.pSubpasses = &sd;
        let mut pass = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateRenderPass)(d, &rpi, null(), &mut pass),
            "render pass",
        )?;
        let fb = framebuffer(vk, pass, &[view], 1920, 1080)?;
        begin(vk, cbuf)?;
        begin_pass(vk, pass, fb, ri.renderArea, &[]);
        cmd!(vk, PFN_vkCmdSetViewport)(cbuf, 0, 1, &vp);
        cmd!(vk, PFN_vkCmdSetScissor)(cbuf, 0, 1, &ri.renderArea);
        cmd!(vk, PFN_vkCmdDraw)(cbuf, 3, 1, 0, 0);
        cmd!(vk, PFN_vkCmdEndRenderPass)(cbuf);
        let end = cmd!(vk, PFN_vkEndCommandBuffer)(cbuf);
        check(
            end == VK_ERROR_UNKNOWN,
            &format!("a draw in a render pass records to the shader stop (end returns {end})"),
            &mut failures,
        );
        vk_ok(cmd!(vk, PFN_vkResetCommandBuffer)(cbuf, 0), "reset")?;
        cmd!(vk, PFN_vkDestroyFramebuffer)(d, fb, null());
        cmd!(vk, PFN_vkDestroyRenderPass)(d, pass, null());

        // A 3d image: addrlib lays 64x64x64 rgba8 with 7 levels out as 64
        // slices of one 64 KiB block each.
        let mut i3 = image_info(VK_FORMAT_R8G8B8A8_UNORM, 64, 64, VK_IMAGE_TILING_OPTIMAL, 0);
        i3.imageType = VK_IMAGE_TYPE_3D;
        i3.extent.depth = 64;
        i3.mipLevels = 7;
        let (image3, req) = image(vk, &i3)?;
        check(
            req.size == 4_194_304 && req.alignment == 65536,
            &format!("3d image: {} bytes aligned {}", req.size, req.alignment),
            &mut failures,
        );
        cmd!(vk, PFN_vkDestroyImage)(d, image3, null());

        cmd!(vk, PFN_vkDestroyImageView)(d, view, null());
        cmd!(vk, PFN_vkDestroyImage)(d, img, null());
        cmd!(vk, PFN_vkFreeMemory)(d, img_mem, null());
    }
    Ok(failures)
}

fn image_info(
    format: VkFormat,
    width: u32,
    height: u32,
    tiling: VkImageTiling,
    usage: VkImageUsageFlags,
) -> VkImageCreateInfo {
    // SAFETY: the struct is integers and a null pointer.
    let mut ci: VkImageCreateInfo = unsafe { core::mem::zeroed() };
    ci.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO;
    ci.imageType = VK_IMAGE_TYPE_2D;
    ci.format = format;
    ci.extent = VkExtent3D {
        width,
        height,
        depth: 1,
    };
    ci.mipLevels = 1;
    ci.arrayLayers = 1;
    ci.samples = VK_SAMPLE_COUNT_1_BIT;
    ci.tiling = tiling;
    ci.usage = usage;
    ci
}

unsafe fn image(
    vk: &Vk,
    ci: &VkImageCreateInfo,
) -> Result<(VkImage, VkMemoryRequirements), String> {
    // SAFETY: `vk.device` is live and `ci` is a valid `VkImageCreateInfo`.
    unsafe {
        let mut image = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateImage)(vk.device, ci, null(), &mut image),
            "image",
        )?;
        let mut req: VkMemoryRequirements = core::mem::zeroed();
        cmd!(vk, PFN_vkGetImageMemoryRequirements)(vk.device, image, &mut req);
        Ok((image, req))
    }
}

unsafe fn view(
    vk: &Vk,
    image: VkImage,
    format: VkFormat,
    aspect: VkImageAspectFlags,
) -> Result<VkImageView, String> {
    // SAFETY: caller provides a live `vk.device` and valid `image` handle.
    unsafe { view_layers(vk, image, format, aspect, 1) }
}

unsafe fn view_layers(
    vk: &Vk,
    image: VkImage,
    format: VkFormat,
    aspect: VkImageAspectFlags,
    layers: u32,
) -> Result<VkImageView, String> {
    // SAFETY: caller provides a live `vk.device` and valid `image` handle.
    unsafe {
        let mut ci: VkImageViewCreateInfo = core::mem::zeroed();
        ci.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO;
        ci.image = image;
        ci.viewType = if layers > 1 {
            VK_IMAGE_VIEW_TYPE_2D_ARRAY
        } else {
            VK_IMAGE_VIEW_TYPE_2D
        };
        ci.format = format;
        ci.subresourceRange.aspectMask = aspect;
        ci.subresourceRange.levelCount = 1;
        ci.subresourceRange.layerCount = layers;
        let mut view = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateImageView)(vk.device, &ci, null(), &mut view),
            "image view",
        )?;
        Ok(view)
    }
}

unsafe fn framebuffer(
    vk: &Vk,
    pass: VkRenderPass,
    views: &[VkImageView],
    width: u32,
    height: u32,
) -> Result<VkFramebuffer, String> {
    // SAFETY: caller provides a live `vk.device`, `pass`, and attachment `views`.
    unsafe {
        let mut ci: VkFramebufferCreateInfo = core::mem::zeroed();
        ci.sType = VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO;
        ci.renderPass = pass;
        ci.attachmentCount = views.len() as u32;
        ci.pAttachments = views.as_ptr();
        ci.width = width;
        ci.height = height;
        ci.layers = 1;
        let mut fb = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateFramebuffer)(vk.device, &ci, null(), &mut fb),
            "framebuffer",
        )?;
        Ok(fb)
    }
}

unsafe fn begin_pass(
    vk: &Vk,
    pass: VkRenderPass,
    fb: VkFramebuffer,
    area: VkRect2D,
    clears: &[VkClearValue],
) {
    // SAFETY: `vk.cbuf` is recording and `pass`, `fb`, and `clears` are valid for the call.
    unsafe {
        let mut bi: VkRenderPassBeginInfo = core::mem::zeroed();
        bi.sType = VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO;
        bi.renderPass = pass;
        bi.framebuffer = fb;
        bi.renderArea = area;
        bi.clearValueCount = clears.len() as u32;
        bi.pClearValues = clears.as_ptr();
        cmd!(vk, PFN_vkCmdBeginRenderPass)(vk.cbuf, &bi, VK_SUBPASS_CONTENTS_INLINE);
    }
}

fn clear_color(float32: [f32; 4]) -> VkClearValue {
    VkClearValue {
        color: VkClearColorValue { float32 },
    }
}

unsafe fn barrier(vk: &Vk, stages: [VkPipelineStageFlags; 2], access: [VkAccessFlags; 2]) {
    // SAFETY: `vk.cbuf` is recording and `mb` is a valid `VkMemoryBarrier`.
    unsafe {
        let mut mb: VkMemoryBarrier = core::mem::zeroed();
        mb.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER;
        mb.srcAccessMask = access[0];
        mb.dstAccessMask = access[1];
        let (cb, [src, dst]) = (vk.cbuf, stages);
        cmd!(vk, PFN_vkCmdPipelineBarrier)(cb, src, dst, 0, 1, &mb, 0, null(), 0, null());
    }
}

struct HostBuffer {
    buffer: VkBuffer,
    memory: VkDeviceMemory,
    cpu: *mut u8,
}

unsafe fn host_buffer(
    vk: &Vk,
    bytes: u64,
    usage: VkBufferUsageFlags,
) -> Result<HostBuffer, String> {
    // SAFETY: `vk.device` is live; Vulkan C ABI handles and pointers are valid.
    unsafe {
        let ci = VkBufferCreateInfo {
            sType: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
            pNext: null(),
            flags: 0,
            size: bytes,
            usage,
            sharingMode: VK_SHARING_MODE_EXCLUSIVE,
            queueFamilyIndexCount: 0,
            pQueueFamilyIndices: null(),
        };
        let mut b = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateBuffer)(vk.device, &ci, null(), &mut b),
            "buffer",
        )?;
        let mut req: VkMemoryRequirements = core::mem::zeroed();
        cmd!(vk, PFN_vkGetBufferMemoryRequirements)(vk.device, b, &mut req);
        let (m, cpu) = alloc_for(vk, &req, HOST_MEMORY, true, null())?;
        vk_ok(
            cmd!(vk, PFN_vkBindBufferMemory)(vk.device, b, m, 0),
            "bind buffer",
        )?;
        Ok(HostBuffer {
            buffer: b,
            memory: m,
            cpu,
        })
    }
}

struct StorageSets {
    layout: VkDescriptorSetLayout,
    pool: VkDescriptorPool,
    sets: Vec<VkDescriptorSet>,
}

unsafe fn storage_sets(vk: &Vk, bindings: u32, sets: u32) -> Result<StorageSets, String> {
    // SAFETY: `vk.device` is live; descriptor layout, pool, and set arrays match the counts.
    unsafe {
        let d = vk.device;
        let slots: Vec<_> = (0..bindings)
            .map(|binding| VkDescriptorSetLayoutBinding {
                binding,
                descriptorType: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
                descriptorCount: 1,
                stageFlags: VK_SHADER_STAGE_COMPUTE_BIT,
                pImmutableSamplers: null(),
            })
            .collect();
        let dsl_ci = VkDescriptorSetLayoutCreateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
            pNext: null(),
            flags: 0,
            bindingCount: bindings,
            pBindings: slots.as_ptr(),
        };
        let mut dsl = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateDescriptorSetLayout)(d, &dsl_ci, null(), &mut dsl),
            "set layout",
        )?;
        let psize = VkDescriptorPoolSize {
            type_: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
            descriptorCount: bindings * sets,
        };
        let dp_ci = VkDescriptorPoolCreateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
            pNext: null(),
            flags: 0,
            maxSets: sets,
            poolSizeCount: 1,
            pPoolSizes: &psize,
        };
        let mut pool = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateDescriptorPool)(d, &dp_ci, null(), &mut pool),
            "descriptor pool",
        )?;
        let layouts = vec![dsl; sets as usize];
        let ai = VkDescriptorSetAllocateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
            pNext: null(),
            descriptorPool: pool,
            descriptorSetCount: sets,
            pSetLayouts: layouts.as_ptr(),
        };
        let mut out = vec![0; sets as usize];
        vk_ok(
            cmd!(vk, PFN_vkAllocateDescriptorSets)(d, &ai, out.as_mut_ptr()),
            "descriptor sets",
        )?;
        Ok(StorageSets {
            layout: dsl,
            pool,
            sets: out,
        })
    }
}

unsafe fn write_ssbo(vk: &Vk, set: VkDescriptorSet, binding: u32, buf: VkBuffer) {
    // SAFETY: `vk.device`, `set`, and `buf` are live handles matching the write struct.
    unsafe {
        let bi = VkDescriptorBufferInfo {
            buffer: buf,
            offset: 0,
            range: VK_WHOLE_SIZE,
        };
        let mut w: VkWriteDescriptorSet = core::mem::zeroed();
        w.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET;
        w.dstSet = set;
        w.dstBinding = binding;
        w.descriptorCount = 1;
        w.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
        w.pBufferInfo = &bi;
        cmd!(vk, PFN_vkUpdateDescriptorSets)(vk.device, 1, &w, 0, null());
    }
}

struct Pipe {
    modules: Vec<VkShaderModule>,
    layout: VkPipelineLayout,
    pipe: VkPipeline,
}

unsafe fn destroy_pipe(vk: &Vk, p: Pipe) {
    // SAFETY: `vk.device` is live and `p`'s handles are owned here and not used after.
    unsafe {
        cmd!(vk, PFN_vkDestroyPipeline)(vk.device, p.pipe, null());
        cmd!(vk, PFN_vkDestroyPipelineLayout)(vk.device, p.layout, null());
        for m in p.modules {
            cmd!(vk, PFN_vkDestroyShaderModule)(vk.device, m, null());
        }
    }
}

fn words(spv: &[u8]) -> Vec<u32> {
    spv.as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect()
}

unsafe fn shader_module(vk: &Vk, spv: &[u8]) -> Result<VkShaderModule, String> {
    // SAFETY: `vk.device` is live and `words` provides 4-byte-aligned SPIR-V code.
    unsafe {
        let words = words(spv);
        let ci = VkShaderModuleCreateInfo {
            sType: VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            codeSize: words.len() * 4,
            pCode: words.as_ptr(),
        };
        let mut m = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateShaderModule)(vk.device, &ci, null(), &mut m),
            "shader module",
        )?;
        Ok(m)
    }
}

fn stage(stage: VkShaderStageFlagBits, module: VkShaderModule) -> VkPipelineShaderStageCreateInfo {
    VkPipelineShaderStageCreateInfo {
        sType: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
        pNext: null(),
        flags: 0,
        stage,
        module,
        pName: c"main".as_ptr(),
        pSpecializationInfo: null(),
    }
}

unsafe fn pipeline_layout(
    vk: &Vk,
    sets: &[VkDescriptorSetLayout],
    stages: VkShaderStageFlags,
    push_bytes: u32,
) -> Result<VkPipelineLayout, String> {
    // SAFETY: `vk.device` is live and `sets` and `range` live for the call.
    unsafe {
        let range = VkPushConstantRange {
            stageFlags: stages,
            offset: 0,
            size: push_bytes,
        };
        let ci = VkPipelineLayoutCreateInfo {
            sType: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            pNext: null(),
            flags: 0,
            setLayoutCount: sets.len() as u32,
            pSetLayouts: sets.as_ptr(),
            pushConstantRangeCount: u32::from(push_bytes > 0),
            pPushConstantRanges: if push_bytes > 0 { &range } else { null() },
        };
        let mut layout = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreatePipelineLayout)(vk.device, &ci, null(), &mut layout),
            "pipeline layout",
        )?;
        Ok(layout)
    }
}

unsafe fn compute_pipeline(
    vk: &Vk,
    spv: &[u8],
    set_layout: VkDescriptorSetLayout,
    push_bytes: u32,
) -> Result<Pipe, String> {
    // SAFETY: `vk.device` and `set_layout` are live and `spv` is valid SPIR-V.
    unsafe {
        let module = shader_module(vk, spv)?;
        let layout = pipeline_layout(vk, &[set_layout], VK_SHADER_STAGE_COMPUTE_BIT, push_bytes)?;
        let ci = VkComputePipelineCreateInfo {
            sType: VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            stage: stage(VK_SHADER_STAGE_COMPUTE_BIT, module),
            layout,
            basePipelineHandle: 0,
            basePipelineIndex: -1,
        };
        let mut pipe = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateComputePipelines)(vk.device, 0, 1, &ci, null(), &mut pipe),
            "compute pipeline",
        )?;
        Ok(Pipe {
            modules: vec![module],
            layout,
            pipe,
        })
    }
}

unsafe fn push<T>(vk: &Vk, layout: VkPipelineLayout, stages: VkShaderStageFlags, data: &[T]) {
    let bytes = size_of_val(data) as u32;
    // SAFETY: `vk.cbuf` is recording, `layout` is valid, and `data` holds `bytes` initialized bytes.
    unsafe {
        cmd!(vk, PFN_vkCmdPushConstants)(vk.cbuf, layout, stages, 0, bytes, data.as_ptr().cast())
    }
}

unsafe fn dispatch(vk: &Vk, p: &Pipe, set: VkDescriptorSet, constants: &[u32], groups: u32) {
    // SAFETY: `vk.cbuf` is recording and `p`, `set`, and `constants` are valid for compute dispatch.
    unsafe {
        let (cb, point) = (vk.cbuf, VK_PIPELINE_BIND_POINT_COMPUTE);
        cmd!(vk, PFN_vkCmdBindPipeline)(cb, point, p.pipe);
        cmd!(vk, PFN_vkCmdBindDescriptorSets)(cb, point, p.layout, 0, 1, &set, 0, null());
        if !constants.is_empty() {
            push(vk, p.layout, VK_SHADER_STAGE_COMPUTE_BIT, constants);
        }
        cmd!(vk, PFN_vkCmdDispatch)(cb, groups, 1, 1);
    }
}

unsafe fn begin(vk: &Vk, cb: VkCommandBuffer) -> Result<(), String> {
    let info = VkCommandBufferBeginInfo {
        sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
        pNext: null(),
        flags: 0,
        pInheritanceInfo: null(),
    };
    // SAFETY: `cb` is a live command buffer and `info` is valid for `vkBeginCommandBuffer`.
    unsafe { vk_ok(cmd!(vk, PFN_vkBeginCommandBuffer)(cb, &info), "begin") }
}

unsafe fn submit(vk: &Vk, fence: VkFence) -> Result<(), String> {
    let info = VkSubmitInfo {
        sType: VK_STRUCTURE_TYPE_SUBMIT_INFO,
        pNext: null(),
        waitSemaphoreCount: 0,
        pWaitSemaphores: null(),
        pWaitDstStageMask: null(),
        commandBufferCount: 1,
        pCommandBuffers: &vk.cbuf,
        signalSemaphoreCount: 0,
        pSignalSemaphores: null(),
    };
    // SAFETY: `vk.queue`, `vk.cbuf`, and `fence` are live handles valid for submission.
    unsafe {
        vk_ok(
            cmd!(vk, PFN_vkQueueSubmit)(vk.queue, 1, &info, fence),
            "submit",
        )
    }
}

unsafe fn submit_and_wait(vk: &Vk, timeout_ns: u64) -> Result<bool, String> {
    // SAFETY: `vk.device`, `vk.queue`, `vk.cbuf`, and `vk.fence` are live handles.
    unsafe {
        vk_ok(
            cmd!(vk, PFN_vkResetFences)(vk.device, 1, &vk.fence),
            "reset fence",
        )?;
        submit(vk, vk.fence)?;
        match cmd!(vk, PFN_vkWaitForFences)(vk.device, 1, &vk.fence, 1, timeout_ns) {
            VK_SUCCESS => Ok(true),
            VK_TIMEOUT => Ok(false),
            other => Err(format!("vkWaitForFences returned {other}")),
        }
    }
}

unsafe fn execute(vk: &Vk, record: &dyn Fn()) -> Result<bool, String> {
    // SAFETY: `vk` holds live handles and `record` only records valid commands on `vk.cbuf`.
    unsafe {
        begin(vk, vk.cbuf)?;
        record();
        vk_ok(cmd!(vk, PFN_vkEndCommandBuffer)(vk.cbuf), "end")?;
        submit_and_wait(vk, 5_000_000_000)
    }
}

unsafe fn compute_shaders(vk: &Vk) -> Result<u32, String> {
    let mut failures = 0;
    // SAFETY: `vk` holds live handles; all Vulkan C ABI calls and mapped reads/writes stay in bounds.
    unsafe {
        let (d, cbuf) = (vk.device, vk.cbuf);
        let mem = alloc(vk, 256 << 10)?;
        let buf0 = buffer(vk, mem, 0, 16 << 10)?;
        let buf1 = buffer(vk, mem, 16 << 10, 16 << 10)?;
        let buf2 = buffer(vk, mem, 32 << 10, 16 << 10)?;

        let StorageSets {
            layout: dsl,
            pool: dpool,
            sets: dsets,
        } = storage_sets(vk, 2, 3)?;
        for (set, [from, to]) in [[&buf0, &buf1], [&buf1, &buf2], [&buf0, &buf2]]
            .into_iter()
            .enumerate()
        {
            write_ssbo(vk, dsets[set], 0, from.buffer);
            write_ssbo(vk, dsets[set], 1, to.buffer);
        }

        let konst = compute_pipeline(vk, spv!("const_store"), dsl, 0)?;
        let lds = compute_pipeline(vk, spv!("lds_reverse"), dsl, 0)?;
        let arith = compute_pipeline(vk, spv!("arith_loop"), dsl, 16)?;
        let wide = compute_pipeline(vk, spv!("wide_copy"), dsl, 0)?;
        let scalar = compute_pipeline(vk, spv!("scalar_layout"), dsl, 0)?;
        let ind = compute_pipeline(vk, spv!("indirect_push"), dsl, 128)?;

        for i in 0..256usize {
            buf0.cpu.add(i).write_volatile(0);
            buf1.cpu.add(i).write_volatile(0);
        }
        let done1 = execute(vk, &|| {
            dispatch(vk, &konst, dsets[0], &[], 4);
            cmd!(vk, PFN_vkCmdPipelineBarrier)(
                cbuf,
                VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
                VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
                0,
                0,
                null(),
                0,
                null(),
                0,
                null(),
            );
            dispatch(vk, &lds, dsets[0], &[], 4);
        })?;
        check(
            done1,
            "compute const_store + barrier + lds_reverse finishes",
            &mut failures,
        );
        if done1 {
            let const_ok =
                (0..256u32).all(|i| buf0.cpu.add(i as usize).read_volatile() == (0xdead_beef ^ i));
            check(
                const_ok,
                "compute const_store: 256 lanes match 0xdeadbeef ^ idx",
                &mut failures,
            );
            let lds_ok = (0..256u32).all(|i| {
                let wg = i / 64;
                let lid = i % 64;
                let src_idx = wg * 64 + (63 - lid);
                buf1.cpu.add(i as usize).read_volatile() == (0xdead_beef ^ src_idx)
            });
            check(
                lds_ok,
                "compute barrier + lds_reverse: 4 workgroups reversed across 2 waves each",
                &mut failures,
            );
        }

        // A store dispatched with its three counts read from memory, and a
        // shader that stores the counts it is told of, dispatched both ways.
        let grid = compute_pipeline(vk, spv!("grid_store"), dsl, 0)?;
        let HostBuffer {
            buffer: counts,
            memory: counts_mem,
            cpu: counts_cpu,
        } = host_buffer(vk, 64, VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT)?;
        core::ptr::copy_nonoverlapping([4u32, 1, 1].as_ptr(), counts_cpu.add(16).cast(), 3);
        let from_memory = |p: &Pipe| {
            let (cb, point) = (vk.cbuf, VK_PIPELINE_BIND_POINT_COMPUTE);
            cmd!(vk, PFN_vkCmdBindPipeline)(cb, point, p.pipe);
            cmd!(vk, PFN_vkCmdBindDescriptorSets)(cb, point, p.layout, 0, 1, &dsets[0], 0, null());
            cmd!(vk, PFN_vkCmdDispatchIndirect)(cb, counts, 16);
        };
        struct DispatchCase<'a> {
            name: &'a str,
            pipe: &'a Pipe,
            want: u32,
            direct: bool,
        }
        for case in [
            DispatchCase {
                name: "const_store from memory",
                pipe: &konst,
                want: 0xdead_beef_u32,
                direct: false,
            },
            DispatchCase {
                name: "grid_store",
                pipe: &grid,
                want: 0x0004_0101,
                direct: true,
            },
            DispatchCase {
                name: "grid_store from memory",
                pipe: &grid,
                want: 0x0004_0101,
                direct: false,
            },
        ] {
            let DispatchCase {
                name,
                pipe,
                want,
                direct,
            } = case;
            for i in 0..256usize {
                buf0.cpu.add(i).write_volatile(0);
            }
            let done = execute(vk, &|| match direct {
                true => dispatch(vk, pipe, dsets[0], &[], 4),
                false => from_memory(pipe),
            })?;
            check(done, &format!("compute {name} finishes"), &mut failures);
            if done {
                let stored =
                    (0..256u32).all(|i| buf0.cpu.add(i as usize).read_volatile() == want ^ i);
                check(
                    stored,
                    &format!("compute {name}: 256 lanes hold {want:#x} ^ idx"),
                    &mut failures,
                );
            }
        }
        cmd!(vk, PFN_vkDestroyBuffer)(vk.device, counts, null());
        cmd!(vk, PFN_vkFreeMemory)(vk.device, counts_mem, null());

        let n_elems: u32 = 1000;
        let iters: u32 = 16;
        // 1 + 1/64 exact in IEEE-754
        let scale: f32 = 1.015625;
        let bias: f32 = 0.25;
        let sentinel: u32 = 0x55aa_55aa;
        for i in 0..1024usize {
            let v = (i as f32) * 0.125 - 10.0;
            buf1.cpu.add(i).write_volatile(v.to_bits());
            buf2.cpu.add(i).write_volatile(sentinel);
        }
        let pc = [n_elems, iters, scale.to_bits(), bias.to_bits()];
        // 16 groups of 64 are 1024 threads, 24 of them past the end.
        let done2 = execute(vk, &|| dispatch(vk, &arith, dsets[1], &pc, 16))?;
        check(done2, "compute arith_loop finishes", &mut failures);
        if done2 {
            let mut arith_ok = true;
            for i in 0..n_elems as usize {
                let mut expect = (i as f32) * 0.125 - 10.0;
                for _ in 0..iters {
                    expect = expect.mul_add(scale, bias);
                }
                let got = f32::from_bits(buf2.cpu.add(i).read_volatile());
                if got.to_bits() != expect.to_bits() {
                    if arith_ok {
                        println!(
                            "  arith_loop mismatch at {i}: got {got} ({:#010x}) want {expect} ({:#010x})",
                            got.to_bits(),
                            expect.to_bits()
                        );
                    }
                    arith_ok = false;
                }
            }
            let guard_ok =
                (n_elems as usize..1024).all(|i| buf2.cpu.add(i).read_volatile() == sentinel);
            check(
                arith_ok && guard_ok,
                "compute arith_loop: 1000 FMA-loop results bit-exact and 24 OOB lanes untouched",
                &mut failures,
            );
        }

        for i in 0..1024u32 {
            buf0.cpu.add(i as usize).write_volatile(0x1234_0000 + i);
            buf2.cpu.add(i as usize).write_volatile(0);
        }
        let done3 = execute(vk, &|| dispatch(vk, &wide, dsets[2], &[], 4))?;
        check(done3, "compute wide_copy finishes", &mut failures);
        if done3 {
            let masks = [0x1111_1111u32, 0x2222_2222, 0x3333_3333, 0x4444_4444];
            let wide_ok = (0..1024u32).all(|i| {
                let want = (0x1234_0000 + i) ^ masks[(i % 4) as usize];
                buf2.cpu.add(i as usize).read_volatile() == want
            });
            check(
                wide_ok,
                "compute wide_copy: 1024 dwords match widened b128 load/store XOR",
                &mut failures,
            );
        }

        // Vectors at any multiple of four bytes: a block of 18 floats, word
        // k holding k + 1, read as `scalar_layout.comp` lays it out. Small
        // whole numbers, so the sums are exact.
        if vk.scalar_layout {
            let block: Vec<f32> = (1..=18u8).map(f32::from).collect();
            for (i, x) in block.iter().enumerate() {
                buf0.cpu.add(i).write_volatile(x.to_bits());
            }
            for i in 0..192 {
                buf2.cpu.add(i).write_volatile(0);
            }
            let done = execute(vk, &|| dispatch(vk, &scalar, dsets[2], &[], 1))?;
            check(done, "compute scalar_layout finishes", &mut failures);
            if done {
                let (v, arr) = (&block[1..4], [&block[4..7], &block[7..10]]);
                let (sb, w) = (&block[11..14], &block[14..18]);
                let last = [block[0], block[10], w[0]];
                let off = (0..192usize)
                    .filter(|&k| {
                        let (i, c) = (k / 3, k % 3);
                        let want = v[c] * i as f32 + arr[i & 1][c] + sb[c] + w[c + 1] + last[c];
                        f32::from_bits(buf2.cpu.add(k).read_volatile()) != want
                    })
                    .count();
                check(
                    off == 0,
                    &format!("compute scalar_layout: {off} of 192 floats off"),
                    &mut failures,
                );
            }
        }

        let mut push128 = [0u32; 32];
        for (i, w) in push128.iter_mut().enumerate() {
            *w = 0x1000_0000 + i as u32 * 0x0101;
        }
        for i in 0..64usize {
            buf0.cpu.add(i).write_volatile(0);
        }
        let done4 = execute(vk, &|| dispatch(vk, &ind, dsets[0], &push128, 1))?;
        check(done4, "compute indirect_push finishes", &mut failures);
        if done4 {
            let sum = push128[0]
                .wrapping_add(push128[15])
                .wrapping_add(push128[31]);
            let ind_ok = (0..64u32).all(|i| buf0.cpu.add(i as usize).read_volatile() == (sum ^ i));
            check(
                ind_ok,
                "compute indirect_push: 128-byte indirect push constants match across 64 lanes",
                &mut failures,
            );
        }

        for p in [konst, lds, arith, wide, scalar, ind, grid] {
            destroy_pipe(vk, p);
        }
        cmd!(vk, PFN_vkDestroyDescriptorPool)(d, dpool, null());
        cmd!(vk, PFN_vkDestroyDescriptorSetLayout)(d, dsl, null());
        for buf in [buf0.buffer, buf1.buffer, buf2.buffer] {
            cmd!(vk, PFN_vkDestroyBuffer)(d, buf, null());
        }
        cmd!(vk, PFN_vkFreeMemory)(d, mem.0, null());
    }
    Ok(failures)
}

unsafe fn mailbox(vk: &Vk, spv: &[u8], block: &str) -> Result<u32, String> {
    #[repr(C)]
    struct Mailbox {
        asked: u32,
        seq: u32,
        answer: u32,
        taken: u32,
        polls: u32,
    }
    const PATIENCE: u32 = 1 << 24;
    if !vk.coherent_memory {
        return Ok(0);
    }
    let mut failures = 0;
    // SAFETY: `vk` holds live handles; the mapped words lie inside the page allocated here.
    unsafe {
        let d = vk.device;
        let req = VkMemoryRequirements {
            size: 4096,
            alignment: 0,
            memoryTypeBits: !0,
        };
        let coherent = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT
            | VK_MEMORY_PROPERTY_DEVICE_COHERENT_BIT_AMD
            | VK_MEMORY_PROPERTY_DEVICE_UNCACHED_BIT_AMD;
        let mem = alloc_for(vk, &req, coherent, true, null())?;
        let buf = buffer(vk, mem, 0, req.size)?;
        let mb = buf.cpu.cast::<Mailbox>();
        let StorageSets {
            layout: dsl,
            pool: dpool,
            sets: dsets,
        } = storage_sets(vk, 1, 1)?;
        write_ssbo(vk, dsets[0], 0, buf.buffer);
        let pipe = compute_pipeline(vk, spv, dsl, 4)?;
        mb.write_bytes(0, 1);

        begin(vk, vk.cbuf)?;
        dispatch(vk, &pipe, dsets[0], &[PATIENCE], 1);
        vk_ok(cmd!(vk, PFN_vkEndCommandBuffer)(vk.cbuf), "end mailbox")?;
        submit(vk, 0)?;
        let give_up = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let asked = || (&raw const (*mb).asked).read_volatile() == 1;
        while !asked() && std::time::Instant::now() < give_up {
            core::hint::spin_loop();
        }
        let asked = asked();
        (&raw mut (*mb).answer).write_volatile(0x5eed);
        (&raw mut (*mb).seq).write_volatile(1);
        // Write-combined, the two stores could wait in the cpu while the shader polls.
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        vk_ok(cmd!(vk, PFN_vkQueueWaitIdle)(vk.queue), "wait mailbox")?;
        check(
            asked,
            &format!("{block}: the cpu sees the shader's store while the shader runs"),
            &mut failures,
        );
        let polls = (&raw const (*mb).polls).read_volatile();
        check(
            (&raw const (*mb).taken).read_volatile() == 0x5eed && polls < PATIENCE,
            &format!("{block}: the shader takes the answer the cpu stored, after {polls} polls"),
            &mut failures,
        );

        destroy_pipe(vk, pipe);
        cmd!(vk, PFN_vkDestroyDescriptorPool)(d, dpool, null());
        cmd!(vk, PFN_vkDestroyDescriptorSetLayout)(d, dsl, null());
        cmd!(vk, PFN_vkDestroyBuffer)(d, buf.buffer, null());
        cmd!(vk, PFN_vkFreeMemory)(d, mem.0, null());
    }
    Ok(failures)
}

unsafe fn stress_compute(vk: &Vk, stress_secs: u64) -> Result<u32, String> {
    let mut failures = 0;
    // SAFETY: `vk` holds live handles; `out.cpu` is mapped for `threads` u32 words.
    unsafe {
        let d = vk.device;
        let workgroups = 4096u32;
        let threads = workgroups * 64;
        let bytes = threads as u64 * 4;
        let mem = alloc(vk, bytes)?;
        let out = buffer(vk, mem, 0, bytes)?;
        out.cpu.write_volatile(0);

        let StorageSets {
            layout: dsl,
            pool: dpool,
            sets: dsets,
        } = storage_sets(vk, 1, 1)?;
        write_ssbo(vk, dsets[0], 0, out.buffer);
        let pipe = compute_pipeline(vk, spv!("stress_fma"), dsl, 16)?;

        // Keep values bounded in ~[0.1, 2.0] across 8192 FMAs so results stay
        // finite, non-denormal, and easy to verify on the CPU. `a` is 1 - 1/2048, exact.
        let iters = 8192u32;
        let a = 0.999_511_7f32;
        let b = 0.000_5f32;
        let c = 0.000_75f32;
        let constants = [iters, a.to_bits(), b.to_bits(), c.to_bits()];
        begin(vk, vk.cbuf)?;
        dispatch(vk, &pipe, dsets[0], &constants, workgroups);
        vk_ok(cmd!(vk, PFN_vkEndCommandBuffer)(vk.cbuf), "end stress")?;

        std::thread::sleep(std::time::Duration::from_millis(1200));
        eprintln!(
            "[stel-vk-check] stress start: {workgroups}x64 threads, {} iters x 8 FMAs/dispatch for {stress_secs}s",
            iters
        );
        let t0 = std::time::Instant::now();
        let target = std::time::Duration::from_secs(stress_secs);
        let mut dispatches = 0u32;
        while t0.elapsed() < target {
            let ok = submit_and_wait(vk, 10_000_000_000)?;
            if !ok {
                check(false, "stress compute dispatch timed out", &mut failures);
                break;
            }
            dispatches += 1;
        }
        let elapsed = t0.elapsed();
        let total_fmas = dispatches as f64 * threads as f64 * iters as f64 * 8.0;
        let tflops = (total_fmas * 2.0) / elapsed.as_secs_f64() / 1e12;
        eprintln!(
            "[stel-vk-check] stress done: {dispatches} dispatches in {:.2}s ({tflops:.2} TFLOP/s effective)",
            elapsed.as_secs_f64()
        );
        let cpu_lane = |idx: u32| -> f32 {
            let x0_init = ((idx & 255) as f32) * 0.001 + 1.0;
            let mut x = [
                x0_init,
                x0_init + 0.1,
                x0_init + 0.2,
                x0_init + 0.3,
                x0_init + 0.4,
                x0_init + 0.5,
                x0_init + 0.6,
                x0_init + 0.7,
            ];
            for _ in 0..iters {
                for (k, v) in x.iter_mut().enumerate() {
                    let add = if k % 2 == 0 { b } else { c };
                    *v = v.mul_add(a, add);
                }
            }
            x.into_iter().sum()
        };
        let got0 = f32::from_bits(out.cpu.read_volatile());
        let want0 = cpu_lane(0);
        let got_last = f32::from_bits(out.cpu.add((threads - 1) as usize).read_volatile());
        let want_last = cpu_lane(threads - 1);
        let ok =
            dispatches > 0 && (got0 - want0).abs() < 1e-4 && (got_last - want_last).abs() < 1e-4;
        check(
            ok,
            &format!(
                "stress compute: {dispatches} dispatches ({tflops:.2} TFLOP/s), lane0={got0:.4} (want {want0:.4})"
            ),
            &mut failures,
        );

        std::thread::sleep(std::time::Duration::from_millis(2000));

        destroy_pipe(vk, pipe);
        cmd!(vk, PFN_vkDestroyDescriptorPool)(d, dpool, null());
        cmd!(vk, PFN_vkDestroyDescriptorSetLayout)(d, dsl, null());
        cmd!(vk, PFN_vkDestroyBuffer)(d, out.buffer, null());
        cmd!(vk, PFN_vkFreeMemory)(d, mem.0, null());
    }
    Ok(failures)
}

unsafe fn make_render_pass(
    vk: &Vk,
    color_fmt: VkFormat,
    final_layout: VkImageLayout,
    depth_fmt: Option<VkFormat>,
    view_mask: u32,
) -> Result<VkRenderPass, String> {
    // SAFETY: `vk.device` is live and all render pass create-info pointers live for the call.
    unsafe {
        let mut atts: [VkAttachmentDescription; 2] = core::mem::zeroed();
        atts[0].format = color_fmt;
        atts[0].samples = VK_SAMPLE_COUNT_1_BIT;
        atts[0].loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR;
        atts[0].storeOp = VK_ATTACHMENT_STORE_OP_STORE;
        atts[0].stencilLoadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE;
        atts[0].stencilStoreOp = VK_ATTACHMENT_STORE_OP_DONT_CARE;
        atts[0].initialLayout = VK_IMAGE_LAYOUT_UNDEFINED;
        atts[0].finalLayout = final_layout;

        let color_ref = VkAttachmentReference {
            attachment: 0,
            layout: VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
        };
        let depth_ref = VkAttachmentReference {
            attachment: 1,
            layout: VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let mut att_count = 1u32;
        if let Some(df) = depth_fmt {
            atts[1].format = df;
            atts[1].samples = VK_SAMPLE_COUNT_1_BIT;
            atts[1].loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR;
            atts[1].storeOp = VK_ATTACHMENT_STORE_OP_STORE;
            atts[1].stencilLoadOp = VK_ATTACHMENT_LOAD_OP_CLEAR;
            atts[1].stencilStoreOp = VK_ATTACHMENT_STORE_OP_STORE;
            atts[1].initialLayout = VK_IMAGE_LAYOUT_UNDEFINED;
            atts[1].finalLayout = VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL;
            att_count = 2;
        }
        let mut sub: VkSubpassDescription = core::mem::zeroed();
        sub.pipelineBindPoint = VK_PIPELINE_BIND_POINT_GRAPHICS;
        sub.colorAttachmentCount = 1;
        sub.pColorAttachments = &color_ref;
        if depth_fmt.is_some() {
            sub.pDepthStencilAttachment = &depth_ref;
        }
        let mut multiview: VkRenderPassMultiviewCreateInfo = core::mem::zeroed();
        multiview.sType = VK_STRUCTURE_TYPE_RENDER_PASS_MULTIVIEW_CREATE_INFO;
        multiview.subpassCount = 1;
        multiview.pViewMasks = &view_mask;
        let mut rpi: VkRenderPassCreateInfo = core::mem::zeroed();
        rpi.sType = VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO;
        if view_mask != 0 {
            rpi.pNext = (&raw const multiview).cast();
        }
        rpi.attachmentCount = att_count;
        rpi.pAttachments = atts.as_ptr();
        rpi.subpassCount = 1;
        rpi.pSubpasses = &sub;
        let mut rp = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateRenderPass)(vk.device, &rpi, null(), &mut rp),
            "create render pass",
        )?;
        Ok(rp)
    }
}

fn viewport_state(vp: &VkViewport) -> VkPipelineViewportStateCreateInfo {
    VkPipelineViewportStateCreateInfo {
        sType: VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
        pNext: null(),
        flags: 0,
        viewportCount: 1,
        pViewports: vp,
        scissorCount: 1,
        pScissors: &AREA,
    }
}

unsafe fn graphics_pipeline(
    vk: &Vk,
    rp: VkRenderPass,
    [vs, fs]: [&[u8]; 2],
    push_bytes: u32,
    bindings: &[VkVertexInputBindingDescription],
    attrs: &[VkVertexInputAttributeDescription],
    edit: &dyn Fn(&mut VkGraphicsPipelineCreateInfo),
) -> Result<Pipe, String> {
    // SAFETY: `vk.device` and `rp` are live and all pipeline create-info pointers live for the call.
    unsafe {
        let d = vk.device;
        let modules = vec![shader_module(vk, vs)?, shader_module(vk, fs)?];
        let both = VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT;
        let layout = pipeline_layout(vk, &[], both, push_bytes)?;
        let stages = [
            stage(VK_SHADER_STAGE_VERTEX_BIT, modules[0]),
            stage(VK_SHADER_STAGE_FRAGMENT_BIT, modules[1]),
        ];
        let vi = VkPipelineVertexInputStateCreateInfo {
            sType: VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            vertexBindingDescriptionCount: bindings.len() as u32,
            pVertexBindingDescriptions: bindings.as_ptr(),
            vertexAttributeDescriptionCount: attrs.len() as u32,
            pVertexAttributeDescriptions: attrs.as_ptr(),
        };
        let ia = VkPipelineInputAssemblyStateCreateInfo {
            sType: VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            topology: VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
            primitiveRestartEnable: 0,
        };
        let vp = VkViewport {
            x: 0.0,
            y: 0.0,
            width: W as f32,
            height: H as f32,
            minDepth: 0.0,
            maxDepth: 1.0,
        };
        let vps = viewport_state(&vp);
        let rs = VkPipelineRasterizationStateCreateInfo {
            sType: VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            depthClampEnable: 0,
            rasterizerDiscardEnable: 0,
            polygonMode: VK_POLYGON_MODE_FILL,
            cullMode: VK_CULL_MODE_NONE,
            frontFace: VK_FRONT_FACE_COUNTER_CLOCKWISE,
            depthBiasEnable: 0,
            depthBiasConstantFactor: 0.0,
            depthBiasClamp: 0.0,
            depthBiasSlopeFactor: 0.0,
            lineWidth: 1.0,
        };
        let ms = VkPipelineMultisampleStateCreateInfo {
            sType: VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            rasterizationSamples: VK_SAMPLE_COUNT_1_BIT,
            sampleShadingEnable: 0,
            minSampleShading: 1.0,
            pSampleMask: null(),
            alphaToCoverageEnable: 0,
            alphaToOneEnable: 0,
        };
        let mut ds: VkPipelineDepthStencilStateCreateInfo = core::mem::zeroed();
        ds.sType = VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO;
        ds.depthCompareOp = VK_COMPARE_OP_LESS;
        let att_blend = VkPipelineColorBlendAttachmentState {
            blendEnable: 0,
            srcColorBlendFactor: VK_BLEND_FACTOR_ONE,
            dstColorBlendFactor: VK_BLEND_FACTOR_ZERO,
            colorBlendOp: VK_BLEND_OP_ADD,
            srcAlphaBlendFactor: VK_BLEND_FACTOR_ONE,
            dstAlphaBlendFactor: VK_BLEND_FACTOR_ZERO,
            alphaBlendOp: VK_BLEND_OP_ADD,
            colorWriteMask: 0xf,
        };
        let cb = VkPipelineColorBlendStateCreateInfo {
            sType: VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            logicOpEnable: 0,
            logicOp: VK_LOGIC_OP_COPY,
            attachmentCount: 1,
            pAttachments: &att_blend,
            blendConstants: [0.0; 4],
        };
        let mut gp_ci = VkGraphicsPipelineCreateInfo {
            sType: VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            stageCount: 2,
            pStages: stages.as_ptr(),
            pVertexInputState: &vi,
            pInputAssemblyState: &ia,
            pTessellationState: null(),
            pViewportState: &vps,
            pRasterizationState: &rs,
            pMultisampleState: &ms,
            pDepthStencilState: &ds,
            pColorBlendState: &cb,
            pDynamicState: null(),
            layout,
            renderPass: rp,
            subpass: 0,
            basePipelineHandle: 0,
            basePipelineIndex: -1,
        };
        edit(&mut gp_ci);
        let mut pipe = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateGraphicsPipelines)(d, 0, 1, &gp_ci, null(), &mut pipe),
            "graphics pipeline",
        )?;
        Ok(Pipe {
            modules,
            layout,
            pipe,
        })
    }
}

fn dump_and_compare(
    name: &str,
    pixels: &[u8],
    opts: &RunOpts,
    failures: &mut u32,
) -> Result<(), String> {
    if let Some(dir) = &opts.dump_dir {
        std::fs::create_dir_all(dir).map_err(|e| format!("mkdir {dir}: {e}"))?;
        let path = format!("{dir}/{name}.rgba");
        std::fs::write(&path, pixels).map_err(|e| format!("write {path}: {e}"))?;
    }
    if let Some(ref_dir) = &opts.compare_dir {
        let path = format!("{ref_dir}/{name}.rgba");
        let want = std::fs::read(&path).map_err(|e| format!("read ref {path}: {e}"))?;
        if want.len() != pixels.len() {
            check(
                false,
                &format!(
                    "{name}: size mismatch got {} want {}",
                    pixels.len(),
                    want.len()
                ),
                failures,
            );
            return Ok(());
        }
        let mut mismatches = 0usize;
        let mut max_diff = 0u8;
        let mut first_msg = String::new();
        for p in 0..(pixels.len() / 4) {
            let a = &pixels[p * 4..p * 4 + 4];
            let b = &want[p * 4..p * 4 + 4];
            if a != b {
                mismatches += 1;
                for c in 0..4 {
                    max_diff = max_diff.max(a[c].abs_diff(b[c]));
                }
                if first_msg.is_empty() {
                    first_msg =
                        format!("first at ({},{}) got {:?} want {:?}", p % 64, p / 64, a, b);
                }
            }
        }
        check(
            mismatches == 0,
            &format!(
                "{name} vs radv: {mismatches}/{} px differ (max channel diff {max_diff}) {first_msg}",
                pixels.len() / 4
            ),
            failures,
        );
    }
    Ok(())
}

fn px_at(px: &[u8], x: usize, y: usize) -> &[u8] {
    &px[(y * W as usize + x) * 4..][..4]
}

unsafe fn graphics_scenes(vk: &Vk, opts: &RunOpts) -> Result<u32, String> {
    const RGBA8: VkFormat = VK_FORMAT_R8G8B8A8_UNORM;
    const TARGET: VkImageUsageFlags =
        VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
    const COLOR: VkImageAspectFlags = VK_IMAGE_ASPECT_COLOR_BIT;
    const DRAWN: VkPipelineStageFlags = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT;
    const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    let mut failures = 0;
    // SAFETY: `vk` holds live handles; all Vulkan C ABI calls and mapped accesses are valid and in bounds.
    unsafe {
        let (d, cb) = (vk.device, vk.cbuf);

        let lin_ci = image_info(RGBA8, W, H, VK_IMAGE_TILING_LINEAR, TARGET);
        let lin = target(vk, &lin_ci, null(), Place::Alone)?;
        let read_linear = || lin.read();

        let rp_lin = make_render_pass(vk, RGBA8, VK_IMAGE_LAYOUT_GENERAL, None, 0)?;
        let fb_lin = framebuffer(vk, rp_lin, &[lin.view], W, H)?;

        let open = |rp, fb, clears: &[VkClearValue], pipe: &Pipe| {
            begin_pass(vk, rp, fb, AREA, clears);
            cmd!(vk, PFN_vkCmdBindPipeline)(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, pipe.pipe);
        };
        let close = || {
            cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
            drawn_to_host(vk);
        };

        {
            let shaders = [spv!("tri_solid.vert"), spv!("tri_solid.frag")];
            let pipe = graphics_pipeline(vk, rp_lin, shaders, 0, &[], &[], &|_| {})?;
            let ok = execute(vk, &|| {
                open(rp_lin, fb_lin, &[clear_color(SCENE1_CLEAR)], &pipe);
                cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                close();
            })?;
            check(ok, "scene1_solid finishes", &mut failures);
            if ok {
                let px = read_linear();
                let (bg, mid) = (px_at(&px, 0, 0), px_at(&px, 32, 32));
                check(
                    bg == [0, 32, 64, 255] && mid == [255, 128, 64, 255],
                    &format!("scene1_solid pixels: bg={bg:?} mid={mid:?}"),
                    &mut failures,
                );
                dump_and_compare("scene1_solid", &px, opts, &mut failures)?;
            }
            destroy_pipe(vk, pipe);
        }

        {
            let shaders = [spv!("tri_rgb.vert"), spv!("tri_rgb.frag")];
            let pipe = graphics_pipeline(vk, rp_lin, shaders, 0, &[], &[], &|_| {})?;
            let ok = execute(vk, &|| {
                open(rp_lin, fb_lin, &[clear_color(BLACK)], &pipe);
                cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                close();
            })?;
            check(ok, "scene2_rgb finishes", &mut failures);
            if ok {
                let px = read_linear();
                let mid = px_at(&px, 32, 32);
                check(
                    mid[0] > 60 && mid[1] > 60 && mid[2] > 60 && mid[3] == 255,
                    &format!("scene2_rgb center interpolated: mid={mid:?}"),
                    &mut failures,
                );
                dump_and_compare("scene2_rgb", &px, opts, &mut failures)?;
            }
            destroy_pipe(vk, pipe);
        }

        // A pixel shader that takes nothing from its vertices: only where the
        // fragment is, or which way its triangle faces. Scene 1's triangle
        // winds clockwise in the framebuffer, a negative area, which a
        // counter-clockwise front face makes its back (`primsrast.adoc`).
        // A fragment given no colour is discarded.
        type Colour = fn(usize, usize) -> Option<[f32; 4]>;
        struct FragCase {
            name: &'static str,
            frag: &'static [u8],
            colour: Colour,
        }
        let from_the_card = [
            FragCase {
                name: "frag_coord",
                frag: spv!("frag_coord.frag"),
                colour: |x, y| Some([(x as f32 + 0.5) / 64.0, (y as f32 + 0.5) / 64.0, 0.25, 1.0]),
            },
            FragCase {
                name: "front_face",
                frag: spv!("front_face.frag"),
                colour: |_, _| Some([0.0, 0.5, 1.0, 1.0]),
            },
            FragCase {
                name: "kill_call",
                frag: spv!("kill_call.frag"),
                colour: |x, y| {
                    let kept = (x ^ y) & 4 == 0;
                    kept.then_some([(x as f32 + 0.5) / 64.0, (y as f32 + 0.5) / 64.0, 0.75, 1.0])
                },
            },
        ];
        for FragCase { name, frag, colour } in from_the_card {
            let shaders = [spv!("tri_solid.vert"), frag];
            let pipe = graphics_pipeline(vk, rp_lin, shaders, 0, &[], &[], &|_| {})?;
            lin.poison();
            let ok = execute(vk, &|| {
                open(rp_lin, fb_lin, &[clear_color(SCENE1_CLEAR)], &pipe);
                cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                close();
            })
            .map_err(|e| format!("{name}: {e}"))?;
            check(ok, &format!("{name} finishes"), &mut failures);
            if ok {
                let px = read_linear();
                let want = |x, y| {
                    Some(
                        covered(x, y, false)
                            .then(|| colour(x, y))
                            .flatten()
                            .unwrap_or(SCENE1_CLEAR),
                    )
                };
                judged(name, [W, H], &px, &want, &mut failures);
            }
            destroy_pipe(vk, pipe);
        }

        // A triangle wholly beyond the far plane is clipped away, unless
        // depth is clamped or the pipeline says it is not clipped; one that
        // says both clips what it clamps (`VK_EXT_depth_clip_enable`).
        struct DepthClipCase {
            name: &'static str,
            clamp: bool,
            clip: Option<bool>,
            shown: bool,
        }
        let beyond = [
            DepthClipCase {
                name: "beyond_far",
                clamp: false,
                clip: None,
                shown: false,
            },
            DepthClipCase {
                name: "beyond_far_clamped",
                clamp: true,
                clip: None,
                shown: true,
            },
            DepthClipCase {
                name: "beyond_far_clamped_and_clipped",
                clamp: true,
                clip: Some(true),
                shown: false,
            },
            DepthClipCase {
                name: "beyond_far_not_clipped",
                clamp: false,
                clip: Some(false),
                shown: true,
            },
        ];
        for DepthClipCase {
            name,
            clamp,
            clip,
            shown,
        } in beyond
        {
            if (clamp && !vk.depth_clamp) || (clip.is_some() && !vk.depth_clip) {
                continue;
            }
            let said = VkPipelineRasterizationDepthClipStateCreateInfoEXT {
                sType: VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_DEPTH_CLIP_STATE_CREATE_INFO_EXT,
                pNext: null(),
                flags: 0,
                depthClipEnable: clip.unwrap_or(false) as u32,
            };
            let mut rs: VkPipelineRasterizationStateCreateInfo = core::mem::zeroed();
            rs.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO;
            rs.pNext = clip.map_or(null(), |_| (&raw const said).cast());
            rs.depthClampEnable = clamp as u32;
            rs.polygonMode = VK_POLYGON_MODE_FILL;
            rs.cullMode = VK_CULL_MODE_NONE;
            rs.frontFace = VK_FRONT_FACE_COUNTER_CLOCKWISE;
            rs.lineWidth = 1.0;
            let shaders = [spv!("tri_depth.vert"), spv!("tri_depth.frag")];
            let pipe = graphics_pipeline(vk, rp_lin, shaders, 32, &[], &[], &|ci| {
                ci.pRasterizationState = &rs;
            })?;
            let both = VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT;
            let tri: [f32; 8] = [
                ORANGE[0], ORANGE[1], ORANGE[2], ORANGE[3], 1.5, 1.5, 1.5, 0.0,
            ];
            lin.poison();
            let ok = execute(vk, &|| {
                open(rp_lin, fb_lin, &[clear_color(SCENE1_CLEAR)], &pipe);
                push(vk, pipe.layout, both, &tri);
                cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                close();
            })
            .map_err(|e| format!("{name}: {e}"))?;
            check(ok, &format!("{name} finishes"), &mut failures);
            if ok {
                // `tri_depth.vert`'s corners in the framebuffer.
                let corners = [[6.4, 9.6], [57.6, 25.6], [25.6, 57.6]];
                let want = |x, y| {
                    let inside = within(corners, x, y)?;
                    Some(if shown && inside {
                        ORANGE
                    } else {
                        SCENE1_CLEAR
                    })
                };
                judged(name, [W, H], &read_linear(), &want, &mut failures);
            }
            destroy_pipe(vk, pipe);
        }

        {
            let depth = VK_FORMAT_D32_SFLOAT;
            let usage = VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT;
            let d_ci = image_info(depth, W, H, VK_IMAGE_TILING_OPTIMAL, usage);
            let (d_img, d_req) = image(vk, &d_ci)?;
            let (d_mem, _) = alloc_for(
                vk,
                &d_req,
                VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
                false,
                null(),
            )?;
            vk_ok(
                cmd!(vk, PFN_vkBindImageMemory)(d, d_img, d_mem, 0),
                "bind depth image",
            )?;
            let d_view = view(vk, d_img, depth, VK_IMAGE_ASPECT_DEPTH_BIT)?;
            let rp_depth = make_render_pass(vk, RGBA8, VK_IMAGE_LAYOUT_GENERAL, Some(depth), 0)?;
            let fb_depth = framebuffer(vk, rp_depth, &[lin.view, d_view], W, H)?;
            let shaders = [spv!("tri_depth.vert"), spv!("tri_depth.frag")];
            let mut tested: VkPipelineDepthStencilStateCreateInfo = core::mem::zeroed();
            tested.sType = VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO;
            tested.depthTestEnable = 1;
            tested.depthWriteEnable = 1;
            tested.depthCompareOp = VK_COMPARE_OP_LESS;
            let pipe = graphics_pipeline(vk, rp_depth, shaders, 32, &[], &[], &|ci| {
                ci.pDepthStencilState = &tested;
            })?;

            // A triangle's push constants: its colour, the depth of each vertex,
            // and whether it is mirrored. A is red at a constant 0.4. B is cyan,
            // mirrored, tilting from 0.1 on the right, in front of A, to 0.8 on
            // the left, behind it.
            let tri_a: [f32; 8] = [1.0, 0.0, 0.0, 1.0, 0.4, 0.4, 0.4, 0.0];
            let tri_b: [f32; 8] = [0.0, 1.0, 1.0, 1.0, 0.1, 0.8, 0.5, 1.0];
            let clears = [
                clear_color(BLACK),
                VkClearValue {
                    depthStencil: VkClearDepthStencilValue {
                        depth: 1.0,
                        stencil: 0,
                    },
                },
            ];
            let both = VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT;
            let ok = execute(vk, &|| {
                open(rp_depth, fb_depth, &clears, &pipe);
                for tri in [&tri_a, &tri_b] {
                    push(vk, pipe.layout, both, tri);
                    cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                }
                close();
            })?;
            check(ok, "scene3_depth finishes", &mut failures);
            if ok {
                let px = read_linear();
                let count =
                    |rgba: [u8; 4]| px.as_chunks::<4>().0.iter().filter(|p| **p == rgba).count();
                let (red_cnt, cyan_cnt) = (count([255, 0, 0, 255]), count([0, 255, 255, 255]));
                check(
                    red_cnt > 200 && cyan_cnt > 200,
                    &format!("scene3_depth visibility: red={red_cnt}px cyan={cyan_cnt}px"),
                    &mut failures,
                );
                dump_and_compare("scene3_depth", &px, opts, &mut failures)?;
            }
            destroy_pipe(vk, pipe);
            cmd!(vk, PFN_vkDestroyFramebuffer)(d, fb_depth, null());
            cmd!(vk, PFN_vkDestroyRenderPass)(d, rp_depth, null());
            cmd!(vk, PFN_vkDestroyImageView)(d, d_view, null());
            cmd!(vk, PFN_vkDestroyImage)(d, d_img, null());
            cmd!(vk, PFN_vkFreeMemory)(d, d_mem, null());
        }

        {
            let verts: [[f32; 6]; 4] = [
                [-0.75, -0.75, 1.0, 0.0, 0.0, 1.0],
                [0.75, -0.75, 0.0, 1.0, 0.0, 1.0],
                [0.75, 0.75, 0.0, 0.0, 1.0, 1.0],
                [-0.75, 0.75, 1.0, 1.0, 0.0, 1.0],
            ];
            let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
            let (vb_bytes, ib_bytes) = (size_of_val(&verts), size_of_val(&indices));
            let HostBuffer {
                buffer: vb,
                memory: vb_mem,
                cpu: vb_cpu,
            } = host_buffer(vk, vb_bytes as u64, VK_BUFFER_USAGE_VERTEX_BUFFER_BIT)?;
            let HostBuffer {
                buffer: ib,
                memory: ib_mem,
                cpu: ib_cpu,
            } = host_buffer(vk, ib_bytes as u64, VK_BUFFER_USAGE_INDEX_BUFFER_BIT)?;
            core::ptr::copy_nonoverlapping(verts.as_ptr().cast::<u8>(), vb_cpu, vb_bytes);
            core::ptr::copy_nonoverlapping(indices.as_ptr().cast::<u8>(), ib_cpu, ib_bytes);

            let bindings = [VkVertexInputBindingDescription {
                binding: 0,
                stride: size_of_val(&verts[0]) as u32,
                inputRate: VK_VERTEX_INPUT_RATE_VERTEX,
            }];
            let attr = |location, format, offset| VkVertexInputAttributeDescription {
                location,
                binding: 0,
                format,
                offset,
            };
            let attrs = [
                attr(0, VK_FORMAT_R32G32_SFLOAT, 0),
                attr(1, VK_FORMAT_R32G32B32A32_SFLOAT, 8),
            ];
            let shaders = [spv!("tri_vbuf.vert"), spv!("tri_depth.frag")];
            let pipe = graphics_pipeline(vk, rp_lin, shaders, 0, &bindings, &attrs, &|_| {})?;
            let ok = execute(vk, &|| {
                open(rp_lin, fb_lin, &[clear_color(BLACK)], &pipe);
                cmd!(vk, PFN_vkCmdBindVertexBuffers)(cb, 0, 1, &vb, &0);
                cmd!(vk, PFN_vkCmdBindIndexBuffer)(cb, ib, 0, VK_INDEX_TYPE_UINT32);
                cmd!(vk, PFN_vkCmdDrawIndexed)(cb, 6, 1, 0, 0, 0);
                close();
            })?;
            check(ok, "scene4_indexed finishes", &mut failures);
            if ok {
                let px = read_linear();
                let (tl, br) = (px_at(&px, 12, 12), px_at(&px, 52, 52));
                check(
                    tl[0] > 200 && tl[1] < 60 && br[2] > 200 && br[0] < 60,
                    &format!("scene4_indexed quad corners: tl={tl:?} br={br:?}"),
                    &mut failures,
                );
                dump_and_compare("scene4_indexed", &px, opts, &mut failures)?;
            }

            // Two triangles, the second a vertex further on, drawn by direct
            // commands and then by one command reading the same arguments
            // from memory: indexed with a gap between them, then not indexed.
            let indexed_args: [u32; 12] = [3, 1, 0, 0, 0, !0, 3, 1, 0, 1, 0, !0];
            let plain_args: [u32; 8] = [3, 1, 0, 0, 3, 1, 1, 0];
            let HostBuffer {
                buffer: args,
                memory: args_mem,
                cpu: args_cpu,
            } = host_buffer(vk, 128, VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT)?;
            core::ptr::copy_nonoverlapping(indexed_args.as_ptr(), args_cpu.cast::<u32>(), 12);
            core::ptr::copy_nonoverlapping(plain_args.as_ptr(), args_cpu.add(64).cast::<u32>(), 8);
            let pictures = |indexed: bool, indirect: bool| -> Result<Option<Vec<u8>>, String> {
                let ok = execute(vk, &|| {
                    open(rp_lin, fb_lin, &[clear_color(BLACK)], &pipe);
                    cmd!(vk, PFN_vkCmdBindVertexBuffers)(cb, 0, 1, &vb, &0);
                    cmd!(vk, PFN_vkCmdBindIndexBuffer)(cb, ib, 0, VK_INDEX_TYPE_UINT32);
                    match (indexed, indirect) {
                        (true, false) => {
                            cmd!(vk, PFN_vkCmdDrawIndexed)(cb, 3, 1, 0, 0, 0);
                            cmd!(vk, PFN_vkCmdDrawIndexed)(cb, 3, 1, 0, 1, 0);
                        }
                        (true, true) => cmd!(vk, PFN_vkCmdDrawIndexedIndirect)(cb, args, 0, 2, 24),
                        (false, false) => {
                            cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                            cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 1, 0);
                        }
                        (false, true) => cmd!(vk, PFN_vkCmdDrawIndirect)(cb, args, 64, 2, 16),
                    }
                    close();
                })?;
                Ok(ok.then(read_linear))
            };
            for (indexed, name) in [(true, "indexed"), (false, "plain")] {
                let (direct, indirect) = (pictures(indexed, false)?, pictures(indexed, true)?);
                check(
                    direct.is_some() && indirect.is_some(),
                    &format!("scene4_indirect {name} finishes"),
                    &mut failures,
                );
                if let (Some(direct), Some(indirect)) = (direct, indirect) {
                    let off = direct.iter().zip(&indirect).filter(|(a, b)| a != b).count();
                    let lit = direct.chunks(4).filter(|px| px[..3] != [0, 0, 0]).count();
                    check(
                        off == 0 && lit > 1000,
                        &format!(
                            "scene4_indirect {name}: two draws from memory match the \
                             direct ones ({off} bytes differ, {lit} px lit)"
                        ),
                        &mut failures,
                    );
                    let scene = format!("scene4_indirect_{name}");
                    dump_and_compare(&scene, &indirect, opts, &mut failures)?;
                }
            }

            // The quad twice over, as instances 1 and 2 of a shader that
            // places each by its index: where instance 0 would be stays
            // black, drawn directly and from arguments in memory.
            let shaders = [spv!("tri_inst.vert"), spv!("tri_depth.frag")];
            let inst = graphics_pipeline(vk, rp_lin, shaders, 0, &bindings, &attrs, &|_| {})?;
            let instanced_args: [u32; 5] = [6, 2, 0, 0, 1];
            core::ptr::copy_nonoverlapping(instanced_args.as_ptr(), args_cpu.cast::<u32>(), 5);
            let instanced = |indirect: bool| -> Result<Option<Vec<u8>>, String> {
                let ok = execute(vk, &|| {
                    open(rp_lin, fb_lin, &[clear_color(BLACK)], &inst);
                    cmd!(vk, PFN_vkCmdBindVertexBuffers)(cb, 0, 1, &vb, &0);
                    cmd!(vk, PFN_vkCmdBindIndexBuffer)(cb, ib, 0, VK_INDEX_TYPE_UINT32);
                    match indirect {
                        false => cmd!(vk, PFN_vkCmdDrawIndexed)(cb, 6, 2, 0, 0, 1),
                        true => cmd!(vk, PFN_vkCmdDrawIndexedIndirect)(cb, args, 0, 1, 20),
                    }
                    close();
                })?;
                Ok(ok.then(read_linear))
            };
            for (indirect, name) in [(false, "directly"), (true, "from memory")] {
                let px = instanced(indirect)?;
                check(
                    px.is_some(),
                    &format!("scene4_instanced {name} finishes"),
                    &mut failures,
                );
                if let Some(px) = px {
                    let lit = |x| px_at(&px, x, 32)[..3] != [0, 0, 0];
                    check(
                        !lit(8) && lit(24) && lit(40) && !lit(56),
                        &format!(
                            "scene4_instanced {name}: instances 1 and 2 where their index puts \
                             them (lit at x 8, 24, 40, 56: {:?})",
                            [lit(8), lit(24), lit(40), lit(56)]
                        ),
                        &mut failures,
                    );
                    let scene = format!(
                        "scene4_instanced_{}",
                        ["direct", "indirect"][indirect as usize]
                    );
                    dump_and_compare(&scene, &px, opts, &mut failures)?;
                }
            }
            destroy_pipe(vk, inst);
            cmd!(vk, PFN_vkDestroyBuffer)(d, args, null());
            cmd!(vk, PFN_vkFreeMemory)(d, args_mem, null());
            destroy_pipe(vk, pipe);
            cmd!(vk, PFN_vkDestroyBuffer)(d, vb, null());
            cmd!(vk, PFN_vkDestroyBuffer)(d, ib, null());
            cmd!(vk, PFN_vkFreeMemory)(d, vb_mem, null());
            cmd!(vk, PFN_vkFreeMemory)(d, ib_mem, null());
        }

        {
            let opt_ci = image_info(RGBA8, W, H, VK_IMAGE_TILING_OPTIMAL, TARGET);
            let (opt_img, opt_req) = image(vk, &opt_ci)?;
            let (opt_mem, _) = alloc_for(
                vk,
                &opt_req,
                VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
                false,
                null(),
            )?;
            vk_ok(
                cmd!(vk, PFN_vkBindImageMemory)(d, opt_img, opt_mem, 0),
                "bind tiled target",
            )?;
            let opt_view = view(vk, opt_img, RGBA8, COLOR)?;
            let bytes = (W * H * 4) as usize;
            let HostBuffer {
                buffer: rb_buf,
                memory: rb_mem,
                cpu: rb_cpu,
            } = host_buffer(vk, bytes as u64, VK_BUFFER_USAGE_TRANSFER_DST_BIT)?;
            for i in 0..bytes {
                rb_cpu.add(i).write_volatile(0xaa);
            }
            let src_layout = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
            let rp_opt = make_render_pass(vk, RGBA8, src_layout, None, 0)?;
            let fb_opt = framebuffer(vk, rp_opt, &[opt_view], W, H)?;
            let shaders = [spv!("tri_rgb.vert"), spv!("tri_rgb.frag")];
            let pipe = graphics_pipeline(vk, rp_opt, shaders, 0, &[], &[], &|_| {})?;

            let region = VkBufferImageCopy {
                bufferOffset: 0,
                bufferRowLength: 0,
                bufferImageHeight: 0,
                imageSubresource: VkImageSubresourceLayers {
                    aspectMask: COLOR,
                    mipLevel: 0,
                    baseArrayLayer: 0,
                    layerCount: 1,
                },
                imageOffset: VkOffset3D { x: 0, y: 0, z: 0 },
                imageExtent: opt_ci.extent,
            };
            let copying = VK_PIPELINE_STAGE_TRANSFER_BIT;
            let ok = execute(vk, &|| {
                open(
                    rp_opt,
                    fb_opt,
                    &[clear_color([0.125, 0.25, 0.5, 1.0])],
                    &pipe,
                );
                cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
                barrier(
                    vk,
                    [DRAWN, copying],
                    [
                        VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                        VK_ACCESS_TRANSFER_READ_BIT,
                    ],
                );
                cmd!(vk, PFN_vkCmdCopyImageToBuffer)(cb, opt_img, src_layout, rb_buf, 1, &region);
                barrier(
                    vk,
                    [copying, VK_PIPELINE_STAGE_HOST_BIT],
                    [VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT],
                );
            })?;
            check(ok, "scene5_tiled finishes", &mut failures);
            if ok {
                let px: Vec<u8> = (0..bytes).map(|i| rb_cpu.add(i).read_volatile()).collect();
                let (bg, mid) = (px_at(&px, 0, 0), px_at(&px, 32, 32));
                check(
                    bg == [32, 64, 128, 255]
                        && mid[0] > 60
                        && mid[1] > 60
                        && mid[2] > 60
                        && mid[3] == 255,
                    &format!("scene5_tiled untiled pixels: bg={bg:?} mid={mid:?}"),
                    &mut failures,
                );
                dump_and_compare("scene5_tiled", &px, opts, &mut failures)?;
            }
            destroy_pipe(vk, pipe);
            cmd!(vk, PFN_vkDestroyFramebuffer)(d, fb_opt, null());
            cmd!(vk, PFN_vkDestroyRenderPass)(d, rp_opt, null());
            cmd!(vk, PFN_vkDestroyBuffer)(d, rb_buf, null());
            cmd!(vk, PFN_vkFreeMemory)(d, rb_mem, null());
            cmd!(vk, PFN_vkDestroyImageView)(d, opt_view, null());
            cmd!(vk, PFN_vkDestroyImage)(d, opt_img, null());
            cmd!(vk, PFN_vkFreeMemory)(d, opt_mem, null());
        }

        if vk.multiview {
            let mut mv_ci = image_info(RGBA8, W, H, VK_IMAGE_TILING_OPTIMAL, TARGET);
            mv_ci.arrayLayers = 2;
            let (mv_img, mv_req) = image(vk, &mv_ci)?;
            let (mv_mem, _) = alloc_for(
                vk,
                &mv_req,
                VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
                false,
                null(),
            )?;
            vk_ok(
                cmd!(vk, PFN_vkBindImageMemory)(d, mv_img, mv_mem, 0),
                "bind multiview target",
            )?;
            let mv_view = view_layers(vk, mv_img, RGBA8, COLOR, 2)?;
            let layer_bytes = (W * H * 4) as usize;
            let HostBuffer {
                buffer: rb_buf,
                memory: rb_mem,
                cpu: rb_cpu,
            } = host_buffer(vk, 2 * layer_bytes as u64, VK_BUFFER_USAGE_TRANSFER_DST_BIT)?;
            for i in 0..2 * layer_bytes {
                rb_cpu.add(i).write_volatile(0xaa);
            }
            let src_layout = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
            let rp_mv = make_render_pass(vk, RGBA8, src_layout, None, 0b11)?;
            let fb_mv = framebuffer(vk, rp_mv, &[mv_view], W, H)?;
            let shaders = [spv!("tri_solid.vert"), spv!("tri_view.frag")];
            let pipe = graphics_pipeline(vk, rp_mv, shaders, 0, &[], &[], &|_| {})?;
            let region = |layer: u32| VkBufferImageCopy {
                bufferOffset: layer as u64 * layer_bytes as u64,
                bufferRowLength: 0,
                bufferImageHeight: 0,
                imageSubresource: VkImageSubresourceLayers {
                    aspectMask: COLOR,
                    mipLevel: 0,
                    baseArrayLayer: layer,
                    layerCount: 1,
                },
                imageOffset: VkOffset3D { x: 0, y: 0, z: 0 },
                imageExtent: mv_ci.extent,
            };
            let regions = [region(0), region(1)];
            let copying = VK_PIPELINE_STAGE_TRANSFER_BIT;
            let ok = execute(vk, &|| {
                open(rp_mv, fb_mv, &[clear_color([0.0, 0.0, 1.0, 1.0])], &pipe);
                cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
                barrier(
                    vk,
                    [DRAWN, copying],
                    [
                        VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                        VK_ACCESS_TRANSFER_READ_BIT,
                    ],
                );
                cmd!(vk, PFN_vkCmdCopyImageToBuffer)(
                    cb,
                    mv_img,
                    src_layout,
                    rb_buf,
                    2,
                    regions.as_ptr(),
                );
                barrier(
                    vk,
                    [copying, VK_PIPELINE_STAGE_HOST_BIT],
                    [VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT],
                );
            })?;
            check(ok, "scene6_multiview finishes", &mut failures);
            if ok {
                let px: Vec<u8> = (0..2 * layer_bytes)
                    .map(|i| rb_cpu.add(i).read_volatile())
                    .collect();
                let (l0, l1) = px.split_at(layer_bytes);
                let seen = [
                    px_at(l0, 0, 0),
                    px_at(l0, 32, 32),
                    px_at(l1, 0, 0),
                    px_at(l1, 32, 32),
                ];
                check(
                    seen == [
                        [0, 0, 255, 255],
                        [255, 0, 0, 255],
                        [0, 0, 255, 255],
                        [0, 255, 0, 255],
                    ],
                    &format!("scene6_multiview layers (bg, mid) by view: {seen:?}"),
                    &mut failures,
                );
            }
            destroy_pipe(vk, pipe);
            cmd!(vk, PFN_vkDestroyFramebuffer)(d, fb_mv, null());
            cmd!(vk, PFN_vkDestroyRenderPass)(d, rp_mv, null());
            cmd!(vk, PFN_vkDestroyBuffer)(d, rb_buf, null());
            cmd!(vk, PFN_vkFreeMemory)(d, rb_mem, null());
            cmd!(vk, PFN_vkDestroyImageView)(d, mv_view, null());
            cmd!(vk, PFN_vkDestroyImage)(d, mv_img, null());
            cmd!(vk, PFN_vkFreeMemory)(d, mv_mem, null());
        }

        failures += floor_scenes(vk, &lin, rp_lin, fb_lin)?;
        failures += border_scenes(vk, &lin, rp_lin, fb_lin)?;
        failures += depth_sampled_scenes(vk, &lin, rp_lin, fb_lin)?;
        failures += line_scenes(vk, &lin, rp_lin, fb_lin)?;
        failures += divisor_scenes(vk, &lin, rp_lin, fb_lin)?;
        failures += xfb_scenes(vk, rp_lin, fb_lin)?;

        failures += sized_scene(vk, "strip_64x64", [64, 64], true)?;
        for size in [[1264, 40], [632, 20], [316, 10], [158, 5], [79, 3]] {
            let [w, h] = size;
            failures += sized_scene(vk, &format!("list_{w}x{h}"), size, false)?;
            failures += sized_scene(vk, &format!("strip_{w}x{h}"), size, true)?;
        }

        cmd!(vk, PFN_vkDestroyFramebuffer)(d, fb_lin, null());
        cmd!(vk, PFN_vkDestroyRenderPass)(d, rp_lin, null());
        free_target(vk, lin);
    }
    Ok(failures)
}

/// A line from `a` to `b`, in pixels.
type Line = [[f32; 2]; 2];

/// How near an edge of its rule a pixel's centre may lie and still be
/// judged: a sixteenth of a pixel is the least a rasterizer resolves
/// (`lineSubPixelPrecisionBits`), and half that is left as room.
const NEAR: f32 = 1.0 / 32.0;

/// Whether a line makes pixel (x, y)'s fragment by the diamond rule
/// (`primsrast.adoc`, Bresenham line segment rasterization): the segment
/// meets the diamond about the pixel's centre, of half a pixel's reach
/// along the axes, and does not end in it. Nothing where the rule turns
/// on less than `NEAR`.
fn diamond_rule([a, b]: Line, x: usize, y: usize) -> Option<bool> {
    let c = [x as f32 + 0.5, y as f32 + 0.5];
    let reach = |t: f32| {
        (0..2)
            .map(|k| (a[k] + t * (b[k] - a[k]) - c[k]).abs())
            .sum::<f32>()
    };
    // The reach along a segment is least at an end or where it crosses
    // the centre's row or column.
    let crossings = (0..2)
        .map(|k| (c[k] - a[k]) / (b[k] - a[k]))
        .filter(|t| (0.0..=1.0).contains(t));
    let least = crossings
        .chain([0.0, 1.0])
        .map(reach)
        .fold(f32::MAX, f32::min);
    let end = reach(1.0);
    if (least - 0.5).abs() < NEAR || (end - 0.5).abs() < NEAR {
        return None;
    }
    Some(least < 0.5 && end > 0.5)
}

/// Whether a line one pixel wide makes pixel (x, y)'s fragment as a
/// rectangle about it (`primsrast.adoc`, basic line segment rasterization):
/// the centre lies between the line's ends and within half a pixel of it.
/// Nothing where the centre is within `NEAR` of the rectangle's edge.
fn rectangle_rule([a, b]: Line, x: usize, y: usize) -> Option<bool> {
    let (d, r) = (
        [b[0] - a[0], b[1] - a[1]],
        [x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]],
    );
    let length = d[0].hypot(d[1]);
    let along = (r[0] * d[0] + r[1] * d[1]) / length;
    let aside = (r[0] * d[1] - r[1] * d[0]) / length;
    let inside = [along, length - along, 0.5 - aside.abs()];
    if inside.iter().any(|m| m.abs() < NEAR) {
        return None;
    }
    Some(inside.iter().all(|&m| m > 0.0))
}

/// Four lines one pixel wide, level, upright, at 45 degrees and at a
/// slope of a third, their ends on sixteenths of a pixel and inside a
/// diamond: drawn as the card draws lines unasked, by the diamond rule and
/// as rectangles, and judged by the rule of each. Unasked is the diamond
/// rule's lines here, where `strictLines` is false. No centre is too near
/// to call, and the two rules part at both ends of every line: the diamond
/// rule makes the pixel a line starts in and not the one it ends in, a
/// rectangle the one whose centre it reaches past.
/// Four instance slots in a row (`tri_inst.vert` puts instance i a quarter
/// of the width further right), each a square coloured by an attribute
/// that steps per instance. By the vertex input address calculation
/// (`fxvertex.adoc`) instance i reads element `first + (i - first) /
/// divisor` of its binding, and the first instance's for every i when the
/// divisor is 0. Drawn with divisors 1, 2, 3 and 0, from the first slot
/// and from later ones; a slot no instance reaches stays black.
unsafe fn divisor_scenes(
    vk: &Vk,
    lin: &Target,
    rp_lin: VkRenderPass,
    fb_lin: VkFramebuffer,
) -> Result<u32, String> {
    const COLOURS: [[f32; 4]; 4] = [
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        [1.0, 1.0, 0.0, 1.0],
    ];
    const SQUARE: [[f32; 2]; 6] = [
        [-1.0, -1.0],
        [1.0, -1.0],
        [1.0, 1.0],
        [-1.0, -1.0],
        [1.0, 1.0],
        [-1.0, 1.0],
    ];
    struct DivisorDraw {
        divisor: u32,
        first: u32,
        count: u32,
    }
    const DRAWS: [DivisorDraw; 4] = [
        DivisorDraw {
            divisor: 1,
            first: 0,
            count: 4,
        },
        DivisorDraw {
            divisor: 2,
            first: 0,
            count: 4,
        },
        DivisorDraw {
            divisor: 3,
            first: 1,
            count: 3,
        },
        DivisorDraw {
            divisor: 0,
            first: 2,
            count: 2,
        },
    ];
    const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    if !vk.divisor {
        return Ok(0);
    }
    let mut failures = 0;
    // SAFETY: `vk`, `lin`, `rp_lin`, and `fb_lin` are live; host copies fit their allocated buffers.
    unsafe {
        let (d, cb) = (vk.device, vk.cbuf);
        let usage = VK_BUFFER_USAGE_VERTEX_BUFFER_BIT;
        let HostBuffer {
            buffer: square,
            memory: square_mem,
            cpu: square_cpu,
        } = host_buffer(vk, size_of_val(&SQUARE) as u64, usage)?;
        let HostBuffer {
            buffer: colours,
            memory: colours_mem,
            cpu: colours_cpu,
        } = host_buffer(vk, size_of_val(&COLOURS) as u64, usage)?;
        core::ptr::copy_nonoverlapping(SQUARE.as_ptr(), square_cpu.cast(), SQUARE.len());
        core::ptr::copy_nonoverlapping(COLOURS.as_ptr(), colours_cpu.cast(), COLOURS.len());
        let bindings = [
            VkVertexInputBindingDescription {
                binding: 0,
                stride: 8,
                inputRate: VK_VERTEX_INPUT_RATE_VERTEX,
            },
            VkVertexInputBindingDescription {
                binding: 1,
                stride: 16,
                inputRate: VK_VERTEX_INPUT_RATE_INSTANCE,
            },
        ];
        let attrs = [
            VkVertexInputAttributeDescription {
                location: 0,
                binding: 0,
                format: VK_FORMAT_R32G32_SFLOAT,
                offset: 0,
            },
            VkVertexInputAttributeDescription {
                location: 1,
                binding: 1,
                format: VK_FORMAT_R32G32B32A32_SFLOAT,
                offset: 0,
            },
        ];
        for DivisorDraw {
            divisor,
            first,
            count,
        } in DRAWS
        {
            let name = format!("divisor_{divisor}_from_{first}");
            let step = VkVertexInputBindingDivisorDescription {
                binding: 1,
                divisor,
            };
            let said = VkPipelineVertexInputDivisorStateCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_DIVISOR_STATE_CREATE_INFO,
                pNext: null(),
                vertexBindingDivisorCount: 1,
                pVertexBindingDivisors: &step,
            };
            let vi = VkPipelineVertexInputStateCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
                pNext: (&raw const said).cast(),
                flags: 0,
                vertexBindingDescriptionCount: 2,
                pVertexBindingDescriptions: bindings.as_ptr(),
                vertexAttributeDescriptionCount: 2,
                pVertexAttributeDescriptions: attrs.as_ptr(),
            };
            let shaders = [spv!("tri_inst.vert"), spv!("tri_depth.frag")];
            let pipe = graphics_pipeline(vk, rp_lin, shaders, 0, &bindings, &attrs, &|gp| {
                gp.pVertexInputState = &vi;
            })?;
            lin.poison();
            let ok = execute(vk, &|| {
                begin_pass(vk, rp_lin, fb_lin, AREA, &[clear_color(BLACK)]);
                cmd!(vk, PFN_vkCmdBindPipeline)(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, pipe.pipe);
                let (buffers, offsets) = ([square, colours], [0, 0]);
                cmd!(vk, PFN_vkCmdBindVertexBuffers)(cb, 0, 2, buffers.as_ptr(), offsets.as_ptr());
                cmd!(vk, PFN_vkCmdDraw)(cb, 6, count, 0, first);
                cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
                drawn_to_host(vk);
            })
            .map_err(|e| format!("{name}: {e}"))?;
            check(ok, &format!("{name} finishes"), &mut failures);
            if ok {
                let px = lin.read();
                let element = |i: u32| match divisor {
                    0 => first,
                    _ => first + (i - first) / divisor,
                };
                let to_byte = |c: f32| (c * 255.0) as u8;
                let seen: Vec<&[u8]> = (0..4).map(|s| px_at(&px, 8 + 16 * s, 32)).collect();
                let want: Vec<[u8; 4]> = (0..4u32)
                    .map(|i| match (first..first + count).contains(&i) {
                        true => COLOURS[element(i) as usize].map(to_byte),
                        false => BLACK.map(to_byte),
                    })
                    .collect();
                check(
                    seen.iter().zip(&want).all(|(s, w)| *s == w),
                    &format!("{name}: slots read {seen:?}, the rule says {want:?}"),
                    &mut failures,
                );
            }
            destroy_pipe(vk, pipe);
        }
        cmd!(vk, PFN_vkDestroyBuffer)(d, square, null());
        cmd!(vk, PFN_vkDestroyBuffer)(d, colours, null());
        cmd!(vk, PFN_vkFreeMemory)(d, square_mem, null());
        cmd!(vk, PFN_vkFreeMemory)(d, colours_mem, null());
    }
    Ok(failures)
}

/// What a capture holds: buffer 0 a vertex's position every 16 bytes,
/// buffer 1 its colour in the second half of every 32 (`xfb.vert`), each
/// vertex's outputs being its index as exact floats.
struct Capture {
    pos: *mut u8,
    colour: *mut u8,
    counters: *mut u8,
}

const POISON: u8 = 0xab;

impl Capture {
    /// The index of the vertex in slot `k` of buffer 0, if its position
    /// is one `xfb.vert` makes.
    unsafe fn vertex(&self, k: usize) -> Option<u32> {
        // SAFETY: caller guarantees `k` is within the mapped `pos` buffer and 4-byte aligned.
        let word = |at: usize| unsafe { self.pos.add(at).cast::<f32>().read_volatile() };
        let i = word(k * 16);
        let whole = [word(k * 16 + 4), word(k * 16 + 8), word(k * 16 + 12)] == [-i, 0.5, 1.0];
        (whole && i >= 0.0 && i.fract() == 0.0).then_some(i as u32)
    }

    /// Whether slot `k` of buffer 1 holds vertex `v`'s colour after 16
    /// bytes left as they were.
    unsafe fn coloured(&self, k: usize, v: u32) -> bool {
        // SAFETY: caller guarantees `k` is within the mapped `colour` buffer.
        let at = |b: usize| unsafe { self.colour.add(k * 32 + b).read_volatile() };
        // SAFETY: caller guarantees `k` is within the mapped `colour` buffer and `b` is 4-byte aligned.
        let word = |b: usize| unsafe { self.colour.add(k * 32 + b).cast::<f32>().read_volatile() };
        let i = v as f32;
        (0..16).all(|b| at(b) == POISON)
            && [word(16), word(20), word(24), word(28)] == [i + 0.5, 2.0 * i, 0.25 * i, 7.0]
    }

    unsafe fn counter(&self, b: usize) -> u32 {
        // SAFETY: caller guarantees `b` is within the mapped `counters` buffer.
        unsafe { self.counters.add(4 * b).cast::<u32>().read_volatile() }
    }

    /// The first slot, from `from` up to `to`, of buffer `b` (with its
    /// stride) that was written.
    unsafe fn first_written(&self, b: usize, from: usize, to: usize) -> Option<usize> {
        let (base, stride) = [(self.pos, 16), (self.colour, 32)][b];
        let poisoned = |k: usize| {
            // SAFETY: caller guarantees `from..to` lies within the mapped buffer `b`.
            (0..stride).all(|i| unsafe { base.add(k * stride + i).read_volatile() } == POISON)
        };
        (from..to).find(|&k| !poisoned(k))
    }
}

/// Whether the triangle written is the one expected: its vertices in the
/// same winding, from any of them (`vertexpostproc.adoc`).
fn same_winding(written: [u32; 3], want: [u32; 3]) -> bool {
    (0..3).any(|r| (0..3).all(|j| written[j] == want[(j + r) % 3]))
}

/// The triangles a list or strip of `n` vertices from `first` draws, each
/// in its topology's winding (`drawing.adoc`): a strip's odd triangles
/// as (i, i + 2, i + 1).
fn triangles(strip: bool, first: u32, n: u32) -> Vec<[u32; 3]> {
    match strip {
        false => (0..n / 3)
            .map(|t| [0, 1, 2].map(|j| first + 3 * t + j))
            .collect(),
        true => (0..n.saturating_sub(2))
            .map(|i| [i, i + 1 + i % 2, i + 2 - i % 2].map(|v| first + v))
            .collect(),
    }
}

/// Transform feedback (`vertexpostproc.adoc`): a vertex shader's outputs
/// captured, primitive by primitive in order, with rasterization off.
/// - A list into both buffers: every triangle in order, in its winding,
///   the colour after a gap the capture leaves as it was; the counters
///   say how far each buffer was written.
/// - Resumed from those counters: appended after them.
/// - Into a position buffer with room for two triangles and a little:
///   the third is written to neither buffer, and each counter ends where
///   its buffer's writes end.
/// - A strip, each triangle apart, in the strip's winding.
/// - A list of 200,000 triangles, more subgroups than the card's 12-bit
///   ordered id counts: still every one in order.
unsafe fn xfb_scenes(vk: &Vk, rp_lin: VkRenderPass, fb_lin: VkFramebuffer) -> Result<u32, String> {
    const WIDE: u32 = 600_000;
    if !vk.xfb {
        return Ok(0);
    }
    let mut failures = 0;
    // SAFETY: `vk`, `rp_lin`, and `fb_lin` are live; mapped transform feedback buffers cover `WIDE` slots.
    unsafe {
        let d = vk.device;
        let usage = VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_BUFFER_BIT_EXT;
        let HostBuffer {
            buffer: pos_buf,
            memory: pos_mem,
            cpu: pos,
        } = host_buffer(vk, u64::from(WIDE) * 16, usage)?;
        let HostBuffer {
            buffer: colour_buf,
            memory: colour_mem,
            cpu: colour,
        } = host_buffer(vk, u64::from(WIDE) * 32, usage)?;
        let counted = VK_BUFFER_USAGE_TRANSFORM_FEEDBACK_COUNTER_BUFFER_BIT_EXT;
        let HostBuffer {
            buffer: counter_buf,
            memory: counter_mem,
            cpu: counters,
        } = host_buffer(vk, 16, counted)?;
        core::ptr::write_bytes(counters, POISON, 16);
        let cap = Capture {
            pos,
            colour,
            counters,
        };
        let poison = |bytes: usize| {
            core::ptr::write_bytes(pos, POISON, bytes * 16);
            core::ptr::write_bytes(colour, POISON, bytes * 32);
        };
        let pipes: Vec<Pipe> = [false, true]
            .into_iter()
            .map(|strip| xfb_pipeline(vk, rp_lin, strip))
            .collect::<Result<_, _>>()?;
        // One run: buffers bound with buffer 0 holding `room` bytes, each
        // draw `(first, n)` captured, counters read at the start or not and
        // written at the end.
        let run = |strip: bool, room: u64, resume: bool, draws: &[(u32, u32)]| {
            execute(vk, &|| {
                let cb = vk.cbuf;
                begin_pass(vk, rp_lin, fb_lin, AREA, &[clear_color([0.0; 4])]);
                let graphics = VK_PIPELINE_BIND_POINT_GRAPHICS;
                cmd!(vk, PFN_vkCmdBindPipeline)(cb, graphics, pipes[strip as usize].pipe);
                let buffers = [pos_buf, colour_buf];
                let offsets = [0, 0];
                let sizes = [room, VK_WHOLE_SIZE];
                let bind = cmd!(vk, PFN_vkCmdBindTransformFeedbackBuffersEXT);
                bind(cb, 0, 2, buffers.as_ptr(), offsets.as_ptr(), sizes.as_ptr());
                let (counter_bufs, counter_offsets) = ([counter_buf; 2], [0, 4]);
                let from = if resume {
                    counter_bufs.as_ptr()
                } else {
                    null()
                };
                cmd!(vk, PFN_vkCmdBeginTransformFeedbackEXT)(
                    cb,
                    0,
                    2,
                    from,
                    counter_offsets.as_ptr(),
                );
                for &(first, n) in draws {
                    cmd!(vk, PFN_vkCmdDraw)(cb, n, 1, first, 0);
                }
                let to = counter_bufs.as_ptr();
                cmd!(vk, PFN_vkCmdEndTransformFeedbackEXT)(cb, 0, 2, to, counter_offsets.as_ptr());
                cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
                barrier(
                    vk,
                    [
                        VK_PIPELINE_STAGE_TRANSFORM_FEEDBACK_BIT_EXT,
                        VK_PIPELINE_STAGE_HOST_BIT,
                    ],
                    [
                        VK_ACCESS_TRANSFORM_FEEDBACK_WRITE_BIT_EXT
                            | VK_ACCESS_TRANSFORM_FEEDBACK_COUNTER_WRITE_BIT_EXT,
                        VK_ACCESS_HOST_READ_BIT,
                    ],
                );
            })
        };
        let whole = u64::from(WIDE) * 16;

        poison(400);
        let ok = run(false, whole, false, &[(0, 300)])?;
        check(ok, "xfb_list finishes", &mut failures);
        let tris = triangles(false, 0, 300);
        let (written, gap) = judge_capture(&cap, &tris, 400);
        check(
            written == 100 && gap,
            &format!(
                "xfb_list: {written} of 100 triangles in order and winding, the rest untouched: {gap}"
            ),
            &mut failures,
        );
        let counts = (cap.counter(0), cap.counter(1));
        check(
            counts == (4800, 9600),
            &format!("xfb_list counters {counts:?}, want (4800, 9600)"),
            &mut failures,
        );

        let ok = run(false, whole, true, &[(300, 30)])?;
        check(ok, "xfb_resume finishes", &mut failures);
        let tris = triangles(false, 0, 330);
        let (written, gap) = judge_capture(&cap, &tris, 400);
        check(
            written == 110 && gap,
            &format!(
                "xfb_resume: {written} of 110 triangles, appended after the counters, then untouched: {gap}"
            ),
            &mut failures,
        );

        poison(400);
        let ok = run(false, 100, false, &[(0, 300)])?;
        check(ok, "xfb_overflow finishes", &mut failures);
        let tris = triangles(false, 0, 6);
        let (written, gap) = judge_capture(&cap, &tris, 400);
        check(
            written == 2 && gap,
            &format!(
                "xfb_overflow: {written} of 2 triangles, none past what buffer 0 holds: {gap}"
            ),
            &mut failures,
        );
        let counts = (cap.counter(0), cap.counter(1));
        check(
            counts == (96, 192),
            &format!("xfb_overflow counters {counts:?}, where each buffer's writes end: (96, 192)"),
            &mut failures,
        );

        poison(400);
        let ok = run(true, whole, false, &[(0, 32)])?;
        check(ok, "xfb_strip finishes", &mut failures);
        let tris = triangles(true, 0, 32);
        let (written, gap) = judge_capture(&cap, &tris, 400);
        check(
            written == 30 && gap,
            &format!(
                "xfb_strip: {written} of 30 triangles, each apart in the strip's winding: {gap}"
            ),
            &mut failures,
        );

        let ok = run(false, whole, false, &[(0, WIDE)])?;
        check(ok, "xfb_wide finishes", &mut failures);
        let off = (0..WIDE as usize).find(|&k| cap.vertex(k).is_none_or(|v| v / 3 != k as u32 / 3));
        check(
            ok && off.is_none(),
            &format!("xfb_wide: 200000 triangles each in its place, first off {off:?}"),
            &mut failures,
        );

        for pipe in pipes {
            destroy_pipe(vk, pipe);
        }
        for (b, m) in [
            (pos_buf, pos_mem),
            (colour_buf, colour_mem),
            (counter_buf, counter_mem),
        ] {
            cmd!(vk, PFN_vkDestroyBuffer)(d, b, null());
            cmd!(vk, PFN_vkFreeMemory)(d, m, null());
        }
    }
    Ok(failures)
}

/// How many of `tris` lead the capture, each in its slot, order and
/// winding, with the colour whole; and whether every slot after them, up
/// to `slots`, was left untouched in both buffers.
unsafe fn judge_capture(cap: &Capture, tris: &[[u32; 3]], slots: usize) -> (usize, bool) {
    // SAFETY: caller guarantees `cap` maps at least `slots` entries and `3 * tris.len() <= slots`.
    unsafe {
        let written = tris
            .iter()
            .enumerate()
            .take_while(|&(t, want)| {
                let vs = [0, 1, 2].map(|j| cap.vertex(3 * t + j));
                let Some(vs) = vs.into_iter().collect::<Option<Vec<u32>>>() else {
                    return false;
                };
                let coloured = (0..3).all(|j| cap.coloured(3 * t + j, vs[j]));
                coloured && same_winding([vs[0], vs[1], vs[2]], *want)
            })
            .count();
        let end = 3 * written;
        let gap = cap.first_written(0, end, slots).is_none()
            && cap.first_written(1, end, slots).is_none();
        (written, gap)
    }
}

/// `xfb.vert` with no vertex input, drawing a list or a strip, with
/// rasterization off.
unsafe fn xfb_pipeline(vk: &Vk, rp: VkRenderPass, strip: bool) -> Result<Pipe, String> {
    // SAFETY: `vk.device` and `rp` are live and the state structs live for `graphics_pipeline`.
    unsafe {
        let mut ia: VkPipelineInputAssemblyStateCreateInfo = core::mem::zeroed();
        ia.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO;
        ia.topology = match strip {
            true => VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP,
            false => VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
        };
        let mut rs: VkPipelineRasterizationStateCreateInfo = core::mem::zeroed();
        rs.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO;
        rs.rasterizerDiscardEnable = 1;
        rs.polygonMode = VK_POLYGON_MODE_FILL;
        rs.cullMode = VK_CULL_MODE_NONE;
        rs.frontFace = VK_FRONT_FACE_COUNTER_CLOCKWISE;
        rs.lineWidth = 1.0;
        let shaders = [spv!("xfb.vert"), spv!("tri_depth.frag")];
        graphics_pipeline(vk, rp, shaders, 0, &[], &[], &|gp| {
            gp.pInputAssemblyState = &ia;
            gp.pRasterizationState = &rs;
        })
    }
}

unsafe fn line_scenes(
    vk: &Vk,
    lin: &Target,
    rp_lin: VkRenderPass,
    fb_lin: VkFramebuffer,
) -> Result<u32, String> {
    const LINES: [Line; 4] = [
        [[8.6875, 20.5], [40.6875, 20.5]],
        [[50.5, 40.3125], [50.5, 8.3125]],
        [[8.6875, 30.6875], [24.6875, 46.6875]],
        [[30.6875, 44.5], [60.6875, 54.5]],
    ];
    type Rule = fn(Line, usize, usize) -> Option<bool>;
    struct LineScene {
        name: &'static str,
        mode: Option<VkLineRasterizationMode>,
        rule: Rule,
    }
    let mut scenes = vec![LineScene {
        name: "lines",
        mode: None,
        rule: diamond_rule,
    }];
    if vk.line_modes {
        scenes.push(LineScene {
            name: "lines_bresenham",
            mode: Some(VK_LINE_RASTERIZATION_MODE_BRESENHAM),
            rule: diamond_rule,
        });
        scenes.push(LineScene {
            name: "lines_rectangular",
            mode: Some(VK_LINE_RASTERIZATION_MODE_RECTANGULAR),
            rule: rectangle_rule,
        });
    }
    let mut failures = 0;
    // SAFETY: `vk`, `lin`, `rp_lin`, and `fb_lin` are live; all Vulkan C ABI structs live for each call.
    unsafe {
        let cb = vk.cbuf;
        for LineScene { name, mode, rule } in scenes {
            let mut said: VkPipelineRasterizationLineStateCreateInfo = core::mem::zeroed();
            said.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_LINE_STATE_CREATE_INFO;
            said.lineRasterizationMode = mode.unwrap_or_default();
            let mut rs: VkPipelineRasterizationStateCreateInfo = core::mem::zeroed();
            rs.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO;
            rs.pNext = mode.map_or(null(), |_| (&raw const said).cast());
            rs.polygonMode = VK_POLYGON_MODE_FILL;
            rs.cullMode = VK_CULL_MODE_NONE;
            rs.frontFace = VK_FRONT_FACE_COUNTER_CLOCKWISE;
            rs.lineWidth = 1.0;
            let mut ia: VkPipelineInputAssemblyStateCreateInfo = core::mem::zeroed();
            ia.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO;
            ia.topology = VK_PRIMITIVE_TOPOLOGY_LINE_LIST;
            let shaders = [spv!("line.vert"), spv!("tri_solid.frag")];
            let pipe = graphics_pipeline(vk, rp_lin, shaders, 16, &[], &[], &|gp| {
                gp.pRasterizationState = &rs;
                gp.pInputAssemblyState = &ia;
            })?;
            let both = VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT;
            lin.poison();
            let ok = execute(vk, &|| {
                begin_pass(vk, rp_lin, fb_lin, AREA, &[clear_color(SCENE1_CLEAR)]);
                cmd!(vk, PFN_vkCmdBindPipeline)(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, pipe.pipe);
                for [a, b] in LINES {
                    push(vk, pipe.layout, both, &[a[0], a[1], b[0], b[1]]);
                    cmd!(vk, PFN_vkCmdDraw)(cb, 2, 1, 0, 0);
                }
                cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
                drawn_to_host(vk);
            })
            .map_err(|e| format!("{name}: {e}"))?;
            check(ok, &format!("{name} finishes"), &mut failures);
            if ok {
                // The lines do not meet: a pixel is one line's or nobody's.
                let want = |x, y| {
                    let made: Option<Vec<bool>> = LINES.iter().map(|&l| rule(l, x, y)).collect();
                    Some(if made?.contains(&true) {
                        ORANGE
                    } else {
                        SCENE1_CLEAR
                    })
                };
                judged(name, [W, H], &lin.read(), &want, &mut failures);
            }
            destroy_pipe(vk, pipe);
        }
    }
    Ok(failures)
}

/// One set of one combined image sampler, which the pixel stage reads, and
/// a pipeline layout of that set alone.
struct SamplerSet {
    set_layout: VkDescriptorSetLayout,
    pool: VkDescriptorPool,
    set: VkDescriptorSet,
    layout: VkPipelineLayout,
}

unsafe fn sampler_set(vk: &Vk) -> Result<SamplerSet, String> {
    // SAFETY: `vk.device` is live and all descriptor create/allocate structs are valid.
    unsafe {
        let d = vk.device;
        let binding = VkDescriptorSetLayoutBinding {
            binding: 0,
            descriptorType: VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
            descriptorCount: 1,
            stageFlags: VK_SHADER_STAGE_FRAGMENT_BIT,
            pImmutableSamplers: null(),
        };
        let lci = VkDescriptorSetLayoutCreateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
            pNext: null(),
            flags: 0,
            bindingCount: 1,
            pBindings: &binding,
        };
        let mut set_layout = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateDescriptorSetLayout)(d, &lci, null(), &mut set_layout),
            "border set layout",
        )?;
        let size = VkDescriptorPoolSize {
            type_: VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
            descriptorCount: 1,
        };
        let pci = VkDescriptorPoolCreateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
            pNext: null(),
            flags: 0,
            maxSets: 1,
            poolSizeCount: 1,
            pPoolSizes: &size,
        };
        let mut pool = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateDescriptorPool)(d, &pci, null(), &mut pool),
            "border pool",
        )?;
        let ai = VkDescriptorSetAllocateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
            pNext: null(),
            descriptorPool: pool,
            descriptorSetCount: 1,
            pSetLayouts: &set_layout,
        };
        let mut set = 0;
        vk_ok(
            cmd!(vk, PFN_vkAllocateDescriptorSets)(d, &ai, &mut set),
            "border set",
        )?;
        let layout = pipeline_layout(vk, &[set_layout], VK_SHADER_STAGE_FRAGMENT_BIT, 0)?;
        Ok(SamplerSet {
            set_layout,
            pool,
            set,
            layout,
        })
    }
}

unsafe fn destroy_sampler_set(vk: &Vk, one: SamplerSet) {
    // SAFETY: `vk.device` is live and `one`'s handles are owned here and not used after.
    unsafe {
        let d = vk.device;
        cmd!(vk, PFN_vkDestroyPipelineLayout)(d, one.layout, null());
        cmd!(vk, PFN_vkDestroyDescriptorPool)(d, one.pool, null());
        cmd!(vk, PFN_vkDestroyDescriptorSetLayout)(d, one.set_layout, null());
    }
}

/// The set's sampler and view, read in shader-read-only layout.
unsafe fn write_sampler(vk: &Vk, set: VkDescriptorSet, sampler: VkSampler, view: VkImageView) {
    // SAFETY: `vk.device`, `set`, `sampler`, and `view` are live handles matching the write struct.
    unsafe {
        let ii = VkDescriptorImageInfo {
            sampler,
            imageView: view,
            imageLayout: VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
        };
        let mut w: VkWriteDescriptorSet = core::mem::zeroed();
        w.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET;
        w.dstSet = set;
        w.descriptorCount = 1;
        w.descriptorType = VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;
        w.pImageInfo = &ii;
        cmd!(vk, PFN_vkUpdateDescriptorSets)(vk.device, 1, &w, 0, null());
    }
}

/// A triangle drawn into a depth image, which is then read as a texture by
/// a quad reaching past it (`textures.adoc`: a depth view's texel is its
/// depth, then 0, 0, 1). Once nearest at each texel's centre, and once
/// filtered at the corner a texel shares with three others, which weighs
/// the four alike; for each depth format a texture can be. With stencil,
/// the triangle also writes its reference there, and the stencil plane is
/// read through a view of its own: an unsigned texel (`textures.adoc`, a
/// stencil view's texel is its stencil value, then 0, 0, 1).
unsafe fn depth_sampled_scenes(
    vk: &Vk,
    lin: &Target,
    rp_lin: VkRenderPass,
    fb_lin: VkFramebuffer,
) -> Result<u32, String> {
    const RGBA8: VkFormat = VK_FORMAT_R8G8B8A8_UNORM;
    // `tri_depth.vert`'s corners in the framebuffer, and the depths given them.
    const CORNERS: [[f32; 2]; 3] = [[6.4, 9.6], [57.6, 25.6], [25.6, 57.6]];
    const DEPTHS: [f32; 3] = [0.1, 0.8, 0.5];
    const REFERENCE: u32 = 0x5a;
    // The depth at texel (x, y): the plane through the corners, or the
    // clear outside the triangle; none where its centre is near an edge.
    let depth_at = |x: usize, y: usize| -> Option<f32> {
        if !within(CORNERS, x, y)? {
            return Some(1.0);
        }
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let area = |[ax, ay]: [f32; 2], [bx, by]: [f32; 2], [cx, cy]: [f32; 2]| {
            (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
        };
        let [a, b, c] = CORNERS;
        let whole = area(a, b, c);
        let p = [px, py];
        let weights = [area(p, b, c), area(a, p, c), area(a, b, p)];
        Some((0..3).map(|i| weights[i] / whole * DEPTHS[i]).sum())
    };
    // The stencil at texel (x, y), as the read shows it: the reference
    // inside the triangle, the clear outside.
    let stencil_at = |x: usize, y: usize| -> Option<f32> {
        let s = if within(CORNERS, x, y)? { REFERENCE } else { 0 };
        Some(s as f32 / 255.0)
    };
    let mut failures = 0;
    // SAFETY: `vk`, `lin`, `rp_lin`, and `fb_lin` are live; all Vulkan C ABI calls and mappings are valid.
    unsafe {
        let (d, cb) = (vk.device, vk.cbuf);
        let one = sampler_set(vk)?;
        let mut ia: VkPipelineInputAssemblyStateCreateInfo = core::mem::zeroed();
        ia.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO;
        ia.topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP;
        let shaders = [spv!("quad_solid.vert"), spv!("stencil_read.frag")];
        let stencil_read = graphics_pipeline(vk, rp_lin, shaders, 0, &[], &[], &|gp| {
            gp.layout = one.layout;
            gp.pInputAssemblyState = &ia;
        })?;
        struct DepthReadSpec {
            how: &'static str,
            frag: &'static [u8],
            filter: VkFilter,
        }
        struct DepthRead {
            how: &'static str,
            pipe: Pipe,
            sampler: VkSampler,
        }
        let mut reads = Vec::new();
        for DepthReadSpec { how, frag, filter } in [
            DepthReadSpec {
                how: "nearest",
                frag: spv!("depth_read.frag"),
                filter: VK_FILTER_NEAREST,
            },
            DepthReadSpec {
                how: "between",
                frag: spv!("depth_between.frag"),
                filter: VK_FILTER_LINEAR,
            },
        ] {
            let shaders = [spv!("quad_solid.vert"), frag];
            let pipe = graphics_pipeline(vk, rp_lin, shaders, 0, &[], &[], &|gp| {
                gp.layout = one.layout;
                gp.pInputAssemblyState = &ia;
            })?;
            let mut sci: VkSamplerCreateInfo = core::mem::zeroed();
            sci.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO;
            sci.magFilter = filter;
            sci.minFilter = filter;
            sci.addressModeU = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
            sci.addressModeV = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
            sci.addressModeW = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
            let mut sampler = 0;
            vk_ok(
                cmd!(vk, PFN_vkCreateSampler)(d, &sci, null(), &mut sampler),
                "depth sampler",
            )?;
            reads.push(DepthRead { how, pipe, sampler });
        }
        let mut tested: VkPipelineDepthStencilStateCreateInfo = core::mem::zeroed();
        tested.sType = VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO;
        tested.depthTestEnable = 1;
        tested.depthWriteEnable = 1;
        tested.depthCompareOp = VK_COMPARE_OP_LESS;
        tested.front = VkStencilOpState {
            failOp: VK_STENCIL_OP_KEEP,
            passOp: VK_STENCIL_OP_REPLACE,
            depthFailOp: VK_STENCIL_OP_KEEP,
            compareOp: VK_COMPARE_OP_ALWAYS,
            compareMask: 0xff,
            writeMask: 0xff,
            reference: REFERENCE,
        };
        tested.back = tested.front;
        let tri: [f32; 8] = [1.0, 0.0, 0.0, 1.0, DEPTHS[0], DEPTHS[1], DEPTHS[2], 0.0];
        let clears = [
            clear_color([0.0, 0.0, 0.0, 1.0]),
            VkClearValue {
                depthStencil: VkClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            },
        ];
        let both = VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT;
        let graphics = VK_PIPELINE_BIND_POINT_GRAPHICS;
        struct DepthFormatCase {
            name: &'static str,
            depth: VkFormat,
            stencil: bool,
        }
        for DepthFormatCase {
            name: format_name,
            depth,
            stencil,
        } in [
            DepthFormatCase {
                name: "d32",
                depth: VK_FORMAT_D32_SFLOAT,
                stencil: false,
            },
            DepthFormatCase {
                name: "d16",
                depth: VK_FORMAT_D16_UNORM,
                stencil: false,
            },
            DepthFormatCase {
                name: "d32s8",
                depth: VK_FORMAT_D32_SFLOAT_S8_UINT,
                stencil: true,
            },
        ] {
            let aspects = if stencil {
                VK_IMAGE_ASPECT_DEPTH_BIT | VK_IMAGE_ASPECT_STENCIL_BIT
            } else {
                VK_IMAGE_ASPECT_DEPTH_BIT
            };
            let mut tested = tested;
            tested.stencilTestEnable = stencil as VkBool32;
            let usage = VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT | VK_IMAGE_USAGE_SAMPLED_BIT;
            let ci = image_info(depth, W, H, VK_IMAGE_TILING_OPTIMAL, usage);
            let (img, req) = image(vk, &ci)?;
            let (mem, _) = alloc_for(vk, &req, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT, false, null())?;
            vk_ok(
                cmd!(vk, PFN_vkBindImageMemory)(d, img, mem, 0),
                "bind depth texture",
            )?;
            let d_view = view(vk, img, depth, VK_IMAGE_ASPECT_DEPTH_BIT)?;
            let target = match stencil {
                true => view(vk, img, depth, aspects)?,
                false => d_view,
            };
            let rp = make_render_pass(vk, RGBA8, VK_IMAGE_LAYOUT_GENERAL, Some(depth), 0)?;
            let fb = framebuffer(vk, rp, &[lin.view, target], W, H)?;
            let shaders = [spv!("tri_depth.vert"), spv!("tri_depth.frag")];
            let pipe = graphics_pipeline(vk, rp, shaders, 32, &[], &[], &|ci| {
                ci.pDepthStencilState = &tested;
            })?;
            let mut to_read: VkImageMemoryBarrier = core::mem::zeroed();
            to_read.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER;
            to_read.srcAccessMask = VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT;
            to_read.dstAccessMask = VK_ACCESS_SHADER_READ_BIT;
            to_read.oldLayout = VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL;
            to_read.newLayout = VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
            to_read.srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
            to_read.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
            to_read.image = img;
            to_read.subresourceRange.aspectMask = aspects;
            to_read.subresourceRange.levelCount = 1;
            to_read.subresourceRange.layerCount = 1;
            let ok = execute(vk, &|| {
                begin_pass(vk, rp, fb, AREA, &clears);
                cmd!(vk, PFN_vkCmdBindPipeline)(cb, graphics, pipe.pipe);
                push(vk, pipe.layout, both, &tri);
                cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
                cmd!(vk, PFN_vkCmdPipelineBarrier)(
                    cb,
                    VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT,
                    VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT,
                    0,
                    0,
                    null(),
                    0,
                    null(),
                    1,
                    &to_read,
                );
            })?;
            check(ok, &format!("depth_{format_name} drawn"), &mut failures);
            let s_view = match stencil {
                true => Some(view(vk, img, depth, VK_IMAGE_ASPECT_STENCIL_BIT)?),
                false => None,
            };
            struct PlaneRead<'a> {
                how: &'static str,
                read: &'a Pipe,
                sampler: VkSampler,
                plane: VkImageView,
            }
            let planes = reads.iter().map(|r| PlaneRead {
                how: r.how,
                read: &r.pipe,
                sampler: r.sampler,
                plane: d_view,
            });
            let nearest = reads[0].sampler;
            let stencil_plane = s_view.map(|plane| PlaneRead {
                how: "stencil",
                read: &stencil_read,
                sampler: nearest,
                plane,
            });
            for PlaneRead {
                how,
                read,
                sampler,
                plane,
            } in planes.chain(stencil_plane)
            {
                let name = format!("depth_{format_name}_{how}");
                write_sampler(vk, one.set, sampler, plane);
                lin.poison();
                let ok = execute(vk, &|| {
                    begin_pass(vk, rp_lin, fb_lin, AREA, &[clear_color(SCENE1_CLEAR)]);
                    cmd!(vk, PFN_vkCmdBindPipeline)(cb, graphics, read.pipe);
                    let set = &one.set;
                    cmd!(vk, PFN_vkCmdBindDescriptorSets)(
                        cb,
                        graphics,
                        one.layout,
                        0,
                        1,
                        set,
                        0,
                        null(),
                    );
                    cmd!(vk, PFN_vkCmdDraw)(cb, 4, 1, 0, 0);
                    cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
                    drawn_to_host(vk);
                })
                .map_err(|e| format!("{name}: {e}"))?;
                check(ok, &format!("{name} finishes"), &mut failures);
                if ok {
                    // The quad covers pixels 8 to 55 each way. Between,
                    // a pixel reads the mean of its texel and the three
                    // above and left of it.
                    let want = |x: usize, y: usize| {
                        let quad = 8..56;
                        if !quad.contains(&x) || !quad.contains(&y) {
                            return Some(SCENE1_CLEAR);
                        }
                        let red = match how {
                            "between" => {
                                let four = [(x - 1, y - 1), (x, y - 1), (x - 1, y), (x, y)];
                                four.iter()
                                    .map(|&(i, j)| depth_at(i, j))
                                    .sum::<Option<f32>>()?
                                    / 4.0
                            }
                            "stencil" => stencil_at(x, y)?,
                            _ => depth_at(x, y)?,
                        };
                        Some([red, 0.0, 0.0, 1.0])
                    };
                    judged(&name, [W, H], &lin.read(), &want, &mut failures);
                }
            }
            destroy_pipe(vk, pipe);
            cmd!(vk, PFN_vkDestroyFramebuffer)(d, fb, null());
            cmd!(vk, PFN_vkDestroyRenderPass)(d, rp, null());
            cmd!(vk, PFN_vkDestroyImageView)(d, d_view, null());
            if stencil {
                cmd!(vk, PFN_vkDestroyImageView)(d, target, null());
            }
            if let Some(v) = s_view {
                cmd!(vk, PFN_vkDestroyImageView)(d, v, null());
            }
            cmd!(vk, PFN_vkDestroyImage)(d, img, null());
            cmd!(vk, PFN_vkFreeMemory)(d, mem, null());
        }
        destroy_pipe(vk, stencil_read);
        for DepthRead { pipe, sampler, .. } in reads {
            destroy_pipe(vk, pipe);
            cmd!(vk, PFN_vkDestroySampler)(d, sampler, null());
        }
        destroy_sampler_set(vk, one);
    }
    Ok(failures)
}

/// A texture of sixteen texels drawn over the middle half of the target by
/// a quad that reaches past it, so the quad's rim samples outside: nearest
/// texels inside, the sampler's border colour around them (`textures.adoc`,
/// wrapping: clamp to border replaces a texel outside the image). Once for
/// each predefined colour a float texture can tell apart, and for two
/// colours of the samplers' own, held at once.
unsafe fn border_scenes(
    vk: &Vk,
    lin: &Target,
    rp_lin: VkRenderPass,
    fb_lin: VkFramebuffer,
) -> Result<u32, String> {
    const RGBA8: VkFormat = VK_FORMAT_R8G8B8A8_UNORM;
    const TEXELS: u32 = 4;
    let texel = |i: usize, j: usize| [i as u8 * 60 + 20, j as u8 * 60 + 20, 100, 255];
    let mut failures = 0;
    // SAFETY: `vk`, `lin`, `rp_lin`, and `fb_lin` are live; `up_cpu` maps 64 bytes for the 4x4 texture.
    unsafe {
        let (d, cb) = (vk.device, vk.cbuf);
        let usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT;
        let ci = image_info(RGBA8, TEXELS, TEXELS, VK_IMAGE_TILING_OPTIMAL, usage);
        let (img, req) = image(vk, &ci)?;
        let (mem, _) = alloc_for(vk, &req, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT, false, null())?;
        vk_ok(
            cmd!(vk, PFN_vkBindImageMemory)(d, img, mem, 0),
            "bind texture",
        )?;
        let img_view = view(vk, img, RGBA8, VK_IMAGE_ASPECT_COLOR_BIT)?;
        let HostBuffer {
            buffer: up_buf,
            memory: up_mem,
            cpu: up_cpu,
        } = host_buffer(vk, 64, VK_BUFFER_USAGE_TRANSFER_SRC_BIT)?;
        for k in 0..16 {
            for (c, v) in texel(k % 4, k / 4).into_iter().enumerate() {
                up_cpu.add(k * 4 + c).write_volatile(v);
            }
        }
        let region = VkBufferImageCopy {
            bufferOffset: 0,
            bufferRowLength: 0,
            bufferImageHeight: 0,
            imageSubresource: VkImageSubresourceLayers {
                aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
                mipLevel: 0,
                baseArrayLayer: 0,
                layerCount: 1,
            },
            imageOffset: VkOffset3D { x: 0, y: 0, z: 0 },
            imageExtent: ci.extent,
        };
        let copying = VK_PIPELINE_STAGE_TRANSFER_BIT;
        let dst = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
        let ok = execute(vk, &|| {
            cmd!(vk, PFN_vkCmdCopyBufferToImage)(cb, up_buf, img, dst, 1, &region);
            barrier(
                vk,
                [copying, VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT],
                [VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_SHADER_READ_BIT],
            );
        })?;
        check(ok, "border texture upload finishes", &mut failures);

        let one = sampler_set(vk)?;
        let (set, layout) = (one.set, one.layout);
        let mut ia: VkPipelineInputAssemblyStateCreateInfo = core::mem::zeroed();
        ia.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO;
        ia.topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP;
        let shaders = [spv!("quad_solid.vert"), spv!("border.frag")];
        let pipe = graphics_pipeline(vk, rp_lin, shaders, 0, &[], &[], &|gp| {
            gp.layout = layout;
            gp.pInputAssemblyState = &ia;
        })?;

        // A sampler that reads nearest texels and clamps to its border, the
        // colour one Vulkan names or, given four floats, its own.
        let sampler = |border: VkBorderColor, own: Option<[f32; 4]>| -> Result<VkSampler, String> {
            let mut custom: VkSamplerCustomBorderColorCreateInfoEXT = core::mem::zeroed();
            custom.sType = VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT;
            custom.customBorderColor = VkClearColorValue {
                float32: own.unwrap_or_default(),
            };
            let mut sci: VkSamplerCreateInfo = core::mem::zeroed();
            sci.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO;
            sci.pNext = own.map_or(null(), |_| (&raw const custom).cast());
            sci.magFilter = VK_FILTER_NEAREST;
            sci.minFilter = VK_FILTER_NEAREST;
            sci.addressModeU = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER;
            sci.addressModeV = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER;
            sci.addressModeW = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER;
            sci.borderColor = border;
            let mut s = 0;
            vk_ok(
                cmd!(vk, PFN_vkCreateSampler)(d, &sci, null(), &mut s),
                "border sampler",
            )?;
            Ok(s)
        };
        struct BorderScene {
            name: &'static str,
            sampler: VkSampler,
            border: [f32; 4],
        }
        let mut scenes = vec![
            BorderScene {
                name: "border_transparent_black",
                sampler: sampler(VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK, None)?,
                border: [0.0; 4],
            },
            BorderScene {
                name: "border_opaque_white",
                sampler: sampler(VK_BORDER_COLOR_FLOAT_OPAQUE_WHITE, None)?,
                border: [1.0; 4],
            },
        ];
        if vk.custom_borders {
            let own = VK_BORDER_COLOR_FLOAT_CUSTOM_EXT;
            for (name, colour) in [
                ("border_own", [0.25, 0.5, 0.75, 1.0]),
                ("border_own_second", [1.0, 0.0, 0.5, 1.0]),
            ] {
                scenes.push(BorderScene {
                    name,
                    sampler: sampler(own, Some(colour))?,
                    border: colour,
                });
            }
        }
        for &BorderScene {
            name,
            sampler: s,
            border,
        } in &scenes
        {
            write_sampler(vk, set, s, img_view);
            lin.poison();
            let graphics = VK_PIPELINE_BIND_POINT_GRAPHICS;
            let ok = execute(vk, &|| {
                begin_pass(vk, rp_lin, fb_lin, AREA, &[clear_color(SCENE1_CLEAR)]);
                cmd!(vk, PFN_vkCmdBindPipeline)(cb, graphics, pipe.pipe);
                cmd!(vk, PFN_vkCmdBindDescriptorSets)(cb, graphics, layout, 0, 1, &set, 0, null());
                cmd!(vk, PFN_vkCmdDraw)(cb, 4, 1, 0, 0);
                cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
                drawn_to_host(vk);
            })
            .map_err(|e| format!("{name}: {e}"))?;
            check(ok, &format!("{name} finishes"), &mut failures);
            if ok {
                // The quad covers pixels 8 to 55 each way; the texture, 16
                // to 47, eight pixels a texel. No centre lies on an edge.
                let want = |x: usize, y: usize| {
                    let (quad, tex) = (8..56, 16..48);
                    Some(if !quad.contains(&x) || !quad.contains(&y) {
                        SCENE1_CLEAR
                    } else if tex.contains(&x) && tex.contains(&y) {
                        texel((x - 16) / 8, (y - 16) / 8).map(|c| f32::from(c) / 255.0)
                    } else {
                        border
                    })
                };
                judged(name, [W, H], &lin.read(), &want, &mut failures);
            }
        }
        for BorderScene { sampler: s, .. } in scenes {
            cmd!(vk, PFN_vkDestroySampler)(d, s, null());
        }
        destroy_pipe(vk, pipe);
        destroy_sampler_set(vk, one);
        cmd!(vk, PFN_vkDestroyBuffer)(d, up_buf, null());
        cmd!(vk, PFN_vkFreeMemory)(d, up_mem, null());
        cmd!(vk, PFN_vkDestroyImageView)(d, img_view, null());
        cmd!(vk, PFN_vkDestroyImage)(d, img, null());
        cmd!(vk, PFN_vkFreeMemory)(d, mem, null());
    }
    Ok(failures)
}

/// Whether pixel (x, y)'s centre is inside a triangle given by its corners in
/// the framebuffer, or nothing where the centre is too near an edge to say
/// without the tie rule (`primsrast.adoc`, polygon rasterization).
fn within(corners: [[f32; 2]; 3], x: usize, y: usize) -> Option<bool> {
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let sides: [f32; 3] = core::array::from_fn(|i| {
        let ([ax, ay], [bx, by]) = (corners[i], corners[(i + 1) % 3]);
        (bx - ax) * (py - ay) - (by - ay) * (px - ax)
    });
    if sides.iter().any(|s| s.abs() < 1e-2) {
        return None;
    }
    Some(sides.iter().all(|&s| s > 0.0) || sides.iter().all(|&s| s < 0.0))
}

struct OffPixel {
    x: usize,
    y: usize,
    rgba: [u8; 4],
}

impl std::fmt::Debug for OffPixel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({}, {})={:?}", self.x, self.y, self.rgba)
    }
}

/// Judge a picture of 8-bit rgba rows against the spec's image, `want` at
/// each pixel or nothing where the spec leaves it open: each channel one of
/// the two 8-bit values nearest f x 255 (`fundamentals.adoc`).
fn judged(
    name: &str,
    [w, h]: [u32; 2],
    px: &[u8],
    want: &dyn Fn(usize, usize) -> Option<[f32; 4]>,
    failures: &mut u32,
) {
    let w = w as usize;
    let places = (0..h as usize).flat_map(|y| (0..w).map(move |x| (x, y)));
    let off: Vec<_> = places
        .filter(|&(x, y)| {
            let got = &px[(y * w + x) * 4..][..4];
            want(x, y)
                .is_some_and(|f| (0..4).any(|c| (f32::from(got[c]) - f[c] * 255.0).abs() >= 1.0))
        })
        .collect();
    let first = off.first().map(|&(x, y)| {
        let p = &px[(y * w + x) * 4..][..4];
        OffPixel {
            x,
            y,
            rgba: [p[0], p[1], p[2], p[3]],
        }
    });
    check(
        off.is_empty(),
        &format!(
            "{name}: {} pixels off the spec's image, first off {first:?}",
            off.len()
        ),
        failures,
    );
}

/// A quad with corners at 0.75 of the way out, drawn over a clear into a
/// tiled target of the size given and copied out: as a strip of its four
/// vertices, or as a list of the first three, the triangle on the side of
/// its first corner. Judged against the spec's image (`primsrast.adoc`: a
/// pixel is covered when its centre is inside), every pixel but one whose
/// centre lies on an edge.
unsafe fn sized_scene(vk: &Vk, name: &str, [w, h]: [u32; 2], strip: bool) -> Result<u32, String> {
    const RGBA8: VkFormat = VK_FORMAT_R8G8B8A8_UNORM;
    const COLOR: VkImageAspectFlags = VK_IMAGE_ASPECT_COLOR_BIT;
    const CLEAR: [f32; 4] = [0.125, 0.25, 0.5, 1.0];
    let mut failures = 0;
    // SAFETY: `vk` holds live handles and `rb_cpu` maps `bytes` bytes for readback.
    unsafe {
        let (d, cb) = (vk.device, vk.cbuf);
        let usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
        let ci = image_info(RGBA8, w, h, VK_IMAGE_TILING_OPTIMAL, usage);
        let (img, req) = image(vk, &ci)?;
        let (mem, _) = alloc_for(vk, &req, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT, false, null())?;
        vk_ok(
            cmd!(vk, PFN_vkBindImageMemory)(d, img, mem, 0),
            "bind sized target",
        )?;
        let img_view = view(vk, img, RGBA8, COLOR)?;
        let bytes = (w * h * 4) as usize;
        let HostBuffer {
            buffer: rb_buf,
            memory: rb_mem,
            cpu: rb_cpu,
        } = host_buffer(vk, bytes as u64, VK_BUFFER_USAGE_TRANSFER_DST_BIT)?;
        for i in 0..bytes {
            rb_cpu.add(i).write_volatile(0xaa);
        }
        let src_layout = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
        let rp = make_render_pass(vk, RGBA8, src_layout, None, 0)?;
        let fb = framebuffer(vk, rp, &[img_view], w, h)?;
        let area = VkRect2D {
            offset: VkOffset2D { x: 0, y: 0 },
            extent: VkExtent2D {
                width: w,
                height: h,
            },
        };
        let vp = VkViewport {
            x: 0.0,
            y: 0.0,
            width: w as f32,
            height: h as f32,
            minDepth: 0.0,
            maxDepth: 1.0,
        };
        let mut vps = viewport_state(&vp);
        vps.pScissors = &area;
        let ia = VkPipelineInputAssemblyStateCreateInfo {
            sType: VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            topology: if strip {
                VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP
            } else {
                VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST
            },
            primitiveRestartEnable: 0,
        };
        let shaders = [spv!("quad_solid.vert"), spv!("tri_solid.frag")];
        let pipe = graphics_pipeline(vk, rp, shaders, 0, &[], &[], &|gp| {
            gp.pViewportState = &vps;
            gp.pInputAssemblyState = &ia;
        })?;
        let region = VkBufferImageCopy {
            bufferOffset: 0,
            bufferRowLength: 0,
            bufferImageHeight: 0,
            imageSubresource: VkImageSubresourceLayers {
                aspectMask: COLOR,
                mipLevel: 0,
                baseArrayLayer: 0,
                layerCount: 1,
            },
            imageOffset: VkOffset3D { x: 0, y: 0, z: 0 },
            imageExtent: ci.extent,
        };
        let drawn = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT;
        let copying = VK_PIPELINE_STAGE_TRANSFER_BIT;
        let ok = execute(vk, &|| {
            begin_pass(vk, rp, fb, area, &[clear_color(CLEAR)]);
            cmd!(vk, PFN_vkCmdBindPipeline)(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, pipe.pipe);
            cmd!(vk, PFN_vkCmdDraw)(cb, if strip { 4 } else { 3 }, 1, 0, 0);
            cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
            barrier(
                vk,
                [drawn, copying],
                [
                    VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                    VK_ACCESS_TRANSFER_READ_BIT,
                ],
            );
            cmd!(vk, PFN_vkCmdCopyImageToBuffer)(cb, img, src_layout, rb_buf, 1, &region);
            barrier(
                vk,
                [copying, VK_PIPELINE_STAGE_HOST_BIT],
                [VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT],
            );
        })
        .map_err(|e| format!("{name}: {e}"))?;
        check(ok, &format!("{name} finishes"), &mut failures);
        if ok {
            let px: Vec<u8> = (0..bytes).map(|i| rb_cpu.add(i).read_volatile()).collect();
            let want = |x: usize, y: usize| {
                let nx = (2 * x + 1) as f32 / w as f32 - 1.0;
                let ny = (2 * y + 1) as f32 / h as f32 - 1.0;
                let edges = [nx.abs() - 0.75, ny.abs() - 0.75, nx + ny];
                let edges = &edges[..if strip { 2 } else { 3 }];
                if edges.iter().any(|e| e.abs() < 1e-4) {
                    return None;
                }
                Some(if edges.iter().all(|&e| e < 0.0) {
                    ORANGE
                } else {
                    CLEAR
                })
            };
            judged(name, [w, h], &px, &want, &mut failures);
        }
        destroy_pipe(vk, pipe);
        cmd!(vk, PFN_vkDestroyFramebuffer)(d, fb, null());
        cmd!(vk, PFN_vkDestroyRenderPass)(d, rp, null());
        cmd!(vk, PFN_vkDestroyBuffer)(d, rb_buf, null());
        cmd!(vk, PFN_vkFreeMemory)(d, rb_mem, null());
        cmd!(vk, PFN_vkDestroyImageView)(d, img_view, null());
        cmd!(vk, PFN_vkDestroyImage)(d, img, null());
        cmd!(vk, PFN_vkFreeMemory)(d, mem, null());
    }
    Ok(failures)
}

struct Target {
    image: VkImage,
    mem: VkDeviceMemory,
    view: VkImageView,
    rows: *mut u8,
    pitch: usize,
}

impl Target {
    fn bytes(&self) -> impl Iterator<Item = *mut u8> {
        let row = W as usize * 4;
        // SAFETY: every row lies in the mapping.
        (0..H as usize * row).map(move |i| unsafe { self.rows.add(i / row * self.pitch + i % row) })
    }

    unsafe fn read(&self) -> Vec<u8> {
        // SAFETY: mapped memory.
        self.bytes().map(|b| unsafe { b.read_volatile() }).collect()
    }

    /// Fill it from the host, so that what a scene leaves undrawn cannot
    /// pass for what an earlier one drew.
    unsafe fn poison(&self) {
        // SAFETY: mapped memory no work is using.
        self.bytes().for_each(|b| unsafe { b.write_volatile(0xaa) });
    }
}

#[derive(Clone, Copy)]
enum Place {
    Alone,
    Offset,
    Dedicated,
}

unsafe fn target(
    vk: &Vk,
    ci: &VkImageCreateInfo,
    view_next: *const c_void,
    place: Place,
) -> Result<Target, String> {
    // SAFETY: `vk.device` is live, `ci` and `view_next` are valid, and `offset + layout.offset` lies in the mapping.
    unsafe {
        let d = vk.device;
        let (image, mut req) = image(vk, ci)?;
        let offset = match place {
            Place::Offset => req.alignment,
            _ => 0,
        };
        req.size += offset;
        let dedicated = VkMemoryDedicatedAllocateInfo {
            sType: VK_STRUCTURE_TYPE_MEMORY_DEDICATED_ALLOCATE_INFO,
            pNext: null(),
            image,
            buffer: 0,
        };
        let next = match place {
            Place::Dedicated => (&raw const dedicated).cast(),
            _ => null(),
        };
        let (mem, cpu) = alloc_for(vk, &req, HOST_MEMORY, true, next)?;
        let bound = match place {
            Place::Offset => {
                let info = VkBindImageMemoryInfo {
                    sType: VK_STRUCTURE_TYPE_BIND_IMAGE_MEMORY_INFO,
                    pNext: null(),
                    image,
                    memory: mem,
                    memoryOffset: offset,
                };
                cmd!(vk, PFN_vkBindImageMemory2KHR)(d, 1, &info)
            }
            _ => cmd!(vk, PFN_vkBindImageMemory)(d, image, mem, 0),
        };
        vk_ok(bound, "bind target")?;
        let subres = VkImageSubresource {
            aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
            mipLevel: 0,
            arrayLayer: 0,
        };
        let mut layout: VkSubresourceLayout = core::mem::zeroed();
        cmd!(vk, PFN_vkGetImageSubresourceLayout)(d, image, &subres, &mut layout);
        let mut vci: VkImageViewCreateInfo = core::mem::zeroed();
        vci.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO;
        vci.pNext = view_next;
        vci.image = image;
        vci.viewType = VK_IMAGE_VIEW_TYPE_2D;
        vci.format = VK_FORMAT_R8G8B8A8_UNORM;
        vci.subresourceRange.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT;
        vci.subresourceRange.levelCount = 1;
        vci.subresourceRange.layerCount = 1;
        let mut view = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateImageView)(d, &vci, null(), &mut view),
            "target view",
        )?;
        Ok(Target {
            image,
            mem,
            view,
            rows: cpu.add((offset + layout.offset) as usize),
            pitch: layout.rowPitch as usize,
        })
    }
}

unsafe fn free_target(vk: &Vk, t: Target) {
    // SAFETY: `vk.device` is live and `t`'s handles are owned here and not used after.
    unsafe {
        cmd!(vk, PFN_vkDestroyImageView)(vk.device, t.view, null());
        cmd!(vk, PFN_vkDestroyImage)(vk.device, t.image, null());
        cmd!(vk, PFN_vkFreeMemory)(vk.device, t.mem, null());
    }
}

unsafe fn drawn_to_host(vk: &Vk) {
    // SAFETY: `vk.cbuf` is recording.
    unsafe {
        barrier(
            vk,
            [
                VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                VK_PIPELINE_STAGE_HOST_BIT,
            ],
            [
                VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                VK_ACCESS_HOST_READ_BIT,
            ],
        );
    }
}

const ORANGE: [f32; 4] = [1.0, 0.5, 0.25, 1.0];
const SCENE1_CLEAR: [f32; 4] = [0.0, 0.125, 0.25, 1.0];

/// Whether scene 1's triangle covers pixel (x, y), as the spec draws it.
/// Its vertices (0, -0.75), (0.75, 0.75), (-0.75, 0.75) go through the
/// viewport transform y_f = (p_y / 2) y + o_y, with o_y = y + height / 2
/// and p_y = height (`vertexpostproc.adoc`). The viewport (0, 0, 64, 64)
/// puts the apex at y_f = 8 and the base, x from 8 to 56, at y_f = 56.
/// y = 64 with height = -64 (maintenance1) puts the apex at 56 and the
/// base at 8: upside down. A pixel is covered when its centre is inside
/// (`primsrast.adoc`, polygon rasterization): with t its centre's distance
/// from the apex toward the base, when t < 48 and |x + 0.5 - 32| < t / 2.
/// No centre lies on an edge, so no tie rule enters. Rows 9 to 55 are
/// covered upright, 8 to 54 upside down.
fn covered(x: usize, y: usize, flipped: bool) -> bool {
    let t = if flipped {
        55.5 - y as f32
    } else {
        y as f32 - 7.5
    };
    t < 48.0 && (2.0 * x as f32 - 63.0).abs() < t
}

/// Judge scene 1 as drawn into a target, against the spec's image: orange
/// where `covered`, the clear elsewhere, each channel one of the two
/// 8-bit values nearest f x 255 (`fundamentals.adoc`, conversion from
/// floating-point to normalized fixed-point; round to nearest is only a
/// should).
fn judge(name: &str, px: &[u8], flipped: bool, failures: &mut u32) {
    let mut off = 0;
    let mut first = None;
    let mut rows = (H as usize, 0);
    for y in 0..H as usize {
        for x in 0..W as usize {
            let want = if covered(x, y, flipped) {
                ORANGE
            } else {
                SCENE1_CLEAR
            };
            let got = px_at(px, x, y);
            if got[0] == 255 {
                rows = (rows.0.min(y), rows.1.max(y));
            }
            if (0..4).any(|c| (f32::from(got[c]) - want[c] * 255.0).abs() >= 1.0) {
                off += 1;
                first.get_or_insert(OffPixel {
                    x,
                    y,
                    rgba: [got[0], got[1], got[2], got[3]],
                });
            }
        }
    }
    check(
        off == 0,
        &format!(
            "{name}: {off} pixels off the spec's image, orange rows {}..={}, first off {first:?}",
            rows.0, rows.1
        ),
        failures,
    );
}

unsafe fn drawn(
    vk: &Vk,
    name: &str,
    flipped: bool,
    target: &Target,
    draw: &dyn Fn(),
) -> Result<u32, String> {
    let mut failures = 0;
    // SAFETY: `vk` and `target` are live and `draw` only records valid commands on `vk.cbuf`.
    unsafe {
        target.poison();
        let ok = execute(vk, &|| {
            draw();
            drawn_to_host(vk);
        })?;
        check(ok, &format!("{name} finishes"), &mut failures);
        if ok {
            judge(name, &target.read(), flipped, &mut failures);
        }
    }
    Ok(failures)
}

unsafe fn binds_at_offset(vk: &Vk, bind: PFN_vkBindBufferMemory2) -> Result<bool, String> {
    const PAGE: u64 = 4096;
    const KEPT: u32 = 0x5a5a_5a5a;
    const FILL: u32 = 0x600d_f111;
    // SAFETY: `vk.device` and `bind` are valid and `words` covers `size` mapped bytes.
    unsafe {
        let d = vk.device;
        let ci = VkBufferCreateInfo {
            sType: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
            pNext: null(),
            flags: 0,
            size: PAGE,
            usage: VK_BUFFER_USAGE_TRANSFER_DST_BIT,
            sharingMode: VK_SHARING_MODE_EXCLUSIVE,
            queueFamilyIndexCount: 0,
            pQueueFamilyIndices: null(),
        };
        let mut b = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateBuffer)(d, &ci, null(), &mut b),
            "buffer",
        )?;
        let mut req: VkMemoryRequirements = core::mem::zeroed();
        cmd!(vk, PFN_vkGetBufferMemoryRequirements)(d, b, &mut req);
        let offset = PAGE.next_multiple_of(req.alignment);
        let size = offset + req.size + PAGE;
        let room = VkMemoryRequirements { size, ..req };
        let (mem, cpu) = alloc_for(vk, &room, HOST_MEMORY, true, null())?;
        let words = cpu.cast::<u32>();
        for i in 0..size as usize / 4 {
            words.add(i).write_volatile(KEPT);
        }
        let info = VkBindBufferMemoryInfo {
            sType: VK_STRUCTURE_TYPE_BIND_BUFFER_MEMORY_INFO,
            pNext: null(),
            buffer: b,
            memory: mem,
            memoryOffset: offset,
        };
        vk_ok(bind(d, 1, &info), "bind buffer")?;
        let done = execute(vk, &|| {
            cmd!(vk, PFN_vkCmdFillBuffer)(vk.cbuf, b, 0, VK_WHOLE_SIZE, FILL);
            barrier(
                vk,
                [VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT],
                [VK_ACCESS_TRANSFER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT],
            );
        })?;
        let filled = (offset / 4) as usize..((offset + PAGE) / 4) as usize;
        let held = (0..size as usize / 4).all(|i| {
            let want = if filled.contains(&i) { FILL } else { KEPT };
            words.add(i).read_volatile() == want
        });
        cmd!(vk, PFN_vkDestroyBuffer)(d, b, null());
        cmd!(vk, PFN_vkFreeMemory)(d, mem, null());
        Ok(done && held)
    }
}

unsafe fn render_pass2(vk: &Vk, resolve: bool) -> Result<VkRenderPass, String> {
    // SAFETY: `vk.device` is live and all render pass 2 structs live for the call.
    unsafe {
        let mut a: VkAttachmentDescription2 = core::mem::zeroed();
        a.sType = VK_STRUCTURE_TYPE_ATTACHMENT_DESCRIPTION_2;
        a.format = VK_FORMAT_R8G8B8A8_UNORM;
        a.samples = VK_SAMPLE_COUNT_1_BIT;
        a.loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR;
        a.storeOp = VK_ATTACHMENT_STORE_OP_STORE;
        a.stencilLoadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE;
        a.stencilStoreOp = VK_ATTACHMENT_STORE_OP_DONT_CARE;
        a.initialLayout = VK_IMAGE_LAYOUT_UNDEFINED;
        a.finalLayout = VK_IMAGE_LAYOUT_GENERAL;
        let r = VkAttachmentReference2 {
            sType: VK_STRUCTURE_TYPE_ATTACHMENT_REFERENCE_2,
            pNext: null(),
            attachment: 0,
            layout: VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
            aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
        };
        let none = VkSubpassDescriptionDepthStencilResolve {
            sType: VK_STRUCTURE_TYPE_SUBPASS_DESCRIPTION_DEPTH_STENCIL_RESOLVE,
            pNext: null(),
            depthResolveMode: VK_RESOLVE_MODE_NONE,
            stencilResolveMode: VK_RESOLVE_MODE_NONE,
            pDepthStencilResolveAttachment: null(),
        };
        let mut sub: VkSubpassDescription2 = core::mem::zeroed();
        sub.sType = VK_STRUCTURE_TYPE_SUBPASS_DESCRIPTION_2;
        if resolve {
            sub.pNext = (&raw const none).cast();
        }
        sub.pipelineBindPoint = VK_PIPELINE_BIND_POINT_GRAPHICS;
        sub.colorAttachmentCount = 1;
        sub.pColorAttachments = &r;
        let mut ci: VkRenderPassCreateInfo2 = core::mem::zeroed();
        ci.sType = VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO_2;
        ci.attachmentCount = 1;
        ci.pAttachments = &a;
        ci.subpassCount = 1;
        ci.pSubpasses = &sub;
        let mut rp = 0;
        vk_ok(
            cmd!(vk, PFN_vkCreateRenderPass2KHR)(vk.device, &ci, null(), &mut rp),
            "render pass 2",
        )?;
        Ok(rp)
    }
}

unsafe fn floor_scenes(
    vk: &Vk,
    lin: &Target,
    rp_lin: VkRenderPass,
    fb_lin: VkFramebuffer,
) -> Result<u32, String> {
    const RGBA8: VkFormat = VK_FORMAT_R8G8B8A8_UNORM;
    let mut failures = 0;
    // SAFETY: `vk`, `lin`, `rp_lin`, and `fb_lin` are live; all Vulkan C ABI calls and mappings are valid.
    unsafe {
        let (d, cb) = (vk.device, vk.cbuf);
        let scene1 = [spv!("tri_solid.vert"), spv!("tri_solid.frag")];
        let clears = [clear_color(SCENE1_CLEAR)];
        let graphics = VK_PIPELINE_BIND_POINT_GRAPHICS;
        let in_pass = |rp, fb, pipe: &Pipe| {
            begin_pass(vk, rp, fb, AREA, &clears);
            cmd!(vk, PFN_vkCmdBindPipeline)(cb, graphics, pipe.pipe);
            cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
            cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
        };

        // Vulkan 1.1 through its core names. It requires multiview
        // (`features.adoc`, Feature Requirements).
        if vk.api >= VK_API_VERSION_1_1 {
            let qi = VkDeviceQueueInfo2 {
                sType: VK_STRUCTURE_TYPE_DEVICE_QUEUE_INFO_2,
                pNext: null(),
                flags: 0,
                queueFamilyIndex: 0,
                queueIndex: 0,
            };
            let mut queue = null_mut();
            cmd!(vk, PFN_vkGetDeviceQueue2)(d, &qi, &mut queue);
            let mut mv: VkPhysicalDeviceMultiviewFeatures = core::mem::zeroed();
            mv.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTIVIEW_FEATURES;
            let mut f2: VkPhysicalDeviceFeatures2 = core::mem::zeroed();
            f2.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2;
            f2.pNext = (&raw mut mv).cast();
            cmd!(vk, PFN_vkGetPhysicalDeviceFeatures2)(vk.phys, &mut f2);
            check(
                queue == vk.queue && mv.multiview != 0,
                "vulkan 1.1: vkGetDeviceQueue2 gives the queue, vkGetPhysicalDeviceFeatures2 multiview",
                &mut failures,
            );
            check(
                binds_at_offset(vk, cmd!(vk, PFN_vkBindBufferMemory2))?,
                "vulkan 1.1: a buffer vkBindBufferMemory2 binds a page in is filled there alone",
                &mut failures,
            );
        }

        if vk.has(VK_KHR_MAINTENANCE_1_EXTENSION_NAME) {
            let vp = VkViewport {
                x: 0.0,
                y: H as f32,
                width: W as f32,
                height: -(H as f32),
                minDepth: 0.0,
                maxDepth: 1.0,
            };
            let vps = viewport_state(&vp);
            let pipe = graphics_pipeline(vk, rp_lin, scene1, 0, &[], &[], &|ci| {
                ci.pViewportState = &vps;
            })?;
            let name = "maintenance1: viewport y 64 height -64 turns scene 1 over, rows 8 to 54";
            failures += drawn(vk, name, true, lin, &|| in_pass(rp_lin, fb_lin, &pipe))?;
            destroy_pipe(vk, pipe);
        }

        if vk.maintenance5 {
            let code = scene1.map(words);
            let infos = code.each_ref().map(|c| VkShaderModuleCreateInfo {
                sType: VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                codeSize: c.len() * 4,
                pCode: c.as_ptr(),
            });
            let mut stages = [
                stage(VK_SHADER_STAGE_VERTEX_BIT, 0),
                stage(VK_SHADER_STAGE_FRAGMENT_BIT, 0),
            ];
            for (s, info) in stages.iter_mut().zip(&infos) {
                s.pNext = (&raw const *info).cast();
            }
            // The modules graphics_pipeline makes go unused: these stages
            // carry their code.
            let pipe = graphics_pipeline(vk, rp_lin, scene1, 0, &[], &[], &|ci| {
                ci.pStages = stages.as_ptr();
            })?;
            let indices: [u32; 6] = [0, 0, 0, 0, 1, 2];
            let bytes = size_of_val(&indices);
            let HostBuffer {
                buffer: ib,
                memory: ib_mem,
                cpu: ib_cpu,
            } = host_buffer(vk, bytes as u64, VK_BUFFER_USAGE_INDEX_BUFFER_BIT)?;
            core::ptr::copy_nonoverlapping(indices.as_ptr().cast::<u8>(), ib_cpu, bytes);
            let name =
                "maintenance5: scene 1 from stages with no module, indices bound with a size";
            failures += drawn(vk, name, false, lin, &|| {
                begin_pass(vk, rp_lin, fb_lin, AREA, &clears);
                cmd!(vk, PFN_vkCmdBindPipeline)(cb, graphics, pipe.pipe);
                cmd!(vk, PFN_vkCmdBindIndexBuffer2KHR)(cb, ib, 12, 12, VK_INDEX_TYPE_UINT32);
                cmd!(vk, PFN_vkCmdDrawIndexed)(cb, 3, 1, 0, 0, 0);
                cmd!(vk, PFN_vkCmdEndRenderPass)(cb);
            })?;
            destroy_pipe(vk, pipe);
            cmd!(vk, PFN_vkDestroyBuffer)(d, ib, null());
            cmd!(vk, PFN_vkFreeMemory)(d, ib_mem, null());
        }

        // With no multisampled attachment there is nothing to resolve: that
        // a pass naming no resolve attachment is made and draws, and that
        // the modes the spec requires are reported, is all this shows.
        let resolve = vk.has(VK_KHR_DEPTH_STENCIL_RESOLVE_EXTENSION_NAME);
        if resolve {
            let mut dsr: VkPhysicalDeviceDepthStencilResolveProperties = core::mem::zeroed();
            dsr.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_STENCIL_RESOLVE_PROPERTIES;
            let mut p2: VkPhysicalDeviceProperties2 = core::mem::zeroed();
            p2.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2;
            p2.pNext = (&raw mut dsr).cast();
            cmd!(vk, PFN_vkGetPhysicalDeviceProperties2KHR)(vk.phys, &mut p2);
            let zero = VK_RESOLVE_MODE_SAMPLE_ZERO_BIT;
            // `limits.adoc`: sample zero must be among both.
            check(
                dsr.supportedDepthResolveModes & zero != 0
                    && dsr.supportedStencilResolveModes & zero != 0,
                "depth_stencil_resolve: depth and stencil resolve to sample zero",
                &mut failures,
            );
        }
        if vk.has(VK_KHR_CREATE_RENDERPASS_2_EXTENSION_NAME) {
            for (with_resolve, name) in [
                (
                    false,
                    "create_renderpass2: scene 1 through the render pass 2 commands",
                ),
                (
                    true,
                    "depth_stencil_resolve: the same, resolving depth to no attachment",
                ),
            ] {
                if with_resolve && !resolve {
                    continue;
                }
                let rp = render_pass2(vk, with_resolve)?;
                let fb = framebuffer(vk, rp, &[lin.view], W, H)?;
                let pipe = graphics_pipeline(vk, rp, scene1, 0, &[], &[], &|_| {})?;
                failures += drawn(vk, name, false, lin, &|| {
                    let mut bi: VkRenderPassBeginInfo = core::mem::zeroed();
                    bi.sType = VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO;
                    bi.renderPass = rp;
                    bi.framebuffer = fb;
                    bi.renderArea = AREA;
                    bi.clearValueCount = 1;
                    bi.pClearValues = clears.as_ptr();
                    let begin = VkSubpassBeginInfo {
                        sType: VK_STRUCTURE_TYPE_SUBPASS_BEGIN_INFO,
                        pNext: null(),
                        contents: VK_SUBPASS_CONTENTS_INLINE,
                    };
                    let end = VkSubpassEndInfo {
                        sType: VK_STRUCTURE_TYPE_SUBPASS_END_INFO,
                        pNext: null(),
                    };
                    cmd!(vk, PFN_vkCmdBeginRenderPass2KHR)(cb, &bi, &begin);
                    cmd!(vk, PFN_vkCmdBindPipeline)(cb, graphics, pipe.pipe);
                    cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                    cmd!(vk, PFN_vkCmdEndRenderPass2KHR)(cb, &end);
                })?;
                destroy_pipe(vk, pipe);
                cmd!(vk, PFN_vkDestroyFramebuffer)(d, fb, null());
                cmd!(vk, PFN_vkDestroyRenderPass)(d, rp, null());
            }
        }

        if vk.dynamic_rendering {
            let rendering = VkPipelineRenderingCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO,
                pNext: null(),
                viewMask: 0,
                colorAttachmentCount: 1,
                pColorAttachmentFormats: &RGBA8,
                depthAttachmentFormat: VK_FORMAT_UNDEFINED,
                stencilAttachmentFormat: VK_FORMAT_UNDEFINED,
            };
            let pipe = graphics_pipeline(vk, 0, scene1, 0, &[], &[], &|ci| {
                ci.pNext = (&raw const rendering).cast();
            })?;
            let mut att: VkRenderingAttachmentInfo = core::mem::zeroed();
            att.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO;
            att.imageView = lin.view;
            att.imageLayout = VK_IMAGE_LAYOUT_GENERAL;
            att.loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR;
            att.storeOp = VK_ATTACHMENT_STORE_OP_STORE;
            att.clearValue = clears[0];
            let mut ri: VkRenderingInfo = core::mem::zeroed();
            ri.sType = VK_STRUCTURE_TYPE_RENDERING_INFO;
            ri.renderArea = AREA;
            ri.layerCount = 1;
            ri.colorAttachmentCount = 1;
            ri.pColorAttachments = &att;
            let name = "dynamic_rendering: scene 1 through vkCmdBeginRenderingKHR";
            failures += drawn(vk, name, false, lin, &|| {
                cmd!(vk, PFN_vkCmdBeginRenderingKHR)(cb, &ri);
                cmd!(vk, PFN_vkCmdBindPipeline)(cb, graphics, pipe.pipe);
                cmd!(vk, PFN_vkCmdDraw)(cb, 3, 1, 0, 0);
                cmd!(vk, PFN_vkCmdEndRenderingKHR)(cb);
            })?;
            destroy_pipe(vk, pipe);
        }

        if vk.has(VK_KHR_BIND_MEMORY_2_EXTENSION_NAME) {
            check(
                binds_at_offset(vk, cmd!(vk, PFN_vkBindBufferMemory2KHR))?,
                "bind_memory2: a buffer vkBindBufferMemory2KHR binds a page in is filled there alone",
                &mut failures,
            );
        }

        // Targets made the floor's ways, each drawn through an RGBA8 unorm
        // view, so each holds scene 1's bytes: an attachment's format is
        // its view's, and only an sRGB one is encoded (`framebuffer.adoc`).
        let target_usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
        let unorm = image_info(RGBA8, W, H, VK_IMAGE_TILING_LINEAR, target_usage);
        let srgb = VkImageCreateInfo {
            format: VK_FORMAT_R8G8B8A8_SRGB,
            ..unorm
        };
        let formats = [RGBA8, VK_FORMAT_R8G8B8A8_SRGB];
        let list = VkImageFormatListCreateInfo {
            sType: VK_STRUCTURE_TYPE_IMAGE_FORMAT_LIST_CREATE_INFO,
            pNext: null(),
            viewFormatCount: 2,
            pViewFormats: formats.as_ptr(),
        };
        let listed = VkImageCreateInfo {
            pNext: (&raw const list).cast(),
            flags: VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT,
            ..srgb
        };
        // Storage, which an sRGB format does not offer, is the usage only
        // the unorm view's format has.
        let extended = VkImageCreateInfo {
            flags: VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT | VK_IMAGE_CREATE_EXTENDED_USAGE_BIT,
            usage: target_usage | VK_IMAGE_USAGE_STORAGE_BIT,
            ..srgb
        };
        let attachment_only = VkImageViewUsageCreateInfo {
            sType: VK_STRUCTURE_TYPE_IMAGE_VIEW_USAGE_CREATE_INFO,
            pNext: null(),
            usage: VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
        };
        struct TargetCase<'a> {
            extension: &'static CStr,
            name: &'static str,
            ci: &'a VkImageCreateInfo,
            view_next: *const c_void,
            place: Place,
        }
        let made = [
            TargetCase {
                extension: VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME,
                name: "image_format_list: a mutable sRGB image listing unorm, drawn as unorm",
                ci: &listed,
                view_next: null(),
                place: Place::Alone,
            },
            TargetCase {
                extension: VK_KHR_MAINTENANCE_2_EXTENSION_NAME,
                name: "maintenance2: an extended-usage image's view, its usage only colour, drawn",
                ci: &extended,
                view_next: (&raw const attachment_only).cast(),
                place: Place::Alone,
            },
            TargetCase {
                extension: VK_KHR_BIND_MEMORY_2_EXTENSION_NAME,
                name: "bind_memory2: an image vkBindImageMemory2KHR binds past the start, drawn",
                ci: &unorm,
                view_next: null(),
                place: Place::Offset,
            },
            TargetCase {
                extension: VK_KHR_DEDICATED_ALLOCATION_EXTENSION_NAME,
                name: "dedicated_allocation: an image in memory of its own, drawn",
                ci: &unorm,
                view_next: null(),
                place: Place::Dedicated,
            },
        ];
        let pipe = graphics_pipeline(vk, rp_lin, scene1, 0, &[], &[], &|_| {})?;
        for TargetCase {
            extension,
            name,
            ci,
            view_next,
            place,
        } in made
        {
            if !vk.has(extension) {
                continue;
            }
            let t = target(vk, ci, view_next, place)?;
            let fb = framebuffer(vk, rp_lin, &[t.view], W, H)?;
            failures += drawn(vk, name, false, &t, &|| in_pass(rp_lin, fb, &pipe))?;
            cmd!(vk, PFN_vkDestroyFramebuffer)(d, fb, null());
            free_target(vk, t);
        }
        destroy_pipe(vk, pipe);

        // A null storage buffer reads as zeros (`descriptorsets.adoc`), over
        // a value that is not.
        if vk.null_descriptor {
            let StorageSets {
                layout: dsl,
                pool,
                sets,
            } = storage_sets(vk, 2, 1)?;
            let HostBuffer {
                buffer: out,
                memory: out_mem,
                cpu: out_cpu,
            } = host_buffer(vk, 256, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT)?;
            write_ssbo(vk, sets[0], 0, 0);
            write_ssbo(vk, sets[0], 1, out);
            let pipe = compute_pipeline(vk, spv!("null_read"), dsl, 0)?;
            let lanes = out_cpu.cast::<u32>();
            for i in 0..64 {
                lanes.add(i).write_volatile(0xdead_beef);
            }
            let done = execute(vk, &|| {
                dispatch(vk, &pipe, sets[0], &[], 1);
                barrier(
                    vk,
                    [
                        VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
                        VK_PIPELINE_STAGE_HOST_BIT,
                    ],
                    [VK_ACCESS_SHADER_WRITE_BIT, VK_ACCESS_HOST_READ_BIT],
                );
            })?;
            let read: Vec<u32> = (0..64).map(|i| lanes.add(i).read_volatile()).collect();
            check(
                done && read.iter().all(|&v| v == 0),
                &format!(
                    "robustness2: 64 lanes read a null storage buffer as zeros (lane 0 {:#x})",
                    read[0]
                ),
                &mut failures,
            );
            destroy_pipe(vk, pipe);
            cmd!(vk, PFN_vkDestroyDescriptorPool)(d, pool, null());
            cmd!(vk, PFN_vkDestroyDescriptorSetLayout)(d, dsl, null());
            cmd!(vk, PFN_vkDestroyBuffer)(d, out, null());
            cmd!(vk, PFN_vkFreeMemory)(d, out_mem, null());
        }

        if vk.has(VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME)
            && vk.has(VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_EXTENSION_NAME)
        {
            let info = VkPhysicalDeviceExternalBufferInfo {
                sType: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_BUFFER_INFO,
                pNext: null(),
                flags: 0,
                usage: VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT,
                handleType: VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT,
            };
            let mut props: VkExternalBufferProperties = core::mem::zeroed();
            props.sType = VK_STRUCTURE_TYPE_EXTERNAL_BUFFER_PROPERTIES;
            cmd!(vk, PFN_vkGetPhysicalDeviceExternalBufferPropertiesKHR)(
                vk.phys, &info, &mut props,
            );
            let external = VkPhysicalDeviceExternalImageFormatInfo {
                sType: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO,
                pNext: null(),
                handleType: VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT,
            };
            let mut fi: VkPhysicalDeviceImageFormatInfo2 = core::mem::zeroed();
            fi.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_FORMAT_INFO_2;
            fi.pNext = (&raw const external).cast();
            fi.format = RGBA8;
            fi.type_ = VK_IMAGE_TYPE_2D;
            fi.tiling = VK_IMAGE_TILING_OPTIMAL;
            fi.usage = target_usage;
            let mut ext_props: VkExternalImageFormatProperties = core::mem::zeroed();
            ext_props.sType = VK_STRUCTURE_TYPE_EXTERNAL_IMAGE_FORMAT_PROPERTIES;
            let mut img_props: VkImageFormatProperties2 = core::mem::zeroed();
            img_props.sType = VK_STRUCTURE_TYPE_IMAGE_FORMAT_PROPERTIES_2;
            img_props.pNext = (&raw mut ext_props).cast();
            let r = cmd!(vk, PFN_vkGetPhysicalDeviceImageFormatProperties2KHR)(
                vk.phys,
                &fi,
                &mut img_props,
            );
            let features = props.externalMemoryProperties.externalMemoryFeatures;
            let both = VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT
                | VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT;
            let image = ext_props.externalMemoryProperties.externalMemoryFeatures;
            check(
                features == both && r == VK_SUCCESS && image == both,
                &format!(
                    "external memory: opaque fd buffers (features {features:#x}) and images ({r}, \
                     {image:#x}) cross both ways"
                ),
                &mut failures,
            );
            failures += opaque_fd_roundtrip(vk);
            let export = VkExportMemoryAllocateInfo {
                sType: VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO,
                pNext: null(),
                handleTypes: 0,
            };
            let req = VkMemoryRequirements {
                size: 4096,
                alignment: 0,
                memoryTypeBits: 1,
            };
            let made = alloc_for(vk, &req, 0, false, (&raw const export).cast());
            check(
                made.is_ok(),
                "external memory: memory exporting no handle type is allocated",
                &mut failures,
            );
            if let Ok((mem, _)) = made {
                cmd!(vk, PFN_vkFreeMemory)(d, mem, null());
            }
        }
    }
    Ok(failures)
}
