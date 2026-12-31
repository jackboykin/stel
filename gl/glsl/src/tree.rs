use std::sync::Arc;

use super::budget::{Budget, CHAIN};
use super::builtin::Call;
use super::fold::fold;
use super::ty::{Struct, Type};

pub(crate) type VarId = usize;
pub(crate) type FnId = usize;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Way {
    In,
    Out,
    InOut,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Given {
    Position,
    PointSize,
    VertexId,
    InstanceId,
    FragCoord,
    FrontFacing,
    PointCoord,
    FragColor,
    FragData,
    FragDepth,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Store {
    Local,
    Param(Way),
    Global,
    Const,
    Uniform,
    Block(usize, Option<u32>),
    In,
    Out,
    Given(Given),
}

pub(crate) struct Var {
    pub name: Arc<str>,
    pub ty: Type,
    pub store: Store,
    pub value: Option<Arc<[u32]>>,
    pub location: Option<u32>,
    pub flat: bool,
    pub centroid: bool,
    pub used: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Un {
    Neg,
    Not,
    Flip,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Bin {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Both,
    Either,
    Differ,
}

impl Bin {
    pub(crate) fn of(op: &str) -> Option<(Self, u8)> {
        Some(match op {
            "+" => (Self::Add, 9),
            "-" => (Self::Sub, 9),
            "*" => (Self::Mul, 10),
            "/" => (Self::Div, 10),
            "%" => (Self::Rem, 10),
            "&" => (Self::And, 5),
            "|" => (Self::Or, 3),
            "^" => (Self::Xor, 4),
            "<<" => (Self::Shl, 8),
            ">>" => (Self::Shr, 8),
            "==" => (Self::Eq, 6),
            "!=" => (Self::Ne, 6),
            "<" => (Self::Lt, 7),
            ">" => (Self::Gt, 7),
            "<=" => (Self::Le, 7),
            ">=" => (Self::Ge, 7),
            "&&" => (Self::Both, 2),
            "||" => (Self::Either, 0),
            "^^" => (Self::Differ, 1),
            _ => return None,
        })
    }
}

#[derive(Debug)]
pub(crate) struct Expr {
    pub ty: Type,
    pub kind: Kind,
    deep: u32,
}

#[derive(Debug)]
pub(crate) enum Kind {
    Const(Arc<[u32]>),
    Var(VarId),
    Field(Box<Expr>, u32),
    Index(Box<Expr>, Box<Expr>),
    Swizzle(Box<Expr>, Vec<u8>),
    Unary(Un, Box<Expr>),
    Binary(Bin, Box<Expr>, Box<Expr>),
    Assign(Option<Bin>, Box<Expr>, Box<Expr>),
    Step {
        up: bool,
        before: bool,
        of: Box<Expr>,
    },
    Pick(Box<Expr>, Box<Expr>, Box<Expr>),
    Then(Box<Expr>, Box<Expr>),
    Make(Vec<Expr>),
    Call(FnId, Vec<Expr>),
    Given(Call, Vec<Expr>),
}

impl Kind {
    fn parts(&self) -> (&[Expr], [Option<&Expr>; 3]) {
        match self {
            Self::Const(_) | Self::Var(_) => (&[], [None; 3]),
            Self::Field(e, _) | Self::Swizzle(e, _) | Self::Unary(_, e) => {
                (&[], [Some(e), None, None])
            }
            Self::Step { of, .. } => (&[], [Some(of), None, None]),
            Self::Index(a, b)
            | Self::Binary(_, a, b)
            | Self::Assign(_, a, b)
            | Self::Then(a, b) => (&[], [Some(a), Some(b), None]),
            Self::Pick(a, b, c) => (&[], [Some(a), Some(b), Some(c)]),
            Self::Make(of) | Self::Call(_, of) | Self::Given(_, of) => (of, [None; 3]),
        }
    }
}

impl Expr {
    pub(crate) fn new(ty: Type, kind: Kind, budget: &mut Budget) -> Result<Self, &'static str> {
        let kind = match fold(&ty, &kind) {
            Some(v) => {
                budget.spend(v.len())?;
                Kind::Const(v)
            }
            None => kind,
        };
        let (all, some) = kind.parts();
        let deep = all
            .iter()
            .chain(some.into_iter().flatten())
            .map(|e| e.deep)
            .max();
        let deep = deep.map_or(0, |d| d + 1);
        if deep > CHAIN {
            return Err("an expression too deep");
        }
        Ok(Self { ty, kind, deep })
    }

    pub(crate) fn known(&self) -> Option<&Arc<[u32]>> {
        match &self.kind {
            Kind::Const(v) => Some(v),
            _ => None,
        }
    }

    pub(crate) fn is_pure(&self) -> bool {
        match &self.kind {
            Kind::Const(_) | Kind::Var(_) => true,
            Kind::Field(e, _) | Kind::Swizzle(e, _) | Kind::Unary(_, e) => e.is_pure(),
            Kind::Binary(_, a, b) => a.is_pure() && b.is_pure(),
            Kind::Make(of) => of.iter().all(Self::is_pure),
            _ => false,
        }
    }

    pub(crate) fn root(&self) -> Option<VarId> {
        match &self.kind {
            Kind::Var(v) => Some(*v),
            Kind::Field(e, _) | Kind::Index(e, _) | Kind::Swizzle(e, _) => e.root(),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(crate) enum Stmt {
    Block(Vec<Self>),
    Let(VarId, Option<Expr>),
    Do(Expr),
    If(Expr, Box<Self>, Option<Box<Self>>),
    Loop {
        first: Vec<Self>,
        test: Option<Expr>,
        step: Option<Expr>,
        body: Box<Self>,
        test_last: bool,
    },
    Switch(Expr, Vec<(Vec<Option<u32>>, Vec<Self>)>),
    Break,
    Continue,
    Return(Option<Expr>),
    Discard,
}

pub(crate) struct Function {
    pub params: Vec<(Way, Type)>,
    pub names: Vec<VarId>,
    pub ret: Type,
    pub body: Option<Vec<Stmt>>,
}

pub(crate) struct Block {
    pub ty: Arc<Struct>,
    pub rows: Vec<bool>,
}

pub struct Unit {
    pub(crate) vertex: bool,
    pub(crate) es3: bool,
    pub(crate) vars: Vec<Var>,
    pub(crate) functions: Vec<Function>,
    pub(crate) blocks: Vec<Block>,
    pub(crate) first: Vec<Stmt>,
    pub(crate) main: FnId,
}
