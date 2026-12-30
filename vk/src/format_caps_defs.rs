//! What radv says of each Vulkan format on gfx12: format features, colour-buffer encoding and depth format.
//!
//! Generated mechanically from mesa mesa-26.3.1 (fec8830e9c94b1d67f3d8469467d5529fb2978cd)
//! radv's `radv_formats.c` over mesa's `ac_formats.c`, `u_format.yaml` and `vk_format.c`, run by `tools/extract-mesa/formats_probe.c`.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::vk_defs;

/// What radv's own code says of a format on gfx12 (navi 48), as it runs
/// with no separate compute or transfer queue, no host image copy, no
/// acceleration structures, no video and no compression emulation (each
/// of those only adds extension bits).
///
/// The features are `VkFormatFeatureFlags2`, all radv sets: below bit 32
/// they are `VkFormatFeatureFlagBits` and include bits of extensions and
/// of later core versions (minmax filtering, bit 16; storage without
/// format, bits 31 and 32; depth comparison, bit 33; shading-rate
/// attachment, bit 30; indirect image copy, bit 59), so what is
/// advertised is masked by the reader. A depth format radv refuses
/// (`VK_FORMAT_D24_UNORM_S8_UINT`) still has its `depth` format; its
/// features say it is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Caps {
    pub linear: u64,
    pub optimal: u64,
    pub buffer: u64,
    /// How a colour target holds it, when it can be one.
    pub color: Option<Color>,
    /// `DB_Z_INFO.FORMAT` (`ac_translate_dbformat`), when it has depth.
    pub depth: Option<u32>,
    pub stencil: bool,
}

/// A colour target's encoding: `CB_COLOR0_INFO`'s format
/// (`ac_get_cb_format`), number type (`ac_get_cb_number_type`) and swap
/// (`ac_translate_colorswap`), and whether radv lets it blend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Color {
    pub format: u32,
    pub number: u32,
    pub swap: u32,
    pub blend: bool,
}

