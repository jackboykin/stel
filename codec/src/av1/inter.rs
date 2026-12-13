//! 7.11.3: inter prediction (subpel, scaled, intrabc, warp, OBMC, compound).

use alloc::vec;
use alloc::vec::Vec;

use super::super::Error;
use super::frame::{
    CodedFrameHeader, EIGHTTAP, LAST_FRAME, ReferenceStore, TRANSLATION, get_relative_dist,
};
use super::intra::{clip1, round2};
use super::motion::{INTRA_FRAME, WarpSamples};
use super::sequence::SequenceHeader;
use super::tables_defs;
use super::tile::FrameDecodeState;

const MI_SIZE: usize = 4;
const FILTER_BITS: u32 = 7;
const SUBPEL_BITS: u32 = 4;
const SUBPEL_MASK: usize = 15;
const SCALE_SUBPEL_BITS: u32 = 10;
const REF_SCALE_SHIFT: u32 = 14;

const WARPEDMODEL_PREC_BITS: i32 = 16;
const WARP_PARAM_REDUCE_BITS: u32 = 6;
const WARPEDDIFF_PREC_BITS: u32 = 10;
const WARPEDPIXEL_PREC_SHIFTS: i32 = 64;
const WARPEDMODEL_TRANS_CLAMP: i64 = 1 << 23;
const WARPEDMODEL_NONDIAGAFFINE_CLAMP: i64 = 1 << 13;
const DIV_LUT_BITS: u32 = 8;
const DIV_LUT_PREC_BITS: u32 = 14;
const LS_MV_MAX: i32 = 256;
const MASK_MASTER_SIZE: i32 = 64;
const MAX_SB_SIZE: usize = 128;
const MAX_FRAME_DISTANCE: i32 = 31;

const BLOCK_8X8: usize = 3;
const EIGHTTAP_SMOOTH: u8 = 1;
const EIGHTTAP_SHARP: u8 = 2;

const GLOBALMV: u8 = 16;
const GLOBAL_GLOBALMV: u8 = 24;

const OBMC: u8 = 1;
const LOCALWARP: u8 = 2;

pub(super) const COMPOUND_WEDGE: u8 = 0;
pub(super) const COMPOUND_DIFFWTD: u8 = 1;
pub(super) const COMPOUND_AVERAGE: u8 = 2;
pub(super) const COMPOUND_INTRA: u8 = 3;
pub(super) const COMPOUND_DISTANCE: u8 = 4;

pub(super) const II_DC_PRED: u8 = 0;
pub(super) const II_V_PRED: u8 = 1;
pub(super) const II_H_PRED: u8 = 2;
pub(super) const II_SMOOTH_PRED: u8 = 3;

const WEDGE_HORIZONTAL: usize = 0;
const WEDGE_VERTICAL: usize = 1;
const WEDGE_OBLIQUE27: usize = 2;
const WEDGE_OBLIQUE63: usize = 3;
const WEDGE_OBLIQUE117: usize = 4;

/// Per-block inter prediction parameters passed from 5.11.33 to 7.11.3.
pub(super) struct InterBlockParams<'a> {
    pub(super) mi_row: usize,
    pub(super) mi_col: usize,
    pub(super) mi_size: usize,
    pub(super) avail_u: bool,
    pub(super) avail_l: bool,
    pub(super) y_mode: u8,
    pub(super) motion_mode: u8,
    pub(super) use_intrabc: bool,
    pub(super) interintra: bool,
    pub(super) interintra_mode: u8,
    pub(super) wedge_interintra: bool,
    pub(super) compound_type: u8,
    pub(super) wedge_index: usize,
    pub(super) wedge_sign: u8,
    pub(super) mask_type: u8,
    pub(super) mv0: [i32; 2],
    pub(super) warp_samples: &'a WarpSamples,
}

/// Cross-plane state shared by luma and chroma inside one `compute_prediction`.
#[derive(Default)]
pub(super) struct InterPredState {
    local_valid: bool,
    local_warp_params: [i32; 6],
    mask: Vec<u8>,
    mask_w: usize,
}

struct RoundVars {
    round0: u32,
    round1: u32,
    post_round: u32,
}

struct ScalingResult {
    start_x: i32,
    start_y: i32,
    step_x: i32,
    step_y: i32,
}

struct RefDims {
    upscaled_w: u32,
    height: u32,
}

struct ShearParams {
    valid: bool,
    alpha: i32,
    beta: i32,
    gamma: i32,
    delta: i32,
}

fn round2_signed_i64(x: i64, n: u32) -> i64 {
    if n == 0 {
        x
    } else if x >= 0 {
        (x + (1i64 << (n - 1))) >> n
    } else {
        -((-x + (1i64 << (n - 1))) >> n)
    }
}

fn round2_i32_any(x: i32, n: u32) -> i32 {
    if n == 0 {
        x
    } else {
        (x + (1i32 << (n - 1))) >> n
    }
}

/// 7.11.3.2
fn rounding_variables(bit_depth: u8, is_compound: bool) -> RoundVars {
    let mut round0 = 3u32;
    let mut round1 = if is_compound { 7u32 } else { 11u32 };
    if bit_depth == 12 {
        round0 += 2;
        if !is_compound {
            round1 -= 2;
        }
    }
    let post_round = 2 * FILTER_BITS - (round0 + round1);
    RoundVars {
        round0,
        round1,
        post_round,
    }
}

#[derive(Clone, Copy)]
pub(super) struct InterRegion {
    pub(super) plane: usize,
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) cand_row: usize,
    pub(super) cand_col: usize,
}

