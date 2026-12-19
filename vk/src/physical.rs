use core::ffi::{c_char, c_void};
use std::sync::Arc;

use stel_compiler::{DESCRIPTOR_SLOT_BYTES, MAX_SET_BYTES, MAX_WORKGROUPS, WaveSize, XFB_BUFFERS};
use stel_core::gc::v12_0_cb::ColorEncoding;
use stel_core::gc::v12_0_rsrc::SWIZZLE_1;
use stel_core::gc::v12_0_surface::{MAX_SIDE, Tiling};
use stel_core::iface::MemoryKind;
use stel_core::mem::BLOCK_SIZE;
use stel_core::vm::VA_WINDOW_BYTES;

use super::format::{Format, format};
use super::format_caps_defs::caps;
use super::handle::{dispatchable, enumerate, enumerate_into, slice};
use super::instance::{find_in_chain, put_chained as put};
use super::internal::{buffer_copies, unorm_of_srgb};
use super::modifier_defs::{AMD_FMT_MOD_GFX12_64K_2D, DRM_FORMAT_MOD_LINEAR};
use super::resource::{depth_plane, planes_of};
use super::state_defs::{
    IMAGE_MAX_ARRAY_LAYERS, IMAGE_MAX_DEPTH, IMAGE_MAX_HEIGHT, IMAGE_MAX_WIDTH, radv_limits,
};
use super::sync::SYNC_FD;
use super::video::Codec;
use super::view::Borders;
use super::vk_defs::{
    Feature, VK_COMPONENT_SWIZZLE_IDENTITY, VK_DRIVER_ID_AMD_OPEN_SOURCE,
    VK_ERROR_FORMAT_NOT_SUPPORTED, VK_ERROR_IMAGE_USAGE_NOT_SUPPORTED_KHR,
    VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT, VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT,
    VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT, VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT,
    VK_EXTERNAL_SEMAPHORE_FEATURE_EXPORTABLE_BIT, VK_EXTERNAL_SEMAPHORE_FEATURE_IMPORTABLE_BIT,
    VK_FORMAT_FEATURE_2_SAMPLED_IMAGE_DEPTH_COMPARISON_BIT, VK_FORMAT_FEATURE_BLIT_DST_BIT,
    VK_FORMAT_FEATURE_BLIT_SRC_BIT, VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BIT,
    VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BLEND_BIT, VK_FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT,
    VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT, VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT,
    VK_FORMAT_FEATURE_STORAGE_IMAGE_ATOMIC_BIT, VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT,
    VK_FORMAT_FEATURE_STORAGE_TEXEL_BUFFER_ATOMIC_BIT, VK_FORMAT_FEATURE_STORAGE_TEXEL_BUFFER_BIT,
    VK_FORMAT_FEATURE_TRANSFER_DST_BIT, VK_FORMAT_FEATURE_TRANSFER_SRC_BIT,
    VK_FORMAT_FEATURE_UNIFORM_TEXEL_BUFFER_BIT, VK_FORMAT_FEATURE_VERTEX_BUFFER_BIT,
    VK_FORMAT_FEATURE_VIDEO_DECODE_DPB_BIT_KHR, VK_FORMAT_FEATURE_VIDEO_DECODE_OUTPUT_BIT_KHR,
    VK_IMAGE_CREATE_ALIAS_BIT, VK_IMAGE_CREATE_BLOCK_TEXEL_VIEW_COMPATIBLE_BIT,
    VK_IMAGE_CREATE_CUBE_COMPATIBLE_BIT, VK_IMAGE_CREATE_EXTENDED_USAGE_BIT,
    VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT, VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT,
    VK_IMAGE_TILING_LINEAR, VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_1D, VK_IMAGE_TYPE_2D,
    VK_IMAGE_TYPE_3D, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
    VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT,
    VK_IMAGE_USAGE_SAMPLED_BIT, VK_IMAGE_USAGE_STORAGE_BIT, VK_IMAGE_USAGE_TRANSFER_DST_BIT,
    VK_IMAGE_USAGE_TRANSFER_SRC_BIT, VK_IMAGE_USAGE_TRANSIENT_ATTACHMENT_BIT,
    VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR, VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR,
    VK_MEMORY_HEAP_DEVICE_LOCAL_BIT, VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU,
    VK_POINT_CLIPPING_BEHAVIOR_ALL_CLIP_PLANES, VK_QUEUE_COMPUTE_BIT, VK_QUEUE_GRAPHICS_BIT,
    VK_QUEUE_TRANSFER_BIT, VK_QUEUE_VIDEO_DECODE_BIT_KHR, VK_RESOLVE_MODE_SAMPLE_ZERO_BIT,
    VK_SAMPLE_COUNT_1_BIT, VK_SAMPLE_COUNT_2_BIT, VK_SAMPLE_COUNT_4_BIT, VK_SAMPLE_COUNT_8_BIT,
    VK_SCOPE_SUBGROUP_KHR, VK_SEMAPHORE_TYPE_TIMELINE, VK_SHADER_FLOAT_CONTROLS_INDEPENDENCE_NONE,
    VK_SHADER_STAGE_COMPUTE_BIT, VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_2_EXT,
    VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_EXT,
    VK_STRUCTURE_TYPE_EXTERNAL_IMAGE_FORMAT_PROPERTIES, VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_3,
    VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_LIST_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_COOPERATIVE_MATRIX_PROPERTIES_KHR,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_PROPERTIES_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_STENCIL_RESOLVE_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DESCRIPTOR_INDEXING_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRM_PROPERTIES_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FLOAT_CONTROLS_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ID_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_DRM_FORMAT_MODIFIER_INFO_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_INLINE_UNIFORM_BLOCK_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_LINE_RASTERIZATION_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_3_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_4_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_5_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTIVIEW_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_POINT_CLIPPING_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROTECTED_MEMORY_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_PROPERTIES_KHR,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SAMPLER_FILTER_MINMAX_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SHADER_INTEGER_DOT_PRODUCT_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SUBGROUP_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SUBGROUP_SIZE_CONTROL_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TEXEL_BUFFER_ALIGNMENT_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_PROPERTIES_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_PROPERTIES_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_1_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_PROPERTIES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_PROPERTIES,
    VK_STRUCTURE_TYPE_QUEUE_FAMILY_QUERY_RESULT_STATUS_PROPERTIES_KHR,
    VK_STRUCTURE_TYPE_QUEUE_FAMILY_VIDEO_PROPERTIES_KHR,
    VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_CAPABILITIES_KHR,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_PROFILE_INFO_KHR,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_CAPABILITIES_KHR,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_CAPABILITIES_KHR,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PROFILE_INFO_KHR,
    VK_STRUCTURE_TYPE_VIDEO_PROFILE_LIST_INFO_KHR, VK_SUCCESS,
    VK_VIDEO_CODEC_OPERATION_DECODE_AV1_BIT_KHR, VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR,
    VkBaseOutStructure, VkComponentMapping, VkComponentTypeKHR, VkCooperativeMatrixPropertiesKHR,
    VkDrmFormatModifierProperties2EXT, VkDrmFormatModifierPropertiesEXT,
    VkDrmFormatModifierPropertiesList2EXT, VkDrmFormatModifierPropertiesListEXT,
    VkExtensionProperties, VkExtent3D, VkExternalBufferProperties, VkExternalFenceProperties,
    VkExternalImageFormatProperties, VkExternalMemoryHandleTypeFlagBits,
    VkExternalMemoryHandleTypeFlags, VkExternalMemoryProperties, VkExternalSemaphoreProperties,
    VkFormat, VkFormatFeatureFlags, VkFormatProperties, VkFormatProperties2, VkFormatProperties3,
    VkImageCreateFlags, VkImageDrmFormatModifierExplicitCreateInfoEXT,
    VkImageDrmFormatModifierListCreateInfoEXT, VkImageFormatProperties, VkImageFormatProperties2,
    VkImageTiling, VkImageType, VkImageUsageFlags, VkInstance, VkMemoryHeap, VkMemoryType,
    VkOffset2D, VkPhysicalDevice, VkPhysicalDeviceCooperativeMatrixPropertiesKHR,
    VkPhysicalDeviceCustomBorderColorPropertiesEXT, VkPhysicalDeviceDepthStencilResolveProperties,
    VkPhysicalDeviceDescriptorIndexingProperties, VkPhysicalDeviceDriverProperties,
    VkPhysicalDeviceDrmPropertiesEXT, VkPhysicalDeviceExternalBufferInfo,
    VkPhysicalDeviceExternalFenceInfo, VkPhysicalDeviceExternalImageFormatInfo,
    VkPhysicalDeviceExternalSemaphoreInfo, VkPhysicalDeviceFeatures, VkPhysicalDeviceFeatures2,
    VkPhysicalDeviceFloatControlsProperties, VkPhysicalDeviceGroupProperties,
    VkPhysicalDeviceIDProperties, VkPhysicalDeviceImageDrmFormatModifierInfoEXT,
    VkPhysicalDeviceImageFormatInfo2, VkPhysicalDeviceInlineUniformBlockProperties,
    VkPhysicalDeviceLimits, VkPhysicalDeviceLineRasterizationProperties,
    VkPhysicalDeviceMaintenance3Properties, VkPhysicalDeviceMaintenance4Properties,
    VkPhysicalDeviceMaintenance5Properties, VkPhysicalDeviceMemoryProperties,
    VkPhysicalDeviceMemoryProperties2, VkPhysicalDeviceMultiviewProperties,
    VkPhysicalDevicePointClippingProperties, VkPhysicalDeviceProperties,
    VkPhysicalDeviceProperties2, VkPhysicalDeviceProtectedMemoryProperties,
    VkPhysicalDeviceRobustness2PropertiesKHR, VkPhysicalDeviceSamplerFilterMinmaxProperties,
    VkPhysicalDeviceShaderIntegerDotProductProperties, VkPhysicalDeviceSparseImageFormatInfo2,
    VkPhysicalDeviceSubgroupProperties, VkPhysicalDeviceSubgroupSizeControlProperties,
    VkPhysicalDeviceTexelBufferAlignmentProperties, VkPhysicalDeviceTimelineSemaphoreProperties,
    VkPhysicalDeviceToolProperties, VkPhysicalDeviceTransformFeedbackPropertiesEXT,
    VkPhysicalDeviceVertexAttributeDivisorProperties,
    VkPhysicalDeviceVertexAttributeDivisorPropertiesEXT, VkPhysicalDeviceVideoFormatInfoKHR,
    VkPhysicalDeviceVulkan11Properties, VkPhysicalDeviceVulkan12Properties,
    VkPhysicalDeviceVulkan13Properties, VkQueueFamilyProperties, VkQueueFamilyProperties2,
    VkQueueFamilyQueryResultStatusPropertiesKHR, VkQueueFamilyVideoPropertiesKHR, VkResult,
    VkSampleCountFlagBits, VkSemaphoreTypeCreateInfo, VkSparseImageFormatProperties,
    VkSparseImageFormatProperties2, VkStructureType, VkVideoCapabilitiesKHR,
    VkVideoCodecOperationFlagsKHR, VkVideoDecodeAV1CapabilitiesKHR, VkVideoDecodeAV1ProfileInfoKHR,
    VkVideoDecodeCapabilitiesKHR, VkVideoDecodeH264CapabilitiesKHR,
    VkVideoDecodeH264ProfileInfoKHR, VkVideoFormatPropertiesKHR, VkVideoProfileInfoKHR,
    VkVideoProfileListInfoKHR,
};
use super::{Shared, advert, decode};

