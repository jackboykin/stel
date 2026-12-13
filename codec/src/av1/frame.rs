//! 5.9: the frame header, with 7.8 (`set_frame_refs`) and the reference
//! state shared with 7.20 and 7.21.

use alloc::boxed::Box;
use alloc::vec::Vec;

use super::super::bits::Bits;
use super::super::{Error, Plane};
use super::sequence::SequenceHeader;

pub(super) const KEY_FRAME: u8 = 0;
pub(super) const INTER_FRAME: u8 = 1;
pub(super) const INTRA_ONLY_FRAME: u8 = 2;
pub(super) const SWITCH_FRAME: u8 = 3;

pub(super) const NUM_REF_FRAMES: usize = 8;
pub(super) const REFS_PER_FRAME: usize = 7;
pub(super) const TOTAL_REFS_PER_FRAME: usize = 8;
pub(super) const PRIMARY_REF_NONE: u8 = 7;

pub(super) const LAST_FRAME: usize = 1;
pub(super) const LAST2_FRAME: usize = 2;
pub(super) const LAST3_FRAME: usize = 3;
pub(super) const GOLDEN_FRAME: usize = 4;
pub(super) const BWDREF_FRAME: usize = 5;
pub(super) const ALTREF2_FRAME: usize = 6;
pub(super) const ALTREF_FRAME: usize = 7;

pub(super) const MAX_SEGMENTS: usize = 8;
pub(super) const SEG_LVL_ALT_Q: usize = 0;
pub(super) const SEG_LVL_REF_FRAME: usize = 5;
pub(super) const SEG_LVL_SKIP: usize = 6;
pub(super) const SEG_LVL_GLOBALMV: usize = 7;
pub(super) const SEG_LVL_MAX: usize = 8;

pub(super) const MAX_LOOP_FILTER: i32 = 63;

const MAX_TILE_WIDTH: u32 = 4096;
const MAX_TILE_AREA: u32 = 4096 * 2304;
const MAX_TILE_ROWS: usize = 64;
const MAX_TILE_COLS: usize = 64;

const SUPERRES_NUM: u32 = 8;
const SUPERRES_DENOM_MIN: u32 = 9;
const SUPERRES_DENOM_BITS: u32 = 3;

pub(super) const EIGHTTAP: u8 = 0;
pub(super) const BILINEAR: u8 = 3;
pub(super) const SWITCHABLE: u8 = 4;

pub(super) const RESTORE_NONE: u8 = 0;
pub(super) const RESTORE_WIENER: u8 = 1;
pub(super) const RESTORE_SGRPROJ: u8 = 2;
pub(super) const RESTORE_SWITCHABLE: u8 = 3;
const RESTORATION_TILESIZE_MAX: u32 = 256;

pub(super) const ONLY_4X4: u8 = 0;
pub(super) const TX_MODE_LARGEST: u8 = 1;
pub(super) const TX_MODE_SELECT: u8 = 2;

pub(super) const WARPEDMODEL_PREC_BITS: u32 = 16;
pub(super) const IDENTITY: u8 = 0;
pub(super) const TRANSLATION: u8 = 1;
pub(super) const ROTZOOM: u8 = 2;
pub(super) const AFFINE: u8 = 3;

const GM_ABS_ALPHA_BITS: u32 = 12;
const GM_ALPHA_PREC_BITS: u32 = 15;
const GM_ABS_TRANS_BITS: u32 = 12;
const GM_TRANS_PREC_BITS: u32 = 6;
const GM_ABS_TRANS_ONLY_BITS: u32 = 9;
const GM_TRANS_ONLY_PREC_BITS: u32 = 3;

const SELECT_SCREEN_CONTENT_TOOLS: u8 = 2;
const SELECT_INTEGER_MV: u8 = 2;

const DEFAULT_LF_REF_DELTAS: [i8; TOTAL_REFS_PER_FRAME] = [1, 0, 0, 0, -1, 0, -1, -1];
const DEFAULT_LF_MODE_DELTAS: [i8; 2] = [0, 0];

fn identity_gm_params() -> [[i32; 6]; REFS_PER_FRAME] {
    let mut params = [[0i32; 6]; REFS_PER_FRAME];
    for row in &mut params {
        row[2] = 1 << WARPEDMODEL_PREC_BITS;
        row[5] = 1 << WARPEDMODEL_PREC_BITS;
    }
    params
}

