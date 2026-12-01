use stel_compiler::{
    BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc, Spec, compile_compute,
    compile_pixel, compile_vertex,
};
use stel_core::gc::v12_0_cb::TARGETS;
use stel_core::gc::v12_0_rsrc::{self as rsrc, raw_buffer};
use stel_core::gc::v12_0_surface::Dim;

use super::blend::{Attachment, Blend};
use super::cmd::{CommandBuffer, State, cb};
use super::depth::DepthStencil;
use super::device::Device;
use super::draw::{Draw, DrawState, Rendering};
use super::handle::{handle, slice};
use super::render::record_draw_on;
use super::resource::{Buffer, Image};
use super::shader::{ComputePipeline, GraphicsPipeline, emit_dispatch, upload_code};
use super::texel::texel;
use super::view::{ImageView, image_view, sampler};
use super::vk_defs::{
    VK_COMPARE_OP_ALWAYS, VK_ERROR_FEATURE_NOT_PRESENT, VK_ERROR_FORMAT_NOT_SUPPORTED,
    VK_ERROR_UNKNOWN, VK_FILTER_LINEAR, VK_FILTER_NEAREST, VK_FORMAT_R8_UINT, VK_FORMAT_R16_UINT,
    VK_FORMAT_R32_UINT, VK_FORMAT_R32G32_UINT, VK_FORMAT_R32G32B32A32_UINT,
    VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT,
    VK_IMAGE_VIEW_TYPE_2D_ARRAY, VK_REMAINING_ARRAY_LAYERS, VK_REMAINING_MIP_LEVELS,
    VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE, VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE,
    VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, VkBuffer,
    VkBufferImageCopy, VkClearAttachment, VkClearColorValue, VkClearDepthStencilValue, VkClearRect,
    VkCommandBuffer, VkFilter, VkFormat, VkImage, VkImageAspectFlags, VkImageBlit, VkImageCopy,
    VkImageLayout, VkImageResolve, VkImageSubresourceLayers, VkImageSubresourceRange,
    VkImageViewCreateInfo, VkRect2D, VkResult, VkSamplerCreateInfo, VkViewport,
};

#[derive(Clone, Copy, Default)]
pub(crate) struct ClearSpec {
    pub colors: [Option<[f32; 4]>; TARGETS],
    pub depth: Option<f32>,
}

impl ClearSpec {
    pub(crate) fn any(&self) -> bool {
        self.depth.is_some() || self.colors.iter().any(Option::is_some)
    }
}

/// The clear draw's stages, as glslang compiled them: a fullscreen triangle
/// at the push constants' depth (`layout(push_constant) uniform PC { vec4
/// color; float depth; } pc; gl_Position = vec4(x, y, pc.depth, 1.0);`), and
/// `out_color = pc.color`.
const CLEAR_VS: &[u8] = include_bytes!("../shaders/clear.vert.spv");
const CLEAR_PS: &[u8] = include_bytes!("../shaders/clear.frag.spv");
/// The copy family's shaders (`vk/shaders/*.comp`, compiled by
/// `glslangValidator -V --target-env vulkan1.0`), in `Copy` order.
const COPY_SHADERS: [&[u8]; COPIES] = [
    include_bytes!("../shaders/copy_btoi.spv"),
    include_bytes!("../shaders/copy_itob.spv"),
    include_bytes!("../shaders/copy_itoi.spv"),
    include_bytes!("../shaders/blit.spv"),
    include_bytes!("../shaders/fill.spv"),
    include_bytes!("../shaders/copy_itob_words.spv"),
    include_bytes!("../shaders/query_copy.spv"),
];

