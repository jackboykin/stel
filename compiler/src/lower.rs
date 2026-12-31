use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::vec::Vec;
use alloc::{format, vec};

use crate::ir::{Bank, BinOp, BlockId, CmpOp, Function, Op, UnOp, Val, ValInfo};
use crate::record::{
    CompileError, ComputeUserData, MAX_SETS, PipelineLayoutDesc, PixelUserData, Prim, PsInput,
    Subgroup, VertexUserData,
};
use crate::spirv::{Constant, Lay, SpvBlock, SpvConst, SpvFunc, SpvInst, SpvModule, SpvType};
use crate::spirv_defs as spv;
use crate::structure::{self, Body};

mod arith;
mod coop;
mod divergence;
mod double;
mod flow;
mod geometry;
mod glsl;
mod image;
mod int64;
pub(crate) mod laneless;
mod matrix;
mod memory;
mod pixel;
mod soft;
mod ssa;
mod stage;
mod subgroup;
mod vertex;
mod xfb;

pub use geometry::lower_geometry;
pub use pixel::lower_pixel;
pub use stage::lower_compute;
pub use vertex::lower_vertex;

#[derive(Debug, Clone)]
enum LoweredVal {
    Scalar(Val),
    Vec(Vec<Val>),
    Ptr(Ptr),
    /// An address in memory an access chain made: its two dwords, low
    /// first, and what the chain passed on its way.
    Addr([Val; 2], Passed),
}

/// What the members an access chain passed say of where it arrives. An
/// address read from memory or made of a number has passed nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Passed {
    coherent: bool,
    readonly: bool,
    lay: Lay,
}

/// A pixel input's attribute as `v_interp` takes it, a value per component,
/// so that it can be interpolated again by other weights.
#[derive(Debug, Clone)]
struct Interpolant {
    params: Vec<Val>,
    perspective: bool,
}

#[derive(Debug, Clone)]
enum Ptr {
    Mem {
        mem: Mem,
        offset: AddrExpr,
        pointee_ty: u32,
        lay: Lay,
    },
    Bindings {
        storage: u32,
        set: u32,
        binding: u32,
        elem_ty: u32,
        coherent: bool,
        readonly: bool,
    },
    Image {
        rsrc: Val,
        sampler: Option<Val>,
        dim: u8,
        arrayed: bool,
        coherent: bool,
    },
    Sampler(Val),
    Texel(image::Texel),
    /// An input attachment, read at the fragment, by its 8-SGPR descriptor.
    Subpass {
        rsrc: Val,
        ms: bool,
    },
    /// A view of a buffer as texels, by its 4-SGPR descriptor.
    TexelBuffer {
        rsrc: Val,
        coherent: bool,
    },
    LocalVar {
        slot: usize,
        base: usize,
        pointee_ty: u32,
    },
    /// Into an element of a local array that is chosen as the shader runs:
    /// `count` elements `stride` components apart, the first at `base`.
    LocalElem {
        slot: usize,
        base: usize,
        stride: usize,
        count: usize,
        idx: Val,
        pointee_ty: u32,
    },
    Builtin {
        builtin: u32,
        comp: Option<usize>,
    },
    StageInput {
        vals: Vec<Val>,
        comp: Option<usize>,
        interp: Option<Interpolant>,
    },
    PerVertex {
        ty: u32,
        at: u32,
    },
    OutputStruct {
        struct_ty: u32,
    },
    /// Into a constant table: element `idx`, and within it the value of
    /// type `ty` that starts at component `first`.
    ConstArray {
        elems: Vec<Vec<u32>>,
        idx: Option<Val>,
        first: usize,
        ty: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Slot {
    set: u32,
    binding: u32,
    elem: Elem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Elem {
    At(u32),
    Chosen(BlockId, Val),
}

#[derive(Debug, Clone, Copy)]
enum Mem {
    Buffer {
        rsrc: Val,
        coherent: bool,
        readonly: bool,
    },
    Global {
        base: [Val; 2],
        coherent: bool,
        readonly: bool,
        align: u32,
    },
    PushConst,
    Workgroup,
}

impl Ptr {
    fn make_coherent(&mut self) {
        if let Ptr::Mem {
            mem: Mem::Buffer { coherent, .. } | Mem::Global { coherent, .. },
            ..
        } = self
        {
            *coherent = true;
        }
    }

    fn make_readonly(&mut self) {
        if let Ptr::Mem {
            mem: Mem::Buffer { readonly, .. } | Mem::Global { readonly, .. },
            ..
        } = self
        {
            *readonly = true;
        }
    }

    fn set_align(&mut self, a: u32) {
        if let Ptr::Mem {
            mem: Mem::Global { align, .. },
            ..
        } = self
        {
            *align = a;
        }
    }
}

pub struct LoweredCompute {
    pub func: Function,
    pub user_data: ComputeUserData,
}

pub struct LoweredVertex {
    pub func: Function,
    pub user_data: VertexUserData,
    pub inputs: u32,
    pub outputs: Vec<u8>,
    pub prim_param: Option<u8>,
    pub uses_instance_id: bool,
    pub subgroup: Subgroup,
    pub gives: Option<Prim>,
    pub layered: bool,
    pub exports_size: bool,
    pub last_prim_vgpr: u8,
}

pub struct LoweredPixel {
    pub func: Function,
    pub user_data: PixelUserData,
    pub spi_ps_input_ena: u32,
    pub inputs: Vec<PsInput>,
    pub outputs_written: u8,
    pub dual_src_written: bool,
    pub writes_depth: bool,
    pub writes_mask: bool,
    pub z_vgpr: u8,
    pub can_discard: bool,
    pub early_fragment_tests: bool,
    pub writes_memory: bool,
    pub per_sample: bool,
}

#[derive(Debug, Clone)]
enum AddrExpr {
    Const(u32),
    Dyn { val: Val, offset: u32, align: u32 },
}

impl AddrExpr {
    fn aligned(&self, need: u32) -> bool {
        match *self {
            AddrExpr::Const(c) => c.is_multiple_of(need),
            AddrExpr::Dyn { offset, align, .. } => {
                offset.is_multiple_of(need) && align.is_multiple_of(need)
            }
        }
    }
}

impl LoweredVal {
    fn as_scalar(&self) -> Result<Val, CompileError> {
        match self {
            Self::Scalar(v) => Ok(*v),
            Self::Vec(vs) if vs.len() == 1 => Ok(vs[0]),
            _ => Err(CompileError::new("expected scalar lowered value")),
        }
    }

    fn first(&self) -> Result<Val, CompileError> {
        let first = self.as_components()?.first().copied();
        first.ok_or_else(|| CompileError::new("a value of no dwords where one is read"))
    }

    fn from_components(c: Vec<Val>) -> Self {
        match c[..] {
            [v] => Self::Scalar(v),
            _ => Self::Vec(c),
        }
    }

    /// The value's dwords, as what is only a number. An address that must
    /// be read coherently or by its member's layout is more than that, and
    /// is refused: what it passed would be lost without a word.
    fn as_components(&self) -> Result<Vec<Val>, CompileError> {
        match self {
            Self::Scalar(v) => Ok(vec![*v]),
            Self::Vec(vs) => Ok(vs.clone()),
            Self::Ptr(_) => Err(CompileError::new("expected data value, found pointer")),
            Self::Addr(at, passed) if (passed.coherent, passed.lay) == (false, Lay::default()) => {
                Ok(at.to_vec())
            }
            Self::Addr(..) => Err(CompileError::new(
                "an address into a coherent or laid-out member is used as a number",
            )),
        }
    }

    /// The value as an address in memory, with what its chain passed.
    fn as_address(&self) -> Option<([Val; 2], Passed)> {
        match *self {
            Self::Addr(at, passed) => Some((at, passed)),
            Self::Vec(ref vs) => <[Val; 2]>::try_from(&vs[..])
                .ok()
                .map(|at| (at, Passed::default())),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct LocalVarInfo {
    info: ValInfo,
    rows: Option<Rows>,
    scratch: Option<u32>,
    written: bool,
}

#[derive(Clone, Copy)]
struct Rows {
    first: u8,
    parts: usize,
    groups: usize,
}

impl Rows {
    fn row(self, part: usize, group: usize) -> u8 {
        self.first + (part + self.parts * group) as u8
    }
}

const UNFOLDED: usize = 1 << 20;

fn reach<'a>(spv: &'a SpvModule, entry: &'a SpvFunc) -> Result<Vec<&'a SpvFunc>, CompileError> {
    #[derive(Clone, Copy, PartialEq)]
    struct Laid {
        insts: usize,
        deep: usize,
    }
    #[derive(Clone, Copy, PartialEq)]
    enum Seen {
        No,
        Within,
        Done(Laid),
    }
    struct Walk<'a, 'w> {
        spv: &'a SpvModule,
        seen: &'w mut [Seen],
        out: &'w mut Vec<&'a SpvFunc>,
    }
    fn walk<'a>(w: &mut Walk<'a, '_>, f: &'a SpvFunc, under: usize) -> Result<Laid, CompileError> {
        let most = crate::structure::NESTING;
        let too_deep = || CompileError::new(format!("calls nest deeper than {most}"));
        if under > most {
            return Err(too_deep());
        }
        w.seen[f.id as usize] = Seen::Within;
        w.out.push(f);
        let mut laid = Laid {
            insts: f.blocks.iter().map(|b| b.insts.len()).sum(),
            deep: 0,
        };
        let calls = (f.blocks.iter())
            .flat_map(|b| &b.insts)
            .filter(|i| i.opcode == spv::OPFUNCTIONCALL);
        for call in calls {
            let callee = (call.operands.first())
                .and_then(|&c| w.spv.function(c))
                .ok_or_else(|| CompileError::new("a call of what is no function"))?;
            if callee.params.len() + 1 != call.operands.len() {
                return Err(CompileError::new(format!(
                    "a call hands {} values to a function that takes {}",
                    call.operands.len() - 1,
                    callee.params.len()
                )));
            }
            let within = match w.seen[callee.id as usize] {
                Seen::No => walk(w, callee, under + 1)?,
                Seen::Within => return Err(CompileError::new("a function reaches itself")),
                Seen::Done(laid) => laid,
            };
            laid = Laid {
                insts: laid.insts.saturating_add(within.insts),
                deep: laid.deep.max(within.deep + 1),
            };
        }
        if laid.deep > most {
            return Err(too_deep());
        }
        if laid.insts > UNFOLDED {
            return Err(CompileError::new("calls unfold into too many instructions"));
        }
        w.seen[f.id as usize] = Seen::Done(laid);
        Ok(laid)
    }
    let mut out = Vec::new();
    let mut all = Walk {
        spv,
        seen: &mut vec![Seen::No; spv.id_count],
        out: &mut out,
    };
    walk(&mut all, entry, 0)?;
    Ok(out)
}

fn insts<'a>(funcs: &[&'a SpvFunc]) -> impl Iterator<Item = &'a SpvInst> {
    (funcs.iter())
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.insts)
}

/// The ids a stage must lower: those its functions name, and each output
/// with an initializer, which leaves the stage with it whether or not any
/// function names it.
fn collect_referenced_ids(spv: &SpvModule, funcs: &[&SpvFunc]) -> Vec<bool> {
    let mut set = vec![false; spv.id_count];
    for inst in insts(funcs) {
        inst.visit_id_operands(|op| {
            if let Some(slot) = set.get_mut(op as usize) {
                *slot = true;
            }
        });
    }
    for g in spv.globals.iter().flatten() {
        if g.storage == spv::STORAGE_OUTPUT && g.init.is_some() {
            set[g.id as usize] = true;
        }
    }
    set
}

struct Analysis<'a> {
    funcs: Vec<&'a SpvFunc>,
    blocks: Vec<Option<&'a SpvBlock>>,
    trees: Vec<Option<Rc<Body>>>,
    types: Vec<Option<u32>>,
    referenced: Vec<bool>,
    push_indexed: bool,
    div: divergence::Divergence,
}

