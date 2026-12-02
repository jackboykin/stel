//! 7.16 and 7.17: super-resolution upscaling and loop restoration.

use alloc::vec;
use alloc::vec::Vec;

use super::super::Error;
use super::frame::{CodedFrameHeader, RESTORE_NONE, RESTORE_SGRPROJ, RESTORE_WIENER};
use super::intra::clip1;
use super::sequence::SequenceHeader;
use super::tables_defs;
use super::tile::FrameDecodeState;

const MI_SIZE: usize = 4;
const FILTER_BITS: u32 = 7;

const SUPERRES_NUM: u32 = 8;
const SUPERRES_FILTER_TAPS: usize = 8;
const SUPERRES_FILTER_OFFSET: isize = 3;
const SUPERRES_SCALE_BITS: u32 = 14;
const SUPERRES_SCALE_MASK: i64 = (1 << 14) - 1;
const SUPERRES_EXTRA_BITS: u32 = 8;

const SGRPROJ_PRJ_BITS: u32 = 7;
const SGRPROJ_RST_BITS: u32 = 4;
const SGRPROJ_MTABLE_BITS: u32 = 20;
const SGRPROJ_RECIP_BITS: u32 = 12;
const SGRPROJ_SGR_BITS: u32 = 8;

pub(super) struct FrameBuf {
    pub(super) planes: [Vec<u16>; 3],
    pub(super) strides: [usize; 3],
}

fn round2_i64(x: i64, n: u32) -> i64 {
    if n == 0 {
        x
    } else {
        (x + (1i64 << (n - 1))) >> n
    }
}

fn round2_usize(x: usize, n: usize) -> usize {
    if n == 0 { x } else { (x + (1 << (n - 1))) >> n }
}

/// 5.11.57 (`count_units_in_frame`)
fn count_units_in_frame(unit_size: usize, frame_size: usize) -> usize {
    ((frame_size + (unit_size >> 1)) / unit_size).max(1)
}

/// 7.16
pub(super) fn upscale(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    mi_cols: usize,
    input: FrameBuf,
) -> Result<FrameBuf, Error> {
    if header.superres_denom == SUPERRES_NUM {
        return Ok(input);
    }
    let num_planes = if sequence.color_config.mono_chrome {
        1
    } else {
        3
    };
    let bit_depth = sequence.color_config.bit_depth;
    let mut planes = [Vec::new(), Vec::new(), Vec::new()];
    let mut strides = [0usize; 3];

    for plane in 0..num_planes {
        let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
        let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
        let down_w = round2_usize(header.frame_width as usize, sub_x) as i64;
        let up_w = round2_usize(header.upscaled_width as usize, sub_x) as i64;
        let plane_h = round2_usize(header.frame_height as usize, sub_y);
        if up_w <= down_w {
            return Err(Error::Invalid("7.16: upscaledPlaneW <= downscaledPlaneW"));
        }

        let step_x = ((down_w << SUPERRES_SCALE_BITS) + (up_w / 2)) / up_w;
        let err = up_w * step_x - (down_w << SUPERRES_SCALE_BITS);
        let initial_subpel_x = ((-((up_w - down_w) << (SUPERRES_SCALE_BITS - 1)) + up_w / 2)
            / up_w
            + (1i64 << (SUPERRES_EXTRA_BITS - 1))
            - err / 2)
            & SUPERRES_SCALE_MASK;

        let max_x = ((mi_cols >> sub_x) * MI_SIZE) as isize - 1;
        let in_stride = input.strides[plane];
        let src = &input.planes[plane];
        let out_w = up_w as usize;
        let mut dst = vec![0u16; out_w * plane_h];
        upscale_plane(
            src,
            in_stride,
            &mut dst,
            (out_w, plane_h),
            (initial_subpel_x, step_x),
            max_x,
            bit_depth,
        );
        planes[plane] = dst;
        strides[plane] = out_w;
    }

    Ok(FrameBuf { planes, strides })
}

