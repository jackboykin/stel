#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

pub mod case;
#[cfg(test)]
mod corpus;
mod dom;
pub mod gfx12;
pub mod ir;
pub mod lower;
mod mem2reg;
pub mod opt;
mod reach;
pub mod record;
pub mod regalloc;
pub mod regcheck;
mod sched;
pub mod spec;
mod spill;
#[cfg(debug_assertions)]
mod spillcheck;
pub mod spirv;
#[rustfmt::skip]
pub mod spirv_defs;
pub(crate) mod spirv_operands;
#[rustfmt::skip]
mod spirv_shapes_defs;
mod select;
pub mod structure;
mod unroll;

pub use record::{
    BindingDesc, BindingKind, CompileError, ComputeShader, ComputeUserData, DESCRIPTOR_SLOT_BYTES,
    ExportFormat, InterpMode, MAX_COLOR_TARGETS, MAX_COMPUTE_USER_SGPRS, MAX_GRAPHICS_USER_SGPRS,
    MAX_PUSH_CONSTANT_BYTES, MAX_SET_BYTES, MAX_SETS, PipelineLayoutDesc, PixelShader, PixelTail,
    PixelTailKey, PixelUserData, Prim, PsInput, PsSource, PushLoc, SPLIT_ENTRY_DWORDS,
    SetLayoutDesc, Subgroup, VERTEX_ENTRY_DWORDS, VertexShader, VertexUserData, XFB_BUFFERS,
    XFB_TABLE_DWORDS,
};
pub use spec::{Regs, Spec, SpecEntry};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaveSize {
    W32,
    W64,
}

impl WaveSize {
    pub const BOTH: [WaveSize; 2] = [WaveSize::W32, WaveSize::W64];

    #[inline]
    pub const fn lanes(self) -> u32 {
        match self {
            WaveSize::W32 => 32,
            WaveSize::W64 => 64,
        }
    }

    #[inline]
    pub const fn mask_dwords(self) -> u8 {
        match self {
            WaveSize::W32 => 1,
            WaveSize::W64 => 2,
        }
    }

    #[inline]
    pub const fn matrix_elems(self) -> usize {
        256 / self.lanes() as usize
    }
}

/// The workgroups a dispatch counts along each axis at most: a workgroup's id
/// arrives whole in ttmp9 for x, and in a half of ttmp7 each for y and z.
pub const MAX_WORKGROUPS: [u32; 3] = [u32::MAX, 1 << 16, 1 << 16];

/// A lowered program and a register for each of its values. Arrays every
/// lane agrees on move to rows when registers run out. What still does not
/// fit is made again where it is read if it can be, else spills to scratch.
pub fn placed<L>(
    lower: impl Fn(u8) -> Result<L, CompileError>,
    func: impl Fn(&mut L) -> &mut ir::Function,
    regs: Regs,
) -> Result<(L, regalloc::RegAlloc), CompileError> {
    let mut l = lower(0)?;
    func(&mut l).regs = regs;
    opt::optimize(func(&mut l));
    if let Ok(ra) = regalloc::allocate(func(&mut l)) {
        return Ok((l, ra));
    }
    // Rows leave the program's own vectors 32 registers at least.
    let rows = regs.vgprs.saturating_sub(32).min(u8::MAX.into()) as u8;
    let mut l_rows = lower(rows)?;
    func(&mut l_rows).regs = regs;
    opt::optimize(func(&mut l_rows));
    #[cfg(debug_assertions)]
    let before = func(&mut l_rows).clone();
    let ra = regalloc::allocate_or_spill(func(&mut l_rows))?;
    #[cfg(debug_assertions)]
    spillcheck::check(&before, func(&mut l_rows))?;
    Ok((l_rows, ra))
}

fn compile_stage<L, S>(
    regs: Regs,
    lower: impl Fn(u8) -> Result<L, CompileError>,
    func: impl Fn(&mut L) -> &mut ir::Function,
    emit: impl FnOnce(&L, &regalloc::RegAlloc) -> Result<S, CompileError>,
    exec_words: impl FnOnce(&S) -> &[u32],
) -> Result<S, CompileError> {
    let (lowered, ra) = placed(lower, &func, regs)?;
    #[cfg(debug_assertions)]
    {
        let mut lowered = lowered;
        let func = func(&mut lowered);
        let wave = func.wave;
        regcheck::check(func, &ra)?;
        let sh = emit(&lowered, &ra)?;
        let words = exec_words(&sh);
        gfx12::waitcheck::check(words, wave)?;
        gfx12::hazardcheck::check(words, wave)?;
        Ok(sh)
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = exec_words;
        emit(&lowered, &ra)
    }
}

pub fn compile_compute(
    spirv_words: &[u32],
    entry: &str,
    spec: &Spec,
    layout: &PipelineLayoutDesc,
    wave: WaveSize,
) -> Result<ComputeShader, CompileError> {
    let m = spirv::SpvModule::parse(spirv_words, spec, wave)?;
    compile_stage(
        spec.regs,
        |rows| lower::lower_compute(&m, entry, layout, rows),
        |l| &mut l.func,
        gfx12::emit::emit_compute,
        |sh| &sh.code[..sh.exec_size / 4],
    )
}

pub fn compile_vertex(
    spirv_words: &[u32],
    entry: &str,
    spec: &Spec,
    layout: &PipelineLayoutDesc,
) -> Result<VertexShader, CompileError> {
    let m = spirv::SpvModule::parse(spirv_words, spec, WaveSize::W32)?;
    compile_stage(
        spec.regs,
        |rows| lower::lower_vertex(&m, entry, layout, rows, spec),
        |l| &mut l.func,
        gfx12::emit::emit_vertex,
        |sh| &sh.code[..sh.exec_size / 4],
    )
}

#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub spirv: &'a [u32],
    pub entry: &'a str,
    pub spec: Spec<'a>,
}

/// What `vertex.spec` says of registers and `primitive_id` is said of both.
pub fn compile_geometry(
    vertex: &Source,
    geometry: &Source,
    layout: &PipelineLayoutDesc,
) -> Result<VertexShader, CompileError> {
    let parse = |s: &Source| spirv::SpvModule::parse(s.spirv, &s.spec, WaveSize::W32);
    let (vs, gs) = (parse(vertex)?, parse(geometry)?);
    let stages = [(&vs, vertex.entry), (&gs, geometry.entry)];
    compile_stage(
        vertex.spec.regs,
        |rows| lower::lower_geometry(stages, layout, rows, &vertex.spec),
        |l| &mut l.func,
        gfx12::emit::emit_vertex,
        |sh| &sh.code[..sh.exec_size / 4],
    )
}

pub fn compile_pixel(
    spirv_words: &[u32],
    entry: &str,
    spec: &Spec,
    layout: &PipelineLayoutDesc,
) -> Result<PixelShader, CompileError> {
    let m = spirv::SpvModule::parse(spirv_words, spec, WaveSize::W32)?;
    compile_stage(
        spec.regs,
        |rows| lower::lower_pixel(&m, entry, layout, rows),
        |l| &mut l.func,
        gfx12::emit::emit_pixel,
        |sh| &sh.code[..sh.exec_size / 4],
    )
}

pub fn compile_pixel_tail(key: &PixelTailKey) -> Result<PixelTail, CompileError> {
    let tail = gfx12::tail::emit_pixel_tail(key)?;
    #[cfg(debug_assertions)]
    {
        gfx12::waitcheck::check(&tail.code[..tail.exec_size / 4], WaveSize::W32)?;
        gfx12::hazardcheck::check(&tail.code[..tail.exec_size / 4], WaveSize::W32)?;
    }
    Ok(tail)
}

