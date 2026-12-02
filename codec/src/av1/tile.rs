//! 5.11: tile syntax and per-frame decoding state, with 8.3.2 CDF selection.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use super::super::{Error, Plane};
use super::frame::{
    ALTREF_FRAME, ALTREF2_FRAME, BILINEAR, BWDREF_FRAME, CodedFrameHeader, EIGHTTAP, GOLDEN_FRAME,
    LAST_FRAME, LAST2_FRAME, LAST3_FRAME, RESTORE_NONE, RESTORE_SGRPROJ, RESTORE_WIENER,
    ReferenceStore, SEG_LVL_ALT_Q, SEG_LVL_GLOBALMV, SEG_LVL_REF_FRAME, SEG_LVL_SKIP, SWITCHABLE,
    TOTAL_REFS_PER_FRAME, TRANSLATION, TX_MODE_SELECT, get_relative_dist,
};
use super::inter::{
    COMPOUND_AVERAGE, COMPOUND_DIFFWTD, COMPOUND_DISTANCE, COMPOUND_INTRA, COMPOUND_WEDGE,
    II_DC_PRED, II_H_PRED, II_V_PRED, InterBlockParams, InterPredState, predict_inter,
};
use super::intra::{
    CflParams, D67_PRED, DC_PRED, H_PRED, IntraPredParams, SMOOTH_H_PRED, SMOOTH_PRED,
    SMOOTH_V_PRED, UV_CFL_PRED, V_PRED, predict_chroma_from_luma, predict_intra, predict_palette,
};
use super::motion::{
    BlockContext, INTRA_FRAME, MvStack, NONE, WarpSamples, find_mv_stack, find_warp_samples,
    has_overlappable_candidates, is_mv_valid, motion_field_estimation,
};
use super::sequence::SequenceHeader;
use super::symbol::{CdfState, SymbolDecoder};
use super::tables_defs;
use super::transform::{ReconstructParams, ac_q, dc_q, reconstruct};

const MI_SIZE: usize = 4;
const MI_SIZE_LOG2: usize = 2;
const FRAME_LF_COUNT: usize = 4;
const MAX_LOOP_FILTER: i32 = 63;
const DELTA_Q_SMALL: usize = 3;
const DELTA_LF_SMALL: usize = 3;
const MAX_ANGLE_DELTA: i32 = 3;
const NUM_BASE_LEVELS: i32 = 2;
const COEFF_BASE_RANGE: i32 = 12;
const BR_CDF_SIZE: usize = 4;
const SIG_REF_DIFF_OFFSET_NUM: usize = 5;
const TX_SIZES: usize = 5;
const TX_SIZES_ALL: usize = 19;
const MAX_VARTX_DEPTH: usize = 2;
const PALETTE_COLORS: usize = 8;
const PALETTE_NUM_NEIGHBORS: usize = 3;
const SGRPROJ_PARAMS_BITS: u32 = 4;
const SGRPROJ_PRJ_SUBEXP_K: u32 = 4;
const SGRPROJ_PRJ_BITS: i32 = 7;
const SUPERRES_NUM: usize = 8;

const PARTITION_NONE: usize = 0;
const PARTITION_HORZ: usize = 1;
const PARTITION_VERT: usize = 2;
const PARTITION_SPLIT: usize = 3;
const PARTITION_HORZ_A: usize = 4;
const PARTITION_HORZ_B: usize = 5;
const PARTITION_VERT_A: usize = 6;
const PARTITION_VERT_B: usize = 7;
const PARTITION_HORZ_4: usize = 8;

const BLOCK_4X4: usize = 0;
const BLOCK_8X8: usize = 3;
const BLOCK_32X32: usize = 9;
const BLOCK_64X64: usize = 12;
const BLOCK_128X128: usize = 15;
const BLOCK_INVALID: usize = 22;

const NEARESTMV: u8 = 14;
const NEARMV: u8 = 15;
const GLOBALMV: u8 = 16;
const NEWMV: u8 = 17;
const NEAREST_NEARESTMV: u8 = 18;
const NEAR_NEARMV: u8 = 19;
const NEAREST_NEWMV: u8 = 20;
const NEW_NEARESTMV: u8 = 21;
const NEAR_NEWMV: u8 = 22;
const NEW_NEARMV: u8 = 23;
const GLOBAL_GLOBALMV: u8 = 24;
const NEW_NEWMV: u8 = 25;

const SINGLE_REFERENCE: usize = 0;
const COMPOUND_REFERENCE: usize = 1;
const UNIDIR_COMP_REFERENCE: usize = 0;

const SIMPLE: u8 = 0;
const OBMC: u8 = 1;
const LOCALWARP: u8 = 2;

const COMP_NEWMV_CTXS: usize = 5;
const MV_INTRABC_CONTEXT: usize = 1;
const INTRABC_DELAY_PIXELS: i32 = 256;
const REF_SCALE_SHIFT: u32 = 14;

const MV_JOINT_HNZVZ: usize = 1;
const MV_JOINT_HZVNZ: usize = 2;
const MV_JOINT_HNZVNZ: usize = 3;
const MV_CLASS_0: usize = 0;
const CLASS0_SIZE: i32 = 2;

const CFL_SIGN_ZERO: usize = 0;
const CFL_SIGN_NEG: usize = 1;

pub(super) const TX_4X4: usize = 0;
pub(super) const TX_16X16: usize = 2;
pub(super) const TX_32X32: usize = 3;
pub(super) const TX_64X64: usize = 4;
pub(super) const TX_16X32: usize = 9;
pub(super) const TX_32X16: usize = 10;
pub(super) const TX_16X64: usize = 17;
pub(super) const TX_64X16: usize = 18;

pub(super) const DCT_DCT: u8 = 0;
pub(super) const IDTX: u8 = 9;
pub(super) const V_DCT: u8 = 10;
pub(super) const H_DCT: u8 = 11;
pub(super) const V_ADST: u8 = 12;
pub(super) const H_ADST: u8 = 13;
pub(super) const V_FLIPADST: u8 = 14;
pub(super) const H_FLIPADST: u8 = 15;

const TX_SET_DCTONLY: usize = 0;
const TX_SET_INTRA_1: usize = 1;
const TX_SET_INTRA_2: usize = 2;
const TX_SET_INTER_1: usize = 1;
const TX_SET_INTER_2: usize = 2;

const TX_CLASS_2D: usize = 0;
const TX_CLASS_HORIZ: usize = 1;
const TX_CLASS_VERT: usize = 2;

/// Per-frame state shared across all tiles of one coded frame.
pub(super) struct FrameDecodeState {
    pub(super) frame_cdfs: Box<CdfState>,
    pub(super) saved_cdfs: Option<Box<CdfState>>,
    pub(super) curr_frame: [Vec<u16>; 3],
    pub(super) plane_stride: [usize; 3],
    pub(super) loopfilter_tx_sizes: [Vec<u8>; 3],
    pub(super) lf_tx_stride: [usize; 3],
    pub(super) stride: usize,
    pub(super) mi_rows: usize,
    pub(super) mi_cols: usize,
    pub(super) y_modes: Vec<u8>,
    uv_modes: Vec<u8>,
    pub(super) is_inters: Vec<bool>,
    pub(super) ref_frames: Vec<[i8; 2]>,
    pub(super) mvs: Vec<[[i16; 2]; 2]>,
    pub(super) interp_filters: Vec<[u8; 2]>,
    comp_group_idxs: Vec<u8>,
    compound_idxs: Vec<u8>,
    prev_segment_ids: Vec<u8>,
    pub(super) mf_mvs: [Vec<[i16; 2]>; TOTAL_REFS_PER_FRAME],
    skip_modes: Vec<bool>,
    pub(super) skips: Vec<bool>,
    tx_sizes: Vec<usize>,
    inter_tx_sizes: Vec<usize>,
    pub(super) mi_sizes: Vec<usize>,
    pub(super) segment_ids: Vec<u8>,
    palette_sizes: [Vec<usize>; 2],
    palette_colors: [Vec<[u16; PALETTE_COLORS]>; 2],
    pub(super) delta_lfs: Vec<[i8; FRAME_LF_COUNT]>,
    tx_types: Vec<u8>,
    pub(super) cdef_idx: Vec<i8>,
    pub(super) lr_type: [Vec<u8>; 3],
    pub(super) lr_wiener: [Vec<[[i8; 3]; 2]>; 3],
    pub(super) lr_sgr_set: [Vec<u8>; 3],
    pub(super) lr_sgr_xqd: [Vec<[i8; 2]>; 3],
    pub(super) lr_cols: [usize; 3],
}

impl FrameDecodeState {
    pub(super) fn new(
        sequence: &SequenceHeader,
        header: &CodedFrameHeader,
        refs: &ReferenceStore,
    ) -> Self {
        let frame_cdfs = if header.primary_ref_frame == super::frame::PRIMARY_REF_NONE {
            CdfState::init_default(header.quantization.base_q_idx)
        } else {
            let prev_idx = header.ref_frame_idx[usize::from(header.primary_ref_frame)];
            let mut cdfs = refs.slots[prev_idx]
                .saved_cdfs
                .clone()
                .unwrap_or_else(|| CdfState::init_default(header.quantization.base_q_idx));
            cdfs.reset_counts();
            cdfs
        };
        let mi_rows = header.mi_rows as usize;
        let mi_cols = header.mi_cols as usize;
        let rows_aligned = mi_rows.next_multiple_of(32);
        let cols_aligned = mi_cols.next_multiple_of(32);
        let cells = rows_aligned * cols_aligned;
        let num_planes = if sequence.color_config.mono_chrome {
            1
        } else {
            3
        };
        let mut curr_frame = [Vec::new(), Vec::new(), Vec::new()];
        let mut plane_stride = [0usize; 3];
        let mut loopfilter_tx_sizes = [Vec::new(), Vec::new(), Vec::new()];
        let mut lf_tx_stride = [0usize; 3];
        for plane in 0..num_planes {
            let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
            let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
            let w = (cols_aligned * MI_SIZE) >> sub_x;
            let h = (rows_aligned * MI_SIZE) >> sub_y;
            plane_stride[plane] = w;
            curr_frame[plane] = vec![0u16; w * h];
            let lw = cols_aligned >> sub_x;
            let lh = rows_aligned >> sub_y;
            lf_tx_stride[plane] = lw;
            loopfilter_tx_sizes[plane] = vec![TX_4X4 as u8; lw * lh];
        }
        let mut lr_type = [Vec::new(), Vec::new(), Vec::new()];
        let mut lr_wiener = [Vec::new(), Vec::new(), Vec::new()];
        let mut lr_sgr_set = [Vec::new(), Vec::new(), Vec::new()];
        let mut lr_sgr_xqd = [Vec::new(), Vec::new(), Vec::new()];
        let mut lr_cols = [0usize; 3];
        for plane in 0..num_planes {
            if header.loop_restoration.frame_restoration_type[plane] != RESTORE_NONE {
                let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
                let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
                let unit_size = header.loop_restoration.loop_restoration_size[plane] as usize;
                let unit_rows = count_units_in_frame(
                    unit_size,
                    round2_usize(header.frame_height as usize, sub_y),
                );
                let unit_cols = count_units_in_frame(
                    unit_size,
                    round2_usize(header.upscaled_width as usize, sub_x),
                );
                let n = unit_rows * unit_cols;
                lr_cols[plane] = unit_cols;
                lr_type[plane] = vec![RESTORE_NONE; n];
                lr_wiener[plane] = vec![[[0; 3]; 2]; n];
                lr_sgr_set[plane] = vec![0; n];
                lr_sgr_xqd[plane] = vec![[0; 2]; n];
            }
        }
        let mut prev_segment_ids = vec![0u8; mi_rows * mi_cols];
        if header.segmentation.is_some()
            && header.primary_ref_frame != super::frame::PRIMARY_REF_NONE
        {
            let prev_idx = header.ref_frame_idx[usize::from(header.primary_ref_frame)];
            let slot = &refs.slots[prev_idx];
            if slot.mi_cols == header.mi_cols
                && slot.mi_rows == header.mi_rows
                && slot.saved_segment_ids.len() == mi_rows * mi_cols
            {
                prev_segment_ids.copy_from_slice(&slot.saved_segment_ids);
            }
        }
        let mf_mvs = motion_field_estimation(sequence, header, refs);
        Self {
            frame_cdfs,
            saved_cdfs: None,
            curr_frame,
            plane_stride,
            loopfilter_tx_sizes,
            lf_tx_stride,
            stride: cols_aligned,
            mi_rows,
            mi_cols,
            y_modes: vec![DC_PRED; cells],
            uv_modes: vec![DC_PRED; cells],
            is_inters: vec![false; cells],
            ref_frames: vec![[NONE, NONE]; cells],
            mvs: vec![[[0; 2]; 2]; cells],
            interp_filters: vec![[EIGHTTAP; 2]; cells],
            comp_group_idxs: vec![0; cells],
            compound_idxs: vec![0; cells],
            prev_segment_ids,
            mf_mvs,
            skip_modes: vec![false; cells],
            skips: vec![false; cells],
            tx_sizes: vec![TX_4X4; cells],
            inter_tx_sizes: vec![TX_4X4; cells],
            mi_sizes: vec![BLOCK_4X4; cells],
            segment_ids: vec![0; cells],
            palette_sizes: [vec![0; cells], vec![0; cells]],
            palette_colors: [
                vec![[0; PALETTE_COLORS]; cells],
                vec![[0; PALETTE_COLORS]; cells],
            ],
            delta_lfs: vec![[0; FRAME_LF_COUNT]; cells],
            tx_types: vec![DCT_DCT; cells],
            cdef_idx: vec![-1; cells],
            lr_type,
            lr_wiener,
            lr_sgr_set,
            lr_sgr_xqd,
            lr_cols,
        }
    }

    fn idx(&self, r: usize, c: usize) -> usize {
        r * self.stride + c
    }

    /// 7.7
    pub(super) fn frame_end_update_cdf(&mut self) {
        if let Some(saved) = self.saved_cdfs.take() {
            self.frame_cdfs = saved;
        }
    }

    /// 7.4 step 7 + 7.20: segment map saved to reference slots.
    pub(super) fn extract_segment_ids(&self, header: &CodedFrameHeader) -> Vec<u8> {
        if header.segmentation.as_ref().is_some_and(|s| !s.update_map) {
            return self.prev_segment_ids.clone();
        }
        let mut out = Vec::with_capacity(self.mi_rows * self.mi_cols);
        for r in 0..self.mi_rows {
            let row = r * self.stride;
            out.extend_from_slice(&self.segment_ids[row..row + self.mi_cols]);
        }
        out
    }

    /// 7.18.2: crops a decoded plane buffer into output planes.
    pub(super) fn extract_planes(
        &self,
        sequence: &SequenceHeader,
        header: &CodedFrameHeader,
        frame: &[Vec<u16>; 3],
        strides: &[usize; 3],
    ) -> Vec<Plane> {
        let num_planes = if sequence.color_config.mono_chrome {
            1
        } else {
            3
        };
        let mut planes = Vec::with_capacity(num_planes);
        for plane in 0..num_planes {
            let sub_x = usize::from(plane > 0 && sequence.color_config.subsampling_x);
            let sub_y = usize::from(plane > 0 && sequence.color_config.subsampling_y);
            let w = (header.upscaled_width as usize + sub_x) >> sub_x;
            let h = (header.frame_height as usize + sub_y) >> sub_y;
            let stride = strides[plane];
            let src = &frame[plane];
            let mut samples = Vec::with_capacity(w * h);
            for y in 0..h {
                samples.extend_from_slice(&src[y * stride..y * stride + w]);
            }
            planes.push(Plane {
                width: w,
                height: h,
                samples,
            });
        }
        if sequence.color_config.mono_chrome {
            let sub_x = usize::from(sequence.color_config.subsampling_x);
            let sub_y = usize::from(sequence.color_config.subsampling_y);
            let w = (header.upscaled_width as usize + sub_x) >> sub_x;
            let h = (header.frame_height as usize + sub_y) >> sub_y;
            let neutral = 1u16 << (sequence.color_config.bit_depth - 1);
            for _ in 0..2 {
                planes.push(Plane {
                    width: w,
                    height: h,
                    samples: vec![neutral; w * h],
                });
            }
        }
        planes
    }
}

/// 5.11.2, 8.2.2, 8.2.4: decodes one tile.
pub(super) fn decode_tile(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    refs: &ReferenceStore,
    frame: &mut FrameDecodeState,
    tile_num: usize,
    tile_data: &[u8],
) -> Result<(), Error> {
    let tile_info = &header.tile_info;
    let tile_row = tile_num / tile_info.tile_cols;
    let tile_col = tile_num % tile_info.tile_cols;
    let mi_row_start = tile_info.mi_row_starts[tile_row] as usize;
    let mi_row_end = tile_info.mi_row_starts[tile_row + 1] as usize;
    let mi_col_start = tile_info.mi_col_starts[tile_col] as usize;
    let mi_col_end = tile_info.mi_col_starts[tile_col + 1] as usize;

    let dec = SymbolDecoder::init_symbol(tile_data, header.disable_cdf_update)?;
    let cdfs = frame.frame_cdfs.tile_copy();
    let num_planes = if sequence.color_config.mono_chrome {
        1
    } else {
        3
    };
    let cols_aligned = frame.stride;
    let rows_aligned = frame.mi_rows.next_multiple_of(32);

    let mut tile = TileDecoder {
        sequence,
        header,
        refs,
        frame,
        dec,
        cdfs,
        num_planes,
        mi_row_start,
        mi_row_end,
        mi_col_start,
        mi_col_end,
        current_q_index: header.quantization.base_q_idx,
        delta_lf: [0; FRAME_LF_COUNT],
        read_deltas: false,
        ref_lr_wiener: [[tables_defs::WIENER_TAPS_MID; 2]; 3],
        ref_sgr_xqd: [tables_defs::SGRPROJ_XQD_MID; 3],
        above_level_ctx: core::array::from_fn(|_| vec![0u8; cols_aligned]),
        above_dc_ctx: core::array::from_fn(|_| vec![0u8; cols_aligned]),
        left_level_ctx: core::array::from_fn(|_| vec![0u8; rows_aligned]),
        left_dc_ctx: core::array::from_fn(|_| vec![0u8; rows_aligned]),
        above_seg_pred_ctx: vec![0u8; cols_aligned],
        left_seg_pred_ctx: vec![0u8; rows_aligned],
        block_decoded: [[[false; 34]; 34]; 3],
        mi_row: 0,
        mi_col: 0,
        mi_size: BLOCK_4X4,
        has_chroma: false,
        avail_u: false,
        avail_l: false,
        avail_u_chroma: false,
        avail_l_chroma: false,
        skip: false,
        skip_mode: false,
        segment_id: 0,
        lossless: false,
        is_inter: false,
        use_intrabc: false,
        ref_frame: [INTRA_FRAME, NONE],
        left_ref_frame: [INTRA_FRAME, NONE],
        above_ref_frame: [INTRA_FRAME, NONE],
        left_intra: true,
        above_intra: true,
        left_single: true,
        above_single: true,
        mv: [[0; 2]; 2],
        pred_mv: [[0; 2]; 2],
        mv_stack: MvStack::default(),
        ref_mv_idx: 0,
        interintra: false,
        interintra_mode: 0,
        wedge_interintra: false,
        wedge_index: 0,
        wedge_sign: 0,
        mask_type: 0,
        motion_mode: SIMPLE,
        compound_type: COMPOUND_AVERAGE,
        comp_group_idx: 0,
        compound_idx: 1,
        interp_filter: [EIGHTTAP; 2],
        warp_samples: WarpSamples::default(),
        y_mode: DC_PRED,
        uv_mode: DC_PRED,
        angle_delta_y: 0,
        angle_delta_uv: 0,
        cfl_alpha_u: 0,
        cfl_alpha_v: 0,
        max_luma_w: 0,
        max_luma_h: 0,
        use_filter_intra: false,
        filter_intra_mode: 0,
        tx_size: TX_4X4,
        palette_size_y: 0,
        palette_size_uv: 0,
        palette_colors_y: [0; PALETTE_COLORS],
        palette_colors_u: [0; PALETTE_COLORS],
        palette_colors_v: [0; PALETTE_COLORS],
        color_map_y: [[0; 64]; 64],
        color_map_uv: [[0; 64]; 64],
        quant: [0; 1024],
    };

    let sb_size = if sequence.use_128x128_superblock {
        BLOCK_128X128
    } else {
        BLOCK_64X64
    };
    let sb_size4 = tables_defs::NUM_4X4_BLOCKS_WIDE[sb_size];
    let mut r = mi_row_start;
    while r < mi_row_end {
        tile.clear_left_context();
        let mut c = mi_col_start;
        while c < mi_col_end {
            tile.read_deltas = header.delta_q.is_some();
            tile.clear_cdef(r, c);
            tile.clear_block_decoded_flags(r, c, sb_size4);
            tile.read_lr(r, c, sb_size)?;
            tile.decode_partition(r, c, sb_size)?;
            c += sb_size4;
        }
        r += sb_size4;
    }

    tile.dec.exit_symbol()?;
    if !header.disable_frame_end_update_cdf && tile_num == tile_info.context_update_tile_id as usize
    {
        tile.frame.saved_cdfs = Some(tile.cdfs);
    }
    Ok(())
}

