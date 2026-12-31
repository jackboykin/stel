use core::cell::RefCell;
use core::sync::atomic::{AtomicU32, Ordering};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use stel_core::gc::v12_0_cb::TARGETS;
use stel_glsl::{LIMITS, Num};
use stel_vk::blend::{Attachment, Blend};
use stel_vk::depth::{DepthBias, DepthStencil, StencilFace};
use stel_vk::draw::{DrawState, Raster, Rendering};
use stel_vk::internal::{ClearSpec, record_clear};
use stel_vk_defs::{
    VK_BLEND_FACTOR_CONSTANT_ALPHA, VK_BLEND_FACTOR_CONSTANT_COLOR, VK_BLEND_FACTOR_DST_ALPHA,
    VK_BLEND_FACTOR_DST_COLOR, VK_BLEND_FACTOR_ONE, VK_BLEND_FACTOR_ONE_MINUS_CONSTANT_ALPHA,
    VK_BLEND_FACTOR_ONE_MINUS_CONSTANT_COLOR, VK_BLEND_FACTOR_ONE_MINUS_DST_ALPHA,
    VK_BLEND_FACTOR_ONE_MINUS_DST_COLOR, VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
    VK_BLEND_FACTOR_ONE_MINUS_SRC_COLOR, VK_BLEND_FACTOR_SRC_ALPHA,
    VK_BLEND_FACTOR_SRC_ALPHA_SATURATE, VK_BLEND_FACTOR_SRC_COLOR, VK_BLEND_FACTOR_ZERO,
    VK_BLEND_OP_ADD, VK_BLEND_OP_MAX, VK_BLEND_OP_MIN, VK_BLEND_OP_REVERSE_SUBTRACT,
    VK_BLEND_OP_SUBTRACT, VK_COMPARE_OP_NEVER, VK_CULL_MODE_BACK_BIT, VK_CULL_MODE_FRONT_BIT,
    VK_CULL_MODE_NONE, VK_FRONT_FACE_CLOCKWISE, VK_FRONT_FACE_COUNTER_CLOCKWISE,
    VK_STENCIL_OP_DECREMENT_AND_CLAMP, VK_STENCIL_OP_DECREMENT_AND_WRAP,
    VK_STENCIL_OP_INCREMENT_AND_CLAMP, VK_STENCIL_OP_INCREMENT_AND_WRAP, VK_STENCIL_OP_INVERT,
    VK_STENCIL_OP_KEEP, VK_STENCIL_OP_REPLACE, VK_STENCIL_OP_ZERO, VkBlendFactor, VkBlendOp,
    VkCompareOp, VkExtent2D, VkOffset2D, VkRect2D, VkStencilOp, VkViewport,
};

use crate::buffer::Buffer;
use crate::door;
use crate::draw::VertexArray;
use crate::format::Swizzle;
use crate::framebuffer::{Attached, Framebuffer, lock, seen};
use crate::gl_defs::{
    GL_ALWAYS, GL_BACK, GL_CCW, GL_COLOR_BUFFER_BIT, GL_CONSTANT_ALPHA, GL_CONSTANT_COLOR, GL_DECR,
    GL_DECR_WRAP, GL_DEPTH_BUFFER_BIT, GL_DEPTH_COMPONENT16, GL_DST_ALPHA, GL_DST_COLOR,
    GL_FRAMEBUFFER_COMPLETE, GL_FRONT, GL_FRONT_AND_BACK, GL_FUNC_ADD, GL_FUNC_REVERSE_SUBTRACT,
    GL_FUNC_SUBTRACT, GL_INCR, GL_INCR_WRAP, GL_INVALID_FRAMEBUFFER_OPERATION, GL_INVERT, GL_KEEP,
    GL_LESS, GL_MAX, GL_MIN, GL_NO_ERROR, GL_ONE, GL_ONE_MINUS_CONSTANT_ALPHA,
    GL_ONE_MINUS_CONSTANT_COLOR, GL_ONE_MINUS_DST_ALPHA, GL_ONE_MINUS_DST_COLOR,
    GL_ONE_MINUS_SRC_ALPHA, GL_ONE_MINUS_SRC_COLOR, GL_REPLACE, GL_SRC_ALPHA,
    GL_SRC_ALPHA_SATURATE, GL_SRC_COLOR, GL_STENCIL_BUFFER_BIT, GL_ZERO,
};
use crate::gpu::{Gpu, Recorder};
use crate::program::{Program, Shader};
use crate::query::Query;
use crate::sync::Fence;
use crate::texture::{Renderbuffer, Rows, Sampling, TARGETS as TEXTURE_TARGETS, Texture, Unit};

