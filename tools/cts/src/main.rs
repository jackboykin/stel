//! Drive a conformance suite's own binaries over its cases, and judge.
//!
//!   stel-cts --suite DIR --out DIR --icd FILE | --egl FILE [--jobs N]
//!            [--timeout S] [--every N] [--expect LIST [--may-pass]]
//!            [--skips FILE]... [--flakes FILE] [--env K=V]...
//!            [--only PATTERN]... CASELIST...
//!   stel-cts --out DIR --expect LIST --strike [--flakes FILE] CASELIST...
//!
//! The driver is the one whose Vulkan manifest is given, or whose EGL
//! vendor file is. A case is run by the binary its name begins with, under
//! DIR/bin of the suite: `deqp-gles3` for `dEQP-GLES3.info.vendor`.
//!
//! A binary runs the cases it is given in one process and says each verdict
//! on its output, where the driver's own lines also go. So what the driver
//! said while a case ran is that case's, and a failure is kept with its
//! cause: the first thing the driver refused, or nothing, which is a wrong
//! answer and not a refusal.
//!
//! The cases are dealt in spans to as many processes as there are jobs. A
//! process that dies or stands still has ended the case it was on, `Crash`
//! or `Timeout`, and the rest of its span goes on in another. A span is
//! sized by what its cases took in the last run kept in DIR, so the longest
//! start first and no process is left a long tail.
//!
//! DIR gets results.csv, one line a case: its name, the suite's verdict, the
//! milliseconds it took, the kilobytes its process grew by while it ran, and
//! its cause. failed.log gets what the suite and the driver said for each
//! case that neither passed nor skipped.
//!
//! A pattern is a case's name, where `*` stands for any run of characters.
//! With --expect the run is judged: a case that fails must be in the list,
//! and a case there that runs must fail. A line of the list is a case, or a
//! group and `.*` for every case under it; a group says that each case
//! under it that runs fails, and one that skips is none of its business.
//! --flakes names cases that are run and not judged, --skips those that are
//! not run. With --may-pass a case of the list may pass too, which is for a
//! run of a driver that offers less than the list was written against.
//!
//! With --strike nothing is run: the list is written again by the results
//! DIR holds. A case seen to pass leaves it, and what is left is said in the
//! fewest groups that hold no case that passed or that the list did not
//! hold. A case that run did not reach stays as it was.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The suite's words for how a case ended, and the two this driver adds
/// for a process that died or stood still.
const VERDICTS: [&str; 12] = [
    "Pass",
    "Fail",
    "QualityWarning",
    "CompatibilityWarning",
    "Pending",
    "NotSupported",
    "ResourceError",
    "InternalError",
    "Crash",
    "Timeout",
    "Waiver",
    "DeviceLost",
];
const CRASH: &str = "Crash";
const TIMEOUT: &str = "Timeout";
const SKIPPED: &str = "NotSupported";

/// The seconds of cases a span holds, the cases it holds when no run has
/// timed them, and what a case no run has timed is taken to cost.
const SPAN_SECONDS: f32 = 4.0;
const SPAN_CASES: usize = 500;
const UNTIMED_MS: f32 = 0.05;

fn fine(verdict: &str) -> bool {
    matches!(
        verdict,
        "Pass" | "QualityWarning" | "CompatibilityWarning" | "Waiver"
    )
}

fn bad(verdict: &str) -> bool {
    !fine(verdict) && verdict != SKIPPED
}

struct Outcome {
    verdict: &'static str,
    ms: f32,
    grew_kb: u64,
    cause: String,
    reason: String,
}

/// Whether `name` is `pattern`, where `*` stands for any run of characters.
fn matches(pattern: &[u8], name: &[u8]) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if pattern.get(p) == Some(&b'*') {
            star = Some((p, n));
            p += 1;
        } else if pattern.get(p) == Some(&name[n]) {
            p += 1;
            n += 1;
        } else if let Some((at, taken)) = star {
            star = Some((at, taken + 1));
            p = at + 1;
            n = taken + 1;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == b'*')
}

fn patterns(files: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for file in files {
        let text = read(file)?;
        let lines = text.lines().map(str::trim);
        out.extend(
            lines
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(String::from),
        );
    }
    Ok(out)
}

