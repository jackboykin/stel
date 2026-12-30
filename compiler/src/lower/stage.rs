use alloc::vec::Vec;
use alloc::{format, vec};

use super::{AddrExpr, Elem, LowerCtx, LoweredCompute, LoweredVal, Mem, Ptr, Slot, analyze, reach};
use crate::ir::{Addr, BinOp, BlockId, CmpOp, Function, Op, Phi, Term, UnOp, Val, ValInfo};
use crate::record::{
    CompileError, ComputeUserData, MAX_COMPUTE_USER_SGPRS, MAX_SETS, PipelineLayoutDesc, PushLoc,
};
use crate::spirv::{Decorations, EntryPoint, Lay, SpvFunc, SpvModule, SpvType};
use crate::spirv_defs as spv;

pub fn lower_compute(
    spv: &SpvModule,
    entry_name: &str,
    layout: &PipelineLayoutDesc,
    rows: u8,
) -> Result<LoweredCompute, CompileError> {
    let (ep, spv_fn) = entry_point(spv, spv::EXEC_MODEL_GLCOMPUTE, "compute", entry_name)?;

    let workgroup = spv.local_size(ep.func_id).unwrap_or([1, 1, 1]);

    let mut sgprs = UserSgprs::default();
    let mut uses_grid_size = false;
    let mut lds_offsets: Vec<Option<u32>> = vec![None; spv.id_count];
    let mut lds_bytes = 0u32;
    let mut zero_lds = false;

    let analysis = analyze(spv, reach(spv, spv_fn)?)?;
    let referenced_ids = &analysis.referenced;

    for gvar in spv.globals.iter().flatten() {
        let gid = gvar.id;
        if !referenced_ids[gid as usize] {
            continue;
        }
        let dec = spv.decoration(gid);
        sgprs.note_global(gvar.storage, dec)?;
        match gvar.storage {
            spv::STORAGE_WORKGROUP => {
                if gvar.init.is_some() {
                    zero_lds = true;
                }
                let pointee = match spv.ty(gvar.ptr_ty) {
                    Some(SpvType::Pointer { pointee, .. }) => *pointee,
                    _ => return Err(CompileError::new("workgroup variable lacks pointer type")),
                };
                let sz = spv.type_size_bytes(pointee)?;
                lds_bytes = lds_bytes.next_multiple_of(4);
                lds_offsets[gid as usize] = Some(lds_bytes);
                lds_bytes = lds_bytes
                    .checked_add(sz)
                    .ok_or_else(|| CompileError::new("LDS size overflow"))?;
            }
            spv::STORAGE_INPUT => {
                if let Some(spv::BUILTIN_NUMWORKGROUPS) = dec.and_then(|d| d.builtin) {
                    uses_grid_size = true;
                }
            }
            _ => {}
        }
    }

    let sets = sgprs.sets();
    let grid_size = uses_grid_size.then(|| sgprs.take(3));
    let push = sgprs.push(
        layout.push_bytes,
        analysis.push_indexed,
        MAX_COMPUTE_USER_SGPRS,
        "",
        "COMPUTE_USER_DATA",
    )?;
    let user_data = ComputeUserData {
        sets,
        push,
        grid_size,
        count: sgprs.next,
    };

    let mut func = Function::new(0, user_data.count as u32, 1);
    func.wave = spv.wave;
    func.workgroup = workgroup;
    func.lds_bytes = lds_bytes;

    let mut ctx = LowerCtx::new(spv, spv_fn, layout, &mut func, analysis, lds_offsets, rows);
    ctx.lower_entry(&user_data, zero_lds)?;
    ctx.settle_phis();
    Ok(LoweredCompute { func, user_data })
}

pub(super) fn entry_point<'a>(
    spv: &'a SpvModule,
    model: u32,
    stage: &str,
    name: &str,
) -> Result<(&'a EntryPoint, &'a SpvFunc), CompileError> {
    let ep = spv
        .entry_points
        .iter()
        .find(|e| e.model == model && e.name == name)
        .ok_or_else(|| CompileError::new(format!("{stage} entry point '{name}' not found")))?;
    let body = spv
        .function(ep.func_id)
        .ok_or_else(|| CompileError::new(format!("{stage} entry point function body missing")))?;
    Ok((ep, body))
}

#[derive(Default)]
pub(super) struct UserSgprs {
    used_sets: [bool; MAX_SETS],
    uses_push: bool,
    pub(super) next: u8,
}

impl UserSgprs {
    pub(super) fn note_global(
        &mut self,
        storage: u32,
        dec: Option<&Decorations>,
    ) -> Result<(), CompileError> {
        match storage {
            spv::STORAGE_STORAGEBUFFER | spv::STORAGE_UNIFORM | spv::STORAGE_UNIFORMCONSTANT => {
                let set = dec.and_then(|d| d.descriptor_set).unwrap_or(0) as usize;
                if set >= MAX_SETS {
                    return Err(CompileError::new(format!(
                        "descriptor set {set} exceeds max {MAX_SETS}"
                    )));
                }
                self.used_sets[set] = true;
            }
            spv::STORAGE_PUSHCONSTANT => self.uses_push = true,
            _ => {}
        }
        Ok(())
    }

    pub(super) fn take(&mut self, n: u8) -> u8 {
        let at = self.next;
        self.next += n;
        at
    }

    /// A 64-bit address: two sgprs, the first even.
    pub(super) fn take_va(&mut self) -> u8 {
        self.next = self.next.next_multiple_of(2);
        self.take(2)
    }

    pub(super) fn sets(&mut self) -> [Option<u8>; MAX_SETS] {
        self.used_sets.map(|used| used.then(|| self.take_va()))
    }

