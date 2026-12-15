//! Scalar block layout run end to end: vk/check's `scalar_layout.comp` reads
//! vectors that sit at any multiple of four bytes, in a block, an array and
//! a structure, and writes an array of them twelve bytes apart. stel compiles
//! it, the simulator runs it, and every lane is checked against the same sum
//! in Rust. Every value is a small whole number, so the floats are exact.
//! Rebuild with `glslangValidator -V --target-env vulkan1.0`.

use stel_compiler::{
    BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc, WaveSize, compile_compute,
};
use stel_sim::{Buffer, Dispatch, run_compute};

const LANES: usize = 64;

#[test]
fn vectors_sit_at_any_multiple_of_four_bytes() {
    let b = |binding| BindingDesc {
        binding,
        kind: BindingKind::SingleSlot,
        count: 1,
    };
    let layout = PipelineLayoutDesc {
        sets: vec![SetLayoutDesc {
            bindings: vec![b(0), b(1)],
        }],
        push_bytes: 0,
    };
    let path = format!(
        "{}/../vk/check/shaders/scalar_layout.spv",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    let sh = compile_compute(&words, "main", &Default::default(), &layout, WaveSize::W32)
        .unwrap_or_else(|e| panic!("{e}"));

    // The block's 18 floats: word k holds k + 1.
    let block: Vec<f32> = (1..=18u8).map(f32::from).collect();
    let f = block[0];
    let v = &block[1..4];
    let arr = [&block[4..7], &block[7..10]];
    let sa = block[10];
    let sb = &block[11..14];
    let w = &block[14..18];
    let d = Dispatch {
        groups: [1, 1, 1],
        buffers: vec![
            Buffer {
                set: 0,
                binding: 0,
                element: 0,
                data: block.iter().flat_map(|x| x.to_le_bytes()).collect(),
            },
            Buffer {
                set: 0,
                binding: 1,
                element: 0,
                data: vec![0xee; LANES * 12],
            },
        ],
        images: vec![],
        push: vec![],
        max_steps: 1 << 20,
    };
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("{e:?}"));
    let got: Vec<f32> = out.buffers[1]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    let last = [f, sa, w[0]];
    for i in 0..LANES {
        for c in 0..3 {
            let want = v[c] * i as f32 + arr[i & 1][c] + sb[c] + w[c + 1] + last[c];
            assert_eq!(got[i * 3 + c], want, "lane {i} component {c}");
        }
    }
}
