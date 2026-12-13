//! What one lane of a VALU instruction computes.
//!
//! Semantics are AMD's RDNA4 ISA pseudocode (tinygrad's extraction,
//! `autogen/amd/rdna4/str_pcode.py`) and its prose: denormal modes (§7.2.4),
//! NaN rules (§13.3), the conversion notes of §16.8 and the functional
//! examples given for the transcendentals.

use alloc::format;

use stel_compiler::gfx12::decode::Op;

use crate::{SimError, math};

const SIGN: u32 = 0x8000_0000;
const QUIET: u32 = 0x0040_0000;
/// The NaN a float op makes from non-NaN inputs (§13.3, and every
/// transcendental example that yields NaN).
const DEFAULT_NAN: u32 = 0xffc0_0000;
const SIGN64: u64 = 1 << 63;
const QUIET64: u64 = 1 << 51;
const DEFAULT_NAN64: u64 = 0xfff8_0000_0000_0000;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Fp {
    keep_in: bool,
    keep_out: bool,
    keep_in_dp: bool,
    keep_out_dp: bool,
}

impl Fp {
    /// From `COMPUTE_PGM_RSRC1.FLOAT_MODE`: bits 1:0 single-precision
    /// rounding, 3:2 half- and double-precision rounding, 5:4
    /// single-precision denormals as { allow out, allow in }, 7:6 half and
    /// double ones the same way.
    pub(crate) fn from_float_mode(mode: u32) -> Result<Fp, SimError> {
        if mode & 0xf != 0 {
            return Err(SimError::Unsupported(format!(
                "round modes {:#x} (only nearest-even is modelled)",
                mode & 0xf
            )));
        }
        Ok(Fp {
            keep_in: mode & 0x10 != 0,
            keep_out: mode & 0x20 != 0,
            keep_in_dp: mode & 0x40 != 0,
            keep_out_dp: mode & 0x80 != 0,
        })
    }

    fn input(self, x: u32) -> u32 {
        if self.keep_in { x } else { flush(x) }
    }

    fn output(self, x: u32) -> u32 {
        if self.keep_out { x } else { flush(x) }
    }

    fn input16(self, h: u16) -> u16 {
        if self.keep_in_dp { h } else { flush16(h) }
    }

    fn output16(self, h: u16) -> u16 {
        if self.keep_out_dp { h } else { flush16(h) }
    }

    fn input64(self, x: u64) -> u64 {
        if self.keep_in_dp { x } else { flush64(x) }
    }

    fn output64(self, x: u64) -> u64 {
        if self.keep_out_dp { x } else { flush64(x) }
    }
}

fn is_nan(x: u32) -> bool {
    x & !SIGN > 0x7f80_0000
}

fn flush(x: u32) -> u32 {
    if x & 0x7f80_0000 == 0 { x & SIGN } else { x }
}

fn flush16(h: u16) -> u16 {
    if h & 0x7c00 == 0 { h & 0x8000 } else { h }
}

fn flush64(x: u64) -> u64 {
    if x & 0x7ff0_0000_0000_0000 == 0 {
        x & SIGN64
    } else {
        x
    }
}

fn f(x: u32) -> f32 {
    f32::from_bits(x)
}

fn d(x: u64) -> f64 {
    f64::from_bits(x)
}

/// An IEEE operation under §13.3: the first NaN source comes back quieted
/// with its sign, a NaN made from numbers is `DEFAULT_NAN`.
fn arith<const N: usize>(fp: Fp, s: [u32; N], op: impl Fn([f32; N]) -> f32) -> u32 {
    let s = s.map(|x| fp.input(x));
    if let Some(n) = s.iter().find(|x| is_nan(**x)) {
        return n | QUIET;
    }
    let r = op(s.map(f32::from_bits)).to_bits();
    if is_nan(r) { DEFAULT_NAN } else { fp.output(r) }
}

