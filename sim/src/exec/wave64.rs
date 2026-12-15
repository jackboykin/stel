use alloc::string::String;
use alloc::vec::Vec;

use super::tests::assemble_at;
use super::*;

fn wave(vgprs: usize, exec: u64) -> Wave {
    let mut wave = Wave::new(WaveSize::W64, vgprs, true);
    set_pair(&mut wave, EXEC_LO, exec);
    wave
}

fn set_pair(wave: &mut Wave, at: u8, x: u64) {
    wave.set_sgpr(at, x as u32);
    wave.set_sgpr(at + 1, (x >> 32) as u32);
}

fn pair(wave: &Wave, at: u8) -> u64 {
    let at = usize::from(at);
    u64::from(wave.s(at)) | u64::from(wave.s(at + 1)) << 32
}

fn fill(wave: &mut Wave, r: usize, of: impl Fn(u32) -> u32) {
    for lane in 0..wave.lanes() {
        wave.set_vgpr(r, lane, of(lane as u32));
    }
}

fn lanes(wave: &Wave, r: usize) -> Vec<u32> {
    (0..wave.lanes()).map(|l| wave.v(r, l).unwrap()).collect()
}

fn run_in(wave: &mut Wave, lines: &[&str], mem: &mut Memory, lds: &mut [u8]) {
    let mut text: Vec<String> = lines.iter().map(|l| String::from(*l)).collect();
    text.push("s_endpgm".into());
    let words = assemble_at(wave.size, &text);
    let mut prog = Program::new(Code::Words(&words), Fp::from_float_mode(0).unwrap());
    let mut approx = Vec::new();
    let mut env = Env {
        mem,
        lds,
        approx: &mut approx,
    };
    while wave.step(&mut prog, &mut env).unwrap() != Flow::End {}
    assert_eq!(wave.undefined.get(), None, "{lines:?}");
}

fn run(wave: &mut Wave, lines: &[&str]) {
    run_in(wave, lines, &mut Memory::default(), &mut []);
}

const SOME: u64 = 0xff0f_f0f0_0f0f_00ff;

#[test]
fn a_compare_answers_for_each_lane_that_is_on() {
    let mut w = wave(2, SOME);
    fill(&mut w, 0, |l| l);
    fill(&mut w, 1, |_| 44);
    set_pair(&mut w, 4, u64::MAX);
    set_pair(&mut w, VCC_LO, u64::MAX);
    run(
        &mut w,
        &[
            "v_cmp_lt_u32 vcc, v0, v1",
            "v_cmp_ge_u32 s[4:5], v0, v1",
            "v_cmp_eq_u32 s[6:7], v0, v1",
        ],
    );
    let below = (1u64 << 44) - 1;
    assert_eq!(pair(&w, VCC_LO), below & SOME);
    assert_eq!(pair(&w, 4), !below & SOME);
    assert_eq!(pair(&w, 6), 1 << 44);
}

#[test]
fn branches_and_the_first_lane_see_the_high_half() {
    let mut w = wave(2, u64::MAX);
    fill(&mut w, 0, |l| l);
    fill(&mut w, 1, |_| 40);
    run(
        &mut w,
        &[
            "v_cmp_eq_u32 vcc, v0, v1",
            "s_mov_b32 s8, 0",
            "s_cbranch_vccz over",
            "s_mov_b32 s8, 1",
            "over:",
            "s_mov_b32 s9, 0",
            "s_cbranch_vccnz taken",
            "s_mov_b32 s9, 1",
            "taken:",
            "s_mov_b64 exec, vcc",
            "s_mov_b32 s10, 0",
            "s_cbranch_execz done",
            "s_mov_b32 s10, 1",
            "done:",
            "v_readfirstlane_b32 s11, v0",
            "s_mov_b64 exec, 0",
            "v_readfirstlane_b32 s12, v0",
        ],
    );
    assert_eq!([w.s(8), w.s(9), w.s(10)], [1, 0, 1]);
    assert_eq!([w.s(11), w.s(12)], [40, 0]);
}

#[test]
fn a_conditional_move_selects_by_its_lane_of_64() {
    let picks = 0x8000_0001_0000_0002u64;
    let mut w = wave(4, u64::MAX);
    fill(&mut w, 0, |l| l);
    fill(&mut w, 1, |l| 100 + l);
    set_pair(&mut w, VCC_LO, picks);
    set_pair(&mut w, 4, !picks);
    run(
        &mut w,
        &[
            "v_cndmask_b32 v2, v0, v1, vcc",
            "v_cndmask_b32 v3, v0, v1, s[4:5]",
        ],
    );
    let pick = |m: u64, l: u32| if m >> l & 1 != 0 { 100 + l } else { l };
    let want = |m: u64| (0..64).map(|l| pick(m, l)).collect::<Vec<_>>();
    assert_eq!(lanes(&w, 2), want(picks));
    assert_eq!(lanes(&w, 3), want(!picks));
}

