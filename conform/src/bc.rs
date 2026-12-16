//! BC images filled with blocks of each mode in turn, their other bits
//! drawn, read back through nearest
//! blits to RGBA32F and judged by the Khronos Data Format Specification
//! 1.3's decode (sections 18 to 20).

use stel_vk_defs::{
    Compression, FORMATS, FormatDesc, NumericFormat, VK_FORMAT_FEATURE_BLIT_DST_BIT,
    VK_FORMAT_FEATURE_BLIT_SRC_BIT, VK_FORMAT_R32G32B32A32_SFLOAT, VK_IMAGE_ASPECT_COLOR_BIT,
    VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_2D, VkFormat, VkImageBlit, VkImageSubresourceLayers,
    VkOffset3D,
};

use crate::clear::{f16_to_f32, read_bits};
use crate::image::{EACH, ONE, Region, fit, level_extent, named};
use crate::seed::Seed;
use crate::vk::{Command, Gpu, ImageDesc};
use crate::{Listed, Verdict};

const OUT: VkFormat = VK_FORMAT_R32G32B32A32_SFLOAT;

pub(crate) fn cases(gpu: &Gpu) -> Listed {
    let mut l = Listed::default();
    if gpu.features(OUT) & VK_FORMAT_FEATURE_BLIT_DST_BIT == 0 {
        l.unoffered("no blits to R32G32B32A32_SFLOAT".into());
        return l;
    }
    let bc = FORMATS
        .iter()
        .filter(|f| f.compressed == Some(Compression::Bc));
    for f in bc {
        if gpu.features(f.format) & VK_FORMAT_FEATURE_BLIT_SRC_BIT == 0 {
            l.unoffered(format!("{}: no blits", f.name));
            continue;
        }
        for shape in [ONE, EACH] {
            match fit(gpu, f, &shape) {
                Ok(d) => {
                    let name = named(f, &d);
                    let seed = crate::seed::hash(&name);
                    l.case(name, move |gpu| case(gpu, seed, f, d));
                }
                Err(why) => l.unoffered(format!("{}: {why}", f.name)),
            }
        }
    }
    l
}

fn case(gpu: &mut Gpu, seed: u64, f: &FormatDesc, desc: ImageDesc) -> Result<Verdict, String> {
    let mut s = Seed::new(seed);
    let image = gpu
        .image(&desc)
        .map_err(|why| format!("{why}, making {desc:?}"))?;
    let block = usize::from(f.block_size);
    let mut commands = Vec::new();
    let mut held = Vec::new();
    for level in 0..desc.levels {
        let r = Region::whole(&desc, level);
        let data = draw_blocks(&mut s, f, r.footprint(block));
        let from = gpu.buffer(data.len())?;
        gpu.write(from, &data);
        commands.push(Command::ToImage {
            from,
            to: image,
            regions: vec![r.vk()],
        });
        held.push(data);
    }
    let mut back = Vec::new();
    for level in 0..desc.levels {
        let [w, h, _] = level_extent(&desc, level);
        let out = ImageDesc {
            format: OUT,
            kind: VK_IMAGE_TYPE_2D,
            tiling: VK_IMAGE_TILING_OPTIMAL,
            extent: [w, h, 1],
            levels: 1,
            layers: desc.layers,
        };
        let to = gpu
            .image(&out)
            .map_err(|why| format!("{why}, making {out:?}"))?;
        let corners = [
            VkOffset3D { x: 0, y: 0, z: 0 },
            VkOffset3D {
                x: w as i32,
                y: h as i32,
                z: 1,
            },
        ];
        commands.push(Command::Blit {
            from: image,
            to,
            regions: vec![VkImageBlit {
                srcSubresource: layers(level, desc.layers),
                srcOffsets: corners,
                dstSubresource: layers(0, desc.layers),
                dstOffsets: corners,
            }],
        });
        let r = Region::whole(&out, 0);
        let buffer = gpu.buffer(r.footprint(16))?;
        commands.push(Command::ToBuffer {
            from: to,
            to: buffer,
            regions: vec![r.vk()],
        });
        back.push(buffer);
    }
    gpu.run(&commands)
        .map_err(|why| format!("{why}; {}, {desc:?}", f.name))?;
    for level in 0..desc.levels {
        let [w, h, _] = level_extent(&desc, level);
        let blocks = Region::whole(&desc, level);
        let got = gpu.read(back[level as usize]);
        for l in 0..desc.layers {
            for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                let at = blocks.byte(block, l, [x / 4, y / 4, 0]);
                let b = &held[level as usize][at..at + block];
                let want = allowed(f, b, (x % 4) as usize, (y % 4) as usize);
                let t = (((l * h + y) * w + x) * 16) as usize;
                let texel: [f32; 4] = core::array::from_fn(|c| {
                    let word = got[t + 4 * c..t + 4 * c + 4].try_into().unwrap_or([0; 4]);
                    f32::from_le_bytes(word)
                });
                let wrong = (0..4).any(|c| !(want[c].0 <= texel[c] && texel[c] <= want[c].1));
                if wrong {
                    return Ok(Verdict::Fail(format!(
                        "{} level {level} layer {l} texel ({x}, {y}) of block {:02x?}: \
                         read {texel:?}, allowed {want:?}; {desc:?}",
                        f.name, b
                    )));
                }
            }
        }
    }
    Ok(Verdict::Pass)
}

