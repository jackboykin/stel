use super::tables_defs::{NORM_ADJUST_4X4, QP_C, SCAN_4X4};

pub(super) fn inverse_scan_4x4(list: &[i32; 16], field: bool) -> [[i32; 4]; 4] {
    let mut c = [[0; 4]; 4];
    for (&value, &at) in list.iter().zip(&SCAN_4X4[usize::from(field)]) {
        c[usize::from(at / 4)][usize::from(at % 4)] = value;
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

#[cfg(test)]
mod tests {
    use super::{chroma_dc, intra_16x16_dc, inverse_scan_4x4, level_scale_4x4, qp_c, residual_4x4};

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
}
