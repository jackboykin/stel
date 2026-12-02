//! 7.14: loop filter process.

use super::frame::{CodedFrameHeader, MAX_LOOP_FILTER};
use super::intra::round2;
use super::sequence::SequenceHeader;
use super::tables_defs;
use super::tile::FrameDecodeState;

const MI_SIZE: usize = 4;
const INTRA_FRAME: i8 = 0;
const SEG_LVL_ALT_LF_Y_V: usize = 1;
const NEARESTMV: u8 = 14;
const GLOBALMV: u8 = 16;
const GLOBAL_GLOBALMV: u8 = 24;

/// 7.14.1
pub(super) fn loop_filter(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    state: &mut FrameDecodeState,
) {
    let num_planes = if sequence.color_config.mono_chrome {
        1
    } else {
        3
    };
    for plane in 0..num_planes {
        if plane > 0 && header.loop_filter.level[1 + plane] == 0 {
            continue;
        }
        let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
        let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
        let row_step = 1usize << sub_y;
        let col_step = 1usize << sub_x;
        for pass in 0..2 {
            let mut row = 0;
            while row < state.mi_rows {
                let mut col = 0;
                while col < state.mi_cols {
                    loop_filter_edge(sequence, header, state, plane, pass, row, col);
                    col += col_step;
                }
                row += row_step;
            }
        }
    }
}

/// 7.14.2
fn loop_filter_edge(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    state: &mut FrameDecodeState,
    plane: usize,
    pass: usize,
    row: usize,
    col: usize,
) {
    let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
    let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
    let (dx, dy) = if pass == 0 { (1usize, 0usize) } else { (0, 1) };
    let x = col * MI_SIZE;
    let y = row * MI_SIZE;
    let row = row | sub_y;
    let col = col | sub_x;

    let on_screen = x < header.frame_width as usize
        && y < header.frame_height as usize
        && !(pass == 0 && x == 0)
        && !(pass == 1 && y == 0);
    if !on_screen {
        return;
    }

    let x_p = x >> sub_x;
    let y_p = y >> sub_y;
    let prev_row = row - (dy << sub_y);
    let prev_col = col - (dx << sub_x);

    let idx = row * state.stride + col;
    let mi_size = state.mi_sizes[idx];
    let lf_stride = state.lf_tx_stride[plane];
    let tx_sz =
        state.loopfilter_tx_sizes[plane][(row >> sub_y) * lf_stride + (col >> sub_x)] as usize;
    let prev_tx_sz = state.loopfilter_tx_sizes[plane]
        [(prev_row >> sub_y) * lf_stride + (prev_col >> sub_x)] as usize;
    let plane_size = tables_defs::SUBSAMPLED_SIZE[mi_size][sub_x][sub_y];
    let skip = state.skips[idx];
    let is_intra = state.ref_frames[idx][0] <= INTRA_FRAME;

    let is_block_edge = if pass == 0 {
        x_p.is_multiple_of(tables_defs::NUM_4X4_BLOCKS_WIDE[plane_size] * MI_SIZE)
    } else {
        y_p.is_multiple_of(tables_defs::NUM_4X4_BLOCKS_HIGH[plane_size] * MI_SIZE)
    };
    let is_tx_edge = if pass == 0 {
        x_p.is_multiple_of(tables_defs::TX_WIDTH[tx_sz])
    } else {
        y_p.is_multiple_of(tables_defs::TX_HEIGHT[tx_sz])
    };
    let apply_filter = is_tx_edge && (is_block_edge || !skip || is_intra);
    if !apply_filter {
        return;
    }

    let filter_size = filter_size(tx_sz, prev_tx_sz, pass, plane);
    let mut strength = adaptive_filter_strength(header, state, row, col, plane, pass);
    if strength.lvl == 0 {
        strength = adaptive_filter_strength(header, state, prev_row, prev_col, plane, pass);
    }
    if strength.lvl == 0 {
        return;
    }

    let params = SampleFilterParams {
        stride: state.plane_stride[plane],
        plane,
        strength,
        dx,
        dy,
        filter_size,
        bit_depth: sequence.color_config.bit_depth,
    };
    let buf = &mut state.curr_frame[plane];
    for i in 0..MI_SIZE {
        sample_filtering(buf, &params, x_p + dy * i, y_p + dx * i);
    }
}

/// 7.14.3
fn filter_size(tx_sz: usize, prev_tx_sz: usize, pass: usize, plane: usize) -> usize {
    let base_size = if pass == 0 {
        tables_defs::TX_WIDTH[prev_tx_sz].min(tables_defs::TX_WIDTH[tx_sz])
    } else {
        tables_defs::TX_HEIGHT[prev_tx_sz].min(tables_defs::TX_HEIGHT[tx_sz])
    };
    if plane == 0 {
        base_size.min(16)
    } else {
        base_size.min(8)
    }
}

