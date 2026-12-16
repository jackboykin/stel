use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::{IncompletePhi, LocalVarInfo, LowerCtx, LoweredVal, Ptr, Rows, VarDefKey, insts};
use crate::ir::{Bank, BlockId, Op, Phi, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::{SpvFunc, SpvType};
use crate::spirv_defs as spv;

impl LowerCtx<'_> {
    pub(super) fn alloc_local_var(
        &mut self,
        blk: BlockId,
        info: ValInfo,
        comps: usize,
        init_val: Option<u32>,
    ) -> usize {
        let slot = self.local_vars.len();
        self.local_vars.push(LocalVarInfo {
            info,
            rows: None,
            scratch: None,
        });
        for c in 0..comps {
            let v = match init_val {
                Some(bits) => {
                    let s = self.emit_const_wide(blk, info.width, bits);
                    if info.bank == Bank::Vgpr {
                        self.func.emit(blk, info, Op::Copy(s))
                    } else {
                        s
                    }
                }
                None => self.func.emit(blk, info, Op::Undef),
            };
            self.var_defs.insert(
                VarDefKey {
                    block: blk,
                    slot,
                    comp: c,
                },
                v,
            );
        }
        slot
    }

    fn within(&self, var: u32) -> Vec<u32> {
        let mut within = Vec::from([var]);
        for inst in insts(&self.analysis.funcs) {
            let chain = matches!(inst.opcode, spv::OPACCESSCHAIN | spv::OPINBOUNDSACCESSCHAIN);
            if chain
                && let Some(res) = inst.result
                && let Some(base) = inst.operands.first()
                && within.contains(base)
            {
                within.push(res);
            }
        }
        within
    }

    fn table(&self, var: u32, pointee: u32, init: Option<u32>) -> Option<Vec<Vec<u32>>> {
        if !matches!(self.spv.ty(pointee), Some(SpvType::Array { .. })) {
            return None;
        }
        let within = self.within(var);
        let mut written = init;
        for inst in insts(&self.analysis.funcs) {
            let to = inst.operands.first().filter(|p| within.contains(p));
            match (inst.opcode, to) {
                // Each store of the whole variable must give it one value:
                // glslang stores a table's initializer again where it starts.
                (spv::OPSTORE, Some(&to))
                    if to == var && written.is_none_or(|w| inst.operands.get(1) == Some(&w)) =>
                {
                    written = inst.operands.get(1).copied();
                }
                (spv::OPSTORE | spv::OPCOPYMEMORY, Some(_)) => return None,
                (spv::OPFUNCTIONCALL, _) if inst.operands.iter().any(|p| within.contains(p)) => {
                    return None;
                }
                _ => {}
            }
        }
        self.extract_const_array(written?)
    }

    fn declare_var(
        &mut self,
        init_blk: BlockId,
        var: u32,
        ptr_ty: u32,
        init: Option<u32>,
    ) -> Result<(), CompileError> {
        let Some(&SpvType::Pointer { pointee, .. }) = self.spv.ty(ptr_ty) else {
            return Err(CompileError::new("OpVariable missing pointer type"));
        };
        if let Some(elems) = self.table(var, pointee, init) {
            let table = Ptr::ConstArray {
                elems,
                idx: None,
                first: 0,
                ty: pointee,
            };
            self.set_val(var, LoweredVal::Ptr(table));
            return Ok(());
        }
        let comps = self.spv.components(pointee)?;
        let array = matches!(self.spv.ty(pointee), Some(SpvType::Array { .. }));
        let agreed = self.bank_of(var) == Bank::Sgpr;
        let rows = match self.rows {
            Some(first) if array && agreed && comps > 0 => self.hold_rows(first, pointee),
            _ => None,
        };
        let scratch = if rows.is_none()
            && (!agreed || self.rows.is_some())
            && array
            && comps > 0
            && (comps > 256 || (comps > 16 && self.has_dynamic_index(var)))
        {
            let bytes = u32::try_from(comps)
                .ok()
                .and_then(|n| n.checked_mul(4))
                .ok_or_else(|| CompileError::new("local array size overflow"))?;
            Some(self.func.alloc_scratch(bytes)? as u32)
        } else {
            None
        };
        let info = ValInfo {
            bank: if array && rows.is_none() {
                Bank::Vgpr
            } else {
                self.bank_of(var)
            },
            width: 1,
        };
        let slot = match (init, rows, scratch) {
            (None, None, None) => self.alloc_local_var(init_blk, info, comps, None),
            _ => {
                let made = init.map(|init| self.get_val(init_blk, init)?.as_components());
                let slot = self.local_vars.len();
                self.local_vars.push(LocalVarInfo {
                    info,
                    rows,
                    scratch,
                });
                for (c, v) in made.transpose()?.into_iter().flatten().enumerate() {
                    self.write_var(init_blk, slot, c, v);
                }
                slot
            }
        };
        let whole = Ptr::LocalVar {
            slot,
            base: 0,
            pointee_ty: pointee,
        };
        self.set_val(var, LoweredVal::Ptr(whole));
        Ok(())
    }

    fn has_dynamic_index(&self, var: u32) -> bool {
        let within = self.within(var);
        for inst in insts(&self.analysis.funcs) {
            if matches!(inst.opcode, spv::OPACCESSCHAIN | spv::OPINBOUNDSACCESSCHAIN)
                && inst.operands.first().is_some_and(|p| within.contains(p))
                && inst.operands[1..]
                    .iter()
                    .any(|&idx| self.spv.const_u32(idx).is_none())
            {
                return true;
            }
        }
        false
    }

    /// Rows from `first` up for `ty`, or `None` if it does not fit.
    fn hold_rows(&mut self, first: u8, ty: u32) -> Option<Rows> {
        let mut elem = ty;
        while let Some(&SpvType::Array { elem: of, .. }) = self.spv.ty(elem) {
            elem = of;
        }
        let parts = self.spv.components(elem).ok()?;
        let elems = self.spv.components(ty).ok()? / parts;
        let groups = elems.div_ceil(self.func.wave.lanes() as usize);
        let held = u8::try_from(usize::from(first) + parts * groups).ok()?;
        if held > self.most_rows {
            return None;
        }
        self.rows = Some(held);
        self.func.rows = self.func.rows.max(held);
        Some(Rows {
            first,
            parts,
            groups,
        })
    }

    pub(super) fn register_function_vars(
        &mut self,
        init_blk: BlockId,
        f: &SpvFunc,
    ) -> Result<(), CompileError> {
        for inst in f.blocks.first().map_or(&[][..], |b| &b.insts) {
            if inst.opcode == spv::OPVARIABLE
                && let (Some(ty), Some(res)) = (inst.ty, inst.result)
            {
                self.declare_var(init_blk, res, ty, inst.operands.get(1).copied())?;
            }
        }
        Ok(())
    }

    /// An output starts as its initializer, where its module gives it one.
    pub(super) fn initialize(
        &mut self,
        entry: BlockId,
        gid: u32,
        slot: usize,
    ) -> Result<(), CompileError> {
        let Some(init) = self.spv.global(gid).and_then(|g| g.init) else {
            return Ok(());
        };
        let vals = self.get_val(entry, init)?.as_components()?;
        for (comp, val) in vals.into_iter().enumerate() {
            self.write_var(entry, slot, comp, val);
        }
        Ok(())
    }

    pub(super) fn declare_vars(&mut self, init_blk: BlockId) -> Result<(), CompileError> {
        for g in self.spv.globals.iter().flatten() {
            if g.storage == spv::STORAGE_PRIVATE && self.analysis.referenced[g.id as usize] {
                self.declare_var(init_blk, g.id, g.ptr_ty, g.init)?;
            }
        }
        self.register_function_vars(init_blk, self.spv_fn)
    }

    fn row_of(&mut self, blk: BlockId, rows: Rows, comp: usize) -> (u8, Val) {
        let (elem, lanes) = (comp / rows.parts, self.func.wave.lanes() as usize);
        let lane = self.emit_const_s(blk, (elem % lanes) as u32);
        (rows.row(comp % rows.parts, elem / lanes), lane)
    }

    pub(super) fn write_var(&mut self, blk: BlockId, slot: usize, comp: usize, val: Val) {
        let LocalVarInfo {
            info,
            rows,
            scratch,
        } = self.local_vars[slot];
        let data = self.ensure_bank(blk, val, info.bank);
        if let Some(base) = scratch {
            let offset = (base + 4 * comp as u32) as i32;
            self.func.emit_void(
                blk,
                Op::ScratchStore {
                    voff: None,
                    data,
                    offset,
                    width: 1,
                    part: crate::ir::Part::Dwords,
                },
            );
        } else if let Some(rows) = rows {
            let (row, lane) = self.row_of(blk, rows, comp);
            self.func.emit_void(blk, Op::RowStore { row, lane, data });
        } else {
            self.var_defs.insert(
                VarDefKey {
                    block: blk,
                    slot,
                    comp,
                },
                data,
            );
        }
    }

    pub(super) fn read_var(&mut self, blk: BlockId, slot: usize, comp: usize) -> Val {
        if let Some(base) = self.local_vars[slot].scratch {
            let offset = (base + 4 * comp as u32) as i32;
            return self.func.emit(
                blk,
                ValInfo::V1,
                Op::ScratchLoad {
                    voff: None,
                    offset,
                    width: 1,
                    part: crate::ir::Part::Dwords,
                },
            );
        }
        if let Some(rows) = self.local_vars[slot].rows {
            let (row, lane) = self.row_of(blk, rows, comp);
            return self.func.emit(blk, ValInfo::S1, Op::RowLoad { row, lane });
        }
        if let Some(&v) = self.var_defs.get(&VarDefKey {
            block: blk,
            slot,
            comp,
        }) {
            return current(&self.replaced, v);
        }
        self.read_var_recursive(blk, slot, comp)
    }

    fn read_var_recursive(&mut self, blk: BlockId, slot: usize, comp: usize) -> Val {
        let info = self.local_vars[slot].info;
        let key = VarDefKey {
            block: blk,
            slot,
            comp,
        };
        let val = if !self.sealed.contains(&blk) {
            let phi_dst = self.func.new_val(info);
            self.incomplete_phis
                .entry(blk)
                .or_default()
                .push(IncompletePhi {
                    dst: phi_dst,
                    slot,
                    comp,
                });
            phi_dst
        } else {
            let preds = self.var_preds(blk, info.bank);
            if preds.len() == 1 {
                self.read_var(preds[0], slot, comp)
            } else if preds.is_empty() {
                self.func.emit(blk, info, Op::Undef)
            } else {
                let phi_dst = self.func.new_val(info);
                self.var_defs.insert(key, phi_dst);
                let mut incoming = Vec::with_capacity(preds.len());
                for p in preds {
                    let v = self.read_var(p, slot, comp);
                    incoming.push((p, v));
                }
                self.try_trivial_phi(blk, phi_dst, incoming)
            }
        };
        self.var_defs.insert(key, val);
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
            for IncompletePhi {
                dst: phi_dst,
                slot,
                comp,
            } in incomp
            {
                let preds = self.var_preds(blk, self.local_vars[slot].info.bank);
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
        // A read around a loop may have handed `dst` to another block's
        // `var_defs` or to a phi. No instruction holds it: none is lowered
        // while a read is under way. So `var_defs` gives way as it is read,
        // and the phis once, in `settle_phis`.
        self.replaced.insert(dst, v);
        v
    }

    pub(super) fn settle_phis(&mut self) {
        for b in &mut self.func.blocks {
            for (_, x) in b.phis.iter_mut().flat_map(|p| &mut p.incoming) {
                *x = current(&self.replaced, *x);
            }
        }
        super::laneless::define(self.func);
    }
}

fn current(replaced: &BTreeMap<Val, Val>, mut v: Val) -> Val {
    while let Some(&to) = replaced.get(&v) {
        v = to;
    }
    v
}
