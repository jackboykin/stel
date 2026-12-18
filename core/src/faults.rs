//! Everything that can fail, failed once each: a call the host can fail (pci
//! config space, dma memory, a firmware file, a cpu view), and a command the
//! scheduler firmware can refuse or never answer, having carried it out or
//! not. Memory the card decodes cannot fail. The core must end what it was
//! doing with an error, and leave nothing behind.

use std::collections::BTreeMap;
use std::format;
use std::panic::{self, AssertUnwindSafe};
use std::string::String;
use std::vec::Vec;

use super::device::Device;
use super::error::ErrorKind;
use super::iface::{Blocks, Engine, Interface, Local, MemType};
use super::mem::BLOCK_SIZE;
use super::mock::{MockPlatform, What, Which};
use super::pm4::HANG_MS;
use super::schedule;
use super::tests::{video_write, video_written};
use super::vcn::v5_0_0::VIDEO_IDLE_MS;

/// Failures bring-up goes on past, and why that is right.
const TOLERATED: &[(What, &str)] = &[(
    What::Host("pci_read_u32", 0x100),
    "a host that cannot reach extended config space fails its first read; the \
     core then knows of no resizable bar, and proves bar0 spans vram by reading it",
)];

/// Bring-up and shutdown, cold and warm, with each thing that can fail in
/// them failing each way it can. Bring-up ends in an error, unless the
/// failure is the card going as it finishes or one of `TOLERATED`; shutdown
/// ends; and either way the dma memory is given back, the card is never
/// touched where it must not be, and it is left as at power-on unless what
/// failed is the shutdown or a reset, or the card has gone.
#[test]
fn bring_up_and_shutdown_end_at_each_failure() {
    let mut went_on = [false; TOLERATED.len()];
    for warm in [false, true] {
        let clean = MockPlatform::new(warm, false);
        let dev = Device::bring_up(clean.clone()).expect("bring-up");
        let up = clean.choices_made();
        dev.shutdown().expect("shutdown");
        assert_eq!(clean.dma_live(), 0);
        assert_eq!(clean.errors(), [""; 0], "a clean bring-up logged errors");
        let (waits, missed) = clean.waits();
        assert!(
            waits > 0 && missed == 0,
            "a clean bring-up waited {waits} times, {missed} in vain"
        );
        clean.assert_as_at_power_on();

        for (n, choice) in (0..).zip(&clean.choices()) {
            if matches!(choice.what, What::Write(..)) {
                continue;
            }
            for way in 1..choice.ways {
                let mock = MockPlatform::new(warm, false);
                mock.otherwise(Which::Number(n), way);
                let came_up = Device::bring_up(mock.clone()).map(|dev| _ = dev.shutdown());
                let what = format!("with {:?} gone way {way} (choice {n})", choice.what);
                assert_eq!(mock.went_otherwise(), Some(*choice), "never reached {what}");
                let said = mock.errors();
                let failed = said
                    .iter()
                    .filter(|l| l.starts_with("bring-up failed"))
                    .count();
                match came_up {
                    Err(e) => assert!(
                        failed == 1 && said.contains(&format!("bring-up failed: {e}")),
                        "bring-up failed {what}, and logged {said:?}"
                    ),
                    Ok(()) => assert_eq!(failed, 0, "bring-up came up {what}, and logged {said:?}"),
                }
                let tolerated = TOLERATED.iter().position(|&(what, _)| what == choice.what);
                if let (Ok(()), Some(listed)) = (came_up, tolerated) {
                    went_on[listed] = true;
                }
                assert!(
                    came_up.is_err()
                        || n >= up
                        || matches!(choice.what, What::There(_))
                        || tolerated.is_some(),
                    "bring-up went on {what}"
                );
                assert_eq!(mock.dma_live(), 0, "dma memory was left behind {what}");
                mock.assert_never_violated();
                if n < up && choice.what != What::Reset && !mock.gone() {
                    mock.assert_as_at_power_on();
                }
            }
        }
    }
    for (&(what, _), went_on) in TOLERATED.iter().zip(went_on) {
        assert!(
            went_on,
            "{what:?} is not gone on past; take it off the list"
        );
    }
}

/// Writes on the video block's way that nothing notices never made, by
/// call and register, and why that is right.
const VIDEO_UNNOTICED: &[(&str, &str)] = &[
    (
        "mmio_write32 1a5d2",
        "the mock's tables sit below 4 GiB, so a context's high half already reads 0",
    ),
    (
        "mmio_write32 16292",
        "the smu's argument register already read 0",
    ),
    (
        "mmio_write32 1629a",
        "the mock's smu answers at once, so an answer not cleared first reads the same",
    ),
    (
        "mmio_write32 7eac",
        "start adopts UVD_RB_RPTR into UVD_RB_WPTR and wptr, so the circular ring still runs if RPTR stays where it was",
    ),
];

