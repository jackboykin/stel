use std::collections::HashSet;

use stel_vk_defs::{
    ComponentName, FORMATS, FormatDesc, NumericFormat, VK_IMAGE_ASPECT_COLOR_BIT,
    VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_PLANE_0_BIT, VK_IMAGE_ASPECT_PLANE_1_BIT,
    VK_IMAGE_ASPECT_PLANE_2_BIT, VK_IMAGE_ASPECT_STENCIL_BIT, VK_IMAGE_TILING_LINEAR,
    VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_1D, VK_IMAGE_TYPE_2D, VK_IMAGE_TYPE_3D,
    VkBufferImageCopy, VkExtent3D, VkFormat, VkImageAspectFlags, VkImageCopy,
    VkImageSubresourceLayers, VkImageTiling, VkImageType, VkOffset3D, format_desc,
};

use crate::seed::Seed;
use crate::vk::{Buffer, Command, Gpu, Image, ImageDesc};
use crate::{Listed, Verdict};

pub(crate) fn depth_or_stencil(d: &FormatDesc) -> bool {
    let named = |c: &stel_vk_defs::Component| matches!(c.name, ComponentName::D | ComponentName::S);
    d.components.iter().any(named)
}

pub(crate) fn colour(d: &FormatDesc) -> bool {
    d.compressed.is_none()
        && d.chroma.is_none()
        && d.planes.is_empty()
        && d.block_extent == [1, 1, 1]
        && d.texels_per_block == 1
        && !depth_or_stencil(d)
}

/// A compressed format of flat blocks, which copies move whole.
pub(crate) fn compressed(d: &FormatDesc) -> bool {
    d.compressed.is_some() && d.planes.is_empty() && d.block_extent[2] == 1
}

/// The texels a block of an image's format spans along x, y and z.
pub(crate) fn block_of(d: &ImageDesc) -> [u32; 3] {
    format_desc(d.format).map_or([1; 3], |f| f.block_extent.map(u32::from))
}

/// A plane of an image as copies see it: its aspect, the bytes an element
/// (a texel, or a compressed format's block) takes in a buffer, whether
/// those are a float in [0, 1], and the format and the divisors of the
/// image's extent it is addressed in (a multi-planar format's plane its
/// own, any other the image's).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane {
    pub(crate) aspect: VkImageAspectFlags,
    pub(crate) block: usize,
    pub(crate) unit_float: bool,
    pub(crate) format: VkFormat,
    pub(crate) divisor: [u32; 2],
}

pub(crate) fn planar(d: &FormatDesc) -> bool {
    !d.planes.is_empty()
}

/// The planes of an image of `f` that copies address one at a time: a
/// colour format's one, a depth format's depth and stencil
/// (`copies.adoc`, depth/stencil formats: 16-bit depth as two bytes,
/// 32-bit float depth as four, which must lie in [0, 1], and stencil as
/// one), or a multi-planar format's planes, each as the format it is
/// compatible with over its share of the extent (`formats.adoc`,
/// multi-planar formats).
pub(crate) fn planes(f: &FormatDesc) -> Result<Vec<Plane>, String> {
    let plane = |aspect, block, unit_float| Plane {
        aspect,
        block,
        unit_float,
        format: f.format,
        divisor: [1, 1],
    };
    if planar(f) {
        let aspects = [
            VK_IMAGE_ASPECT_PLANE_0_BIT,
            VK_IMAGE_ASPECT_PLANE_1_BIT,
            VK_IMAGE_ASPECT_PLANE_2_BIT,
        ];
        let one = |p: &stel_vk_defs::Plane| {
            let d = format_desc(p.compatible).ok_or(format!("{}: a plane of no format", f.name))?;
            Ok(Plane {
                aspect: aspects[usize::from(p.index)],
                block: usize::from(d.block_size),
                unit_float: false,
                format: p.compatible,
                divisor: [p.width_divisor, p.height_divisor].map(u32::from),
            })
        };
        return f.planes.iter().map(one).collect();
    }
    if !depth_or_stencil(f) {
        return Ok(vec![plane(
            VK_IMAGE_ASPECT_COLOR_BIT,
            usize::from(f.block_size),
            false,
        )]);
    }
    let one = |c: &stel_vk_defs::Component| match (c.name, c.bits) {
        (ComponentName::D, Some(16)) => Ok(plane(VK_IMAGE_ASPECT_DEPTH_BIT, 2, false)),
        (ComponentName::D, Some(32)) => Ok(plane(
            VK_IMAGE_ASPECT_DEPTH_BIT,
            4,
            c.numeric_format == NumericFormat::Sfloat,
        )),
        (ComponentName::S, Some(8)) => Ok(plane(VK_IMAGE_ASPECT_STENCIL_BIT, 1, false)),
        _ => Err(format!(
            "{}: a 24-bit depth plane reads back with bits undefined, not modeled",
            f.name
        )),
    };
    f.components.iter().map(one).collect()
}

