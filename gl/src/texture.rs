use std::sync::Arc;

use stel_core::gc::v12_0_cb::ColorTarget;
use stel_core::gc::v12_0_db::DepthTarget;
use stel_core::gc::v12_0_rsrc;
use stel_vk::gfx12::view::{image_view, sampler};
use stel_vk::internal::{Copy, blit_image, buffer_image};
use stel_vk::memory::room_for;
use stel_vk::physical::color_encoding;
use stel_vk::resource::{self, Buffer, Image};
use stel_vk_defs::{
    Component, ComponentName, FormatDesc, NumericFormat, VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK,
    VK_FILTER_LINEAR, VK_FILTER_NEAREST, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT,
    VK_IMAGE_ASPECT_STENCIL_BIT, VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_2D, VK_IMAGE_TYPE_3D,
    VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT,
    VK_IMAGE_USAGE_SAMPLED_BIT, VK_IMAGE_USAGE_TRANSFER_DST_BIT, VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
    VK_IMAGE_VIEW_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D_ARRAY, VK_IMAGE_VIEW_TYPE_3D,
    VK_IMAGE_VIEW_TYPE_CUBE, VK_REMAINING_ARRAY_LAYERS, VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER,
    VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE, VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT,
    VK_SAMPLER_ADDRESS_MODE_REPEAT, VK_SAMPLER_MIPMAP_MODE_LINEAR, VK_SAMPLER_MIPMAP_MODE_NEAREST,
    VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE, VkBufferImageCopy, VkComponentMapping,
    VkComponentSwizzle, VkExtent3D, VkFilter, VkImageAspectFlags, VkImageBlit, VkImageCreateInfo,
    VkImageSubresourceLayers, VkImageSubresourceRange, VkImageViewCreateInfo, VkOffset3D, VkRect2D,
    VkSamplerAddressMode, VkSamplerCreateInfo, zeroed,
};

use crate::codec::Codec;
use crate::context::{Ref, compare};
use crate::format::{Fmt, Swizzle};
use crate::gl_defs::{
    GL_ALPHA, GL_BLUE, GL_CLAMP_TO_BORDER_EXT, GL_CLAMP_TO_EDGE, GL_COMPARE_REF_TO_TEXTURE,
    GL_DEPTH_COMPONENT, GL_DEPTH_COMPONENT16, GL_DEPTH_STENCIL, GL_FLOAT,
    GL_FLOAT_32_UNSIGNED_INT_24_8_REV, GL_GREEN, GL_LEQUAL, GL_LINEAR, GL_LINEAR_MIPMAP_LINEAR,
    GL_LINEAR_MIPMAP_NEAREST, GL_MIRRORED_REPEAT, GL_NEAREST, GL_NEAREST_MIPMAP_LINEAR,
    GL_NEAREST_MIPMAP_NEAREST, GL_NONE, GL_ONE, GL_RED, GL_REPEAT, GL_TEXTURE_2D,
    GL_TEXTURE_2D_ARRAY, GL_TEXTURE_3D, GL_TEXTURE_BASE_LEVEL, GL_TEXTURE_COMPARE_FUNC,
    GL_TEXTURE_COMPARE_MODE, GL_TEXTURE_CUBE_MAP, GL_TEXTURE_CUBE_MAP_POSITIVE_X,
    GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_MAG_FILTER, GL_TEXTURE_MAX_LEVEL, GL_TEXTURE_MAX_LOD,
    GL_TEXTURE_MIN_FILTER, GL_TEXTURE_MIN_LOD, GL_TEXTURE_SWIZZLE_A, GL_TEXTURE_SWIZZLE_B,
    GL_TEXTURE_SWIZZLE_G, GL_TEXTURE_SWIZZLE_R, GL_TEXTURE_WRAP_R, GL_TEXTURE_WRAP_S,
    GL_TEXTURE_WRAP_T, GL_UNSIGNED_INT, GL_UNSIGNED_INT_24_8, GL_UNSIGNED_SHORT, GL_ZERO,
};
use crate::gpu::{Gpu, Mem, Recorder};

pub(crate) struct Store {
    pub img: Image,
    pub mem: Arc<Mem>,
    pub fmt: &'static Fmt,
    pub target: u32,
    pub size: [u32; 3],
    pub levels: u32,
    pub chroma: Option<Chroma>,
}

pub(crate) type Colours = [[f32; 4]; 3];

pub(crate) const AS_THEY_ARE: Colours = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