fn upscale_plane(
    src: &[u16],
    in_stride: usize,
    dst: &mut [u16],
    (out_w, plane_h): (usize, usize),
    (initial_subpel_x, step_x): (i64, i64),
    max_x: isize,
    bit_depth: u8,
) {
    for y in 0..plane_h {
        let src_row = y * in_stride;
        let dst_row = y * out_w;
        for x in 0..out_w {
            let src_x = -(1i64 << SUPERRES_SCALE_BITS) + initial_subpel_x + (x as i64) * step_x;
            let src_x_px = (src_x >> SUPERRES_SCALE_BITS) as isize;
            let subpel = ((src_x & SUPERRES_SCALE_MASK) >> SUPERRES_EXTRA_BITS) as usize;
            let taps = &tables_defs::UPSCALE_FILTER[subpel];
            let mut sum = 0i32;
            for (k, &tap) in taps.iter().enumerate().take(SUPERRES_FILTER_TAPS) {
                let sample_x = (src_x_px + k as isize - SUPERRES_FILTER_OFFSET).clamp(0, max_x);
                sum += i32::from(src[src_row + sample_x as usize]) * tap;
            }
            dst[dst_row + x] = clip1(round2_i64(i64::from(sum), FILTER_BITS) as i32, bit_depth);
        }
    }
}

struct LrPlaneCtx<'a> {
    plane: usize,
    curr: &'a [u16],
    curr_stride: usize,
    cdef: &'a [u16],
    cdef_stride: usize,
    plane_end_x: isize,
    plane_end_y: isize,
    stripe_start_y: isize,
    stripe_end_y: isize,
    bit_depth: u8,
}

impl LrPlaneCtx<'_> {
    /// 7.17.6
    fn source_sample(&self, x: isize, y: isize) -> i32 {
        let x = x.clamp(0, self.plane_end_x) as usize;
        let y = y.clamp(0, self.plane_end_y);
        if y < self.stripe_start_y {
            let sy = y.max(self.stripe_start_y - 2) as usize;
            i32::from(self.curr[sy * self.curr_stride + x])
        } else if y > self.stripe_end_y {
            let sy = y.min(self.stripe_end_y + 2) as usize;
            i32::from(self.curr[sy * self.curr_stride + x])
        } else {
            i32::from(self.cdef[y as usize * self.cdef_stride + x])
        }
    }
}

/// 7.17
pub(super) fn loop_restoration(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    state: &FrameDecodeState,
    upscaled_curr: &FrameBuf,
    upscaled_cdef: FrameBuf,
) -> FrameBuf {
    if !header.loop_restoration.uses_lr {
        return upscaled_cdef;
    }
    let num_planes = if sequence.color_config.mono_chrome {
        1
    } else {
        3
    };
    let mut out = FrameBuf {
        planes: upscaled_cdef.planes.clone(),
        strides: upscaled_cdef.strides,
    };
    for plane in 0..num_planes {
        if header.loop_restoration.frame_restoration_type[plane] == RESTORE_NONE {
            continue;
        }
        restore_plane(
            sequence,
            header,
            state,
            plane,
            upscaled_curr,
            &upscaled_cdef,
            &mut out.planes[plane],
        );
    }
    out
}

/// 7.17.1: applies loop restoration per stripe and restoration unit.
fn restore_plane(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    state: &FrameDecodeState,
    plane: usize,
    upscaled_curr: &FrameBuf,
    upscaled_cdef: &FrameBuf,
    dst: &mut [u16],
) {
    let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
    let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
    let plane_w = round2_usize(header.upscaled_width as usize, sub_x);
    let plane_h = round2_usize(header.frame_height as usize, sub_y);
    let unit_size = header.loop_restoration.loop_restoration_size[plane] as usize;
    let unit_rows = count_units_in_frame(unit_size, plane_h);
    let unit_cols = count_units_in_frame(unit_size, plane_w);
    let stripe_h = 64usize >> sub_y;
    let offset_y = 8usize >> sub_y;

    let mut ctx = LrPlaneCtx {
        plane,
        curr: &upscaled_curr.planes[plane],
        curr_stride: upscaled_curr.strides[plane],
        cdef: &upscaled_cdef.planes[plane],
        cdef_stride: upscaled_cdef.strides[plane],
        plane_end_x: plane_w as isize - 1,
        plane_end_y: plane_h as isize - 1,
        stripe_start_y: 0,
        stripe_end_y: 0,
        bit_depth: sequence.color_config.bit_depth,
    };

    let mut stripe_num = 0isize;
    loop {
        let s_start = (-8 + stripe_num * 64) >> sub_y;
        let s_end = s_start + stripe_h as isize - 1;
        let y0 = s_start.max(0) as usize;
        if y0 >= plane_h {
            break;
        }
        let y1 = ((s_end + 1) as usize).min(plane_h);
        let h = y1 - y0;
        let unit_row = ((y0 + offset_y) / unit_size).min(unit_rows - 1);
        ctx.stripe_start_y = s_start;
        ctx.stripe_end_y = s_end;

        for unit_col in 0..unit_cols {
            let x0 = unit_col * unit_size;
            let x1 = if unit_col + 1 == unit_cols {
                plane_w
            } else {
                x0 + unit_size
            };
            let w = x1 - x0;
            let unit_idx = unit_row * state.lr_cols[plane] + unit_col;
            match state.lr_type[plane][unit_idx] {
                RESTORE_WIENER => {
                    wiener_filter(&ctx, state, unit_idx, (x0, y0), (w, h), dst);
                }
                RESTORE_SGRPROJ => {
                    self_guided_filter(&ctx, state, unit_idx, (x0, y0), (w, h), dst);
                }
                _ => {}
            }
        }
        stripe_num += 1;
    }
}

