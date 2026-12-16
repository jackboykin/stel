//! Register caps change where values wait, never what a shader writes:
//! every compute shader here runs capped and uncapped, at both wave sizes,
//! with bit-identical output.

use std::path::PathBuf;

use stel_compiler::{
    BindingDesc, BindingKind, ComputeShader, PipelineLayoutDesc, Regs, SetLayoutDesc, Spec,
    SpecEntry, WaveSize, compile_compute,
};
use stel_core::gc::v12_0_rsrc::{ImageView, border_swizzle};
use stel_core::gc::v12_0_surface::Tiling;
use stel_core::gc::{v12_0_regs as r, v12_0_rsrc_defs as d};
use stel_sim::{Buffer, Dispatch, Image, Output, run_compute};

const LANES: usize = 64;

/// Tight enough to force scalar defragmentation, row slots and scratch,
/// while still fitting launch registers and wide operands (WMMA accumulators).
const CAPS_W32: [Regs; 2] = [
    Regs {
        sgprs: 16,
        vgprs: 256,
    },
    Regs {
        sgprs: 16,
        vgprs: 32,
    },
];

/// Wave64 lane masks are 2 SGPRs and unspillable; `flow/long` holds 8 of
/// them under the 32-VGPR cap, so wave64 takes 20 SGPRs.
const CAPS_W64: [Regs; 2] = [
    Regs {
        sgprs: 16,
        vgprs: 256,
    },
    Regs {
        sgprs: 20,
        vgprs: 32,
    },
];

fn caps_for(wave: WaveSize) -> &'static [Regs] {
    match wave {
        WaveSize::W32 => &CAPS_W32,
        WaveSize::W64 => &CAPS_W64,
    }
}

fn load_words(rel: &str) -> Vec<u32> {
    let path = format!("{}/tests/{rel}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect()
}

fn spv_in(dir: &str) -> Vec<String> {
    let root = PathBuf::from(format!("{}/tests/{dir}", env!("CARGO_MANIFEST_DIR")));
    let mut names: Vec<String> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("{}: {e}", root.display()))
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.ends_with(".spv").then(|| format!("{dir}/{name}"))
        })
        .collect();
    names.sort();
    names
}

fn compile_with(
    rel: &str,
    words: &[u32],
    spec: &Spec,
    layout: &PipelineLayoutDesc,
    wave: WaveSize,
    regs: Regs,
) -> ComputeShader {
    let spec = Spec { regs, ..*spec };
    compile_compute(words, "main", &spec, layout, wave)
        .unwrap_or_else(|e| panic!("{rel} at {wave:?} regs {regs:?}: {e}"))
}

fn run_checked(sh: &ComputeShader, dispatch: &Dispatch, label: &str) -> Output {
    run_compute(sh, dispatch).unwrap_or_else(|e| panic!("{label}: {e:?}"))
}

struct CappedRun {
    regs: Regs,
    sh: ComputeShader,
    out: Output,
}

fn join<T>(handle: std::thread::ScopedJoinHandle<'_, T>) -> T {
    handle
        .join()
        .unwrap_or_else(|p| std::panic::resume_unwind(p))
}

fn diff_shader(
    rel: &str,
    spec: &Spec,
    layout: &PipelineLayoutDesc,
    dispatch: &Dispatch,
    wave: WaveSize,
    caps: &[Regs],
) -> bool {
    let words = load_words(rel);
    let run_one = |regs: Regs, tag: &str| {
        let sh = compile_with(rel, &words, spec, layout, wave, regs);
        let out = run_checked(&sh, dispatch, &format!("{rel} {wave:?} {tag}"));
        (sh, out)
    };
    let ((base_sh, base_out), capped): ((ComputeShader, Output), Vec<CappedRun>) =
        std::thread::scope(|s| {
            let base = s.spawn(|| run_one(Regs::default(), "uncapped"));
            let jobs: Vec<_> = caps
                .iter()
                .map(|&regs| {
                    s.spawn(move || {
                        let (sh, out) = run_one(regs, &format!("{regs:?}"));
                        CappedRun { regs, sh, out }
                    })
                })
                .collect();
            (join(base), jobs.into_iter().map(join).collect())
        });
    let mut exercised = false;
    for CappedRun {
        regs,
        sh: cap_sh,
        out: cap_out,
    } in capped
    {
        exercised |= cap_sh.scratch_bytes_per_wave > base_sh.scratch_bytes_per_wave
            || cap_sh.code != base_sh.code
            || cap_sh.num_sgprs != base_sh.num_sgprs
            || cap_sh.num_vgprs != base_sh.num_vgprs;
        let label = format!("{rel} {wave:?} {regs:?}");
        if base_out.undefined.is_empty() {
            assert!(
                cap_out.undefined.is_empty(),
                "{label}: introduced undefined reads {:?}",
                cap_out.undefined
            );
        }
        assert_eq!(
            cap_out.buffers, base_out.buffers,
            "{label}: buffer output differs from uncapped"
        );
        assert_eq!(
            cap_out.images, base_out.images,
            "{label}: image output differs from uncapped"
        );
    }
    exercised
}

