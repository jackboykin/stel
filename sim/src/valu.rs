//! What one lane of a VALU instruction computes.
//!
//! Semantics are AMD's RDNA4 ISA pseudocode (tinygrad's extraction,
//! `autogen/amd/rdna4/str_pcode.py`) and its prose: denormal modes (§7.2.4),
//! NaN rules (§13.3), the conversion notes of §16.8 and the functional
//! examples given for the transcendentals.

use alloc::format;
use core::cmp::Ordering;

use stel_compiler::gfx12::decode::{self, Op};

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

fn gives_first(a: f64, b: f64, max: bool) -> bool {
    if a.is_nan() || b.is_nan() {
        return b.is_nan();
    }
    let (a, b) = if max { (-a, -b) } else { (a, b) };
    a < b || (a == b && a.is_sign_negative() && b.is_sign_positive())
}

/// Denormals flush before the comparison (§13.3).
fn min_max(fp: Fp, a: u32, b: u32, max: bool) -> u32 {
    let (a, b) = (fp.input(a), fp.input(b));
    let first = gives_first(f(a).into(), f(b).into(), max);
    let r = if first { a } else { b };
    if is_nan(r) { r | QUIET } else { fp.output(r) }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lane {
    F32,
    F64,
    I32,
    U32,
}

/// A compare's sources and the orderings it holds for, as bits: less,
/// equal, greater, unordered.
fn compare(op: Op) -> Option<(Lane, u8)> {
    use Lane::{F32, F64, I32, U32};
    let [lt, eq, gt, un] = [1, 2, 4, 8];
    Some(match op {
        Op::VCmpEqF32 => (F32, eq),
        Op::VCmpLgF32 => (F32, lt | gt),
        Op::VCmpLtF32 => (F32, lt),
        Op::VCmpLeF32 => (F32, lt | eq),
        Op::VCmpGtF32 => (F32, gt),
        Op::VCmpGeF32 => (F32, gt | eq),
        Op::VCmpOF32 => (F32, lt | eq | gt),
        Op::VCmpUF32 => (F32, un),
        Op::VCmpNgeF32 => (F32, lt | un),
        Op::VCmpNlgF32 => (F32, eq | un),
        Op::VCmpNgtF32 => (F32, lt | eq | un),
        Op::VCmpNleF32 => (F32, gt | un),
        Op::VCmpNeqF32 => (F32, lt | gt | un),
        Op::VCmpNltF32 => (F32, eq | gt | un),
        Op::VCmpEqF64 => (F64, eq),
        Op::VCmpLgF64 => (F64, lt | gt),
        Op::VCmpLtF64 => (F64, lt),
        Op::VCmpLeF64 => (F64, lt | eq),
        Op::VCmpGtF64 => (F64, gt),
        Op::VCmpGeF64 => (F64, gt | eq),
        Op::VCmpNeqF64 => (F64, lt | gt | un),
        Op::VCmpEqI32 => (I32, eq),
        Op::VCmpNeI32 => (I32, lt | gt),
        Op::VCmpLtI32 => (I32, lt),
        Op::VCmpLeI32 => (I32, lt | eq),
        Op::VCmpGtI32 => (I32, gt),
        Op::VCmpGeI32 => (I32, gt | eq),
        Op::VCmpEqU32 => (U32, eq),
        Op::VCmpNeU32 => (U32, lt | gt),
        Op::VCmpLtU32 => (U32, lt),
        Op::VCmpLeU32 => (U32, lt | eq),
        Op::VCmpGtU32 => (U32, gt),
        Op::VCmpGeU32 => (U32, gt | eq),
        _ => return None,
    })
}

/// Sources read as f32, so VOP3 abs and neg apply. v_cndmask takes them
/// too, as sign-bit operations on its two data sources.
pub(crate) fn float_sources(op: Op) -> bool {
    matches!(compare(op), Some((Lane::F32, _)))
        || float_result(op)
        || matches!(op, Op::VCvtU32F32 | Op::VCvtI32F32 | Op::VCndmaskB32)
        || op.dwords().1[0] == 2
        || op == Op::VCvtF64F32
}

/// The bits of the destination a result leaves: its high half under a
/// half, written to the low half (true16).
pub(crate) fn kept(op: Op) -> u32 {
    if matches!(op, Op::VCvtF16F32 | Op::VCvtPkFp8F32 | Op::VCvtPkBf8F32) {
        0xffff_0000
    } else {
        0
    }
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
            | Op::VCvtF32Ubyte0
            | Op::VCvtF32Ubyte1
            | Op::VCvtF32Ubyte2
            | Op::VCvtF32Ubyte3
            | Op::VTruncF32
            | Op::VCeilF32
            | Op::VRndneF32
            | Op::VFloorF32
    ) || op.is(decode::TRANS)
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
    let r = if gives_first(d(a), d(b), max) { a } else { b };
    if d(r).is_nan() {
        r | QUIET64
    } else {
        fp.output64(r)
    }
}

