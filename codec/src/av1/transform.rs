//! 7.12 and 7.13: dequantization, 1D/2D inverse transforms, and reconstruction.

use super::super::Error;
use super::intra::{clip1, round2};
use super::tables_defs;

const DCT_DCT: u8 = 0;
const ADST_DCT: u8 = 1;
const DCT_ADST: u8 = 2;
const ADST_ADST: u8 = 3;
const FLIPADST_DCT: u8 = 4;
const DCT_FLIPADST: u8 = 5;
const FLIPADST_FLIPADST: u8 = 6;
const ADST_FLIPADST: u8 = 7;
const FLIPADST_ADST: u8 = 8;
const IDTX: u8 = 9;
const V_DCT: u8 = 10;
const H_DCT: u8 = 11;
const V_ADST: u8 = 12;
const H_ADST: u8 = 13;
const V_FLIPADST: u8 = 14;
const H_FLIPADST: u8 = 15;

const TX_32X32: usize = 3;
const TX_64X64: usize = 4;
const TX_16X32: usize = 9;
const TX_32X16: usize = 10;
const TX_32X64: usize = 11;
const TX_64X32: usize = 12;
const TX_16X64: usize = 17;
const TX_64X16: usize = 18;

const SINPI_1_9: i64 = 1321;
const SINPI_2_9: i64 = 2482;
const SINPI_3_9: i64 = 3344;
const SINPI_4_9: i64 = 3803;

pub(super) struct ReconstructParams {
    pub(super) plane: usize,
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) tx_sz: usize,
    pub(super) plane_tx_type: u8,
    pub(super) lossless: bool,
    pub(super) bit_depth: i32,
    pub(super) dc_quant: i32,
    pub(super) ac_quant: i32,
    pub(super) qm_level: Option<u8>,
}

/// 7.12.2 (`dc_q`)
pub(super) fn dc_q(b: i32, bit_depth: i32) -> i32 {
    tables_defs::DC_QLOOKUP[(bit_depth as usize - 8) >> 1][b.clamp(0, 255) as usize]
}

/// 7.12.2 (`ac_q`)
pub(super) fn ac_q(b: i32, bit_depth: i32) -> i32 {
    tables_defs::AC_QLOOKUP[(bit_depth as usize - 8) >> 1][b.clamp(0, 255) as usize]
}

fn quantizer_matrix(
    level: usize,
    plane: usize,
    (w, h): (usize, usize),
    (x, y): (usize, usize),
) -> u8 {
    if w > h {
        return quantizer_matrix(level, plane, (h, w), (y, x));
    }
    let of = |at: usize, ratio: usize| ratio * at + ratio.div_ceil(2) - 1;
    let y = of(y, 32 / h);
    if w < h {
        let x = of(x, 16 / w);
        return tables_defs::QUANTIZER_MATRIX_16X32[level][plane][16 * y + x];
    }
    let x = of(x, 32 / w);
    let (near, far) = (x.min(y), x.max(y));
    tables_defs::QUANTIZER_MATRIX_32X32[level][plane][far * (far + 1) / 2 + near]
}

