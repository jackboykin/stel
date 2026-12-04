use super::sps::{ScalingList, ScalingMatrix};
use super::tables_defs::{
    DEFAULT_4X4_INTER, DEFAULT_4X4_INTRA, DEFAULT_8X8_INTER, DEFAULT_8X8_INTRA, LEVEL_SCALE_2,
    NORM_ADJUST_4X4, NORM_ADJUST_8X8, QP_C, SCAN_4X4, SCAN_8X8,
};

pub fn scaling_lists(
    seq: Option<&ScalingMatrix>,
    pic: Option<&ScalingMatrix>,
) -> ([[u8; 16]; 6], [[u8; 64]; 6]) {
    let seq_4x4 = match seq {
        None => [[16; 16]; 6],
        Some(m) => resolve_4x4(m, None),
    };
    let seq_8x8 = match seq {
        None => [[16; 64]; 6],
        Some(m) => resolve_8x8(m, None),
    };
    match pic {
        None => (seq_4x4, seq_8x8),
        Some(m) => {
            let rule_b = seq.is_some();
            (
                resolve_4x4(m, rule_b.then_some(&seq_4x4)),
                resolve_8x8(m, rule_b.then_some(&seq_8x8)),
            )
        }
    }
}

fn resolve_4x4(matrix: &ScalingMatrix, seq: Option<&[[u8; 16]; 6]>) -> [[u8; 16]; 6] {
    let mut out = [[16; 16]; 6];
    for i in 0..6 {
        let default = if i < 3 {
            DEFAULT_4X4_INTRA
        } else {
            DEFAULT_4X4_INTER
        };
        out[i] = match matrix.lists_4x4[i] {
            ScalingList::Coded(list) => list,
            ScalingList::Default => default,
            ScalingList::FallBack => match (i, seq) {
                (0 | 3, Some(seq)) => seq[i],
                (0 | 3, None) => default,
                _ => out[i - 1],
            },
        };
    }
    out
}

fn resolve_8x8(matrix: &ScalingMatrix, seq: Option<&[[u8; 64]; 6]>) -> [[u8; 64]; 6] {
    let mut out = [[16; 64]; 6];
    for j in 0..6 {
        let default = if j % 2 == 0 {
            DEFAULT_8X8_INTRA
        } else {
            DEFAULT_8X8_INTER
        };
        out[j] = match matrix.lists_8x8[j] {
            ScalingList::Coded(list) => list,
            ScalingList::Default => default,
            ScalingList::FallBack => match (j, seq) {
                (0 | 1, Some(seq)) => seq[j],
                (0 | 1, None) => default,
                _ => out[j - 2],
            },
        };
    }
    out
}

/// The weight the zig-zag scan (8.5.6) places at `c[i][j]` is at `4 * i + j`.
pub fn raster_4x4(list: &[u8; 16]) -> [u8; 16] {
    let mut c = [0; 16];
    for (&w, &at) in list.iter().zip(&SCAN_4X4[0]) {
        c[usize::from(at)] = w;
    }
    c
}

/// The weight the zig-zag scan (8.5.7) places at `c[i][j]` is at `8 * i + j`.
pub fn raster_8x8(list: &[u8; 64]) -> [u8; 64] {
    let mut c = [0; 64];
    for (&w, &at) in list.iter().zip(&SCAN_8X8[0]) {
        c[usize::from(at)] = w;
    }
    c
}

pub(super) fn inverse_scan_4x4(list: &[i32; 16], field: bool) -> [[i32; 4]; 4] {
    let mut c = [[0; 4]; 4];
    for (&value, &at) in list.iter().zip(&SCAN_4X4[usize::from(field)]) {
        c[usize::from(at / 4)][usize::from(at % 4)] = value;
    }
    c
}

pub(super) fn inverse_scan_8x8(list: &[i32], field: bool) -> [[i32; 8]; 8] {
    let mut c = [[0; 8]; 8];
    for (&value, &at) in list.iter().zip(&SCAN_8X8[usize::from(field)]) {
        c[usize::from(at / 8)][usize::from(at % 8)] = value;
    }
    c
}

pub(super) fn qp_c(qp_y: i32, qp_offset: i32, qp_bd_offset_c: i32) -> i32 {
    let qp_i = (qp_y + qp_offset).clamp(-qp_bd_offset_c, 51);
    match usize::try_from(qp_i - 30) {
        Ok(over) => QP_C[over].into(),
        Err(_) => qp_i,
    }
}