    /// Push constants last: in the sgprs themselves where they fit under the
    /// stage's `limit` and are never `indexed`, else as the address of an
    /// upload. `stage` and `registers` name the stage in the refusal.
    pub(super) fn push(
        &mut self,
        push_bytes: u32,
        indexed: bool,
        limit: u8,
        stage: &str,
        registers: &str,
    ) -> Result<PushLoc, CompileError> {
        let mut loc = PushLoc::None;
        if self.uses_push {
            let dwords = push_bytes.div_ceil(4).max(1);
            if !indexed && dwords <= (limit - self.next) as u32 {
                let dwords = dwords as u8;
                let sgpr = self.take(dwords);
                loc = PushLoc::Inline { sgpr, dwords };
            } else {
                if self.next.next_multiple_of(2) + 2 > limit {
                    return Err(CompileError::new(format!(
                        "{stage}user SGPRs exceed GFX12 {registers} limit ({limit})"
                    )));
                }
                let sgpr = self.take_va();
                loc = PushLoc::Indirect { sgpr };
            }
        }
        if self.next > limit {
            return Err(CompileError::new(format!(
                "{stage}user SGPR count {} exceeds GFX12 limit {limit}",
                self.next
            )));
        }
        Ok(loc)
    }
}

impl LowerCtx<'_> {
    pub(super) fn emit_common_user_sgprs(
        &mut self,
        entry: BlockId,
        sets: &[Option<u8>; MAX_SETS],
        push: PushLoc,
    ) {
        for (i, slot) in sets.iter().enumerate() {
            if let Some(sgpr) = *slot {
                let v = self.func.emit(
                    entry,
                    ValInfo::S2,
                    Op::UserSgpr {
                        idx: sgpr,
                        width: 2,
                    },
                );
                self.set_va_sgprs[i] = Some(v);
            }
        }
        match push {
            PushLoc::None => {}
            PushLoc::Inline { sgpr, dwords } => {
                for i in 0..dwords {
                    let v = self.func.emit(
                        entry,
                        ValInfo::S1,
                        Op::UserSgpr {
                            idx: sgpr + i,
                            width: 1,
                        },
                    );
                    self.push_inline_sgprs.push(v);
                }
            }
            PushLoc::Indirect { sgpr } => {
                let v = self.func.emit(
                    entry,
                    ValInfo::S2,
                    Op::UserSgpr {
                        idx: sgpr,
                        width: 2,
                    },
                );
                self.push_indirect_va = Some(v);
            }
        }
    }

    pub(super) fn register_common_globals(&mut self) -> Result<(), CompileError> {
        for gvar in self.spv.globals.iter().flatten() {
            let gid = gvar.id;
            let pointee = match self.spv.ty(gvar.ptr_ty) {
                Some(SpvType::Pointer { pointee, .. }) => *pointee,
                _ => continue,
            };
            let dec = self.spv.decoration(gid);
            match gvar.storage {
                spv::STORAGE_STORAGEBUFFER
                | spv::STORAGE_UNIFORM
                | spv::STORAGE_UNIFORMCONSTANT => {
                    let set = dec.and_then(|d| d.descriptor_set).unwrap_or(0);
                    let binding = dec.and_then(|d| d.binding).unwrap_or(0);
                    if !self.analysis.referenced[gid as usize] {
                        continue;
                    }
                    let coherent = dec.is_some_and(|d| d.coherent);
                    let storage = gvar.storage;
                    let ubo = storage == spv::STORAGE_UNIFORM && self.spv.uniform_buffer(pointee);
                    let readonly = ubo || dec.is_some_and(|d| d.non_writable);
                    let ptr = match self.spv.ty(pointee) {
                        Some(&(SpvType::Array { elem, .. } | SpvType::RuntimeArray { elem })) => {
                            Some(Ptr::Bindings {
                                storage,
                                set,
                                binding,
                                elem_ty: elem,
                                coherent,
                                readonly,
                            })
                        }
                        _ => {
                            let at = Slot {
                                set,
                                binding,
                                elem: Elem::At(0),
                            };
                            self.bind(storage, at, pointee, coherent, readonly)?
                        }
                    };
                    if let Some(ptr) = ptr {
                        self.set_val(gid, LoweredVal::Ptr(ptr));
                    }
                }
                spv::STORAGE_PUSHCONSTANT => {
                    self.set_val(
                        gid,
                        LoweredVal::Ptr(Ptr::Mem {
                            mem: Mem::PushConst,
                            offset: AddrExpr::Const(0),
                            pointee_ty: pointee,
                            lay: Lay::default(),
                        }),
                    );
                }
                spv::STORAGE_WORKGROUP => {
                    if let Some(off) = self.lds_offsets.get(gid as usize).copied().flatten() {
                        self.set_val(
                            gid,
                            LoweredVal::Ptr(Ptr::Mem {
                                mem: Mem::Workgroup,
                                offset: AddrExpr::Const(off),
                                pointee_ty: pointee,
                                lay: Lay::default(),
                            }),
                        );
                    }
                }
                spv::STORAGE_INPUT => {
                    if let Some(bi) = dec.and_then(|d| d.builtin) {
                        self.set_val(
                            gid,
                            LoweredVal::Ptr(Ptr::Builtin {
                                builtin: bi,
                                comp: None,
                            }),
                        );
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn lower_entry(&mut self, ud: &ComputeUserData, zero_lds: bool) -> Result<(), CompileError> {
        let entry = self.func.new_block();
        self.entry_blk = entry;

        self.emit_common_user_sgprs(entry, &ud.sets, ud.push);
        if let Some(sgpr) = ud.grid_size {
            let v = self.func.emit(
                entry,
                ValInfo::sgpr(3),
                Op::UserSgpr {
                    idx: sgpr,
                    width: 3,
                },
            );
            self.grid_size_sgpr = Some(v);
        }
        self.register_common_globals()?;
        self.declare_vars(entry)?;

        self.sealed.insert(entry);
        let start = if zero_lds {
            self.emit_zero_lds(entry, self.func.lds_bytes)?
        } else {
            entry
        };
        self.lower_body_after(start)?;
        self.finish_layout();
        Ok(())
    }

    fn emit_zero_lds(&mut self, entry: BlockId, total_bytes: u32) -> Result<BlockId, CompileError> {
        let dwords = total_bytes.div_ceil(4);
        if dwords == 0 {
            return Ok(entry);
        }
        let wg = self.func.workgroup;
        let wg_size = wg[0] * wg[1] * wg[2];
        let lid = self
            .load_builtin(entry, spv::BUILTIN_LOCALINVOCATIONINDEX, None)?
            .as_scalar()?;
        let lid_v = self.ensure_vgpr(entry, lid);
        let saved_exec = self.func.emit(entry, self.func.mask(), Op::ExecRead);

        let hdr = self.func.new_block();
        let body = self.func.new_block();
        let done = self.func.new_block();

        self.leave(entry, Term::Branch(hdr));

        let cur = self.func.new_val(ValInfo::V1);
        let lim = self.emit_const_s(hdr, dwords);
        let cond = self
            .func
            .emit(hdr, self.func.vcc(), Op::Cmp(CmpOp::LtU32, cur, lim));
        let _ = self.func.emit(hdr, self.func.mask(), Op::ExecSaveAnd(cond));
        let past = Term::CondBranchExecZ {
            if_zero: done,
            if_nonzero: body,
        };
        self.leave(hdr, past);

        let two = self.emit_const_s(body, 2);
        let addr = self
            .func
            .emit(body, ValInfo::V1, Op::Bin(BinOp::Shl, cur, two));
        let zero = self.emit_const_s(body, 0);
        let zero_v = self.ensure_vgpr(body, zero);
        let to = Addr::Shared { addr }.dwords(0, 1);
        self.func.store(body, to, zero_v);
        let step = self.emit_const_s(body, wg_size);
        let next = self
            .func
            .emit(body, ValInfo::V1, Op::Bin(BinOp::Add, cur, step));
        self.leave(body, Term::Branch(hdr));
        self.func.blocks[hdr.0].phis.push(Phi {
            dst: cur,
            incoming: alloc::vec![(entry, lid_v), (body, next)],
        });

        self.func.emit_void(done, Op::ExecSet(saved_exec));
        self.func.emit_void(done, Op::Barrier { meet: true });
        self.sealed.insert(hdr);
        self.sealed.insert(body);
        self.sealed.insert(done);
        Ok(done)
    }

    fn get_local_id_packed(&mut self) -> Val {
        if let Some(v) = self.local_id_packed {
            return v;
        }
        let v = self
            .func
            .emit(self.entry_blk, ValInfo::V1, Op::LocalIdPacked);
        self.local_id_packed = Some(v);
        v
    }

    fn get_workgroup_id(&mut self, axis: usize) -> Val {
        if let Some(v) = self.workgroup_id_vals[axis] {
            return v;
        }
        self.func.uses_tgid[axis] = true;
        let v = self
            .func
            .emit(self.entry_blk, ValInfo::S1, Op::WorkgroupId(axis as u8));
        self.workgroup_id_vals[axis] = Some(v);
        v
    }

    pub(super) fn load_builtin(
        &mut self,
        blk: BlockId,
        bi: u32,
        comp: Option<usize>,
    ) -> Result<LoweredVal, CompileError> {
        let grid = matches!(
            bi,
            spv::BUILTIN_WORKGROUPID
                | spv::BUILTIN_LOCALINVOCATIONID
                | spv::BUILTIN_GLOBALINVOCATIONID
                | spv::BUILTIN_WORKGROUPSIZE
                | spv::BUILTIN_NUMWORKGROUPS
        );
        if let Some(axis) = comp.filter(|&c| grid && c >= 3) {
            return Err(CompileError::new(format!(
                "component {axis} of a builtin of three axes"
            )));
        }
        match bi {
            spv::BUILTIN_WORKGROUPID => {
                if let Some(c) = comp {
                    Ok(LoweredVal::Scalar(self.get_workgroup_id(c)))
                } else {
                    Ok(LoweredVal::Vec(vec![
                        self.get_workgroup_id(0),
                        self.get_workgroup_id(1),
                        self.get_workgroup_id(2),
                    ]))
                }
            }
            spv::BUILTIN_LOCALINVOCATIONID => {
                let packed = self.get_local_id_packed();
                let mut extract_axis = |axis: usize| -> Result<Val, CompileError> {
                    self.func.uses_tidig[axis] = true;
                    Ok(match axis {
                        0 => {
                            let mask = self.emit_const_s(blk, 0x3ff);
                            self.func
                                .emit(blk, ValInfo::V1, Op::Bin(BinOp::And, mask, packed))
                        }
                        1 => self.func.emit(
                            blk,
                            ValInfo::V1,
                            Op::BfeU32 {
                                src: packed,
                                offset: 10,
                                width: 10,
                            },
                        ),
                        _ => self.func.emit(
                            blk,
                            ValInfo::V1,
                            Op::BfeU32 {
                                src: packed,
                                offset: 20,
                                width: 10,
                            },
                        ),
                    })
                };
                if let Some(c) = comp {
                    Ok(LoweredVal::Scalar(extract_axis(c)?))
                } else {
                    Ok(LoweredVal::Vec(vec![
                        extract_axis(0)?,
                        extract_axis(1)?,
                        extract_axis(2)?,
                    ]))
                }
            }
            spv::BUILTIN_GLOBALINVOCATIONID => {
                let axes: Vec<usize> = match comp {
                    Some(c) => vec![c],
                    None => vec![0, 1, 2],
                };
                let mut out = Vec::with_capacity(axes.len());
                for axis in axes {
                    let wg = self.get_workgroup_id(axis);
                    let lid = self
                        .load_builtin(blk, spv::BUILTIN_LOCALINVOCATIONID, Some(axis))?
                        .as_scalar()?;
                    let ls = self.func.workgroup[axis];
                    let g = if ls == 1 {
                        self.func
                            .emit(blk, ValInfo::V1, Op::Bin(BinOp::Add, wg, lid))
                    } else if ls.is_power_of_two() {
                        let sh = ls.trailing_zeros() as u8;
                        let wg_v = self.ensure_vgpr(blk, wg);
                        self.func.emit(
                            blk,
                            ValInfo::V1,
                            Op::VLshlAddU32 {
                                a: wg_v,
                                shift: sh,
                                b: lid,
                            },
                        )
                    } else {
                        let lsc = self.emit_const_s(blk, ls);
                        let base = self
                            .func
                            .emit(blk, ValInfo::S1, Op::Bin(BinOp::Mul, wg, lsc));
                        self.func
                            .emit(blk, ValInfo::V1, Op::Bin(BinOp::Add, base, lid))
                    };
                    out.push(g);
                }
                if comp.is_some() {
                    Ok(LoweredVal::Scalar(out[0]))
                } else {
                    Ok(LoweredVal::Vec(out))
                }
            }
            spv::BUILTIN_LOCALINVOCATIONINDEX => {
                let lx = self
                    .load_builtin(blk, spv::BUILTIN_LOCALINVOCATIONID, Some(0))?
                    .as_scalar()?;
                let [wx, wy, wz] = self.func.workgroup;
                let mut acc = lx;
                if wy > 1 {
                    let ly = self
                        .load_builtin(blk, spv::BUILTIN_LOCALINVOCATIONID, Some(1))?
                        .as_scalar()?;
                    let cwx = self.emit_const_s(blk, wx);
                    let term = self
                        .func
                        .emit(blk, ValInfo::V1, Op::Bin(BinOp::Mul, ly, cwx));
                    acc = self
                        .func
                        .emit(blk, ValInfo::V1, Op::Bin(BinOp::Add, acc, term));
                }
                if wz > 1 {
                    let lz = self
                        .load_builtin(blk, spv::BUILTIN_LOCALINVOCATIONID, Some(2))?
                        .as_scalar()?;
                    let c = self.emit_const_s(blk, wx * wy);
                    let term = self.func.emit(blk, ValInfo::V1, Op::Bin(BinOp::Mul, lz, c));
                    acc = self
                        .func
                        .emit(blk, ValInfo::V1, Op::Bin(BinOp::Add, acc, term));
                }
                Ok(LoweredVal::Scalar(acc))
            }
            spv::BUILTIN_WORKGROUPSIZE => {
                let wg = self.func.workgroup;
                if let Some(c) = comp {
                    Ok(LoweredVal::Scalar(self.emit_const_s(blk, wg[c])))
                } else {
                    Ok(LoweredVal::Vec(vec![
                        self.emit_const_s(blk, wg[0]),
                        self.emit_const_s(blk, wg[1]),
                        self.emit_const_s(blk, wg[2]),
                    ]))
                }
            }
            spv::BUILTIN_NUMWORKGROUPS => {
                let g = self
                    .grid_size_sgpr
                    .ok_or_else(|| CompileError::new("NumWorkgroups SGPR not allocated"))?;
                if let Some(c) = comp {
                    Ok(LoweredVal::Scalar(self.func.emit(
                        blk,
                        ValInfo::S1,
                        Op::Extract(g, c as u8),
                    )))
                } else {
                    Ok(LoweredVal::Vec(vec![
                        self.func.emit(blk, ValInfo::S1, Op::Extract(g, 0)),
                        self.func.emit(blk, ValInfo::S1, Op::Extract(g, 1)),
                        self.func.emit(blk, ValInfo::S1, Op::Extract(g, 2)),
                    ]))
                }
            }
            spv::BUILTIN_POINTCOORD => {
                let st = self.ps_point_coord.ok_or_else(|| {
                    CompileError::new("PointCoord is read in the pixel stage alone")
                })?;
                Ok(match comp {
                    Some(c) => LoweredVal::Scalar(st[c]),
                    None => LoweredVal::Vec(st.to_vec()),
                })
            }
            spv::BUILTIN_PRIMITIVEID => {
                let v = self.primitive_id.ok_or_else(|| {
                    CompileError::new("PrimitiveId is read in a stage that is given none")
                })?;
                Ok(LoweredVal::Scalar(v))
            }
            spv::BUILTIN_INVOCATIONID => {
                let geo = self.geo.as_ref();
                let v = geo.map(|g| g.invocation).ok_or_else(|| {
                    CompileError::new("InvocationId is read in the geometry stage alone")
                })?;
                Ok(LoweredVal::Scalar(v))
            }
            spv::BUILTIN_LAYER => {
                let src = self
                    .ps_ancillary
                    .ok_or_else(|| CompileError::new("Layer is read in the pixel stage alone"))?;
                let layer = Op::BfeU32 {
                    src,
                    offset: 16,
                    width: 14,
                };
                Ok(LoweredVal::Scalar(self.func.emit(blk, ValInfo::V1, layer)))
            }
            spv::BUILTIN_VERTEXINDEX => {
                let v = self
                    .vs_vertex_index
                    .ok_or_else(|| CompileError::new("VertexIndex used outside vertex shader"))?;
                Ok(LoweredVal::Scalar(v))
            }
            spv::BUILTIN_INSTANCEINDEX => {
                let v = self
                    .vs_instance_index
                    .ok_or_else(|| CompileError::new("InstanceIndex used outside vertex shader"))?;
                Ok(LoweredVal::Scalar(v))
            }
            spv::BUILTIN_BASEVERTEX | spv::BUILTIN_BASEINSTANCE | spv::BUILTIN_DRAWINDEX => {
                let v = (self.vs_draw.get(&bi))
                    .ok_or_else(|| CompileError::new("a draw's parameter outside vertex shader"))?;
                Ok(LoweredVal::Scalar(*v))
            }
            spv::BUILTIN_VIEWINDEX => {
                let v = self
                    .view_index
                    .ok_or_else(|| CompileError::new("ViewIndex with no user sgpr for it"))?;
                Ok(LoweredVal::Scalar(v))
            }
            spv::BUILTIN_FRAGCOORD => {
                let fc = self
                    .ps_frag_coord
                    .ok_or_else(|| CompileError::new("FragCoord used outside fragment shader"))?;
                if let Some(c) = comp {
                    let v = *fc.get(c).ok_or_else(|| {
                        CompileError::new(format!("FragCoord component {c} out of range"))
                    })?;
                    Ok(LoweredVal::Scalar(v))
                } else {
                    Ok(LoweredVal::Vec(fc.to_vec()))
                }
            }
            spv::BUILTIN_FRONTFACING => {
                let ff = self
                    .ps_front_face
                    .ok_or_else(|| CompileError::new("FrontFacing used outside fragment shader"))?;
                let zero = self.emit_const_s(blk, 0);
                let mask = self
                    .func
                    .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::NeU32, ff, zero));
                Ok(LoweredVal::Scalar(mask))
            }
            spv::BUILTIN_HELPERINVOCATION => Ok(LoweredVal::Scalar(self.is_helper(blk))),
            spv::BUILTIN_SAMPLEID => {
                let ancillary = self
                    .ps_ancillary
                    .ok_or_else(|| CompileError::new("SampleId used outside fragment shader"))?;
                Ok(LoweredVal::Scalar(self.func.emit(
                    blk,
                    ValInfo::V1,
                    Op::BfeU32 {
                        src: ancillary,
                        offset: 8,
                        width: 4,
                    },
                )))
            }
            // The coverage is the whole pixel's; an invocation covers the
            // samples of its iteration, from its own on
            // (`ac_nir_lower_sample_mask_in`).
            spv::BUILTIN_SAMPLEMASK => {
                let outside = || CompileError::new("SampleMask read outside a fragment shader");
                let coverage = self.ps_coverage.ok_or_else(outside)?;
                let ancillary = self.ps_ancillary.ok_or_else(outside)?;
                let iter = self.ps_iter_mask.ok_or_else(outside)?;
                let sample = self.func.emit(
                    blk,
                    ValInfo::V1,
                    Op::BfeU32 {
                        src: ancillary,
                        offset: 8,
                        width: 4,
                    },
                );
                let own = self.bin(blk, ValInfo::V1, BinOp::Shl, iter, sample);
                Ok(LoweredVal::Scalar(self.bin(
                    blk,
                    ValInfo::V1,
                    BinOp::And,
                    coverage,
                    own,
                )))
            }
            spv::BUILTIN_SAMPLEPOSITION => {
                let fc = self.ps_frag_coord.ok_or_else(|| {
                    CompileError::new("SamplePosition used outside fragment shader")
                })?;
                let mut at = |x: Val| {
                    let whole = self.un(blk, ValInfo::V1, UnOp::Floor, x);
                    self.bin(blk, ValInfo::V1, BinOp::SubF, x, whole)
                };
                let pos = [at(fc[0]), at(fc[1])];
                match comp {
                    Some(c) => pos.get(c).map(|&v| LoweredVal::Scalar(v)).ok_or_else(|| {
                        CompileError::new(format!("SamplePosition component {c} out of range"))
                    }),
                    None => Ok(LoweredVal::Vec(pos.to_vec())),
                }
            }
            spv::BUILTIN_DEVICEINDEX => Ok(LoweredVal::Scalar(self.emit_const_s(blk, 0))),
            spv::BUILTIN_SUBGROUPSIZE => Ok(LoweredVal::Scalar(
                self.emit_const_s(blk, self.func.wave.lanes()),
            )),
            spv::BUILTIN_SUBGROUPLOCALINVOCATIONID => Ok(LoweredVal::Scalar(self.func.emit(
                blk,
                ValInfo::V1,
                Op::LaneId,
            ))),
            spv::BUILTIN_SUBGROUPEQMASK
            | spv::BUILTIN_SUBGROUPGEMASK
            | spv::BUILTIN_SUBGROUPGTMASK
            | spv::BUILTIN_SUBGROUPLEMASK
            | spv::BUILTIN_SUBGROUPLTMASK => {
                let mut mask = self.lane_mask(blk, bi)?;
                mask.resize(4, self.emit_const_s(blk, 0));
                match comp {
                    Some(c) => mask.get(c).map(|&w| LoweredVal::Scalar(w)).ok_or_else(|| {
                        CompileError::new(format!("lane mask component {c} out of range"))
                    }),
                    None => Ok(LoweredVal::Vec(mask)),
                }
            }
            spv::BUILTIN_NUMSUBGROUPS => {
                let total = self.compute_workgroup_size("NumSubgroups")?;
                Ok(LoweredVal::Scalar(
                    self.emit_const_s(blk, total.div_ceil(self.func.wave.lanes())),
                ))
            }
            spv::BUILTIN_SUBGROUPID => {
                let total = self.compute_workgroup_size("SubgroupId")?;
                let lanes = self.func.wave.lanes();
                if total <= lanes {
                    return Ok(LoweredVal::Scalar(self.emit_const_s(blk, 0)));
                }
                let lid = self
                    .load_builtin(blk, spv::BUILTIN_LOCALINVOCATIONINDEX, None)?
                    .as_scalar()?;
                let lid = self.func.emit(blk, ValInfo::S1, Op::ReadFirstLane(lid));
                let shift = self.emit_const_s(blk, lanes.trailing_zeros());
                Ok(LoweredVal::Scalar(self.func.emit(
                    blk,
                    ValInfo::S1,
                    Op::Bin(BinOp::Lshr, lid, shift),
                )))
            }
            other => Err(CompileError::new(format!(
                "unsupported shader builtin {other}"
            ))),
        }
    }

    fn compute_workgroup_size(&self, name: &str) -> Result<u32, CompileError> {
        let [wx, wy, wz] = self.func.workgroup;
        if wx == 0 || wy == 0 || wz == 0 {
            return Err(CompileError::new(format!(
                "{name} used outside compute shader"
            )));
        }
        wx.checked_mul(wy)
            .and_then(|n| n.checked_mul(wz))
            .ok_or_else(|| CompileError::new("workgroup size overflow"))
    }
}

/// One location's share of a stage input or output: `comps` scalars of
/// variable `gid`, from scalar `first` of the `of` it holds.
#[derive(Clone, Copy)]
pub(super) struct Located {
    pub location: u8,
    pub gid: u32,
    pub first: usize,
    pub comps: usize,
    pub of: usize,
    /// Whether the variable is a scalar or a vector, and so this is all of it.
    pub whole: bool,
    /// The component of the location its first scalar is (`Component`).
    pub component: usize,
    pub flat: bool,
    pub no_perspective: bool,
    pub centroid: bool,
    pub sample: bool,
}

/// The locations variable `gid` of type `ty` takes, in the order of its
/// scalars (the interface's location assignment): a scalar or a vector
/// takes one, or two for more than two doubles, a matrix those of each
/// column, an array its elements' in order, and a structure its members',
/// each from the location it is decorated with, or else from the one after
/// the member before it. None for a variable that names no location, as a
/// block of built-ins.
pub(super) fn located(
    spv: &SpvModule,
    stage: &str,
    gid: u32,
    ty: u32,
) -> Result<Vec<Located>, CompileError> {
    struct Walk<'a> {
        spv: &'a SpvModule,
        stage: &'a str,
        next: Option<u32>,
        out: Vec<Located>,
    }
    impl Walk<'_> {
        fn walk(&mut self, ty: u32, mut share: Located) -> Result<(), CompileError> {
            let spv = self.spv;
            let many = |ctx: &mut Self, elem: u32, count: u32| {
                (0..count).try_for_each(|_| ctx.walk(elem, share))
            };
            match spv.ty(ty) {
                Some(SpvType::Struct { fields }) => {
                    for (i, &field) in fields.iter().enumerate() {
                        let mut share = share;
                        if let Some(d) = spv.member_decorations.get(&(ty, i as u32)) {
                            self.next = d.location.or(self.next);
                            share.component = d.component.map_or(share.component, |c| c as usize);
                            share.flat |= d.flat;
                            share.no_perspective |= d.no_perspective;
                            share.centroid |= d.centroid;
                            share.sample |= d.sample;
                        }
                        self.walk(field, share)?;
                    }
                    Ok(())
                }
                Some(&SpvType::Array { elem, len_const }) => {
                    let len = spv.const_u32(len_const);
                    let len =
                        len.ok_or_else(|| CompileError::new("array length is not a constant"))?;
                    many(self, elem, len)
                }
                Some(&SpvType::Matrix { column, count }) => many(self, column, count),
                _ => {
                    let stage = self.stage;
                    let comps = spv.components(ty)?;
                    share.comps = comps.min(4);
                    share.whole &= comps <= 4;
                    share.first = self.out.last().map_or(0, |l| l.first + l.comps);
                    let at = self.next.ok_or_else(|| {
                        CompileError::new(format!(
                            "{stage} variable {} has a member with no location",
                            share.gid
                        ))
                    })?;
                    if at + u32::from(comps > 4) >= 32 {
                        return Err(CompileError::new(format!(
                            "{stage} location {at} exceeds max 32"
                        )));
                    }
                    if share.component + share.comps > 4 {
                        return Err(CompileError::new(format!(
                            "{stage} location {at} given {} components at component {}",
                            share.comps, share.component
                        )));
                    }
                    share.location = at as u8;
                    self.next = Some(at + 1);
                    self.out.push(share);
                    if comps > 4 {
                        share.first += 4;
                        share.comps = comps - 4;
                        share.location += 1;
                        self.next = Some(at + 2);
                        self.out.push(share);
                    }
                    Ok(())
                }
            }
        }
    }
    let dec = spv.decoration(gid);
    let members = match spv.ty(ty) {
        Some(SpvType::Struct { fields }) => 0..fields.len() as u32,
        _ => 0..0,
    };
    let member = |i| spv.member_decorations.get(&(ty, i));
    let next = dec.and_then(|d| d.location);
    if next.is_none()
        && !members
            .into_iter()
            .any(|i| member(i).is_some_and(|d| d.location.is_some()))
    {
        return Ok(Vec::new());
    }
    let mut walk = Walk {
        spv,
        stage,
        next,
        out: Vec::new(),
    };
    walk.walk(
        ty,
        Located {
            location: 0,
            gid,
            first: 0,
            comps: 0,
            of: spv.components(ty)?,
            whole: !matches!(
                spv.ty(ty),
                Some(SpvType::Struct { .. } | SpvType::Array { .. } | SpvType::Matrix { .. })
            ),
            component: dec.and_then(|d| d.component).unwrap_or(0) as usize,
            flat: dec.is_some_and(|d| d.flat),
            no_perspective: dec.is_some_and(|d| d.no_perspective),
            centroid: dec.is_some_and(|d| d.centroid),
            sample: dec.is_some_and(|d| d.sample),
        },
    )?;
    Ok(walk.out)
}

