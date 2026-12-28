//! 7.11.2, 7.11.4, 7.11.5: intra prediction, palette prediction, and chroma
//! from luma.

use super::tables_defs;

pub(super) const DC_PRED: u8 = 0;
pub(super) const V_PRED: u8 = 1;
pub(super) const H_PRED: u8 = 2;
pub(super) const D67_PRED: u8 = 8;
pub(super) const SMOOTH_PRED: u8 = 9;
pub(super) const SMOOTH_V_PRED: u8 = 10;
pub(super) const SMOOTH_H_PRED: u8 = 11;
pub(super) const UV_CFL_PRED: u8 = 13;

const ANGLE_STEP: i32 = 3;
const INTRA_FILTER_SCALE_BITS: u32 = 4;
const INTRA_EDGE_TAPS: usize = 5;

/// Parameters for one `predict_intra` (7.11.2.1) call.
pub(super) struct IntraPredParams {
    pub(super) plane: usize,
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) have_left: bool,
    pub(super) have_above: bool,
    pub(super) have_above_right: bool,
    pub(super) have_below_left: bool,
    pub(super) mode: u8,
    pub(super) log2_w: usize,
    pub(super) log2_h: usize,
    pub(super) max_x: usize,
    pub(super) max_y: usize,
    pub(super) bit_depth: i32,
    pub(super) angle_delta: i32,
    pub(super) enable_intra_edge_filter: bool,
    pub(super) filter_type: bool,
    pub(super) use_filter_intra: bool,
    pub(super) filter_intra_mode: usize,
}

/// 4.7
pub(super) fn round2(x: i32, n: u32) -> i32 {
    if n == 0 { x } else { (x + (1 << (n - 1))) >> n }
}

/// 4.7
pub(super) fn round2_signed(x: i32, n: u32) -> i32 {
    if x >= 0 { round2(x, n) } else { -round2(-x, n) }
}

/// 4.7
pub(super) fn clip1(x: i32, bit_depth: i32) -> u16 {
    x.clamp(0, (1i32 << bit_depth) - 1) as u16
}

/// 7.11.2.1
pub(super) fn predict_intra(buf: &mut [u16], stride: usize, p: &IntraPredParams) {
    let w = 1usize << p.log2_w;
    let h = 1usize << p.log2_h;
    let mid = 1i32 << (p.bit_depth - 1);

    // Offset by +2 so indices -2 and -1 are valid without signed indexing.
    let mut above = [0i32; 132];
    let mut left = [0i32; 132];
    if !p.have_above && p.have_left {
        let val = i32::from(buf[p.y * stride + p.x - 1]);
        above[2..2 + w + h].fill(val);
    } else if !p.have_above && !p.have_left {
        above[2..2 + w + h].fill(mid - 1);
    } else {
        let limit = p
            .max_x
            .min(p.x + if p.have_above_right { 2 * w } else { w } - 1);
        for i in 0..(w + h) {
            above[2 + i] = i32::from(buf[(p.y - 1) * stride + limit.min(p.x + i)]);
        }
    }

    if !p.have_left && p.have_above {
        let val = i32::from(buf[(p.y - 1) * stride + p.x]);
        left[2..2 + w + h].fill(val);
    } else if !p.have_left && !p.have_above {
        left[2..2 + w + h].fill(mid + 1);
    } else {
        let limit = p
            .max_y
            .min(p.y + if p.have_below_left { 2 * h } else { h } - 1);
        for i in 0..(w + h) {
            left[2 + i] = i32::from(buf[limit.min(p.y + i) * stride + p.x - 1]);
        }
    }

    let corner = if p.have_above && p.have_left {
        i32::from(buf[(p.y - 1) * stride + p.x - 1])
    } else if p.have_above {
        i32::from(buf[(p.y - 1) * stride + p.x])
    } else if p.have_left {
        i32::from(buf[p.y * stride + p.x - 1])
    } else {
        mid
    };
    above[1] = corner;
    left[1] = corner;

    if p.plane == 0 && p.use_filter_intra {
        recursive_intra(buf, stride, p, &above, &left, w, h);
    } else if (V_PRED..=D67_PRED).contains(&p.mode) {
        directional_intra(buf, stride, p, &mut above, &mut left, w, h);
    } else if matches!(p.mode, SMOOTH_PRED | SMOOTH_V_PRED | SMOOTH_H_PRED) {
        smooth_intra(buf, stride, p, &above, &left, w, h);
    } else if p.mode == DC_PRED {
        dc_intra(buf, stride, p, &above, &left, w, h);
    } else {
        paeth_intra(buf, stride, p, &above, &left, w, h);
    }
}

