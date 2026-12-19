//! IEEE 754 float operations that `core` does not provide.
//!
//! `stel-sim` needs exact rounding, single-precision FMA, `f64` square root,
//! `exp2`, `log2`, and reduced-range `sin`/`cos` (on `[-pi/4, pi/4]` after
//! quarter-turn reduction). Every routine matches `std` over the simulator's
//! inputs.

const F32_SIGN: u32 = 0x8000_0000;
const F32_QUIET: u32 = 0x0040_0000;
const F64_SIGN: u64 = 0x8000_0000_0000_0000;
const F64_QUIET: u64 = 0x0008_0000_0000_0000;

pub(crate) fn f32_of_f16(h: u16) -> f32 {
    let sign = u32::from(h & 0x8000) << 16;
    let (exp, frac) = (u32::from(h >> 10) & 31, u32::from(h & 0x3ff));
    let magnitude = match exp {
        // A subnormal half is its fraction in units of 2^-24.
        0 => (frac as f32 * f32::from_bits(0x3380_0000)).to_bits(),
        31 => 0x7f80_0000 | (frac << 13),
        _ => ((exp + 112) << 23) | (frac << 13),
    };
    f32::from_bits(sign | magnitude)
}

pub(crate) fn f16_of_f32(x: f32) -> u16 {
    let bits = x.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let (exp, frac) = (((bits >> 23) & 0xff) as i32, bits & 0x7f_ffff);
    if exp == 255 {
        return sign | 0x7c00 | if frac != 0 { 0x200 } else { 0 };
    }
    let e = exp - 112;
    if e >= 31 {
        return sign | 0x7c00;
    }
    // The significand with its leading one, and how far down it moves: 13
    // bits into a normal half's fraction, more into a subnormal's.
    let (m, shift) = (frac | 0x80_0000, if e >= 1 { 13 } else { 14 - e });
    if exp == 0 || shift > 25 {
        return sign;
    }
    let kept = m >> shift;
    let lost = m & ((1 << shift) - 1);
    let half = 1 << (shift - 1);
    let up = lost > half || (lost == half && kept & 1 == 1);
    // A normal half's leading one adds to an exponent field one less; a
    // carry out of the fraction rounds into the exponent, up to infinity.
    let base = if e >= 1 { (e as u32 - 1) << 10 } else { 0 };
    sign | (base + kept + u32::from(up)) as u16
}

/// OCP FP8 E4M3FN (bias 7, no infinities, `0x7f`/`0xff` NaN) to f32.
pub(crate) fn f32_of_fp8(b: u8) -> f32 {
    let sign = u32::from(b & 0x80) << 24;
    let (exp, frac) = (u32::from((b >> 3) & 0xf), u32::from(b & 0x7));
    let magnitude = match (exp, frac) {
        (0, _) => (frac as f32 * f32::from_bits(0x3b00_0000)).to_bits(),
        (15, 7) => 0x7fc0_0000,
        _ => ((exp + 120) << 23) | (frac << 20),
    };
    f32::from_bits(sign | magnitude)
}

/// OCP BF8 E5M2 (bias 15, IEEE-like infinities and NaNs) to f32.
pub(crate) fn f32_of_bf8(b: u8) -> f32 {
    let sign = u32::from(b & 0x80) << 24;
    let (exp, frac) = (u32::from((b >> 2) & 0x1f), u32::from(b & 0x3));
    let magnitude = match exp {
        0 => (frac as f32 * f32::from_bits(0x3780_0000)).to_bits(),
        31 => 0x7f80_0000 | (frac << 21),
        _ => ((exp + 112) << 23) | (frac << 21),
    };
    f32::from_bits(sign | magnitude)
}

/// f32 to OCP FP8 E4M3FN, round to nearest even (overflow/Inf -> NaN).
pub(crate) fn fp8_of_f32(x: f32) -> u8 {
    let bits = x.to_bits();
    let sign = ((bits >> 24) & 0x80) as u8;
    let (exp, frac) = (((bits >> 23) & 0xff) as i32, bits & 0x7f_ffff);
    if exp == 255 {
        return sign | 0x7f;
    }
    let e = exp - 120;
    if e >= 16 {
        return sign | 0x7f;
    }
    let (m, shift) = (frac | 0x80_0000, if e >= 1 { 20 } else { 21 - e });
    if exp == 0 || shift > 25 {
        return sign;
    }
    let kept = m >> shift;
    let lost = m & ((1 << shift) - 1);
    let half = 1 << (shift - 1);
    let up = lost > half || (lost == half && kept & 1 == 1);
    let base = if e >= 1 { (e as u32 - 1) << 3 } else { 0 };
    let mag = (base + kept + u32::from(up)).min(0x7f);
    sign | mag as u8
}