fn layers(level: u32, count: u32) -> VkImageSubresourceLayers {
    VkImageSubresourceLayers {
        aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
        mipLevel: level,
        baseArrayLayer: 0,
        layerCount: count,
    }
}

/// `n` bytes of blocks of `f`. BC6H and BC7 blocks take each mode in turn,
/// reserved ones among them, so a level of 18 blocks holds them all; BC4
/// and BC5 signed endpoints are never -128,
/// whose pairing with -127 the specification leaves undefined.
fn draw_blocks(s: &mut Seed, f: &FormatDesc, n: usize) -> Vec<u8> {
    let mut data = s.bytes(n);
    for (k, b) in data.chunks_mut(usize::from(f.block_size)).enumerate() {
        match f.class {
            "BC6H" => {
                const MODES: [u8; 18] = [
                    0, 1, 2, 3, 6, 7, 10, 11, 14, 15, 18, 22, 26, 30, 19, 23, 27, 31,
                ];
                let m = MODES[k % MODES.len()];
                b[0] = match m < 2 {
                    true => b[0] & !3 | m,
                    false => b[0] & !31 | m,
                };
            }
            "BC7" => {
                let m = (k % 9) as u32;
                b[0] = match m {
                    8 => 0,
                    _ => ((u32::from(b[0]) << (m + 1)) | 1 << m) as u8,
                };
            }
            "BC4" | "BC5" if signed(f) => {
                for e in b.chunks_mut(8).flat_map(|e| &mut e[..2]) {
                    if *e == 0x80 {
                        *e = 0x81;
                    }
                }
            }
            _ => {}
        }
    }
    data
}

fn signed(f: &FormatDesc) -> bool {
    matches!(
        f.components[0].numeric_format,
        NumericFormat::Snorm | NumericFormat::Sfloat
    )
}

