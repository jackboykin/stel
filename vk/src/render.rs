use core::ptr::null;

use stel_core::gc::v12_0_cb::TARGETS;

use super::cmd::{CommandBuffer, InRendering, cb};
use super::draw::{Draw, DrawResources, Rendering, Resolve};
use super::gfx12::draw::emit_draw;
use super::gfx12::export::build_pixel_export_state;
use super::handle::handle;
use super::internal::{ClearSpec, record_clear, record_resolves};
use super::resource::{Buffer, Image};
use super::state_defs::{MAX_VBS, index_type};
use super::vertex::{Bound, IndexBuffer, vertex_table};
use super::view::ImageView;
use super::vk_defs::{
    VK_ATTACHMENT_LOAD_OP_CLEAR, VK_ATTACHMENT_LOAD_OP_DONT_CARE, VK_ATTACHMENT_LOAD_OP_LOAD,
    VK_ERROR_UNKNOWN, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT,
    VK_IMAGE_ASPECT_STENCIL_BIT, VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL,
    VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_OPTIMAL,
    VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL,
    VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL, VK_IMAGE_LAYOUT_STENCIL_READ_ONLY_OPTIMAL,
    VK_RENDERING_RESUMING_BIT, VK_RENDERING_SUSPENDING_BIT, VK_RESOLVE_MODE_AVERAGE_BIT,
    VK_RESOLVE_MODE_NONE, VK_RESOLVE_MODE_SAMPLE_ZERO_BIT, VK_STENCIL_FACE_BACK_BIT,
    VK_STENCIL_FACE_FRONT_BIT, VK_WHOLE_SIZE, VkBool32, VkBuffer, VkClearValue, VkCommandBuffer,
    VkCompareOp, VkCullModeFlags, VkDeviceSize, VkFrontFace, VkImageAspectFlags, VkImageLayout,
    VkImageView, VkIndexType, VkPrimitiveTopology, VkRect2D, VkRenderingAttachmentInfo,
    VkRenderingInfo, VkResolveModeFlagBits, VkStencilFaceFlags, VkStencilOp, VkViewport,
};
use super::xfb;

fn upload_vertex_table(c: &mut CommandBuffer) -> Option<u64> {
    let Some(t) = vertex_table(&c.state.draw.vertex_input, &c.state.vertex_buffers) else {
        c.fail(VK_ERROR_UNKNOWN, "a vertex format with no buffer form");
        return None;
    };
    if t.is_empty() {
        return Some(0);
    }
    match c.upload_words(t.as_flattened()) {
        Ok(va) => Some(va),
        Err(r) => {
            c.fail(r, "no memory for a vertex table");
            None
        }
    }
}