#[derive(Clone, Copy)]
struct BlockRect {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

struct SingleRefArgs<'a> {
    rv: &'a RoundVars,
    plane: usize,
    ref_list: usize,
    rect: BlockRect,
    cand: (usize, usize),
}

#[derive(Clone, Copy)]
struct InterBlockTarget {
    plane: usize,
    ref_idx: isize,
    w: usize,
    h: usize,
}

#[derive(Clone, Copy)]
struct WarpBlockArgs {
    plane: usize,
    x: usize,
    y: usize,
    row_8: usize,
    col_8: usize,
    w: usize,
    h: usize,
}

#[derive(Clone, Copy)]
struct ObmcTarget {
    plane: usize,
    w: usize,
    h: usize,
}

#[derive(Clone, Copy)]
struct OverlapArgs {
    plane: usize,
    pass: usize,
    x4: usize,
    y4: usize,
    pred_w: usize,
    pred_h: usize,
    cand_idx: usize,
}

#[derive(Clone, Copy)]
struct MaskBlendRect {
    plane: usize,
    stride: usize,
    dst_x: usize,
    dst_y: usize,
    w: usize,
    h: usize,
}

/// 7.11.3.1
pub(super) fn predict_inter(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    refs: &ReferenceStore,
    state: &mut FrameDecodeState,
    block: &InterBlockParams<'_>,
    pred_state: &mut InterPredState,
    region: InterRegion,
) -> Result<(), Error> {
    let InterRegion {
        plane,
        x,
        y,
        w,
        h,
        cand_row,
        cand_col,
    } = region;
    let cand_idx = cand_row * state.stride + cand_col;
    let cand_refs = state.ref_frames[cand_idx];
    let is_compound = cand_refs[1] > INTRA_FRAME;
    let rv = rounding_variables(sequence.color_config.bit_depth, is_compound);

    if plane == 0 && block.motion_mode == LOCALWARP {
        let (valid, params) = warp_estimation(block);
        if valid {
            let shear = setup_shear(&params);
            pred_state.local_valid = shear.valid;
            pred_state.local_warp_params = params;
        } else {
            pred_state.local_valid = false;
        }
    }

    let num_lists = 1 + usize::from(is_compound);
    let mut preds = [Vec::new(), Vec::new()];
    for (ref_list, slot) in preds.iter_mut().enumerate().take(num_lists) {
        *slot = predict_single_ref(
            sequence,
            header,
            refs,
            state,
            block,
            pred_state,
            SingleRefArgs {
                rv: &rv,
                plane,
                ref_list,
                rect: BlockRect { x, y, w, h },
                cand: (cand_row, cand_col),
            },
        )?;
    }

    if block.compound_type == COMPOUND_WEDGE && plane == 0 {
        wedge_mask(block, w, h, pred_state);
    } else if block.compound_type == COMPOUND_INTRA {
        intra_mode_variant_mask(block.interintra_mode, w, h, pred_state);
    } else if block.compound_type == COMPOUND_DIFFWTD && plane == 0 {
        difference_weight_mask(
            &preds,
            (w, h),
            sequence.color_config.bit_depth,
            rv.post_round,
            block.mask_type,
            pred_state,
        );
    }

    let bit_depth = sequence.color_config.bit_depth;
    let stride = state.plane_stride[plane];
    if !is_compound && !block.interintra {
        let dst = &mut state.curr_frame[plane];
        for i in 0..h {
            let row = (y + i) * stride + x;
            for j in 0..w {
                dst[row + j] = clip1(preds[0][i * w + j], bit_depth);
            }
        }
    } else if block.compound_type == COMPOUND_AVERAGE {
        let dst = &mut state.curr_frame[plane];
        let shift = 1 + rv.post_round;
        for i in 0..h {
            let row = (y + i) * stride + x;
            for j in 0..w {
                let v = round2(preds[0][i * w + j] + preds[1][i * w + j], shift);
                dst[row + j] = clip1(v, bit_depth);
            }
        }
    } else if block.compound_type == COMPOUND_DISTANCE {
        let (fwd_w, bck_w) = distance_weights(sequence, header, cand_refs);
        let dst = &mut state.curr_frame[plane];
        let shift = 4 + rv.post_round;
        for i in 0..h {
            let row = (y + i) * stride + x;
            for j in 0..w {
                let v = round2(
                    fwd_w * preds[0][i * w + j] + bck_w * preds[1][i * w + j],
                    shift,
                );
                dst[row + j] = clip1(v, bit_depth);
            }
        }
    } else {
        mask_blend(
            sequence,
            &preds,
            pred_state,
            block,
            rv.post_round,
            &mut state.curr_frame[plane],
            MaskBlendRect {
                plane,
                stride,
                dst_x: x,
                dst_y: y,
                w,
                h,
            },
        );
    }

    if block.motion_mode == OBMC {
        overlapped_motion_compensation(
            sequence,
            header,
            refs,
            state,
            block,
            ObmcTarget { plane, w, h },
        )?;
    }
    Ok(())
}