fn clear_pipeline(dev: &Device) -> Result<*const GraphicsPipeline, VkResult> {
    let mut cache = dev.internal.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = cache.clear_gfx.as_deref() {
        return Ok(p as *const GraphicsPipeline);
    }
    let layout = PipelineLayoutDesc {
        sets: Vec::new(),
        push_bytes: 20,
    };
    let vs = compile_vertex(&words(CLEAR_VS), "main", &Spec::default(), &layout).map_err(|e| {
        eprintln!("[stel-vk] internal clear VS compile: {e}");
        VK_ERROR_UNKNOWN
    })?;
    let ps = compile_pixel(&words(CLEAR_PS), "main", &Spec::default(), &layout).map_err(|e| {
        eprintln!("[stel-vk] internal clear PS compile: {e}");
        VK_ERROR_UNKNOWN
    })?;
    let vs_code = upload_code(dev, &vs.code)?;
    let ps_code = match upload_code(dev, &ps.code) {
        Ok(c) => c,
        Err(r) => {
            dev.free(vs_code);
            return Err(r);
        }
    };
    let pipe = Box::new(GraphicsPipeline {
        vs,
        vs_code,
        ps,
        ps_code,
        draw: DrawState::default(),
        dynamic: 0,
    });
    let ptr = &*pipe as *const GraphicsPipeline;
    cache.clear_gfx = Some(pipe);
    Ok(ptr)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Copy {
    BufferToImage,
    ImageToBuffer,
    ImageToImage,
    Blit,
    Fill,
    ImageToBufferWords,
    Query,
}

pub(crate) const COPIES: usize = 7;

const WORDS_A_ROW: u32 = 512;

impl Copy {
    /// The set: the source then the destination, a blit's source a
    /// combined image and sampler, a fill's only the destination.
    fn layout(self) -> PipelineLayoutDesc {
        let binding = |binding, kind| BindingDesc {
            binding,
            kind,
            count: 1,
        };
        let src = match self {
            Copy::Blit => BindingKind::CombinedImageSampler,
            _ => BindingKind::SingleSlot,
        };
        let bindings = match self {
            Copy::Fill => vec![binding(0, BindingKind::SingleSlot)],
            _ => vec![binding(0, src), binding(1, BindingKind::SingleSlot)],
        };
        PipelineLayoutDesc {
            sets: vec![SetLayoutDesc { bindings }],
            push_bytes: match self {
                Copy::Blit => 48,
                Copy::BufferToImage | Copy::ImageToBuffer => 36,
                Copy::ImageToImage => 32,
                Copy::Fill => 28,
                Copy::ImageToBufferWords => 44,
                Copy::Query => 24,
            },
        }
    }
}

fn copy_pipeline(dev: &Device, k: Copy) -> Result<*const ComputePipeline, VkResult> {
    let mut cache = dev.internal.lock().unwrap_or_else(|e| e.into_inner());
    let slot = &mut cache.copies[k as usize];
    if let Some(p) = slot.as_deref() {
        return Ok(p as *const ComputePipeline);
    }
    let shader = compile_compute(
        &words(COPY_SHADERS[k as usize]),
        "main",
        &Spec::default(),
        &k.layout(),
    )
    .map_err(|e| {
        eprintln!("[stel-vk] internal copy shader compile: {e}");
        VK_ERROR_UNKNOWN
    })?;
    let code = upload_code(dev, &shader.code)?;
    let pipe = Box::new(ComputePipeline { shader, code });
    let ptr = &*pipe as *const ComputePipeline;
    *slot = Some(pipe);
    Ok(ptr)
}

fn words(spv: &[u8]) -> Vec<u32> {
    spv.as_chunks::<4>()
        .0
        .iter()
        .map(|w| u32::from_le_bytes(*w))
        .collect()
}

pub(crate) fn record_clear_on_load(c: &mut CommandBuffer, r: &Rendering, clear: &ClearSpec) {
    if !clear.any() {
        return;
    }
    let pipe = match clear_pipeline(c.device()) {
        Ok(p) => p,
        Err(err) => return c.fail(err, "building internal clear pipeline"),
    };
    let vp = VkViewport {
        x: r.area.offset.x as f32,
        y: r.area.offset.y as f32,
        width: r.area.extent.width as f32,
        height: r.area.extent.height as f32,
        minDepth: 0.0,
        maxDepth: 1.0,
    };

    let mut depth_left = clear.depth;
    for (i, col_clear) in clear.colors.iter().enumerate() {
        let Some(rgba) = *col_clear else {
            continue;
        };
        let Some(target) = r.colors[i] else {
            continue;
        };
        let do_depth = depth_left.take();
        emit_one_clear(
            c,
            pipe,
            r.area,
            vp,
            Some((target, rgba)),
            r.depth.zip(do_depth),
        );
    }
    if let Some(d) = depth_left
        && let Some(dt) = r.depth
    {
        emit_one_clear(c, pipe, r.area, vp, None, Some((dt, d)));
    }
}

/// `vkCmdClearAttachments`: the clear-on-load draw, cut to each rectangle.
/// A rectangle's layers past the first, and stencil, are not built.
pub(crate) unsafe extern "system" fn cmd_clear_attachments(
    h: VkCommandBuffer,
    na: u32,
    attachments: *const VkClearAttachment,
    nr: u32,
    rects: *const VkClearRect,
) {
    // SAFETY: this driver's command buffer; the arrays hold their counts.
    let (c, attachments, rects) = unsafe {
        (
            cb(h),
            core::slice::from_raw_parts(attachments, na as usize),
            core::slice::from_raw_parts(rects, nr as usize),
        )
    };
    let Some(r) = c.state.rendering else {
        return c.fail(VK_ERROR_UNKNOWN, "clearing attachments outside rendering");
    };
    let pipe = match clear_pipeline(c.device()) {
        Ok(p) => p,
        Err(err) => return c.fail(err, "building internal clear pipeline"),
    };
    for rect in rects {
        if rect.baseArrayLayer != 0 || rect.layerCount != 1 {
            return c.fail(
                VK_ERROR_FEATURE_NOT_PRESENT,
                "clearing layers past the first",
            );
        }
        let vp = VkViewport {
            x: rect.rect.offset.x as f32,
            y: rect.rect.offset.y as f32,
            width: rect.rect.extent.width as f32,
            height: rect.rect.extent.height as f32,
            minDepth: 0.0,
            maxDepth: 1.0,
        };
        for a in attachments {
            if a.aspectMask & VK_IMAGE_ASPECT_STENCIL_BIT != 0 {
                return c.fail(VK_ERROR_FEATURE_NOT_PRESENT, "clearing stencil");
            }
            // SAFETY: the union's member is the one the aspect names.
            let (color, depth) = unsafe {
                if a.aspectMask & VK_IMAGE_ASPECT_COLOR_BIT != 0 {
                    let target = r.colors.get(a.colorAttachment as usize).copied().flatten();
                    (target.map(|t| (t, a.clearValue.color.float32)), None)
                } else {
                    (None, r.depth.map(|t| (t, a.clearValue.depthStencil.depth)))
                }
            };
            if color.is_some() || depth.is_some() {
                emit_one_clear(c, pipe, rect.rect, vp, color, depth);
            }
        }
    }
}

/// One clear draw, on a copy of the bound state so the application's stays
/// as it bound it.
fn emit_one_clear(
    c: &mut CommandBuffer,
    pipe: *const GraphicsPipeline,
    area: VkRect2D,
    vp: VkViewport,
    color: Option<(stel_core::gc::v12_0_cb::ColorTarget, [f32; 4])>,
    depth: Option<(stel_core::gc::v12_0_db::DepthTarget, f32)>,
) {
    let mut colors = [None; TARGETS];
    let mut blend = Blend::default();
    let rgba = match color {
        Some((t, rgba)) => {
            colors[0] = Some(t);
            blend.attachments[0] = Attachment {
                write_mask: 0xf,
                ..Attachment::default()
            };
            rgba
        }
        None => {
            blend.attachments[0] = Attachment {
                write_mask: 0,
                ..Attachment::default()
            };
            [0.0; 4]
        }
    };
    let (depth_target, depth_val, depth_state) = match depth {
        Some((dt, z)) => (
            Some(dt),
            z,
            DepthStencil {
                depth_test: true,
                depth_write: true,
                compare: VK_COMPARE_OP_ALWAYS,
                ..DepthStencil::default()
            },
        ),
        None => (None, 0.0, DepthStencil::default()),
    };

    let mut st = State {
        graphics: Some(pipe),
        rendering: Some(Rendering {
            colors,
            depth: depth_target,
            area,
            view_mask: c.state.rendering.map_or(0, |r| r.view_mask),
        }),
        draw: DrawState {
            viewport: Some(vp),
            scissor: Some(area),
            blend,
            depth: depth_state,
            ..DrawState::default()
        },
        ..c.state
    };
    let push_vals = [rgba[0], rgba[1], rgba[2], rgba[3], depth_val];
    for (k, v) in push_vals.iter().enumerate() {
        st.push[k * 4..(k + 1) * 4].copy_from_slice(&v.to_bits().to_le_bytes());
    }
    let draw = Draw::Direct {
        vertices: 3,
        instances: 1,
        first_vertex: 0,
        first_instance: 0,
    };
    let pause_occlusion = c.state.active_occlusion_queries > 0;
    if pause_occlusion {
        super::query::set_occlusion_counting(c, false);
    }
    c.with_state(st, |c| record_draw_on(c, draw));
    if pause_occlusion {
        super::query::set_occlusion_counting(c, true);
    }
}

fn raw(bpe: u32) -> Option<VkFormat> {
    Some(match bpe {
        1 => VK_FORMAT_R8_UINT,
        2 => VK_FORMAT_R16_UINT,
        4 => VK_FORMAT_R32_UINT,
        8 => VK_FORMAT_R32G32_UINT,
        16 => VK_FORMAT_R32G32B32A32_UINT,
        _ => return None,
    })
}

type Refusal = (VkResult, &'static str);

/// A view of the level `sub` names in `format`, of every layer (a 3d
/// image's every slice): a 2d array, as an application's would be built,
/// which a region reaches from its first layer or slice. With it, where
/// the region begins along z and how far it goes: from `sub`'s layers, or
/// a 3d image's slices from `z`, `depth` of them. A 1d image is viewed so
/// too, being laid out as a 2d one a row high. Only single-sample
/// uncompressed planes are built.
fn region_view(
    img: &Image,
    image: VkImage,
    sub: &VkImageSubresourceLayers,
    (z, depth): (i32, u32),
    format: VkFormat,
) -> Result<(ImageView, u32, u32), Refusal> {
    let s = img.layout.surface;
    if s.samples != 1 || img.format.block != (1, 1) {
        return Err((
            VK_ERROR_FORMAT_NOT_SUPPORTED,
            "copies and clears take single-sample uncompressed images",
        ));
    }
    let (first, count) = match (s.dim, sub.layerCount) {
        (Dim::D3, _) => (z as u32, depth),
        (_, VK_REMAINING_ARRAY_LAYERS) => (sub.baseArrayLayer, s.layers - sub.baseArrayLayer),
        (_, l) => (sub.baseArrayLayer, l),
    };
    // SAFETY: plain data; zero components are the identity mapping.
    let mut info: VkImageViewCreateInfo = unsafe { core::mem::zeroed() };
    info.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO;
    info.image = image;
    info.viewType = VK_IMAGE_VIEW_TYPE_2D_ARRAY;
    info.format = format;
    info.subresourceRange = VkImageSubresourceRange {
        aspectMask: sub.aspectMask,
        baseMipLevel: sub.mipLevel,
        levelCount: 1,
        baseArrayLayer: 0,
        layerCount: VK_REMAINING_ARRAY_LAYERS,
    };
    let view = image_view(img, &info).map_err(|why| (VK_ERROR_FORMAT_NOT_SUPPORTED, why))?;
    Ok((view, first, count))
}

pub(crate) fn dispatch_query_copy(
    c: &mut CommandBuffer,
    src_va: u64,
    src_bytes: u32,
    dst_va: u64,
    dst_bytes: u32,
    push: [u32; 6],
) {
    let mut set = [0u32; 16];
    set[..4].copy_from_slice(&raw_buffer(src_va, src_bytes));
    set[8..12].copy_from_slice(&raw_buffer(dst_va, dst_bytes));
    c.emit(|p| p.graphics_barrier());
    if let Err((r, why)) = dispatch_copy(c, Copy::Query, &set, &push, [push[0], 1, 1]) {
        return c.fail(r, why);
    }
    c.emit(|p| p.compute_barrier());
}

fn dispatch_copy(
    c: &mut CommandBuffer,
    k: Copy,
    set: &[u32],
    push: &[u32],
    extent: [u32; 3],
) -> Result<(), Refusal> {
    let pipe = copy_pipeline(c.device(), k).map_err(|r| (r, "building a copy shader"))?;
    // SAFETY: cached on the device for its life.
    let pipe = unsafe { &*pipe };
    let set_va = c
        .upload_words(set)
        .map_err(|r| (r, "no memory for copy descriptors"))?;
    let mut st = c.state;
    st.sets[0] = set_va;
    for (k, &v) in push.iter().enumerate() {
        st.push[k * 4..(k + 1) * 4].copy_from_slice(&v.to_le_bytes());
    }
    let groups = [extent[0].div_ceil(8), extent[1].div_ceil(8), extent[2]];
    let ips = c.device().shared.props.ips;
    c.emit(|p| {
        emit_dispatch(
            p,
            &ips,
            pipe.code.va,
            &pipe.shader,
            &st,
            None,
            groups.into(),
        )
    });
    Ok(())
}

/// Record a copy-family command's regions between the barriers every one
/// needs: earlier colour and depth writes reach memory before the shader
/// reads, and its writes before what follows.
fn record_regions<R>(
    c: &mut CommandBuffer,
    regions: &[R],
    mut each: impl FnMut(&mut CommandBuffer, &R) -> Result<(), Refusal>,
) {
    if regions.is_empty() {
        return;
    }
    c.emit(|p| p.graphics_barrier());
    for reg in regions {
        if let Err((r, why)) = each(c, reg) {
            return c.fail(r, why);
        }
    }
    c.emit(|p| p.compute_barrier());
}

pub(crate) unsafe extern "system" fn cmd_copy_image_to_buffer(
    h: VkCommandBuffer,
    src_image: VkImage,
    _src_layout: VkImageLayout,
    dst_buffer: VkBuffer,
    n: u32,
    regions: *const VkBufferImageCopy,
) {
    // SAFETY: this driver's objects; `regions` holds `n`.
    unsafe {
        buffer_image(
            h,
            src_image,
            dst_buffer,
            slice(regions, n),
            Copy::ImageToBuffer,
        )
    }
}

/// `vkCmdCopyBufferToImage`: uploads, for texels of 1 to 16 bytes.
///
/// A copy is a command in queue order, so it is gpu work: a cpu copy
/// through addrlib's equations would have to wait for the queue to idle at
/// submit to see the buffer and image as the commands before it left them.
pub(crate) unsafe extern "system" fn cmd_copy_buffer_to_image(
    h: VkCommandBuffer,
    src_buffer: VkBuffer,
    dst_image: VkImage,
    _dst_layout: VkImageLayout,
    n: u32,
    regions: *const VkBufferImageCopy,
) {
    // SAFETY: this driver's objects; `regions` holds `n`.
    unsafe {
        buffer_image(
            h,
            dst_image,
            src_buffer,
            slice(regions, n),
            Copy::BufferToImage,
        )
    }
}

pub(crate) fn buffer_copies(bpe: u32) -> bool {
    raw(bpe).is_some()
}

/// # Safety
/// This driver's command buffer, image and buffer.
unsafe fn buffer_image(
    h: VkCommandBuffer,
    image: VkImage,
    buffer: VkBuffer,
    regions: &[VkBufferImageCopy],
    k: Copy,
) {
    // SAFETY: per the contract above.
    let (c, img, buf) = unsafe { (cb(h), handle::<Image>(image), handle::<Buffer>(buffer)) };
    record_regions(c, regions, |c, reg| {
        let sub = &reg.imageSubresource;
        let bpe = img.plane(sub.aspectMask).1.surface.bpe;
        let format =
            raw(bpe).ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "no copy for the texel size"))?;
        let along = (reg.imageOffset.z, reg.imageExtent.depth);
        let (view, first, layers) = region_view(img, image, sub, along, format)?;
        let row = match reg.bufferRowLength {
            0 => reg.imageExtent.width,
            r => r,
        };
        let rows = match reg.bufferImageHeight {
            0 => reg.imageExtent.height,
            r => r,
        };
        // A buffer descriptor starts on a word; the shader takes the rest
        // of the offset. It ends on one too: a buffer's memory is a whole
        // number of words (`buffer_requirements`), so its last word, which
        // the shaders read whole, is the buffer's.
        let at = buf.va + reg.bufferOffset;
        let base = at & !3;
        let len = (buf.va + buf.size)
            .next_multiple_of(4)
            .saturating_sub(base)
            .min(u32::MAX as u64) as u32;
        let mut set = [0u32; 16];
        set[..8].copy_from_slice(&view.storage);
        set[8..12].copy_from_slice(&raw_buffer(base, len));
        let off = reg.imageOffset;
        let push = [
            off.x as u32,
            off.y as u32,
            reg.imageExtent.width,
            reg.imageExtent.height,
            row,
            rows,
            (at & 3) as u32,
            bpe,
            first,
        ];
        let (w, h) = (reg.imageExtent.width, reg.imageExtent.height);
        if k == Copy::BufferToImage || bpe >= 4 {
            return dispatch_copy(c, k, &set, &push, [w, h, layers]);
        }
        // A texel under 4 bytes shares its word with others, so a lane
        // takes each word the region touches, to its last texel's end.
        let last = (u64::from(layers - 1) * u64::from(rows) + u64::from(h - 1)) * u64::from(row);
        let end = (at & 3) + (last + u64::from(w)) * u64::from(bpe);
        let words = u32::try_from(end.div_ceil(4))
            .map_err(|_| (VK_ERROR_FORMAT_NOT_SUPPORTED, "a readback past 16 GiB"))?;
        let mut push = push.to_vec();
        push.extend([layers, words]);
        let extent = [words.min(WORDS_A_ROW), words.div_ceil(WORDS_A_ROW), 1];
        dispatch_copy(c, Copy::ImageToBufferWords, &set, &push, extent)
    });
}

