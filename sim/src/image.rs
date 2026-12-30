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

use stel_core::gc::v12_0_cb_defs::{ADDR3_64KB_2D, ADDR3_LINEAR};
use stel_core::gc::v12_0_surface::{Dim, Layout, Surface, Tiling, layout};
use stel_core::gc::{v12_0_regs as r, v12_0_rsrc_defs as d};
use stel_core::reg::Field;

use crate::bc::Bc;
use crate::{SimError, math};

fn unsupported(m: String) -> SimError {
    SimError::Unsupported(m)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Number {
    Uint,
    Sint,
    Unorm,
    Snorm,
    Float,
}

/// A texel format, or a compressed one whose elements are blocks of 4x4
/// texels.
#[derive(Clone, Copy)]
struct Format {
    channels: usize,
    bits: u32,
    number: Number,
    bc: Option<Bc>,
}

impl Format {
    const fn plain(channels: usize, bits: u32, number: Number) -> Self {
        Self {
            channels,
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
                bits: 32,
                number,
                bc,
            });
        }
        Ok(match code {
            d::GFX11_FORMAT_8_UNORM => Self::plain(1, 8, Number::Unorm),
            d::GFX11_FORMAT_8_SNORM => Self::plain(1, 8, Number::Snorm),
            d::GFX11_FORMAT_8_UINT => Self::plain(1, 8, Number::Uint),
            d::GFX11_FORMAT_8_SINT => Self::plain(1, 8, Number::Sint),
            d::GFX11_FORMAT_8_8_UNORM => Self::plain(2, 8, Number::Unorm),
            d::GFX11_FORMAT_8_8_SNORM => Self::plain(2, 8, Number::Snorm),
            d::GFX11_FORMAT_8_8_UINT => Self::plain(2, 8, Number::Uint),
            d::GFX11_FORMAT_8_8_SINT => Self::plain(2, 8, Number::Sint),
            d::GFX11_FORMAT_8_8_8_8_UNORM => Self::plain(4, 8, Number::Unorm),
            d::GFX11_FORMAT_8_8_8_8_SNORM => Self::plain(4, 8, Number::Snorm),
            d::GFX11_FORMAT_8_8_8_8_UINT => Self::plain(4, 8, Number::Uint),
            d::GFX11_FORMAT_8_8_8_8_SINT => Self::plain(4, 8, Number::Sint),
            d::GFX11_FORMAT_16_UNORM => Self::plain(1, 16, Number::Unorm),
            d::GFX11_FORMAT_16_SNORM => Self::plain(1, 16, Number::Snorm),
            d::GFX11_FORMAT_16_UINT => Self::plain(1, 16, Number::Uint),
            d::GFX11_FORMAT_16_SINT => Self::plain(1, 16, Number::Sint),
            d::GFX11_FORMAT_16_FLOAT => Self::plain(1, 16, Number::Float),
            d::GFX11_FORMAT_16_16_UNORM => Self::plain(2, 16, Number::Unorm),
            d::GFX11_FORMAT_16_16_SNORM => Self::plain(2, 16, Number::Snorm),
            d::GFX11_FORMAT_16_16_UINT => Self::plain(2, 16, Number::Uint),
            d::GFX11_FORMAT_16_16_SINT => Self::plain(2, 16, Number::Sint),
            d::GFX11_FORMAT_16_16_FLOAT => Self::plain(2, 16, Number::Float),
            d::GFX11_FORMAT_16_16_16_16_UNORM => Self::plain(4, 16, Number::Unorm),
            d::GFX11_FORMAT_16_16_16_16_SNORM => Self::plain(4, 16, Number::Snorm),
            d::GFX11_FORMAT_16_16_16_16_UINT => Self::plain(4, 16, Number::Uint),
            d::GFX11_FORMAT_16_16_16_16_SINT => Self::plain(4, 16, Number::Sint),
            d::GFX11_FORMAT_16_16_16_16_FLOAT => Self::plain(4, 16, Number::Float),
            d::GFX11_FORMAT_32_UINT => Self::plain(1, 32, Number::Uint),
            d::GFX11_FORMAT_32_SINT => Self::plain(1, 32, Number::Sint),
            d::GFX11_FORMAT_32_FLOAT => Self::plain(1, 32, Number::Float),
            d::GFX11_FORMAT_32_32_UINT => Self::plain(2, 32, Number::Uint),
            d::GFX11_FORMAT_32_32_SINT => Self::plain(2, 32, Number::Sint),
            d::GFX11_FORMAT_32_32_FLOAT => Self::plain(2, 32, Number::Float),
            d::GFX11_FORMAT_32_32_32_32_UINT => Self::plain(4, 32, Number::Uint),
            d::GFX11_FORMAT_32_32_32_32_SINT => Self::plain(4, 32, Number::Sint),
            d::GFX11_FORMAT_32_32_32_32_FLOAT => Self::plain(4, 32, Number::Float),
            _ => return Err(unsupported(format!("image format {code}"))),
        })
    }

    /// Texels along x and y an element spans.
    fn block(self) -> u32 {
        if self.bc.is_some() { 4 } else { 1 }
    }

    fn channel_bytes(self) -> usize {
        self.bits as usize / 8
    }

    fn bytes(self) -> usize {
        match self.bc {
            Some(bc) => bc.bytes(),
            None => self.channels * self.channel_bytes(),
        }
    }

    fn one(self) -> u32 {
        match self.number {
            Number::Uint | Number::Sint => 1,
            Number::Unorm | Number::Snorm | Number::Float => 1f32.to_bits(),
        }
    }

    fn through(self, sel: [u32; 4], c: [u32; 4]) -> [u32; 4] {
        sel.map(|s| match s {
            r::SQ_SEL_0 => 0,
            r::SQ_SEL_1 => self.one(),
            s => c[(s - r::SQ_SEL_X) as usize],
        })
    }

    fn norm_max(self) -> f32 {
        let bits = match self.number {
            Number::Snorm => self.bits - 1,
            _ => self.bits,
        };
        ((1u64 << bits) - 1) as f32
    }

    /// The texel at (x, y) of the element `b`.
    fn decode(self, b: &[u8], x: u32, y: u32) -> [u32; 4] {
        if let Some(bc) = self.bc {
            return bc
                .texel(b, (x % 4) as usize, (y % 4) as usize)
                .map(f32::to_bits);
        }
        let n = self.channel_bytes();
        let mut c = [0, 0, 0, self.one()];
        for (ch, bytes) in c.iter_mut().zip(b.chunks_exact(n)).take(self.channels) {
            let mut w = [0u8; 4];
            w[..n].copy_from_slice(bytes);
            let v = u32::from_le_bytes(w);
            let signed = ((v << (32 - self.bits)) as i32) >> (32 - self.bits);
            *ch = match (self.number, self.bits) {
                (Number::Uint, _) | (Number::Float, 32) => v,
                (Number::Sint, _) => signed as u32,
                (Number::Unorm, _) => (v as f32 / self.norm_max()).to_bits(),
                (Number::Snorm, _) => (signed as f32 / self.norm_max()).max(-1.0).to_bits(),
                (Number::Float, _) => math::f32_of_f16(v as u16).to_bits(),
            };
        }
        c
    }

    /// The bytes of a texel whose channels are `c`: integers keep their low
    /// bits, a normalized channel rounds `c` kept within its range times
    /// its largest value to nearest (the spec leaves ties open; they go to
    /// even), and a half is the nearest to the float.
    fn encode(self, c: [u32; 4], out: &mut [u8]) {
        let n = self.channel_bytes();
        for (&ch, bytes) in c.iter().zip(out.chunks_exact_mut(n)).take(self.channels) {
            let scaled = |lowest: f32| {
                math::round_ties_even_f32(f32::from_bits(ch).clamp(lowest, 1.0) * self.norm_max())
            };
            let v = match (self.number, self.bits) {
                (Number::Uint | Number::Sint, _) | (Number::Float, 32) => ch,
                (Number::Unorm, _) => scaled(0.0) as u32,
                (Number::Snorm, _) => scaled(-1.0) as i32 as u32,
                (Number::Float, _) => u32::from(math::f16_of_f32(f32::from_bits(ch))),
            };
            bytes.copy_from_slice(&v.to_le_bytes()[..n]);
        }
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
    cube: bool,
    base_layer: u32,
    layers: u32,
    sel: [u32; 4],
}