/// f32 to OCP BF8 E5M2, round to nearest even.
pub(crate) fn bf8_of_f32(x: f32) -> u8 {
    let bits = x.to_bits();
    let sign = ((bits >> 24) & 0x80) as u8;
    let (exp, frac) = (((bits >> 23) & 0xff) as i32, bits & 0x7f_ffff);
    if exp == 255 {
        return sign | 0x7c | if frac != 0 { 0x02 } else { 0 };
    }
    let e = exp - 112;
    if e >= 31 {
        return sign | 0x7c;
    }
    let (m, shift) = (frac | 0x80_0000, if e >= 1 { 21 } else { 22 - e });
    if exp == 0 || shift > 25 {
        return sign;
    }
    let kept = m >> shift;
    let lost = m & ((1 << shift) - 1);
    let half = 1 << (shift - 1);
    let up = lost > half || (lost == half && kept & 1 == 1);
    let base = if e >= 1 { (e as u32 - 1) << 2 } else { 0 };
    sign | (base + kept + u32::from(up)) as u8
}

pub(crate) fn trunc_f32(x: f32) -> f32 {
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127;
    if exp >= 23 {
        return if x.is_nan() {
            f32::from_bits(bits | F32_QUIET)
        } else {
            x
        };
    }
    if exp < 0 {
        return f32::from_bits(bits & F32_SIGN);
    }
    let mask = (1u32 << (23 - exp)) - 1;
    f32::from_bits(bits & !mask)
}

pub(crate) fn floor_f32(x: f32) -> f32 {
    let t = trunc_f32(x);
    if x < t { t - 1.0 } else { t }
}

pub(crate) fn ceil_f32(x: f32) -> f32 {
    let t = trunc_f32(x);
    if x > t { t + 1.0 } else { t }
}

pub(crate) fn round_ties_even_f32(x: f32) -> f32 {
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127;
    if exp >= 23 {
        return if x.is_nan() {
            f32::from_bits(bits | F32_QUIET)
        } else {
            x
        };
    }
    if exp < -1 {
        return f32::from_bits(bits & F32_SIGN);
    }
    if exp == -1 {
        return if bits & 0x007f_ffff == 0 {
            f32::from_bits(bits & F32_SIGN)
        } else {
            f32::from_bits((bits & F32_SIGN) | 0x3f80_0000)
        };
    }
    let frac_bits = 23 - exp;
    let half = 1u32 << (frac_bits - 1);
    let mask = (1u32 << frac_bits) - 1;
    let frac = bits & mask;
    let lsb = (bits >> frac_bits) & 1;
    let truncated = bits & !mask;
    if frac > half || (frac == half && lsb != 0) {
        f32::from_bits(truncated + (1u32 << frac_bits))
    } else {
        f32::from_bits(truncated)
    }
}

pub(crate) fn fract_f32(x: f32) -> f32 {
    x - trunc_f32(x)
}

pub(crate) fn trunc_f64(x: f64) -> f64 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32 - 1023;
    if exp >= 52 {
        return if x.is_nan() {
            f64::from_bits(bits | F64_QUIET)
        } else {
            x
        };
    }
    if exp < 0 {
        return f64::from_bits(bits & F64_SIGN);
    }
    let mask = (1u64 << (52 - exp)) - 1;
    f64::from_bits(bits & !mask)
}

pub(crate) fn floor_f64(x: f64) -> f64 {
    let t = trunc_f64(x);
    if x < t { t - 1.0 } else { t }
}

pub(crate) fn ceil_f64(x: f64) -> f64 {
    let t = trunc_f64(x);
    if x > t { t + 1.0 } else { t }
}

pub(crate) fn round_ties_even_f64(x: f64) -> f64 {
    let t = trunc_f64(x);
    let left = x - t;
    let odd = trunc_f64(t / 2.0) * 2.0 != t;
    let out = left.abs() > 0.5 || (left.abs() == 0.5 && odd);
    if out { t + 1.0f64.copysign(x) } else { t }
}

