//! Cooperative matrices. A wave of 32 holds a 16x16 matrix eight elements
//! to a lane: lane `l` has elements `8 * (l / 16)` and the seven after of
//! line `l % 16`, a line being a row of a product's first matrix and a
//! column of any other. A lane's elements are its components, each at rest
//! in a dword as any scalar of its type is, so arithmetic, steps, copies and
//! constants take a matrix as they take a vector. They are packed, the
//! lower first, only where `v_wmma` reads them and where memory lays them
//! along a lane's line.

use alloc::vec::Vec;

use super::memory::MemRun;
use super::{LowerCtx, LoweredVal, Mem, Ptr, need_op, need_result, need_ty};
use crate::ir::{BinOp, BlockId, Factors, Op, Part, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::{Coop, SpvInst, SpvType};
use crate::{WaveSize, spirv_defs as spv};

type Runs = Vec<MemRun>;

impl LowerCtx<'_> {
    pub(super) fn lower_coop(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        if self.func.wave != WaveSize::W32 {
            return Err(CompileError::new(
                "a cooperative matrix lies in a wave of 32 lanes",
            ));
        }
        let ops = &inst.operands;
        let coherent = |ptr: &mut Ptr, mask: Option<&u32>, bits: u32| {
            if mask.is_some_and(|m| m & (bits | spv::MEM_ACCESS_NONPRIVATEPOINTER) != 0) {
                ptr.make_coherent();
            }
        };
        match inst.opcode {
            spv::OPCOOPERATIVEMATRIXMULADDKHR => {
                let res = need_result(inst, "OpCooperativeMatrixMulAddKHR")?;
                let how = ops.get(3).copied().unwrap_or(0);
                let mut kinds = [(0, false); 3];
                let mut words = [Val(0); 3];
                for (k, (kind, word)) in kinds.iter_mut().zip(&mut words).enumerate() {
                    let id = need_op(ops, k, "OpCooperativeMatrixMulAddKHR")?;
                    let coop = self.coop_of(self.ty_of(id)?)?;
                    let float = matches!(self.spv.ty(coop.elem), Some(SpvType::Float { .. }));
                    let comps = self.get_val(blk, id)?.as_components()?;
                    let packed = self.packed(blk, coop.bits, &comps);
                    (*kind, *word) = ((coop.bits, float), self.gathered(blk, &packed));
                }
                let signed = [
                    spv::COOP_OPERANDS_MATRIXASIGNEDCOMPONENTSKHR,
                    spv::COOP_OPERANDS_MATRIXBSIGNEDCOMPONENTSKHR,
                ];
                let of = match kinds {
                    _ if how & spv::COOP_OPERANDS_SATURATINGACCUMULATIONKHR != 0 => None,
                    [(16, true), (16, true), (32, true)] => Some(Factors::Halves),
                    [(8, false), (8, false), (32, false)] => Some(Factors::Bytes {
                        signed: signed.map(|bit| how & bit != 0),
                    }),
                    _ => None,
                };
                let Some(of) = of else {
                    return Err(CompileError::new(
                        "a cooperative matrix product neither of halves onto floats nor of bytes onto integers, wrapping",
                    ));
                };
                let [a, b, acc] = words;
                let sum = (self.func).emit(blk, ValInfo::vgpr(8), Op::Wmma { a, b, acc, of });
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
                let mut comps = Vec::with_capacity(Coop::PER_LANE);
                for MemRun {
                    addr: at,
                    count,
                    part,
                } in runs
                {
                    let run = self.load_run(blk, mem, at, count, part)?;
                    comps.extend(match part {
                        Part::Dwords => self.unpacked(blk, coop.bits, &run),
                        _ => run,
                    });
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
                if runs.first().is_some_and(|r| r.part == Part::Dwords) {
                    comps = self.packed(blk, coop.bits, &comps);
                }
                let mut rest = comps.as_slice();
                for MemRun {
                    addr: at,
                    count,
                    part,
                } in runs
                {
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
        let per = Coop::PER_LANE as u32;
        struct CoopAxis {
            stepped: Val,
            steps: u32,
            along: Val,
            run: u32,
        }
        let CoopAxis {
            stepped,
            steps,
            along,
            run,
        } = if on_end {
            CoopAxis {
                stepped: line,
                steps: 1,
                along: upper,
                run: per,
            }
        } else {
            CoopAxis {
                stepped: upper,
                steps: per,
                along: line,
                run: 1,
            }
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
        let at = self.add_dyn_addr(blk, offset, stepped, 1);
        let at = self.add_dyn_addr(blk, at, along, 1);
        if on_end {
            let words = Coop::PER_LANE as u32 * coop.bits / 32;
            let runs = (0..words).step_by(4).map(|k| {
                let n = (words - k).min(4) as usize;
                MemRun {
                    addr: self.add_const_addr(at.clone(), 4 * k),
                    count: n,
                    part: Part::Dwords,
                }
            });
            return Ok((mem, runs.collect()));
        }
        let part = match size {
            1 => Part::Byte,
            2 => Part::Half,
            _ => Part::Dwords,
        };
        let mut runs = Vec::with_capacity(Coop::PER_LANE);
        for k in 0..Coop::PER_LANE as u32 {
            let at = match (known, pitch) {
                (Some(pitch), _) => self.add_const_addr(at.clone(), k.wrapping_mul(pitch)),
                (None, Some(pitch)) => {
                    let over = self.scale_by_const(blk, pitch, k);
                    self.add_dyn_addr(blk, at.clone(), over, 1)
                }
                (None, None) => at.clone(),
            };
            runs.push(MemRun {
                addr: at,
                count: 1,
                part,
            });
        }
        Ok((mem, runs))
    }

    pub(super) fn coop_filled(&self, comps: &[Val]) -> Result<Vec<Val>, CompileError> {
        match *comps {
            [x] => Ok(alloc::vec![x; Coop::PER_LANE]),
            _ => Err(CompileError::new(
                "a cooperative matrix made of more than one scalar",
            )),
        }
    }

    fn packed(&mut self, blk: BlockId, bits: u32, elems: &[Val]) -> Vec<Val> {
        if bits == 32 {
            return elems.to_vec();
        }
        let low = self.emit_const_s(blk, (1 << bits) - 1);
        let per = (32 / bits) as usize;
        let mut words = Vec::with_capacity(elems.len() / per);
        for word in elems.chunks(per) {
            let mut at = word.len();
            let mut w = self.ensure_vgpr(blk, word[at - 1]);
            while at > 1 {
                at -= 1;
                let b = self.bin(blk, ValInfo::V1, BinOp::And, word[at - 1], low);
                let shift = bits as u8;
                w = self
                    .func
                    .emit(blk, ValInfo::V1, Op::VLshlAddU32 { a: w, shift, b });
            }
            words.push(w);
        }
        words
    }

    fn unpacked(&mut self, blk: BlockId, bits: u32, words: &[Val]) -> Vec<Val> {
        if bits == 32 {
            return words.to_vec();
        }
        let low = self.emit_const_s(blk, (1 << bits) - 1);
        let mut elems = Vec::with_capacity(words.len() * (32 / bits) as usize);
        for &w in words {
            for k in 0..32 / bits {
                let by = self.emit_const_s(blk, k * bits);
                let x = self.bin(blk, ValInfo::V1, BinOp::Lshr, w, by);
                elems.push(match k + 1 == 32 / bits {
                    true => x,
                    false => self.bin(blk, ValInfo::V1, BinOp::And, x, low),
                });
            }
        }
        elems
    }
}