const MAX_WORKGROUP_INVOCATIONS: u32 = 1024;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct SubgroupSizes {
    min: u32,
    max: u32,
    per_workgroup: u32,
}

fn subgroup_sizes(widest: WaveSize) -> SubgroupSizes {
    let min = WaveSize::W32.lanes();
    SubgroupSizes {
        min,
        max: widest.lanes(),
        per_workgroup: MAX_WORKGROUP_INVOCATIONS / min,
    }
}
/// Driver decision: push constants this driver passes in user data.
pub(crate) const MAX_PUSH_CONSTANT_BYTES: u32 = 128;
/// Descriptor sets bound at once, each one address: as many as the compiler
/// gives a shader, which is also Vulkan's floor.
pub(crate) const MAX_BOUND_SETS: u32 = stel_compiler::MAX_SETS as u32;

const SAMPLE_COUNTS: u32 =
    VK_SAMPLE_COUNT_1_BIT | VK_SAMPLE_COUNT_2_BIT | VK_SAMPLE_COUNT_4_BIT | VK_SAMPLE_COUNT_8_BIT;

pub(crate) struct PhysicalDevice {
    pub shared: Arc<Shared>,
}

impl PhysicalDevice {
    pub(crate) fn new(shared: Arc<Shared>) -> Self {
        Self { shared }
    }
}

/// # Safety
/// `h` is a physical device this driver made.
unsafe fn phys<'a>(h: VkPhysicalDevice) -> &'a PhysicalDevice {
    // SAFETY: per the contract above.
    unsafe { dispatchable::<PhysicalDevice>(h) }
}

pub(crate) fn properties(shared: &Shared) -> VkPhysicalDeviceProperties {
    let p = &shared.props;
    let mut out: VkPhysicalDeviceProperties = super::vk_defs::zeroed();
    out.apiVersion = advert::api_version();
    out.driverVersion = 1;
    out.vendorID = p.vendor_id as u32;
    out.deviceID = p.device_id as u32;
    out.deviceType = VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU;
    let name = format!(
        "stel gfx{}.{} ({:04x}:{:04x}, {} CUs)",
        p.isa.gfx_major, p.isa.gfx_minor, p.vendor_id, p.device_id, p.gc.num_cu_total
    );
    for (dst, &b) in out.deviceName.iter_mut().zip(name.as_bytes()) {
        *dst = b as c_char;
    }
    out.pipelineCacheUUID[..2].copy_from_slice(&[p.isa.gfx_major, p.isa.gfx_minor]);
    out.limits = limits(shared);
    out
}

fn limits(shared: &Shared) -> VkPhysicalDeviceLimits {
    let p = &shared.props;
    let mut l: VkPhysicalDeviceLimits = super::vk_defs::zeroed();
    // radv's, where this driver's paths take what radv's take; then what
    // this driver decides itself.
    radv_limits(&mut l);
    l.maxMemoryAllocationCount = u32::MAX;
    // A buffer range is u32 in Vulkan; shaders reach 4 GiB and more by 64-bit
    // loads, which the type caps one byte short of.
    l.maxStorageBufferRange = u32::MAX;
    l.maxUniformBufferRange = u32::MAX;
    l.maxPushConstantsSize = MAX_PUSH_CONSTANT_BYTES;
    l.maxBoundDescriptorSets = MAX_BOUND_SETS;
    // Each limit counts descriptors that take a slot apiece, a combined image
    // and sampler counting as a sampler and an image, so six kinds at their
    // limits fill six slots each, and that must fit one set.
    let descriptors = MAX_SET_BYTES / (6 * DESCRIPTOR_SLOT_BYTES);
    for limit in [
        &mut l.maxPerStageDescriptorSamplers,
        &mut l.maxPerStageDescriptorUniformBuffers,
        &mut l.maxPerStageDescriptorStorageBuffers,
        &mut l.maxPerStageDescriptorSampledImages,
        &mut l.maxPerStageDescriptorStorageImages,
        &mut l.maxPerStageDescriptorInputAttachments,
        &mut l.maxPerStageResources,
        &mut l.maxDescriptorSetSamplers,
        &mut l.maxDescriptorSetUniformBuffers,
        &mut l.maxDescriptorSetUniformBuffersDynamic,
        &mut l.maxDescriptorSetStorageBuffers,
        &mut l.maxDescriptorSetStorageBuffersDynamic,
        &mut l.maxDescriptorSetSampledImages,
        &mut l.maxDescriptorSetStorageImages,
        &mut l.maxDescriptorSetInputAttachments,
        &mut l.maxFragmentCombinedOutputResources,
    ] {
        *limit = descriptors;
    }
    l.bufferImageGranularity = 1;
    l.maxComputeSharedMemorySize = p.gc.lds_size_per_cu_bytes;
    l.maxComputeWorkGroupInvocations = MAX_WORKGROUP_INVOCATIONS;
    l.maxComputeWorkGroupSize = [MAX_WORKGROUP_INVOCATIONS; 3];
    l.maxComputeWorkGroupCount = MAX_WORKGROUPS;
    l.maxImageDimension1D = MAX_SIDE.min(IMAGE_MAX_WIDTH);
    l.maxImageDimension2D = max_extent();
    l.maxImageDimension3D = max_extent_3d();
    l.maxImageDimensionCube = max_extent();
    // One viewport and scissor until the draw path writes more.
    l.maxViewports = 1;
    l.minMemoryMapAlignment = 4096;
    // CP and shader access needs dword alignment; storage offsets follow the
    // 4-byte granularity of buffer descriptors.
    l.minStorageBufferOffsetAlignment = 4;
    l.minUniformBufferOffsetAlignment = 4;
    l.optimalBufferCopyOffsetAlignment = 4;
    l.optimalBufferCopyRowPitchAlignment = 4;
    l.nonCoherentAtomSize = 4;
    l.timestampComputeAndGraphics = 1;
    // Navi 48's reference crystal clock is 100 MHz (10 ns per GPU clock tick).
    l.timestampPeriod = 10.0;
    if !advert::offers(Feature::largePoints) {
        l.pointSizeRange = [1.0, 1.0];
        l.pointSizeGranularity = 0.0;
    }
    l.framebufferColorSampleCounts = SAMPLE_COUNTS;
    l.framebufferDepthSampleCounts = SAMPLE_COUNTS;
    l.framebufferStencilSampleCounts = SAMPLE_COUNTS;
    l.framebufferNoAttachmentsSampleCounts = SAMPLE_COUNTS;
    l.sampledImageColorSampleCounts = SAMPLE_COUNTS;
    l.sampledImageIntegerSampleCounts = SAMPLE_COUNTS;
    l.sampledImageDepthSampleCounts = SAMPLE_COUNTS;
    l.sampledImageStencilSampleCounts = SAMPLE_COUNTS;
    l.storageImageSampleCounts = VK_SAMPLE_COUNT_1_BIT;
    l.maxSamplerAllocationCount = 4000;
    // `BLOCK_SIZE` is the interface's allocation granularity, not a card fact.
    l.sparseAddressSpaceSize = BLOCK_SIZE;
    l
}

pub(crate) unsafe extern "system" fn get_properties(
    h: VkPhysicalDevice,
    out: *mut VkPhysicalDeviceProperties,
) {
    // SAFETY: the loader passes this driver's handle and a valid out pointer.
    unsafe { *out = properties(&phys(h).shared) };
}

pub(crate) unsafe extern "system" fn get_properties2(
    h: VkPhysicalDevice,
    out: *mut VkPhysicalDeviceProperties2,
) {
    // SAFETY: as above; the chain is the caller's, each entry of its type.
    unsafe {
        let shared = &phys(h).shared;
        (*out).properties = properties(shared);
        let mut next = (*out).pNext.cast::<VkBaseOutStructure>();
        while !next.is_null() {
            chained_properties(shared, (*next).sType, next.cast());
            next = (*next).pNext;
        }
    }
}

fn copy_cstr(dst: &mut [c_char], src: &str) {
    for (d, &b) in dst.iter_mut().zip(src.as_bytes()) {
        *d = b as c_char;
    }
}

