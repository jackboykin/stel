use super::frame::PicturePlane;
use super::macroblock::MbType;
use super::slice::PredWeightTable;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct NeighbourMotion {
    pub available: bool,
    pub mv: [i32; 2],
    pub ref_idx: i8,
}

impl NeighbourMotion {
    pub(super) const UNAVAILABLE: Self = Self {
        available: false,
        mv: [0, 0],
        ref_idx: -1,
    };
}

pub(super) fn luma_mv_pred(
    mb_type: MbType,
    mb_part_idx: usize,
    a: NeighbourMotion,
    b: NeighbourMotion,
    c: NeighbourMotion,
    ref_idx: i8,
) -> [i32; 2] {
    match (mb_type, mb_part_idx) {
        (
            MbType::Inter {
                width: 16,
                height: 8,
                ..
            },
            0,
        ) if b.ref_idx == ref_idx => b.mv,
        (
            MbType::Inter {
                width: 16,
                height: 8,
                ..
            },
            1,
        ) if a.ref_idx == ref_idx => a.mv,
        (
            MbType::Inter {
                width: 8,
                height: 16,
                ..
            },
            0,
        ) if a.ref_idx == ref_idx => a.mv,
        (
            MbType::Inter {
                width: 8,
                height: 16,
                ..
            },
            1,
        ) if c.ref_idx == ref_idx => c.mv,
        _ => median_mv_pred(a, b, c, ref_idx),
    }
}

pub(super) fn median_mv_pred(
    a: NeighbourMotion,
    mut b: NeighbourMotion,
    mut c: NeighbourMotion,
    ref_idx: i8,
) -> [i32; 2] {
    if !b.available && !c.available && a.available {
        b = a;
        c = a;
    }
    match [
        a.ref_idx == ref_idx,
        b.ref_idx == ref_idx,
        c.ref_idx == ref_idx,
    ] {
        [true, false, false] => a.mv,
        [false, true, false] => b.mv,
        [false, false, true] => c.mv,
        _ => [0, 1].map(|i| median(a.mv[i], b.mv[i], c.mv[i])),
    }
}

fn median(a: i32, b: i32, c: i32) -> i32 {
    a + b + c - a.min(b).min(c) - a.max(b).max(c)
}

pub(super) fn min_positive(x: i8, y: i8) -> i8 {
    if x >= 0 && y >= 0 { x.min(y) } else { x.max(y) }
}

pub(super) fn dist_scale_factor(curr_poc: i32, poc0: i32, poc1: i32) -> i32 {
    let tb = (i64::from(curr_poc) - i64::from(poc0)).clamp(-128, 127) as i32;
    let td = (i64::from(poc1) - i64::from(poc0)).clamp(-128, 127) as i32;
    let tx = (16384 + (td / 2).abs()) / td;
    ((tb * tx + 32) >> 6).clamp(-1024, 1023)
}

pub(super) fn temporal_direct_mvs(
    mv_col: [i32; 2],
    curr_poc: i32,
    poc0: i32,
    poc1: i32,
    pic0_long_term: bool,
) -> [[i32; 2]; 2] {
    if pic0_long_term || poc1 == poc0 {
        return [mv_col, [0, 0]];
    }
    let scale = dist_scale_factor(curr_poc, poc0, poc1);
    let mv_l0 = [
        (scale * mv_col[0] + 128) >> 8,
        (scale * mv_col[1] + 128) >> 8,
    ];
    let mv_l1 = [mv_l0[0] - mv_col[0], mv_l0[1] - mv_col[1]];
    [mv_l0, mv_l1]
}

pub(super) fn chroma_mv(
    mv: [i32; 2],
    chroma_array_type: u8,
    current_field: Option<bool>,
    ref_fields: [bool; 2],
) -> [i32; 2] {
    let dy = match (chroma_array_type, current_field, ref_fields) {
        (1, Some(true), [true, false]) => 2,
        (1, Some(false), [false, true]) => -2,
        _ => 0,
    };
    [mv[0], mv[1] + dy]
}

fn six_tap(s: [i32; 6]) -> i32 {
    s[0] - 5 * s[1] + 20 * s[2] + 20 * s[3] - 5 * s[4] + s[5]
}

