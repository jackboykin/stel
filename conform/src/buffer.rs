use stel_vk_defs::{VK_WHOLE_SIZE, VkBufferCopy};

use crate::seed::Seed;
use crate::vk::{Buffer, Command, Gpu};
use crate::{Listed, Verdict};

const SIZES: [usize; 22] = [
    1, 2, 3, 4, 5, 7, 8, 63, 64, 65, 255, 256, 257, 4095, 4096, 4097, 65535, 65536, 65537, 262_143,
    262_144, 262_145,
];
const UPDATE_MOST: u64 = 65536;

/// Below `n`: half the time anywhere, half the time at an edge (the ends,
/// their neighbours, the middle), where offsets and lengths go wrong.
fn edge(s: &mut Seed, n: u64) -> u64 {
    if s.below(2) == 0 {
        return s.below(n);
    }
    let edges = [
        0,
        1,
        2,
        3,
        n / 2,
        n.saturating_sub(4),
        n.saturating_sub(2),
        n - 1,
    ];
    edges[s.below(edges.len() as u64) as usize].min(n - 1)
}

#[derive(Debug)]
enum Op {
    Copy {
        from: usize,
        to: usize,
        regions: Vec<[u64; 3]>,
    },
    Fill {
        to: usize,
        at: u64,
        bytes: u64,
        word: u32,
    },
    Update {
        to: usize,
        at: u64,
        data: Vec<u8>,
    },
}

fn draw(s: &mut Seed) -> (Vec<usize>, Vec<Op>) {
    let sizes: Vec<usize> = (0..s.below(3) + 1)
        .map(|_| SIZES[s.below(SIZES.len() as u64) as usize])
        .collect();
    let mut ops = Vec::new();
    for _ in 0..s.below(8) + 1 {
        let to = s.below(sizes.len() as u64) as usize;
        let size = sizes[to] as u64;
        match s.below(3) {
            0 => {
                let from = s.below(sizes.len() as u64) as usize;
                let regions = regions(s, sizes[from] as u64, size, from == to);
                if !regions.is_empty() {
                    ops.push(Op::Copy { from, to, regions });
                }
            }
            1 if size >= 4 => {
                let at = edge(s, size / 4) * 4;
                let left = (size - at) / 4;
                let bytes = if s.below(4) == 0 {
                    VK_WHOLE_SIZE
                } else {
                    (edge(s, left) + 1) * 4
                };
                let word = s.word();
                ops.push(Op::Fill {
                    to,
                    at,
                    bytes,
                    word,
                });
            }
            2 if size >= 4 => {
                let at = edge(s, size / 4) * 4;
                let most = ((size - at) / 4).min(UPDATE_MOST / 4);
                let words = edge(s, most) + 1;
                let data = s.bytes(words as usize * 4);
                ops.push(Op::Update { to, at, data });
            }
            _ => {}
        }
    }
    (sizes, ops)
}

/// Up to four copy regions `[from, to, bytes]` that keep to both buffers,
/// whose destinations do not meet, and, within one buffer, whose sources
/// meet no destination (`VUID-vkCmdCopyBuffer-pRegions-00117`).
fn regions(s: &mut Seed, from: u64, to: u64, same: bool) -> Vec<[u64; 3]> {
    let meets = |a: u64, n: u64, b: u64, m: u64| a < b + m && b < a + n;
    let mut out: Vec<[u64; 3]> = Vec::new();
    for _ in 0..(s.below(4) + 1) * 4 {
        if out.len() == 4 {
            break;
        }
        let bytes = edge(s, from.min(to)) + 1;
        let (src, dst) = (edge(s, from - bytes + 1), edge(s, to - bytes + 1));
        let clash = out.iter().any(|&[f, t, n]| {
            meets(dst, bytes, t, n)
                || (same && (meets(src, bytes, t, n) || meets(dst, bytes, f, n)))
        });
        if !clash && !(same && meets(src, bytes, dst, bytes)) {
            out.push([src, dst, bytes]);
        }
    }
    out
}

fn oracle(mut held: Vec<Vec<u8>>, ops: &[Op]) -> Vec<Vec<u8>> {
    for op in ops {
        match op {
            Op::Copy { from, to, regions } => {
                let source = held[*from].clone();
                for &[f, t, n] in regions {
                    let f = f as usize;
                    let t = t as usize;
                    let n = n as usize;
                    held[*to][t..t + n].copy_from_slice(&source[f..f + n]);
                }
            }
            Op::Fill {
                to,
                at,
                bytes,
                word,
            } => {
                let at = *at as usize;
                let end = if *bytes == VK_WHOLE_SIZE {
                    at + (held[*to].len() - at) / 4 * 4
                } else {
                    at + *bytes as usize
                };
                for (k, b) in held[*to][at..end].iter_mut().enumerate() {
                    *b = word.to_le_bytes()[k % 4];
                }
            }
            Op::Update { to, at, data } => {
                let at = *at as usize;
                held[*to][at..at + data.len()].copy_from_slice(data);
            }
        }
    }
    held
}

