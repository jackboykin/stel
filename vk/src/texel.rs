//! A texel's bits from the numbers a command gives for it, by the Vulkan
//! specification's conversions (fundamentals, "Fixed-Point Data
//! Conversions" and "Floating Point Computation"; textures, "sRGB to Linear
//! Conversion" inverted, and "Shared Exponent to RGB" inverted).

use stel_core::gc::v12_0_rsrc::Swizzle;

use super::format::{Number, format};
use super::vk_defs::{VK_FORMAT_E5B9G9R9_UFLOAT_PACK32, VkFormat};

pub(crate) fn texel(vk: VkFormat, rgba: [u32; 4]) -> Option<[u32; 4]> {
    if vk == VK_FORMAT_E5B9G9R9_UFLOAT_PACK32 {
        return Some([shared_exponent(rgba.map(f32::from_bits)), 0, 0, 0]);
    }
    let f = format(vk)?;
    let bits = encode(&f.channels, f.swizzle, f.srgb, rgba);
    Some(core::array::from_fn(|k| (bits >> (32 * k)) as u32))
}

pub fn encode(
    channels: &[(Number, u8); 4],
    swizzle: [Swizzle; 4],
    srgb: bool,
    rgba: [u32; 4],
) -> u128 {
    let mut bits = 0u128;
    let mut at = 0;
    for (i, &(number, width)) in channels.iter().enumerate() {
        let width = u32::from(width);
        let component = swizzle.iter().position(|&s| usize::from(s) == i);
        if let Some(c) = component {
            let srgb = srgb && c < 3;
            let v = channel(number, width, srgb, rgba[c]);
            bits |= u128::from(v & mask(width)) << at;
        }
        at += width;
    }
    bits
}

fn mask(width: u32) -> u32 {
    ((1u64 << width.min(32)) - 1) as u32
}

/// One channel's bits, `width` of them low in the word: integers keep
/// their low bits, normalized channels round to nearest within their
/// range, floats round to nearest even.
fn channel(number: Number, width: u32, srgb: bool, word: u32) -> u32 {
    let f = f32::from_bits(word);
    let f = if srgb { encode_srgb(f) } else { f };
    let top = f64::from(mask(width));
    let half = f64::from(mask(width - 1));
    let round = |v: f64, lo: f64, hi: f64| v.clamp(lo, hi).round_ties_even() as i64 as u32;
    match number {
        Number::Uint | Number::Sint => word,
        Number::Unorm => round(f64::from(f) * top, 0.0, top),
        Number::Snorm => round(f64::from(f).clamp(-1.0, 1.0) * half, -half, half),
        Number::Float if width == 32 => word,
        Number::Float => small_float(f, width),
        Number::Padding => 0,
    }
}