struct TileDecoder<'a, 'b> {
    sequence: &'a SequenceHeader,
    header: &'a CodedFrameHeader,
    refs: &'a ReferenceStore,
    frame: &'b mut FrameDecodeState,
    dec: SymbolDecoder<'a>,
    cdfs: Box<CdfState>,
    num_planes: usize,
    mi_row_start: usize,
    mi_row_end: usize,
    mi_col_start: usize,
    mi_col_end: usize,
    current_q_index: u8,
    delta_lf: [i8; FRAME_LF_COUNT],
    read_deltas: bool,
    ref_lr_wiener: [[[i8; 3]; 2]; 3],
    ref_sgr_xqd: [[i8; 2]; 3],
    above_level_ctx: [Vec<u8>; 3],
    above_dc_ctx: [Vec<u8>; 3],
    left_level_ctx: [Vec<u8>; 3],
    left_dc_ctx: [Vec<u8>; 3],
    above_seg_pred_ctx: Vec<u8>,
    left_seg_pred_ctx: Vec<u8>,
    /// Indexed by `[plane][y + 1][x + 1]` for `y, x` in `-1..=32`.
    block_decoded: [[[bool; 34]; 34]; 3],
    mi_row: usize,
    mi_col: usize,
    mi_size: usize,
    has_chroma: bool,
    avail_u: bool,
    avail_l: bool,
    avail_u_chroma: bool,
    avail_l_chroma: bool,
    skip: bool,
    skip_mode: bool,
    segment_id: u8,
    lossless: bool,
    is_inter: bool,
    use_intrabc: bool,
    ref_frame: [i8; 2],
    left_ref_frame: [i8; 2],
    above_ref_frame: [i8; 2],
    left_intra: bool,
    above_intra: bool,
    left_single: bool,
    above_single: bool,
    mv: [[i32; 2]; 2],
    pred_mv: [[i32; 2]; 2],
    mv_stack: MvStack,
    ref_mv_idx: usize,
    interintra: bool,
    interintra_mode: u8,
    wedge_interintra: bool,
    wedge_index: usize,
    wedge_sign: u8,
    mask_type: u8,
    motion_mode: u8,
    compound_type: u8,
    comp_group_idx: u8,
    compound_idx: u8,
    interp_filter: [u8; 2],
    warp_samples: WarpSamples,
    y_mode: u8,
    uv_mode: u8,
    angle_delta_y: i32,
    angle_delta_uv: i32,
    cfl_alpha_u: i32,
    cfl_alpha_v: i32,
    max_luma_w: usize,
    max_luma_h: usize,
    use_filter_intra: bool,
    filter_intra_mode: usize,
    tx_size: usize,
    palette_size_y: usize,
    palette_size_uv: usize,
    palette_colors_y: [u16; PALETTE_COLORS],
    palette_colors_u: [u16; PALETTE_COLORS],
    palette_colors_v: [u16; PALETTE_COLORS],
    color_map_y: [[u8; 64]; 64],
    color_map_uv: [[u8; 64]; 64],
    quant: [i32; 1024],
}

impl TileDecoder<'_, '_> {
    /// 6.10.2
    fn clear_left_context(&mut self) {
        for plane in 0..3 {
            self.left_level_ctx[plane].fill(0);
            self.left_dc_ctx[plane].fill(0);
        }
        self.left_seg_pred_ctx.fill(0);
    }

    /// 5.11.51
    fn is_inside(&self, r: isize, c: isize) -> bool {
        c >= self.mi_col_start as isize
            && c < self.mi_col_end as isize
            && r >= self.mi_row_start as isize
            && r < self.mi_row_end as isize
    }

    /// 5.11.55
    fn clear_cdef(&mut self, r: usize, c: usize) {
        let idx = self.frame.idx(r, c);
        self.frame.cdef_idx[idx] = -1;
        if self.sequence.use_128x128_superblock {
            let s = tables_defs::NUM_4X4_BLOCKS_WIDE[BLOCK_64X64];
            let i1 = self.frame.idx(r, c + s);
            let i2 = self.frame.idx(r + s, c);
            let i3 = self.frame.idx(r + s, c + s);
            self.frame.cdef_idx[i1] = -1;
            self.frame.cdef_idx[i2] = -1;
            self.frame.cdef_idx[i3] = -1;
        }
    }

    /// 5.11.3
    fn clear_block_decoded_flags(&mut self, r: usize, c: usize, sb_size4: usize) {
        for plane in 0..self.num_planes {
            let sub_x = usize::from(plane > 0 && self.sequence.color_config.subsampling_x);
            let sub_y = usize::from(plane > 0 && self.sequence.color_config.subsampling_y);
            let sb_w4 = (self.mi_col_end - c) >> sub_x;
            let sb_h4 = (self.mi_row_end - r) >> sub_y;
            let lim_y = sb_size4 >> sub_y;
            let lim_x = sb_size4 >> sub_x;
            for y in 0..=(lim_y + 1) {
                for x in 0..=(lim_x + 1) {
                    let top_border = y == 0 && x <= sb_w4;
                    let left_border = x == 0 && y <= sb_h4;
                    self.block_decoded[plane][y][x] = top_border || left_border;
                }
            }
            self.block_decoded[plane][lim_y + 1][0] = false;
        }
    }

    /// 5.11.4
    fn decode_partition(&mut self, r: usize, c: usize, b_size: usize) -> Result<(), Error> {
        if r >= self.frame.mi_rows || c >= self.frame.mi_cols {
            return Ok(());
        }
        let num4x4 = tables_defs::NUM_4X4_BLOCKS_WIDE[b_size];
        let half = num4x4 >> 1;
        let quarter = half >> 1;
        let has_rows = r + half < self.frame.mi_rows;
        let has_cols = c + half < self.frame.mi_cols;

        let partition = if b_size < BLOCK_8X8 {
            PARTITION_NONE
        } else {
            self.read_partition(r, c, b_size, has_rows, has_cols)?
        };
        let sub_size = tables_defs::PARTITION_SUBSIZE[partition][b_size];
        let split_size = tables_defs::PARTITION_SUBSIZE[PARTITION_SPLIT][b_size];
        if self.get_plane_residual_size(sub_size, 1) == BLOCK_INVALID {
            return Err(Error::Invalid(
                "6.10.4: chroma residual block size is BLOCK_INVALID",
            ));
        }

        match partition {
            PARTITION_NONE => self.decode_block(r, c, sub_size)?,
            PARTITION_HORZ => {
                self.decode_block(r, c, sub_size)?;
                if has_rows {
                    self.decode_block(r + half, c, sub_size)?;
                }
            }
            PARTITION_VERT => {
                self.decode_block(r, c, sub_size)?;
                if has_cols {
                    self.decode_block(r, c + half, sub_size)?;
                }
            }
            PARTITION_SPLIT => {
                self.decode_partition(r, c, sub_size)?;
                self.decode_partition(r, c + half, sub_size)?;
                self.decode_partition(r + half, c, sub_size)?;
                self.decode_partition(r + half, c + half, sub_size)?;
            }
            PARTITION_HORZ_A => {
                self.decode_block(r, c, split_size)?;
                self.decode_block(r, c + half, split_size)?;
                self.decode_block(r + half, c, sub_size)?;
            }
            PARTITION_HORZ_B => {
                self.decode_block(r, c, sub_size)?;
                self.decode_block(r + half, c, split_size)?;
                self.decode_block(r + half, c + half, split_size)?;
            }
            PARTITION_VERT_A => {
                self.decode_block(r, c, split_size)?;
                self.decode_block(r + half, c, split_size)?;
                self.decode_block(r, c + half, sub_size)?;
            }
            PARTITION_VERT_B => {
                self.decode_block(r, c, sub_size)?;
                self.decode_block(r, c + half, split_size)?;
                self.decode_block(r + half, c + half, split_size)?;
            }
            PARTITION_HORZ_4 => {
                for i in 0..4 {
                    if i < 3 || r + quarter * i < self.frame.mi_rows {
                        self.decode_block(r + quarter * i, c, sub_size)?;
                    }
                }
            }
            _ => {
                for i in 0..4 {
                    if i < 3 || c + quarter * i < self.frame.mi_cols {
                        self.decode_block(r, c + quarter * i, sub_size)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// 5.11.4, 8.3.2 (`partition`, `split_or_horz`, `split_or_vert`)
    fn read_partition(
        &mut self,
        r: usize,
        c: usize,
        b_size: usize,
        has_rows: bool,
        has_cols: bool,
    ) -> Result<usize, Error> {
        if !has_rows && !has_cols {
            return Ok(PARTITION_SPLIT);
        }
        let avail_u = self.is_inside(r as isize - 1, c as isize);
        let avail_l = self.is_inside(r as isize, c as isize - 1);
        let bsl = tables_defs::MI_WIDTH_LOG2[b_size];
        let above = avail_u
            && tables_defs::MI_WIDTH_LOG2[self.frame.mi_sizes[self.frame.idx(r - 1, c)]] < bsl;
        let left = avail_l
            && tables_defs::MI_HEIGHT_LOG2[self.frame.mi_sizes[self.frame.idx(r, c - 1)]] < bsl;
        let ctx = usize::from(left) * 2 + usize::from(above);

        if has_rows && has_cols {
            let cdf: &mut [u16] = match bsl {
                1 => &mut self.cdfs.partition_w8[ctx],
                2 => &mut self.cdfs.partition_w16[ctx],
                3 => &mut self.cdfs.partition_w32[ctx],
                4 => &mut self.cdfs.partition_w64[ctx],
                _ => &mut self.cdfs.partition_w128[ctx],
            };
            return self.dec.read_symbol(cdf);
        }

        let pcdf: &[u16] = match bsl {
            2 => &self.cdfs.partition_w16[ctx],
            3 => &self.cdfs.partition_w32[ctx],
            4 => &self.cdfs.partition_w64[ctx],
            _ => &self.cdfs.partition_w128[ctx],
        };
        let psum = if has_cols {
            let mut s = (pcdf[PARTITION_VERT] - pcdf[PARTITION_VERT - 1])
                + (pcdf[PARTITION_SPLIT] - pcdf[PARTITION_SPLIT - 1])
                + (pcdf[PARTITION_HORZ_A] - pcdf[PARTITION_HORZ_A - 1])
                + (pcdf[PARTITION_VERT_A] - pcdf[PARTITION_VERT_A - 1])
                + (pcdf[PARTITION_VERT_B] - pcdf[PARTITION_VERT_B - 1]);
            if b_size != BLOCK_128X128 {
                s += pcdf[9] - pcdf[8];
            }
            s
        } else {
            let mut s = (pcdf[PARTITION_HORZ] - pcdf[PARTITION_HORZ - 1])
                + (pcdf[PARTITION_SPLIT] - pcdf[PARTITION_SPLIT - 1])
                + (pcdf[PARTITION_HORZ_A] - pcdf[PARTITION_HORZ_A - 1])
                + (pcdf[PARTITION_HORZ_B] - pcdf[PARTITION_HORZ_B - 1])
                + (pcdf[PARTITION_VERT_A] - pcdf[PARTITION_VERT_A - 1]);
            if b_size != BLOCK_128X128 {
                s += pcdf[PARTITION_HORZ_4] - pcdf[PARTITION_HORZ_4 - 1];
            }
            s
        };
        let mut cdf = [(1u16 << 15) - psum, 1u16 << 15, 0];
        let sym = self.dec.read_symbol(&mut cdf)?;
        if has_cols {
            Ok(if sym != 0 {
                PARTITION_SPLIT
            } else {
                PARTITION_HORZ
            })
        } else {
            Ok(if sym != 0 {
                PARTITION_SPLIT
            } else {
                PARTITION_VERT
            })
        }
    }

    /// 5.11.5
    fn decode_block(&mut self, r: usize, c: usize, sub_size: usize) -> Result<(), Error> {
        self.mi_row = r;
        self.mi_col = c;
        self.mi_size = sub_size;
        let bw4 = tables_defs::NUM_4X4_BLOCKS_WIDE[sub_size];
        let bh4 = tables_defs::NUM_4X4_BLOCKS_HIGH[sub_size];
        let sub_x = self.sequence.color_config.subsampling_x;
        let sub_y = self.sequence.color_config.subsampling_y;
        self.has_chroma =
            if (bh4 == 1 && sub_y && (r & 1) == 0) || (bw4 == 1 && sub_x && (c & 1) == 0) {
                false
            } else {
                self.num_planes > 1
            };
        self.avail_u = self.is_inside(r as isize - 1, c as isize);
        self.avail_l = self.is_inside(r as isize, c as isize - 1);
        if self.has_chroma {
            self.avail_u_chroma = if sub_y && bh4 == 1 {
                self.is_inside(r as isize - 2, c as isize)
            } else {
                self.avail_u
            };
            self.avail_l_chroma = if sub_x && bw4 == 1 {
                self.is_inside(r as isize, c as isize - 2)
            } else {
                self.avail_l
            };
        } else {
            self.avail_u_chroma = false;
            self.avail_l_chroma = false;
        }

        self.mode_info()?;
        self.palette_tokens()?;
        self.read_block_tx_size()?;
        if self.skip {
            self.reset_block_context(bw4, bh4);
        }

        let is_compound = self.ref_frame[1] > INTRA_FRAME;
        for y in 0..bh4 {
            for x in 0..bw4 {
                let idx = self.frame.idx(r + y, c + x);
                self.frame.y_modes[idx] = self.y_mode;
                if self.ref_frame[0] == INTRA_FRAME && self.has_chroma {
                    self.frame.uv_modes[idx] = self.uv_mode;
                }
                self.frame.ref_frames[idx] = self.ref_frame;
                if self.is_inter {
                    if !self.use_intrabc {
                        self.frame.comp_group_idxs[idx] = self.comp_group_idx;
                        self.frame.compound_idxs[idx] = self.compound_idx;
                    }
                    self.frame.interp_filters[idx] = self.interp_filter;
                    self.frame.mvs[idx][0] = [self.mv[0][0] as i16, self.mv[0][1] as i16];
                    if is_compound {
                        self.frame.mvs[idx][1] = [self.mv[1][0] as i16, self.mv[1][1] as i16];
                    }
                }
            }
        }

        self.compute_prediction()?;
        self.residual()?;

        for y in 0..bh4 {
            for x in 0..bw4 {
                let idx = self.frame.idx(r + y, c + x);
                self.frame.is_inters[idx] = self.is_inter;
                self.frame.skip_modes[idx] = self.skip_mode;
                self.frame.skips[idx] = self.skip;
                self.frame.tx_sizes[idx] = self.tx_size;
                self.frame.mi_sizes[idx] = self.mi_size;
                self.frame.segment_ids[idx] = self.segment_id;
                self.frame.palette_sizes[0][idx] = self.palette_size_y;
                self.frame.palette_sizes[1][idx] = self.palette_size_uv;
                self.frame.palette_colors[0][idx] = self.palette_colors_y;
                self.frame.palette_colors[1][idx] = self.palette_colors_u;
                self.frame.delta_lfs[idx] = self.delta_lf;
            }
        }
        Ok(())
    }

    /// 5.11.5 (`reset_block_context`)
    fn reset_block_context(&mut self, bw4: usize, bh4: usize) {
        let planes = 1 + 2 * usize::from(self.has_chroma);
        for plane in 0..planes {
            let sub_x = usize::from(plane > 0 && self.sequence.color_config.subsampling_x);
            let sub_y = usize::from(plane > 0 && self.sequence.color_config.subsampling_y);
            for i in (self.mi_col >> sub_x)..((self.mi_col + bw4) >> sub_x) {
                self.above_level_ctx[plane][i] = 0;
                self.above_dc_ctx[plane][i] = 0;
            }
            for i in (self.mi_row >> sub_y)..((self.mi_row + bh4) >> sub_y) {
                self.left_level_ctx[plane][i] = 0;
                self.left_dc_ctx[plane][i] = 0;
            }
        }
    }

    /// 5.11.6
    fn mode_info(&mut self) -> Result<(), Error> {
        if self.header.frame_is_intra {
            self.intra_frame_mode_info()
        } else {
            self.inter_frame_mode_info()
        }
    }

    fn block_ctx(&self) -> BlockContext<'_> {
        BlockContext {
            header: self.header,
            frame: self.frame,
            mi_row: self.mi_row,
            mi_col: self.mi_col,
            mi_size: self.mi_size,
            mi_row_start: self.mi_row_start,
            mi_row_end: self.mi_row_end,
            mi_col_start: self.mi_col_start,
            mi_col_end: self.mi_col_end,
            ref_frame: self.ref_frame,
        }
    }

    fn seg_feature_active(&self, feature: usize) -> bool {
        self.header
            .segmentation
            .as_ref()
            .is_some_and(|s| s.feature_enabled[usize::from(self.segment_id)][feature])
    }

    /// 5.11.7
    fn intra_frame_mode_info(&mut self) -> Result<(), Error> {
        let seg_id_pre_skip = self
            .header
            .segmentation
            .as_ref()
            .is_some_and(|s| s.seg_id_pre_skip);
        self.skip = false;
        if seg_id_pre_skip {
            self.intra_segment_id()?;
        }
        self.skip_mode = false;
        self.read_skip()?;
        if !seg_id_pre_skip {
            self.intra_segment_id()?;
        }
        self.read_cdef()?;
        self.read_delta_qindex()?;
        self.read_delta_lf()?;
        self.read_deltas = false;
        self.ref_frame = [INTRA_FRAME, NONE];

        self.use_intrabc = if self.header.allow_intrabc {
            self.dec.read_symbol(&mut self.cdfs.intrabc)? != 0
        } else {
            false
        };
        if self.use_intrabc {
            self.is_inter = true;
            self.y_mode = DC_PRED;
            self.uv_mode = DC_PRED;
            self.motion_mode = SIMPLE;
            self.interintra = false;
            self.wedge_interintra = false;
            self.compound_type = COMPOUND_AVERAGE;
            self.palette_size_y = 0;
            self.palette_size_uv = 0;
            self.interp_filter = [BILINEAR; 2];
            self.mv_stack = find_mv_stack(&self.block_ctx(), false);
            return self.assign_mv(false);
        }

        self.is_inter = false;
        let above_mode = if self.avail_u {
            self.frame.y_modes[self.frame.idx(self.mi_row - 1, self.mi_col)]
        } else {
            DC_PRED
        };
        let left_mode = if self.avail_l {
            self.frame.y_modes[self.frame.idx(self.mi_row, self.mi_col - 1)]
        } else {
            DC_PRED
        };
        let above_ctx = tables_defs::INTRA_MODE_CONTEXT[usize::from(above_mode)];
        let left_ctx = tables_defs::INTRA_MODE_CONTEXT[usize::from(left_mode)];
        self.y_mode = self
            .dec
            .read_symbol(&mut self.cdfs.intra_frame_y_mode[above_ctx][left_ctx])?
            as u8;
        self.intra_angle_info_y()?;

        if self.has_chroma {
            let bw = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size] * 4;
            let bh = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size] * 4;
            let cfl_allowed = (self.lossless
                && self.get_plane_residual_size(self.mi_size, 1) == BLOCK_4X4)
                || (!self.lossless && bw.max(bh) <= 32);
            let y_idx = usize::from(self.y_mode);
            let cdf: &mut [u16] = if cfl_allowed {
                &mut self.cdfs.uv_mode_cfl_allowed[y_idx]
            } else {
                &mut self.cdfs.uv_mode_cfl_not_allowed[y_idx]
            };
            self.uv_mode = self.dec.read_symbol(cdf)? as u8;
            if self.uv_mode == UV_CFL_PRED {
                self.read_cfl_alphas()?;
            }
            self.intra_angle_info_uv()?;
        }

        self.palette_size_y = 0;
        self.palette_size_uv = 0;
        let bw = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size] * 4;
        let bh = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size] * 4;
        if self.mi_size >= BLOCK_8X8
            && bw <= 64
            && bh <= 64
            && self.header.allow_screen_content_tools
        {
            self.palette_mode_info()?;
        }
        self.filter_intra_mode_info()
    }

