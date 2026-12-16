use stel_vk_defs::{
    VK_ATTACHMENT_LOAD_OP_CLEAR, VK_COMPARE_OP_ALWAYS, VK_COMPARE_OP_EQUAL, VK_COMPARE_OP_LESS,
    VK_COMPARE_OP_NOT_EQUAL, VK_FORMAT_D32_SFLOAT_S8_UINT, VK_FORMAT_R8G8B8A8_UNORM,
    VK_FORMAT_S8_UINT, VK_FORMAT_UNDEFINED, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT,
    VK_IMAGE_ASPECT_STENCIL_BIT, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
    VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, VK_IMAGE_USAGE_TRANSFER_DST_BIT,
    VK_IMAGE_USAGE_TRANSFER_SRC_BIT, VK_RESOLVE_MODE_AVERAGE_BIT, VK_STENCIL_OP_DECREMENT_AND_WRAP,
    VK_STENCIL_OP_INCREMENT_AND_WRAP, VK_STENCIL_OP_KEEP, VK_STENCIL_OP_ZERO, VkBufferImageCopy,
    VkExtent2D, VkExtent3D, VkFormat, VkImageAspectFlags, VkImageSubresourceLayers,
    VkImageSubresourceRange, VkImageView, VkOffset2D, VkOffset3D, VkRect2D,
};

use crate::seed::Seed;
use crate::vk::gfx::{
    ClearVal, PipelineDesc, RenderAttachment, RenderOp, RenderPass, StencilFace, tri_push,
};
use crate::vk::{Buffer, Command, Gpu, Image};
use crate::{Listed, Verdict};

const COLOR_FMT: VkFormat = VK_FORMAT_R8G8B8A8_UNORM;
const FULLSCREEN: [(f32, f32); 3] = [(-1.0, -1.0), (3.0, -1.0), (-1.0, 3.0)];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];

fn rgba(c: [u8; 4]) -> [f32; 4] {
    c.map(|v| f32::from(v) / 255.0)
}

fn rect(x: i32, y: i32, width: u32, height: u32) -> VkRect2D {
    VkRect2D {
        offset: VkOffset2D { x, y },
        extent: VkExtent2D { width, height },
    }
}

fn fmt_rect(r: VkRect2D) -> String {
    format!(
        "{},{} {}x{}",
        r.offset.x, r.offset.y, r.extent.width, r.extent.height
    )
}

fn contains(r: VkRect2D, x: u32, y: u32) -> bool {
    let (xi, yi) = (x as i32, y as i32);
    xi >= r.offset.x
        && xi < r.offset.x + r.extent.width as i32
        && yi >= r.offset.y
        && yi < r.offset.y + r.extent.height as i32
}

fn pick_samples(s: &mut Seed, gpu: &Gpu, ds_fmt: VkFormat, prefer_msaa: bool) -> u32 {
    let c_use = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
    let d_use = VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT;
    let both = gpu.sample_counts(COLOR_FMT, c_use) & gpu.sample_counts(ds_fmt, d_use);
    let order: &[u32] = if prefer_msaa {
        &[2, 4, 8]
    } else {
        &[1, 2, 4, 8]
    };
    let choices: Vec<u32> = order.iter().copied().filter(|&n| both & n != 0).collect();
    if choices.is_empty() {
        1
    } else {
        choices[s.below(choices.len() as u64) as usize]
    }
}

struct Targets {
    w: u32,
    h: u32,
    samples: u32,
    ds_fmt: VkFormat,
    color: Image,
    color_view: VkImageView,
    resolve: Option<(Image, VkImageView)>,
    ds: Image,
    ds_view: VkImageView,
    out: Buffer,
}

impl Targets {
    fn make(gpu: &mut Gpu, w: u32, h: u32, samples: u32, ds_fmt: VkFormat) -> Result<Self, String> {
        let c_use = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
        let color = gpu.attachment(COLOR_FMT, [w, h], samples, c_use)?;
        let color_view = gpu.view(color, VK_IMAGE_ASPECT_COLOR_BIT)?;
        let resolve = if samples > 1 {
            let img = gpu.attachment(COLOR_FMT, [w, h], 1, c_use)?;
            let view = gpu.view(img, VK_IMAGE_ASPECT_COLOR_BIT)?;
            Some((img, view))
        } else {
            None
        };
        let d_use = VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT;
        let ds = gpu.attachment(ds_fmt, [w, h], samples, d_use)?;
        let ds_aspect = if ds_fmt == VK_FORMAT_S8_UINT {
            VK_IMAGE_ASPECT_STENCIL_BIT
        } else {
            VK_IMAGE_ASPECT_DEPTH_BIT | VK_IMAGE_ASPECT_STENCIL_BIT
        };
        let ds_view = gpu.view(ds, ds_aspect)?;
        let out = gpu.buffer((w * h * 4) as usize)?;
        Ok(Self {
            w,
            h,
            samples,
            ds_fmt,
            color,
            color_view,
            resolve,
            ds,
            ds_view,
            out,
        })
    }

