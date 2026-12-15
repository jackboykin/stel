use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use stel_compiler::{
    BindingDesc, BindingKind, ComputeShader, PipelineLayoutDesc, SetLayoutDesc, Spec, WaveSize,
    compile_compute,
};
use stel_sim::{Buffer, Dispatch, run_compute};

fn compile_glsl(glsl: &str, wave: WaveSize) -> ComputeShader {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("stel_sim_scratch_{}_{id}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("mkdir {dir:?}: {e}"));
    let (src, spv) = (dir.join("s.comp"), dir.join("s.spv"));
    std::fs::write(&src, glsl).unwrap_or_else(|e| panic!("write {src:?}: {e}"));
    let out = Command::new("glslangValidator")
        .args(["-V", "--target-env", "vulkan1.2", "-o"])
        .arg(&spv)
        .arg(&src)
        .output()
        .unwrap_or_else(|e| panic!("glslangValidator: {e}"));
    assert!(
        out.status.success(),
        "glslangValidator failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = std::fs::read(&spv).unwrap_or_else(|e| panic!("read {spv:?}: {e}"));
    if let Err(e) = std::fs::remove_dir_all(&dir) {
        panic!("cleanup {dir:?}: {e}");
    }
    let words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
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
    compile_compute(&words, "main", &Spec::default(), &layout, wave)
        .unwrap_or_else(|e| panic!("compile for {wave:?} failed: {e}"))
}

#[test]
fn large_non_uniform_local_array_runs_in_scratch() {
    large_array(WaveSize::W32);
}

#[test]
fn large_non_uniform_local_array_runs_in_scratch_in_half_a_wave_of_64() {
    large_array(WaveSize::W64);
}

fn large_array(wave: WaveSize) {
    let sh = compile_glsl(
        r#"
        #version 450
        layout(local_size_x = 32) in;
        layout(set = 0, binding = 0) buffer Out { uint dst[]; };
        void main() {
            uint i = gl_GlobalInvocationID.x;
            uint a[64];
            for (uint k = 0u; k < 64u; k++) {
                uint idx = (k + i * 7u) & 63u;
                a[idx] = i * 1000u + k * 17u + 3u;
            }
            uint acc = 0u;
            for (uint k = 0u; k < 64u; k++) {
                uint idx = (k * 3u + i) & 63u;
                acc ^= a[idx] + k;
            }
            dst[i] = acc;
        }
        "#,
        wave,
    );
    let lanes = 64 * 4 * wave.lanes();
    assert!(
        sh.scratch_bytes_per_wave >= lanes,
        "a wave's scratch holds the array for every lane"
    );
    let d = Dispatch {
        groups: [2, 1, 1],
        buffers: vec![Buffer {
            set: 0,
            binding: 0,
            element: 0,
            data: vec![0u8; 64 * 4],
        }],
        images: vec![],
        push: vec![],
        max_steps: 200_000,
    };
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("sim failed: {e:?}"));
    assert!(
        out.undefined.is_empty(),
        "undefined reads: {:?}",
        out.undefined
    );
    let got: Vec<u32> = out.buffers[0]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    for (i, &g) in got.iter().enumerate() {
        let i = i as u32;
        let mut a = [0u32; 64];
        for k in 0..64u32 {
            a[((k + i * 7) & 63) as usize] = i * 1000 + k * 17 + 3;
        }
        let mut acc = 0u32;
        for k in 0..64u32 {
            acc ^= a[((k * 3 + i) & 63) as usize].wrapping_add(k);
        }
        assert_eq!(g, acc, "lane {i} of {wave:?}");
    }
}

#[test]
fn vgpr_spilling_preserves_values_across_loops_and_divergence() {
    spilled_across_loops(WaveSize::W32);
}

#[test]
fn vgpr_spilling_preserves_values_across_loops_and_divergence_in_half_a_wave_of_64() {
    spilled_across_loops(WaveSize::W64);
}

fn spilled_across_loops(wave: WaveSize) {
    let mut decls = String::new();
    let mut even_updates = String::new();
    let mut then_updates = String::new();
    let mut else_updates = String::new();
    let mut reduce = String::new();
    const N: usize = 280;
    for k in 0..N {
        decls.push_str(&format!("uint v{k} = i * {m}u + {k}u;\n", m = (k % 13) + 1));
    }
    for k in 0..N {
        if k % 2 == 0 {
            even_updates.push_str(&format!("v{k} = v{k} + t + 1u;\n"));
        } else {
            then_updates.push_str(&format!("v{k} = v{k} ^ (t * 7u + {k}u);\n"));
            else_updates.push_str(&format!("v{k} = v{k} + (t * 3u + {k}u);\n"));
        }
    }
    reduce.push_str("uint acc = 0u;\n");
    for k in 0..N {
        reduce.push_str(&format!("acc = (acc * 3u) ^ v{k};\n"));
    }
    let glsl = format!(
        r#"
        #version 450
        layout(local_size_x = 32) in;
        layout(set = 0, binding = 0) buffer Out {{ uint dst[]; }};
        void main() {{
            uint i = gl_GlobalInvocationID.x;
            {decls}
            for (uint t = 0u; t < 3u; t++) {{
                {even_updates}
                if ((i & 1u) != 0u) {{
                    {then_updates}
                }} else {{
                    {else_updates}
                }}
                uint sw = v0;
                v0 = v1;
                v1 = sw;
            }}
            {reduce}
            dst[i] = acc;
        }}
        "#
    );
    let sh = compile_glsl(&glsl, wave);
    assert!(
        sh.scratch_bytes_per_wave > 0,
        "280 live VGPRs must spill to scratch"
    );
    let d = Dispatch {
        groups: [1, 1, 1],
        buffers: vec![Buffer {
            set: 0,
            binding: 0,
            element: 0,
            data: vec![0u8; 32 * 4],
        }],
        images: vec![],
        push: vec![],
        max_steps: 500_000,
    };
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("sim failed: {e:?}"));
    assert!(
        out.undefined.is_empty(),
        "undefined reads: {:?}",
        out.undefined
    );
    let got: Vec<u32> = out.buffers[0]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    for (i, &g) in got.iter().enumerate() {
        let i = i as u32;
        let mut v = [0u32; N];
        for (k, slot) in v.iter_mut().enumerate() {
            *slot = i.wrapping_mul((k as u32 % 13) + 1).wrapping_add(k as u32);
        }
        for t in 0..3u32 {
            for (k, slot) in v.iter_mut().enumerate() {
                if k % 2 == 0 {
                    *slot = slot.wrapping_add(t).wrapping_add(1);
                } else if (i & 1) != 0 {
                    *slot ^= t.wrapping_mul(7).wrapping_add(k as u32);
                } else {
                    *slot = slot.wrapping_add(t.wrapping_mul(3).wrapping_add(k as u32));
                }
            }
            v.swap(0, 1);
        }
        let mut acc = 0u32;
        for &val in &v {
            acc = acc.wrapping_mul(3) ^ val;
        }
        assert_eq!(g, acc, "lane {i} of {wave:?}");
    }
}