pub(crate) fn fract_f64(x: f64) -> f64 {
    x - trunc_f64(x)
}

/// Round to nearest integer, ties away from zero (`f64::round`).
pub(crate) fn round_f64(x: f64) -> f64 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32 - 1023;
    if exp >= 52 {
        return if x.is_nan() {
            f64::from_bits(bits | F64_QUIET)
        } else {
            x
        };
    }
    if exp < -1 {
        return f64::from_bits(bits & F64_SIGN);
    }
    if exp == -1 {
        return f64::from_bits((bits & F64_SIGN) | 0x3ff0_0000_0000_0000);
    }
    let frac_bits = 52 - exp;
    let half = 1u64 << (frac_bits - 1);
    let mask = (1u64 << frac_bits) - 1;
    let truncated = bits & !mask;
    if bits & mask >= half {
        f64::from_bits(truncated + (1u64 << frac_bits))
    } else {
        f64::from_bits(truncated)
    }
}

/// Exact IEEE 754 single-precision fused multiply-add via round-to-odd in `f64`
/// (Boldo & Melquiond 2008): `a * b` is exact in `f64` (48 <= 53 bits), and
/// TwoSum gives the exact error `e` of `ab + c`; nudging an even `s` by 1 ulp
/// toward `e` eliminates double rounding when narrowing to `f32`.
pub(crate) fn fma_f32(a: f32, b: f32, c: f32) -> f32 {
    let ab = f64::from(a) * f64::from(b);
    let cf = f64::from(c);
    if !a.is_finite() || !b.is_finite() || !c.is_finite() {
        return (ab + cf) as f32;
    }
    let s = ab + cf;
    let v = s - ab;
    let e = (ab - (s - v)) + (cf - v);
    let mut bits = s.to_bits();
    if e != 0.0 && bits & 1 == 0 {
        if (e > 0.0) == (s > 0.0) {
            bits += 1;
        } else {
            bits -= 1;
        }
    }
    f64::from_bits(bits) as f32
}

fn scaled(x: f64) -> (u128, i32) {
    let bits = x.to_bits();
    let (e, frac) = (
        (bits >> 52 & 0x7ff) as i32,
        u128::from(bits & ((1 << 52) - 1)),
    );
    if e == 0 {
        (frac, -1074)
    } else {
        (frac | 1 << 52, e - 1075)
    }
}

fn shr_sticky(x: u128, n: u32) -> u128 {
    match n {
        0 => x,
        128.. => u128::from(x != 0),
        _ => x >> n | u128::from(x << (128 - n) != 0),
    }
}

/// Exact fused multiply-add: the product is whole in 106 bits, and the
/// smaller term shifts down with a sticky bit, so the sum rounds once.
pub(crate) fn fma_f64(a: f64, b: f64, c: f64) -> f64 {
    let finite = a.is_finite() && b.is_finite();
    if !finite || c.is_nan() || a == 0.0 || b == 0.0 {
        return a * b + c;
    }
    if c.is_infinite() {
        return c;
    }
    if c == 0.0 {
        return a * b;
    }
    let ((am, ae), (bm, be)) = (scaled(a), scaled(b));
    let top = |m: u128, e: i32| {
        let up = m.leading_zeros() - 2;
        (m << up, e - up as i32)
    };
    let (mut x, mut y) = (top(am * bm, ae + be), top(scaled(c).0, scaled(c).1));
    let mut negative = a.is_sign_negative() != b.is_sign_negative();
    let differ = negative != c.is_sign_negative();
    if (y.1, y.0) > (x.1, x.0) {
        (x, y) = (y, x);
        negative = c.is_sign_negative();
    }
    let low = shr_sticky(y.0, (x.1 - y.1) as u32);
    let sum = if differ { x.0 - low } else { x.0 + low };
    if sum == 0 {
        return 0.0;
    }
    let last = (x.1 + 127 - sum.leading_zeros() as i32 - 52).max(-1074);
    let quarters = match last - 2 - x.1 {
        down @ 0.. => shr_sticky(sum, down as u32),
        up => sum << -up,
    };
    let (kept, left) = ((quarters >> 2) as u64, quarters & 3);
    let m = kept + u64::from(left > 2 || (left == 2 && kept & 1 == 1));
    let exponent = if m < 1 << 52 { 0 } else { (last + 1075) as u64 };
    let bits = (exponent << 52) + (m - (exponent.min(1) << 52));
    f64::from_bits(bits.min(f64::INFINITY.to_bits()) | u64::from(negative) << 63)
}

