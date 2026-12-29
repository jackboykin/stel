//! stel-codec-judge <suite> <directory> <list> [--strike|--part]
//!
//! Decodes a suite's streams (`av1`, `argon` or `h264`) and compares the
//! pictures with the checksums or pictures that come with them.
//!
//! `<list>` names the streams the decoder refuses. A refused stream must be
//! listed and a listed one must be refused; `--strike` removes those that no
//! longer are. With `--part` the directory holds only part of the suite.

mod md5;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::{env, fs, panic, thread};

use md5::Md5;
use stel_codec::{Error, Picture, av1, h264, ivf};

#[derive(Clone, Copy)]
enum Suite {
    Vectors,
    Argon { annexb: bool },
    H264,
}

struct Case {
    name: String,
    suite: Suite,
    stream: PathBuf,
    sums: PathBuf,
}

impl Case {
    fn memory(&self) -> u64 {
        let size = |file: &Path| fs::metadata(file).map_or(0, |file| file.len());
        match self.suite {
            Suite::Vectors | Suite::Argon { .. } => (320 * size(&self.stream)).min(3 << 29),
            Suite::H264 => size(&self.stream) + size(&self.sums),
        }
    }
}

/// `scripts/held.sh` allows half of the machine. A quarter of that is left for
/// memory the allocator does not give back.
fn room() -> Result<u64, String> {
    let info = read(Path::new("/proc/meminfo"))?;
    let info = String::from_utf8_lossy(&info);
    let total = info
        .split_whitespace()
        .nth(1)
        .and_then(|kib| kib.parse::<u64>().ok());
    Ok(total.ok_or("/proc/meminfo has no MemTotal")? * 1024 / 8 * 3)
}

