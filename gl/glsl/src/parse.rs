use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use builtin::{Call, Lod};

use super::budget::Budget;
use super::lex::{Text, Tok};
use super::tree::{
    Bin, Block, Expr, FnId, Function, Given, Kind, Stmt, Store, Un, Unit, Var, VarId, Way,
};
use super::ty::{BOOL, FLOAT, Fields, INT, Num, Struct, Type, UINT};
use super::{LIMITS, builtin};

type Res<T> = Result<T, (u32, String)>;

#[derive(Clone)]
enum Sym {
    Var(VarId),
    Type(Arc<Struct>),
    Functions(Vec<FnId>),
}

#[derive(Default, Clone)]
struct Quals {
    konst: bool,
    input: bool,
    output: bool,
    uniform: bool,
    flat: bool,
    centroid: bool,
    invariant: bool,
    location: Option<u32>,
    rows: Option<bool>,
    precise: bool,
}

struct Parser {
    tokens: Vec<(Tok, u32)>,
    at: usize,
    unit: Unit,
    scopes: Vec<HashMap<Arc<str>, Sym>>,
    ret: Type,
    loops: u32,
    switches: u32,
    rows: bool,
    precise: bool,
    colour: Option<Given>,
    budget: Budget,
}

const KEPT: &str = " const uniform break continue do for while if else in out inout true false lowp \
mediump highp precision invariant discard return struct asm class union enum typedef template this \
goto switch default public static extern external interface long short double half fixed unsigned \
superp input output sizeof cast namespace using varying attribute flat noinline volatile inline \
hvec2 hvec3 hvec4 dvec2 dvec3 dvec4 fvec2 fvec3 fvec4 sampler1D sampler1DShadow ";
const KEPT_1: &str = " packed sampler3D sampler2DShadow sampler2DRect sampler3DRect \
sampler2DRectShadow ";
const KEPT_3: &str = " layout centroid smooth case coherent restrict readonly writeonly resource \
atomic_uint noperspective patch sample subroutine common partition active filter image1D image2D \
image3D imageCube ";

pub(crate) fn parse(text: Text, vertex: bool) -> Res<Unit> {
    let mut p = Parser {
        tokens: text.tokens,
        at: 0,
        unit: Unit {
            vertex,
            es3: text.es3,
            vars: Vec::new(),
            functions: Vec::new(),
            blocks: Vec::new(),
            first: Vec::new(),
            main: usize::MAX,
        },
        scopes: vec![HashMap::new()],
        ret: Type::Void,
        loops: 0,
        switches: 0,
        rows: false,
        precise: vertex,
        colour: None,
        budget: text.budget,
    };
    p.given()?;
    p.scopes.push(HashMap::new());
    while *p.peek() != Tok::End {
        p.global()?;
    }
    match p.unit.functions.get(p.unit.main) {
        None => p.fail("there is no main"),
        Some(f) if f.body.is_none() => p.fail("main is never written"),
        Some(_) => Ok(p.unit),
    }
}

impl Parser {
    fn fail<T>(&self, why: impl Into<String>) -> Res<T> {
        Err((
            self.tokens[self.at.min(self.tokens.len() - 1)].1,
            why.into(),
        ))
    }

    fn peek(&self) -> &Tok {
        &self.tokens[self.at].0
    }

    fn after(&self, n: usize) -> &Tok {
        &self.tokens[(self.at + n).min(self.tokens.len() - 1)].0
    }

    fn sees(&self, op: &str) -> bool {
        matches!(self.peek(), Tok::Op(o) if *o == op)
    }

    fn op(&mut self, op: &str) -> bool {
        let is = self.sees(op);
        self.at += usize::from(is);
        is
    }

    fn need(&mut self, op: &str) -> Res<()> {
        if self.op(op) {
            return Ok(());
        }
        self.fail(format!("`{op}` was expected, not {}", self.said()))
    }

    fn said(&self) -> String {
        match self.peek() {
            Tok::Name(n) => format!("`{n}`"),
            Tok::Op(o) => format!("`{o}`"),
            Tok::Int(v) | Tok::Uint(v) => format!("`{v}`"),
            Tok::Float(v) => format!("`{v}`"),
            Tok::End => "the end".into(),
        }
    }

    fn word(&mut self, word: &str) -> bool {
        let is = matches!(self.peek(), Tok::Name(n) if **n == *word);
        self.at += usize::from(is);
        is
    }

    fn name(&mut self) -> Res<Arc<str>> {
        let Tok::Name(n) = self.peek().clone() else {
            return self.fail(format!("a name was expected, not {}", self.said()));
        };
        let spaced = format!(" {n} ");
        let kept = KEPT.contains(&spaced)
            || if self.unit.es3 { KEPT_3 } else { KEPT_1 }.contains(&spaced)
            || Type::named(&n, self.unit.es3).is_some();
        if kept {
            return self.fail(format!("`{n}` is a word of the language"));
        }
        if n.starts_with("gl_") {
            return self.fail(format!("`{n}` begins as only the language's names do"));
        }
        self.at += 1;
        Ok(n)
    }

