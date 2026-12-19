use stel_compiler::{
    BindingDesc, BindingKind, PipelineLayoutDesc, PushLoc, SetLayoutDesc, Spec, WaveSize,
    compile_compute, compile_pixel, compile_vertex,
};
use stel_core::gc::v12_0_cb::{ColorTarget, TARGETS};
use stel_core::gc::v12_0_cb_defs::Z_INVALID;
use stel_core::gc::v12_0_db::DepthTarget;
use stel_core::gc::v12_0_rsrc::{self as rsrc, raw_buffer};
use stel_core::gc::v12_0_surface::Dim;

use super::blend::{Attachment, Blend};
use super::cmd::{CommandBuffer, InRendering, State, cb};
use super::depth::{DepthStencil, StencilFace};
use super::device::Device;
use super::draw::{Draw, DrawState, Multisample, Rendering};
use super::format::{Number, format as format_info};
use super::gfx12::dispatch::{DispatchShader, emit_dispatch};
use super::gfx12::view::{image_view, sampler};
use super::handle::{handle, slice};
use super::render::record_draw_on;
use super::resource::{Buffer, Image, Plane};
use super::shader::{ComputePipeline, GraphicsPipeline, upload_code};
use super::texel::texel;
use super::view::ImageView;
use super::vk_defs::{
    VK_COMPARE_OP_ALWAYS, VK_ERROR_FEATURE_NOT_PRESENT, VK_ERROR_FORMAT_NOT_SUPPORTED,
    VK_ERROR_UNKNOWN, VK_FILTER_LINEAR, VK_FILTER_NEAREST, VK_FORMAT_A8B8G8R8_SRGB_PACK32,
    VK_FORMAT_A8B8G8R8_UNORM_PACK32, VK_FORMAT_B8G8R8A8_SRGB, VK_FORMAT_B8G8R8A8_UNORM,
    VK_FORMAT_R8_SRGB, VK_FORMAT_R8_UINT, VK_FORMAT_R8_UNORM, VK_FORMAT_R8G8B8A8_SRGB,
    VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R16_UINT, VK_FORMAT_R32_UINT, VK_FORMAT_R32G32_UINT,
    VK_FORMAT_R32G32B32A32_UINT, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT,
    VK_IMAGE_ASPECT_STENCIL_BIT, VK_IMAGE_VIEW_TYPE_2D_ARRAY, VK_REMAINING_ARRAY_LAYERS,
    VK_REMAINING_MIP_LEVELS, VK_RESOLVE_MODE_AVERAGE_BIT, VK_RESOLVE_MODE_SAMPLE_ZERO_BIT,
    VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE, VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE,
    VK_STENCIL_OP_REPLACE, VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
    VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, VkBlitImageInfo2, VkBuffer, VkBufferImageCopy,
    VkBufferImageCopy2, VkClearAttachment, VkClearColorValue, VkClearDepthStencilValue,
    VkClearRect, VkCommandBuffer, VkCopyBufferToImageInfo2, VkCopyImageInfo2,
    VkCopyImageToBufferInfo2, VkExtent3D, VkFilter, VkFormat, VkImage, VkImageAspectFlags,
    VkImageBlit, VkImageCopy, VkImageLayout, VkImageResolve, VkImageSubresourceLayers,
    VkImageSubresourceRange, VkImageViewCreateInfo, VkOffset3D, VkRect2D, VkResolveImageInfo2,
    VkResolveModeFlagBits, VkResult, VkSamplerCreateInfo, VkViewport, zeroed,
};

#[derive(Clone, Copy, Default)]
pub(crate) struct ClearSpec {
    pub colors: [Option<[f32; 4]>; TARGETS],
    pub depth: Option<f32>,
    pub stencil: Option<u32>,
}

impl ClearSpec {
    pub(crate) fn any(&self) -> bool {
        self.depth.is_some() || self.stencil.is_some() || self.colors.iter().any(Option::is_some)
    }
}

#[derive(Clone, Copy)]
struct DepthClear {
    target: DepthTarget,
    depth: Option<f32>,
    stencil: Option<u32>,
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
    include_bytes!("../shaders/resolve_float.spv"),
    include_bytes!("../shaders/resolve_raw.spv"),
    include_bytes!("../shaders/fill_msaa.spv"),
    include_bytes!("../shaders/copy_itoi_msaa.spv"),
    include_bytes!("../shaders/blit_volume.spv"),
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
    ResolveFloat,
    ResolveRaw,
    FillMsaa,
    ImageToImageMsaa,
    /// A blit from a volume, which is filtered along z too (`blit.comp`
    /// built with `-DVOLUME`).
    BlitVolume,
}

