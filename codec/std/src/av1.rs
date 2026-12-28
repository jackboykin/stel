use alloc::vec::Vec;
use core::ptr::null;

use stel_codec::av1::{CodedFrameHeader, FilmGrainParams, SequenceHeader};
use stel_vk_defs::{
    StdVideoAV1CDEF, StdVideoAV1ColorConfig, StdVideoAV1ColorConfigFlags, StdVideoAV1FilmGrain,
    StdVideoAV1FilmGrainFlags, StdVideoAV1GlobalMotion, StdVideoAV1LoopFilter,
    StdVideoAV1LoopFilterFlags, StdVideoAV1LoopRestoration, StdVideoAV1Quantization,
    StdVideoAV1QuantizationFlags, StdVideoAV1Segmentation, StdVideoAV1SequenceHeader,
    StdVideoAV1SequenceHeaderFlags, StdVideoAV1TileInfo, StdVideoAV1TileInfoFlags,
    StdVideoDecodeAV1PictureInfo, StdVideoDecodeAV1PictureInfoFlags,
};

const RESTORE_NONE: i32 = 0;

pub struct Sequence {
    pub header: StdVideoAV1SequenceHeader,
    pub color: StdVideoAV1ColorConfig,
}

pub fn sequence(s: &SequenceHeader) -> Sequence {
    let flags = StdVideoAV1SequenceHeaderFlags::default()
        .with_still_picture(s.still_picture)
        .with_reduced_still_picture_header(s.reduced_still_picture_header)
        .with_use_128x128_superblock(s.use_128x128_superblock)
        .with_enable_filter_intra(s.enable_filter_intra)
        .with_enable_intra_edge_filter(s.enable_intra_edge_filter)
        .with_enable_interintra_compound(s.enable_interintra_compound)
        .with_enable_masked_compound(s.enable_masked_compound)
        .with_enable_warped_motion(s.enable_warped_motion)
        .with_enable_dual_filter(s.enable_dual_filter)
        .with_enable_order_hint(s.enable_order_hint)
        .with_enable_jnt_comp(s.enable_jnt_comp)
        .with_enable_ref_frame_mvs(s.enable_ref_frame_mvs)
        .with_frame_id_numbers_present_flag(s.frame_id_numbers_present_flag)
        .with_enable_superres(s.enable_superres)
        .with_enable_cdef(s.enable_cdef)
        .with_enable_restoration(s.enable_restoration)
        .with_film_grain_params_present(s.film_grain_params_present)
        .with_timing_info_present_flag(s.timing_info_present_flag)
        .with_initial_display_delay_present_flag(s.initial_display_delay_present_flag);
    Sequence {
        header: StdVideoAV1SequenceHeader {
            flags,
            seq_profile: s.seq_profile,
            frame_width_bits_minus_1: s.frame_width_bits_minus_1 as u8,
            frame_height_bits_minus_1: s.frame_height_bits_minus_1 as u8,
            max_frame_width_minus_1: s.max_frame_width_minus_1 as u16,
            max_frame_height_minus_1: s.max_frame_height_minus_1 as u16,
            delta_frame_id_length_minus_2: s.delta_frame_id_length_minus_2 as u8,
            additional_frame_id_length_minus_1: s.additional_frame_id_length_minus_1 as u8,
            order_hint_bits_minus_1: s.order_hint_bits_minus_1 as u8,
            seq_force_integer_mv: s.seq_force_integer_mv as u8,
            seq_force_screen_content_tools: s.seq_force_screen_content_tools as u8,
            reserved1: [0; 5],
            pColorConfig: null(),
            pTimingInfo: null(),
        },
        color: StdVideoAV1ColorConfig {
            flags: StdVideoAV1ColorConfigFlags::default()
                .with_mono_chrome(s.mono_chrome)
                .with_color_range(s.color_range)
                .with_separate_uv_delta_q(s.separate_uv_delta_q)
                .with_color_description_present_flag(s.color_description_present_flag),
            BitDepth: s.bit_depth as u8,
            subsampling_x: s.subsampling_x.into(),
            subsampling_y: s.subsampling_y.into(),
            reserved1: 0,
            color_primaries: s.color_primaries,
            transfer_characteristics: s.transfer_characteristics,
            matrix_coefficients: s.matrix_coefficients,
            chroma_sample_position: s.chroma_sample_position,
        },
    }
}

