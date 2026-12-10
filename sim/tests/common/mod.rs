use stel_compiler::{BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc, compile_compute};
use stel_sim::{Buffer, Dispatch, run_compute};

/// The words `tests/{path}.spv` leaves in its one buffer, `slots` words at
/// binding 0, run over `groups` workgroups.
pub(crate) fn run(path: &str, groups: [u32; 3], slots: usize) -> Vec<u32> {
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
    let sh = compile_compute(&words, "main", &Default::default(), &layout)
        .unwrap_or_else(|e| panic!("{path}: {e}"));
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