pub(crate) struct Chroma {
    pub store: Arc<Store>,
    pub red_first: bool,
    pub colours: Colours,
}

#[derive(Clone, Copy)]
pub(crate) struct At {
    pub level: u32,
    pub layer: u32,
    pub x: u32,
    pub y: u32,
}

pub(crate) struct Area<'a> {
    pub of: &'a Arc<Store>,
    pub plane: VkImageAspectFlags,
    pub level: u32,
    pub layer: u32,
    pub corners: [i32; 4],
}

impl<'a> Area<'a> {
    pub(crate) fn whole(of: &'a Arc<Store>, level: u32, layer: u32) -> Self {
        let [w, h, _] = of.mip(level).map(|s| s as i32);
        Self {
            of,
            plane: VK_IMAGE_ASPECT_COLOR_BIT,
            level,
            layer,
            corners: [0, 0, w, h],
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Rows {
    pub align: usize,
    pub length: usize,
    pub height: usize,
    pub skip_pixels: usize,
    pub skip_rows: usize,
    pub skip_images: usize,
}

impl Default for Rows {
    fn default() -> Self {
        Self {
            align: 4,
            length: 0,
            height: 0,
            skip_pixels: 0,
            skip_rows: 0,
            skip_images: 0,
        }
    }
}

/// Where a program's texels lie. All of it is within `bytes`, which an
/// address can span.
#[derive(Default)]
pub(crate) struct Place {
    pub first: usize,
    pub row: usize,
    image: usize,
    pub bytes: usize,
}

impl Rows {
    pub(crate) fn place(&self, bpp: usize, size: [u32; 3]) -> Option<Place> {
        if size.contains(&0) {
            return Some(Place::default());
        }
        let [w, h, d] = size.map(u128::from);
        let of = |n: usize| n as u128;
        let or = |n, usual| if n == 0 { usual } else { of(n) };
        let row = (or(self.length, w) * of(bpp)).next_multiple_of(of(self.align));
        let image = row * or(self.height, h);
        let first = of(self.skip_images) * image
            + of(self.skip_rows) * row
            + of(self.skip_pixels) * of(bpp);
        let bytes = first + (d - 1) * image + (h - 1) * row + w * of(bpp);
        isize::try_from(bytes).ok()?;
        Some(Place {
            first: first as usize,
            row: row as usize,
            image: usize::try_from(image).ok()?,
            bytes: bytes as usize,
        })
    }
}

impl Place {
    fn lines<'a>(
        &self,
        bpp: usize,
        size: [u32; 3],
        from: &'a [u8],
    ) -> impl Iterator<Item = &'a [u8]> {
        let [w, h, d] = size.map(|s| s as usize);
        let [first, image, row] = [self.first, self.image, self.row];
        (0..h * d).map_while(move |i| {
            let first = first + i / h * image + i % h * row;
            from.get(first..first + w * bpp)
        })
    }
}

fn mip(n: u32, level: u32) -> u32 {
    (n >> level).max(1)
}

pub(crate) fn whole_chain(target: u32, [w, h, d]: [u32; 3]) -> u32 {
    let deep = if target == GL_TEXTURE_3D { d } else { 1 };
    w.max(h).max(deep).ilog2() + 1
}

pub(crate) fn described(fmt: &Fmt, target: u32, size: [u32; 3], levels: u32) -> VkImageCreateInfo {
    let mut info: VkImageCreateInfo = zeroed();
    let volume = target == GL_TEXTURE_3D;
    info.imageType = if volume {
        VK_IMAGE_TYPE_3D
    } else {
        VK_IMAGE_TYPE_2D
    };
    info.format = fmt.vk;
    info.extent = VkExtent3D {
        width: size[0],
        height: size[1],
        depth: if volume { size[2] } else { 1 },
    };
    info.mipLevels = levels;
    info.arrayLayers = if volume { 1 } else { size[2] };
    info.samples = 1;
    info.tiling = VK_IMAGE_TILING_OPTIMAL;
    info.usage = VK_IMAGE_USAGE_SAMPLED_BIT
        | VK_IMAGE_USAGE_TRANSFER_SRC_BIT
        | VK_IMAGE_USAGE_TRANSFER_DST_BIT
        | match fmt.is_depth() {
            true => VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT,
            false => VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
        };
    info
}

impl Store {
    pub(crate) fn new(
        gpu: &Arc<Gpu>,
        fmt: &'static Fmt,
        target: u32,
        size: [u32; 3],
        levels: u32,
    ) -> Option<Arc<Self>> {
        let img = resource::image(&described(fmt, target, size, levels)).ok()?;
        let mem = Mem::new(gpu, img.bytes, img.align())?;
        Some(Arc::new(Self::over(mem, img, fmt, target, size, levels)))
    }

