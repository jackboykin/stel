use std::collections::HashMap;
use std::sync::Arc;

use stel_compiler::spirv_defs as spv;

use super::builtin::{Call, Lod, Tex};
use super::fold::make;
use super::tree::{Bin, Expr, FnId, Given, Kind, Stmt, Store, Un, Unit, VarId, Way};
use super::ty::{BOOL, Dim, FLOAT, Num, Sampler, Struct, Type, UINT};

/// An external sampler reads two planes, each zero where the other has data,
/// so that their sum is the texel.
pub(crate) const PLANES: u32 = 2;

#[derive(Default)]
pub(crate) struct Places {
    pub locations: HashMap<VarId, u32>,
    pub members: HashMap<VarId, u32>,
    pub bindings: HashMap<VarId, u32>,
    pub colours: HashMap<VarId, u32>,
    pub blocks: Vec<u32>,
    pub defaults: Option<Arc<Struct>>,
}

/// How a place's values lie in memory: as a shader's own, by std140 with
/// matrices by rows or by columns, or as a block whose members each say which.
#[derive(Clone)]
enum Order {
    Own,
    Rows(bool),
    Members(Arc<[bool]>),
}

impl Order {
    fn of(&self, member: u32) -> Self {
        match self {
            Self::Members(rows) => Self::Rows(rows[member as usize]),
            _ => self.clone(),
        }
    }
}

#[derive(Clone)]
struct Place {
    base: u32,
    class: u32,
    path: Vec<u32>,
    ty: Type,
    swizzle: Option<Vec<u8>>,
    order: Order,
}

impl Place {
    fn new(base: u32, class: u32, ty: &Type) -> Self {
        Self {
            base,
            class,
            path: Vec::new(),
            ty: ty.clone(),
            swizzle: None,
            order: Order::Own,
        }
    }

    fn part(&self, at: u32, ty: &Type) -> Self {
        Self {
            path: [&self.path[..], &[at]].concat(),
            order: self.order.clone(),
            ..Self::new(self.base, self.class, ty)
        }
    }
}

struct Emit<'a> {
    unit: &'a Unit,
    next: u32,
    decorations: Code,
    globals: Code,
    functions: Code,
    known: HashMap<Vec<u32>, u32>,
    laid: HashMap<(Type, bool), u32>,
    structures: HashMap<*const Struct, u32>,
    moved: usize,
    interface: Vec<u32>,
    slots: HashMap<VarId, Place>,
    colours: HashMap<VarId, Place>,
    locals: Code,
    code: Code,
    open: bool,
    jumps: Vec<(u32, Option<u32>)>,
}

pub(crate) fn colours() -> Type {
    Type::Array(Arc::new(Type::Vec(Num::Float, 4)), 3)
}

const PLACE: Type = Type::Vec(Num::Int, 2);

fn is_external(t: &Type) -> bool {
    t.sampler().is_some_and(|s| s.dim == Dim::External)
}

fn opcode(op: Bin, num: Num) -> u16 {
    match (op, num) {
        (Bin::Both, _) => spv::OPLOGICALAND,
        (Bin::Either, _) => spv::OPLOGICALOR,
        (Bin::Differ, _) => spv::OPLOGICALNOTEQUAL,
        (Bin::Add, Num::Float) => spv::OPFADD,
        (Bin::Sub, Num::Float) => spv::OPFSUB,
        (Bin::Mul, Num::Float) => spv::OPFMUL,
        (Bin::Div, Num::Float) => spv::OPFDIV,
        (Bin::Add, _) => spv::OPIADD,
        (Bin::Sub, _) => spv::OPISUB,
        (Bin::Mul, _) => spv::OPIMUL,
        (Bin::Div, Num::Int) => spv::OPSDIV,
        (Bin::Div, _) => spv::OPUDIV,
        (Bin::Rem, Num::Int) => spv::OPSREM,
        (Bin::Rem, _) => spv::OPUMOD,
        (Bin::And, _) => spv::OPBITWISEAND,
        (Bin::Or, _) => spv::OPBITWISEOR,
        (Bin::Xor, _) => spv::OPBITWISEXOR,
        (Bin::Shl, _) => spv::OPSHIFTLEFTLOGICAL,
        (Bin::Shr, Num::Int) => spv::OPSHIFTRIGHTARITHMETIC,
        (Bin::Shr, _) => spv::OPSHIFTRIGHTLOGICAL,
        (Bin::Eq, Num::Float) => spv::OPFORDEQUAL,
        (Bin::Ne, Num::Float) => spv::OPFUNORDNOTEQUAL,
        (Bin::Lt, Num::Float) => spv::OPFORDLESSTHAN,
        (Bin::Gt, Num::Float) => spv::OPFORDGREATERTHAN,
        (Bin::Le, Num::Float) => spv::OPFORDLESSTHANEQUAL,
        (Bin::Ge, Num::Float) => spv::OPFORDGREATERTHANEQUAL,
        (Bin::Eq, Num::Bool) => spv::OPLOGICALEQUAL,
        (Bin::Ne, Num::Bool) => spv::OPLOGICALNOTEQUAL,
        (Bin::Eq, _) => spv::OPIEQUAL,
        (Bin::Ne, _) => spv::OPINOTEQUAL,
        (Bin::Lt, Num::Int) => spv::OPSLESSTHAN,
        (Bin::Gt, Num::Int) => spv::OPSGREATERTHAN,
        (Bin::Le, Num::Int) => spv::OPSLESSTHANEQUAL,
        (Bin::Ge, Num::Int) => spv::OPSGREATERTHANEQUAL,
        (Bin::Lt, _) => spv::OPULESSTHAN,
        (Bin::Gt, _) => spv::OPUGREATERTHAN,
        (Bin::Le, _) => spv::OPULESSTHANEQUAL,
        (Bin::Ge, _) => spv::OPUGREATERTHANEQUAL,
    }
}

#[derive(Default)]
struct Code {
    words: Vec<u32>,
    broken: bool,
}

impl Code {
    fn put(&mut self, op: u16, args: &[u32]) {
        match u16::try_from(args.len() + 1) {
            Ok(words) => self.words.push(u32::from(words) << 16 | u32::from(op)),
            Err(_) => self.broken = true,
        }
        self.words.extend_from_slice(args);
    }

    fn append(&mut self, more: Self) {
        self.words.extend(more.words);
        self.broken |= more.broken;
    }
}

/// How many words a stage may take, and with them the components it moves.
const ROOM: usize = 1 << 20;

fn text(s: &str) -> Vec<u32> {
    let mut bytes = s.as_bytes().to_vec();
    bytes.push(0);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect()
}

const VERSION: u32 = 0x10000;

/// The ids known before any other: the imported instructions', the entry
/// point's, and from the last on each function's.
const STD: u32 = 1;
const MAIN: u32 = 2;
const BODIES: u32 = 3;

pub(crate) fn emit(unit: &Unit, places: &Places) -> Result<Vec<u32>, String> {
    let mut e = Emit {
        unit,
        next: BODIES + unit.functions.len() as u32,
        decorations: Code::default(),
        globals: Code::default(),
        functions: Code::default(),
        known: HashMap::new(),
        laid: HashMap::new(),
        structures: HashMap::new(),
        moved: 0,
        interface: Vec::new(),
        slots: HashMap::new(),
        colours: HashMap::new(),
        locals: Code::default(),
        code: Code::default(),
        open: false,
        jumps: Vec::new(),
    };
    e.variables(places);
    e.entry();
    for (i, f) in unit.functions.iter().enumerate() {
        if f.body.is_some() {
            e.function(i);
        }
    }
    e.module()
}

