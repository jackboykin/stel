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
const ONE_F32: u32 = 1.0f32.to_bits();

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
            _ if narrows => self.func.emit(blk, V, Op::Un(op, x)),
            _ => self.func.emit(blk, D, Op::Un(op, x)),
        }
    }

    pub(super) fn quotient(&mut self, blk: BlockId, x: Val, y: Val) -> Result<Val, CompileError> {
        if self.is_double(y) {
            return self.soft_double(blk, "quotient(d1;d1;", &[x, y]);
        }
        let over = self.un(blk, V, UnOp::Rcp, y);
        Ok(match self.consts.get(&x) {
            Some(&ONE_F32) => over,
            _ => self.bin(blk, V, BinOp::MulF, x, over),
        })
    }

    pub(super) fn over(&mut self, blk: BlockId, x: Val) -> Result<Val, CompileError> {
        let one = self.float_like(blk, x, 1.0);
        self.quotient(blk, one, x)
    }

    pub(super) fn root(&mut self, blk: BlockId, x: Val) -> Result<Val, CompileError> {
        match self.is_double(x) {
            true => self.soft_double(blk, "root(d1;", &[x]),
            false => Ok(self.un(blk, V, UnOp::Sqrt, x)),
        }
    }

    pub(super) fn over_root(&mut self, blk: BlockId, x: Val) -> Result<Val, CompileError> {
        if !self.is_double(x) {
            return Ok(self.un(blk, V, UnOp::Rsq, x));
        }
        let root = self.root(blk, x)?;
        self.over(blk, root)
    }

    fn soft_double(&mut self, blk: BlockId, name: &str, x: &[Val]) -> Result<Val, CompileError> {
        let x: Vec<Long> = x.iter().map(|&x| self.dwords(blk, x)).collect();
        let x: Vec<&[Val]> = x.iter().map(|x| &x[..]).collect();
        let out = self.soft(blk, name, &x)?;
        Ok(self.double(blk, out[0], out[1]))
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
            (Some(64), Some(8 | 16)) => {
                let x = self.dwords(blk, x);
                Ok(self.soft(blk, "odd(d1;", &[&x])?[0])
            }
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
                if !long {
                    out.push(self.float_to_int(blk, x, signed));
                    continue;
                }
                let x = match self.is_double(x) {
                    true => x,
                    false => self.un(blk, D, UnOp::CvtF64F32, x),
                };
                let name = if signed {
                    "signed_whole(d1;"
                } else {
                    "whole(d1;"
                };
                let x = self.dwords(blk, x);
                out.extend(self.soft(blk, name, &[&x])?);
            }
        } else {
            let double = self.float_bits(ty) == Some(64);
            let dwords = if self.is_int64_id(src) { 2 } else { 1 };
            let name = match (double, signed) {
                (true, true) => "wide(i641;",
                (true, false) => "wide(u641;",
                (false, true) => "narrow(i641;",
                (false, false) => "narrow(u641;",
            };
            for x in comps.chunks_exact(dwords) {
                let made = match x {
                    &[x] => self.int_to_float(blk, x, signed, double),
                    _ => match self.soft(blk, name, &[x])?[..] {
                        [low, high] => self.double(blk, low, high),
                        ref made => made[0],
                    },
                };
                out.push(made);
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
}
