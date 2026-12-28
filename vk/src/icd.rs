use core::ffi::{CStr, c_char, c_void};

use super::vk_defs::{self, VK_SUCCESS, VkDevice, VkInstance, VkResult};
use super::{
    cmd, descriptor, device, dynamic, event, instance, pass, physical, pipeline_cache, query,
    render, resource, shader, surface, swapchain, sync, view,
};

const LOADER_INTERFACE: u32 = 5;

type Void = *const c_void;

/// A lookup from command name to entry point. Each entry names the
/// command's `PFN_` type, so a function whose signature differs from
/// vk.xml's does not compile.
macro_rules! table {
    ($fn_name:ident { $($pfn:ident => $f:path),* $(,)? }) => {
        fn $fn_name(name: &[u8]) -> Option<Void> {
            $(
                if name == &stringify!($pfn).as_bytes()[4..] {
                    let f: vk_defs::$pfn = $f;
                    // The loader casts the pointer back to the command's own type.
                    return Some(f as Void);
                }
            )*
            None
        }
    };
}

table!(instance_command {
    PFN_vkCreateInstance => instance::create_instance,
    PFN_vkDestroyInstance => instance::destroy_instance,
    PFN_vkEnumerateInstanceExtensionProperties => instance::enumerate_instance_extension_properties,
    PFN_vkEnumerateInstanceVersion => instance::enumerate_instance_version,
    PFN_vkEnumeratePhysicalDevices => instance::enumerate_physical_devices,
    PFN_vkGetInstanceProcAddr => get_instance_proc_addr,
    PFN_vkGetDeviceProcAddr => get_device_proc_addr,
    PFN_vkGetPhysicalDeviceProperties => physical::get_properties,
    PFN_vkGetPhysicalDeviceProperties2 => physical::get_properties2,
    PFN_vkGetPhysicalDeviceProperties2KHR => physical::get_properties2,
    PFN_vkGetPhysicalDeviceToolProperties => physical::get_tool_properties,
    PFN_vkGetPhysicalDeviceCooperativeMatrixPropertiesKHR => physical::get_cooperative_matrix_properties,
    PFN_vkGetPhysicalDeviceFeatures => physical::get_features,
    PFN_vkGetPhysicalDeviceFeatures2 => physical::get_features2,
    PFN_vkGetPhysicalDeviceFeatures2KHR => physical::get_features2,
    PFN_vkGetPhysicalDeviceMemoryProperties => physical::get_memory_properties,
    PFN_vkGetPhysicalDeviceMemoryProperties2 => physical::get_memory_properties2,
    PFN_vkGetPhysicalDeviceMemoryProperties2KHR => physical::get_memory_properties2,
    PFN_vkGetPhysicalDeviceQueueFamilyProperties => physical::get_queue_family_properties,
    PFN_vkGetPhysicalDeviceQueueFamilyProperties2 => physical::get_queue_family_properties2,
    PFN_vkGetPhysicalDeviceQueueFamilyProperties2KHR => physical::get_queue_family_properties2,
    PFN_vkGetPhysicalDeviceVideoCapabilitiesKHR => physical::get_video_capabilities,
    PFN_vkGetPhysicalDeviceVideoFormatPropertiesKHR => physical::get_video_format_properties,
    PFN_vkGetPhysicalDeviceFormatProperties => physical::get_format_properties,
    PFN_vkGetPhysicalDeviceImageFormatProperties => physical::get_image_format_properties,
    PFN_vkGetPhysicalDeviceSparseImageFormatProperties => physical::get_sparse_image_format_properties,
    PFN_vkEnumerateDeviceExtensionProperties => physical::enumerate_device_extension_properties,
    PFN_vkGetPhysicalDeviceFormatProperties2 => physical::get_format_properties2,
    PFN_vkGetPhysicalDeviceFormatProperties2KHR => physical::get_format_properties2,
    PFN_vkGetPhysicalDeviceImageFormatProperties2 => physical::get_image_format_properties2,
    PFN_vkGetPhysicalDeviceImageFormatProperties2KHR => physical::get_image_format_properties2,
    PFN_vkGetPhysicalDeviceSparseImageFormatProperties2 => physical::get_sparse_image_format_properties2,
    PFN_vkGetPhysicalDeviceSparseImageFormatProperties2KHR => physical::get_sparse_image_format_properties2,
    PFN_vkGetPhysicalDeviceExternalBufferProperties => physical::get_external_buffer_properties,
    PFN_vkGetPhysicalDeviceExternalBufferPropertiesKHR => physical::get_external_buffer_properties,
    PFN_vkGetPhysicalDeviceExternalFenceProperties => physical::get_external_fence_properties,
    PFN_vkGetPhysicalDeviceExternalFencePropertiesKHR => physical::get_external_fence_properties,
    PFN_vkGetPhysicalDeviceExternalSemaphoreProperties => physical::get_external_semaphore_properties,
    PFN_vkGetPhysicalDeviceExternalSemaphorePropertiesKHR => physical::get_external_semaphore_properties,
    PFN_vkEnumeratePhysicalDeviceGroups => physical::enumerate_physical_device_groups,
    PFN_vkEnumeratePhysicalDeviceGroupsKHR => physical::enumerate_physical_device_groups,
    PFN_vkCreateDevice => device::create_device,
    PFN_vkCreateWaylandSurfaceKHR => surface::create_wayland_surface,
    PFN_vkGetPhysicalDeviceWaylandPresentationSupportKHR => surface::get_wayland_presentation_support,
    PFN_vkDestroySurfaceKHR => surface::destroy_surface,
    PFN_vkGetPhysicalDeviceSurfaceSupportKHR => surface::get_surface_support,
    PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR => surface::get_surface_capabilities,
    PFN_vkGetPhysicalDeviceSurfaceFormatsKHR => surface::get_surface_formats,
    PFN_vkGetPhysicalDeviceSurfacePresentModesKHR => surface::get_surface_present_modes,
    PFN_vkGetPhysicalDevicePresentRectanglesKHR => surface::get_present_rectangles,
});