    /// 5.11.10
    fn read_skip_mode(&mut self) -> Result<(), Error> {
        let bw = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size] * 4;
        let bh = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size] * 4;
        if self.seg_feature_active(SEG_LVL_SKIP)
            || self.seg_feature_active(SEG_LVL_REF_FRAME)
            || self.seg_feature_active(SEG_LVL_GLOBALMV)
            || self.header.skip_mode_frames.is_none()
            || bw < 8
            || bh < 8
        {
            self.skip_mode = false;
            return Ok(());
        }
        let mut ctx = 0usize;
        if self.avail_u && self.frame.skip_modes[self.frame.idx(self.mi_row - 1, self.mi_col)] {
            ctx += 1;
        }
        if self.avail_l && self.frame.skip_modes[self.frame.idx(self.mi_row, self.mi_col - 1)] {
            ctx += 1;
        }
        self.skip_mode = self.dec.read_symbol(&mut self.cdfs.skip_mode[ctx])? != 0;
        Ok(())
    }

    /// 5.11.18
    fn inter_frame_mode_info(&mut self) -> Result<(), Error> {
        self.use_intrabc = false;
        self.left_ref_frame = if self.avail_l {
            self.frame.ref_frames[self.frame.idx(self.mi_row, self.mi_col - 1)]
        } else {
            [INTRA_FRAME, NONE]
        };
        self.above_ref_frame = if self.avail_u {
            self.frame.ref_frames[self.frame.idx(self.mi_row - 1, self.mi_col)]
        } else {
            [INTRA_FRAME, NONE]
        };
        self.left_intra = self.left_ref_frame[0] <= INTRA_FRAME;
        self.above_intra = self.above_ref_frame[0] <= INTRA_FRAME;
        self.left_single = self.left_ref_frame[1] <= INTRA_FRAME;
        self.above_single = self.above_ref_frame[1] <= INTRA_FRAME;

        self.skip = false;
        self.inter_segment_id(true)?;
        self.read_skip_mode()?;
        if self.skip_mode {
            self.skip = true;
        } else {
            self.read_skip()?;
        }
        let seg_id_pre_skip = self
            .header
            .segmentation
            .as_ref()
            .is_some_and(|s| s.seg_id_pre_skip);
        if !seg_id_pre_skip {
            self.inter_segment_id(false)?;
        }
        self.lossless = self.header.lossless_array[usize::from(self.segment_id)];
        self.read_cdef()?;
        self.read_delta_qindex()?;
        self.read_delta_lf()?;
        self.read_deltas = false;
        self.read_is_inter()?;
        if self.is_inter {
            self.inter_block_mode_info()
        } else {
            self.intra_block_mode_info()
        }
    }

    /// 5.11.19
    fn inter_segment_id(&mut self, pre_skip: bool) -> Result<(), Error> {
        let Some(seg) = &self.header.segmentation else {
            self.segment_id = 0;
            return Ok(());
        };
        let predicted = self.get_segment_id();
        if !seg.update_map {
            self.segment_id = predicted;
            return Ok(());
        }
        if pre_skip && !seg.seg_id_pre_skip {
            self.segment_id = 0;
            return Ok(());
        }
        let bw4 = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size];
        let bh4 = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size];
        if !pre_skip && self.skip {
            self.above_seg_pred_ctx[self.mi_col..self.mi_col + bw4].fill(0);
            self.left_seg_pred_ctx[self.mi_row..self.mi_row + bh4].fill(0);
            return self.read_segment_id();
        }
        if seg.temporal_update {
            let ctx = usize::from(self.left_seg_pred_ctx[self.mi_row])
                + usize::from(self.above_seg_pred_ctx[self.mi_col]);
            let seg_id_predicted =
                self.dec
                    .read_symbol(&mut self.cdfs.segment_id_predicted[ctx])? as u8;
            if seg_id_predicted != 0 {
                self.segment_id = predicted;
            } else {
                self.read_segment_id()?;
            }
            self.above_seg_pred_ctx[self.mi_col..self.mi_col + bw4].fill(seg_id_predicted);
            self.left_seg_pred_ctx[self.mi_row..self.mi_row + bh4].fill(seg_id_predicted);
        } else {
            self.read_segment_id()?;
        }
        Ok(())
    }

    /// 5.11.20
    fn read_is_inter(&mut self) -> Result<(), Error> {
        if self.skip_mode {
            self.is_inter = true;
            return Ok(());
        }
        if let Some(seg) = &self.header.segmentation {
            let sid = usize::from(self.segment_id);
            if seg.feature_enabled[sid][SEG_LVL_REF_FRAME] {
                self.is_inter = seg.feature_data[sid][SEG_LVL_REF_FRAME] != i32::from(INTRA_FRAME);
                return Ok(());
            }
            if seg.feature_enabled[sid][SEG_LVL_GLOBALMV] {
                self.is_inter = true;
                return Ok(());
            }
        }
        let ctx = if self.avail_u && self.avail_l {
            if self.left_intra && self.above_intra {
                3
            } else {
                usize::from(self.left_intra || self.above_intra)
            }
        } else if self.avail_u || self.avail_l {
            2 * usize::from(if self.avail_u {
                self.above_intra
            } else {
                self.left_intra
            })
        } else {
            0
        };
        self.is_inter = self.dec.read_symbol(&mut self.cdfs.is_inter[ctx])? != 0;
        Ok(())
    }

    /// 5.11.21
    fn get_segment_id(&self) -> u8 {
        let bw4 = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size];
        let bh4 = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size];
        let x_mis = (self.frame.mi_cols - self.mi_col).min(bw4);
        let y_mis = (self.frame.mi_rows - self.mi_row).min(bh4);
        let mut seg = 7u8;
        for y in 0..y_mis {
            let row = (self.mi_row + y) * self.frame.mi_cols + self.mi_col;
            for x in 0..x_mis {
                seg = seg.min(self.frame.prev_segment_ids[row + x]);
            }
        }
        seg
    }

    /// 5.11.22
    fn intra_block_mode_info(&mut self) -> Result<(), Error> {
        self.ref_frame = [INTRA_FRAME, NONE];
        let ctx = tables_defs::SIZE_GROUP[self.mi_size];
        self.y_mode = self.dec.read_symbol(&mut self.cdfs.y_mode[ctx])? as u8;
        self.intra_angle_info_y()?;
        if self.has_chroma {
            let bw = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size] * 4;
            let bh = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size] * 4;
            let cfl_allowed = (self.lossless
                && self.get_plane_residual_size(self.mi_size, 1) == BLOCK_4X4)
                || (!self.lossless && bw.max(bh) <= 32);
            let y_idx = usize::from(self.y_mode);
            let cdf: &mut [u16] = if cfl_allowed {
                &mut self.cdfs.uv_mode_cfl_allowed[y_idx]
            } else {
                &mut self.cdfs.uv_mode_cfl_not_allowed[y_idx]
            };
            self.uv_mode = self.dec.read_symbol(cdf)? as u8;
            if self.uv_mode == UV_CFL_PRED {
                self.read_cfl_alphas()?;
            }
            self.intra_angle_info_uv()?;
        }
        self.palette_size_y = 0;
        self.palette_size_uv = 0;
        let bw = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size] * 4;
        let bh = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size] * 4;
        if self.mi_size >= BLOCK_8X8
            && bw <= 64
            && bh <= 64
            && self.header.allow_screen_content_tools
        {
            self.palette_mode_info()?;
        }
        self.filter_intra_mode_info()
    }

    /// 5.11.23
    fn inter_block_mode_info(&mut self) -> Result<(), Error> {
        self.palette_size_y = 0;
        self.palette_size_uv = 0;
        self.read_ref_frames()?;
        let is_compound = self.ref_frame[1] > INTRA_FRAME;
        self.mv_stack = find_mv_stack(&self.block_ctx(), is_compound);
        self.read_inter_y_mode(is_compound)?;
        self.read_drl_idx()?;
        self.assign_mv(is_compound)?;
        self.read_interintra_mode(is_compound)?;
        self.read_motion_mode(is_compound)?;
        self.read_compound_type(is_compound)?;
        self.read_interp_filters()
    }

    fn read_inter_y_mode(&mut self, is_compound: bool) -> Result<(), Error> {
        if self.skip_mode {
            self.y_mode = NEAREST_NEARESTMV;
        } else if self.seg_feature_active(SEG_LVL_SKIP) || self.seg_feature_active(SEG_LVL_GLOBALMV)
        {
            self.y_mode = GLOBALMV;
        } else if is_compound {
            let ctx = tables_defs::COMPOUND_MODE_CTX_MAP[self.mv_stack.ref_mv_ctx >> 1]
                [self.mv_stack.new_mv_ctx.min(COMP_NEWMV_CTXS - 1)];
            let comp_mode = self.dec.read_symbol(&mut self.cdfs.compound_mode[ctx])? as u8;
            self.y_mode = NEAREST_NEARESTMV + comp_mode;
        } else if self
            .dec
            .read_symbol(&mut self.cdfs.new_mv[self.mv_stack.new_mv_ctx])?
            == 0
        {
            self.y_mode = NEWMV;
        } else if self
            .dec
            .read_symbol(&mut self.cdfs.zero_mv[self.mv_stack.zero_mv_ctx])?
            == 0
        {
            self.y_mode = GLOBALMV;
        } else {
            let ref_mv = self
                .dec
                .read_symbol(&mut self.cdfs.ref_mv[self.mv_stack.ref_mv_ctx])?;
            self.y_mode = if ref_mv == 0 { NEARESTMV } else { NEARMV };
        }
        Ok(())
    }

    fn read_drl_idx(&mut self) -> Result<(), Error> {
        self.ref_mv_idx = 0;
        let has_nearmv = matches!(self.y_mode, NEARMV | NEAR_NEARMV | NEAR_NEWMV | NEW_NEARMV);
        let range = if self.y_mode == NEWMV || self.y_mode == NEW_NEWMV {
            0..2
        } else if has_nearmv {
            self.ref_mv_idx = 1;
            1..3
        } else {
            return Ok(());
        };
        for idx in range {
            if self.mv_stack.num_mv_found > idx + 1 {
                let ctx = self.mv_stack.drl_ctx_stack[idx];
                if self.dec.read_symbol(&mut self.cdfs.drl_mode[ctx])? == 0 {
                    self.ref_mv_idx = idx;
                    break;
                }
                self.ref_mv_idx = idx + 1;
            }
        }
        Ok(())
    }

    fn needs_interp_filter(&self) -> bool {
        let large = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size]
            .min(tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size])
            >= 2;
        if self.skip_mode || self.motion_mode == LOCALWARP {
            false
        } else if large && self.y_mode == GLOBALMV {
            self.header.gm_type[self.ref_frame[0] as usize - LAST_FRAME] == TRANSLATION
        } else if large && self.y_mode == GLOBAL_GLOBALMV {
            self.header.gm_type[self.ref_frame[0] as usize - LAST_FRAME] == TRANSLATION
                || self.header.gm_type[self.ref_frame[1] as usize - LAST_FRAME] == TRANSLATION
        } else {
            true
        }
    }

    fn read_interp_filters(&mut self) -> Result<(), Error> {
        if self.header.interpolation_filter != SWITCHABLE {
            self.interp_filter = [self.header.interpolation_filter; 2];
            return Ok(());
        }
        let dirs = if self.sequence.enable_dual_filter {
            2
        } else {
            1
        };
        for dir in 0..dirs {
            if self.needs_interp_filter() {
                let ctx = self.interp_filter_ctx(dir);
                self.interp_filter[dir] =
                    self.dec.read_symbol(&mut self.cdfs.interp_filter[ctx])? as u8;
            } else {
                self.interp_filter[dir] = EIGHTTAP;
            }
        }
        if !self.sequence.enable_dual_filter {
            self.interp_filter[1] = self.interp_filter[0];
        }
        Ok(())
    }

    /// 8.3.2 (`interp_filter`)
    fn interp_filter_ctx(&self, dir: usize) -> usize {
        let mut ctx = ((dir & 1) * 2 + usize::from(self.ref_frame[1] > INTRA_FRAME)) * 4;
        let mut left_type = 3usize;
        let mut above_type = 3usize;
        if self.avail_l {
            let idx = self.frame.idx(self.mi_row, self.mi_col - 1);
            let refs = self.frame.ref_frames[idx];
            if refs[0] == self.ref_frame[0] || refs[1] == self.ref_frame[0] {
                left_type = usize::from(self.frame.interp_filters[idx][dir]);
            }
        }
        if self.avail_u {
            let idx = self.frame.idx(self.mi_row - 1, self.mi_col);
            let refs = self.frame.ref_frames[idx];
            if refs[0] == self.ref_frame[0] || refs[1] == self.ref_frame[0] {
                above_type = usize::from(self.frame.interp_filters[idx][dir]);
            }
        }
        if left_type == above_type || above_type == 3 {
            ctx += left_type;
        } else if left_type == 3 {
            ctx += above_type;
        } else {
            ctx += 3;
        }
        ctx
    }

    /// 5.11.25
    fn read_ref_frames(&mut self) -> Result<(), Error> {
        if let Some(frames) = self.header.skip_mode_frames
            && self.skip_mode
        {
            self.ref_frame = [frames[0] as i8, frames[1] as i8];
            return Ok(());
        }
        if let Some(seg) = &self.header.segmentation {
            let sid = usize::from(self.segment_id);
            if seg.feature_enabled[sid][SEG_LVL_REF_FRAME] {
                self.ref_frame = [seg.feature_data[sid][SEG_LVL_REF_FRAME] as i8, NONE];
                return Ok(());
            }
            if seg.feature_enabled[sid][SEG_LVL_SKIP] || seg.feature_enabled[sid][SEG_LVL_GLOBALMV]
            {
                self.ref_frame = [LAST_FRAME as i8, NONE];
                return Ok(());
            }
        }
        let bw4 = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size];
        let bh4 = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size];
        let comp_mode = if self.header.reference_select && bw4.min(bh4) >= 2 {
            let ctx = self.comp_mode_ctx();
            self.dec.read_symbol(&mut self.cdfs.comp_mode[ctx])?
        } else {
            SINGLE_REFERENCE
        };
        if comp_mode == COMPOUND_REFERENCE {
            self.read_compound_ref_frames()
        } else {
            self.read_single_ref_frame()
        }
    }

    fn read_compound_ref_frames(&mut self) -> Result<(), Error> {
        let crt_ctx = self.comp_ref_type_ctx();
        let comp_ref_type = self
            .dec
            .read_symbol(&mut self.cdfs.comp_ref_type[crt_ctx])?;
        if comp_ref_type == UNIDIR_COMP_REFERENCE {
            let c0 = self.single_ref_p1_ctx();
            if self.dec.read_symbol(&mut self.cdfs.uni_comp_ref[c0][0])? != 0 {
                self.ref_frame = [BWDREF_FRAME as i8, ALTREF_FRAME as i8];
            } else {
                let c1 = ref_count_ctx(
                    self.count_refs(LAST2_FRAME as i8),
                    self.count_refs(LAST3_FRAME as i8) + self.count_refs(GOLDEN_FRAME as i8),
                );
                if self.dec.read_symbol(&mut self.cdfs.uni_comp_ref[c1][1])? != 0 {
                    let c2 = self.comp_ref_p2_ctx();
                    let r1 = if self.dec.read_symbol(&mut self.cdfs.uni_comp_ref[c2][2])? != 0 {
                        GOLDEN_FRAME
                    } else {
                        LAST3_FRAME
                    };
                    self.ref_frame = [LAST_FRAME as i8, r1 as i8];
                } else {
                    self.ref_frame = [LAST_FRAME as i8, LAST2_FRAME as i8];
                }
            }
        } else {
            let c0 = self.comp_ref_ctx();
            self.ref_frame[0] = if self.dec.read_symbol(&mut self.cdfs.comp_ref[c0][0])? == 0 {
                let c1 = self.comp_ref_p1_ctx();
                if self.dec.read_symbol(&mut self.cdfs.comp_ref[c1][1])? != 0 {
                    LAST2_FRAME as i8
                } else {
                    LAST_FRAME as i8
                }
            } else {
                let c2 = self.comp_ref_p2_ctx();
                if self.dec.read_symbol(&mut self.cdfs.comp_ref[c2][2])? != 0 {
                    GOLDEN_FRAME as i8
                } else {
                    LAST3_FRAME as i8
                }
            };
            let cb0 = self.comp_bwdref_ctx();
            self.ref_frame[1] = if self.dec.read_symbol(&mut self.cdfs.comp_bwd_ref[cb0][0])? == 0 {
                let cb1 = self.comp_bwdref_p1_ctx();
                if self.dec.read_symbol(&mut self.cdfs.comp_bwd_ref[cb1][1])? != 0 {
                    ALTREF2_FRAME as i8
                } else {
                    BWDREF_FRAME as i8
                }
            } else {
                ALTREF_FRAME as i8
            };
        }
        Ok(())
    }

    fn read_single_ref_frame(&mut self) -> Result<(), Error> {
        let c1 = self.single_ref_p1_ctx();
        let r0 = if self.dec.read_symbol(&mut self.cdfs.single_ref[c1][0])? != 0 {
            let c2 = self.comp_bwdref_ctx();
            if self.dec.read_symbol(&mut self.cdfs.single_ref[c2][1])? == 0 {
                let c6 = self.comp_bwdref_p1_ctx();
                if self.dec.read_symbol(&mut self.cdfs.single_ref[c6][5])? != 0 {
                    ALTREF2_FRAME
                } else {
                    BWDREF_FRAME
                }
            } else {
                ALTREF_FRAME
            }
        } else {
            let c3 = self.comp_ref_ctx();
            if self.dec.read_symbol(&mut self.cdfs.single_ref[c3][2])? != 0 {
                let c5 = self.comp_ref_p2_ctx();
                if self.dec.read_symbol(&mut self.cdfs.single_ref[c5][4])? != 0 {
                    GOLDEN_FRAME
                } else {
                    LAST3_FRAME
                }
            } else {
                let c4 = self.comp_ref_p1_ctx();
                if self.dec.read_symbol(&mut self.cdfs.single_ref[c4][3])? != 0 {
                    LAST2_FRAME
                } else {
                    LAST_FRAME
                }
            }
        };
        self.ref_frame = [r0 as i8, NONE];
        Ok(())
    }

    fn count_refs(&self, frame_type: i8) -> usize {
        let mut c = 0;
        if self.avail_u {
            c += usize::from(self.above_ref_frame[0] == frame_type);
            c += usize::from(self.above_ref_frame[1] == frame_type);
        }
        if self.avail_l {
            c += usize::from(self.left_ref_frame[0] == frame_type);
            c += usize::from(self.left_ref_frame[1] == frame_type);
        }
        c
    }

    fn single_ref_p1_ctx(&self) -> usize {
        let fwd = self.count_refs(LAST_FRAME as i8)
            + self.count_refs(LAST2_FRAME as i8)
            + self.count_refs(LAST3_FRAME as i8)
            + self.count_refs(GOLDEN_FRAME as i8);
        let bwd = self.count_refs(BWDREF_FRAME as i8)
            + self.count_refs(ALTREF2_FRAME as i8)
            + self.count_refs(ALTREF_FRAME as i8);
        ref_count_ctx(fwd, bwd)
    }

    fn comp_ref_ctx(&self) -> usize {
        ref_count_ctx(
            self.count_refs(LAST_FRAME as i8) + self.count_refs(LAST2_FRAME as i8),
            self.count_refs(LAST3_FRAME as i8) + self.count_refs(GOLDEN_FRAME as i8),
        )
    }

    fn comp_ref_p1_ctx(&self) -> usize {
        ref_count_ctx(
            self.count_refs(LAST_FRAME as i8),
            self.count_refs(LAST2_FRAME as i8),
        )
    }

    fn comp_ref_p2_ctx(&self) -> usize {
        ref_count_ctx(
            self.count_refs(LAST3_FRAME as i8),
            self.count_refs(GOLDEN_FRAME as i8),
        )
    }

    fn comp_bwdref_ctx(&self) -> usize {
        ref_count_ctx(
            self.count_refs(BWDREF_FRAME as i8) + self.count_refs(ALTREF2_FRAME as i8),
            self.count_refs(ALTREF_FRAME as i8),
        )
    }

    fn comp_bwdref_p1_ctx(&self) -> usize {
        ref_count_ctx(
            self.count_refs(BWDREF_FRAME as i8),
            self.count_refs(ALTREF2_FRAME as i8),
        )
    }

    /// 8.3.2 (`comp_mode`)
    fn comp_mode_ctx(&self) -> usize {
        if self.avail_u && self.avail_l {
            if self.above_single && self.left_single {
                usize::from(
                    check_backward(self.above_ref_frame[0])
                        ^ check_backward(self.left_ref_frame[0]),
                )
            } else if self.above_single {
                2 + usize::from(check_backward(self.above_ref_frame[0]) || self.above_intra)
            } else if self.left_single {
                2 + usize::from(check_backward(self.left_ref_frame[0]) || self.left_intra)
            } else {
                4
            }
        } else if self.avail_u {
            if self.above_single {
                usize::from(check_backward(self.above_ref_frame[0]))
            } else {
                3
            }
        } else if self.avail_l {
            if self.left_single {
                usize::from(check_backward(self.left_ref_frame[0]))
            } else {
                3
            }
        } else {
            1
        }
    }

    /// 8.3.2 (`comp_ref_type`)
    fn comp_ref_type_ctx(&self) -> usize {
        let a0 = self.above_ref_frame[0];
        let a1 = self.above_ref_frame[1];
        let l0 = self.left_ref_frame[0];
        let l1 = self.left_ref_frame[1];
        let above_comp = self.avail_u && !self.above_intra && !self.above_single;
        let left_comp = self.avail_l && !self.left_intra && !self.left_single;
        let above_uni = above_comp && is_samedir_ref_pair(a0, a1);
        let left_uni = left_comp && is_samedir_ref_pair(l0, l1);

        if self.avail_u && !self.above_intra && self.avail_l && !self.left_intra {
            let samedir = usize::from(is_samedir_ref_pair(a0, l0));
            if !above_comp && !left_comp {
                1 + 2 * samedir
            } else if !above_comp {
                if !left_uni { 1 } else { 3 + samedir }
            } else if !left_comp {
                if !above_uni { 1 } else { 3 + samedir }
            } else if !above_uni && !left_uni {
                0
            } else if !above_uni || !left_uni {
                2
            } else {
                3 + usize::from((a0 == BWDREF_FRAME as i8) == (l0 == BWDREF_FRAME as i8))
            }
        } else if self.avail_u && self.avail_l {
            if above_comp {
                1 + 2 * usize::from(above_uni)
            } else if left_comp {
                1 + 2 * usize::from(left_uni)
            } else {
                2
            }
        } else if above_comp {
            4 * usize::from(above_uni)
        } else if left_comp {
            4 * usize::from(left_uni)
        } else {
            2
        }
    }

    /// 5.11.26
    fn assign_mv(&mut self, is_compound: bool) -> Result<(), Error> {
        for i in 0..(1 + usize::from(is_compound)) {
            let comp_mode = if self.use_intrabc {
                NEWMV
            } else {
                self.get_mode(i)
            };
            if self.use_intrabc {
                let mut pred = self.mv_stack.ref_stack_mv[0][0];
                if pred == [0, 0] {
                    pred = self.mv_stack.ref_stack_mv[1][0];
                }
                if pred == [0, 0] {
                    let sb_size = if self.sequence.use_128x128_superblock {
                        BLOCK_128X128
                    } else {
                        BLOCK_64X64
                    };
                    let sb_size4 = tables_defs::NUM_4X4_BLOCKS_HIGH[sb_size];
                    pred = if self.mi_row < self.mi_row_start + sb_size4 {
                        [0, -((sb_size4 * MI_SIZE) as i32 + INTRABC_DELAY_PIXELS) * 8]
                    } else {
                        [-((sb_size4 * MI_SIZE) as i32 * 8), 0]
                    };
                }
                self.pred_mv[0] = pred;
            } else if comp_mode == GLOBALMV {
                self.pred_mv[i] = self.mv_stack.global_mvs[i];
            } else {
                let mut pos = if comp_mode == NEARESTMV {
                    0
                } else {
                    self.ref_mv_idx
                };
                if comp_mode == NEWMV && self.mv_stack.num_mv_found <= 1 {
                    pos = 0;
                }
                self.pred_mv[i] = self.mv_stack.ref_stack_mv[pos][i];
            }
            if comp_mode == NEWMV {
                self.read_mv(i)?;
            } else {
                self.mv[i] = self.pred_mv[i];
            }
        }
        if !is_mv_valid(
            self.sequence,
            &self.block_ctx(),
            &self.mv,
            is_compound,
            self.use_intrabc,
            self.has_chroma,
        ) {
            return Err(Error::Invalid("6.10.25: is_mv_valid is 0"));
        }
        Ok(())
    }

    /// 5.11.27
    fn read_motion_mode(&mut self, is_compound: bool) -> Result<(), Error> {
        let min_dim = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size]
            .min(tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size]);
        if self.skip_mode || !self.header.is_motion_mode_switchable || min_dim < 2 {
            self.motion_mode = SIMPLE;
            return Ok(());
        }
        if !self.header.force_integer_mv
            && (self.y_mode == GLOBALMV || self.y_mode == GLOBAL_GLOBALMV)
            && self.header.gm_type[self.ref_frame[0] as usize - LAST_FRAME] > TRANSLATION
        {
            self.motion_mode = SIMPLE;
            return Ok(());
        }
        if is_compound
            || self.ref_frame[1] == INTRA_FRAME
            || !has_overlappable_candidates(&self.block_ctx(), self.avail_u, self.avail_l)
        {
            self.motion_mode = SIMPLE;
            return Ok(());
        }
        self.warp_samples =
            find_warp_samples(&self.block_ctx(), self.avail_u, self.avail_l, self.mv[0]);
        if self.header.force_integer_mv
            || self.warp_samples.num_samples == 0
            || !self.header.allow_warped_motion
            || self.is_scaled(self.ref_frame[0] as usize)
        {
            let use_obmc = self
                .dec
                .read_symbol(&mut self.cdfs.use_obmc[self.mi_size])?
                != 0;
            self.motion_mode = if use_obmc { OBMC } else { SIMPLE };
        } else {
            self.motion_mode =
                self.dec
                    .read_symbol(&mut self.cdfs.motion_mode[self.mi_size])? as u8;
        }
        Ok(())
    }

    fn is_scaled(&self, ref_frame: usize) -> bool {
        let ref_idx = self.header.ref_frame_idx[ref_frame - LAST_FRAME];
        let slot = &self.refs.slots[ref_idx];
        let fw = self.header.frame_width;
        let fh = self.header.frame_height;
        let x_scale = ((slot.upscaled_width << REF_SCALE_SHIFT) + fw / 2) / fw;
        let y_scale = ((slot.frame_height << REF_SCALE_SHIFT) + fh / 2) / fh;
        let no_scale = 1u32 << REF_SCALE_SHIFT;
        x_scale != no_scale || y_scale != no_scale
    }

    /// 5.11.28
    fn read_interintra_mode(&mut self, is_compound: bool) -> Result<(), Error> {
        if !self.skip_mode
            && self.sequence.enable_interintra_compound
            && !is_compound
            && self.mi_size >= BLOCK_8X8
            && self.mi_size <= BLOCK_32X32
        {
            let ctx = tables_defs::SIZE_GROUP[self.mi_size] - 1;
            self.interintra = self.dec.read_symbol(&mut self.cdfs.inter_intra[ctx])? != 0;
            if self.interintra {
                self.interintra_mode =
                    self.dec.read_symbol(&mut self.cdfs.inter_intra_mode[ctx])? as u8;
                self.ref_frame[1] = INTRA_FRAME;
                self.angle_delta_y = 0;
                self.angle_delta_uv = 0;
                self.use_filter_intra = false;
                self.wedge_interintra = self
                    .dec
                    .read_symbol(&mut self.cdfs.wedge_inter_intra[self.mi_size])?
                    != 0;
                if self.wedge_interintra {
                    self.wedge_index = self
                        .dec
                        .read_symbol(&mut self.cdfs.wedge_index[self.mi_size])?;
                    self.wedge_sign = 0;
                }
            } else {
                self.wedge_interintra = false;
            }
        } else {
            self.interintra = false;
            self.wedge_interintra = false;
        }
        Ok(())
    }

    /// 5.11.29
    fn read_compound_type(&mut self, is_compound: bool) -> Result<(), Error> {
        self.comp_group_idx = 0;
        self.compound_idx = 1;
        if self.skip_mode {
            self.compound_type = COMPOUND_AVERAGE;
            return Ok(());
        }
        if !is_compound {
            self.compound_type = if self.interintra {
                if self.wedge_interintra {
                    COMPOUND_WEDGE
                } else {
                    COMPOUND_INTRA
                }
            } else {
                COMPOUND_AVERAGE
            };
            return Ok(());
        }
        let n = tables_defs::WEDGE_BITS[self.mi_size];
        if self.sequence.enable_masked_compound {
            let ctx = self.comp_group_idx_ctx();
            self.comp_group_idx = self.dec.read_symbol(&mut self.cdfs.comp_group_idx[ctx])? as u8;
        }
        self.compound_type = if self.comp_group_idx == 0 {
            if self.sequence.enable_jnt_comp {
                let ctx = self.compound_idx_ctx();
                self.compound_idx = self.dec.read_symbol(&mut self.cdfs.compound_idx[ctx])? as u8;
                if self.compound_idx != 0 {
                    COMPOUND_AVERAGE
                } else {
                    COMPOUND_DISTANCE
                }
            } else {
                COMPOUND_AVERAGE
            }
        } else if n == 0 {
            COMPOUND_DIFFWTD
        } else {
            self.dec
                .read_symbol(&mut self.cdfs.compound_type[self.mi_size])? as u8
        };
        if self.compound_type == COMPOUND_WEDGE {
            self.wedge_index = self
                .dec
                .read_symbol(&mut self.cdfs.wedge_index[self.mi_size])?;
            self.wedge_sign = self.dec.read_literal(1)? as u8;
        } else if self.compound_type == COMPOUND_DIFFWTD {
            self.mask_type = self.dec.read_literal(1)? as u8;
        }
        Ok(())
    }

    /// 8.3.2 (`comp_group_idx`)
    fn comp_group_idx_ctx(&self) -> usize {
        let mut ctx = 0usize;
        if self.avail_u {
            if !self.above_single {
                ctx += usize::from(
                    self.frame.comp_group_idxs[self.frame.idx(self.mi_row - 1, self.mi_col)],
                );
            } else if self.above_ref_frame[0] == ALTREF_FRAME as i8 {
                ctx += 3;
            }
        }
        if self.avail_l {
            if !self.left_single {
                ctx += usize::from(
                    self.frame.comp_group_idxs[self.frame.idx(self.mi_row, self.mi_col - 1)],
                );
            } else if self.left_ref_frame[0] == ALTREF_FRAME as i8 {
                ctx += 3;
            }
        }
        ctx.min(5)
    }

    /// 8.3.2 (`compound_idx`)
    fn compound_idx_ctx(&self) -> usize {
        let fwd = get_relative_dist(
            self.header.order_hints[self.ref_frame[0] as usize],
            self.header.order_hint,
            self.sequence.enable_order_hint,
            self.sequence.order_hint_bits,
        )
        .abs();
        let bck = get_relative_dist(
            self.header.order_hints[self.ref_frame[1] as usize],
            self.header.order_hint,
            self.sequence.enable_order_hint,
            self.sequence.order_hint_bits,
        )
        .abs();
        let mut ctx = if fwd == bck { 3 } else { 0 };
        if self.avail_u {
            if !self.above_single {
                ctx += usize::from(
                    self.frame.compound_idxs[self.frame.idx(self.mi_row - 1, self.mi_col)],
                );
            } else if self.above_ref_frame[0] == ALTREF_FRAME as i8 {
                ctx += 1;
            }
        }
        if self.avail_l {
            if !self.left_single {
                ctx += usize::from(
                    self.frame.compound_idxs[self.frame.idx(self.mi_row, self.mi_col - 1)],
                );
            } else if self.left_ref_frame[0] == ALTREF_FRAME as i8 {
                ctx += 1;
            }
        }
        ctx
    }

    /// 5.11.30
    fn get_mode(&self, ref_list: usize) -> u8 {
        if ref_list == 0 {
            if self.y_mode < NEAREST_NEARESTMV {
                self.y_mode
            } else if matches!(self.y_mode, NEW_NEWMV | NEW_NEARESTMV | NEW_NEARMV) {
                NEWMV
            } else if matches!(self.y_mode, NEAREST_NEARESTMV | NEAREST_NEWMV) {
                NEARESTMV
            } else if matches!(self.y_mode, NEAR_NEARMV | NEAR_NEWMV) {
                NEARMV
            } else {
                GLOBALMV
            }
        } else if matches!(self.y_mode, NEW_NEWMV | NEAREST_NEWMV | NEAR_NEWMV) {
            NEWMV
        } else if matches!(self.y_mode, NEAREST_NEARESTMV | NEW_NEARESTMV) {
            NEARESTMV
        } else if matches!(self.y_mode, NEAR_NEARMV | NEW_NEARMV) {
            NEARMV
        } else {
            GLOBALMV
        }
    }

    /// 5.11.31
    fn read_mv(&mut self, r: usize) -> Result<(), Error> {
        let mv_ctx = if self.use_intrabc {
            MV_INTRABC_CONTEXT
        } else {
            0
        };
        let mv_joint = self.dec.read_symbol(&mut self.cdfs.mv_joint[mv_ctx])?;
        let mut diff = [0i32; 2];
        if mv_joint == MV_JOINT_HZVNZ || mv_joint == MV_JOINT_HNZVNZ {
            diff[0] = self.read_mv_component(mv_ctx, 0)?;
        }
        if mv_joint == MV_JOINT_HNZVZ || mv_joint == MV_JOINT_HNZVNZ {
            diff[1] = self.read_mv_component(mv_ctx, 1)?;
        }
        self.mv[r][0] = self.pred_mv[r][0] + diff[0];
        self.mv[r][1] = self.pred_mv[r][1] + diff[1];
        Ok(())
    }

    /// 5.11.32
    fn read_mv_component(&mut self, mv_ctx: usize, comp: usize) -> Result<i32, Error> {
        let mv_sign = self.dec.read_symbol(&mut self.cdfs.mv_sign[mv_ctx][comp])? != 0;
        let mv_class = self
            .dec
            .read_symbol(&mut self.cdfs.mv_class[mv_ctx][comp])?;
        let mag = if mv_class == MV_CLASS_0 {
            let bit = self
                .dec
                .read_symbol(&mut self.cdfs.mv_class0_bit[mv_ctx][comp])?;
            let fr = if self.header.force_integer_mv {
                3
            } else {
                self.dec
                    .read_symbol(&mut self.cdfs.mv_class0_fr[mv_ctx][comp][bit])?
            };
            let hp = if self.header.allow_high_precision_mv {
                self.dec
                    .read_symbol(&mut self.cdfs.mv_class0_hp[mv_ctx][comp])?
            } else {
                1
            };
            (((bit << 3) | (fr << 1) | hp) + 1) as i32
        } else {
            let mut d = 0i32;
            for i in 0..mv_class {
                let bit = self
                    .dec
                    .read_symbol(&mut self.cdfs.mv_bit[mv_ctx][comp][i])?
                    as i32;
                d |= bit << i;
            }
            let base = CLASS0_SIZE << (mv_class + 2);
            let fr = if self.header.force_integer_mv {
                3
            } else {
                self.dec.read_symbol(&mut self.cdfs.mv_fr[mv_ctx][comp])? as i32
            };
            let hp = if self.header.allow_high_precision_mv {
                self.dec.read_symbol(&mut self.cdfs.mv_hp[mv_ctx][comp])? as i32
            } else {
                1
            };
            base + ((d << 3) | (fr << 1) | hp) + 1
        };
        Ok(if mv_sign { -mag } else { mag })
    }

    /// 5.11.8
    fn intra_segment_id(&mut self) -> Result<(), Error> {
        if self.header.segmentation.is_some() {
            self.read_segment_id()?;
        } else {
            self.segment_id = 0;
        }
        self.lossless = self.header.lossless_array[usize::from(self.segment_id)];
        Ok(())
    }

    /// 5.11.9
    fn read_segment_id(&mut self) -> Result<(), Error> {
        let prev_ul = if self.avail_u && self.avail_l {
            i32::from(self.frame.segment_ids[self.frame.idx(self.mi_row - 1, self.mi_col - 1)])
        } else {
            -1
        };
        let prev_u = if self.avail_u {
            i32::from(self.frame.segment_ids[self.frame.idx(self.mi_row - 1, self.mi_col)])
        } else {
            -1
        };
        let prev_l = if self.avail_l {
            i32::from(self.frame.segment_ids[self.frame.idx(self.mi_row, self.mi_col - 1)])
        } else {
            -1
        };
        let pred = if prev_u == -1 {
            prev_l.max(0)
        } else if prev_l == -1 || prev_ul == prev_u {
            prev_u
        } else {
            prev_l
        };
        if self.skip {
            self.segment_id = pred as u8;
            return Ok(());
        }
        let ctx = if prev_ul < 0 {
            0
        } else if prev_ul == prev_u && prev_ul == prev_l {
            2
        } else if prev_ul == prev_u || prev_ul == prev_l || prev_u == prev_l {
            1
        } else {
            0
        };
        let diff = self.dec.read_symbol(&mut self.cdfs.segment_id[ctx])? as i32;
        let last_active = self
            .header
            .segmentation
            .as_ref()
            .map_or(0, |s| i32::from(s.last_active_seg_id));
        let seg = neg_deinterleave(diff, pred, last_active + 1);
        if seg < 0 || seg > last_active {
            return Err(Error::Invalid(
                "6.10.8: segment_id is outside 0..=LastActiveSegId",
            ));
        }
        self.segment_id = seg as u8;
        Ok(())
    }

    /// 5.11.11
    fn read_skip(&mut self) -> Result<(), Error> {
        let seg_skip = self.header.segmentation.as_ref().is_some_and(|s| {
            s.seg_id_pre_skip && s.feature_enabled[usize::from(self.segment_id)][SEG_LVL_SKIP]
        });
        if seg_skip {
            self.skip = true;
            return Ok(());
        }
        let mut ctx = 0usize;
        if self.avail_u && self.frame.skips[self.frame.idx(self.mi_row - 1, self.mi_col)] {
            ctx += 1;
        }
        if self.avail_l && self.frame.skips[self.frame.idx(self.mi_row, self.mi_col - 1)] {
            ctx += 1;
        }
        self.skip = self.dec.read_symbol(&mut self.cdfs.skip[ctx])? != 0;
        Ok(())
    }

    /// 5.11.12
    fn read_delta_qindex(&mut self) -> Result<(), Error> {
        let sb_size = if self.sequence.use_128x128_superblock {
            BLOCK_128X128
        } else {
            BLOCK_64X64
        };
        if (self.mi_size == sb_size && self.skip) || !self.read_deltas {
            return Ok(());
        }
        let Some(delta_q) = self.header.delta_q else {
            return Ok(());
        };
        let mut abs = self.dec.read_symbol(&mut self.cdfs.delta_q)?;
        if abs == DELTA_Q_SMALL {
            let rem_bits = self.dec.read_literal(3)? + 1;
            let abs_bits = self.dec.read_literal(rem_bits)? as usize;
            abs = abs_bits + (1usize << rem_bits) + 1;
        }
        if abs != 0 {
            let sign = self.dec.read_literal(1)? != 0;
            let reduced = if sign { -(abs as i32) } else { abs as i32 };
            let next = i32::from(self.current_q_index) + (reduced << delta_q.delta_q_res);
            self.current_q_index = next.clamp(1, 255) as u8;
        }
        Ok(())
    }

    /// 5.11.13
    fn read_delta_lf(&mut self) -> Result<(), Error> {
        let sb_size = if self.sequence.use_128x128_superblock {
            BLOCK_128X128
        } else {
            BLOCK_64X64
        };
        if (self.mi_size == sb_size && self.skip) || !self.read_deltas {
            return Ok(());
        }
        let Some(delta_lf) = self.header.delta_lf else {
            return Ok(());
        };
        let count = if delta_lf.delta_lf_multi {
            if self.num_planes > 1 {
                FRAME_LF_COUNT
            } else {
                FRAME_LF_COUNT - 2
            }
        } else {
            1
        };
        for i in 0..count {
            let cdf = if delta_lf.delta_lf_multi {
                &mut self.cdfs.delta_lf_multi[i]
            } else {
                &mut self.cdfs.delta_lf
            };
            let mut abs = self.dec.read_symbol(cdf)?;
            if abs == DELTA_LF_SMALL {
                let n = self.dec.read_literal(3)? + 1;
                let abs_bits = self.dec.read_literal(n)? as usize;
                abs = abs_bits + (1usize << n) + 1;
            }
            if abs != 0 {
                let sign = self.dec.read_literal(1)? != 0;
                let reduced = if sign { -(abs as i32) } else { abs as i32 };
                let next = i32::from(self.delta_lf[i]) + (reduced << delta_lf.delta_lf_res);
                self.delta_lf[i] = next.clamp(-MAX_LOOP_FILTER, MAX_LOOP_FILTER) as i8;
            }
        }
        Ok(())
    }

    /// 5.11.15
    fn read_tx_size(&mut self, allow_select: bool) -> Result<(), Error> {
        if self.lossless {
            self.tx_size = TX_4X4;
            return Ok(());
        }
        let max_rect = tables_defs::MAX_TX_SIZE_RECT[self.mi_size];
        let max_depth = tables_defs::MAX_TX_DEPTH[self.mi_size];
        self.tx_size = max_rect;
        if self.mi_size > BLOCK_4X4 && allow_select && self.header.tx_mode == TX_MODE_SELECT {
            let max_tx_w = tables_defs::TX_WIDTH[max_rect];
            let max_tx_h = tables_defs::TX_HEIGHT[max_rect];
            let above_w = if self.avail_u
                && self.frame.is_inters[self.frame.idx(self.mi_row - 1, self.mi_col)]
            {
                tables_defs::NUM_4X4_BLOCKS_WIDE
                    [self.frame.mi_sizes[self.frame.idx(self.mi_row - 1, self.mi_col)]]
                    * 4
            } else if self.avail_u {
                self.get_above_tx_width(self.mi_row, self.mi_col)
            } else {
                0
            };
            let left_h = if self.avail_l
                && self.frame.is_inters[self.frame.idx(self.mi_row, self.mi_col - 1)]
            {
                tables_defs::NUM_4X4_BLOCKS_HIGH
                    [self.frame.mi_sizes[self.frame.idx(self.mi_row, self.mi_col - 1)]]
                    * 4
            } else if self.avail_l {
                self.get_left_tx_height(self.mi_row, self.mi_col)
            } else {
                0
            };
            let ctx = usize::from(above_w >= max_tx_w) + usize::from(left_h >= max_tx_h);
            let cdf: &mut [u16] = match max_depth {
                4 => &mut self.cdfs.tx_64x64[ctx],
                3 => &mut self.cdfs.tx_32x32[ctx],
                2 => &mut self.cdfs.tx_16x16[ctx],
                _ => &mut self.cdfs.tx_8x8[ctx],
            };
            let tx_depth = self.dec.read_symbol(cdf)?;
            for _ in 0..tx_depth {
                self.tx_size = tables_defs::SPLIT_TX_SIZE[self.tx_size];
            }
        }
        Ok(())
    }

    /// 5.11.16
    fn read_block_tx_size(&mut self) -> Result<(), Error> {
        let bw4 = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size];
        let bh4 = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size];
        if self.header.tx_mode == TX_MODE_SELECT
            && self.mi_size > BLOCK_4X4
            && self.is_inter
            && !self.skip
            && !self.lossless
        {
            let max_tx = tables_defs::MAX_TX_SIZE_RECT[self.mi_size];
            let tx_w4 = tables_defs::TX_WIDTH[max_tx] / MI_SIZE;
            let tx_h4 = tables_defs::TX_HEIGHT[max_tx] / MI_SIZE;
            let mut row = self.mi_row;
            while row < self.mi_row + bh4 {
                let mut col = self.mi_col;
                while col < self.mi_col + bw4 {
                    self.read_var_tx_size(row, col, max_tx, 0)?;
                    col += tx_w4;
                }
                row += tx_h4;
            }
        } else {
            self.read_tx_size(!self.skip || !self.is_inter)?;
            for row in self.mi_row..(self.mi_row + bh4) {
                for col in self.mi_col..(self.mi_col + bw4) {
                    let idx = self.frame.idx(row, col);
                    self.frame.inter_tx_sizes[idx] = self.tx_size;
                }
            }
        }
        Ok(())
    }

    /// 5.11.17
    fn read_var_tx_size(
        &mut self,
        row: usize,
        col: usize,
        tx_sz: usize,
        depth: usize,
    ) -> Result<(), Error> {
        if row >= self.frame.mi_rows || col >= self.frame.mi_cols {
            return Ok(());
        }
        let txfm_split = if tx_sz == TX_4X4 || depth == MAX_VARTX_DEPTH {
            false
        } else {
            let above = self.get_above_tx_width(row, col) < tables_defs::TX_WIDTH[tx_sz];
            let left = self.get_left_tx_height(row, col) < tables_defs::TX_HEIGHT[tx_sz];
            let bw = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size] * 4;
            let bh = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size] * 4;
            let size = 64.min(bw.max(bh));
            let max_tx = find_tx_size(size, size);
            let sqr_up = tables_defs::TX_SIZE_SQR_UP[tx_sz];
            let ctx = usize::from(sqr_up != max_tx) * 3
                + (TX_SIZES - 1 - max_tx) * 6
                + usize::from(above)
                + usize::from(left);
            self.dec.read_symbol(&mut self.cdfs.txfm_split[ctx])? != 0
        };
        let w4 = tables_defs::TX_WIDTH[tx_sz] / MI_SIZE;
        let h4 = tables_defs::TX_HEIGHT[tx_sz] / MI_SIZE;
        if txfm_split {
            let sub = tables_defs::SPLIT_TX_SIZE[tx_sz];
            let step_w = tables_defs::TX_WIDTH[sub] / MI_SIZE;
            let step_h = tables_defs::TX_HEIGHT[sub] / MI_SIZE;
            let mut i = 0;
            while i < h4 {
                let mut j = 0;
                while j < w4 {
                    self.read_var_tx_size(row + i, col + j, sub, depth + 1)?;
                    j += step_w;
                }
                i += step_h;
            }
        } else {
            for i in 0..h4 {
                for j in 0..w4 {
                    let idx = self.frame.idx(row + i, col + j);
                    self.frame.inter_tx_sizes[idx] = tx_sz;
                }
            }
            self.tx_size = tx_sz;
        }
        Ok(())
    }

    /// 8.3.2 (`get_above_tx_width`)
    fn get_above_tx_width(&self, row: usize, col: usize) -> usize {
        if row == self.mi_row {
            if !self.avail_u {
                return 64;
            }
            let idx = self.frame.idx(row - 1, col);
            if self.frame.skips[idx] && self.frame.is_inters[idx] {
                return tables_defs::NUM_4X4_BLOCKS_WIDE[self.frame.mi_sizes[idx]] * 4;
            }
        }
        tables_defs::TX_WIDTH[self.frame.inter_tx_sizes[self.frame.idx(row - 1, col)]]
    }

    /// 8.3.2 (`get_left_tx_height`)
    fn get_left_tx_height(&self, row: usize, col: usize) -> usize {
        if col == self.mi_col {
            if !self.avail_l {
                return 64;
            }
            let idx = self.frame.idx(row, col - 1);
            if self.frame.skips[idx] && self.frame.is_inters[idx] {
                return tables_defs::NUM_4X4_BLOCKS_HIGH[self.frame.mi_sizes[idx]] * 4;
            }
        }
        tables_defs::TX_HEIGHT[self.frame.inter_tx_sizes[self.frame.idx(row, col - 1)]]
    }

    /// 5.11.24
    fn filter_intra_mode_info(&mut self) -> Result<(), Error> {
        self.use_filter_intra = false;
        let bw = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size] * 4;
        let bh = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size] * 4;
        if self.sequence.enable_filter_intra
            && self.y_mode == DC_PRED
            && self.palette_size_y == 0
            && bw.max(bh) <= 32
        {
            self.use_filter_intra = self
                .dec
                .read_symbol(&mut self.cdfs.filter_intra[self.mi_size])?
                != 0;
            if self.use_filter_intra {
                self.filter_intra_mode = self.dec.read_symbol(&mut self.cdfs.filter_intra_mode)?;
            }
        }
        Ok(())
    }

    /// 5.11.33
    fn compute_prediction(&mut self) -> Result<(), Error> {
        if !self.is_inter {
            return Ok(());
        }
        let sb_mask = if self.sequence.use_128x128_superblock {
            31
        } else {
            15
        };
        let sub_row = self.mi_row & sb_mask;
        let sub_col = self.mi_col & sb_mask;
        let is_inter_intra = self.ref_frame[1] == INTRA_FRAME;
        let block = InterBlockParams {
            mi_row: self.mi_row,
            mi_col: self.mi_col,
            mi_size: self.mi_size,
            avail_u: self.avail_u,
            avail_l: self.avail_l,
            y_mode: self.y_mode,
            motion_mode: self.motion_mode,
            use_intrabc: self.use_intrabc,
            interintra: self.interintra,
            interintra_mode: self.interintra_mode,
            wedge_interintra: self.wedge_interintra,
            compound_type: self.compound_type,
            wedge_index: self.wedge_index,
            wedge_sign: self.wedge_sign,
            mask_type: self.mask_type,
            mv0: self.mv[0],
            warp_samples: &self.warp_samples,
        };
        let mut pred_state = InterPredState::default();
        let planes = 1 + 2 * usize::from(self.has_chroma);

        for plane in 0..planes {
            let plane_sz = self.get_plane_residual_size(self.mi_size, plane);
            let num4x4_w = tables_defs::NUM_4X4_BLOCKS_WIDE[plane_sz];
            let num4x4_h = tables_defs::NUM_4X4_BLOCKS_HIGH[plane_sz];
            let sub_x = usize::from(plane > 0 && self.sequence.color_config.subsampling_x);
            let sub_y = usize::from(plane > 0 && self.sequence.color_config.subsampling_y);
            let base_x = (self.mi_col >> sub_x) * MI_SIZE;
            let base_y = (self.mi_row >> sub_y) * MI_SIZE;

            if is_inter_intra {
                let mode = match self.interintra_mode {
                    II_DC_PRED => DC_PRED,
                    II_V_PRED => V_PRED,
                    II_H_PRED => H_PRED,
                    _ => SMOOTH_PRED,
                };
                let max_x = ((self.frame.mi_cols * MI_SIZE) >> sub_x) - 1;
                let max_y = ((self.frame.mi_rows * MI_SIZE) >> sub_y) - 1;
                let params = IntraPredParams {
                    plane,
                    x: base_x,
                    y: base_y,
                    have_left: if plane == 0 {
                        self.avail_l
                    } else {
                        self.avail_l_chroma
                    },
                    have_above: if plane == 0 {
                        self.avail_u
                    } else {
                        self.avail_u_chroma
                    },
                    have_above_right: self.block_decoded[plane][sub_row >> sub_y]
                        [(sub_col >> sub_x) + num4x4_w + 1],
                    have_below_left: self.block_decoded[plane][(sub_row >> sub_y) + num4x4_h + 1]
                        [sub_col >> sub_x],
                    mode,
                    log2_w: MI_SIZE_LOG2 + tables_defs::MI_WIDTH_LOG2[plane_sz],
                    log2_h: MI_SIZE_LOG2 + tables_defs::MI_HEIGHT_LOG2[plane_sz],
                    max_x,
                    max_y,
                    bit_depth: self.sequence.color_config.bit_depth,
                    angle_delta: 0,
                    enable_intra_edge_filter: self.sequence.enable_intra_edge_filter,
                    filter_type: self.get_filter_type(plane),
                    use_filter_intra: false,
                    filter_intra_mode: 0,
                };
                let stride = self.frame.plane_stride[plane];
                predict_intra(&mut self.frame.curr_frame[plane], stride, &params);
            }

            let mut cand_row = (self.mi_row >> sub_y) << sub_y;
            let mut cand_col = (self.mi_col >> sub_x) << sub_x;
            let mut pred_w = (tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size] * 4) >> sub_x;
            let mut pred_h = (tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size] * 4) >> sub_y;
            if self.some_use_intra(cand_row, cand_col, num4x4_w << sub_x, num4x4_h << sub_y) {
                pred_w = num4x4_w * 4;
                pred_h = num4x4_h * 4;
                cand_row = self.mi_row;
                cand_col = self.mi_col;
            }
            let mut r = 0;
            let mut y = 0;
            while y < num4x4_h * 4 {
                let mut c = 0;
                let mut x = 0;
                while x < num4x4_w * 4 {
                    predict_inter(
                        self.sequence,
                        self.header,
                        self.refs,
                        self.frame,
                        &block,
                        &mut pred_state,
                        (
                            plane,
                            base_x + x,
                            base_y + y,
                            pred_w,
                            pred_h,
                            cand_row + r,
                            cand_col + c,
                        ),
                    )?;
                    c += 1;
                    x += pred_w;
                }
                r += 1;
                y += pred_h;
            }
        }
        Ok(())
    }

    fn some_use_intra(&self, cand_row: usize, cand_col: usize, w4: usize, h4: usize) -> bool {
        for r in 0..h4 {
            for c in 0..w4 {
                if self.frame.ref_frames[self.frame.idx(cand_row + r, cand_col + c)][0]
                    == INTRA_FRAME
                {
                    return true;
                }
            }
        }
        false
    }

    /// 5.11.34
    fn residual(&mut self) -> Result<(), Error> {
        let bw = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size] * 4;
        let bh = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size] * 4;
        let width_chunks = 1.max(bw >> 6);
        let height_chunks = 1.max(bh >> 6);
        let mi_size_chunk = if width_chunks > 1 || height_chunks > 1 {
            BLOCK_64X64
        } else {
            self.mi_size
        };
        let planes = 1 + 2 * usize::from(self.has_chroma);
        for chunk_y in 0..height_chunks {
            for chunk_x in 0..width_chunks {
                for plane in 0..planes {
                    self.residual_plane(plane, mi_size_chunk, chunk_x, chunk_y)?;
                }
            }
        }
        Ok(())
    }

    fn residual_plane(
        &mut self,
        plane: usize,
        mi_size_chunk: usize,
        chunk_x: usize,
        chunk_y: usize,
    ) -> Result<(), Error> {
        let tx_sz = if self.lossless {
            TX_4X4
        } else {
            self.get_tx_size(plane, self.tx_size)
        };
        let step_x = tables_defs::TX_WIDTH[tx_sz] >> 2;
        let step_y = tables_defs::TX_HEIGHT[tx_sz] >> 2;
        let plane_sz = self.get_plane_residual_size(mi_size_chunk, plane);
        let num4x4_w = tables_defs::NUM_4X4_BLOCKS_WIDE[plane_sz];
        let num4x4_h = tables_defs::NUM_4X4_BLOCKS_HIGH[plane_sz];
        let sub_x = usize::from(plane > 0 && self.sequence.color_config.subsampling_x);
        let sub_y = usize::from(plane > 0 && self.sequence.color_config.subsampling_y);
        if self.is_inter && !self.lossless && plane == 0 {
            let base_x = ((self.mi_col + (chunk_x << 4)) >> sub_x) * MI_SIZE;
            let base_y = ((self.mi_row + (chunk_y << 4)) >> sub_y) * MI_SIZE;
            self.transform_tree(base_x, base_y, num4x4_w * 4, num4x4_h * 4)?;
        } else {
            let base_x = (self.mi_col >> sub_x) * MI_SIZE;
            let base_y = (self.mi_row >> sub_y) * MI_SIZE;
            let mut y = 0;
            while y < num4x4_h {
                let mut x = 0;
                while x < num4x4_w {
                    self.transform_block(
                        plane,
                        base_x,
                        base_y,
                        tx_sz,
                        x + ((chunk_x << 4) >> sub_x),
                        y + ((chunk_y << 4) >> sub_y),
                    )?;
                    x += step_x;
                }
                y += step_y;
            }
        }
        Ok(())
    }

    /// 5.11.35
    fn transform_block(
        &mut self,
        plane: usize,
        base_x: usize,
        base_y: usize,
        tx_sz: usize,
        x: usize,
        y: usize,
    ) -> Result<(), Error> {
        let start_x = base_x + 4 * x;
        let start_y = base_y + 4 * y;
        let sub_x = usize::from(plane > 0 && self.sequence.color_config.subsampling_x);
        let sub_y = usize::from(plane > 0 && self.sequence.color_config.subsampling_y);
        let max_x = (self.frame.mi_cols * MI_SIZE) >> sub_x;
        let max_y = (self.frame.mi_rows * MI_SIZE) >> sub_y;
        if start_x >= max_x || start_y >= max_y {
            return Ok(());
        }
        let row = (start_y << sub_y) >> MI_SIZE_LOG2;
        let col = (start_x << sub_x) >> MI_SIZE_LOG2;
        let sb_mask = if self.sequence.use_128x128_superblock {
            31
        } else {
            15
        };
        let sub_row = row & sb_mask;
        let sub_col = col & sb_mask;
        let step_x = tables_defs::TX_WIDTH[tx_sz] >> MI_SIZE_LOG2;
        let step_y = tables_defs::TX_HEIGHT[tx_sz] >> MI_SIZE_LOG2;

        if !self.is_inter {
            self.predict_intra_block(
                plane,
                (start_x, start_y),
                (x, y),
                tx_sz,
                (sub_row, sub_col),
                (max_x, max_y),
            );
            if plane == 0 {
                self.max_luma_w = start_x + step_x * 4;
                self.max_luma_h = start_y + step_y * 4;
            }
        }
        if !self.skip {
            let eob = self.coeffs(plane, start_x, start_y, tx_sz)?;
            if eob > 0 {
                self.reconstruct_block(plane, start_x, start_y, tx_sz)?;
            }
        }
        let lf_stride = self.frame.lf_tx_stride[plane];
        for i in 0..step_y {
            let lf_row = ((row >> sub_y) + i) * lf_stride + (col >> sub_x);
            for j in 0..step_x {
                self.frame.loopfilter_tx_sizes[plane][lf_row + j] = tx_sz as u8;
                self.block_decoded[plane][(sub_row >> sub_y) + i + 1][(sub_col >> sub_x) + j + 1] =
                    true;
            }
        }
        Ok(())
    }

    fn predict_intra_block(
        &mut self,
        plane: usize,
        (start_x, start_y): (usize, usize),
        (x, y): (usize, usize),
        tx_sz: usize,
        (sub_row, sub_col): (usize, usize),
        (max_x, max_y): (usize, usize),
    ) {
        let sub_x = usize::from(plane > 0 && self.sequence.color_config.subsampling_x);
        let sub_y = usize::from(plane > 0 && self.sequence.color_config.subsampling_y);
        let step_x = tables_defs::TX_WIDTH[tx_sz] >> MI_SIZE_LOG2;
        let step_y = tables_defs::TX_HEIGHT[tx_sz] >> MI_SIZE_LOG2;
        let stride = self.frame.plane_stride[plane];
        if (plane == 0 && self.palette_size_y > 0) || (plane > 0 && self.palette_size_uv > 0) {
            let palette = match plane {
                0 => &self.palette_colors_y,
                1 => &self.palette_colors_u,
                _ => &self.palette_colors_v,
            };
            let map = if plane == 0 {
                &self.color_map_y
            } else {
                &self.color_map_uv
            };
            predict_palette(
                &mut self.frame.curr_frame[plane],
                stride,
                (start_x, start_y),
                (x, y),
                tx_sz,
                palette,
                map,
            );
            return;
        }
        let is_cfl = plane > 0 && self.uv_mode == UV_CFL_PRED;
        let mode = if plane == 0 {
            self.y_mode
        } else if is_cfl {
            DC_PRED
        } else {
            self.uv_mode
        };
        let params = IntraPredParams {
            plane,
            x: start_x,
            y: start_y,
            have_left: (if plane == 0 {
                self.avail_l
            } else {
                self.avail_l_chroma
            }) || x > 0,
            have_above: (if plane == 0 {
                self.avail_u
            } else {
                self.avail_u_chroma
            }) || y > 0,
            have_above_right: self.block_decoded[plane][sub_row >> sub_y]
                [(sub_col >> sub_x) + step_x + 1],
            have_below_left: self.block_decoded[plane][(sub_row >> sub_y) + step_y + 1]
                [sub_col >> sub_x],
            mode,
            log2_w: tables_defs::TX_WIDTH_LOG2[tx_sz],
            log2_h: tables_defs::TX_HEIGHT_LOG2[tx_sz],
            max_x: max_x - 1,
            max_y: max_y - 1,
            bit_depth: self.sequence.color_config.bit_depth,
            angle_delta: if plane == 0 {
                self.angle_delta_y
            } else {
                self.angle_delta_uv
            },
            enable_intra_edge_filter: self.sequence.enable_intra_edge_filter,
            filter_type: self.get_filter_type(plane),
            use_filter_intra: self.use_filter_intra,
            filter_intra_mode: self.filter_intra_mode,
        };
        predict_intra(&mut self.frame.curr_frame[plane], stride, &params);
        if is_cfl {
            let (luma_part, chroma_part) = self.frame.curr_frame.split_at_mut(plane);
            let alpha = if plane == 1 {
                self.cfl_alpha_u
            } else {
                self.cfl_alpha_v
            };
            predict_chroma_from_luma(
                &luma_part[0],
                self.frame.plane_stride[0],
                &mut chroma_part[0],
                stride,
                &CflParams {
                    start_x,
                    start_y,
                    tx_sz,
                    sub_x,
                    sub_y,
                    max_luma_w: self.max_luma_w,
                    max_luma_h: self.max_luma_h,
                    alpha,
                    bit_depth: self.sequence.color_config.bit_depth,
                },
            );
        }
    }

    /// 7.11.2.8 (`get_filter_type`)
    fn get_filter_type(&self, plane: usize) -> bool {
        let sub_x = self.sequence.color_config.subsampling_x;
        let sub_y = self.sequence.color_config.subsampling_y;
        let avail_u = if plane == 0 {
            self.avail_u
        } else {
            self.avail_u_chroma
        };
        let above_smooth = if avail_u {
            let mut r = self.mi_row - 1;
            let mut c = self.mi_col;
            if plane > 0 {
                if sub_x && (self.mi_col & 1) == 0 {
                    c += 1;
                }
                if sub_y && (self.mi_row & 1) != 0 {
                    r -= 1;
                }
            }
            self.is_smooth(r, c, plane)
        } else {
            false
        };
        let avail_l = if plane == 0 {
            self.avail_l
        } else {
            self.avail_l_chroma
        };
        let left_smooth = if avail_l {
            let mut r = self.mi_row;
            let mut c = self.mi_col - 1;
            if plane > 0 {
                if sub_x && (self.mi_col & 1) != 0 {
                    c -= 1;
                }
                if sub_y && (self.mi_row & 1) == 0 {
                    r += 1;
                }
            }
            self.is_smooth(r, c, plane)
        } else {
            false
        };
        above_smooth || left_smooth
    }

    fn is_smooth(&self, r: usize, c: usize, plane: usize) -> bool {
        let idx = self.frame.idx(r, c);
        let mode = if plane == 0 {
            self.frame.y_modes[idx]
        } else {
            if self.frame.is_inters[idx] {
                return false;
            }
            self.frame.uv_modes[idx]
        };
        matches!(mode, SMOOTH_PRED | SMOOTH_V_PRED | SMOOTH_H_PRED)
    }

    /// 7.12.1, 7.12.2, 7.12.3
    fn reconstruct_block(
        &mut self,
        plane: usize,
        start_x: usize,
        start_y: usize,
        tx_sz: usize,
    ) -> Result<(), Error> {
        let plane_tx_type = self.compute_tx_type(plane, tx_sz, start_x >> 2, start_y >> 2);
        let bit_depth = self.sequence.color_config.bit_depth;
        let qindex = self.get_qindex(false);
        let q = &self.header.quantization;
        let dc_quant = match plane {
            0 => dc_q(qindex + q.delta_q_y_dc, bit_depth),
            1 => dc_q(qindex + q.delta_q_u_dc, bit_depth),
            _ => dc_q(qindex + q.delta_q_v_dc, bit_depth),
        };
        let ac_quant = match plane {
            0 => ac_q(qindex, bit_depth),
            1 => ac_q(qindex + q.delta_q_u_ac, bit_depth),
            _ => ac_q(qindex + q.delta_q_v_ac, bit_depth),
        };
        let qm_level = q
            .qmatrix
            .map(|_| self.header.seg_qm_level[plane][usize::from(self.segment_id)]);
        let params = ReconstructParams {
            plane,
            x: start_x,
            y: start_y,
            tx_sz,
            plane_tx_type,
            lossless: self.lossless,
            bit_depth,
            dc_quant,
            ac_quant,
            qm_level,
        };
        let stride = self.frame.plane_stride[plane];
        reconstruct(
            &mut self.frame.curr_frame[plane],
            stride,
            &self.quant,
            &params,
        )
    }

    /// 7.12.1 (`get_qindex`)
    fn get_qindex(&self, ignore_delta_q: bool) -> i32 {
        let seg = usize::from(self.segment_id);
        let base = if !ignore_delta_q && self.header.delta_q.is_some() {
            i32::from(self.current_q_index)
        } else {
            i32::from(self.header.quantization.base_q_idx)
        };
        match &self.header.segmentation {
            Some(s) if s.feature_enabled[seg][SEG_LVL_ALT_Q] => {
                (base + s.feature_data[seg][SEG_LVL_ALT_Q]).clamp(0, 255)
            }
            _ => base,
        }
    }

    /// 5.11.36
    fn transform_tree(
        &mut self,
        start_x: usize,
        start_y: usize,
        w: usize,
        h: usize,
    ) -> Result<(), Error> {
        if start_x >= self.frame.mi_cols * MI_SIZE || start_y >= self.frame.mi_rows * MI_SIZE {
            return Ok(());
        }
        let row = start_y >> MI_SIZE_LOG2;
        let col = start_x >> MI_SIZE_LOG2;
        let luma_tx = self.frame.inter_tx_sizes[self.frame.idx(row, col)];
        let luma_w = tables_defs::TX_WIDTH[luma_tx];
        let luma_h = tables_defs::TX_HEIGHT[luma_tx];
        if w <= luma_w && h <= luma_h {
            let tx_sz = find_tx_size(w, h);
            self.transform_block(0, start_x, start_y, tx_sz, 0, 0)?;
        } else if w > h {
            self.transform_tree(start_x, start_y, w / 2, h)?;
            self.transform_tree(start_x + w / 2, start_y, w / 2, h)?;
        } else if w < h {
            self.transform_tree(start_x, start_y, w, h / 2)?;
            self.transform_tree(start_x, start_y + h / 2, w, h / 2)?;
        } else {
            self.transform_tree(start_x, start_y, w / 2, h / 2)?;
            self.transform_tree(start_x + w / 2, start_y, w / 2, h / 2)?;
            self.transform_tree(start_x, start_y + h / 2, w / 2, h / 2)?;
            self.transform_tree(start_x + w / 2, start_y + h / 2, w / 2, h / 2)?;
        }
        Ok(())
    }

    /// 5.11.37
    fn get_tx_size(&self, plane: usize, tx_sz: usize) -> usize {
        if plane == 0 {
            return tx_sz;
        }
        let uv_tx =
            tables_defs::MAX_TX_SIZE_RECT[self.get_plane_residual_size(self.mi_size, plane)];
        let w = tables_defs::TX_WIDTH[uv_tx];
        let h = tables_defs::TX_HEIGHT[uv_tx];
        if w == 64 || h == 64 {
            if w == 16 {
                return TX_16X32;
            }
            if h == 16 {
                return TX_32X16;
            }
            return TX_32X32;
        }
        uv_tx
    }

    /// 5.11.38
    fn get_plane_residual_size(&self, subsize: usize, plane: usize) -> usize {
        let sub_x = usize::from(plane > 0 && self.sequence.color_config.subsampling_x);
        let sub_y = usize::from(plane > 0 && self.sequence.color_config.subsampling_y);
        tables_defs::SUBSAMPLED_SIZE[subsize][sub_x][sub_y]
    }

    /// 5.11.39
    fn coeffs(
        &mut self,
        plane: usize,
        start_x: usize,
        start_y: usize,
        tx_sz: usize,
    ) -> Result<usize, Error> {
        let x4 = start_x >> 2;
        let y4 = start_y >> 2;
        let w4 = tables_defs::TX_WIDTH[tx_sz] >> 2;
        let h4 = tables_defs::TX_HEIGHT[tx_sz] >> 2;
        let tx_sz_ctx =
            (tables_defs::TX_SIZE_SQR[tx_sz] + tables_defs::TX_SIZE_SQR_UP[tx_sz] + 1) >> 1;
        let ptype = usize::from(plane > 0);
        let seg_eob = if tx_sz == TX_16X64 || tx_sz == TX_64X16 {
            512
        } else {
            1024.min(tables_defs::TX_WIDTH[tx_sz] * tables_defs::TX_HEIGHT[tx_sz])
        };
        self.quant[..seg_eob].fill(0);

        let all_zero_ctx = self.all_zero_ctx(plane, tx_sz, x4, y4, w4, h4);
        let all_zero = self
            .dec
            .read_symbol(&mut self.cdfs.txb_skip[tx_sz_ctx][all_zero_ctx])?
            != 0;
        let mut eob = 0usize;
        let mut cul_level = 0i32;
        let mut dc_category = 0u8;

        if all_zero {
            if plane == 0 {
                for j in 0..h4 {
                    for i in 0..w4 {
                        let idx = self.frame.idx(y4 + j, x4 + i);
                        self.frame.tx_types[idx] = DCT_DCT;
                    }
                }
            }
        } else {
            if plane == 0 {
                self.transform_type(x4, y4, tx_sz)?;
            }
            let plane_tx_type = self.compute_tx_type(plane, tx_sz, x4, y4);
            let scan = get_scan(tx_sz, plane_tx_type);
            eob = self.read_eob(tx_sz, tx_sz_ctx, ptype, plane_tx_type)?;
            self.read_coeff_levels(tx_sz, tx_sz_ctx, ptype, plane_tx_type, scan, eob)?;
            (cul_level, dc_category) =
                self.read_coeff_signs_and_golomb(plane, (x4, y4, w4, h4), scan, eob)?;
            cul_level = cul_level.min(63);
        }

        for i in 0..w4 {
            self.above_level_ctx[plane][x4 + i] = cul_level as u8;
            self.above_dc_ctx[plane][x4 + i] = dc_category;
        }
        for i in 0..h4 {
            self.left_level_ctx[plane][y4 + i] = cul_level as u8;
            self.left_dc_ctx[plane][y4 + i] = dc_category;
        }
        Ok(eob)
    }

    /// 8.3.2 (`all_zero`)
    fn all_zero_ctx(
        &self,
        plane: usize,
        tx_sz: usize,
        x4: usize,
        y4: usize,
        w4: usize,
        h4: usize,
    ) -> usize {
        let sub_x = usize::from(plane > 0 && self.sequence.color_config.subsampling_x);
        let sub_y = usize::from(plane > 0 && self.sequence.color_config.subsampling_y);
        let max_x4 = self.frame.mi_cols >> sub_x;
        let max_y4 = self.frame.mi_rows >> sub_y;
        let w = tables_defs::TX_WIDTH[tx_sz];
        let h = tables_defs::TX_HEIGHT[tx_sz];
        let bsize = self.get_plane_residual_size(self.mi_size, plane);
        let bw = tables_defs::NUM_4X4_BLOCKS_WIDE[bsize] * 4;
        let bh = tables_defs::NUM_4X4_BLOCKS_HIGH[bsize] * 4;

        if plane == 0 {
            let mut top = 0u8;
            let mut left = 0u8;
            for k in 0..w4 {
                if x4 + k < max_x4 {
                    top = top.max(self.above_level_ctx[plane][x4 + k]);
                }
            }
            for k in 0..h4 {
                if y4 + k < max_y4 {
                    left = left.max(self.left_level_ctx[plane][y4 + k]);
                }
            }
            if bw == w && bh == h {
                0
            } else if top == 0 && left == 0 {
                1
            } else if top == 0 || left == 0 {
                2 + usize::from(top.max(left) > 3)
            } else if top.max(left) <= 3 {
                4
            } else if top.min(left) <= 3 {
                5
            } else {
                6
            }
        } else {
            let mut above = 0u8;
            let mut left = 0u8;
            for i in 0..w4 {
                if x4 + i < max_x4 {
                    above |= self.above_level_ctx[plane][x4 + i] | self.above_dc_ctx[plane][x4 + i];
                }
            }
            for i in 0..h4 {
                if y4 + i < max_y4 {
                    left |= self.left_level_ctx[plane][y4 + i] | self.left_dc_ctx[plane][y4 + i];
                }
            }
            let mut ctx = usize::from(above != 0) + usize::from(left != 0) + 7;
            if bw * bh > w * h {
                ctx += 3;
            }
            ctx
        }
    }

    /// 5.11.39, 8.3.2 (`eob_pt_*`, `eob_extra`)
    fn read_eob(
        &mut self,
        tx_sz: usize,
        tx_sz_ctx: usize,
        ptype: usize,
        plane_tx_type: u8,
    ) -> Result<usize, Error> {
        let eob_multisize = tables_defs::TX_WIDTH_LOG2[tx_sz].min(5)
            + tables_defs::TX_HEIGHT_LOG2[tx_sz].min(5)
            - 4;
        let ctx = usize::from(get_tx_class(plane_tx_type) != TX_CLASS_2D);
        let eob_pt = match eob_multisize {
            0 => self.dec.read_symbol(&mut self.cdfs.eob_pt_16[ptype][ctx])? + 1,
            1 => self.dec.read_symbol(&mut self.cdfs.eob_pt_32[ptype][ctx])? + 1,
            2 => self.dec.read_symbol(&mut self.cdfs.eob_pt_64[ptype][ctx])? + 1,
            3 => {
                self.dec
                    .read_symbol(&mut self.cdfs.eob_pt_128[ptype][ctx])?
                    + 1
            }
            4 => {
                self.dec
                    .read_symbol(&mut self.cdfs.eob_pt_256[ptype][ctx])?
                    + 1
            }
            5 => self.dec.read_symbol(&mut self.cdfs.eob_pt_512[ptype])? + 1,
            _ => self.dec.read_symbol(&mut self.cdfs.eob_pt_1024[ptype])? + 1,
        };
        let mut eob = if eob_pt < 2 {
            eob_pt
        } else {
            (1usize << (eob_pt - 2)) + 1
        };
        if eob_pt >= 3 {
            let eob_shift = eob_pt - 3;
            if self
                .dec
                .read_symbol(&mut self.cdfs.eob_extra[tx_sz_ctx][ptype][eob_pt - 3])?
                != 0
            {
                eob += 1 << eob_shift;
            }
            for i in 1..(eob_pt - 2) {
                let shift = (eob_pt - 2) - 1 - i;
                if self.dec.read_literal(1)? != 0 {
                    eob += 1 << shift;
                }
            }
        }
        Ok(eob)
    }

    /// 5.11.39, 8.3.2 (`coeff_base_eob`, `coeff_base`, `coeff_br`)
    fn read_coeff_levels(
        &mut self,
        tx_sz: usize,
        tx_sz_ctx: usize,
        ptype: usize,
        plane_tx_type: u8,
        scan: &[u16],
        eob: usize,
    ) -> Result<(), Error> {
        let tx_class = get_tx_class(plane_tx_type);
        let adj_tx_sz = tables_defs::ADJUSTED_TX_SIZE[tx_sz];
        let bwl = tables_defs::TX_WIDTH_LOG2[adj_tx_sz];
        let br_tx_sz = tx_sz_ctx.min(TX_32X32);
        for c in (0..eob).rev() {
            let pos = usize::from(scan[c]);
            let mut level = if c == eob - 1 {
                let ctx = get_coeff_base_eob_ctx(adj_tx_sz, bwl, c);
                self.dec
                    .read_symbol(&mut self.cdfs.coeff_base_eob[tx_sz_ctx][ptype][ctx])?
                    as i32
                    + 1
            } else {
                let ctx = self.get_coeff_base_ctx(tx_sz, adj_tx_sz, bwl, tx_class, pos);
                self.dec
                    .read_symbol(&mut self.cdfs.coeff_base[tx_sz_ctx][ptype][ctx])?
                    as i32
            };
            if level > NUM_BASE_LEVELS {
                let br_ctx = self.get_coeff_br_ctx(adj_tx_sz, bwl, tx_class, pos);
                for _ in 0..(COEFF_BASE_RANGE as usize / (BR_CDF_SIZE - 1)) {
                    let br = self
                        .dec
                        .read_symbol(&mut self.cdfs.coeff_br[br_tx_sz][ptype][br_ctx])?;
                    level += br as i32;
                    if br < BR_CDF_SIZE - 1 {
                        break;
                    }
                }
            }
            self.quant[pos] = level;
        }
        Ok(())
    }

    /// 8.3.2 (`get_coeff_base_ctx`, `isEob == 0`)
    fn get_coeff_base_ctx(
        &self,
        tx_sz: usize,
        adj_tx_sz: usize,
        bwl: usize,
        tx_class: usize,
        pos: usize,
    ) -> usize {
        let width = (1usize << bwl) as isize;
        let height = tables_defs::TX_HEIGHT[adj_tx_sz] as isize;
        let row = (pos >> bwl) as isize;
        let col = (pos - ((row as usize) << bwl)) as isize;
        let mut mag = 0i32;
        for idx in 0..SIG_REF_DIFF_OFFSET_NUM {
            let ref_row = row + isize::from(tables_defs::SIG_REF_DIFF_OFFSET[tx_class][idx][0]);
            let ref_col = col + isize::from(tables_defs::SIG_REF_DIFF_OFFSET[tx_class][idx][1]);
            if ref_row >= 0 && ref_col >= 0 && ref_row < height && ref_col < width {
                let q = self.quant[((ref_row as usize) << bwl) + ref_col as usize];
                mag += q.abs().min(3);
            }
        }
        let ctx = ((mag + 1) >> 1).min(4) as usize;
        if tx_class == TX_CLASS_2D {
            if row == 0 && col == 0 {
                return 0;
            }
            return ctx
                + tables_defs::COEFF_BASE_CTX_OFFSET[tx_sz][(row as usize).min(4)]
                    [(col as usize).min(4)];
        }
        let idx = if tx_class == TX_CLASS_VERT { row } else { col } as usize;
        ctx + tables_defs::COEFF_BASE_POS_CTX_OFFSET[idx.min(2)]
    }

    /// 8.3.2 (`coeff_br`)
    fn get_coeff_br_ctx(&self, adj_tx_sz: usize, bwl: usize, tx_class: usize, pos: usize) -> usize {
        let txw = tables_defs::TX_WIDTH[adj_tx_sz] as isize;
        let txh = tables_defs::TX_HEIGHT[adj_tx_sz] as isize;
        let row = (pos >> bwl) as isize;
        let col = (pos - ((row as usize) << bwl)) as isize;
        let mut mag = 0i32;
        for idx in 0..3 {
            let ref_row =
                row + isize::from(tables_defs::MAG_REF_OFFSET_WITH_TX_CLASS[tx_class][idx][0]);
            let ref_col =
                col + isize::from(tables_defs::MAG_REF_OFFSET_WITH_TX_CLASS[tx_class][idx][1]);
            if ref_row >= 0 && ref_col >= 0 && ref_row < txh && ref_col < txw {
                let q = self.quant[(ref_row * txw + ref_col) as usize];
                mag += q.min(COEFF_BASE_RANGE + NUM_BASE_LEVELS + 1);
            }
        }
        let mag = ((mag + 1) >> 1).min(6) as usize;
        if pos == 0 {
            mag
        } else if tx_class == TX_CLASS_2D {
            mag + if row < 2 && col < 2 { 7 } else { 14 }
        } else if tx_class == TX_CLASS_HORIZ {
            mag + if col == 0 { 7 } else { 14 }
        } else {
            mag + if row == 0 { 7 } else { 14 }
        }
    }

    /// 5.11.39, 8.3.2 (`dc_sign`, golomb)
    fn read_coeff_signs_and_golomb(
        &mut self,
        plane: usize,
        (x4, y4, w4, h4): (usize, usize, usize, usize),
        scan: &[u16],
        eob: usize,
    ) -> Result<(i32, u8), Error> {
        let ptype = usize::from(plane > 0);
        let mut cul_level = 0i32;
        let mut dc_category = 0u8;
        for (c, &pos_u16) in scan.iter().enumerate().take(eob) {
            let pos = usize::from(pos_u16);
            let sign = if self.quant[pos] == 0 {
                false
            } else if c == 0 {
                let ctx = self.dc_sign_ctx(plane, x4, y4, w4, h4);
                self.dec.read_symbol(&mut self.cdfs.dc_sign[ptype][ctx])? != 0
            } else {
                self.dec.read_literal(1)? != 0
            };
            if self.quant[pos] > NUM_BASE_LEVELS + COEFF_BASE_RANGE {
                let mut length = 0u32;
                loop {
                    length += 1;
                    let bit = self.dec.read_literal(1)?;
                    if bit != 0 {
                        break;
                    }
                    if length >= 20 {
                        return Err(Error::Invalid(
                            "6.10.34: golomb_length_bit is 0 at length 20",
                        ));
                    }
                }
                let mut x = 1u32;
                for _ in 0..(length - 1) {
                    x = (x << 1) | self.dec.read_literal(1)?;
                }
                self.quant[pos] = x as i32 + COEFF_BASE_RANGE + NUM_BASE_LEVELS;
            }
            if pos == 0 && self.quant[pos] > 0 {
                dc_category = if sign { 1 } else { 2 };
            }
            self.quant[pos] &= 0xfffff;
            cul_level += self.quant[pos];
            if sign {
                self.quant[pos] = -self.quant[pos];
            }
        }
        Ok((cul_level, dc_category))
    }

    /// 8.3.2 (`dc_sign`)
    fn dc_sign_ctx(&self, plane: usize, x4: usize, y4: usize, w4: usize, h4: usize) -> usize {
        let sub_x = usize::from(plane > 0 && self.sequence.color_config.subsampling_x);
        let sub_y = usize::from(plane > 0 && self.sequence.color_config.subsampling_y);
        let max_x4 = self.frame.mi_cols >> sub_x;
        let max_y4 = self.frame.mi_rows >> sub_y;
        let mut dc_sign = 0i32;
        for k in 0..w4 {
            if x4 + k < max_x4 {
                match self.above_dc_ctx[plane][x4 + k] {
                    1 => dc_sign -= 1,
                    2 => dc_sign += 1,
                    _ => {}
                }
            }
        }
        for k in 0..h4 {
            if y4 + k < max_y4 {
                match self.left_dc_ctx[plane][y4 + k] {
                    1 => dc_sign -= 1,
                    2 => dc_sign += 1,
                    _ => {}
                }
            }
        }
        if dc_sign < 0 {
            1
        } else if dc_sign > 0 {
            2
        } else {
            0
        }
    }

    /// 5.11.40
    fn compute_tx_type(&self, plane: usize, tx_sz: usize, block_x: usize, block_y: usize) -> u8 {
        if self.lossless || tables_defs::TX_SIZE_SQR_UP[tx_sz] > TX_32X32 {
            return DCT_DCT;
        }
        let tx_set = self.get_tx_set(tx_sz);
        if plane == 0 {
            return self.frame.tx_types[self.frame.idx(block_y, block_x)];
        }
        let tx_type = if self.is_inter {
            let sub_x = usize::from(self.sequence.color_config.subsampling_x);
            let sub_y = usize::from(self.sequence.color_config.subsampling_y);
            let x4 = self.mi_col.max(block_x << sub_x);
            let y4 = self.mi_row.max(block_y << sub_y);
            self.frame.tx_types[self.frame.idx(y4, x4)]
        } else {
            tables_defs::MODE_TO_TXFM[usize::from(self.uv_mode)]
        };
        let in_set = if self.is_inter {
            tables_defs::TX_TYPE_IN_SET_INTER[tx_set][usize::from(tx_type)]
        } else {
            tables_defs::TX_TYPE_IN_SET_INTRA[tx_set][usize::from(tx_type)]
        };
        if in_set == 0 { DCT_DCT } else { tx_type }
    }

    /// 5.11.42
    fn intra_angle_info_y(&mut self) -> Result<(), Error> {
        self.angle_delta_y = 0;
        if self.mi_size >= BLOCK_8X8 && is_directional_mode(self.y_mode) {
            let delta = self
                .dec
                .read_symbol(&mut self.cdfs.angle_delta[usize::from(self.y_mode - V_PRED)])?;
            self.angle_delta_y = delta as i32 - MAX_ANGLE_DELTA;
        }
        Ok(())
    }

    /// 5.11.43
    fn intra_angle_info_uv(&mut self) -> Result<(), Error> {
        self.angle_delta_uv = 0;
        if self.mi_size >= BLOCK_8X8 && is_directional_mode(self.uv_mode) {
            let delta = self
                .dec
                .read_symbol(&mut self.cdfs.angle_delta[usize::from(self.uv_mode - V_PRED)])?;
            self.angle_delta_uv = delta as i32 - MAX_ANGLE_DELTA;
        }
        Ok(())
    }

    /// 5.11.45
    fn read_cfl_alphas(&mut self) -> Result<(), Error> {
        let signs = self.dec.read_symbol(&mut self.cdfs.cfl_sign)?;
        let sign_u = (signs + 1) / 3;
        let sign_v = (signs + 1) % 3;
        self.cfl_alpha_u = if sign_u != CFL_SIGN_ZERO {
            let ctx = (sign_u - 1) * 3 + sign_v;
            let a = self.dec.read_symbol(&mut self.cdfs.cfl_alpha[ctx])? as i32 + 1;
            if sign_u == CFL_SIGN_NEG { -a } else { a }
        } else {
            0
        };
        self.cfl_alpha_v = if sign_v != CFL_SIGN_ZERO {
            let ctx = (sign_v - 1) * 3 + sign_u;
            let a = self.dec.read_symbol(&mut self.cdfs.cfl_alpha[ctx])? as i32 + 1;
            if sign_v == CFL_SIGN_NEG { -a } else { a }
        } else {
            0
        };
        Ok(())
    }

    /// 5.11.46
    fn palette_mode_info(&mut self) -> Result<(), Error> {
        let bsize_ctx = tables_defs::MI_WIDTH_LOG2[self.mi_size]
            + tables_defs::MI_HEIGHT_LOG2[self.mi_size]
            - 2;
        if self.y_mode == DC_PRED {
            let mut ctx = 0usize;
            if self.avail_u
                && self.frame.palette_sizes[0][self.frame.idx(self.mi_row - 1, self.mi_col)] > 0
            {
                ctx += 1;
            }
            if self.avail_l
                && self.frame.palette_sizes[0][self.frame.idx(self.mi_row, self.mi_col - 1)] > 0
            {
                ctx += 1;
            }
            if self
                .dec
                .read_symbol(&mut self.cdfs.palette_y_mode[bsize_ctx][ctx])?
                != 0
            {
                self.palette_size_y = self
                    .dec
                    .read_symbol(&mut self.cdfs.palette_y_size[bsize_ctx])?
                    + 2;
                self.read_palette_colors_y()?;
            }
        }
        if self.has_chroma && self.uv_mode == DC_PRED {
            let ctx = usize::from(self.palette_size_y > 0);
            if self.dec.read_symbol(&mut self.cdfs.palette_uv_mode[ctx])? != 0 {
                self.palette_size_uv = self
                    .dec
                    .read_symbol(&mut self.cdfs.palette_uv_size[bsize_ctx])?
                    + 2;
                self.read_palette_colors_uv()?;
            }
        }
        Ok(())
    }

    fn read_palette_colors_y(&mut self) -> Result<(), Error> {
        let bit_depth = u32::from(self.sequence.color_config.bit_depth);
        let max_sample = (1u32 << bit_depth) - 1;
        let cache = self.get_palette_cache(0);
        let mut idx = 0usize;
        for &cached in &cache {
            if idx >= self.palette_size_y {
                break;
            }
            if self.dec.read_literal(1)? != 0 {
                self.palette_colors_y[idx] = cached;
                idx += 1;
            }
        }
        if idx < self.palette_size_y {
            self.palette_colors_y[idx] = self.dec.read_literal(bit_depth)? as u16;
            idx += 1;
        }
        if idx < self.palette_size_y {
            let mut palette_bits = (bit_depth - 3) + self.dec.read_literal(2)?;
            while idx < self.palette_size_y {
                let delta = self.dec.read_literal(palette_bits)? + 1;
                let val = (u32::from(self.palette_colors_y[idx - 1]) + delta).min(max_sample);
                self.palette_colors_y[idx] = val as u16;
                let range = (1u32 << bit_depth) - val - 1;
                palette_bits = palette_bits.min(ceil_log2(range));
                idx += 1;
            }
        }
        self.palette_colors_y[..self.palette_size_y].sort_unstable();
        Ok(())
    }

    fn read_palette_colors_uv(&mut self) -> Result<(), Error> {
        let bit_depth = u32::from(self.sequence.color_config.bit_depth);
        let max_val = 1i32 << bit_depth;
        let max_sample = (max_val - 1) as u32;
        let cache = self.get_palette_cache(1);
        let mut idx = 0usize;
        for &cached in &cache {
            if idx >= self.palette_size_uv {
                break;
            }
            if self.dec.read_literal(1)? != 0 {
                self.palette_colors_u[idx] = cached;
                idx += 1;
            }
        }
        if idx < self.palette_size_uv {
            self.palette_colors_u[idx] = self.dec.read_literal(bit_depth)? as u16;
            idx += 1;
        }
        if idx < self.palette_size_uv {
            let mut palette_bits = (bit_depth - 3) + self.dec.read_literal(2)?;
            while idx < self.palette_size_uv {
                let delta = self.dec.read_literal(palette_bits)?;
                let val = (u32::from(self.palette_colors_u[idx - 1]) + delta).min(max_sample);
                self.palette_colors_u[idx] = val as u16;
                let range = (1u32 << bit_depth) - val;
                palette_bits = palette_bits.min(ceil_log2(range));
                idx += 1;
            }
        }
        self.palette_colors_u[..self.palette_size_uv].sort_unstable();

        if self.dec.read_literal(1)? != 0 {
            let palette_bits = (bit_depth - 4) + self.dec.read_literal(2)?;
            self.palette_colors_v[0] = self.dec.read_literal(bit_depth)? as u16;
            for i in 1..self.palette_size_uv {
                let mut delta = self.dec.read_literal(palette_bits)? as i32;
                if delta != 0 && self.dec.read_literal(1)? != 0 {
                    delta = -delta;
                }
                let mut val = i32::from(self.palette_colors_v[i - 1]) + delta;
                if val < 0 {
                    val += max_val;
                }
                if val >= max_val {
                    val -= max_val;
                }
                self.palette_colors_v[i] = val.clamp(0, max_val - 1) as u16;
            }
        } else {
            for i in 0..self.palette_size_uv {
                self.palette_colors_v[i] = self.dec.read_literal(bit_depth)? as u16;
            }
        }
        Ok(())
    }

    /// 5.11.46 (`get_palette_cache`)
    fn get_palette_cache(&self, plane: usize) -> Vec<u16> {
        let mut cache = Vec::new();
        if !(self.mi_row * MI_SIZE).is_multiple_of(64) {
            let idx = self.frame.idx(self.mi_row - 1, self.mi_col);
            let n = self.frame.palette_sizes[plane][idx];
            cache.extend_from_slice(&self.frame.palette_colors[plane][idx][..n]);
        }
        if self.avail_l {
            let idx = self.frame.idx(self.mi_row, self.mi_col - 1);
            let n = self.frame.palette_sizes[plane][idx];
            cache.extend_from_slice(&self.frame.palette_colors[plane][idx][..n]);
        }
        cache.sort_unstable();
        cache.dedup();
        cache
    }

    /// 5.11.47
    fn transform_type(&mut self, x4: usize, y4: usize, tx_sz: usize) -> Result<(), Error> {
        let set = self.get_tx_set(tx_sz);
        let qindex = self.get_qindex_ignore_delta();
        let tx_type = if set > 0 && qindex > 0 {
            let sqr = tables_defs::TX_SIZE_SQR[tx_sz];
            if self.is_inter {
                match set {
                    TX_SET_INTER_1 => {
                        let s = self
                            .dec
                            .read_symbol(&mut self.cdfs.inter_tx_type_set1[sqr])?;
                        tables_defs::TX_TYPE_INTER_INV_SET1[s]
                    }
                    TX_SET_INTER_2 => {
                        let s = self.dec.read_symbol(&mut self.cdfs.inter_tx_type_set2)?;
                        tables_defs::TX_TYPE_INTER_INV_SET2[s]
                    }
                    _ => {
                        let s = self
                            .dec
                            .read_symbol(&mut self.cdfs.inter_tx_type_set3[sqr])?;
                        tables_defs::TX_TYPE_INTER_INV_SET3[s]
                    }
                }
            } else {
                let intra_dir = if self.use_filter_intra {
                    tables_defs::FILTER_INTRA_MODE_TO_INTRA_DIR[self.filter_intra_mode]
                } else {
                    usize::from(self.y_mode)
                };
                if set == TX_SET_INTRA_1 {
                    let s = self
                        .dec
                        .read_symbol(&mut self.cdfs.intra_tx_type_set1[sqr][intra_dir])?;
                    tables_defs::TX_TYPE_INTRA_INV_SET1[s]
                } else {
                    let s = self
                        .dec
                        .read_symbol(&mut self.cdfs.intra_tx_type_set2[sqr][intra_dir])?;
                    tables_defs::TX_TYPE_INTRA_INV_SET2[s]
                }
            }
        } else {
            DCT_DCT
        };
        let w4 = tables_defs::TX_WIDTH[tx_sz] >> 2;
        let h4 = tables_defs::TX_HEIGHT[tx_sz] >> 2;
        for j in 0..h4 {
            for i in 0..w4 {
                let idx = self.frame.idx(y4 + j, x4 + i);
                self.frame.tx_types[idx] = tx_type;
            }
        }
        Ok(())
    }

    fn get_qindex_ignore_delta(&self) -> u8 {
        match &self.header.segmentation {
            Some(seg) if seg.feature_enabled[usize::from(self.segment_id)][SEG_LVL_ALT_Q] => {
                (i32::from(self.header.quantization.base_q_idx)
                    + seg.feature_data[usize::from(self.segment_id)][SEG_LVL_ALT_Q])
                    .clamp(0, 255) as u8
            }
            _ => self.header.quantization.base_q_idx,
        }
    }

    /// 5.11.48
    fn get_tx_set(&self, tx_sz: usize) -> usize {
        let sqr = tables_defs::TX_SIZE_SQR[tx_sz];
        let sqr_up = tables_defs::TX_SIZE_SQR_UP[tx_sz];
        if sqr_up > TX_32X32 {
            return TX_SET_DCTONLY;
        }
        if self.is_inter {
            if self.header.reduced_tx_set || sqr_up == TX_32X32 {
                3
            } else if sqr == TX_16X16 {
                TX_SET_INTER_2
            } else {
                TX_SET_INTER_1
            }
        } else if sqr_up == TX_32X32 {
            TX_SET_DCTONLY
        } else if self.header.reduced_tx_set || sqr == TX_16X16 {
            TX_SET_INTRA_2
        } else {
            TX_SET_INTRA_1
        }
    }

    /// 5.11.49
    fn palette_tokens(&mut self) -> Result<(), Error> {
        let mut block_h = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size] * 4;
        let mut block_w = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size] * 4;
        let mut onscreen_h = block_h.min((self.frame.mi_rows - self.mi_row) * MI_SIZE);
        let mut onscreen_w = block_w.min((self.frame.mi_cols - self.mi_col) * MI_SIZE);

        if self.palette_size_y > 0 {
            self.read_palette_map(
                true,
                self.palette_size_y,
                block_w,
                block_h,
                onscreen_w,
                onscreen_h,
            )?;
        }
        if self.palette_size_uv > 0 {
            let sub_x = usize::from(self.sequence.color_config.subsampling_x);
            let sub_y = usize::from(self.sequence.color_config.subsampling_y);
            block_h >>= sub_y;
            block_w >>= sub_x;
            onscreen_h >>= sub_y;
            onscreen_w >>= sub_x;
            if block_w < 4 {
                block_w += 2;
                onscreen_w += 2;
            }
            if block_h < 4 {
                block_h += 2;
                onscreen_h += 2;
            }
            self.read_palette_map(
                false,
                self.palette_size_uv,
                block_w,
                block_h,
                onscreen_w,
                onscreen_h,
            )?;
        }
        Ok(())
    }

    fn read_palette_map(
        &mut self,
        is_y: bool,
        n: usize,
        block_w: usize,
        block_h: usize,
        onscreen_w: usize,
        onscreen_h: usize,
    ) -> Result<(), Error> {
        let first = self.dec.read_ns(n as u32)? as u8;
        if is_y {
            self.color_map_y[0][0] = first;
        } else {
            self.color_map_uv[0][0] = first;
        }
        for i in 1..(onscreen_h + onscreen_w - 1) {
            let j_hi = i.min(onscreen_w - 1);
            let j_lo = (i + 1).saturating_sub(onscreen_h);
            for j in (j_lo..=j_hi).rev() {
                let map = if is_y {
                    &self.color_map_y
                } else {
                    &self.color_map_uv
                };
                let (hash, order) = get_palette_color_context(map, i - j, j, n);
                let ctx = tables_defs::PALETTE_COLOR_CONTEXT[hash] as usize;
                let idx = self.read_palette_color_idx(is_y, n, ctx)?;
                let color = order[idx];
                if is_y {
                    self.color_map_y[i - j][j] = color;
                } else {
                    self.color_map_uv[i - j][j] = color;
                }
            }
        }
        let map = if is_y {
            &mut self.color_map_y
        } else {
            &mut self.color_map_uv
        };
        for row in map.iter_mut().take(onscreen_h) {
            let edge = row[onscreen_w - 1];
            row[onscreen_w..block_w].fill(edge);
        }
        let last = map[onscreen_h - 1];
        for row in map.iter_mut().take(block_h).skip(onscreen_h) {
            row[..block_w].copy_from_slice(&last[..block_w]);
        }
        Ok(())
    }

    fn read_palette_color_idx(&mut self, is_y: bool, n: usize, ctx: usize) -> Result<usize, Error> {
        let cdf: &mut [u16] = match (is_y, n) {
            (true, 2) => &mut self.cdfs.palette_size_2_y_color[ctx],
            (true, 3) => &mut self.cdfs.palette_size_3_y_color[ctx],
            (true, 4) => &mut self.cdfs.palette_size_4_y_color[ctx],
            (true, 5) => &mut self.cdfs.palette_size_5_y_color[ctx],
            (true, 6) => &mut self.cdfs.palette_size_6_y_color[ctx],
            (true, 7) => &mut self.cdfs.palette_size_7_y_color[ctx],
            (true, _) => &mut self.cdfs.palette_size_8_y_color[ctx],
            (false, 2) => &mut self.cdfs.palette_size_2_uv_color[ctx],
            (false, 3) => &mut self.cdfs.palette_size_3_uv_color[ctx],
            (false, 4) => &mut self.cdfs.palette_size_4_uv_color[ctx],
            (false, 5) => &mut self.cdfs.palette_size_5_uv_color[ctx],
            (false, 6) => &mut self.cdfs.palette_size_6_uv_color[ctx],
            (false, 7) => &mut self.cdfs.palette_size_7_uv_color[ctx],
            (false, _) => &mut self.cdfs.palette_size_8_uv_color[ctx],
        };
        self.dec.read_symbol(cdf)
    }

    /// 5.11.56
    fn read_cdef(&mut self) -> Result<(), Error> {
        if self.skip
            || self.header.coded_lossless
            || !self.sequence.enable_cdef
            || self.header.allow_intrabc
        {
            return Ok(());
        }
        let cdef_size4 = tables_defs::NUM_4X4_BLOCKS_WIDE[BLOCK_64X64];
        let mask = !(cdef_size4 - 1);
        let r = self.mi_row & mask;
        let c = self.mi_col & mask;
        let base_idx = self.frame.idx(r, c);
        if self.frame.cdef_idx[base_idx] == -1 {
            let val = self
                .dec
                .read_literal(u32::from(self.header.cdef.cdef_bits))? as i8;
            let w4 = tables_defs::NUM_4X4_BLOCKS_WIDE[self.mi_size];
            let h4 = tables_defs::NUM_4X4_BLOCKS_HIGH[self.mi_size];
            let mut i = r;
            while i < r + h4 {
                let mut j = c;
                while j < c + w4 {
                    let idx = self.frame.idx(i, j);
                    self.frame.cdef_idx[idx] = val;
                    j += cdef_size4;
                }
                i += cdef_size4;
            }
        }
        Ok(())
    }

    /// 5.11.57
    fn read_lr(&mut self, r: usize, c: usize, b_size: usize) -> Result<(), Error> {
        if self.header.allow_intrabc {
            return Ok(());
        }
        let w = tables_defs::NUM_4X4_BLOCKS_WIDE[b_size];
        let h = tables_defs::NUM_4X4_BLOCKS_HIGH[b_size];
        for plane in 0..self.num_planes {
            if self.header.loop_restoration.frame_restoration_type[plane] == RESTORE_NONE {
                continue;
            }
            let sub_x = usize::from(plane > 0 && self.sequence.color_config.subsampling_x);
            let sub_y = usize::from(plane > 0 && self.sequence.color_config.subsampling_y);
            let unit_size = self.header.loop_restoration.loop_restoration_size[plane] as usize;
            let unit_rows = count_units_in_frame(
                unit_size,
                round2_usize(self.header.frame_height as usize, sub_y),
            );
            let unit_cols = self.frame.lr_cols[plane];
            let unit_row_start = (r * (MI_SIZE >> sub_y)).div_ceil(unit_size);
            let unit_row_end = unit_rows.min(((r + h) * (MI_SIZE >> sub_y)).div_ceil(unit_size));
            let (num, den) = if self.header.superres_denom != SUPERRES_NUM as u32 {
                (
                    (MI_SIZE >> sub_x) * self.header.superres_denom as usize,
                    unit_size * SUPERRES_NUM,
                )
            } else {
                (MI_SIZE >> sub_x, unit_size)
            };
            let unit_col_start = (c * num).div_ceil(den);
            let unit_col_end = unit_cols.min(((c + w) * num).div_ceil(den));
            for unit_row in unit_row_start..unit_row_end {
                for unit_col in unit_col_start..unit_col_end {
                    self.read_lr_unit(plane, unit_row, unit_col)?;
                }
            }
        }
        Ok(())
    }

    /// 5.11.58
    fn read_lr_unit(
        &mut self,
        plane: usize,
        unit_row: usize,
        unit_col: usize,
    ) -> Result<(), Error> {
        let frame_lr = self.header.loop_restoration.frame_restoration_type[plane];
        let restoration_type = if frame_lr == RESTORE_WIENER {
            if self.dec.read_symbol(&mut self.cdfs.use_wiener)? != 0 {
                RESTORE_WIENER
            } else {
                RESTORE_NONE
            }
        } else if frame_lr == RESTORE_SGRPROJ {
            if self.dec.read_symbol(&mut self.cdfs.use_sgrproj)? != 0 {
                RESTORE_SGRPROJ
            } else {
                RESTORE_NONE
            }
        } else {
            self.dec.read_symbol(&mut self.cdfs.restoration_type)? as u8
        };
        let idx = unit_row * self.frame.lr_cols[plane] + unit_col;
        self.frame.lr_type[plane][idx] = restoration_type;
        if restoration_type == RESTORE_WIENER {
            for pass in 0..2 {
                let first_coeff = usize::from(plane > 0);
                if plane > 0 {
                    self.frame.lr_wiener[plane][idx][pass][0] = 0;
                }
                for j in first_coeff..3 {
                    let lo = i32::from(tables_defs::WIENER_TAPS_MIN[j]);
                    let hi = i32::from(tables_defs::WIENER_TAPS_MAX[j]) + 1;
                    let k = tables_defs::WIENER_TAPS_K[j];
                    let r = i32::from(self.ref_lr_wiener[plane][pass][j]);
                    let v = decode_signed_subexp_with_ref_bool(&mut self.dec, lo, hi, k, r)? as i8;
                    self.frame.lr_wiener[plane][idx][pass][j] = v;
                    self.ref_lr_wiener[plane][pass][j] = v;
                }
            }
        } else if restoration_type == RESTORE_SGRPROJ {
            let sgr_set = self.dec.read_literal(SGRPROJ_PARAMS_BITS)? as usize;
            self.frame.lr_sgr_set[plane][idx] = sgr_set as u8;
            for i in 0..2 {
                let radius = tables_defs::SGR_PARAMS[sgr_set][i * 2];
                let lo = i32::from(tables_defs::SGRPROJ_XQD_MIN[i]);
                let hi = i32::from(tables_defs::SGRPROJ_XQD_MAX[i]);
                let v = if radius != 0 {
                    let r = i32::from(self.ref_sgr_xqd[plane][i]);
                    decode_signed_subexp_with_ref_bool(
                        &mut self.dec,
                        lo,
                        hi + 1,
                        SGRPROJ_PRJ_SUBEXP_K,
                        r,
                    )? as i8
                } else if i == 1 {
                    ((1i32 << SGRPROJ_PRJ_BITS) - i32::from(self.ref_sgr_xqd[plane][0]))
                        .clamp(lo, hi) as i8
                } else {
                    0
                };
                self.frame.lr_sgr_xqd[plane][idx][i] = v;
                self.ref_sgr_xqd[plane][i] = v;
            }
        }
        Ok(())
    }
}