impl LowerCtx<'_> {
    /// The local variable a stage variable lives in when it takes several
    /// locations, or is written: made at its first share, `of` scalars
    /// starting as `init`.
    pub(super) fn stage_var(
        &mut self,
        blk: BlockId,
        share: &Located,
        init: Option<u32>,
    ) -> Result<usize, CompileError> {
        if let Some(LoweredVal::Ptr(Ptr::LocalVar { slot, .. })) = self.val(share.gid) {
            return Ok(*slot);
        }
        let slot = self.alloc_local_var(blk, ValInfo::V1, share.of, init);
        let pointee = match self
            .spv
            .global(share.gid)
            .and_then(|g| self.spv.ty(g.ptr_ty))
        {
            Some(SpvType::Pointer { pointee, .. }) => *pointee,
            _ => 0,
        };
        self.set_val(
            share.gid,
            LoweredVal::Ptr(Ptr::LocalVar {
                slot,
                base: 0,
                pointee_ty: pointee,
            }),
        );
        self.initialize(blk, share.gid, slot)?;
        Ok(slot)
    }
}

#[cfg(test)]
mod located_tests {
    use super::*;
    use crate::spec::Spec;
    use crate::tests::compile_glsl_stage;
    use crate::{PsSource, compile_pixel, compile_vertex};

