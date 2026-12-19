//! Cooperative matrices: a wave holds a 16x16 matrix (8 elements/lane at W32,
//! 4 at W64), lane `l` owning line `l % 16` from `coop_base`. Each element sits
//! in a dword as any scalar of its type is, so arithmetic, steps, copies and
//! constants take a matrix as they take a vector. They are packed, the
//! lower first, only where `v_wmma` reads them and where memory lays them
//! along a lane's line.

use alloc::vec::Vec;

use super::memory::MemRun;
use super::{LowerCtx, LoweredVal, Mem, Ptr, need_op, need_result, need_ty};
use crate::ir::{BinOp, BlockId, Factors, Op, Part, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::{Coop, FloatEncoding, SpvInst, SpvType};
use crate::spirv_defs as spv;

type Runs = Vec<MemRun>;

impl LowerCtx<'_> {
    pub(super) fn lower_coop(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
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
                #[derive(Clone, Copy, Default)]
                struct Elem {
                    bits: u32,
                    float: bool,
                    bf8: bool,
                }
                let mut kinds = [Elem::default(); 3];
                let mut words = [Val(0); 3];
                for (k, (kind, word)) in kinds.iter_mut().zip(&mut words).enumerate() {
                    let id = need_op(ops, k, "OpCooperativeMatrixMulAddKHR")?;
                    let coop = self.coop_of(self.ty_of(id)?)?;
                    let (float, bf8) = match self.spv.ty(coop.elem) {
                        Some(&SpvType::Float { encoding, .. }) => {
                            (true, encoding == FloatEncoding::E5M2)
                        }
                        _ => (false, false),
                    };
                    let comps = self.get_val(blk, id)?.as_components()?;
                    let packed = self.packed(blk, coop.bits, &comps);
                    *kind = Elem {
                        bits: coop.bits,
                        float,
                        bf8,
                    };
                    *word = self.gathered(blk, &packed);
                }
                let signed = [
                    spv::COOP_OPERANDS_MATRIXASIGNEDCOMPONENTSKHR,
                    spv::COOP_OPERANDS_MATRIXBSIGNEDCOMPONENTSKHR,
                ];
                let of = match kinds {
                    _ if how & spv::COOP_OPERANDS_SATURATINGACCUMULATIONKHR != 0 => None,
                    [
                        Elem {
                            bits: 16,
                            float: true,
                            ..
                        },
                        Elem {
                            bits: 16,
                            float: true,
                            ..
                        },
                        Elem {
                            bits: 32,
                            float: true,
                            ..
                        },
                    ] => Some(Factors::Halves),
                    [
                        Elem {
                            bits: 8,
                            float: false,
                            ..
                        },
                        Elem {
                            bits: 8,
                            float: false,
                            ..
                        },
                        Elem {
                            bits: 32,
                            float: false,
                            ..
                        },
                    ] => Some(Factors::Bytes {
                        signed: signed.map(|bit| how & bit != 0),
                    }),
                    [
                        Elem {
                            bits: 8,
                            float: true,
                            bf8: a_bf8,
                        },
                        Elem {
                            bits: 8,
                            float: true,
                            bf8: b_bf8,
                        },
                        Elem {
                            bits: 32,
                            float: true,
                            ..
                        },
                    ] => Some(Factors::Fp8 {
                        bf8: [a_bf8, b_bf8],
                    }),
                    _ => None,
                };
                let Some(of) = of else {
                    return Err(CompileError::new(
                        "a cooperative matrix product neither of halves or fp8 onto floats nor of bytes onto integers, wrapping",
                    ));
                };
                let [a, b, acc] = words;
                let whole = self.spv.wave.matrix_elems() as u8;
                let sum = (self.func).emit(blk, ValInfo::vgpr(whole), Op::Wmma { a, b, acc, of });
                let comps =
                    (0..whole).map(|k| self.func.emit(blk, ValInfo::V1, Op::Extract(sum, k)));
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
                let mut comps = Vec::with_capacity(self.spv.wave.matrix_elems());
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

    /// Base element along a lane's line: 0, 8 (W32) or 0, 8, 4, 12 (W64) (`radv_get_base_row`).
    fn coop_base(&mut self, blk: BlockId, lane: Val, unit: u32) -> Val {
        let bits = self.spv.wave.lanes().ilog2() - 4;
        let term = |ctx: &mut Self, k: u32| {
            let by = ctx.emit_const_s(blk, 4 + k);
            let mut bit = ctx.bin(blk, ValInfo::V1, BinOp::Lshr, lane, by);
            if k + 1 < bits {
                let one = ctx.emit_const_s(blk, 1);
                bit = ctx.bin(blk, ValInfo::V1, BinOp::And, bit, one);
            }
            ctx.scale_by_const(blk, bit, unit.wrapping_mul(8 >> k))
        };
        let mut base = term(self, 0);
        for k in 1..bits {
            let more = term(self, k);
            base = self.bin(blk, ValInfo::V1, BinOp::Add, base, more);
        }
        base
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
        let low = self.emit_const_s(blk, 15);
        let line = self.bin(blk, ValInfo::V1, BinOp::And, lane, low);
        let per = self.spv.wave.matrix_elems() as u32;
        let placed = |ctx: &mut Self, across: bool, unit: u32| match across == on_end {
            true => ctx.scale_by_const(blk, line, unit),
            false => ctx.coop_base(blk, lane, unit),
        };
        let known = self.known(stride).map(|k| k.wrapping_mul(step));
        let (pitch, stepped) = match known {
            Some(pitch) => (None, placed(self, true, pitch)),
            None => {
                let stride = self.index(blk, stride)?;
                let pitch = self.scale_by_const(blk, stride, step);
                let stepped = placed(self, true, 1);
                let stepped = self.bin(blk, ValInfo::V1, BinOp::Mul, stepped, pitch);
                (Some(pitch), stepped)
            }
        };
        let along = placed(self, false, size);
        let at = self.add_dyn_addr(blk, offset, stepped, 1);
        let at = self.add_dyn_addr(blk, at, along, 1);
        if on_end {
            let words = per * coop.bits / 32;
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
        let mut runs = Vec::with_capacity(per as usize);
        for k in 0..per {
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
            [x] => Ok(alloc::vec![x; self.spv.wave.matrix_elems()]),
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
