//! Rebuild `shared/*.spv` with `glslangValidator -V --target-env vulkan1.0`.

use stel_compiler::WaveSize;

mod common;

const LANES: u32 = 64;

fn run(name: &str) -> Vec<u32> {
    let run = |wave| common::run(&format!("shared/{name}"), [1, 1, 1], LANES as usize, wave);
    let [narrow, wide] = WaveSize::BOTH.map(run);
    assert_eq!(narrow, wide, "{name}: 32 lanes against 64");
    narrow
}

#[test]
fn a_three_word_vector_through_workgroup_memory() {
    for (i, got) in (0..LANES).zip(run("vec3")) {
        let m = LANES - 1 - i;
        let want = m + (m * 2 + 1) * 100 + (m * 3 + 2) * 10000;
        assert_eq!(got, want, "lane {i}");
    }
}

#[test]
fn bytes_and_halves_through_workgroup_memory() {
    for (i, got) in (0..LANES).zip(run("narrow")) {
        let m = LANES - 1 - i;
        let s8 = (m * 5 + 200) as u8;
        let s16 = (m as i32 * -700) as i16;
        let a = (m + 1) as u8;
        let b = m * 0x0101_0101;
        let c = -(m as i16);
        let want = u32::from(s8)
            ^ (i32::from(s16) as u32).wrapping_mul(3)
            ^ u32::from(a) << 24
            ^ b.wrapping_mul(7)
            ^ (i32::from(c) as u32).wrapping_mul(11);
        assert_eq!(got, want, "lane {i}");
    }
}