impl<'a> Analysis<'a> {
    fn insts(&self, label: u32) -> Result<&'a [SpvInst], CompileError> {
        (self.blocks.get(label as usize).copied().flatten())
            .map(|b| b.insts.as_slice())
            .ok_or_else(|| CompileError::new(format!("label {label} names no block")))
    }

    fn tree(&self, f: u32) -> Result<Rc<Body>, CompileError> {
        (self.trees.get(f as usize).cloned().flatten())
            .ok_or_else(|| CompileError::new(format!("function {f} has no body")))
    }
}

#[inline]
fn need_op(ops: &[u32], idx: usize, what: &str) -> Result<u32, CompileError> {
    ops.get(idx)
        .copied()
        .ok_or_else(|| CompileError::new(format!("{what}: missing operand {idx}")))
}

fn name(op: u16) -> &'static str {
    crate::spirv_operands::op_shape(op).map_or("an instruction not in the grammar", |s| s.name)
}

fn unsupported(op: u16) -> CompileError {
    CompileError::new(format!("{} is not lowered", name(op)))
}

#[inline]
fn need_result(inst: &SpvInst, what: &str) -> Result<u32, CompileError> {
    inst.result
        .ok_or_else(|| CompileError::new(format!("{what}: missing result id")))
}

#[inline]
fn need_ty(inst: &SpvInst, what: &str) -> Result<u32, CompileError> {
    inst.ty
        .ok_or_else(|| CompileError::new(format!("{what}: missing result type")))
}

fn result_types<'f>(funcs: impl Iterator<Item = &'f SpvFunc>, id_count: usize) -> Vec<Option<u32>> {
    let mut types = vec![None; id_count];
    for f in funcs {
        let made = f.blocks.iter().flat_map(|b| &b.insts);
        let made = made.filter_map(|i| i.result.zip(i.ty));
        for (id, ty) in f.params.iter().map(|p| (p.id, p.ty)).chain(made) {
            if let Some(slot) = types.get_mut(id as usize) {
                *slot = Some(ty);
            }
        }
    }
    types
}

fn analyze<'a>(spv: &'a SpvModule, funcs: Vec<&'a SpvFunc>) -> Result<Analysis<'a>, CompileError> {
    let mut blocks = vec![None; spv.id_count];
    let types = result_types(funcs.iter().copied(), spv.id_count);
    for b in funcs.iter().flat_map(|f| &f.blocks) {
        if let Some(slot) = blocks.get_mut(b.label as usize) {
            *slot = Some(b);
        }
    }
    let bits = |id: u32| {
        let ty = types
            .get(id as usize)
            .copied()
            .flatten()
            .or_else(|| spv.constant(id).map(|c| c.ty))?;
        match spv.ty(ty) {
            Some(SpvType::Int { bits, .. }) => Some(*bits),
            _ => None,
        }
    };
    let known = |id: u32| spv.const_u32(id);
    let mut trees = vec![None; spv.id_count];
    let mut constructs = 0;
    for f in &funcs {
        let tree = structure::build(f, spv.id_count, &bits, &mut constructs)?;
        trees[f.id as usize] = Some(Rc::new(tree));
    }
    let div = divergence::analyze(spv, &funcs, &blocks, &trees);
    let referenced = collect_referenced_ids(spv, &funcs);
    let into_push = |i: &&SpvInst| {
        let chain = matches!(i.opcode, spv::OPACCESSCHAIN | spv::OPINBOUNDSACCESSCHAIN);
        let storage = match i.ty.and_then(|ty| spv.ty(ty)) {
            Some(&SpvType::Pointer { storage, .. }) => Some(storage),
            _ => None,
        };
        chain && storage == Some(spv::STORAGE_PUSHCONSTANT)
    };
    let push_indexed = (insts(&funcs).filter(into_push))
        .any(|i| i.operands.iter().skip(1).any(|&k| known(k).is_none()));
    Ok(Analysis {
        funcs,
        blocks,
        trees,
        types,
        referenced,
        push_indexed,
        div,
    })
}

/// How a scalar rests in its dwords.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    Whole,
    Narrow(u32),
    Fp8 { bf8: bool },
    Half,
    Double,
}

#[derive(Clone, Copy, Default)]
pub(super) struct RestMode {
    pub toward_zero: bool,
    pub sat_float8: bool,
}

fn moves(op: u16) -> bool {
    matches!(
        op,
        spv::OPLOAD
            | spv::OPSTORE
            | spv::OPCOPYOBJECT
            | spv::OPCOPYLOGICAL
            | spv::OPCOMPOSITECONSTRUCT
            | spv::OPCOMPOSITEEXTRACT
            | spv::OPCOMPOSITEINSERT
            | spv::OPVECTORSHUFFLE
            | spv::OPVECTOREXTRACTDYNAMIC
            | spv::OPVECTORINSERTDYNAMIC
            | spv::OPSELECT
            | spv::OPUNDEF
            | spv::OPPHI
            | spv::OPBITCAST
            | spv::OPUCONVERT
            | spv::OPSCONVERT
            | spv::OPGROUPNONUNIFORMBROADCAST
            | spv::OPGROUPNONUNIFORMBROADCASTFIRST
            | spv::OPGROUPNONUNIFORMSHUFFLE
            | spv::OPGROUPNONUNIFORMSHUFFLEXOR
            | spv::OPGROUPNONUNIFORMSHUFFLEUP
            | spv::OPGROUPNONUNIFORMSHUFFLEDOWN
            | spv::OPSDOT
            | spv::OPUDOT
            | spv::OPSUDOT
            | spv::OPSDOTACCSAT
            | spv::OPUDOTACCSAT
            | spv::OPSUDOTACCSAT
            | spv::OPCOOPERATIVEMATRIXLOADKHR
            | spv::OPCOOPERATIVEMATRIXSTOREKHR
            | spv::OPCOOPERATIVEMATRIXMULADDKHR
    )
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct VarDefKey {
    block: BlockId,
    slot: usize,
    comp: usize,
}

#[derive(Clone, Copy)]
struct IncompletePhi {
    dst: Val,
    slot: usize,
    comp: usize,
}

struct LowerCtx<'a> {
    spv: &'a SpvModule,
    spv_fn: &'a SpvFunc,
    layout: &'a PipelineLayoutDesc,
    func: &'a mut Function,
    analysis: Analysis<'a>,
    lds_offsets: Vec<Option<u32>>,
    entry_blk: BlockId,
    exit_blk: BlockId,
    vals: Vec<Option<LoweredVal>>,
    set_va_sgprs: [Option<Val>; MAX_SETS],
    push_inline_sgprs: Vec<Val>,
    push_indirect_va: Option<Val>,
    grid_size_sgpr: Option<Val>,
    descriptors: BTreeMap<(Slot, u32), Val>,
    local_id_packed: Option<Val>,
    workgroup_id_vals: [Option<Val>; 3],
    vs_vertex_index: Option<Val>,
    primitive_id: Option<Val>,
    ps_point_coord: Option<[Val; 2]>,
    vs_instance_index: Option<Val>,
    vs_draw: BTreeMap<u32, Val>,
    builtin_slots: BTreeMap<u32, usize>,
    geo: Option<geometry::Geo>,
    ps_frag_coord: Option<[Val; 4]>,
    ps_front_face: Option<Val>,
    /// Each set of barycentric weights, by its `SPI_PS_INPUT_ENA` bit.
    ps_ij: [Option<(Val, Val)>; 7],
    /// The rasterizer's sample locations, packed as it takes them.
    ps_sample_locs: Option<[Val; 2]>,
    ps_ancillary: Option<Val>,
    ps_coverage: Option<Val>,
    ps_iter_mask: Option<Val>,
    view_index: Option<Val>,
    /// The pixel stage runs in whole quads (`ExecWqm` at entry), so quad
    /// neighbours' values exist for implicit derivatives.
    whole_quads: bool,
    /// The covered lanes at pixel entry before `ExecWqm`, when the shader
    /// writes memory; helper lanes are masked out around each write.
    live_lanes: Option<Val>,
    /// Helper lanes run, and the shader writes memory or asks which they
    /// are: `live_lanes` is kept.
    mask_helpers: bool,
    /// Per lane, whether it is a helper by now: one the primitive does not
    /// cover, or one that has demoted itself. Kept by a shader in whole
    /// quads that demotes or asks; in any other a demoted lane has nothing
    /// left to run for, and is killed.
    helper: Option<usize>,
    /// The rows held so far, where arrays every lane agrees on live in rows
    /// and not in registers.
    rows: Option<u8>,
    most_rows: u8,
    local_vars: Vec<LocalVarInfo>,
    /// Per `(block, slot, comp)` current SSA value (Braun et al. SSA construction).
    var_defs: BTreeMap<VarDefKey, Val>,
    incomplete_phis: BTreeMap<BlockId, Vec<IncompletePhi>>,
    replaced: BTreeMap<Val, Val>,
    sealed: BTreeSet<BlockId>,
    /// Linear predecessors: the branches the program takes.
    ir_preds: BTreeMap<BlockId, Vec<BlockId>>,
    /// Logical predecessors: the edges lanes take (see `flow`).
    lpreds: BTreeMap<BlockId, Vec<BlockId>>,
    placed: Vec<BlockId>,
    layout_base: usize,
    joins: Vec<flow::Join>,
    ret: flow::Ret,
    frames: Vec<flow::Frame>,
    /// Where the program goes once every lane of the current region has left.
    /// (block, whether it sets exec outright rather than ORing into it).
    resume: Vec<(BlockId, bool)>,
    loop_joins: BTreeMap<usize, flow::LoopJoins>,
    switch_exits: BTreeMap<usize, usize>,
    bank_log: Vec<usize>,
    consts: BTreeMap<Val, u32>,
    tables: BTreeMap<Vec<u32>, u32>,
    phis_resolved: Vec<bool>,
    other: Option<soft::Other<'a>>,
}

