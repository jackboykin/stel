//! `stel-conform`: stel's own conformance cases, run against any Vulkan
//! driver's library, with no loader and no other program between.
//!
//! ```text
//! stel-conform --icd LIB [--jobs N] [--seeds N] [--only PREFIX] [--timeout S] [--out DIR]
//!              [--streams DIR] [--no-draw]
//! stel-conform --icd LIB --case NAME       one case, its whole failure said
//! ```
//!
//! `--streams` names a directory of H.264 streams (`*.h264`), which the
//! `h264` family decodes, a case a stream in the order of their names.
//! Without it the family has no cases.

mod bc;
mod buffer;
mod clear;
mod draw;
mod h264;
mod image;
mod modifier;
mod seed;
mod sync;
mod vk;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

use vk::Gpu;

pub(crate) enum Verdict {
    Pass,
    Fail(String),
    Skip(String),
}

type Family = fn(&mut Gpu, u64) -> Result<Verdict, String>;
type Cases = fn(&Options) -> u64;

#[derive(Clone, Copy)]
struct FamilyEntry {
    name: &'static str,
    run: Family,
    cases: Cases,
}

const FAMILIES: [FamilyEntry; 11] = [
    FamilyEntry {
        name: "buffer",
        run: buffer::case,
        cases: seeded,
    },
    FamilyEntry {
        name: "image",
        run: image::case,
        cases: seeded,
    },
    FamilyEntry {
        name: "depth",
        run: image::depth,
        cases: seeded,
    },
    FamilyEntry {
        name: "planar",
        run: image::planar_case,
        cases: seeded,
    },
    FamilyEntry {
        name: "clear",
        run: clear::case,
        cases: seeded,
    },
    FamilyEntry {
        name: "clear_depth",
        run: clear::depth,
        cases: seeded,
    },
    FamilyEntry {
        name: "draw",
        run: draw::case,
        cases: drawn,
    },
    FamilyEntry {
        name: "bc",
        run: bc::case,
        cases: seeded,
    },
    FamilyEntry {
        name: "sync",
        run: sync::case,
        cases: seeded,
    },
    FamilyEntry {
        name: "h264",
        run: h264::case,
        cases: streamed,
    },
    FamilyEntry {
        name: "modifier",
        run: modifier::case,
        cases: seeded,
    },
];

/// The directory `--streams` names, and its streams.
static STREAMS: OnceLock<(String, Vec<PathBuf>)> = OnceLock::new();

fn seeded(o: &Options) -> u64 {
    o.seeds
}

fn drawn(o: &Options) -> u64 {
    if o.no_draw { 0 } else { o.seeds }
}

fn streamed(_: &Options) -> u64 {
    STREAMS.get().map_or(0, |(_, all)| all.len() as u64)
}

pub(crate) fn stream(n: u64) -> Option<(String, Result<Vec<u8>, String>)> {
    let path = STREAMS.get()?.1.get(usize::try_from(n).ok()?)?;
    let name = path.file_stem()?.to_string_lossy().into_owned();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    Some((name, bytes))
}

fn streams(dir: &str) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("--streams {dir}: {e}"))?;
    let mut all: Vec<PathBuf> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "h264"))
        .collect();
    all.sort();
    Ok(all)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WorkerSpec {
    shard: usize,
    of: usize,
    from: usize,
}

struct Options {
    icd: String,
    jobs: usize,
    seeds: u64,
    only: String,
    timeout: Duration,
    out: String,
    no_draw: bool,
    case: Option<String>,
    worker: Option<WorkerSpec>,
}

fn main() -> ExitCode {
    match options().and_then(run) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("stel-conform: {e}");
            ExitCode::from(2)
        }
    }
}

