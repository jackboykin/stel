//! A vertex and a geometry shader as one ngg program, whose waves meet between
//! three parts:
//!
//! - Lanes with a vertex run the vertex shader and leave its outputs in lds.
//! - Lanes with an invocation run the geometry shader. Each vertex emitted
//!   takes the next free place in lds, so vertices need no compaction. Each
//!   primitive goes to a place of its own, over a null one, so primitives
//!   stay in order.
//! - The first wave asks for export space, and each lane exports the vertex
//!   and the primitive at its place.
//!
//! mesa's is `ac_nir_lower_ngg_gs.c`.

use alloc::vec::Vec;

use super::stage::{UserSgprs, located};
use super::vertex::{Interface, Launch, Named, PRIMITIVES, Stage, VERTICES};
use super::xfb::{Capture, Feed, Kept, LDS_LIMIT, SCRATCH, SUBGROUP_LIMIT, Source, parts, stride};
use super::{AddrExpr, LowerCtx, LoweredVal, LoweredVertex, Mem, Ptr};
use crate::ir::{Addr, Bank, BinOp, BlockId, BufAtomic, CmpOp, Op, Term, UnOp, Val, ValInfo};
use crate::record::{CompileError, PipelineLayoutDesc, Prim, Subgroup};
use crate::spec::Spec;
use crate::spirv::{Lay, SpvModule, SpvType};
use crate::spirv_defs as spv;

const MOST_OUT: u32 = 256;
const LANES: u32 = 32;
const WAVES: u32 = MOST_OUT / LANES;
const PRIM_COUNTS_AT: u32 = SCRATCH;
const NULL_PRIM: u32 = 1 << 31;
const VERTEX_BITS: u8 = 9;

#[derive(Clone, Copy)]
struct Shape {
    verts_in: u32,
    prim: Prim,
    invocations: u32,
    max_verts: u32,
}

impl Shape {
    fn parse(spv: &SpvModule, entry: u32) -> Result<Self, CompileError> {
        let mode = |mode| spv.exec_mode(entry, mode);
        let first = |of: &[(u32, u32)]| of.iter().find(|m| mode(m.0).is_some()).map(|m| m.1);
        let verts_in = first(&[
            (spv::EXEC_MODE_INPUTPOINTS, 1),
            (spv::EXEC_MODE_INPUTLINES, 2),
            (spv::EXEC_MODE_TRIANGLES, 3),
            (spv::EXEC_MODE_INPUTLINESADJACENCY, 4),
            (spv::EXEC_MODE_INPUTTRIANGLESADJACENCY, 6),
        ]);
        let prim = first(&[
            (spv::EXEC_MODE_OUTPUTPOINTS, 1),
            (spv::EXEC_MODE_OUTPUTLINESTRIP, 2),
            (spv::EXEC_MODE_OUTPUTTRIANGLESTRIP, 3),
        ]);
        let missing = || CompileError::new("a geometry shader names no primitive in or out");
        let shape = Self {
            verts_in: verts_in.ok_or_else(missing)?,
            prim: match prim.ok_or_else(missing)? {
                1 => Prim::Point,
                2 => Prim::Line,
                _ => Prim::Triangle,
            },
            invocations: mode(spv::EXEC_MODE_INVOCATIONS).unwrap_or(1).max(1),
            max_verts: mode(spv::EXEC_MODE_OUTPUTVERTICES).unwrap_or(0).max(1),
        };
        if shape.max_verts > MOST_OUT || shape.invocations > LANES {
            return Err(CompileError::new(
                "a geometry shader past the card's limits",
            ));
        }
        Ok(shape)
    }
}

struct Plan {
    shape: Shape,
    subgroup: Subgroup,
    taken: Taken,
    kept: Kept,
    prims_at: u32,
    bytes: u32,
}

