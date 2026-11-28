//! Everything that can fail, failed once each: a call the host can fail (pci
//! config space, dma memory, a firmware file, a cpu view), and a command the
//! scheduler firmware can refuse or never answer, having carried it out or
//! not. Memory the card decodes cannot fail. The core must end what it was
//! doing with an error, and leave nothing behind.

use std::format;
use std::vec::Vec;

use super::device::Device;
use super::mock::{MockPlatform, What, Which};
use super::schedule;

/// Bring-up ends in an error at each thing that can fail in it, each way it
/// can, with its dma memory given back and the card never touched where it
/// must not be.
#[test]
fn bring_up_ends_at_each_failure() {
    let clean = MockPlatform::new(false, false);
    let dev = Device::bring_up(clean.clone()).expect("cold bring-up");
    let choices = clean.choices();
    dev.shutdown().expect("shutdown");
    assert_eq!(clean.dma_live(), 0);

    for (n, choice) in (0..).zip(&choices) {
        if matches!(choice.what, What::Write(..)) {
            continue;
        }
        for way in 1..choice.ways {
            let mock = MockPlatform::new(false, false);
            mock.otherwise(Which::Number(n), way);
            let result = Device::bring_up(mock.clone());
            let what = format!("with {:?} gone way {way} (choice {n})", choice.what);
            assert_eq!(
                mock.went_otherwise(),
                Some(*choice),
                "never reached, {what}"
            );
            assert!(result.is_err(), "bring-up went on {what}");
            assert_eq!(mock.dma_live(), 0, "dma memory was left behind {what}");
            mock.assert_never_violated();
        }
    }
}

/// Through a schedule: each thing that can fail in a seed's program fails
/// in a run of its own, each way it can. The invariants hold after every
/// step, and the card shuts down as a sound one does. `STEL_CHOICE=n,way`
/// with `STEL_SEED` replays one such run.
///
/// The ordinary suite fails about a hundred of them, evenly spaced;
/// `STEL_FAULTS_EVERY=1`, as the gate's `faults` step sets it, fails each.
#[test]
fn a_schedule_keeps_its_invariants_past_each_failure() {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    let only = std::env::var("STEL_CHOICE").ok().map(|named| {
        let (n, way) = named.split_once(',').expect("STEL_CHOICE=n,way");
        (n.parse().expect("a number"), way.parse().expect("a way"))
    });
    schedule::over_seeds(1, |seed, replaying| {
        let sound = schedule::run_until_closed(seed, None)?;
        let cases: Vec<(u64, u64)> = (sound.program().into_iter())
            .filter(|(_, _, choice)| !matches!(choice.what, What::Program(..) | What::Write(..)))
            .flat_map(|(n, _, choice)| (1..choice.ways).map(move |way| (n, way)))
            .collect();
        let every = number("STEL_FAULTS_EVERY").unwrap_or(cases.len() as u64 / 100 + 1);
        for (i, &(n, way)) in (0..).zip(&cases) {
            if only.map_or(i % every.max(1) != 0, |only| only != (n, way)) {
                continue;
            }
            let other = Some((Which::Number(n), way));
            let ran = schedule::run_until_closed(seed, other).and_then(|world| {
                let (mock, log) = world.shut_down()?;
                if mock.went_otherwise().is_none() {
                    return Err(format!("the choice was never reached\n{log}"));
                }
                if mock.dma_live() != 0 {
                    return Err(format!("dma memory was left behind\n{log}"));
                }
                mock.assert_all_hardware_invariants();
                Ok(log)
            });
            let log = ran.map_err(|broken| {
                format!(
                    "with choice {n} gone way {way}, {broken}\nreplay with STEL_SEED={seed} \
                     STEL_CHOICE={n},{way} cargo test -p stel-core each_failure -- --nocapture"
                )
            })?;
            if replaying && only.is_some() {
                std::println!("{log}");
            }
        }
        Ok(())
    });
}