    pub(crate) fn over(
        mem: Arc<Mem>,
        mut img: Image,
        fmt: &'static Fmt,
        target: u32,
        size: [u32; 3],
        levels: u32,
    ) -> Self {
        img.va = mem.chunk.va;
        Self {
            img,
            mem,
            fmt,
            target,
            size,
            levels,
            chroma: None,
        }
    }

    pub(crate) fn mip(&self, level: u32) -> [u32; 3] {
        let [w, h, d] = self.size;
        let deep = if self.target == GL_TEXTURE_3D {
            mip(d, level)
        } else {
            d
        };
        [mip(w, level), mip(h, level), deep]
    }

    pub(crate) fn holds(&self, level: i32, at: [i32; 3], size: [i32; 3]) -> bool {
        let level = u32::try_from(level).unwrap_or(u32::MAX);
        let within =
            |((at, n), of): ((i32, i32), u32)| at >= 0 && n >= 0 && at as u32 + n as u32 <= of;
        level < self.levels && at.into_iter().zip(size).zip(self.mip(level)).all(within)
    }

    pub(crate) fn color(&self, level: u32, layer: u32) -> Option<ColorTarget> {
        let encoding = color_encoding(self.fmt.vk)?;
        self.img.target(encoding, level, (layer, layer))
    }

    pub(crate) fn depth(&self, level: u32, layer: u32) -> Option<DepthTarget> {
        self.img.depth_target(level, (layer, layer), (false, false))
    }

    fn sub(&self, level: u32, layer: u32, count: u32) -> VkImageSubresourceLayers {
        let mut sub: VkImageSubresourceLayers = zeroed();
        sub.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT;
        sub.mipLevel = level;
        if self.target != GL_TEXTURE_3D {
            (sub.baseArrayLayer, sub.layerCount) = (layer, count);
        } else {
            sub.layerCount = 1;
        }
        sub
    }

    fn region(&self, at: At, [w, h, d]: [u32; 3]) -> VkBufferImageCopy {
        let mut r: VkBufferImageCopy = zeroed();
        let volume = self.target == GL_TEXTURE_3D;
        r.imageSubresource = self.sub(at.level, at.layer, d);
        r.imageOffset = VkOffset3D {
            x: at.x as i32,
            y: at.y as i32,
            z: if volume { at.layer as i32 } else { 0 },
        };
        r.imageExtent = VkExtent3D {
            width: w,
            height: h,
            depth: if volume { d } else { 1 },
        };
        r
    }

    pub(crate) fn planes(&self) -> &'static [VkImageAspectFlags] {
        match self.fmt.base {
            GL_DEPTH_STENCIL => &[VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT],
            _ => &[VK_IMAGE_ASPECT_COLOR_BIT],
        }
    }

    pub(crate) fn write(self: &Arc<Self>, rec: &mut Recorder, at: At, size: [u32; 3], t: &Texels) {
        if size.contains(&0) {
            return;
        }
        for (&plane, t) in self.planes().iter().zip(t) {
            self.write_plane(rec, plane, at, size, t);
        }
    }

    fn write_plane(
        self: &Arc<Self>,
        rec: &mut Recorder,
        plane: VkImageAspectFlags,
        at: At,
        size: [u32; 3],
        t: &[u8],
    ) {
        rec.end_rendering();
        rec.hold(self);
        let Ok(va) = rec.cb.upload_bytes(t, 256) else {
            return crate::report("no memory to upload texels through");
        };
        let from = Buffer {
            size: t.len() as u64,
            align: 4,
            video: false,
            va,
        };
        let mut region = self.region(at, size);
        region.imageSubresource.aspectMask = plane;
        buffer_image(
            &mut rec.cb,
            Copy::BufferToImage,
            &self.img,
            &from,
            core::iter::once(&region),
        );
    }

