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
