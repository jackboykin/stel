//! Images as the texture unit sees them: the image descriptor (T#), the
//! sampler descriptor (S#), texel formats and filtering.
//!
//! Descriptor fields are AMD's gfx12 resource database as stel-core extracts
//! it (`v12_0_rsrc_defs`); format numbers are its `GFX11_FORMAT` enumeration
//! (mesa's `gfx12-rsrc.json`). A texel is where the descriptor's surface
//! has it: the layout the card derives from the base level's size, the
//! level count, the texel's size and the swizzle mode, as stel-core states
//! it (`v12_0_surface`), so an image the driver made and one the simulator
//! places are reached the same way. Conversions and filtering are the
//! Vulkan specification's
//! (fundamentals, "Fixed-Point Data Conversions"; textures, "Unnormalized
//! Texel Coordinate Operations" and "Texel Filtering").

use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};
use core::ops::Range;

use stel_core::gc::v12_0_cb_defs::{ADDR3_64KB_2D, ADDR3_LINEAR};
use stel_core::gc::v12_0_surface::{Dim, Layout, Surface, Tiling, layout};
use stel_core::gc::{v12_0_regs as r, v12_0_rsrc_defs as d};
use stel_core::reg::Field;

use crate::bc::Bc;
use crate::{SimError, math};

fn unsupported(m: String) -> SimError {
    SimError::Unsupported(m)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Number {
    Uint,
    Sint,
    Unorm,
    Snorm,
    Uscaled,
    Sscaled,
    Float,
    Srgb,
    Shared,
}

/// A texel format, or a compressed one whose elements are blocks of 4x4
/// texels. Channels go from the lowest bit up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Format {
    pub channels: usize,
    bits: [u32; 4],
    pub number: Number,
    bc: Option<Bc>,
}

const NUMBERS: [Number; 9] = [
    Number::Unorm,
    Number::Snorm,
    Number::Uscaled,
    Number::Sscaled,
    Number::Uint,
    Number::Sint,
    Number::Float,
    Number::Srgb,
    Number::Shared,
];

/// Formats in a row, alike but for their numbers, which are as in `NUMBERS`.
struct Run {
    first: u32,
    bits: [u32; 4],
    numbers: Range<usize>,
}

const fn run(first: u32, bits: [u32; 4], numbers: Range<usize>) -> Run {
    Run {
        first,
        bits,
        numbers,
    }
}

const FORMATS: [Run; 20] = [
    run(d::GFX11_FORMAT_8_UNORM, [8, 0, 0, 0], 0..6),
    run(d::GFX11_FORMAT_16_UNORM, [16, 0, 0, 0], 0..7),
    run(d::GFX11_FORMAT_8_8_UNORM, [8, 8, 0, 0], 0..6),
    run(d::GFX11_FORMAT_32_UINT, [32, 0, 0, 0], 4..7),
    run(d::GFX11_FORMAT_16_16_UNORM, [16, 16, 0, 0], 0..7),
    run(d::GFX11_FORMAT_10_11_11_FLOAT, [11, 11, 10, 0], 6..7),
    run(d::GFX11_FORMAT_2_10_10_10_UNORM, [10, 10, 10, 2], 0..6),
    run(d::GFX11_FORMAT_8_8_8_8_UNORM, [8; 4], 0..6),
    run(d::GFX11_FORMAT_32_32_UINT, [32, 32, 0, 0], 4..7),
    run(d::GFX11_FORMAT_16_16_16_16_UNORM, [16; 4], 0..7),
    run(d::GFX11_FORMAT_32_32_32_UINT, [32, 32, 32, 0], 4..7),
    run(d::GFX11_FORMAT_32_32_32_32_UINT, [32; 4], 4..7),
    run(d::GFX11_FORMAT_8_SRGB, [8, 0, 0, 0], 7..8),
    run(d::GFX11_FORMAT_8_8_SRGB, [8, 8, 0, 0], 7..8),
    run(d::GFX11_FORMAT_8_8_8_8_SRGB, [8; 4], 7..8),
    run(d::GFX11_FORMAT_5_9_9_9_FLOAT, [9, 9, 9, 5], 8..9),
    run(d::GFX11_FORMAT_5_6_5_UNORM, [5, 6, 5, 0], 0..1),
    run(d::GFX11_FORMAT_1_5_5_5_UNORM, [5, 5, 5, 1], 0..1),
    run(d::GFX11_FORMAT_5_5_5_1_UNORM, [1, 5, 5, 5], 0..1),
    run(d::GFX11_FORMAT_4_4_4_4_UNORM, [4; 4], 0..1),
];

/// Whether `a` passes against `b`. `SQ_TEX_DEPTH_COMPARE_*` and `FRAG_*`
/// number the comparisons alike.
pub(crate) fn compares(op: u32, a: f64, b: f64) -> bool {
    match op {
        r::SQ_TEX_DEPTH_COMPARE_NEVER => false,
        r::SQ_TEX_DEPTH_COMPARE_LESS => a < b,
        r::SQ_TEX_DEPTH_COMPARE_EQUAL => a == b,
        r::SQ_TEX_DEPTH_COMPARE_LESSEQUAL => a <= b,
        r::SQ_TEX_DEPTH_COMPARE_GREATER => a > b,
        r::SQ_TEX_DEPTH_COMPARE_NOTEQUAL => a != b,
        r::SQ_TEX_DEPTH_COMPARE_GREATEREQUAL => a >= b,
        _ => true,
    }
}

