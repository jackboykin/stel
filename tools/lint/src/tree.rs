//! The tree judged: rules and their samples, matches that are errors, the
//! files no `mod` reaches, and the debt lists.

use std::collections::{BTreeMap, BTreeSet};

use super::debt::{self, List};
use super::find::{self, Find};

pub(crate) fn lint() -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    samples(&mut problems)?;
    let finds = find::scan()?;
    problems.extend(finds.iter().filter_map(|f| {
        f.error
            .as_ref()
            .map(|m| format!("{}:{}:{}: {m}", f.file, f.line, f.column))
    }));

    trailing(&finds, &mut problems)?;

    let files = source_files("rs")?;
    let reached = Modules {
        files: &files,
        finds: &finds,
    }
    .walk(&mut problems);
    problems.extend(files.iter().filter(|f| !reached.contains_key(*f)).map(|f| {
        format!("{f}: no `mod` reaches this file, so nothing compiles it: name it in its parent, or delete it")
    }));

    let in_test = |f: &Find| {
        reached.get(&f.file) == Some(&true)
            || finds.iter().any(|t| t.rule == "test-item" && t.holds(f))
    };
    let count = |rule: &str, each_file_once: bool, skip_tests: bool| {
        let mut found = BTreeMap::new();
        for f in finds
            .iter()
            .filter(|f| f.rule == rule && !(skip_tests && in_test(f)))
        {
            let n = found.entry(f.file.as_str()).or_insert(0);
            *n = if each_file_once { 1 } else { *n + 1 };
        }
        found
    };
    debt::UNSAFE.judge(
        &debt::once(debt::UNSAFE_FILES),
        &count("unsafe", true, false),
        &mut problems,
    );
    debt::OS.judge(
        &debt::once(debt::OS_FILES),
        &count("os", true, true),
        &mut problems,
    );
    debt::TRANSMUTE.judge(
        &debt::TRANSMUTES.iter().copied().collect(),
        &count("transmute", false, false),
        &mut problems,
    );
    for (function, depth) in deep(&finds) {
        problems.push(format!(
            "{function}: control flow nests {depth} deep, past {DEPTH}. Leave the outer levels \
             early, or give the inner ones a function that names what they do."
        ));
    }
    Ok(problems)
}

/// A comment has its line to itself, in every language. One after code is
/// read as part of the code and goes stale with it.
fn trailing(finds: &[Find], problems: &mut Vec<String>) -> Result<(), String> {
    let mut sources: BTreeMap<&str, String> = BTreeMap::new();
    for f in finds.iter().filter(|f| f.rule.starts_with("comment")) {
        if !sources.contains_key(f.file.as_str()) {
            sources.insert(&f.file, super::read(&f.file)?);
        }
        let before = sources
            .get(f.file.as_str())
            .and_then(|source| source.get(..f.start as usize))
            .ok_or_else(|| format!("{}: ast-grep found a comment past its end", f.file))?;
        let on_its_line = before.rsplit('\n').next().unwrap_or(before);
        if !on_its_line.trim().is_empty() {
            problems.push(format!(
                "{}:{}:{}: a comment after code on its line. Say it in a name, or on the line above",
                f.file, f.line, f.column
            ));
        }
    }
    Ok(())
}

/// Control flow nests at most this deep in a function.
const DEPTH: usize = 4;

/// How deep control flow nests in each function that passes `DEPTH`, as
/// `file: function`. A closure is part of the function that holds it; a
/// function written inside another is its own.
fn deep(finds: &[Find]) -> BTreeMap<String, usize> {
    let of = |rule: &str| -> Vec<&Find> { finds.iter().filter(|f| f.rule == rule).collect() };
    let (functions, flows) = (of("function"), of("flow"));
    let owner = |flow: &Find| {
        functions
            .iter()
            .filter(|f| f.holds(flow))
            .max_by_key(|f| f.start)
            .copied()
    };
    let owned: Vec<(&Find, &Find)> = flows
        .iter()
        .filter_map(|&flow| Some((flow, owner(flow)?)))
        .collect();
    let mut deep = BTreeMap::new();
    for &(flow, function) in &owned {
        let depth = owned
            .iter()
            .filter(|(outer, of)| core::ptr::eq(*of, function) && outer.holds(flow))
            .count();
        if depth > DEPTH {
            let name = function
                .text
                .split("fn ")
                .nth(1)
                .unwrap_or_default()
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap_or_default();
            let deepest = deep
                .entry(format!("{}: {name}", function.file))
                .or_insert(0);
            *deepest = depth.max(*deepest);
        }
    }
    deep
}

