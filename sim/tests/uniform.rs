//! Rebuild `uniform/*.spv` with `glslangValidator -V --target-env vulkan1.1`,
//! and `*_o.spv` with `-Os`, which reach the compiler as phis.

mod common;

use stel_compiler::WaveSize;
use stel_compiler::gfx12::decode::{Op, insts};

const LANES: u32 = 64;

fn run_at(name: &str, lanes: u32, wave: WaveSize) -> Vec<u32> {
    common::run(&format!("uniform/{name}"), [1, 1, 1], lanes as usize, wave)
}

fn run(name: &str, lanes: u32) -> Vec<u32> {
    let [narrow, wide] = WaveSize::BOTH.map(|wave| run_at(name, lanes, wave));
    assert_eq!(narrow, wide, "{name}: 32 lanes against 64");
    narrow
}

fn masks(name: &str) -> bool {
    WaveSize::BOTH.into_iter().any(|wave| {
        let sh = common::compiled(&format!("uniform/{name}"), wave);
        let each = insts(&sh.code[..sh.exec_size / 4]);
        let mut each = each.map(|i| i.unwrap_or_else(|e| panic!("{e}")).1.op);
        each.any(|op| {
            let saved = matches!(op, Op::SAndSaveexecB32 | Op::SAndSaveexecB64);
            saved || op == Op::SCbranchExecz
        })
    })
}

fn chain(start: u32, count: u32, step: impl Fn(u32, u32) -> u32) -> u32 {
    (0..count).fold(start, step)
}

#[test]
fn a_bound_loaded_at_one_address_is_one_bound() {
    type Step = fn(u32, u32) -> u32;
    let cases = [
        (
            "shared",
            (|acc, k| acc.wrapping_mul(31).wrapping_add(3 * k + 1)) as Step,
        ),
        ("atomic", |acc, k| acc.wrapping_mul(7).wrapping_add(k)),
    ];
    for (base, step) in cases {
        for name in [base.to_string(), format!("{base}_o")] {
            for (i, got) in (0..LANES).zip(run(&name, LANES)) {
                assert_eq!(got, chain(i, 7, step), "{name} lane {i}");
            }
            assert!(!masks(&name), "{name}");
        }
    }
}

#[test]
fn a_subgroup_id_is_one_value_in_its_wave() {
    for size in WaveSize::BOTH {
        for (i, got) in (0..128).zip(run_at("wave", 128, size)) {
            let wave = i / size.lanes();
            let want = chain(i, wave + 1, |acc, _| acc.wrapping_mul(5).wrapping_add(wave));
            assert_eq!(got, want, "{size:?} lane {i}");
        }
    }
    assert!(!masks("wave"));
}

#[test]
fn what_only_some_lanes_set_still_differs_by_lane() {
    for name in ["kept", "kept_o"] {
        for (i, got) in (0..LANES).zip(run(name, LANES)) {
            let x = if i % 3 == 0 { 6 } else { 3 };
            let acc = chain(i, x, |acc, _| acc.wrapping_mul(3).wrapping_add(4));
            let n = (1..).find(|n| n * n > i).unwrap();
            assert_eq!(got, acc.wrapping_add(n * 1000), "{name} lane {i}");
        }
    }
}
