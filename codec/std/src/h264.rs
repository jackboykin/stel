use stel_codec::h264::{
    PicOrderCntType, PicParameterSet, ScalingList, ScalingMatrix, SeqParameterSet,
};
use stel_vk_defs::{
    StdVideoH264LevelIdc, StdVideoH264PictureParameterSet, StdVideoH264PocType,
    StdVideoH264PpsFlags, StdVideoH264ScalingLists, StdVideoH264SequenceParameterSet,
    StdVideoH264SpsFlags,
};

/// Each `StdVideoH264LevelIdc` in turn, as a stream's `level_idc` writes it.
const LEVELS: [u8; 19] = [
    10, 11, 12, 13, 20, 21, 22, 30, 31, 32, 40, 41, 42, 50, 51, 52, 60, 61, 62,
];

/// Level 1b has no name of its own here, and is said as a Baseline or Main
/// stream writes it: 1.1.
pub fn level(level_idc: u8) -> Option<StdVideoH264LevelIdc> {
    let level_idc = if level_idc == 9 { 11 } else { level_idc };
    let at = LEVELS.iter().position(|&l| l == level_idc)?;
    Some(at as StdVideoH264LevelIdc)
}

pub fn level_idc(level: StdVideoH264LevelIdc) -> Option<u8> {
    LEVELS.get(usize::try_from(level).ok()?).copied()
}

pub fn lists(m: &ScalingMatrix) -> StdVideoH264ScalingLists {
    fn put<const N: usize>(
        (present, default): (&mut u16, &mut u16),
        i: usize,
        list: &ScalingList<N>,
        to: &mut [u8; N],
    ) {
        let (p, d) = match list {
            ScalingList::FallBack => (false, false),
            ScalingList::Default => (true, true),
            ScalingList::Coded(c) => {
                *to = *c;
                (true, false)
            }
        };
        *present |= u16::from(p) << i;
        *default |= u16::from(d) << i;
    }
    let (mut present, mut default) = (0, 0);
    let (mut lists_4x4, mut lists_8x8) = ([[0; 16]; 6], [[0; 64]; 6]);
    for (i, (list, to)) in m.lists_4x4.iter().zip(&mut lists_4x4).enumerate() {
        put((&mut present, &mut default), i, list, to);
    }
    for (i, (list, to)) in m.lists_8x8.iter().zip(&mut lists_8x8).enumerate() {
        put((&mut present, &mut default), 6 + i, list, to);
    }
    StdVideoH264ScalingLists {
        scaling_list_present_mask: present,
        use_default_scaling_matrix_mask: default,
        ScalingList4x4: lists_4x4,
        ScalingList8x8: lists_8x8,
    }
}

pub fn matrix(l: &StdVideoH264ScalingLists) -> ScalingMatrix {
    fn list<const N: usize>(
        l: &StdVideoH264ScalingLists,
        i: usize,
        coded: [u8; N],
    ) -> ScalingList<N> {
        let bit = |mask: u16| mask >> i & 1 != 0;
        match (
            bit(l.scaling_list_present_mask),
            bit(l.use_default_scaling_matrix_mask),
        ) {
            (false, _) => ScalingList::FallBack,
            (true, true) => ScalingList::Default,
            (true, false) => ScalingList::Coded(coded),
        }
    }
    ScalingMatrix {
        lists_4x4: core::array::from_fn(|i| list(l, i, l.ScalingList4x4[i])),
        lists_8x8: core::array::from_fn(|i| list(l, 6 + i, l.ScalingList8x8[i])),
    }
}

struct PicOrderCntFields<'a> {
    poc_type: StdVideoH264PocType,
    log2_max_lsb_minus4: u8,
    delta_always_zero: bool,
    offset_for_non_ref_pic: i32,
    offset_for_top_to_bottom_field: i32,
    offset_for_ref_frame: &'a [i32],
}

