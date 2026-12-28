//! 7.18.3: film grain synthesis process.

use alloc::vec;
use alloc::vec::Vec;

use super::super::Plane;
use super::intra::{clip1, round2};
use super::syntax_defs::{FilmGrainParams, MC_IDENTITY, SequenceHeader};
use super::tables_defs;

type GrainGrid = [[i32; 82]; 73];

pub struct GrainTables {
    pub grain: [GrainGrid; 3],
    pub scaling: [[i32; 256]; 3],
}

pub fn grain_tables(color: &SequenceHeader, params: &FilmGrainParams) -> GrainTables {
    GrainTables {
        grain: generate_grain(color, params, grain_range(color.bit_depth)),
        scaling: scaling_lookup(color, params),
    }
}

const fn grain_range(bit_depth: i32) -> (i32, i32) {
    let center = 128i32 << (bit_depth - 8);
    (-center, (256i32 << (bit_depth - 8)) - 1 - center)
}

fn round2_any(x: i32, n: u32) -> i32 {
    if n == 0 {
        x
    } else {
        (x + (1i32 << (n - 1))) >> n
    }
}

/// 7.18.3.2
fn get_random_number(reg: &mut u16, bits: u32) -> usize {
    let r = *reg;
    let bit = (r ^ (r >> 1) ^ (r >> 3) ^ (r >> 12)) & 1;
    let next = (r >> 1) | (bit << 15);
    *reg = next;
    usize::from((next >> (16 - bits)) & ((1u16 << bits) - 1))
}

/// 7.18.3.1
pub(super) fn apply_film_grain(
    sequence: &SequenceHeader,
    params: &FilmGrainParams,
    planes: &mut [Plane],
) {
    if !params.apply_grain {
        return;
    }
    let tables = grain_tables(sequence, params);
    let range = grain_range(sequence.bit_depth);
    add_noise(sequence, params, &tables, range, planes);
}

/// 7.18.3.3
fn generate_grain(
    color: &SequenceHeader,
    params: &FilmGrainParams,
    (grain_min, grain_max): (i32, i32),
) -> [GrainGrid; 3] {
    let bit_depth = color.bit_depth;
    let scale_shift = (12 - bit_depth + params.grain_scale_shift) as u32;
    let ar_shift = (params.ar_coeff_shift_minus_6 + 6) as u32;
    let lag = params.ar_coeff_lag as isize;
    let has_y = params.num_y_points > 0;

    let mut luma = [[0i32; 82]; 73];
    let mut reg = params.grain_seed as u16;
    for row in &mut luma {
        for cell in row.iter_mut() {
            let g = if has_y {
                i32::from(tables_defs::GAUSSIAN_SEQUENCE[get_random_number(&mut reg, 11)])
            } else {
                0
            };
            *cell = round2_any(g, scale_shift);
        }
    }
    if has_y {
        for y in 3..73 {
            for x in 3..79 {
                let s = ar_filter_luma(&luma, &params.ar_coeffs_y_plus_128, x, y, lag);
                luma[y][x] = (luma[y][x] + round2(s, ar_shift)).clamp(grain_min, grain_max);
            }
        }
    }

    let mut cb = [[0i32; 82]; 73];
    let mut cr = [[0i32; 82]; 73];
    if color.mono_chrome {
        return [luma, cb, cr];
    }

    let sub_x = usize::from(color.subsampling_x);
    let sub_y = usize::from(color.subsampling_y);
    let chroma_w = if sub_x != 0 { 44 } else { 82 };
    let chroma_h = if sub_y != 0 { 38 } else { 73 };
    let has_cb = params.num_cb_points > 0 || params.chroma_scaling_from_luma;
    let has_cr = params.num_cr_points > 0 || params.chroma_scaling_from_luma;

    fill_chroma_noise(
        &mut cb,
        (chroma_w, chroma_h),
        params.grain_seed as u16 ^ 0xb524,
        has_cb,
        scale_shift,
    );
    fill_chroma_noise(
        &mut cr,
        (chroma_w, chroma_h),
        params.grain_seed as u16 ^ 0x49d8,
        has_cr,
        scale_shift,
    );

    if has_cb || has_cr {
        let planes = GrainPlaneMask {
            y: has_y,
            cb: has_cb,
            cr: has_cr,
        };
        for y in 3..chroma_h {
            for x in 3..(chroma_w - 3) {
                let (s0, s1) = ar_filter_chroma(
                    GrainGrids {
                        luma: &luma,
                        cb: &cb,
                        cr: &cr,
                    },
                    params,
                    (x, y),
                    (sub_x, sub_y),
                    planes,
                );
                if has_cb {
                    cb[y][x] = (cb[y][x] + round2(s0, ar_shift)).clamp(grain_min, grain_max);
                }
                if has_cr {
                    cr[y][x] = (cr[y][x] + round2(s1, ar_shift)).clamp(grain_min, grain_max);
                }
            }
        }
    }

    [luma, cb, cr]
}

