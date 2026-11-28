use alloc::format;
use alloc::vec::Vec;

use super::{AddrExpr, LowerCtx, LoweredVal, Ptr, need_op, need_result};
use crate::ir::{Bank, BinOp, BlockId, CmpOp, Op, Val, ValInfo};
use crate::record::{BindingKind, CompileError, DESCRIPTOR_SLOT_BYTES, PushLoc};
use crate::spirv::{SpvInst, SpvType};
use crate::spirv_defs as spv;

impl LowerCtx<'_> {
    pub(super) fn get_or_load_buffer_rsrc(
        &mut self,
        set: u32,
        binding: u32,
    ) -> Result<Val, CompileError> {
        if let Some(&v) = self.buf_rsrc_cache.get(&(set, binding)) {
            return Ok(v);
        }
        let base_va = self
            .set_va_sgprs
            .get(set as usize)
            .copied()
            .flatten()
            .ok_or_else(|| CompileError::new(format!("descriptor set {set} not allocated")))?;
        let byte_off = self.layout.binding_offset(set, binding).ok_or_else(|| {
            CompileError::new(format!(
                "descriptor set {set} binding {binding} missing from pipeline layout"
            ))
        })?;
        let rsrc = self.func.emit(
            self.entry_blk,
            ValInfo::S4,
            Op::SLoad {
                base: base_va,
                offset: byte_off as i32,
                width: 4,
                coherent: false,
            },
        );
        self.buf_rsrc_cache.insert((set, binding), rsrc);
        Ok(rsrc)
    }

    /// `OpArrayLength`: a buffer's runtime array holds what its descriptor
    /// binds past the array's offset, in strides.
    pub(super) fn lower_array_length(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<(), CompileError> {
        let res = need_result(inst, "OpArrayLength")?;
        let member = need_op(&inst.operands, 1, "OpArrayLength")?;
        let (rsrc, block_ty) =
            match self.get_val(blk, need_op(&inst.operands, 0, "OpArrayLength")?)? {
                LoweredVal::Ptr(Ptr::Buffer {
                    rsrc,
                    offset: AddrExpr::Const(0),
                    pointee_ty,
                    ..
                }) => (rsrc, pointee_ty),
                _ => {
                    return Err(CompileError::new(
                        "OpArrayLength of what is not a whole buffer",
                    ));
                }
            };
        let arr_ty = match self.spv.ty(block_ty) {
            Some(SpvType::Struct { fields }) => fields.get(member as usize).copied(),
            _ => None,
        };
        let elem = match arr_ty.and_then(|t| self.spv.ty(t)) {
            Some(&SpvType::RuntimeArray { elem }) => elem,
            _ => {
                return Err(CompileError::new(
                    "OpArrayLength of a member that is no runtime array",
                ));
            }
        };
        let arr_ty = arr_ty.unwrap_or(0);
        let start = self.spv.member_offset(block_ty, member)?;
        let stride = self.spv.array_stride(arr_ty, elem)?;
        // A raw buffer descriptor's third dword is the bytes it binds.
        let bytes = self.func.emit(blk, ValInfo::S1, Op::Extract(rsrc, 2));
        let start = self.emit_const_s(blk, start);
        let past = self
            .func
            .emit(blk, ValInfo::S1, Op::Bin(BinOp::Sub, bytes, start));
        let stride = self.emit_const_s(blk, stride);
        let len = self.lower_bin_elem(blk, spv::OPUDIV, past, stride)?;
        self.set_val(res, LoweredVal::Scalar(len));
        Ok(())
    }

    pub(super) fn bind_image_or_sampler(
        &mut self,
        set: u32,
        binding: u32,
        ty: u32,
        coherent: bool,
    ) -> Result<Option<Ptr>, CompileError> {
        let (image_ty, sampled) = match self.spv.ty(ty) {
            Some(SpvType::Image { .. }) => (ty, false),
            Some(SpvType::SampledImage { image }) => (*image, true),
            Some(SpvType::Sampler) => {
                let samp = self.load_sampler(set, binding, 0)?;
                return Ok(Some(Ptr::Sampler(samp)));
            }
            _ => return Ok(None),
        };
        let Some(&SpvType::Image { dim, arrayed, .. }) = self.spv.ty(image_ty) else {
            return Err(CompileError::new("a sampled image of no image type"));
        };
        let hw_dim = match (dim, arrayed) {
            (spv::DIM_1D, false) => 0,
            (spv::DIM_2D, false) => 1,
            (spv::DIM_3D, false) => 2,
            (spv::DIM_1D, true) => 4,
            (spv::DIM_2D, true) => 5,
            _ => {
                return Err(CompileError::new(format!(
                    "unsupported image dim {dim} arrayed={arrayed}"
                )));
            }
        };
        let rsrc = self.get_or_load_image_rsrc(set, binding)?;
        // A combined image and sampler holds the image's descriptor, then
        // the sampler's in the next slot (`BindingKind::CombinedImageSampler`).
        let sampler = match sampled {
            true => {
                let kind = self
                    .layout
                    .sets
                    .get(set as usize)
                    .and_then(|s| s.bindings.iter().find(|b| b.binding == binding))
                    .map(|b| b.kind);
                if kind != Some(BindingKind::CombinedImageSampler) {
                    return Err(CompileError::new(format!(
                        "set {set} binding {binding} is a sampled image but not a combined image and sampler"
                    )));
                }
                Some(self.load_sampler(set, binding, DESCRIPTOR_SLOT_BYTES)?)
            }
            false => None,
        };
        Ok(Some(Ptr::Image {
            rsrc,
            sampler,
            dim: hw_dim,
            coherent,
        }))
    }

    fn load_sampler(&mut self, set: u32, binding: u32, skip: u32) -> Result<Val, CompileError> {
        let base_va = self
            .set_va_sgprs
            .get(set as usize)
            .copied()
            .flatten()
            .ok_or_else(|| CompileError::new(format!("descriptor set {set} not allocated")))?;
        let byte_off = self.layout.binding_offset(set, binding).ok_or_else(|| {
            CompileError::new(format!(
                "descriptor set {set} binding {binding} missing from pipeline layout"
            ))
        })?;
        Ok(self.func.emit(
            self.entry_blk,
            ValInfo::S4,
            Op::SLoad {
                base: base_va,
                offset: (byte_off + skip) as i32,
                width: 4,
                coherent: false,
            },
        ))
    }

    pub(super) fn get_or_load_image_rsrc(
        &mut self,
        set: u32,
        binding: u32,
    ) -> Result<Val, CompileError> {
        if let Some(&v) = self.img_rsrc_cache.get(&(set, binding)) {
            return Ok(v);
        }
        let base_va = self
            .set_va_sgprs
            .get(set as usize)
            .copied()
            .flatten()
            .ok_or_else(|| CompileError::new(format!("descriptor set {set} not allocated")))?;
        let byte_off = self.layout.binding_offset(set, binding).ok_or_else(|| {
            CompileError::new(format!(
                "descriptor set {set} binding {binding} missing from pipeline layout"
            ))
        })?;
        let rsrc = self.func.emit(
            self.entry_blk,
            ValInfo::sgpr(8),
            Op::SLoad {
                base: base_va,
                offset: byte_off as i32,
                width: 8,
                coherent: false,
            },
        );
        self.img_rsrc_cache.insert((set, binding), rsrc);
        Ok(rsrc)
    }

    /// One constant step into a local variable's components: a vector's
    /// component, an array's element or a structure's member.
    fn local_step(
        &self,
        base: usize,
        pointee_ty: u32,
        idx: usize,
    ) -> Result<(usize, u32), CompileError> {
        match self.spv.ty(pointee_ty) {
            Some(&SpvType::Vector { elem, .. }) => Ok((base + idx, elem)),
            Some(&SpvType::Array { elem, .. }) => {
                Ok((base + idx * self.flat_components(elem)?, elem))
            }
            Some(SpvType::Struct { fields }) => {
                let field = *fields
                    .get(idx)
                    .ok_or_else(|| CompileError::new("struct member index out of range"))?;
                let before = fields[..idx]
                    .iter()
                    .map(|&f| self.flat_components(f))
                    .sum::<Result<usize, _>>()?;
                Ok((base + before, field))
            }
            _ => Err(CompileError::new(
                "unsupported access chain on local variable",
            )),
        }
    }

    /// Whether a running index names element `k`, lane by lane.
    fn is_element(&mut self, blk: BlockId, idx: Val, k: usize) -> Val {
        let at = self.emit_const_s(blk, k as u32);
        self.func
            .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::EqU32, idx, at))
    }

    pub(super) fn lower_access_chain(
        &mut self,
        blk: BlockId,
        ptr: Ptr,
        indices: &[u32],
    ) -> Result<Ptr, CompileError> {
        match ptr {
            Ptr::Builtin { builtin, comp } => {
                if indices.len() == 1 && comp.is_none() {
                    let c = self
                        .spv
                        .const_u32(indices[0])
                        .ok_or_else(|| CompileError::new("dynamic builtin index unsupported"))?;
                    Ok(Ptr::Builtin {
                        builtin,
                        comp: Some(c as usize),
                    })
                } else {
                    Err(CompileError::new("unsupported builtin access chain"))
                }
            }
            Ptr::LocalVar {
                slot,
                mut base,
                mut pointee_ty,
            } => {
                for (n, &idx_id) in indices.iter().enumerate() {
                    if let Some(idx) = self.spv.const_u32(idx_id) {
                        (base, pointee_ty) = self.local_step(base, pointee_ty, idx as usize)?;
                        continue;
                    }
                    // An index known only as the shader runs picks among
                    // an array's elements; what follows it steps within one.
                    let Some(&SpvType::Array { elem, len_const }) = self.spv.ty(pointee_ty) else {
                        return Err(CompileError::new(
                            "an index into a local variable that is no array is not a constant",
                        ));
                    };
                    let count = self
                        .spv
                        .const_u32(len_const)
                        .ok_or_else(|| CompileError::new("array length is not a constant"))?;
                    let element = Ptr::LocalElem {
                        slot,
                        base,
                        stride: self.flat_components(elem)?,
                        count: count as usize,
                        idx: self.get_val(blk, idx_id)?.as_scalar()?,
                        pointee_ty: elem,
                    };
                    return self.lower_access_chain(blk, element, &indices[n + 1..]);
                }
                Ok(Ptr::LocalVar {
                    slot,
                    base,
                    pointee_ty,
                })
            }
            Ptr::LocalElem {
                slot,
                mut base,
                stride,
                count,
                idx,
                mut pointee_ty,
            } => {
                for &idx_id in indices {
                    let step = self.spv.const_u32(idx_id).ok_or_else(|| {
                        CompileError::new("a second index into a local variable is not a constant")
                    })?;
                    (base, pointee_ty) = self.local_step(base, pointee_ty, step as usize)?;
                }
                Ok(Ptr::LocalElem {
                    slot,
                    base,
                    stride,
                    count,
                    idx,
                    pointee_ty,
                })
            }
            Ptr::Buffer {
                rsrc,
                mut offset,
                coherent,
                mut pointee_ty,
            } => {
                for &idx_id in indices {
                    (offset, pointee_ty) = self.step_offset(blk, offset, pointee_ty, idx_id)?;
                }
                Ok(Ptr::Buffer {
                    rsrc,
                    offset,
                    coherent,
                    pointee_ty,
                })
            }
            Ptr::PushConst {
                mut offset,
                mut pointee_ty,
            } => {
                for &idx_id in indices {
                    (offset, pointee_ty) = self.step_offset(blk, offset, pointee_ty, idx_id)?;
                }
                Ok(Ptr::PushConst { offset, pointee_ty })
            }
            Ptr::Workgroup {
                mut offset,
                mut pointee_ty,
            } => {
                for &idx_id in indices {
                    (offset, pointee_ty) = self.step_offset(blk, offset, pointee_ty, idx_id)?;
                }
                Ok(Ptr::Workgroup { offset, pointee_ty })
            }
            Ptr::StageInput { vals, mut comp } => {
                for &idx_id in indices {
                    let c = self.spv.const_u32(idx_id).ok_or_else(|| {
                        CompileError::new("dynamic index into stage input unsupported")
                    })?;
                    comp = Some(c as usize);
                }
                Ok(Ptr::StageInput { vals, comp })
            }
            Ptr::OutputStruct { struct_ty } => {
                let member_idx_id = need_op(indices, 0, "OutputStruct OpAccessChain")?;
                let member_idx = self.spv.const_u32(member_idx_id).ok_or_else(|| {
                    CompileError::new("dynamic output struct member index unsupported")
                })?;
                let field_ty = match self.spv.ty(struct_ty) {
                    Some(SpvType::Struct { fields }) => {
                        *fields.get(member_idx as usize).ok_or_else(|| {
                            CompileError::new("output struct member index out of range")
                        })?
                    }
                    _ => return Err(CompileError::new("OutputStruct missing struct type")),
                };
                let bi = self
                    .spv
                    .member_decorations
                    .get(&(struct_ty, member_idx))
                    .and_then(|d| d.builtin);
                let slot = match bi {
                    Some(spv::BUILTIN_POSITION) => self.vs_pos_slot.ok_or_else(|| {
                        CompileError::new("BuiltIn::Position output outside vertex shader")
                    })?,
                    Some(spv::BUILTIN_POINTSIZE) => self.vs_psize_slot.ok_or_else(|| {
                        CompileError::new("BuiltIn::PointSize output outside vertex shader")
                    })?,
                    other => {
                        return Err(CompileError::new(format!(
                            "unsupported gl_PerVertex member builtin {other:?}"
                        )));
                    }
                };
                if indices.len() > 1 {
                    let c = self.spv.const_u32(indices[1]).ok_or_else(|| {
                        CompileError::new("dynamic component index on gl_Position unsupported")
                    })?;
                    let elem = match self.spv.ty(field_ty) {
                        Some(&SpvType::Vector { elem, .. }) => elem,
                        _ => field_ty,
                    };
                    return Ok(Ptr::LocalVar {
                        slot,
                        base: c as usize,
                        pointee_ty: elem,
                    });
                }
                Ok(Ptr::LocalVar {
                    slot,
                    base: 0,
                    pointee_ty: field_ty,
                })
            }
            Ptr::ConstArray {
                elems,
                mut idx,
                mut comp,
            } => {
                let mut pos = 0;
                if idx.is_none() && pos < indices.len() {
                    let v = self.get_val(blk, indices[pos])?.as_scalar()?;
                    idx = Some(v);
                    pos += 1;
                }
                if pos < indices.len() {
                    let c = self.spv.const_u32(indices[pos]).ok_or_else(|| {
                        CompileError::new("dynamic component index on constant array unsupported")
                    })?;
                    comp = Some(c as usize);
                }
                Ok(Ptr::ConstArray { elems, idx, comp })
            }
            Ptr::Image { .. } | Ptr::Sampler(_) => Err(CompileError::new(
                "cannot OpAccessChain an image or sampler handle",
            )),
        }
    }

    fn step_offset(
        &mut self,
        blk: BlockId,
        cur: AddrExpr,
        ty_id: u32,
        idx_id: u32,
    ) -> Result<(AddrExpr, u32), CompileError> {
        match self.spv.ty(ty_id).cloned() {
            Some(SpvType::Struct { fields }) => {
                let idx = self
                    .spv
                    .const_u32(idx_id)
                    .ok_or_else(|| CompileError::new("struct member index must be constant"))?;
                let off = self.spv.member_offset(ty_id, idx)?;
                let next_ty = *fields
                    .get(idx as usize)
                    .ok_or_else(|| CompileError::new("struct field index out of range"))?;
                Ok((self.add_const_addr(cur, off), next_ty))
            }
            Some(SpvType::Array { elem, .. } | SpvType::RuntimeArray { elem }) => {
                let stride = self.spv.array_stride(ty_id, elem)?;
                let next = if let Some(c) = self.spv.const_u32(idx_id) {
                    self.add_const_addr(cur, c.wrapping_mul(stride))
                } else {
                    let idx_v = self.get_val(blk, idx_id)?.as_scalar()?;
                    let scaled = self.scale_by_const(blk, idx_v, stride);
                    self.add_dyn_addr(blk, cur, scaled)
                };
                Ok((next, elem))
            }
            Some(SpvType::Vector { elem, .. }) => {
                let stride = self.spv.type_size_bytes(elem)?;
                let next = if let Some(c) = self.spv.const_u32(idx_id) {
                    self.add_const_addr(cur, c.wrapping_mul(stride))
                } else {
                    let idx_v = self.get_val(blk, idx_id)?.as_scalar()?;
                    let scaled = self.scale_by_const(blk, idx_v, stride);
                    self.add_dyn_addr(blk, cur, scaled)
                };
                Ok((next, elem))
            }
            other => Err(CompileError::new(format!(
                "cannot index into type {ty_id}: {other:?}"
            ))),
        }
    }

    fn add_const_addr(&self, cur: AddrExpr, add: u32) -> AddrExpr {
        match cur {
            AddrExpr::Const(c) => AddrExpr::Const(c.wrapping_add(add)),
            AddrExpr::Dyn(v, c) => AddrExpr::Dyn(v, c.wrapping_add(add)),
        }
    }

    fn add_dyn_addr(&mut self, blk: BlockId, cur: AddrExpr, add: Val) -> AddrExpr {
        match cur {
            AddrExpr::Const(c) => AddrExpr::Dyn(add, c),
            AddrExpr::Dyn(v, c) => {
                let info = if self.is_divergent_bin(v, add) {
                    ValInfo::V1
                } else {
                    ValInfo::S1
                };
                let sum = self.bin(blk, info, BinOp::Add, v, add);
                AddrExpr::Dyn(sum, c)
            }
        }
    }

    fn scale_by_const(&mut self, blk: BlockId, idx: Val, stride: u32) -> Val {
        if stride == 1 {
            return idx;
        }
        let info = if self.func.info(idx).bank == Bank::Vgpr {
            ValInfo::V1
        } else {
            ValInfo::S1
        };
        if stride.is_power_of_two() {
            let sh = self.emit_const_s(blk, stride.trailing_zeros());
            self.bin(blk, info, BinOp::Shl, idx, sh)
        } else {
            let cs = self.emit_const_s(blk, stride);
            self.bin(blk, info, BinOp::Mul, idx, cs)
        }
    }

    pub(super) fn lower_load(
        &mut self,
        blk: BlockId,
        ptr: Ptr,
        res_ty: u32,
    ) -> Result<LoweredVal, CompileError> {
        if let Ptr::Image { .. } | Ptr::Sampler(_) = ptr {
            return Ok(LoweredVal::Ptr(ptr));
        }
        let width = self.scalar_component_count(res_ty)?;
        match ptr {
            Ptr::Image { .. } | Ptr::Sampler(_) => Ok(LoweredVal::Ptr(ptr)),
            Ptr::Builtin { builtin, comp } => self.load_builtin(blk, builtin, comp),
            Ptr::StageInput { vals, comp } => {
                if let Some(c) = comp {
                    let v = *vals.get(c).ok_or_else(|| {
                        CompileError::new(format!("stage input component {c} out of range"))
                    })?;
                    Ok(LoweredVal::Scalar(v))
                } else if width == 1 {
                    let v = *vals
                        .first()
                        .ok_or_else(|| CompileError::new("empty stage input"))?;
                    Ok(LoweredVal::Scalar(v))
                } else {
                    Ok(LoweredVal::Vec(vals))
                }
            }
            Ptr::ConstArray { elems, idx, comp } => {
                if elems.is_empty() {
                    return Err(CompileError::new("load from uninitialized constant array"));
                }
                let idx_val =
                    idx.ok_or_else(|| CompileError::new("constant array load missing index"))?;
                let elem_comps = elems[0].len();
                let mut result_comps = Vec::with_capacity(elem_comps);
                let comp_range = match comp {
                    Some(c) => c..c + 1,
                    None => 0..elem_comps,
                };
                for c in comp_range {
                    let mut cur = self.emit_const_s(blk, elems[0].get(c).copied().unwrap_or(0));
                    let mut cur_v = self.ensure_vgpr(blk, cur);
                    for (ei, elem) in elems.iter().enumerate().skip(1) {
                        let ci = self.emit_const_s(blk, ei as u32);
                        let eq =
                            self.func
                                .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::EqU32, idx_val, ci));
                        let ev = self.emit_const_s(blk, elem.get(c).copied().unwrap_or(0));
                        cur = self.func.emit(
                            blk,
                            ValInfo::V1,
                            Op::Select {
                                cond: eq,
                                if_false: cur_v,
                                if_true: ev,
                            },
                        );
                        cur_v = cur;
                    }
                    result_comps.push(cur_v);
                }
                Ok(if result_comps.len() == 1 {
                    LoweredVal::Scalar(result_comps[0])
                } else {
                    LoweredVal::Vec(result_comps)
                })
            }
            Ptr::OutputStruct { .. } => Err(CompileError::new(
                "cannot load whole gl_PerVertex output struct directly",
            )),
            Ptr::LocalVar { slot, base, .. } => {
                let vs = (base..base + width)
                    .map(|c| self.read_var(blk, slot, c))
                    .collect();
                Ok(LoweredVal::from_components(vs))
            }
            // Every element's value, and the one the index names chosen
            // among them; an index past the end reads the first.
            Ptr::LocalElem {
                slot,
                base,
                stride,
                count,
                idx,
                ..
            } => {
                let mut vs = Vec::with_capacity(width);
                for c in base..base + width {
                    let first = self.read_var(blk, slot, c);
                    let mut chosen = self.ensure_vgpr(blk, first);
                    for k in 1..count {
                        let here = self.is_element(blk, idx, k);
                        let other = self.read_var(blk, slot, c + k * stride);
                        let other = self.ensure_vgpr(blk, other);
                        chosen = self.func.emit(
                            blk,
                            ValInfo::V1,
                            Op::Select {
                                cond: here,
                                if_true: other,
                                if_false: chosen,
                            },
                        );
                    }
                    vs.push(chosen);
                }
                Ok(LoweredVal::from_components(vs))
            }
            Ptr::PushConst { offset, .. } => {
                let const_off = match offset {
                    AddrExpr::Const(c) => c,
                    AddrExpr::Dyn(_, _) => {
                        return Err(CompileError::new(
                            "dynamic push-constant indexing unsupported",
                        ));
                    }
                };
                let base_dw = (const_off / 4) as usize;
                let mut out = Vec::with_capacity(width);
                match self.push_loc {
                    PushLoc::Inline { .. } => {
                        for i in 0..width {
                            let v = *self.push_inline_sgprs.get(base_dw + i).ok_or_else(|| {
                                CompileError::new(
                                    "push constant offset out of pipeline layout range",
                                )
                            })?;
                            out.push(v);
                        }
                    }
                    PushLoc::Indirect { .. } => {
                        let base_va = self.push_indirect_va.ok_or_else(|| {
                            CompileError::new(
                                "internal: indirect push constant load without base VA user SGPR",
                            )
                        })?;
                        let loaded = self.func.emit(
                            blk,
                            ValInfo::sgpr(width as u8),
                            Op::SLoad {
                                base: base_va,
                                offset: const_off as i32,
                                width: width as u8,
                                coherent: false,
                            },
                        );
                        if width == 1 {
                            out.push(loaded);
                        } else {
                            for i in 0..width {
                                out.push(self.func.emit(
                                    blk,
                                    ValInfo::S1,
                                    Op::Extract(loaded, i as u8),
                                ));
                            }
                        }
                    }
                    PushLoc::None => {
                        return Err(CompileError::new("push constant read without PushLoc"));
                    }
                }
                Ok(if width == 1 {
                    LoweredVal::Scalar(out[0])
                } else {
                    LoweredVal::Vec(out)
                })
            }
            Ptr::Buffer {
                rsrc,
                offset,
                coherent,
                ..
            } => {
                let (voff, imm_off) = self.split_buffer_addr(blk, offset);
                let loaded = self.func.emit(
                    blk,
                    ValInfo::vgpr(width as u8),
                    Op::BufferLoad {
                        rsrc,
                        voff,
                        offset: imm_off,
                        width: width as u8,
                        coherent,
                    },
                );
                if width == 1 {
                    Ok(LoweredVal::Scalar(loaded))
                } else {
                    let mut vs = Vec::with_capacity(width);
                    for i in 0..width {
                        vs.push(
                            self.func
                                .emit(blk, ValInfo::V1, Op::Extract(loaded, i as u8)),
                        );
                    }
                    Ok(LoweredVal::Vec(vs))
                }
            }
            Ptr::Workgroup { offset, .. } => {
                let (vaddr, imm_off) = self.split_ds_addr(blk, offset);
                let loaded = self.func.emit(
                    blk,
                    ValInfo::vgpr(width as u8),
                    Op::DsLoad {
                        vaddr,
                        offset: imm_off,
                        width: width as u8,
                    },
                );
                if width == 1 {
                    Ok(LoweredVal::Scalar(loaded))
                } else {
                    let mut vs = Vec::with_capacity(width);
                    for i in 0..width {
                        vs.push(
                            self.func
                                .emit(blk, ValInfo::V1, Op::Extract(loaded, i as u8)),
                        );
                    }
                    Ok(LoweredVal::Vec(vs))
                }
            }
        }
    }

    pub(super) fn lower_store(
        &mut self,
        blk: BlockId,
        ptr: Ptr,
        val: LoweredVal,
    ) -> Result<(), CompileError> {
        let comps = val.as_components()?;
        let width = comps.len();
        match ptr {
            Ptr::LocalVar { slot, base, .. } => {
                for (c, v) in comps.into_iter().enumerate() {
                    self.write_var(blk, slot, base + c, v);
                }
                Ok(())
            }
            // Every element takes the value where the index names it and
            // keeps its own where not.
            Ptr::LocalElem {
                slot,
                base,
                stride,
                count,
                idx,
                ..
            } => {
                for (c, v) in comps.into_iter().enumerate() {
                    let v = self.ensure_vgpr(blk, v);
                    for k in 0..count {
                        let at = base + c + k * stride;
                        let here = self.is_element(blk, idx, k);
                        let kept = self.read_var(blk, slot, at);
                        let kept = self.ensure_vgpr(blk, kept);
                        let now = self.func.emit(
                            blk,
                            ValInfo::V1,
                            Op::Select {
                                cond: here,
                                if_true: v,
                                if_false: kept,
                            },
                        );
                        self.write_var(blk, slot, at, now);
                    }
                }
                Ok(())
            }
            Ptr::Buffer {
                rsrc,
                offset,
                coherent,
                ..
            } => {
                let (voff, imm_off) = self.split_buffer_addr(blk, offset);
                let vcomps: Vec<Val> = comps
                    .into_iter()
                    .map(|v| self.ensure_vgpr(blk, v))
                    .collect();
                let data = if width == 1 {
                    vcomps[0]
                } else {
                    self.func
                        .emit(blk, ValInfo::vgpr(width as u8), Op::Combine(vcomps))
                };
                self.func.emit_void(
                    blk,
                    Op::BufferStore {
                        rsrc,
                        voff,
                        data,
                        offset: imm_off,
                        width: width as u8,
                        coherent,
                    },
                );
                Ok(())
            }
            Ptr::Workgroup { offset, .. } => {
                let (vaddr, imm_off) = self.split_ds_addr(blk, offset);
                let vcomps: Vec<Val> = comps
                    .into_iter()
                    .map(|v| self.ensure_vgpr(blk, v))
                    .collect();
                let data = if width == 1 {
                    vcomps[0]
                } else {
                    self.func
                        .emit(blk, ValInfo::vgpr(width as u8), Op::Combine(vcomps))
                };
                self.func.emit_void(
                    blk,
                    Op::DsStore {
                        vaddr,
                        data,
                        offset: imm_off,
                        width: width as u8,
                    },
                );
                Ok(())
            }
            Ptr::PushConst { .. }
            | Ptr::Builtin { .. }
            | Ptr::Image { .. }
            | Ptr::Sampler(_)
            | Ptr::StageInput { .. }
            | Ptr::OutputStruct { .. }
            | Ptr::ConstArray { .. } => Err(CompileError::new(
                "cannot store to read-only or non-writable pointer",
            )),
        }
    }

    fn split_buffer_addr(&mut self, blk: BlockId, addr: AddrExpr) -> (Option<Val>, u32) {
        match addr {
            AddrExpr::Const(c) if c < (1 << 24) => (None, c),
            AddrExpr::Const(c) => {
                let cv = self.emit_const_s(blk, c);
                (Some(self.ensure_vgpr(blk, cv)), 0)
            }
            AddrExpr::Dyn(v, c) if c < (1 << 24) => (Some(self.ensure_vgpr(blk, v)), c),
            AddrExpr::Dyn(v, c) => {
                let cv = self.emit_const_s(blk, c);
                let sum = self.func.emit(blk, ValInfo::V1, Op::Bin(BinOp::Add, v, cv));
                (Some(sum), 0)
            }
        }
    }

    fn split_ds_addr(&mut self, blk: BlockId, addr: AddrExpr) -> (Val, u16) {
        match addr {
            AddrExpr::Const(c) if c <= u16::MAX as u32 => {
                let z = self.emit_const_s(blk, 0);
                (self.ensure_vgpr(blk, z), c as u16)
            }
            AddrExpr::Const(c) => {
                let cv = self.emit_const_s(blk, c);
                (self.ensure_vgpr(blk, cv), 0)
            }
            AddrExpr::Dyn(v, c) if c <= u16::MAX as u32 => (self.ensure_vgpr(blk, v), c as u16),
            AddrExpr::Dyn(v, c) => {
                let cv = self.emit_const_s(blk, c);
                let sum = self.func.emit(blk, ValInfo::V1, Op::Bin(BinOp::Add, v, cv));
                (sum, 0)
            }
        }
    }
}