/// 7.12.3
pub(super) fn reconstruct(
    buf: &mut [u16],
    stride: usize,
    quant: &[i32; 1024],
    p: &ReconstructParams,
) -> Result<(), Error> {
    let dq_denom: i64 = match p.tx_sz {
        TX_32X32 | TX_16X32 | TX_32X16 | TX_16X64 | TX_64X16 => 2,
        TX_64X64 | TX_32X64 | TX_64X32 => 4,
        _ => 1,
    };
    let log2_w = tables_defs::TX_WIDTH_LOG2[p.tx_sz];
    let log2_h = tables_defs::TX_HEIGHT_LOG2[p.tx_sz];
    let w = 1usize << log2_w;
    let h = 1usize << log2_h;
    let tw = w.min(32);
    let th = h.min(32);
    let flip_ud = matches!(
        p.plane_tx_type,
        FLIPADST_DCT | FLIPADST_ADST | V_FLIPADST | FLIPADST_FLIPADST
    );
    let flip_lr = matches!(
        p.plane_tx_type,
        DCT_FLIPADST | ADST_FLIPADST | H_FLIPADST | FLIPADST_FLIPADST
    );

    let dq_lim = 1i64 << (7 + p.bit_depth);
    let mut dequant = [[0i32; 32]; 32];
    let qm = p.qm_level.filter(|&lvl| lvl < 15 && p.plane_tx_type < IDTX);
    let qm_plane = usize::from(p.plane > 0);
    for (i, dq_row) in dequant.iter_mut().enumerate().take(th) {
        for (j, dq_cell) in dq_row.iter_mut().enumerate().take(tw) {
            let q = if i == 0 && j == 0 {
                p.dc_quant
            } else {
                p.ac_quant
            };
            let q2 = match qm {
                Some(lvl) => {
                    let m = i32::from(quantizer_matrix(lvl.into(), qm_plane, (tw, th), (j, i)));
                    round2(q * m, 5)
                }
                None => q,
            };
            let dq = i64::from(quant[i * tw + j]) * i64::from(q2);
            let sign = if dq < 0 { -1 } else { 1 };
            let dq2 = sign * ((dq.abs() & 0xff_ffff) / dq_denom);
            *dq_cell = dq2.clamp(-dq_lim, dq_lim - 1) as i32;
        }
    }

    let mut residual = [[0i32; 64]; 64];
    inverse_transform_2d(
        &dequant,
        &mut residual,
        p.tx_sz,
        p.plane_tx_type,
        p.lossless,
        p.bit_depth,
    )?;

    if p.lossless {
        let lim = 1i32 << p.bit_depth;
        for row in residual.iter().take(h) {
            for &val in row.iter().take(w) {
                if val < -lim || val >= lim {
                    return Err(Error::Invalid(
                        "7.12.3: lossless residual exceeds BitDepth + 1 signed bits",
                    ));
                }
            }
        }
    }

    for (i, res_row) in residual.iter().enumerate().take(h) {
        let yy = if flip_ud { h - i - 1 } else { i };
        let dst_row = (p.y + yy) * stride + p.x;
        for (j, &res) in res_row.iter().enumerate().take(w) {
            let xx = if flip_lr { w - j - 1 } else { j };
            let cur = i32::from(buf[dst_row + xx]);
            buf[dst_row + xx] = clip1(cur + res, p.bit_depth);
        }
    }
    Ok(())
}

/// 7.13.3
fn inverse_transform_2d(
    dequant: &[[i32; 32]; 32],
    residual: &mut [[i32; 64]; 64],
    tx_sz: usize,
    plane_tx_type: u8,
    lossless: bool,
    bit_depth: i32,
) -> Result<(), Error> {
    let log2_w = tables_defs::TX_WIDTH_LOG2[tx_sz];
    let log2_h = tables_defs::TX_HEIGHT_LOG2[tx_sz];
    let w = 1usize << log2_w;
    let h = 1usize << log2_h;
    let row_shift = if lossless {
        0
    } else {
        tables_defs::TRANSFORM_ROW_SHIFT[tx_sz]
    };
    let col_shift = if lossless { 0 } else { 4 };
    let row_clamp = bit_depth as u32 + 8;
    let col_clamp = (bit_depth as u32 + 6).max(16);
    let col_lim = 1i32 << (col_clamp - 1);
    let rect_scale = log2_w.abs_diff(log2_h) == 1;

    let mut t = [0i32; 64];
    for (i, res_row) in residual.iter_mut().enumerate().take(h) {
        if i < 32 {
            let tw = w.min(32);
            t[..tw].copy_from_slice(&dequant[i][..tw]);
            t[tw..w].fill(0);
            if rect_scale {
                for v in &mut t[..w] {
                    *v = round2_i64(i64::from(*v) * 2896, 12);
                }
            }
            if lossless {
                inverse_wht(&mut t, 2);
            } else {
                transform_1d_row(&mut t, log2_w, row_clamp, plane_tx_type)?;
            }
            for (dst, &v) in res_row.iter_mut().zip(&t[..w]) {
                *dst = round2(v, row_shift).clamp(-col_lim, col_lim - 1);
            }
        } else {
            res_row[..w].fill(0);
        }
    }

    for j in 0..w {
        for (i, res_row) in residual.iter().enumerate().take(h) {
            t[i] = res_row[j];
        }
        if lossless {
            inverse_wht(&mut t, 0);
        } else {
            transform_1d_col(&mut t, log2_h, col_clamp, plane_tx_type)?;
        }
        for (i, res_row) in residual.iter_mut().enumerate().take(h) {
            res_row[j] = round2(t[i], col_shift);
        }
    }
    Ok(())
}