#[test]
fn a_carry_travels_in_its_lane_of_64() {
    let mut w = wave(6, SOME);
    fill(&mut w, 0, |l| if l % 3 == 0 { u32::MAX } else { l });
    fill(&mut w, 1, |_| 1);
    fill(&mut w, 2, |l| 10 * l);
    fill(&mut w, 3, |_| 5);
    run(
        &mut w,
        &[
            "v_add_co_u32 v4, vcc, v0, v1",
            "v_add_co_ci_u32 v5, s[4:5], v2, v3, vcc",
        ],
    );
    let carries = (0..64).filter(|l| l % 3 == 0).fold(0, |m, l| m | 1u64 << l);
    assert_eq!(pair(&w, VCC_LO), carries & SOME);
    assert_eq!(pair(&w, 4), 0);
    for l in on(SOME) {
        let carry = u32::from(l % 3 == 0);
        assert_eq!(w.v(5, l).unwrap(), 10 * l as u32 + 5 + carry, "lane {l}");
    }
}

#[test]
fn mbcnt_counts_the_lanes_below_in_two_halves() {
    let mask = 0xf00f_1234_8765_4321u64;
    let mut w = wave(3, u64::MAX);
    set_pair(&mut w, 4, mask);
    run(
        &mut w,
        &[
            "v_mbcnt_lo_u32_b32 v0, s4, 0",
            "v_mbcnt_hi_u32_b32 v1, s5, v0",
            "v_mbcnt_lo_u32_b32 v2, -1, 0",
            "v_mbcnt_hi_u32_b32 v2, -1, v2",
        ],
    );
    let below = |l: u32| mask & ((1u64 << l) - 1);
    let low = |l: u32| (below(l) as u32).count_ones();
    assert_eq!(lanes(&w, 0), (0..64).map(low).collect::<Vec<_>>());
    let all = |l: u32| below(l).count_ones();
    assert_eq!(lanes(&w, 1), (0..64).map(all).collect::<Vec<_>>());
    assert_eq!(lanes(&w, 2), (0..64).collect::<Vec<_>>());
}

#[test]
fn scalar_masks_are_64_bits_wide() {
    let (a, b) = (0x8000_00f0_0000_0000u64, 0x8000_000f_0000_0003u64);
    let quads = (0..16).filter(|q| a >> (4 * q) & 0xf != 0);
    let wqm = quads.fold(0, |m, q| m | 0xfu64 << (4 * q));
    let cases = [
        ("s_and_b64 s[10:11], s[4:5], s[6:7]", a & b),
        ("s_or_b64 s[10:11], s[4:5], s[6:7]", a | b),
        ("s_xor_b64 s[10:11], s[4:5], s[6:7]", a ^ b),
        ("s_and_not1_b64 s[10:11], s[4:5], s[6:7]", a & !b),
        ("s_or_not1_b64 s[10:11], s[4:5], s[6:7]", a | !b),
        ("s_not_b64 s[10:11], s[4:5]", !a),
        ("s_wqm_b64 s[10:11], s[4:5]", wqm),
        ("s_lshl_b64 s[10:11], s[6:7], s8", b << 36),
        ("s_lshr_b64 s[10:11], s[4:5], s8", a >> 36),
        ("s_lshr_b64 s[10:11], s[6:7], s9", b >> 20),
        ("s_and_b64 s[10:11], s[6:7], 3", 3),
        ("s_and_b64 s[10:11], s[4:5], 3", 0),
    ];
    for (line, want) in cases {
        let mut w = wave(1, 0);
        set_pair(&mut w, 4, a);
        set_pair(&mut w, 6, b);
        w.set_sgpr(8, 64 + 36);
        w.set_sgpr(9, 20);
        run(&mut w, &[line, "s_cselect_b32 s12, 1, 0"]);
        assert_eq!(pair(&w, 10), want, "{line}");
        assert_eq!(w.s(12), u32::from(want != 0), "{line}: scc");
    }
}

