//! 7.15: constrained directional enhancement filter (CDEF).

use alloc::vec::Vec;

use super::descriptor::floor_log2;
use super::syntax_defs::{CodedFrameHeader, SequenceHeader};
use super::tables_defs;
use super::tile::FrameDecodeState;

const MI_SIZE: usize = 4;
const MI_SIZE_LOG2: usize = 2;

/// 7.15
pub(super) fn cdef(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    state: &mut FrameDecodeState,
) -> [Vec<u16>; 3] {
    let off = header.coded_lossless || header.allow_intrabc || !sequence.enable_cdef;
    if off && !header.uses_lr {
        return core::mem::take(&mut state.curr_frame);
    }
    let mut cdef_frame = state.curr_frame.clone();
    if off {
        return cdef_frame;
    }
    let step4 = 2usize;
    let cdef_mask4 = !15usize;
    let mut r = 0;
    while r < state.mi_rows {
        let mut c = 0;
        while c < state.mi_cols {
            let base_r = r & cdef_mask4;
            let base_c = c & cdef_mask4;
            let idx = state.cdef_idx[base_r * state.stride + base_c];
            if idx >= 0 {
                cdef_block(sequence, header, state, &mut cdef_frame, r, c, idx as usize);
            }
            c += step4;
        }
        r += step4;
    }
    if !header.uses_lr {
        state.curr_frame = Default::default();
    }
    cdef_frame
}

/// 7.15.1
fn cdef_block(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    state: &FrameDecodeState,
    cdef_frame: &mut [Vec<u16>; 3],
    r: usize,
    c: usize,
    idx: usize,
) {
    let s = state.stride;
    let skip = state.skips[r * s + c]
        && state.skips[(r + 1) * s + c]
        && state.skips[r * s + c + 1]
        && state.skips[(r + 1) * s + c + 1];
    if skip {
        return;
    }

    let bit_depth = sequence.bit_depth;
    let coeff_shift = (bit_depth - 8) as u32;
    let (y_dir, var) = cdef_direction(state, r, c, coeff_shift);

    let raw_pri = header.cdef_y_pri_strength[idx] << coeff_shift;
    let sec_str = header.cdef_y_sec_strength[idx] << coeff_shift;
    let dir = if raw_pri == 0 { 0 } else { y_dir };
    let var_str = if (var >> 6) != 0 {
        floor_log2((var >> 6) as u32).min(12) as i32
    } else {
        0
    };
    let pri_str = if var != 0 {
        (raw_pri * (4 + var_str) + 8) >> 4
    } else {
        0
    };
    let damping = header.cdef_damping + coeff_shift as i32;
    let mut params = CdefFilterParams {
        plane: 0,
        r,
        c,
        pri_str,
        sec_str,
        damping,
        dir,
        coeff_shift,
    };
    cdef_filter(sequence, state, &mut cdef_frame[0], &params);

    if sequence.mono_chrome {
        return;
    }
    let uv_pri = header.cdef_uv_pri_strength[idx] << coeff_shift;
    let uv_sec = header.cdef_uv_sec_strength[idx] << coeff_shift;
    let sub_x = usize::from(sequence.subsampling_x);
    let sub_y = usize::from(sequence.subsampling_y);
    let uv_dir = if uv_pri == 0 {
        0
    } else {
        tables_defs::CDEF_UV_DIR[sub_x][sub_y][y_dir]
    };
    params.pri_str = uv_pri;
    params.sec_str = uv_sec;
    params.damping = header.cdef_damping + coeff_shift as i32 - 1;
    params.dir = uv_dir;
    params.plane = 1;
    cdef_filter(sequence, state, &mut cdef_frame[1], &params);
    params.plane = 2;
    cdef_filter(sequence, state, &mut cdef_frame[2], &params);
}

/// 7.15.2
fn cdef_direction(state: &FrameDecodeState, r: usize, c: usize, coeff_shift: u32) -> (usize, i32) {
    let mut partial = [[0i64; 15]; 8];
    let mut cost = [0i64; 8];
    let x0 = c << MI_SIZE_LOG2;
    let y0 = r << MI_SIZE_LOG2;
    let stride = state.plane_stride[0];
    let luma = &state.curr_frame[0];

    for i in 0..8 {
        let row = (y0 + i) * stride + x0;
        for j in 0..8 {
            let x = i64::from(luma[row + j] >> coeff_shift) - 128;
            partial[0][i + j] += x;
            partial[1][i + j / 2] += x;
            partial[2][i] += x;
            partial[3][3 + i - j / 2] += x;
            partial[4][7 + i - j] += x;
            partial[5][3 - i / 2 + j] += x;
            partial[6][j] += x;
            partial[7][i / 2 + j] += x;
        }
    }

    for &v in &partial[2][..8] {
        cost[2] += v * v;
    }
    for &v in &partial[6][..8] {
        cost[6] += v * v;
    }
    cost[2] *= i64::from(tables_defs::DIV_TABLE[8]);
    cost[6] *= i64::from(tables_defs::DIV_TABLE[8]);

    for i in 0..7 {
        let d = i64::from(tables_defs::DIV_TABLE[i + 1]);
        cost[0] += (partial[0][i] * partial[0][i] + partial[0][14 - i] * partial[0][14 - i]) * d;
        cost[4] += (partial[4][i] * partial[4][i] + partial[4][14 - i] * partial[4][14 - i]) * d;
    }
    cost[0] += partial[0][7] * partial[0][7] * i64::from(tables_defs::DIV_TABLE[8]);
    cost[4] += partial[4][7] * partial[4][7] * i64::from(tables_defs::DIV_TABLE[8]);

    for i in (1..8).step_by(2) {
        for j in 0..5 {
            cost[i] += partial[i][3 + j] * partial[i][3 + j];
        }
        cost[i] *= i64::from(tables_defs::DIV_TABLE[8]);
        for j in 0..3 {
            let d = i64::from(tables_defs::DIV_TABLE[2 * j + 2]);
            cost[i] +=
                (partial[i][j] * partial[i][j] + partial[i][10 - j] * partial[i][10 - j]) * d;
        }
    }

    let mut best_cost = 0i64;
    let mut y_dir = 0usize;
    for (i, &c_val) in cost.iter().enumerate() {
        if c_val > best_cost {
            best_cost = c_val;
            y_dir = i;
        }
    }
    let var = ((best_cost - cost[(y_dir + 4) & 7]) >> 10) as i32;
    (y_dir, var)
}