fn transform_1d_row(t: &mut [i32; 64], log2_w: usize, r: u32, tx_type: u8) -> Result<(), Error> {
    if matches!(tx_type, DCT_DCT | ADST_DCT | FLIPADST_DCT | H_DCT) {
        inverse_dct(t, log2_w, r)
    } else if matches!(
        tx_type,
        DCT_ADST
            | ADST_ADST
            | DCT_FLIPADST
            | FLIPADST_FLIPADST
            | ADST_FLIPADST
            | FLIPADST_ADST
            | H_ADST
            | H_FLIPADST
    ) {
        inverse_adst(t, log2_w, r)
    } else {
        inverse_identity(t, log2_w);
        Ok(())
    }
}

fn transform_1d_col(t: &mut [i32; 64], log2_h: usize, r: u32, tx_type: u8) -> Result<(), Error> {
    if matches!(tx_type, DCT_DCT | DCT_ADST | DCT_FLIPADST | V_DCT) {
        inverse_dct(t, log2_h, r)
    } else if matches!(
        tx_type,
        ADST_DCT
            | ADST_ADST
            | FLIPADST_DCT
            | FLIPADST_FLIPADST
            | ADST_FLIPADST
            | FLIPADST_ADST
            | V_ADST
            | V_FLIPADST
    ) {
        inverse_adst(t, log2_h, r)
    } else {
        inverse_identity(t, log2_h);
        Ok(())
    }
}

fn round2_i64(x: i64, n: u32) -> i32 {
    ((x + (1i64 << (n - 1))) >> n) as i32
}

/// 7.13.2.1 (`brev`)
fn brev(num_bits: usize, x: usize) -> usize {
    let mut t = 0usize;
    for i in 0..num_bits {
        t |= ((x >> i) & 1) << (num_bits - 1 - i);
    }
    t
}

/// 7.13.2.1 (`cos128`)
fn cos128(angle: i32) -> i64 {
    let a = (angle & 255) as usize;
    if a <= 64 {
        i64::from(tables_defs::COS128_LOOKUP[a])
    } else if a <= 128 {
        -i64::from(tables_defs::COS128_LOOKUP[128 - a])
    } else if a <= 192 {
        -i64::from(tables_defs::COS128_LOOKUP[a - 128])
    } else {
        i64::from(tables_defs::COS128_LOOKUP[256 - a])
    }
}

/// 7.13.2.1 (`sin128`)
fn sin128(angle: i32) -> i64 {
    cos128(angle - 64)
}

/// 7.13.2.1 (`B`)
fn b_rot(
    t: &mut [i32; 64],
    a: usize,
    b: usize,
    angle: i32,
    flip: bool,
    r: u32,
) -> Result<(), Error> {
    let ta = i64::from(t[a]);
    let tb = i64::from(t[b]);
    let c = cos128(angle);
    let s = sin128(angle);
    let na = round2_i64(ta * c - tb * s, 12);
    let nb = round2_i64(ta * s + tb * c, 12);
    let lim = 1i32 << (r - 1);
    if na < -lim || na >= lim || nb < -lim || nb >= lim {
        return Err(Error::Invalid("7.13.2.1: butterfly output exceeds r bits"));
    }
    if flip {
        t[a] = nb;
        t[b] = na;
    } else {
        t[a] = na;
        t[b] = nb;
    }
    Ok(())
}

/// 7.13.2.1 (`H`)
fn h_rot(t: &mut [i32; 64], a: usize, b: usize, flip: bool, r: u32) {
    let (a, b) = if flip { (b, a) } else { (a, b) };
    let x = i64::from(t[a]);
    let y = i64::from(t[b]);
    let lim = 1i64 << (r - 1);
    t[a] = (x + y).clamp(-lim, lim - 1) as i32;
    t[b] = (x - y).clamp(-lim, lim - 1) as i32;
}

