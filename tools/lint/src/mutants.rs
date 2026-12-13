//! A cargo-mutants run judged: the mutants no test noticed against the list
//! of those known to survive. A mutant is named by its file and what it
//! replaces, without its line, so an edit elsewhere in the file moves nothing.
//! The list gives each with how many times it occurs.

use std::collections::{BTreeMap, BTreeSet};

use super::debt;

const SURVIVORS: &str = include_str!("survivors.txt");

pub(crate) fn check(dir: &str) -> Result<Vec<String>, String> {
    let mut survivors: BTreeMap<String, usize> = BTreeMap::new();
    let mut examined = BTreeSet::new();
    // A mutant the tests never finish under was noticed too.
    for outcome in ["caught", "missed", "unviable", "timeout"] {
        let lines = super::read(&format!("{dir}/{outcome}.txt"))?;
        for line in lines.lines() {
            let unreadable = || format!("cargo-mutants printed what the lint cannot read: {line}");
            let (file, mutant) = name(line).ok_or_else(unreadable)?;
            examined.insert(file.to_owned());
            if outcome == "missed" {
                *survivors.entry(mutant).or_default() += 1;
            }
        }
    }
    // A run over part of the tree says nothing about the rest of the list.
    let mut allowed = BTreeMap::new();
    for line in SURVIVORS.lines() {
        let unreadable =
            || format!("tools/lint/src/survivors.txt: not a count and a mutant: {line}");
        let (count, mutant) = line.split_once(' ').ok_or_else(unreadable)?;
        if mutant
            .split_once(':')
            .is_some_and(|(file, _)| examined.contains(file))
        {
            allowed.insert(mutant, count.parse().map_err(|_| unreadable())?);
        }
    }
    let found = survivors
        .iter()
        .map(|(mutant, n)| (mutant.as_str(), *n))
        .collect();
    let mut problems = Vec::new();
    debt::SURVIVOR.judge(&allowed, &found, &mut problems);
    Ok(problems)
}

/// `file:line:column: what` as the file and `file: what`.
fn name(line: &str) -> Option<(&str, String)> {
    let mut parts = line.splitn(4, ':');
    let file = parts.next()?;
    let _line = parts.next()?;
    let _column = parts.next()?;
    let what = parts.next()?;
    Some((file, format!("{file}:{what}")))
}

#[cfg(test)]
mod tests {
    use super::name;

    #[test]
    fn a_mutant_is_named_without_its_line() {
        let line = "core/src/mem.rs:49:24: replace || with && in BlockAllocator::init";
        assert_eq!(
            name(line),
            Some((
                "core/src/mem.rs",
                "core/src/mem.rs: replace || with && in BlockAllocator::init".into()
            ))
        );
        assert_eq!(name("no position"), None);
    }
}