pub(crate) fn tiling(mode: u32) -> Result<Tiling, SimError> {
    match mode {
        ADDR3_LINEAR => Ok(Tiling::Linear),
        ADDR3_64KB_2D => Ok(Tiling::Swizzle64K2d),
        m => Err(unsupported(format!("swizzle mode {m}"))),
    }
}

impl Format {
    pub(crate) fn packed(bits: [u32; 4], number: Number) -> Self {
        Self {
            channels: bits.iter().filter(|&&b| b > 0).count(),
            bits,
            number,
            bc: None,
        }
    }

    fn of(code: u32) -> Result<Format, SimError> {
        let bc = match code {
            d::GFX11_FORMAT_BC1_UNORM => Some(Bc::One(false)),
            d::GFX11_FORMAT_BC1_SRGB => Some(Bc::One(true)),
            d::GFX11_FORMAT_BC2_UNORM => Some(Bc::Two(false)),
            d::GFX11_FORMAT_BC2_SRGB => Some(Bc::Two(true)),
            d::GFX11_FORMAT_BC3_UNORM => Some(Bc::Three(false)),
            d::GFX11_FORMAT_BC3_SRGB => Some(Bc::Three(true)),
            d::GFX11_FORMAT_BC4_UNORM => Some(Bc::Four(false)),
            d::GFX11_FORMAT_BC4_SNORM => Some(Bc::Four(true)),
            d::GFX11_FORMAT_BC5_UNORM => Some(Bc::Five(false)),
            d::GFX11_FORMAT_BC5_SNORM => Some(Bc::Five(true)),
            d::GFX11_FORMAT_BC6_UFLOAT => Some(Bc::Six(false)),
            d::GFX11_FORMAT_BC6_SFLOAT => Some(Bc::Six(true)),
            d::GFX11_FORMAT_BC7_UNORM => Some(Bc::Seven(false)),
            d::GFX11_FORMAT_BC7_SRGB => Some(Bc::Seven(true)),
            _ => None,
        };
        if let Some(bc) = bc {
            let number = match bc {
                Bc::Six(_) => Number::Float,
                Bc::Four(true) | Bc::Five(true) => Number::Snorm,
                _ => Number::Unorm,
            };
            let bc = Some(bc);
            return Ok(Format {
                channels: 4,
                bits: [32; 4],
                number,
                bc,
            });
        }
        let of = |r: &Run| {
            let at = r.numbers.start + code.checked_sub(r.first)? as usize;
            (r.numbers.contains(&at)).then(|| Self::packed(r.bits, NUMBERS[at]))
        };
        (FORMATS.iter().find_map(of)).ok_or_else(|| unsupported(format!("image format {code}")))
    }

    /// Texels along x and y an element spans.
    fn block(self) -> u32 {
        if self.bc.is_some() { 4 } else { 1 }
    }

    pub(crate) fn bytes(self) -> usize {
        match self.bc {
            Some(bc) => bc.bytes(),
            None => self.bits.iter().take(self.channels).sum::<u32>() as usize / 8,
        }
    }

    pub(crate) fn is_integer(self) -> bool {
        matches!(self.number, Number::Uint | Number::Sint)
    }

    fn one(self) -> u32 {
        if self.is_integer() { 1 } else { 1f32.to_bits() }
    }

    fn through(self, sel: [u32; 4], c: [u32; 4]) -> [u32; 4] {
        sel.map(|s| match s {
            r::SQ_SEL_0 => 0,
            r::SQ_SEL_1 => self.one(),
            s => c[(s - r::SQ_SEL_X) as usize],
        })
    }

    fn most(bits: u32) -> f32 {
        ((1u64 << bits) - 1) as f32
    }

    fn read(self, k: usize, v: u32) -> u32 {
        let bits = self.bits[k];
        let signed = ((v << (32 - bits)) as i32) >> (32 - bits);
        match self.number {
            Number::Uint => v,
            Number::Sint => signed as u32,
            Number::Uscaled => (v as f32).to_bits(),
            Number::Sscaled => (signed as f32).to_bits(),
            Number::Srgb if k < 3 => linear_of(v as f32 / 255.0).to_bits(),
            Number::Unorm | Number::Srgb => (v as f32 / Self::most(bits)).to_bits(),
            Number::Snorm => (signed as f32 / Self::most(bits - 1)).max(-1.0).to_bits(),
            // 10 and 11 bits are halves with no sign and a shorter fraction.
            Number::Float | Number::Shared => match bits {
                32 => v,
                16 => math::f32_of_f16(v as u16).to_bits(),
                n => math::f32_of_f16((v << (15 - n)) as u16).to_bits(),
            },
        }
    }