/// V_MIN_NUM_F32 / V_MAX_NUM_F32 pseudocode; denormals flush before the
/// comparison (§13.3).
fn min_max(fp: Fp, a: u32, b: u32, max: bool) -> u32 {
    let (a, b) = (fp.input(a), fp.input(b));
    let r = match (is_nan(a), is_nan(b)) {
        (true, true) => a | QUIET,
        (true, false) => b,
        (false, true) => a,
        (false, false) => {
            let zeros = f(a) == 0.0 && f(b) == 0.0;
            let first = if max {
                f(a) > f(b) || (zeros && a & SIGN == 0 && b & SIGN != 0)
            } else {
                f(a) < f(b) || (zeros && a & SIGN != 0 && b & SIGN == 0)
            };
            if first { a } else { b }
        }
    };
    fp.output(r)
}

fn round(fp: Fp, a: u32, op: fn(f32) -> f32) -> u32 {
    let a = fp.input(a);
    if is_nan(a) {
        return a | QUIET;
    }
    fp.output(op(f(a)).to_bits())
}

/// EXP, LOG, RCP, RSQ and SQRT flush input and output denormals whatever
/// the mode (§7.2.4). Hardware is within 1 ulp; no reference fixes its
/// bits, so this is the f64 result rounded once.
fn approx(a: u32, op: fn(f64) -> f64) -> u32 {
    let a = flush(a);
    if is_nan(a) {
        return a | QUIET;
    }
    let r = (op(f64::from(f(a))) as f32).to_bits();
    if is_nan(r) { DEFAULT_NAN } else { flush(r) }
}

/// V_SIN_F32 / V_COS_F32: the input counts turns. Whole quarter turns are
/// split off exactly so the examples of §16.8 hold bit for bit
/// (sin(0.25) = 1, cos(0.25) = +0, sin(-MaxFloat) = +0, sin(-0) = -0);
/// the remainder is f64 trigonometry rounded once.
fn turns(fp: Fp, a: u32, cos: bool) -> u32 {
    let a = fp.input(a);
    if is_nan(a) {
        return a | QUIET;
    }
    let x = f64::from(f(a));
    if x.is_infinite() {
        return DEFAULT_NAN;
    }
    let t = math::fract_f64(x);
    let q = math::round_f64(t * 4.0);
    let r = t - q * 0.25;
    let k = (q as i64 + i64::from(cos)).rem_euclid(4);
    if r == 0.0 {
        return match k {
            0 if x == 0.0 => a,
            1 => 1.0f32.to_bits(),
            3 => (-1.0f32).to_bits(),
            _ => 0,
        };
    }
    let th = core::f64::consts::TAU * r;
    let v = match k {
        0 => math::sin_reduced(th),
        1 => math::cos_reduced(th),
        2 => -math::sin_reduced(th),
        _ => -math::cos_reduced(th),
    };
    fp.output((v as f32).to_bits())
}

fn holds(op: Op, o: Option<core::cmp::Ordering>) -> bool {
    use core::cmp::Ordering::{Equal, Greater, Less};
    match op {
        Op::VCmpEqF32 => o == Some(Equal),
        Op::VCmpLgF32 => matches!(o, Some(Less | Greater)),
        Op::VCmpLtF32 => o == Some(Less),
        Op::VCmpLeF32 => matches!(o, Some(Less | Equal)),
        Op::VCmpGtF32 => o == Some(Greater),
        Op::VCmpGeF32 => matches!(o, Some(Greater | Equal)),
        Op::VCmpOF32 => o.is_some(),
        Op::VCmpUF32 => o.is_none(),
        Op::VCmpNgeF32 => !matches!(o, Some(Greater | Equal)),
        Op::VCmpNlgF32 => !matches!(o, Some(Less | Greater)),
        Op::VCmpNgtF32 => o != Some(Greater),
        Op::VCmpNleF32 => !matches!(o, Some(Less | Equal)),
        Op::VCmpNeqF32 => o != Some(Equal),
        _ => o != Some(Less),
    }
}

fn single_compare(op: Op) -> Option<Op> {
    Some(match op {
        Op::VCmpEqF64 => Op::VCmpEqF32,
        Op::VCmpLgF64 => Op::VCmpLgF32,
        Op::VCmpLtF64 => Op::VCmpLtF32,
        Op::VCmpLeF64 => Op::VCmpLeF32,
        Op::VCmpGtF64 => Op::VCmpGtF32,
        Op::VCmpGeF64 => Op::VCmpGeF32,
        Op::VCmpNeqF64 => Op::VCmpNeqF32,
        _ => return None,
    })
}