table!(device_command {
    PFN_vkGetDeviceProcAddr => get_device_proc_addr,
    PFN_vkDestroyDevice => device::destroy_device,
    PFN_vkGetDeviceQueue => device::get_device_queue,
    PFN_vkGetDeviceQueue2 => device::get_device_queue2,
    PFN_vkGetDeviceGroupPeerMemoryFeatures => device::get_peer_memory_features,
    PFN_vkDeviceWaitIdle => device::device_wait_idle,
    PFN_vkQueueWaitIdle => device::queue_wait_idle,
    PFN_vkQueueSubmit => device::queue_submit,
    PFN_vkQueueSubmit2 => device::queue_submit2,
    PFN_vkQueueSubmit2KHR => device::queue_submit2,
    PFN_vkAllocateMemory => device::allocate_memory,
    PFN_vkGetMemoryFdKHR => device::get_memory_fd,
    PFN_vkGetMemoryFdPropertiesKHR => device::get_memory_fd_properties,
    PFN_vkGetImageDrmFormatModifierPropertiesEXT => resource::get_image_drm_format_modifier_properties,
    PFN_vkFreeMemory => device::free_memory,
    PFN_vkGetDeviceMemoryCommitment => device::get_device_memory_commitment,
    PFN_vkQueueBindSparse => resource::queue_bind_sparse,
    PFN_vkMapMemory => device::map_memory,
    PFN_vkUnmapMemory => device::unmap_memory,
    PFN_vkFlushMappedMemoryRanges => device::flush_mapped_ranges,
    PFN_vkInvalidateMappedMemoryRanges => device::flush_mapped_ranges,
    PFN_vkCreateBuffer => resource::create_buffer,
    PFN_vkCreateVideoSessionKHR => resource::create_video_session,
    PFN_vkDestroyVideoSessionKHR => resource::destroy_video_session,
    PFN_vkGetVideoSessionMemoryRequirementsKHR => resource::get_video_session_memory_requirements,
    PFN_vkBindVideoSessionMemoryKHR => resource::bind_video_session_memory,
    PFN_vkCreateVideoSessionParametersKHR => resource::create_video_session_parameters,
    PFN_vkUpdateVideoSessionParametersKHR => resource::update_video_session_parameters,
    PFN_vkDestroyVideoSessionParametersKHR => resource::destroy_video_session_parameters,
    PFN_vkDestroyBuffer => resource::destroy_buffer,
    PFN_vkGetBufferMemoryRequirements => resource::get_buffer_memory_requirements,
    PFN_vkGetBufferMemoryRequirements2 => resource::get_buffer_memory_requirements2,
    PFN_vkBindBufferMemory => resource::bind_buffer_memory,
    PFN_vkBindBufferMemory2 => resource::bind_buffer_memory2,
    PFN_vkBindBufferMemory2KHR => resource::bind_buffer_memory2,
    PFN_vkGetBufferMemoryRequirements2KHR => resource::get_buffer_memory_requirements2,
    PFN_vkGetImageMemoryRequirements2 => resource::get_image_memory_requirements2,
    PFN_vkGetImageMemoryRequirements2KHR => resource::get_image_memory_requirements2,
    PFN_vkBindImageMemory2 => resource::bind_image_memory2,
    PFN_vkBindImageMemory2KHR => resource::bind_image_memory2,
    PFN_vkGetImageSparseMemoryRequirements => resource::get_image_sparse_memory_requirements,
    PFN_vkGetImageSparseMemoryRequirements2 => resource::get_image_sparse_memory_requirements2,
    PFN_vkGetImageSparseMemoryRequirements2KHR => resource::get_image_sparse_memory_requirements2,
    PFN_vkGetDeviceBufferMemoryRequirements => resource::get_device_buffer_memory_requirements,
    PFN_vkGetDeviceImageMemoryRequirements => resource::get_device_image_memory_requirements,
    PFN_vkGetDeviceImageSparseMemoryRequirements => resource::get_device_image_sparse_memory_requirements,
    PFN_vkGetBufferDeviceAddress => resource::get_buffer_device_address,
    PFN_vkGetBufferOpaqueCaptureAddress => resource::get_buffer_opaque_capture_address,
    PFN_vkGetDeviceMemoryOpaqueCaptureAddress => device::get_device_memory_opaque_capture_address,
    PFN_vkCreateImage => resource::create_image,
    PFN_vkDestroyImage => resource::destroy_image,
    PFN_vkGetImageMemoryRequirements => resource::get_image_memory_requirements,
    PFN_vkBindImageMemory => resource::bind_image_memory,
    PFN_vkGetImageSubresourceLayout => resource::get_image_subresource_layout,
    PFN_vkGetImageSubresourceLayout2 => resource::get_image_subresource_layout2,
    PFN_vkGetImageSubresourceLayout2KHR => resource::get_image_subresource_layout2,
    PFN_vkGetImageSubresourceLayout2EXT => resource::get_image_subresource_layout2,
    PFN_vkGetDeviceImageSubresourceLayout => resource::get_device_image_subresource_layout,
    PFN_vkGetDeviceImageSubresourceLayoutKHR => resource::get_device_image_subresource_layout,
    PFN_vkCreateImageView => view::create_image_view,
    PFN_vkDestroyImageView => view::destroy_image_view,
    PFN_vkCreateBufferView => view::create_buffer_view,
    PFN_vkDestroyBufferView => view::destroy_buffer_view,
    PFN_vkCreateSampler => view::create_sampler,
    PFN_vkDestroySampler => view::destroy_sampler,
    PFN_vkCreateSamplerYcbcrConversion => view::create_ycbcr_conversion,
    PFN_vkDestroySamplerYcbcrConversion => view::destroy_ycbcr_conversion,
    PFN_vkCreateCommandPool => cmd::create_command_pool,
    PFN_vkDestroyCommandPool => cmd::destroy_command_pool,
    PFN_vkResetCommandPool => cmd::reset_command_pool,
    PFN_vkTrimCommandPool => cmd::trim_command_pool,
    PFN_vkTrimCommandPoolKHR => cmd::trim_command_pool,
    PFN_vkCmdSetDeviceMask => cmd::cmd_set_device_mask,
    PFN_vkAllocateCommandBuffers => cmd::allocate_command_buffers,
    PFN_vkFreeCommandBuffers => cmd::free_command_buffers,
    PFN_vkBeginCommandBuffer => cmd::begin_command_buffer,
    PFN_vkEndCommandBuffer => cmd::end_command_buffer,
    PFN_vkResetCommandBuffer => cmd::reset_command_buffer,
    PFN_vkCmdFillBuffer => cmd::cmd_fill_buffer,
    PFN_vkCmdCopyBuffer => cmd::cmd_copy_buffer,
    PFN_vkCmdCopyBuffer2 => cmd::cmd_copy_buffer2,
    PFN_vkCmdCopyImageToBuffer => super::internal::cmd_copy_image_to_buffer,
    PFN_vkCmdCopyImageToBuffer2 => super::internal::cmd_copy_image_to_buffer2,
    PFN_vkCmdCopyBufferToImage => super::internal::cmd_copy_buffer_to_image,
    PFN_vkCmdCopyBufferToImage2 => super::internal::cmd_copy_buffer_to_image2,
    PFN_vkCmdClearAttachments => super::internal::cmd_clear_attachments,
    PFN_vkCmdCopyImage => super::internal::cmd_copy_image,
    PFN_vkCmdCopyImage2 => super::internal::cmd_copy_image2,
    PFN_vkCmdBlitImage => super::internal::cmd_blit_image,
    PFN_vkCmdBlitImage2 => super::internal::cmd_blit_image2,
    PFN_vkCmdResolveImage => super::internal::cmd_resolve_image,
    PFN_vkCmdResolveImage2 => super::internal::cmd_resolve_image2,
    PFN_vkCmdClearColorImage => super::internal::cmd_clear_color_image,
    PFN_vkCmdClearDepthStencilImage => super::internal::cmd_clear_depth_stencil_image,
    PFN_vkCmdUpdateBuffer => cmd::cmd_update_buffer,
    PFN_vkCmdExecuteCommands => cmd::cmd_execute_commands,
    PFN_vkCmdDispatchIndirect => cmd::cmd_dispatch_indirect,
    PFN_vkCreateQueryPool => query::create_query_pool,
    PFN_vkDestroyQueryPool => query::destroy_query_pool,
    PFN_vkResetQueryPool => query::reset_query_pool,
    PFN_vkGetQueryPoolResults => query::get_query_pool_results,
    PFN_vkCmdBeginQuery => query::cmd_begin_query,
    PFN_vkCmdEndQuery => query::cmd_end_query,
    PFN_vkCmdResetQueryPool => query::cmd_reset_query_pool,
    PFN_vkCmdBeginQueryIndexedEXT => query::cmd_begin_query_indexed,
    PFN_vkCmdEndQueryIndexedEXT => query::cmd_end_query_indexed,
    PFN_vkCmdBindTransformFeedbackBuffersEXT => render::cmd_bind_transform_feedback_buffers,
    PFN_vkCmdBeginTransformFeedbackEXT => render::cmd_begin_transform_feedback,
    PFN_vkCmdEndTransformFeedbackEXT => render::cmd_end_transform_feedback,
    PFN_vkCmdDrawIndirectByteCountEXT => render::cmd_draw_indirect_byte_count,
    PFN_vkCmdWriteTimestamp => query::cmd_write_timestamp,
    PFN_vkCmdWriteTimestamp2 => query::cmd_write_timestamp2,
    PFN_vkCmdWriteTimestamp2KHR => query::cmd_write_timestamp2,
    PFN_vkCmdCopyQueryPoolResults => query::cmd_copy_query_pool_results,
    PFN_vkCmdPipelineBarrier => cmd::cmd_pipeline_barrier,
    PFN_vkCmdPipelineBarrier2 => cmd::cmd_pipeline_barrier2,
    PFN_vkCmdPipelineBarrier2KHR => cmd::cmd_pipeline_barrier2,
    PFN_vkCmdBeginVideoCodingKHR => cmd::cmd_begin_video_coding,
    PFN_vkCmdEndVideoCodingKHR => cmd::cmd_end_video_coding,
    PFN_vkCmdControlVideoCodingKHR => cmd::cmd_control_video_coding,
    PFN_vkCmdDecodeVideoKHR => cmd::cmd_decode_video,
    PFN_vkCmdSetEvent => cmd::cmd_set_event,
    PFN_vkCmdSetEvent2 => cmd::cmd_set_event,
    PFN_vkCmdSetEvent2KHR => cmd::cmd_set_event,
    PFN_vkCmdResetEvent => cmd::cmd_reset_event,
    PFN_vkCmdResetEvent2 => cmd::cmd_reset_event,
    PFN_vkCmdResetEvent2KHR => cmd::cmd_reset_event,
    PFN_vkCmdWaitEvents => cmd::cmd_wait_events,
    PFN_vkCmdWaitEvents2 => cmd::cmd_wait_events2,
    PFN_vkCmdWaitEvents2KHR => cmd::cmd_wait_events2,
    PFN_vkCreatePrivateDataSlot => sync::create_private_data_slot,
    PFN_vkCreatePrivateDataSlotEXT => sync::create_private_data_slot,
    PFN_vkDestroyPrivateDataSlot => sync::destroy_private_data_slot,
    PFN_vkDestroyPrivateDataSlotEXT => sync::destroy_private_data_slot,
    PFN_vkSetPrivateData => sync::set_private_data,
    PFN_vkSetPrivateDataEXT => sync::set_private_data,
    PFN_vkGetPrivateData => sync::get_private_data,
    PFN_vkGetPrivateDataEXT => sync::get_private_data,
    PFN_vkCreateEvent => event::create_event,
    PFN_vkDestroyEvent => event::destroy_event,
    PFN_vkGetEventStatus => event::get_event_status,
    PFN_vkSetEvent => event::set_event,
    PFN_vkResetEvent => event::reset_event,
    PFN_vkCreatePipelineCache => pipeline_cache::create_pipeline_cache,
    PFN_vkDestroyPipelineCache => pipeline_cache::destroy_pipeline_cache,
    PFN_vkGetPipelineCacheData => pipeline_cache::get_pipeline_cache_data,
    PFN_vkMergePipelineCaches => pipeline_cache::merge_pipeline_caches,
    PFN_vkCmdBindPipeline => cmd::cmd_bind_pipeline,
    PFN_vkCmdPushConstants => cmd::cmd_push_constants,
    PFN_vkCmdBindDescriptorSets => cmd::cmd_bind_descriptor_sets,
    PFN_vkCmdDispatch => cmd::cmd_dispatch,
    PFN_vkCmdDispatchBase => cmd::cmd_dispatch_base,
    PFN_vkCmdDraw => render::cmd_draw,
    PFN_vkCmdSetViewport => dynamic::cmd_set_viewport,
    PFN_vkCmdDrawIndexed => render::cmd_draw_indexed,
    PFN_vkCmdDrawIndirect => render::cmd_draw_indirect,
    PFN_vkCmdDrawIndexedIndirect => render::cmd_draw_indexed_indirect,
    PFN_vkCmdDrawIndirectCount => render::cmd_draw_indirect_count,
    PFN_vkCmdDrawIndexedIndirectCount => render::cmd_draw_indexed_indirect_count,
    PFN_vkCmdBindVertexBuffers => render::cmd_bind_vertex_buffers,
    PFN_vkCmdBindIndexBuffer => render::cmd_bind_index_buffer,
    PFN_vkCmdBindIndexBuffer2 => render::cmd_bind_index_buffer2,
    PFN_vkCmdBindIndexBuffer2KHR => render::cmd_bind_index_buffer2,
    PFN_vkCmdSetLineWidth => dynamic::cmd_set_line_width,
    PFN_vkCmdSetDepthBias => dynamic::cmd_set_depth_bias,
    PFN_vkCmdSetBlendConstants => dynamic::cmd_set_blend_constants,
    PFN_vkCmdSetDepthBounds => dynamic::cmd_set_depth_bounds,
    PFN_vkCmdSetStencilCompareMask => dynamic::cmd_set_stencil_compare_mask,
    PFN_vkCmdSetStencilWriteMask => dynamic::cmd_set_stencil_write_mask,
    PFN_vkCmdSetStencilReference => dynamic::cmd_set_stencil_reference,
    PFN_vkCmdSetCullMode => dynamic::cmd_set_cull_mode,
    PFN_vkCmdSetCullModeEXT => dynamic::cmd_set_cull_mode,
    PFN_vkCmdSetFrontFace => dynamic::cmd_set_front_face,
    PFN_vkCmdSetFrontFaceEXT => dynamic::cmd_set_front_face,
    PFN_vkCmdSetPrimitiveTopology => dynamic::cmd_set_primitive_topology,
    PFN_vkCmdSetPrimitiveTopologyEXT => dynamic::cmd_set_primitive_topology,
    PFN_vkCmdSetLineStippleEXT => render::cmd_set_line_stipple,
    PFN_vkCmdSetViewportWithCount => dynamic::cmd_set_viewport_with_count,
    PFN_vkCmdSetViewportWithCountEXT => dynamic::cmd_set_viewport_with_count,
    PFN_vkCmdSetScissorWithCount => dynamic::cmd_set_scissor_with_count,
    PFN_vkCmdSetScissorWithCountEXT => dynamic::cmd_set_scissor_with_count,
    PFN_vkCmdBindVertexBuffers2 => render::cmd_bind_vertex_buffers2,
    PFN_vkCmdBindVertexBuffers2EXT => render::cmd_bind_vertex_buffers2,
    PFN_vkCmdSetDepthTestEnable => dynamic::cmd_set_depth_test_enable,
    PFN_vkCmdSetDepthTestEnableEXT => dynamic::cmd_set_depth_test_enable,
    PFN_vkCmdSetDepthWriteEnable => dynamic::cmd_set_depth_write_enable,
    PFN_vkCmdSetDepthWriteEnableEXT => dynamic::cmd_set_depth_write_enable,
    PFN_vkCmdSetDepthCompareOp => dynamic::cmd_set_depth_compare_op,
    PFN_vkCmdSetDepthCompareOpEXT => dynamic::cmd_set_depth_compare_op,
    PFN_vkCmdSetDepthBoundsTestEnable => dynamic::cmd_set_depth_bounds_test_enable,
    PFN_vkCmdSetDepthBoundsTestEnableEXT => dynamic::cmd_set_depth_bounds_test_enable,
    PFN_vkCmdSetStencilTestEnable => dynamic::cmd_set_stencil_test_enable,
    PFN_vkCmdSetStencilTestEnableEXT => dynamic::cmd_set_stencil_test_enable,
    PFN_vkCmdSetStencilOp => dynamic::cmd_set_stencil_op,
    PFN_vkCmdSetStencilOpEXT => dynamic::cmd_set_stencil_op,
    PFN_vkCmdSetRasterizerDiscardEnable => dynamic::cmd_set_rasterizer_discard_enable,
    PFN_vkCmdSetDepthBiasEnable => dynamic::cmd_set_depth_bias_enable,
    PFN_vkCmdSetPrimitiveRestartEnable => dynamic::cmd_set_primitive_restart_enable,
    PFN_vkCmdSetScissor => dynamic::cmd_set_scissor,
    PFN_vkCmdBeginRendering => render::cmd_begin_rendering,
    PFN_vkCmdEndRendering => render::cmd_end_rendering,
    PFN_vkCmdBeginRenderingKHR => render::cmd_begin_rendering,
    PFN_vkCmdEndRenderingKHR => render::cmd_end_rendering,
    PFN_vkCreateRenderPass => pass::create_render_pass,
    PFN_vkDestroyRenderPass => pass::destroy_render_pass,
    PFN_vkGetRenderAreaGranularity => pass::get_render_area_granularity,
    PFN_vkGetRenderingAreaGranularity => pass::get_rendering_area_granularity,
    PFN_vkGetRenderingAreaGranularityKHR => pass::get_rendering_area_granularity,
    PFN_vkCreateFramebuffer => pass::create_framebuffer,
    PFN_vkDestroyFramebuffer => pass::destroy_framebuffer,
    PFN_vkCmdBeginRenderPass => pass::cmd_begin_render_pass,
    PFN_vkCmdNextSubpass => pass::cmd_next_subpass,
    PFN_vkCmdEndRenderPass => pass::cmd_end_render_pass,
    PFN_vkCreateRenderPass2 => pass::create_render_pass2,
    PFN_vkCreateRenderPass2KHR => pass::create_render_pass2,
    PFN_vkCmdBeginRenderPass2 => pass::cmd_begin_render_pass2,
    PFN_vkCmdBeginRenderPass2KHR => pass::cmd_begin_render_pass2,
    PFN_vkCmdNextSubpass2 => pass::cmd_next_subpass2,
    PFN_vkCmdNextSubpass2KHR => pass::cmd_next_subpass2,
    PFN_vkCmdEndRenderPass2 => pass::cmd_end_render_pass2,
    PFN_vkCmdEndRenderPass2KHR => pass::cmd_end_render_pass2,
    PFN_vkCreateFence => sync::create_fence,
    PFN_vkDestroyFence => sync::destroy_fence,
    PFN_vkResetFences => sync::reset_fences,
    PFN_vkGetFenceStatus => sync::get_fence_status,
    PFN_vkWaitForFences => sync::wait_for_fences,
    PFN_vkCreateSemaphore => sync::create_semaphore,
    PFN_vkDestroySemaphore => sync::destroy_semaphore,
    PFN_vkGetSemaphoreCounterValue => sync::get_semaphore_counter_value,
    PFN_vkGetSemaphoreCounterValueKHR => sync::get_semaphore_counter_value,
    PFN_vkWaitSemaphores => sync::wait_semaphores,
    PFN_vkWaitSemaphoresKHR => sync::wait_semaphores,
    PFN_vkSignalSemaphore => sync::signal_semaphore,
    PFN_vkGetSemaphoreFdKHR => sync::get_semaphore_fd,
    PFN_vkImportSemaphoreFdKHR => sync::import_semaphore_fd,
    PFN_vkSignalSemaphoreKHR => sync::signal_semaphore,
    PFN_vkCreateDescriptorSetLayout => descriptor::create_set_layout,
    PFN_vkDestroyDescriptorSetLayout => descriptor::destroy_set_layout,
    PFN_vkCreateDescriptorPool => descriptor::create_pool,
    PFN_vkDestroyDescriptorPool => descriptor::destroy_pool,
    PFN_vkResetDescriptorPool => descriptor::reset_pool,
    PFN_vkAllocateDescriptorSets => descriptor::allocate_sets,
    PFN_vkFreeDescriptorSets => descriptor::free_sets,
    PFN_vkUpdateDescriptorSets => descriptor::update_sets,
    PFN_vkGetDescriptorSetLayoutSupport => descriptor::get_set_layout_support,
    PFN_vkGetDescriptorSetLayoutSupportKHR => descriptor::get_set_layout_support,
    PFN_vkCreateDescriptorUpdateTemplate => descriptor::create_update_template,
    PFN_vkCreateDescriptorUpdateTemplateKHR => descriptor::create_update_template,
    PFN_vkDestroyDescriptorUpdateTemplate => descriptor::destroy_update_template,
    PFN_vkDestroyDescriptorUpdateTemplateKHR => descriptor::destroy_update_template,
    PFN_vkUpdateDescriptorSetWithTemplate => descriptor::update_set_with_template,
    PFN_vkUpdateDescriptorSetWithTemplateKHR => descriptor::update_set_with_template,
    PFN_vkCreateShaderModule => shader::create_shader_module,
    PFN_vkDestroyShaderModule => shader::destroy_shader_module,
    PFN_vkCreatePipelineLayout => shader::create_pipeline_layout,
    PFN_vkDestroyPipelineLayout => shader::destroy_pipeline_layout,
    PFN_vkCreateComputePipelines => shader::create_compute_pipelines,
    PFN_vkCreateGraphicsPipelines => shader::create_graphics_pipelines,
    PFN_vkDestroyPipeline => shader::destroy_pipeline,
    PFN_vkCreateSwapchainKHR => swapchain::create_swapchain,
    PFN_vkDestroySwapchainKHR => swapchain::destroy_swapchain,
    PFN_vkGetSwapchainImagesKHR => swapchain::get_swapchain_images,
    PFN_vkAcquireNextImageKHR => swapchain::acquire_next_image,
    PFN_vkAcquireNextImage2KHR => swapchain::acquire_next_image2,
    PFN_vkQueuePresentKHR => swapchain::queue_present,
    PFN_vkGetDeviceGroupPresentCapabilitiesKHR => surface::get_device_group_present_capabilities,
    PFN_vkGetDeviceGroupSurfacePresentModesKHR => surface::get_device_group_surface_present_modes,
});