pub(crate) fn record_draw_on(c: &mut CommandBuffer, draw: Draw) {
    let Some(pipe_ptr) = c.state.graphics else {
        return c.fail(VK_ERROR_UNKNOWN, "draw without a graphics pipeline");
    };
    let Some(rendering) = c.state.rendering else {
        return c.fail(VK_ERROR_UNKNOWN, "draw outside rendering");
    };
    // SAFETY: bound pipeline outlives command recording.
    let pipe = unsafe { &*pipe_ptr };
    let vertex_table_va = if pipe.vs.user_data.vertex_table.is_some() {
        let Some(va) = upload_vertex_table(c) else {
            return;
        };
        va
    } else {
        0
    };
    let xfb_table_va = match pipe.vs.user_data.xfb {
        Some(_) => {
            let t = xfb::table(&c.state.xfb, c.state.draw.raster.topology);
            match c.upload_words(&t) {
                Ok(va) => va,
                Err(r) => return c.fail(r, "no memory for a transform feedback table"),
            }
        }
        None => 0,
    };
    let Ok(vs_push_va) = c.upload_push(pipe.vs.user_data.push) else {
        return;
    };
    let Ok(ps_push_va) = c.upload_push(pipe.ps.user_data.push) else {
        return;
    };
    let draw_state = &c.state.draw;
    let export = build_pixel_export_state(
        &rendering,
        &draw_state.blend,
        &draw_state.multisample,
        &pipe.ps,
    );
    let (tail_va, tail_vgprs) = match c.device().pixel_tail(export.tail_key) {
        Ok(t) => t,
        Err(e) => {
            super::report("compiling pixel export tail", &e);
            return c.fail(VK_ERROR_UNKNOWN, "pixel export tail failed");
        }
    };
    let (rings_va, rings_bytes) = c.device().rings.get().map_or((0, 0), |(r, n)| (r.va, *n));
    let scratch_bytes = pipe
        .vs
        .scratch_bytes_per_wave
        .max(pipe.ps.scratch_bytes_per_wave);
    let scratch = match c.scratch(false, scratch_bytes) {
        Ok(s) => s,
        Err(r) => return c.fail(r, "no memory for graphics scratch ring"),
    };
    let res = DrawResources {
        pipe,
        rendering,
        rings_va,
        rings_bytes,
        scratch,
        vertex_table_va,
        xfb_table_va,
        vs_push_va,
        ps_push_va,
        tail_va,
        tail_vgprs,
        export,
        view: 0,
    };
    let props = &c.device().shared.props;
    let ips = props.ips;
    let gb_addr_config = props.gc.gb_addr_config;
    let emit_one = |c: &mut CommandBuffer, res: &DrawResources| {
        let prev = c.emitted;
        let mut next = None;
        c.emit_from_state(|p, st| {
            next = Some(emit_draw(
                p,
                &ips,
                gb_addr_config,
                st,
                res,
                draw,
                prev.as_ref(),
            )?);
            Ok(())
        });
        c.emitted = next;
    };
    // Under multiview the draw is replayed once a view, each into its own
    // layer of the targets and told its view.
    if rendering.view_mask == 0 {
        return emit_one(c, &res);
    }
    for view in (0..32).filter(|v| rendering.view_mask & 1 << v != 0) {
        let res = DrawResources {
            rendering: rendering.view(view),
            view,
            ..res
        };
        emit_one(c, &res);
    }
}

fn record_draw(h: VkCommandBuffer, draw: Draw) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h) }.in_rendering(InRendering::Draw(draw));
}

pub(crate) unsafe extern "system" fn cmd_draw(
    h: VkCommandBuffer,
    vertices: u32,
    instances: u32,
    first_vertex: u32,
    first_instance: u32,
) {
    record_draw(
        h,
        Draw::Direct {
            vertices,
            instances,
            first_vertex,
            first_instance,
        },
    );
}

pub(crate) unsafe extern "system" fn cmd_draw_indexed(
    h: VkCommandBuffer,
    indices: u32,
    instances: u32,
    first_index: u32,
    vertex_offset: i32,
    first_instance: u32,
) {
    record_draw(
        h,
        Draw::Indexed {
            indices,
            instances,
            first_index,
            vertex_offset,
            first_instance,
        },
    );
}

/// # Safety
/// This driver's buffer (and count buffer, if given).
unsafe fn record_indirect(
    h: VkCommandBuffer,
    b: VkBuffer,
    offset: u64,
    indexed: bool,
    count: u32,
    stride: u32,
    count_va: Option<u64>,
) {
    if count == 0 {
        return;
    }
    // SAFETY: per the contract above.
    let va = unsafe { handle::<Buffer>(b).va } + offset;
    record_draw(
        h,
        Draw::Indirect {
            va,
            indexed,
            count,
            stride,
            count_va,
        },
    );
}

pub(crate) unsafe extern "system" fn cmd_draw_indirect(
    h: VkCommandBuffer,
    b: VkBuffer,
    offset: VkDeviceSize,
    count: u32,
    stride: u32,
) {
    // SAFETY: this driver's buffer.
    unsafe { record_indirect(h, b, offset, false, count, stride, None) };
}

pub(crate) unsafe extern "system" fn cmd_draw_indexed_indirect(
    h: VkCommandBuffer,
    b: VkBuffer,
    offset: VkDeviceSize,
    count: u32,
    stride: u32,
) {
    // SAFETY: this driver's buffer.
    unsafe { record_indirect(h, b, offset, true, count, stride, None) };
}

pub(crate) unsafe extern "system" fn cmd_draw_indirect_count(
    h: VkCommandBuffer,
    b: VkBuffer,
    offset: VkDeviceSize,
    count_buf: VkBuffer,
    count_offset: VkDeviceSize,
    max_count: u32,
    stride: u32,
) {
    // SAFETY: this driver's buffers.
    let count_va = unsafe { handle::<Buffer>(count_buf).va } + count_offset;
    // SAFETY: this driver's buffer.
    unsafe { record_indirect(h, b, offset, false, max_count, stride, Some(count_va)) };
}