fn vulkan_1_1_props(p: &stel_core::props::DeviceProps) -> VkPhysicalDeviceVulkan11Properties {
    let mut v: VkPhysicalDeviceVulkan11Properties = super::vk_defs::zeroed();
    v.deviceUUID[..4].copy_from_slice(&[0x02, 0x10, 0x50, 0x75]);
    v.deviceUUID[4..6].copy_from_slice(&p.vendor_id.to_le_bytes());
    v.deviceUUID[6..8].copy_from_slice(&p.device_id.to_le_bytes());
    v.driverUUID[..4].copy_from_slice(b"stel");
    v.driverUUID[4..6].copy_from_slice(&[p.isa.gfx_major, p.isa.gfx_minor]);
    v.subgroupSize = advert::waves().usual.lanes();
    v.subgroupSupportedStages = VK_SHADER_STAGE_COMPUTE_BIT;
    v.subgroupSupportedOperations = advert::subgroup_operations();
    v.pointClippingBehavior = VK_POINT_CLIPPING_BEHAVIOR_ALL_CLIP_PLANES;
    if advert::offers(Feature::multiview) {
        v.maxMultiviewViewCount = 32;
        v.maxMultiviewInstanceIndex = i32::MAX as u32;
    }
    v.maxPerSetDescriptors = u32::MAX / 32;
    v.maxMemoryAllocationSize = VA_WINDOW_BYTES;
    v
}

fn vulkan_1_2_props(p: &stel_core::props::DeviceProps) -> VkPhysicalDeviceVulkan12Properties {
    let mut v: VkPhysicalDeviceVulkan12Properties = super::vk_defs::zeroed();
    v.driverID = VK_DRIVER_ID_AMD_OPEN_SOURCE;
    copy_cstr(&mut v.driverName, "stel");
    copy_cstr(
        &mut v.driverInfo,
        &format!("stel gfx{}.{}", p.isa.gfx_major, p.isa.gfx_minor),
    );
    // Not earned: no CTS run has passed. wgpu hides a driver that says 0.
    v.conformanceVersion.major = 1;
    v.conformanceVersion.minor = 3;
    v.denormBehaviorIndependence = VK_SHADER_FLOAT_CONTROLS_INDEPENDENCE_NONE;
    v.roundingModeIndependence = VK_SHADER_FLOAT_CONTROLS_INDEPENDENCE_NONE;
    v.supportedDepthResolveModes = VK_RESOLVE_MODE_SAMPLE_ZERO_BIT;
    v.supportedStencilResolveModes = VK_RESOLVE_MODE_SAMPLE_ZERO_BIT;
    v.maxTimelineSemaphoreValueDifference = u64::MAX;
    v.framebufferIntegerColorSampleCounts = SAMPLE_COUNTS;
    v
}

fn vulkan_1_3_props() -> VkPhysicalDeviceVulkan13Properties {
    let mut v: VkPhysicalDeviceVulkan13Properties = super::vk_defs::zeroed();
    let sizes = subgroup_sizes(advert::waves().widest);
    v.minSubgroupSize = sizes.min;
    v.maxSubgroupSize = sizes.max;
    v.maxComputeWorkgroupSubgroups = sizes.per_workgroup;
    v.requiredSubgroupSizeStages = VK_SHADER_STAGE_COMPUTE_BIT;
    v.maxInlineUniformBlockSize = 256;
    v.maxPerStageDescriptorInlineUniformBlocks = 4;
    v.maxPerStageDescriptorUpdateAfterBindInlineUniformBlocks = 4;
    v.maxDescriptorSetInlineUniformBlocks = 4;
    v.maxDescriptorSetUpdateAfterBindInlineUniformBlocks = 4;
    v.maxInlineUniformTotalSize = 4096;
    v.storageTexelBufferOffsetAlignmentBytes = 4;
    v.storageTexelBufferOffsetSingleTexelAlignment = 1;
    v.uniformTexelBufferOffsetAlignmentBytes = 4;
    v.uniformTexelBufferOffsetSingleTexelAlignment = 1;
    v.maxBufferSize = VA_WINDOW_BYTES;
    // Four packed bytes against four, of any signedness, are one
    // `v_dot4_i32_iu8`.
    v.integerDotProduct4x8BitPackedUnsignedAccelerated = 1;
    v.integerDotProduct4x8BitPackedSignedAccelerated = 1;
    v.integerDotProduct4x8BitPackedMixedSignednessAccelerated = 1;
    v
}

