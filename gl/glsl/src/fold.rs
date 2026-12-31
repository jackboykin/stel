use std::sync::Arc;

use stel_compiler::opt::single_of_half;
use stel_compiler::spec::half_of_single;
use stel_compiler::spirv_defs as spv;

use super::builtin::Call;
use super::tree::{Bin, Expr, Kind, Un};
use super::ty::{Num, Type};

pub(crate) fn cast(from: Num, to: Num, v: u32) -> u32 {
    let f = f32::from_bits(v);
    match (from, to) {
        (a, b) if a == b => v,
        (Num::Float, Num::Bool) => u32::from(f != 0.0),
        (_, Num::Bool) => u32::from(v != 0),
        (Num::Float, Num::Int) => f as i32 as u32,
        (Num::Float, Num::Uint) => f as i64 as u32,
        (Num::Int, Num::Float) => (v as i32 as f32).to_bits(),
        (_, Num::Float) => (v as f32).to_bits(),
        _ => v,
    }
}

pub(crate) fn make<T: Clone>(
    ty: &Type,
    args: &[(Type, Vec<T>)],
    zero: T,
    one: T,
    cast: &mut dyn FnMut(Num, Num, T) -> T,
) -> Vec<T> {
    let to = match ty {
        Type::Vec(n, _) => *n,
        Type::Mat(..) => Num::Float,
        _ => return args.iter().flat_map(|a| a.1.iter().cloned()).collect(),
    };
    let mut all = Vec::new();
    for (t, vs) in args {
        let from = t.num().unwrap_or(to);
        all.extend(vs.iter().map(|v| cast(from, to, v.clone())));
    }
    match (ty, args) {
        (Type::Vec(_, n), _) if all.len() == 1 => vec![all[0].clone(); usize::from(*n)],
        (Type::Mat(c, r), [(t, _)]) if t.is_scalar() || matches!(t, Type::Mat(..)) => {
            let from = match t {
                Type::Mat(c, r) => (*c, *r),
                _ => (0, 0),
            };
            let mut out = Vec::new();
            for i in 0..*c {
                for j in 0..*r {
                    out.push(if i < from.0 && j < from.1 {
                        all[usize::from(i * from.1 + j)].clone()
                    } else if i != j {
                        zero.clone()
                    } else if from.0 == 0 {
                        all[0].clone()
                    } else {
                        one.clone()
                    });
                }
            }
            out
        }
        _ => {
            all.truncate(ty.components());
            all
        }
    }
}

fn at<T: Copy>(v: &[T], i: usize) -> T {
    v[if v.len() == 1 { 0 } else { i }]
}

fn each(op: Bin, n: Num, a: u32, b: u32) -> u32 {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    let (i, j) = (a as i32, b as i32);
    let is = |b: bool| u32::from(b);
    let order = match n {
        Num::Float => x.partial_cmp(&y),
        Num::Int => Some(i.cmp(&j)),
        _ => Some(a.cmp(&b)),
    };
    match (op, n) {
        (Bin::Add, Num::Float) => (x + y).to_bits(),
        (Bin::Sub, Num::Float) => (x - y).to_bits(),
        (Bin::Mul, Num::Float) => (x * y).to_bits(),
        (Bin::Div, Num::Float) => (x / y).to_bits(),
        (Bin::Add, _) => a.wrapping_add(b),
        (Bin::Sub, _) => a.wrapping_sub(b),
        (Bin::Mul, _) => a.wrapping_mul(b),
        (Bin::Div, Num::Int) => i.checked_div(j).map_or(a, |v| v as u32),
        (Bin::Div, _) => a.checked_div(b).unwrap_or(u32::MAX),
        (Bin::Rem, Num::Int) => i.checked_rem(j).map_or(0, |v| v as u32),
        (Bin::Rem, _) => a.checked_rem(b).unwrap_or(a),
        (Bin::And | Bin::Both, _) => a & b,
        (Bin::Or | Bin::Either, _) => a | b,
        (Bin::Xor | Bin::Differ, _) => a ^ b,
        (Bin::Shl, _) => a.wrapping_shl(b),
        (Bin::Shr, Num::Int) => i.wrapping_shr(b) as u32,
        (Bin::Shr, _) => a.wrapping_shr(b),
        (Bin::Eq, _) => is(order.is_some_and(|o| o.is_eq())),
        (Bin::Ne, _) => is(!order.is_some_and(|o| o.is_eq())),
        (Bin::Lt, _) => is(order.is_some_and(|o| o.is_lt())),
        (Bin::Gt, _) => is(order.is_some_and(|o| o.is_gt())),
        (Bin::Le, _) => is(order.is_some_and(|o| o.is_le())),
        (Bin::Ge, _) => is(order.is_some_and(|o| o.is_ge())),
    }
}