pub(crate) unsafe extern "system" fn cmd_draw_indexed_indirect_count(
    h: VkCommandBuffer,
    b: VkBuffer,
    offset: VkDeviceSize,
    count_buf: VkBuffer,
    count_offset: VkDeviceSize,
    max_count: u32,
    stride: u32,
) {
    // SAFETY: this driver's buffers.
    let count_va = unsafe { handle::<Buffer>(count_buf).va } + count_offset;
    // SAFETY: this driver's buffer.
    unsafe { record_indirect(h, b, offset, true, max_count, stride, Some(count_va)) };
}

pub(crate) unsafe extern "system" fn cmd_bind_vertex_buffers(
    h: VkCommandBuffer,
    first: u32,
    n: u32,
    buffers: *const VkBuffer,
    offsets: *const VkDeviceSize,
) {
    // SAFETY: forwarded.
    unsafe { cmd_bind_vertex_buffers2(h, first, n, buffers, offsets, null(), null()) }
}

pub(crate) unsafe extern "system" fn cmd_bind_vertex_buffers2(
    h: VkCommandBuffer,
    first: u32,
    n: u32,
    buffers: *const VkBuffer,
    offsets: *const VkDeviceSize,
    sizes: *const VkDeviceSize,
    strides: *const VkDeviceSize,
) {
    // SAFETY: this driver's command buffer; `buffers` and `offsets` hold
    // `n` each, and `sizes` and `strides` are null or hold `n`; the buffers
    // are this driver's.
    let c = unsafe { cb(h) };
    if first + n > MAX_VBS {
        return c.fail(VK_ERROR_UNKNOWN, "vertex binding past the limit");
    }
    for i in 0..n as usize {
        let slot = first as usize + i;
        // SAFETY: as above; a null buffer (robustness2) binds no bytes,
        // which vertex fetch reads as zeros.
        c.state.vertex_buffers[slot] = unsafe {
            match *buffers.add(i) {
                0 => Bound { va: 0, bytes: 0 },
                b => {
                    let (b, off) = (handle::<Buffer>(b), *offsets.add(i));
                    let left = b.size.saturating_sub(off);
                    let size = match sizes.is_null() {
                        true => VK_WHOLE_SIZE,
                        false => *sizes.add(i),
                    };
                    Bound {
                        va: b.va + off,
                        bytes: if size == VK_WHOLE_SIZE {
                            left
                        } else {
                            size.min(left)
                        },
                    }
                }
            }
        };
        if !strides.is_null() {
            // SAFETY: as above. A stride is at most `maxVertexInputBindingStride`.
            c.state.draw.vertex_input.strides[slot] = unsafe { *strides.add(i) } as u32;
        }
    }
}

pub(crate) unsafe extern "system" fn cmd_bind_index_buffer(
    h: VkCommandBuffer,
    b: VkBuffer,
    offset: VkDeviceSize,
    ty: VkIndexType,
) {
    // SAFETY: forwarded.
    unsafe { cmd_bind_index_buffer2(h, b, offset, VK_WHOLE_SIZE, ty) }
}

/// Indices from `offset`, `size` bytes of them; no buffer reads as none.
pub(crate) unsafe extern "system" fn cmd_bind_index_buffer2(
    h: VkCommandBuffer,
    b: VkBuffer,
    offset: VkDeviceSize,
    size: VkDeviceSize,
    ty: VkIndexType,
) {
    // SAFETY: this driver's command buffer and buffer, or none.
    let c = unsafe { cb(h) };
    if index_type(ty).is_none() {
        return c.fail(VK_ERROR_UNKNOWN, "index type");
    }
    let (va, left) = match b {
        0 => (0, 0),
        // SAFETY: as above.
        b => unsafe {
            let b = handle::<Buffer>(b);
            (b.va + offset, b.size.saturating_sub(offset))
        },
    };
    c.state.index = Some(IndexBuffer {
        va,
        bytes: if size == VK_WHOLE_SIZE {
            left
        } else {
            size.min(left)
        },
        ty,
    });
}