    /// The texel at (x, y) of the element `b`.
    pub(crate) fn decode(self, b: &[u8], x: u32, y: u32) -> [u32; 4] {
        if let Some(bc) = self.bc {
            return bc
                .texel(b, (x % 4) as usize, (y % 4) as usize)
                .map(f32::to_bits);
        }
        let mut word = [0; 16];
        word[..b.len()].copy_from_slice(b);
        let mut word = u128::from_le_bytes(word);
        let mut take = |bits: u32| {
            let v = word as u32 & (u32::MAX >> (32 - bits));
            word >>= bits;
            v
        };
        let mut c = [0, 0, 0, self.one()];
        if self.number == Number::Shared {
            let [r, g, b, e] = [9, 9, 9, 5].map(&mut take);
            let scale = |v: u32| math::ldexp_f32(v as f32, e as i32 - 24).to_bits();
            return [scale(r), scale(g), scale(b), c[3]];
        }
        for (k, ch) in c.iter_mut().enumerate().take(self.channels) {
            *ch = self.read(k, take(self.bits[k]));
        }
        c
    }

    fn write(self, k: usize, ch: u32) -> u32 {
        let (bits, f) = (self.bits[k], f32::from_bits(ch));
        let scaled = |f: f32, lowest: f32, bits: u32| {
            math::round_ties_even_f32(f.clamp(lowest, 1.0) * Self::most(bits))
        };
        match self.number {
            Number::Srgb if k < 3 => scaled(srgb_of(f.clamp(0.0, 1.0)), 0.0, bits) as u32,
            Number::Unorm | Number::Srgb => scaled(f, 0.0, bits) as u32,
            Number::Snorm => scaled(f, -1.0, bits - 1) as i32 as u32,
            Number::Float if bits == 16 => u32::from(math::f16_of_f32(f)),
            Number::Float if bits < 16 => u32::from(math::f16_of_f32(f.max(0.0)) >> (15 - bits)),
            Number::Uint => ch.min(u32::MAX >> (32 - bits)),
            Number::Sint => {
                let most = i32::MAX >> (32 - bits);
                (ch as i32).clamp(!most, most) as u32
            }
            _ => ch,
        }
    }

    /// The bytes of a texel whose channels are `c`, each clamped to what its
    /// bits hold: a normalized channel rounds `c` times its largest value to
    /// nearest (the spec leaves ties open; they go to even), and a half is
    /// the nearest to the float.
    pub(crate) fn encode(self, c: [u32; 4], out: &mut [u8]) {
        if self.number == Number::Shared {
            let texel = shared_exponent([c[0], c[1], c[2]].map(f32::from_bits));
            return out.copy_from_slice(&texel.to_le_bytes());
        }
        let (mut word, mut at) = (0u128, 0);
        for (k, &ch) in c.iter().enumerate().take(self.channels) {
            let v = self.write(k, ch) & (u32::MAX >> (32 - self.bits[k]));
            word |= u128::from(v) << at;
            at += self.bits[k];
        }
        out.copy_from_slice(&word.to_le_bytes()[..out.len()]);
    }
}

/// `E5B9G9R9`: the least exponent under which the greatest channel fits in
/// nine bits once it is rounded.
fn shared_exponent(c: [f32; 3]) -> u32 {
    const MOST: f32 = 65408.0;
    let c = c.map(|c| c.clamp(0.0, MOST));
    let mantissa = |c: f32, exponent: u32| {
        let scale = f64::from(f32::from_bits((127 + 24 - exponent) << 23));
        math::floor_f64(f64::from(c) * scale + 0.5) as u32
    };
    let greatest = c[0].max(c[1]).max(c[2]);
    let exponent = (greatest.to_bits() >> 23).saturating_sub(127 - 16);
    let exponent = exponent + u32::from(mantissa(greatest, exponent) == 1 << 9);
    let [r, g, b] = c.map(|c| mantissa(c, exponent));
    r | g << 9 | b << 18 | exponent << 27
}

fn power(x: f32, by: f64) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    math::exp2_f64(math::log2_f64(f64::from(x)) * by) as f32
}

fn linear_of(c: f32) -> f32 {
    match c <= 0.04045 {
        true => c / 12.92,
        false => power((c + 0.055) / 1.055, 2.4),
    }
}

fn srgb_of(c: f32) -> f32 {
    match c <= 0.003_130_8 {
        true => c * 12.92,
        false => 1.055 * power(c, 1.0 / 2.4) - 0.055,
    }
}

pub(crate) struct Tsharp {
    va: u64,
    format: Format,
    layout: Layout,
    level: u32,
    shown: u32,
    deep: bool,
    width: u32,
    height: u32,
    samples: u32,
    /// coordinate, whatever the instruction's dimension.
    array: bool,
    pub cube: bool,
    base_layer: u32,
    layers: u32,
    sel: [u32; 4],
    /// Which component of the border colour each channel takes.
    border: [usize; 4],
}

#[derive(Clone, Copy)]
pub(crate) struct Typed {
    pub format: Format,
    pub sel: [u32; 4],
}

impl Typed {
    pub(crate) fn parse(w: u32) -> Result<Typed, SimError> {
        let sel = [0, 3, 6, 9].map(|at| w >> at & 7);
        if let Some(s) = sel.iter().find(|s| matches!(s, 2 | 3)) {
            return Err(unsupported(format!("buffer swizzle selector {s}")));
        }
        let format = Format::of(w >> 12 & 0x3f)?;
        Ok(Typed { format, sel })
    }

    pub(crate) fn load(self, element: &[u8]) -> [u32; 4] {
        self.format
            .through(self.sel, self.format.decode(element, 0, 0))
    }

