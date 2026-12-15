//! Atomics on the texels of storage images, run in the simulator as the
//! mock host runs them: what each returns and what it leaves is checked
//! against the Vulkan spec's `OpAtomic*` on an `OpImageTexelPointer`.

use stel_compiler::{BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc, compile_compute};
use stel_core::gc::v12_0_rsrc::{ImageView, border_swizzle};
use stel_core::gc::v12_0_surface::Tiling;
use stel_core::gc::{v12_0_regs as r, v12_0_rsrc_defs as d};
use stel_sim::{Buffer, Dispatch, Image, Output, run_compute};

const LANES: u32 = 64;
const HELD: u32 = 10;
const SWIZZLE: [u8; 4] = [0, 4, 4, 5];

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn words(bytes: &[u8]) -> Vec<u32> {
    let words = bytes.as_chunks::<4>().0.iter();
    words.map(|c| u32::from_le_bytes(*c)).collect()
}

fn image(binding: u32, format: u32, height: u32, texels: &[u32]) -> Image {
    let view = ImageView {
        va: 0,
        tiling: Tiling::Swizzle64K2d,
        format,
        swizzle: SWIZZLE,
        border_swizzle: border_swizzle(SWIZZLE),
        dim: r::SQ_RSRC_IMG_2D,
        width: 8,
        height,
        samples: 1,
        levels: 1,
        base_level: 0,
        last_level: 0,
        base_layer: 0,
        last_layer: 0,
        uav3d: false,
        no_edge_clamp: false,
        pitch: None,
    };
    Image {
        set: 0,
        binding,
        element: 0,
        view,
        sampler: None,
        texels: bytes(texels),
    }
}

fn run(file: &str, uints: &[u32], ints: &[u32]) -> Output {
    let binding = |binding| BindingDesc {
        binding,
        kind: BindingKind::SingleSlot,
        count: 1,
    };
    let layout = PipelineLayoutDesc {
        sets: vec![SetLayoutDesc {
            bindings: vec![binding(0), binding(1), binding(2)],
        }],
        push_bytes: 0,
    };
    let path = format!("{}/tests/texel/{file}.spv", env!("CARGO_MANIFEST_DIR"));
    let spv = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let sh = compile_compute(&words(&spv), "main", &Default::default(), &layout)
        .unwrap_or_else(|e| panic!("{file}: {e}"));
    let d = Dispatch {
        groups: [1, 1, 1],
        buffers: vec![Buffer {
            set: 0,
            binding: 2,
            element: 0,
            data: vec![0xee; (LANES * HELD * 4) as usize],
        }],
        images: vec![
            image(0, d::GFX11_FORMAT_32_UINT, 9, uints),
            image(1, d::GFX11_FORMAT_32_SINT, 8, ints),
        ],
        push: vec![],
        max_steps: 1 << 16,
    };
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("{file}: {e}"));
    assert!(out.undefined.is_empty(), "{file}: {:?}", out.undefined);
    out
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
