//! `stel-codec-judge`: the codec crate against a suite of streams that
//! carry the checksum of every picture a decoder must give.
//!
//!   stel-codec-judge av1 <directory> <list> [--strike]
//!
//! `<directory>` holds each stream as `name.ivf` beside `name.ivf.md5`,
//! which has a line for each output picture: its MD5 and
//! `name.ivf-<width>x<height>-<number>.i420`.
//!
//! A stream passes when every picture has the suite's checksum. It is
//! refused when the decoder says a part of the specification is not written
//! yet, having given no wrong picture before that. Anything else is wrong.
//!
//! Nothing may be wrong. A stream that is refused must be in `<list>`, and a
//! stream in `<list>` must be refused: the list only shrinks, and `--strike`
//! takes out of it what now passes.

mod ivf;
mod md5;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use stel_codec::{Error, Picture, av1};

enum Outcome {
    Pass,
    Refused(&'static str),
    Wrong(String),
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let (directory, list, strike) = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["av1", directory, list] => (directory, list, false),
        ["av1", directory, list, "--strike"] => (directory, list, true),
        _ => {
            eprintln!("usage: stel-codec-judge av1 <directory> <list> [--strike]");
            return ExitCode::from(2);
        }
    };
    match judge(Path::new(directory), Path::new(list), strike) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::from(2)
        }
    }
}

fn judge(directory: &Path, list: &Path, strike: bool) -> Result<bool, String> {
    let read = |path: &Path| fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    let listed = String::from_utf8(read(list)?).map_err(|e| format!("{}: {e}", list.display()))?;
    let listed: Vec<&str> = listed.lines().collect();

    let mut names = Vec::new();
    for entry in fs::read_dir(directory).map_err(|e| format!("{}: {e}", directory.display()))? {
        let name = entry
            .map_err(|e| format!("{}: {e}", directory.display()))?
            .file_name();
        if let Some(name) = name.to_str().and_then(|name| name.strip_suffix(".ivf")) {
            names.push(name.to_owned());
        }
    }
    names.sort();

    let mut clean = true;
    let mut passed = 0;
    let mut refusals: BTreeMap<&str, usize> = BTreeMap::new();
    let mut still_listed = Vec::new();
    for name in &names {
        let stream = read(&directory.join(format!("{name}.ivf")))?;
        let sums = read(&directory.join(format!("{name}.ivf.md5")))?;
        let sums = String::from_utf8(sums).map_err(|e| format!("{name}.ivf.md5: {e}"))?;
        let is_listed = listed.contains(&name.as_str());
        match stream_outcome(&stream, &sums)? {
            Outcome::Pass => {
                passed += 1;
                if is_listed && !strike {
                    println!("{name}: passes, and is still in {}", list.display());
                    clean = false;
                }
            }
            Outcome::Refused(what) => {
                *refusals.entry(what).or_default() += 1;
                still_listed.push(name.as_str());
                if !is_listed {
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
        .filter(|name| !names.iter().any(|have| have == *name))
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
    println!("{passed:6} of {} pass", names.len());

    if strike && clean {
        let text: String = still_listed
            .iter()
            .map(|name| format!("{name}\n"))
            .collect();
        fs::write(list, text).map_err(|e| format!("{}: {e}", list.display()))?;
    }
    Ok(clean)
}

fn stream_outcome(stream: &[u8], sums: &str) -> Result<Outcome, String> {
    let mut expected = sums.lines().map(|line| {
        let (sum, name) = line.split_once("  ")?;
        let mut parts = name.rsplit('-');
        let (_number, size) = (parts.next()?, parts.next()?);
        let (width, height) = size.split_once('x')?;
        Some((
            sum,
            width.parse::<usize>().ok()?,
            height.parse::<usize>().ok()?,
        ))
    });
    let mut decoder = av1::Decoder::new(0);
    let mut given = 0;
    for (unit, data) in ivf::frames(stream)?.into_iter().enumerate() {
        let pictures = match decoder.temporal_unit(data) {
            Ok(pictures) => pictures,
            Err(Error::Refused(what)) => return Ok(Outcome::Refused(what)),
            Err(Error::Invalid(what)) => {
                return Ok(Outcome::Wrong(format!("temporal unit {unit}: {what}")));
            }
        };
        for picture in pictures {
            given += 1;
            let Some(line) = expected.next() else {
                return Ok(Outcome::Wrong(format!(
                    "picture {given} is one more than the suite has"
                )));
            };
            let (sum, width, height) =
                line.ok_or("a checksum line is not as the suite writes them")?;
            let luma = picture.planes.first().ok_or("a picture with no plane")?;
            if (luma.width, luma.height) != (width, height) {
                return Ok(Outcome::Wrong(format!(
                    "picture {given} is {}x{}, the suite's {width}x{height}",
                    luma.width, luma.height
                )));
            }
            if md5::md5(&bytes(&picture)) != sum {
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

/// A picture as the suite hashed it: plane after plane, a sample one byte,
/// or two with the low byte first when it has more than 8 bits.
fn bytes(picture: &Picture) -> Vec<u8> {
    let samples = picture.planes.iter().flat_map(|plane| &plane.samples);
    if picture.depth == 8 {
        samples.map(|&sample| sample as u8).collect()
    } else {
        samples.flat_map(|sample| sample.to_le_bytes()).collect()
    }
}
