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