impl Plan {
    fn new(shape: Shape, taken: Taken, given: Kept, captures: bool) -> Result<Self, CompileError> {
        let counts = if captures {
            PRIM_COUNTS_AT / 4 + WAVES + 1
        } else {
            0
        };
        let prims_at = 4 * (counts + 1);
        let filled = |prims_in: u32, invocations: u32| {
            let verts_in = (prims_in * shape.verts_in)
                .min(SUBGROUP_LIMIT)
                .max(shape.verts_in);
            let verts_out = prims_in * invocations * shape.max_verts;
            let lanes = verts_in.max(verts_out).next_multiple_of(LANES);
            let verts_at = prims_at + 4 * lanes;
            let out_at = verts_at + verts_in * taken.kept.stride;
            let bytes = out_at + verts_out * given.stride;
            let subgroup = Subgroup {
                verts_in,
                prims_in,
                verts_out,
                invocations: shape.invocations,
                max_verts: shape.max_verts,
                apart: invocations < shape.invocations,
            };
            let fits = verts_out <= MOST_OUT && bytes <= LDS_LIMIT;
            fits.then_some((subgroup, [verts_at, out_at, bytes]))
        };
        let whole = (1..=SUBGROUP_LIMIT)
            .rev()
            .find_map(|p| filled(p, shape.invocations));
        let (subgroup, [verts_at, out_at, bytes]) = whole
            .or_else(|| filled(1, 1))
            .ok_or_else(|| CompileError::new("a geometry shader's vertices do not fit in lds"))?;
        Ok(Self {
            shape,
            subgroup,
            taken: taken.moved(verts_at),
            kept: given.moved(out_at),
            prims_at,
            bytes,
        })
    }

    /// The word that counts the vertices emitted.
    fn counter(&self) -> u32 {
        self.prims_at - 4
    }
}

pub(super) struct Geo {
    plan: Plan,
    pub invocation: Val,
    verts: Vec<Val>,
    own_prims: Val,
    emitted: usize,
    strip: usize,
    last: [usize; 2],
}

struct Read {
    id: u32,
    ty: u32,
    at: u32,
}

#[derive(Default)]
struct Taken {
    vars: Vec<Read>,
    kept: Kept,
}

impl Taken {
    fn moved(mut self, by: u32) -> Self {
        self.kept = self.kept.moved(by);
        self.vars.iter_mut().for_each(|var| var.at += by);
        self
    }

    fn new(vs: &Stage, gs: &Stage) -> Result<Self, CompileError> {
        let spv = gs.spv;
        let mut taken = Self::default();
        let mut bytes = 0;
        for Named { id, storage, ty } in gs.globals() {
            let (spv::STORAGE_INPUT, Some(&SpvType::Array { elem, .. })) = (storage, spv.ty(ty))
            else {
                continue;
            };
            let builtin = |b: Option<u32>, comp| {
                let builtin =
                    b.filter(|b| matches!(*b, spv::BUILTIN_POSITION | spv::BUILTIN_POINTSIZE))?;
                Some(Source::Builtin { builtin, comp })
            };
            let mut from: Vec<Option<Source>> = Vec::new();
            for share in located(spv, "geometry input", id, elem)? {
                let at = share.component..share.component + share.comps;
                from.extend(at.map(|c| {
                    let gives = vs.outputs.iter().find(|o| {
                        let comps = o.component..o.component + o.comps;
                        o.location == share.location && comps.contains(&c)
                    })?;
                    Some(Source::Var {
                        var: gives.gid,
                        comp: (gives.first + c - gives.component) as u32,
                    })
                }));
            }
            if from.is_empty() {
                for part in parts(spv, id, elem) {
                    let b = part.dec.and_then(|d| d.builtin);
                    from.extend((0..spv.components(part.ty)? as u32).map(|c| builtin(b, c)));
                }
            }
            taken.vars.push(Read {
                id,
                ty: elem,
                at: bytes,
            });
            for from in from {
                taken.kept.dwords.extend(from.map(|from| (bytes, from)));
                bytes += 4;
            }
        }
        taken.kept.stride = stride(bytes);
        Ok(taken)
    }
}

fn given(gs: &Stage, cap: &Capture, layered: bool, id: bool) -> Vec<Source> {
    let builtin = |builtin, comp| Source::Builtin { builtin, comp };
    let mut out: Vec<Source> = (0..4).map(|c| builtin(spv::BUILTIN_POSITION, c)).collect();
    out.extend(layered.then(|| builtin(spv::BUILTIN_LAYER, 0)));
    out.extend(id.then(|| builtin(spv::BUILTIN_PRIMITIVEID, 0)));
    for share in &gs.outputs {
        let comps = share.first..share.first + share.comps;
        out.extend(comps.map(|comp| Source::Var {
            var: share.gid,
            comp: comp as u32,
        }));
    }
    for d in &cap.dwords {
        if !out.contains(&d.from) {
            out.push(d.from);
        }
    }
    out
}

