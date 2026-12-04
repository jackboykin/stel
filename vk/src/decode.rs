use super::vk_defs::{
    STD_VIDEO_H264_LEVEL_IDC_5_2, STD_VIDEO_H264_PROFILE_IDC_BASELINE,
    STD_VIDEO_H264_PROFILE_IDC_HIGH, STD_VIDEO_H264_PROFILE_IDC_MAIN,
    VK_ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR,
    VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR,
    VK_ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR,
    VK_ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR, VK_IMAGE_TILING_LINEAR,
    VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR,
    VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_EXTENSION_NAME,
    VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_SPEC_VERSION,
    VK_VIDEO_CAPABILITY_SEPARATE_REFERENCE_IMAGES_BIT_KHR, VK_VIDEO_CHROMA_SUBSAMPLING_420_BIT_KHR,
    VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR, VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR,
    VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_COINCIDE_BIT_KHR,
    VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_DISTINCT_BIT_KHR,
    VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR,
    VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR, VkExtensionProperties, VkExtent2D,
    VkImageTiling, VkImageUsageFlags, VkResult, VkVideoCapabilityFlagsKHR,
    VkVideoDecodeCapabilityFlagsKHR, VkVideoDecodeH264ProfileInfoKHR, VkVideoProfileInfoKHR,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Profile {
    pub interlaced: bool,
}

pub(crate) fn profile(
    p: &VkVideoProfileInfoKHR,
    h264: Option<&VkVideoDecodeH264ProfileInfoKHR>,
) -> Result<Profile, VkResult> {
    if p.videoCodecOperation != VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR {
        return Err(VK_ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR);
    }
    let depth = VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR;
    if (p.chromaSubsampling, p.lumaBitDepth, p.chromaBitDepth)
        != (VK_VIDEO_CHROMA_SUBSAMPLING_420_BIT_KHR, depth, depth)
    {
        return Err(VK_ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR);
    }
    let h264 = h264.ok_or(VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR)?;
    let baseline = h264.stdProfileIdc == STD_VIDEO_H264_PROFILE_IDC_BASELINE;
    let main_or_high = matches!(
        h264.stdProfileIdc,
        STD_VIDEO_H264_PROFILE_IDC_MAIN | STD_VIDEO_H264_PROFILE_IDC_HIGH
    );
    if !baseline && !main_or_high {
        return Err(VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR);
    }
    match h264.pictureLayout {
        VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR => Ok(Profile { interlaced: false }),
        VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR if !baseline => {
            Ok(Profile { interlaced: true })
        }
        _ => Err(VK_ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR),
    }
}

pub(crate) const BITSTREAM_OFFSET_ALIGN: u64 = 256;
pub(crate) const BITSTREAM_SIZE_ALIGN: u64 = 128;

pub(crate) const MAX_DPB_SLOTS: u32 = 17;
pub(crate) const MAX_ACTIVE_REFERENCES: u32 = 16;

pub(crate) const MIN_EXTENT: VkExtent2D = VkExtent2D {
    width: 64,
    height: 64,
};
pub(crate) const MAX_EXTENT: VkExtent2D = VkExtent2D {
    width: 4096,
    height: 4096,
};
pub(crate) const GRANULARITY: VkExtent2D = VkExtent2D {
    width: 16,
    height: 16,
};

pub(crate) const MAX_LEVEL: i32 = STD_VIDEO_H264_LEVEL_IDC_5_2;

pub(crate) const CAPABILITIES: VkVideoCapabilityFlagsKHR =
    VK_VIDEO_CAPABILITY_SEPARATE_REFERENCE_IMAGES_BIT_KHR;
/// Distinct only: a reference is laid out for the block alone, and the block
/// writes the output and the reference in one pass.
pub(crate) const DECODE_CAPABILITIES: VkVideoDecodeCapabilityFlagsKHR =
    VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_COINCIDE_BIT_KHR
        | VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_DISTINCT_BIT_KHR;

pub(crate) fn std_header() -> VkExtensionProperties {
    let mut name = [0; 256];
    let bytes = VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_EXTENSION_NAME.to_bytes();
    for (to, &from) in name.iter_mut().zip(bytes) {
        *to = from as core::ffi::c_char;
    }
    VkExtensionProperties {
        extensionName: name,
        specVersion: VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_SPEC_VERSION,
    }
}

/// The block reads a linear reference wrong.
pub(crate) fn tilings(usage: VkImageUsageFlags) -> &'static [VkImageTiling] {
    if usage & VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR != 0 {
        &[VK_IMAGE_TILING_OPTIMAL]
    } else {
        &[VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TILING_LINEAR]
    }
}
