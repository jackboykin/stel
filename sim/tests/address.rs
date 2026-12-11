//! Memory a shader reaches by address, as rustingstrata reaches all of
//! its buffers. Rebuild `address/*.spv` with
//! `glslangValidator -V --target-env vulkan1.2`.

use stel_compiler::{PipelineLayoutDesc, compile_compute};
use stel_sim::{Buffer, Dispatch, run_compute};

const LANES: usize = 64;

fn words(bytes: &[u8]) -> Vec<u32> {
    let words = bytes.as_chunks::<4>().0.iter();
    words.map(|c| u32::from_le_bytes(*c)).collect()
}

/// The words `tests/address/{name}.spv` leaves of `mem`, which it is handed
/// the address of in its first two push words and `op` in the third.
fn run(name: &str, mem: &[u32], op: u32) -> Vec<u32> {
    let layout = PipelineLayoutDesc {
        sets: vec![],
        push_bytes: 16,
    };
    let path = format!("{}/tests/address/{name}.spv", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let sh = compile_compute(&words(&bytes), "main", &Default::default(), &layout)
        .unwrap_or_else(|e| panic!("{path}: {e}"));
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
    d.push = vec![at as u32, (at >> 32) as u32, op, 0];
    let out = run_compute(&sh, &d).unwrap_or_else(|e| panic!("{path}: {e:?}"));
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
