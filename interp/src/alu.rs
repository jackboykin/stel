//! Floats are computed as doubles and rounded once, which for these operations
//! and widths equals rounding the exact result.

use super::{Inst, Module, Type, Value};

pub(crate) fn cut(v: u64, bits: u32) -> u64 {
    v & (u64::MAX >> (64 - bits))
}

pub(crate) fn signed(v: u64, bits: u32) -> i64 {
    (v << (64 - bits)) as i64 >> (64 - bits)
}

fn decode(v: u64, bits: u32) -> f64 {
    match bits {
        16 => {
            let (exp, low) = ((v >> 10 & 31) as i32, (v & 0x3ff) as f64);
            let size = match exp {
                0 => low * 2f64.powi(-24),
                31 if low == 0.0 => f64::INFINITY,
                31 => f64::NAN,
                _ => (1024.0 + low) * 2f64.powi(exp - 25),
            };
            if v >> 15 & 1 != 0 { -size } else { size }
        }
        32 => f32::from_bits(v as u32).into(),
        _ => f64::from_bits(v),
    }
}

fn encode(v: f64, bits: u32) -> u64 {
    match bits {
        16 => {
            let sign = u64::from(v.is_sign_negative()) << 15;
            let size = v.abs();
            if size.is_nan() {
                return 0x7e00;
            }
            let exp = ((size.to_bits() >> 52) as i32 - 1023).max(-14);
            let steps = (size / 2f64.powi(exp - 10)).round_ties_even();
            let bits = ((exp + 14) as f64 * 1024.0 + steps).min(31744.0);
            sign | bits as u64
        }
        32 => (v as f32).to_bits().into(),
        _ => v.to_bits(),
    }
}

fn floats(op: u16, x: f64, y: f64) -> Option<f64> {
    Some(match op {
        129 => x + y,
        131 => x - y,
        133 | 142 | 143 => x * y,
        136 => x / y,
        140 => x % y,
        141 => x - y * (x / y).floor(),
        _ => return None,
    })
}

fn integers(op: u16, x: u64, y: u64, w: u32) -> Option<u64> {
    let (sx, sy) = (signed(x, w), signed(y, w));
    Some(match op {
        128 => x.wrapping_add(y),
        130 => x.wrapping_sub(y),
        132 => x.wrapping_mul(y),
        134 => x / y,
        135 => sx.wrapping_div(sy) as u64,
        137 => x % y,
        138 => sx.wrapping_rem(sy) as u64,
        139 => {
            let r = sx.wrapping_rem(sy);
            (if r != 0 && (r < 0) != (sy < 0) {
                r + sy
            } else {
                r
            }) as u64
        }
        194 => x >> y,
        195 => (sx >> y) as u64,
        196 => x << y,
        166 | 197 => x | y,
        165 | 198 => x ^ y,
        167 | 199 => x & y,
        164 => u64::from(x == y),
        _ => return None,
    })
}

fn compared(op: u16, x: u64, y: u64, w: u32) -> Option<bool> {
    let (sx, sy) = (signed(x, w), signed(y, w));
    let (fx, fy) = (decode(x, w), decode(y, w));
    let apart = fx.is_nan() || fy.is_nan();
    Some(match op {
        170 => x == y,
        171 => x != y,
        172 => x > y,
        173 => sx > sy,
        174 => x >= y,
        175 => sx >= sy,
        176 => x < y,
        177 => sx < sy,
        178 => x <= y,
        179 => sx <= sy,
        180 => fx == fy,
        181 => apart || fx == fy,
        182 => !apart && fx != fy,
        183 => fx != fy,
        184 => fx < fy,
        185 => apart || fx < fy,
        186 => fx > fy,
        187 => apart || fx > fy,
        188 => fx <= fy,
        189 => apart || fx <= fy,
        190 => fx >= fy,
        191 => apart || fx >= fy,
        _ => return None,
    })
}

