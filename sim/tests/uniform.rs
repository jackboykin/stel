use stel_compiler::WaveSize;
use stel_compiler::gfx12::decode::Op;

use crate::Shader;

const LANES: u32 = 64;

fn run_at(name: &str, lanes: u32, wave: WaveSize) -> Vec<u32> {
    crate::run(&format!("uniform/{name}"), [1, 1, 1], lanes as usize, wave)
}

fn run(name: &str, lanes: u32) -> Vec<u32> {
    let [narrow, wide] = WaveSize::BOTH.map(|wave| run_at(name, lanes, wave));
    assert_eq!(narrow, wide, "{name}: 32 lanes against 64");
    narrow
}

fn masks(name: &str) -> bool {
    WaveSize::BOTH.into_iter().any(|wave| {
        let ops = Shader::new(&format!("uniform/{name}"), 1, 0)
            .at(wave)
            .ops()
            .concat();
        ops.iter().any(|op| {
            let saved = matches!(op, Op::SAndSaveexecB32 | Op::SAndSaveexecB64);
            saved || *op == Op::SCbranchExecz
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

/// By the `Modf` and `Frexp` that take a pointer, which glslang never writes.
#[test]
fn what_a_lane_writes_through_a_pointer_is_its_own() {
    let turns = |i, n| chain(i, n, |i, _| i.wrapping_mul(3).wrapping_add(4));
    for name in ["written", "written_o"] {
        for (i, got) in (0..).zip(run(name, 7 * LANES).as_chunks::<7>().0) {
            let x = i as f32 * 0.25;
            let exponent = if i == 0 {
                0
            } else {
                x.log2().floor() as i32 + 1
            };
            let (kept, rest) = if i % 3 == 0 {
                (x.trunc() + 100.0, x.fract())
            } else {
                (7.0, 0.0)
            };
            let table = [1.5, (x + 0.5).trunc(), 3.5, 4.5];
            let want = [
                turns(i, x as u32),
                turns(i, exponent.max(0) as u32),
                turns(i, x as u32 + 1),
                kept.to_bits(),
                table[i as usize % 4].to_bits(),
                (x.fract() + rest + (x + 0.5).fract()).to_bits(),
                (x / (exponent as f32).exp2()).to_bits(),
            ];
            assert_eq!(*got, want, "{name} lane {i}");
        }
    }
    let evens = (0..LANES).map(|i| if i % 2 == 0 { i } else { 0 });
    assert!(evens.eq(run("again", LANES)));
}