pub(crate) const COPIES: usize = 12;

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
            Copy::Blit | Copy::BlitVolume => BindingKind::CombinedImageSampler,
            _ => BindingKind::SingleSlot,
        };
        let bindings = match self {
            Copy::Fill | Copy::FillMsaa => vec![binding(0, BindingKind::SingleSlot)],
            _ => vec![binding(0, src), binding(1, BindingKind::SingleSlot)],
        };
        PipelineLayoutDesc {
            sets: vec![SetLayoutDesc { bindings }],
            push_bytes: match self {
                Copy::Blit | Copy::BlitVolume => 60,
                Copy::ResolveFloat => 40,
                Copy::BufferToImage | Copy::ImageToBuffer | Copy::ImageToImageMsaa => 36,
                Copy::ImageToImage | Copy::ResolveRaw | Copy::FillMsaa => 32,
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
        WaveSize::W32,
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

#[derive(Clone, Copy)]
pub(crate) struct ClearDraw {
    pub rendering: Rendering,
    pub draw: DrawState,
    pub push: [f32; 5],
}

pub(crate) fn clear_draws(
    r: &Rendering,
    area: VkRect2D,
    clear: &ClearSpec,
    mut emit: impl FnMut(ClearDraw),
) {
    if !clear.any() || area.extent.width == 0 || area.extent.height == 0 {
        return;
    }
    let mut ds = r.depth.and_then(|target| {
        let depth = clear.depth.filter(|_| target.format != Z_INVALID);
        let stencil = clear.stencil.filter(|_| target.stencil);
        (depth.is_some() || stencil.is_some()).then_some(DepthClear {
            target,
            depth,
            stencil,
        })
    });
    for (i, col_clear) in clear.colors.iter().enumerate() {
        let (Some(rgba), Some(target)) = (*col_clear, r.colors[i]) else {
            continue;
        };
        emit(clear_state(
            area,
            r.view_mask,
            Some((target, rgba)),
            ds.take(),
        ));
    }
    if let Some(ds) = ds {
        emit(clear_state(area, r.view_mask, None, Some(ds)));
    }
}

/// Clear `area` of `layers` of `r`'s targets, each layer with a draw of
/// its own. Views are cleared as they are drawn to, and name no layers.
pub(crate) fn record_clear(
    c: &mut CommandBuffer,
    r: &Rendering,
    area: VkRect2D,
    layers: core::ops::Range<u32>,
    clear: &ClearSpec,
) {
    let mut pipe = None;
    let mut draw = |r: &Rendering| {
        clear_draws(r, area, clear, |clear| {
            let p = *pipe.get_or_insert_with(|| {
                clear_pipeline(c.device())
                    .map_err(|err| c.fail(err, "building internal clear pipeline"))
            });
            if let Ok(p) = p {
                emit_one_clear(c, p, clear);
            }
        });
    };
    if r.view_mask != 0 {
        return draw(r);
    }
    for layer in layers {
        draw(&r.view(layer));
    }
}

pub(crate) unsafe extern "system" fn cmd_clear_attachments(
    h: VkCommandBuffer,
    na: u32,
    attachments: *const VkClearAttachment,
    nr: u32,
    rects: *const VkClearRect,
) {
    // SAFETY: this driver's command buffer.
    let c = unsafe { cb(h) };
    // SAFETY: the arrays hold their counts.
    let (attachments, rects) = unsafe { (slice(attachments, na), slice(rects, nr)) };
    let mut clear = ClearSpec::default();
    for a in attachments {
        // SAFETY: the union's member is the one the aspect names.
        unsafe {
            if a.aspectMask & VK_IMAGE_ASPECT_COLOR_BIT != 0 {
                if let Some(slot) = clear.colors.get_mut(a.colorAttachment as usize) {
                    *slot = Some(a.clearValue.color.float32);
                }
            } else {
                if a.aspectMask & VK_IMAGE_ASPECT_DEPTH_BIT != 0 {
                    clear.depth = Some(a.clearValue.depthStencil.depth);
                }
                if a.aspectMask & VK_IMAGE_ASPECT_STENCIL_BIT != 0 {
                    clear.stencil = Some(a.clearValue.depthStencil.stencil);
                }
            }
        }
    }
    for &rect in rects {
        c.in_rendering(InRendering::Clear(rect, clear));
    }
}

pub(crate) fn clear_attachments(c: &mut CommandBuffer, rect: &VkClearRect, clear: &ClearSpec) {
    let Some(r) = c.state.rendering else {
        return c.fail(VK_ERROR_UNKNOWN, "clearing attachments outside rendering");
    };
    let layers = rect.baseArrayLayer..rect.baseArrayLayer + rect.layerCount;
    record_clear(c, &r, rect.rect, layers, clear);
}

fn clear_state(
    area: VkRect2D,
    view_mask: u32,
    color: Option<(ColorTarget, [f32; 4])>,
    ds: Option<DepthClear>,
) -> ClearDraw {
    struct DepthClearState {
        target: Option<DepthTarget>,
        value: f32,
        state: DepthStencil,
    }
    let vp = VkViewport {
        x: area.offset.x as f32,
        y: area.offset.y as f32,
        width: area.extent.width as f32,
        height: area.extent.height as f32,
        minDepth: 0.0,
        maxDepth: 1.0,
    };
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
    let depth = match ds {
        Some(dc) => {
            let face = dc
                .stencil
                .map_or_else(StencilFace::default, |reference| StencilFace {
                    fail: VK_STENCIL_OP_REPLACE,
                    pass: VK_STENCIL_OP_REPLACE,
                    depth_fail: VK_STENCIL_OP_REPLACE,
                    compare: VK_COMPARE_OP_ALWAYS,
                    compare_mask: 0xff,
                    write_mask: 0xff,
                    reference,
                });
            DepthClearState {
                target: Some(dc.target),
                value: dc.depth.unwrap_or(0.0),
                state: DepthStencil {
                    depth_test: dc.depth.is_some(),
                    depth_write: dc.depth.is_some(),
                    compare: VK_COMPARE_OP_ALWAYS,
                    stencil_test: dc.stencil.is_some(),
                    front: face,
                    back: face,
                    ..DepthStencil::default()
                },
            }
        }
        None => DepthClearState {
            target: None,
            value: 0.0,
            state: DepthStencil::default(),
        },
    };

    let samples = color
        .map(|(t, _)| t.samples)
        .or_else(|| ds.map(|dc| dc.target.samples))
        .unwrap_or(1);
    let rendering = Rendering {
        colors,
        depth: depth.target,
        resolves: [None; TARGETS + 2],
        area,
        view_mask,
    };
    let draw = DrawState {
        viewport: Some(vp),
        scissor: Some(area),
        multisample: Multisample {
            samples,
            ..Multisample::default()
        },
        blend,
        depth: depth.state,
        ..DrawState::default()
    };
    ClearDraw {
        rendering,
        draw,
        push: [rgba[0], rgba[1], rgba[2], rgba[3], depth.value],
    }
}

/// One clear draw, on a copy of the bound state so the application's stays
/// as it bound it.
fn emit_one_clear(c: &mut CommandBuffer, pipe: *const GraphicsPipeline, clear: ClearDraw) {
    let ClearDraw {
        rendering,
        draw: draw_state,
        push: push_vals,
    } = clear;
    let mut st = State {
        graphics: Some(pipe),
        rendering: Some(rendering),
        draw: draw_state,
        ..*c.state
    };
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
/// too, being laid out as a 2d one a row high, and a compressed one as its
/// blocks. Only single-sample planes are built.
struct SubresourceView {
    view: ImageView,
    first: u32,
    count: u32,
}

fn subresource_view(
    img: &Image,
    image: VkImage,
    sub: &VkImageSubresourceLayers,
    (z, depth): (i32, u32),
    format: VkFormat,
    allow_msaa: bool,
) -> Result<SubresourceView, Refusal> {
    let s = img.plane(sub.aspectMask).layout.surface;
    if !allow_msaa && s.samples != 1 {
        return Err((
            VK_ERROR_FORMAT_NOT_SUPPORTED,
            "copies and clears take single-sample images",
        ));
    }
    let (first, count) = match (s.dim, sub.layerCount) {
        (Dim::D3, _) => (z as u32, depth),
        (_, VK_REMAINING_ARRAY_LAYERS) => (sub.baseArrayLayer, s.layers - sub.baseArrayLayer),
        (_, l) => (sub.baseArrayLayer, l),
    };
    let mut info: VkImageViewCreateInfo = zeroed();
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
    Ok(SubresourceView { view, first, count })
}

fn region_view(
    img: &Image,
    image: VkImage,
    sub: &VkImageSubresourceLayers,
    along: (i32, u32),
    format: VkFormat,
) -> Result<SubresourceView, Refusal> {
    subresource_view(img, image, sub, along, format, false)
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
    let mut st = *c.state;
    st.sets[0] = set_va;
    for (k, &v) in push.iter().enumerate() {
        st.push[k * 4..(k + 1) * 4].copy_from_slice(&v.to_le_bytes());
    }
    let groups = [extent[0].div_ceil(8), extent[1].div_ceil(8), extent[2]];
    let ips = c.device().shared.props.ips;
    // A shader with no registers left for its constants reads them from
    // memory.
    let push_va = match pipe.shader.user_data.push {
        PushLoc::Indirect { .. } => Some(
            c.upload_words(push)
                .map_err(|r| (r, "no memory for copy constants"))?,
        ),
        _ => None,
    };
    let ds = DispatchShader {
        code_va: pipe.code.va,
        shader: &pipe.shader,
        push_va,
        scratch: None,
    };
    c.emit(|p| emit_dispatch(p, &ips, &ds, &st, groups.into(), None));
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

/// Texels along x and y as the plane's elements: a compressed format's
/// blocks, a region at the level's edge counting its last part block.
fn blocks(plane: &Plane, x: u32, y: u32) -> (u32, u32) {
    let (w, h) = plane.format.block;
    (x.div_ceil(w), y.div_ceil(h))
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
    let c = unsafe { cb(h) };
    // SAFETY: per the contract above.
    let (img, buf) = unsafe { (handle::<Image>(image), handle::<Buffer>(buffer)) };
    record_regions(c, regions, |c, reg| {
        let sub = &reg.imageSubresource;
        let plane = img.plane(sub.aspectMask);
        let bpe = plane.layout.surface.bpe;
        let format =
            raw(bpe).ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "no copy for the texel size"))?;
        let along = (reg.imageOffset.z, reg.imageExtent.depth);
        let SubresourceView {
            view,
            first,
            count: layers,
        } = region_view(img, image, sub, along, format)?;
        let row = match reg.bufferRowLength {
            0 => reg.imageExtent.width,
            r => r,
        };
        let rows = match reg.bufferImageHeight {
            0 => reg.imageExtent.height,
            r => r,
        };
        let (row, rows) = blocks(plane, row, rows);
        let (x, y) = blocks(plane, reg.imageOffset.x as u32, reg.imageOffset.y as u32);
        let (w, h) = blocks(plane, reg.imageExtent.width, reg.imageExtent.height);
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
        let push = [x, y, w, h, row, rows, (at & 3) as u32, bpe, first];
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
    // SAFETY: this driver's command buffer; `regions` holds `n`.
    let (c, regions) = unsafe { (cb(h), slice(regions, n)) };
    // SAFETY: this driver's images.
    let (s, d) = unsafe { (handle::<Image>(src), handle::<Image>(dst)) };
    record_regions(c, regions, |c, reg| {
        let (sp, dp) = (
            s.plane(reg.srcSubresource.aspectMask),
            d.plane(reg.dstSubresource.aspectMask),
        );
        let (ss, ds) = (sp.layout.surface, dp.layout.surface);
        if ss.samples != ds.samples {
            return Err((
                VK_ERROR_FORMAT_NOT_SUPPORTED,
                "copy between differing sample counts",
            ));
        }
        let bpe = ss.bpe;
        let format = raw(bpe)
            .filter(|_| ds.bpe == bpe)
            .ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "copy between texel sizes"))?;
        let depth = reg.extent.depth;
        let (sz, dz) = ((reg.srcOffset.z, depth), (reg.dstOffset.z, depth));
        let msaa = ss.samples > 1;
        let SubresourceView {
            view: from,
            first: src_first,
            count: layers,
        } = subresource_view(s, src, &reg.srcSubresource, sz, format, msaa)?;
        let SubresourceView {
            view: to,
            first: dst_first,
            ..
        } = subresource_view(d, dst, &reg.dstSubresource, dz, format, msaa)?;
        let mut set = [0u32; 16];
        set[..8].copy_from_slice(&from.storage);
        set[8..].copy_from_slice(&to.storage);
        // The extent is in the source's texels, so in its blocks.
        let (sx, sy) = blocks(sp, reg.srcOffset.x as u32, reg.srcOffset.y as u32);
        let (dx, dy) = blocks(dp, reg.dstOffset.x as u32, reg.dstOffset.y as u32);
        let (w, h) = blocks(sp, reg.extent.width, reg.extent.height);
        let push = [sx, sy, dx, dy, w, h, src_first, dst_first, ss.samples];
        let (k, push) = match msaa {
            true => (Copy::ImageToImageMsaa, &push[..]),
            false => (Copy::ImageToImage, &push[..8]),
        };
        dispatch_copy(c, k, &set, push, [w, h, layers])
    });
}

#[derive(Clone, Copy)]
struct BlitAxis {
    dst_start: i32,
    count: u32,
    src_origin: f32,
    scale: f32,
}

/// One axis of a blit: the destination's first texel and count, and the
/// source point of that first texel's corner with the source texels one
/// destination texel spans. A destination given backwards is turned
/// forwards, and the source with it, so the span carries any mirroring.
fn blit_axis(dst: (i32, i32), src: (i32, i32)) -> BlitAxis {
    let (dst, src) = if dst.1 < dst.0 {
        ((dst.1, dst.0), (src.1, src.0))
    } else {
        (dst, src)
    };
    let count = dst.1.abs_diff(dst.0);
    let scale = (src.1 - src.0) as f32 / count.max(1) as f32;
    BlitAxis {
        dst_start: dst.0,
        count,
        src_origin: src.0 as f32,
        scale,
    }
}

/// `vkCmdBlitImage`: sampled through the filter and stored through the
/// destination's format, which converts; sRGB destinations encode in the
/// shader and store through their unorm counterpart.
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
    // SAFETY: this driver's command buffer; `regions` holds `n`.
    let (c, regions) = unsafe { (cb(h), slice(regions, n)) };
    // SAFETY: this driver's images.
    let (s, d) = unsafe { (handle::<Image>(src), handle::<Image>(dst)) };
    let mut info: VkSamplerCreateInfo = zeroed();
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
        let (dst_fmt, srgb) = unorm_of_srgb(d.vk_format);
        let SubresourceView {
            view: from,
            first: src_first,
            count: layers,
        } = region_view(s, src, &reg.srcSubresource, (0, 1), s.vk_format)?;
        let SubresourceView {
            view: to,
            first: dst_first,
            ..
        } = region_view(d, dst, &reg.dstSubresource, (0, 1), dst_fmt)?;
        let bx = blit_axis((d0.x, d1.x), (s0.x, s1.x));
        let by = blit_axis((d0.y, d1.y), (s0.y, s1.y));
        // Along z a volume has its region's slices, and an image of layers
        // has them as texels a blit neither scales nor filters.
        let volume = |img: &Image| img.planes[0].layout.surface.dim == Dim::D3;
        let along = |img: &Image, z: (i32, i32), first: u32| match volume(img) {
            true => z,
            false => (first as i32, (first + layers) as i32),
        };
        let bz = blit_axis(
            along(d, (d0.z, d1.z), dst_first),
            along(s, (s0.z, s1.z), src_first),
        );
        let level = reg.srcSubresource.mipLevel;
        let side = |n: u32| 1.0 / (n >> level).max(1) as f32;
        let (k, deep) = match volume(s) {
            true => (Copy::BlitVolume, side(s.planes[0].layout.surface.layers)),
            false => (Copy::Blit, 1.0),
        };
        let mut set = [0u32; 24];
        set[..8].copy_from_slice(&from.sampled);
        set[8..12].copy_from_slice(&samp);
        set[16..].copy_from_slice(&to.storage);
        if bx.count == 0 || by.count == 0 || bz.count == 0 {
            return Ok(());
        }
        let push = [
            bx.src_origin.to_bits(),
            by.src_origin.to_bits(),
            bz.src_origin.to_bits(),
            u32::from(srgb),
            bx.scale.to_bits(),
            by.scale.to_bits(),
            bz.scale.to_bits(),
            bx.count,
            side(s.width).to_bits(),
            side(s.height).to_bits(),
            deep.to_bits(),
            by.count,
            bx.dst_start as u32,
            by.dst_start as u32,
            bz.dst_start as u32,
        ];
        dispatch_copy(c, k, &set, &push, [bx.count, by.count, bz.count])
    });
}