#[test]
fn scalar_counts_and_compares_read_64_bits() {
    let a = 0x0000_0100_0000_0000u64;
    let mut w = wave(1, 0);
    set_pair(&mut w, 4, a);
    set_pair(&mut w, 6, a | 1);
    set_pair(&mut w, 8, 0);
    w.set_sgpr(40, 36);
    w.set_sgpr(41, 20);
    run(
        &mut w,
        &[
            "s_mov_b64 s[10:11], s[4:5]",
            "s_bfm_b64 s[12:13], s40, s41",
            "s_ctz_i32_b64 s14, s[4:5]",
            "s_clz_i32_u64 s15, s[4:5]",
            "s_ctz_i32_b64 s16, s[8:9]",
            "s_clz_i32_u64 s17, s[8:9]",
            "s_bcnt1_i32_b64 s18, s[6:7]",
            "s_cselect_b32 s19, 1, 0",
            "s_bcnt1_i32_b64 s20, s[8:9]",
            "s_cselect_b32 s21, 1, 0",
            "s_cmp_eq_u64 s[4:5], s[6:7]",
            "s_cselect_b64 s[22:23], s[4:5], s[6:7]",
            "s_cmp_lg_u64 s[4:5], s[6:7]",
            "s_cselect_b64 s[24:25], s[4:5], s[6:7]",
            "s_cmp_eq_u64 s[4:5], s[10:11]",
            "s_cselect_b32 s26, 1, 0",
        ],
    );
    assert_eq!(pair(&w, 10), a);
    assert_eq!(pair(&w, 12), ((1 << 36) - 1) << 20);
    assert_eq!([w.s(14), w.s(15)], [40, 23]);
    assert_eq!([w.s(16), w.s(17)], [u32::MAX; 2]);
    assert_eq!([w.s(18), w.s(19), w.s(20), w.s(21)], [2, 1, 0, 0]);
    assert_eq!([pair(&w, 22), pair(&w, 24)], [a | 1, a]);
    assert_eq!(w.s(26), 1);
}

#[test]
fn saveexec_saves_and_narrows_64_lanes() {
    let first = SOME;
    let (m, n) = (0x0f00_0000_0000_0000u64, 0x0000_0001_0000_0000u64);
    let mut w = wave(1, first);
    set_pair(&mut w, 4, m);
    set_pair(&mut w, 6, n);
    run(
        &mut w,
        &[
            "s_and_saveexec_b64 s[10:11], s[4:5]",
            "s_cselect_b32 s30, 1, 0",
            "s_or_saveexec_b64 s[12:13], s[6:7]",
            "s_xor_saveexec_b64 s[14:15], s[4:5]",
            "s_and_not1_saveexec_b64 s[16:17], s[4:5]",
            "s_and_not1_wrexec_b64 s[18:19], s[6:7]",
            "s_cselect_b32 s31, 1, 0",
            "s_and_not1_saveexec_b64 s[20:21], s[6:7]",
            "s_cselect_b32 s32, 1, 0",
        ],
    );
    let and = m & first;
    let or = n | and;
    let xor = m ^ or;
    let and_not = m & !xor;
    let wr = n & !and_not;
    assert_eq!(and, m, "the high half alone is on");
    assert_eq!(
        [10, 12, 14, 16, 18, 20].map(|r| pair(&w, r)),
        [first, and, or, xor, wr, wr]
    );
    assert_eq!(w.exec(), n & !wr);
    assert_eq!([w.s(30), w.s(31), w.s(32)], [1, 1, 0]);
}

#[test]
fn bpermute_reaches_across_the_halves() {
    let exec = !(1u64 << 5);
    let mut w = wave(3, exec);
    fill(&mut w, 0, |l| 4 * (63 - l) + 64 * 4 * (l % 2));
    fill(&mut w, 1, |l| 100 + l);
    fill(&mut w, 2, |_| 7);
    run(&mut w, &["ds_bpermute_b32 v2, v0, v1"]);
    for l in 0..64 {
        let want = match l {
            5 => 7,
            58 => 0,
            l => 163 - l,
        };
        assert_eq!(w.v(2, l as usize).unwrap(), want, "lane {l}");
    }
}

#[test]
fn lanes_past_31_are_read_and_written_by_number() {
    let mut w = wave(2, 1);
    fill(&mut w, 0, |l| 1000 + l);
    fill(&mut w, 1, |_| 0);
    w.set_sgpr(4, 45);
    w.set_sgpr(5, 64 + 33);
    w.set_sgpr(6, 0xabcd);
    run(
        &mut w,
        &[
            "v_readlane_b32 s8, v0, s4",
            "v_readlane_b32 s9, v0, s5",
            "v_readlane_b32 s10, v0, 63",
            "v_writelane_b32 v1, s6, s4",
            "v_writelane_b32 v1, s6, s5",
            "v_writelane_b32 v1, s6, 63",
        ],
    );
    assert_eq!([w.s(8), w.s(9), w.s(10)], [1045, 1033, 1063]);
    let written = |l: u32| if [33, 45, 63].contains(&l) { 0xabcd } else { 0 };
    assert_eq!(lanes(&w, 1), (0..64).map(written).collect::<Vec<_>>());
}