fn icmp(op: Op, a: u32, b: u32) -> bool {
    let (i, j) = (a as i32, b as i32);
    match op {
        Op::VCmpEqI32 | Op::VCmpEqU32 => a == b,
        Op::VCmpNeI32 | Op::VCmpNeU32 => a != b,
        Op::VCmpLtI32 => i < j,
        Op::VCmpLeI32 => i <= j,
        Op::VCmpGtI32 => i > j,
        Op::VCmpGeI32 => i >= j,
        Op::VCmpLtU32 => a < b,
        Op::VCmpLeU32 => a <= b,
        Op::VCmpGtU32 => a > b,
        _ => a >= b,
    }
}

pub(crate) fn is_fcmp(op: Op) -> bool {
    matches!(
        op,
        Op::VCmpEqF32
            | Op::VCmpLgF32
            | Op::VCmpLtF32
            | Op::VCmpLeF32
            | Op::VCmpGtF32
            | Op::VCmpGeF32
            | Op::VCmpOF32
            | Op::VCmpUF32
            | Op::VCmpNgeF32
            | Op::VCmpNlgF32
            | Op::VCmpNgtF32
            | Op::VCmpNleF32
            | Op::VCmpNeqF32
            | Op::VCmpNltF32
    )
}

pub(crate) fn is_icmp(op: Op) -> bool {
    matches!(
        op,
        Op::VCmpEqI32
            | Op::VCmpNeI32
            | Op::VCmpLtI32
            | Op::VCmpLeI32
            | Op::VCmpGtI32
            | Op::VCmpGeI32
            | Op::VCmpEqU32
            | Op::VCmpNeU32
            | Op::VCmpLtU32
            | Op::VCmpLeU32
            | Op::VCmpGtU32
            | Op::VCmpGeU32
    )
}

/// Sources read as f32, so VOP3 abs and neg apply. v_cndmask takes them
/// too, as sign-bit operations on its two data sources.
pub(crate) fn float_sources(op: Op) -> bool {
    is_fcmp(op)
        || float_result(op)
        || matches!(op, Op::VCvtU32F32 | Op::VCvtI32F32 | Op::VCndmaskB32)
        || op.valu_dwords().1[0] == 2
        || op == Op::VCvtF64F32
}

/// The result is a half, written to the low half of the destination,
/// which keeps its high half (true16).
pub(crate) fn low_half_result(op: Op) -> bool {
    op == Op::VCvtF16F32
}

/// Results are f32, so VOP3 omod and clamp apply.
pub(crate) fn float_result(op: Op) -> bool {
    matches!(
        op,
        Op::VAddF32
            | Op::VSubF32
            | Op::VSubrevF32
            | Op::VMulF32
            | Op::VFmacF32
            | Op::VFmaF32
            | Op::VMinNumF32
            | Op::VMaxNumF32
            | Op::VCvtF32I32
            | Op::VCvtF32U32
            | Op::VTruncF32
            | Op::VCeilF32
            | Op::VRndneF32
            | Op::VFloorF32
    ) || approximate(op)
}

pub(crate) fn approximate(op: Op) -> bool {
    matches!(
        op,
        Op::VExpF32
            | Op::VLogF32
            | Op::VRcpF32
            | Op::VRsqF32
            | Op::VSqrtF32
            | Op::VSinF32
            | Op::VCosF32
    )
}

/// Output modifiers of §7.2.3.1: omod scales (and flushes denormals,
/// -0 becoming +0), then clamp to [0, 1] with NaN to 0.
pub(crate) fn fma_mix(s: [u32; 3], opsel: u8, abs: u8, neg: u8, clamp: bool, fp: Fp) -> u32 {
    let vals: [u32; 3] = core::array::from_fn(|k| {
        let mut bits = if opsel >> (3 + k) & 1 != 0 {
            let h = if opsel >> k & 1 != 0 {
                (s[k] >> 16) as u16
            } else {
                s[k] as u16
            };
            let r = math::f32_of_f16(fp.input16(h)).to_bits();
            if is_nan(r) { r | QUIET } else { r }
        } else {
            s[k]
        };
        if abs >> k & 1 != 0 {
            bits &= !SIGN;
        }
        if neg >> k & 1 != 0 {
            bits ^= SIGN;
        }
        bits
    });
    let res = arith(fp, vals, |[x, y, z]| math::fma_f32(x, y, z));
    out_mods(res, 0, clamp)
}