    fn area(&self) -> VkRect2D {
        rect(0, 0, self.w, self.h)
    }

    fn depth_fmt(&self) -> VkFormat {
        if self.ds_fmt == VK_FORMAT_S8_UINT {
            VK_FORMAT_UNDEFINED
        } else {
            self.ds_fmt
        }
    }

    fn color_clear(&self, bg: [u8; 4]) -> RenderAttachment {
        RenderAttachment {
            view: self.color_view,
            load_op: VK_ATTACHMENT_LOAD_OP_CLEAR,
            clear: ClearVal::Color(rgba(bg)),
            resolve: self.resolve.map(|(_, v)| (v, VK_RESOLVE_MODE_AVERAGE_BIT)),
        }
    }

    fn ds_clear(&self, depth: f32, stencil: u32) -> RenderAttachment {
        RenderAttachment {
            view: self.ds_view,
            load_op: VK_ATTACHMENT_LOAD_OP_CLEAR,
            clear: ClearVal::DepthStencil(depth, stencil),
            resolve: None,
        }
    }

    fn copy_out(&self) -> Command {
        Command::ToBuffer {
            from: self.resolve.map_or(self.color, |(i, _)| i),
            to: self.out,
            regions: vec![VkBufferImageCopy {
                bufferOffset: 0,
                bufferRowLength: 0,
                bufferImageHeight: 0,
                imageSubresource: VkImageSubresourceLayers {
                    aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
                    mipLevel: 0,
                    baseArrayLayer: 0,
                    layerCount: 1,
                },
                imageOffset: VkOffset3D { x: 0, y: 0, z: 0 },
                imageExtent: VkExtent3D {
                    width: self.w,
                    height: self.h,
                    depth: 1,
                },
            }],
        }
    }

    fn base_pipe(&self) -> PipelineDesc {
        PipelineDesc {
            color_format: Some(COLOR_FMT),
            depth_format: self.depth_fmt(),
            stencil_format: self.ds_fmt,
            samples: self.samples,
            ..PipelineDesc::color(COLOR_FMT, self.samples)
        }
    }
}

fn pixel(bytes: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * w + x) * 4) as usize;
    [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
}

fn check_all(
    got: &[u8],
    w: u32,
    h: u32,
    mut want: impl FnMut(u32, u32) -> Option<[u8; 4]>,
    tag: &str,
) -> Verdict {
    for y in 0..h {
        for x in 0..w {
            let Some(exp) = want(x, y) else {
                continue;
            };
            let px = pixel(got, w, x, y);
            if px != exp {
                return Verdict::Fail(format!("{tag} ({x},{y}): got {px:?}, want {exp:?}"));
            }
        }
    }
    Verdict::Pass
}

fn load_op_clear(gpu: &mut Gpu, s: &mut Seed) -> Result<Verdict, String> {
    let use_s8 = s.below(4) == 0
        && gpu.sample_counts(
            VK_FORMAT_S8_UINT,
            VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT,
        ) != 0;
    let ds_fmt = if use_s8 {
        VK_FORMAT_S8_UINT
    } else {
        VK_FORMAT_D32_SFLOAT_S8_UINT
    };
    let w = [16, 24, 32][s.below(3) as usize];
    let h = [16, 20, 32][s.below(3) as usize];
    let samples = pick_samples(s, gpu, ds_fmt, false);
    let t = Targets::make(gpu, w, h, samples, ds_fmt)?;

    let clear_stencil = (s.below(200) as u32) + 1;
    let dirty_stencil = (clear_stencil ^ 0x55).max(1);
    let dirty_aspect: VkImageAspectFlags = if use_s8 {
        VK_IMAGE_ASPECT_STENCIL_BIT
    } else {
        VK_IMAGE_ASPECT_DEPTH_BIT | VK_IMAGE_ASPECT_STENCIL_BIT
    };
    let check_face = StencilFace {
        compare: VK_COMPARE_OP_EQUAL,
        ..StencilFace::default()
    };
    let pipe = gpu.pipeline(&PipelineDesc {
        depth_test: !use_s8,
        depth_compare: VK_COMPARE_OP_LESS,
        stencil_test: true,
        front: check_face,
        back: check_face,
        ..t.base_pipe()
    })?;
    let ds_att = t.ds_clear(0.75, clear_stencil);
    let pass = RenderPass {
        area: t.area(),
        color: Some(t.color_clear(BLACK)),
        depth: (!use_s8).then_some(ds_att),
        stencil: Some(ds_att),
        ops: vec![RenderOp::Draw {
            pipeline: pipe,
            scissor: t.area(),
            stencil_ref: clear_stencil,
            push: tri_push(rgba(GREEN), FULLSCREEN, 0.25),
        }],
    };
    let dirty = Command::ClearDepth {
        image: t.ds,
        depth: 0.1,
        stencil: dirty_stencil,
        ranges: vec![VkImageSubresourceRange {
            aspectMask: dirty_aspect,
            baseMipLevel: 0,
            levelCount: 1,
            baseArrayLayer: 0,
            layerCount: 1,
        }],
    };
    gpu.run(&[dirty, Command::Render(pass), t.copy_out()])?;
    let got = gpu.read(t.out);
    let tag = format!("load_op_clear {w}x{h} {samples}x fmt={ds_fmt} s={clear_stencil}");
    Ok(check_all(&got, w, h, |_, _| Some(GREEN), &tag))
}