fn lookup(table: fn(&[u8]) -> Option<Void>, name: *const c_char) -> Option<Void> {
    if name.is_null() {
        return None;
    }
    // SAFETY: the loader passes a nul-terminated name.
    table(unsafe { CStr::from_ptr(name) }.to_bytes())
}

pub(crate) fn has_command(name: &str, device: bool) -> bool {
    let name = name.as_bytes();
    device_command(name).is_some() || (!device && instance_command(name).is_some())
}

pub(crate) unsafe extern "system" fn get_instance_proc_addr(
    _i: VkInstance,
    name: *const c_char,
) -> Void {
    lookup(instance_command, name)
        .or_else(|| lookup(device_command, name))
        .unwrap_or(core::ptr::null())
}

pub(crate) unsafe extern "system" fn get_device_proc_addr(
    _d: VkDevice,
    name: *const c_char,
) -> Void {
    lookup(device_command, name).unwrap_or(core::ptr::null())
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "system" fn vk_icdNegotiateLoaderICDInterfaceVersion(
    version: *mut u32,
) -> VkResult {
    // SAFETY: the loader passes the version it supports.
    unsafe { *version = (*version).min(LOADER_INTERFACE) };
    VK_SUCCESS
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "system" fn vk_icdGetInstanceProcAddr(
    i: VkInstance,
    name: *const c_char,
) -> Void {
    // SAFETY: forwarded as received.
    unsafe { get_instance_proc_addr(i, name) }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "system" fn vk_icdGetPhysicalDeviceProcAddr(
    _i: VkInstance,
    name: *const c_char,
) -> Void {
    lookup(instance_command, name)
        .filter(|_| {
            // SAFETY: checked non-null by `lookup` returning Some.
            unsafe { CStr::from_ptr(name) }
                .to_bytes()
                .starts_with(b"vkGetPhysicalDevice")
        })
        .unwrap_or(core::ptr::null())
}