    pub(crate) fn read(
        self: &Arc<Self>,
        gpu: &Arc<Gpu>,
        rec: &mut Recorder,
        at: At,
        [w, h]: [u32; 2],
    ) -> Option<Vec<u8>> {
        let bytes = u64::from(w) * u64::from(h) * u64::from(self.fmt.desc().block_size);
        let mem = Mem::host(gpu, bytes)?;
        rec.end_rendering();
        rec.hold(self);
        rec.hold(&mem);
        let to = Buffer {
            size: bytes,
            align: 4,
            video: false,
            va: mem.chunk.va,
        };
        let region = self.region(at, [w, h, 1]);
        buffer_image(
            &mut rec.cb,
            Copy::ImageToBuffer,
            &self.img,
            &to,
            core::iter::once(&region),
        );
        rec.cb.emit_full_barrier();
        rec.flush();
        rec.finish();
        mem.chunk.get(0, bytes as usize)
    }

    pub(crate) fn blit(
        rec: &mut Recorder,
        from: &Area,
        to: &Area,
        linear: bool,
        kept: Option<VkRect2D>,
    ) {
        rec.end_rendering();
        rec.hold(from.of);
        rec.hold(to.of);
        let sub = |a: &Area| {
            let mut sub = a.of.sub(a.level, a.layer, 1);
            sub.aspectMask = a.plane;
            sub
        };
        let corners = |a: &Area| {
            let [x0, y0, x1, y1] = a.corners;
            let volume = a.of.target == GL_TEXTURE_3D;
            let z = if volume { a.layer as i32 } else { 0 };
            let corner = |x, y, z| VkOffset3D { x, y, z };
            [corner(x0, y0, z), corner(x1, y1, z + 1)]
        };
        let mut b: VkImageBlit = zeroed();
        (b.srcSubresource, b.dstSubresource) = (sub(from), sub(to));
        (b.srcOffsets, b.dstOffsets) = (corners(from), corners(to));
        let filter = if linear && !from.of.fmt.is_integer() {
            VK_FILTER_LINEAR
        } else {
            VK_FILTER_NEAREST
        };
        let swizzle = from.of.fmt.swizzle;
        let [r, g, b_, a] = to.of.fmt.swizzle.holds().map(|c| swizzle.stored(c));
        let through = VkComponentMapping { r, g, b: b_, a };
        blit_image(
            &mut rec.cb,
            &from.of.img,
            &to.of.img,
            core::iter::once(&b),
            filter,
            kept,
            through,
        );
    }

    pub(crate) fn copy_level(rec: &mut Recorder, from: &Arc<Self>, to: &Arc<Self>, level: u32) {
        for layer in 0..from.mip(level)[2] {
            for &plane in from.planes() {
                let area = |of| Area {
                    plane,
                    ..Area::whole(of, level, layer)
                };
                Self::blit(rec, &area(from), &area(to), false, None);
            }
        }
    }

    pub(crate) fn mipmaps(self: &Arc<Self>, rec: &mut Recorder, base: u32) {
        for level in base + 1..self.levels {
            let [above, deep] = [level - 1, level].map(|l| self.mip(l)[2]);
            for layer in 0..deep {
                let from = Area::whole(self, level - 1, layer * above / deep);
                let to = Area::whole(self, level, layer);
                Self::blit(rec, &from, &to, true, None);
            }
        }
    }
}

impl Swizzle {
    fn stored(self, c: u32) -> VkComponentSwizzle {
        use stel_vk_defs::{
            VK_COMPONENT_SWIZZLE_A as A, VK_COMPONENT_SWIZZLE_B as B, VK_COMPONENT_SWIZZLE_G as G,
            VK_COMPONENT_SWIZZLE_ONE as ONE, VK_COMPONENT_SWIZZLE_R as R,
            VK_COMPONENT_SWIZZLE_ZERO as ZERO,
        };
        let [r, g, b, a] = match self {
            Self::Plain => [R, G, B, A],
            Self::Opaque => [R, G, B, ONE],
            Self::Alpha => [ZERO, ZERO, ZERO, R],
            Self::Luminance => [R, R, R, ONE],
            Self::LuminanceAlpha => [R, R, R, G],
        };
        match c {
            GL_RED => r,
            GL_GREEN => g,
            GL_BLUE => b,
            GL_ALPHA => a,
            GL_ONE => ONE,
            _ => ZERO,
        }
    }

    fn holds(self) -> [u32; 4] {
        match self {
            Self::Plain | Self::Opaque => [GL_RED, GL_GREEN, GL_BLUE, GL_ALPHA],
            Self::Alpha => [GL_ALPHA, GL_ZERO, GL_ZERO, GL_ONE],
            Self::Luminance => [GL_RED, GL_ZERO, GL_ZERO, GL_ONE],
            Self::LuminanceAlpha => [GL_RED, GL_ALPHA, GL_ZERO, GL_ONE],
        }
    }
}

