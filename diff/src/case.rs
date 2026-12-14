use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use stel_compiler::case::Pipeline;
use stel_compiler::{BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc};

use crate::spv::{self, Binding, Interface, Ty};

pub(crate) const SEED: u64 = 0x5eed_57e1_d1ff_0001;
pub(crate) const DEFAULT_BYTES: u32 = 64 << 10;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Fill {
    /// Typed: floats are small exact values, integers random bits.
    Typed,
    Small,
    Zero,
}

pub(crate) struct Buffer {
    pub binding: Binding,
    pub bytes: u32,
    pub fill: Fill,
}

pub(crate) struct Case {
    pub name: String,
    pub words: Vec<u32>,
    pub iface: Interface,
    pub buffers: Vec<Buffer>,
    pub groups: [u32; 3],
    pub push: Vec<u32>,
    pub pipeline: Pipeline,
}

fn layout(iface: &Interface) -> PipelineLayoutDesc {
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

pub(crate) fn splitmix(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

impl Case {
    pub(crate) fn load(spv_path: &Path) -> Result<Case, String> {
        let name = spv_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bytes = std::fs::read(spv_path).map_err(|e| format!("{}: {e}", spv_path.display()))?;
        let words = spv::words(&bytes)?;
        let iface = spv::interface(&words)?;
        let mut case = Case {
            name,
            buffers: spv::merged(&iface)
                .into_iter()
                .map(|binding| Buffer {
                    bytes: DEFAULT_BYTES.max(binding.block.size().next_multiple_of(16)),
                    fill: Fill::Typed,
                    binding,
                })
                .collect(),
            words,
            iface,
            groups: [1, 1, 1],
            push: Vec::new(),
            pipeline: Pipeline {
                entry: "main".into(),
                ..Pipeline::default()
            },
        };
        let side = spv_path.with_extension("case");
        if let Ok(text) = std::fs::read_to_string(&side) {
            case.apply(&text)
                .map_err(|e| format!("{}: {e}", side.display()))?;
        }
        if case.pipeline.layout == PipelineLayoutDesc::default() {
            case.pipeline.layout = layout(&case.iface);
        }
        let push_words = case.iface.push.as_ref().map_or(0, |t| t.size().div_ceil(4));
        case.push.resize(push_words as usize, 0);
        Ok(case)
    }

    fn apply(&mut self, text: &str) -> Result<(), String> {
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
            let mut f = rest.split_whitespace();
            let nums = |f: std::str::SplitWhitespace| -> Result<Vec<u32>, String> {
                f.map(parse_u32).collect()
            };
            match key {
                "groups" => {
                    let g = nums(f)?;
                    self.groups = [g[0], *g.get(1).unwrap_or(&1), *g.get(2).unwrap_or(&1)];
                }
                "push" => self.push = nums(f)?,
                "size" => {
                    let v = nums(f)?;
                    self.buffer(v[0], v[1])?.bytes = v[2];
                }
                "fill" => {
                    let (s, b) = (
                        parse_u32(f.next().unwrap_or(""))?,
                        parse_u32(f.next().unwrap_or(""))?,
                    );
                    self.buffer(s, b)?.fill = match f.next() {
                        Some("small") => Fill::Small,
                        Some("zero") => Fill::Zero,
                        _ => Fill::Typed,
                    };
                }
                other if self.pipeline.line(other, rest)? => {}
                other => return Err(format!("unknown key {other}")),
            }
        }
        Ok(())
    }

    fn buffer(&mut self, set: u32, binding: u32) -> Result<&mut Buffer, String> {
        self.buffers
            .iter_mut()
            .find(|b| b.binding.set == set && b.binding.binding == binding)
            .ok_or_else(|| format!("no binding {set}.{binding}"))
    }
}

pub(crate) fn parse_u32(s: &str) -> Result<u32, String> {
    let r = match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16),
        None if s.starts_with('-') => s.parse::<i32>().map(|v| v as u32),
        None => s.parse(),
    };
    r.map_err(|_| format!("bad number {s}"))
}

