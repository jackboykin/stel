//! Rebuild `shared/vec3.spv` with `glslangValidator -V --target-env vulkan1.0`.

use stel_compiler::{BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc, compile_compute};
use stel_sim::{Buffer, Dispatch, run_compute};

const LANES: u32 = 64;

#[test]
fn a_three_word_vector_through_workgroup_memory() {
    let layout = PipelineLayoutDesc {
        sets: vec![SetLayoutDesc {
            bindings: vec![BindingDesc {
                binding: 0,
                kind: BindingKind::SingleSlot,
                count: 1,
            }],
        }],
        push_bytes: 0,
    };
    let path = format!("{}/tests/shared/vec3.spv", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    let sh = compile_compute(&words, "main", &Default::default(), &layout)
        .unwrap_or_else(|e| panic!("{e}"));
    let d = Dispatch {
        groups: [1, 1, 1],
        buffers: vec![Buffer {
            set: 0,
            binding: 0,
            element: 0,
            data: vec![0xee; LANES as usize * 4],
        }],
        images: vec![],
        push: vec![],
        max_steps: 1 << 20,
    };
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("{e:?}"));
    let got = out.buffers[0].as_chunks::<4>().0;
    for i in 0..LANES {
        let m = LANES - 1 - i;
        let want = m + (m * 2 + 1) * 100 + (m * 3 + 2) * 10000;
        assert_eq!(u32::from_le_bytes(got[i as usize]), want, "lane {i}");
    }
}
