use std::collections::HashMap;
use std::sync::Arc;

use stel_glsl::{
    self as glsl, Attribute, Dim, Home, Linked, Num, Type, Uniform, UniformBlock, Unit,
};
use stel_vk::shader::OwnedPipeline;

use crate::context::Ref;
use crate::framebuffer::lock;
use crate::gl_defs as gl;
use crate::gpu::Gpu;

pub(crate) struct Shader {
    pub name: u32,
    pub vertex: bool,
    pub source: String,
    pub unit: Option<Arc<Unit>>,
    pub log: String,
    pub deleted: bool,
}

pub(crate) struct Executable {
    pub pipe: Arc<OwnedPipeline>,
    pub linked: Linked,
}

fn build(
    gpu: &Arc<Gpu>,
    v: &Unit,
    f: &Unit,
    at: &HashMap<String, u32>,
) -> Result<Executable, String> {
    let linked = glsl::link(v, f, at)?;
    let codes = [&linked.vertex[..], &linked.fragment];
    let pipe = OwnedPipeline::new(gpu, codes, &linked.layout);
    let pipe = pipe.map_err(|r| format!("the driver could not make it: {r}"))?;
    Ok(Executable { pipe, linked })
}

pub(crate) fn enumerant(ty: &Type) -> u32 {
    let of = |t: [u32; 4], n: u8| t[usize::from(n) - 1];
    match ty {
        Type::Vec(Num::Float, n) => of(
            [
                gl::GL_FLOAT,
                gl::GL_FLOAT_VEC2,
                gl::GL_FLOAT_VEC3,
                gl::GL_FLOAT_VEC4,
            ],
            *n,
        ),
        Type::Vec(Num::Int, n) => of(
            [
                gl::GL_INT,
                gl::GL_INT_VEC2,
                gl::GL_INT_VEC3,
                gl::GL_INT_VEC4,
            ],
            *n,
        ),
        Type::Vec(Num::Uint, n) => of(
            [
                gl::GL_UNSIGNED_INT,
                gl::GL_UNSIGNED_INT_VEC2,
                gl::GL_UNSIGNED_INT_VEC3,
                gl::GL_UNSIGNED_INT_VEC4,
            ],
            *n,
        ),
        Type::Vec(Num::Bool, n) => of(
            [
                gl::GL_BOOL,
                gl::GL_BOOL_VEC2,
                gl::GL_BOOL_VEC3,
                gl::GL_BOOL_VEC4,
            ],
            *n,
        ),
        Type::Mat(c, r) => match (c, r) {
            (2, 2) => gl::GL_FLOAT_MAT2,
            (3, 3) => gl::GL_FLOAT_MAT3,
            (4, 4) => gl::GL_FLOAT_MAT4,
            (2, 3) => gl::GL_FLOAT_MAT2x3,
            (2, _) => gl::GL_FLOAT_MAT2x4,
            (3, 2) => gl::GL_FLOAT_MAT3x2,
            (3, _) => gl::GL_FLOAT_MAT3x4,
            (_, 2) => gl::GL_FLOAT_MAT4x2,
            _ => gl::GL_FLOAT_MAT4x3,
        },
        Type::Sampler(s) => match (s.num, s.dim, s.shadow) {
            (_, Dim::D2, true) => gl::GL_SAMPLER_2D_SHADOW,
            (_, Dim::Cube, true) => gl::GL_SAMPLER_CUBE_SHADOW,
            (_, Dim::Array, true) => gl::GL_SAMPLER_2D_ARRAY_SHADOW,
            (Num::Int, Dim::D2, _) => gl::GL_INT_SAMPLER_2D,
            (Num::Int, Dim::D3, _) => gl::GL_INT_SAMPLER_3D,
            (Num::Int, Dim::Cube, _) => gl::GL_INT_SAMPLER_CUBE,
            (Num::Int, ..) => gl::GL_INT_SAMPLER_2D_ARRAY,
            (Num::Uint, Dim::D2, _) => gl::GL_UNSIGNED_INT_SAMPLER_2D,
            (Num::Uint, Dim::D3, _) => gl::GL_UNSIGNED_INT_SAMPLER_3D,
            (Num::Uint, Dim::Cube, _) => gl::GL_UNSIGNED_INT_SAMPLER_CUBE,
            (Num::Uint, ..) => gl::GL_UNSIGNED_INT_SAMPLER_2D_ARRAY,
            (_, Dim::D2, _) => gl::GL_SAMPLER_2D,
            (_, Dim::D3, _) => gl::GL_SAMPLER_3D,
            (_, Dim::Cube, _) => gl::GL_SAMPLER_CUBE,
            (_, Dim::Array, _) => gl::GL_SAMPLER_2D_ARRAY,
            (_, Dim::External, _) => gl::GL_SAMPLER_EXTERNAL_OES,
        },
        Type::Array(t, _) => enumerant(t),
        Type::Void | Type::Struct(_) => gl::GL_NONE,
    }
}

pub(crate) trait Scalar: Copy {
    const NUM: Num;
    fn bits(self) -> u32;
}

impl Scalar for f32 {
    const NUM: Num = Num::Float;
    fn bits(self) -> u32 {
        self.to_bits()
    }
}

impl Scalar for i32 {
    const NUM: Num = Num::Int;
    fn bits(self) -> u32 {
        self as u32
    }
}

impl Scalar for u32 {
    const NUM: Num = Num::Uint;
    fn bits(self) -> u32 {
        self
    }
}