struct FilterStrength {
    lvl: i32,
    limit: i32,
    blimit: i32,
    thresh: i32,
}

struct SampleFilterParams {
    stride: usize,
    plane: usize,
    strength: FilterStrength,
    dx: usize,
    dy: usize,
    filter_size: usize,
    bit_depth: u8,
}

/// 7.14.4
fn adaptive_filter_strength(
    header: &CodedFrameHeader,
    state: &FrameDecodeState,
    row: usize,
    col: usize,
    plane: usize,
    pass: usize,
) -> FilterStrength {
    let idx = row * state.stride + col;
    let segment = usize::from(state.segment_ids[idx]);
    let r = state.ref_frames[idx][0];
    let mode = state.y_modes[idx];
    let mode_type = usize::from(mode >= NEARESTMV && mode != GLOBALMV && mode != GLOBAL_GLOBALMV);
    let delta_lf = if header.delta_lf.as_ref().is_some_and(|d| d.delta_lf_multi) {
        let i = if plane == 0 { pass } else { plane + 1 };
        i32::from(state.delta_lfs[idx][i])
    } else {
        i32::from(state.delta_lfs[idx][0])
    };
    let lvl =
        adaptive_filter_strength_selection(header, segment, r, mode_type, delta_lf, plane, pass);
    let sharpness = i32::from(header.loop_filter.sharpness);
    let shift = if sharpness > 4 {
        2
    } else if sharpness > 0 {
        1
    } else {
        0
    };
    let limit = if sharpness > 0 {
        (lvl >> shift).clamp(1, 9 - sharpness)
    } else {
        (lvl >> shift).max(1)
    };
    let blimit = 2 * (lvl + 2) + limit;
    let thresh = lvl >> 4;
    FilterStrength {
        lvl,
        limit,
        blimit,
        thresh,
    }
}

/// 7.14.5
fn adaptive_filter_strength_selection(
    header: &CodedFrameHeader,
    segment: usize,
    r: i8,
    mode_type: usize,
    delta_lf: i32,
    plane: usize,
    pass: usize,
) -> i32 {
    let i = if plane == 0 { pass } else { plane + 1 };
    let mut lvl_seg = (delta_lf + i32::from(header.loop_filter.level[i])).clamp(0, MAX_LOOP_FILTER);
    let feature = SEG_LVL_ALT_LF_Y_V + i;
    if let Some(seg) = &header.segmentation
        && seg.feature_enabled[segment][feature]
    {
        lvl_seg = (seg.feature_data[segment][feature] + lvl_seg).clamp(0, MAX_LOOP_FILTER);
    }
    if header.loop_filter.delta_enabled {
        let n_shift = lvl_seg >> 5;
        if r == INTRA_FRAME {
            lvl_seg += i32::from(header.loop_filter.ref_deltas[0]) << n_shift;
        } else {
            lvl_seg += (i32::from(header.loop_filter.ref_deltas[r as usize]) << n_shift)
                + (i32::from(header.loop_filter.mode_deltas[mode_type]) << n_shift);
        }
        lvl_seg = lvl_seg.clamp(0, MAX_LOOP_FILTER);
    }
    lvl_seg
}

struct FilterMasks {
    hev: bool,
    filter: bool,
    flat: bool,
    flat2: bool,
}

/// 7.14.6.1
fn sample_filtering(buf: &mut [u16], p: &SampleFilterParams, x: usize, y: usize) {
    let masks = filter_mask(buf, p, x, y);
    if !masks.filter {
        return;
    }
    if p.filter_size == 4 || !masks.flat {
        narrow_filter(buf, p, x, y, masks.hev);
    } else if p.filter_size == 8 || !masks.flat2 {
        wide_filter(buf, p, x, y, 3);
    } else {
        wide_filter(buf, p, x, y, 4);
    }
}