pub(super) fn interpolate_luma(
    plane: PicturePlane<'_>,
    (x_int, y_int): (i32, i32),
    (x_frac, y_frac): (i32, i32),
    (width, height): (usize, usize),
    bit_depth: u8,
    out: &mut [[i32; 16]; 16],
) {
    let max = (1 << bit_depth) - 1;
    let h6 = |x: i32, y: i32| {
        six_tap([
            plane.at(x - 2, y),
            plane.at(x - 1, y),
            plane.at(x, y),
            plane.at(x + 1, y),
            plane.at(x + 2, y),
            plane.at(x + 3, y),
        ])
    };
    let v6 = |x: i32, y: i32| {
        six_tap([
            plane.at(x, y - 2),
            plane.at(x, y - 1),
            plane.at(x, y),
            plane.at(x, y + 1),
            plane.at(x, y + 2),
            plane.at(x, y + 3),
        ])
    };
    let round_half = |v: i32| ((v + 16) >> 5).clamp(0, max);

    match (x_frac, y_frac) {
        (0, 0) => {
            for (y, row) in out.iter_mut().take(height).enumerate() {
                let yi = y_int + y as i32;
                for (x, dst) in row.iter_mut().take(width).enumerate() {
                    *dst = plane.at(x_int + x as i32, yi);
                }
            }
        }
        (_, 0) => {
            for (y, row) in out.iter_mut().take(height).enumerate() {
                let yi = y_int + y as i32;
                for (x, dst) in row.iter_mut().take(width).enumerate() {
                    let xi = x_int + x as i32;
                    let b = round_half(h6(xi, yi));
                    *dst = match x_frac {
                        1 => (plane.at(xi, yi) + b + 1) >> 1,
                        2 => b,
                        _ => (plane.at(xi + 1, yi) + b + 1) >> 1,
                    };
                }
            }
        }
        (0, _) => {
            for (y, row) in out.iter_mut().take(height).enumerate() {
                let yi = y_int + y as i32;
                for (x, dst) in row.iter_mut().take(width).enumerate() {
                    let xi = x_int + x as i32;
                    let h = round_half(v6(xi, yi));
                    *dst = match y_frac {
                        1 => (plane.at(xi, yi) + h + 1) >> 1,
                        2 => h,
                        _ => (plane.at(xi, yi + 1) + h + 1) >> 1,
                    };
                }
            }
        }
        (1 | 3, 1 | 3) => {
            let hy = i32::from(y_frac == 3);
            let vx = i32::from(x_frac == 3);
            for (y, row) in out.iter_mut().take(height).enumerate() {
                let yi = y_int + y as i32;
                for (x, dst) in row.iter_mut().take(width).enumerate() {
                    let xi = x_int + x as i32;
                    let hor = round_half(h6(xi, yi + hy));
                    let ver = round_half(v6(xi + vx, yi));
                    *dst = (hor + ver + 1) >> 1;
                }
            }
        }
        _ => {
            let mut tmp = [[0i32; 16]; 21];
            for (ry, row) in tmp.iter_mut().take(height + 5).enumerate() {
                let yi = y_int + ry as i32 - 2;
                for (x, dst) in row.iter_mut().take(width).enumerate() {
                    *dst = h6(x_int + x as i32, yi);
                }
            }
            for (y, row) in out.iter_mut().take(height).enumerate() {
                let yi = y_int + y as i32;
                for (x, dst) in row.iter_mut().take(width).enumerate() {
                    let j1 = six_tap([
                        tmp[y][x],
                        tmp[y + 1][x],
                        tmp[y + 2][x],
                        tmp[y + 3][x],
                        tmp[y + 4][x],
                        tmp[y + 5][x],
                    ]);
                    let j = ((j1 + 512) >> 10).clamp(0, max);
                    *dst = match (x_frac, y_frac) {
                        (2, 2) => j,
                        (2, 1) => (round_half(tmp[y + 2][x]) + j + 1) >> 1,
                        (2, 3) => (round_half(tmp[y + 3][x]) + j + 1) >> 1,
                        (1, 2) => (round_half(v6(x_int + x as i32, yi)) + j + 1) >> 1,
                        _ => (round_half(v6(x_int + x as i32 + 1, yi)) + j + 1) >> 1,
                    };
                }
            }
        }
    }
}