fn options() -> Result<Options, String> {
    let mut o = Options {
        icd: String::new(),
        jobs: std::thread::available_parallelism().map_or(1, |n| n.get()),
        seeds: 1000,
        only: String::new(),
        timeout: Duration::from_secs(30),
        out: "target/conform".into(),
        no_draw: false,
        case: None,
        worker: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("{a} needs a value"));
        let number = |v: String| {
            v.parse::<u64>()
                .map_err(|_| format!("{a} takes a number, not {v}"))
        };
        match a.as_str() {
            "--icd" => o.icd = value()?,
            "--jobs" => o.jobs = number(value()?)?.max(1) as usize,
            "--seeds" => o.seeds = number(value()?)?,
            "--only" => o.only = value()?,
            "--timeout" => o.timeout = Duration::from_secs(number(value()?)?),
            "--out" => o.out = value()?,
            "--no-draw" => o.no_draw = true,
            "--case" => o.case = Some(value()?),
            "--streams" => {
                let dir = value()?;
                let all = streams(&dir)?;
                STREAMS
                    .set((dir, all))
                    .map_err(|_| "--streams is given once")?;
            }
            "--worker" => {
                let v = value()?;
                let n: Vec<usize> = v.split('/').filter_map(|x| x.parse().ok()).collect();
                let [shard, of, from] = n[..] else {
                    return Err(format!("--worker takes shard/of/from, not {v}"));
                };
                o.worker = Some(WorkerSpec { shard, of, from });
            }
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    if o.icd.is_empty() {
        return Err("--icd <the driver's library> is required".into());
    }
    Ok(o)
}

fn cases(o: &Options) -> Vec<String> {
    let all = FAMILIES
        .iter()
        .flat_map(|f| (0..(f.cases)(o)).map(move |s| format!("{}.{s}", f.name)));
    all.filter(|n| n.starts_with(&o.only)).collect()
}

fn run(o: Options) -> Result<bool, String> {
    if let Some(WorkerSpec { shard, of, from }) = o.worker {
        let mine: Vec<String> = cases(&o)
            .into_iter()
            .skip(shard)
            .step_by(of)
            .skip(from)
            .collect();
        return work(&o.icd, &mine).map(|()| true);
    }
    if let Some(name) = &o.case {
        let mut gpu = Gpu::open(&o.icd)?;
        let (status, said) = one(&mut gpu, name);
        println!(
            "{name}: {status}{}",
            said.map(|s| format!("\n{s}")).unwrap_or_default()
        );
        return Ok(status == "pass");
    }
    lead(&o)
}

fn one(gpu: &mut Gpu, name: &str) -> (&'static str, Option<String>) {
    let parsed = name.rsplit_once('.').and_then(|(family, seed)| {
        let f = FAMILIES.iter().find(|entry| entry.name == family)?.run;
        Some((f, seed.parse::<u64>().ok()?))
    });
    let Some((family, seed)) = parsed else {
        return ("unknown", Some(format!("no case {name}")));
    };
    let outcome = family(gpu, seed);
    let reset = gpu.reset();
    match (outcome, reset) {
        (Ok(Verdict::Pass), Ok(())) => ("pass", None),
        (Ok(Verdict::Fail(why)), _) => ("fail", Some(why)),
        (Ok(Verdict::Skip(why)), Ok(())) => ("skip", Some(why)),
        (Err(why), _) | (Ok(Verdict::Pass | Verdict::Skip(_)), Err(why)) => ("refused", Some(why)),
    }
}

fn work(icd: &str, cases: &[String]) -> Result<(), String> {
    let mut gpu = Gpu::open(icd)?;
    let mut out = std::io::stdout().lock();
    for name in cases {
        let line = |out: &mut std::io::StdoutLock, l: String| {
            writeln!(out, "{l}").and_then(|()| out.flush())
        };
        line(&mut out, format!("> {name}")).map_err(|e| e.to_string())?;
        let start = Instant::now();
        let (status, said) = one(&mut gpu, name);
        let said = said.unwrap_or_default().replace('\n', " ");
        let took = start.elapsed().as_secs_f64();
        line(&mut out, format!("= {name} {status} {took:.6} {said}")).map_err(|e| e.to_string())?;
    }
    Ok(())
}

struct Worker {
    child: Child,
    done: usize,
    total: usize,
    within: Option<(String, Instant)>,
    alive: bool,
    /// How many workers the shard has had: what an earlier one said, as its
    /// output drains after it was replaced, is not this one's.
    generation: usize,
}

struct Said {
    shard: usize,
    generation: usize,
    line: Option<String>,
}

struct CaseResult {
    status: String,
    took: f64,
    said: String,
}

fn spawn(
    o: &Options,
    (shard, generation): (usize, usize),
    from: usize,
    tx: &mpsc::Sender<Said>,
) -> Result<Child, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{}/worker-{shard}.log", o.out))
        .map_err(|e| e.to_string())?;
    let streams = STREAMS.get().map(|(dir, _)| ["--streams", dir.as_str()]);
    let mut child = Command::new(me)
        .args([
            "--icd",
            &o.icd,
            "--seeds",
            &o.seeds.to_string(),
            "--only",
            &o.only,
        ])
        .args(["--worker", &format!("{shard}/{}/{from}", o.jobs)])
        .args(o.no_draw.then_some("--no-draw"))
        .args(streams.into_iter().flatten())
        .stdout(Stdio::piped())
        .stderr(log)
        .spawn()
        .map_err(|e| format!("spawning a worker: {e}"))?;
    let stdout = child.stdout.take().ok_or("a worker without its output")?;
    let tx = tx.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx
                .send(Said {
                    shard,
                    generation,
                    line: Some(line),
                })
                .is_err()
            {
                return;
            }
        }
        tx.send(Said {
            shard,
            generation,
            line: None,
        })
        .unwrap_or(());
    });
    Ok(child)
}

