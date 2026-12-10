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