struct CdefFilterParams {
    plane: usize,
    r: usize,
    c: usize,
    pri_str: i32,
    sec_str: i32,
    damping: i32,
    dir: usize,
    coeff_shift: u32,
}

/// 7.15.3
fn cdef_filter(
    sequence: &SequenceHeader,
    state: &FrameDecodeState,
    dst: &mut [u16],
    p: &CdefFilterParams,
) {
    if p.pri_str == 0 && p.sec_str == 0 {
        return;
    }
    let sub_x = usize::from(p.plane > 0 && sequence.subsampling_x);
    let sub_y = usize::from(p.plane > 0 && sequence.subsampling_y);
    let x0 = (p.c * MI_SIZE) >> sub_x;
    let y0 = (p.r * MI_SIZE) >> sub_y;
    let w = 8 >> sub_x;
    let h = 8 >> sub_y;
    let stride = state.plane_stride[p.plane];
    let src = &state.curr_frame[p.plane];

    for i in 0..h {
        let row = (y0 + i) * stride + x0;
        for j in 0..w {
            dst[row + j] =
                cdef_filter_sample(src, stride, state, p, (x0 + j, y0 + i), (sub_x, sub_y));
        }
    }
}

#[derive(Clone, Copy)]
struct CdefTap {
    dir: usize,
    dist: usize,
    sign: isize,
}

fn cdef_filter_sample(
    src: &[u16],
    stride: usize,
    state: &FrameDecodeState,
    p: &CdefFilterParams,
    (x_pos, y_pos): (usize, usize),
    (sub_x, sub_y): (usize, usize),
) -> u16 {
    let x = i32::from(src[y_pos * stride + x_pos]);
    let mut sum = 0i32;
    let mut max = x;
    let mut min = x;
    let tap_idx = ((p.pri_str >> p.coeff_shift) & 1) as usize;
    for k in 0..2 {
        let pri_tap = tables_defs::CDEF_PRI_TAPS[tap_idx][k];
        let sec_tap = tables_defs::CDEF_SEC_TAPS[tap_idx][k];
        for sign in [-1isize, 1] {
            if let Some(val) = cdef_get_at(
                src,
                stride,
                state,
                (x_pos, y_pos),
                CdefTap {
                    dir: p.dir,
                    dist: k,
                    sign,
                },
                (sub_x, sub_y),
            ) {
                sum += pri_tap * constrain(val - x, p.pri_str, p.damping);
                max = max.max(val);
                min = min.min(val);
            }
            for dir_off in [6usize, 2] {
                if let Some(val) = cdef_get_at(
                    src,
                    stride,
                    state,
                    (x_pos, y_pos),
                    CdefTap {
                        dir: (p.dir + dir_off) & 7,
                        dist: k,
                        sign,
                    },
                    (sub_x, sub_y),
                ) {
                    sum += sec_tap * constrain(val - x, p.sec_str, p.damping);
                    max = max.max(val);
                    min = min.min(val);
                }
            }
        }
    }
    let delta = (8 + sum - i32::from(sum < 0)) >> 4;
    (x + delta).clamp(min, max) as u16
}

fn cdef_get_at(
    src: &[u16],
    stride: usize,
    state: &FrameDecodeState,
    (x_pos, y_pos): (usize, usize),
    tap: CdefTap,
    (sub_x, sub_y): (usize, usize),
) -> Option<i32> {
    let dy = tables_defs::CDEF_DIRECTIONS[tap.dir][tap.dist][0] as isize;
    let dx = tables_defs::CDEF_DIRECTIONS[tap.dir][tap.dist][1] as isize;
    let y = y_pos as isize + tap.sign * dy;
    let x = x_pos as isize + tap.sign * dx;
    let cand_r = (y << sub_y) >> MI_SIZE_LOG2;
    let cand_c = (x << sub_x) >> MI_SIZE_LOG2;
    if cand_r >= 0
        && cand_r < state.mi_rows as isize
        && cand_c >= 0
        && cand_c < state.mi_cols as isize
    {
        Some(i32::from(src[y as usize * stride + x as usize]))
    } else {
        None
    }
}

/// 7.15.3 (`constrain`)
fn constrain(diff: i32, threshold: i32, damping: i32) -> i32 {
    if threshold == 0 {
        return 0;
    }
    let damping_adj = (damping - floor_log2(threshold as u32) as i32).max(0);
    let sign = if diff < 0 { -1 } else { 1 };
    let abs_diff = diff.abs();
    sign * (threshold - (abs_diff >> damping_adj)).clamp(0, abs_diff)
}