/// The values texel (x, y) of block `b` may read as, channel by channel.
/// The data format specification gives the ideal decode and no bound on
/// the error; D3D11's functional specification (19.5.2) gives the one
/// hardware is built to. BC6H and BC7 are exact. Any other channel may be
/// off by an absolute error plus 3% of the distance between its endpoints,
/// as given or as widened to 8 bits; an endpoint or constant that is 0, 1
/// or -1 is exact. An sRGB channel is judged so, then converted to linear
/// within half a unit of 8 bits.
fn allowed(f: &FormatDesc, b: &[u8], x: usize, y: usize) -> [(f32, f32); 4] {
    let t = 4 * y + x;
    let srgb = f.components[0].numeric_format == NumericFormat::Srgb;
    let wide = if signed(f) {
        1.0 / 32767.0
    } else {
        1.0 / 65535.0
    };
    let one = (1.0, 0.0);
    let near = match f.class {
        "BC1_RGB" => {
            let [r, g, bl, _] = bc1(b, t, true);
            [r, g, bl, one]
        }
        "BC1_RGBA" => bc1(b, t, true),
        "BC2" => {
            let [r, g, bl, _] = bc1(&b[8..], t, false);
            let alpha = read_bits(b, 4 * t as u32, 4) as f64 / 15.0;
            [r, g, bl, pick(alpha, 1.0 / 255.0)]
        }
        "BC3" => {
            let [r, g, bl, _] = bc1(&b[8..], t, false);
            [r, g, bl, bc4(b, t, false, 1.0 / 255.0)]
        }
        "BC4" => [bc4(b, t, signed(f), wide), (0.0, 0.0), (0.0, 0.0), one],
        "BC5" => {
            let (r, g) = (bc4(b, t, signed(f), wide), bc4(&b[8..], t, signed(f), wide));
            [r, g, (0.0, 0.0), one]
        }
        "BC6H" => return bc6h(b, t, signed(f)).map(|v| (v, v)),
        _ => bc7(b, t).map(|v| (f64::from(v) / 255.0, 0.0)),
    };
    let floor = if signed(f) { -1.0 } else { 0.0 };
    core::array::from_fn(|c| {
        let (v, off) = near[c];
        let srgb = srgb && c < 3;
        let off = match srgb && v != 0.0 && v != 1.0 {
            true => off + 0.5 / 255.0,
            false => off,
        };
        let (lo, hi) = ((v - off).max(floor), (v + off).min(1.0));
        match srgb {
            true => (linear(lo) as f32, linear(hi) as f32),
            false => (lo as f32, hi as f32),
        }
    })
}

/// The sRGB EOTF (section 13.3).
fn linear(v: f64) -> f64 {
    match v <= 0.04045 {
        true => v / 12.92,
        false => ((v + 0.055) / 1.055).powf(2.4),
    }
}

/// A value given outright, which is exact if it is 0, 1 or -1.
fn pick(v: f64, off: f64) -> (f64, f64) {
    match [0.0, 1.0, -1.0].contains(&v) {
        true => (v, 0.0),
        false => (v, off),
    }
}

/// D3D11's bound on a texel's error, given its endpoints as decoded and as
/// widened to 8 bits.
fn bound(absolute: f64, ends: [f64; 2], widened: [f64; 2]) -> f64 {
    let apart = (ends[0] - ends[1])
        .abs()
        .max((widened[0] - widened[1]).abs());
    absolute + 0.03 * apart
}

/// BC1's colour block (section 18.1), each channel with its bound; BC2
/// and BC3 colour blocks always interpolate two colours between their
/// endpoints.
fn bc1(b: &[u8], t: usize, alone: bool) -> [(f64, f64); 4] {
    let c0 = read_bits(b, 0, 16);
    let c1 = read_bits(b, 16, 16);
    let fields = |c: u64| [(c >> 11, 5), (c >> 5 & 63, 6), (c & 31, 5)];
    let (f0, f1) = (fields(c0), fields(c1));
    let real = |(v, n): (u64, u32)| v as f64 / ((1 << n) - 1) as f64;
    let widened = |(v, n): (u64, u32)| (v << (8 - n) | v >> (2 * n - 8)) as f64 / 255.0;
    let mix = |w0: f64, w1: f64| {
        let channel = |k: usize| {
            let v = w0 * real(f0[k]) + w1 * real(f1[k]);
            let ends = [real(f0[k]), real(f1[k])];
            let off = bound(1.0 / 255.0, ends, [widened(f0[k]), widened(f1[k])]);
            if w0 == 0.0 || w1 == 0.0 {
                pick(v, off)
            } else {
                (v, off)
            }
        };
        [channel(0), channel(1), channel(2), (1.0, 0.0)]
    };
    match (read_bits(b, 32 + 2 * t as u32, 2), c0 > c1 || !alone) {
        (0, _) => mix(1.0, 0.0),
        (1, _) => mix(0.0, 1.0),
        (2, true) => mix(2.0 / 3.0, 1.0 / 3.0),
        (3, true) => mix(1.0 / 3.0, 2.0 / 3.0),
        (2, false) => mix(0.5, 0.5),
        _ => [(0.0, 0.0); 4],
    }
}