/// 5.9.1
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameHeader {
    ShowExisting(Box<ShowExistingFrame>),
    Coded(Box<CodedFrameHeader>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShowExistingFrame {
    pub frame_to_show_map_idx: usize,
    pub frame_presentation_time: Option<u32>,
    pub display_frame_id: Option<u32>,
    pub frame_type: u8,
    pub refresh_frame_flags: u8,
    pub film_grain: Option<FilmGrainParams>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodedFrameHeader {
    pub frame_type: u8,
    pub frame_is_intra: bool,
    pub show_frame: bool,
    pub showable_frame: bool,
    pub frame_presentation_time: Option<u32>,
    pub error_resilient_mode: bool,
    pub disable_cdf_update: bool,
    pub allow_screen_content_tools: bool,
    pub force_integer_mv: bool,
    pub current_frame_id: u32,
    pub frame_size_override_flag: bool,
    pub order_hint: u32,
    pub primary_ref_frame: u8,
    pub buffer_removal_time: Option<Vec<Option<u32>>>,
    pub refresh_frame_flags: u8,
    pub frame_width: u32,
    pub frame_height: u32,
    pub upscaled_width: u32,
    pub superres_denom: u32,
    pub render_width: u32,
    pub render_height: u32,
    pub mi_cols: u32,
    pub mi_rows: u32,
    pub allow_intrabc: bool,
    pub ref_frame_idx: [usize; REFS_PER_FRAME],
    pub order_hints: [u32; TOTAL_REFS_PER_FRAME],
    pub ref_frame_sign_bias: [bool; TOTAL_REFS_PER_FRAME],
    pub allow_high_precision_mv: bool,
    pub interpolation_filter: u8,
    pub is_motion_mode_switchable: bool,
    pub use_ref_frame_mvs: bool,
    pub disable_frame_end_update_cdf: bool,
    pub tile_info: TileInfo,
    pub quantization: QuantizationParams,
    pub segmentation: Option<SegmentationParams>,
    pub delta_q: Option<DeltaQParams>,
    pub delta_lf: Option<DeltaLfParams>,
    pub lossless_array: [bool; MAX_SEGMENTS],
    pub coded_lossless: bool,
    pub all_lossless: bool,
    pub seg_qm_level: [[u8; MAX_SEGMENTS]; 3],
    pub loop_filter: LoopFilterParams,
    pub cdef: CdefParams,
    pub loop_restoration: LoopRestorationParams,
    pub tx_mode: u8,
    pub reference_select: bool,
    pub skip_mode_frames: Option<[usize; 2]>,
    pub allow_warped_motion: bool,
    pub reduced_tx_set: bool,
    pub gm_type: [u8; REFS_PER_FRAME],
    pub gm_params: [[i32; 6]; REFS_PER_FRAME],
    pub film_grain: Option<FilmGrainParams>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileInfo {
    pub uniform_tile_spacing_flag: bool,
    pub tile_cols_log2: u32,
    pub tile_rows_log2: u32,
    pub tile_cols: usize,
    pub tile_rows: usize,
    pub mi_col_starts: Vec<u32>,
    pub mi_row_starts: Vec<u32>,
    pub context_update_tile_id: u32,
    pub tile_size_bytes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuantizationParams {
    pub base_q_idx: u8,
    pub delta_q_y_dc: i32,
    pub delta_q_u_dc: i32,
    pub delta_q_u_ac: i32,
    pub delta_q_v_dc: i32,
    pub delta_q_v_ac: i32,
    /// `[qm_y, qm_u, qm_v]`, present with `using_qmatrix`.
    pub qmatrix: Option<[u8; 3]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentationParams {
    pub update_map: bool,
    pub temporal_update: bool,
    pub update_data: bool,
    pub feature_enabled: [[bool; SEG_LVL_MAX]; MAX_SEGMENTS],
    pub feature_data: [[i32; SEG_LVL_MAX]; MAX_SEGMENTS],
    pub seg_id_pre_skip: bool,
    pub last_active_seg_id: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeltaQParams {
    pub delta_q_res: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeltaLfParams {
    pub delta_lf_res: u8,
    pub delta_lf_multi: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopFilterParams {
    pub level: [u8; 4],
    pub sharpness: u8,
    pub delta_enabled: bool,
    pub delta_update: bool,
    pub ref_deltas: [i8; TOTAL_REFS_PER_FRAME],
    pub mode_deltas: [i8; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CdefParams {
    pub cdef_damping: u8,
    pub cdef_bits: u8,
    pub y_pri_strength: [u8; 8],
    pub y_sec_strength: [u8; 8],
    pub uv_pri_strength: [u8; 8],
    pub uv_sec_strength: [u8; 8],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopRestorationParams {
    pub frame_restoration_type: [u8; 3],
    pub uses_lr: bool,
    pub loop_restoration_size: [u32; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilmGrainParams {
    pub grain_seed: u16,
    pub point_y_value: Vec<u8>,
    pub point_y_scaling: Vec<u8>,
    pub chroma_scaling_from_luma: bool,
    pub point_cb_value: Vec<u8>,
    pub point_cb_scaling: Vec<u8>,
    pub point_cr_value: Vec<u8>,
    pub point_cr_scaling: Vec<u8>,
    pub grain_scaling_minus_8: u8,
    pub ar_coeff_lag: u8,
    pub ar_coeffs_y_plus_128: Vec<u8>,
    pub ar_coeffs_cb_plus_128: Vec<u8>,
    pub ar_coeffs_cr_plus_128: Vec<u8>,
    pub ar_coeff_shift_minus_6: u8,
    pub grain_scale_shift: u8,
    pub cb_mult: u8,
    pub cb_luma_mult: u8,
    pub cb_offset: u16,
    pub cr_mult: u8,
    pub cr_luma_mult: u8,
    pub cr_offset: u16,
    pub overlap_flag: bool,
    pub clip_to_restricted_range: bool,
}

/// Persistent reference state held across frames (7.20, 7.21).
#[derive(Clone)]
pub(super) struct ReferenceStore {
    pub(super) slots: [RefSlot; NUM_REF_FRAMES],
    pub(super) has_prev_frame_id: bool,
    pub(super) current_frame_id: u32,
}

#[derive(Clone)]
pub(super) struct RefSlot {
    pub(super) valid: bool,
    pub(super) frame_id: u32,
    pub(super) upscaled_width: u32,
    pub(super) frame_width: u32,
    pub(super) frame_height: u32,
    pub(super) render_width: u32,
    pub(super) render_height: u32,
    pub(super) mi_cols: u32,
    pub(super) mi_rows: u32,
    pub(super) frame_type: u8,
    pub(super) showable_frame: bool,
    pub(super) shown_as_key: bool,
    pub(super) subsampling_x: bool,
    pub(super) subsampling_y: bool,
    pub(super) bit_depth: u8,
    pub(super) order_hint: u32,
    pub(super) saved_order_hints: [u32; TOTAL_REFS_PER_FRAME],
    pub(super) saved_gm_params: [[i32; 6]; REFS_PER_FRAME],
    pub(super) saved_lf_ref_deltas: [i8; TOTAL_REFS_PER_FRAME],
    pub(super) saved_lf_mode_deltas: [i8; 2],
    pub(super) saved_feature_enabled: [[bool; SEG_LVL_MAX]; MAX_SEGMENTS],
    pub(super) saved_feature_data: [[i32; SEG_LVL_MAX]; MAX_SEGMENTS],
    pub(super) saved_grain: Option<FilmGrainParams>,
    pub(super) saved_cdfs: Option<Box<super::symbol::CdfState>>,
    pub(super) saved_mf_ref_frames: Vec<i8>,
    pub(super) saved_mf_mvs: Vec<[i16; 2]>,
    pub(super) saved_segment_ids: Vec<u8>,
    pub(super) planes: Vec<Plane>,
}

impl Default for RefSlot {
    fn default() -> Self {
        Self {
            valid: false,
            frame_id: 0,
            upscaled_width: 0,
            frame_width: 0,
            frame_height: 0,
            render_width: 0,
            render_height: 0,
            mi_cols: 0,
            mi_rows: 0,
            frame_type: KEY_FRAME,
            showable_frame: false,
            shown_as_key: false,
            subsampling_x: false,
            subsampling_y: false,
            bit_depth: 8,
            order_hint: 0,
            saved_order_hints: [0; TOTAL_REFS_PER_FRAME],
            saved_gm_params: identity_gm_params(),
            saved_lf_ref_deltas: DEFAULT_LF_REF_DELTAS,
            saved_lf_mode_deltas: DEFAULT_LF_MODE_DELTAS,
            saved_feature_enabled: [[false; SEG_LVL_MAX]; MAX_SEGMENTS],
            saved_feature_data: [[0; SEG_LVL_MAX]; MAX_SEGMENTS],
            saved_grain: None,
            saved_cdfs: None,
            saved_mf_ref_frames: Vec::new(),
            saved_mf_mvs: Vec::new(),
            saved_segment_ids: Vec::new(),
            planes: Vec::new(),
        }
    }
}

pub(super) struct RefMotionState {
    pub(super) mf_ref_frames: Vec<i8>,
    pub(super) mf_mvs: Vec<[i16; 2]>,
    pub(super) segment_ids: Vec<u8>,
}

impl ReferenceStore {
    /// 7.20
    pub(super) fn update_coded(
        &mut self,
        sequence: &SequenceHeader,
        header: &CodedFrameHeader,
        cdfs: &super::symbol::CdfState,
        motion: &RefMotionState,
        planes: &[Plane],
    ) {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if (header.refresh_frame_flags >> i) & 1 == 0 {
                continue;
            }
            slot.valid = true;
            slot.frame_id = header.current_frame_id;
            slot.upscaled_width = header.upscaled_width;
            slot.frame_width = header.frame_width;
            slot.frame_height = header.frame_height;
            slot.render_width = header.render_width;
            slot.render_height = header.render_height;
            slot.mi_cols = header.mi_cols;
            slot.mi_rows = header.mi_rows;
            slot.frame_type = header.frame_type;
            slot.showable_frame = header.showable_frame;
            slot.shown_as_key = false;
            slot.subsampling_x = sequence.color_config.subsampling_x;
            slot.subsampling_y = sequence.color_config.subsampling_y;
            slot.bit_depth = sequence.color_config.bit_depth;
            slot.order_hint = header.order_hint;
            slot.saved_order_hints = header.order_hints;
            slot.saved_gm_params = header.gm_params;
            slot.saved_lf_ref_deltas = header.loop_filter.ref_deltas;
            slot.saved_lf_mode_deltas = header.loop_filter.mode_deltas;
            if let Some(seg) = &header.segmentation {
                slot.saved_feature_enabled = seg.feature_enabled;
                slot.saved_feature_data = seg.feature_data;
            } else {
                slot.saved_feature_enabled = [[false; SEG_LVL_MAX]; MAX_SEGMENTS];
                slot.saved_feature_data = [[0; SEG_LVL_MAX]; MAX_SEGMENTS];
            }
            slot.saved_cdfs = Some(Box::new(cdfs.clone()));
            if sequence.film_grain_params_present {
                slot.saved_grain = header.film_grain.clone();
            }
            slot.saved_mf_ref_frames = motion.mf_ref_frames.clone();
            slot.saved_mf_mvs = motion.mf_mvs.clone();
            slot.saved_segment_ids = motion.segment_ids.clone();
            slot.planes = planes.to_vec();
        }
    }

    /// 7.21 + 7.20 for `show_existing_frame` with `KEY_FRAME`.
    pub(super) fn load_and_refresh_key(&mut self, idx: usize) {
        let mut loaded = self.slots[idx].clone();
        loaded.valid = true;
        loaded.shown_as_key = true;
        for slot in &mut self.slots {
            *slot = loaded.clone();
        }
    }
}

impl Default for ReferenceStore {
    fn default() -> Self {
        Self {
            slots: core::array::from_fn(|_| RefSlot::default()),
            has_prev_frame_id: false,
            current_frame_id: 0,
        }
    }
}

/// 5.9.2
pub(super) fn uncompressed_header(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    refs: &mut ReferenceStore,
    temporal_id: u32,
    spatial_id: u32,
    is_obu_frame: bool,
) -> Result<FrameHeader, Error> {
    let id_len = match &sequence.frame_id_numbers {
        Some(ids) => {
            let len = u32::from(ids.additional_frame_id_length_minus_1)
                + u32::from(ids.delta_frame_id_length_minus_2)
                + 3;
            if len > 16 {
                return Err(Error::Invalid("6.8.2: idLen is greater than 16"));
            }
            Some(len)
        }
        None => None,
    };
    let all_frames = ((1u32 << NUM_REF_FRAMES) - 1) as u8;
    let has_temporal_point = sequence.decoder_model_info.is_some()
        && sequence
            .timing_info
            .as_ref()
            .is_none_or(|t| t.num_ticks_per_picture_minus_1.is_none());

    let header_flags = if sequence.reduced_still_picture_header {
        FrameTypeFlags {
            frame_type: KEY_FRAME,
            frame_is_intra: true,
            show_frame: true,
            showable_frame: false,
            error_resilient_mode: false,
            temporal_point_info: None,
        }
    } else {
        if bits.flag()? {
            if is_obu_frame {
                return Err(Error::Invalid(
                    "6.8.2: show_existing_frame is 1 in OBU_FRAME",
                ));
            }
            return Ok(FrameHeader::ShowExisting(Box::new(show_existing_frame(
                bits,
                sequence,
                refs,
                id_len,
                has_temporal_point,
                all_frames,
            )?)));
        }
        let frame_type = bits.f(2)? as u8;
        let frame_is_intra = frame_type == INTRA_ONLY_FRAME || frame_type == KEY_FRAME;
        let show_frame = bits.flag()?;
        let temporal_point_info = if show_frame && has_temporal_point {
            Some(temporal_point_info(bits, sequence)?)
        } else {
            None
        };
        let showable_frame = if show_frame {
            frame_type != KEY_FRAME
        } else {
            bits.flag()?
        };
        let error_resilient_mode =
            frame_type == SWITCH_FRAME || (frame_type == KEY_FRAME && show_frame) || bits.flag()?;
        FrameTypeFlags {
            frame_type,
            frame_is_intra,
            show_frame,
            showable_frame,
            error_resilient_mode,
            temporal_point_info,
        }
    };
    let FrameTypeFlags {
        frame_type,
        frame_is_intra,
        show_frame,
        showable_frame,
        error_resilient_mode,
        temporal_point_info: tpi,
    } = header_flags;

    let mut order_hints = [0u32; TOTAL_REFS_PER_FRAME];
    let mut ref_frame_sign_bias = [false; TOTAL_REFS_PER_FRAME];
    if frame_type == KEY_FRAME && show_frame {
        for slot in &mut refs.slots {
            slot.valid = false;
            slot.order_hint = 0;
        }
    }

    let disable_cdf_update = bits.flag()?;
    let allow_screen_content_tools =
        if sequence.seq_force_screen_content_tools == SELECT_SCREEN_CONTENT_TOOLS {
            bits.flag()?
        } else {
            sequence.seq_force_screen_content_tools != 0
        };
    let mut force_integer_mv = if allow_screen_content_tools {
        if sequence.seq_force_integer_mv == SELECT_INTEGER_MV {
            bits.flag()?
        } else {
            sequence.seq_force_integer_mv != 0
        }
    } else {
        false
    };
    if frame_is_intra {
        force_integer_mv = true;
    }

    let current_frame_id = if let (Some(ids), Some(id_len)) = (&sequence.frame_id_numbers, id_len) {
        let prev_frame_id = refs.current_frame_id;
        let cur_id = bits.f(id_len)?;
        if refs.has_prev_frame_id && (frame_type != KEY_FRAME || !show_frame) {
            if cur_id == prev_frame_id {
                return Err(Error::Invalid("6.8.2: current_frame_id equals PrevFrameID"));
            }
            let diff = if cur_id > prev_frame_id {
                cur_id - prev_frame_id
            } else {
                (1u32 << id_len) + cur_id - prev_frame_id
            };
            if diff >= (1u32 << (id_len - 1)) {
                return Err(Error::Invalid("6.8.2: DiffFrameID is not below half range"));
            }
        }
        refs.has_prev_frame_id = true;
        refs.current_frame_id = cur_id;
        mark_ref_frames(refs, id_len, ids.delta_frame_id_length_minus_2, cur_id);
        cur_id
    } else {
        0
    };

    let frame_size_override_flag = if frame_type == SWITCH_FRAME {
        true
    } else if sequence.reduced_still_picture_header {
        false
    } else {
        bits.flag()?
    };

    let order_hint = bits.f(u32::from(sequence.order_hint_bits))?;
    let primary_ref_frame = if frame_is_intra || error_resilient_mode {
        PRIMARY_REF_NONE
    } else {
        bits.f(3)? as u8
    };
    let buffer_removal_time = read_buffer_removal_time(bits, sequence, temporal_id, spatial_id)?;

    let refresh_frame_flags =
        if frame_type == SWITCH_FRAME || (frame_type == KEY_FRAME && show_frame) {
            all_frames
        } else {
            bits.f(8)? as u8
        };
    if frame_type == INTRA_ONLY_FRAME && refresh_frame_flags == 0xff {
        return Err(Error::Invalid(
            "6.8.2: INTRA_ONLY_FRAME has refresh_frame_flags 0xff",
        ));
    }

    if (!frame_is_intra || refresh_frame_flags != all_frames)
        && error_resilient_mode
        && sequence.enable_order_hint
    {
        for slot in &mut refs.slots {
            let ref_oh = bits.f(u32::from(sequence.order_hint_bits))?;
            if ref_oh != slot.order_hint {
                slot.valid = false;
            }
        }
    }

    let mut allow_high_precision_mv = false;
    let mut use_ref_frame_mvs = false;
    let mut allow_intrabc = false;
    let mut interpolation_filter = 0u8;
    let mut is_motion_mode_switchable = false;
    let mut ref_frame_idx = [0usize; REFS_PER_FRAME];
    let size;
    if frame_is_intra {
        size = read_frame_and_render_size(bits, sequence, frame_size_override_flag)?;
        if allow_screen_content_tools && size.upscaled_width == size.frame_width {
            allow_intrabc = bits.flag()?;
        }
    } else {
        ref_frame_idx =
            read_inter_refs(bits, sequence, refs, id_len, current_frame_id, order_hint)?;
        size = if frame_size_override_flag && !error_resilient_mode {
            frame_size_with_refs(
                bits,
                sequence,
                refs,
                &ref_frame_idx,
                frame_size_override_flag,
            )?
        } else {
            read_frame_and_render_size(bits, sequence, frame_size_override_flag)?
        };
        check_inter_frame_size(&size, refs, &ref_frame_idx)?;
        allow_high_precision_mv = !force_integer_mv && bits.flag()?;
        interpolation_filter = read_interpolation_filter(bits)?;
        is_motion_mode_switchable = bits.flag()?;
        use_ref_frame_mvs =
            !error_resilient_mode && sequence.enable_ref_frame_mvs && bits.flag()?;
        for (i, &slot_idx) in ref_frame_idx.iter().enumerate() {
            let ref_frame = LAST_FRAME + i;
            let hint = refs.slots[slot_idx].order_hint;
            order_hints[ref_frame] = hint;
            ref_frame_sign_bias[ref_frame] = sequence.enable_order_hint
                && get_relative_dist(hint, order_hint, true, sequence.order_hint_bits) > 0;
        }
    }

    let disable_frame_end_update_cdf =
        sequence.reduced_still_picture_header || disable_cdf_update || bits.flag()?;

    let mut prev_state = if primary_ref_frame == PRIMARY_REF_NONE {
        PrevFrameState {
            gm_params: identity_gm_params(),
            lf_ref_deltas: DEFAULT_LF_REF_DELTAS,
            lf_mode_deltas: DEFAULT_LF_MODE_DELTAS,
            seg_enabled: [[false; SEG_LVL_MAX]; MAX_SEGMENTS],
            seg_data: [[0i32; SEG_LVL_MAX]; MAX_SEGMENTS],
        }
    } else {
        let prev = &refs.slots[ref_frame_idx[usize::from(primary_ref_frame)]];
        PrevFrameState {
            gm_params: prev.saved_gm_params,
            lf_ref_deltas: prev.saved_lf_ref_deltas,
            lf_mode_deltas: prev.saved_lf_mode_deltas,
            seg_enabled: prev.saved_feature_enabled,
            seg_data: prev.saved_feature_data,
        }
    };

    let tile_info = tile_info(bits, sequence, size.mi_cols, size.mi_rows)?;
    let num_planes = if sequence.color_config.mono_chrome {
        1
    } else {
        3
    };
    let quantization = quantization_params(bits, sequence, num_planes)?;
    let segmentation = segmentation_params(
        bits,
        primary_ref_frame,
        &mut prev_state.seg_enabled,
        &mut prev_state.seg_data,
    )?;
    let delta_q = delta_q_params(bits, quantization.base_q_idx)?;
    let delta_lf = delta_lf_params(bits, delta_q.is_some(), allow_intrabc)?;

    let LosslessInfo {
        lossless_array,
        coded_lossless,
        seg_qm_level,
    } = compute_lossless(&quantization, segmentation.as_ref());
    if coded_lossless && delta_q.is_some() {
        return Err(Error::Invalid(
            "6.8.2: delta_q_present is 1 where CodedLossless is 1",
        ));
    }
    let all_lossless = coded_lossless && size.frame_width == size.upscaled_width;

    let loop_filter = loop_filter_params(
        bits,
        num_planes,
        coded_lossless,
        allow_intrabc,
        &mut prev_state.lf_ref_deltas,
        &mut prev_state.lf_mode_deltas,
    )?;
    let cdef = cdef_params(bits, sequence, num_planes, coded_lossless, allow_intrabc)?;
    let loop_restoration = lr_params(bits, sequence, num_planes, all_lossless, allow_intrabc)?;
    let tx_mode = read_tx_mode(bits, coded_lossless)?;
    let reference_select = frame_reference_mode(bits, frame_is_intra)?;
    let skip_mode_frames = skip_mode_params(
        bits,
        sequence,
        refs,
        frame_is_intra,
        reference_select,
        &ref_frame_idx,
        order_hint,
    )?;
    let allow_warped_motion =
        !frame_is_intra && !error_resilient_mode && sequence.enable_warped_motion && bits.flag()?;
    let reduced_tx_set = bits.flag()?;
    let (gm_type, gm_params) = global_motion_params(
        bits,
        frame_is_intra,
        allow_high_precision_mv,
        &prev_state.gm_params,
    )?;
    let film_grain = film_grain_params(
        bits,
        sequence,
        refs,
        frame_type,
        show_frame,
        showable_frame,
        &ref_frame_idx,
    )?;

    Ok(FrameHeader::Coded(Box::new(CodedFrameHeader {
        frame_type,
        frame_is_intra,
        show_frame,
        showable_frame,
        frame_presentation_time: tpi,
        error_resilient_mode,
        disable_cdf_update,
        allow_screen_content_tools,
        force_integer_mv,
        current_frame_id,
        frame_size_override_flag,
        order_hint,
        primary_ref_frame,
        buffer_removal_time,
        refresh_frame_flags,
        frame_width: size.frame_width,
        frame_height: size.frame_height,
        upscaled_width: size.upscaled_width,
        superres_denom: size.superres_denom,
        render_width: size.render_width,
        render_height: size.render_height,
        mi_cols: size.mi_cols,
        mi_rows: size.mi_rows,
        allow_intrabc,
        ref_frame_idx,
        order_hints,
        ref_frame_sign_bias,
        allow_high_precision_mv,
        interpolation_filter,
        is_motion_mode_switchable,
        use_ref_frame_mvs,
        disable_frame_end_update_cdf,
        tile_info,
        quantization,
        segmentation,
        delta_q,
        delta_lf,
        lossless_array,
        coded_lossless,
        all_lossless,
        seg_qm_level,
        loop_filter,
        cdef,
        loop_restoration,
        tx_mode,
        reference_select,
        skip_mode_frames,
        allow_warped_motion,
        reduced_tx_set,
        gm_type,
        gm_params,
        film_grain,
    })))
}

fn show_existing_frame(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    refs: &mut ReferenceStore,
    id_len: Option<u32>,
    has_temporal_point: bool,
    all_frames: u8,
) -> Result<ShowExistingFrame, Error> {
    let idx = bits.f(3)? as usize;
    let frame_presentation_time = if has_temporal_point {
        Some(temporal_point_info(bits, sequence)?)
    } else {
        None
    };
    let display_frame_id = if let Some(len) = id_len {
        let id = bits.f(len)?;
        if !refs.slots[idx].valid || id != refs.slots[idx].frame_id {
            return Err(Error::Invalid(
                "6.8.2: display_frame_id does not match a valid reference frame",
            ));
        }
        Some(id)
    } else {
        None
    };
    let slot = &mut refs.slots[idx];
    if !slot.showable_frame {
        return Err(Error::Invalid(
            "6.8.2: show_existing_frame names a frame with showable_frame 0",
        ));
    }
    let frame_type = slot.frame_type;
    if frame_type == KEY_FRAME {
        if slot.shown_as_key {
            return Err(Error::Invalid(
                "6.8.2: KEY_FRAME shown via show_existing_frame more than once",
            ));
        }
        slot.shown_as_key = true;
    }
    let refresh_frame_flags = if frame_type == KEY_FRAME {
        all_frames
    } else {
        0
    };
    let film_grain = if sequence.film_grain_params_present {
        slot.saved_grain.clone()
    } else {
        None
    };
    Ok(ShowExistingFrame {
        frame_to_show_map_idx: idx,
        frame_presentation_time,
        display_frame_id,
        frame_type,
        refresh_frame_flags,
        film_grain,
    })
}

fn read_buffer_removal_time(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    temporal_id: u32,
    spatial_id: u32,
) -> Result<Option<Vec<Option<u32>>>, Error> {
    let Some(model) = &sequence.decoder_model_info else {
        return Ok(None);
    };
    if !bits.flag()? {
        return Ok(None);
    }
    let n = u32::from(model.buffer_removal_time_length_minus_1) + 1;
    let mut times = Vec::with_capacity(sequence.operating_points.len());
    for op in &sequence.operating_points {
        if op.operating_parameters_info.is_none() {
            times.push(None);
            continue;
        }
        let idc = u32::from(op.operating_point_idc);
        let in_t = (idc >> temporal_id) & 1 != 0;
        let in_s = (idc >> (spatial_id + 8)) & 1 != 0;
        if idc == 0 || (in_t && in_s) {
            times.push(Some(bits.f(n)?));
        } else {
            times.push(None);
        }
    }
    Ok(Some(times))
}

fn read_inter_refs(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    refs: &ReferenceStore,
    id_len: Option<u32>,
    current_frame_id: u32,
    order_hint: u32,
) -> Result<[usize; REFS_PER_FRAME], Error> {
    let short_signaling = sequence.enable_order_hint && bits.flag()?;
    let mut ref_frame_idx = if short_signaling {
        let last_idx = bits.f(3)? as usize;
        let gold_idx = bits.f(3)? as usize;
        set_frame_refs(
            refs,
            sequence.order_hint_bits,
            order_hint,
            last_idx,
            gold_idx,
        )?
    } else {
        [0; REFS_PER_FRAME]
    };

    for slot_idx in &mut ref_frame_idx {
        if !short_signaling {
            *slot_idx = bits.f(3)? as usize;
        }
        let slot = &refs.slots[*slot_idx];
        if !slot.valid {
            return Err(Error::Invalid(
                "6.8.2: ref_frame_idx names an invalid reference slot",
            ));
        }
        if slot.bit_depth != sequence.color_config.bit_depth
            || slot.subsampling_x != sequence.color_config.subsampling_x
            || slot.subsampling_y != sequence.color_config.subsampling_y
        {
            return Err(Error::Invalid(
                "6.8.2: reference frame does not match bit depth or subsampling",
            ));
        }
        if let (Some(ids), Some(id_len)) = (&sequence.frame_id_numbers, id_len) {
            let n = u32::from(ids.delta_frame_id_length_minus_2) + 2;
            let delta = bits.f(n)? + 1;
            let expected = (current_frame_id + (1u32 << id_len) - delta) % (1u32 << id_len);
            if expected != slot.frame_id {
                return Err(Error::Invalid(
                    "6.8.2: expectedFrameId does not match RefFrameId",
                ));
            }
        }
    }
    Ok(ref_frame_idx)
}

/// 5.9.3
pub(super) fn get_relative_dist(
    a: u32,
    b: u32,
    enable_order_hint: bool,
    order_hint_bits: u8,
) -> i32 {
    if !enable_order_hint {
        return 0;
    }
    let diff = a.wrapping_sub(b) as i32;
    let m = 1i32 << (order_hint_bits - 1);
    (diff & (m - 1)) - (diff & m)
}

/// 5.9.4
fn mark_ref_frames(
    refs: &mut ReferenceStore,
    id_len: u32,
    delta_frame_id_length_minus_2: u8,
    current_frame_id: u32,
) {
    let diff_len = u32::from(delta_frame_id_length_minus_2) + 2;
    let window = 1u32 << diff_len;
    for slot in &mut refs.slots {
        let invalid = if current_frame_id > window {
            slot.frame_id > current_frame_id || slot.frame_id < current_frame_id - window
        } else {
            slot.frame_id > current_frame_id
                && slot.frame_id < (1u32 << id_len) + current_frame_id - window
        };
        if invalid {
            slot.valid = false;
        }
    }
}

struct ImageSize {
    frame_width: u32,
    frame_height: u32,
    upscaled_width: u32,
    superres_denom: u32,
    render_width: u32,
    render_height: u32,
    mi_cols: u32,
    mi_rows: u32,
}

struct FrameTypeFlags {
    frame_type: u8,
    frame_is_intra: bool,
    show_frame: bool,
    showable_frame: bool,
    error_resilient_mode: bool,
    temporal_point_info: Option<u32>,
}

struct PrevFrameState {
    gm_params: [[i32; 6]; REFS_PER_FRAME],
    lf_ref_deltas: [i8; TOTAL_REFS_PER_FRAME],
    lf_mode_deltas: [i8; 2],
    seg_enabled: [[bool; SEG_LVL_MAX]; MAX_SEGMENTS],
    seg_data: [[i32; SEG_LVL_MAX]; MAX_SEGMENTS],
}

#[derive(Clone, Copy)]
struct SuperresWidth {
    frame_width: u32,
    upscaled_width: u32,
    denom: u32,
}

#[derive(Clone, Copy)]
struct ChromaDeltaQ {
    u_dc: i32,
    u_ac: i32,
    v_dc: i32,
    v_ac: i32,
}

#[derive(Clone, Copy)]
struct SegFeatureSpec {
    bits: u32,
    signed: bool,
    limit: i32,
}

#[derive(Clone, Copy)]
struct SegUpdateFlags {
    update_map: bool,
    temporal_update: bool,
    update_data: bool,
}

struct LosslessInfo {
    lossless_array: [bool; MAX_SEGMENTS],
    coded_lossless: bool,
    seg_qm_level: [[u8; MAX_SEGMENTS]; 3],
}

struct TileLayout {
    tile_cols_log2: u32,
    tile_rows_log2: u32,
    mi_col_starts: Vec<u32>,
    mi_row_starts: Vec<u32>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct GrainChromaScaling {
    pub mult: u8,
    pub luma_mult: u8,
    pub offset: u16,
}

/// 5.9.5, 5.9.6
fn read_frame_and_render_size(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    frame_size_override_flag: bool,
) -> Result<ImageSize, Error> {
    let (raw_w, frame_height) = frame_size(bits, sequence, frame_size_override_flag)?;
    let sr = superres_params(bits, sequence, raw_w)?;
    let (mi_cols, mi_rows) = compute_image_size(sr.frame_width, frame_height);
    let (render_width, render_height) = render_size(bits, sr.upscaled_width, frame_height)?;
    Ok(ImageSize {
        frame_width: sr.frame_width,
        frame_height,
        upscaled_width: sr.upscaled_width,
        superres_denom: sr.denom,
        render_width,
        render_height,
        mi_cols,
        mi_rows,
    })
}

/// 5.9.5
fn frame_size(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    frame_size_override_flag: bool,
) -> Result<(u32, u32), Error> {
    if !frame_size_override_flag {
        return Ok((
            sequence.max_frame_width_minus_1 + 1,
            sequence.max_frame_height_minus_1 + 1,
        ));
    }
    let w = bits.f(u32::from(sequence.frame_width_bits_minus_1) + 1)?;
    let h = bits.f(u32::from(sequence.frame_height_bits_minus_1) + 1)?;
    if w > sequence.max_frame_width_minus_1 {
        return Err(Error::Invalid(
            "6.8.4: frame_width_minus_1 exceeds max_frame_width_minus_1",
        ));
    }
    if h > sequence.max_frame_height_minus_1 {
        return Err(Error::Invalid(
            "6.8.4: frame_height_minus_1 exceeds max_frame_height_minus_1",
        ));
    }
    Ok((w + 1, h + 1))
}

/// 5.9.6
fn render_size(
    bits: &mut Bits,
    upscaled_width: u32,
    frame_height: u32,
) -> Result<(u32, u32), Error> {
    if bits.flag()? {
        Ok((bits.f(16)? + 1, bits.f(16)? + 1))
    } else {
        Ok((upscaled_width, frame_height))
    }
}

/// 5.9.7
fn frame_size_with_refs(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    refs: &ReferenceStore,
    ref_frame_idx: &[usize; REFS_PER_FRAME],
    frame_size_override_flag: bool,
) -> Result<ImageSize, Error> {
    for &slot_idx in ref_frame_idx {
        if bits.flag()? {
            let slot = &refs.slots[slot_idx];
            let sr = superres_params(bits, sequence, slot.upscaled_width)?;
            let (mi_cols, mi_rows) = compute_image_size(sr.frame_width, slot.frame_height);
            return Ok(ImageSize {
                frame_width: sr.frame_width,
                frame_height: slot.frame_height,
                upscaled_width: sr.upscaled_width,
                superres_denom: sr.denom,
                render_width: slot.render_width,
                render_height: slot.render_height,
                mi_cols,
                mi_rows,
            });
        }
    }
    read_frame_and_render_size(bits, sequence, frame_size_override_flag)
}

/// 6.8.6
fn check_inter_frame_size(
    size: &ImageSize,
    refs: &ReferenceStore,
    ref_frame_idx: &[usize; REFS_PER_FRAME],
) -> Result<(), Error> {
    for &slot_idx in ref_frame_idx {
        let slot = &refs.slots[slot_idx];
        if 2 * size.frame_width < slot.upscaled_width
            || 2 * size.frame_height < slot.frame_height
            || size.frame_width > 16 * slot.upscaled_width
            || size.frame_height > 16 * slot.frame_height
        {
            return Err(Error::Invalid(
                "6.8.6: frame size is outside the reference scaling range",
            ));
        }
    }
    Ok(())
}

/// 5.9.8
fn superres_params(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    raw_width: u32,
) -> Result<SuperresWidth, Error> {
    let use_superres = sequence.enable_superres && bits.flag()?;
    let denom = if use_superres {
        bits.f(SUPERRES_DENOM_BITS)? + SUPERRES_DENOM_MIN
    } else {
        SUPERRES_NUM
    };
    let upscaled_width = raw_width;
    let frame_width = (upscaled_width * SUPERRES_NUM + (denom / 2)) / denom;
    Ok(SuperresWidth {
        frame_width,
        upscaled_width,
        denom,
    })
}

/// 5.9.9
fn compute_image_size(frame_width: u32, frame_height: u32) -> (u32, u32) {
    (2 * ((frame_width + 7) >> 3), 2 * ((frame_height + 7) >> 3))
}

/// 5.9.10
fn read_interpolation_filter(bits: &mut Bits) -> Result<u8, Error> {
    if bits.flag()? {
        Ok(SWITCHABLE)
    } else {
        Ok(bits.f(2)? as u8)
    }
}

/// 5.9.11
fn loop_filter_params(
    bits: &mut Bits,
    num_planes: usize,
    coded_lossless: bool,
    allow_intrabc: bool,
    ref_deltas: &mut [i8; TOTAL_REFS_PER_FRAME],
    mode_deltas: &mut [i8; 2],
) -> Result<LoopFilterParams, Error> {
    if coded_lossless || allow_intrabc {
        *ref_deltas = DEFAULT_LF_REF_DELTAS;
        *mode_deltas = DEFAULT_LF_MODE_DELTAS;
        return Ok(LoopFilterParams {
            level: [0; 4],
            sharpness: 0,
            delta_enabled: false,
            delta_update: false,
            ref_deltas: *ref_deltas,
            mode_deltas: *mode_deltas,
        });
    }
    let mut level = [0u8; 4];
    level[0] = bits.f(6)? as u8;
    level[1] = bits.f(6)? as u8;
    if num_planes > 1 && (level[0] != 0 || level[1] != 0) {
        level[2] = bits.f(6)? as u8;
        level[3] = bits.f(6)? as u8;
    }
    let sharpness = bits.f(3)? as u8;
    let delta_enabled = bits.flag()?;
    let delta_update = delta_enabled && bits.flag()?;
    if delta_update {
        for delta in ref_deltas.iter_mut() {
            if bits.flag()? {
                *delta = bits.su(7)? as i8;
            }
        }
        for delta in mode_deltas.iter_mut() {
            if bits.flag()? {
                *delta = bits.su(7)? as i8;
            }
        }
    }
    Ok(LoopFilterParams {
        level,
        sharpness,
        delta_enabled,
        delta_update,
        ref_deltas: *ref_deltas,
        mode_deltas: *mode_deltas,
    })
}

/// 5.9.12
fn quantization_params(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    num_planes: usize,
) -> Result<QuantizationParams, Error> {
    let base_q_idx = bits.f(8)? as u8;
    let delta_q_y_dc = read_delta_q(bits)?;
    let chroma = if num_planes > 1 {
        let diff_uv_delta = sequence.color_config.separate_uv_delta_q && bits.flag()?;
        let u_dc = read_delta_q(bits)?;
        let u_ac = read_delta_q(bits)?;
        if diff_uv_delta {
            ChromaDeltaQ {
                u_dc,
                u_ac,
                v_dc: read_delta_q(bits)?,
                v_ac: read_delta_q(bits)?,
            }
        } else {
            ChromaDeltaQ {
                u_dc,
                u_ac,
                v_dc: u_dc,
                v_ac: u_ac,
            }
        }
    } else {
        ChromaDeltaQ {
            u_dc: 0,
            u_ac: 0,
            v_dc: 0,
            v_ac: 0,
        }
    };
    let qmatrix = if bits.flag()? {
        let qm_y = bits.f(4)? as u8;
        let qm_u = bits.f(4)? as u8;
        let qm_v = if sequence.color_config.separate_uv_delta_q {
            bits.f(4)? as u8
        } else {
            qm_u
        };
        Some([qm_y, qm_u, qm_v])
    } else {
        None
    };
    Ok(QuantizationParams {
        base_q_idx,
        delta_q_y_dc,
        delta_q_u_dc: chroma.u_dc,
        delta_q_u_ac: chroma.u_ac,
        delta_q_v_dc: chroma.v_dc,
        delta_q_v_ac: chroma.v_ac,
        qmatrix,
    })
}

/// 5.9.13
fn read_delta_q(bits: &mut Bits) -> Result<i32, Error> {
    if bits.flag()? { bits.su(7) } else { Ok(0) }
}

/// 5.9.14
fn segmentation_feature_spec(feature: usize) -> SegFeatureSpec {
    match feature {
        0 => SegFeatureSpec {
            bits: 8,
            signed: true,
            limit: 255,
        },
        1..=4 => SegFeatureSpec {
            bits: 6,
            signed: true,
            limit: MAX_LOOP_FILTER,
        },
        5 => SegFeatureSpec {
            bits: 3,
            signed: false,
            limit: 7,
        },
        _ => SegFeatureSpec {
            bits: 0,
            signed: false,
            limit: 0,
        },
    }
}

/// 5.9.14
fn segmentation_params(
    bits: &mut Bits,
    primary_ref_frame: u8,
    feature_enabled: &mut [[bool; SEG_LVL_MAX]; MAX_SEGMENTS],
    feature_data: &mut [[i32; SEG_LVL_MAX]; MAX_SEGMENTS],
) -> Result<Option<SegmentationParams>, Error> {
    if !bits.flag()? {
        *feature_enabled = [[false; SEG_LVL_MAX]; MAX_SEGMENTS];
        *feature_data = [[0; SEG_LVL_MAX]; MAX_SEGMENTS];
        return Ok(None);
    }
    let flags = if primary_ref_frame == PRIMARY_REF_NONE {
        SegUpdateFlags {
            update_map: true,
            temporal_update: false,
            update_data: true,
        }
    } else {
        let update_map = bits.flag()?;
        let temporal_update = update_map && bits.flag()?;
        let update_data = bits.flag()?;
        SegUpdateFlags {
            update_map,
            temporal_update,
            update_data,
        }
    };
    if flags.update_data {
        read_segmentation_data(bits, feature_enabled, feature_data)?;
    }
    let mut seg_id_pre_skip = false;
    let mut last_active_seg_id = 0u8;
    for (i, row) in feature_enabled.iter().enumerate() {
        for (j, &enabled) in row.iter().enumerate() {
            if enabled {
                last_active_seg_id = i as u8;
                if j >= SEG_LVL_REF_FRAME {
                    seg_id_pre_skip = true;
                }
            }
        }
    }
    Ok(Some(SegmentationParams {
        update_map: flags.update_map,
        temporal_update: flags.temporal_update,
        update_data: flags.update_data,
        feature_enabled: *feature_enabled,
        feature_data: *feature_data,
        seg_id_pre_skip,
        last_active_seg_id,
    }))
}

fn read_segmentation_data(
    bits: &mut Bits,
    feature_enabled: &mut [[bool; SEG_LVL_MAX]; MAX_SEGMENTS],
    feature_data: &mut [[i32; SEG_LVL_MAX]; MAX_SEGMENTS],
) -> Result<(), Error> {
    for i in 0..MAX_SEGMENTS {
        for j in 0..SEG_LVL_MAX {
            let enabled = bits.flag()?;
            feature_enabled[i][j] = enabled;
            if !enabled {
                feature_data[i][j] = 0;
                continue;
            }
            let spec = segmentation_feature_spec(j);
            feature_data[i][j] = if spec.signed {
                bits.su(1 + spec.bits)?.clamp(-spec.limit, spec.limit)
            } else {
                (bits.f(spec.bits)? as i32).clamp(0, spec.limit)
            };
        }
    }
    Ok(())
}

/// 5.9.2, 7.12.1 (`get_qindex(1, segment_id)`)
fn compute_lossless(
    quantization: &QuantizationParams,
    segmentation: Option<&SegmentationParams>,
) -> LosslessInfo {
    let mut lossless_array = [false; MAX_SEGMENTS];
    let mut coded_lossless = true;
    let mut seg_qm_level = [[0u8; MAX_SEGMENTS]; 3];
    for seg in 0..MAX_SEGMENTS {
        let qindex = match segmentation {
            Some(s) if s.feature_enabled[seg][SEG_LVL_ALT_Q] => {
                (i32::from(quantization.base_q_idx) + s.feature_data[seg][SEG_LVL_ALT_Q])
                    .clamp(0, 255) as u8
            }
            _ => quantization.base_q_idx,
        };
        let lossless = qindex == 0
            && quantization.delta_q_y_dc == 0
            && quantization.delta_q_u_ac == 0
            && quantization.delta_q_u_dc == 0
            && quantization.delta_q_v_ac == 0
            && quantization.delta_q_v_dc == 0;
        lossless_array[seg] = lossless;
        if !lossless {
            coded_lossless = false;
        }
        if let Some([qm_y, qm_u, qm_v]) = quantization.qmatrix {
            if lossless {
                seg_qm_level[0][seg] = 15;
                seg_qm_level[1][seg] = 15;
                seg_qm_level[2][seg] = 15;
            } else {
                seg_qm_level[0][seg] = qm_y;
                seg_qm_level[1][seg] = qm_u;
                seg_qm_level[2][seg] = qm_v;
            }
        }
    }
    LosslessInfo {
        lossless_array,
        coded_lossless,
        seg_qm_level,
    }
}

struct TileGrid {
    sb_cols: u32,
    sb_rows: u32,
    sb_shift: u32,
    mi_cols: u32,
    mi_rows: u32,
    max_tile_width_sb: u32,
    min_log2_tile_cols: u32,
    max_log2_tile_cols: u32,
    max_log2_tile_rows: u32,
    min_log2_tiles: u32,
}

/// 5.9.15
fn tile_info(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    mi_cols: u32,
    mi_rows: u32,
) -> Result<TileInfo, Error> {
    let sb_shift = if sequence.use_128x128_superblock {
        5
    } else {
        4
    };
    let sb_cols = (mi_cols + (1 << sb_shift) - 1) >> sb_shift;
    let sb_rows = (mi_rows + (1 << sb_shift) - 1) >> sb_shift;
    let sb_size = sb_shift + 2;
    let max_tile_width_sb = MAX_TILE_WIDTH >> sb_size;
    let max_tile_area_sb = MAX_TILE_AREA >> (2 * sb_size);
    let min_log2_tile_cols = tile_log2(max_tile_width_sb, sb_cols);
    let grid = TileGrid {
        sb_cols,
        sb_rows,
        sb_shift,
        mi_cols,
        mi_rows,
        max_tile_width_sb,
        min_log2_tile_cols,
        max_log2_tile_cols: tile_log2(1, sb_cols.min(MAX_TILE_COLS as u32)),
        max_log2_tile_rows: tile_log2(1, sb_rows.min(MAX_TILE_ROWS as u32)),
        min_log2_tiles: min_log2_tile_cols.max(tile_log2(max_tile_area_sb, sb_rows * sb_cols)),
    };

    let uniform = bits.flag()?;
    let TileLayout {
        tile_cols_log2,
        tile_rows_log2,
        mi_col_starts,
        mi_row_starts,
    } = if uniform {
        uniform_tiles(bits, &grid)?
    } else {
        non_uniform_tiles(bits, &grid)?
    };
    let tile_cols = mi_col_starts.len() - 1;
    let tile_rows = mi_row_starts.len() - 1;
    if tile_cols > MAX_TILE_COLS || tile_rows > MAX_TILE_ROWS {
        return Err(Error::Invalid("6.8.14: tile count exceeds maximum"));
    }
    let (context_update_tile_id, tile_size_bytes) = if tile_cols_log2 > 0 || tile_rows_log2 > 0 {
        let id = bits.f(tile_rows_log2 + tile_cols_log2)?;
        if id as usize >= tile_cols * tile_rows {
            return Err(Error::Invalid(
                "6.8.14: context_update_tile_id is not below TileCols * TileRows",
            ));
        }
        let size_bytes = bits.f(2)? as usize + 1;
        (id, size_bytes)
    } else {
        (0, 0)
    };
    Ok(TileInfo {
        uniform_tile_spacing_flag: uniform,
        tile_cols_log2,
        tile_rows_log2,
        tile_cols,
        tile_rows,
        mi_col_starts,
        mi_row_starts,
        context_update_tile_id,
        tile_size_bytes,
    })
}

fn uniform_tiles(bits: &mut Bits, grid: &TileGrid) -> Result<TileLayout, Error> {
    let mut tile_cols_log2 = grid.min_log2_tile_cols;
    while tile_cols_log2 < grid.max_log2_tile_cols && bits.flag()? {
        tile_cols_log2 += 1;
    }
    let tile_width_sb = (grid.sb_cols + (1 << tile_cols_log2) - 1) >> tile_cols_log2;
    let mut mi_col_starts = Vec::new();
    let mut start_sb = 0;
    while start_sb < grid.sb_cols {
        mi_col_starts.push(start_sb << grid.sb_shift);
        start_sb += tile_width_sb;
    }
    mi_col_starts.push(grid.mi_cols);

    let min_log2_tile_rows = grid.min_log2_tiles.saturating_sub(tile_cols_log2);
    let mut tile_rows_log2 = min_log2_tile_rows;
    while tile_rows_log2 < grid.max_log2_tile_rows && bits.flag()? {
        tile_rows_log2 += 1;
    }
    let tile_height_sb = (grid.sb_rows + (1 << tile_rows_log2) - 1) >> tile_rows_log2;
    let mut mi_row_starts = Vec::new();
    let mut start_sb = 0;
    while start_sb < grid.sb_rows {
        mi_row_starts.push(start_sb << grid.sb_shift);
        start_sb += tile_height_sb;
    }
    mi_row_starts.push(grid.mi_rows);
    Ok(TileLayout {
        tile_cols_log2,
        tile_rows_log2,
        mi_col_starts,
        mi_row_starts,
    })
}

fn non_uniform_tiles(bits: &mut Bits, grid: &TileGrid) -> Result<TileLayout, Error> {
    let mut widest_tile_sb = 0u32;
    let mut start_sb = 0u32;
    let mut mi_col_starts = Vec::new();
    while start_sb < grid.sb_cols {
        mi_col_starts.push(start_sb << grid.sb_shift);
        let max_width = (grid.sb_cols - start_sb).min(grid.max_tile_width_sb);
        let size_sb = bits.ns(max_width)? + 1;
        widest_tile_sb = widest_tile_sb.max(size_sb);
        start_sb += size_sb;
    }
    if start_sb != grid.sb_cols {
        return Err(Error::Invalid("6.8.14: tile columns do not sum to sbCols"));
    }
    mi_col_starts.push(grid.mi_cols);
    let tile_cols_log2 = tile_log2(1, (mi_col_starts.len() - 1) as u32);

    let max_tile_area_sb = if grid.min_log2_tiles > 0 {
        (grid.sb_rows * grid.sb_cols) >> (grid.min_log2_tiles + 1)
    } else {
        grid.sb_rows * grid.sb_cols
    };
    let max_tile_height_sb = (max_tile_area_sb / widest_tile_sb).max(1);
    let mut start_sb = 0u32;
    let mut mi_row_starts = Vec::new();
    while start_sb < grid.sb_rows {
        mi_row_starts.push(start_sb << grid.sb_shift);
        let max_height = (grid.sb_rows - start_sb).min(max_tile_height_sb);
        let size_sb = bits.ns(max_height)? + 1;
        start_sb += size_sb;
    }
    if start_sb != grid.sb_rows {
        return Err(Error::Invalid("6.8.14: tile rows do not sum to sbRows"));
    }
    mi_row_starts.push(grid.mi_rows);
    let tile_rows_log2 = tile_log2(1, (mi_row_starts.len() - 1) as u32);
    Ok(TileLayout {
        tile_cols_log2,
        tile_rows_log2,
        mi_col_starts,
        mi_row_starts,
    })
}

/// 5.9.16
fn tile_log2(blk_size: u32, target: u32) -> u32 {
    let mut k = 0;
    while (blk_size << k) < target {
        k += 1;
    }
    k
}

/// 5.9.17
fn delta_q_params(bits: &mut Bits, base_q_idx: u8) -> Result<Option<DeltaQParams>, Error> {
    if base_q_idx > 0 && bits.flag()? {
        Ok(Some(DeltaQParams {
            delta_q_res: bits.f(2)? as u8,
        }))
    } else {
        Ok(None)
    }
}

/// 5.9.18
fn delta_lf_params(
    bits: &mut Bits,
    delta_q_present: bool,
    allow_intrabc: bool,
) -> Result<Option<DeltaLfParams>, Error> {
    if delta_q_present && !allow_intrabc && bits.flag()? {
        Ok(Some(DeltaLfParams {
            delta_lf_res: bits.f(2)? as u8,
            delta_lf_multi: bits.flag()?,
        }))
    } else {
        Ok(None)
    }
}

/// 5.9.19
fn cdef_params(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    num_planes: usize,
    coded_lossless: bool,
    allow_intrabc: bool,
) -> Result<CdefParams, Error> {
    let mut params = CdefParams {
        cdef_damping: 3,
        cdef_bits: 0,
        y_pri_strength: [0; 8],
        y_sec_strength: [0; 8],
        uv_pri_strength: [0; 8],
        uv_sec_strength: [0; 8],
    };
    if coded_lossless || allow_intrabc || !sequence.enable_cdef {
        return Ok(params);
    }
    params.cdef_damping = bits.f(2)? as u8 + 3;
    params.cdef_bits = bits.f(2)? as u8;
    for i in 0..(1usize << params.cdef_bits) {
        params.y_pri_strength[i] = bits.f(4)? as u8;
        let mut y_sec = bits.f(2)? as u8;
        if y_sec == 3 {
            y_sec += 1;
        }
        params.y_sec_strength[i] = y_sec;
        if num_planes > 1 {
            params.uv_pri_strength[i] = bits.f(4)? as u8;
            let mut uv_sec = bits.f(2)? as u8;
            if uv_sec == 3 {
                uv_sec += 1;
            }
            params.uv_sec_strength[i] = uv_sec;
        }
    }
    Ok(params)
}

/// 5.9.20
fn lr_params(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    num_planes: usize,
    all_lossless: bool,
    allow_intrabc: bool,
) -> Result<LoopRestorationParams, Error> {
    let mut frame_restoration_type = [RESTORE_NONE; 3];
    let mut loop_restoration_size = [0u32; 3];
    if all_lossless || allow_intrabc || !sequence.enable_restoration {
        return Ok(LoopRestorationParams {
            frame_restoration_type,
            uses_lr: false,
            loop_restoration_size,
        });
    }
    let mut uses_lr = false;
    let mut uses_chroma_lr = false;
    for (i, slot) in frame_restoration_type
        .iter_mut()
        .enumerate()
        .take(num_planes)
    {
        let lr_type = bits.f(2)? as u8;
        *slot = match lr_type {
            0 => RESTORE_NONE,
            1 => RESTORE_SWITCHABLE,
            2 => RESTORE_WIENER,
            _ => RESTORE_SGRPROJ,
        };
        if *slot != RESTORE_NONE {
            uses_lr = true;
            if i > 0 {
                uses_chroma_lr = true;
            }
        }
    }
    if uses_lr {
        let mut lr_unit_shift = bits.f(1)?;
        if sequence.use_128x128_superblock {
            lr_unit_shift += 1;
        } else if lr_unit_shift != 0 {
            lr_unit_shift += bits.f(1)?;
        }
        loop_restoration_size[0] = RESTORATION_TILESIZE_MAX >> (2 - lr_unit_shift);
        let lr_uv_shift = if sequence.color_config.subsampling_x
            && sequence.color_config.subsampling_y
            && uses_chroma_lr
        {
            bits.f(1)?
        } else {
            0
        };
        loop_restoration_size[1] = loop_restoration_size[0] >> lr_uv_shift;
        loop_restoration_size[2] = loop_restoration_size[0] >> lr_uv_shift;
    }
    Ok(LoopRestorationParams {
        frame_restoration_type,
        uses_lr,
        loop_restoration_size,
    })
}

/// 5.9.21
fn read_tx_mode(bits: &mut Bits, coded_lossless: bool) -> Result<u8, Error> {
    if coded_lossless {
        Ok(ONLY_4X4)
    } else if bits.flag()? {
        Ok(TX_MODE_SELECT)
    } else {
        Ok(TX_MODE_LARGEST)
    }
}

/// 5.9.22
fn skip_mode_params(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    refs: &ReferenceStore,
    frame_is_intra: bool,
    reference_select: bool,
    ref_frame_idx: &[usize; REFS_PER_FRAME],
    order_hint: u32,
) -> Result<Option<[usize; 2]>, Error> {
    if frame_is_intra || !reference_select || !sequence.enable_order_hint {
        return Ok(None);
    }
    let rel = |a, b| get_relative_dist(a, b, true, sequence.order_hint_bits);
    let mut forward: Option<(usize, u32)> = None;
    let mut backward: Option<(usize, u32)> = None;
    for (i, &slot_idx) in ref_frame_idx.iter().enumerate() {
        let hint = refs.slots[slot_idx].order_hint;
        let dist = rel(hint, order_hint);
        if dist < 0 && forward.is_none_or(|(_, fh)| rel(hint, fh) > 0) {
            forward = Some((i, hint));
        } else if dist > 0 && backward.is_none_or(|(_, bh)| rel(hint, bh) < 0) {
            backward = Some((i, hint));
        }
    }
    let Some((fwd_idx, fwd_hint)) = forward else {
        return Ok(None);
    };
    let pair = if let Some((bwd_idx, _)) = backward {
        [
            LAST_FRAME + fwd_idx.min(bwd_idx),
            LAST_FRAME + fwd_idx.max(bwd_idx),
        ]
    } else {
        let mut second: Option<(usize, u32)> = None;
        for (i, &slot_idx) in ref_frame_idx.iter().enumerate() {
            let hint = refs.slots[slot_idx].order_hint;
            if rel(hint, fwd_hint) < 0 && second.is_none_or(|(_, sh)| rel(hint, sh) > 0) {
                second = Some((i, hint));
            }
        }
        let Some((fwd2_idx, _)) = second else {
            return Ok(None);
        };
        [
            LAST_FRAME + fwd_idx.min(fwd2_idx),
            LAST_FRAME + fwd_idx.max(fwd2_idx),
        ]
    };
    if bits.flag()? {
        Ok(Some(pair))
    } else {
        Ok(None)
    }
}

/// 5.9.23
fn frame_reference_mode(bits: &mut Bits, frame_is_intra: bool) -> Result<bool, Error> {
    if frame_is_intra {
        Ok(false)
    } else {
        bits.flag()
    }
}

/// 5.9.24
fn global_motion_params(
    bits: &mut Bits,
    frame_is_intra: bool,
    allow_high_precision_mv: bool,
    prev_gm_params: &[[i32; 6]; REFS_PER_FRAME],
) -> Result<([u8; REFS_PER_FRAME], [[i32; 6]; REFS_PER_FRAME]), Error> {
    let mut gm_type = [IDENTITY; REFS_PER_FRAME];
    let mut gm_params = identity_gm_params();
    if frame_is_intra {
        return Ok((gm_type, gm_params));
    }
    for r in 0..REFS_PER_FRAME {
        let kind = if !bits.flag()? {
            IDENTITY
        } else if bits.flag()? {
            ROTZOOM
        } else if bits.flag()? {
            TRANSLATION
        } else {
            AFFINE
        };
        gm_type[r] = kind;
        if kind >= ROTZOOM {
            gm_params[r][2] =
                read_global_param(bits, kind, 2, allow_high_precision_mv, prev_gm_params[r][2])?;
            gm_params[r][3] =
                read_global_param(bits, kind, 3, allow_high_precision_mv, prev_gm_params[r][3])?;
            if kind == AFFINE {
                gm_params[r][4] = read_global_param(
                    bits,
                    kind,
                    4,
                    allow_high_precision_mv,
                    prev_gm_params[r][4],
                )?;
                gm_params[r][5] = read_global_param(
                    bits,
                    kind,
                    5,
                    allow_high_precision_mv,
                    prev_gm_params[r][5],
                )?;
            } else {
                gm_params[r][4] = -gm_params[r][3];
                gm_params[r][5] = gm_params[r][2];
            }
        }
        if kind >= TRANSLATION {
            gm_params[r][0] =
                read_global_param(bits, kind, 0, allow_high_precision_mv, prev_gm_params[r][0])?;
            gm_params[r][1] =
                read_global_param(bits, kind, 1, allow_high_precision_mv, prev_gm_params[r][1])?;
        }
    }
    Ok((gm_type, gm_params))
}

/// 5.9.25
fn read_global_param(
    bits: &mut Bits,
    kind: u8,
    idx: usize,
    allow_high_precision_mv: bool,
    prev: i32,
) -> Result<i32, Error> {
    let (abs_bits, prec_bits) = if idx >= 2 {
        (GM_ABS_ALPHA_BITS, GM_ALPHA_PREC_BITS)
    } else if kind == TRANSLATION {
        let drop = u32::from(!allow_high_precision_mv);
        (
            GM_ABS_TRANS_ONLY_BITS - drop,
            GM_TRANS_ONLY_PREC_BITS - drop,
        )
    } else {
        (GM_ABS_TRANS_BITS, GM_TRANS_PREC_BITS)
    };
    let prec_diff = WARPEDMODEL_PREC_BITS - prec_bits;
    let round = if idx % 3 == 2 {
        1i32 << WARPEDMODEL_PREC_BITS
    } else {
        0
    };
    let sub = if idx % 3 == 2 { 1i32 << prec_bits } else { 0 };
    let mx = 1i32 << abs_bits;
    let r = (prev >> prec_diff) - sub;
    let decoded = decode_signed_subexp_with_ref(bits, -mx, mx + 1, r)?;
    Ok((decoded << prec_diff) + round)
}

/// 5.9.26
fn decode_signed_subexp_with_ref(
    bits: &mut Bits,
    low: i32,
    high: i32,
    r: i32,
) -> Result<i32, Error> {
    super::descriptor::decode_signed_subexp_with_ref(low, high, 3, r, |n| bits.f(n))
}

/// 5.9.30
fn film_grain_params(
    bits: &mut Bits,
    sequence: &SequenceHeader,
    refs: &ReferenceStore,
    frame_type: u8,
    show_frame: bool,
    showable_frame: bool,
    ref_frame_idx: &[usize; REFS_PER_FRAME],
) -> Result<Option<FilmGrainParams>, Error> {
    if !sequence.film_grain_params_present || (!show_frame && !showable_frame) {
        return Ok(None);
    }
    if !bits.flag()? {
        return Ok(None);
    }
    let grain_seed = bits.f(16)? as u16;
    let update_grain = if frame_type == INTER_FRAME {
        bits.flag()?
    } else {
        true
    };
    if !update_grain {
        let idx = bits.f(3)? as usize;
        if !ref_frame_idx.contains(&idx) {
            return Err(Error::Invalid(
                "6.8.20: film_grain_params_ref_idx is not in ref_frame_idx",
            ));
        }
        let mut grain = refs.slots[idx].saved_grain.clone();
        if let Some(grain) = &mut grain {
            grain.grain_seed = grain_seed;
        }
        return Ok(grain);
    }

    let (point_y_value, point_y_scaling) = read_grain_points(bits, 14)?;
    let mono = sequence.color_config.mono_chrome;
    let chroma_scaling_from_luma = !mono && bits.flag()?;
    let skip_chroma_points = mono
        || chroma_scaling_from_luma
        || (sequence.color_config.subsampling_x
            && sequence.color_config.subsampling_y
            && point_y_value.is_empty());
    let ((point_cb_value, point_cb_scaling), (point_cr_value, point_cr_scaling)) =
        if skip_chroma_points {
            ((Vec::new(), Vec::new()), (Vec::new(), Vec::new()))
        } else {
            let cb = read_grain_points(bits, 10)?;
            let cr = read_grain_points(bits, 10)?;
            if sequence.color_config.subsampling_x
                && sequence.color_config.subsampling_y
                && cb.0.is_empty() != cr.0.is_empty()
            {
                return Err(Error::Invalid(
                    "6.8.20: 4:2:0 film grain has points for only one chroma plane",
                ));
            }
            (cb, cr)
        };

    let grain_scaling_minus_8 = bits.f(2)? as u8;
    let ar_coeff_lag = bits.f(2)? as u8;
    let num_pos_luma = 2 * usize::from(ar_coeff_lag) * (usize::from(ar_coeff_lag) + 1);
    let mut ar_coeffs_y_plus_128 = Vec::new();
    let num_pos_chroma = if !point_y_value.is_empty() {
        for _ in 0..num_pos_luma {
            ar_coeffs_y_plus_128.push(bits.f(8)? as u8);
        }
        num_pos_luma + 1
    } else {
        num_pos_luma
    };
    let mut ar_coeffs_cb_plus_128 = Vec::new();
    if chroma_scaling_from_luma || !point_cb_value.is_empty() {
        for _ in 0..num_pos_chroma {
            ar_coeffs_cb_plus_128.push(bits.f(8)? as u8);
        }
    }
    let mut ar_coeffs_cr_plus_128 = Vec::new();
    if chroma_scaling_from_luma || !point_cr_value.is_empty() {
        for _ in 0..num_pos_chroma {
            ar_coeffs_cr_plus_128.push(bits.f(8)? as u8);
        }
    }
    let ar_coeff_shift_minus_6 = bits.f(2)? as u8;
    let grain_scale_shift = bits.f(2)? as u8;
    let mut read_chroma_scaling = |present: bool| -> Result<GrainChromaScaling, Error> {
        if !present {
            return Ok(GrainChromaScaling::default());
        }
        Ok(GrainChromaScaling {
            mult: bits.f(8)? as u8,
            luma_mult: bits.f(8)? as u8,
            offset: bits.f(9)? as u16,
        })
    };
    let cb = read_chroma_scaling(!point_cb_value.is_empty())?;
    let cr = read_chroma_scaling(!point_cr_value.is_empty())?;
    let overlap_flag = bits.flag()?;
    let clip_to_restricted_range = bits.flag()?;
    Ok(Some(FilmGrainParams {
        grain_seed,
        point_y_value,
        point_y_scaling,
        chroma_scaling_from_luma,
        point_cb_value,
        point_cb_scaling,
        point_cr_value,
        point_cr_scaling,
        grain_scaling_minus_8,
        ar_coeff_lag,
        ar_coeffs_y_plus_128,
        ar_coeffs_cb_plus_128,
        ar_coeffs_cr_plus_128,
        ar_coeff_shift_minus_6,
        grain_scale_shift,
        cb_mult: cb.mult,
        cb_luma_mult: cb.luma_mult,
        cb_offset: cb.offset,
        cr_mult: cr.mult,
        cr_luma_mult: cr.luma_mult,
        cr_offset: cr.offset,
        overlap_flag,
        clip_to_restricted_range,
    }))
}

fn read_grain_points(bits: &mut Bits, max_points: usize) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let count = bits.f(4)? as usize;
    if count > max_points {
        return Err(Error::Invalid("6.8.20: film grain point count past limit"));
    }
    let mut values = Vec::with_capacity(count);
    let mut scalings = Vec::with_capacity(count);
    for i in 0..count {
        let value = bits.f(8)? as u8;
        if i > 0 && value <= values[i - 1] {
            return Err(Error::Invalid(
                "6.8.20: film grain point values are not strictly increasing",
            ));
        }
        values.push(value);
        scalings.push(bits.f(8)? as u8);
    }
    Ok((values, scalings))
}

/// 5.9.31
fn temporal_point_info(bits: &mut Bits, sequence: &SequenceHeader) -> Result<u32, Error> {
    let Some(model) = &sequence.decoder_model_info else {
        return Ok(0);
    };
    bits.f(u32::from(model.frame_presentation_time_length_minus_1) + 1)
}

/// 7.8
fn set_frame_refs(
    refs: &ReferenceStore,
    order_hint_bits: u8,
    order_hint: u32,
    last_frame_idx: usize,
    gold_frame_idx: usize,
) -> Result<[usize; REFS_PER_FRAME], Error> {
    let mut ref_frame_idx = [None; REFS_PER_FRAME];
    ref_frame_idx[0] = Some(last_frame_idx);
    ref_frame_idx[GOLDEN_FRAME - LAST_FRAME] = Some(gold_frame_idx);

    let mut used = [false; NUM_REF_FRAMES];
    used[last_frame_idx] = true;
    used[gold_frame_idx] = true;

    let cur_frame_hint = 1i32 << (order_hint_bits - 1);
    let mut shifted = [0i32; NUM_REF_FRAMES];
    for (i, slot) in refs.slots.iter().enumerate() {
        shifted[i] =
            cur_frame_hint + get_relative_dist(slot.order_hint, order_hint, true, order_hint_bits);
    }
    if shifted[last_frame_idx] >= cur_frame_hint || shifted[gold_frame_idx] >= cur_frame_hint {
        return Err(Error::Invalid(
            "7.8: last or golden order hint is not before curFrameHint",
        ));
    }

    if let Some(r) = find_latest_backward(&shifted, &used, cur_frame_hint) {
        ref_frame_idx[ALTREF_FRAME - LAST_FRAME] = Some(r);
        used[r] = true;
    }
    if let Some(r) = find_earliest_backward(&shifted, &used, cur_frame_hint) {
        ref_frame_idx[BWDREF_FRAME - LAST_FRAME] = Some(r);
        used[r] = true;
    }
    if let Some(r) = find_earliest_backward(&shifted, &used, cur_frame_hint) {
        ref_frame_idx[ALTREF2_FRAME - LAST_FRAME] = Some(r);
        used[r] = true;
    }

    let ref_frame_list = [
        LAST2_FRAME,
        LAST3_FRAME,
        BWDREF_FRAME,
        ALTREF2_FRAME,
        ALTREF_FRAME,
    ];
    for ref_frame in ref_frame_list {
        let pos = ref_frame - LAST_FRAME;
        if ref_frame_idx[pos].is_none()
            && let Some(r) = find_latest_forward(&shifted, &used, cur_frame_hint)
        {
            ref_frame_idx[pos] = Some(r);
            used[r] = true;
        }
    }

    let mut earliest = 0usize;
    for i in 1..NUM_REF_FRAMES {
        if shifted[i] < shifted[earliest] {
            earliest = i;
        }
    }
    Ok(core::array::from_fn(|i| {
        ref_frame_idx[i].unwrap_or(earliest)
    }))
}

fn find_latest_backward(
    shifted: &[i32; NUM_REF_FRAMES],
    used: &[bool; NUM_REF_FRAMES],
    cur_frame_hint: i32,
) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for i in 0..NUM_REF_FRAMES {
        if !used[i] && shifted[i] >= cur_frame_hint && best.is_none_or(|(_, h)| shifted[i] >= h) {
            best = Some((i, shifted[i]));
        }
    }
    best.map(|(i, _)| i)
}

fn find_earliest_backward(
    shifted: &[i32; NUM_REF_FRAMES],
    used: &[bool; NUM_REF_FRAMES],
    cur_frame_hint: i32,
) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for i in 0..NUM_REF_FRAMES {
        if !used[i] && shifted[i] >= cur_frame_hint && best.is_none_or(|(_, h)| shifted[i] < h) {
            best = Some((i, shifted[i]));
        }
    }
    best.map(|(i, _)| i)
}

fn find_latest_forward(
    shifted: &[i32; NUM_REF_FRAMES],
    used: &[bool; NUM_REF_FRAMES],
    cur_frame_hint: i32,
) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for i in 0..NUM_REF_FRAMES {
        if !used[i] && shifted[i] < cur_frame_hint && best.is_none_or(|(_, h)| shifted[i] >= h) {
            best = Some((i, shifted[i]));
        }
    }
    best.map(|(i, _)| i)
}