pub fn lower_geometry(
    [(vs, vs_entry), (gs, gs_entry)]: [(&SpvModule, &str); 2],
    layout: &PipelineLayoutDesc,
    rows: u8,
    spec: &Spec,
) -> Result<LoweredVertex, CompileError> {
    let primitive_id = spec.primitive_id;
    let mut sgprs = UserSgprs::default();
    let vs = Stage::new(vs, spv::EXEC_MODEL_VERTEX, "vertex", vs_entry, &mut sgprs)?;
    let model = spv::EXEC_MODEL_GEOMETRY;
    let gs = Stage::new(gs, model, "geometry", gs_entry, &mut sgprs)?;
    let shape = Shape::parse(gs.spv, gs.body.id)?;
    let cap = Capture::parse(gs.spv, gs.body.id, &gs.analysis.referenced)?;
    let names = |storage, builtin| {
        gs.globals().iter().any(|g| {
            let dec = gs.spv.decoration(g.id);
            g.storage == storage && dec.and_then(|d| d.builtin) == Some(builtin)
        })
    };
    let layered = names(spv::STORAGE_OUTPUT, spv::BUILTIN_LAYER);
    let last_prim_vgpr = if shape.verts_in > 3 {
        2
    } else {
        names(spv::STORAGE_INPUT, spv::BUILTIN_PRIMITIVEID).into()
    };

    let face = Interface::new(&vs, &gs, sgprs, layout, &cap, spec, last_prim_vgpr)?;
    let given = Kept::packed(0, given(&gs, &cap, layered, primitive_id));
    let captures = !cap.dwords.is_empty();
    let plan = Plan::new(shape, Taken::new(&vs, &gs)?, given, captures)?;
    let subgroup = plan.subgroup;
    let mut func = face.function();
    func.lds_bytes = plan.bytes;

    let (vs_outputs, gs_outputs) = (&vs.outputs, &gs.outputs);
    let mut ctx = LowerCtx::new(
        vs.spv,
        vs.body,
        layout,
        &mut func,
        vs.analysis,
        Vec::new(),
        rows,
    );

    let [entry, top] = core::array::from_fn(|_| ctx.func.new_block());
    let l = ctx.launch(entry, &face)?;
    ctx.clear_lds(entry, &l, &plan);
    let feed = ctx.load_feed(entry, &cap, &face, &l, &plan.kept);
    ctx.only_counted(entry, &l, VERTICES);
    ctx.sealed.insert(entry);

    ctx.vertex_body(top, &l, &face, vs_outputs, 0)?;
    let meet = ctx.follow(entry, top);
    let exit = ctx.exit_blk;
    let place = ctx.place_of(exit, &l);
    ctx.keep_vertex(exit, &plan.taken.kept, place)?;
    ctx.leave(exit, Term::Branch(meet));

    ctx.func.emit_void(meet, Op::ExecSet(l.all));
    ctx.func.emit_void(meet, Op::Barrier { meet: true });
    ctx.only_counted(meet, &l, PRIMITIVES);

    let top = ctx.func.new_block();
    ctx.place(top);
    ctx.turn_to(gs.spv, gs.body, gs.analysis);
    ctx.geometry_inputs(top, &l, plan)?;
    ctx.declare_outputs(top, gs_outputs, cap.clips())?;
    ctx.declare_vars(top)?;
    ctx.sealed.insert(top);
    ctx.lower_body_after(top)?;
    let done = ctx.follow(meet, top);
    let exit = ctx.exit_blk;
    ctx.leave(exit, Term::Branch(done));
    let plan = match ctx.geo.take() {
        Some(geo) => geo.plan,
        None => return Err(CompileError::new("the geometry shader went missing")),
    };

    ctx.func.emit_void(done, Op::ExecSet(l.all));
    ctx.func.emit_void(done, Op::Barrier { meet: true });
    let count = match feed {
        Some(mut feed) => {
            let prim = ctx.count_prims(done, &l, &plan, &mut feed)?;
            let count = ctx.func.new_block();
            ctx.place(count);
            let head = ctx.capture(&cap, &feed, &l, prim, count)?;
            ctx.leave(done, Term::Branch(head));
            ctx.sealed.insert(count);
            ctx.func.emit_void(count, Op::ExecSet(l.all));
            count
        }
        None => done,
    };
    ctx.export(count, &l, &plan, |ctx, blk| {
        // `shaderTessellationAndGeometryPointSize` is not offered.
        ctx.export_position(blk, layered, false)?;
        ctx.store_vertex_params(blk, &l, gs_outputs, primitive_id)
    })?;
    ctx.finish_layout();
    ctx.settle_phis();

    Ok(face.lowered(func, subgroup, Some(shape.prim), layered, false))
}