impl<'a> LowerCtx<'a> {
    fn new(
        spv: &'a SpvModule,
        spv_fn: &'a SpvFunc,
        layout: &'a PipelineLayoutDesc,
        func: &'a mut Function,
        analysis: Analysis<'a>,
        lds_offsets: Vec<Option<u32>>,
        rows: u8,
    ) -> Self {
        let id_count = spv.id_count;
        Self {
            spv,
            spv_fn,
            layout,
            func,
            analysis,
            lds_offsets,
            entry_blk: BlockId(0),
            exit_blk: BlockId(0),
            vals: vec![None; id_count],
            set_va_sgprs: [None; MAX_SETS],
            push_inline_sgprs: Vec::new(),
            push_indirect_va: None,
            grid_size_sgpr: None,
            descriptors: BTreeMap::new(),
            local_id_packed: None,
            workgroup_id_vals: [None; 3],
            vs_vertex_index: None,
            primitive_id: None,
            ps_point_coord: None,
            vs_instance_index: None,
            vs_draw: BTreeMap::new(),
            builtin_slots: BTreeMap::new(),
            geo: None,
            ps_frag_coord: None,
            ps_front_face: None,
            ps_ij: [None; 7],
            ps_sample_locs: None,
            ps_ancillary: None,
            ps_coverage: None,
            ps_iter_mask: None,
            view_index: None,
            whole_quads: false,
            live_lanes: None,
            mask_helpers: false,
            helper: None,
            rows: (rows > 0).then_some(0),
            most_rows: rows,
            local_vars: Vec::new(),
            var_defs: BTreeMap::new(),
            incomplete_phis: BTreeMap::new(),
            replaced: BTreeMap::new(),
            sealed: BTreeSet::new(),
            ir_preds: BTreeMap::new(),
            lpreds: BTreeMap::new(),
            placed: Vec::new(),
            layout_base: 0,
            joins: Vec::new(),
            ret: flow::Ret::default(),
            frames: Vec::new(),
            resume: Vec::new(),
            loop_joins: BTreeMap::new(),
            switch_exits: BTreeMap::new(),
            bank_log: Vec::new(),
            consts: BTreeMap::new(),
            tables: BTreeMap::new(),
            phis_resolved: vec![false; id_count],
            other: None,
        }
    }

    /// Continues the same program with another module's entry point.
    fn turn_to(&mut self, spv: &'a SpvModule, spv_fn: &'a SpvFunc, analysis: Analysis<'a>) {
        self.spv = spv;
        self.spv_fn = spv_fn;
        self.analysis = analysis;
        self.vals = vec![None; spv.id_count];
        self.phis_resolved = vec![false; spv.id_count];
        self.other = None;
        self.builtin_slots.clear();
        self.joins.clear();
        self.ret = flow::Ret::default();
        self.frames.clear();
        self.resume.clear();
        self.loop_joins.clear();
        self.switch_exits.clear();
        self.bank_log.clear();
    }

    fn known(&self, id: u32) -> Option<u32> {
        let known = |v: &Val| self.consts.get(v).copied();
        match self.val(id) {
            None => self.spv.const_u32(id),
            Some(LoweredVal::Scalar(v)) => known(v),
            Some(LoweredVal::Vec(vs)) => match vs[..] {
                [v] => known(&v),
                [low, high] if self.is_int64_id(id) && known(&high) == Some(0) => known(&low),
                _ => None,
            },
            Some(LoweredVal::Ptr(_) | LoweredVal::Addr(..)) => None,
        }
    }

    fn val(&self, id: u32) -> Option<&LoweredVal> {
        self.vals.get(id as usize).and_then(Option::as_ref)
    }

    fn set_val(&mut self, id: u32, v: LoweredVal) {
        if let Some(slot) = self.vals.get_mut(id as usize) {
            *slot = Some(v);
        }
    }

    fn extract_const_array(&self, const_id: u32) -> Option<Vec<Vec<u32>>> {
        let c = self.spv.constant(const_id)?;
        let SpvConst::Composite(elem_ids) = &c.val else {
            return None;
        };
        if !matches!(self.spv.ty(c.ty), Some(SpvType::Array { .. })) {
            return None;
        }
        elem_ids.iter().map(|&e| self.spv.const_words(e)).collect()
    }

    fn add_ir_pred(&mut self, blk: BlockId, pred: BlockId) {
        let ps = self.ir_preds.entry(blk).or_default();
        if !ps.contains(&pred) {
            ps.push(pred);
        }
    }

    fn bank_of(&self, id: u32) -> Bank {
        if self.analysis.div.is_divergent(id) {
            Bank::Vgpr
        } else {
            Bank::Sgpr
        }
    }

    pub(super) fn ty_of(&self, id: u32) -> Result<u32, CompileError> {
        (self.analysis.types.get(id as usize).copied().flatten())
            .or_else(|| self.spv.constant(id).map(|c| c.ty))
            .or_else(|| self.spv.global(id).map(|g| g.ptr_ty))
            .ok_or_else(|| CompileError::new(format!("%{id} has no type")))
    }

    fn emit_const_s(&mut self, blk: BlockId, v: u32) -> Val {
        self.emit_const_wide(blk, 1, v)
    }

    fn emit_const_v(&mut self, blk: BlockId, v: u32) -> Val {
        let s = self.emit_const_s(blk, v);
        let copy = self.func.emit(blk, ValInfo::V1, Op::Copy(s));
        self.consts.insert(copy, v);
        copy
    }

    fn emit_const_lanes(&mut self, blk: BlockId, v: u32) -> Val {
        self.emit_const_wide(blk, self.func.wave.mask_dwords(), v)
    }

    fn emit_const_wide(&mut self, blk: BlockId, dwords: u8, v: u32) -> Val {
        let s = self.func.emit(blk, ValInfo::sgpr(dwords), Op::Const(v));
        self.consts.insert(s, v);
        s
    }

    /// Active lanes where `truth` holds; clears inactive bits that `Not` may have flipped.
    fn lanes_of(&mut self, blk: BlockId, truth: Val) -> Val {
        let lanes = self.func.emit(blk, self.func.mask(), Op::Copy(truth));
        let on = self.func.emit(blk, self.func.mask(), Op::ExecRead);
        self.func
            .emit(blk, self.func.mask(), Op::Bin(BinOp::And, lanes, on))
    }

    fn lane_words(&mut self, blk: BlockId, lanes: Val) -> Vec<Val> {
        match self.func.info(lanes).width {
            1 => vec![lanes],
            n => (0..n)
                .map(|k| self.func.emit(blk, ValInfo::S1, Op::Extract(lanes, k)))
                .collect(),
        }
    }

    fn ensure_vgpr(&mut self, blk: BlockId, v: Val) -> Val {
        match self.func.info(v).bank {
            Bank::Vgpr => v,
            Bank::Sgpr => self.func.emit(blk, ValInfo::V1, Op::Copy(v)),
            Bank::Scc => {
                let cond = self.remat_scc(blk, v).unwrap_or(v);
                let one = self.emit_const_s(blk, 1);
                let zero = self.emit_const_s(blk, 0);
                let s = self.func.emit(
                    blk,
                    ValInfo::S1,
                    Op::Select {
                        cond,
                        if_true: one,
                        if_false: zero,
                    },
                );
                self.func.emit(blk, ValInfo::V1, Op::Copy(s))
            }
            Bank::Vcc => {
                let one = self.emit_const_s(blk, 1);
                let zero = self.emit_const_s(blk, 0);
                let vz = self.func.emit(blk, ValInfo::V1, Op::Copy(zero));
                self.func.emit(
                    blk,
                    ValInfo::V1,
                    Op::Select {
                        cond: v,
                        if_false: vz,
                        if_true: one,
                    },
                )
            }
        }
    }