pub(crate) type Texels = Vec<Vec<u8>>;

fn depth_of(ty: u32, texel: &[u8]) -> (f32, u8) {
    let word = |i: usize| {
        let mut w = [0; 4];
        let from = &texel[4 * i..];
        w[..from.len().min(4)].copy_from_slice(&from[..from.len().min(4)]);
        u32::from_le_bytes(w)
    };
    let (w, over) = (word(0), |v: u32, most: u32| {
        (f64::from(v) / f64::from(most)) as f32
    });
    match ty {
        GL_UNSIGNED_SHORT => (over(w, 0xffff), 0),
        GL_UNSIGNED_INT => (over(w, u32::MAX), 0),
        GL_UNSIGNED_INT_24_8 => (over(w >> 8, 0xff_ffff), w as u8),
        GL_FLOAT_32_UNSIGNED_INT_24_8_REV => (f32::from_bits(w), word(1) as u8),
        _ => (f32::from_bits(w), 0),
    }
}

pub(crate) fn depth_bytes(format: u32, ty: u32) -> Option<usize> {
    match (format, ty) {
        (GL_DEPTH_COMPONENT, GL_UNSIGNED_SHORT) => Some(2),
        (GL_DEPTH_COMPONENT, GL_UNSIGNED_INT | GL_FLOAT) => Some(4),
        (GL_DEPTH_STENCIL, GL_UNSIGNED_INT_24_8) => Some(4),
        (GL_DEPTH_STENCIL, GL_FLOAT_32_UNSIGNED_INT_24_8_REV) => Some(8),
        _ => None,
    }
}

pub(crate) fn unpack_depths(
    fmt: &Fmt,
    ty: u32,
    bpp: usize,
    place: &Place,
    size: [u32; 3],
    from: &[u8],
) -> Option<Texels> {
    let texels = size.iter().map(|&s| s as usize).product::<usize>();
    let (mut depths, mut stencils) = (room_for(4 * texels)?, room_for(texels)?);
    for line in place.lines(bpp, size, from) {
        for texel in line.chunks_exact(bpp) {
            let (depth, stencil) = depth_of(ty, texel);
            let depth = depth.clamp(0.0, 1.0);
            match fmt.gl {
                GL_DEPTH_COMPONENT16 => {
                    let v = (depth * 65535.0).round_ties_even() as u16;
                    depths.extend(v.to_le_bytes());
                }
                _ => depths.extend(depth.to_le_bytes()),
            }
            stencils.push(stencil);
        }
    }
    Some(vec![depths, stencils])
}

pub(crate) fn unpack(
    fmt: &Fmt,
    have: &FormatDesc,
    place: &Place,
    size: [u32; 3],
    from: &[u8],
) -> Option<Texels> {
    let want = fmt.desc();
    let [bpp, bytes] = [have, want].map(|d| usize::from(d.block_size));
    let [w, h, d] = size.map(|s| s as usize);
    let mut out = room_for(w * h * d * bytes)?;
    let same = have.components.len() == want.components.len()
        && have.packed.is_some() == want.packed.is_some()
        && have
            .components
            .iter()
            .zip(want.components)
            .all(|(a, b)| a.name == b.name && a.bits == b.bits);
    let [from_codec, to_codec] = [Codec::of(have)?, Codec::of(want)?];
    for line in place.lines(bpp, size, from) {
        if same {
            out.extend_from_slice(line);
            continue;
        }
        let row = out.len();
        out.resize(row + w * bytes, 0);
        for (to, texel) in out[row..]
            .chunks_exact_mut(bytes)
            .zip(line.chunks_exact(bpp))
        {
            to_codec.encode(from_codec.decode(texel), to);
        }
    }
    Some(vec![out])
}

fn reordered(have: &FormatDesc, want: &FormatDesc) -> Option<[usize; 4]> {
    let bytes = |d: &FormatDesc| {
        let plain = |c: &Component| c.bits == Some(8) && c.numeric_format == NumericFormat::Unorm;
        d.packed.is_none() && d.components.len() == 4 && d.components.iter().all(plain)
    };
    if !bytes(have) || !bytes(want) || want.components[3].name != ComponentName::A {
        return None;
    }
    let at = |c: &Component| have.components.iter().position(|h| h.name == c.name);
    let mut from = [0; 4];
    for (from, c) in from.iter_mut().zip(want.components) {
        *from = at(c)?;
    }
    Some(from)
}

