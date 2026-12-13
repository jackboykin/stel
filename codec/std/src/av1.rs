use alloc::vec::Vec;
use core::ptr::null;

use stel_codec::av1::{CodedFrameHeader, ColorConfig, FilmGrainParams, SequenceHeader};
use stel_vk_defs::{
    StdVideoAV1CDEF, StdVideoAV1ColorConfig, StdVideoAV1ColorConfigFlags, StdVideoAV1FilmGrain,
    StdVideoAV1FilmGrainFlags, StdVideoAV1GlobalMotion, StdVideoAV1LoopFilter,
    StdVideoAV1LoopFilterFlags, StdVideoAV1LoopRestoration, StdVideoAV1Quantization,
    StdVideoAV1QuantizationFlags, StdVideoAV1Segmentation, StdVideoAV1SequenceHeader,
    StdVideoAV1SequenceHeaderFlags, StdVideoAV1TileInfo, StdVideoAV1TileInfoFlags,
    StdVideoDecodeAV1PictureInfo, StdVideoDecodeAV1PictureInfoFlags,
};

const SWITCHABLE: u8 = 4;
const RESTORE_NONE: u8 = 0;

pub struct Sequence {
    pub header: StdVideoAV1SequenceHeader,
    pub color: StdVideoAV1ColorConfig,
}