fn mid_pass_clear(gpu: &mut Gpu, s: &mut Seed) -> Result<Verdict, String> {
    let w = 24;
    let h = 24;
    let samples = pick_samples(s, gpu, VK_FORMAT_D32_SFLOAT_S8_UINT, false);
    let t = Targets::make(gpu, w, h, samples, VK_FORMAT_D32_SFLOAT_S8_UINT)?;
    let sx = (s.below(8) as i32) + 2;
    let sy = (s.below(8) as i32) + 2;
    let sw = (s.below(8) as u32) + 6;
    let sh = (s.below(8) as u32) + 6;
    let sub = rect(sx, sy, sw, sh);
    let s0 = (s.below(100) as u32) + 10;
    let s1 = s0 + 50;
    let mode = s.below(3);

    let equal = StencilFace {
        compare: VK_COMPARE_OP_EQUAL,
        ..StencilFace::default()
    };
    let test_pipe = gpu.pipeline(&PipelineDesc {
        depth_test: true,
        depth_compare: VK_COMPARE_OP_LESS,
        stencil_test: true,
        front: equal,
        back: equal,
        ..t.base_pipe()
    })?;
    struct MidClearPlan {
        aspect: &'static str,
        want_in: [u8; 4],
        want_out: [u8; 4],
        ops: Vec<RenderOp>,
    }
    let MidClearPlan {
        aspect,
        want_in,
        want_out,
        ops,
    } = match mode {
        0 => {
            let ops = vec![
                RenderOp::Clear {
                    aspect: VK_IMAGE_ASPECT_STENCIL_BIT,
                    color: [0.0; 4],
                    depth: 0.1,
                    stencil: s1,
                    rect: sub,
                },
                RenderOp::Draw {
                    pipeline: test_pipe,
                    scissor: t.area(),
                    stencil_ref: s1,
                    push: tri_push(rgba(GREEN), FULLSCREEN, 0.5),
                },
                RenderOp::Draw {
                    pipeline: test_pipe,
                    scissor: t.area(),
                    stencil_ref: s0,
                    push: tri_push(rgba(BLUE), FULLSCREEN, 0.5),
                },
            ];
            MidClearPlan {
                aspect: "stencil",
                want_in: GREEN,
                want_out: BLUE,
                ops,
            }
        }
        1 => {
            let ops = vec![
                RenderOp::Clear {
                    aspect: VK_IMAGE_ASPECT_DEPTH_BIT,
                    color: [0.0; 4],
                    depth: 0.25,
                    stencil: s1,
                    rect: sub,
                },
                RenderOp::Draw {
                    pipeline: test_pipe,
                    scissor: t.area(),
                    stencil_ref: s0,
                    push: tri_push(rgba(BLUE), FULLSCREEN, 0.5),
                },
            ];
            MidClearPlan {
                aspect: "depth",
                want_in: BLACK,
                want_out: BLUE,
                ops,
            }
        }
        _ => {
            let ops = vec![
                RenderOp::Clear {
                    aspect: VK_IMAGE_ASPECT_COLOR_BIT
                        | VK_IMAGE_ASPECT_DEPTH_BIT
                        | VK_IMAGE_ASPECT_STENCIL_BIT,
                    color: rgba(RED),
                    depth: 0.25,
                    stencil: s1,
                    rect: sub,
                },
                RenderOp::Draw {
                    pipeline: test_pipe,
                    scissor: t.area(),
                    stencil_ref: s1,
                    push: tri_push(rgba(GREEN), FULLSCREEN, 0.1),
                },
                RenderOp::Draw {
                    pipeline: test_pipe,
                    scissor: t.area(),
                    stencil_ref: s0,
                    push: tri_push(rgba(BLUE), FULLSCREEN, 0.5),
                },
            ];
            MidClearPlan {
                aspect: "all",
                want_in: GREEN,
                want_out: BLUE,
                ops,
            }
        }
    };

    let ds_att = t.ds_clear(0.75, s0);
    let pass = RenderPass {
        area: t.area(),
        color: Some(t.color_clear(BLACK)),
        depth: Some(ds_att),
        stencil: Some(ds_att),
        ops,
    };
    gpu.run(&[Command::Render(pass), t.copy_out()])?;
    let got = gpu.read(t.out);
    let tag = format!("mid_pass_clear({aspect}) {samples}x sub={}", fmt_rect(sub));
    Ok(check_all(
        &got,
        w,
        h,
        |x, y| {
            Some(if contains(sub, x, y) {
                want_in
            } else {
                want_out
            })
        },
        &tag,
    ))
}