/// A vector is a row on a matrix's left, and a column on its right.
fn product(a: &Type, x: &[f32], y: &[f32]) -> Vec<f32> {
    let (rows, inner) = match a {
        Type::Mat(c, r) => (usize::from(*r), usize::from(*c)),
        _ => (1, x.len()),
    };
    let cols = y.len() / inner;
    let mut out = Vec::new();
    for c in 0..cols {
        for r in 0..rows {
            out.push((0..inner).map(|k| x[k * rows + r] * y[c * inner + k]).sum());
        }
    }
    out
}

fn dot(x: &[f32], y: &[f32]) -> f32 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}

fn order(t: &Type) -> Option<(usize, usize)> {
    match t {
        Type::Mat(c, r) => Some((usize::from(*c), usize::from(*r))),
        _ => None,
    }
}

fn minor(m: &[f32], n: usize, column: usize, row: usize) -> Vec<f32> {
    let kept = (0..m.len()).filter(|i| i / n != column && i % n != row);
    kept.map(|i| m[i]).collect()
}

fn determinant(m: &[f32], n: usize) -> f32 {
    if n == 1 {
        return m[0];
    }
    let sign = |c: usize| if c.is_multiple_of(2) { 1.0 } else { -1.0 };
    let part = |c| sign(c) * m[c * n] * determinant(&minor(m, n, c, 0), n - 1);
    (0..n).map(part).sum()
}

fn inverse(m: &[f32], n: usize) -> Vec<f32> {
    let whole = determinant(m, n);
    let sign = |i: usize| if i.is_multiple_of(2) { 1.0 } else { -1.0 };
    let part = |c, r| sign(c + r) * determinant(&minor(m, n, r, c), n - 1) / whole;
    (0..n * n).map(|i| part(i / n, i % n)).collect()
}

fn packed(call: Call, v: &[u32]) -> Vec<u32> {
    let float = |k: usize, least: f32, by: f32| {
        (f32::from_bits(v[k]).clamp(least, 1.0) * by).round_ties_even() as i32 as u32
    };
    let both = |of: &dyn Fn(usize) -> u32| vec![of(0) & 0xffff | of(1) << 16];
    let halves = [v[0] & 0xffff, v[0] >> 16];
    let apart = |of: &dyn Fn(u32) -> f32| halves.map(|h| of(h).to_bits()).to_vec();
    match call {
        Call::Std(spv::GLSL_STD_450_PACKSNORM2X16) => both(&|k| float(k, -1.0, 32767.0)),
        Call::Std(spv::GLSL_STD_450_PACKUNORM2X16) => both(&|k| float(k, 0.0, 65535.0)),
        Call::Std(spv::GLSL_STD_450_PACKHALF2X16) => both(&|k| half_of_single(v[k])),
        Call::Std(spv::GLSL_STD_450_UNPACKSNORM2X16) => {
            apart(&|h| (f32::from(h as u16 as i16) / 32767.0).max(-1.0))
        }
        Call::Std(spv::GLSL_STD_450_UNPACKUNORM2X16) => apart(&|h| h as f32 / 65535.0),
        _ => halves.map(single_of_half).to_vec(),
    }
}