    fn ensure_bank(&mut self, blk: BlockId, v: Val, want: Bank) -> Val {
        let got = self.func.info(v).bank;
        if got == want {
            return v;
        }
        match want {
            Bank::Vgpr => self.ensure_vgpr(blk, v),
            Bank::Sgpr => match got {
                Bank::Scc => {
                    let cond = self.remat_scc(blk, v).unwrap_or(v);
                    let one = self.emit_const_s(blk, 1);
                    let zero = self.emit_const_s(blk, 0);
                    self.func.emit(
                        blk,
                        ValInfo::S1,
                        Op::Select {
                            cond,
                            if_true: one,
                            if_false: zero,
                        },
                    )
                }
                Bank::Vgpr => self.func.emit(blk, ValInfo::S1, Op::ReadFirstLane(v)),
                Bank::Vcc => {
                    let scc = self.ensure_bank(blk, v, Bank::Scc);
                    self.ensure_bank(blk, scc, Bank::Sgpr)
                }
                Bank::Sgpr => v,
            },
            Bank::Vcc => self.ensure_vcc(blk, v),
            Bank::Scc => match got {
                Bank::Vcc => {
                    let lanes = self.lanes_of(blk, v);
                    let zero = self.emit_const_lanes(blk, 0);
                    self.func
                        .emit(blk, ValInfo::SCC, Op::Cmp(CmpOp::NeU32, lanes, zero))
                }
                Bank::Sgpr | Bank::Vgpr | Bank::Scc => {
                    let s = self.ensure_bank(blk, v, Bank::Sgpr);
                    let zero = self.emit_const_s(blk, 0);
                    self.func
                        .emit(blk, ValInfo::SCC, Op::Cmp(CmpOp::NeU32, s, zero))
                }
            },
        }
    }