#[derive(Clone, Copy)]
pub(crate) struct Typed {
    format: Format,
    sel: [u32; 4],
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

    pub(crate) fn bytes(self) -> usize {
        self.format.bytes()
    }

    pub(crate) fn load(self, element: &[u8]) -> [u32; 4] {
        self.format
            .through(self.sel, self.format.decode(element, 0, 0))
    }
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
            r::SQ_RSRC_IMG_3D if uav3d => ViewFlags {
                array: true,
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
        let tiling = match d::SQ_IMG_RSRC_WORD3_SW_MODE.get(w[3]) {
            ADDR3_LINEAR => Tiling::Linear,
            ADDR3_64KB_2D => Tiling::Swizzle64K2d,
            m => return Err(unsupported(format!("swizzle mode {m}"))),
        };
        let format = Format::of(d::SQ_IMG_RSRC_WORD1_FORMAT.get(w[1]))?;
        let width_hi = d::SQ_IMG_RSRC_WORD2_WIDTH_HI.get(w[2]);
        let width = (d::SQ_IMG_RSRC_WORD1_WIDTH_LO.get(w[1]) | (width_hi << 2)) + 1;
        let height = d::SQ_IMG_RSRC_WORD2_HEIGHT.get(w[2]) + 1;
        let base_layer = d::SQ_IMG_RSRC_WORD4_BASE_ARRAY.get(w[4]);
        let depth = d::SQ_IMG_RSRC_WORD4_DEPTH.get(w[4]);
        // A plain 2d view of one linear level states its rows' pitch where
        // any other view states its last layer.
        let pitched = !array && !msaa && tiling == Tiling::Linear && levels == 1 && base_layer == 0;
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
        let (dim, slices) = if kind == r::SQ_RSRC_IMG_3D {
            (Dim::D3, (base_layer + layers) << level)
        } else {
            (Dim::D2, base_layer + layers)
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
            deep: kind == r::SQ_RSRC_IMG_3D,
            width: level_of(width),
            height: level_of(height),
            samples,
            array,
            cube,
            base_layer,
            layers,
            sel,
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
        let at = |n: u32| (n >> mip).max(1);
        let depth = if self.deep {
            at(self.layers)
        } else {
            self.layers
        };
        [at(self.width), at(self.height), depth, self.shown]
    }

    pub(crate) fn texel_bytes(&self) -> usize {
        self.format.bytes()
    }

    /// The address of the element that holds texel (x, y) sample `s` of the
    /// view's layer `l`; one outside the view faults, as what the hardware
    /// reads or drops there is not modelled.
    pub(crate) fn texel(&self, x: u32, y: u32, l: u32, s: u32) -> Result<u64, SimError> {
        let l = if self.array { l } else { 0 };
        let s = if self.samples > 1 { s } else { 0 };
        let within = x < self.width && y < self.height && l < self.layers && s < self.samples;
        let at = within
            .then(|| {
                let b = self.format.block();
                self.layout
                    .texel(self.level, self.base_layer + l, x / b, y / b, s)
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

    /// Stores write channel k from component k; a swizzle that moves a
    /// stored channel elsewhere is not modelled.
    pub(crate) fn check_store(&self) -> Result<(), SimError> {
        if self.format.bc.is_some() {
            return Err(unsupported("a store to a compressed image".into()));
        }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Address {
    Repeat,
    Mirror,
    Clamp,
}

impl Address {
    fn of(code: u32) -> Result<Address, SimError> {
        match code {
            r::SQ_TEX_WRAP => Ok(Address::Repeat),
            r::SQ_TEX_MIRROR => Ok(Address::Mirror),
            r::SQ_TEX_CLAMP_LAST_TEXEL => Ok(Address::Clamp),
            c => Err(unsupported(format!("sampler address mode {c}"))),
        }
    }

    fn texel(self, i: f32, size: u32) -> u32 {
        let (i, n) = (i as i64, i64::from(size));
        let within = match self {
            Address::Clamp => i.clamp(0, n - 1),
            Address::Repeat => i.rem_euclid(n),
            Address::Mirror => {
                let m = i.rem_euclid(2 * n) - n;
                n - 1 - if m >= 0 { m } else { -(1 + m) }
            }
        };
        within as u32
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Ssharp {
    pub filter: Filter,
    address: [Address; 2],
    unnormalized: bool,
    /// TRUNC_COORD, under which a card without conformant truncation
    /// truncates the array layer too (radv rounds the layer in the shader
    /// there: `lower_array_layer_round_even`).
    trunc: bool,
}

impl Ssharp {
    pub(crate) fn parse(w: [u32; 4]) -> Result<Ssharp, SimError> {
        let along = |f: Field| Address::of(f.get(w[0]));
        Ok(Ssharp {
            filter: filter(w)?,
            address: [
                along(d::SQ_IMG_SAMP_WORD0_CLAMP_X)?,
                along(d::SQ_IMG_SAMP_WORD0_CLAMP_Y)?,
            ],
            unnormalized: d::SQ_IMG_SAMP_WORD0_FORCE_UNNORMALIZED.get(w[0]) != 0,
            trunc: d::SQ_IMG_SAMP_WORD0_TRUNC_COORD.get(w[0]) != 0,
        })
    }
}

fn filter(w: [u32; 4]) -> Result<Filter, SimError> {
    let refused = [
        ("a lod bias", d::SQ_IMG_SAMP_WORD2_LOD_BIAS.get(w[2])),
        ("a minimum lod", d::SQ_IMG_SAMP_WORD1_MIN_LOD.get(w[1])),
    ];
    if let Some((what, _)) = refused.iter().find(|x| x.1 != 0) {
        return Err(unsupported(format!("a sampler with {what}")));
    }
    // At lod 0 the spec magnifies, but where the hardware draws the line
    // between its two filters is not modelled: they must agree.
    let mag = d::SQ_IMG_SAMP_WORD2_XY_MAG_FILTER.get(w[2]);
    let min = d::SQ_IMG_SAMP_WORD2_XY_MIN_FILTER.get(w[2]);
    if mag != min {
        return Err(unsupported(format!(
            "a sampler magnifying with {mag}, minifying with {min}"
        )));
    }
    match mag {
        // Without TRUNC_COORD the hardware's nearest texel is not the
        // spec's floor (radv sets it for every nearest-only sampler).
        r::SQ_TEX_XY_FILTER_POINT if d::SQ_IMG_SAMP_WORD0_TRUNC_COORD.get(w[0]) == 0 => Err(
            unsupported("nearest filtering without coordinate truncation".into()),
        ),
        r::SQ_TEX_XY_FILTER_POINT => Ok(Filter::Nearest),
        r::SQ_TEX_XY_FILTER_BILINEAR
            if d::SQ_IMG_SAMP_WORD0_FILTER_MODE.get(w[0]) != r::SQ_IMG_FILTER_MODE_BLEND =>
        {
            Err(unsupported("min or max reduction".into()))
        }
        r::SQ_TEX_XY_FILTER_BILINEAR => Ok(Filter::Linear),
        f => Err(unsupported(format!("xy filter {f}"))),
    }
}

/// at a texel's address.
pub(crate) fn sample(
    t: &Tsharp,
    samp: Ssharp,
    [s, tc, a]: [f32; 3],
    mut fetch: impl FnMut(u64, &mut [u8]) -> Result<(), SimError>,
) -> Result<[u32; 4], SimError> {
    if samp.trunc && t.array && !t.cube && math::fract_f32(a) != 0.0 {
        return Err(unsupported(format!(
            "layer {a} under coordinate truncation, which some cards truncate"
        )));
    }
    struct SampleCoord {
        s: f32,
        tc: f32,
        layer: u32,
    }
    struct FilterTap {
        dx: f32,
        dy: f32,
        weight: f32,
    }
    let SampleCoord { s, tc, layer: l } = if t.cube {
        let id = math::round_ties_even_f32(a).max(0.0) as u32;
        let face = id & 7;
        if face >= 6 {
            return Err(SimError::Fault(format!("cube face {face} out of range")));
        }
        let cube = (id >> 3).min(t.layers / 6 - 1);
        SampleCoord {
            s: s - 1.0,
            tc: tc - 1.0,
            layer: cube * 6 + face,
        }
    } else {
        let layer = math::round_ties_even_f32(a).clamp(0.0, (t.layers - 1) as f32) as u32;
        SampleCoord { s, tc, layer }
    };
    let (u, v) = match samp.unnormalized {
        true => (s, tc),
        false => (s * t.width as f32, tc * t.height as f32),
    };
    let mut texel = |x: f32, y: f32| -> Result<[u32; 4], SimError> {
        let mut b = [0u8; 16];
        let b = &mut b[..t.format.bytes()];
        let [ax, ay] = samp.address;
        let (x, y) = (ax.texel(x, t.width), ay.texel(y, t.height));
        fetch(t.texel(x, y, l, 0)?, b)?;
        Ok(t.format.decode(b, x, y))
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
    for tap in [
        FilterTap {
            dx: 0.0,
            dy: 0.0,
            weight: (1.0 - al) * (1.0 - be),
        },
        FilterTap {
            dx: 1.0,
            dy: 0.0,
            weight: al * (1.0 - be),
        },
        FilterTap {
            dx: 0.0,
            dy: 1.0,
            weight: (1.0 - al) * be,
        },
        FilterTap {
            dx: 1.0,
            dy: 1.0,
            weight: al * be,
        },
    ] {
        let c = texel(x0 + tap.dx, y0 + tap.dy)?;
        for (s, c) in sum.iter_mut().zip(c) {
            *s += tap.weight * f32::from_bits(c);
        }
    }
    Ok(t.swizzle(sum.map(f32::to_bits)))
}