pub(crate) fn unorm_of_srgb(f: VkFormat) -> (VkFormat, bool) {
    match f {
        VK_FORMAT_R8_SRGB => (VK_FORMAT_R8_UNORM, true),
        VK_FORMAT_R8G8B8A8_SRGB => (VK_FORMAT_R8G8B8A8_UNORM, true),
        VK_FORMAT_B8G8R8A8_SRGB => (VK_FORMAT_B8G8R8A8_UNORM, true),
        VK_FORMAT_A8B8G8R8_SRGB_PACK32 => (VK_FORMAT_A8B8G8R8_UNORM_PACK32, true),
        _ => (f, false),
    }
}

struct ResolveParams<'a> {
    src_img: &'a Image,
    src: VkImage,
    src_fmt: VkFormat,
    dst_img: &'a Image,
    dst: VkImage,
    dst_fmt: VkFormat,
    reg: VkImageResolve,
    mode: VkResolveModeFlagBits,
}

fn resolve_region(c: &mut CommandBuffer, p: &ResolveParams) -> Result<(), Refusal> {
    let (w, h) = (p.reg.extent.width, p.reg.extent.height);
    if w == 0 || h == 0 {
        return Ok(());
    }
    let src_s = p
        .src_img
        .plane(p.reg.srcSubresource.aspectMask)
        .layout
        .surface;
    let dst_s = p
        .dst_img
        .plane(p.reg.dstSubresource.aspectMask)
        .layout
        .surface;
    if src_s.samples <= 1 || dst_s.samples != 1 {
        return Err((
            VK_ERROR_FORMAT_NOT_SUPPORTED,
            "resolve requires multisampled source and single-sample destination",
        ));
    }
    let info = format_info(p.src_fmt);
    let is_int = info.is_some_and(|f| matches!(f.channels[0].0, Number::Uint | Number::Sint));
    let is_ds = info.is_some_and(|f| f.depth_stencil);
    let use_raw = p.mode == VK_RESOLVE_MODE_SAMPLE_ZERO_BIT || is_int || is_ds;
    if use_raw {
        let fmt = raw(src_s.bpe)
            .filter(|_| dst_s.bpe == src_s.bpe)
            .ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "resolve between texel sizes"))?;
        let SubresourceView {
            view: from,
            first: src_first,
            count: layers,
        } = subresource_view(p.src_img, p.src, &p.reg.srcSubresource, (0, 1), fmt, true)?;
        let SubresourceView {
            view: to,
            first: dst_first,
            ..
        } = region_view(p.dst_img, p.dst, &p.reg.dstSubresource, (0, 1), fmt)?;
        let mut set = [0u32; 16];
        set[..8].copy_from_slice(&from.sampled);
        set[8..].copy_from_slice(&to.storage);
        let push = [
            p.reg.srcOffset.x as u32,
            p.reg.srcOffset.y as u32,
            p.reg.dstOffset.x as u32,
            p.reg.dstOffset.y as u32,
            w,
            h,
            src_first,
            dst_first,
        ];
        return dispatch_copy(c, Copy::ResolveRaw, &set, &push, [w, h, layers]);
    }
    let (dst_storage_fmt, srgb) = unorm_of_srgb(p.dst_fmt);
    let SubresourceView {
        view: from,
        first: src_first,
        count: layers,
    } = subresource_view(
        p.src_img,
        p.src,
        &p.reg.srcSubresource,
        (0, 1),
        p.src_fmt,
        true,
    )?;
    let SubresourceView {
        view: to,
        first: dst_first,
        ..
    } = region_view(
        p.dst_img,
        p.dst,
        &p.reg.dstSubresource,
        (0, 1),
        dst_storage_fmt,
    )?;
    let mut set = [0u32; 16];
    set[..8].copy_from_slice(&from.sampled);
    set[8..].copy_from_slice(&to.storage);
    let push = [
        p.reg.srcOffset.x as u32,
        p.reg.srcOffset.y as u32,
        p.reg.dstOffset.x as u32,
        p.reg.dstOffset.y as u32,
        w,
        h,
        src_first,
        dst_first,
        src_s.samples,
        u32::from(srgb),
    ];
    dispatch_copy(c, Copy::ResolveFloat, &set, &push, [w, h, layers])
}

