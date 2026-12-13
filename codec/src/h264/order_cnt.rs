use super::super::Error;
use super::sps::{PicOrderCntType, SeqParameterSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Carried {
    pic_order_cnt_msb: i64,
    pic_order_cnt_lsb: i64,
    frame_num: u32,
    frame_num_offset: i64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Coded {
    pub idr_pic_flag: bool,
    pub reference: bool,
    pub frame_num: u32,
    pub bottom_field_flag: Option<bool>,
    pub pic_order_cnt_lsb: u16,
    pub delta_pic_order_cnt_bottom: i32,
    pub delta_pic_order_cnt: [i32; 2],
}

pub(super) fn pic_order_cnt(
    sps: &SeqParameterSet,
    picture: &Coded,
    carried: &Carried,
) -> Result<([i32; 2], Carried), Error> {
    let frame_num = i64::from(picture.frame_num);
    let max_frame_num = 1i64 << (sps.log2_max_frame_num_minus4 + 4);
    let delta_pic_order_cnt = picture.delta_pic_order_cnt.map(i64::from);
    let mut next = *carried;
    let frame_num_offset = if picture.idr_pic_flag {
        0
    } else if carried.frame_num > picture.frame_num {
        carried.frame_num_offset + max_frame_num
    } else {
        carried.frame_num_offset
    };
    (next.frame_num, next.frame_num_offset) = (picture.frame_num, frame_num_offset);

    let (top, bottom) = match &sps.pic_order_cnt_type {
        PicOrderCntType::Type0 {
            log2_max_pic_order_cnt_lsb_minus4,
        } => {
            let max_pic_order_cnt_lsb = 1i64 << (log2_max_pic_order_cnt_lsb_minus4 + 4);
            let pic_order_cnt_lsb = i64::from(picture.pic_order_cnt_lsb);
            let (prev_msb, prev_lsb) = if picture.idr_pic_flag {
                (0, 0)
            } else {
                (carried.pic_order_cnt_msb, carried.pic_order_cnt_lsb)
            };
            let pic_order_cnt_msb = if pic_order_cnt_lsb < prev_lsb
                && prev_lsb - pic_order_cnt_lsb >= max_pic_order_cnt_lsb / 2
            {
                prev_msb + max_pic_order_cnt_lsb
            } else if pic_order_cnt_lsb > prev_lsb
                && pic_order_cnt_lsb - prev_lsb > max_pic_order_cnt_lsb / 2
            {
                prev_msb - max_pic_order_cnt_lsb
            } else {
                prev_msb
            };
            if picture.reference {
                (next.pic_order_cnt_msb, next.pic_order_cnt_lsb) =
                    (pic_order_cnt_msb, pic_order_cnt_lsb);
            }
            let top = pic_order_cnt_msb + pic_order_cnt_lsb;
            let bottom = if picture.bottom_field_flag.is_none() {
                top + i64::from(picture.delta_pic_order_cnt_bottom)
            } else {
                top
            };
            (top, bottom)
        }
        PicOrderCntType::Type1 {
            offset_for_non_ref_pic,
            offset_for_top_to_bottom_field,
            offset_for_ref_frame,
            ..
        } => {
            let mut abs_frame_num = if offset_for_ref_frame.is_empty() {
                0
            } else {
                frame_num_offset + frame_num
            };
            if !picture.reference && abs_frame_num > 0 {
                abs_frame_num -= 1;
            }
            let mut expected_pic_order_cnt = 0;
            if abs_frame_num > 0 {
                let cycle = offset_for_ref_frame.len() as i64;
                let expected_delta_per_pic_order_cnt_cycle: i64 = offset_for_ref_frame
                    .iter()
                    .map(|&offset| i64::from(offset))
                    .sum();
                let frame_num_in_pic_order_cnt_cycle = ((abs_frame_num - 1) % cycle) as usize;
                expected_pic_order_cnt = ((abs_frame_num - 1) / cycle)
                    .checked_mul(expected_delta_per_pic_order_cnt_cycle)
                    .ok_or(PAST)?
                    + offset_for_ref_frame[..=frame_num_in_pic_order_cnt_cycle]
                        .iter()
                        .map(|&offset| i64::from(offset))
                        .sum::<i64>();
            }
            if !picture.reference {
                expected_pic_order_cnt += i64::from(*offset_for_non_ref_pic);
            }
            let top = expected_pic_order_cnt + delta_pic_order_cnt[0];
            let bottom = top
                + i64::from(*offset_for_top_to_bottom_field)
                + if picture.bottom_field_flag.is_none() {
                    delta_pic_order_cnt[1]
                } else {
                    0
                };
            (top, bottom)
        }
        PicOrderCntType::Type2 => {
            let temp_pic_order_cnt = if picture.idr_pic_flag {
                0
            } else {
                2 * (frame_num_offset + frame_num) - i64::from(!picture.reference)
            };
            (temp_pic_order_cnt, temp_pic_order_cnt)
        }
    };

    let within = |value: i64| i32::try_from(value).map_err(|_| PAST);
    within(next.pic_order_cnt_msb)?;
    within(next.frame_num_offset)?;
    let order_cnt = [within(top)?, within(bottom)?];
    if picture.idr_pic_flag {
        let first = match picture.bottom_field_flag {
            None => top.min(bottom),
            Some(false) => top,
            Some(true) => bottom,
        };
        if first != 0 {
            return Err(Error::Invalid(
                "8.2.1: the picture order count of an IDR picture is not 0",
            ));
        }
    }
    Ok((order_cnt, next))
}

const PAST: Error = Error::Invalid("8.2.1: a picture order count past 32 bits");

pub(super) fn after_all_unused(
    order_cnt: [i32; 2],
    bottom_field_flag: Option<bool>,
) -> ([i32; 2], Carried) {
    let [top, bottom] = order_cnt.map(i64::from);
    let temp_pic_order_cnt = match bottom_field_flag {
        None => top.min(bottom),
        Some(false) => top,
        Some(true) => bottom,
    };
    let order_cnt = [top, bottom].map(|count| (count - temp_pic_order_cnt) as i32);
    let carried = Carried {
        pic_order_cnt_msb: 0,
        pic_order_cnt_lsb: if bottom_field_flag == Some(true) {
            0
        } else {
            i64::from(order_cnt[0])
        },
        frame_num: 0,
        frame_num_offset: 0,
    };
    (order_cnt, carried)
}

#[cfg(test)]
mod tests {
    use super::super::sps::{PicOrderCntType, SeqParameterSet};
    use super::{Carried, Coded, after_all_unused, pic_order_cnt};

    fn sps(pic_order_cnt_type: PicOrderCntType) -> SeqParameterSet {
        SeqParameterSet {
            profile_idc: 77,
            constraint_set_flags: [false; 6],
            level_idc: 30,
            seq_parameter_set_id: 0,
            chroma_format_idc: 1,
            separate_colour_plane_flag: false,
            bit_depth_luma_minus8: 0,
            bit_depth_chroma_minus8: 0,
            qpprime_y_zero_transform_bypass_flag: false,
            seq_scaling_matrix: None,
            log2_max_frame_num_minus4: 0,
            pic_order_cnt_type,
            max_num_ref_frames: 1,
            gaps_in_frame_num_value_allowed_flag: false,
            pic_width_in_mbs_minus1: 10,
            pic_height_in_map_units_minus1: 8,
            frame_mbs_only_flag: true,
            mb_adaptive_frame_field_flag: false,
            direct_8x8_inference_flag: true,
            frame_cropping: None,
            vui_parameters: None,
        }
    }

    fn frame(idr_pic_flag: bool, reference: bool, frame_num: u32, lsb: u16) -> Coded {
        Coded {
            idr_pic_flag,
            reference,
            frame_num,
            bottom_field_flag: None,
            pic_order_cnt_lsb: lsb,
            delta_pic_order_cnt_bottom: 1,
            delta_pic_order_cnt: [0, 0],
        }
    }

    #[derive(Clone, Copy)]
    struct TestPic {
        idr: bool,
        reference: bool,
        value: u32,
    }

    const fn pic(idr: bool, reference: bool, value: u32) -> TestPic {
        TestPic {
            idr,
            reference,
            value,
        }
    }

    #[test]
    fn type_0_wraps_its_least_significant_bits() {
        let sps = sps(PicOrderCntType::Type0 {
            log2_max_pic_order_cnt_lsb_minus4: 0,
        });
        let mut carried = Carried::default();
        let pictures = [
            pic(true, true, 0),
            pic(false, true, 6),
            pic(false, true, 12),
            pic(false, true, 2),
        ];
        let mut counts = [0; 4];
        for (p, count) in pictures.into_iter().zip(&mut counts) {
            let (order_cnt, next) = pic_order_cnt(
                &sps,
                &frame(p.idr, p.reference, 0, p.value as u16),
                &carried,
            )
            .unwrap();
            (*count, carried) = (order_cnt[0], next);
            assert_eq!(order_cnt[1], order_cnt[0] + 1);
        }
        assert_eq!(counts, [0, 6, 12, 18]);
        let (order_cnt, next) = pic_order_cnt(&sps, &frame(false, false, 0, 14), &carried).unwrap();
        assert_eq!(order_cnt, [14, 15]);
        assert_eq!(next, carried);
        assert!(pic_order_cnt(&sps, &frame(true, true, 0, 4), &carried).is_err());
    }

    #[test]
    fn type_2_follows_decoding_order() {
        let sps = sps(PicOrderCntType::Type2);
        let mut carried = Carried::default();
        let pictures = [
            pic(true, true, 0),
            pic(false, true, 15),
            pic(false, false, 0),
            pic(false, true, 0),
        ];
        let mut counts = [0; 4];
        for (p, count) in pictures.into_iter().zip(&mut counts) {
            let (order_cnt, next) =
                pic_order_cnt(&sps, &frame(p.idr, p.reference, p.value, 0), &carried).unwrap();
            (*count, carried) = (order_cnt[0], next);
        }
        assert_eq!(counts, [0, 30, 31, 32]);
    }

    #[test]
    fn type_1_steps_by_its_cycle() {
        let sps = sps(PicOrderCntType::Type1 {
            delta_pic_order_always_zero_flag: true,
            offset_for_non_ref_pic: -2,
            offset_for_top_to_bottom_field: 1,
            offset_for_ref_frame: alloc::vec::Vec::from([4, 6]),
        });
        let mut carried = Carried::default();
        let pictures = [
            pic(true, true, 0),
            pic(false, true, 1),
            pic(false, true, 2),
            pic(false, false, 3),
        ];
        let mut counts = [0; 4];
        for (p, count) in pictures.into_iter().zip(&mut counts) {
            let (order_cnt, next) =
                pic_order_cnt(&sps, &frame(p.idr, p.reference, p.value, 0), &carried).unwrap();
            (*count, carried) = (order_cnt[0], next);
            assert_eq!(order_cnt[1], order_cnt[0] + 1);
        }
        assert_eq!(counts, [0, 4, 10, 8]);
    }

    #[test]
    fn a_picture_that_marks_all_unused_starts_the_count_again() {
        let (order_cnt, carried) = after_all_unused([40, 37], None);
        assert_eq!(order_cnt, [3, 0]);
        let sps = sps(PicOrderCntType::Type0 {
            log2_max_pic_order_cnt_lsb_minus4: 0,
        });
        let (order_cnt, _) = pic_order_cnt(&sps, &frame(false, true, 1, 5), &carried).unwrap();
        assert_eq!(order_cnt, [5, 6]);
    }
}
