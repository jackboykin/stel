//! Block-compressed texels as the texture unit decodes them: BC1 to BC7,
//! by the Khronos Data Format Specification 1.3 (sections 18 to 20; the
//! partition, anchor and weight tables are its tables 114 to 119, and the
//! BC6H layouts its table 122). Integer stages are bit-exact; a value the
//! specification gives as a real is rounded once, to the nearest f32.

use crate::math;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Bc {
    /// BC1 to BC3, and BC7, with whether their colour is sRGB.
    One(bool),
    Two(bool),
    Three(bool),
    Seven(bool),
    /// BC4, BC5 and BC6H, with whether they are signed.
    Four(bool),
    Five(bool),
    Six(bool),
}

impl Bc {
    pub(crate) fn bytes(self) -> usize {
        match self {
            Bc::One(_) | Bc::Four(_) => 8,
            _ => 16,
        }
    }

    /// The texel at (x, y) of a block, as linear RGBA.
    pub(crate) fn texel(self, b: &[u8], x: usize, y: usize) -> [f32; 4] {
        let i = 4 * y + x;
        let half = |k: usize| u64::from_le_bytes(b[8 * k..8 * k + 8].try_into().unwrap_or([0; 8]));
        let (rgba, srgb) = match self {
            Bc::One(s) => (colour(half(0), i, true), s),
            Bc::Two(s) => {
                let mut c = colour(half(1), i, false);
                c[3] = (half(0) >> (4 * i) & 0xf) as f32 / 15.0;
                (c, s)
            }
            Bc::Three(s) => {
                let mut c = colour(half(1), i, false);
                c[3] = channel(half(0), i, false);
                (c, s)
            }
            Bc::Four(signed) => ([channel(half(0), i, signed), 0.0, 0.0, 1.0], false),
            Bc::Five(signed) => {
                let (r, g) = (channel(half(0), i, signed), channel(half(1), i, signed));
                ([r, g, 0.0, 1.0], false)
            }
            Bc::Six(signed) => (six(u128::from_le_bytes(block(b)), i, signed), false),
            Bc::Seven(s) => (seven(u128::from_le_bytes(block(b)), i), s),
        };
        match srgb {
            true => [linear(rgba[0]), linear(rgba[1]), linear(rgba[2]), rgba[3]],
            false => rgba,
        }
    }
}

fn block(b: &[u8]) -> [u8; 16] {
    b.try_into().unwrap_or([0; 16])
}

