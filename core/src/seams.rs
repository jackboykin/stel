//! Each write the driver makes to the card in a seed's program, dropped in
//! a run of its own. A dropped write is noticed when an invariant breaks,
//! the program's log changes, or the card does not shut down as a sound one
//! does. A kind of write no seed notices dropped is one the model does not
//! understand, or, on the card, one the driver does not need.
//! `scripts/gate.sh seams N` lists them for N seeds; the ordinary suite runs
//! none.

use std::collections::BTreeMap;
use std::panic::{self, AssertUnwindSafe};
use std::string::String;
use std::sync::Mutex;
use std::{format, println};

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
/// one, and the kind of step that made it.
fn kind(call: &str, at: u64, step: &str) -> String {
    match call {
        "mmio_write32" | "pci_write_u16" | "pci_write_u32" => format!("{call} {at:x} in {step}"),
        _ => format!("{call} in {step}"),
    }
}

/// Kinds of write no seed notices dropped, and why that is right.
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
        "vram_write64 in touch",
        "the card faults at the touch and the host resets it, so nothing reads \
         that queue's write pointer again",
    ),
];

#[test]
fn each_kind_of_write_dropped_is_noticed() {
    let kinds = Mutex::new(BTreeMap::<String, Option<String>>::new());
    schedule::over_seeds(0, |seed, _| {
        let sound = schedule::run_until_closed(seed, None)?;
        let log = sound.log();
        for pc in sound.program() {
            let What::Write(call, at, val) = pc.choice.what else {
                continue;
            };
            let prefix = format!("{}:", pc.step);
            let line = (log.lines())
                .find(|line| line.starts_with(&prefix))
                .unwrap_or("closing");
            let key = kind(call, at, line.split(' ').nth(1).unwrap_or("closing"));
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
    let mut new = String::new();
    for (key, example) in kinds.into_inner().expect("no thread panics") {
        let listed = UNNOTICED.iter().any(|&(kind, _)| kind == key);
        match example {
            Some(example) if !listed => new += &format!("\n{key}: {example}"),
            None if listed => println!("{key} is noticed; take it off the list"),
            _ => {}
        }
    }
    assert!(
        new.is_empty(),
        "a kind of write nothing notices dropped: model what it does, or delete it if \
         the card does not need it{new}"
    );
}
