//! Each write the driver makes to the card in a seed's program, dropped in
//! a run of its own. A dropped write is noticed when an invariant breaks,
//! the program's log changes, or the card does not shut down as a sound one
//! does. A kind of write no seed notices dropped is one the model does not
//! understand, or, on the card, one the driver does not need.
//!
//! A kind is a call, its register, and the kind of step that made it. One
//! listed as unnoticed may be cut otherwise, where a step makes one write
//! for more than one end: it may name the value written (`= 100`), say
//! `again` for a write of what the driver last wrote there, or both, and
//! leave the step out for every step. All it names is then unnoticed, and the rest
//! of the register's writes are counted without it.
//! The ordinary suite runs 32 seeds, `scripts/gate.sh seams N` N of them.

use std::collections::BTreeMap;
use std::format;
use std::panic::{self, AssertUnwindSafe};
use std::string::String;
use std::sync::Mutex;

use super::mock::{What, Which};
use super::schedule;

/// Whether anything noticed the program's `n`th write dropped.
fn noticed(seed: u64, n: u64, sound: &str) -> bool {
    let run = || {
        let Ok(world) = schedule::run_until_closed(seed, Some((Which::Number(n), 1))) else {
            return true;
        };
        if *world.log() != sound {
            return true;
        }
        world.shut_down().down.is_err()
    };
    panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or(true)
}

/// A kind of write: the call, the register or doorbell for those that name
/// one, and the kind of step that made it; or the listed kind that names
/// this write.
fn kind(call: &str, at: u64, val: u64, again: bool, step: &str) -> String {
    let what = match call {
        "mmio_write32" | "pci_write_u16" | "pci_write_u32" => format!("{call} {at:x}"),
        _ => call.into(),
    };
    let cuts = [
        Some(what.clone()),
        Some(format!("{what} = {val:x}")),
        again.then(|| format!("{what} again")),
        again.then(|| format!("{what} = {val:x} again")),
    ];
    let named = |cut: &String| {
        let stepped = format!("{cut} in {step}");
        (UNNOTICED.iter())
            .find_map(|&(listed, _)| (listed == cut || listed == stepped).then_some(listed))
    };
    match cuts.iter().flatten().find_map(named) {
        Some(listed) => listed.into(),
        None => format!("{what} in {step}"),
    }
}

/// Kinds of write no seed notices dropped, and why.
const UNNOTICED: &[(&str, &str)] = &[
    (
        "write_barrier in interrupt",
        "the interrupt ring's doorbell hands the card no memory; the barrier \
         before every doorbell is for the rings that do",
    ),
    (
        "vram_write64 in close",
        "a closing client's entries are cleared and its space destroyed next, \
         so no queue walks them again",
    ),
    (
        "mmio_write32 16292 again",
        "the smu's argument to a video power message, which the one before \
         it left the same, no program having read the metrics between; on \
         the card a display clock can come between too, and \
         `SetSoftMinByFreq` names its clock in the high half, which these \
         read as the instance",
    ),
    ("mmio_write32 a900 in unqueue", LOOKED_AGAIN),
    ("mmio_write32 30b3", LOOKED_AGAIN),
    ("mmio_write32 30d8", LOOKED_AGAIN),
    ("mmio_write32 c200", LOOKED_AGAIN),
    ("mmio_write32 3221", LOOKED_AGAIN),
    ("mmio_write32 31d3", LOOKED_AGAIN),
    ("mmio_write32 7e02 = 100", DYNAMIC_GATING),
    ("mmio_write32 7e02 = 101", DYNAMIC_GATING),
    (
        "mmio_write32 7eac",
        "the driver reads the video ring's read pointer back and starts there, \
         so the ring runs from wherever it stood; amdgpu writes it under \
         `FW_QUEUE_RING_RESET`, and what the firmware does with it beyond the \
         register is not known",
    ),
    (
        "mmio_write32 eef again",
        "the video doorbell's route, which the bus interface keeps while the \
         video block is gated: a power-up after the first writes what stands",
    ),
    (
        "vram_zero = 400 again in pass",
        "the psp's command buffer, zeroed before each command: the video \
         block powered up after a hang is loaded by the command the power-up \
         before it gave, which is the last the buffer held",
    ),
    (
        "vram_zero = a2000",
        "the video block's memory, zeroed at each power-up: the driver writes \
         every word of it the model reads, and what the firmware makes of \
         what else it finds there is not known",
    ),
];

const LOOKED_AGAIN: &str = "a look at which queue keeps others waiting, place by place, or the \
     taking of its place: for as long as it does there is another";

const DYNAMIC_GATING: &str = "amdgpu leaves dynamic gating before the smu gates the \
    block (`vcn_v5_0_0_stop_dpg_mode`); what gating it in that mode does is not \
    known, so the model has no rule for it";

#[test]
fn each_kind_of_write_dropped_is_noticed() {
    let kinds = Mutex::new(BTreeMap::<String, Option<String>>::new());
    schedule::over_seeds(32, |seed, _| {
        let sound = schedule::run_until_closed(seed, None)?;
        let log = sound.log();
        let mut last = BTreeMap::new();
        for pc in sound.program() {
            let What::Write(call, at, val) = pc.choice.what else {
                continue;
            };
            let again = last.insert((call, at), val) == Some(val);
            let prefix = format!("{}:", pc.step);
            let line = (log.lines())
                .find(|line| line.starts_with(&prefix))
                .unwrap_or("closing");
            let step = line.split(' ').nth(1).unwrap_or("closing");
            let key = kind(call, at, val, again, step);
            if kinds.lock().expect("no thread panics").get(&key) == Some(&None) {
                continue;
            }
            let seen = noticed(seed, pc.number, &log);
            let mut kinds = kinds.lock().expect("no thread panics");
            if seen {
                kinds.insert(key, None);
            } else {
                let example = format!(
                    "seed {seed} write {}, {at:x} = {val:x} in {line}",
                    pc.number
                );
                kinds.entry(key).or_insert(Some(example));
            }
        }
        Ok(())
    });
    let mut wrong = String::new();
    for (key, example) in kinds.into_inner().expect("no thread panics") {
        let listed = UNNOTICED.iter().any(|&(kind, _)| kind == key);
        match example {
            Some(example) if !listed => wrong += &format!("\n{key}: none noticed; {example}"),
            None if listed => wrong += &format!("\n{key}: listed, and noticed"),
            _ => {}
        }
    }
    assert!(
        wrong.is_empty(),
        "model what a write nothing notices dropped does, or delete it if the card \
         does not need it; take one noticed off the list{wrong}"
    );
}