pub(super) type LevelScale4x4 = [[[i32; 4]; 4]; 6];

pub(super) fn level_scale_4x4(weight_scale_4x4: &[[i32; 4]; 4]) -> LevelScale4x4 {
    core::array::from_fn(|m| {
        core::array::from_fn(|i| {
            core::array::from_fn(|j| {
                let v = match (i % 2, j % 2) {
                    (0, 0) => 0,
                    (1, 1) => 1,
                    _ => 2,
                };
                weight_scale_4x4[i][j] * i32::from(NORM_ADJUST_4X4[m][v])
            })
        })
    })
}

pub(super) type LevelScale8x8 = [[[i32; 8]; 8]; 6];

pub(super) fn level_scale_8x8(weight_scale_8x8: &[[i32; 8]; 8]) -> LevelScale8x8 {
    core::array::from_fn(|m| {
        core::array::from_fn(|i| {
            core::array::from_fn(|j| {
                let v = match (i % 4, j % 4) {
                    (0, 0) => 0,
                    (1 | 3, 1 | 3) => 1,
                    (2, 2) => 2,
                    (0, 1 | 3) | (1 | 3, 0) => 3,
                    (0, 2) | (2, 0) => 4,
                    _ => 5,
                };
                weight_scale_8x8[i][j] * i32::from(NORM_ADJUST_8X8[m][v])
            })
        })
    })
}

pub(super) fn intra_16x16_dc(
    c: &[[i32; 4]; 4],
    qp: i32,
    level_scale_4x4: &LevelScale4x4,
) -> [[i32; 4]; 4] {
    let transform =
        |[a, b, c, d]: [i32; 4]| [a + b + c + d, a + b - c - d, a - b - c + d, a - b + c - d];
    let rows = c.map(transform);
    let mut f = [[0; 4]; 4];
    for j in 0..4 {
        let column = transform(core::array::from_fn(|i| rows[i][j]));
        for (f, value) in f.iter_mut().zip(column) {
            f[j] = value;
        }
    }
    let scale = level_scale_4x4[(qp % 6) as usize][0][0];
    f.map(|row| {
        row.map(|f| {
            if qp >= 36 {
                (f * scale) << (qp / 6 - 6)
            } else {
                (f * scale + (1 << (5 - qp / 6))) >> (6 - qp / 6)
            }
        })
    })
}

pub(super) fn chroma_dc(
    c: &[[i32; 2]; 4],
    chroma_array_type: u8,
    qp: i32,
    level_scale_4x4: &LevelScale4x4,
) -> [[i32; 2]; 4] {
    let level_scale = |qp: i32| level_scale_4x4[(qp % 6) as usize][0][0];
    let columns = c.map(|[a, b]| [a + b, a - b]);
    if chroma_array_type == 1 {
        let [top, bottom, ..] = columns;
        let scale = |f: i32| ((f * level_scale(qp)) << (qp / 6)) >> 5;
        let sum = core::array::from_fn(|j| scale(top[j] + bottom[j]));
        let difference = core::array::from_fn(|j| scale(top[j] - bottom[j]));
        return [sum, difference, [0; 2], [0; 2]];
    }
    let mut f = [[0; 2]; 4];
    for j in 0..2 {
        let [a, b, c, d] = columns.map(|row| row[j]);
        let column = [a + b + c + d, a + b - c - d, a - b - c + d, a - b + c - d];
        for (f, value) in f.iter_mut().zip(column) {
            f[j] = value;
        }
    }
    // H.264 V16 prints (8-328) with qP instead of qPDC, which would shift left by -1 for qP 33..=35.
    let qp_dc = qp + 3;
    f.map(|row| {
        row.map(|f| {
            if qp_dc >= 36 {
                (f * level_scale(qp_dc)) << (qp_dc / 6 - 6)
            } else {
                (f * level_scale(qp_dc) + (1 << (5 - qp_dc / 6))) >> (6 - qp_dc / 6)
            }
        })
    })
}