fn field(v: u64, at: u64, n: u64) -> u64 {
    if n == 0 { 0 } else { cut(v >> at, n as u32) }
}

fn extended(op: u32, float: bool, w: u32, v: &[u64]) -> u64 {
    let s = |k: usize| signed(v[k], w);
    let f = |k: usize| decode(v[k], w);
    let top = |x: u64| 63u64.wrapping_sub(x.leading_zeros().into());
    let int = match op {
        5 => s(0).wrapping_abs() as u64,
        7 => s(0).signum() as u64,
        38 => v[0].min(v[1]),
        39 => s(0).min(s(1)) as u64,
        41 => v[0].max(v[1]),
        42 => s(0).max(s(1)) as u64,
        44 => v[0].max(v[1]).min(v[2]),
        45 => s(0).max(s(1)).min(s(2)) as u64,
        73 if v[0] == 0 => u64::MAX,
        73 => v[0].trailing_zeros().into(),
        74 => top(cut(if s(0) < 0 { !v[0] } else { v[0] }, w)),
        75 => top(v[0]),
        _ => {
            assert!(float, "GLSL.std.450 {op}");
            return encode(real(op, &f, w), w);
        }
    };
    cut(int, w)
}

fn real(op: u32, f: &dyn Fn(usize) -> f64, w: u32) -> f64 {
    match op {
        1 | 2 => f(0).round_ties_even(),
        3 => f(0).trunc(),
        4 => f(0).abs(),
        6 if f(0) == 0.0 => 0.0,
        6 => f(0).signum(),
        8 => f(0).floor(),
        9 => f(0).ceil(),
        10 => f(0) - f(0).floor(),
        31 => f(0).sqrt(),
        32 => 1.0 / f(0).sqrt(),
        37 | 79 => f(0).min(f(1)),
        40 | 80 => f(0).max(f(1)),
        43 | 81 => f(0).max(f(1)).min(f(2)),
        46 => f(0) * (1.0 - f(2)) + f(1) * f(2),
        48 => f64::from(u8::from(f(1) >= f(0))),
        50 if w == 32 => (f(0) as f32).mul_add(f(1) as f32, f(2) as f32).into(),
        50 => f(0).mul_add(f(1), f(2)),
        _ => panic!("GLSL.std.450 {op}"),
    }
}

fn packed(op: u32, v: &[u64]) -> Option<Value> {
    let bits = if matches!(op, 54 | 55 | 63 | 64) {
        8
    } else {
        16
    };
    let is_signed = matches!(op, 54 | 56 | 60 | 63);
    let top = f64::from((1u32 << (bits - u32::from(is_signed))) - 1);
    let whole = |parts: &mut dyn Iterator<Item = u64>, bits: u32| {
        vec![
            parts
                .zip(0u32..)
                .fold(0, |w, (part, k)| w | cut(part, bits) << (k * bits)),
        ]
    };
    let parts = |bits: u32, n: u32| (0..n).map(move |k| cut(v[0] >> (k * bits), bits));
    Some(match op {
        54..=57 => {
            let low = if is_signed { -1.0 } else { 0.0 };
            let part = |&x: &u64| (decode(x, 32).clamp(low, 1.0) * top).round_ties_even() as i64;
            whole(&mut v.iter().map(|x| part(x) as u64), bits)
        }
        58 => whole(&mut v.iter().map(|&x| encode(decode(x, 32), 16)), 16),
        59 => whole(&mut v.iter().copied(), 32),
        60 | 61 | 63 | 64 => {
            let value = |x| {
                if is_signed {
                    signed(x, bits) as f64
                } else {
                    x as f64
                }
            };
            parts(bits, 32 / bits)
                .map(|x| encode((value(x) / top).max(-1.0), 32))
                .collect()
        }
        62 => parts(16, 2).map(|x| encode(decode(x, 16), 32)).collect(),
        65 => parts(32, 2).collect(),
        _ => return None,
    })
}