    pub(crate) fn store(self, c: [u32; 4], element: &mut [u8]) {
        self.format.encode(swizzled_back(self.sel, c), element);
    }
}

fn swizzled_back(sel: [u32; 4], c: [u32; 4]) -> [u32; 4] {
    [0, 1, 2, 3].map(|k| {
        let read_as = sel.iter().position(|&s| s == r::SQ_SEL_X + k);
        read_as.map_or(0, |i| c[i])
    })
}

impl Tsharp {
    pub(crate) fn parse(w: [u32; 8]) -> Result<Tsharp, SimError> {
        struct ViewFlags {
            array: bool,
            msaa: bool,
            cube: bool,
        }
        struct MipSamples {
            level: u32,
            levels: u32,
            samples: u32,
        }
        let uav3d = d::SQ_IMG_RSRC_WORD5_UAV3D.get(w[5]) != 0;
        let kind = d::SQ_IMG_RSRC_WORD3_TYPE.get(w[3]);
        let ViewFlags { array, msaa, cube } = match kind {
            r::SQ_RSRC_IMG_2D => ViewFlags {
                array: false,
                msaa: false,
                cube: false,
            },
            r::SQ_RSRC_IMG_2D_ARRAY => ViewFlags {
                array: true,
                msaa: false,
                cube: false,
            },
            r::SQ_RSRC_IMG_CUBE => ViewFlags {
                array: true,
                msaa: false,
                cube: true,
            },
            r::SQ_RSRC_IMG_2D_MSAA => ViewFlags {
                array: false,
                msaa: true,
                cube: false,
            },
            r::SQ_RSRC_IMG_2D_MSAA_ARRAY => ViewFlags {
                array: true,
                msaa: true,
                cube: false,
            },
            r::SQ_RSRC_IMG_3D => ViewFlags {
                array: uav3d,
                msaa: false,
                cube: false,
            },
            t => return Err(unsupported(format!("image type {t}"))),
        };
        let MipSamples {
            level,
            levels,
            samples,
        } = if msaa {
            let log_s = d::SQ_IMG_RSRC_WORD3_LAST_LEVEL.get(w[3]);
            MipSamples {
                level: 0,
                levels: 1,
                samples: 1u32 << log_s,
            }
        } else {
            let level = d::SQ_IMG_RSRC_WORD1_BASE_LEVEL.get(w[1]);
            let levels = d::SQ_IMG_RSRC_WORD1_MAX_MIP.get(w[1]) + 1;
            if level >= levels {
                return Err(unsupported(format!("a view of level {level} of {levels}")));
            }
            MipSamples {
                level,
                levels,
                samples: 1,
            }
        };
        let tiling = tiling(d::SQ_IMG_RSRC_WORD3_SW_MODE.get(w[3]))?;
        let format = Format::of(d::SQ_IMG_RSRC_WORD1_FORMAT.get(w[1]))?;
        let width_hi = d::SQ_IMG_RSRC_WORD2_WIDTH_HI.get(w[2]);
        let width = (d::SQ_IMG_RSRC_WORD1_WIDTH_LO.get(w[1]) | (width_hi << 2)) + 1;
        let height = d::SQ_IMG_RSRC_WORD2_HEIGHT.get(w[2]) + 1;
        let base_layer = d::SQ_IMG_RSRC_WORD4_BASE_ARRAY.get(w[4]);
        let depth = d::SQ_IMG_RSRC_WORD4_DEPTH.get(w[4]);
        // A plain 2d view of one linear level states its rows' pitch where
        // any other view states its last layer.
        let flat = !array && !msaa && kind != r::SQ_RSRC_IMG_3D;
        let pitched = flat && tiling == Tiling::Linear && levels == 1 && base_layer == 0;
        let layers = match array {
            true => depth
                .checked_sub(base_layer)
                .map(|n| n + 1)
                .ok_or_else(|| {
                    unsupported(format!("layers {base_layer} to {depth} of an image"))
                })?,
            false => 1,
        };
        if cube && (layers == 0 || layers % 6 != 0) {
            return Err(unsupported(format!("a cube view of {layers} layers")));
        }
        // A 3d surface's chain runs until its depth too is one slice. The
        // view names its level's slices, not the surface's depth; a surface
        // whose level holds that many is at least that many times two to
        // the level deep, which is all the chain asks of the depth.
        let deep = kind == r::SQ_RSRC_IMG_3D && !uav3d;
        let (dim, slices) = match kind {
            _ if deep => (Dim::D3, depth + 1),
            r::SQ_RSRC_IMG_3D => (Dim::D3, (base_layer + layers) << level),
            _ => (Dim::D2, base_layer + layers),
        };
        let surface = Surface {
            tiling,
            dim,
            bpe: format.bytes() as u32,
            samples,
            width: width.div_ceil(format.block()),
            height: height.div_ceil(format.block()),
            layers: slices,
            levels,
        };
        let layout = layout(surface)
            .ok_or_else(|| unsupported(format!("a surface with no layout: {surface:?}")))?;
        if pitched {
            let stated = (depth | (d::SQ_IMG_RSRC_WORD4_PITCH_MSB.get(w[4]) << 14)) + 1;
            if layout.custom_pitch() != Some(stated) {
                return Err(unsupported(format!(
                    "a linear view {width} wide that states a pitch of {stated}"
                )));
            }
        }
        let sels = [
            d::SQ_IMG_RSRC_WORD3_DST_SEL_X,
            d::SQ_IMG_RSRC_WORD3_DST_SEL_Y,
            d::SQ_IMG_RSRC_WORD3_DST_SEL_Z,
            d::SQ_IMG_RSRC_WORD3_DST_SEL_W,
        ];
        let sel = sels.map(|f| f.get(w[3]));
        if let Some(s) = sel
            .iter()
            .find(|&&s| s != r::SQ_SEL_0 && s != r::SQ_SEL_1 && s < r::SQ_SEL_X)
        {
            return Err(unsupported(format!("image swizzle selector {s}")));
        }
        let border = match d::SQ_IMG_RSRC_WORD3_BC_SWIZZLE.get(w[3]) {
            d::BC_SWIZZLE_XYZW => [0, 1, 2, 3],
            d::BC_SWIZZLE_XWYZ => [0, 3, 1, 2],
            d::BC_SWIZZLE_WZYX => [3, 2, 1, 0],
            d::BC_SWIZZLE_WXYZ => [3, 0, 1, 2],
            d::BC_SWIZZLE_ZYXW => [2, 1, 0, 3],
            d::BC_SWIZZLE_YXWZ => [1, 0, 3, 2],
            b => return Err(unsupported(format!("border swizzle {b}"))),
        };
        let level_of = |n: u32| match d::SQ_IMG_RSRC_WORD3_NO_EDGE_CLAMP.get(w[3]) {
            0 => (n >> level).max(1),
            _ => n.div_ceil(1 << level),
        };
        Ok(Tsharp {
            va: (u64::from(w[0]) << 8)
                | (u64::from(d::SQ_IMG_RSRC_WORD1_BASE_ADDRESS_HI.get(w[1])) << 40),
            format,
            layout,
            level,
            shown: (d::SQ_IMG_RSRC_WORD3_LAST_LEVEL.get(w[3]) + 1).saturating_sub(level),
            deep,
            width: level_of(width),
            height: level_of(height),
            samples,
            array,
            cube,
            base_layer,
            layers: if deep {
                ((depth + 1) >> level).max(1)
            } else {
                layers
            },
            sel,
            border,
        })
    }

