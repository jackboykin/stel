//! GFX12 image view and sampler descriptors by radv's rules
//! (`radv_image_view.c`, `radv_sampler.c`); the encodings are the core's.

use stel_core::gc::v12_0_regs as r;
use stel_core::gc::v12_0_rsrc::{self as rsrc, SQ_IMG_RSRC_DWORDS, SWIZZLE_0, SWIZZLE_1, Swizzle};
use stel_core::gc::v12_0_surface::{Dim, Tiling};

use crate::format::{Format, format};
use crate::physical::{color_encoding, listed_planes};
use crate::resource::Image;
use crate::view::ImageView;
use crate::vk_defs::{
    VK_BORDER_COLOR_FLOAT_CUSTOM_EXT, VK_BORDER_COLOR_FLOAT_OPAQUE_BLACK,
    VK_BORDER_COLOR_FLOAT_OPAQUE_WHITE, VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK,
    VK_BORDER_COLOR_INT_CUSTOM_EXT, VK_BORDER_COLOR_INT_OPAQUE_BLACK,
    VK_BORDER_COLOR_INT_OPAQUE_WHITE, VK_COMPARE_OP_ALWAYS, VK_COMPARE_OP_EQUAL,
    VK_COMPARE_OP_GREATER, VK_COMPARE_OP_GREATER_OR_EQUAL, VK_COMPARE_OP_LESS,
    VK_COMPARE_OP_LESS_OR_EQUAL, VK_COMPARE_OP_NOT_EQUAL, VK_COMPONENT_SWIZZLE_A,
    VK_COMPONENT_SWIZZLE_B, VK_COMPONENT_SWIZZLE_G, VK_COMPONENT_SWIZZLE_ONE,
    VK_COMPONENT_SWIZZLE_R, VK_COMPONENT_SWIZZLE_ZERO, VK_FILTER_LINEAR, VK_FILTER_NEAREST,
    VK_IMAGE_VIEW_TYPE_2D_ARRAY, VK_IMAGE_VIEW_TYPE_3D, VK_IMAGE_VIEW_TYPE_CUBE,
    VK_IMAGE_VIEW_TYPE_CUBE_ARRAY, VK_REMAINING_MIP_LEVELS,
    VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER, VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
    VK_SAMPLER_ADDRESS_MODE_MIRROR_CLAMP_TO_EDGE, VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT,
    VK_SAMPLER_MIPMAP_MODE_LINEAR, VK_SAMPLER_REDUCTION_MODE_MAX, VK_SAMPLER_REDUCTION_MODE_MIN,
    VkBorderColor, VkComponentMapping, VkComponentSwizzle, VkImageViewCreateInfo, VkImageViewType,
    VkSamplerCreateInfo, VkSamplerReductionMode,
};

/// A view's component mapping applied to its format's own swizzle
/// (`radv_compose_swizzle`); depth and stencil read their one channel as x,
/// with zero and one after it.
fn compose(f: &Format, m: &VkComponentMapping) -> [Swizzle; 4] {
    let own = if f.depth_stencil {
        [0, SWIZZLE_0, SWIZZLE_0, SWIZZLE_1]
    } else {
        f.swizzle
    };
    let pick = |c: VkComponentSwizzle, i: usize| -> Swizzle {
        match c {
            VK_COMPONENT_SWIZZLE_ZERO => SWIZZLE_0,
            VK_COMPONENT_SWIZZLE_ONE => SWIZZLE_1,
            VK_COMPONENT_SWIZZLE_R => own[0],
            VK_COMPONENT_SWIZZLE_G => own[1],
            VK_COMPONENT_SWIZZLE_B => own[2],
            VK_COMPONENT_SWIZZLE_A => own[3],
            _ => own[i],
        }
    };
    [pick(m.r, 0), pick(m.g, 1), pick(m.b, 2), pick(m.a, 3)]
}