fn minor(m: &[Vec<f64>], column: usize, row: usize) -> Vec<Vec<f64>> {
    let mut left = m.to_vec();
    left.remove(column);
    for c in &mut left {
        c.remove(row);
    }
    left
}

fn determinant(m: &[Vec<f64>]) -> f64 {
    let sign = |r: usize| if r.is_multiple_of(2) { 1.0 } else { -1.0 };
    let Some(first) = m.first() else { return 1.0 };
    let terms = first.iter().enumerate();
    terms
        .map(|(r, &x)| sign(r) * x * determinant(&minor(m, 0, r)))
        .sum()
}

impl Module {
    fn matrix(&self, op: u32, of: u32, v: &[u64]) -> Value {
        let (n, w) = (
            self.parts(self.typed(of)).unwrap_or(1) as usize,
            self.of(of),
        );
        let m: Vec<Vec<f64>> = v
            .chunks(n)
            .map(|c| c.iter().map(|&x| decode(x, w)).collect())
            .collect();
        let all = determinant(&m);
        if op == 33 {
            return vec![encode(all, w)];
        }
        let sign = |k: usize| if k.is_multiple_of(2) { 1.0 } else { -1.0 };
        let part = |c: usize, r: usize| sign(c + r) * determinant(&minor(&m, r, c)) / all;
        (0..n * n).map(|k| encode(part(k / n, k % n), w)).collect()
    }

    pub(crate) fn typed(&self, id: u32) -> u32 {
        self.typed[id as usize]
    }

    pub(crate) fn pointee(&self, ty: u32) -> u32 {
        match self.types[&ty] {
            Type::Pointer(to) => to,
            _ => panic!("%{ty} is no pointer's type"),
        }
    }

    pub(crate) fn of(&self, id: u32) -> u32 {
        self.width(self.typed(id))
    }

    fn within(&self, ty: u32, path: &[u32]) -> (usize, u32) {
        path.iter()
            .fold((0, ty), |(at, ty), &k| match &self.types[&ty] {
                &Type::Many(of, _) => (at + k as usize * self.scalars(of), of),
                Type::Struct(m) => {
                    let ahead: usize = m[..k as usize].iter().map(|&m| self.scalars(m)).sum();
                    (at + ahead, m[k as usize])
                }
                _ => panic!("a part of what has none"),
            })
    }

    fn dot(&self, w: u32, pairs: impl Iterator<Item = (u64, u64)>) -> u64 {
        let round = |v: f64| decode(encode(v, w), w);
        let made = pairs.map(|(x, y)| round(decode(x, w) * decode(y, w)));
        encode(made.reduce(|s, p| round(s + p)).unwrap_or(0.0), w)
    }