impl LowerCtx<'_> {
    fn follow(&mut self, from: BlockId, top: BlockId) -> BlockId {
        let next = self.func.new_block();
        self.place(next);
        self.leave_with_any(from, top, next);
        self.sealed.insert(next);
        next
    }

    fn clear_lds(&mut self, blk: BlockId, l: &Launch, plan: &Plan) {
        let place = self.place_of(blk, l);
        let own = self.shared_at(blk, place, 4);
        let null = self.emit_const_v(blk, NULL_PRIM);
        self.func
            .store(blk, own.dwords(plan.prims_at as i32, 1), null);
        let words = self.emit_const_s(blk, plan.prims_at / 4);
        let saved = self.only_below(blk, place, words);
        let zero = self.emit_const_v(blk, 0);
        self.func.store(blk, own.dwords(0, 1), zero);
        self.func.emit_void(blk, Op::ExecSet(saved));
    }

    fn geometry_inputs(
        &mut self,
        top: BlockId,
        l: &Launch,
        plan: Plan,
    ) -> Result<(), CompileError> {
        let missing = || CompileError::new("a primitive's lane lacks a vgpr");
        let first = l.prim[0].ok_or_else(missing)?;
        let field = |src, offset, width| Op::BfeU32 { src, offset, width };
        let mut verts = Vec::new();
        for k in 0..plan.shape.verts_in as u8 {
            let packed = if k < 3 { Some(first) } else { l.prim[2] };
            let which = field(packed.ok_or_else(missing)?, k % 3 * VERTEX_BITS, 8);
            let which = self.func.emit(top, ValInfo::V1, which);
            verts.push(self.scale_by_const(top, which, plan.taken.kept.stride));
        }
        let invocation = self.func.emit(top, ValInfo::V1, field(first, 27, 5));
        self.primitive_id = l.prim[1];
        let place = self.place_of(top, l);
        let own_prims = self.scale_by_const(top, place, 4 * plan.shape.max_verts);

        let [emitted, strip, older, newer] =
            core::array::from_fn(|_| self.alloc_local_var(top, ValInfo::V1, 1, None));
        for count in [emitted, strip] {
            let none = self.emit_const_v(top, 0);
            self.write_var(top, count, 0, none);
        }
        self.register_common_globals()?;
        for &Read { id, ty, at } in &plan.taken.vars {
            self.set_val(id, LoweredVal::Ptr(Ptr::PerVertex { ty, at }));
        }
        self.geo = Some(Geo {
            plan,
            invocation,
            verts,
            own_prims,
            emitted,
            strip,
            last: [older, newer],
        });
        Ok(())
    }

    pub(super) fn vertex_in(
        &mut self,
        blk: BlockId,
        which: Result<u32, Val>,
        ty: u32,
        at: u32,
    ) -> Result<Ptr, CompileError> {
        let verts = self.geo.as_ref().map(|g| g.verts.clone());
        let verts = verts.unwrap_or_default();
        let val = match which {
            Ok(k) => *(verts.get(k as usize))
                .ok_or_else(|| CompileError::new("a vertex past the primitive's last"))?,
            Err(k) => self.pick(blk, &verts, k)?,
        };
        Ok(Ptr::Mem {
            mem: Mem::Workgroup,
            offset: AddrExpr::Dyn {
                val,
                offset: at,
                align: 4,
            },
            pointee_ty: ty,
            lay: Lay::default(),
        })
    }

    fn count_up(&mut self, blk: BlockId, var: usize, from: Val) {
        let next = match self.consts.get(&from) {
            Some(&k) => self.emit_const_v(blk, k + 1),
            None => {
                let one = self.emit_const_s(blk, 1);
                self.bin(blk, ValInfo::V1, BinOp::Add, from, one)
            }
        };
        self.write_var(blk, var, 0, next);
    }

    fn only_where(
        &mut self,
        blk: BlockId,
        count: Val,
        cmp: CmpOp,
        k: u32,
        f: impl FnOnce(&mut Self) -> Result<(), CompileError>,
    ) -> Result<(), CompileError> {
        if let Some(&n) = self.consts.get(&count) {
            let holds = match cmp {
                CmpOp::LtU32 => n < k,
                _ => n >= k,
            };
            return if holds { f(self) } else { Ok(()) };
        }
        let k = self.emit_const_s(blk, k);
        let lanes = self.met(blk, cmp, count, k);
        let saved = (self.func).emit(blk, self.func.mask(), Op::ExecSaveAnd(lanes));
        f(self)?;
        self.func.emit_void(blk, Op::ExecSet(saved));
        Ok(())
    }

    pub(super) fn emit_vertex(&mut self, blk: BlockId) -> Result<(), CompileError> {
        let Some(geo) = self.geo.take() else {
            return Err(CompileError::new(
                "a vertex emitted outside a geometry shader",
            ));
        };
        let emitted = self.read_var(blk, geo.emitted, 0);
        let most = geo.plan.shape.max_verts;
        self.only_where(blk, emitted, CmpOp::LtU32, most, |ctx| {
            ctx.emit_one(blk, &geo, emitted)
        })?;
        self.count_up(blk, geo.emitted, emitted);
        let strip = self.read_var(blk, geo.strip, 0);
        self.count_up(blk, geo.strip, strip);
        self.geo = Some(geo);
        Ok(())
    }

    fn emit_one(&mut self, blk: BlockId, geo: &Geo, emitted: Val) -> Result<(), CompileError> {
        const V: ValInfo = ValInfo::V1;
        let vaddr = self.emit_const_v(blk, 0);
        let data = self.emit_const_v(blk, 1);
        let next = Op::DsAtomic {
            op: BufAtomic::AddU32,
            vaddr,
            data,
            offset: geo.plan.counter() as u16,
        };
        let new = self.func.emit(blk, V, next);
        self.keep_vertex(blk, &geo.plan.kept, new)?;

        let strip = self.read_var(blk, geo.strip, 0);
        let [older, newer] = geo.last.map(|var| self.read_var(blk, var, 0));
        self.write_var(blk, geo.last[0], 0, newer);
        self.write_var(blk, geo.last[1], 0, new);
        let completes = geo.plan.shape.prim as u32 - 1;
        self.only_where(blk, strip, CmpOp::GeU32, completes, |ctx| {
            let verts = match geo.plan.shape.prim {
                Prim::Point => Vec::from([new]),
                Prim::Line => Vec::from([newer, new]),
                // Odd triangles are turned about to wind as even ones do.
                Prim::Triangle => {
                    let [second, third] = match ctx.consts.get(&strip) {
                        Some(&n) if n % 2 == 0 => [newer, new],
                        Some(_) => [new, newer],
                        None => {
                            let one = ctx.emit_const_s(blk, 1);
                            let odd = ctx.bin(blk, V, BinOp::And, strip, one);
                            let odd = ctx.met(blk, CmpOp::EqU32, odd, one);
                            [(new, newer), (newer, new)].map(|(a, b)| ctx.select(blk, V, odd, a, b))
                        }
                    };
                    Vec::from([older, second, third])
                }
            };
            let mut packed = verts[0];
            for (k, &v) in (1..).zip(&verts[1..]) {
                let by = ctx.emit_const_s(blk, k * u32::from(VERTEX_BITS));
                let v = ctx.bin(blk, V, BinOp::Shl, v, by);
                packed = ctx.bin(blk, V, BinOp::Or, packed, v);
            }
            let (addr, past) = match ctx.consts.get(&emitted) {
                Some(&n) => (geo.own_prims, 4 * n),
                None => {
                    let two = ctx.emit_const_s(blk, 2);
                    let past = ctx.bin(blk, V, BinOp::Shl, emitted, two);
                    (ctx.bin(blk, V, BinOp::Add, geo.own_prims, past), 0)
                }
            };
            let to = Addr::Shared { addr }.dwords((geo.plan.prims_at + past) as i32, 1);
            ctx.func.store(blk, to, packed);
            Ok(())
        })
    }

    pub(super) fn end_primitive(&mut self, blk: BlockId) -> Result<(), CompileError> {
        let strip = self.geo.as_ref().map(|g| g.strip);
        let strip = strip
            .ok_or_else(|| CompileError::new("a primitive ended outside a geometry shader"))?;
        let none = self.emit_const_v(blk, 0);
        self.write_var(blk, strip, 0, none);
        Ok(())
    }

    /// Each wave adds its count to the words of the waves after it, and to a
    /// last word that comes to the whole.
    fn count_prims(
        &mut self,
        blk: BlockId,
        l: &Launch,
        plan: &Plan,
        feed: &mut Feed,
    ) -> Result<Val, CompileError> {
        const V: ValInfo = ValInfo::V1;
        let own = self.shared_at(blk, feed.tid, 4);
        let prim = self.func.load(blk, own.dwords(plan.prims_at as i32, 1));
        let zero = self.emit_const_s(blk, 0);
        let live = self.met(blk, CmpOp::GeI32, prim, zero);
        let lanes = self.lanes_of(blk, live);
        let count = self.un(blk, ValInfo::S1, UnOp::BitCount, lanes);
        let under = self.lane_mask(blk, spv::BUILTIN_SUBGROUPLTMASK)?[0];
        let under = self.bin(blk, V, BinOp::And, under, lanes);
        let under = self.un(blk, V, UnOp::BitCount, under);

        let wave = self.wave_of(blk, l);
        let words = self.emit_const_s(blk, WAVES + 1);
        self.only_below(blk, l.lane, words);
        let later = self.met(blk, CmpOp::GtU32, l.lane, wave);
        self.func
            .emit(blk, self.func.mask(), Op::ExecSaveAnd(later));
        let vaddr = self.scale_by_const(blk, l.lane, 4);
        let data = self.ensure_vgpr(blk, count);
        let add = Op::DsAtomic {
            op: BufAtomic::AddU32,
            vaddr,
            data,
            offset: PRIM_COUNTS_AT as u16,
        };
        self.func.emit(blk, V, add);
        self.func.emit_void(blk, Op::ExecSet(l.all));
        self.func.emit_void(blk, Op::Barrier { meet: true });

        let wave = self.ensure_vgpr(blk, wave);
        let own = self.shared_at(blk, wave, 4);
        let before = self.func.load(blk, own.dwords(PRIM_COUNTS_AT as i32, 1));
        let place = self.bin(blk, V, BinOp::Add, before, under);
        let live = self.met(blk, CmpOp::GeI32, prim, zero);
        let none = self.emit_const_s(blk, u32::MAX);
        feed.place = self.select(blk, V, live, place, none);
        feed.prims = self.shared_word(blk, PRIM_COUNTS_AT + 4 * WAVES);
        Ok(prim)
    }

    fn shared_word(&mut self, blk: BlockId, at: u32) -> Val {
        let addr = self.emit_const_v(blk, 0);
        let word = Addr::Shared { addr }.dwords(at as i32, 1);
        let word = self.func.load(blk, word);
        self.ensure_bank(blk, word, Bank::Sgpr)
    }

    fn export(
        &mut self,
        blk: BlockId,
        l: &Launch,
        plan: &Plan,
        vertex: impl FnOnce(&mut Self, BlockId) -> Result<(), CompileError>,
    ) -> Result<(), CompileError> {
        const S: ValInfo = ValInfo::S1;
        let [ask, give, verts, prims, prim, end] = core::array::from_fn(|_| {
            let b = self.func.new_block();
            self.place(b);
            b
        });
        self.func.blocks[end.0].term = Term::EndPgm;
        let made = self.shared_word(blk, plan.counter());
        // A subgroup that gives no vertex hangs unless it gives no primitive.
        let most = self.bits_of(blk, l.group, 12, 9);
        let zero = self.emit_const_s(blk, 0);
        let any = Op::Cmp(CmpOp::NeU32, made, zero);
        let any = self.func.emit(blk, ValInfo::SCC, any);
        let most = self.func.emit(
            blk,
            S,
            Op::Select {
                cond: any,
                if_true: most,
                if_false: zero,
            },
        );
        let wave = self.wave_of(blk, l);
        let first = Op::Cmp(CmpOp::EqU32, wave, zero);
        let cond = self.func.emit(blk, ValInfo::SCC, first);
        let asks = Term::CondBranchScc {
            cond,
            if_true: ask,
            if_false: give,
        };
        self.leave(blk, asks);

        let twelve = self.emit_const_s(ask, 12);
        let counts = self.bin(ask, S, BinOp::Shl, most, twelve);
        let counts = self.bin(ask, S, BinOp::Or, counts, made);
        self.func.emit_void(ask, Op::AllocExports(counts));
        self.leave(ask, Term::Branch(give));

        let place = self.place_of(give, l);
        self.only_below(give, place, made);
        self.leave_with_any(give, verts, prims);
        self.take_vertex(verts, &plan.kept, place)?;
        vertex(self, verts)?;
        self.leave(verts, Term::Branch(prims));

        self.func.emit_void(prims, Op::ExecSet(l.all));
        self.only_below(prims, place, most);
        self.leave_with_any(prims, prim, end);
        let own = self.shared_at(prim, place, 4);
        let packed = self.func.load(prim, own.dwords(plan.prims_at as i32, 1));
        self.export_primitive(prim, packed);
        self.sealed.extend([ask, give, verts, prims, prim, end]);
        Ok(())
    }
}