/// `vkCmdCopyImage`: texels move as raw bits between views of their size,
/// so any two formats of one texel size copy.
pub(crate) unsafe extern "system" fn cmd_copy_image(
    h: VkCommandBuffer,
    src: VkImage,
    _src_layout: VkImageLayout,
    dst: VkImage,
    _dst_layout: VkImageLayout,
    n: u32,
    regions: *const VkImageCopy,
) {
    // SAFETY: this driver's objects; `regions` holds `n`.
    let (c, s, d, regions) = unsafe {
        (
            cb(h),
            handle::<Image>(src),
            handle::<Image>(dst),
            slice(regions, n),
        )
    };
    record_regions(c, regions, |c, reg| {
        let bpe = s.plane(reg.srcSubresource.aspectMask).1.surface.bpe;
        let format = raw(bpe)
            .filter(|_| d.plane(reg.dstSubresource.aspectMask).1.surface.bpe == bpe)
            .ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "copy between texel sizes"))?;
        let depth = reg.extent.depth;
        let (sz, dz) = ((reg.srcOffset.z, depth), (reg.dstOffset.z, depth));
        let (from, src_first, layers) = region_view(s, src, &reg.srcSubresource, sz, format)?;
        let (to, dst_first, _) = region_view(d, dst, &reg.dstSubresource, dz, format)?;
        let mut set = [0u32; 16];
        set[..8].copy_from_slice(&from.storage);
        set[8..].copy_from_slice(&to.storage);
        let push = [
            reg.srcOffset.x as u32,
            reg.srcOffset.y as u32,
            reg.dstOffset.x as u32,
            reg.dstOffset.y as u32,
            reg.extent.width,
            reg.extent.height,
            src_first,
            dst_first,
        ];
        dispatch_copy(
            c,
            Copy::ImageToImage,
            &set,
            &push,
            [reg.extent.width, reg.extent.height, layers],
        )
    });
}

