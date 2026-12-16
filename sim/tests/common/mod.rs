use stel_compiler::{
    BindingDesc, BindingKind, ComputeShader, PipelineLayoutDesc, SetLayoutDesc, Spec, SpecEntry,
    WaveSize, compile_compute,
};
use stel_sim::{Buffer, Dispatch, run_compute};

pub(crate) fn compiled(path: &str, wave: WaveSize) -> ComputeShader {
    let lanes = Spec {
        entries: &[SpecEntry {
            id: 0,
            offset: 0,
            size: 4,
        }],
        data: &wave.lanes().to_le_bytes(),
        ..Spec::default()
    };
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
    compile_compute(&words, "main", &lanes, &layout, wave)
        .unwrap_or_else(|e| panic!("{path} at {wave:?}: {e}"))
}

pub(crate) fn run(path: &str, groups: [u32; 3], slots: usize, wave: WaveSize) -> Vec<u32> {
    let sh = compiled(path, wave);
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
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("{path} at {wave:?}: {e:?}"));
    let words = out.buffers[0].as_chunks::<4>().0.iter();
    words.map(|c| u32::from_le_bytes(*c)).collect()
}