/// 7.11.2.2 (`PAETH_PRED`)
fn paeth_intra(
    buf: &mut [u16],
    stride: usize,
    p: &IntraPredParams,
    above: &[i32; 132],
    left: &[i32; 132],
    w: usize,
    h: usize,
) {
    let top_left = above[1];
    for i in 0..h {
        let l = left[2 + i];
        let row = (p.y + i) * stride + p.x;
        for j in 0..w {
            let a = above[2 + j];
            let base = a + l - top_left;
            let p_left = (base - l).abs();
            let p_top = (base - a).abs();
            let p_tl = (base - top_left).abs();
            let sample = if p_left <= p_top && p_left <= p_tl {
                l
            } else if p_top <= p_tl {
                a
            } else {
                top_left
            };
            buf[row + j] = sample as u16;
        }
    }
}

/// 7.11.2.3
fn recursive_intra(
    buf: &mut [u16],
    stride: usize,
    p: &IntraPredParams,
    above: &[i32; 132],
    left: &[i32; 132],
    w: usize,
    h: usize,
) {
    let w4 = w >> 2;
    let h2 = h >> 1;
    let taps = &tables_defs::INTRA_FILTER_TAPS[p.filter_intra_mode];
    for i2 in 0..h2 {
        for j4 in 0..w4 {
            let mut nbr = [0i32; 7];
            for (k, slot) in nbr.iter_mut().enumerate().take(5) {
                *slot = if i2 == 0 {
                    above[2 + (j4 << 2) + k - 1]
                } else if j4 == 0 && k == 0 {
                    left[2 + (i2 << 1) - 1]
                } else {
                    i32::from(buf[(p.y + (i2 << 1) - 1) * stride + p.x + (j4 << 2) + k - 1])
                };
            }
            for k in 5..7 {
                nbr[k] = if j4 == 0 {
                    left[2 + (i2 << 1) + k - 5]
                } else {
                    i32::from(buf[(p.y + (i2 << 1) + k - 5) * stride + p.x + (j4 << 2) - 1])
                };
            }
            apply_filter_intra_2x4(
                buf,
                stride,
                p.x + (j4 << 2),
                p.y + (i2 << 1),
                taps,
                &nbr,
                p.bit_depth,
            );
        }
    }
}

fn apply_filter_intra_2x4(
    buf: &mut [u16],
    stride: usize,
    x: usize,
    y: usize,
    taps: &[[i32; 7]; 8],
    nbr: &[i32; 7],
    bit_depth: i32,
) {
    for i1 in 0..2 {
        let row = (y + i1) * stride + x;
        for j1 in 0..4 {
            let mut pr = 0i32;
            for (&tap, &sample) in taps[(i1 << 2) + j1].iter().zip(nbr) {
                pr += tap * sample;
            }
            buf[row + j1] = clip1(round2_signed(pr, INTRA_FILTER_SCALE_BITS), bit_depth);
        }
    }
}

