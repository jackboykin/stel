use alloc::vec::Vec;

use super::super::Error;
use super::pps::{PicParameterSet, SliceGroupMap, se_within};
use super::rbsp::Rbsp;
use super::sps::{PicOrderCntType, SeqParameterSet, ue_to};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliceType {
    P,
    B,
    I,
    Sp,
    Si,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SliceHeader {
    pub first_mb_in_slice: u32,
    pub slice_type: u8,
    pub pic_parameter_set_id: u8,
    pub colour_plane_id: Option<u8>,
    pub frame_num: u16,
    pub bottom_field_flag: Option<bool>,
    pub idr_pic_id: Option<u16>,
    pub pic_order_cnt_lsb: u16,
    pub delta_pic_order_cnt_bottom: i32,
    pub delta_pic_order_cnt: [i32; 2],
    pub redundant_pic_cnt: u8,
    pub direct_spatial_mv_pred_flag: Option<bool>,
    pub num_ref_idx_active_minus1: [Option<u8>; 2],
    pub ref_pic_list_modification: [Vec<ModificationOfPicNums>; 2],
    pub pred_weight_table: Option<PredWeightTable>,
    pub dec_ref_pic_marking: Option<DecRefPicMarking>,
    pub cabac_init_idc: Option<u8>,
    pub slice_qp_delta: i8,
    pub sp_for_switch_flag: Option<bool>,
    pub slice_qs_delta: Option<i8>,
    pub disable_deblocking_filter_idc: u8,
    pub slice_alpha_c0_offset_div2: i8,
    pub slice_beta_offset_div2: i8,
    pub slice_group_change_cycle: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModificationOfPicNums {
    Subtract { abs_diff_pic_num_minus1: u32 },
    Add { abs_diff_pic_num_minus1: u32 },
    LongTerm { long_term_pic_num: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PredWeightTable {
    pub luma_log2_weight_denom: u8,
    pub chroma_log2_weight_denom: u8,
    pub weights: [Vec<PredWeight>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PredWeight {
    pub luma: Option<Weight>,
    pub chroma: Option<[Weight; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weight {
    pub weight: i8,
    pub offset: i8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecRefPicMarking {
    Idr {
        no_output_of_prior_pics_flag: bool,
        long_term_reference_flag: bool,
    },
    SlidingWindow,
    Adaptive(Vec<MemoryManagementControlOperation>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryManagementControlOperation {
    ShortTermUnused {
        difference_of_pic_nums_minus1: u32,
    },
    LongTermUnused {
        long_term_pic_num: u32,
    },
    ShortTermToLongTerm {
        difference_of_pic_nums_minus1: u32,
        long_term_frame_idx: u32,
    },
    MaxLongTermFrameIdx {
        max_long_term_frame_idx_plus1: u32,
    },
    AllUnused,
    CurrentToLongTerm {
        long_term_frame_idx: u32,
    },
}

impl SliceHeader {
    pub fn slice_type(&self) -> SliceType {
        [
            SliceType::P,
            SliceType::B,
            SliceType::I,
            SliceType::Sp,
            SliceType::Si,
        ][usize::from(self.slice_type % 5)]
    }

    pub fn field_pic_flag(&self) -> bool {
        self.bottom_field_flag.is_some()
    }

    pub fn marks_all_unused(&self) -> bool {
        matches!(
            &self.dec_ref_pic_marking,
            Some(DecRefPicMarking::Adaptive(operations))
                if operations.contains(&MemoryManagementControlOperation::AllUnused)
        )
    }
}

pub(super) fn slice_header<'a>(
    rbsp: &mut Rbsp,
    nal_ref_idc: u8,
    nal_unit_type: u8,
    parameter_sets: impl FnOnce(u8) -> Result<(&'a PicParameterSet, &'a SeqParameterSet), Error>,
) -> Result<SliceHeader, Error> {
    let first_mb_in_slice = rbsp.ue()?;
    let slice_type = ue_to(rbsp, 9, "7.4.3: slice_type is over 9")? as u8;
    let pic_parameter_set_id = ue_to(rbsp, 255, "7.4.3: pic_parameter_set_id is over 255")? as u8;
    let (pps, sps) = parameter_sets(pic_parameter_set_id)?;
    let idr_pic_flag = nal_unit_type == 5;
    let (p, b, sp, si, intra) = match slice_type % 5 {
        0 => (true, false, false, false, false),
        1 => (false, true, false, false, false),
        2 => (false, false, false, false, true),
        3 => (false, false, true, false, false),
        _ => (false, false, false, true, true),
    };
    if idr_pic_flag && !intra {
        return Err(Error::Invalid(
            "7.4.3: a slice of an IDR picture that is not I or SI",
        ));
    }
    if sps.max_num_ref_frames == 0 && !intra {
        return Err(Error::Invalid(
            "7.4.3: a slice that is not I or SI with max_num_ref_frames of 0",
        ));
    }

    let colour_plane_id = if sps.separate_colour_plane_flag {
        let colour_plane_id = rbsp.u(2)? as u8;
        if colour_plane_id > 2 {
            return Err(Error::Invalid("7.4.3: colour_plane_id is 3"));
        }
        Some(colour_plane_id)
    } else {
        None
    };
    let frame_num = rbsp.u(u32::from(sps.log2_max_frame_num_minus4) + 4)? as u16;
    if idr_pic_flag && frame_num != 0 {
        return Err(Error::Invalid(
            "7.4.3: frame_num is not 0 in an IDR picture",
        ));
    }
    let bottom_field_flag = if !sps.frame_mbs_only_flag && rbsp.flag()? {
        Some(rbsp.flag()?)
    } else {
        None
    };
    let field_pic_flag = bottom_field_flag.is_some();
    let mbaff_frame_flag = sps.mb_adaptive_frame_field_flag && !field_pic_flag;
    let pic_size_in_mbs = u64::from(sps.pic_width_in_mbs())
        * u64::from(sps.frame_height_in_mbs() / (1 + u32::from(field_pic_flag)));
    if u64::from(first_mb_in_slice) * (1 + u64::from(mbaff_frame_flag)) >= pic_size_in_mbs {
        return Err(Error::Invalid(
            "7.4.3: first_mb_in_slice is not a macroblock of the picture",
        ));
    }
    let idr_pic_id = if idr_pic_flag {
        Some(ue_to(rbsp, 65535, "7.4.3: idr_pic_id is over 65535")? as u16)
    } else {
        None
    };

    let (mut pic_order_cnt_lsb, mut delta_pic_order_cnt_bottom) = (0, 0);
    let mut delta_pic_order_cnt = [0; 2];
    let bottom_too = pps.bottom_field_pic_order_in_frame_present_flag && !field_pic_flag;
    match sps.pic_order_cnt_type {
        PicOrderCntType::Type0 {
            log2_max_pic_order_cnt_lsb_minus4,
        } => {
            pic_order_cnt_lsb = rbsp.u(u32::from(log2_max_pic_order_cnt_lsb_minus4) + 4)? as u16;
            if bottom_too {
                delta_pic_order_cnt_bottom = rbsp.se()?;
            }
        }
        PicOrderCntType::Type1 {
            delta_pic_order_always_zero_flag: false,
            ..
        } => {
            delta_pic_order_cnt[0] = rbsp.se()?;
            if bottom_too {
                delta_pic_order_cnt[1] = rbsp.se()?;
            }
        }
        _ => {}
    }
    let redundant_pic_cnt = if pps.redundant_pic_cnt_present_flag {
        ue_to(rbsp, 127, "7.4.3: redundant_pic_cnt is over 127")? as u8
    } else {
        0
    };

    let direct_spatial_mv_pred_flag = if b { Some(rbsp.flag()?) } else { None };
    let mut num_ref_idx_active_minus1 = [None; 2];
    if p || sp || b {
        let num_ref_idx_active_override_flag = rbsp.flag()?;
        let defaults = [
            pps.num_ref_idx_l0_default_active_minus1,
            pps.num_ref_idx_l1_default_active_minus1,
        ];
        for x in 0..1 + usize::from(b) {
            let value = if num_ref_idx_active_override_flag {
                rbsp.ue()?
            } else {
                u32::from(defaults[x])
            };
            if value > if field_pic_flag { 31 } else { 15 } {
                return Err(Error::Invalid(
                    "7.4.3: num_ref_idx_active_minus1 is over 15 in a frame or 31 in a field",
                ));
            }
            num_ref_idx_active_minus1[x] = Some(value as u8);
        }
    }

    let max_pic_num = (1u32 << (sps.log2_max_frame_num_minus4 + 4)) << u32::from(field_pic_flag);
    let mut ref_pic_list_modification = [Vec::new(), Vec::new()];
    for (modifications, entries) in ref_pic_list_modification
        .iter_mut()
        .zip(num_ref_idx_active_minus1)
    {
        if let Some(num_ref_idx_active_minus1) = entries
            && rbsp.flag()?
        {
            *modifications =
                ref_pic_list_modification_of(rbsp, num_ref_idx_active_minus1, max_pic_num)?;
        }
    }
    let pred_weight_table =
        if pps.weighted_pred_flag && (p || sp) || pps.weighted_bipred_idc == 1 && b {
            Some(pred_weight_table(
                rbsp,
                sps.chroma_array_type() != 0,
                num_ref_idx_active_minus1,
            )?)
        } else {
            None
        };
    let dec_ref_pic_marking = if nal_ref_idc != 0 {
        Some(dec_ref_pic_marking(rbsp, idr_pic_flag, sps)?)
    } else {
        None
    };

    let cabac_init_idc = if pps.entropy_coding_mode_flag && !intra {
        Some(ue_to(rbsp, 2, "7.4.3: cabac_init_idc is over 2")? as u8)
    } else {
        None
    };
    let slice_qp_y = 26 + i32::from(pps.pic_init_qp_minus26);
    let slice_qp_delta = se_within(
        rbsp,
        -6 * i32::from(sps.bit_depth_luma_minus8) - slice_qp_y,
        51 - slice_qp_y,
        "7.4.3: SliceQPY is outside -QpBdOffsetY to 51",
    )?;
    let sp_for_switch_flag = if sp { Some(rbsp.flag()?) } else { None };
    let slice_qs_delta = if sp || si {
        let qs_y = 26 + i32::from(pps.pic_init_qs_minus26);
        Some(se_within(
            rbsp,
            -qs_y,
            51 - qs_y,
            "7.4.3: QSY is outside 0 to 51",
        )?)
    } else {
        None
    };
    let mut disable_deblocking_filter_idc = 0;
    let (mut slice_alpha_c0_offset_div2, mut slice_beta_offset_div2) = (0, 0);
    if pps.deblocking_filter_control_present_flag {
        disable_deblocking_filter_idc =
            ue_to(rbsp, 2, "7.4.3: disable_deblocking_filter_idc is over 2")? as u8;
        if disable_deblocking_filter_idc != 1 {
            slice_alpha_c0_offset_div2 = se_within(
                rbsp,
                -6,
                6,
                "7.4.3: slice_alpha_c0_offset_div2 is outside -6 to 6",
            )?;
            slice_beta_offset_div2 = se_within(
                rbsp,
                -6,
                6,
                "7.4.3: slice_beta_offset_div2 is outside -6 to 6",
            )?;
        }
    }
    let slice_group_change_cycle = match pps.slice_groups.as_ref().map(|groups| &groups.map) {
        Some(&SliceGroupMap::Changing {
            slice_group_change_rate_minus1,
            ..
        }) => {
            let pic_size_in_map_units = u64::from(sps.pic_width_in_mbs())
                * (u64::from(sps.pic_height_in_map_units_minus1) + 1);
            let slice_group_change_rate = u64::from(slice_group_change_rate_minus1) + 1;
            let bits = (0..)
                .find(|&bits| {
                    ((1u64 << bits) - 1) * slice_group_change_rate >= pic_size_in_map_units
                })
                .unwrap_or(0);
            let slice_group_change_cycle = rbsp.u(bits)?;
            if u64::from(slice_group_change_cycle)
                > pic_size_in_map_units.div_ceil(slice_group_change_rate)
            {
                return Err(Error::Invalid(
                    "7.4.3: slice_group_change_cycle is over Ceil( PicSizeInMapUnits ÷ SliceGroupChangeRate )",
                ));
            }
            Some(slice_group_change_cycle)
        }
        _ => None,
    };

    let header = SliceHeader {
        first_mb_in_slice,
        slice_type,
        pic_parameter_set_id,
        colour_plane_id,
        frame_num,
        bottom_field_flag,
        idr_pic_id,
        pic_order_cnt_lsb,
        delta_pic_order_cnt_bottom,
        delta_pic_order_cnt,
        redundant_pic_cnt,
        direct_spatial_mv_pred_flag,
        num_ref_idx_active_minus1,
        ref_pic_list_modification,
        pred_weight_table,
        dec_ref_pic_marking,
        cabac_init_idc,
        slice_qp_delta,
        sp_for_switch_flag,
        slice_qs_delta,
        disable_deblocking_filter_idc,
        slice_alpha_c0_offset_div2,
        slice_beta_offset_div2,
        slice_group_change_cycle,
    };
    if let PicOrderCntType::Type0 {
        log2_max_pic_order_cnt_lsb_minus4,
    } = sps.pic_order_cnt_type
        && header.marks_all_unused()
        && i64::from(delta_pic_order_cnt_bottom)
            < 1 - (1i64 << (log2_max_pic_order_cnt_lsb_minus4 + 4))
    {
        return Err(Error::Invalid(
            "7.4.3: delta_pic_order_cnt_bottom is under 1 - MaxPicOrderCntLsb in a picture with memory_management_control_operation 5",
        ));
    }
    Ok(header)
}

fn ref_pic_list_modification_of(
    rbsp: &mut Rbsp,
    num_ref_idx_active_minus1: u8,
    max_pic_num: u32,
) -> Result<Vec<ModificationOfPicNums>, Error> {
    let mut modifications = Vec::new();
    loop {
        let modification_of_pic_nums_idc = rbsp.ue()?;
        let modification = match modification_of_pic_nums_idc {
            0 | 1 => {
                let abs_diff_pic_num_minus1 = ue_to(
                    rbsp,
                    max_pic_num - 1,
                    "7.4.3.1: abs_diff_pic_num_minus1 is over MaxPicNum - 1",
                )?;
                if modification_of_pic_nums_idc == 0 {
                    ModificationOfPicNums::Subtract {
                        abs_diff_pic_num_minus1,
                    }
                } else {
                    ModificationOfPicNums::Add {
                        abs_diff_pic_num_minus1,
                    }
                }
            }
            2 => ModificationOfPicNums::LongTerm {
                long_term_pic_num: rbsp.ue()?,
            },
            3 if modifications.is_empty() => {
                return Err(Error::Invalid(
                    "7.4.3.1: the first modification_of_pic_nums_idc is 3",
                ));
            }
            3 => return Ok(modifications),
            _ => {
                return Err(Error::Invalid(
                    "7.4.3.1: modification_of_pic_nums_idc is over 3",
                ));
            }
        };
        if modifications.len() > usize::from(num_ref_idx_active_minus1) {
            return Err(Error::Invalid(
                "7.4.3.1: more modifications than num_ref_idx_active_minus1 + 1",
            ));
        }
        modifications.push(modification);
    }
}

fn pred_weight_table(
    rbsp: &mut Rbsp,
    chroma: bool,
    num_ref_idx_active_minus1: [Option<u8>; 2],
) -> Result<PredWeightTable, Error> {
    let luma_log2_weight_denom = ue_to(rbsp, 7, "7.4.3.2: luma_log2_weight_denom is over 7")? as u8;
    let chroma_log2_weight_denom = if chroma {
        ue_to(rbsp, 7, "7.4.3.2: chroma_log2_weight_denom is over 7")? as u8
    } else {
        0
    };
    let weight = |rbsp: &mut Rbsp| {
        let rule = "7.4.3.2: a weight or an offset is outside -128 to 127";
        Ok(Weight {
            weight: se_within(rbsp, -128, 127, rule)?,
            offset: se_within(rbsp, -128, 127, rule)?,
        })
    };
    let mut weights = [Vec::new(), Vec::new()];
    for (weights, entries) in weights.iter_mut().zip(num_ref_idx_active_minus1) {
        for _ in 0..entries.map_or(0, |minus1| u32::from(minus1) + 1) {
            let luma = if rbsp.flag()? {
                Some(weight(rbsp)?)
            } else {
                None
            };
            let chroma = if chroma && rbsp.flag()? {
                Some([weight(rbsp)?, weight(rbsp)?])
            } else {
                None
            };
            weights.push(PredWeight { luma, chroma });
        }
    }
    Ok(PredWeightTable {
        luma_log2_weight_denom,
        chroma_log2_weight_denom,
        weights,
    })
}

fn dec_ref_pic_marking(
    rbsp: &mut Rbsp,
    idr_pic_flag: bool,
    sps: &SeqParameterSet,
) -> Result<DecRefPicMarking, Error> {
    use MemoryManagementControlOperation as Operation;
    if idr_pic_flag {
        let no_output_of_prior_pics_flag = rbsp.flag()?;
        let long_term_reference_flag = rbsp.flag()?;
        if long_term_reference_flag && sps.max_num_ref_frames == 0 {
            return Err(Error::Invalid(
                "7.4.3.3: long_term_reference_flag is 1 with max_num_ref_frames of 0",
            ));
        }
        return Ok(DecRefPicMarking::Idr {
            no_output_of_prior_pics_flag,
            long_term_reference_flag,
        });
    }
    if !rbsp.flag()? {
        return Ok(DecRefPicMarking::SlidingWindow);
    }
    let mut operations = Vec::new();
    let mut seen = [0u32; 7];
    loop {
        let memory_management_control_operation = rbsp.ue()?;
        let operation = match memory_management_control_operation {
            0 => return Ok(DecRefPicMarking::Adaptive(operations)),
            1 => Operation::ShortTermUnused {
                difference_of_pic_nums_minus1: rbsp.ue()?,
            },
            2 => Operation::LongTermUnused {
                long_term_pic_num: rbsp.ue()?,
            },
            3 => Operation::ShortTermToLongTerm {
                difference_of_pic_nums_minus1: rbsp.ue()?,
                long_term_frame_idx: rbsp.ue()?,
            },
            4 => Operation::MaxLongTermFrameIdx {
                max_long_term_frame_idx_plus1: ue_to(
                    rbsp,
                    sps.max_num_ref_frames,
                    "7.4.3.3: max_long_term_frame_idx_plus1 is over max_num_ref_frames",
                )?,
            },
            5 => Operation::AllUnused,
            6 => Operation::CurrentToLongTerm {
                long_term_frame_idx: rbsp.ue()?,
            },
            _ => {
                return Err(Error::Invalid(
                    "7.4.3.3: memory_management_control_operation is over 6",
                ));
            }
        };
        let kind = memory_management_control_operation as usize;
        seen[kind] += 1;
        if kind >= 4 && seen[kind] > 1 {
            return Err(Error::Invalid(
                "7.4.3.3: memory_management_control_operation 4, 5 or 6 twice",
            ));
        }
        if seen[5] > 0 && seen[1] + seen[2] + seen[3] > 0 {
            return Err(Error::Invalid(
                "7.4.3.3: memory_management_control_operation 5 beside 1, 2 or 3",
            ));
        }
        if kind == 5 && seen[6] > 0 {
            return Err(Error::Invalid(
                "7.4.3.3: memory_management_control_operation 5 after 6",
            ));
        }
        if seen[1] + seen[2] + seen[3] > 64 {
            return Err(Error::Invalid(
                "7.4.3.3: more memory_management_control_operation of 1, 2 and 3 than 32 reference fields take",
            ));
        }
        operations.push(operation);
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::super::nal::nal_unit;
    use super::super::pps::pic_parameter_set_rbsp;
    use super::super::rbsp::Rbsp;
    use super::super::sps::seq_parameter_set_rbsp;
    use super::{
        DecRefPicMarking, MemoryManagementControlOperation, ModificationOfPicNums, PredWeight,
        PredWeightTable, SliceHeader, SliceType, Weight, slice_header,
    };
    use crate::Error;

    fn header(sps: &[u8], pps: &[u8], slice: &[u8]) -> Result<SliceHeader, Error> {
        let sps = seq_parameter_set_rbsp(&nal_unit(sps)?.rbsp)?;
        let pps = pic_parameter_set_rbsp(&nal_unit(pps)?.rbsp, |_| Some(&sps))?;
        let unit = nal_unit(&[slice, &[0x80]].concat())?;
        slice_header(
            &mut Rbsp::new(&unit.rbsp)?,
            unit.nal_ref_idc,
            unit.nal_unit_type,
            |_| Ok((&pps, &sps)),
        )
    }

    const MR9_BT_B: [&[u8]; 2] = [
        &[
            0x67, 0x4d, 0x40, 0x15, 0xd0, 0xa9, 0x0c, 0x38, 0x61, 0x1a, 0x01, 0xe3, 0x85, 0xa1,
            0x10,
        ],
        &[0x68, 0xf9, 0x60, 0x8a, 0x20],
    ];

    #[test]
    fn a_p_slice_and_a_b_slice() {
        let p = header(
            MR9_BT_B[0],
            MR9_BT_B[1],
            &[0x41, 0xe2, 0xf4, 0xaf, 0xff, 0xf0],
        );
        assert_eq!(
            p,
            Ok(SliceHeader {
                first_mb_in_slice: 0,
                slice_type: 0,
                pic_parameter_set_id: 0,
                colour_plane_id: None,
                frame_num: 1,
                bottom_field_flag: None,
                idr_pic_id: None,
                pic_order_cnt_lsb: 0,
                delta_pic_order_cnt_bottom: 0,
                delta_pic_order_cnt: [0, 0],
                redundant_pic_cnt: 0,
                direct_spatial_mv_pred_flag: None,
                num_ref_idx_active_minus1: [Some(0), None],
                ref_pic_list_modification: [Vec::new(), Vec::new()],
                pred_weight_table: None,
                dec_ref_pic_marking: Some(DecRefPicMarking::Adaptive(Vec::from([
                    MemoryManagementControlOperation::MaxLongTermFrameIdx {
                        max_long_term_frame_idx_plus1: 2
                    }
                ]))),
                cabac_init_idc: Some(0),
                slice_qp_delta: 0,
                sp_for_switch_flag: None,
                slice_qs_delta: None,
                disable_deblocking_filter_idc: 0,
                slice_alpha_c0_offset_div2: 0,
                slice_beta_offset_div2: 0,
                slice_group_change_cycle: None,
            })
        );
        let b = header(
            MR9_BT_B[0],
            MR9_BT_B[1],
            &[0x01, 0xa9, 0x0b, 0x52, 0x3f, 0xf1],
        )
        .unwrap();
        assert_eq!(b.slice_type(), SliceType::B);
        assert_eq!(b.frame_num, 2);
        assert_eq!(b.delta_pic_order_cnt, [-2, 0]);
        assert_eq!(b.direct_spatial_mv_pred_flag, Some(false));
        assert_eq!(b.num_ref_idx_active_minus1, [Some(1), Some(1)]);
        assert_eq!(b.dec_ref_pic_marking, None);
        assert_eq!(b.cabac_init_idc, Some(0));
        assert!(
            header(
                MR9_BT_B[0],
                MR9_BT_B[1],
                &[0x45, 0xe2, 0xf4, 0xaf, 0xff, 0xf0]
            )
            .is_err()
        );
    }

    #[test]
    fn weights() {
        let slice = header(
            &[0x27, 0x4d, 0x40, 0x14, 0xd9, 0x81, 0x60, 0x94, 0x40],
            &[0x28, 0xcf, 0x1b, 0x88],
            &[
                0x21, 0x9a, 0x21, 0x8f, 0x02, 0xd8, 0x1b, 0xe0, 0x2c, 0xc3, 0x80, 0x20, 0x00, 0xe4,
                0xcd, 0x72,
            ],
        )
        .unwrap();
        let weight = |weight, offset| Weight { weight, offset };
        assert_eq!(
            slice.pred_weight_table,
            Some(PredWeightTable {
                luma_log2_weight_denom: 5,
                chroma_log2_weight_denom: 6,
                weights: [
                    Vec::from([PredWeight {
                        luma: Some(weight(-45, -55)),
                        chroma: Some([weight(-89, 14), weight(64, 57)]),
                    }]),
                    Vec::new()
                ],
            })
        );
        assert_eq!(
            slice.dec_ref_pic_marking,
            Some(DecRefPicMarking::SlidingWindow)
        );
        assert_eq!(slice.slice_qp_delta, 0);
    }

    #[test]
    fn the_rarer_elements() {
        let field = header(
            &[
                0x67, 0x58, 0x60, 0x15, 0xd0, 0xa9, 0x10, 0xc1, 0x84, 0x28, 0x07, 0x8e, 0x17, 0x3c,
            ],
            &[0x68, 0xd9, 0x60, 0x8a, 0x20],
            &[0x41, 0xe3, 0xef, 0x91, 0xdb, 0x11],
        )
        .unwrap();
        assert_eq!(field.bottom_field_flag, Some(true));
        assert_eq!(field.num_ref_idx_active_minus1, [Some(2), None]);
        assert_eq!(
            field.ref_pic_list_modification[0],
            [ModificationOfPicNums::Subtract {
                abs_diff_pic_num_minus1: 0
            }]
        );

        let sp = header(
            &[0x67, 0x58, 0x20, 0x0a, 0xd1, 0xd2, 0x41, 0x62, 0x72],
            &[0x68, 0xce, 0x3c, 0x80],
            &[0x41, 0x93, 0x48, 0x9a, 0x42, 0x5d, 0x8b],
        )
        .unwrap();
        assert_eq!(sp.slice_type(), SliceType::Sp);
        assert!(sp.marks_all_unused());
        assert_eq!(sp.slice_qp_delta, 2);
        assert_eq!(sp.sp_for_switch_flag, Some(false));
        assert_eq!(sp.slice_qs_delta, Some(1));
        assert_eq!(sp.disable_deblocking_filter_idc, 1);

        let groups = header(
            &[0x67, 0x42, 0xa0, 0x0a, 0xd5, 0xd2, 0x28, 0x58, 0x9c, 0x80],
            &[0x68, 0x34, 0x45, 0x89, 0x24, 0x71],
            &[0x65, 0xb3, 0x04, 0x18, 0x3c, 0x07],
        )
        .unwrap();
        assert_eq!(groups.idr_pic_id, Some(0));
        assert_eq!(groups.slice_qp_delta, 6);
        assert_eq!(groups.slice_group_change_cycle, Some(1));
    }
}
