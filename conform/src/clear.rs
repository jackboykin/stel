use std::collections::HashSet;

use stel_vk_defs::{
    ComponentName, FORMATS, FormatDesc, NumericFormat, VK_IMAGE_ASPECT_COLOR_BIT,
    VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT, VK_REMAINING_ARRAY_LAYERS,
    VK_REMAINING_MIP_LEVELS, VkImageAspectFlags, VkImageSubresourceRange,
};

use crate::image::{
    Held, Plane, Region, colour, depth_or_stencil, fill, level_extent, named, planes, shapes,
    texels,
};
use crate::seed::Seed;
use crate::vk::{Buffer, Command, Gpu, ImageDesc};
use crate::{Listed, Verdict};

#[derive(Clone, Copy, Debug)]
struct Place {
    channel: usize,
    number: NumericFormat,
    at: u32,
    bits: u32,
}

/// Where each component of `f` lies. A packed format lists its components
/// from the word's most significant bits down, or, when they overflow one
/// word (`2PACK16` and on), each at the top of a word of its own; any other
/// lists them in memory order, each a whole number of bytes.
fn places(f: &FormatDesc) -> Vec<Place> {
    let bits = |c: &stel_vk_defs::Component| u32::from(c.bits.unwrap_or(0));
    let total: u32 = f.components.iter().map(bits).sum();
    let mut at = 0;
    let place = |(k, c): (usize, &stel_vk_defs::Component)| {
        let width = bits(c);
        at += width;
        let start = match f.packed.map(u32::from) {
            Some(word) if total > word => k as u32 * word + word - width,
            Some(word) => word - at,
            None => at - width,
        };
        Place {
            channel: c.name as usize,
            number: c.numeric_format,
            at: start,
            bits: width,
        }
    };
    f.components.iter().enumerate().map(place).collect()
}

fn clearable(f: &FormatDesc) -> bool {
    colour(f)
        && f.components.iter().all(|c| {
            let bits = c.bits.unwrap_or(0);
            match c.numeric_format {
                NumericFormat::Unorm | NumericFormat::Snorm | NumericFormat::Srgb => bits <= 16,
                NumericFormat::Uint | NumericFormat::Sint => bits <= 32,
                NumericFormat::Sfloat => matches!(bits, 16 | 32 | 64),
                _ => false,
            }
        })
}

pub(crate) fn read_bits(texel: &[u8], at: u32, bits: u32) -> u64 {
    (0..bits).fold(0, |v, k| {
        let b = at + k;
        v | (u64::from(texel[(b / 8) as usize] >> (b % 8) & 1) << k)
    })
}

pub(crate) fn f16_to_f32(h: u16) -> f32 {
    let sign = u32::from(h >> 15) << 31;
    let e = u32::from(h >> 10 & 0x1f);
    let m = u32::from(h & 0x3ff);
    let bits = match (e, m) {
        (0, 0) => sign,
        (0, _) => {
            let shift = m.leading_zeros() - 21;
            sign | (113 - shift) << 23 | (m << shift & 0x3ff) << 13
        }
        (31, _) => sign | 0xff << 23 | m << 13,
        _ => sign | (e + 112) << 23 | m << 13,
    };
    f32::from_bits(bits)
}

fn allowed(p: &Place, v: u32) -> Vec<u64> {
    let mask = if p.bits == 64 {
        !0
    } else {
        (1u64 << p.bits) - 1
    };
    let neighbours = |r: f64| {
        let (lo, hi) = (r.floor(), r.ceil());
        [lo as i64, hi as i64]
    };
    let f = f64::from(f32::from_bits(v));
    let raw: Vec<i64> = match p.number {
        NumericFormat::Unorm => {
            neighbours(f.clamp(0.0, 1.0) * ((1u64 << p.bits) - 1) as f64).into()
        }
        NumericFormat::Snorm => {
            neighbours(f.clamp(-1.0, 1.0) * ((1u64 << (p.bits - 1)) - 1) as f64).into()
        }
        NumericFormat::Srgb if p.channel != 3 => {
            let l = f.clamp(0.0, 1.0);
            let s = if l <= 0.003_130_8 {
                l * 12.92
            } else {
                1.055 * l.powf(1.0 / 2.4) - 0.055
            };
            let n = (s * ((1u64 << p.bits) - 1) as f64).round() as i64;
            vec![n - 1, n, n + 1]
        }
        NumericFormat::Srgb => neighbours(f.clamp(0.0, 1.0) * ((1u64 << p.bits) - 1) as f64).into(),
        NumericFormat::Uint => vec![i64::from(v)],
        NumericFormat::Sint => vec![i64::from(v as i32)],
        NumericFormat::Sfloat => {
            let x = f32::from_bits(v);
            match p.bits {
                16 => {
                    let h = f32_to_f16_exact(x);
                    // A denormal may be flushed to zero of its sign.
                    let zero = i64::from(h & 0x8000);
                    if h & 0x7c00 == 0 {
                        vec![i64::from(h), zero]
                    } else {
                        vec![i64::from(h)]
                    }
                }
                32 => vec![i64::from(v)],
                _ => vec![f64::from(x).to_bits() as i64],
            }
        }
        _ => Vec::new(),
    };
    let top = (1i64 << (p.bits.min(63) - 1)) - 1;
    raw.into_iter()
        .filter(|&r| match p.number {
            NumericFormat::Unorm | NumericFormat::Srgb => r >= 0 && r <= mask as i64,
            NumericFormat::Snorm => r >= -top && r <= top,
            _ => true,
        })
        .map(|r| r as u64 & mask)
        .collect()
}

