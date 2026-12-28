use alloc::vec::Vec;

use super::decode::{self, DecodeError, Inst};
use super::effects::collect_reads_writes;
use super::{flow, hazard, wait};
use crate::WaveSize;

pub(super) struct At<'a> {
    pub inst: &'a Inst,
    pub reads: &'a [u16],
    pub writes: &'a [u16],
    pub wave: WaveSize,
    pub drain: bool,
}

#[derive(Clone, Default)]
struct State {
    wait: wait::State,
    hazard: hazard::State,
}

pub(super) fn plan(
    code: &[u32],
    target: impl Fn(usize, u16) -> Option<usize>,
    drains: &[usize],
    wave: WaveSize,
) -> Result<Vec<(usize, u32)>, DecodeError> {
    let cfg = decode::build_cfg(code, target)?;
    let mut out = Vec::new();
    let mut ahead = Vec::new();
    let (mut reads, mut writes) = (Vec::new(), Vec::new());
    let join = |a: &mut State, b: &State| a.wait.join(&b.wait) | a.hazard.join(&b.hazard);
    flow(&cfg, join, |b, state: &mut State, last| {
        let blk = &cfg.blocks[b];
        for di in &cfg.insts[blk.start..blk.end] {
            collect_reads_writes(&di.inst, wave, &mut reads, &mut writes);
            let at = At {
                inst: &di.inst,
                reads: &reads,
                writes: &writes,
                wave,
                drain: drains.binary_search(&di.pc).is_ok(),
            };
            state.wait.step(&at, &mut ahead);
            state.hazard.step(&at, &mut ahead);
            let ahead = ahead.drain(..);
            if last {
                out.extend(ahead.map(|word| (di.pc, word)));
            }
        }
        Ok::<(), DecodeError>(())
    })?;
    out.sort_by_key(|&(pc, _)| pc);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::string::String;

    use super::*;
    use crate::gfx12::{hazardcheck, waitcheck};
    use crate::tests::assemble_at;

    fn accepted(code: &[u32], wave: WaveSize) -> bool {
        waitcheck::check(code, wave).is_ok() && hazardcheck::check(code, wave).is_ok()
    }

    fn asked_and_needed(text: &str, wave: WaveSize) -> (bool, bool) {
        let code = assemble_at(wave, text);
        let plan = plan(&code, decode::branch_target, &[], wave).unwrap();
        let mut settled = code.clone();
        for &(at, word) in plan.iter().rev() {
            settled.insert(at, word);
        }
        assert!(accepted(&settled, wave), "{text}");
        (!plan.is_empty(), !accepted(&code, wave))
    }

    #[test]
    fn a_wait_goes_where_the_checks_want_one_and_nowhere_else() {
        let first = "v_mov_b32_e32 v0, s4\n";
        let read = ["v_mov_b32_e32 v1, s4", "s_mov_b32 s6, s4"];
        for (read, safe) in read.into_iter().zip([11, 10]) {
            for between in 0..13 {
                let between_them = "s_mov_b32 s9, 0\n".repeat(between);
                let text = format!("{first}s_mov_b32 s4, 0\n{between_them}{read}\ns_endpgm");
                let wants = between < safe;
                assert_eq!(
                    asked_and_needed(&text, WaveSize::W32),
                    (wants, wants),
                    "{text}"
                );
            }
        }
        let reads = [
            (read[0], (true, true)),
            (read[1], (true, false)),
            ("s_mov_b32 s6, s5", (false, false)),
        ];
        for wrote in ["v_cmp_eq_u32_e64 s4, v1, v2", "v_readfirstlane_b32 s4, v1"] {
            for (read, wants) in reads {
                let text = format!("{first}{wrote}\n{read}\ns_endpgm");
                assert_eq!(asked_and_needed(&text, WaveSize::W32), wants, "{text}");
            }
        }
        let load = "s_load_b32 s4, s[0:1], 0\n";
        let text = format!("{load}{}\ns_endpgm", read[0]);
        assert_eq!(asked_and_needed(&text, WaveSize::W32), (true, true));
    }

    #[test]
    fn a_nop_goes_between_a_matrix_and_the_product_that_reads_it() {
        let product = |to: u8, a: u8, wave: WaveSize| {
            let (m, n) = if wave == WaveSize::W32 {
                (3, 7)
            } else {
                (1, 3)
            };
            let (am, tn) = (a + m, to + n);
            let b = 40 + m;
            format!("v_wmma_f32_16x16x16_f16 v[{to}:{tn}], v[{a}:{am}], v[40:{b}], v[{to}:{tn}]\n")
        };
        for wave in [WaveSize::W32, WaveSize::W64] {
            let n: u8 = if wave == WaveSize::W32 { 8 } else { 4 };
            for ((a, between), asks) in [
                ((0, ""), true),
                ((n - 1, ""), true),
                ((n, ""), false),
                ((0, "v_mov_b32_e32 v60, 0\n"), false),
                ((0, "s_mov_b32 s9, 0\n"), true),
            ] {
                let mut text = String::from(&product(0, 20, wave));
                text += between;
                text += &product(48, a, wave);
                text += "s_endpgm";
                assert_eq!(asked_and_needed(&text, wave), (asks, asks), "{text}");
            }
        }
    }
}
