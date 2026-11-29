//! Matrix arithmetic. A matrix is its columns one after another, so the
//! scalar of column `c` and row `r` is component `c * rows + r`; every
//! operation here is sums of products of those.

use alloc::vec::Vec;

use super::{LowerCtx, LoweredVal, need_op, need_ty};
use crate::ir::{BinOp, BlockId, Op, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::{SpvInst, SpvType};
use crate::spirv_defs as spv;

const V: ValInfo = ValInfo::V1;

impl LowerCtx<'_> {
    pub(super) fn sum_of_products(
        &mut self,
        blk: BlockId,
        pairs: impl Iterator<Item = (Val, Val)>,
    ) -> Result<Val, CompileError> {
        let mut sum = None;
        for (x, y) in pairs {
            let product = self.bin(blk, V, BinOp::MulF, x, y);
            sum = Some(match sum {
                Some(sum) => self.bin(blk, V, BinOp::AddF, sum, product),
                None => product,
            });
        }
        sum.ok_or_else(|| CompileError::new("a sum of no products"))
    }

    fn matrix_shape(&self, ty: u32) -> Result<(usize, usize), CompileError> {
        match self.spv.ty(ty) {
            Some(&SpvType::Matrix { column, count }) => {
                Ok((count as usize, self.spv.components(column)?))
            }
            _ => Err(CompileError::new("a matrix operation on what is no matrix")),
        }
    }

    pub(super) fn lower_matrix(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<LoweredVal, CompileError> {
        let operand = |this: &mut Self, k: usize| {
            let id = need_op(&inst.operands, k, "a matrix operation")?;
            this.get_val(blk, id)?.as_components()
        };
        let a = operand(self, 0)?;
        let out = match inst.opcode {
            spv::OPTRANSPOSE => {
                let (cols, rows) = self.matrix_shape(need_ty(inst, "OpTranspose")?)?;
                let at = |c: usize, r: usize| a.get(r * cols + c).copied();
                (0..cols * rows)
                    .map(|k| at(k / rows, k % rows))
                    .collect::<Option<Vec<Val>>>()
            }
            spv::OPMATRIXTIMESVECTOR => {
                let v = operand(self, 1)?;
                let rows = a.len().checked_div(v.len()).unwrap_or(0);
                let mut out = Vec::with_capacity(rows);
                for r in 0..rows {
                    let column = a.iter().skip(r).step_by(rows);
                    out.push(self.sum_of_products(blk, column.copied().zip(v.iter().copied()))?);
                }
                Some(out)
            }
            spv::OPVECTORTIMESMATRIX => {
                let m = operand(self, 1)?;
                let mut out = Vec::new();
                for column in m.chunks(a.len().max(1)) {
                    let pairs = a.iter().copied().zip(column.iter().copied());
                    out.push(self.sum_of_products(blk, pairs)?);
                }
                Some(out)
            }
            spv::OPMATRIXTIMESMATRIX => {
                let b = operand(self, 1)?;
                let (cols, rows) = self.matrix_shape(need_ty(inst, "OpMatrixTimesMatrix")?)?;
                let inner = b.len().checked_div(cols).unwrap_or(0);
                let mut out = Vec::with_capacity(cols * rows);
                for column in b.chunks(inner.max(1)) {
                    for r in 0..rows {
                        let row = a.iter().skip(r).step_by(rows.max(1));
                        let pairs = row.copied().zip(column.iter().copied());
                        out.push(self.sum_of_products(blk, pairs)?);
                    }
                }
                Some(out)
            }
            spv::OPOUTERPRODUCT => {
                let v = operand(self, 1)?;
                let mut out = Vec::with_capacity(a.len() * v.len());
                for &c in &v {
                    out.extend(a.iter().map(|&r| self.bin(blk, V, BinOp::MulF, r, c)));
                }
                Some(out)
            }
            _ => None,
        };
        let out = out.ok_or_else(|| CompileError::new("a matrix operation of another shape"))?;
        Ok(LoweredVal::from_components(out))
    }

    fn minor(
        &mut self,
        blk: BlockId,
        (m, n): (&[Val], usize),
        cols: &[usize],
        rows: &[usize],
    ) -> Result<Val, CompileError> {
        let (&c, cols) = cols
            .split_first()
            .ok_or_else(|| CompileError::new("a determinant of nothing"))?;
        if let [r] = *rows {
            return Ok(m[c * n + r]);
        }
        let mut sum = None;
        for (k, &r) in rows.iter().enumerate() {
            let rest: Vec<usize> = rows.iter().copied().filter(|&x| x != r).collect();
            let sub = self.minor(blk, (m, n), cols, &rest)?;
            let term = self.bin(blk, V, BinOp::MulF, m[c * n + r], sub);
            sum = Some(match (sum, k % 2) {
                (None, _) => term,
                (Some(sum), 0) => self.bin(blk, V, BinOp::AddF, sum, term),
                (Some(sum), _) => self.bin(blk, V, BinOp::SubF, sum, term),
            });
        }
        sum.ok_or_else(|| CompileError::new("a determinant of nothing"))
    }

    fn side(m: &[Val]) -> Result<usize, CompileError> {
        (2..=4)
            .find(|n| n * n == m.len())
            .ok_or_else(|| CompileError::new("a determinant or inverse of no square matrix"))
    }

    pub(super) fn determinant(&mut self, blk: BlockId, m: &[Val]) -> Result<Val, CompileError> {
        let n = Self::side(m)?;
        let all: Vec<usize> = (0..n).collect();
        self.minor(blk, (m, n), &all, &all)
    }

    pub(super) fn inverse(&mut self, blk: BlockId, m: &[Val]) -> Result<Vec<Val>, CompileError> {
        let n = Self::side(m)?;
        let det = self.determinant(blk, m)?;
        let over = self.func.emit(blk, V, Op::Un(UnOp::Rcp, det));
        let without = |k: usize| (0..n).filter(|&x| x != k).collect::<Vec<usize>>();
        let mut out = Vec::with_capacity(n * n);
        for c in 0..n {
            for r in 0..n {
                let left = self.minor(blk, (m, n), &without(r), &without(c))?;
                let cofactor = if (r + c).is_multiple_of(2) {
                    left
                } else {
                    self.func.emit(blk, V, Op::Un(UnOp::NegF, left))
                };
                out.push(self.bin(blk, V, BinOp::MulF, cofactor, over));
            }
        }
        Ok(out)
    }
}