pub(crate) type Ref<T> = Arc<Mutex<T>>;

pub(crate) struct Names<T> {
    of: HashMap<u32, Option<Arc<T>>>,
}

impl<T> Default for Names<T> {
    fn default() -> Self {
        Self { of: HashMap::new() }
    }
}

impl<T> Names<T> {
    pub(crate) fn reserve(&mut self) -> u32 {
        // A program may delete a lost context's names in the next one, where
        // they must be nobody's.
        static NEXT: AtomicU32 = AtomicU32::new(1);
        loop {
            let name = NEXT.fetch_add(1, Ordering::Relaxed);
            if name != 0 && !self.of.contains_key(&name) {
                self.of.insert(name, None);
                return name;
            }
        }
    }

    pub(crate) fn add(&mut self, x: Arc<T>) -> u32 {
        let name = self.reserve();
        self.of.insert(name, Some(x));
        name
    }

    pub(crate) fn get(&self, name: u32) -> Option<Arc<T>> {
        self.of.get(&name)?.clone()
    }

    pub(crate) fn remove(&mut self, name: u32) -> Option<Arc<T>> {
        self.of.remove(&name).flatten()
    }
}

impl<T> Names<Mutex<T>> {
    pub(crate) fn make(&mut self, name: u32, new: impl FnOnce() -> T) -> Ref<T> {
        let slot = self.of.entry(name).or_default();
        Arc::clone(slot.get_or_insert_with(|| Arc::new(Mutex::new(new()))))
    }

    fn sweep(&mut self, deleted: impl Fn(&T) -> bool) {
        let used = |x: &Ref<T>| Arc::strong_count(x) > 1 || !deleted(&lock(x));
        self.of.retain(|_, x| x.as_ref().is_none_or(used));
    }
}

pub(crate) struct Share {
    pub gpu: Arc<Gpu>,
    pub textures: Names<Mutex<Texture>>,
    pub buffers: Names<Mutex<Buffer>>,
    pub renderbuffers: Names<Mutex<Renderbuffer>>,
    pub samplers: Names<Mutex<Sampling>>,
    pub shaders: Names<Mutex<Shader>>,
    pub programs: Names<Mutex<Program>>,
    pub syncs: Names<Fence>,
}

impl Share {
    pub(crate) fn new(gpu: Arc<Gpu>) -> Self {
        Self {
            gpu,
            textures: Names::default(),
            buffers: Names::default(),
            renderbuffers: Names::default(),
            samplers: Names::default(),
            shaders: Names::default(),
            programs: Names::default(),
            syncs: Names::default(),
        }
    }