impl Emit<'_> {
    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    fn module(self) -> Result<Vec<u32>, String> {
        let full = self.full();
        let mut out = Code {
            words: vec![spv::SPIRV_MAGIC, VERSION, 0, self.next, 0],
            broken: false,
        };
        for c in [spv::CAP_SHADER, spv::CAP_IMAGEQUERY] {
            out.put(spv::OPCAPABILITY, &[c]);
        }
        out.put(
            spv::OPEXTINSTIMPORT,
            &[&[STD][..], &text("GLSL.std.450")].concat(),
        );
        out.put(spv::OPMEMORYMODEL, &[0, 1]);
        let model = match self.unit.vertex {
            true => spv::EXEC_MODEL_VERTEX,
            false => spv::EXEC_MODEL_FRAGMENT,
        };
        let entry = [&[model, MAIN][..], &text("main"), &self.interface].concat();
        out.put(spv::OPENTRYPOINT, &entry);
        if !self.unit.vertex {
            out.put(
                spv::OPEXECUTIONMODE,
                &[MAIN, spv::EXEC_MODE_ORIGINUPPERLEFT],
            );
            let depth = Store::Given(Given::FragDepth);
            if self.unit.vars.iter().any(|v| v.used && v.store == depth) {
                out.put(spv::OPEXECUTIONMODE, &[MAIN, spv::EXEC_MODE_DEPTHREPLACING]);
            }
        }
        for part in [self.decorations, self.globals, self.functions] {
            out.append(part);
        }
        match full || out.broken {
            true => Err("a shader is too long".into()),
            false => Ok(out.words),
        }
    }

    fn full(&self) -> bool {
        let parts = [
            &self.decorations,
            &self.globals,
            &self.functions,
            &self.code,
        ];
        parts.iter().map(|c| c.words.len()).sum::<usize>() + self.moved > ROOM
    }

    fn once(&mut self, op: u16, ty: Option<u32>, args: &[u32]) -> u32 {
        let key = [&[u32::from(op), ty.unwrap_or(0)][..], args].concat();
        if let Some(&id) = self.known.get(&key) {
            return id;
        }
        let id = self.id();
        let head = ty.into_iter().chain([id]);
        self.globals
            .put(op, &head.chain(args.iter().copied()).collect::<Vec<_>>());
        self.known.insert(key, id);
        id
    }

    fn decorate(&mut self, id: u32, what: u32, args: &[u32]) {
        self.decorations
            .put(spv::OPDECORATE, &[&[id, what][..], args].concat());
    }

    fn ty(&mut self, t: &Type) -> u32 {
        match t {
            Type::Void => self.once(spv::OPTYPEVOID, None, &[]),
            Type::Vec(n, 1) => match n {
                Num::Bool => self.once(spv::OPTYPEBOOL, None, &[]),
                Num::Int => self.once(spv::OPTYPEINT, None, &[32, 1]),
                Num::Uint => self.once(spv::OPTYPEINT, None, &[32, 0]),
                Num::Float => self.once(spv::OPTYPEFLOAT, None, &[32]),
            },
            Type::Vec(n, k) => {
                let of = self.ty(&Type::Vec(*n, 1));
                self.once(spv::OPTYPEVECTOR, None, &[of, u32::from(*k)])
            }
            Type::Mat(c, r) => {
                let of = self.ty(&Type::Vec(Num::Float, *r));
                self.once(spv::OPTYPEMATRIX, None, &[of, u32::from(*c)])
            }
            Type::Sampler(s) => {
                let image = self.image(*s);
                let one = self.once(spv::OPTYPESAMPLEDIMAGE, None, &[image]);
                if s.dim != Dim::External {
                    return one;
                }
                let planes = self.uint(PLANES);
                self.once(spv::OPTYPEARRAY, None, &[one, planes])
            }
            Type::Struct(s) => {
                if let Some(&id) = self.structures.get(&Arc::as_ptr(s)) {
                    return id;
                }
                let fields: Vec<u32> = s.fields.iter().map(|f| self.ty(&f.1)).collect();
                let id = self.once(spv::OPTYPESTRUCT, None, &fields);
                self.structures.insert(Arc::as_ptr(s), id);
                id
            }
            Type::Array(t, n) => {
                let (of, n) = (self.ty(t), self.uint(*n));
                self.once(spv::OPTYPEARRAY, None, &[of, n])
            }
        }
    }

    fn image(&mut self, s: Sampler) -> u32 {
        let of = self.ty(&Type::Vec(s.num, 1));
        let (dim, array) = match s.dim {
            Dim::D2 | Dim::External => (spv::DIM_2D, 0),
            Dim::Array => (spv::DIM_2D, 1),
            Dim::D3 => (spv::DIM_3D, 0),
            Dim::Cube => (spv::DIM_CUBE, 0),
        };
        self.once(
            spv::OPTYPEIMAGE,
            None,
            &[of, dim, u32::from(s.shadow), array, 0, 1, 0],
        )
    }

    fn laid(&mut self, t: &Type, rows: bool) -> u32 {
        let key = (t.clone(), rows);
        if let Some(&id) = self.laid.get(&key) {
            return id;
        }
        let id = match t {
            Type::Vec(Num::Bool, n) => return self.ty(&Type::Vec(Num::Uint, *n)),
            Type::Array(of, n) => {
                let (inner, n) = (self.laid(of, rows), self.uint(*n));
                let id = self.id();
                self.globals.put(spv::OPTYPEARRAY, &[id, inner, n]);
                self.decorate(id, spv::DEC_ARRAYSTRIDE, &[of.stride(rows)]);
                id
            }
            Type::Struct(s) => self.laid_struct(s, &vec![rows; s.fields.len()], false),
            _ => return self.ty(t),
        };
        self.laid.insert(key, id);
        id
    }

    fn laid_struct(&mut self, s: &Struct, rows: &[bool], block: bool) -> u32 {
        let fields = s.fields.iter().zip(rows);
        let fields: Vec<u32> = fields.map(|(f, &r)| self.laid(&f.1, r)).collect();
        let id = self.id();
        self.globals
            .put(spv::OPTYPESTRUCT, &[&[id][..], &fields].concat());
        let (places, _) = s.std140(|i| rows[i]);
        for (i, (((_, t), &rows), at)) in s.fields.iter().zip(rows).zip(places).enumerate() {
            let mut on = |what, args: &[u32]| {
                let args = [&[id, i as u32, what][..], args].concat();
                self.decorations.put(spv::OPMEMBERDECORATE, &args);
            };
            on(spv::DEC_OFFSET, &[at]);
            let mut inner = t;
            while let Type::Array(t, _) = inner {
                inner = t;
            }
            if matches!(inner, Type::Mat(..)) {
                on(spv::DEC_MATRIXSTRIDE, &[16]);
                on(
                    if rows {
                        spv::DEC_ROWMAJOR
                    } else {
                        spv::DEC_COLMAJOR
                    },
                    &[],
                );
            }
        }
        if block {
            self.decorate(id, spv::DEC_BLOCK, &[]);
        }
        id
    }

    fn uint(&mut self, v: u32) -> u32 {
        self.konst(&UINT, &[v])
    }

    fn konst(&mut self, t: &Type, v: &[u32]) -> u32 {
        self.moved += v.len();
        let ty = self.ty(t);
        let parts = |e: &mut Self, of: &Type| {
            let n = of.components();
            v.chunks_exact(n.max(1))
                .map(|v| e.konst(of, v))
                .collect::<Vec<u32>>()
        };
        let parts = match t {
            Type::Vec(Num::Bool, 1) => {
                let op = if v[0] != 0 {
                    spv::OPCONSTANTTRUE
                } else {
                    spv::OPCONSTANTFALSE
                };
                return self.once(op, Some(ty), &[]);
            }
            Type::Vec(_, 1) => return self.once(spv::OPCONSTANT, Some(ty), &v[..1]),
            Type::Vec(n, _) => parts(self, &Type::Vec(*n, 1)),
            Type::Mat(_, r) => parts(self, &Type::Vec(Num::Float, *r)),
            Type::Array(of, _) => parts(self, of),
            Type::Struct(s) => {
                let mut at = 0;
                let mut out = Vec::new();
                for (_, f) in &s.fields {
                    let n = f.components();
                    out.push(self.konst(f, &v[at..at + n]));
                    at += n;
                }
                out
            }
            Type::Void | Type::Sampler(_) => Vec::new(),
        };
        self.once(spv::OPCONSTANTCOMPOSITE, Some(ty), &parts)
    }

    fn pointer(&mut self, class: u32, to: u32) -> u32 {
        self.once(spv::OPTYPEPOINTER, None, &[class, to])
    }

    fn outside(&mut self, class: u32, to: u32) -> u32 {
        let (ty, id) = (self.pointer(class, to), self.id());
        self.globals.put(spv::OPVARIABLE, &[ty, id, class]);
        if matches!(class, spv::STORAGE_INPUT | spv::STORAGE_OUTPUT) {
            self.interface.push(id);
        }
        id
    }

    fn global(&mut self, class: u32, t: &Type) -> Place {
        let to = self.ty(t);
        Place::new(self.outside(class, to), class, t)
    }

    fn bind(&mut self, id: u32, binding: u32) {
        self.decorate(id, spv::DEC_DESCRIPTORSET, &[0]);
        self.decorate(id, spv::DEC_BINDING, &[binding]);
    }

    fn block(&mut self, s: &Arc<Struct>, rows: Arc<[bool]>, binding: u32) -> Place {
        let ty = self.laid_struct(s, &rows, true);
        let id = self.outside(spv::STORAGE_UNIFORM, ty);
        self.bind(id, binding);
        Place {
            order: Order::Members(rows),
            ..Place::new(id, spv::STORAGE_UNIFORM, &Type::Struct(Arc::clone(s)))
        }
    }

    fn member(&mut self, of: &Place, i: u32, ty: &Type) -> Place {
        let at = self.uint(i);
        Place {
            order: of.order.of(i),
            ..of.part(at, ty)
        }
    }

    fn variables(&mut self, places: &Places) {
        let defaults = places.defaults.as_ref();
        let defaults = defaults.map(|s| self.block(s, vec![false; s.fields.len()].into(), 0));
        let blocks = self.unit.blocks.iter().zip(&places.blocks);
        let blocks: Vec<Place> = blocks
            .map(|(b, &binding)| self.block(&b.ty, b.rows.as_slice().into(), binding))
            .collect();
        for (v, var) in self.unit.vars.iter().enumerate() {
            let place = match var.store {
                Store::Block(b, None) => blocks[b].clone(),
                Store::Block(b, Some(m)) => self.member(&blocks[b], m, &var.ty),
                Store::Uniform => {
                    if let (Some(&m), Some(block)) = (places.members.get(&v), &defaults) {
                        self.member(block, m, &var.ty)
                    } else if let Some(&binding) = places.bindings.get(&v) {
                        if let (Some(&m), Some(block)) = (places.colours.get(&v), &defaults) {
                            let colours = self.member(block, m, &colours());
                            self.colours.insert(v, colours);
                        }
                        let place = self.global(spv::STORAGE_UNIFORMCONSTANT, &var.ty);
                        self.bind(place.base, binding);
                        place
                    } else {
                        continue;
                    }
                }
                Store::In | Store::Out if let Some(&at) = places.locations.get(&v) => {
                    let class = match var.store {
                        Store::In => spv::STORAGE_INPUT,
                        _ => spv::STORAGE_OUTPUT,
                    };
                    let place = self.global(class, &var.ty);
                    self.decorate(place.base, spv::DEC_LOCATION, &[at]);
                    if var.flat {
                        self.decorate(place.base, spv::DEC_FLAT, &[]);
                    }
                    if var.centroid {
                        self.decorate(place.base, spv::DEC_CENTROID, &[]);
                    }
                    place
                }
                Store::Global | Store::In | Store::Out => {
                    self.global(spv::STORAGE_PRIVATE, &var.ty)
                }
                Store::Given(g) if var.used || g == Given::Position => self.given(g, &var.ty),
                _ => continue,
            };
            self.slots.insert(v, place);
        }
    }

    fn given(&mut self, g: Given, t: &Type) -> Place {
        let (class, what) = match g {
            // The shader has a copy, which `entry` fills or exports.
            Given::Position | Given::PointCoord => return self.global(spv::STORAGE_PRIVATE, t),
            Given::PointSize => (spv::STORAGE_OUTPUT, spv::BUILTIN_POINTSIZE),
            Given::FragDepth => (spv::STORAGE_OUTPUT, spv::BUILTIN_FRAGDEPTH),
            Given::VertexId => (spv::STORAGE_INPUT, spv::BUILTIN_VERTEXINDEX),
            Given::InstanceId => (spv::STORAGE_INPUT, spv::BUILTIN_INSTANCEINDEX),
            Given::FragCoord => (spv::STORAGE_INPUT, spv::BUILTIN_FRAGCOORD),
            Given::FrontFacing => (spv::STORAGE_INPUT, spv::BUILTIN_FRONTFACING),
            Given::FragColor | Given::FragData => {
                let place = self.global(spv::STORAGE_OUTPUT, t);
                self.decorate(place.base, spv::DEC_LOCATION, &[0]);
                return place;
            }
        };
        self.built(what, class, t)
    }

    fn built(&mut self, what: u32, class: u32, t: &Type) -> Place {
        let place = self.global(class, t);
        self.decorate(place.base, spv::DEC_BUILTIN, &[what]);
        place
    }

    fn op(&mut self, op: u16, ty: u32, args: &[u32]) -> u32 {
        let id = self.id();
        self.code.put(op, &[&[ty, id][..], args].concat());
        id
    }

    fn of(&mut self, op: u16, t: &Type, args: &[u32]) -> u32 {
        let ty = self.ty(t);
        self.op(op, ty, args)
    }

    fn std(&mut self, t: &Type, i: u32, args: &[u32]) -> u32 {
        self.of(spv::OPEXTINST, t, &[&[STD, i][..], args].concat())
    }

    fn begin(&mut self, label: u32) {
        self.branch(label);
        self.code.put(spv::OPLABEL, &[label]);
        self.open = true;
    }

    fn close(&mut self, op: u16, args: &[u32]) {
        if core::mem::take(&mut self.open) {
            self.code.put(op, args);
        }
    }

    fn branch(&mut self, to: u32) {
        self.close(spv::OPBRANCH, &[to]);
    }

    fn local(&mut self, t: &Type) -> Place {
        self.moved += t.components();
        let to = self.ty(t);
        let (ty, id) = (self.pointer(spv::STORAGE_FUNCTION, to), self.id());
        self.locals
            .put(spv::OPVARIABLE, &[ty, id, spv::STORAGE_FUNCTION]);
        Place::new(id, spv::STORAGE_FUNCTION, t)
    }

    fn written(&mut self, id: u32, ret: u32, ty: u32, params: &[(u32, u32)]) {
        let mut out = Code::default();
        out.put(spv::OPFUNCTION, &[ret, id, 0, ty]);
        for &(ty, id) in params {
            out.put(spv::OPFUNCTIONPARAMETER, &[ty, id]);
        }
        let label = self.id();
        out.put(spv::OPLABEL, &[label]);
        out.append(core::mem::take(&mut self.locals));
        out.append(core::mem::take(&mut self.code));
        out.put(spv::OPFUNCTIONEND, &[]);
        self.functions.append(out);
    }

    fn slot_of(&self, g: Given) -> Option<Place> {
        let mut vars = self.unit.vars.iter();
        let v = vars.position(|v| v.store == Store::Given(g))?;
        self.slots.get(&v).cloned()
    }

    fn entry(&mut self) {
        self.open = true;
        let vec = |n| Type::Vec(Num::Float, n);
        if let Some(kept) = self.slot_of(Given::PointCoord) {
            // The card counts a point's rows down.
            let from = self.built(spv::BUILTIN_POINTCOORD, spv::STORAGE_INPUT, &vec(2));
            let v = self.load(&from);
            let x = self.of(spv::OPCOMPOSITEEXTRACT, &FLOAT, &[v, 0]);
            let y = self.of(spv::OPCOMPOSITEEXTRACT, &FLOAT, &[v, 1]);
            let one = self.konst(&FLOAT, &[1f32.to_bits()]);
            let y = self.of(spv::OPFSUB, &FLOAT, &[one, y]);
            let v = self.of(spv::OPCOMPOSITECONSTRUCT, &vec(2), &[x, y]);
            self.store(&kept, v);
        }
        let unit = self.unit;
        for s in &unit.first {
            self.stmt(s);
        }
        let void = self.ty(&Type::Void);
        self.op(spv::OPFUNCTIONCALL, void, &[BODIES + unit.main as u32]);
        if let Some(kept) = self.slot_of(Given::Position) {
            // OpenGL's depth runs from -w to w, and the card's from 0.
            let to = self.built(spv::BUILTIN_POSITION, spv::STORAGE_OUTPUT, &vec(4));
            let v = self.load(&kept);
            let z = self.of(spv::OPCOMPOSITEEXTRACT, &FLOAT, &[v, 2]);
            let w = self.of(spv::OPCOMPOSITEEXTRACT, &FLOAT, &[v, 3]);
            let sum = self.of(spv::OPFADD, &FLOAT, &[z, w]);
            let half = self.konst(&FLOAT, &[0.5f32.to_bits()]);
            let z = self.of(spv::OPFMUL, &FLOAT, &[sum, half]);
            let v = self.of(spv::OPCOMPOSITEINSERT, &vec(4), &[z, v, 2]);
            self.store(&to, v);
        }
        self.close(spv::OPRETURN, &[]);
        let ty = self.once(spv::OPTYPEFUNCTION, None, &[void]);
        self.written(MAIN, void, ty, &[]);
    }

    fn function(&mut self, f: FnId) {
        let unit = self.unit;
        let of = &unit.functions[f];
        self.open = true;
        let mut params = Vec::new();
        for (&v, (way, t)) in of.names.iter().zip(&of.params) {
            let ty = self.ty(t);
            let class = match way {
                Way::In if t.sampler().is_some() => Some(spv::STORAGE_UNIFORMCONSTANT),
                Way::In => None,
                Way::Out | Way::InOut => Some(spv::STORAGE_FUNCTION),
            };
            let ty = class.map_or(ty, |class| self.pointer(class, ty));
            let id = self.id();
            params.push((ty, id));
            if is_external(t) {
                let (ty, id) = (self.colours_pointer(), self.id());
                params.push((ty, id));
                let place = Place::new(id, spv::STORAGE_UNIFORM, &colours());
                self.colours.insert(v, place);
            }
            let place = match class {
                Some(class) => Place::new(id, class, t),
                None => {
                    let kept = self.local(t);
                    self.store(&kept, id);
                    kept
                }
            };
            self.slots.insert(v, place);
        }
        for s in of.body.iter().flatten() {
            self.stmt(s);
        }
        let ret = self.ty(&of.ret);
        if of.ret == Type::Void {
            self.close(spv::OPRETURN, &[]);
        } else if self.open {
            let none = self.op(spv::OPUNDEF, ret, &[]);
            self.close(spv::OPRETURNVALUE, &[none]);
        }
        let types: Vec<u32> = [ret]
            .into_iter()
            .chain(params.iter().map(|p| p.0))
            .collect();
        let ty = self.once(spv::OPTYPEFUNCTION, None, &types);
        self.written(BODIES + f as u32, ret, ty, &params);
    }

    fn stmt(&mut self, s: &Stmt) {
        if !self.open || self.full() {
            return;
        }
        match s {
            Stmt::Block(all) => all.iter().for_each(|s| self.stmt(s)),
            Stmt::Let(v, first) => {
                let t = &self.unit.vars[*v].ty;
                if !self.slots.contains_key(v) {
                    let place = self.local(t);
                    self.slots.insert(*v, place);
                }
                if let Some(first) = first {
                    let value = self.value(first);
                    if let Some(place) = self.slots.get(v).cloned() {
                        self.store(&place, value);
                    }
                }
            }
            Stmt::Do(e) => {
                self.value(e);
            }
            Stmt::If(test, yes, no) => {
                let test = self.value(test);
                let [a, b, done] = [(); 3].map(|()| self.id());
                self.code.put(spv::OPSELECTIONMERGE, &[done, 0]);
                let other = if no.is_some() { b } else { done };
                self.close(spv::OPBRANCHCONDITIONAL, &[test, a, other]);
                self.begin(a);
                self.stmt(yes);
                self.branch(done);
                if let Some(no) = no {
                    self.begin(b);
                    self.stmt(no);
                    self.branch(done);
                }
                self.begin(done);
            }
            Stmt::Loop {
                first,
                test,
                step,
                body,
                test_last,
            } => {
                first.iter().for_each(|s| self.stmt(s));
                let [head, check, inside, next, done] = [(); 5].map(|()| self.id());
                self.begin(head);
                self.code.put(spv::OPLOOPMERGE, &[done, next, 0]);
                self.branch(check);
                self.begin(check);
                if let Some(test) = test.as_ref().filter(|_| !test_last) {
                    let test = self.value(test);
                    self.close(spv::OPBRANCHCONDITIONAL, &[test, inside, done]);
                }
                self.begin(inside);
                self.jumps.push((done, Some(next)));
                self.stmt(body);
                self.jumps.pop();
                self.begin(next);
                if let Some(step) = step {
                    self.value(step);
                }
                if let Some(test) = test.as_ref().filter(|_| *test_last) {
                    let test = self.value(test);
                    self.close(spv::OPBRANCHCONDITIONAL, &[test, head, done]);
                }
                self.branch(head);
                self.begin(done);
            }
            Stmt::Switch(of, cases) => {
                let of = self.value(of);
                let done = self.id();
                let labels: Vec<u32> = cases.iter().map(|_| self.id()).collect();
                let mut default = done;
                let mut args = Vec::new();
                for ((values, _), &label) in cases.iter().zip(&labels) {
                    for v in values {
                        match v {
                            Some(v) => args.extend([*v, label]),
                            None => default = label,
                        }
                    }
                }
                self.code.put(spv::OPSELECTIONMERGE, &[done, 0]);
                self.close(spv::OPSWITCH, &[&[of, default][..], &args].concat());
                let outer = self.jumps.last().and_then(|j| j.1);
                self.jumps.push((done, outer));
                for ((_, body), &label) in cases.iter().zip(&labels) {
                    self.begin(label);
                    body.iter().for_each(|s| self.stmt(s));
                }
                self.jumps.pop();
                self.begin(done);
            }
            Stmt::Break => {
                if let Some(&(done, _)) = self.jumps.last() {
                    self.branch(done);
                }
            }
            Stmt::Continue => {
                if let Some(&(_, Some(next))) = self.jumps.last() {
                    self.branch(next);
                }
            }
            Stmt::Return(None) => self.close(spv::OPRETURN, &[]),
            Stmt::Return(Some(e)) => {
                let v = self.value(e);
                self.close(spv::OPRETURNVALUE, &[v]);
            }
            Stmt::Discard => self.close(spv::OPKILL, &[]),
        }
    }

    fn place(&mut self, e: &Expr) -> Option<Place> {
        match &e.kind {
            Kind::Var(v) => self.slots.get(v).cloned(),
            Kind::Field(of, i) => {
                let p = self.place(of)?;
                Some(self.member(&p, *i, &e.ty))
            }
            Kind::Index(of, i) => {
                let p = self.place(of)?;
                let mut i = self.value(i);
                if let Some(s) = &p.swizzle {
                    let table: Vec<u32> = s.iter().map(|&c| u32::from(c)).collect();
                    let t = Type::Vec(Num::Uint, s.len() as u8);
                    let table = self.konst(&t, &table);
                    i = self.of(spv::OPVECTOREXTRACTDYNAMIC, &UINT, &[table, i]);
                }
                Some(p.part(i, &e.ty))
            }
            Kind::Swizzle(of, s) => {
                let mut p = self.place(of)?;
                let s = match p.swizzle.take() {
                    Some(outer) => s.iter().map(|&i| outer[usize::from(i)]).collect(),
                    None => s.clone(),
                };
                p.swizzle = Some(s);
                Some(p)
            }
            _ => None,
        }
    }

    fn address(&mut self, p: &Place) -> u32 {
        self.moved += p.ty.components();
        if p.path.is_empty() {
            return p.base;
        }
        let to = match p.order {
            Order::Rows(rows) => self.laid(&p.ty, rows),
            Order::Own | Order::Members(_) => self.ty(&p.ty),
        };
        let ty = self.pointer(p.class, to);
        self.op(spv::OPACCESSCHAIN, ty, &[&[p.base][..], &p.path].concat())
    }

    fn load(&mut self, p: &Place) -> u32 {
        let own = matches!(p.order, Order::Own);
        let parts: Vec<&Type> = match &p.ty {
            Type::Struct(s) if !own => s.fields.iter().map(|f| &f.1).collect(),
            Type::Array(t, n) if !own => vec![&**t; *n as usize],
            _ => Vec::new(),
        };
        if !parts.is_empty() {
            let mut ids = Vec::new();
            for (ty, i) in parts.into_iter().zip(0..) {
                let part = self.member(p, i, ty);
                ids.push(self.load(&part));
            }
            return self.of(spv::OPCOMPOSITECONSTRUCT, &p.ty, &ids);
        }
        let at = self.address(p);
        let v = match &p.ty {
            Type::Vec(Num::Bool, n) if !own => {
                let words = Type::Vec(Num::Uint, *n);
                let v = self.of(spv::OPLOAD, &words, &[at]);
                let zero = self.konst(&words, &vec![0; usize::from(*n)]);
                self.of(spv::OPINOTEQUAL, &p.ty, &[v, zero])
            }
            _ => self.of(spv::OPLOAD, &p.ty, &[at]),
        };
        match &p.swizzle {
            Some(s) => self.swizzle(&p.ty, v, s),
            None => v,
        }
    }

    fn swizzle(&mut self, from: &Type, v: u32, s: &[u8]) -> u32 {
        let t = Type::Vec(from.num().unwrap_or(Num::Float), s.len() as u8);
        let s: Vec<u32> = s.iter().map(|&i| u32::from(i)).collect();
        match s[..] {
            [i] => self.of(spv::OPCOMPOSITEEXTRACT, &t, &[v, i]),
            _ => self.of(spv::OPVECTORSHUFFLE, &t, &[&[v, v][..], &s].concat()),
        }
    }

    fn store(&mut self, p: &Place, v: u32) {
        let Some(s) = &p.swizzle else {
            let at = self.address(p);
            return self.code.put(spv::OPSTORE, &[at, v]);
        };
        let Type::Vec(num, n) = p.ty else { return };
        if let [i] = s[..] {
            let i = self.uint(u32::from(i));
            let part = p.part(i, &Type::Vec(num, 1));
            let at = self.address(&part);
            return self.code.put(spv::OPSTORE, &[at, v]);
        }
        let at = self.address(p);
        let old = self.of(spv::OPLOAD, &p.ty, &[at]);
        let from = |i: u8| {
            s.iter()
                .position(|&c| c == i)
                .map_or(u32::from(i), |k| u32::from(n) + k as u32)
        };
        let mix: Vec<u32> = (0..n).map(from).collect();
        let new = self.of(spv::OPVECTORSHUFFLE, &p.ty, &[&[old, v][..], &mix].concat());
        self.code.put(spv::OPSTORE, &[at, new]);
    }

    fn splat(&mut self, v: u32, from: &Type, t: &Type) -> u32 {
        match (from.components(), t) {
            (1, Type::Vec(_, n @ 2..)) => {
                let t = Type::Vec(from.num().unwrap_or(Num::Float), *n);
                self.of(spv::OPCOMPOSITECONSTRUCT, &t, &vec![v; usize::from(*n)])
            }
            _ => v,
        }
    }

    fn cast(&mut self, from: Num, to: Num, v: u32) -> u32 {
        let t = Type::Vec(to, 1);
        match (from, to) {
            (a, b) if a == b => v,
            (Num::Bool, _) => {
                let one = if to == Num::Float { 1f32.to_bits() } else { 1 };
                let (one, zero) = (self.konst(&t, &[one]), self.konst(&t, &[0]));
                self.of(spv::OPSELECT, &t, &[v, one, zero])
            }
            (_, Num::Bool) => {
                let zero = self.konst(&Type::Vec(from, 1), &[0]);
                let op = if from == Num::Float {
                    spv::OPFUNORDNOTEQUAL
                } else {
                    spv::OPINOTEQUAL
                };
                self.of(op, &t, &[v, zero])
            }
            (Num::Float, Num::Int) => self.of(spv::OPCONVERTFTOS, &t, &[v]),
            (Num::Float, _) => self.of(spv::OPCONVERTFTOU, &t, &[v]),
            (Num::Int, Num::Float) => self.of(spv::OPCONVERTSTOF, &t, &[v]),
            (_, Num::Float) => self.of(spv::OPCONVERTUTOF, &t, &[v]),
            _ => self.of(spv::OPBITCAST, &t, &[v]),
        }
    }

    fn components(&mut self, t: &Type, v: u32) -> Vec<u32> {
        let num = Type::Vec(t.num().unwrap_or(Num::Float), 1);
        let mut out = Vec::new();
        match t {
            Type::Vec(_, 1) => out.push(v),
            Type::Vec(_, n) => {
                for i in 0..u32::from(*n) {
                    out.push(self.of(spv::OPCOMPOSITEEXTRACT, &num, &[v, i]));
                }
            }
            Type::Mat(c, r) => {
                for i in 0..u32::from(*c) {
                    for j in 0..u32::from(*r) {
                        out.push(self.of(spv::OPCOMPOSITEEXTRACT, &num, &[v, i, j]));
                    }
                }
            }
            _ => {}
        }
        out
    }

    fn columns(&mut self, t: &Type, v: u32, like: (u8, u8)) -> Vec<u32> {
        let column = Type::Vec(Num::Float, like.1);
        if matches!(t, Type::Mat(..)) {
            let all = 0..u32::from(like.0);
            return all
                .map(|i| self.of(spv::OPCOMPOSITEEXTRACT, &column, &[v, i]))
                .collect();
        }
        vec![self.splat(v, t, &column); usize::from(like.0)]
    }

    fn construct(&mut self, t: &Type, args: &[Expr]) -> u32 {
        let values: Vec<u32> = args.iter().map(|a| self.value(a)).collect();
        if let ([a], [v]) = (args, &values[..])
            && a.ty == *t
        {
            return *v;
        }
        if t.num().is_none() {
            return self.of(spv::OPCOMPOSITECONSTRUCT, t, &values);
        }
        let parts: Vec<(Type, Vec<u32>)> = (args.iter().zip(values))
            .map(|(a, v)| (a.ty.clone(), self.components(&a.ty, v)))
            .collect();
        let zero = self.konst(&FLOAT, &[0]);
        let one = self.konst(&FLOAT, &[1f32.to_bits()]);
        let all = make(t, &parts, zero, one, &mut |from, to, v| {
            self.cast(from, to, v)
        });
        match t {
            Type::Vec(_, 1) => all[0],
            Type::Mat(_, r) => {
                let column = Type::Vec(Num::Float, *r);
                let columns = all.chunks_exact(usize::from(*r));
                let columns: Vec<u32> = columns
                    .map(|c| self.of(spv::OPCOMPOSITECONSTRUCT, &column, c))
                    .collect();
                self.of(spv::OPCOMPOSITECONSTRUCT, t, &columns)
            }
            _ => self.of(spv::OPCOMPOSITECONSTRUCT, t, &all),
        }
    }

    fn equal(&mut self, t: &Type, a: u32, b: u32) -> u32 {
        let parts: Vec<Type> = match t {
            Type::Vec(n, k) => {
                let bools = Type::Vec(Num::Bool, *k);
                let v = self.of(opcode(Bin::Eq, *n), &bools, &[a, b]);
                return if *k == 1 {
                    v
                } else {
                    self.of(spv::OPALL, &BOOL, &[v])
                };
            }
            Type::Mat(c, r) => vec![Type::Vec(Num::Float, *r); usize::from(*c)],
            Type::Array(t, n) => vec![(**t).clone(); *n as usize],
            Type::Struct(s) => s.fields.iter().map(|f| f.1.clone()).collect(),
            Type::Void | Type::Sampler(_) => Vec::new(),
        };
        let mut all = self.konst(&BOOL, &[1]);
        for (i, t) in parts.iter().enumerate() {
            let x = self.of(spv::OPCOMPOSITEEXTRACT, t, &[a, i as u32]);
            let y = self.of(spv::OPCOMPOSITEEXTRACT, t, &[b, i as u32]);
            let same = self.equal(t, x, y);
            all = self.of(spv::OPLOGICALAND, &BOOL, &[all, same]);
        }
        all
    }

    fn binary(&mut self, op: Bin, t: &Type, (ta, a): (&Type, u32), (tb, b): (&Type, u32)) -> u32 {
        match op {
            Bin::Eq => return self.equal(ta, a, b),
            Bin::Ne => {
                let v = self.equal(ta, a, b);
                return self.of(spv::OPLOGICALNOT, &BOOL, &[v]);
            }
            _ => {}
        }
        if op == Bin::Mul {
            let made = match (ta, tb) {
                (Type::Mat(..), Type::Vec(_, 1)) => Some((spv::OPMATRIXTIMESSCALAR, [a, b])),
                (Type::Vec(_, 1), Type::Mat(..)) => Some((spv::OPMATRIXTIMESSCALAR, [b, a])),
                (Type::Mat(..), Type::Vec(..)) => Some((spv::OPMATRIXTIMESVECTOR, [a, b])),
                (Type::Vec(..), Type::Mat(..)) => Some((spv::OPVECTORTIMESMATRIX, [a, b])),
                (Type::Mat(..), Type::Mat(..)) => Some((spv::OPMATRIXTIMESMATRIX, [a, b])),
                _ => None,
            };
            if let Some((op, args)) = made {
                return self.of(op, t, &args);
            }
        }
        if matches!(t, Type::Mat(..)) {
            return self.by_column(op, t, (ta, a), (tb, b));
        }
        let (a, b) = (self.splat(a, ta, t), self.splat(b, tb, t));
        self.of(opcode(op, ta.num().unwrap_or(Num::Int)), t, &[a, b])
    }

    fn by_column(&mut self, op: Bin, t: &Type, a: (&Type, u32), b: (&Type, u32)) -> u32 {
        let Type::Mat(c, r) = *t else { return a.1 };
        let column = Type::Vec(Num::Float, r);
        let [x, y] = [a, b].map(|(t, v)| self.columns(t, v, (c, r)));
        let pairs = x.into_iter().zip(y);
        let done: Vec<u32> = pairs
            .map(|(x, y)| self.binary(op, &column, (&column, x), (&column, y)))
            .collect();
        self.of(spv::OPCOMPOSITECONSTRUCT, t, &done)
    }

    fn either(
        &mut self,
        test: u32,
        t: &Type,
        yes: &mut dyn FnMut(&mut Self) -> u32,
        no: &mut dyn FnMut(&mut Self) -> u32,
    ) -> u32 {
        let kept = self.local(t);
        let [a, b, done] = [(); 3].map(|()| self.id());
        self.code.put(spv::OPSELECTIONMERGE, &[done, 0]);
        self.close(spv::OPBRANCHCONDITIONAL, &[test, a, b]);
        self.begin(a);
        let v = yes(self);
        self.store(&kept, v);
        self.branch(done);
        self.begin(b);
        let v = no(self);
        self.store(&kept, v);
        self.begin(done);
        self.load(&kept)
    }

    fn value(&mut self, e: &Expr) -> u32 {
        if self.full() {
            return 0;
        }
        let t = &e.ty;
        match &e.kind {
            Kind::Const(v) => self.konst(t, v),
            Kind::Var(_) => match self.place(e) {
                Some(p) => self.load(&p),
                None => self.of(spv::OPUNDEF, t, &[]),
            },
            Kind::Field(of, _) | Kind::Index(of, _) | Kind::Swizzle(of, _) => {
                let placed = e.root().is_some_and(|v| self.slots.contains_key(&v));
                if let Some(p) = placed.then(|| self.place(e)).flatten() {
                    return self.load(&p);
                }
                let v = self.value(of);
                match &e.kind {
                    Kind::Field(_, i) => self.of(spv::OPCOMPOSITEEXTRACT, t, &[v, *i]),
                    Kind::Swizzle(_, s) => self.swizzle(&of.ty, v, s),
                    Kind::Index(_, i) => {
                        if let Some(i) = i.known() {
                            return self.of(spv::OPCOMPOSITEEXTRACT, t, &[v, i[0]]);
                        }
                        let i = self.value(i);
                        let kept = self.local(&of.ty);
                        self.store(&kept, v);
                        self.load(&kept.part(i, t))
                    }
                    _ => v,
                }
            }
            Kind::Unary(op, of) => {
                let v = self.value(of);
                match (op, &of.ty) {
                    (Un::Not, _) => self.of(spv::OPLOGICALNOT, t, &[v]),
                    (Un::Flip, _) => self.of(spv::OPNOT, t, &[v]),
                    (Un::Neg, Type::Mat(..)) => {
                        let less = self.konst(&FLOAT, &[(-1f32).to_bits()]);
                        self.of(spv::OPMATRIXTIMESSCALAR, t, &[v, less])
                    }
                    (Un::Neg, Type::Vec(Num::Float, _)) => self.of(spv::OPFNEGATE, t, &[v]),
                    (Un::Neg, _) => self.of(spv::OPSNEGATE, t, &[v]),
                }
            }
            Kind::Binary(op @ (Bin::Both | Bin::Either), a, b) if !b.is_pure() => {
                let a = self.value(a);
                let both = *op == Bin::Both;
                let known = self.konst(&BOOL, &[u32::from(!both)]);
                match both {
                    true => self.either(a, &BOOL, &mut |e| e.value(b), &mut |_| known),
                    false => self.either(a, &BOOL, &mut |_| known, &mut |e| e.value(b)),
                }
            }
            Kind::Binary(op, a, b) => {
                let (x, y) = (self.value(a), self.value(b));
                self.binary(*op, t, (&a.ty, x), (&b.ty, y))
            }
            Kind::Assign(with, to, value) => {
                let p = self.place(to);
                let mut v = self.value(value);
                let Some(p) = p else { return v };
                if let Some(op) = with {
                    let old = self.load(&p);
                    v = self.binary(*op, t, (&to.ty, old), (&value.ty, v));
                }
                self.store(&p, v);
                v
            }
            Kind::Step { up, before, of } => {
                let Some(p) = self.place(of) else {
                    return self.value(of);
                };
                let old = self.load(&p);
                let num = Type::Vec(t.num().unwrap_or(Num::Int), 1);
                let one = if num == FLOAT { 1f32.to_bits() } else { 1 };
                let one = self.konst(&num, &[one]);
                let op = if *up { Bin::Add } else { Bin::Sub };
                let new = self.binary(op, t, (t, old), (&num, one));
                self.store(&p, new);
                if *before { new } else { old }
            }
            Kind::Pick(test, a, b) => {
                let c = self.value(test);
                if a.is_pure() && b.is_pure() && matches!(t, Type::Vec(..)) {
                    let (a, b) = (self.value(a), self.value(b));
                    let c = self.splat(c, &BOOL, t);
                    return self.of(spv::OPSELECT, t, &[c, a, b]);
                }
                self.either(c, t, &mut |e| e.value(a), &mut |e| e.value(b))
            }
            Kind::Then(a, b) => {
                self.value(a);
                self.value(b)
            }
            Kind::Make(args) => self.construct(t, args),
            Kind::Call(f, args) => self.call(*f, t, args),
            Kind::Given(call, args) => self.built_in(*call, t, args),
        }
    }

    fn call(&mut self, f: FnId, t: &Type, args: &[Expr]) -> u32 {
        let ways: Vec<Way> = self.unit.functions[f].params.iter().map(|p| p.0).collect();
        let mut given = Vec::new();
        let mut back = Vec::new();
        for (a, way) in args.iter().zip(ways) {
            if a.ty.sampler().is_some() {
                let p = self.place(a);
                given.push(p.map_or(0, |p| self.address(&p)));
                if is_external(&a.ty) {
                    given.push(self.colours_of(a));
                }
                continue;
            }
            if way == Way::In {
                given.push(self.value(a));
                continue;
            }
            let Some(p) = self.place(a) else { continue };
            let kept = self.local(&a.ty);
            if way == Way::InOut {
                let v = self.load(&p);
                self.store(&kept, v);
            }
            given.push(kept.base);
            back.push((p, kept));
        }
        let id = BODIES + f as u32;
        let v = self.of(spv::OPFUNCTIONCALL, t, &[&[id][..], &given].concat());
        for (p, kept) in back {
            let v = self.load(&kept);
            self.store(&p, v);
        }
        v
    }

    fn built_in(&mut self, call: Call, t: &Type, args: &[Expr]) -> u32 {
        if let Call::Texture(tex) = call {
            return self.texture(tex, t, args);
        }
        if call == Call::Size {
            let image = self.unwrapped(&args[0])[0];
            let lod = self.value(&args[1]);
            return self.of(spv::OPIMAGEQUERYSIZELOD, t, &[image, lod]);
        }
        if call == Call::Std(spv::GLSL_STD_450_MODF) {
            let x = self.value(&args[0]);
            let kept = self.local(t);
            let v = self.std(t, spv::GLSL_STD_450_MODF, &[x, kept.base]);
            if let Some(p) = self.place(&args[1]) {
                let whole = self.load(&kept);
                self.store(&p, whole);
            }
            return v;
        }
        let v: Vec<u32> = args.iter().map(|a| self.value(a)).collect();
        // Scalars beside vectors are widened, but not `refract`'s ratio.
        let wide = call != Call::Std(spv::GLSL_STD_450_REFRACT);
        let like = if t.is_scalar() { &args[0].ty } else { t };
        let same = |e: &mut Self| {
            let pairs = args.iter().zip(&v);
            pairs
                .map(|(a, &v)| {
                    let wide = wide && a.ty.num() == like.num();
                    if wide { e.splat(v, &a.ty, like) } else { v }
                })
                .collect::<Vec<u32>>()
        };
        match call {
            Call::Std(i) => {
                let v = same(self);
                self.std(t, i, &v)
            }
            Call::Op(spv::OPOUTERPRODUCT) => self.of(spv::OPOUTERPRODUCT, t, &v),
            Call::Op(spv::OPDOT) if args[0].ty.is_scalar() => self.of(spv::OPFMUL, t, &v),
            Call::Op(op) => {
                let v = same(self);
                self.of(op, t, &v)
            }
            Call::Compare(op) => {
                let num = args[0].ty.num().unwrap_or(Num::Int);
                self.of(opcode(op, num), t, &v)
            }
            Call::Choose => self.of(spv::OPSELECT, t, &[v[2], v[1], v[0]]),
            Call::CompMult => self.by_column(Bin::Mul, t, (t, v[0]), (t, v[1])),
            Call::Texture(_) | Call::Size => v[0],
        }
    }

    fn sampled(&mut self, e: &Expr) -> Vec<u32> {
        let planes = if is_external(&e.ty) { PLANES } else { 1 };
        let Some(p) = self.place(e) else {
            return vec![self.of(spv::OPUNDEF, &e.ty, &[]); planes as usize];
        };
        let at = self.address(&p);
        if planes == 1 {
            return vec![self.of(spv::OPLOAD, &e.ty, &[at])];
        }
        let image = e.ty.sampler().map_or(0, |s| self.image(s));
        let image = self.once(spv::OPTYPESAMPLEDIMAGE, None, &[image]);
        let to = self.pointer(spv::STORAGE_UNIFORMCONSTANT, image);
        (0..planes)
            .map(|i| {
                let i = self.uint(i);
                let at = self.op(spv::OPACCESSCHAIN, to, &[at, i]);
                self.op(spv::OPLOAD, image, &[at])
            })
            .collect()
    }

    fn unwrapped(&mut self, e: &Expr) -> Vec<u32> {
        let image = e.ty.sampler().map_or(0, |s| self.image(s));
        let from = self.sampled(e);
        from.into_iter()
            .map(|from| self.op(spv::OPIMAGE, image, &[from]))
            .collect()
    }

    fn colours_pointer(&mut self) -> u32 {
        let to = self.laid(&colours(), false);
        self.pointer(spv::STORAGE_UNIFORM, to)
    }

    fn colours_of(&mut self, e: &Expr) -> u32 {
        match e.root().and_then(|v| self.colours.get(&v).cloned()) {
            Some(place) => self.address(&place),
            None => {
                let ty = self.colours_pointer();
                self.op(spv::OPUNDEF, ty, &[])
            }
        }
    }

    fn picture(&mut self, e: &Expr, planes: &[u32]) -> u32 {
        let four = Type::Vec(Num::Float, 4);
        let sum = self.of(spv::OPFADD, &four, planes);
        let one = self.konst(&FLOAT, &[1f32.to_bits()]);
        let said = self.of(spv::OPCOMPOSITEINSERT, &four, &[one, sum, 3]);
        let rows = self.colours_of(e);
        let ty = self.ty(&four);
        let ty = self.pointer(spv::STORAGE_UNIFORM, ty);
        let mut out: Vec<u32> = (0..3)
            .map(|i| {
                let i = self.uint(i);
                let at = self.op(spv::OPACCESSCHAIN, ty, &[rows, i]);
                let row = self.of(spv::OPLOAD, &four, &[at]);
                self.of(spv::OPDOT, &FLOAT, &[row, said])
            })
            .collect();
        out.push(self.of(spv::OPCOMPOSITEEXTRACT, &FLOAT, &[sum, 3]));
        self.of(spv::OPCOMPOSITECONSTRUCT, &four, &out)
    }

    fn fetched(&mut self, t: &Type, of: &Expr, at: u32, lod: u32, offset: Option<u32>) -> Vec<u32> {
        let images = self.unwrapped(of);
        let mut ops = vec![at, spv::IMAGE_OPERANDS_LOD, lod];
        if let Some(o) = offset {
            ops[1] |= spv::IMAGE_OPERANDS_CONSTOFFSET;
            ops.push(o);
        }
        let mut sizes = Vec::new();
        if images.len() > 1 {
            for &image in &images {
                sizes.push(self.of(spv::OPIMAGEQUERYSIZELOD, &PLACE, &[image, lod]));
            }
        }
        let mut out = Vec::new();
        for (i, &image) in images.iter().enumerate() {
            if i > 0 {
                let wide = self.of(spv::OPIMUL, &PLACE, &[at, sizes[i]]);
                ops[0] = self.of(spv::OPSDIV, &PLACE, &[wide, sizes[0]]);
            }
            out.push(self.of(spv::OPIMAGEFETCH, t, &[&[image][..], &ops].concat()));
        }
        out
    }

    fn texture(&mut self, x: Tex, t: &Type, args: &[Expr]) -> u32 {
        let read = self.read(x, t, args);
        match read[..] {
            [one] => one,
            _ => self.picture(&args[0], &read),
        }
    }

    fn read(&mut self, x: Tex, t: &Type, args: &[Expr]) -> Vec<u32> {
        let s = x.sampler;
        let mut rest = args[2..].iter();
        let p = &args[1];
        let mut at = self.value(p);
        if x.lod == Lod::Fetch {
            let lod = rest.next().map_or(0, |l| self.value(l));
            let offset = rest.next().map(|o| self.value(o));
            return self.fetched(t, &args[0], at, lod, offset);
        }
        let [n, ..] = s.dim.widths();
        if let Some(by) = x.by {
            let q = self.of(spv::OPCOMPOSITEEXTRACT, &FLOAT, &[at, u32::from(by)]);
            let q = self.splat(q, &FLOAT, &p.ty);
            at = self.of(spv::OPFDIV, &p.ty, &[at, q]);
        }
        let near = s
            .shadow
            .then(|| self.of(spv::OPCOMPOSITEEXTRACT, &FLOAT, &[at, u32::from(n)]));
        if p.ty.components() != usize::from(n) {
            let keep: Vec<u8> = (0..n).collect();
            at = self.swizzle(&p.ty, at, &keep);
        }
        let mut ops = vec![at];
        ops.extend(near);
        let mut more = Vec::new();
        let mut mask = match x.lod {
            // A vertex shader has no derivatives.
            Lod::Auto if self.unit.vertex => {
                more.push(self.konst(&FLOAT, &[0]));
                spv::IMAGE_OPERANDS_LOD
            }
            Lod::Auto | Lod::Fetch => 0,
            Lod::Bias => {
                more.extend(args.last().map(|b| self.value(b)));
                spv::IMAGE_OPERANDS_BIAS
            }
            Lod::Level => {
                more.extend(rest.next().map(|l| self.value(l)));
                spv::IMAGE_OPERANDS_LOD
            }
            Lod::Grad => {
                more.extend(rest.next().map(|x| self.value(x)));
                more.extend(rest.next().map(|y| self.value(y)));
                spv::IMAGE_OPERANDS_GRAD
            }
        };
        let explicit = mask & (spv::IMAGE_OPERANDS_LOD | spv::IMAGE_OPERANDS_GRAD) != 0;
        if x.offset {
            mask |= spv::IMAGE_OPERANDS_CONSTOFFSET;
            more.extend(rest.next().map(|o| self.value(o)));
        }
        if mask != 0 {
            ops.push(mask);
            ops.extend(more);
        }
        let op = match (explicit, s.shadow) {
            (false, false) => spv::OPIMAGESAMPLEIMPLICITLOD,
            (true, false) => spv::OPIMAGESAMPLEEXPLICITLOD,
            (false, true) => spv::OPIMAGESAMPLEDREFIMPLICITLOD,
            (true, true) => spv::OPIMAGESAMPLEDREFEXPLICITLOD,
        };
        let from = self.sampled(&args[0]);
        from.into_iter()
            .map(|image| self.of(op, t, &[&[image][..], &ops].concat()))
            .collect()
    }
}