    fn ensure_vcc(&mut self, blk: BlockId, v: Val) -> Val {
        match self.func.info(v).bank {
            Bank::Vcc => v,
            Bank::Vgpr => {
                let zero = self.emit_const_s(blk, 0);
                self.func
                    .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::NeU32, v, zero))
            }
            Bank::Sgpr => {
                let vg = self.ensure_vgpr(blk, v);
                let zero = self.emit_const_s(blk, 0);
                self.func
                    .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::NeU32, vg, zero))
            }
            Bank::Scc => {
                let cond = self.remat_scc(blk, v).unwrap_or(v);
                let all = self.emit_const_lanes(blk, 0xffff_ffff);
                let zero = self.emit_const_lanes(blk, 0);
                self.func.emit(
                    blk,
                    self.func.vcc(),
                    Op::Select {
                        cond,
                        if_true: all,
                        if_false: zero,
                    },
                )
            }
        }
    }

    /// A scope or memory semantics operand `k`, which SPIR-V requires to be
    /// a constant.
    fn scope(&self, inst: &SpvInst, k: usize) -> Result<u32, CompileError> {
        let id = need_op(&inst.operands, k, "a scope")?;
        self.known(id)
            .ok_or_else(|| CompileError::new("a scope or memory semantics is not a constant"))
    }

    /// Whether a barrier's memory scope `k` reaches past the wave, which is
    /// the subgroup; a wave's own accesses are in order already.
    fn wider_than_a_wave(&self, inst: &SpvInst, k: usize) -> Result<bool, CompileError> {
        let scope = self.scope(inst, k)?;
        Ok(scope != spv::SCOPE_SUBGROUP && scope != spv::SCOPE_INVOCATION)
    }

    /// Whether an atomic operation releases what its invocation wrote before
    /// it to the others of its scope, and whether it acquires what they
    /// released: a memory barrier before it, and one after. The card
    /// completes a wave's accesses in no order of its own.
    fn ordering(&self, inst: &SpvInst) -> Result<(bool, bool), CompileError> {
        if !self.wider_than_a_wave(inst, 1)? {
            return Ok((false, false));
        }
        let unequal = inst.opcode == spv::OPATOMICCOMPAREEXCHANGE;
        let semantics = self.scope(inst, 2)? | if unequal { self.scope(inst, 3)? } else { 0 };
        let both = spv::MEM_SEMANTICS_ACQUIRERELEASE | spv::MEM_SEMANTICS_SEQUENTIALLYCONSISTENT;
        Ok((
            semantics & (spv::MEM_SEMANTICS_RELEASE | both) != 0,
            semantics & (spv::MEM_SEMANTICS_ACQUIRE | both) != 0,
        ))
    }

    fn get_val(&mut self, blk: BlockId, id: u32) -> Result<LoweredVal, CompileError> {
        if let Some(v) = self.val(id) {
            return Ok(v.clone());
        }
        if self.spv.constant(id).is_some() {
            return self.lower_const(blk, id);
        }
        Err(CompileError::new(format!("undefined spir-v id %{id}")))
    }

    fn lower_const(&mut self, blk: BlockId, id: u32) -> Result<LoweredVal, CompileError> {
        if let Some(Constant {
            ty,
            val: SpvConst::Undef,
        }) = self.spv.constant(id)
        {
            return self.undef(blk, *ty);
        }
        let words = (self.spv.const_words(id))
            .ok_or_else(|| CompileError::new(format!("constant %{id} is not of 32-bit scalars")))?;
        let vs = words.into_iter().map(|w| self.emit_const_s(blk, w));
        Ok(LoweredVal::from_components(vs.collect()))
    }

    fn undef(&mut self, blk: BlockId, ty: u32) -> Result<LoweredVal, CompileError> {
        let none = matches!(
            self.spv.ty(ty),
            Some(
                SpvType::Image { .. }
                    | SpvType::SampledImage { .. }
                    | SpvType::Sampler
                    | SpvType::RuntimeArray { .. }
            )
        );
        let n = if none { 0 } else { self.spv.components(ty)? };
        let vs = (0..n).map(|_| self.func.emit(blk, ValInfo::S1, Op::Undef));
        Ok(LoweredVal::from_components(vs.collect()))
    }

    fn is_divergent_bin(&self, a: Val, b: Val) -> bool {
        self.func.info(a).bank == Bank::Vgpr || self.func.info(b).bank == Bank::Vgpr
    }

    /// Run `f` with helper lanes masked out of exec, restoring exec after.
    pub(super) fn without_helpers<T>(&mut self, blk: BlockId, f: impl FnOnce(&mut Self) -> T) -> T {
        let Some(live) = self.live_lanes else {
            return f(self);
        };
        let saved = self.func.emit(blk, self.func.mask(), Op::ExecSaveAnd(live));
        self.leave_demoted(blk);
        let out = f(self);
        self.func.emit_void(blk, Op::ExecSet(saved));
        out
    }

    /// Take the lanes that have demoted themselves out of exec.
    pub(super) fn leave_demoted(&mut self, blk: BlockId) {
        if let Some(slot) = self.helper {
            let helper = self.read_var(blk, slot, 0);
            let helper = self.ensure_vcc(blk, helper);
            self.func.emit_void(blk, Op::ExecMaskOff(helper));
        }
    }

    /// Whether each lane is a helper by now.
    pub(super) fn is_helper(&mut self, blk: BlockId) -> Val {
        match self.helper {
            Some(slot) => {
                let helper = self.read_var(blk, slot, 0);
                self.ensure_vcc(blk, helper)
            }
            None => self.emit_const_s(blk, 0),
        }
    }

    fn narrow_scalar(&self, ty: u32) -> Option<SpvType> {
        let ty = match self.spv.ty(ty) {
            Some(&SpvType::Vector { elem, .. }) => elem,
            _ => ty,
        };
        match self.spv.ty(ty) {
            Some(&SpvType::Int {
                bits: bits @ (8 | 16),
                signed,
            }) => Some(SpvType::Int { bits, signed }),
            Some(&SpvType::Float {
                bits: bits @ (8 | 16),
                encoding,
            }) => Some(SpvType::Float { bits, encoding }),
            _ => None,
        }
    }

    fn component_bits(&self, ty: u32) -> u32 {
        match self.narrow_scalar(ty) {
            Some(SpvType::Int { bits, .. } | SpvType::Float { bits, .. }) => bits,
            _ => 32,
        }
    }

    /// The dword an index operand names an element or a lane by: its low
    /// one, and a narrow index extended as its type reads. An index in
    /// bounds is below 2^32, and robust access lets one out of them name
    /// any element of what it indexes.
    fn index(&mut self, blk: BlockId, id: u32) -> Result<Val, CompileError> {
        let comps = self.get_val(blk, id)?.as_components()?;
        let low = *comps
            .first()
            .ok_or_else(|| CompileError::new("an index of no dwords"))?;
        Ok(match self.narrow_scalar(self.ty_of(id)?) {
            Some(SpvType::Int { bits, signed }) => self.extend(blk, low, bits, signed),
            _ => low,
        })
    }

    fn held(&self, ty: u32, out: &mut Vec<Held>) {
        if self.spv.components(ty).is_ok() {
            self.held_each(ty, out);
        }
    }

    fn held_each(&self, ty: u32, out: &mut Vec<Held>) {
        let many = |n: u32, of: u32, out: &mut Vec<Held>| {
            let from = out.len();
            if n > 0 {
                self.held_each(of, out);
            }
            let one = from..out.len();
            let more = if one.is_empty() {
                0
            } else {
                n.saturating_sub(1)
            };
            (0..more).for_each(|_| out.extend_from_within(one.clone()));
        };
        match self.spv.ty(ty) {
            Some(&SpvType::Int { bits, .. }) if bits < 32 => out.push(Held::Narrow(bits)),
            Some(&SpvType::Float { bits: 8, encoding }) => out.push(Held::Fp8 {
                bf8: encoding == crate::spirv::FloatEncoding::E5M2,
            }),
            Some(SpvType::Float { bits: 16, .. }) => out.push(Held::Half),
            Some(SpvType::Float { bits: 64, .. }) => out.push(Held::Double),
            Some(&SpvType::Vector { elem, count }) => many(count, elem, out),
            Some(&SpvType::Matrix { column, count }) => many(count, column, out),
            Some(&SpvType::Array { elem, len_const }) => {
                many(self.spv.const_u32(len_const).unwrap_or(0), elem, out)
            }
            Some(SpvType::Struct { fields }) => fields.iter().for_each(|&f| self.held_each(f, out)),
            Some(&SpvType::CoopMatrix { elem, .. }) => {
                many(self.spv.wave.matrix_elems() as u32, elem, out)
            }
            _ => out.extend((0..self.spv.components(ty).unwrap_or(0)).map(|_| Held::Whole)),
        }
    }

    /// `inst`'s operands as it computes with them, and slots to put them back.
    /// A narrow integer rests in the low bits of a dword and a half in the low
    /// half: both are read widened, an integer by sign where `inst` reads it
    /// signed.
    fn widen_reads(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<Vec<(u32, Option<LoweredVal>)>, CompileError> {
        let signed = match inst.opcode {
            spv::OPCONVERTSTOF
            | spv::OPSDIV
            | spv::OPSREM
            | spv::OPSMOD
            | spv::OPSMULEXTENDED
            | spv::OPGROUPNONUNIFORMSMIN
            | spv::OPGROUPNONUNIFORMSMAX
            | spv::OPSHIFTRIGHTARITHMETIC
            | spv::OPSLESSTHAN
            | spv::OPSLESSTHANEQUAL
            | spv::OPSGREATERTHAN
            | spv::OPSGREATERTHANEQUAL => true,
            spv::OPEXTINST => matches!(
                inst.operands.get(1).copied(),
                Some(
                    spv::GLSL_STD_450_SABS
                        | spv::GLSL_STD_450_LDEXP
                        | spv::GLSL_STD_450_SSIGN
                        | spv::GLSL_STD_450_SMIN
                        | spv::GLSL_STD_450_SMAX
                        | spv::GLSL_STD_450_SCLAMP
                )
            ),
            _ => false,
        };
        let mut reads = Vec::new();
        inst.visit_id_operands(|id| reads.push(id));
        reads.sort_unstable();
        reads.dedup();
        let (mut held, mut how) = (Vec::new(), Vec::new());
        for id in reads {
            how.clear();
            if let Ok(ty) = self.ty_of(id) {
                self.held(ty, &mut how);
            }
            if how.iter().all(|&h| h == Held::Whole) {
                continue;
            }
            let mut rest = self.get_val(blk, id)?.as_components()?.into_iter();
            let wide = how.iter().map_while(|&h| {
                let x = rest.next()?;
                Some(match h {
                    Held::Whole => x,
                    Held::Narrow(bits) => self.extend(blk, x, bits, signed),
                    Held::Fp8 { bf8 } => {
                        let op = if bf8 {
                            UnOp::CvtF32Bf8
                        } else {
                            UnOp::CvtF32Fp8
                        };
                        self.un(blk, ValInfo::V1, op, x)
                    }
                    Held::Half => self.un(blk, ValInfo::V1, UnOp::CvtF32F16, x),
                    Held::Double => self.double(blk, x, rest.next()?),
                })
            });
            let wide = LoweredVal::from_components(wide.collect());
            held.push((id, self.val(id).cloned()));
            self.set_val(id, wide);
        }
        Ok(held)
    }

    pub(super) fn rest(
        &mut self,
        blk: BlockId,
        ty: u32,
        comps: Vec<Val>,
        mode: RestMode,
    ) -> Vec<Val> {
        let mut how = Vec::new();
        self.held(ty, &mut how);
        let how = how.into_iter().chain(core::iter::repeat(Held::Whole));
        let mut out = Vec::with_capacity(comps.len());
        for (x, h) in comps.into_iter().zip(how) {
            match h {
                Held::Whole | Held::Narrow(_) => out.push(x),
                Held::Fp8 { bf8 } => {
                    let x = if mode.sat_float8 {
                        let max = if bf8 { 57344.0_f32 } else { 448.0_f32 };
                        let lo = self.emit_const_s(blk, (-max).to_bits());
                        let hi = self.emit_const_s(blk, max.to_bits());
                        let clamped = self.bin(blk, ValInfo::V1, BinOp::MaxF, x, lo);
                        let clamped = self.bin(blk, ValInfo::V1, BinOp::MinF, clamped, hi);
                        let nan = self.met(blk, CmpOp::UnordNeF, x, x);
                        self.select(blk, ValInfo::V1, nan, x, clamped)
                    } else {
                        x
                    };
                    let op = if bf8 {
                        UnOp::CvtBf8F32
                    } else {
                        UnOp::CvtFp8F32
                    };
                    out.push(self.un(blk, ValInfo::V1, op, x));
                }
                Held::Half => {
                    let near = self.un(blk, ValInfo::V1, UnOp::CvtF16F32, x);
                    out.push(match mode.toward_zero {
                        true => self.half_toward_zero(blk, x, near),
                        false => near,
                    });
                }
                Held::Double => out.extend(self.dwords(blk, x)),
            }
        }
        out
    }

    fn rest_result(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let (Some(res), Some(ty)) = (inst.result, inst.ty) else {
            return Ok(());
        };
        let dec = self.spv.decoration(res);
        let toward_zero = match dec.and_then(|d| d.fp_rounding) {
            None | Some(spv::FP_ROUNDING_RTE) => false,
            Some(spv::FP_ROUNDING_RTZ) if self.float_bits(ty) == Some(16) => true,
            Some(mode) => {
                return Err(CompileError::new(format!(
                    "a float conversion rounding by mode {mode}"
                )));
            }
        };
        let sat_float8 = dec.is_some_and(|d| d.sat_float8);
        if let Some(LoweredVal::Scalar(_) | LoweredVal::Vec(_)) = self.val(res) {
            let comps = self.get_val(blk, res)?.as_components()?;
            let comps = self.rest(
                blk,
                ty,
                comps,
                RestMode {
                    toward_zero,
                    sat_float8,
                },
            );
            self.set_val(res, LoweredVal::from_components(comps));
        }
        Ok(())
    }

    fn lower_inst(&mut self, blk: BlockId, inst: &SpvInst) -> Result<BlockId, CompileError> {
        if moves(inst.opcode) {
            return self.lower_op(blk, inst);
        }
        let held = self.widen_reads(blk, inst)?;
        let out = self.lower_op(blk, inst);
        for (id, v) in held {
            self.vals[id as usize] = v;
        }
        let blk = out?;
        self.rest_result(blk, inst)?;
        Ok(blk)
    }

    fn lower_op(&mut self, blk: BlockId, inst: &SpvInst) -> Result<BlockId, CompileError> {
        let op = inst.opcode;
        match op {
            spv::OPUNDEF => {
                let ty = need_ty(inst, "OpUndef")?;
                let res = need_result(inst, "OpUndef")?;
                let v = self.undef(blk, ty)?;
                self.set_val(res, v);
            }
            spv::OPACCESSCHAIN
            | spv::OPINBOUNDSACCESSCHAIN
            | spv::OPPTRACCESSCHAIN
            | spv::OPINBOUNDSPTRACCESSCHAIN => {
                let res = need_result(inst, "OpAccessChain")?;
                let base_id = need_op(&inst.operands, 0, "OpAccessChain")?;
                let ptr_elem = matches!(op, spv::OPPTRACCESSCHAIN | spv::OPINBOUNDSPTRACCESSCHAIN);
                if self.is_phys_ptr_id(base_id) {
                    let indices = &inst.operands[1..];
                    let v = self.lower_phys_access_chain(blk, base_id, indices, ptr_elem)?;
                    self.set_val(res, v);
                } else {
                    let ptr = self.resolve_ptr(blk, base_id)?;
                    let indices = &inst.operands[1..];
                    let new_ptr = if ptr_elem {
                        self.lower_ptr_access_chain(blk, base_id, ptr, indices)?
                    } else {
                        self.lower_access_chain(blk, ptr, indices)?
                    };
                    self.set_val(res, LoweredVal::Ptr(new_ptr));
                }
            }
            spv::OPLOAD => {
                let res = need_result(inst, "OpLoad")?;
                let res_ty = need_ty(inst, "OpLoad")?;
                let ptr_id = need_op(&inst.operands, 0, "OpLoad")?;
                let mut ptr = self.resolve_ptr(blk, ptr_id)?;
                let mem_mask = inst.operands.get(1).copied().unwrap_or(0);
                if mem_mask
                    & (spv::MEM_ACCESS_VOLATILE
                        | spv::MEM_ACCESS_MAKEPOINTERVISIBLE
                        | spv::MEM_ACCESS_NONPRIVATEPOINTER)
                    != 0
                {
                    ptr.make_coherent();
                }
                if mem_mask & spv::MEM_ACCESS_ALIGNED != 0
                    && let Some(&align) = inst.operands.get(2)
                {
                    ptr.set_align(align);
                }
                let loaded = self.lower_load(blk, ptr, res_ty)?;
                self.set_val(res, loaded);
            }
            spv::OPSTORE => {
                let ptr_id = need_op(&inst.operands, 0, "OpStore")?;
                let val_id = need_op(&inst.operands, 1, "OpStore")?;
                let mut ptr = self.resolve_ptr(blk, ptr_id)?;
                let mem_mask = inst.operands.get(2).copied().unwrap_or(0);
                if mem_mask
                    & (spv::MEM_ACCESS_MAKEPOINTERAVAILABLE | spv::MEM_ACCESS_NONPRIVATEPOINTER)
                    != 0
                {
                    ptr.make_coherent();
                }
                if !matches!(ptr, Ptr::ConstArray { .. }) {
                    let val = self.get_val(blk, val_id)?;
                    self.lower_store(blk, ptr, val)?;
                }
            }
            spv::OPATOMICLOAD
            | spv::OPATOMICSTORE
            | spv::OPATOMICEXCHANGE
            | spv::OPATOMICCOMPAREEXCHANGE
            | spv::OPATOMICIINCREMENT
            | spv::OPATOMICIDECREMENT
            | spv::OPATOMICIADD
            | spv::OPATOMICISUB
            | spv::OPATOMICSMIN
            | spv::OPATOMICUMIN
            | spv::OPATOMICSMAX
            | spv::OPATOMICUMAX
            | spv::OPATOMICAND
            | spv::OPATOMICOR
            | spv::OPATOMICXOR => {
                if self.takes_long(inst) {
                    return Err(CompileError::new("an atomic operation on 64 bits"));
                }
                let (release, acquire) = self.ordering(inst)?;
                if release {
                    self.func.emit_void(blk, Op::Barrier { meet: false });
                }
                self.lower_atomic(blk, inst)?;
                if acquire {
                    self.func.emit_void(blk, Op::Barrier { meet: false });
                }
            }
            spv::OPIMAGETEXELPOINTER => self.texel_pointer(blk, inst)?,
            spv::OPIMAGEREAD
            | spv::OPIMAGEWRITE
            | spv::OPSAMPLEDIMAGE
            | spv::OPIMAGE
            | spv::OPIMAGESAMPLEIMPLICITLOD
            | spv::OPIMAGESAMPLEEXPLICITLOD
            | spv::OPIMAGESAMPLEPROJIMPLICITLOD
            | spv::OPIMAGESAMPLEPROJEXPLICITLOD
            | spv::OPIMAGESAMPLEDREFIMPLICITLOD
            | spv::OPIMAGESAMPLEDREFEXPLICITLOD
            | spv::OPIMAGESAMPLEPROJDREFIMPLICITLOD
            | spv::OPIMAGESAMPLEPROJDREFEXPLICITLOD
            | spv::OPIMAGEFETCH
            | spv::OPIMAGEGATHER
            | spv::OPIMAGEDREFGATHER
            | spv::OPIMAGEQUERYSIZELOD
            | spv::OPIMAGEQUERYSIZE
            | spv::OPIMAGEQUERYLOD
            | spv::OPIMAGEQUERYSAMPLES
            | spv::OPIMAGEQUERYLEVELS => self.lower_image(blk, inst)?,
            spv::OPDPDX
            | spv::OPDPDY
            | spv::OPFWIDTH
            | spv::OPDPDXFINE
            | spv::OPDPDYFINE
            | spv::OPFWIDTHFINE
            | spv::OPDPDXCOARSE
            | spv::OPDPDYCOARSE
            | spv::OPFWIDTHCOARSE => self.lower_derivative(blk, inst)?,
            spv::OPARRAYLENGTH => self.lower_array_length(blk, inst)?,
            // A lane that demotes runs on as a helper where its quad may
            // need it. Elsewhere it leaves exec here and joins nothing
            // after; the block goes on without it.
            spv::OPDEMOTETOHELPERINVOCATION => match self.helper {
                Some(slot) => {
                    let one = self.emit_const_s(blk, 1);
                    let one = self.ensure_vgpr(blk, one);
                    self.write_var(blk, slot, 0, one);
                }
                None => {
                    let cur = self.func.emit(blk, self.func.mask(), Op::ExecRead);
                    self.func.emit_void(blk, Op::ExecMaskOff(cur));
                }
            },
            spv::OPISHELPERINVOCATIONEXT => {
                let res = need_result(inst, "OpIsHelperInvocationEXT")?;
                let helper = self.is_helper(blk);
                self.set_val(res, LoweredVal::Scalar(helper));
            }
            spv::OPIADDCARRY | spv::OPISUBBORROW | spv::OPUMULEXTENDED | spv::OPSMULEXTENDED
                if !self.long(inst) =>
            {
                let res = need_result(inst, "a wide integer operation")?;
                let out = self.lower_wide(blk, op, &inst.operands)?;
                self.set_val(res, out);
            }
            spv::OPSDOT
            | spv::OPUDOT
            | spv::OPSUDOT
            | spv::OPSDOTACCSAT
            | spv::OPUDOTACCSAT
            | spv::OPSUDOTACCSAT => {
                let res = need_result(inst, "an integer dot product")?;
                if self.takes_long(inst) {
                    return Err(CompileError::new("an integer dot product of 64 bits"));
                }
                let out = self.lower_idot(blk, op, &inst.operands)?;
                self.set_val(res, out);
            }
            spv::OPTRANSPOSE
            | spv::OPMATRIXTIMESVECTOR
            | spv::OPVECTORTIMESMATRIX
            | spv::OPMATRIXTIMESMATRIX
            | spv::OPOUTERPRODUCT => {
                let res = need_result(inst, "a matrix operation")?;
                let out = self.lower_matrix(blk, inst)?;
                self.set_val(res, out);
            }
            spv::OPVECTORTIMESSCALAR | spv::OPMATRIXTIMESSCALAR => {
                let res = need_result(inst, "OpVectorTimesScalar")?;
                let vec_id = need_op(&inst.operands, 0, "OpVectorTimesScalar")?;
                let sc_id = need_op(&inst.operands, 1, "OpVectorTimesScalar")?;
                let vec = self.get_val(blk, vec_id)?.as_components()?;
                let sc = self.get_val(blk, sc_id)?.as_scalar()?;
                let mul = match self.spv.ty(self.ty_of(sc_id)?) {
                    Some(SpvType::Int { .. }) => BinOp::Mul,
                    _ => BinOp::MulF,
                };
                let out: Vec<Val> = vec
                    .into_iter()
                    .map(|v| self.bin(blk, ValInfo::V1, mul, v, sc))
                    .collect();
                self.set_val(res, LoweredVal::from_components(out));
            }
            spv::OPCOOPERATIVEMATRIXLOADKHR
            | spv::OPCOOPERATIVEMATRIXSTOREKHR
            | spv::OPCOOPERATIVEMATRIXMULADDKHR => self.lower_coop(blk, inst)?,
            spv::OPCOMPOSITECONSTRUCT => {
                let res = need_result(inst, "OpCompositeConstruct")?;
                let mut comps = Vec::new();
                for &oid in &inst.operands {
                    comps.extend(self.get_val(blk, oid)?.as_components()?);
                }
                if self
                    .spv
                    .coop(need_ty(inst, "OpCompositeConstruct")?)?
                    .is_some()
                {
                    comps = self.coop_filled(&comps)?;
                }
                self.set_val(res, LoweredVal::from_components(comps));
            }
            spv::OPCOMPOSITEEXTRACT => {
                let res = need_result(inst, "OpCompositeExtract")?;
                let src_id = need_op(&inst.operands, 0, "OpCompositeExtract")?;
                let (base, ty) = self.spv.part(self.ty_of(src_id)?, &inst.operands[1..])?;
                let comps = self.get_val(blk, src_id)?.as_components()?;
                let part = comps
                    .get(base..base + self.spv.components(ty)?)
                    .ok_or_else(|| CompileError::new("OpCompositeExtract index out of bounds"))?;
                self.set_val(res, LoweredVal::from_components(part.to_vec()));
            }
            spv::OPCOMPOSITEINSERT => {
                let res = need_result(inst, "OpCompositeInsert")?;
                let part_id = need_op(&inst.operands, 0, "OpCompositeInsert")?;
                let whole_id = need_op(&inst.operands, 1, "OpCompositeInsert")?;
                let whole_ty = need_ty(inst, "OpCompositeInsert")?;
                let (base, _) = self.spv.part(whole_ty, &inst.operands[2..])?;
                let part = self.get_val(blk, part_id)?.as_components()?;
                let mut comps = self.get_val(blk, whole_id)?.as_components()?;
                comps
                    .get_mut(base..base + part.len())
                    .ok_or_else(|| CompileError::new("OpCompositeInsert index out of bounds"))?
                    .copy_from_slice(&part);
                self.set_val(res, LoweredVal::from_components(comps));
            }
            spv::OPCOPYOBJECT | spv::OPCOPYLOGICAL => {
                let res = need_result(inst, "OpCopyObject")?;
                let v = self.get_val(blk, need_op(&inst.operands, 0, "OpCopyObject")?)?;
                self.set_val(res, v);
            }
            spv::OPCOPYMEMORY => {
                let to_id = need_op(&inst.operands, 0, "OpCopyMemory")?;
                let from_id = need_op(&inst.operands, 1, "OpCopyMemory")?;
                let Some(&SpvType::Pointer { pointee, .. }) = self.spv.ty(self.ty_of(to_id)?)
                else {
                    return Err(CompileError::new("OpCopyMemory to what is no pointer"));
                };
                let (to, from) = (
                    self.resolve_ptr(blk, to_id)?,
                    self.resolve_ptr(blk, from_id)?,
                );
                let v = self.lower_load(blk, from, pointee)?;
                self.lower_store(blk, to, v)?;
            }
            spv::OPVECTORSHUFFLE => {
                let res = need_result(inst, "OpVectorShuffle")?;
                let a_id = need_op(&inst.operands, 0, "OpVectorShuffle")?;
                let b_id = need_op(&inst.operands, 1, "OpVectorShuffle")?;
                let mut from = self.get_val(blk, a_id)?.as_components()?;
                from.extend(self.get_val(blk, b_id)?.as_components()?);
                let picked = &inst.operands[2..];
                let words = self
                    .spv
                    .components(need_ty(inst, "OpVectorShuffle")?)?
                    .checked_div(picked.len())
                    .ok_or_else(|| CompileError::new("OpVectorShuffle picks no component"))?;
                let mut out = Vec::with_capacity(picked.len() * words);
                for &idx in picked {
                    for word in idx as usize * words..(idx as usize + 1) * words {
                        out.push(match from.get(word) {
                            Some(&v) => v,
                            None => self.func.emit(blk, ValInfo::S1, Op::Undef),
                        });
                    }
                }
                self.set_val(res, LoweredVal::Vec(out));
            }
            spv::OPVECTOREXTRACTDYNAMIC => {
                let res = need_result(inst, "OpVectorExtractDynamic")?;
                let v_id = need_op(&inst.operands, 0, "OpVectorExtractDynamic")?;
                let idx_id = need_op(&inst.operands, 1, "OpVectorExtractDynamic")?;
                let comps = self.get_val(blk, v_id)?.as_components()?;
                let idx = self.index(blk, idx_id)?;
                let words = self
                    .spv
                    .components(need_ty(inst, "OpVectorExtractDynamic")?)?;
                let mut out = Vec::with_capacity(words);
                for word in 0..words {
                    let of_each: Vec<Val> =
                        comps.iter().copied().skip(word).step_by(words).collect();
                    out.push(self.pick(blk, &of_each, idx)?);
                }
                self.set_val(res, LoweredVal::from_components(out));
            }
            spv::OPVECTORINSERTDYNAMIC => {
                let res = need_result(inst, "OpVectorInsertDynamic")?;
                let v_id = need_op(&inst.operands, 0, "OpVectorInsertDynamic")?;
                let new_id = need_op(&inst.operands, 1, "OpVectorInsertDynamic")?;
                let idx_id = need_op(&inst.operands, 2, "OpVectorInsertDynamic")?;
                let comps = self.get_val(blk, v_id)?.as_components()?;
                let new = self.get_val(blk, new_id)?.as_components()?;
                if new.is_empty() {
                    return Err(CompileError::new("OpVectorInsertDynamic of no dwords"));
                }
                let idx = self.index(blk, idx_id)?;
                let mut out = Vec::with_capacity(comps.len());
                for (k, c) in comps.into_iter().enumerate() {
                    let cond = self.is_element(blk, idx, k / new.len());
                    let pick = Op::Select {
                        cond,
                        if_true: new[k % new.len()],
                        if_false: self.ensure_vgpr(blk, c),
                    };
                    out.push(self.func.emit(blk, ValInfo::V1, pick));
                }
                self.set_val(res, LoweredVal::from_components(out));
            }
            spv::OPBITCAST => {
                let res = need_result(inst, "OpBitcast")?;
                let dst_ty = need_ty(inst, "OpBitcast")?;
                let src_id = need_op(&inst.operands, 0, "OpBitcast")?;
                let v = self.lower_bitcast(blk, src_id, dst_ty)?;
                self.set_val(res, v);
            }
            spv::OPCONVERTUTOPTR | spv::OPCONVERTPTRTOU => {
                let res = need_result(inst, "OpConvertUToPtr")?;
                let src_id = need_op(&inst.operands, 0, "OpConvertUToPtr")?;
                let v = self.get_val(blk, src_id)?;
                self.set_val(res, v);
            }
            spv::OPFCONVERT => {
                let res = need_result(inst, "OpFConvert")?;
                let dst_ty = need_ty(inst, "OpFConvert")?;
                let src_id = need_op(&inst.operands, 0, "OpFConvert")?;
                let out = self.lower_float_convert(blk, src_id, dst_ty)?;
                self.set_val(res, out);
            }
            // To a half and back rounds to nearest, overflows to an
            // infinity and keeps a NaN. A subnormal half is neither the
            // value nor zero, the only two the result may be, so it flushes.
            spv::OPQUANTIZETOF16 => {
                let res = need_result(inst, "OpQuantizeToF16")?;
                let src = self.get_val(blk, need_op(&inst.operands, 0, "OpQuantizeToF16")?)?;
                let [mag, sign, normal] =
                    [0x7fff_ffff, 0x8000_0000, 0x3880_0000].map(|k| self.emit_const_s(blk, k));
                let out = (src.as_components()?.into_iter())
                    .map(|x| {
                        let h = self.un(blk, ValInfo::V1, UnOp::CvtF16F32, x);
                        let q = self.un(blk, ValInfo::V1, UnOp::CvtF32F16, h);
                        let m = self.bin(blk, ValInfo::V1, BinOp::And, q, mag);
                        let tiny = (self.func).emit(
                            blk,
                            self.func.vcc(),
                            Op::Cmp(CmpOp::LtU32, m, normal),
                        );
                        let zero = self.bin(blk, ValInfo::V1, BinOp::And, q, sign);
                        self.select(blk, ValInfo::V1, tiny, zero, q)
                    })
                    .collect();
                self.set_val(res, LoweredVal::from_components(out));
            }
            spv::OPCONVERTSTOF | spv::OPCONVERTUTOF | spv::OPCONVERTFTOS | spv::OPCONVERTFTOU => {
                let res = need_result(inst, "OpConvert")?;
                let out = self.lower_convert(blk, inst)?;
                self.set_val(res, out);
            }
            spv::OPUCONVERT | spv::OPSCONVERT => {
                let res = need_result(inst, "OpIntConvert")?;
                let dst_ty = need_ty(inst, "OpIntConvert")?;
                let src_id = need_op(&inst.operands, 0, "OpIntConvert")?;
                let out = self.lower_int_convert(blk, op == spv::OPSCONVERT, src_id, dst_ty)?;
                self.set_val(res, out);
            }
            spv::OPPTREQUAL | spv::OPPTRNOTEQUAL => {
                let res = need_result(inst, "OpPtrCmp")?;
                let mut at = [[Val(0); 2]; 2];
                for (at, &id) in at.iter_mut().zip(&inst.operands) {
                    at.copy_from_slice(&self.get_val(blk, id)?.as_components()?);
                }
                let same = if op == spv::OPPTREQUAL {
                    spv::OPIEQUAL
                } else {
                    spv::OPINOTEQUAL
                };
                let out = self.compare64(blk, same, at[0], at[1])?;
                self.set_val(res, LoweredVal::Scalar(out));
            }
            spv::OPGROUPNONUNIFORMELECT => {
                let res = need_result(inst, "OpGroupNonUniformElect")?;
                if self.scope(inst, 0)? != spv::SCOPE_SUBGROUP {
                    return Err(CompileError::new(
                        "OpGroupNonUniformElect requires subgroup scope",
                    ));
                }
                let lane = self.func.emit(blk, ValInfo::V1, Op::LaneId);
                let first = self.func.emit(blk, ValInfo::S1, Op::ReadFirstLane(lane));
                let elected =
                    self.func
                        .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::EqU32, first, lane));
                self.set_val(res, LoweredVal::Scalar(elected));
            }
            spv::OPGROUPNONUNIFORMIADD
            | spv::OPGROUPNONUNIFORMFADD
            | spv::OPGROUPNONUNIFORMIMUL
            | spv::OPGROUPNONUNIFORMFMUL
            | spv::OPGROUPNONUNIFORMSMIN
            | spv::OPGROUPNONUNIFORMUMIN
            | spv::OPGROUPNONUNIFORMFMIN
            | spv::OPGROUPNONUNIFORMSMAX
            | spv::OPGROUPNONUNIFORMUMAX
            | spv::OPGROUPNONUNIFORMFMAX
            | spv::OPGROUPNONUNIFORMBITWISEAND
            | spv::OPGROUPNONUNIFORMBITWISEOR
            | spv::OPGROUPNONUNIFORMBITWISEXOR
            | spv::OPGROUPNONUNIFORMLOGICALAND
            | spv::OPGROUPNONUNIFORMLOGICALOR
            | spv::OPGROUPNONUNIFORMLOGICALXOR => return self.arithmetic(blk, inst),
            spv::OPGROUPNONUNIFORMALL
            | spv::OPGROUPNONUNIFORMANY
            | spv::OPGROUPNONUNIFORMALLEQUAL
            | spv::OPGROUPNONUNIFORMBROADCAST
            | spv::OPGROUPNONUNIFORMBROADCASTFIRST
            | spv::OPGROUPNONUNIFORMBALLOT
            | spv::OPGROUPNONUNIFORMINVERSEBALLOT
            | spv::OPGROUPNONUNIFORMBALLOTBITEXTRACT
            | spv::OPGROUPNONUNIFORMBALLOTBITCOUNT
            | spv::OPGROUPNONUNIFORMBALLOTFINDLSB
            | spv::OPGROUPNONUNIFORMBALLOTFINDMSB => {
                let res = need_result(inst, "OpGroupNonUniformBallot")?;
                let out = self.ballot(blk, inst)?;
                self.set_val(res, out);
            }
            spv::OPGROUPNONUNIFORMSHUFFLE
            | spv::OPGROUPNONUNIFORMSHUFFLEXOR
            | spv::OPGROUPNONUNIFORMSHUFFLEUP
            | spv::OPGROUPNONUNIFORMSHUFFLEDOWN => {
                let res = need_result(inst, "OpGroupNonUniformShuffle")?;
                let out = self.shuffle(blk, inst)?;
                self.set_val(res, out);
            }
            spv::OPEMITVERTEX => self.emit_vertex(blk)?,
            spv::OPENDPRIMITIVE => self.end_primitive(blk)?,
            spv::OPCONTROLBARRIER => {
                let meet = self.scope(inst, 0)? == spv::SCOPE_WORKGROUP;
                if meet || self.wider_than_a_wave(inst, 1)? {
                    self.func.emit_void(blk, Op::Barrier { meet });
                }
            }
            spv::OPMEMORYBARRIER => {
                if self.wider_than_a_wave(inst, 0)? {
                    self.func.emit_void(blk, Op::Barrier { meet: false });
                }
            }
            spv::OPEXTINST if !self.long(inst) => {
                let res = need_result(inst, "OpExtInst")?;
                let set_id = need_op(&inst.operands, 0, "OpExtInst")?;
                if self.spv.glsl_std_450 != Some(set_id) {
                    return Err(CompileError::new(
                        "unsupported OpExtInst set (only GLSL.std.450)",
                    ));
                }
                let ext_op = need_op(&inst.operands, 1, "OpExtInst")?;
                let args = &inst.operands[2..];
                let out = match ext_op {
                    spv::GLSL_STD_450_INTERPOLATEATCENTROID
                    | spv::GLSL_STD_450_INTERPOLATEATSAMPLE
                    | spv::GLSL_STD_450_INTERPOLATEATOFFSET => {
                        self.interpolate_at(blk, ext_op, args)?
                    }
                    _ => self.lower_glsl450(blk, ext_op, args)?,
                };
                self.set_val(res, out);
            }
            spv::OPBITFIELDINSERT | spv::OPBITFIELDSEXTRACT | spv::OPBITFIELDUEXTRACT
                if inst.ty.is_some_and(|t| self.int_bits(t) != Some(64)) =>
            {
                let res = need_result(inst, "a bit field")?;
                let out = self.lower_alu(blk, op, &inst.operands)?;
                self.set_val(res, out);
            }
            _ if self.long(inst) => {
                let res = need_result(inst, "a 64-bit integer instruction")?;
                let out = self.lower_long(blk, inst)?;
                self.set_val(res, out);
            }
            _ => {
                let res = inst.result.ok_or_else(|| unsupported(op))?;
                let out = self.lower_alu(blk, op, &inst.operands)?;
                self.set_val(res, out);
            }
        }
        Ok(blk)
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::string::String;

    use crate::tests::{compiled_body, refusal};

    const TYPES: &str = "%uint = OpTypeInt 32 0