/// 5.11.9 (`neg_deinterleave`)
fn neg_deinterleave(diff: i32, ref_id: i32, max: i32) -> i32 {
    if ref_id == 0 {
        return diff;
    }
    if ref_id >= max - 1 {
        return max - diff - 1;
    }
    if 2 * ref_id < max {
        if diff <= 2 * ref_id {
            if diff & 1 != 0 {
                ref_id + ((diff + 1) >> 1)
            } else {
                ref_id - (diff >> 1)
            }
        } else {
            diff
        }
    } else if diff <= 2 * (max - ref_id - 1) {
        if diff & 1 != 0 {
            ref_id + ((diff + 1) >> 1)
        } else {
            ref_id - (diff >> 1)
        }
    } else {
        max - (diff + 1)
    }
}

/// 5.11.36 (`find_tx_size`)
fn find_tx_size(w: usize, h: usize) -> usize {
    for tx_sz in 0..TX_SIZES_ALL {
        if tables_defs::TX_WIDTH[tx_sz] == w && tables_defs::TX_HEIGHT[tx_sz] == h {
            return tx_sz;
        }
    }
    TX_4X4
}

/// 8.3.2 (`ref_count_ctx`)
fn ref_count_ctx(counts0: usize, counts1: usize) -> usize {
    match counts0.cmp(&counts1) {
        core::cmp::Ordering::Less => 0,
        core::cmp::Ordering::Equal => 1,
        core::cmp::Ordering::Greater => 2,
    }
}