/// 7.17.2
fn self_guided_filter(
    ctx: &LrPlaneCtx<'_>,
    state: &FrameDecodeState,
    unit_idx: usize,
    (x, y): (usize, usize),
    (w, h): (usize, usize),
    dst: &mut [u16],
) {
    let set = usize::from(state.lr_sgr_set[ctx.plane][unit_idx]);
    let r0 = tables_defs::SGR_PARAMS[set][0];
    let r1 = tables_defs::SGR_PARAMS[set][2];
    let flt0 = if r0 != 0 {
        box_filter(ctx, (x, y), (w, h), set, 0)
    } else {
        Vec::new()
    };
    let flt1 = if r1 != 0 {
        box_filter(ctx, (x, y), (w, h), set, 1)
    } else {
        Vec::new()
    };

    let w0 = i64::from(state.lr_sgr_xqd[ctx.plane][unit_idx][0]);
    let w1 = i64::from(state.lr_sgr_xqd[ctx.plane][unit_idx][1]);
    let w2 = (1i64 << SGRPROJ_PRJ_BITS) - w0 - w1;
    let dst_stride = ctx.cdef_stride;

    for i in 0..h {
        let row = (y + i) * dst_stride + x;
        let flt_row = i * w;
        for j in 0..w {
            let u = i64::from(ctx.cdef[row + j]) << SGRPROJ_RST_BITS;
            let mut v = w1 * u;
            v += w0 * if r0 != 0 { flt0[flt_row + j] } else { u };
            v += w2 * if r1 != 0 { flt1[flt_row + j] } else { u };
            let s = round2_i64(v, SGRPROJ_RST_BITS + SGRPROJ_PRJ_BITS) as i32;
            dst[row + j] = clip1(s, ctx.bit_depth);
        }
    }
}

/// 7.17.3
fn box_filter(
    ctx: &LrPlaneCtx<'_>,
    (x, y): (usize, usize),
    (w, h): (usize, usize),
    set: usize,
    pass: usize,
) -> Vec<i64> {
    let r = i32::from(tables_defs::SGR_PARAMS[set][pass * 2]) as isize;
    let eps = i64::from(tables_defs::SGR_PARAMS[set][pass * 2 + 1]);
    let n = (2 * r + 1) as i64 * (2 * r + 1) as i64;
    let n2e = n * n * eps;
    let s = ((1i64 << SGRPROJ_MTABLE_BITS) + n2e / 2) / n2e;
    let one_over_n = ((1i64 << SGRPROJ_RECIP_BITS) + n / 2) / n;
    let bd_shift = u32::from(ctx.bit_depth - 8);

    let aw = w + 2;
    let ah = h + 2;
    let mut a_buf = vec![0i64; aw * ah];
    let mut b_buf = vec![0i64; aw * ah];

    for ai in 0..ah {
        let i = ai as isize - 1;
        if pass == 0 && (i & 1) == 0 {
            continue;
        }
        for aj in 0..aw {
            let j = aj as isize - 1;
            let (sum_sq, sum) = box_sum(ctx, x as isize + j, y as isize + i, r);
            let a = round2_i64(sum_sq, 2 * bd_shift);
            let d = round2_i64(sum, bd_shift);
            let p = (a * n - d * d).max(0);
            let z = round2_i64(p * s, SGRPROJ_MTABLE_BITS);
            let a2 = if z >= 255 {
                256
            } else if z == 0 {
                1
            } else {
                ((z << SGRPROJ_SGR_BITS) + (z / 2)) / (z + 1)
            };
            let b2 = ((1i64 << SGRPROJ_SGR_BITS) - a2) * sum * one_over_n;
            a_buf[ai * aw + aj] = a2;
            b_buf[ai * aw + aj] = round2_i64(b2, SGRPROJ_RECIP_BITS);
        }
    }

    let mut out = vec![0i64; w * h];
    for i in 0..h {
        let shift = if pass == 0 && (i & 1) != 0 { 4 } else { 5 };
        let rshift = SGRPROJ_SGR_BITS + shift - SGRPROJ_RST_BITS;
        let cdef_row = (y + i) * ctx.cdef_stride + x;
        for j in 0..w {
            let (a, b) = box_blend(&a_buf, &b_buf, aw, (i, j), pass);
            let v = a * i64::from(ctx.cdef[cdef_row + j]) + b;
            out[i * w + j] = round2_i64(v, rshift);
        }
    }
    out
}