#[test]
fn the_video_block_ends_at_each_failure() {
    let work = |card: &mut Local<MockPlatform>| {
        let mem = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
        for jobs in [2, 1] {
            let queue = card.create_queue(Engine::Video)?;
            card.device().platform().run_gpu();
            for n in 0..jobs {
                let value = jobs * 10 + n;
                let ib = video_write(&mem, value);
                let job = card.submit(&queue, &[ib])?;
                // A hang is told, not waited for.
                if !card.wait(&queue, job, 1_000_000)? {
                    card.device().watch_video(HANG_MS)?;
                    return Err(ErrorKind::QueueTimeout.at("video job", job, queue.completed()));
                }
                let written = video_written(&mem);
                if written != value {
                    return Err(ErrorKind::Lost
                        .at("a video job's write", 0u8, written)
                        .want(value));
                }
            }
            card.destroy_queue(queue)?;
            for ms in [0, VIDEO_IDLE_MS] {
                card.device().watch_video(ms)?;
            }
        }
        card.free(mem)
    };
    let clean = MockPlatform::new(false, false);
    let mut card = Local::open(clean.clone()).expect("bring-up");
    let up = clean.choices_made();
    work(&mut card).expect("the video block runs its jobs");
    let done = clean.choices_made();
    card.close().expect("shutdown");
    assert_eq!(clean.dma_live(), 0);
    clean.assert_as_at_power_on();
    assert_eq!(clean.take_refused(), None);

    let mut kinds = BTreeMap::<String, (u64, u64)>::new();
    let choices = clean.choices();
    for (n, choice) in (0..).zip(&choices).take(done as usize).skip(up as usize) {
        for way in 1..choice.ways {
            let run = || {
                let mock = MockPlatform::new(false, false);
                mock.otherwise(Which::Number(n), way);
                let mut card = Local::open(mock.clone()).expect("bring-up");
                let worked = work(&mut card);
                let down = card.close();
                assert_eq!(mock.went_otherwise(), Some(*choice), "never reached");
                assert_eq!(mock.dma_live(), 0, "dma memory was left behind");
                mock.assert_never_violated();
                if !mock.gone() {
                    down.map(drop).expect("shutdown");
                    mock.assert_as_at_power_on();
                }
                worked.is_ok() && mock.take_refused().is_none()
            };
            match choice.what {
                What::Write(call, at, _) => {
                    let went_on = panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or(false);
                    let kind = match call {
                        "mmio_write32" => format!("{call} {at:x}"),
                        _ => call.into(),
                    };
                    let seen = kinds.entry(kind).or_default();
                    *(if went_on { &mut seen.1 } else { &mut seen.0 }) += 1;
                }
                What::There(_) => _ = run(),
                what => assert!(!run(), "the work went on with {what:?} gone way {way}"),
            }
        }
    }
    for (kind, (noticed, not)) in kinds {
        let listed = VIDEO_UNNOTICED.iter().any(|&(listed, _)| listed == kind);
        assert!(
            noticed > 0 || listed,
            "{kind}: none of {not} noticed never made; model what it does, or delete it \
             if the card does not need it"
        );
        assert!(
            noticed == 0 || !listed,
            "{kind} is noticed; take it off the list"
        );
    }
}

/// Through a schedule: each thing that can fail in a seed's program fails
/// in a run of its own, each way it can. The invariants hold after every
/// step, and the card shuts down as a sound one does, unless it has gone. `STEL_CHOICE=n,way`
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
            .filter(|pc| !matches!(pc.choice.what, What::Program(..) | What::Write(..)))
            .flat_map(|pc| (1..pc.choice.ways).map(move |way| (pc.number, way)))
            .collect();
        let every = number("STEL_FAULTS_EVERY").unwrap_or(cases.len() as u64 / 100 + 1);
        for (i, &(n, way)) in (0..).zip(&cases) {
            if only.map_or(i % every.max(1) != 0, |only| only != (n, way)) {
                continue;
            }
            let other = Some((Which::Number(n), way));
            let ran = schedule::run_until_closed(seed, other).and_then(|world| {
                let schedule::ShutDown {
                    platform: mock,
                    log,
                    down,
                } = world.shut_down();
                if mock.went_otherwise().is_none() {
                    return Err(format!("the choice was never reached\n{log}"));
                }
                if mock.dma_live() != 0 {
                    return Err(format!("dma memory was left behind\n{log}"));
                }
                // A card that has gone cannot be shut down as a sound one is.
                if !mock.gone() {
                    down.map_err(|e| format!("{e}\n{log}"))?;
                    mock.assert_as_at_power_on();
                }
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