/// 8.3.2 (`check_backward`)
fn check_backward(ref_frame: i8) -> bool {
    ref_frame >= BWDREF_FRAME as i8 && ref_frame <= ALTREF_FRAME as i8
}

/// 8.3.2 (`is_samedir_ref_pair`)
fn is_samedir_ref_pair(r0: i8, r1: i8) -> bool {
    (r0 >= BWDREF_FRAME as i8) == (r1 >= BWDREF_FRAME as i8)
}

/// 5.11.41 (`get_scan`)
fn get_scan(tx_sz: usize, plane_tx_type: u8) -> &'static [u16] {
    if tx_sz == TX_16X64 {
        return &tables_defs::DEFAULT_SCAN_16X32;
    }
    if tx_sz == TX_64X16 {
        return &tables_defs::DEFAULT_SCAN_32X16;
    }
    if tables_defs::TX_SIZE_SQR_UP[tx_sz] == TX_64X64 {
        return &tables_defs::DEFAULT_SCAN_32X32;
    }
    if plane_tx_type == IDTX {
        return get_default_scan(tx_sz);
    }
    if matches!(plane_tx_type, V_DCT | V_ADST | V_FLIPADST) {
        return get_mrow_scan(tx_sz);
    }
    if matches!(plane_tx_type, H_DCT | H_ADST | H_FLIPADST) {
        return get_mcol_scan(tx_sz);
    }
    get_default_scan(tx_sz)
}

