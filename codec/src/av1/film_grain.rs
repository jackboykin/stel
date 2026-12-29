//! 7.18.3: film grain synthesis process.

use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use super::super::Plane;
use super::math::{clip1, round2};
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
    planes: &mut [Arc<Plane>],
) {
    if !params.apply_grain {
        return;
    }
    let tables = grain_tables(sequence, params);
    let range = grain_range(sequence.bit_depth);
    add_noise(sequence, params, &tables, range, planes);
}

struct PlaneGrain<'a> {
    seed: u16,
    active: bool,
    points: (&'a [i32], &'a [i32]),
    from_luma: bool,
    coeffs_plus_128: &'a [i32],
    mult: i32,
    luma_mult: i32,
    offset: i32,
}

impl PlaneGrain<'_> {
    fn merged(&self, avg_luma: i32, orig: i32, bit_depth: i32) -> i32 {
        if self.from_luma {
            return avg_luma;
        }
        let combined = avg_luma * (self.luma_mult - 128) + orig * (self.mult - 128);
        let v = (combined >> 6) + ((self.offset - 256) << (bit_depth - 8));
        clip1(v, bit_depth).into()
    }
}

impl FilmGrainParams {
    fn planes(&self) -> [PlaneGrain<'_>; 3] {
        let seed = self.grain_seed as u16;
        let from_luma = self.chroma_scaling_from_luma;
        let y = self.num_y_points as usize;
        let cb = self.num_cb_points as usize;
        let cr = self.num_cr_points as usize;
        let luma = (&self.point_y_value[..y], &self.point_y_scaling[..y]);
        [
            PlaneGrain {
                seed,
                active: y > 0,
                points: luma,
                from_luma,
                coeffs_plus_128: &self.ar_coeffs_y_plus_128,
                mult: 0,
                luma_mult: 0,
                offset: 0,
            },
            PlaneGrain {
                seed: seed ^ 0xb524,
                active: cb > 0 || from_luma,
                points: if from_luma {
                    luma
                } else {
                    (&self.point_cb_value[..cb], &self.point_cb_scaling[..cb])
                },
                from_luma,
                coeffs_plus_128: &self.ar_coeffs_cb_plus_128,
                mult: self.cb_mult,
                luma_mult: self.cb_luma_mult,
                offset: self.cb_offset,
            },
            PlaneGrain {
                seed: seed ^ 0x49d8,
                active: cr > 0 || from_luma,
                points: if from_luma {
                    luma
                } else {
                    (&self.point_cr_value[..cr], &self.point_cr_scaling[..cr])
                },
                from_luma,
                coeffs_plus_128: &self.ar_coeffs_cr_plus_128,
                mult: self.cr_mult,
                luma_mult: self.cr_luma_mult,
                offset: self.cr_offset,
            },
        ]
    }
}

/// 7.18.3.3
fn generate_grain(
    color: &SequenceHeader,
    params: &FilmGrainParams,
    (grain_min, grain_max): (i32, i32),
) -> [GrainGrid; 3] {
    let scale_shift = (12 - color.bit_depth + params.grain_scale_shift) as u32;
    let ar_shift = (params.ar_coeff_shift_minus_6 + 6) as u32;
    let lag = params.ar_coeff_lag as usize;
    let mut grids = [[[0i32; 82]; 73]; 3];
    let planes = params.planes();
    for plane in (0..color.num_planes as usize).filter(|&plane| planes[plane].active) {
        let of = &planes[plane];
        let sub_x = usize::from(plane > 0 && color.subsampling_x);
        let sub_y = usize::from(plane > 0 && color.subsampling_y);
        let (w, h) = ([82, 44][sub_x], [73, 38][sub_y]);
        let mut reg = of.seed;
        for cell in grids[plane][..h].iter_mut().flat_map(|row| &mut row[..w]) {
            let g = tables_defs::GAUSSIAN_SEQUENCE[get_random_number(&mut reg, 11)];
            *cell = round2(g.into(), scale_shift);
        }
        let (before, at_luma) = of.coeffs_plus_128.split_at(2 * lag * (lag + 1));
        for y in 3..h {
            for x in 3..w - 3 {
                let mut s = 0;
                for (row, coeffs) in before.chunks(2 * lag + 1).enumerate() {
                    let cells = &grids[plane][y - lag + row][x - lag..];
                    let products = cells.iter().zip(coeffs).map(|(cell, c)| cell * (c - 128));
                    s += products.sum::<i32>();
                }
                if plane > 0 && planes[0].active {
                    let avg = luma_grain_avg(&grids[0], (x, y), (sub_x, sub_y));
                    s += avg * (at_luma[0] - 128);
                }
                let cell = &mut grids[plane][y][x];
                *cell = (*cell + round2(s, ar_shift)).clamp(grain_min, grain_max);
            }
        }
    }
    grids
}

