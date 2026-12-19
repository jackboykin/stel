use alloc::vec::Vec;

use super::int64::Long;
use super::{LowerCtx, LoweredVal, need_op, need_ty};
use crate::ir::{BinOp, BlockId, CmpOp, Op, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::SpvInst;
use crate::spirv_defs as spv;

const V: ValInfo = ValInfo::V1;
const D: ValInfo = ValInfo::V2;
const SIGN: u32 = 0x8000_0000;
const EXPONENT: u32 = 0x7ff0_0000;
const ONE: u32 = 0x3ff0_0000;

impl LowerCtx<'_> {
    pub(super) fn is_double(&self, x: Val) -> bool {
        self.func.info(x) == D
    }

    pub(super) fn double(&mut self, blk: BlockId, low: Val, high: Val) -> Val {
        self.func.emit(blk, D, Op::Combine(Vec::from([low, high])))
    }

    pub(super) fn dwords(&mut self, blk: BlockId, x: Val) -> Long {
        [0, 1].map(|k| self.func.emit(blk, V, Op::Extract(x, k)))
    }

    pub(super) fn float_like(&mut self, blk: BlockId, like: Val, k: f64) -> Val {
        if !self.is_double(like) {
            return self.emit_const_s(blk, (k as f32).to_bits());
        }
        let bits = k.to_bits();
        let low = self.emit_const_s(blk, bits as u32);
        let high = self.emit_const_s(blk, (bits >> 32) as u32);
        self.double(blk, low, high)
    }

    pub(super) fn fma(&mut self, blk: BlockId, a: Val, b: Val, c: Val) -> Val {
        let info = if self.is_double(a) { D } else { V };
        self.func.emit(blk, info, Op::VFma(a, b, c))
    }

    fn word(&mut self, blk: BlockId, op: BinOp, x: Val, k: u32) -> Val {
        let k = self.emit_const_s(blk, k);
        self.bin(blk, V, op, x, k)
    }

    pub(super) fn met(&mut self, blk: BlockId, cmp: CmpOp, a: Val, b: Val) -> Val {
        self.func.emit(blk, self.func.vcc(), Op::Cmp(cmp, a, b))
    }

    pub(super) fn double_un(&mut self, blk: BlockId, op: UnOp, x: Val) -> Val {
        let narrows = matches!(
            op,
            UnOp::CvtI32F64 | UnOp::CvtU32F64 | UnOp::CvtF32F64 | UnOp::FrexpExp
        );
        match op {
            UnOp::NegF | UnOp::AbsF => {
                let [low, high] = self.dwords(blk, x);
                let high = match op {
                    UnOp::NegF => self.word(blk, BinOp::Xor, high, SIGN),
                    _ => self.word(blk, BinOp::And, high, !SIGN),
                };
                self.double(blk, low, high)
            }
            UnOp::Rcp => {
                let one = self.float_like(blk, x, 1.0);
                self.quotient(blk, one, x)
            }
            UnOp::Sqrt => self.root(blk, x),
            UnOp::Rsq => {
                let root = self.root(blk, x);
                self.double_un(blk, UnOp::Rcp, root)
            }
            _ if narrows => self.func.emit(blk, V, Op::Un(op, x)),
            _ => self.func.emit(blk, D, Op::Un(op, x)),
        }
    }

    /// `x` times 2^256 where it is below 2^-767, and the exponent that adds.
    /// The steps below would lose so small an `x`, and a denormal becomes normal.
    fn raised(&mut self, blk: BlockId, x: Val) -> [Val; 2] {
        let [_, high] = self.dwords(blk, x);
        let exponent = self.word(blk, BinOp::And, high, EXPONENT);
        let (by, zero) = (self.emit_const_s(blk, 256 << 20), self.emit_const_s(blk, 0));
        let low = self.met(blk, CmpOp::LtU32, exponent, by);
        let by = self.select(blk, V, low, by, zero);
        let up = self.word(blk, BinOp::Add, by, ONE);
        let up = self.double(blk, zero, up);
        [self.bin(blk, D, BinOp::MulF, x, up), by]
    }

    /// `x / y`, with `y` as `m * 2^k`, `m` in [2, 4). A Newton step sharpens
    /// the single reciprocal of `m`, one more the quotient by its remainder,
    /// and only then is it scaled by `2^-k`, so nothing overflows midway.
    /// A zero's `2^-k` is infinity, and an infinity's and a NaN's is zero.
    pub(super) fn quotient(&mut self, blk: BlockId, x: Val, y: Val) -> Val {
        if !self.is_double(y) {
            let over = self.un(blk, V, UnOp::Rcp, y);
            return self.bin(blk, V, BinOp::MulF, x, over);
        }
        let ([x, x_up], [y, y_up]) = (self.raised(blk, x), self.raised(blk, y));
        let [low, high] = self.dwords(blk, y);
        let fraction = self.word(blk, BinOp::And, high, !EXPONENT);
        let m = self.word(blk, BinOp::Or, fraction, 0x4000_0000);
        let minus = self.word(blk, BinOp::Xor, m, SIGN);
        let (m, minus) = (self.double(blk, low, m), self.double(blk, low, minus));
        let near = self.un(blk, V, UnOp::CvtF32F64, m);
        let near = self.un(blk, V, UnOp::Rcp, near);
        let over = self.un(blk, D, UnOp::CvtF64F32, near);
        let [zero, one] = [0.0, 1.0].map(|k| self.float_like(blk, y, k));
        let off = self.fma(blk, minus, over, one);
        let over = self.fma(blk, off, over, over);
        let near = self.bin(blk, D, BinOp::MulF, x, over);
        let left = self.fma(blk, minus, near, x);
        let nearer = self.fma(blk, left, over, near);
        // A zero leaves no remainder and keeps its sign; an infinity leaves NaN.
        let some = self.met(blk, CmpOp::NeF, left, zero);
        let q = self.select(blk, D, some, nearer, near);
        let exponent = self.word(blk, BinOp::And, high, EXPONENT);
        let most = self.emit_const_s(blk, EXPONENT);
        let scale = self.bin(blk, V, BinOp::Sub, most, exponent);
        let raise = self.bin(blk, V, BinOp::Sub, y_up, x_up);
        let raise = self.word(blk, BinOp::Add, raise, ONE);
        let none = self.emit_const_s(blk, 0);
        let (scale, raise) = (self.double(blk, none, scale), self.double(blk, none, raise));
        let out = self.bin(blk, D, BinOp::MulF, q, scale);
        let out = self.bin(blk, D, BinOp::MulF, out, raise);
        let nan = self.met(blk, CmpOp::UnordNeF, y, y);
        self.select(blk, D, nan, y, out)
    }

    /// The square root of `x`, as `m * 4^k` with `m` in [1, 4): Goldschmidt's
    /// step sharpens the single reciprocal root of `m`, and a Newton step from
    /// what `g * g` leaves of `m` lands on the nearest double.
    fn root(&mut self, blk: BlockId, x: Val) -> Val {
        let [raised, up] = self.raised(blk, x);
        let [low, high] = self.dwords(blk, raised);
        let odd = self.word(blk, BinOp::And, high, 0x0010_0000);
        let two = self.emit_const_s(blk, 0x4000_0000);
        let exponent = self.bin(blk, V, BinOp::Sub, two, odd);
        let fraction = self.word(blk, BinOp::And, high, !EXPONENT);
        let m = self.bin(blk, V, BinOp::Or, fraction, exponent);
        let minus = self.word(blk, BinOp::Xor, m, SIGN);
        let (m, minus) = (self.double(blk, low, m), self.double(blk, low, minus));
        let near = self.un(blk, V, UnOp::CvtF32F64, m);
        let near = self.un(blk, V, UnOp::Rsq, near);
        let near = self.un(blk, D, UnOp::CvtF64F32, near);
        let [half, minus_half] = [0.5, -0.5].map(|k| self.float_like(blk, x, k));
        let g = self.bin(blk, D, BinOp::MulF, m, near);
        let h = self.bin(blk, D, BinOp::MulF, near, minus_half);
        let off = self.fma(blk, g, h, half);
        let g = self.fma(blk, g, off, g);
        let h = self.fma(blk, h, off, h);
        let over = self.fma(blk, g, g, minus);
        let g = self.fma(blk, over, h, g);
        // Half the exponent, less half of what `x` was raised by.
        let exponent = self.word(blk, BinOp::And, high, EXPONENT);
        let scale = self.word(blk, BinOp::Add, exponent, ONE);
        let scale = self.bin(blk, V, BinOp::Sub, scale, up);
        let scale = self.word(blk, BinOp::Lshr, scale, 1);
        let scale = self.word(blk, BinOp::And, scale, EXPONENT);
        let zero = self.emit_const_s(blk, 0);
        let scale = self.double(blk, zero, scale);
        let root = self.bin(blk, D, BinOp::MulF, g, scale);
        // Zero, infinity and NaN are their own roots; below zero it is NaN already.
        let none = self.met(blk, CmpOp::EqU32, exponent, zero);
        let most = self.emit_const_s(blk, EXPONENT);
        let endless = self.met(blk, CmpOp::GeI32, high, most);
        let [own_low, own_high] = self.dwords(blk, x);
        let [root_low, root_high] = self.dwords(blk, root);
        let out = [(own_low, root_low), (own_high, root_high)].map(|(own, root)| {
            let out = self.select(blk, V, none, own, root);
            self.select(blk, V, endless, own, out)
        });
        self.double(blk, out[0], out[1])
    }

    /// `x` rounded to a single with its last bit set where inexact, so that
    /// rounding it on to a half rounds as `x` would.
    fn odd_single(&mut self, blk: BlockId, x: Val) -> Val {
        let near = self.un(blk, V, UnOp::CvtF32F64, x);
        let back = self.un(blk, D, UnOp::CvtF64F32, near);
        let [reached, asked] = [back, x].map(|v| self.double_un(blk, UnOp::AbsF, v));
        let past = self.met(blk, CmpOp::GtF, reached, asked);
        let inward = self.word(blk, BinOp::Sub, near, 1);
        let toward_zero = self.select(blk, V, past, inward, near);
        let inexact = self.met(blk, CmpOp::NeF, back, x);
        let odd = self.word(blk, BinOp::Or, toward_zero, 1);
        self.select(blk, V, inexact, odd, toward_zero)
    }

    pub(super) fn lower_float_convert(
        &mut self,
        blk: BlockId,
        src_id: u32,
        dst_ty: u32,
    ) -> Result<LoweredVal, CompileError> {
        let from = self.float_bits(self.ty_of(src_id)?);
        let to = self.float_bits(dst_ty);
        let comps = self.get_val(blk, src_id)?.as_components()?;
        let each = comps.into_iter().map(|x| match (from, to) {
            (Some(8 | 16 | 32), Some(8 | 16 | 32)) | (Some(64), Some(64)) => Ok(x),
            (Some(8 | 16 | 32), Some(64)) => Ok(self.un(blk, D, UnOp::CvtF64F32, x)),
            (Some(64), Some(32)) => Ok(self.un(blk, V, UnOp::CvtF32F64, x)),
            (Some(64), Some(8 | 16)) => Ok(self.odd_single(blk, x)),
            _ => Err(CompileError::new(alloc::format!(
                "unsupported float width conversion {from:?} -> {to:?}"
            ))),
        });
        Ok(LoweredVal::from_components(each.collect::<Result<_, _>>()?))
    }

    pub(super) fn lower_convert(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<LoweredVal, CompileError> {
        let what = "a conversion between an integer and a float";
        let (ty, src) = (need_ty(inst, what)?, need_op(&inst.operands, 0, what)?);
        let comps = self.get_val(blk, src)?.as_components()?;
        let signed = matches!(inst.opcode, spv::OPCONVERTSTOF | spv::OPCONVERTFTOS);
        let mut out = Vec::with_capacity(comps.len());
        if matches!(inst.opcode, spv::OPCONVERTFTOS | spv::OPCONVERTFTOU) {
            let long = self.int_bits(ty) == Some(64);
            for x in comps {
                match long {
                    true => out.extend(self.float_to_long(blk, x, signed)),
                    false => out.push(self.float_to_int(blk, x, signed)),
                }
            }
        } else {
            let double = self.float_bits(ty) == Some(64);
            let dwords = if self.is_int64_id(src) { 2 } else { 1 };
            for x in comps.chunks_exact(dwords) {
                out.push(match *x {
                    [low, high] if double => self.long_to_double(blk, [low, high], signed),
                    [low, high] => self.long_to_single(blk, [low, high], signed),
                    _ => self.int_to_float(blk, x[0], signed, double),
                });
            }
        }
        Ok(LoweredVal::from_components(out))
    }

    fn int_to_float(&mut self, blk: BlockId, x: Val, signed: bool, double: bool) -> Val {
        match (double, signed) {
            (false, true) => self.un(blk, V, UnOp::CvtF32I32, x),
            (false, false) => self.un(blk, V, UnOp::CvtF32U32, x),
            (true, true) => self.un(blk, D, UnOp::CvtF64I32, x),
            (true, false) => self.un(blk, D, UnOp::CvtF64U32, x),
        }
    }

    fn float_to_int(&mut self, blk: BlockId, x: Val, signed: bool) -> Val {
        let op = match (self.is_double(x), signed) {
            (false, true) => UnOp::CvtI32F32,
            (false, false) => UnOp::CvtU32F32,
            (true, true) => UnOp::CvtI32F64,
            (true, false) => UnOp::CvtU32F64,
        };
        self.un(blk, V, op, x)
    }

    fn long_to_double(&mut self, blk: BlockId, [low, high]: Long, signed: bool) -> Val {
        let high = self.int_to_float(blk, high, signed, true);
        let low = self.int_to_float(blk, low, false, true);
        let dword = self.float_like(blk, high, 4_294_967_296.0);
        self.fma(blk, high, dword, low)
    }

    /// The low bits fold into one sticky bit below the 53 a double holds,
    /// so the double's rounding to a single rounds once.
    fn long_to_single(&mut self, blk: BlockId, x: Long, signed: bool) -> Val {
        let sign = signed.then(|| self.sign64(blk, x));
        let [low, high] = match sign {
            Some(sign) => self.negated_where64(blk, x, sign),
            None => x,
        };
        let below = self.word(blk, BinOp::And, low, 0x7ff);
        let any = self.word(blk, BinOp::Add, below, 0x7ff);
        let stuck = self.bin(blk, V, BinOp::Or, low, any);
        let stuck = self.word(blk, BinOp::And, stuck, !0x7ff);
        let above = self.word(blk, BinOp::Lshr, high, 21);
        let zero = self.emit_const_s(blk, 0);
        let large = self.met(blk, CmpOp::NeU32, above, zero);
        let low = self.ensure_vgpr(blk, low);
        let low = self.select(blk, V, large, stuck, low);
        let size = self.long_to_double(blk, [low, high], false);
        let size = self.un(blk, V, UnOp::CvtF32F64, size);
        match sign {
            Some(sign) => {
                let sign = self.word(blk, BinOp::And, sign, SIGN);
                self.bin(blk, V, BinOp::Xor, size, sign)
            }
            None => size,
        }
    }

    fn float_to_long(&mut self, blk: BlockId, x: Val, signed: bool) -> Long {
        let x = match self.is_double(x) {
            true => x,
            false => self.un(blk, D, UnOp::CvtF64F32, x),
        };
        let size = match signed {
            true => self.double_un(blk, UnOp::AbsF, x),
            false => x,
        };
        let [down, up] = [1.0 / 4_294_967_296.0, -4_294_967_296.0];
        let [down, up] = [down, up].map(|k| self.float_like(blk, x, k));
        let over = self.bin(blk, D, BinOp::MulF, size, down);
        let high = self.un(blk, V, UnOp::CvtU32F64, over);
        let taken = self.un(blk, D, UnOp::CvtF64U32, high);
        let left = self.fma(blk, taken, up, size);
        let low = self.un(blk, V, UnOp::CvtU32F64, left);
        if !signed {
            return [low, high];
        }
        let [_, top] = self.dwords(blk, x);
        let sign = self.word(blk, BinOp::Ashr, top, 31);
        self.negated_where64(blk, [low, high], sign)
    }
}