/// Exact IEEE 754 binary64 square root via `u128::isqrt`.
pub(crate) fn sqrt_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::from_bits(x.to_bits() | F64_QUIET);
    }
    if x == 0.0 {
        return x;
    }
    if x < 0.0 {
        return f64::NAN;
    }
    if x.is_infinite() {
        return x;
    }
    let bits = x.to_bits();
    let raw_exp = ((bits >> 52) & 0x7ff) as i32;
    let (mut exp, mut sig) = if raw_exp == 0 {
        let m = bits & ((1u64 << 52) - 1);
        let shift = m.leading_zeros() as i32 - 11;
        (-1022 - shift, m << shift)
    } else {
        (raw_exp - 1023, (1u64 << 52) | (bits & ((1u64 << 52) - 1)))
    };
    if exp & 1 != 0 {
        sig <<= 1;
        exp -= 1;
    }
    let out_exp = exp / 2;
    // `sig << 54` is even, so its integer square root cannot land on an exact
    // odd half-ulp tie: guard bit 1 always means strictly above the midpoint.
    let q = ((sig as u128) << 54).isqrt();
    let m = (q >> 1) as u64 + (q & 1) as u64;
    f64::from_bits((((out_exp + 1023) as u64) << 52) | (m & ((1u64 << 52) - 1)))
}

/// `x * 2^k`, rounded once, as musl's `scalbn`.
pub(crate) fn ldexp_f64(x: f64, k: i32) -> f64 {
    let (up, down) = (f64::from_bits(0x7fe << 52), f64::from_bits(0x036 << 52));
    let (mut x, mut k) = (x, k);
    for _ in 0..2 {
        if k > 1023 {
            x *= up;
            k -= 1023;
        } else if k < -1022 {
            x *= down;
            k += 969;
        }
    }
    x * f64::from_bits(((k.clamp(-1022, 1023) + 1023) as u64) << 52)
}

/// `x * 2^k` rounded once: for `|k| <= 400` the product is exact in a
/// double, and a larger `k` ends where 400 does.
pub(crate) fn ldexp_f32(x: f32, k: i32) -> f32 {
    (f64::from(x) * f64::from_bits(((k.clamp(-400, 400) + 1023) as u64) << 52)) as f32
}

pub(crate) fn frexp_f64(x: f64) -> (f64, i32) {
    if x == 0.0 || !x.is_finite() {
        return (x, 0);
    }
    let (x, below) = match x.is_subnormal() {
        true => (x * f64::from_bits(0x435 << 52), 54),
        false => (x, 0),
    };
    let b = x.to_bits();
    let e = (b >> 52 & 0x7ff) as i32 - 1022 - below;
    (f64::from_bits(b & !(0x7ff << 52) | 1022 << 52), e)
}

/// `2^x` in `f64` to full 53-bit precision: range-reduced to `|r| <= 0.5` so
/// `|r * ln(2)| <= 0.3466`, where a degree-14 Taylor polynomial is exact within
/// 0.001 ulp of `f64`.
pub(crate) fn exp2_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::from_bits(x.to_bits() | F64_QUIET);
    }
    if x >= 1024.0 {
        return f64::INFINITY;
    }
    if x <= -1075.0 {
        return 0.0;
    }
    let k = round_f64(x);
    let t = (x - k) * core::f64::consts::LN_2;
    // Horner evaluation of sum_{n=0}^{14} t^n / n!.
    let mut p = 1.0 / 87_178_291_200.0;
    for inv in [
        1.0 / 6_227_020_800.0,
        1.0 / 479_001_600.0,
        1.0 / 39_916_800.0,
        1.0 / 3_628_800.0,
        1.0 / 362_880.0,
        1.0 / 40_320.0,
        1.0 / 5_040.0,
        1.0 / 720.0,
        1.0 / 120.0,
        1.0 / 24.0,
        1.0 / 6.0,
        0.5,
        1.0,
        1.0,
    ] {
        p = p * t + inv;
    }
    ldexp_f64(p, k as i32)
}

