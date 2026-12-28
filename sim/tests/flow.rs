//! Control flow run end to end: each shader under `tests/flow/` is compiled
//! by stel and run in the simulator, and every lane's result is checked
//! against the same program written in Rust. The shapes are the ones lanes
//! leave a construct by: break, continue, return, switch fallthrough, each
//! uniform and divergent and nested; `*_o.spv` are glslang's `-Os` builds
//! of the same source, which reach the compiler as phis instead of variables.
//! Rebuild them with `glslangValidator -V --target-env vulkan1.0 [-Os]`.
//! `runtime.comp` needs `--target-env vulkan1.2` for the ballot.
//! A `.spv` beside a `.spvasm` is assembled from it by `spirv-as`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use stel_compiler::gfx12::decode::{Op, insts};
use stel_compiler::{
    BindingDesc, BindingKind, ComputeShader, PipelineLayoutDesc, SetLayoutDesc, Spec, SpecEntry,
    WaveSize, compile_compute,
};
use stel_sim::{Buffer, Dispatch, run_compute};

const LANES: usize = 64;

fn layout() -> PipelineLayoutDesc {
    let b = |binding| BindingDesc {
        binding,
        kind: BindingKind::SingleSlot,
        count: 1,
    };
    PipelineLayoutDesc {
        sets: vec![SetLayoutDesc {
            bindings: vec![b(0), b(1)],
        }],
        push_bytes: 8,
    }
}