fn any(patterns: &[String], name: &str) -> bool {
    patterns
        .iter()
        .any(|p| matches(p.as_bytes(), name.as_bytes()))
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The groups a case is under, widest first.
fn groups(name: &str) -> impl Iterator<Item = &str> {
    name.match_indices('.').map(|(at, _)| &name[..at])
}

/// The cases a run expects to fail: cases, and groups whole.
#[derive(Default)]
struct Expected {
    cases: HashSet<String>,
    groups: HashSet<String>,
}

impl Expected {
    fn read(path: &Path) -> Result<Self, String> {
        let mut expected = Self::default();
        for line in read(path)?.lines().map(str::trim).filter(|l| !l.is_empty()) {
            match line.strip_suffix(".*") {
                Some(group) => expected.groups.insert(group.into()),
                None => expected.cases.insert(line.into()),
            };
        }
        Ok(expected)
    }

    fn holds(&self, name: &str) -> bool {
        self.cases.contains(name) || groups(name).any(|g| self.groups.contains(g))
    }
}

/// A cause with what differs from case to case taken out of it: a number
/// standing alone, and the stage a compiler's refusal names.
fn alike(said: &str) -> String {
    let said = match (said.strip_prefix("compiler ("), said.find("): ")) {
        (Some(_), Some(at)) => format!("compiler{}", &said[at + 1..]),
        _ => said.to_owned(),
    };
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let bytes = said.as_bytes();
    let mut out = String::with_capacity(said.len());
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        while at < bytes.len() && word(bytes[at]) {
            at += 1;
        }
        if at == start {
            // One character that is no part of a word, whole.
            let end = (start + 1..=bytes.len())
                .find(|&e| said.is_char_boundary(e))
                .unwrap_or(bytes.len());
            out.push_str(&said[start..end]);
            at = end;
            continue;
        }
        let token = &said[start..at];
        let number = token.bytes().all(|c| c.is_ascii_digit())
            || token
                .strip_prefix("0x")
                .is_some_and(|hex| !hex.is_empty() && hex.bytes().all(|c| c.is_ascii_hexdigit()));
        let after_point = start > 0 && bytes[start - 1] == b'.';
        out.push_str(if number && !after_point { "N" } else { token });
    }
    out
}

/// The verdict a line of the suite's output gives, and its reason.
fn verdict(line: &[u8]) -> Option<(&'static str, String)> {
    let line = line.strip_prefix(b"  ")?.strip_suffix(b")")?;
    let space = line.iter().position(|&c| c == b' ')?;
    let word = VERDICTS.iter().find(|v| v.as_bytes() == &line[..space])?;
    let reason = line[space + 1..].strip_prefix(b"(")?;
    Some((word, String::from_utf8_lossy(reason).into_owned()))
}

/// One process of the suite on one span of cases, which it runs in order.
struct Process {
    child: Child,
    span: Vec<u32>,
    /// How many of the span's cases have ended.
    ended: usize,
    /// Whether the case at `ended` has begun, and when.
    began: Option<Instant>,
    text: Vec<u8>,
    cause: String,
    pending: Vec<u8>,
    high_kb: u64,
}

impl Process {
    /// How far the process's memory has risen past its highest so far.
    fn grown(&mut self) -> u64 {
        let status = std::fs::read_to_string(format!("/proc/{}/status", self.child.id()));
        let high = status.ok().and_then(|s| {
            let rest = s.split("VmHWM:").nth(1)?;
            rest.split_whitespace().next()?.parse::<u64>().ok()
        });
        let Some(high) = high else { return 0 };
        let grew = high.saturating_sub(self.high_kb);
        self.high_kb = high;
        grew
    }
}

