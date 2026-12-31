use stel_compiler::{
    BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc, Spec, WaveSize, compile_compute,
    compile_pixel, compile_vertex,
};
use stel_core::gc::v12_0_cb::{ColorTarget, TARGETS};
use stel_core::gc::v12_0_cb_defs::Z_INVALID;
use stel_core::gc::v12_0_db::DepthTarget;
use stel_core::gc::v12_0_rsrc::{self as rsrc, raw_buffer};
use stel_core::gc::v12_0_surface::Dim;

use super::blend::Blend;
use super::cmd::{CommandBuffer, InRendering, Refusal, State, cb, dispatch};
use super::depth::{DepthStencil, StencilFace};
use super::device::Device;
use super::draw::{Draw, DrawState, Multisample, Rendering};
use super::format::{Number, format as format_info};
use super::gfx12::view::{image_view, sampler};
use super::handle::{firsts, handle, slice};
use super::render::record_draw_on;
use super::resource::{Buffer, Image, Plane};
use super::shader::{ComputePipeline, GraphicsPipeline, Held, upload_code, upload_pair};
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
    VK_STENCIL_OP_REPLACE, VkBlitImageInfo2, VkBuffer, VkBufferImageCopy, VkClearAttachment,
    VkClearColorValue, VkClearDepthStencilValue, VkClearRect, VkCommandBuffer, VkComponentMapping,
    VkCopyBufferToImageInfo2, VkCopyImageInfo2, VkCopyImageToBufferInfo2, VkExtent3D, VkFilter,
    VkFormat, VkImage, VkImageAspectFlags, VkImageBlit, VkImageCopy, VkImageLayout, VkImageResolve,
    VkImageSubresourceLayers, VkImageSubresourceRange, VkImageViewCreateInfo, VkOffset3D, VkRect2D,
    VkResolveImageInfo2, VkResolveModeFlagBits, VkResult, VkSamplerCreateInfo, VkViewport, zeroed,
};

#[derive(Clone, Copy, Default)]
pub(crate) struct ClearSpec {
    pub colors: [Option<[f32; 4]>; TARGETS],
    pub depth: Option<f32>,
    pub stencil: Option<u32>,
    pub keep_color: u32,
    pub keep_stencil: u32,
}

