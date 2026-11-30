use stel_vk_defs::{
    ComponentName, FORMATS, FormatDesc, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_TILING_LINEAR,
    VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_1D, VK_IMAGE_TYPE_2D, VK_IMAGE_TYPE_3D,
    VkBufferImageCopy, VkExtent3D, VkImageCopy, VkImageSubresourceLayers, VkImageType, VkOffset3D,
};

use crate::Verdict;
use crate::seed::Seed;
use crate::vk::{Buffer, Command, Gpu, Image, ImageDesc};

const EDGES: [u32; 19] = [
    1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 127, 129,
];
const MOST_TEXELS: u64 = 1 << 16;

pub(crate) fn colour(d: &FormatDesc) -> bool {
    let depth_or_stencil =
        |c: &&stel_vk_defs::Component| matches!(c.name, ComponentName::D | ComponentName::S);
    d.compressed.is_none()
        && d.chroma.is_none()
        && d.planes.is_empty()
        && d.block_extent == [1, 1, 1]
        && d.texels_per_block == 1
        && !d.components.iter().any(|c| depth_or_stencil(&c))
}

pub(crate) fn level_extent(d: &ImageDesc, level: u32) -> [u32; 3] {
    d.extent.map(|e| (e >> level).max(1))
}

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
            extent: level_extent(d, level),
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
        VkBufferImageCopy {
            bufferOffset: self.offset,
            bufferRowLength: self.row,
            bufferImageHeight: self.height,
            imageSubresource: layers(self.level, self.layer, self.layers),
            imageOffset: offset(self.at),
            imageExtent: extent(self.extent),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Pair {
    from: (u32, u32, [u32; 3]),
    to: (u32, u32, [u32; 3]),
    layers: u32,
    extent: [u32; 3],
}

fn layers(level: u32, layer: u32, count: u32) -> VkImageSubresourceLayers {
    VkImageSubresourceLayers {
        aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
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

pub(crate) struct Held {
    pub(crate) desc: ImageDesc,
    pub(crate) block: usize,
    pub(crate) levels: Vec<Vec<u8>>,
}

impl Held {
    pub(crate) fn new(desc: ImageDesc, block: usize) -> Held {
        let levels = (0..desc.levels)
            .map(|l| {
                let [w, h, d] = level_extent(&desc, l);
                vec![0; (w * h * d * desc.layers) as usize * block]
            })
            .collect();
        Held {
            desc,
            block,
            levels,
        }
    }

    pub(crate) fn at(&self, level: u32, layer: u32, [x, y, z]: [u32; 3]) -> usize {
        let [w, h, d] = level_extent(&self.desc, level);
        ((((layer * d + z) * h + y) * w + x) as usize) * self.block
    }
}

pub(crate) fn texels([w, h, d]: [u32; 3]) -> impl Iterator<Item = [u32; 3]> {
    (0..d).flat_map(move |z| (0..h).flat_map(move |y| (0..w).map(move |x| [x, y, z])))
}

struct World {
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
                        let at = i.at(p.from.0, p.from.1 + l, add(p.from.2, t));
                        moved.extend_from_slice(&i.levels[p.from.0 as usize][at..at + block]);
                    }
                }
                let mut chunks = moved.chunks(block);
                for l in 0..p.layers {
                    for t in texels(p.extent) {
                        let i = &mut self.images[to];
                        let at = i.at(p.to.0, p.to.1 + l, add(p.to.2, t));
                        let src = chunks.next().unwrap_or(&[]);
                        i.levels[p.to.0 as usize][at..at + block].copy_from_slice(src);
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
    let tiling = if s.below(4) == 0 {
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
    let chain = 32 - d.extent.iter().max().unwrap_or(&1).leading_zeros();
    d.levels = (s.edge(u64::from(chain)) as u32 + 1).min(most.levels.max(1));
    Ok(d)
}

fn draw_region(s: &mut Seed, d: &ImageDesc, block: usize) -> Region {
    let level = s.edge(u64::from(d.levels)) as u32;
    let size = level_extent(d, level);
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
    }
}

/// An image copy from `a` to `b` that fits both, and, within one image,
/// touches a level or layers apart from what it reads
/// (`VUID-vkCmdCopyImage-pRegions-00124`).
fn draw_pair(s: &mut Seed, a: &ImageDesc, b: &ImageDesc, same: bool) -> Option<Pair> {
    let (fl, tl) = (
        s.edge(u64::from(a.levels)) as u32,
        s.edge(u64::from(b.levels)) as u32,
    );
    let (fs, ts) = (level_extent(a, fl), level_extent(b, tl));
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
    Some(Pair {
        from: (fl, fa, from),
        to: (tl, ta, to),
        layers,
        extent,
    })
}

fn draw(s: &mut Seed, gpu: &Gpu) -> Result<World, String> {
    let colours: Vec<&FormatDesc> = FORMATS.iter().filter(|f| colour(f)).collect();
    let first = colours[s.below(colours.len() as u64) as usize];
    let kind = [
        VK_IMAGE_TYPE_1D,
        VK_IMAGE_TYPE_2D,
        VK_IMAGE_TYPE_2D,
        VK_IMAGE_TYPE_3D,
    ][s.below(4) as usize];
    let block = usize::from(first.block_size);
    let mut images = vec![Held::new(draw_image(s, gpu, first, kind)?, block)];
    if s.below(2) == 0 {
        let alike: Vec<&&FormatDesc> = colours
            .iter()
            .filter(|f| f.block_size == first.block_size)
            .collect();
        let second = alike[s.below(alike.len() as u64) as usize];
        images.push(Held::new(draw_image(s, gpu, second, kind)?, block));
    }
    let mut w = World {
        images,
        buffers: Vec::new(),
        ops: Vec::new(),
    };
    for k in 0..w.images.len() {
        for level in 0..w.images[k].desc.levels {
            let r = Region::whole(&w.images[k].desc, level);
            w.buffers.push(s.bytes(r.footprint(block)));
            w.ops.push(Op::ToImage {
                from: w.buffers.len() - 1,
                to: k,
                r,
            });
        }
    }
    for _ in 0..s.below(6) + 1 {
        let k = s.below(w.images.len() as u64) as usize;
        let d = w.images[k].desc;
        match s.below(3) {
            0 => {
                let r = draw_region(s, &d, block);
                let slack = s.edge(9) as usize;
                w.buffers.push(s.bytes(r.footprint(block) + slack));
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
                let to = s.below(w.images.len() as u64) as usize;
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
            w.buffers.push(vec![0; r.footprint(block)]);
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
    let mut s = Seed::new(seed);
    let mut w = match draw(&mut s, gpu) {
        Ok(w) => w,
        Err(why) => return Ok(Verdict::Skip(why)),
    };
    let mut images: Vec<Image> = Vec::new();
    for held in &w.images {
        let made = gpu
            .image(&held.desc)
            .map_err(|why| format!("{why}, making {:?}", held.desc));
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
        .map(|op| command(op, &images, &buffers))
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
    for (k, (i, held)) in images.iter().zip(&w.images).enumerate() {
        if let Some(wrong) = linear(gpu, *i, held) {
            return Ok(said(format!("image {k}'s memory: {wrong}")));
        }
    }
    Ok(Verdict::Pass)
}

fn told(w: &World, ops: &[Op]) -> String {
    let descs: Vec<String> = w.images.iter().map(|i| format!("{:?}", i.desc)).collect();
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
            let l = gpu.layout(i, level, layer);
            for t in texels(level_extent(&held.desc, level)) {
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

fn command(op: &Op, images: &[Image], buffers: &[Buffer]) -> Command {
    match *op {
        Op::ToImage { from, to, r } => Command::ToImage {
            from: buffers[from],
            to: images[to],
            regions: vec![r.vk()],
        },
        Op::ToBuffer { from, to, r } => Command::ToBuffer {
            from: images[from],
            to: buffers[to],
            regions: vec![r.vk()],
        },
        Op::Copy { from, to, p } => Command::CopyImage {
            from: images[from],
            to: images[to],
            regions: vec![VkImageCopy {
                srcSubresource: layers(p.from.0, p.from.1, p.layers),
                srcOffset: offset(p.from.2),
                dstSubresource: layers(p.to.0, p.to.1, p.layers),
                dstOffset: offset(p.to.2),
                extent: extent(p.extent),
            }],
        },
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