fn get_mrow_scan(tx_sz: usize) -> &'static [u16] {
    match tx_sz {
        0 => &tables_defs::MROW_SCAN_4X4,
        5 => &tables_defs::MROW_SCAN_4X8,
        6 => &tables_defs::MROW_SCAN_8X4,
        1 => &tables_defs::MROW_SCAN_8X8,
        7 => &tables_defs::MROW_SCAN_8X16,
        8 => &tables_defs::MROW_SCAN_16X8,
        2 => &tables_defs::MROW_SCAN_16X16,
        13 => &tables_defs::MROW_SCAN_4X16,
        _ => &tables_defs::MROW_SCAN_16X4,
    }
}

fn get_mcol_scan(tx_sz: usize) -> &'static [u16] {
    match tx_sz {
        0 => &tables_defs::MCOL_SCAN_4X4,
        5 => &tables_defs::MCOL_SCAN_4X8,
        6 => &tables_defs::MCOL_SCAN_8X4,
        1 => &tables_defs::MCOL_SCAN_8X8,
        7 => &tables_defs::MCOL_SCAN_8X16,
        8 => &tables_defs::MCOL_SCAN_16X8,
        2 => &tables_defs::MCOL_SCAN_16X16,
        13 => &tables_defs::MCOL_SCAN_4X16,
        _ => &tables_defs::MCOL_SCAN_16X4,
    }
}