pub(crate) fn caps(f: vk_defs::VkFormat) -> Option<Caps> {
    Some(match f {
        vk_defs::VK_FORMAT_R8_UNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 1, number: 0, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8_SNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 1, number: 1, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8_UINT => Caps { linear: 0x080000018001cc83, optimal: 0x08000001c001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 1, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8_SINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 1, number: 5, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8_SRGB => Caps { linear: 0x080000000001dd81, optimal: 0x080000000001dd81, buffer: 0x0000000180000010, color: Some(Color { format: 1, number: 6, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8_UNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 3, number: 0, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8_SNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 3, number: 1, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8_UINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 3, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8_SINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 3, number: 5, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8B8A8_UNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 10, number: 0, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8B8A8_SNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 10, number: 1, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8B8A8_UINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 10, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8B8A8_SINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 10, number: 5, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8B8A8_SRGB => Caps { linear: 0x080000000001dd81, optimal: 0x080000000001dd81, buffer: 0x0000000180000010, color: Some(Color { format: 10, number: 6, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_B8G8R8A8_UNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 10, number: 0, swap: 1, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_B8G8R8A8_SRGB => Caps { linear: 0x080000000001dd81, optimal: 0x080000000001dd81, buffer: 0x0000000180000010, color: Some(Color { format: 10, number: 6, swap: 1, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_A8B8G8R8_UNORM_PACK32 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 10, number: 0, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_A8B8G8R8_SNORM_PACK32 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 10, number: 1, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_A8B8G8R8_UINT_PACK32 => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 10, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_A8B8G8R8_SINT_PACK32 => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 10, number: 5, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_A8B8G8R8_SRGB_PACK32 => Caps { linear: 0x080000000001dd81, optimal: 0x080000000001dd81, buffer: 0x0000000180000010, color: Some(Color { format: 10, number: 6, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8_USCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8_SSCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8_USCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8_SSCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8B8A8_USCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R8G8B8A8_SSCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16_USCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16_SSCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16_USCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16_SSCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16B16A16_USCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16B16A16_SSCALED => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_A2R10G10B10_UNORM_PACK32 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 9, number: 0, swap: 1, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_A2R10G10B10_SNORM_PACK32 => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000040, color: Some(Color { format: 9, number: 1, swap: 1, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_A2R10G10B10_USCALED_PACK32 => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_A2R10G10B10_SSCALED_PACK32 => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000040, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_A2B10G10R10_UNORM_PACK32 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 9, number: 0, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_A2B10G10R10_SNORM_PACK32 => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000040, color: Some(Color { format: 9, number: 1, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_A2B10G10R10_USCALED_PACK32 => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000050, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_A2B10G10R10_SSCALED_PACK32 => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000180000040, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_A2B10G10R10_UINT_PACK32 => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 9, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R5G6B5_UNORM_PACK16 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000000000000, color: Some(Color { format: 16, number: 0, swap: 2, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_B5G6R5_UNORM_PACK16 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000000000000, color: Some(Color { format: 16, number: 0, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_A1R5G5B5_UNORM_PACK16 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000000000000, color: Some(Color { format: 17, number: 0, swap: 1, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R4G4B4A4_UNORM_PACK16 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000000000000, color: Some(Color { format: 19, number: 0, swap: 2, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_B4G4R4A4_UNORM_PACK16 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000000000000, color: Some(Color { format: 19, number: 0, swap: 3, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16_UNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 2, number: 0, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16_SNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 2, number: 1, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16_UINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 2, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16_SINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 2, number: 5, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16_SFLOAT => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 2, number: 7, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16_UNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 5, number: 0, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16_SNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 5, number: 1, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16_UINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 5, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16_SINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 5, number: 5, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16_SFLOAT => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 5, number: 7, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16B16A16_UNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 12, number: 0, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16B16A16_SNORM => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 12, number: 1, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16B16A16_UINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 12, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16B16A16_SINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 12, number: 5, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R16G16B16A16_SFLOAT => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 12, number: 7, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32_UINT => Caps { linear: 0x080000018001cc87, optimal: 0x080000018001cc87, buffer: 0x0000000180000078, color: Some(Color { format: 4, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32_SINT => Caps { linear: 0x080000018001cc87, optimal: 0x080000018001cc87, buffer: 0x0000000180000078, color: Some(Color { format: 4, number: 5, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32_SFLOAT => Caps { linear: 0x080000018001dd87, optimal: 0x080000018001dd87, buffer: 0x0000000180000078, color: Some(Color { format: 4, number: 7, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32G32_UINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 11, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32G32_SINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 11, number: 5, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32G32_SFLOAT => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 11, number: 7, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32G32B32_UINT => Caps { linear: 0x080000000000c001, optimal: 0x0800000000000000, buffer: 0x0000000180000058, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32G32B32_SINT => Caps { linear: 0x080000000000c001, optimal: 0x0800000000000000, buffer: 0x0000000180000058, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32G32B32_SFLOAT => Caps { linear: 0x080000000000d001, optimal: 0x0800000000000000, buffer: 0x0000000180000058, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32G32B32A32_UINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 14, number: 4, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32G32B32A32_SINT => Caps { linear: 0x080000018001cc83, optimal: 0x080000018001cc83, buffer: 0x0000000180000058, color: Some(Color { format: 14, number: 5, swap: 0, blend: false }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_R32G32B32A32_SFLOAT => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 14, number: 7, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_B10G11R11_UFLOAT_PACK32 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000180000058, color: Some(Color { format: 6, number: 7, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_E5B9G9R9_UFLOAT_PACK32 => Caps { linear: 0x080000018001dd83, optimal: 0x080000018001dd83, buffer: 0x0000000000000000, color: Some(Color { format: 24, number: 7, swap: 0, blend: true }), depth: None, stencil: false },
        vk_defs::VK_FORMAT_D16_UNORM => Caps { linear: 0x0800000000000000, optimal: 0x080000020001de01, buffer: 0x0000000000000000, color: None, depth: Some(1), stencil: false },
        vk_defs::VK_FORMAT_D32_SFLOAT => Caps { linear: 0x0800000000000000, optimal: 0x080000020001de01, buffer: 0x0000000000000000, color: None, depth: Some(3), stencil: false },
        vk_defs::VK_FORMAT_S8_UINT => Caps { linear: 0x0800000000000000, optimal: 0x080000000001ce01, buffer: 0x0000000000000000, color: None, depth: None, stencil: true },
        vk_defs::VK_FORMAT_D24_UNORM_S8_UINT => Caps { linear: 0x0800000000000000, optimal: 0x0800000000000000, buffer: 0x0000000000000000, color: None, depth: Some(2), stencil: true },
        vk_defs::VK_FORMAT_D32_SFLOAT_S8_UINT => Caps { linear: 0x0800000000000000, optimal: 0x080000020001d601, buffer: 0x0000000000000000, color: None, depth: Some(3), stencil: true },
        vk_defs::VK_FORMAT_BC1_RGB_UNORM_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC1_RGB_SRGB_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC1_RGBA_UNORM_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC1_RGBA_SRGB_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC2_UNORM_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC2_SRGB_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC3_UNORM_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC3_SRGB_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC4_UNORM_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC4_SNORM_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC5_UNORM_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC5_SNORM_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC6H_UFLOAT_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC6H_SFLOAT_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC7_UNORM_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        vk_defs::VK_FORMAT_BC7_SRGB_BLOCK => Caps { linear: 0x0800000000000000, optimal: 0x080000000001d401, buffer: 0x0000000000000000, color: None, depth: None, stencil: false },
        _ => return None,
    })
}