pub(crate) fn out_mods(x: u32, omod: u8, clamp: bool) -> u32 {
    let mut r = x;
    if omod != 0 && !is_nan(r) {
        let k = [1.0, 2.0, 4.0, 0.5][usize::from(omod & 3)];
        r = flush((f(r) * k).to_bits());
        if r == SIGN {
            r = 0;
        }
    }
    if clamp {
        r = if is_nan(r) {
            0
        } else {
            f(r).clamp(0.0, 1.0).to_bits()
        };
    }
    r
}

fn bfe_mask(width: u32) -> u32 {
    if width >= 32 {
        u32::MAX
    } else {
        (1u32 << width) - 1
    }
}

fn float_op(op: Op, s: [u32; 3], fp: Fp) -> Option<u32> {
    let [a, b, c] = s;
    Some(match op {
        Op::VAddF32 => arith(fp, [a, b], |[x, y]| x + y),
        Op::VSubF32 => arith(fp, [a, b], |[x, y]| x - y),
        Op::VSubrevF32 => arith(fp, [a, b], |[x, y]| y - x),
        Op::VMulF32 => arith(fp, [a, b], |[x, y]| x * y),
        Op::VFmacF32 | Op::VFmaF32 => arith(fp, [a, b, c], |[x, y, z]| math::fma_f32(x, y, z)),
        Op::VMinNumF32 => min_max(fp, a, b, false),
        Op::VMaxNumF32 => min_max(fp, a, b, true),
        Op::VLdexpF32 => arith(fp, [a], |[x]| math::ldexp_f32(x, b as i32)),
        Op::VCvtF32I32 => fp.output((a as i32 as f32).to_bits()),
        Op::VCvtF32U32 => fp.output((a as f32).to_bits()),
        // §13.3 quiets a NaN; a half's own denormals keep or flush by the
        // half-precision mode, and every one of them is a normal f32.
        Op::VCvtF16F32 => u32::from(fp.output16(math::f16_of_f32(f(fp.input(a))))),
        Op::VCvtF32F16 => {
            let r = math::f32_of_f16(fp.input16(a as u16)).to_bits();
            if is_nan(r) { r | QUIET } else { r }
        }
        // §16.8: out of range saturates, NaN converts to 0; Rust's `as` is that.
        Op::VCvtU32F32 => f(fp.input(a)) as u32,
        Op::VCvtI32F32 => f(fp.input(a)) as i32 as u32,
        Op::VTruncF32 => round(fp, a, math::trunc_f32),
        Op::VCeilF32 => round(fp, a, math::ceil_f32),
        Op::VRndneF32 => round(fp, a, math::round_ties_even_f32),
        Op::VFloorF32 => round(fp, a, math::floor_f32),
        Op::VFrexpMantF32 => arith(fp, [a], |[x]| math::frexp_f64(f64::from(x)).0 as f32),
        Op::VFrexpExpI32F32 => math::frexp_f64(f64::from(f(fp.input(a)))).1 as u32,
        Op::VExpF32 => approx(a, math::exp2_f64),
        Op::VLogF32 => approx(a, math::log2_f64),
        Op::VRcpF32 => approx(a, |x| 1.0 / x),
        Op::VRsqF32 => approx(a, |x| 1.0 / math::sqrt_f64(x)),
        Op::VSqrtF32 => approx(a, math::sqrt_f64),
        Op::VSinF32 => turns(fp, a, false),
        Op::VCosF32 => turns(fp, a, true),
        _ => return None,
    })
}