/// The image type a view reads as (`radv_tex_dim`): cubes, unless stored
/// to; 1d and 2d arrays whenever the image has more than one layer; a 3d
/// image as 3d. A 1d image is a 2d array when viewed as one, which only
/// the driver's own views do: it is laid out as a 2d image a row high.
fn dim(image: Dim, view: VkImageViewType, layers: u32, samples: u32, storage: bool) -> u32 {
    if samples > 1 {
        return if layers > 1 {
            r::SQ_RSRC_IMG_2D_MSAA_ARRAY
        } else {
            r::SQ_RSRC_IMG_2D_MSAA
        };
    }
    match (image, view) {
        (_, VK_IMAGE_VIEW_TYPE_CUBE | VK_IMAGE_VIEW_TYPE_CUBE_ARRAY) if storage => {
            r::SQ_RSRC_IMG_2D_ARRAY
        }
        (_, VK_IMAGE_VIEW_TYPE_CUBE | VK_IMAGE_VIEW_TYPE_CUBE_ARRAY) => r::SQ_RSRC_IMG_CUBE,
        (Dim::D1, VK_IMAGE_VIEW_TYPE_2D_ARRAY) => r::SQ_RSRC_IMG_2D_ARRAY,
        (Dim::D1, _) if layers > 1 => r::SQ_RSRC_IMG_1D_ARRAY,
        (Dim::D1, _) => r::SQ_RSRC_IMG_1D,
        (Dim::D3, _) => r::SQ_RSRC_IMG_3D,
        _ if layers > 1 => r::SQ_RSRC_IMG_2D_ARRAY,
        _ => r::SQ_RSRC_IMG_2D,
    }
}

pub(crate) fn image_view(
    img: &Image,
    info: &VkImageViewCreateInfo,
) -> Result<ImageView, &'static str> {
    let range = &info.subresourceRange;
    // A view of a whole multi-planar image names its picture for the video
    // block. Nothing samples it, which would need a sampler conversion.
    if listed_planes(info.format).is_some() {
        return Ok(ImageView {
            image: info.image,
            vk_format: info.format,
            base_level: range.baseMipLevel,
            base_layer: range.baseArrayLayer,
            last_layer: range.baseArrayLayer,
            color: None,
            sampled: [0; SQ_IMG_RSRC_DWORDS],
            storage: [0; SQ_IMG_RSRC_DWORDS],
        });
    }
    // A view reads the one plane its aspect names. One in a depth or
    // stencil format reads it in that plane's own; the driver's copies view
    // a plane in a colour format of its texel size (radv's
    // `radv_image_view_init`).
    let f = format(info.format).ok_or("view format not supported")?;
    let f = match f.depth_stencil {
        true => img.plane(range.aspectMask).format,
        false => f,
    };
    let p = img.plane(range.aspectMask);
    let (start, plane) = (p.at, &p.layout);
    let s = plane.surface;
    let (levels, layers) = (s.levels, s.layers);
    let count = |n: u32, of: u32, from: u32| {
        if n == VK_REMAINING_MIP_LEVELS {
            of - from
        } else {
            n
        }
    };
    let level_count = count(range.levelCount, levels, range.baseMipLevel);
    let layer_count = count(range.layerCount, layers, range.baseArrayLayer);
    let linear_pitch = plane.custom_pitch();
    // A compressed image viewed in an uncompressed format is seen as its
    // blocks (`VK_IMAGE_CREATE_BLOCK_TEXEL_VIEW_COMPATIBLE_BIT`, and the
    // driver's copies).
    let blocks = f.block != p.format.block;
    let (width, height) = match blocks {
        true => (s.width, s.height),
        false => (p.width, p.height),
    };
    // A 3d view reads every slice (radv: the image's depth, or for storage
    // the level's, addressed as layers).
    let slices = |storage: bool| {
        let depth = s.layers;
        let d = if storage {
            (depth >> range.baseMipLevel).max(1)
        } else {
            depth
        };
        (0, d - 1)
    };
    let desc = |storage| {
        let (base_layer, last_layer) = if s.dim == Dim::D3 {
            slices(storage)
        } else {
            (range.baseArrayLayer, range.baseArrayLayer + layer_count - 1)
        };
        rsrc::image(&rsrc::ImageView {
            va: img.va + start,
            tiling: s.tiling,
            format: f.img,
            swizzle: compose(&f, &info.components),
            border_swizzle: rsrc::border_swizzle(f.swizzle),
            dim: dim(s.dim, info.viewType, layers, s.samples, storage),
            width,
            height,
            samples: s.samples,
            levels,
            base_level: range.baseMipLevel,
            last_level: range.baseMipLevel + level_count - 1,
            base_layer,
            last_layer,
            uav3d: storage && s.dim == Dim::D3,
            no_edge_clamp: blocks && levels > 1,
            pitch: linear_pitch,
        })
    };
    if s.tiling == Tiling::Linear && f.bytes != p.format.bytes {
        return Err("a linear image viewed with another texel size");
    }
    // As a target a volume's layers are the level's slices: all of them, or
    // those a view of it as layers names.
    let (base_layer, last_layer) = match (s.dim, info.viewType) {
        (Dim::D3, VK_IMAGE_VIEW_TYPE_3D) => slices(true),
        (Dim::D3, _) => {
            let base = range.baseArrayLayer;
            (
                base,
                base + count(range.layerCount, slices(true).1 + 1, base) - 1,
            )
        }
        _ => (range.baseArrayLayer, range.baseArrayLayer + layer_count - 1),
    };
    Ok(ImageView {
        image: info.image,
        vk_format: info.format,
        base_level: range.baseMipLevel,
        base_layer,
        last_layer,
        color: color_encoding(info.format),
        sampled: desc(false),
        storage: desc(true),
    })
}