struct Asked {
    suite: PathBuf,
    out: PathBuf,
    driver: Option<(&'static str, String)>,
    jobs: usize,
    timeout: Duration,
    every: usize,
    expect: Option<PathBuf>,
    strike: bool,
    may_pass: bool,
    skips: Vec<PathBuf>,
    flakes: Vec<PathBuf>,
    env: Vec<(String, String)>,
    only: Vec<String>,
    caselists: Vec<PathBuf>,
}

fn asked() -> Result<Asked, String> {
    let usage = "stel-cts --suite DIR --out DIR --icd FILE | --egl FILE [--jobs N] [--timeout S] \
                 [--every N] [--expect LIST [--may-pass]] [--skips FILE]... [--flakes FILE] \
                 [--env K=V]... [--only PATTERN]... CASELIST...\n\
                 stel-cts --out DIR --expect LIST --strike [--flakes FILE] CASELIST...";
    let mut asked = Asked {
        suite: PathBuf::new(),
        out: PathBuf::new(),
        driver: None,
        jobs: std::thread::available_parallelism().map_or(1, usize::from),
        timeout: Duration::from_secs(60),
        every: 1,
        expect: None,
        strike: false,
        may_pass: false,
        skips: Vec::new(),
        flakes: Vec::new(),
        env: Vec::new(),
        only: Vec::new(),
        caselists: Vec::new(),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} takes a value\n{usage}"));
        let number = |v: String| v.parse::<usize>().map_err(|e| format!("{v}: {e}"));
        match arg.as_str() {
            "--suite" => asked.suite = value()?.into(),
            // The suite is run from its own directory, where a relative
            // path would name another place.
            "--out" => {
                asked.out = std::path::absolute(value()?).map_err(|e| format!("--out: {e}"))?;
            }
            "--icd" => asked.driver = Some(("VK_DRIVER_FILES", value()?)),
            "--egl" => asked.driver = Some(("__EGL_VENDOR_LIBRARY_FILENAMES", value()?)),
            "--jobs" => asked.jobs = number(value()?)?.max(1),
            "--timeout" => asked.timeout = Duration::from_secs(number(value()?)? as u64),
            "--every" => asked.every = number(value()?)?.max(1),
            "--expect" => asked.expect = Some(value()?.into()),
            "--strike" => asked.strike = true,
            "--may-pass" => asked.may_pass = true,
            "--skips" => asked.skips.push(value()?.into()),
            "--flakes" => asked.flakes.push(value()?.into()),
            "--env" => {
                let pair = value()?;
                let (key, to) = pair.split_once('=').ok_or(format!("{pair}: no `=`"))?;
                asked.env.push((key.into(), to.into()));
            }
            "--only" => asked.only.push(value()?),
            flag if flag.starts_with('-') => return Err(usage.into()),
            _ => asked.caselists.push(arg.into()),
        }
    }
    let told = if asked.strike {
        asked.expect.is_some()
    } else {
        asked.driver.is_some() && !asked.suite.as_os_str().is_empty()
    };
    if asked.out.as_os_str().is_empty() || asked.caselists.is_empty() || !told {
        return Err(usage.into());
    }
    Ok(asked)
}

fn module(name: &str) -> &str {
    name.split_once('.').map_or(name, |(module, _)| module)
}

/// The cases cut into runs of about `SPAN_SECONDS`, each of one binary, the
/// costliest last.
fn spans(names: &[&str], took: &HashMap<String, f32>) -> Vec<Vec<u32>> {
    let each = SPAN_SECONDS / SPAN_CASES as f32;
    let mut out: Vec<(f32, Vec<u32>)> = Vec::new();
    let (mut span, mut cost) = (Vec::new(), 0.0);
    for (at, name) in (0u32..).zip(names) {
        let other = |&last: &u32| module(names[last as usize]) != module(name);
        if span.last().is_some_and(other) {
            out.push((std::mem::take(&mut cost), std::mem::take(&mut span)));
        }
        span.push(at);
        cost += match took.is_empty() {
            true => each,
            false => took.get(*name).copied().unwrap_or(UNTIMED_MS) / 1000.0,
        };
        if cost >= SPAN_SECONDS || span.len() >= 40 * SPAN_CASES {
            out.push((cost, std::mem::take(&mut span)));
            cost = 0.0;
        }
    }
    if !span.is_empty() {
        out.push((cost, span));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, span)| span).collect()
}

