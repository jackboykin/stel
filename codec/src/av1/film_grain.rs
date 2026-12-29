//! 7.18.3: film grain synthesis process.

use alloc::sync::Arc;
use alloc::vec;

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

fn overlapped(old: i32, new: i32, (sub, at): (usize, usize), (min, max): (i32, i32)) -> i32 {
    let (of_old, of_new) = match (sub, at) {
        (0, 0) => (27, 17),
        (0, _) => (17, 27),
        _ => (23, 22),
    };
    round2(old * of_old + new * of_new, 5).clamp(min, max)
}

fn fill_noise_stripe(
    stripe: &mut [i32],
    width: usize,
    grain: &GrainGrid,
    params: &FilmGrainParams,
    (sub_x, sub_y): (usize, usize),
    luma_num: usize,
    bounds: (i32, i32),
) {
    let mut reg = params.grain_seed as u16;
    reg ^= (((luma_num * 37 + 178) & 255) as u16) << 8;
    reg ^= ((luma_num * 173 + 105) & 255) as u16;
    for x in (0..width - (2 >> sub_x)).step_by(32 >> sub_x) {
        let rand = get_random_number(&mut reg, 8);
        let offset = |of: usize, sub| if sub == 0 { 9 + of * 2 } else { 6 + of };
        let (offset_x, offset_y) = (offset(rand >> 4, sub_x), offset(rand & 15, sub_y));
        for (row, grain) in stripe.chunks_mut(width).zip(&grain[offset_y..]) {
            let block = row[x..].iter_mut().zip(&grain[offset_x..][..34 >> sub_x]);
            for (j, (noise, &g)) in block.enumerate() {
                let over = params.overlap_flag && x > 0 && j < 2 >> sub_x;
                *noise = if over {
                    overlapped(*noise, g, (sub_x, j), bounds)
                } else {
                    g
                };
            }
        }
    }
}

fn add_noise(
    sequence: &SequenceHeader,
    params: &FilmGrainParams,
    tables: &GrainTables,
    bounds: (i32, i32),
    planes: &mut [Arc<Plane>],
) {
    let bit_depth = sequence.bit_depth;
    let bd_shift = (bit_depth - 8) as u32;
    // Chroma is scaled by luma before its noise, so luma goes last.
    for (plane, of) in params.planes().iter().enumerate().rev() {
        if plane >= planes.len() || !of.active {
            continue;
        }
        let clip = if !params.clip_to_restricted_range {
            (0, (256i32 << bd_shift) - 1)
        } else if plane == 0 || sequence.matrix_coefficients == MC_IDENTITY {
            (16i32 << bd_shift, 235i32 << bd_shift)
        } else {
            (16i32 << bd_shift, 240i32 << bd_shift)
        };
        let blend = Blend {
            of,
            lut: &tables.scaling[plane],
            shift: (params.grain_scaling_minus_8 + 8) as u32,
            sub_x: usize::from(sequence.subsampling_x),
            bit_depth,
            clip,
        };
        let sub_x = usize::from(plane > 0 && sequence.subsampling_x);
        let sub_y = usize::from(plane > 0 && sequence.subsampling_y);
        let (before, target) = planes.split_at_mut(plane);
        let luma = before.first();
        let target = Arc::make_mut(&mut target[0]);
        let width = target.width;
        let step = 32 >> sub_y;
        let stripe_width = width.next_multiple_of(32 >> sub_x) + (2 >> sub_x);
        let mut stripe = vec![0; stripe_width * (34 >> sub_y)];
        let mut last = stripe.clone();
        for (luma_num, rows) in target.samples.chunks_mut(width * step).enumerate() {
            core::mem::swap(&mut stripe, &mut last);
            let grain = &tables.grain[plane];
            let subs = (sub_x, sub_y);
            fill_noise_stripe(
                &mut stripe,
                stripe_width,
                grain,
                params,
                subs,
                luma_num,
                bounds,
            );
            if params.overlap_flag && luma_num > 0 {
                let ended = last[step * stripe_width..].iter();
                for (at, (new, &old)) in stripe.iter_mut().zip(ended).enumerate() {
                    *new = overlapped(old, *new, (sub_y, at / stripe_width), bounds);
                }
            }
            let noise = stripe.chunks(stripe_width);
            for (i, (row, noise)) in rows.chunks_mut(width).zip(noise).enumerate() {
                let y = (luma_num * step + i) << sub_y;
                blend.row(
                    row,
                    noise,
                    luma.map(|luma| &luma.samples[y * luma.width..][..luma.width]),
                );
            }
        }
    }
}

struct Blend<'a> {
    of: &'a PlaneGrain<'a>,
    lut: &'a [i32; 256],
    shift: u32,
    sub_x: usize,
    bit_depth: i32,
    clip: (i32, i32),
}

impl Blend<'_> {
    fn row(&self, row: &mut [u16], noise: &[i32], luma: Option<&[u16]>) {
        for (x, (sample, noise)) in row.iter_mut().zip(noise).enumerate() {
            let orig = i32::from(*sample);
            let merged = luma.map_or(orig, |luma| {
                let luma_x = x << self.sub_x;
                let next_x = (luma_x + self.sub_x).min(luma.len() - 1);
                let avg_luma = round2(i32::from(luma[luma_x]) + i32::from(luma[next_x]), 1);
                self.of.merged(avg_luma, orig, self.bit_depth)
            });
            let scale = scale_lut(self.lut, merged, self.bit_depth);
            let (min, max) = self.clip;
            *sample = (orig + round2(scale * noise, self.shift)).clamp(min, max) as u16;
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
