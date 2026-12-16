//! `stel-clock`: the card's own instructions timed by the card's own count.
//!
//! ```text
//! stel-clock kernels DIR 512 1
//! STEL_RAW_CODE=1 stel-diff run --loader $VULKAN_LOADER --icd hosts/drm/stel_icd.json --out OUT DIR
//! stel-clock read DIR OUT
//! ```
//!
//! A kernel is a few instructions in a loop, written with the compiler's
//! assembler and handed to the driver where a SPIR-V module goes
//! (`STEL_RAW_CODE`). The wave reads its SQ's cycle counter
//! (`HW_REG_SHADER_CYCLES_LO`) around segments of growing length, and the
//! slope is cycles a turn: it does not move with gfxclk, the host or the
//! dispatch, and a wave alone repeats to a thousandth of a cycle. Latency
//! is a chain of one kind, each reading the last; issue is six chains
//! woven. In a crowd the slope is wrong, as a wave waits in long pieces,
//! and `read` gives `stay` instead: the median wave's whole stay over the
//! instructions it ran.

mod kernels;

use std::path::Path;
use std::process::ExitCode;

const COPIES: usize = 32;
const SEGMENTS: usize = 4;
const SCRATCH_BYTES: usize = 4096;
const RECORD_BYTES: usize = 32;

struct Case {
    name: String,
    waves: u32,
    turns: u32,
    slots: usize,
}

fn cases(dir: &Path) -> Result<Vec<Case>, String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = e.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|x| x != "case") {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let first = |key| {
            let line = text.lines().find_map(|l| l.strip_prefix(key));
            let n = line.and_then(|l| l.split_whitespace().next()?.parse().ok());
            n.ok_or_else(|| format!("{}: no {key}", path.display()))
        };
        let slots = first("# slots ").map_or(COPIES, |n: u32| n.max(1) as usize);
        out.push(Case {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            waves: first("groups ")?,
            turns: first("push ")?,
            slots,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn slope(stamps: &[u32], turns: u32) -> (f64, f64) {
    let points: Vec<(f64, f64)> = stamps
        .windows(2)
        .enumerate()
        .map(|(i, w)| (f64::from(turns << i), f64::from(w[1].wrapping_sub(w[0]))))
        .collect();
    let n = points.len() as f64;
    let (sx, sy) = points
        .iter()
        .fold((0.0, 0.0), |(a, b), p| (a + p.0, b + p.1));
    let (mx, my) = (sx / n, sy / n);
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let sxx: f64 = points.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum();
    let per = sxy / sxx;
    let off = points
        .iter()
        .map(|p| ((my + per * (p.0 - mx) - p.1) / p.1).abs())
        .fold(0.0, f64::max);
    (per, off)
}

fn read(dir: &Path, out: &Path) -> Result<(), String> {
    println!("kernel\twaves\tcycles\tleast\tmost\toff\tstay");
    for case in cases(dir)? {
        let path = out.join(format!("{}.bin", case.name));
        let Ok(bytes) = std::fs::read(&path) else {
            println!("{}\t{}\tnot run", case.name, case.waves);
            continue;
        };
        let words: Vec<u32> = (bytes.as_chunks::<4>().0.iter())
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        let records = words.get(SCRATCH_BYTES / 4..).unwrap_or(&[]);
        let records = records
            .as_chunks::<{ RECORD_BYTES / 4 }>()
            .0
            .iter()
            .take(case.waves as usize);
        let waves: Vec<&[u32]> = records.map(|r| &r[..=SEGMENTS]).collect();
        let mut fits: Vec<(f64, f64)> = waves.iter().map(|w| slope(w, case.turns)).collect();
        fits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (Some(least), Some(most)) = (fits.first(), fits.last()) else {
            continue;
        };
        let mut stays: Vec<u32> = (waves.iter())
            .map(|w| w[SEGMENTS].wrapping_sub(w[0]))
            .collect();
        stays.sort_unstable();
        let slot = case.slots as f64;
        let slots = f64::from(case.turns) * f64::from((1u32 << SEGMENTS) - 1) * slot;
        println!(
            "{}\t{}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.3}",
            case.name,
            case.waves,
            fits[fits.len() / 2].0 / slot,
            least.0 / slot,
            most.0 / slot,
            fits[fits.len() / 2].1,
            f64::from(stays[stays.len() / 2]) / slots,
        );
    }
    Ok(())
}

fn write(dir: &Path, turns: u32, waves: &[u32]) -> Result<(), String> {
    let max_turns = u32::MAX >> (SEGMENTS - 1);
    if turns == 0 || turns > max_turns {
        return Err(format!("turns must be in 1..={max_turns}"));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let put = |name: String, bytes: &[u8]| {
        let path = dir.join(name);
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    };
    for k in kernels::all() {
        let words = kernels::module(&k)?;
        let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        for &w in waves {
            put(format!("{}.w{w}.spv", k.name), &code)?;
            put(
                format!("{}.w{w}.case", k.name),
                kernels::case(turns, w, k.slots).as_bytes(),
            )?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["kernels", dir, counts @ ..] => (counts.iter())
            .map(|n| n.parse().map_err(|_| format!("{n} is no count")))
            .collect::<Result<Vec<u32>, String>>()
            .and_then(|counts| match counts.as_slice() {
                [turns, waves @ ..] => write(Path::new(dir), *turns, waves),
                [] => Err("kernels needs the turns of the first segment".into()),
            }),
        ["read", dir, out] => read(Path::new(dir), Path::new(out)),
        _ => Err("usage: stel-clock kernels DIR TURNS WAVES.. | read DIR OUT".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            println!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