/// One axis of a blit: the destination's first texel and count, and the
/// source point of that first texel's corner with the source texels one
/// destination texel spans. A destination given backwards is turned
/// forwards, and the source with it, so the span carries any mirroring.
fn blit_axis(dst: (i32, i32), src: (i32, i32)) -> (i32, u32, f32, f32) {
    let (dst, src) = if dst.1 < dst.0 {
        ((dst.1, dst.0), (src.1, src.0))
    } else {
        (dst, src)
    };
    let count = dst.1.abs_diff(dst.0);
    let scale = (src.1 - src.0) as f32 / count.max(1) as f32;
    (dst.0, count, src.0 as f32, scale)
}

/// `vkCmdBlitImage`: sampled through the filter and stored through the
/// destination's format, which converts. Formats the store cannot write
/// (srgb) do not offer blits to them.
pub(crate) unsafe extern "system" fn cmd_blit_image(
    h: VkCommandBuffer,
    src: VkImage,
    _src_layout: VkImageLayout,
    dst: VkImage,
    _dst_layout: VkImageLayout,
    n: u32,
    regions: *const VkImageBlit,
    filter: VkFilter,
) {
    // SAFETY: this driver's objects; `regions` holds `n`.
    let (c, s, d, regions) = unsafe {
        (
            cb(h),
            handle::<Image>(src),
            handle::<Image>(dst),
            slice(regions, n),
        )
    };
    // SAFETY: plain data; zero is nearest mip selection and no compare.
    let mut info: VkSamplerCreateInfo = unsafe { core::mem::zeroed() };
    info.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO;
    info.magFilter = filter;
    info.minFilter = filter;
    info.addressModeU = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
    info.addressModeV = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
    info.addressModeW = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
    let conformant = c.device().shared.props.gc.conformant_trunc_coord;
    let samp = rsrc::sampler(&sampler(
        &info,
        VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE,
        conformant,
        None,
    ));
    record_regions(c, regions, |c, reg| {
        if filter != VK_FILTER_NEAREST && filter != VK_FILTER_LINEAR {
            return Err((VK_ERROR_FEATURE_NOT_PRESENT, "cubic blits"));
        }
        let [s0, s1] = reg.srcOffsets;
        let [d0, d1] = reg.dstOffsets;
        if s.layout.surface.dim == Dim::D3 || d.layout.surface.dim == Dim::D3 {
            return Err((VK_ERROR_FORMAT_NOT_SUPPORTED, "3d blits"));
        }
        let (from, src_first, layers) =
            region_view(s, src, &reg.srcSubresource, (0, 1), s.vk_format)?;
        let (to, dst_first, _) = region_view(d, dst, &reg.dstSubresource, (0, 1), d.vk_format)?;
        let (x, width, ox, sx) = blit_axis((d0.x, d1.x), (s0.x, s1.x));
        let (y, height, oy, sy) = blit_axis((d0.y, d1.y), (s0.y, s1.y));
        let level = reg.srcSubresource.mipLevel;
        let side = |n: u32| 1.0 / (n >> level).max(1) as f32;
        let mut set = [0u32; 24];
        set[..8].copy_from_slice(&from.sampled);
        set[8..12].copy_from_slice(&samp);
        set[16..].copy_from_slice(&to.storage);
        if width == 0 || height == 0 {
            return Ok(());
        }
        let push = [
            ox.to_bits(),
            oy.to_bits(),
            sx.to_bits(),
            sy.to_bits(),
            side(s.width).to_bits(),
            side(s.height).to_bits(),
            x as u32,
            y as u32,
            width,
            height,
            src_first,
            dst_first,
        ];
        dispatch_copy(c, Copy::Blit, &set, &push, [width, height, layers])
    });
}