pub(crate) unsafe extern "system" fn cmd_set_viewport(
    h: VkCommandBuffer,
    first: u32,
    n: u32,
    v: *const VkViewport,
) {
    // SAFETY: this driver's command buffer; `v` holds `n` viewports.
    unsafe {
        if first == 0 && n >= 1 {
            cb(h).state.draw.viewport = Some(*v);
        }
    }
}

pub(crate) unsafe extern "system" fn cmd_set_scissor(
    h: VkCommandBuffer,
    first: u32,
    n: u32,
    r: *const VkRect2D,
) {
    // SAFETY: as above.
    unsafe {
        if first == 0 && n >= 1 {
            cb(h).state.draw.scissor = Some(*r);
        }
    }
}
/// A stipple's factor and pattern, which `VK_EXT_line_rasterization`
/// brings a command for. No stippled line is offered, so no draw reads
/// them and none is kept.
pub(crate) unsafe extern "system" fn cmd_set_line_stipple(
    _h: VkCommandBuffer,
    _factor: u32,
    _pattern: u16,
) {
}

pub(crate) unsafe extern "system" fn cmd_set_line_width(h: VkCommandBuffer, width: f32) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).state.draw.raster.line_width = width };
}

pub(crate) unsafe extern "system" fn cmd_set_depth_bias(
    h: VkCommandBuffer,
    constant: f32,
    clamp: f32,
    slope: f32,
) {
    // SAFETY: this driver's command buffer.
    let b = unsafe { &mut cb(h).state.draw.bias };
    b.constant = constant;
    b.clamp = clamp;
    b.slope = slope;
}

pub(crate) unsafe extern "system" fn cmd_set_blend_constants(
    h: VkCommandBuffer,
    c: *const [f32; 4],
) {
    // SAFETY: this driver's command buffer; four constants.
    unsafe { cb(h).state.draw.blend.constants = *c };
}

pub(crate) unsafe extern "system" fn cmd_set_depth_bounds(h: VkCommandBuffer, min: f32, max: f32) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).state.draw.depth.bounds = [min, max] };
}

fn stencil(
    h: VkCommandBuffer,
    faces: VkStencilFaceFlags,
    set: impl Fn(&mut super::depth::StencilFace),
) {
    // SAFETY: this driver's command buffer.
    let d = unsafe { &mut cb(h).state.draw.depth };
    if faces & VK_STENCIL_FACE_FRONT_BIT != 0 {
        set(&mut d.front);
    }
    if faces & VK_STENCIL_FACE_BACK_BIT != 0 {
        set(&mut d.back);
    }
}

pub(crate) unsafe extern "system" fn cmd_set_stencil_compare_mask(
    h: VkCommandBuffer,
    faces: VkStencilFaceFlags,
    mask: u32,
) {
    stencil(h, faces, |f| f.compare_mask = mask);
}

pub(crate) unsafe extern "system" fn cmd_set_stencil_write_mask(
    h: VkCommandBuffer,
    faces: VkStencilFaceFlags,
    mask: u32,
) {
    stencil(h, faces, |f| f.write_mask = mask);
}

pub(crate) unsafe extern "system" fn cmd_set_stencil_reference(
    h: VkCommandBuffer,
    faces: VkStencilFaceFlags,
    reference: u32,
) {
    stencil(h, faces, |f| f.reference = reference);
}

pub(crate) unsafe extern "system" fn cmd_set_cull_mode(h: VkCommandBuffer, mode: VkCullModeFlags) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).state.draw.raster.cull = mode };
}

pub(crate) unsafe extern "system" fn cmd_set_front_face(h: VkCommandBuffer, face: VkFrontFace) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).state.draw.raster.front_face = face };
}

pub(crate) unsafe extern "system" fn cmd_set_primitive_topology(
    h: VkCommandBuffer,
    topology: VkPrimitiveTopology,
) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).state.draw.raster.topology = topology };
}

/// The device has one viewport, so the count is one.
pub(crate) unsafe extern "system" fn cmd_set_viewport_with_count(
    h: VkCommandBuffer,
    n: u32,
    v: *const VkViewport,
) {
    // SAFETY: forwarded.
    unsafe { cmd_set_viewport(h, 0, n, v) }
}

/// The device has one viewport, so the count is one.
pub(crate) unsafe extern "system" fn cmd_set_scissor_with_count(
    h: VkCommandBuffer,
    n: u32,
    r: *const VkRect2D,
) {
    // SAFETY: forwarded.
    unsafe { cmd_set_scissor(h, 0, n, r) }
}