/// BC4's channel block (section 19.1), with its bound.
fn bc4(b: &[u8], t: usize, signed: bool, absolute: f64) -> (f64, f64) {
    let end = |k: u32| {
        let v = read_bits(b, 8 * k, 8) as u8;
        match signed {
            true => f64::from(v as i8) / 127.0,
            false => f64::from(v) / 255.0,
        }
    };
    let (r0, r1) = (end(0), end(1));
    let off = bound(absolute, [r0, r1], [r0, r1]);
    let code = read_bits(b, 16 + 3 * t as u32, 3) as u32;
    let lerp = |w1: u32, d: u32| (f64::from(d - w1) * r0 + f64::from(w1) * r1) / f64::from(d);
    match (code, r0 > r1) {
        (0, _) => pick(r0, off),
        (1, _) => pick(r1, off),
        (c, true) => (lerp(c - 1, 7), off),
        (6, false) => (if signed { -1.0 } else { 0.0 }, 0.0),
        (7, false) => (1.0, 0.0),
        (c, false) => (lerp(c - 1, 5), off),
    }
}

/// The weights of 2-, 3- and 4-bit indices, in 64ths (table 114).
fn weight(bits: u32, index: u32) -> i32 {
    let w: &[i32] = match bits {
        2 => &[0, 21, 43, 64],
        3 => &[0, 9, 18, 27, 37, 46, 55, 64],
        _ => &[0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64],
    };
    w[index as usize]
}

fn interpolate(e0: i32, e1: i32, bits: u32, index: u32) -> i32 {
    let w = weight(bits, index);
    ((64 - w) * e0 + w * e1 + 32) >> 6
}

/// The subset each texel of a block is in (tables 115 and 116, by row).
fn subsets(n: u32, partition: usize) -> [u8; 16] {
    let digits = match n {
        1 => "0000000000000000",
        2 => PARTITIONS_2[partition],
        _ => PARTITIONS_3[partition],
    };
    core::array::from_fn(|t| digits.as_bytes()[t] - b'0')
}

/// The texel of each subset whose index is a bit short: the first of the
/// block, then tables 117 to 119.
fn anchors(n: u32, partition: usize) -> [usize; 3] {
    match n {
        1 => [0, 16, 16],
        2 => [0, ANCHORS_2[partition], 16],
        _ => [0, ANCHORS_3_2[partition], ANCHORS_3_3[partition]],
    }
}

/// Each texel's index of `bits` bits, from bit `at` of the block, anchors
/// a bit short.
fn indices(b: &[u8], mut at: u32, bits: u32, n: u32, partition: usize) -> [u32; 16] {
    let short = anchors(n, partition);
    core::array::from_fn(|t| {
        let width = bits - u32::from(short.contains(&t));
        at += width;
        read_bits(b, at - width, width) as u32
    })
}

