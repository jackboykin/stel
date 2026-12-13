use stel_codec::h264::{raster_4x4, raster_8x8, scaling_lists};
use stel_codec_std::h264 as std_h264;

use super::{Buffers, Layout, Package, Session, elements, put, vcn};
use crate::vk_defs::{
    STD_VIDEO_H264_POC_TYPE_0, STD_VIDEO_H264_POC_TYPE_1, StdVideoH264PictureParameterSet,
    StdVideoH264ScalingLists, StdVideoH264SequenceParameterSet,
};

/// A picture and the sixteen it may refer to.
pub const SLOTS: u32 = 17;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sps {
    pub profile_idc: u8,
    pub level_idc: u8,
    pub chroma_format_idc: u8,
    pub bit_depth_luma_minus8: u8,
    pub bit_depth_chroma_minus8: u8,
    pub log2_max_frame_num_minus4: u8,
    pub pic_order_cnt_type: u8,
    pub log2_max_pic_order_cnt_lsb_minus4: u8,
    pub max_num_ref_frames: u8,
    pub pic_width_in_mbs_minus1: u32,
    pub pic_height_in_map_units_minus1: u32,
    pub direct_8x8_inference_flag: bool,
    pub mb_adaptive_frame_field_flag: bool,
    pub frame_mbs_only_flag: bool,
    pub delta_pic_order_always_zero_flag: bool,
    pub gaps_in_frame_num_value_allowed_flag: bool,
}

impl Sps {
    pub const fn size(&self) -> (u32, u32) {
        let map_units = self.pic_height_in_map_units_minus1 + 1;
        let frame_height_in_mbs = (2 - self.frame_mbs_only_flag as u32) * map_units;
        (
            (self.pic_width_in_mbs_minus1 + 1) * 16,
            frame_height_in_mbs * 16,
        )
    }

    /// Whether the block is given such a sequence: of a profile it is asked
    /// for here, in 4:2:0 of 8 bits.
    pub fn taken(&self) -> bool {
        profile(self.profile_idc.into()).is_some()
            && self.chroma_format_idc == 1
            && self.bit_depth_luma_minus8 + self.bit_depth_chroma_minus8 == 0
    }
}