fn predict_single_ref(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    refs: &ReferenceStore,
    state: &FrameDecodeState,
    block: &InterBlockParams<'_>,
    pred_state: &InterPredState,
    args: SingleRefArgs<'_>,
) -> Result<Vec<i32>, Error> {
    let SingleRefArgs {
        rv,
        plane,
        ref_list,
        rect: BlockRect { x, y, w, h },
        cand: (cand_row, cand_col),
    } = args;
    let cand_idx = cand_row * state.stride + cand_col;
    let ref_frame = state.ref_frames[cand_idx][ref_list];
    let mv_raw = state.mvs[cand_idx][ref_list];
    let mv = [i32::from(mv_raw[0]), i32::from(mv_raw[1])];

    let global_gm_valid = (block.y_mode == GLOBALMV || block.y_mode == GLOBAL_GLOBALMV)
        && ref_frame > INTRA_FRAME
        && header.gm_type[ref_frame as usize - LAST_FRAME] > TRANSLATION;
    let global_valid = if global_gm_valid {
        setup_shear(&header.gm_params[ref_frame as usize - LAST_FRAME]).valid
    } else {
        false
    };

    let ref_idx: isize = if block.use_intrabc {
        -1
    } else {
        header.ref_frame_idx[ref_frame as usize - LAST_FRAME] as isize
    };

    let use_warp = if w < 8 || h < 8 || header.force_integer_mv {
        0
    } else if block.motion_mode == LOCALWARP && pred_state.local_valid {
        1
    } else if global_gm_valid && !is_scaled_slot(header, refs, ref_idx as usize) && global_valid {
        2
    } else {
        0
    };

    let scale_dims = if block.use_intrabc {
        RefDims {
            upscaled_w: header.upscaled_width,
            height: header.frame_height,
        }
    } else {
        let slot = &refs.slots[ref_idx as usize];
        RefDims {
            upscaled_w: slot.upscaled_width,
            height: slot.frame_height,
        }
    };
    let scaling = motion_vector_scaling(sequence, header, plane, &scale_dims, (x, y), mv)?;

    let pred_dims = if block.use_intrabc {
        RefDims {
            upscaled_w: (state.mi_cols * MI_SIZE) as u32,
            height: (state.mi_rows * MI_SIZE) as u32,
        }
    } else {
        scale_dims
    };

    if use_warp != 0 {
        let warp_params = if use_warp == 1 {
            &pred_state.local_warp_params
        } else {
            &header.gm_params[ref_frame as usize - LAST_FRAME]
        };
        let mut pred = vec![0i32; w * h];
        let mut i8 = 0;
        while i8 * 8 < h {
            let mut j8 = 0;
            while j8 * 8 < w {
                block_warp(
                    sequence,
                    &refs.slots[ref_idx as usize],
                    warp_params,
                    rv,
                    &mut pred,
                    WarpBlockArgs {
                        plane,
                        x,
                        y,
                        row_8: i8,
                        col_8: j8,
                        w,
                        h,
                    },
                );
                j8 += 1;
            }
            i8 += 1;
        }
        Ok(pred)
    } else {
        Ok(block_inter_prediction(
            sequence,
            refs,
            state,
            rv,
            (&pred_dims, &scaling),
            InterBlockTarget {
                plane,
                ref_idx,
                w,
                h,
            },
            state.interp_filters[cand_idx],
        ))
    }
}

fn is_scaled_slot(header: &CodedFrameHeader, refs: &ReferenceStore, ref_idx: usize) -> bool {
    let slot = &refs.slots[ref_idx];
    let fw = header.frame_width;
    let fh = header.frame_height;
    let x_scale = ((slot.upscaled_width << REF_SCALE_SHIFT) + fw / 2) / fw;
    let y_scale = ((slot.frame_height << REF_SCALE_SHIFT) + fh / 2) / fh;
    let no_scale = 1u32 << REF_SCALE_SHIFT;
    x_scale != no_scale || y_scale != no_scale
}

/// 7.11.3.3
fn motion_vector_scaling(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    plane: usize,
    dims: &RefDims,
    (x, y): (usize, usize),
    mv: [i32; 2],
) -> Result<ScalingResult, Error> {
    let fw = header.frame_width;
    let fh = header.frame_height;
    if 2 * fw < dims.upscaled_w
        || 2 * fh < dims.height
        || fw > 16 * dims.upscaled_w
        || fh > 16 * dims.height
    {
        return Err(Error::Invalid("7.11.3.3: invalid reference scaling ratio"));
    }
    let x_scale = ((dims.upscaled_w << REF_SCALE_SHIFT) + fw / 2) / fw;
    let y_scale = ((dims.height << REF_SCALE_SHIFT) + fh / 2) / fh;
    let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
    let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
    let half_sample = 1i32 << (SUBPEL_BITS - 1);
    let orig_x = ((x as i32) << SUBPEL_BITS) + ((2 * mv[1]) >> sub_x) + half_sample;
    let orig_y = ((y as i32) << SUBPEL_BITS) + ((2 * mv[0]) >> sub_y) + half_sample;
    let base_x =
        i64::from(orig_x) * i64::from(x_scale) - (i64::from(half_sample) << REF_SCALE_SHIFT);
    let base_y =
        i64::from(orig_y) * i64::from(y_scale) - (i64::from(half_sample) << REF_SCALE_SHIFT);
    let off = 1i32 << (SCALE_SUBPEL_BITS - SUBPEL_BITS - 1);
    let shift = REF_SCALE_SHIFT + SUBPEL_BITS - SCALE_SUBPEL_BITS;
    let start_x = round2_signed_i64(base_x, shift) as i32 + off;
    let start_y = round2_signed_i64(base_y, shift) as i32 + off;
    let step_x = round2_signed_i64(i64::from(x_scale), REF_SCALE_SHIFT - SCALE_SUBPEL_BITS) as i32;
    let step_y = round2_signed_i64(i64::from(y_scale), REF_SCALE_SHIFT - SCALE_SUBPEL_BITS) as i32;
    Ok(ScalingResult {
        start_x,
        start_y,
        step_x,
        step_y,
    })
}