pub struct Frame {
    pub info: StdVideoDecodeAV1PictureInfo,
    pub tile_info: StdVideoAV1TileInfo,
    pub mi_col_starts: Vec<u16>,
    pub mi_row_starts: Vec<u16>,
    pub width_in_sbs_minus_1: Vec<u16>,
    pub height_in_sbs_minus_1: Vec<u16>,
    pub quantization: StdVideoAV1Quantization,
    pub segmentation: StdVideoAV1Segmentation,
    pub loop_filter: StdVideoAV1LoopFilter,
    pub cdef: StdVideoAV1CDEF,
    pub restoration: StdVideoAV1LoopRestoration,
    pub global_motion: StdVideoAV1GlobalMotion,
    pub film_grain: StdVideoAV1FilmGrain,
}

pub fn frame(s: &SequenceHeader, h: &CodedFrameHeader) -> Frame {
    let flags = StdVideoDecodeAV1PictureInfoFlags::default()
        .with_error_resilient_mode(h.error_resilient_mode)
        .with_disable_cdf_update(h.disable_cdf_update)
        .with_use_superres(h.use_superres)
        .with_render_and_frame_size_different(h.render_and_frame_size_different)
        .with_allow_screen_content_tools(h.allow_screen_content_tools)
        .with_is_filter_switchable(h.is_filter_switchable)
        .with_force_integer_mv(h.force_integer_mv)
        .with_frame_size_override_flag(h.frame_size_override_flag)
        .with_buffer_removal_time_present_flag(h.buffer_removal_time_present_flag)
        .with_allow_intrabc(h.allow_intrabc)
        .with_allow_high_precision_mv(h.allow_high_precision_mv)
        .with_is_motion_mode_switchable(h.is_motion_mode_switchable)
        .with_use_ref_frame_mvs(h.use_ref_frame_mvs)
        .with_disable_frame_end_update_cdf(h.disable_frame_end_update_cdf)
        .with_allow_warped_motion(h.allow_warped_motion)
        .with_reduced_tx_set(h.reduced_tx_set)
        .with_reference_select(h.reference_select)
        .with_skip_mode_present(h.skip_mode_present)
        .with_delta_q_present(h.delta_q_present)
        .with_delta_lf_present(h.delta_lf_present)
        .with_delta_lf_multi(h.delta_lf_multi)
        .with_segmentation_enabled(h.segmentation_enabled)
        .with_segmentation_update_map(h.segmentation_enabled && h.segmentation_update_map)
        .with_segmentation_temporal_update(h.segmentation_enabled && h.segmentation_temporal_update)
        .with_segmentation_update_data(h.segmentation_enabled && h.segmentation_update_data)
        .with_UsesLr(h.uses_lr)
        .with_usesChromaLr(
            h.frame_restoration_type[1..]
                .iter()
                .any(|&t| t != RESTORE_NONE),
        )
        .with_apply_grain(h.film_grain.apply_grain);
    let info = StdVideoDecodeAV1PictureInfo {
        flags,
        frame_type: h.frame_type,
        current_frame_id: h.current_frame_id as u32,
        OrderHint: h.order_hint as u8,
        primary_ref_frame: h.primary_ref_frame as u8,
        refresh_frame_flags: h.refresh_frame_flags as u8,
        reserved1: 0,
        interpolation_filter: h.interpolation_filter,
        TxMode: h.tx_mode,
        delta_q_res: h.delta_q_res as u8,
        delta_lf_res: h.delta_lf_res as u8,
        SkipModeFrame: h.skip_mode_frame.map(|name| name as u8),
        coded_denom: if h.use_superres {
            h.coded_denom as u8
        } else {
            0
        },
        reserved2: [0; 3],
        OrderHints: h.order_hints.map(|hint| hint as u8),
        expectedFrameId: [0; 8],
        pTileInfo: null(),
        pQuantization: null(),
        pSegmentation: null(),
        pLoopFilter: null(),
        pCDEF: null(),
        pLoopRestoration: null(),
        pGlobalMotion: null(),
        pFilmGrain: null(),
    };

    let shift = if s.use_128x128_superblock { 5 } else { 4 };
    let sizes = |starts: &[i32]| -> Vec<u16> {
        let sbs = starts
            .windows(2)
            .map(|w| (((w[1] - w[0]) >> shift) - 1).max(0) as u16);
        sbs.collect()
    };
    let ends = |starts: &[i32], mis: i32| -> Vec<i32> {
        let end = (mis + (1 << shift) - 1) >> shift << shift;
        starts.iter().copied().chain([end]).collect()
    };
    let cols = &h.mi_col_starts[..h.tile_cols as usize];
    let rows = &h.mi_row_starts[..h.tile_rows as usize];
    let tile_info = StdVideoAV1TileInfo {
        flags: StdVideoAV1TileInfoFlags::default()
            .with_uniform_tile_spacing_flag(h.uniform_tile_spacing_flag),
        TileCols: h.tile_cols as u8,
        TileRows: h.tile_rows as u8,
        context_update_tile_id: h.context_update_tile_id as u16,
        tile_size_bytes_minus_1: h.tile_size_bytes_minus_1 as u8,
        reserved1: [0; 7],
        pMiColStarts: null(),
        pMiRowStarts: null(),
        pWidthInSbsMinus1: null(),
        pHeightInSbsMinus1: null(),
    };

    let quantization = StdVideoAV1Quantization {
        flags: StdVideoAV1QuantizationFlags::default()
            .with_using_qmatrix(h.using_qmatrix)
            .with_diff_uv_delta(h.diff_uv_delta),
        base_q_idx: h.base_q_idx as u8,
        DeltaQYDc: h.delta_qy_dc as i8,
        DeltaQUDc: h.delta_qu_dc as i8,
        DeltaQUAc: h.delta_qu_ac as i8,
        DeltaQVDc: h.delta_qv_dc as i8,
        DeltaQVAc: h.delta_qv_ac as i8,
        qm_y: h.qm_y as u8,
        qm_u: h.qm_u as u8,
        qm_v: h.qm_v as u8,
    };

    let segmentation = StdVideoAV1Segmentation {
        FeatureEnabled: h
            .feature_enabled
            .map(|on| on.iter().rev().fold(0, |m, &on| m << 1 | u8::from(on))),
        FeatureData: h.feature_data.map(|data| data.map(|d| d as i16)),
    };

    let loop_filter = StdVideoAV1LoopFilter {
        flags: StdVideoAV1LoopFilterFlags::default()
            .with_loop_filter_delta_enabled(h.loop_filter_delta_enabled)
            .with_loop_filter_delta_update(h.loop_filter_delta_update),
        loop_filter_level: h.loop_filter_level.map(|l| l as u8),
        loop_filter_sharpness: h.loop_filter_sharpness as u8,
        update_ref_delta: 0,
        loop_filter_ref_deltas: h.loop_filter_ref_deltas.map(|d| d as i8),
        update_mode_delta: 0,
        loop_filter_mode_deltas: h.loop_filter_mode_deltas.map(|d| d as i8),
    };

    // Vulkan keeps a secondary strength as coded: 3 where the spec reads 4.
    let coded = |sec: [i32; 8]| sec.map(|s| if s == 4 { 3 } else { s as u8 });
    let cdef = StdVideoAV1CDEF {
        cdef_damping_minus_3: (h.cdef_damping - 3) as u8,
        cdef_bits: h.cdef_bits as u8,
        cdef_y_pri_strength: h.cdef_y_pri_strength.map(|s| s as u8),
        cdef_y_sec_strength: coded(h.cdef_y_sec_strength),
        cdef_uv_pri_strength: h.cdef_uv_pri_strength.map(|s| s as u8),
        cdef_uv_sec_strength: coded(h.cdef_uv_sec_strength),
    };

    let restoration = StdVideoAV1LoopRestoration {
        FrameRestorationType: h.frame_restoration_type.map(|t| t as _),
        LoopRestorationSize: h
            .loop_restoration_size
            .map(|size| size.checked_ilog2().map_or(0, |l| l.saturating_sub(5)) as u16),
    };

    let global_motion = StdVideoAV1GlobalMotion {
        GmType: h.gm_type.map(|t| t as u8),
        gm_params: h.gm_params,
    };

    Frame {
        info,
        tile_info,
        mi_col_starts: cols.iter().map(|&m| m as u16).collect(),
        mi_row_starts: rows.iter().map(|&m| m as u16).collect(),
        width_in_sbs_minus_1: sizes(&ends(cols, h.mi_cols)),
        height_in_sbs_minus_1: sizes(&ends(rows, h.mi_rows)),
        quantization,
        segmentation,
        loop_filter,
        cdef,
        restoration,
        global_motion,
        film_grain: film_grain(&h.film_grain),
    }
}