pub(crate) fn pack(fmt: &Fmt, want: &FormatDesc, texels: Vec<u8>) -> Option<Vec<u8>> {
    let have = fmt.desc();
    if have.format == want.format && fmt.swizzle == Swizzle::Plain {
        return Some(texels);
    }
    if let Some(from) = reordered(have, want) {
        let opaque = fmt.swizzle == Swizzle::Opaque;
        let mut texels = texels;
        for texel in texels.as_chunks_mut::<4>().0 {
            let mut c = *texel;
            if opaque {
                c[from[3]] = u8::MAX;
            }
            *texel = from.map(|k| c[k]);
        }
        return Some(texels);
    }
    let [bytes, bpp] = [have, want].map(|d| usize::from(d.block_size));
    let one = if fmt.is_integer() { 1 } else { 1f32.to_bits() };
    let [from_codec, to_codec] = [Codec::of(have)?, Codec::of(want)?];
    let len = texels.len() / bytes * bpp;
    let mut out = room_for(len)?;
    out.resize(len, 0);
    for (texel, out) in texels.chunks_exact(bytes).zip(out.chunks_exact_mut(bpp)) {
        let mut v = from_codec.decode(texel);
        if fmt.swizzle == Swizzle::Opaque {
            v[3] = one;
        }
        to_codec.encode(v, out);
    }
    Some(out)
}

#[derive(Clone, Copy)]
pub(crate) struct Sampling {
    pub min: u32,
    pub mag: u32,
    pub wrap: [u32; 3],
    pub lod: [f32; 2],
    pub compare: u32,
    pub compare_op: u32,
}

impl Sampling {
    pub(crate) fn new(target: u32) -> Self {
        let (min, wrap) = match target {
            GL_TEXTURE_EXTERNAL_OES => (GL_LINEAR, GL_CLAMP_TO_EDGE),
            _ => (GL_NEAREST_MIPMAP_LINEAR, GL_REPEAT),
        };
        Self {
            min,
            mag: GL_LINEAR,
            wrap: [wrap; 3],
            lod: [-1000.0, 1000.0],
            compare: GL_NONE,
            compare_op: GL_LEQUAL,
        }
    }

    pub(crate) fn set(&mut self, name: u32, i: i32, f: f32) -> bool {
        match name {
            GL_TEXTURE_MIN_FILTER => self.min = i as u32,
            GL_TEXTURE_MAG_FILTER => self.mag = i as u32,
            GL_TEXTURE_WRAP_S => self.wrap[0] = i as u32,
            GL_TEXTURE_WRAP_T => self.wrap[1] = i as u32,
            GL_TEXTURE_WRAP_R => self.wrap[2] = i as u32,
            GL_TEXTURE_MIN_LOD => self.lod[0] = f,
            GL_TEXTURE_MAX_LOD => self.lod[1] = f,
            GL_TEXTURE_COMPARE_MODE => self.compare = i as u32,
            GL_TEXTURE_COMPARE_FUNC => self.compare_op = i as u32,
            _ => return false,
        }
        true
    }

    fn blends(&self) -> bool {
        self.mag != GL_NEAREST || !matches!(self.min, GL_NEAREST | GL_NEAREST_MIPMAP_NEAREST)
    }

    pub(crate) fn mipmapped(&self) -> bool {
        !matches!(self.min, GL_NEAREST | GL_LINEAR)
    }