/// A level of detail as fixed point in 256ths, truncated toward zero
/// (`util_signed_fixed`); the core clamps it to what the field holds.
fn lod_fixed(lod: f32) -> i32 {
    (lod * 256.0) as i32
}

/// A sampler's fields by radv's rules (`radv_make_sampler_descriptor`).
/// `conformant` is the card's own coordinate truncation, under which every
/// sampler may truncate; otherwise only nearest-only samplers do.
pub(crate) fn sampler(
    s: &VkSamplerCreateInfo,
    reduction: VkSamplerReductionMode,
    conformant: bool,
    slot: Option<u16>,
) -> rsrc::Sampler {
    let wrap = |m| match m {
        VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT => r::SQ_TEX_MIRROR,
        VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE => r::SQ_TEX_CLAMP_LAST_TEXEL,
        VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER => r::SQ_TEX_CLAMP_BORDER,
        VK_SAMPLER_ADDRESS_MODE_MIRROR_CLAMP_TO_EDGE => r::SQ_TEX_MIRROR_ONCE_LAST_TEXEL,
        _ => r::SQ_TEX_WRAP,
    };
    let aniso = if s.anisotropyEnable != 0 && s.maxAnisotropy > 1.0 {
        s.maxAnisotropy as u32
    } else {
        0
    };
    let filter = |f| match (f == VK_FILTER_LINEAR, aniso > 1) {
        (false, false) => r::SQ_TEX_XY_FILTER_POINT,
        (false, true) => r::SQ_TEX_XY_FILTER_ANISO_POINT,
        (true, false) => r::SQ_TEX_XY_FILTER_BILINEAR,
        (true, true) => r::SQ_TEX_XY_FILTER_ANISO_BILINEAR,
    };
    let compare = match s.compareOp {
        _ if s.compareEnable == 0 => r::SQ_TEX_DEPTH_COMPARE_NEVER,
        VK_COMPARE_OP_LESS => r::SQ_TEX_DEPTH_COMPARE_LESS,
        VK_COMPARE_OP_EQUAL => r::SQ_TEX_DEPTH_COMPARE_EQUAL,
        VK_COMPARE_OP_LESS_OR_EQUAL => r::SQ_TEX_DEPTH_COMPARE_LESSEQUAL,
        VK_COMPARE_OP_GREATER => r::SQ_TEX_DEPTH_COMPARE_GREATER,
        VK_COMPARE_OP_NOT_EQUAL => r::SQ_TEX_DEPTH_COMPARE_NOTEQUAL,
        VK_COMPARE_OP_GREATER_OR_EQUAL => r::SQ_TEX_DEPTH_COMPARE_GREATEREQUAL,
        VK_COMPARE_OP_ALWAYS => r::SQ_TEX_DEPTH_COMPARE_ALWAYS,
        _ => r::SQ_TEX_DEPTH_COMPARE_NEVER,
    };
    let modes = [s.addressModeU, s.addressModeV, s.addressModeW];
    let border_color_type = match border_of(s) {
        VK_BORDER_COLOR_FLOAT_OPAQUE_BLACK | VK_BORDER_COLOR_INT_OPAQUE_BLACK => {
            r::SQ_TEX_BORDER_COLOR_OPAQUE_BLACK
        }
        VK_BORDER_COLOR_FLOAT_OPAQUE_WHITE | VK_BORDER_COLOR_INT_OPAQUE_WHITE => {
            r::SQ_TEX_BORDER_COLOR_OPAQUE_WHITE
        }
        VK_BORDER_COLOR_FLOAT_CUSTOM_EXT | VK_BORDER_COLOR_INT_CUSTOM_EXT => {
            r::SQ_TEX_BORDER_COLOR_REGISTER
        }
        _ => r::SQ_TEX_BORDER_COLOR_TRANS_BLACK,
    };
    let nearest = s.minFilter == VK_FILTER_NEAREST && s.magFilter == VK_FILTER_NEAREST;
    rsrc::Sampler {
        clamp: modes.map(wrap),
        max_aniso_ratio: aniso.checked_ilog2().unwrap_or(0).min(4),
        depth_compare: compare,
        unnormalized: s.unnormalizedCoordinates != 0,
        cube_wrap: true,
        trunc_coord: nearest || conformant,
        filter_mode: match reduction {
            VK_SAMPLER_REDUCTION_MODE_MIN => r::SQ_IMG_FILTER_MODE_MIN,
            VK_SAMPLER_REDUCTION_MODE_MAX => r::SQ_IMG_FILTER_MODE_MAX,
            _ => r::SQ_IMG_FILTER_MODE_BLEND,
        },
        mag_filter: filter(s.magFilter),
        min_filter: filter(s.minFilter),
        mip_filter: if s.mipmapMode == VK_SAMPLER_MIPMAP_MODE_LINEAR {
            r::SQ_TEX_MIP_FILTER_LINEAR
        } else {
            r::SQ_TEX_MIP_FILTER_POINT
        },
        min_lod: lod_fixed(s.minLod),
        max_lod: lod_fixed(s.maxLod),
        lod_bias: lod_fixed(s.mipLodBias),
        border_color_type,
        border_color_ptr: slot.map_or(0, u32::from),
    }
}