fn f32_to_f16_exact(x: f32) -> u16 {
    (0..=u16::MAX)
        .find(|&h| f16_to_f32(h).to_bits() == x.to_bits())
        .unwrap_or(0)
}

fn values(s: &mut Seed, p: &Place) -> Vec<u32> {
    let floats = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect();
    match p.number {
        NumericFormat::Uint => {
            let top = u32::MAX >> (32 - p.bits);
            vec![0, 1, top, top - 1, s.word() & top]
        }
        NumericFormat::Sint => {
            let top = i32::MAX >> (32 - p.bits);
            let ends = [0, -1, 1, top, -top - 1, s.word() as i32 >> (32 - p.bits)];
            ends.map(|v| v as u32).into()
        }
        NumericFormat::Sfloat if p.bits == 16 => floats(&[
            0.0,
            -0.0,
            1.0,
            -2.5,
            65504.0,
            -(2f32.powi(-14)),
            2f32.powi(-24),
            f16_to_f32(s.word() as u16 % 0x7c00),
        ]),
        NumericFormat::Sfloat => floats(&[
            0.0,
            -0.0,
            1.0,
            -2.5,
            f32::MAX,
            -f32::MIN_POSITIVE,
            f32::from_bits(s.word() & 0x7f7f_ffff | 0x0080_0000),
        ]),
        _ => floats(&[
            0.0,
            1.0,
            -1.0,
            0.5,
            2.0,
            1e-3,
            0.999,
            s.below(1 << 24) as f32 / (1 << 23) as f32 - 0.5,
        ]),
    }
}

/// The `k`th clear's range: the first every level from the middle of the
/// chain on, in every layer; each after it one level, in turn, from one
/// layer on, alone or to the last in turn.
fn nth_range(
    k: usize,
    levels: u32,
    layers: u32,
    aspect: VkImageAspectFlags,
) -> VkImageSubresourceRange {
    if k == 0 {
        return VkImageSubresourceRange {
            aspectMask: aspect,
            baseMipLevel: levels / 2,
            levelCount: VK_REMAINING_MIP_LEVELS,
            baseArrayLayer: 0,
            layerCount: VK_REMAINING_ARRAY_LAYERS,
        };
    }
    let k = k as u32 - 1;
    VkImageSubresourceRange {
        aspectMask: aspect,
        baseMipLevel: k % levels,
        levelCount: 1,
        baseArrayLayer: k % layers,
        layerCount: match k % 2 {
            0 => 1,
            _ => VK_REMAINING_ARRAY_LAYERS,
        },
    }
}

fn mark_cleared(
    held: &Held,
    cleared: &mut [Vec<Option<usize>>],
    range: &VkImageSubresourceRange,
    k: usize,
) {
    let end = |base: u32, count: u32, all: u32| if count == !0 { all } else { base + count };
    let levels = end(range.baseMipLevel, range.levelCount, held.desc.levels);
    let layers = end(range.baseArrayLayer, range.layerCount, held.desc.layers);
    for level in range.baseMipLevel..levels {
        for layer in range.baseArrayLayer..layers {
            for t in texels(level_extent(&held.desc, level)) {
                cleared[level as usize][held.at(level, layer, t) / held.block] = Some(k);
            }
        }
    }
}

pub(crate) fn cases(gpu: &Gpu) -> Listed {
    listed(gpu, clearable, colour_clears)
}

