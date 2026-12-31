use alloc::format;
use alloc::vec::Vec;

use super::stage::{Located, UserSgprs, entry_point, located};
use super::xfb::{Capture, Kept, SCRATCH, Source};
use super::{Analysis, LowerCtx, LoweredVal, LoweredVertex, Ptr, analyze, reach};
use crate::gfx12::encode::{EXP_POS0, EXP_PRIM};
use crate::ir::{Addr, BinOp, BlockId, CmpOp, Function, Op, Term, Val, ValInfo};
use crate::record::{
    CompileError, MAX_GRAPHICS_USER_SGPRS, PipelineLayoutDesc, Prim, SPLIT_ENTRY_DWORDS, Subgroup,
    VERTEX_ENTRY_DWORDS, VertexUserData,
};
use crate::spec::Spec;
use crate::spirv::{SpvFunc, SpvModule, SpvType};
use crate::spirv_defs as spv;

pub(super) struct Named {
    pub id: u32,
    pub storage: u32,
    pub ty: u32,
}

pub(super) struct Stage<'a> {
    pub spv: &'a SpvModule,
    pub body: &'a SpvFunc,
    pub analysis: Analysis<'a>,
    pub outputs: Vec<Located>,
    instance_index: bool,
    draw_index: bool,
    view_index: bool,
}

impl<'a> Stage<'a> {
    pub(super) fn new(
        spv: &'a SpvModule,
        model: u32,
        name: &str,
        entry: &str,
        sgprs: &mut UserSgprs,
    ) -> Result<Self, CompileError> {
        let (_, body) = entry_point(spv, model, name, entry)?;
        let analysis = analyze(spv, reach(spv, body)?)?;
        let mut stage = Self {
            spv,
            body,
            analysis,
            outputs: Vec::new(),
            instance_index: false,
            draw_index: false,
            view_index: false,
        };
        let what = format!("{name} output");
        for Named { id, storage, ty } in stage.globals() {
            let dec = spv.decoration(id);
            sgprs.note_global(storage, dec)?;
            match (storage, dec.and_then(|d| d.builtin)) {
                (
                    spv::STORAGE_INPUT,
                    Some(spv::BUILTIN_INSTANCEINDEX | spv::BUILTIN_BASEINSTANCE),
                ) => stage.instance_index = true,
                (spv::STORAGE_INPUT, Some(spv::BUILTIN_DRAWINDEX)) => stage.draw_index = true,
                (spv::STORAGE_INPUT, Some(spv::BUILTIN_VIEWINDEX)) => stage.view_index = true,
                (spv::STORAGE_OUTPUT, None) => {
                    stage.outputs.append(&mut located(spv, &what, id, ty)?);
                }
                _ => {}
            }
        }
        stage.outputs.sort_by_key(|share| share.location);
        Ok(stage)
    }

    pub(super) fn globals(&self) -> Vec<Named> {
        let named = (self.spv.globals.iter().flatten())
            .filter(|g| self.analysis.referenced[g.id as usize])
            .filter_map(|g| match self.spv.ty(g.ptr_ty) {
                Some(&SpvType::Pointer { pointee, .. }) => Some(Named {
                    id: g.id,
                    storage: g.storage,
                    ty: pointee,
                }),
                _ => None,
            });
        named.collect()
    }

    fn fetched(&self) -> Result<Vec<Located>, CompileError> {
        let mut inputs = Vec::new();
        for Named { id, storage, ty } in self.globals() {
            let builtin = self.spv.decoration(id).and_then(|d| d.builtin);
            if storage == spv::STORAGE_INPUT && builtin.is_none() {
                inputs.append(&mut located(self.spv, "vertex input", id, ty)?);
            }
        }
        inputs.sort_by_key(|share| share.location);
        Ok(inputs)
    }
}

pub(super) struct Interface {
    pub user_data: VertexUserData,
    fetched: Vec<Located>,
    pub inputs: u32,
    split_inputs: u32,
    pub outputs: Vec<u8>,
    pub prim_param: Option<u8>,
    pub uses_instance_id: bool,
    pub last_prim_vgpr: u8,
}