    pub(crate) fn compute(&self, i: &Inst, get: &dyn Fn(u32) -> Value) -> Value {
        let a = &i.args;
        let v = |k: usize| get(a[k]);
        let w = self.width(i.ty);
        let from = |k: usize| self.of(a[k]);
        let one = |f: &dyn Fn(u64) -> u64| -> Value { v(0).iter().map(|&x| f(x)).collect() };
        let two = |f: &dyn Fn(u64, u64) -> u64| -> Value {
            let (x, y) = (v(0), v(1));
            x.iter()
                .enumerate()
                .map(|(k, &x)| f(x, y[k % y.len()]))
                .collect()
        };
        match i.op {
            1 => vec![0; self.scalars(i.ty)],
            12 => {
                let of: Vec<Value> = a[2..].iter().map(|&id| get(id)).collect();
                if let 33 | 34 = a[1] {
                    return self.matrix(a[1], a[2], &of[0]);
                }
                if a[1] == 68 {
                    let (x, y) = (&of[0], &of[1]);
                    let minus = |v: u64| v ^ 1 << (w - 1);
                    let part = |k: usize| {
                        let (j, l) = ((k + 1) % 3, (k + 2) % 3);
                        self.dot(w, [(x[j], y[l]), (minus(y[j]), x[l])].into_iter())
                    };
                    return (0..3).map(part).collect();
                }
                if let Some(made) = packed(a[1], &of[0]) {
                    return made;
                }
                let (float, bits) = (self.float(i.ty), self.of(a[2]));
                let each = |k| of.iter().map(|v| v[k]).collect::<Vec<u64>>();
                (0..of[0].len())
                    .map(|k| extended(a[1], float, bits, &each(k)))
                    .collect()
            }
            77 => vec![v(0)[v(1)[0] as usize]],
            78 => {
                let mut to = v(0);
                to[v(2)[0] as usize] = v(1)[0];
                to
            }
            79 => {
                let both = [v(0), v(1)].concat();
                a[2..]
                    .iter()
                    .map(|&k| both.get(k as usize).copied().unwrap_or(0))
                    .collect()
            }
            80 => a.iter().flat_map(|&id| get(id)).collect(),
            81 => {
                let (at, _) = self.within(self.typed(a[0]), &a[1..]);
                v(0)[at..][..self.scalars(i.ty)].to_vec()
            }
            82 => {
                let (at, part) = self.within(i.ty, &a[2..]);
                let mut to = v(1);
                to[at..][..self.scalars(part)].copy_from_slice(&v(0));
                to
            }
            83 | 400 => v(0),
            84 => {
                let m = v(0);
                let rows = self.parts(i.ty).unwrap_or(1) as usize;
                (0..rows)
                    .flat_map(|r| m.iter().skip(r).step_by(rows).copied().collect::<Vec<_>>())
                    .collect()
            }
            109 => one(&|x| cut(decode(x, from(0)) as u64, w)),
            110 => one(&|x| cut(decode(x, from(0)) as i64 as u64, w)),
            111 => one(&|x| encode(signed(x, from(0)) as f64, w)),
            112 => one(&|x| encode(x as f64, w)),
            113 => one(&|x| cut(x, w)),
            114 => one(&|x| cut(signed(x, from(0)) as u64, w)),
            115 => one(&|x| encode(decode(x, from(0)), w)),
            124 => {
                let step = from(0) as usize / 8;
                let bytes: Vec<u8> = v(0)
                    .iter()
                    .flat_map(|x| x.to_le_bytes()[..step].to_vec())
                    .collect();
                let word = |c: &[u8]| c.iter().rev().fold(0, |v, &b| v << 8 | u64::from(b));
                bytes.chunks(w as usize / 8).map(word).collect()
            }
            126 => one(&|x| cut(x.wrapping_neg(), w)),
            127 => one(&|x| x ^ 1 << (w - 1)),
            144 => {
                let (x, m) = (v(0), v(1));
                m.chunks(x.len())
                    .map(|c| self.dot(w, x.iter().copied().zip(c.iter().copied())))
                    .collect()
            }
            145 | 146 => {
                let (m, x) = (v(0), v(1));
                let columns = self.parts(self.typed(a[0])).unwrap_or(1) as usize;
                let rows = m.len() / columns;
                let of = |by: &[u64], r: usize| {
                    self.dot(
                        w,
                        m.iter()
                            .skip(r)
                            .step_by(rows)
                            .copied()
                            .zip(by.iter().copied()),
                    )
                };
                x.chunks(columns)
                    .flat_map(|by| (0..rows).map(|r| of(by, r)).collect::<Vec<_>>())
                    .collect()
            }
            147 => {
                let (x, y) = (v(0), v(1));
                let of = |y: u64| x.iter().map(move |&x| self.dot(w, [(x, y)].into_iter()));
                y.iter().flat_map(|&y| of(y).collect::<Vec<_>>()).collect()
            }
            148 => vec![self.dot(w, v(0).into_iter().zip(v(1)))],
            149..=152 => {
                let w = from(0);
                let wide = |x: u64, y: u64| match i.op {
                    149 => [
                        x.wrapping_add(y),
                        u64::from((u128::from(x) + u128::from(y)) >> w != 0),
                    ],
                    150 => [x.wrapping_sub(y), u64::from(x < y)],
                    151 => [
                        x.wrapping_mul(y),
                        ((u128::from(x) * u128::from(y)) >> w) as u64,
                    ],
                    _ => {
                        let whole = i128::from(signed(x, w)) * i128::from(signed(y, w));
                        [whole as u64, (whole >> w) as u64]
                    }
                };
                let (x, y) = (v(0), v(1));
                let half = |h: usize| x.iter().zip(&y).map(move |(&x, &y)| cut(wide(x, y)[h], w));
                half(0).chain(half(1)).collect()
            }
            154 => vec![v(0).into_iter().fold(0, |a, x| a | x)],
            155 => vec![v(0).into_iter().fold(1, |a, x| a & x)],
            156 => one(&|x| decode(x, from(0)).is_nan().into()),
            157 => one(&|x| decode(x, from(0)).is_infinite().into()),
            168 => one(&|x| x ^ 1),
            169 => {
                let by = v(0);
                let (x, y) = (v(1), v(2));
                let pick = |k: usize| if by[k % by.len()] != 0 { x[k] } else { y[k] };
                (0..x.len()).map(pick).collect()
            }
            200 => one(&|x| cut(!x, w)),
            201 => {
                let (at, n) = (v(2)[0], v(3)[0]);
                let mask = field(u64::MAX, 0, n) << at;
                two(&|x, y| cut(x & !mask | y << at & mask, w))
            }
            202 | 203 => {
                let (at, n) = (v(1)[0], v(2)[0]);
                let signed = |x| {
                    if n == 0 {
                        0
                    } else {
                        signed(field(x, at, n), n as u32) as u64
                    }
                };
                one(&|x| {
                    cut(
                        if i.op == 202 {
                            signed(x)
                        } else {
                            field(x, at, n)
                        },
                        w,
                    )
                })
            }
            204 => one(&|x| x.reverse_bits() >> (64 - w)),
            205 => one(&|x| x.count_ones().into()),
            4450..=4455 => {
                let bytes = |k: usize, s: bool| -> Vec<i64> {
                    let packed = |x: &u64| {
                        x.to_le_bytes()[..4]
                            .iter()
                            .map(|&b| (b.into(), 8))
                            .collect()
                    };
                    let parts: Vec<(u64, u32)> = match v(k)[..] {
                        [x] => packed(&x),
                        ref many => many.iter().map(|&x| (x, from(k))).collect(),
                    };
                    parts
                        .iter()
                        .map(|&(x, w)| if s { signed(x, w) } else { x as i64 })
                        .collect()
                };
                let (sx, sy) =
                    [(true, true), (false, false), (true, false)][(i.op - 4450) as usize % 3];
                let sum: i64 = bytes(0, sx)
                    .iter()
                    .zip(bytes(1, sy))
                    .map(|(x, y)| x * y)
                    .sum();
                if i.op < 4453 {
                    return vec![cut(sum as u64, w)];
                }
                let top = if sx {
                    i64::MAX >> (64 - w)
                } else {
                    (u64::MAX >> (64 - w)) as i64
                };
                let to = sum
                    + if sx {
                        signed(v(2)[0], w)
                    } else {
                        v(2)[0] as i64
                    };
                vec![cut(to.clamp(if sx { -top - 1 } else { 0 }, top) as u64, w)]
            }
            op => two(&|x, y| {
                let bits = from(0);
                let made = if self.float(i.ty) {
                    floats(op, decode(x, w), decode(y, w)).map(|f| encode(f, w))
                } else {
                    let int = integers(op, x, y, bits).map(|v| cut(v, w));
                    int.or_else(|| compared(op, x, y, bits).map(u64::from))
                };
                made.unwrap_or_else(|| panic!("instruction {op}"))
            }),
        }
    }
}
