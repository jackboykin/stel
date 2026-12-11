//! Rebuild `subgroup/*.spv` with `glslangValidator -V --target-env vulkan1.1`.

mod common;

const LANES: u32 = 64;
const WAVE: u32 = 32;

fn run(name: &str, per: usize) -> Vec<Vec<u32>> {
    let words = common::run(&format!("subgroup/{name}"), [1, 1, 1], LANES as usize * per);
    words.chunks(per).map(<[u32]>::to_vec).collect()
}

#[test]
fn shuffles_by_index_xor_up_and_down() {
    let lanes = run("shuffle", 9);
    for (i, got) in (0..LANES).zip(lanes) {
        let (base, l) = (i - i % WAVE, i % WAVE);
        let x = |k: u32| (base + k) * 7 + 3;
        let flag = |k: u32| u32::from((base + k).is_multiple_of(3));
        let pair = x(l ^ 1) ^ !x(l ^ 1);
        let want = [
            Some(x((l * 5) & 31)),
            Some(x(l ^ 6)),
            (l + 3 < WAVE).then(|| x(l + 3)),
            (l >= 2).then(|| x(l - 2)),
            Some(flag(31 - l)),
            Some(pair),
            Some(x(5) + 9),
            Some(if l.is_multiple_of(4) { 0 } else { x(l | 1) }),
            Some(if l < 8 { x(l ^ 4) } else { 0 }),
        ];
        for (k, (g, w)) in got.iter().zip(want).enumerate() {
            if let Some(w) = w {
                assert_eq!(*g, w, "lane {i} output {k}");
            }
        }
    }
}

fn fold<T>(lanes: impl Iterator<Item = T>, unit: T, op: impl Fn(T, T) -> T) -> T {
    lanes.fold(unit, op)
}

#[test]
fn folds_over_the_lanes_on_whole_and_lane_by_lane() {
    let lanes = run("arith", 27);
    for (i, got) in (0..LANES).zip(lanes) {
        let (base, l) = (i - i % WAVE, i % WAVE);
        let wave = 0..WAVE;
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
            fold(wave.clone().map(|k| 1 << k), 0, |a, b| a | b),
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
            WAVE,
            if l < 7 { 7 } else { 0 },
            fold(wave.clone().map(x), 0, add) ^ WAVE << 20,
            fold((0..l).map(f), 0.0, |a, b| a + b).to_bits(),
            truth(l >= 9),
        ];
        for (k, (g, w)) in got.iter().zip(want).enumerate() {
            assert_eq!(*g, w, "lane {i} output {k}");
        }
    }
}

#[test]
fn votes_ballots_and_broadcasts_over_the_lanes_on() {
    let lanes = run("ballot", 33);
    for (i, got) in (0..LANES).zip(lanes) {
        let (base, l) = (i - i % WAVE, i % WAVE);
        let wave = 0..WAVE;
        let x = |k: u32| (base + k) * 7 + 3;
        let truth = |b: bool| u32::from(b);
        let bit = |w: u32, k: u32| (w >> (k & 31)) & 1;
        let lanes_where =
            |p: &dyn Fn(u32) -> bool| wave.clone().filter(|&k| p(k)).map(|k| 1 << k).sum::<u32>();
        let thirds = lanes_where(&|k| k % 3 == 0);
        let on = |k: u32| k % 3 != 1;
        let w = [0x0f0f_00ff, x(l), 0x8000_0001, 0];
        let want = [
            1,
            0,
            1,
            0,
            1,
            0,
            1,
            1,
            x(5),
            x(0),
            1,
            thirds,
            0,
            bit((base / WAVE + 1).wrapping_mul(0x9e37_79b9), l),
            bit(w[0], l),
            bit(w[1], l),
            bit(w[2], 95 - l),
            thirds.count_ones(),
            (0..=l).filter(|k| k % 3 == 0).count() as u32,
            (0..l).filter(|k| k % 3 == 0).count() as u32,
            20 + base / WAVE,
            31 - (x(l) | 1).leading_zeros(),
            1 << l,
            u32::MAX << l,
            !1 << l,
            u32::MAX >> (31 - l),
            (1 << l) - 1,
            if on(l) { lanes_where(&on) } else { 0 },
            truth(on(l)),
            if on(l) {
                x(0) ^ ((0..l).filter(|&k| on(k)).count() as u32) << 20
            } else {
                0
            },
            30,
            1,
            if on(l) { lanes_where(&on) ^ 1 << 31 } else { 0 },
        ];
        for (k, (g, w)) in got.iter().zip(want).enumerate() {
            assert_eq!(*g, w, "lane {i} output {k}");
        }
    }
}

#[test]
fn folds_votes_and_moves_scalars_of_every_width() {
    let lanes = run("wide", 72);
    for (i, got) in (0..LANES).zip(lanes) {
        let (base, l) = (i - i % WAVE, i % WAVE);
        let wave = 0..WAVE;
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
            fold(wave.clone().map(|k| 1 << (k * 2)), 0, |a, b| a | b),
            fold(wave.clone().map(w), 0, |a, b| a ^ b),
            fold((0..=l).map(w), 0, u64::wrapping_add),
            fold((0..l).map(odd), 1, u64::wrapping_mul),
            fold((0..l).map(s), i64::MAX, i64::min) as u64,
            fold(wave.clone().map(w), 0, u64::wrapping_add) ^ u64::from(WAVE) << 40,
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
        let votes = [false, true, false, false, false, true, false];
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
            256.0,
            f(3),
        ];
        let want = (longs.into_iter().flat_map(long))
            .chain(doubles.into_iter().flat_map(double))
            .chain(votes.map(truth))
            .chain(moved.into_iter().flatten())
            .chain(narrow.into_iter().flat_map(word))
            .chain(halves.map(single));
        for (k, (g, w)) in got.iter().zip(want).enumerate() {
            assert_eq!(u64::from(*g), w, "lane {i} output {k}");
        }
    }
}

#[test]
fn arrays_every_lane_agrees_on_outgrow_registers() {
    use std::num::Wrapping as W;
    let lanes = run("rows", 5);
    for (i, got) in (0..LANES).zip(lanes) {
        let base = i - i % WAVE;
        let far = |a: u32| W(a * 3 + (a ^ 0x55) * 9);
        let mut all: Vec<[W<u32>; 4]> = (base..base + WAVE)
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
        let s = (0..96).step_by(5).fold(far(40), |s, k| {
            s * W(31) + all[k][1] + all[95 - k][2] + w[k % 34]
        });
        let mine = all[(i as usize * 5) % 96];
        let want = [[s].as_slice(), &mine].concat();
        assert_eq!(
            got,
            want.iter().map(|w| w.0).collect::<Vec<_>>(),
            "lane {i}"
        );
    }
}