pub(crate) struct Program {
    pub name: u32,
    pub shaders: Vec<Ref<Shader>>,
    pub bound_attributes: HashMap<String, u32>,
    pub executable: Option<Arc<Executable>>,
    pub log: String,
    pub good: bool,
    pub values: Vec<u8>,
    pub units: Vec<u32>,
    pub bindings: Vec<u32>,
    pub deleted: bool,
}

impl Program {
    pub(crate) fn new(name: u32) -> Self {
        Self {
            name,
            shaders: Vec::new(),
            bound_attributes: HashMap::new(),
            executable: None,
            log: String::new(),
            good: false,
            values: Vec::new(),
            units: Vec::new(),
            bindings: Vec::new(),
            deleted: false,
        }
    }

    pub(crate) fn link(&mut self, gpu: &Arc<Gpu>) {
        let unit = |vertex: bool| {
            let mut all = self.shaders.iter().map(|s| lock(s));
            let one = all.find(|s| s.vertex == vertex)?;
            one.unit.clone()
        };
        let made = match (unit(true), unit(false)) {
            (Some(v), Some(f)) => build(gpu, &v, &f, &self.bound_attributes),
            _ => Err("it takes a compiled vertex shader and a compiled fragment shader".into()),
        };
        self.good = made.is_ok();
        match made {
            Ok(ready) => {
                let l = &ready.linked;
                self.values = vec![0; l.bytes as usize];
                self.units = vec![0; l.units.len()];
                self.bindings = vec![0; l.blocks.len()];
                self.log.clear();
                self.executable = Some(Arc::new(ready));
            }
            Err(why) => self.log = format!("ERROR: {why}\n"),
        }
    }

    fn linked(&self) -> Option<&Linked> {
        self.executable.as_ref().map(|r| &r.linked)
    }

    pub(crate) fn uniforms(&self) -> &[Uniform] {
        self.linked().map_or(&[], |l| &l.uniforms)
    }

    pub(crate) fn attributes(&self) -> &[Attribute] {
        self.linked().map_or(&[], |l| &l.attributes)
    }

    pub(crate) fn blocks(&self) -> &[UniformBlock] {
        self.linked().map_or(&[], |l| &l.blocks)
    }

    fn at(&self, location: i32) -> Option<(&Uniform, u32)> {
        let l = u32::try_from(location).ok()?;
        let u = self
            .uniforms()
            .iter()
            .find(|u| l >= u.location && l < u.location + u.count)?;
        Some((u, l - u.location))
    }

    pub(crate) fn location(&self, name: &str) -> i32 {
        let (base, i) = match name.strip_suffix(']').and_then(|n| n.rsplit_once('[')) {
            Some((base, i)) => match i.parse::<u32>() {
                Ok(i) => (base, i),
                Err(_) => return -1,
            },
            None => (name, 0),
        };
        for u in self.uniforms() {
            let plain = u.name.strip_suffix("[0]").unwrap_or(&u.name);
            if u.name == name || plain == base && i < u.count && (i == 0 || plain != u.name) {
                return (u.location + if u.name == name { 0 } else { i }) as i32;
            }
        }
        -1
    }

    pub(crate) fn set<T: Scalar>(&mut self, location: i32, shape: [u8; 2], v: &[T]) -> bool {
        let Some((u, first)) = self.at(location) else {
            return location == -1;
        };
        let [columns, rows] = shape.map(usize::from);
        let each = columns * rows;
        let one = u.count == 1 && !u.name.ends_with(']');
        if one && v.len() > each {
            return false;
        }
        let given = v.chunks_exact(each).take((u.count - first) as usize);
        let home = u.home.clone();
        if let Home::Sampler(at) = home {
            let fits = T::NUM == Num::Int && shape == [1, 1];
            if fits {
                let units = self.units.iter_mut().skip((at + first) as usize);
                units.zip(given).for_each(|(unit, v)| *unit = v[0].bits());
            }
            return fits;
        }
        let Home::Block { at, stride, ty } = home else {
            return false;
        };
        let fits = match ty {
            Type::Vec(n, k) => shape == [1, k] && (n == T::NUM || n == Num::Bool),
            Type::Mat(c, r) => shape == [c, r] && T::NUM == Num::Float,
            _ => false,
        };
        if !fits {
            return false;
        }
        let bools = matches!(ty, Type::Vec(Num::Bool, _));
        let stored = |v: u32| match (bools, T::NUM) {
            (true, Num::Float) => u32::from(f32::from_bits(v) != 0.0),
            (true, _) => u32::from(v != 0),
            _ => v,
        };
        for (i, v) in (first..).zip(given) {
            let at = (at + i * stride) as usize;
            for (k, v) in v.iter().enumerate() {
                let at = at + k / rows * 16 + k % rows * 4;
                self.values[at..at + 4].copy_from_slice(&stored(v.bits()).to_le_bytes());
            }
        }
        true
    }

    pub(crate) fn get(&self, location: i32) -> Option<(Num, Vec<u32>)> {
        let (u, i) = self.at(location)?;
        match &u.home {
            Home::Sampler(at) => Some((Num::Int, vec![self.units[(at + i) as usize]])),
            Home::Block { at, stride, ty } => {
                let (n, [c, r]) = match ty {
                    Type::Vec(n, k) => (*n, [1, *k]),
                    Type::Mat(c, r) => (Num::Float, [*c, *r]),
                    _ => return None,
                };
                let at = (at + i * stride) as usize;
                let [c, r] = [c, r].map(usize::from);
                let places = (0..c * r).map(|k| k / r * 16 + k % r * 4);
                let word = |o: usize| {
                    let b = &self.values[at + o..at + o + 4];
                    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
                };
                Some((n, places.map(word).collect()))
            }
        }
    }
}