/// BC7 (section 20.1, table 109): its mode's subsets, partition bits,
/// rotation bits, index selection bits, colour and alpha bits, p-bits per
/// endpoint and per subset, and primary and secondary index bits.
fn bc7(b: &[u8], t: usize) -> [u8; 4] {
    const MODES: [[u32; 10]; 8] = [
        [3, 4, 0, 0, 4, 0, 1, 0, 3, 0],
        [2, 6, 0, 0, 6, 0, 0, 1, 3, 0],
        [3, 6, 0, 0, 5, 0, 0, 0, 2, 0],
        [2, 6, 0, 0, 7, 0, 1, 0, 2, 0],
        [1, 0, 2, 1, 5, 6, 0, 0, 2, 3],
        [1, 0, 2, 0, 7, 8, 0, 0, 2, 2],
        [1, 0, 0, 0, 7, 7, 1, 0, 4, 0],
        [2, 6, 0, 0, 5, 5, 1, 0, 2, 0],
    ];
    if b[0] == 0 {
        return [0; 4];
    }
    let mode = b[0].trailing_zeros();
    let [n, pb, rb, isb, cb, ab, epb, spb, ib, ib2] = MODES[mode as usize];
    let mut at = mode + 1;
    let mut take = |w: u32| {
        at += w;
        read_bits(b, at - w, w) as u32
    };
    let partition = take(pb) as usize;
    let rotation = take(rb);
    let selection = take(isb);
    let ends = 2 * n as usize;
    let mut e = [[0u32; 4]; 6];
    for c in 0..4 {
        for end in &mut e[..ends] {
            end[c] = take(if c < 3 { cb } else { ab });
        }
    }
    let mut p = [0u32; 6];
    for pk in &mut p[..ends] {
        *pk = take(epb);
    }
    for k in 0..n as usize {
        let shared = take(spb);
        p[2 * k] |= shared;
        p[2 * k + 1] |= shared;
    }
    let primary = indices(b, at, ib, n, partition);
    let secondary = (ib2 != 0).then(|| indices(b, at + 16 * ib - n, ib2, 1, 0));
    let subset = usize::from(subsets(n, partition)[t]);
    let pbit = (epb | spb).min(1);
    let mut out = [255i32; 4];
    for (c, o) in out.iter_mut().enumerate() {
        let bits = if c < 3 { cb } else { ab };
        if bits == 0 {
            continue;
        }
        let byte = |k: usize| {
            let width = bits + pbit;
            let v = (e[k][c] << pbit | p[k] & pbit) << (8 - width);
            (v | v >> width) as i32
        };
        let alpha = c == 3;
        let (index, w) = match secondary {
            Some(s) if alpha != (selection == 1) => (s[t], ib2),
            _ => (primary[t], ib),
        };
        *o = interpolate(byte(2 * subset), byte(2 * subset + 1), w, index);
    }
    if rotation != 0 {
        out.swap(3, rotation as usize - 1);
    }
    out.map(|v| v as u8)
}

/// A BC6H mode (tables 121 and 122): the mode, whether endpoints past
/// the first are offsets from it, the endpoint bits, the offset bits of R,
/// G and B, and its fields from bit 2 or 5 on, as the table writes them.
/// `x[a:b]` lays the next bits into bits b to a of x, the first in b.
#[derive(Clone, Copy)]
struct Mode6 {
    mode: u32,
    transformed: bool,
    epb: u32,
    delta: [u32; 3],
    fields: &'static str,
}

