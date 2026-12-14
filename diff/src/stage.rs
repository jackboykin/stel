use std::collections::BTreeMap;

use stel_compiler::{CompileError, gfx12, lower, placed, regcheck, spirv};

use crate::case::{self, Case};

const MODEL_VERTEX: u32 = 0;
const MODEL_FRAGMENT: u32 = 4;
const MODEL_COMPUTE: u32 = 5;

fn compile(case: &Case, dir: Option<&str>) -> Result<String, CompileError> {
    let p = &case.pipeline;
    let (words, entry) = (&case.words[..], p.entry.as_str());
    let (spec, l) = (&p.spec(), &p.layout);
    let told = |stage: &str, bytes: usize, sgprs: u32, vgprs: u32| {
        format!("{stage} sgprs {sgprs} vgprs {vgprs} bytes {bytes}")
    };
    Ok(match case.iface.model {
        MODEL_VERTEX => {
            let s = stel_compiler::compile_vertex(words, entry, spec, l)?;
            crate::dump_record(dir, &case.name, &s, &s.code[..s.exec_size / 4]);
            told("vertex", s.exec_size, s.num_sgprs, s.num_vgprs)
        }
        MODEL_FRAGMENT => {
            let s = stel_compiler::compile_pixel(words, entry, spec, l)?;
            crate::dump_record(dir, &case.name, &s, &s.code[..s.exec_size / 4]);
            told("pixel", s.exec_size, s.num_sgprs, s.num_vgprs)
        }
        MODEL_COMPUTE => {
            let s = stel_compiler::compile_compute(words, entry, spec, l)?;
            crate::dump_record(dir, &case.name, &s, &s.code[..s.exec_size / 4]);
            told("compute", s.exec_size, s.num_sgprs, s.num_vgprs)
        }
        m => return Err(CompileError::new(format!("stage of execution model {m}"))),
    })
}

pub(crate) fn compile_all(args: &[String]) -> Result<u32, String> {
    let (dump, paths) = crate::dump_arg(args);
    std::panic::set_hook(Box::new(|_| {}));
    let (mut ok, mut total) = (0, 0);
    let mut reasons: BTreeMap<String, u32> = BTreeMap::new();
    for p in case::spv_files(paths) {
        total += 1;
        let case = match Case::load(&p) {
            Ok(c) => c,
            Err(e) => {
                println!("harness {}: {e}", p.display());
                continue;
            }
        };
        let why = match std::panic::catch_unwind(|| compile(&case, dump)) {
            Ok(Ok(s)) => {
                ok += 1;
                println!("ok {} {s}", case.name);
                continue;
            }
            Ok(Err(e)) => format!("refuse: {}", e.msg.replace('\n', " ")),
            Err(p) => format!("panic: {}", crate::panic_text(p)),
        };
        println!("{why} ({}, model {})", case.name, case.iface.model);
        *reasons.entry(why).or_default() += 1;
    }
    let mut by_count: Vec<_> = reasons.into_iter().collect();
    by_count.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (why, n) in by_count {
        println!("{n:6} {why}");
    }
    println!("compiled {ok} of {total}");
    Ok(0)
}

enum CheckOutcome {
    Ok,
    Refused,
    Failed(String),
}

fn check_one(case: &Case) -> CheckOutcome {
    let p = &case.pipeline;
    let (entry, l) = (p.entry.as_str(), &p.layout);
    let Ok(module) = spirv::SpvModule::parse(&case.words, &p.spec()) else {
        return CheckOutcome::Refused;
    };
    let emitted = match case.iface.model {
        MODEL_VERTEX => {
            let lower = |rows| lower::lower_vertex(&module, entry, l, rows);
            let Ok((lv, ra)) = placed(lower, |l| &mut l.func) else {
                return CheckOutcome::Refused;
            };
            if let Err(e) = regcheck::check(&lv.func, &ra) {
                return CheckOutcome::Failed(format!("{e}"));
            }
            gfx12::emit::emit_vertex(&lv, &ra).map(|s| (s.code, s.exec_size))
        }
        MODEL_FRAGMENT => {
            let lower = |rows| lower::lower_pixel(&module, entry, l, rows);
            let Ok((lp, ra)) = placed(lower, |l| &mut l.func) else {
                return CheckOutcome::Refused;
            };
            if let Err(e) = regcheck::check(&lp.func, &ra) {
                return CheckOutcome::Failed(format!("{e}"));
            }
            gfx12::emit::emit_pixel(&lp, &ra).map(|s| (s.code, s.exec_size))
        }
        MODEL_COMPUTE => {
            let lower = |rows| lower::lower_compute(&module, entry, l, rows);
            let Ok((lc, ra)) = placed(lower, |l| &mut l.func) else {
                return CheckOutcome::Refused;
            };
            if let Err(e) = regcheck::check(&lc.func, &ra) {
                return CheckOutcome::Failed(format!("{e}"));
            }
            gfx12::emit::emit_compute(&lc, &ra).map(|s| (s.code, s.exec_size))
        }
        _ => return CheckOutcome::Refused,
    };
    let Ok((code, exec_size)) = emitted else {
        return CheckOutcome::Refused;
    };
    let exec = &code[..exec_size / 4];
    if let Err(e) = gfx12::waitcheck::check(exec) {
        return CheckOutcome::Failed(format!("{e}"));
    }
    match gfx12::hazardcheck::check(exec) {
        Ok(()) => CheckOutcome::Ok,
        Err(e) => CheckOutcome::Failed(format!("{e}")),
    }
}

pub(crate) fn check(paths: &[String]) -> Result<u32, String> {
    std::panic::set_hook(Box::new(|_| {}));
    let mut ok = 0u32;
    let mut failed = 0u32;
    let mut total = 0u32;
    for p in case::spv_files(paths) {
        total += 1;
        let case = Case::load(&p)?;
        let name = &case.name;
        match std::panic::catch_unwind(|| check_one(&case)) {
            Ok(CheckOutcome::Ok) => ok += 1,
            Ok(CheckOutcome::Refused) => {}
            Ok(CheckOutcome::Failed(why)) => {
                failed += 1;
                println!("FAIL {name}: {why}");
            }
            Err(p) => {
                failed += 1;
                println!("FAIL {name}: panic {}", crate::panic_text(p));
            }
        }
    }
    println!("checked {ok} of {total} ({failed} failed)");
    Ok(failed)
}
