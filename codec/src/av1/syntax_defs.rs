//! 5.5 and 5.9: the sequence and frame headers.
//!
//! Generated mechanically from the AV1 Bitstream & Decoding Process Specification,
//! version 1.0.0-errata1 (`https://aomediacodec.github.io/av1-spec/av1-spec.pdf`), by `tools/extract-av1/extract.py`.
use super::super::Error;
use super::frame::{PAST, Syntax};
use super::tables_defs::{
    REMAP_LR_TYPE, SEGMENTATION_FEATURE_BITS, SEGMENTATION_FEATURE_MAX, SEGMENTATION_FEATURE_SIGNED,
};

pub(super) const AFFINE: i32 = 3;
pub(super) const ALTREF2_FRAME: i32 = 6;
pub(super) const ALTREF_FRAME: i32 = 7;
pub(super) const BILINEAR: i32 = 3;
pub(super) const BWDREF_FRAME: i32 = 5;
pub(super) const CP_BT_709: i32 = 1;
pub(super) const CP_UNSPECIFIED: i32 = 2;
pub(super) const CSP_UNKNOWN: i32 = 0;
pub(super) const EIGHTTAP: i32 = 0;
pub(super) const GM_ABS_ALPHA_BITS: i32 = 12;
pub(super) const GM_ABS_TRANS_BITS: i32 = 12;
pub(super) const GM_ABS_TRANS_ONLY_BITS: i32 = 9;
pub(super) const GM_ALPHA_PREC_BITS: i32 = 15;
pub(super) const GM_TRANS_ONLY_PREC_BITS: i32 = 3;
pub(super) const GM_TRANS_PREC_BITS: i32 = 6;
pub(super) const GOLDEN_FRAME: i32 = 4;
pub(super) const IDENTITY: i32 = 0;
pub(super) const INTER_FRAME: i32 = 1;
pub(super) const INTRA_FRAME: i32 = 0;
pub(super) const INTRA_ONLY_FRAME: i32 = 2;
pub(super) const KEY_FRAME: i32 = 0;
pub(super) const LAST2_FRAME: i32 = 2;
pub(super) const LAST3_FRAME: i32 = 3;
pub(super) const LAST_FRAME: i32 = 1;
pub(super) const MAX_LOOP_FILTER: i32 = 63;
pub(super) const MAX_SEGMENTS: i32 = 8;
pub(super) const MAX_TILE_AREA: i32 = 9437184;
pub(super) const MAX_TILE_COLS: i32 = 64;
pub(super) const MAX_TILE_ROWS: i32 = 64;
pub(super) const MAX_TILE_WIDTH: i32 = 4096;
pub(super) const MC_IDENTITY: i32 = 0;
pub(super) const MC_UNSPECIFIED: i32 = 2;
pub(super) const NUM_REF_FRAMES: i32 = 8;
pub(super) const ONLY_4X4: i32 = 0;
pub(super) const PRIMARY_REF_NONE: i32 = 7;
pub(super) const REFS_PER_FRAME: i32 = 7;
pub(super) const RESTORATION_TILESIZE_MAX: i32 = 256;
pub(super) const RESTORE_NONE: i32 = 0;
pub(super) const RESTORE_SGRPROJ: i32 = 2;
pub(super) const RESTORE_WIENER: i32 = 1;
pub(super) const ROTZOOM: i32 = 2;
pub(super) const SEG_LVL_ALT_Q: i32 = 0;
pub(super) const SEG_LVL_GLOBALMV: i32 = 7;
pub(super) const SEG_LVL_MAX: i32 = 8;
pub(super) const SEG_LVL_REF_FRAME: i32 = 5;
pub(super) const SEG_LVL_SKIP: i32 = 6;
pub(super) const SELECT_INTEGER_MV: i32 = 2;
pub(super) const SELECT_SCREEN_CONTENT_TOOLS: i32 = 2;
pub(super) const SUPERRES_DENOM_BITS: i32 = 3;
pub(super) const SUPERRES_DENOM_MIN: i32 = 9;
pub(super) const SUPERRES_NUM: i32 = 8;
pub(super) const SWITCHABLE: i32 = 4;
pub(super) const SWITCH_FRAME: i32 = 3;
pub(super) const TC_SRGB: i32 = 13;
pub(super) const TC_UNSPECIFIED: i32 = 2;
pub(super) const TOTAL_REFS_PER_FRAME: i32 = 8;
pub(super) const TRANSLATION: i32 = 1;
pub(super) const TX_MODE_LARGEST: i32 = 1;
pub(super) const TX_MODE_SELECT: i32 = 2;
pub(super) const WARPEDMODEL_PREC_BITS: i32 = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SequenceHeader {
    pub seq_profile: i32,
    pub still_picture: bool,
    pub reduced_still_picture_header: bool,
    pub timing_info_present_flag: bool,
    pub decoder_model_info_present_flag: bool,
    pub initial_display_delay_present_flag: bool,
    pub operating_points_cnt_minus_1: i32,
    pub operating_point_idc: [i32; 32],
    pub seq_level_idx: [i32; 32],
    pub seq_tier: [bool; 32],
    pub decoder_model_present_for_this_op: [bool; 32],
    pub initial_display_delay_present_for_this_op: [bool; 32],
    pub initial_display_delay_minus_1: [i32; 32],
    pub chosen_operating_point_idc: i32,
    pub frame_width_bits_minus_1: i32,
    pub frame_height_bits_minus_1: i32,
    pub max_frame_width_minus_1: i32,
    pub max_frame_height_minus_1: i32,
    pub frame_id_numbers_present_flag: bool,
    pub delta_frame_id_length_minus_2: i32,
    pub additional_frame_id_length_minus_1: i32,
    pub use_128x128_superblock: bool,
    pub enable_filter_intra: bool,
    pub enable_intra_edge_filter: bool,
    pub enable_interintra_compound: bool,
    pub enable_masked_compound: bool,
    pub enable_warped_motion: bool,
    pub enable_dual_filter: bool,
    pub enable_order_hint: bool,
    pub enable_jnt_comp: bool,
    pub enable_ref_frame_mvs: bool,
    pub seq_force_screen_content_tools: i32,
    pub seq_force_integer_mv: i32,
    pub order_hint_bits: i32,
    pub seq_choose_screen_content_tools: bool,
    pub seq_choose_integer_mv: bool,
    pub order_hint_bits_minus_1: i32,
    pub enable_superres: bool,
    pub enable_cdef: bool,
    pub enable_restoration: bool,
    pub film_grain_params_present: bool,
    pub num_units_in_display_tick: u32,
    pub time_scale: u32,
    pub equal_picture_interval: bool,
    pub num_ticks_per_picture_minus_1: u32,
    pub buffer_delay_length_minus_1: i32,
    pub num_units_in_decoding_tick: u32,
    pub buffer_removal_time_length_minus_1: i32,
    pub frame_presentation_time_length_minus_1: i32,
    pub decoder_buffer_delay: [i32; 32],
    pub encoder_buffer_delay: [i32; 32],
    pub low_delay_mode_flag: [bool; 32],
    pub high_bitdepth: bool,
    pub twelve_bit: bool,
    pub bit_depth: i32,
    pub mono_chrome: bool,
    pub num_planes: i32,
    pub color_description_present_flag: bool,
    pub color_primaries: i32,
    pub transfer_characteristics: i32,
    pub matrix_coefficients: i32,
    pub color_range: bool,
    pub subsampling_x: bool,
    pub subsampling_y: bool,
    pub chroma_sample_position: i32,
    pub separate_uv_delta_q: bool,
}