fn int_op(op: Op, s: [u32; 3], lane: u32) -> Option<u32> {
    let [a, b, c] = s;
    Some(match op {
        Op::VMovB32 => a,
        Op::VNotB32 => !a,
        Op::VClzI32U32 if a == 0 => u32::MAX,
        Op::VClzI32U32 => a.leading_zeros(),
        Op::VCtzI32B32 if a == 0 => u32::MAX,
        Op::VCtzI32B32 => a.trailing_zeros(),
        Op::VCndmaskB32 => [a, b][((c >> lane) & 1) as usize],
        Op::VMinI32 => (a as i32).min(b as i32) as u32,
        Op::VMaxI32 => (a as i32).max(b as i32) as u32,
        Op::VMinU32 => a.min(b),
        Op::VMaxU32 => a.max(b),
        Op::VLshlrevB32 => b << (a & 31),
        Op::VLshrrevB32 => b >> (a & 31),
        Op::VAshrrevI32 => ((b as i32) >> (a & 31)) as u32,
        Op::VAndB32 => a & b,
        Op::VOrB32 => a | b,
        Op::VXorB32 => a ^ b,
        Op::VAddNcU32 => a.wrapping_add(b),
        Op::VSubNcU32 => a.wrapping_sub(b),
        Op::VSubrevNcU32 => b.wrapping_sub(a),
        Op::VBfeU32 => (a >> (b & 31)) & bfe_mask(c & 31),
        Op::VBfeI32 => {
            let w = c & 31;
            let t = ((a as i32 >> (b & 31)) as u32) & bfe_mask(w);
            if w == 0 {
                0
            } else {
                ((t << (32 - w)) as i32 >> (32 - w)) as u32
            }
        }
        Op::VBfiB32 => (a & b) | (!a & c),
        Op::VMulLoU32 => a.wrapping_mul(b),
        Op::VMulU32U24 => (a & 0xff_ffff).wrapping_mul(b & 0xff_ffff),
        Op::VMulHiU32 => ((u64::from(a) * u64::from(b)) >> 32) as u32,
        Op::VMulHiI32 => ((i64::from(a as i32) * i64::from(b as i32)) >> 32) as u32,
        Op::VLshlAddU32 => (a << (b & 31)).wrapping_add(c),
        Op::VAdd3U32 => a.wrapping_add(b).wrapping_add(c),
        Op::VLshlOrB32 => (a << (b & 31)) | c,
        Op::VAndOrB32 => (a & b) | c,
        Op::VOr3B32 => a | b | c,
        Op::VAddLshlU32 => a.wrapping_add(b) << (c & 31),
        Op::VMadU32U24 => (a & 0xff_ffff).wrapping_mul(b & 0xff_ffff).wrapping_add(c),
        Op::VBcntU32B32 => a.count_ones().wrapping_add(b),
        Op::VMbcntLoU32B32 => (a & ((1u64 << lane) - 1) as u32).count_ones() + b,
        _ => return None,
    })
}

fn arith64<const N: usize>(fp: Fp, s: [u64; N], op: impl Fn([f64; N]) -> f64) -> u64 {
    let s = s.map(|x| fp.input64(x));
    if let Some(n) = s.iter().find(|x| d(**x).is_nan()) {
        return n | QUIET64;
    }
    let r = op(s.map(d));
    if r.is_nan() {
        DEFAULT_NAN64
    } else {
        fp.output64(r.to_bits())
    }
}

fn min_max64(fp: Fp, a: u64, b: u64, max: bool) -> u64 {
    let (a, b) = (fp.input64(a), fp.input64(b));
    let r = match (d(a).is_nan(), d(b).is_nan()) {
        (true, true) => a | QUIET64,
        (true, false) => b,
        (false, true) => a,
        (false, false) => {
            let zeros = d(a) == 0.0 && d(b) == 0.0;
            let first = if max {
                d(a) > d(b) || (zeros && a & SIGN64 == 0 && b & SIGN64 != 0)
            } else {
                d(a) < d(b) || (zeros && a & SIGN64 != 0 && b & SIGN64 == 0)
            };
            if first { a } else { b }
        }
    };
    fp.output64(r)
}