pub(super) fn residual_4x4(
    c: &[[i32; 4]; 4],
    qp: i32,
    level_scale_4x4: &LevelScale4x4,
    dc_apart: bool,
) -> [[i32; 4]; 4] {
    let level_scale = &level_scale_4x4[(qp % 6) as usize];
    let mut d: [[i32; 4]; 4] = core::array::from_fn(|i| {
        core::array::from_fn(|j| {
            if qp >= 24 {
                (c[i][j] * level_scale[i][j]) << (qp / 6 - 4)
            } else {
                (c[i][j] * level_scale[i][j] + (1 << (3 - qp / 6))) >> (4 - qp / 6)
            }
        })
    });
    if dc_apart {
        d[0][0] = c[0][0];
    }
    let transform = |[d0, d1, d2, d3]: [i32; 4]| {
        let e = [d0 + d2, d0 - d2, (d1 >> 1) - d3, d1 + (d3 >> 1)];
        [e[0] + e[3], e[1] + e[2], e[1] - e[2], e[0] - e[3]]
    };
    let f = d.map(transform);
    let mut r = [[0; 4]; 4];
    for j in 0..4 {
        let h = transform(core::array::from_fn(|i| f[i][j]));
        for (r, h) in r.iter_mut().zip(h) {
            r[j] = (h + 32) >> 6;
        }
    }
    r
}

pub(super) fn residual_8x8(
    c: &[[i32; 8]; 8],
    qp: i32,
    level_scale_8x8: &LevelScale8x8,
) -> [[i32; 8]; 8] {
    let level_scale = &level_scale_8x8[(qp % 6) as usize];
    let d: [[i32; 8]; 8] = core::array::from_fn(|i| {
        core::array::from_fn(|j| {
            if qp >= 36 {
                (c[i][j] * level_scale[i][j]) << (qp / 6 - 6)
            } else {
                (c[i][j] * level_scale[i][j] + (1 << (5 - qp / 6))) >> (6 - qp / 6)
            }
        })
    });
    let transform = |[d0, d1, d2, d3, d4, d5, d6, d7]: [i32; 8]| {
        let e0 = d0 + d4;
        let e1 = -d3 + d5 - d7 - (d7 >> 1);
        let e2 = d0 - d4;
        let e3 = d1 + d7 - d3 - (d3 >> 1);
        let e4 = (d2 >> 1) - d6;
        let e5 = -d1 + d7 + d5 + (d5 >> 1);
        let e6 = d2 + (d6 >> 1);
        let e7 = d3 + d5 + d1 + (d1 >> 1);

        let f0 = e0 + e6;
        let f1 = e1 + (e7 >> 2);
        let f2 = e2 + e4;
        let f3 = e3 + (e5 >> 2);
        let f4 = e2 - e4;
        let f5 = (e3 >> 2) - e5;
        let f6 = e0 - e6;
        let f7 = e7 - (e1 >> 2);

        [
            f0 + f7,
            f2 + f5,
            f4 + f3,
            f6 + f1,
            f6 - f1,
            f4 - f3,
            f2 - f5,
            f0 - f7,
        ]
    };
    let g = d.map(transform);
    let mut r = [[0; 8]; 8];
    for j in 0..8 {
        let m = transform(core::array::from_fn(|i| g[i][j]));
        for (r, m) in r.iter_mut().zip(m) {
            r[j] = (m + 32) >> 6;
        }
    }
    r
}

fn forward_4x4(p: &[[i32; 4]; 4]) -> [[i32; 4]; 4] {
    let mut t = [[0; 4]; 4];
    for (row, out) in p.iter().zip(&mut t) {
        let [a, b, c, d] = *row;
        *out = [
            a + b + c + d,
            2 * a + b - c - 2 * d,
            a - b - c + d,
            a - 2 * b + 2 * c - d,
        ];
    }
    let mut cp = [[0; 4]; 4];
    for j in 0..4 {
        let [a, b, c, d] = [t[0][j], t[1][j], t[2][j], t[3][j]];
        cp[0][j] = a + b + c + d;
        cp[1][j] = 2 * a + b - c - 2 * d;
        cp[2][j] = a - b - c + d;
        cp[3][j] = a - 2 * b + 2 * c - d;
    }
    cp
}

fn hadamard_2x2(m: [[i32; 2]; 2]) -> [[i32; 2]; 2] {
    let [[a, b], [c, d]] = m;
    [
        [a + b + c + d, a - b + c - d],
        [a + b - c - d, a - b - c + d],
    ]
}