const MODES_6: [Mode6; 14] = [
    Mode6 {
        mode: 0,
        transformed: true,
        epb: 10,
        delta: [5, 5, 5],
        fields: "g2[4] b2[4] b3[4] r0[9:0] g0[9:0] b0[9:0] r1[4:0] g3[4] g2[3:0] g1[4:0] b3[0] g3[3:0] b1[4:0] b3[1] b2[3:0] r2[4:0] b3[2] r3[4:0] b3[3] d[4:0]",
    },
    Mode6 {
        mode: 1,
        transformed: true,
        epb: 7,
        delta: [6, 6, 6],
        fields: "g2[5] g3[4] g3[5] r0[6:0] b3[0] b3[1] b2[4] g0[6:0] b2[5] b3[2] g2[4] b0[6:0] b3[3] b3[5] b3[4] r1[5:0] g2[3:0] g1[5:0] g3[3:0] b1[5:0] b2[3:0] r2[5:0] r3[5:0] d[4:0]",
    },
    Mode6 {
        mode: 2,
        transformed: true,
        epb: 11,
        delta: [5, 4, 4],
        fields: "r0[9:0] g0[9:0] b0[9:0] r1[4:0] r0[10] g2[3:0] g1[3:0] g0[10] b3[0] g3[3:0] b1[3:0] b0[10] b3[1] b2[3:0] r2[4:0] b3[2] r3[4:0] b3[3] d[4:0]",
    },
    Mode6 {
        mode: 6,
        transformed: true,
        epb: 11,
        delta: [4, 5, 4],
        fields: "r0[9:0] g0[9:0] b0[9:0] r1[3:0] r0[10] g3[4] g2[3:0] g1[4:0] g0[10] g3[3:0] b1[3:0] b0[10] b3[1] b2[3:0] r2[3:0] b3[0] b3[2] r3[3:0] g2[4] b3[3] d[4:0]",
    },
    Mode6 {
        mode: 10,
        transformed: true,
        epb: 11,
        delta: [4, 4, 5],
        fields: "r0[9:0] g0[9:0] b0[9:0] r1[3:0] r0[10] b2[4] g2[3:0] g1[3:0] g0[10] b3[0] g3[3:0] b1[4:0] b0[10] b2[3:0] r2[3:0] b3[1] b3[2] r3[3:0] b3[4] b3[3] d[4:0]",
    },
    Mode6 {
        mode: 14,
        transformed: true,
        epb: 9,
        delta: [5, 5, 5],
        fields: "r0[8:0] b2[4] g0[8:0] g2[4] b0[8:0] b3[4] r1[4:0] g3[4] g2[3:0] g1[4:0] b3[0] g3[3:0] b1[4:0] b3[1] b2[3:0] r2[4:0] b3[2] r3[4:0] b3[3] d[4:0]",
    },
    Mode6 {
        mode: 18,
        transformed: true,
        epb: 8,
        delta: [6, 5, 5],
        fields: "r0[7:0] g3[4] b2[4] g0[7:0] b3[2] g2[4] b0[7:0] b3[3] b3[4] r1[5:0] g2[3:0] g1[4:0] b3[0] g3[3:0] b1[4:0] b3[1] b2[3:0] r2[5:0] r3[5:0] d[4:0]",
    },
    Mode6 {
        mode: 22,
        transformed: true,
        epb: 8,
        delta: [5, 6, 5],
        fields: "r0[7:0] b3[0] b2[4] g0[7:0] g2[5] g2[4] b0[7:0] g3[5] b3[4] r1[4:0] g3[4] g2[3:0] g1[5:0] g3[3:0] b1[4:0] b3[1] b2[3:0] r2[4:0] b3[2] r3[4:0] b3[3] d[4:0]",
    },
    Mode6 {
        mode: 26,
        transformed: true,
        epb: 8,
        delta: [5, 5, 6],
        fields: "r0[7:0] b3[1] b2[4] g0[7:0] b2[5] g2[4] b0[7:0] b3[5] b3[4] r1[4:0] g3[4] g2[3:0] g1[4:0] b3[0] g3[3:0] b1[5:0] b2[3:0] r2[4:0] b3[2] r3[4:0] b3[3] d[4:0]",
    },
    Mode6 {
        mode: 30,
        transformed: false,
        epb: 6,
        delta: [6, 6, 6],
        fields: "r0[5:0] g3[4] b3[0] b3[1] b2[4] g0[5:0] g2[5] b2[5] b3[2] g2[4] b0[5:0] g3[5] b3[3] b3[5] b3[4] r1[5:0] g2[3:0] g1[5:0] g3[3:0] b1[5:0] b2[3:0] r2[5:0] r3[5:0] d[4:0]",
    },
    Mode6 {
        mode: 3,
        transformed: false,
        epb: 10,
        delta: [10, 10, 10],
        fields: "r0[9:0] g0[9:0] b0[9:0] r1[9:0] g1[9:0] b1[9:0]",
    },
    Mode6 {
        mode: 7,
        transformed: true,
        epb: 11,
        delta: [9, 9, 9],
        fields: "r0[9:0] g0[9:0] b0[9:0] r1[8:0] r0[10] g1[8:0] g0[10] b1[8:0] b0[10]",
    },
    Mode6 {
        mode: 11,
        transformed: true,
        epb: 12,
        delta: [8, 8, 8],
        fields: "r0[9:0] g0[9:0] b0[9:0] r1[7:0] r0[10:11] g1[7:0] g0[10:11] b1[7:0] b0[10:11]",
    },
    Mode6 {
        mode: 15,
        transformed: true,
        epb: 16,
        delta: [4, 4, 4],
        fields: "r0[9:0] g0[9:0] b0[9:0] r1[3:0] r0[10:15] g1[3:0] g0[10:15] b1[3:0] b0[10:15]",
    },
];