pub(crate) unsafe extern "system" fn cmd_set_depth_test_enable(h: VkCommandBuffer, on: VkBool32) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).state.draw.depth.depth_test = on != 0 };
}

pub(crate) unsafe extern "system" fn cmd_set_depth_write_enable(h: VkCommandBuffer, on: VkBool32) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).state.draw.depth.depth_write = on != 0 };
}

pub(crate) unsafe extern "system" fn cmd_set_depth_compare_op(h: VkCommandBuffer, op: VkCompareOp) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).state.draw.depth.compare = op };
}

pub(crate) unsafe extern "system" fn cmd_set_depth_bounds_test_enable(
    h: VkCommandBuffer,
    on: VkBool32,
) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).state.draw.depth.bounds_test = on != 0 };
}

pub(crate) unsafe extern "system" fn cmd_set_stencil_test_enable(h: VkCommandBuffer, on: VkBool32) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h).state.draw.depth.stencil_test = on != 0 };
}

pub(crate) unsafe extern "system" fn cmd_set_stencil_op(
    h: VkCommandBuffer,
    faces: VkStencilFaceFlags,
    fail: VkStencilOp,
    pass: VkStencilOp,
    depth_fail: VkStencilOp,
    compare: VkCompareOp,
) {
    stencil(h, faces, |f| {
        f.fail = fail;
        f.pass = pass;
        f.depth_fail = depth_fail;
        f.compare = compare;
    });
}

pub(crate) unsafe extern "system" fn cmd_set_rasterizer_discard_enable(
    h: VkCommandBuffer,
    enable: VkBool32,
) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h) }.state.draw.raster.discard = enable != 0;
}

pub(crate) unsafe extern "system" fn cmd_set_depth_bias_enable(
    h: VkCommandBuffer,
    enable: VkBool32,
) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h) }.state.draw.raster.depth_bias = enable != 0;
}

pub(crate) unsafe extern "system" fn cmd_set_primitive_restart_enable(
    h: VkCommandBuffer,
    enable: VkBool32,
) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h) }.state.draw.raster.primitive_restart = enable != 0;
}

struct Attached<'a> {
    view: &'a ImageView,
    handle: VkImageView,
    clear: bool,
    value: VkClearValue,
    layout: VkImageLayout,
    resolve: Option<(VkImageView, VkResolveModeFlagBits)>,
}

impl Attached<'_> {
    fn resolve(&self, aspect: VkImageAspectFlags) -> Option<Resolve> {
        let (dst, mode) = self.resolve?;
        Some(Resolve {
            src: self.handle,
            dst,
            aspect,
            mode,
        })
    }
}

/// The view an attachment names, if any, along with its clear value, layout,
/// and resolve destination.
///
/// # Safety
/// `att` is null or a valid attachment naming null or this driver's view.
unsafe fn attached<'a>(
    att: *const VkRenderingAttachmentInfo,
) -> Result<Option<Attached<'a>>, &'static str> {
    // SAFETY: per the contract above.
    let Some(a) = (unsafe { att.as_ref() }).filter(|a| a.imageView != 0) else {
        return Ok(None);
    };
    let clear = match a.loadOp {
        VK_ATTACHMENT_LOAD_OP_CLEAR => true,
        VK_ATTACHMENT_LOAD_OP_LOAD | VK_ATTACHMENT_LOAD_OP_DONT_CARE => false,
        _ => return Err("unsupported attachment load op"),
    };
    let resolve = match a.resolveMode {
        VK_RESOLVE_MODE_NONE => None,
        VK_RESOLVE_MODE_AVERAGE_BIT | VK_RESOLVE_MODE_SAMPLE_ZERO_BIT => {
            (a.resolveImageView != 0).then_some((a.resolveImageView, a.resolveMode))
        }
        _ => return Err("unsupported resolve mode"),
    };
    Ok(Some(Attached {
        // SAFETY: as above.
        view: unsafe { handle::<ImageView>(a.imageView) },
        handle: a.imageView,
        clear,
        value: a.clearValue,
        layout: a.imageLayout,
        resolve,
    }))
}

fn depth_is_read_only(layout: VkImageLayout) -> bool {
    matches!(
        layout,
        VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL
            | VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL
            | VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_OPTIMAL
    )
}

