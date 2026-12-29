//! Random programs, compiled every way and checked against the interpreter.
//! `STEL_SEEDS=n` or `m..n` runs others than the first 200.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};

use stel_interp::program::{case, shrunk, stream};

use crate::bytes;

fn wrong(stream: &[u32]) -> Option<String> {
    [false, true].into_iter().find_map(|phis| {
        let run = || crate::right(&format!("phis {phis}"), &case(stream, phis));
        let failed = catch_unwind(AssertUnwindSafe(run)).err()?;
        let said = failed.downcast_ref::<String>().cloned();
        Some(said.unwrap_or_else(|| "a panic".into()))
    })
}

#[test]
fn programs_do_as_the_specification_says() {
    let asked = std::env::var("STEL_SEEDS").unwrap_or_else(|_| "200".into());
    let (from, to) = asked.split_once("..").unwrap_or(("0", &asked));
    let (from, to): (u64, u64) = (from.parse().unwrap(), to.parse().unwrap());
    let next = AtomicU64::new(from);
    let look = || {
        std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed))
            .take_while(|&seed| seed < to)
            .filter_map(|seed| Some((seed, wrong(&stream(seed))?)))
            .collect::<Vec<_>>()
    };
    let mut failed = std::thread::scope(|s| {
        let threads: Vec<_> = (0..8).map(|_| s.spawn(look)).collect();
        let failed = threads.into_iter().flat_map(|t| t.join().unwrap());
        failed.collect::<Vec<_>>()
    });
    failed.sort();
    let Some((seed, why)) = failed.first() else {
        return;
    };
    // A smaller program must fail the same way, not merely fail.
    let kind = |why: &str| -> String { why.chars().filter(|c| c.is_alphabetic()).collect() };
    let same = |s: &[u32]| wrong(s).is_some_and(|w| kind(&w) == kind(why));
    let small = shrunk(stream(*seed), same);
    let path = std::env::temp_dir().join(format!("stel-seed-{seed}"));
    for phis in [false, true] {
        let name = path.with_extension(format!("{}.spv", u8::from(phis)));
        std::fs::write(name, bytes(&case(&small, phis).spv)).unwrap();
    }
    panic!(
        "{} of seeds {from}..{to}: {failed:#?}\nseed {seed}, made small in {}.*.spv: {:?}",
        failed.len(),
        path.display(),
        wrong(&small),
    );
}