/// BC6H (section 20.2), as RGBA with alpha one; a reserved mode reads as
/// (0, 0, 0, 1).
fn bc6h(b: &[u8], t: usize, signed: bool) -> [f32; 4] {
    let low = read_bits(b, 0, 2) as u32;
    let (mode, mut at) = match low < 2 {
        true => (low, 2),
        false => (read_bits(b, 0, 5) as u32, 5),
    };
    let Some(&Mode6 {
        transformed,
        epb,
        delta,
        fields,
        ..
    }) = MODES_6.iter().find(|m| m.mode == mode)
    else {
        return [0.0, 0.0, 0.0, 1.0];
    };
    // Endpoints r0 g0 b0 r1 ... b3, then the partition d.
    let mut v = [0i32; 13];
    for field in fields.split(' ') {
        let (name, range) = field.split_once('[').unwrap_or_default();
        let range = range.trim_end_matches(']');
        let (hi, lo) = range.split_once(':').unwrap_or((range, range));
        let (hi, lo): (i32, i32) = (hi.parse().unwrap_or(0), lo.parse().unwrap_or(0));
        let slot = match name.as_bytes() {
            [b'd'] => 12,
            [c, k] => 3 * usize::from(k - b'0') + "rgb".bytes().position(|x| x == *c).unwrap_or(0),
            _ => 0,
        };
        let step = (hi - lo).signum();
        let mut bit = lo;
        loop {
            v[slot] |= (read_bits(b, at, 1) as i32) << bit;
            at += 1;
            if bit == hi {
                break;
            }
            bit += step;
        }
    }
    let n = if mode < 2 || mode & 3 == 2 { 2 } else { 1 };
    let extend = |x: i32, bits: u32| x << (32 - bits) >> (32 - bits);
    let mut e = [[0i32; 3]; 4];
    for k in 0..2 * n as usize {
        for c in 0..3 {
            let raw = v[3 * k + c];
            e[k][c] = if k == 0 || !transformed {
                if signed { extend(raw, epb) } else { raw }
            } else {
                let sum = (v[c] + extend(raw, delta[c])) & ((1 << epb) - 1);
                if signed { extend(sum, epb) } else { sum }
            };
        }
    }
    let partition = v[12] as usize;
    let bits = if n == 2 { 3 } else { 4 };
    let index = indices(b, if n == 2 { 82 } else { 65 }, bits, n, partition)[t];
    let subset = usize::from(subsets(n, partition)[t]);
    let mut out = [0.0, 0.0, 0.0, 1.0];
    for c in 0..3 {
        let [a, z] = [0, 1].map(|k| unquantize(e[2 * subset + k][c], epb, signed));
        let i = interpolate(a, z, bits, index);
        let half = match (signed, i < 0) {
            (false, _) => (i * 31) >> 6,
            (true, false) => (i * 31) >> 5,
            (true, true) => ((-i * 31) >> 5) | 0x8000,
        };
        out[c] = f16_to_f32(half as u16);
    }
    out
}