impl ClearSpec {
    pub(crate) fn any(&self) -> bool {
        self.depth.is_some() || self.stencil.is_some() || self.colors.iter().any(Option::is_some)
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
    include_bytes!("../shaders/resolve_float.spv"),
    include_bytes!("../shaders/resolve_raw.spv"),
    include_bytes!("../shaders/fill_msaa.spv"),
    include_bytes!("../shaders/copy_itoi_msaa.spv"),
    include_bytes!("../shaders/blit_volume.spv"),
];

fn clear_pipeline(dev: &Device) -> Result<Held<GraphicsPipeline>, VkResult> {
    let mut cache = dev.internal.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = cache.clear_gfx.as_deref() {
        // SAFETY: cached on the device for its life.
        return Ok(unsafe { Held::new(p) });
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
    let codes = upload_pair(dev, [&vs.code, &ps.code])?;
    let pipe = Box::new(GraphicsPipeline::new(codes, vs, ps));
    // SAFETY: as above.
    let held = unsafe { Held::new(&*pipe) };
    cache.clear_gfx = Some(pipe);
    Ok(held)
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

fn copy_pipeline(dev: &Device, k: Copy) -> Result<Held<ComputePipeline>, VkResult> {
    let mut cache = dev.internal.lock().unwrap_or_else(|e| e.into_inner());
    let slot = &mut cache.copies[k as usize];
    if let Some(p) = slot.as_deref() {
        // SAFETY: cached on the device for its life.
        return Ok(unsafe { Held::new(p) });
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
    // SAFETY: as above.
    let held = unsafe { Held::new(&*pipe) };
    *slot = Some(pipe);
    Ok(held)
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
    let has = |what: fn(&DepthTarget) -> bool| r.depth.as_ref().is_some_and(what);
    let depth = clear.depth.filter(|_| has(|t| t.format != Z_INVALID));
    let stencil = clear.stencil.filter(|_| has(|t| t.stencil));
    let mut ds = r.depth.filter(|_| depth.is_some() || stencil.is_some());
    let mut draw = |color: Option<ColorTarget>, rgba: [f32; 4], ds: Option<DepthTarget>| {
        let depth = depth.filter(|_| ds.is_some());
        let stencil = stencil.filter(|_| ds.is_some());
        let face = stencil.map_or_else(StencilFace::default, |reference| StencilFace {
            fail: VK_STENCIL_OP_REPLACE,
            pass: VK_STENCIL_OP_REPLACE,
            depth_fail: VK_STENCIL_OP_REPLACE,
            compare: VK_COMPARE_OP_ALWAYS,
            compare_mask: 0xff,
            write_mask: 0xff & !clear.keep_stencil,
            reference,
        });
        let mut colors = [None; TARGETS];
        colors[0] = color;
        let mut blend = Blend::default();
        blend.attachments[0].write_mask = if color.is_some() {
            0xf & !clear.keep_color
        } else {
            0
        };
        let samples = color.map(|t| t.samples).or(ds.map(|t| t.samples));
        emit(ClearDraw {
            rendering: Rendering {
                colors,
                depth: ds,
                resolves: [None; TARGETS + 2],
                area,
                layers: 1,
                view_mask: r.view_mask,
            },
            draw: DrawState {
                viewport: Some(VkViewport {
                    x: area.offset.x as f32,
                    y: area.offset.y as f32,
                    width: area.extent.width as f32,
                    height: area.extent.height as f32,
                    minDepth: 0.0,
                    maxDepth: 1.0,
                }),
                scissor: Some(area),
                multisample: Multisample {
                    samples: samples.unwrap_or(1),
                    ..Multisample::default()
                },
                blend,
                depth: DepthStencil {
                    depth_test: depth.is_some(),
                    depth_write: depth.is_some(),
                    compare: VK_COMPARE_OP_ALWAYS,
                    stencil_test: stencil.is_some(),
                    front: face,
                    back: face,
                    ..DepthStencil::default()
                },
                ..DrawState::default()
            },
            push: [rgba[0], rgba[1], rgba[2], rgba[3], depth.unwrap_or(0.0)],
        });
    };
    for (target, value) in r.colors.iter().zip(clear.colors) {
        if let (&Some(target), Some(rgba)) = (target, value) {
            draw(Some(target), rgba, ds.take());
        }
    }
    if ds.is_some() {
        draw(None, [0.0; 4], ds);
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
    if !clear.any() || area.extent.width == 0 || area.extent.height == 0 {
        return;
    }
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

/// One clear draw, on a copy of the bound state so the application's stays
/// as it bound it.
fn emit_one_clear(c: &mut CommandBuffer, pipe: Held<GraphicsPipeline>, clear: ClearDraw) {
    let mut st = State {
        graphics: Some(pipe),
        rendering: Some(clear.rendering),
        draw: clear.draw,
        ..*c.state
    };
    set_push(&mut st, &clear.push.map(f32::to_bits));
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

struct Side<'a> {
    img: &'a Image,
    sub: VkImageSubresourceLayers,
    at: VkOffset3D,
    format: VkFormat,
}

struct Seen {
    view: ImageView,
    first: u32,
    count: u32,
}

impl Side<'_> {
    fn plane(&self) -> &Plane {
        self.img.plane(self.sub.aspectMask)
    }

    fn seen(&self, depth: u32, through: VkComponentMapping) -> Result<Seen, Refusal> {
        let s = self.plane().layout.surface;
        let sub = &self.sub;
        let (first, count) = match (s.dim, sub.layerCount) {
            (Dim::D3, _) => (self.at.z as u32, depth),
            (_, VK_REMAINING_ARRAY_LAYERS) => (sub.baseArrayLayer, s.layers - sub.baseArrayLayer),
            (_, l) => (sub.baseArrayLayer, l),
        };
        let mut info: VkImageViewCreateInfo = zeroed();
        info.viewType = VK_IMAGE_VIEW_TYPE_2D_ARRAY;
        info.format = self.format;
        info.components = through;
        info.subresourceRange = VkImageSubresourceRange {
            aspectMask: sub.aspectMask,
            baseMipLevel: sub.mipLevel,
            levelCount: 1,
            baseArrayLayer: 0,
            layerCount: VK_REMAINING_ARRAY_LAYERS,
        };
        let view = image_view(self.img, &info).map_err(|why| (VK_ERROR_FORMAT_NOT_SUPPORTED, why));
        view.map(|view| Seen { view, first, count })
    }

    fn single_sample(&self) -> Result<(), Refusal> {
        match self.plane().layout.surface.samples {
            1 => Ok(()),
            _ => Err((
                VK_ERROR_FORMAT_NOT_SUPPORTED,
                "a copy that takes single-sample images",
            )),
        }
    }

    /// Texels along x and y as the plane's elements: a compressed format's
    /// blocks, a region at the level's edge counting its last part block.
    fn blocks(&self, x: u32, y: u32) -> (u32, u32) {
        let (w, h) = self.plane().format.block;
        (x.div_ceil(w), y.div_ceil(h))
    }

    fn start(&self) -> (u32, u32) {
        self.blocks(self.at.x as u32, self.at.y as u32)
    }
}

fn image_to_image(
    c: &mut CommandBuffer,
    k: Copy,
    from: &Side,
    to: &Side,
    extent: VkExtent3D,
    tail: &[u32],
) -> Result<(), Refusal> {
    let (src, dst) = (
        from.seen(extent.depth, zeroed())?,
        to.seen(extent.depth, zeroed())?,
    );
    let mut set = [0u32; 16];
    set[..8].copy_from_slice(match k {
        Copy::ResolveFloat | Copy::ResolveRaw => &src.view.sampled,
        _ => &src.view.storage,
    });
    set[8..].copy_from_slice(&dst.view.storage);
    let ((sx, sy), (dx, dy)) = (from.start(), to.start());
    // The extent is in the source's texels, so in its blocks.
    let (w, h) = from.blocks(extent.width, extent.height);
    let mut push = vec![sx, sy, dx, dy, w, h, src.first, dst.first];
    push.extend(tail);
    dispatch_copy(c, k, &set, &push, [w, h, src.count])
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
    c.emit_full_barrier();
    if let Err((r, why)) = dispatch_copy(c, Copy::Query, &set, &push, [push[0], 1, 1]) {
        return c.fail(r, why);
    }
    c.emit_compute_barrier();
}

fn dispatch_copy(
    c: &mut CommandBuffer,
    k: Copy,
    set: &[u32],
    push: &[u32],
    extent: [u32; 3],
) -> Result<(), Refusal> {
    let pipe = copy_pipeline(c.device(), k).map_err(|r| (r, "building a copy shader"))?;
    let set_va = c
        .upload_words(set)
        .map_err(|r| (r, "no memory for copy descriptors"))?;
    let mut st = State {
        compute: Some(pipe),
        ..*c.state
    };
    st.compute_sets[0] = set_va;
    set_push(&mut st, push);
    let groups = [extent[0].div_ceil(8), extent[1].div_ceil(8), extent[2]];
    c.with_state(st, |c| dispatch(c, groups.into()));
    Ok(())
}

fn set_push(st: &mut State, words: &[u32]) {
    for (at, v) in st.push.as_chunks_mut().0.iter_mut().zip(words) {
        *at = v.to_le_bytes();
    }
}

/// Record a copy-family command's regions between the barriers every one
/// needs: earlier colour and depth writes reach memory before the shader
/// reads, and its writes before what follows.
fn record_regions<R>(
    c: &mut CommandBuffer,
    regions: impl Iterator<Item = R>,
    mut each: impl FnMut(&mut CommandBuffer, R) -> Result<(), Refusal>,
) {
    c.emit_full_barrier();
    for reg in regions {
        if let Err((r, why)) = each(c, reg) {
            return c.fail(r, why);
        }
    }
    c.emit_compute_barrier();
}

pub(crate) unsafe extern "system" fn cmd_copy_image_to_buffer(
    h: VkCommandBuffer,
    src: VkImage,
    _src_layout: VkImageLayout,
    dst: VkBuffer,
    n: u32,
    regions: *const VkBufferImageCopy,
) {
    // SAFETY: this driver's objects; `regions` holds `n`.
    unsafe {
        buffer_image(
            cb(h),
            Copy::ImageToBuffer,
            handle(src),
            handle(dst),
            firsts(regions, n),
        )
    }
}

pub(crate) unsafe extern "system" fn cmd_copy_image_to_buffer2(
    h: VkCommandBuffer,
    info: *const VkCopyImageToBufferInfo2,
) {
    // SAFETY: valid info naming this driver's objects; its regions hold their count.
    unsafe {
        let i = &*info;
        let regions = firsts(i.pRegions, i.regionCount);
        buffer_image(
            cb(h),
            Copy::ImageToBuffer,
            handle(i.srcImage),
            handle(i.dstBuffer),
            regions,
        );
    }
}

pub(crate) unsafe extern "system" fn cmd_copy_buffer_to_image(
    h: VkCommandBuffer,
    src: VkBuffer,
    dst: VkImage,
    _dst_layout: VkImageLayout,
    n: u32,
    regions: *const VkBufferImageCopy,
) {
    // SAFETY: this driver's objects; `regions` holds `n`.
    unsafe {
        buffer_image(
            cb(h),
            Copy::BufferToImage,
            handle(dst),
            handle(src),
            firsts(regions, n),
        )
    }
}

pub(crate) unsafe extern "system" fn cmd_copy_buffer_to_image2(
    h: VkCommandBuffer,
    info: *const VkCopyBufferToImageInfo2,
) {
    // SAFETY: valid info naming this driver's objects; its regions hold their count.
    unsafe {
        let i = &*info;
        let regions = firsts(i.pRegions, i.regionCount);
        buffer_image(
            cb(h),
            Copy::BufferToImage,
            handle(i.dstImage),
            handle(i.srcBuffer),
            regions,
        );
    }
}

pub(crate) fn buffer_copies(bpe: u32) -> bool {
    raw(bpe).is_some()
}

fn buffer_image<'a>(
    c: &mut CommandBuffer,
    k: Copy,
    img: &Image,
    buf: &Buffer,
    regions: impl Iterator<Item = &'a VkBufferImageCopy>,
) {
    record_regions(c, regions, |c, reg| {
        let bpe = img
            .plane(reg.imageSubresource.aspectMask)
            .layout
            .surface
            .bpe;
        let side = Side {
            img,
            sub: reg.imageSubresource,
            at: reg.imageOffset,
            format: raw(bpe)
                .ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "no copy for the texel size"))?,
        };
        side.single_sample()?;
        let Seen {
            view,
            first,
            count: layers,
        } = side.seen(reg.imageExtent.depth, zeroed())?;
        let row = match reg.bufferRowLength {
            0 => reg.imageExtent.width,
            r => r,
        };
        let rows = match reg.bufferImageHeight {
            0 => reg.imageExtent.height,
            r => r,
        };
        let (row, rows) = side.blocks(row, rows);
        let (x, y) = side.start();
        let (w, h) = side.blocks(reg.imageExtent.width, reg.imageExtent.height);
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
    unsafe { copy_image(cb(h), handle(src), handle(dst), firsts(regions, n)) }
}

pub(crate) unsafe extern "system" fn cmd_copy_image2(
    h: VkCommandBuffer,
    info: *const VkCopyImageInfo2,
) {
    // SAFETY: valid info naming this driver's objects; its regions hold their count.
    unsafe {
        let i = &*info;
        let regions = firsts(i.pRegions, i.regionCount);
        copy_image(cb(h), handle(i.srcImage), handle(i.dstImage), regions);
    }
}

fn copy_image<'a>(
    c: &mut CommandBuffer,
    src: &Image,
    dst: &Image,
    regions: impl Iterator<Item = &'a VkImageCopy>,
) {
    record_regions(c, regions, |c, reg| {
        let (ss, ds) = (
            src.plane(reg.srcSubresource.aspectMask).layout.surface,
            dst.plane(reg.dstSubresource.aspectMask).layout.surface,
        );
        if ss.samples != ds.samples {
            return Err((
                VK_ERROR_FORMAT_NOT_SUPPORTED,
                "copy between differing sample counts",
            ));
        }
        let format = raw(ss.bpe)
            .filter(|_| ds.bpe == ss.bpe)
            .ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "copy between texel sizes"))?;
        let from = Side {
            img: src,
            sub: reg.srcSubresource,
            at: reg.srcOffset,
            format,
        };
        let to = Side {
            img: dst,
            sub: reg.dstSubresource,
            at: reg.dstOffset,
            format,
        };
        match ss.samples {
            1 => image_to_image(c, Copy::ImageToImage, &from, &to, reg.extent, &[]),
            n => image_to_image(c, Copy::ImageToImageMsaa, &from, &to, reg.extent, &[n]),
        }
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
    let scale = (i64::from(src.1) - i64::from(src.0)) as f32 / count.max(1) as f32;
    BlitAxis {
        dst_start: dst.0,
        count,
        src_origin: src.0 as f32,
        scale,
    }
}

impl BlitAxis {
    /// Only the texels in `kept` whose centres fall within a source of `size`
    /// texels.
    fn cut(self, kept: core::ops::Range<i32>, size: u32) -> Self {
        let past = |i: i32| (i64::from(i) - i64::from(self.dst_start)) as f32;
        let comes = |i: i32| {
            let at = self.src_origin + (past(i) + 0.5) * self.scale;
            at >= 0.0 && at < size as f32
        };
        let last = self.dst_start.saturating_add_unsigned(self.count);
        let mut kept = self.dst_start.max(kept.start)..last.min(kept.end);
        let first = kept.find(|&i| comes(i));
        let end = kept.rfind(|&i| comes(i)).or(first);
        let (Some(first), Some(end)) = (first, end) else {
            return Self { count: 0, ..self };
        };
        Self {
            dst_start: first,
            count: (end - first) as u32 + 1,
            src_origin: self.src_origin + past(first) * self.scale,
            scale: self.scale,
        }
    }
}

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
    unsafe {
        blit_image(
            cb(h),
            handle(src),
            handle(dst),
            firsts(regions, n),
            filter,
            None,
            zeroed(),
        )
    }
}

pub(crate) unsafe extern "system" fn cmd_blit_image2(
    h: VkCommandBuffer,
    info: *const VkBlitImageInfo2,
) {
    // SAFETY: valid info naming this driver's objects; its regions hold their count.
    unsafe {
        let i = &*info;
        let regions = firsts(i.pRegions, i.regionCount);
        blit_image(
            cb(h),
            handle(i.srcImage),
            handle(i.dstImage),
            regions,
            i.filter,
            None,
            zeroed(),
        );
    }
}

/// sRGB destinations encode in the shader and store through their unorm
/// counterpart. With a `scissor`, regions may reach past either image, and
/// only the texels of both within it are written.
fn blit_image<'a>(
    c: &mut CommandBuffer,
    s: &Image,
    d: &Image,
    regions: impl Iterator<Item = &'a VkImageBlit>,
    filter: VkFilter,
    scissor: Option<VkRect2D>,
    swizzle: VkComponentMapping,
) {
    let mut info: VkSamplerCreateInfo = zeroed();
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
        let aspect = reg.srcSubresource.aspectMask;
        let (src_fmt, (dst_fmt, srgb)) = match raw(d.plane(aspect).layout.surface.bpe) {
            Some(bits) if aspect != VK_IMAGE_ASPECT_COLOR_BIT => (bits, (bits, false)),
            _ => (s.vk_format, unorm_of_srgb(d.vk_format)),
        };
        let from = Side {
            img: s,
            sub: reg.srcSubresource,
            at: zeroed(),
            format: src_fmt,
        };
        let to = Side {
            img: d,
            sub: reg.dstSubresource,
            at: zeroed(),
            format: dst_fmt,
        };
        from.single_sample()?;
        to.single_sample()?;
        let (from, to) = (from.seen(1, swizzle)?, to.seen(1, zeroed())?);
        let mut bx = blit_axis((d0.x, d1.x), (s0.x, s1.x));
        let mut by = blit_axis((d0.y, d1.y), (s0.y, s1.y));
        if let Some(VkRect2D { offset, extent }) = scissor {
            let size = |n: u32| (n >> reg.srcSubresource.mipLevel).max(1);
            let to = |at: i32, n: u32| at..at + n as i32;
            bx = bx.cut(to(offset.x, extent.width), size(s.width));
            by = by.cut(to(offset.y, extent.height), size(s.height));
        }
        // Along z a volume has its region's slices, and an image of layers
        // has them as texels a blit neither scales nor filters.
        let volume = |img: &Image| img.planes[0].layout.surface.dim == Dim::D3;
        let along = |img: &Image, z: (i32, i32), first: u32| match volume(img) {
            true => z,
            false => (first as i32, (first + from.count) as i32),
        };
        let bz = blit_axis(
            along(d, (d0.z, d1.z), to.first),
            along(s, (s0.z, s1.z), from.first),
        );
        let level = reg.srcSubresource.mipLevel;
        let side = |n: u32| 1.0 / (n >> level).max(1) as f32;
        let (k, deep) = match volume(s) {
            true => (Copy::BlitVolume, side(s.planes[0].layout.surface.layers)),
            false => (Copy::Blit, 1.0),
        };
        let mut set = [0u32; 24];
        set[..8].copy_from_slice(&from.view.sampled);
        set[8..12].copy_from_slice(&samp);
        set[16..].copy_from_slice(&to.view.storage);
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

fn resolve_region(
    c: &mut CommandBuffer,
    from: Side,
    to: Side,
    extent: VkExtent3D,
    mode: VkResolveModeFlagBits,
) -> Result<(), Refusal> {
    let (ss, ds) = (from.plane().layout.surface, to.plane().layout.surface);
    if ss.samples <= 1 || ds.samples != 1 {
        return Err((
            VK_ERROR_FORMAT_NOT_SUPPORTED,
            "resolve requires multisampled source and single-sample destination",
        ));
    }
    let info = format_info(from.format);
    let is_int = info.is_some_and(|f| matches!(f.channels[0].0, Number::Uint | Number::Sint));
    let is_ds = info.is_some_and(|f| f.depth_stencil);
    if mode == VK_RESOLVE_MODE_SAMPLE_ZERO_BIT || is_int || is_ds {
        let format = raw(ss.bpe)
            .filter(|_| ds.bpe == ss.bpe)
            .ok_or((VK_ERROR_FORMAT_NOT_SUPPORTED, "resolve between texel sizes"))?;
        let (from, to) = (Side { format, ..from }, Side { format, ..to });
        return image_to_image(c, Copy::ResolveRaw, &from, &to, extent, &[]);
    }
    let (format, srgb) = unorm_of_srgb(to.format);
    let (to, tail) = (Side { format, ..to }, [ss.samples, srgb.into()]);
    image_to_image(c, Copy::ResolveFloat, &from, &to, extent, &tail)
}

pub(crate) fn record_resolves(c: &mut CommandBuffer, r: &Rendering) {
    if r.resolves.iter().all(Option::is_none) {
        return;
    }
    let VkRect2D { offset, extent } = r.area;
    for res in r.resolves.iter().flatten() {
        // SAFETY: the views, and the images they are of, are this driver's
        // and alive during recording.
        let (src, dst) = unsafe { (handle::<ImageView>(res.src), handle::<ImageView>(res.dst)) };
        r.resolve_layers(src.base_layer, dst.base_layer, |src_layer, dst_layer, n| {
            let side = |v: &ImageView, layer| Side {
                // SAFETY: as above.
                img: unsafe { handle(v.image) },
                sub: VkImageSubresourceLayers {
                    aspectMask: res.aspect,
                    mipLevel: v.base_level,
                    baseArrayLayer: layer,
                    layerCount: n,
                },
                // Only a volume reads `z`: its layers are slices.
                at: VkOffset3D {
                    x: offset.x,
                    y: offset.y,
                    z: layer as i32,
                },
                format: v.vk_format,
            };
            let extent = VkExtent3D {
                width: extent.width,
                height: extent.height,
                depth: 1,
            };
            let (from, to) = (side(src, src_layer), side(dst, dst_layer));
            if let Err((err, why)) = resolve_region(c, from, to, extent, res.mode) {
                c.fail(err, why);
            }
        });
    }
    c.emit_compute_barrier();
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
    // SAFETY: this driver's objects; `regions` holds `n`.
    unsafe { resolve_image(cb(h), handle(src), handle(dst), firsts(regions, n)) }
}

pub(crate) unsafe extern "system" fn cmd_resolve_image2(
    h: VkCommandBuffer,
    info: *const VkResolveImageInfo2,
) {
    // SAFETY: valid info naming this driver's objects; its regions hold their count.
    unsafe {
        let i = &*info;
        let regions = firsts(i.pRegions, i.regionCount);
        resolve_image(cb(h), handle(i.srcImage), handle(i.dstImage), regions);
    }
}

fn resolve_image<'a>(
    c: &mut CommandBuffer,
    src: &Image,
    dst: &Image,
    regions: impl Iterator<Item = &'a VkImageResolve>,
) {
    record_regions(c, regions, |c, reg| {
        let from = Side {
            img: src,
            sub: reg.srcSubresource,
            at: reg.srcOffset,
            format: src.vk_format,
        };
        let to = Side {
            img: dst,
            sub: reg.dstSubresource,
            at: reg.dstOffset,
            format: dst.vk_format,
        };
        resolve_region(c, from, to, reg.extent, VK_RESOLVE_MODE_AVERAGE_BIT)
    });
}

fn clear_plane(
    c: &mut CommandBuffer,
    img: &Image,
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
        let side = Side {
            img,
            sub: VkImageSubresourceLayers {
                aspectMask: aspect,
                mipLevel: level,
                baseArrayLayer: range.baseArrayLayer,
                layerCount: range.layerCount,
            },
            at: zeroed(),
            format,
        };
        let Seen { view, first, count } = side.seen((s.layers >> level).max(1), zeroed())?;
        let (w, h) = ((img.width >> level).max(1), (img.height >> level).max(1));
        let [r, g, b, a] = texel;
        let push = [r, g, b, a, w, h, first, s.samples];
        let (k, push) = match s.samples {
            1 => (Copy::Fill, &push[..7]),
            _ => (Copy::FillMsaa, &push[..]),
        };
        dispatch_copy(c, k, &view.storage, push, [w, h, count])?;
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
    record_regions(c, ranges.iter(), |c, range| {
        clear_plane(c, img, range.aspectMask, range, words)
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
    record_regions(c, ranges.iter(), |c, range| {
        for aspect in [VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT] {
            if range.aspectMask & aspect != 0 {
                clear_plane(c, img, aspect, range, words)?;
            }
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blit_is_cut_where_its_source_and_its_target_end() {
        let of = |dst, src, kept, size| {
            let a = blit_axis(dst, src).cut(kept, size);
            ([a.dst_start, a.count as i32], [a.src_origin, a.scale])
        };
        assert_eq!(of((0, 8), (0, 8), 0..100, 8), ([0, 8], [0.0, 1.0]));
        assert_eq!(of((-4, 4), (0, 8), 0..100, 8), ([0, 4], [4.0, 1.0]));
        assert_eq!(of((0, 8), (10, 2), 0..100, 8), ([2, 6], [8.0, -1.0]));
        assert_eq!(of((0, 6), (0, 2), 1..5, 100), ([1, 4], [1.0 / 3.0; 2]));
        assert_eq!(of((0, 8), (20, 28), 0..100, 8).0[1], 0);
    }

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
