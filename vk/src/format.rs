use stel_core::gc::v12_0_rsrc::{SWIZZLE_0, SWIZZLE_1, SWIZZLE_NONE, Swizzle};
use stel_core::gc::v12_0_rsrc_defs as d;

use super::format_defs::{HwFormat, hw_format};
use super::vk_defs::{
    Component, ComponentName, FormatDesc, NumericFormat, VK_FORMAT_R8G8B8_SINT,
    VK_FORMAT_R8G8B8_UNORM, VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R16G16B16_SFLOAT,
    VK_FORMAT_R16G16B16_UNORM, VK_FORMAT_R16G16B16A16_UNORM, VkFormat, format_desc,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Format {
    pub img: u32,
    pub buffers_only: bool,
    pub bytes: u32,
    pub block: (u32, u32),
    pub swizzle: [Swizzle; 4],
    pub srgb: bool,
    pub depth_stencil: bool,
    pub channels: [(Number, u8); 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Number {
    Unorm,
    Snorm,
    Uint,
    Sint,
    Float,
    Padding,
}

pub(crate) fn format(f: VkFormat) -> Option<Format> {
    let hw = hw_format(f).or_else(|| {
        let img = hw_format(four_of(f)?)?.img;
        let buffers_only = true;
        Some(HwFormat { img, buffers_only })
    })?;
    let d = format_desc(f)?;
    Some(Format {
        img: hw.img,
        buffers_only: hw.buffers_only,
        bytes: d.block_size.into(),
        block: (d.block_extent[0].into(), d.block_extent[1].into()),
        swizzle: swizzle(d),
        srgb: d
            .components
            .iter()
            .any(|c| c.numeric_format == NumericFormat::Srgb),
        depth_stencil: depth_stencil(d),
        channels: channels(d)?,
    })
}

/// The card has no format of three bytes or halves, so they are fetched as
/// four, with the last read as one.
fn four_of(f: VkFormat) -> Option<VkFormat> {
    let [three, four] = match f {
        VK_FORMAT_R8G8B8_UNORM..=VK_FORMAT_R8G8B8_SINT => {
            [VK_FORMAT_R8G8B8_UNORM, VK_FORMAT_R8G8B8A8_UNORM]
        }
        VK_FORMAT_R16G16B16_UNORM..=VK_FORMAT_R16G16B16_SFLOAT => {
            [VK_FORMAT_R16G16B16_UNORM, VK_FORMAT_R16G16B16A16_UNORM]
        }
        _ => return None,
    };
    Some(f - three + four)
}

impl Format {
    /// The image format of one channel, if there are two or four of 8 or 16
    /// bits.
    pub(crate) fn channel(&self) -> Option<u32> {
        let [first, one] = match self.img {
            d::GFX11_FORMAT_8_8_UNORM..=d::GFX11_FORMAT_8_8_SINT => {
                [d::GFX11_FORMAT_8_8_UNORM, d::GFX11_FORMAT_8_UNORM]
            }
            d::GFX11_FORMAT_8_8_8_8_UNORM..=d::GFX11_FORMAT_8_8_8_8_SINT => {
                [d::GFX11_FORMAT_8_8_8_8_UNORM, d::GFX11_FORMAT_8_UNORM]
            }
            d::GFX11_FORMAT_16_16_UNORM..=d::GFX11_FORMAT_16_16_FLOAT => {
                [d::GFX11_FORMAT_16_16_UNORM, d::GFX11_FORMAT_16_UNORM]
            }
            d::GFX11_FORMAT_16_16_16_16_UNORM..=d::GFX11_FORMAT_16_16_16_16_FLOAT => {
                [d::GFX11_FORMAT_16_16_16_16_UNORM, d::GFX11_FORMAT_16_UNORM]
            }
            _ => return None,
        };
        Some(self.img - first + one)
    }
}

fn depth_stencil(d: &FormatDesc) -> bool {
    d.components
        .iter()
        .any(|c| matches!(c.name, ComponentName::D | ComponentName::S))
}

/// The `i`th component from the texel's lowest bit up. vk.xml lists a
/// packed format's components from the highest bits down and any other's
/// in memory order, which on a little-endian card is lowest first too.
fn stored(d: &FormatDesc, i: usize) -> &Component {
    let n = d.components.len();
    &d.components[if d.packed.is_some() { n - 1 - i } else { i }]
}

/// The stored channels: each component's, and what bits of the block they
/// leave as padding after them (a shared exponent is padding too). A
/// compressed block is one channel of padding.
fn channels(d: &FormatDesc) -> Option<[(Number, u8); 4]> {
    let mut out = [(Number::Padding, 0); 4];
    let block = u32::from(d.block_size) * 8;
    if d.compressed.is_some() {
        out[0].1 = u8::try_from(block).ok()?;
        return Some(out);
    }
    if d.components.len() > out.len() {
        return None;
    }
    let mut used = 0;
    for (i, slot) in out.iter_mut().enumerate().take(d.components.len()) {
        let c = stored(d, i);
        let bits = c.bits?;
        *slot = (number(c.numeric_format)?, bits);
        used += u32::from(bits);
    }
    if block > used {
        *out.get_mut(d.components.len())? = (Number::Padding, u8::try_from(block - used).ok()?);
    }
    Some(out)
}

fn number(n: NumericFormat) -> Option<Number> {
    Some(match n {
        NumericFormat::Unorm | NumericFormat::Srgb => Number::Unorm,
        NumericFormat::Snorm => Number::Snorm,
        NumericFormat::Uint | NumericFormat::Uscaled => Number::Uint,
        NumericFormat::Sint | NumericFormat::Sscaled => Number::Sint,
        NumericFormat::Ufloat | NumericFormat::Sfloat => Number::Float,
        NumericFormat::Sfixed5 | NumericFormat::Bool => return None,
    })
}

/// Where each of x, y, z and w comes from: the stored channel that holds
/// it. Depth reads as x and stencil as y, and nothing else. A colour
/// format without red, green or blue reads it as zero, and without alpha
/// reads one, as the spec converts to RGBA.
fn swizzle(d: &FormatDesc) -> [Swizzle; 4] {
    use ComponentName::{A, B, D, G, R, S};
    let or = |name, missing| {
        (0..d.components.len())
            .position(|i| stored(d, i).name == name)
            .map_or(missing, |i| i as Swizzle)
    };
    if depth_stencil(d) {
        [
            or(D, SWIZZLE_NONE),
            or(S, SWIZZLE_NONE),
            SWIZZLE_NONE,
            SWIZZLE_NONE,
        ]
    } else {
        [
            or(R, SWIZZLE_0),
            or(G, SWIZZLE_0),
            or(B, SWIZZLE_0),
            or(A, SWIZZLE_1),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::ComponentName::R;
    use crate::vk_defs::{
        FORMATS, VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_BC1_RGB_UNORM_BLOCK,
        VK_FORMAT_D24_UNORM_S8_UINT, VK_FORMAT_E5B9G9R9_UFLOAT_PACK32,
        VK_FORMAT_R4G4B4A4_UNORM_PACK16, VK_FORMAT_R8_UNORM, VK_FORMAT_S8_UINT,
    };

    #[test]
    fn swizzles_follow_the_components() {
        for (f, want) in [
            (VK_FORMAT_B8G8R8A8_UNORM, [2, 1, 0, 3]),
            (VK_FORMAT_R4G4B4A4_UNORM_PACK16, [3, 2, 1, 0]),
            (VK_FORMAT_R8_UNORM, [0, SWIZZLE_0, SWIZZLE_0, SWIZZLE_1]),
            (VK_FORMAT_BC1_RGB_UNORM_BLOCK, [0, 1, 2, SWIZZLE_1]),
            (
                VK_FORMAT_D24_UNORM_S8_UINT,
                [0, 1, SWIZZLE_NONE, SWIZZLE_NONE],
            ),
            (
                VK_FORMAT_S8_UINT,
                [SWIZZLE_NONE, 0, SWIZZLE_NONE, SWIZZLE_NONE],
            ),
        ] {
            assert_eq!(format(f).unwrap().swizzle, want, "{f}");
        }
    }

    #[test]
    fn a_channel_alone_is_the_format_of_one_component() {
        let linear = |d: &FormatDesc| format(d.format).filter(|f| !f.srgb);
        let mut found = 0;
        for d in FORMATS {
            let [c, _, ..] = d.components else { continue };
            let Some(f) = linear(d) else { continue };
            let small = matches!(c.bits, Some(8 | 16));
            let want = (small && d.components.iter().all(|o| o.bits == c.bits)).then(|| {
                let alone = |o: &Component| {
                    o.name == R && (o.bits, o.numeric_format) == (c.bits, c.numeric_format)
                };
                let mut one = FORMATS.iter().filter(|d| d.components.len() == 1);
                let one = one.find(|d| alone(&d.components[0]));
                one.and_then(linear).unwrap().img
            });
            assert_eq!(f.channel(), want, "{}", d.name);
            found += usize::from(want.is_some());
        }
        assert!(found >= 27, "{found}");
    }

    #[test]
    fn three_narrow_components_are_the_first_of_four() {
        let mut found = 0;
        for d in FORMATS {
            let Some(four) = four_of(d.format).and_then(format_desc) else {
                continue;
            };
            assert_eq!(four.components[..3], *d.components, "{}", d.name);
            assert_eq!(four.components.len(), 4, "{}", d.name);
            let f = format(d.format).unwrap();
            assert_eq!(
                (f.bytes * 4, f.swizzle),
                (u32::from(four.block_size) * 3, [0, 1, 2, SWIZZLE_1])
            );
            found += 1;
        }
        assert_eq!(found, 13);
    }

    #[test]
    fn padding_fills_the_block() {
        use Number::{Float, Padding};
        let e5 = format(VK_FORMAT_E5B9G9R9_UFLOAT_PACK32).unwrap();
        assert_eq!(
            e5.channels,
            [(Float, 9), (Float, 9), (Float, 9), (Padding, 5)]
        );
        let bc1 = format(VK_FORMAT_BC1_RGB_UNORM_BLOCK).unwrap();
        assert_eq!(
            bc1.channels,
            [(Padding, 64), (Padding, 0), (Padding, 0), (Padding, 0)]
        );
    }
}
