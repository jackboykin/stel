//! stel's own lint, behind `cargo lint`: ast-grep finds, this counts.
//!
//! With no argument it judges the tree: every ast-grep rule has samples and
//! passes them, no rule of severity `error` matches, and what the finder
//! rules report agrees with the lists in `debt.rs`. `object <dir>` judges
//! the kernel module's objects instead, and `mutants <dir>` a cargo-mutants
//! run.

mod debt;
mod elf;
mod find;
mod json;
mod mutants;
mod object;
mod tree;

use std::process::ExitCode;

/// The repository root, which every path the driver reads or prints is relative to.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let problems = match args[..] {
        [] => std::env::set_current_dir(ROOT)
            .map_err(|e| format!("{ROOT}: {e}"))
            .and_then(|()| tree::lint()),
        ["object", dir] => object::check(dir),
        ["mutants", dir] => mutants::check(dir),
        _ => Err("usage: cargo lint [object <dir holding stel.o, host.o and glue.su> | mutants <cargo-mutants' mutants.out>]".into()),
    };
    match problems {
        Ok(problems) if problems.is_empty() => ExitCode::SUCCESS,
        Ok(problems) => {
            for p in &problems {
                eprintln!("{p}");
            }
            eprintln!(
                "lint: {} problem{}",
                problems.len(),
                if problems.len() == 1 { "" } else { "s" }
            );
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("lint: {e}");
            ExitCode::from(2)
        }
    }
}

/// Runs a tool to its end and returns what it printed. A tool that is not
/// there is an error that names it.
fn run(tool: &str, args: &[&str]) -> Result<std::process::Output, String> {
    std::process::Command::new(tool)
        .args(args)
        .output()
        .map_err(|e| format!("{tool}: {e}; the dev shell (`nix develop`) has it"))
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn is_file(path: &str) -> bool {
    std::path::Path::new(path).is_file()
}

fn names_in(dir: &str) -> Result<std::collections::BTreeSet<String>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{dir}: {e}"))?;
    entries
        .map(|entry| {
            Ok(entry
                .map_err(|e| format!("{dir}: {e}"))?
                .file_name()
                .to_string_lossy()
                .into_owned())
        })
        .collect()
}
