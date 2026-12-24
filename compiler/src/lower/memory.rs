use alloc::format;
use alloc::vec::Vec;

use super::{
    AddrExpr, Elem, LowerCtx, LoweredVal, Mem, Passed, Ptr, Rows, Slot, need_op, need_result,
};
use crate::ir::{Atomic, Bank, BinOp, BlockId, BufAtomic, CmpOp, Lane, Op, Part, Val, ValInfo};
use crate::record::{BindingKind, CompileError, DESCRIPTOR_SLOT_BYTES, PushLoc};
use crate::spirv::{Lay, SpvInst, SpvType};
use crate::spirv_defs as spv;

pub(super) struct MemRun {
    pub addr: AddrExpr,
    pub count: usize,
    pub part: Part,
}

impl LowerCtx<'_> {
    fn descriptor(&mut self, at: Slot, skip: u32, dwords: u8) -> Result<Val, CompileError> {
        if let Some(&v) = self.descriptors.get(&(at, skip)) {
            return Ok(v);
        }
        let Slot { set, binding, elem } = at;
        let base = self
            .set_va_sgprs
            .get(set as usize)
            .copied()
            .flatten()
            .ok_or_else(|| CompileError::new(format!("descriptor set {set} not allocated")))?;
        let held = (self.layout.sets.get(set as usize))
            .and_then(|s| s.bindings.iter().find(|b| b.binding == binding));
        let (Some(held), Some(first)) = (held, self.layout.binding_offset(set, binding)) else {
            return Err(CompileError::new(format!(
                "descriptor set {set} binding {binding} missing from pipeline layout"
            )));
        };
        let (count, stride) = (held.count, held.kind.stride_bytes());
        let mut offset = first + skip;
        let (blk, soffset) = match elem {
            Elem::At(k) if k < count => {
                offset += k * stride;
                (self.entry_blk, None)
            }
            Elem::At(k) => {
                return Err(CompileError::new(format!(
                    "descriptor {k} of set {set} binding {binding}, which holds {count}"
                )));
            }
            Elem::Chosen(blk, k) => (blk, Some(self.scale_by_const(blk, k, stride))),
        };
        let load = Op::SLoad {
            base,
            soffset,
            offset: offset as i32,
            width: dwords,
            part: Part::Dwords,
            coherent: false,
        };
        let v = self.func.emit(blk, ValInfo::sgpr(dwords), load);
        self.descriptors.insert((at, skip), v);
        Ok(v)
    }

    fn chosen(&mut self, blk: BlockId, id: u32) -> Result<Elem, CompileError> {
        let idx = self.index(blk, id)?;
        // Vulkan promises an index not decorated `NonUniform` is the same in
        // every lane.
        let varies = self.spv.decorations.iter().flatten().any(|d| d.non_uniform);
        if varies && self.func.info(idx).bank == Bank::Vgpr {
            return Err(CompileError::new(
                "a descriptor chosen by an index that differs between lanes",
            ));
        }
        Ok(Elem::Chosen(blk, self.ensure_bank(blk, idx, Bank::Sgpr)))
    }

    pub(super) fn bind(
        &mut self,
        storage: u32,
        at: Slot,
        ty: u32,
        coherent: bool,
        readonly: bool,
    ) -> Result<Option<Ptr>, CompileError> {
        if storage == spv::STORAGE_UNIFORMCONSTANT {
            return self.bind_image_or_sampler(at, ty, coherent);
        }
        let rsrc = self.descriptor(at, 0, 4)?;
        Ok(Some(Ptr::Mem {
            mem: Mem::Buffer {
                rsrc,
                coherent,
                readonly,
            },
            offset: AddrExpr::Const(0),
            pointee_ty: ty,
            lay: Lay::default(),
        }))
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
                LoweredVal::Ptr(Ptr::Mem {
                    mem: Mem::Buffer { rsrc, .. },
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

    fn bind_image_or_sampler(
        &mut self,
        at: Slot,
        ty: u32,
        coherent: bool,
    ) -> Result<Option<Ptr>, CompileError> {
        let Slot { set, binding, .. } = at;
        // A combined image and sampler holds the image's descriptor, then
        // the sampler's in the next slot (`BindingKind::CombinedImageSampler`);
        // a sampler bound alone begins its slot.
        let combined = (self.layout.sets.get(set as usize))
            .and_then(|s| s.bindings.iter().find(|b| b.binding == binding))
            .is_some_and(|b| b.kind == BindingKind::CombinedImageSampler);
        let sampler_at = if combined { DESCRIPTOR_SLOT_BYTES } else { 0 };
        let (image_ty, sampled) = match self.spv.ty(ty) {
            Some(SpvType::Image { .. }) => (ty, false),
            Some(SpvType::SampledImage { image }) => (*image, true),
            Some(SpvType::Sampler) => {
                let samp = self.descriptor(at, sampler_at, 4)?;
                return Ok(Some(Ptr::Sampler(samp)));
            }
            _ => return Ok(None),
        };
        let Some(&SpvType::Image {
            dim, arrayed, ms, ..
        }) = self.spv.ty(image_ty)
        else {
            return Err(CompileError::new("a sampled image of no image type"));
        };
        if dim == spv::DIM_BUFFER {
            let rsrc = self.descriptor(at, 0, 4)?;
            return Ok(Some(Ptr::TexelBuffer { rsrc, coherent }));
        }
        if dim == spv::DIM_SUBPASSDATA {
            let rsrc = self.descriptor(at, 0, 8)?;
            return Ok(Some(Ptr::Subpass { rsrc, ms }));
        }
        let hw_dim = match (dim, arrayed, ms) {
            (spv::DIM_1D, false, false) => 0,
            (spv::DIM_2D, false, false) => 1,
            (spv::DIM_3D, false, false) => 2,
            (spv::DIM_CUBE, _, false) => super::image::CUBE,
            (spv::DIM_1D, true, false) => 4,
            (spv::DIM_2D, true, false) => 5,
            (spv::DIM_2D, false, true) => 6,
            (spv::DIM_2D, true, true) => 7,
            _ => {
                return Err(CompileError::new(format!(
                    "unsupported image dim {dim} arrayed={arrayed} ms={ms}"
                )));
            }
        };
        let rsrc = self.descriptor(at, 0, 8)?;
        let sampler = match sampled {
            true if !combined => {
                return Err(CompileError::new(format!(
                    "set {set} binding {binding} is a sampled image but not a combined image and sampler"
                )));
            }
            true => Some(self.descriptor(at, sampler_at, 4)?),
            false => None,
        };
        Ok(Some(Ptr::Image {
            rsrc,
            sampler,
            dim: hw_dim,
            arrayed,
            coherent,
        }))
    }

    /// One constant step into a local variable's components: a vector's
    /// scalar, a matrix's column, an array's element or a structure's
    /// member.
    fn local_step(
        &self,
        base: usize,
        pointee_ty: u32,
        idx: usize,
    ) -> Result<(usize, u32), CompileError> {
        let (before, ty) = self.spv.step(pointee_ty, idx)?;
        Ok((base + before, ty))
    }

    fn picked(&self, ty: u32) -> Result<(u32, usize), CompileError> {
        match self.spv.ty(ty) {
            Some(&SpvType::Array { elem, len_const }) => {
                let len = self.spv.const_u32(len_const);
                let len = len.ok_or_else(|| CompileError::new("array length is not a constant"))?;
                Ok((elem, len as usize))
            }
            Some(&SpvType::Vector { elem, count }) => Ok((elem, count as usize)),
            Some(&SpvType::Matrix { column, count }) => Ok((column, count as usize)),
            Some(SpvType::CoopMatrix { .. }) => {
                let (_, elem) = self.spv.step(ty, 0)?;
                Ok((elem, self.spv.wave.matrix_elems()))
            }
            _ => Err(CompileError::new(
                "an index into a structure is not a constant",
            )),
        }
    }

    pub(super) fn pick(
        &mut self,
        blk: BlockId,
        comps: &[Val],
        idx: Val,
    ) -> Result<Val, CompileError> {
        let (&first, rest) = comps
            .split_first()
            .ok_or_else(|| CompileError::new("a dynamic index into no vector"))?;
        let mut chosen = self.ensure_vgpr(blk, first);
        for (k, &c) in (1..).zip(rest) {
            let cond = self.is_element(blk, idx, k);
            let (if_true, if_false) = (self.ensure_vgpr(blk, c), chosen);
            let pick = Op::Select {
                cond,
                if_true,
                if_false,
            };
            chosen = self.func.emit(blk, ValInfo::V1, pick);
        }
        Ok(chosen)
    }

    /// Whether a running index names element `k`, lane by lane.
    pub(super) fn is_element(&mut self, blk: BlockId, idx: Val, k: usize) -> Val {
        let at = self.emit_const_s(blk, k as u32);
        self.func
            .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::EqU32, idx, at))
    }

    /// The rows of `slot`, where it lives in rows and `idx` steps through
    /// its elements one for one, the same in every lane.
    fn rows_stepped(&self, slot: usize, stride: usize, idx: Val) -> Option<Rows> {
        let agreed = self.func.info(idx).bank == Bank::Sgpr;
        (self.local_vars[slot].rows).filter(|rows| agreed && rows.parts == stride)
    }

    /// The lane and the group of rows that hold the element `idx` names,
    /// counted from the one flat part `base` is in.
    fn row_elem(&mut self, blk: BlockId, rows: Rows, base: usize, idx: Val) -> (Val, Val) {
        let from = self.emit_const_s(blk, (base / rows.parts) as u32);
        let elem = self.bin(blk, ValInfo::S1, BinOp::Add, idx, from);
        let lanes = self.func.wave.lanes();
        let mask = self.emit_const_s(blk, lanes - 1);
        let shift = self.emit_const_s(blk, lanes.trailing_zeros());
        let lane = self.bin(blk, ValInfo::S1, BinOp::And, elem, mask);
        (lane, self.bin(blk, ValInfo::S1, BinOp::Lshr, elem, shift))
    }

    fn is_group(&mut self, blk: BlockId, group: Val, g: usize) -> Val {
        let at = self.emit_const_s(blk, g as u32);
        let same = Op::Cmp(CmpOp::EqU32, group, at);
        self.func.emit(blk, ValInfo::SCC, same)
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
                        .known(indices[0])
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
                    if let Some(idx) = self.known(idx_id) {
                        (base, pointee_ty) = self.local_step(base, pointee_ty, idx as usize)?;
                        continue;
                    }
                    let (elem, count) = self.picked(pointee_ty)?;
                    let element = Ptr::LocalElem {
                        slot,
                        base,
                        stride: self.spv.components(elem)?,
                        count,
                        idx: self.index(blk, idx_id)?,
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
                mut stride,
                mut count,
                mut idx,
                mut pointee_ty,
            } => {
                for &idx_id in indices {
                    if let Some(step) = self.known(idx_id) {
                        (base, pointee_ty) = self.local_step(base, pointee_ty, step as usize)?;
                        continue;
                    }
                    // A second running index, into an element it spans
                    // whole: the two pick one of `count * inner` parts laid
                    // end to end, part `idx * inner + this`.
                    let (part, inner) = self.picked(pointee_ty)?;
                    let step = self.spv.components(part)?;
                    if step * inner != stride {
                        return Err(CompileError::new(
                            "a running index into part of a local array's element",
                        ));
                    }
                    let this = self.index(blk, idx_id)?;
                    let rows = self.scale_by_const(blk, idx, inner as u32);
                    let info = if self.is_divergent_bin(rows, this) {
                        ValInfo::V1
                    } else {
                        ValInfo::S1
                    };
                    idx = self.bin(blk, info, BinOp::Add, rows, this);
                    stride = step;
                    count *= inner;
                    pointee_ty = part;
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
            Ptr::Mem {
                mem,
                mut offset,
                pointee_ty,
                lay,
            } => {
                let mut at = (pointee_ty, lay);
                let mut flags = (false, false);
                for &idx_id in indices {
                    (offset, at) = self.step_offset(blk, offset, at, idx_id, &mut flags)?;
                }
                let mut ptr = Ptr::Mem {
                    mem,
                    offset,
                    pointee_ty: at.0,
                    lay: at.1,
                };
                if flags.0 {
                    ptr.make_coherent();
                }
                if flags.1 {
                    ptr.make_readonly();
                }
                Ok(ptr)
            }
            Ptr::StageInput {
                vals,
                mut comp,
                interp,
            } => {
                for &idx_id in indices {
                    let c = self.known(idx_id).ok_or_else(|| {
                        CompileError::new("dynamic index into stage input unsupported")
                    })?;
                    comp = Some(c as usize);
                }
                Ok(Ptr::StageInput { vals, comp, interp })
            }
            Ptr::OutputStruct { struct_ty } => {
                let member_idx_id = need_op(indices, 0, "OutputStruct OpAccessChain")?;
                let member_idx = self.known(member_idx_id).ok_or_else(|| {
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
                let slot = bi.and_then(|b| self.vs_builtin_slot(b)).ok_or_else(|| {
                    CompileError::new(format!("gl_PerVertex member builtin {bi:?} is not kept"))
                })?;
                if indices.len() > 1 {
                    let c = self.known(indices[1]).ok_or_else(|| {
                        CompileError::new("dynamic component index on gl_Position unsupported")
                    })?;
                    let elem = match self.spv.ty(field_ty) {
                        Some(&(SpvType::Vector { elem, .. } | SpvType::Array { elem, .. })) => elem,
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
                mut first,
                mut ty,
            } => {
                let mut rest = indices;
                if let (None, [at, after @ ..]) = (idx, indices) {
                    idx = Some(self.index(blk, *at)?);
                    (_, ty) = self.spv.step(ty, 0)?;
                    rest = after;
                }
                for &k in rest {
                    let k = self.known(k).ok_or_else(|| {
                        CompileError::new("a constant table's element indexed as the shader runs")
                    })?;
                    (first, ty) = self.local_step(first, ty, k as usize)?;
                }
                Ok(Ptr::ConstArray {
                    elems,
                    idx,
                    first,
                    ty,
                })
            }
            Ptr::Bindings {
                storage,
                set,
                binding,
                elem_ty,
                coherent,
                readonly,
            } => {
                let (&first, rest) = indices
                    .split_first()
                    .ok_or_else(|| CompileError::new("an access chain of no steps"))?;
                let elem = match self.known(first) {
                    Some(k) => Elem::At(k),
                    None => self.chosen(blk, first)?,
                };
                let at = Slot { set, binding, elem };
                let one = self
                    .bind(storage, at, elem_ty, coherent, readonly)?
                    .ok_or_else(|| {
                        CompileError::new("descriptors of what is no buffer, image or sampler")
                    })?;
                match rest {
                    [] => Ok(one),
                    _ => self.lower_access_chain(blk, one, rest),
                }
            }
            Ptr::Image { .. }
            | Ptr::Sampler(_)
            | Ptr::Texel(_)
            | Ptr::Subpass { .. }
            | Ptr::TexelBuffer { .. } => Err(CompileError::new(
                "cannot OpAccessChain an image or sampler handle",
            )),
        }
    }

    fn step_offset(
        &mut self,
        blk: BlockId,
        cur: AddrExpr,
        (ty_id, lay): (u32, Lay),
        idx_id: u32,
        flags: &mut (bool, bool),
    ) -> Result<(AddrExpr, (u32, Lay)), CompileError> {
        if let Some(SpvType::Struct { fields }) = self.spv.ty(ty_id) {
            let idx = self
                .known(idx_id)
                .ok_or_else(|| CompileError::new("struct member index must be constant"))?;
            let dec = self.spv.member_decorations.get(&(ty_id, idx));
            flags.0 |= dec.is_some_and(|d| d.coherent);
            flags.1 |= dec.is_some_and(|d| d.non_writable);
            let off = self.spv.member_offset(ty_id, idx)?;
            let next_ty = *fields
                .get(idx as usize)
                .ok_or_else(|| CompileError::new("struct field index out of range"))?;
            let next = (next_ty, self.spv.member_lay(ty_id, idx));
            return Ok((self.add_const_addr(cur, off), next));
        }
        let crate::spirv::ElemStride {
            stride,
            elem_ty: next_ty,
            lay: next_lay,
        } = self.spv.stride_into(ty_id, lay)?;
        let next = if let Some(c) = self.known(idx_id) {
            self.add_const_addr(cur, c.wrapping_mul(stride))
        } else {
            let idx_v = self.index(blk, idx_id)?;
            let scaled = self.scale_by_const(blk, idx_v, stride);
            self.add_dyn_addr(blk, cur, scaled, stride)
        };
        Ok((next, (next_ty, next_lay)))
    }

    pub(super) fn add_const_addr(&self, cur: AddrExpr, add: u32) -> AddrExpr {
        match cur {
            AddrExpr::Const(c) => AddrExpr::Const(c.wrapping_add(add)),
            AddrExpr::Dyn { val, offset, align } => AddrExpr::Dyn {
                val,
                offset: offset.wrapping_add(add),
                align,
            },
        }
    }

    pub(super) fn add_dyn_addr(
        &mut self,
        blk: BlockId,
        cur: AddrExpr,
        add: Val,
        add_align: u32,
    ) -> AddrExpr {
        let a = 1u32 << add_align.trailing_zeros().min(2);
        match cur {
            AddrExpr::Const(offset) => AddrExpr::Dyn {
                val: add,
                offset,
                align: a,
            },
            AddrExpr::Dyn { val, offset, align } => {
                let info = if self.is_divergent_bin(val, add) {
                    ValInfo::V1
                } else {
                    ValInfo::S1
                };
                let sum = self.bin(blk, info, BinOp::Add, val, add);
                AddrExpr::Dyn {
                    val: sum,
                    offset,
                    align: align.min(a),
                }
            }
        }
    }

    pub(super) fn scale_by_const(&mut self, blk: BlockId, idx: Val, stride: u32) -> Val {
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

    pub(super) fn is_phys_ptr_id(&self, id: u32) -> bool {
        let Ok(ty) = self.ty_of(id) else {
            return false;
        };
        matches!(
            self.spv.ty(ty),
            Some(SpvType::Pointer {
                storage: spv::STORAGE_PHYSICALSTORAGEBUFFER,
                ..
            })
        )
    }

    pub(super) fn resolve_ptr(&mut self, blk: BlockId, id: u32) -> Result<Ptr, CompileError> {
        let val = self.get_val(blk, id)?;
        if let LoweredVal::Ptr(p) = val {
            return Ok(p);
        }
        let (Some((base, passed)), Some(&SpvType::Pointer { storage, pointee })) =
            (val.as_address(), self.spv.ty(self.ty_of(id)?))
        else {
            return Err(CompileError::new("operand is not a pointer"));
        };
        if storage != spv::STORAGE_PHYSICALSTORAGEBUFFER {
            return Err(CompileError::new("operand is not a pointer"));
        }
        Ok(Ptr::Mem {
            mem: Mem::Global {
                base,
                coherent: passed.coherent,
                readonly: passed.readonly,
                align: 1,
            },
            offset: AddrExpr::Const(0),
            pointee_ty: pointee,
            lay: passed.lay,
        })
    }

    fn scale_ptr_index(
        &mut self,
        blk: BlockId,
        idx_id: u32,
        stride: u32,
    ) -> Result<[Val; 2], CompileError> {
        let signed = matches!(
            self.spv.ty(self.ty_of(idx_id)?),
            Some(SpvType::Int { signed: true, .. })
        );
        if let Some(c) = self.known(idx_id) {
            let delta = if signed {
                (i64::from(c as i32) * i64::from(stride)) as u64
            } else {
                u64::from(c) * u64::from(stride)
            };
            return Ok([
                self.emit_const_s(blk, delta as u32),
                self.emit_const_s(blk, (delta >> 32) as u32),
            ]);
        }
        let comps = self.get_val(blk, idx_id)?.as_components()?;
        if stride.is_power_of_two() {
            let k = stride.trailing_zeros();
            if comps.len() == 2 {
                if k == 0 {
                    return Ok([comps[0], comps[1]]);
                }
                let div = self.func.info(comps[0]).bank == Bank::Vgpr
                    || self.func.info(comps[1]).bank == Bank::Vgpr;
                let info = if div { ValInfo::V1 } else { ValInfo::S1 };
                let sk = self.emit_const_s(blk, k);
                let sr = self.emit_const_s(blk, 32 - k);
                let lo = self.bin(blk, info, BinOp::Shl, comps[0], sk);
                let hi0 = self.bin(blk, info, BinOp::Shl, comps[1], sk);
                let hi1 = self.bin(blk, info, BinOp::Lshr, comps[0], sr);
                let hi = self.bin(blk, info, BinOp::Or, hi0, hi1);
                return Ok([lo, hi]);
            }
            let idx = comps[0];
            let info = if self.func.info(idx).bank == Bank::Vgpr {
                ValInfo::V1
            } else {
                ValInfo::S1
            };
            if k == 0 {
                let hi = if signed {
                    let s31 = self.emit_const_s(blk, 31);
                    self.bin(blk, info, BinOp::Ashr, idx, s31)
                } else {
                    self.emit_const_s(blk, 0)
                };
                return Ok([idx, hi]);
            }
            let sk = self.emit_const_s(blk, k);
            let sr = self.emit_const_s(blk, 32 - k);
            let lo = self.bin(blk, info, BinOp::Shl, idx, sk);
            let hi_op = if signed { BinOp::Ashr } else { BinOp::Lshr };
            let hi = self.bin(blk, info, hi_op, idx, sr);
            return Ok([lo, hi]);
        }
        let cs = self.emit_const_s(blk, stride);
        if comps.len() == 2 {
            let div = self.func.info(comps[0]).bank == Bank::Vgpr
                || self.func.info(comps[1]).bank == Bank::Vgpr;
            let info = if div { ValInfo::V1 } else { ValInfo::S1 };
            let lo = self.bin(blk, info, BinOp::Mul, comps[0], cs);
            let hi0 = self.bin(blk, info, BinOp::MulHiU, comps[0], cs);
            let hi1 = self.bin(blk, info, BinOp::Mul, comps[1], cs);
            let hi = self.bin(blk, info, BinOp::Add, hi0, hi1);
            return Ok([lo, hi]);
        }
        let idx = comps[0];
        let info = if self.func.info(idx).bank == Bank::Vgpr {
            ValInfo::V1
        } else {
            ValInfo::S1
        };
        let lo = self.bin(blk, info, BinOp::Mul, idx, cs);
        let hi_op = if signed { BinOp::MulHiI } else { BinOp::MulHiU };
        let hi = self.bin(blk, info, hi_op, idx, cs);
        Ok([lo, hi])
    }

    pub(super) fn lower_phys_access_chain(
        &mut self,
        blk: BlockId,
        base_id: u32,
        indices: &[u32],
        ptr_elem: bool,
    ) -> Result<LoweredVal, CompileError> {
        let base_ty = self.ty_of(base_id)?;
        let Some(&SpvType::Pointer {
            storage: spv::STORAGE_PHYSICALSTORAGEBUFFER,
            pointee,
        }) = self.spv.ty(base_ty)
        else {
            return Err(CompileError::new("expected PhysicalStorageBuffer pointer"));
        };
        let Some((mut addr, passed)) = self.get_val(blk, base_id)?.as_address() else {
            return Err(CompileError::new(
                "PhysicalStorageBuffer pointer not 64-bit",
            ));
        };
        let mut rest = indices;
        if ptr_elem {
            let (&first, tail) = indices
                .split_first()
                .ok_or_else(|| CompileError::new("OpPtrAccessChain missing element index"))?;
            rest = tail;
            let stride = self.spv.array_stride(base_ty, pointee)?;
            let delta = self.scale_ptr_index(blk, first, stride)?;
            addr = self.add_u64_pair(blk, addr, delta);
        }
        let mut offset = AddrExpr::Const(0);
        let mut at = (pointee, passed.lay);
        let mut flags = (
            passed.coherent,
            passed.readonly || self.spv.decoration(base_id).is_some_and(|d| d.non_writable),
        );
        for &idx_id in rest {
            (offset, at) = self.step_offset(blk, offset, at, idx_id, &mut flags)?;
        }
        let passed = Passed {
            coherent: flags.0,
            readonly: flags.1,
            lay: at.1,
        };
        let addr = self.apply_addr_expr_u64(blk, addr, offset);
        Ok(LoweredVal::Addr(addr, passed))
    }

    fn apply_addr_expr_u64(&mut self, blk: BlockId, base: [Val; 2], at: AddrExpr) -> [Val; 2] {
        let zero = self.emit_const_s(blk, 0);
        match at {
            AddrExpr::Const(0) => base,
            AddrExpr::Const(c) => {
                let cv = self.emit_const_s(blk, c);
                self.add_u64_pair(blk, base, [cv, zero])
            }
            AddrExpr::Dyn {
                val: v, offset: 0, ..
            } => self.add_u64_pair(blk, base, [v, zero]),
            AddrExpr::Dyn {
                val: v, offset: c, ..
            } => {
                let a = self.add_u64_pair(blk, base, [v, zero]);
                let cv = self.emit_const_s(blk, c);
                self.add_u64_pair(blk, a, [cv, zero])
            }
        }
    }

    pub(super) fn lower_ptr_access_chain(
        &mut self,
        blk: BlockId,
        base_id: u32,
        ptr: Ptr,
        indices: &[u32],
    ) -> Result<Ptr, CompileError> {
        let (&first, rest) = indices
            .split_first()
            .ok_or_else(|| CompileError::new("OpPtrAccessChain missing element index"))?;
        let base_ty = self.ty_of(base_id)?;
        let Ptr::Mem {
            mem,
            offset,
            pointee_ty,
            lay,
        } = ptr
        else {
            return Err(CompileError::new(
                "OpPtrAccessChain on non-memory pointer unsupported",
            ));
        };
        let stride = self.spv.array_stride(base_ty, pointee_ty)?;
        let next = if let Some(c) = self.known(first) {
            self.add_const_addr(offset, c.wrapping_mul(stride))
        } else {
            let idx_v = self.index(blk, first)?;
            let scaled = self.scale_by_const(blk, idx_v, stride);
            self.add_dyn_addr(blk, offset, scaled, stride)
        };
        let stepped = Ptr::Mem {
            mem,
            offset: next,
            pointee_ty,
            lay,
        };
        self.lower_access_chain(blk, stepped, rest)
    }

    pub(super) fn lower_atomic(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<(), CompileError> {
        let ptr_id = need_op(&inst.operands, 0, "OpAtomic")?;
        let mut ptr = self.resolve_ptr(blk, ptr_id)?;
        ptr.make_coherent();
        if inst.opcode == spv::OPATOMICLOAD {
            let res = need_result(inst, "OpAtomicLoad")?;
            let res_ty = inst
                .ty
                .ok_or_else(|| CompileError::new("OpAtomicLoad missing result type"))?;
            let loaded = self.lower_load(blk, ptr, res_ty)?;
            self.set_val(res, loaded);
            return Ok(());
        }
        if inst.opcode == spv::OPATOMICSTORE {
            let val_id = need_op(&inst.operands, 3, "OpAtomicStore")?;
            let val = self.get_val(blk, val_id)?;
            return self.lower_store(blk, ptr, val);
        }
        let res = need_result(inst, "OpAtomic")?;
        let (op, data) = match inst.opcode {
            spv::OPATOMICCOMPAREEXCHANGE => {
                let v = self
                    .get_val(blk, need_op(&inst.operands, 4, "OpAtomicCompareExchange")?)?
                    .as_scalar()?;
                let cmp = self
                    .get_val(blk, need_op(&inst.operands, 5, "OpAtomicCompareExchange")?)?
                    .as_scalar()?;
                (BufAtomic::Cmpswap, self.gathered(blk, &[v, cmp]))
            }
            spv::OPATOMICIINCREMENT => {
                let one = self.emit_const_s(blk, 1);
                (BufAtomic::AddU32, self.ensure_vgpr(blk, one))
            }
            spv::OPATOMICIDECREMENT => {
                let one = self.emit_const_s(blk, 1);
                (BufAtomic::SubU32, self.ensure_vgpr(blk, one))
            }
            other => {
                let v = self
                    .get_val(blk, need_op(&inst.operands, 3, "OpAtomic")?)?
                    .as_scalar()?;
                let buf_op = match other {
                    spv::OPATOMICEXCHANGE => BufAtomic::Swap,
                    spv::OPATOMICIADD => BufAtomic::AddU32,
                    spv::OPATOMICISUB => BufAtomic::SubU32,
                    spv::OPATOMICSMIN => BufAtomic::MinI32,
                    spv::OPATOMICUMIN => BufAtomic::MinU32,
                    spv::OPATOMICSMAX => BufAtomic::MaxI32,
                    spv::OPATOMICUMAX => BufAtomic::MaxU32,
                    spv::OPATOMICAND => BufAtomic::And,
                    spv::OPATOMICOR => BufAtomic::Or,
                    spv::OPATOMICXOR => BufAtomic::Xor,
                    _ => return Err(CompileError::new(format!("unsupported atomic {other}"))),
                };
                (buf_op, self.ensure_vgpr(blk, v))
            }
        };
        let old = match ptr {
            Ptr::Mem {
                mem: Mem::Buffer { rsrc, .. },
                offset,
                ..
            } => {
                let (voff, offset) = self.split_buffer_addr(blk, offset);
                let atomic = Op::BufferAtomic {
                    op,
                    rsrc,
                    voff,
                    data,
                    offset,
                };
                self.held_before(blk, op, atomic)
            }
            Ptr::Texel(texel) => self.held_before(blk, op, texel.atomic(op, data)),
            Ptr::Mem {
                mem: Mem::Global { base, .. },
                offset,
                ..
            } => {
                let addr = self.global_addr(blk, base, offset);
                let atomic = Op::GlobalAtomic {
                    op: Atomic::Dword(op),
                    base: None,
                    addr,
                    data,
                    offset: 0,
                };
                self.without_helpers(blk, |this| this.func.emit(blk, ValInfo::V1, atomic))
            }
            Ptr::Mem {
                mem: Mem::Workgroup,
                offset,
                ..
            } => {
                let (vaddr, offset) = self.split_ds_addr(blk, offset);
                let atomic = Op::DsAtomic {
                    op,
                    vaddr,
                    data,
                    offset,
                };
                self.func.emit(blk, ValInfo::V1, atomic)
            }
            _ => {
                return Err(CompileError::new(
                    "an atomic on what is no buffer's memory, no address's, not the workgroup's and no texel",
                ));
            }
        };
        self.set_val(res, LoweredVal::Scalar(old));
        Ok(())
    }

    fn held_before(&mut self, blk: BlockId, op: BufAtomic, atomic: Op) -> Val {
        let held = ValInfo::vgpr(op.dwords());
        let held = self.without_helpers(blk, |this| this.func.emit(blk, held, atomic));
        match op {
            BufAtomic::Cmpswap => self.func.emit(blk, ValInfo::V1, Op::Extract(held, 0)),
            _ => held,
        }
    }

    pub(super) fn lower_load(
        &mut self,
        blk: BlockId,
        ptr: Ptr,
        res_ty: u32,
    ) -> Result<LoweredVal, CompileError> {
        if let Ptr::Image { .. } | Ptr::Sampler(_) | Ptr::Subpass { .. } | Ptr::TexelBuffer { .. } =
            ptr
        {
            return Ok(LoweredVal::Ptr(ptr));
        }
        let width = self.spv.components(res_ty)?;
        match ptr {
            Ptr::Image { .. } | Ptr::Sampler(_) | Ptr::Subpass { .. } | Ptr::TexelBuffer { .. } => {
                Ok(LoweredVal::Ptr(ptr))
            }
            Ptr::Texel(texel) => Ok(LoweredVal::Scalar(self.texel_load(blk, texel))),
            Ptr::Builtin { builtin, comp } => self.load_builtin(blk, builtin, comp),
            Ptr::StageInput { vals, comp, .. } => {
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
            Ptr::ConstArray {
                elems,
                idx,
                first,
                ty,
            } => {
                let Some(idx) = idx else {
                    let all = elems.iter().flatten();
                    let all = all.map(|&k| self.emit_const_s(blk, k)).collect();
                    return Ok(LoweredVal::from_components(all));
                };
                let count = self.spv.components(ty)?;
                self.load_table(blk, &elems, idx, first..first + count)
            }
            Ptr::OutputStruct { .. } => Err(CompileError::new(
                "cannot load whole gl_PerVertex output struct directly",
            )),
            Ptr::Bindings { .. } => Err(CompileError::new(
                "a load of all of a binding's descriptors",
            )),
            Ptr::LocalVar { slot, base, .. } => {
                let vs = (base..base + width)
                    .map(|c| self.read_var(blk, slot, c))
                    .collect();
                Ok(LoweredVal::from_components(vs))
            }
            Ptr::LocalElem {
                slot,
                base,
                stride,
                count,
                idx,
                ..
            } if let Some(sbase) = self.local_vars[slot].scratch => {
                let voff = self.scratch_elem_voff(blk, idx, count, stride);
                let mut vs = Vec::with_capacity(width);
                for c in 0..width {
                    let offset = (sbase + 4 * (base + c) as u32) as i32;
                    vs.push(self.func.emit(
                        blk,
                        ValInfo::V1,
                        Op::ScratchLoad {
                            voff: Some(voff),
                            offset,
                            width: 1,
                            part: Part::Dwords,
                        },
                    ));
                }
                Ok(LoweredVal::from_components(vs))
            }
            Ptr::LocalElem {
                slot,
                base,
                stride,
                idx,
                ..
            } if let Some(rows) = self.rows_stepped(slot, stride, idx) => {
                let (lane, group) = self.row_elem(blk, rows, base, idx);
                let lane = Lane::Val(lane);
                let mut vs = Vec::with_capacity(width);
                for part in base % stride..base % stride + width {
                    let row = rows.row(part, 0);
                    let mut chosen = self.func.emit(blk, ValInfo::S1, Op::RowLoad { row, lane });
                    for g in 1..rows.groups {
                        let row = rows.row(part, g);
                        let other = self.func.emit(blk, ValInfo::S1, Op::RowLoad { row, lane });
                        let pick = Op::Select {
                            cond: self.is_group(blk, group, g),
                            if_true: other,
                            if_false: chosen,
                        };
                        chosen = self.func.emit(blk, ValInfo::S1, pick);
                    }
                    vs.push(chosen);
                }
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
                    vs.push(self.ensure_vgpr(blk, first));
                }
                for k in 1..count {
                    let here = self.is_element(blk, idx, k);
                    for (c, chosen) in vs.iter_mut().enumerate() {
                        let other = self.read_var(blk, slot, base + c + k * stride);
                        let pick = Op::Select {
                            cond: here,
                            if_true: self.ensure_vgpr(blk, other),
                            if_false: *chosen,
                        };
                        *chosen = self.func.emit(blk, ValInfo::V1, pick);
                    }
                }
                Ok(LoweredVal::from_components(vs))
            }
            Ptr::Mem {
                mem, offset, lay, ..
            } => {
                let mut vs = Vec::with_capacity(width);
                for MemRun {
                    addr: at,
                    count,
                    part,
                } in self.runs(res_ty, lay, &offset)?
                {
                    vs.extend(self.load_run(blk, mem, at, count, part)?);
                }
                Ok(LoweredVal::from_components(vs))
            }
        }
    }

    fn runs(&self, ty: u32, lay: Lay, at: &AddrExpr) -> Result<Vec<MemRun>, CompileError> {
        let mut leaves = Vec::new();
        self.spv.leaves(ty, lay, 0, &mut leaves)?;
        let mut runs = Vec::with_capacity(leaves.len());
        for leaf in leaves {
            let at = |k: u32| self.add_const_addr(at.clone(), leaf.offset + k * leaf.stride);
            let narrow = match leaf.size {
                1 => Some(Part::Byte),
                2 => Some(Part::Half),
                _ => None,
            };
            if let Some(part) = narrow {
                runs.extend((0..leaf.count).map(|k| MemRun {
                    addr: at(k),
                    count: 1,
                    part,
                }));
            } else if leaf.stride == leaf.size {
                let mut pos = 0u32;
                while pos < leaf.count {
                    let take = (leaf.count - pos).min(4);
                    runs.push(MemRun {
                        addr: at(pos),
                        count: take as usize,
                        part: Part::Dwords,
                    });
                    pos += take;
                }
            } else {
                runs.extend((0..leaf.count).map(|k| MemRun {
                    addr: at(k),
                    count: 1,
                    part: Part::Dwords,
                }));
            }
        }
        Ok(runs)
    }

    fn load_table(
        &mut self,
        blk: BlockId,
        elems: &[Vec<u32>],
        idx: Val,
        part: core::ops::Range<usize>,
    ) -> Result<LoweredVal, CompileError> {
        let words = elems.first().map_or(0, Vec::len);
        if words == 0 || part.end > words || elems.iter().any(|e| e.len() != words) {
            return Err(CompileError::new(
                "a constant table of uneven or empty elements, or read past one",
            ));
        }
        let flat: Vec<u32> = elems.concat();
        let at = match self.tables.get(&flat) {
            Some(&at) => at,
            None => {
                let at = (self.func.data.len() * 4) as u32;
                self.func.data.extend_from_slice(&flat);
                self.tables.insert(flat, at);
                at
            }
        };
        let last = self.emit_const_s(blk, (elems.len() - 1) as u32);
        let idx = self.bin(blk, self.like(&[idx]), BinOp::MinU, idx, last);
        let scaled = self.scale_by_const(blk, idx, (words * 4) as u32);
        let base = self.func.emit(blk, ValInfo::sgpr(2), Op::DataAddr);
        let base = [0, 1].map(|k| self.func.emit(blk, ValInfo::S1, Op::Extract(base, k)));
        let (first, count) = (part.start, part.len());
        let mut vs = Vec::with_capacity(count);
        let mut k = 0;
        while k < count {
            let take = (count - k).min(4);
            let off = at + ((first + k) * 4) as u32;
            let run = AddrExpr::Dyn {
                val: scaled,
                offset: off,
                align: 4,
            };
            let mem = Mem::Global {
                base,
                coherent: false,
                readonly: true,
                align: 4,
            };
            vs.extend(self.load_run(blk, mem, run, take, Part::Dwords)?);
            k += take;
        }
        Ok(LoweredVal::from_components(vs))
    }

    /// The whole sum; `opt::global_addresses` splits it into saddr, word and
    /// offset.
    fn global_addr(&mut self, blk: BlockId, base: [Val; 2], at: AddrExpr) -> Val {
        let (part, c) = match at {
            AddrExpr::Const(c) => (None, c),
            AddrExpr::Dyn { val, offset, .. } => (Some(val), offset),
        };
        let zero = self.emit_const_s(blk, 0);
        let mut addr = base;
        if let Some(v) = part {
            addr = self.add_u64_pair(blk, addr, [v, zero]);
        }
        if c != 0 {
            let cv = self.emit_const_s(blk, c);
            addr = self.add_u64_pair(blk, addr, [cv, zero]);
        }
        self.gathered(blk, &addr)
    }

    pub(super) fn load_run(
        &mut self,
        blk: BlockId,
        mem: Mem,
        at: AddrExpr,
        width: usize,
        part: Part,
    ) -> Result<Vec<Val>, CompileError> {
        if part != Part::Dwords && matches!(mem, Mem::PushConst) {
            return Err(CompileError::new("a narrow value in push constants"));
        }
        let loaded = match mem {
            Mem::PushConst => {
                let AddrExpr::Const(at) = at else {
                    return Err(CompileError::new(
                        "dynamic push-constant indexing unsupported",
                    ));
                };
                match self.push_loc {
                    PushLoc::Inline { .. } => {
                        let first = (at / 4) as usize;
                        let words = self.push_inline_sgprs.get(first..first + width);
                        return words.map(<[Val]>::to_vec).ok_or_else(|| {
                            CompileError::new("push constant offset out of pipeline layout range")
                        });
                    }
                    PushLoc::Indirect { .. } => {
                        let base = self.push_indirect_va.ok_or_else(|| {
                            CompileError::new(
                                "internal: indirect push constant load without base VA user SGPR",
                            )
                        })?;
                        let load = Op::SLoad {
                            base,
                            soffset: None,
                            offset: at as i32,
                            width: width as u8,
                            part: Part::Dwords,
                            coherent: false,
                        };
                        self.func.emit(blk, ValInfo::sgpr(width as u8), load)
                    }
                    PushLoc::None => {
                        return Err(CompileError::new("push constant read without PushLoc"));
                    }
                }
            }
            Mem::Buffer {
                rsrc,
                coherent,
                readonly,
            } => {
                // A scalar load is bounded by whole dwords: a byte or a half
                // in the last, partial dword of its range would read as zero.
                if part == Part::Dwords
                    && let Some((soffset, offset)) = self.smem_offset(readonly, coherent, part, &at)
                {
                    let load = Op::SLoad {
                        base: rsrc,
                        soffset,
                        offset,
                        width: width as u8,
                        part,
                        coherent: false,
                    };
                    self.func.emit(blk, ValInfo::sgpr(width as u8), load)
                } else {
                    let (voff, offset) = self.split_buffer_addr(blk, at);
                    let load = Op::BufferLoad {
                        rsrc,
                        voff,
                        offset,
                        width: width as u8,
                        part,
                        coherent,
                    };
                    self.func.emit(blk, ValInfo::vgpr(width as u8), load)
                }
            }
            Mem::Global {
                base,
                coherent,
                readonly,
                align,
            } => {
                let uniform = base.iter().all(|&b| self.func.info(b).bank == Bank::Sgpr);
                if uniform
                    && align >= part_align(part)
                    && let Some((soffset, offset)) = self.smem_offset(readonly, coherent, part, &at)
                {
                    let base = self
                        .func
                        .emit(blk, ValInfo::S2, Op::Combine(Vec::from(base)));
                    let load = Op::SLoad {
                        base,
                        soffset,
                        offset,
                        width: width as u8,
                        part,
                        coherent: false,
                    };
                    self.func.emit(blk, ValInfo::sgpr(width as u8), load)
                } else {
                    let addr = self.global_addr(blk, base, at);
                    let load = Op::GlobalLoad {
                        base: None,
                        addr,
                        offset: 0,
                        width: width as u8,
                        part,
                        coherent,
                    };
                    self.func.emit(blk, ValInfo::vgpr(width as u8), load)
                }
            }
            Mem::Workgroup => {
                let (vaddr, offset) = self.split_ds_addr(blk, at);
                let load = Op::DsLoad {
                    vaddr,
                    offset,
                    width: width as u8,
                    part,
                };
                self.func.emit(blk, ValInfo::vgpr(width as u8), load)
            }
        };
        if width == 1 {
            return Ok(Vec::from([loaded]));
        }
        let one = ValInfo {
            bank: self.func.info(loaded).bank,
            width: 1,
        };
        Ok((0..width)
            .map(|i| self.func.emit(blk, one, Op::Extract(loaded, i as u8)))
            .collect())
    }

    fn scratch_elem_voff(&mut self, blk: BlockId, idx: Val, count: usize, stride: usize) -> Val {
        let clamped = if count > 0 {
            let bound = self.emit_const_s(blk, (count - 1) as u32);
            let info = if self.func.info(idx).bank == Bank::Vgpr {
                ValInfo::V1
            } else {
                ValInfo::S1
            };
            self.bin(blk, info, BinOp::MinU, idx, bound)
        } else {
            idx
        };
        let scaled = self.scale_by_const(blk, clamped, (stride * 4) as u32);
        self.ensure_vgpr(blk, scaled)
    }

    pub(super) fn lower_store(
        &mut self,
        blk: BlockId,
        ptr: Ptr,
        val: LoweredVal,
    ) -> Result<(), CompileError> {
        let comps = val.as_components()?;
        match ptr {
            Ptr::LocalVar { slot, base, .. } => {
                for (c, v) in comps.into_iter().enumerate() {
                    self.write_var(blk, slot, base + c, v);
                }
                Ok(())
            }
            Ptr::LocalElem {
                slot,
                base,
                stride,
                count,
                idx,
                ..
            } if let Some(sbase) = self.local_vars[slot].scratch => {
                let voff = self.scratch_elem_voff(blk, idx, count, stride);
                for (c, v) in comps.into_iter().enumerate() {
                    let data = self.ensure_vgpr(blk, v);
                    let offset = (sbase + 4 * (base + c) as u32) as i32;
                    self.func.emit_void(
                        blk,
                        Op::ScratchStore {
                            voff: Some(voff),
                            data,
                            offset,
                            width: 1,
                            part: Part::Dwords,
                        },
                    );
                }
                Ok(())
            }
            Ptr::LocalElem {
                slot,
                base,
                stride,
                idx,
                ..
            } if let Some(rows) = self.rows_stepped(slot, stride, idx) => {
                let (lane, group) = self.row_elem(blk, rows, base, idx);
                let lane = Lane::Val(lane);
                for (part, v) in (base % stride..).zip(comps) {
                    let v = self.ensure_bank(blk, v, Bank::Sgpr);
                    for g in 0..rows.groups {
                        let row = rows.row(part, g);
                        let kept = self.func.emit(blk, ValInfo::S1, Op::RowLoad { row, lane });
                        let pick = Op::Select {
                            cond: self.is_group(blk, group, g),
                            if_true: v,
                            if_false: kept,
                        };
                        let data = self.func.emit(blk, ValInfo::S1, pick);
                        self.func.emit_void(blk, Op::RowStore { row, lane, data });
                    }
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
                let mut vs = Vec::with_capacity(comps.len());
                for v in comps {
                    vs.push(self.ensure_vgpr(blk, v));
                }
                for k in 0..count {
                    let here = self.is_element(blk, idx, k);
                    for (c, &v) in vs.iter().enumerate() {
                        let at = base + c + k * stride;
                        let kept = self.read_var(blk, slot, at);
                        let pick = Op::Select {
                            cond: here,
                            if_true: v,
                            if_false: self.ensure_vgpr(blk, kept),
                        };
                        let now = self.func.emit(blk, ValInfo::V1, pick);
                        self.write_var(blk, slot, at, now);
                    }
                }
                Ok(())
            }
            Ptr::Mem {
                mem,
                offset,
                pointee_ty,
                lay,
            } => {
                let mut rest = comps.as_slice();
                let runs = self.runs(pointee_ty, lay, &offset)?;
                self.without_helpers(blk, |this| {
                    for MemRun {
                        addr: at,
                        count,
                        part,
                    } in runs
                    {
                        let Some((run, after)) = rest.split_at_checked(count) else {
                            return Err(CompileError::new(
                                "a store of fewer components than its target holds",
                            ));
                        };
                        this.store_run(blk, mem, at, run, part)?;
                        rest = after;
                    }
                    if !rest.is_empty() {
                        return Err(CompileError::new(
                            "a store of more components than its target holds",
                        ));
                    }
                    Ok(())
                })
            }
            Ptr::Texel(texel) => {
                let [data] = comps[..] else {
                    return Err(CompileError::new("a texel stored as more than one word"));
                };
                self.texel_store(blk, texel, data);
                Ok(())
            }
            Ptr::Builtin { .. }
            | Ptr::Bindings { .. }
            | Ptr::Image { .. }
            | Ptr::Sampler(_)
            | Ptr::Subpass { .. }
            | Ptr::TexelBuffer { .. }
            | Ptr::StageInput { .. }
            | Ptr::OutputStruct { .. }
            | Ptr::ConstArray { .. } => Err(CompileError::new(
                "cannot store to read-only or non-writable pointer",
            )),
        }
    }

    pub(super) fn gathered(&mut self, blk: BlockId, comps: &[Val]) -> Val {
        let vcomps: Vec<Val> = comps.iter().map(|&v| self.ensure_vgpr(blk, v)).collect();
        match vcomps[..] {
            [one] => one,
            _ => (self.func).emit(blk, ValInfo::vgpr(vcomps.len() as u8), Op::Combine(vcomps)),
        }
    }

    pub(super) fn store_run(
        &mut self,
        blk: BlockId,
        mem: Mem,
        at: AddrExpr,
        comps: &[Val],
        part: Part,
    ) -> Result<(), CompileError> {
        if part != Part::Dwords && matches!(mem, Mem::PushConst) {
            return Err(CompileError::new("a narrow value in push constants"));
        }
        let width = comps.len() as u8;
        match mem {
            Mem::Buffer { rsrc, coherent, .. } => {
                let (voff, offset) = self.split_buffer_addr(blk, at);
                let data = self.gathered(blk, comps);
                let store = Op::BufferStore {
                    rsrc,
                    voff,
                    data,
                    offset,
                    width,
                    part,
                    coherent,
                };
                self.func.emit_void(blk, store);
            }
            Mem::Global { base, coherent, .. } => {
                let addr = self.global_addr(blk, base, at);
                let data = self.gathered(blk, comps);
                let store = Op::GlobalStore {
                    base: None,
                    addr,
                    data,
                    offset: 0,
                    width,
                    part,
                    coherent,
                };
                self.func.emit_void(blk, store);
            }
            Mem::Workgroup => {
                let (vaddr, offset) = self.split_ds_addr(blk, at);
                let data = self.gathered(blk, comps);
                let store = Op::DsStore {
                    vaddr,
                    data,
                    offset,
                    width,
                    part,
                };
                self.func.emit_void(blk, store);
            }
            Mem::PushConst => {
                return Err(CompileError::new(
                    "cannot store to read-only or non-writable pointer",
                ));
            }
        }
        Ok(())
    }

    fn smem_offset(
        &self,
        readonly: bool,
        coherent: bool,
        part: Part,
        at: &AddrExpr,
    ) -> Option<(Option<Val>, i32)> {
        if !readonly || coherent || !at.aligned(part_align(part)) {
            return None;
        }
        match *at {
            AddrExpr::Const(c) if c < (1 << 23) => Some((None, c as i32)),
            AddrExpr::Dyn { val, offset, .. }
                if self.func.info(val).bank == Bank::Sgpr && offset < (1 << 23) =>
            {
                Some((Some(val), offset as i32))
            }
            _ => None,
        }
    }

    fn split_buffer_addr(&mut self, blk: BlockId, addr: AddrExpr) -> (Option<Val>, u32) {
        match addr {
            AddrExpr::Const(c) if c < (1 << 24) => (None, c),
            AddrExpr::Const(c) => {
                let cv = self.emit_const_s(blk, c);
                (Some(self.ensure_vgpr(blk, cv)), 0)
            }
            AddrExpr::Dyn { val, offset, .. } if offset < (1 << 24) => {
                (Some(self.ensure_vgpr(blk, val)), offset)
            }
            AddrExpr::Dyn { val, offset, .. } => {
                let cv = self.emit_const_s(blk, offset);
                let sum = self
                    .func
                    .emit(blk, ValInfo::V1, Op::Bin(BinOp::Add, val, cv));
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
            AddrExpr::Dyn { val, offset, .. } if offset <= u16::MAX as u32 => {
                (self.ensure_vgpr(blk, val), offset as u16)
            }
            AddrExpr::Dyn { val, offset, .. } => {
                let cv = self.emit_const_s(blk, offset);
                let sum = self
                    .func
                    .emit(blk, ValInfo::V1, Op::Bin(BinOp::Add, val, cv));
                (sum, 0)
            }
        }
    }
}

fn part_align(part: Part) -> u32 {
    match part {
        Part::Byte => 1,
        Part::Half => 2,
        Part::Dwords => 4,
    }
}
