use stel_core::gc::{v12_0_regs as r, v12_0_rsrc_defs as d};
use stel_sim::Output;

use crate::{Shader, bytes, dispatch, image, words};

const LANES: u32 = 64;
const HELD: u32 = 10;

fn run(file: &str, uints: &[u32], ints: &[u32]) -> Output {
    let texels = |binding, format, height, texels| {
        let format = (format, [0, 4, 4, 5]);
        image(
            binding,
            format,
            r::SQ_RSRC_IMG_2D,
            [8, height, 1],
            bytes(texels),
        )
    };
    let mut d = dispatch(
        [1; 3],
        vec![vec![0xee; (LANES * HELD * 4) as usize]],
        vec![],
    );
    d.buffers[0].binding = 2;
    d.images = vec![
        texels(0, d::GFX11_FORMAT_32_UINT, 9, uints),
        texels(1, d::GFX11_FORMAT_32_SINT, 8, ints),
    ];
    Shader::new(&format!("texel/{file}"), 3, 0).run(&d)
}

fn pattern(n: u32, seed: u32) -> Vec<u32> {
    (0..n)
        .map(|i| (i + seed).wrapping_mul(0x9e37_79b1).rotate_left(7))
        .collect()
}

fn atomics(i: u32, word: u32, int: u32) -> ([u32; HELD as usize], [u32; 2]) {
    let mut t = word;
    let mut held = [0; HELD as usize];
    let steps: [&dyn Fn(u32) -> u32; 8] = [
        &|t| t.wrapping_add(i + 1),
        &|t| t.min(0x8000_0000u32.wrapping_add(i * 0x0400_0000)),
        &|t| t.max(i * 0x0300_0000),
        &|t| t & !(0xff << (i & 24)),
        &|t| t | 1 << (i & 31),
        &|t| t ^ 0x5a5a_5a5a,
        &|_| i * 7,
        &|t| {
            if t == (i & 1) * i * 7 {
                0xc0de_0000 + i
            } else {
                t
            }
        },
    ];
    for (k, step) in steps.iter().enumerate() {
        held[k] = t;
        t = step(t);
    }
    held[8] = int;
    let low = (int as i32).min(i as i32 - 32);
    held[9] = low as u32;
    (held, [t, low.max(-5) as u32])
}

fn atomics_on_texels(file: &str) {
    let uints = pattern(LANES + 8, 3);
    let ints = pattern(LANES, 0x51);
    let out = run(file, &uints, &ints);
    let held = words(&out.buffers[0]);
    let (left_u, left_i) = (words(&out.images[0]), words(&out.images[1]));
    for i in 0..LANES as usize {
        let (want, left) = atomics(i as u32, uints[i], ints[i]);
        assert_eq!(
            held[i * 10..][..10],
            want,
            "{file}: invocation {i} was handed"
        );
        assert_eq!([left_u[i], left_i[i]], left, "{file}: invocation {i} left");
    }
    let sum: u32 = (0..LANES).sum();
    assert_eq!(
        left_u[64],
        uints[64].wrapping_add(sum),
        "{file}: the shared texel"
    );
    assert_eq!(
        left_u[65..],
        uints[65..],
        "{file}: texels no invocation named"
    );
}

#[test]
fn each_atomic_hands_back_what_its_texel_held_and_leaves_its_result() {
    atomics_on_texels("atomics");
    atomics_on_texels("atomics_o");
}