    const VERT: &str = "#version 450
struct S { mat2 m; vec3 v[2]; float f; };
layout(location = 0) in mat4 model;
layout(location = 4) in vec2 at[2];
layout(location = 6) in vec3 one;
layout(location = 3) out S s;
layout(location = 1) flat out ivec2 id;
layout(location = 9) out Block { vec2 a; float b; layout(location = 12) vec4 c; } block;
layout(location = 14) flat out dvec3 wide;
void main() {
    wide = dvec3(at[0], 1);
    gl_Position = model * vec4(at[0] + at[1], one.xy);
    s.m = mat2(model);
    s.v[gl_VertexIndex & 1] = one;
    s.f = model[3][2];
    id = ivec2(gl_VertexIndex);
    block.a = at[1];
    block.b = one.z;
    block.c = model[2];
}";

    /// Each located variable's shares, as location, first scalar and count.
    fn shares(spv: &[u32], storage: u32) -> Vec<Vec<[usize; 3]>> {
        let module = SpvModule::parse(spv, &Spec::default(), crate::WaveSize::W32).unwrap();
        let mut vars = Vec::new();
        for g in module
            .globals
            .iter()
            .flatten()
            .filter(|g| g.storage == storage)
        {
            let Some(&SpvType::Pointer { pointee, .. }) = module.ty(g.ptr_ty) else {
                continue;
            };
            let all = located(&module, "test", g.id, pointee).unwrap();
            if !all.is_empty() {
                vars.push(
                    all.iter()
                        .map(|l| [l.location as usize, l.first, l.comps])
                        .collect(),
                );
            }
        }
        vars.sort();
        vars
    }