fn fill_chroma_noise(
    buf: &mut [[i32; 82]; 73],
    (w, h): (usize, usize),
    mut reg: u16,
    active: bool,
    scale_shift: u32,
) {
    for row in buf.iter_mut().take(h) {
        for cell in row.iter_mut().take(w) {
            let g = if active {
                i32::from(tables_defs::GAUSSIAN_SEQUENCE[get_random_number(&mut reg, 11)])
            } else {
                0
            };
            *cell = round2_any(g, scale_shift);
        }
    }
}

fn ar_filter_luma(luma: &[[i32; 82]; 73], coeffs: &[i32], x: usize, y: usize, lag: isize) -> i32 {
    let mut s = 0i32;
    let mut pos = 0usize;
    for dr in -lag..=0 {
        let ny = (y as isize + dr) as usize;
        for dc in -lag..=lag {
            if dr == 0 && dc == 0 {
                return s;
            }
            let nx = (x as isize + dc) as usize;
            s += luma[ny][nx] * (coeffs[pos] - 128);
            pos += 1;
        }
    }
    s
}

struct GrainGrids<'a> {
    luma: &'a GrainGrid,
    cb: &'a GrainGrid,
    cr: &'a GrainGrid,
}

#[derive(Clone, Copy)]
struct GrainPlaneMask {
    y: bool,
    cb: bool,
    cr: bool,
}

fn ar_filter_chroma(
    grids: GrainGrids<'_>,
    params: &FilmGrainParams,
    (x, y): (usize, usize),
    (sub_x, sub_y): (usize, usize),
    planes: GrainPlaneMask,
) -> (i32, i32) {
    let lag = params.ar_coeff_lag as isize;
    let coeff = |has: bool, coeffs: &[i32], idx: usize| {
        if has { coeffs[idx] - 128 } else { 0 }
    };
    let mut s0 = 0i32;
    let mut s1 = 0i32;
    let mut pos = 0usize;
    for dr in -lag..=0 {
        let ny = (y as isize + dr) as usize;
        for dc in -lag..=lag {
            if dr == 0 && dc == 0 {
                if planes.y {
                    let avg = luma_grain_avg(grids.luma, x, y, sub_x, sub_y);
                    s0 += avg * coeff(planes.cb, &params.ar_coeffs_cb_plus_128, pos);
                    s1 += avg * coeff(planes.cr, &params.ar_coeffs_cr_plus_128, pos);
                }
                return (s0, s1);
            }
            let nx = (x as isize + dc) as usize;
            s0 += grids.cb[ny][nx] * coeff(planes.cb, &params.ar_coeffs_cb_plus_128, pos);
            s1 += grids.cr[ny][nx] * coeff(planes.cr, &params.ar_coeffs_cr_plus_128, pos);
            pos += 1;
        }
    }
    (s0, s1)
}

fn luma_grain_avg(luma: &[[i32; 82]; 73], x: usize, y: usize, sub_x: usize, sub_y: usize) -> i32 {
    let luma_x = ((x - 3) << sub_x) + 3;
    let luma_y = ((y - 3) << sub_y) + 3;
    let mut sum = 0i32;
    for i in 0..=sub_y {
        for j in 0..=sub_x {
            sum += luma[luma_y + i][luma_x + j];
        }
    }
    round2_any(sum, (sub_x + sub_y) as u32)
}

impl FilmGrainParams {
    fn points_y(&self) -> (&[i32], &[i32]) {
        let n = self.num_y_points as usize;
        (&self.point_y_value[..n], &self.point_y_scaling[..n])
    }

    fn points_cb(&self) -> (&[i32], &[i32]) {
        let n = self.num_cb_points as usize;
        (&self.point_cb_value[..n], &self.point_cb_scaling[..n])
    }

    fn points_cr(&self) -> (&[i32], &[i32]) {
        let n = self.num_cr_points as usize;
        (&self.point_cr_value[..n], &self.point_cr_scaling[..n])
    }
}

