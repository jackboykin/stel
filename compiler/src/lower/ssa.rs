use alloc::vec::Vec;

use super::{LocalVarInfo, LowerCtx, LoweredVal, Ptr};
use crate::ir::{Bank, BlockId, Op, Phi, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::SpvType;
use crate::spirv_defs as spv;

impl LowerCtx<'_> {
    pub(super) fn alloc_local_var(
        &mut self,
        blk: BlockId,
        bank: Bank,
        comps: usize,
        init_val: Option<u32>,
    ) -> usize {
        let slot = self.local_vars.len();
        self.local_vars.push(LocalVarInfo { bank });
        for c in 0..comps {
            let v = match init_val {
                Some(bits) => {
                    let s = self.func.emit(blk, ValInfo::S1, Op::Const(bits));
                    if bank == Bank::Vgpr {
                        self.func.emit(blk, ValInfo::V1, Op::Copy(s))
                    } else {
                        s
                    }
                }
                None => self.func.emit(blk, ValInfo { bank, width: 1 }, Op::Undef),
            };
            self.var_defs.insert((blk, slot, c), v);
        }
        slot
    }

    /// Whether some store writes through an access chain that starts at
    /// variable `var`: a part of it, where a store to `var` itself writes
    /// the whole.
    fn written_in_part(&self, var: u32) -> bool {
        let insts = || self.spv_fn.blocks.iter().flat_map(|b| &b.insts);
        let mut within = Vec::from([var]);
        for inst in insts() {
            let chain = matches!(inst.opcode, spv::OPACCESSCHAIN | spv::OPINBOUNDSACCESSCHAIN);
            if let (true, Some(res), Some(base)) = (chain, inst.result, inst.operands.first())
                && within.contains(base)
            {
                within.push(res);
            }
        }
        insts().any(|inst| {
            inst.opcode == spv::OPSTORE
                && inst
                    .operands
                    .first()
                    .is_some_and(|p| *p != var && within.contains(p))
        })
    }

    pub(super) fn register_function_vars(
        &mut self,
        init_blk: BlockId,
        first_lbl: u32,
    ) -> Result<(), CompileError> {
        let first_spv = &self.spv_fn.blocks[self.analysis.blk(first_lbl)?];
        for inst in &first_spv.insts {
            if inst.opcode == spv::OPVARIABLE
                && let (Some(ty), Some(res)) = (inst.ty, inst.result)
            {
                let pointee = match self.spv.ty(ty) {
                    Some(SpvType::Pointer { pointee, .. }) => *pointee,
                    _ => return Err(CompileError::new("OpVariable missing pointer type")),
                };
                // An array is a table of constants unless some store writes
                // one element of it; then it is a variable like any other,
                // every component its own value.
                let table = matches!(self.spv.ty(pointee), Some(SpvType::Array { .. }))
                    && !self.written_in_part(res);
                if table {
                    if let Some(init_id) = inst.operands.get(1).copied()
                        && let Some(elems) = self.extract_const_array(init_id)
                    {
                        self.set_val(
                            res,
                            LoweredVal::Ptr(Ptr::ConstArray {
                                elems,
                                idx: None,
                                comp: None,
                            }),
                        );
                        continue;
                    }
                    self.set_val(
                        res,
                        LoweredVal::Ptr(Ptr::ConstArray {
                            elems: Vec::new(),
                            idx: None,
                            comp: None,
                        }),
                    );
                    continue;
                }
                let comps = self.flat_components(pointee)?;
                let array = matches!(self.spv.ty(pointee), Some(SpvType::Array { .. }));
                let bank = if array || self.analysis.div.is_divergent(res) {
                    Bank::Vgpr
                } else {
                    Bank::Sgpr
                };
                let slot = self.alloc_local_var(init_blk, bank, comps, None);
                self.set_val(
                    res,
                    LoweredVal::Ptr(Ptr::LocalVar {
                        slot,
                        base: 0,
                        pointee_ty: pointee,
                    }),
                );
            }
        }
        Ok(())
    }

    pub(super) fn write_var(&mut self, blk: BlockId, slot: usize, comp: usize, val: Val) {
        let want = self.local_vars[slot].bank;
        let val = self.ensure_bank(blk, val, want);
        self.var_defs.insert((blk, slot, comp), val);
    }

    pub(super) fn read_var(&mut self, blk: BlockId, slot: usize, comp: usize) -> Val {
        if let Some(&v) = self.var_defs.get(&(blk, slot, comp)) {
            return v;
        }
        self.read_var_recursive(blk, slot, comp)
    }

    fn read_var_recursive(&mut self, blk: BlockId, slot: usize, comp: usize) -> Val {
        let bank = self.local_vars[slot].bank;
        let val = if !self.sealed.contains(&blk) {
            let phi_dst = self.func.new_val(ValInfo { bank, width: 1 });
            self.incomplete_phis
                .entry(blk)
                .or_default()
                .push((phi_dst, slot, comp));
            phi_dst
        } else {
            let preds = self.var_preds(blk, bank);
            if preds.len() == 1 {
                self.read_var(preds[0], slot, comp)
            } else if preds.is_empty() {
                self.func.emit(blk, ValInfo { bank, width: 1 }, Op::Undef)
            } else {
                let phi_dst = self.func.new_val(ValInfo { bank, width: 1 });
                self.var_defs.insert((blk, slot, comp), phi_dst);
                let mut incoming = Vec::with_capacity(preds.len());
                for p in preds {
                    let v = self.read_var(p, slot, comp);
                    incoming.push((p, v));
                }
                self.try_trivial_phi(blk, phi_dst, incoming)
            }
        };
        self.var_defs.insert((blk, slot, comp), val);
        val
    }

    /// A vector variable's value follows the lanes (logical edges); any
    /// other follows the branches the wave takes (linear edges).
    fn var_preds(&self, blk: BlockId, bank: Bank) -> Vec<BlockId> {
        let preds = if bank == Bank::Vgpr {
            &self.lpreds
        } else {
            &self.ir_preds
        };
        preds.get(&blk).cloned().unwrap_or_default()
    }

    pub(super) fn seal_block(&mut self, blk: BlockId) {
        if !self.sealed.insert(blk) {
            return;
        }
        if let Some(incomp) = self.incomplete_phis.remove(&blk) {
            for (phi_dst, slot, comp) in incomp {
                let preds = self.var_preds(blk, self.local_vars[slot].bank);
                let mut incoming = Vec::with_capacity(preds.len());
                for &p in &preds {
                    let v = self.read_var(p, slot, comp);
                    incoming.push((p, v));
                }
                self.func.blocks[blk.0].phis.push(Phi {
                    dst: phi_dst,
                    incoming,
                });
            }
        }
    }

    fn try_trivial_phi(&mut self, blk: BlockId, dst: Val, incoming: Vec<(BlockId, Val)>) -> Val {
        let mut same: Option<Val> = None;
        for &(_, v) in &incoming {
            if v == dst || same == Some(v) {
                continue;
            }
            if same.is_some() {
                self.func.blocks[blk.0].phis.push(Phi { dst, incoming });
                return dst;
            }
            same = Some(v);
        }
        let v = match same {
            Some(v) => v,
            None => {
                let info = self.func.info(dst);
                self.func.emit(blk, info, Op::Undef)
            }
        };
        // A recursive read around a loop may have handed out `dst` to another
        // block's `var_defs` or phi incoming list even when `dst` does not
        // appear in its own `incoming`; rewrite every reference to `v`.
        for d in self.var_defs.values_mut().filter(|d| **d == dst) {
            *d = v;
        }
        for b in &mut self.func.blocks {
            for p in &mut b.phis {
                for (_, x) in p.incoming.iter_mut().filter(|(_, x)| *x == dst) {
                    *x = v;
                }
            }
        }
        v
    }
}