enum Outcome {
    Pass,
    Refused(&'static str),
    Wrong(String),
}

struct CliArgs<'a> {
    suite: &'a str,
    directory: &'a str,
    list: &'a str,
    flag: &'a str,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let cli = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [suite, directory, list] => CliArgs {
            suite,
            directory,
            list,
            flag: "",
        },
        [suite, directory, list, flag @ ("--strike" | "--part")] => CliArgs {
            suite,
            directory,
            list,
            flag,
        },
        _ => {
            eprintln!(
                "usage: stel-codec-judge av1|argon|h264 <directory> <list> [--strike|--part]"
            );
            return ExitCode::from(2);
        }
    };
    let (strike, part) = (cli.flag == "--strike", cli.flag == "--part");
    match judge(
        cli.suite,
        Path::new(cli.directory),
        Path::new(cli.list),
        strike,
        part,
    ) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::from(2)
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The names in a directory that end with `suffix`, without it, in order.
fn names(directory: &Path, suffix: &str) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(directory).map_err(|e| format!("{}: {e}", directory.display()))? {
        let name = entry
            .map_err(|e| format!("{}: {e}", directory.display()))?
            .file_name();
        if let Some(name) = name.to_str().and_then(|name| name.strip_suffix(suffix)) {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

fn cases(suite: &str, directory: &Path) -> Result<Vec<Case>, String> {
    let mut cases = Vec::new();
    match suite {
        "av1" => {
            for name in names(directory, ".ivf")? {
                cases.push(Case {
                    stream: directory.join(format!("{name}.ivf")),
                    sums: directory.join(format!("{name}.ivf.md5")),
                    suite: Suite::Vectors,
                    name,
                });
            }
        }
        "argon" => {
            for group in names(directory, "")? {
                let streams = directory.join(&group).join("streams");
                if !streams.is_dir() {
                    continue;
                }
                for name in names(&streams, ".obu")? {
                    cases.push(Case {
                        stream: streams.join(format!("{name}.obu")),
                        sums: directory
                            .join(&group)
                            .join("md5_ref")
                            .join(format!("{name}.md5")),
                        suite: Suite::Argon {
                            annexb: !group.contains("not_annexb"),
                        },
                        name: format!("{group}/{name}"),
                    });
                }
            }
        }
        "h264" => {
            for name in names(directory, ".h264")? {
                cases.push(Case {
                    stream: directory.join(format!("{name}.h264")),
                    sums: directory.join(format!("{name}.yuv")),
                    suite: Suite::H264,
                    name,
                });
            }
        }
        _ => return Err(format!("{suite}: no such suite")),
    }
    Ok(cases)
}

fn judge(
    suite: &str,
    directory: &Path,
    list: &Path,
    strike: bool,
    part: bool,
) -> Result<bool, String> {
    let listed = String::from_utf8(read(list)?).map_err(|e| format!("{}: {e}", list.display()))?;
    let listed: Vec<&str> = listed.lines().collect();
    let cases = cases(suite, directory)?;

    let room = room()?;
    let next = AtomicUsize::new(0);
    let in_flight = (Mutex::new(0), Condvar::new());
    let outcomes = Mutex::new(BTreeMap::new());
    thread::scope(|scope| {
        for _ in 0..thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| {
                while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let size = case.memory();
                    let Ok(mut held) = in_flight.0.lock() else {
                        return;
                    };
                    while *held > 0 && *held + size > room {
                        let Ok(woken) = in_flight.1.wait(held) else {
                            return;
                        };
                        held = woken;
                    }
                    *held += size;
                    drop(held);
                    let outcome = panic::catch_unwind(|| case_outcome(case))
                        .unwrap_or_else(|_| Ok(Outcome::Wrong("the decoder panicked".into())));
                    if let Ok(mut held) = in_flight.0.lock() {
                        *held -= size;
                    }
                    in_flight.1.notify_all();
                    if let Ok(mut outcomes) = outcomes.lock() {
                        outcomes.insert(case.name.as_str(), outcome);
                    }
                }
            });
        }
    });
    let mut outcomes = outcomes
        .into_inner()
        .map_err(|_| "a stream's judging panicked")?;

    let mut clean = true;
    let mut passed = 0;
    let mut refusals: BTreeMap<&str, usize> = BTreeMap::new();
    let mut still_listed = Vec::new();
    for case in &cases {
        let name = case.name.as_str();
        let is_listed = listed.contains(&name);
        match outcomes
            .remove(name)
            .ok_or("a stream's judging panicked")??
        {
            Outcome::Pass => {
                passed += 1;
                if is_listed && !strike {
                    println!("{name}: passes, and is still in {}", list.display());
                    clean = false;
                }
            }
            Outcome::Refused(what) => {
                *refusals.entry(what).or_default() += 1;
                if is_listed {
                    still_listed.push(name);
                } else {
                    println!("{name}: refused ({what}), and is not in {}", list.display());
                    clean = false;
                }
            }
            Outcome::Wrong(why) => {
                println!("{name}: wrong: {why}");
                clean = false;
            }
        }
    }
    for name in listed
        .iter()
        .filter(|name| !part && !cases.iter().any(|case| case.name == **name))
    {
        println!(
            "{name}: in {}, and not in {}",
            list.display(),
            directory.display()
        );
        clean = false;
    }

    let mut refusals: Vec<_> = refusals.into_iter().collect();
    refusals.sort_by_key(|&(what, count)| (usize::MAX - count, what));
    for (what, count) in refusals {
        println!("{count:6} refused: {what}");
    }
    println!("{passed:6} of {} pass", cases.len());

    if strike {
        let text: String = still_listed
            .iter()
            .map(|name| format!("{name}\n"))
            .collect();
        fs::write(list, text).map_err(|e| format!("{}: {e}", list.display()))?;
    }
    Ok(clean)
}

fn case_outcome(case: &Case) -> Result<Outcome, String> {
    let stream = read(&case.stream)?;
    let sums = || {
        String::from_utf8(read(&case.sums)?).map_err(|e| format!("{}: {e}", case.sums.display()))
    };
    match case.suite {
        Suite::Vectors => vectors_outcome(&stream, &sums()?),
        Suite::Argon { annexb } => argon_outcome(&stream, &sums()?, annexb),
        Suite::H264 => {
            let pictures = case.sums.exists().then(|| read(&case.sums)).transpose()?;
            Ok(h264_outcome(&stream, pictures.as_deref()))
        }
    }
}

/// What the decoder gave for one call, or the outcome that ends the stream.
fn decoded<T>(given: Result<T, Error>, at: usize) -> Result<T, Outcome> {
    given.map_err(|error| match error {
        Error::Refused(what) => Outcome::Refused(what),
        Error::Invalid(what) => Outcome::Wrong(format!("unit {at}: {what}")),
    })
}

struct Leaves {
    output: h264::Stored,
    began: usize,
    at: usize,
    bytes: usize,
    row: Option<usize>,
}

