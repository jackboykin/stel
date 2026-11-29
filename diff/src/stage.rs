use std::collections::BTreeMap;

use stel_compiler::{
    BindingDesc, BindingKind, CompileError, PipelineLayoutDesc, SetLayoutDesc, gfx12, lower, opt,
    regalloc, regcheck, spirv,
};

use crate::{case, spv};

const MODEL_VERTEX: u32 = 0;
const MODEL_FRAGMENT: u32 = 4;
const MODEL_COMPUTE: u32 = 5;

fn layout(iface: &spv::Interface) -> PipelineLayoutDesc {
    let mut sets: BTreeMap<u32, Vec<BindingDesc>> = BTreeMap::new();
    for b in spv::merged(iface) {
        sets.entry(b.set).or_default().push(BindingDesc {
            binding: b.binding,
            kind: BindingKind::SingleSlot,
            count: b.count,
        });
    }
    for o in &iface.opaque {
        let kind = if o.combined {
            BindingKind::CombinedImageSampler
        } else {
            BindingKind::SingleSlot
        };
        let set = sets.entry(o.set).or_default();
        if !set.iter().any(|b| b.binding == o.binding) {
            set.push(BindingDesc {
                binding: o.binding,
                kind,
                count: o.count,
            });
        }
    }
    let count = sets.keys().next_back().map_or(0, |s| s + 1);
    PipelineLayoutDesc {
        sets: (0..count)
            .map(|s| {
                let mut bindings = sets.remove(&s).unwrap_or_default();
                bindings.sort_by_key(|b| b.binding);
                SetLayoutDesc { bindings }
            })
            .collect(),
        push_bytes: iface
            .push
            .as_ref()
            .map_or(0, |t| t.size().next_multiple_of(4)),
    }
}

fn compile(
    model: u32,
    words: &[u32],
    l: &PipelineLayoutDesc,
    dump: (Option<&str>, &str),
) -> Result<String, CompileError> {
    let (dir, name) = dump;
    Ok(match model {
        MODEL_VERTEX => {
            let s = stel_compiler::compile_vertex(words, "main", &Default::default(), l)?;
            crate::dump_record(dir, name, &s, &s.code[..s.exec_size / 4]);
            format!("vertex sgprs {} vgprs {}", s.num_sgprs, s.num_vgprs)
        }
        MODEL_FRAGMENT => {
            let s = stel_compiler::compile_pixel(words, "main", &Default::default(), l)?;
            crate::dump_record(dir, name, &s, &s.code[..s.exec_size / 4]);
            format!("pixel sgprs {} vgprs {}", s.num_sgprs, s.num_vgprs)
        }
        MODEL_COMPUTE => {
            let s = stel_compiler::compile_compute(words, "main", &Default::default(), l)?;
            crate::dump_record(dir, name, &s, &s.code[..s.exec_size / 4]);
            format!("compute sgprs {} vgprs {}", s.num_sgprs, s.num_vgprs)
        }
        m => return Err(CompileError::new(format!("stage of execution model {m}"))),
    })
}

pub(crate) fn stages(args: &[String]) -> Result<u32, String> {
    let (dump, paths) = crate::dump_arg(args);
    std::panic::set_hook(Box::new(|_| {}));
    let (mut ok, mut total) = (0, 0);
    let mut reasons: BTreeMap<String, u32> = BTreeMap::new();
    for p in case::spv_files(paths) {
        total += 1;
        let name = p.file_stem().unwrap_or_default().to_string_lossy();
        let words = std::fs::read(&p)
            .map_err(|e| e.to_string())
            .and_then(|b| spv::words(&b))?;
        let iface = spv::interface(&words)?;
        let l = layout(&iface);
        let why = match std::panic::catch_unwind(|| compile(iface.model, &words, &l, (dump, &name)))
        {
            Ok(Ok(s)) => {
                ok += 1;
                println!("ok {name} {s}");
                continue;
            }
            Ok(Err(e)) => format!("refuse: {}", e.msg.replace('\n', " ")),
            Err(p) => format!("panic: {}", crate::panic_text(p)),
        };
        println!("{why} ({name}, model {})", iface.model);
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

fn check_one(model: u32, words: &[u32], l: &PipelineLayoutDesc) -> CheckOutcome {
    let Ok(module) = spirv::SpvModule::parse(words, &Default::default()) else {
        return CheckOutcome::Refused;
    };
    let emitted = match model {
        MODEL_VERTEX => {
            let Ok(mut lv) = lower::lower_vertex(&module, "main", l) else {
                return CheckOutcome::Refused;
            };
            opt::optimize(&mut lv.func);
            let Ok(ra) = regalloc::allocate(&lv.func) else {
                return CheckOutcome::Refused;
            };
            if let Err(e) = regcheck::check(&lv.func, &ra) {
                return CheckOutcome::Failed(format!("{e}"));
            }
            gfx12::emit::emit_vertex(&lv, &ra).map(|s| (s.code, s.exec_size))
        }
        MODEL_FRAGMENT => {
            let Ok(mut lp) = lower::lower_pixel(&module, "main", l) else {
                return CheckOutcome::Refused;
            };
            opt::optimize(&mut lp.func);
            let Ok(ra) = regalloc::allocate(&lp.func) else {
                return CheckOutcome::Refused;
            };
            if let Err(e) = regcheck::check(&lp.func, &ra) {
                return CheckOutcome::Failed(format!("{e}"));
            }
            gfx12::emit::emit_pixel(&lp, &ra).map(|s| (s.code, s.exec_size))
        }
        MODEL_COMPUTE => {
            let Ok(mut lc) = lower::lower_compute(&module, "main", l) else {
                return CheckOutcome::Refused;
            };
            opt::optimize(&mut lc.func);
            let Ok(ra) = regalloc::allocate(&lc.func) else {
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
    let (mut ok, mut failed, mut total) = (0u32, 0u32, 0u32);
    for p in case::spv_files(paths) {
        total += 1;
        let name = p.file_stem().unwrap_or_default().to_string_lossy();
        let words = std::fs::read(&p)
            .map_err(|e| e.to_string())
            .and_then(|b| spv::words(&b))?;
        let iface = spv::interface(&words)?;
        let l = layout(&iface);
        match std::panic::catch_unwind(|| check_one(iface.model, &words, &l)) {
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