/// The sRGB EOTF (section 13.3).
fn linear(c: f32) -> f32 {
    let c = f64::from(c);
    let l = if c <= 0.04045 {
        c / 12.92
    } else {
        math::exp2_f64(2.4 * math::log2_f64((c + 0.055) / 1.055))
    };
    l as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Blend {
    a: i32,
    b: i32,
    denom: i32,
}

impl Blend {
    const fn new(a: i32, b: i32, denom: i32) -> Self {
        Self { a, b, denom }
    }
}

/// A BC1 colour block's texel `i`; `punch` lets an ordered pair of
/// endpoints pick black with no alpha (BC1), where BC2 and BC3 always
/// interpolate four colours.
fn colour(block: u64, i: usize, punch: bool) -> [f32; 4] {
    let (c0, c1) = (block as u16, (block >> 16) as u16);
    let code = (block >> (32 + 2 * i)) & 3;
    let four = c0 > c1 || !punch;
    let unpack = |c: u16| {
        [
            i32::from(c >> 11),
            i32::from(c >> 5 & 0x3f),
            i32::from(c & 0x1f),
        ]
    };
    let (a, b) = (unpack(c0), unpack(c1));
    let w = match (code, four) {
        (0, _) => Blend::new(1, 0, 1),
        (1, _) => Blend::new(0, 1, 1),
        (2, true) => Blend::new(2, 1, 3),
        (3, true) => Blend::new(1, 2, 3),
        (2, false) => Blend::new(1, 1, 2),
        _ => return [0.0, 0.0, 0.0, 0.0],
    };
    let max = [31, 63, 31];
    let ch = |k: usize| (w.a * a[k] + w.b * b[k]) as f32 / (w.denom * max[k]) as f32;
    [ch(0), ch(1), ch(2), 1.0]
}

/// A BC4 channel block's texel `i`.
fn channel(block: u64, i: usize, signed: bool) -> f32 {
    let end = |v: u8| match signed {
        true => i32::from(v as i8).max(-127),
        false => i32::from(v),
    };
    let (raw0, raw1) = (block as u8, (block >> 8) as u8);
    let (r0, r1) = (end(raw0), end(raw1));
    let code = ((block >> (16 + 3 * i)) & 7) as i32;
    let max = if signed { 127 } else { 255 };
    let ordered = match signed {
        true => raw0 as i8 > raw1 as i8,
        false => raw0 > raw1,
    };
    let w = match (code, ordered) {
        (0, _) => Blend::new(1, 0, 1),
        (1, _) => Blend::new(0, 1, 1),
        (c, true) => Blend::new(8 - c, c - 1, 7),
        (6, false) => return if signed { -1.0 } else { 0.0 },
        (7, false) => return 1.0,
        (c, false) => Blend::new(6 - c, c - 1, 5),
    };
    (w.a * r0 + w.b * r1) as f32 / (w.denom * max) as f32
}

/// Bits taken from a block lowest first.
struct Bits(u128);

impl Bits {
    fn take(&mut self, n: u32) -> u32 {
        let v = (self.0 & ((1u128 << n) - 1)) as u32;
        self.0 >>= n;
        v
    }
}

const WEIGHTS: [&[u32]; 3] = [
    &[0, 21, 43, 64],
    &[0, 9, 18, 27, 37, 46, 55, 64],
    &[0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64],
];

fn interpolate(e0: i32, e1: i32, bits: u32, index: u32) -> i32 {
    let w = WEIGHTS[bits as usize - 2][index as usize] as i32;
    ((64 - w) * e0 + w * e1 + 32) >> 6
}

/// The subset texel `i` is in, of `subsets`, by partition `part`.
fn subset(subsets: u32, part: usize, i: usize) -> usize {
    let table = match subsets {
        1 => return 0,
        2 => PARTITIONS_2[part],
        _ => PARTITIONS_3[part],
    };
    (table >> (2 * i) & 3) as usize
}

/// Whether texel `i` is an anchor, whose index is stored a bit short.
fn anchor(subsets: u32, part: usize, i: usize) -> bool {
    let i = i as u8;
    i == 0
        || match subsets {
            2 => ANCHORS_2[part] == i,
            3 => ANCHORS_3[0][part] == i || ANCHORS_3[1][part] == i,
            _ => false,
        }
}

/// Texel `i`'s index of `bits` bits each, from index data that begins at
/// the stream's next bit.
fn index(mut s: Bits, bits: u32, subsets: u32, part: usize, i: usize) -> u32 {
    for k in 0..i {
        s.take(bits - anchor(subsets, part, k) as u32);
    }
    s.take(bits - anchor(subsets, part, i) as u32)
}

/// BC7 modes (table 109): subsets, partition bits, rotation bits, index
/// selection bits, colour bits, alpha bits, endpoint p-bits, shared
/// p-bits, index bits, secondary index bits.
const MODES_7: [[u32; 10]; 8] = [
    [3, 4, 0, 0, 4, 0, 1, 0, 3, 0],
    [2, 6, 0, 0, 6, 0, 0, 1, 3, 0],
    [3, 6, 0, 0, 5, 0, 0, 0, 2, 0],
    [2, 6, 0, 0, 7, 0, 1, 0, 2, 0],
    [1, 0, 2, 1, 5, 6, 0, 0, 2, 3],
    [1, 0, 2, 0, 7, 8, 0, 0, 2, 2],
    [1, 0, 0, 0, 7, 7, 1, 0, 4, 0],
    [2, 6, 0, 0, 5, 5, 1, 0, 2, 0],
];

fn seven(block: u128, i: usize) -> [f32; 4] {
    let mode = (block as u8).trailing_zeros();
    let Some(&[ns, pb, rb, isb, cb, ab, epb, spb, ib, ib2]) = MODES_7.get(mode as usize) else {
        return [0.0; 4];
    };
    let mut s = Bits(block >> (mode + 1));
    let part = s.take(pb) as usize;
    let rotation = s.take(rb);
    let selection = s.take(isb);
    let ends = 2 * ns as usize;
    // Endpoint `e` of channel `c`, R, G, B then A.
    let mut e = [[0u32; 4]; 6];
    for c in 0..4 {
        let bits = if c < 3 { cb } else { ab };
        for end in e.iter_mut().take(ends) {
            end[c] = s.take(bits);
        }
    }
    let mut p = [0u32; 6];
    for pk in p.iter_mut().take(ends) {
        *pk = s.take(epb);
    }
    let shared: [u32; 3] = core::array::from_fn(|k| if (k as u32) < ns { s.take(spb) } else { 0 });
    for (k, pk) in p.iter_mut().enumerate() {
        *pk |= shared[k / 2];
    }
    let at = subset(ns, part, i);
    let primary = Bits(s.0);
    let secondary = Bits(s.0 >> (16 * ib - ns));
    let first = index(primary, ib, ns, part, i);
    let second = (ib2 != 0).then(|| index(secondary, ib2, 1, 0, i));
    let byte = |v: u32, bits: u32, pbit: u32| {
        let pbits = (epb | spb).min(1);
        let n = bits + pbits;
        let v = v << pbits | pbit;
        let v = v << (8 - n);
        v | v >> n
    };
    let mut out = [0i32; 4];
    for (c, o) in out.iter_mut().enumerate() {
        let bits = if c < 3 { cb } else { ab };
        if bits == 0 {
            *o = 255;
            continue;
        }
        let (e0, e1) = (2 * at, 2 * at + 1);
        let a = byte(e[e0][c], bits, p[e0]) as i32;
        let b = byte(e[e1][c], bits, p[e1]) as i32;
        let (idx, n) = match (second, c == 3, selection) {
            (Some(s), false, 1) | (Some(s), true, 0) => (s, ib2),
            _ => (first, ib),
        };
        *o = interpolate(a, b, n, idx);
    }
    match rotation {
        1 => out.swap(3, 0),
        2 => out.swap(3, 1),
        3 => out.swap(3, 2),
        _ => {}
    }
    out.map(|v| v as f32 / 255.0)
}

const R0: u8 = 0;
const G0: u8 = 1;
const B0: u8 = 2;
const R1: u8 = 3;
const G1: u8 = 4;
const B1: u8 = 5;
const R2: u8 = 6;
const G2: u8 = 7;
const B2: u8 = 8;
const R3: u8 = 9;
const G3: u8 = 10;
const B3: u8 = 11;
const PB: u8 = 12;

/// A bit range `a..=b` (or reversed) of a BC6H field, lowest of the block first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FieldBits {
    field: u8,
    a: u32,
    b: u32,
}

