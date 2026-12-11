//! Control flow run end to end: each shader under `tests/flow/` is compiled
//! by stel and run in the simulator, and every lane's result is checked
//! against the same program written in Rust. The shapes are the ones lanes
//! leave a construct by: break, continue, return, switch fallthrough, each
//! uniform and divergent and nested; `*_o.spv` are glslang's `-Os` builds
//! of the same source, which reach the compiler as phis instead of variables.
//! Rebuild them with `glslangValidator -V --target-env vulkan1.0 [-Os]`.
//! A `.spv` beside a `.spvasm` is assembled from it by `spirv-as`.

use stel_compiler::{BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc, compile_compute};
use stel_sim::{Buffer, Dispatch, run_compute};

const LANES: usize = 64;

fn layout() -> PipelineLayoutDesc {
    let b = |binding| BindingDesc {
        binding,
        kind: BindingKind::SingleSlot,
        count: 1,
    };
    PipelineLayoutDesc {
        sets: vec![SetLayoutDesc {
            bindings: vec![b(0), b(1)],
        }],
        push_bytes: 8,
    }
}

fn inputs() -> Vec<u32> {
    let mut s = 0x5eed_u64;
    (0..LANES)
        .map(|_| {
            s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (s ^ (s >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            (z ^ (z >> 29)) as u32
        })
        .collect()
}

/// Run `name` and its `-Os` build with push words `push`; `want` gives
/// each lane's expected output from its input.
fn check(name: &str, push: [u32; 2], want: impl Fn(u32) -> u32) {
    run(
        &[format!("{name}.spv"), format!("{name}_o.spv")],
        push,
        want,
    );
}

fn run(builds: &[String], push: [u32; 2], want: impl Fn(u32) -> u32) {
    let ia = inputs();
    for spv in builds {
        let path = format!("{}/tests/flow/{spv}", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let words: Vec<u32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        let sh = compile_compute(&words, "main", &Default::default(), &layout())
            .unwrap_or_else(|e| panic!("{spv}: {e}"));
        let d = Dispatch {
            groups: [1, 1, 1],
            buffers: vec![
                Buffer {
                    set: 0,
                    binding: 0,
                    element: 0,
                    data: ia.iter().flat_map(|v| v.to_le_bytes()).collect(),
                },
                Buffer {
                    set: 0,
                    binding: 1,
                    element: 0,
                    data: vec![0xee; 2 * LANES * 4],
                },
            ],
            images: vec![],
            push: push.to_vec(),
            max_steps: 1 << 20,
        };
        let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("{spv}: {e:?}"));
        let ou = out.buffers[1].as_chunks::<4>().0;
        assert!(
            ou.len() >= ia.len(),
            "{spv}: output holds fewer lanes than went in"
        );
        for (i, (&x, o)) in ia.iter().zip(ou).enumerate() {
            let got = u32::from_le_bytes(*o);
            assert_eq!(got, want(x), "{spv} push {push:?} lane {i} input {x:#x}");
        }
    }
}

#[test]
fn break_out_of_a_divergent_loop() {
    check("brk", [0, 0], |x| x & 7);
}

#[test]
fn truth_values_equal_and_unequal() {
    for [u, v] in [[0, 0], [1, 0], [7, 9]] {
        check("truth", [u, v], |x| {
            let bit = |k: u32| x >> k & 1 != 0;
            let (a, u, v) = (bit(0), u != 0, v != 0);
            let held = bit(2) && bit(3);
            let said = [
                a == bit(1),
                held == a,
                held != bit(4),
                u == v,
                u != v,
                a == u,
            ];
            (0..).zip(said).map(|(k, t)| u32::from(t) << k).sum()
        });
    }
}

#[test]
fn continue_in_a_uniform_loop_with_divergent_skips() {
    check("cont", [0, 0], |x| {
        (0..8u32)
            .filter(|k| (x >> k) & 1 == 0)
            .map(|k| k * k + 1)
            .sum()
    });
}

#[test]
fn more_values_than_fit_twice_carried_past_a_divergent_continue() {
    check("wide", [0, 0], |x| {
        let mut a: Vec<[u32; 4]> = (0..40u32)
            .map(|j| core::array::from_fn(|c| x.wrapping_mul(4 * j + 1 + c as u32)))
            .collect();
        for k in (0..8u32).filter(|k| (x >> k) & 1 == 0) {
            for j in 0..40 {
                let next = a[(j + 1) % 40];
                for c in 0..4 {
                    a[j][c] = a[j][c].wrapping_mul(31).wrapping_add(k ^ (next[c] >> 3));
                }
            }
        }
        a.iter().fold(0u32, |h, v| {
            (h ^ v[0] ^ (v[1] << 1) ^ (v[2] << 2) ^ (v[3] << 3)).wrapping_mul(16_777_619)
        })
    });
}

#[test]
fn inner_break_and_continue_and_outer_continue() {
    check("nest", [0, 0], |x| {
        let mut a = 0u32;
        for j in 0..(x & 3) + 1 {
            let mut k = 0u32;
            loop {
                if k > ((x >> 4) & 7) + j {
                    break;
                }
                if (x >> k) & 1 == 1 {
                    k += 2;
                    continue;
                }
                a = a.wrapping_add(k);
                k += 1;
            }
            if (x >> 8) & (1 << j) != 0 {
                continue;
            }
            a = a.wrapping_mul(3).wrapping_add(j);
        }
        a
    });
}

#[test]
fn uniform_branch_inside_a_divergent_one() {
    for pu0 in [13, 12] {
        check("uniindiv", [pu0, 0], |x| match (x & 1, pu0) {
            (1, 13) => x.wrapping_add(1),
            (1, _) => x.wrapping_mul(2),
            _ => 3,
        });
    }
}

#[test]
fn divergent_if_else_chain_with_values() {
    check("ifelse", [0, 0], |x| match x & 3 {
        1 => x.wrapping_mul(3),
        2 => x.wrapping_add(7),
        _ => 5 ^ x,
    });
}

#[test]
fn return_inside_a_loop_inside_an_if() {
    check("retloop", [0, 0], |x| {
        if x & 2 != 0 { ((x >> 2) & 3) + 100 } else { 5 }
    });
}

#[test]
fn scalar_counter_read_after_a_divergent_break() {
    check("scalarout", [0, 40], |x| {
        (0..16u32).find(|k| k * k > (x & 255)).unwrap_or(16) + 40
    });
}

#[test]
fn uniform_switch_with_fallthrough() {
    for pu0 in [0, 1, 2, 3, 7] {
        check("sw", [pu0, 0], |x| match pu0 {
            0 => x,
            1 | 2 => x.wrapping_add(1).wrapping_mul(5),
            3 => 0,
            _ => 9,
        });
    }
}

#[test]
fn divergent_break_out_of_a_uniform_switch_that_every_lane_takes() {
    check("swbrk", [0, 3], |x| {
        (0..3u32)
            .filter(|k| (x >> k) & 1 == 0 && (x >> (k + 8)) & 1 != 0)
            .map(|k| k * k + 1)
            .sum()
    });
}

#[test]
fn divergent_switch_with_fallthrough() {
    check("divsw", [0, 0], |x| match x & 3 {
        0 => 10,
        1 => x.wrapping_add(3),
        2 => 3,
        _ => 7,
    });
}

#[test]
fn do_while_with_a_divergent_back_edge() {
    check("dowhile", [0, 0], |x| {
        let (mut k, mut s) = (0u32, 1u32);
        loop {
            s = s.wrapping_mul(3).wrapping_add(k);
            k += 1;
            if k >= x & 7 {
                break s;
            }
        }
    });
}

#[test]
fn return_and_continue_in_one_loop() {
    check("retcont", [0, 0], |x| {
        let mut s = 0u32;
        for k in 0..8u32 {
            if k == x & 15 {
                return s;
            }
            if (x >> k) & 1 != 0 {
                continue;
            }
            s += k;
        }
        s + 1000
    });
}

#[test]
fn constant_tables_read_at_running_and_uniform_indices() {
    let big = |k: u32| [k.wrapping_mul(2_654_435_761), k ^ 0xa5a5_a5a5];
    let small = [3, 1, 4, 1];
    check("table", [17, 0], |x| {
        let e = big(x % 300);
        e[0].wrapping_add(big((x >> 9) % 300)[1].wrapping_mul(3))
            .wrapping_add(big(17)[0] ^ small[(x & 3) as usize])
            .wrapping_add(e[1])
    });
}

#[test]
fn bit_fields_at_running_offsets() {
    let sext = |v: u32, bits: u32| ((v << (32 - bits)) as i32 >> (32 - bits)) as u32;
    let (w, at) = (0xdead_beef_u32, 9);
    check("bits", [w, at], |x| {
        let o = x % 29;
        ((x >> o) & 7)
            .wrapping_add(sext(x >> (o + 1), 3).wrapping_mul(7))
            .wrapping_add(((w >> at) & 31) * 13)
            .wrapping_add(sext(w >> (at + 2), 6).wrapping_mul(17))
            .wrapping_add(x.wrapping_mul(3))
    });
}

#[test]
fn regions_live_only_where_defined() {
    let passes = 2;
    check("regions", [0, passes], |x| {
        (0..10).fold(0u32, |s, r| {
            let mut t: [u32; 24] = core::array::from_fn(|j| x >> j);
            for _ in 0..=(x >> r & 3) {
                for n in 0..passes {
                    for (j, v) in (0u32..).zip(&mut t) {
                        *v = v.wrapping_mul(3).wrapping_add(j + n);
                    }
                }
            }
            t.iter().fold(s, |s, &v| s.wrapping_mul(31).wrapping_add(v))
        })
    });
}

#[test]
fn halves_unpacked_and_lowest_set_bits() {
    let lsb = |v: u32| if v == 0 { u32::MAX } else { v.trailing_zeros() };
    let wide = |h: u32| (half(h & 0xffff) as f32).to_bits();
    check("unpack", [0, 9], |x| {
        let y = x & 0xbfff_bfff;
        (wide(y) ^ wide(y >> 16).wrapping_mul(5))
            .wrapping_add(lsb(x >> (x & 31)).wrapping_mul(19))
            .wrapping_add(u32::MAX.wrapping_mul(23))
    });
}

#[test]
fn local_array_written_and_read_by_running_indices() {
    check("localarr", [0, 0], |x| {
        let mut a = [[0u32; 2]; 6];
        for (k, e) in (0u32..).zip(&mut a) {
            *e = [x >> (k * 5), k.wrapping_mul(x)];
        }
        a[(x % 6) as usize][1] = 77;
        (0..x & 7).fold(0u32, |s, k| {
            s.wrapping_mul(31)
                .wrapping_add(a[(x.wrapping_add(k) % 6) as usize][0])
                .wrapping_add(a[(k % 6) as usize][1])
        })
    });
}

#[test]
fn local_grid_written_and_read_by_two_running_indices() {
    check("localgrid", [0, 0], |x| {
        let mut g = [[0u32; 4]; 3];
        for (j, row) in (0u32..).zip(&mut g) {
            for (n, e) in (0u32..).zip(row) {
                *e = j * 4 + n;
                if n <= x & 3 {
                    *e = e.wrapping_add(x >> (j + n));
                }
            }
        }
        g[(x % 3) as usize][((x >> 2) % 4) as usize] = 77;
        g.iter()
            .flatten()
            .fold(0u32, |s, &e| s.wrapping_mul(31).wrapping_add(e))
    });
}

#[test]
fn pointers_made_in_a_loop_lanes_leave_apart_are_used_after_it() {
    // zink's shape: the chains to a push word, a buffer's first word and
    // the lane's own output are made in the loop's header, and only used
    // once every lane has left.
    let first = inputs()[0];
    run(&["chainloop.spv".into()], [0, 40], |x| {
        let s = (0..x & 7).fold(0u32, |s, k| s.wrapping_mul(3).wrapping_add(k));
        s.wrapping_add(40).wrapping_add(first)
    });
}

#[test]
fn calls_lowered_where_they_stand() {
    fn first_over(mut x: u32, limit: u32) -> u32 {
        for k in 0..16u32 {
            if k * k > limit {
                return k.wrapping_add(x);
            }
            if (x >> k) & 1 != 0 {
                continue;
            }
            x = x.wrapping_add(3);
        }
        x ^ 0x55
    }
    fn pick(x: u32) -> u32 {
        let x = match x & 3 {
            0 => return first_over(x, x & 63),
            1 => first_over(x >> 3, 20),
            2 => return 7,
            _ => x,
        };
        x.wrapping_mul(5)
    }
    fn bump(acc: &mut u32, by: u32) -> [u32; 2] {
        if by & 1 != 0 {
            *acc = acc.wrapping_add(by);
            return [by, *acc];
        }
        *acc ^= by;
        [*acc, by]
    }
    for push in [[2, 9], [0, 0]] {
        let scaled = |k: u32| if k > 4 { k * push[0] } else { k + push[1] };
        check("calls", push, |x| {
            let mut acc = pick(x);
            for k in 0..(x & 3) + 1 {
                let pair = bump(&mut acc, x >> (k * 4));
                acc = acc.wrapping_add(pair[0] ^ (pair[1] << 1));
            }
            if x & 16 != 0 {
                acc.wrapping_add(scaled(3) + scaled(6))
            } else {
                acc.wrapping_mul(3)
            }
        });
    }
}

#[test]
fn matrices() {
    type M = Vec<Vec<i64>>;
    let bits = |x: u32, at: u32| ((x >> at) & 3) as i64;
    let mul = |a: &M, b: &M| -> M {
        let col = |bc: &Vec<i64>| {
            (0..a[0].len())
                .map(|r| (0..a.len()).map(|k| a[k][r] * bc[k]).sum())
                .collect()
        };
        b.iter().map(col).collect()
    };
    let transpose = |a: &M| -> M {
        (0..a[0].len())
            .map(|r| a.iter().map(|c| c[r]).collect())
            .collect()
    };
    fn det(a: &M) -> i64 {
        let Some((first, rest)) = a.split_first() else {
            return 1;
        };
        (0..first.len())
            .map(|r| {
                let left = |c: &Vec<i64>| {
                    let mut c = c.clone();
                    c.remove(r);
                    c
                };
                let sign = if r.is_multiple_of(2) { 1 } else { -1 };
                sign * first[r] * det(&rest.iter().map(left).collect())
            })
            .sum()
    }
    let inverse = |a: &M| -> M {
        let n = a.len();
        let cofactor = |c: usize, r: usize| {
            let cols = (0..n).filter(|&k| k != c);
            let rows = |k: usize| (0..n).filter(|&j| j != r).map(move |j| a[k][j]);
            let sign = if (c + r).is_multiple_of(2) { 1 } else { -1 };
            sign * det(&cols.map(|k| rows(k).collect()).collect())
        };
        (0..n)
            .map(|c| (0..n).map(|r| cofactor(r, c)).collect())
            .collect()
    };
    let fold = |h: u32, v: &[i64]| {
        v.iter()
            .fold(h, |h, &s| h.wrapping_mul(31).wrapping_add(s as u32))
    };
    check("mats", [0, 0], |x| {
        let b = |at| bits(x, at);
        let m: M = (0..3)
            .map(|c| (0..3).map(|r| b(c * 6 + r * 2)).collect())
            .collect();
        let v: M = vec![vec![b(18), b(20), b(22)]];
        let n: M = vec![v[0].clone(), m[1].clone()];
        let t = transpose(&n);
        let (tn, nt) = (mul(&t, &n), mul(&n, &t));
        let mv = mul(&m, &v);
        let vm = mul(&transpose(&m), &v);
        let o = mul(&mv, &transpose(&v));
        let o = transpose(&o);
        let l: M = vec![vec![1, b(0), b(2)], vec![0, 1, b(4)], vec![0, 0, 1]];
        let u: M = vec![vec![1, 0, 0], vec![b(6), 1, 0], vec![b(8), b(10), 1]];
        let inv = inverse(&mul(&l, &u));
        let big: M = vec![
            vec![1, 0, 0, 0],
            vec![b(12), 1, 0, 0],
            vec![b(14), b(16), 1, 0],
            vec![b(18), b(20), b(22), 1],
        ];
        let two: M = vec![vec![1, b(24)], vec![b(26), 1 + b(24) * b(26)]];
        let mut h = fold(fold(7, &mv[0]), &vm[0]);
        h = fold(h, &[tn[0][0], tn[0][1], tn[1][1]]);
        for c in 0..3 {
            let sum: Vec<i64> = (0..3).map(|r| m[c][r] * 2 + inv[c][r]).collect();
            h = fold(fold(fold(h, &nt[c]), &o[c]), &sum);
        }
        let dets = [det(&m), det(&mul(&big, &transpose(&big))), det(&two)];
        h = fold(h, &dets);
        h = inverse(&big).iter().fold(h, |h, c| fold(h, c));
        fold(h, &inverse(&two).concat())
    });
}

#[test]
fn three_operands_each_a_literal_of_its_own() {
    run(&["fma3.spv".into()], [0, 0], |_| {
        1.1f32.mul_add(2.2, 3.3).to_bits()
    });
}

fn half(h: u32) -> f64 {
    let (e, m) = ((h >> 10) & 31, f64::from(h & 0x3ff));
    let mag = match e {
        0 => m * 2f64.powi(-24),
        31 if m == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1024.0 + m) * 2f64.powi(e as i32 - 25),
    };
    if h & 0x8000 != 0 { -mag } else { mag }
}

fn to_half(x: f64) -> u32 {
    let sign = if x.is_sign_negative() { 0x8000 } else { 0 };
    let a = x.abs();
    if a >= 65520.0 {
        return sign | 0x7c00;
    }
    let e = (a.log2().floor() as i32).max(-14);
    let steps = (a * 2f64.powi(10 - e)).round_ties_even() as u32;
    sign | ((((e + 14) as u32) << 10) + steps)
}

#[test]
fn halves_load_widen_narrow_and_store() {
    check("halves", [0, 0], |x| {
        let wide = (((x & 0xffff) as u16 as i16 as i32 as u32) >> 8) ^ (x >> 16);
        let (vx, vy) = (half(x & 0xffff), half(x >> 16));
        let y = if vy.is_nan() { 3.0 } else { vy };
        let z = if vx < 0.0 { -y } else { y } * 0.5;
        (wide.wrapping_add(x) & 0xffff) | to_half(z) << 16
    });
}

#[test]
fn halves_computed_with() {
    for pu0 in [3, 100, 70000] {
        check("halfmath", [pu0, 0], |x| {
            let x = x & 0xfbff_fbff;
            let r = |v: f64| half(to_half(v));
            let bits = |v: f64| if v.is_nan() { to_half(7.0) } else { to_half(v) };
            let single = |v: f64| v as f32;
            let (a, b, k) = (half(x & 0xffff), half(x >> 16), r(f64::from(pu0)));
            let step = |h: u32, t: u32| h.wrapping_mul(31).wrapping_add(t);
            let sum = |ts: &[u32]| {
                let weighed = ts.iter().zip([1, 3, 5, 7]).map(|(&t, w)| t.wrapping_mul(w));
                weighed.fold(0u32, u32::wrapping_add)
            };
            let mut h = bits(a + b);
            h = step(h, bits(a - r(b * k)));
            h = step(h, bits(a * b));
            h = step(h, bits((single(a) * (1.0 / single(b))).into()));
            h = step(h, bits(a.abs().sqrt()));
            h = step(h, bits(single(a).mul_add(single(b), single(k)).into()));
            let clamped = a.max(-k).min(k);
            h = step(h, sum(&[bits(a.min(b)), bits(a.max(k)), bits(clamped)]));
            let whole = r(a * 0.375).trunc();
            let rounded = [a.floor(), b.ceil(), whole, b - b.floor()];
            h = step(h, sum(&rounded.map(bits)));
            let sign = if a > 0.0 {
                1.0
            } else if a < 0.0 {
                -1.0
            } else {
                a
            };
            let mixed = (single(b) - single(a)).mul_add(0.25, single(a));
            let stepped = if b < a { 0.0 } else { 1.0 };
            h = step(h, sum(&[bits(sign), bits(mixed.into()), bits(stepped)]));
            let said = [a < b, a >= k, r(a * b).is_infinite(), a == -b];
            h = step(h, (0..).zip(said).map(|(n, t)| u32::from(t) << n).sum());
            let v = [r(r(a * 0.5) + 3.25), r(r(b * 0.5) - 1.5)];
            let dot = single(v[0]) * single(b) + single(v[1]) * single(a);
            h = step(h, sum(&[bits(dot.into()), bits(v[0])]));
            let whole = a.clamp(-1000.0, 1000.0) as i32 as u32;
            let narrowed = bits((single(b) * 1.0001).into());
            let converted = sum(&[whole, bits(f64::from((x >> 3) as i16))]);
            step(h, converted.wrapping_add(narrowed))
        });
    }
}

#[test]
fn bytes_unpack_compute_pack_and_store() {
    check("bytes", [0, 0], |x| {
        let b = x.to_le_bytes().map(|b| b as i8);
        let s = b[1] >> 2;
        let u = x.to_le_bytes()[2] >> 3;
        let m = b[2].wrapping_mul(3).wrapping_add(s);
        let lt = b[3] < -5;
        let top = (f32::from(b[0]) * 0.5 + f32::from(b[3])) as i32 as u8;
        u32::from_le_bytes([u, m as u8, lt.into(), top])
    });
}

fn smod<T>(a: T, d: T) -> T
where
    T: Copy + PartialOrd + Default + core::ops::Rem<Output = T> + core::ops::Add<Output = T>,
{
    let (zero, r) = (T::default(), a % d);
    if r != zero && (r < zero) != (d < zero) {
        r + d
    } else {
        r
    }
}

#[test]
fn long_integers_computed_with() {
    for [pu0, pu1] in [
        [0, 0],
        [0x1234_f00d, 3],
        [0xffff_8000, 0x10b],
        [7, 0xffff_ffe1],
    ] {
        check("long", [pu0, pu1], |x| {
            let u = u64::from(pu0) << 32 | u64::from(pu1);
            let v = u
                .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                .wrapping_add((u64::from(x) << 29).wrapping_mul(u64::from(x.wrapping_add(1))));
            let (s, t) = (v as i64 >> 3, (u as i64).wrapping_sub(i64::from(x) << 34));
            let (n, un) = (x >> 5 & 63, pu1 & 63);
            let step = |h: u64, t: u64| h.wrapping_mul(31).wrapping_add(t);
            let z = |v: i64| v as u64;
            let mut h = v.wrapping_add(u);
            h = step(h, v.wrapping_sub(u >> 7));
            h = step(h, v << n ^ v >> n ^ z(s >> n));
            h = step(
                h,
                (u << un)
                    .wrapping_add(u >> un)
                    .wrapping_add(z(u as i64 >> un))
                    .wrapping_add(v << un),
            );
            h = step(h, v << 32 ^ v >> 40 ^ z(s >> 33) ^ z(s >> 5) ^ v << 7);
            h = step(h, z(s.wrapping_neg()).wrapping_add(!v));
            h = step(
                h,
                z(t.wrapping_abs())
                    .wrapping_add(z(t.signum()).wrapping_mul(3))
                    .wrapping_add(z(s.signum()).wrapping_mul(5)),
            );
            h = step(
                h,
                u.min(v)
                    .wrapping_add(u.max(v).wrapping_mul(3))
                    .wrapping_add(u.min(u.wrapping_mul(3)))
                    .wrapping_add(z((u as i64).wrapping_abs())),
            );
            h = step(
                h,
                z(s.min(t)) ^ z(s.max(t)) ^ z(s.max(t).min(t.wrapping_add(77))),
            );
            h = step(h, v.max(u).min(u.wrapping_add(1 << 40)));
            let said = [
                u < v,
                s < t,
                s >= t,
                v <= u,
                t > s,
                u == v,
                s != t,
                u > v,
                s <= t,
                v >= u,
                u < u ^ 5,
                (u as i64) < (u >> 1) as i64,
                ((u ^ u64::from(x)) as i64) < u as i64,
                (u ^ u64::from(x)) as i64 >= (u ^ u64::from(x >> 1)) as i64,
            ];
            h = step(h, (0..).zip(said).map(|(k, t)| u64::from(t) << k).sum());
            let w = [(u, v), (v, u)].map(|(a, b)| {
                let k = if a < b { 3 + 2 * u64::from(a == v) } else { a };
                k.wrapping_mul(b).wrapping_add(h)
            });
            let r = [(w[1], w[0]), (w[0], w[1]), (h, w[0])];
            let r = r.map(|(a, b)| a.wrapping_add(b.wrapping_mul(3)));
            let swizzled = r[0].wrapping_mul(r[2]).wrapping_sub(r[1]);
            h = step(h, (w[0] ^ w[1]).wrapping_add(swizzled));
            let (d, e) = (v >> (x & 31) | 1, t | 1);
            h = step(h, (v / d).wrapping_add((v % d).wrapping_mul(5)));
            h = step(
                h,
                z(s.wrapping_div(e)).wrapping_add(z(smod(s, e)).wrapping_mul(7)),
            );
            h = step(
                h,
                (u / (u64::from(pu1) + 3)).wrapping_add(u % (u64::from(pu0) | 1)),
            );
            h = step(
                h,
                z(i64::from(s as i32))
                    .wrapping_add(u64::from((v >> 20) as u32))
                    .wrapping_add(z(i64::from(x as i32))),
            );
            h as u32 ^ ((h >> 32) as u32).wrapping_mul(0x9e37_79b9)
        });
    }
}

#[test]
fn long_carries_products_and_mixed_shifts() {
    run(&["longwide.spv".into()], [0, 0], |x| {
        let y = x.wrapping_mul(0x9e37_79b9);
        let (a, b) = (
            u64::from(x) << 32 | u64::from(y),
            u64::from(y) << 32 | u64::from(!x),
        );
        let (sum, carry) = a.overflowing_add(b);
        let (diff, borrow) = a.overflowing_sub(b);
        let whole = u128::from(a) * u128::from(b);
        let swhole = i128::from(a as i64) * i128::from(b as i64);
        let terms = [
            sum,
            carry.into(),
            diff,
            borrow.into(),
            whole as u64,
            (whole >> 64) as u64,
            swhole as u64,
            (swhole >> 64) as u64,
            u64::from(x << (b & 31)),
            i64::from(x as i32 >> (b & 31)) as u64,
            a >> (y & 31),
            (a as i64 >> (x & 63)) as u64,
        ];
        let h = terms
            .into_iter()
            .reduce(|h, t| h.wrapping_mul(31).wrapping_add(t))
            .unwrap();
        h as u32 ^ (h >> 32) as u32
    });
}

#[test]
fn constants_specialized_at_their_own_width() {
    run(&["specwide.spv".into()], [0, 0], |x| {
        let s8 = (-100i8).wrapping_add(-29);
        let m = 0x1_0000_0001u64.wrapping_mul(0x1_0000_0001);
        let terms = [
            s8 as u32,
            if s8 < -100 { 7 } else { 9 },
            u32::from(-2i16 as u16 >> 1),
            m as u32,
            (m >> 32) as u32,
            (m >> 33) as u32,
            (-5i64 as u64 >> 40) as u32,
            7,
        ];
        (terms.into_iter()).fold(x, |h, t| h.wrapping_mul(31).wrapping_add(t))
    });
}

#[test]
fn narrow_integers_computed_with() {
    for [pu0, pu1] in [[0, 0], [0x1234_f00d, 3], [0xffff_8000, 0x10b]] {
        check("narrow", [pu0, pu1], |x| {
            let (a, b) = (x as i16, (x >> 16) as i16);
            let (ua, ub) = (x as u16, (x >> 16) as u16);
            let (c, uc) = ((x >> 8) as i8, (x >> 24) as u8);
            let (d, ud) = (b | 1, ub | 1);
            let by = u32::from(uc & 15);
            let (s, s8, z) = (|v: i16| v as u32, |v: i8| v as u32, u32::from);
            let step = |h: u32, t: u32| h.wrapping_mul(31).wrapping_add(t);
            let mut h = s(a.wrapping_mul(b).wrapping_add(c.into()));
            let rem = if a == i16::MIN && d == -1 {
                0
            } else {
                smod(a, d)
            };
            h = step(h, s(a.wrapping_div(d)).wrapping_add(s(rem) << 3));
            h = step(h, z(ua / ud) + (z(ua % ud) << 5));
            let shifts = [s(a >> by), z(ua >> by) * 3, s(a << by).wrapping_mul(5)];
            h = step(h, shifts.iter().fold(0, |t, &v| t.wrapping_add(v)));
            h = step(h, s(a.min(b)).wrapping_add(z(ua.max(ub)) * 7));
            let sized = [
                s8(c.clamp(-20, 50)),
                s(a.wrapping_abs()).wrapping_mul(9),
                s8(c.signum()).wrapping_mul(11),
            ];
            h = step(h, sized.iter().fold(0, |t, &v| t.wrapping_add(v)));
            let said = [a < b, ua < ub, c >= uc as i8, uc > c as u8];
            h = step(h, (0..).zip(said).map(|(k, t)| u32::from(t) << k).sum());
            let floats = (f32::from(a) * 0.25 + f32::from(uc)) as i32 as u32;
            h = step(h, floats.wrapping_add(s8((f32::from(c) * 0.5) as i8)));
            let v = [(a, 3), (b, -5)].map(|(e, by)| e.wrapping_mul(by).wrapping_sub(c.into()));
            let w = [uc.wrapping_add(200), (c as u8).wrapping_add(100)];
            h = step(
                h,
                (s(v[0]) ^ s(v[1])).wrapping_add(u32::from(w[0]) * u32::from(w[1])),
            );
            let (u, k) = (pu0 as i16, pu1 as u8);
            let uniform = [
                s(u.wrapping_mul(u) >> k),
                u32::from(k / (k | 1)),
                u32::from(u.wrapping_neg() < i16::from(k)),
            ];
            h = step(h, uniform.iter().fold(0, |t, &v| t.wrapping_add(v)));
            h = match a & 3 {
                0 => h.wrapping_add(5),
                1 => (h ^ 0x55).wrapping_add(z(!ua)),
                2 => h.wrapping_add(z(!ua)),
                _ => h.wrapping_mul(3),
            };
            (0..5i8).fold(h, |h, n| h.wrapping_add(s8(n.wrapping_mul(c))))
        });
    }
}

#[test]
fn narrow_carries_products_and_dot_products() {
    run(&["narrowwide.spv".into()], [0, 0], |x| {
        let y = x.wrapping_mul(0x9e37_79b9);
        let (a16, b16) = (x as u16, (x >> 16) as u16);
        let (a8, b8) = (x as i8, (x >> 8) as i8);
        let (sum, carry) = a16.overflowing_add(b16);
        let (diff, borrow) = a16.overflowing_sub(b16);
        let whole = u32::from(a16) * u32::from(b16);
        let swhole = i16::from(a8) * i16::from(b8);
        let (s, u) = (|b: u8| i64::from(b as i8), i64::from);
        let dot = |f: fn(u8) -> i64, g: fn(u8) -> i64, a: &[u8], b: &[u8]| -> i64 {
            a.iter().zip(b).map(|(&a, &b)| f(a) * g(b)).sum()
        };
        let (va, vb) = (x.to_le_bytes(), y.to_le_bytes());
        let (sdot, udot, sudot) = (
            dot(s, s, &va, &vb),
            dot(u, u, &va, &vb),
            dot(s, u, &va, &vb),
        );
        let ends = if x >> 8 & 1 != 0 { 0x7fff_ff00 } else { 0 };
        let acc = i64::from(((y & 0x8000_00ff) ^ ends) as i32);
        let sat32 = (acc + sdot).clamp(i32::MIN.into(), i32::MAX.into());
        let vs = (x & 0x0707_3f3f).to_le_bytes();
        let sat16 = i64::from(b16 as i16) + dot(s, s, &vs[..2], &vb[2..]);
        let sat16 = sat16.clamp(i16::MIN.into(), i16::MAX.into());
        let sat8 = (u(b8 as u8) + dot(u, u, &vs[2..], &vs[2..])).min(255);
        let terms = [
            sum.into(),
            carry.into(),
            diff.into(),
            borrow.into(),
            whole & 0xffff,
            whole >> 16,
            swhole as i8 as u32,
            (swhole >> 8) as u32,
            sdot as u32,
            udot as u32,
            sudot as u32,
            sdot as i16 as u32,
            sudot as u32,
            (udot + u64::from(y) as i64).min(u32::MAX.into()) as u32,
            sat32 as u32,
            sat16 as u32,
            sat8 as u32,
        ];
        let h = (terms.iter()).fold(0u32, |h, &t| h.wrapping_mul(31).wrapping_add(t));
        match a8 >> 5 {
            -1 => h.wrapping_add(3),
            2 => h ^ 31,
            _ => h.wrapping_mul(3),
        }
    });
}

#[test]
fn operations_built_of_others() {
    check("ops", [0, 0], |x| {
        let (s, d) = (x as i32, ((x >> 16) as i32 - 0x7fff) | 1);
        let f = |at: u32| ((x >> at) & 7) as f32;
        let dot = f(0) * f(9) + f(3) * 2.0 + f(6) * f(12);
        let b = [x & 1 != 0, x & 2 != 0, x & 4 != 0];
        let q = (((x >> 20) & 3) as f32 - 1.0) / ((x >> 22) & 1) as f32;
        let flags = [
            b.contains(&true),
            !b.contains(&false),
            q.is_nan(),
            q.is_infinite(),
        ];
        let flags = (8..)
            .zip(flags)
            .fold(0, |r, (at, on)| r | (on as u32) << at);
        let rem = s % d;
        let modulo = if rem != 0 && (rem ^ d) < 0 {
            rem + d
        } else {
            rem
        };
        (dot as u32 | flags) ^ ((s / d) as u32).wrapping_mul(0x9e37_79b9) ^ ((modulo as u32) << 12)
    });
}