pub fn sequence(s: &SequenceHeader) -> Sequence {
    let c = &s.color_config;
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
        .with_frame_id_numbers_present_flag(s.frame_id_numbers.is_some())
        .with_enable_superres(s.enable_superres)
        .with_enable_cdef(s.enable_cdef)
        .with_enable_restoration(s.enable_restoration)
        .with_film_grain_params_present(s.film_grain_params_present)
        .with_timing_info_present_flag(s.timing_info.is_some())
        .with_initial_display_delay_present_flag(s.initial_display_delay_present_flag);
    let ids = s.frame_id_numbers.as_ref();
    Sequence {
        header: StdVideoAV1SequenceHeader {
            flags,
            seq_profile: s.seq_profile.into(),
            frame_width_bits_minus_1: s.frame_width_bits_minus_1,
            frame_height_bits_minus_1: s.frame_height_bits_minus_1,
            max_frame_width_minus_1: s.max_frame_width_minus_1 as u16,
            max_frame_height_minus_1: s.max_frame_height_minus_1 as u16,
            delta_frame_id_length_minus_2: ids.map_or(0, |i| i.delta_frame_id_length_minus_2),
            additional_frame_id_length_minus_1: ids
                .map_or(0, |i| i.additional_frame_id_length_minus_1),
            order_hint_bits_minus_1: s.order_hint_bits.saturating_sub(1),
            seq_force_integer_mv: s.seq_force_integer_mv,
            seq_force_screen_content_tools: s.seq_force_screen_content_tools,
            reserved1: [0; 5],
            pColorConfig: null(),
            pTimingInfo: null(),
        },
        color: StdVideoAV1ColorConfig {
            flags: StdVideoAV1ColorConfigFlags::default()
                .with_mono_chrome(c.mono_chrome)
                .with_color_range(c.color_range)
                .with_separate_uv_delta_q(c.separate_uv_delta_q)
                .with_color_description_present_flag(c.color_description_present_flag),
            BitDepth: c.bit_depth,
            subsampling_x: c.subsampling_x.into(),
            subsampling_y: c.subsampling_y.into(),
            reserved1: 0,
            color_primaries: c.color_primaries.into(),
            transfer_characteristics: c.transfer_characteristics.into(),
            matrix_coefficients: c.matrix_coefficients.into(),
            chroma_sample_position: c.chroma_sample_position.into(),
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
    let lr = &h.loop_restoration;
    let segmentation = h.segmentation.as_ref();
    let flags = StdVideoDecodeAV1PictureInfoFlags::default()
        .with_error_resilient_mode(h.error_resilient_mode)
        .with_disable_cdf_update(h.disable_cdf_update)
        .with_use_superres(h.superres_denom != 8)
        .with_render_and_frame_size_different(
            (h.render_width, h.render_height) != (h.upscaled_width, h.frame_height),
        )
        .with_allow_screen_content_tools(h.allow_screen_content_tools)
        .with_is_filter_switchable(h.interpolation_filter == SWITCHABLE)
        .with_force_integer_mv(h.force_integer_mv)
        .with_frame_size_override_flag(h.frame_size_override_flag)
        .with_buffer_removal_time_present_flag(h.buffer_removal_time.is_some())
        .with_allow_intrabc(h.allow_intrabc)
        .with_allow_high_precision_mv(h.allow_high_precision_mv)
        .with_is_motion_mode_switchable(h.is_motion_mode_switchable)
        .with_use_ref_frame_mvs(h.use_ref_frame_mvs)
        .with_disable_frame_end_update_cdf(h.disable_frame_end_update_cdf)
        .with_allow_warped_motion(h.allow_warped_motion)
        .with_reduced_tx_set(h.reduced_tx_set)
        .with_reference_select(h.reference_select)
        .with_skip_mode_present(h.skip_mode_frames.is_some())
        .with_delta_q_present(h.delta_q.is_some())
        .with_delta_lf_present(h.delta_lf.is_some())
        .with_delta_lf_multi(h.delta_lf.as_ref().is_some_and(|d| d.delta_lf_multi))
        .with_segmentation_enabled(segmentation.is_some())
        .with_segmentation_update_map(segmentation.is_some_and(|s| s.update_map))
        .with_segmentation_temporal_update(segmentation.is_some_and(|s| s.temporal_update))
        .with_segmentation_update_data(segmentation.is_some_and(|s| s.update_data))
        .with_UsesLr(lr.uses_lr)
        .with_usesChromaLr(
            lr.frame_restoration_type[1..]
                .iter()
                .any(|&t| t != RESTORE_NONE),
        )
        .with_apply_grain(h.film_grain.is_some());
    let skip = h.skip_mode_frames.unwrap_or_default();
    let info = StdVideoDecodeAV1PictureInfo {
        flags,
        frame_type: h.frame_type.into(),
        current_frame_id: h.current_frame_id,
        OrderHint: h.order_hint as u8,
        primary_ref_frame: h.primary_ref_frame,
        refresh_frame_flags: h.refresh_frame_flags,
        reserved1: 0,
        interpolation_filter: h.interpolation_filter.into(),
        TxMode: h.tx_mode.into(),
        delta_q_res: h.delta_q.as_ref().map_or(0, |d| d.delta_q_res),
        delta_lf_res: h.delta_lf.as_ref().map_or(0, |d| d.delta_lf_res),
        SkipModeFrame: skip.map(|name| name as u8),
        coded_denom: (h.superres_denom as u8).saturating_sub(9),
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

    let t = &h.tile_info;
    let shift = if s.use_128x128_superblock { 5 } else { 4 };
    let sizes = |starts: &[u32]| -> Vec<u16> {
        let sbs = starts
            .windows(2)
            .map(|w| ((w[1] - w[0]) >> shift).saturating_sub(1));
        sbs.map(|n| n as u16).collect()
    };
    let ends = |starts: &[u32], mis: u32| -> Vec<u32> {
        let sb = 1 << shift;
        let end = mis.div_ceil(sb) * sb;
        starts.iter().copied().chain([end]).collect()
    };
    let cols = &t.mi_col_starts[..t.tile_cols];
    let rows = &t.mi_row_starts[..t.tile_rows];
    let tile_info = StdVideoAV1TileInfo {
        flags: StdVideoAV1TileInfoFlags::default()
            .with_uniform_tile_spacing_flag(t.uniform_tile_spacing_flag),
        TileCols: t.tile_cols as u8,
        TileRows: t.tile_rows as u8,
        context_update_tile_id: t.context_update_tile_id as u16,
        tile_size_bytes_minus_1: (t.tile_size_bytes as u8).saturating_sub(1),
        reserved1: [0; 7],
        pMiColStarts: null(),
        pMiRowStarts: null(),
        pWidthInSbsMinus1: null(),
        pHeightInSbsMinus1: null(),
    };

    let q = &h.quantization;
    let qm = q.qmatrix.unwrap_or_default();
    let quantization = StdVideoAV1Quantization {
        flags: StdVideoAV1QuantizationFlags::default()
            .with_using_qmatrix(q.qmatrix.is_some())
            .with_diff_uv_delta(
                (q.delta_q_u_dc, q.delta_q_u_ac) != (q.delta_q_v_dc, q.delta_q_v_ac),
            ),
        base_q_idx: q.base_q_idx,
        DeltaQYDc: q.delta_q_y_dc as i8,
        DeltaQUDc: q.delta_q_u_dc as i8,
        DeltaQUAc: q.delta_q_u_ac as i8,
        DeltaQVDc: q.delta_q_v_dc as i8,
        DeltaQVAc: q.delta_q_v_ac as i8,
        qm_y: qm[0],
        qm_u: qm[1],
        qm_v: qm[2],
    };

    let mut seg = StdVideoAV1Segmentation {
        FeatureEnabled: [0; 8],
        FeatureData: [[0; 8]; 8],
    };
    if let Some(p) = segmentation {
        for (i, (enabled, data)) in p.feature_enabled.iter().zip(&p.feature_data).enumerate() {
            seg.FeatureEnabled[i] = enabled.iter().rev().fold(0, |m, &on| m << 1 | u8::from(on));
            seg.FeatureData[i] = data.map(|d| d as i16);
        }
    }

    let lf = &h.loop_filter;
    let loop_filter = StdVideoAV1LoopFilter {
        flags: StdVideoAV1LoopFilterFlags::default()
            .with_loop_filter_delta_enabled(lf.delta_enabled)
            .with_loop_filter_delta_update(lf.delta_update),
        loop_filter_level: lf.level,
        loop_filter_sharpness: lf.sharpness,
        update_ref_delta: 0,
        loop_filter_ref_deltas: lf.ref_deltas,
        update_mode_delta: 0,
        loop_filter_mode_deltas: lf.mode_deltas,
    };

    // Vulkan keeps a secondary strength as coded: 3 where the spec reads 4.
    let coded = |sec: [u8; 8]| sec.map(|s| if s == 4 { 3 } else { s });
    let c = &h.cdef;
    let cdef = StdVideoAV1CDEF {
        cdef_damping_minus_3: c.cdef_damping.saturating_sub(3),
        cdef_bits: c.cdef_bits,
        cdef_y_pri_strength: c.y_pri_strength,
        cdef_y_sec_strength: coded(c.y_sec_strength),
        cdef_uv_pri_strength: c.uv_pri_strength,
        cdef_uv_sec_strength: coded(c.uv_sec_strength),
    };

    let restoration = StdVideoAV1LoopRestoration {
        FrameRestorationType: lr.frame_restoration_type.map(i32::from),
        LoopRestorationSize: lr
            .loop_restoration_size
            .map(|size| size.checked_ilog2().map_or(0, |l| l.saturating_sub(5)) as u16),
    };

    // Each is of a reference frame name, `INTRA_FRAME` first.
    let mut global_motion = StdVideoAV1GlobalMotion {
        GmType: [0; 8],
        gm_params: [[0; 6]; 8],
    };
    global_motion.GmType[1..].copy_from_slice(&h.gm_type);
    global_motion.gm_params[1..].copy_from_slice(&h.gm_params);

    Frame {
        info,
        tile_info,
        mi_col_starts: cols.iter().map(|&m| m as u16).collect(),
        mi_row_starts: rows.iter().map(|&m| m as u16).collect(),
        width_in_sbs_minus_1: sizes(&ends(cols, h.mi_cols)),
        height_in_sbs_minus_1: sizes(&ends(rows, h.mi_rows)),
        quantization,
        segmentation: seg,
        loop_filter,
        cdef,
        restoration,
        global_motion,
        film_grain: film_grain(h.film_grain.as_ref()),
    }
}

fn film_grain(g: Option<&FilmGrainParams>) -> StdVideoAV1FilmGrain {
    let mut out = StdVideoAV1FilmGrain {
        flags: StdVideoAV1FilmGrainFlags::default(),
        grain_scaling_minus_8: 0,
        ar_coeff_lag: 0,
        ar_coeff_shift_minus_6: 0,
        grain_scale_shift: 0,
        grain_seed: 0,
        film_grain_params_ref_idx: 0,
        num_y_points: 0,
        point_y_value: [0; 14],
        point_y_scaling: [0; 14],
        num_cb_points: 0,
        point_cb_value: [0; 10],
        point_cb_scaling: [0; 10],
        num_cr_points: 0,
        point_cr_value: [0; 10],
        point_cr_scaling: [0; 10],
        ar_coeffs_y_plus_128: [0; 24],
        ar_coeffs_cb_plus_128: [0; 25],
        ar_coeffs_cr_plus_128: [0; 25],
        cb_mult: 0,
        cb_luma_mult: 0,
        cb_offset: 0,
        cr_mult: 0,
        cr_luma_mult: 0,
        cr_offset: 0,
    };
    let Some(g) = g else {
        return out;
    };
    let copy = |to: &mut [u8], from: &[u8]| to[..from.len()].copy_from_slice(from);
    let copy_i8 = |to: &mut [i8], from: &[u8]| {
        for (t, &f) in to.iter_mut().zip(from) {
            *t = f as i8;
        }
    };
    out.flags = out
        .flags
        .with_chroma_scaling_from_luma(g.chroma_scaling_from_luma)
        .with_overlap_flag(g.overlap_flag)
        .with_clip_to_restricted_range(g.clip_to_restricted_range)
        .with_update_grain(true);
    out.grain_scaling_minus_8 = g.grain_scaling_minus_8;
    out.ar_coeff_lag = g.ar_coeff_lag;
    out.ar_coeff_shift_minus_6 = g.ar_coeff_shift_minus_6;
    out.grain_scale_shift = g.grain_scale_shift;
    out.grain_seed = g.grain_seed;
    out.num_y_points = g.point_y_value.len() as u8;
    copy(&mut out.point_y_value, &g.point_y_value);
    copy(&mut out.point_y_scaling, &g.point_y_scaling);
    out.num_cb_points = g.point_cb_value.len() as u8;
    copy(&mut out.point_cb_value, &g.point_cb_value);
    copy(&mut out.point_cb_scaling, &g.point_cb_scaling);
    out.num_cr_points = g.point_cr_value.len() as u8;
    copy(&mut out.point_cr_value, &g.point_cr_value);
    copy(&mut out.point_cr_scaling, &g.point_cr_scaling);
    copy_i8(&mut out.ar_coeffs_y_plus_128, &g.ar_coeffs_y_plus_128);
    copy_i8(&mut out.ar_coeffs_cb_plus_128, &g.ar_coeffs_cb_plus_128);
    copy_i8(&mut out.ar_coeffs_cr_plus_128, &g.ar_coeffs_cr_plus_128);
    out.cb_mult = g.cb_mult;
    out.cb_luma_mult = g.cb_luma_mult;
    out.cb_offset = g.cb_offset;
    out.cr_mult = g.cr_mult;
    out.cr_luma_mult = g.cr_luma_mult;
    out.cr_offset = g.cr_offset;
    out
}

pub fn color_config(c: &StdVideoAV1ColorConfig) -> ColorConfig {
    ColorConfig {
        bit_depth: c.BitDepth,
        mono_chrome: c.flags.mono_chrome(),
        color_description_present_flag: c.flags.color_description_present_flag(),
        color_primaries: c.color_primaries as u8,
        transfer_characteristics: c.transfer_characteristics as u8,
        matrix_coefficients: c.matrix_coefficients as u8,
        color_range: c.flags.color_range(),
        subsampling_x: c.subsampling_x != 0,
        subsampling_y: c.subsampling_y != 0,
        chroma_sample_position: c.chroma_sample_position as u8,
        separate_uv_delta_q: c.flags.separate_uv_delta_q(),
    }
}

pub fn film_grain_params(g: &StdVideoAV1FilmGrain) -> FilmGrainParams {
    let points = |values: &[u8], scaling: &[u8], n: u8| {
        let n = usize::from(n).min(values.len());
        (values[..n].to_vec(), scaling[..n].to_vec())
    };
    let (point_y_value, point_y_scaling) =
        points(&g.point_y_value, &g.point_y_scaling, g.num_y_points);
    let (point_cb_value, point_cb_scaling) =
        points(&g.point_cb_value, &g.point_cb_scaling, g.num_cb_points);
    let (point_cr_value, point_cr_scaling) =
        points(&g.point_cr_value, &g.point_cr_scaling, g.num_cr_points);
    // Which coefficients a lag of `ar_coeff_lag` reads, and of which planes
    // (5.9.30).
    let lag = usize::from(g.ar_coeff_lag);
    let luma = 2 * lag * (lag + 1);
    let chroma = luma + usize::from(g.num_y_points > 0);
    let from_luma = g.flags.chroma_scaling_from_luma();
    let coeffs = |c: &[i8], read: bool, n: usize| -> Vec<u8> {
        let n = if read { n.min(c.len()) } else { 0 };
        c[..n].iter().map(|&c| c as u8).collect()
    };
    let ar_coeffs_y_plus_128 = coeffs(&g.ar_coeffs_y_plus_128, g.num_y_points > 0, luma);
    let ar_coeffs_cb_plus_128 = coeffs(
        &g.ar_coeffs_cb_plus_128,
        from_luma || g.num_cb_points > 0,
        chroma,
    );
    let ar_coeffs_cr_plus_128 = coeffs(
        &g.ar_coeffs_cr_plus_128,
        from_luma || g.num_cr_points > 0,
        chroma,
    );
    FilmGrainParams {
        grain_seed: g.grain_seed,
        point_y_value,
        point_y_scaling,
        chroma_scaling_from_luma: from_luma,
        point_cb_value,
        point_cb_scaling,
        point_cr_value,
        point_cr_scaling,
        grain_scaling_minus_8: g.grain_scaling_minus_8,
        ar_coeff_lag: g.ar_coeff_lag,
        ar_coeffs_y_plus_128,
        ar_coeffs_cb_plus_128,
        ar_coeffs_cr_plus_128,
        ar_coeff_shift_minus_6: g.ar_coeff_shift_minus_6,
        grain_scale_shift: g.grain_scale_shift,
        cb_mult: g.cb_mult,
        cb_luma_mult: g.cb_luma_mult,
        cb_offset: g.cb_offset,
        cr_mult: g.cr_mult,
        cr_luma_mult: g.cr_luma_mult,
        cr_offset: g.cr_offset,
        overlap_flag: g.flags.overlap_flag(),
        clip_to_restricted_range: g.flags.clip_to_restricted_range(),
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    #[test]
    fn grain_goes_through_vulkan_unchanged() {
        let lag2 = |n: usize| (0..n as u8).map(|i| i * 7 + 1).collect::<Vec<u8>>();
        let grain = FilmGrainParams {
            grain_seed: 0x1234,
            point_y_value: vec![0, 64, 255],
            point_y_scaling: vec![20, 40, 60],
            chroma_scaling_from_luma: false,
            point_cb_value: vec![10],
            point_cb_scaling: vec![30],
            point_cr_value: vec![],
            point_cr_scaling: vec![],
            grain_scaling_minus_8: 3,
            ar_coeff_lag: 2,
            ar_coeffs_y_plus_128: lag2(12),
            ar_coeffs_cb_plus_128: lag2(13),
            ar_coeffs_cr_plus_128: vec![],
            ar_coeff_shift_minus_6: 1,
            grain_scale_shift: 2,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 0,
            cr_luma_mult: 0,
            cr_offset: 0,
            overlap_flag: true,
            clip_to_restricted_range: false,
        };
        assert_eq!(film_grain_params(&film_grain(Some(&grain))), grain);
    }
}
