//! Rebuild `subgroup/*.spv` with `glslangValidator -V --target-env vulkan1.1`.

use stel_compiler::WaveSize;

mod common;

const LANES: u32 = 64;

fn run_lanes(name: &str, lanes: u32, per: usize, wave: WaveSize) -> Vec<Vec<u32>> {
    let slots = lanes as usize * per;
    let words = common::run(&format!("subgroup/{name}"), [1, 1, 1], slots, wave);
    words.chunks(per).map(<[u32]>::to_vec).collect()
}

fn run(name: &str, per: usize, wave: WaveSize) -> Vec<Vec<u32>> {
    run_lanes(name, LANES, per, wave)
}

fn each_lane(name: &str, per: usize, check: impl Fn(u32, u32, &[u32])) {
    for wave in WaveSize::BOTH {
        for (i, got) in (0..LANES).zip(run(name, per, wave)) {
            check(wave.lanes(), i, &got);
        }
    }
}

#[test]
fn shuffles_by_index_xor_up_and_down() {
    each_lane("shuffle", 9, |lanes, i, got| {
        let (base, l) = (i - i % lanes, i % lanes);
        let x = |k: u32| (base + k) * 7 + 3;
        let flag = |k: u32| u32::from((base + k).is_multiple_of(3));
        let pair = x(l ^ 1) ^ !x(l ^ 1);
        let want = [
            Some(x((l * 5) & 31)),
            Some(x(l ^ 6)),
            (l + 3 < lanes).then(|| x(l + 3)),
            (l >= 2).then(|| x(l - 2)),
            (l < 32).then(|| flag(31 - l)),
            Some(pair),
            Some(x(5) + 9),
            Some(if l.is_multiple_of(4) { 0 } else { x(l | 1) }),
            Some(if l < 8 { x(l ^ 4) } else { 0 }),
        ];
        for (k, (g, w)) in got.iter().zip(want).enumerate() {
            if let Some(w) = w {
                assert_eq!(*g, w, "{lanes} lanes, lane {i} output {k}");
            }
        }
    });
}

fn fold<T>(lanes: impl Iterator<Item = T>, unit: T, op: impl Fn(T, T) -> T) -> T {
    lanes.fold(unit, op)
}

#[test]
fn folds_over_the_lanes_on_whole_and_lane_by_lane() {
    each_lane("arith", 27, |lanes, i, got| {
        let (base, l) = (i - i % lanes, i % lanes);
        let wave = 0..lanes;
        let x = |k: u32| (base + k) * 7 + 3;
        let s = |k: u32| k as i32 - 16;
        let f = |k: u32| s(k) as f32 * 0.5;
        let add = |a: u32, b: u32| a.wrapping_add(b);
        let mul = |a: u32, b: u32| a.wrapping_mul(b);
        let three = |k: u32| k % 3 + 1;
        let truth = |b: bool| u32::from(b);
        let on = |k: &u32| k % 3 != 1;
        let want = [
            fold(wave.clone().map(x), 0, add),
            fold(wave.clone().map(f), 0.0, |a, b| a + b).to_bits(),
            fold(wave.clone().map(three), 1, mul),
            fold(wave.clone().map(|k| (k % 2 + 1) as f32), 1.0, |a, b| a * b).to_bits(),
            fold(wave.clone().map(s), i32::MAX, i32::min) as u32,
            fold(wave.clone().map(x), u32::MAX, u32::min),
            fold(wave.clone().map(f), f32::INFINITY, f32::min).to_bits(),
            fold(wave.clone().map(s), i32::MIN, i32::max) as u32,
            fold(wave.clone().map(x), 0, u32::max),
            fold(wave.clone().map(f), f32::NEG_INFINITY, f32::max).to_bits(),
            fold(wave.clone().map(|k| x(k) | 0x100), u32::MAX, |a, b| a & b),
            fold(wave.clone().map(|k| 1u32.wrapping_shl(k)), 0, |a, b| a | b),
            fold(wave.clone().map(x), 0, |a, b| a ^ b),
            truth(wave.clone().all(|k| k != 5)),
            truth(wave.clone().any(|k| k == 5)),
            truth(wave.clone().filter(|&k| k < 3).count() % 2 == 1),
            fold((0..=l).map(x), 0, add),
            fold((0..l).map(x), 0, add),
            fold((0..=l).map(|k| -s(k)), i32::MIN, i32::max) as u32,
            fold((0..l).map(three), 1, mul),
            if on(&l) {
                fold(wave.clone().filter(on).map(x), 0, add)
            } else {
                0
            },
            if on(&l) {
                fold((0..l).filter(on).map(x), 0, add)
            } else {
                0
            },
            lanes,
            if l < 7 { 7 } else { 0 },
            fold(wave.clone().map(x), 0, add) ^ lanes << 20,
            fold((0..l).map(f), 0.0, |a, b| a + b).to_bits(),
            truth(l >= 9),
        ];
        for (k, (g, w)) in got.iter().zip(want).enumerate() {
            assert_eq!(*g, w, "{lanes} lanes, lane {i} output {k}");
        }
    });
}