    pub(crate) fn words(&self, conformant: bool) -> [u32; 4] {
        let filter = |linear: bool| -> VkFilter {
            if linear {
                VK_FILTER_LINEAR
            } else {
                VK_FILTER_NEAREST
            }
        };
        let wrap = |w: u32| -> VkSamplerAddressMode {
            match w {
                GL_CLAMP_TO_EDGE => VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
                GL_CLAMP_TO_BORDER_EXT => VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER,
                GL_MIRRORED_REPEAT => VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT,
                _ => VK_SAMPLER_ADDRESS_MODE_REPEAT,
            }
        };
        let mut s: VkSamplerCreateInfo = zeroed();
        s.magFilter = filter(self.mag == GL_LINEAR);
        s.minFilter = filter(matches!(
            self.min,
            GL_LINEAR | GL_LINEAR_MIPMAP_NEAREST | GL_LINEAR_MIPMAP_LINEAR
        ));
        s.mipmapMode = match self.min {
            GL_NEAREST_MIPMAP_LINEAR | GL_LINEAR_MIPMAP_LINEAR => VK_SAMPLER_MIPMAP_MODE_LINEAR,
            _ => VK_SAMPLER_MIPMAP_MODE_NEAREST,
        };
        [s.addressModeU, s.addressModeV, s.addressModeW] = self.wrap.map(wrap);
        // Only the base level is read, and a quarter of a level still tells
        // minifying from magnifying.
        (s.minLod, s.maxLod) = match self.mipmapped() {
            true => (self.lod[0].max(0.0), self.lod[1].max(0.0)),
            false => (0.0, 0.25),
        };
        s.compareEnable = u32::from(self.compare == GL_COMPARE_REF_TO_TEXTURE);
        s.compareOp = compare(self.compare_op);
        s.borderColor = VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK;
        let mode = VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE;
        v12_0_rsrc::sampler(&sampler(&s, mode, conformant, None))
    }
}

pub(crate) struct Texture {
    pub name: u32,
    pub target: u32,
    pub store: Option<Arc<Store>>,
    pub immutable: bool,
    pub defined: u32,
    pub sampling: Sampling,
    pub levels: [u32; 2],
    pub swizzle: [u32; 4],
}

impl Texture {
    pub(crate) fn new(name: u32, target: u32) -> Self {
        Self {
            name,
            target,
            store: None,
            immutable: false,
            defined: 0,
            sampling: Sampling::new(target),
            levels: [0, 1000],
            swizzle: [GL_RED, GL_GREEN, GL_BLUE, GL_ALPHA],
        }
    }

    pub(crate) fn set(&mut self, name: u32, i: i32, f: f32) -> bool {
        match name {
            GL_TEXTURE_BASE_LEVEL => self.levels[0] = i as u32,
            GL_TEXTURE_MAX_LEVEL => self.levels[1] = i as u32,
            GL_TEXTURE_SWIZZLE_R => self.swizzle[0] = i as u32,
            GL_TEXTURE_SWIZZLE_G => self.swizzle[1] = i as u32,
            GL_TEXTURE_SWIZZLE_B => self.swizzle[2] = i as u32,
            GL_TEXTURE_SWIZZLE_A => self.swizzle[3] = i as u32,
            _ => return self.sampling.set(name, i, f),
        }
        true
    }

    pub(crate) fn shape(
        &mut self,
        gpu: &Arc<Gpu>,
        rec: &mut Recorder,
        fmt: &'static Fmt,
        level: u32,
        size: [u32; 3],
    ) -> Option<Arc<Store>> {
        let fits = |s: &Arc<Store>| s.fmt.gl == fmt.gl && level < s.levels && s.mip(level) == size;
        if let Some(s) = self.store.as_ref().filter(|s| fits(s)) {
            return Some(Arc::clone(s));
        }
        let volume = self.target == GL_TEXTURE_3D;
        let up = |n: u32| n << level;
        let base = [
            up(size[0]),
            up(size[1]),
            if volume { up(size[2]) } else { size[2] },
        ];
        let one = level == 0 && !self.sampling.mipmapped() && self.store.is_none();
        let levels = if one {
            1
        } else {
            whole_chain(self.target, base)
        };
        let made = Store::new(gpu, fmt, self.target, base, levels)?;
        let old = self.store.replace(Arc::clone(&made));
        let old = old.filter(|o| o.fmt.gl == fmt.gl);
        let was = core::mem::take(&mut self.defined);
        for l in (0..levels).filter(|&l| l != level && was >> l & 1 != 0) {
            let Some(old) = old.as_ref().filter(|o| l < o.levels) else {
                continue;
            };
            if old.mip(l) == made.mip(l) {
                self.defined |= 1 << l;
                Store::copy_level(rec, old, &made, l);
            }
        }
        Some(made)
    }

    pub(crate) fn words(&self, sampling: &Sampling) -> Option<[[u32; 8]; 2]> {
        let s = self.store.as_ref()?;
        if s.fmt.is_integer() && sampling.blends() {
            return None;
        }
        let Some(c) = &s.chroma else {
            let shown = self.swizzle.map(|c| s.fmt.swizzle.stored(c));
            return Some([self.view(s, sampling, shown)?, [0; 8]]);
        };
        let [r, g, zero, one] =
            [GL_RED, GL_GREEN, GL_ZERO, GL_ONE].map(|c| s.fmt.swizzle.stored(c));
        let [blueness, redness] = if c.red_first { [g, r] } else { [r, g] };
        Some([
            self.view(s, sampling, [r, zero, zero, one])?,
            self.view(&c.store, sampling, [zero, blueness, redness, zero])?,
        ])
    }

