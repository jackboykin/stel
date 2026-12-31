use stel_compiler::spirv_defs as spv;

use super::tree::Bin;
use super::ty::{BOOL, Dim, FLOAT, INT, Num, Sampler, Type, UINT};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Lod {
    Auto,
    Bias,
    Level,
    Grad,
    Fetch,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Tex {
    pub sampler: Sampler,
    pub lod: Lod,
    pub by: Option<u8>,
    pub offset: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Call {
    Std(u32),
    Op(u16),
    Compare(Bin),
    Choose,
    CompMult,
    Texture(Tex),
    Size,
}

pub(crate) fn call(name: &str, a: &[Type], es3: bool, vertex: bool) -> Option<(Call, Type)> {
    let first = a.first()?;
    if let Type::Sampler(s) = first {
        return texture(name, *s, a, es3, vertex);
    }
    let num = first.num()?;
    let same = a.iter().all(|t| t == first);
    let loose = same || a[1..].iter().all(|t| *t == Type::Vec(num, 1));
    let std = |i| Some((Call::Std(i), first.clone()));
    let std_to = |i, t: Type| Some((Call::Std(i), t));

    if let Type::Vec(Num::Float, k) = *first {
        let found = match (name, a.len()) {
            ("radians", 1) => spv::GLSL_STD_450_RADIANS,
            ("degrees", 1) => spv::GLSL_STD_450_DEGREES,
            ("sin", 1) => spv::GLSL_STD_450_SIN,
            ("cos", 1) => spv::GLSL_STD_450_COS,
            ("tan", 1) => spv::GLSL_STD_450_TAN,
            ("asin", 1) => spv::GLSL_STD_450_ASIN,
            ("acos", 1) => spv::GLSL_STD_450_ACOS,
            ("atan", 1) => spv::GLSL_STD_450_ATAN,
            ("atan", 2) if same => spv::GLSL_STD_450_ATAN2,
            ("exp", 1) => spv::GLSL_STD_450_EXP,
            ("log", 1) => spv::GLSL_STD_450_LOG,
            ("exp2", 1) => spv::GLSL_STD_450_EXP2,
            ("log2", 1) => spv::GLSL_STD_450_LOG2,
            ("pow", 2) if same => spv::GLSL_STD_450_POW,
            ("sqrt", 1) => spv::GLSL_STD_450_SQRT,
            ("inversesqrt", 1) => spv::GLSL_STD_450_INVERSESQRT,
            ("abs", 1) => spv::GLSL_STD_450_FABS,
            ("sign", 1) => spv::GLSL_STD_450_FSIGN,
            ("floor", 1) => spv::GLSL_STD_450_FLOOR,
            ("ceil", 1) => spv::GLSL_STD_450_CEIL,
            ("fract", 1) => spv::GLSL_STD_450_FRACT,
            ("min", 2) if loose => spv::GLSL_STD_450_FMIN,
            ("max", 2) if loose => spv::GLSL_STD_450_FMAX,
            ("clamp", 3) if loose => spv::GLSL_STD_450_FCLAMP,
            ("mix", 3) if a[1] == *first && (same || a[2] == FLOAT) => spv::GLSL_STD_450_FMIX,
            ("normalize", 1) => spv::GLSL_STD_450_NORMALIZE,
            ("cross", 2) if same && k == 3 => spv::GLSL_STD_450_CROSS,
            ("faceforward", 3) if same => spv::GLSL_STD_450_FACEFORWARD,
            ("reflect", 2) if same => spv::GLSL_STD_450_REFLECT,
            ("refract", 3) if a[1] == *first && a[2] == FLOAT => spv::GLSL_STD_450_REFRACT,
            _ if !es3 => 0,
            ("sinh", 1) => spv::GLSL_STD_450_SINH,
            ("cosh", 1) => spv::GLSL_STD_450_COSH,
            ("tanh", 1) => spv::GLSL_STD_450_TANH,
            ("asinh", 1) => spv::GLSL_STD_450_ASINH,
            ("acosh", 1) => spv::GLSL_STD_450_ACOSH,
            ("atanh", 1) => spv::GLSL_STD_450_ATANH,
            ("trunc", 1) => spv::GLSL_STD_450_TRUNC,
            ("round", 1) => spv::GLSL_STD_450_ROUND,
            ("roundEven", 1) => spv::GLSL_STD_450_ROUNDEVEN,
            ("modf", 2) if same => spv::GLSL_STD_450_MODF,
            _ => 0,
        };
        if found != 0 {
            return std(found);
        }
    }

    let op = |i, t: Type| Some((Call::Op(i), t));
    let like = |n| Type::Vec(n, first.components() as u8);
    let compare =
        |by| (same && first.components() > 1).then(|| (Call::Compare(by), like(Num::Bool)));
    let signed = num == Num::Int;
    let whole = signed || num == Num::Uint;
    let pick = |s, u| std(if signed { s } else { u });
    let pair = Type::Vec(Num::Float, 2);
    match (name, a) {
        ("step", [e, x @ Type::Vec(Num::Float, _)]) if e == x || *e == FLOAT => {
            std_to(spv::GLSL_STD_450_STEP, x.clone())
        }
        ("smoothstep", [e, f, x @ Type::Vec(Num::Float, _)])
            if e == f && (e == x || *e == FLOAT) =>
        {
            std_to(spv::GLSL_STD_450_SMOOTHSTEP, x.clone())
        }
        ("length", [Type::Vec(Num::Float, _)]) => std_to(spv::GLSL_STD_450_LENGTH, FLOAT),
        ("distance", [Type::Vec(Num::Float, _), _]) if same => {
            std_to(spv::GLSL_STD_450_DISTANCE, FLOAT)
        }
        ("dot", [Type::Vec(Num::Float, _), _]) if same => op(spv::OPDOT, FLOAT),
        ("mod", [Type::Vec(Num::Float, _), _]) if loose => op(spv::OPFMOD, first.clone()),
        ("dFdx", [Type::Vec(Num::Float, _)]) if !vertex => op(spv::OPDPDX, first.clone()),
        ("dFdy", [Type::Vec(Num::Float, _)]) if !vertex => op(spv::OPDPDY, first.clone()),
        ("fwidth", [Type::Vec(Num::Float, _)]) if !vertex => op(spv::OPFWIDTH, first.clone()),
        ("matrixCompMult", [Type::Mat(..), _]) if same => Some((Call::CompMult, first.clone())),
        ("any", [Type::Vec(Num::Bool, 2..)]) => op(spv::OPANY, BOOL),
        ("all", [Type::Vec(Num::Bool, 2..)]) => op(spv::OPALL, BOOL),
        ("not", [Type::Vec(Num::Bool, 2..)]) => op(spv::OPLOGICALNOT, first.clone()),
        ("equal", [Type::Vec(..), _]) => compare(Bin::Eq),
        ("notEqual", [Type::Vec(..), _]) => compare(Bin::Ne),
        (_, [Type::Vec(Num::Bool, _), ..]) => None,
        ("lessThan", [Type::Vec(..), _]) => compare(Bin::Lt),
        ("lessThanEqual", [Type::Vec(..), _]) => compare(Bin::Le),
        ("greaterThan", [Type::Vec(..), _]) => compare(Bin::Gt),
        ("greaterThanEqual", [Type::Vec(..), _]) => compare(Bin::Ge),
        _ if !es3 => None,
        ("mix", [Type::Vec(Num::Float, k), y, Type::Vec(Num::Bool, m)]) if y == first && k == m => {
            Some((Call::Choose, first.clone()))
        }
        ("abs", [_]) if signed => std(spv::GLSL_STD_450_SABS),
        ("sign", [_]) if signed => std(spv::GLSL_STD_450_SSIGN),
        ("min", [_, _]) if whole && loose => pick(spv::GLSL_STD_450_SMIN, spv::GLSL_STD_450_UMIN),
        ("max", [_, _]) if whole && loose => pick(spv::GLSL_STD_450_SMAX, spv::GLSL_STD_450_UMAX),
        ("clamp", [_, _, _]) if whole && loose => {
            pick(spv::GLSL_STD_450_SCLAMP, spv::GLSL_STD_450_UCLAMP)
        }
        ("isnan", [Type::Vec(Num::Float, _)]) => op(spv::OPISNAN, like(Num::Bool)),
        ("isinf", [Type::Vec(Num::Float, _)]) => op(spv::OPISINF, like(Num::Bool)),
        ("floatBitsToInt", [Type::Vec(Num::Float, _)]) => op(spv::OPBITCAST, like(Num::Int)),
        ("floatBitsToUint", [Type::Vec(Num::Float, _)]) => op(spv::OPBITCAST, like(Num::Uint)),
        ("intBitsToFloat", [Type::Vec(Num::Int, _)])
        | ("uintBitsToFloat", [Type::Vec(Num::Uint, _)]) => op(spv::OPBITCAST, like(Num::Float)),
        ("packSnorm2x16", [t]) if *t == pair => std_to(spv::GLSL_STD_450_PACKSNORM2X16, UINT),
        ("packUnorm2x16", [t]) if *t == pair => std_to(spv::GLSL_STD_450_PACKUNORM2X16, UINT),
        ("packHalf2x16", [t]) if *t == pair => std_to(spv::GLSL_STD_450_PACKHALF2X16, UINT),
        ("unpackSnorm2x16", [UINT]) => std_to(spv::GLSL_STD_450_UNPACKSNORM2X16, pair),
        ("unpackUnorm2x16", [UINT]) => std_to(spv::GLSL_STD_450_UNPACKUNORM2X16, pair),
        ("unpackHalf2x16", [UINT]) => std_to(spv::GLSL_STD_450_UNPACKHALF2X16, pair),
        ("transpose", [Type::Mat(c, r)]) => op(spv::OPTRANSPOSE, Type::Mat(*r, *c)),
        ("determinant", [Type::Mat(c, r)]) if c == r => {
            std_to(spv::GLSL_STD_450_DETERMINANT, FLOAT)
        }
        ("inverse", [Type::Mat(c, r)]) if c == r => std(spv::GLSL_STD_450_MATRIXINVERSE),
        (
            "outerProduct",
            [
                Type::Vec(Num::Float, r @ 2..),
                Type::Vec(Num::Float, c @ 2..),
            ],
        ) => op(spv::OPOUTERPRODUCT, Type::Mat(*c, *r)),
        _ => None,
    }
}

fn texture(name: &str, s: Sampler, a: &[Type], es3: bool, vertex: bool) -> Option<(Call, Type)> {
    let vec = |k: u8| Type::Vec(Num::Float, k);
    let ints = |k: u8| Type::Vec(Num::Int, k);
    let [n, size, step] = s.dim.widths();
    if es3 && name == "textureSize" {
        return (a.len() == 2 && a[1] == INT).then_some((Call::Size, ints(size)));
    }
    let texel = if s.shadow { FLOAT } else { Type::Vec(s.num, 4) };
    if es3 && let Some(rest) = name.strip_prefix("texelFetch") {
        let offset = rest == "Offset";
        let fits = (rest.is_empty() || offset)
            && s.dim != Dim::Cube
            && !s.shadow
            && a.len() == 3 + usize::from(offset)
            && a[1] == ints(size)
            && a[2] == INT
            && (!offset || a[3] == ints(step));
        let tex = Tex {
            sampler: s,
            lod: Lod::Fetch,
            by: None,
            offset,
        };
        return fits.then_some((Call::Texture(tex), texel));
    }
    // Version 1.00's names, which shaders of 3.00 use too.
    let old = match s.dim {
        Dim::Cube => "textureCube",
        _ => "texture2D",
    };
    let old = name.strip_prefix(old).map(|r| r.trim_end_matches("EXT"));
    let rest = old.or_else(|| name.strip_prefix("texture").filter(|_| es3))?;
    let (proj, rest) = match rest.strip_prefix("Proj") {
        Some(r) => (true, r),
        None => (false, rest),
    };
    let (lod, rest) = match (rest.strip_prefix("Lod"), rest.strip_prefix("Grad")) {
        (Some(r), _) => (Lod::Level, r),
        (_, Some(r)) => (Lod::Grad, r),
        _ => (Lod::Auto, rest),
    };
    let offset = rest == "Offset";
    if !(rest.is_empty() || offset && es3) {
        return None;
    }
    let plain = n + u8::from(s.shadow);
    let by = match (proj, a.get(1)?) {
        (false, t) if *t == vec(plain) => None,
        (true, Type::Vec(Num::Float, k))
            if !matches!(s.dim, Dim::Cube | Dim::Array) && (*k == plain + 1 || *k == 4) =>
        {
            Some(k - 1)
        }
        _ => return None,
    };
    let mut more = a[2..].iter();
    let mut takes = |t: Type| more.next().filter(|m| **m == t);
    match lod {
        Lod::Level => {
            takes(FLOAT)?;
        }
        Lod::Grad => {
            takes(vec(step))?;
            takes(vec(step))?;
        }
        _ => {}
    }
    if offset {
        takes(ints(step))?;
    }
    let lod = match (lod, more.as_slice()) {
        (l, []) => l,
        (Lod::Auto, [FLOAT]) if !vertex => Lod::Bias,
        _ => return None,
    };
    let tex = Tex {
        sampler: s,
        lod,
        by,
        offset,
    };
    Some((Call::Texture(tex), texel))
}