/// `log2(x)` in `f64` to full 53-bit precision: normalizes `x = m * 2^e` with
/// `m` in `[sqrt(1/2), sqrt(2))` so `|u| = |(m-1)/(m+1)| <= 0.1716`, where the
/// odd series `2u * sum(u^(2k)/(2k+1))` through `k = 11` is exact within 0.002
/// ulp of `f64`.
pub(crate) fn log2_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::from_bits(x.to_bits() | F64_QUIET);
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x < 0.0 {
        return f64::NAN;
    }
    if x.is_infinite() {
        return f64::INFINITY;
    }
    let bits = x.to_bits();
    let raw_exp = ((bits >> 52) & 0x7ff) as i32;
    let (mut e, mut m) = if raw_exp == 0 {
        let mant = bits & ((1u64 << 52) - 1);
        let shift = mant.leading_zeros() as i32 - 11;
        let norm = (mant << shift) & ((1u64 << 52) - 1);
        (-1022 - shift, f64::from_bits(0x3ff0_0000_0000_0000 | norm))
    } else {
        (
            raw_exp - 1023,
            f64::from_bits(0x3ff0_0000_0000_0000 | (bits & ((1u64 << 52) - 1))),
        )
    };
    if m >= core::f64::consts::SQRT_2 {
        m *= 0.5;
        e += 1;
    }
    let u = (m - 1.0) / (m + 1.0);
    let s = u * u;
    let mut p = 1.0 / 23.0;
    for d in [21.0, 19.0, 17.0, 15.0, 13.0, 11.0, 9.0, 7.0, 5.0, 3.0, 1.0] {
        p = p * s + 1.0 / d;
    }
    let ln_m = 2.0 * u * p;
    f64::from(e) + ln_m * core::f64::consts::LOG2_E
}

/// `sin(th)` for `|th| <= pi/4`: Taylor series through `th^19 / 19!` (< 1e-3 ulp).
pub(crate) fn sin_reduced(th: f64) -> f64 {
    let s = th * th;
    let mut p = -1.0 / 121_645_100_408_832_000.0;
    for c in [
        1.0 / 355_687_428_096_000.0,
        -1.0 / 1_307_674_368_000.0,
        1.0 / 6_227_020_800.0,
        -1.0 / 39_916_800.0,
        1.0 / 362_880.0,
        -1.0 / 5_040.0,
        1.0 / 120.0,
        -1.0 / 6.0,
        1.0,
    ] {
        p = p * s + c;
    }
    th * p
}

