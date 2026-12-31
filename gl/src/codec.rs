use stel_core::gc::v12_0_rsrc::Swizzle;
use stel_vk::format::{Number, channels, swizzle};
use stel_vk::texel;
use stel_vk_defs::FormatDesc;

/// Where a format's numbers lie in a texel. One that is srgb lies as unorm
/// does.
pub(crate) struct Codec {
    channels: [(Number, u8); 4],
    swizzle: [Swizzle; 4],
}

fn top(bits: u32) -> u32 {
    u32::MAX >> (32 - bits)
}

fn widen(v: u32, bits: u32) -> f32 {
    let mantissa = if bits == 16 { 10 } else { bits - 5 };
    let sign = if bits == 16 && v >> 15 != 0 {
        -1.0
    } else {
        1.0
    };
    let (e, m) = (v >> mantissa & 31, v & top(mantissa));
    let scale = (1u32 << mantissa) as f32;
    sign * match e {
        0 => m as f32 / scale * 2f32.powi(-14),
        31 if m == 0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1.0 + m as f32 / scale) * 2f32.powi(e as i32 - 15),
    }
}

impl Codec {
    pub(crate) fn of(d: &FormatDesc) -> Option<Self> {
        let channels = channels(d)?;
        Some(Self {
            channels,
            swizzle: swizzle(d),
        })
    }

    pub(crate) fn decode(&self, bytes: &[u8]) -> [u32; 4] {
        let mut word = [0; 16];
        word[..bytes.len()].copy_from_slice(bytes);
        let mut word = u128::from_le_bytes(word);
        let stored = self.channels.map(|(number, bits)| {
            let bits = u32::from(bits);
            if number == Number::Padding {
                return 0;
            }
            let v = word as u32 & top(bits);
            word = word.checked_shr(bits).unwrap_or(0);
            let signed = (v << (32 - bits)) as i32 >> (32 - bits);
            match number {
                Number::Uint => v,
                Number::Sint => signed as u32,
                Number::Unorm => ((f64::from(v) / f64::from(top(bits))) as f32).to_bits(),
                Number::Snorm => {
                    let f = f64::from(signed) / f64::from(top(bits - 1));
                    (f.max(-1.0) as f32).to_bits()
                }
                Number::Float if bits == 32 => v,
                Number::Float | Number::Padding => widen(v, bits).to_bits(),
            }
        });
        let one = match self.channels[0].0 {
            Number::Uint | Number::Sint => 1,
            _ => 1f32.to_bits(),
        };
        let missing = [0, 0, 0, one];
        core::array::from_fn(|c| {
            let at = stored.get(usize::from(self.swizzle[c]));
            at.copied().unwrap_or(missing[c])
        })
    }

    pub(crate) fn encode(&self, mut v: [u32; 4], bytes: &mut [u8]) {
        for (v, &from) in v.iter_mut().zip(&self.swizzle) {
            match self.channels.get(usize::from(from)) {
                Some(&(Number::Uint, bits)) => *v = (*v).min(top(bits.into())),
                Some(&(Number::Sint, bits)) => {
                    let most = (top(bits.into()) >> 1) as i32;
                    *v = (*v as i32).clamp(-most - 1, most) as u32;
                }
                _ => {}
            }
        }
        let word = texel::encode(&self.channels, self.swizzle, false, v);
        let n = bytes.len();
        bytes.copy_from_slice(&word.to_le_bytes()[..n]);
    }
}

#[cfg(test)]
mod tests {
    use stel_vk_defs::{
        FORMATS, NumericFormat, VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_B10G11R11_UFLOAT_PACK32,
        VK_FORMAT_R5G6B5_UNORM_PACK16, VK_FORMAT_R16G16B16A16_SFLOAT, format_desc,
    };

    use super::*;

    #[test]
    fn a_texel_is_what_its_bytes_say() {
        let of = |f, bytes: &[u8]| {
            let codec = format_desc(f).and_then(Codec::of).expect("listed");
            codec.decode(bytes).map(f32::from_bits)
        };
        assert_eq!(
            of(VK_FORMAT_B8G8R8A8_UNORM, &[255, 0, 51, 0]),
            [0.2, 0.0, 1.0, 0.0]
        );
        assert_eq!(
            of(VK_FORMAT_R5G6B5_UNORM_PACK16, &[0, 0xf8]),
            [1.0, 0.0, 0.0, 1.0]
        );
        let half = of(
            VK_FORMAT_R16G16B16A16_SFLOAT,
            &[0, 0x3c, 0, 0xc0, 0, 0, 1, 0],
        );
        assert_eq!(half, [1.0, -2.0, 0.0, 2f32.powi(-24)]);
    }

    #[test]
    fn every_small_texel_comes_back_as_it_was() {
        for d in FORMATS
            .iter()
            .filter(|d| d.block_size <= 2 && d.compressed.is_none())
        {
            if d.components.iter().any(|c| {
                matches!(
                    c.numeric_format,
                    NumericFormat::Uscaled | NumericFormat::Sscaled
                )
            }) || d.chroma.is_some()
            {
                continue;
            }
            let Some(codec) = Codec::of(d) else {
                continue;
            };
            let numbers = codec.channels.iter().filter(|c| c.0 != Number::Padding);
            let used = top(numbers.map(|c| u32::from(c.1)).sum());
            for word in 0..=u16::MAX {
                let bytes = &word.to_le_bytes()[..d.block_size.into()];
                let v = codec.decode(bytes);
                let mut back = [0; 2];
                codec.encode(v, &mut back[..d.block_size.into()]);
                let (was, is) = (u32::from(word) & used, u32::from(u16::from_le_bytes(back)));
                let nan = v.iter().any(|&x| f32::from_bits(x).is_nan());
                let least = |n| n == NumericFormat::Snorm;
                let twice = d.components.iter().any(|c| least(c.numeric_format));
                assert!(was == is || nan || twice, "{} {word:#x}", d.name);
            }
        }
        let d = format_desc(VK_FORMAT_B10G11R11_UFLOAT_PACK32);
        let codec = d.and_then(Codec::of).expect("listed");
        let mut back = [0; 4];
        codec.encode([0.5f32, 2.0, 1.0, 0.0].map(f32::to_bits), &mut back);
        assert_eq!(
            codec.decode(&back).map(f32::from_bits),
            [0.5, 2.0, 1.0, 1.0]
        );
    }
}