const fn fb(field: u8, a: u32, b: u32) -> FieldBits {
    FieldBits { field, a, b }
}

/// A BC6H mode (tables 121 and 122): its number, whether its endpoints
/// past the first are offsets from it, its endpoint and offset bits for
/// R, G and B, and where its fields lie after the mode bits.
struct Mode6 {
    number: u32,
    transformed: bool,
    bits: u32,
    delta: [u32; 3],
    fields: &'static [FieldBits],
}

#[rustfmt::skip]
const MODES_6: [Mode6; 14] = [
    Mode6 { number: 0, transformed: true, bits: 10, delta: [5, 5, 5], fields: &[fb(G2, 4, 4), fb(B2, 4, 4), fb(B3, 4, 4), fb(R0, 9, 0), fb(G0, 9, 0), fb(B0, 9, 0), fb(R1, 4, 0), fb(G3, 4, 4), fb(G2, 3, 0), fb(G1, 4, 0), fb(B3, 0, 0), fb(G3, 3, 0), fb(B1, 4, 0), fb(B3, 1, 1), fb(B2, 3, 0), fb(R2, 4, 0), fb(B3, 2, 2), fb(R3, 4, 0), fb(B3, 3, 3), fb(PB, 4, 0)] },
    Mode6 { number: 1, transformed: true, bits: 7, delta: [6, 6, 6], fields: &[fb(G2, 5, 5), fb(G3, 4, 4), fb(G3, 5, 5), fb(R0, 6, 0), fb(B3, 0, 0), fb(B3, 1, 1), fb(B2, 4, 4), fb(G0, 6, 0), fb(B2, 5, 5), fb(B3, 2, 2), fb(G2, 4, 4), fb(B0, 6, 0), fb(B3, 3, 3), fb(B3, 5, 5), fb(B3, 4, 4), fb(R1, 5, 0), fb(G2, 3, 0), fb(G1, 5, 0), fb(G3, 3, 0), fb(B1, 5, 0), fb(B2, 3, 0), fb(R2, 5, 0), fb(R3, 5, 0), fb(PB, 4, 0)] },
    Mode6 { number: 2, transformed: true, bits: 11, delta: [5, 4, 4], fields: &[fb(R0, 9, 0), fb(G0, 9, 0), fb(B0, 9, 0), fb(R1, 4, 0), fb(R0, 10, 10), fb(G2, 3, 0), fb(G1, 3, 0), fb(G0, 10, 10), fb(B3, 0, 0), fb(G3, 3, 0), fb(B1, 3, 0), fb(B0, 10, 10), fb(B3, 1, 1), fb(B2, 3, 0), fb(R2, 4, 0), fb(B3, 2, 2), fb(R3, 4, 0), fb(B3, 3, 3), fb(PB, 4, 0)] },
    Mode6 { number: 6, transformed: true, bits: 11, delta: [4, 5, 4], fields: &[fb(R0, 9, 0), fb(G0, 9, 0), fb(B0, 9, 0), fb(R1, 3, 0), fb(R0, 10, 10), fb(G3, 4, 4), fb(G2, 3, 0), fb(G1, 4, 0), fb(G0, 10, 10), fb(G3, 3, 0), fb(B1, 3, 0), fb(B0, 10, 10), fb(B3, 1, 1), fb(B2, 3, 0), fb(R2, 3, 0), fb(B3, 0, 0), fb(B3, 2, 2), fb(R3, 3, 0), fb(G2, 4, 4), fb(B3, 3, 3), fb(PB, 4, 0)] },
    Mode6 { number: 10, transformed: true, bits: 11, delta: [4, 4, 5], fields: &[fb(R0, 9, 0), fb(G0, 9, 0), fb(B0, 9, 0), fb(R1, 3, 0), fb(R0, 10, 10), fb(B2, 4, 4), fb(G2, 3, 0), fb(G1, 3, 0), fb(G0, 10, 10), fb(B3, 0, 0), fb(G3, 3, 0), fb(B1, 4, 0), fb(B0, 10, 10), fb(B2, 3, 0), fb(R2, 3, 0), fb(B3, 1, 1), fb(B3, 2, 2), fb(R3, 3, 0), fb(B3, 4, 4), fb(B3, 3, 3), fb(PB, 4, 0)] },
    Mode6 { number: 14, transformed: true, bits: 9, delta: [5, 5, 5], fields: &[fb(R0, 8, 0), fb(B2, 4, 4), fb(G0, 8, 0), fb(G2, 4, 4), fb(B0, 8, 0), fb(B3, 4, 4), fb(R1, 4, 0), fb(G3, 4, 4), fb(G2, 3, 0), fb(G1, 4, 0), fb(B3, 0, 0), fb(G3, 3, 0), fb(B1, 4, 0), fb(B3, 1, 1), fb(B2, 3, 0), fb(R2, 4, 0), fb(B3, 2, 2), fb(R3, 4, 0), fb(B3, 3, 3), fb(PB, 4, 0)] },
    Mode6 { number: 18, transformed: true, bits: 8, delta: [6, 5, 5], fields: &[fb(R0, 7, 0), fb(G3, 4, 4), fb(B2, 4, 4), fb(G0, 7, 0), fb(B3, 2, 2), fb(G2, 4, 4), fb(B0, 7, 0), fb(B3, 3, 3), fb(B3, 4, 4), fb(R1, 5, 0), fb(G2, 3, 0), fb(G1, 4, 0), fb(B3, 0, 0), fb(G3, 3, 0), fb(B1, 4, 0), fb(B3, 1, 1), fb(B2, 3, 0), fb(R2, 5, 0), fb(R3, 5, 0), fb(PB, 4, 0)] },
    Mode6 { number: 22, transformed: true, bits: 8, delta: [5, 6, 5], fields: &[fb(R0, 7, 0), fb(B3, 0, 0), fb(B2, 4, 4), fb(G0, 7, 0), fb(G2, 5, 5), fb(G2, 4, 4), fb(B0, 7, 0), fb(G3, 5, 5), fb(B3, 4, 4), fb(R1, 4, 0), fb(G3, 4, 4), fb(G2, 3, 0), fb(G1, 5, 0), fb(G3, 3, 0), fb(B1, 4, 0), fb(B3, 1, 1), fb(B2, 3, 0), fb(R2, 4, 0), fb(B3, 2, 2), fb(R3, 4, 0), fb(B3, 3, 3), fb(PB, 4, 0)] },
    Mode6 { number: 26, transformed: true, bits: 8, delta: [5, 5, 6], fields: &[fb(R0, 7, 0), fb(B3, 1, 1), fb(B2, 4, 4), fb(G0, 7, 0), fb(B2, 5, 5), fb(G2, 4, 4), fb(B0, 7, 0), fb(B3, 5, 5), fb(B3, 4, 4), fb(R1, 4, 0), fb(G3, 4, 4), fb(G2, 3, 0), fb(G1, 4, 0), fb(B3, 0, 0), fb(G3, 3, 0), fb(B1, 5, 0), fb(B2, 3, 0), fb(R2, 4, 0), fb(B3, 2, 2), fb(R3, 4, 0), fb(B3, 3, 3), fb(PB, 4, 0)] },
    Mode6 { number: 30, transformed: false, bits: 6, delta: [6, 6, 6], fields: &[fb(R0, 5, 0), fb(G3, 4, 4), fb(B3, 0, 0), fb(B3, 1, 1), fb(B2, 4, 4), fb(G0, 5, 0), fb(G2, 5, 5), fb(B2, 5, 5), fb(B3, 2, 2), fb(G2, 4, 4), fb(B0, 5, 0), fb(G3, 5, 5), fb(B3, 3, 3), fb(B3, 5, 5), fb(B3, 4, 4), fb(R1, 5, 0), fb(G2, 3, 0), fb(G1, 5, 0), fb(G3, 3, 0), fb(B1, 5, 0), fb(B2, 3, 0), fb(R2, 5, 0), fb(R3, 5, 0), fb(PB, 4, 0)] },
    Mode6 { number: 3, transformed: false, bits: 10, delta: [10, 10, 10], fields: &[fb(R0, 9, 0), fb(G0, 9, 0), fb(B0, 9, 0), fb(R1, 9, 0), fb(G1, 9, 0), fb(B1, 9, 0)] },
    Mode6 { number: 7, transformed: true, bits: 11, delta: [9, 9, 9], fields: &[fb(R0, 9, 0), fb(G0, 9, 0), fb(B0, 9, 0), fb(R1, 8, 0), fb(R0, 10, 10), fb(G1, 8, 0), fb(G0, 10, 10), fb(B1, 8, 0), fb(B0, 10, 10)] },
    Mode6 { number: 11, transformed: true, bits: 12, delta: [8, 8, 8], fields: &[fb(R0, 9, 0), fb(G0, 9, 0), fb(B0, 9, 0), fb(R1, 7, 0), fb(R0, 10, 11), fb(G1, 7, 0), fb(G0, 10, 11), fb(B1, 7, 0), fb(B0, 10, 11)] },
    Mode6 { number: 15, transformed: true, bits: 16, delta: [4, 4, 4], fields: &[fb(R0, 9, 0), fb(G0, 9, 0), fb(B0, 9, 0), fb(R1, 3, 0), fb(R0, 10, 15), fb(G1, 3, 0), fb(G0, 10, 15), fb(B1, 3, 0), fb(B0, 10, 15)] },
];

