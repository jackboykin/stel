//! Images as the texture unit sees them: the image descriptor (T#), the
//! sampler descriptor (S#), texel formats and filtering.
//!
//! Descriptor fields are AMD's gfx12 resource database as stel-core extracts
//! it (`v12_0_rsrc_defs`); format numbers are its `GFX11_FORMAT` enumeration
//! (mesa's `gfx12-rsrc.json`). The simulator places each image itself and
//! addresses its texels by coordinate, row-major and layer after layer from
//! the descriptor's base address, not by the hardware's tiling: what a
//! shader can observe is which texel a coordinate reaches, not where it
//! sits in memory. Conversions and filtering are the Vulkan specification's
//! (fundamentals, "Fixed-Point Data Conversions"; textures, "Unnormalized
//! Texel Coordinate Operations" and "Texel Filtering").

use alloc::format;
use alloc::string::String;

use stel_core::gc::{v12_0_regs as r, v12_0_rsrc_defs as d};
use stel_core::platform::field_get as field;

use crate::{SimError, math};

const FORMAT_8_UINT: u32 = 5;
const FORMAT_16_UINT: u32 = 11;
const FORMAT_32_UINT: u32 = 20;
const FORMAT_8_8_8_8_UNORM: u32 = 42;
const FORMAT_32_32_UINT: u32 = 48;
const FORMAT_32_32_32_32_UINT: u32 = 61;