fn flow_inputs() -> Vec<u32> {
    let mut s = 0x5eed_u64;
    (0..LANES)
        .map(|_| {
            s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (s ^ (s >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            (z ^ (z >> 29)) as u32
        })
        .collect()
}

fn run_flow_half(wave: WaveSize, odd: bool) {
    let b = |binding| BindingDesc {
        binding,
        kind: BindingKind::SingleSlot,
        count: 1,
    };
    let layout = PipelineLayoutDesc {
        sets: vec![SetLayoutDesc {
            bindings: vec![b(0), b(1)],
        }],
        push_bytes: 8,
    };
    let spec_data = 1u32.to_le_bytes();
    let entries = [SpecEntry {
        id: 0,
        offset: 0,
        size: 4,
    }];
    let spec = Spec {
        entries: &entries,
        data: &spec_data,
        ..Spec::default()
    };
    let input_bytes: Vec<u8> = flow_inputs()
        .into_iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let dispatch = Dispatch {
        groups: [1, 1, 1],
        buffers: vec![
            Buffer {
                set: 0,
                binding: 0,
                element: 0,
                data: input_bytes,
            },
            Buffer {
                set: 0,
                binding: 1,
                element: 0,
                data: vec![0xee; 2 * LANES * 4],
            },
        ],
        images: vec![],
        push: vec![1, 3],
        max_steps: 1 << 20,
    };
    let shaders: Vec<String> = spv_in("flow")
        .into_iter()
        .enumerate()
        .filter_map(|(i, rel)| ((i & 1 == 1) == odd).then_some(rel))
        .collect();
    let caps = caps_for(wave);
    let exercised: Vec<bool> = std::thread::scope(|s| {
        let spec_ref = &spec;
        let layout_ref = &layout;
        let dispatch_ref = &dispatch;
        let jobs: Vec<_> = shaders
            .iter()
            .map(|rel| {
                s.spawn(move || diff_shader(rel, spec_ref, layout_ref, dispatch_ref, wave, caps))
            })
            .collect();
        jobs.into_iter().map(join).collect()
    });
    assert!(
        exercised.iter().any(|&e| e),
        "flow {wave:?}: caps exercised no spilling or re-allocation"
    );
}

#[test]
fn flow_even_matches_uncapped_under_caps_w32() {
    run_flow_half(WaveSize::W32, false);
}

#[test]
fn flow_odd_matches_uncapped_under_caps_w32() {
    run_flow_half(WaveSize::W32, true);
}

#[test]
fn flow_even_matches_uncapped_under_caps_w64() {
    run_flow_half(WaveSize::W64, false);
}

#[test]
fn flow_odd_matches_uncapped_under_caps_w64() {
    run_flow_half(WaveSize::W64, true);
}

struct CommonCase {
    rel: &'static str,
    slots: usize,
    min_vgprs: u16,
}

fn run_common_cases(cases: &[CommonCase]) {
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
    let entries = [SpecEntry {
        id: 0,
        offset: 0,
        size: 4,
    }];
    let mut exercised = false;
    for wave in WaveSize::BOTH {
        let lane_bytes = wave.lanes().to_le_bytes();
        let spec = Spec {
            entries: &entries,
            data: &lane_bytes,
            ..Spec::default()
        };
        let base_caps = caps_for(wave);
        let results: Vec<bool> = std::thread::scope(|s| {
            let jobs: Vec<_> = cases
                .iter()
                .map(|c| {
                    let (spec, layout) = (&spec, &layout);
                    s.spawn(move || {
                        let d = Dispatch {
                            groups: [1, 1, 1],
                            buffers: vec![Buffer {
                                set: 0,
                                binding: 0,
                                element: 0,
                                data: vec![0xee; c.slots * 4],
                            }],
                            images: vec![],
                            push: vec![],
                            max_steps: 1 << 20,
                        };
                        let caps: Vec<Regs> = base_caps
                            .iter()
                            .map(|&r| Regs {
                                sgprs: r.sgprs,
                                vgprs: r.vgprs.max(c.min_vgprs),
                            })
                            .collect();
                        diff_shader(c.rel, spec, layout, &d, wave, &caps)
                    })
                })
                .collect();
            jobs.into_iter().map(join).collect()
        });
        exercised |= results.into_iter().any(|e| e);
    }
    assert!(
        exercised,
        "common suite: caps exercised no spilling or re-allocation"
    );
}

#[test]
fn subgroup_uniform_and_shared_match_uncapped_under_caps() {
    let case = |rel, slots| CommonCase {
        rel,
        slots,
        min_vgprs: 0,
    };
    let cases = [
        case("subgroup/shuffle.spv", LANES * 9),
        case("subgroup/arith.spv", LANES * 27),
        case("subgroup/ballot.spv", LANES * 33),
        case("subgroup/wide.spv", LANES * 72),
        // With no room for rows this keeps more scalars live than 16 hold.
        CommonCase {
            rel: "subgroup/rows.spv",
            slots: LANES * 5,
            min_vgprs: 64,
        },
        case("subgroup/tail.spv", 88 * 20),
        case("uniform/atomic.spv", LANES),
        case("uniform/atomic_o.spv", LANES),
        case("uniform/kept.spv", LANES),
        case("uniform/kept_o.spv", LANES),
        case("uniform/shared.spv", LANES),
        case("uniform/shared_o.spv", LANES),
        case("uniform/wave.spv", LANES),
        case("shared/narrow.spv", LANES),
        case("shared/vec3.spv", LANES),
        case("launch/ids.spv", LANES),
    ];
    run_common_cases(&cases);
}

#[test]
fn coop_matches_uncapped_under_caps() {
    let case = |rel, slots| CommonCase {
        rel,
        slots,
        min_vgprs: 0,
    };
    let cases = [
        case("coop/rows.spv", 256),
        case("coop/columns.spv", 256),
        case("coop/store.spv", 512),
        case("coop/array.spv", 512),
        case("coop/halves.spv", 512),
        case("coop/scaled.spv", 256),
        case("coop/bytes.spv", 256),
        case("coop/store8.spv", 128),
        case("coop/filled8.spv", 256),
    ];
    run_common_cases(&cases);
}

struct AddrCase {
    rel: &'static str,
    words: usize,
    offset_push: bool,
}

#[test]
fn address_push_and_texel_match_uncapped_under_caps() {
    let addr_layout = PipelineLayoutDesc {
        sets: vec![],
        push_bytes: 16,
    };
    let spec = Spec::default();
    let addr_cases = [
        AddrCase {
            rel: "address/atomic.spv",
            words: LANES * 4 + 2,
            offset_push: false,
        },
        AddrCase {
            rel: "address/bound.spv",
            words: 128,
            offset_push: false,
        },
        AddrCase {
            rel: "address/carry.spv",
            words: 128,
            offset_push: true,
        },
        AddrCase {
            rel: "address/coherent.spv",
            words: 320,
            offset_push: false,
        },
        AddrCase {
            rel: "address/coherent_vulkan.spv",
            words: 320,
            offset_push: false,
        },
        AddrCase {
            rel: "address/flight.spv",
            words: 16384 + 64,
            offset_push: false,
        },
        AddrCase {
            rel: "address/flight_o.spv",
            words: 16384 + 64,
            offset_push: false,
        },
        AddrCase {
            rel: "address/laid.spv",
            words: 320,
            offset_push: false,
        },
        AddrCase {
            rel: "address/laid_copied.spv",
            words: 320,
            offset_push: false,
        },
        AddrCase {
            rel: "address/quad.spv",
            words: 320,
            offset_push: true,
        },
        AddrCase {
            rel: "address/stored.spv",
            words: 320,
            offset_push: false,
        },
        AddrCase {
            rel: "address/sum.spv",
            words: 512 + LANES,
            offset_push: true,
        },
    ];
    let mut exercised = false;
    for wave in WaveSize::BOTH {
        let caps = caps_for(wave);
        for c in &addr_cases {
            let rel = c.rel;
            let words_len = c.words;
            let offset_push = c.offset_push;
            let mut mem: Vec<u32> = if rel == "address/sum.spv" {
                let a = |i: u64| i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let b = |i: u64| (4 * i).wrapping_sub(a(i));
                let dwords = |x: u64| [x as u32, (x >> 32) as u32];
                let mut m: Vec<u32> = (0..256u32).map(|i| i.wrapping_mul(0x9e37_79b1)).collect();
                m.extend((0..LANES as u64).flat_map(|i| dwords(a(i))));
                m.extend((0..LANES as u64).flat_map(|i| dwords(b(i))));
                m.extend([0; LANES]);
                m
            } else {
                (0..words_len as u32)
                    .map(|i| i.wrapping_mul(0x9e37_79b1))
                    .collect()
            };
            if rel == "address/bound.spv" {
                mem[0] = 5;
            }
            let mut d = Dispatch {
                groups: [1, 1, 1],
                buffers: vec![Buffer {
                    set: 0,
                    binding: 0,
                    element: 0,
                    data: mem.iter().flat_map(|w| w.to_le_bytes()).collect(),
                }],
                images: vec![],
                push: vec![],
                max_steps: 1 << 20,
            };
            let at = d.addresses()[0];
            let [lo, hi] = if offset_push {
                let delta = (at & 0xffff_ffff) + 16;
                [at - delta, delta]
            } else {
                [at, 0]
            };
            d.push = vec![lo as u32, (lo >> 32) as u32, hi as u32, 0];
            exercised |= diff_shader(rel, &spec, &addr_layout, &d, wave, caps);
        }

        // 88 bytes of push constants, past the inline limit.
        let push_layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![BindingDesc {
                    binding: 0,
                    kind: BindingKind::SingleSlot,
                    count: 1,
                }],
            }],
            push_bytes: 88,
        };
        let push_d = Dispatch {
            groups: [1, 1, 1],
            buffers: vec![Buffer {
                set: 0,
                binding: 0,
                element: 0,
                data: vec![0xee; LANES * 12],
            }],
            images: vec![],
            push: (0..22u32).map(|k| 0x100 * (k + 1) + k).collect(),
            max_steps: 1 << 20,
        };
        exercised |= diff_shader("push/vec3.spv", &spec, &push_layout, &push_d, wave, caps);

        let b = |binding| BindingDesc {
            binding,
            kind: BindingKind::SingleSlot,
            count: 1,
        };
        let texel_layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![b(0), b(1), b(2)],
            }],
            push_bytes: 0,
        };
        let swizzle = [0, 4, 4, 5];
        let mk_img = |binding, format, height: u32, seed: u32| {
            let texels: Vec<u8> = (0..(8 * height))
                .map(|i| i.wrapping_mul(0x9e37_79b1) ^ seed)
                .flat_map(|w| w.to_le_bytes())
                .collect();
            Image {
                set: 0,
                binding,
                element: 0,
                view: ImageView {
                    va: 0,
                    tiling: Tiling::Swizzle64K2d,
                    format,
                    swizzle,
                    border_swizzle: border_swizzle(swizzle),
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
                },
                sampler: None,
                texels,
            }
        };
        let texel_d = Dispatch {
            groups: [1, 1, 1],
            buffers: vec![Buffer {
                set: 0,
                binding: 2,
                element: 0,
                data: vec![0xee; LANES * 10 * 4],
            }],
            images: vec![
                mk_img(0, d::GFX11_FORMAT_32_UINT, 9, 0x1111_2222),
                mk_img(1, d::GFX11_FORMAT_32_SINT, 8, 0x3333_4444),
            ],
            push: vec![],
            max_steps: 1 << 16,
        };
        for rel in ["texel/atomics.spv", "texel/atomics_o.spv"] {
            exercised |= diff_shader(rel, &spec, &texel_layout, &texel_d, wave, caps);
        }
    }
    assert!(
        exercised,
        "address/push/texel: caps exercised no spilling or re-allocation"
    );
}