fn sp_pos(i: usize, j: usize) -> usize {
    match (i % 2, j % 2) {
        (0, 0) => 0,
        (1, 1) => 1,
        _ => 2,
    }
}

fn sp_quant(val: i32, qs: i32, pos: usize, extra_shift: i32) -> i32 {
    let scale = i64::from(LEVEL_SCALE_2[(qs % 6) as usize][pos]);
    let shift = 15 + extra_shift + (qs / 6);
    let mag = (i64::from(val).abs() * scale + (1i64 << (shift - 1))) >> shift;
    if val < 0 { -(mag as i32) } else { mag as i32 }
}

fn sp_coeff(
    cp: i32,
    cr: i32,
    (qp, qs): (i32, i32),
    (i, j): (usize, usize),
    level_scale: &LevelScale4x4,
    switching: bool,
) -> i32 {
    const A: [i64; 3] = [16, 25, 20];
    let pos = sp_pos(i, j);
    if switching {
        cr + sp_quant(cp, qs, pos, 0)
    } else {
        let ls = i64::from(level_scale[(qp % 6) as usize][i][j]);
        let delta = ((i64::from(cr) * ls * A[pos]) << (qp / 6)) >> 10;
        sp_quant(cp + delta as i32, qs, pos, 0)
    }
}

pub(super) fn sp_luma_4x4(
    pred: &[[i32; 4]; 4],
    cr: &[[i32; 4]; 4],
    (qp_y, qs_y): (i32, i32),
    level_scale: &LevelScale4x4,
    switching: bool,
) -> [[i32; 4]; 4] {
    let cp = forward_4x4(pred);
    let c = core::array::from_fn(|i| {
        core::array::from_fn(|j| {
            sp_coeff(
                cp[i][j],
                cr[i][j],
                (qp_y, qs_y),
                (i, j),
                level_scale,
                switching,
            )
        })
    });
    residual_4x4(&c, qs_y, level_scale, false)
}

pub(super) fn sp_chroma_blocks(
    preds: &[[[i32; 4]; 4]; 4],
    dc_level: &[i32; 4],
    ac_cr: &[[[i32; 4]; 4]; 4],
    (qp_c, qs_c): (i32, i32),
    level_scale: &LevelScale4x4,
    switching: bool,
) -> [[[i32; 4]; 4]; 4] {
    let cp: [[[i32; 4]; 4]; 4] = core::array::from_fn(|b| forward_4x4(&preds[b]));
    let dc_p = hadamard_2x2([[cp[0][0][0], cp[1][0][0]], [cp[2][0][0], cp[3][0][0]]]);
    let ls_qp = i64::from(level_scale[(qp_c % 6) as usize][0][0]);
    let dc_r = core::array::from_fn(|i| {
        core::array::from_fn(|j| {
            let lvl = dc_level[i * 2 + j];
            if switching {
                sp_quant(dc_p[i][j], qs_c, 0, 1) + lvl
            } else {
                let delta = ((i64::from(lvl) * ls_qp * 16) << (qp_c / 6)) >> 9;
                sp_quant(dc_p[i][j] + delta as i32, qs_c, 0, 1)
            }
        })
    });
    let f = hadamard_2x2(dc_r);
    let ls_qs = i64::from(level_scale[(qs_c % 6) as usize][0][0]);
    core::array::from_fn(|blk| {
        let mut c = core::array::from_fn(|i| {
            core::array::from_fn(|j| {
                sp_coeff(
                    cp[blk][i][j],
                    ac_cr[blk][i][j],
                    (qp_c, qs_c),
                    (i, j),
                    level_scale,
                    switching,
                )
            })
        });
        // H.264 V16 omits (8-431)'s LevelScale4x4 scaling from (8-441) and uses row-major (8-304) order.
        c[0][0] = ((i64::from(f[blk / 2][blk % 2]) * ls_qs) << (qs_c / 6) >> 5) as i32;
        residual_4x4(&c, qs_c, level_scale, true)
    })
}

#[cfg(test)]
mod tests {
    use super::{
        chroma_dc, intra_16x16_dc, inverse_scan_4x4, inverse_scan_8x8, level_scale_4x4,
        level_scale_8x8, qp_c, residual_4x4, residual_8x8,
    };