/// 7.18.3.4
fn scaling_lookup(color: &SequenceHeader, params: &FilmGrainParams) -> [[i32; 256]; 3] {
    let num_planes = if color.mono_chrome { 1 } else { 3 };
    let mut luts = [[0i32; 256]; 3];
    for (plane, lut) in luts.iter_mut().enumerate().take(num_planes) {
        let (xs, ys): (&[i32], &[i32]) = if plane == 0 || params.chroma_scaling_from_luma {
            params.points_y()
        } else if plane == 1 {
            params.points_cb()
        } else {
            params.points_cr()
        };
        if xs.is_empty() {
            continue;
        }
        let first_x = xs[0] as usize;
        let first_y = ys[0];
        lut[..first_x].fill(first_y);
        for i in 0..(xs.len() - 1) {
            let x0 = xs[i] as usize;
            let x1 = xs[i + 1] as usize;
            let y0 = ys[i];
            let y1 = ys[i + 1];
            let dx = (x1 - x0) as i32;
            let dy = y1 - y0;
            let delta = dy * ((65536 + (dx >> 1)) / dx);
            for x in 0..(x1 - x0) {
                lut[x0 + x] = y0 + ((x as i32 * delta + 32768) >> 16);
            }
        }
        let last_x = xs[xs.len() - 1] as usize;
        let last_y = ys[ys.len() - 1];
        lut[last_x..].fill(last_y);
    }
    luts
}

#[derive(Clone, Copy)]
struct PlaneLayout {
    num_planes: usize,
    sub_x: usize,
    sub_y: usize,
}

#[derive(Clone, Copy)]
struct NoiseBlockOffset {
    x: usize,
    off_x: usize,
    off_y: usize,
}

#[derive(Clone, Copy)]
struct StripeRowBlend {
    row_in_stripe: usize,
    sub_y: usize,
    overlap: bool,
}

#[derive(Clone, Copy)]
struct ClipBounds {
    min: i32,
    max_luma: i32,
    max_chroma: i32,
}

#[derive(Clone, Copy)]
struct GrainChromaScaling {
    mult: i32,
    luma_mult: i32,
    offset: i32,
}

#[derive(Clone, Copy)]
struct ChromaBlendConfig {
    bit_depth: i32,
    scaling_shift: u32,
    min_val: i32,
    max_chroma: i32,
}

/// 7.18.3.5
fn add_noise(
    sequence: &SequenceHeader,
    params: &FilmGrainParams,
    tables: &GrainTables,
    bounds: (i32, i32),
    planes: &mut [Plane],
) {
    let w = planes[0].width;
    let h = planes[0].height;
    let num_planes = sequence.num_planes as usize;
    let sub_x = usize::from(sequence.subsampling_x);
    let sub_y = usize::from(sequence.subsampling_y);

    let shape = PlaneLayout {
        num_planes,
        sub_x,
        sub_y,
    };
    let noise_image = build_noise_image(params, &tables.grain, bounds, (w, h), shape);
    blend_noise(
        sequence,
        params,
        &tables.scaling,
        &noise_image,
        (w, h),
        planes,
    );
}