pub(crate) fn seed(case: &Case, index: usize, elem: u32) -> Vec<u8> {
    let b = &case.buffers[index];
    let mut out = vec![0u8; b.bytes as usize];
    if b.fill == Fill::Zero {
        return out;
    }
    let mut rng = SEED ^ ((index as u64) << 40) ^ (u64::from(elem) << 20);
    let small = b.fill == Fill::Small;
    // Seed bytes are random first, so padding and untyped tails are too.
    for c in out.chunks_mut(8) {
        let v = splitmix(&mut rng).to_le_bytes();
        c.copy_from_slice(&v[..c.len()]);
    }
    let mut w = Writer {
        out: &mut out,
        rng,
        small,
        top: true,
    };
    w.ty(&b.binding.block, 0, u32::MAX);
    out
}

struct Writer<'a> {
    out: &'a mut [u8],
    rng: u64,
    small: bool,
    top: bool,
}

impl Writer<'_> {
    fn put(&mut self, at: u32, bytes: &[u8]) {
        let at = at as usize;
        if let Some(dst) = self.out.get_mut(at..at + bytes.len()) {
            dst.copy_from_slice(bytes);
        }
    }

    /// A small exact value k/64, k in -128..128: products and short sums
    /// stay exact in f32, so contraction differences surface only where
    /// real rounding happens.
    fn small_float(&mut self) -> f32 {
        ((splitmix(&mut self.rng) % 256) as i32 - 128) as f32 / 64.0
    }

    fn ty(&mut self, t: &Ty, at: u32, end: u32) {
        if at as usize >= self.out.len() || at >= end {
            return;
        }
        match t {
            Ty::Float { bits: 32 } => {
                let v = self.small_float();
                self.put(at, &v.to_le_bytes());
            }
            Ty::Float { bits: 16 } => {
                let v = f16_bits(self.small_float());
                self.put(at, &v.to_le_bytes());
            }
            Ty::Float { bits: 64 } => {
                let v = f64::from(self.small_float());
                self.put(at, &v.to_le_bytes());
            }
            Ty::Bool => {
                let v = splitmix(&mut self.rng) as u32 & 1;
                self.put(at, &v.to_le_bytes());
            }
            Ty::Int { bits, .. } if self.small && self.top => {
                let v = splitmix(&mut self.rng) % 16;
                self.put(at, &v.to_le_bytes()[..*bits as usize / 8]);
            }
            Ty::Vector(e, n) => {
                for i in 0..*n {
                    self.ty(e, at + i * e.size(), end);
                }
            }
            Ty::Array(e, n, stride) => {
                let stride = (*stride).max(e.size()).max(1);
                let n = n.unwrap_or(u32::MAX);
                let mut i = 0;
                while i < n && ((at + i * stride) as usize) < self.out.len() {
                    self.ty(e, at + i * stride, end);
                    i += 1;
                }
            }
            Ty::Struct(m) => {
                let top = std::mem::replace(&mut self.top, false);
                let mut members: Vec<_> = m.iter().collect();
                members.sort_by_key(|f| f.offset);
                for f in members {
                    self.top = top && matches!(f.ty, Ty::Array(_, None, _));
                    self.ty(&f.ty, at + f.offset, end);
                }
                self.top = top;
            }
            _ => {}
        }
    }
}

fn f16_bits(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    if v == 0.0 {
        return sign;
    }
    let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let man = ((b >> 13) & 0x3ff) as u16;
    sign | ((exp as u16) << 10) | man
}

pub(crate) fn spv_files(paths: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in paths {
        let p = PathBuf::from(p);
        if p.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&p) {
                out.extend(
                    rd.flatten()
                        .map(|e| e.path())
                        .filter(|p| p.extension().is_some_and(|e| e == "spv")),
                );
            }
        } else {
            out.push(p);
        }
    }
    out.sort();
    out
}