fn unquantize(x: i32, bits: u32, signed: bool) -> i32 {
    let scale = |m: i32| ((m << 15) + 0x4000) >> (bits - 1);
    match signed {
        false if bits >= 15 || x == 0 => x,
        false if x == (1 << bits) - 1 => 0xffff,
        false => scale(x),
        true if bits >= 16 => x,
        true => {
            let m = x.abs();
            let u = match m {
                0 => 0,
                _ if m >= (1 << (bits - 1)) - 1 => 0x7fff,
                _ => scale(m),
            };
            if x < 0 { -u } else { u }
        }
    }
}

#[rustfmt::skip]
const PARTITIONS_2: [&str; 64] = [
    "0011001100110011", "0001000100010001", "0111011101110111", "0001001100110111",
    "0000000100010011", "0011011101111111", "0001001101111111", "0000000100110111",
    "0000000000010011", "0011011111111111", "0000000101111111", "0000000000010111",
    "0001011111111111", "0000000011111111", "0000111111111111", "0000000000001111",
    "0000100011101111", "0111000100000000", "0000000010001110", "0111001100010000",
    "0011000100000000", "0000100011001110", "0000000010001100", "0111001100110001",
    "0011000100010000", "0000100010001100", "0110011001100110", "0011011001101100",
    "0001011111101000", "0000111111110000", "0111000110001110", "0011100110011100",
    "0101010101010101", "0000111100001111", "0101101001011010", "0011001111001100",
    "0011110000111100", "0101010110101010", "0110100101101001", "0101101010100101",
    "0111001111001110", "0001001111001000", "0011001001001100", "0011101111011100",
    "0110100110010110", "0011110011000011", "0110011010011001", "0000011001100000",
    "0100111001000000", "0010011100100000", "0000001001110010", "0000010011100100",
    "0110110010010011", "0011011011001001", "0110001110011100", "0011100111000110",
    "0110110011001001", "0110001100111001", "0111111010000001", "0001100011100111",
    "0000111100110011", "0011001111110000", "0010001011101110", "0100010001110111",
];

#[rustfmt::skip]
const PARTITIONS_3: [&str; 64] = [
    "0011001102212222", "0001001122112221", "0000200122112211", "0222002200110111",
    "0000000011221122", "0011001100220022", "0022002211111111", "0011001122112211",
    "0000000011112222", "0000111111112222", "0000111122222222", "0012001200120012",
    "0112011201120112", "0122012201220122", "0011011211221222", "0011200122002220",
    "0001001101121122", "0111001120012200", "0000112211221122", "0022002200221111",
    "0111011102220222", "0001000122212221", "0000001101220122", "0000110022102210",
    "0122012200110000", "0012001211222222", "0110122112210110", "0000011012211221",
    "0022110211020022", "0110011020022222", "0011012201220011", "0000200022112221",
    "0000000211221222", "0222002200120011", "0011001200220222", "0120012001200120",
    "0000111122220000", "0120120120120120", "0120201212010120", "0011220011220011",
    "0011112222000011", "0101010122222222", "0000000021212121", "0022112200221122",
    "0022001100220011", "0220122102201221", "0101222222220101", "0000212121212121",
    "0101010101012222", "0222011102220111", "0002111200021112", "0000211221122112",
    "0222011101110222", "0002111211120002", "0110011001102222", "0000000021122112",
    "0110011022222222", "0022001100110022", "0022112211220022", "0000000000002112",
    "0002000100020001", "0222122202221222", "0101222222222222", "0111201122012220",
];

#[rustfmt::skip]
const ANCHORS_2: [usize; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
    15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2,
    15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6,
    6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15,
];

#[rustfmt::skip]
const ANCHORS_3_2: [usize; 64] = [
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3,
    3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5, 15, 15,
    8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15,
    3, 15, 5, 5, 5, 8, 5, 10, 5, 10, 8, 13, 15, 12, 3, 3,
];

#[rustfmt::skip]
const ANCHORS_3_3: [usize; 64] = [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8,
    15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6, 10, 15, 15, 10, 8,
    15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8,
    15, 3, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];