fn nan64_of(x: u32) -> u64 {
    u64::from(x & SIGN) << 32 | DEFAULT_NAN64 & !SIGN64 | u64::from(x & 0x007f_ffff) << 29
}

fn nan32_of(x: u64) -> u32 {
    (x >> 32) as u32 & SIGN | DEFAULT_NAN & !SIGN | (x >> 29) as u32 & 0x007f_ffff
}

fn double_op(op: Op, s: [u64; 3], fp: Fp) -> Option<(u64, bool)> {
    let [a, b, c] = s;
    if let Some(single) = single_compare(op) {
        let o = d(fp.input64(a)).partial_cmp(&d(fp.input64(b)));
        return Some((0, holds(single, o)));
    }
    let r = match op {
        Op::VAddF64 => arith64(fp, [a, b], |[x, y]| x + y),
        Op::VMulF64 => arith64(fp, [a, b], |[x, y]| x * y),
        Op::VFmaF64 => arith64(fp, [a, b, c], |[x, y, z]| math::fma_f64(x, y, z)),
        Op::VMinNumF64 => min_max64(fp, a, b, false),
        Op::VMaxNumF64 => min_max64(fp, a, b, true),
        Op::VTruncF64 => arith64(fp, [a], |[x]| math::trunc_f64(x)),
        Op::VCeilF64 => arith64(fp, [a], |[x]| math::ceil_f64(x)),
        Op::VRndneF64 => arith64(fp, [a], |[x]| math::round_ties_even_f64(x)),
        Op::VFloorF64 => arith64(fp, [a], |[x]| math::floor_f64(x)),
        Op::VFrexpMantF64 => arith64(fp, [a], |[x]| math::frexp_f64(x).0),
        Op::VFrexpExpI32F64 => u64::from(math::frexp_f64(d(fp.input64(a))).1 as u32),
        Op::VLdexpF64 => arith64(fp, [a], |[x]| math::ldexp_f64(x, b as i32)),
        Op::VCvtF64I32 => f64::from(a as i32).to_bits(),
        Op::VCvtF64U32 => f64::from(a as u32).to_bits(),
        Op::VCvtF64F32 => match fp.input(a as u32) {
            x if is_nan(x) => nan64_of(x),
            x => f64::from(f(x)).to_bits(),
        },
        Op::VCvtF32F64 => u64::from(match fp.input64(a) {
            x if d(x).is_nan() => nan32_of(x),
            x => fp.output((d(x) as f32).to_bits()),
        }),
        Op::VCvtU32F64 => u64::from(d(fp.input64(a)) as u32),
        Op::VCvtI32F64 => u64::from(d(fp.input64(a)) as i32 as u32),
        _ => return None,
    };
    Some((r, false))
}

pub(crate) fn eval(op: Op, s: [u64; 3], lane: u32, fp: Fp) -> Result<(u64, bool), SimError> {
    if let Some(out) = double_op(op, s, fp) {
        return Ok(out);
    }
    let (r, bit) = eval_single(op, s.map(|x| x as u32), lane, fp)?;
    Ok((u64::from(r), bit))
}

fn eval_single(op: Op, s: [u32; 3], lane: u32, fp: Fp) -> Result<(u32, bool), SimError> {
    let [a, b, c] = s;
    if is_fcmp(op) {
        let o = f(fp.input(a)).partial_cmp(&f(fp.input(b)));
        return Ok((0, holds(op, o)));
    }
    if is_icmp(op) {
        return Ok((0, icmp(op, a, b)));
    }
    match op {
        Op::VAddCoU32 => return Ok((a.wrapping_add(b), a.checked_add(b).is_none())),
        Op::VSubCoU32 => return Ok((a.wrapping_sub(b), b > a)),
        Op::VAddCoCiU32 => {
            let (sum, over) = a.overflowing_add(b);
            let (sum, more) = sum.overflowing_add(c >> lane & 1);
            return Ok((sum, over | more));
        }
        _ => {}
    }
    float_op(op, s, fp)
        .or_else(|| int_op(op, s, lane))
        .map(|r| (r, false))
        .ok_or_else(|| SimError::Unsupported(format!("{} is not a lane operation", op.name())))
}