%float = OpTypeFloat 32
%pair = OpTypeVector %float 2
%nothing = OpTypeStruct
%none = OpUndef %nothing
%two = OpUndef %pair
%zero = OpConstant %uint 0
%local = OpTypePointer Function %uint";

    #[test]
    fn a_value_too_large_to_hold_is_refused() {
        let array = "%uint = OpTypeInt 32 0
%many = OpConstant %uint 0x200001
%huge = OpTypeArray %uint %many
%local = OpTypePointer Function %huge";
        let halves = "%uint = OpTypeInt 32 0
%many = OpConstant %uint 0x200000
%half = OpTypeArray %uint %many
%huge = OpTypeStruct %half %half
%local = OpTypePointer Function %huge";
        for globals in [array, halves] {
            let refused = refusal(globals, "%var = OpVariable %local Function");
            assert!(refused.ends_with("holds too much"), "{refused}");
        }
    }

    #[test]
    fn arithmetic_on_no_dwords_is_refused() {
        let empty = "an operand of no dwords";
        let add = "%var = OpVariable %local Function
%some = OpLoad %uint %var
%made = OpCompositeConstruct %nothing
%sum = OpIAdd %uint %some %made";
        assert_eq!(refusal(TYPES, add), empty);
        let insert = "%put = OpVectorInsertDynamic %pair %two %none %zero";
        assert_eq!(refusal(TYPES, insert), "OpVectorInsertDynamic of no dwords");
        let shuffle = "%picked = OpVectorShuffle %pair %two %two";
        assert_eq!(
            refusal(TYPES, shuffle),
            "OpVectorShuffle picks no component"
        );
    }

    #[test]
    fn a_grid_builtin_has_three_axes() {
        let globals = "OpDecorate %id BuiltIn WorkgroupId
%uint = OpTypeInt 32 0
%grid = OpTypeVector %uint 3
%in = OpTypePointer Input %grid
%axis = OpTypePointer Input %uint
%id = OpVariable %in Input
%fourth = OpConstant %uint 3";
        let body = "%at = OpAccessChain %axis %id %fourth
%group = OpLoad %uint %at";
        assert_eq!(
            refusal(globals, body),
            "component 3 of a builtin of three axes"
        );
    }

    #[test]
    fn a_texel_of_no_dwords_is_refused() {
        let globals = "OpDecorate %var DescriptorSet 0
OpDecorate %var Binding 0
%float = OpTypeFloat 32
%int = OpTypeInt 32 1
%at = OpTypeVector %int 2
%image = OpTypeImage %float 2D 0 0 0 2 Rgba32f
%held = OpTypePointer UniformConstant %image
%var = OpVariable %held UniformConstant
%nothing = OpTypeStruct
%origin = OpConstantNull %at";
        let body = "%made = OpCompositeConstruct %nothing
%loaded = OpLoad %image %var
OpImageWrite %loaded %origin %made";
        assert_eq!(refusal(globals, body), "a texel of no dwords");
    }

    #[test]
    fn control_flow_nests_no_deeper_than_its_limit() {
        let globals = "OpDecorate %id BuiltIn LocalInvocationIndex
%uint = OpTypeInt 32 0
%bool = OpTypeBool
%zero = OpConstant %uint 0
%in = OpTypePointer Input %uint
%id = OpVariable %in Input";
        let nested = |deep: u32| {
            let open = |k| {
                format!(
                    "OpSelectionMerge %m{k} None
OpBranchConditional %some %t{k} %m{k}
%t{k} = OpLabel
"
                )
            };
            let close = |k| format!("OpBranch %m{k}\n%m{k} = OpLabel\n");
            let (open, close): (String, String) = (
                (0..deep).map(open).collect(),
                (0..deep).rev().map(close).collect(),
            );
            let body = format!(
                "%read = OpLoad %uint %id
%some = OpINotEqual %bool %read %zero
{open}OpMemoryBarrier %zero %zero
{close}"
            );
            refusal(globals, &body)
        };
        let most = crate::structure::NESTING as u32;
        let too_deep = format!("control flow nests deeper than {most} constructs");
        assert_eq!(nested(most + 1), too_deep);
    }

    const LANE: &str = "OpDecorate %id BuiltIn LocalInvocationIndex