/// 7.11.3.4
fn block_inter_prediction(
    sequence: &SequenceHeader,
    refs: &ReferenceStore,
    state: &FrameDecodeState,
    rv: &RoundVars,
    (dims, scaling): (&RefDims, &ScalingResult),
    target: InterBlockTarget,
    interp_filters: [u8; 2],
) -> Vec<i32> {
    let InterBlockTarget {
        plane,
        ref_idx,
        w,
        h,
    } = target;
    let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
    let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
    let last_x = (((dims.upscaled_w as usize + sub_x) >> sub_x) as i32) - 1;
    let last_y = (((dims.height as usize + sub_y) >> sub_y) as i32) - 1;

    let (ref_samples, ref_stride): (&[u16], usize) = if ref_idx < 0 {
        (&state.curr_frame[plane], state.plane_stride[plane])
    } else {
        let p = &refs.slots[ref_idx as usize].planes[plane];
        (&p.samples, p.width)
    };

    let inter_h = ((((h - 1) as i32 * scaling.step_y + (1 << SCALE_SUBPEL_BITS) - 1)
        >> SCALE_SUBPEL_BITS)
        + 8) as usize;
    let mut intermediate = vec![0i32; inter_h * w];

    let h_filter = small_block_filter(interp_filters[1], w);
    let y_base = (scaling.start_y >> SCALE_SUBPEL_BITS) - 3;
    for r in 0..inter_h {
        let sy = (y_base + r as i32).clamp(0, last_y) as usize;
        let ref_row = sy * ref_stride;
        let dst_row = r * w;
        for c in 0..w {
            let p = scaling.start_x + scaling.step_x * c as i32;
            let taps = &tables_defs::SUBPEL_FILTERS[h_filter][((p >> 6) as usize) & SUBPEL_MASK];
            let sx_base = (p >> SCALE_SUBPEL_BITS) - 3;
            let mut s = 0i32;
            for (t, &tap) in taps.iter().enumerate() {
                let sx = (sx_base + t as i32).clamp(0, last_x) as usize;
                s += tap * i32::from(ref_samples[ref_row + sx]);
            }
            intermediate[dst_row + c] = round2(s, rv.round0);
        }
    }

    let v_filter = small_block_filter(interp_filters[0], h);
    let mut pred = vec![0i32; w * h];
    let y_frac = scaling.start_y & 1023;
    for r in 0..h {
        let p = y_frac + scaling.step_y * r as i32;
        let taps = &tables_defs::SUBPEL_FILTERS[v_filter][((p >> 6) as usize) & SUBPEL_MASK];
        let base_r = (p >> SCALE_SUBPEL_BITS) as usize;
        let dst_row = r * w;
        for c in 0..w {
            let mut s = 0i32;
            for (t, &tap) in taps.iter().enumerate() {
                s += tap * intermediate[(base_r + t) * w + c];
            }
            pred[dst_row + c] = round2(s, rv.round1);
        }
    }
    pred
}

fn small_block_filter(filter: u8, dim: usize) -> usize {
    if dim <= 4 {
        if filter == EIGHTTAP || filter == EIGHTTAP_SHARP {
            return 4;
        }
        if filter == EIGHTTAP_SMOOTH {
            return 5;
        }
    }
    usize::from(filter)
}

/// 7.11.3.5
fn block_warp(
    sequence: &SequenceHeader,
    slot: &super::frame::RefSlot,
    warp_params: &[i32; 6],
    rv: &RoundVars,
    pred: &mut [i32],
    args: WarpBlockArgs,
) {
    let WarpBlockArgs {
        plane,
        x,
        y,
        row_8: i8,
        col_8: j8,
        w,
        h,
    } = args;
    let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
    let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
    let ref_plane = &slot.planes[plane];
    let ref_stride = ref_plane.width;
    let last_x = ref_plane.width as i32 - 1;
    let last_y = ref_plane.height as i32 - 1;

    let src_x = ((x + j8 * 8 + 4) << sub_x) as i64;
    let src_y = ((y + i8 * 8 + 4) << sub_y) as i64;
    let dst_x = i64::from(warp_params[2]) * src_x
        + i64::from(warp_params[3]) * src_y
        + i64::from(warp_params[0]);
    let dst_y = i64::from(warp_params[4]) * src_x
        + i64::from(warp_params[5]) * src_y
        + i64::from(warp_params[1]);
    let shear = setup_shear(warp_params);

    let x4 = dst_x >> sub_x;
    let y4 = dst_y >> sub_y;
    let ix4 = (x4 >> WARPEDMODEL_PREC_BITS) as i32;
    let sx4 = (x4 & ((1i64 << WARPEDMODEL_PREC_BITS) - 1)) as i32;
    let iy4 = (y4 >> WARPEDMODEL_PREC_BITS) as i32;
    let sy4 = (y4 & ((1i64 << WARPEDMODEL_PREC_BITS) - 1)) as i32;

    let mut intermediate = [[0i32; 8]; 15];
    for i1 in -7i32..8 {
        let sy = (iy4 + i1).clamp(0, last_y) as usize;
        let ref_row = sy * ref_stride;
        for i2 in -4i32..4 {
            let sx = sx4 + shear.alpha * i2 + shear.beta * i1;
            let offs = (round2(sx, WARPEDDIFF_PREC_BITS) + WARPEDPIXEL_PREC_SHIFTS) as usize;
            let taps = &tables_defs::WARPED_FILTERS[offs];
            let mut s = 0i32;
            for (i3, &tap) in taps.iter().enumerate() {
                let cx = (ix4 + i2 - 3 + i3 as i32).clamp(0, last_x) as usize;
                s += tap * i32::from(ref_plane.samples[ref_row + cx]);
            }
            intermediate[(i1 + 7) as usize][(i2 + 4) as usize] = round2(s, rv.round0);
        }
    }

    let i1_end = 4i32.min(h as i32 - i8 as i32 * 8 - 4);
    let i2_end = 4i32.min(w as i32 - j8 as i32 * 8 - 4);
    for i1 in -4i32..i1_end {
        let dst_row = (i8 * 8 + (i1 + 4) as usize) * w;
        for i2 in -4i32..i2_end {
            let sy = sy4 + shear.gamma * i2 + shear.delta * i1;
            let offs = (round2(sy, WARPEDDIFF_PREC_BITS) + WARPEDPIXEL_PREC_SHIFTS) as usize;
            let taps = &tables_defs::WARPED_FILTERS[offs];
            let col = (i2 + 4) as usize;
            let mut s = 0i32;
            for (i3, &tap) in taps.iter().enumerate() {
                s += tap * intermediate[(i1 + 4) as usize + i3][col];
            }
            pred[dst_row + j8 * 8 + col] = round2(s, rv.round1);
        }
    }
}

