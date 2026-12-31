use std::collections::HashMap;
use std::sync::Arc;

use stel_compiler::{BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc};

use super::LIMITS;
use super::emit::{PLANES, Places, colours, emit};
use super::tree::{Block, Store, Unit, Var, VarId};
use super::ty::{Dim, Sampler, Struct, Type};

#[derive(Clone, Debug)]
pub enum Home {
    Block { at: u32, stride: u32, ty: Type },
    Sampler(u32),
}

#[derive(Clone, Debug)]
pub struct Uniform {
    pub name: String,
    pub ty: Type,
    pub count: u32,
    pub location: u32,
    pub home: Home,
}

pub struct Attribute {
    pub name: String,
    pub ty: Type,
    pub location: u32,
    pub slots: u32,
}

pub struct UniformBlock {
    pub name: String,
    pub bytes: u32,
}

pub struct Linked {
    pub vertex: Vec<u32>,
    pub fragment: Vec<u32>,
    pub layout: PipelineLayoutDesc,
    pub uniforms: Vec<Uniform>,
    pub attributes: Vec<Attribute>,
    pub blocks: Vec<UniformBlock>,
    pub bytes: u32,
    pub units: Vec<Read>,
    pub depth_range: Option<u32>,
}

#[derive(Clone, Copy)]
pub struct Read {
    pub sampler: Sampler,
    pub colours: Option<u32>,
}

impl Read {
    pub fn planes(&self) -> usize {
        match self.colours {
            Some(_) => PLANES as usize,
            None => 1,
        }
    }
}

/// A variable, with each stage that has it and what it is there.
struct Shared<'a> {
    var: &'a Var,
    ids: Vec<(usize, VarId)>,
}

fn shared<'a>(units: [&'a Unit; 2], is: fn(&Var) -> bool) -> Result<Vec<Shared<'a>>, String> {
    let mut out: Vec<Shared> = Vec::new();
    let mut known = HashMap::new();
    for (stage, unit) in units.into_iter().enumerate() {
        for (id, var) in unit.vars.iter().enumerate().filter(|(_, v)| is(v)) {
            let at = *known.entry(&var.name).or_insert(out.len());
            match out.get_mut(at) {
                Some(o) if o.var.ty != var.ty => {
                    return Err(format!("the stages do not agree on what `{}` is", var.name));
                }
                Some(o) => o.ids.push((stage, id)),
                None => out.push(Shared {
                    var,
                    ids: vec![(stage, id)],
                }),
            }
        }
    }
    Ok(out)
}

fn leaves(name: &str, ty: &Type, at: u32, out: &mut Vec<Uniform>) {
    let (name, of) = match ty {
        Type::Struct(s) => {
            let (places, _) = s.std140(|_| false);
            for ((field, t), offset) in s.fields.iter().zip(places) {
                leaves(&format!("{name}.{field}"), t, at + offset, out);
            }
            return;
        }
        Type::Array(t, n) if matches!(**t, Type::Struct(_)) => {
            for i in 0..*n {
                leaves(&format!("{name}[{i}]"), t, at + i * t.stride(false), out);
            }
            return;
        }
        Type::Array(t, _) => (format!("{name}[0]"), &**t),
        _ => (name.to_owned(), ty),
    };
    let (count, stride) = match ty {
        Type::Array(t, n) => (*n, t.stride(false)),
        _ => (1, 0),
    };
    out.push(Uniform {
        name,
        ty: of.clone(),
        count,
        location: next_location(out),
        home: Home::Block {
            at,
            stride,
            ty: of.clone(),
        },
    });
}

fn next_location(uniforms: &[Uniform]) -> u32 {
    uniforms.last().map_or(0, |u| u.location + u.count)
}

