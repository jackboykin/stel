use core::ptr::null;

use stel_core::gc::v12_0_cb::TARGETS;

use super::cmd::{CommandBuffer, InRendering, Refusal, cb};
use super::draw::{Draw, DrawResources, Rendering, Resolve, rasterized_prim};
use super::gfx12::draw::emit_draw;
use super::gfx12::export::build_pixel_export_state;
use super::handle::handle;
use super::internal::{ClearSpec, record_clear, record_resolves};
use super::resource::{Buffer, Image};
use super::state_defs::{MAX_VBS, index_type};
use super::vertex::{Bound, IndexBuffer, split_table, vertex_table};
use super::view::ImageView;
use super::vk_defs::{
    VK_ATTACHMENT_LOAD_OP_CLEAR, VK_ATTACHMENT_LOAD_OP_DONT_CARE, VK_ATTACHMENT_LOAD_OP_LOAD,
    VK_ATTACHMENT_LOAD_OP_NONE, VK_ERROR_UNKNOWN, VK_IMAGE_ASPECT_COLOR_BIT,
    VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT,
    VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL,
    VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_OPTIMAL,
    VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL,
    VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL, VK_IMAGE_LAYOUT_STENCIL_READ_ONLY_OPTIMAL,
    VK_RENDERING_RESUMING_BIT, VK_RENDERING_SUSPENDING_BIT, VK_RESOLVE_MODE_AVERAGE_BIT,
    VK_RESOLVE_MODE_NONE, VK_RESOLVE_MODE_SAMPLE_ZERO_BIT, VK_WHOLE_SIZE, VkBuffer, VkClearValue,
    VkCommandBuffer, VkDeviceSize, VkImageAspectFlags, VkImageLayout, VkImageView, VkIndexType,
    VkRenderingAttachmentInfo, VkRenderingInfo, VkResolveModeFlagBits,
};
use super::xfb;

fn draw_resources(c: &mut CommandBuffer) -> Result<DrawResources, Refusal> {
    let invalid = |why| (VK_ERROR_UNKNOWN, why);
    let pipe = c.state.graphics;
    let mut pipe = pipe.ok_or(invalid("draw without a graphics pipeline"))?;
    let rendering = c.state.rendering.as_ref();
    let rendering = rendering.ok_or(invalid("draw outside rendering"))?;
    let d = &c.state.draw;
    let export = build_pixel_export_state(rendering, &d.blend, &d.multisample, &pipe.ps);
    let mut vertex_table_va = 0;
    if pipe.vs.user_data.vertex_table.is_some() {
        let t = vertex_table(&d.vertex_input, &c.state.vertex_buffers)
            .ok_or(invalid("a vertex format with no buffer form"))?;
        let mut words = t.entries.as_flattened();
        let split = pipe.split(t.hangs, c.device());
        let split_entries;
        if let Some((inputs, split)) = split.map_err(|r| (r, "building a vertex shader again"))? {
            split_entries = split_table(&t.entries, &d.vertex_input, inputs);
            words = split_entries.as_flattened();
            pipe = split;
        }
        if !words.is_empty() {
            let uploaded = c.upload_words(words);
            vertex_table_va = uploaded.map_err(|r| (r, "no memory for a vertex table"))?;
        }
    }
    let (vs, ps) = (&pipe.vs, &pipe.ps);
    let mut xfb_table_va = 0;
    if vs.user_data.xfb.is_some() {
        let t = xfb::table(
            &c.state.xfb,
            rasterized_prim(vs.gives, c.state.draw.raster.topology),
        );
        let uploaded = c.upload_words(&t);
        xfb_table_va = uploaded.map_err(|r| (r, "no memory for a transform feedback table"))?;
    }
    let vs_push_va = c.upload_push(vs.user_data.push)?;
    let ps_push_va = c.upload_push(ps.user_data.push)?;
    let tail = match c.tail {
        Some(tail) if tail.key == export.tail_key => tail,
        _ => c.device().pixel_tail(export.tail_key).map_err(|e| {
            super::report("compiling pixel export tail", &e);
            invalid("pixel export tail failed")
        })?,
    };
    c.tail = Some(tail);
    let (rings_va, rings_bytes) = c.device().rings.get().map_or((0, 0), |(r, n)| (r.va, *n));
    let scratch_bytes = vs.scratch_bytes_per_wave.max(ps.scratch_bytes_per_wave);
    let scratch = c
        .scratch(false, scratch_bytes)
        .map_err(|r| (r, "no memory for graphics scratch ring"))?;
    Ok(DrawResources {
        pipe,
        rings_va,
        rings_bytes,
        scratch,
        vertex_table_va,
        xfb_table_va,
        vs_push_va,
        ps_push_va,
        tail,
        export,
        view: 0,
    })
}