/// 7.11.3.6
fn setup_shear(warp_params: &[i32; 6]) -> ShearParams {
    if warp_params[2] == 0 {
        return ShearParams {
            valid: false,
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
        };
    }
    let alpha0 = (warp_params[2] - (1 << WARPEDMODEL_PREC_BITS)).clamp(-32768, 32767);
    let beta0 = warp_params[3].clamp(-32768, 32767);
    let (div_shift, div_factor) = resolve_divisor(i64::from(warp_params[2]));
    let v = i64::from(warp_params[4]) << WARPEDMODEL_PREC_BITS;
    let gamma0 = round2_signed_i64(v * div_factor, div_shift).clamp(-32768, 32767) as i32;
    let w = i64::from(warp_params[3]) * i64::from(warp_params[4]);
    let delta0 = (i64::from(warp_params[5])
        - round2_signed_i64(w * div_factor, div_shift)
        - (1i64 << WARPEDMODEL_PREC_BITS))
        .clamp(-32768, 32767) as i32;

    let alpha = (round2_signed_i64(i64::from(alpha0), WARP_PARAM_REDUCE_BITS)
        << WARP_PARAM_REDUCE_BITS) as i32;
    let beta = (round2_signed_i64(i64::from(beta0), WARP_PARAM_REDUCE_BITS)
        << WARP_PARAM_REDUCE_BITS) as i32;
    let gamma = (round2_signed_i64(i64::from(gamma0), WARP_PARAM_REDUCE_BITS)
        << WARP_PARAM_REDUCE_BITS) as i32;
    let delta = (round2_signed_i64(i64::from(delta0), WARP_PARAM_REDUCE_BITS)
        << WARP_PARAM_REDUCE_BITS) as i32;

    let limit = 1 << WARPEDMODEL_PREC_BITS;
    let valid =
        4 * alpha.abs() + 7 * beta.abs() < limit && 4 * gamma.abs() + 4 * delta.abs() < limit;
    ShearParams {
        valid,
        alpha,
        beta,
        gamma,
        delta,
    }
}

/// 7.11.3.7
fn resolve_divisor(d: i64) -> (u32, i64) {
    let abs_d = d.unsigned_abs();
    let n = 63 - abs_d.leading_zeros();
    let e = abs_d - (1u64 << n);
    let f = if n > DIV_LUT_BITS {
        let shift = n - DIV_LUT_BITS;
        ((e + (1u64 << (shift - 1))) >> shift) as usize
    } else {
        (e << (DIV_LUT_BITS - n)) as usize
    };
    let div_shift = n + DIV_LUT_PREC_BITS;
    let mag = i64::from(tables_defs::DIV_LUT[f]);
    let div_factor = if d < 0 { -mag } else { mag };
    (div_shift, div_factor)
}