pub(crate) fn depth_cases(gpu: &Gpu) -> Listed {
    listed(gpu, depth_or_stencil, depth_clears)
}

type Clears = fn(&mut Gpu, u64, &FormatDesc, ImageDesc) -> Result<Verdict, String>;

fn listed(gpu: &Gpu, ours: fn(&FormatDesc) -> bool, clears: Clears) -> Listed {
    let mut l = Listed::default();
    let mut swept = HashSet::new();
    for f in FORMATS.iter().filter(|f| ours(f)) {
        match shapes(gpu, f, &mut swept) {
            Err(why) => l.unoffered(why),
            Ok(all) => {
                for d in all {
                    let name = named(f, &d);
                    let seed = crate::seed::hash(&name);
                    l.case(name, move |gpu| clears(gpu, seed, f, d));
                }
            }
        }
    }
    l
}

fn colour_clears(
    gpu: &mut Gpu,
    seed: u64,
    f: &FormatDesc,
    desc: ImageDesc,
) -> Result<Verdict, String> {
    let mut s = Seed::new(seed);
    let block = usize::from(f.block_size);
    let comps = places(f);
    let mut held = Held::new(desc, block);
    let image = gpu
        .image(&desc)
        .map_err(|why| format!("{why}, making {desc:?}"))?;
    let mut commands = Vec::new();
    for level in 0..desc.levels {
        let r = Region::whole(&desc, level);
        let bytes = s.bytes(r.footprint(block));
        let from = gpu.buffer(bytes.len())?;
        gpu.write(from, &bytes);
        held.levels[level as usize].copy_from_slice(&bytes);
        commands.push(Command::ToImage {
            from,
            to: image,
            regions: vec![r.vk()],
        });
    }
    let mut cleared: Vec<Vec<Option<usize>>> = held
        .levels
        .iter()
        .map(|l| vec![None; l.len() / block])
        .collect();
    let mut clears = Vec::new();
    let values: Vec<(usize, Vec<u32>)> = comps
        .iter()
        .map(|p| (p.channel, values(&mut s, p)))
        .collect();
    // A clear past one a subresource has only overwrites it whole.
    let most = values.iter().map(|(_, v)| v.len()).max().unwrap_or(1);
    let count = most.min((desc.levels * desc.layers) as usize);
    for k in 0..count {
        let value: [u32; 4] = core::array::from_fn(|c| {
            let of = values.iter().find(|(channel, _)| *channel == c);
            of.map_or(0, |(_, v)| v[(k + c) % v.len()])
        });
        let range = nth_range(k, desc.levels, desc.layers, VK_IMAGE_ASPECT_COLOR_BIT);
        mark_cleared(&held, &mut cleared, &range, k);
        commands.push(Command::Clear {
            image,
            value,
            ranges: vec![range],
        });
        let r = [
            range.baseMipLevel,
            range.levelCount,
            range.baseArrayLayer,
            range.layerCount,
        ];
        clears.push((value, r));
    }
    let mut back = Vec::new();
    for level in 0..desc.levels {
        let r = Region::whole(&desc, level);
        let to = gpu.buffer(r.footprint(block))?;
        commands.push(Command::ToBuffer {
            from: image,
            to,
            regions: vec![r.vk()],
        });
        back.push(to);
    }
    gpu.run(&commands)
        .map_err(|why| format!("{why}; {}, clears {clears:?}", f.name))?;
    let wants: Vec<Vec<Vec<u64>>> = clears
        .iter()
        .map(|(value, _)| comps.iter().map(|p| allowed(p, value[p.channel])).collect())
        .collect();
    for level in 0..desc.levels {
        let got = gpu.read(back[level as usize]);
        for layer in 0..desc.layers {
            for t in texels(level_extent(&desc, level)) {
                let at = held.at(level, layer, t);
                let texel = &got[at..at + block];
                let wrong = match cleared[level as usize][at / block] {
                    None => (texel != &held.levels[level as usize][at..at + block])
                        .then(|| format!("{:02x?} not as written", texel)),
                    Some(k) => comps.iter().zip(&wants[k]).find_map(|(p, may)| {
                        let v = read_bits(texel, p.at, p.bits);
                        (!may.contains(&v)).then(|| {
                            format!(
                                "component {p:?} is {v:#x}, not one of {may:#x?}, after clear {k}"
                            )
                        })
                    }),
                };
                if let Some(wrong) = wrong {
                    return Ok(Verdict::Fail(format!(
                        "{} level {level} layer {layer} texel {t:?}: {wrong}; {desc:?}, clears {clears:?}",
                        f.name
                    )));
                }
            }
        }
    }
    Ok(Verdict::Pass)
}

