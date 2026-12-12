//! Cooperative matrices. A wave of 32 holds a 16x16 matrix eight elements
//! to a lane, in the registers `v_wmma` takes it in: lane `l` has elements
//! `8 * (l / 16)` and the seven after of line `l % 16`, a line being a row
//! of a product's first matrix and a column of any other. Halves rest two
//! to a dword, the lower first.

use alloc::boxed::Box;
use alloc::vec::Vec;

use super::{AddrExpr, LowerCtx, LoweredVal, Mem, Ptr, need_op, need_result, need_ty};
use crate::ir::{BinOp, BlockId, Op, Part, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::{Coop, SpvInst};
use crate::spirv_defs as spv;

/// The elements of a matrix a lane holds.
pub(super) const PER_LANE: usize = 8;

/// Where each stretch of a lane's elements starts in memory, how many
/// components it is, and what part of a dword each takes.
type Runs = Vec<(AddrExpr, usize, Part)>;

impl LowerCtx<'_> {
    pub(super) fn lower_coop(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let ops = &inst.operands;
        let coherent = |ptr: &mut Ptr, mask: Option<&u32>, bits: u32| {
            if mask.is_some_and(|m| m & (bits | spv::MEM_ACCESS_NONPRIVATEPOINTER) != 0) {
                ptr.make_coherent();
            }
        };
        match inst.opcode {
            spv::OPCOOPERATIVEMATRIXLENGTHKHR => {
                let res = need_result(inst, "OpCooperativeMatrixLengthKHR")?;
                let len = self.emit_const_s(blk, PER_LANE as u32);
                self.set_val(res, LoweredVal::Scalar(len));
            }
            spv::OPCOOPERATIVEMATRIXMULADDKHR => {
                let res = need_result(inst, "OpCooperativeMatrixMulAddKHR")?;
                if ops.get(3).is_some_and(|&how| how != 0) {
                    return Err(CompileError::new(
                        "a cooperative matrix product of signed or saturating elements",
                    ));
                }
                let mut whole = |k: usize| {
                    let id = need_op(ops, k, "OpCooperativeMatrixMulAddKHR")?;
                    let comps = self.get_val(blk, id)?.as_components()?;
                    Ok::<_, CompileError>((self.gathered(blk, &comps), comps.len()))
                };
                let ((a, wa), (b, wb), (acc, wc)) = (whole(0)?, whole(1)?, whole(2)?);
                if [wa, wb, wc] != [4, 4, 8] {
                    return Err(CompileError::new(
                        "a cooperative matrix product not of halves onto floats",
                    ));
                }
                let sum = (self.func).emit(blk, ValInfo::vgpr(8), Op::Wmma { a, b, acc });
                let comps = (0..8).map(|k| self.func.emit(blk, ValInfo::V1, Op::Extract(sum, k)));
                let comps = LoweredVal::Vec(comps.collect());
                self.set_val(res, comps);
            }
            spv::OPCOOPERATIVEMATRIXLOADKHR => {
                let res = need_result(inst, "OpCooperativeMatrixLoadKHR")?;
                let coop = self.coop_of(need_ty(inst, "OpCooperativeMatrixLoadKHR")?)?;
                let mut ptr =
                    self.resolve_ptr(blk, need_op(ops, 0, "OpCooperativeMatrixLoadKHR")?)?;
                coherent(&mut ptr, ops.get(3), spv::MEM_ACCESS_MAKEPOINTERVISIBLE);
                let (mem, runs) = self.coop_runs(blk, coop, ptr, &ops[1..])?;
                let mut comps = Vec::with_capacity(PER_LANE);
                for (at, count, part) in runs {
                    comps.extend(self.load_run(blk, mem, at, count, part)?);
                }
                if comps.len() != coop.dwords() {
                    let pair = |c: &[Val]| Op::VLshlAddU32 {
                        a: c[1],
                        shift: 16,
                        b: c[0],
                    };
                    let packed = comps
                        .chunks(2)
                        .map(|c| self.func.emit(blk, ValInfo::V1, pair(c)));
                    comps = packed.collect();
                }
                self.set_val(res, LoweredVal::Vec(comps));
            }
            _ => {
                let mut ptr =
                    self.resolve_ptr(blk, need_op(ops, 0, "OpCooperativeMatrixStoreKHR")?)?;
                let obj = need_op(ops, 1, "OpCooperativeMatrixStoreKHR")?;
                let coop = self.coop_of(self.ty_of(obj)?)?;
                coherent(&mut ptr, ops.get(4), spv::MEM_ACCESS_MAKEPOINTERAVAILABLE);
                let (mem, runs) = self.coop_runs(blk, coop, ptr, &ops[2..])?;
                let mut comps = self.get_val(blk, obj)?.as_components()?;
                if runs.len() > comps.len() {
                    let by = self.emit_const_s(blk, 16);
                    let upper = |this: &mut Self, w| this.bin(blk, ValInfo::V1, BinOp::Lshr, w, by);
                    comps = (comps.iter()).flat_map(|&w| [w, upper(self, w)]).collect();
                }
                let mut rest = comps.as_slice();
                for (at, count, part) in runs {
                    let (run, after) = rest.split_at(count);
                    self.store_run(blk, mem, at, run, part)?;
                    rest = after;
                }
            }
        }
        Ok(())
    }

    fn coop_of(&self, ty: u32) -> Result<Coop, CompileError> {
        (self.spv.coop(ty)?)
            .ok_or_else(|| CompileError::new("a cooperative matrix of another type"))
    }

    pub(super) fn packs_halves(&self, ty: u32) -> Result<bool, CompileError> {
        Ok(matches!(self.spv.coop(ty)?, Some(Coop { bits: 16, .. })))
    }

    /// Where memory keeps what a lane holds of a matrix, by the layout and
    /// stride in `how`. A lane's elements along a line are read four dwords
    /// at once: VUID-RuntimeSpirv-OpCooperativeMatrixLoadKHR-08986 aligns the
    /// pointer and the stride to 16 bytes.
    fn coop_runs(
        &mut self,
        blk: BlockId,
        coop: Coop,
        ptr: Ptr,
        how: &[u32],
    ) -> Result<(Mem, Runs), CompileError> {
        let Ptr::Mem {
            mem,
            offset,
            pointee_ty,
            ..
        } = ptr
        else {
            return Err(CompileError::new(
                "a cooperative matrix kept outside memory",
            ));
        };
        let &[layout, stride, ..] = how else {
            return Err(CompileError::new(
                "a cooperative matrix in memory without a stride",
            ));
        };
        let first = coop.usage == spv::COOP_USE_MATRIXAKHR;
        let on_end = match self.spv.const_u32(layout) {
            Some(spv::COOP_LAYOUT_ROWMAJORKHR) => first,
            Some(spv::COOP_LAYOUT_COLUMNMAJORKHR) => !first,
            _ => {
                return Err(CompileError::new(
                    "a cooperative matrix laid out neither by rows nor by columns",
                ));
            }
        };
        let (size, step) = (coop.bits / 8, self.spv.type_size_bytes(pointee_ty)?);
        let lane = self.func.emit(blk, ValInfo::V1, Op::LaneId);
        let (low, four) = (self.emit_const_s(blk, 15), self.emit_const_s(blk, 4));
        let line = self.bin(blk, ValInfo::V1, BinOp::And, lane, low);
        let upper = self.bin(blk, ValInfo::V1, BinOp::Lshr, lane, four);
        let per = PER_LANE as u32;
        let (stepped, steps, along, run) = if on_end {
            (line, 1, upper, per)
        } else {
            (upper, per, line, 1)
        };
        let known = self.known(stride).map(|k| k.wrapping_mul(step));
        let (pitch, stepped) = match known {
            Some(pitch) => {
                let by = pitch.wrapping_mul(steps);
                (None, self.scale_by_const(blk, stepped, by))
            }
            None => {
                let stride = self.index(blk, stride)?;
                let pitch = self.scale_by_const(blk, stride, step);
                let stepped = self.scale_by_const(blk, stepped, steps);
                let stepped = self.bin(blk, ValInfo::V1, BinOp::Mul, stepped, pitch);
                (Some(pitch), stepped)
            }
        };
        let along = self.scale_by_const(blk, along, run * size);
        let at = self.add_dyn_addr(blk, offset, stepped);
        let at = self.add_dyn_addr(blk, at, along);
        if on_end {
            let runs = (0..coop.dwords() as u32).step_by(4);
            let runs = runs.map(|k| (self.add_const_addr(at.clone(), 4 * k), 4, Part::Dwords));
            return Ok((mem, runs.collect()));
        }
        let part = match size {
            2 => Part::Half,
            _ => Part::Dwords,
        };
        let mut runs = Vec::with_capacity(PER_LANE);
        for k in 0..PER_LANE as u32 {
            let at = match (known, pitch) {
                (Some(pitch), _) => self.add_const_addr(at.clone(), k.wrapping_mul(pitch)),
                (None, Some(pitch)) => {
                    let over = self.scale_by_const(blk, pitch, k);
                    self.add_dyn_addr(blk, at.clone(), over)
                }
                (None, None) => at.clone(),
            };
            runs.push((at, 1, part));
        }
        Ok((mem, runs))
    }

    pub(super) fn coop_filled(
        &mut self,
        blk: BlockId,
        coop: Coop,
        comps: &[Val],
    ) -> Result<Vec<Val>, CompileError> {
        let &[x] = comps else {
            return Err(CompileError::new(
                "a cooperative matrix made of more than one scalar",
            ));
        };
        let each = match coop.bits {
            16 => {
                let (a, b) = (self.ensure_vgpr(blk, x), self.extend(blk, x, 16, false));
                let both = Op::VLshlAddU32 { a, shift: 16, b };
                self.func.emit(blk, ValInfo::V1, both)
            }
            _ => x,
        };
        Ok(alloc::vec![each; coop.dwords()])
    }

    pub(super) fn local_half(
        &mut self,
        blk: BlockId,
        whole: Ptr,
        ty: u32,
        indices: &[u32],
    ) -> Result<Ptr, CompileError> {
        let &[idx] = indices else {
            return Err(CompileError::new(
                "a step into an element of a cooperative matrix",
            ));
        };
        Ok(Ptr::LocalHalf {
            whole: Box::new(whole),
            ty,
            idx: self.index(blk, idx)?,
        })
    }

    fn half_place(&mut self, blk: BlockId, idx: Val) -> (Val, Val) {
        if let Some(&k) = self.consts.get(&idx) {
            return (
                self.emit_const_s(blk, k / 2),
                self.emit_const_s(blk, 16 * (k % 2)),
            );
        }
        let (one, four) = (self.emit_const_s(blk, 1), self.emit_const_s(blk, 4));
        let info = self.like(&[idx]);
        let word = self.bin(blk, info, BinOp::Lshr, idx, one);
        let odd = self.bin(blk, info, BinOp::And, idx, one);
        (word, self.bin(blk, info, BinOp::Shl, odd, four))
    }

    pub(super) fn half_of(
        &mut self,
        blk: BlockId,
        words: &[Val],
        idx: Val,
    ) -> Result<Val, CompileError> {
        let (word, bit) = self.half_place(blk, idx);
        let within = match self.consts.get(&word) {
            Some(&k) => *words
                .get(k as usize)
                .ok_or_else(|| CompileError::new("an element past a cooperative matrix's last"))?,
            None => self.pick(blk, words, word)?,
        };
        if self.consts.get(&bit) == Some(&0) {
            return Ok(within);
        }
        Ok(self.bin(blk, self.like(&[within, bit]), BinOp::Lshr, within, bit))
    }

    pub(super) fn put_half(&mut self, blk: BlockId, words: &mut [Val], idx: Val, half: Val) {
        let (word, bit) = self.half_place(blk, idx);
        let other = self.emit_const_s(blk, 0xffff_0000);
        let other = self.bin(blk, self.like(&[bit]), BinOp::Lshr, other, bit);
        let low = self.extend(blk, half, 16, false);
        let put = self.bin(blk, self.like(&[low, bit]), BinOp::Shl, low, bit);
        let named = self.consts.get(&word).copied();
        for (k, w) in words.iter_mut().enumerate() {
            if named.is_some_and(|n| n as usize != k) {
                continue;
            }
            let info = self.like(&[*w, other, put]);
            let kept = self.bin(blk, info, BinOp::And, *w, other);
            let now = self.bin(blk, info, BinOp::Or, kept, put);
            *w = match named {
                Some(_) => now,
                None => {
                    let here = self.is_element(blk, word, k);
                    let (now, was) = (self.ensure_vgpr(blk, now), self.ensure_vgpr(blk, *w));
                    self.select(blk, ValInfo::V1, here, now, was)
                }
            };
        }
    }
}
