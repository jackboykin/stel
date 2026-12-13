use alloc::vec::Vec;

use super::super::Error;
use super::rbsp::Rbsp;
use super::tables_defs::LEVEL_LIMITS;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeqParameterSet {
    pub profile_idc: u8,
    pub constraint_set_flags: [bool; 6],
    pub level_idc: u8,
    pub seq_parameter_set_id: u8,
    pub chroma_format_idc: u8,
    pub separate_colour_plane_flag: bool,
    pub bit_depth_luma_minus8: u8,
    pub bit_depth_chroma_minus8: u8,
    pub qpprime_y_zero_transform_bypass_flag: bool,
    pub seq_scaling_matrix: Option<ScalingMatrix>,
    pub log2_max_frame_num_minus4: u8,
    pub pic_order_cnt_type: PicOrderCntType,
    pub max_num_ref_frames: u32,
    pub gaps_in_frame_num_value_allowed_flag: bool,
    pub pic_width_in_mbs_minus1: u32,
    pub pic_height_in_map_units_minus1: u32,
    pub frame_mbs_only_flag: bool,
    pub mb_adaptive_frame_field_flag: bool,
    pub direct_8x8_inference_flag: bool,
    pub frame_cropping: Option<FrameCropping>,
    pub vui_parameters: Option<VuiParameters>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScalingMatrix {
    pub lists_4x4: [ScalingList<16>; 6],
    pub lists_8x8: [ScalingList<64>; 6],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalingList<const N: usize> {
    FallBack,
    Default,
    Coded([u8; N]),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PicOrderCntType {
    Type0 {
        log2_max_pic_order_cnt_lsb_minus4: u8,
    },
    Type1 {
        delta_pic_order_always_zero_flag: bool,
        offset_for_non_ref_pic: i32,
        offset_for_top_to_bottom_field: i32,
        offset_for_ref_frame: Vec<i32>,
    },
    Type2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameCropping {
    pub frame_crop_left_offset: u32,
    pub frame_crop_right_offset: u32,
    pub frame_crop_top_offset: u32,
    pub frame_crop_bottom_offset: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VuiParameters {
    pub aspect_ratio_info: Option<AspectRatioInfo>,
    pub overscan_appropriate_flag: Option<bool>,
    pub video_signal_type: Option<VideoSignalType>,
    pub chroma_loc_info: Option<ChromaLocInfo>,
    pub timing_info: Option<TimingInfo>,
    pub nal_hrd_parameters: Option<HrdParameters>,
    pub vcl_hrd_parameters: Option<HrdParameters>,
    pub low_delay_hrd_flag: Option<bool>,
    pub pic_struct_present_flag: bool,
    pub bitstream_restriction: Option<BitstreamRestriction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AspectRatioInfo {
    pub aspect_ratio_idc: u8,
    pub sar: Option<(u16, u16)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoSignalType {
    pub video_format: u8,
    pub video_full_range_flag: bool,
    pub colour_description: Option<ColourDescription>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColourDescription {
    pub colour_primaries: u8,
    pub transfer_characteristics: u8,
    pub matrix_coefficients: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChromaLocInfo {
    pub chroma_sample_loc_type_top_field: u8,
    pub chroma_sample_loc_type_bottom_field: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimingInfo {
    pub num_units_in_tick: u32,
    pub time_scale: u32,
    pub fixed_frame_rate_flag: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BitstreamRestriction {
    pub motion_vectors_over_pic_boundaries_flag: bool,
    pub max_bytes_per_pic_denom: u8,
    pub max_bits_per_mb_denom: u8,
    pub log2_max_mv_length_horizontal: u8,
    pub log2_max_mv_length_vertical: u8,
    pub max_num_reorder_frames: u32,
    pub max_dec_frame_buffering: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct HrdDelayLengths {
    initial_cpb_removal: u8,
    cpb_removal: u8,
    dpb_output: u8,
    time_offset: u8,
}

impl HrdParameters {
    fn delay_lengths(&self) -> HrdDelayLengths {
        HrdDelayLengths {
            initial_cpb_removal: self.initial_cpb_removal_delay_length_minus1,
            cpb_removal: self.cpb_removal_delay_length_minus1,
            dpb_output: self.dpb_output_delay_length_minus1,
            time_offset: self.time_offset_length,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HrdParameters {
    pub bit_rate_scale: u8,
    pub cpb_size_scale: u8,
    pub cpbs: Vec<Cpb>,
    pub initial_cpb_removal_delay_length_minus1: u8,
    pub cpb_removal_delay_length_minus1: u8,
    pub dpb_output_delay_length_minus1: u8,
    pub time_offset_length: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cpb {
    pub bit_rate_value_minus1: u32,
    pub cpb_size_value_minus1: u32,
    pub cbr_flag: bool,
}

const EXTENDED_SAR: u8 = 255;

pub(super) fn ue_to(rbsp: &mut Rbsp, max: u32, rule: &'static str) -> Result<u32, Error> {
    let value = rbsp.ue()?;
    if value > max {
        return Err(Error::Invalid(rule));
    }
    Ok(value)
}

pub fn seq_parameter_set_rbsp(data: &[u8]) -> Result<SeqParameterSet, Error> {
    let mut rbsp = Rbsp::new(data)?;
    let sps = seq_parameter_set_data(&mut rbsp)?;
    rbsp.rbsp_trailing_bits()?;
    Ok(sps)
}

fn seq_parameter_set_data(rbsp: &mut Rbsp) -> Result<SeqParameterSet, Error> {
    let profile_idc = rbsp.u(8)? as u8;
    let mut constraint_set_flags = [false; 6];
    for flag in &mut constraint_set_flags {
        *flag = rbsp.flag()?;
    }
    if profile_idc == 44 && !constraint_set_flags[3] {
        return Err(Error::Invalid(
            "7.4.2.1.1: constraint_set3_flag is 0 with profile_idc 44",
        ));
    }
    rbsp.u(2)?;
    let level_idc = rbsp.u(8)? as u8;
    let seq_parameter_set_id = ue_to(rbsp, 31, "7.4.2.1.1: seq_parameter_set_id is over 31")? as u8;

    let mut chroma_format_idc = 1;
    let mut separate_colour_plane_flag = false;
    let mut bit_depth_luma_minus8 = 0;
    let mut bit_depth_chroma_minus8 = 0;
    let mut qpprime_y_zero_transform_bypass_flag = false;
    let mut seq_scaling_matrix = None;
    if matches!(
        profile_idc,
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135
    ) {
        chroma_format_idc = ue_to(rbsp, 3, "7.4.2.1.1: chroma_format_idc is over 3")? as u8;
        if chroma_format_idc == 3 {
            separate_colour_plane_flag = rbsp.flag()?;
        }
        bit_depth_luma_minus8 = ue_to(rbsp, 6, "7.4.2.1.1: bit_depth_luma_minus8 is over 6")? as u8;
        bit_depth_chroma_minus8 =
            ue_to(rbsp, 6, "7.4.2.1.1: bit_depth_chroma_minus8 is over 6")? as u8;
        qpprime_y_zero_transform_bypass_flag = rbsp.flag()?;
        if rbsp.flag()? {
            seq_scaling_matrix = Some(scaling_matrix(
                rbsp,
                if chroma_format_idc != 3 { 8 } else { 12 },
            )?);
        }
    }

    let log2_max_frame_num_minus4 =
        ue_to(rbsp, 12, "7.4.2.1.1: log2_max_frame_num_minus4 is over 12")? as u8;
    let pic_order_cnt_type = match rbsp.ue()? {
        0 => PicOrderCntType::Type0 {
            log2_max_pic_order_cnt_lsb_minus4: ue_to(
                rbsp,
                12,
                "7.4.2.1.1: log2_max_pic_order_cnt_lsb_minus4 is over 12",
            )? as u8,
        },
        1 => {
            let delta_pic_order_always_zero_flag = rbsp.flag()?;
            let offset_for_non_ref_pic = rbsp.se()?;
            let offset_for_top_to_bottom_field = rbsp.se()?;
            let num_ref_frames_in_pic_order_cnt_cycle = ue_to(
                rbsp,
                255,
                "7.4.2.1.1: num_ref_frames_in_pic_order_cnt_cycle is over 255",
            )?;
            let offset_for_ref_frame = (0..num_ref_frames_in_pic_order_cnt_cycle)
                .map(|_| rbsp.se())
                .collect::<Result<_, _>>()?;
            PicOrderCntType::Type1 {
                delta_pic_order_always_zero_flag,
                offset_for_non_ref_pic,
                offset_for_top_to_bottom_field,
                offset_for_ref_frame,
            }
        }
        2 => PicOrderCntType::Type2,
        _ => return Err(Error::Invalid("7.4.2.1.1: pic_order_cnt_type is over 2")),
    };
    let max_num_ref_frames = rbsp.ue()?;
    let gaps_in_frame_num_value_allowed_flag = rbsp.flag()?;
    let pic_width_in_mbs_minus1 = rbsp.ue()?;
    let pic_height_in_map_units_minus1 = rbsp.ue()?;
    let frame_mbs_only_flag = rbsp.flag()?;
    let mb_adaptive_frame_field_flag = !frame_mbs_only_flag && rbsp.flag()?;
    let direct_8x8_inference_flag = rbsp.flag()?;
    if !frame_mbs_only_flag && !direct_8x8_inference_flag {
        return Err(Error::Invalid(
            "7.4.2.1.1: direct_8x8_inference_flag is 0 with frame_mbs_only_flag 0",
        ));
    }

    let mut sps = SeqParameterSet {
        profile_idc,
        constraint_set_flags,
        level_idc,
        seq_parameter_set_id,
        chroma_format_idc,
        separate_colour_plane_flag,
        bit_depth_luma_minus8,
        bit_depth_chroma_minus8,
        qpprime_y_zero_transform_bypass_flag,
        seq_scaling_matrix,
        log2_max_frame_num_minus4,
        pic_order_cnt_type,
        max_num_ref_frames,
        gaps_in_frame_num_value_allowed_flag,
        pic_width_in_mbs_minus1,
        pic_height_in_map_units_minus1,
        frame_mbs_only_flag,
        mb_adaptive_frame_field_flag,
        direct_8x8_inference_flag,
        frame_cropping: None,
        vui_parameters: None,
    };
    if rbsp.flag()? {
        let cropping = FrameCropping {
            frame_crop_left_offset: rbsp.ue()?,
            frame_crop_right_offset: rbsp.ue()?,
            frame_crop_top_offset: rbsp.ue()?,
            frame_crop_bottom_offset: rbsp.ue()?,
        };
        let (crop_unit_x, crop_unit_y) = sps.crop_unit();
        let across = u64::from(sps.pic_width_in_mbs()) * 16 / u64::from(crop_unit_x);
        let down = u64::from(sps.frame_height_in_mbs()) * 16 / u64::from(crop_unit_y);
        if u64::from(cropping.frame_crop_left_offset) + u64::from(cropping.frame_crop_right_offset)
            >= across
            || u64::from(cropping.frame_crop_top_offset)
                + u64::from(cropping.frame_crop_bottom_offset)
                >= down
        {
            return Err(Error::Invalid(
                "7.4.2.1.1: the frame cropping offsets leave no sample",
            ));
        }
        sps.frame_cropping = Some(cropping);
    }
    if rbsp.flag()? {
        sps.vui_parameters = Some(vui_parameters(rbsp)?);
    }

    let &[_, _, max_fs, ..] = sps
        .level_limits()
        .ok_or(Error::Invalid("A.3: level_idc names no level of Table A-1"))?;
    let width = u64::from(sps.pic_width_in_mbs());
    let height = u64::from(sps.frame_height_in_mbs());
    let max_fs = u64::from(max_fs);
    if width * height > max_fs || width * width > max_fs * 8 || height * height > max_fs * 8 {
        return Err(Error::Invalid(
            "A.3: the frame is larger than the level's MaxFS allows",
        ));
    }
    let max_dpb_frames = sps.max_dpb_frames();
    if sps.max_num_ref_frames > max_dpb_frames {
        return Err(Error::Invalid(
            "7.4.2.1.1: max_num_ref_frames is over MaxDpbFrames",
        ));
    }
    if let Some(restriction) = sps
        .vui_parameters
        .as_ref()
        .and_then(|vui| vui.bitstream_restriction.as_ref())
    {
        if restriction.max_dec_frame_buffering > max_dpb_frames {
            return Err(Error::Invalid(
                "A.3: max_dec_frame_buffering is over MaxDpbFrames",
            ));
        }
        if restriction.max_dec_frame_buffering < sps.max_num_ref_frames {
            return Err(Error::Invalid(
                "E.2.1: max_dec_frame_buffering is under max_num_ref_frames",
            ));
        }
    }
    Ok(sps)
}

impl SeqParameterSet {
    fn level_limits(&self) -> Option<&'static [u32; 9]> {
        // Level 1b is coded as level_idc 11 with constraint_set3_flag in profiles 66, 77 and 88.
        let level = match (self.profile_idc, self.level_idc) {
            (66 | 77 | 88, 11) if self.constraint_set_flags[3] => 9,
            (66 | 77 | 88, 9) => return None,
            (_, level_idc) => u32::from(level_idc),
        };
        LEVEL_LIMITS.iter().find(|limits| limits[0] == level)
    }

    pub fn cropped_size(&self) -> (u32, u32) {
        let (crop_unit_x, crop_unit_y) = self.crop_unit();
        let crop = self.frame_cropping.unwrap_or(FrameCropping {
            frame_crop_left_offset: 0,
            frame_crop_right_offset: 0,
            frame_crop_top_offset: 0,
            frame_crop_bottom_offset: 0,
        });
        let across = crop
            .frame_crop_left_offset
            .saturating_add(crop.frame_crop_right_offset);
        let down = crop
            .frame_crop_top_offset
            .saturating_add(crop.frame_crop_bottom_offset);
        (
            (self.pic_width_in_mbs().saturating_mul(16))
                .saturating_sub(crop_unit_x.saturating_mul(across)),
            (self.frame_height_in_mbs().saturating_mul(16))
                .saturating_sub(crop_unit_y.saturating_mul(down)),
        )
    }

    pub fn max_dec_frame_buffering(&self) -> u32 {
        let restriction = self
            .vui_parameters
            .as_ref()
            .and_then(|vui| vui.bitstream_restriction.as_ref());
        match restriction {
            Some(restriction) => restriction.max_dec_frame_buffering,
            None if matches!(self.profile_idc, 44 | 86 | 100 | 110 | 122 | 244)
                && self.constraint_set_flags[3] =>
            {
                0
            }
            None => self.max_dpb_frames(),
        }
    }

    pub fn max_dpb_frames(&self) -> u32 {
        let frame = u64::from(self.pic_width_in_mbs()) * u64::from(self.frame_height_in_mbs());
        let max_dpb_mbs = self.level_limits().map_or(0, |limits| limits[3]);
        (u64::from(max_dpb_mbs) / frame).min(16) as u32
    }

    pub fn chroma_array_type(&self) -> u8 {
        if self.separate_colour_plane_flag {
            0
        } else {
            self.chroma_format_idc
        }
    }

    pub fn sub_width_height_c(&self) -> Option<(u32, u32)> {
        match self.chroma_array_type() {
            1 => Some((2, 2)),
            2 => Some((2, 1)),
            3 => Some((1, 1)),
            _ => None,
        }
    }

    pub fn pic_width_in_mbs(&self) -> u32 {
        self.pic_width_in_mbs_minus1.saturating_add(1)
    }

    pub fn frame_height_in_mbs(&self) -> u32 {
        (2 - u32::from(self.frame_mbs_only_flag))
            .saturating_mul(self.pic_height_in_map_units_minus1.saturating_add(1))
    }

    pub fn crop_unit(&self) -> (u32, u32) {
        let (sub_width_c, sub_height_c) = self.sub_width_height_c().unwrap_or((1, 1));
        (
            sub_width_c,
            sub_height_c * (2 - u32::from(self.frame_mbs_only_flag)),
        )
    }
}

pub(super) fn scaling_matrix(rbsp: &mut Rbsp, count: usize) -> Result<ScalingMatrix, Error> {
    let mut matrix = ScalingMatrix {
        lists_4x4: [ScalingList::FallBack; 6],
        lists_8x8: [ScalingList::FallBack; 6],
    };
    for i in 0..count {
        if rbsp.flag()? {
            if i < 6 {
                matrix.lists_4x4[i] = scaling_list(rbsp)?;
            } else {
                matrix.lists_8x8[i - 6] = scaling_list(rbsp)?;
            }
        }
    }
    Ok(matrix)
}

fn scaling_list<const N: usize>(rbsp: &mut Rbsp) -> Result<ScalingList<N>, Error> {
    let mut list = [0; N];
    let mut last_scale = 8;
    let mut next_scale = 8;
    for (j, scale) in list.iter_mut().enumerate() {
        if next_scale != 0 {
            let delta_scale = rbsp.se()?;
            if !(-128..=127).contains(&delta_scale) {
                return Err(Error::Invalid(
                    "7.4.2.1.1.1: delta_scale is outside -128 to 127",
                ));
            }
            next_scale = (last_scale + delta_scale + 256) % 256;
            if j == 0 && next_scale == 0 {
                return Ok(ScalingList::Default);
            }
        }
        *scale = if next_scale == 0 {
            last_scale
        } else {
            next_scale
        } as u8;
        last_scale = i32::from(*scale);
    }
    Ok(ScalingList::Coded(list))
}

fn vui_parameters(rbsp: &mut Rbsp) -> Result<VuiParameters, Error> {
    let aspect_ratio_info = if rbsp.flag()? {
        let aspect_ratio_idc = rbsp.u(8)? as u8;
        let sar = if aspect_ratio_idc == EXTENDED_SAR {
            let (sar_width, sar_height) = (rbsp.u(16)? as u16, rbsp.u(16)? as u16);
            if sar_width != 0 && sar_height != 0 && gcd(sar_width, sar_height) != 1 {
                return Err(Error::Invalid(
                    "E.2.1: sar_width and sar_height are neither relatively prime nor 0",
                ));
            }
            Some((sar_width, sar_height))
        } else {
            None
        };
        Some(AspectRatioInfo {
            aspect_ratio_idc,
            sar,
        })
    } else {
        None
    };
    let overscan_appropriate_flag = if rbsp.flag()? {
        Some(rbsp.flag()?)
    } else {
        None
    };
    let video_signal_type = if rbsp.flag()? {
        Some(VideoSignalType {
            video_format: rbsp.u(3)? as u8,
            video_full_range_flag: rbsp.flag()?,
            colour_description: if rbsp.flag()? {
                Some(ColourDescription {
                    colour_primaries: rbsp.u(8)? as u8,
                    transfer_characteristics: rbsp.u(8)? as u8,
                    matrix_coefficients: rbsp.u(8)? as u8,
                })
            } else {
                None
            },
        })
    } else {
        None
    };
    let chroma_loc_info = if rbsp.flag()? {
        let rule = "E.2.1: chroma_sample_loc_type is over 5";
        Some(ChromaLocInfo {
            chroma_sample_loc_type_top_field: ue_to(rbsp, 5, rule)? as u8,
            chroma_sample_loc_type_bottom_field: ue_to(rbsp, 5, rule)? as u8,
        })
    } else {
        None
    };
    let timing_info = if rbsp.flag()? {
        let (num_units_in_tick, time_scale) = (rbsp.u(32)?, rbsp.u(32)?);
        if num_units_in_tick == 0 || time_scale == 0 {
            return Err(Error::Invalid(
                "E.2.1: num_units_in_tick or time_scale is 0",
            ));
        }
        Some(TimingInfo {
            num_units_in_tick,
            time_scale,
            fixed_frame_rate_flag: rbsp.flag()?,
        })
    } else {
        None
    };
    let nal_hrd_parameters = if rbsp.flag()? {
        Some(hrd_parameters(rbsp)?)
    } else {
        None
    };
    let vcl_hrd_parameters = if rbsp.flag()? {
        Some(hrd_parameters(rbsp)?)
    } else {
        None
    };
    if let (Some(nal), Some(vcl)) = (&nal_hrd_parameters, &vcl_hrd_parameters)
        && nal.delay_lengths() != vcl.delay_lengths()
    {
        return Err(Error::Invalid(
            "E.2.2: the two hrd_parameters differ in a length",
        ));
    }
    let low_delay_hrd_flag = if nal_hrd_parameters.is_some() || vcl_hrd_parameters.is_some() {
        let low_delay_hrd_flag = rbsp.flag()?;
        if low_delay_hrd_flag {
            if timing_info.is_some_and(|timing| timing.fixed_frame_rate_flag) {
                return Err(Error::Invalid(
                    "E.2.1: low_delay_hrd_flag is 1 with fixed_frame_rate_flag 1",
                ));
            }
            let more_than_one =
                |hrd: &Option<HrdParameters>| hrd.as_ref().is_some_and(|hrd| hrd.cpbs.len() > 1);
            if more_than_one(&nal_hrd_parameters) || more_than_one(&vcl_hrd_parameters) {
                return Err(Error::Invalid(
                    "E.2.2: cpb_cnt_minus1 is not 0 with low_delay_hrd_flag 1",
                ));
            }
        }
        Some(low_delay_hrd_flag)
    } else {
        None
    };
    let pic_struct_present_flag = rbsp.flag()?;
    let bitstream_restriction = if rbsp.flag()? {
        let motion_vectors_over_pic_boundaries_flag = rbsp.flag()?;
        let max_bytes_per_pic_denom =
            ue_to(rbsp, 16, "E.2.1: max_bytes_per_pic_denom is over 16")? as u8;
        let max_bits_per_mb_denom =
            ue_to(rbsp, 16, "E.2.1: max_bits_per_mb_denom is over 16")? as u8;
        let log2_max_mv_length_horizontal =
            ue_to(rbsp, 15, "E.2.1: log2_max_mv_length_horizontal is over 15")? as u8;
        let log2_max_mv_length_vertical =
            ue_to(rbsp, 15, "E.2.1: log2_max_mv_length_vertical is over 15")? as u8;
        let max_num_reorder_frames = rbsp.ue()?;
        let max_dec_frame_buffering = rbsp.ue()?;
        if max_num_reorder_frames > max_dec_frame_buffering {
            return Err(Error::Invalid(
                "E.2.1: max_num_reorder_frames is over max_dec_frame_buffering",
            ));
        }
        Some(BitstreamRestriction {
            motion_vectors_over_pic_boundaries_flag,
            max_bytes_per_pic_denom,
            max_bits_per_mb_denom,
            log2_max_mv_length_horizontal,
            log2_max_mv_length_vertical,
            max_num_reorder_frames,
            max_dec_frame_buffering,
        })
    } else {
        None
    };
    Ok(VuiParameters {
        aspect_ratio_info,
        overscan_appropriate_flag,
        video_signal_type,
        chroma_loc_info,
        timing_info,
        nal_hrd_parameters,
        vcl_hrd_parameters,
        low_delay_hrd_flag,
        pic_struct_present_flag,
        bitstream_restriction,
    })
}

fn gcd(a: u16, b: u16) -> u16 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn hrd_parameters(rbsp: &mut Rbsp) -> Result<HrdParameters, Error> {
    let cpb_cnt_minus1 = ue_to(rbsp, 31, "E.2.2: cpb_cnt_minus1 is over 31")?;
    let bit_rate_scale = rbsp.u(4)? as u8;
    let cpb_size_scale = rbsp.u(4)? as u8;
    let mut cpbs: Vec<Cpb> = Vec::new();
    for _ in 0..=cpb_cnt_minus1 {
        let cpb = Cpb {
            bit_rate_value_minus1: rbsp.ue()?,
            cpb_size_value_minus1: rbsp.ue()?,
            cbr_flag: rbsp.flag()?,
        };
        if let Some(before) = cpbs.last() {
            if cpb.bit_rate_value_minus1 <= before.bit_rate_value_minus1 {
                return Err(Error::Invalid(
                    "E.2.2: bit_rate_value_minus1 does not rise with SchedSelIdx",
                ));
            }
            if cpb.cpb_size_value_minus1 > before.cpb_size_value_minus1 {
                return Err(Error::Invalid(
                    "E.2.2: cpb_size_value_minus1 rises with SchedSelIdx",
                ));
            }
        }
        cpbs.push(cpb);
    }
    Ok(HrdParameters {
        bit_rate_scale,
        cpb_size_scale,
        cpbs,
        initial_cpb_removal_delay_length_minus1: rbsp.u(5)? as u8,
        cpb_removal_delay_length_minus1: rbsp.u(5)? as u8,
        dpb_output_delay_length_minus1: rbsp.u(5)? as u8,
        time_offset_length: rbsp.u(5)? as u8,
    })
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::super::nal_unit;
    use super::{
        Cpb, PicOrderCntType, ScalingList, SeqParameterSet, TimingInfo, seq_parameter_set_rbsp,
    };

    fn parse(nal: &[u8]) -> SeqParameterSet {
        seq_parameter_set_rbsp(&nal_unit(nal).unwrap().rbsp).unwrap()
    }

    #[test]
    fn a_main_profile_set() {
        assert_eq!(
            parse(&[0x67, 0x4d, 0x40, 0x15, 0x8d, 0x94, 0xc1, 0x62, 0x62]),
            SeqParameterSet {
                profile_idc: 77,
                constraint_set_flags: [false, true, false, false, false, false],
                level_idc: 21,
                seq_parameter_set_id: 0,
                chroma_format_idc: 1,
                separate_colour_plane_flag: false,
                bit_depth_luma_minus8: 0,
                bit_depth_chroma_minus8: 0,
                qpprime_y_zero_transform_bypass_flag: false,
                seq_scaling_matrix: None,
                log2_max_frame_num_minus4: 12,
                pic_order_cnt_type: PicOrderCntType::Type0 {
                    log2_max_pic_order_cnt_lsb_minus4: 4
                },
                max_num_ref_frames: 5,
                gaps_in_frame_num_value_allowed_flag: false,
                pic_width_in_mbs_minus1: 10,
                pic_height_in_map_units_minus1: 8,
                frame_mbs_only_flag: true,
                mb_adaptive_frame_field_flag: false,
                direct_8x8_inference_flag: false,
                frame_cropping: None,
                vui_parameters: None,
            }
        );
    }

    #[test]
    fn usability_information() {
        let sps = parse(&[
            0x27, 0x42, 0xe0, 0x15, 0x8d, 0x8d, 0x61, 0x62, 0x74, 0x20, 0x00, 0x00, 0x7d, 0x20,
            0x00, 0x1d, 0x4c, 0x1c, 0x00, 0x00, 0x03, 0x02, 0x49, 0xf0, 0x00, 0x00, 0x49, 0x3e,
            0x03, 0xef, 0x70, 0x60, 0x00, 0x00, 0x3d, 0x09, 0x00, 0x00, 0x1e, 0x84, 0x81, 0xf7,
            0xb8, 0x1f, 0x18, 0x32, 0x58,
        ]);
        let vui = sps.vui_parameters.unwrap();
        assert_eq!(
            vui.timing_info,
            Some(TimingInfo {
                num_units_in_tick: 1001,
                time_scale: 60000,
                fixed_frame_rate_flag: true
            })
        );
        let nal = vui.nal_hrd_parameters.unwrap();
        let vcl = vui.vcl_hrd_parameters.unwrap();
        assert_eq!(
            (nal.cpbs, vcl.cpbs),
            (
                Vec::from([Cpb {
                    bit_rate_value_minus1: 74999,
                    cpb_size_value_minus1: 299_999,
                    cbr_flag: false
                }]),
                Vec::from([Cpb {
                    bit_rate_value_minus1: 62499,
                    cpb_size_value_minus1: 249_999,
                    cbr_flag: false
                }])
            )
        );
        assert_eq!(
            (
                nal.initial_cpb_removal_delay_length_minus1,
                nal.cpb_removal_delay_length_minus1
            ),
            (15, 23)
        );
        assert_eq!(vui.low_delay_hrd_flag, Some(false));
        assert!(vui.pic_struct_present_flag);
        let restriction = vui.bitstream_restriction.unwrap();
        assert_eq!(
            (
                restriction.max_num_reorder_frames,
                restriction.max_dec_frame_buffering
            ),
            (0, 4)
        );
    }

    #[test]
    fn scaling_lists_as_coded() {
        let sps = parse(&[
            0x67, 0x64, 0x00, 0x15, 0xad, 0x94, 0x64, 0x76, 0x3b, 0x8a, 0xc4, 0x44, 0x4a, 0x39,
            0x8e, 0x68, 0x20, 0xd2, 0x14, 0x54, 0x64, 0x69, 0x46, 0x47, 0x26, 0x3b, 0x8a, 0x4c,
            0x44, 0x55, 0x08, 0x8a, 0xcd, 0xcd, 0x9a, 0x6a, 0x14, 0xc4, 0x24, 0x29, 0xb6, 0x64,
            0x88, 0xcd, 0x42, 0x22, 0x93, 0x37, 0x32, 0x66, 0x88, 0x94, 0x44, 0xcd, 0x1b, 0x9b,
            0xc5, 0x7c, 0x9f, 0x93, 0xf9, 0xbf, 0x27, 0xc9, 0xe4, 0xe4, 0xcd, 0x25, 0x1a, 0x46,
            0x89, 0xc9, 0xeb, 0xe4, 0xfd, 0x7f, 0x27, 0xeb, 0xe4, 0xf5, 0xc9, 0xa9, 0x0b, 0x6c,
            0x16, 0x09, 0x44,
        ]);
        assert_eq!(sps.profile_idc, 100);
        assert_eq!(sps.pic_width_in_mbs() * sps.frame_height_in_mbs(), 396);
        assert_eq!(sps.max_dpb_frames(), 12);
        let matrix = sps.seq_scaling_matrix.unwrap();
        assert_eq!(
            matrix.lists_4x4[0],
            ScalingList::Coded([
                6, 12, 12, 19, 19, 19, 26, 26, 26, 26, 31, 31, 31, 35, 35, 39
            ])
        );
        assert!(
            matrix
                .lists_4x4
                .iter()
                .all(|list| matches!(list, ScalingList::Coded(_)))
        );
        assert!(matches!(
            matrix.lists_8x8[..2],
            [ScalingList::Coded(_), ScalingList::Coded(_)]
        ));
        assert_eq!(matrix.lists_8x8[2..], [ScalingList::FallBack; 4]);
    }

    #[test]
    fn what_a_set_may_not_say() {
        let set = [0x67, 0x4d, 0x40, 0x15, 0x8d, 0x94, 0xc1, 0x62, 0x62];
        let broken = |at: usize, byte: u8| {
            let mut set = set;
            set[at] = byte;
            seq_parameter_set_rbsp(&set[1..])
        };
        assert!(broken(8, 0x62).is_ok());
        assert!(broken(1, 44).is_err());
        assert!(broken(8, 0x64).is_err());
        assert!(broken(3, 10).is_err());
        assert!(broken(3, 11).is_ok());
        assert!(broken(3, 9).is_err());
        assert!(seq_parameter_set_rbsp(&[0x4d, 0x40, 0x15, 0x04, 0x20, 0x80]).is_err());
    }
}