fn stencil_is_read_only(layout: VkImageLayout) -> bool {
    matches!(
        layout,
        VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL
            | VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL
            | VK_IMAGE_LAYOUT_STENCIL_READ_ONLY_OPTIMAL
    )
}

/// The rendering `info` names: its colour attachments as targets, its depth
/// and stencil attachments as one depth target, and any `LOAD_OP_CLEAR` values.
///
/// # Safety
/// Valid rendering info naming this driver's views of its images.
pub(crate) unsafe fn rendering(
    info: &VkRenderingInfo,
) -> Result<(Rendering, ClearSpec), &'static str> {
    let n = info.colorAttachmentCount as usize;
    if n > TARGETS {
        return Err("more colour attachments than targets");
    }
    let mut colors = [None; TARGETS];
    let mut resolves = [None; TARGETS + 2];
    let mut clear = ClearSpec::default();
    for (i, slot) in colors.iter_mut().enumerate().take(n) {
        // SAFETY: the info holds `n` colour attachments.
        let Some(a) = (unsafe { attached(info.pColorAttachments.add(i)) })? else {
            continue;
        };
        let v = a.view;
        // SAFETY: a view's image is this driver's.
        let img = unsafe { handle::<Image>(v.image) };
        *slot = Some(
            v.color
                .and_then(|f| img.target(f, v.base_level, (v.base_layer, v.last_layer)))
                .ok_or("a colour attachment that cannot be a target")?,
        );
        if a.clear {
            // SAFETY: colour attachments supply `clearValue.color.float32`.
            clear.colors[i] = Some(unsafe { a.value.color.float32 });
        }
        resolves[i] = a.resolve(VK_IMAGE_ASPECT_COLOR_BIT);
    }
    // SAFETY: as the contract says.
    let d = unsafe { attached(info.pDepthAttachment) }?;
    // SAFETY: as the contract says.
    let s = unsafe { attached(info.pStencilAttachment) }?;
    if let Some(da) = &d {
        if da.clear {
            // SAFETY: depth attachments supply `clearValue.depthStencil.depth`.
            clear.depth = Some(unsafe { da.value.depthStencil.depth });
        }
        resolves[TARGETS] = da.resolve(VK_IMAGE_ASPECT_DEPTH_BIT);
    }
    if let Some(sa) = &s {
        if sa.clear {
            // SAFETY: stencil attachments supply `clearValue.depthStencil.stencil`.
            clear.stencil = Some(unsafe { sa.value.depthStencil.stencil });
        }
        resolves[TARGETS + 1] = sa.resolve(VK_IMAGE_ASPECT_STENCIL_BIT);
    }
    let depth = match d.as_ref().or(s.as_ref()) {
        None => None,
        Some(a) => {
            let v = a.view;
            // SAFETY: a view's image is this driver's.
            let img = unsafe { handle::<Image>(v.image) };
            let layers = (v.base_layer, v.last_layer);
            let read_only = (
                d.as_ref().is_none_or(|x| depth_is_read_only(x.layout)),
                s.as_ref().is_none_or(|x| stencil_is_read_only(x.layout)),
            );
            Some(
                img.depth_target(v.base_level, layers, read_only)
                    .ok_or("a depth attachment without depth or stencil")?,
            )
        }
    };
    // A rendering that resumes one suspended is that one going on: it loads
    // nothing again, and the one suspended resolved nothing yet.
    if info.flags & VK_RENDERING_RESUMING_BIT != 0 {
        clear = ClearSpec::default();
    }
    if info.flags & VK_RENDERING_SUSPENDING_BIT != 0 {
        resolves = [None; TARGETS + 2];
    }
    Ok((
        Rendering {
            colors,
            depth,
            resolves,
            area: info.renderArea,
            layers: info.layerCount,
            view_mask: info.viewMask,
        },
        clear,
    ))
}

/// Begin rendering on `c` from `info`, running internal clear draws for any
/// attachment with `VK_ATTACHMENT_LOAD_OP_CLEAR`.
///
/// # Safety
/// Valid rendering info naming this driver's views.
pub(crate) unsafe fn begin_rendering_on(c: &mut CommandBuffer, info: &VkRenderingInfo) {
    // SAFETY: per the contract above.
    match unsafe { rendering(info) } {
        Ok((r, clear)) => {
            c.state.rendering = Some(r);
            record_clear(c, &r, r.area, 0..r.layers, &clear);
        }
        Err(why) => c.fail(VK_ERROR_UNKNOWN, why),
    }
}