struct Run<'a> {
    names: &'a [&'a str],
    binaries: PathBuf,
    data: PathBuf,
    scratch: PathBuf,
    env: &'a [(String, String)],
    outcomes: Vec<Option<Outcome>>,
    failed: std::fs::File,
}

impl Run<'_> {
    fn start(
        &self,
        at: usize,
        span: Vec<u32>,
        tx: &mpsc::SyncSender<(usize, Option<Vec<u8>>)>,
    ) -> Result<Process, String> {
        let listed = self.scratch.join(format!("{at}.txt"));
        let mut text = String::new();
        for &case in &span {
            text.push_str(self.names[case as usize]);
            text.push('\n');
        }
        std::fs::write(&listed, text).map_err(|e| format!("{}: {e}", listed.display()))?;
        // The suite's output and the driver's go down one pipe, so a line of
        // the driver's falls among the lines of the case it was said in.
        let (mut reader, writer) = std::io::pipe().map_err(|e| format!("pipe: {e}"))?;
        let both = writer.try_clone().map_err(|e| format!("pipe: {e}"))?;
        let deqp = module(self.names[span[0] as usize]).to_ascii_lowercase();
        let deqp = self.binaries.join(deqp);
        let child = Command::new(&deqp)
            .arg(format!("--deqp-caselist-file={}", listed.display()))
            .arg("--deqp-log-filename=/dev/null")
            .arg("--deqp-log-images=disable")
            .arg("--deqp-log-shader-sources=disable")
            .arg(format!(
                "--deqp-shadercache-filename={}/{at}.cache",
                self.scratch.display()
            ))
            .arg("--deqp-shadercache-truncate=disable")
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            // The video cases open their streams from where they run.
            .current_dir(&self.data)
            .stdin(Stdio::null())
            .stdout(writer)
            .stderr(both)
            .spawn()
            .map_err(|e| format!("{}: {e}", deqp.display()))?;
        let tx = tx.clone();
        std::thread::spawn(move || {
            loop {
                let mut read = [0; 1 << 16];
                let got = reader.read(&mut read).unwrap_or(0);
                let ended = got == 0;
                if tx
                    .send((at, (!ended).then(|| read[..got].to_vec())))
                    .is_err()
                    || ended
                {
                    return;
                }
            }
        });
        Ok(Process {
            child,
            span,
            ended: 0,
            began: None,
            text: Vec::new(),
            cause: String::new(),
            pending: Vec::new(),
            high_kb: 0,
        })
    }

    /// The case a process is on has ended.
    fn end(&mut self, process: &mut Process, verdict: &'static str, reason: String) {
        let Some(began) = process.began.take() else {
            return;
        };
        let case = process.span[process.ended] as usize;
        process.ended += 1;
        if bad(verdict) {
            let name = self.names[case];
            let wrote = writeln!(self.failed, "Test case '{name}'..")
                .and_then(|()| self.failed.write_all(&process.text))
                .and_then(|()| self.failed.write_all(b"\n"));
            if let Err(e) = wrote {
                eprintln!("failed.log: {e}");
            }
        }
        // A case too short to have done anything is not asked what it grew
        // by, and what it did grow by falls to the next that is: asking is
        // the dearest thing done for a case, and most cases are that short.
        let ms = began.elapsed().as_secs_f32() * 1000.0;
        let grew_kb = if ms >= 1.0 { process.grown() } else { 0 };
        self.outcomes[case] = Some(Outcome {
            verdict,
            ms,
            grew_kb,
            cause: std::mem::take(&mut process.cause),
            reason,
        });
        process.text.clear();
    }

    /// A process's output has ended: the case it was on has crashed, and
    /// what it left of its span is given back. One that began no case ended
    /// as it prepared some group of them, which halving the span finds.
    fn left(&mut self, mut process: Process) -> Result<Vec<Vec<u32>>, String> {
        let status = process.child.wait().map_err(|e| format!("wait: {e}"))?;
        if process.began.is_some() {
            self.end(&mut process, CRASH, format!("the process ended, {status}"));
        } else if process.ended == 0 && process.span.len() > 1 {
            let half = process.span.split_off(process.span.len() / 2);
            return Ok(vec![process.span, half]);
        } else if process.ended == 0 {
            if self.outcomes.iter().all(Option::is_none) {
                let said = String::from_utf8_lossy(&process.text);
                return Err(format!("the suite ran no case:\n{said}"));
            }
            process.began = Some(Instant::now());
            self.end(&mut process, CRASH, "the process ended before it".into());
        }
        let more = process.ended < process.span.len();
        let more = more.then(|| process.span.split_off(process.ended));
        Ok(more.into_iter().collect())
    }

    /// End a process whose case has stood past its time. Its end comes down
    /// the pipe, and the rest of its span goes on from there.
    fn overdue(&mut self, process: &mut Process, timeout: Duration) {
        if !process.began.is_some_and(|b| b.elapsed() > timeout) {
            return;
        }
        if let Err(e) = process.child.kill() {
            eprintln!("kill: {e}");
        }
        let stood = format!("stood still for {} s", timeout.as_secs());
        self.end(process, TIMEOUT, stood);
    }

    /// Take what a process wrote, a line at a time.
    fn feed(&mut self, process: &mut Process, read: &[u8]) -> Result<(), String> {
        process.pending.extend_from_slice(read);
        let pending = std::mem::take(&mut process.pending);
        let mut lines = pending.split(|&c| c == b'\n');
        let last = lines.next_back().unwrap_or_default();
        for line in lines {
            let begun = line
                .strip_prefix(b"Test case '")
                .and_then(|l| l.strip_suffix(b"'.."));
            if let Some(name) = begun {
                // The suite runs a span in an order of its own.
                let left = &mut process.span[process.ended..];
                let found = left
                    .iter()
                    .position(|&c| self.names[c as usize].as_bytes() == name);
                let Some(found) = found else {
                    let name = String::from_utf8_lossy(name);
                    return Err(format!("the suite began {name}, which it was not given"));
                };
                left[..=found].rotate_right(1);
                process.began = Some(Instant::now());
                process.text.clear();
                process.cause.clear();
                continue;
            }
            process.text.extend_from_slice(line);
            process.text.push(b'\n');
            if process.cause.is_empty()
                && let Some(said) = line.strip_prefix(b"[stel-")
                && let Some(at) = said.iter().position(|&c| c == b']')
            {
                process.cause = alike(String::from_utf8_lossy(&said[at + 1..]).trim());
            }
            if process.began.is_some()
                && let Some((word, reason)) = verdict(line)
            {
                self.end(process, word, reason);
            }
        }
        process.pending = last.to_vec();
        Ok(())
    }
}