#[test]
fn vgpr_spilling_survives_a_rotation_inside_a_nested_divergent_loop() {
    spilled_through_a_rotation(WaveSize::W32);
}

#[test]
fn vgpr_spilling_survives_a_rotation_inside_a_nested_divergent_loop_in_half_a_wave_of_64() {
    spilled_through_a_rotation(WaveSize::W64);
}

fn spilled_through_a_rotation(wave: WaveSize) {
    const M: usize = 64;
    let mut decls = String::new();
    let mut rot = String::new();
    let mut inner = String::new();
    let mut reduce = String::new();
    for k in 0..M {
        decls += &format!(
            "uvec4 v{k} = uvec4(i * {}u + {k}u, i + {k}u, {k}u, i ^ {k}u);\n",
            k % 7 + 1
        );
        inner += &format!("v{k}.{} += u + t + {k}u;\n", ["x", "y", "z", "w"][k % 4]);
        reduce += &format!(
            "acc = (acc * 3u) ^ v{k}.x ^ (v{k}.y << 1) ^ (v{k}.z << 2) ^ (v{k}.w << 3);\n"
        );
    }
    rot += "uvec4 r0 = v0;\n";
    for k in 0..M - 1 {
        rot += &format!("v{k} = v{};\n", k + 1);
    }
    rot += &format!("v{} = r0;\n", M - 1);
    let glsl = format!(
        r#"
        #version 450
        layout(local_size_x = 32) in;
        layout(set = 0, binding = 0) buffer Out {{ uint dst[]; }};
        void main() {{
            uint i = gl_GlobalInvocationID.x;
            {decls}
            for (uint t = 0u; t < (i & 3u) + 1u; t++) {{
                for (uint u = 0u; u < ((i >> 2) & 3u); u++) {{
                    {inner}
                    if ((u ^ i) % 3u == 0u) {{ {rot} }}
                }}
                {rot}
            }}
            uint acc = 0u;
            {reduce}
            dst[i] = acc;
        }}
        "#
    );
    let sh = compile_glsl(&glsl, wave);
    assert!(sh.scratch_bytes_per_wave > 0, "256 live VGPRs must spill");
    let d = Dispatch {
        groups: [1, 1, 1],
        buffers: vec![Buffer {
            set: 0,
            binding: 0,
            element: 0,
            data: vec![0u8; 32 * 4],
        }],
        images: vec![],
        push: vec![],
        max_steps: 5_000_000,
    };
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("sim failed: {e:?}"));
    assert!(
        out.undefined.is_empty(),
        "undefined reads: {:?}",
        out.undefined
    );
    let got = out.buffers[0].as_chunks::<4>().0.iter();
    for (i, g) in got.map(|c| u32::from_le_bytes(*c)).enumerate() {
        let i = i as u32;
        let mut v: Vec<[u32; 4]> = (0..M as u32)
            .map(|k| [i.wrapping_mul(k % 7 + 1).wrapping_add(k), i + k, k, i ^ k])
            .collect();
        for t in 0..(i & 3) + 1 {
            for u in 0..((i >> 2) & 3) {
                for (k, x) in v.iter_mut().enumerate() {
                    x[k % 4] = x[k % 4].wrapping_add(u + t + k as u32);
                }
                if (u ^ i).is_multiple_of(3) {
                    v.rotate_left(1);
                }
            }
            v.rotate_left(1);
        }
        let acc = v.iter().fold(0u32, |a, x| {
            a.wrapping_mul(3) ^ x[0] ^ (x[1] << 1) ^ (x[2] << 2) ^ (x[3] << 3)
        });
        assert_eq!(g, acc, "lane {i} of {wave:?}");
    }
}