fn box_sum(ctx: &LrPlaneCtx<'_>, cx: isize, cy: isize, r: isize) -> (i64, i64) {
    let mut a = 0i64;
    let mut b = 0i64;
    for dy in -r..=r {
        for dx in -r..=r {
            let c = i64::from(ctx.source_sample(cx + dx, cy + dy));
            a += c * c;
            b += c;
        }
    }
    (a, b)
}

fn box_blend(
    a_buf: &[i64],
    b_buf: &[i64],
    aw: usize,
    (i, j): (usize, usize),
    pass: usize,
) -> (i64, i64) {
    let mut a = 0i64;
    let mut b = 0i64;
    for dy in -1isize..=1 {
        if pass == 0 && ((i as isize + dy) & 1) == 0 {
            continue;
        }
        let row = (i as isize + 1 + dy) as usize * aw;
        for dx in -1isize..=1 {
            let weight = if pass == 0 {
                if dx == 0 { 6 } else { 5 }
            } else if dx == 0 || dy == 0 {
                4
            } else {
                3
            };
            let col = (j as isize + 1 + dx) as usize;
            a += weight * a_buf[row + col];
            b += weight * b_buf[row + col];
        }
    }
    (a, b)
}

/// 7.17.4
fn wiener_filter(
    ctx: &LrPlaneCtx<'_>,
    state: &FrameDecodeState,
    unit_idx: usize,
    (x, y): (usize, usize),
    (w, h): (usize, usize),
    dst: &mut [u16],
) {
    let (inter_round0, inter_round1) = if ctx.bit_depth == 12 {
        (5u32, 9u32)
    } else {
        (3, 11)
    };
    let vfilter = wiener_coefficients(&state.lr_wiener[ctx.plane][unit_idx][0]);
    let hfilter = wiener_coefficients(&state.lr_wiener[ctx.plane][unit_idx][1]);

    let offset = 1i32 << (u32::from(ctx.bit_depth) + FILTER_BITS - inter_round0 - 1);
    let limit = (1i32 << (u32::from(ctx.bit_depth) + 1 + FILTER_BITS - inter_round0)) - 1;
    let mut intermediate = vec![0i32; (h + 6) * w];

    for r in 0..(h + 6) {
        let sy = y as isize + r as isize - 3;
        let row = r * w;
        for c in 0..w {
            let sx = x as isize + c as isize - 3;
            let mut s = 0i32;
            for (t, &tap) in hfilter.iter().enumerate() {
                s += tap * ctx.source_sample(sx + t as isize, sy);
            }
            let v = round2_i64(i64::from(s), inter_round0) as i32;
            intermediate[row + c] = v.clamp(-offset, limit - offset);
        }
    }

    let dst_stride = ctx.cdef_stride;
    for r in 0..h {
        let dst_row = (y + r) * dst_stride + x;
        for c in 0..w {
            let mut s = 0i32;
            for (t, &tap) in vfilter.iter().enumerate() {
                s += tap * intermediate[(r + t) * w + c];
            }
            let v = round2_i64(i64::from(s), inter_round1) as i32;
            dst[dst_row + c] = clip1(v, ctx.bit_depth);
        }
    }
}

/// 7.17.5
fn wiener_coefficients(coeff: &[i8; 3]) -> [i32; 7] {
    let mut filter = [0i32; 7];
    filter[3] = 128;
    for i in 0..3 {
        let c = i32::from(coeff[i]);
        filter[i] = c;
        filter[6 - i] = c;
        filter[3] -= 2 * c;
    }
    filter
}