fn lead(o: &Options) -> Result<bool, String> {
    std::fs::create_dir_all(&o.out).map_err(|e| format!("{}: {e}", o.out))?;
    for shard in 0..o.jobs {
        std::fs::remove_file(format!("{}/worker-{shard}.log", o.out)).unwrap_or(());
    }
    let all = cases(o);
    let start = Instant::now();
    let (tx, rx) = mpsc::channel::<Said>();
    let mut workers = Vec::new();
    for shard in 0..o.jobs.min(all.len().max(1)) {
        let total = all.iter().skip(shard).step_by(o.jobs).count();
        let child = spawn(o, (shard, 0), 0, &tx)?;
        workers.push(Worker {
            child,
            done: 0,
            total,
            within: None,
            alive: true,
            generation: 0,
        });
    }
    let mut results: BTreeMap<String, CaseResult> = BTreeMap::new();
    while workers.iter().any(|w| w.alive) {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Said {
                shard: k,
                generation: g,
                ..
            }) if g != workers[k].generation => {}
            Ok(Said {
                shard: k,
                line: Some(line),
                ..
            }) => heard(&mut workers[k], &line, &mut results),
            Ok(Said {
                shard: k,
                line: None,
                ..
            }) => ended(o, k, &mut workers[k], &tx, &mut results, "crash")?,
            Err(_) => {}
        }
        for (k, w) in workers.iter_mut().enumerate() {
            let hung = w
                .within
                .as_ref()
                .is_some_and(|(_, t)| t.elapsed() > o.timeout);
            if hung {
                w.child.kill().unwrap_or(());
                ended(o, k, w, &tx, &mut results, "timeout")?;
            }
        }
    }
    write_results(o, &results, start.elapsed())
}

fn heard(w: &mut Worker, line: &str, results: &mut BTreeMap<String, CaseResult>) {
    if let Some(name) = line.strip_prefix("> ") {
        w.within = Some((name.to_string(), Instant::now()));
        return;
    }
    let Some(rest) = line.strip_prefix("= ") else {
        return;
    };
    let mut f = rest.splitn(4, ' ');
    let name = f.next().unwrap_or("");
    let status = f.next().unwrap_or("");
    let took = f.next().unwrap_or("");
    let said = f.next().unwrap_or("").to_string();
    results.insert(
        name.into(),
        CaseResult {
            status: status.into(),
            took: took.parse().unwrap_or(0.0),
            said,
        },
    );
    w.within = None;
    w.done += 1;
}

fn ended(
    o: &Options,
    k: usize,
    w: &mut Worker,
    tx: &mpsc::Sender<Said>,
    results: &mut BTreeMap<String, CaseResult>,
    how: &str,
) -> Result<(), String> {
    if !w.alive {
        return Ok(());
    }
    let status = w.child.wait().map_err(|e| e.to_string())?;
    if let Some((name, t)) = w.within.take() {
        let said = format!("the worker ended: {status}");
        results.insert(
            name,
            CaseResult {
                status: how.into(),
                took: t.elapsed().as_secs_f64(),
                said,
            },
        );
        w.done += 1;
    } else if w.done < w.total {
        return Err(format!(
            "worker {k} could not start: {status}; see {}/worker-{k}.log",
            o.out
        ));
    }
    w.alive = w.done < w.total;
    w.generation += 1;
    if w.alive {
        w.child = spawn(o, (k, w.generation), w.done, tx)?;
    }
    Ok(())
}

fn write_results(
    o: &Options,
    results: &BTreeMap<String, CaseResult>,
    wall: Duration,
) -> Result<bool, String> {
    let mut csv = String::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut busy = 0.0;
    for (name, CaseResult { status, took, said }) in results {
        csv += &format!("{name},{status},{took:.6},\"{}\"\n", said.replace('"', "'"));
        *counts.entry(status).or_default() += 1;
        busy += took;
    }
    std::fs::write(format!("{}/results.csv", o.out), csv).map_err(|e| e.to_string())?;
    let counts: Vec<String> = counts.iter().map(|(s, n)| format!("{s} {n}")).collect();
    println!(
        "{}; {:.1} s, {busy:.1} s in cases, {} workers",
        counts.join(", "),
        wall.as_secs_f64(),
        o.jobs
    );
    Ok(results
        .values()
        .all(|r| r.status == "pass" || r.status == "skip"))
}
