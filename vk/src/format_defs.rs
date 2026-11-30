//! Vulkan formats as mesa describes them for gfx11 and later: image format, block and swizzle.
//!
//! Generated mechanically from mesa mesa-26.3.1 (fec8830e9c94b1d67f3d8469467d5529fb2978cd)
//! mesa's `vk_format.c`, `u_format.yaml` and `gfx10_format_table.py`, run as mesa runs it.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::vk_defs;

/// A format as mesa describes it: the image format the texture unit
/// reads it as, whether that holds only for buffers, the bytes and
/// texels of one block, and where each of x, y, z and w comes from
/// (0 to 3: a stored channel; 4: zero; 5: one; 6: none), and the
/// stored channels from the texel's lowest bit up, each a number and
/// its bits (a channel of 0 bits is not stored).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Format {
    pub img: u32,
    pub buffers_only: bool,
    pub bytes: u32,
    pub block: (u32, u32),
    pub swizzle: [u8; 4],
    pub srgb: bool,
    pub depth_stencil: bool,
    pub channels: [(Number, u8); 4],
}

/// How a stored channel holds its number: mesa's type, and whether it
/// is normalized or pure (an integer read as one); padding holds none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Number {
    Unorm,
    Snorm,
    Uint,
    Sint,
    Float,
    Padding,
}