/// 7.11.3.8
fn warp_estimation(block: &InterBlockParams<'_>) -> (bool, [i32; 6]) {
    let mut a = [[0i64; 2]; 2];
    let mut bx = [0i64; 2];
    let mut by = [0i64; 2];
    let w4 = tables_defs::NUM_4X4_BLOCKS_WIDE[block.mi_size];
    let h4 = tables_defs::NUM_4X4_BLOCKS_HIGH[block.mi_size];
    let mid_y = (block.mi_row * 4 + h4 * 2 - 1) as i64;
    let mid_x = (block.mi_col * 4 + w4 * 2 - 1) as i64;
    let suy = mid_y * 8;
    let sux = mid_x * 8;
    let duy = suy + i64::from(block.mv0[0]);
    let dux = sux + i64::from(block.mv0[1]);

    let ls_product = |p: i64, q: i64| ((p * q) >> 2) + (p + q);
    for cand in &block.warp_samples.cand_list[..block.warp_samples.num_samples] {
        let sy = i64::from(cand[0]) - suy;
        let sx = i64::from(cand[1]) - sux;
        let dy = i64::from(cand[2]) - duy;
        let dx = i64::from(cand[3]) - dux;
        if (sx - dx).abs() < i64::from(LS_MV_MAX) && (sy - dy).abs() < i64::from(LS_MV_MAX) {
            a[0][0] += ls_product(sx, sx) + 8;
            a[0][1] += ls_product(sx, sy) + 4;
            a[1][1] += ls_product(sy, sy) + 8;
            bx[0] += ls_product(sx, dx) + 8;
            bx[1] += ls_product(sy, dx) + 4;
            by[0] += ls_product(sx, dy) + 4;
            by[1] += ls_product(sy, dy) + 8;
        }
    }

    let det = a[0][0] * a[1][1] - a[0][1] * a[0][1];
    if det == 0 {
        return (false, [0; 6]);
    }
    let (raw_shift, mut div_factor) = resolve_divisor(det);
    let mut div_shift = raw_shift as i32 - WARPEDMODEL_PREC_BITS;
    if div_shift < 0 {
        div_factor <<= -div_shift;
        div_shift = 0;
    }
    let shift = div_shift as u32;
    let non_diag_lo = -WARPEDMODEL_NONDIAGAFFINE_CLAMP + 1;
    let non_diag_hi = WARPEDMODEL_NONDIAGAFFINE_CLAMP - 1;
    let diag_base = 1i64 << WARPEDMODEL_PREC_BITS;
    let nondiag = |v: i64| round2_signed_i64(v * div_factor, shift).clamp(non_diag_lo, non_diag_hi);
    let diag = |v: i64| {
        round2_signed_i64(v * div_factor, shift)
            .clamp(diag_base + non_diag_lo, diag_base + non_diag_hi)
    };

    let p2 = diag(a[1][1] * bx[0] - a[0][1] * bx[1]);
    let p3 = nondiag(-a[0][1] * bx[0] + a[0][0] * bx[1]);
    let p4 = nondiag(a[1][1] * by[0] - a[0][1] * by[1]);
    let p5 = diag(-a[0][1] * by[0] + a[0][0] * by[1]);

    let mvx = i64::from(block.mv0[1]);
    let mvy = i64::from(block.mv0[0]);
    let vx = mvx * (1i64 << (WARPEDMODEL_PREC_BITS - 3)) - (mid_x * (p2 - diag_base) + mid_y * p3);
    let vy = mvy * (1i64 << (WARPEDMODEL_PREC_BITS - 3)) - (mid_x * p4 + mid_y * (p5 - diag_base));
    let p0 = vx.clamp(-WARPEDMODEL_TRANS_CLAMP, WARPEDMODEL_TRANS_CLAMP - 1);
    let p1 = vy.clamp(-WARPEDMODEL_TRANS_CLAMP, WARPEDMODEL_TRANS_CLAMP - 1);
    (
        true,
        [
            p0 as i32, p1 as i32, p2 as i32, p3 as i32, p4 as i32, p5 as i32,
        ],
    )
}

/// 7.11.3.9 + 7.11.3.10
fn overlapped_motion_compensation(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    refs: &ReferenceStore,
    state: &mut FrameDecodeState,
    block: &InterBlockParams<'_>,
    target: ObmcTarget,
) -> Result<(), Error> {
    let ObmcTarget { plane, w, h } = target;
    let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
    let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
    let rv = rounding_variables(sequence.color_config.bit_depth, false);

    if block.avail_u && tables_defs::SUBSAMPLED_SIZE[block.mi_size][sub_x][sub_y] >= BLOCK_8X8 {
        let w4 = tables_defs::NUM_4X4_BLOCKS_WIDE[block.mi_size];
        let mut x4 = block.mi_col;
        let end = state.mi_cols.min(block.mi_col + w4);
        let mut n_count = 0;
        let n_limit = 4.min(tables_defs::MI_WIDTH_LOG2[block.mi_size]);
        while n_count < n_limit && x4 < end {
            let cand_row = block.mi_row - 1;
            let cand_col = x4 | 1;
            let cand_idx = cand_row * state.stride + cand_col;
            let step4 = tables_defs::NUM_4X4_BLOCKS_WIDE[state.mi_sizes[cand_idx]].clamp(2, 16);
            if state.ref_frames[cand_idx][0] > INTRA_FRAME {
                n_count += 1;
                let pred_w = w.min((step4 * MI_SIZE) >> sub_x);
                let pred_h = (h >> 1).min(32 >> sub_y);
                predict_overlap(
                    sequence,
                    header,
                    refs,
                    state,
                    &rv,
                    OverlapArgs {
                        plane,
                        pass: 0,
                        x4,
                        y4: block.mi_row,
                        pred_w,
                        pred_h,
                        cand_idx,
                    },
                )?;
            }
            x4 += step4;
        }
    }

    if block.avail_l {
        let h4 = tables_defs::NUM_4X4_BLOCKS_HIGH[block.mi_size];
        let mut y4 = block.mi_row;
        let end = state.mi_rows.min(block.mi_row + h4);
        let mut n_count = 0;
        let n_limit = 4.min(tables_defs::MI_HEIGHT_LOG2[block.mi_size]);
        while n_count < n_limit && y4 < end {
            let cand_row = y4 | 1;
            let cand_col = block.mi_col - 1;
            let cand_idx = cand_row * state.stride + cand_col;
            let step4 = tables_defs::NUM_4X4_BLOCKS_HIGH[state.mi_sizes[cand_idx]].clamp(2, 16);
            if state.ref_frames[cand_idx][0] > INTRA_FRAME {
                n_count += 1;
                let pred_w = (w >> 1).min(32 >> sub_x);
                let pred_h = h.min((step4 * MI_SIZE) >> sub_y);
                predict_overlap(
                    sequence,
                    header,
                    refs,
                    state,
                    &rv,
                    OverlapArgs {
                        plane,
                        pass: 1,
                        x4: block.mi_col,
                        y4,
                        pred_w,
                        pred_h,
                        cand_idx,
                    },
                )?;
            }
            y4 += step4;
        }
    }
    Ok(())
}