impl Interface {
    pub(super) fn new(
        first: &Stage,
        last: &Stage,
        mut sgprs: UserSgprs,
        layout: &PipelineLayoutDesc,
        capture: &Capture,
        spec: &Spec,
        last_prim_vgpr: u8,
    ) -> Result<Self, CompileError> {
        let primitive_id = spec.primitive_id;
        let fetched = first.fetched()?;
        let inputs = (fetched.iter()).fold(0u32, |m, share| m | 1 << share.location);
        let mut outputs: Vec<u8> = last.outputs.iter().map(|share| share.location).collect();
        outputs.dedup();
        let has_inputs = inputs != 0;
        // A primitive's parameters come after its vertices', of which the card
        // takes there to be one at least (`radv_set_vs_output_param`).
        let after = if core::ptr::eq(first, last) { 1 } else { 0 };
        let prim_param = primitive_id.then(|| outputs.len().max(after) as u8);
        let uses_instance_id = first.instance_index || has_inputs;

        // SPI_SHADER_USER_DATA_GS_0..31, which the hardware loads into s8..s39.
        // The attribute ring's descriptor is four dwords and must be 4-aligned, so it goes first.
        let attr_ring = (!outputs.is_empty() || primitive_id).then(|| sgprs.take(4));
        let sets = sgprs.sets();
        let vertex_table = has_inputs.then(|| sgprs.take_va());
        let base_vertex = sgprs.take(1);
        let base_instance = uses_instance_id.then(|| sgprs.take(1));
        let draw_index = first.draw_index.then(|| sgprs.take(1));
        let view_index = (first.view_index || last.view_index).then(|| sgprs.take(1));
        let xfb = (!capture.dwords.is_empty()).then(|| sgprs.take_va());
        let push = sgprs.push(
            layout.push_bytes,
            first.analysis.push_indexed || last.analysis.push_indexed,
            MAX_GRAPHICS_USER_SGPRS,
            "vertex ",
            "SPI_SHADER_USER_DATA_GS",
        )?;
        let user_data = VertexUserData {
            attr_ring,
            sets,
            push,
            vertex_table,
            base_vertex,
            base_instance,
            draw_index,
            view_index,
            xfb,
            count: sgprs.next,
        };
        Ok(Self {
            user_data,
            fetched,
            inputs,
            split_inputs: spec.split_inputs & inputs,
            outputs,
            prim_param,
            uses_instance_id,
            last_prim_vgpr,
        })
    }

    pub(super) fn function(&self) -> Function {
        // Hardware preloads s0..s7 + user_sgprs; v0..v3 (or v0..v4 with instance_id).
        let min_vgprs = if self.uses_instance_id { 5 } else { 4 };
        Function::new(8, 8 + u32::from(self.user_data.count), min_vgprs)
    }

    pub(super) fn lowered(
        self,
        func: Function,
        subgroup: Subgroup,
        gives: Option<Prim>,
        layered: bool,
        exports_size: bool,
    ) -> LoweredVertex {
        LoweredVertex {
            func,
            user_data: self.user_data,
            inputs: self.inputs,
            outputs: self.outputs,
            prim_param: self.prim_param,
            uses_instance_id: self.uses_instance_id,
            last_prim_vgpr: self.last_prim_vgpr,
            subgroup,
            gives,
            layered,
            exports_size,
        }
    }
}

pub fn lower_vertex(
    spv: &SpvModule,
    entry_name: &str,
    layout: &PipelineLayoutDesc,
    rows: u8,
    spec: &Spec,
) -> Result<LoweredVertex, CompileError> {
    let mut sgprs = UserSgprs::default();
    let vs = Stage::new(
        spv,
        spv::EXEC_MODEL_VERTEX,
        "vertex",
        entry_name,
        &mut sgprs,
    )?;
    let capture = Capture::parse(spv, vs.body.id, &vs.analysis.referenced)?;
    let face = Interface::new(
        &vs,
        &vs,
        sgprs,
        layout,
        &capture,
        spec,
        spec.primitive_id.into(),
    )?;
    let mut func = face.function();
    func.lds_bytes = capture.lds_bytes();

    let mut ctx = LowerCtx::new(
        spv,
        vs.body,
        layout,
        &mut func,
        vs.analysis,
        Vec::new(),
        rows,
    );
    let exports_size = ctx.lower_vertex_entry(&face, &vs.outputs, &capture)?;
    ctx.settle_phis();

    let verts = capture.subgroup_verts();
    let subgroup = Subgroup {
        verts_in: verts,
        prims_in: verts,
        verts_out: verts,
        invocations: 1,
        max_verts: 1,
        apart: false,
    };
    Ok(face.lowered(func, subgroup, None, false, exports_size))
}

