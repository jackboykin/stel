//! each set and push block is built as `vk/src/internal.rs` builds it, and
//! every texel and byte afterwards is checked against what the Vulkan spec
//! says the command leaves (copies chapter: buffer and image addressing,
//! `vkCmdCopyImage`, `vkCmdBlitImage`; textures chapter for filtering).

use stel_compiler::{
    BindingDesc, BindingKind, ComputeShader, PipelineLayoutDesc, SetLayoutDesc, WaveSize,
    compile_compute,
};
use stel_core::gc::v12_0_rsrc::{ImageView, Sampler, Swizzle, border_swizzle};
use stel_core::gc::v12_0_surface::Tiling;
use stel_core::gc::{v12_0_regs as r, v12_0_rsrc_defs as d};
use stel_sim::{Buffer, Dispatch, Image, Output, run_compute};

#[derive(Clone, Copy)]
struct Format {
    img: u32,
    bpe: usize,
    swizzle: [Swizzle; 4],
}

const RGBA8_UNORM: Format = Format {
    img: d::GFX11_FORMAT_8_8_8_8_UNORM,
    bpe: 4,
    swizzle: [0, 1, 2, 3],
};
const RGBA32_FLOAT: Format = Format {
    img: d::GFX11_FORMAT_32_32_32_32_FLOAT,
    bpe: 16,
    swizzle: [0, 1, 2, 3],
};

fn raw(bpe: usize) -> Format {
    let (img, swizzle) = match bpe {
        1 => (d::GFX11_FORMAT_8_UINT, [0, 4, 4, 5]),
        2 => (d::GFX11_FORMAT_16_UINT, [0, 4, 4, 5]),
        4 => (d::GFX11_FORMAT_32_UINT, [0, 4, 4, 5]),
        8 => (d::GFX11_FORMAT_32_32_UINT, [0, 1, 4, 5]),
        _ => (d::GFX11_FORMAT_32_32_32_32_UINT, [0, 1, 2, 3]),
    };
    Format { img, bpe, swizzle }
}

/// Bytes no two neighbours of which agree.
fn pattern(n: usize, seed: u32) -> Vec<u8> {
    (0..n as u32)
        .map(|i| (i.wrapping_add(seed << 16).wrapping_mul(0x9e37_79b1) >> 24) as u8)
        .collect()
}

struct Img {
    f: Format,
    w: u32,
    h: u32,
    layers: u32,
    texels: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Coord {
    x: u32,
    y: u32,
    layer: u32,
}

impl Img {
    fn new(f: Format, w: u32, h: u32, layers: u32, seed: u32) -> Img {
        let texels = pattern((w * h * layers) as usize * f.bpe, seed);
        Img {
            f,
            w,
            h,
            layers,
            texels,
        }
    }

    fn at(&self, x: u32, y: u32, l: u32) -> usize {
        ((l * self.h + y) * self.w + x) as usize * self.f.bpe
    }

    fn texel(&self, x: u32, y: u32, l: u32) -> &[u8] {
        &self.texels[self.at(x, y, l)..][..self.f.bpe]
    }

    fn each(&self) -> impl Iterator<Item = Coord> + use<> {
        let (w, h) = (self.w, self.h);
        (0..self.layers).flat_map(move |layer| {
            (0..h).flat_map(move |y| (0..w).map(move |x| Coord { x, y, layer }))
        })
    }

    fn bind(&self, binding: u32, sampler: Option<Sampler>) -> Image {
        let dim = if self.layers > 1 {
            r::SQ_RSRC_IMG_2D_ARRAY
        } else {
            r::SQ_RSRC_IMG_2D
        };
        self.bind_as(binding, dim, sampler)
    }

