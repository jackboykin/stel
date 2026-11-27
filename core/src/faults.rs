//! Everything that can fail, failed once each: a call the host can fail (pci
//! config space, dma memory, a firmware file, a cpu view), and a command the
//! scheduler firmware can refuse or never answer, having carried it out or
//! not. Memory the card decodes cannot fail. The core must end what it was
//! doing with an error, and leave nothing behind.

use std::format;

use super::device::Device;
use super::mock::MockPlatform;
use super::schedule;

/// Bring-up ends in an error at each of its fallible calls, with its dma
/// memory given back and the card never touched where it must not be.
#[test]
fn bring_up_ends_at_each_platform_failure() {
    let clean = MockPlatform::new(false, false);
    let dev = Device::bring_up(clean.clone()).expect("cold bring-up");
    let calls = clean.fallible_calls();
    dev.shutdown().expect("shutdown");
    assert_eq!(clean.dma_live(), 0);

    for n in 0..calls {
        let mock = MockPlatform::new(false, false);
        mock.fail_at(n);
        let result = Device::bring_up(mock.clone());
        let call = mock.failed().expect("the failure was reached");
        let what = format!("with {call} failed (fallible call {n} of {calls})");
        assert!(result.is_err(), "bring-up went on {what}");
        assert_eq!(mock.dma_live(), 0, "dma memory was left behind {what}");
        mock.assert_never_violated();
    }
}

/// Through a schedule: each fallible call a seed's program makes is failed in
/// a run of its own. The invariants hold after every step, what no lost
/// client holds is given back by the end, and the card shuts down as a sound
/// one does. `STEL_FAULT` with `STEL_SEED` replays one such run.
///
/// The ordinary suite fails about a hundred of the calls, evenly spaced;
/// `STEL_FAULTS_EVERY=1`, as the gate's `faults` step sets it, fails each.
#[test]
fn a_schedule_keeps_its_invariants_past_each_platform_failure() {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    let only = number("STEL_FAULT");
    schedule::over_seeds(1, |seed, replaying| {
        let sound = schedule::run_until_closed(seed, None, None)?;
        let every = number("STEL_FAULTS_EVERY").unwrap_or(sound.faultable.len() as u64 / 100 + 1);
        for (i, &n) in sound.faultable.iter().enumerate() {
            if only.map_or(!(i as u64).is_multiple_of(every.max(1)), |only| only != n) {
                continue;
            }
            let ran = schedule::run_until_closed(seed, Some(n), None).and_then(|world| {
                let (mock, log) = world.shut_down()?;
                if mock.failed().is_none() {
                    return Err(format!("the failure was never reached\n{log}"));
                }
                if mock.dma_live() != 0 {
                    return Err(format!("dma memory was left behind\n{log}"));
                }
                mock.assert_all_hardware_invariants();
                Ok(log)
            });
            let log = ran.map_err(|broken| {
                format!(
                    "with fallible call {n} failed, {broken}\nreplay with STEL_SEED={seed} \
                     STEL_FAULT={n} cargo test -p stel-core each_platform_failure -- --nocapture"
                )
            })?;
            if replaying && only.is_some() {
                std::println!("{log}");
            }
        }
        Ok(())
    });
}