fn nan64_of(x: u32) -> u64 {
    u64::from(x & SIGN) << 32 | DEFAULT_NAN64 & !SIGN64 | u64::from(x & 0x007f_ffff) << 29
}

fn nan32_of(x: u64) -> u32 {
    (x >> 32) as u32 & SIGN | DEFAULT_NAN & !SIGN | (x >> 29) as u32 & 0x007f_ffff
}

/// Every lane computes, on or not; the caller keeps the ones on.
struct Lanes<'a> {
    s: [&'a Row; 3],
    n: usize,
    wide: &'a mut Row,
    bits: u64,
}

pub(crate) type Row = [u64; 64];

impl Lanes<'_> {
    fn each(&mut self, f: impl Fn([u64; 3], u32) -> (u64, bool)) {
        let [a, b, c] = self.s;
        for lane in 0..self.n.min(64) {
            let (x, bit) = f([a[lane], b[lane], c[lane]], lane as u32);
            self.wide[lane] = x;
            self.bits |= u64::from(bit) << lane;
        }
    }

    fn lane(&mut self, f: impl Fn([u32; 3], u32) -> u32) {
        self.each(|s, lane| (u64::from(f(s.map(|x| x as u32), lane)), false));
    }

    fn u32(&mut self, f: impl Fn([u32; 3]) -> u32) {
        self.lane(|s, _| f(s));
    }

    fn u64(&mut self, f: impl Fn([u64; 3]) -> u64) {
        self.each(|s, _| (f(s), false));
    }

    fn carry(&mut self, f: impl Fn([u32; 3]) -> (u32, bool)) {
        self.each(|s, _| {
            let (r, bit) = f(s.map(|x| x as u32));
            (u64::from(r), bit)
        });
    }
}

