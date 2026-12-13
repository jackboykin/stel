use stel_vk_defs::{
    ComponentName, FORMATS, FormatDesc, NumericFormat, VK_IMAGE_ASPECT_COLOR_BIT,
    VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_PLANE_0_BIT, VK_IMAGE_ASPECT_PLANE_1_BIT,
    VK_IMAGE_ASPECT_PLANE_2_BIT, VK_IMAGE_ASPECT_STENCIL_BIT, VK_IMAGE_TILING_LINEAR,
    VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_1D, VK_IMAGE_TYPE_2D, VK_IMAGE_TYPE_3D,
    VkBufferImageCopy, VkExtent3D, VkFormat, VkImageAspectFlags, VkImageCopy,
    VkImageSubresourceLayers, VkImageType, VkOffset3D, format_desc,
};

use crate::Verdict;
use crate::seed::Seed;
use crate::vk::{Buffer, Command, Gpu, Image, ImageDesc};

/// Sides about powers of two, and 12 and 100, whose levels end mid-block
/// where the blocks of the level above, halved, would not.
const EDGES: [u32; 21] = [
    1, 2, 3, 4, 5, 7, 8, 9, 12, 15, 16, 17, 31, 32, 33, 63, 64, 65, 100, 127, 129,
];
const MOST_TEXELS: u64 = 1 << 16;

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

pub(crate) fn draw_image(
    s: &mut Seed,
    gpu: &Gpu,
    f: &FormatDesc,
    kind: VkImageType,
) -> Result<ImageDesc, String> {
    let tiling = if s.below(4) == 0 && !compressed(f) {
        VK_IMAGE_TILING_LINEAR
    } else {
        VK_IMAGE_TILING_OPTIMAL
    };
    let mut d = ImageDesc {
        format: f.format,
        kind,
        tiling,
        extent: [1; 3],
        levels: 1,
        layers: 1,
    };
    let most = gpu.limits(&d).map_err(|why| format!("{}: {why}", f.name))?;
    let dims = match kind {
        VK_IMAGE_TYPE_1D => 1,
        VK_IMAGE_TYPE_2D => 2,
        _ => 3,
    };
    for k in 0..dims {
        let fit: Vec<u32> = EDGES
            .iter()
            .copied()
            .filter(|&e| e <= most.extent[k])
            .collect();
        d.extent[k] = fit[s.below(fit.len() as u64) as usize];
    }
    if kind != VK_IMAGE_TYPE_3D {
        d.layers = (s.edge(6) as u32 + 1).min(most.layers.max(1));
    }
    while u64::from(d.extent.iter().product::<u32>()) * u64::from(d.layers) > MOST_TEXELS {
        let big = (0..3).max_by_key(|&k| d.extent[k]).unwrap_or(0);
        d.extent[big] = d.extent[big].div_ceil(2);
    }
    // A multi-planar image's extent is a whole number of its planes' texels
    // (`VUID-VkImageCreateInfo-format-04712`, `04713`).
    for p in f.planes {
        d.extent[0] = d.extent[0].next_multiple_of(p.width_divisor.into());
        d.extent[1] = d.extent[1].next_multiple_of(p.height_divisor.into());
    }
    let chain = 32 - d.extent.iter().max().unwrap_or(&1).leading_zeros();
    d.levels = (s.edge(u64::from(chain)) as u32 + 1).min(most.levels.max(1));
    Ok(d)
}

fn draw_region(s: &mut Seed, d: &ImageDesc, block: usize) -> Region {
    let level = s.edge(u64::from(d.levels)) as u32;
    let size = level_blocks(d, level);
    let layer = s.edge(u64::from(d.layers)) as u32;
    let layers = s.edge(u64::from(d.layers - layer)) as u32 + 1;
    let at = size.map(|e| s.edge(u64::from(e)) as u32);
    let extent = [0, 1, 2].map(|k| s.edge(u64::from(size[k] - at[k])) as u32 + 1);
    let row = if s.below(2) == 0 {
        0
    } else {
        extent[0] + s.edge(9) as u32
    };
    let height = if s.below(2) == 0 {
        0
    } else {
        extent[1] + s.edge(5) as u32
    };
    let offset = s.edge(65) * block as u64;
    Region {
        offset,
        row,
        height,
        level,
        layer,
        layers,
        at,
        extent,
        block: block_of(d),
        texels: level_extent(d, level),
    }
}

