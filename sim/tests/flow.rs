use stel_compiler::ComputeShader;
use stel_compiler::gfx12::decode::Op;
use stel_interp::{Case, Input};

use crate::{LANES, Shader, bytes, dispatch, words};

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

fn shader(name: &str) -> Shader {
    Shader::new(&format!("flow/{name}"), 2, 8)
}

fn buffers() -> Vec<Vec<u8>> {
    vec![bytes(&inputs()), vec![0xee; 2 * LANES * 4]]
}

fn outputs(sh: &Shader, push: [u32; 2]) -> Vec<u32> {
    let out = sh.run(&dispatch([1; 3], buffers(), push.to_vec()));
    words(&out.buffers[1])
}

fn builds(name: &str) -> Vec<Shader> {
    let text = format!("{}/tests/flow/{name}.spvasm", env!("CARGO_MANIFEST_DIR"));
    let small = (!std::fs::exists(text).unwrap()).then(|| shader(&format!("{name}_o")));
    [shader(name)].into_iter().chain(small).collect()
}

fn right(sh: &Shader, given: Option<u32>, pushes: &[[u32; 2]]) -> Shader {
    let on = |push: &[u32; 2]| Input {
        push: push.to_vec(),
        buffers: buffers(),
    };
    let case = Case {
        spv: sh.spv.to_vec(),
        given,
        groups: [1; 3],
        inputs: pushes.iter().map(on).collect(),
    };
    crate::right(&sh.name, &case)
}

macro_rules! judged {
    ($($test:ident: $name:literal $pushes:expr;)*) => {
        $(
            #[test]
            fn $test() {
                for sh in builds($name) {
                    right(&sh, None, &$pushes);
                }
            }
        )*
    };
}

judged! {
    break_out_of_a_divergent_loop: "brk" [[0, 0]];
    a_uniform_truth_value_chosen_per_lane: "boolsel" [[3, 0x55], [9, 0x55]];
    truth_values_equal_and_unequal: "truth" [[0, 0], [1, 0], [7, 9]];
    continue_in_a_uniform_loop_with_divergent_skips: "cont" [[0, 0]];
    more_values_than_fit_twice_carried_past_a_divergent_continue: "wide" [[0, 0]];
    inner_break_and_continue_and_outer_continue: "nest" [[0, 0]];
    uniform_branch_inside_a_divergent_one: "uniindiv" [[13, 0], [12, 0]];
    divergent_if_else_chain_with_values: "ifelse" [[0, 0]];
    return_inside_a_loop_inside_an_if: "retloop" [[0, 0]];
    scalar_counter_read_after_a_divergent_break: "scalarout" [[0, 40]];
    uniform_switch_with_fallthrough: "sw" [0, 1, 2, 3, 7].map(|u| [u, 0]);
    divergent_break_out_of_a_uniform_switch_that_every_lane_takes: "swbrk" [[0, 3]];
    divergent_switch_with_fallthrough: "divsw" [[0, 0]];
    divergent_switch_of_more_cases_than_masks_can_be_held: "widesw" [[0, 0]];
    divergent_switch_with_its_default_first_between_and_absent: "swdef" [[0, 0]];
    uniform_switch_with_its_default_first_between_and_absent: "swdefu" [0, 0o151, 0o262, 0o313, 0o054, 0o125, 0o236, 0o377].map(|u| [u, 0]);
    do_while_with_a_divergent_back_edge: "dowhile" [[0, 0]];
    return_and_continue_in_one_loop: "retcont" [[0, 0]];
    a_count_whose_step_is_skipped_once_every_lane_returned: "retcount" [[0, 1]];
    constant_tables_read_at_running_and_uniform_indices: "table" [[17, 0]];
    bit_fields_of_running_counts_taken_and_put: "fields" [[0xdead_beef, 9]];
    bit_fields_at_running_offsets: "bits" [[0xdead_beef, 9]];
    regions_live_only_where_defined: "regions" [[0, 2]];
    halves_unpacked_and_lowest_set_bits: "unpack" [[0, 9]];
    two_floats_pack_into_a_word_of_halves: "pack" [[0, 0]];
    norms_packed_and_unpacked: "norm" [[0, 0]];
    unpacked_fields_are_their_quotients_correctly_rounded: "exact" [[0, 0]];
    local_array_written_and_read_by_running_indices: "localarr" [[0, 0]];
    local_grid_written_and_read_by_two_running_indices: "localgrid" [[0, 0]];
    pointers_made_in_a_loop_lanes_leave_apart_are_used_after_it: "chainloop" [[0, 40]];
    calls_lowered_where_they_stand: "calls" [[2, 9], [0, 0]];
    matrices: "mats" [[0, 0]];
    three_operands_each_a_literal_of_its_own: "fma3" [[0, 0]];
    halves_load_widen_narrow_and_store: "halves" [[0, 0]];
    bytes_unpack_compute_pack_and_store: "bytes" [[0, 0]];
    long_integers_computed_with: "long" [[0, 0], [0x1234_f00d, 3], [0xffff_8000, 0x10b], [7, 0xffff_ffe1]];
    long_carries_products_and_mixed_shifts: "longwide" [[0, 0]];
    constants_specialized_at_their_own_width: "specwide" [[0, 0]];
    a_constant_divisor_is_exact: "constdiv" [0, u32::MAX, 0x8000_0000, 0x9e37_79b9, 1_000_000_006].map(|u| [u, 0]);
    narrow_integers_computed_with: "narrow" [[0, 0], [0x1234_f00d, 3], [0xffff_8000, 0x10b]];
    narrow_carries_products_and_dot_products: "narrowwide" [[0, 0]];
    operations_built_of_others: "ops" [[0, 0]];
    an_index_summed_of_constants_names_its_element: "foldidx" [[0, 0]];
    a_loop_over_its_own_array_is_laid_out_flat: "unroll" [[0, 0]];
    a_long_loop_with_a_short_body_runs_eight_trips_a_turn: "weave" [[7, 0]];
    a_loop_continued_from_within_stays_a_loop: "unrollcont" [[0, 0], [1, 0]];
    a_small_choice_is_a_select: "select" [[0, 0]];
    the_highest_bit_set_and_the_highest_unlike_the_sign: "msb" [[0, !0], [1, 0], [!0, 1 << 31], [0x0100_0000, !5]];
    the_one_device_of_a_group_is_its_device_zero: "device" [[0, 0]];
    undefined_handles_and_unsized_arrays_hold_nothing: "undefs" [[0, 0]];
    a_count_lanes_leave_with_apart_in_a_branch_always_taken: "counttaken" [[0, 1], [0, 5]];
    a_value_made_of_a_count_is_kept_by_lanes_that_leave_apart: "turnkept" [[0, 0], [1, 0], [2, 0], [3, 0]];
    a_lane_number_outlives_a_loop_no_value_leaves: "headless" [[0, 0]];
    one_lane_returns_from_a_loop_it_alone_entered: "onereturns" [[0, 0]];
    lanes_leave_a_loop_by_returning_breaking_and_running_out: "leavesapart" [[0, 0]];
    lanes_go_from_one_case_s_test_to_the_next: "switchlanes" [[0, 0]];
    a_value_all_lanes_share_is_kept_where_some_return: "scalarkept" [[0, 0]];
    a_switch_whose_default_nothing_reaches: "unreached" [[0, 0]];
}