/// What `op` computes in the first `n` lanes: the results into `wide`, and
/// a mask of the lanes whose compare holds or whose sum carries.
pub(crate) fn eval(
    op: Op,
    s: [&Row; 3],
    n: usize,
    fp: Fp,
    wide: &mut Row,
) -> Result<u64, SimError> {
    let mut w = Lanes {
        s,
        n,
        wide,
        bits: 0,
    };
    let below = |lane: u32| (1u64 << lane) - 1;
    match op {
        op if let Some((lane, holds)) = compare(op) => {
            let holds = |o: Option<Ordering>| holds >> o.map_or(3, |o| o as i8 + 1) & 1 != 0;
            match lane {
                Lane::F32 => {
                    w.carry(|[a, b, _]| (0, holds(f(fp.input(a)).partial_cmp(&f(fp.input(b))))))
                }
                Lane::F64 => w.each(|[a, b, _], _| {
                    (0, holds(d(fp.input64(a)).partial_cmp(&d(fp.input64(b)))))
                }),
                Lane::I32 => w.carry(|[a, b, _]| (0, holds(Some((a as i32).cmp(&(b as i32)))))),
                Lane::U32 => w.carry(|[a, b, _]| (0, holds(Some(a.cmp(&b))))),
            }
        }
        Op::VAddCoU32 => w.carry(|[a, b, _]| (a.wrapping_add(b), a.checked_add(b).is_none())),
        Op::VSubCoU32 => w.carry(|[a, b, _]| (a.wrapping_sub(b), b > a)),
        Op::VAddCoCiU32 => w.carry(|[a, b, c]| {
            let (sum, over) = a.overflowing_add(b);
            let (sum, more) = sum.overflowing_add(c & 1);
            (sum, over | more)
        }),
        Op::VAddF32 => w.u32(|[a, b, _]| arith(fp, [a, b], |[x, y]| x + y)),
        Op::VSubF32 => w.u32(|[a, b, _]| arith(fp, [a, b], |[x, y]| x - y)),
        Op::VSubrevF32 => w.u32(|[a, b, _]| arith(fp, [a, b], |[x, y]| y - x)),
        Op::VMulF32 => w.u32(|[a, b, _]| arith(fp, [a, b], |[x, y]| x * y)),
        Op::VFmacF32 | Op::VFmaF32 => {
            w.u32(|[a, b, c]| arith(fp, [a, b, c], |[x, y, z]| math::fma_f32(x, y, z)))
        }
        Op::VMinNumF32 => w.u32(|[a, b, _]| min_max(fp, a, b, false)),
        Op::VMaxNumF32 => w.u32(|[a, b, _]| min_max(fp, a, b, true)),
        Op::VLdexpF32 => w.u32(|[a, b, _]| arith(fp, [a], |[x]| math::ldexp_f32(x, b as i32))),
        Op::VCvtF32I32 => w.u32(|[a, _, _]| fp.output((a as i32 as f32).to_bits())),
        Op::VCvtF32U32 => w.u32(|[a, _, _]| fp.output((a as f32).to_bits())),
        Op::VCvtF32Ubyte0 | Op::VCvtF32Ubyte1 | Op::VCvtF32Ubyte2 | Op::VCvtF32Ubyte3 => {
            let at = match op {
                Op::VCvtF32Ubyte0 => 0,
                Op::VCvtF32Ubyte1 => 8,
                Op::VCvtF32Ubyte2 => 16,
                _ => 24,
            };
            w.u32(|[a, _, _]| fp.output(f32::from((a >> at) as u8).to_bits()))
        }
        // §13.3 quiets a NaN; a half's own denormals keep or flush by the
        // half-precision mode, and every one of them is a normal f32.
        Op::VCvtF16F32 => {
            w.u32(|[a, _, _]| u32::from(fp.output16(math::f16_of_f32(f(fp.input(a))))))
        }
        Op::VCvtF32F16 => w.u32(|[a, _, _]| {
            let r = math::f32_of_f16(fp.input16(a as u16)).to_bits();
            if is_nan(r) { r | QUIET } else { r }
        }),
        Op::VCvtF32Fp8 => w.u32(|[a, _, _]| math::f32_of_fp8(a as u8).to_bits()),
        Op::VCvtF32Bf8 => w.u32(|[a, _, _]| {
            let r = math::f32_of_bf8(a as u8).to_bits();
            if is_nan(r) { r | QUIET } else { r }
        }),
        Op::VCvtPkRtzF16F32 => w.u32(|[a, b, _]| {
            let half = |x: u32| u32::from(math::f16_toward_zero(f32::from_bits(x)));
            half(a) | half(b) << 16
        }),
        Op::VCvtPkNormU16F32 | Op::VCvtPkNormI16F32 => w.u32(|[a, b, _]| {
            let (least, most) = match op {
                Op::VCvtPkNormU16F32 => (0.0, 65535.0),
                _ => (-1.0, 32767.0),
            };
            let one = |x: u32| {
                let x = f32::from_bits(x).max(least).min(1.0);
                math::round_ties_even_f32(x * most) as i32 as u32 & 0xffff
            };
            one(a) | one(b) << 16
        }),
        Op::VCvtPkU16U32 => w.u32(|[a, b, _]| a.min(0xffff) | b.min(0xffff) << 16),
        Op::VCvtPkI16I32 => w.u32(|[a, b, _]| {
            let one = |x: u32| (x as i32).clamp(-0x8000, 0x7fff) as u32 & 0xffff;
            one(a) | one(b) << 16
        }),
        Op::VCvtPkFp8F32 => w.u32(|[a, b, _]| {
            u32::from(math::fp8_of_f32(f(fp.input(a))))
                | (u32::from(math::fp8_of_f32(f(fp.input(b)))) << 8)
        }),
        Op::VCvtPkBf8F32 => w.u32(|[a, b, _]| {
            u32::from(math::bf8_of_f32(f(fp.input(a))))
                | (u32::from(math::bf8_of_f32(f(fp.input(b)))) << 8)
        }),
        // §16.8: out of range saturates, NaN converts to 0; Rust's `as` is that.
        Op::VCvtU32F32 => w.u32(|[a, _, _]| f(fp.input(a)) as u32),
        Op::VCvtI32F32 => w.u32(|[a, _, _]| f(fp.input(a)) as i32 as u32),
        Op::VTruncF32 => w.u32(|[a, _, _]| round(fp, a, math::trunc_f32)),
        Op::VCeilF32 => w.u32(|[a, _, _]| round(fp, a, math::ceil_f32)),
        Op::VRndneF32 => w.u32(|[a, _, _]| round(fp, a, math::round_ties_even_f32)),
        Op::VFloorF32 => w.u32(|[a, _, _]| round(fp, a, math::floor_f32)),
        Op::VFrexpMantF32 => {
            w.u32(|[a, _, _]| arith(fp, [a], |[x]| math::frexp_f64(f64::from(x)).0 as f32))
        }
        Op::VFrexpExpI32F32 => {
            w.u32(|[a, _, _]| math::frexp_f64(f64::from(f(fp.input(a)))).1 as u32)
        }
        Op::VExpF32 => w.u32(|[a, _, _]| approx(a, math::exp2_f64)),
        Op::VLogF32 => w.u32(|[a, _, _]| approx(a, math::log2_f64)),
        Op::VRcpF32 => w.u32(|[a, _, _]| approx(a, |x| 1.0 / x)),
        Op::VRsqF32 => w.u32(|[a, _, _]| approx(a, |x| 1.0 / math::sqrt_f64(x))),
        Op::VSqrtF32 => w.u32(|[a, _, _]| approx(a, math::sqrt_f64)),
        Op::VSinF32 => w.u32(|[a, _, _]| turns(fp, a, false)),
        Op::VCosF32 => w.u32(|[a, _, _]| turns(fp, a, true)),
        Op::VMovB32 => w.u32(|[a, _, _]| a),
        Op::VNotB32 => w.u32(|[a, _, _]| !a),
        Op::VBfrevB32 => w.u32(|[a, _, _]| a.reverse_bits()),
        Op::VClzI32U32 => w.u32(|[a, _, _]| if a == 0 { u32::MAX } else { a.leading_zeros() }),
        Op::VCtzI32B32 => w.u32(|[a, _, _]| if a == 0 { u32::MAX } else { a.trailing_zeros() }),
        Op::VCndmaskB32 => w.u32(|[a, b, c]| [a, b][(c & 1) as usize]),
        Op::VMinI32 => w.u32(|[a, b, _]| (a as i32).min(b as i32) as u32),
        Op::VMaxI32 => w.u32(|[a, b, _]| (a as i32).max(b as i32) as u32),
        Op::VMinU32 => w.u32(|[a, b, _]| a.min(b)),
        Op::VMaxU32 => w.u32(|[a, b, _]| a.max(b)),
        Op::VLshlrevB32 => w.u32(|[a, b, _]| b << (a & 31)),
        Op::VLshrrevB32 => w.u32(|[a, b, _]| b >> (a & 31)),
        Op::VAshrrevI32 => w.u32(|[a, b, _]| ((b as i32) >> (a & 31)) as u32),
        Op::VAndB32 => w.u32(|[a, b, _]| a & b),
        Op::VOrB32 => w.u32(|[a, b, _]| a | b),
        Op::VXorB32 => w.u32(|[a, b, _]| a ^ b),
        Op::VAddNcU32 => w.u32(|[a, b, _]| a.wrapping_add(b)),
        Op::VSubNcU32 => w.u32(|[a, b, _]| a.wrapping_sub(b)),
        Op::VSubrevNcU32 => w.u32(|[a, b, _]| b.wrapping_sub(a)),
        Op::VBfeU32 => w.u32(|[a, b, c]| (a >> (b & 31)) & bfe_mask(c & 31)),
        Op::VBfeI32 => w.u32(|[a, b, c]| {
            let w = c & 31;
            let t = ((a as i32 >> (b & 31)) as u32) & bfe_mask(w);
            if w == 0 {
                0
            } else {
                ((t << (32 - w)) as i32 >> (32 - w)) as u32
            }
        }),
        Op::VBfiB32 => w.u32(|[a, b, c]| (a & b) | (!a & c)),
        Op::VMulLoU32 => w.u32(|[a, b, _]| a.wrapping_mul(b)),
        Op::VMulU32U24 => w.u32(|[a, b, _]| (a & 0xff_ffff).wrapping_mul(b & 0xff_ffff)),
        Op::VMulHiU32 => w.u32(|[a, b, _]| ((u64::from(a) * u64::from(b)) >> 32) as u32),
        Op::VMulHiI32 => {
            w.u32(|[a, b, _]| ((i64::from(a as i32) * i64::from(b as i32)) >> 32) as u32)
        }
        Op::VLshlAddU32 => w.u32(|[a, b, c]| (a << (b & 31)).wrapping_add(c)),
        Op::VAdd3U32 => w.u32(|[a, b, c]| a.wrapping_add(b).wrapping_add(c)),
        Op::VLshlOrB32 => w.u32(|[a, b, c]| (a << (b & 31)) | c),
        Op::VAndOrB32 => w.u32(|[a, b, c]| (a & b) | c),
        Op::VOr3B32 => w.u32(|[a, b, c]| a | b | c),
        Op::VAddLshlU32 => w.u32(|[a, b, c]| a.wrapping_add(b) << (c & 31)),
        Op::VMadU32U24 => {
            w.u32(|[a, b, c]| (a & 0xff_ffff).wrapping_mul(b & 0xff_ffff).wrapping_add(c))
        }
        Op::VBcntU32B32 => w.u32(|[a, b, _]| a.count_ones().wrapping_add(b)),
        Op::VMbcntLoU32B32 | Op::VMbcntHiU32B32 => {
            let half = 32 * u32::from(op == Op::VMbcntHiU32B32);
            w.lane(|[a, b, _], l| (a & (below(l) >> half) as u32).count_ones().wrapping_add(b))
        }
        Op::VAddF64 => w.u64(|[a, b, _]| arith64(fp, [a, b], |[x, y]| x + y)),
        Op::VMulF64 => w.u64(|[a, b, _]| arith64(fp, [a, b], |[x, y]| x * y)),
        Op::VFmaF64 => {
            w.u64(|[a, b, c]| arith64(fp, [a, b, c], |[x, y, z]| math::fma_f64(x, y, z)))
        }
        Op::VMinNumF64 => w.u64(|[a, b, _]| min_max64(fp, a, b, false)),
        Op::VMaxNumF64 => w.u64(|[a, b, _]| min_max64(fp, a, b, true)),
        Op::VTruncF64 => w.u64(|[a, _, _]| arith64(fp, [a], |[x]| math::trunc_f64(x))),
        Op::VCeilF64 => w.u64(|[a, _, _]| arith64(fp, [a], |[x]| math::ceil_f64(x))),
        Op::VRndneF64 => w.u64(|[a, _, _]| arith64(fp, [a], |[x]| math::round_ties_even_f64(x))),
        Op::VFloorF64 => w.u64(|[a, _, _]| arith64(fp, [a], |[x]| math::floor_f64(x))),
        Op::VFrexpMantF64 => w.u64(|[a, _, _]| arith64(fp, [a], |[x]| math::frexp_f64(x).0)),
        Op::VFrexpExpI32F64 => {
            w.u64(|[a, _, _]| u64::from(math::frexp_f64(d(fp.input64(a))).1 as u32))
        }
        Op::VLdexpF64 => w.u64(|[a, b, _]| arith64(fp, [a], |[x]| math::ldexp_f64(x, b as i32))),
        Op::VCvtF64I32 => w.u64(|[a, _, _]| f64::from(a as i32).to_bits()),
        Op::VCvtF64U32 => w.u64(|[a, _, _]| f64::from(a as u32).to_bits()),
        Op::VCvtF64F32 => w.u64(|[a, _, _]| match fp.input(a as u32) {
            x if is_nan(x) => nan64_of(x),
            x => f64::from(f(x)).to_bits(),
        }),
        Op::VCvtF32F64 => w.u64(|[a, _, _]| {
            u64::from(match fp.input64(a) {
                x if d(x).is_nan() => nan32_of(x),
                x => fp.output((d(x) as f32).to_bits()),
            })
        }),
        Op::VCvtU32F64 => w.u64(|[a, _, _]| u64::from(d(fp.input64(a)) as u32)),
        Op::VCvtI32F64 => w.u64(|[a, _, _]| u64::from(d(fp.input64(a)) as i32 as u32)),
        op => {
            return Err(SimError::Unsupported(format!(
                "{} is not a lane operation",
                op.name()
            )));
        }
    }
    Ok(w.bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_and_greatest_put_numbers_before_nans_and_signs_before_none() {
        let [zero, minus_zero, nan] = [0, SIGN, DEFAULT_NAN];
        let fp = Fp::from_float_mode(0xf0).unwrap();
        for (a, b) in [(zero, minus_zero), (minus_zero, zero)] {
            assert_eq!(min_max(fp, a, b, false), minus_zero);
            assert_eq!(min_max(fp, a, b, true), zero);
        }
        for max in [false, true] {
            assert_eq!(min_max(fp, nan, zero, max), zero);
            assert_eq!(min_max(fp, zero, nan, max), zero);
            assert_eq!(min_max(fp, nan & !QUIET | 1, nan, max), nan | 1);
        }
    }
}