    #[test]
    fn a_list_scans_as_figure_8_8() {
        let list = core::array::from_fn(|idx| idx as i32);
        let zig_zag = [[0, 1, 5, 6], [2, 4, 7, 12], [3, 8, 11, 13], [9, 10, 14, 15]];
        assert_eq!(inverse_scan_4x4(&list, false), zig_zag);
        let field = [[0, 2, 8, 12], [1, 5, 9, 13], [3, 6, 10, 14], [4, 7, 11, 15]];
        assert_eq!(inverse_scan_4x4(&list, true), field);
    }

    #[test]
    fn chroma_follows_luma_to_30_and_then_slows() {
        assert_eq!(qp_c(20, 0, 0), 20);
        assert_eq!(qp_c(29, 0, 0), 29);
        assert_eq!(qp_c(30, 0, 0), 29);
        assert_eq!(qp_c(51, 0, 0), 39);
        assert_eq!(qp_c(51, 12, 0), 39);
        assert_eq!(qp_c(28, 6, 0), 32);
        assert_eq!(qp_c(-10, -12, 12), -12);
    }

    #[test]
    fn a_dc_coefficient_alone_is_a_flat_block() {
        let flat = level_scale_4x4(&[[16; 4]; 4]);
        assert_eq!(flat[0][0], [160, 208, 160, 208]);
        assert_eq!(flat[5][1], [368, 464, 368, 464]);
        let mut c = [[0; 4]; 4];
        c[0][0] = 1;
        assert_eq!(residual_4x4(&c, 28, &flat, false), [[4; 4]; 4]);
        c[0][0] = 64;
        assert_eq!(residual_4x4(&c, 28, &flat, true), [[1; 4]; 4]);
        let mut c = [[0; 4]; 4];
        c[0][1] = 1;
        let r = residual_4x4(&c, 24, &flat, false);
        assert_eq!(
            r[0],
            [
                (208 + 32) >> 6,
                (104 + 32) >> 6,
                (-104 + 32) >> 6,
                (-208 + 32) >> 6
            ]
        );
        assert_eq!(r[3], r[0]);
    }

    #[test]
    fn dc_coefficients_spread_over_their_blocks() {
        let flat = level_scale_4x4(&[[16; 4]; 4]);
        let mut c = [[0; 4]; 4];
        c[0][0] = 1;
        assert_eq!(intra_16x16_dc(&c, 36, &flat), [[160; 4]; 4]);
        assert_eq!(intra_16x16_dc(&c, 0, &flat), [[3; 4]; 4]);
        c[0][1] = 1;
        assert_eq!(intra_16x16_dc(&c, 36, &flat)[2], [320, 320, 0, 0]);

        let mut c = [[0; 2]; 4];
        c[0][0] = 1;
        assert_eq!(
            chroma_dc(&c, 1, 6, &flat),
            [[10; 2], [10; 2], [0; 2], [0; 2]]
        );
        c[1][0] = 1;
        assert_eq!(
            chroma_dc(&c, 1, 6, &flat),
            [[20; 2], [0; 2], [0; 2], [0; 2]]
        );
        let mut c = [[0; 2]; 4];
        c[0][0] = 1;
        assert_eq!(chroma_dc(&c, 2, 33, &flat), [[160; 2]; 4]);
        assert_eq!(chroma_dc(&c, 2, 0, &flat), [[4; 2]; 4]);
    }

    #[test]
    fn residual_8x8_dc_and_scan_match_spec() {
        let list: [i32; 64] = core::array::from_fn(|idx| idx as i32);
        let zz = inverse_scan_8x8(&list, false);
        assert_eq!(zz[0][0], 0);
        assert_eq!(zz[0][1], 1);
        assert_eq!(zz[1][0], 2);
        assert_eq!(zz[7][7], 63);
        let fld = inverse_scan_8x8(&list, true);
        assert_eq!(fld[0][0], 0);
        assert_eq!(fld[1][0], 1);
        assert_eq!(fld[2][0], 2);
        assert_eq!(fld[0][1], 3);
        assert_eq!(fld[7][7], 63);

        let flat = level_scale_8x8(&[[16; 8]; 8]);
        let mut c = [[0; 8]; 8];
        c[0][0] = 1;
        assert_eq!(residual_8x8(&c, 36, &flat), [[5; 8]; 8]);
    }
}