fn count(sh: &Shader, of: impl Fn(&Op) -> bool) -> Vec<usize> {
    let each = sh.ops().into_iter();
    each.map(|ops| ops.iter().filter(|op| of(op)).count())
        .collect()
}

fn masks(op: &Op) -> bool {
    matches!(op, Op::SAndSaveexecB32 | Op::SAndSaveexecB64)
}

fn from_a_byte(op: &Op) -> bool {
    use Op::{VCvtF32Ubyte0, VCvtF32Ubyte1, VCvtF32Ubyte2, VCvtF32Ubyte3};
    matches!(
        op,
        VCvtF32Ubyte0 | VCvtF32Ubyte1 | VCvtF32Ubyte2 | VCvtF32Ubyte3
    )
}

fn chooses(op: &Op) -> bool {
    *op == Op::VCmpEqU32
}

#[test]
fn a_byte_is_converted_where_it_lies() {
    assert_eq!(count(&shader("bits_o"), from_a_byte), [2, 2]);
    assert_eq!(
        count(&shader("exact_o"), from_a_byte),
        [4, 4],
        "each unorm field"
    );
}

#[test]
fn a_uniform_words_bits_are_the_scalar_units() {
    for of in [Op::SBrevB32, Op::SBcnt1I32B32] {
        assert_ne!(count(&shader("bits_o"), |op| *op == of), [0, 0], "{of:?}");
    }
}

#[test]
fn an_element_named_by_constants_is_not_chosen_by_compares() {
    for name in ["foldidx", "unroll_o"] {
        assert_eq!(count(&shader(name), chooses), [0, 0], "{name}");
    }
}

#[test]
fn a_long_loop_loads_for_eight_trips_a_turn() {
    for name in ["weave", "weave_o"] {
        assert_eq!(
            count(&shader(name), |op| *op == Op::BufferLoadB32),
            [8, 8],
            "{name}"
        );
    }
}

#[test]
fn a_small_choice_masks_no_lanes_off() {
    assert_eq!(count(&shader("select_o"), masks), [0, 0]);
}