fn predict_overlap(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    refs: &ReferenceStore,
    state: &mut FrameDecodeState,
    rv: &RoundVars,
    args: OverlapArgs,
) -> Result<(), Error> {
    let OverlapArgs {
        plane,
        pass,
        x4,
        y4,
        pred_w,
        pred_h,
        cand_idx,
    } = args;
    let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
    let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
    let mv_raw = state.mvs[cand_idx][0];
    let mv = [i32::from(mv_raw[0]), i32::from(mv_raw[1])];
    let ref_frame = state.ref_frames[cand_idx][0] as usize;
    let ref_idx = header.ref_frame_idx[ref_frame - LAST_FRAME];
    let pred_x = (x4 * 4) >> sub_x;
    let pred_y = (y4 * 4) >> sub_y;
    let slot = &refs.slots[ref_idx];
    let dims = RefDims {
        upscaled_w: slot.upscaled_width,
        height: slot.frame_height,
    };
    let scaling = motion_vector_scaling(sequence, header, plane, &dims, (pred_x, pred_y), mv)?;
    let obmc_pred = block_inter_prediction(
        sequence,
        refs,
        state,
        rv,
        (&dims, &scaling),
        InterBlockTarget {
            plane,
            ref_idx: ref_idx as isize,
            w: pred_w,
            h: pred_h,
        },
        state.interp_filters[cand_idx],
    );
    let bit_depth = sequence.color_config.bit_depth;
    let mask = get_obmc_mask(if pass == 0 { pred_h } else { pred_w });
    let stride = state.plane_stride[plane];
    let dst = &mut state.curr_frame[plane];
    for i in 0..pred_h {
        let row = (pred_y + i) * stride + pred_x;
        for j in 0..pred_w {
            let obmc = i32::from(clip1(obmc_pred[i * pred_w + j], bit_depth));
            let m = mask[if pass == 0 { i } else { j }];
            let cur = i32::from(dst[row + j]);
            dst[row + j] = round2(m * cur + (64 - m) * obmc, 6) as u16;
        }
    }
    Ok(())
}

fn get_obmc_mask(length: usize) -> &'static [i32] {
    match length {
        2 => &tables_defs::OBMC_MASK_2,
        4 => &tables_defs::OBMC_MASK_4,
        8 => &tables_defs::OBMC_MASK_8,
        16 => &tables_defs::OBMC_MASK_16,
        _ => &tables_defs::OBMC_MASK_32,
    }
}

/// 7.11.3.11
fn wedge_mask(block: &InterBlockParams<'_>, w: usize, h: usize, pred_state: &mut InterPredState) {
    let w4 = tables_defs::NUM_4X4_BLOCKS_WIDE[block.mi_size];
    let h4 = tables_defs::NUM_4X4_BLOCKS_HIGH[block.mi_size];
    let shape = if h4 > w4 {
        0
    } else if h4 < w4 {
        1
    } else {
        2
    };
    let entry = tables_defs::WEDGE_CODEBOOK[shape][block.wedge_index];
    let dir = entry[0];
    let xoff = (MASK_MASTER_SIZE / 2 - ((entry[1] * w) >> 3) as i32) as usize;
    let yoff = (MASK_MASTER_SIZE / 2 - ((entry[2] * h) >> 3) as i32) as usize;

    let mut sum = 0u32;
    for i in 0..w {
        sum += u32::from(wedge_master(dir, yoff, xoff + i));
    }
    for i in 1..h {
        sum += u32::from(wedge_master(dir, yoff + i, xoff));
    }
    let denom = (w + h - 1) as u32;
    let avg = (sum + denom / 2) / denom;
    let flip_sign = u8::from(avg < 32);
    let invert = block.wedge_sign != flip_sign;

    pred_state.mask.resize(w * h, 0);
    pred_state.mask_w = w;
    for i in 0..h {
        let row = i * w;
        for j in 0..w {
            let v = wedge_master(dir, yoff + i, xoff + j);
            pred_state.mask[row + j] = if invert { 64 - v } else { v };
        }
    }
}

fn wedge_oblique63(i: usize, j: usize) -> u8 {
    let shift = 16 - (i as i32 >> 1) - (i as i32 & 1);
    let idx = (j as i32 - shift).clamp(0, MASK_MASTER_SIZE - 1) as usize;
    if (i & 1) == 0 {
        tables_defs::WEDGE_MASTER_OBLIQUE_EVEN[idx]
    } else {
        tables_defs::WEDGE_MASTER_OBLIQUE_ODD[idx]
    }
}

fn wedge_master(dir: usize, i: usize, j: usize) -> u8 {
    let last = MASK_MASTER_SIZE as usize - 1;
    match dir {
        WEDGE_HORIZONTAL => tables_defs::WEDGE_MASTER_VERTICAL[i],
        WEDGE_VERTICAL => tables_defs::WEDGE_MASTER_VERTICAL[j],
        WEDGE_OBLIQUE27 => wedge_oblique63(j, i),
        WEDGE_OBLIQUE63 => wedge_oblique63(i, j),
        WEDGE_OBLIQUE117 => 64 - wedge_oblique63(i, last - j),
        _ => 64 - wedge_oblique63(j, last - i),
    }
}