impl From<&StdVideoH264SequenceParameterSet> for Sps {
    fn from(s: &StdVideoH264SequenceParameterSet) -> Self {
        let f = s.flags;
        let poc = s.pic_order_cnt_type;
        Sps {
            profile_idc: s.profile_idc as u8,
            level_idc: std_h264::level_idc(s.level_idc).unwrap_or(0),
            chroma_format_idc: s.chroma_format_idc as u8,
            bit_depth_luma_minus8: s.bit_depth_luma_minus8,
            bit_depth_chroma_minus8: s.bit_depth_chroma_minus8,
            log2_max_frame_num_minus4: s.log2_max_frame_num_minus4,
            pic_order_cnt_type: poc as u8,
            log2_max_pic_order_cnt_lsb_minus4: if poc == STD_VIDEO_H264_POC_TYPE_0 {
                s.log2_max_pic_order_cnt_lsb_minus4
            } else {
                0
            },
            max_num_ref_frames: s.max_num_ref_frames,
            pic_width_in_mbs_minus1: s.pic_width_in_mbs_minus1,
            pic_height_in_map_units_minus1: s.pic_height_in_map_units_minus1,
            direct_8x8_inference_flag: f.direct_8x8_inference_flag(),
            mb_adaptive_frame_field_flag: f.mb_adaptive_frame_field_flag(),
            frame_mbs_only_flag: f.frame_mbs_only_flag(),
            delta_pic_order_always_zero_flag: poc == STD_VIDEO_H264_POC_TYPE_1
                && f.delta_pic_order_always_zero_flag(),
            gaps_in_frame_num_value_allowed_flag: f.gaps_in_frame_num_value_allowed_flag(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pps {
    pub entropy_coding_mode_flag: bool,
    pub bottom_field_pic_order_in_frame_present_flag: bool,
    pub num_ref_idx_l0_default_active_minus1: u8,
    pub num_ref_idx_l1_default_active_minus1: u8,
    pub weighted_pred_flag: bool,
    pub weighted_bipred_idc: u8,
    pub pic_init_qp_minus26: i8,
    pub pic_init_qs_minus26: i8,
    pub chroma_qp_index_offset: i8,
    pub deblocking_filter_control_present_flag: bool,
    pub constrained_intra_pred_flag: bool,
    pub redundant_pic_cnt_present_flag: bool,
    pub transform_8x8_mode_flag: bool,
    pub second_chroma_qp_index_offset: i8,
}

impl From<&StdVideoH264PictureParameterSet> for Pps {
    fn from(p: &StdVideoH264PictureParameterSet) -> Self {
        let f = p.flags;
        Pps {
            entropy_coding_mode_flag: f.entropy_coding_mode_flag(),
            bottom_field_pic_order_in_frame_present_flag: f
                .bottom_field_pic_order_in_frame_present_flag(),
            num_ref_idx_l0_default_active_minus1: p.num_ref_idx_l0_default_active_minus1,
            num_ref_idx_l1_default_active_minus1: p.num_ref_idx_l1_default_active_minus1,
            weighted_pred_flag: f.weighted_pred_flag(),
            weighted_bipred_idc: p.weighted_bipred_idc as u8,
            pic_init_qp_minus26: p.pic_init_qp_minus26,
            pic_init_qs_minus26: p.pic_init_qs_minus26,
            chroma_qp_index_offset: p.chroma_qp_index_offset,
            deblocking_filter_control_present_flag: f.deblocking_filter_control_present_flag(),
            constrained_intra_pred_flag: f.constrained_intra_pred_flag(),
            redundant_pic_cnt_present_flag: f.redundant_pic_cnt_present_flag(),
            transform_8x8_mode_flag: f.transform_8x8_mode_flag(),
            second_chroma_qp_index_offset: p.second_chroma_qp_index_offset,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scaling {
    pub lists_4x4: [[u8; 16]; 6],
    pub lists_8x8: [[u8; 64]; 2],
}

const _: () = assert!(
    matches!(
        vcn::AVC_ITS_SCALING_LIST_4X4,
        vcn::ArrayField {
            bytes: 16,
            count: 6,
            ..
        }
    ) && matches!(
        vcn::AVC_ITS_SCALING_LIST_8X8,
        vcn::ArrayField {
            bytes: 64,
            count: 2,
            ..
        }
    )
);

impl Scaling {
    pub fn of(
        seq: Option<&StdVideoH264ScalingLists>,
        pic: Option<&StdVideoH264ScalingLists>,
    ) -> Self {
        let (seq, pic) = (seq.map(std_h264::matrix), pic.map(std_h264::matrix));
        let (lists_4x4, lists_8x8) = scaling_lists(seq.as_ref(), pic.as_ref());
        Scaling {
            lists_4x4: lists_4x4.map(|l| raster_4x4(&l)),
            lists_8x8: [raster_8x8(&lists_8x8[0]), raster_8x8(&lists_8x8[1])],
        }
    }
}

/// A slot is named in seven bits beside the long-term one, and all eight
/// set mark a place in the list as empty.
pub const SLOT_END: u8 = 127;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reference {
    pub slot: u8,
    pub va: u64,
    pub frame_num: u32,
    pub long_term: bool,
    pub order_cnt: [i32; 2],
    pub fields: [bool; 2],
    pub non_existing: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Picture<'a> {
    pub sps: &'a Sps,
    pub pps: &'a Pps,
    pub scaling: &'a Scaling,
    pub frame_num: u32,
    pub order_cnt: [i32; 2],
    pub slot: u8,
    pub refs: &'a [Reference],
}

/// The block's name for a profile, of those it is asked for here.
pub fn profile(profile_idc: u32) -> Option<u32> {
    match profile_idc {
        66 => Some(vcn::RDECODE_H264_PROFILE_BASELINE),
        77 => Some(vcn::RDECODE_H264_PROFILE_MAIN),
        100 => Some(vcn::RDECODE_H264_PROFILE_HIGH),
        _ => None,
    }
}

pub fn decode(
    session: &Session,
    at: &Buffers,
    (dpb, layout): (&Layout, &Layout),
    picture: &Picture<'_>,
    message: &mut [u8],
) -> Package {
    let (sps, pps) = (picture.sps, picture.pps);
    let dpb_size = u32::from(sps.max_num_ref_frames).min(16);
    // The block lists as many as a picture may refer to, and is told no more.
    let refs = &picture.refs[..picture.refs.len().min(vcn::AVC_REF_FRAME_LIST.count)];
    let at_each = refs.iter().map(|r| r.va);
    let package = super::decode(
        session,
        at,
        message,
        sps.size(),
        (dpb, layout),
        at_each,
        dpb_size,
    );

    let a = super::CODEC_AT;
    let sps_flags = [
        (
            sps.direct_8x8_inference_flag,
            vcn::RDECODE_SPS_INFO_H264_DIRECT_8X8_INFERENCE_FLAG_SHIFT,
        ),
        (
            sps.mb_adaptive_frame_field_flag,
            vcn::RDECODE_SPS_INFO_H264_MB_ADAPTIVE_FRAME_FIELD_FLAG_SHIFT,
        ),
        (
            sps.frame_mbs_only_flag,
            vcn::RDECODE_SPS_INFO_H264_FRAME_MBS_ONLY_FLAG_SHIFT,
        ),
        (
            sps.delta_pic_order_always_zero_flag,
            vcn::RDECODE_SPS_INFO_H264_DELTA_PIC_ORDER_ALWAYS_ZERO_FLAG_SHIFT,
        ),
        (
            sps.gaps_in_frame_num_value_allowed_flag,
            vcn::RDECODE_SPS_INFO_H264_GAPS_IN_FRAME_NUM_VALUE_ALLOWED_FLAG_SHIFT,
        ),
    ];
    // These bits have no names of their own (`ac_vcn_dec.c`, `build_avc_msg`).
    let pps_flags = u32::from(pps.transform_8x8_mode_flag)
        | u32::from(pps.redundant_pic_cnt_present_flag) << 1
        | u32::from(pps.constrained_intra_pred_flag) << 2
        | u32::from(pps.deblocking_filter_control_present_flag) << 3
        | u32::from(pps.weighted_bipred_idc) << 4
        | u32::from(pps.weighted_pred_flag) << 6
        | u32::from(pps.bottom_field_pic_order_in_frame_present_flag) << 7
        | u32::from(pps.entropy_coding_mode_flag) << 8;
    for (field, value) in [
        (
            vcn::AVC_PROFILE,
            profile(sps.profile_idc.into()).unwrap_or(vcn::RDECODE_H264_PROFILE_BASELINE),
        ),
        (vcn::AVC_LEVEL, sps.level_idc.into()),
        (
            vcn::AVC_SPS_INFO_FLAGS,
            sps_flags
                .iter()
                .fold(0, |f, &(on, shift)| f | u32::from(on) << shift),
        ),
        (vcn::AVC_PPS_INFO_FLAGS, pps_flags),
        (vcn::AVC_CHROMA_FORMAT, sps.chroma_format_idc.into()),
        (
            vcn::AVC_BIT_DEPTH_LUMA_MINUS8,
            sps.bit_depth_luma_minus8.into(),
        ),
        (
            vcn::AVC_BIT_DEPTH_CHROMA_MINUS8,
            sps.bit_depth_chroma_minus8.into(),
        ),
        (
            vcn::AVC_LOG2_MAX_FRAME_NUM_MINUS4,
            sps.log2_max_frame_num_minus4.into(),
        ),
        (vcn::AVC_PIC_ORDER_CNT_TYPE, sps.pic_order_cnt_type.into()),
        (
            vcn::AVC_LOG2_MAX_PIC_ORDER_CNT_LSB_MINUS4,
            sps.log2_max_pic_order_cnt_lsb_minus4.into(),
        ),
        (vcn::AVC_NUM_REF_FRAMES, sps.max_num_ref_frames.into()),
        (vcn::AVC_PIC_INIT_QP_MINUS26, pps.pic_init_qp_minus26 as u32),
        (vcn::AVC_PIC_INIT_QS_MINUS26, pps.pic_init_qs_minus26 as u32),
        (
            vcn::AVC_CHROMA_QP_INDEX_OFFSET,
            pps.chroma_qp_index_offset as u32,
        ),
        (
            vcn::AVC_SECOND_CHROMA_QP_INDEX_OFFSET,
            pps.second_chroma_qp_index_offset as u32,
        ),
        (
            vcn::AVC_NUM_REF_IDX_L0_ACTIVE_MINUS1,
            pps.num_ref_idx_l0_default_active_minus1.into(),
        ),
        (
            vcn::AVC_NUM_REF_IDX_L1_ACTIVE_MINUS1,
            pps.num_ref_idx_l1_default_active_minus1.into(),
        ),
        (vcn::AVC_FRAME_NUM, picture.frame_num),
        (vcn::AVC_DECODED_PIC_IDX, picture.slot.into()),
        (vcn::AVC_CURR_PIC_REF_FRAME_NUM, refs.len() as u32),
    ] {
        put(message, a, field, value);
    }
    for (at, cnt) in elements(vcn::AVC_CURR_FIELD_ORDER_CNT_LIST).zip(picture.order_cnt) {
        put(message, a, at, cnt as u32);
    }

    for at in elements(vcn::AVC_REF_FRAME_LIST) {
        put(message, a, at, 0xff);
    }
    let (mut used, mut non_existing) = (0, 0);
    let listed = elements(vcn::AVC_REF_FRAME_LIST).zip(elements(vcn::AVC_FRAME_NUM_LIST));
    for (n, ((frame, num), r)) in listed.zip(refs).enumerate() {
        put(
            message,
            a,
            frame,
            u32::from(r.slot) | u32::from(r.long_term) << 7,
        );
        put(message, a, num, r.frame_num);
        for (f, on) in r.fields.into_iter().enumerate() {
            used |= u32::from(on) << (2 * n + f);
        }
        non_existing |= u32::from(r.non_existing) << n;
    }
    let cnts = refs.iter().flat_map(|r| r.order_cnt);
    for (at, cnt) in elements(vcn::AVC_FIELD_ORDER_CNT_LIST).zip(cnts) {
        put(message, a, at, cnt as u32);
    }
    put(message, a, vcn::AVC_USED_FOR_REFERENCE_FLAGS, used);
    put(message, a, vcn::AVC_NON_EXISTING_FRAME_FLAGS, non_existing);

    let s = super::Codec::H264.tables_at();
    let Scaling {
        lists_4x4,
        lists_8x8,
    } = picture.scaling;
    for ((at, bytes), list) in elements(vcn::AVC_ITS_SCALING_LIST_4X4).zip(lists_4x4) {
        message[s + at..][..bytes].copy_from_slice(list);
    }
    for ((at, bytes), list) in elements(vcn::AVC_ITS_SCALING_LIST_8X8).zip(lists_8x8) {
        message[s + at..][..bytes].copy_from_slice(list);
    }
    package
}