pub(crate) fn level_extent(d: &ImageDesc, level: u32) -> [u32; 3] {
    d.extent.map(|e| (e >> level).max(1))
}

/// A level's elements: its texels, or the blocks that cover them.
pub(crate) fn level_blocks(d: &ImageDesc, level: u32) -> [u32; 3] {
    let (texels, block) = (level_extent(d, level), block_of(d));
    [0, 1, 2].map(|k| texels[k].div_ceil(block[k]))
}

/// Texels `extent` from `at` along an axis of a level `texels` long, in
/// elements of `block` texels: the last may be cut by the level's edge.
fn span(at: u32, extent: u32, block: u32, texels: u32) -> (u32, u32) {
    (at * block, ((at + extent) * block).min(texels) - at * block)
}

/// A region of a buffer and a level, counted in the image's elements; the
/// command names it in texels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Region {
    offset: u64,
    row: u32,
    height: u32,
    level: u32,
    layer: u32,
    layers: u32,
    at: [u32; 3],
    extent: [u32; 3],
    block: [u32; 3],
    texels: [u32; 3],
}

impl Region {
    pub(crate) fn whole(d: &ImageDesc, level: u32) -> Region {
        Region {
            offset: 0,
            row: 0,
            height: 0,
            level,
            layer: 0,
            layers: d.layers,
            at: [0; 3],
            extent: level_blocks(d, level),
            block: block_of(d),
            texels: level_extent(d, level),
        }
    }

    pub(crate) fn byte(&self, block: usize, l: u32, [x, y, z]: [u32; 3]) -> usize {
        let row = if self.row == 0 {
            self.extent[0]
        } else {
            self.row
        } as usize;
        let height = if self.height == 0 {
            self.extent[1]
        } else {
            self.height
        } as usize;
        let slice = (l * self.extent[2] + z) as usize;
        self.offset as usize + ((slice * height + y as usize) * row + x as usize) * block
    }

    pub(crate) fn footprint(&self, block: usize) -> usize {
        let last = self.extent.map(|e| e - 1);
        self.byte(block, self.layers - 1, last) + block
    }

    pub(crate) fn vk(&self) -> VkBufferImageCopy {
        self.of(VK_IMAGE_ASPECT_COLOR_BIT)
    }