    #[test]
    fn a_variable_is_laid_over_the_locations_its_type_takes() {
        let spv = compile_glsl_stage("vert", VERT);
        assert_eq!(
            shares(&spv, spv::STORAGE_INPUT),
            [
                vec![[0, 0, 4], [1, 4, 4], [2, 8, 4], [3, 12, 4]],
                vec![[4, 0, 2], [5, 2, 2]],
                vec![[6, 0, 3]],
            ]
        );
        assert_eq!(
            shares(&spv, spv::STORAGE_OUTPUT),
            [
                vec![[1, 0, 2]],
                vec![[3, 0, 2], [4, 2, 2], [5, 4, 3], [6, 7, 3], [7, 10, 1]],
                vec![[9, 0, 2], [10, 2, 1], [12, 3, 4]],
                vec![[14, 0, 4], [15, 4, 2]],
            ]
        );
    }

    #[test]
    fn a_vertex_shader_takes_and_gives_every_location_of_a_composite() {
        let layout = PipelineLayoutDesc::default();
        let spv = compile_glsl_stage("vert", VERT);
        let vs = compile_vertex(&spv, "main", &Spec::default(), &layout).unwrap();
        assert_eq!(vs.inputs, 0x7f);
        assert_eq!(vs.outputs, [1, 3, 4, 5, 6, 7, 9, 10, 12, 14, 15]);
    }