fn stencil_then_cover(gpu: &mut Gpu, s: &mut Seed) -> Result<Verdict, String> {
    let w = 24;
    let h = 24;
    let samples = pick_samples(s, gpu, VK_FORMAT_D32_SFLOAT_S8_UINT, true);
    let t = Targets::make(gpu, w, h, samples, VK_FORMAT_D32_SFLOAT_S8_UINT)?;
    let pass_rect = rect(
        (s.below(6) as i32) + 2,
        (s.below(6) as i32) + 2,
        (s.below(6) as u32) + 6,
        (s.below(6) as u32) + 6,
    );
    let fail_rect = rect(
        (s.below(6) as i32) + 8,
        (s.below(6) as i32) + 8,
        (s.below(6) as u32) + 6,
        (s.below(6) as u32) + 6,
    );
    let incr_face = StencilFace {
        fail: VK_STENCIL_OP_KEEP,
        pass: VK_STENCIL_OP_INCREMENT_AND_WRAP,
        depth_fail: VK_STENCIL_OP_KEEP,
        compare: VK_COMPARE_OP_ALWAYS,
        ..StencilFace::default()
    };
    let stencil_pipe = gpu.pipeline(&PipelineDesc {
        color_write: false,
        depth_test: true,
        depth_write: false,
        depth_compare: VK_COMPARE_OP_LESS,
        stencil_test: true,
        front: incr_face,
        back: incr_face,
        ..t.base_pipe()
    })?;
    let cover_face = StencilFace {
        fail: VK_STENCIL_OP_KEEP,
        pass: VK_STENCIL_OP_ZERO,
        depth_fail: VK_STENCIL_OP_KEEP,
        compare: VK_COMPARE_OP_NOT_EQUAL,
        ..StencilFace::default()
    };
    let cover_pipe = gpu.pipeline(&PipelineDesc {
        stencil_test: true,
        front: cover_face,
        back: cover_face,
        ..t.base_pipe()
    })?;
    let ds_att = t.ds_clear(0.5, 0);
    let pass = RenderPass {
        area: t.area(),
        color: Some(t.color_clear(BLACK)),
        depth: Some(ds_att),
        stencil: Some(ds_att),
        ops: vec![
            RenderOp::Draw {
                pipeline: stencil_pipe,
                scissor: pass_rect,
                stencil_ref: 0,
                push: tri_push(rgba(WHITE), FULLSCREEN, 0.25),
            },
            RenderOp::Draw {
                pipeline: stencil_pipe,
                scissor: fail_rect,
                stencil_ref: 0,
                push: tri_push(rgba(WHITE), FULLSCREEN, 0.75),
            },
            RenderOp::Draw {
                pipeline: cover_pipe,
                scissor: t.area(),
                stencil_ref: 0,
                push: tri_push(rgba(GREEN), FULLSCREEN, 0.5),
            },
            // The first cover zeroed the stencil, so this one draws nothing.
            RenderOp::Draw {
                pipeline: cover_pipe,
                scissor: t.area(),
                stencil_ref: 0,
                push: tri_push(rgba(RED), FULLSCREEN, 0.5),
            },
        ],
    };
    gpu.run(&[Command::Render(pass), t.copy_out()])?;
    let got = gpu.read(t.out);
    let tag = format!(
        "stencil_then_cover {samples}x pass={} fail={}",
        fmt_rect(pass_rect),
        fmt_rect(fail_rect)
    );
    Ok(check_all(
        &got,
        w,
        h,
        |x, y| {
            Some(if contains(pass_rect, x, y) {
                GREEN
            } else {
                BLACK
            })
        },
        &tag,
    ))
}

