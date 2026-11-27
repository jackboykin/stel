//! Compare two run directories case by case, typed by the shader's layout.
//!
//! Integers and untyped bytes must match exactly. Floats are reported two
//! ways: bit-exact, and within a few ulps. The tolerance exists because the
//! two compilers may legally contract `a*b+c` into an fma or reassociate
//! nothing else (Vulkan allows contraction unless NoContraction is set), and
//! one rounding step on a sum of exact small values is at most an ulp or two
//! of the result; anything wider is a real difference. Any NaN equals any
//! NaN (payloads are not meaningful across compilers).

use std::collections::HashMap;
use std::path::Path;

use crate::case::{self, Case};
use crate::spv::Ty;

const F32_ULPS: i64 = 4;
const F16_ULPS: i64 = 1;

#[derive(Clone, Copy, PartialEq)]
enum Leaf {
    F32,
    F16,
    Int(u8),
}

fn statuses(dir: &Path) -> HashMap<String, String> {
    let text = std::fs::read_to_string(dir.join("status")).unwrap_or_default();
    let mut out = HashMap::new();
    for line in text.lines() {
        let mut w = line.splitn(3, ' ');
        if let (Some(k), Some(n)) = (w.next(), w.next())
            && k != "begin"
        {
            out.insert(
                n.to_string(),
                format!("{k} {}", w.next().unwrap_or("")).trim().to_string(),
            );
        }
    }
    out
}

fn leaves(t: &Ty, at: u32, limit: u32, out: &mut Vec<(u32, Leaf)>) {
    if at >= limit {
        return;
    }
    match t {
        Ty::Float { bits: 32 } => out.push((at, Leaf::F32)),
        Ty::Float { bits: 16 } => out.push((at, Leaf::F16)),
        Ty::Int { bits, .. } => out.push((at, Leaf::Int((bits / 8) as u8))),
        Ty::Bool => out.push((at, Leaf::Int(4))),
        Ty::Vector(e, n) => (0..*n).for_each(|i| leaves(e, at + i * e.size(), limit, out)),
        Ty::Array(e, n, stride) => {
            let stride = (*stride).max(e.size()).max(1);
            let n = n.unwrap_or((limit - at) / stride);
            (0..n).for_each(|i| leaves(e, at + i * stride, limit, out));
        }
        Ty::Struct(m) => m
            .iter()
            .for_each(|(o, mt, _)| leaves(mt, at + o, limit, out)),
        _ => {}
    }
}

fn ordered(bits: i64, sign: i64) -> i64 {
    if bits & sign != 0 {
        -(bits & (sign - 1))
    } else {
        bits
    }
}

fn leaf_eq(kind: Leaf, a: &[u8], b: &[u8]) -> (bool, bool) {
    if a == b {
        return (true, true);
    }
    match kind {
        Leaf::F32 => {
            let (x, y) = (
                f32::from_le_bytes(a.try_into().unwrap()),
                f32::from_le_bytes(b.try_into().unwrap()),
            );
            let sign = 1i64 << 31;
            let d = (ordered(x.to_bits() as i64, sign) - ordered(y.to_bits() as i64, sign)).abs();
            (false, (x.is_nan() && y.is_nan()) || d <= F32_ULPS)
        }
        Leaf::F16 => {
            let (x, y) = (
                u16::from_le_bytes([a[0], a[1]]) as i64,
                u16::from_le_bytes([b[0], b[1]]) as i64,
            );
            let nan = |v: i64| v & 0x7c00 == 0x7c00 && v & 0x3ff != 0;
            let d = (ordered(x, 1 << 15) - ordered(y, 1 << 15)).abs();
            (false, (nan(x) && nan(y)) || d <= F16_ULPS)
        }
        Leaf::Int(_) => (false, false),
    }
}