fn build_noise_image(
    params: &FilmGrainParams,
    grain: &[GrainGrid; 3],
    bounds: (i32, i32),
    (w, h): (usize, usize),
    layout: PlaneLayout,
) -> [Vec<i32>; 3] {
    let half_w = w.div_ceil(2);
    let half_h = h.div_ceil(2);
    let num_stripes = half_h.div_ceil(16);

    let mut stripes: [Vec<i32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut stripe_w = [0usize; 3];
    let mut stripe_h = [0usize; 3];
    for plane in 0..layout.num_planes {
        let p_sub_x = if plane > 0 { layout.sub_x } else { 0 };
        let p_sub_y = if plane > 0 { layout.sub_y } else { 0 };
        let sw = (half_w.next_multiple_of(16) << (1 - p_sub_x)) + (2 >> p_sub_x);
        let sh = 34 >> p_sub_y;
        stripe_w[plane] = sw;
        stripe_h[plane] = sh;
        stripes[plane] = vec![0i32; num_stripes * sh * sw];
    }

    for luma_num in 0..num_stripes {
        let mut reg = params.grain_seed as u16;
        reg ^= (((luma_num * 37 + 178) & 255) as u16) << 8;
        reg ^= ((luma_num * 173 + 105) & 255) as u16;
        let mut x = 0;
        while x < half_w {
            let rand = get_random_number(&mut reg, 8);
            let off_x = rand >> 4;
            let off_y = rand & 15;
            for plane in 0..layout.num_planes {
                let p_sub_x = if plane > 0 { layout.sub_x } else { 0 };
                let p_sub_y = if plane > 0 { layout.sub_y } else { 0 };
                let src = &grain[plane];
                let base = luma_num * stripe_h[plane] * stripe_w[plane];
                fill_noise_block(
                    &mut stripes[plane][base..],
                    stripe_w[plane],
                    src,
                    NoiseBlockOffset { x, off_x, off_y },
                    (p_sub_x, p_sub_y),
                    params.overlap_flag,
                    bounds,
                );
            }
            x += 16;
        }
    }

    let mut image: [Vec<i32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for plane in 0..layout.num_planes {
        let p_sub_x = if plane > 0 { layout.sub_x } else { 0 };
        let p_sub_y = if plane > 0 { layout.sub_y } else { 0 };
        let pw = (w + p_sub_x) >> p_sub_x;
        let ph = (h + p_sub_y) >> p_sub_y;
        let sw = stripe_w[plane];
        let sh = stripe_h[plane];
        let mut out = vec![0i32; pw * ph];
        for y in 0..ph {
            let luma_num = y >> (5 - p_sub_y);
            let i = y - (luma_num << (5 - p_sub_y));
            let cur_row = (luma_num * sh + i) * sw;
            let out_row = y * pw;
            let prev_row = if luma_num > 0 {
                Some(((luma_num - 1) * sh + i + (32 >> p_sub_y)) * sw)
            } else {
                None
            };
            blend_stripe_row(
                &stripes[plane],
                &mut out[out_row..out_row + pw],
                cur_row,
                prev_row,
                StripeRowBlend {
                    row_in_stripe: i,
                    sub_y: p_sub_y,
                    overlap: params.overlap_flag,
                },
                bounds,
            );
        }
        image[plane] = out;
    }
    image
}

fn fill_noise_block(
    stripe: &mut [i32],
    sw: usize,
    src: &[[i32; 82]; 73],
    offset: NoiseBlockOffset,
    (sub_x, sub_y): (usize, usize),
    overlap: bool,
    (grain_min, grain_max): (i32, i32),
) {
    let po_x = if sub_x != 0 {
        6 + offset.off_x
    } else {
        9 + offset.off_x * 2
    };
    let po_y = if sub_y != 0 {
        6 + offset.off_y
    } else {
        9 + offset.off_y * 2
    };
    let bh = 34 >> sub_y;
    let bw = 34 >> sub_x;
    let dst_x = if sub_x == 0 { offset.x * 2 } else { offset.x };

    for i in 0..bh {
        let row = i * sw + dst_x;
        for j in 0..bw {
            let mut g = src[po_y + i][po_x + j];
            if overlap && offset.x > 0 && sub_x == 0 && j < 2 {
                let old = stripe[row + j];
                g = if j == 0 {
                    old * 27 + g * 17
                } else {
                    old * 17 + g * 27
                };
                g = round2(g, 5).clamp(grain_min, grain_max);
            } else if overlap && offset.x > 0 && sub_x != 0 && j == 0 {
                let old = stripe[row];
                g = round2(old * 23 + g * 22, 5).clamp(grain_min, grain_max);
            }
            stripe[row + j] = g;
        }
    }
}

fn blend_stripe_row(
    stripes: &[i32],
    dst: &mut [i32],
    cur_row: usize,
    prev_row: Option<usize>,
    blend: StripeRowBlend,
    (grain_min, grain_max): (i32, i32),
) {
    let v_blend = blend.overlap
        && prev_row.is_some()
        && ((blend.sub_y == 0 && blend.row_in_stripe < 2)
            || (blend.sub_y != 0 && blend.row_in_stripe == 0));
    let Some(prev) = prev_row else {
        dst.copy_from_slice(&stripes[cur_row..cur_row + dst.len()]);
        return;
    };
    if !v_blend {
        dst.copy_from_slice(&stripes[cur_row..cur_row + dst.len()]);
        return;
    }
    let (w_old, w_new) = if blend.sub_y != 0 {
        (23, 22)
    } else if blend.row_in_stripe == 0 {
        (27, 17)
    } else {
        (17, 27)
    };
    for (x, slot) in dst.iter_mut().enumerate() {
        let old = stripes[prev + x];
        let g = stripes[cur_row + x];
        *slot = round2(old * w_old + g * w_new, 5).clamp(grain_min, grain_max);
    }
}

fn blend_noise(
    sequence: &SequenceHeader,
    params: &FilmGrainParams,
    luts: &[[i32; 256]; 3],
    noise_image: &[Vec<i32>; 3],
    (w, h): (usize, usize),
    planes: &mut [Plane],
) {
    let bit_depth = sequence.bit_depth;
    let bd_shift = (bit_depth - 8) as u32;
    let clip = if params.clip_to_restricted_range {
        let max_luma = 235i32 << bd_shift;
        let max_chroma = if sequence.matrix_coefficients == MC_IDENTITY {
            max_luma
        } else {
            240i32 << bd_shift
        };
        ClipBounds {
            min: 16i32 << bd_shift,
            max_luma,
            max_chroma,
        }
    } else {
        let max_v = (256i32 << bd_shift) - 1;
        ClipBounds {
            min: 0,
            max_luma: max_v,
            max_chroma: max_v,
        }
    };
    let scaling_shift = (params.grain_scaling_minus_8 + 8) as u32;
    let chroma_cfg = ChromaBlendConfig {
        bit_depth,
        scaling_shift,
        min_val: clip.min,
        max_chroma: clip.max_chroma,
    };

    if !sequence.mono_chrome {
        let sub_x = usize::from(sequence.subsampling_x);
        let sub_y = usize::from(sequence.subsampling_y);
        let cw = (w + sub_x) >> sub_x;
        let ch = (h + sub_y) >> sub_y;
        let has_cb = params.num_cb_points > 0 || params.chroma_scaling_from_luma;
        let has_cr = params.num_cr_points > 0 || params.chroma_scaling_from_luma;
        let (y_slice, uv_slice) = planes.split_at_mut(1);
        let y_samples = &y_slice[0].samples;
        let (u_slice, v_slice) = uv_slice.split_at_mut(1);
        let u_samples = &mut u_slice[0].samples;
        let v_samples = &mut v_slice[0].samples;

        for y in 0..ch {
            let luma_y = y << sub_y;
            let row = y * cw;
            for x in 0..cw {
                let luma_x = x << sub_x;
                let avg_luma = if sub_x != 0 {
                    let next_x = (luma_x + 1).min(w - 1);
                    round2(
                        i32::from(y_samples[luma_y * w + luma_x])
                            + i32::from(y_samples[luma_y * w + next_x]),
                        1,
                    )
                } else {
                    i32::from(y_samples[luma_y * w + luma_x])
                };
                if has_cb {
                    u_samples[row + x] = blend_chroma_sample(
                        i32::from(u_samples[row + x]),
                        avg_luma,
                        noise_image[1][row + x],
                        &luts[1],
                        params.chroma_scaling_from_luma,
                        GrainChromaScaling {
                            mult: params.cb_mult,
                            luma_mult: params.cb_luma_mult,
                            offset: params.cb_offset,
                        },
                        chroma_cfg,
                    );
                }
                if has_cr {
                    v_samples[row + x] = blend_chroma_sample(
                        i32::from(v_samples[row + x]),
                        avg_luma,
                        noise_image[2][row + x],
                        &luts[2],
                        params.chroma_scaling_from_luma,
                        GrainChromaScaling {
                            mult: params.cr_mult,
                            luma_mult: params.cr_luma_mult,
                            offset: params.cr_offset,
                        },
                        chroma_cfg,
                    );
                }
            }
        }
    }

    if params.num_y_points > 0 {
        let y_samples = &mut planes[0].samples;
        for (i, sample) in y_samples.iter_mut().enumerate() {
            let orig = i32::from(*sample);
            let scale = scale_lut(&luts[0], orig, bit_depth);
            let noise = round2(scale * noise_image[0][i], scaling_shift);
            *sample = (orig + noise).clamp(clip.min, clip.max_luma) as u16;
        }
    }
}

fn blend_chroma_sample(
    orig: i32,
    avg_luma: i32,
    noise_val: i32,
    lut: &[i32; 256],
    from_luma: bool,
    scale: GrainChromaScaling,
    cfg: ChromaBlendConfig,
) -> u16 {
    let merged = if from_luma {
        avg_luma
    } else {
        let combined = avg_luma * (scale.luma_mult - 128) + orig * (scale.mult - 128);
        let v = (combined >> 6) + ((scale.offset - 256) << (cfg.bit_depth - 8));
        i32::from(clip1(v, cfg.bit_depth))
    };
    let noise = round2(
        scale_lut(lut, merged, cfg.bit_depth) * noise_val,
        cfg.scaling_shift,
    );
    (orig + noise).clamp(cfg.min_val, cfg.max_chroma) as u16
}

fn scale_lut(lut: &[i32; 256], index: i32, bit_depth: i32) -> i32 {
    let shift = (bit_depth - 8) as u32;
    let x = (index >> shift) as usize;
    let rem = index - ((x as i32) << shift);
    if bit_depth == 8 || x == 255 {
        lut[x]
    } else {
        let start = lut[x];
        let end = lut[x + 1];
        start + round2((end - start) * rem, shift)
    }
}