/// 7.14.6.2
fn filter_mask(buf: &[u16], p: &SampleFilterParams, x: usize, y: usize) -> FilterMasks {
    let step = p.dy * p.stride + p.dx;
    let base = y * p.stride + x;
    let q0 = i32::from(buf[base]);
    let q1 = i32::from(buf[base + step]);
    let p0 = i32::from(buf[base - step]);
    let p1 = i32::from(buf[base - step * 2]);

    let bd_shift = p.bit_depth - 8;
    let thresh_bd = p.strength.thresh << bd_shift;
    let hev = (p1 - p0).abs() > thresh_bd || (q1 - q0).abs() > thresh_bd;

    let filter_len = if p.filter_size == 4 {
        4
    } else if p.plane != 0 {
        6
    } else if p.filter_size == 8 {
        8
    } else {
        16
    };

    let limit_bd = p.strength.limit << bd_shift;
    let blimit_bd = p.strength.blimit << bd_shift;
    let mut bad = (p1 - p0).abs() > limit_bd
        || (q1 - q0).abs() > limit_bd
        || (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 > blimit_bd;
    let mut p2 = 0;
    let mut q2 = 0;
    let mut p3 = 0;
    let mut q3 = 0;
    if filter_len >= 6 {
        q2 = i32::from(buf[base + step * 2]);
        p2 = i32::from(buf[base - step * 3]);
        bad |= (p2 - p1).abs() > limit_bd || (q2 - q1).abs() > limit_bd;
    }
    if filter_len >= 8 {
        q3 = i32::from(buf[base + step * 3]);
        p3 = i32::from(buf[base - step * 4]);
        bad |= (p3 - p2).abs() > limit_bd || (q3 - q2).abs() > limit_bd;
    }
    let filter = !bad;

    let threshold_bd = 1i32 << bd_shift;
    let flat = if p.filter_size >= 8 {
        let mut not_flat = (p1 - p0).abs() > threshold_bd
            || (q1 - q0).abs() > threshold_bd
            || (p2 - p0).abs() > threshold_bd
            || (q2 - q0).abs() > threshold_bd;
        if filter_len >= 8 {
            not_flat |= (p3 - p0).abs() > threshold_bd || (q3 - q0).abs() > threshold_bd;
        }
        !not_flat
    } else {
        false
    };

    let flat2 = if p.filter_size >= 16 {
        let q4 = i32::from(buf[base + step * 4]);
        let q5 = i32::from(buf[base + step * 5]);
        let q6 = i32::from(buf[base + step * 6]);
        let p4 = i32::from(buf[base - step * 5]);
        let p5 = i32::from(buf[base - step * 6]);
        let p6 = i32::from(buf[base - step * 7]);
        let not_flat = (p6 - p0).abs() > threshold_bd
            || (q6 - q0).abs() > threshold_bd
            || (p5 - p0).abs() > threshold_bd
            || (q5 - q0).abs() > threshold_bd
            || (p4 - p0).abs() > threshold_bd
            || (q4 - q0).abs() > threshold_bd;
        !not_flat
    } else {
        false
    };

    FilterMasks {
        hev,
        filter,
        flat,
        flat2,
    }
}

/// 7.14.6.3
fn narrow_filter(buf: &mut [u16], p: &SampleFilterParams, x: usize, y: usize, hev: bool) {
    let step = p.dy * p.stride + p.dx;
    let base = y * p.stride + x;
    let half = 1i32 << (p.bit_depth - 1);
    let clamp = |v: i32| v.clamp(-half, half - 1);

    let qs0 = i32::from(buf[base]) - half;
    let qs1 = i32::from(buf[base + step]) - half;
    let ps0 = i32::from(buf[base - step]) - half;
    let ps1 = i32::from(buf[base - step * 2]) - half;

    let filter = if hev { clamp(ps1 - qs1) } else { 0 };
    let filter = clamp(filter + 3 * (qs0 - ps0));
    let filter1 = clamp(filter + 4) >> 3;
    let filter2 = clamp(filter + 3) >> 3;
    buf[base] = (clamp(qs0 - filter1) + half) as u16;
    buf[base - step] = (clamp(ps0 + filter2) + half) as u16;
    if !hev {
        let filter = round2(filter1, 1);
        buf[base + step] = (clamp(qs1 - filter) + half) as u16;
        buf[base - step * 2] = (clamp(ps1 + filter) + half) as u16;
    }
}

/// 7.14.6.4
fn wide_filter(buf: &mut [u16], p: &SampleFilterParams, x: usize, y: usize, log2_size: u32) {
    let n: isize = if log2_size == 4 {
        6
    } else if p.plane == 0 {
        3
    } else {
        2
    };
    let n2: isize = if log2_size == 3 && p.plane == 0 { 0 } else { 1 };
    let step = (p.dy * p.stride + p.dx) as isize;
    let base = (y * p.stride + x) as isize;
    let mut f = [0u16; 12];
    for i in -n..n {
        let mut t = 0i32;
        for j in -n..=n {
            let pos = (i + j).clamp(-(n + 1), n);
            let tap = if j.abs() <= n2 { 2 } else { 1 };
            t += i32::from(buf[(base + pos * step) as usize]) * tap;
        }
        f[(i + n) as usize] = round2(t, log2_size) as u16;
    }
    for i in -n..n {
        buf[(base + i * step) as usize] = f[(i + n) as usize];
    }
}