/// 7.11.2.4
fn directional_intra(
    buf: &mut [u16],
    stride: usize,
    p: &IntraPredParams,
    above: &mut [i32; 132],
    left: &mut [i32; 132],
    w: usize,
    h: usize,
) {
    let p_angle = tables_defs::MODE_TO_ANGLE[usize::from(p.mode)] + p.angle_delta * ANGLE_STEP;
    let mut upsample_above = 0u32;
    let mut upsample_left = 0u32;

    if p.enable_intra_edge_filter && p_angle != 90 && p_angle != 180 {
        if p_angle > 90 && p_angle < 180 && w + h >= 24 {
            let corner = round2(left[2] * 5 + above[1] * 6 + above[2] * 5, 4);
            above[1] = corner;
            left[1] = corner;
        }
        if p.have_above {
            let strength = edge_filter_strength(w, h, p.filter_type, p_angle - 90);
            let num_px = w.min(p.max_x - p.x + 1) + if p_angle < 90 { h } else { 0 } + 1;
            intra_edge_filter(above, num_px, strength);
        }
        if p.have_left {
            let strength = edge_filter_strength(w, h, p.filter_type, p_angle - 180);
            let num_px = h.min(p.max_y - p.y + 1) + if p_angle > 180 { w } else { 0 } + 1;
            intra_edge_filter(left, num_px, strength);
        }
        if edge_upsample_selection(w, h, p.filter_type, p_angle - 90) {
            upsample_above = 1;
            let num_px = w + if p_angle < 90 { h } else { 0 };
            intra_edge_upsample(above, num_px, p.bit_depth);
        }
        if edge_upsample_selection(w, h, p.filter_type, p_angle - 180) {
            upsample_left = 1;
            let num_px = h + if p_angle > 180 { w } else { 0 };
            intra_edge_upsample(left, num_px, p.bit_depth);
        }
    }

    if p_angle == 90 {
        for i in 0..h {
            let row = (p.y + i) * stride + p.x;
            for j in 0..w {
                buf[row + j] = above[2 + j] as u16;
            }
        }
        return;
    }
    if p_angle == 180 {
        for i in 0..h {
            let row = (p.y + i) * stride + p.x;
            let val = left[2 + i] as u16;
            buf[row..row + w].fill(val);
        }
        return;
    }

    if p_angle < 90 {
        let dx = tables_defs::DR_INTRA_DERIVATIVE[p_angle as usize];
        let max_base_x = ((w + h - 1) << upsample_above) as i32;
        for i in 0..h {
            let idx = (i as i32 + 1) * dx;
            let base_row = idx >> (6 - upsample_above);
            let shift = ((idx << upsample_above) >> 1) & 0x1f;
            let row = (p.y + i) * stride + p.x;
            for j in 0..w {
                let base = base_row + ((j as i32) << upsample_above);
                let sample = if base < max_base_x {
                    let b = (base + 2) as usize;
                    round2(above[b] * (32 - shift) + above[b + 1] * shift, 5)
                } else {
                    above[(max_base_x + 2) as usize]
                };
                buf[row + j] = sample as u16;
            }
        }
    } else if p_angle < 180 {
        let dx = tables_defs::DR_INTRA_DERIVATIVE[(180 - p_angle) as usize];
        let dy = tables_defs::DR_INTRA_DERIVATIVE[(p_angle - 90) as usize];
        let min_base = -(1i32 << upsample_above);
        for i in 0..h {
            let row = (p.y + i) * stride + p.x;
            for j in 0..w {
                let idx = ((j as i32) << 6) - (i as i32 + 1) * dx;
                let base = idx >> (6 - upsample_above);
                let sample = if base >= min_base {
                    let shift = ((idx << upsample_above) >> 1) & 0x1f;
                    let b = (base + 2) as usize;
                    round2(above[b] * (32 - shift) + above[b + 1] * shift, 5)
                } else {
                    let idx = ((i as i32) << 6) - (j as i32 + 1) * dy;
                    let base = idx >> (6 - upsample_left);
                    let shift = ((idx << upsample_left) >> 1) & 0x1f;
                    let b = (base + 2) as usize;
                    round2(left[b] * (32 - shift) + left[b + 1] * shift, 5)
                };
                buf[row + j] = sample as u16;
            }
        }
    } else {
        let dy = tables_defs::DR_INTRA_DERIVATIVE[(270 - p_angle) as usize];
        for i in 0..h {
            let row = (p.y + i) * stride + p.x;
            for j in 0..w {
                let idx = (j as i32 + 1) * dy;
                let base = (idx >> (6 - upsample_left)) + ((i as i32) << upsample_left);
                let shift = ((idx << upsample_left) >> 1) & 0x1f;
                let b = (base + 2) as usize;
                buf[row + j] = round2(left[b] * (32 - shift) + left[b + 1] * shift, 5) as u16;
            }
        }
    }
}

