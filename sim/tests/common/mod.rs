use stel_compiler::{
    BindingDesc, BindingKind, ComputeShader, PipelineLayoutDesc, SetLayoutDesc, WaveSize,
    compile_compute,
};
use stel_sim::{Buffer, Dispatch, run_compute};

pub(crate) fn compiled(path: &str) -> ComputeShader {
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
    let path = format!("{}/tests/{path}.spv", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let words = bytes.as_chunks::<4>().0.iter();
    let words: Vec<u32> = words.map(|c| u32::from_le_bytes(*c)).collect();
    compile_compute(&words, "main", &Default::default(), &layout, WaveSize::W32)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
}

pub(crate) fn run(path: &str, groups: [u32; 3], slots: usize) -> Vec<u32> {
    let sh = compiled(path);
    let d = Dispatch {
        groups,
        buffers: vec![Buffer {
            set: 0,
            binding: 0,
            element: 0,
            data: vec![0xee; slots * 4],
        }],
        images: vec![],
        push: vec![],
        max_steps: 1 << 20,
    };
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("{path}: {e:?}"));
    let words = out.buffers[0].as_chunks::<4>().0.iter();
    words.map(|c| u32::from_le_bytes(*c)).collect()
}
