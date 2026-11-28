//! The panic sites of a relocatable x86-64 object, read from the file itself.
//!
//! A call to a panic loads the `core::panic::Location` it reports just before
//! the call (an `R_X86_64_32S` relocation), and the location holds the file,
//! line and column of the place in the source. The copies inlining makes of
//! one place share it, so a place counts once however often it was copied.

use std::collections::{BTreeMap, BTreeSet};

const SHT_SYMTAB: u32 = 2;
const SHT_RELA: u32 = 4;
const R_X86_64_PLT32: u32 = 4;
const R_X86_64_32S: u32 = 11;

struct Section {
    name: String,
    kind: u32,
    offset: usize,
    size: usize,
    link: usize,
    info: usize,
}

struct Symbol {
    name: String,
    section: usize,
    value: usize,
}

/// A relocation: the symbol it names and its addend, and its kind.
struct Rela {
    symbol: usize,
    addend: i64,
    kind: u32,
}

struct Elf<'a> {
    data: &'a [u8],
    sections: Vec<Section>,
    symbols: Vec<Symbol>,
    /// By the section they apply to, each section's relocations by offset.
    relas: BTreeMap<usize, BTreeMap<usize, Rela>>,
}

/// For each panic named, the places in the source that call it: `file:line:col`,
/// or the call's own address where it loads no location.
pub(crate) fn panic_places(
    data: &[u8],
    panics: &BTreeMap<String, &str>,
) -> Option<BTreeMap<String, BTreeSet<String>>> {
    let elf = Elf::read(data)?;
    let mut places: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (&at, relas) in &elf.relas {
        let section = &elf.sections[at];
        let code = [".text", ".init.text", ".exit.text"]
            .iter()
            .any(|p| section.name.starts_with(p));
        if !code {
            continue;
        }
        let mut location = None;
        for (&offset, rela) in relas {
            match rela.kind {
                R_X86_64_32S => location = Some(rela),
                R_X86_64_PLT32 => {
                    let called = &elf.symbols[rela.symbol].name;
                    if let Some(&panic) = panics.get(called) {
                        let place = location
                            .and_then(|l| elf.location(l))
                            .unwrap_or_else(|| format!("{}+{offset:#x}", section.name));
                        places.entry(panic.to_owned()).or_default().insert(place);
                    }
                    location = None;
                }
                _ => {}
            }
        }
    }
    Some(places)
}

impl<'a> Elf<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        let at = u64_at(data, 0x28)?;
        let entry = usize::from(u16_at(data, 0x3a)?);
        let count = usize::from(u16_at(data, 0x3c)?);
        let names = usize::from(u16_at(data, 0x3e)?);
        let header = |i: usize| -> Option<(u32, Section)> {
            let h = at.checked_add(i.checked_mul(entry)?)?;
            Some((
                u32_at(data, h)?,
                Section {
                    name: String::new(),
                    kind: u32_at(data, h + 4)?,
                    offset: u64_at(data, h + 0x18)?,
                    size: u64_at(data, h + 0x20)?,
                    link: usize::try_from(u32_at(data, h + 0x28)?).ok()?,
                    info: usize::try_from(u32_at(data, h + 0x2c)?).ok()?,
                },
            ))
        };
        let headers = (0..count).map(header).collect::<Option<Vec<_>>>()?;
        let strings = headers.get(names)?.1.offset;
        let mut sections = Vec::new();
        for (name, mut section) in headers {
            section.name = c_str(data, strings.checked_add(usize::try_from(name).ok()?)?)?;
            sections.push(section);
        }
        let table = sections.iter().find(|s| s.kind == SHT_SYMTAB)?;
        let symbol_names = sections.get(table.link)?.offset;
        let mut symbols = Vec::new();
        for s in (table.offset..table.offset + table.size).step_by(24) {
            let name = usize::try_from(u32_at(data, s)?).ok()?;
            symbols.push(Symbol {
                name: c_str(data, symbol_names.checked_add(name)?)?,
                section: usize::from(u16_at(data, s + 6)?),
                value: u64_at(data, s + 8)?,
            });
        }
        let mut relas: BTreeMap<usize, BTreeMap<usize, Rela>> = BTreeMap::new();
        for section in sections.iter().filter(|s| s.kind == SHT_RELA) {
            let into = relas.entry(section.info).or_default();
            for r in (section.offset..section.offset + section.size).step_by(24) {
                let info = u64_at(data, r + 8)?;
                into.insert(
                    u64_at(data, r)?,
                    Rela {
                        symbol: info >> 32,
                        addend: i64::from_le_bytes(data.get(r + 16..r + 24)?.try_into().ok()?),
                        kind: u32::try_from(info & 0xffff_ffff).ok()?,
                    },
                );
            }
        }
        Some(Self {
            data,
            sections,
            symbols,
            relas,
        })
    }

    /// The `file:line:col` of the location a relocation points at: a file
    /// pointer and length, then the line and the column.
    fn location(&self, rela: &Rela) -> Option<String> {
        let symbol = self.symbols.get(rela.symbol)?;
        let at = symbol
            .value
            .checked_add_signed(isize::try_from(rela.addend).ok()?)?;
        let section = self.sections.get(symbol.section)?;
        let file = self.relas.get(&symbol.section)?.get(&at)?;
        let base = section.offset.checked_add(at)?;
        let len = u64_at(self.data, base + 8)?;
        let line = u32_at(self.data, base + 16)?;
        let column = u32_at(self.data, base + 20)?;
        let name = self.symbols.get(file.symbol)?;
        let start = (self.sections.get(name.section)?.offset)
            .checked_add(name.value)?
            .checked_add_signed(isize::try_from(file.addend).ok()?)?;
        let file = std::str::from_utf8(self.data.get(start..start.checked_add(len)?)?).ok()?;
        Some(format!("{file}:{line}:{column}"))
    }
}

fn c_str(data: &[u8], at: usize) -> Option<String> {
    let rest = data.get(at..)?;
    let end = rest.iter().position(|&b| b == 0)?;
    String::from_utf8(rest[..end].to_vec()).ok()
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(data: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?)).ok()
}