fn encode_srgb(l: f32) -> f32 {
    let l = l.clamp(0.0, 1.0);
    if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

/// A float of a 5-bit exponent biased by 15, `width` bits wide: 16 with a
/// sign, or 11 and 10 without one, where a negative value is 0. Rounds to
/// nearest even; past the largest finite value it is infinity.
fn small_float(f: f32, width: u32) -> u32 {
    let signed = width == 16;
    let mantissa = width - 5 - u32::from(signed);
    let inf = 0x1f << mantissa;
    let sign = if signed && f.is_sign_negative() {
        1 << (width - 1)
    } else {
        0
    };
    if f.is_nan() {
        return inf | (1 << (mantissa - 1));
    }
    if !signed && f.is_sign_negative() {
        return 0;
    }
    let b = f.to_bits();
    let biased = (b >> 23) & 0xff;
    let (exp, frac) = (biased as i32 - 127, b & 0x7f_ffff);
    if exp > 15 {
        return sign | inf;
    }
    // The magnitude in units the result's last bit counts, with what
    // falls below: a normal keeps its exponent above its fraction, so a
    // carry from rounding moves it up; a subnormal shifts in its leading 1.
    let (m, shift) = if exp >= -14 {
        ((((exp + 15) as u32) << 23) | frac, 23 - mantissa)
    } else if biased == 0 {
        (0, 0)
    } else {
        (frac | (1 << 23), 23 - mantissa + (-14 - exp) as u32)
    };
    sign | round_shift(m, shift)
}

fn round_shift(m: u32, shift: u32) -> u32 {
    if shift == 0 {
        return m;
    }
    if shift >= 32 {
        return 0;
    }
    let q = m >> shift;
    let r = m & mask(shift);
    let half = 1 << (shift - 1);
    q + u32::from(r > half || (r == half && q & 1 == 1))
}

/// `E5B9G9R9`: three 9-bit mantissas under one exponent, by the
/// specification's encoding (N = 9, B = 15, Emax = 31).
fn shared_exponent(rgb: [f32; 4]) -> u32 {
    const N: i32 = 9;
    const B: i32 = 15;
    let max = f64::from((1 << N) - 1) / f64::from(1 << N) * 2f64.powi(31 - B);
    let c = [0, 1, 2].map(|k| f64::from(rgb[k]).clamp(0.0, max));
    let top = c[0].max(c[1]).max(c[2]);
    let floor_log2 = if top > 0.0 {
        top.log2().floor() as i32
    } else {
        -B - 1
    };
    let exp = floor_log2.max(-B - 1) + 1 + B;
    let scaled = |v: f64, e: i32| (v / 2f64.powi(e - B - N) + 0.5).floor() as u32;
    let exp = if scaled(top, exp) == 1 << N {
        exp + 1
    } else {
        exp
    };
    let [r, g, b] = c.map(|v| scaled(v, exp));
    ((exp as u32) << 27) | (b << 18) | (g << 9) | r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::{
        VK_FORMAT_A2B10G10R10_UNORM_PACK32, VK_FORMAT_B8G8R8A8_SRGB,
        VK_FORMAT_B10G11R11_UFLOAT_PACK32, VK_FORMAT_D16_UNORM, VK_FORMAT_D32_SFLOAT,
        VK_FORMAT_R5G6B5_UNORM_PACK16, VK_FORMAT_R8_SNORM, VK_FORMAT_R16G16_SINT,
        VK_FORMAT_R16G16B16A16_SFLOAT, VK_FORMAT_R32G32B32A32_UINT, VK_FORMAT_S8_UINT,
    };

    fn floats(v: [f32; 4]) -> [u32; 4] {
        v.map(f32::to_bits)
    }

    #[test]
    fn channels_land_where_the_format_stores_them() {
        // R in the top five bits, B in the bottom.
        let t = texel(VK_FORMAT_R5G6B5_UNORM_PACK16, floats([1.0, 0.0, 0.0, 0.0]));
        assert_eq!(t, Some([0xf800, 0, 0, 0]));
        // B first in memory; sRGB on colour, never alpha.
        let t = texel(VK_FORMAT_B8G8R8A8_SRGB, floats([0.5, 0.0, 1.0, 0.5]));
        assert_eq!(t, Some([0x80bc_00ff, 0, 0, 0]));
        let t = texel(
            VK_FORMAT_A2B10G10R10_UNORM_PACK32,
            floats([0.0, 0.0, 1.0, 1.0]),
        );
        assert_eq!(t, Some([0xc000_0000 | 0x3ff << 20, 0, 0, 0]));
        let t = texel(VK_FORMAT_R32G32B32A32_UINT, [1, 2, 3, u32::MAX]);
        assert_eq!(t, Some([1, 2, 3, u32::MAX]));
        let t = texel(VK_FORMAT_R16G16_SINT, [-2i32 as u32, 7, 0, 0]);
        assert_eq!(t, Some([0x0007_fffe, 0, 0, 0]));
        assert_eq!(
            texel(VK_FORMAT_R8_SNORM, floats([-3.0; 4])),
            Some([0x81, 0, 0, 0])
        );
        assert_eq!(
            texel(VK_FORMAT_D16_UNORM, [0.5f32.to_bits(), 0, 0, 0]),
            Some([0x8000, 0, 0, 0])
        );
        assert_eq!(
            texel(VK_FORMAT_D32_SFLOAT, [0.25f32.to_bits(), 0, 0, 0]),
            Some([0.25f32.to_bits(), 0, 0, 0])
        );
        assert_eq!(
            texel(VK_FORMAT_S8_UINT, [0, 0x1ab, 0, 0]),
            Some([0xab, 0, 0, 0])
        );
    }

    #[test]
    fn floats_round_to_nearest_even() {
        let t = texel(
            VK_FORMAT_R16G16B16A16_SFLOAT,
            floats([1.0, -2.5, 65520.0, 1e-7]),
        );
        assert_eq!(
            t,
            Some([0x3c00 | 0xc100 << 16, 0x7c00 | 0x0002 << 16, 0, 0])
        );
        assert_eq!(small_float(f32::NAN, 16) & 0x7c00, 0x7c00);
        assert_eq!(small_float(1.0 + 1.0 / 2048.0, 16), 0x3c00);
        assert_eq!(small_float(1.0 + 3.0 / 2048.0, 16), 0x3c02);
        assert_eq!(small_float(2f32.powi(-25), 16), 0);
        assert_eq!(small_float(2f32.powi(-24), 16), 1);
        // Unsigned: R and G of 11 bits, B of 10, a negative value 0.
        let t = texel(
            VK_FORMAT_B10G11R11_UFLOAT_PACK32,
            floats([1.0, -1.0, 2.0, 0.0]),
        );
        assert_eq!(t, Some([0x3c0 | 0x200 << 22, 0, 0, 0]));
    }

    #[test]
    fn shared_exponent_follows_the_spec() {
        assert_eq!(
            shared_exponent([1.0, 0.5, 0.0, 0.0]),
            16 << 27 | 128 << 9 | 256
        );
        assert_eq!(shared_exponent([0.0; 4]), 0);
        // Rounding up to 2^9 takes the next exponent.
        let just_under = 1.0 - 1.0 / 2048.0;
        assert_eq!(shared_exponent([just_under, 0.0, 0.0, 0.0]), 16 << 27 | 256);
    }
}