pub(crate) fn cases(_: &Gpu) -> Listed {
    crate::numbered(1000, case)
}

fn case(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
    let mut s = Seed::new(seed);
    let (sizes, ops) = draw(&mut s);
    let start: Vec<Vec<u8>> = sizes.iter().map(|&n| s.bytes(n)).collect();
    let mut buffers: Vec<Buffer> = Vec::new();
    for bytes in &start {
        let b = gpu.buffer(bytes.len())?;
        gpu.write(b, bytes);
        buffers.push(b);
    }
    let commands: Vec<Command> = ops.iter().map(|op| command(op, &buffers)).collect();
    let commands = through_secondaries(gpu, &mut s, commands)?;
    gpu.run(&commands)?;
    let want = oracle(start, &ops);
    for (k, (b, want)) in buffers.iter().zip(&want).enumerate() {
        let got = gpu.read(*b);
        if let Some(at) = got.iter().zip(want).position(|(g, w)| g != w) {
            let wrong = got.iter().zip(want).filter(|(g, w)| g != w).count();
            return Ok(Verdict::Fail(format!(
                "buffer {k} of {} bytes: {wrong} bytes wrong, the first at {at} ({:#04x}, not {:#04x}); sizes {sizes:?}, program {ops:?}",
                b.bytes, got[at], want[at]
            )));
        }
    }
    Ok(Verdict::Pass)
}

/// The same commands in the same order, runs of them each executed from a
/// secondary command buffer.
fn through_secondaries(
    gpu: &mut Gpu,
    s: &mut Seed,
    commands: Vec<Command>,
) -> Result<Vec<Command>, String> {
    let mut out = Vec::new();
    let mut left = commands.into_iter().peekable();
    while left.peek().is_some() {
        match s.below(4) as usize {
            0 => out.extend(left.next()),
            n => {
                let run: Vec<Command> = left.by_ref().take(n).collect();
                out.push(Command::Execute(gpu.secondary(&run)?));
            }
        }
    }
    Ok(out)
}

fn command(op: &Op, b: &[Buffer]) -> Command {
    match op {
        Op::Copy { from, to, regions } => Command::Copy {
            from: b[*from],
            to: b[*to],
            regions: regions
                .iter()
                .map(|&[from, to, size]| VkBufferCopy {
                    srcOffset: from,
                    dstOffset: to,
                    size,
                })
                .collect(),
        },
        Op::Fill {
            to,
            at,
            bytes,
            word,
        } => Command::Fill {
            to: b[*to],
            at: *at,
            bytes: *bytes,
            word: *word,
        },
        Op::Update { to, at, data } => Command::Update {
            to: b[*to],
            at: *at,
            data: data.clone(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawn_programs_keep_to_valid_usage() {
        for seed in 0..2000 {
            let (sizes, ops) = draw(&mut Seed::new(seed));
            for op in &ops {
                match op {
                    Op::Copy { from, to, regions } => {
                        for &[f, t, n] in regions {
                            assert!(
                                n > 0 && f + n <= sizes[*from] as u64 && t + n <= sizes[*to] as u64
                            );
                        }
                    }
                    Op::Fill { to, at, bytes, .. } => {
                        assert!(at % 4 == 0 && *at < sizes[*to] as u64);
                        assert!(
                            *bytes == VK_WHOLE_SIZE
                                || (bytes % 4 == 0 && at + bytes <= sizes[*to] as u64)
                        );
                    }
                    Op::Update { to, at, data } => {
                        assert!(at % 4 == 0 && data.len() % 4 == 0 && !data.is_empty());
                        assert!(
                            data.len() as u64 <= UPDATE_MOST
                                && at + data.len() as u64 <= sizes[*to] as u64
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_oracle_tells_a_shifted_copy() {
        let start = vec![(0..16).collect::<Vec<u8>>(), vec![0; 16]];
        let ops = [Op::Copy {
            from: 0,
            to: 1,
            regions: vec![[2, 4, 3]],
        }];
        let want = oracle(start, &ops);
        assert_eq!(&want[1][3..8], &[0, 2, 3, 4, 0]);
    }
}
