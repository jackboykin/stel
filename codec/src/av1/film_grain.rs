//! 7.18.3: film grain synthesis process.

use alloc::vec;
use alloc::vec::Vec;

use super::super::Plane;
use super::frame::FilmGrainParams;
use super::intra::{clip1, round2};
use super::sequence::SequenceHeader;
use super::tables_defs;

const MC_IDENTITY: u8 = 0;

type GrainGrid = [[i32; 82]; 73];

struct GrainPlanes {
    luma: GrainGrid,
    cb: GrainGrid,
    cr: GrainGrid,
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
    let bit_depth = sequence.color_config.bit_depth;
    let grain_center = 128i32 << (bit_depth - 8);
    let grain_min = -grain_center;
    let grain_max = (256i32 << (bit_depth - 8)) - 1 - grain_center;

    let grain = generate_grain(sequence, params, (grain_min, grain_max));
    let scaling_lut = scaling_lookup(sequence, params);
    add_noise(
        sequence,
        params,
        &grain,
        &scaling_lut,
        (grain_min, grain_max),
        planes,
    );
}

/// 7.18.3.3
fn generate_grain(
    sequence: &SequenceHeader,
    params: &FilmGrainParams,
    (grain_min, grain_max): (i32, i32),
) -> GrainPlanes {
    let bit_depth = sequence.color_config.bit_depth;
    let scale_shift = u32::from(12 - bit_depth + params.grain_scale_shift);
    let ar_shift = u32::from(params.ar_coeff_shift_minus_6 + 6);
    let lag = isize::from(params.ar_coeff_lag);
    let has_y = !params.point_y_value.is_empty();

    let mut luma = [[0i32; 82]; 73];
    let mut reg = params.grain_seed;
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
    if sequence.color_config.mono_chrome {
        return GrainPlanes { luma, cb, cr };
    }

    let sub_x = usize::from(sequence.color_config.subsampling_x);
    let sub_y = usize::from(sequence.color_config.subsampling_y);
    let chroma_w = if sub_x != 0 { 44 } else { 82 };
    let chroma_h = if sub_y != 0 { 38 } else { 73 };
    let has_cb = !params.point_cb_value.is_empty() || params.chroma_scaling_from_luma;
    let has_cr = !params.point_cr_value.is_empty() || params.chroma_scaling_from_luma;

    fill_chroma_noise(
        &mut cb,
        (chroma_w, chroma_h),
        params.grain_seed ^ 0xb524,
        has_cb,
        scale_shift,
    );
    fill_chroma_noise(
        &mut cr,
        (chroma_w, chroma_h),
        params.grain_seed ^ 0x49d8,
        has_cr,
        scale_shift,
    );

    if has_cb || has_cr {
        for y in 3..chroma_h {
            for x in 3..(chroma_w - 3) {
                let (s0, s1) = ar_filter_chroma(
                    (&luma, &cb, &cr),
                    params,
                    (x, y),
                    (sub_x, sub_y),
                    (has_y, has_cb, has_cr),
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

    GrainPlanes { luma, cb, cr }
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

fn ar_filter_luma(luma: &[[i32; 82]; 73], coeffs: &[u8], x: usize, y: usize, lag: isize) -> i32 {
    let mut s = 0i32;
    let mut pos = 0usize;
    for dr in -lag..=0 {
        let ny = (y as isize + dr) as usize;
        for dc in -lag..=lag {
            if dr == 0 && dc == 0 {
                return s;
            }
            let nx = (x as isize + dc) as usize;
            s += luma[ny][nx] * (i32::from(coeffs[pos]) - 128);
            pos += 1;
        }
    }
    s
}

fn ar_filter_chroma(
    (luma, cb, cr): (&GrainGrid, &GrainGrid, &GrainGrid),
    params: &FilmGrainParams,
    (x, y): (usize, usize),
    (sub_x, sub_y): (usize, usize),
    (has_y, has_cb, has_cr): (bool, bool, bool),
) -> (i32, i32) {
    let lag = isize::from(params.ar_coeff_lag);
    let coeff = |has: bool, coeffs: &[u8], idx: usize| {
        if has { i32::from(coeffs[idx]) - 128 } else { 0 }
    };
    let mut s0 = 0i32;
    let mut s1 = 0i32;
    let mut pos = 0usize;
    for dr in -lag..=0 {
        let ny = (y as isize + dr) as usize;
        for dc in -lag..=lag {
            if dr == 0 && dc == 0 {
                if has_y {
                    let avg = luma_grain_avg(luma, x, y, sub_x, sub_y);
                    s0 += avg * coeff(has_cb, &params.ar_coeffs_cb_plus_128, pos);
                    s1 += avg * coeff(has_cr, &params.ar_coeffs_cr_plus_128, pos);
                }
                return (s0, s1);
            }
            let nx = (x as isize + dc) as usize;
            s0 += cb[ny][nx] * coeff(has_cb, &params.ar_coeffs_cb_plus_128, pos);
            s1 += cr[ny][nx] * coeff(has_cr, &params.ar_coeffs_cr_plus_128, pos);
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

/// 7.18.3.4
fn scaling_lookup(sequence: &SequenceHeader, params: &FilmGrainParams) -> [[i32; 256]; 3] {
    let num_planes = if sequence.color_config.mono_chrome {
        1
    } else {
        3
    };
    let mut luts = [[0i32; 256]; 3];
    for (plane, lut) in luts.iter_mut().enumerate().take(num_planes) {
        let (xs, ys) = if plane == 0 || params.chroma_scaling_from_luma {
            (&params.point_y_value, &params.point_y_scaling)
        } else if plane == 1 {
            (&params.point_cb_value, &params.point_cb_scaling)
        } else {
            (&params.point_cr_value, &params.point_cr_scaling)
        };
        if xs.is_empty() {
            continue;
        }
        let first_x = usize::from(xs[0]);
        let first_y = i32::from(ys[0]);
        lut[..first_x].fill(first_y);
        for i in 0..(xs.len() - 1) {
            let x0 = usize::from(xs[i]);
            let x1 = usize::from(xs[i + 1]);
            let y0 = i32::from(ys[i]);
            let y1 = i32::from(ys[i + 1]);
            let dx = (x1 - x0) as i32;
            let dy = y1 - y0;
            let delta = dy * ((65536 + (dx >> 1)) / dx);
            for x in 0..(x1 - x0) {
                lut[x0 + x] = y0 + ((x as i32 * delta + 32768) >> 16);
            }
        }
        let last_x = usize::from(xs[xs.len() - 1]);
        let last_y = i32::from(ys[ys.len() - 1]);
        lut[last_x..].fill(last_y);
    }
    luts
}

/// 7.18.3.5
fn add_noise(
    sequence: &SequenceHeader,
    params: &FilmGrainParams,
    grain: &GrainPlanes,
    luts: &[[i32; 256]; 3],
    bounds: (i32, i32),
    planes: &mut [Plane],
) {
    let w = planes[0].width;
    let h = planes[0].height;
    let num_planes = if sequence.color_config.mono_chrome {
        1
    } else {
        3
    };
    let sub_x = usize::from(sequence.color_config.subsampling_x);
    let sub_y = usize::from(sequence.color_config.subsampling_y);

    let noise_image = build_noise_image(params, grain, bounds, (w, h), (num_planes, sub_x, sub_y));
    blend_noise(sequence, params, luts, &noise_image, (w, h), planes);
}

fn build_noise_image(
    params: &FilmGrainParams,
    grain: &GrainPlanes,
    bounds: (i32, i32),
    (w, h): (usize, usize),
    (num_planes, sub_x, sub_y): (usize, usize, usize),
) -> [Vec<i32>; 3] {
    let half_w = w.div_ceil(2);
    let half_h = h.div_ceil(2);
    let num_stripes = half_h.div_ceil(16);

    let mut stripes: [Vec<i32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut stripe_w = [0usize; 3];
    let mut stripe_h = [0usize; 3];
    for plane in 0..num_planes {
        let p_sub_x = if plane > 0 { sub_x } else { 0 };
        let p_sub_y = if plane > 0 { sub_y } else { 0 };
        let sw = (half_w.next_multiple_of(16) << (1 - p_sub_x)) + (2 >> p_sub_x);
        let sh = 34 >> p_sub_y;
        stripe_w[plane] = sw;
        stripe_h[plane] = sh;
        stripes[plane] = vec![0i32; num_stripes * sh * sw];
    }

    for luma_num in 0..num_stripes {
        let mut reg = params.grain_seed;
        reg ^= (((luma_num * 37 + 178) & 255) as u16) << 8;
        reg ^= ((luma_num * 173 + 105) & 255) as u16;
        let mut x = 0;
        while x < half_w {
            let rand = get_random_number(&mut reg, 8);
            let off_x = rand >> 4;
            let off_y = rand & 15;
            for plane in 0..num_planes {
                let p_sub_x = if plane > 0 { sub_x } else { 0 };
                let p_sub_y = if plane > 0 { sub_y } else { 0 };
                let src = match plane {
                    0 => &grain.luma,
                    1 => &grain.cb,
                    _ => &grain.cr,
                };
                let base = luma_num * stripe_h[plane] * stripe_w[plane];
                fill_noise_block(
                    &mut stripes[plane][base..],
                    stripe_w[plane],
                    src,
                    (x, off_x, off_y),
                    (p_sub_x, p_sub_y),
                    params.overlap_flag,
                    bounds,
                );
            }
            x += 16;
        }
    }

    let mut image: [Vec<i32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for plane in 0..num_planes {
        let p_sub_x = if plane > 0 { sub_x } else { 0 };
        let p_sub_y = if plane > 0 { sub_y } else { 0 };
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
                (i, p_sub_y, params.overlap_flag),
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
    (x, off_x, off_y): (usize, usize, usize),
    (sub_x, sub_y): (usize, usize),
    overlap: bool,
    (grain_min, grain_max): (i32, i32),
) {
    let po_x = if sub_x != 0 { 6 + off_x } else { 9 + off_x * 2 };
    let po_y = if sub_y != 0 { 6 + off_y } else { 9 + off_y * 2 };
    let bh = 34 >> sub_y;
    let bw = 34 >> sub_x;
    let dst_x = if sub_x == 0 { x * 2 } else { x };

    for i in 0..bh {
        let row = i * sw + dst_x;
        for j in 0..bw {
            let mut g = src[po_y + i][po_x + j];
            if overlap && x > 0 && sub_x == 0 && j < 2 {
                let old = stripe[row + j];
                g = if j == 0 {
                    old * 27 + g * 17
                } else {
                    old * 17 + g * 27
                };
                g = round2(g, 5).clamp(grain_min, grain_max);
            } else if overlap && x > 0 && sub_x != 0 && j == 0 {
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
    (i, sub_y, overlap): (usize, usize, bool),
    (grain_min, grain_max): (i32, i32),
) {
    let v_blend =
        overlap && prev_row.is_some() && ((sub_y == 0 && i < 2) || (sub_y != 0 && i == 0));
    let Some(prev) = prev_row else {
        dst.copy_from_slice(&stripes[cur_row..cur_row + dst.len()]);
        return;
    };
    if !v_blend {
        dst.copy_from_slice(&stripes[cur_row..cur_row + dst.len()]);
        return;
    }
    let (w_old, w_new) = if sub_y != 0 {
        (23, 22)
    } else if i == 0 {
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
    let bit_depth = sequence.color_config.bit_depth;
    let bd_shift = u32::from(bit_depth - 8);
    let (min_val, max_luma, max_chroma) = if params.clip_to_restricted_range {
        let max_y = 235i32 << bd_shift;
        let max_uv = if sequence.color_config.matrix_coefficients == MC_IDENTITY {
            max_y
        } else {
            240i32 << bd_shift
        };
        (16i32 << bd_shift, max_y, max_uv)
    } else {
        let max_v = (256i32 << bd_shift) - 1;
        (0, max_v, max_v)
    };
    let scaling_shift = u32::from(params.grain_scaling_minus_8 + 8);

    if !sequence.color_config.mono_chrome {
        let sub_x = usize::from(sequence.color_config.subsampling_x);
        let sub_y = usize::from(sequence.color_config.subsampling_y);
        let cw = (w + sub_x) >> sub_x;
        let ch = (h + sub_y) >> sub_y;
        let has_cb = !params.point_cb_value.is_empty() || params.chroma_scaling_from_luma;
        let has_cr = !params.point_cr_value.is_empty() || params.chroma_scaling_from_luma;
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
                        (params.cb_mult, params.cb_luma_mult, params.cb_offset),
                        (bit_depth, scaling_shift, min_val, max_chroma),
                    );
                }
                if has_cr {
                    v_samples[row + x] = blend_chroma_sample(
                        i32::from(v_samples[row + x]),
                        avg_luma,
                        noise_image[2][row + x],
                        &luts[2],
                        params.chroma_scaling_from_luma,
                        (params.cr_mult, params.cr_luma_mult, params.cr_offset),
                        (bit_depth, scaling_shift, min_val, max_chroma),
                    );
                }
            }
        }
    }

    if !params.point_y_value.is_empty() {
        let y_samples = &mut planes[0].samples;
        for (i, sample) in y_samples.iter_mut().enumerate() {
            let orig = i32::from(*sample);
            let scale = scale_lut(&luts[0], orig, bit_depth);
            let noise = round2(scale * noise_image[0][i], scaling_shift);
            *sample = (orig + noise).clamp(min_val, max_luma) as u16;
        }
    }
}

fn blend_chroma_sample(
    orig: i32,
    avg_luma: i32,
    noise_val: i32,
    lut: &[i32; 256],
    from_luma: bool,
    (mult, luma_mult, offset): (u8, u8, u16),
    (bit_depth, scaling_shift, min_val, max_chroma): (u8, u32, i32, i32),
) -> u16 {
    let merged = if from_luma {
        avg_luma
    } else {
        let combined = avg_luma * (i32::from(luma_mult) - 128) + orig * (i32::from(mult) - 128);
        let v = (combined >> 6) + ((i32::from(offset) - 256) << (bit_depth - 8));
        i32::from(clip1(v, bit_depth))
    };
    let noise = round2(scale_lut(lut, merged, bit_depth) * noise_val, scaling_shift);
    (orig + noise).clamp(min_val, max_chroma) as u16
}

fn scale_lut(lut: &[i32; 256], index: i32, bit_depth: u8) -> i32 {
    let shift = u32::from(bit_depth - 8);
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
