use alloc::vec::Vec;

use super::super::Error;
use super::rbsp::Rbsp;
use super::sps::{ScalingMatrix, SeqParameterSet, scaling_matrix, ue_to};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PicParameterSet {
    pub pic_parameter_set_id: u8,
    pub seq_parameter_set_id: u8,
    pub entropy_coding_mode_flag: bool,
    pub bottom_field_pic_order_in_frame_present_flag: bool,
    pub slice_groups: Option<SliceGroups>,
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
    pub pic_scaling_matrix: Option<ScalingMatrix>,
    pub second_chroma_qp_index_offset: i8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SliceGroups {
    pub num_slice_groups_minus1: u8,
    pub map: SliceGroupMap,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SliceGroupMap {
    Interleaved {
        run_length_minus1: Vec<u32>,
    },
    Dispersed,
    Foreground {
        rectangles: Vec<(u32, u32)>,
    },
    Changing {
        slice_group_map_type: u8,
        slice_group_change_direction_flag: bool,
        slice_group_change_rate_minus1: u32,
    },
    Explicit {
        slice_group_id: Vec<u8>,
    },
}

pub(super) fn se_within(
    rbsp: &mut Rbsp,
    min: i32,
    max: i32,
    rule: &'static str,
) -> Result<i8, Error> {
    let value = rbsp.se()?;
    if !(min..=max).contains(&value) {
        return Err(Error::Invalid(rule));
    }
    Ok(value as i8)
}

pub(super) fn pic_parameter_set_id(data: &[u8]) -> Result<u8, Error> {
    let id = ue_to(
        &mut Rbsp::new(data)?,
        255,
        "7.4.2.2: pic_parameter_set_id is over 255",
    )?;
    Ok(id as u8)
}

pub fn pic_parameter_set_rbsp<'a>(
    data: &[u8],
    seq_parameter_set: impl FnOnce(u8) -> Option<&'a SeqParameterSet>,
) -> Result<PicParameterSet, Error> {
    let mut rbsp = Rbsp::new(data)?;
    let rbsp = &mut rbsp;
    let pic_parameter_set_id = ue_to(rbsp, 255, "7.4.2.2: pic_parameter_set_id is over 255")? as u8;
    let seq_parameter_set_id = ue_to(rbsp, 31, "7.4.2.2: seq_parameter_set_id is over 31")? as u8;
    let sps = seq_parameter_set(seq_parameter_set_id).ok_or(Error::Invalid(
        "7.4.1.2.1: a picture parameter set names a sequence parameter set that was not received",
    ))?;
    let pic_size_in_map_units =
        u64::from(sps.pic_width_in_mbs()) * (u64::from(sps.pic_height_in_map_units_minus1) + 1);
    let entropy_coding_mode_flag = rbsp.flag()?;
    let bottom_field_pic_order_in_frame_present_flag = rbsp.flag()?;

    let num_slice_groups_minus1 = ue_to(rbsp, 7, "A.2: num_slice_groups_minus1 is over 7")? as u8;
    let slice_groups = if num_slice_groups_minus1 > 0 {
        let groups = u32::from(num_slice_groups_minus1) + 1;
        let unit = |value: u32, rule| {
            if u64::from(value) < pic_size_in_map_units {
                Ok(value)
            } else {
                Err(Error::Invalid(rule))
            }
        };
        let map = match rbsp.ue()? {
            0 => SliceGroupMap::Interleaved {
                run_length_minus1: (0..groups)
                    .map(|_| {
                        unit(
                            rbsp.ue()?,
                            "7.4.2.2: run_length_minus1 is over PicSizeInMapUnits - 1",
                        )
                    })
                    .collect::<Result<_, _>>()?,
            },
            1 => SliceGroupMap::Dispersed,
            2 => SliceGroupMap::Foreground {
                rectangles: (1..groups)
                    .map(|_| {
                        let top_left = rbsp.ue()?;
                        let bottom_right = unit(
                            rbsp.ue()?,
                            "7.4.2.2: bottom_right is not less than PicSizeInMapUnits",
                        )?;
                        let column = |unit| unit % sps.pic_width_in_mbs();
                        if top_left > bottom_right || column(top_left) > column(bottom_right) {
                            return Err(Error::Invalid(
                                "7.4.2.2: top_left is below or right of bottom_right",
                            ));
                        }
                        Ok((top_left, bottom_right))
                    })
                    .collect::<Result<_, _>>()?,
            },
            slice_group_map_type @ 3..=5 => {
                if num_slice_groups_minus1 != 1 {
                    return Err(Error::Invalid(
                        "7.4.2.2: slice_group_map_type 3, 4 or 5 without two slice groups",
                    ));
                }
                SliceGroupMap::Changing {
                    slice_group_map_type: slice_group_map_type as u8,
                    slice_group_change_direction_flag: rbsp.flag()?,
                    slice_group_change_rate_minus1: unit(
                        rbsp.ue()?,
                        "7.4.2.2: slice_group_change_rate_minus1 is over PicSizeInMapUnits - 1",
                    )?,
                }
            }
            6 => {
                if u64::from(rbsp.ue()?) + 1 != pic_size_in_map_units {
                    return Err(Error::Invalid(
                        "7.4.2.2: pic_size_in_map_units_minus1 is not PicSizeInMapUnits - 1",
                    ));
                }
                let bits = groups.next_power_of_two().trailing_zeros();
                SliceGroupMap::Explicit {
                    slice_group_id: (0..pic_size_in_map_units)
                        .map(|_| {
                            let slice_group_id = rbsp.u(bits)? as u8;
                            if slice_group_id > num_slice_groups_minus1 {
                                return Err(Error::Invalid(
                                    "7.4.2.2: slice_group_id is over num_slice_groups_minus1",
                                ));
                            }
                            Ok(slice_group_id)
                        })
                        .collect::<Result<_, _>>()?,
                }
            }
            _ => return Err(Error::Invalid("7.4.2.2: slice_group_map_type is over 6")),
        };
        Some(SliceGroups {
            num_slice_groups_minus1,
            map,
        })
    } else {
        None
    };

    let num_ref_idx_l0_default_active_minus1 = ue_to(
        rbsp,
        31,
        "7.4.2.2: num_ref_idx_l0_default_active_minus1 is over 31",
    )? as u8;
    let num_ref_idx_l1_default_active_minus1 = ue_to(
        rbsp,
        31,
        "7.4.2.2: num_ref_idx_l1_default_active_minus1 is over 31",
    )? as u8;
    let weighted_pred_flag = rbsp.flag()?;
    let weighted_bipred_idc = rbsp.u(2)? as u8;
    if weighted_bipred_idc > 2 {
        return Err(Error::Invalid("7.4.2.2: weighted_bipred_idc is 3"));
    }
    let qp_bd_offset_y = 6 * i32::from(sps.bit_depth_luma_minus8);
    let pic_init_qp_minus26 = se_within(
        rbsp,
        -(26 + qp_bd_offset_y),
        25,
        "7.4.2.2: pic_init_qp_minus26 is outside -(26 + QpBdOffsetY) to 25",
    )?;
    let pic_init_qs_minus26 = se_within(
        rbsp,
        -26,
        25,
        "7.4.2.2: pic_init_qs_minus26 is outside -26 to 25",
    )?;
    let chroma_qp_index_offset = se_within(
        rbsp,
        -12,
        12,
        "7.4.2.2: chroma_qp_index_offset is outside -12 to 12",
    )?;
    let mut pps = PicParameterSet {
        pic_parameter_set_id,
        seq_parameter_set_id,
        entropy_coding_mode_flag,
        bottom_field_pic_order_in_frame_present_flag,
        slice_groups,
        num_ref_idx_l0_default_active_minus1,
        num_ref_idx_l1_default_active_minus1,
        weighted_pred_flag,
        weighted_bipred_idc,
        pic_init_qp_minus26,
        pic_init_qs_minus26,
        chroma_qp_index_offset,
        deblocking_filter_control_present_flag: rbsp.flag()?,
        constrained_intra_pred_flag: rbsp.flag()?,
        redundant_pic_cnt_present_flag: rbsp.flag()?,
        transform_8x8_mode_flag: false,
        pic_scaling_matrix: None,
        second_chroma_qp_index_offset: chroma_qp_index_offset,
    };
    if rbsp.more_rbsp_data() {
        pps.transform_8x8_mode_flag = rbsp.flag()?;
        if rbsp.flag()? {
            let lists_8x8 = if sps.chroma_format_idc != 3 { 2 } else { 6 };
            pps.pic_scaling_matrix = Some(scaling_matrix(
                rbsp,
                6 + lists_8x8 * usize::from(pps.transform_8x8_mode_flag),
            )?);
        }
        pps.second_chroma_qp_index_offset = se_within(
            rbsp,
            -12,
            12,
            "7.4.2.2: second_chroma_qp_index_offset is outside -12 to 12",
        )?;
    }
    rbsp.rbsp_trailing_bits()?;
    Ok(pps)
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::super::sps::seq_parameter_set_rbsp;
    use super::{PicParameterSet, SliceGroupMap, SliceGroups, pic_parameter_set_rbsp};

    #[test]
    fn a_main_profile_set() {
        let sps =
            seq_parameter_set_rbsp(&[0x4d, 0x40, 0x15, 0x8d, 0x94, 0xc1, 0x62, 0x62]).unwrap();
        let pps = pic_parameter_set_rbsp(&[0xee, 0x38, 0x80], |_| Some(&sps));
        assert_eq!(
            pps,
            Ok(PicParameterSet {
                pic_parameter_set_id: 0,
                seq_parameter_set_id: 0,
                entropy_coding_mode_flag: true,
                bottom_field_pic_order_in_frame_present_flag: false,
                slice_groups: None,
                num_ref_idx_l0_default_active_minus1: 0,
                num_ref_idx_l1_default_active_minus1: 0,
                weighted_pred_flag: false,
                weighted_bipred_idc: 0,
                pic_init_qp_minus26: 0,
                pic_init_qs_minus26: 0,
                chroma_qp_index_offset: 0,
                deblocking_filter_control_present_flag: false,
                constrained_intra_pred_flag: false,
                redundant_pic_cnt_present_flag: false,
                transform_8x8_mode_flag: false,
                pic_scaling_matrix: None,
                second_chroma_qp_index_offset: 0,
            })
        );
        assert!(pic_parameter_set_rbsp(&[0xee, 0x38, 0x80], |_| None).is_err());
        assert!(pic_parameter_set_rbsp(&[0xee, 0xf8, 0x80], |_| Some(&sps)).is_err());
    }

    #[test]
    fn slice_groups() {
        let sps = seq_parameter_set_rbsp(&[0x42, 0xa0, 0x0a, 0xd5, 0xd2, 0x28, 0x58, 0x9c, 0x80])
            .unwrap();
        let groups = |data: &[u8]| {
            pic_parameter_set_rbsp(data, |_| Some(&sps))
                .unwrap()
                .slice_groups
                .unwrap()
        };
        assert_eq!(
            groups(&[0x50, 0x44, 0x22, 0x35, 0x4e, 0x56, 0x2c, 0x91, 0xc4]),
            SliceGroups {
                num_slice_groups_minus1: 7,
                map: SliceGroupMap::Interleaved {
                    run_length_minus1: Vec::from([16, 12, 1, 0, 6, 4, 2, 10])
                },
            }
        );
        assert_eq!(
            groups(&[0x24, 0x6c, 0x34, 0x0f, 0xc7, 0x01, 0x2c, 0x91, 0xc4]),
            SliceGroups {
                num_slice_groups_minus1: 2,
                map: SliceGroupMap::Foreground {
                    rectangles: Vec::from([(25, 62), (13, 74)])
                },
            }
        );
        assert_eq!(
            groups(&[0x2c, 0x44, 0x89, 0x24, 0x71]),
            SliceGroups {
                num_slice_groups_minus1: 1,
                map: SliceGroupMap::Changing {
                    slice_group_map_type: 3,
                    slice_group_change_direction_flag: true,
                    slice_group_change_rate_minus1: 8,
                },
            }
        );
        let SliceGroupMap::Explicit { slice_group_id } = groups(&[
            0x11, 0x0e, 0x70, 0x31, 0x88, 0x6a, 0xcc, 0x43, 0x56, 0x62, 0x1a, 0xb3, 0x10, 0xd5,
            0x98, 0x86, 0xac, 0xc4, 0x35, 0x66, 0x21, 0xab, 0x31, 0x0d, 0x59, 0x88, 0x6a, 0xcc,
            0x43, 0x56, 0x62, 0x1a, 0xb3, 0x10, 0xd5, 0x98, 0x86, 0xac, 0xc4, 0x35, 0x66, 0x09,
            0x1c, 0x40,
        ])
        .map
        else {
            panic!("slice_group_map_type is not 6");
        };
        assert_eq!(slice_group_id.len(), 99);
        assert_eq!(slice_group_id[..8], [0, 4, 1, 5, 2, 6, 3, 0]);
    }
}