fn film_grain(g: &FilmGrainParams) -> StdVideoAV1FilmGrain {
    StdVideoAV1FilmGrain {
        flags: StdVideoAV1FilmGrainFlags::default()
            .with_chroma_scaling_from_luma(g.chroma_scaling_from_luma)
            .with_overlap_flag(g.overlap_flag)
            .with_clip_to_restricted_range(g.clip_to_restricted_range)
            .with_update_grain(g.apply_grain),
        grain_scaling_minus_8: g.grain_scaling_minus_8 as u8,
        ar_coeff_lag: g.ar_coeff_lag as u8,
        ar_coeff_shift_minus_6: g.ar_coeff_shift_minus_6 as u8,
        grain_scale_shift: g.grain_scale_shift as u8,
        grain_seed: g.grain_seed as u16,
        film_grain_params_ref_idx: 0,
        num_y_points: g.num_y_points as u8,
        point_y_value: g.point_y_value.map(|p| p as u8),
        point_y_scaling: g.point_y_scaling.map(|p| p as u8),
        num_cb_points: g.num_cb_points as u8,
        point_cb_value: g.point_cb_value.map(|p| p as u8),
        point_cb_scaling: g.point_cb_scaling.map(|p| p as u8),
        num_cr_points: g.num_cr_points as u8,
        point_cr_value: g.point_cr_value.map(|p| p as u8),
        point_cr_scaling: g.point_cr_scaling.map(|p| p as u8),
        ar_coeffs_y_plus_128: g.ar_coeffs_y_plus_128.map(|c| c as i8),
        ar_coeffs_cb_plus_128: g.ar_coeffs_cb_plus_128.map(|c| c as i8),
        ar_coeffs_cr_plus_128: g.ar_coeffs_cr_plus_128.map(|c| c as i8),
        cb_mult: g.cb_mult as u8,
        cb_luma_mult: g.cb_luma_mult as u8,
        cb_offset: g.cb_offset as u16,
        cr_mult: g.cr_mult as u8,
        cr_luma_mult: g.cr_luma_mult as u8,
        cr_offset: g.cr_offset as u16,
    }
}

