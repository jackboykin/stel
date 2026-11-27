//! What one lane of a VALU instruction computes.
//!
//! Semantics are AMD's RDNA4 ISA pseudocode (tinygrad's extraction,
//! `autogen/amd/rdna4/str_pcode.py`) and its prose: denormal modes (§7.2.4),
//! NaN rules (§13.3), the conversion notes of §16.8 and the functional
//! examples given for the transcendentals.

use alloc::format;

use stel_compiler::gfx12::decode::Op::{self, *};

use crate::{SimError, math};

const SIGN: u32 = 0x8000_0000;
const QUIET: u32 = 0x0040_0000;
/// The NaN a float op makes from non-NaN inputs (§13.3, and every
/// transcendental example that yields NaN).
const DEFAULT_NAN: u32 = 0xffc0_0000;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Fp {
    keep_in: bool,
    keep_out: bool,
}

impl Fp {
    /// From `COMPUTE_PGM_RSRC1.FLOAT_MODE`: bits 1:0 single-precision
    /// rounding, 5:4 single-precision denormals as { allow out, allow in }.
    pub(crate) fn from_float_mode(mode: u32) -> Result<Fp, SimError> {
        if mode & 3 != 0 {
            return Err(SimError::Unsupported(format!(
                "fp32 round mode {} (only nearest-even is modelled)",
                mode & 3
            )));
        }
        Ok(Fp {
            keep_in: mode & 0x10 != 0,
            keep_out: mode & 0x20 != 0,
        })
    }

    fn input(self, x: u32) -> u32 {
        if self.keep_in { x } else { flush(x) }
    }

    fn output(self, x: u32) -> u32 {
        if self.keep_out { x } else { flush(x) }
    }
}

fn is_nan(x: u32) -> bool {
    x & !SIGN > 0x7f80_0000
}

fn flush(x: u32) -> u32 {
    if x & 0x7f80_0000 == 0 { x & SIGN } else { x }
}

fn f(x: u32) -> f32 {
    f32::from_bits(x)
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

fn fcmp(fp: Fp, op: Op, a: u32, b: u32) -> bool {
    use core::cmp::Ordering::{Equal, Greater, Less};
    let o = f(fp.input(a)).partial_cmp(&f(fp.input(b)));
    match op {
        VCmpEqF32 => o == Some(Equal),
        VCmpLgF32 => matches!(o, Some(Less | Greater)),
        VCmpLtF32 => o == Some(Less),
        VCmpLeF32 => matches!(o, Some(Less | Equal)),
        VCmpGtF32 => o == Some(Greater),
        VCmpGeF32 => matches!(o, Some(Greater | Equal)),
        VCmpOF32 => o.is_some(),
        VCmpUF32 => o.is_none(),
        VCmpNgeF32 => !matches!(o, Some(Greater | Equal)),
        VCmpNlgF32 => !matches!(o, Some(Less | Greater)),
        VCmpNgtF32 => o != Some(Greater),
        VCmpNleF32 => !matches!(o, Some(Less | Equal)),
        VCmpNeqF32 => o != Some(Equal),
        _ => o != Some(Less),
    }
}

fn icmp(op: Op, a: u32, b: u32) -> bool {
    let (i, j) = (a as i32, b as i32);
    match op {
        VCmpEqI32 | VCmpEqU32 => a == b,
        VCmpNeI32 | VCmpNeU32 => a != b,
        VCmpLtI32 => i < j,
        VCmpLeI32 => i <= j,
        VCmpGtI32 => i > j,
        VCmpGeI32 => i >= j,
        VCmpLtU32 => a < b,
        VCmpLeU32 => a <= b,
        VCmpGtU32 => a > b,
        _ => a >= b,
    }
}

pub(crate) fn is_fcmp(op: Op) -> bool {
    matches!(
        op,
        VCmpEqF32
            | VCmpLgF32
            | VCmpLtF32
            | VCmpLeF32
            | VCmpGtF32
            | VCmpGeF32
            | VCmpOF32
            | VCmpUF32
            | VCmpNgeF32
            | VCmpNlgF32
            | VCmpNgtF32
            | VCmpNleF32
            | VCmpNeqF32
            | VCmpNltF32
    )
}

pub(crate) fn is_icmp(op: Op) -> bool {
    matches!(
        op,
        VCmpEqI32
            | VCmpNeI32
            | VCmpLtI32
            | VCmpLeI32
            | VCmpGtI32
            | VCmpGeI32
            | VCmpEqU32
            | VCmpNeU32
            | VCmpLtU32
            | VCmpLeU32
            | VCmpGtU32
            | VCmpGeU32
    )
}

/// Sources read as f32, so VOP3 abs and neg apply. v_cndmask takes them
/// too, as sign-bit operations on its two data sources.
pub(crate) fn float_sources(op: Op) -> bool {
    is_fcmp(op) || float_result(op) || matches!(op, VCvtU32F32 | VCvtI32F32 | VCndmaskB32)
}

/// Results are f32, so VOP3 omod and clamp apply.
pub(crate) fn float_result(op: Op) -> bool {
    matches!(
        op,
        VAddF32
            | VSubF32
            | VSubrevF32
            | VMulF32
            | VFmacF32
            | VFmaF32
            | VMinNumF32
            | VMaxNumF32
            | VCvtF32I32
            | VCvtF32U32
            | VTruncF32
            | VCeilF32
            | VRndneF32
            | VFloorF32
    ) || approximate(op)
}

pub(crate) fn approximate(op: Op) -> bool {
    matches!(
        op,
        VExpF32 | VLogF32 | VRcpF32 | VRsqF32 | VSqrtF32 | VSinF32 | VCosF32
    )
}

/// Output modifiers of §7.2.3.1: omod scales (and flushes denormals,
/// -0 becoming +0), then clamp to [0, 1] with NaN to 0.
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
        VAddF32 => arith(fp, [a, b], |[x, y]| x + y),
        VSubF32 => arith(fp, [a, b], |[x, y]| x - y),
        VSubrevF32 => arith(fp, [a, b], |[x, y]| y - x),
        VMulF32 => arith(fp, [a, b], |[x, y]| x * y),
        VFmacF32 | VFmaF32 => arith(fp, [a, b, c], |[x, y, z]| math::fma_f32(x, y, z)),
        VMinNumF32 => min_max(fp, a, b, false),
        VMaxNumF32 => min_max(fp, a, b, true),
        VCvtF32I32 => fp.output((a as i32 as f32).to_bits()),
        VCvtF32U32 => fp.output((a as f32).to_bits()),
        // §16.8: out of range saturates, NaN converts to 0; Rust's `as` is that.
        VCvtU32F32 => f(fp.input(a)) as u32,
        VCvtI32F32 => f(fp.input(a)) as i32 as u32,
        VTruncF32 => round(fp, a, math::trunc_f32),
        VCeilF32 => round(fp, a, math::ceil_f32),
        VRndneF32 => round(fp, a, math::round_ties_even_f32),
        VFloorF32 => round(fp, a, math::floor_f32),
        VExpF32 => approx(a, math::exp2_f64),
        VLogF32 => approx(a, math::log2_f64),
        VRcpF32 => approx(a, |x| 1.0 / x),
        VRsqF32 => approx(a, |x| 1.0 / math::sqrt_f64(x)),
        VSqrtF32 => approx(a, math::sqrt_f64),
        VSinF32 => turns(fp, a, false),
        VCosF32 => turns(fp, a, true),
        _ => return None,
    })
}