/// 7.11.2.5
fn dc_intra(
    buf: &mut [u16],
    stride: usize,
    p: &IntraPredParams,
    above: &[i32; 132],
    left: &[i32; 132],
    w: usize,
    h: usize,
) {
    let avg = if p.have_left && p.have_above {
        let mut sum = 0i32;
        for &v in &left[2..2 + h] {
            sum += v;
        }
        for &v in &above[2..2 + w] {
            sum += v;
        }
        ((sum + ((w + h) as i32 >> 1)) / (w + h) as i32) as u16
    } else if p.have_left {
        let mut sum = 0i32;
        for &v in &left[2..2 + h] {
            sum += v;
        }
        clip1((sum + (h as i32 >> 1)) >> p.log2_h, p.bit_depth)
    } else if p.have_above {
        let mut sum = 0i32;
        for &v in &above[2..2 + w] {
            sum += v;
        }
        clip1((sum + (w as i32 >> 1)) >> p.log2_w, p.bit_depth)
    } else {
        1u16 << (p.bit_depth - 1)
    };
    for i in 0..h {
        let row = (p.y + i) * stride + p.x;
        buf[row..row + w].fill(avg);
    }
}

/// 7.11.2.6
fn smooth_intra(
    buf: &mut [u16],
    stride: usize,
    p: &IntraPredParams,
    above: &[i32; 132],
    left: &[i32; 132],
    w: usize,
    h: usize,
) {
    let wx = smooth_weights(p.log2_w);
    let wy = smooth_weights(p.log2_h);
    let right_above = above[2 + w - 1];
    let bottom_left = left[2 + h - 1];
    match p.mode {
        SMOOTH_PRED => {
            for i in 0..h {
                let row = (p.y + i) * stride + p.x;
                let yw = wy[i];
                let l = left[2 + i];
                for j in 0..w {
                    let xw = wx[j];
                    let pred = yw * above[2 + j]
                        + (256 - yw) * bottom_left
                        + xw * l
                        + (256 - xw) * right_above;
                    buf[row + j] = round2(pred, 9) as u16;
                }
            }
        }
        SMOOTH_V_PRED => {
            for (i, &yw) in wy.iter().enumerate().take(h) {
                let row = (p.y + i) * stride + p.x;
                for j in 0..w {
                    let pred = yw * above[2 + j] + (256 - yw) * bottom_left;
                    buf[row + j] = round2(pred, 8) as u16;
                }
            }
        }
        _ => {
            for i in 0..h {
                let row = (p.y + i) * stride + p.x;
                let l = left[2 + i];
                for j in 0..w {
                    let xw = wx[j];
                    let pred = xw * l + (256 - xw) * right_above;
                    buf[row + j] = round2(pred, 8) as u16;
                }
            }
        }
    }
}

fn smooth_weights(log2_n: usize) -> &'static [i32] {
    match log2_n {
        2 => &tables_defs::SM_WEIGHTS_TX_4X4,
        3 => &tables_defs::SM_WEIGHTS_TX_8X8,
        4 => &tables_defs::SM_WEIGHTS_TX_16X16,
        5 => &tables_defs::SM_WEIGHTS_TX_32X32,
        _ => &tables_defs::SM_WEIGHTS_TX_64X64,
    }
}

/// 7.11.2.9
fn edge_filter_strength(w: usize, h: usize, filter_type: bool, delta: i32) -> usize {
    let d = delta.abs();
    let blk_wh = w + h;
    if !filter_type {
        if blk_wh <= 8 {
            usize::from(d >= 56)
        } else if blk_wh <= 16 {
            usize::from(d >= 40)
        } else if blk_wh <= 24 {
            usize::from(d >= 8) + usize::from(d >= 16) + usize::from(d >= 32)
        } else if blk_wh <= 32 {
            1 + usize::from(d >= 4) + usize::from(d >= 32)
        } else {
            3
        }
    } else if blk_wh <= 8 {
        usize::from(d >= 40) + usize::from(d >= 64)
    } else if blk_wh <= 16 {
        usize::from(d >= 20) + usize::from(d >= 48)
    } else if blk_wh <= 24 {
        if d >= 4 { 3 } else { 0 }
    } else {
        3
    }
}

/// 7.11.2.10
fn edge_upsample_selection(w: usize, h: usize, filter_type: bool, delta: i32) -> bool {
    let d = delta.abs();
    let blk_wh = w + h;
    if d <= 0 || d >= 40 {
        false
    } else if !filter_type {
        blk_wh <= 16
    } else {
        blk_wh <= 8
    }
}

