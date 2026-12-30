//! A pipeline as lines of text, kept beside its module as `<name>.case`:
//! what the driver was asked to compile, which the module alone does not
//! say. The driver writes it (`STEL_DUMP_SHADERS`); the corpus tests and
//! `stel-diff` read it.
//!
//! ```text
//! stage compute
//! entry main
//! push_bytes 52
//! set
//! binding 0 SingleSlot 1
//! spec 0 32
//! regs 24,96
//! ```
//!
//! `binding` joins the last `set`. `spec` is an id, its value, and the
//! value's bytes when they are not 4. `regs` caps the scalar and vector
//! registers. `primitive_id` and `split_inputs`, with its mask, are said as
//! `Spec` has them.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::{BindingDesc, BindingKind, PipelineLayoutDesc, Regs, SetLayoutDesc, Spec, SpecEntry};

const KINDS: [(&str, BindingKind); 2] = [
    ("SingleSlot", BindingKind::SingleSlot),
    ("CombinedImageSampler", BindingKind::CombinedImageSampler),
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pipeline {
    pub stage: String,
    pub entry: String,
    pub layout: PipelineLayoutDesc,
    pub spec: Vec<SpecEntry>,
    pub data: Vec<u8>,
    pub regs: Regs,
    pub primitive_id: bool,
    pub split_inputs: u32,
}

impl Pipeline {
    pub fn spec(&self) -> Spec<'_> {
        Spec {
            entries: &self.spec,
            data: &self.data,
            regs: self.regs,
            primitive_id: self.primitive_id,
            split_inputs: self.split_inputs,
        }
    }

    pub fn text(stage: &str, entry: &str, spec: &Spec, layout: &PipelineLayoutDesc) -> String {
        let push = layout.push_bytes;
        let mut out = format!("stage {stage}\nentry {entry}\npush_bytes {push}\n");
        for set in &layout.sets {
            out += "set\n";
            for b in &set.bindings {
                let kind = KINDS.iter().find(|k| k.1 == b.kind).map_or("", |k| k.0);
                out += &format!("binding {} {kind} {}\n", b.binding, b.count);
            }
        }
        for e in spec.entries {
            let Some(value) = spec.value(e.id) else {
                continue;
            };
            out += &format!("spec {} {value}", e.id);
            out += &if e.size == 4 {
                "\n".to_string()
            } else {
                format!(" {}\n", e.size)
            };
        }
        if spec.regs != Regs::default() {
            out += &format!("regs {},{}\n", spec.regs.sgprs, spec.regs.vgprs);
        }
        if spec.primitive_id {
            out += "primitive_id\n";
        }
        if spec.split_inputs != 0 {
            out += &format!("split_inputs {:#x}\n", spec.split_inputs);
        }
        out
    }

    /// Takes the line `key rest` if the key is a pipeline's, and says
    /// whether it was.
    pub fn line(&mut self, key: &str, rest: &str) -> Result<bool, String> {
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let bad = || format!("{key} {rest}: not a {key}");
        let num = |s: &str| {
            let n = match s.strip_prefix("0x") {
                Some(hex) => u64::from_str_radix(hex, 16),
                None => s.parse(),
            };
            n.map_err(|_| bad())
        };
        let small = |s: &str| num(s).and_then(|n| u32::try_from(n).map_err(|_| bad()));
        match (key, fields.as_slice()) {
            ("stage", &[stage]) => self.stage = stage.to_string(),
            ("entry", &[entry]) => self.entry = entry.to_string(),
            ("push_bytes", &[bytes]) => self.layout.push_bytes = small(bytes)?,
            ("set", []) => self.layout.sets.push(SetLayoutDesc::default()),
            ("binding", &[binding, kind, count]) => {
                let set = self.layout.sets.last_mut().ok_or_else(bad)?;
                let kind = KINDS.iter().find(|k| k.0 == kind).ok_or_else(bad)?.1;
                set.bindings.push(BindingDesc {
                    binding: small(binding)?,
                    kind,
                    count: small(count)?,
                });
            }
            ("spec", &[id, value, ref size @ ..]) => {
                let size = match size {
                    [] => 4,
                    &[size] => small(size)?,
                    _ => return Err(bad()),
                };
                let bytes = num(value)?.to_le_bytes();
                let bytes = bytes.get(..size as usize).ok_or_else(bad)?;
                self.spec.push(SpecEntry {
                    id: small(id)?,
                    offset: self.data.len() as u32,
                    size,
                });
                self.data.extend_from_slice(bytes);
            }
            ("regs", &[regs]) => self.regs = Regs::parse(regs).ok_or_else(bad)?,
            ("primitive_id", &[]) => self.primitive_id = true,
            ("split_inputs", &[mask]) => self.split_inputs = small(mask)?,
            (
                "stage" | "entry" | "push_bytes" | "set" | "binding" | "spec" | "regs"
                | "primitive_id" | "split_inputs",
                _,
            ) => {
                return Err(bad());
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut p = Self::default();
        for line in text.lines() {
            let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
            if !p.line(key, rest)? {
                return Err(format!("{line}: no key of a pipeline's"));
            }
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipeline_reads_back_as_it_was_written() {
        let layout = PipelineLayoutDesc {
            sets: Vec::from([
                SetLayoutDesc {
                    bindings: Vec::from([
                        BindingDesc {
                            binding: 0,
                            kind: BindingKind::SingleSlot,
                            count: 3,
                        },
                        BindingDesc {
                            binding: 128,
                            kind: BindingKind::CombinedImageSampler,
                            count: 1,
                        },
                    ]),
                },
                SetLayoutDesc::default(),
            ]),
            push_bytes: 52,
        };
        let entries = [
            SpecEntry {
                id: 7,
                offset: 8,
                size: 1,
            },
            SpecEntry {
                id: 0,
                offset: 0,
                size: 4,
            },
        ];
        let data = [32, 0, 0, 0, 9, 9, 9, 9, 5];
        let spec = Spec {
            entries: &entries,
            data: &data,
            regs: Regs {
                sgprs: 24,
                vgprs: 96,
            },
            primitive_id: true,
            split_inputs: 0x8000_0005,
        };
        let text = Pipeline::text("vertex", "main", &spec, &layout);
        let p = Pipeline::parse(&text).unwrap();
        assert_eq!((p.stage.as_str(), p.entry.as_str()), ("vertex", "main"));
        assert!(p.spec().primitive_id);
        assert_eq!(p.spec().split_inputs, 0x8000_0005);
        assert!(Pipeline::default().line("primitive_id", "1").is_err());
        assert_eq!(p.layout, layout);
        assert_eq!(p.spec().value(7), Some(5));
        assert_eq!(p.spec().value(0), Some(32));
        assert_eq!(Pipeline::text("vertex", "main", &p.spec(), &p.layout), text);
        assert!(Pipeline::parse("binding 0 SingleSlot 1").is_err());
        assert!(Pipeline::parse("groups 1 1 1").is_err());
    }
}