pub(crate) unsafe extern "system" fn cmd_begin_rendering(
    h: VkCommandBuffer,
    info: *const VkRenderingInfo,
) {
    // SAFETY: this driver's command buffer; valid rendering info.
    unsafe { begin_rendering_on(cb(h), &*info) };
}

/// What was drawn leaves the colour and depth caches, so that whatever comes
/// next can read it: a later subpass as much as a copy.
pub(crate) fn end_rendering_on(c: &mut CommandBuffer) {
    let ended = c.state.rendering.take();
    c.emit(|p| p.graphics_barrier());
    if let Some(r) = ended {
        record_resolves(c, &r);
    }
}

pub(crate) unsafe extern "system" fn cmd_end_rendering(h: VkCommandBuffer) {
    // SAFETY: this driver's command buffer.
    end_rendering_on(unsafe { cb(h) });
}

pub(crate) unsafe extern "system" fn cmd_bind_transform_feedback_buffers(
    h: VkCommandBuffer,
    first: u32,
    n: u32,
    buffers: *const VkBuffer,
    offsets: *const VkDeviceSize,
    sizes: *const VkDeviceSize,
) {
    // SAFETY: this driver's command buffer; `buffers` and `offsets` hold
    // `n` each, `sizes` is null or holds `n`; the buffers are this
    // driver's. A size is the lesser of the one given and what the buffer
    // holds past the offset.
    unsafe {
        let bound: Vec<Bound> = (0..n as usize)
            .map(|i| {
                let (b, off) = (handle::<Buffer>(*buffers.add(i)), *offsets.add(i));
                let left = b.size - off;
                let size = if sizes.is_null() {
                    VK_WHOLE_SIZE
                } else {
                    *sizes.add(i)
                };
                Bound {
                    va: b.va + off,
                    bytes: size.min(left),
                }
            })
            .collect();
        xfb::bind(cb(h), first as usize, &bound);
    }
}

/// The counters named, each as the binding it belongs to and its address.
///
/// # Safety
/// `counters` and `offsets` are null or hold `n`; the buffers are this
/// driver's or null.
unsafe fn counters(
    first: u32,
    n: u32,
    counters: *const VkBuffer,
    offsets: *const VkDeviceSize,
) -> Vec<(u64, u64)> {
    let n = if counters.is_null() { 0 } else { n as usize };
    (0..n)
        .filter_map(|i| {
            // SAFETY: per the contract above.
            let (buffer, offset) = unsafe {
                let offset = if offsets.is_null() {
                    0
                } else {
                    *offsets.add(i)
                };
                (*counters.add(i), offset)
            };
            // SAFETY: per the contract above.
            let va = (buffer != 0).then(|| unsafe { handle::<Buffer>(buffer) }.va + offset)?;
            Some((u64::from(first) + i as u64, va))
        })
        .collect()
}

pub(crate) unsafe extern "system" fn cmd_begin_transform_feedback(
    h: VkCommandBuffer,
    first: u32,
    n: u32,
    counter_buffers: *const VkBuffer,
    counter_offsets: *const VkDeviceSize,
) {
    // SAFETY: this driver's command buffer; the counters per the command.
    unsafe { xfb::begin(cb(h), &counters(first, n, counter_buffers, counter_offsets)) }
}

pub(crate) unsafe extern "system" fn cmd_end_transform_feedback(
    h: VkCommandBuffer,
    first: u32,
    n: u32,
    counter_buffers: *const VkBuffer,
    counter_offsets: *const VkDeviceSize,
) {
    // SAFETY: this driver's command buffer; the counters per the command.
    unsafe { xfb::end(cb(h), &counters(first, n, counter_buffers, counter_offsets)) }
}