fn plane_place(f: &FormatDesc, p: Plane) -> Place {
    let (name, channel) = if p.aspect == VK_IMAGE_ASPECT_DEPTH_BIT {
        (ComponentName::D, 0)
    } else {
        (ComponentName::S, 1)
    };
    let number = f
        .components
        .iter()
        .find(|c| c.name == name)
        .map_or(NumericFormat::Uint, |c| c.numeric_format);
    Place {
        channel,
        number,
        at: 0,
        bits: (p.block * 8) as u32,
    }
}

fn check_plane(
    gpu: &Gpu,
    held: &Held,
    cleared: &[Vec<Option<usize>>],
    back: &[Buffer],
    place: Place,
    wants: &[Vec<u64>],
) -> Option<String> {
    for level in 0..held.desc.levels {
        let got = gpu.read(back[level as usize]);
        for layer in 0..held.desc.layers {
            for t in texels(level_extent(&held.desc, level)) {
                let at = held.at(level, layer, t);
                let texel = &got[at..at + held.block];
                let wrong = match cleared[level as usize][at / held.block] {
                    None => (texel != &held.levels[level as usize][at..at + held.block])
                        .then(|| format!("{:02x?} not as written", texel)),
                    Some(k) => {
                        let v = read_bits(texel, place.at, place.bits);
                        (!wants[k].contains(&v)).then(|| {
                            format!(
                                "component {place:?} is {v:#x}, not one of {:#x?}, after clear {k}",
                                wants[k]
                            )
                        })
                    }
                };
                if let Some(wrong) = wrong {
                    return Some(format!("level {level} layer {layer} texel {t:?}: {wrong}"));
                }
            }
        }
    }
    None
}

fn init_planes(
    s: &mut Seed,
    gpu: &mut Gpu,
    desc: ImageDesc,
    image: crate::vk::Image,
    ps: &[Plane],
    commands: &mut Vec<Command>,
) -> Result<Vec<Held>, String> {
    let mut held = Vec::new();
    for &p in ps {
        let mut h = Held::plane(desc, 0, p);
        for level in 0..desc.levels {
            let r = Region::whole(&desc, level);
            let bytes = fill(s, r.footprint(p.block), p);
            let from = gpu.buffer(bytes.len())?;
            gpu.write(from, &bytes);
            h.levels[level as usize].copy_from_slice(&bytes);
            commands.push(Command::ToImage {
                from,
                to: image,
                regions: vec![r.of(p.aspect)],
            });
        }
        held.push(h);
    }
    Ok(held)
}