impl SequenceHeader {
    pub const ZERO: Self = Self {
        seq_profile: 0,
        still_picture: false,
        reduced_still_picture_header: false,
        timing_info_present_flag: false,
        decoder_model_info_present_flag: false,
        initial_display_delay_present_flag: false,
        operating_points_cnt_minus_1: 0,
        operating_point_idc: [0; 32],
        seq_level_idx: [0; 32],
        seq_tier: [false; 32],
        decoder_model_present_for_this_op: [false; 32],
        initial_display_delay_present_for_this_op: [false; 32],
        initial_display_delay_minus_1: [0; 32],
        chosen_operating_point_idc: 0,
        frame_width_bits_minus_1: 0,
        frame_height_bits_minus_1: 0,
        max_frame_width_minus_1: 0,
        max_frame_height_minus_1: 0,
        frame_id_numbers_present_flag: false,
        delta_frame_id_length_minus_2: 0,
        additional_frame_id_length_minus_1: 0,
        use_128x128_superblock: false,
        enable_filter_intra: false,
        enable_intra_edge_filter: false,
        enable_interintra_compound: false,
        enable_masked_compound: false,
        enable_warped_motion: false,
        enable_dual_filter: false,
        enable_order_hint: false,
        enable_jnt_comp: false,
        enable_ref_frame_mvs: false,
        seq_force_screen_content_tools: 0,
        seq_force_integer_mv: 0,
        order_hint_bits: 0,
        seq_choose_screen_content_tools: false,
        seq_choose_integer_mv: false,
        order_hint_bits_minus_1: 0,
        enable_superres: false,
        enable_cdef: false,
        enable_restoration: false,
        film_grain_params_present: false,
        num_units_in_display_tick: 0,
        time_scale: 0,
        equal_picture_interval: false,
        num_ticks_per_picture_minus_1: 0,
        buffer_delay_length_minus_1: 0,
        num_units_in_decoding_tick: 0,
        buffer_removal_time_length_minus_1: 0,
        frame_presentation_time_length_minus_1: 0,
        decoder_buffer_delay: [0; 32],
        encoder_buffer_delay: [0; 32],
        low_delay_mode_flag: [false; 32],
        high_bitdepth: false,
        twelve_bit: false,
        bit_depth: 0,
        mono_chrome: false,
        num_planes: 0,
        color_description_present_flag: false,
        color_primaries: 0,
        transfer_characteristics: 0,
        matrix_coefficients: 0,
        color_range: false,
        subsampling_x: false,
        subsampling_y: false,
        chroma_sample_position: 0,
        separate_uv_delta_q: false,
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilmGrainParams {
    pub apply_grain: bool,
    pub grain_seed: i32,
    pub update_grain: bool,
    pub film_grain_params_ref_idx: i32,
    pub num_y_points: i32,
    pub point_y_value: [i32; 14],
    pub point_y_scaling: [i32; 14],
    pub chroma_scaling_from_luma: bool,
    pub num_cb_points: i32,
    pub num_cr_points: i32,
    pub point_cb_value: [i32; 10],
    pub point_cb_scaling: [i32; 10],
    pub point_cr_value: [i32; 10],
    pub point_cr_scaling: [i32; 10],
    pub grain_scaling_minus_8: i32,
    pub ar_coeff_lag: i32,
    pub ar_coeffs_y_plus_128: [i32; 24],
    pub ar_coeffs_cb_plus_128: [i32; 25],
    pub ar_coeffs_cr_plus_128: [i32; 25],
    pub ar_coeff_shift_minus_6: i32,
    pub grain_scale_shift: i32,
    pub cb_mult: i32,
    pub cb_luma_mult: i32,
    pub cb_offset: i32,
    pub cr_mult: i32,
    pub cr_luma_mult: i32,
    pub cr_offset: i32,
    pub overlap_flag: bool,
    pub clip_to_restricted_range: bool,
}

impl FilmGrainParams {
    pub const ZERO: Self = Self {
        apply_grain: false,
        grain_seed: 0,
        update_grain: false,
        film_grain_params_ref_idx: 0,
        num_y_points: 0,
        point_y_value: [0; 14],
        point_y_scaling: [0; 14],
        chroma_scaling_from_luma: false,
        num_cb_points: 0,
        num_cr_points: 0,
        point_cb_value: [0; 10],
        point_cb_scaling: [0; 10],
        point_cr_value: [0; 10],
        point_cr_scaling: [0; 10],
        grain_scaling_minus_8: 0,
        ar_coeff_lag: 0,
        ar_coeffs_y_plus_128: [0; 24],
        ar_coeffs_cb_plus_128: [0; 25],
        ar_coeffs_cr_plus_128: [0; 25],
        ar_coeff_shift_minus_6: 0,
        grain_scale_shift: 0,
        cb_mult: 0,
        cb_luma_mult: 0,
        cb_offset: 0,
        cr_mult: 0,
        cr_luma_mult: 0,
        cr_offset: 0,
        overlap_flag: false,
        clip_to_restricted_range: false,
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodedFrameHeader {
    pub show_existing_frame: bool,
    pub frame_type: i32,
    pub frame_is_intra: bool,
    pub show_frame: bool,
    pub showable_frame: bool,
    pub frame_to_show_map_idx: i32,
    pub refresh_frame_flags: i32,
    pub display_frame_id: i32,
    pub error_resilient_mode: bool,
    pub order_hints: [i32; 8],
    pub disable_cdf_update: bool,
    pub allow_screen_content_tools: bool,
    pub force_integer_mv: bool,
    pub prev_frame_id: i32,
    pub current_frame_id: i32,
    pub frame_size_override_flag: bool,
    pub order_hint: i32,
    pub primary_ref_frame: i32,
    pub buffer_removal_time_present_flag: bool,
    pub buffer_removal_time: [i32; 32],
    pub allow_high_precision_mv: bool,
    pub use_ref_frame_mvs: bool,
    pub allow_intrabc: bool,
    pub ref_order_hint: [i32; 8],
    pub frame_refs_short_signaling: bool,
    pub last_frame_idx: i32,
    pub gold_frame_idx: i32,
    pub ref_frame_idx: [i32; 7],
    pub delta_frame_id_minus_1: i32,
    pub delta_frame_id: i32,
    pub expected_frame_id: [i32; 7],
    pub is_motion_mode_switchable: bool,
    pub ref_frame_sign_bias: [bool; 8],
    pub disable_frame_end_update_cdf: bool,
    pub coded_lossless: bool,
    pub lossless_array: [bool; 8],
    pub seg_qm_level: [[i32; 8]; 3],
    pub all_lossless: bool,
    pub allow_warped_motion: bool,
    pub reduced_tx_set: bool,
    pub frame_presentation_time: i32,
    pub frame_width_minus_1: i32,
    pub frame_height_minus_1: i32,
    pub frame_width: i32,
    pub frame_height: i32,
    pub use_superres: bool,
    pub coded_denom: i32,
    pub superres_denom: i32,
    pub upscaled_width: i32,
    pub mi_cols: i32,
    pub mi_rows: i32,
    pub render_and_frame_size_different: bool,
    pub render_width_minus_1: i32,
    pub render_height_minus_1: i32,
    pub render_width: i32,
    pub render_height: i32,
    pub found_ref: bool,
    pub is_filter_switchable: bool,
    pub interpolation_filter: i32,
    pub uniform_tile_spacing_flag: bool,
    pub tile_cols_log2: i32,
    pub increment_tile_cols_log2: bool,
    pub mi_col_starts: [i32; 65],
    pub tile_cols: i32,
    pub tile_rows_log2: i32,
    pub increment_tile_rows_log2: bool,
    pub mi_row_starts: [i32; 65],
    pub tile_rows: i32,
    pub width_in_sbs_minus_1: i32,
    pub height_in_sbs_minus_1: i32,
    pub context_update_tile_id: i32,
    pub tile_size_bytes_minus_1: i32,
    pub tile_size_bytes: i32,
    pub base_q_idx: i32,
    pub delta_qy_dc: i32,
    pub diff_uv_delta: bool,
    pub delta_qu_dc: i32,
    pub delta_qu_ac: i32,
    pub delta_qv_dc: i32,
    pub delta_qv_ac: i32,
    pub using_qmatrix: bool,
    pub qm_y: i32,
    pub qm_u: i32,
    pub qm_v: i32,
    pub delta_coded: bool,
    pub delta_q: i32,
    pub segmentation_enabled: bool,
    pub segmentation_update_map: bool,
    pub segmentation_temporal_update: bool,
    pub segmentation_update_data: bool,
    pub feature_value: i32,
    pub feature_present: bool,
    pub feature_enabled: [[bool; 8]; 8],
    pub feature_data: [[i32; 8]; 8],
    pub seg_id_pre_skip: bool,
    pub last_active_seg_id: i32,
    pub delta_q_res: i32,
    pub delta_q_present: bool,
    pub delta_lf_present: bool,
    pub delta_lf_res: i32,
    pub delta_lf_multi: bool,
    pub loop_filter_level: [i32; 4],
    pub loop_filter_ref_deltas: [i32; 8],
    pub loop_filter_mode_deltas: [i32; 2],
    pub loop_filter_sharpness: i32,
    pub loop_filter_delta_enabled: bool,
    pub loop_filter_delta_update: bool,
    pub update_ref_delta: bool,
    pub update_mode_delta: bool,
    pub cdef_bits: i32,
    pub cdef_y_pri_strength: [i32; 8],
    pub cdef_y_sec_strength: [i32; 8],
    pub cdef_uv_pri_strength: [i32; 8],
    pub cdef_uv_sec_strength: [i32; 8],
    pub cdef_damping: i32,
    pub cdef_damping_minus_3: i32,
    pub frame_restoration_type: [i32; 3],
    pub uses_lr: bool,
    pub lr_type: i32,
    pub lr_unit_shift: i32,
    pub lr_unit_extra_shift: bool,
    pub loop_restoration_size: [i32; 3],
    pub lr_uv_shift: bool,
    pub tx_mode: i32,
    pub tx_mode_select: bool,
    pub reference_select: bool,
    pub skip_mode_frame: [i32; 2],
    pub skip_mode_present: bool,
    pub gm_type: [i32; 8],
    pub gm_params: [[i32; 6]; 8],
    pub is_global: bool,
    pub is_rot_zoom: bool,
    pub is_translation: bool,
    pub subexp_final_bits: i32,
    pub subexp_more_bits: bool,
    pub subexp_bits: i32,
    pub temporal_id: i32,
    pub spatial_id: i32,
    pub prev_gm_params: [[i32; 6]; 8],
    pub film_grain: FilmGrainParams,
}

impl CodedFrameHeader {
    pub const ZERO: Self = Self {
        show_existing_frame: false,
        frame_type: 0,
        frame_is_intra: false,
        show_frame: false,
        showable_frame: false,
        frame_to_show_map_idx: 0,
        refresh_frame_flags: 0,
        display_frame_id: 0,
        error_resilient_mode: false,
        order_hints: [0; 8],
        disable_cdf_update: false,
        allow_screen_content_tools: false,
        force_integer_mv: false,
        prev_frame_id: 0,
        current_frame_id: 0,
        frame_size_override_flag: false,
        order_hint: 0,
        primary_ref_frame: 0,
        buffer_removal_time_present_flag: false,
        buffer_removal_time: [0; 32],
        allow_high_precision_mv: false,
        use_ref_frame_mvs: false,
        allow_intrabc: false,
        ref_order_hint: [0; 8],
        frame_refs_short_signaling: false,
        last_frame_idx: 0,
        gold_frame_idx: 0,
        ref_frame_idx: [0; 7],
        delta_frame_id_minus_1: 0,
        delta_frame_id: 0,
        expected_frame_id: [0; 7],
        is_motion_mode_switchable: false,
        ref_frame_sign_bias: [false; 8],
        disable_frame_end_update_cdf: false,
        coded_lossless: false,
        lossless_array: [false; 8],
        seg_qm_level: [[0; 8]; 3],
        all_lossless: false,
        allow_warped_motion: false,
        reduced_tx_set: false,
        frame_presentation_time: 0,
        frame_width_minus_1: 0,
        frame_height_minus_1: 0,
        frame_width: 0,
        frame_height: 0,
        use_superres: false,
        coded_denom: 0,
        superres_denom: 0,
        upscaled_width: 0,
        mi_cols: 0,
        mi_rows: 0,
        render_and_frame_size_different: false,
        render_width_minus_1: 0,
        render_height_minus_1: 0,
        render_width: 0,
        render_height: 0,
        found_ref: false,
        is_filter_switchable: false,
        interpolation_filter: 0,
        uniform_tile_spacing_flag: false,
        tile_cols_log2: 0,
        increment_tile_cols_log2: false,
        mi_col_starts: [0; 65],
        tile_cols: 0,
        tile_rows_log2: 0,
        increment_tile_rows_log2: false,
        mi_row_starts: [0; 65],
        tile_rows: 0,
        width_in_sbs_minus_1: 0,
        height_in_sbs_minus_1: 0,
        context_update_tile_id: 0,
        tile_size_bytes_minus_1: 0,
        tile_size_bytes: 0,
        base_q_idx: 0,
        delta_qy_dc: 0,
        diff_uv_delta: false,
        delta_qu_dc: 0,
        delta_qu_ac: 0,
        delta_qv_dc: 0,
        delta_qv_ac: 0,
        using_qmatrix: false,
        qm_y: 0,
        qm_u: 0,
        qm_v: 0,
        delta_coded: false,
        delta_q: 0,
        segmentation_enabled: false,
        segmentation_update_map: false,
        segmentation_temporal_update: false,
        segmentation_update_data: false,
        feature_value: 0,
        feature_present: false,
        feature_enabled: [[false; 8]; 8],
        feature_data: [[0; 8]; 8],
        seg_id_pre_skip: false,
        last_active_seg_id: 0,
        delta_q_res: 0,
        delta_q_present: false,
        delta_lf_present: false,
        delta_lf_res: 0,
        delta_lf_multi: false,
        loop_filter_level: [0; 4],
        loop_filter_ref_deltas: [0; 8],
        loop_filter_mode_deltas: [0; 2],
        loop_filter_sharpness: 0,
        loop_filter_delta_enabled: false,
        loop_filter_delta_update: false,
        update_ref_delta: false,
        update_mode_delta: false,
        cdef_bits: 0,
        cdef_y_pri_strength: [0; 8],
        cdef_y_sec_strength: [0; 8],
        cdef_uv_pri_strength: [0; 8],
        cdef_uv_sec_strength: [0; 8],
        cdef_damping: 0,
        cdef_damping_minus_3: 0,
        frame_restoration_type: [0; 3],
        uses_lr: false,
        lr_type: 0,
        lr_unit_shift: 0,
        lr_unit_extra_shift: false,
        loop_restoration_size: [0; 3],
        lr_uv_shift: false,
        tx_mode: 0,
        tx_mode_select: false,
        reference_select: false,
        skip_mode_frame: [0; 2],
        skip_mode_present: false,
        gm_type: [0; 8],
        gm_params: [[0; 6]; 8],
        is_global: false,
        is_rot_zoom: false,
        is_translation: false,
        subexp_final_bits: 0,
        subexp_more_bits: false,
        subexp_bits: 0,
        temporal_id: 0,
        spatial_id: 0,
        prev_gm_params: [[0; 6]; 8],
        film_grain: FilmGrainParams::ZERO,
    };
}

impl Syntax<'_, '_> {
    /// 5.5.1
    pub(super) fn sequence_header_obu(&mut self) -> Result<(), Error> {
        self.sequence.seq_profile = self.bits.f(3)? as i32;
        self.check_seq_profile()?;
        self.sequence.still_picture = self.bits.flag()?;
        self.sequence.reduced_still_picture_header = self.bits.flag()?;
        self.check_reduced_still_picture_header()?;
        if self.sequence.reduced_still_picture_header {
            self.sequence.timing_info_present_flag = false;
            self.sequence.decoder_model_info_present_flag = false;
            self.sequence.initial_display_delay_present_flag = false;
            self.sequence.operating_points_cnt_minus_1 = 0;
            self.sequence.operating_point_idc[0] = 0;
            self.sequence.seq_level_idx[0] = self.bits.f(5)? as i32;
            self.sequence.seq_tier[0] = false;
            self.sequence.decoder_model_present_for_this_op[0] = false;
            self.sequence.initial_display_delay_present_for_this_op[0] = false;
        } else {
            self.sequence.timing_info_present_flag = self.bits.flag()?;
            if self.sequence.timing_info_present_flag {
                self.timing_info()?;
                self.sequence.decoder_model_info_present_flag = self.bits.flag()?;
                if self.sequence.decoder_model_info_present_flag {
                    self.decoder_model_info()?;
                }
            } else {
                self.sequence.decoder_model_info_present_flag = false;
            }
            self.sequence.initial_display_delay_present_flag = self.bits.flag()?;
            self.sequence.operating_points_cnt_minus_1 = self.bits.f(5)? as i32;
            for i in 0..=self.sequence.operating_points_cnt_minus_1 {
                self.sequence.operating_point_idc[i as usize] = self.bits.f(12)? as i32;
                self.check_operating_point_idc(i)?;
                self.sequence.seq_level_idx[i as usize] = self.bits.f(5)? as i32;
                if self.sequence.seq_level_idx[i as usize] > 7 {
                    self.sequence.seq_tier[i as usize] = self.bits.flag()?;
                } else {
                    self.sequence.seq_tier[i as usize] = false;
                }
                if self.sequence.decoder_model_info_present_flag {
                    self.sequence.decoder_model_present_for_this_op[i as usize] =
                        self.bits.flag()?;
                    if self.sequence.decoder_model_present_for_this_op[i as usize] {
                        self.operating_parameters_info(i)?;
                    }
                } else {
                    self.sequence.decoder_model_present_for_this_op[i as usize] = false;
                }
                if self.sequence.initial_display_delay_present_flag {
                    self.sequence.initial_display_delay_present_for_this_op[i as usize] =
                        self.bits.flag()?;
                    if self.sequence.initial_display_delay_present_for_this_op[i as usize] {
                        self.sequence.initial_display_delay_minus_1[i as usize] =
                            self.bits.f(4)? as i32;
                    }
                }
            }
        }
        let operating_point = self.choose_operating_point()?;
        self.sequence.chosen_operating_point_idc =
            self.sequence.operating_point_idc[operating_point as usize];
        self.sequence.frame_width_bits_minus_1 = self.bits.f(4)? as i32;
        self.sequence.frame_height_bits_minus_1 = self.bits.f(4)? as i32;
        let n = self.sequence.frame_width_bits_minus_1 + 1;
        self.sequence.max_frame_width_minus_1 = self.bits.f(n as u32)? as i32;
        let n = self.sequence.frame_height_bits_minus_1 + 1;
        self.sequence.max_frame_height_minus_1 = self.bits.f(n as u32)? as i32;
        if self.sequence.reduced_still_picture_header {
            self.sequence.frame_id_numbers_present_flag = false;
        } else {
            self.sequence.frame_id_numbers_present_flag = self.bits.flag()?;
        }
        if self.sequence.frame_id_numbers_present_flag {
            self.sequence.delta_frame_id_length_minus_2 = self.bits.f(4)? as i32;
            self.sequence.additional_frame_id_length_minus_1 = self.bits.f(3)? as i32;
            self.check_additional_frame_id_length_minus_1()?;
        }
        self.sequence.use_128x128_superblock = self.bits.flag()?;
        self.sequence.enable_filter_intra = self.bits.flag()?;
        self.sequence.enable_intra_edge_filter = self.bits.flag()?;
        if self.sequence.reduced_still_picture_header {
            self.sequence.enable_interintra_compound = false;
            self.sequence.enable_masked_compound = false;
            self.sequence.enable_warped_motion = false;
            self.sequence.enable_dual_filter = false;
            self.sequence.enable_order_hint = false;
            self.sequence.enable_jnt_comp = false;
            self.sequence.enable_ref_frame_mvs = false;
            self.sequence.seq_force_screen_content_tools = SELECT_SCREEN_CONTENT_TOOLS;
            self.sequence.seq_force_integer_mv = SELECT_INTEGER_MV;
            self.sequence.order_hint_bits = 0;
        } else {
            self.sequence.enable_interintra_compound = self.bits.flag()?;
            self.sequence.enable_masked_compound = self.bits.flag()?;
            self.sequence.enable_warped_motion = self.bits.flag()?;
            self.sequence.enable_dual_filter = self.bits.flag()?;
            self.sequence.enable_order_hint = self.bits.flag()?;
            if self.sequence.enable_order_hint {
                self.sequence.enable_jnt_comp = self.bits.flag()?;
                self.sequence.enable_ref_frame_mvs = self.bits.flag()?;
            } else {
                self.sequence.enable_jnt_comp = false;
                self.sequence.enable_ref_frame_mvs = false;
            }
            self.sequence.seq_choose_screen_content_tools = self.bits.flag()?;
            if self.sequence.seq_choose_screen_content_tools {
                self.sequence.seq_force_screen_content_tools = SELECT_SCREEN_CONTENT_TOOLS;
            } else {
                self.sequence.seq_force_screen_content_tools = i32::from(self.bits.flag()?);
            }
            if self.sequence.seq_force_screen_content_tools > 0 {
                self.sequence.seq_choose_integer_mv = self.bits.flag()?;
                if self.sequence.seq_choose_integer_mv {
                    self.sequence.seq_force_integer_mv = SELECT_INTEGER_MV;
                } else {
                    self.sequence.seq_force_integer_mv = i32::from(self.bits.flag()?);
                }
            } else {
                self.sequence.seq_force_integer_mv = SELECT_INTEGER_MV;
            }
            if self.sequence.enable_order_hint {
                self.sequence.order_hint_bits_minus_1 = self.bits.f(3)? as i32;
                self.sequence.order_hint_bits = self.sequence.order_hint_bits_minus_1 + 1;
            } else {
                self.sequence.order_hint_bits = 0;
            }
        }
        self.sequence.enable_superres = self.bits.flag()?;
        self.sequence.enable_cdef = self.bits.flag()?;
        self.sequence.enable_restoration = self.bits.flag()?;
        self.color_config()?;
        self.check_color_config()?;
        self.sequence.film_grain_params_present = self.bits.flag()?;
        Ok(())
    }

    /// 5.5.3
    pub(super) fn timing_info(&mut self) -> Result<(), Error> {
        self.sequence.num_units_in_display_tick = self.bits.f(32)?;
        self.check_num_units_in_display_tick()?;
        self.sequence.time_scale = self.bits.f(32)?;
        self.check_time_scale()?;
        self.sequence.equal_picture_interval = self.bits.flag()?;
        if self.sequence.equal_picture_interval {
            self.sequence.num_ticks_per_picture_minus_1 = self.bits.uvlc()?;
            self.check_num_ticks_per_picture_minus_1()?;
        }
        Ok(())
    }

    /// 5.5.4
    pub(super) fn decoder_model_info(&mut self) -> Result<(), Error> {
        self.sequence.buffer_delay_length_minus_1 = self.bits.f(5)? as i32;
        self.sequence.num_units_in_decoding_tick = self.bits.f(32)?;
        self.check_num_units_in_decoding_tick()?;
        self.sequence.buffer_removal_time_length_minus_1 = self.bits.f(5)? as i32;
        self.sequence.frame_presentation_time_length_minus_1 = self.bits.f(5)? as i32;
        Ok(())
    }

    /// 5.5.5
    pub(super) fn operating_parameters_info(&mut self, op: i32) -> Result<(), Error> {
        let n = self.sequence.buffer_delay_length_minus_1 + 1;
        self.sequence.decoder_buffer_delay[op as usize] = self.bits.f(n as u32)? as i32;
        self.sequence.encoder_buffer_delay[op as usize] = self.bits.f(n as u32)? as i32;
        self.sequence.low_delay_mode_flag[op as usize] = self.bits.flag()?;
        Ok(())
    }

    /// 5.5.2
    pub(super) fn color_config(&mut self) -> Result<(), Error> {
        self.sequence.high_bitdepth = self.bits.flag()?;
        if (self.sequence.seq_profile == 2) && self.sequence.high_bitdepth {
            self.sequence.twelve_bit = self.bits.flag()?;
            self.sequence.bit_depth = if self.sequence.twelve_bit { 12 } else { 10 };
        } else if self.sequence.seq_profile <= 2 {
            self.sequence.bit_depth = if self.sequence.high_bitdepth { 10 } else { 8 };
        }
        if self.sequence.seq_profile == 1 {
            self.sequence.mono_chrome = false;
        } else {
            self.sequence.mono_chrome = self.bits.flag()?;
        }
        self.sequence.num_planes = if self.sequence.mono_chrome { 1 } else { 3 };
        self.sequence.color_description_present_flag = self.bits.flag()?;
        if self.sequence.color_description_present_flag {
            self.sequence.color_primaries = self.bits.f(8)? as i32;
            self.sequence.transfer_characteristics = self.bits.f(8)? as i32;
            self.sequence.matrix_coefficients = self.bits.f(8)? as i32;
        } else {
            self.sequence.color_primaries = CP_UNSPECIFIED;
            self.sequence.transfer_characteristics = TC_UNSPECIFIED;
            self.sequence.matrix_coefficients = MC_UNSPECIFIED;
        }
        if self.sequence.mono_chrome {
            self.sequence.color_range = self.bits.flag()?;
            self.sequence.subsampling_x = true;
            self.sequence.subsampling_y = true;
            self.sequence.chroma_sample_position = CSP_UNKNOWN;
            self.sequence.separate_uv_delta_q = false;
            return Ok(());
        } else if (self.sequence.color_primaries == CP_BT_709)
            && (self.sequence.transfer_characteristics == TC_SRGB)
            && (self.sequence.matrix_coefficients == MC_IDENTITY)
        {
            self.sequence.color_range = true;
            self.sequence.subsampling_x = false;
            self.sequence.subsampling_y = false;
        } else {
            self.sequence.color_range = self.bits.flag()?;
            if self.sequence.seq_profile == 0 {
                self.sequence.subsampling_x = true;
                self.sequence.subsampling_y = true;
            } else if self.sequence.seq_profile == 1 {
                self.sequence.subsampling_x = false;
                self.sequence.subsampling_y = false;
            } else if self.sequence.bit_depth == 12 {
                self.sequence.subsampling_x = self.bits.flag()?;
                if self.sequence.subsampling_x {
                    self.sequence.subsampling_y = self.bits.flag()?;
                } else {
                    self.sequence.subsampling_y = false;
                }
            } else {
                self.sequence.subsampling_x = true;
                self.sequence.subsampling_y = false;
            }
            if self.sequence.subsampling_x && self.sequence.subsampling_y {
                self.sequence.chroma_sample_position = self.bits.f(2)? as i32;
            }
        }
        self.sequence.separate_uv_delta_q = self.bits.flag()?;
        Ok(())
    }

    /// 5.9.30
    pub(super) fn film_grain_params(&mut self) -> Result<(), Error> {
        if (!self.sequence.film_grain_params_present)
            || ((!self.frame.show_frame) && (!self.frame.showable_frame))
        {
            self.reset_grain_params()?;
            return Ok(());
        }
        self.frame.film_grain.apply_grain = self.bits.flag()?;
        if !self.frame.film_grain.apply_grain {
            self.reset_grain_params()?;
            return Ok(());
        }
        self.frame.film_grain.grain_seed = self.bits.f(16)? as i32;
        if self.frame.frame_type == INTER_FRAME {
            self.frame.film_grain.update_grain = self.bits.flag()?;
        } else {
            self.frame.film_grain.update_grain = true;
        }
        if !self.frame.film_grain.update_grain {
            self.frame.film_grain.film_grain_params_ref_idx = self.bits.f(3)? as i32;
            self.check_film_grain_params_ref_idx()?;
            let temp_grain_seed = self.frame.film_grain.grain_seed;
            self.load_grain_params(self.frame.film_grain.film_grain_params_ref_idx)?;
            self.frame.film_grain.grain_seed = temp_grain_seed;
            return Ok(());
        }
        self.frame.film_grain.num_y_points = self.bits.f(4)? as i32;
        self.check_num_y_points()?;
        for i in 0..self.frame.film_grain.num_y_points {
            self.frame.film_grain.point_y_value[i as usize] = self.bits.f(8)? as i32;
            self.check_point_y_value(i)?;
            self.frame.film_grain.point_y_scaling[i as usize] = self.bits.f(8)? as i32;
        }
        if self.sequence.mono_chrome {
            self.frame.film_grain.chroma_scaling_from_luma = false;
        } else {
            self.frame.film_grain.chroma_scaling_from_luma = self.bits.flag()?;
        }
        if self.sequence.mono_chrome
            || self.frame.film_grain.chroma_scaling_from_luma
            || (self.sequence.subsampling_x
                && self.sequence.subsampling_y
                && (self.frame.film_grain.num_y_points == 0))
        {
            self.frame.film_grain.num_cb_points = 0;
            self.frame.film_grain.num_cr_points = 0;
        } else {
            self.frame.film_grain.num_cb_points = self.bits.f(4)? as i32;
            self.check_num_cb_points()?;
            for i in 0..self.frame.film_grain.num_cb_points {
                self.frame.film_grain.point_cb_value[i as usize] = self.bits.f(8)? as i32;
                self.check_point_cb_value(i)?;
                self.frame.film_grain.point_cb_scaling[i as usize] = self.bits.f(8)? as i32;
            }
            self.frame.film_grain.num_cr_points = self.bits.f(4)? as i32;
            self.check_num_cr_points()?;
            for i in 0..self.frame.film_grain.num_cr_points {
                self.frame.film_grain.point_cr_value[i as usize] = self.bits.f(8)? as i32;
                self.check_point_cr_value(i)?;
                self.frame.film_grain.point_cr_scaling[i as usize] = self.bits.f(8)? as i32;
            }
        }
        self.frame.film_grain.grain_scaling_minus_8 = self.bits.f(2)? as i32;
        self.frame.film_grain.ar_coeff_lag = self.bits.f(2)? as i32;
        let num_pos_luma =
            (2 * self.frame.film_grain.ar_coeff_lag) * (self.frame.film_grain.ar_coeff_lag + 1);
        let num_pos_chroma;
        if self.frame.film_grain.num_y_points != 0 {
            num_pos_chroma = num_pos_luma + 1;
            for i in 0..num_pos_luma {
                self.frame.film_grain.ar_coeffs_y_plus_128[i as usize] = self.bits.f(8)? as i32;
            }
        } else {
            num_pos_chroma = num_pos_luma;
        }
        if self.frame.film_grain.chroma_scaling_from_luma
            || (self.frame.film_grain.num_cb_points != 0)
        {
            for i in 0..num_pos_chroma {
                self.frame.film_grain.ar_coeffs_cb_plus_128[i as usize] = self.bits.f(8)? as i32;
            }
        }
        if self.frame.film_grain.chroma_scaling_from_luma
            || (self.frame.film_grain.num_cr_points != 0)
        {
            for i in 0..num_pos_chroma {
                self.frame.film_grain.ar_coeffs_cr_plus_128[i as usize] = self.bits.f(8)? as i32;
            }
        }
        self.frame.film_grain.ar_coeff_shift_minus_6 = self.bits.f(2)? as i32;
        self.frame.film_grain.grain_scale_shift = self.bits.f(2)? as i32;
        if self.frame.film_grain.num_cb_points != 0 {
            self.frame.film_grain.cb_mult = self.bits.f(8)? as i32;
            self.frame.film_grain.cb_luma_mult = self.bits.f(8)? as i32;
            self.frame.film_grain.cb_offset = self.bits.f(9)? as i32;
        }
        if self.frame.film_grain.num_cr_points != 0 {
            self.frame.film_grain.cr_mult = self.bits.f(8)? as i32;
            self.frame.film_grain.cr_luma_mult = self.bits.f(8)? as i32;
            self.frame.film_grain.cr_offset = self.bits.f(9)? as i32;
        }
        self.frame.film_grain.overlap_flag = self.bits.flag()?;
        self.frame.film_grain.clip_to_restricted_range = self.bits.flag()?;
        Ok(())
    }

    /// 5.9.2
    pub(super) fn uncompressed_header(&mut self) -> Result<(), Error> {
        let mut id_len = 0;
        if self.sequence.frame_id_numbers_present_flag {
            id_len = (self.sequence.additional_frame_id_length_minus_1
                + self.sequence.delta_frame_id_length_minus_2)
                + 3;
        }
        let all_frames = (1 << NUM_REF_FRAMES) - 1;
        if self.sequence.reduced_still_picture_header {
            self.frame.show_existing_frame = false;
            self.frame.frame_type = KEY_FRAME;
            self.frame.frame_is_intra = true;
            self.frame.show_frame = true;
            self.frame.showable_frame = false;
        } else {
            self.frame.show_existing_frame = self.bits.flag()?;
            self.check_show_existing_frame()?;
            if self.frame.show_existing_frame {
                self.frame.frame_to_show_map_idx = self.bits.f(3)? as i32;
                self.check_frame_to_show_map_idx()?;
                if self.sequence.decoder_model_info_present_flag
                    && (!self.sequence.equal_picture_interval)
                {
                    self.temporal_point_info()?;
                }
                self.frame.refresh_frame_flags = 0;
                if self.sequence.frame_id_numbers_present_flag {
                    self.frame.display_frame_id = self.bits.f(id_len as u32)? as i32;
                    self.check_display_frame_id()?;
                }
                self.frame.frame_type = self.refs.slots[self.frame.frame_to_show_map_idx as usize]
                    .frame
                    .frame_type;
                if self.frame.frame_type == KEY_FRAME {
                    self.frame.refresh_frame_flags = all_frames;
                }
                if self.sequence.film_grain_params_present {
                    self.load_grain_params(self.frame.frame_to_show_map_idx)?;
                }
                return Ok(());
            }
            self.frame.frame_type = self.bits.f(2)? as i32;
            self.frame.frame_is_intra =
                (self.frame.frame_type == INTRA_ONLY_FRAME) || (self.frame.frame_type == KEY_FRAME);
            self.frame.show_frame = self.bits.flag()?;
            if self.frame.show_frame
                && self.sequence.decoder_model_info_present_flag
                && (!self.sequence.equal_picture_interval)
            {
                self.temporal_point_info()?;
            }
            if self.frame.show_frame {
                self.frame.showable_frame = self.frame.frame_type != KEY_FRAME;
            } else {
                self.frame.showable_frame = self.bits.flag()?;
            }
            if (self.frame.frame_type == SWITCH_FRAME)
                || ((self.frame.frame_type == KEY_FRAME) && self.frame.show_frame)
            {
                self.frame.error_resilient_mode = true;
            } else {
                self.frame.error_resilient_mode = self.bits.flag()?;
            }
        }
        if (self.frame.frame_type == KEY_FRAME) && self.frame.show_frame {
            for i in 0..NUM_REF_FRAMES {
                self.refs.slots[i as usize].valid = false;
                self.refs.slots[i as usize].frame.order_hint = 0;
            }
            for i in 0..REFS_PER_FRAME {
                self.frame.order_hints[(LAST_FRAME + i) as usize] = 0;
            }
        }
        self.frame.disable_cdf_update = self.bits.flag()?;
        if self.sequence.seq_force_screen_content_tools == SELECT_SCREEN_CONTENT_TOOLS {
            self.frame.allow_screen_content_tools = self.bits.flag()?;
        } else {
            self.frame.allow_screen_content_tools =
                self.sequence.seq_force_screen_content_tools != 0;
        }
        if self.frame.allow_screen_content_tools {
            if self.sequence.seq_force_integer_mv == SELECT_INTEGER_MV {
                self.frame.force_integer_mv = self.bits.flag()?;
            } else {
                self.frame.force_integer_mv = self.sequence.seq_force_integer_mv != 0;
            }
        } else {
            self.frame.force_integer_mv = false;
        }
        if self.frame.frame_is_intra {
            self.frame.force_integer_mv = true;
        }
        if self.sequence.frame_id_numbers_present_flag {
            self.frame.prev_frame_id = self.frame.current_frame_id;
            self.frame.current_frame_id = self.bits.f(id_len as u32)? as i32;
            self.check_current_frame_id()?;
            self.mark_ref_frames(id_len)?;
        } else {
            self.frame.current_frame_id = 0;
        }
        if self.frame.frame_type == SWITCH_FRAME {
            self.frame.frame_size_override_flag = true;
        } else if self.sequence.reduced_still_picture_header {
            self.frame.frame_size_override_flag = false;
        } else {
            self.frame.frame_size_override_flag = self.bits.flag()?;
        }
        self.frame.order_hint = self.bits.f(self.sequence.order_hint_bits as u32)? as i32;

        if self.frame.frame_is_intra || self.frame.error_resilient_mode {
            self.frame.primary_ref_frame = PRIMARY_REF_NONE;
        } else {
            self.frame.primary_ref_frame = self.bits.f(3)? as i32;
        }
        if self.sequence.decoder_model_info_present_flag {
            self.frame.buffer_removal_time_present_flag = self.bits.flag()?;
            if self.frame.buffer_removal_time_present_flag {
                for op_num in 0..=self.sequence.operating_points_cnt_minus_1 {
                    if self.sequence.decoder_model_present_for_this_op[op_num as usize] {
                        let op_pt_idc = self.sequence.operating_point_idc[op_num as usize];
                        let in_temporal_layer = (op_pt_idc >> self.frame.temporal_id) & 1;
                        let in_spatial_layer = (op_pt_idc >> (self.frame.spatial_id + 8)) & 1;
                        if (op_pt_idc == 0) || ((in_temporal_layer != 0) && (in_spatial_layer != 0))
                        {
                            let n = self.sequence.buffer_removal_time_length_minus_1 + 1;
                            self.frame.buffer_removal_time[op_num as usize] =
                                self.bits.f(n as u32)? as i32;
                        }
                    }
                }
            }
        }
        self.frame.allow_high_precision_mv = false;
        self.frame.use_ref_frame_mvs = false;
        self.frame.allow_intrabc = false;
        if (self.frame.frame_type == SWITCH_FRAME)
            || ((self.frame.frame_type == KEY_FRAME) && self.frame.show_frame)
        {
            self.frame.refresh_frame_flags = all_frames;
        } else {
            self.frame.refresh_frame_flags = self.bits.f(8)? as i32;
            self.check_refresh_frame_flags()?;
        }
        if ((!self.frame.frame_is_intra) || (self.frame.refresh_frame_flags != all_frames))
            && (self.frame.error_resilient_mode && self.sequence.enable_order_hint)
        {
            for i in 0..NUM_REF_FRAMES {
                self.frame.ref_order_hint[i as usize] =
                    self.bits.f(self.sequence.order_hint_bits as u32)? as i32;
                if self.frame.ref_order_hint[i as usize]
                    != self.refs.slots[i as usize].frame.order_hint
                {
                    self.refs.slots[i as usize].valid = false;
                }
            }
        }
        if self.frame.frame_is_intra {
            self.frame_size()?;
            self.render_size()?;
            if self.frame.allow_screen_content_tools
                && (self.frame.upscaled_width == self.frame.frame_width)
            {
                self.frame.allow_intrabc = self.bits.flag()?;
            }
        } else {
            if !self.sequence.enable_order_hint {
                self.frame.frame_refs_short_signaling = false;
            } else {
                self.frame.frame_refs_short_signaling = self.bits.flag()?;
                if self.frame.frame_refs_short_signaling {
                    self.frame.last_frame_idx = self.bits.f(3)? as i32;
                    self.frame.gold_frame_idx = self.bits.f(3)? as i32;
                    self.set_frame_refs()?;
                }
            }
            for i in 0..REFS_PER_FRAME {
                if !self.frame.frame_refs_short_signaling {
                    self.frame.ref_frame_idx[i as usize] = self.bits.f(3)? as i32;
                }
                if self.sequence.frame_id_numbers_present_flag {
                    let n = self.sequence.delta_frame_id_length_minus_2 + 2;
                    self.frame.delta_frame_id_minus_1 = self.bits.f(n as u32)? as i32;
                    self.frame.delta_frame_id = self.frame.delta_frame_id_minus_1 + 1;
                    self.frame.expected_frame_id[i as usize] =
                        ((self.frame.current_frame_id + (1 << id_len)) - self.frame.delta_frame_id)
                            % (1 << id_len);
                }
            }
            if self.frame.frame_size_override_flag && (!self.frame.error_resilient_mode) {
                self.frame_size_with_refs()?;
            } else {
                self.frame_size()?;
                self.render_size()?;
            }
            if self.frame.force_integer_mv {
                self.frame.allow_high_precision_mv = false;
            } else {
                self.frame.allow_high_precision_mv = self.bits.flag()?;
            }
            self.read_interpolation_filter()?;
            self.check_read_interpolation_filter()?;
            self.frame.is_motion_mode_switchable = self.bits.flag()?;
            if self.frame.error_resilient_mode || (!self.sequence.enable_ref_frame_mvs) {
                self.frame.use_ref_frame_mvs = false;
            } else {
                self.frame.use_ref_frame_mvs = self.bits.flag()?;
            }
            for i in 0..REFS_PER_FRAME {
                let ref_frame = LAST_FRAME + i;
                let hint = self.refs.slots[self.frame.ref_frame_idx[i as usize] as usize]
                    .frame
                    .order_hint;
                self.frame.order_hints[ref_frame as usize] = hint;
                self.frame.ref_frame_sign_bias[ref_frame as usize] =
                    (!(!self.sequence.enable_order_hint))
                        && (self.get_relative_dist(hint, self.frame.order_hint)? > 0);
            }
        }
        if self.sequence.reduced_still_picture_header || self.frame.disable_cdf_update {
            self.frame.disable_frame_end_update_cdf = true;
        } else {
            self.frame.disable_frame_end_update_cdf = self.bits.flag()?;
        }
        if self.frame.primary_ref_frame == PRIMARY_REF_NONE {
            self.setup_past_independence()?;
        } else {
            self.load_previous()?;
        }
        self.tile_info()?;
        self.quantization_params()?;
        self.segmentation_params()?;
        self.delta_q_params()?;
        self.delta_lf_params()?;
        self.frame.coded_lossless = true;
        for segment_id in 0..MAX_SEGMENTS {
            let qindex = self.get_qindex(1, segment_id)?;
            self.frame.lossless_array[segment_id as usize] = (qindex == 0)
                && (self.frame.delta_qy_dc == 0)
                && (self.frame.delta_qu_ac == 0)
                && (self.frame.delta_qu_dc == 0)
                && (self.frame.delta_qv_ac == 0)
                && (self.frame.delta_qv_dc == 0);
            if !self.frame.lossless_array[segment_id as usize] {
                self.frame.coded_lossless = false;
            }
            if self.frame.using_qmatrix {
                if self.frame.lossless_array[segment_id as usize] {
                    self.frame.seg_qm_level[0][segment_id as usize] = 15;
                    self.frame.seg_qm_level[1][segment_id as usize] = 15;
                    self.frame.seg_qm_level[2][segment_id as usize] = 15;
                } else {
                    self.frame.seg_qm_level[0][segment_id as usize] = self.frame.qm_y;
                    self.frame.seg_qm_level[1][segment_id as usize] = self.frame.qm_u;
                    self.frame.seg_qm_level[2][segment_id as usize] = self.frame.qm_v;
                }
            }
        }
        self.frame.all_lossless =
            self.frame.coded_lossless && (self.frame.frame_width == self.frame.upscaled_width);
        self.loop_filter_params()?;
        self.check_loop_filter_params()?;
        self.cdef_params()?;
        self.lr_params()?;
        self.read_tx_mode()?;
        self.frame_reference_mode()?;
        self.skip_mode_params()?;
        if self.frame.frame_is_intra
            || self.frame.error_resilient_mode
            || (!self.sequence.enable_warped_motion)
        {
            self.frame.allow_warped_motion = false;
        } else {
            self.frame.allow_warped_motion = self.bits.flag()?;
        }
        self.frame.reduced_tx_set = self.bits.flag()?;
        self.global_motion_params()?;
        self.film_grain_params()?;
        Ok(())
    }

    /// 5.9.31
    pub(super) fn temporal_point_info(&mut self) -> Result<(), Error> {
        let n = self.sequence.frame_presentation_time_length_minus_1 + 1;
        self.frame.frame_presentation_time = self.bits.f(n as u32)? as i32;
        Ok(())
    }

    /// 5.9.4
    pub(super) fn mark_ref_frames(&mut self, id_len: i32) -> Result<(), Error> {
        let diff_len = self.sequence.delta_frame_id_length_minus_2 + 2;
        for i in 0..NUM_REF_FRAMES {
            if self.frame.current_frame_id > (1 << diff_len) {
                if (self.refs.slots[i as usize].frame.current_frame_id
                    > self.frame.current_frame_id)
                    || (self.refs.slots[i as usize].frame.current_frame_id
                        < (self.frame.current_frame_id - (1 << diff_len)))
                {
                    self.refs.slots[i as usize].valid = false;
                }
            } else if (self.refs.slots[i as usize].frame.current_frame_id
                > self.frame.current_frame_id)
                && (self.refs.slots[i as usize].frame.current_frame_id
                    < (((1 << id_len) + self.frame.current_frame_id) - (1 << diff_len)))
            {
                self.refs.slots[i as usize].valid = false;
            }
        }
        Ok(())
    }

    /// 5.9.5
    pub(super) fn frame_size(&mut self) -> Result<(), Error> {
        if self.frame.frame_size_override_flag {
            let n = self.sequence.frame_width_bits_minus_1 + 1;
            self.frame.frame_width_minus_1 = self.bits.f(n as u32)? as i32;
            self.check_frame_width_minus_1()?;
            let n = self.sequence.frame_height_bits_minus_1 + 1;
            self.frame.frame_height_minus_1 = self.bits.f(n as u32)? as i32;
            self.check_frame_height_minus_1()?;
            self.frame.frame_width = self.frame.frame_width_minus_1 + 1;
            self.frame.frame_height = self.frame.frame_height_minus_1 + 1;
        } else {
            self.frame.frame_width = self.sequence.max_frame_width_minus_1 + 1;
            self.frame.frame_height = self.sequence.max_frame_height_minus_1 + 1;
        }
        self.superres_params()?;
        self.compute_image_size()?;
        Ok(())
    }

    /// 5.9.8
    pub(super) fn superres_params(&mut self) -> Result<(), Error> {
        if self.sequence.enable_superres {
            self.frame.use_superres = self.bits.flag()?;
        } else {
            self.frame.use_superres = false;
        }
        if self.frame.use_superres {
            self.frame.coded_denom = self.bits.f(SUPERRES_DENOM_BITS as u32)? as i32;
            self.frame.superres_denom = self.frame.coded_denom + SUPERRES_DENOM_MIN;
        } else {
            self.frame.superres_denom = SUPERRES_NUM;
        }
        self.frame.upscaled_width = self.frame.frame_width;
        self.frame.frame_width = ((self.frame.upscaled_width * SUPERRES_NUM)
            + (self.frame.superres_denom / 2))
            / self.frame.superres_denom;
        Ok(())
    }

    /// 5.9.9
    pub(super) fn compute_image_size(&mut self) -> Result<(), Error> {
        self.frame.mi_cols = 2 * ((self.frame.frame_width + 7) >> 3);
        self.frame.mi_rows = 2 * ((self.frame.frame_height + 7) >> 3);
        Ok(())
    }

    /// 5.9.6
    pub(super) fn render_size(&mut self) -> Result<(), Error> {
        self.frame.render_and_frame_size_different = self.bits.flag()?;
        if self.frame.render_and_frame_size_different {
            self.frame.render_width_minus_1 = self.bits.f(16)? as i32;
            self.frame.render_height_minus_1 = self.bits.f(16)? as i32;
            self.frame.render_width = self.frame.render_width_minus_1 + 1;
            self.frame.render_height = self.frame.render_height_minus_1 + 1;
        } else {
            self.frame.render_width = self.frame.upscaled_width;
            self.frame.render_height = self.frame.frame_height;
        }
        Ok(())
    }

    /// 5.9.7
    pub(super) fn frame_size_with_refs(&mut self) -> Result<(), Error> {
        let mut i = 0;
        while i < REFS_PER_FRAME {
            self.frame.found_ref = self.bits.flag()?;
            if self.frame.found_ref {
                self.frame.upscaled_width = self.refs.slots
                    [self.frame.ref_frame_idx[i as usize] as usize]
                    .frame
                    .upscaled_width;
                self.frame.frame_width = self.frame.upscaled_width;
                self.frame.frame_height = self.refs.slots
                    [self.frame.ref_frame_idx[i as usize] as usize]
                    .frame
                    .frame_height;
                self.frame.render_width = self.refs.slots
                    [self.frame.ref_frame_idx[i as usize] as usize]
                    .frame
                    .render_width;
                self.frame.render_height = self.refs.slots
                    [self.frame.ref_frame_idx[i as usize] as usize]
                    .frame
                    .render_height;
                break;
            }
            i += 1;
        }
        if !self.frame.found_ref {
            self.frame_size()?;
            self.render_size()?;
        } else {
            self.superres_params()?;
            self.compute_image_size()?;
        }
        Ok(())
    }

    /// 5.9.10
    pub(super) fn read_interpolation_filter(&mut self) -> Result<(), Error> {
        self.frame.is_filter_switchable = self.bits.flag()?;
        if self.frame.is_filter_switchable {
            self.frame.interpolation_filter = SWITCHABLE;
        } else {
            self.frame.interpolation_filter = self.bits.f(2)? as i32;
        }
        Ok(())
    }

    /// 5.9.3
    pub(super) fn get_relative_dist(&mut self, a: i32, b: i32) -> Result<i32, Error> {
        if !self.sequence.enable_order_hint {
            return Ok(0);
        }
        let mut diff = a - b;
        let m = 1 << (self.sequence.order_hint_bits - 1);
        diff = (diff & (m - 1)) - (diff & m);
        Ok(diff)
    }

    /// 5.9.15
    pub(super) fn tile_info(&mut self) -> Result<(), Error> {
        let sb_cols = if self.sequence.use_128x128_superblock {
            (self.frame.mi_cols + 31) >> 5
        } else {
            (self.frame.mi_cols + 15) >> 4
        };
        let sb_rows = if self.sequence.use_128x128_superblock {
            (self.frame.mi_rows + 31) >> 5
        } else {
            (self.frame.mi_rows + 15) >> 4
        };
        let sb_shift = if self.sequence.use_128x128_superblock {
            5
        } else {
            4
        };
        let sb_size = sb_shift + 2;
        let max_tile_width_sb = MAX_TILE_WIDTH >> sb_size;
        let max_tile_area_sb = MAX_TILE_AREA >> (2 * sb_size);
        let min_log2_tile_cols = self.tile_log2(max_tile_width_sb, sb_cols)?;
        let max_log2_tile_cols = self.tile_log2(1, sb_cols.min(MAX_TILE_COLS))?;
        let max_log2_tile_rows = self.tile_log2(1, sb_rows.min(MAX_TILE_ROWS))?;
        let min_log2_tiles =
            min_log2_tile_cols.max(self.tile_log2(max_tile_area_sb, sb_rows * sb_cols)?);
        self.frame.uniform_tile_spacing_flag = self.bits.flag()?;
        let mut i;
        let mut start_sb;
        if self.frame.uniform_tile_spacing_flag {
            self.frame.tile_cols_log2 = min_log2_tile_cols;
            while self.frame.tile_cols_log2 < max_log2_tile_cols {
                self.frame.increment_tile_cols_log2 = self.bits.flag()?;
                if self.frame.increment_tile_cols_log2 {
                    self.frame.tile_cols_log2 += 1;
                } else {
                    break;
                }
            }
            let tile_width_sb =
                ((sb_cols + (1 << self.frame.tile_cols_log2)) - 1) >> self.frame.tile_cols_log2;
            i = 0;
            start_sb = 0;
            while start_sb < sb_cols {
                *self.frame.mi_col_starts.get_mut(i as usize).ok_or(PAST)? = start_sb << sb_shift;
                i += 1;
                start_sb += tile_width_sb;
            }
            *self.frame.mi_col_starts.get_mut(i as usize).ok_or(PAST)? = self.frame.mi_cols;
            self.frame.tile_cols = i;
            let min_log2_tile_rows = (min_log2_tiles - self.frame.tile_cols_log2).max(0);
            self.frame.tile_rows_log2 = min_log2_tile_rows;
            while self.frame.tile_rows_log2 < max_log2_tile_rows {
                self.frame.increment_tile_rows_log2 = self.bits.flag()?;
                if self.frame.increment_tile_rows_log2 {
                    self.frame.tile_rows_log2 += 1;
                } else {
                    break;
                }
            }
            let tile_height_sb =
                ((sb_rows + (1 << self.frame.tile_rows_log2)) - 1) >> self.frame.tile_rows_log2;
            i = 0;
            start_sb = 0;
            while start_sb < sb_rows {
                *self.frame.mi_row_starts.get_mut(i as usize).ok_or(PAST)? = start_sb << sb_shift;
                i += 1;
                start_sb += tile_height_sb;
            }
            *self.frame.mi_row_starts.get_mut(i as usize).ok_or(PAST)? = self.frame.mi_rows;
            self.frame.tile_rows = i;
        } else {
            let mut widest_tile_sb = 0;
            start_sb = 0;
            i = 0;
            while start_sb < sb_cols {
                *self.frame.mi_col_starts.get_mut(i as usize).ok_or(PAST)? = start_sb << sb_shift;
                let max_width = (sb_cols - start_sb).min(max_tile_width_sb);
                self.frame.width_in_sbs_minus_1 = self.bits.ns(max_width as u32)? as i32;
                let size_sb = self.frame.width_in_sbs_minus_1 + 1;
                widest_tile_sb = size_sb.max(widest_tile_sb);
                start_sb += size_sb;
                i += 1;
            }
            *self.frame.mi_col_starts.get_mut(i as usize).ok_or(PAST)? = self.frame.mi_cols;
            self.frame.tile_cols = i;
            self.frame.tile_cols_log2 = self.tile_log2(1, self.frame.tile_cols)?;
            let max_tile_area_sb = if min_log2_tiles > 0 {
                (sb_rows * sb_cols) >> (min_log2_tiles + 1)
            } else {
                sb_rows * sb_cols
            };
            let max_tile_height_sb = (max_tile_area_sb / widest_tile_sb).max(1);
            start_sb = 0;
            i = 0;
            while start_sb < sb_rows {
                *self.frame.mi_row_starts.get_mut(i as usize).ok_or(PAST)? = start_sb << sb_shift;
                let max_height = (sb_rows - start_sb).min(max_tile_height_sb);
                self.frame.height_in_sbs_minus_1 = self.bits.ns(max_height as u32)? as i32;
                let size_sb = self.frame.height_in_sbs_minus_1 + 1;
                start_sb += size_sb;
                i += 1;
            }
            *self.frame.mi_row_starts.get_mut(i as usize).ok_or(PAST)? = self.frame.mi_rows;
            self.frame.tile_rows = i;
            self.frame.tile_rows_log2 = self.tile_log2(1, self.frame.tile_rows)?;
        }
        if (self.frame.tile_cols_log2 > 0) || (self.frame.tile_rows_log2 > 0) {
            self.frame.context_update_tile_id = self
                .bits
                .f((self.frame.tile_rows_log2 + self.frame.tile_cols_log2) as u32)?
                as i32;
            self.check_context_update_tile_id()?;
            self.frame.tile_size_bytes_minus_1 = self.bits.f(2)? as i32;
            self.frame.tile_size_bytes = self.frame.tile_size_bytes_minus_1 + 1;
        } else {
            self.frame.context_update_tile_id = 0;
        }
        Ok(())
    }

    /// 5.9.16
    pub(super) fn tile_log2(&mut self, blk_size: i32, target: i32) -> Result<i32, Error> {
        let mut k = 0;
        while (blk_size << k) < target {
            k += 1;
        }
        Ok(k)
    }

    /// 5.9.12
    pub(super) fn quantization_params(&mut self) -> Result<(), Error> {
        self.frame.base_q_idx = self.bits.f(8)? as i32;
        self.frame.delta_qy_dc = self.read_delta_q()?;
        if self.sequence.num_planes > 1 {
            if self.sequence.separate_uv_delta_q {
                self.frame.diff_uv_delta = self.bits.flag()?;
            } else {
                self.frame.diff_uv_delta = false;
            }
            self.frame.delta_qu_dc = self.read_delta_q()?;
            self.frame.delta_qu_ac = self.read_delta_q()?;
            if self.frame.diff_uv_delta {
                self.frame.delta_qv_dc = self.read_delta_q()?;
                self.frame.delta_qv_ac = self.read_delta_q()?;
            } else {
                self.frame.delta_qv_dc = self.frame.delta_qu_dc;
                self.frame.delta_qv_ac = self.frame.delta_qu_ac;
            }
        } else {
            self.frame.delta_qu_dc = 0;
            self.frame.delta_qu_ac = 0;
            self.frame.delta_qv_dc = 0;
            self.frame.delta_qv_ac = 0;
        }
        self.frame.using_qmatrix = self.bits.flag()?;
        if self.frame.using_qmatrix {
            self.frame.qm_y = self.bits.f(4)? as i32;
            self.frame.qm_u = self.bits.f(4)? as i32;
            if !self.sequence.separate_uv_delta_q {
                self.frame.qm_v = self.frame.qm_u;
            } else {
                self.frame.qm_v = self.bits.f(4)? as i32;
            }
        }
        Ok(())
    }

    /// 5.9.13
    pub(super) fn read_delta_q(&mut self) -> Result<i32, Error> {
        self.frame.delta_coded = self.bits.flag()?;
        if self.frame.delta_coded {
            self.frame.delta_q = self.bits.su((1 + 6) as u32)?;
        } else {
            self.frame.delta_q = 0;
        }
        Ok(self.frame.delta_q)
    }

    /// 5.9.14
    pub(super) fn segmentation_params(&mut self) -> Result<(), Error> {
        self.frame.segmentation_enabled = self.bits.flag()?;
        if self.frame.segmentation_enabled {
            if self.frame.primary_ref_frame == PRIMARY_REF_NONE {
                self.frame.segmentation_update_map = true;
                self.frame.segmentation_temporal_update = false;
                self.frame.segmentation_update_data = true;
            } else {
                self.frame.segmentation_update_map = self.bits.flag()?;
                if self.frame.segmentation_update_map {
                    self.frame.segmentation_temporal_update = self.bits.flag()?;
                }
                self.frame.segmentation_update_data = self.bits.flag()?;
            }
            if self.frame.segmentation_update_data {
                for i in 0..MAX_SEGMENTS {
                    for j in 0..SEG_LVL_MAX {
                        self.frame.feature_value = 0;
                        self.frame.feature_present = self.bits.flag()?;
                        self.frame.feature_enabled[i as usize][j as usize] =
                            self.frame.feature_present;
                        let mut clipped_value = 0;
                        if self.frame.feature_present {
                            let bits_to_read = SEGMENTATION_FEATURE_BITS[j as usize];
                            let limit = SEGMENTATION_FEATURE_MAX[j as usize];
                            if SEGMENTATION_FEATURE_SIGNED[j as usize] == 1 {
                                self.frame.feature_value =
                                    self.bits.su((1 + bits_to_read) as u32)?;
                                clipped_value = self.frame.feature_value.clamp(-limit, limit);
                            } else {
                                self.frame.feature_value = self.bits.f(bits_to_read as u32)? as i32;
                                clipped_value = self.frame.feature_value.clamp(0, limit);
                            }
                        }
                        self.frame.feature_data[i as usize][j as usize] = clipped_value;
                    }
                }
            }
        } else {
            for i in 0..MAX_SEGMENTS {
                for j in 0..SEG_LVL_MAX {
                    self.frame.feature_enabled[i as usize][j as usize] = false;
                    self.frame.feature_data[i as usize][j as usize] = 0;
                }
            }
        }
        self.frame.seg_id_pre_skip = false;
        self.frame.last_active_seg_id = 0;
        for i in 0..MAX_SEGMENTS {
            for j in 0..SEG_LVL_MAX {
                if self.frame.feature_enabled[i as usize][j as usize] {
                    self.frame.last_active_seg_id = i;
                    if j >= SEG_LVL_REF_FRAME {
                        self.frame.seg_id_pre_skip = true;
                    }
                }
            }
        }
        Ok(())
    }

    /// 5.9.17
    pub(super) fn delta_q_params(&mut self) -> Result<(), Error> {
        self.frame.delta_q_res = 0;
        self.frame.delta_q_present = false;
        if self.frame.base_q_idx > 0 {
            self.frame.delta_q_present = self.bits.flag()?;
        }
        if self.frame.delta_q_present {
            self.frame.delta_q_res = self.bits.f(2)? as i32;
        }
        Ok(())
    }

    /// 5.9.18
    pub(super) fn delta_lf_params(&mut self) -> Result<(), Error> {
        self.frame.delta_lf_present = false;
        self.frame.delta_lf_res = 0;
        self.frame.delta_lf_multi = false;
        if self.frame.delta_q_present {
            if !self.frame.allow_intrabc {
                self.frame.delta_lf_present = self.bits.flag()?;
            }
            if self.frame.delta_lf_present {
                self.frame.delta_lf_res = self.bits.f(2)? as i32;
                self.frame.delta_lf_multi = self.bits.flag()?;
            }
        }
        Ok(())
    }

    /// 5.9.11
    pub(super) fn loop_filter_params(&mut self) -> Result<(), Error> {
        if self.frame.coded_lossless || self.frame.allow_intrabc {
            self.frame.loop_filter_level[0] = 0;
            self.frame.loop_filter_level[1] = 0;
            self.frame.loop_filter_ref_deltas[INTRA_FRAME as usize] = 1;
            self.frame.loop_filter_ref_deltas[LAST_FRAME as usize] = 0;
            self.frame.loop_filter_ref_deltas[LAST2_FRAME as usize] = 0;
            self.frame.loop_filter_ref_deltas[LAST3_FRAME as usize] = 0;
            self.frame.loop_filter_ref_deltas[BWDREF_FRAME as usize] = 0;
            self.frame.loop_filter_ref_deltas[GOLDEN_FRAME as usize] = -1;
            self.frame.loop_filter_ref_deltas[ALTREF_FRAME as usize] = -1;
            self.frame.loop_filter_ref_deltas[ALTREF2_FRAME as usize] = -1;
            for i in 0..2 {
                self.frame.loop_filter_mode_deltas[i as usize] = 0;
            }
            return Ok(());
        }
        self.frame.loop_filter_level[0] = self.bits.f(6)? as i32;
        self.frame.loop_filter_level[1] = self.bits.f(6)? as i32;
        if (self.sequence.num_planes > 1)
            && ((self.frame.loop_filter_level[0] != 0) || (self.frame.loop_filter_level[1] != 0))
        {
            self.frame.loop_filter_level[2] = self.bits.f(6)? as i32;
            self.frame.loop_filter_level[3] = self.bits.f(6)? as i32;
        }
        self.frame.loop_filter_sharpness = self.bits.f(3)? as i32;
        self.frame.loop_filter_delta_enabled = self.bits.flag()?;
        if self.frame.loop_filter_delta_enabled {
            self.frame.loop_filter_delta_update = self.bits.flag()?;
            if self.frame.loop_filter_delta_update {
                for i in 0..TOTAL_REFS_PER_FRAME {
                    self.frame.update_ref_delta = self.bits.flag()?;
                    if self.frame.update_ref_delta {
                        self.frame.loop_filter_ref_deltas[i as usize] =
                            self.bits.su((1 + 6) as u32)?;
                    }
                }
                for i in 0..2 {
                    self.frame.update_mode_delta = self.bits.flag()?;
                    if self.frame.update_mode_delta {
                        self.frame.loop_filter_mode_deltas[i as usize] =
                            self.bits.su((1 + 6) as u32)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// 5.9.19
    pub(super) fn cdef_params(&mut self) -> Result<(), Error> {
        if self.frame.coded_lossless || self.frame.allow_intrabc || (!self.sequence.enable_cdef) {
            self.frame.cdef_bits = 0;
            self.frame.cdef_y_pri_strength[0] = 0;
            self.frame.cdef_y_sec_strength[0] = 0;
            self.frame.cdef_uv_pri_strength[0] = 0;
            self.frame.cdef_uv_sec_strength[0] = 0;
            self.frame.cdef_damping = 3;
            return Ok(());
        }
        self.frame.cdef_damping_minus_3 = self.bits.f(2)? as i32;
        self.frame.cdef_damping = self.frame.cdef_damping_minus_3 + 3;
        self.frame.cdef_bits = self.bits.f(2)? as i32;
        for i in 0..(1 << self.frame.cdef_bits) {
            self.frame.cdef_y_pri_strength[i as usize] = self.bits.f(4)? as i32;
            self.frame.cdef_y_sec_strength[i as usize] = self.bits.f(2)? as i32;
            if self.frame.cdef_y_sec_strength[i as usize] == 3 {
                self.frame.cdef_y_sec_strength[i as usize] += 1;
            }
            if self.sequence.num_planes > 1 {
                self.frame.cdef_uv_pri_strength[i as usize] = self.bits.f(4)? as i32;
                self.frame.cdef_uv_sec_strength[i as usize] = self.bits.f(2)? as i32;
                if self.frame.cdef_uv_sec_strength[i as usize] == 3 {
                    self.frame.cdef_uv_sec_strength[i as usize] += 1;
                }
            }
        }
        Ok(())
    }

    /// 5.9.20
    pub(super) fn lr_params(&mut self) -> Result<(), Error> {
        if self.frame.all_lossless
            || self.frame.allow_intrabc
            || (!self.sequence.enable_restoration)
        {
            self.frame.frame_restoration_type[0] = RESTORE_NONE;
            self.frame.frame_restoration_type[1] = RESTORE_NONE;
            self.frame.frame_restoration_type[2] = RESTORE_NONE;
            self.frame.uses_lr = false;
            return Ok(());
        }
        self.frame.uses_lr = false;
        let mut uses_chroma_lr = 0;
        for i in 0..self.sequence.num_planes {
            self.frame.lr_type = self.bits.f(2)? as i32;
            self.frame.frame_restoration_type[i as usize] =
                REMAP_LR_TYPE[self.frame.lr_type as usize];
            if self.frame.frame_restoration_type[i as usize] != RESTORE_NONE {
                self.frame.uses_lr = true;
                if i > 0 {
                    uses_chroma_lr = 1;
                }
            }
        }
        if self.frame.uses_lr {
            if self.sequence.use_128x128_superblock {
                self.frame.lr_unit_shift = i32::from(self.bits.flag()?);
                self.frame.lr_unit_shift += 1;
            } else {
                self.frame.lr_unit_shift = i32::from(self.bits.flag()?);
                if self.frame.lr_unit_shift != 0 {
                    self.frame.lr_unit_extra_shift = self.bits.flag()?;
                    self.frame.lr_unit_shift += i32::from(self.frame.lr_unit_extra_shift);
                }
            }
            self.frame.loop_restoration_size[0] =
                RESTORATION_TILESIZE_MAX >> (2 - self.frame.lr_unit_shift);
            if self.sequence.subsampling_x && self.sequence.subsampling_y && (uses_chroma_lr != 0) {
                self.frame.lr_uv_shift = self.bits.flag()?;
            } else {
                self.frame.lr_uv_shift = false;
            }
            self.frame.loop_restoration_size[1] =
                self.frame.loop_restoration_size[0] >> i32::from(self.frame.lr_uv_shift);
            self.frame.loop_restoration_size[2] =
                self.frame.loop_restoration_size[0] >> i32::from(self.frame.lr_uv_shift);
        }
        Ok(())
    }

    /// 5.9.21
    pub(super) fn read_tx_mode(&mut self) -> Result<(), Error> {
        if self.frame.coded_lossless {
            self.frame.tx_mode = ONLY_4X4;
        } else {
            self.frame.tx_mode_select = self.bits.flag()?;
            self.frame.tx_mode = if self.frame.tx_mode_select {
                TX_MODE_SELECT
            } else {
                TX_MODE_LARGEST
            };
        }
        Ok(())
    }

    /// 5.9.23
    pub(super) fn frame_reference_mode(&mut self) -> Result<(), Error> {
        if self.frame.frame_is_intra {
            self.frame.reference_select = false;
        } else {
            self.frame.reference_select = self.bits.flag()?;
        }
        Ok(())
    }

    /// 5.9.22
    pub(super) fn skip_mode_params(&mut self) -> Result<(), Error> {
        let skip_mode_allowed;
        if self.frame.frame_is_intra
            || (!self.frame.reference_select)
            || (!self.sequence.enable_order_hint)
        {
            skip_mode_allowed = 0;
        } else {
            let mut forward_idx = -1;
            let mut backward_idx = -1;
            let mut forward_hint = 0;
            let mut backward_hint = 0;
            for i in 0..REFS_PER_FRAME {
                let ref_hint = self.refs.slots[self.frame.ref_frame_idx[i as usize] as usize]
                    .frame
                    .order_hint;
                if self.get_relative_dist(ref_hint, self.frame.order_hint)? < 0 {
                    if (forward_idx < 0) || (self.get_relative_dist(ref_hint, forward_hint)? > 0) {
                        forward_idx = i;
                        forward_hint = ref_hint;
                    }
                } else if (self.get_relative_dist(ref_hint, self.frame.order_hint)? > 0)
                    && ((backward_idx < 0)
                        || (self.get_relative_dist(ref_hint, backward_hint)? < 0))
                {
                    backward_idx = i;
                    backward_hint = ref_hint;
                }
            }
            if forward_idx < 0 {
                skip_mode_allowed = 0;
            } else if backward_idx >= 0 {
                skip_mode_allowed = 1;
                self.frame.skip_mode_frame[0] = LAST_FRAME + forward_idx.min(backward_idx);
                self.frame.skip_mode_frame[1] = LAST_FRAME + forward_idx.max(backward_idx);
            } else {
                let mut second_forward_idx = -1;
                let mut second_forward_hint = 0;
                for i in 0..REFS_PER_FRAME {
                    let ref_hint = self.refs.slots[self.frame.ref_frame_idx[i as usize] as usize]
                        .frame
                        .order_hint;
                    if (self.get_relative_dist(ref_hint, forward_hint)? < 0)
                        && ((second_forward_idx < 0)
                            || (self.get_relative_dist(ref_hint, second_forward_hint)? > 0))
                    {
                        second_forward_idx = i;
                        second_forward_hint = ref_hint;
                    }
                }
                if second_forward_idx < 0 {
                    skip_mode_allowed = 0;
                } else {
                    skip_mode_allowed = 1;
                    self.frame.skip_mode_frame[0] =
                        LAST_FRAME + forward_idx.min(second_forward_idx);
                    self.frame.skip_mode_frame[1] =
                        LAST_FRAME + forward_idx.max(second_forward_idx);
                }
            }
        }
        if skip_mode_allowed != 0 {
            self.frame.skip_mode_present = self.bits.flag()?;
        } else {
            self.frame.skip_mode_present = false;
        }
        Ok(())
    }

    /// 5.9.24
    pub(super) fn global_motion_params(&mut self) -> Result<(), Error> {
        for ref_frame in LAST_FRAME..=ALTREF_FRAME {
            self.frame.gm_type[ref_frame as usize] = IDENTITY;
            for i in 0..6 {
                self.frame.gm_params[ref_frame as usize][i as usize] = if (i % 3) == 2 {
                    1 << WARPEDMODEL_PREC_BITS
                } else {
                    0
                };
            }
        }
        if self.frame.frame_is_intra {
            return Ok(());
        }
        for ref_frame in LAST_FRAME..=ALTREF_FRAME {
            self.frame.is_global = self.bits.flag()?;
            let kind;
            if self.frame.is_global {
                self.frame.is_rot_zoom = self.bits.flag()?;
                if self.frame.is_rot_zoom {
                    kind = ROTZOOM;
                } else {
                    self.frame.is_translation = self.bits.flag()?;
                    kind = if self.frame.is_translation {
                        TRANSLATION
                    } else {
                        AFFINE
                    };
                }
            } else {
                kind = IDENTITY;
            }
            self.frame.gm_type[ref_frame as usize] = kind;
            if kind >= ROTZOOM {
                self.read_global_param(kind, ref_frame, 2)?;
                self.read_global_param(kind, ref_frame, 3)?;
                if kind == AFFINE {
                    self.read_global_param(kind, ref_frame, 4)?;
                    self.read_global_param(kind, ref_frame, 5)?;
                } else {
                    self.frame.gm_params[ref_frame as usize][4] =
                        -self.frame.gm_params[ref_frame as usize][3];
                    self.frame.gm_params[ref_frame as usize][5] =
                        self.frame.gm_params[ref_frame as usize][2];
                }
            }
            if kind >= TRANSLATION {
                self.read_global_param(kind, ref_frame, 0)?;
                self.read_global_param(kind, ref_frame, 1)?;
            }
        }
        Ok(())
    }

    /// 5.9.25
    pub(super) fn read_global_param(
        &mut self,
        kind: i32,
        ref_frame: i32,
        idx: i32,
    ) -> Result<(), Error> {
        let mut abs_bits = GM_ABS_ALPHA_BITS;
        let mut prec_bits = GM_ALPHA_PREC_BITS;
        if idx < 2 {
            if kind == TRANSLATION {
                abs_bits = GM_ABS_TRANS_ONLY_BITS - i32::from(!self.frame.allow_high_precision_mv);
                prec_bits =
                    GM_TRANS_ONLY_PREC_BITS - i32::from(!self.frame.allow_high_precision_mv);
            } else {
                abs_bits = GM_ABS_TRANS_BITS;
                prec_bits = GM_TRANS_PREC_BITS;
            }
        }
        let prec_diff = WARPEDMODEL_PREC_BITS - prec_bits;
        let round = if (idx % 3) == 2 {
            1 << WARPEDMODEL_PREC_BITS
        } else {
            0
        };
        let sub = if (idx % 3) == 2 { 1 << prec_bits } else { 0 };
        let mx = 1 << abs_bits;
        let r = (self.frame.prev_gm_params[ref_frame as usize][idx as usize] >> prec_diff) - sub;
        self.frame.gm_params[ref_frame as usize][idx as usize] =
            (self.decode_signed_subexp_with_ref(-mx, mx + 1, r)? << prec_diff) + round;
        Ok(())
    }

    /// 5.9.26
    pub(super) fn decode_signed_subexp_with_ref(
        &mut self,
        low: i32,
        high: i32,
        r: i32,
    ) -> Result<i32, Error> {
        let x = self.decode_unsigned_subexp_with_ref(high - low, r - low)?;
        Ok(x + low)
    }

    /// 5.9.27
    pub(super) fn decode_unsigned_subexp_with_ref(
        &mut self,
        mx: i32,
        r: i32,
    ) -> Result<i32, Error> {
        let v = self.decode_subexp(mx)?;
        if (r << 1) <= mx {
            Ok(self.inverse_recenter(r, v)?)
        } else {
            Ok((mx - 1) - self.inverse_recenter((mx - 1) - r, v)?)
        }
    }

    /// 5.9.28
    pub(super) fn decode_subexp(&mut self, num_syms: i32) -> Result<i32, Error> {
        let mut i = 0;
        let mut mk = 0;
        let k = 3;
        loop {
            let b2 = if i != 0 { (k + i) - 1 } else { k };
            let a = 1 << b2;
            if num_syms <= (mk + (3 * a)) {
                self.frame.subexp_final_bits = self.bits.ns((num_syms - mk) as u32)? as i32;
                return Ok(self.frame.subexp_final_bits + mk);
            } else {
                self.frame.subexp_more_bits = self.bits.flag()?;
                if self.frame.subexp_more_bits {
                    i += 1;
                    mk += a;
                } else {
                    self.frame.subexp_bits = self.bits.f(b2 as u32)? as i32;
                    return Ok(self.frame.subexp_bits + mk);
                }
            }
        }
    }

    /// 5.9.29
    pub(super) fn inverse_recenter(&mut self, r: i32, v: i32) -> Result<i32, Error> {
        if v > (2 * r) {
            Ok(v)
        } else if (v & 1) != 0 {
            Ok(r - ((v + 1) >> 1))
        } else {
            Ok(r + (v >> 1))
        }
    }
}