pub fn color_config(c: &StdVideoAV1ColorConfig) -> SequenceHeader {
    SequenceHeader {
        bit_depth: c.BitDepth.into(),
        num_planes: if c.flags.mono_chrome() { 1 } else { 3 },
        mono_chrome: c.flags.mono_chrome(),
        color_description_present_flag: c.flags.color_description_present_flag(),
        color_primaries: c.color_primaries,
        transfer_characteristics: c.transfer_characteristics,
        matrix_coefficients: c.matrix_coefficients,
        color_range: c.flags.color_range(),
        subsampling_x: c.subsampling_x != 0,
        subsampling_y: c.subsampling_y != 0,
        chroma_sample_position: c.chroma_sample_position,
        separate_uv_delta_q: c.flags.separate_uv_delta_q(),
        ..SequenceHeader::ZERO
    }
}

pub fn film_grain_params(g: &StdVideoAV1FilmGrain) -> FilmGrainParams {
    let coeff = |c: i8| i32::from(c as u8);
    FilmGrainParams {
        apply_grain: true,
        update_grain: true,
        film_grain_params_ref_idx: 0,
        grain_seed: g.grain_seed.into(),
        num_y_points: g.num_y_points.min(14).into(),
        point_y_value: g.point_y_value.map(i32::from),
        point_y_scaling: g.point_y_scaling.map(i32::from),
        chroma_scaling_from_luma: g.flags.chroma_scaling_from_luma(),
        num_cb_points: g.num_cb_points.min(10).into(),
        point_cb_value: g.point_cb_value.map(i32::from),
        point_cb_scaling: g.point_cb_scaling.map(i32::from),
        num_cr_points: g.num_cr_points.min(10).into(),
        point_cr_value: g.point_cr_value.map(i32::from),
        point_cr_scaling: g.point_cr_scaling.map(i32::from),
        grain_scaling_minus_8: g.grain_scaling_minus_8.into(),
        ar_coeff_lag: g.ar_coeff_lag.into(),
        ar_coeffs_y_plus_128: g.ar_coeffs_y_plus_128.map(coeff),
        ar_coeffs_cb_plus_128: g.ar_coeffs_cb_plus_128.map(coeff),
        ar_coeffs_cr_plus_128: g.ar_coeffs_cr_plus_128.map(coeff),
        ar_coeff_shift_minus_6: g.ar_coeff_shift_minus_6.into(),
        grain_scale_shift: g.grain_scale_shift.into(),
        cb_mult: g.cb_mult.into(),
        cb_luma_mult: g.cb_luma_mult.into(),
        cb_offset: g.cb_offset.into(),
        cr_mult: g.cr_mult.into(),
        cr_luma_mult: g.cr_luma_mult.into(),
        cr_offset: g.cr_offset.into(),
        overlap_flag: g.flags.overlap_flag(),
        clip_to_restricted_range: g.flags.clip_to_restricted_range(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grain_goes_through_vulkan_unchanged() {
        let grain = FilmGrainParams {
            apply_grain: true,
            update_grain: true,
            film_grain_params_ref_idx: 0,
            grain_seed: 0x1234,
            num_y_points: 3,
            point_y_value: core::array::from_fn(|i| 18 * i as i32),
            point_y_scaling: core::array::from_fn(|i| 255 - i as i32),
            chroma_scaling_from_luma: false,
            num_cb_points: 1,
            num_cr_points: 2,
            point_cb_value: core::array::from_fn(|i| 25 * i as i32 + 1),
            point_cb_scaling: core::array::from_fn(|i| 30 + i as i32),
            point_cr_value: core::array::from_fn(|i| 25 * i as i32 + 2),
            point_cr_scaling: core::array::from_fn(|i| 130 + i as i32),
            grain_scaling_minus_8: 3,
            ar_coeff_lag: 2,
            ar_coeffs_y_plus_128: core::array::from_fn(|i| 7 * i as i32 + 1),
            ar_coeffs_cb_plus_128: core::array::from_fn(|i| 9 * i as i32 + 2),
            ar_coeffs_cr_plus_128: core::array::from_fn(|i| 10 * i as i32 + 3),
            ar_coeff_shift_minus_6: 1,
            grain_scale_shift: 2,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 129,
            cr_luma_mult: 193,
            cr_offset: 257,
            overlap_flag: true,
            clip_to_restricted_range: true,
        };
        assert_eq!(film_grain_params(&film_grain(&grain)), grain);
    }
}