fn int_op(op: Op, s: [u32; 3], lane: u32) -> Option<u32> {
    let [a, b, c] = s;
    Some(match op {
        VMovB32 => a,
        VNotB32 => !a,
        VCndmaskB32 => [a, b][((c >> lane) & 1) as usize],
        VMinI32 => (a as i32).min(b as i32) as u32,
        VMaxI32 => (a as i32).max(b as i32) as u32,
        VMinU32 => a.min(b),
        VMaxU32 => a.max(b),
        VLshlrevB32 => b << (a & 31),
        VLshrrevB32 => b >> (a & 31),
        VAshrrevI32 => ((b as i32) >> (a & 31)) as u32,
        VAndB32 => a & b,
        VOrB32 => a | b,
        VXorB32 => a ^ b,
        VAddNcU32 => a.wrapping_add(b),
        VSubNcU32 => a.wrapping_sub(b),
        VSubrevNcU32 => b.wrapping_sub(a),
        VBfeU32 => (a >> (b & 31)) & bfe_mask(c & 31),
        VBfeI32 => {
            let w = c & 31;
            let t = ((a as i32 >> (b & 31)) as u32) & bfe_mask(w);
            if w == 0 {
                0
            } else {
                ((t << (32 - w)) as i32 >> (32 - w)) as u32
            }
        }
        VBfiB32 => (a & b) | (!a & c),
        VMulLoU32 => a.wrapping_mul(b),
        VMulHiU32 => ((u64::from(a) * u64::from(b)) >> 32) as u32,
        VMulHiI32 => ((i64::from(a as i32) * i64::from(b as i32)) >> 32) as u32,
        VLshlAddU32 => (a << (b & 31)).wrapping_add(c),
        VAdd3U32 => a.wrapping_add(b).wrapping_add(c),
        VMbcntLoU32B32 => (a & ((1u64 << lane) - 1) as u32).count_ones() + b,
        _ => return None,
    })
}

pub(crate) fn eval(op: Op, s: [u32; 3], lane: u32, fp: Fp) -> Result<(u32, bool), SimError> {
    let [a, b, _] = s;
    if is_fcmp(op) {
        return Ok((0, fcmp(fp, op, a, b)));
    }
    if is_icmp(op) {
        return Ok((0, icmp(op, a, b)));
    }
    match op {
        VAddCoU32 => return Ok((a.wrapping_add(b), a.checked_add(b).is_none())),
        VSubCoU32 => return Ok((a.wrapping_sub(b), b > a)),
        _ => {}
    }
    float_op(op, s, fp)
        .or_else(|| int_op(op, s, lane))
        .map(|r| (r, false))
        .ok_or_else(|| SimError::Unsupported(format!("{} is not a lane operation", op.name())))
}
