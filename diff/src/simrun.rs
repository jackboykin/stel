use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use stel_sim::{Buffer, Dispatch};

use crate::{case, compare};

const MAX_STEPS: u64 = 1 << 24;

enum Outcome {
    Ran(Vec<u8>, stel_sim::Output),
    Refused(String),
    Failed(String),
}

fn compile_checked(
    case: &case::Case,
    desc: &stel_compiler::PipelineLayoutDesc,
) -> Result<stel_compiler::ComputeShader, Outcome> {
    let module = stel_compiler::spirv::SpvModule::parse(&case.words, &case.spec())
        .map_err(|e| Outcome::Refused(e.msg.replace('\n', " ")))?;
    let mut lc = stel_compiler::lower::lower_compute(&module, "main", desc)
        .map_err(|e| Outcome::Refused(e.msg.replace('\n', " ")))?;
    stel_compiler::opt::optimize(&mut lc.func);
    let ra = stel_compiler::regalloc::allocate(&lc.func)
        .map_err(|e| Outcome::Refused(e.msg.replace('\n', " ")))?;
    stel_compiler::regcheck::check(&lc.func, &ra).map_err(|e| Outcome::Failed(format!("{e}")))?;
    let sh = stel_compiler::gfx12::emit::emit_compute(&lc, &ra)
        .map_err(|e| Outcome::Refused(e.msg.replace('\n', " ")))?;
    let exec = &sh.code[..sh.exec_size / 4];
    stel_compiler::gfx12::waitcheck::check(exec).map_err(|e| Outcome::Failed(format!("{e}")))?;
    stel_compiler::gfx12::hazardcheck::check(exec).map_err(|e| Outcome::Failed(format!("{e}")))?;
    Ok(sh)
}

fn run_case(case: &case::Case) -> Outcome {
    if case.iface.uses_images {
        return Outcome::Failed("images and samplers are not seeded".into());
    }
    let desc = crate::layout_desc(case);
    let sh = match catch_unwind(AssertUnwindSafe(|| compile_checked(case, &desc))) {
        Ok(Ok(sh)) => sh,
        Ok(Err(outcome)) => return outcome,
        Err(p) => return Outcome::Refused(format!("panic {}", crate::panic_text(p))),
    };
    let mut buffers = Vec::new();
    for (i, b) in case.buffers.iter().enumerate() {
        for e in 0..b.binding.count {
            buffers.push(Buffer {
                set: b.binding.set,
                binding: b.binding.binding,
                element: e,
                data: case::seed(case, i, e),
            });
        }
    }
    let d = Dispatch {
        groups: case.groups,
        buffers,
        images: Vec::new(),
        push: case.push.clone(),
        max_steps: MAX_STEPS,
    };
    let out = match catch_unwind(AssertUnwindSafe(|| stel_sim::run_compute(&sh, &d))) {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => return Outcome::Failed(e.to_string()),
        Err(p) => return Outcome::Failed(format!("sim panic {}", crate::panic_text(p))),
    };
    let writable = case
        .buffers
        .iter()
        .flat_map(|b| (0..b.binding.count).map(|_| b.binding.writable));
    let bytes = out
        .buffers
        .iter()
        .zip(writable)
        .filter(|(_, w)| *w)
        .flat_map(|(b, _)| b.iter().copied())
        .collect();
    Outcome::Ran(bytes, out)
}

struct Opts {
    out: PathBuf,
    refs: Vec<String>,
    paths: Vec<String>,
}

fn opts(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        out: PathBuf::new(),
        refs: Vec::new(),
        paths: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--out" => o.out = PathBuf::from(val()?),
            "--ref" => o.refs.push(val()?),
            p => o.paths.push(p.to_string()),
        }
    }
    if o.out.as_os_str().is_empty() {
        return Err("sim needs --out".into());
    }
    Ok(o)
}

pub(crate) fn corpus(args: &[String]) -> Result<u32, String> {
    let o = opts(args)?;
    std::fs::create_dir_all(&o.out).map_err(|e| e.to_string())?;
    let open = |n: &str| std::fs::File::create(o.out.join(n)).map_err(|e| e.to_string());
    let (mut status, mut notes) = (open("status")?, open("notes")?);
    std::panic::set_hook(Box::new(|_| {}));
    for p in case::spv_files(&o.paths) {
        let case = case::Case::load(&p)?;
        let n = &case.name;
        let line = match run_case(&case) {
            Outcome::Ran(bytes, out) => {
                std::fs::write(o.out.join(format!("{n}.bin")), bytes).map_err(|e| e.to_string())?;
                if !out.approximate.is_empty() {
                    writeln!(notes, "approx {n} {}", out.approximate.join(" "))
                        .map_err(|e| e.to_string())?;
                }
                if !out.undefined.is_empty() {
                    let at: Vec<String> = out.undefined.iter().map(|a| format!("{a:#x}")).collect();
                    writeln!(notes, "undefined {n} read at {}", at.join(" "))
                        .map_err(|e| e.to_string())?;
                }
                format!("ran {n}")
            }
            Outcome::Refused(why) => format!("refuse {n} {why}"),
            Outcome::Failed(why) => format!("fault {n} {why}"),
        };
        writeln!(status, "{line}").map_err(|e| e.to_string())?;
    }
    for r in &o.refs {
        println!("== {r} against the simulator");
        let mut a = vec![r.clone(), o.out.to_string_lossy().into_owned()];
        a.extend(o.paths.iter().cloned());
        compare::compare(&a)?;
    }
    Ok(0)
}
