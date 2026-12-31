use std::sync::Arc;

use stel_core::gc::v12_0_rsrc::raw_buffer;
use stel_glsl::{self as glsl, Dim, Num};
use stel_vk::draw::Draw;
use stel_vk::memory::room_for;
use stel_vk::render::record_draw_on;
use stel_vk::vertex::{Attribute, Bound, IndexBuffer, VertexInput};
use stel_vk_defs::{
    VK_FORMAT_R32G32B32A32_SFLOAT, VK_FORMAT_R32G32B32A32_SINT, VK_FORMAT_R32G32B32A32_UINT,
    VK_INDEX_TYPE_UINT16, VK_INDEX_TYPE_UINT32, VK_PRIMITIVE_TOPOLOGY_LINE_LIST,
    VK_PRIMITIVE_TOPOLOGY_LINE_STRIP, VK_PRIMITIVE_TOPOLOGY_POINT_LIST,
    VK_PRIMITIVE_TOPOLOGY_TRIANGLE_FAN, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
    VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, VkFormat, VkPrimitiveTopology,
};

use crate::api::Client;
use crate::buffer::Buffer;
use crate::context::{ATTRIBUTES, AttributeValue, Context, Ref};
use crate::format::{Kind, fetched};
use crate::framebuffer::lock;
use crate::gl_defs::{
    GL_BYTE, GL_FIXED, GL_FLOAT, GL_HALF_FLOAT, GL_HALF_FLOAT_OES, GL_INT, GL_INT_2_10_10_10_REV,
    GL_INVALID_ENUM, GL_INVALID_OPERATION, GL_LINE_LOOP, GL_LINE_STRIP, GL_LINES, GL_OUT_OF_MEMORY,
    GL_POINTS, GL_SHORT, GL_TEXTURE_2D, GL_TEXTURE_2D_ARRAY, GL_TEXTURE_3D, GL_TEXTURE_CUBE_MAP,
    GL_TEXTURE_EXTERNAL_OES, GL_TRIANGLE_FAN, GL_TRIANGLE_STRIP, GL_UNSIGNED_BYTE, GL_UNSIGNED_INT,
    GL_UNSIGNED_INT_2_10_10_10_REV, GL_UNSIGNED_SHORT,
};
use crate::program::{Executable, Program};
use crate::texture::{AS_THEY_ARE, slot};

#[derive(Clone, Default)]
pub(crate) enum Place {
    #[default]
    Nowhere,
    Client(Client),
    Buffer(Ref<Buffer>, usize),
}

#[derive(Clone)]
pub(crate) struct Array {
    pub on: bool,
    pub size: usize,
    pub ty: u32,
    pub kind: Kind,
    pub stride: usize,
    pub place: Place,
    pub divisor: u32,
}

#[derive(Clone)]
pub(crate) struct VertexArray {
    pub name: u32,
    pub arrays: [Array; ATTRIBUTES],
    pub elements: Option<Ref<Buffer>>,
}

impl Default for VertexArray {
    fn default() -> Self {
        let none = Array {
            on: false,
            size: 4,
            ty: GL_FLOAT,
            kind: Kind::Scaled,
            stride: 0,
            place: Place::Nowhere,
            divisor: 0,
        };
        Self {
            name: 0,
            arrays: core::array::from_fn(|_| none.clone()),
            elements: None,
        }
    }
}

fn type_bytes(ty: u32) -> usize {
    match ty {
        GL_UNSIGNED_BYTE | GL_BYTE => 1,
        GL_UNSIGNED_SHORT | GL_SHORT | GL_HALF_FLOAT | GL_HALF_FLOAT_OES => 2,
        _ => 4,
    }
}

impl Array {
    fn bytes(&self) -> usize {
        match self.ty {
            GL_INT_2_10_10_10_REV | GL_UNSIGNED_INT_2_10_10_10_REV => 4,
            ty => self.size * type_bytes(ty),
        }
    }

    fn step(&self) -> usize {
        if self.stride == 0 {
            self.bytes()
        } else {
            self.stride
        }
    }

