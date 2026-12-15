//! Rebuild `coop/*.spv` with `glslangValidator -V --target-env vulkan1.3`;
//! a `.spv` beside a `.spvasm` with `spirv-as`. Every element is a small
//! whole number, so any summation order gives the same result.

use stel_compiler::WaveSize;
use stel_compiler::gfx12::decode::{Op, insts};

mod common;

type Matrix = [[f32; 16]; 16];

fn run(name: &str, slots: usize, wave: WaveSize) -> Vec<f32> {
    let words = common::run(&format!("coop/{name}"), [1, 1, 1], slots, wave);
    words.into_iter().map(f32::from_bits).collect()
}

fn held(wave: WaveSize) -> impl Iterator<Item = Held> {
    let begins: &[usize] = match wave {
        WaveSize::W32 => &[0, 8],
        WaveSize::W64 => &[0, 8, 4, 12],
    };
    let per = 16 / begins.len();
    let lanes = (0..16 * begins.len()).map(move |lane| (lane, begins[lane / 16]));
    lanes.flat_map(move |(lane, begin)| {
        (0..per).map(move |i| Held {
            lane,
            i,
            slot: lane * per + i,
            line: lane % 16,
            along: begin + i,
        })
    })
}

struct Held {
    lane: usize,
    i: usize,
    slot: usize,
    line: usize,
    along: usize,
}

fn matrix(of: impl Fn(usize, usize) -> f32) -> Matrix {
    core::array::from_fn(|r| core::array::from_fn(|c| of(r, c)))
}

fn mul_add(a: &Matrix, b: &Matrix, c: &Matrix) -> Matrix {
    matrix(|r, col| (0..16).fold(c[r][col], |t, k| t + a[r][k] * b[k][col]))
}

fn product() -> Matrix {
    let a = matrix(|r, c| (r * 3 + c) as f32 - 20.0);
    let b = matrix(|r, c| r as f32 - (c * 2) as f32 + 7.0);
    let c = matrix(|r, c| (r * 16 + c) as f32 * 0.5);
    mul_add(&a, &b, &c)
}

#[test]
fn halves_laid_out_by_rows_or_columns_multiply_onto_floats() {
    let want = product();
    type At = fn(usize, usize) -> usize;
    struct MatrixLayout {
        name: &'static str,
        slots: usize,
        at: At,
    }
    let layouts = [
        MatrixLayout {
            name: "rows",
            slots: 4 + 16 * 20,
            at: |r, c| 4 + r * 20 + c,
        },
        MatrixLayout {
            name: "columns",
            slots: 16 * 20,
            at: |r, c| c * 20 + r,
        },
    ];
    let cases = layouts
        .iter()
        .flat_map(|l| WaveSize::BOTH.map(|wave| (l, wave)));
    for (MatrixLayout { name, slots, at }, wave) in cases {
        let got = run(name, *slots, wave);
        for (r, c) in (0..16).flat_map(|r| (0..16).map(move |c| (r, c))) {
            assert_eq!(
                got[at(r, c)],
                want[r][c],
                "{name} at {wave:?} row {r} column {c}"
            );
        }
    }
}

#[test]
fn a_matrix_of_halves_is_stored_as_it_was_loaded() {
    for wave in WaveSize::BOTH {
        let got = run("store", 512, wave);
        for e in 0..256 {
            let want = e as f32 - 100.0;
            assert_eq!([got[e], got[256 + e]], [want, want], "{wave:?} element {e}");
        }
    }
}

#[test]
fn an_array_of_matrices_is_indexed_as_the_shader_runs() {
    let a = matrix(|r, c| ((r * 16 + c) % 23) as f32 - 11.0);
    let b = [
        matrix(|r, c| ((c * 16 + r) % 7) as f32 - 3.0),
        matrix(|r, c| ((c * 16 + r) % 5) as f32 + 1.0),
    ];
    let acc = [matrix(|_, _| 0.0), matrix(|_, _| 3.0)];
    for (d, wave) in (0..2).flat_map(|d| WaveSize::BOTH.map(|wave| (d, wave))) {
        let got = run("array", 512, wave);
        let want = mul_add(&a, &b[d], &acc[d]);
        for h in held(wave) {
            assert_eq!(
                got[d * 256 + h.slot],
                want[h.along][h.line],
                "{wave:?} matrix {d} lane {} element {}",
                h.lane,
                h.i
            );
        }
    }
}