fn h264_syntax(stream: &[u8]) -> (Vec<Leaves>, Result<(), Error>) {
    let mut pictures = h264::Pictures::new();
    let mut macroblocks = h264::Macroblocks::new();
    let mut macroblock = Box::default();
    let mut parsing = true;
    let mut frames = [(0, 0); 17];
    let mut leaves: Vec<Leaves> = Vec::new();
    let mut leave = |output: &[h264::Stored], frames: &[(usize, usize); 17]| {
        for &output in output {
            let fields = output.fields.iter().filter(|&&leaves| leaves).count();
            let (frame_bytes, began) = frames[output.slot];
            let mut picture = Leaves {
                output,
                began,
                at: leaves.last().map_or(0, |last| last.at + last.bytes),
                bytes: frame_bytes * fields / 2,
                row: None,
            };
            if let Some(last) = leaves.last_mut()
                && (last.output.slot, last.began) == (output.slot, began)
                && last.row.is_none()
                && fields == 1
                && last.output.fields == output.fields.map(|leaves| !leaves)
            {
                last.bytes = frame_bytes;
                last.row = Some(usize::from(last.output.fields[1]));
                picture = Leaves {
                    at: last.at,
                    bytes: frame_bytes,
                    row: Some(usize::from(output.fields[1])),
                    ..picture
                };
            }
            leaves.push(picture);
        }
    };
    let mut syntax = || {
        for (at, unit) in h264::nal_units(stream).enumerate() {
            let step = pictures.nal_unit(unit?.nal_unit)?;
            leave(&step.output, &frames);
            let parameter_sets = (pictures.pic_parameter_set(), pictures.seq_parameter_set());
            let (Some(slice), (Some(pps), Some(sps))) = (&step.slice, parameter_sets) else {
                continue;
            };
            let (width, height) = sps.cropped_size();
            let (sub_width_c, sub_height_c) = match sps.chroma_format_idc {
                2 => (2, 1),
                3 => (1, 1),
                _ => (2, 2),
            };
            let samples = width as usize * height as usize
                + 2 * (width / sub_width_c) as usize * (height / sub_height_c) as usize;
            let deep = sps.bit_depth_luma_minus8.max(sps.bit_depth_chroma_minus8) > 0;
            let frame = &mut frames[slice.slot];
            frame.0 = samples * (1 + usize::from(deep));
            let first = pictures.frame_buffers()[slice.slot].first;
            let bottom = slice.header.bottom_field_flag;
            if slice.first && bottom.is_none_or(|bottom| first == usize::from(bottom)) {
                frame.1 = at;
            }
            if !parsing {
                continue;
            }
            if step.ended {
                macroblocks.end_picture()?;
            }
            match macroblocks.slice_data(slice, pps, sps) {
                Ok(mut slice_data) => while slice_data.macroblock(&mut macroblock)?.is_some() {},
                Err(Error::Refused(_)) => parsing = false,
                Err(invalid) => return Err(invalid),
            }
        }
        leave(&pictures.end_of_stream()?, &frames);
        if parsing {
            macroblocks.end_picture()?;
        }
        Ok(())
    };
    let ended = syntax();
    (leaves, ended)
}

fn h264_differs(mut picture: Picture, expected: &[u8], row: Option<usize>) -> Option<String> {
    if let [luma] = &picture.planes[..] {
        let (width, height) = (luma.width / 2, luma.height / 2);
        let chroma = Arc::new(stel_codec::Plane {
            width,
            height,
            samples: vec![1 << (picture.depth - 1); width * height],
        });
        picture.planes.extend([chroma.clone(), chroma]);
    }
    let sample_bytes = if picture.depth == 8 { 1 } else { 2 };
    let (first, step) = row.map_or((0, 1), |row| (row, 2));
    let mut rest = expected;
    let mut suite = Vec::new();
    for plane in &picture.planes {
        let row_bytes = plane.width * sample_bytes;
        let Some((rows, after)) = rest.split_at_checked(row_bytes * plane.height * step) else {
            return Some("is larger than the suite's".into());
        };
        let rows = rows.chunks_exact(row_bytes.max(1));
        suite.extend(rows.skip(first).step_by(step).flatten());
        rest = after;
    }
    let bytes = bytes(&picture);
    let differs = bytes.iter().zip(&suite).position(|(a, b)| a != b)?;
    let mut sample = differs / sample_bytes;
    let mut planes = picture.planes.iter().enumerate();
    let (component, plane) = planes.find(|(_, plane)| {
        let within = sample < plane.samples.len();
        sample -= if within { 0 } else { plane.samples.len() };
        within
    })?;
    let (x, y) = (sample % plane.width, sample / plane.width);
    let different = bytes.iter().zip(&suite).filter(|(a, b)| a != b).count();
    Some(format!(
        "differs from the suite's in {different} bytes, first in plane {component} at ({x}, {y})"
    ))
}