fn msaa_diagonal_winding(gpu: &mut Gpu, s: &mut Seed) -> Result<Verdict, String> {
    let size = [16, 24, 32][s.below(3) as usize];
    let samples = pick_samples(s, gpu, VK_FORMAT_D32_SFLOAT_S8_UINT, true);
    let t = Targets::make(gpu, size, size, samples, VK_FORMAT_D32_SFLOAT_S8_UINT)?;
    let hole = rect(2, 2, size / 4, size / 4);
    let diag = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)];

    let mk_stencil = |gpu: &mut Gpu, pass_op| {
        let face = StencilFace {
            fail: VK_STENCIL_OP_KEEP,
            pass: pass_op,
            depth_fail: VK_STENCIL_OP_KEEP,
            compare: VK_COMPARE_OP_ALWAYS,
            ..StencilFace::default()
        };
        gpu.pipeline(&PipelineDesc {
            color_write: false,
            depth_test: true,
            depth_write: false,
            depth_compare: VK_COMPARE_OP_LESS,
            stencil_test: true,
            front: face,
            back: face,
            ..t.base_pipe()
        })
    };
    let incr_pipe = mk_stencil(gpu, VK_STENCIL_OP_INCREMENT_AND_WRAP)?;
    let decr_pipe = mk_stencil(gpu, VK_STENCIL_OP_DECREMENT_AND_WRAP)?;
    let cover_face = StencilFace {
        fail: VK_STENCIL_OP_KEEP,
        pass: VK_STENCIL_OP_ZERO,
        depth_fail: VK_STENCIL_OP_KEEP,
        compare: VK_COMPARE_OP_NOT_EQUAL,
        ..StencilFace::default()
    };
    let cover_pipe = gpu.pipeline(&PipelineDesc {
        stencil_test: true,
        front: cover_face,
        back: cover_face,
        ..t.base_pipe()
    })?;
    let ds_att = t.ds_clear(1.0, 0);
    let pass = RenderPass {
        area: t.area(),
        color: Some(t.color_clear(BLACK)),
        depth: Some(ds_att),
        stencil: Some(ds_att),
        ops: vec![
            RenderOp::Draw {
                pipeline: incr_pipe,
                scissor: t.area(),
                stencil_ref: 0,
                push: tri_push(rgba(WHITE), diag, 0.5),
            },
            RenderOp::Draw {
                pipeline: decr_pipe,
                scissor: hole,
                stencil_ref: 0,
                push: tri_push(rgba(WHITE), FULLSCREEN, 0.5),
            },
            RenderOp::Draw {
                pipeline: cover_pipe,
                scissor: t.area(),
                stencil_ref: 0,
                push: tri_push(rgba(WHITE), FULLSCREEN, 0.5),
            },
        ],
    };
    gpu.run(&[Command::Render(pass), t.copy_out()])?;
    let got = gpu.read(t.out);
    let tag = format!("msaa_diagonal_winding {size}x{size} {samples}x");
    for y in 0..size {
        for x in 0..size {
            let px = pixel(&got, size, x, y);
            let sum = x + y;
            if contains(hole, x, y) || sum >= size {
                if px != BLACK {
                    return Ok(Verdict::Fail(format!(
                        "{tag} ({x},{y}) exterior/hole: got {px:?}, want {BLACK:?}"
                    )));
                }
            } else if sum + 2 <= size {
                if px != WHITE {
                    return Ok(Verdict::Fail(format!(
                        "{tag} ({x},{y}) interior: got {px:?}, want {WHITE:?}"
                    )));
                }
            } else if samples > 1 && (px[0] == 0 || px[0] == 255) {
                return Ok(Verdict::Fail(format!(
                    "{tag} ({x},{y}) diagonal edge: got {px:?}, expected partial MSAA coverage"
                )));
            }
        }
    }
    Ok(Verdict::Pass)
}

/// Four scenes in turn, their rectangles and sizes drawn.
pub(crate) fn cases(_: &Gpu) -> Listed {
    crate::numbered(200, case)
}

fn case(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
    let mut s = Seed::new(seed);
    match seed % 4 {
        0 => load_op_clear(gpu, &mut s),
        1 => mid_pass_clear(gpu, &mut s),
        2 => stencil_then_cover(gpu, &mut s),
        _ => msaa_diagonal_winding(gpu, &mut s),
    }
}