#[test]
fn the_halves_of_a_matrix_are_written_and_read_one_by_one() {
    let half = |h: &Held| {
        let x = (h.lane * 8 + h.i) as f32 - 50.0;
        if h.i % 3 == 1 { -x } else { x }
    };
    for wave in WaveSize::BOTH {
        let got = run("halves", 512, wave);
        let mut rows = [0.0; 16];
        held(wave).for_each(|h| rows[h.line] += half(&h));
        for h in held(wave) {
            let at = format!("{wave:?} lane {} element {}", h.lane, h.i);
            assert_eq!(got[h.slot], half(&h), "{at}");
            assert_eq!(got[256 + h.slot], 9.0 * rows[h.along], "{at}, summed");
        }
    }
}

#[test]
fn a_loop_over_a_matrixs_length_is_flat() {
    for wave in WaveSize::BOTH {
        let got = run("scaled", 256, wave);
        for h in held(wave) {
            let want = (3 * (h.lane * 8 + h.i) * (h.i + 1)) as f32;
            assert_eq!(
                got[h.along * 16 + h.line],
                want,
                "{wave:?} lane {} element {}",
                h.lane,
                h.i
            );
        }
        let sh = common::compiled("coop/scaled", wave);
        let each = insts(&sh.code[..sh.exec_size / 4]).map(|i| i.unwrap_or_else(|e| panic!("{e}")));
        let branches =
            each.filter(|(_, i)| i.op.name().starts_with("s_cbranch") || i.op == Op::SBranch);
        assert_eq!(branches.count(), 0, "{wave:?}: a trip is branched to");
    }
}

type Ints = [[i32; 16]; 16];

#[test]
fn signed_bytes_by_unsigned_bytes_multiply_onto_ints() {
    let a = |r: usize, c: usize| ((r * 7 + c * 5) % 61) as i32 - 30;
    let b = |r: usize, c: usize| ((r * 13 + c * 29) % 256) as i32;
    let want: Ints = core::array::from_fn(|r| {
        core::array::from_fn(|c| {
            let acc = (r * 16 + c) as i32 - 100;
            (0..16).fold(acc, |t, k| t + a(r, k) * b(k, c))
        })
    });
    for wave in WaveSize::BOTH {
        let got = common::run("coop/bytes", [1, 1, 1], 256, wave);
        for (r, c) in (0..16).flat_map(|r| (0..16).map(move |c| (r, c))) {
            assert_eq!(
                got[r * 16 + c] as i32,
                want[r][c],
                "{wave:?} row {r} column {c}"
            );
        }
    }
}

#[test]
fn a_matrix_of_bytes_is_stored_as_it_was_loaded() {
    let stored = |wave| {
        let words = common::run("coop/store8", [1, 1, 1], 128, wave);
        let bytes = words.iter().flat_map(|w| w.to_le_bytes());
        (wave, bytes.map(|b| b as i8).collect::<Vec<i8>>())
    };
    let cells = || (0..16).flat_map(|r| (0..16).map(move |c| (r, c)));
    for ((wave, got), (r, c)) in WaveSize::BOTH
        .map(stored)
        .iter()
        .flat_map(|s| cells().map(move |at| (s, at)))
    {
        let want = (r * 16 + c) as i32 - 128;
        // The first matrix's lane holds a row, laid out by rows; the second's
        // a column, laid out across.
        let (along, across) = (got[r * 16 + c], got[256 + r * 16 + c]);
        assert_eq!(
            [along, across].map(i32::from),
            [want; 2],
            "{wave:?} row {r} column {c}"
        );
    }
}

#[test]
fn matrices_of_one_byte_each_multiply_onto_ints() {
    // The fills read 0xee bytes: 0xee & 0xfa unsigned, by -7, onto 0xee & 5.
    let want = 16 * 0xea * -7 + 4;
    for wave in WaveSize::BOTH {
        let got = common::run("coop/filled8", [1, 1, 1], 256, wave);
        for (e, &w) in got.iter().enumerate() {
            assert_eq!(w as i32, want, "{wave:?} element {e}");
        }
    }
}