pub(crate) unsafe extern "system" fn cmd_resolve_image(
    h: VkCommandBuffer,
    _src: VkImage,
    _src_layout: VkImageLayout,
    _dst: VkImage,
    _dst_layout: VkImageLayout,
    _n: u32,
    _regions: *const VkImageResolve,
) {
    // SAFETY: this driver's command buffer.
    unsafe { cb(h) }.fail(VK_ERROR_FEATURE_NOT_PRESENT, "resolves");
}

fn clear_plane(
    c: &mut CommandBuffer,
    img: &Image,
    image: VkImage,
    aspect: VkImageAspectFlags,
    range: &VkImageSubresourceRange,
    words: [u32; 4],
) -> Result<(), Refusal> {
    let s = img.plane(aspect).1.surface;
    let format =
        raw(s.bpe).ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "no clear for the texel size"))?;
    let texel = texel(img.aspect_format(aspect), words)
        .ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "clearing an unknown format"))?;
    let levels = match range.levelCount {
        VK_REMAINING_MIP_LEVELS => s.levels - range.baseMipLevel,
        l => l,
    };
    for level in range.baseMipLevel..range.baseMipLevel + levels {
        let sub = VkImageSubresourceLayers {
            aspectMask: aspect,
            mipLevel: level,
            baseArrayLayer: range.baseArrayLayer,
            layerCount: range.layerCount,
        };
        let slices = (s.layers >> level).max(1);
        let (view, first, layers) = region_view(img, image, &sub, (0, slices), format)?;
        let (w, h) = ((img.width >> level).max(1), (img.height >> level).max(1));
        let push = [texel[0], texel[1], texel[2], texel[3], w, h, first];
        dispatch_copy(c, Copy::Fill, &view.storage, &push, [w, h, layers])?;
    }
    Ok(())
}

