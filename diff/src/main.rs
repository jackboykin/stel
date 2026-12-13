//! `stel-diff`: run compute shaders under two Vulkan drivers and compare.
//!
//! ```text
//! stel-diff compile [--dump DIR] <spv or dir>...     stel's compiler alone, no card
//! stel-diff stages [--dump DIR] <spv or dir>...      the same, any stage, layout from the module
//! stel-diff check <spv or dir>...                    run compiler checkers on every allocated shader
//! stel-diff tails --dump DIR                         a pixel tail per export format
//! stel-diff run --loader L --icd J --out DIR [--skip-done] [--repeat N] [--rounds R] <spv or dir>...
//! stel-diff compare <ref DIR> <test DIR> <spv or dir>...
//! stel-diff sim --out DIR [--ref DIR]... <spv or dir>...   the cases in the simulator, compared
//! ```
//!
//! `run` writes `DIR/<name>.bin` (every writable buffer after the dispatch,
//! in binding order) and appends a line per shader to `DIR/status`.
//! `--repeat N` dispatches each case N times in its one submission and prints
//! how long that took, for timing one driver against another; `--rounds R`
//! submits that R times over, a line each, to watch the card come up to speed.
//! `--dump` writes each compiled record whole as `DIR/<name>.txt` and its
//! executable bytes as `DIR/<name>.bin` for `dis.sh`; two dumps of one
//! corpus differ exactly where the compiler's output does.

mod case;
mod compare;
mod runner;
mod simrun;
mod spv;
mod stage;

use std::process::ExitCode;

use stel_compiler::{BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc};

pub fn layout_desc(case: &case::Case) -> PipelineLayoutDesc {
    let sets = case
        .buffers
        .iter()
        .map(|b| b.binding.set + 1)
        .max()
        .unwrap_or(0);
    PipelineLayoutDesc {
        sets: (0..sets)
            .map(|s| SetLayoutDesc {
                bindings: case
                    .buffers
                    .iter()
                    .filter(|b| b.binding.set == s)
                    .map(|b| BindingDesc {
                        binding: b.binding.binding,
                        kind: BindingKind::SingleSlot,
                        count: b.binding.count,
                    })
                    .collect(),
            })
            .collect(),
        push_bytes: case.push.len() as u32 * 4,
    }
}

pub fn dump_arg(args: &[String]) -> (Option<&str>, &[String]) {
    match args {
        [flag, dir, rest @ ..] if flag == "--dump" => (Some(dir), rest),
        rest => (None, rest),
    }
}

pub fn dump_record(dir: Option<&str>, name: &str, record: &dyn std::fmt::Debug, code: &[u32]) {
    let Some(d) = dir else { return };
    let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_le_bytes()).collect();
    let wrote = std::fs::write(format!("{d}/{name}.txt"), format!("{record:#x?}\n"))
        .and_then(|_| std::fs::write(format!("{d}/{name}.bin"), bytes));
    if let Err(e) = wrote {
        println!("dump {name}: {e}");
    }
}

fn tails(args: &[String]) -> Result<u32, String> {
    use stel_compiler::{ExportFormat as F, PixelTailKey};
    let (Some(dir), _) = dump_arg(args) else {
        return Err("tails needs --dump DIR".into());
    };
    let formats = [
        F::R32,
        F::Gr32,
        F::Ar32,
        F::Fp16Abgr,
        F::Unorm16Abgr,
        F::Snorm16Abgr,
        F::Uint16Abgr,
        F::Sint16Abgr,
        F::Abgr32,
    ];
    for (i, f) in formats.into_iter().enumerate() {
        struct TailShape {
            shape: &'static str,
            int8: u8,
            depth: bool,
            both: bool,
        }
        for s in [
            TailShape {
                shape: "one",
                int8: 0,
                depth: false,
                both: false,
            },
            TailShape {
                shape: "int8",
                int8: 1,
                depth: false,
                both: false,
            },
            TailShape {
                shape: "depth",
                int8: 0,
                depth: true,
                both: false,
            },
            TailShape {
                shape: "two",
                int8: 0,
                depth: false,
                both: true,
            },
        ] {
            let mut key = PixelTailKey {
                written_mask: if s.both { 3 } else { 1 },
                int8_mask: s.int8,
                writes_depth: s.depth,
                z_vgpr: 8,
                ..Default::default()
            };
            key.formats[0] = f;
            key.formats[1] = if s.both { F::Fp16Abgr } else { F::Zero };
            let name = format!("tail_{i}_{}", s.shape);
            match stel_compiler::compile_pixel_tail(&key) {
                Ok(t) => dump_record(Some(dir), &name, &t, &t.code[..t.exec_size / 4]),
                Err(e) => dump_record(Some(dir), &name, &e, &[]),
            }
        }
    }
    Ok(0)
}

pub fn panic_text(p: Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<String>()
        .cloned()
        .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default()
        .replace('\n', " ")
}

fn compile(args: &[String]) -> Result<u32, String> {
    let (dump, paths) = dump_arg(args);
    std::panic::set_hook(Box::new(|_| {}));
    let (mut ok, mut total) = (0, 0);
    for p in case::spv_files(paths) {
        total += 1;
        let case = match case::Case::load(&p) {
            Ok(c) => c,
            Err(e) => {
                println!("harness {}: {e}", p.display());
                continue;
            }
        };
        let desc = layout_desc(&case);
        let r = std::panic::catch_unwind(|| {
            stel_compiler::compile_compute(&case.words, "main", &case.spec(), &desc)
        });
        match r {
            Ok(Ok(sh)) => {
                ok += 1;
                println!(
                    "ok {} sgprs {} vgprs {} bytes {}",
                    case.name, sh.num_sgprs, sh.num_vgprs, sh.exec_size
                );
                dump_record(dump, &case.name, &sh, &sh.code[..sh.exec_size / 4]);
            }
            Ok(Err(e)) => println!("refuse {}: {}", case.name, e.msg.replace('\n', " ")),
            Err(p) => println!("panic {}: {}", case.name, panic_text(p)),
        }
    }
    println!("compiled {ok} of {total}");
    Ok(0)
}

fn iface(paths: &[String]) -> Result<u32, String> {
    for p in case::spv_files(paths) {
        let c = case::Case::load(&p)?;
        println!(
            "{}: local {:?} groups {:?} push {:?}",
            c.name, c.iface.local, c.groups, c.push
        );
        for b in &c.buffers {
            let bb = &b.binding;
            println!(
                "  {}.{} x{} {} bytes {} {:?}",
                bb.set,
                bb.binding,
                bb.count,
                if bb.writable { "rw" } else { "ro" },
                b.bytes,
                bb.block
            );
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("compile") => compile(&args[1..]),
        Some("run") => runner::run(&args[1..]),
        Some("compare") => compare::compare(&args[1..]),
        Some("iface") => iface(&args[1..]),
        Some("stages") => stage::stages(&args[1..]),
        Some("check") => stage::check(&args[1..]),
        Some("tails") => tails(&args[1..]),
        Some("sim") => simrun::corpus(&args[1..]),
        _ => Err("usage: stel-diff compile|stages|check|tails|run|compare|sim ...".into()),
    };
    match r {
        Ok(0) => ExitCode::SUCCESS,
        Ok(n) => ExitCode::from(n.min(255) as u8),
        Err(e) => {
            println!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
