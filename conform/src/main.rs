//! `stel-conform`: stel's own conformance cases, run against any Vulkan
//! driver's library, with no loader and no other program between.
//!
//! ```text
//! stel-conform --icd LIB [--jobs N] [--only PREFIX] [--timeout S] [--out DIR]
//!              [--streams DIR] [--no-draw]
//! stel-conform --icd LIB --case NAME       one case, its whole failure said
//! ```
//!
//! A family lists its cases from what the device offers. What the device
//! does not offer is said once, in `unoffered.txt`.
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

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

use vk::Gpu;

pub(crate) enum Verdict {
    Pass,
    Fail(String),
    Skip(String),
}

type Run = Box<dyn Fn(&mut Gpu) -> Result<Verdict, String>>;

pub(crate) struct Case {
    name: String,
    run: Run,
}

#[derive(Default)]
pub(crate) struct Listed {
    cases: Vec<Case>,
    unoffered: Vec<String>,
}

impl Listed {
    pub(crate) fn case(
        &mut self,
        name: String,
        run: impl Fn(&mut Gpu) -> Result<Verdict, String> + 'static,
    ) {
        self.cases.push(Case {
            name,
            run: Box::new(run),
        });
    }

    pub(crate) fn unoffered(&mut self, why: String) {
        self.unoffered.push(why);
    }
}

pub(crate) fn numbered(count: u64, run: fn(&mut Gpu, u64) -> Result<Verdict, String>) -> Listed {
    let mut l = Listed::default();
    for k in 0..count {
        l.case(k.to_string(), move |gpu| run(gpu, k));
    }
    l
}

type Lister = fn(&Gpu) -> Listed;

const FAMILIES: [(&str, Lister); 11] = [
    ("modifier", modifier::cases),
    ("image", image::colour_cases),
    ("depth", image::depth_cases),
    ("planar", image::planar_cases),
    ("clear", clear::cases),
    ("clear_depth", clear::depth_cases),
    ("bc", bc::cases),
    ("buffer", buffer::cases),
    ("sync", sync::cases),
    ("draw", draw::cases),
    ("h264", h264::cases),
];

/// The directory `--streams` names, and its streams.
static STREAMS: OnceLock<(String, Vec<PathBuf>)> = OnceLock::new();

pub(crate) fn streams() -> usize {
    STREAMS.get().map_or(0, |(_, all)| all.len())
}

pub(crate) fn stream(n: u64) -> Option<(String, Result<Vec<u8>, String>)> {
    let path = STREAMS.get()?.1.get(usize::try_from(n).ok()?)?;
    let name = path.file_stem()?.to_string_lossy().into_owned();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    Some((name, bytes))
}

fn read_streams(dir: &str) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("--streams {dir}: {e}"))?;
    let mut all: Vec<PathBuf> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "h264"))
        .collect();
    all.sort();
    Ok(all)
}

struct Options {
    icd: String,
    jobs: usize,
    only: String,
    timeout: Duration,
    out: String,
    no_draw: bool,
    case: Option<String>,
    worker: bool,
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
        only: String::new(),
        timeout: Duration::from_secs(30),
        out: "target/conform".into(),
        no_draw: false,
        case: None,
        worker: false,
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
            "--only" => o.only = value()?,
            "--timeout" => o.timeout = Duration::from_secs(number(value()?)?),
            "--out" => o.out = value()?,
            "--no-draw" => o.no_draw = true,
            "--case" => o.case = Some(value()?),
            "--streams" => {
                let dir = value()?;
                let all = read_streams(&dir)?;
                STREAMS
                    .set((dir, all))
                    .map_err(|_| "--streams is given once")?;
            }
            "--worker" => o.worker = true,
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    if o.icd.is_empty() {
        return Err("--icd <the driver's library> is required".into());
    }
    Ok(o)
}

fn list(gpu: &Gpu) -> (Vec<Case>, Vec<String>) {
    let mut cases = Vec::new();
    let mut unoffered = Vec::new();
    for (family, lister) in FAMILIES {
        let l = lister(gpu);
        cases.extend(l.cases.into_iter().map(|c| Case {
            name: format!("{family}.{}", c.name),
            run: c.run,
        }));
        unoffered.extend(l.unoffered.into_iter().map(|u| format!("{family}: {u}")));
    }
    (cases, unoffered)
}