fn depth_clears(
    gpu: &mut Gpu,
    seed: u64,
    f: &FormatDesc,
    desc: ImageDesc,
) -> Result<Verdict, String> {
    let mut s = Seed::new(seed);
    let ps = planes(f)?;
    let image = gpu
        .image(&desc)
        .map_err(|why| format!("{why}, making {desc:?}"))?;
    let mut commands = Vec::new();
    let held = init_planes(&mut s, gpu, desc, image, &ps, &mut commands)?;
    let mut cleared: Vec<Vec<Vec<Option<usize>>>> = held
        .iter()
        .map(|h| {
            h.levels
                .iter()
                .map(|l| vec![None; l.len() / h.block])
                .collect()
        })
        .collect();
    #[derive(Clone, Copy)]
    struct DepthClear {
        depth: f32,
        stencil: u32,
        aspect: VkImageAspectFlags,
    }
    impl core::fmt::Debug for DepthClear {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.debug_struct("DepthClear")
                .field("depth", &self.depth)
                .field("stencil", &self.stencil)
                .field("aspect", &self.aspect)
                .finish()
        }
    }
    let depths = [
        0.0f32,
        1.0,
        0.5,
        0.25,
        1e-3,
        0.999,
        s.below((1 << 24) + 1) as f32 / (1 << 24) as f32,
    ];
    let stencils = [0, 0xff, 1, 0x80, 0x1a5, s.word() & 0xff];
    let all = ps.iter().fold(0, |m, p| m | p.aspect);
    let aspects = match ps.len() {
        1 => vec![all],
        _ => vec![all, VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT],
    };
    let mut clears = Vec::new();
    let count = depths.len().min((desc.levels * desc.layers) as usize);
    for (k, &depth) in depths.iter().enumerate().take(count) {
        let stencil = stencils[k % stencils.len()];
        let aspect = aspects[k % aspects.len()];
        let range = nth_range(k, desc.levels, desc.layers, aspect);
        for (i, p) in ps.iter().enumerate() {
            if range.aspectMask & p.aspect != 0 {
                mark_cleared(&held[i], &mut cleared[i], &range, k);
            }
        }
        commands.push(Command::ClearDepth {
            image,
            depth,
            stencil,
            ranges: vec![range],
        });
        clears.push(DepthClear {
            depth,
            stencil,
            aspect: range.aspectMask,
        });
    }
    let mut back = Vec::new();
    for &p in &ps {
        let mut levels = Vec::new();
        for level in 0..desc.levels {
            let r = Region::whole(&desc, level);
            let to = gpu.buffer(r.footprint(p.block))?;
            commands.push(Command::ToBuffer {
                from: image,
                to,
                regions: vec![r.of(p.aspect)],
            });
            levels.push(to);
        }
        back.push(levels);
    }
    gpu.run(&commands)
        .map_err(|why| format!("{why}; {}, clears {clears:?}", f.name))?;
    for (i, &p) in ps.iter().enumerate() {
        let place = plane_place(f, p);
        let wants: Vec<Vec<u64>> = clears
            .iter()
            .map(|c| {
                let word = if p.aspect == VK_IMAGE_ASPECT_DEPTH_BIT {
                    c.depth.to_bits()
                } else {
                    c.stencil
                };
                allowed(&place, word)
            })
            .collect();
        if let Some(wrong) = check_plane(gpu, &held[i], &cleared[i], &back[i], place, &wants) {
            return Ok(Verdict::Fail(format!(
                "{} aspect {:#x} {wrong}; {desc:?}, clears {clears:?}",
                f.name, p.aspect
            )));
        }
    }
    Ok(Verdict::Pass)
}

#[cfg(test)]
mod tests {
    use stel_vk_defs::{
        VK_FORMAT_A2B10G10R10_UNORM_PACK32, VK_FORMAT_R5G6B5_UNORM_PACK16,
        VK_FORMAT_R8G8B8A8_SNORM, format_desc,
    };

    use super::*;

    #[test]
    fn packed_components_lie_from_the_top() {
        #[derive(Debug, PartialEq, Eq)]
        struct ChannelBits {
            channel: usize,
            at: u32,
            bits: u32,
        }
        let p = places(format_desc(VK_FORMAT_R5G6B5_UNORM_PACK16).unwrap());
        let got: Vec<ChannelBits> = p
            .iter()
            .map(|p| ChannelBits {
                channel: p.channel,
                at: p.at,
                bits: p.bits,
            })
            .collect();
        assert_eq!(
            got,
            [
                ChannelBits {
                    channel: 0,
                    at: 11,
                    bits: 5,
                },
                ChannelBits {
                    channel: 1,
                    at: 5,
                    bits: 6,
                },
                ChannelBits {
                    channel: 2,
                    at: 0,
                    bits: 5,
                },
            ]
        );
        let p = places(format_desc(VK_FORMAT_A2B10G10R10_UNORM_PACK32).unwrap());
        assert_eq!(p[0].channel, 3);
        assert_eq!((p[0].at, p[3].at), (30, 0));
        let two = FORMATS
            .iter()
            .find(|f| f.name == "VK_FORMAT_R10X6G10X6_UNORM_2PACK16");
        let p = places(two.unwrap());
        assert_eq!((p[0].at, p[1].at), (6, 22));
    }

    #[test]
    fn conversions_allow_what_the_specification_does() {
        let p = places(format_desc(VK_FORMAT_R8G8B8A8_SNORM).unwrap())[0];
        assert_eq!(allowed(&p, (-1.0f32).to_bits()), [0x81, 0x81]);
        assert_eq!(allowed(&p, 0.5f32.to_bits()), [63, 64]);
        let u = Place {
            channel: 0,
            number: NumericFormat::Unorm,
            at: 0,
            bits: 8,
        };
        assert_eq!(allowed(&u, 2.0f32.to_bits()), [255, 255]);
        assert_eq!(allowed(&u, 1e-3f32.to_bits()), [0, 1]);
        assert_eq!(f16_to_f32(0x3c00), 1.0);
        assert_eq!(f16_to_f32(0x0001), 2f32.powi(-24));
        assert_eq!(f32_to_f16_exact(f16_to_f32(0x8123)), 0x8123);
    }
}