    /// What `IMAGE_GET_RESINFO` answers for `mip` of the view: width,
    /// height, depth or layers, and how many levels the view shows. A
    /// level the view lacks answers zeros; what the card says there is not
    /// measured.
    pub(crate) fn resinfo(&self, mip: u32) -> [u32; 4] {
        if mip >= self.shown {
            return [0; 4];
        }
        let [width, height, depth] = self.sides(mip);
        [width, height, depth, self.shown]
    }

    pub(crate) fn texel_bytes(&self) -> usize {
        self.format.bytes()
    }

    fn sides(&self, mip: u32) -> [u32; 3] {
        let at = |n: u32| (n >> mip).max(1);
        let deep = if self.deep {
            at(self.layers)
        } else {
            self.layers
        };
        [at(self.width), at(self.height), deep]
    }

    /// The address of the element that holds texel (x, y) sample `s` of layer
    /// `l` of the view's level `mip`; one outside the view faults, as what the
    /// hardware reads or drops there is not modelled.
    pub(crate) fn texel_of(&self, mip: u32, [x, y, l]: [u32; 3], s: u32) -> Result<u64, SimError> {
        let l = if self.array || self.deep { l } else { 0 };
        let s = if self.samples > 1 { s } else { 0 };
        let [w, h, layers] = self.sides(mip);
        let within = x < w && y < h && l < layers && s < self.samples;
        let at = within
            .then(|| {
                let b = self.format.block();
                self.layout
                    .texel(self.level + mip, self.base_layer + l, x / b, y / b, s)
            })
            .flatten();
        at.map(|at| self.va + at).ok_or_else(|| {
            SimError::Fault(format!(
                "texel ({x}, {y}) sample {s} of layer {l} outside a {}x{} {}x view of {} layers",
                self.width, self.height, self.samples, self.layers
            ))
        })
    }

    /// Where each element of the view lies, layer by layer, row by row.
    fn places(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        struct TexelPos {
            x: u32,
            y: u32,
            layer: u32,
            sample: u32,
        }
        let b = self.format.block();
        let w = self.width.div_ceil(b);
        let h = self.height.div_ceil(b);
        let samples = self.samples;
        let each = (0..self.base_layer + self.layers).flat_map(move |layer| {
            (0..h).flat_map(move |y| {
                (0..w).flat_map(move |x| {
                    (0..samples).map(move |sample| TexelPos {
                        x,
                        y,
                        layer,
                        sample,
                    })
                })
            })
        });
        each.enumerate().filter_map(|(k, p)| {
            let at = self.layout.texel(self.level, p.layer, p.x, p.y, p.sample)?;
            Some((k * self.format.bytes(), at as usize))
        })
    }

    pub(crate) fn place(&self, texels: &[u8]) -> Result<Vec<u8>, SimError> {
        let n = self.format.bytes();
        let mut mem = vec![0u8; self.layout.bytes as usize];
        for (from, to) in self.places() {
            let texel = texels
                .get(from..from + n)
                .ok_or_else(|| SimError::Fault("an image given fewer texels than it has".into()))?;
            mem[to..to + n].copy_from_slice(texel);
        }
        Ok(mem)
    }