fn drive(
    asked: &Asked,
    names: &[&str],
    took: &HashMap<String, f32>,
) -> Result<Vec<Outcome>, String> {
    let data =
        std::env::var("STEL_VULKAN_CTS_DATA").map_err(|_| "STEL_VULKAN_CTS_DATA is not set")?;
    let scratch = asked.out.join("scratch");
    // What a run that was cut short left behind.
    if scratch.exists() {
        std::fs::remove_dir_all(&scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    }
    std::fs::create_dir_all(&scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    let failed = asked.out.join("failed.log");
    let mut env = asked.env.clone();
    env.extend(asked.driver.iter().map(|(k, v)| ((*k).into(), v.clone())));
    let mut run = Run {
        names,
        binaries: asked.suite.join("bin"),
        data: data.into(),
        scratch: scratch.clone(),
        env: &env,
        outcomes: names.iter().map(|_| None).collect(),
        failed: std::fs::File::create(&failed).map_err(|e| format!("{}: {e}", failed.display()))?,
    };
    let mut waiting = spans(names, took);
    let mut running: BTreeMap<usize, Process> = BTreeMap::new();
    // A process that writes faster than its lines are taken waits.
    let (tx, rx) = mpsc::sync_channel(4 * asked.jobs);
    let mut started = 0;
    let mut looked = Instant::now();
    while !waiting.is_empty() || !running.is_empty() {
        while running.len() < asked.jobs
            && let Some(span) = waiting.pop()
        {
            running.insert(started, run.start(started, span, &tx)?);
            started += 1;
        }
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok((at, Some(read))) => {
                if let Some(process) = running.get_mut(&at) {
                    run.feed(process, &read)?;
                }
            }
            Ok((at, None)) => {
                if let Some(process) = running.remove(&at) {
                    waiting.extend(run.left(process)?);
                }
            }
            Err(_) => {}
        }
        if looked.elapsed() >= Duration::from_secs(1) {
            looked = Instant::now();
            for process in running.values_mut() {
                run.overdue(process, asked.timeout);
            }
        }
    }
    std::fs::remove_dir_all(&scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    let mut outcomes = Vec::with_capacity(names.len());
    for (name, outcome) in names.iter().zip(run.outcomes) {
        outcomes.push(outcome.ok_or(format!("{name} was never run"))?);
    }
    Ok(outcomes)
}

/// Write the list again by a run: what is still expected to fail, in the
/// fewest groups that hold nothing else that ran.
fn strike(
    path: &Path,
    expected: &Expected,
    every: &[&str],
    ran: &HashMap<&str, &str>,
    flakes: &[String],
) -> Result<(), String> {
    // The groups that hold a case which must not be expected to fail.
    let mut never: HashSet<&str> = HashSet::new();
    let mut held = Vec::new();
    for &name in every {
        let outcome = ran.get(name);
        if outcome.is_some_and(|&v| v == SKIPPED) || any(flakes, name) {
            continue;
        }
        if expected.holds(name) && !outcome.is_some_and(|&v| fine(v)) {
            held.push(name);
        } else {
            never.extend(groups(name));
        }
    }
    let mut written: HashSet<&str> = HashSet::new();
    let mut out = String::new();
    for name in held {
        let whole = groups(name).find(|g| !never.contains(g));
        if written.insert(whole.unwrap_or(name)) {
            out.push_str(whole.unwrap_or(name));
            out.push_str(if whole.is_some() { ".*\n" } else { "\n" });
        }
    }
    let lines = (expected.cases.len() + expected.groups.len(), written.len());
    println!("the list: {} lines where there were {}", lines.1, lines.0);
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

/// The commonest first, and by name among equals.
fn ranked(counts: HashMap<String, usize>) -> Vec<(String, usize)> {
    let mut ranked: Vec<_> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked
}

fn run() -> Result<bool, String> {
    let asked = asked()?;
    let mut every = Vec::new();
    for list in &asked.caselists {
        let text: &'static str = read(list)?.leak();
        every.extend(text.lines().map(str::trim).filter(|l| !l.is_empty()));
    }
    let skips = patterns(&asked.skips)?;
    let flakes = patterns(&asked.flakes)?;
    let chosen =
        |name: &&str| (asked.only.is_empty() || any(&asked.only, name)) && !any(&skips, name);
    let names: Vec<&str> = every
        .iter()
        .copied()
        .filter(chosen)
        .step_by(asked.every)
        .collect();

    std::fs::create_dir_all(&asked.out).map_err(|e| format!("{}: {e}", asked.out.display()))?;
    let results = asked.out.join("results.csv");
    if let (true, Some(list)) = (asked.strike, &asked.expect) {
        let last = read(&results)?;
        let pair = |line| {
            let mut fields = str::split(line, ',');
            Some((fields.next()?, fields.next()?))
        };
        let ran: HashMap<&str, &str> = last.lines().filter_map(pair).collect();
        strike(list, &Expected::read(list)?, &every, &ran, &flakes)?;
        return Ok(true);
    }
    // What took no time is most of the suite, and is not kept.
    let timed = |line: &str| {
        let mut fields = line.split(',');
        let name = fields.next()?;
        let ms = fields.nth(1)?.parse::<f32>().ok()?;
        (ms >= 0.5).then(|| (name.to_owned(), ms))
    };
    let last = std::fs::read_to_string(&results).unwrap_or_default();
    let took: HashMap<String, f32> = last.lines().filter_map(timed).collect();

    let began = Instant::now();
    let outcomes = drive(&asked, &names, &took)?;
    let wall = began.elapsed().as_secs_f32();

    let mut csv = String::new();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut causes: HashMap<String, usize> = HashMap::new();
    let (mut work, mut most) = (0.0, (0, ""));
    for (name, o) in names.iter().zip(&outcomes) {
        csv += &format!(
            "{name},{},{:.2},{},{}\n",
            o.verdict, o.ms, o.grew_kb, o.cause
        );
        *counts.entry(o.verdict).or_default() += 1;
        work += o.ms / 1000.0;
        most = most.max((o.grew_kb, name));
        if bad(o.verdict) {
            let cause = match o.cause.is_empty() {
                true => format!("(nothing refused) {}: {}", o.verdict, alike(&o.reason)),
                false => o.cause.clone(),
            };
            *causes.entry(cause).or_default() += 1;
        }
    }
    std::fs::write(&results, csv).map_err(|e| format!("{}: {e}", results.display()))?;

    let counts: Vec<String> = ranked(counts.into_iter().map(|(v, n)| (v.to_owned(), n)).collect())
        .into_iter()
        .map(|(verdict, n)| format!("{verdict}: {n}"))
        .collect();
    println!("{}", counts.join(" "));
    println!("{wall:.0} s on {} jobs, {work:.0} s of cases", asked.jobs);
    println!("most memory: {} M in {}", most.0 >> 10, most.1);
    for (cause, n) in ranked(causes).into_iter().take(30) {
        println!("{n:7} {cause}");
    }

    let Some(list) = &asked.expect else {
        return Ok(true);
    };
    let expected = Expected::read(list)?;
    let mut unexpected = String::new();
    for (name, o) in names.iter().zip(&outcomes) {
        let judged = o.verdict != SKIPPED && !any(&flakes, name);
        let listed = expected.holds(name);
        let passed_listed = listed && !bad(o.verdict) && !asked.may_pass;
        if judged && (passed_listed || !listed && bad(o.verdict)) {
            unexpected += &format!("{name},{}\n", o.verdict);
        }
    }
    let failures = asked.out.join("failures.csv");
    std::fs::write(&failures, &unexpected).map_err(|e| format!("{}: {e}", failures.display()))?;
    for line in unexpected.lines().take(40) {
        println!("unexpected: {line}");
    }
    Ok(unexpected.is_empty())
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("stel-cts: {why}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Expected, HashMap, alike, matches, spans, verdict};

    #[test]
    fn a_star_stands_for_any_run_of_characters() {
        let is = |pattern: &str, name: &str| matches(pattern.as_bytes(), name.as_bytes());
        assert!(is("a.b", "a.b"));
        assert!(!is("a.b", "a.bc"));
        assert!(is("a.*", "a.b.c"));
        assert!(is("*size*", "a.size.b"));
        assert!(is("a*c*e", "abcde") && is("a*c*e", "ace") && !is("a*c*e", "abde"));
        assert!(is("*", "") && !is("a", ""));
    }

    #[test]
    fn a_cause_loses_what_differs_from_case_to_case() {
        assert_eq!(alike("recording: 3d blits"), "recording: 3d blits");
        assert_eq!(
            alike("compiler (pixel): type 10 at 0x1f, %12 in v1.3"),
            "compiler: type N at N, %N in v1.3"
        );
    }

    #[test]
    fn a_verdict_is_the_suite_s_word_then_its_reason() {
        assert_eq!(verdict(b"  Pass (ok)"), Some(("Pass", "ok".into())));
        assert_eq!(verdict(b"  Passing (ok)"), None);
        assert_eq!(verdict(b" Pass (ok)"), None);
    }

    #[test]
    fn a_span_is_of_one_binary() {
        let names = ["dEQP-VK.a", "dEQP-VK.b", "dEQP-GLES2.a", "dEQP-GLES3.a"];
        let mut cut = spans(&names, &HashMap::new());
        cut.sort();
        assert_eq!(cut, [vec![0, 1], vec![2], vec![3]]);
    }

    #[test]
    fn a_group_of_the_list_holds_every_case_under_it() {
        let mut expected = Expected::default();
        expected.cases.insert("a.b.c".into());
        expected.groups.insert("a.d".into());
        assert!(expected.holds("a.b.c") && expected.holds("a.d.e.f"));
        assert!(!expected.holds("a.b") && !expected.holds("a.dd.e"));
    }
}