/// None for a level the Std structures have no name for. The offsets of a
/// type 1 order count are pointed at where `s` holds them, so the set is read
/// only while `s` stands. Its scaling lists are [`lists`] of the sequence's
/// matrix, for the one who hands the set on to point it at.
pub fn sps(s: &SeqParameterSet) -> Option<StdVideoH264SequenceParameterSet> {
    let poc = match &s.pic_order_cnt_type {
        PicOrderCntType::Type0 {
            log2_max_pic_order_cnt_lsb_minus4,
        } => PicOrderCntFields {
            poc_type: 0,
            log2_max_lsb_minus4: *log2_max_pic_order_cnt_lsb_minus4,
            delta_always_zero: false,
            offset_for_non_ref_pic: 0,
            offset_for_top_to_bottom_field: 0,
            offset_for_ref_frame: &[],
        },
        PicOrderCntType::Type1 {
            delta_pic_order_always_zero_flag,
            offset_for_non_ref_pic,
            offset_for_top_to_bottom_field,
            offset_for_ref_frame,
        } => PicOrderCntFields {
            poc_type: 1,
            log2_max_lsb_minus4: 0,
            delta_always_zero: *delta_pic_order_always_zero_flag,
            offset_for_non_ref_pic: *offset_for_non_ref_pic,
            offset_for_top_to_bottom_field: *offset_for_top_to_bottom_field,
            offset_for_ref_frame: &offset_for_ref_frame[..],
        },
        PicOrderCntType::Type2 => PicOrderCntFields {
            poc_type: 2,
            log2_max_lsb_minus4: 0,
            delta_always_zero: false,
            offset_for_non_ref_pic: 0,
            offset_for_top_to_bottom_field: 0,
            offset_for_ref_frame: &[],
        },
    };
    let crop = s.frame_cropping;
    let [set0, set1, set2, set3, set4, set5] = s.constraint_set_flags;
    Some(StdVideoH264SequenceParameterSet {
        flags: StdVideoH264SpsFlags::default()
            .with_constraint_set0_flag(set0)
            .with_constraint_set1_flag(set1)
            .with_constraint_set2_flag(set2)
            .with_constraint_set3_flag(set3)
            .with_constraint_set4_flag(set4)
            .with_constraint_set5_flag(set5)
            .with_direct_8x8_inference_flag(s.direct_8x8_inference_flag)
            .with_mb_adaptive_frame_field_flag(s.mb_adaptive_frame_field_flag)
            .with_frame_mbs_only_flag(s.frame_mbs_only_flag)
            .with_delta_pic_order_always_zero_flag(poc.delta_always_zero)
            .with_separate_colour_plane_flag(s.separate_colour_plane_flag)
            .with_gaps_in_frame_num_value_allowed_flag(s.gaps_in_frame_num_value_allowed_flag)
            .with_qpprime_y_zero_transform_bypass_flag(s.qpprime_y_zero_transform_bypass_flag)
            .with_frame_cropping_flag(crop.is_some())
            .with_seq_scaling_matrix_present_flag(s.seq_scaling_matrix.is_some()),
        profile_idc: s.profile_idc.into(),
        level_idc: level(s.level_idc)?,
        chroma_format_idc: s.chroma_format_idc.into(),
        seq_parameter_set_id: s.seq_parameter_set_id,
        bit_depth_luma_minus8: s.bit_depth_luma_minus8,
        bit_depth_chroma_minus8: s.bit_depth_chroma_minus8,
        log2_max_frame_num_minus4: s.log2_max_frame_num_minus4,
        pic_order_cnt_type: poc.poc_type,
        offset_for_non_ref_pic: poc.offset_for_non_ref_pic,
        offset_for_top_to_bottom_field: poc.offset_for_top_to_bottom_field,
        log2_max_pic_order_cnt_lsb_minus4: poc.log2_max_lsb_minus4,
        num_ref_frames_in_pic_order_cnt_cycle: poc.offset_for_ref_frame.len() as u8,
        max_num_ref_frames: s.max_num_ref_frames as u8,
        reserved1: 0,
        pic_width_in_mbs_minus1: s.pic_width_in_mbs_minus1,
        pic_height_in_map_units_minus1: s.pic_height_in_map_units_minus1,
        frame_crop_left_offset: crop.map_or(0, |c| c.frame_crop_left_offset),
        frame_crop_right_offset: crop.map_or(0, |c| c.frame_crop_right_offset),
        frame_crop_top_offset: crop.map_or(0, |c| c.frame_crop_top_offset),
        frame_crop_bottom_offset: crop.map_or(0, |c| c.frame_crop_bottom_offset),
        reserved2: 0,
        pOffsetForRefFrame: if poc.offset_for_ref_frame.is_empty() {
            core::ptr::null()
        } else {
            poc.offset_for_ref_frame.as_ptr()
        },
        pScalingLists: core::ptr::null(),
        pSequenceParameterSetVui: core::ptr::null(),
    })
}

/// Its scaling lists are [`lists`] of the picture's matrix, as with [`sps`].
pub fn pps(p: &PicParameterSet) -> StdVideoH264PictureParameterSet {
    StdVideoH264PictureParameterSet {
        flags: StdVideoH264PpsFlags::default()
            .with_transform_8x8_mode_flag(p.transform_8x8_mode_flag)
            .with_redundant_pic_cnt_present_flag(p.redundant_pic_cnt_present_flag)
            .with_constrained_intra_pred_flag(p.constrained_intra_pred_flag)
            .with_deblocking_filter_control_present_flag(p.deblocking_filter_control_present_flag)
            .with_weighted_pred_flag(p.weighted_pred_flag)
            .with_bottom_field_pic_order_in_frame_present_flag(
                p.bottom_field_pic_order_in_frame_present_flag,
            )
            .with_entropy_coding_mode_flag(p.entropy_coding_mode_flag)
            .with_pic_scaling_matrix_present_flag(p.pic_scaling_matrix.is_some()),
        seq_parameter_set_id: p.seq_parameter_set_id,
        pic_parameter_set_id: p.pic_parameter_set_id,
        num_ref_idx_l0_default_active_minus1: p.num_ref_idx_l0_default_active_minus1,
        num_ref_idx_l1_default_active_minus1: p.num_ref_idx_l1_default_active_minus1,
        weighted_bipred_idc: p.weighted_bipred_idc.into(),
        pic_init_qp_minus26: p.pic_init_qp_minus26,
        pic_init_qs_minus26: p.pic_init_qs_minus26,
        chroma_qp_index_offset: p.chroma_qp_index_offset,
        second_chroma_qp_index_offset: p.second_chroma_qp_index_offset,
        pScalingLists: core::ptr::null(),
    }
}