    #[test]
    fn a_pixel_shader_reads_composites_by_location_and_writes_an_array_of_targets() {
        let frag = "#version 450
struct S { mat2 m; vec3 v[2]; float f; };
layout(location = 3) in S s;
layout(location = 1) flat in ivec2 id;
layout(location = 9) in Block { vec2 a; float b; layout(location = 12) flat vec4 c; } block;
layout(location = 1) out vec4 color[2];
void main() {
    color[0] = vec4(s.m[1], s.v[id.x & 1].xy) + block.c;
    color[1] = vec4(block.a, block.b, s.f);
}";
        let layout = PipelineLayoutDesc::default();
        let spv = compile_glsl_stage("frag", frag);
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        let at: Vec<PsSource> = ps.inputs.iter().map(|i| i.from).collect();
        assert_eq!(at, [1, 3, 4, 5, 6, 7, 9, 10, 12].map(PsSource::Location));
        let flat = ps
            .inputs
            .iter()
            .filter(|i| i.mode == crate::InterpMode::Flat);
        assert_eq!(
            flat.map(|i| i.from).collect::<Vec<_>>(),
            [1, 12].map(PsSource::Location)
        );
        assert_eq!(ps.outputs_written, 0b110);
    }

    #[test]
    fn a_primitives_id_goes_after_what_the_vertices_give() {
        let layout = PipelineLayoutDesc::default();
        let asked = Spec {
            primitive_id: true,
            ..Spec::default()
        };
        let comp_cnt = crate::gfx12::rsrc_defs::SPI_SHADER_PGM_RSRC1_GS_GS_VGPR_COMP_CNT.1;
        let vert = |outs: &str, sets: &str| {
            let src =
                format!("#version 450\n{outs}\nvoid main() {{ {sets} gl_Position = vec4(0); }}");
            compile_glsl_stage("vert", &src)
        };
        let outs = "layout(location = 0) out vec2 a; layout(location = 4) out float b;";
        let two = vert(outs, "a = vec2(1); b = 2;");
        let vs = compile_vertex(&two, "main", &asked, &layout).unwrap();
        assert_eq!((vs.outputs.len(), vs.prim_param), (2, Some(2)));
        assert_ne!(vs.rsrc[0] & comp_cnt, 0);
        // The card takes a vertex to give one parameter at least.
        let vs = compile_vertex(&vert("", ""), "main", &asked, &layout).unwrap();
        assert_eq!((vs.outputs.len(), vs.prim_param), (0, Some(1)));
        assert!(vs.user_data.attr_ring.is_some());
        let vs = compile_vertex(&two, "main", &Spec::default(), &layout).unwrap();
        assert_eq!((vs.prim_param, vs.rsrc[0] & comp_cnt), (None, 0));

        let frag = "#version 450
layout(location = 3) in vec2 a;
layout(location = 0) out vec4 color;
void main() { color = vec4(a + gl_PointCoord, gl_PrimitiveID, 1); }";
        let spv = compile_glsl_stage("frag", frag);
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        let from: Vec<PsSource> = ps.inputs.iter().map(|i| i.from).collect();
        let want = [
            PsSource::Location(3),
            PsSource::PointCoord,
            PsSource::PrimitiveId,
        ];
        assert_eq!((from, ps.primitive_id()), (want.to_vec(), true));
    }