pub(crate) fn record_resolves(c: &mut CommandBuffer, r: &Rendering) {
    let any = r.resolves.iter().any(Option::is_some);
    if !any {
        return;
    }
    let off = VkOffset3D {
        x: r.area.offset.x,
        y: r.area.offset.y,
        z: 0,
    };
    let ext = VkExtent3D {
        width: r.area.extent.width,
        height: r.area.extent.height,
        depth: 1,
    };
    for res in r.resolves.iter().flatten() {
        // SAFETY: views are this driver's and alive during recording.
        let (src_v, dst_v) =
            unsafe { (handle::<ImageView>(res.src), handle::<ImageView>(res.dst)) };
        // SAFETY: the views' images are this driver's and alive during recording.
        let (src_img, dst_img) =
            unsafe { (handle::<Image>(src_v.image), handle::<Image>(dst_v.image)) };
        let mut emit_layer = |src_layer, dst_layer, layer_count| {
            let reg = VkImageResolve {
                srcSubresource: VkImageSubresourceLayers {
                    aspectMask: res.aspect,
                    mipLevel: src_v.base_level,
                    baseArrayLayer: src_layer,
                    layerCount: layer_count,
                },
                srcOffset: off,
                dstSubresource: VkImageSubresourceLayers {
                    aspectMask: res.aspect,
                    mipLevel: dst_v.base_level,
                    baseArrayLayer: dst_layer,
                    layerCount: layer_count,
                },
                dstOffset: off,
                extent: ext,
            };
            let params = ResolveParams {
                src_img,
                src: src_v.image,
                src_fmt: src_v.vk_format,
                dst_img,
                dst: dst_v.image,
                dst_fmt: dst_v.vk_format,
                reg,
                mode: res.mode,
            };
            if let Err((err, why)) = resolve_region(c, &params) {
                c.fail(err, why);
            }
        };
        if r.view_mask != 0 {
            let mut m = r.view_mask;
            while m != 0 {
                let view = m.trailing_zeros();
                m &= m - 1;
                emit_layer(src_v.base_layer + view, dst_v.base_layer + view, 1);
            }
        } else {
            let n = (src_v.last_layer - src_v.base_layer + 1)
                .min(dst_v.last_layer - dst_v.base_layer + 1);
            emit_layer(src_v.base_layer, dst_v.base_layer, n);
        }
    }
    c.emit(|p| p.compute_barrier());
}