fn extend(v: i32, bits: u32) -> i32 {
    v << (32 - bits) >> (32 - bits)
}

fn six(block: u128, i: usize, signed: bool) -> [f32; 4] {
    let low = (block & 3) as u32;
    let (number, mode_bits) = if low < 2 {
        (low, 2)
    } else {
        ((block & 31) as u32, 5)
    };
    let Some(m) = MODES_6.iter().find(|m| m.number == number) else {
        return [0.0, 0.0, 0.0, 1.0];
    };
    let mut s = Bits(block >> mode_bits);
    let mut f = [0i32; 13];
    for &FieldBits { field, a, b } in m.fields {
        let (lo, hi) = (a.min(b), a.max(b));
        for k in 0..=hi - lo {
            let to = if a >= b { b + k } else { b - k };
            f[field as usize] |= (s.take(1) as i32) << to;
        }
    }
    let two = m.fields.iter().any(|bits| bits.field == PB);
    let ends = if two { 4 } else { 2 };
    let mut e = [[0i32; 3]; 4];
    for (k, end) in e.iter_mut().enumerate().take(ends) {
        for (c, v) in end.iter_mut().enumerate() {
            let raw = f[3 * k + c];
            *v = match (k, m.transformed) {
                (0, _) | (_, false) if signed => extend(raw, m.bits),
                (0, _) | (_, false) => raw,
                _ => {
                    let d = extend(raw, m.delta[c]);
                    let w = (f[c] + d) & ((1 << m.bits) - 1);
                    if signed { extend(w, m.bits) } else { w }
                }
            };
        }
    }
    let part = f[PB as usize] as usize;
    let subsets = if two { 2 } else { 1 };
    let bits = if two { 3 } else { 4 };
    let at = subset(subsets, part, i);
    let idx = index(
        Bits(block >> if two { 82 } else { 65 }),
        bits,
        subsets,
        part,
        i,
    );
    let unq = |x: i32| unquantize(x, m.bits, signed);
    let mut out = [0f32, 0.0, 0.0, 1.0];
    for (c, o) in out.iter_mut().enumerate().take(3) {
        let v = interpolate(unq(e[2 * at][c]), unq(e[2 * at + 1][c]), bits, idx);
        let half = match signed {
            true if v < 0 => (((-v) * 31) >> 5) as u16 | 0x8000,
            true => ((v * 31) >> 5) as u16,
            false => ((v * 31) >> 6) as u16,
        };
        *o = math::f32_of_f16(half);
    }
    out
}