fn run(o: Options) -> Result<bool, String> {
    if o.worker {
        return work(&o.icd).map(|()| true);
    }
    if let Some(name) = &o.case {
        return alone(&o.icd, name);
    }
    lead(&o)
}

fn alone(icd: &str, name: &str) -> Result<bool, String> {
    let mut gpu = Gpu::open(icd)?;
    let (cases, _) = list(&gpu);
    let (status, said) = match cases.iter().find(|c| c.name == name) {
        Some(case) => one(&mut gpu, case),
        None => ("unknown", Some(format!("no case {name} on this device"))),
    };
    println!(
        "{name}: {status}{}",
        said.map(|s| format!("\n{s}")).unwrap_or_default()
    );
    Ok(status == "pass")
}

fn one(gpu: &mut Gpu, case: &Case) -> (&'static str, Option<String>) {
    let outcome = (case.run)(gpu);
    let reset = gpu.reset();
    match (outcome, reset) {
        (Ok(Verdict::Pass), Ok(())) => ("pass", None),
        (Ok(Verdict::Fail(why)), _) => ("fail", Some(why)),
        (Ok(Verdict::Skip(why)), Ok(())) => ("skip", Some(why)),
        (Err(why), _) | (Ok(Verdict::Pass | Verdict::Skip(_)), Err(why)) => ("refused", Some(why)),
    }
}

fn work(icd: &str) -> Result<(), String> {
    let mut gpu = Gpu::open(icd)?;
    let (cases, _) = list(&gpu);
    let by_name: HashMap<&str, &Case> = cases.iter().map(|c| (c.name.as_str(), c)).collect();
    let mut out = std::io::stdout().lock();
    let mut say = |l: String| {
        writeln!(out, "{l}")
            .and_then(|()| out.flush())
            .map_err(|e| e.to_string())
    };
    say("ready".into())?;
    for name in std::io::stdin().lock().lines() {
        let name = name.map_err(|e| e.to_string())?;
        let start = Instant::now();
        let (status, said) = match by_name.get(name.as_str()) {
            Some(case) => one(&mut gpu, case),
            None => ("unknown", Some(format!("no case {name} on this device"))),
        };
        let said = said.unwrap_or_default().replace('\n', " ");
        let took = start.elapsed().as_secs_f64();
        say(format!("= {name} {status} {took:.6} {said}"))?;
    }
    Ok(())
}

struct Worker {
    child: Child,
    input: Option<ChildStdin>,
    within: Option<(String, Instant)>,
    /// How many workers the slot has had: what an earlier one said, as its
    /// output drains after it was replaced, is not this one's.
    generation: usize,
}

struct Said {
    slot: usize,
    generation: usize,
    line: Option<String>,
}

struct CaseResult {
    status: String,
    took: f64,
    said: String,
}

/// The lead's state: the cases not yet given out, and the slots.
struct Lead<'a> {
    o: &'a Options,
    tx: mpsc::Sender<Said>,
    waiting: VecDeque<String>,
    workers: Vec<Option<Worker>>,
    results: BTreeMap<String, CaseResult>,
}