fn get_default_scan(tx_sz: usize) -> &'static [u16] {
    match tx_sz {
        0 => &tables_defs::DEFAULT_SCAN_4X4,
        5 => &tables_defs::DEFAULT_SCAN_4X8,
        6 => &tables_defs::DEFAULT_SCAN_8X4,
        1 => &tables_defs::DEFAULT_SCAN_8X8,
        7 => &tables_defs::DEFAULT_SCAN_8X16,
        8 => &tables_defs::DEFAULT_SCAN_16X8,
        2 => &tables_defs::DEFAULT_SCAN_16X16,
        9 => &tables_defs::DEFAULT_SCAN_16X32,
        10 => &tables_defs::DEFAULT_SCAN_32X16,
        13 => &tables_defs::DEFAULT_SCAN_4X16,
        14 => &tables_defs::DEFAULT_SCAN_16X4,
        15 => &tables_defs::DEFAULT_SCAN_8X32,
        16 => &tables_defs::DEFAULT_SCAN_32X8,
        _ => &tables_defs::DEFAULT_SCAN_32X32,
    }
}

/// 5.11.44
fn is_directional_mode(mode: u8) -> bool {
    (V_PRED..=D67_PRED).contains(&mode)
}

/// 8.3.2 (`get_tx_class`)
fn get_tx_class(tx_type: u8) -> usize {
    if matches!(tx_type, V_DCT | V_ADST | V_FLIPADST) {
        TX_CLASS_VERT
    } else if matches!(tx_type, H_DCT | H_ADST | H_FLIPADST) {
        TX_CLASS_HORIZ
    } else {
        TX_CLASS_2D
    }
}