    fn float(&self, word: [u8; 4]) -> f32 {
        let v = match self.ty {
            GL_UNSIGNED_INT => f64::from(u32::from_le_bytes(word)),
            _ => f64::from(i32::from_le_bytes(word)),
        };
        let one = match (self.ty, self.kind) {
            (GL_FIXED, _) => 65536.0,
            (GL_INT, Kind::Normalized) => f64::from(i32::MAX),
            (GL_UNSIGNED_INT, Kind::Normalized) => f64::from(u32::MAX),
            _ => return v as f32,
        };
        let least = if self.ty == GL_INT { -1.0 } else { f64::MIN };
        (v / one).max(least) as f32
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Indices {
    pub ty: u32,
    pub at: Client,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Ask {
    pub mode: u32,
    pub first: u32,
    pub count: usize,
    pub instances: u32,
    pub indices: Option<Indices>,
    pub base: i32,
}

enum Order {
    InTurn,
    Card(IndexBuffer),
    Listed(Vec<u32>),
}

const MOST_STRIDE: usize = (1 << 14) - 1;

const RESTART: u32 = u32::MAX;

/// The card has no loops, and the list that makes one is ours.
const LONGEST_LOOP: usize = 1 << 26;

fn closed(loops: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(loops.len() + 2);
    for part in loops.split(|&i| i == RESTART) {
        if let Some(&first) = part.first() {
            out.extend(part);
            out.extend([first, RESTART]);
        }
    }
    out
}

fn topology(mode: u32) -> VkPrimitiveTopology {
    match mode {
        GL_POINTS => VK_PRIMITIVE_TOPOLOGY_POINT_LIST,
        GL_LINES => VK_PRIMITIVE_TOPOLOGY_LINE_LIST,
        GL_LINE_LOOP | GL_LINE_STRIP => VK_PRIMITIVE_TOPOLOGY_LINE_STRIP,
        GL_TRIANGLE_STRIP => VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP,
        GL_TRIANGLE_FAN => VK_PRIMITIVE_TOPOLOGY_TRIANGLE_FAN,
        _ => VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
    }
}

struct Fetch {
    format: VkFormat,
    bound: Bound,
    stride: usize,
}

impl Context {
    pub(crate) fn draw(&mut self, ask: Ask) {
        if ask.mode > GL_TRIANGLE_FAN {
            return self.fail(GL_INVALID_ENUM);
        }
        let Some(program) = self.program.clone() else {
            return;
        };
        let program = lock(&program);
        let Some(ready) = program.executable.clone() else {
            return self.fail(GL_INVALID_OPERATION);
        };
        if ask.count == 0 || ask.instances == 0 {
            return;
        }
        let array = Arc::clone(&self.array);
        let array = lock(&array);
        let order = match self.order(&array, &ask) {
            Ok(order) => order,
            Err(e) => return self.fail(e),
        };

        let mut input = VertexInput::default();
        let mut bounds = [Bound::default(); ATTRIBUTES];
        let mut span = None;
        let slots = |a: &glsl::Attribute| a.location..a.location + a.slots;
        for at in ready.linked.attributes.iter().flat_map(slots) {
            let at = at as usize;
            let v = &array.arrays[at];
            let fetch = match self.direct(v, at) {
                Some(fetch) => Some(fetch),
                None => {
                    let span = *span.get_or_insert_with(|| self.span(&array, &ask, &order));
                    self.gathered(v, span, ask.instances)
                }
            };
            let Some(fetch) = fetch.or_else(|| self.constant(at)) else {
                return self.fail(GL_OUT_OF_MEMORY);
            };
            input.attributes[at] = Some(Attribute {
                binding: at as u32,
                format: fetch.format,
                offset: 0,
            });
            input.strides[at] = fetch.stride as u32;
            if v.divisor != 0 && v.on {
                input.per_instance |= 1 << at;
                input.divisors[at] = v.divisor;
            }
            bounds[at] = fetch.bound;
        }

        let Some(set) = self.set(&program, &ready) else {
            return;
        };
        let draw = |index| Draw::Indexed {
            indices: index,
            instances: ask.instances,
            first_index: 0,
            vertex_offset: ask.base,
            first_instance: 0,
        };
        let (index, draw) = match order {
            Order::InTurn => {
                let draw = Draw::Direct {
                    vertices: ask.count as u32,
                    instances: ask.instances,
                    first_vertex: ask.first,
                    first_instance: 0,
                };
                (None, draw)
            }
            Order::Card(index) => (Some(index), draw(ask.count as u32)),
            Order::Listed(list) => {
                let Ok(va) = self.rec.cb.upload_words(&list) else {
                    return self.fail(GL_OUT_OF_MEMORY);
                };
                let index = IndexBuffer {
                    va,
                    bytes: list.len() as u64 * 4,
                    ty: VK_INDEX_TYPE_UINT32,
                };
                (Some(index), draw(list.len() as u32))
            }
        };
        // Only here: reading a buffer above may flush, which ends a rendering.
        let Some(to) = self.begin_rendering() else {
            return;
        };
        let mut state = self.state.draw_state(&to);
        state.vertex_input = input;
        state.raster.topology = topology(ask.mode);
        state.raster.primitive_restart |= ask.mode == GL_LINE_LOOP;
        self.rec.cb.bind(&ready.pipe);
        let st = &mut self.rec.cb.state;
        st.graphics_sets[0] = set;
        st.vertex_buffers[..ATTRIBUTES].copy_from_slice(&bounds);
        st.index = index;
        st.draw = state;
        record_draw_on(&mut self.rec.cb, draw);
    }

    fn order(&mut self, array: &VertexArray, ask: &Ask) -> Result<Order, u32> {
        let looped = ask.mode == GL_LINE_LOOP;
        if looped && ask.count > LONGEST_LOOP {
            return Err(GL_OUT_OF_MEMORY);
        }
        let Some(i) = ask.indices else {
            let all = ask.first..ask.first + ask.count as u32;
            return Ok(match looped {
                true => Order::Listed(all.chain([ask.first, RESTART]).collect()),
                false => Order::InTurn,
            });
        };
        let ty = match i.ty {
            GL_UNSIGNED_SHORT => Some(VK_INDEX_TYPE_UINT16),
            GL_UNSIGNED_INT => Some(VK_INDEX_TYPE_UINT32),
            _ => None,
        };
        let at = i.at.offset();
        let ty = ty.filter(|_| !looped && at.is_multiple_of(type_bytes(i.ty)));
        if let Some((ty, b)) = ty.zip(array.elements.as_ref()) {
            let mut b = lock(b);
            let bytes = b.size.saturating_sub(at) as u64;
            let mem = b.used_by(&mut self.rec).ok_or(GL_INVALID_OPERATION)?;
            let va = mem.chunk.va + at as u64;
            return Ok(Order::Card(IndexBuffer { va, bytes, ty }));
        }
        let list = self.listed(array, i, ask.count)?;
        Ok(Order::Listed(if looped { closed(&list) } else { list }))
    }

    fn listed(&mut self, array: &VertexArray, i: Indices, count: usize) -> Result<Vec<u32>, u32> {
        let each = type_bytes(i.ty);
        let bytes = match &array.elements {
            Some(b) => {
                let read = lock(b).read(&mut self.rec, i.at.offset(), count * each);
                read.ok_or(GL_OUT_OF_MEMORY)?
            }
            None => i.at.read(0, count * each).ok_or(GL_INVALID_OPERATION)?,
        };
        let restart = match i.ty {
            GL_UNSIGNED_BYTE => 0xff,
            GL_UNSIGNED_SHORT => 0xffff,
            _ => RESTART,
        };
        let restarts = self.state.on.restart;
        let word = |c: &[u8]| {
            let mut w = [0; 4];
            w[..each].copy_from_slice(c);
            match u32::from_le_bytes(w) {
                w if w == restart && restarts => RESTART,
                w => w,
            }
        };
        let mut list = room_for(bytes.len() / each).ok_or(GL_OUT_OF_MEMORY)?;
        list.extend(bytes.chunks_exact(each).map(word));
        Ok(list)
    }

    fn span(&mut self, array: &VertexArray, ask: &Ask, order: &Order) -> [usize; 2] {
        let from_card;
        let list = match (order, ask.indices) {
            (Order::Listed(list), _) => list,
            (Order::Card(_), Some(i)) => {
                from_card = self.listed(array, i, ask.count).unwrap_or_default();
                &from_card
            }
            _ => return [ask.first as usize, ask.first as usize + ask.count - 1],
        };
        let real = || list.iter().filter(|&&i| i != RESTART);
        let of = |i: Option<&u32>| {
            let i = i64::from(i.copied().unwrap_or(0)) + i64::from(ask.base);
            usize::try_from(i).unwrap_or(0)
        };
        [of(real().min()), of(real().max())]
    }

    fn constant(&mut self, at: usize) -> Option<Fetch> {
        let AttributeValue { words, num } = self.values[at];
        let format = match num {
            Num::Float => VK_FORMAT_R32G32B32A32_SFLOAT,
            Num::Int => VK_FORMAT_R32G32B32A32_SINT,
            Num::Uint | Num::Bool => VK_FORMAT_R32G32B32A32_UINT,
        };
        let va = self.rec.cb.upload_words(&words).ok()?;
        Some(Fetch {
            format,
            bound: Bound { va, bytes: 16 },
            stride: 0,
        })
    }

    /// The card fetches only components that lie at multiples of their size.
    fn direct(&mut self, v: &Array, at: usize) -> Option<Fetch> {
        if !v.on {
            return self.constant(at);
        }
        let Place::Buffer(b, from) = &v.place else {
            return None;
        };
        let format = fetched(v.size, v.ty, v.kind)?;
        let mut b = lock(b);
        let fits = (from | v.step()).is_multiple_of(type_bytes(v.ty)) && v.step() <= MOST_STRIDE;
        if !fits {
            return None;
        }
        let from = (*from).min(b.size);
        let bytes = (b.size - from) as u64;
        let va = b.used_by(&mut self.rec)?.chunk.va + from as u64;
        Some(Fetch {
            format,
            bound: Bound { va, bytes },
            stride: v.step(),
        })
    }

    fn gathered(&mut self, v: &Array, span: [usize; 2], instances: u32) -> Option<Fetch> {
        let [low, high] = match v.divisor {
            0 => span,
            d => [0, ((instances - 1) / d) as usize],
        };
        let (step, bytes) = (v.step(), v.bytes());
        let (skipped, len) = (low.saturating_mul(step), (high - low).saturating_mul(step));
        let len = len.saturating_add(bytes);
        let from = match &v.place {
            Place::Client(c) => c.read(skipped, len)?,
            Place::Buffer(b, at) => lock(b).read(&mut self.rec, at.saturating_add(skipped), len)?,
            Place::Nowhere => return None,
        };
        let same = fetched(v.size, v.ty, v.kind);
        let stride = same.map_or(4 * v.size, |_| bytes.next_multiple_of(4));
        let there = from
            .len()
            .checked_sub(bytes)
            .map_or(0, |last| last / step + 1);
        let mut out = room_for(there * stride)?;
        for i in 0..there {
            let element = &from[i * step..i * step + bytes];
            match same {
                Some(_) => out.extend(element),
                None => {
                    let words = element.as_chunks().0.iter();
                    out.extend(words.flat_map(|&w| v.float(w).to_le_bytes()));
                }
            }
            out.resize(out.len().next_multiple_of(4), 0);
        }
        let va = self.rec.cb.upload_bytes(&out, 16).ok()?;
        let skipped = if there == 0 { 0 } else { (low * stride) as u64 };
        Some(Fetch {
            format: same.or_else(|| fetched(v.size, GL_FLOAT, Kind::Scaled))?,
            bound: Bound {
                va: va.wrapping_sub(skipped),
                bytes: out.len() as u64 + skipped,
            },
            stride,
        })
    }

    fn set(&mut self, program: &Program, ready: &Executable) -> Option<u64> {
        let layout = &ready.linked.layout.sets[0];
        let sizes = layout
            .bindings
            .iter()
            .map(|b| b.kind.stride_bytes() * b.count);
        let mut words = vec![0u32; (sizes.sum::<u32>() / 4) as usize];
        let mut put = |binding, i: usize, w: &[u32]| {
            let of = layout.bindings.iter().find(|b| b.binding == binding);
            if let (Some(at), Some(of)) = (layout.binding_offset(binding), of) {
                let at = at as usize / 4 + i * of.kind.stride_bytes() as usize / 4;
                words[at..at + w.len()].copy_from_slice(w);
            }
        };
        let mut values = program.values.clone();
        if let Some(at) = ready.linked.depth_range {
            let [near, far] = self.state.depth_range;
            keep(&mut values, at, &[near, far, far - near]);
        }
        for (i, &at) in program.bindings.iter().enumerate() {
            let bound = self.uniform.get(at as usize).cloned().flatten();
            let Some(bound) = bound else {
                self.fail(GL_INVALID_OPERATION);
                return None;
            };
            let mut b = lock(&bound.buffer);
            let left = b.size.saturating_sub(bound.at);
            let len = bound.bytes.unwrap_or(left).min(left) as u32;
            let Some(mem) = b.used_by(&mut self.rec) else {
                continue;
            };
            let va = mem.chunk.va + bound.at as u64;
            put(i as u32 + 1, 0, &raw_buffer(va, len));
        }
        let conformant = self.gpu.shared.props.gc.conformant_trunc_coord;
        let samplers = layout
            .bindings
            .iter()
            .filter(|b| b.binding > program.bindings.len() as u32);
        let mut units = program.units.iter().zip(&ready.linked.units);
        for b in samplers {
            let mut at = 0;
            while at < b.count as usize {
                let (&unit, read) = units.next()?;
                let first = at;
                at += read.planes();
                let target = match read.sampler.dim {
                    Dim::D2 => GL_TEXTURE_2D,
                    Dim::D3 => GL_TEXTURE_3D,
                    Dim::Cube => GL_TEXTURE_CUBE_MAP,
                    Dim::Array => GL_TEXTURE_2D_ARRAY,
                    Dim::External => GL_TEXTURE_EXTERNAL_OES,
                };
                let (Some(unit), Some(slot)) = (self.units.get(unit as usize), slot(target)) else {
                    continue;
                };
                let t = lock(
                    unit.bound[slot]
                        .as_ref()
                        .unwrap_or(&self.default_textures[slot]),
                );
                let own = unit.sampler.as_ref().map(|s| *lock(&s.1));
                let sampling = own.unwrap_or(t.sampling);
                let planes = t.words(&sampling).unwrap_or_default();
                for (at, image) in (first..at).zip(planes) {
                    let mut both = [0; 16];
                    both[..8].copy_from_slice(&image);
                    both[8..12].copy_from_slice(&sampling.words(conformant));
                    put(b.binding, at, &both);
                }
                let mut colours = AS_THEY_ARE;
                if let Some(s) = &t.store {
                    self.rec.hold(s);
                    if let Some(c) = &s.chroma {
                        self.rec.hold(&c.store);
                        colours = c.colours;
                    }
                }
                if let Some(at) = read.colours {
                    keep(&mut values, at, colours.as_flattened());
                }
            }
        }
        if !values.is_empty() {
            let va = self.rec.cb.upload_bytes(&values, 16).ok()?;
            put(0, 0, &raw_buffer(va, values.len() as u32));
        }
        self.rec.cb.upload_words(&words).ok()
    }
}

fn keep(values: &mut [u8], at: u32, floats: &[f32]) {
    let to = values[at as usize..].as_chunks_mut().0;
    to.iter_mut()
        .zip(floats)
        .for_each(|(to, f)| *to = f.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_is_a_strip_that_ends_where_it_began() {
        assert_eq!(closed(&[4, 5, 6]), [4, 5, 6, 4, RESTART]);
        let two = [RESTART, 1, 2, RESTART, RESTART, 3];
        assert_eq!(closed(&two), [1, 2, 1, RESTART, 3, 3, RESTART]);
    }

    #[test]
    fn what_the_card_has_no_floats_of_is_made_floats() {
        let of = |ty, kind, v: u32| {
            let array = Array {
                ty,
                kind,
                ..VertexArray::default().arrays[0].clone()
            };
            array.float(v.to_le_bytes())
        };
        assert_eq!(of(GL_FIXED, Kind::Normalized, 0xfffe_8000), -1.5);
        assert_eq!(of(GL_INT, Kind::Normalized, 0x8000_0000), -1.0);
        assert_eq!(of(GL_INT, Kind::Scaled, 0xffff_fffd), -3.0);
        assert_eq!(of(GL_UNSIGNED_INT, Kind::Normalized, u32::MAX), 1.0);
        assert_eq!(of(GL_UNSIGNED_INT, Kind::Scaled, 1 << 31), 2f32.powi(31));
    }
}