pub fn link(v: &Unit, f: &Unit, asked: &HashMap<String, u32>) -> Result<Linked, String> {
    if v.es3 != f.es3 {
        return Err("the stages are of different versions".into());
    }
    let mut places = [Places::default(), Places::default()];
    let [vp, fp] = &mut places;

    let outputs = v.vars.iter().enumerate();
    let outputs = outputs.filter(|(_, o)| o.store == Store::Out);
    let outputs: HashMap<_, _> = outputs.map(|(id, o)| (&o.name, (id, o))).collect();
    let mut next = 0;
    for (id, input) in f.vars.iter().enumerate() {
        if input.store != Store::In {
            continue;
        }
        let Some(&(from, output)) = outputs.get(&input.name) else {
            if input.used {
                return Err(format!("no vertex output is called `{}`", input.name));
            }
            continue;
        };
        if output.ty != input.ty || output.flat != input.flat {
            return Err(format!(
                "the stages do not agree on what `{}` is",
                input.name
            ));
        }
        if input.used {
            vp.locations.insert(from, next);
            fp.locations.insert(id, next);
            next += input.ty.slots();
            if next > LIMITS.varyings {
                return Err("more goes between the stages than there is room for".into());
            }
        }
    }

    let mut taken = 0u32;
    let mut attributes = Vec::new();
    let inputs = v
        .vars
        .iter()
        .enumerate()
        .filter(|(_, a)| a.store == Store::In && a.used);
    let mut waiting = Vec::new();
    let mut place = |id: VarId, a: &Var, at: u32, taken: &mut u32| -> Result<(), String> {
        if at + a.ty.slots() > LIMITS.attributes {
            return Err(format!("there is no room for attribute `{}`", a.name));
        }
        *taken |= ((1 << a.ty.slots()) - 1) << at;
        vp.locations.insert(id, at);
        attributes.push(Attribute {
            name: a.name.to_string(),
            ty: a.ty.clone(),
            location: at,
            slots: a.ty.slots(),
        });
        Ok(())
    };
    for (id, a) in inputs {
        match a.location.or_else(|| asked.get(&*a.name).copied()) {
            Some(at) => place(id, a, at, &mut taken)?,
            None => waiting.push((id, a)),
        }
    }
    for (id, a) in waiting {
        let bits = (1u32 << a.ty.slots()) - 1;
        let free = (0..LIMITS.attributes).find(|at| taken >> at & bits == 0);
        place(id, a, free.unwrap_or(LIMITS.attributes), &mut taken)?;
    }

    let outputs: Vec<(VarId, &Var)> = f
        .vars
        .iter()
        .enumerate()
        .filter(|(_, o)| o.store == Store::Out)
        .collect();
    let mut taken = 0u32;
    for &(id, o) in &outputs {
        let at = match o.location {
            Some(at) => at,
            None if outputs.len() == 1 => 0,
            None => return Err(format!("output `{}` does not say where it goes", o.name)),
        };
        let bits = ((1u64 << o.ty.slots().min(32)) - 1) << at.min(31);
        if at + o.ty.slots() > LIMITS.draw_buffers || u64::from(taken) & bits != 0 {
            return Err(format!("output `{}` goes where it cannot", o.name));
        }
        taken |= bits as u32;
        fp.locations.insert(id, at);
    }

    let numbers = shared([v, f], |v| {
        v.store == Store::Uniform && v.used && v.ty.sampler().is_none()
    })?;
    let samplers = shared([v, f], |v| {
        v.store == Store::Uniform && v.used && v.ty.sampler().is_some()
    })?;
    let external = |var: &Var| var.ty.sampler().is_some_and(|s| s.dim == Dim::External);
    let mut fields = Vec::new();
    for Shared { var, ids } in &numbers {
        for &(stage, id) in ids {
            places[stage].members.insert(id, fields.len() as u32);
        }
        fields.push((var.name.to_string(), var.ty.clone()));
    }
    for Shared { var, ids } in samplers.iter().filter(|s| external(s.var)) {
        for &(stage, id) in ids {
            places[stage].colours.insert(id, fields.len() as u32);
        }
        fields.push((format!("gl_Colours_{}", var.name), colours()));
    }
    let many = "more uniforms than there is room for";
    let defaults = Arc::new(Struct::new("gl_Uniforms", fields).map_err(|_| many)?);
    let (at, bytes) = defaults.std140(|_| false);
    if bytes > LIMITS.uniform_vectors * 16 * 2 {
        return Err(many.into());
    }
    let mut uniforms = Vec::new();
    for (Shared { var, .. }, &at) in numbers.iter().zip(&at) {
        leaves(&var.name, &var.ty, at, &mut uniforms);
    }
    let mut colours_at = at.into_iter().skip(numbers.len());
    let mut bindings = Vec::new();
    let single = |binding| BindingDesc {
        binding,
        kind: BindingKind::SingleSlot,
        count: 1,
    };
    if !defaults.fields.is_empty() {
        for places in &mut places {
            places.defaults = Some(Arc::clone(&defaults));
        }
        bindings.push(single(0));
    }

    let mut blocks: Vec<UniformBlock> = Vec::new();
    let mut known: Vec<&Block> = Vec::new();
    if [v, f]
        .iter()
        .any(|u| u.blocks.len() > LIMITS.blocks as usize)
    {
        return Err("more blocks than there is room for".into());
    }
    for (unit, places) in [v, f].into_iter().zip(&mut places) {
        for b in &unit.blocks {
            let i = match known.iter().position(|o| o.ty.name == b.ty.name) {
                Some(i) if known[i].ty != b.ty || known[i].rows != b.rows => {
                    return Err(format!("the stages do not agree on block `{}`", b.ty.name));
                }
                Some(i) => i,
                None => {
                    known.push(b);
                    blocks.push(UniformBlock {
                        name: b.ty.name.clone(),
                        bytes: b.ty.std140(|i| b.rows[i]).1,
                    });
                    bindings.push(single(blocks.len() as u32));
                    blocks.len() - 1
                }
            };
            places.blocks.push(i as u32 + 1);
        }
    }

    let mut units = Vec::new();
    for Shared { var, ids } in samplers {
        let Some(sampler) = var.ty.sampler() else {
            continue;
        };
        let colours = external(var).then(|| colours_at.next()).flatten();
        let (count, name) = match &var.ty {
            Type::Array(_, n) => (*n, format!("{}[0]", var.name)),
            _ => (1, var.name.to_string()),
        };
        let binding = blocks.len() as u32 + 1 + bindings.len() as u32;
        let home = Home::Sampler(units.len() as u32);
        uniforms.push(Uniform {
            name,
            ty: var.ty.clone(),
            count,
            location: next_location(&uniforms),
            home,
        });
        if units.len() as u32 + count > LIMITS.combined_units {
            return Err("more samplers than there are texture units".into());
        }
        units.extend((0..count).map(|_| Read { sampler, colours }));
        let planes = if colours.is_some() { PLANES } else { 1 };
        bindings.push(BindingDesc {
            binding,
            kind: BindingKind::CombinedImageSampler,
            count: count * planes,
        });
        for (stage, id) in ids {
            places[stage].bindings.insert(id, binding);
        }
    }

    let near = uniforms.iter().find(|u| u.name == "gl_DepthRange.near");
    let depth_range = near.and_then(|u| match u.home {
        Home::Block { at, .. } => Some(at),
        Home::Sampler(_) => None,
    });
    Ok(Linked {
        vertex: emit(v, &places[0])?,
        fragment: emit(f, &places[1])?,
        layout: PipelineLayoutDesc {
            sets: vec![SetLayoutDesc { bindings }],
            push_bytes: 0,
        },
        uniforms,
        attributes,
        blocks,
        bytes,
        units,
        depth_range,
    })
}