%uint = OpTypeInt 32 0
%bool = OpTypeBool
%true = OpConstantTrue %bool
%zero = OpConstant %uint 0
%one = OpConstant %uint 1
%in = OpTypePointer Input %uint
%id = OpVariable %in Input";

    #[test]
    fn a_merge_nothing_reaches_may_read_what_was_never_computed() {
        let body = "OpSelectionMerge %after None
OpBranchConditional %true %leaves %skipped
%skipped = OpLabel
%lane = OpLoad %uint %id
OpBranch %after
%leaves = OpLabel
OpReturn
%after = OpLabel
%sum = OpIAdd %uint %lane %one";
        assert_eq!(compiled_body(LANE, body), Ok(()));
    }

    #[test]
    fn a_loop_left_at_once_takes_nothing_from_its_continue() {
        let body = "OpBranch %head
%head = OpLabel
%turn = OpPhi %uint %zero %entry %next %again
OpLoopMerge %done %again None
OpBranch %within
%within = OpLabel
OpSelectionMerge %after None
OpBranchConditional %true %leaves %skipped
%leaves = OpLabel
OpBranch %done
%skipped = OpLabel
%made = OpIAdd %uint %turn %one
OpBranch %after
%after = OpLabel
OpBranch %again
%again = OpLabel
%next = OpIAdd %uint %made %one
OpBranch %head
%done = OpLabel
%got = OpIAdd %uint %turn %one";
        assert_eq!(compiled_body(LANE, body), Ok(()));
    }

    #[test]
    fn a_loop_continued_from_within_a_construct_stays_in_the_one_around() {
        let body = "%lane = OpLoad %uint %id
%some = OpINotEqual %bool %lane %zero
OpSelectionMerge %after None
OpBranchConditional %some %pre %leaves
%leaves = OpLabel
OpReturn
%pre = OpLabel
OpBranch %head
%head = OpLabel
%turn = OpPhi %uint %zero %pre %next %again
%more = OpULessThan %bool %turn %one
OpLoopMerge %done %again None
OpBranchConditional %more %within %done
%within = OpLabel
%goes = OpUGreaterThan %bool %lane %one
OpSelectionMerge %ends None
OpBranchConditional %goes %on %ends
%on = OpLabel
OpBranch %again
%ends = OpLabel
OpReturn
%again = OpLabel
%next = OpIAdd %uint %turn %one
OpBranch %head
%done = OpLabel
OpBranch %after
%after = OpLabel";
        assert_eq!(compiled_body(LANE, body), Ok(()));
    }

    #[test]
    fn a_loop_copied_keeps_a_continue_nothing_reaches() {
        let body = "%lane = OpLoad %uint %id
%some = OpINotEqual %bool %lane %zero
OpBranch %outer
%outer = OpLabel
%trip = OpPhi %uint %zero %entry %next %again
%more = OpULessThan %bool %trip %one
OpLoopMerge %done %again None
OpBranchConditional %more %inner %done
%inner = OpLabel
OpLoopMerge %left %unreached None
OpBranchConditional %some %breaks %left
%breaks = OpLabel
OpBranch %left
%unreached = OpLabel
OpBranch %inner
%left = OpLabel
OpBranch %again
%again = OpLabel
%next = OpIAdd %uint %trip %one
OpBranch %outer
%done = OpLabel";
        assert_eq!(compiled_body(LANE, body), Ok(()));
    }

    fn calls(count: u32, twice: bool) -> String {
        let call = |k: u32| format!("%once{k} = OpFunctionCall %void %f{k}\n");
        let again = |k: u32| format!("%twice{k} = OpFunctionCall %void %f{k}\n");
        let function = |k: u32| {
            let within = match (k + 1 < count, twice) {
                (false, _) => String::new(),
                (true, false) => call(k + 1),
                (true, true) => call(k + 1) + &again(k + 1),
            };
            format!(
                "OpReturn\nOpFunctionEnd\n%f{k} = OpFunction %void None %fn\n%l{k} = OpLabel\n{within}"
            )
        };
        let rest: String = (0..count).map(function).collect();
        refusal("", &(call(0) + &rest))
    }

    #[test]
    fn calls_laid_in_line_are_bounded() {
        let most = crate::structure::NESTING as u32;
        assert_eq!(
            calls(most + 1, false),
            format!("calls nest deeper than {most}")
        );
        assert_eq!(calls(40, true), "calls unfold into too many instructions");
    }
}