fn unquantize(x: i32, bits: u32, signed: bool) -> i32 {
    if !signed {
        return match x {
            _ if bits >= 15 => x,
            0 => 0,
            _ if x == (1 << bits) - 1 => 0xffff,
            _ => ((x << 15) + 0x4000) >> (bits - 1),
        };
    }
    if bits >= 16 {
        return x;
    }
    let m = x.abs();
    let u = match m {
        0 => 0,
        _ if m >= (1 << (bits - 1)) - 1 => 0x7fff,
        _ => ((m << 15) + 0x4000) >> (bits - 1),
    };
    if x < 0 { -u } else { u }
}

#[rustfmt::skip]
const PARTITIONS_2: [u32; 64] = [
    0x50505050, 0x40404040, 0x54545454, 0x54505040, 0x50404000, 0x55545450,
    0x55545040, 0x54504000, 0x50400000, 0x55555450, 0x55544000, 0x54400000,
    0x55555440, 0x55550000, 0x55555500, 0x55000000, 0x55150100, 0x00004054,
    0x15010000, 0x00405054, 0x00004050, 0x15050100, 0x05010000, 0x40505054,
    0x00404050, 0x05010100, 0x14141414, 0x05141450, 0x01155440, 0x00555500,
    0x15014054, 0x05414150, 0x44444444, 0x55005500, 0x11441144, 0x05055050,
    0x05500550, 0x11114444, 0x41144114, 0x44111144, 0x15055054, 0x01055040,
    0x05041050, 0x05455150, 0x14414114, 0x50050550, 0x41411414, 0x00141400,
    0x00041504, 0x00105410, 0x10541000, 0x04150400, 0x50410514, 0x41051450,
    0x05415014, 0x14054150, 0x41050514, 0x41505014, 0x40011554, 0x54150140,
    0x50505500, 0x00555050, 0x15151010, 0x54540404,
];

