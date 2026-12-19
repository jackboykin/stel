use std::collections::BTreeMap;

use stel_compiler::ir::Function;
use stel_compiler::regalloc::RegAlloc;
use stel_compiler::{CompileError, WaveSize, gfx12, lower, placed, regcheck, spirv};

use crate::case::{self, Case};

const MODEL_VERTEX: u32 = 0;
const MODEL_FRAGMENT: u32 = 4;
const MODEL_COMPUTE: u32 = 5;

fn compile(case: &Case, dir: Option<&str>, wave: WaveSize) -> Result<String, CompileError> {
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
            let s = stel_compiler::compile_compute(words, entry, spec, l, wave)?;
            crate::dump_record(dir, &case.name, &s, &s.code[..s.exec_size / 4]);
            told("compute", s.exec_size, s.num_sgprs, s.num_vgprs)
        }
        m => return Err(CompileError::new(format!("stage of execution model {m}"))),
    })
}

pub(crate) fn compile_all(args: &[String], wave: WaveSize) -> Result<u32, String> {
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
        let why = match std::panic::catch_unwind(|| compile(&case, dump, wave)) {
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

/// Why a shader did not come out sound: the compiler would not make it, or
/// one of its checkers found the result wrong.
pub(crate) enum Unsound {
    Refused(String),
    Failed(String),
}

pub(crate) fn checked<L, S>(
    case: &Case,
    wave: WaveSize,
    lower: impl Fn(&spirv::SpvModule, u8) -> Result<L, CompileError>,
    func: impl Fn(&mut L) -> &mut Function,
    emit: impl FnOnce(&L, &RegAlloc) -> Result<S, CompileError>,
    exec: impl FnOnce(&S) -> &[u32],
) -> Result<S, Unsound> {
    let refused = |e: CompileError| Unsound::Refused(e.msg.replace('\n', " "));
    fn failed(e: impl std::fmt::Display) -> Unsound {
        Unsound::Failed(e.to_string())
    }
    let module =
        spirv::SpvModule::parse(&case.words, &case.pipeline.spec(), wave).map_err(refused)?;
    let (mut l, ra) =
        placed(|rows| lower(&module, rows), &func, case.pipeline.regs).map_err(refused)?;
    regcheck::check(func(&mut l), &ra).map_err(failed)?;
    let sh = emit(&l, &ra).map_err(refused)?;
    let words = exec(&sh);
    gfx12::waitcheck::check(words, wave).map_err(failed)?;
    gfx12::hazardcheck::check(words, wave).map_err(failed)?;
    Ok(sh)
}

fn check_one(case: &Case, wave: WaveSize) -> Result<(), Unsound> {
    let (entry, l) = (case.pipeline.entry.as_str(), &case.pipeline.layout);
    match case.iface.model {
        MODEL_VERTEX => checked(
            case,
            WaveSize::W32,
            |m, rows| lower::lower_vertex(m, entry, l, rows, case.pipeline.primitive_id),
            |l| &mut l.func,
            gfx12::emit::emit_vertex,
            |s| &s.code[..s.exec_size / 4],
        )
        .map(drop),
        MODEL_FRAGMENT => checked(
            case,
            WaveSize::W32,
            |m, rows| lower::lower_pixel(m, entry, l, rows),
            |l| &mut l.func,
            gfx12::emit::emit_pixel,
            |s| &s.code[..s.exec_size / 4],
        )
        .map(drop),
        MODEL_COMPUTE => checked(
            case,
            wave,
            |m, rows| lower::lower_compute(m, entry, l, rows),
            |l| &mut l.func,
            gfx12::emit::emit_compute,
            |s| &s.code[..s.exec_size / 4],
        )
        .map(drop),
        m => Err(Unsound::Refused(format!("stage of execution model {m}"))),
    }
}

pub(crate) fn check(paths: &[String], wave: WaveSize) -> Result<u32, String> {
    std::panic::set_hook(Box::new(|_| {}));
    let mut ok = 0u32;
    let mut failed = 0u32;
    let mut total = 0u32;
    for p in case::spv_files(paths) {
        total += 1;
        let case = Case::load(&p)?;
        let name = &case.name;
        match std::panic::catch_unwind(|| check_one(&case, wave)) {
            Ok(Ok(())) => ok += 1,
            Ok(Err(Unsound::Refused(_))) => {}
            Ok(Err(Unsound::Failed(why))) => {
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
