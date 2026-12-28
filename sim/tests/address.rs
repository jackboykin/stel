//! Memory a shader reaches by address, as rustingstrata reaches all of
//! its buffers. Rebuild `address/*.spv` with
//! which is `coherent.spv` as shaderc builds it for rustingstrata, under
//! the Vulkan memory model, with `spirv-as --target-env vulkan1.2`.

use stel_compiler::gfx12::decode::{Op, insts};
use stel_compiler::lower::lower_compute;
use stel_compiler::spirv::SpvModule;
use stel_compiler::{ComputeShader, PipelineLayoutDesc, WaveSize, compile_compute, ir};
use stel_sim::{Buffer, Dispatch, run_compute};

const LANES: usize = 64;

fn words(bytes: &[u8]) -> Vec<u32> {
    let words = bytes.as_chunks::<4>().0.iter();
    words.map(|c| u32::from_le_bytes(*c)).collect()
}

fn layout() -> PipelineLayoutDesc {
    PipelineLayoutDesc {
        sets: vec![],
        push_bytes: 16,
    }
}

fn module(name: &str) -> Vec<u32> {
    let path = format!("{}/tests/address/{name}.spv", env!("CARGO_MANIFEST_DIR"));
    words(&std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}")))
}

fn compiled(name: &str) -> ComputeShader {
    compile_compute(
        &module(name),
        "main",
        &Default::default(),
        &layout(),
        WaveSize::W32,
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn ops(sh: &ComputeShader) -> Vec<Op> {
    let each = insts(&sh.code[..sh.exec_size / 4]);
    let each = each.map(|i| i.unwrap_or_else(|e| panic!("{e}")));
    each.map(|(_, i)| i.op).collect()
}

/// The words `tests/address/{name}.spv` leaves of `mem`, which it is handed
/// the address of in its first two push words and `op` in the third.
fn run(name: &str, mem: &[u32], op: u32) -> Vec<u32> {
    run_at(name, mem, |at| [at, u64::from(op)])
}

fn run_at(name: &str, mem: &[u32], push: impl Fn(u64) -> [u64; 2]) -> Vec<u32> {
    let sh = compiled(name);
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
    let [at, word] = push(d.addresses()[0]);
    d.push = vec![at as u32, (at >> 32) as u32, word as u32, 0];
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    words(&out.buffers[0])
}

#[test]
fn atomics_on_memory_reached_by_address() {
    let cell = |i: u32| i * 0x0101_0101 + (i & 1);
    let swapped = |i: u32| cell(i) == i * 0x0101_0101;
    let input = |i: u32| i.wrapping_mul(0x9e37_79b1).rotate_left(i) ^ 0x8000_0000 >> (i & 3);
    let applied = |op: u32, a: u32, b: u32| match op {
        0 => a.wrapping_add(b),
        1 => a.min(b),
        2 => a.max(b),
        3 => a & b,
        4 => a | b,
        5 => a ^ b,
        6 | 7 => b,
        8 => (a as i32).min(b as i32) as u32,
        _ => (a as i32).max(b as i32) as u32,
    };
    for op in 0..10 {
        let lanes = 0..LANES as u32;
        let mut mem: Vec<u32> = lanes.clone().map(input).collect();
        mem.extend([0xeeee_eeee; LANES]);
        mem.extend(lanes.clone().map(cell));
        mem.extend(lanes.clone().map(cell));
        mem.extend([0, 0]);
        let out = run("atomic", &mem, op);
        let (a, rest) = out.split_at(LANES);
        let (o, rest) = rest.split_at(LANES);
        let (w, rest) = rest.split_at(LANES);
        let (s, rest) = rest.split_at(LANES);
        assert_eq!(a, &mem[..LANES], "op {op} input");
        for i in lanes {
            let (x, k) = (input(i), i as usize);
            assert_eq!(o[k], cell(i), "op {op} lane {i} held");
            let new = match op {
                7 if !swapped(i) => cell(i),
                _ => applied(op, cell(i), x),
            };
            let (w_new, s_new) = if op < 8 {
                (new, cell(i))
            } else {
                (cell(i), new)
            };
            assert_eq!((w[k], s[k]), (w_new, s_new), "op {op} lane {i} left");
        }
        let top = (0..LANES as u32).map(input).max();
        assert_eq!(rest, [LANES as u32, top.unwrap_or(0)], "op {op} shared");
    }
}

#[test]
fn an_index_past_a_low_word_carries() {
    let mem: Vec<u32> = (0..128u32).map(|i| i.wrapping_mul(0x9e37_79b1)).collect();
    let out = run_at("carry", &mem, |at| {
        let d = (at & 0xffff_ffff) + 16;
        [at - d, d]
    });
    for i in 0..LANES {
        assert_eq!(
            out[64 + i],
            mem[i].wrapping_mul(3).wrapping_add(1),
            "lane {i}"
        );
    }
}

#[test]
fn a_sum_of_longs_a_lane_holds_carries() {
    let a = |i: u64| match i % 2 {
        0 => i,
        _ => i.wrapping_mul(0x9e37_79b9_7f4a_7c15),
    };
    let b = |i: u64| (4 * i).wrapping_sub(a(i));
    let dwords = |x: u64| [x as u32, (x >> 32) as u32];
    let mut mem: Vec<u32> = (0..256u32).map(|i| i.wrapping_mul(0x9e37_79b1)).collect();
    mem.extend((0..LANES as u64).flat_map(|i| dwords(a(i))));
    mem.extend((0..LANES as u64).flat_map(|i| dwords(b(i))));
    mem.extend([0; LANES]);
    let out = run_at("sum", &mem, |at| {
        let d = (at & 0xffff_ffff) + 16;
        [at - d, d]
    });
    for i in 0..LANES {
        assert_eq!(
            out[512 + i],
            mem[i].wrapping_mul(3).wrapping_add(1),
            "lane {i}"
        );
    }
    let ops = ops(&compiled("sum"));
    let carried = |op| ops.iter().filter(|&&o| o == op).count();
    assert_eq!(carried(Op::VAddCoU32), carried(Op::VAddCoCiU32));
    assert_ne!(carried(Op::VAddCoCiU32), 0, "{ops:?}");
}

#[test]
fn a_pointer_plus_constants_is_the_cards_sum() {
    let mem: Vec<u32> = (0..320u32)
        .map(|i| i.wrapping_mul(0x9e37_79b1) ^ i << 7)
        .collect();
    let out = run_at("quad", &mem, |at| {
        let d = (at & 0xffff_ffff) + 16;
        [at - d, d]
    });
    let mix =
        |q: &[u32], m: [u32; 4]| (q.iter().zip(m)).fold(0, |a, (&x, k)| a ^ x.wrapping_mul(k));
    for i in 0..LANES {
        let backwards: Vec<u32> = mem[..4].iter().rev().copied().collect();
        let want = mix(&mem[4 * i..4 * i + 4], [1, 3, 5, 7])
            .wrapping_add(mix(&backwards, [1, 11, 13, 17]));
        assert_eq!(out[256 + i], want, "lane {i}");
    }
    let carries: Vec<Op> = (ops(&compiled("quad")).into_iter())
        .filter(|op| matches!(op, Op::VCmpLtU32 | Op::SCmpLtU32))
        .collect();
    assert!(carries.is_empty(), "{carries:?}");
}

#[test]
fn four_words_in_a_row_are_one_load() {
    let ops = ops(&compiled("quad"));
    let loads: Vec<&Op> = ops
        .iter()
        .filter(|op| op.name().starts_with("global_load"))
        .collect();
    assert_eq!(loads, [&Op::GlobalLoadB128; 2], "{loads:?}");
}

/// A matrix in rows, each row a stride of 16 bytes, as its member says.
#[test]
fn a_matrix_by_address_is_laid_as_its_member_says() {
    let mem: Vec<u32> = (0..320u32)
        .map(|i| i.wrapping_mul(0x9e37_79b1) >> 9)
        .collect();
    let out = run_at("laid", &mem, |at| [at, 0]);
    for i in 0..LANES {
        let (column, row) = (i & 1, (i >> 1) % 3);
        let want = mem[row * 4 + column].wrapping_add(mem[12]);
        assert_eq!(out[256 + i], want, "lane {i}");
    }
}

/// The same, its address copied on the way to the load (`laid.spv` with an
/// `OpCopyObject` put in by hand): what an address passed goes where it goes.
#[test]
fn a_copied_address_is_laid_as_its_member_says() {
    let mem: Vec<u32> = (0..320u32)
        .map(|i| i.wrapping_mul(0x9e37_79b1) >> 9)
        .collect();
    let out = run_at("laid_copied", &mem, |at| [at, 0]);
    for i in 0..LANES {
        let (column, row) = (i & 1, (i >> 1) % 3);
        let want = mem[row * 4 + column].wrapping_add(mem[12]);
        assert_eq!(out[256 + i], want, "lane {i}");
    }
}

#[test]
fn a_word_written_is_read_after() {
    let mem: Vec<u32> = (0..320u32).map(|i| i.wrapping_mul(0x9e37_79b1)).collect();
    let out = run_at("stored", &mem, |at| [at, 0]);
    for i in 0..LANES {
        let a = mem[2 * i];
        assert_eq!(
            out[256 + i],
            a.wrapping_mul(3).wrapping_add(1) ^ a,
            "lane {i}"
        );
    }
}

#[test]
fn a_bound_every_lane_reads_at_one_address_is_one_bound() {
    let mut mem: Vec<u32> = (0..128u32).map(|i| i.wrapping_mul(0x9e37_79b1)).collect();
    mem[0] = 5;
    let out = run_at("bound", &mem, |at| [at, 0]);
    for i in 0..LANES {
        let want = (1..6).fold(i as u32, |acc, k| acc.wrapping_mul(31).wrapping_add(mem[k]));
        assert_eq!(out[64 + i], want, "lane {i}");
    }
    let spv = SpvModule::parse(&module("bound"), &Default::default(), WaveSize::W32).unwrap();
    let lowered = lower_compute(&spv, "main", &layout(), 0).unwrap();
    let mut terms = lowered.func.blocks.iter().map(|b| &b.term);
    assert!(terms.all(|t| !matches!(t, ir::Term::CondBranchExecZ { .. })));
}

#[test]
fn hoisted_loads_fit_in_a_lane() {
    let mem: Vec<u32> = (0..16384 + 64u32)
        .map(|i| i.wrapping_mul(0x9e37_79b1) ^ i >> 3)
        .collect();
    for name in ["flight", "flight_o"] {
        let out = run_at(name, &mem, |at| [at, 0]);
        for i in 0..LANES {
            let quad = |k: usize| &mem[4 * (k * 64 + i)..4 * (k * 64 + i) + 4];
            let mixed = |acc: u32, q: &[u32]| {
                acc.wrapping_mul(31)
                    .wrapping_add((q[0] ^ q[1]).wrapping_add(q[2].wrapping_mul(q[3])))
            };
            let want = (0..64).fold(0, |acc, k| mixed(acc, quad(k)));
            assert_eq!(out[16384 + i], want, "{name} lane {i}");
        }
    }
}

#[test]
fn a_coherent_block_by_address_is_reached_coherently() {
    for name in ["coherent", "coherent_vulkan"] {
        let spv = SpvModule::parse(&module(name), &Default::default(), WaveSize::W32).unwrap();
        let lowered = lower_compute(&spv, "main", &layout(), 0).unwrap();
        let insts = lowered.func.blocks.iter().flat_map(|b| &b.insts);
        let global = |a: ir::Access| matches!(a.at, ir::Addr::Global { .. });
        let mut reached: Vec<(&str, bool)> = insts
            .filter_map(|inst| match inst.op {
                ir::Op::Load(a) if global(a) => Some(("load", a.coherent)),
                ir::Op::Store(a, _) if global(a) => Some(("store", a.coherent)),
                _ => None,
            })
            .collect();
        reached.sort_unstable();
        let wanted = [
            ("load", false),
            ("load", true),
            ("load", true),
            ("store", false),
            ("store", true),
            ("store", true),
        ];
        assert_eq!(reached, wanted, "{name}");

        let answer = |i: u32| i.wrapping_mul(0x9e37_79b1) | 1;
        let seq = 7;
        let mut mem: Vec<u32> = (0..LANES as u32).map(answer).collect();
        mem.extend([0; 2 * LANES + 1]);
        let out = run(name, &mem, seq);
        for i in 0..LANES as u32 {
            let k = i as usize;
            assert_eq!(
                out[LANES + k],
                answer(i),
                "{name}: lane {i} took its answer"
            );
            assert_eq!(out[2 * LANES + k], answer(i) + 1, "{name}: lane {i} aside");
        }
        assert_eq!(out[3 * LANES], seq, "{name}");
    }
}
