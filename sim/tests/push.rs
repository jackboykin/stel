//! Rebuild `push/vec3.spv` with `glslangValidator -V --target-env vulkan1.0`.

use stel_compiler::{
    BindingDesc, BindingKind, PipelineLayoutDesc, PushLoc, SetLayoutDesc, WaveSize, compile_compute,
};
use stel_sim::{Buffer, Dispatch, run_compute};

const LANES: usize = 64;

#[test]
fn a_three_word_vector_read_from_push_constants_in_memory() {
    let layout = PipelineLayoutDesc {
        sets: vec![SetLayoutDesc {
            bindings: vec![BindingDesc {
                binding: 0,
                kind: BindingKind::SingleSlot,
                count: 1,
            }],
        }],
        push_bytes: 88,
    };
    let path = format!("{}/tests/push/vec3.spv", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    let sh = compile_compute(&words, "main", &Default::default(), &layout, WaveSize::W32)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(sh.user_data.push, PushLoc::Indirect { .. }));

    let push: Vec<u32> = (0..22u32).map(|k| 0x100 * (k + 1) + k).collect();
    let (a, b) = (&push[16..19], &push[19..22]);
    let d = Dispatch {
        groups: [1, 1, 1],
        buffers: vec![Buffer {
            set: 0,
            binding: 0,
            element: 0,
            data: vec![0xee; LANES * 12],
        }],
        images: vec![],
        push: push.clone(),
        max_steps: 1 << 20,
    };
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("{e:?}"));
    let got = out.buffers[0].as_chunks::<4>().0;
    for i in 0..LANES {
        for c in 0..3 {
            let want = a[c] * i as u32 + b[c];
            assert_eq!(
                u32::from_le_bytes(got[i * 3 + c]),
                want,
                "lane {i} component {c}"
            );
        }
    }
}
