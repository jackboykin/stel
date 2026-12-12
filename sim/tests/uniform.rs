//! Rebuild `uniform/*.spv` with `glslangValidator -V --target-env vulkan1.1`,
//! and `*_o.spv` with `-Os`, which reach the compiler as phis.

mod common;

use stel_compiler::gfx12::decode::{Op, insts};

const LANES: u32 = 64;

fn run(name: &str, lanes: u32) -> Vec<u32> {
    common::run(&format!("uniform/{name}"), [1, 1, 1], lanes as usize)
}

fn masks(name: &str) -> bool {
    let sh = common::compiled(&format!("uniform/{name}"));
    let each = insts(&sh.code[..sh.exec_size / 4]);
    let mut each = each.map(|i| i.unwrap_or_else(|e| panic!("{e}")).1.op);
    each.any(|op| matches!(op, Op::SAndSaveexecB32 | Op::SCbranchExecz))
}

fn chain(start: u32, count: u32, step: impl Fn(u32, u32) -> u32) -> u32 {
    (0..count).fold(start, step)
}

#[test]
fn a_bound_read_from_workgroup_memory_at_one_address_is_one_bound() {
    for name in ["shared", "shared_o"] {
        for (i, got) in (0..LANES).zip(run(name, LANES)) {
            let want = chain(i, 7, |acc, k| acc.wrapping_mul(31).wrapping_add(3 * k + 1));
            assert_eq!(got, want, "{name} lane {i}");
        }
        assert!(!masks(name), "{name}");
    }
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