/// 8.3.2 (`get_coeff_base_ctx`, `isEob == 1`)
fn get_coeff_base_eob_ctx(adj_tx_sz: usize, bwl: usize, c: usize) -> usize {
    let area = tables_defs::TX_HEIGHT[adj_tx_sz] << bwl;
    if c == 0 {
        0
    } else if c <= area / 8 {
        1
    } else if c <= area / 4 {
        2
    } else {
        3
    }
}

/// 5.11.50
fn get_palette_color_context(
    color_map: &[[u8; 64]; 64],
    r: usize,
    c: usize,
    n: usize,
) -> (usize, [u8; PALETTE_COLORS]) {
    let mut scores = [0usize; PALETTE_COLORS];
    let mut order: [u8; PALETTE_COLORS] = core::array::from_fn(|i| i as u8);
    if c > 0 {
        scores[usize::from(color_map[r][c - 1])] += 2;
    }
    if r > 0 && c > 0 {
        scores[usize::from(color_map[r - 1][c - 1])] += 1;
    }
    if r > 0 {
        scores[usize::from(color_map[r - 1][c])] += 2;
    }
    for i in 0..PALETTE_NUM_NEIGHBORS {
        let mut max_score = scores[i];
        let mut max_idx = i;
        for (j, &s) in scores.iter().enumerate().take(n).skip(i + 1) {
            if s > max_score {
                max_score = s;
                max_idx = j;
            }
        }
        if max_idx != i {
            let max_order = order[max_idx];
            for k in (i + 1..=max_idx).rev() {
                scores[k] = scores[k - 1];
                order[k] = order[k - 1];
            }
            scores[i] = max_score;
            order[i] = max_order;
        }
    }
    let mut hash = 0usize;
    for (&score, &mult) in scores
        .iter()
        .zip(&tables_defs::PALETTE_COLOR_HASH_MULTIPLIERS)
    {
        hash += score * mult;
    }
    (hash, order)
}

/// 5.11.57 (`count_units_in_frame`)
fn count_units_in_frame(unit_size: usize, frame_size: usize) -> usize {
    ((frame_size + (unit_size >> 1)) / unit_size).max(1)
}

fn round2_usize(x: usize, n: usize) -> usize {
    if n == 0 { x } else { (x + (1 << (n - 1))) >> n }
}

/// 4.7 (`CeilLog2`)
fn ceil_log2(x: u32) -> u32 {
    if x < 2 {
        0
    } else {
        32 - (x - 1).leading_zeros()
    }
}

/// 5.11.58 (`decode_signed_subexp_with_ref_bool`)
fn decode_signed_subexp_with_ref_bool(
    dec: &mut SymbolDecoder,
    low: i32,
    high: i32,
    k: u32,
    r: i32,
) -> Result<i32, Error> {
    let mx = (high - low) as u32;
    let r_u = (r - low) as u32;
    let v = decode_subexp_bool(dec, mx, k)?;
    let x = if (r_u << 1) <= mx {
        inverse_recenter(r_u, v)
    } else {
        mx - 1 - inverse_recenter(mx - 1 - r_u, v)
    };
    Ok(x as i32 + low)
}

fn decode_subexp_bool(dec: &mut SymbolDecoder, num_syms: u32, k: u32) -> Result<u32, Error> {
    let mut i = 0u32;
    let mut mk = 0u32;
    loop {
        let b2 = if i != 0 { k + i - 1 } else { k };
        let a = 1u32 << b2;
        if num_syms <= mk + 3 * a {
            return Ok(dec.read_ns(num_syms - mk)? + mk);
        }
        if dec.read_literal(1)? != 0 {
            i += 1;
            mk += a;
        } else {
            return Ok(dec.read_literal(b2)? + mk);
        }
    }
}

fn inverse_recenter(r: u32, v: u32) -> u32 {
    if v > 2 * r {
        v
    } else if v & 1 != 0 {
        r - ((v + 1) >> 1)
    } else {
        r + (v >> 1)
    }
}