/// 7.11.3.12
fn difference_weight_mask(
    preds: &[Vec<i32>; 2],
    (w, h): (usize, usize),
    bit_depth: u8,
    post_round: u32,
    mask_type: u8,
    pred_state: &mut InterPredState,
) {
    pred_state.mask.resize(w * h, 0);
    pred_state.mask_w = w;
    let shift = u32::from(bit_depth - 8) + post_round;
    for i in 0..h {
        let row = i * w;
        for j in 0..w {
            let diff = round2_i32_any((preds[0][row + j] - preds[1][row + j]).abs(), shift);
            let m = (38 + diff / 16).clamp(0, 64) as u8;
            pred_state.mask[row + j] = if mask_type != 0 { 64 - m } else { m };
        }
    }
}

/// 7.11.3.13
fn intra_mode_variant_mask(
    interintra_mode: u8,
    w: usize,
    h: usize,
    pred_state: &mut InterPredState,
) {
    pred_state.mask.resize(w * h, 0);
    pred_state.mask_w = w;
    let size_scale = MAX_SB_SIZE / h.max(w);
    for i in 0..h {
        let row = i * w;
        for j in 0..w {
            pred_state.mask[row + j] = match interintra_mode {
                II_V_PRED => tables_defs::II_WEIGHTS_1D[i * size_scale],
                II_H_PRED => tables_defs::II_WEIGHTS_1D[j * size_scale],
                II_SMOOTH_PRED => tables_defs::II_WEIGHTS_1D[i.min(j) * size_scale],
                _ => 32,
            };
        }
    }
}

/// 7.11.3.14
fn mask_blend(
    sequence: &SequenceHeader,
    preds: &[Vec<i32>; 2],
    pred_state: &InterPredState,
    block: &InterBlockParams<'_>,
    post_round: u32,
    dst: &mut [u16],
    rect: MaskBlendRect,
) {
    let MaskBlendRect {
        plane,
        stride,
        dst_x,
        dst_y,
        w,
        h,
    } = rect;
    let sub_x = plane > 0 && sequence.color_config.subsampling_x;
    let sub_y = plane > 0 && sequence.color_config.subsampling_y;
    let direct = (!sub_x && !sub_y) || (block.interintra && !block.wedge_interintra);
    let bit_depth = sequence.color_config.bit_depth;
    let mw = pred_state.mask_w;
    let mask = &pred_state.mask;

    for y in 0..h {
        let dst_row = (dst_y + y) * stride + dst_x;
        let p_row = y * w;
        for x in 0..w {
            let m = if direct {
                i32::from(mask[y * mw + x])
            } else if sub_x && !sub_y {
                round2(
                    i32::from(mask[y * mw + 2 * x]) + i32::from(mask[y * mw + 2 * x + 1]),
                    1,
                )
            } else if !sub_x && sub_y {
                round2(
                    i32::from(mask[(2 * y) * mw + x]) + i32::from(mask[(2 * y + 1) * mw + x]),
                    1,
                )
            } else {
                round2(
                    i32::from(mask[(2 * y) * mw + 2 * x])
                        + i32::from(mask[(2 * y) * mw + 2 * x + 1])
                        + i32::from(mask[(2 * y + 1) * mw + 2 * x])
                        + i32::from(mask[(2 * y + 1) * mw + 2 * x + 1]),
                    2,
                )
            };
            if block.interintra {
                let pred0 = i32::from(clip1(
                    round2_i32_any(preds[0][p_row + x], post_round),
                    bit_depth,
                ));
                let pred1 = i32::from(dst[dst_row + x]);
                dst[dst_row + x] = round2(m * pred1 + (64 - m) * pred0, 6) as u16;
            } else {
                let pred0 = preds[0][p_row + x];
                let pred1 = preds[1][p_row + x];
                let v = round2(m * pred0 + (64 - m) * pred1, 6 + post_round);
                dst[dst_row + x] = clip1(v, bit_depth);
            }
        }
    }
}

/// 7.11.3.15
fn distance_weights(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    cand_refs: [i8; 2],
) -> (i32, i32) {
    let mut dist = [0i32; 2];
    for (list, slot) in dist.iter_mut().enumerate() {
        let h = header.order_hints[cand_refs[list] as usize];
        let d = get_relative_dist(
            h,
            header.order_hint,
            sequence.enable_order_hint,
            sequence.order_hint_bits,
        )
        .abs();
        *slot = d.clamp(0, MAX_FRAME_DISTANCE);
    }
    let d0 = dist[1];
    let d1 = dist[0];
    let order = usize::from(d0 <= d1);
    if d0 == 0 || d1 == 0 {
        return (
            tables_defs::QUANT_DIST_LOOKUP[3][order],
            tables_defs::QUANT_DIST_LOOKUP[3][1 - order],
        );
    }
    let mut idx = 0;
    while idx < 3 {
        let c0 = tables_defs::QUANT_DIST_WEIGHT[idx][order];
        let c1 = tables_defs::QUANT_DIST_WEIGHT[idx][1 - order];
        if (order == 1 && d0 * c0 > d1 * c1) || (order == 0 && d0 * c0 < d1 * c1) {
            break;
        }
        idx += 1;
    }
    (
        tables_defs::QUANT_DIST_LOOKUP[idx][order],
        tables_defs::QUANT_DIST_LOOKUP[idx][1 - order],
    )
}