impl Lead<'_> {
    fn spawn(&mut self, slot: usize, generation: usize) -> Result<(), String> {
        let o = self.o;
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(format!("{}/worker-{slot}.log", o.out))
            .map_err(|e| e.to_string())?;
        let streams = STREAMS.get().map(|(dir, _)| ["--streams", dir.as_str()]);
        let mut command = Command::new(me);
        command
            .args(["--icd", &o.icd, "--worker"])
            .args(streams.into_iter().flatten())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log);
        let mut child = command
            .spawn()
            .map_err(|e| format!("spawning a worker: {e}"))?;
        let stdout = child.stdout.take().ok_or("a worker without its output")?;
        let input = child.stdin.take();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let say = |line| {
                tx.send(Said {
                    slot,
                    generation,
                    line,
                })
            };
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if say(Some(line)).is_err() {
                    return;
                }
            }
            say(None).unwrap_or(());
        });
        self.workers[slot] = Some(Worker {
            child,
            input,
            within: None,
            generation,
        });
        Ok(())
    }

    /// Give the worker in `slot` its next case; with none left, it ends.
    fn feed(&mut self, slot: usize) -> Result<(), String> {
        let Some(w) = self.workers[slot].as_mut() else {
            return Ok(());
        };
        if let Some(name) = self.waiting.pop_front() {
            // An ended worker takes nothing; its end is heard, and the case
            // it was given is said to have crashed it.
            if let Some(i) = w.input.as_mut() {
                writeln!(i, "{name}").unwrap_or(());
            }
            w.within = Some((name, Instant::now()));
            return Ok(());
        }
        let mut gone = self.workers[slot].take().ok_or("no worker")?;
        drop(gone.input.take());
        gone.child.wait().map_err(|e| e.to_string())?;
        Ok(())
    }

    fn heard(&mut self, slot: usize, line: &str) -> Result<(), String> {
        let Some(w) = self.workers[slot].as_mut() else {
            return Ok(());
        };
        if line == "ready" {
            return self.feed(slot);
        }
        let Some(rest) = line.strip_prefix("= ") else {
            return Ok(());
        };
        let mut f = rest.splitn(4, ' ');
        let name = f.next().unwrap_or("");
        let status = f.next().unwrap_or("");
        let took = f.next().unwrap_or("");
        let said = f.next().unwrap_or("").to_string();
        self.results.insert(
            name.into(),
            CaseResult {
                status: status.into(),
                took: took.parse().unwrap_or(0.0),
                said,
            },
        );
        w.within = None;
        self.feed(slot)
    }

    /// The worker in `slot` has ended, `how`: the case it was within is
    /// so, and another takes the slot.
    fn ended(&mut self, slot: usize, how: &str) -> Result<(), String> {
        let Some(mut w) = self.workers[slot].take() else {
            return Ok(());
        };
        let status = w.child.wait().map_err(|e| e.to_string())?;
        let Some((name, t)) = w.within.take() else {
            let o = self.o;
            return Err(format!(
                "worker {slot} ended before it took a case: {status}; see {}/worker-{slot}.log",
                o.out
            ));
        };
        let said = format!("the worker ended: {status}");
        let took = t.elapsed().as_secs_f64();
        let status = how.into();
        self.results.insert(name, CaseResult { status, took, said });
        self.spawn(slot, w.generation + 1)
    }
}

fn lead(o: &Options) -> Result<bool, String> {
    std::fs::create_dir_all(&o.out).map_err(|e| format!("{}: {e}", o.out))?;
    let (cases, unoffered) = list(&Gpu::open(&o.icd)?);
    let ours = |n: &String| n.starts_with(&o.only) && !(o.no_draw && n.starts_with("draw."));
    let waiting: VecDeque<String> = cases.into_iter().map(|c| c.name).filter(ours).collect();
    let unoffered: String = unoffered.iter().map(|u| format!("{u}\n")).collect();
    std::fs::write(format!("{}/unoffered.txt", o.out), unoffered).map_err(|e| e.to_string())?;
    let slots = o.jobs.min(waiting.len());
    for slot in 0..o.jobs {
        std::fs::remove_file(format!("{}/worker-{slot}.log", o.out)).unwrap_or(());
    }
    let start = Instant::now();
    let (tx, rx) = mpsc::channel::<Said>();
    let mut lead = Lead {
        o,
        tx,
        waiting,
        workers: (0..slots).map(|_| None).collect(),
        results: BTreeMap::new(),
    };
    for slot in 0..slots {
        lead.spawn(slot, 0)?;
    }
    while lead.workers.iter().any(Option::is_some) {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Said {
                slot, generation, ..
            }) if lead.workers[slot]
                .as_ref()
                .is_none_or(|w| w.generation != generation) => {}
            Ok(Said {
                slot,
                line: Some(line),
                ..
            }) => lead.heard(slot, &line)?,
            Ok(Said {
                slot, line: None, ..
            }) => lead.ended(slot, "crash")?,
            Err(_) => {}
        }
        for slot in 0..slots {
            let Some(w) = lead.workers[slot].as_mut() else {
                continue;
            };
            let hung = w
                .within
                .as_ref()
                .is_some_and(|(_, t)| t.elapsed() > o.timeout);
            if hung {
                w.child.kill().unwrap_or(());
                lead.ended(slot, "timeout")?;
            }
        }
    }
    write_results(o, &lead.results, start.elapsed())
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
        "{}; {:.1} s, {busy:.1} s in cases, {} workers; \
         what the device does not offer is in {}/unoffered.txt",
        counts.join(", "),
        wall.as_secs_f64(),
        o.jobs,
        o.out
    );
    Ok(results
        .values()
        .all(|r| r.status == "pass" || r.status == "skip"))
}