    pub(crate) fn of(&self, aspect: VkImageAspectFlags) -> VkBufferImageCopy {
        let along =
            [0, 1, 2].map(|k| span(self.at[k], self.extent[k], self.block[k], self.texels[k]));
        VkBufferImageCopy {
            bufferOffset: self.offset,
            bufferRowLength: self.row * self.block[0],
            bufferImageHeight: self.height * self.block[1],
            imageSubresource: layers(self.level, self.layer, self.layers, aspect),
            imageOffset: offset(along.map(|a| a.0)),
            imageExtent: extent(along.map(|a| a.1)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct CopySide {
    level: u32,
    layer: u32,
    at: [u32; 3],
}

#[derive(Clone, Copy, Debug)]
struct Pair {
    from: CopySide,
    to: CopySide,
    layers: u32,
    extent: [u32; 3],
}

fn layers(
    level: u32,
    layer: u32,
    count: u32,
    aspect: VkImageAspectFlags,
) -> VkImageSubresourceLayers {
    VkImageSubresourceLayers {
        aspectMask: aspect,
        mipLevel: level,
        baseArrayLayer: layer,
        layerCount: count,
    }
}

fn offset([x, y, z]: [u32; 3]) -> VkOffset3D {
    VkOffset3D {
        x: x as i32,
        y: y as i32,
        z: z as i32,
    }
}

fn extent([width, height, depth]: [u32; 3]) -> VkExtent3D {
    VkExtent3D {
        width,
        height,
        depth,
    }
}

#[derive(Debug)]
enum Op {
    ToImage { from: usize, to: usize, r: Region },
    ToBuffer { from: usize, to: usize, r: Region },
    Copy { from: usize, to: usize, p: Pair },
}

/// What one plane of an image holds, level by level, and which image of
/// the case it is a plane of.
pub(crate) struct Held {
    pub(crate) desc: ImageDesc,
    pub(crate) block: usize,
    pub(crate) levels: Vec<Vec<u8>>,
    image: usize,
    plane: Plane,
}

impl Held {
    pub(crate) fn new(desc: ImageDesc, block: usize) -> Held {
        let colour = Plane {
            aspect: VK_IMAGE_ASPECT_COLOR_BIT,
            block,
            unit_float: false,
            format: desc.format,
            divisor: [1, 1],
        };
        Held::plane(desc, 0, colour)
    }

    pub(crate) fn plane(desc: ImageDesc, image: usize, plane: Plane) -> Held {
        let [w, h, d] = desc.extent;
        let [dx, dy] = plane.divisor;
        let desc = ImageDesc {
            format: plane.format,
            extent: [w.div_ceil(dx), h.div_ceil(dy), d],
            ..desc
        };
        let levels = (0..desc.levels)
            .map(|l| {
                let [w, h, d] = level_blocks(&desc, l);
                vec![0; (w * h * d * desc.layers) as usize * plane.block]
            })
            .collect();
        Held {
            desc,
            block: plane.block,
            levels,
            image,
            plane,
        }
    }

    pub(crate) fn at(&self, level: u32, layer: u32, [x, y, z]: [u32; 3]) -> usize {
        let [w, h, d] = level_blocks(&self.desc, level);
        ((((layer * d + z) * h + y) * w + x) as usize) * self.block
    }
}

pub(crate) fn texels([w, h, d]: [u32; 3]) -> impl Iterator<Item = [u32; 3]> {
    (0..d).flat_map(move |z| (0..h).flat_map(move |y| (0..w).map(move |x| [x, y, z])))
}

/// A case: the images it makes, each one's planes, the buffers' first
/// bytes, and the copies, which name planes.
struct World {
    descs: Vec<ImageDesc>,
    images: Vec<Held>,
    buffers: Vec<Vec<u8>>,
    ops: Vec<Op>,
}

impl World {
    fn apply(&mut self, op: &Op) {
        match *op {
            Op::ToImage { from, to, r } => {
                let block = self.images[to].block;
                for l in 0..r.layers {
                    for t in texels(r.extent) {
                        let b = r.byte(block, l, t);
                        let i = &mut self.images[to];
                        let at = i.at(r.level, r.layer + l, add(r.at, t));
                        let src = &self.buffers[from][b..b + block];
                        i.levels[r.level as usize][at..at + block].copy_from_slice(src);
                    }
                }
            }
            Op::ToBuffer { from, to, r } => {
                let i = &self.images[from];
                for l in 0..r.layers {
                    for t in texels(r.extent) {
                        let b = r.byte(i.block, l, t);
                        let at = i.at(r.level, r.layer + l, add(r.at, t));
                        let src = &i.levels[r.level as usize][at..at + i.block];
                        self.buffers[to][b..b + i.block].copy_from_slice(src);
                    }
                }
            }
            Op::Copy { from, to, p } => {
                let block = self.images[from].block;
                let mut moved = Vec::new();
                for l in 0..p.layers {
                    for t in texels(p.extent) {
                        let i = &self.images[from];
                        let at = i.at(p.from.level, p.from.layer + l, add(p.from.at, t));
                        moved.extend_from_slice(&i.levels[p.from.level as usize][at..at + block]);
                    }
                }
                let mut chunks = moved.chunks(block);
                for l in 0..p.layers {
                    for t in texels(p.extent) {
                        let i = &mut self.images[to];
                        let at = i.at(p.to.level, p.to.layer + l, add(p.to.at, t));
                        let src = chunks.next().unwrap_or(&[]);
                        i.levels[p.to.level as usize][at..at + block].copy_from_slice(src);
                    }
                }
            }
        }
    }
}

fn add(a: [u32; 3], b: [u32; 3]) -> [u32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// An image's shape before a device bounds it; `ALL` is as many as the
/// device allows.
#[derive(Clone, Copy)]
pub(crate) struct Shape {
    kind: VkImageType,
    tiling: VkImageTiling,
    extent: [u32; 3],
    levels: u32,
    layers: u32,
}

const ALL: u32 = u32::MAX;

const fn shape(
    kind: VkImageType,
    tiling: VkImageTiling,
    extent: [u32; 3],
    levels: u32,
    layers: u32,
) -> Shape {
    Shape {
        kind,
        tiling,
        extent,
        levels,
        layers,
    }
}

const D1: VkImageType = VK_IMAGE_TYPE_1D;
const D2: VkImageType = VK_IMAGE_TYPE_2D;
const D3: VkImageType = VK_IMAGE_TYPE_3D;
const OPTIMAL: VkImageTiling = VK_IMAGE_TILING_OPTIMAL;
const LINEAR: VkImageTiling = VK_IMAGE_TILING_LINEAR;

/// The shape every format is judged in: sides that cut a compressed
/// format's last blocks and part fill the copy shaders' 8 by 8 groups, a
/// chain of levels, and two layers.
pub(crate) const EACH: Shape = shape(D2, OPTIMAL, [21, 13, 1], ALL, 2);

pub(crate) const ONE: Shape = shape(D2, OPTIMAL, [1, 1, 1], 1, 1);

/// The widest and tallest level the device allows, whose last tile lies
/// furthest out; in the widest, a later plane begins furthest out too.
const WIDEST: Shape = shape(D2, OPTIMAL, [ALL, 1, 1], 1, 1);
const TALLEST: Shape = shape(D2, OPTIMAL, [1, ALL, 1], 1, 1);

/// The 64 KiB tile of the driver's 2d swizzle, in elements of `bytes`
/// (`core/src/gc/v12_0_surface.rs`): 2^16 / `bytes` of them, as square as
/// a power of two allows, wider than tall.
pub(crate) fn tile(bytes: u32) -> [u32; 2] {
    let n = bytes.max(1).ilog2();
    let w = 8 - n / 2;
    [1 << w, 1 << (w - n % 2)]
}

/// The shapes that cross what the driver's layout of elements of `bytes`,
/// each `span` texels, turns on (`layout` in `core/src/gc/v12_0_surface.rs`):
/// one texel; a chain wholly in the mip tail, and one whose top level is
/// just too wide for it, in layers; a level past a tile's edge both ways;
/// slices, which halve with the level; the widest and the tallest; linear
/// rows just past 256 bytes, the pitch a lone level is aligned to, and past
/// 128, the pitch of levels and layers; and 1d images, which are linear.
fn sweep(bytes: u32, span: [u32; 2]) -> Vec<Shape> {
    let t = tile(bytes);
    let [tw, th] = [0, 1].map(|k| t[k] * span[k]);
    let row = |past: u32| (past / bytes).max(1) * span[0] + 1;
    vec![
        ONE,
        shape(D2, OPTIMAL, [5, 3, 1], ALL, 2),
        shape(D2, OPTIMAL, [tw / 2 + 1, th / 4 + 1, 1], ALL, 3),
        shape(D2, OPTIMAL, [tw + 1, th + 1, 1], ALL, 1),
        shape(D3, OPTIMAL, [tw / 8 + 1, th / 8 + 1, 5], ALL, 1),
        WIDEST,
        TALLEST,
        shape(D2, LINEAR, [1, 1, 1], 1, 1),
        shape(D2, LINEAR, [row(256), 3, 1], 1, 1),
        shape(D2, LINEAR, [row(128), 3, 1], ALL, 2),
        shape(D2, LINEAR, [ALL, 1, 1], 1, 1),
        shape(D1, OPTIMAL, [row(128), 1, 1], ALL, 3),
        shape(D1, OPTIMAL, [ALL, 1, 1], 1, 1),
    ]
}

pub(crate) fn fit(gpu: &Gpu, f: &FormatDesc, s: &Shape) -> Result<ImageDesc, String> {
    let mut d = ImageDesc {
        format: f.format,
        kind: s.kind,
        tiling: s.tiling,
        extent: [1; 3],
        levels: 1,
        layers: 1,
    };
    let most = gpu.limits(&d)?;
    d.extent = [0, 1, 2].map(|k| s.extent[k].min(most.extent[k]).max(1));
    // A multi-planar image's extent is a whole number of its planes' texels
    // (`VUID-VkImageCreateInfo-format-04712`, `04713`).
    for p in f.planes {
        d.extent[0] = d.extent[0].next_multiple_of(p.width_divisor.into());
        d.extent[1] = d.extent[1].next_multiple_of(p.height_divisor.into());
    }
    let chain = 32 - d.extent.iter().max().unwrap_or(&1).leading_zeros();
    d.levels = s.levels.min(chain).min(most.levels).max(1);
    d.layers = s.layers.min(most.layers).max(1);
    Ok(d)
}

pub(crate) fn short(f: &FormatDesc) -> &'static str {
    f.name.strip_prefix("VK_FORMAT_").unwrap_or(f.name)
}

/// A case's name for an image: `R8_UNORM.optimal.2d.21x13x1.mip5.arr2`.
pub(crate) fn named(f: &FormatDesc, d: &ImageDesc) -> String {
    let tiling = match d.tiling {
        VK_IMAGE_TILING_LINEAR => "linear",
        _ => "optimal",
    };
    let dims = match d.kind {
        VK_IMAGE_TYPE_1D => "1d",
        VK_IMAGE_TYPE_2D => "2d",
        _ => "3d",
    };
    let [w, h, z] = d.extent;
    let (levels, layers) = (d.levels, d.layers);
    format!(
        "{}.{tiling}.{dims}.{w}x{h}x{z}.mip{levels}.arr{layers}",
        short(f)
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Swept {
    bytes: u8,
    block: [u8; 3],
    shape: usize,
}

/// The images of `f` a family judges: `EACH`, and for a colour or
/// compressed format each shape of its sweep that no earlier format with
/// alike elements was judged in. A depth or multi-planar format's planes
/// are laid out as colour formats of their elements are, so it takes only
/// `ONE` and `WIDEST`, where its planes meet.
pub(crate) fn shapes(
    gpu: &Gpu,
    f: &FormatDesc,
    swept: &mut HashSet<Swept>,
) -> Result<Vec<ImageDesc>, String> {
    planes(f)?;
    let each = fit(gpu, f, &EACH).map_err(|why| format!("{}: {why}", f.name))?;
    let mut all = vec![each];
    let mut take = |d: ImageDesc| {
        if !all.iter().any(|o| named(f, o) == named(f, &d)) {
            all.push(d);
        }
    };
    if !colour(f) && !compressed(f) {
        let meet = [ONE, WIDEST].iter().filter_map(|s| fit(gpu, f, s).ok());
        meet.for_each(&mut take);
        return Ok(all);
    }
    let (bytes, block) = (f.block_size, f.block_extent);
    let span = [0, 1].map(|k| u32::from(block[k]));
    for (shape, s) in sweep(bytes.into(), span).iter().enumerate() {
        let key = Swept {
            bytes,
            block,
            shape,
        };
        if swept.contains(&key) {
            continue;
        }
        if let Ok(d) = fit(gpu, f, s) {
            swept.insert(key);
            take(d);
        }
    }
    Ok(all)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Colour,
    Depth,
    Planar,
}

impl Kind {
    fn ours(self, f: &FormatDesc) -> bool {
        match self {
            Kind::Depth => depth_or_stencil(f),
            Kind::Colour => colour(f) || compressed(f),
            Kind::Planar => planar(f),
        }
    }
}

pub(crate) fn colour_cases(gpu: &Gpu) -> Listed {
    listed(gpu, Kind::Colour)
}

/// The same copies over depth and stencil formats, a plane at a time.
pub(crate) fn depth_cases(gpu: &Gpu) -> Listed {
    listed(gpu, Kind::Depth)
}

pub(crate) fn planar_cases(gpu: &Gpu) -> Listed {
    listed(gpu, Kind::Planar)
}

fn listed(gpu: &Gpu, kind: Kind) -> Listed {
    let mut l = Listed::default();
    let pool: Vec<&'static FormatDesc> = FORMATS.iter().filter(|f| kind.ours(f)).collect();
    let mut swept = HashSet::new();
    for (at, &f) in pool.iter().enumerate() {
        let shapes = match shapes(gpu, f, &mut swept) {
            Ok(s) => s,
            Err(why) => {
                l.unoffered(why);
                continue;
            }
        };
        for d in shapes {
            let after = pool[at + 1..].iter().chain(&pool[..at]).copied();
            let other = partner(gpu, kind, f, after, &d);
            let name = named(f, &d);
            let seed = crate::seed::hash(&name);
            l.case(name, move |gpu| {
                let made: Vec<_> = [(f, d)].into_iter().chain(other).collect();
                judge(gpu, seed, kind, &made)
            });
        }
    }
    l
}

/// The second image a case copies with, its sides cut to `EACH`'s so a
/// large image's partner costs little. For a colour format it is the next
/// the device offers with elements as large, so that across the table
/// compressed and plain formats copy to each other.
fn partner(
    gpu: &Gpu,
    kind: Kind,
    f: &'static FormatDesc,
    after: impl Iterator<Item = &'static FormatDesc>,
    d: &ImageDesc,
) -> Option<(&'static FormatDesc, ImageDesc)> {
    let last = f.planes.last().and_then(|p| format_desc(p.compatible));
    let candidates: Vec<&'static FormatDesc> = match kind {
        Kind::Depth => vec![f],
        Kind::Planar => last.into_iter().collect(),
        Kind::Colour => after.filter(|o| o.block_size == f.block_size).collect(),
    };
    let cut = [EACH.extent[0], EACH.extent[1], 5];
    let s = Shape {
        kind: d.kind,
        tiling: d.tiling,
        extent: [0, 1, 2].map(|k| d.extent[k].min(cut[k])),
        levels: ALL,
        layers: d.layers,
    };
    candidates
        .into_iter()
        .find_map(|o| Some((o, fit(gpu, o, &s).ok()?)))
}

/// A copy from level and layer `(fl, fa)` of `a` to `(tl, ta)` of `b`.
/// Along an axis where it would end in a block cut by the level's edge that
/// the other side's edge does not cut alike, it stops an element short
/// (`VUID-vkCmdCopyImage-srcOffset-01783` and on).
fn pair(a: &ImageDesc, (fl, fa): (u32, u32), b: &ImageDesc, (tl, ta): (u32, u32)) -> Option<Pair> {
    let (fs, ts) = (level_blocks(a, fl), level_blocks(b, tl));
    let from = fs.map(|e| e / 4);
    let to = ts.map(|e| e / 2);
    let mut extent = [0, 1, 2].map(|k| (fs[k] - from[k]).min(ts[k] - to[k]));
    let (ab, bb) = (block_of(a), block_of(b));
    let (at, bt) = (level_extent(a, fl), level_extent(b, tl));
    for k in 0..2 {
        loop {
            let read = span(from[k], extent[k], ab[k], at[k]).1;
            let written = span(to[k], extent[k], bb[k], bt[k]).1;
            let whole = read == extent[k] * ab[k] && written == extent[k] * bb[k];
            if whole || (ab == bb && read == written) {
                break;
            }
            if extent[k] == 1 {
                return None;
            }
            extent[k] -= 1;
        }
    }
    Some(Pair {
        from: CopySide {
            level: fl,
            layer: fa,
            at: from,
        },
        to: CopySide {
            level: tl,
            layer: ta,
            at: to,
        },
        layers: (a.layers - fa).min(b.layers - ta),
        extent,
    })
}

fn far(d: &ImageDesc, level: u32, offset: u64) -> Region {
    let n = level_blocks(d, level);
    let at = n.map(|e| e / 3);
    let extent = [0, 1, 2].map(|k| n[k] - at[k]);
    let layer = u32::from(d.layers > 1);
    Region {
        offset,
        row: extent[0] + 3,
        height: extent[1] + 1,
        level,
        layer,
        layers: d.layers - layer,
        at,
        extent,
        block: block_of(d),
        texels: level_extent(d, level),
    }
}

fn near(d: &ImageDesc, level: u32, offset: u64) -> Region {
    Region {
        offset,
        layers: 1,
        extent: level_blocks(d, level).map(|e| e.div_ceil(2)),
        ..Region::whole(d, level)
    }
}

/// `n` bytes of floats in [0, 1], drawn over their bit patterns, so zero,
/// one and the denormals come up among them.
fn units(s: &mut Seed, n: usize) -> Vec<u8> {
    let one = 1.0f32.to_bits();
    let words = (0..n.div_ceil(4)).map(|_| s.word() % (one + 1));
    words.flat_map(u32::to_le_bytes).take(n).collect()
}

/// Bytes a copy may carry into `plane`.
pub(crate) fn fill(s: &mut Seed, n: usize, plane: Plane) -> Vec<u8> {
    match plane.unit_float {
        true => units(s, n),
        false => s.bytes(n),
    }
}

fn plan(s: &mut Seed, kind: Kind, made: &[(&FormatDesc, ImageDesc)]) -> Result<World, String> {
    let mut w = World {
        descs: made.iter().map(|m| m.1).collect(),
        images: Vec::new(),
        buffers: Vec::new(),
        ops: Vec::new(),
    };
    for (k, (f, desc)) in made.iter().enumerate() {
        let each = planes(f)?.into_iter().map(|p| Held::plane(*desc, k, p));
        w.images.extend(each);
    }
    for k in 0..w.images.len() {
        for level in 0..w.images[k].desc.levels {
            let r = Region::whole(&w.images[k].desc, level);
            let plane = w.images[k].plane;
            w.buffers.push(fill(s, r.footprint(plane.block), plane));
            w.ops.push(Op::ToImage {
                from: w.buffers.len() - 1,
                to: k,
                r,
            });
        }
    }
    // Buffer offsets start mid-word; depth and stencil take a multiple of
    // four (`VUID-vkCmdCopyBufferToImage-srcImage-04053`).
    let (skew, start) = match kind {
        Kind::Depth => (4, 4),
        _ => (3, 1),
    };
    let first = (0..w.images.len()).filter(|&k| w.images[k].image == 0);
    for k in first.clone() {
        let (d, plane) = (w.images[k].desc, w.images[k].plane);
        let block = plane.block as u64;
        for level in 0..d.levels {
            let r = far(&d, level, skew * block);
            w.buffers.push(fill(s, r.footprint(plane.block), plane));
            w.ops.push(Op::ToImage {
                from: w.buffers.len() - 1,
                to: k,
                r,
            });
            for r in [r, near(&d, level, start * block)] {
                w.buffers.push(s.bytes(r.footprint(plane.block) + 3));
                w.ops.push(Op::ToBuffer {
                    from: k,
                    to: w.buffers.len() - 1,
                    r,
                });
            }
        }
    }
    for k in first {
        let (a, plane) = (w.images[k].desc, w.images[k].plane);
        let alike = |j: &usize| {
            let other = w.images[*j].plane;
            w.images[*j].image != 0
                && other.block == plane.block
                && (kind != Kind::Depth || other.aspect == plane.aspect)
        };
        for j in (0..w.images.len()).filter(alike) {
            let b = w.images[j].desc;
            let theirs = u32::from(b.layers > 1);
            for level in 0..a.levels {
                let other = (level.min(b.levels - 1), theirs);
                if let Some(p) = pair(&a, (level, 0), &b, other) {
                    w.ops.push(Op::Copy { from: k, to: j, p });
                }
                if let Some(p) = pair(&b, other, &a, (level, 0)) {
                    w.ops.push(Op::Copy { from: j, to: k, p });
                }
            }
        }
        let second = u32::from(a.layers > 1);
        for level in 1..a.levels {
            if let Some(p) = pair(&a, (level - 1, second), &a, (level, 0)) {
                w.ops.push(Op::Copy { from: k, to: k, p });
            }
        }
    }
    for k in 0..w.images.len() {
        for level in 0..w.images[k].desc.levels {
            let r = Region::whole(&w.images[k].desc, level);
            w.buffers.push(vec![0; r.footprint(w.images[k].block)]);
            w.ops.push(Op::ToBuffer {
                from: k,
                to: w.buffers.len() - 1,
                r,
            });
        }
    }
    Ok(w)
}

fn judge(
    gpu: &mut Gpu,
    seed: u64,
    kind: Kind,
    made: &[(&FormatDesc, ImageDesc)],
) -> Result<Verdict, String> {
    let mut w = plan(&mut Seed::new(seed), kind, made)?;
    let mut images: Vec<Image> = Vec::new();
    for desc in &w.descs {
        let made = gpu
            .image(desc)
            .map_err(|why| format!("{why}, making {desc:?}"));
        images.push(made?);
    }
    let mut buffers: Vec<Buffer> = Vec::new();
    for bytes in &w.buffers {
        let b = gpu.buffer(bytes.len())?;
        gpu.write(b, bytes);
        buffers.push(b);
    }
    let commands: Vec<Command> = w
        .ops
        .iter()
        .map(|op| command(op, &w.images, &images, &buffers))
        .collect();
    gpu.run(&commands)
        .map_err(|why| format!("{why}; {}", told(&w, &w.ops)))?;
    let ops = core::mem::take(&mut w.ops);
    for op in &ops {
        w.apply(op);
    }
    let said = |what: String| Verdict::Fail(format!("{what}; {}", told(&w, &ops)));
    for (k, (b, want)) in buffers.iter().zip(&w.buffers).enumerate() {
        let got = gpu.read(*b);
        if let Some(at) = got.iter().zip(want).position(|(g, w)| g != w) {
            let wrong = got.iter().zip(want).filter(|(g, w)| g != w).count();
            return Ok(said(format!(
                "buffer {k} of {} bytes: {wrong} wrong, the first at {at} ({:#04x}, not {:#04x})",
                b.bytes, got[at], want[at]
            )));
        }
    }
    for held in &w.images {
        if let Some(wrong) = linear(gpu, images[held.image], held) {
            return Ok(said(format!("image {}'s memory: {wrong}", held.image)));
        }
    }
    Ok(Verdict::Pass)
}

fn told(w: &World, ops: &[Op]) -> String {
    let descs: Vec<String> = w.descs.iter().map(|d| format!("{d:?}")).collect();
    format!("images {}; program {ops:?}", descs.join(", "))
}

fn linear(gpu: &Gpu, i: Image, held: &Held) -> Option<String> {
    if held.desc.tiling != VK_IMAGE_TILING_LINEAR {
        return None;
    }
    let memory = gpu.read_image(i)?;
    let block = held.block;
    for level in 0..held.desc.levels {
        for layer in 0..held.desc.layers {
            let l = gpu.layout(i, held.plane.aspect, level, layer);
            for t in texels(level_blocks(&held.desc, level)) {
                let [x, y, z] = t.map(u64::from);
                let m = (l.offset + z * l.depthPitch + y * l.rowPitch + x * block as u64) as usize;
                let at = held.at(level, layer, t);
                let want = &held.levels[level as usize][at..at + block];
                let got = memory.get(m..m + block);
                if got != Some(want) {
                    return Some(format!(
                        "level {level} layer {layer} texel {t:?} at byte {m}: {got:02x?}, not {want:02x?}"
                    ));
                }
            }
        }
    }
    None
}

fn command(op: &Op, planes: &[Held], images: &[Image], buffers: &[Buffer]) -> Command {
    let image = |k: usize| images[planes[k].image];
    let aspect = |k: usize| planes[k].plane.aspect;
    match *op {
        Op::ToImage { from, to, r } => Command::ToImage {
            from: buffers[from],
            to: image(to),
            regions: vec![r.of(aspect(to))],
        },
        Op::ToBuffer { from, to, r } => Command::ToBuffer {
            from: image(from),
            to: buffers[to],
            regions: vec![r.of(aspect(from))],
        },
        Op::Copy { from, to, p } => {
            let (a, b) = (&planes[from].desc, &planes[to].desc);
            let (ab, bb) = (block_of(a), block_of(b));
            let texels = level_extent(a, p.from.level);
            let src = [0, 1, 2].map(|k| span(p.from.at[k], p.extent[k], ab[k], texels[k]));
            let dst = [0, 1, 2].map(|k| p.to.at[k] * bb[k]);
            Command::CopyImage {
                from: image(from),
                to: image(to),
                regions: vec![VkImageCopy {
                    srcSubresource: layers(p.from.level, p.from.layer, p.layers, aspect(from)),
                    srcOffset: offset(src.map(|a| a.0)),
                    dstSubresource: layers(p.to.level, p.to.layer, p.layers, aspect(to)),
                    dstOffset: offset(dst),
                    extent: extent(src.map(|a| a.1)),
                }],
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_addresses_its_buffer_as_the_chapter_says() {
        let r = Region {
            offset: 8,
            row: 5,
            height: 3,
            level: 0,
            layer: 0,
            layers: 2,
            at: [0; 3],
            extent: [4, 2, 1],
            block: [1; 3],
            texels: [4, 2, 1],
        };
        assert_eq!(r.byte(4, 0, [0, 0, 0]), 8);
        assert_eq!(r.byte(4, 0, [3, 1, 0]), 8 + (5 + 3) * 4);
        assert_eq!(r.byte(4, 1, [0, 0, 0]), 8 + 15 * 4);
        assert_eq!(r.footprint(4), 8 + (15 + 5 + 3) * 4 + 4);
    }

    #[test]
    fn colour_formats_are_plain_blocks() {
        let n = FORMATS.iter().filter(|f| colour(f)).count();
        assert!(n > 100, "only {n} colour formats");
        assert!(
            FORMATS
                .iter()
                .filter(|f| colour(f))
                .all(|f| f.block_size > 0)
        );
    }
}