pub(crate) fn record_draw_on(c: &mut CommandBuffer, draw: Draw) {
    let mut res = match draw_resources(c) {
        Ok(res) => res,
        Err((r, why)) => return c.fail(r, why),
    };
    let mask = c.state.rendering.map_or(0, |r| r.view_mask);
    let gb_addr_config = c.device().shared.props.gc.gb_addr_config;
    if mask == 0 {
        return c.emit_from_state(|w, made, st| {
            let r = st.rendering.as_ref();
            r.map_or(Ok(()), |r| {
                emit_draw(w, made, gb_addr_config, st, r, &res, draw)
            })
        });
    }
    // Under multiview the draw is replayed once a view, each into its own
    // layer of the targets and told its view.
    for view in (0..32).filter(|v| mask & 1 << v != 0) {
        res.view = view;
        c.emit_from_state(|w, made, st| {
            let r = st.rendering.map(|r| r.view(view));
            r.map_or(Ok(()), |r| {
                emit_draw(w, made, gb_addr_config, st, &r, &res, draw)
            })
        });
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
        // SAFETY: as above.
        c.state.vertex_buffers[slot] = unsafe { bound(buffers, offsets, sizes, i) };
        if !strides.is_null() {
            // SAFETY: as above. A stride is at most `maxVertexInputBindingStride`.
            c.state.draw.vertex_input.strides[slot] = unsafe { *strides.add(i) } as u32;
        }
    }
}

/// The `i`th buffer of a command that binds several, no further than it
/// goes: all it holds where no size is given (`VK_WHOLE_SIZE` is the most
/// there is). A null one (robustness2) binds no bytes, which vertex fetch
/// reads as zeros.
///
/// # Safety
/// The arrays hold more than `i`, but `sizes` may be null; the buffer is
/// null or this driver's.
unsafe fn bound(
    buffers: *const VkBuffer,
    offsets: *const VkDeviceSize,
    sizes: *const VkDeviceSize,
    i: usize,
) -> Bound {
    // SAFETY: per the contract above.
    unsafe {
        let size = sizes.as_ref().map_or(VK_WHOLE_SIZE, |_| *sizes.add(i));
        reach(*buffers.add(i), *offsets.add(i), size)
    }
}

/// # Safety
/// `b` is null or this driver's buffer.
unsafe fn reach(b: VkBuffer, offset: VkDeviceSize, size: VkDeviceSize) -> Bound {
    if b == 0 {
        return Bound { va: 0, bytes: 0 };
    }
    // SAFETY: per the contract above.
    let b = unsafe { handle::<Buffer>(b) };
    Bound {
        va: b.va + offset,
        bytes: size.min(b.size.saturating_sub(offset)),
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
    // SAFETY: as above.
    let Bound { va, bytes } = unsafe { reach(b, offset, size) };
    c.state.index = Some(IndexBuffer { va, bytes, ty });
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
        VK_ATTACHMENT_LOAD_OP_LOAD
        | VK_ATTACHMENT_LOAD_OP_DONT_CARE
        | VK_ATTACHMENT_LOAD_OP_NONE => false,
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
    // `n` each, `sizes` is null or holds `n`; the buffers are this driver's.
    unsafe {
        let bound: Vec<Bound> = (0..n as usize)
            .map(|i| bound(buffers, offsets, sizes, i))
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
    use super::super::handle::{create, destroy};
    use super::super::physical::color_encoding;
    use super::super::vk_defs::{
        VK_FORMAT_R8G8B8A8_SRGB, VK_FORMAT_R8G8B8A8_UNORM, VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT,
        VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_2D, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
        VK_IMAGE_VIEW_TYPE_2D, VK_SAMPLE_COUNT_1_BIT, VK_SUCCESS, VkExtent3D, VkImageCreateInfo,
        VkImageViewCreateInfo,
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
            assert_eq!(
                create::<_, Image>(0 as _, &ici, null(), &mut image),
                VK_SUCCESS
            );
            vci.image = image;
            vci.viewType = VK_IMAGE_VIEW_TYPE_2D;
            vci.format = VK_FORMAT_R8G8B8A8_UNORM;
            vci.subresourceRange.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT;
            vci.subresourceRange.levelCount = 1;
            vci.subresourceRange.layerCount = 1;
            assert_eq!(
                create::<_, ImageView>(0 as _, &vci, null(), &mut view),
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
            destroy::<ImageView>(0 as _, view, null());
            destroy::<Image>(0 as _, image, null());
        }
    }
}