pub(crate) unsafe extern "system" fn cmd_resolve_image(
    h: VkCommandBuffer,
    src: VkImage,
    _src_layout: VkImageLayout,
    dst: VkImage,
    _dst_layout: VkImageLayout,
    n: u32,
    regions: *const VkImageResolve,
) {
    // SAFETY: this driver's command buffer; `regions` holds `n`.
    let (c, regions) = unsafe { (cb(h), slice(regions, n)) };
    // SAFETY: this driver's images.
    let (s, d) = unsafe { (handle::<Image>(src), handle::<Image>(dst)) };
    record_regions(c, regions, |c, reg| {
        let params = ResolveParams {
            src_img: s,
            src,
            src_fmt: s.vk_format,
            dst_img: d,
            dst,
            dst_fmt: d.vk_format,
            reg: *reg,
            mode: VK_RESOLVE_MODE_AVERAGE_BIT,
        };
        resolve_region(c, &params)
    });
}

unsafe fn buffer_image2(
    h: VkCommandBuffer,
    image: VkImage,
    buffer: VkBuffer,
    count: u32,
    regions: *const VkBufferImageCopy2,
    copy: Copy,
) {
    // SAFETY: caller guarantees `regions` holds `count` valid entries and `h`, `image`, `buffer` belong to this driver.
    unsafe {
        let regions: Vec<VkBufferImageCopy> = slice(regions, count)
            .iter()
            .map(|r| VkBufferImageCopy {
                bufferOffset: r.bufferOffset,
                bufferRowLength: r.bufferRowLength,
                bufferImageHeight: r.bufferImageHeight,
                imageSubresource: r.imageSubresource,
                imageOffset: r.imageOffset,
                imageExtent: r.imageExtent,
            })
            .collect();
        buffer_image(h, image, buffer, &regions, copy);
    }
}