/// The border colour a sampler reads: only one that clamps some coordinate
/// to its border reads any.
pub(crate) fn border_of(s: &VkSamplerCreateInfo) -> VkBorderColor {
    let modes = [s.addressModeU, s.addressModeV, s.addressModeW];
    if modes.contains(&VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER) {
        s.borderColor
    } else {
        VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::{
        VK_COMPONENT_SWIZZLE_IDENTITY, VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_BC1_RGBA_UNORM_BLOCK,
        VK_FORMAT_D32_SFLOAT, VK_FORMAT_R8G8B8A8_SRGB, VK_FORMAT_R8G8B8A8_UNORM,
        VK_FORMAT_R32G32_UINT, VK_IMAGE_VIEW_TYPE_1D_ARRAY, VK_IMAGE_VIEW_TYPE_2D,
        VK_IMAGE_VIEW_TYPE_3D, VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE, VkExtent3D,
        VkImageCreateInfo, zeroed,
    };

    /// A view's mapping picks from the format's swizzle: bgra8 stores r, g,
    /// b, a as channels z, y, x, w, so a view reading (b, one, r, zero)
    /// reads x, one, z, zero; depth reads its channel as x, then 0, 0, 1.
    #[test]
    fn view_swizzles_compose_with_the_format() {
        let bgra = format(VK_FORMAT_B8G8R8A8_UNORM).unwrap();
        let m = VkComponentMapping {
            r: VK_COMPONENT_SWIZZLE_B,
            g: VK_COMPONENT_SWIZZLE_ONE,
            b: VK_COMPONENT_SWIZZLE_R,
            a: VK_COMPONENT_SWIZZLE_ZERO,
        };
        assert_eq!(compose(&bgra, &m), [0, SWIZZLE_1, 2, SWIZZLE_0]);
        let d32 = format(VK_FORMAT_D32_SFLOAT).unwrap();
        let id = VkComponentMapping {
            r: VK_COMPONENT_SWIZZLE_IDENTITY,
            g: VK_COMPONENT_SWIZZLE_IDENTITY,
            b: VK_COMPONENT_SWIZZLE_IDENTITY,
            a: VK_COMPONENT_SWIZZLE_IDENTITY,
        };
        assert_eq!(compose(&d32, &id), [0, SWIZZLE_0, SWIZZLE_0, SWIZZLE_1]);
    }

    /// radv's sampler rules: 16x anisotropy is ratio 4 with anisotropic
    /// filters; a border colour counts only when a coordinate clamps to the
    /// border; only nearest-only samplers truncate on a card that does not
    /// truncate conformantly; a disabled compare is never.
    #[test]
    fn samplers_follow_radvs_rules() {
        let mut s: VkSamplerCreateInfo = zeroed();
        s.magFilter = VK_FILTER_LINEAR;
        s.minFilter = VK_FILTER_NEAREST;
        s.anisotropyEnable = 1;
        s.maxAnisotropy = 16.0;
        s.compareOp = VK_COMPARE_OP_LESS;
        s.borderColor = VK_BORDER_COLOR_INT_OPAQUE_WHITE;
        s.addressModeW = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
        let avg = VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE;
        let a = sampler(&s, avg, false, None);
        assert_eq!(a.max_aniso_ratio, 4);
        assert_eq!(a.mag_filter, r::SQ_TEX_XY_FILTER_ANISO_BILINEAR);
        assert_eq!(a.min_filter, r::SQ_TEX_XY_FILTER_ANISO_POINT);
        assert_eq!(a.border_color_type, r::SQ_TEX_BORDER_COLOR_TRANS_BLACK);
        assert_eq!(a.depth_compare, r::SQ_TEX_DEPTH_COMPARE_NEVER);
        assert_eq!(a.clamp[2], r::SQ_TEX_CLAMP_LAST_TEXEL);
        assert!(!a.trunc_coord && sampler(&s, avg, true, None).trunc_coord);
        s.addressModeU = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER;
        s.magFilter = VK_FILTER_NEAREST;
        s.anisotropyEnable = 0;
        let b = sampler(&s, VK_SAMPLER_REDUCTION_MODE_MAX, false, None);
        assert_eq!(b.border_color_type, r::SQ_TEX_BORDER_COLOR_OPAQUE_WHITE);
        assert_eq!(b.mag_filter, r::SQ_TEX_XY_FILTER_POINT);
        assert_eq!(b.filter_mode, r::SQ_IMG_FILTER_MODE_MAX);
        assert!(b.trunc_coord);
    }

    /// A 3d view reads as radv sets it up on gfx12 (`radv_tex_dim`,
    /// `radv_make_texture_descriptor`): type 3d (10) whatever its layers; a
    /// sampled view's last slice is the image's (29 of 30) from slice 0; a
    /// storage view from level 1 has that level's 15 slices (last 14) as
    /// layers (UAV3D, bit 4 of word 5). A 1d image with layers is a 1d
    /// array (12).
    #[test]
    fn views_of_3d_and_1d_images_follow_radvs_rules() {
        use stel_core::gc::v12_0_surface::{Surface, layout};
        let image = |dim, tiling, height, layers| {
            let l = layout(Surface {
                tiling,
                dim,
                bpe: 4,
                samples: 1,
                width: 64,
                height,
                layers,
                levels: 3,
            });
            Image {
                va: 0x12_3456_0000,
                ..Image::of_layout(VK_FORMAT_R8G8B8A8_UNORM, (64, height), l.unwrap())
            }
        };
        let mut info: VkImageViewCreateInfo = zeroed();
        info.viewType = VK_IMAGE_VIEW_TYPE_3D;
        info.format = VK_FORMAT_R8G8B8A8_UNORM;
        info.subresourceRange.baseMipLevel = 1;
        info.subresourceRange.levelCount = 1;
        info.subresourceRange.layerCount = 1;
        let v = image_view(&image(Dim::D3, Tiling::Swizzle64K2d, 64, 30), &info).unwrap();
        let (s, st) = (v.sampled, v.storage);
        assert_eq!(
            (s[3] >> 28 & 0xf, s[4] & 0x3fff, s[4] >> 16, s[5] >> 4 & 1),
            (10, 29, 0, 0)
        );
        assert_eq!(
            (st[3] >> 28 & 0xf, st[4] & 0x3fff, st[5] >> 4 & 1),
            (10, 14, 1)
        );
        info.viewType = VK_IMAGE_VIEW_TYPE_1D_ARRAY;
        info.subresourceRange.layerCount = 2;
        let v = image_view(&image(Dim::D1, Tiling::Linear, 1, 4), &info).unwrap();
        assert_eq!(v.sampled[3] >> 28 & 0xf, 12);
    }

    /// A view's descriptor reads as radv sets it up on gfx12: level 0's
    /// extent with the view's levels and layers chosen by index, a 2d
    /// array because the image has several layers, the view format's image
    /// format and swizzle, and no pitch of its own for a tiled surface.
    #[test]
    fn image_views_follow_radvs_rules() {
        use stel_core::gc::v12_0_surface::{Surface, layout};
        let f = format(VK_FORMAT_R8G8B8A8_SRGB).unwrap();
        let img = Image {
            va: 0x12_3456_0000,
            ..Image::of_layout(
                VK_FORMAT_R8G8B8A8_SRGB,
                (1000, 700),
                layout(Surface {
                    tiling: Tiling::Swizzle64K2d,
                    dim: Dim::D2,
                    bpe: 4,
                    samples: 1,
                    width: 1000,
                    height: 700,
                    layers: 3,
                    levels: 10,
                })
                .unwrap(),
            )
        };
        let mut info: VkImageViewCreateInfo = zeroed();
        info.viewType = VK_IMAGE_VIEW_TYPE_2D;
        info.format = VK_FORMAT_R8G8B8A8_UNORM;
        info.subresourceRange.baseMipLevel = 2;
        info.subresourceRange.levelCount = VK_REMAINING_MIP_LEVELS;
        info.subresourceRange.baseArrayLayer = 1;
        info.subresourceRange.layerCount = 1;
        let v = image_view(&img, &info).unwrap();
        let unorm = format(VK_FORMAT_R8G8B8A8_UNORM).unwrap();
        let expect = rsrc::ImageView {
            va: 0x12_3456_0000,
            tiling: Tiling::Swizzle64K2d,
            format: unorm.img,
            swizzle: [0, 1, 2, 3],
            border_swizzle: rsrc::border_swizzle([0, 1, 2, 3]),
            dim: r::SQ_RSRC_IMG_2D_ARRAY,
            width: 1000,
            height: 700,
            samples: 1,
            levels: 10,
            base_level: 2,
            last_level: 9,
            base_layer: 1,
            last_layer: 1,
            uav3d: false,
            no_edge_clamp: false,
            pitch: None,
        };
        assert_eq!(v.sampled, rsrc::image(&expect));
        assert_ne!(unorm.img, f.img, "the view's format, not the image's");
    }

    /// A compressed image is seen as texels in its own format and as
    /// blocks in an uncompressed one, whose levels then halve rounding up.
    #[test]
    fn a_compressed_image_is_viewed_as_texels_or_blocks() {
        use stel_core::gc::v12_0_rsrc_defs as dr;
        use stel_core::gc::v12_0_surface::{Surface, layout};
        use stel_core::platform::field_get;
        let img = Image {
            va: 0x12_3456_0000,
            ..Image::of_layout(
                VK_FORMAT_BC1_RGBA_UNORM_BLOCK,
                (1001, 701),
                layout(Surface {
                    tiling: Tiling::Swizzle64K2d,
                    dim: Dim::D2,
                    bpe: 8,
                    samples: 1,
                    width: 251,
                    height: 176,
                    layers: 1,
                    levels: 10,
                })
                .unwrap(),
            )
        };
        let mut info: VkImageViewCreateInfo = zeroed();
        info.viewType = VK_IMAGE_VIEW_TYPE_2D;
        info.subresourceRange.levelCount = 1;
        info.subresourceRange.layerCount = 1;
        #[derive(Debug, PartialEq, Eq)]
        struct ViewDims {
            width: u32,
            height: u32,
            round_up: u32,
        }
        let mut seen = |format| {
            info.format = format;
            let d = image_view(&img, &info).unwrap().sampled;
            let width = field_get(d[1], dr::SQ_IMG_RSRC_WORD1_WIDTH_LO)
                | field_get(d[2], dr::SQ_IMG_RSRC_WORD2_WIDTH_HI) << 2;
            let height = field_get(d[2], dr::SQ_IMG_RSRC_WORD2_HEIGHT);
            let round_up = field_get(d[3], dr::SQ_IMG_RSRC_WORD3_NO_EDGE_CLAMP);
            ViewDims {
                width: width + 1,
                height: height + 1,
                round_up,
            }
        };
        assert_eq!(
            seen(VK_FORMAT_BC1_RGBA_UNORM_BLOCK),
            ViewDims {
                width: 1001,
                height: 701,
                round_up: 0,
            }
        );
        assert_eq!(
            seen(VK_FORMAT_R32G32_UINT),
            ViewDims {
                width: 251,
                height: 176,
                round_up: 1,
            }
        );
    }

    /// A view of a depth and stencil image reads one plane. Named in the
    /// image's format it reads in the plane's own: the depth aspect from
    /// the image's start as 32-bit float, the stencil aspect from its plane
    /// after depth as 8-bit uint. Named in a colour format, as the driver's
    /// copies name them, it reads in that.
    #[test]
    fn a_depth_stencil_image_is_viewed_by_plane() {
        use stel_core::gc::v12_0_rsrc_defs as d;
        use stel_core::platform::field_get;

        use crate::resource::image;
        use crate::vk_defs::{
            VK_FORMAT_D32_SFLOAT_S8_UINT, VK_FORMAT_R8_UINT, VK_FORMAT_R32_UINT, VK_FORMAT_S8_UINT,
            VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT, VK_IMAGE_TYPE_2D, VkFormat,
        };
        const DS: VkFormat = VK_FORMAT_D32_SFLOAT_S8_UINT;
        let mut ci: VkImageCreateInfo = zeroed();
        ci.imageType = VK_IMAGE_TYPE_2D;
        ci.format = DS;
        ci.extent = VkExtent3D {
            width: 64,
            height: 64,
            depth: 1,
        };
        ci.mipLevels = 1;
        ci.arrayLayers = 1;
        ci.samples = 1;
        let mut img = image(&ci).unwrap();
        img.va = 0x12_3456_0000;
        let stencil_at = img.plane(VK_IMAGE_ASPECT_STENCIL_BIT).at;
        assert!(stencil_at > 0);
        let read = |format, aspect| {
            let mut info: VkImageViewCreateInfo = zeroed();
            info.format = format;
            info.subresourceRange.aspectMask = aspect;
            info.subresourceRange.levelCount = 1;
            info.subresourceRange.layerCount = 1;
            let w = image_view(&img, &info).unwrap().sampled;
            let va = u64::from(w[0]) << 8;
            (va, field_get(w[1], d::SQ_IMG_RSRC_WORD1_FORMAT))
        };
        let img_format = |f| format(f).unwrap().img;
        let (depth, stencil) = (VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT);
        let depth_plane = img.va;
        let stencil_plane = img.va + stencil_at;
        assert_eq!(
            read(DS, depth),
            (depth_plane, img_format(VK_FORMAT_D32_SFLOAT))
        );
        assert_eq!(
            read(DS, stencil),
            (stencil_plane, img_format(VK_FORMAT_S8_UINT))
        );
        let r32 = img_format(VK_FORMAT_R32_UINT);
        assert_ne!(r32, img_format(VK_FORMAT_D32_SFLOAT));
        assert_eq!(read(VK_FORMAT_R32_UINT, depth), (depth_plane, r32));
        let r8 = img_format(VK_FORMAT_R8_UINT);
        assert_eq!(read(VK_FORMAT_R8_UINT, stencil), (stencil_plane, r8));
    }
}