/// 7.11.2.11
fn intra_edge_upsample(buf: &mut [i32; 132], num_px: usize, bit_depth: i32) {
    let mut dup = [0i32; 20];
    dup[0] = buf[1];
    dup[1..(num_px + 2)].copy_from_slice(&buf[1..(num_px + 2)]);
    dup[num_px + 2] = buf[num_px + 1];

    buf[0] = dup[0];
    for i in 0..num_px {
        let s = -dup[i] + 9 * dup[i + 1] + 9 * dup[i + 2] - dup[i + 3];
        buf[2 * i + 1] = i32::from(clip1(round2(s, 4), bit_depth));
        buf[2 * i + 2] = dup[i + 2];
    }
}

/// 7.11.2.12
fn intra_edge_filter(buf: &mut [i32; 132], sz: usize, strength: usize) {
    if strength == 0 {
        return;
    }
    let mut edge = [0i32; 130];
    edge[..sz].copy_from_slice(&buf[1..1 + sz]);
    let kernel = &tables_defs::INTRA_EDGE_KERNEL[strength - 1];
    for i in 1..sz {
        let mut s = 0i32;
        for (j, &tap) in kernel.iter().enumerate().take(INTRA_EDGE_TAPS) {
            let k = (i as isize - 2 + j as isize).clamp(0, sz as isize - 1) as usize;
            s += tap * edge[k];
        }
        buf[1 + i] = (s + 8) >> 4;
    }
}

/// 7.11.4
pub(super) fn predict_palette(
    buf: &mut [u16],
    stride: usize,
    (start_x, start_y): (usize, usize),
    (x, y): (usize, usize),
    tx_sz: usize,
    palette: &[u16; 8],
    map: &[[u8; 64]; 64],
) {
    let w = tables_defs::TX_WIDTH[tx_sz];
    let h = tables_defs::TX_HEIGHT[tx_sz];
    for i in 0..h {
        let row = (start_y + i) * stride + start_x;
        let map_row = &map[y * 4 + i];
        for j in 0..w {
            buf[row + j] = palette[usize::from(map_row[x * 4 + j])];
        }
    }
}

pub(super) struct CflParams {
    pub(super) start_x: usize,
    pub(super) start_y: usize,
    pub(super) tx_sz: usize,
    pub(super) sub_x: usize,
    pub(super) sub_y: usize,
    pub(super) max_luma_w: usize,
    pub(super) max_luma_h: usize,
    pub(super) alpha: i32,
    pub(super) bit_depth: i32,
}

/// 7.11.5
pub(super) fn predict_chroma_from_luma(
    luma: &[u16],
    luma_stride: usize,
    chroma: &mut [u16],
    chroma_stride: usize,
    p: &CflParams,
) {
    let w = tables_defs::TX_WIDTH[p.tx_sz];
    let h = tables_defs::TX_HEIGHT[p.tx_sz];
    let mut l_buf = [[0i32; 32]; 32];
    let mut luma_avg = 0i32;
    let shift = 3 - p.sub_x - p.sub_y;
    for (i, l_row) in l_buf.iter_mut().enumerate().take(h) {
        let luma_y = ((p.start_y + i) << p.sub_y).min(p.max_luma_h - (1 << p.sub_y));
        for (j, l_val) in l_row.iter_mut().enumerate().take(w) {
            let luma_x = ((p.start_x + j) << p.sub_x).min(p.max_luma_w - (1 << p.sub_x));
            let mut t = 0i32;
            for dy in 0..=p.sub_y {
                for dx in 0..=p.sub_x {
                    t += i32::from(luma[(luma_y + dy) * luma_stride + luma_x + dx]);
                }
            }
            let v = t << shift;
            *l_val = v;
            luma_avg += v;
        }
    }
    let log2_area =
        (tables_defs::TX_WIDTH_LOG2[p.tx_sz] + tables_defs::TX_HEIGHT_LOG2[p.tx_sz]) as u32;
    luma_avg = round2(luma_avg, log2_area);

    for (i, l_row) in l_buf.iter().enumerate().take(h) {
        let row = (p.start_y + i) * chroma_stride + p.start_x;
        for (j, &l_val) in l_row.iter().enumerate().take(w) {
            let dc = i32::from(chroma[row + j]);
            let scaled = round2_signed(p.alpha * (l_val - luma_avg), 6);
            chroma[row + j] = clip1(dc + scaled, p.bit_depth);
        }
    }
}