#[rustfmt::skip]
const PARTITIONS_3: [u32; 64] = [
    0xaa685050, 0x6a5a5040, 0x5a5a4200, 0x5450a0a8, 0xa5a50000, 0xa0a05050,
    0x5555a0a0, 0x5a5a5050, 0xaa550000, 0xaa555500, 0xaaaa5500, 0x90909090,
    0x94949494, 0xa4a4a4a4, 0xa9a59450, 0x2a0a4250, 0xa5945040, 0x0a425054,
    0xa5a5a500, 0x55a0a0a0, 0xa8a85454, 0x6a6a4040, 0xa4a45000, 0x1a1a0500,
    0x0050a4a4, 0xaaa59090, 0x14696914, 0x69691400, 0xa08585a0, 0xaa821414,
    0x50a4a450, 0x6a5a0200, 0xa9a58000, 0x5090a0a8, 0xa8a09050, 0x24242424,
    0x00aa5500, 0x24924924, 0x24499224, 0x50a50a50, 0x500aa550, 0xaaaa4444,
    0x66660000, 0xa5a0a5a0, 0x50a050a0, 0x69286928, 0x44aaaa44, 0x66666600,
    0xaa444444, 0x54a854a8, 0x95809580, 0x96969600, 0xa85454a8, 0x80959580,
    0xaa141414, 0x96960000, 0xaaaa1414, 0xa05050a0, 0xa0a5a5a0, 0x96000000,
    0x40804080, 0xa9a8a9a8, 0xaaaaaa44, 0x2a4a5254,
];