#[test]
fn votes_ballots_and_broadcasts_over_the_lanes_on() {
    each_lane("ballot", 33, |lanes, i, got| {
        let (base, l) = (i - i % lanes, i % lanes);
        let wave = 0..lanes;
        let x = |k: u32| (base + k) * 7 + 3;
        let truth = |b: bool| u32::from(b);
        let low = |m: u64| m as u32;
        let high = |m: u64| (m >> 32) as u32;
        let bit = |w: [u32; 4], k: u32| (w[(k / 32) as usize] >> (k % 32)) & 1;
        let lanes_where =
            |p: &dyn Fn(u32) -> bool| wave.clone().filter(|&k| p(k)).map(|k| 1 << k).sum::<u64>();
        let all = lanes_where(&|_| true);
        let thirds = lanes_where(&|k| k % 3 == 0);
        let on = |k: u32| k % 3 != 1;
        let w = [0x0f0f_00ff, x(l), 0x8000_0001, 0];
        let eq = 1u64 << l;
        let ge = all & u64::MAX << l;
        let one_half = wave.clone().all(|k| (base + k) / 32 == base / 32);
        let want = [
            truth(lanes <= 40),
            0,
            1,
            truth(lanes > 40),
            truth(one_half),
            0,
            truth(one_half),
            truth(lanes <= 40),
            x(5),
            x(0),
            1,
            low(thirds),
            high(thirds),
            bit([(i / 32 + 1).wrapping_mul(0x9e37_79b9), 0, 0, 0], l),
            bit(w, l),
            bit(w, l + 32),
            bit(w, 95 - l),
            thirds.count_ones(),
            (0..=l).filter(|k| k % 3 == 0).count() as u32,
            (0..l).filter(|k| k % 3 == 0).count() as u32,
            20 + i / 32,
            31 - (x(l) | 1).leading_zeros(),
            low(eq) ^ high(eq),
            low(ge),
            low(ge & !eq),
            low(all & !(ge & !eq)),
            low(all & !ge),
            if on(l) { low(lanes_where(&on)) } else { 0 },
            truth(on(l)),
            if on(l) {
                x(0) ^ ((0..l).filter(|&k| on(k)).count() as u32) << 20
            } else {
                0
            },
            63 - thirds.leading_zeros(),
            1,
            if on(l) {
                low(lanes_where(&on)) ^ 1 << 31
            } else {
                0
            },
        ];
        for (k, (g, w)) in got.iter().zip(want).enumerate() {
            assert_eq!(*g, w, "{lanes} lanes, lane {i} output {k}");
        }
    });
}