#[test]
fn memory_moves_a_value_for_each_of_64_lanes() {
    let va = 0x10000u64;
    let mut mem = Memory::default();
    mem.regions.push((va, vec![0xee; 4 * 64]));
    let mut lds = vec![0xee; 4 * 64];
    let mut w = wave(6, SOME);
    for (k, word) in stel_core::gc::v12_0_rsrc::raw_buffer(va, 4 * 64)
        .into_iter()
        .enumerate()
    {
        w.set_sgpr(4 + k as u8, word);
    }
    fill(&mut w, 0, |l| 4 * (63 - l));
    fill(&mut w, 1, |l| 0x1000 + l);
    for r in 2..6 {
        fill(&mut w, r, |_| 0);
    }
    run_in(
        &mut w,
        &[
            "buffer_store_b32 v1, v0, s[4:7], null offen",
            "buffer_load_b32 v2, v0, s[4:7], null offen",
            "ds_store_b32 v0, v1",
            "ds_load_b32 v3, v0",
            "scratch_store_b32 off, v1, off offset:8",
            "scratch_load_b32 v4, off, off offset:8",
        ],
        &mut mem,
        &mut lds,
    );
    let word = |bytes: &[u8], k: usize| u32::from_le_bytes(*bytes[4 * k..].first_chunk().unwrap());
    for l in 0..64 {
        let (is_on, slot) = (SOME >> l & 1 != 0, 63 - l);
        let stored = if is_on {
            0x1000 + l as u32
        } else {
            0xeeee_eeee
        };
        assert_eq!(word(&mem.regions[0].1, slot), stored, "buffer, lane {l}");
        assert_eq!(word(&lds, slot), stored, "lds, lane {l}");
        let loaded = if is_on { 0x1000 + l as u32 } else { 0 };
        let got = [2, 3, 4].map(|r| w.v(r, l).unwrap());
        assert_eq!(got, [loaded; 3], "lane {l}");
    }
}

#[test]
fn at_32_lanes_a_mask_is_one_register() {
    let mut w = Wave::new(WaveSize::W32, 2, false);
    set_pair(&mut w, EXEC_LO, 0xdead_beef_0000_ffff);
    set_pair(&mut w, VCC_LO, 0x1234_5678_0000_0000);
    fill(&mut w, 0, |l| l);
    fill(&mut w, 1, |_| 8);
    run(
        &mut w,
        &[
            "v_cmp_lt_u32 vcc_lo, v0, v1",
            "s_mov_b32 s8, 0",
            "s_mov_b32 exec_lo, 0",
            "s_cbranch_execnz on",
            "s_mov_b32 s8, 1",
            "on:",
            "s_and_b64 s[10:11], exec, vcc",
        ],
    );
    assert_eq!(pair(&w, VCC_LO), 0x1234_5678_0000_00ff);
    assert_eq!(w.s(8), 1);
    assert_eq!(pair(&w, 10), 0x1234_5678_0000_0000 & 0xdead_beef_0000_0000);
}

#[test]
fn a_wave_matrix_multiply_lays_its_matrices_over_64_lanes() {
    const BEGINS: [usize; 4] = [0, 8, 4, 12];
    let a = |r: usize, c: usize| ((r * 7 + c * 3) % 11) as u32;
    let b = |r: usize, c: usize| ((r * 5 + c) % 13) as u32;
    let acc = |r: usize, c: usize| (r * 16 + c) as u32;
    let bytes = |of: &dyn Fn(usize) -> u32| (0..4).fold(0, |x, k| x | of(k) << (8 * k));
    let mut w = wave(24, u64::MAX);
    for lane in 0..64 {
        let (line, begin) = (lane % 16, BEGINS[lane / 16]);
        w.set_vgpr(0, lane, bytes(&|k| a(line, begin + k)));
        w.set_vgpr(8, lane, bytes(&|k| b(begin + k, line)));
        (0..4).for_each(|k| w.set_vgpr(16 + k, lane, acc(begin + k, line)));
    }
    let line = "v_wmma_i32_16x16x16_iu8 v[16:19], v0, v8, v[16:19]";
    run(&mut w, &[line]);
    for (lane, k) in (0..64).flat_map(|l| (0..4).map(move |k| (l, k))) {
        let (r, c) = (BEGINS[lane / 16] + k, lane % 16);
        let want = (0..16).fold(acc(r, c), |t, j| t + a(r, j) * b(j, c));
        assert_eq!(w.v(16 + k, lane).unwrap(), want, "row {r} column {c}");
    }

    let words = assemble_at(WaveSize::W64, &[line.into()]);
    let mut prog = Program::new(Code::Words(&words), Fp::from_float_mode(0).unwrap());
    let mut env = Env {
        mem: &mut Memory::default(),
        lds: &mut [],
        approx: &mut Vec::new(),
    };
    let part = wave(24, u64::MAX >> 1).step(&mut prog, &mut env);
    assert!(matches!(part, Err(SimError::Unsupported(_))), "{part:?}");
}