fn h264_outcome(stream: &[u8], expected: Option<&[u8]>) -> Outcome {
    let (leaves, ended) = h264_syntax(stream);
    match (ended, expected) {
        (Err(Error::Invalid(rule)), _) => return Outcome::Wrong(format!("invalid: {rule}")),
        (Ok(()), Some(expected)) => {
            let bytes = leaves.last().map_or(0, |last| last.at + last.bytes);
            if bytes != expected.len() {
                return Outcome::Wrong(format!(
                    "pictures of {bytes} bytes leave, and the suite's are {}",
                    expected.len()
                ));
            }
        }
        _ => {}
    }
    let suite =
        |leaves: &Leaves| Some((expected?.get(leaves.at..)?.get(..leaves.bytes)?, leaves.row));
    let mut decoder = h264::Decoder::new();
    let mut given = 0;
    let mut judge = |pictures: Vec<Picture>| {
        for picture in pictures {
            given += 1;
            let Some((expected, row)) = leaves.get(given - 1).and_then(suite) else {
                continue;
            };
            if let Some(differs) = h264_differs(picture, expected, row) {
                return Err(Outcome::Wrong(format!("picture {given} {differs}")));
            }
        }
        Ok(())
    };
    let mut units = h264::nal_units(stream).enumerate();
    let outcome = units.try_for_each(|(at, unit)| {
        let pictures = unit.and_then(|unit| decoder.nal_unit(unit.nal_unit));
        decoded(pictures, at)
            .and_then(&mut judge)
            .map_err(|outcome| (at, outcome))
    });
    match outcome {
        Ok(()) => {}
        Err((refused, Outcome::Refused(what))) => {
            for (output, picture) in decoder.waiting() {
                let later = leaves.iter().enumerate().skip(given);
                let Some((nth, (expected, row))) = later
                    .filter(|(_, leaves)| leaves.began < refused && leaves.output == output)
                    .find_map(|(nth, leaves)| Some((nth, suite(leaves)?)))
                else {
                    continue;
                };
                if let Some(differs) = h264_differs(picture, expected, row) {
                    return Outcome::Wrong(format!(
                        "picture {} {differs}, before unit {refused} is refused: {what}",
                        nth + 1
                    ));
                }
            }
            return Outcome::Refused(what);
        }
        Err((_, outcome)) => return outcome,
    }
    if let Err(outcome) = decoded(decoder.end_of_stream(), 0).and_then(&mut judge) {
        return outcome;
    }
    if given != leaves.len() {
        return Outcome::Wrong(format!(
            "{given} pictures leave, and the picture state alone has {}",
            leaves.len()
        ));
    }
    Outcome::Pass
}

struct ExpectedFrame<'a> {
    sum: &'a str,
    width: usize,
    height: usize,
}

fn vectors_outcome(stream: &[u8], sums: &str) -> Result<Outcome, String> {
    let mut expected = sums.lines().map(|line| {
        let (sum, name) = line.split_once("  ")?;
        let mut parts = name.rsplit('-');
        let (_number, size) = (parts.next()?, parts.next()?);
        let (width, height) = size.split_once('x')?;
        Some(ExpectedFrame {
            sum,
            width: width.parse::<usize>().ok()?,
            height: height.parse::<usize>().ok()?,
        })
    });
    let mut decoder = av1::Decoder::new(0, av1::Layers::Highest);
    let mut given = 0;
    for (unit, data) in ivf::frames(stream)?.into_iter().enumerate() {
        let mut pictures = Vec::new();
        let ended = decoder.units(data, &mut |picture| pictures.push(picture));
        if let Err(outcome) = decoded(ended, unit) {
            return Ok(outcome);
        }
        for picture in pictures {
            given += 1;
            let Some(line) = expected.next() else {
                return Ok(Outcome::Wrong(format!(
                    "picture {given} is one more than the suite has"
                )));
            };
            let frame = line.ok_or("a checksum line is not as the suite writes them")?;
            let luma = picture.planes.first().ok_or("a picture with no plane")?;
            if (luma.width, luma.height) != (frame.width, frame.height) {
                return Ok(Outcome::Wrong(format!(
                    "picture {given} is {}x{}, the suite's {}x{}",
                    luma.width, luma.height, frame.width, frame.height
                )));
            }
            let mut md5 = Md5::new();
            sign(&mut md5, &picture);
            if picture.planes.len() == 1 {
                let chroma = 2 * luma.width.div_ceil(2) * luma.height.div_ceil(2);
                md5.update(&samples(
                    picture.depth,
                    vec![1 << (picture.depth - 1); chroma],
                ));
            }
            if md5.finish() != frame.sum {
                return Ok(Outcome::Wrong(format!(
                    "picture {given} differs from the suite's"
                )));
            }
        }
    }
    if expected.next().is_some() {
        return Ok(Outcome::Wrong(format!(
            "{given} pictures, fewer than the suite has"
        )));
    }
    Ok(Outcome::Pass)
}