fn std450(i: u32, a: &[Vec<f32>]) -> Option<Vec<f32>> {
    let n = a.iter().map(Vec::len).max()?;
    let at = |k: usize, i: usize| at(&a[k], i);
    let map = |f: &dyn Fn(usize) -> f32| Some((0..n).map(f).collect());
    let one = |f: fn(f32) -> f32| Some(a[0].iter().map(|&v| f(v)).collect());
    match i {
        spv::GLSL_STD_450_RADIANS => one(f32::to_radians),
        spv::GLSL_STD_450_DEGREES => one(f32::to_degrees),
        spv::GLSL_STD_450_SIN => one(f32::sin),
        spv::GLSL_STD_450_COS => one(f32::cos),
        spv::GLSL_STD_450_TAN => one(f32::tan),
        spv::GLSL_STD_450_ASIN => one(f32::asin),
        spv::GLSL_STD_450_ACOS => one(f32::acos),
        spv::GLSL_STD_450_ATAN => one(f32::atan),
        spv::GLSL_STD_450_SINH => one(f32::sinh),
        spv::GLSL_STD_450_COSH => one(f32::cosh),
        spv::GLSL_STD_450_TANH => one(f32::tanh),
        spv::GLSL_STD_450_ASINH => one(f32::asinh),
        spv::GLSL_STD_450_ACOSH => one(f32::acosh),
        spv::GLSL_STD_450_ATANH => one(f32::atanh),
        spv::GLSL_STD_450_EXP => one(f32::exp),
        spv::GLSL_STD_450_LOG => one(f32::ln),
        spv::GLSL_STD_450_EXP2 => one(f32::exp2),
        spv::GLSL_STD_450_LOG2 => one(f32::log2),
        spv::GLSL_STD_450_SQRT => one(f32::sqrt),
        spv::GLSL_STD_450_INVERSESQRT => one(|v| 1.0 / v.sqrt()),
        spv::GLSL_STD_450_FABS => one(f32::abs),
        spv::GLSL_STD_450_FSIGN => one(|v| if v == 0.0 { 0.0 } else { v.signum() }),
        spv::GLSL_STD_450_FLOOR => one(f32::floor),
        spv::GLSL_STD_450_CEIL => one(f32::ceil),
        spv::GLSL_STD_450_TRUNC => one(f32::trunc),
        spv::GLSL_STD_450_ROUND | spv::GLSL_STD_450_ROUNDEVEN => one(f32::round_ties_even),
        spv::GLSL_STD_450_FRACT => one(|v| v - v.floor()),
        spv::GLSL_STD_450_ATAN2 => map(&|i| at(0, i).atan2(at(1, i))),
        spv::GLSL_STD_450_POW => map(&|i| at(0, i).powf(at(1, i))),
        spv::GLSL_STD_450_FMIN => map(&|i| at(0, i).min(at(1, i))),
        spv::GLSL_STD_450_FMAX => map(&|i| at(0, i).max(at(1, i))),
        spv::GLSL_STD_450_FCLAMP => map(&|i| at(0, i).max(at(1, i)).min(at(2, i))),
        spv::GLSL_STD_450_FMIX => map(&|i| at(0, i) * (1.0 - at(2, i)) + at(1, i) * at(2, i)),
        spv::GLSL_STD_450_STEP => map(&|i| if at(1, i) < at(0, i) { 0.0 } else { 1.0 }),
        spv::GLSL_STD_450_SMOOTHSTEP => map(&|i| {
            let t = ((at(2, i) - at(0, i)) / (at(1, i) - at(0, i))).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }),
        spv::GLSL_STD_450_LENGTH => Some(vec![dot(&a[0], &a[0]).sqrt()]),
        spv::GLSL_STD_450_DISTANCE => Some(vec![
            (0..n)
                .map(|i| (at(0, i) - at(1, i)).powi(2))
                .sum::<f32>()
                .sqrt(),
        ]),
        spv::GLSL_STD_450_NORMALIZE => {
            let l = dot(&a[0], &a[0]).sqrt();
            Some(a[0].iter().map(|v| v / l).collect())
        }
        spv::GLSL_STD_450_CROSS => {
            let turn = |i: usize, j: usize| at(0, i) * at(1, j) - at(0, j) * at(1, i);
            Some(vec![turn(1, 2), turn(2, 0), turn(0, 1)])
        }
        spv::GLSL_STD_450_REFLECT => {
            let d = dot(&a[1], &a[0]);
            map(&|i| at(0, i) - 2.0 * d * at(1, i))
        }
        spv::GLSL_STD_450_REFRACT => {
            let (d, eta) = (dot(&a[1], &a[0]), a[2][0]);
            let k = 1.0 - eta * eta * (1.0 - d * d);
            let bent = |i| eta * at(0, i) - (eta * d + k.sqrt()) * at(1, i);
            map(&|i| if k < 0.0 { 0.0 } else { bent(i) })
        }
        spv::GLSL_STD_450_FACEFORWARD => {
            let s = if dot(&a[2], &a[1]) < 0.0 { 1.0 } else { -1.0 };
            map(&|i| s * at(0, i))
        }
        _ => None,
    }
}