/// `cos(th)` for `|th| <= pi/4`: Taylor series through `th^20 / 20!` (< 1e-3 ulp).
pub(crate) fn cos_reduced(th: f64) -> f64 {
    let s = th * th;
    let mut p = 1.0 / 2_432_902_008_176_640_000.0;
    for c in [
        -1.0 / 6_402_373_705_728_000.0,
        1.0 / 20_922_789_888_000.0,
        -1.0 / 87_178_291_200.0,
        1.0 / 479_001_600.0,
        -1.0 / 3_628_800.0,
        1.0 / 40_320.0,
        -1.0 / 720.0,
        1.0 / 24.0,
        -0.5,
        1.0,
    ] {
        p = p * s + c;
    }
    p
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    #[test]
    fn halves_widen_exactly_and_floats_narrow_to_the_nearest() {
        assert_eq!(f32_of_f16(0x3c00), 1.0);
        assert_eq!(f32_of_f16(0x7bff), 65504.0);
        assert_eq!(f32_of_f16(0x0001), f32::from_bits(0x3380_0000));
        assert_eq!(f32_of_f16(0xfc00), f32::NEG_INFINITY);
        assert!(f32_of_f16(0x7e01).is_nan() && f16_of_f32(f32::NAN) & 0x7c00 == 0x7c00);
        assert_eq!(f16_of_f32(65520.0), 0x7c00);
        assert_eq!(f16_of_f32(f32::from_bits(1)), 0);
        for h in 0..0x7c00u16 {
            let (lo, hi) = (f32_of_f16(h), f32_of_f16(h + 1));
            assert_eq!(f16_of_f32(lo), h);
            assert_eq!(f16_of_f32(-lo), h | 0x8000);
            let mid = lo + (hi - lo) / 2.0;
            if hi.is_finite() {
                assert_eq!(f16_of_f32(mid), h + (h & 1), "midway above {h:#x}");
                assert_eq!(f16_of_f32(f32::from_bits(mid.to_bits() - 1)), h);
                assert_eq!(f16_of_f32(f32::from_bits(mid.to_bits() + 1)), h + 1);
            }
        }
    }

    fn sample_f32s() -> Vec<f32> {
        let mut xs = Vec::new();
        for bits in [
            0x0000_0000u32,
            0x8000_0000,
            0x0000_0001,
            0x8000_0001,
            0x007f_ffff,
            0x807f_ffff,
            0x0080_0000,
            0x8080_0000,
            0x3eff_ffff,
            0x3f00_0000,
            0x3f00_0001,
            0xbf00_0000,
            0xbf00_0001,
            0x3f7f_ffff,
            0x3f80_0000,
            0x3fc0_0000,
            0xbfc0_0000,
            0x4000_0000,
            0x4020_0000,
            0xc020_0000,
            0x4aff_ffff,
            0x4b00_0000,
            0x4b00_0001,
            0xcb00_0000,
            0x7f7f_ffff,
            0xff7f_ffff,
            0x7f80_0000,
            0xff80_0000,
            0x7fc0_0000,
            0xffc0_0000,
            0x7f80_0001,
        ] {
            xs.push(f32::from_bits(bits));
        }
        // Dense sweep across all exponent buckets (every 32768th bit pattern).
        let mut b = 0u32;
        loop {
            xs.push(f32::from_bits(b));
            let Some(next) = b.checked_add(0x0000_8000) else {
                break;
            };
            b = next;
        }
        // Dense sweep around small integers and half-integers.
        for i in -512..=512 {
            let base = (i as f32) * 0.125;
            for delta in [-2i32, -1, 0, 1, 2] {
                xs.push(f32::from_bits(base.to_bits().wrapping_add_signed(delta)));
            }
        }
        xs
    }

    fn same_f32(a: f32, b: f32) -> bool {
        (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
    }

    fn same_f64(a: f64, b: f64) -> bool {
        (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
    }

    #[test]
    fn rounding_matches_std_over_dense_sweep() {
        for x in sample_f32s() {
            assert!(
                same_f32(trunc_f32(x), x.trunc()),
                "trunc_f32({x:?} / {:#x})",
                x.to_bits()
            );
            assert!(
                same_f32(floor_f32(x), x.floor()),
                "floor_f32({x:?} / {:#x})",
                x.to_bits()
            );
            assert!(
                same_f32(ceil_f32(x), x.ceil()),
                "ceil_f32({x:?} / {:#x})",
                x.to_bits()
            );
            assert!(
                same_f32(round_ties_even_f32(x), x.round_ties_even()),
                "round_ties_even_f32({x:?} / {:#x}): got {:#x} want {:#x}",
                x.to_bits(),
                round_ties_even_f32(x).to_bits(),
                x.round_ties_even().to_bits(),
            );
            assert!(
                same_f32(fract_f32(x), x.fract()),
                "fract_f32({x:?} / {:#x})",
                x.to_bits()
            );
            let d = f64::from(x);
            assert!(same_f64(trunc_f64(d), d.trunc()), "trunc_f64({d:?})");
            assert!(same_f64(fract_f64(d), d.fract()), "fract_f64({d:?})");
            assert!(same_f64(round_f64(d), d.round()), "round_f64({d:?})");
        }
        // Dense f64 half-integer and high-exponent cases.
        for d in [
            0.0,
            -0.0,
            0.49999999999999994,
            0.5,
            -0.5,
            1.5,
            -1.5,
            2.5,
            -2.5,
            f64::from_bits(1),
            f64::from_bits(F64_SIGN | 1),
            (1u64 << 52) as f64 - 0.5,
            (1u64 << 52) as f64,
            f64::MAX,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ] {
            assert!(same_f64(trunc_f64(d), d.trunc()));
            assert!(same_f64(fract_f64(d), d.fract()));
            assert!(same_f64(round_f64(d), d.round()));
        }
    }

    #[test]
    fn a_double_fma_and_rounding_match_std() {
        let mut s = 0x0123_4567_89ab_cdefu64;
        let mut next = || {
            s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = s;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        let near = |bits: u64, e: u64| bits & !(0x7ff << 52) | (e & 0x7ff) << 52;
        for round in 0..300_000 {
            let [a, b, c, e] = [(); 4].map(|()| next());
            let bits = match round % 4 {
                0 => [a, b, c],
                1 => [
                    near(a, 1023 + e % 8),
                    near(b, 1023 + (e >> 8) % 8),
                    near(c, 1023 + (e >> 16) % 24),
                ],
                2 => [
                    near(a, 1 + e % 60),
                    near(b, 1023 - (e >> 8) % 60),
                    near(c, (e >> 16) % 60),
                ],
                _ => [
                    near(a, 2046 - e % 4),
                    near(b, 1023 + (e >> 8) % 4),
                    near(c, 2046 - (e >> 16) % 4),
                ],
            };
            let few = |x: u64| {
                if e >> 40 & 1 == 0 {
                    x
                } else {
                    x & !((1 << (e >> 44 & 63).min(52)) - 1)
                }
            };
            let a = f64::from_bits(few(bits[0]));
            let b = f64::from_bits(few(bits[1]));
            let c = f64::from_bits(few(bits[2]));
            assert!(
                same_f64(fma_f64(a, b, c), a.mul_add(b, c)),
                "fma({:#x}, {:#x}, {:#x}): got {:#x} want {:#x}",
                a.to_bits(),
                b.to_bits(),
                c.to_bits(),
                fma_f64(a, b, c).to_bits(),
                a.mul_add(b, c).to_bits(),
            );
            for x in [a, b, c, a * 4e-16, b * 4e-300] {
                assert!(same_f64(floor_f64(x), x.floor()), "floor_f64({x:?})");
                assert!(same_f64(ceil_f64(x), x.ceil()), "ceil_f64({x:?})");
                let even = round_ties_even_f64(x);
                assert!(
                    same_f64(even, x.round_ties_even()),
                    "round_ties_even_f64({x:?})"
                );
            }
        }
        for x in [
            0.5,
            -0.5,
            1.5,
            -1.5,
            2.5,
            -2.5,
            0.0,
            -0.0,
            4503599627370495.5,
            f64::MAX,
        ] {
            assert!(
                same_f64(round_ties_even_f64(x), x.round_ties_even()),
                "{x:?}"
            );
            for [a, b, c] in [
                [x, x, -x * x],
                [x, 1.0, -x],
                [x, -0.0, 0.0],
                [x, f64::MIN_POSITIVE, 5e-324],
            ] {
                assert!(
                    same_f64(fma_f64(a, b, c), a.mul_add(b, c)),
                    "fma({a:?}, {b:?}, {c:?})"
                );
            }
        }
    }

    #[test]
    fn fma_matches_std_including_double_rounding_traps() {
        // Hand-worked double-rounding traps (`a = (1 + 2^-23) * 2^-12`,
        // `b = (1 - 2^-23) * 2^-12`, so `a * b = 2^-24 - 2^-70`):
        // - `c + a * b` with `c = 1 + 2^-23` sits 2^-70 below the midpoint
        //   between 0x3f80_0001 and 0x3f80_0002 (tests `bits -= 1`).
        // - `c + a * (-b)` with `c = 1 + 2^-23` sits 2^-70 above the midpoint
        //   between 0x3f80_0000 and 0x3f80_0001 (tests `bits += 1`).
        let a_trap = (1.0f32 + f32::from_bits(0x3400_0000)) * f32::from_bits(0x3980_0000);
        let b_trap = (1.0f32 - f32::from_bits(0x3400_0000)) * f32::from_bits(0x3980_0000);
        let c_trap = f32::from_bits(0x3f80_0001);
        let traps = [
            [a_trap, b_trap, c_trap],
            [a_trap, -b_trap, c_trap],
            [-a_trap, b_trap, -c_trap],
            [-a_trap, -b_trap, -c_trap],
            [0.0, -0.0, -0.0],
            [0.0, 0.0, -0.0],
            [-0.0, 0.0, -0.0],
            [1.0, -1.0, 1.0],
            [f32::MAX, f32::MAX, -f32::MAX],
            [f32::INFINITY, 0.0, 1.0],
            [f32::INFINITY, 1.0, f32::NEG_INFINITY],
        ];
        for [a, b, c] in traps {
            assert!(
                same_f32(fma_f32(a, b, c), a.mul_add(b, c)),
                "fma trap ({:#x}, {:#x}, {:#x}): got {:#x} want {:#x}",
                a.to_bits(),
                b.to_bits(),
                c.to_bits(),
                fma_f32(a, b, c).to_bits(),
                a.mul_add(b, c).to_bits(),
            );
        }
        let mut s = 0x1234_5678_9abc_def0u64;
        let mut next_u32 = || {
            s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = s;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            (z ^ (z >> 31)) as u32
        };
        for _ in 0..100_000 {
            let a = f32::from_bits(next_u32());
            let b = f32::from_bits(next_u32());
            let c = f32::from_bits(next_u32());
            assert!(
                same_f32(fma_f32(a, b, c), a.mul_add(b, c)),
                "fma({:#x}, {:#x}, {:#x}): got {:#x} want {:#x}",
                a.to_bits(),
                b.to_bits(),
                c.to_bits(),
                fma_f32(a, b, c).to_bits(),
                a.mul_add(b, c).to_bits(),
            );
        }
    }

    #[test]
    fn sqrt_and_transcendentals_match_std_over_dense_sweep() {
        for x in sample_f32s() {
            let d = f64::from(x);
            assert!(
                same_f64(sqrt_f64(d), d.sqrt()),
                "sqrt_f64({d:?}): got {:#x} want {:#x}",
                sqrt_f64(d).to_bits(),
                d.sqrt().to_bits(),
            );
            assert!(
                same_f32(exp2_f64(d) as f32, d.exp2() as f32),
                "exp2_f64({x:?}): got {:#x} want {:#x}",
                (exp2_f64(d) as f32).to_bits(),
                (d.exp2() as f32).to_bits(),
            );
            assert!(
                same_f32(log2_f64(d) as f32, d.log2() as f32),
                "log2_f64({x:?}): got {:#x} want {:#x}",
                (log2_f64(d) as f32).to_bits(),
                (d.log2() as f32).to_bits(),
            );
            assert!(
                same_f32((1.0 / sqrt_f64(d)) as f32, (1.0 / d.sqrt()) as f32),
                "rsq({x:?})",
            );
        }
        // f64 subnormals for sqrt_f64 and log2_f64.
        for bits in [
            1u64,
            2,
            3,
            (1u64 << 51),
            (1u64 << 52) - 1,
            1u64 << 52,
            0x7fef_ffff_ffff_ffff,
        ] {
            let d = f64::from_bits(bits);
            assert!(same_f64(sqrt_f64(d), d.sqrt()), "sqrt_f64({bits:#x})");
            let diff = (log2_f64(d) - d.log2()).abs();
            assert!(diff <= 2e-13, "log2_f64({bits:#x}): diff {diff}");
        }
        // Reduced sin/cos over [-pi/4, pi/4].
        for i in -20_000..=20_000 {
            let th = (i as f64 / 20_000.0) * core::f64::consts::FRAC_PI_4;
            assert!(
                same_f32(sin_reduced(th) as f32, th.sin() as f32),
                "sin_reduced({th:?})"
            );
            assert!(
                same_f32(cos_reduced(th) as f32, th.cos() as f32),
                "cos_reduced({th:?})"
            );
        }
    }

    #[test]
    fn fp8_and_bf8_roundtrip_all_finite_values() {
        for b in 0u8..=255 {
            let f = f32_of_fp8(b);
            if b & 0x7f == 0x7f {
                assert!(f.is_nan(), "fp8 {b:#x} must be NaN");
                assert_eq!(fp8_of_f32(f) & 0x7f, 0x7f);
            } else {
                assert_eq!(fp8_of_f32(f), b, "fp8 {b:#x} -> {f} roundtrip");
            }
            let bf = f32_of_bf8(b);
            if b & 0x7f > 0x7c {
                assert!(bf.is_nan(), "bf8 {b:#x} must be NaN");
                assert!(bf8_of_f32(bf) & 0x7f > 0x7c);
            } else {
                assert_eq!(bf8_of_f32(bf), b, "bf8 {b:#x} -> {bf} roundtrip");
            }
        }
        // E2M1 embedding values in E4M3FN and max finite 448.0.
        let e2m1: &[(u8, f32)] = &[
            (0x00, 0.0),
            (0x30, 0.5),
            (0x38, 1.0),
            (0x3c, 1.5),
            (0x40, 2.0),
            (0x44, 3.0),
            (0x48, 4.0),
            (0x4c, 6.0),
            (0x7e, 448.0),
        ];
        for &(byte, want) in e2m1 {
            assert_eq!(f32_of_fp8(byte), want);
            assert_eq!(f32_of_fp8(byte | 0x80), -want);
        }
    }
}