#[derive(Clone, Copy)]
struct Ring {
    rsrc: Val,
    off: Val,
}

fn width_of(shares: &[Located]) -> u8 {
    let ends = shares.iter().map(|s| s.component + s.comps);
    ends.max().unwrap_or(1) as u8
}

struct VertexAttrRsrc {
    rsrcs: Vec<Val>,
    step: Val,
}

/// Bits of `Launch::merged` where the wave's counts begin.
pub(super) const VERTICES: u8 = 0;
pub(super) const PRIMITIVES: u8 = 8;

/// What the card launches a wave with: `gs_tg_info` in s2, `merged_wave_info`
/// in s3 and its place in the attribute ring in s5; in v0 a primitive's first
/// three vertices and its invocation, in v1 its id and in v2 its other three
/// vertices; in v3 and v4 a vertex's index and instance.
pub(super) struct Launch {
    pub group: Val,
    pub merged: Val,
    pub prim: [Option<Val>; 3],
    vertex: Val,
    instance: Option<Val>,
    ring: Option<Ring>,
    base_vertex: Val,
    base_instance: Option<Val>,
    attrs: Vec<VertexAttrRsrc>,
    pub all: Val,
    pub lane: Val,
}

impl LowerCtx<'_> {
    /// The index an attribute is fetched at (the spec's vertex input
    /// address calculation): the vertex's, or for one that steps per
    /// instance, the first instance's plus the instance's place in the
    /// draw divided by the binding's divisor, by the entry's `step` words.
    fn attribute_index(
        &mut self,
        blk: BlockId,
        step: Val,
        vertex: Val,
        iid: Val,
        base: Val,
    ) -> Val {
        let mut word = |k| self.func.emit(blk, ValInfo::S1, Op::Extract(step, k));
        let multiplier = word(0);
        let increment = word(1);
        let shift = word(2);
        let per_instance = word(3);
        let mut bin = |op, a, b| self.func.emit(blk, ValInfo::V1, Op::Bin(op, a, b));
        let n = bin(BinOp::Add, iid, increment);
        let q = bin(BinOp::MulHiU, n, multiplier);
        let q = bin(BinOp::Lshr, q, shift);
        let instance = bin(BinOp::Add, q, base);
        let zero = self.emit_const_s(blk, 0);
        let stepped = Op::Cmp(CmpOp::NeU32, per_instance, zero);
        let stepped = self.func.emit(blk, ValInfo::SCC, stepped);
        let all = self.emit_const_s(blk, u32::MAX);
        let lanes = Op::Select {
            cond: stepped,
            if_true: all,
            if_false: zero,
        };
        let lanes = self.func.emit(blk, self.func.vcc(), lanes);
        let pick = Op::Select {
            cond: lanes,
            if_false: vertex,
            if_true: instance,
        };
        self.func.emit(blk, ValInfo::V1, pick)
    }

    pub(super) fn launch(
        &mut self,
        entry: BlockId,
        face: &Interface,
    ) -> Result<Launch, CompileError> {
        self.entry_blk = entry;
        let ud = &face.user_data;
        let sys_s = |r| (ValInfo::S1, Op::SysSgpr(r));
        let sys_v = |r| (ValInfo::V1, Op::SysVgpr(r));
        let user = |idx, width| (ValInfo::sgpr(width), Op::UserSgpr { idx, width });
        macro_rules! take {
            ($of:expr) => {{
                let (info, op) = $of;
                self.func.emit(entry, info, op)
            }};
        }
        let group = take!(sys_s(2));
        let merged = take!(sys_s(3));
        let ring_off = ud.attr_ring.map(|_| take!(sys_s(5)));
        let prim = [0, 1, 2].map(|r| (r <= face.last_prim_vgpr).then(|| take!(sys_v(r))));
        let vertex = take!(sys_v(3));
        let instance = ud.base_instance.map(|_| take!(sys_v(4)));
        let ring = ring_off.zip(ud.attr_ring.map(|s| take!(user(s, 4))));
        let ring = ring.map(|(off, rsrc)| Ring { rsrc, off });
        self.emit_common_user_sgprs(entry, &ud.sets, ud.push);
        self.view_index = ud.view_index.map(|s| take!(user(s, 1)));
        let table = ud.vertex_table.map(|s| take!(user(s, 2)));
        let base_vertex = take!(user(ud.base_vertex, 1));
        let base_instance = ud.base_instance.map(|s| take!(user(s, 1)));
        let draw_index = ud.draw_index.map(|s| take!(user(s, 1)));
        let draw = [
            (spv::BUILTIN_BASEVERTEX, Some(base_vertex)),
            (spv::BUILTIN_BASEINSTANCE, base_instance),
            (spv::BUILTIN_DRAWINDEX, draw_index),
        ];
        self.vs_draw = (draw.into_iter())
            .filter_map(|(builtin, v)| Some((builtin, v?)))
            .collect();

        self.register_common_globals()?;

        // Each location's entry: its descriptor, then how it steps.
        let mut attrs = Vec::with_capacity(face.fetched.len());
        if let Some(table) = table {
            for shares in face.fetched.chunk_by(|a, b| a.location == b.location) {
                let location = shares[0].location;
                let bytes = 4 * match face.split_inputs {
                    0 => VERTEX_ENTRY_DWORDS,
                    _ => SPLIT_ENTRY_DWORDS,
                } as i32;
                let at = i32::from(location) * bytes;
                let base = Addr::Scalar {
                    base: table,
                    soffset: None,
                };
                let mut load = |offset| self.func.load(entry, base.dwords(offset, 4));
                let split = face.split_inputs >> location & 1 != 0;
                let rsrcs = if split { width_of(shares) } else { 1 };
                let rsrcs = (0..rsrcs.into()).map(|c| load(at + 16 * c)).collect();
                let step = load(at + bytes - 16);
                attrs.push(VertexAttrRsrc { rsrcs, step });
            }
        }

        // The wave's lanes are given by the counts, not by the exec it
        // launches with: on the card that is one lane (seen on navi 48), and a
        // compare under it would leave every other vertex unexported. So
        // exec holds every lane before the counts are compared, as mesa sets
        // it from the counts alone (`s_bfm_b64` into exec).
        let all = self.emit_const_s(entry, u32::MAX);
        self.func.emit_void(entry, Op::ExecSet(all));
        let lane = self.func.emit(entry, ValInfo::V1, Op::LaneId);
        Ok(Launch {
            group,
            merged,
            prim,
            vertex,
            instance,
            ring,
            base_vertex,
            base_instance,
            attrs,
            all,
            lane,
        })
    }

    pub(super) fn bits_of(&mut self, blk: BlockId, src: Val, offset: u8, width: u8) -> Val {
        let field = Op::BfeU32 { src, offset, width };
        self.func.emit(blk, ValInfo::S1, field)
    }

    pub(super) fn only_counted(&mut self, blk: BlockId, l: &Launch, of: u8) -> Val {
        let count = self.bits_of(blk, l.merged, of, 8);
        self.only_below(blk, l.lane, count)
    }

    pub(super) fn wave_of(&mut self, blk: BlockId, l: &Launch) -> Val {
        self.bits_of(blk, l.merged, 24, 4)
    }

    pub(super) fn place_of(&mut self, blk: BlockId, l: &Launch) -> Val {
        let wave = self.wave_of(blk, l);
        let place = Op::VLshlAddU32 {
            a: self.ensure_vgpr(blk, wave),
            shift: 5,
            b: l.lane,
        };
        self.func.emit(blk, ValInfo::V1, place)
    }

    pub(super) fn leave_with_any(&mut self, from: BlockId, on: BlockId, off: BlockId) {
        let past = Term::CondBranchExecZ {
            if_zero: off,
            if_nonzero: on,
        };
        self.leave(from, past);
    }

    pub(super) fn only_below(&mut self, blk: BlockId, index: Val, count: Val) -> Val {
        let below = Op::Cmp(CmpOp::LtU32, index, count);
        let below = self.func.emit(blk, self.func.vcc(), below);
        self.func
            .emit(blk, self.func.mask(), Op::ExecSaveAnd(below))
    }

    pub(super) fn vertex_body(
        &mut self,
        top: BlockId,
        l: &Launch,
        face: &Interface,
        outputs: &[Located],
        clips: usize,
    ) -> Result<(), CompileError> {
        let vtx_idx = self.func.emit(
            top,
            ValInfo::V1,
            Op::Bin(BinOp::Add, l.vertex, l.base_vertex),
        );
        self.vs_vertex_index = Some(vtx_idx);

        if let (Some(ri), Some(bi)) = (l.instance, l.base_instance) {
            let v = Op::Bin(BinOp::Add, ri, bi);
            self.vs_instance_index = Some(self.func.emit(top, ValInfo::V1, v));
        }

        let locations = face.fetched.chunk_by(|a, b| a.location == b.location);
        for (shares, VertexAttrRsrc { rsrcs, step }) in locations.zip(&l.attrs) {
            let width = width_of(shares);
            let idx = match (l.instance, l.base_instance) {
                (Some(iid), Some(base)) => self.attribute_index(top, *step, vtx_idx, iid, base),
                _ => vtx_idx,
            };
            let mut fetch = |rsrc, width| {
                let op = Op::BufferLoadFormat {
                    rsrc,
                    vindex: idx,
                    offset: 0,
                    width,
                };
                self.func.emit(top, ValInfo::vgpr(width), op)
            };
            let each = width / rsrcs.len() as u8;
            let loaded: Vec<Val> = rsrcs.iter().map(|&rsrc| fetch(rsrc, each)).collect();
            for share in shares {
                let comps = share.component..share.component + share.comps;
                let vals = match loaded[..] {
                    [whole] if width > 1 => comps
                        .map(|c| (self.func).emit(top, ValInfo::V1, Op::Extract(whole, c as u8)))
                        .collect(),
                    _ => loaded[comps].to_vec(),
                };
                if share.whole {
                    let input = Ptr::StageInput {
                        vals,
                        comp: None,
                        interp: None,
                    };
                    self.set_val(share.gid, LoweredVal::Ptr(input));
                    continue;
                }
                let slot = self.stage_var(top, share, None)?;
                for (c, v) in vals.into_iter().enumerate() {
                    self.write_var(top, slot, share.first + c, v);
                }
            }
        }

        self.declare_outputs(top, outputs, clips)?;
        self.declare_vars(top)?;
        self.sealed.insert(top);
        self.lower_body_after(top)
    }

    pub(super) fn declare_outputs(
        &mut self,
        top: BlockId,
        outputs: &[Located],
        clips: usize,
    ) -> Result<(), CompileError> {
        let after_geometry = self.geo.is_some();
        let mut keep = |builtin, comps, init| {
            let slot = self.alloc_local_var(top, ValInfo::V1, comps, Some(init));
            self.builtin_slots.insert(builtin, slot);
        };
        keep(spv::BUILTIN_POSITION, 4, 0);
        keep(spv::BUILTIN_POINTSIZE, 1, 1.0f32.to_bits());
        if clips > 0 {
            keep(spv::BUILTIN_CLIPDISTANCE, clips, 0);
        }
        if after_geometry {
            keep(spv::BUILTIN_LAYER, 1, 0);
            keep(spv::BUILTIN_PRIMITIVEID, 1, 0);
        }
        for share in outputs {
            self.stage_var(top, share, Some(0))?;
        }

        for gvar in self.spv.globals.iter().flatten() {
            let gid = gvar.id;
            if gvar.storage != spv::STORAGE_OUTPUT || self.val(gid).is_some() {
                continue;
            }
            let pointee = match self.spv.ty(gvar.ptr_ty) {
                Some(SpvType::Pointer { pointee, .. }) => *pointee,
                _ => continue,
            };
            if gvar.init.is_some() {
                return Err(CompileError::new(
                    "an initializer on a built-in vertex output is not lowered",
                ));
            }
            let builtin = self.spv.decoration(gid).and_then(|d| d.builtin);
            if let Some(&slot) = builtin.and_then(|b| self.builtin_slots.get(&b)) {
                self.set_val(
                    gid,
                    LoweredVal::Ptr(Ptr::LocalVar {
                        slot,
                        base: 0,
                        pointee_ty: pointee,
                    }),
                );
            } else if matches!(self.spv.ty(pointee), Some(SpvType::Struct { .. })) {
                self.set_val(
                    gid,
                    LoweredVal::Ptr(Ptr::OutputStruct { struct_ty: pointee }),
                );
            }
        }
        Ok(())
    }

    fn output_slot(&self, from: Source) -> Result<(usize, usize), CompileError> {
        match from {
            Source::Var { var, comp } => match self.val(var) {
                Some(&LoweredVal::Ptr(Ptr::LocalVar { slot, .. })) => Ok((slot, comp as usize)),
                _ => Err(CompileError::new(format!("output {var} has no location"))),
            },
            Source::Builtin { builtin, comp } => (self.builtin_slots.get(&builtin))
                .map(|&slot| (slot, comp as usize))
                .ok_or_else(|| CompileError::new(format!("built-in {builtin} is not kept"))),
        }
    }

    pub(super) fn keep_vertex(
        &mut self,
        blk: BlockId,
        kept: &Kept,
        at: Val,
    ) -> Result<(), CompileError> {
        let vals = (kept.dwords.iter())
            .map(|&(_, from)| self.output(blk, from))
            .collect::<Result<Vec<Val>, _>>()?;
        let at = self.shared_at(blk, at, kept.stride);
        for (&(offset, _), v) in kept.dwords.iter().zip(vals) {
            let data = self.ensure_vgpr(blk, v);
            self.func.store(blk, at.dwords(offset as i32, 1), data);
        }
        Ok(())
    }

    pub(super) fn take_vertex(
        &mut self,
        blk: BlockId,
        kept: &Kept,
        at: Val,
    ) -> Result<(), CompileError> {
        let at = self.shared_at(blk, at, kept.stride);
        for &(offset, from) in &kept.dwords {
            let (slot, comp) = self.output_slot(from)?;
            let v = self.func.load(blk, at.dwords(offset as i32, 1));
            self.write_var(blk, slot, comp, v);
        }
        Ok(())
    }

    pub(super) fn shared_at(&mut self, blk: BlockId, index: Val, stride: u32) -> Addr {
        let addr = self.scale_by_const(blk, index, stride);
        Addr::Shared { addr }
    }

    fn output(&mut self, blk: BlockId, from: Source) -> Result<Val, CompileError> {
        let (slot, comp) = self.output_slot(from)?;
        Ok(self.read_var(blk, slot, comp))
    }

    pub(super) fn export_position(
        &mut self,
        blk: BlockId,
        layered: bool,
        exports_size: bool,
    ) -> Result<(), CompileError> {
        let builtin = |builtin, comp| Source::Builtin { builtin, comp };
        let mut srcs = [None; 4];
        for (comp, src) in (0..).zip(&mut srcs) {
            *src = Some(self.output(blk, builtin(spv::BUILTIN_POSITION, comp))?);
        }
        let size = builtin(spv::BUILTIN_POINTSIZE, 0);
        let size = exports_size.then(|| self.output(blk, size)).transpose()?;
        let position = Op::Exp {
            dest: EXP_POS0,
            srcs,
            enabled_mask: 0xf,
            done: !layered && !exports_size,
        };
        self.func.emit_void(blk, position);
        if layered || exports_size {
            let layer = layered.then(|| self.output(blk, builtin(spv::BUILTIN_LAYER, 0)));
            let misc = Op::Exp {
                dest: EXP_POS0 + 1,
                srcs: [size, None, layer.transpose()?, None],
                enabled_mask: u8::from(exports_size) | u8::from(layered) << 2,
                done: true,
            };
            self.func.emit_void(blk, misc);
        }
        Ok(())
    }

    pub(super) fn store_vertex_params(
        &mut self,
        blk: BlockId,
        l: &Launch,
        outputs: &[Located],
        id: bool,
    ) -> Result<(), CompileError> {
        let mut params = Vec::new();
        for shares in outputs.chunk_by(|a, b| a.location == b.location) {
            let mut vec4 = [None; 4];
            for share in shares {
                for c in 0..share.comps {
                    let (var, comp) = (share.gid, (share.first + c) as u32);
                    vec4[share.component + c] = Some(self.output(blk, Source::Var { var, comp })?);
                }
            }
            params.push(vec4);
        }
        if id {
            let (builtin, comp) = (spv::BUILTIN_PRIMITIVEID, 0);
            let id = self.output(blk, Source::Builtin { builtin, comp })?;
            params.push([Some(id), None, None, None]);
        }
        self.store_params(blk, l, 0, &params);
        Ok(())
    }

    fn store_params(&mut self, blk: BlockId, l: &Launch, first: u8, params: &[[Option<Val>; 4]]) {
        let Some(ring) = l.ring.filter(|_| !params.is_empty()) else {
            return;
        };
        // `ac_nir_lower_intrinsics_to_args.c:312`: (gs_attr_offset & 0x7fff) << 9 (512B increments).
        let off = self.bits_of(blk, ring.off, 0, 15);
        let nine = self.emit_const_s(blk, 9);
        let soffset = self.bin(blk, ValInfo::S1, BinOp::Shl, off, nine);
        let vindex = self.place_of(blk, l);
        let zero = self.emit_const_s(blk, 0);
        let zero = self.ensure_vgpr(blk, zero);
        for (slot, vec4) in (u32::from(first)..).zip(params) {
            let vec4 = vec4.map(|v| v.map_or(zero, |v| self.ensure_vgpr(blk, v)));
            let data = Op::Combine(vec4.to_vec());
            let data = self.func.emit(blk, ValInfo::V4, data);
            let store = Op::BufferStoreFormat {
                rsrc: ring.rsrc,
                vindex,
                soffset,
                data,
                offset: slot * 16,
                coherent: true,
            };
            self.func.emit_void(blk, store);
        }
    }

    fn lower_vertex_entry(
        &mut self,
        face: &Interface,
        outputs: &[Located],
        cap: &Capture,
    ) -> Result<bool, CompileError> {
        let [entry, top, prim_check_blk, prim_blk, end_blk] =
            core::array::from_fn(|_| self.func.new_block());
        self.func.blocks[end_blk.0].term = Term::EndPgm;

        let l = self.launch(entry, face)?;
        let kept = cap.kept(SCRATCH);
        let feed = self.load_feed(entry, cap, face, &l, &kept);

        // Vertices first: lanes below the vertex count run the body and
        // export a position. The primitive export comes last, as mesa
        // orders it on gfx11 and later (`has_ngg_early_prim_export`); a
        // primitive exported first, with `done`, leaves the vertices'
        // positions unsent and nothing is rasterized. With
        // `PRIMGEN_PASSTHRU_NO_MSG` no `GS_ALLOC_REQ` message is sent.
        self.only_counted(entry, &l, VERTICES);
        self.sealed.insert(entry);

        self.vertex_body(top, &l, face, outputs, cap.clips())?;

        let prim = l.prim[0].ok_or_else(|| CompileError::new("a primitive's lane has no v0"))?;
        let after_es = match &feed {
            Some(feed) => self.capture(cap, feed, &l, prim, prim_check_blk)?,
            None => prim_check_blk,
        };
        self.leave_with_any(entry, top, after_es);

        let exit = self.exit_blk;
        let size = Source::Builtin {
            builtin: spv::BUILTIN_POINTSIZE,
            comp: 0,
        };
        let exports_size = self.local_vars[self.output_slot(size)?.0].written;
        self.export_position(exit, false, exports_size)?;
        if let Some(feed) = &feed {
            self.keep_vertex(exit, &kept, feed.tid)?;
        }
        self.store_vertex_params(exit, &l, outputs, false)?;
        self.leave(exit, Term::Branch(after_es));
        self.sealed.insert(prim_check_blk);

        self.func.emit_void(prim_check_blk, Op::ExecSet(l.all));
        self.only_counted(prim_check_blk, &l, PRIMITIVES);
        self.leave_with_any(prim_check_blk, prim_blk, end_blk);
        // Each primitive's id, where the pixel stage finds it: in the ring
        // as the vertices' parameters are, at the primitive's lane
        // (`emit_ngg_nogs_prim_id_store_per_prim_to_attr_ring`).
        if let Some((slot, id)) = face.prim_param.zip(l.prim[1]) {
            self.store_params(prim_blk, &l, slot, &[[Some(id), None, None, None]]);
        }
        self.export_primitive(prim_blk, prim);
        self.sealed.insert(prim_blk);
        self.sealed.insert(end_blk);
        self.finish_layout();
        Ok(exports_size)
    }

    pub(super) fn export_primitive(&mut self, blk: BlockId, prim: Val) {
        self.func.emit_void(
            blk,
            Op::Exp {
                dest: EXP_PRIM,
                srcs: [Some(prim), None, None, None],
                enabled_mask: 0x1,
                done: true,
            },
        );
        self.func.blocks[blk.0].term = Term::EndPgm;
    }
}