fn sizes(
    name: &str,
    given: std::ops::Range<u32>,
    push: [u32; 2],
    size: fn(&ComputeShader) -> usize,
) -> Vec<Vec<usize>> {
    let of = |build: usize, v| {
        let sh = right(&builds(name)[build], Some(v), &[push]);
        sh.each().into_iter().map(size).collect::<Vec<_>>()
    };
    let mut all = Vec::new();
    for build in 0..builds(name).len() {
        let by_value: Vec<Vec<usize>> = given.clone().map(|v| of(build, v)).collect();
        all.extend((0..2).map(|wave| by_value.iter().map(|s| s[wave]).collect()));
    }
    all
}

#[test]
fn a_side_the_module_rules_out_is_left_out() {
    for name in ["ruled", "ruledptr"] {
        for s in sizes(name, 0..3, [0x1234_5678, 0x9abc_def1], |sh| sh.code.len()) {
            assert!(s[0] < s[1], "{name}: mode 0 carries mode 1's side: {s:?}");
        }
    }
    for s in sizes("ruledsw", 0..5, [0x1234_5678, 0], |sh| sh.exec_size) {
        assert!(s[0] < s[1], "mode 0 carries mode 1's case: {s:?}");
    }
    for s in sizes("foldbody", 0..5, [0, 0], |sh| sh.exec_size) {
        assert!(s[1] < s[4], "one row carries the heavy arm: {s:?}");
    }
}

#[test]
fn a_word_packed_from_its_own_bytes_is_the_word() {
    for s in sizes("repack", 0..5, [1 << 5, 0], |sh| sh.exec_size) {
        assert!(s[1..].iter().all(|&other| s[0] + 12 * 4 <= other), "{s:?}");
    }
}

#[test]
fn a_test_a_constant_side_decides_is_decided() {
    for (sh, s) in [1, 7]
        .into_iter()
        .flat_map(|s| builds("decided").into_iter().map(move |b| (b, s)))
    {
        let masked = count(&right(&sh, Some(s), &[[0, 0]]), masks);
        assert!(
            masked.iter().all(|&n| (n == 0) == (s != 7)),
            "S {s}: {masked:?}"
        );
    }
}

#[test]
fn what_nothing_reaches_is_left_out() {
    builds("early")
        .into_iter()
        .for_each(|sh| drop(right(&sh, Some(1), &[[0, 0]])));
    let branches = count(&shader("early_o").given(1), |op| *op == Op::SBranch);
    assert_eq!(branches, [0, 0], "a branch is left around nothing");
}

#[test]
fn a_short_loop_asked_to_unroll_is_flat() {
    for n in [4, 16] {
        builds("asked")
            .into_iter()
            .for_each(|sh| drop(right(&sh, Some(n), &[[0, 0]])));
        let branch = |op: &Op| op.name().starts_with("s_cbranch") || *op == Op::SBranch;
        let branches = count(&shader("asked_o").given(n), branch);
        assert!(
            branches.iter().all(|&b| (b == 0) == (n == 4)),
            "N {n}: {branches:?}"
        );
    }
}

fn check(name: &str, push: [u32; 2], want: impl Fn(u32) -> u32) {
    for sh in builds(name) {
        for (i, (x, got)) in inputs().into_iter().zip(outputs(&sh, push)).enumerate() {
            assert_eq!(
                got,
                want(x),
                "{} push {push:?} lane {i} input {x:#x}",
                sh.name
            );
        }
    }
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
                (a - a.abs()).is_nan(),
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
    let both = builds("doublediv");
    for (round, ExpRange { ea, eb, spread }) in (0..100).zip(ranges.into_iter().cycle()) {
        let push = [round, ea | eb << 11 | spread << 22];
        for sh in &both {
            let (spv, ou) = (&sh.name, outputs(sh, push));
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
fn weaving_preserves_header_visits_and_ballot_participants() {
    let ia = inputs();
    for n in [0, 1, 3, 4, 5, 7, 8] {
        let got = outputs(&shader("runtime"), [n, 0]);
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

#[test]
fn a_negated_uniform_mask_ignores_inactive_lanes() {
    let data = [0x1_0000_0000u64, 0x1_0000_0000, 0x2_0000_0000].map(u64::to_le_bytes);
    for sh in builds("notuni") {
        for ([a, b], want) in [([0, 1], 2), ([0, 2], 1)] {
            let out = sh.run(&dispatch(
                [1; 3],
                vec![data.concat(), vec![0; 4]],
                vec![a, b],
            ));
            assert_eq!(words(&out.buffers[1]), [want], "{} ({a}, {b})", sh.name);
        }
    }
}