fn argon_outcome(stream: &[u8], sums: &str, annexb: bool) -> Result<Outcome, String> {
    let expected = sums
        .split_whitespace()
        .next()
        .ok_or("an empty checksum file")?;
    let mut decoder = av1::Decoder::new(0, av1::Layers::All);
    let mut md5 = Md5::new();
    let mut given = 0;
    let mut rest = stream;
    let mut unit = 0;
    while !rest.is_empty() {
        let mut give = |picture: Picture| {
            given += 1;
            sign(&mut md5, &picture);
        };
        let ended = if annexb {
            // Annex B: each temporal unit follows its size, 7 bits to a byte, low bits first.
            let length = rest
                .iter()
                .position(|byte| byte & 0x80 == 0)
                .ok_or("a size is cut short")?
                + 1;
            let size = rest[..length]
                .iter()
                .rev()
                .fold(0, |size, byte| size << 7 | usize::from(byte & 0x7f));
            let data = rest
                .get(length..length + size)
                .ok_or("a temporal unit is cut short")?;
            rest = &rest[length + size..];
            decoder.annexb_temporal_unit(data, &mut give)
        } else {
            let (data, after) =
                rest.split_at(temporal_unit_bytes(rest).ok_or("a unit is cut short")?);
            rest = after;
            decoder.units(data, &mut give)
        };
        if let Err(outcome) = decoded(ended, unit) {
            return Ok(outcome);
        }
        unit += 1;
    }
    if md5.finish() != expected {
        return Ok(Outcome::Wrong(format!(
            "the {given} pictures differ from the suite's"
        )));
    }
    Ok(Outcome::Pass)
}

/// The bytes of the temporal unit at the front of a low overhead stream:
/// up to the second unit of type 2, a temporal delimiter. A unit is a byte
/// of header with its type in bits 3 to 6, one more when bit 2 is set, a
/// size as in Annex B, and that many bytes.
fn temporal_unit_bytes(stream: &[u8]) -> Option<usize> {
    let mut at = 0;
    while at < stream.len() {
        let header = stream[at];
        if at > 0 && header >> 3 & 15 == 2 {
            break;
        }
        let size_at = at + 1 + usize::from(header >> 2 & 1);
        let length = stream
            .get(size_at..)?
            .iter()
            .position(|byte| byte & 0x80 == 0)?
            + 1;
        let size = stream[size_at..size_at + length]
            .iter()
            .rev()
            .fold(0, |size, byte| size << 7 | usize::from(byte & 0x7f));
        at = size_at + length + size;
    }
    (at <= stream.len()).then_some(at)
}

/// A picture as the suite hashed it: plane after plane, a sample one byte,
/// or two with the low byte first when it has more than 8 bits.
fn bytes(picture: &Picture) -> Vec<u8> {
    let planes = picture.planes.iter();
    samples(
        picture.depth,
        planes.flat_map(|plane| plane.samples.iter().copied()),
    )
}

fn sign(md5: &mut Md5, picture: &Picture) {
    for part in picture.planes.iter().flat_map(|p| p.samples.chunks(4096)) {
        md5.update(&samples(picture.depth, part.iter().copied()));
    }
}

fn samples(depth: u8, samples: impl IntoIterator<Item = u16>) -> Vec<u8> {
    let samples = samples.into_iter();
    if depth == 8 {
        samples.map(|sample| sample as u8).collect()
    } else {
        samples.flat_map(u16::to_le_bytes).collect()
    }
}