    pub(crate) fn gather(&self, mem: &[u8]) -> Vec<u8> {
        let n = self.format.bytes();
        let mut texels = vec![0u8; self.places().count() * n];
        for (to, from) in self.places() {
            texels[to..to + n].copy_from_slice(&mem[from..from + n]);
        }
        texels
    }

    /// Texel (x, y) of the element `b` holds.
    pub(crate) fn load(&self, b: &[u8], x: u32, y: u32) -> [u32; 4] {
        self.swizzle(self.format.decode(b, x, y))
    }

    fn swizzle(&self, c: [u32; 4]) -> [u32; 4] {
        self.format.through(self.sel, c)
    }

    pub(crate) fn check_store(&self) -> Result<(), SimError> {
        match self.format.bc {
            Some(_) => Err(unsupported("a store to a compressed image".into())),
            None => Ok(()),
        }
    }

    pub(crate) fn store(&self, c: [u32; 4], out: &mut [u8]) {
        self.format.encode(swizzled_back(self.sel, c), out);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Filter {
    Nearest,
    Linear,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Address {
    Repeat,
    Mirror,
    Clamp,
    Border,
}

impl Address {
    fn of(code: u32) -> Result<Address, SimError> {
        match code {
            r::SQ_TEX_WRAP => Ok(Address::Repeat),
            r::SQ_TEX_MIRROR => Ok(Address::Mirror),
            r::SQ_TEX_CLAMP_LAST_TEXEL => Ok(Address::Clamp),
            r::SQ_TEX_CLAMP_BORDER => Ok(Address::Border),
            c => Err(unsupported(format!("sampler address mode {c}"))),
        }
    }

    fn texel(self, i: i64, size: u32) -> Option<u32> {
        let n = i64::from(size);
        let within = match self {
            Address::Border if !(0..n).contains(&i) => return None,
            Address::Border => i,
            Address::Clamp => i.clamp(0, n - 1),
            Address::Repeat => i.rem_euclid(n),
            Address::Mirror => {
                let m = i.rem_euclid(2 * n) - n;
                n - 1 - if m >= 0 { m } else { -(1 + m) }
            }
        };
        Some(within as u32)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Ssharp {
    pub min: Filter,
    pub mag: Filter,
    mip: Option<Filter>,
    address: [Address; 3],
    unnormalized: bool,
    lods: [f32; 2],
    bias: f32,
    compare: u32,
    border: [f32; 4],
}

impl Ssharp {
    pub(crate) fn parse(w: [u32; 4]) -> Result<Ssharp, SimError> {
        let along = |f: Field| Address::of(f.get(w[0]));
        let trunc = d::SQ_IMG_SAMP_WORD0_TRUNC_COORD.get(w[0]) != 0;
        let blends = d::SQ_IMG_SAMP_WORD0_FILTER_MODE.get(w[0]) == r::SQ_IMG_FILTER_MODE_BLEND;
        let filter = |f: Field| match f.get(w[2]) {
            r::SQ_TEX_XY_FILTER_POINT => Ok(Filter::Nearest),
            r::SQ_TEX_XY_FILTER_BILINEAR if blends => Ok(Filter::Linear),
            r::SQ_TEX_XY_FILTER_BILINEAR => Err(unsupported("min or max reduction".into())),
            f => Err(unsupported(format!("xy filter {f}"))),
        };
        let (min, mag) = (
            filter(d::SQ_IMG_SAMP_WORD2_XY_MIN_FILTER)?,
            filter(d::SQ_IMG_SAMP_WORD2_XY_MAG_FILTER)?,
        );
        // Without TRUNC_COORD the hardware's nearest texel is not the
        // spec's floor (radv sets it for every nearest-only sampler).
        if min == Filter::Nearest && mag == Filter::Nearest && !trunc {
            let what = "nearest filtering without coordinate truncation";
            return Err(unsupported(what.into()));
        }
        let mip = match d::SQ_IMG_SAMP_WORD2_MIP_FILTER.get(w[2]) {
            r::SQ_TEX_MIP_FILTER_NONE => None,
            r::SQ_TEX_MIP_FILTER_POINT => Some(Filter::Nearest),
            r::SQ_TEX_MIP_FILTER_LINEAR => Some(Filter::Linear),
            f => return Err(unsupported(format!("mip filter {f}"))),
        };
        // Levels are in 256ths, and the bias is 14 bits with a sign.
        let lod = |f: Field| f.get(w[1]) as f32 / 256.0;
        let bias = d::SQ_IMG_SAMP_WORD2_LOD_BIAS.get(w[2]) << 18;
        Ok(Ssharp {
            min,
            mag,
            mip,
            address: [
                along(d::SQ_IMG_SAMP_WORD0_CLAMP_X)?,
                along(d::SQ_IMG_SAMP_WORD0_CLAMP_Y)?,
                along(d::SQ_IMG_SAMP_WORD0_CLAMP_Z)?,
            ],
            unnormalized: d::SQ_IMG_SAMP_WORD0_FORCE_UNNORMALIZED.get(w[0]) != 0,
            lods: [
                lod(d::SQ_IMG_SAMP_WORD1_MIN_LOD),
                lod(d::SQ_IMG_SAMP_WORD1_MAX_LOD),
            ],
            bias: ((bias as i32) >> 18) as f32 / 256.0,
            compare: d::SQ_IMG_SAMP_WORD0_DEPTH_COMPARE_FUNC.get(w[0]),
            border: match d::SQ_IMG_SAMP_WORD3_BORDER_COLOR_TYPE.get(w[3]) {
                r::SQ_TEX_BORDER_COLOR_TRANS_BLACK => [0.0; 4],
                r::SQ_TEX_BORDER_COLOR_OPAQUE_BLACK => [0.0, 0.0, 0.0, 1.0],
                r::SQ_TEX_BORDER_COLOR_OPAQUE_WHITE => [1.0; 4],
                _ => return Err(unsupported("a border of a colour of its own".into())),
            },
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Level {
    Moves([[f32; 3]; 2]),
    At(f32),
}

#[derive(Clone, Copy)]
pub(crate) struct Ask {
    pub at: [f32; 3],
    pub level: Level,
    pub bias: f32,
    pub near: Option<f32>,
    pub offset: [i32; 3],
    pub gather: Option<usize>,
}

pub(crate) struct Lods {
    pub asked: f32,
    /// Within the sampler's bounds.
    bounded: f32,
    /// Within the view's levels too.
    pub level: f32,
}

pub(crate) fn lods(t: &Tsharp, samp: &Ssharp, ask: &Ask) -> Lods {
    let lod = match ask.level {
        Level::At(lod) => lod,
        Level::Moves(moves) => {
            let [w, h, deep] = t.sides(0).map(|s| s as f32);
            let sides = [w, h, if t.deep { deep } else { 0.0 }];
            let far = moves.map(|m| {
                let each = m.iter().zip(sides).map(|(m, s)| f64::from(m * s));
                each.map(|x| x * x).sum::<f64>()
            });
            let far = far[0].max(far[1]);
            if far > 0.0 {
                (math::log2_f64(far) / 2.0) as f32
            } else {
                -1000.0
            }
        }
    };
    let lod = lod + samp.bias + ask.bias;
    let bounded = lod.max(samp.lods[0]).min(samp.lods[1]);
    let last = t.shown.saturating_sub(1) as f32;
    let level = match samp.mip {
        Some(_) => bounded.clamp(0.0, last),
        None => 0.0,
    };
    Lods {
        asked: lod,
        bounded,
        level,
    }
}

/// The direction of a place on a cube's face, whose sides run from -1 to 1.
fn toward(face: u32, [s, t]: [f32; 2]) -> [f32; 3] {
    match face {
        0 => [1.0, -t, -s],
        1 => [-1.0, -t, s],
        2 => [s, 1.0, t],
        3 => [s, -1.0, -t],
        4 => [s, -t, 1.0],
        _ => [-s, -t, -1.0],
    }
}

/// Where a direction meets a face's plane, which may be past its edge.
fn onto(face: u32, [x, y, z]: [f32; 3]) -> [f32; 2] {
    let [s, t, m] = match face {
        0 => [-z, -y, x],
        1 => [z, -y, x],
        2 => [x, z, y],
        3 => [x, -z, y],
        4 => [x, -y, z],
        _ => [-x, -y, z],
    };
    [s / m.abs(), t / m.abs()]
}

/// A place on one face in another's coordinates, which run from 1 to 2 as in
/// a shader.
pub(crate) fn refaced([s, t, from]: [f32; 3], face: f32) -> [f32; 3] {
    let id = |f: f32| math::round_ties_even_f32(f).max(0.0) as u32 & 7;
    if id(from) == id(face) {
        return [s, t, face];
    }
    let way = toward(id(from), [s, t].map(|c| 2.0 * c - 3.0));
    let [s, t] = onto(id(face), way).map(|c| (c + 3.0) / 2.0);
    [s, t, face]
}

fn over_edge(face: u32, x: i64, y: i64, n: u32) -> (u32, [u32; 2]) {
    let side = |i: i64| (2 * i + 1) as f32 / n as f32 - 1.0;
    let way = toward(face, [side(x), side(y)]);
    let [ax, ay, az] = way.map(f32::abs);
    let (axis, m) = if az >= ax && az >= ay {
        (4, way[2])
    } else if ay >= ax {
        (2, way[1])
    } else {
        (0, way[0])
    };
    let face = axis + u32::from(m < 0.0);
    let at = |c: f32| {
        let i = math::floor_f32((c + 1.0) / 2.0 * n as f32);
        (i.max(0.0) as u32).min(n - 1)
    };
    (face, onto(face, way).map(at))
}

struct Sampler<'a> {
    t: &'a Tsharp,
    samp: &'a Ssharp,
    ask: &'a Ask,
    layer: u32,
}

type Fetch<'a> = &'a mut dyn FnMut(u64, &mut [u8]) -> Result<(), SimError>;

impl Sampler<'_> {
    fn texel(&self, mip: u32, at: [i64; 3], fetch: Fetch) -> Result<[f32; 4], SimError> {
        let t = self.t;
        let [w, h, deep] = t.sides(mip);
        let edge = |i: i64, n: u32| !(0..i64::from(n)).contains(&i);
        let place = if t.cube && (edge(at[0], w) || edge(at[1], h)) {
            let (face, [x, y]) = over_edge(self.layer % 6, at[0], at[1], w);
            Some([x, y, self.layer / 6 * 6 + face])
        } else {
            let [ax, ay, az] = self.samp.address;
            let z = match t.deep {
                true => az.texel(at[2], deep),
                false => Some(self.layer),
            };
            ax.texel(at[0], w)
                .zip(ay.texel(at[1], h))
                .zip(z)
                .map(|((x, y), z)| [x, y, z])
        };
        let Some(place) = place else {
            let border = t.border.map(|k| self.samp.border[k]);
            return Ok(match t.format.is_integer() {
                true => border.map(|c| f32::from_bits(c as u32)),
                false => border,
            });
        };
        let mut b = [0u8; 16];
        let b = &mut b[..t.format.bytes()];
        fetch(t.texel_of(mip, place, 0)?, b)?;
        let mut c = t.format.decode(b, place[0], place[1]);
        if let Some(near) = self.ask.near {
            let texel = f32::from_bits(c[0]);
            let passes = compares(self.samp.compare, near.into(), texel.into());
            c = [f32::from(u8::from(passes)).to_bits(), 0, 0, 1f32.to_bits()];
        }
        Ok(c.map(f32::from_bits))
    }

    fn level(&self, mip: u32, filter: Filter, fetch: Fetch) -> Result<[f32; 4], SimError> {
        let (t, ask) = (self.t, self.ask);
        let sides = t.sides(mip);
        let whole = |k: usize| match self.samp.unnormalized {
            true => ask.at[k],
            false => ask.at[k] * sides[k] as f32,
        };
        let offset = ask.offset.map(i64::from);
        let axes = if t.deep { 3 } else { 2 };
        if filter == Filter::Nearest && ask.gather.is_none() {
            let at = core::array::from_fn(|k| match k < axes {
                true => math::floor_f32(whole(k)) as i64 + offset[k],
                false => 0,
            });
            return self.texel(mip, at, fetch);
        }
        if t.format.is_integer() && ask.gather.is_none() {
            return Err(unsupported("linear filtering of integers".into()));
        }
        let (mut first, mut past) = ([0i64; 3], [0f32; 3]);
        for k in 0..axes {
            let at = whole(k) - 0.5;
            first[k] = math::floor_f32(at) as i64 + offset[k];
            past[k] = at - math::floor_f32(at);
        }
        if let Some(channel) = ask.gather {
            let mut out = [0.0; 4];
            for (o, [dx, dy]) in out.iter_mut().zip([[0, 1], [1, 1], [1, 0], [0, 0]]) {
                let c = self.texel(mip, [first[0] + dx, first[1] + dy, first[2]], fetch)?;
                *o = f32::from_bits(t.swizzle(c.map(f32::to_bits))[channel]);
            }
            return Ok(out);
        }
        let mut sum = [0f32; 4];
        for tap in 0..1usize << axes {
            let up = |k: usize| tap >> k & 1;
            let weight = (0..axes).fold(1.0, |w, k| match up(k) {
                1 => w * past[k],
                _ => w * (1.0 - past[k]),
            });
            if weight == 0.0 {
                continue;
            }
            let at = core::array::from_fn(|k| first[k] + if k < axes { up(k) as i64 } else { 0 });
            let c = self.texel(mip, at, fetch)?;
            sum.iter_mut().zip(c).for_each(|(s, c)| *s += weight * c);
        }
        Ok(sum)
    }
}

pub(crate) fn sample(
    t: &Tsharp,
    samp: &Ssharp,
    ask: &Ask,
    mut fetch: impl FnMut(u64, &mut [u8]) -> Result<(), SimError>,
) -> Result<[u32; 4], SimError> {
    let mut ask = *ask;
    let [.., a] = ask.at;
    let id = math::round_ties_even_f32(a).max(0.0) as u32;
    let layer = if t.cube {
        let face = id & 7;
        if face >= 6 {
            return Err(SimError::Fault(format!("cube face {face} out of range")));
        }
        ask.at[0] -= 1.0;
        ask.at[1] -= 1.0;
        (id >> 3).min(t.layers / 6 - 1) * 6 + face
    } else {
        id.min(t.layers - 1)
    };
    let Lods {
        bounded,
        level: lod,
        ..
    } = lods(t, samp, &ask);
    let filter = if bounded > 0.0 { samp.min } else { samp.mag };
    let of = Sampler {
        t,
        samp,
        ask: &ask,
        layer: if t.array { layer } else { 0 },
    };
    let gathers = ask.gather.is_some();
    let c = match samp.mip {
        Some(Filter::Linear) if !gathers => {
            let (low, past) = (math::floor_f32(lod), math::fract_f32(lod));
            let mut c = of.level(low as u32, filter, &mut fetch)?;
            if past > 0.0 {
                let next = of.level(low as u32 + 1, filter, &mut fetch)?;
                c.iter_mut()
                    .zip(next)
                    .for_each(|(c, n)| *c += (n - *c) * past);
            }
            c
        }
        // Of two levels as near, the finer.
        Some(_) => of.level(
            math::ceil_f32(lod - 0.5).max(0.0) as u32,
            filter,
            &mut fetch,
        )?,
        None => of.level(0, filter, &mut fetch)?,
    };
    let c = c.map(f32::to_bits);
    Ok(if gathers { c } else { t.swizzle(c) })
}