pub(crate) unsafe extern "system" fn cmd_copy_image_to_buffer2(
    h: VkCommandBuffer,
    info: *const VkCopyImageToBufferInfo2,
) {
    // SAFETY: valid info naming this driver's objects and `regionCount` regions.
    unsafe {
        let info = &*info;
        buffer_image2(
            h,
            info.srcImage,
            info.dstBuffer,
            info.regionCount,
            info.pRegions,
            Copy::ImageToBuffer,
        );
    }
}

pub(crate) unsafe extern "system" fn cmd_copy_buffer_to_image2(
    h: VkCommandBuffer,
    info: *const VkCopyBufferToImageInfo2,
) {
    // SAFETY: valid info naming this driver's objects and `regionCount` regions.
    unsafe {
        let info = &*info;
        buffer_image2(
            h,
            info.dstImage,
            info.srcBuffer,
            info.regionCount,
            info.pRegions,
            Copy::BufferToImage,
        );
    }
}

pub(crate) unsafe extern "system" fn cmd_copy_image2(
    h: VkCommandBuffer,
    info: *const VkCopyImageInfo2,
) {
    // SAFETY: valid info naming this driver's objects and `regionCount` regions.
    unsafe {
        let info = &*info;
        let regions: Vec<VkImageCopy> = slice(info.pRegions, info.regionCount)
            .iter()
            .map(|r| VkImageCopy {
                srcSubresource: r.srcSubresource,
                srcOffset: r.srcOffset,
                dstSubresource: r.dstSubresource,
                dstOffset: r.dstOffset,
                extent: r.extent,
            })
            .collect();
        cmd_copy_image(
            h,
            info.srcImage,
            info.srcImageLayout,
            info.dstImage,
            info.dstImageLayout,
            regions.len() as u32,
            regions.as_ptr(),
        );
    }
}

