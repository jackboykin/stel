use alloc::vec::Vec;

use super::{LowerCtx, LoweredVal, name, need_op};
use crate::ir::{BinOp, BlockId, Op, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::{SpvInst, SpvType};
use crate::spirv_defs as spv;

impl LowerCtx<'_> {
    /// `OpGroupNonUniformShuffle` and its kin: each lane takes the value as
    /// the lane it names holds it. A lane named past the wave or off gives
    /// what SPIR-V leaves undefined.
    pub(super) fn shuffle(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<LoweredVal, CompileError> {
        if self.scope(inst, 0)? != spv::SCOPE_SUBGROUP {
            return Err(CompileError::new("a shuffle wider than the subgroup"));
        }
        let what = name(inst.opcode);
        let x = self.get_val(blk, need_op(&inst.operands, 1, what)?)?;
        let by = self
            .get_val(blk, need_op(&inst.operands, 2, what)?)?
            .as_scalar()?;
        let by = self.ensure_vgpr(blk, by);
        let lane = match inst.opcode {
            spv::OPGROUPNONUNIFORMSHUFFLE => by,
            op => {
                let me = self.func.emit(blk, ValInfo::V1, Op::LaneId);
                let bop = match op {
                    spv::OPGROUPNONUNIFORMSHUFFLEXOR => BinOp::Xor,
                    spv::OPGROUPNONUNIFORMSHUFFLEUP => BinOp::Sub,
                    _ => BinOp::Add,
                };
                self.bin(blk, ValInfo::V1, bop, me, by)
            }
        };
        let two = self.emit_const_s(blk, 2);
        let addr = self.bin(blk, ValInfo::V1, BinOp::Shl, lane, two);
        let ty = inst
            .ty
            .ok_or_else(|| CompileError::new("a shuffle without a type"))?;
        let truth = self.is_bool(ty);
        let parts = x.as_components()?;
        let moved = parts
            .into_iter()
            .map(|c| self.read_lane(blk, addr, c, truth));
        Ok(LoweredVal::from_components(
            moved.collect::<Result<Vec<Val>, _>>()?,
        ))
    }

    fn lane_word(&mut self, blk: BlockId, x: Val, truth: bool) -> Result<Val, CompileError> {
        let x = if truth { self.ensure_vcc(blk, x) } else { x };
        let x = self.ensure_vgpr(blk, x);
        if self.func.info(x).width != 1 {
            return Err(CompileError::new("a subgroup operation on a 64-bit value"));
        }
        Ok(x)
    }

    fn read_lane(
        &mut self,
        blk: BlockId,
        addr: Val,
        x: Val,
        truth: bool,
    ) -> Result<Val, CompileError> {
        let data = self.lane_word(blk, x, truth)?;
        let got = self
            .func
            .emit(blk, ValInfo::V1, Op::Bpermute { addr, data });
        Ok(if truth {
            self.ensure_vcc(blk, got)
        } else {
            got
        })
    }

    fn is_bool(&self, ty: u32) -> bool {
        match self.spv.ty(ty) {
            Some(SpvType::Bool) => true,
            Some(SpvType::Vector { elem, .. }) => matches!(self.spv.ty(*elem), Some(SpvType::Bool)),
            _ => false,
        }
    }
}