#[test]
fn folds_votes_and_moves_scalars_of_every_width() {
    each_lane("wide", 72, |lanes, i, got| {
        let (base, l) = (i - i % lanes, i % lanes);
        let wave = 0..lanes;
        let w = |k: u32| u64::from((base + k) * 7 + 3).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let s = |k: u32| w(k) as i64 >> 3;
        let d = |k: u32| f64::from(k as i32 - 16) * 0.3;
        let near = |k: u32| 1.0 + f64::from(k) * 0.01;
        let odd = |k: u32| w(k) | 1;
        let b = |k: u32| (k as i32 * 9 - 100) as i8;
        let ub = |k: u32| ((base + k) * 37) as u8;
        let h = |k: u32| ((base + k) as i32 * 1000 - 20000) as i16;
        let f = |k: u32| (k as i32 - 16) as f32 * 0.25;
        let single = |x: f32| u64::from(x.to_bits());
        let truth = |yes: bool| u64::from(yes);
        let long = |x: u64| [x & 0xffff_ffff, x >> 32];
        let double = |x: f64| long(x.to_bits());
        let word = |x: i64| [x as u32 as u64];
        let longs = [
            fold(wave.clone().map(w), 0, u64::wrapping_add),
            fold(wave.clone().map(odd), 1, u64::wrapping_mul),
            fold(wave.clone().map(s), i64::MAX, i64::min) as u64,
            fold(wave.clone().map(w), u64::MAX, u64::min),
            fold(wave.clone().map(s), i64::MIN, i64::max) as u64,
            fold(wave.clone().map(w), 0, u64::max),
            fold(wave.clone().map(|k| w(k) | 0xff << 32), u64::MAX, |a, b| {
                a & b
            }),
            fold(wave.clone().map(|k| 1u64.wrapping_shl(k * 2)), 0, |a, b| {
                a | b
            }),
            fold(wave.clone().map(w), 0, |a, b| a ^ b),
            fold((0..=l).map(w), 0, u64::wrapping_add),
            fold((0..l).map(odd), 1, u64::wrapping_mul),
            fold((0..l).map(s), i64::MAX, i64::min) as u64,
            fold(wave.clone().map(w), 0, u64::wrapping_add) ^ u64::from(lanes) << 40,
        ];
        let doubles = [
            fold(wave.clone().map(d), 0.0, |a, b| a + b),
            fold(wave.clone().map(near), 1.0, |a, b| a * b),
            fold(wave.clone().map(d), f64::INFINITY, f64::min),
            fold(wave.clone().map(d), f64::NEG_INFINITY, f64::max),
            fold((0..=l).map(d), 0.0, |a, b| a + b),
            fold((0..l).map(d), f64::NEG_INFINITY, f64::max),
            fold(wave.clone().map(d), 0.0, |a, b| a + b)
                * fold(wave.clone().map(|_| 0.1), 0.0, |a, b| a + b),
        ];
        let one_half = lanes == 32;
        let votes = [false, one_half, false, false, false, one_half, false];
        let moved = [
            long(w(5)),
            double(d(0)),
            long(w(l ^ 6)),
            double(d((l * 5) & 31)),
        ];
        let narrow = [
            fold(wave.clone().map(b), 0, i8::wrapping_add).into(),
            fold(wave.clone().map(b), i8::MAX, i8::min).into(),
            fold((0..l).map(b), i8::MAX, i8::min).into(),
            fold((0..l).map(b), i8::MIN, i8::max).into(),
            fold(wave.clone().map(ub), 0, u8::max).into(),
            fold((0..l).map(ub), u8::MAX, u8::min).into(),
            fold(wave.clone().map(|k| ub(k) | 1), 1, u8::wrapping_mul).into(),
            fold((0..=l).map(h), 0, i16::wrapping_add).into(),
            fold((0..l).map(h), i16::MAX, i16::min).into(),
            fold(wave.clone().map(|k| h(k) as u16), 0, |a, b| a ^ b).into(),
            b(l ^ 3).into(),
            0,
        ];
        let halves = [
            fold(wave.clone().map(f), 0.0, |a, b| a + b),
            fold(wave.clone().map(f), f32::INFINITY, f32::min),
            fold((0..l).map(f), f32::NEG_INFINITY, f32::max),
            if lanes == 32 { 256.0 } else { f32::INFINITY },
            f(3),
        ];
        let want = (longs.into_iter().flat_map(long))
            .chain(doubles.into_iter().flat_map(double))
            .chain(votes.map(truth))
            .chain(moved.into_iter().flatten())
            .chain(narrow.into_iter().flat_map(word))
            .chain(halves.map(single));
        for (k, (g, w)) in got.iter().zip(want).enumerate() {
            assert_eq!(u64::from(*g), w, "{lanes} lanes, lane {i} output {k}");
        }
    });
}