pub(crate) unsafe extern "system" fn cmd_blit_image2(
    h: VkCommandBuffer,
    info: *const VkBlitImageInfo2,
) {
    // SAFETY: valid info naming this driver's objects and `regionCount` regions.
    unsafe {
        let info = &*info;
        let regions: Vec<VkImageBlit> = slice(info.pRegions, info.regionCount)
            .iter()
            .map(|r| VkImageBlit {
                srcSubresource: r.srcSubresource,
                srcOffsets: r.srcOffsets,
                dstSubresource: r.dstSubresource,
                dstOffsets: r.dstOffsets,
            })
            .collect();
        cmd_blit_image(
            h,
            info.srcImage,
            info.srcImageLayout,
            info.dstImage,
            info.dstImageLayout,
            regions.len() as u32,
            regions.as_ptr(),
            info.filter,
        );
    }
}

pub(crate) unsafe extern "system" fn cmd_resolve_image2(
    h: VkCommandBuffer,
    info: *const VkResolveImageInfo2,
) {
    // SAFETY: valid info naming this driver's objects and `regionCount` regions.
    unsafe {
        let info = &*info;
        let regions: Vec<VkImageResolve> = slice(info.pRegions, info.regionCount)
            .iter()
            .map(|r| VkImageResolve {
                srcSubresource: r.srcSubresource,
                srcOffset: r.srcOffset,
                dstSubresource: r.dstSubresource,
                dstOffset: r.dstOffset,
                extent: r.extent,
            })
            .collect();
        cmd_resolve_image(
            h,
            info.srcImage,
            info.srcImageLayout,
            info.dstImage,
            info.dstImageLayout,
            regions.len() as u32,
            regions.as_ptr(),
        );
    }
}