pub(crate) unsafe extern "system" fn cmd_draw_indirect_byte_count(
    h: VkCommandBuffer,
    instances: u32,
    first_instance: u32,
    counter: VkBuffer,
    counter_offset: VkDeviceSize,
    counter_bias: u32,
    stride: u32,
) {
    if instances == 0 || stride == 0 {
        return;
    }
    // SAFETY: this driver's buffer.
    let counter_va = unsafe { handle::<Buffer>(counter).va } + counter_offset;
    record_draw(
        h,
        Draw::ByteCount {
            instances,
            first_instance,
            counter_va,
            counter_offset: counter_bias,
            stride,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::super::physical::color_encoding;
    use super::super::resource::{create_image, destroy_image};
    use super::super::view::{create_image_view, destroy_image_view};
    use super::super::vk_defs::{
        VK_FORMAT_R8G8B8A8_SRGB, VK_FORMAT_R8G8B8A8_UNORM, VK_IMAGE_ASPECT_COLOR_BIT,
        VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT, VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_2D,
        VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, VK_IMAGE_VIEW_TYPE_2D, VK_SAMPLE_COUNT_1_BIT,
        VK_SUCCESS, VkExtent3D, VkImageCreateInfo, VkImageViewCreateInfo,
    };
    use super::*;

    #[test]
    fn resolves_touch_only_the_rendered_layers_of_each_view() {
        let resolve = |layers, mask| {
            let mut info: VkRenderingInfo = crate::vk_defs::zeroed();
            info.layerCount = layers;
            info.viewMask = mask;
            // SAFETY: no attachments to dereference.
            let (r, _) = unsafe { rendering(&info) }.unwrap();
            let mut dst = [0; 6];
            r.resolve_layers(3, 1, |src, base, count| {
                for i in 0..count {
                    dst[(base + i) as usize] = src + i;
                }
            });
            dst
        };
        assert_eq!(resolve(2, 0), [0, 3, 4, 0, 0, 0]);
        assert_eq!(resolve(1, 0b1010), [0, 0, 4, 0, 6, 0]);
    }

    /// A mutable sRGB image drawn through a unorm view is drawn as unorm:
    /// an attachment's format is its view's (`VkRenderingAttachmentInfo`'s
    /// `imageView`; radv's colour surface takes `iview->vk.format`).
    #[test]
    fn a_colour_target_is_in_its_views_format() {
        let mut ici: VkImageCreateInfo = crate::vk_defs::zeroed();
        let mut vci: VkImageViewCreateInfo = crate::vk_defs::zeroed();
        let mut att: VkRenderingAttachmentInfo = crate::vk_defs::zeroed();
        let mut ri: VkRenderingInfo = crate::vk_defs::zeroed();
        ici.flags = VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT;
        ici.imageType = VK_IMAGE_TYPE_2D;
        ici.format = VK_FORMAT_R8G8B8A8_SRGB;
        ici.extent = VkExtent3D {
            width: 64,
            height: 64,
            depth: 1,
        };
        ici.mipLevels = 1;
        ici.arrayLayers = 1;
        ici.samples = VK_SAMPLE_COUNT_1_BIT;
        ici.tiling = VK_IMAGE_TILING_OPTIMAL;
        ici.usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT;
        let (mut image, mut view) = (0, 0);
        // SAFETY: valid create infos; the device is not read.
        unsafe {
            assert_eq!(create_image(0 as _, &ici, null(), &mut image), VK_SUCCESS);
            vci.image = image;
            vci.viewType = VK_IMAGE_VIEW_TYPE_2D;
            vci.format = VK_FORMAT_R8G8B8A8_UNORM;
            vci.subresourceRange.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT;
            vci.subresourceRange.levelCount = 1;
            vci.subresourceRange.layerCount = 1;
            assert_eq!(
                create_image_view(0 as _, &vci, null(), &mut view),
                VK_SUCCESS
            );
        }
        att.imageView = view;
        ri.colorAttachmentCount = 1;
        ri.pColorAttachments = &att;
        // SAFETY: the info names this driver's view of its image.
        let (r, _) = unsafe { rendering(&ri) }.unwrap();
        assert_eq!(
            r.colors[0].map(|t| t.format),
            color_encoding(VK_FORMAT_R8G8B8A8_UNORM)
        );
        assert_ne!(
            color_encoding(VK_FORMAT_R8G8B8A8_UNORM),
            color_encoding(VK_FORMAT_R8G8B8A8_SRGB)
        );
        // SAFETY: made above, used no more.
        unsafe {
            destroy_image_view(0 as _, view, null());
            destroy_image(0 as _, image, null());
        }
    }
}