fn luma_grain_avg(luma: &GrainGrid, (x, y): (usize, usize), (sub_x, sub_y): (usize, usize)) -> i32 {
    let luma_x = ((x - 3) << sub_x) + 3;
    let luma_y = ((y - 3) << sub_y) + 3;
    let rows = &luma[luma_y..=luma_y + sub_y];
    let sum = rows.iter().flat_map(|row| &row[luma_x..=luma_x + sub_x]);
    round2(sum.sum(), (sub_x + sub_y) as u32)
}

/// 7.18.3.4
fn scaling_lookup(color: &SequenceHeader, params: &FilmGrainParams) -> [[i32; 256]; 3] {
    let mut luts = [[0i32; 256]; 3];
    let planes = luts.iter_mut().zip(params.planes());
    for (lut, plane) in planes.take(color.num_planes as usize) {
        let (xs, ys) = plane.points;
        if xs.is_empty() {
            continue;
        }
        lut[..xs[0] as usize].fill(ys[0]);
        for (x, y) in xs.windows(2).zip(ys.windows(2)) {
            let dx = x[1] - x[0];
            let delta = (y[1] - y[0]) * ((65536 + (dx >> 1)) / dx);
            for step in 0..dx {
                lut[(x[0] + step) as usize] = y[0] + ((step * delta + 32768) >> 16);
            }
        }
        let last = xs.len() - 1;
        lut[xs[last] as usize..].fill(ys[last]);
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

/// 7.18.3.5
fn add_noise(
    sequence: &SequenceHeader,
    params: &FilmGrainParams,
    tables: &GrainTables,
    bounds: (i32, i32),
    planes: &mut [Arc<Plane>],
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
    blend_noise(sequence, params, &tables.scaling, &noise_image, w, planes);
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
    w: usize,
    planes: &mut [Arc<Plane>],
) {
    let bit_depth = sequence.bit_depth;
    let bd_shift = (bit_depth - 8) as u32;
    let scaling_shift = (params.grain_scaling_minus_8 + 8) as u32;
    // Chroma is scaled by luma before its noise, so luma goes last.
    for (plane, of) in params.planes().iter().enumerate().rev() {
        if plane >= planes.len() || !of.active {
            continue;
        }
        let (min, max) = if !params.clip_to_restricted_range {
            (0, (256i32 << bd_shift) - 1)
        } else if plane == 0 || sequence.matrix_coefficients == MC_IDENTITY {
            (16i32 << bd_shift, 235i32 << bd_shift)
        } else {
            (16i32 << bd_shift, 240i32 << bd_shift)
        };
        let (before, target) = planes.split_at_mut(plane);
        let sub_x = usize::from(sequence.subsampling_x);
        let sub_y = usize::from(sequence.subsampling_y);
        let target = Arc::make_mut(&mut target[0]);
        let width = target.width;
        let rows = target.samples.chunks_mut(width);
        for (y, (row, noise)) in rows.zip(noise_image[plane].chunks(width)).enumerate() {
            for (x, (sample, noise)) in row.iter_mut().zip(noise).enumerate() {
                let orig = i32::from(*sample);
                let merged = before.first().map_or(orig, |luma| {
                    let luma = &luma.samples[(y << sub_y) * w..][..w];
                    let luma_x = x << sub_x;
                    let next_x = (luma_x + sub_x).min(w - 1);
                    let avg_luma = round2(i32::from(luma[luma_x]) + i32::from(luma[next_x]), 1);
                    of.merged(avg_luma, orig, bit_depth)
                });
                let scale = scale_lut(&luts[plane], merged, bit_depth);
                let noise = round2(scale * noise, scaling_shift);
                *sample = (orig + noise).clamp(min, max) as u16;
            }
        }
    }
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