pub(crate) unsafe extern "system" fn cmd_clear_color_image(
    h: VkCommandBuffer,
    image: VkImage,
    _layout: VkImageLayout,
    color: *const VkClearColorValue,
    n: u32,
    ranges: *const VkImageSubresourceRange,
) {
    // SAFETY: this driver's objects; `ranges` holds `n`; each member of the
    // value is its four words.
    let (c, img, words, ranges) = unsafe {
        (
            cb(h),
            handle::<Image>(image),
            (*color).uint32,
            slice(ranges, n),
        )
    };
    record_regions(c, ranges, |c, range| {
        clear_plane(c, img, image, range.aspectMask, range, words)
    });
}

pub(crate) unsafe extern "system" fn cmd_clear_depth_stencil_image(
    h: VkCommandBuffer,
    image: VkImage,
    _layout: VkImageLayout,
    value: *const VkClearDepthStencilValue,
    n: u32,
    ranges: *const VkImageSubresourceRange,
) {
    // SAFETY: this driver's objects; `ranges` holds `n`; valid depth/stencil value.
    let (c, img, v, ranges) = unsafe { (cb(h), handle::<Image>(image), *value, slice(ranges, n)) };
    let words = [v.depth.to_bits(), v.stencil, 0, 0];
    record_regions(c, ranges, |c, range| {
        for aspect in [VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT] {
            if range.aspectMask & aspect != 0 {
                clear_plane(c, img, image, aspect, range, words)?;
            }
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_shaders_compile() {
        let clear_layout = PipelineLayoutDesc {
            sets: Vec::new(),
            push_bytes: 20,
        };
        let vs = compile_vertex(&words(CLEAR_VS), "main", &Spec::default(), &clear_layout).unwrap();
        assert!(vs.outputs.is_empty());
        let ps = compile_pixel(&words(CLEAR_PS), "main", &Spec::default(), &clear_layout).unwrap();
        assert_eq!(ps.outputs_written, 1);
        for (k, wg) in [
            (Copy::BufferToImage, [8, 8, 1]),
            (Copy::ImageToBuffer, [8, 8, 1]),
            (Copy::ImageToImage, [8, 8, 1]),
            (Copy::Blit, [8, 8, 1]),
            (Copy::Fill, [8, 8, 1]),
            (Copy::ImageToBufferWords, [8, 8, 1]),
            (Copy::Query, [8, 1, 1]),
        ] {
            let cs = compile_compute(
                &words(COPY_SHADERS[k as usize]),
                "main",
                &Spec::default(),
                &k.layout(),
            )
            .unwrap();
            assert_eq!(cs.workgroup, wg);
        }
    }
}
