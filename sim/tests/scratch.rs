use stel_compiler::BindingKind::SingleSlot;
use stel_compiler::WaveSize;

use crate::{Shader, dispatch, words};

fn spilled(name: &str, glsl: &str, groups: u32, bytes: u32) -> Vec<u32> {
    let sh = Shader::glsl(name, glsl, &[SingleSlot]);
    for (made, lanes) in sh.each().iter().zip([32, 64]) {
        let held = made.scratch_bytes_per_wave;
        assert!(held >= bytes * lanes, "{name}: {held} bytes of scratch");
    }
    let buffer = vec![0; groups as usize * 32 * 4];
    words(
        &sh.run(&dispatch([groups, 1, 1], vec![buffer], vec![]))
            .buffers[0],
    )
}

#[test]
fn large_non_uniform_local_array_runs_in_scratch() {
    let got = spilled(
        "large_array",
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
        2,
        64 * 4,
    );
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
        assert_eq!(g, acc, "lane {i}");
    }
}

#[test]
fn vgpr_spilling_preserves_values_across_loops_and_divergence() {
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
    let got = spilled("across_loops", &glsl, 1, 1);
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
        assert_eq!(g, acc, "lane {i}");
    }
}

#[test]
fn vgpr_spilling_survives_a_rotation_inside_a_nested_divergent_loop() {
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
    let got = spilled("through_a_rotation", &glsl, 1, 1);
    for (i, &g) in got.iter().enumerate() {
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
        assert_eq!(g, acc, "lane {i}");
    }
}

#[test]
fn few_registers_send_a_shader_to_scratch() {
    let sh = Shader::new("flow/wide", 2, 8);
    let held = [0, 2].map(|budget| sh.compiled(WaveSize::W32, budget).scratch_bytes_per_wave);
    assert_eq!(held[0], 0);
    assert_ne!(held[1], 0);
}