#[test]
fn arrays_every_lane_agrees_on_outgrow_registers() {
    use std::num::Wrapping as W;
    each_lane("rows", 5, |lanes, i, got| {
        let base = i - i % lanes;
        let far = |a: u32| W(a * 3 + (a ^ 0x55) * 9);
        let mut all: Vec<[W<u32>; 4]> = (base..base + 32)
            .map(|i| [i * 7 + 3, !i, i << 8, i * i].map(W))
            .collect();
        let mut w = [[W(3); 16], [W(5); 16]].concat();
        w.extend([W(7), W(9)]);
        for k in 32..96 {
            let [x, y, z, w] = all[k - 32];
            let k = k as u32;
            all.push([w + W(k), z + W(1), y + far(k), x]);
        }
        for k in 32..96 {
            w[k % 34] += all[k][0];
        }
        let s = (0..96).step_by(5).fold(far(38 + LANES / lanes), |s, k| {
            s * W(31) + all[k][1] + all[95 - k][2] + w[k % 34]
        });
        let mine = all[(i as usize * 5) % 96];
        let want = [[s].as_slice(), &mine].concat();
        let want: Vec<u32> = want.iter().map(|w| w.0).collect();
        assert_eq!(got, want, "{lanes} lanes, lane {i}");
    });
}

#[test]
fn a_last_wave_short_of_lanes_answers_for_the_lanes_it_has() {
    const GROUP: u32 = 88;
    for wave in WaveSize::BOTH {
        let lanes = wave.lanes();
        for (i, got) in (0..GROUP).zip(run_lanes("tail", GROUP, 20, wave)) {
            let (base, l) = (i - i % lanes, i % lanes);
            let here = base..GROUP.min(base + lanes);
            let x = |k: u32| k * 7 + 3;
            let truth = |b: bool| u32::from(b);
            let add = |a: u32, b: u32| a.wrapping_add(b);
            let mask = |p: &dyn Fn(u32) -> bool| {
                let on = here.clone().filter(|&k| p(k));
                on.map(|k| 1u64 << (k - base)).sum::<u64>()
            };
            let present = mask(&|_| true);
            let fifths = mask(&|k| k % 5 != 0);
            let below = |m: u64, l: u32| (m & ((1u64 << l) - 1)).count_ones();
            let full = if lanes == 64 {
                u64::MAX
            } else {
                u64::from(u32::MAX)
            };
            let (ge, le) = (full & u64::MAX << l, full & !(u64::MAX << l << 1));
            let looped = (0..i % 5).fold(0u32, |r, k| {
                let still = here.clone().filter(|m| m % 5 > k).count() as u32;
                r.wrapping_mul(33).wrapping_add(still)
            });
            let on = |k: u32| (k - base) % 3 != 1;
            let votes = truth(here.clone().all(|k| k - base < 24))
                | truth(here.clone().any(|k| k - base >= 40)) << 1
                | truth(here.clone().all(|k| k / 64 == base / 64)) << 2;
            let want = [
                lanes,
                GROUP.div_ceil(lanes),
                base / lanes,
                l,
                fold(here.clone().map(x), 0, add),
                present as u32,
                (present >> 32) as u32,
                fifths.count_ones(),
                fold((base..=i).map(x), 0, add),
                x(base),
                votes,
                x(base + (l ^ 1)),
                looped,
                ((le >> 32) as u32) ^ ((ge >> 32) as u32),
                fold(here.clone().map(x), 0, u32::max),
                if on(i) {
                    fold((base..i).filter(|&k| on(k)).map(x), 0, add)
                } else {
                    0
                },
                63 - present.leading_zeros(),
                mask(&|k| k - base >= 5).trailing_zeros(),
                below(fifths, l) + truth(i % 5 != 0),
                below(fifths, l) ^ (fifths >> 32) as u32,
            ];
            for (k, (g, w)) in got.iter().zip(want).enumerate() {
                assert_eq!(*g, w, "{lanes} lanes, lane {i} output {k}");
            }
        }
    }
}