#[rustfmt::skip]
const ANCHORS_2: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
    15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2,
    15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6,
    6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15,
];

#[rustfmt::skip]
const ANCHORS_3: [[u8; 64]; 2] = [
    [
        3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3,
        3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5, 15, 15,
        8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15,
        3, 15, 5, 5, 5, 8, 5, 10, 5, 10, 8, 13, 15, 12, 3, 3,
    ],
    [
        15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8,
        15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6, 10, 15, 15, 10, 8,
        15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8,
        15, 3, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
    ],
];

#[cfg(test)]
mod tests {
    use super::*;

    /// BC1 with red and blue endpoints: in order, two colours between
    /// them; reversed, one, then black with no alpha (table 105).
    #[test]
    fn bc1_picks_its_four_colours() {
        let block = |c0: u16, c1: u16| {
            let mut b = [0u8; 8];
            b[..2].copy_from_slice(&c0.to_le_bytes());
            b[2..4].copy_from_slice(&c1.to_le_bytes());
            b[4] = 0b11_10_01_00;
            b
        };
        let (red, blue) = (0xf800, 0x001f);
        let ordered = block(red, blue);
        let got: [[f32; 4]; 4] = core::array::from_fn(|x| Bc::One(false).texel(&ordered, x, 0));
        let (third, two) = (1.0 / 3.0, 2.0 / 3.0);
        assert_eq!(
            got,
            [
                [1.0, 0.0, 0.0, 1.0],
                [0.0, 0.0, 1.0, 1.0],
                [two, 0.0, third, 1.0],
                [third, 0.0, two, 1.0]
            ]
        );
        let reversed = block(blue, red);
        assert_eq!(Bc::One(false).texel(&reversed, 2, 0), [0.5, 0.0, 0.5, 1.0]);
        assert_eq!(Bc::One(false).texel(&reversed, 3, 0), [0.0; 4]);
    }

    /// The ends of BC6H's and BC7's ranges: a 10-bit BC6H endpoint of all
    /// ones is the largest finite half, and BC7 mode 6's 7-bit endpoints
    /// with their p-bits are whole bytes.
    #[test]
    fn bc6h_and_bc7_reach_their_ends() {
        // Mode 3: R0, G0 and B0 all ones, the rest zero, every index zero.
        let six = 3u128 | ((1u128 << 30) - 1) << 5;
        let b = six.to_le_bytes();
        assert_eq!(
            Bc::Six(false).texel(&b, 0, 0),
            [65504.0, 65504.0, 65504.0, 1.0]
        );
        // Mode 6: endpoint 0 all ones with its p-bit, endpoint 1 zero, and
        // texel 15's four index bits all ones.
        let mut seven = 1u128 << 6;
        for c in 0..4 {
            seven |= 0x7f << (7 + 14 * c);
        }
        seven |= 1 << 63;
        seven |= 0xf << 124;
        let b = seven.to_le_bytes();
        assert_eq!(Bc::Seven(false).texel(&b, 0, 0), [1.0; 4]);
        assert_eq!(Bc::Seven(false).texel(&b, 3, 3), [0.0; 4]);
    }
}