#[cfg(test)]
mod tests {
    use alloc::string::{String, ToString};
    use alloc::vec::Vec;
    use alloc::{format, vec};
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Run a tool the dev shell provides and return what it printed. A tool
    /// that is missing or fails is a failed test, never a skipped one.
    pub(crate) fn run(cmd: &mut Command) -> Vec<u8> {
        let name = cmd.get_program().to_string_lossy().into_owned();
        let out = cmd
            .output()
            .unwrap_or_else(|e| panic!("{name}: {e}; run the tests inside `nix develop`"));
        assert!(
            out.status.success(),
            "{name} failed:\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    }

    pub(crate) fn scratch(ext: &str) -> std::path::PathBuf {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("stel_{}_{n}.{ext}", std::process::id()))
    }

    pub(crate) fn words(bytes: &[u8]) -> Vec<u32> {
        assert_eq!(bytes.len() % 4, 0);
        let chunks = bytes.as_chunks::<4>().0;
        chunks.iter().map(|c| u32::from_le_bytes(*c)).collect()
    }

    pub(crate) fn compile_glsl_stage(ext: &str, src: &str) -> Vec<u32> {
        let (glsl, spv) = (scratch(ext), scratch("spv"));
        std::fs::write(&glsl, src).unwrap();
        run(Command::new("glslangValidator")
            .args(["-V", "--target-env", "vulkan1.2", "-o"])
            .arg(&spv)
            .arg(&glsl));
        let bytes = std::fs::read(&spv).unwrap();
        std::fs::remove_file(&glsl).unwrap();
        std::fs::remove_file(&spv).unwrap();
        words(&bytes)
    }

    pub(crate) fn assemble_spirv(module: &str) -> Vec<u32> {
        let (text, spv) = (scratch("spvasm"), scratch("spv"));
        std::fs::write(&text, module).unwrap();
        run(Command::new("spirv-as")
            .args(["--target-env", "spv1.5", "-o"])
            .arg(&spv)
            .arg(&text));
        let words = words(&std::fs::read(&spv).unwrap());
        std::fs::remove_file(&text).unwrap();
        std::fs::remove_file(&spv).unwrap();
        words
    }

    pub(crate) fn compiled_body(globals: &str, body: &str) -> Result<(), String> {
        let module = format!(
            "OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint GLCompute %main \"main\"
OpExecutionMode %main LocalSize 1 1 1
{globals}
%void = OpTypeVoid
%fn = OpTypeFunction %void
%main = OpFunction %void None %fn
%entry = OpLabel
{body}
OpReturn
OpFunctionEnd
"
        );
        let words = assemble_spirv(&module);
        let bound = case::Pipeline::parse("set\nbinding 0 SingleSlot 1")
            .unwrap()
            .layout;
        let [narrow, wide] = WaveSize::BOTH.map(|wave| {
            compile_compute(&words, "main", &Spec::default(), &bound, wave)
                .map(drop)
                .map_err(|e| e.msg)
        });
        assert_eq!(narrow, wide);
        narrow
    }

    pub(crate) fn refusal(globals: &str, body: &str) -> String {
        compiled_body(globals, body).unwrap_err()
    }

    fn compile_glsl(src: &str) -> Vec<u32> {
        compile_glsl_stage("comp", src)
    }

    pub(crate) fn assemble(text: &str) -> Vec<u32> {
        assemble_at(WaveSize::W32, text)
    }

    fn wavefront(wave: WaveSize) -> String {
        format!("+wavefrontsize{}", wave.lanes())
    }

    pub(crate) fn assemble_at(wave: WaveSize, text: &str) -> Vec<u32> {
        let asm = scratch("s");
        let obj = scratch("o");
        let bin = scratch("bin");
        std::fs::write(&asm, format!(".text\n{text}\n")).unwrap();
        run(Command::new("clang")
            .args(["-cc1as", "-triple", "amdgcn-amd-amdhsa", "-target-cpu"])
            .args(["gfx1201", "-target-feature", &wavefront(wave)])
            .args(["-filetype", "obj", "-o"])
            .arg(&obj)
            .arg(&asm));
        run(Command::new("llvm-objcopy")
            .args(["-O", "binary", "--only-section=.text"])
            .arg(&obj)
            .arg(&bin));
        let bytes = std::fs::read(&bin).unwrap();
        for f in [&asm, &obj, &bin] {
            std::fs::remove_file(f).unwrap();
        }
        words(&bytes)
    }

    pub(crate) fn disassemble_gfx12(dwords: &[u32]) -> String {
        disassemble_at(WaveSize::W32, dwords)
    }

    pub(crate) fn disassemble_at(wave: WaveSize, dwords: &[u32]) -> String {
        let (asm, obj) = (scratch("s"), scratch("o"));
        let longs: String = dwords
            .iter()
            .map(|w| format!(".long 0x{w:08x}\n"))
            .collect();
        std::fs::write(&asm, format!(".text\n{longs}")).unwrap();
        run(Command::new("clang")
            .args(["-target", "amdgcn-amd-amdhsa", "-mcpu=gfx1201", "-c"])
            .arg(&asm)
            .arg("-o")
            .arg(&obj));
        let text = run(Command::new("llvm-objdump")
            .args(["--mcpu=gfx1201", "-d"])
            .arg(format!("--mattr={}", wavefront(wave)))
            .arg(&obj));
        std::fs::remove_file(&asm).unwrap();
        std::fs::remove_file(&obj).unwrap();
        let text = String::from_utf8(text).unwrap();
        let body = text
            .split_once("Disassembly of section .text:")
            .map_or(text.as_str(), |(_, b)| b);
        assert!(
            !body.contains("invalid") && !body.contains(".long") && !body.contains("unknown"),
            "llvm could not decode an emitted instruction:\n{text}"
        );
        text
    }

    pub(crate) fn replace_first_op(
        code: &[u32],
        target: gfx12::decode::Op,
        replacement: u32,
    ) -> Vec<u32> {
        let found = gfx12::decode::insts(code)
            .map(Result::unwrap)
            .find(|(_, i)| i.op == target);
        let (pc, inst) =
            found.unwrap_or_else(|| panic!("did not find {} in shader", target.name()));
        assert_eq!(inst.words, 1);
        let mut out = code.to_vec();
        out[pc] = replacement;
        out
    }

    pub(crate) fn ssbo_layout(n_bindings: u32, push_bytes: u32) -> PipelineLayoutDesc {
        PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: (0..n_bindings)
                    .map(|b| BindingDesc {
                        binding: b,
                        kind: BindingKind::SingleSlot,
                        count: 1,
                    })
                    .collect(),
            }],
            push_bytes,
        }
    }

    #[test]
    fn compile_wide_load_store_merging() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 64) in;
            layout(set = 0, binding = 0) readonly buffer In { uint src[]; };
            layout(set = 0, binding = 1) writeonly buffer Out { uint dst[]; };
            void main() {
                uint base = gl_GlobalInvocationID.x * 4u;
                uint x0 = src[base + 0u];
                uint x1 = src[base + 1u];
                uint x2 = src[base + 2u];
                uint x3 = src[base + 3u];
                dst[base + 0u] = x0 + 1u;
                dst[base + 1u] = x1 + 2u;
                dst[base + 2u] = x2 + 3u;
                dst[base + 3u] = x3 + 4u;
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(2, 0),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        assert!(
            dis.contains("buffer_load_b128"),
            "expected b128 load merge:\n{dis}"
        );
        assert!(
            dis.contains("buffer_store_b128"),
            "expected b128 store merge:\n{dis}"
        );
    }

    #[test]
    fn a_woven_loop_loads_and_stores_whole_vectors() {
        let woven = |body: &str| {
            let glsl = format!(
                r#"
                #version 450
                layout(local_size_x = 64) in;
                layout(set = 0, binding = 0) readonly buffer In {{ uint src[]; }};
                layout(set = 0, binding = 1) writeonly buffer Out {{ uint dst[]; }};
                void main() {{
                    uint i = gl_GlobalInvocationID.x;
                    uint s = src[i];
                    for (uint k = 0u; k < 64u; k++) {body}
                    dst[i] = s;
                }}
                "#
            );
            let spv = compile_glsl(&glsl);
            let sh = compile_compute(
                &spv,
                "main",
                &Spec::default(),
                &ssbo_layout(2, 0),
                WaveSize::W32,
            )
            .unwrap();
            disassemble_gfx12(&sh.code[..sh.exec_size / 4])
        };
        let dis = woven("s += src[64u + i * 64u + k];");
        assert_eq!(dis.matches("buffer_load_b128").count(), 2, "{dis}");
        assert_eq!(dis.matches("buffer_load_b32").count(), 1, "{dis}");
        let dis = woven("dst[k + (i << 6u) + 64u] = s + k;");
        assert_eq!(dis.matches("buffer_store_b128").count(), 2, "{dis}");
        assert_eq!(dis.matches("buffer_store_b32").count(), 1, "{dis}");
    }

    #[test]
    fn an_unrolled_loop_loads_and_stores_one_vector_whatever_its_order() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 64) in;
            layout(set = 0, binding = 0) readonly buffer In { uint src[]; };
            layout(set = 0, binding = 1) writeonly buffer Out { uint dst[]; };
            void main() {
                uint i = gl_GlobalInvocationID.x;
                uint t[4];
                for (uint k = 0u; k < 4u; k++) t[k] = src[(3u - k) + i * 4u];
                for (uint k = 0u; k < 4u; k++) dst[(i << 2u) + (3u - k)] = t[k] + k;
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(2, 0),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        assert_eq!(dis.matches("buffer_load_b").count(), 1, "{dis}");
        assert_eq!(dis.matches("buffer_store_b").count(), 1, "{dis}");
        assert!(dis.contains("buffer_load_b128"), "{dis}");
        assert!(dis.contains("buffer_store_b128"), "{dis}");
    }

    #[test]
    fn compile_lds_and_split_barrier() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 64) in;
            layout(set = 0, binding = 0) buffer Data { uint d[]; };
            shared uint scratch[64];
            void main() {
                uint lid = gl_LocalInvocationID.x;
                scratch[lid] = d[gl_GlobalInvocationID.x];
                barrier();
                d[gl_GlobalInvocationID.x] = scratch[63u - lid];
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(1, 0),
            WaveSize::W32,
        )
        .unwrap();
        assert_eq!(sh.lds_bytes, 256);
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        assert!(dis.contains("ds_store_b32"));
        assert!(dis.contains("s_barrier_signal -1"));
        assert!(dis.contains("s_barrier_wait 0xffff"));
        assert!(dis.contains("ds_load_b32"));
    }

    #[test]
    fn a_memory_barrier_waits_for_the_stores_before_it() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 64) in;
            layout(set = 0, binding = 0) buffer Data { uint d[]; };
            void main() {
                uint i = gl_GlobalInvocationID.x;
                d[i] = i;
                memoryBarrierBuffer();
                d[i + 64u] = d[63u - i] + i;
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(1, 0),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        let store = dis.find("buffer_store_b32").unwrap();
        let load = store + dis[store..].find("buffer_load_b32").unwrap();
        assert!(
            dis[store..load].contains("s_wait_storecnt 0x0"),
            "the load is issued with the store before the barrier pending:\n{dis}"
        );
    }

    #[test]
    fn large_push_constants_fall_back_to_indirect_under_16_sgpr_limit() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 1) in;
            layout(set = 0, binding = 0) buffer Out { uint d[]; };
            layout(push_constant) uniform PC { uint k[32]; } pc;
            void main() {
                d[0] = pc.k[0] + pc.k[31];
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(1, 128),
            WaveSize::W32,
        )
        .unwrap();
        assert_eq!(sh.user_data.push, PushLoc::Indirect { sgpr: 2 });
        assert!(sh.user_data.count <= MAX_COMPUTE_USER_SGPRS);
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        assert!(dis.contains("s_load_b32"));
    }

    fn picks_an_image_by(index: &str) -> Result<String, CompileError> {
        let spv = compile_glsl(&format!(
            r#"
            #version 450
            #extension GL_EXT_nonuniform_qualifier : require
            layout(local_size_x = 64) in;
            layout(set = 0, binding = 0, rgba8) uniform writeonly image2D planes[4];
            layout(push_constant) uniform PC {{ uint n; }} pc;
            void main() {{
                imageStore(planes[{index}], ivec2(gl_GlobalInvocationID.xy), vec4(1.0));
            }}
            "#
        ));
        let mut layout = ssbo_layout(1, 4);
        layout.sets[0].bindings[0].count = 4;
        let sh = compile_compute(&spv, "main", &Spec::default(), &layout, WaveSize::W32)?;
        Ok(disassemble_gfx12(&sh.code[..sh.exec_size / 4]))
    }

    #[test]
    fn a_descriptor_is_picked_by_an_index_every_lane_shares() {
        let known = picks_an_image_by("nonuniformEXT(pc.n)").unwrap();
        assert!(known.contains("s_load_b256"), "{known}");
        assert!(!known.contains("v_readfirstlane"), "{known}");
        let promised =
            picks_an_image_by("gl_LocalInvocationID.y + gl_LocalInvocationID.x").unwrap();
        assert!(promised.contains("v_readfirstlane"), "{promised}");
        let varies = picks_an_image_by("nonuniformEXT(gl_LocalInvocationID.x & 3u)").unwrap_err();
        assert!(
            varies.to_string().contains("differs between lanes"),
            "{varies}"
        );
    }

    #[test]
    fn push_constants_indexed_as_the_shader_runs_are_read_from_memory() {
        let pushed = |index: &str| {
            let spv = compile_glsl(&format!(
                r#"
                #version 450
                layout(local_size_x = 64) in;
                layout(set = 0, binding = 0) buffer Out {{ uint d[]; }};
                layout(push_constant) uniform PC {{ uint k[4]; }} pc;
                void main() {{ d[gl_GlobalInvocationID.x] = pc.k[{index}]; }}
                "#
            ));
            let layout = ssbo_layout(1, 16);
            compile_compute(&spv, "main", &Spec::default(), &layout, WaveSize::W32).unwrap()
        };
        let named = pushed("2").user_data.push;
        assert!(matches!(named, PushLoc::Inline { .. }), "{named:?}");
        for (index, load) in [
            ("gl_WorkGroupID.y", "s_load_b32"),
            ("gl_LocalInvocationID.x & 3u", "global_load_b32"),
        ] {
            let sh = pushed(index);
            assert!(matches!(sh.user_data.push, PushLoc::Indirect { .. }));
            let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
            assert!(dis.contains(load), "{index}:\n{dis}");
        }
    }

    #[test]
    fn a_three_word_vector_moves_through_a_device_address_in_one_access() {
        let spv = compile_glsl(
            r#"
            #version 450
            #extension GL_EXT_buffer_reference : require
            layout(local_size_x = 1) in;
            layout(buffer_reference, std430) buffer V { uvec3 v; };
            layout(push_constant) uniform PC { V from; V to; } pc;
            void main() {
                pc.to.v = pc.from.v;
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(0, 16),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        assert!(dis.contains("global_load_b96"), "{dis}");
        assert!(dis.contains("global_store_b96"), "{dis}");
    }

    #[test]
    fn compile_and_disassemble_all_vk_check_shaders() {
        struct VkCheckShader {
            name: &'static str,
            spv: &'static [u8],
            bindings: u32,
            push_bytes: u32,
        }
        let cases: &[VkCheckShader] = &[
            VkCheckShader {
                name: "const_store",
                spv: include_bytes!("../tests/shaders/const_store.spv"),
                bindings: 2,
                push_bytes: 0,
            },
            VkCheckShader {
                name: "lds_reverse",
                spv: include_bytes!("../tests/shaders/lds_reverse.spv"),
                bindings: 2,
                push_bytes: 0,
            },
            VkCheckShader {
                name: "grid_store",
                spv: include_bytes!("../tests/shaders/grid_store.spv"),
                bindings: 2,
                push_bytes: 0,
            },
            VkCheckShader {
                name: "arith_loop",
                spv: include_bytes!("../tests/shaders/arith_loop.spv"),
                bindings: 2,
                push_bytes: 16,
            },
            VkCheckShader {
                name: "wide_copy",
                spv: include_bytes!("../tests/shaders/wide_copy.spv"),
                bindings: 2,
                push_bytes: 0,
            },
            VkCheckShader {
                name: "stress_fma",
                spv: include_bytes!("../tests/shaders/stress_fma.spv"),
                bindings: 1,
                push_bytes: 16,
            },
            VkCheckShader {
                name: "indirect_push",
                spv: include_bytes!("../tests/shaders/indirect_push.spv"),
                bindings: 1,
                push_bytes: 128,
            },
        ];
        for case in cases {
            let sh = compile_compute(
                &words(case.spv),
                "main",
                &Spec::default(),
                &ssbo_layout(case.bindings, case.push_bytes),
                WaveSize::W32,
            )
            .unwrap_or_else(|e| panic!("{} failed to compile: {e}", case.name));
            assert!(sh.user_data.count <= MAX_COMPUTE_USER_SGPRS);
            let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
            assert!(dis.contains("s_endpgm"), "{} missing s_endpgm", case.name);
        }
    }

    fn subgroup_listing(wave: WaveSize) -> String {
        let shaders: [&str; 6] = [
            include_str!("../../sim/tests/subgroup/arith.comp"),
            include_str!("../../sim/tests/subgroup/ballot.comp"),
            include_str!("../../sim/tests/subgroup/rows.comp"),
            include_str!("../../sim/tests/subgroup/shuffle.comp"),
            include_str!("../../sim/tests/subgroup/tail.comp"),
            include_str!("../../sim/tests/subgroup/wide.comp"),
        ];
        let (spec, layout) = (Spec::default(), ssbo_layout(1, 0));
        let mut text = String::new();
        for spv in shaders {
            let spv = compile_glsl_stage("comp", spv);
            let sh = compile_compute(&spv, "main", &spec, &layout, wave)
                .unwrap_or_else(|e| panic!("{wave:?}: {e}"));
            text += &disassemble_at(wave, &sh.code[..sh.exec_size / 4]);
        }
        text
    }

    fn mnemonics(listing: &str) -> alloc::collections::BTreeSet<&str> {
        let insts = listing.lines().filter_map(|l| l.split_once('\t'));
        insts
            .filter_map(|(_, i)| i.split_whitespace().next())
            .collect()
    }

    #[test]
    fn a_matrix_product_is_spelt_as_its_wave_holds_a_matrix() {
        struct Product {
            source: &'static str,
            name: &'static str,
            packed: u8,
        }
        let products = [
            Product {
                source: include_str!("../../sim/tests/coop/rows.comp"),
                name: "v_wmma_f32_16x16x16_f16",
                packed: 2,
            },
            Product {
                source: include_str!("../../sim/tests/coop/bytes.comp"),
                name: "v_wmma_i32_16x16x16_iu8",
                packed: 4,
            },
        ];
        let span = |operand: &str| {
            let named = operand.trim_start().split([' ', '/']).next().unwrap();
            let ends = named.trim_matches(['v', '[', ']']).split(':');
            let ends: Vec<u8> = ends.map(|r| r.parse().unwrap()).collect();
            ends[ends.len() - 1] - ends[0] + 1
        };
        let (spec, layout) = (Spec::default(), ssbo_layout(1, 0));
        for (of, wave) in products.iter().flat_map(|p| WaveSize::BOTH.map(|w| (p, w))) {
            let name = of.name;
            let sh = compile_compute(
                &compile_glsl_stage("comp", of.source),
                "main",
                &spec,
                &layout,
                wave,
            )
            .unwrap_or_else(|e| panic!("{name} at {wave:?}: {e}"));
            let dis = disassemble_at(wave, &sh.code[..sh.exec_size / 4]);
            let (_, operands) = (dis.lines().find_map(|l| l.split_once(name)))
                .unwrap_or_else(|| panic!("no {name} at {wave:?}:\n{dis}"));
            let spans: Vec<u8> = operands.split(", ").take(4).map(span).collect();
            let whole = wave.matrix_elems() as u8;
            let part = whole / of.packed;
            assert_eq!(spans, [whole, part, part, whole], "{name} at {wave:?}");
        }
    }

    #[test]
    fn a_wave_of_64_works_its_lane_masks_as_pairs() {
        let pairs = [
            "s_and_saveexec_b64",
            "s_and_not1_b64",
            "s_and_b64",
            "s_or_b64",
            "s_not_b64",
            "s_mov_b64",
            "s_cselect_b64",
            "s_lshl_b64",
            "s_ctz_i32_b64",
            "s_cmp_eq_u64",
            "s_cmp_lg_u64",
            "v_mbcnt_hi_u32_b32",
        ];
        let (narrow, wide) = (
            subgroup_listing(WaveSize::W32),
            subgroup_listing(WaveSize::W64),
        );
        let (ops32, ops64) = (mnemonics(&narrow), mnemonics(&wide));
        for op in pairs {
            assert!(ops64.contains(op), "no {op} at 64 lanes");
            assert!(!ops32.contains(op), "{op} at 32 lanes");
        }
        for op in ["s_and_saveexec_b32", "s_and_not1_b32", "v_mbcnt_lo_u32_b32"] {
            assert!(ops32.contains(op), "no {op} at 32 lanes");
        }
        for op in ["s_and_saveexec_b32", "s_and_not1_b32"] {
            assert!(!ops64.contains(op), "{op} at 64 lanes");
        }
        assert!(ops64.contains("v_mbcnt_lo_u32_b32"));
        for half in ["exec_lo", "exec_hi", "vcc_lo", "vcc_hi"] {
            assert!(!wide.contains(half), "{half} worked alone at 64 lanes");
        }
        assert!(narrow.contains("exec_lo") && narrow.contains("vcc_lo"));
    }

    #[test]
    fn an_lds_atomic_names_a_second_register_only_to_compare() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 64) in;
            layout(set = 0, binding = 0) buffer Out { uint o[]; };
            shared uint hits[4];
            void main() {
                uint i = gl_LocalInvocationID.x;
                uint was = atomicAdd(hits[i & 3u], i ^ 5u);
                uint then = atomicCompSwap(hits[(i + 1u) & 3u], was, i * 7u);
                o[gl_GlobalInvocationID.x] = was + then + gl_LocalInvocationID.x;
            }
            "#,
        );
        for wave in WaveSize::BOTH {
            let sh = compile_compute(&spv, "main", &Spec::default(), &ssbo_layout(1, 0), wave)
                .unwrap_or_else(|e| panic!("{wave:?}: {e}"));
            let dis = disassemble_at(wave, &sh.code[..sh.exec_size / 4]);
            assert!(dis.contains("ds_add_rtn_u32") && dis.contains("ds_cmpstore_rtn_b32"));
        }
    }

    #[test]
    fn register_exhaustion_returns_compile_error_without_panicking() {
        let mut func = ir::Function::new(0, 0, 1);
        let b0 = func.new_block();
        let lid = func.emit(b0, ir::ValInfo::V1, ir::Op::LocalIdPacked);
        // Create 260 simultaneously live VGPR values (exceeds GFX12's 254 allocatable VGPRs).
        let mut vals = Vec::with_capacity(260);
        for i in 0..260u32 {
            let c = func.emit(b0, ir::ValInfo::S1, ir::Op::Const(i));
            vals.push(func.emit(b0, ir::ValInfo::V1, ir::Op::Bin(ir::BinOp::Add, lid, c)));
        }
        let mut acc = vals[0];
        for &v in &vals[1..] {
            acc = func.emit(b0, ir::ValInfo::V1, ir::Op::Bin(ir::BinOp::Add, acc, v));
        }
        let _ = acc;
        func.blocks[b0.0].term = ir::Term::EndPgm;
        let err = regalloc::allocate(&func)
            .err()
            .expect("260 live VGPRs must return CompileError, not panic");
        assert!(
            err.msg.contains("VGPR"),
            "expected VGPR exhaustion message, got: {}",
            err.msg
        );
    }

    #[test]
    fn malformed_spirv_returns_compile_error_without_panicking() {
        let layout = ssbo_layout(1, 0);
        assert!(compile_compute(&[], "main", &Spec::default(), &layout, WaveSize::W32).is_err());
        assert!(
            compile_compute(
                &[0, 0, 0, 1, 0],
                "main",
                &Spec::default(),
                &layout,
                WaveSize::W32
            )
            .is_err()
        );
        assert!(
            compile_compute(
                &[spirv_defs::SPIRV_MAGIC, 0x10000, 0, 10, 0, 0x0009_000f],
                "main",
                &Spec::default(),
                &layout,
                WaveSize::W32
            )
            .is_err()
        );
        assert!(
            compile_compute(
                &[spirv_defs::SPIRV_MAGIC, 0x10000, 0, 10, 0],
                "main",
                &Spec::default(),
                &layout,
                WaveSize::W32
            )
            .is_err()
        );
    }

    #[test]
    fn hostile_spirv_bound_does_not_size_allocations() {
        let orig = words(include_bytes!("../tests/shaders/const_store.spv"));
        let layout = ssbo_layout(2, 0);
        let expected =
            compile_compute(&orig, "main", &Spec::default(), &layout, WaveSize::W32).unwrap();

        let mut huge_bound = orig.clone();
        huge_bound[3] = 0x7fff_ffff;
        let parsed = spirv::SpvModule::parse(&huge_bound, &Spec::default(), WaveSize::W32).unwrap();
        assert!(
            parsed.id_count <= huge_bound.len(),
            "id_count {} grew with header bound {}",
            parsed.id_count,
            parsed.bound
        );
        assert_eq!(parsed.types.len(), parsed.id_count);
        let got = compile_compute(
            &huge_bound,
            "main",
            &Spec::default(),
            &layout,
            WaveSize::W32,
        )
        .unwrap();
        assert_eq!(got.code, expected.code);

        // A tiny module whose defined id sits near 0x7fff_ffff compacts to a small table.
        let sparse_id = 0x7fff_fffe;
        let sparse = [
            spirv_defs::SPIRV_MAGIC,
            0x10000,
            0,
            0x7fff_ffff,
            0,
            (2u32 << 16) | u32::from(spirv_defs::OPTYPEVOID),
            sparse_id,
        ];
        let parsed_sparse =
            spirv::SpvModule::parse(&sparse, &Spec::default(), WaveSize::W32).unwrap();
        assert_eq!(parsed_sparse.id_count, 2);
        assert_eq!(parsed_sparse.ty(1), Some(&spirv::SpvType::Void));

        // An id at or above the header bound is refused.
        let oob = [
            spirv_defs::SPIRV_MAGIC,
            0x10000,
            0,
            5,
            0,
            (2u32 << 16) | u32::from(spirv_defs::OPTYPEVOID),
            5,
        ];
        assert!(spirv::SpvModule::parse(&oob, &Spec::default(), WaveSize::W32).is_err());
    }

    #[test]
    fn sibling_branches_recompute_and_u32_division_is_exact() {
        // Sibling uniform branches must not reuse `i << 2` computed in the other branch.
        let spv_sib = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 64) in;
            layout(set = 0, binding = 0) buffer Out { uint ou[]; };
            layout(push_constant) uniform PC { uint pu1; } p;
            void main() {
                uint i = gl_GlobalInvocationID.x;
                if (p.pu1 == 13u) ou[i] = 1u; else ou[i] = 2u;
            }
            "#,
        );
        let sh_sib = compile_compute(
            &spv_sib,
            "main",
            &Spec::default(),
            &ssbo_layout(1, 4),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh_sib.code[..sh_sib.exec_size / 4]);
        assert!(
            dis.matches("lshlrev_b32").count() >= 2,
            "both branches must compute their own shifted byte offset:\n{dis}"
        );

        // u32 division must use exact 32-bit fixed-point reciprocal (`v_mul_hi_u32`).
        let spv_div = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 64) in;
            layout(set = 0, binding = 0) buffer In { uint ia[]; };
            layout(set = 0, binding = 1) buffer Out { uint ou[]; };
            void main() {
                uint i = gl_GlobalInvocationID.x;
                ou[i] = ia[i] / ia[0];
            }
            "#,
        );
        let sh_div = compile_compute(
            &spv_div,
            "main",
            &Spec::default(),
            &ssbo_layout(2, 0),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh_div.code[..sh_div.exec_size / 4]);
        assert!(
            dis.matches("v_mul_hi_u32").count() >= 2,
            "exact u32 division must use two v_mul_hi_u32 instructions:\n{dis}"
        );
    }

    #[test]
    fn compile_and_disassemble_graphics_and_image_copy() {
        let empty = PipelineLayoutDesc::default();

        let vs_rgb_spv = compile_glsl_stage(
            "vert",
            r#"
            #version 450
            layout(location = 0) out vec3 v_color;
            void main() {
                const vec2 pos[3] = vec2[](
                    vec2( 0.0, -0.5),
                    vec2( 0.5,  0.5),
                    vec2(-0.5,  0.5)
                );
                const vec3 col[3] = vec3[](
                    vec3(1.0, 0.0, 0.0),
                    vec3(0.0, 1.0, 0.0),
                    vec3(0.0, 0.0, 1.0)
                );
                gl_Position = vec4(pos[gl_VertexIndex], 0.0, 1.0);
                v_color = col[gl_VertexIndex];
            }
            "#,
        );
        let vs_rgb = compile_vertex(&vs_rgb_spv, "main", &Spec::default(), &empty).unwrap();
        assert_eq!(vs_rgb.inputs, 0);
        assert_eq!(vs_rgb.outputs, vec![0]);
        assert_eq!(vs_rgb.user_data.attr_ring, Some(0));
        let dis = disassemble_gfx12(&vs_rgb.code[..vs_rgb.exec_size / 4]);
        assert!(dis.contains("export prim"));
        assert!(dis.contains("export pos0"));
        assert!(dis.contains("buffer_store_format_xyzw"));

        let vs_vbuf_spv = compile_glsl_stage(
            "vert",
            r#"
            #version 450
            layout(location = 0) in vec3 in_pos;
            layout(location = 1) in vec4 in_col;
            layout(location = 0) out vec4 v_col;
            void main() {
                gl_Position = vec4(in_pos, 1.0);
                v_col = in_col;
            }
            "#,
        );
        let vs_vbuf = compile_vertex(&vs_vbuf_spv, "main", &Spec::default(), &empty).unwrap();
        assert_eq!(vs_vbuf.inputs, 0b11);
        assert_eq!(vs_vbuf.outputs, vec![0]);
        assert!(vs_vbuf.user_data.vertex_table.is_some());
        let dis = disassemble_gfx12(&vs_vbuf.code[..vs_vbuf.exec_size / 4]);
        assert!(dis.contains("buffer_load_format_xyz"));
        assert!(dis.contains("buffer_load_format_xyzw"));

        let ps_rgb_spv = compile_glsl_stage(
            "frag",
            r#"
            #version 450
            layout(location = 0) in vec3 v_color;
            layout(location = 0) out vec4 out_color;
            void main() {
                out_color = vec4(v_color, 1.0);
            }
            "#,
        );
        let ps_rgb = compile_pixel(&ps_rgb_spv, "main", &Spec::default(), &empty).unwrap();
        assert_eq!(ps_rgb.inputs.len(), 1);
        assert_eq!(ps_rgb.outputs_written, 1);
        let dis = disassemble_gfx12(&ps_rgb.code[..ps_rgb.exec_size / 4]);
        assert!(dis.contains("s_mov_b32 m0"));
        assert!(dis.contains("ds_param_load"));
        assert!(dis.contains("v_interp_p10_f32"));
        assert!(dis.contains("v_interp_p2_f32"));
        assert!(dis.contains("s_setpc_b64"));

        let mut tail_key = PixelTailKey {
            written_mask: 1,
            ..Default::default()
        };
        tail_key.formats[0] = ExportFormat::Fp16Abgr;
        let tail_fp16 = compile_pixel_tail(&tail_key).unwrap();
        let dis = disassemble_gfx12(&tail_fp16.code[..tail_fp16.exec_size / 4]);
        assert!(dis.contains("v_cvt_pk_rtz_f16_f32"));
        assert!(dis.contains("export mrt0"));
        assert!(dis.contains("s_endpgm"));

        let tail_null = compile_pixel_tail(&PixelTailKey::default()).unwrap();
        let dis = disassemble_gfx12(&tail_null.code[..tail_null.exec_size / 4]);
        assert!(dis.contains("export mrt0, off, off, off, off done"));

        let img_copy_spv = compile_glsl_stage(
            "comp",
            r#"
            #version 450
            layout(local_size_x = 8, local_size_y = 8) in;
            layout(set = 0, binding = 0, r32ui) uniform readonly uimage2D src_img;
            layout(set = 0, binding = 1) buffer Dst { uint out_data[]; };
            layout(push_constant) uniform PC {
                uint width;
                uint height;
                uint row_stride;
                uint dst_offset;
                uint src_x;
                uint src_y;
            } pc;
            void main() {
                uint x = gl_GlobalInvocationID.x;
                uint y = gl_GlobalInvocationID.y;
                if (x >= pc.width || y >= pc.height) return;
                uvec4 t = imageLoad(src_img, ivec2(pc.src_x + x, pc.src_y + y));
                out_data[pc.dst_offset + y * pc.row_stride + x] = t.x;
            }
            "#,
        );
        let img_copy = compile_compute(
            &img_copy_spv,
            "main",
            &Spec::default(),
            &ssbo_layout(2, 24),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&img_copy.code[..img_copy.exec_size / 4]);
        assert!(dis.contains("s_load_b256"));
        assert!(dis.contains("image_load"));
        assert!(dis.contains("buffer_store_b32"));
    }

    /// An export reads its VGPRs and exec after it issues: nothing may
    /// write either until `s_wait_expcnt` (ACO's rule). The vertex shader
    /// of the interpolated triangle reuses its position registers for the
    /// attribute stores and then restores exec for the primitive export.
    /// Lanes that return early wait at the exit and must be back in exec
    /// when the position is exported, or they export nothing.
    #[test]
    fn returned_lanes_rejoin_before_the_position_export() {
        let spv = words(include_bytes!("../tests/early_return.vert.spv"));
        let vs = compile_vertex(
            &spv,
            "main",
            &Spec::default(),
            &PipelineLayoutDesc::default(),
        )
        .unwrap();
        let dis = disassemble_gfx12(&vs.code[..vs.exec_size / 4]);
        let mut last_exec_write = None;
        for line in dis.lines().map(str::trim) {
            if line.starts_with("export pos0") {
                break;
            }
            let dst = line.split([' ', ',']).filter(|w| !w.is_empty()).nth(1);
            if dst == Some("exec_lo") {
                last_exec_write = Some(line.to_string());
            }
        }
        let w = last_exec_write.expect("exec is written before the export");
        assert!(
            w.starts_with("s_or_b32 exec_lo, exec_lo"),
            "last exec write: {w}"
        );
    }

    /// A vertex wave launches with one lane in exec (navi 48), so its exec
    /// must be set outright before any vector instruction or saveexec reads it.
    #[test]
    fn a_vertex_wave_sets_exec_before_reading_it() {
        let spv = words(include_bytes!("../tests/shaders/tri_solid.vert.spv"));
        let vs = compile_vertex(
            &spv,
            "main",
            &Spec::default(),
            &PipelineLayoutDesc::default(),
        )
        .unwrap();
        let dis = disassemble_gfx12(&vs.code[..vs.exec_size / 4]);
        let first = dis
            .lines()
            .map(|l| l.split("//").next().unwrap_or("").trim())
            .find(|l| l.starts_with("v_") || l.starts_with("export") || l.contains("exec"))
            .unwrap_or("");
        assert!(
            first.starts_with("s_mov_b32 exec_lo,"),
            "exec is read before it is set, at `{first}`:\n{dis}"
        );
    }

    /// A pixel wave launches with exactly its covered lanes, so a shader
    /// whose derivatives read its quad enters whole quads before it
    /// interpolates the coordinates they are taken of.
    #[test]
    fn a_pixel_shader_that_samples_runs_in_whole_quads() {
        let spv = compile_glsl_stage(
            "frag",
            "#version 450\n\
             layout(set = 0, binding = 0) uniform sampler2D tex;\n\
             layout(location = 0) in vec2 uv;\n\
             layout(location = 0) out vec4 color;\n\
             void main() { color = texture(tex, uv); }\n",
        );
        let binding = BindingDesc {
            binding: 0,
            kind: BindingKind::CombinedImageSampler,
            count: 1,
        };
        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![binding],
            }],
            push_bytes: 0,
        };
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        let first = dis
            .lines()
            .map(|l| l.split("//").next().unwrap_or("").trim())
            .find(|l| l.starts_with("v_") || l.starts_with("ds_") || l.contains("exec"))
            .unwrap_or("");
        assert!(
            first.starts_with("s_wqm_b32 exec_lo, exec_lo"),
            "a sampling pixel shader leaves exact lanes at `{first}`:\n{dis}"
        );
        assert!(dis.contains("image_sample"), "{dis}");
    }

    /// A sample that compares, or is moved by an offset, is the same sample
    /// from another of the card's families, with the offset packed six bits
    /// to a byte.
    #[test]
    fn a_sample_takes_its_family_by_what_it_compares_and_offsets() {
        let spv = compile_glsl_stage(
            "frag",
            "#version 450
layout(set = 0, binding = 0) uniform sampler2D tex;
layout(set = 0, binding = 1) uniform sampler2DShadow shadow;
layout(set = 0, binding = 2) uniform sampler2DArrayShadow layers;
layout(location = 0) in vec4 uv;
layout(location = 1) flat in ivec2 by;
layout(location = 0) out vec4 color;
void main() {
    float lit = texture(shadow, uv.xyz);
    lit += textureLod(shadow, uv.xyz, uv.w);
    lit += textureProj(shadow, uv);
    lit += textureGrad(shadow, uv.xyz, uv.xy, uv.zw);
    lit += texture(layers, uv);
    lit += textureOffset(shadow, uv.xyz, ivec2(-8, 7), uv.w);
    color = textureOffset(tex, uv.xy, ivec2(1, -2));
    color += textureLodOffset(tex, uv.xy, uv.z, ivec2(3));
    color += textureGradOffset(tex, uv.xy, uv.xy, uv.zw, ivec2(1));
    color += textureLod(tex, uv.xy, 0.0) + lit;
}",
        );
        let binding = |binding| BindingDesc {
            binding,
            kind: BindingKind::CombinedImageSampler,
            count: 1,
        };
        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: (0..3).map(binding).collect(),
            }],
            push_bytes: 0,
        };
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        // A run of registers, `v[a:b]`, is an address each.
        let held = |address: &str| match address.trim().strip_prefix("v[") {
            Some(run) => {
                let (a, b) = run.trim_end_matches(']').split_once(':').unwrap();
                b.parse::<usize>().unwrap() - a.parse::<usize>().unwrap() + 1
            }
            None => 1,
        };
        let samples = dis.lines().filter_map(|l| {
            let (name, rest) = l.trim().split_once(' ')?;
            let (_, addresses) = rest.split_once(", [")?;
            let (addresses, _) = addresses.split_once("], ")?;
            let count = addresses.split(", ").map(held).sum::<usize>();
            name.starts_with("image_sample").then_some((name, count))
        });
        let mut samples: Vec<_> = samples.collect();
        samples.sort_unstable();
        let want = [
            ("image_sample_c", 3),
            ("image_sample_c", 3),
            ("image_sample_c", 4),
            ("image_sample_c_b_o", 5),
            ("image_sample_c_d", 7),
            ("image_sample_c_l", 4),
            ("image_sample_d_o", 7),
            ("image_sample_l_o", 4),
            ("image_sample_lz", 2),
            ("image_sample_o", 3),
        ];
        assert_eq!(samples, want, "{dis}");
        for packed in ["0x738", "0x3e01", "0x303", "0x101"] {
            assert!(dis.contains(packed), "no offset {packed}:\n{dis}");
        }
    }

    #[test]
    fn a_fetch_from_an_array_is_offset_within_its_layer() {
        for (sampler, fetch) in [
            ("sampler1DArray", "texelFetchOffset(s, ivec2(p.xy), 0, 3)"),
            (
                "sampler2DArray",
                "texelFetchOffset(s, ivec3(p), 0, ivec2(3, 5))",
            ),
        ] {
            let spv = compile_glsl(&format!(
                r#"
                #version 450
                layout(local_size_x = 8) in;
                layout(set = 0, binding = 0) uniform {sampler} s;
                layout(set = 0, binding = 1) buffer Out {{ vec4 d[]; }};
                void main() {{
                    uvec3 p = gl_GlobalInvocationID;
                    d[p.x] = {fetch};
                }}
                "#
            ));
            let mut layout = ssbo_layout(2, 0);
            layout.sets[0].bindings[0].kind = BindingKind::CombinedImageSampler;
            compile_compute(&spv, "main", &Spec::default(), &layout, WaveSize::W32).unwrap();
        }
    }

    #[test]
    fn sample_and_fetch_pack_64bit_integer_offsets_per_component() {
        use crate::spirv_defs as spv;
        let mut w = vec![0x0723_0203, 0x0001_0300, 0, 40, 0];
        let mut emit = |op: u16, ops: &[u32]| {
            w.push((((ops.len() + 1) as u32) << 16) | u32::from(op));
            w.extend_from_slice(ops);
        };
        emit(spv::OPCAPABILITY, &[1]);
        emit(spv::OPCAPABILITY, &[11]);
        emit(spv::OPMEMORYMODEL, &[0, 1]);
        emit(spv::OPENTRYPOINT, &[5, 4, 0x6e69_616d, 0]);
        emit(spv::OPEXECUTIONMODE, &[4, 17, 1, 1, 1]);
        emit(spv::OPDECORATE, &[10, spv::DEC_DESCRIPTORSET, 0]);
        emit(spv::OPDECORATE, &[10, spv::DEC_BINDING, 0]);
        emit(spv::OPDECORATE, &[21, spv::DEC_ARRAYSTRIDE, 16]);
        emit(spv::OPMEMBERDECORATE, &[22, 0, spv::DEC_OFFSET, 0]);
        emit(spv::OPDECORATE, &[22, spv::DEC_BLOCK]);
        emit(spv::OPDECORATE, &[24, spv::DEC_DESCRIPTORSET, 0]);
        emit(spv::OPDECORATE, &[24, spv::DEC_BINDING, 1]);
        emit(spv::OPTYPEVOID, &[2]);
        emit(spv::OPTYPEFUNCTION, &[3, 2]);
        emit(spv::OPTYPEFLOAT, &[5, 32]);
        emit(spv::OPTYPEVECTOR, &[6, 5, 4]);
        emit(spv::OPTYPEVECTOR, &[7, 5, 2]);
        emit(spv::OPTYPEIMAGE, &[8, 5, 1, 0, 0, 0, 1, 0]);
        emit(spv::OPTYPESAMPLEDIMAGE, &[9, 8]);
        emit(spv::OPTYPEPOINTER, &[11, spv::STORAGE_UNIFORMCONSTANT, 9]);
        emit(spv::OPVARIABLE, &[11, 10, spv::STORAGE_UNIFORMCONSTANT]);
        emit(spv::OPTYPEINT, &[12, 64, 1]);
        emit(spv::OPTYPEVECTOR, &[13, 12, 2]);
        emit(spv::OPCONSTANT, &[12, 14, 1, 0]);
        emit(spv::OPCONSTANT, &[12, 15, 2, 0]);
        emit(spv::OPCONSTANTCOMPOSITE, &[13, 16, 14, 15]);
        emit(spv::OPCONSTANT, &[5, 17, 0]);
        emit(spv::OPCONSTANTCOMPOSITE, &[7, 18, 17, 17]);
        emit(spv::OPTYPEINT, &[19, 32, 1]);
        emit(spv::OPCONSTANT, &[19, 20, 0]);
        emit(spv::OPTYPERUNTIMEARRAY, &[21, 6]);
        emit(spv::OPTYPESTRUCT, &[22, 21]);
        emit(spv::OPTYPEPOINTER, &[23, spv::STORAGE_STORAGEBUFFER, 22]);
        emit(spv::OPVARIABLE, &[23, 24, spv::STORAGE_STORAGEBUFFER]);
        emit(spv::OPTYPEPOINTER, &[25, spv::STORAGE_STORAGEBUFFER, 6]);
        emit(spv::OPTYPEVECTOR, &[30, 19, 2]);
        emit(spv::OPCONSTANT, &[19, 31, 5]);
        emit(spv::OPCONSTANT, &[19, 32, 6]);
        emit(spv::OPCONSTANTCOMPOSITE, &[30, 33, 31, 32]);
        emit(spv::OPCONSTANT, &[19, 34, 1]);
        emit(spv::OPFUNCTION, &[2, 4, 0, 3]);
        emit(spv::OPLABEL, &[26]);
        emit(spv::OPLOAD, &[9, 27, 10]);
        emit(
            spv::OPIMAGESAMPLEEXPLICITLOD,
            &[
                6,
                28,
                27,
                18,
                spv::IMAGE_OPERANDS_LOD | spv::IMAGE_OPERANDS_CONSTOFFSET,
                17,
                16,
            ],
        );
        emit(spv::OPACCESSCHAIN, &[25, 29, 24, 20, 20]);
        emit(spv::OPSTORE, &[29, 28]);
        emit(spv::OPIMAGE, &[8, 35, 27]);
        emit(
            spv::OPIMAGEFETCH,
            &[6, 36, 35, 33, spv::IMAGE_OPERANDS_CONSTOFFSET, 16],
        );
        emit(spv::OPACCESSCHAIN, &[25, 37, 24, 20, 34]);
        emit(spv::OPSTORE, &[37, 36]);
        emit(spv::OPRETURN, &[]);
        emit(spv::OPFUNCTIONEND, &[]);

        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![
                    BindingDesc {
                        binding: 0,
                        kind: BindingKind::CombinedImageSampler,
                        count: 1,
                    },
                    BindingDesc {
                        binding: 1,
                        kind: BindingKind::SingleSlot,
                        count: 1,
                    },
                ],
            }],
            push_bytes: 0,
        };
        let cs = compile_compute(&w, "main", &Spec::default(), &layout, WaveSize::W32).unwrap();
        let dis = disassemble_gfx12(&cs.code[..cs.exec_size / 4]);
        assert!(
            dis.contains("0x201"),
            "expected packed i64vec2(1, 2) offset 0x201:\n{dis}"
        );
        assert!(
            dis.contains("0x8") || dis.contains(", 8"),
            "expected fetch y coord 6 + 2 = 8:\n{dis}"
        );
    }

    /// A gather compares and offsets as a sample does, and one with an
    /// offset for each texel is four gathers.
    #[test]
    fn a_gather_compares_and_offsets_as_a_sample_does() {
        let spv = compile_glsl_stage(
            "frag",
            "#version 450
layout(set = 0, binding = 0) uniform sampler2D tex;
layout(set = 0, binding = 1) uniform sampler2DShadow shadow;
layout(location = 0) in vec3 uv;
layout(location = 1) flat in ivec2 by;
layout(location = 0) out vec4 color;
const ivec2 around[4] = ivec2[4](ivec2(-32, 31), ivec2(1, 2), ivec2(3, 4), ivec2(5, 6));
void main() {
    color = textureGather(tex, uv.xy, 2);
    color += textureGather(shadow, uv.xy, uv.z);
    color += textureGatherOffset(tex, uv.xy, by, 1);
    color += textureGatherOffset(shadow, uv.xy, uv.z, ivec2(7, -1));
    color += textureGatherOffsets(tex, uv.xy, around);
}",
        );
        let binding = |binding| BindingDesc {
            binding,
            kind: BindingKind::CombinedImageSampler,
            count: 1,
        };
        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: (0..2).map(binding).collect(),
            }],
            push_bytes: 0,
        };
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        let named = |l: &str| {
            let (name, rest) = l.trim().split_once(' ')?;
            let mask = rest.split_once("dmask:")?.1.split(' ').next()?;
            name.starts_with("image_gather4")
                .then(|| format!("{name} {mask}"))
        };
        let mut gathers: Vec<String> = dis.lines().filter_map(named).collect();
        gathers.sort_unstable();
        let want = [
            "image_gather4_c_lz 0x1",
            "image_gather4_c_lz_o 0x1",
            "image_gather4_lz 0x4",
            "image_gather4_lz_o 0x1",
            "image_gather4_lz_o 0x1",
            "image_gather4_lz_o 0x1",
            "image_gather4_lz_o 0x1",
            "image_gather4_lz_o 0x2",
        ];
        assert_eq!(gathers, want, "{dis}");
        for packed in ["0x1f20", "0x201", "0x403", "0x605", "0x3f07"] {
            assert!(dis.contains(packed), "no offset {packed}:\n{dis}");
        }
    }

    /// The card's sample names four address registers and reads the rest on
    /// from the fourth: of the six a 2D sample by gradients takes, the last
    /// three lie in a row.
    #[test]
    fn a_sample_by_gradients_runs_its_addresses_on_from_the_fourth() {
        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![BindingDesc {
                    binding: 0,
                    kind: BindingKind::CombinedImageSampler,
                    count: 1,
                }],
            }],
            push_bytes: 0,
        };
        let spv = compile_glsl_stage(
            "frag",
            "#version 450\n\
             layout(set = 0, binding = 0) uniform sampler2D tex;\n\
             layout(location = 0) in vec2 uv;\n\
             layout(location = 1) in vec4 by;\n\
             layout(location = 0) out vec4 color;\n\
             void main() { color = textureGrad(tex, uv, by.xy, by.zw); }\n",
        );
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        let sample = (dis.lines().map(str::trim))
            .find(|l| l.starts_with("image_sample_d "))
            .unwrap_or_else(|| panic!("{dis}"));
        let addresses = sample
            .split_once(", [")
            .unwrap()
            .1
            .split_once("], ")
            .unwrap()
            .0;
        let addresses: Vec<&str> = addresses.split(", ").collect();
        let run = addresses[3]
            .strip_prefix("v[")
            .and_then(|r| r.strip_suffix(']'));
        let run = run.and_then(|r| r.split_once(':'));
        let run = run.map(|(a, b)| b.parse::<u8>().unwrap() - a.parse::<u8>().unwrap());
        assert_eq!((addresses.len(), run), (4, Some(2)), "{sample}");
    }

    #[test]
    fn image_gather_emits_gather4_lz_for_the_requested_component() {
        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![BindingDesc {
                    binding: 0,
                    kind: BindingKind::CombinedImageSampler,
                    count: 1,
                }],
            }],
            push_bytes: 0,
        };
        let spv = compile_glsl_stage(
            "frag",
            "#version 450\n\
             layout(set = 0, binding = 0) uniform sampler2D tex;\n\
             layout(location = 0) in vec2 uv;\n\
             layout(location = 0) out vec4 color;\n\
             void main() { color = textureGather(tex, uv, 2); }\n",
        );
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        assert!(
            dis.contains("image_gather4_lz") && dis.contains("dmask:0x4"),
            "{dis}"
        );
    }

    #[test]
    fn cube_arrays_sample_gather_query_and_store() {
        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![
                    BindingDesc {
                        binding: 0,
                        kind: BindingKind::CombinedImageSampler,
                        count: 1,
                    },
                    BindingDesc {
                        binding: 1,
                        kind: BindingKind::SingleSlot,
                        count: 1,
                    },
                ],
            }],
            push_bytes: 0,
        };
        let spv = compile_glsl_stage(
            "frag",
            "#version 450\n\
             layout(set = 0, binding = 0) uniform samplerCubeArray cubes;\n\
             layout(set = 0, binding = 1, rgba32f) uniform imageCubeArray storage_cubes;\n\
             layout(location = 0) in vec4 dir_layer;\n\
             layout(location = 0) out vec4 color;\n\
             void main() {\n\
                 vec4 s = texture(cubes, dir_layer);\n\
                 vec4 sl = textureLod(cubes, dir_layer, 1.0);\n\
                 vec4 g = textureGather(cubes, dir_layer, 1);\n\
                 vec2 lod = textureQueryLod(cubes, dir_layer.xyz);\n\
                 ivec3 sz = textureSize(cubes, 0);\n\
                 int lvls = textureQueryLevels(cubes);\n\
                 ivec3 ssz = imageSize(storage_cubes);\n\
                 vec4 r = imageLoad(storage_cubes, ivec3(0, 0, 7));\n\
                 imageStore(storage_cubes, ivec3(0, 0, 8), s + sl + g + r);\n\
                 color = vec4(lod, float(sz.z + lvls + ssz.z), 1.0);\n\
             }\n",
        );
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        assert!(ps.writes_memory);
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        for needle in [
            "v_rndne_f32",
            "image_sample ",
            "image_sample_l ",
            "image_gather4_lz ",
            "image_get_lod ",
            "image_get_resinfo ",
            "image_load ",
            "image_store ",
            "dim:SQ_RSRC_IMG_CUBE",
            "dim:SQ_RSRC_IMG_2D_ARRAY",
        ] {
            assert!(dis.contains(needle), "missing {needle}:\n{dis}");
        }
    }

    #[test]
    fn a_pixel_shader_that_stores_to_a_buffer_writes_memory() {
        let binding = BindingDesc {
            binding: 0,
            kind: BindingKind::SingleSlot,
            count: 1,
        };
        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![binding],
            }],
            push_bytes: 0,
        };
        let head = "#version 450\n\
             #extension GL_EXT_spirv_intrinsics : require\n\
             spirv_instruction(set = \"GLSL.std.450\", id = 35)\n\
             float modf_to(float x, spirv_by_reference float whole);\n\
             layout(set = 0, binding = 0) buffer B { uint n[4]; vec4 seen; float whole; } b;\n\
             layout(location = 0) out vec4 color;\n";
        let bodies = [
            ("void main() { color = b.seen; }", false),
            ("void main() { b.n[2] = 7u; color = vec4(1); }", true),
            (
                "void main() { uint old = atomicAdd(b.n[0], 1u); color = vec4(float(old)); }",
                true,
            ),
            (
                "void main() { color = vec4(modf_to(gl_FragCoord.x, b.whole)); }",
                true,
            ),
            (
                "void put(inout uint at) { at += 1u; }\n\
                 void main() { uint k = 0u; put(k); color = vec4(k); }",
                false,
            ),
        ];
        for (body, writes) in bodies {
            let spv = compile_glsl_stage("frag", &format!("{head}{body}\n"));
            let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
            assert_eq!(ps.writes_memory, writes, "{body}");
        }
    }

    /// Message passing as `dEQP-VK.memory_model` has it: a payload stored,
    /// then a guard released; the partner's guard acquired, then its payload
    /// loaded. The card completes a wave's accesses in no order of its own.
    #[test]
    fn an_atomic_that_releases_or_acquires_is_a_memory_barrier() {
        let passing = |release: &str, acquire: &str| {
            let spv = compile_glsl_stage(
                "comp",
                &format!(
                    "#version 450\n\
                     #pragma use_vulkan_memory_model\n\
                     #extension GL_KHR_memory_scope_semantics : enable\n\
                     layout(local_size_x = 64) in;\n\
                     layout(set = 0, binding = 0) buffer Payload {{ uint x[]; }} payload;\n\
                     layout(set = 0, binding = 1) buffer Guard {{ uint x[]; }} guard;\n\
                     layout(set = 0, binding = 2) buffer Seen {{ uint x[]; }} seen;\n\
                     void main() {{\n\
                         uint me = gl_GlobalInvocationID.x;\n\
                         uint partner = 63u - me;\n\
                         payload.x[me] = me;\n\
                         atomicStore(guard.x[me], 1u{release});\n\
                         uint g = atomicLoad(guard.x[partner]{acquire});\n\
                         seen.x[me] = g + payload.x[partner];\n\
                     }}\n"
                ),
            );
            let layout = ssbo_layout(3, 0);
            let cs = compile_compute(&spv, "main", &Spec::default(), &layout, WaveSize::W32);
            let dis = disassemble_gfx12(&cs.unwrap().code);
            let at = |op: &str, nth: usize| {
                let mut found = dis.lines().enumerate().filter(|(_, l)| l.contains(op));
                found
                    .nth(nth)
                    .unwrap_or_else(|| panic!("no {op}:\n{dis}"))
                    .0
            };
            let between = |wait: &str, from: usize, to: usize| {
                dis.lines()
                    .skip(from)
                    .take(to - from)
                    .any(|l| l.contains(wait))
            };
            (
                between(
                    "s_wait_storecnt 0x0",
                    at("buffer_store_b32", 0),
                    at("buffer_store_b32", 1),
                ),
                between(
                    "s_wait_loadcnt 0x0",
                    at("buffer_load_b32", 0),
                    at("buffer_load_b32", 1),
                ),
            )
        };
        let device = |semantics: &str| format!(", gl_ScopeDevice, {semantics}");
        let release = device("gl_StorageSemanticsBuffer, gl_SemanticsRelease");
        let acquire = device("gl_StorageSemanticsBuffer, gl_SemanticsAcquire");
        let relaxed = device("0, gl_SemanticsRelaxed");
        assert_eq!(passing(&release, &acquire), (true, true));
        assert_eq!(passing(&relaxed, &relaxed), (false, false));
    }

    /// As `dEQP-VK.glsl.loops.generic.do_while_uniform_iterations.basic_*_float_*`
    /// has it. The sum every lane agrees on is made in a vector register
    /// and read as a scalar on the way round. Read after the lanes' copies
    /// for the next turn, it was whatever vector took its register.
    #[test]
    fn a_sum_read_as_a_scalar_is_read_before_its_lanes_copies() {
        let spv = compile_glsl_stage(
            "frag",
            "#version 450\n\
             layout(location = 0) out vec4 color;\n\
             layout(location = 0) in vec4 coords;\n\
             layout(set = 0, binding = 0) uniform A { float third; };\n\
             layout(set = 0, binding = 1) uniform B { float one; };\n\
             void main() {\n\
                 vec4 res = coords;\n\
                 float turn = 0.05;\n\
                 do {\n\
                     res = res.yzwx + vec4(1.0);\n\
                     turn += third;\n\
                 } while (turn < one);\n\
                 color = vec4(res.rgb - vec3(3.0), 1.0);\n\
             }\n",
        );
        let ps = compile_pixel(&spv, "main", &Spec::default(), &ssbo_layout(2, 0)).unwrap();
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        let lines: Vec<&str> = dis.lines().map(str::trim).collect();
        let read = (lines.iter())
            .position(|l| l.starts_with("v_readfirstlane_b32 "))
            .unwrap_or_else(|| panic!("the sum is not read as a scalar:\n{dis}"));
        let sum = lines[read].split([' ', ',']).nth(3).unwrap();
        let round = (lines[..read].iter())
            .rposition(|l| l.starts_with("s_branch "))
            .unwrap_or_else(|| panic!("no way round before the read:\n{dis}"));
        let writes = |l: &&str| l.starts_with("v_") && l.split([' ', ',']).nth(1) == Some(sum);
        assert!(!lines[round..read].iter().any(writes), "{dis}");
    }

    #[test]
    fn a_byte_of_a_bounded_range_is_not_loaded_as_a_scalar() {
        let spv = compile_glsl_stage(
            "comp",
            "#version 450\n\
             #extension GL_EXT_shader_8bit_storage : enable\n\
             layout(local_size_x = 1) in;\n\
             layout(set = 0, binding = 0) readonly buffer In { int8_t byte; uint dword; };\n\
             layout(set = 0, binding = 1) buffer Out { int sum; };\n\
             void main() { sum = int(byte) + int(dword); }\n",
        );
        let layout = ssbo_layout(2, 0);
        let cs = compile_compute(&spv, "main", &Spec::default(), &layout, WaveSize::W32).unwrap();
        let dis = disassemble_gfx12(&cs.code);
        assert!(dis.contains("s_buffer_load_b32 "), "{dis}");
        assert!(dis.contains("\tbuffer_load_u8 "), "{dis}");
        assert!(!dis.contains("s_buffer_load_u8 "), "{dis}");
    }

    /// As `depth_stencil_write_conditions.depth_*_initialize` has it.
    #[test]
    fn an_output_no_function_names_leaves_with_its_initializer() {
        let spv = assemble_spirv(
            "OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint Fragment %main \"main\" %color %depth
OpExecutionMode %main OriginUpperLeft
OpExecutionMode %main DepthReplacing
OpDecorate %color Location 0
OpDecorate %depth BuiltIn FragDepth
%void = OpTypeVoid
%fn = OpTypeFunction %void
%float = OpTypeFloat 32
%v4 = OpTypeVector %float 4
%one = OpConstant %float 1
%ones = OpConstantComposite %v4 %one %one %one %one
%fifth = OpConstant %float 0.2
%out_v4 = OpTypePointer Output %v4
%out_float = OpTypePointer Output %float
%color = OpVariable %out_v4 Output %ones
%depth = OpVariable %out_float Output %fifth
%main = OpFunction %void None %fn
%entry = OpLabel
OpReturn
OpFunctionEnd
",
        );
        let layout = ssbo_layout(0, 0);
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        assert!(ps.writes_depth);
        assert_eq!(ps.outputs_written, 1);
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        for bits in [1.0f32, 0.2].map(f32::to_bits) {
            assert!(dis.contains(&format!("{bits:#x}")), "no {bits:#x}:\n{dis}");
        }
    }

    /// The same of a vertex stage: the output goes on to the pixels as it
    /// was initialized.
    #[test]
    fn a_vertex_output_no_function_names_leaves_with_its_initializer() {
        let spv = assemble_spirv(
            "OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint Vertex %main \"main\" %color
OpDecorate %color Location 0
%void = OpTypeVoid
%fn = OpTypeFunction %void
%float = OpTypeFloat 32
%fifth = OpConstant %float 0.2
%out_float = OpTypePointer Output %float
%color = OpVariable %out_float Output %fifth
%main = OpFunction %void None %fn
%entry = OpLabel
OpReturn
OpFunctionEnd
",
        );
        let vs = compile_vertex(&spv, "main", &Spec::default(), &ssbo_layout(0, 0)).unwrap();
        let dis = disassemble_gfx12(&vs.code[..vs.exec_size / 4]);
        let fifth = format!("{:#x}", 0.2f32.to_bits());
        assert!(dis.contains(&fifth), "no {fifth}:\n{dis}");
    }

    #[test]
    fn a_lane_that_demotes_runs_on_for_its_quad_and_leaves_before_the_export() {
        let spv = compile_glsl_stage(
            "frag",
            "#version 450\n\
             #extension GL_EXT_demote_to_helper_invocation : require\n\
             layout(location = 0) in vec2 uv;\n\
             layout(location = 0) out vec4 color;\n\
             void main() {\n\
                 if (uv.x < 0.5) demote;\n\
                 color = vec4(dFdx(uv.y), helperInvocationEXT() ? 1.0 : 0.0, 0.0, 1.0);\n\
             }\n",
        );
        let ps = compile_pixel(&spv, "main", &Spec::default(), &ssbo_layout(0, 0)).unwrap();
        assert!(ps.can_discard);
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        let lines: Vec<&str> = dis.lines().map(str::trim).collect();
        let leaves: Vec<usize> = (0..lines.len())
            .filter(|&k| lines[k].starts_with("s_and_not1_b32 exec_lo, exec_lo"))
            .collect();
        let slope = lines.iter().rposition(|l| l.contains("_dpp "));
        assert_eq!(leaves.len(), 1, "{dis}");
        assert!(slope.is_some_and(|slope| slope < leaves[0]), "{dis}");
    }

    #[test]
    fn a_whole_quad_pixel_shader_masks_helper_lanes_around_writes_and_atomics() {
        let layout = ssbo_layout(2, 4);
        let spv = compile_glsl_stage(
            "frag",
            "#version 450\n\
             layout(set = 0, binding = 0) buffer B { uint count; float dx[4]; } b;\n\
             layout(set = 0, binding = 1, r32ui) uniform writeonly uimage2D img;\n\
             layout(push_constant) uniform PC { uint flag; } pc;\n\
             layout(location = 0) in vec2 uv;\n\
             layout(location = 0) out vec4 color;\n\
             void main() {\n\
                 bool pick = pc.flag == 1u;\n\
                 float d = dFdx(uv.x);\n\
                 uint prev = atomicAdd(b.count, 1u);\n\
                 b.dx[prev & 3u] = d;\n\
                 imageStore(img, ivec2(gl_FragCoord.xy), uvec4(prev));\n\
                 float dy = dFdy(uv.y);\n\
                 color = vec4(d, dy, pick ? 1.0 : 0.0, 1.0);\n\
             }\n",
        );
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        assert!(ps.writes_memory);
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        let lines: Vec<&str> = dis
            .lines()
            .map(|l| l.split("//").next().unwrap_or("").trim())
            .collect();
        let save = lines
            .iter()
            .position(|l| l.starts_with("s_mov_b32 ") && l.ends_with(", exec_lo"))
            .unwrap_or_else(|| panic!("live lanes not saved before wqm:\n{dis}"));
        let wqm = lines
            .iter()
            .position(|l| l.starts_with("s_wqm_b32 exec_lo, exec_lo"))
            .unwrap_or_else(|| panic!("missing wqm:\n{dis}"));
        assert!(save < wqm, "live lanes saved after wqm:\n{dis}");
        let live_reg = lines[save]
            .strip_prefix("s_mov_b32 ")
            .unwrap()
            .split(',')
            .next()
            .unwrap()
            .trim();
        for op in ["buffer_atomic_add_u32", "buffer_store_b32", "image_store"] {
            let at = lines
                .iter()
                .position(|l| l.starts_with(op))
                .unwrap_or_else(|| panic!("missing {op}:\n{dis}"));
            let mask = lines[..at]
                .iter()
                .rposition(|l| l.starts_with("s_and_saveexec_b32 ") && l.ends_with(live_reg))
                .unwrap_or_else(|| panic!("no helper mask before {op}:\n{dis}"));
            let saved_reg = lines[mask]
                .strip_prefix("s_and_saveexec_b32 ")
                .unwrap()
                .split(',')
                .next()
                .unwrap()
                .trim();
            let restore = lines[at + 1..]
                .iter()
                .position(|l| *l == format!("s_mov_b32 exec_lo, {saved_reg}"))
                .unwrap_or_else(|| panic!("no exec restore after {op}:\n{dis}"));
            assert!(
                lines[mask + 1..at].iter().all(|l| !l.contains("exec_lo")),
                "exec changed between mask and {op}:\n{dis}"
            );
            assert!(
                lines[at + 1..at + 1 + restore]
                    .iter()
                    .all(|l| !l.contains("exec_lo")),
                "exec changed between {op} and restore:\n{dis}"
            );
        }
    }

    /// The card hangs on a pixel shader given no barycentric weights, and a
    /// fragment's w comes with the perspective ones: every shader takes a
    /// set, a perspective one unless linear ones alone serve it. Each input
    /// takes the set of where it is interpolated.
    #[test]
    fn a_pixel_shader_takes_a_set_of_barycentric_weights() {
        const PERSP: u32 = 0x2;
        const PERSP_SAMPLE: u32 = 0x1;
        const PERSP_CENTROID: u32 = 0x4;
        const LINEAR: u32 = 0x20;
        const LINEAR_CENTROID: u32 = 0x40;
        let weights = |inputs: &str, color: &str| {
            let glsl = format!(
                "#version 450\n{inputs}\n\
                 layout(location = 0) out vec4 color;\n\
                 void main() {{ color = {color}; }}\n"
            );
            let spv = compile_glsl_stage("frag", &glsl);
            let ps = compile_pixel(
                &spv,
                "main",
                &Spec::default(),
                &PipelineLayoutDesc::default(),
            )
            .unwrap();
            ps.spi_ps_input_ena & 0x7f
        };
        let flat = "layout(location = 0) noperspective in vec4 v;";
        assert_eq!(weights("", "vec4(0.5)"), PERSP);
        assert_eq!(weights("", "gl_FragCoord"), PERSP);
        assert_eq!(weights("", "vec4(gl_FrontFacing ? 1.0 : 0.0)"), PERSP);
        assert_eq!(weights(flat, "v"), LINEAR);
        assert_eq!(weights(flat, "v + gl_FragCoord"), PERSP | LINEAR);
        let centroid = "layout(location = 0) centroid in vec4 v;";
        assert_eq!(weights(centroid, "v + gl_FragCoord"), PERSP_CENTROID);
        let sample = "layout(location = 0) sample in vec4 v;";
        assert_eq!(weights(sample, "v"), PERSP_SAMPLE);
        let both = "layout(location = 0) noperspective centroid in vec4 v;\n\
                    layout(location = 1) in vec4 w;";
        assert_eq!(weights(both, "v + w"), PERSP | LINEAR_CENTROID);
    }

    /// A shader runs once per sample when it reads which sample it is, or
    /// where, or interpolates an input at its sample.
    #[test]
    fn a_pixel_shader_that_names_its_sample_runs_per_sample() {
        const ANCILLARY: u32 = 1 << 13;
        let ps = |inputs: &str, color: &str| {
            let glsl = format!(
                "#version 450\n{inputs}\n\
                 layout(location = 0) out vec4 color;\n\
                 void main() {{ color = {color}; }}\n"
            );
            let spv = compile_glsl_stage("frag", &glsl);
            compile_pixel(
                &spv,
                "main",
                &Spec::default(),
                &PipelineLayoutDesc::default(),
            )
            .unwrap()
        };
        let plain = ps("", "gl_FragCoord");
        assert!(!plain.per_sample);
        let id = ps("", "vec4(float(gl_SampleID))");
        assert!(id.per_sample && id.spi_ps_input_ena & ANCILLARY != 0);
        let at = ps("", "vec4(gl_SamplePosition, 0, 1)");
        assert!(at.per_sample && at.spi_ps_input_ena & ANCILLARY == 0);
        assert!(ps("layout(location = 0) sample in vec4 v;", "v").per_sample);
    }

    /// Two constants met only once a call is inlined: a scalar instruction
    /// takes one literal, so the other is moved to an sgpr first (wgpu's
    /// timestamp normalization).
    #[test]
    fn a_scalar_op_of_two_constants_assembles() {
        let spv = compile_glsl_stage(
            "comp",
            "#version 450\n\
             layout(local_size_x = 64) in;\n\
             layout(set = 0, binding = 0) buffer B { uint v[]; } b;\n\
             uint low(uint x) { return x & 0xffffu; }\n\
             void main() { b.v[gl_GlobalInvocationID.x] = low(0xa0000000u); }\n",
        );
        compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(1, 0),
            WaveSize::W32,
        )
        .unwrap();
    }

    /// An input interpolated again at its centroid takes the centroid
    /// weights; at a sample or an offset, the center's moved across the quad.
    #[test]
    fn a_pixel_input_is_interpolated_again() {
        const PERSP_CENTER: u32 = 1 << 1;
        const PERSP_CENTROID: u32 = 1 << 2;
        let spv = compile_glsl_stage(
            "frag",
            "#version 450\n\
             layout(location = 0) in vec4 v;\n\
             layout(location = 1) flat in int f;\n\
             layout(location = 0) out vec4 color;\n\
             void main() {\n\
                 color = interpolateAtCentroid(v) + interpolateAtSample(v, f)\n\
                     + interpolateAtOffset(v, vec2(0.25));\n\
             }\n",
        );
        let ps = compile_pixel(
            &spv,
            "main",
            &Spec::default(),
            &PipelineLayoutDesc::default(),
        )
        .unwrap();
        let both = PERSP_CENTER | PERSP_CENTROID;
        assert_eq!(ps.spi_ps_input_ena & both, both);
        assert!(ps.user_data.sample_locs.is_some());
        // The sample's word of locations is picked between two sgprs by a
        // lane mask, which must stay scalar.
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        let pick = dis
            .lines()
            .find(|l| l.contains("v_cndmask_b32"))
            .expect(&dis);
        let mask = pick
            .split("//")
            .next()
            .unwrap()
            .trim()
            .rsplit(", ")
            .next()
            .unwrap();
        assert!(mask.starts_with('s') || mask.starts_with("vcc"), "{dis}");
    }

    /// A sample mask read takes the coverage, the sample and the samples an
    /// invocation shades; a written one goes to `MRTZ` after depth.
    #[test]
    fn a_pixel_shader_reads_and_writes_its_sample_mask() {
        let spv = compile_glsl_stage(
            "frag",
            "#version 450\n\
             layout(location = 0) out vec4 color;\n\
             void main() { color = vec4(1.0); gl_SampleMask[0] = gl_SampleMaskIn[0] & 5; }\n",
        );
        let ps = compile_pixel(
            &spv,
            "main",
            &Spec::default(),
            &PipelineLayoutDesc::default(),
        )
        .unwrap();
        assert!(ps.user_data.iter_mask.is_some());
        assert!(ps.writes_mask && !ps.writes_depth);
        // Ancillary and coverage.
        assert_eq!(ps.spi_ps_input_ena & 0x6000, 0x6000);
        let key = PixelTailKey {
            written_mask: 1,
            writes_mask: true,
            z_vgpr: ps.z_vgpr,
            mrtz_alpha: true,
            ..Default::default()
        };
        let tail = compile_pixel_tail(&key).unwrap();
        let dis = disassemble_gfx12(&tail.code[..tail.exec_size / 4]);
        assert!(dis.contains("export mrtz, off, off, v5, v3"), "{dis}");
        let kill = compile_pixel_tail(&PixelTailKey {
            mask_kills: true,
            ..key
        })
        .unwrap();
        let dis = disassemble_gfx12(&kill.code[..kill.exec_size / 4]);
        assert!(dis.contains("exec_lo"), "{dis}");
    }

    /// The card numbers its exports by the targets that have a format, so
    /// a colour after a target with none takes an earlier place.
    #[test]
    fn a_colour_is_exported_to_its_place_among_the_targets_with_a_format() {
        let mut formats = [ExportFormat::Zero; MAX_COLOR_TARGETS];
        formats[2] = ExportFormat::Abgr32;
        formats[5] = ExportFormat::Abgr32;
        let key = PixelTailKey {
            formats,
            written_mask: 0b10_0111,
            ..Default::default()
        };
        let tail = compile_pixel_tail(&key).unwrap();
        let dis = disassemble_gfx12(&tail.code[..tail.exec_size / 4]);
        let exports: Vec<&str> = dis
            .lines()
            .filter_map(|l| l.trim().strip_prefix("export "))
            .collect();
        let to: Vec<&str> = exports.iter().map(|e| &e[..e.find(',').unwrap()]).collect();
        assert_eq!(to, ["mrt0", "mrt1"], "{dis}");
        assert!(exports[0].contains("v8, v9, v10, v11"), "{dis}");
        assert!(exports[1].contains("v20, v21, v22, v23"), "{dis}");
    }

    #[test]
    fn a_fragments_w_is_the_reciprocal_of_the_positions() {
        let w = "void main() { color = vec4(gl_FragCoord.w); }";
        let z = "void main() { color = vec4(gl_FragCoord.z); }";
        let inverts = |main: &str| {
            let src = format!("#version 450\nlayout(location = 0) out vec4 color;\n{main}\n");
            let spv = compile_glsl_stage("frag", &src);
            let ps = compile_pixel(
                &spv,
                "main",
                &Spec::default(),
                &PipelineLayoutDesc::default(),
            );
            let ps = ps.unwrap();
            disassemble_gfx12(&ps.code[..ps.exec_size / 4]).contains("v_rcp_f32")
        };
        assert_eq!([w, z].map(inverts), [true, false]);
    }

    #[test]
    fn two_blend_sources_are_exported_without_a_hazard_in_any_format() {
        use ExportFormat::{
            Abgr32, Ar32, Fp16Abgr, Gr32, R32, Sint16Abgr, Snorm16Abgr, Uint16Abgr, Unorm16Abgr,
        };
        for format in [
            R32,
            Gr32,
            Ar32,
            Abgr32,
            Fp16Abgr,
            Unorm16Abgr,
            Snorm16Abgr,
            Uint16Abgr,
            Sint16Abgr,
        ] {
            let mut formats = [ExportFormat::Zero; MAX_COLOR_TARGETS];
            formats[0] = format;
            let key = PixelTailKey {
                formats,
                written_mask: 1,
                dual_src: true,
                ..Default::default()
            };
            let tail = compile_pixel_tail(&key).unwrap();
            let words = &tail.code[..tail.exec_size / 4];
            let checked = gfx12::hazardcheck::check(words, WaveSize::W32);
            assert_eq!(checked, Ok(()), "{format:?}");
            let dis = disassemble_gfx12(words);
            let at = |op: &str| dis.find(op).unwrap_or_else(|| panic!("no {op} in {dis}"));
            assert!(at("s_wqm_b32") < at("v_cndmask_b32"), "{dis}");
        }
    }

    /// An input attachment is read at the fragment's pixel, in the layer of
    /// its view, single sampled or by a sample the shader names.
    #[test]
    fn an_input_attachment_is_read_at_the_fragment() {
        const POS_XY: u32 = 0x300;
        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![
                    BindingDesc {
                        binding: 0,
                        kind: BindingKind::SingleSlot,
                        count: 1,
                    },
                    BindingDesc {
                        binding: 1,
                        kind: BindingKind::SingleSlot,
                        count: 1,
                    },
                ],
            }],
            push_bytes: 0,
        };
        let spv = compile_glsl_stage(
            "frag",
            "#version 450\n\
             layout(input_attachment_index = 0, set = 0, binding = 0) uniform subpassInput one;\n\
             layout(input_attachment_index = 1, set = 0, binding = 1) uniform subpassInputMS many;\n\
             layout(location = 0) out vec4 color;\n\
             void main() { color = subpassLoad(one) + subpassLoad(many, 3); }\n",
        );
        let ps = compile_pixel(&spv, "main", &Spec::default(), &layout).unwrap();
        assert_eq!(ps.spi_ps_input_ena & POS_XY, POS_XY);
        assert!(ps.user_data.view_index.is_some());
        let dis = disassemble_gfx12(&ps.code[..ps.exec_size / 4]);
        assert!(dis.contains("SQ_RSRC_IMG_2D_ARRAY"), "{dis}");
        assert!(dis.contains("SQ_RSRC_IMG_2D_MSAA_ARRAY"), "{dis}");
    }

    #[test]
    fn nothing_overwrites_what_an_export_reads() {
        let spv = words(include_bytes!("../tests/shaders/tri_rgb.vert.spv"));
        let vs = compile_vertex(
            &spv,
            "main",
            &Spec::default(),
            &PipelineLayoutDesc::default(),
        )
        .unwrap();
        let dis = disassemble_gfx12(&vs.code[..vs.exec_size / 4]);
        let mut pending: Vec<String> = Vec::new();
        for line in dis.lines() {
            let line = line.split("//").next().unwrap_or("").trim();
            let (op, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let args = args.trim();
            let regs: Vec<String> = args.split(", ").map(|a| a.trim().to_string()).collect();
            if op == "s_wait_expcnt" {
                pending.clear();
            } else if op == "export" {
                pending.extend(
                    regs[1..]
                        .iter()
                        .filter(|r| *r != "off" && !r.ends_with("done"))
                        .cloned(),
                );
                pending.push("exec_lo".into());
            } else if let Some(dst) = regs
                .first()
                .filter(|_| !op.starts_with("s_cbranch") && op != "s_branch")
            {
                assert!(
                    !pending.contains(dst),
                    "{line} overwrites a pending export's source:\n{dis}"
                );
            }
        }
    }

    #[test]
    fn loop_inside_divergent_branch_leaves_no_unallocated_phi_incoming() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 64) in;
            layout(set = 0, binding = 0) readonly buffer In { uint ia[]; };
            layout(set = 0, binding = 1) buffer Out { uint ou[]; };
            layout(push_constant) uniform P { uint n; } p;
            void main() {
                uint i = gl_GlobalInvocationID.x;
                uint r = 0u;
                if ((ia[i] & 1u) != 0u) {
                    for (uint k = 0u; k < p.n; k++) r += k;
                }
                ou[i] = r;
            }
            "#,
        );
        let layout = ssbo_layout(2, 8);
        let module = spirv::SpvModule::parse(&spv, &Spec::default(), WaveSize::W32).unwrap();
        let mut lc = lower::lower_compute(&module, "main", &layout, 0).unwrap();
        opt::optimize(&mut lc.func);
        let ra = regalloc::allocate(&lc.func).unwrap();
        for blk in &lc.func.blocks {
            for phi in &blk.phis {
                for &(_, iv) in &phi.incoming {
                    assert!(
                        ra.loc[iv.0 as usize].is_some(),
                        "phi {:?} has unallocated incoming {iv:?}",
                        phi.dst
                    );
                }
            }
        }
    }

    #[test]
    fn scalar_select_rematerializes_clobbered_scc() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 64) in;
            layout(set = 0, binding = 0) buffer Out { uint ou[]; };
            layout(push_constant) uniform P { uint op; } p;
            void main() {
                uint i = gl_GlobalInvocationID.x;
                bool is_one = (p.op == 1u);
                if (!is_one && p.op != 0u) return;
                ou[i] = is_one ? 10u : 20u;
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(1, 4),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        let lines: Vec<&str> = dis
            .lines()
            .map(|l| l.split("//").next().unwrap_or("").trim())
            .filter(|l| !l.is_empty())
            .collect();
        let sel = lines
            .iter()
            .position(|l| l.starts_with("s_cselect_b32"))
            .unwrap_or_else(|| panic!("expected s_cselect_b32:\n{dis}"));
        let cmp = lines[..sel]
            .iter()
            .rposition(|l| l.starts_with("s_cmp_eq_u32") && l.ends_with(", 1"))
            .unwrap_or_else(|| panic!("expected s_cmp_eq_u32 ..., 1 before s_cselect_b32:\n{dis}"));
        let clobber = lines[cmp + 1..sel].iter().find(|l| {
            !l.starts_with("v_") && !l.starts_with("s_mov_") && !l.starts_with("s_delay_alu")
        });
        assert!(
            clobber.is_none(),
            "unexpected SCC-clobbering instruction `{clobber:?}` before s_cselect_b32:\n{dis}"
        );
    }

    #[test]
    fn smem_loads_wait_for_kmcnt_zero() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 1) in;
            layout(set = 0, binding = 0) buffer Out { uint d[]; };
            layout(push_constant) uniform PC { uint k[32]; } pc;
            void main() {
                d[0] = pc.k[0] + pc.k[15] + pc.k[31];
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(1, 128),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        for line in dis.lines() {
            let trimmed = line.split("//").next().unwrap_or("").trim();
            if let Some(arg) = trimmed.strip_prefix("s_wait_kmcnt ") {
                assert!(
                    arg == "0x0" || arg == "0",
                    "unordered smem load must wait for kmcnt 0, got `{trimmed}`:\n{dis}"
                );
            }
        }
        assert!(
            dis.contains("s_wait_kmcnt"),
            "expected s_wait_kmcnt:\n{dis}"
        );
    }

    #[test]
    fn conditional_branch_edge_copies_resolve_valu_sgpr_hazard() {
        let mut func = ir::Function::new(0, 0, 1);
        let b0 = func.new_block();
        let b1 = func.new_block();
        let b2 = func.new_block();
        let lid = func.emit(b0, ir::ValInfo::V1, ir::Op::LocalIdPacked);
        let u0 = func.emit(b0, ir::ValInfo::S1, ir::Op::UserSgpr { idx: 0, width: 1 });
        let u1 = func.emit(b0, ir::ValInfo::S1, ir::Op::UserSgpr { idx: 1, width: 1 });
        let u2 = func.emit(b0, ir::ValInfo::S1, ir::Op::UserSgpr { idx: 2, width: 1 });
        // A VALU read of s2, so an edge copy into s2 must wait out VALUReadSGPRHazard.
        let v0 = func.emit(b0, ir::ValInfo::V1, ir::Op::Bin(ir::BinOp::Add, lid, u2));
        let c = func.emit(b0, ir::ValInfo::SCC, ir::Op::Cmp(ir::CmpOp::EqU32, u0, u1));
        func.blocks[b0.0].term = ir::Term::CondBranchScc {
            cond: c,
            if_true: b1,
            if_false: b2,
        };
        let a = func.emit(b1, ir::ValInfo::S1, ir::Op::Bin(ir::BinOp::Add, u0, u1));
        func.blocks[b1.0].term = ir::Term::Branch(b2);
        let phi = func.new_val(ir::ValInfo::S1);
        func.blocks[b2.0].phis.push(ir::Phi {
            dst: phi,
            incoming: vec![(b0, u0), (b1, a)],
        });
        let v = func.emit(b2, ir::ValInfo::V1, ir::Op::Bin(ir::BinOp::Add, v0, phi));
        let v = func.emit(b2, ir::ValInfo::V1, ir::Op::Bin(ir::BinOp::Add, v, u0));
        func.emit(b2, ir::ValInfo::V1, ir::Op::Bin(ir::BinOp::Add, v, u1));
        func.blocks[b2.0].term = ir::Term::EndPgm;
        let ra = regalloc::allocate(&func).unwrap();
        let lc = lower::LoweredCompute {
            func,
            user_data: ComputeUserData::default(),
        };
        let sh = gfx12::emit::emit_compute(&lc, &ra).unwrap();
        let code = &sh.code[..sh.exec_size / 4];
        let check = |code: &[u32]| gfx12::hazardcheck::check(code, WaveSize::W32);
        assert_eq!(check(code), Ok(()));
        let nop = 0xbf80_0000;
        let bare = replace_first_op(code, gfx12::decode::Op::SWaitAlu, nop);
        let refused = check(&bare).unwrap_err().msg;
        assert!(refused.contains("written by SALU"), "{refused}");
    }

    #[test]
    fn loop_back_edge_resolves_valu_read_sgpr_hazard() {
        let spv = compile_glsl_stage("comp", include_str!("../../sim/tests/flow/scalarout.comp"));
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(2, 8),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        let lines: Vec<&str> = dis
            .lines()
            .map(|l| l.split("//").next().unwrap_or("").trim())
            .filter(|l| !l.is_empty())
            .collect();
        let mul_idx = lines
            .iter()
            .position(|l| l.starts_with("s_mul_i32 "))
            .unwrap_or_else(|| panic!("expected s_mul_i32:\n{dis}"));
        let cmp_idx = lines[mul_idx + 1..]
            .iter()
            .position(|l| l.starts_with("v_cmp_"))
            .map(|o| mul_idx + 1 + o)
            .unwrap_or_else(|| panic!("expected v_cmp after s_mul_i32:\n{dis}"));
        assert!(
            lines[mul_idx + 1..cmp_idx]
                .iter()
                .any(|l| l.contains("depctr_sa_sdst(0)")),
            "missing s_wait_alu depctr_sa_sdst(0) between s_mul_i32 and v_cmp:\n{dis}"
        );
    }

    #[test]
    fn a_load_sinks_to_its_use_but_not_into_a_loop() {
        let mut func = ir::Function::new(0, 0, 1);
        let [b0, b1, b2] = [(); 3].map(|()| func.new_block());
        let base = ir::Op::UserSgpr { idx: 0, width: 2 };
        let base = func.emit(b0, ir::ValInfo::S2, base);
        let mut load = |offset| {
            let op = ir::Op::Load(
                ir::Addr::Scalar {
                    base,
                    soffset: None,
                }
                .dwords(offset, 4),
            );
            func.emit(b0, ir::ValInfo::S4, op)
        };
        let (looped, after) = (load(0), load(16));
        for (blk, rsrc) in [(b1, looped), (b2, after)] {
            let data = func.emit(blk, ir::ValInfo::V1, ir::Op::Const(0));
            let store = ir::Op::Store(ir::Addr::Buffer { rsrc, voff: None }.dwords(0, 1), data);
            func.emit_void(blk, store);
        }
        func.blocks[b0.0].term = ir::Term::Branch(b1);
        func.blocks[b1.0].term = ir::Term::CondBranchExecZ {
            if_zero: b2,
            if_nonzero: b1,
        };
        opt::optimize(&mut func);
        let loads = |b: ir::BlockId| {
            let dsts = func.blocks[b.0].insts.iter();
            let loads = dsts.filter(|i| i.op.is_constant_load());
            loads.filter_map(|i| i.dst).collect::<Vec<_>>()
        };
        assert_eq!(
            [loads(b0), loads(b1), loads(b2)],
            [vec![looped], vec![], vec![after]]
        );
    }

    #[test]
    fn uniform_readonly_loads_use_scalar_memory() {
        let spv = compile_glsl(
            r#"
            #version 450
            #extension GL_EXT_buffer_reference : require
            #extension GL_EXT_shader_explicit_arithmetic_types_int64 : require
            layout(local_size_x = 32) in;
            layout(set = 0, binding = 0) uniform U { uint a; vec3 v; } ubo;
            layout(set = 0, binding = 1) readonly buffer R { uint r[]; };
            layout(set = 0, binding = 2) writeonly buffer W { uint w[]; };
            layout(buffer_reference, std430, buffer_reference_align = 4) readonly buffer B { uint b[]; };
            layout(push_constant) uniform PC { uint64_t ptr; uint idx; } pc;
            void main() {
                const uint tbl[4] = uint[](10u, 20u, 30u, 40u);
                B ref = B(pc.ptr);
                vec3 v = ubo.v;
                uint s = ubo.a + floatBitsToUint(v.x + v.y + v.z) + r[pc.idx] + ref.b[pc.idx] + tbl[pc.idx];
                w[gl_LocalInvocationID.x] = s;
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(3, 12),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        assert!(
            dis.contains("s_buffer_load_b32"),
            "expected s_buffer_load_b32:\n{dis}"
        );
        assert!(
            dis.contains("s_buffer_load_b96"),
            "expected s_buffer_load_b96:\n{dis}"
        );
        assert!(
            !dis.contains("\tbuffer_load_"),
            "unexpected vector buffer load:\n{dis}"
        );
        assert!(
            !dis.contains("\tglobal_load_"),
            "unexpected vector global load:\n{dis}"
        );
    }

    #[test]
    fn writable_and_unaligned_loads_stay_off_scalar_memory() {
        let spv = compile_glsl(
            r#"
            #version 450
            #extension GL_EXT_buffer_reference : require
            #extension GL_EXT_shader_explicit_arithmetic_types_int64 : require
            layout(local_size_x = 32) in;
            layout(set = 0, binding = 0) buffer RW { uint rw[]; };
            layout(buffer_reference, std430, buffer_reference_align = 1) readonly buffer U { uint u; };
            layout(push_constant) uniform PC { uint64_t ptr; } pc;
            void main() {
                rw[gl_LocalInvocationID.x] = U(pc.ptr).u + rw[0];
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(1, 8),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        assert!(
            !dis.contains("s_buffer_load"),
            "writable SSBO must not use SMEM:\n{dis}"
        );
        assert!(
            dis.contains("buffer_load_b32"),
            "expected vector buffer_load_b32:\n{dis}"
        );
        assert!(
            dis.contains("global_load_b32"),
            "align-1 BDA load must not use SMEM:\n{dis}"
        );
    }

    #[test]
    fn loads_and_stores_flow_across_branches_without_draining() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 32) in;
            layout(set = 0, binding = 0) readonly buffer In { uint src[]; };
            layout(set = 0, binding = 1) writeonly buffer Out { uint dst[]; };
            layout(push_constant) uniform PC { uint n; } pc;
            void main() {
                uint i = gl_GlobalInvocationID.x;
                for (uint k = 0u; k < pc.n; k++) {
                    dst[i + k * 32u] = src[i + k * 32u] + k;
                }
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(2, 4),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        let store = dis.find("buffer_store_b32").unwrap();
        let branch = store + dis[store..].find("s_cbranch").unwrap();
        assert!(
            !dis[store..branch].contains("s_wait_storecnt"),
            "store at end of loop drained before back-edge branch:\n{dis}"
        );
    }

    #[test]
    fn small_muls_and_shifted_adds_use_lshl_add_and_global_stores_widen() {
        let spv = compile_glsl(
            r#"
            #version 450
            #extension GL_EXT_buffer_reference : require
            #extension GL_EXT_shader_explicit_arithmetic_types_int64 : require
            layout(local_size_x = 32) in;
            layout(buffer_reference, std430, buffer_reference_align = 4) buffer Out { uint dst[]; };
            layout(push_constant) uniform PC { uint64_t ptr; } pc;
            void main() {
                uint i = gl_GlobalInvocationID.x;
                uint j = gl_LocalInvocationID.x;
                uint a = i * 5u;
                uint b = (i << 3u) + j;
                Out o = Out(pc.ptr);
                uint base = i * 4u;
                o.dst[base + 0u] = a;
                o.dst[base + 1u] = b;
                o.dst[base + 2u] = a + 1u;
                o.dst[base + 3u] = b + 2u;
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(0, 8),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        assert!(
            dis.contains("v_lshl_add_u32"),
            "expected v_lshl_add_u32:\n{dis}"
        );
        assert!(
            !dis.contains("v_mul_lo_u32"),
            "unexpected v_mul_lo_u32:\n{dis}"
        );
        assert!(
            dis.contains("global_store_b128"),
            "expected global_store_b128 widen:\n{dis}"
        );
    }

    #[test]
    fn half_unpack_fuses_into_v_fma_mix_f32() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 32) in;
            layout(set = 0, binding = 0) readonly buffer In { uint pk[]; };
            layout(set = 0, binding = 1) writeonly buffer Out { float dst[]; };
            void main() {
                uint i = gl_GlobalInvocationID.x;
                vec2 a = unpackHalf2x16(pk[2u * i]);
                vec2 b = unpackHalf2x16(pk[2u * i + 1u]);
                float acc = fma(a.x, b.x, 0.0);
                acc = fma(a.y, b.y, acc);
                dst[i] = acc + a.y;
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(2, 0),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        assert!(
            dis.contains("v_fma_mix_f32"),
            "expected v_fma_mix_f32:\n{dis}"
        );
        assert!(
            !dis.contains("v_cvt_f32_f16"),
            "unexpected unfused v_cvt_f32_f16:\n{dis}"
        );
    }

    #[test]
    fn narrow_loads_widen_across_global_buffer_and_lds() {
        let spv = compile_glsl(
            r#"
            #version 450
            #extension GL_EXT_shader_explicit_arithmetic_types_int8 : require
            #extension GL_EXT_shader_explicit_arithmetic_types_float16 : require
            #extension GL_EXT_shader_explicit_arithmetic_types_int64 : require
            #extension GL_EXT_buffer_reference : require
            layout(local_size_x = 32) in;
            layout(buffer_reference, std430, buffer_reference_align = 1) readonly buffer Bytes { uint8_t b[]; };
            layout(set = 0, binding = 0) readonly buffer Halves { float16_t h[]; };
            layout(set = 0, binding = 1) writeonly buffer Out { uint dst[]; };
            layout(push_constant) uniform PC { uint64_t ptr; } pc;
            shared float16_t smem[64];
            void main() {
                uint i = gl_GlobalInvocationID.x;
                uint li = gl_LocalInvocationID.x;
                Bytes p = Bytes(pc.ptr);
                uint q = uint(p.b[4u * i + 0u])
                       | (uint(p.b[4u * i + 1u]) << 8u)
                       | (uint(p.b[4u * i + 2u]) << 16u)
                       | (uint(p.b[4u * i + 3u]) << 24u);
                float acc = fma(float(h[4u * i + 0u]), float(h[4u * i + 1u]), 0.0);
                acc = fma(float(h[4u * i + 2u]), float(h[4u * i + 3u]), acc);
                smem[2u * li + 0u] = float16_t(acc);
                smem[2u * li + 1u] = float16_t(acc + 1.0);
                barrier();
                float s = float(smem[2u * li + 0u]) + float(smem[2u * li + 1u]);
                dst[i] = q ^ floatBitsToUint(s);
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(2, 8),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        assert!(
            dis.contains("global_load_b32") && !dis.contains("global_load_u8"),
            "expected widened global_load_b32 for 4 bytes:\n{dis}"
        );
        assert!(
            dis.contains("buffer_load_b64") && !dis.contains("buffer_load_u16"),
            "expected widened buffer_load_b64 for 4 halves:\n{dis}"
        );
        assert!(
            dis.contains("ds_load_b32") && !dis.contains("ds_load_u16"),
            "expected widened ds_load_b32 for 2 LDS halves:\n{dis}"
        );
        assert!(
            !dis.contains("v_cvt_f32_f16") && dis.contains("v_fma_mix_f32"),
            "expected widened halves to fuse straight into v_fma_mix_f32:\n{dis}"
        );
    }

    #[test]
    fn integer_valu_chains_fuse_into_vop3_and_u24_ops() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 32) in;
            layout(set = 0, binding = 0) readonly buffer In { uint src[]; };
            layout(set = 0, binding = 1) writeonly buffer Out { uint dst[]; };
            void main() {
                uint i = gl_GlobalInvocationID.x;
                uint li = gl_LocalInvocationID.x;
                uint a = src[3u * i + 0u];
                uint b = src[3u * i + 1u];
                uint c = src[3u * i + 2u];
                uint t0 = (a + b) + c;
                uint t1 = (a << (b & 7u)) | c;
                uint t2 = (a & b) | c;
                uint t3 = a | b | c;
                uint t4 = (a + c) << (b & 7u);
                uint t5 = (li * 13u) + c;
                uint t6 = (a & 0xffu) * (b & 0xffu);
                dst[i] = t0 ^ t1 ^ t2 ^ t3 ^ t4 ^ t5 ^ t6;
            }
            "#,
        );
        let sh = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(2, 0),
            WaveSize::W32,
        )
        .unwrap();
        let dis = disassemble_gfx12(&sh.code[..sh.exec_size / 4]);
        for mnem in [
            "buffer_load_b96",
            "v_add3_u32",
            "v_lshl_or_b32",
            "v_and_or_b32",
            "v_or3_b32",
            "v_add_lshl_u32",
            "v_mad_u32_u24",
            "v_mul_u32_u24",
        ] {
            assert!(dis.contains(mnem), "expected {mnem}:\n{dis}");
        }
        assert!(
            !dis.contains("v_mul_lo_u32"),
            "unexpected quarter-rate v_mul_lo_u32:\n{dis}"
        );
    }

    #[test]
    fn scalar_phi_accepts_zero_lane_skip_predecessor() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 32) in;
            layout(set = 0, binding = 0) buffer Out { uint dst[]; };
            layout(push_constant) uniform P { uint n; uint mode; };
            void main() {
                uint lid = gl_LocalInvocationID.x;
                uint acc = 0u;
                for (uint k = 0u; k < n; ) {
                    uint step;
                    if (mode != 0u) {
                        acc += k + lid;
                        step = 4u;
                    } else {
                        if (k + lid >= n) break;
                        acc += dst[k + lid];
                        step = 1u;
                    }
                    k += step;
                }
                dst[lid] = acc;
            }
            "#,
        );
        let opt_in = scratch("in.spv");
        let opt_out = scratch("out.spv");
        let bytes: Vec<u8> = spv.iter().flat_map(|w| w.to_le_bytes()).collect();
        std::fs::write(&opt_in, &bytes).unwrap();
        run(Command::new("spirv-opt")
            .args(["-O", "-o"])
            .arg(&opt_out)
            .arg(&opt_in));
        let opt_spv = words(&std::fs::read(&opt_out).unwrap());
        std::fs::remove_file(&opt_in).unwrap();
        std::fs::remove_file(&opt_out).unwrap();
        let _ = compile_compute(
            &opt_spv,
            "main",
            &Spec::default(),
            &ssbo_layout(1, 8),
            WaveSize::W32,
        )
        .unwrap();
    }

    #[test]
    fn a_scalar_made_in_skipped_code_is_read_past_it() {
        let spv = compile_glsl(
            r#"
            #version 450
            layout(local_size_x = 32) in;
            layout(set = 0, binding = 0) buffer Out { uint dst[]; };
            layout(push_constant) uniform P { uint n; uint step; };
            void main() {
                uint lid = gl_LocalInvocationID.x;
                uint k = gl_WorkGroupID.x;
                do {
                    uint i = k * 32u + lid;
                    if (i >= n) return;
                    dst[i] = i;
                    k += step;
                } while (k * 32u < n);
            }
            "#,
        );
        let _ = compile_compute(
            &spv,
            "main",
            &Spec::default(),
            &ssbo_layout(1, 8),
            WaveSize::W32,
        )
        .unwrap();
    }
}