/// Fill the property structure `s` of type `ty` in a `VkPhysicalDeviceProperties2`
/// chain, keeping its `sType` and `pNext`; others are left as they are.
///
/// # Safety
/// `s` points at a structure of type `ty`.
unsafe fn chained_properties(shared: &Shared, ty: VkStructureType, s: *mut c_void) {
    let p = &shared.props;
    // SAFETY: plain data, filled below; `s` per the contract above.
    unsafe {
        match ty {
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ID_PROPERTIES => {
                let mut v: VkPhysicalDeviceIDProperties = super::vk_defs::zeroed();
                v.deviceUUID[..4].copy_from_slice(&[0x02, 0x10, 0x50, 0x75]);
                v.deviceUUID[4..6].copy_from_slice(&p.vendor_id.to_le_bytes());
                v.deviceUUID[6..8].copy_from_slice(&p.device_id.to_le_bytes());
                v.driverUUID[..4].copy_from_slice(b"stel");
                v.driverUUID[4..6].copy_from_slice(&[p.isa.gfx_major, p.isa.gfx_minor]);
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRM_PROPERTIES_EXT => {
                let mut v: VkPhysicalDeviceDrmPropertiesEXT = super::vk_defs::zeroed();
                let nodes = shared.card().drm().unwrap_or_default();
                if let Some((major, minor)) = nodes.primary {
                    v.hasPrimary = 1;
                    v.primaryMajor = major as i64;
                    v.primaryMinor = minor as i64;
                }
                if let Some((major, minor)) = nodes.render {
                    v.hasRender = 1;
                    v.renderMajor = major as i64;
                    v.renderMinor = minor as i64;
                }
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SUBGROUP_PROPERTIES => {
                let mut v: VkPhysicalDeviceSubgroupProperties = super::vk_defs::zeroed();
                v.subgroupSize = advert::waves().usual.lanes();
                v.supportedStages = VK_SHADER_STAGE_COMPUTE_BIT;
                v.supportedOperations = advert::subgroup_operations();
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_POINT_CLIPPING_PROPERTIES => {
                let mut v: VkPhysicalDevicePointClippingProperties = super::vk_defs::zeroed();
                v.pointClippingBehavior = VK_POINT_CLIPPING_BEHAVIOR_ALL_CLIP_PLANES;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_3_PROPERTIES => {
                let mut v: VkPhysicalDeviceMaintenance3Properties = super::vk_defs::zeroed();
                // A set's slots are 32 bytes, addressed by 32-bit offsets.
                v.maxPerSetDescriptors = u32::MAX / 32;
                // An allocation is one mapping; how much the card holds is
                // the heap's to say.
                v.maxMemoryAllocationSize = VA_WINDOW_BYTES;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_STENCIL_RESOLVE_PROPERTIES => {
                // No image has more than one sample, so no resolve is ever
                // asked; the mode every driver must offer is offered.
                let mut v: VkPhysicalDeviceDepthStencilResolveProperties = super::vk_defs::zeroed();
                v.supportedDepthResolveModes = VK_RESOLVE_MODE_SAMPLE_ZERO_BIT;
                v.supportedStencilResolveModes = VK_RESOLVE_MODE_SAMPLE_ZERO_BIT;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_LINE_RASTERIZATION_PROPERTIES => {
                // What radv reports of the same rasterizer, and the least
                // Vulkan allows.
                let mut v: VkPhysicalDeviceLineRasterizationProperties = super::vk_defs::zeroed();
                v.lineSubPixelPrecisionBits = 4;
                put(s, v);
            }
            // Any divisor: the vertex shader divides by a multiply, and
            // counts from the first instance, which may be any.
            // One stream, four buffers; a vertex's captured data is held in
            // the subgroup's lds. Draws by a byte count use the opaque draw
            // registers; stream queries are not yet built.
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_PROPERTIES_EXT => {
                let mut v: VkPhysicalDeviceTransformFeedbackPropertiesEXT =
                    super::vk_defs::zeroed();
                v.maxTransformFeedbackStreams = 1;
                v.maxTransformFeedbackBuffers = XFB_BUFFERS as u32;
                // Claims run past a full buffer's end before they are given
                // back; half the 32-bit range leaves them room.
                v.maxTransformFeedbackBufferSize = 1 << 31;
                v.maxTransformFeedbackStreamDataSize = 512;
                v.maxTransformFeedbackBufferDataSize = 512;
                v.maxTransformFeedbackBufferDataStride = 512;
                v.transformFeedbackDraw = 1;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_PROPERTIES_EXT => {
                let mut v: VkPhysicalDeviceVertexAttributeDivisorPropertiesEXT =
                    super::vk_defs::zeroed();
                v.maxVertexAttribDivisor = u32::MAX;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VERTEX_ATTRIBUTE_DIVISOR_PROPERTIES => {
                let mut v: VkPhysicalDeviceVertexAttributeDivisorProperties =
                    super::vk_defs::zeroed();
                v.maxVertexAttribDivisor = u32::MAX;
                v.supportsNonZeroFirstInstance = 1;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_PROPERTIES_EXT => {
                // Every slot of the border colour table.
                let mut v: VkPhysicalDeviceCustomBorderColorPropertiesEXT =
                    super::vk_defs::zeroed();
                if advert::offers(Feature::customBorderColors) {
                    v.maxCustomBorderColorSamplers = Borders::SLOTS.into();
                }
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_PROPERTIES_KHR => {
                // Buffer descriptors bound ranges in 4-byte units.
                let mut v: VkPhysicalDeviceRobustness2PropertiesKHR = super::vk_defs::zeroed();
                v.robustStorageBufferAccessSizeAlignment = 4;
                v.robustUniformBufferAccessSizeAlignment = 4;
                put(s, v);
            }
            // A view is a replay into a layer: any of the view mask's 32
            // bits, and the instance index untouched (read signed in shaders).
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTIVIEW_PROPERTIES => {
                let mut v: VkPhysicalDeviceMultiviewProperties = super::vk_defs::zeroed();
                if advert::offers(Feature::multiview) {
                    v.maxMultiviewViewCount = 32;
                    v.maxMultiviewInstanceIndex = i32::MAX as u32;
                }
                put(s, v);
            }
            // A semaphore's value and a wait's are compared as they are
            // given, however far apart.
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_PROPERTIES => {
                let mut v: VkPhysicalDeviceTimelineSemaphoreProperties = super::vk_defs::zeroed();
                v.maxTimelineSemaphoreValueDifference = u64::MAX;
                put(s, v);
            }
            // Protected memory and maintenance5's guarantees: none offered,
            // which their zeroed limits say.
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROTECTED_MEMORY_PROPERTIES => put(
                s,
                super::vk_defs::zeroed::<VkPhysicalDeviceProtectedMemoryProperties>(),
            ),
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_5_PROPERTIES => put(
                s,
                super::vk_defs::zeroed::<VkPhysicalDeviceMaintenance5Properties>(),
            ),
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_1_PROPERTIES => {
                put(s, vulkan_1_1_props(p));
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_PROPERTIES => {
                put(s, vulkan_1_2_props(p));
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES => {
                let p12 = vulkan_1_2_props(p);
                let mut v: VkPhysicalDeviceDriverProperties = super::vk_defs::zeroed();
                v.driverID = p12.driverID;
                v.driverName = p12.driverName;
                v.driverInfo = p12.driverInfo;
                v.conformanceVersion = p12.conformanceVersion;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FLOAT_CONTROLS_PROPERTIES => {
                let p12 = vulkan_1_2_props(p);
                let mut v: VkPhysicalDeviceFloatControlsProperties = super::vk_defs::zeroed();
                v.denormBehaviorIndependence = p12.denormBehaviorIndependence;
                v.roundingModeIndependence = p12.roundingModeIndependence;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DESCRIPTOR_INDEXING_PROPERTIES => put(
                s,
                super::vk_defs::zeroed::<VkPhysicalDeviceDescriptorIndexingProperties>(),
            ),
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SAMPLER_FILTER_MINMAX_PROPERTIES => put(
                s,
                super::vk_defs::zeroed::<VkPhysicalDeviceSamplerFilterMinmaxProperties>(),
            ),
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_PROPERTIES => {
                put(s, vulkan_1_3_props());
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_4_PROPERTIES => {
                let mut v: VkPhysicalDeviceMaintenance4Properties = super::vk_defs::zeroed();
                v.maxBufferSize = VA_WINDOW_BYTES;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SUBGROUP_SIZE_CONTROL_PROPERTIES => {
                let mut v: VkPhysicalDeviceSubgroupSizeControlProperties = super::vk_defs::zeroed();
                let sizes = subgroup_sizes(advert::waves().widest);
                v.minSubgroupSize = sizes.min;
                v.maxSubgroupSize = sizes.max;
                v.maxComputeWorkgroupSubgroups = sizes.per_workgroup;
                v.requiredSubgroupSizeStages = VK_SHADER_STAGE_COMPUTE_BIT;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_COOPERATIVE_MATRIX_PROPERTIES_KHR => {
                let mut v: VkPhysicalDeviceCooperativeMatrixPropertiesKHR =
                    super::vk_defs::zeroed();
                v.cooperativeMatrixSupportedStages = VK_SHADER_STAGE_COMPUTE_BIT;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_INLINE_UNIFORM_BLOCK_PROPERTIES => {
                let mut v: VkPhysicalDeviceInlineUniformBlockProperties = super::vk_defs::zeroed();
                v.maxInlineUniformBlockSize = 256;
                v.maxPerStageDescriptorInlineUniformBlocks = 4;
                v.maxPerStageDescriptorUpdateAfterBindInlineUniformBlocks = 4;
                v.maxDescriptorSetInlineUniformBlocks = 4;
                v.maxDescriptorSetUpdateAfterBindInlineUniformBlocks = 4;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TEXEL_BUFFER_ALIGNMENT_PROPERTIES => {
                let mut v: VkPhysicalDeviceTexelBufferAlignmentProperties =
                    super::vk_defs::zeroed();
                v.storageTexelBufferOffsetAlignmentBytes = 4;
                v.storageTexelBufferOffsetSingleTexelAlignment = 1;
                v.uniformTexelBufferOffsetAlignmentBytes = 4;
                v.uniformTexelBufferOffsetSingleTexelAlignment = 1;
                put(s, v);
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SHADER_INTEGER_DOT_PRODUCT_PROPERTIES => {
                let p = vulkan_1_3_props();
                let mut v: VkPhysicalDeviceShaderIntegerDotProductProperties =
                    super::vk_defs::zeroed();
                v.integerDotProduct4x8BitPackedUnsignedAccelerated =
                    p.integerDotProduct4x8BitPackedUnsignedAccelerated;
                v.integerDotProduct4x8BitPackedSignedAccelerated =
                    p.integerDotProduct4x8BitPackedSignedAccelerated;
                v.integerDotProduct4x8BitPackedMixedSignednessAccelerated =
                    p.integerDotProduct4x8BitPackedMixedSignednessAccelerated;
                put(s, v);
            }
            _ => {}
        }
    }
}

pub(crate) unsafe extern "system" fn get_tool_properties(
    _h: VkPhysicalDevice,
    count: *mut u32,
    out: *mut VkPhysicalDeviceToolProperties,
) -> VkResult {
    // SAFETY: valid count and optional out array.
    unsafe { enumerate::<VkPhysicalDeviceToolProperties>(&[], count, out) }
}

/// The products the compiler lowers, each a subgroup's 16x16 by 16x16 added
/// onto 16x16, as what the two multiplied and what they are added onto hold:
/// halves or fp8 (e4m3/e5m2) onto floats, and bytes of either signedness onto
/// 32-bit integers of either, wrapping.
const PRODUCTS: [[VkComponentTypeKHR; 3]; 13] = {
    use super::vk_defs::{
        VK_COMPONENT_TYPE_FLOAT8_E4M3_EXT as E4M3, VK_COMPONENT_TYPE_FLOAT8_E5M2_EXT as E5M2,
        VK_COMPONENT_TYPE_FLOAT16_KHR as F16, VK_COMPONENT_TYPE_FLOAT32_KHR as F32,
        VK_COMPONENT_TYPE_SINT8_KHR as S8, VK_COMPONENT_TYPE_SINT32_KHR as S32,
        VK_COMPONENT_TYPE_UINT8_KHR as U8, VK_COMPONENT_TYPE_UINT32_KHR as U32,
    };
    [
        [F16, F16, F32],
        [E4M3, E4M3, F32],
        [E4M3, E5M2, F32],
        [E5M2, E4M3, F32],
        [E5M2, E5M2, F32],
        [S8, S8, S32],
        [S8, U8, S32],
        [U8, S8, S32],
        [U8, U8, S32],
        [S8, S8, U32],
        [S8, U8, U32],
        [U8, S8, U32],
        [U8, U8, U32],
    ]
};

pub(crate) unsafe extern "system" fn get_cooperative_matrix_properties(
    _h: VkPhysicalDevice,
    count: *mut u32,
    out: *mut VkCooperativeMatrixPropertiesKHR,
) -> VkResult {
    let n = if advert::shown(advert::MATRICES) {
        PRODUCTS.len()
    } else {
        0
    };
    // SAFETY: two-call buffers; the caller fills each sType and pNext.
    unsafe {
        enumerate_into(n, count, out, |i, to| {
            let [a, b, c] = PRODUCTS[i];
            to.MSize = 16;
            to.NSize = 16;
            to.KSize = 16;
            to.AType = a;
            to.BType = b;
            to.CType = c;
            to.ResultType = c;
            to.saturatingAccumulation = 0;
            to.scope = VK_SCOPE_SUBGROUP_KHR;
        })
    }
}

pub(crate) unsafe extern "system" fn get_features(
    _h: VkPhysicalDevice,
    out: *mut VkPhysicalDeviceFeatures,
) {
    // SAFETY: valid out pointer.
    unsafe { *out = advert::features() };
}

pub(crate) unsafe extern "system" fn get_features2(
    _h: VkPhysicalDevice,
    out: *mut VkPhysicalDeviceFeatures2,
) {
    // SAFETY: valid out pointer and chain.
    unsafe {
        (*out).features = advert::features();
        let mut next = (*out).pNext.cast::<VkBaseOutStructure>();
        while !next.is_null() {
            advert::chained_features((*next).sType, next.cast());
            next = (*next).pNext;
        }
    }
}

fn memory_properties(shared: &Shared) -> VkPhysicalDeviceMemoryProperties {
    let mut m: VkPhysicalDeviceMemoryProperties = super::vk_defs::zeroed();
    for (ty, kind) in m.memoryTypes.iter_mut().zip(shared.memory_kinds()) {
        *ty = VkMemoryType {
            propertyFlags: kind.flags,
            heapIndex: (kind.place == MemoryKind::Host) as u32,
        };
        m.memoryTypeCount += 1;
    }
    m.memoryHeapCount = 1;
    m.memoryHeaps[0] = VkMemoryHeap {
        size: shared.props.vram_size_bytes,
        flags: VK_MEMORY_HEAP_DEVICE_LOCAL_BIT,
    };
    if shared.has_host_memory() {
        m.memoryHeapCount = 2;
        m.memoryHeaps[1] = VkMemoryHeap {
            size: shared.host_bytes,
            flags: 0,
        };
    }
    m
}

pub(crate) unsafe extern "system" fn get_memory_properties(
    h: VkPhysicalDevice,
    out: *mut VkPhysicalDeviceMemoryProperties,
) {
    // SAFETY: as above.
    unsafe { *out = memory_properties(&phys(h).shared) };
}

pub(crate) unsafe extern "system" fn get_memory_properties2(
    h: VkPhysicalDevice,
    out: *mut VkPhysicalDeviceMemoryProperties2,
) {
    // SAFETY: as above.
    unsafe { (*out).memoryProperties = memory_properties(&phys(h).shared) };
}

pub(crate) const GRAPHICS_FAMILY: u32 = 0;
pub(crate) const COMPUTE_FAMILY: u32 = 1;
/// Not transfer: ffmpeg would take it for its transfer family.
pub(crate) const VIDEO_FAMILY: u32 = 2;
pub(crate) const QUEUE_FAMILIES: usize = 3;

/// Each family by its index, with the video codecs it decodes, and how
/// many of them are shown.
fn queue_families() -> (
    [(VkQueueFamilyProperties, VkVideoCodecOperationFlagsKHR); QUEUE_FAMILIES],
    usize,
) {
    let family = |flags, timestamp_bits| VkQueueFamilyProperties {
        queueFlags: flags,
        queueCount: 1,
        timestampValidBits: timestamp_bits,
        minImageTransferGranularity: VkExtent3D {
            width: 1,
            height: 1,
            depth: 1,
        },
    };
    let graphics = VK_QUEUE_GRAPHICS_BIT | VK_QUEUE_COMPUTE_BIT | VK_QUEUE_TRANSFER_BIT;
    let compute = VK_QUEUE_COMPUTE_BIT | VK_QUEUE_TRANSFER_BIT;
    let video = (
        family(VK_QUEUE_VIDEO_DECODE_BIT_KHR, 0),
        VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR | VK_VIDEO_CODEC_OPERATION_DECODE_AV1_BIT_KHR,
    );
    let shown = advert::shown(advert::VIDEO);
    (
        [(family(graphics, 64), 0), (family(compute, 64), 0), video],
        2 + shown as usize,
    )
}

pub(crate) unsafe extern "system" fn get_queue_family_properties(
    _h: VkPhysicalDevice,
    count: *mut u32,
    out: *mut VkQueueFamilyProperties,
) {
    let (families, n) = queue_families();
    // SAFETY: two-call buffers.
    unsafe { enumerate_into(n, count, out, |i, to| *to = families[i].0) };
}

pub(crate) unsafe extern "system" fn get_queue_family_properties2(
    _h: VkPhysicalDevice,
    count: *mut u32,
    out: *mut VkQueueFamilyProperties2,
) {
    let (families, n) = queue_families();
    // SAFETY: two-call buffers; the caller fills each sType and pNext.
    unsafe {
        enumerate_into(n, count, out, |i, to| {
            let (family, operations) = families[i];
            to.queueFamilyProperties = family;
            let ty = VK_STRUCTURE_TYPE_QUEUE_FAMILY_VIDEO_PROPERTIES_KHR;
            if let Some(v) = find_in_chain(to.pNext, ty) {
                (*v.cast::<VkQueueFamilyVideoPropertiesKHR>()).videoCodecOperations = operations;
            }
            let ty = VK_STRUCTURE_TYPE_QUEUE_FAMILY_QUERY_RESULT_STATUS_PROPERTIES_KHR;
            if let Some(q) = find_in_chain(to.pNext, ty) {
                (*q.cast::<VkQueueFamilyQueryResultStatusPropertiesKHR>())
                    .queryResultStatusSupport = 0;
            }
        });
    }
}

pub(crate) fn color_encoding(f: VkFormat) -> Option<ColorEncoding> {
    let c = caps(f)?.color?;
    Some(ColorEncoding {
        format: c.format,
        number: c.number,
        swap: c.swap,
        no_alpha: format(f)?.swizzle[3] == SWIZZLE_1,
    })
}

/// The widest 2d image side: radv's, as far as the layout code is checked
/// against addrlib.
pub(crate) fn max_extent() -> u32 {
    MAX_SIDE.min(IMAGE_MAX_WIDTH).min(IMAGE_MAX_HEIGHT)
}

/// The widest 3d image side: radv's (its smallest of the three).
fn max_extent_3d() -> u32 {
    max_extent().min(IMAGE_MAX_DEPTH)
}

/// Of what radv says a colour image of a format supports, what this driver
/// has built: views for sampling (filtered too) and storage, colour targets
/// with blending, blits (`blit`); copies by texel size (`transfer`).
const IMAGE_BUILT: VkFormatFeatureFlags = VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT
    | VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT
    | VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT
    | VK_FORMAT_FEATURE_STORAGE_IMAGE_ATOMIC_BIT
    | VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BIT
    | VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BLEND_BIT
    | VK_FORMAT_FEATURE_BLIT_SRC_BIT
    | VK_FORMAT_FEATURE_BLIT_DST_BIT;

/// Of a depth or stencil image's: depth targets.
const DEPTH_BUILT: VkFormatFeatureFlags = VK_FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT;

/// Of a depth or stencil image's, besides: views of either plane for
/// sampling, filtered too where radv filters, and blit sources.
const DEPTH_SAMPLED: VkFormatFeatureFlags = VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT
    | VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT
    | VK_FORMAT_FEATURE_BLIT_SRC_BIT;

/// A blit stores through the format its shader writes (the unorm counterpart
/// for sRGB), so `BLIT_DST` holds only when that storage format supports storage.
fn blit(
    features: VkFormatFeatureFlags,
    store_features: VkFormatFeatureFlags,
) -> VkFormatFeatureFlags {
    if store_features & VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT == 0 {
        features & !VK_FORMAT_FEATURE_BLIT_DST_BIT
    } else {
        features
    }
}

/// The copy features, given whether every plane of an image is copied.
fn transfer(copies: bool) -> VkFormatFeatureFlags {
    copies as u32 * (VK_FORMAT_FEATURE_TRANSFER_SRC_BIT | VK_FORMAT_FEATURE_TRANSFER_DST_BIT)
}

const BUFFER_BUILT: VkFormatFeatureFlags = VK_FORMAT_FEATURE_VERTEX_BUFFER_BIT
    | VK_FORMAT_FEATURE_UNIFORM_TEXEL_BUFFER_BIT
    | VK_FORMAT_FEATURE_STORAGE_TEXEL_BUFFER_BIT
    | VK_FORMAT_FEATURE_STORAGE_TEXEL_BUFFER_ATOMIC_BIT;

const PLANAR_BUILT: VkFormatFeatureFlags = VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT
    | VK_FORMAT_FEATURE_TRANSFER_SRC_BIT
    | VK_FORMAT_FEATURE_TRANSFER_DST_BIT;

/// A multi-planar format's planes, as vk.xml lists them.
pub(crate) fn listed_planes(f: VkFormat) -> Option<&'static [stel_vk_defs::Plane]> {
    let planes = stel_vk_defs::format_desc(f)?.planes;
    (!planes.is_empty()).then_some(planes)
}

fn features_in(p: &VkFormatProperties, tiling: VkImageTiling) -> VkFormatFeatureFlags {
    match tiling {
        VK_IMAGE_TILING_LINEAR => p.linearTilingFeatures,
        _ => p.optimalTilingFeatures,
    }
}

/// The tiling Vulkan names an image of this tiling by.
fn vk_tiling(t: Tiling) -> VkImageTiling {
    match t {
        Tiling::Linear => VK_IMAGE_TILING_LINEAR,
        Tiling::Swizzle64K2d => VK_IMAGE_TILING_OPTIMAL,
    }
}

/// A format's features: radv's for gfx12, cut to what is built, and for
/// images to the formats `create_image` makes. A multi-planar format has
/// of `PLANAR_BUILT` what each of its planes' formats has.
pub(crate) fn format_features(f: VkFormat) -> VkFormatProperties {
    if listed_planes(f).is_some() {
        let planes = planes_of(f).unwrap_or_default();
        let planes: Vec<_> = planes
            .iter()
            .map(|p| format_features(p.vk_format))
            .collect();
        let every = |tiling| {
            let all = if planes.is_empty() { 0 } else { PLANAR_BUILT };
            let built = planes.iter().fold(all, |a, p| a & features_in(p, tiling));
            built | video_features(f, tiling)
        };
        return VkFormatProperties {
            linearTilingFeatures: every(VK_IMAGE_TILING_LINEAR),
            optimalTilingFeatures: every(VK_IMAGE_TILING_OPTIMAL),
            bufferFeatures: 0,
        };
    }
    let (Some(c), Some(d)) = (caps(f), format(f)) else {
        return VkFormatProperties {
            linearTilingFeatures: 0,
            optimalTilingFeatures: 0,
            bufferFeatures: 0,
        };
    };
    let image = match (image_format(f, &d), d.depth_stencil) {
        (false, _) => 0,
        (true, false) => IMAGE_BUILT | transfer(buffer_copies(d.bytes)),
        (true, true) => {
            let depth = c
                .depth
                .map(|z| depth_plane(z).and_then(format).map_or(0, |d| d.bytes));
            let planes = [depth, c.stencil.then_some(1)];
            let copies = planes.into_iter().flatten().all(buffer_copies);
            let sampled = if !c.stencil || advert::shown(advert::STENCIL_SAMPLED) {
                DEPTH_SAMPLED
            } else {
                0
            };
            DEPTH_BUILT | sampled | transfer(copies)
        }
    };
    let store = caps(unorm_of_srgb(f).0);
    VkFormatProperties {
        linearTilingFeatures: blit(
            c.linear as u32 & image,
            store.map_or(0, |s| s.linear as u32) & image,
        ),
        optimalTilingFeatures: blit(
            c.optimal as u32 & image,
            store.map_or(0, |s| s.optimal as u32) & image,
        ),
        bufferFeatures: c.buffer as u32 & BUFFER_BUILT,
    }
}

fn video_features(f: VkFormat, tiling: VkImageTiling) -> VkFormatFeatureFlags {
    if f != decode::PICTURE_FORMAT || !advert::shown(advert::VIDEO) {
        return 0;
    }
    let refers = decode::tilings(VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR).contains(&tiling);
    VK_FORMAT_FEATURE_VIDEO_DECODE_OUTPUT_BIT_KHR
        | if refers {
            VK_FORMAT_FEATURE_VIDEO_DECODE_DPB_BIT_KHR
        } else {
            0
        }
}

/// The formats images are made in: colour formats a texture reads, and the
/// depth and stencil formats radv makes targets of (not d24s8).
pub(crate) fn image_format(f: VkFormat, d: &Format) -> bool {
    let target = caps(f)
        .is_some_and(|c| c.optimal & VK_FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT as u64 != 0);
    !d.buffers_only && (!d.depth_stencil || target)
}

pub(crate) unsafe extern "system" fn get_format_properties(
    _h: VkPhysicalDevice,
    format: VkFormat,
    out: *mut VkFormatProperties,
) {
    // SAFETY: valid out pointer.
    unsafe { *out = format_features(format) };
}

pub(crate) unsafe extern "system" fn enumerate_device_extension_properties(
    _h: VkPhysicalDevice,
    _layer: *const c_char,
    count: *mut u32,
    out: *mut VkExtensionProperties,
) -> VkResult {
    let exts = advert::extensions(advert::DEVICE_EXTENSIONS);
    // SAFETY: two-call buffers.
    unsafe { enumerate(&exts, count, out) }
}

pub(crate) unsafe extern "system" fn get_image_format_properties(
    _h: VkPhysicalDevice,
    format: VkFormat,
    ty: VkImageType,
    tiling: VkImageTiling,
    usage: VkImageUsageFlags,
    flags: VkImageCreateFlags,
    out: *mut VkImageFormatProperties,
) -> VkResult {
    let props = image_format_properties(format, ty, tiling, usage, flags);
    // SAFETY: valid out pointer. A combination not supported reads as all
    // zeros, as Vulkan requires.
    unsafe { *out = props.unwrap_or(super::vk_defs::zeroed()) };
    match props {
        Some(_) => VK_SUCCESS,
        None => VK_ERROR_FORMAT_NOT_SUPPORTED,
    }
}

const NEEDS: [(VkImageUsageFlags, VkFormatFeatureFlags); 8] = {
    let target =
        VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BIT | VK_FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT;
    [
        (
            VK_IMAGE_USAGE_SAMPLED_BIT,
            VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT,
        ),
        (
            VK_IMAGE_USAGE_STORAGE_BIT,
            VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT,
        ),
        (
            VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
            VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BIT,
        ),
        (
            VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT,
            VK_FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT,
        ),
        (VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT, target),
        (VK_IMAGE_USAGE_TRANSIENT_ATTACHMENT_BIT, target),
        (
            VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR,
            VK_FORMAT_FEATURE_VIDEO_DECODE_OUTPUT_BIT_KHR,
        ),
        (
            VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR,
            VK_FORMAT_FEATURE_VIDEO_DECODE_DPB_BIT_KHR,
        ),
    ]
};

fn usages(features: VkFormatFeatureFlags) -> VkImageUsageFlags {
    let transfer = [
        (
            VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
            VK_FORMAT_FEATURE_TRANSFER_SRC_BIT,
        ),
        (
            VK_IMAGE_USAGE_TRANSFER_DST_BIT,
            VK_FORMAT_FEATURE_TRANSFER_DST_BIT,
        ),
    ];
    let all = NEEDS.iter().chain(&transfer);
    all.filter(|&&(_, f)| features & f != 0)
        .fold(0, |u, &(usage, _)| u | usage)
}

pub(crate) fn image_format_properties(
    format: VkFormat,
    ty: VkImageType,
    tiling: VkImageTiling,
    usage: VkImageUsageFlags,
    flags: VkImageCreateFlags,
) -> Option<VkImageFormatProperties> {
    let of_tiling = |f| features_in(&format_features(f), tiling);
    let features = of_tiling(format);
    let planar = listed_planes(format).is_some();
    let viewed = match planar && flags & VK_IMAGE_CREATE_EXTENDED_USAGE_BIT != 0 {
        true => planes_of(format)
            .unwrap_or_default()
            .iter()
            .fold(features, |a, p| a | of_tiling(p.vk_format)),
        false => features,
    };
    let unmet = NEEDS
        .iter()
        .any(|&(u, f)| usage & u != 0 && viewed & f == 0);
    // 1d images are linear whatever is asked (mesa), and 3d ones tiled;
    // depth, stencil and multi-planar formats are 2d only
    // (`VUID-VkImageCreateInfo-format-06412`), and compressed formats tiled
    // only.
    let fmt = super::format::format(format);
    let depth_stencil = fmt.is_some_and(|d| d.depth_stencil);
    let block = fmt.map_or((1, 1), |d| d.block);
    let (extent, layers) = match ty {
        VK_IMAGE_TYPE_1D if !depth_stencil && !planar && block == (1, 1) => {
            let w = MAX_SIDE.min(IMAGE_MAX_WIDTH);
            (
                VkExtent3D {
                    width: w,
                    height: 1,
                    depth: 1,
                },
                IMAGE_MAX_ARRAY_LAYERS,
            )
        }
        VK_IMAGE_TYPE_2D if planar => (
            VkExtent3D {
                width: max_extent(),
                height: max_extent(),
                depth: 1,
            },
            1,
        ),
        VK_IMAGE_TYPE_2D => (
            VkExtent3D {
                width: max_extent(),
                height: max_extent(),
                depth: 1,
            },
            IMAGE_MAX_ARRAY_LAYERS,
        ),
        VK_IMAGE_TYPE_3D if !depth_stencil && !planar && tiling != VK_IMAGE_TILING_LINEAR => {
            let s = max_extent_3d();
            (
                VkExtent3D {
                    width: s,
                    height: s,
                    depth: s,
                },
                1,
            )
        }
        _ => return None,
    };
    // Views take their own format and type, so these flags ask nothing of
    // the image itself.
    let free = VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT
        | VK_IMAGE_CREATE_EXTENDED_USAGE_BIT
        | VK_IMAGE_CREATE_ALIAS_BIT
        | if ty == VK_IMAGE_TYPE_2D && !planar {
            VK_IMAGE_CREATE_CUBE_COMPATIBLE_BIT
        } else {
            0
        }
        | if block != (1, 1) {
            VK_IMAGE_CREATE_BLOCK_TEXEL_VIEW_COMPATIBLE_BIT
        } else {
            0
        };
    if features == 0 || unmet || flags & !free != 0 {
        return None;
    }
    let widest = extent.width.max(extent.height).max(extent.depth);
    let sample_counts = if ty == VK_IMAGE_TYPE_2D
        && !planar
        && tiling != VK_IMAGE_TILING_LINEAR
        && usage & VK_IMAGE_USAGE_STORAGE_BIT == 0
        && flags & VK_IMAGE_CREATE_CUBE_COMPATIBLE_BIT == 0
        && block == (1, 1)
    {
        SAMPLE_COUNTS
    } else {
        VK_SAMPLE_COUNT_1_BIT
    };
    Some(VkImageFormatProperties {
        maxExtent: extent,
        maxMipLevels: if planar { 1 } else { widest.ilog2() + 1 },
        maxArrayLayers: layers,
        sampleCounts: sample_counts,
        // An image is bound whole to one allocation, which is one mapping.
        maxResourceSize: VA_WINDOW_BYTES,
    })
}

pub(crate) unsafe extern "system" fn get_sparse_image_format_properties(
    _h: VkPhysicalDevice,
    _format: VkFormat,
    _ty: VkImageType,
    _samples: VkSampleCountFlagBits,
    _usage: VkImageUsageFlags,
    _tiling: VkImageTiling,
    count: *mut u32,
    _out: *mut VkSparseImageFormatProperties,
) {
    // SAFETY: valid count pointer.
    unsafe { *count = 0 };
}

pub(crate) unsafe extern "system" fn get_format_properties2(
    _h: VkPhysicalDevice,
    format: VkFormat,
    out: *mut VkFormatProperties2,
) {
    // SAFETY: valid out pointer and chain.
    unsafe {
        let f = format_features(format);
        (*out).formatProperties = f;
        let next = (*out).pNext;
        if let Some(p) = find_in_chain(next, VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_3) {
            let p = &mut *p.cast::<VkFormatProperties3>();
            let extra = |raw: u64, base: VkFormatFeatureFlags| {
                let cmp = if base & VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT != 0 {
                    raw & VK_FORMAT_FEATURE_2_SAMPLED_IMAGE_DEPTH_COMPARISON_BIT
                } else {
                    0
                };
                u64::from(base) | cmp
            };
            let (raw_lin, raw_opt) = caps(format).map_or((0, 0), |c| (c.linear, c.optimal));
            p.linearTilingFeatures = extra(raw_lin, f.linearTilingFeatures);
            p.optimalTilingFeatures = extra(raw_opt, f.optimalTilingFeatures);
            p.bufferFeatures = u64::from(f.bufferFeatures);
        }
        let planes = planes_of(format).map_or(1, |p| p.len() as u32);
        let offered = modifiers_of(format).map(|(t, features)| VkDrmFormatModifierPropertiesEXT {
            drmFormatModifier: modifier(t),
            drmFormatModifierPlaneCount: planes,
            drmFormatModifierTilingFeatures: features,
        });
        let offered: Vec<_> = offered.collect();
        let list = VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_EXT;
        if let Some(l) = find_in_chain(next, list) {
            let l = &mut *l.cast::<VkDrmFormatModifierPropertiesListEXT>();
            enumerate(
                &offered,
                &mut l.drmFormatModifierCount,
                l.pDrmFormatModifierProperties,
            );
        }
        let list = VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_2_EXT;
        if let Some(l) = find_in_chain(next, list) {
            let l = &mut *l.cast::<VkDrmFormatModifierPropertiesList2EXT>();
            let wide = offered.iter().map(|m| VkDrmFormatModifierProperties2EXT {
                drmFormatModifier: m.drmFormatModifier,
                drmFormatModifierPlaneCount: m.drmFormatModifierPlaneCount,
                drmFormatModifierTilingFeatures: m.drmFormatModifierTilingFeatures as u64,
            });
            enumerate(
                &wide.collect::<Vec<_>>(),
                &mut l.drmFormatModifierCount,
                l.pDrmFormatModifierProperties,
            );
        }
    }
}

pub(crate) fn modifier(t: Tiling) -> u64 {
    match t {
        Tiling::Linear => DRM_FORMAT_MOD_LINEAR,
        Tiling::Swizzle64K2d => AMD_FMT_MOD_GFX12_64K_2D,
    }
}

/// Tiled first: a modifier list is taken in this order.
fn offered() -> impl Iterator<Item = Tiling> {
    let tiled = advert::shown(advert::MODIFIER_64K_2D).then_some(Tiling::Swizzle64K2d);
    tiled.into_iter().chain([Tiling::Linear])
}

fn modifiers_of(f: VkFormat) -> impl Iterator<Item = (Tiling, VkFormatFeatureFlags)> {
    let p = format_features(f);
    let shared = p.linearTilingFeatures != 0;
    offered()
        .filter(move |_| shared)
        .map(move |t| (t, features_in(&p, vk_tiling(t))))
}

/// The tiling a requested one means. A drm modifier tiling means the
/// tiling of the modifier the chain names, or of the first offered that it
/// lists, which must be one the format is offered in and the image may
/// have: a 1d image is linear whatever is asked, and a reference is tiled
/// (`decode::tilings`). Unsupported otherwise.
///
/// # Safety
/// `next` is a valid input chain.
pub(crate) unsafe fn tiling_of(
    format: VkFormat,
    tiling: VkImageTiling,
    next: *const c_void,
    ty: VkImageType,
    usage: VkImageUsageFlags,
) -> Option<VkImageTiling> {
    if tiling != VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT {
        return Some(tiling);
    }
    let next = next as *mut c_void;
    // SAFETY: per the contract above.
    let named = |ty| unsafe { find_in_chain(next, ty) };
    // SAFETY: each structure found is of the type asked, its list as long
    // as it says.
    let asked: &[u64] = unsafe {
        let info = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_DRM_FORMAT_MODIFIER_INFO_EXT;
        let list = VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_LIST_CREATE_INFO_EXT;
        let explicit = VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT;
        if let Some(i) = named(info) {
            let i = &*i.cast::<VkPhysicalDeviceImageDrmFormatModifierInfoEXT>();
            core::slice::from_ref(&i.drmFormatModifier)
        } else if let Some(l) = named(list) {
            let l = &*l.cast::<VkImageDrmFormatModifierListCreateInfoEXT>();
            slice(l.pDrmFormatModifiers, l.drmFormatModifierCount)
        } else if let Some(e) = named(explicit) {
            let e = &*e.cast::<VkImageDrmFormatModifierExplicitCreateInfoEXT>();
            core::slice::from_ref(&e.drmFormatModifier)
        } else {
            &[]
        }
    };
    let may = |t: Tiling| {
        let flat = t == Tiling::Linear || ty != VK_IMAGE_TYPE_1D;
        flat && decode::tilings(usage).contains(&vk_tiling(t))
    };
    let (t, _) = modifiers_of(format).find(|&(t, _)| may(t) && asked.contains(&modifier(t)))?;
    Some(vk_tiling(t))
}

pub(crate) unsafe extern "system" fn get_image_format_properties2(
    h: VkPhysicalDevice,
    info: *const VkPhysicalDeviceImageFormatInfo2,
    out: *mut VkImageFormatProperties2,
) -> VkResult {
    // SAFETY: valid info and out pointers, their chains valid.
    unsafe {
        let i = &*info;
        let ty = find_in_chain(
            i.pNext as *mut c_void,
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO,
        )
        .map_or(0, |e| {
            (*e.cast::<VkPhysicalDeviceExternalImageFormatInfo>()).handleType
        });
        let memory = external_memory(ty);
        if ty != 0 && memory.externalMemoryFeatures == 0 {
            return VK_ERROR_FORMAT_NOT_SUPPORTED;
        }
        if let Some(p) = find_in_chain(
            (*out).pNext,
            VK_STRUCTURE_TYPE_EXTERNAL_IMAGE_FORMAT_PROPERTIES,
        ) {
            put(
                p,
                VkExternalImageFormatProperties {
                    externalMemoryProperties: memory,
                    ..super::vk_defs::zeroed()
                },
            );
        }
        let Some(tiling) = tiling_of(i.format, i.tiling, i.pNext, i.type_, i.usage) else {
            return VK_ERROR_FORMAT_NOT_SUPPORTED;
        };
        if let Err(r) = listed_profiles(i.pNext) {
            return r;
        }
        let props = &mut (*out).imageFormatProperties;
        let r = get_image_format_properties(h, i.format, i.type_, tiling, i.usage, i.flags, props);
        if i.tiling == VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT && r == VK_SUCCESS {
            props.sampleCounts = VK_SAMPLE_COUNT_1_BIT;
        }
        r
    }
}

/// # Safety
/// `p` is a valid profile, with its chain.
pub(crate) unsafe fn video_profile(p: *const VkVideoProfileInfoKHR) -> Result<Codec, VkResult> {
    // SAFETY: per the contract above; a structure of the type found.
    unsafe {
        let next = (*p).pNext as *mut c_void;
        let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PROFILE_INFO_KHR;
        let h264 = find_in_chain(next, ty).map(|h| &*h.cast::<VkVideoDecodeH264ProfileInfoKHR>());
        let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_PROFILE_INFO_KHR;
        let av1 = find_in_chain(next, ty).map(|a| &*a.cast::<VkVideoDecodeAV1ProfileInfoKHR>());
        decode::profile(&*p, h264, av1)
    }
}

/// # Safety
/// `next` is a valid input chain.
pub(crate) unsafe fn listed_profiles(next: *const c_void) -> Result<(), VkResult> {
    let ty = VK_STRUCTURE_TYPE_VIDEO_PROFILE_LIST_INFO_KHR;
    // SAFETY: per the contract above; a structure of the type found, whose
    // profiles hold their count, each valid.
    unsafe {
        let Some(list) = find_in_chain(next as *mut c_void, ty) else {
            return Ok(());
        };
        let list = &*list.cast::<VkVideoProfileListInfoKHR>();
        let profiles = slice(list.pProfiles, list.profileCount);
        profiles.iter().try_for_each(|p| video_profile(p).map(drop))
    }
}

pub(crate) unsafe extern "system" fn get_video_capabilities(
    _h: VkPhysicalDevice,
    profile: *const VkVideoProfileInfoKHR,
    out: *mut VkVideoCapabilitiesKHR,
) -> VkResult {
    // SAFETY: a valid profile and out pointer, with their chains.
    unsafe {
        let codec = match video_profile(profile) {
            Ok(codec) => codec,
            Err(r) => return r,
        };
        let c = &mut *out;
        c.flags = decode::CAPABILITIES;
        c.minBitstreamBufferOffsetAlignment = decode::BITSTREAM_OFFSET_ALIGN;
        c.minBitstreamBufferSizeAlignment = decode::BITSTREAM_SIZE_ALIGN;
        c.pictureAccessGranularity = decode::GRANULARITY;
        (c.minCodedExtent, c.maxCodedExtent) = decode::extents(codec);
        c.maxDpbSlots = codec.slots();
        c.maxActiveReferencePictures = decode::max_active_references(codec);
        c.stdHeaderVersion = decode::std_header(codec);
        let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_CAPABILITIES_KHR;
        if let Some(d) = find_in_chain(c.pNext, ty) {
            (*d.cast::<VkVideoDecodeCapabilitiesKHR>()).flags = decode::DECODE_CAPABILITIES;
        }
        let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_CAPABILITIES_KHR;
        if let Some(h) = find_in_chain(c.pNext, ty) {
            let h = &mut *h.cast::<VkVideoDecodeH264CapabilitiesKHR>();
            h.maxLevelIdc = decode::MAX_LEVEL;
            h.fieldOffsetGranularity = VkOffset2D { x: 0, y: 0 };
        }
        let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_CAPABILITIES_KHR;
        if let Some(a) = find_in_chain(c.pNext, ty) {
            (*a.cast::<VkVideoDecodeAV1CapabilitiesKHR>()).maxLevel = decode::MAX_AV1_LEVEL;
        }
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn get_video_format_properties(
    _h: VkPhysicalDevice,
    info: *const VkPhysicalDeviceVideoFormatInfoKHR,
    count: *mut u32,
    out: *mut VkVideoFormatPropertiesKHR,
) -> VkResult {
    // SAFETY: a valid info with its chain; two-call buffers whose sType and
    // pNext the caller fills.
    unsafe {
        let usage = (*info).imageUsage;
        if let Err(r) = listed_profiles((*info).pNext) {
            return r;
        }
        let video =
            VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR | VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR;
        if usage & video == 0 {
            return VK_ERROR_IMAGE_USAGE_NOT_SUPPORTED_KHR;
        }
        let features = format_features(decode::PICTURE_FORMAT);
        let of = |t| features_in(&features, t);
        let tilings: Vec<(VkImageTiling, VkImageUsageFlags)> = decode::tilings(usage)
            .iter()
            .map(|&t| (t, decode::offered_with(usage, usages(of(t)))))
            .filter(|&(_, offered)| usage & !offered == 0)
            .collect();
        if tilings.is_empty() {
            return VK_ERROR_FORMAT_NOT_SUPPORTED;
        }
        enumerate_into(tilings.len(), count, out, |i, p| {
            let (tiling, offered) = tilings[i];
            p.format = decode::PICTURE_FORMAT;
            p.componentMapping = VkComponentMapping {
                r: VK_COMPONENT_SWIZZLE_IDENTITY,
                g: VK_COMPONENT_SWIZZLE_IDENTITY,
                b: VK_COMPONENT_SWIZZLE_IDENTITY,
                a: VK_COMPONENT_SWIZZLE_IDENTITY,
            };
            p.imageCreateFlags = VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT
                | VK_IMAGE_CREATE_EXTENDED_USAGE_BIT
                | VK_IMAGE_CREATE_ALIAS_BIT;
            p.imageType = VK_IMAGE_TYPE_2D;
            p.imageTiling = tiling;
            p.imageUsageFlags = offered;
        })
    }
}

pub(crate) unsafe extern "system" fn get_sparse_image_format_properties2(
    _h: VkPhysicalDevice,
    _info: *const VkPhysicalDeviceSparseImageFormatInfo2,
    count: *mut u32,
    _out: *mut VkSparseImageFormatProperties2,
) {
    // SAFETY: valid count pointer.
    unsafe { *count = 0 };
}

pub(crate) unsafe extern "system" fn enumerate_physical_device_groups(
    i: VkInstance,
    count: *mut u32,
    out: *mut VkPhysicalDeviceGroupProperties,
) -> VkResult {
    let mut n = 0;
    // SAFETY: this driver's instance; the caller's two-call buffers.
    unsafe {
        let r = super::instance::enumerate_physical_devices(i, &mut n, core::ptr::null_mut());
        if r != VK_SUCCESS || n == 0 {
            *count = 0;
            return r;
        }
        let mut dev = core::ptr::null_mut();
        let mut one = 1;
        super::instance::enumerate_physical_devices(i, &mut one, &mut dev);
        enumerate_into(1, count, out, |_, g| {
            g.physicalDeviceCount = 1;
            g.physicalDevices[0] = dev;
            g.subsetAllocation = 0;
        })
    }
}

/// The handle types memory crosses a process as: a dma-buf fd either way,
/// an opaque fd being a dma-buf only this driver reads.
pub(crate) const SHARE_HANDLES: VkExternalMemoryHandleTypeFlags =
    VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT | VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT;

fn external_memory(ty: VkExternalMemoryHandleTypeFlagBits) -> VkExternalMemoryProperties {
    let shared = ty & SHARE_HANDLES != 0 && ty.count_ones() == 1;
    let types = if shared { SHARE_HANDLES } else { 0 };
    VkExternalMemoryProperties {
        externalMemoryFeatures: if shared {
            VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT | VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT
        } else {
            0
        },
        exportFromImportedHandleTypes: types,
        compatibleHandleTypes: types,
    }
}

pub(crate) unsafe extern "system" fn get_external_buffer_properties(
    _h: VkPhysicalDevice,
    info: *const VkPhysicalDeviceExternalBufferInfo,
    out: *mut VkExternalBufferProperties,
) {
    // SAFETY: valid info and out pointers.
    unsafe { (*out).externalMemoryProperties = external_memory((*info).handleType) };
}

pub(crate) unsafe extern "system" fn get_external_fence_properties(
    _h: VkPhysicalDevice,
    _info: *const VkPhysicalDeviceExternalFenceInfo,
    out: *mut VkExternalFenceProperties,
) {
    // SAFETY: valid out pointer.
    unsafe {
        let o = &mut *out;
        o.exportFromImportedHandleTypes = 0;
        o.compatibleHandleTypes = 0;
        o.externalFenceFeatures = 0;
    }
}

pub(crate) unsafe extern "system" fn get_external_semaphore_properties(
    _h: VkPhysicalDevice,
    info: *const VkPhysicalDeviceExternalSemaphoreInfo,
    out: *mut VkExternalSemaphoreProperties,
) {
    // SAFETY: valid info chain and out pointer.
    unsafe {
        let i = &*info;
        let timeline = find_in_chain(
            i.pNext as *mut c_void,
            VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO,
        )
        .is_some_and(|t| {
            (*t.cast::<VkSemaphoreTypeCreateInfo>()).semaphoreType == VK_SEMAPHORE_TYPE_TIMELINE
        });
        let types = if i.handleType == SYNC_FD && !timeline {
            SYNC_FD
        } else {
            0
        };
        let o = &mut *out;
        o.exportFromImportedHandleTypes = types;
        o.compatibleHandleTypes = types;
        o.externalSemaphoreFeatures = if types != 0 {
            VK_EXTERNAL_SEMAPHORE_FEATURE_EXPORTABLE_BIT
                | VK_EXTERNAL_SEMAPHORE_FEATURE_IMPORTABLE_BIT
        } else {
            0
        };
    }
}

#[cfg(test)]
mod tests {
    use stel_core::gc::v12_0_cb_defs as e;

    use super::*;
    use crate::vk_defs::{
        Compression, FORMATS, VK_FORMAT_B8G8R8A8_SRGB, VK_FORMAT_B8G8R8A8_UNORM,
        VK_FORMAT_D16_UNORM, VK_FORMAT_D24_UNORM_S8_UINT, VK_FORMAT_D32_SFLOAT, VK_FORMAT_R8_UNORM,
        VK_FORMAT_R32G32B32_SFLOAT, VK_FORMAT_S8_UINT,
    };

    #[test]
    fn a_subgroup_of_64_is_offered_where_waves_of_64_are_shown() {
        let narrow = SubgroupSizes {
            min: 32,
            max: 32,
            per_workgroup: 32,
        };
        let wide = SubgroupSizes { max: 64, ..narrow };
        let offered = |shown, asked| {
            let waves = advert::waves_of(shown, asked);
            (waves.usual.lanes(), subgroup_sizes(waves.widest))
        };
        assert_eq!(offered(false, false), (32, narrow));
        assert_eq!(offered(false, true), (32, narrow));
        assert_eq!(offered(true, false), (32, wide));
        assert_eq!(offered(true, true), (64, wide));
    }

    /// radv lets bgra8 be sampled, filtered, stored, rendered to, blended,
    /// blitted, copied and min-maxed in both tilings; of that, sampling,
    /// filtering, storage, rendering and blending are built (bits 0, 12, 1,
    /// 7 and 8; storage atomics are radv's for 32-bit integers only). As a
    /// target it is 8_8_8_8 unorm with the alternate swap (mesa's rules
    /// worked by hand). Depth formats are depth targets when tiled (bit 9)
    /// and nothing linear; radv refuses d24s8 outright. 96-bit texels have
    /// no tiled layout, but are vertex input (bit 3 of a buffer's).
    #[test]
    fn format_features_are_radvs_cut_to_what_is_built() {
        let bgra8 = format_features(VK_FORMAT_B8G8R8A8_UNORM);
        assert_eq!(bgra8.optimalTilingFeatures, 0xdd83);
        assert_eq!(bgra8.linearTilingFeatures, 0xdd83);
        // sRGB blits encode in the shader and store through their unorm view.
        let srgb = format_features(VK_FORMAT_B8G8R8A8_SRGB).optimalTilingFeatures;
        assert_eq!(srgb & 0xc00, 0xc00);
        assert_eq!(
            color_encoding(VK_FORMAT_B8G8R8A8_UNORM),
            Some(ColorEncoding {
                format: e::COLOR_8_8_8_8,
                number: e::NUMBER_UNORM,
                swap: e::SWAP_ALT,
                no_alpha: false,
            })
        );
        let d32 = format_features(VK_FORMAT_D32_SFLOAT);
        assert_eq!(
            (d32.linearTilingFeatures, d32.optimalTilingFeatures),
            (0, 0xd601)
        );
        let r8 = format_features(VK_FORMAT_R8_UNORM).optimalTilingFeatures;
        assert_eq!(r8 & 0xc000, 0xc000);
        let d16 = format_features(VK_FORMAT_D16_UNORM).optimalTilingFeatures;
        assert_eq!(d16 & 0xc000, 0xc000);
        let d24s8 = format_features(VK_FORMAT_D24_UNORM_S8_UINT);
        assert_eq!(d24s8.optimalTilingFeatures, 0);
        let s8 = format_features(VK_FORMAT_S8_UINT).optimalTilingFeatures;
        assert_eq!(s8 & 0xc000, 0xc000);
        let rgb32 = format_features(VK_FORMAT_R32G32B32_SFLOAT);
        assert_eq!(rgb32.optimalTilingFeatures, 0);
        assert_eq!(rgb32.bufferFeatures & 0x8, 0x8);
    }

    /// `textureCompressionBC` asks every BC format to be sampled, filtered
    /// and blitted from when tiled (`features.adoc`); none is linear.
    #[test]
    fn bc_formats_offer_what_texture_compression_bc_asks() {
        let asked = VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT
            | VK_FORMAT_FEATURE_BLIT_SRC_BIT
            | VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT;
        let bc = FORMATS
            .iter()
            .filter(|f| f.compressed == Some(Compression::Bc));
        for f in bc {
            let p = format_features(f.format);
            assert_eq!(p.optimalTilingFeatures & asked, asked, "{}", f.name);
            assert_eq!(p.linearTilingFeatures, 0, "{}", f.name);
        }
    }

    #[test]
    fn a_modifier_list_takes_tiled_where_it_may() {
        let tiled = advert::shown(advert::MODIFIER_64K_2D);
        let both = [DRM_FORMAT_MOD_LINEAR, AMD_FMT_MOD_GFX12_64K_2D];
        let take = |list: &[u64], ty, usage, f| {
            let l = VkImageDrmFormatModifierListCreateInfoEXT {
                sType: VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_LIST_CREATE_INFO_EXT,
                pNext: core::ptr::null(),
                drmFormatModifierCount: list.len() as u32,
                pDrmFormatModifiers: list.as_ptr(),
            };
            let drm = VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT;
            // SAFETY: a chain of one list, as long as it says.
            unsafe { tiling_of(f, drm, (&raw const l).cast(), ty, usage) }
        };
        let (linear, optimal) = (VK_IMAGE_TILING_LINEAR, VK_IMAGE_TILING_OPTIMAL);
        let (sampled, dpb) = (
            VK_IMAGE_USAGE_SAMPLED_BIT,
            VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR,
        );
        let (rgba, nv12) = (VK_FORMAT_B8G8R8A8_UNORM, decode::PICTURE_FORMAT);
        let best = if tiled { optimal } else { linear };
        assert_eq!(take(&both, VK_IMAGE_TYPE_2D, sampled, rgba), Some(best));
        assert_eq!(take(&both, VK_IMAGE_TYPE_1D, sampled, rgba), Some(linear));
        assert_eq!(take(&both[..1], VK_IMAGE_TYPE_2D, dpb, nv12), None);
        assert_eq!(
            take(&both, VK_IMAGE_TYPE_2D, dpb, nv12),
            tiled.then_some(optimal)
        );
        assert_eq!(
            take(&both, VK_IMAGE_TYPE_2D, sampled, VK_FORMAT_D32_SFLOAT),
            None
        );
    }
}