/// A rule is trusted only once it has said no: each has a sample file, and
/// ast-grep checks every rule against its valid and invalid samples.
fn samples(problems: &mut Vec<String>) -> Result<(), String> {
    for language in super::names_in("tools/lint/rules")? {
        for rule in super::names_in(&format!("tools/lint/rules/{language}"))? {
            let sample = format!("tools/lint/samples/{language}/{rule}");
            if !super::is_file(&sample) {
                problems.push(format!(
                    "{sample}: missing. Give tools/lint/rules/{language}/{rule} samples it allows (`valid`) and refuses (`invalid`)"
                ));
            }
        }
    }
    let out = super::run("ast-grep", &["test", "--skip-snapshot-tests"])?;
    if !out.status.success() {
        problems.push(format!(
            "a rule disagrees with its samples:\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

/// Every file of one extension that git tracks or would, so a new file is
/// judged before it is first added.
fn source_files(extension: &str) -> Result<BTreeSet<String>, String> {
    let glob = format!("*.{extension}");
    let out = super::run(
        "git",
        &[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            &glob,
        ],
    )?;
    if !out.status.success() {
        return Err(format!(
            "git ls-files: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let listed = String::from_utf8(out.stdout).map_err(|e| format!("git ls-files: {e}"))?;
    Ok(listed
        .lines()
        .filter(|f| super::is_file(f))
        .map(str::to_owned)
        .collect())
}

/// The walk rustc makes from each crate root through `mod` declarations.
struct Modules<'a> {
    files: &'a BTreeSet<String>,
    finds: &'a [Find],
}

impl Modules<'_> {
    /// Every file reached, and whether every way to it is test code.
    fn walk(&self, problems: &mut Vec<String>) -> BTreeMap<String, bool> {
        let mut reached = BTreeMap::new();
        for file in self.files {
            let (dir, name) = split(file);
            let test_root = dir.ends_with("/tests");
            if test_root
                || dir.ends_with("/src") && (name == "lib.rs" || name == "main.rs")
                || file == debt::KBUILD_ROOT
            {
                self.reach(file, true, test_root, &mut reached, problems);
            }
        }
        reached
    }

    /// `owns_dir`: the file's own directory holds its children, as for a
    /// crate root, a `mod.rs`, and a file named by `#[path]`.
    fn reach(
        &self,
        file: &str,
        owns_dir: bool,
        test: bool,
        reached: &mut BTreeMap<String, bool>,
        problems: &mut Vec<String>,
    ) {
        if reached.get(file).is_some_and(|&was_test| !was_test || test) {
            return;
        }
        reached.insert(file.to_owned(), test);
        let (dir, name) = split(file);
        let children = if owns_dir {
            dir.to_owned()
        } else {
            format!("{dir}/{}", name.trim_end_matches(".rs"))
        };
        let here = |rule: &'static str| {
            self.finds
                .iter()
                .filter(move |f| f.file == file && f.rule == rule)
        };
        for decl in here("mod-file") {
            let test = test || here("test-item").any(|t| t.holds(decl));
            let inline: Vec<&str> = here("mod-inline")
                .filter(|m| m.holds(decl))
                .map(|m| mod_name(&m.text))
                .collect();
            let attribute = here("mod-path")
                .filter(|p| p.end <= decl.start)
                .max_by_key(|p| p.end)
                .filter(|p| {
                    !self.finds.iter().any(|m| {
                        m.file == file
                            && m.rule.starts_with("mod-")
                            && p.end <= m.start
                            && m.start < decl.start
                    })
                });
            let name = mod_name(&decl.text);
            let child = match attribute.map(|p| p.text.split('"').nth(1)) {
                Some(Some(path)) if inline.is_empty() => {
                    Some((normal(&format!("{dir}/{path}")), true))
                }
                Some(_) => None,
                None => {
                    let base = [children.as_str()]
                        .iter()
                        .chain(&inline)
                        .copied()
                        .collect::<Vec<_>>()
                        .join("/");
                    [
                        (format!("{base}/{name}.rs"), false),
                        (format!("{base}/{name}/mod.rs"), true),
                    ]
                    .into_iter()
                    .find(|(f, _)| self.files.contains(f))
                }
            };
            match child {
                Some((child, owns_dir)) if self.files.contains(&child) => {
                    self.reach(&child, owns_dir, test, reached, problems);
                }
                Some(_) | None => problems.push(format!(
                    "{file}:{}:{}: the lint cannot tell which file `mod {name}` names; teach `Modules::reach` this shape",
                    decl.line, decl.column
                )),
            }
        }
    }
}

fn split(file: &str) -> (&str, &str) {
    file.rsplit_once('/').unwrap_or((".", file))
}

/// `pub(crate) mod name;` and `mod name { ... }` both give `name`.
fn mod_name(text: &str) -> &str {
    let after = text.split_once("mod ").map_or("", |(_, after)| after);
    after
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .next()
        .unwrap_or("")
}

/// A path with its `..` steps taken.
fn normal(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

impl List {
    /// A key the tree holds more of than the list allows is growth; one it
    /// holds less of has been paid down, and the list must say so.
    pub(crate) fn judge(
        &self,
        allowed: &BTreeMap<&str, usize>,
        found: &BTreeMap<&str, usize>,
        problems: &mut Vec<String>,
    ) {
        let List {
            name,
            what,
            instead,
        } = self;
        let keys: BTreeSet<&str> = allowed.keys().chain(found.keys()).copied().collect();
        for key in keys {
            let allowed = allowed.get(key).copied().unwrap_or(0);
            let found = found.get(key).copied().unwrap_or(0);
            if found == allowed {
                continue;
            }
            problems.push(match (found, allowed) {
                (_, 0) => format!("{key}: {what} is new here. {instead}"),
                (0, _) => format!("{key}: {what} is gone from here; take it off {name}"),
                _ if found > allowed => {
                    format!("{key}: {what}, {found} times where {name} allows {allowed}. {instead}")
                }
                _ => format!("{key}: {what}, {found} times, down from {allowed}; lower {name}"),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BTreeMap, List, mod_name, normal};

    #[test]
    fn names_and_paths() {
        assert_eq!(mod_name("pub(crate) mod v12_0;"), "v12_0");
        assert_eq!(mod_name("mod tests {\n fn f() {} }"), "tests");
        assert_eq!(
            normal("hosts/linux/../../core/src/mod.rs"),
            "core/src/mod.rs"
        );
    }

    #[test]
    fn a_list_fails_both_ways() {
        let list = List {
            name: "L",
            what: "x",
            instead: "Do y.",
        };
        let judge = |allowed: &[(&'static str, usize)], found: &[(&'static str, usize)]| {
            let mut problems = Vec::new();
            let map =
                |pairs: &[(&'static str, usize)]| pairs.iter().copied().collect::<BTreeMap<_, _>>();
            list.judge(&map(allowed), &map(found), &mut problems);
            problems
        };
        assert_eq!(judge(&[("a", 2)], &[("a", 2)]), [""; 0]);
        assert_eq!(judge(&[], &[("a", 1)]), ["a: x is new here. Do y."]);
        assert_eq!(
            judge(&[("a", 1)], &[("a", 3)]),
            ["a: x, 3 times where L allows 1. Do y."]
        );
        assert_eq!(
            judge(&[("a", 3)], &[("a", 1)]),
            ["a: x, 1 times, down from 3; lower L"]
        );
        assert_eq!(
            judge(&[("a", 3)], &[]),
            ["a: x is gone from here; take it off L"]
        );
    }
}