fn unsupported(m: String) -> SimError {
    SimError::Unsupported(m)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Number {
    Uint,
    Unorm,
    Float,
}

#[derive(Clone, Copy)]
struct Format {
    channels: usize,
    bits: u32,
    number: Number,
}

impl Format {
    fn of(code: u32) -> Result<Format, SimError> {
        let (channels, bits, number) = match code {
            FORMAT_8_UINT => (1, 8, Number::Uint),
            FORMAT_16_UINT => (1, 16, Number::Uint),
            FORMAT_32_UINT => (1, 32, Number::Uint),
            FORMAT_32_32_UINT => (2, 32, Number::Uint),
            FORMAT_32_32_32_32_UINT => (4, 32, Number::Uint),
            FORMAT_8_8_8_8_UNORM => (4, 8, Number::Unorm),
            d::GFX11_FORMAT_32_32_32_32_FLOAT => (4, 32, Number::Float),
            _ => return Err(unsupported(format!("image format {code}"))),
        };
        Ok(Format {
            channels,
            bits,
            number,
        })
    }

    fn channel_bytes(self) -> usize {
        self.bits as usize / 8
    }

    fn bytes(self) -> usize {
        self.channels * self.channel_bytes()
    }

    fn one(self) -> u32 {
        match self.number {
            Number::Uint => 1,
            _ => 1f32.to_bits(),
        }
    }

    fn unorm_max(self) -> f32 {
        ((1u64 << self.bits) - 1) as f32
    }

    /// A texel's channels as a shader reads them: integers zero-extended,
    /// unorm as `c / (2^b - 1)`, floats as stored; the channels the
    /// format lacks are 0, alpha 1.
    fn decode(self, b: &[u8]) -> [u32; 4] {
        let n = self.channel_bytes();
        let mut c = [0, 0, 0, self.one()];
        for (ch, bytes) in c.iter_mut().zip(b.chunks_exact(n)).take(self.channels) {
            let mut w = [0u8; 4];
            w[..n].copy_from_slice(bytes);
            let v = u32::from_le_bytes(w);
            *ch = match self.number {
                Number::Unorm => (v as f32 / self.unorm_max()).to_bits(),
                _ => v,
            };
        }
        c
    }

    /// The bytes of a texel whose channels are `c`: integers keep their low
    /// bits, unorm rounds `clamp(c, 0, 1) * (2^b - 1)` to nearest (the spec
    /// leaves ties open; they go to even).
    fn encode(self, c: [u32; 4], out: &mut [u8]) {
        let n = self.channel_bytes();
        for (&ch, bytes) in c.iter().zip(out.chunks_exact_mut(n)).take(self.channels) {
            let v = match self.number {
                Number::Unorm => {
                    math::round_ties_even_f32(f32::from_bits(ch).clamp(0.0, 1.0) * self.unorm_max())
                        as u32
                }
                _ => ch,
            };
            bytes.copy_from_slice(&v.to_le_bytes()[..n]);
        }
    }
}

pub(crate) struct Tsharp {
    va: u64,
    format: Format,
    width: u32,
    height: u32,
    /// A 2d array; a plain 2d image has one layer and reads no layer
    /// coordinate, whatever the instruction's dimension.
    array: bool,
    base_layer: u32,
    layers: u32,
    sel: [u32; 4],
}

impl Tsharp {
    pub(crate) fn parse(w: [u32; 8]) -> Result<Tsharp, SimError> {
        let level = field(w[1], d::SQ_IMG_RSRC_WORD1_BASE_LEVEL);
        if level != 0 {
            return Err(unsupported(format!("an image view of level {level}")));
        }
        let base_layer = field(w[4], d::SQ_IMG_RSRC_WORD4_BASE_ARRAY);
        let (array, layers) = match field(w[3], d::SQ_IMG_RSRC_WORD3_TYPE) {
            r::SQ_RSRC_IMG_2D => (false, 1),
            r::SQ_RSRC_IMG_2D_ARRAY => {
                let last = field(w[4], d::SQ_IMG_RSRC_WORD4_DEPTH);
                let n = last.checked_sub(base_layer).ok_or_else(|| {
                    unsupported(format!("layers {base_layer} to {last} of an image"))
                })?;
                (true, n + 1)
            }
            t => return Err(unsupported(format!("image type {t}"))),
        };
        let sels = [
            d::SQ_IMG_RSRC_WORD3_DST_SEL_X,
            d::SQ_IMG_RSRC_WORD3_DST_SEL_Y,
            d::SQ_IMG_RSRC_WORD3_DST_SEL_Z,
            d::SQ_IMG_RSRC_WORD3_DST_SEL_W,
        ];
        let sel = sels.map(|f| field(w[3], f));
        if let Some(s) = sel
            .iter()
            .find(|&&s| s != r::SQ_SEL_0 && s != r::SQ_SEL_1 && s < r::SQ_SEL_X)
        {
            return Err(unsupported(format!("image swizzle selector {s}")));
        }
        let width_hi = field(w[2], d::SQ_IMG_RSRC_WORD2_WIDTH_HI);
        Ok(Tsharp {
            va: (u64::from(w[0]) << 8)
                | (u64::from(field(w[1], d::SQ_IMG_RSRC_WORD1_BASE_ADDRESS_HI)) << 40),
            format: Format::of(field(w[1], d::SQ_IMG_RSRC_WORD1_FORMAT))?,
            width: (field(w[1], d::SQ_IMG_RSRC_WORD1_WIDTH_LO) | (width_hi << 2)) + 1,
            height: field(w[2], d::SQ_IMG_RSRC_WORD2_HEIGHT) + 1,
            array,
            base_layer,
            layers,
            sel,
        })
    }

    pub(crate) fn texel_bytes(&self) -> usize {
        self.format.bytes()
    }

    /// The address of texel (x, y) of the view's layer `l`; one outside the
    /// view faults, as what the hardware reads or drops there is not
    /// modelled.
    pub(crate) fn texel(&self, x: u32, y: u32, l: u32) -> Result<u64, SimError> {
        let l = if self.array { l } else { 0 };
        if x >= self.width || y >= self.height || l >= self.layers {
            return Err(SimError::Fault(format!(
                "texel ({x}, {y}) of layer {l} outside a {}x{} view of {} layers",
                self.width, self.height, self.layers
            )));
        }
        let (w, h) = (u64::from(self.width), u64::from(self.height));
        let at = (u64::from(self.base_layer + l) * h + u64::from(y)) * w + u64::from(x);
        Ok(self.va + at * self.format.bytes() as u64)
    }

    pub(crate) fn load(&self, b: &[u8]) -> [u32; 4] {
        self.swizzle(self.format.decode(b))
    }

    fn swizzle(&self, c: [u32; 4]) -> [u32; 4] {
        self.sel.map(|s| match s {
            r::SQ_SEL_0 => 0,
            r::SQ_SEL_1 => self.format.one(),
            s => c[(s - r::SQ_SEL_X) as usize],
        })
    }

    /// Stores write channel k from component k; a swizzle that moves a
    /// stored channel elsewhere is not modelled.
    pub(crate) fn check_store(&self) -> Result<(), SimError> {
        let moved = (0..self.format.channels).any(|k| self.sel[k] != r::SQ_SEL_X + k as u32);
        if moved {
            return Err(unsupported(format!(
                "a store through swizzle {:?}",
                self.sel
            )));
        }
        Ok(())
    }

    pub(crate) fn store(&self, c: [u32; 4], out: &mut [u8]) {
        self.format.encode(c, out);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Filter {
    Nearest,
    Linear,
}

/// A sampler as the simulator models it: normalized coordinates clamped to
/// the edge, no lod bias or minimum, a weighted average, and the filter it
/// applies at lod 0.
#[derive(Clone, Copy)]
pub(crate) struct Ssharp {
    pub filter: Filter,
    /// TRUNC_COORD, under which a card without conformant truncation
    /// truncates the array layer too (radv rounds the layer in the shader
    /// there: `lower_array_layer_round_even`).
    trunc: bool,
}

impl Ssharp {
    pub(crate) fn parse(w: [u32; 4]) -> Result<Ssharp, SimError> {
        Ok(Ssharp {
            filter: filter(w)?,
            trunc: field(w[0], d::SQ_IMG_SAMP_WORD0_TRUNC_COORD) != 0,
        })
    }
}

fn filter(w: [u32; 4]) -> Result<Filter, SimError> {
    for f in [d::SQ_IMG_SAMP_WORD0_CLAMP_X, d::SQ_IMG_SAMP_WORD0_CLAMP_Y] {
        let c = field(w[0], f);
        if c != r::SQ_TEX_CLAMP_LAST_TEXEL {
            return Err(unsupported(format!("sampler address mode {c}")));
        }
    }
    let refused = [
        (
            "unnormalized coordinates",
            field(w[0], d::SQ_IMG_SAMP_WORD0_FORCE_UNNORMALIZED),
        ),
        ("a lod bias", field(w[2], d::SQ_IMG_SAMP_WORD2_LOD_BIAS)),
        ("a minimum lod", field(w[1], d::SQ_IMG_SAMP_WORD1_MIN_LOD)),
    ];
    if let Some((what, _)) = refused.iter().find(|x| x.1 != 0) {
        return Err(unsupported(format!("a sampler with {what}")));
    }
    // At lod 0 the spec magnifies, but where the hardware draws the line
    // between its two filters is not modelled: they must agree.
    let mag = field(w[2], d::SQ_IMG_SAMP_WORD2_XY_MAG_FILTER);
    let min = field(w[2], d::SQ_IMG_SAMP_WORD2_XY_MIN_FILTER);
    if mag != min {
        return Err(unsupported(format!(
            "a sampler magnifying with {mag}, minifying with {min}"
        )));
    }
    match mag {
        // Without TRUNC_COORD the hardware's nearest texel is not the
        // spec's floor (radv sets it for every nearest-only sampler).
        r::SQ_TEX_XY_FILTER_POINT if field(w[0], d::SQ_IMG_SAMP_WORD0_TRUNC_COORD) == 0 => Err(
            unsupported("nearest filtering without coordinate truncation".into()),
        ),
        r::SQ_TEX_XY_FILTER_POINT => Ok(Filter::Nearest),
        r::SQ_TEX_XY_FILTER_BILINEAR
            if field(w[0], d::SQ_IMG_SAMP_WORD0_FILTER_MODE) != r::SQ_IMG_FILTER_MODE_BLEND =>
        {
            Err(unsupported("min or max reduction".into()))
        }
        r::SQ_TEX_XY_FILTER_BILINEAR => Ok(Filter::Linear),
        f => Err(unsupported(format!("xy filter {f}"))),
    }
}

fn edge(i: f32, size: u32) -> u32 {
    i.clamp(0.0, (size - 1) as f32) as u32
}

/// Sample the view at lod 0: normalized `(s, t)` scaled by the level's
/// size, the layer `clamp(RNE(a), 0, layers - 1)`. `fetch` reads the bytes
/// at a texel's address.
pub(crate) fn sample(
    t: &Tsharp,
    samp: Ssharp,
    [s, tc, a]: [f32; 3],
    mut fetch: impl FnMut(u64, &mut [u8]) -> Result<(), SimError>,
) -> Result<[u32; 4], SimError> {
    if samp.trunc && t.array && math::fract_f32(a) != 0.0 {
        return Err(unsupported(format!(
            "layer {a} under coordinate truncation, which some cards truncate"
        )));
    }
    let l = math::round_ties_even_f32(a).clamp(0.0, (t.layers - 1) as f32) as u32;
    let (u, v) = (s * t.width as f32, tc * t.height as f32);
    let mut texel = |x: f32, y: f32| -> Result<[u32; 4], SimError> {
        let mut b = [0u8; 16];
        let b = &mut b[..t.format.bytes()];
        fetch(t.texel(edge(x, t.width), edge(y, t.height), l)?, b)?;
        Ok(t.format.decode(b))
    };
    if samp.filter == Filter::Nearest {
        return Ok(t.swizzle(texel(math::floor_f32(u), math::floor_f32(v))?));
    }
    if t.format.number == Number::Uint {
        return Err(unsupported("linear filtering of integers".into()));
    }
    let (x0, y0) = (math::floor_f32(u - 0.5), math::floor_f32(v - 0.5));
    let (al, be) = (u - 0.5 - x0, v - 0.5 - y0);
    let mut sum = [0f32; 4];
    for (dx, dy, wt) in [
        (0.0, 0.0, (1.0 - al) * (1.0 - be)),
        (1.0, 0.0, al * (1.0 - be)),
        (0.0, 1.0, (1.0 - al) * be),
        (1.0, 1.0, al * be),
    ] {
        let c = texel(x0 + dx, y0 + dy)?;
        for (s, c) in sum.iter_mut().zip(c) {
            *s += wt * f32::from_bits(c);
        }
    }
    Ok(t.swizzle(sum.map(f32::to_bits)))
}