pub(super) fn interpolate_chroma(
    plane: PicturePlane<'_>,
    (x_int, y_int): (i32, i32),
    (x_frac, y_frac): (i32, i32),
    (width, height): (usize, usize),
    out: &mut [[i32; 16]; 16],
) {
    let w00 = (8 - x_frac) * (8 - y_frac);
    let w10 = x_frac * (8 - y_frac);
    let w01 = (8 - x_frac) * y_frac;
    let w11 = x_frac * y_frac;
    for (y, row) in out.iter_mut().take(height).enumerate() {
        let yi = y_int + y as i32;
        for (x, dst) in row.iter_mut().take(width).enumerate() {
            let xi = x_int + x as i32;
            let a = plane.at(xi, yi);
            let b = plane.at(xi + 1, yi);
            let c = plane.at(xi, yi + 1);
            let d = plane.at(xi + 1, yi + 1);
            *dst = (w00 * a + w10 * b + w01 * c + w11 * d + 32) >> 6;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PredWeights {
    pub log_wd: u8,
    pub w: [i32; 2],
    pub o: [i32; 2],
}

impl PredWeights {
    pub(super) fn explicit(
        table: &PredWeightTable,
        component: usize,
        ref_idx: [i8; 2],
        bit_depth: u8,
    ) -> Self {
        let log_wd = if component == 0 {
            table.luma_log2_weight_denom
        } else {
            table.chroma_log2_weight_denom
        };
        let shift = bit_depth - 8;
        let default_w = 1i32 << log_wd;
        let mut w = [default_w; 2];
        let mut o = [0; 2];
        for list in 0..2 {
            let Ok(idx) = usize::try_from(ref_idx[list]) else {
                continue;
            };
            let Some(entry) = table.weights[list].get(idx) else {
                continue;
            };
            let weight = if component == 0 {
                entry.luma
            } else {
                entry.chroma.map(|chroma| chroma[component - 1])
            };
            if let Some(weight) = weight {
                w[list] = i32::from(weight.weight);
                o[list] = i32::from(weight.offset) << shift;
            }
        }
        Self { log_wd, w, o }
    }

    pub(super) fn implicit(curr_poc: i32, poc0: i32, poc1: i32, long_term: bool) -> Self {
        let w = if long_term || poc1 == poc0 {
            [32, 32]
        } else {
            let w1 = dist_scale_factor(curr_poc, poc0, poc1) >> 2;
            if (-64..=128).contains(&w1) {
                [64 - w1, w1]
            } else {
                [32, 32]
            }
        };
        Self {
            log_wd: 5,
            w,
            o: [0, 0],
        }
    }

    pub(super) fn apply(self, pred_flag: [bool; 2], p0: i32, p1: i32, bit_depth: u8) -> i32 {
        let max = (1 << bit_depth) - 1;
        let uni = |p: i32, w: i32, o: i32| {
            let scaled = if self.log_wd >= 1 {
                (p * w + (1 << (self.log_wd - 1))) >> self.log_wd
            } else {
                p * w
            };
            (scaled + o).clamp(0, max)
        };
        match pred_flag {
            [true, false] => uni(p0, self.w[0], self.o[0]),
            [false, true] => uni(p1, self.w[1], self.o[1]),
            [true, true] => (((p0 * self.w[0] + p1 * self.w[1] + (1 << self.log_wd))
                >> (self.log_wd + 1))
                + ((self.o[0] + self.o[1] + 1) >> 1))
                .clamp(0, max),
            [false, false] => 0,
        }
    }
}

pub(super) fn default_weight(pred_flag: [bool; 2], p0: i32, p1: i32) -> i32 {
    match pred_flag {
        [true, false] => p0,
        [false, true] => p1,
        [true, true] => (p0 + p1 + 1) >> 1,
        [false, false] => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::super::frame::PicturePlane;
    use super::super::macroblock::{MbType, PredMode};
    use super::{
        NeighbourMotion, PredWeights, chroma_mv, default_weight, dist_scale_factor,
        interpolate_chroma, interpolate_luma, luma_mv_pred, median_mv_pred, min_positive,
        temporal_direct_mvs,
    };

    fn nb(mv: [i32; 2], ref_idx: i8) -> NeighbourMotion {
        NeighbourMotion {
            available: true,
            mv,
            ref_idx,
        }
    }

    #[test]
    fn mv_prediction_handles_directional_single_ref_and_median() {
        let a = nb([10, 20], 0);
        let b = nb([30, -4], 1);
        let c = nb([20, 8], 1);
        assert_eq!(median_mv_pred(a, b, c, 0), [10, 20]);
        assert_eq!(median_mv_pred(a, b, c, 1), [20, 8]);
        let un = NeighbourMotion::UNAVAILABLE;
        assert_eq!(median_mv_pred(a, un, un, 1), [10, 20]);
        let p16x8 = MbType::Inter {
            width: 16,
            height: 8,
            pred_mode: [PredMode::L0; 2],
        };
        assert_eq!(luma_mv_pred(p16x8, 0, a, b, c, 1), [30, -4]);
        assert_eq!(luma_mv_pred(p16x8, 1, a, b, c, 0), [10, 20]);
        let p8x16 = MbType::Inter {
            width: 8,
            height: 16,
            pred_mode: [PredMode::L0; 2],
        };
        assert_eq!(luma_mv_pred(p8x16, 1, a, b, c, 1), [20, 8]);
    }

    #[test]
    fn chroma_mv_adjusts_opposite_field_parities_in_420() {
        assert_eq!(chroma_mv([4, 10], 1, Some(true), [true, false]), [4, 12]);
        assert_eq!(chroma_mv([4, 10], 1, Some(false), [false, true]), [4, 8]);
        assert_eq!(chroma_mv([4, 10], 1, Some(true), [false, true]), [4, 10]);
        assert_eq!(chroma_mv([4, 10], 2, Some(true), [true, false]), [4, 10]);
        assert_eq!(chroma_mv([4, 10], 1, None, [true, true]), [4, 10]);
    }

    #[test]
    fn luma_interpolation_matches_six_tap_and_quarter_pel() {
        let mut samples = [0u16; 64];
        for y in 0..8 {
            for x in 0..8 {
                samples[y * 8 + x] = (10 * x + 20 * y) as u16;
            }
        }
        let plane = PicturePlane::from_slice(&samples, 8, 8);
        let mut out = [[0; 16]; 16];
        let at = |xf, yf, out: &mut [[i32; 16]; 16]| {
            interpolate_luma(plane, (3, 3), (xf, yf), (1, 1), 8, out);
            out[0][0]
        };
        let expected = [
            ((0, 0), 90),
            ((2, 0), 95),
            ((1, 0), 93),
            ((3, 0), 98),
            ((0, 2), 100),
            ((0, 1), 95),
            ((0, 3), 105),
            ((2, 2), 105),
            ((1, 1), 98),
            ((3, 1), 103),
            ((1, 3), 108),
            ((3, 3), 113),
            ((2, 1), 100),
            ((2, 3), 110),
            ((1, 2), 103),
            ((3, 2), 108),
        ];
        for ((xf, yf), value) in expected {
            assert_eq!(at(xf, yf, &mut out), value, "at ({xf}, {yf})");
        }

        let step = [0u16, 0, 0, 255, 255, 255];
        let plane = PicturePlane::from_slice(&step, 6, 1);
        interpolate_luma(plane, (2, 0), (2, 0), (1, 1), 8, &mut out);
        assert_eq!(out[0][0], 128);
        interpolate_luma(plane, (3, 0), (2, 0), (1, 1), 8, &mut out);
        assert_eq!(out[0][0], 255);
    }

    #[test]
    fn chroma_interpolation_and_weighting_follow_equations() {
        let samples = [10u16, 20, 30, 50];
        let plane = PicturePlane::from_slice(&samples, 2, 2);
        let mut out = [[0; 16]; 16];
        interpolate_chroma(plane, (0, 0), (2, 4), (1, 1), &mut out);
        assert_eq!(out[0][0], 24);

        let w = PredWeights {
            log_wd: 5,
            w: [40, 24],
            o: [10, -5],
        };
        assert_eq!(w.apply([true, false], 100, 0, 8), 135);
        assert_eq!(w.apply([true, true], 100, 50, 8), 84);
        assert_eq!(default_weight([true, true], 100, 51), 76);
    }

    #[test]
    fn direct_and_implicit_weights_follow_poc_scaling() {
        assert_eq!(min_positive(-1, -1), -1);
        assert_eq!(min_positive(-1, 2), 2);
        assert_eq!(min_positive(3, 1), 1);

        assert_eq!(dist_scale_factor(2, 0, 8), 64);
        assert_eq!(
            temporal_direct_mvs([40, -20], 2, 0, 8, false),
            [[10, -5], [-30, 15]]
        );
        assert_eq!(
            temporal_direct_mvs([40, -20], 2, 0, 8, true),
            [[40, -20], [0, 0]]
        );
        assert_eq!(
            PredWeights::implicit(2, 0, 8, false),
            PredWeights {
                log_wd: 5,
                w: [48, 16],
                o: [0, 0],
            }
        );
        assert_eq!(PredWeights::implicit(2, 4, 4, false).w, [32, 32]);
        assert_eq!(PredWeights::implicit(2, 0, 8, true).w, [32, 32]);
    }
}
