use alloc::vec::Vec;

use super::{LowerCtx, LoweredVal};
use crate::ir::{BinOp, BlockId, CmpOp, Op, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::SpvType;
use crate::spirv_defs as spv;

const V: ValInfo = ValInfo::V1;

#[derive(Clone, Copy)]
struct Field {
    bits: u32,
    signed: bool,
}

const fn unorm(bits: u32) -> Field {
    Field {
        bits,
        signed: false,
    }
}

const fn snorm(bits: u32) -> Field {
    Field { bits, signed: true }
}

impl Field {
    fn top(self) -> f32 {
        ((1u32 << (self.bits - u32::from(self.signed))) - 1) as f32
    }

    /// `1 / top` in two parts: `fma(f, high, f * low)` is `f / top`
    /// correctly rounded for every field, where `f * high` alone is not.
    fn reciprocal(self) -> [f32; 2] {
        let high = 1.0 / self.top();
        [high, (1.0 / f64::from(self.top()) - f64::from(high)) as f32]
    }
}

struct Norm {
    op: u32,
    pack: bool,
    field: Field,
}

const fn pack(op: u32, field: Field) -> Norm {
    Norm {
        op,
        pack: true,
        field,
    }
}

const fn unpack(op: u32, field: Field) -> Norm {
    Norm {
        op,
        pack: false,
        field,
    }
}

const NORMS: [Norm; 8] = [
    pack(spv::GLSL_STD_450_PACKUNORM4X8, unorm(8)),
    pack(spv::GLSL_STD_450_PACKSNORM4X8, snorm(8)),
    pack(spv::GLSL_STD_450_PACKUNORM2X16, unorm(16)),
    pack(spv::GLSL_STD_450_PACKSNORM2X16, snorm(16)),
    unpack(spv::GLSL_STD_450_UNPACKUNORM4X8, unorm(8)),
    unpack(spv::GLSL_STD_450_UNPACKSNORM4X8, snorm(8)),
    unpack(spv::GLSL_STD_450_UNPACKUNORM2X16, unorm(16)),
    unpack(spv::GLSL_STD_450_UNPACKSNORM2X16, snorm(16)),
];

/// atan(t) over t for t in [0, 1], as a polynomial in t squared, lowest
/// power first: the fit of least relative error, 4.4e-6. The whole of
/// `atan2` built on it stays within 76 units in the last place.
const ATAN: [f32; 6] = [
    f32::from_bits(0x3f7f_ffb7),
    f32::from_bits(0xbeaa_7e45),
    f32::from_bits(0x3e48_54c8),
    f32::from_bits(0xbdf8_4c2e),
    f32::from_bits(0x3d6b_6d4e),
    f32::from_bits(0xbc5c_dd25),
];

impl LowerCtx<'_> {
    fn float(&mut self, blk: BlockId, k: f32) -> Val {
        self.emit_const_s(blk, k.to_bits())
    }

    fn mulf(&mut self, blk: BlockId, a: Val, b: Val) -> Val {
        self.bin(blk, V, BinOp::MulF, a, b)
    }

    fn exp(&mut self, blk: BlockId, x: Val) -> Val {
        let scale = self.float(blk, core::f32::consts::LOG2_E);
        let scaled = self.mulf(blk, x, scale);
        self.un(blk, V, UnOp::Exp2, scaled)
    }

    fn ln(&mut self, blk: BlockId, x: Val) -> Val {
        let log2 = self.un(blk, V, UnOp::Log2, x);
        let scale = self.float(blk, core::f32::consts::LN_2);
        self.mulf(blk, log2, scale)
    }

    fn sin_or_cos(&mut self, blk: BlockId, op: UnOp, x: Val) -> Val {
        let turns = self.float(blk, 1.0 / core::f32::consts::TAU);
        let x = self.mulf(blk, x, turns);
        self.un(blk, V, op, x)
    }

    fn atan2(&mut self, blk: BlockId, y: Val, x: Val) -> Val {
        let (tall, wide) = (
            self.un(blk, V, UnOp::AbsF, y),
            self.un(blk, V, UnOp::AbsF, x),
        );
        let least = self.bin(blk, V, BinOp::MinF, tall, wide);
        let most = self.bin(blk, V, BinOp::MaxF, tall, wide);
        // The reciprocal of the largest floats is below the least normal
        // one, so a size above one is quartered first, and the quotient
        // after.
        let (one, quarter) = (self.float(blk, 1.0), self.float(blk, 0.25));
        let large = self
            .func
            .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::GtF, most, one));
        let scale = self.select(blk, V, large, quarter, one);
        let scaled = self.mulf(blk, most, scale);
        let over = self.un(blk, V, UnOp::Rcp, scaled);
        let t = self.mulf(blk, least, over);
        let t = self.mulf(blk, t, scale);
        let square = self.mulf(blk, t, t);
        let [rest @ .., last] = ATAN;
        let mut p = self.float(blk, last);
        for k in rest.into_iter().rev() {
            let k = self.float(blk, k);
            let up = self.mulf(blk, p, square);
            p = self.bin(blk, V, BinOp::AddF, up, k);
        }
        let mut angle = self.mulf(blk, t, p);
        let zero = self.float(blk, 0.0);
        struct AngleTurn {
            cmp: CmpOp,
            lhs: Val,
            rhs: Val,
            from: f32,
        }
        let turned = [
            AngleTurn {
                cmp: CmpOp::GtF,
                lhs: tall,
                rhs: wide,
                from: core::f32::consts::FRAC_PI_2,
            },
            AngleTurn {
                cmp: CmpOp::LtF,
                lhs: x,
                rhs: zero,
                from: core::f32::consts::PI,
            },
        ];
        for AngleTurn {
            cmp,
            lhs: a,
            rhs: b,
            from,
        } in turned
        {
            let from = self.float(blk, from);
            let other = self.bin(blk, V, BinOp::SubF, from, angle);
            let when = self.func.emit(blk, self.func.vcc(), Op::Cmp(cmp, a, b));
            angle = self.select(blk, V, when, other, angle);
        }
        let minus = self.un(blk, V, UnOp::NegF, angle);
        let below = self
            .func
            .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::LtF, y, zero));
        self.select(blk, V, below, minus, angle)
    }

    fn of_one(&mut self, blk: BlockId, op: u32, x: Val) -> Option<Val> {
        let k = |this: &mut Self, k: f32| this.float(blk, k);
        Some(match op {
            // The factors are rounded once, from doubles: a quotient of
            // floats can be a bit off the nearest.
            spv::GLSL_STD_450_RADIANS => {
                let by = k(self, (core::f64::consts::PI / 180.0) as f32);
                self.mulf(blk, x, by)
            }
            spv::GLSL_STD_450_DEGREES => {
                let by = k(self, (180.0 / core::f64::consts::PI) as f32);
                self.mulf(blk, x, by)
            }
            spv::GLSL_STD_450_TAN => {
                let sin = self.sin_or_cos(blk, UnOp::Sin, x);
                let cos = self.sin_or_cos(blk, UnOp::Cos, x);
                let over = self.un(blk, V, UnOp::Rcp, cos);
                self.mulf(blk, sin, over)
            }
            spv::GLSL_STD_450_ATAN => {
                let one = k(self, 1.0);
                self.atan2(blk, x, one)
            }
            // Vulkan defines their precision as atan2(x, sqrt(1 - x²)) and
            // atan2(sqrt(1 - x²), x).
            spv::GLSL_STD_450_ASIN | spv::GLSL_STD_450_ACOS => {
                let (one, minus) = (k(self, 1.0), self.un(blk, V, UnOp::NegF, x));
                let under = self.fma(blk, minus, x, one);
                let root = self.un(blk, V, UnOp::Sqrt, under);
                match op {
                    spv::GLSL_STD_450_ASIN => self.atan2(blk, x, root),
                    _ => self.atan2(blk, root, x),
                }
            }
            spv::GLSL_STD_450_EXP => self.exp(blk, x),
            spv::GLSL_STD_450_LOG => self.ln(blk, x),
            spv::GLSL_STD_450_SINH | spv::GLSL_STD_450_COSH => {
                let minus = self.un(blk, V, UnOp::NegF, x);
                let (up, down) = (self.exp(blk, x), self.exp(blk, minus));
                let both = match op {
                    spv::GLSL_STD_450_SINH => BinOp::SubF,
                    _ => BinOp::AddF,
                };
                let both = self.bin(blk, V, both, up, down);
                let half = k(self, 0.5);
                self.mulf(blk, both, half)
            }
            // Their difference over their sum. Past ten either way the
            // quotient is one to the last bit, and the powers would
            // overflow, so x stops there.
            spv::GLSL_STD_450_TANH => {
                let (lo, hi) = (k(self, -10.0), k(self, 10.0));
                let x = self.bin(blk, V, BinOp::MaxF, x, lo);
                let x = self.bin(blk, V, BinOp::MinF, x, hi);
                let minus = self.un(blk, V, UnOp::NegF, x);
                let (up, down) = (self.exp(blk, x), self.exp(blk, minus));
                let diff = self.bin(blk, V, BinOp::SubF, up, down);
                let sum = self.bin(blk, V, BinOp::AddF, up, down);
                let over = self.un(blk, V, UnOp::Rcp, sum);
                self.mulf(blk, diff, over)
            }
            spv::GLSL_STD_450_ASINH => {
                let size = self.un(blk, V, UnOp::AbsF, x);
                let square = self.mulf(blk, x, x);
                let one = k(self, 1.0);
                let under = self.bin(blk, V, BinOp::AddF, square, one);
                let root = self.un(blk, V, UnOp::Sqrt, under);
                let sum = self.bin(blk, V, BinOp::AddF, size, root);
                let ln = self.ln(blk, sum);
                let minus = self.un(blk, V, UnOp::NegF, ln);
                let zero = k(self, 0.0);
                let below = (self.func).emit(blk, self.func.vcc(), Op::Cmp(CmpOp::LtF, x, zero));
                self.select(blk, V, below, minus, ln)
            }
            spv::GLSL_STD_450_ACOSH => {
                let square = self.mulf(blk, x, x);
                let one = k(self, 1.0);
                let under = self.bin(blk, V, BinOp::SubF, square, one);
                let root = self.un(blk, V, UnOp::Sqrt, under);
                let sum = self.bin(blk, V, BinOp::AddF, x, root);
                self.ln(blk, sum)
            }
            spv::GLSL_STD_450_ATANH => {
                let one = k(self, 1.0);
                let above = self.bin(blk, V, BinOp::AddF, one, x);
                let below = self.bin(blk, V, BinOp::SubF, one, x);
                let over = self.un(blk, V, UnOp::Rcp, below);
                let ratio = self.mulf(blk, above, over);
                let ln = self.ln(blk, ratio);
                let half = k(self, 0.5);
                self.mulf(blk, ln, half)
            }
            _ => return None,
        })
    }

    pub(super) fn glsl_composed(
        &mut self,
        blk: BlockId,
        op: u32,
        args: &[u32],
    ) -> Result<Option<LoweredVal>, CompileError> {
        let arg = |this: &mut Self, k: usize| {
            let id = super::need_op(args, k, "GLSL.std.450")?;
            this.get_val(blk, id)?.as_components()
        };
        let a = arg(self, 0)?;
        let at = |v: &[Val], k: usize| v[k.min(v.len().saturating_sub(1))];
        if let Some(&Norm { pack, field, .. }) = NORMS.iter().find(|n| n.op == op) {
            let out = match pack {
                true => Vec::from([self.pack_norm(blk, field, &a)?]),
                false => self.unpack_norm(blk, field, at(&a, 0)),
            };
            return Ok(Some(LoweredVal::from_components(out)));
        }
        let out: Vec<Val> = match op {
            spv::GLSL_STD_450_RADIANS
            | spv::GLSL_STD_450_DEGREES
            | spv::GLSL_STD_450_TAN
            | spv::GLSL_STD_450_ASIN
            | spv::GLSL_STD_450_ACOS
            | spv::GLSL_STD_450_ATAN
            | spv::GLSL_STD_450_EXP
            | spv::GLSL_STD_450_LOG
            | spv::GLSL_STD_450_SINH
            | spv::GLSL_STD_450_COSH
            | spv::GLSL_STD_450_TANH
            | spv::GLSL_STD_450_ASINH
            | spv::GLSL_STD_450_ACOSH
            | spv::GLSL_STD_450_ATANH => {
                let each = a.iter().map(|&x| self.of_one(blk, op, x));
                match each.collect::<Option<Vec<Val>>>() {
                    Some(out) => out,
                    None => return Ok(None),
                }
            }
            spv::GLSL_STD_450_UNPACKHALF2X16 => {
                let x = at(&a, 0);
                let sixteen = self.emit_const_s(blk, 16);
                let hi = self.bin(blk, self.like(&[x]), BinOp::Lshr, x, sixteen);
                [x, hi]
                    .map(|h| self.un(blk, V, UnOp::CvtF32F16, h))
                    .to_vec()
            }
            spv::GLSL_STD_450_PACKHALF2X16 => match a[..] {
                [low, high] => {
                    let halves = [low, high].map(|x| self.un(blk, V, UnOp::CvtF16F32, x));
                    Vec::from([self.laid(blk, &halves, 16, true)])
                }
                _ => return Err(CompileError::new("a word packed from no two halves")),
            },
            spv::GLSL_STD_450_PACKDOUBLE2X32 => match a[..] {
                [low, high] => Vec::from([self.double(blk, low, high)]),
                _ => return Err(CompileError::new("a double packed from no two dwords")),
            },
            spv::GLSL_STD_450_UNPACKDOUBLE2X32 => self.dwords(blk, at(&a, 0)).to_vec(),
            spv::GLSL_STD_450_FINDILSB => {
                let each = a
                    .iter()
                    .map(|&x| self.un(blk, self.like(&[x]), UnOp::Ctz, x));
                each.collect()
            }
            spv::GLSL_STD_450_FINDUMSB | spv::GLSL_STD_450_FINDSMSB => {
                let [top, none] = [31, 32].map(|k| self.emit_const_s(blk, k));
                let mut out = Vec::with_capacity(a.len());
                for &x in &a {
                    let info = self.like(&[x]);
                    let x = if op == spv::GLSL_STD_450_FINDSMSB {
                        let sign = self.bin(blk, info, BinOp::Ashr, x, top);
                        self.bin(blk, info, BinOp::Xor, x, sign)
                    } else {
                        x
                    };
                    let zeros = self.un(blk, info, UnOp::Clz, x);
                    let zeros = self.bin(blk, info, BinOp::MinU, zeros, none);
                    out.push(self.bin(blk, info, BinOp::Sub, top, zeros));
                }
                out
            }
            spv::GLSL_STD_450_ATAN2 => {
                let x = arg(self, 1)?;
                let each = a.iter().zip(&x).map(|(&y, &x)| self.atan2(blk, y, x));
                each.collect()
            }
            spv::GLSL_STD_450_SSIGN => {
                let (lo, hi) = (self.emit_const_s(blk, u32::MAX), self.emit_const_s(blk, 1));
                let mut out = Vec::with_capacity(a.len());
                for &x in &a {
                    let least = self.bin(blk, V, BinOp::MaxI, x, lo);
                    out.push(self.bin(blk, V, BinOp::MinI, least, hi));
                }
                out
            }
            spv::GLSL_STD_450_STEP => {
                let x = arg(self, 1)?;
                let [zero, one] = [0.0, 1.0].map(|k| self.float_like(blk, at(&x, 0), k));
                let one = self.ensure_vgpr(blk, one);
                let mut out = Vec::with_capacity(x.len());
                for (k, &x) in x.iter().enumerate() {
                    let below = Op::Cmp(CmpOp::LtF, x, at(&a, k));
                    let below = self.func.emit(blk, self.func.vcc(), below);
                    out.push(self.select(blk, V, below, zero, one));
                }
                out
            }
            spv::GLSL_STD_450_SMOOTHSTEP => {
                let (to, x) = (arg(self, 1)?, arg(self, 2)?);
                let consts = [0.0, 1.0, 2.0, 3.0].map(|k| self.float_like(blk, at(&x, 0), k));
                let [zero, one, two, three] = consts;
                let mut out = Vec::with_capacity(x.len());
                for (k, &x) in x.iter().enumerate() {
                    let (from, to) = (at(&a, k), at(&to, k));
                    let span = self.bin(blk, V, BinOp::SubF, to, from);
                    let over = self.un(blk, V, UnOp::Rcp, span);
                    let along = self.bin(blk, V, BinOp::SubF, x, from);
                    let t = self.mulf(blk, along, over);
                    let t = self.bin(blk, V, BinOp::MaxF, t, zero);
                    let t = self.bin(blk, V, BinOp::MinF, t, one);
                    let twice = self.mulf(blk, two, t);
                    let rest = self.bin(blk, V, BinOp::SubF, three, twice);
                    let square = self.mulf(blk, t, t);
                    out.push(self.mulf(blk, square, rest));
                }
                out
            }
            spv::GLSL_STD_450_MODF | spv::GLSL_STD_450_MODFSTRUCT => {
                let whole: Vec<Val> = a.iter().map(|&x| self.un(blk, V, UnOp::Trunc, x)).collect();
                let mut out = self.each2(blk, BinOp::SubF, &a, &whole);
                if op == spv::GLSL_STD_450_MODFSTRUCT {
                    out.extend(whole);
                } else {
                    let to = super::need_op(args, 1, "Modf")?;
                    let (ty, LoweredVal::Ptr(to)) = (self.ty_of(args[0])?, self.get_val(blk, to)?)
                    else {
                        return Err(CompileError::new("Modf stores through what is no pointer"));
                    };
                    let whole = self.rest(blk, ty, whole, super::RestMode::default());
                    self.lower_store(blk, to, LoweredVal::from_components(whole))?;
                }
                out
            }
            spv::GLSL_STD_450_FREXP | spv::GLSL_STD_450_FREXPSTRUCT => {
                let mut out: Vec<Val> = a
                    .iter()
                    .map(|&x| self.un(blk, V, UnOp::FrexpMant, x))
                    .collect();
                let exp: Vec<Val> = a
                    .iter()
                    .map(|&x| self.un(blk, V, UnOp::FrexpExp, x))
                    .collect();
                if op == spv::GLSL_STD_450_FREXPSTRUCT {
                    out.extend(exp);
                } else {
                    let to = super::need_op(args, 1, "Frexp")?;
                    let ty = self.ty_of(to)?;
                    let (Some(&SpvType::Pointer { pointee, .. }), LoweredVal::Ptr(to)) =
                        (self.spv.ty(ty), self.get_val(blk, to)?)
                    else {
                        return Err(CompileError::new("Frexp stores through what is no pointer"));
                    };
                    let exp = self.rest(blk, pointee, exp, super::RestMode::default());
                    self.lower_store(blk, to, LoweredVal::from_components(exp))?;
                }
                out
            }
            spv::GLSL_STD_450_LDEXP => {
                let e = arg(self, 1)?;
                let each = a.iter().enumerate();
                each.map(|(k, &x)| self.bin(blk, V, BinOp::Ldexp, x, at(&e, k)))
                    .collect()
            }
            spv::GLSL_STD_450_LENGTH => Vec::from([self.length(blk, &a)?]),
            spv::GLSL_STD_450_DISTANCE => {
                let b = arg(self, 1)?;
                let apart = self.each2(blk, BinOp::SubF, &a, &b);
                Vec::from([self.length(blk, &apart)?])
            }
            spv::GLSL_STD_450_NORMALIZE => {
                let square = self.sum_of_products(blk, a.iter().copied().zip(a.iter().copied()))?;
                let over = self.un(blk, V, UnOp::Rsq, square);
                a.iter().map(|&x| self.mulf(blk, x, over)).collect()
            }
            spv::GLSL_STD_450_CROSS => {
                let b = arg(self, 1)?;
                if a.len() != 3 || b.len() != 3 {
                    return Err(CompileError::new("a cross product of what is no 3-vector"));
                }
                let mut out = Vec::with_capacity(3);
                for k in 0..3 {
                    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                    let left = self.mulf(blk, a[i], b[j]);
                    let right = self.mulf(blk, a[j], b[i]);
                    out.push(self.bin(blk, V, BinOp::SubF, left, right));
                }
                out
            }
            spv::GLSL_STD_450_FACEFORWARD => {
                let (i, nref) = (arg(self, 1)?, arg(self, 2)?);
                let facing = self.sum_of_products(blk, nref.into_iter().zip(i))?;
                let zero = self.float_like(blk, facing, 0.0);
                let opposed = Op::Cmp(CmpOp::LtF, facing, zero);
                let opposed = self.func.emit(blk, self.func.vcc(), opposed);
                let mut out = Vec::with_capacity(a.len());
                for &n in &a {
                    let turned = self.un(blk, V, UnOp::NegF, n);
                    let n = self.ensure_vgpr(blk, n);
                    out.push(self.select(blk, V, opposed, n, turned));
                }
                out
            }
            spv::GLSL_STD_450_REFLECT => {
                let n = arg(self, 1)?;
                let along = self.sum_of_products(blk, n.iter().copied().zip(a.iter().copied()))?;
                let twice = self.bin(blk, V, BinOp::AddF, along, along);
                let mut out = Vec::with_capacity(a.len());
                for (&i, &n) in a.iter().zip(&n) {
                    let back = self.mulf(blk, twice, n);
                    out.push(self.bin(blk, V, BinOp::SubF, i, back));
                }
                out
            }
            spv::GLSL_STD_450_REFRACT => {
                let (n, eta) = (arg(self, 1)?, arg(self, 2)?);
                let eta = at(&eta, 0);
                let d = self.sum_of_products(blk, n.iter().copied().zip(a.iter().copied()))?;
                let [zero, one] = [0.0, 1.0].map(|k| self.float_like(blk, d, k));
                let dd = self.mulf(blk, d, d);
                let rest = self.bin(blk, V, BinOp::SubF, one, dd);
                let ee = self.mulf(blk, eta, eta);
                let lost = self.mulf(blk, ee, rest);
                let k = self.bin(blk, V, BinOp::SubF, one, lost);
                let none = self
                    .func
                    .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::LtF, k, zero));
                let root = self.un(blk, V, UnOp::Sqrt, k);
                let ed = self.mulf(blk, eta, d);
                let along = self.bin(blk, V, BinOp::AddF, ed, root);
                let mut out = Vec::with_capacity(a.len());
                for (&i, &n) in a.iter().zip(&n) {
                    let through = self.mulf(blk, eta, i);
                    let back = self.mulf(blk, along, n);
                    let bent = self.bin(blk, V, BinOp::SubF, through, back);
                    out.push(self.select(blk, V, none, zero, bent));
                }
                out
            }
            _ => return Ok(None),
        };
        Ok(Some(LoweredVal::from_components(out)))
    }

    fn unpack_norm(&mut self, blk: BlockId, field: Field, word: Val) -> Vec<Val> {
        let Field { bits, signed } = field;
        let [high, low] = field.reciprocal().map(|k| self.float(blk, k));
        let minus_one = self.float(blk, -1.0);
        let cvt = if signed {
            UnOp::CvtF32I32
        } else {
            UnOp::CvtF32U32
        };
        (0..32 / bits)
            .map(|k| {
                let f = self.field(blk, word, k * bits, bits, signed);
                let f = self.un(blk, V, cvt, f);
                let small = self.mulf(blk, f, low);
                let q = self.fma(blk, f, high, small);
                match signed {
                    true => self.bin(blk, V, BinOp::MaxF, q, minus_one),
                    false => q,
                }
            })
            .collect()
    }

    fn pack_norm(&mut self, blk: BlockId, field: Field, a: &[Val]) -> Result<Val, CompileError> {
        let Field { bits, signed } = field;
        if a.len() as u32 != 32 / bits {
            return Err(CompileError::new("a pack of the wrong count of fields"));
        }
        let [one, minus_one, top] = [1.0, -1.0, field.top()].map(|k| self.float(blk, k));
        // The unsigned conversion saturates, so a negative unorm needs no clamp.
        let cvt = if signed {
            UnOp::CvtI32F32
        } else {
            UnOp::CvtU32F32
        };
        let mut fields = Vec::with_capacity(a.len());
        for &c in a {
            let c = self.bin(blk, V, BinOp::MinF, c, one);
            let c = match signed {
                true => self.bin(blk, V, BinOp::MaxF, c, minus_one),
                false => c,
            };
            let c = self.mulf(blk, c, top);
            let c = self.un(blk, V, UnOp::Rndne, c);
            fields.push(self.un(blk, V, cvt, c));
        }
        Ok(self.laid(blk, &fields, bits, signed))
    }

    fn laid(&mut self, blk: BlockId, fields: &[Val], bits: u32, dirty: bool) -> Val {
        let mask = self.emit_const_s(blk, (1 << bits) - 1);
        let mut word = self.emit_const_s(blk, 0);
        for (k, &c) in (0..).zip(fields) {
            let c = match dirty && k + 1 < fields.len() {
                true => self.bin(blk, V, BinOp::And, c, mask),
                false => c,
            };
            word = match k {
                0 => c,
                _ => {
                    let at = self.emit_const_s(blk, k as u32 * bits);
                    let c = self.bin(blk, V, BinOp::Shl, c, at);
                    self.bin(blk, V, BinOp::Or, word, c)
                }
            };
        }
        word
    }

    fn each2(&mut self, blk: BlockId, op: BinOp, a: &[Val], b: &[Val]) -> Vec<Val> {
        let pairs = a.iter().zip(b);
        pairs.map(|(&x, &y)| self.bin(blk, V, op, x, y)).collect()
    }

    fn length(&mut self, blk: BlockId, v: &[Val]) -> Result<Val, CompileError> {
        if let [x] = *v {
            return Ok(self.un(blk, V, UnOp::AbsF, x));
        }
        let square = self.sum_of_products(blk, v.iter().copied().zip(v.iter().copied()))?;
        Ok(self.un(blk, V, UnOp::Sqrt, square))
    }

    pub(super) fn lower_wide(
        &mut self,
        blk: BlockId,
        op: u16,
        operands: &[u32],
    ) -> Result<LoweredVal, CompileError> {
        let operand = |this: &mut Self, k: usize| {
            let id = super::need_op(operands, k, "a wide integer operation")?;
            this.get_val(blk, id)?.as_components()
        };
        let (a, b) = (operand(self, 0)?, operand(self, 1)?);
        // Narrow operands come extended, so their whole sum or product is
        // in the dword: its bits above their width are the high half.
        let bits = self.component_bits(self.ty_of(operands[0])?);
        let (mut low, mut high) = (Vec::new(), Vec::new());
        for (&a, &b) in a.iter().zip(&b) {
            let whole = match op {
                spv::OPIADDCARRY => BinOp::Add,
                spv::OPISUBBORROW => BinOp::Sub,
                _ => BinOp::Mul,
            };
            let l = self.bin(blk, V, whole, a, b);
            let cmp = |this: &mut Self, x, y| {
                (this.func).emit(blk, this.func.vcc(), Op::Cmp(CmpOp::LtU32, x, y))
            };
            let above = |this: &mut Self, shift| {
                let by = this.emit_const_s(blk, bits);
                this.bin(blk, V, shift, l, by)
            };
            let h = match (op, bits) {
                (spv::OPISUBBORROW, _) => cmp(self, a, b),
                (spv::OPIADDCARRY, 32) => cmp(self, l, a),
                (spv::OPUMULEXTENDED, 32) => self.bin(blk, V, BinOp::MulHiU, a, b),
                (spv::OPSMULEXTENDED, 32) => self.bin(blk, V, BinOp::MulHiI, a, b),
                (spv::OPSMULEXTENDED, _) => above(self, BinOp::Ashr),
                _ => above(self, BinOp::Lshr),
            };
            low.push(l);
            high.push(self.ensure_vgpr(blk, h));
        }
        low.extend(high);
        Ok(LoweredVal::from_components(low))
    }
}

#[cfg(test)]
mod tests {
    use super::NORMS;

    #[test]
    fn a_field_divides_exactly() {
        for field in NORMS.iter().filter(|n| !n.pack).map(|n| n.field) {
            let [high, low] = field.reciprocal();
            let span = 1i32 << field.bits;
            let least = if field.signed { -span / 2 } else { 0 };
            for f in (least..least + span).map(|f| f as f32) {
                let want = f / field.top();
                let got = f.mul_add(high, f * low);
                assert_eq!(got.to_bits(), want.to_bits(), "{f} / {}", field.top());
            }
        }
    }
}