fn show(kind: Leaf, v: &[u8]) -> String {
    match kind {
        Leaf::F32 => {
            let x = f32::from_le_bytes(v.try_into().unwrap());
            format!("{x:e} ({:#010x})", x.to_bits())
        }
        Leaf::F16 => format!("f16 {:#06x}", u16::from_le_bytes([v[0], v[1]])),
        Leaf::Int(_) => v
            .iter()
            .rev()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
    }
}

struct Diff {
    leaves: usize,
    inexact: usize,
    beyond: usize,
    first: Option<String>,
}

fn diff_case(case: &Case, a: &[u8], b: &[u8]) -> Diff {
    let mut d = Diff {
        leaves: 0,
        inexact: 0,
        beyond: 0,
        first: None,
    };
    let mut base = 0u32;
    for buf in case.buffers.iter().filter(|x| x.binding.writable) {
        for elem in 0..buf.binding.count {
            let mut ls = Vec::new();
            leaves(&buf.binding.block, 0, buf.bytes, &mut ls);
            for (off, kind) in ls {
                let w = match kind {
                    Leaf::F32 => 4,
                    Leaf::F16 => 2,
                    Leaf::Int(n) => n as usize,
                };
                let at = (base + off) as usize;
                let (Some(x), Some(y)) = (a.get(at..at + w), b.get(at..at + w)) else {
                    continue;
                };
                d.leaves += 1;
                let (exact, close) = leaf_eq(kind, x, y);
                d.inexact += usize::from(!exact);
                d.beyond += usize::from(!close);
                if !close && d.first.is_none() {
                    let (s, bi) = (buf.binding.set, buf.binding.binding);
                    d.first = Some(format!(
                        "first at {s}.{bi}[{elem}] +{off:#x}: ref {} stel {}",
                        show(kind, x),
                        show(kind, y)
                    ));
                }
            }
            base += buf.bytes;
        }
    }
    if a.len() != b.len() {
        d.first = Some(format!("output sizes differ: {} vs {}", a.len(), b.len()));
        d.beyond += 1;
    }
    d
}

pub(crate) fn compare(args: &[String]) -> Result<u32, String> {
    let [r, t, paths @ ..] = args else {
        return Err("compare <ref dir> <test dir> <spv or dir>...".into());
    };
    let (rdir, tdir) = (Path::new(r), Path::new(t));
    let (rs, ts) = (statuses(rdir), statuses(tdir));
    let mut tally: HashMap<&str, u32> = HashMap::new();
    for p in case::spv_files(paths) {
        let case = Case::load(&p)?;
        let n = &case.name;
        let rstat = rs.get(n).map_or("absent", String::as_str);
        let tstat = ts.get(n).map_or("absent", String::as_str);
        let class = match (rstat.split(' ').next(), tstat.split(' ').next()) {
            (Some("ran"), Some("ran")) => {
                let a = std::fs::read(rdir.join(format!("{n}.bin"))).unwrap_or_default();
                let b = std::fs::read(tdir.join(format!("{n}.bin"))).unwrap_or_default();
                let d = diff_case(&case, &a, &b);
                let class = if d.inexact == 0 {
                    "exact"
                } else if d.beyond == 0 {
                    "close"
                } else {
                    "DIFFER"
                };
                println!(
                    "{class} {n}: {} leaves, {} not bit-exact, {} beyond tolerance{}",
                    d.leaves,
                    d.inexact,
                    d.beyond,
                    d.first.map(|f| format!("; {f}")).unwrap_or_default()
                );
                class
            }
            (Some("ran"), Some(k)) => {
                println!("{k} {n}: {tstat}");
                match k {
                    "refuse" => "refuse",
                    "hang" => "hang",
                    "fault" => "fault",
                    _ => "other",
                }
            }
            _ => {
                println!("noref {n}: ref {rstat}; stel {tstat}");
                "noref"
            }
        };
        *tally.entry(class).or_default() += 1;
    }
    let mut keys: Vec<_> = tally.into_iter().collect();
    keys.sort();
    println!(
        "totals: {}",
        keys.iter()
            .map(|(k, v)| format!("{k} {v}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(0)
}