    #[test]
    fn one_vertex_fetch_gives_each_input_its_channels() {
        let words = compile_glsl_stage(
            "vert",
            "#version 450
layout(location = 0, component = 0) in float x;
layout(location = 0, component = 2) in float z;
void main() { gl_Position = vec4(x, z, 0, 1); }",
        );
        let m = SpvModule::parse(&words, &Spec::default(), crate::WaveSize::W32).unwrap();
        let vs = crate::lower::lower_vertex(
            &m,
            "main",
            &PipelineLayoutDesc::default(),
            0,
            &Spec::default(),
        )
        .unwrap();
        let ops = vs.func.blocks.iter().flat_map(|b| &b.insts);
        let mut fetches = ops.clone().filter_map(|i| match i.op {
            Op::BufferLoadFormat { width, .. } => Some((i.dst?, width)),
            _ => None,
        });
        let (fetch, width) = fetches.next().unwrap();
        assert_eq!(width, 3);
        assert!(fetches.next().is_none());
        let channels = ops.filter_map(|i| match i.op {
            Op::Extract(v, c) if v == fetch => Some(c),
            _ => None,
        });
        assert_eq!(channels.collect::<Vec<_>>(), [0, 2]);
    }

    #[test]
    fn variables_that_share_a_location_share_its_slot() {
        let layout = PipelineLayoutDesc::default();
        let vert = "#version 450
layout(location = 2, component = 0) out vec2 a;
layout(location = 2, component = 2) out float b;
layout(location = 2, component = 3) out float c;
layout(location = 5) out vec3 d;
void main() { a = vec2(1); b = 2; c = 3; d = vec3(4); gl_Position = vec4(0); }";
        let frag = "#version 450
layout(location = 2, component = 0) in vec2 a;
layout(location = 2, component = 2) in float b;
layout(location = 2, component = 3) in float c;
layout(location = 5) in vec3 d;
layout(location = 0) out vec4 color;
void main() { color = vec4(a, b, c) + d.xyzz; }";
        let spv = compile_glsl_stage("vert", vert);
        let vs = compile_vertex(&spv, "main", &Spec::default(), &layout).unwrap();
        assert_eq!(vs.outputs, [2, 5]);
        let spv = compile_glsl_stage("frag", frag);
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        let at: Vec<PsSource> = ps.inputs.iter().map(|i| i.from).collect();
        assert_eq!(at, [2, 5].map(PsSource::Location));
    }
}