pub(crate) fn format(f: vk_defs::VkFormat) -> Option<Format> {
    Some(match f {
        vk_defs::VK_FORMAT_R8_UNORM => Format { img: 1, buffers_only: false, bytes: 1, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 8), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R8_SNORM => Format { img: 2, buffers_only: false, bytes: 1, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Snorm, 8), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R8_UINT => Format { img: 5, buffers_only: false, bytes: 1, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Uint, 8), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R8_SINT => Format { img: 6, buffers_only: false, bytes: 1, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Sint, 8), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R8_SRGB => Format { img: 64, buffers_only: false, bytes: 1, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: true, depth_stencil: false, channels: [(Number::Unorm, 8), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R8G8_UNORM => Format { img: 14, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 8), (Number::Unorm, 8), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R8G8_SNORM => Format { img: 15, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Snorm, 8), (Number::Snorm, 8), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R8G8_UINT => Format { img: 18, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Uint, 8), (Number::Uint, 8), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R8G8_SINT => Format { img: 19, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Sint, 8), (Number::Sint, 8), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R8G8B8A8_UNORM => Format { img: 42, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8)] },
        vk_defs::VK_FORMAT_R8G8B8A8_SNORM => Format { img: 43, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Snorm, 8), (Number::Snorm, 8), (Number::Snorm, 8), (Number::Snorm, 8)] },
        vk_defs::VK_FORMAT_R8G8B8A8_UINT => Format { img: 46, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Uint, 8), (Number::Uint, 8), (Number::Uint, 8), (Number::Uint, 8)] },
        vk_defs::VK_FORMAT_R8G8B8A8_SINT => Format { img: 47, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Sint, 8), (Number::Sint, 8), (Number::Sint, 8), (Number::Sint, 8)] },
        vk_defs::VK_FORMAT_R8G8B8A8_SRGB => Format { img: 66, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: true, depth_stencil: false, channels: [(Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8)] },
        vk_defs::VK_FORMAT_B8G8R8A8_UNORM => Format { img: 42, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [2, 1, 0, 3], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8)] },
        vk_defs::VK_FORMAT_B8G8R8A8_SRGB => Format { img: 66, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [2, 1, 0, 3], srgb: true, depth_stencil: false, channels: [(Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8)] },
        vk_defs::VK_FORMAT_A8B8G8R8_UNORM_PACK32 => Format { img: 42, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8)] },
        vk_defs::VK_FORMAT_A8B8G8R8_SNORM_PACK32 => Format { img: 43, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Snorm, 8), (Number::Snorm, 8), (Number::Snorm, 8), (Number::Snorm, 8)] },
        vk_defs::VK_FORMAT_A8B8G8R8_UINT_PACK32 => Format { img: 46, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Uint, 8), (Number::Uint, 8), (Number::Uint, 8), (Number::Uint, 8)] },
        vk_defs::VK_FORMAT_A8B8G8R8_SINT_PACK32 => Format { img: 47, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Sint, 8), (Number::Sint, 8), (Number::Sint, 8), (Number::Sint, 8)] },
        vk_defs::VK_FORMAT_A8B8G8R8_SRGB_PACK32 => Format { img: 66, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: true, depth_stencil: false, channels: [(Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8), (Number::Unorm, 8)] },
        vk_defs::VK_FORMAT_A2R10G10B10_UNORM_PACK32 => Format { img: 36, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [2, 1, 0, 3], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 10), (Number::Unorm, 10), (Number::Unorm, 10), (Number::Unorm, 2)] },
        vk_defs::VK_FORMAT_A2B10G10R10_UNORM_PACK32 => Format { img: 36, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 10), (Number::Unorm, 10), (Number::Unorm, 10), (Number::Unorm, 2)] },
        vk_defs::VK_FORMAT_A2B10G10R10_UINT_PACK32 => Format { img: 40, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Uint, 10), (Number::Uint, 10), (Number::Uint, 10), (Number::Uint, 2)] },
        vk_defs::VK_FORMAT_R5G6B5_UNORM_PACK16 => Format { img: 68, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [2, 1, 0, 5], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 5), (Number::Unorm, 6), (Number::Unorm, 5), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_B5G6R5_UNORM_PACK16 => Format { img: 68, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 1, 2, 5], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 5), (Number::Unorm, 6), (Number::Unorm, 5), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_A1R5G5B5_UNORM_PACK16 => Format { img: 69, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [2, 1, 0, 3], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 5), (Number::Unorm, 5), (Number::Unorm, 5), (Number::Unorm, 1)] },
        vk_defs::VK_FORMAT_R4G4B4A4_UNORM_PACK16 => Format { img: 71, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [3, 2, 1, 0], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 4), (Number::Unorm, 4), (Number::Unorm, 4), (Number::Unorm, 4)] },
        vk_defs::VK_FORMAT_B4G4R4A4_UNORM_PACK16 => Format { img: 71, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [1, 2, 3, 0], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 4), (Number::Unorm, 4), (Number::Unorm, 4), (Number::Unorm, 4)] },
        vk_defs::VK_FORMAT_R16_UNORM => Format { img: 7, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 16), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R16_SNORM => Format { img: 8, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Snorm, 16), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R16_UINT => Format { img: 11, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Uint, 16), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R16_SINT => Format { img: 12, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Sint, 16), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R16_SFLOAT => Format { img: 13, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Float, 16), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R16G16_UNORM => Format { img: 23, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 16), (Number::Unorm, 16), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R16G16_SNORM => Format { img: 24, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Snorm, 16), (Number::Snorm, 16), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R16G16_UINT => Format { img: 27, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Uint, 16), (Number::Uint, 16), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R16G16_SINT => Format { img: 28, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Sint, 16), (Number::Sint, 16), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R16G16_SFLOAT => Format { img: 29, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Float, 16), (Number::Float, 16), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R16G16B16A16_UNORM => Format { img: 51, buffers_only: false, bytes: 8, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Unorm, 16), (Number::Unorm, 16), (Number::Unorm, 16), (Number::Unorm, 16)] },
        vk_defs::VK_FORMAT_R16G16B16A16_SNORM => Format { img: 52, buffers_only: false, bytes: 8, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Snorm, 16), (Number::Snorm, 16), (Number::Snorm, 16), (Number::Snorm, 16)] },
        vk_defs::VK_FORMAT_R16G16B16A16_UINT => Format { img: 55, buffers_only: false, bytes: 8, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Uint, 16), (Number::Uint, 16), (Number::Uint, 16), (Number::Uint, 16)] },
        vk_defs::VK_FORMAT_R16G16B16A16_SINT => Format { img: 56, buffers_only: false, bytes: 8, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Sint, 16), (Number::Sint, 16), (Number::Sint, 16), (Number::Sint, 16)] },
        vk_defs::VK_FORMAT_R16G16B16A16_SFLOAT => Format { img: 57, buffers_only: false, bytes: 8, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Float, 16), (Number::Float, 16), (Number::Float, 16), (Number::Float, 16)] },
        vk_defs::VK_FORMAT_R32_UINT => Format { img: 20, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Uint, 32), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R32_SINT => Format { img: 21, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Sint, 32), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R32_SFLOAT => Format { img: 22, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Float, 32), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R32G32_UINT => Format { img: 48, buffers_only: false, bytes: 8, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Uint, 32), (Number::Uint, 32), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R32G32_SINT => Format { img: 49, buffers_only: false, bytes: 8, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Sint, 32), (Number::Sint, 32), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R32G32_SFLOAT => Format { img: 50, buffers_only: false, bytes: 8, block: (1, 1), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Float, 32), (Number::Float, 32), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R32G32B32_UINT => Format { img: 58, buffers_only: true, bytes: 12, block: (1, 1), swizzle: [0, 1, 2, 5], srgb: false, depth_stencil: false, channels: [(Number::Uint, 32), (Number::Uint, 32), (Number::Uint, 32), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R32G32B32_SINT => Format { img: 59, buffers_only: true, bytes: 12, block: (1, 1), swizzle: [0, 1, 2, 5], srgb: false, depth_stencil: false, channels: [(Number::Sint, 32), (Number::Sint, 32), (Number::Sint, 32), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R32G32B32_SFLOAT => Format { img: 60, buffers_only: true, bytes: 12, block: (1, 1), swizzle: [0, 1, 2, 5], srgb: false, depth_stencil: false, channels: [(Number::Float, 32), (Number::Float, 32), (Number::Float, 32), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_R32G32B32A32_UINT => Format { img: 61, buffers_only: false, bytes: 16, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Uint, 32), (Number::Uint, 32), (Number::Uint, 32), (Number::Uint, 32)] },
        vk_defs::VK_FORMAT_R32G32B32A32_SINT => Format { img: 62, buffers_only: false, bytes: 16, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Sint, 32), (Number::Sint, 32), (Number::Sint, 32), (Number::Sint, 32)] },
        vk_defs::VK_FORMAT_R32G32B32A32_SFLOAT => Format { img: 63, buffers_only: false, bytes: 16, block: (1, 1), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Float, 32), (Number::Float, 32), (Number::Float, 32), (Number::Float, 32)] },
        vk_defs::VK_FORMAT_B10G11R11_UFLOAT_PACK32 => Format { img: 30, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 5], srgb: false, depth_stencil: false, channels: [(Number::Float, 11), (Number::Float, 11), (Number::Float, 10), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_E5B9G9R9_UFLOAT_PACK32 => Format { img: 67, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 2, 5], srgb: false, depth_stencil: false, channels: [(Number::Float, 9), (Number::Float, 9), (Number::Float, 9), (Number::Padding, 5)] },
        vk_defs::VK_FORMAT_D16_UNORM => Format { img: 7, buffers_only: false, bytes: 2, block: (1, 1), swizzle: [0, 6, 6, 6], srgb: false, depth_stencil: true, channels: [(Number::Unorm, 16), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_D32_SFLOAT => Format { img: 22, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 6, 6, 6], srgb: false, depth_stencil: true, channels: [(Number::Float, 32), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_S8_UINT => Format { img: 5, buffers_only: false, bytes: 1, block: (1, 1), swizzle: [6, 0, 6, 6], srgb: false, depth_stencil: true, channels: [(Number::Uint, 8), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_D24_UNORM_S8_UINT => Format { img: 76, buffers_only: false, bytes: 4, block: (1, 1), swizzle: [0, 1, 6, 6], srgb: false, depth_stencil: true, channels: [(Number::Unorm, 24), (Number::Uint, 8), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_D32_SFLOAT_S8_UINT => Format { img: 81, buffers_only: false, bytes: 8, block: (1, 1), swizzle: [0, 1, 6, 6], srgb: false, depth_stencil: true, channels: [(Number::Float, 32), (Number::Uint, 8), (Number::Padding, 24), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC1_RGB_UNORM_BLOCK => Format { img: 109, buffers_only: false, bytes: 8, block: (4, 4), swizzle: [0, 1, 2, 5], srgb: false, depth_stencil: false, channels: [(Number::Padding, 64), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC1_RGB_SRGB_BLOCK => Format { img: 110, buffers_only: false, bytes: 8, block: (4, 4), swizzle: [0, 1, 2, 5], srgb: true, depth_stencil: false, channels: [(Number::Padding, 64), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC1_RGBA_UNORM_BLOCK => Format { img: 109, buffers_only: false, bytes: 8, block: (4, 4), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Padding, 64), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC1_RGBA_SRGB_BLOCK => Format { img: 110, buffers_only: false, bytes: 8, block: (4, 4), swizzle: [0, 1, 2, 3], srgb: true, depth_stencil: false, channels: [(Number::Padding, 64), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC2_UNORM_BLOCK => Format { img: 111, buffers_only: false, bytes: 16, block: (4, 4), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Padding, 128), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC2_SRGB_BLOCK => Format { img: 112, buffers_only: false, bytes: 16, block: (4, 4), swizzle: [0, 1, 2, 3], srgb: true, depth_stencil: false, channels: [(Number::Padding, 128), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC3_UNORM_BLOCK => Format { img: 113, buffers_only: false, bytes: 16, block: (4, 4), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Padding, 128), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC3_SRGB_BLOCK => Format { img: 114, buffers_only: false, bytes: 16, block: (4, 4), swizzle: [0, 1, 2, 3], srgb: true, depth_stencil: false, channels: [(Number::Padding, 128), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC4_UNORM_BLOCK => Format { img: 115, buffers_only: false, bytes: 8, block: (4, 4), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Padding, 64), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC4_SNORM_BLOCK => Format { img: 116, buffers_only: false, bytes: 8, block: (4, 4), swizzle: [0, 4, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Padding, 64), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC5_UNORM_BLOCK => Format { img: 117, buffers_only: false, bytes: 16, block: (4, 4), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Padding, 128), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC5_SNORM_BLOCK => Format { img: 118, buffers_only: false, bytes: 16, block: (4, 4), swizzle: [0, 1, 4, 5], srgb: false, depth_stencil: false, channels: [(Number::Padding, 128), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC6H_UFLOAT_BLOCK => Format { img: 119, buffers_only: false, bytes: 16, block: (4, 4), swizzle: [0, 1, 2, 5], srgb: false, depth_stencil: false, channels: [(Number::Padding, 128), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC6H_SFLOAT_BLOCK => Format { img: 120, buffers_only: false, bytes: 16, block: (4, 4), swizzle: [0, 1, 2, 5], srgb: false, depth_stencil: false, channels: [(Number::Padding, 128), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC7_UNORM_BLOCK => Format { img: 121, buffers_only: false, bytes: 16, block: (4, 4), swizzle: [0, 1, 2, 3], srgb: false, depth_stencil: false, channels: [(Number::Padding, 128), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        vk_defs::VK_FORMAT_BC7_SRGB_BLOCK => Format { img: 122, buffers_only: false, bytes: 16, block: (4, 4), swizzle: [0, 1, 2, 3], srgb: true, depth_stencil: false, channels: [(Number::Padding, 128), (Number::Padding, 0), (Number::Padding, 0), (Number::Padding, 0)] },
        _ => return None,
    })
}