/// 7.13.2.2, 7.13.2.3
fn inverse_dct(t: &mut [i32; 64], n: usize, r: u32) -> Result<(), Error> {
    let len = 1usize << n;
    let copy = *t;
    for (i, dst) in t.iter_mut().enumerate().take(len) {
        *dst = copy[brev(n, i)];
    }

    if n == 6 {
        for i in 0..16 {
            b_rot(t, 32 + i, 63 - i, 63 - 4 * brev(4, i) as i32, false, r)?;
        }
    }
    if n >= 5 {
        for i in 0..8 {
            b_rot(
                t,
                16 + i,
                31 - i,
                6 + ((brev(3, 7 - i) as i32) << 3),
                false,
                r,
            )?;
        }
    }
    if n == 6 {
        for i in 0..16 {
            h_rot(t, 32 + i * 2, 33 + i * 2, i & 1 != 0, r);
        }
    }
    if n >= 4 {
        for i in 0..4 {
            b_rot(
                t,
                8 + i,
                15 - i,
                12 + ((brev(2, 3 - i) as i32) << 4),
                false,
                r,
            )?;
        }
    }
    if n >= 5 {
        for i in 0..8 {
            h_rot(t, 16 + 2 * i, 17 + 2 * i, i & 1 != 0, r);
        }
    }
    if n == 6 {
        for i in 0..4 {
            let base_angle = 60 - 16 * brev(2, i) as i32;
            for j in 0..2 {
                b_rot(
                    t,
                    62 - i * 4 - j,
                    33 + i * 4 + j,
                    base_angle + 64 * j as i32,
                    true,
                    r,
                )?;
            }
        }
    }
    if n >= 3 {
        for i in 0..2 {
            b_rot(t, 4 + i, 7 - i, 56 - 32 * i as i32, false, r)?;
        }
    }
    if n >= 4 {
        for i in 0..4 {
            h_rot(t, 8 + 2 * i, 9 + 2 * i, i & 1 != 0, r);
        }
    }
    if n >= 5 {
        for i in 0..2 {
            for j in 0..2 {
                let angle = 24 + ((j as i32) << 6) + (((1 - i) as i32) << 5);
                b_rot(t, 30 - 4 * i - j, 17 + 4 * i + j, angle, true, r)?;
            }
        }
    }
    if n == 6 {
        for i in 0..8 {
            for j in 0..2 {
                h_rot(t, 32 + i * 4 + j, 35 + i * 4 - j, i & 1 != 0, r);
            }
        }
    }
    for i in 0..2 {
        b_rot(t, 2 * i, 2 * i + 1, 32 + 16 * i as i32, i == 0, r)?;
    }
    if n >= 3 {
        for i in 0..2 {
            h_rot(t, 4 + 2 * i, 5 + 2 * i, i != 0, r);
        }
    }
    if n >= 4 {
        for i in 0..2 {
            b_rot(t, 14 - i, 9 + i, 48 + 64 * i as i32, true, r)?;
        }
    }
    if n >= 5 {
        for i in 0..4 {
            for j in 0..2 {
                h_rot(t, 16 + 4 * i + j, 19 + 4 * i - j, i & 1 != 0, r);
            }
        }
    }
    if n == 6 {
        for i in 0..2 {
            for j in 0..4 {
                let angle = 56 - i as i32 * 32 + ((j >> 1) as i32) * 64;
                b_rot(t, 61 - i * 8 - j, 34 + i * 8 + j, angle, true, r)?;
            }
        }
    }
    for i in 0..2 {
        h_rot(t, i, 3 - i, false, r);
    }
    if n >= 3 {
        b_rot(t, 6, 5, 32, true, r)?;
    }
    if n >= 4 {
        for i in 0..2 {
            for j in 0..2 {
                h_rot(t, 8 + 4 * i + j, 11 + 4 * i - j, i != 0, r);
            }
        }
    }
    if n >= 5 {
        for i in 0..4 {
            b_rot(t, 29 - i, 18 + i, 48 + ((i >> 1) as i32) * 64, true, r)?;
        }
    }
    if n == 6 {
        for i in 0..4 {
            for j in 0..4 {
                h_rot(t, 32 + 8 * i + j, 39 + 8 * i - j, i & 1 != 0, r);
            }
        }
    }
    if n >= 3 {
        for i in 0..4 {
            h_rot(t, i, 7 - i, false, r);
        }
    }
    if n >= 4 {
        for i in 0..2 {
            b_rot(t, 13 - i, 10 + i, 32, true, r)?;
        }
    }
    if n >= 5 {
        for i in 0..2 {
            for j in 0..4 {
                h_rot(t, 16 + i * 8 + j, 23 + i * 8 - j, i != 0, r);
            }
        }
    }
    if n == 6 {
        for i in 0..8 {
            b_rot(t, 59 - i, 36 + i, if i < 4 { 48 } else { 112 }, true, r)?;
        }
    }
    if n >= 4 {
        for i in 0..8 {
            h_rot(t, i, 15 - i, false, r);
        }
    }
    if n >= 5 {
        for i in 0..4 {
            b_rot(t, 27 - i, 20 + i, 32, true, r)?;
        }
    }
    if n == 6 {
        for i in 0..8 {
            h_rot(t, 32 + i, 47 - i, false, r);
            h_rot(t, 48 + i, 63 - i, true, r);
        }
    }
    if n >= 5 {
        for i in 0..16 {
            h_rot(t, i, 31 - i, false, r);
        }
    }
    if n == 6 {
        for i in 0..8 {
            b_rot(t, 55 - i, 40 + i, 32, true, r)?;
        }
        for i in 0..32 {
            h_rot(t, i, 63 - i, false, r);
        }
    }
    Ok(())
}