    fn spend(&mut self, n: usize) -> Res<()> {
        self.budget.spend(n).or_else(|why| self.fail(why))
    }

    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        self.budget.enter().or_else(|why| self.fail(why))?;
        let done = f(self)?;
        self.budget.leave();
        Ok(done)
    }

    fn node(&mut self, ty: Type, kind: Kind) -> Res<Expr> {
        Expr::new(ty, kind, &mut self.budget).or_else(|why| self.fail(why))
    }

    fn find(&self, name: &str) -> Option<&Sym> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    fn put(&mut self, name: &Arc<str>, sym: Sym) -> Res<()> {
        let scope = self.scopes.last_mut();
        match scope.and_then(|s| s.insert(Arc::clone(name), sym)) {
            Some(_) => self.fail(format!("`{name}` is declared twice")),
            None => Ok(()),
        }
    }

    fn var(&mut self, name: &Arc<str>, ty: Type, store: Store) -> VarId {
        self.unit.vars.push(Var {
            name: Arc::clone(name),
            ty,
            store,
            value: None,
            location: None,
            flat: false,
            centroid: false,
            used: false,
        });
        self.unit.vars.len() - 1
    }

    fn known(&mut self, name: &str, ty: Type, store: Store) -> &mut Var {
        let v = self.var(&name.into(), ty, store);
        self.scopes[0].insert(name.into(), Sym::Var(v));
        &mut self.unit.vars[v]
    }

    fn given(&mut self) -> Res<()> {
        let vec = |n| Type::Vec(Num::Float, n);
        let (vertex, es3) = (self.unit.vertex, self.unit.es3);
        let colors = Type::Array(Arc::new(vec(4)), LIMITS.draw_buffers);
        let mut give = |name, ty, given, here: bool| {
            if here {
                self.known(name, ty, Store::Given(given));
            }
        };
        give("gl_Position", vec(4), Given::Position, vertex);
        give("gl_PointSize", FLOAT, Given::PointSize, vertex);
        give("gl_VertexID", INT, Given::VertexId, vertex && es3);
        give("gl_InstanceID", INT, Given::InstanceId, vertex && es3);
        give("gl_FragCoord", vec(4), Given::FragCoord, !vertex);
        give("gl_FrontFacing", BOOL, Given::FrontFacing, !vertex);
        give("gl_PointCoord", vec(2), Given::PointCoord, !vertex);
        give("gl_FragColor", vec(4), Given::FragColor, !vertex && !es3);
        give("gl_FragData", colors, Given::FragData, !vertex && !es3);
        give("gl_FragDepth", FLOAT, Given::FragDepth, !vertex && es3);
        let l = LIMITS;
        let mut limit = |name, value, here: bool| {
            if here {
                self.known(name, INT, Store::Const).value = Some([value].into());
            }
        };
        limit("gl_MaxVertexAttribs", l.attributes, true);
        limit("gl_MaxVertexUniformVectors", l.uniform_vectors, true);
        limit("gl_MaxFragmentUniformVectors", l.uniform_vectors, true);
        limit("gl_MaxVaryingVectors", l.varyings, !es3);
        limit("gl_MaxVertexOutputVectors", l.varyings, es3);
        limit("gl_MaxFragmentInputVectors", l.varyings, es3);
        limit("gl_MaxVertexTextureImageUnits", l.units, true);
        limit("gl_MaxTextureImageUnits", l.units, true);
        limit("gl_MaxCombinedTextureImageUnits", l.combined_units, true);
        limit("gl_MaxDrawBuffers", l.draw_buffers, true);
        limit("gl_MinProgramTexelOffset", -8i32 as u32, es3);
        limit("gl_MaxProgramTexelOffset", 7, es3);
        let name = "gl_DepthRangeParameters";
        let fields = ["near", "far", "diff"].map(|f| (f.to_owned(), FLOAT));
        let ty = self.structured(name, fields.into())?;
        self.scopes[0].insert(name.into(), Sym::Type(Arc::clone(&ty)));
        self.known("gl_DepthRange", Type::Struct(ty), Store::Uniform);
        Ok(())
    }

    fn precision(&mut self) -> bool {
        self.word("highp") || self.word("mediump") || self.word("lowp")
    }

    fn quals(&mut self) -> Res<Quals> {
        let mut q = Quals::default();
        loop {
            let Tok::Name(n) = self.peek().clone() else {
                return Ok(q);
            };
            let vertex = self.unit.vertex;
            match (&*n, self.unit.es3) {
                ("const", _) => q.konst = true,
                ("uniform", _) => q.uniform = true,
                ("invariant", _) => q.invariant = true,
                ("attribute", false) if vertex => q.input = true,
                ("varying", false) => (q.input, q.output) = (!vertex, vertex),
                ("in", true) => q.input = true,
                ("out", true) => q.output = true,
                ("flat", true) => q.flat = true,
                ("centroid", true) => q.centroid = true,
                ("smooth", true) => {}
                ("layout", true) => {
                    self.at += 1;
                    self.need("(")?;
                    self.layout(&mut q)?;
                    continue;
                }
                ("highp" | "mediump" | "lowp", _) => q.precise = true,
                _ => return Ok(q),
            }
            self.at += 1;
        }
    }

    fn layout(&mut self, q: &mut Quals) -> Res<()> {
        loop {
            let Tok::Name(n) = self.peek().clone() else {
                return self.fail("a layout names nothing");
            };
            self.at += 1;
            match &*n {
                "location" => {
                    self.need("=")?;
                    let e = self.pick()?;
                    match e.known() {
                        Some(v) if matches!(e.ty, INT | UINT) && v[0] < 1 << 31 => {
                            q.location = Some(v[0]);
                        }
                        _ => return self.fail("a location that is no whole number"),
                    }
                }
                "row_major" => q.rows = Some(true),
                "column_major" => q.rows = Some(false),
                "std140" | "shared" | "packed" => {}
                _ => return self.fail(format!("no layout is called `{n}`")),
            }
            if !self.op(",") {
                return self.need(")");
            }
        }
    }

    fn sees_type(&self) -> bool {
        match self.peek() {
            Tok::Name(n) => {
                &**n == "struct"
                    || Type::named(n, self.unit.es3).is_some()
                    || matches!(self.find(n), Some(Sym::Type(_)))
            }
            _ => false,
        }
    }

    /// The type of what is declared, `precise` if its precision was said.
    fn declared(&mut self, precise: bool) -> Res<Type> {
        let precise = self.precision() || precise || self.precise;
        let ty = self.ty()?;
        if !precise && !matches!(ty, Type::Struct(_)) && ty.holds().float {
            return self.fail("a float has no precision here");
        }
        Ok(ty)
    }

    fn ty(&mut self) -> Res<Type> {
        self.precision();
        let Tok::Name(n) = self.peek().clone() else {
            return self.fail(format!("a type was expected, not {}", self.said()));
        };
        self.at += 1;
        let base = if &*n == "struct" {
            self.nested(Self::structure)?
        } else if let Some(t) = Type::named(&n, self.unit.es3) {
            t
        } else if let Some(Sym::Type(s)) = self.find(&n) {
            Type::Struct(Arc::clone(s))
        } else {
            self.at -= 1;
            return self.fail(format!("`{n}` is no type"));
        };
        if self.unit.es3 && self.sees("[") && *self.after(1) != Tok::Op("]") {
            return self.sized(base);
        }
        Ok(base)
    }

    fn structured(&self, name: &str, fields: Fields) -> Res<Arc<Struct>> {
        let made = Struct::new(name, fields).or_else(|why| self.fail(why))?;
        Ok(Arc::new(made))
    }

    /// The members between braces, and whether each lies by rows. A block's say
    /// so themselves, or do as `block` does.
    fn members(&mut self, block: Option<bool>) -> Res<(Fields, Vec<bool>)> {
        let (mut fields, mut rows) = (Vec::new(), Vec::new());
        let mut names = HashSet::new();
        self.need("{")?;
        while !self.op("}") {
            let q = match block {
                Some(_) => self.quals()?,
                None => Quals::default(),
            };
            let ty = self.declared(q.precise)?;
            loop {
                let name = self.name()?;
                let ty = self.sized(ty.clone())?;
                if ty == Type::Void || block.is_some() && ty.holds().sampler {
                    return self.fail(format!("`{name}` cannot be a member"));
                }
                fields.push((name.to_string(), ty));
                rows.push(q.rows.or(block) == Some(true));
                if !names.insert(Arc::clone(&name)) {
                    return self.fail(format!("two members are called `{name}`"));
                }
                if !self.op(",") {
                    break;
                }
            }
            self.need(";")?;
        }
        if fields.is_empty() {
            return self.fail("a type of no members");
        }
        Ok((fields, rows))
    }

    fn structure(&mut self) -> Res<Type> {
        let name = if self.sees("{") {
            None
        } else {
            Some(self.name()?)
        };
        let (fields, _) = self.members(None)?;
        let said = name.as_deref().unwrap_or("").to_owned();
        let s = self.structured(&said, fields)?;
        if let Some(name) = name {
            self.put(&name, Sym::Type(Arc::clone(&s)))?;
        }
        Ok(Type::Struct(s))
    }

    fn sized(&mut self, ty: Type) -> Res<Type> {
        if !self.op("[") {
            return Ok(ty);
        }
        if matches!(ty, Type::Array(..)) {
            return self.fail("an array of arrays");
        }
        let e = self.pick()?;
        let n = e.known().filter(|_| matches!(e.ty, INT | UINT));
        let Some(n) = n.map(|v| v[0]).filter(|&n| n > 0 && n < 1 << 31) else {
            return self.fail("an array's size must be a whole number known now, and above zero");
        };
        self.need("]")?;
        Type::array(ty, n).or_else(|why| self.fail(why))
    }

    fn global(&mut self) -> Res<()> {
        if self.op(";") {
            return if self.unit.es3 {
                Ok(())
            } else {
                self.fail("a `;` with nothing before it")
            };
        }
        if self.word("precision") {
            return self.default_precision();
        }
        let q = self.quals()?;
        if self.op(";") && q.uniform {
            self.rows = q.rows.unwrap_or(self.rows);
            return Ok(());
        }
        if q.invariant && !self.sees_type() {
            loop {
                let Tok::Name(n) = self.peek().clone() else {
                    return self.fail("`invariant` of nothing");
                };
                if !matches!(self.find(&n), Some(Sym::Var(_))) {
                    return self.fail(format!("`{n}` is not declared"));
                }
                self.at += 1;
                if !self.op(",") {
                    return self.need(";");
                }
            }
        }
        if q.uniform && self.unit.es3 && *self.after(1) == Tok::Op("{") {
            return self.block(&q);
        }
        let ty = self.declared(q.precise)?;
        if self.op(";") {
            return Ok(());
        }
        let mut name = self.name()?;
        if self.sees("(") {
            if q.uniform || q.input || q.output || q.konst {
                return self.fail("a function with a variable's qualifiers");
            }
            return self.function(ty, name);
        }
        loop {
            let store = match &q {
                q if q.konst => Store::Const,
                q if q.uniform => Store::Uniform,
                q if q.input => Store::In,
                q if q.output => Store::Out,
                _ => Store::Global,
            };
            let ty = self.unsized_or(ty.clone())?;
            self.interface(&q, store, &ty)?;
            let (v, first) = self.declare(&q, store, ty, &name)?;
            if let Some(e) = first {
                if !matches!(store, Store::Global | Store::Const) {
                    return self.fail(format!("`{name}` cannot be given a value here"));
                }
                if e.known().is_none() {
                    return self.fail("a global's value must be known before the shader runs");
                }
                if store == Store::Global {
                    self.unit.first.push(Stmt::Let(v, Some(e)));
                }
            }
            if !self.op(",") {
                return self.need(";");
            }
            name = self.name()?;
        }
    }

    fn interface(&self, q: &Quals, store: Store, ty: &Type) -> Res<()> {
        let vertex = self.unit.vertex;
        let holds = ty.holds();
        if holds.sampler && store != Store::Uniform {
            return self.fail("a sampler can only be a uniform or a parameter");
        }
        if holds.sampler && ty.sampler().is_none() {
            return self.fail("a sampler in a structure is not built");
        }
        let (bools, whole) = (holds.bool, holds.whole);
        let made = matches!(ty, Type::Array(..) | Type::Struct(_));
        let refuse = |why: &str| self.fail(why.to_owned());
        match store {
            Store::In | Store::Out if bools => refuse("a boolean cannot go between stages"),
            Store::In if vertex && made => refuse("an attribute cannot be an array or a structure"),
            Store::In | Store::Out if !self.unit.es3 && whole => refuse("only floats can be this"),
            Store::In if !vertex && whole && !q.flat => refuse("an integer input must be flat"),
            Store::Out if vertex && self.unit.es3 && whole && !q.flat => {
                refuse("an integer output must be flat")
            }
            Store::Out if !vertex && (matches!(ty, Type::Mat(..) | Type::Struct(_))) => {
                refuse("a fragment's output cannot be this")
            }
            Store::Const | Store::Global if q.location.is_some() => refuse("a location of nothing"),
            _ => Ok(()),
        }
    }

    fn default_precision(&mut self) -> Res<()> {
        if !self.precision() {
            return self.fail("`precision` of none");
        }
        let ty = self.ty()?;
        self.precise |= ty == FLOAT;
        if !matches!(ty, FLOAT | INT | Type::Sampler(_)) {
            return self.fail("only float, int and samplers have a precision");
        }
        self.need(";")
    }

    /// The initializer gives the size, which is 0 until then.
    fn unsized_or(&mut self, ty: Type) -> Res<Type> {
        if self.unit.es3 && self.sees("[") && *self.after(1) == Tok::Op("]") {
            self.at += 2;
            return Ok(Type::Array(Arc::new(ty), 0));
        }
        self.sized(ty)
    }

    fn declare(
        &mut self,
        q: &Quals,
        store: Store,
        mut ty: Type,
        name: &Arc<str>,
    ) -> Res<(VarId, Option<Expr>)> {
        if ty == Type::Void {
            return self.fail(format!("`{name}` cannot be void"));
        }
        let mut first = None;
        if self.op("=") {
            let e = self.assignment()?;
            if let (Type::Array(t, 0), Type::Array(u, n)) = (&ty, &e.ty)
                && t == u
            {
                ty = Type::Array(Arc::clone(t), *n);
            }
            if e.ty != ty {
                return self.fail(format!("`{name}` is given a value of another type"));
            }
            if matches!(ty, Type::Array(..)) && !self.unit.es3 {
                return self.fail("an array cannot be given a value");
            }
            first = Some(e);
        }
        if matches!(ty, Type::Array(_, 0)) {
            return self.fail(format!("`{name}` is an array of no size"));
        }
        let value = match (store, &first) {
            (Store::Const, None) => {
                return self.fail(format!("`{name}` is constant, and has no value"));
            }
            (Store::Const, Some(e)) => e.known().cloned(),
            _ => None,
        };
        if store == Store::Const && value.is_none() {
            return self.fail(format!("`{name}` is constant, and its value is not"));
        }
        self.spend(ty.components())?;
        let v = self.var(name, ty, store);
        let var = &mut self.unit.vars[v];
        (var.value, var.location) = (value, q.location);
        (var.flat, var.centroid) = (q.flat, q.centroid);
        self.put(name, Sym::Var(v))?;
        Ok((v, first))
    }

    fn block(&mut self, q: &Quals) -> Res<()> {
        let name = self.name()?;
        let by_rows = q.rows.unwrap_or(self.rows);
        let (fields, rows) = self.members(Some(by_rows))?;
        let ty = self.structured(&name, fields)?;
        if ty.std140(|i| rows[i]).1 > LIMITS.block_bytes {
            return self.fail(format!("block `{name}` is too large"));
        }
        let b = self.unit.blocks.len();
        let instance = if self.sees(";") {
            None
        } else {
            Some(self.name()?)
        };
        if self.sees("[") {
            return self.fail("an array of blocks is not built");
        }
        self.need(";")?;
        self.unit.blocks.push(Block {
            ty: Arc::clone(&ty),
            rows,
        });
        match instance {
            Some(name) => {
                let v = self.var(&name, Type::Struct(ty), Store::Block(b, None));
                self.put(&name, Sym::Var(v))
            }
            None => {
                for (i, (name, t)) in ty.fields.iter().enumerate() {
                    let name: Arc<str> = name.as_str().into();
                    let v = self.var(&name, t.clone(), Store::Block(b, Some(i as u32)));
                    self.put(&name, Sym::Var(v))?;
                }
                Ok(())
            }
        }
    }

    fn function(&mut self, ret: Type, name: Arc<str>) -> Res<()> {
        self.need("(")?;
        if self.scopes.len() != 2 {
            return self.fail("a function inside another");
        }
        if ret.holds().sampler || !self.unit.es3 && matches!(ret, Type::Array(..)) {
            return self.fail("a function cannot return this");
        }
        let (mut params, mut called) = (Vec::new(), Vec::new());
        if self.word("void") && !self.sees(")") {
            return self.fail("a parameter cannot be void");
        }
        while !self.op(")") {
            if !params.is_empty() {
                self.need(",")?;
            }
            let konst = self.word("const");
            let way = match () {
                () if self.word("inout") => Way::InOut,
                () if self.word("out") => Way::Out,
                () => {
                    self.word("in");
                    Way::In
                }
            };
            if konst && way != Way::In {
                return self.fail("a constant parameter can only be `in`");
            }
            let ty = self.declared(false)?;
            let name = match self.peek() {
                Tok::Name(_) => Some(self.name()?),
                _ => None,
            };
            let ty = self.sized(ty)?;
            if ty == Type::Void || way != Way::In && ty.sampler().is_some() {
                return self.fail("a parameter cannot be this");
            }
            params.push((way, ty));
            called.push((name, konst));
        }
        let held = match self.scopes[1].get(&name) {
            Some(Sym::Functions(f)) => {
                let f = f.clone();
                self.spend(f.len())?;
                f
            }
            Some(_) => return self.fail(format!("`{name}` is declared twice")),
            None => Vec::new(),
        };
        let same = |f: &Function| {
            f.params
                .iter()
                .map(|p| &p.1)
                .eq(params.iter().map(|p| &p.1))
        };
        let known = held
            .iter()
            .copied()
            .find(|&f| same(&self.unit.functions[f]));
        let id = match known {
            Some(id) => {
                let f = &self.unit.functions[id];
                if f.ret != ret || f.params != params {
                    return self.fail(format!("`{name}` was declared otherwise"));
                }
                id
            }
            None => {
                self.unit.functions.push(Function {
                    params: params.clone(),
                    names: Vec::new(),
                    ret: ret.clone(),
                    body: None,
                });
                let id = self.unit.functions.len() - 1;
                let all = held.into_iter().chain([id]).collect();
                self.scopes[1].insert(Arc::clone(&name), Sym::Functions(all));
                id
            }
        };
        if &*name == "main" {
            if !params.is_empty() || ret != Type::Void {
                return self.fail("main takes nothing and returns nothing");
            }
            self.unit.main = id;
        }
        if self.op(";") {
            return Ok(());
        }
        if self.unit.functions[id].body.is_some() {
            return self.fail(format!("`{name}` is written twice"));
        }
        self.scopes.push(HashMap::new());
        let mut names = Vec::new();
        for ((way, ty), (name, konst)) in params.into_iter().zip(called) {
            let said = name.clone().unwrap_or_else(|| "".into());
            let store = if konst {
                Store::Const
            } else {
                Store::Param(way)
            };
            let v = self.var(&said, ty, store);
            if let Some(name) = name {
                self.put(&name, Sym::Var(v))?;
            }
            names.push(v);
        }
        self.unit.functions[id].names = names;
        self.unit.functions[id].body = Some(Vec::new());
        self.ret = ret;
        self.need("{")?;
        let precise = self.precise;
        if !self.unit.es3 {
            self.scopes.push(HashMap::new());
        }
        let body = self.rest()?;
        self.scopes.truncate(2);
        self.precise = precise;
        self.unit.functions[id].body = Some(body);
        Ok(())
    }

    fn rest(&mut self) -> Res<Vec<Stmt>> {
        let mut out = Vec::new();
        while !self.op("}") {
            if *self.peek() == Tok::End {
                return self.fail("a `{` with no end");
            }
            out.push(self.stmt()?);
        }
        Ok(out)
    }

    fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        self.scopes.push(HashMap::new());
        let precise = self.precise;
        let done = f(self);
        self.precise = precise;
        self.scopes.pop();
        done
    }

    fn sees_declaration(&self) -> bool {
        match self.peek() {
            Tok::Name(n)
                if matches!(&**n, "const" | "highp" | "mediump" | "lowp" | "precision") =>
            {
                true
            }
            _ if !self.sees_type() => false,
            _ => {
                // A constructor begins as a declaration does.
                let mut i = 1;
                if *self.after(1) == Tok::Op("[") {
                    while *self.after(i) != Tok::Op("]") && *self.after(i) != Tok::End {
                        i += 1;
                    }
                    i += 1;
                }
                *self.after(i) != Tok::Op("(")
            }
        }
    }

    fn declaration(&mut self) -> Res<Stmt> {
        if self.word("precision") {
            self.default_precision()?;
            return Ok(Stmt::Block(Vec::new()));
        }
        let q = self.quals()?;
        if q.uniform || q.input || q.output || q.flat || q.centroid || q.location.is_some() {
            return self.fail("only a global can be this");
        }
        let base = self.declared(q.precise)?;
        let mut out = Vec::new();
        if self.op(";") {
            return Ok(Stmt::Block(out));
        }
        loop {
            let name = self.name()?;
            let ty = self.unsized_or(base.clone())?;
            let store = if q.konst { Store::Const } else { Store::Local };
            self.interface(&q, store, &ty)?;
            let (v, first) = self.declare(&q, store, ty, &name)?;
            if store == Store::Local {
                out.push(Stmt::Let(v, first));
            }
            if !self.op(",") {
                self.need(";")?;
                return Ok(Stmt::Block(out));
            }
        }
    }

    fn boolean(&mut self) -> Res<Expr> {
        let e = self.expr()?;
        if e.ty != BOOL {
            return self.fail("a condition must be a boolean");
        }
        Ok(e)
    }

    fn test(&mut self) -> Res<Expr> {
        if !self.sees_declaration() {
            return self.boolean();
        }
        let ty = self.declared(false)?;
        let name = self.name()?;
        let (v, first) = self.declare(&Quals::default(), Store::Local, ty.clone(), &name)?;
        let Some(first) = first.filter(|_| ty == BOOL) else {
            return self.fail("a condition must be a boolean with a value");
        };
        let to = self.node(ty.clone(), Kind::Var(v))?;
        self.node(ty, Kind::Assign(None, Box::new(to), Box::new(first)))
    }

    fn looped(&mut self) -> Res<Box<Stmt>> {
        self.loops += 1;
        let body = self.scoped(Self::stmt);
        self.loops -= 1;
        body.map(Box::new)
    }

    fn stmt(&mut self) -> Res<Stmt> {
        self.nested(Self::statement)
    }

    fn statement(&mut self) -> Res<Stmt> {
        if self.op("{") {
            return self.scoped(Self::rest).map(Stmt::Block);
        }
        if self.op(";") {
            return Ok(Stmt::Block(Vec::new()));
        }
        if self.sees_declaration() {
            return self.declaration();
        }
        let Tok::Name(n) = self.peek().clone() else {
            return self.value();
        };
        self.at += 1;
        match &*n {
            "if" => {
                self.need("(")?;
                let test = self.boolean()?;
                self.need(")")?;
                let yes = Box::new(self.scoped(Self::stmt)?);
                let no = match self.word("else") {
                    true => Some(Box::new(self.scoped(Self::stmt)?)),
                    false => None,
                };
                Ok(Stmt::If(test, yes, no))
            }
            "while" => self.scoped(|p| {
                p.need("(")?;
                let test = p.test()?;
                p.need(")")?;
                let body = p.looped()?;
                Ok(Stmt::Loop {
                    first: Vec::new(),
                    test: Some(test),
                    step: None,
                    body,
                    test_last: false,
                })
            }),
            "do" => {
                let body = self.looped()?;
                if !self.word("while") {
                    return self.fail("a `do` with no `while`");
                }
                self.need("(")?;
                let test = self.boolean()?;
                self.need(")")?;
                self.need(";")?;
                Ok(Stmt::Loop {
                    first: Vec::new(),
                    test: Some(test),
                    step: None,
                    body,
                    test_last: true,
                })
            }
            "for" => self.scoped(|p| {
                p.need("(")?;
                let first = match () {
                    () if p.op(";") => Vec::new(),
                    () if p.sees_declaration() => vec![p.declaration()?],
                    () => vec![p.value()?],
                };
                let test = if p.sees(";") { None } else { Some(p.test()?) };
                p.need(";")?;
                let step = if p.sees(")") { None } else { Some(p.expr()?) };
                p.need(")")?;
                let body = p.looped()?;
                Ok(Stmt::Loop {
                    first,
                    test,
                    step,
                    body,
                    test_last: false,
                })
            }),
            "switch" if self.unit.es3 => self.scoped(Self::switch),
            "break" if self.loops + self.switches > 0 => self.end(Stmt::Break),
            "continue" if self.loops > 0 => self.end(Stmt::Continue),
            "break" | "continue" => self.fail(format!("a `{n}` out of any loop")),
            "discard" if !self.unit.vertex => self.end(Stmt::Discard),
            "return" => {
                let value = if self.sees(";") {
                    None
                } else {
                    Some(self.expr()?)
                };
                let ty = value.as_ref().map_or(Type::Void, |v| v.ty.clone());
                if ty != self.ret || value.is_some() && ty == Type::Void {
                    return self.fail("what is returned is not what the function returns");
                }
                self.end(Stmt::Return(value))
            }
            "case" | "default" if self.unit.es3 => {
                self.fail(format!("a `{n}` out of any `switch`"))
            }
            _ => {
                self.at -= 1;
                self.value()
            }
        }
    }

    fn end(&mut self, s: Stmt) -> Res<Stmt> {
        self.need(";")?;
        Ok(s)
    }

    fn value(&mut self) -> Res<Stmt> {
        let e = self.expr()?;
        self.end(Stmt::Do(e))
    }

    fn switch(&mut self) -> Res<Stmt> {
        self.need("(")?;
        let of = self.expr()?;
        if !matches!(of.ty, INT | UINT) {
            return self.fail("a `switch` must be of a whole number");
        }
        self.need(")")?;
        self.need("{")?;
        self.switches += 1;
        let mut cases: Vec<(Vec<Option<u32>>, Vec<Stmt>)> = Vec::new();
        let mut seen = HashSet::new();
        while !self.op("}") {
            let label = if self.word("default") {
                None
            } else if self.word("case") {
                let e = self.expr()?;
                match e.known().filter(|_| e.ty == of.ty) {
                    Some(v) => Some(v[0]),
                    None => return self.fail("a label must be a constant of the `switch`'s type"),
                }
            } else {
                if *self.peek() == Tok::End {
                    return self.fail("a `switch` with no end");
                }
                let s = self.stmt()?;
                match cases.last_mut() {
                    Some(c) => c.1.push(s),
                    None => return self.fail("a statement before any label"),
                }
                continue;
            };
            self.need(":")?;
            if !seen.insert(label) {
                return self.fail("two labels are the same");
            }
            match cases.last_mut().filter(|c| c.1.is_empty()) {
                Some(c) => c.0.push(label),
                None => cases.push((vec![label], Vec::new())),
            }
        }
        self.switches -= 1;
        if cases.last().is_some_and(|c| c.1.is_empty()) {
            return self.fail("a label with nothing after it");
        }
        Ok(Stmt::Switch(of, cases))
    }

    fn expr(&mut self) -> Res<Expr> {
        let mut e = self.assignment()?;
        while self.op(",") {
            let next = self.assignment()?;
            e = self.node(next.ty.clone(), Kind::Then(Box::new(e), Box::new(next)))?;
        }
        Ok(e)
    }

    fn place(&mut self, e: &Expr) -> Res<()> {
        let mut at = e;
        loop {
            match &at.kind {
                Kind::Swizzle(inner, s) => {
                    if s.iter().enumerate().any(|(i, c)| s[..i].contains(c)) {
                        return self.fail("a component written twice");
                    }
                    at = inner;
                }
                Kind::Field(inner, _) | Kind::Index(inner, _) => at = inner,
                _ => break,
            }
        }
        let Kind::Var(v) = at.kind else {
            return self.fail("this cannot be written to");
        };
        let store = self.unit.vars[v].store;
        let writable = match store {
            Store::Local | Store::Global | Store::Param(_) | Store::Out => true,
            Store::Given(g) => matches!(
                g,
                Given::Position
                    | Given::PointSize
                    | Given::FragColor
                    | Given::FragData
                    | Given::FragDepth
            ),
            Store::Const | Store::Uniform | Store::Block(..) | Store::In => false,
        };
        if !writable || e.ty.sampler().is_some() {
            let name = Arc::clone(&self.unit.vars[v].name);
            return self.fail(format!("`{name}` cannot be written to"));
        }
        if let Store::Given(g @ (Given::FragColor | Given::FragData)) = store
            && *self.colour.get_or_insert(g) != g
        {
            return self.fail("both `gl_FragColor` and `gl_FragData` are written");
        }
        Ok(())
    }

    fn assignment(&mut self) -> Res<Expr> {
        let to = self.pick()?;
        let Tok::Op(o) = *self.peek() else {
            return Ok(to);
        };
        let with = match o {
            "=" => None,
            _ if Bin::of(o).is_some() => return Ok(to),
            _ => match o.strip_suffix('=').and_then(Bin::of) {
                Some((b, _)) => Some(b),
                None => return Ok(to),
            },
        };
        self.at += 1;
        self.place(&to)?;
        let value = self.nested(Self::assignment)?;
        let ty = match with {
            None => value.ty.clone(),
            Some(b) => self.binary_type(b, &to.ty, &value.ty)?,
        };
        if ty != to.ty || matches!(ty, Type::Array(..)) && !self.unit.es3 {
            return self.fail("a value of another type than what it is given to");
        }
        self.node(ty, Kind::Assign(with, Box::new(to), Box::new(value)))
    }

    fn pick(&mut self) -> Res<Expr> {
        self.nested(Self::picked)
    }

    fn picked(&mut self) -> Res<Expr> {
        let c = self.binary(0)?;
        if !self.op("?") {
            return Ok(c);
        }
        let a = self.expr()?;
        self.need(":")?;
        let b = self.assignment()?;
        if c.ty != BOOL || a.ty != b.ty || matches!(a.ty, Type::Array(..)) && !self.unit.es3 {
            return self.fail("`?:` takes a boolean and two values of one type");
        }
        self.node(
            a.ty.clone(),
            Kind::Pick(Box::new(c), Box::new(a), Box::new(b)),
        )
    }

    fn binary(&mut self, least: u8) -> Res<Expr> {
        let mut e = self.unary()?;
        while let Tok::Op(o) = *self.peek() {
            let Some((b, level)) = Bin::of(o).filter(|b| b.1 >= least) else {
                break;
            };
            self.at += 1;
            let r = self.binary(level + 1)?;
            let ty = self.binary_type(b, &e.ty, &r.ty)?;
            e = self.node(ty, Kind::Binary(b, Box::new(e), Box::new(r)))?;
        }
        Ok(e)
    }

    fn binary_type(&self, op: Bin, a: &Type, b: &Type) -> Res<Type> {
        let whole = |t: &Type| matches!(t, Type::Vec(Num::Int | Num::Uint, _));
        let opaque = |t: &Type| *t == Type::Void || t.holds().sampler;
        let found = match (op, a, b) {
            (Bin::Both | Bin::Either | Bin::Differ, a, b) => {
                (*a == BOOL && *b == BOOL).then_some(BOOL)
            }
            (Bin::Eq | Bin::Ne, a, b) => {
                (a == b && !opaque(a) && (self.unit.es3 || !a.holds().array)).then_some(BOOL)
            }
            (Bin::Lt | Bin::Gt | Bin::Le | Bin::Ge, a, b) => {
                (a == b && a.is_scalar() && *a != BOOL).then_some(BOOL)
            }
            (Bin::Shl | Bin::Shr, Type::Vec(_, n), Type::Vec(_, m)) => {
                let fits = m == n || *m == 1;
                (self.unit.es3 && whole(a) && whole(b) && fits).then(|| a.clone())
            }
            (Bin::Rem | Bin::And | Bin::Or | Bin::Xor, ..) if !self.unit.es3 || !whole(a) => None,
            (Bin::Mul, Type::Mat(c, r), Type::Vec(Num::Float, n @ 2..)) => {
                (c == n).then_some(Type::Vec(Num::Float, *r))
            }
            (Bin::Mul, Type::Vec(Num::Float, n @ 2..), Type::Mat(c, r)) => {
                (r == n).then_some(Type::Vec(Num::Float, *c))
            }
            (Bin::Mul, Type::Mat(c, r), Type::Mat(d, s)) => (c == s).then_some(Type::Mat(*d, *r)),
            (_, Type::Mat(..), Type::Mat(..)) => (a == b).then(|| a.clone()),
            (_, Type::Mat(..), Type::Vec(Num::Float, 1)) => Some(a.clone()),
            (_, Type::Vec(Num::Float, 1), Type::Mat(..)) => Some(b.clone()),
            (_, Type::Vec(x, n), Type::Vec(y, m)) if x == y && *x != Num::Bool => match (n, m) {
                _ if n == m => Some(a.clone()),
                (_, 1) => Some(a.clone()),
                (1, _) => Some(b.clone()),
                _ => None,
            },
            _ => None,
        };
        match found {
            Some(t) => Ok(t),
            None => self.fail("an operator between types it does not take"),
        }
    }

    fn unary(&mut self) -> Res<Expr> {
        let Tok::Op(o) = *self.peek() else {
            return self.postfix();
        };
        if !matches!(o, "+" | "-" | "!" | "~" | "++" | "--") {
            return self.postfix();
        }
        self.at += 1;
        let e = self.nested(Self::unary)?;
        let numeric = e.ty.num().is_some_and(|n| n != Num::Bool);
        let whole = matches!(e.ty, Type::Vec(Num::Int | Num::Uint, _));
        let fits = match o {
            "!" => e.ty == BOOL,
            "~" => whole && self.unit.es3,
            _ => numeric,
        };
        if !fits {
            return self.fail(format!("`{o}` of a type it does not take"));
        }
        let ty = e.ty.clone();
        let kind = match o {
            "+" => return Ok(e),
            "-" => Kind::Unary(Un::Neg, Box::new(e)),
            "!" => Kind::Unary(Un::Not, Box::new(e)),
            "~" => Kind::Unary(Un::Flip, Box::new(e)),
            _ => {
                self.place(&e)?;
                Kind::Step {
                    up: o == "++",
                    before: true,
                    of: Box::new(e),
                }
            }
        };
        self.node(ty, kind)
    }

    fn postfix(&mut self) -> Res<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.op("[") {
                let i = self.expr()?;
                self.need("]")?;
                let (ty, n) = match &e.ty {
                    Type::Array(t, n) => ((**t).clone(), *n),
                    Type::Vec(num, n @ 2..) => (Type::Vec(*num, 1), u32::from(*n)),
                    Type::Mat(c, r) => (Type::Vec(Num::Float, *r), u32::from(*c)),
                    _ => return self.fail("`[]` of what holds nothing"),
                };
                if !matches!(i.ty, INT | UINT) {
                    return self.fail("an index must be a whole number");
                }
                if i.known().is_some_and(|v| v[0] >= n) {
                    return self.fail("an index past the end");
                }
                e = self.node(ty, Kind::Index(Box::new(e), Box::new(i)))?;
            } else if self.op(".") {
                let Tok::Name(n) = self.peek().clone() else {
                    return self.fail("a `.` with no name after it");
                };
                self.at += 1;
                e = self.member(e, &n)?;
            } else if self.sees("++") || self.sees("--") {
                let up = self.op("++");
                self.at += usize::from(!up);
                if e.ty.num().is_none_or(|n| n == Num::Bool) {
                    return self.fail("`++` and `--` take numbers");
                }
                self.place(&e)?;
                let ty = e.ty.clone();
                let of = Box::new(e);
                let before = false;
                e = self.node(ty, Kind::Step { up, before, of })?;
            } else {
                return Ok(e);
            }
        }
    }

    fn member(&mut self, e: Expr, name: &str) -> Res<Expr> {
        match &e.ty {
            Type::Struct(s) => {
                let Some(i) = s.fields.iter().position(|f| f.0 == name) else {
                    return self.fail(format!("no member is called `{name}`"));
                };
                self.node(s.fields[i].1.clone(), Kind::Field(Box::new(e), i as u32))
            }
            Type::Vec(num, n @ 2..) => {
                let sets = ["xyzw", "rgba", "stpq"];
                let of = |set: &&str| {
                    name.chars()
                        .map(|c| set.find(c).map(|i| i as u8))
                        .collect::<Option<Vec<u8>>>()
                };
                let swizzle = sets
                    .iter()
                    .find_map(of)
                    .filter(|s| s.len() <= 4 && s.iter().all(|c| c < n));
                let Some(swizzle) = swizzle else {
                    return self.fail(format!("`.{name}` names no components"));
                };
                let ty = Type::Vec(*num, swizzle.len() as u8);
                self.node(ty, Kind::Swizzle(Box::new(e), swizzle))
            }
            Type::Array(_, n) if name == "length" && self.unit.es3 => {
                let n = *n;
                self.need("(")?;
                self.need(")")?;
                self.node(INT, Kind::Const([n].into()))
            }
            _ => self.fail(format!("`.{name}` of what has no members")),
        }
    }

    fn args(&mut self) -> Res<Vec<Expr>> {
        let mut out = Vec::new();
        if self.op(")") {
            return Ok(out);
        }
        if self.word("void") {
            self.need(")")?;
            return Ok(out);
        }
        loop {
            out.push(self.assignment()?);
            if !self.op(",") {
                self.need(")")?;
                return Ok(out);
            }
        }
    }

    fn primary(&mut self) -> Res<Expr> {
        let tok = self.peek().clone();
        self.at += 1;
        let mut konst = |ty, v: u32| self.node(ty, Kind::Const([v].into()));
        let name = match tok {
            Tok::Int(v) => return konst(INT, v),
            Tok::Uint(v) => return konst(UINT, v),
            Tok::Float(v) => return konst(FLOAT, v.to_bits()),
            Tok::Op("(") => {
                let e = self.expr()?;
                self.need(")")?;
                return Ok(e);
            }
            Tok::Name(n) => n,
            Tok::Op(_) | Tok::End => {
                self.at -= 1;
                return self.fail(format!("a value was expected, not {}", self.said()));
            }
        };
        if matches!(&*name, "true" | "false") {
            return konst(BOOL, u32::from(&*name == "true"));
        }
        self.at -= 1;
        if self.sees_type() {
            return self.constructor();
        }
        self.at += 1;
        if self.op("(") {
            let args = self.args()?;
            return self.call(&name, args);
        }
        match self.find(&name) {
            Some(&Sym::Var(v)) => {
                let var = &mut self.unit.vars[v];
                var.used = true;
                let kind = var.value.clone().map_or(Kind::Var(v), Kind::Const);
                let ty = var.ty.clone();
                self.node(ty, kind)
            }
            Some(_) => self.fail(format!("`{name}` is no variable")),
            None => {
                self.at -= 1;
                self.fail(format!("`{name}` is not declared"))
            }
        }
    }

    fn constructor(&mut self) -> Res<Expr> {
        let base = self.ty()?;
        let mut ty = self.unsized_or(base)?;
        self.need("(")?;
        let args = self.args()?;
        let types: Vec<&Type> = args.iter().map(|a| &a.ty).collect();
        let total: usize = types.iter().map(|t| t.components()).sum();
        let plain = types.iter().all(|t| t.num().is_some());
        let last = types.last().map_or(0, |t| t.components());
        let fits = match &mut ty {
            Type::Array(t, n) => {
                if *n == 0 {
                    *n = args.len() as u32;
                }
                self.unit.es3 && args.len() == *n as usize && types.iter().all(|a| **a == **t)
            }
            Type::Struct(s) => types.iter().copied().eq(s.fields.iter().map(|f| &f.1)),
            Type::Vec(_, 1) => args.len() == 1 && plain,
            Type::Vec(_, n) => {
                let n = usize::from(*n);
                plain && (args.len() == 1 && total == 1 || total >= n && total - last < n)
            }
            Type::Mat(c, r) => {
                let matrix = types.iter().any(|t| matches!(t, Type::Mat(..)));
                plain
                    && match args.len() {
                        1 if matrix => self.unit.es3,
                        1 if total == 1 => true,
                        _ => {
                            !matrix
                                && total >= usize::from(*c * *r)
                                && total - last < usize::from(*c * *r)
                        }
                    }
            }
            Type::Void | Type::Sampler(_) => false,
        };
        if !fits {
            return self.fail("a constructor given what it cannot be made of");
        }
        if let Type::Array(t, n) = ty {
            ty = Type::array((*t).clone(), n).or_else(|why| self.fail(why))?;
        }
        self.node(ty, Kind::Make(args))
    }

    fn call(&mut self, name: &Arc<str>, args: Vec<Expr>) -> Res<Expr> {
        let types: Vec<Type> = args.iter().map(|a| a.ty.clone()).collect();
        if let Some(Sym::Functions(ids)) = self.find(name) {
            let ids = ids.clone();
            self.spend(ids.len())?;
            let fits = |f: &&FnId| {
                self.unit.functions[**f]
                    .params
                    .iter()
                    .map(|p| &p.1)
                    .eq(&types)
            };
            if let Some(&f) = ids.iter().find(fits) {
                let ways: Vec<Way> = self.unit.functions[f].params.iter().map(|p| p.0).collect();
                for (a, way) in args.iter().zip(ways) {
                    if way != Way::In {
                        self.place(a)?;
                    }
                }
                let ty = self.unit.functions[f].ret.clone();
                return self.node(ty, Kind::Call(f, args));
            }
        } else if self.find(name).is_some() {
            return self.fail(format!("`{name}` is no function"));
        }
        let found = builtin::call(name, &types, self.unit.es3, self.unit.vertex);
        let Some((call, ty)) = found else {
            return self.fail(format!("no function `{name}` takes these"));
        };
        if &**name == "modf" {
            self.place(&args[1])?;
        }
        // An offset is the last argument but for a bias.
        if let Call::Texture(tex) = call
            && tex.offset
            && args[args.len() - 1 - usize::from(tex.lod == Lod::Bias)]
                .known()
                .is_none()
        {
            return self.fail("an offset must be known before the shader runs");
        }
        self.node(ty, Kind::Given(call, args))
    }
}