    fn view(
        &self,
        s: &Store,
        sampling: &Sampling,
        shown: [VkComponentSwizzle; 4],
    ) -> Option<[u32; 8]> {
        let [r, g, b, a] = shown;
        let base = self.levels[0].min(s.levels - 1);
        let last = match sampling.mipmapped() {
            true => self.levels[1].clamp(base, s.levels - 1),
            false => base,
        };
        let mut info: VkImageViewCreateInfo = zeroed();
        info.viewType = match self.target {
            GL_TEXTURE_CUBE_MAP => VK_IMAGE_VIEW_TYPE_CUBE,
            GL_TEXTURE_3D => VK_IMAGE_VIEW_TYPE_3D,
            GL_TEXTURE_2D_ARRAY => VK_IMAGE_VIEW_TYPE_2D_ARRAY,
            _ => VK_IMAGE_VIEW_TYPE_2D,
        };
        info.format = s.fmt.vk;
        info.components = VkComponentMapping { r, g, b, a };
        info.subresourceRange = VkImageSubresourceRange {
            aspectMask: match s.fmt.is_depth() {
                true => VK_IMAGE_ASPECT_DEPTH_BIT,
                false => VK_IMAGE_ASPECT_COLOR_BIT,
            },
            baseMipLevel: base,
            levelCount: last - base + 1,
            baseArrayLayer: 0,
            layerCount: VK_REMAINING_ARRAY_LAYERS,
        };
        image_view(&s.img, &info).ok().map(|v| v.sampled)
    }
}

pub(crate) fn face(target: u32) -> (u32, u32) {
    match target.wrapping_sub(GL_TEXTURE_CUBE_MAP_POSITIVE_X) {
        f @ 0..6 => (GL_TEXTURE_CUBE_MAP, f),
        _ => (target, 0),
    }
}

pub(crate) const TARGETS: [u32; 5] = [
    GL_TEXTURE_2D,
    GL_TEXTURE_CUBE_MAP,
    GL_TEXTURE_3D,
    GL_TEXTURE_2D_ARRAY,
    GL_TEXTURE_EXTERNAL_OES,
];

pub(crate) fn slot(target: u32) -> Option<usize> {
    TARGETS.iter().position(|&t| t == target)
}

#[derive(Clone, Default)]
pub(crate) struct Unit {
    pub bound: [Option<Ref<Texture>>; TARGETS.len()],
    pub sampler: Option<(u32, Ref<Sampling>)>,
}

pub(crate) struct Renderbuffer {
    pub name: u32,
    pub store: Option<Arc<Store>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{client, sized};
    use crate::gl_defs::{GL_BGRA_EXT, GL_RGB8, GL_RGBA, GL_RGBA8, GL_UNSIGNED_BYTE};

    #[test]
    fn a_row_length_and_skips_that_wrap_around_have_no_place() {
        let most = i32::MAX as usize;
        let rows = Rows {
            length: most,
            skip_rows: 536_870_911,
            skip_pixels: 536_870_912,
            ..Rows::default()
        };
        assert!(rows.place(16, [1, 2, 1]).is_none());
        let end = Rows::default().place(4, [3, 2, 1]).unwrap();
        assert_eq!(end.bytes, 24);
    }

    #[test]
    fn four_bytes_are_reordered_as_they_would_be_converted() {
        for (internal, format) in [
            (GL_RGB8, GL_BGRA_EXT),
            (GL_RGB8, GL_RGBA),
            (GL_RGBA8, GL_BGRA_EXT),
        ] {
            let (fmt, want) = (
                sized(internal).unwrap(),
                client(format, GL_UNSIGNED_BYTE).unwrap(),
            );
            let texel = [1, 2, 3, 4];
            let mut slow = [0; 4];
            let codec = |d| Codec::of(d).unwrap();
            let mut v = codec(fmt.desc()).decode(&texel);
            if fmt.swizzle == Swizzle::Opaque {
                v[3] = 1f32.to_bits();
            }
            codec(want).encode(v, &mut slow);
            assert_eq!(
                pack(fmt, want, texel.to_vec()),
                Some(slow.to_vec()),
                "{internal:#x} as {format:#x}"
            );
        }
    }
}