/// 7.13.2.4
fn adst_input_perm(t: &mut [i32; 64], n: usize) {
    let n0 = 1usize << n;
    let copy = *t;
    for (i, dst) in t.iter_mut().enumerate().take(n0) {
        let idx = if i & 1 != 0 { i - 1 } else { n0 - i - 1 };
        *dst = copy[idx];
    }
}

/// 7.13.2.5
fn adst_output_perm(t: &mut [i32; 64], n: usize) {
    let n0 = 1usize << n;
    let copy = *t;
    for (i, dst) in t.iter_mut().enumerate().take(n0) {
        let a = (i >> 3) & 1;
        let b = ((i >> 2) & 1) ^ ((i >> 3) & 1);
        let c = ((i >> 1) & 1) ^ ((i >> 2) & 1);
        let d = (i & 1) ^ ((i >> 1) & 1);
        let idx = ((d << 3) | (c << 2) | (b << 1) | a) >> (4 - n);
        *dst = if i & 1 != 0 { -copy[idx] } else { copy[idx] };
    }
}

/// 7.13.2.6
fn inverse_adst4(t: &mut [i32; 64], r: u32) -> Result<(), Error> {
    let t0 = i64::from(t[0]);
    let t1 = i64::from(t[1]);
    let t2 = i64::from(t[2]);
    let t3 = i64::from(t[3]);
    let mut s0 = SINPI_1_9 * t0;
    let mut s1 = SINPI_2_9 * t0;
    let s2 = SINPI_3_9 * t1;
    let s3 = SINPI_4_9 * t2;
    let s4 = SINPI_1_9 * t2;
    let s5 = SINPI_2_9 * t3;
    let s6 = SINPI_4_9 * t3;
    let a7 = t0 - t2;
    let b7 = a7 + t3;

    let lim_r = 1i64 << (r - 1);
    let lim_a7 = 1i64 << r;
    if a7 < -lim_a7 || a7 >= lim_a7 || b7 < -lim_r || b7 >= lim_r {
        return Err(Error::Invalid("7.13.2.6: adst4 intermediate out of range"));
    }

    s0 += s3;
    s1 -= s4;
    let s3_new = s2;
    let s2_new = SINPI_3_9 * b7;

    s0 += s5;
    s1 -= s6;

    let x0 = s0 + s3_new;
    let x1 = s1 + s3_new;
    let x2 = s2_new;
    let x3 = s0 + s1 - s3_new;

    t[0] = round2_i64(x0, 12);
    t[1] = round2_i64(x1, 12);
    t[2] = round2_i64(x2, 12);
    t[3] = round2_i64(x3, 12);
    Ok(())
}

