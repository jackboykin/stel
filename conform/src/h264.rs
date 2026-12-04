use stel_codec::h264::{
    self, CodedPicture, Other, PicOrderCntType, PicParameterSet, ScalingList, ScalingMatrix,
    SeqParameterSet,
};
use stel_vk_defs::{
    StdVideoDecodeH264PictureInfo, StdVideoDecodeH264PictureInfoFlags,
    StdVideoDecodeH264ReferenceInfo, StdVideoDecodeH264ReferenceInfoFlags,
    StdVideoH264PictureParameterSet, StdVideoH264PpsFlags, StdVideoH264ScalingLists,
    StdVideoH264SequenceParameterSet, StdVideoH264SpsFlags,
};

use crate::Verdict;
use crate::vk::Gpu;
use crate::vk::video::{Decode, Sets, Video};

pub(crate) fn case(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
    let Some((name, bytes)) = crate::stream(seed) else {
        return Ok(Verdict::Skip(format!("no stream {seed}")));
    };
    let bytes = bytes?;
    let taken = takes(&bytes).map_err(|e| format!("{name}: syntax: {e:?}"))?;
    let Some(t) = taken else {
        return Ok(Verdict::Skip(format!(
            "{name}: not a stream the queue takes"
        )));
    };
    let Some(mut video) = gpu.video(t.profile_idc, t.interlaced, t.size)? else {
        return Ok(Verdict::Skip("no video decode queue".into()));
    };
    let judged = h264::judge(&mut video, &bytes).map_err(|e| format!("{name}: {e}"))?;
    Ok(match judged.first {
        None => Verdict::Pass,
        Some(why) => Verdict::Fail(format!(
            "{name}: {} of {} pictures right; {why}",
            judged.right, judged.pictures
        )),
    })
}

struct Taken {
    profile_idc: i32,
    interlaced: bool,
    size: (u32, u32),
}

fn takes(stream: &[u8]) -> Result<Option<Taken>, stel_codec::Error> {
    let mut t = Taken {
        profile_idc: 66,
        interlaced: false,
        size: (0, 0),
    };
    let whole = h264::whole(stream, |sps| {
        t.profile_idc = t.profile_idc.max(sps.profile_idc.into());
        t.interlaced |= !sps.frame_mbs_only_flag;
        t.size.0 = t.size.0.max(sps.pic_width_in_mbs() * 16);
        t.size.1 = t.size.1.max(sps.frame_height_in_mbs() * 16);
        matches!(sps.profile_idc, 66 | 77 | 100)
            && sps.chroma_format_idc == 1
            && sps.bit_depth_luma_minus8 + sps.bit_depth_chroma_minus8 == 0
    })?;
    Ok(whole.then_some(t))
}

fn bits(flags: &[bool]) -> u32 {
    flags
        .iter()
        .enumerate()
        .fold(0, |b, (n, &on)| b | u32::from(on) << n)
}

