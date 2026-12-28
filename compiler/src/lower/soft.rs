use alloc::boxed::Box;
use alloc::vec::Vec;
use alloc::{format, vec};

use super::{LowerCtx, LoweredVal, need_op, result_types};
use crate::ir::{BlockId, Val};
use crate::record::CompileError;
use crate::spec::Spec;
use crate::spirv::SpvModule;
use crate::spirv_defs as spv;

/// Built by `glslangValidator -V --target-env vulkan1.2 --keep-uncalled -S
/// comp soft.glsl`.
const SOFT: &[u8] = include_bytes!("../soft/soft.spv");

impl SpvModule {
    fn library(&self) -> Result<&SpvModule, CompileError> {
        if let Some(soft) = self.soft.get() {
            return Ok(soft);
        }
        let words = SOFT.as_chunks::<4>().0.iter();
        let words: Vec<u32> = words.map(|w| u32::from_le_bytes(*w)).collect();
        let soft = SpvModule::parse(&words, &Spec::default(), self.wave)?;
        Ok(self.soft.get_or_init(|| Box::new(soft)))
    }
}

pub(super) struct Other<'a> {
    spv: &'a SpvModule,
    vals: Vec<Option<LoweredVal>>,
    types: Vec<Option<u32>>,
    within: bool,
}

impl LowerCtx<'_> {
    /// `name` is mangled as glslang does, with its parameter types: `d1` is a
    /// double, `u641` a 64-bit unsigned.
    pub(super) fn soft(
        &mut self,
        blk: BlockId,
        name: &str,
        args: &[&[Val]],
    ) -> Result<Vec<Val>, CompileError> {
        let within = self.other.as_ref().is_some_and(|o| o.within);
        if !within {
            self.turn_over()?;
        }
        let args = args.iter().map(|a| LoweredVal::from_components(a.to_vec()));
        let named = self.spv.names.iter().find(|(n, _)| n == name);
        let out = match named {
            Some(&(_, f)) => self.laid_in(blk, f, args.collect()),
            None => Err(CompileError::new(format!("no soft {name}"))),
        };
        if !within {
            self.turn_over()?;
        }
        out?.as_components()
    }

    fn turn_over(&mut self) -> Result<(), CompileError> {
        let mut other = match self.other.take() {
            Some(other) => other,
            None => {
                let spv = self.spv.library()?;
                Other {
                    spv,
                    vals: vec![None; spv.id_count],
                    types: result_types(spv.functions.iter().flatten(), spv.id_count),
                    within: false,
                }
            }
        };
        core::mem::swap(&mut self.spv, &mut other.spv);
        core::mem::swap(&mut self.vals, &mut other.vals);
        core::mem::swap(&mut self.analysis.types, &mut other.types);
        other.within = !other.within;
        self.other = Some(other);
        Ok(())
    }

    fn laid_in(
        &mut self,
        blk: BlockId,
        f: u32,
        args: Vec<LoweredVal>,
    ) -> Result<LoweredVal, CompileError> {
        let branches = || CompileError::new("a soft function branches");
        let f = self.spv.function(f).ok_or_else(branches)?;
        let [only] = &f.blocks[..] else {
            return Err(branches());
        };
        for (p, a) in f.params.iter().zip(args) {
            self.set_val(p.id, a);
        }
        for inst in &only.insts {
            match (inst.opcode, inst.result) {
                (spv::OPRETURNVALUE, _) => return self.get_val(blk, inst.operands[0]),
                (spv::OPFUNCTIONCALL, Some(res)) => {
                    let args = inst.operands[1..].iter().map(|&a| self.get_val(blk, a));
                    let args = args.collect::<Result<_, _>>()?;
                    let v = self.laid_in(blk, need_op(&inst.operands, 0, "a call")?, args)?;
                    self.set_val(res, v);
                }
                _ => {
                    self.lower_inst(blk, inst)?;
                }
            }
        }
        Err(branches())
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use crate::tests::{run, scratch};

    #[test]
    fn the_library_is_compiled_from_its_source() {
        let made = scratch("spv");
        run(Command::new("glslangValidator")
            .args([
                "-V",
                "--target-env",
                "vulkan1.2",
                "--keep-uncalled",
                "-S",
                "comp",
                "-o",
            ])
            .arg(&made)
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/src/soft/soft.glsl")));
        let bytes = std::fs::read(&made).unwrap();
        std::fs::remove_file(&made).unwrap();
        assert!(bytes == super::SOFT, "soft.glsl changed: compile it again");
    }

    #[test]
    fn bench_parse() {
        let t = std::time::Instant::now();
        for _ in 0..1000 {
            let words = super::SOFT.as_chunks::<4>().0.iter();
            let words: std::vec::Vec<u32> = words.map(|w| u32::from_le_bytes(*w)).collect();
            std::hint::black_box(
                crate::spirv::SpvModule::parse(&words, &Default::default(), crate::WaveSize::W32)
                    .unwrap(),
            );
        }
        std::eprintln!("parse {:?}", t.elapsed() / 1000);
    }
}