pub(crate) fn fold(ty: &Type, kind: &Kind) -> Option<Arc<[u32]>> {
    let of = |e: &Expr| e.known().cloned();
    let floats = |v: &[u32]| v.iter().map(|&v| f32::from_bits(v)).collect::<Vec<f32>>();
    let bits = |v: Vec<f32>| v.into_iter().map(f32::to_bits).collect::<Vec<u32>>();
    let folded = match kind {
        Kind::Const(v) => return Some(Arc::clone(v)),
        Kind::Field(s, i) => {
            let Type::Struct(t) = &s.ty else { return None };
            let before = t.fields[..*i as usize]
                .iter()
                .map(|f| f.1.components())
                .sum();
            let v = of(s)?;
            Some(v[before..before + ty.components()].to_vec())
        }
        Kind::Index(a, i) => {
            let (v, i) = (of(a)?, of(i)?[0] as usize);
            let n = ty.components();
            v.get(i * n..(i + 1) * n).map(<[u32]>::to_vec)
        }
        Kind::Swizzle(a, s) => {
            let v = of(a)?;
            Some(s.iter().map(|&i| v[usize::from(i)]).collect())
        }
        Kind::Unary(op, a) => {
            let float = a.ty.num() == Some(Num::Float);
            Some(
                of(a)?
                    .iter()
                    .map(|&v| match op {
                        Un::Neg if float => v ^ 1 << 31,
                        Un::Neg => v.wrapping_neg(),
                        Un::Not => v ^ 1,
                        Un::Flip => !v,
                    })
                    .collect(),
            )
        }
        Kind::Binary(op, a, b) => {
            let (x, y) = (of(a)?, of(b)?);
            let whole = matches!(
                (&a.ty, &b.ty),
                (Type::Mat(..), Type::Mat(..) | Type::Vec(_, 2..))
                    | (Type::Vec(_, 2..), Type::Mat(..))
            );
            if *op == Bin::Mul && whole {
                return Some(bits(product(&a.ty, &floats(&x), &floats(&y))).into());
            }
            if matches!(op, Bin::Eq | Bin::Ne) {
                let same = same(&a.ty, &x, &y);
                return Some([u32::from(same == (*op == Bin::Eq))].into());
            }
            let n = a.ty.num()?;
            let both = 0..x.len().max(y.len());
            Some(both.map(|i| each(*op, n, at(&x, i), at(&y, i))).collect())
        }
        Kind::Pick(c, a, b) => {
            let [c, a, b] = [of(c)?, of(a)?, of(b)?];
            return Some(if c[0] != 0 { a } else { b });
        }
        Kind::Make(args) => {
            let args = args.iter().map(|a| Some((a.ty.clone(), of(a)?.to_vec())));
            let args = args.collect::<Option<Vec<_>>>()?;
            let one = 1f32.to_bits();
            Some(make(ty, &args, 0, one, &mut cast))
        }
        Kind::Given(call, args) => {
            let a = args.iter().map(of).collect::<Option<Vec<_>>>()?;
            let f = || a.iter().map(|v| floats(v)).collect::<Vec<_>>();
            let n = args.first()?.ty.num()?;
            let map = |f: &dyn Fn(usize) -> u32| Some((0..a[0].len()).map(f).collect());
            let pair = |by, i: usize| each(by, n, at(&a[0], i), at(&a[1], i));
            match *call {
                Call::Std(
                    spv::GLSL_STD_450_PACKSNORM2X16
                    | spv::GLSL_STD_450_PACKUNORM2X16
                    | spv::GLSL_STD_450_PACKHALF2X16
                    | spv::GLSL_STD_450_UNPACKSNORM2X16
                    | spv::GLSL_STD_450_UNPACKUNORM2X16
                    | spv::GLSL_STD_450_UNPACKHALF2X16,
                ) => Some(packed(*call, &a[0])),
                Call::Std(spv::GLSL_STD_450_DETERMINANT) => {
                    Some(bits(vec![determinant(&f()[0], order(&args[0].ty)?.0)]))
                }
                Call::Std(spv::GLSL_STD_450_MATRIXINVERSE) => {
                    Some(bits(inverse(&f()[0], order(ty)?.0)))
                }
                Call::Std(i) if n == Num::Float => std450(i, &f()).map(bits),
                Call::Std(i) => {
                    let of = |k: usize, i: usize| (at(&a[k], i), at(&a[k], i) as i32);
                    map(&|c| {
                        let (x, sx) = of(0, c);
                        let two = |s: fn(i32, i32) -> i32| s(sx, of(1, c).1) as u32;
                        match i {
                            spv::GLSL_STD_450_SABS => sx.wrapping_abs() as u32,
                            spv::GLSL_STD_450_SSIGN => sx.signum() as u32,
                            spv::GLSL_STD_450_SMIN => two(i32::min),
                            spv::GLSL_STD_450_SMAX => two(i32::max),
                            spv::GLSL_STD_450_UMIN => x.min(of(1, c).0),
                            spv::GLSL_STD_450_UMAX => x.max(of(1, c).0),
                            spv::GLSL_STD_450_SCLAMP => sx.max(of(1, c).1).min(of(2, c).1) as u32,
                            _ => x.max(of(1, c).0).min(of(2, c).0),
                        }
                    })
                }
                Call::Op(spv::OPISNAN) => map(&|i| f32::from_bits(a[0][i]).is_nan().into()),
                Call::Op(spv::OPISINF) => map(&|i| f32::from_bits(a[0][i]).is_infinite().into()),
                Call::Op(spv::OPTRANSPOSE) => {
                    let (columns, rows) = order(ty)?;
                    let from = (0..columns).flat_map(|c| (0..rows).map(move |r| r * columns + c));
                    Some(from.map(|i| a[0][i]).collect())
                }
                Call::Op(spv::OPOUTERPRODUCT) => {
                    let f = f();
                    let column = |c: &f32| f[0].iter().map(|r| r * c).collect::<Vec<f32>>();
                    Some(bits(f[1].iter().flat_map(column).collect()))
                }
                Call::Op(spv::OPDOT) => {
                    let f = f();
                    Some(bits(vec![dot(&f[0], &f[1])]))
                }
                Call::Op(spv::OPFMOD) => map(&|i| {
                    let [x, y] = [0, 1].map(|k| f32::from_bits(at(&a[k], i)));
                    (x - y * (x / y).floor()).to_bits()
                }),
                Call::Op(spv::OPANY) => Some(vec![a[0].iter().fold(0, |x, y| x | y)]),
                Call::Op(spv::OPALL) => Some(vec![a[0].iter().fold(1, |x, y| x & y)]),
                Call::Op(spv::OPLOGICALNOT) => map(&|i| a[0][i] ^ 1),
                Call::Op(spv::OPBITCAST) => return a.into_iter().next(),
                Call::Op(spv::OPDPDX | spv::OPDPDY | spv::OPFWIDTH) => map(&|_| 0),
                Call::Compare(op) => map(&|i| pair(op, i)),
                Call::CompMult => map(&|i| pair(Bin::Mul, i)),
                Call::Choose => map(&|i| a[usize::from(a[2][i] != 0)][i]),
                _ => None,
            }
        }
        Kind::Var(_) | Kind::Assign(..) | Kind::Step { .. } | Kind::Then(..) | Kind::Call(..) => {
            None
        }
    };
    folded.map(Arc::from)
}

fn same(ty: &Type, a: &[u32], b: &[u32]) -> bool {
    match ty {
        Type::Struct(s) => {
            let mut at = 0;
            s.fields.iter().all(|(_, t)| {
                let n = t.components();
                at += n;
                same(t, &a[at - n..at], &b[at - n..at])
            })
        }
        Type::Array(t, n) => {
            let k = t.components();
            (0..*n as usize).all(|i| same(t, &a[i * k..(i + 1) * k], &b[i * k..(i + 1) * k]))
        }
        _ if ty.num() == Some(Num::Float) => a
            .iter()
            .zip(b)
            .all(|(&a, &b)| f32::from_bits(a) == f32::from_bits(b)),
        _ => a == b,
    }
}