    fn bind_as(&self, binding: u32, dim: u32, sampler: Option<Sampler>) -> Image {
        let view = ImageView {
            va: 0,
            tiling: Tiling::Swizzle64K2d,
            format: self.f.img,
            swizzle: self.f.swizzle,
            border_swizzle: border_swizzle(self.f.swizzle),
            dim,
            width: self.w,
            height: self.h,
            samples: 1,
            levels: 1,
            base_level: 0,
            last_level: 0,
            base_layer: 0,
            last_layer: self.layers - 1,
            uav3d: dim == r::SQ_RSRC_IMG_3D,
            no_edge_clamp: false,
            pitch: None,
        };
        Image {
            set: 0,
            binding,
            element: 0,
            view,
            sampler,
            texels: self.texels.clone(),
        }
    }
}

fn shader(name: &str) -> ComputeShader {
    let path = format!("{}/../vk/shaders/{name}.spv", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    let binding = |binding, kind| BindingDesc {
        binding,
        kind,
        count: 1,
    };
    let (bindings, push_bytes) = match name {
        "blit" => (
            vec![
                binding(0, BindingKind::CombinedImageSampler),
                binding(1, BindingKind::SingleSlot),
            ],
            60,
        ),
        "fill" => (vec![binding(0, BindingKind::SingleSlot)], 28),
        "copy_itob_words" => (
            vec![
                binding(0, BindingKind::SingleSlot),
                binding(1, BindingKind::SingleSlot),
            ],
            44,
        ),
        "resolve_float" => (
            vec![
                binding(0, BindingKind::SingleSlot),
                binding(1, BindingKind::SingleSlot),
            ],
            40,
        ),
        "resolve_raw" => (
            vec![
                binding(0, BindingKind::SingleSlot),
                binding(1, BindingKind::SingleSlot),
            ],
            32,
        ),
        _ => (
            vec![
                binding(0, BindingKind::SingleSlot),
                binding(1, BindingKind::SingleSlot),
            ],
            if name == "copy_itoi" { 32 } else { 36 },
        ),
    };
    let layout = PipelineLayoutDesc {
        sets: vec![SetLayoutDesc { bindings }],
        push_bytes,
    };
    compile_compute(&words, "main", &Default::default(), &layout, WaveSize::W32)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn dispatch(
    name: &str,
    push: Vec<u32>,
    extent: [u32; 3],
    buffers: Vec<Buffer>,
    images: Vec<Image>,
) -> Output {
    let d = Dispatch {
        groups: [extent[0].div_ceil(8), extent[1].div_ceil(8), extent[2]],
        buffers,
        images,
        push,
        max_steps: 1 << 16,
    };
    let out = run_compute(&shader(name), &d).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(out.undefined.is_empty(), "{name}: {:?}", out.undefined);
    out
}

/// A `VkBufferImageCopy`: buffer offset, `bufferRowLength`,
/// `bufferImageHeight`, the image offset and extent, the first layer and
/// the layer count.
struct Region {
    offset: usize,
    row: u32,
    rows: u32,
    at: (u32, u32),
    extent: (u32, u32),
    base: u32,
    layers: u32,
}

impl Region {
    /// The spec's texelOffset of texel (x, y) of layer l, each counted
    /// from the region's first.
    fn texel_offset(&self, bpe: usize, x: u32, y: u32, l: u32) -> usize {
        let row = self.row.max(self.extent.0) as usize * bpe;
        let slice = self.rows.max(self.extent.1) as usize * row;
        self.offset + x as usize * bpe + y as usize * row + l as usize * slice
    }

    fn end(&self, bpe: usize) -> usize {
        self.texel_offset(bpe, self.extent.0, self.extent.1 - 1, self.layers - 1)
    }

    fn inside(&self, x: u32, y: u32, l: u32) -> Option<Coord> {
        let (rx, ry) = (x.checked_sub(self.at.0)?, y.checked_sub(self.at.1)?);
        let rl = l.checked_sub(self.base)?;
        (rx < self.extent.0 && ry < self.extent.1 && rl < self.layers).then_some(Coord {
            x: rx,
            y: ry,
            layer: rl,
        })
    }

    /// `buffer_image`: the image in binding 0, the buffer from the word
    /// holding the offset in binding 1, the rest of the offset pushed.
    fn run(&self, name: &str, img: &Img, buf: &[u8]) -> Output {
        let image = img.bind(0, None);
        let buffer = Buffer {
            set: 0,
            binding: 1,
            element: 0,
            data: buf[self.offset & !3..].to_vec(),
        };
        let push = vec![
            self.at.0,
            self.at.1,
            self.extent.0,
            self.extent.1,
            self.row,
            self.rows,
            (self.offset & 3) as u32,
            img.f.bpe as u32,
            self.base,
        ];
        if name != "copy_itob_words" {
            let extent = [self.extent.0, self.extent.1, self.layers];
            return dispatch(name, push, extent, vec![buffer], vec![image]);
        }
        let words = ((self.offset & 3) + self.end(img.f.bpe) - self.offset).div_ceil(4) as u32;
        let mut push = push;
        push.extend([self.layers, words]);
        let extent = [words.min(512), words.div_ceil(512), 1];
        dispatch(name, push, extent, vec![buffer], vec![image])
    }
}

#[test]
fn buffer_to_image_writes_the_region_and_nothing_else() {
    for bpe in [1, 2, 4, 8, 16] {
        let img = Img::new(raw(bpe), 7, 5, 3, 1);
        let reg = Region {
            offset: 3 * bpe,
            row: 6,
            rows: 4,
            at: (2, 1),
            extent: (4, 3),
            base: 1,
            layers: 2,
        };
        let buf = pattern(reg.end(bpe) + 5, 2);
        let out = reg.run("copy_btoi", &img, &buf);
        let got = &out.images[0];
        for Coord { x, y, layer: l } in img.each() {
            let want = match reg.inside(x, y, l) {
                Some(r) => &buf[reg.texel_offset(bpe, r.x, r.y, r.layer)..][..bpe],
                None => img.texel(x, y, l),
            };
            let at = img.at(x, y, l);
            assert_eq!(
                &got[at..at + bpe],
                want,
                "bpe {bpe} texel ({x}, {y}) layer {l}"
            );
        }
    }
}

#[test]
fn image_to_buffer_writes_each_texel_and_leaves_the_gaps() {
    for bpe in [4, 8, 16] {
        let img = Img::new(raw(bpe), 6, 5, 3, 3);
        let reg = Region {
            offset: 2 * bpe,
            row: 7,
            rows: 5,
            at: (1, 2),
            extent: (4, 3),
            base: 1,
            layers: 2,
        };
        let mut want = vec![0xee; reg.end(bpe) + 12];
        let out = reg.run("copy_itob", &img, &want);
        for Coord { x, y, layer: l } in img.each() {
            if let Some(r) = reg.inside(x, y, l) {
                let at = reg.texel_offset(bpe, r.x, r.y, r.layer);
                want[at..at + bpe].copy_from_slice(img.texel(x, y, l));
            }
        }
        assert_eq!(out.buffers[0], want[reg.offset & !3..], "bpe {bpe}");
    }
}

#[test]
fn narrow_texels_read_back_word_by_word() {
    #[derive(Clone, Copy)]
    struct NarrowCase {
        bpe: usize,
        row: u32,
        rows: u32,
    }
    let cases = [
        NarrowCase {
            bpe: 1,
            row: 5,
            rows: 3,
        },
        NarrowCase {
            bpe: 1,
            row: 7,
            rows: 4,
        },
        NarrowCase {
            bpe: 2,
            row: 5,
            rows: 3,
        },
        NarrowCase {
            bpe: 2,
            row: 6,
            rows: 5,
        },
    ];
    for NarrowCase { bpe, row, rows } in cases {
        let img = Img::new(raw(bpe), 6, 5, 3, 12);
        let reg = Region {
            offset: 3 * bpe,
            row,
            rows,
            at: (1, 1),
            extent: (5, 3),
            base: 1,
            layers: 2,
        };
        let mut want = pattern(reg.end(bpe) + 9, 13);
        let out = reg.run("copy_itob_words", &img, &want);
        for Coord { x, y, layer: l } in img.each() {
            if let Some(r) = reg.inside(x, y, l) {
                let at = reg.texel_offset(bpe, r.x, r.y, r.layer);
                want[at..at + bpe].copy_from_slice(img.texel(x, y, l));
            }
        }
        assert_eq!(
            out.buffers[0],
            want[reg.offset & !3..],
            "bpe {bpe} row {row}"
        );
    }
}

#[test]
fn image_to_image_moves_the_region_between_offsets_and_layers() {
    for bpe in [1, 2, 4, 8, 16] {
        let src = Img::new(raw(bpe), 6, 5, 3, 4);
        let dst = Img::new(raw(bpe), 7, 6, 2, 5);
        let from = (2, 1);
        let to = (1, 3);
        let (w, h) = (3, 2);
        let layers = 2;
        let push = vec![from.0, from.1, to.0, to.1, w, h, 1, 0];
        let images = vec![src.bind(0, None), dst.bind(1, None)];
        let out = dispatch("copy_itoi", push, [w, h, layers], vec![], images);
        let got = &out.images[1];
        for Coord { x, y, layer: l } in dst.each() {
            let (rx, ry) = (x.wrapping_sub(to.0), y.wrapping_sub(to.1));
            let want = if rx < w && ry < h {
                src.texel(from.0 + rx, from.1 + ry, 1 + l)
            } else {
                dst.texel(x, y, l)
            };
            let at = dst.at(x, y, l);
            assert_eq!(
                &got[at..at + bpe],
                want,
                "bpe {bpe} texel ({x}, {y}) layer {l}"
            );
        }
    }
}

#[test]
fn a_fill_stores_its_texel_to_the_layers_asked() {
    for bpe in [1, 2, 4, 8, 16] {
        for dim in [r::SQ_RSRC_IMG_2D_ARRAY, r::SQ_RSRC_IMG_3D] {
            let img = Img::new(raw(bpe), 9, 5, 4, 11);
            let texel = [0x8765_4321, 0x0fed_cba9, 0x1357_9bdf, 0x2468_ace0];
            let (first, layers) = (1, 2);
            let mut push = texel.to_vec();
            push.extend([img.w, img.h, first]);
            let out = dispatch(
                "fill",
                push,
                [img.w, img.h, layers],
                vec![],
                vec![img.bind_as(0, dim, None)],
            );
            let bytes: Vec<u8> = texel.iter().flat_map(|w| w.to_le_bytes()).collect();
            for Coord { x, y, layer: l } in img.each() {
                let want = match l.checked_sub(first) {
                    Some(k) if k < layers => &bytes[..bpe],
                    _ => img.texel(x, y, l),
                };
                let at = img.at(x, y, l);
                assert_eq!(
                    &out.images[0][at..at + bpe],
                    want,
                    "bpe {bpe} dim {dim} ({x}, {y}) layer {l}"
                );
            }
        }
    }
}

#[derive(Clone, Copy)]
struct BlitAxis {
    start: i32,
    count: u32,
    origin: f32,
    scale: f32,
}

/// `blit_axis` in `internal.rs`: the destination's first texel and count,
/// the source point of its first corner, and the source texels one
/// destination texel spans, a backwards destination turned forwards.
fn blit_axis(dst: (i32, i32), src: (i32, i32)) -> BlitAxis {
    let (dst, src) = if dst.1 < dst.0 {
        ((dst.1, dst.0), (src.1, src.0))
    } else {
        (dst, src)
    };
    let count = dst.1.abs_diff(dst.0);
    let scale = (src.1 - src.0) as f32 / count.max(1) as f32;
    BlitAxis {
        start: dst.0,
        count,
        origin: src.0 as f32,
        scale,
    }
}

/// The sampler `cmd_blit_image` builds (`view::sampler` with a card
/// whose own truncation is not conformant): clamped to the edge, nearest
/// mip, coordinates truncated only when nearest.
fn blit_sampler(linear: bool) -> Sampler {
    let filter = if linear {
        r::SQ_TEX_XY_FILTER_BILINEAR
    } else {
        r::SQ_TEX_XY_FILTER_POINT
    };
    Sampler {
        clamp: [r::SQ_TEX_CLAMP_LAST_TEXEL; 3],
        max_aniso_ratio: 0,
        depth_compare: r::SQ_TEX_DEPTH_COMPARE_NEVER,
        unnormalized: false,
        cube_wrap: true,
        trunc_coord: !linear,
        filter_mode: r::SQ_IMG_FILTER_MODE_BLEND,
        mag_filter: filter,
        min_filter: filter,
        mip_filter: r::SQ_TEX_MIP_FILTER_POINT,
        min_lod: 0,
        max_lod: 0,
        lod_bias: 0,
        border_color_type: r::SQ_TEX_BORDER_COLOR_TRANS_BLACK,
        border_color_ptr: 0,
    }
}

/// A `VkImageBlit` of level 0: the source's and destination's corners as
/// (x, y), their first layers, and the layer count.
struct Blit {
    src: [(i32, i32); 2],
    dst: [(i32, i32); 2],
    src_base: u32,
    dst_base: u32,
    layers: u32,
}

impl Blit {
    fn run(&self, src: &Img, dst: &Img, linear: bool) -> Output {
        let [s0, s1] = self.src;
        let [d0, d1] = self.dst;
        let ax = blit_axis((d0.0, d1.0), (s0.0, s1.0));
        let ay = blit_axis((d0.1, d1.1), (s0.1, s1.1));
        let side = |n: u32| 1.0 / n as f32;
        // Layers are texels along z, a texel apart.
        let push = vec![
            ax.origin.to_bits(),
            ay.origin.to_bits(),
            (self.src_base as f32).to_bits(),
            0,
            ax.scale.to_bits(),
            ay.scale.to_bits(),
            1f32.to_bits(),
            ax.count,
            side(src.w).to_bits(),
            side(src.h).to_bits(),
            1f32.to_bits(),
            ay.count,
            ax.start as u32,
            ay.start as u32,
            self.dst_base,
        ];
        let images = vec![src.bind(0, Some(blit_sampler(linear))), dst.bind(1, None)];
        dispatch(
            "blit",
            push,
            [ax.count, ay.count, self.layers],
            vec![],
            images,
        )
    }

    /// The spec's source texel for destination texel (i, j) under nearest
    /// filtering, or none outside the destination box: u = (i + 1/2 -
    /// x_dst0) * (x_src1 - x_src0) / (x_dst1 - x_dst0) + x_src0, floored
    /// and clamped to the edge.
    fn nearest(&self, src: &Img, i: u32, j: u32) -> Option<(u32, u32)> {
        let axis = |k: usize, n: u32, size: u32| {
            let pick = |p: (i32, i32)| f64::from(if k == 0 { p.0 } else { p.1 });
            let d0 = pick(self.dst[0]);
            let d1 = pick(self.dst[1]);
            let s0 = pick(self.src[0]);
            let s1 = pick(self.src[1]);
            let c = f64::from(n) + 0.5;
            if c < d0.min(d1) || c > d0.max(d1) {
                return None;
            }
            let u = (c - d0) * (s1 - s0) / (d1 - d0) + s0;
            Some(u.floor().clamp(0.0, f64::from(size - 1)) as u32)
        };
        Some((axis(0, i, src.w)?, axis(1, j, src.h)?))
    }
}

/// Nearest blits: the destination's texels in the box are the spec's
/// source texels, through unorm to float and back, which keeps their
/// bits; those outside keep theirs.
#[test]
fn nearest_blits_scale_and_mirror() {
    struct BlitCase {
        blit: Blit,
        src: Img,
        dst: Img,
    }
    let up = Blit {
        src: [(0, 0), (4, 4)],
        dst: [(1, 1), (9, 9)],
        src_base: 0,
        dst_base: 0,
        layers: 1,
    };
    let mirror = Blit {
        src: [(0, 4), (4, 0)],
        dst: [(4, 0), (0, 4)],
        src_base: 1,
        dst_base: 0,
        layers: 2,
    };
    for BlitCase { blit: b, src, dst } in [
        BlitCase {
            blit: up,
            src: Img::new(RGBA8_UNORM, 4, 4, 1, 6),
            dst: Img::new(RGBA8_UNORM, 10, 10, 1, 7),
        },
        BlitCase {
            blit: mirror,
            src: Img::new(RGBA8_UNORM, 4, 4, 3, 8),
            dst: Img::new(RGBA8_UNORM, 4, 4, 2, 9),
        },
    ] {
        let out = b.run(&src, &dst, false);
        let got = &out.images[1];
        for Coord { x, y, layer: l } in dst.each() {
            let want = match b.nearest(&src, x, y) {
                Some((i, j)) => src.texel(i, j, b.src_base + l - b.dst_base),
                None => dst.texel(x, y, l),
            };
            let at = dst.at(x, y, l);
            assert_eq!(&got[at..at + 4], want, "texel ({x}, {y}) layer {l}");
        }
    }
}

/// A linear 2x2 to 4x4 blit into rgba32 float. Along either axis,
/// destination texel n samples u = (n + 1/2) * 2/4, so u - 1/2 is -1/4,
/// 1/4, 3/4, 5/4: texels (-1, 0), (0, 1), (0, 1), (1, 2) clamped to the
/// edge, the second weighing 3/4, 1/4, 3/4, 1/4. Source texel 1's weight
/// is so 0, 1/4, 3/4, 1, and texel 0's the rest. Each source channel is 0
/// or 255, so each destination channel is a sum of weight products, exact.
#[test]
fn a_linear_blit_weighs_the_four_nearest_texels() {
    let mut src = Img::new(RGBA8_UNORM, 2, 2, 1, 0);
    // Texel (i, j)'s channel c is 255 when c is 2j + i: red at (0, 0),
    // green at (1, 0), blue at (0, 1), alpha at (1, 1).
    for Coord { x: i, y: j, .. } in src.each() {
        let at = src.at(i, j, 0);
        for c in 0..4 {
            src.texels[at + c] = if c as u32 == 2 * j + i { 255 } else { 0 };
        }
    }
    let dst = Img::new(RGBA32_FLOAT, 4, 4, 1, 10);
    let b = Blit {
        src: [(0, 0), (2, 2)],
        dst: [(0, 0), (4, 4)],
        src_base: 0,
        dst_base: 0,
        layers: 1,
    };
    let out = b.run(&src, &dst, true);
    let one = [0.0f32, 0.25, 0.75, 1.0];
    let weight = |n: u32, texel: u32| {
        let w1 = one[n as usize];
        if texel == 1 { w1 } else { 1.0 - w1 }
    };
    for Coord { x, y, .. } in dst.each() {
        let at = dst.at(x, y, 0);
        for c in 0..4u32 {
            let want = weight(x, c % 2) * weight(y, c / 2);
            let got = &out.images[1][at + 4 * c as usize..][..4];
            let got = f32::from_le_bytes(got.try_into().unwrap());
            assert_eq!(got, want, "texel ({x}, {y}) channel {c}");
        }
    }
    assert_eq!(out.approximate, ["image_sample_lz"]);
}

#[test]
fn resolve_averages_samples_and_raw_keeps_sample_zero() {
    let w = 4u32;
    let h = 3u32;
    let layers = 2u32;
    let samples = 4u32;
    let mut ms_bytes = vec![0u8; (w * h * layers * samples) as usize * 4];
    for l in 0..layers {
        for y in 0..h {
            for x in 0..w {
                for s in 0..samples {
                    let k = (((l * h + y) * w + x) * samples + s) as usize * 4;
                    let base = ((l * 16 + y * 4 + x) * 4) as u8;
                    ms_bytes[k..k + 4].copy_from_slice(&[
                        base.wrapping_add((s * 12) as u8),
                        (s * 60) as u8,
                        200u8.saturating_sub((s * 40) as u8),
                        255,
                    ]);
                }
            }
        }
    }
    let ms_view = |f: Format| Image {
        set: 0,
        binding: 0,
        element: 0,
        view: ImageView {
            va: 0,
            tiling: Tiling::Swizzle64K2d,
            format: f.img,
            swizzle: f.swizzle,
            border_swizzle: border_swizzle(f.swizzle),
            dim: r::SQ_RSRC_IMG_2D_MSAA_ARRAY,
            width: w,
            height: h,
            samples,
            levels: 1,
            base_level: 0,
            last_level: 0,
            base_layer: 0,
            last_layer: layers - 1,
            uav3d: false,
            no_edge_clamp: false,
            pitch: None,
        },
        sampler: None,
        texels: ms_bytes.clone(),
    };
    let dst_float = Img::new(RGBA8_UNORM, w, h, layers, 1);
    let out = run_compute(
        &shader("resolve_float"),
        &Dispatch {
            groups: [w.div_ceil(8), h.div_ceil(8), layers],
            push: vec![0, 0, 0, 0, w, h, 0, 0, samples, 0],
            buffers: Vec::new(),
            images: vec![ms_view(RGBA8_UNORM), dst_float.bind(1, None)],
            max_steps: 100_000,
        },
    )
    .unwrap();
    let got = &out.images[1];
    for Coord { x, y, layer: l } in dst_float.each() {
        let mut sum = [0u32; 4];
        for s in 0..samples {
            let k = (((l * h + y) * w + x) * samples + s) as usize * 4;
            for c in 0..4 {
                sum[c] += u32::from(ms_bytes[k + c]);
            }
        }
        let want: [u8; 4] = sum.map(|v| ((v as f32 / samples as f32).round()) as u8);
        let at = dst_float.at(x, y, l);
        for c in 0..4 {
            let diff = got[at + c].abs_diff(want[c]);
            assert!(
                diff <= 1,
                "({x},{y},{l})[{c}]: got {} want {}",
                got[at + c],
                want[c]
            );
        }
    }

    let r32 = raw(4);
    let dst_raw = Img::new(r32, w, h, layers, 2);
    let out = run_compute(
        &shader("resolve_raw"),
        &Dispatch {
            groups: [w.div_ceil(8), h.div_ceil(8), layers],
            push: vec![0, 0, 0, 0, w, h, 0, 0],
            buffers: Vec::new(),
            images: vec![ms_view(r32), dst_raw.bind(1, None)],
            max_steps: 100_000,
        },
    )
    .unwrap();
    let got = &out.images[1];
    for Coord { x, y, layer: l } in dst_raw.each() {
        let s0 = (((l * h + y) * w + x) * samples) as usize * 4;
        let at = dst_raw.at(x, y, l);
        assert_eq!(&got[at..at + 4], &ms_bytes[s0..s0 + 4]);
    }
}

#[test]
fn cube_array_samples_sizes_and_stores() {
    use std::process::Command;

    let src = r#"
        #version 450
        layout(local_size_x = 1) in;
        layout(set = 0, binding = 0) uniform samplerCubeArray cubes;
        layout(set = 0, binding = 1, rgba8) uniform imageCubeArray scubes;
        layout(set = 0, binding = 2) buffer Out { uint out_data[]; };
        void main() {
            ivec3 sz = textureSize(cubes, 0);
            int lvls = textureQueryLevels(cubes);
            ivec3 ssz = imageSize(scubes);
            out_data[0] = uint(sz.x); out_data[1] = uint(sz.y); out_data[2] = uint(sz.z);
            out_data[3] = uint(lvls);
            out_data[4] = uint(ssz.x); out_data[5] = uint(ssz.y); out_data[6] = uint(ssz.z);
            vec3 dirs[6] = vec3[](
                vec3( 1.0,  0.25, -0.25),
                vec3(-1.0,  0.25,  0.25),
                vec3( 0.25,  1.0, -0.25),
                vec3( 0.25, -1.0,  0.25),
                vec3( 0.25,  0.25,  1.0),
                vec3(-0.25,  0.25, -1.0)
            );
            for (int l = 0; l < 12; l++) {
                uvec4 t = uvec4(round(textureLod(cubes, vec4(dirs[l % 6], float(l / 6)), 0.0) * 255.0));
                out_data[8 + l * 4 + 0] = t.r;
                out_data[8 + l * 4 + 1] = t.g;
                out_data[8 + l * 4 + 2] = t.b;
                out_data[8 + l * 4 + 3] = t.a;
            }
            uvec4 neg = uvec4(round(textureLod(cubes, vec4(dirs[3], -1.0), 0.0) * 255.0));
            out_data[56] = neg.r; out_data[57] = neg.g; out_data[58] = neg.b;
            uvec4 f0 = uvec4(round(textureLod(cubes, vec4(dirs[2], 0.4), 0.0) * 255.0));
            uvec4 f1 = uvec4(round(textureLod(cubes, vec4(dirs[2], 0.6), 0.0) * 255.0));
            out_data[60] = f0.r;
            out_data[61] = f1.r;
            uvec4 r = uvec4(round(imageLoad(scubes, ivec3(3, 2, 11)) * 255.0));
            out_data[64] = r.r; out_data[65] = r.g; out_data[66] = r.b;
            imageStore(scubes, ivec3(1, 2, 7), vec4(123.0/255.0, 45.0/255.0, 67.0/255.0, 1.0));
        }
    "#;
    let tmp = std::env::temp_dir();
    let glsl = tmp.join(format!("stel_cube_arr_{}.comp", std::process::id()));
    let spv_path = tmp.join(format!("stel_cube_arr_{}.spv", std::process::id()));
    std::fs::write(&glsl, src).unwrap();
    let st = Command::new("glslangValidator")
        .args(["-V", "--target-env", "vulkan1.2", "-o"])
        .arg(&spv_path)
        .arg(&glsl)
        .output()
        .unwrap();
    assert!(
        st.status.success(),
        "{}",
        String::from_utf8_lossy(&st.stderr)
    );
    let spv_bytes = std::fs::read(&spv_path).unwrap();
    std::fs::remove_file(&glsl).unwrap();
    std::fs::remove_file(&spv_path).unwrap();
    let spv: Vec<u32> = spv_bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    let layout = PipelineLayoutDesc {
        sets: vec![SetLayoutDesc {
            bindings: vec![
                BindingDesc {
                    binding: 0,
                    kind: BindingKind::CombinedImageSampler,
                    count: 1,
                },
                BindingDesc {
                    binding: 1,
                    kind: BindingKind::SingleSlot,
                    count: 1,
                },
                BindingDesc {
                    binding: 2,
                    kind: BindingKind::SingleSlot,
                    count: 1,
                },
            ],
        }],
        push_bytes: 0,
    };
    let sh = compile_compute(&spv, "main", &Default::default(), &layout, WaveSize::W32).unwrap();

    let w = 4u32;
    let h = 4u32;
    let layers = 12u32;
    let mut texels = vec![0u8; (w * h * layers * 4) as usize];
    for l in 0..layers {
        for y in 0..h {
            for x in 0..w {
                let i = ((l * h + y) * w + x) as usize * 4;
                texels[i] = (l * 16 + 10) as u8;
                texels[i + 1] = (x * 40 + 20) as u8;
                texels[i + 2] = (y * 40 + 30) as u8;
                texels[i + 3] = 255;
            }
        }
    }
    let img = Img {
        f: RGBA8_UNORM,
        w,
        h,
        layers,
        texels,
    };
    let samp = Sampler {
        clamp: [r::SQ_TEX_CLAMP_LAST_TEXEL; 3],
        max_aniso_ratio: 0,
        depth_compare: r::SQ_TEX_DEPTH_COMPARE_NEVER,
        unnormalized: false,
        cube_wrap: true,
        trunc_coord: true,
        filter_mode: r::SQ_IMG_FILTER_MODE_BLEND,
        mag_filter: r::SQ_TEX_XY_FILTER_POINT,
        min_filter: r::SQ_TEX_XY_FILTER_POINT,
        mip_filter: r::SQ_TEX_MIP_FILTER_POINT,
        min_lod: 0,
        max_lod: 0,
        lod_bias: 0,
        border_color_type: r::SQ_TEX_BORDER_COLOR_TRANS_BLACK,
        border_color_ptr: 0,
    };
    let out = run_compute(
        &sh,
        &Dispatch {
            groups: [1, 1, 1],
            push: Vec::new(),
            buffers: vec![Buffer {
                set: 0,
                binding: 2,
                element: 0,
                data: vec![0u8; 72 * 4],
            }],
            images: vec![
                img.bind_as(0, r::SQ_RSRC_IMG_CUBE, Some(samp)),
                img.bind_as(1, r::SQ_RSRC_IMG_2D_ARRAY, None),
            ],
            max_steps: 100_000,
        },
    )
    .unwrap();
    let res: Vec<u32> = out.buffers[0]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    assert_eq!(&res[0..7], &[4, 4, 2, 1, 4, 4, 2]);
    for l in 0..12 {
        assert_eq!(
            &res[8 + l * 4..8 + l * 4 + 3],
            &[(l as u32) * 16 + 10, 100, 70],
            "face {l}"
        );
    }
    assert_eq!(&res[56..59], &[3 * 16 + 10, 100, 70]);
    assert_eq!((res[60], res[61]), (2 * 16 + 10, 8 * 16 + 10));
    assert_eq!(&res[64..67], &[11 * 16 + 10, 140, 110]);
    let stored_at = img.at(1, 2, 7);
    assert_eq!(
        &out.images[1][stored_at..stored_at + 4],
        &[123, 45, 67, 255]
    );
}