/// An image copy from `a` to `b` that fits both, and, within one image,
/// touches a level or layers apart from what it reads
/// (`VUID-vkCmdCopyImage-pRegions-00124`). It moves elements; the extent
/// it is given in, the source's texels, must name the same ones in the
/// destination: a block cut by a level's edge is copied only to the edge
/// of a level of the same block.
fn draw_pair(s: &mut Seed, a: &ImageDesc, b: &ImageDesc, same: bool) -> Option<Pair> {
    let (fl, tl) = (
        s.edge(u64::from(a.levels)) as u32,
        s.edge(u64::from(b.levels)) as u32,
    );
    let (fs, ts) = (level_blocks(a, fl), level_blocks(b, tl));
    let fa = s.edge(u64::from(a.layers)) as u32;
    let ta = s.edge(u64::from(b.layers)) as u32;
    let layers = s.edge(u64::from((a.layers - fa).min(b.layers - ta))) as u32 + 1;
    if same && fl == tl && fa < ta + layers && ta < fa + layers {
        return None;
    }
    let from = fs.map(|e| s.edge(u64::from(e)) as u32);
    let to = ts.map(|e| s.edge(u64::from(e)) as u32);
    let extent =
        [0, 1, 2].map(|k| s.edge(u64::from((fs[k] - from[k]).min(ts[k] - to[k]))) as u32 + 1);
    let (ab, bb) = (block_of(a), block_of(b));
    let (at, bt) = (level_extent(a, fl), level_extent(b, tl));
    for k in 0..2 {
        let read = span(from[k], extent[k], ab[k], at[k]).1;
        let written = span(to[k], extent[k], bb[k], bt[k]).1;
        let whole = read == extent[k] * ab[k] && written == extent[k] * bb[k];
        if !whole && (ab != bb || read != written) {
            return None;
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
        layers,
        extent,
    })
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Colour,
    Depth,
    Planar,
}

fn draw(s: &mut Seed, gpu: &Gpu, kind: Kind) -> Result<World, String> {
    let ours = |f: &&FormatDesc| match kind {
        Kind::Depth => depth_or_stencil(f),
        Kind::Colour => colour(f) || compressed(f),
        Kind::Planar => planar(f),
    };
    let pool: Vec<&FormatDesc> = FORMATS.iter().filter(ours).collect();
    let first = pool[s.below(pool.len() as u64) as usize];
    // A compressed image is tiled, so never 1d.
    let kinds = [
        VK_IMAGE_TYPE_2D,
        VK_IMAGE_TYPE_2D,
        VK_IMAGE_TYPE_3D,
        VK_IMAGE_TYPE_1D,
    ];
    let kinds = match (kind, compressed(first)) {
        (Kind::Planar, _) => &kinds[..1],
        (_, true) => &kinds[..3],
        _ => &kinds[..],
    };
    let shape = kinds[s.below(kinds.len() as u64) as usize];
    let mut made = vec![(first, draw_image(s, gpu, first, shape)?)];
    if s.below(2) == 0 {
        let sizes = planes(first)?.iter().map(|p| p.block).collect::<Vec<_>>();
        let reach = |f: &&FormatDesc| match kind {
            Kind::Depth => f.format == first.format,
            Kind::Colour => {
                ours(f)
                    && f.block_size == first.block_size
                    && (shape != VK_IMAGE_TYPE_1D || colour(f))
            }
            Kind::Planar => planar(f) || (colour(f) && sizes.contains(&usize::from(f.block_size))),
        };
        let alike: Vec<&FormatDesc> = FORMATS.iter().filter(reach).collect();
        let second = alike[s.below(alike.len() as u64) as usize];
        made.push((second, draw_image(s, gpu, second, shape)?));
    }
    let mut w = World {
        descs: made.iter().map(|m| m.1).collect(),
        images: Vec::new(),
        buffers: Vec::new(),
        ops: Vec::new(),
    };
    for (k, (f, desc)) in made.into_iter().enumerate() {
        let each = planes(f)?.into_iter().map(|p| Held::plane(desc, k, p));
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
    for _ in 0..s.below(6) + 1 {
        let k = s.below(w.images.len() as u64) as usize;
        let (d, plane) = (w.images[k].desc, w.images[k].plane);
        let block = plane.block;
        match s.below(3) {
            0 => {
                let r = draw_region(s, &d, block);
                let slack = s.edge(9) as usize;
                w.buffers.push(fill(s, r.footprint(block) + slack, plane));
                w.ops.push(Op::ToImage {
                    from: w.buffers.len() - 1,
                    to: k,
                    r,
                });
            }
            1 => {
                let r = draw_region(s, &d, block);
                let slack = s.edge(9) as usize;
                w.buffers.push(s.bytes(r.footprint(block) + slack));
                w.ops.push(Op::ToBuffer {
                    from: k,
                    to: w.buffers.len() - 1,
                    r,
                });
            }
            _ => {
                let fits = |j: &usize| {
                    let other = w.images[*j].plane;
                    other.block == plane.block
                        && (kind != Kind::Depth || other.aspect == plane.aspect)
                };
                let alike: Vec<usize> = (0..w.images.len()).filter(fits).collect();
                let to = alike[s.below(alike.len() as u64) as usize];
                let p = draw_pair(s, &d, &w.images[to].desc, to == k);
                if let Some(p) = p {
                    w.ops.push(Op::Copy { from: k, to, p });
                }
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

pub(crate) fn case(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
    judge(gpu, seed, Kind::Colour)
}

/// The same copies over depth and stencil formats, a plane at a time.
pub(crate) fn depth(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
    judge(gpu, seed, Kind::Depth)
}

pub(crate) fn planar_case(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
    judge(gpu, seed, Kind::Planar)
}

fn judge(gpu: &mut Gpu, seed: u64, kind: Kind) -> Result<Verdict, String> {
    let mut s = Seed::new(seed);
    let mut w = match draw(&mut s, gpu, kind) {
        Ok(w) => w,
        Err(why) => return Ok(Verdict::Skip(why)),
    };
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
