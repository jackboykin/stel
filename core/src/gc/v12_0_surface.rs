use super::v12_0_cb_defs::{ADDR3_64KB_2D, ADDR3_LINEAR};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tiling {
    Linear,
    /// `AMD_FMT_MOD_TILE_GFX12_64K_2D`.
    Swizzle64K2d,
}

impl Tiling {
    /// The swizzle mode a register or descriptor states it as.
    pub const fn swizzle(self) -> u32 {
        match self {
            Tiling::Linear => ADDR3_LINEAR,
            Tiling::Swizzle64K2d => ADDR3_64KB_2D,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dim {
    D1,
    D2,
    /// Laid out on a 2d swizzle mode, each slice holds a whole mip chain,
    /// as each layer of a 2d array does (addrlib's addressing).
    D3,
}

/// The widest side the layout is checked to (the addrlib cases' largest).
pub const MAX_SIDE: u32 = 32768;

pub const MAX_LEVELS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surface {
    pub tiling: Tiling,
    pub dim: Dim,
    pub bpe: u32,
    /// Samples per pixel, a power of two up to 8; more than one only tiled
    /// and with one level.
    pub samples: u32,
    /// In elements: texels, or a compressed format's blocks.
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub levels: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Level {
    /// Bytes from the layer's start. Levels in the mip tail share one block
    /// at the layer's start and are placed inside it by the hardware.
    pub offset: u64,
    pub pitch: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub surface: Surface,
    pub levels: [Level; MAX_LEVELS],
    pub first_in_tail: u32,
    pub layer_bytes: u64,
    pub bytes: u64,
    pub align: u64,
}

impl Layout {
    /// The row pitch a linear 2d surface of one level and one layer has of
    /// its own (mesa's 256-byte pitch), which descriptors state; None where
    /// the hardware derives the pitch from the width.
    pub fn custom_pitch(&self) -> Option<u32> {
        custom_pitch(&self.surface).then_some(self.levels[0].pitch)
    }

    /// The bytes from one row of a level to the next.
    pub fn row_bytes(&self, level: usize) -> u32 {
        self.levels[level].pitch * self.surface.bpe
    }

    pub fn with_row_bytes(mut self, row_bytes: u64) -> Option<Self> {
        if row_bytes == u64::from(self.row_bytes(0)) {
            return Some(self);
        }
        if !custom_pitch(&self.surface) || !row_bytes.is_multiple_of(128) {
            return None;
        }
        let pitch = u32::try_from(row_bytes / u64::from(self.surface.bpe)).ok()?;
        if pitch < self.surface.width || pitch > 65536 {
            return None;
        }
        let bytes = row_bytes
            .checked_mul(u64::from(self.levels[0].height))?
            .checked_next_multiple_of(self.align)?;
        self.levels[0].pitch = pitch;
        self.layer_bytes = bytes;
        self.bytes = bytes;
        Some(self)
    }
}

/// Mesa's 256-byte linear pitch: for 2d linear surfaces of one level, one
/// layer and one sample only (`gfx12_compute_surface`).
fn custom_pitch(s: &Surface) -> bool {
    s.tiling == Tiling::Linear && s.dim == Dim::D2 && s.levels == 1 && s.layers == 1
}

const fn align(v: u32, a: u32) -> u32 {
    v.div_ceil(a) * a
}

/// Which bits of a pixel's place in a 64 KiB block its x takes, for
/// pixels of 2^n bytes; the rest, from bit n up, its y takes, each
/// coordinate's bits in order. The two take turns: in the low byte from
/// bit n, x first, and in the high byte, y first. A single sample of one
/// byte or of eight has the card's own order in the low byte instead. All
/// of it is by measurement of addrlib, whose cases hold it.
const fn x_bits(n: u32, samples: u32) -> u16 {
    let low = match (n, samples) {
        (0, 1) => 0x4b,
        (3, 1) => 0x68,
        _ => (0x55 << n) & 0xff,
    };
    0xaa00 | low
}

const fn spread(mut v: u32, mut mask: u16) -> u64 {
    let mut out = 0;
    while mask != 0 {
        let bit = mask.isolate_lowest_one();
        if v & 1 != 0 {
            out |= bit as u64;
        }
        v >>= 1;
        mask ^= bit;
    }
    out
}

impl Layout {
    /// The byte of the surface at which the element (x, y) of a level of a
    /// layer begins, or that sample of it; None for one the level has not.
    /// A 3d surface's layers are a level's slices.
    ///
    /// A level holds the base level's elements halved and rounded up
    /// (addrlib's `GetMipExtent`), which a compressed level's blocks fill
    /// where halving texels and rounding down would leave the last out.
    ///
    /// A linear level is rows. A swizzled one is rows of 64 KiB blocks, and
    /// in a block a pixel's place is its coordinates' bits interleaved
    /// (`x_bits`), its samples together below them. A level in the
    /// mip tail lies in the tail's block from its own place there, which
    /// is clear of every bit its texels take.
    pub fn texel(&self, level: u32, layer: u32, x: u32, y: u32, sample: u32) -> Option<u64> {
        let s = &self.surface;
        if level >= s.levels {
            return None;
        }
        let half = |n: u32| n.div_ceil(1 << level);
        let (w, h) = (half(s.width), half(s.height));
        let layers = match s.dim {
            Dim::D3 => half(s.layers),
            Dim::D1 | Dim::D2 => s.layers,
        };
        if x >= w || y >= h || layer >= layers || sample >= s.samples {
            return None;
        }
        let at = self.levels.get(level as usize)?;
        let base = layer as u64 * self.layer_bytes + at.offset;
        if s.tiling == Tiling::Linear {
            return Some(base + (y as u64 * at.pitch as u64 + x as u64) * s.bpe as u64);
        }
        let n = (s.bpe * s.samples).ilog2();
        let xs = x_bits(n, s.samples);
        let ys = !xs & (u16::MAX << n);
        let (bw, bh) = (1 << xs.count_ones(), 1 << ys.count_ones());
        let within = spread(x % bw, xs) | spread(y % bh, ys) | (sample * s.bpe) as u64;
        if level >= self.first_in_tail {
            return Some(base + within);
        }
        let block = (y / bh) as u64 * (at.pitch / bw) as u64 + (x / bw) as u64;
        Some(base + (block << 16) + within)
    }
}

/// The layout of `s` by addrlib's gfx12 rules (`Gfx12Lib::GetMipOffset` and
/// its helpers, with mesa's custom pitch), or None for a surface the rules
/// do not cover.
///
/// The samples of a pixel sit together, so a multisampled surface lays out
/// as one of elements that many times larger.
/// A 2^n-byte block of 2^b-byte elements is 2^(n/2 - b/2) elements wide and
/// 2^(n/2 - b/2 - b%2) high (linear: one row of 256 bytes). Levels too small
/// for a block of their own share one, the mip tail: those no larger than
/// half a block's width and a block's height, among the last twelve levels.
/// The tail comes first in a layer, then the levels from the smallest up; a
/// linear chain is placed smallest first too, and its rows are 128-byte
/// multiples sized for the layer as 256-byte ones. A chain may go on past
/// one element, as a compressed format's does past one block.
pub fn layout(s: Surface) -> Option<Layout> {
    let tiled_samples = s.samples == 1 || (s.tiling != Tiling::Linear && s.levels == 1);
    if !s.bpe.is_power_of_two()
        || s.bpe > 16
        || !s.samples.is_power_of_two()
        || s.samples > 8
        || !tiled_samples
        || (s.dim == Dim::D1 && s.height != 1)
        || (s.dim == Dim::D3 && s.tiling == Tiling::Linear)
        || s.width == 0
        || s.height == 0
        || s.layers == 0
        || s.levels == 0
        || s.levels as usize > MAX_LEVELS
    {
        return None;
    }
    let bpe = s.bpe * s.samples;
    let b = bpe.ilog2();
    let linear = s.tiling == Tiling::Linear;
    let block_log2: u32 = if linear { 8 } else { 16 };
    let block = 1u64 << block_log2;
    let (bw, bh) = if linear {
        (1 << (8 - b), 1)
    } else {
        let w = block_log2 / 2 - b / 2;
        (1 << w, 1 << (w - b % 2))
    };
    // A 64 KiB block's tail holds a level up to half its width (an even
    // block log2 halves the width), and at most 16 - 4 levels.
    let tail_w = bw / 2;
    let tail_h = bh;
    let tail_levels = block_log2 - 4;
    let has_tail = !linear && s.levels > 1;
    let custom_pitch = custom_pitch(&s);

    let mut levels = [Level::default(); MAX_LEVELS];
    let mut sizes = [0u64; MAX_LEVELS];
    let mut first_in_tail = s.levels;
    let mut chain = 0u64;
    for i in 0..s.levels {
        let (w, h) = (s.width.div_ceil(1 << i), s.height.div_ceil(1 << i));
        if has_tail && w <= tail_w && h <= tail_h && s.levels - i <= tail_levels {
            first_in_tail = i;
            chain += block;
            break;
        }
        let (pitch, slice_pitch) = if linear {
            let p = align(w, if custom_pitch { 256 } else { 128 } >> b);
            (p, align(p, 256 >> b))
        } else {
            (align(w, bw), align(w, bw))
        };
        let height = align(h, bh);
        let mut size = slice_pitch as u64 * height as u64 * bpe as u64;
        if i == 0 && linear && s.layers == 1 {
            // The last linear level in memory need not pad its rows out.
            size = (pitch as u64 * height as u64 * bpe as u64).next_multiple_of(block);
        }
        levels[i as usize] = Level {
            offset: 0,
            pitch,
            height,
        };
        sizes[i as usize] = size;
        chain += size;
    }

    let mut offset = if first_in_tail < s.levels { block } else { 0 };
    for i in (0..first_in_tail as usize).rev() {
        levels[i].offset = offset;
        offset += sizes[i];
    }
    // Inside the tail (`GetMipOrigin`): each level's place in the block, and
    // its size as the tail's largest halved, in whole micro blocks.
    let micro = 8 - b;
    let (mw, mh) = (1 << (micro / 2 + micro % 2), 1 << (micro / 2));
    let (mut w, mut h) = (tail_w, tail_h);
    for i in first_in_tail..s.levels {
        let m = (tail_levels - 1).saturating_sub(i - first_in_tail);
        levels[i as usize] = Level {
            offset: if m > 6 { 16 << m } else { (m as u64) << 8 },
            pitch: align(w, mw),
            height: align(h, mh),
        };
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    Some(Layout {
        surface: s,
        levels,
        first_in_tail,
        layer_bytes: chain,
        bytes: chain * s.layers as u64,
        align: block,
    })
}
