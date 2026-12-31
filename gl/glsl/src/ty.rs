use std::sync::Arc;

use super::LIMITS;
use super::budget::NEST;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Num {
    Bool,
    Int,
    Uint,
    Float,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Dim {
    D2,
    D3,
    Cube,
    Array,
    External,
}

impl Dim {
    pub(crate) fn widths(self) -> [u8; 3] {
        match self {
            Self::D2 | Self::External => [2, 2, 2],
            Self::D3 => [3, 3, 3],
            Self::Cube => [3, 2, 3],
            Self::Array => [3, 3, 2],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Sampler {
    pub num: Num,
    pub dim: Dim,
    pub shadow: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Type {
    Void,
    Vec(Num, u8),
    /// Columns, then rows.
    Mat(u8, u8),
    Sampler(Sampler),
    Struct(Arc<Struct>),
    Array(Arc<Type>, u32),
}

pub(crate) type Fields = Vec<(String, Type)>;

#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Struct {
    pub name: String,
    pub fields: Vec<(String, Type)>,
    components: u32,
    deep: u32,
    holds: Holds,
}

/// The most components a type may have: what a uniform block has room for. A
/// SPIR-V instruction can name as many, with some to spare.
const MOST: u32 = LIMITS.block_bytes / 4;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct Holds {
    pub float: bool,
    pub whole: bool,
    pub bool: bool,
    pub sampler: bool,
    pub array: bool,
}

impl Struct {
    pub(crate) fn new(name: &str, fields: Fields) -> Result<Self, &'static str> {
        let (mut components, mut deep) = (0, 0);
        let mut holds = Holds::default();
        for (_, t) in &fields {
            components += t.components() as u32;
            if components > MOST {
                return Err("a type too large");
            }
            deep = deep.max(t.deep());
            let h = t.holds();
            holds = Holds {
                float: holds.float | h.float,
                whole: holds.whole | h.whole,
                bool: holds.bool | h.bool,
                sampler: holds.sampler | h.sampler,
                array: holds.array | h.array,
            };
        }
        if deep == NEST {
            return Err("structures nested too deep");
        }
        Ok(Self {
            name: name.to_owned(),
            fields,
            components,
            deep: deep + 1,
            holds,
        })
    }

    /// Where std140 puts each member, and how many bytes they reach over.
    pub(crate) fn std140(&self, rows: impl Fn(usize) -> bool) -> (Vec<u32>, u32) {
        let mut end = 0;
        let place = |(i, (_, t)): (usize, &(String, Type))| {
            let l = t.std140(rows(i));
            let at = u32::next_multiple_of(end, l.align);
            end = at + l.size;
            at
        };
        let at = self.fields.iter().enumerate().map(place).collect();
        (at, end.next_multiple_of(16))
    }
}

pub(crate) const FLOAT: Type = Type::Vec(Num::Float, 1);
pub(crate) const INT: Type = Type::Vec(Num::Int, 1);
pub(crate) const UINT: Type = Type::Vec(Num::Uint, 1);
pub(crate) const BOOL: Type = Type::Vec(Num::Bool, 1);

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Laid {
    pub align: u32,
    pub size: u32,
}

impl Type {
    pub(crate) fn named(name: &str, es3: bool) -> Option<Self> {
        let vec = |n, k: &str| match *k.as_bytes() {
            [k @ b'2'..=b'4'] => Some(Self::Vec(n, k - b'0')),
            _ => None,
        };
        let sampler = |num, dim, shadow| Some(Self::Sampler(Sampler { num, dim, shadow }));
        match name {
            "void" => Some(Self::Void),
            "float" => Some(FLOAT),
            "int" => Some(INT),
            "bool" => Some(BOOL),
            "uint" if es3 => Some(UINT),
            "sampler2D" => sampler(Num::Float, Dim::D2, false),
            "samplerCube" => sampler(Num::Float, Dim::Cube, false),
            "samplerExternalOES" => sampler(Num::Float, Dim::External, false),
            _ if name.starts_with("vec") => vec(Num::Float, &name[3..]),
            _ if name.starts_with("ivec") => vec(Num::Int, &name[4..]),
            _ if name.starts_with("bvec") => vec(Num::Bool, &name[4..]),
            _ if name.starts_with("mat") => match name.as_bytes()[3..] {
                [n @ b'2'..=b'4'] => Some(Self::Mat(n - b'0', n - b'0')),
                [c @ b'2'..=b'4', b'x', r @ b'2'..=b'4'] if es3 => {
                    Some(Self::Mat(c - b'0', r - b'0'))
                }
                _ => None,
            },
            _ if !es3 => None,
            _ if name.starts_with("uvec") => vec(Num::Uint, &name[4..]),
            _ => {
                let (num, rest) = match name.as_bytes().first()? {
                    b'i' => (Num::Int, &name[1..]),
                    b'u' => (Num::Uint, &name[1..]),
                    _ => (Num::Float, name),
                };
                let dim = rest.strip_prefix("sampler")?;
                let (dim, shadow) = match dim.strip_suffix("Shadow") {
                    Some(d) if num == Num::Float => (d, true),
                    Some(_) => return None,
                    None => (dim, false),
                };
                match dim {
                    "2D" => sampler(num, Dim::D2, shadow),
                    "3D" if !shadow => sampler(num, Dim::D3, false),
                    "Cube" => sampler(num, Dim::Cube, shadow),
                    "2DArray" => sampler(num, Dim::Array, shadow),
                    _ => None,
                }
            }
        }
    }

    pub(crate) fn num(&self) -> Option<Num> {
        match self {
            Self::Vec(n, _) => Some(*n),
            Self::Mat(..) => Some(Num::Float),
            _ => None,
        }
    }

    pub(crate) fn is_scalar(&self) -> bool {
        matches!(self, Self::Vec(_, 1))
    }

    pub(crate) fn components(&self) -> usize {
        match self {
            Self::Vec(_, n) => usize::from(*n),
            Self::Mat(c, r) => usize::from(c * r),
            Self::Struct(s) => s.components as usize,
            Self::Array(t, n) => t.components() * *n as usize,
            Self::Sampler(_) => 1,
            Self::Void => 0,
        }
    }

    pub(crate) fn array(of: Self, n: u32) -> Result<Self, &'static str> {
        match of.components().checked_mul(n as usize) {
            Some(all) if all <= MOST as usize => Ok(Self::Array(Arc::new(of), n)),
            _ => Err("a type too large"),
        }
    }

    fn deep(&self) -> u32 {
        match self {
            Self::Struct(s) => s.deep,
            Self::Array(t, _) => t.deep(),
            _ => 0,
        }
    }

    pub(crate) fn slots(&self) -> u32 {
        match self {
            Self::Mat(c, _) => u32::from(*c),
            Self::Struct(s) => s.fields.iter().map(|f| f.1.slots()).sum(),
            Self::Array(t, n) => t.slots() * n,
            _ => 1,
        }
    }

    pub(crate) fn holds(&self) -> Holds {
        let none = Holds::default();
        match self {
            Self::Vec(Num::Float, _) | Self::Mat(..) => Holds {
                float: true,
                ..none
            },
            Self::Vec(Num::Int | Num::Uint, _) => Holds {
                whole: true,
                ..none
            },
            Self::Vec(Num::Bool, _) => Holds { bool: true, ..none },
            Self::Sampler(_) => Holds {
                sampler: true,
                ..none
            },
            Self::Struct(s) => s.holds,
            Self::Array(t, _) => Holds {
                array: true,
                ..t.holds()
            },
            Self::Void => none,
        }
    }

    pub(crate) fn sampler(&self) -> Option<Sampler> {
        match self {
            Self::Sampler(s) => Some(*s),
            Self::Array(t, _) => t.sampler(),
            _ => None,
        }
    }

    pub(crate) fn std140(&self, rows: bool) -> Laid {
        let whole = |n: u32| Laid {
            align: 16,
            size: n * 16,
        };
        match self {
            Self::Vec(_, n) => {
                let n = u32::from(*n);
                Laid {
                    align: 4 * if n == 3 { 4 } else { n },
                    size: 4 * n,
                }
            }
            Self::Mat(c, r) => whole(u32::from(if rows { *r } else { *c })),
            Self::Array(t, n) => whole(t.stride(rows) / 16 * n),
            Self::Struct(s) => whole(s.std140(|_| rows).1 / 16),
            Self::Void | Self::Sampler(_) => Laid { align: 1, size: 0 },
        }
    }

    pub(crate) fn stride(&self, rows: bool) -> u32 {
        self.std140(rows).size.next_multiple_of(16)
    }
}