/// 7.13.2.7
fn inverse_adst8(t: &mut [i32; 64], r: u32) -> Result<(), Error> {
    adst_input_perm(t, 3);
    for i in 0..4 {
        b_rot(t, 2 * i, 2 * i + 1, 60 - 16 * i as i32, true, r)?;
    }
    for i in 0..4 {
        h_rot(t, i, 4 + i, false, r);
    }
    for i in 0..2 {
        b_rot(t, 4 + 3 * i, 5 + i, 48 - 32 * i as i32, true, r)?;
    }
    for i in 0..2 {
        for j in 0..2 {
            h_rot(t, 4 * j + i, 2 + 4 * j + i, false, r);
        }
    }
    for i in 0..2 {
        b_rot(t, 2 + 4 * i, 3 + 4 * i, 32, true, r)?;
    }
    adst_output_perm(t, 3);
    Ok(())
}

/// 7.13.2.8
fn inverse_adst16(t: &mut [i32; 64], r: u32) -> Result<(), Error> {
    adst_input_perm(t, 4);
    for i in 0..8 {
        b_rot(t, 2 * i, 2 * i + 1, 62 - 8 * i as i32, true, r)?;
    }
    for i in 0..8 {
        h_rot(t, i, 8 + i, false, r);
    }
    for i in 0..2 {
        b_rot(t, 8 + 2 * i, 9 + 2 * i, 56 - 32 * i as i32, true, r)?;
        b_rot(t, 13 + 2 * i, 12 + 2 * i, 8 + 32 * i as i32, true, r)?;
    }
    for i in 0..4 {
        for j in 0..2 {
            h_rot(t, 8 * j + i, 4 + 8 * j + i, false, r);
        }
    }
    for i in 0..2 {
        for j in 0..2 {
            b_rot(
                t,
                4 + 8 * j + 3 * i,
                5 + 8 * j + i,
                48 - 32 * i as i32,
                true,
                r,
            )?;
        }
    }
    for i in 0..2 {
        for j in 0..4 {
            h_rot(t, 4 * j + i, 2 + 4 * j + i, false, r);
        }
    }
    for i in 0..4 {
        b_rot(t, 2 + 4 * i, 3 + 4 * i, 32, true, r)?;
    }
    adst_output_perm(t, 4);
    Ok(())
}

/// 7.13.2.9
fn inverse_adst(t: &mut [i32; 64], n: usize, r: u32) -> Result<(), Error> {
    match n {
        2 => inverse_adst4(t, r),
        3 => inverse_adst8(t, r),
        _ => inverse_adst16(t, r),
    }
}

/// 7.13.2.10
fn inverse_wht(t: &mut [i32; 64], shift: u32) {
    let mut a = t[0] >> shift;
    let mut c = t[1] >> shift;
    let mut d = t[2] >> shift;
    let mut b = t[3] >> shift;
    a += c;
    d -= b;
    let e = (a - d) >> 1;
    b = e - b;
    c = e - c;
    a -= b;
    d += c;
    t[0] = a;
    t[1] = b;
    t[2] = c;
    t[3] = d;
}

/// 7.13.2.11–7.13.2.15
fn inverse_identity(t: &mut [i32; 64], n: usize) {
    let len = 1usize << n;
    match n {
        2 => {
            for v in &mut t[..len] {
                *v = round2_i64(i64::from(*v) * 5793, 12);
            }
        }
        3 => {
            for v in &mut t[..len] {
                *v *= 2;
            }
        }
        4 => {
            for v in &mut t[..len] {
                *v = round2_i64(i64::from(*v) * 11586, 12);
            }
        }
        _ => {
            for v in &mut t[..len] {
                *v *= 4;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{quantizer_matrix, tables_defs};

    #[test]
    fn quantizer_matrices_are_the_printed_ones() {
        let sizes = tables_defs::TX_WIDTH.iter().zip(&tables_defs::TX_HEIGHT);
        let sizes: alloc::vec::Vec<_> = sizes.filter(|(w, h)| **w.max(h) < 64).collect();
        let mut fnv = 0xcbf2_9ce4_8422_2325_u64;
        for (level, plane) in (0..15).flat_map(|level| [(level, 0), (level, 1)]) {
            for &(&w, &h) in &sizes {
                for (y, x) in (0..h).flat_map(|y| (0..w).map(move |x| (y, x))) {
                    let entry = quantizer_matrix(level, plane, (w, h), (x, y));
                    fnv = (fnv ^ u64::from(entry)).wrapping_mul(0x100_0000_01b3);
                }
            }
        }
        assert_eq!(fnv, tables_defs::QUANTIZER_MATRIX_FNV);
    }
}