fn clear_plane(
    c: &mut CommandBuffer,
    img: &Image,
    image: VkImage,
    aspect: VkImageAspectFlags,
    range: &VkImageSubresourceRange,
    words: [u32; 4],
) -> Result<(), Refusal> {
    let plane = img.plane(aspect);
    let s = plane.layout.surface;
    let format =
        raw(s.bpe).ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "no clear for the texel size"))?;
    let texel = texel(plane.vk_format, words)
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
        let msaa = s.samples > 1;
        let SubresourceView {
            view,
            first,
            count: layers,
        } = subresource_view(img, image, &sub, (0, slices), format, msaa)?;
        let (w, h) = ((img.width >> level).max(1), (img.height >> level).max(1));
        if msaa {
            let push = [
                texel[0], texel[1], texel[2], texel[3], w, h, first, s.samples,
            ];
            dispatch_copy(c, Copy::FillMsaa, &view.storage, &push, [w, h, layers])?;
        } else {
            let push = [texel[0], texel[1], texel[2], texel[3], w, h, first];
            dispatch_copy(c, Copy::Fill, &view.storage, &push, [w, h, layers])?;
        }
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
    // SAFETY: this driver's objects.
    let (c, img) = unsafe { (cb(h), handle::<Image>(image)) };
    // SAFETY: `ranges` holds `n`; each member of the value is its four words.
    let (words, ranges) = unsafe { ((*color).uint32, slice(ranges, n)) };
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
    // SAFETY: this driver's objects.
    let (c, img) = unsafe { (cb(h), handle::<Image>(image)) };
    // SAFETY: `ranges` holds `n`; valid depth/stencil value.
    let (v, ranges) = unsafe { (*value, slice(ranges, n)) };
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
            (Copy::ResolveFloat, [8, 8, 1]),
            (Copy::ResolveRaw, [8, 8, 1]),
            (Copy::FillMsaa, [8, 8, 1]),
            (Copy::ImageToImageMsaa, [8, 8, 1]),
            (Copy::BlitVolume, [8, 8, 1]),
        ] {
            let cs = compile_compute(
                &words(COPY_SHADERS[k as usize]),
                "main",
                &Spec::default(),
                &k.layout(),
                WaveSize::W32,
            )
            .unwrap();
            assert_eq!(cs.workgroup, wg);
        }
    }
}