fn std_lists(m: &ScalingMatrix) -> StdVideoH264ScalingLists {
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

const LEVELS: [u8; 19] = [
    10, 11, 12, 13, 20, 21, 22, 30, 31, 32, 40, 41, 42, 50, 51, 52, 60, 61, 62,
];

fn std_sps(s: &SeqParameterSet) -> StdVideoH264SequenceParameterSet {
    let (poc, lsb, always_zero, non_ref, top_to_bottom) = match &s.pic_order_cnt_type {
        PicOrderCntType::Type0 {
            log2_max_pic_order_cnt_lsb_minus4,
        } => (0, *log2_max_pic_order_cnt_lsb_minus4, false, 0, 0),
        PicOrderCntType::Type1 {
            delta_pic_order_always_zero_flag,
            offset_for_non_ref_pic,
            offset_for_top_to_bottom_field,
            ..
        } => (
            1,
            0,
            *delta_pic_order_always_zero_flag,
            *offset_for_non_ref_pic,
            *offset_for_top_to_bottom_field,
        ),
        PicOrderCntType::Type2 => (2, 0, false, 0, 0),
    };
    let crop = s.frame_cropping;
    let flags = [
        (6, s.direct_8x8_inference_flag),
        (7, s.mb_adaptive_frame_field_flag),
        (8, s.frame_mbs_only_flag),
        (9, always_zero),
        (10, s.separate_colour_plane_flag),
        (11, s.gaps_in_frame_num_value_allowed_flag),
        (12, s.qpprime_y_zero_transform_bypass_flag),
        (13, crop.is_some()),
        (14, s.seq_scaling_matrix.is_some()),
    ];
    let constraints = bits(&s.constraint_set_flags);
    StdVideoH264SequenceParameterSet {
        flags: StdVideoH264SpsFlags {
            bits0: flags
                .iter()
                .fold(constraints, |b, &(n, on)| b | u32::from(on) << n),
        },
        profile_idc: s.profile_idc.into(),
        level_idc: LEVELS.iter().position(|&l| l == s.level_idc).unwrap_or(0) as i32,
        chroma_format_idc: s.chroma_format_idc.into(),
        seq_parameter_set_id: s.seq_parameter_set_id,
        bit_depth_luma_minus8: s.bit_depth_luma_minus8,
        bit_depth_chroma_minus8: s.bit_depth_chroma_minus8,
        log2_max_frame_num_minus4: s.log2_max_frame_num_minus4,
        pic_order_cnt_type: poc,
        offset_for_non_ref_pic: non_ref,
        offset_for_top_to_bottom_field: top_to_bottom,
        log2_max_pic_order_cnt_lsb_minus4: lsb,
        num_ref_frames_in_pic_order_cnt_cycle: 0,
        max_num_ref_frames: s.max_num_ref_frames as u8,
        reserved1: 0,
        pic_width_in_mbs_minus1: s.pic_width_in_mbs_minus1,
        pic_height_in_map_units_minus1: s.pic_height_in_map_units_minus1,
        frame_crop_left_offset: crop.map_or(0, |c| c.frame_crop_left_offset),
        frame_crop_right_offset: crop.map_or(0, |c| c.frame_crop_right_offset),
        frame_crop_top_offset: crop.map_or(0, |c| c.frame_crop_top_offset),
        frame_crop_bottom_offset: crop.map_or(0, |c| c.frame_crop_bottom_offset),
        reserved2: 0,
        pOffsetForRefFrame: core::ptr::null(),
        pScalingLists: core::ptr::null(),
        pSequenceParameterSetVui: core::ptr::null(),
    }
}

fn std_pps(p: &PicParameterSet) -> StdVideoH264PictureParameterSet {
    StdVideoH264PictureParameterSet {
        flags: StdVideoH264PpsFlags {
            bits0: bits(&[
                p.transform_8x8_mode_flag,
                p.redundant_pic_cnt_present_flag,
                p.constrained_intra_pred_flag,
                p.deblocking_filter_control_present_flag,
                p.weighted_pred_flag,
                p.bottom_field_pic_order_in_frame_present_flag,
                p.entropy_coding_mode_flag,
                p.pic_scaling_matrix.is_some(),
            ]),
        },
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

fn reference(
    fields: [bool; 2],
    frame_num: u32,
    long_term: bool,
    order_cnt: [i32; 2],
    non_existing: bool,
) -> StdVideoDecodeH264ReferenceInfo {
    let [top, bottom] = match fields {
        [true, true] => [false, false],
        f => f,
    };
    StdVideoDecodeH264ReferenceInfo {
        flags: StdVideoDecodeH264ReferenceInfoFlags {
            bits0: bits(&[top, bottom, long_term, non_existing]),
        },
        FrameNum: frame_num as u16,
        reserved: 0,
        PicOrderCnt: order_cnt,
    }
}

impl Other for Video {
    type Error = String;

    fn decode(&mut self, p: &CodedPicture) -> Result<(), String> {
        let h = &p.slice.header;
        let field = h.bottom_field_flag;
        let info = StdVideoDecodeH264PictureInfo {
            flags: StdVideoDecodeH264PictureInfoFlags {
                bits0: bits(&[
                    field.is_some(),
                    false,
                    h.idr_pic_id.is_some(),
                    field == Some(true),
                    p.reference,
                ]),
            },
            seq_parameter_set_id: p.sps.seq_parameter_set_id,
            pic_parameter_set_id: p.pps.pic_parameter_set_id,
            reserved1: 0,
            reserved2: 0,
            frame_num: h.frame_num,
            idr_pic_id: h.idr_pic_id.unwrap_or(0),
            PicOrderCnt: p.slice.field_order_cnt,
        };
        let fields = match field {
            None => [true, true],
            Some(bottom) => [!bottom, bottom],
        };
        let order_cnt = p.slice.field_order_cnt;
        let refs = p.refs.iter().map(|r| {
            let info = reference(
                r.fields,
                r.frame_num,
                r.long_term,
                r.order_cnt,
                r.non_existing,
            );
            (r.slot as u8, info)
        });
        let refs: Vec<_> = refs.collect();
        Video::decode(
            self,
            &Decode {
                slices: &p.slices,
                offsets: &p.offsets,
                sets: &Sets {
                    sps: std_sps(&p.sps),
                    sps_lists: p.sps.seq_scaling_matrix.as_ref().map(std_lists),
                    pps: std_pps(&p.pps),
                    pps_lists: p.pps.pic_scaling_matrix.as_ref().map(std_lists),
                },
                info,
                extent: (
                    p.sps.pic_width_in_mbs() * 16,
                    p.sps.frame_height_in_mbs() * 16,
                ),
                slot: p.slice.slot as u8,
                setup: reference(fields, h.frame_num.into(), false, order_cnt, false),
                refs: &refs,
            },
        )
    }

    fn read(&mut self, slot: usize) -> Result<h264::Nv12, String> {
        let nv12 = self.output(slot as u8);
        Ok(h264::Nv12 {
            bytes: nv12.bytes,
            luma: nv12.luma,
            chroma: nv12.chroma,
        })
    }
}
