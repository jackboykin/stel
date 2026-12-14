use std::collections::HashMap;

use stel_compiler::gfx12::raw;

#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub offset: u32,
    pub ty: Ty,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Bool,
    Int { bits: u32, signed: bool },
    Float { bits: u32 },
    Vector(Box<Ty>, u32),
    Array(Box<Ty>, Option<u32>, u32),
    Struct(Vec<Member>),
    Opaque,
}

impl Ty {
    pub fn size(&self) -> u32 {
        match self {
            Ty::Bool => 4,
            Ty::Int { bits, .. } | Ty::Float { bits } => bits / 8,
            Ty::Vector(e, n) => e.size() * n,
            Ty::Array(_, n, stride) => n.unwrap_or(0) * stride,
            Ty::Struct(m) => m.iter().map(|f| f.offset + f.ty.size()).max().unwrap_or(0),
            Ty::Opaque => 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Binding {
    pub set: u32,
    pub binding: u32,
    pub count: u32,
    pub uniform: bool,
    pub writable: bool,
    pub block: Ty,
}

#[derive(Debug, Default)]
pub struct Interface {
    pub local: [u32; 3],
    pub bindings: Vec<Binding>,
    pub push: Option<Ty>,
    pub uses_images: bool,
    pub opaque: Vec<OpaqueBinding>,
    pub capabilities: Vec<u32>,
    pub model: u32,
}

#[derive(Clone, Debug)]
pub struct OpaqueBinding {
    pub set: u32,
    pub binding: u32,
    pub count: u32,
    pub combined: bool,
}

const SC_UNIFORM_CONSTANT: u32 = 0;
const SC_UNIFORM: u32 = 2;
const SC_PUSH: u32 = 9;
const SC_STORAGE: u32 = 12;
const DEC_BUFFER_BLOCK: u32 = 3;
const DEC_ARRAY_STRIDE: u32 = 6;
const DEC_BUILTIN: u32 = 11;
const DEC_NON_WRITABLE: u32 = 24;
const DEC_BINDING: u32 = 33;
const DEC_SET: u32 = 34;
const DEC_OFFSET: u32 = 35;
const BUILTIN_WORKGROUP_SIZE: u32 = 25;

struct Var {
    storage_class: u32,
    ptr_type: u32,
    id: u32,
}

#[derive(Default)]
struct Reader {
    member_names: HashMap<(u32, u32), String>,
    decos: HashMap<u32, Vec<(u32, u32)>>,
    member_offsets: HashMap<(u32, u32), u32>,
    member_nonwritable: HashMap<u32, bool>,
    types: HashMap<u32, Raw>,
    consts: HashMap<u32, u32>,
    composites: HashMap<u32, Vec<u32>>,
    vars: Vec<Var>,
    local: Option<[u32; 3]>,
    local_ids: Option<[u32; 3]>,
    caps: Vec<u32>,
    model: Option<u32>,
}

enum Raw {
    Bool,
    Int(u32, bool),
    Float(u32),
    Vector(u32, u32),
    Array(u32, u32),
    RuntimeArray(u32),
    Struct(Vec<u32>),
    Pointer(u32),
    SampledImage,
    Opaque,
}

fn string(words: &[u32]) -> String {
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

impl Reader {
    fn deco(&self, id: u32, d: u32) -> Option<u32> {
        self.decos.get(&id)?.iter().find(|x| x.0 == d).map(|x| x.1)
    }

    fn op(&mut self, op: u32, a: &[u32]) {
        match op {
            6 => drop(self.member_names.insert((a[0], a[1]), string(&a[2..]))),
            16 if a[1] == 17 => self.local = Some([a[2], a[3], a[4]]),
            17 => self.caps.push(a[0]),
            331 if a[1] == 38 => self.local_ids = Some([a[2], a[3], a[4]]),
            20 => drop(self.types.insert(a[0], Raw::Bool)),
            21 => drop(self.types.insert(a[0], Raw::Int(a[1], a[2] != 0))),
            22 => drop(self.types.insert(a[0], Raw::Float(a[1]))),
            23 | 24 => drop(self.types.insert(a[0], Raw::Vector(a[1], a[2]))),
            28 => drop(self.types.insert(a[0], Raw::Array(a[1], a[2]))),
            29 => drop(self.types.insert(a[0], Raw::RuntimeArray(a[1]))),
            30 => drop(self.types.insert(a[0], Raw::Struct(a[1..].to_vec()))),
            32 => drop(self.types.insert(a[0], Raw::Pointer(a[2]))),
            15 if self.model.is_none() => self.model = Some(a[0]),
            27 => drop(self.types.insert(a[0], Raw::SampledImage)),
            25 | 26 => drop(self.types.insert(a[0], Raw::Opaque)),
            43 | 50 => drop(self.consts.insert(a[1], a[2])),
            48 | 49 => drop(self.consts.insert(a[1], u32::from(op == 48))),
            44 | 51 => drop(self.composites.insert(a[1], a[2..].to_vec())),
            59 => self.vars.push(Var {
                storage_class: a[2],
                ptr_type: a[0],
                id: a[1],
            }),
            71 => {
                let v = a.get(2).copied().unwrap_or(0);
                self.decos.entry(a[0]).or_default().push((a[1], v));
            }
            72 if a[2] == DEC_OFFSET => drop(self.member_offsets.insert((a[0], a[1]), a[3])),
            72 if a[2] == DEC_NON_WRITABLE => drop(self.member_nonwritable.insert(a[0], true)),
            _ => {}
        }
    }

    fn ty(&self, id: u32) -> Ty {
        match self.types.get(&id) {
            Some(Raw::Bool) => Ty::Bool,
            Some(&Raw::Int(bits, signed)) => Ty::Int { bits, signed },
            Some(&Raw::Float(bits)) => Ty::Float { bits },
            Some(&Raw::Vector(e, n)) => Ty::Vector(Box::new(self.ty(e)), n),
            Some(&Raw::Array(e, len)) => {
                let stride = self.deco(id, DEC_ARRAY_STRIDE).unwrap_or(0);
                Ty::Array(Box::new(self.ty(e)), self.consts.get(&len).copied(), stride)
            }
            Some(&Raw::RuntimeArray(e)) => {
                let stride = self.deco(id, DEC_ARRAY_STRIDE).unwrap_or(0);
                Ty::Array(Box::new(self.ty(e)), None, stride)
            }
            Some(Raw::Struct(m)) => Ty::Struct(
                m.iter()
                    .enumerate()
                    .map(|(i, &t)| {
                        let i = i as u32;
                        let offset = self.member_offsets.get(&(id, i)).copied().unwrap_or(0);
                        let name = self.member_names.get(&(id, i)).cloned().unwrap_or_default();
                        Member {
                            offset,
                            ty: self.ty(t),
                            name,
                        }
                    })
                    .collect(),
            ),
            _ => Ty::Opaque,
        }
    }

    /// Workgroup size: a WorkgroupSize builtin wins, then LocalSizeId, then
    /// LocalSize; spec constants take their default values.
    fn local(&self) -> [u32; 3] {
        let from_ids = |ids: &[u32]| -> Option<[u32; 3]> {
            Some([
                *self.consts.get(&ids[0])?,
                *self.consts.get(&ids[1])?,
                *self.consts.get(&ids[2])?,
            ])
        };
        let builtin = self.composites.iter().find(|(id, _)| {
            self.decos
                .get(id)
                .is_some_and(|d| d.contains(&(DEC_BUILTIN, BUILTIN_WORKGROUP_SIZE)))
        });
        builtin
            .and_then(|(_, c)| from_ids(c))
            .or_else(|| self.local_ids.and_then(|ids| from_ids(&ids)))
            .or(self.local)
            .unwrap_or([1, 1, 1])
    }
}

pub(crate) fn words(bytes: &[u8]) -> Result<Vec<u32>, String> {
    if !bytes.len().is_multiple_of(4) || bytes.len() < 20 {
        return Err("spir-v length is not a whole number of words".into());
    }
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect())
}

fn machine_code(shape: raw::Shape) -> Interface {
    let words = |n| {
        let word = Ty::Int {
            bits: 32,
            signed: false,
        };
        Ty::Array(Box::new(word), n, 4)
    };
    Interface {
        local: shape.workgroup,
        bindings: vec![Binding {
            set: 0,
            binding: 0,
            count: 1,
            uniform: false,
            writable: true,
            block: Ty::Struct(vec![Member {
                offset: 0,
                ty: words(None),
                name: "words".into(),
            }]),
        }],
        push: (shape.push_dwords != 0).then(|| words(Some(shape.push_dwords))),
        model: 5,
        ..Default::default()
    }
}

pub(crate) fn interface(words: &[u32]) -> Result<Interface, String> {
    if let Some(shape) = raw::shape(words) {
        return Ok(machine_code(shape));
    }
    if words[0] != 0x0723_0203 {
        return Err("not spir-v".into());
    }
    let mut r = Reader::default();
    let mut i = 5;
    while i < words.len() {
        let (len, op) = ((words[i] >> 16) as usize, words[i] & 0xffff);
        if len == 0 || i + len > words.len() {
            return Err(format!("bad instruction at word {i}"));
        }
        r.op(op, &words[i + 1..i + len]);
        i += len;
    }
    let mut out = Interface {
        local: r.local(),
        capabilities: r.caps.clone(),
        model: r.model.unwrap_or(5),
        ..Default::default()
    };
    for &Var {
        storage_class: sc,
        ptr_type: ptr,
        id: var,
    } in &r.vars
    {
        let Some(&Raw::Pointer(pointee)) = r.types.get(&ptr) else {
            continue;
        };
        let (block_id, count) = match r.types.get(&pointee) {
            Some(&Raw::Array(e, len)) => (e, r.consts.get(&len).copied().unwrap_or(1)),
            Some(&Raw::RuntimeArray(e)) => (e, 1),
            _ => (pointee, 1),
        };
        match sc {
            SC_PUSH => out.push = Some(r.ty(block_id)),
            SC_UNIFORM | SC_STORAGE => {
                let storage = sc == SC_STORAGE || r.deco(block_id, DEC_BUFFER_BLOCK).is_some();
                let writable = storage
                    && r.deco(var, DEC_NON_WRITABLE).is_none()
                    && !r.member_nonwritable.contains_key(&block_id);
                out.bindings.push(Binding {
                    set: r.deco(var, DEC_SET).unwrap_or(0),
                    binding: r.deco(var, DEC_BINDING).unwrap_or(0),
                    count,
                    uniform: !storage,
                    writable,
                    block: r.ty(block_id),
                });
            }
            SC_UNIFORM_CONSTANT => {
                out.uses_images = true;
                out.opaque.push(OpaqueBinding {
                    set: r.deco(var, DEC_SET).unwrap_or(0),
                    binding: r.deco(var, DEC_BINDING).unwrap_or(0),
                    count,
                    combined: matches!(r.types.get(&block_id), Some(Raw::SampledImage)),
                });
            }
            _ => {}
        }
    }
    Ok(out)
}

/// One record per (set, binding): aliases merged, writable if any alias is,
/// the block of the first alias whose element is a struct kept for seeding
/// (quant blocks carry the layout that matters), else the first.
pub(crate) fn merged(iface: &Interface) -> Vec<Binding> {
    let mut out: Vec<Binding> = Vec::new();
    for b in &iface.bindings {
        match out
            .iter_mut()
            .find(|o| o.set == b.set && o.binding == b.binding)
        {
            Some(o) => {
                o.writable |= b.writable;
                o.count = o.count.max(b.count);
                if !has_struct_elements(&o.block) && has_struct_elements(&b.block) {
                    o.block = b.block.clone();
                }
            }
            None => out.push(b.clone()),
        }
    }
    out.sort_by_key(|b| (b.set, b.binding));
    out
}

fn has_struct_elements(block: &Ty) -> bool {
    matches!(block, Ty::Struct(m) if m.iter().any(|f| matches!(&f.ty, Ty::Array(e, None, _) if matches!(**e, Ty::Struct(_)))))
}