    pub(crate) fn sweep(&mut self) {
        self.programs.sweep(|p| p.deleted);
        self.shaders.sweep(|s| s.deleted);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Face {
    pub op: u32,
    pub reference: i32,
    pub mask: u32,
    pub write: u32,
    pub fail: u32,
    pub depth_fail: u32,
    pub pass: u32,
}

impl Face {
    pub(crate) fn test(&mut self, op: u32, reference: i32, mask: u32) {
        self.op = op;
        self.reference = reference;
        self.mask = mask;
    }

    pub(crate) fn change(&mut self, fail: u32, depth_fail: u32, pass: u32) {
        self.fail = fail;
        self.depth_fail = depth_fail;
        self.pass = pass;
    }
}

const FACE: Face = Face {
    op: GL_ALWAYS,
    reference: 0,
    mask: u32::MAX,
    write: u32::MAX,
    fail: GL_KEEP,
    depth_fail: GL_KEEP,
    pass: GL_KEEP,
};

#[derive(Clone, Copy, Default)]
pub(crate) struct Enabled {
    pub blend: bool,
    pub cull: bool,
    pub depth: bool,
    pub dither: bool,
    pub offset: bool,
    pub coverage: bool,
    pub sample_coverage: bool,
    pub scissor: bool,
    pub stencil: bool,
    pub restart: bool,
    pub discard: bool,
}

pub(crate) struct RenderState {
    pub on: Enabled,
    pub viewport: [i32; 4],
    pub scissor: [i32; 4],
    pub depth_range: [f32; 2],
    pub depth_op: u32,
    pub depth_write: bool,
    pub color_write: u32,
    pub cull: u32,
    pub front: u32,
    pub line_width: f32,
    pub offset: [f32; 2],
    pub faces: [Face; 2],
    pub factors: [u32; 4],
    pub ops: [u32; 2],
    pub blend_color: [f32; 4],
    pub clear_color: [f32; 4],
    pub clear_depth: f32,
    pub clear_stencil: i32,
}

impl Default for RenderState {
    fn default() -> Self {
        Self {
            on: Enabled {
                dither: true,
                ..Enabled::default()
            },
            viewport: [0; 4],
            scissor: [0; 4],
            depth_range: [0.0, 1.0],
            depth_op: GL_LESS,
            depth_write: true,
            color_write: 0xf,
            cull: GL_BACK,
            front: GL_CCW,
            line_width: 1.0,
            offset: [0.0; 2],
            faces: [FACE; 2],
            factors: [GL_ONE, GL_ZERO, GL_ONE, GL_ZERO],
            ops: [GL_FUNC_ADD; 2],
            blend_color: [0.0; 4],
            clear_color: [0.0; 4],
            clear_depth: 1.0,
            clear_stencil: 0,
        }
    }
}

fn factor(f: u32) -> VkBlendFactor {
    match f {
        GL_ZERO => VK_BLEND_FACTOR_ZERO,
        GL_SRC_COLOR => VK_BLEND_FACTOR_SRC_COLOR,
        GL_ONE_MINUS_SRC_COLOR => VK_BLEND_FACTOR_ONE_MINUS_SRC_COLOR,
        GL_SRC_ALPHA => VK_BLEND_FACTOR_SRC_ALPHA,
        GL_ONE_MINUS_SRC_ALPHA => VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        GL_DST_ALPHA => VK_BLEND_FACTOR_DST_ALPHA,
        GL_ONE_MINUS_DST_ALPHA => VK_BLEND_FACTOR_ONE_MINUS_DST_ALPHA,
        GL_DST_COLOR => VK_BLEND_FACTOR_DST_COLOR,
        GL_ONE_MINUS_DST_COLOR => VK_BLEND_FACTOR_ONE_MINUS_DST_COLOR,
        GL_SRC_ALPHA_SATURATE => VK_BLEND_FACTOR_SRC_ALPHA_SATURATE,
        GL_CONSTANT_COLOR => VK_BLEND_FACTOR_CONSTANT_COLOR,
        GL_ONE_MINUS_CONSTANT_COLOR => VK_BLEND_FACTOR_ONE_MINUS_CONSTANT_COLOR,
        GL_CONSTANT_ALPHA => VK_BLEND_FACTOR_CONSTANT_ALPHA,
        GL_ONE_MINUS_CONSTANT_ALPHA => VK_BLEND_FACTOR_ONE_MINUS_CONSTANT_ALPHA,
        _ => VK_BLEND_FACTOR_ONE,
    }
}

fn blend_op(o: u32) -> VkBlendOp {
    match o {
        GL_FUNC_SUBTRACT => VK_BLEND_OP_SUBTRACT,
        GL_FUNC_REVERSE_SUBTRACT => VK_BLEND_OP_REVERSE_SUBTRACT,
        GL_MIN => VK_BLEND_OP_MIN,
        GL_MAX => VK_BLEND_OP_MAX,
        _ => VK_BLEND_OP_ADD,
    }
}

/// `GL_NEVER` to `GL_ALWAYS` are in the order of Vulkan's.
pub(crate) fn compare(op: u32) -> VkCompareOp {
    VK_COMPARE_OP_NEVER + (op & 7) as i32
}

fn stencil_op(o: u32) -> VkStencilOp {
    match o {
        GL_ZERO => VK_STENCIL_OP_ZERO,
        GL_REPLACE => VK_STENCIL_OP_REPLACE,
        GL_INCR => VK_STENCIL_OP_INCREMENT_AND_CLAMP,
        GL_DECR => VK_STENCIL_OP_DECREMENT_AND_CLAMP,
        GL_INVERT => VK_STENCIL_OP_INVERT,
        GL_INCR_WRAP => VK_STENCIL_OP_INCREMENT_AND_WRAP,
        GL_DECR_WRAP => VK_STENCIL_OP_DECREMENT_AND_WRAP,
        _ => VK_STENCIL_OP_KEEP,
    }
}

pub(crate) fn rect(x: i32, y: i32, w: u32, h: u32) -> VkRect2D {
    VkRect2D {
        offset: VkOffset2D { x, y },
        extent: VkExtent2D {
            width: w,
            height: h,
        },
    }
}

impl RenderState {
    pub(crate) fn scissored(&self, [w, h]: [u32; 2]) -> VkRect2D {
        if !self.on.scissor {
            return rect(0, 0, w, h);
        }
        let [x, y, sw, sh] = self.scissor;
        let (x0, y0) = (x.clamp(0, w as i32), y.clamp(0, h as i32));
        let x1 = x.saturating_add(sw).clamp(x0, w as i32);
        let y1 = y.saturating_add(sh).clamp(y0, h as i32);
        rect(x0, y0, (x1 - x0) as u32, (y1 - y0) as u32)
    }

    pub(crate) fn draw_state(&self, to: &Target) -> DrawState {
        let on = &self.on;
        let [x, y, w, h] = self.viewport.map(|v| v.clamp(-0x8000, 0x7fff) as f32);
        let faces = self.faces.map(|f| StencilFace {
            fail: stencil_op(f.fail),
            pass: stencil_op(f.pass),
            depth_fail: stencil_op(f.depth_fail),
            compare: compare(f.op),
            compare_mask: f.mask & 0xff,
            write_mask: f.write & 0xff,
            reference: f.reference.clamp(0, 255) as u32,
        });
        let attachment = |i: usize| Attachment {
            enable: on.blend,
            src_color: factor(self.factors[0]),
            dst_color: factor(self.factors[1]),
            color_op: blend_op(self.ops[0]),
            src_alpha: factor(self.factors[2]),
            dst_alpha: factor(self.factors[3]),
            alpha_op: blend_op(self.ops[1]),
            write_mask: self.color_write & if to.opaque[i] { 7 } else { 15 },
        };
        DrawState {
            viewport: Some(VkViewport {
                x,
                y,
                width: w,
                height: h,
                minDepth: self.depth_range[0],
                maxDepth: self.depth_range[1],
            }),
            scissor: Some(self.scissored(to.size)),
            raster: Raster {
                cull: match (on.cull, self.cull) {
                    (false, _) => VK_CULL_MODE_NONE,
                    (_, GL_FRONT) => VK_CULL_MODE_FRONT_BIT,
                    (_, GL_FRONT_AND_BACK) => VK_CULL_MODE_FRONT_BIT | VK_CULL_MODE_BACK_BIT,
                    _ => VK_CULL_MODE_BACK_BIT,
                },
                // OpenGL's y goes up and Vulkan's down, which turns the winding.
                front_face: match self.front {
                    GL_CCW => VK_FRONT_FACE_CLOCKWISE,
                    _ => VK_FRONT_FACE_COUNTER_CLOCKWISE,
                },
                line_width: self.line_width,
                depth_bias: on.offset,
                discard: on.discard,
                primitive_restart: on.restart,
                flat_from_last: true,
                ..Raster::default()
            },
            depth: DepthStencil {
                depth_test: on.depth && to.depth,
                depth_write: on.depth && to.depth && self.depth_write,
                compare: compare(self.depth_op),
                stencil_test: on.stencil && to.stencil,
                front: faces[0],
                back: faces[1],
                ..DepthStencil::default()
            },
            bias: match on.offset {
                true => DepthBias {
                    // The card interpolates 16-bit depth more coarsely than
                    // its unit.
                    constant: self.offset[1] * if to.depth_16 { 4.0 } else { 1.0 },
                    clamp: 0.0,
                    slope: self.offset[0],
                },
                false => DepthBias::default(),
            },
            blend: Blend {
                attachments: core::array::from_fn(attachment),
                logic_op: None,
                constants: self.blend_color,
            },
            ..DrawState::default()
        }
    }
}

pub(crate) struct Target {
    pub size: [u32; 2],
    pub opaque: [bool; TARGETS],
    pub depth: bool,
    pub depth_16: bool,
    pub stencil: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Loss {
    Unwatched,
    Unreported,
    Reported,
}

#[derive(Clone, Copy)]
pub(crate) struct AttributeValue {
    pub words: [u32; 4],
    pub num: Num,
}

impl AttributeValue {
    pub(crate) fn read(&self) -> Vec<f64> {
        let of = |w: u32| match self.num {
            Num::Float => f64::from(f32::from_bits(w)),
            Num::Int => f64::from(w as i32),
            Num::Uint | Num::Bool => f64::from(w),
        };
        self.words.map(of).to_vec()
    }
}

#[derive(Clone)]
pub(crate) struct UniformBuffer {
    pub buffer: Ref<Buffer>,
    pub at: usize,
    pub bytes: Option<usize>,
}

pub(crate) struct Context {
    pub gpu: Arc<Gpu>,
    pub rec: Recorder,
    pub share: Ref<Share>,
    pub loss: Loss,
    panicked: bool,
    error: u32,
    pub state: RenderState,
    pub pack: Rows,
    pub unpack: Rows,
    pub active: usize,
    pub units: Vec<Unit>,
    pub default_textures: [Ref<Texture>; TEXTURE_TARGETS.len()],
    pub buffers: HashMap<u32, Ref<Buffer>>,
    pub uniform: Vec<Option<UniformBuffer>>,
    pub renderbuffer: Option<Ref<Renderbuffer>>,
    pub framebuffers: Names<Mutex<Framebuffer>>,
    pub windows: [Ref<Framebuffer>; 2],
    pub draw_to: Ref<Framebuffer>,
    pub read_from: Ref<Framebuffer>,
    pub arrays: Names<Mutex<VertexArray>>,
    pub array: Ref<VertexArray>,
    pub no_array: Ref<VertexArray>,
    pub values: [AttributeValue; ATTRIBUTES],
    pub program: Option<Ref<Program>>,
    pub queries: Names<Mutex<Query>>,
    pub timer: Option<Ref<Query>>,
}

pub(crate) const UNITS: usize = LIMITS.combined_units as usize;
pub(crate) const ATTRIBUTES: usize = LIMITS.attributes as usize;
pub(crate) const UNIFORM_BUFFERS: usize = 24;

/// Where a context waits while no thread has it.
pub(crate) type Seat = Mutex<Option<Box<Context>>>;

/// A context while a thread has it. It goes back to its seat however the
/// thread lets go of it, by its end too.
struct Taken {
    seat: Arc<Seat>,
    context: Option<Box<Context>>,
}

impl Drop for Taken {
    fn drop(&mut self) {
        door(Default::default, || {
            if let Some(mut c) = self.context.take() {
                c.run(|c| c.rec.flush());
                *lock(&self.seat) = Some(c);
            }
        });
    }
}

#[derive(Default)]
struct Current {
    taken: Option<Taken>,
    handles: [usize; 3],
}

thread_local! {
    static CURRENT: RefCell<Current> = const {
        RefCell::new(Current { taken: None, handles: [0; 3] })
    };
}

/// None in a program's last handlers, which run after the thread's own state
/// is gone.
fn current<R>(f: impl FnOnce(&mut Current) -> R) -> Option<R> {
    let f = |c: &RefCell<Current>| c.try_borrow_mut().ok().map(|mut c| f(&mut c));
    CURRENT.try_with(f).ok()?
}

/// The context's, and the surfaces' that are drawn to and read from.
pub(crate) fn handles() -> [usize; 3] {
    current(|now| now.handles).unwrap_or_default()
}

pub(crate) fn sit(seat: Option<Arc<Seat>>, handles: [usize; 3]) -> bool {
    even_lost(|c| c.rec.flush());
    let done = current(|now| {
        let had = now.taken.as_ref().map(|t| Arc::as_ptr(&t.seat));
        if had != seat.as_ref().map(Arc::as_ptr) {
            let taken = seat.as_ref().map(|seat| {
                let context = Some(lock(seat).take()?);
                let seat = Arc::clone(seat);
                Some(Taken { seat, context })
            });
            if let Some(None) = taken {
                return false;
            }
            now.taken = taken.flatten();
        }
        now.handles = handles;
        true
    });
    done.unwrap_or(seat.is_none())
}

pub(crate) fn even_lost<R: Default>(f: impl FnOnce(&mut Context) -> R) -> R {
    let ran = current(|now| Some(now.taken.as_mut()?.context.as_mut()?.run(f)));
    ran.flatten().unwrap_or_default()
}

pub(crate) fn with<R: Default>(f: impl FnOnce(&mut Context) -> R) -> R {
    even_lost(|c| match c.is_lost() {
        true => R::default(),
        false => f(c),
    })
}

impl Context {
    pub(crate) fn new(gpu: Arc<Gpu>, share: Ref<Share>, loss: Loss) -> Self {
        let windows = [0; 2].map(|name| Arc::new(Mutex::new(Framebuffer::new(name))));
        let no_array = Arc::new(Mutex::new(VertexArray::default()));
        let words = [0, 0, 0, 1f32.to_bits()];
        Self {
            rec: Recorder::new(Arc::clone(&gpu)),
            gpu,
            share,
            loss,
            panicked: false,
            error: GL_NO_ERROR,
            state: RenderState::default(),
            pack: Rows::default(),
            unpack: Rows::default(),
            active: 0,
            units: vec![Unit::default(); UNITS],
            default_textures: TEXTURE_TARGETS.map(|t| Arc::new(Mutex::new(Texture::new(0, t)))),
            buffers: HashMap::new(),
            uniform: vec![None; UNIFORM_BUFFERS],
            renderbuffer: None,
            framebuffers: Names::default(),
            draw_to: Arc::clone(&windows[0]),
            read_from: Arc::clone(&windows[1]),
            windows,
            arrays: Names::default(),
            array: Arc::clone(&no_array),
            no_array,
            values: [AttributeValue {
                words,
                num: Num::Float,
            }; ATTRIBUTES],
            program: None,
            queries: Names::default(),
            timer: None,
        }
    }

    fn run<R: Default>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let ran = door(|| None, || Some(f(self)));
        ran.unwrap_or_else(|| {
            self.panicked = true;
            self.rec.abandon();
            R::default()
        })
    }

    pub(crate) fn is_lost(&self) -> bool {
        self.panicked || self.gpu.is_lost()
    }

    pub(crate) fn fail(&mut self, error: u32) {
        if self.error == GL_NO_ERROR {
            self.error = error;
        }
    }

    pub(crate) fn take_error(&mut self) -> u32 {
        core::mem::replace(&mut self.error, GL_NO_ERROR)
    }

    pub(crate) fn begin_rendering(&mut self) -> Option<Target> {
        let to = Arc::clone(&self.draw_to);
        let to = lock(&to);
        if to.status() != GL_FRAMEBUFFER_COMPLETE {
            self.fail(GL_INVALID_FRAMEBUFFER_OPERATION);
            return None;
        }
        let size = to.size();
        let mut opaque = [false; TARGETS];
        let mut colors = [None; TARGETS];
        for i in 0..TARGETS {
            let Some(aim) = to.draw_target(i) else {
                continue;
            };
            self.rec.hold(&aim.store);
            colors[i] = aim.store.color(aim.level, aim.layer);
            opaque[i] = aim.store.fmt.swizzle == Swizzle::Opaque;
        }
        let depth_16 = seen(&to.depth).is_some_and(|a| a.store.fmt.gl == GL_DEPTH_COMPONENT16);
        let deep = to.depth.as_ref().or(to.stencil.as_ref());
        let depth = deep.and_then(Attached::subresource).and_then(|aim| {
            self.rec.hold(&aim.store);
            aim.store.depth(aim.level, aim.layer)
        });
        let next = Rendering {
            colors,
            depth,
            resolves: Default::default(),
            area: rect(0, 0, size[0], size[1]),
            layers: 1,
            view_mask: 0,
        };
        let there = self.rec.cb.state.rendering;
        let same =
            |r: Rendering| r.colors == next.colors && r.depth == next.depth && r.area == next.area;
        if !there.is_some_and(same) {
            self.rec.end_rendering();
            self.rec.cb.state.rendering = Some(next);
        }
        Some(Target {
            size,
            opaque,
            depth: to.depth.is_some(),
            depth_16,
            stencil: to.stencil.is_some(),
        })
    }

    pub(crate) fn clear(&mut self, mask: u32) {
        let l = &self.state;
        let mut spec = ClearSpec::default();
        if mask & GL_COLOR_BUFFER_BIT != 0 {
            spec.colors = [Some(l.clear_color); TARGETS];
        }
        if mask & GL_DEPTH_BUFFER_BIT != 0 && l.depth_write {
            spec.depth = Some(l.clear_depth);
        }
        if mask & GL_STENCIL_BUFFER_BIT != 0 {
            spec.stencil = Some(l.clear_stencil as u32 & 0xff);
        }
        self.clear_with(spec);
    }

    pub(crate) fn clear_with(&mut self, mut spec: ClearSpec) {
        let Some(to) = self.begin_rendering() else {
            return;
        };
        if self.state.on.discard {
            return;
        }
        spec.depth = spec.depth.filter(|_| to.depth);
        spec.stencil = spec.stencil.filter(|_| to.stencil);
        spec.keep_color = !self.state.color_write & 0xf;
        spec.keep_stencil = !self.state.faces[0].write & 0xff;
        // Blending must read the alpha that the format lacks as one.
        for (c, _) in spec.colors.iter_mut().zip(to.opaque).filter(|(_, o)| *o) {
            if let Some(c) = c {
                c[3] = 1.0;
            }
        }
        let area = self.state.scissored(to.size);
        let Some(r) = self.rec.cb.state.rendering else {
            return;
        };
        record_clear(&mut self.rec.cb, &r, area, 0..1, &spec);
    }
}