fn inputs() -> Vec<u32> {
    let mut s = 0x5eed_u64;
    (0..LANES)
        .map(|_| {
            s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (s ^ (s >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            (z ^ (z >> 29)) as u32
        })
        .collect()
}

/// Run `name` and its `-Os` build with push words `push`; `want` gives
/// each lane's expected output from its input.
fn check(name: &str, push: [u32; 2], want: impl Fn(u32) -> u32) {
    run(
        &[format!("{name}.spv"), format!("{name}_o.spv")],
        push,
        want,
    );
}

fn run(builds: &[String], push: [u32; 2], want: impl Fn(u32) -> u32) {
    for spv in builds {
        for (i, (x, got)) in inputs().into_iter().zip(outputs(spv, push)).enumerate() {
            assert_eq!(got, want(x), "{spv} push {push:?} lane {i} input {x:#x}");
        }
    }
}

thread_local! {
    static WAVE: Cell<WaveSize> = const { Cell::new(WaveSize::W32) };
}

fn compile(spv: &str, spec: &Spec, wave: WaveSize) -> ComputeShader {
    let path = format!("{}/tests/flow/{spv}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let words: Vec<u32> = (bytes.as_chunks::<4>().0.iter())
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    compile_compute(&words, "main", spec, &layout(), wave)
        .unwrap_or_else(|e| panic!("{spv} at {wave:?}: {e}"))
}

fn check_at(spv: &str, v: u32, push: [u32; 2], want: impl Fn(usize) -> u32) -> ComputeShader {
    let entries = [SpecEntry {
        id: 0,
        offset: 0,
        size: 4,
    }];
    let spec = Spec {
        entries: &entries,
        data: &v.to_le_bytes(),
        ..Spec::default()
    };
    let sh = compile(spv, &spec, WAVE.get());
    for (i, got) in lanes(&sh, spv, push).into_iter().enumerate().take(LANES) {
        assert_eq!(got, want(i), "{spv} at {v} push {push:?} lane {i}");
    }
    sh
}

fn ops(sh: &ComputeShader) -> Vec<Op> {
    let each = insts(&sh.code[..sh.exec_size / 4]);
    let each = each.map(|i| i.unwrap_or_else(|e| panic!("{e}")));
    each.map(|(_, i)| i.op).collect()
}

fn chooses(sh: &ComputeShader) -> bool {
    ops(sh).iter().any(|op| matches!(op, Op::VCmpEqU32))
}

fn compiled_at(spv: &str, wave: WaveSize) -> Rc<ComputeShader> {
    type Made = HashMap<(String, u32), Rc<ComputeShader>>;
    thread_local!(static MADE: RefCell<Made> = RefCell::default());
    let compile = || Rc::new(compile(spv, &Spec::default(), wave));
    let key = (spv.into(), wave.lanes());
    MADE.with_borrow_mut(|made| made.entry(key).or_insert_with(compile).clone())
}

fn compiled(spv: &str) -> Rc<ComputeShader> {
    compiled_at(spv, WAVE.get())
}

fn outputs(spv: &str, push: [u32; 2]) -> Vec<u32> {
    lanes(&compiled(spv), spv, push)
}

fn lanes(sh: &ComputeShader, spv: &str, push: [u32; 2]) -> Vec<u32> {
    let ia = inputs();
    let d = Dispatch {
        groups: [1, 1, 1],
        buffers: vec![
            Buffer {
                set: 0,
                binding: 0,
                element: 0,
                data: ia.iter().flat_map(|v| v.to_le_bytes()).collect(),
            },
            Buffer {
                set: 0,
                binding: 1,
                element: 0,
                data: vec![0xee; 2 * LANES * 4],
            },
        ],
        images: vec![],
        push: push.to_vec(),
        max_steps: 1 << 20,
    };
    let out = run_compute(sh, &d).unwrap_or_else(|e| panic!("{spv}: {e:?}"));
    let ou = out.buffers[1].as_chunks::<4>().0;
    assert!(
        ou.len() >= ia.len(),
        "{spv}: output holds fewer lanes than went in"
    );
    ou.iter().map(|o| u32::from_le_bytes(*o)).collect()
}

#[test]
fn break_out_of_a_divergent_loop() {
    check("brk", [0, 0], |x| x & 7);
}

#[test]
fn a_uniform_truth_value_chosen_per_lane() {
    for pu0 in [3, 9] {
        run(&["boolsel.spv".into()], [pu0, 0x55], |x| {
            let acc = (0..x & 3).fold(0u32, |a, k| a.wrapping_add(k ^ 0x55));
            let r = if x & 4 != 0 { pu0 < 5 } else { x & 8 != 0 };
            u32::from(r) | acc << 1
        });
    }
}

#[test]
fn truth_values_equal_and_unequal() {
    for [u, v] in [[0, 0], [1, 0], [7, 9]] {
        check("truth", [u, v], |x| {
            let bit = |k: u32| x >> k & 1 != 0;
            let a = bit(0);
            let u = u != 0;
            let v = v != 0;
            let held = bit(2) && bit(3);
            let said = [
                a == bit(1),
                held == a,
                held != bit(4),
                u == v,
                u != v,
                a == u,
            ];
            (0..).zip(said).map(|(k, t)| u32::from(t) << k).sum()
        });
    }
}

#[test]
fn continue_in_a_uniform_loop_with_divergent_skips() {
    check("cont", [0, 0], |x| {
        (0..8u32)
            .filter(|k| (x >> k) & 1 == 0)
            .map(|k| k * k + 1)
            .sum()
    });
}

#[test]
fn more_values_than_fit_twice_carried_past_a_divergent_continue() {
    check("wide", [0, 0], |x| {
        let mut a: Vec<[u32; 4]> = (0..40u32)
            .map(|j| core::array::from_fn(|c| x.wrapping_mul(4 * j + 1 + c as u32)))
            .collect();
        for k in (0..8u32).filter(|k| (x >> k) & 1 == 0) {
            for j in 0..40 {
                let next = a[(j + 1) % 40];
                for c in 0..4 {
                    a[j][c] = a[j][c].wrapping_mul(31).wrapping_add(k ^ (next[c] >> 3));
                }
            }
        }
        a.iter().fold(0u32, |h, v| {
            (h ^ v[0] ^ (v[1] << 1) ^ (v[2] << 2) ^ (v[3] << 3)).wrapping_mul(16_777_619)
        })
    });
}

#[test]
fn inner_break_and_continue_and_outer_continue() {
    check("nest", [0, 0], |x| {
        let mut a = 0u32;
        for j in 0..(x & 3) + 1 {
            let mut k = 0u32;
            loop {
                if k > ((x >> 4) & 7) + j {
                    break;
                }
                if (x >> k) & 1 == 1 {
                    k += 2;
                    continue;
                }
                a = a.wrapping_add(k);
                k += 1;
            }
            if (x >> 8) & (1 << j) != 0 {
                continue;
            }
            a = a.wrapping_mul(3).wrapping_add(j);
        }
        a
    });
}

#[test]
fn uniform_branch_inside_a_divergent_one() {
    for pu0 in [13, 12] {
        check("uniindiv", [pu0, 0], |x| match (x & 1, pu0) {
            (1, 13) => x.wrapping_add(1),
            (1, _) => x.wrapping_mul(2),
            _ => 3,
        });
    }
}

#[test]
fn divergent_if_else_chain_with_values() {
    check("ifelse", [0, 0], |x| match x & 3 {
        1 => x.wrapping_mul(3),
        2 => x.wrapping_add(7),
        _ => 5 ^ x,
    });
}

#[test]
fn return_inside_a_loop_inside_an_if() {
    check("retloop", [0, 0], |x| {
        if x & 2 != 0 { ((x >> 2) & 3) + 100 } else { 5 }
    });
}

#[test]
fn scalar_counter_read_after_a_divergent_break() {
    check("scalarout", [0, 40], |x| {
        (0..16u32).find(|k| k * k > (x & 255)).unwrap_or(16) + 40
    });
}

#[test]
fn a_count_lanes_leave_with_apart_in_a_branch_always_taken() {
    for turns in [1, 5] {
        check("counttaken", [0, turns], |x| {
            (0..turns).fold(x, |v, _| (v & 7).max(1) - 1)
        });
    }
}

#[test]
fn a_value_made_of_a_count_is_kept_by_lanes_that_leave_apart() {
    let ia = inputs();
    for how in 0..4 {
        for spv in ["turnkept.spv", "turnkept_o.spv"] {
            let got = outputs(spv, [how, 0]);
            for (i, (&x, got)) in ia.iter().zip(got).enumerate() {
                let y = (x & 7).max(1) - 1;
                let want = match how {
                    0 => y + 1,
                    1 => y,
                    2 => ia[(y as usize + 3) & 63],
                    _ => y.wrapping_add(x).wrapping_add(i as u32),
                };
                assert_eq!(got, want, "{spv} read as {how}, lane {i}");
            }
        }
    }
}

#[test]
fn uniform_switch_with_fallthrough() {
    for pu0 in [0, 1, 2, 3, 7] {
        check("sw", [pu0, 0], |x| match pu0 {
            0 => x,
            1 | 2 => x.wrapping_add(1).wrapping_mul(5),
            3 => 0,
            _ => 9,
        });
    }
}

#[test]
fn divergent_break_out_of_a_uniform_switch_that_every_lane_takes() {
    check("swbrk", [0, 3], |x| {
        (0..3u32)
            .filter(|k| (x >> k) & 1 == 0 && (x >> (k + 8)) & 1 != 0)
            .map(|k| k * k + 1)
            .sum()
    });
}

#[test]
fn divergent_switch_with_fallthrough() {
    check("divsw", [0, 0], |x| match x & 3 {
        0 => 10,
        1 => x.wrapping_add(3),
        2 => 3,
        _ => 7,
    });
}

#[test]
fn divergent_switch_of_more_cases_than_masks_can_be_held() {
    check("widesw", [0, 0], |x| match x & 255 {
        k @ 0..128 => (x >> 8).wrapping_mul(2 * k + 1) ^ k,
        _ => x.wrapping_add(7),
    });
}

fn swdef(x: u32, sel: u32) -> u32 {
    let a = match sel & 7 {
        1 => 5,
        2 => 11 ^ x,
        3 => x,
        4 => 0,
        _ => (x >> 3) + 5,
    };
    let b = match (sel >> 3) & 7 {
        0 => 2,
        5 => x.wrapping_mul(3).wrapping_add(9),
        6 => 10,
        _ => 1,
    };
    let c = match (sel >> 6) & 3 {
        0 => 4 + (x & 15),
        2 => 6,
        _ => 2 + (x & 15),
    };
    a.wrapping_mul(31)
        .wrapping_add(b.wrapping_mul(17))
        .wrapping_add(c)
}

#[test]
fn divergent_switch_with_its_default_first_between_and_absent() {
    check("swdef", [0, 0], |x| swdef(x, x));
}

#[test]
fn uniform_switch_with_its_default_first_between_and_absent() {
    for pu0 in [0o000, 0o151, 0o262, 0o313, 0o054, 0o125, 0o236, 0o377] {
        check("swdefu", [pu0, 0], |x| swdef(x, pu0));
    }
}

#[test]
fn do_while_with_a_divergent_back_edge() {
    check("dowhile", [0, 0], |x| {
        let (mut k, mut s) = (0u32, 1u32);
        loop {
            s = s.wrapping_mul(3).wrapping_add(k);
            k += 1;
            if k >= x & 7 {
                break s;
            }
        }
    });
}

#[test]
fn return_and_continue_in_one_loop() {
    check("retcont", [0, 0], |x| {
        let mut s = 0u32;
        for k in 0..8u32 {
            if k == x & 15 {
                return s;
            }
            if (x >> k) & 1 != 0 {
                continue;
            }
            s += k;
        }
        s + 1000
    });
}

#[test]
fn a_count_whose_step_is_skipped_once_every_lane_returned() {
    check("retcount", [0, 1], |x| {
        (0..x & 7).fold(x, |s, k| s.wrapping_mul(3).wrapping_add(k))
    });
}

#[test]
fn constant_tables_read_at_running_and_uniform_indices() {
    let big = |k: u32| [k.wrapping_mul(2_654_435_761), k ^ 0xa5a5_a5a5];
    let small = [3, 1, 4, 1];
    let nest = |n: u32| (5 * n + 6, 5 * n + 9);
    check("table", [17, 0], |x| {
        let e = big(x % 300);
        let (ay, b2) = nest(x % 3);
        e[0].wrapping_add(big((x >> 9) % 300)[1].wrapping_mul(3))
            .wrapping_add(big(17)[0] ^ small[(x & 3) as usize])
            .wrapping_add(e[1])
            .wrapping_add(b2 * 100 + ay * 10000)
    });
}

#[test]
fn bit_fields_of_running_counts_taken_and_put() {
    let ones = |n: u32| 1u32.checked_shl(n).map_or(!0, |bit| bit - 1);
    let sext = |v: u32, n: u32| match n {
        0 => 0,
        n => ((v << (32 - n)) as i32 >> (32 - n)) as u32,
    };
    let put = |x: u32, with: u32, o: u32, n: u32| x ^ ((x ^ (with << o)) & (ones(n) << o));
    let (with, at) = (0xdead_beef_u32, 9);
    let lane = Cell::new(0);
    check("fields", [with, at], |x| {
        let n = lane.replace((lane.get() + 1) % LANES as u32) % 33;
        let o = (x >> 8) % (33 - n);
        let field = x.checked_shr(o).unwrap_or(0) & ones(n);
        field
            .wrapping_add(sext(field, n).wrapping_mul(7))
            .wrapping_add(put(x, with, o % 32, n).wrapping_mul(13))
            .wrapping_add(((x >> at) & ones(n % 8)).wrapping_mul(17))
            .wrapping_add(((!x >> at) & ones(n % 8)).wrapping_mul(19))
            .wrapping_add(put(x, with, 5, 9).wrapping_mul(23))
    });
}

#[test]
fn bit_fields_at_running_offsets() {
    let sext = |v: u32, bits: u32| ((v << (32 - bits)) as i32 >> (32 - bits)) as u32;
    let (w, at) = (0xdead_beef_u32, 9);
    check("bits", [w, at], |x| {
        let o = x % 29;
        ((x >> o) & 7)
            .wrapping_add(sext(x >> (o + 1), 3).wrapping_mul(7))
            .wrapping_add(((w >> at) & 31) * 13)
            .wrapping_add(sext(w >> (at + 2), 6).wrapping_mul(17))
            .wrapping_add(x.wrapping_mul(3))
            .wrapping_add(
                ((x & 0xff) as f32 * 0.5 + (x >> 24) as f32)
                    .to_bits()
                    .wrapping_mul(19),
            )
            .wrapping_add(x.reverse_bits().wrapping_mul(23) ^ w.reverse_bits().wrapping_mul(29))
            .wrapping_add(x.count_ones() * 31 + w.count_ones() * 37)
    });
    let ops = ops(&compiled("bits_o.spv"));
    let bytes = ops.iter().filter(|op| {
        matches!(
            op,
            Op::VCvtF32Ubyte0 | Op::VCvtF32Ubyte1 | Op::VCvtF32Ubyte2 | Op::VCvtF32Ubyte3
        )
    });
    assert_eq!(bytes.count(), 2, "a byte converted where it lies");
    assert!(
        ops.contains(&Op::SBrevB32),
        "a uniform word reversed on the scalar unit"
    );
    assert!(
        ops.contains(&Op::SBcnt1I32B32),
        "a uniform word's bits counted on the scalar unit"
    );
}

#[test]
fn regions_live_only_where_defined() {
    let passes = 2;
    check("regions", [0, passes], |x| {
        (0..10).fold(0u32, |s, r| {
            let mut t: [u32; 24] = core::array::from_fn(|j| x >> j);
            for _ in 0..=(x >> r & 3) {
                for n in 0..passes {
                    for (j, v) in (0u32..).zip(&mut t) {
                        *v = v.wrapping_mul(3).wrapping_add(j + n);
                    }
                }
            }
            t.iter().fold(s, |s, &v| s.wrapping_mul(31).wrapping_add(v))
        })
    });
}

#[test]
fn halves_unpacked_and_lowest_set_bits() {
    let lsb = |v: u32| if v == 0 { u32::MAX } else { v.trailing_zeros() };
    let wide = |h: u32| (half(h & 0xffff) as f32).to_bits();
    check("unpack", [0, 9], |x| {
        let y = x & 0xbfff_bfff;
        (wide(y) ^ wide(y >> 16).wrapping_mul(5))
            .wrapping_add(lsb(x >> (x & 31)).wrapping_mul(19))
            .wrapping_add(u32::MAX.wrapping_mul(23))
    });
}

#[test]
fn two_floats_pack_into_a_word_of_halves() {
    check("pack", [0, 0], |x| {
        let low = (x & 0xffff) as f32 * 0.0625 - 1000.0;
        let high = (x >> 16) as f32 * -0.001;
        to_half(low.into()) | to_half(high.into()) << 16
    });
}

#[test]
fn norms_packed_and_unpacked() {
    let field = |v: f32, lo: f32, top: f32, bits: u32| {
        let n = (v.clamp(lo, 1.0) * top).round_ties_even() as i32 as u32;
        n & ((1 << bits) - 1)
    };
    let pack = |f: &[f32], lo: f32, top: f32, bits: u32| {
        (0..)
            .zip(f)
            .fold(0, |w, (k, &v)| w | field(v, lo, top, bits) << (k * bits))
    };
    let raise_lowest = |w: u32, bits: u32| {
        let low = 1 << (bits - 1);
        (0..32).step_by(bits as usize).fold(w, |w, at| {
            if w >> at & ((1 << bits) - 1) == low {
                w + (1 << at)
            } else {
                w
            }
        })
    };
    check("norm", [0, 0], |x| {
        let f = [0, 8, 16, 24].map(|s| ((x >> s & 0xff) as f32 - 100.0) * 0.0078125);
        let packs = pack(&f, 0.0, 255.0, 8)
            ^ pack(&f, -1.0, 127.0, 8).wrapping_mul(3)
            ^ pack(&f[..2], 0.0, 65535.0, 16).wrapping_mul(5)
            ^ pack(&f[2..], -1.0, 32767.0, 16).wrapping_mul(7);
        let (s8, s16) = ((x & !0xff) | 0x80, (x & !0xffff) | 0x8000);
        let trips = x.swap_bytes()
            ^ raise_lowest(s8, 8).wrapping_mul(11)
            ^ x.wrapping_mul(13)
            ^ raise_lowest(s16, 16).rotate_left(16).wrapping_mul(17);
        packs ^ trips.wrapping_mul(19)
    });
}

#[test]
fn unpacked_fields_are_their_quotients_correctly_rounded() {
    let over = |f: f64, top: f64| ((f / top) as f32).max(-1.0).to_bits();
    let fields = |x: u32, bits: u32| (0..32 / bits).map(move |k| x >> (k * bits) << (32 - bits));
    check("exact", [0, 0], |x| {
        let u8 = fields(x, 8).map(|f| over(f64::from(f >> 24), 255.0));
        let s8 = fields(x, 8).map(|f| over(f64::from(f as i32 >> 24), 127.0));
        let u16 = fields(x, 16).map(|f| over(f64::from(f >> 16), 65535.0));
        let s16 = fields(x, 16).map(|f| over(f64::from(f as i32 >> 16), 32767.0));
        let words = u8.chain(s8).chain(u16).chain(s16);
        let primes = [1, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
        words.zip(primes).fold(0, |h, (w, p)| h ^ w.wrapping_mul(p))
    });
    let bytes = ops(&compiled("exact_o.spv")).into_iter().filter(|op| {
        matches!(
            op,
            Op::VCvtF32Ubyte0 | Op::VCvtF32Ubyte1 | Op::VCvtF32Ubyte2 | Op::VCvtF32Ubyte3
        )
    });
    assert_eq!(bytes.count(), 4, "each unorm field converted where it lies");
}

#[test]
fn local_array_written_and_read_by_running_indices() {
    check("localarr", [0, 0], |x| {
        let mut a = [[0u32; 2]; 6];
        for (k, e) in (0u32..).zip(&mut a) {
            *e = [x >> (k * 5), k.wrapping_mul(x)];
        }
        a[(x % 6) as usize][1] = 77;
        (0..x & 7).fold(0u32, |s, k| {
            s.wrapping_mul(31)
                .wrapping_add(a[(x.wrapping_add(k) % 6) as usize][0])
                .wrapping_add(a[(k % 6) as usize][1])
        })
    });
}

#[test]
fn local_grid_written_and_read_by_two_running_indices() {
    check("localgrid", [0, 0], |x| {
        let mut g = [[0u32; 4]; 3];
        for (j, row) in (0u32..).zip(&mut g) {
            for (n, e) in (0u32..).zip(row) {
                *e = j * 4 + n;
                if n <= x & 3 {
                    *e = e.wrapping_add(x >> (j + n));
                }
            }
        }
        g[(x % 3) as usize][((x >> 2) % 4) as usize] = 77;
        g.iter()
            .flatten()
            .fold(0u32, |s, &e| s.wrapping_mul(31).wrapping_add(e))
    });
}

#[test]
fn pointers_made_in_a_loop_lanes_leave_apart_are_used_after_it() {
    // zink's shape: the chains to a push word, a buffer's first word and
    // the lane's own output are made in the loop's header, and only used
    // once every lane has left.
    let first = inputs()[0];
    run(&["chainloop.spv".into()], [0, 40], |x| {
        let s = (0..x & 7).fold(0u32, |s, k| s.wrapping_mul(3).wrapping_add(k));
        s.wrapping_add(40).wrapping_add(first)
    });
}

#[test]
fn calls_lowered_where_they_stand() {
    fn first_over(mut x: u32, limit: u32) -> u32 {
        for k in 0..16u32 {
            if k * k > limit {
                return k.wrapping_add(x);
            }
            if (x >> k) & 1 != 0 {
                continue;
            }
            x = x.wrapping_add(3);
        }
        x ^ 0x55
    }
    fn pick(x: u32) -> u32 {
        let x = match x & 3 {
            0 => return first_over(x, x & 63),
            1 => first_over(x >> 3, 20),
            2 => return 7,
            _ => x,
        };
        x.wrapping_mul(5)
    }
    fn bump(acc: &mut u32, by: u32) -> [u32; 2] {
        if by & 1 != 0 {
            *acc = acc.wrapping_add(by);
            return [by, *acc];
        }
        *acc ^= by;
        [*acc, by]
    }
    for push in [[2, 9], [0, 0]] {
        let scaled = |k: u32| if k > 4 { k * push[0] } else { k + push[1] };
        check("calls", push, |x| {
            let mut acc = pick(x);
            for k in 0..(x & 3) + 1 {
                let pair = bump(&mut acc, x >> (k * 4));
                acc = acc.wrapping_add(pair[0] ^ (pair[1] << 1));
            }
            if x & 16 != 0 {
                acc.wrapping_add(scaled(3) + scaled(6))
            } else {
                acc.wrapping_mul(3)
            }
        });
    }
}

#[test]
fn matrices() {
    type M = Vec<Vec<i64>>;
    let bits = |x: u32, at: u32| ((x >> at) & 3) as i64;
    let mul = |a: &M, b: &M| -> M {
        let col = |bc: &Vec<i64>| {
            (0..a[0].len())
                .map(|r| (0..a.len()).map(|k| a[k][r] * bc[k]).sum())
                .collect()
        };
        b.iter().map(col).collect()
    };
    let transpose = |a: &M| -> M {
        (0..a[0].len())
            .map(|r| a.iter().map(|c| c[r]).collect())
            .collect()
    };
    fn det(a: &M) -> i64 {
        let Some((first, rest)) = a.split_first() else {
            return 1;
        };
        (0..first.len())
            .map(|r| {
                let left = |c: &Vec<i64>| {
                    let mut c = c.clone();
                    c.remove(r);
                    c
                };
                let sign = if r.is_multiple_of(2) { 1 } else { -1 };
                sign * first[r] * det(&rest.iter().map(left).collect())
            })
            .sum()
    }
    let inverse = |a: &M| -> M {
        let n = a.len();
        let cofactor = |c: usize, r: usize| {
            let cols = (0..n).filter(|&k| k != c);
            let rows = |k: usize| (0..n).filter(|&j| j != r).map(move |j| a[k][j]);
            let sign = if (c + r).is_multiple_of(2) { 1 } else { -1 };
            sign * det(&cols.map(|k| rows(k).collect()).collect())
        };
        (0..n)
            .map(|c| (0..n).map(|r| cofactor(r, c)).collect())
            .collect()
    };
    let fold = |h: u32, v: &[i64]| {
        v.iter()
            .fold(h, |h, &s| h.wrapping_mul(31).wrapping_add(s as u32))
    };
    check("mats", [0, 0], |x| {
        let b = |at| bits(x, at);
        let m: M = (0..3)
            .map(|c| (0..3).map(|r| b(c * 6 + r * 2)).collect())
            .collect();
        let v: M = vec![vec![b(18), b(20), b(22)]];
        let n: M = vec![v[0].clone(), m[1].clone()];
        let t = transpose(&n);
        let (tn, nt) = (mul(&t, &n), mul(&n, &t));
        let mv = mul(&m, &v);
        let vm = mul(&transpose(&m), &v);
        let o = mul(&mv, &transpose(&v));
        let o = transpose(&o);
        let l: M = vec![vec![1, b(0), b(2)], vec![0, 1, b(4)], vec![0, 0, 1]];
        let u: M = vec![vec![1, 0, 0], vec![b(6), 1, 0], vec![b(8), b(10), 1]];
        let inv = inverse(&mul(&l, &u));
        let big: M = vec![
            vec![1, 0, 0, 0],
            vec![b(12), 1, 0, 0],
            vec![b(14), b(16), 1, 0],
            vec![b(18), b(20), b(22), 1],
        ];
        let two: M = vec![vec![1, b(24)], vec![b(26), 1 + b(24) * b(26)]];
        let mut h = fold(fold(7, &mv[0]), &vm[0]);
        h = fold(h, &[tn[0][0], tn[0][1], tn[1][1]]);
        for c in 0..3 {
            let sum: Vec<i64> = (0..3).map(|r| m[c][r] * 2 + inv[c][r]).collect();
            h = fold(fold(fold(h, &nt[c]), &o[c]), &sum);
        }
        let dets = [det(&m), det(&mul(&big, &transpose(&big))), det(&two)];
        h = fold(h, &dets);
        h = inverse(&big).iter().fold(h, |h, c| fold(h, c));
        fold(h, &inverse(&two).concat())
    });
}

#[test]
fn three_operands_each_a_literal_of_its_own() {
    run(&["fma3.spv".into()], [0, 0], |_| {
        1.1f32.mul_add(2.2, 3.3).to_bits()
    });
}

fn half(h: u32) -> f64 {
    let (e, m) = ((h >> 10) & 31, f64::from(h & 0x3ff));
    let mag = match e {
        0 => m * 2f64.powi(-24),
        31 if m == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1024.0 + m) * 2f64.powi(e as i32 - 25),
    };
    if h & 0x8000 != 0 { -mag } else { mag }
}

fn to_half(x: f64) -> u32 {
    let sign = if x.is_sign_negative() { 0x8000 } else { 0 };
    let a = x.abs();
    if a >= 65520.0 {
        return sign | 0x7c00;
    }
    let e = (a.log2().floor() as i32).max(-14);
    let steps = (a * 2f64.powi(10 - e)).round_ties_even() as u32;
    sign | ((((e + 14) as u32) << 10) + steps)
}

#[test]
fn halves_load_widen_narrow_and_store() {
    check("halves", [0, 0], |x| {
        let wide = (((x & 0xffff) as u16 as i16 as i32 as u32) >> 8) ^ (x >> 16);
        let (vx, vy) = (half(x & 0xffff), half(x >> 16));
        let y = if vy.is_nan() { 3.0 } else { vy };
        let z = if vx < 0.0 { -y } else { y } * 0.5;
        (wide.wrapping_add(x) & 0xffff) | to_half(z) << 16
    });
}

#[test]
fn halves_computed_with() {
    for pu0 in [3, 100, 70000] {
        check("halfmath", [pu0, 0], |x| {
            let x = x & 0xfbff_fbff;
            let r = |v: f64| half(to_half(v));
            let bits = |v: f64| if v.is_nan() { to_half(7.0) } else { to_half(v) };
            let single = |v: f64| v as f32;
            let a = half(x & 0xffff);
            let b = half(x >> 16);
            let k = r(f64::from(pu0));
            let step = |h: u32, t: u32| h.wrapping_mul(31).wrapping_add(t);
            let sum = |ts: &[u32]| {
                let weighed = ts.iter().zip([1, 3, 5, 7]).map(|(&t, w)| t.wrapping_mul(w));
                weighed.fold(0u32, u32::wrapping_add)
            };
            let mut h = bits(a + b);
            h = step(h, bits(a - r(b * k)));
            h = step(h, bits(a * b));
            h = step(h, bits((single(a) * (1.0 / single(b))).into()));
            h = step(h, bits(a.abs().sqrt()));
            h = step(h, bits(single(a).mul_add(single(b), single(k)).into()));
            let clamped = a.max(-k).min(k);
            h = step(h, sum(&[bits(a.min(b)), bits(a.max(k)), bits(clamped)]));
            let whole = r(a * 0.375).trunc();
            let rounded = [a.floor(), b.ceil(), whole, b - b.floor()];
            h = step(h, sum(&rounded.map(bits)));
            let sign = if a > 0.0 {
                1.0
            } else if a < 0.0 {
                -1.0
            } else {
                a
            };
            let mixed = (single(b) - single(a)).mul_add(0.25, single(a));
            let stepped = if b < a { 0.0 } else { 1.0 };
            h = step(h, sum(&[bits(sign), bits(mixed.into()), bits(stepped)]));
            let said = [a < b, a >= k, r(a * b).is_infinite(), a == -b];
            h = step(h, (0..).zip(said).map(|(n, t)| u32::from(t) << n).sum());
            let v = [r(r(a * 0.5) + 3.25), r(r(b * 0.5) - 1.5)];
            let dot = single(v[0]) * single(b) + single(v[1]) * single(a);
            h = step(h, sum(&[bits(dot.into()), bits(v[0])]));
            let whole = a.clamp(-1000.0, 1000.0) as i32 as u32;
            let narrowed = bits((single(b) * 1.0001).into());
            let converted = sum(&[whole, bits(f64::from((x >> 3) as i16))]);
            step(h, converted.wrapping_add(narrowed))
        });
    }
}

#[test]
fn bytes_unpack_compute_pack_and_store() {
    check("bytes", [0, 0], |x| {
        let b = x.to_le_bytes().map(|b| b as i8);
        let s = b[1] >> 2;
        let u = x.to_le_bytes()[2] >> 3;
        let m = b[2].wrapping_mul(3).wrapping_add(s);
        let lt = b[3] < -5;
        let top = (f32::from(b[0]) * 0.5 + f32::from(b[3])) as i32 as u8;
        u32::from_le_bytes([u, m as u8, lt.into(), top])
    });
}

fn smod<T>(a: T, d: T) -> T
where
    T: Copy + PartialOrd + Default + core::ops::Rem<Output = T> + core::ops::Add<Output = T>,
{
    let (zero, r) = (T::default(), a % d);
    if r != zero && (r < zero) != (d < zero) {
        r + d
    } else {
        r
    }
}

#[test]
fn long_integers_computed_with() {
    for [pu0, pu1] in [
        [0, 0],
        [0x1234_f00d, 3],
        [0xffff_8000, 0x10b],
        [7, 0xffff_ffe1],
    ] {
        check("long", [pu0, pu1], |x| {
            let u = u64::from(pu0) << 32 | u64::from(pu1);
            let v = u
                .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                .wrapping_add((u64::from(x) << 29).wrapping_mul(u64::from(x.wrapping_add(1))));
            let (s, t) = (v as i64 >> 3, (u as i64).wrapping_sub(i64::from(x) << 34));
            let (n, un) = (x >> 5 & 63, pu1 & 63);
            let step = |h: u64, t: u64| h.wrapping_mul(31).wrapping_add(t);
            let z = |v: i64| v as u64;
            let mut h = v.wrapping_add(u);
            h = step(h, v.wrapping_sub(u >> 7));
            h = step(h, v << n ^ v >> n ^ z(s >> n));
            h = step(
                h,
                (u << un)
                    .wrapping_add(u >> un)
                    .wrapping_add(z(u as i64 >> un))
                    .wrapping_add(v << un),
            );
            h = step(h, v << 32 ^ v >> 40 ^ z(s >> 33) ^ z(s >> 5) ^ v << 7);
            h = step(h, z(s.wrapping_neg()).wrapping_add(!v));
            h = step(
                h,
                z(t.wrapping_abs())
                    .wrapping_add(z(t.signum()).wrapping_mul(3))
                    .wrapping_add(z(s.signum()).wrapping_mul(5)),
            );
            h = step(
                h,
                u.min(v)
                    .wrapping_add(u.max(v).wrapping_mul(3))
                    .wrapping_add(u.min(u.wrapping_mul(3)))
                    .wrapping_add(z((u as i64).wrapping_abs())),
            );
            h = step(
                h,
                z(s.min(t)) ^ z(s.max(t)) ^ z(s.max(t).min(t.wrapping_add(77))),
            );
            h = step(h, v.max(u).min(u.wrapping_add(1 << 40)));
            let said = [
                u < v,
                s < t,
                s >= t,
                v <= u,
                t > s,
                u == v,
                s != t,
                u > v,
                s <= t,
                v >= u,
                u < u ^ 5,
                (u as i64) < (u >> 1) as i64,
                ((u ^ u64::from(x)) as i64) < u as i64,
                (u ^ u64::from(x)) as i64 >= (u ^ u64::from(x >> 1)) as i64,
            ];
            h = step(h, (0..).zip(said).map(|(k, t)| u64::from(t) << k).sum());
            let w = [(u, v), (v, u)].map(|(a, b)| {
                let k = if a < b { 3 + 2 * u64::from(a == v) } else { a };
                k.wrapping_mul(b).wrapping_add(h)
            });
            let r = [(w[1], w[0]), (w[0], w[1]), (h, w[0])];
            let r = r.map(|(a, b)| a.wrapping_add(b.wrapping_mul(3)));
            let swizzled = r[0].wrapping_mul(r[2]).wrapping_sub(r[1]);
            h = step(h, (w[0] ^ w[1]).wrapping_add(swizzled));
            let (d, e) = (v >> (x & 31) | 1, t | 1);
            h = step(h, (v / d).wrapping_add((v % d).wrapping_mul(5)));
            h = step(
                h,
                z(s.wrapping_div(e)).wrapping_add(z(smod(s, e)).wrapping_mul(7)),
            );
            h = step(
                h,
                (u / (u64::from(pu1) + 3)).wrapping_add(u % (u64::from(pu0) | 1)),
            );
            h = step(
                h,
                z(i64::from(s as i32))
                    .wrapping_add(u64::from((v >> 20) as u32))
                    .wrapping_add(z(i64::from(x as i32))),
            );
            h as u32 ^ ((h >> 32) as u32).wrapping_mul(0x9e37_79b9)
        });
    }
}

#[test]
fn long_carries_products_and_mixed_shifts() {
    run(&["longwide.spv".into()], [0, 0], |x| {
        let y = x.wrapping_mul(0x9e37_79b9);
        let (a, b) = (
            u64::from(x) << 32 | u64::from(y),
            u64::from(y) << 32 | u64::from(!x),
        );
        let (sum, carry) = a.overflowing_add(b);
        let (diff, borrow) = a.overflowing_sub(b);
        let whole = u128::from(a) * u128::from(b);
        let swhole = i128::from(a as i64) * i128::from(b as i64);
        let terms = [
            sum,
            carry.into(),
            diff,
            borrow.into(),
            whole as u64,
            (whole >> 64) as u64,
            swhole as u64,
            (swhole >> 64) as u64,
            u64::from(x << (b & 31)),
            i64::from(x as i32 >> (b & 31)) as u64,
            a >> (y & 31),
            (a as i64 >> (x & 63)) as u64,
        ];
        let h = terms
            .into_iter()
            .reduce(|h, t| h.wrapping_mul(31).wrapping_add(t))
            .unwrap();
        h as u32 ^ (h >> 32) as u32
    });
}

#[test]
fn constants_specialized_at_their_own_width() {
    run(&["specwide.spv".into()], [0, 0], |x| {
        let s8 = (-100i8).wrapping_add(-29);
        let m = 0x1_0000_0001u64.wrapping_mul(0x1_0000_0001);
        let terms = [
            s8 as u32,
            if s8 < -100 { 7 } else { 9 },
            u32::from(-2i16 as u16 >> 1),
            m as u32,
            (m >> 32) as u32,
            (m >> 33) as u32,
            (-5i64 as u64 >> 40) as u32,
            7,
        ];
        (terms.into_iter()).fold(x, |h, t| h.wrapping_mul(31).wrapping_add(t))
    });
}

fn churn(mut h: u32) -> u32 {
    for k in 0..6 {
        h = (h ^ (h >> 3)).wrapping_mul(0x9e37_79b1).wrapping_add(k);
        h = h.count_ones().wrapping_add(h.rotate_left(7));
        h ^= (h >> 13).wrapping_mul(0x85eb_ca6b);
    }
    h
}

/// What `ruled.comp` makes of lane `i` in each of its modes.
fn ruled(mode: u32, ia: &[u32], i: usize, [u, v]: [u32; 2]) -> u32 {
    let x = ia[i];
    let mut r = match mode {
        1 => churn(churn(x) ^ u).wrapping_add(churn(x.wrapping_add(v))),
        _ => x.wrapping_mul(3).wrapping_add(u),
    };
    for k in 0..x & 7 {
        if mode != 1 {
            r = r.wrapping_add(k);
        } else {
            r ^= ia[(i + k as usize) & 63];
            if r & 16 != 0 {
                break;
            }
        }
        if mode == 2 {
            break;
        }
    }
    if x & 8 != 0 {
        r = if mode == 0 { !r } else { r.wrapping_add(v) };
    }
    r
}

#[test]
fn a_side_the_module_rules_out_is_left_out() {
    let ia = inputs();
    let mut sizes = Vec::new();
    for spv in ["ruled.spv", "ruled_o.spv", "ruledptr.spv"] {
        for mode in 0u32..3 {
            let push = [0x1234_5678, 0x9abc_def1];
            let sh = check_at(spv, mode, push, |i| ruled(mode, &ia, i, push));
            sizes.push(sh.code.len());
        }
    }
    for s in sizes.chunks(3) {
        assert!(s[0] < s[1], "mode 0 carries mode 1's side: {s:?}");
    }
}

fn ruledsw(mode: u32, ia: &[u32], i: usize, pu0: u32) -> u32 {
    let x = ia[i];
    match mode {
        0 => x.wrapping_add(pu0),
        1 => {
            let mut r = x;
            for k in 0..x & 15 {
                r = r
                    .wrapping_mul(2_654_435_761)
                    .wrapping_add(ia[(i + k as usize) & 63]);
            }
            r ^= r >> 13;
            r = r.wrapping_mul(0x85eb_ca6b);
            r ^ (r >> 16)
        }
        2 => x.wrapping_mul(3).wrapping_add(7),
        3 => x.wrapping_add(7),
        _ => !x,
    }
}

#[test]
fn a_switch_the_module_decides_holds_only_its_case() {
    let ia = inputs();
    for spv in ["ruledsw.spv", "ruledsw_o.spv"] {
        let mut sizes = Vec::new();
        for mode in 0u32..5 {
            let pu0 = 0x1234_5678;
            let sh = check_at(spv, mode, [pu0, 0], |i| ruledsw(mode, &ia, i, pu0));
            sizes.push(sh.exec_size);
        }
        assert!(
            sizes[0] < sizes[1],
            "mode 0 carries mode 1's case: {sizes:?}"
        );
    }
}

fn foldbody(rows: u32, x: u32) -> u32 {
    let mix = |a: u32, m: u32| {
        let a = a.wrapping_mul(m);
        a ^ (a >> 13)
    };
    let r = if 2 < rows {
        mix(mix(mix(x, 2_654_435_761), 2_246_822_519), 2_654_435_761)
    } else {
        x.wrapping_add(7)
    };
    if rows + 3 == 7 { r ^ 255 } else { r }
}

#[test]
fn a_body_comparing_constants_decides_its_branch() {
    let ia = inputs();
    let mut sizes = Vec::new();
    for rows in [1u32, 4] {
        let sh = check_at("foldbody.spv", rows, [0, 0], |i| foldbody(rows, ia[i]));
        sizes.push(sh.exec_size);
    }
    assert!(
        sizes[0] < sizes[1],
        "one row carries the heavy arm: {sizes:?}"
    );
}

#[test]
fn a_constant_divisor_is_exact() {
    for [pu0, pu1] in [
        [0, 0],
        [u32::MAX, 0],
        [0x8000_0000, 0],
        [0x9e37_79b9, 0],
        [1_000_000_006, 0],
    ] {
        check("constdiv", [pu0, pu1], |x| {
            let u = pu0;
            let step = |h: u32, t: u32| h.wrapping_mul(31).wrapping_add(t);
            let mut h = (x / 2).wrapping_add((x % 32) * 3);
            h = step(h, x / 3 + x % 7);
            h = step(h, (x / 7).wrapping_add(x / 10).wrapping_add(x % 641));
            h = step(
                h,
                x / 0x7fff_ffff + x / 0x8000_0001 + x / 0xffff_ffff + x % 0x8000_0000,
            );
            h = step(
                h,
                (u / 3).wrapping_add(u % 256 + u / 0x9e37_79b9 + (u ^ x) / 1_000_000_007),
            );
            h
        });
    }
}

#[test]
fn narrow_integers_computed_with() {
    for [pu0, pu1] in [[0, 0], [0x1234_f00d, 3], [0xffff_8000, 0x10b]] {
        check("narrow", [pu0, pu1], |x| {
            let (a, b) = (x as i16, (x >> 16) as i16);
            let (ua, ub) = (x as u16, (x >> 16) as u16);
            let (c, uc) = ((x >> 8) as i8, (x >> 24) as u8);
            let (d, ud) = (b | 1, ub | 1);
            let by = u32::from(uc & 15);
            let s = |v: i16| v as u32;
            let s8 = |v: i8| v as u32;
            let z = u32::from;
            let step = |h: u32, t: u32| h.wrapping_mul(31).wrapping_add(t);
            let mut h = s(a.wrapping_mul(b).wrapping_add(c.into()));
            let rem = if a == i16::MIN && d == -1 {
                0
            } else {
                smod(a, d)
            };
            h = step(h, s(a.wrapping_div(d)).wrapping_add(s(rem) << 3));
            h = step(h, z(ua / ud) + (z(ua % ud) << 5));
            let shifts = [s(a >> by), z(ua >> by) * 3, s(a << by).wrapping_mul(5)];
            h = step(h, shifts.iter().fold(0, |t, &v| t.wrapping_add(v)));
            h = step(h, s(a.min(b)).wrapping_add(z(ua.max(ub)) * 7));
            let sized = [
                s8(c.clamp(-20, 50)),
                s(a.wrapping_abs()).wrapping_mul(9),
                s8(c.signum()).wrapping_mul(11),
            ];
            h = step(h, sized.iter().fold(0, |t, &v| t.wrapping_add(v)));
            let said = [a < b, ua < ub, c >= uc as i8, uc > c as u8];
            h = step(h, (0..).zip(said).map(|(k, t)| u32::from(t) << k).sum());
            let floats = (f32::from(a) * 0.25 + f32::from(uc)) as i32 as u32;
            h = step(h, floats.wrapping_add(s8((f32::from(c) * 0.5) as i8)));
            let v = [(a, 3), (b, -5)].map(|(e, by)| e.wrapping_mul(by).wrapping_sub(c.into()));
            let w = [uc.wrapping_add(200), (c as u8).wrapping_add(100)];
            h = step(
                h,
                (s(v[0]) ^ s(v[1])).wrapping_add(u32::from(w[0]) * u32::from(w[1])),
            );
            let (u, k) = (pu0 as i16, pu1 as u8);
            let uniform = [
                s(u.wrapping_mul(u) >> k),
                u32::from(k / (k | 1)),
                u32::from(u.wrapping_neg() < i16::from(k)),
            ];
            h = step(h, uniform.iter().fold(0, |t, &v| t.wrapping_add(v)));
            h = match a & 3 {
                0 => h.wrapping_add(5),
                1 => (h ^ 0x55).wrapping_add(z(!ua)),
                2 => h.wrapping_add(z(!ua)),
                _ => h.wrapping_mul(3),
            };
            (0..5i8).fold(h, |h, n| h.wrapping_add(s8(n.wrapping_mul(c))))
        });
    }
}

#[test]
fn narrow_carries_products_and_dot_products() {
    run(&["narrowwide.spv".into()], [0, 0], |x| {
        let y = x.wrapping_mul(0x9e37_79b9);
        let (a16, b16) = (x as u16, (x >> 16) as u16);
        let (a8, b8) = (x as i8, (x >> 8) as i8);
        let (sum, carry) = a16.overflowing_add(b16);
        let (diff, borrow) = a16.overflowing_sub(b16);
        let whole = u32::from(a16) * u32::from(b16);
        let swhole = i16::from(a8) * i16::from(b8);
        let (s, u) = (|b: u8| i64::from(b as i8), i64::from);
        let dot = |f: fn(u8) -> i64, g: fn(u8) -> i64, a: &[u8], b: &[u8]| -> i64 {
            a.iter().zip(b).map(|(&a, &b)| f(a) * g(b)).sum()
        };
        let (va, vb) = (x.to_le_bytes(), y.to_le_bytes());
        let sdot = dot(s, s, &va, &vb);
        let udot = dot(u, u, &va, &vb);
        let sudot = dot(s, u, &va, &vb);
        let ends = if x >> 8 & 1 != 0 { 0x7fff_ff00 } else { 0 };
        let acc = i64::from(((y & 0x8000_00ff) ^ ends) as i32);
        let sat32 = (acc + sdot).clamp(i32::MIN.into(), i32::MAX.into());
        let vs = (x & 0x0707_3f3f).to_le_bytes();
        let sat16 = i64::from(b16 as i16) + dot(s, s, &vs[..2], &vb[2..]);
        let sat16 = sat16.clamp(i16::MIN.into(), i16::MAX.into());
        let sat8 = (u(b8 as u8) + dot(u, u, &vs[2..], &vs[2..])).min(255);
        let terms = [
            sum.into(),
            carry.into(),
            diff.into(),
            borrow.into(),
            whole & 0xffff,
            whole >> 16,
            swhole as i8 as u32,
            (swhole >> 8) as u32,
            sdot as u32,
            udot as u32,
            sudot as u32,
            sdot as i16 as u32,
            sudot as u32,
            (udot + u64::from(y) as i64).min(u32::MAX.into()) as u32,
            sat32 as u32,
            sat16 as u32,
            sat8 as u32,
        ];
        let h = (terms.iter()).fold(0u32, |h, &t| h.wrapping_mul(31).wrapping_add(t));
        match a8 >> 5 {
            -1 => h.wrapping_add(3),
            2 => h ^ 31,
            _ => h.wrapping_mul(3),
        }
    });
}

#[test]
fn operations_built_of_others() {
    check("ops", [0, 0], |x| {
        let (s, d) = (x as i32, ((x >> 16) as i32 - 0x7fff) | 1);
        let f = |at: u32| ((x >> at) & 7) as f32;
        let dot = f(0) * f(9) + f(3) * 2.0 + f(6) * f(12);
        let b = [x & 1 != 0, x & 2 != 0, x & 4 != 0];
        let q = (((x >> 20) & 3) as f32 - 1.0) / ((x >> 22) & 1) as f32;
        let flags = [
            b.contains(&true),
            !b.contains(&false),
            q.is_nan(),
            q.is_infinite(),
        ];
        let flags = (8..)
            .zip(flags)
            .fold(0, |r, (at, on)| r | (on as u32) << at);
        let rem = s % d;
        let modulo = if rem != 0 && (rem ^ d) < 0 {
            rem + d
        } else {
            rem
        };
        (dot as u32 | flags) ^ ((s / d) as u32).wrapping_mul(0x9e37_79b9) ^ ((modulo as u32) << 12)
    });
}

fn min_num(a: f64, b: f64) -> f64 {
    match (a.is_nan(), b.is_nan()) {
        (true, _) => b,
        (_, true) => a,
        _ if a == b && a.is_sign_negative() => a,
        _ if a < b => a,
        _ => b,
    }
}

fn max_num(a: f64, b: f64) -> f64 {
    -min_num(-a, -b)
}

fn single(v: f32) -> f32 {
    if v.is_subnormal() {
        0f32.copysign(v)
    } else {
        v
    }
}

fn power_or(low: u32, x: u32, e: u32) -> f64 {
    let (low, fraction) = if x & 0x3000 == 0 {
        (0, 0)
    } else {
        (low, x & 0xf_ffff)
    };
    let high = x & 0x8000_0000 | (e & 0x7ff) << 20 | fraction;
    f64::from_bits(u64::from(high) << 32 | u64::from(low))
}

#[test]
fn doubles_computed_with() {
    for [pu0, pu1] in [
        [1023, 0],
        [1017, 15],
        [0, 0x7ff],
        [0, 1],
        [2045, 3],
        [1040, 63],
        [990, 127],
        [883, 15],
    ] {
        check("double", [pu0, pu1], |x| {
            let made = |low: u32, x: u32| power_or(low, x, pu0.wrapping_add(x >> 20 & pu1));
            let words = |v: f64| {
                let (low, high) = (v.to_bits() as u32, (v.to_bits() >> 32) as u32);
                low.wrapping_add(high.wrapping_mul(0x9e37_79b9))
            };
            let bits = |v: f64| words(if v.is_nan() { 7.0 } else { v });
            let bits32 = |v: f32| if v.is_nan() { 7f32 } else { v }.to_bits();
            let step = |h: u32, t: u32| h.wrapping_mul(31).wrapping_add(t);
            let sum = |ts: &[u32]| {
                let weighed = ts
                    .iter()
                    .zip([1, 3, 5, 7, 11])
                    .map(|(&t, w)| t.wrapping_mul(w));
                weighed.fold(0u32, u32::wrapping_add)
            };
            let sign = |v: f64| {
                if v > 0.0 {
                    1.0
                } else if v < 0.0 {
                    -1.0
                } else {
                    v
                }
            };
            let said = |ts: &[bool]| (0..).zip(ts).map(|(k, &t)| u32::from(t) << k).sum::<u32>();

            let a = made(x.wrapping_mul(0x9e37_79b9), x);
            let b = made(
                (!x).wrapping_mul(0x85eb_ca6b),
                x.wrapping_mul(0xc2b2_ae35) ^ x >> 7,
            );
            let k = f64::from(pu1) - 3.5;
            let mut h = bits(a + b);
            h = step(h, bits(a - b * k));
            h = step(h, bits(a * b));
            h = step(h, bits(a.mul_add(b, k)));
            h = step(h, sum(&[-a, b.abs(), sign(a), sign(k)].map(bits)));
            let clamped = min_num(max_num(a, -k.abs()), k.abs());
            h = step(h, sum(&[min_num(a, b), max_num(a, k), clamped].map(bits)));
            let parts = [a.floor(), b.ceil(), (a * 0.375).trunc(), b - b.floor()];
            h = step(h, sum(&parts.map(bits)));
            let mixed = (b - a).mul_add(0.3, a);
            let stepped = if b < a { 0.0 } else { 1.0 };
            let rounded = [
                a.round_ties_even(),
                mixed,
                stepped,
                (b * 0.5).round_ties_even(),
            ];
            h = step(h, sum(&rounded.map(bits)));
            let compared = [
                a < b,
                a >= k,
                (a * b).is_infinite(),
                a == -b,
                a != b,
                a <= b,
                a > k,
                a.is_nan(),
                (a - a).is_nan(),
                b == b,
                b.is_infinite(),
            ];
            h = step(h, said(&compared));

            let v = [a * 0.5 + 3.25, b * 0.5 - 1.5, k * 0.5 + a];
            let w = [k, a, b];
            let c = [0, 1, 2].map(|n| {
                let (i, j) = ((n + 1) % 3, (n + 2) % 3);
                v[i] * w[j] - v[j] * w[i]
            });
            let dots = [
                v[0] * b + v[1] * a + v[2] * k,
                v[2],
                c[1],
                v[2] * c[0] + v[0] * c[2],
            ];
            h = step(h, sum(&dots.map(bits)));
            let m = [[a, b], [k, 1.5]];
            let mv = [0, 1].map(|r| m[0][r] * v[1] + m[1][r] * v[2]);
            let vm = v[0] * m[1][0] + v[1] * m[1][1];
            let mm = (m[0][0] * m[0][1] + m[1][0] * m[1][1]) * 0.25;
            let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
            h = step(h, sum(&[mv[0], mv[1], mm, det, vm].map(bits)));
            let whole = [v[0].trunc(), v[1].trunc()];
            let chosen = [
                if v[0] < v[1] { whole[0] } else { v[2] },
                if v[1] < v[2] { whole[1] } else { v[0] },
            ];
            h = step(
                h,
                sum(&[v[0] - whole[0], whole[1], chosen[0], chosen[1]].map(bits)),
            );

            h = step(
                h,
                sum(&[
                    a as i32 as u32,
                    b as u32,
                    k as i32 as u32,
                    (a * 1e-3) as u32,
                ]),
            );
            let near = min_num(max_num(a, -9.0e18), 9.0e18);
            let (s, u) = (
                near as i64 as u64,
                (b.abs() * 1.0e-290 + near.abs() * 2.0) as u64,
            );
            h = step(
                h,
                sum(&[s as u32, (s >> 32) as u32, u as u32, (u >> 32) as u32]),
            );
            let t = i64::from(x).wrapping_mul(0x9e37_79b9_7f4a_7c15u64 as i64);
            let w = u64::from(pu0) << 44 | u64::from(x) << 11 | 0x401;
            let longs = [t as f64, t as u64 as f64, f64::from(x as i32), f64::from(x)];
            h = step(h, sum(&longs.map(bits)));
            let singles = [
                t as f32,
                t as u64 as f32,
                w as f32,
                w as i64 as f32,
                -((w >> 1) as i64) as f32,
            ];
            h = step(h, sum(&singles.map(bits32)));
            let tie = u64::from(x & 0xffff_ff00 | 0x8000_0080) << 32 | 1;
            let stie = (u64::from(x & 0x7fff_ff80 | 0x4000_0040) << 32 | 1) as i64;
            let htie = f64::from_bits(u64::from(x & 0x800f_fc00 | 0x3ff0_0200) << 32 | 1);
            let ties = [tie as f32, -stie as f32, stie as f32].map(bits32);
            h = step(h, sum(&ties).wrapping_add(to_half(htie).wrapping_mul(7)));
            let held = u64::from(pu0) << 32 | u64::from(pu1);
            h = step(
                h,
                sum(&[
                    bits(held as f64),
                    bits32(held as f32),
                    bits(held as i64 as f64),
                ]),
            );

            let f = single(f32::from_bits(x));
            let halved = |v: f64| if v.is_nan() { to_half(7.0) } else { to_half(v) };
            let narrowed = [
                bits(f.into()),
                bits32(single(a as f32)),
                bits32(single((b * 1.0e30) as f32)),
                halved(a * 1e-3),
                bits(half(halved(f.into()))),
            ];
            h = step(h, sum(&narrowed));
            let bound = |f: f32, by: f32| min_num(max_num(f.into(), (-by).into()), by.into());
            let (fs, fu) = (
                bound(f, 9.0e18) as i64 as u64,
                bound(f, 1.8e19).abs() as u64,
            );
            step(
                h,
                sum(&[fs as u32, (fs >> 32) as u32, fu as u32, (fu >> 32) as u32]),
            )
        });
    }
}

fn ulps(got: f64, want: f64) -> u64 {
    let same = got.is_nan() && want.is_nan();
    let exact = want.is_nan() || want.is_infinite() || want == 0.0;
    match exact || got.is_sign_negative() != want.is_sign_negative() {
        true if same || got.to_bits() == want.to_bits() => 0,
        true => u64::MAX,
        false => got.to_bits().abs_diff(want.to_bits()),
    }
}

/// A quotient or a root is the nearest double, but for a denormal
/// quotient, which is rounded twice and may be one off.
#[test]
fn doubles_divided_and_rooted() {
    #[derive(Clone, Copy)]
    struct ExpRange {
        ea: u32,
        eb: u32,
        spread: u32,
    }
    impl ExpRange {
        const fn new(ea: u32, eb: u32, spread: u32) -> Self {
            Self { ea, eb, spread }
        }
    }
    let ranges = [
        ExpRange::new(1023, 1023, 0),
        ExpRange::new(1000, 1040, 6),
        ExpRange::new(0, 0, 11),
        ExpRange::new(0, 1023, 1),
        ExpRange::new(1023, 0, 1),
        ExpRange::new(2040, 3, 3),
        ExpRange::new(3, 2040, 3),
        ExpRange::new(0, 0, 2),
        ExpRange::new(900, 5, 7),
        ExpRange::new(1, 1500, 9),
    ];
    for (round, ExpRange { ea, eb, spread }) in (0..100).zip(ranges.into_iter().cycle()) {
        let push = [round, ea | eb << 11 | spread << 22];
        for spv in ["doublediv.spv", "doublediv_o.spv"] {
            let ou = outputs(spv, push);
            for (i, x) in inputs().into_iter().enumerate() {
                let x = x ^ round.wrapping_mul(0x9e37_79b9);
                let made = |low: u32, x: u32, base: u32| {
                    power_or(low, x, base.wrapping_add(x >> 20 & ((1 << spread) - 1)))
                };
                let a = made(x.wrapping_mul(0x9e37_79b9), x, ea);
                let b = made(
                    (!x).wrapping_mul(0x85eb_ca6b),
                    x.wrapping_mul(0xc2b2_ae35) ^ x >> 7,
                    eb,
                );
                let got = f64::from_bits(u64::from(ou[LANES + i]) << 32 | u64::from(ou[i]));
                let op = (i + round as usize) % 10;
                let within = |q: f64| if q.is_subnormal() { 1 << 16 } else { 0 };
                let quotient = |v: f64| (v, u64::from(v.is_subnormal()));
                let square = a * a + b * b;
                let (want, within) = match op {
                    0 => quotient(a / b),
                    1 => (a.sqrt(), 0),
                    2 => quotient(1.0 / a.abs().sqrt()),
                    3 => (a - b * (a / b).floor(), 0),
                    4 => (square.sqrt(), 0),
                    5 => (b * (1.0 / square.sqrt()), 0),
                    6 => {
                        let over = 1.0 / (b - a);
                        let t = (a + (b - a) * 0.3 - a) * over;
                        let t = min_num(max_num(t, 0.0), 1.0);
                        (t * t * (3.0 - 2.0 * t), within(over))
                    }
                    7 => {
                        let over = 1.0 / (a * 3.0 - b);
                        (-b * over, within(over))
                    }
                    8 => quotient(1.0 / a),
                    _ => quotient(a.abs().sqrt() / b),
                };
                assert!(
                    ulps(got, want) <= within,
                    "{spv} push {push:?} lane {i} operation {op} of {a:e} ({:#x}) and {b:e} \
                     ({:#x}): got {got:e} ({:#x}), want {want:e} ({:#x})",
                    a.to_bits(),
                    b.to_bits(),
                    got.to_bits(),
                    want.to_bits(),
                );
            }
        }
    }
}

#[test]
fn an_index_summed_of_constants_names_its_element() {
    run(&["foldidx.spv".into()], [0, 0], |x| x.wrapping_mul(3));
    assert!(
        !chooses(&compiled("foldidx.spv")),
        "the read chooses by compares"
    );
}

fn unrolled(ia: &[u32], i: usize) -> (u32, [u32; 8]) {
    let v: [u32; 8] = std::array::from_fn(|r| ia[(i + r * 7) & 63] >> r);
    let (at, best) = (v.iter().enumerate()).fold(
        (0, 0),
        |(a, b), (r, &x)| if x > b { (r, x) } else { (a, b) },
    );
    (best ^ at as u32, v)
}

#[test]
fn a_loop_over_its_own_array_is_laid_out_flat() {
    let ia = inputs();
    for spv in ["unroll.spv", "unroll_o.spv"] {
        let got = outputs(spv, [0, 0]);
        for (i, &got) in got.iter().enumerate().take(LANES) {
            assert_eq!(got, unrolled(&ia, i).0, "{spv} lane {i}");
        }
    }
    assert!(
        !chooses(&compiled("unroll_o.spv")),
        "a read chooses by compares"
    );
}

#[test]
fn a_long_loop_with_a_short_body_runs_eight_trips_a_turn() {
    let ia = inputs();
    let want = |i: usize| {
        (0..64u32).fold(7u32, |s, k| {
            let word = ia[(i + k as usize * 5) & 63] ^ k;
            s.wrapping_mul(31).wrapping_add(word)
        })
    };
    for spv in ["weave.spv", "weave_o.spv"] {
        let got = outputs(spv, [7, 0]);
        for (i, &got) in got.iter().enumerate().take(LANES) {
            assert_eq!(got, want(i), "{spv} lane {i}");
        }
    }
    let loads = |spv| {
        let is_load = |op: &&Op| matches!(op, Op::BufferLoadB32);
        ops(&compiled(spv)).iter().filter(is_load).count()
    };
    assert_eq!((loads("weave.spv"), loads("weave_o.spv")), (8, 8));
}

#[test]
fn weaving_preserves_header_visits_and_ballot_participants() {
    let spv = "runtime.spv";
    let ia = inputs();
    for n in [0, 1, 3, 4, 5, 7, 8] {
        let got = outputs(spv, [n, 0]);
        let sum = ia[..n as usize]
            .iter()
            .copied()
            .fold(0u32, u32::wrapping_add);
        for lane in 0..LANES {
            assert_eq!(got[lane], sum.wrapping_mul(3).wrapping_add(n + 1), "n={n}");
            let extra = if lane & 1 != 0 {
                ia[n as usize].wrapping_mul(16)
            } else {
                0
            };
            assert_eq!(
                got[lane + LANES],
                sum.wrapping_mul(32).wrapping_add(extra),
                "n={n} lane={lane}"
            );
        }
    }
}

fn continued(ia: &[u32], i: usize, pu0: u32) -> u32 {
    let (s, v) = unrolled(ia, i);
    let even = v.into_iter().filter(|x| x & 1 == 0 && pu0 != 0);
    even.fold(s, |s, x| s.wrapping_mul(31).wrapping_add(x))
}

#[test]
fn a_loop_continued_from_within_stays_a_loop() {
    let ia = inputs();
    for spv in ["unrollcont.spv", "unrollcont_o.spv"] {
        for pu0 in [0, 1] {
            let got = outputs(spv, [pu0, 0]);
            for (i, &got) in got.iter().enumerate().take(LANES) {
                assert_eq!(got, continued(&ia, i, pu0), "{spv} pu0 {pu0} lane {i}");
            }
        }
    }
}

fn decided(s: u32, x: u32) -> u32 {
    let mut r = x.wrapping_add(7);
    if x != 0 && s == 7 {
        for _ in 0..x & 7 {
            r = r.wrapping_mul(2_654_435_761) ^ (r >> 13);
        }
    }
    if x == 0 || s != 7 {
        r ^= 255;
    }
    r
}

#[test]
fn a_test_a_constant_side_decides_is_decided() {
    let ia = inputs();
    for spv in ["decided.spv", "decided_o.spv"] {
        for s in [1, 7] {
            let sh = check_at(spv, s, [0, 0], |i| decided(s, ia[i]));
            let masks = ops(&sh)
                .into_iter()
                .filter(|op| matches!(op, Op::SAndSaveexecB32 | Op::SAndSaveexecB64));
            assert_eq!(masks.count() == 0, s != 7, "{spv} S {s}: lanes masked off");
        }
    }
}

#[test]
fn a_small_choice_is_a_select() {
    let pick = |x: u32| {
        let (s, m) = if x & 3 < 2 {
            (x & 63, (x >> 8) & 63)
        } else {
            ((x >> 4) & 15 | 16, x >> 26)
        };
        s * 1000 + m
    };
    check("select", [0, 0], pick);
    let masks = ops(&compiled("select_o.spv"))
        .into_iter()
        .filter(|op| matches!(op, Op::SAndSaveexecB32 | Op::SAndSaveexecB64));
    assert_eq!(masks.count(), 0, "a side is masked off");
}

#[test]
fn what_nothing_reaches_is_left_out() {
    let ia = inputs();
    let sh = check_at("early_o.spv", 1, [0, 0], |i| {
        let x = ia[i];
        x.wrapping_mul(3).wrapping_add((x ^ 5).wrapping_mul(3))
    });
    let branches = ops(&sh).into_iter().filter(|op| matches!(op, Op::SBranch));
    assert_eq!(branches.count(), 0, "a branch is left around nothing");
}

#[test]
fn a_short_loop_asked_to_unroll_is_flat() {
    let ia = inputs();
    for n in [4, 16] {
        let sh = check_at("asked_o.spv", n, [0, 0], |i| {
            (0..n as usize).fold(0u32, |a, j| {
                a.wrapping_mul(31).wrapping_add(ia[(i + j) & 63])
            })
        });
        let branches = ops(&sh)
            .into_iter()
            .filter(|op| op.name().starts_with("s_cbranch") || *op == Op::SBranch);
        assert_eq!(branches.count() == 0, n == 4, "N {n}");
    }
}

fn repack(mode: u32, x: u32, flip: u32) -> u32 {
    let b = |k: u32| i32::from((x >> (8 * k)) as u8 as i8) as u32;
    let b2 = match (mode, x & flip != 0) {
        (2, true) | (4, false) => b(1),
        _ => b(2),
    };
    let lo = match mode {
        3 => b(1) & 255 | (b(0) & 255) << 8,
        1 => b(0) & 255 | b(1) << 8,
        _ => b(0) & 255 | (b(1) & 255) << 8,
    };
    lo | (b2 & 255) << 16 | b(3) << 24
}

#[test]
fn a_word_packed_from_its_own_bytes_is_the_word() {
    let ia = inputs();
    let flip = 1 << 5;
    let mut sizes = Vec::new();
    for mode in 0u32..5 {
        let sh = check_at("repack.spv", mode, [flip, 0], |i| repack(mode, ia[i], flip));
        sizes.push(sh.exec_size);
    }
    // The true pack keeps none of the dozen shifts and masks it is made of.
    assert!(
        sizes[1..].iter().all(|&s| sizes[0] + 12 * 4 <= s),
        "the true pack is a copy: {sizes:?}"
    );
}

fn msb(v: u32) -> u32 {
    31u32.wrapping_sub(v.leading_zeros())
}

fn smsb(v: u32) -> u32 {
    msb(if v >> 31 != 0 { !v } else { v })
}

#[test]
fn the_highest_bit_set_and_the_highest_unlike_the_sign() {
    for [pu0, pu1] in [[0, !0], [1, 0], [!0, 1 << 31], [0x0100_0000, !5]] {
        check("msb", [pu0, pu1], |x| {
            let u = (x >> (x & 31)) * u32::from(x & 7 != 3);
            let s = ((x as i32) >> (x >> 27)) as u32 | u32::from(x & 7 == 5).wrapping_neg();
            let z = msb(pu0).wrapping_add(smsb(pu1));
            let hi = msb(u).wrapping_mul(19);
            let lo = smsb(s).wrapping_mul(23);
            hi.wrapping_add(lo).wrapping_add(z.wrapping_mul(29))
        });
    }
}

#[test]
fn the_one_device_of_a_group_is_its_device_zero() {
    check("device", [0, 0], |x| x.wrapping_add(3));
}

#[test]
fn undefined_handles_and_unsized_arrays_hold_nothing() {
    run(&["undefs.spv".into()], [0, 0], |x| x.wrapping_add(9));
}

#[test]
fn a_negated_uniform_mask_ignores_inactive_lanes() {
    let vals: [u64; 3] = [0x1_0000_0000, 0x1_0000_0000, 0x2_0000_0000];
    let data: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
    for spv in ["notuni.spv", "notuni_o.spv"] {
        let sh = compiled(spv);
        for ([a, b], want) in [([0, 1], 2u32), ([0, 2], 1u32)] {
            let d = Dispatch {
                groups: [1, 1, 1],
                buffers: vec![
                    Buffer {
                        set: 0,
                        binding: 0,
                        element: 0,
                        data: data.clone(),
                    },
                    Buffer {
                        set: 0,
                        binding: 1,
                        element: 0,
                        data: vec![0u8; 4],
                    },
                ],
                images: vec![],
                push: vec![a, b],
                max_steps: 100_000,
            };
            let out = run_compute(&sh, &d).unwrap();
            let got = u32::from_le_bytes(out.buffers[1][..4].try_into().unwrap());
            assert_eq!(got, want, "{spv} ({a}, {b}) at {:?}", WAVE.get());
        }
    }
}

mod wave64 {
    use super::{WAVE, WaveSize};

    fn at_64(test: fn()) {
        struct Back;
        impl Drop for Back {
            fn drop(&mut self) {
                WAVE.set(WaveSize::W32);
            }
        }
        let _back = Back;
        WAVE.set(WaveSize::W64);
        test();
    }

    macro_rules! again {
        ($($test:ident)*) => {
            $(
                #[test]
                fn $test() {
                    at_64(super::$test);
                }
            )*
        };
    }

    again! {
        break_out_of_a_divergent_loop
        a_uniform_truth_value_chosen_per_lane
        truth_values_equal_and_unequal
        continue_in_a_uniform_loop_with_divergent_skips
        more_values_than_fit_twice_carried_past_a_divergent_continue
        inner_break_and_continue_and_outer_continue
        uniform_branch_inside_a_divergent_one
        divergent_if_else_chain_with_values
        return_inside_a_loop_inside_an_if
        scalar_counter_read_after_a_divergent_break
        a_count_lanes_leave_with_apart_in_a_branch_always_taken
        a_value_made_of_a_count_is_kept_by_lanes_that_leave_apart
        uniform_switch_with_fallthrough
        divergent_break_out_of_a_uniform_switch_that_every_lane_takes
        divergent_switch_with_fallthrough
        divergent_switch_of_more_cases_than_masks_can_be_held
        divergent_switch_with_its_default_first_between_and_absent
        uniform_switch_with_its_default_first_between_and_absent
        do_while_with_a_divergent_back_edge
        return_and_continue_in_one_loop
        a_count_whose_step_is_skipped_once_every_lane_returned
        constant_tables_read_at_running_and_uniform_indices
        bit_fields_at_running_offsets
        regions_live_only_where_defined
        halves_unpacked_and_lowest_set_bits
        two_floats_pack_into_a_word_of_halves
        local_array_written_and_read_by_running_indices
        local_grid_written_and_read_by_two_running_indices
        pointers_made_in_a_loop_lanes_leave_apart_are_used_after_it
        calls_lowered_where_they_stand
        matrices
        three_operands_each_a_literal_of_its_own
        halves_load_widen_narrow_and_store
        halves_computed_with
        bytes_unpack_compute_pack_and_store
        long_integers_computed_with
        long_carries_products_and_mixed_shifts
        constants_specialized_at_their_own_width
        a_side_the_module_rules_out_is_left_out
        a_switch_the_module_decides_holds_only_its_case
        a_body_comparing_constants_decides_its_branch
        a_constant_divisor_is_exact
        narrow_integers_computed_with
        narrow_carries_products_and_dot_products
        operations_built_of_others
        doubles_computed_with
        doubles_divided_and_rooted
        an_index_summed_of_constants_names_its_element
        a_loop_over_its_own_array_is_laid_out_flat
        a_long_loop_with_a_short_body_runs_eight_trips_a_turn
        a_loop_continued_from_within_stays_a_loop
        a_test_a_constant_side_decides_is_decided
        a_small_choice_is_a_select
        what_nothing_reaches_is_left_out
        a_short_loop_asked_to_unroll_is_flat
        a_word_packed_from_its_own_bytes_is_the_word
        the_highest_bit_set_and_the_highest_unlike_the_sign
        the_one_device_of_a_group_is_its_device_zero
        undefined_handles_and_unsized_arrays_hold_nothing
        a_negated_uniform_mask_ignores_inactive_lanes
    }
}
