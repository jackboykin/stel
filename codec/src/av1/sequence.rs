//! 5.5: the sequence header.

use alloc::vec::Vec;

use super::super::Error;
use super::super::bits::Bits;

const SELECT_SCREEN_CONTENT_TOOLS: u8 = 2;
const SELECT_INTEGER_MV: u8 = 2;
const CP_BT_709: u8 = 1;
const CP_UNSPECIFIED: u8 = 2;
const TC_UNSPECIFIED: u8 = 2;
const TC_SRGB: u8 = 13;
const MC_IDENTITY: u8 = 0;
const MC_UNSPECIFIED: u8 = 2;
const CSP_UNKNOWN: u8 = 0;

/// What follows a flag that says it is present is `Some`, and the flag is
/// not kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SequenceHeader {
    pub seq_profile: u8,
    pub still_picture: bool,
    pub reduced_still_picture_header: bool,
    pub timing_info: Option<TimingInfo>,
    pub decoder_model_info: Option<DecoderModelInfo>,
    pub initial_display_delay_present_flag: bool,
    /// `operating_points_cnt_minus_1 + 1` of them.
    pub operating_points: Vec<OperatingPoint>,
    pub frame_width_bits_minus_1: u8,
    pub frame_height_bits_minus_1: u8,
    pub max_frame_width_minus_1: u32,
    pub max_frame_height_minus_1: u32,
    pub frame_id_numbers: Option<FrameIdNumbers>,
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
    pub seq_force_screen_content_tools: u8,
    pub seq_force_integer_mv: u8,
    /// `OrderHintBits`.
    pub order_hint_bits: u8,
    pub enable_superres: bool,
    pub enable_cdef: bool,
    pub enable_restoration: bool,
    pub color_config: ColorConfig,
    pub film_grain_params_present: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatingPoint {
    pub operating_point_idc: u16,
    pub seq_level_idx: u8,
    pub seq_tier: bool,
    pub operating_parameters_info: Option<OperatingParametersInfo>,
    pub initial_display_delay_minus_1: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameIdNumbers {
    pub delta_frame_id_length_minus_2: u8,
    pub additional_frame_id_length_minus_1: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorConfig {
    /// `BitDepth`.
    pub bit_depth: u8,
    pub mono_chrome: bool,
    pub color_description_present_flag: bool,
    pub color_primaries: u8,
    pub transfer_characteristics: u8,
    pub matrix_coefficients: u8,
    pub color_range: bool,
    pub subsampling_x: bool,
    pub subsampling_y: bool,
    pub chroma_sample_position: u8,
    pub separate_uv_delta_q: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimingInfo {
    pub num_units_in_display_tick: u32,
    pub time_scale: u32,
    /// Present with `equal_picture_interval`.
    pub num_ticks_per_picture_minus_1: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecoderModelInfo {
    pub buffer_delay_length_minus_1: u8,
    pub num_units_in_decoding_tick: u32,
    pub buffer_removal_time_length_minus_1: u8,
    pub frame_presentation_time_length_minus_1: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatingParametersInfo {
    pub decoder_buffer_delay: u32,
    pub encoder_buffer_delay: u32,
    pub low_delay_mode_flag: bool,
}

/// 5.5.1
pub(super) fn sequence_header_obu(bits: &mut Bits) -> Result<SequenceHeader, Error> {
    let seq_profile = bits.f(3)? as u8;
    if seq_profile > 2 {
        return Err(Error::Invalid("6.4.1: seq_profile is greater than 2"));
    }
    let still_picture = bits.flag()?;
    let reduced_still_picture_header = bits.flag()?;
    if reduced_still_picture_header && !still_picture {
        return Err(Error::Invalid(
            "6.4.1: reduced_still_picture_header is 1 where still_picture is 0",
        ));
    }

    let mut timing = None;
    let mut decoder_model_info = None;
    let mut initial_display_delay_present_flag = false;
    let mut operating_points = Vec::new();
    if reduced_still_picture_header {
        operating_points.push(OperatingPoint {
            operating_point_idc: 0,
            seq_level_idx: bits.f(5)? as u8,
            seq_tier: false,
            operating_parameters_info: None,
            initial_display_delay_minus_1: None,
        });
    } else {
        if bits.flag()? {
            timing = Some(timing_info(bits)?);
            if bits.flag()? {
                decoder_model_info = Some(self::decoder_model_info(bits)?);
            }
        }
        initial_display_delay_present_flag = bits.flag()?;
        let operating_points_cnt_minus_1 = bits.f(5)?;
        for _ in 0..=operating_points_cnt_minus_1 {
            let operating_point_idc = bits.f(12)? as u16;
            if operating_points
                .iter()
                .any(|earlier: &OperatingPoint| earlier.operating_point_idc == operating_point_idc)
            {
                return Err(Error::Invalid(
                    "6.4.1: two operating points have one operating_point_idc",
                ));
            }
            let seq_level_idx = bits.f(5)? as u8;
            let seq_tier = seq_level_idx > 7 && bits.flag()?;
            let operating_parameters_info = match &decoder_model_info {
                Some(model) if bits.flag()? => Some(self::operating_parameters_info(bits, model)?),
                _ => None,
            };
            let initial_display_delay_minus_1 =
                if initial_display_delay_present_flag && bits.flag()? {
                    Some(bits.f(4)? as u8)
                } else {
                    None
                };
            operating_points.push(OperatingPoint {
                operating_point_idc,
                seq_level_idx,
                seq_tier,
                operating_parameters_info,
                initial_display_delay_minus_1,
            });
        }
    }

    let frame_width_bits_minus_1 = bits.f(4)? as u8;
    let frame_height_bits_minus_1 = bits.f(4)? as u8;
    let max_frame_width_minus_1 = bits.f(u32::from(frame_width_bits_minus_1) + 1)?;
    let max_frame_height_minus_1 = bits.f(u32::from(frame_height_bits_minus_1) + 1)?;
    let frame_id_numbers = if !reduced_still_picture_header && bits.flag()? {
        Some(FrameIdNumbers {
            delta_frame_id_length_minus_2: bits.f(4)? as u8,
            additional_frame_id_length_minus_1: bits.f(3)? as u8,
        })
    } else {
        None
    };
    let use_128x128_superblock = bits.flag()?;
    let enable_filter_intra = bits.flag()?;
    let enable_intra_edge_filter = bits.flag()?;

    let mut enable_interintra_compound = false;
    let mut enable_masked_compound = false;
    let mut enable_warped_motion = false;
    let mut enable_dual_filter = false;
    let mut enable_order_hint = false;
    let mut enable_jnt_comp = false;
    let mut enable_ref_frame_mvs = false;
    let mut seq_force_screen_content_tools = SELECT_SCREEN_CONTENT_TOOLS;
    let mut seq_force_integer_mv = SELECT_INTEGER_MV;
    let mut order_hint_bits = 0;
    if !reduced_still_picture_header {
        enable_interintra_compound = bits.flag()?;
        enable_masked_compound = bits.flag()?;
        enable_warped_motion = bits.flag()?;
        enable_dual_filter = bits.flag()?;
        enable_order_hint = bits.flag()?;
        if enable_order_hint {
            enable_jnt_comp = bits.flag()?;
            enable_ref_frame_mvs = bits.flag()?;
        }
        let seq_choose_screen_content_tools = bits.flag()?;
        if !seq_choose_screen_content_tools {
            seq_force_screen_content_tools = bits.f(1)? as u8;
        }
        if seq_force_screen_content_tools > 0 {
            let seq_choose_integer_mv = bits.flag()?;
            if !seq_choose_integer_mv {
                seq_force_integer_mv = bits.f(1)? as u8;
            }
        }
        if enable_order_hint {
            order_hint_bits = bits.f(3)? as u8 + 1;
        }
    }
    let enable_superres = bits.flag()?;
    let enable_cdef = bits.flag()?;
    let enable_restoration = bits.flag()?;
    let color_config = color_config(bits, seq_profile)?;
    let film_grain_params_present = bits.flag()?;

    Ok(SequenceHeader {
        seq_profile,
        still_picture,
        reduced_still_picture_header,
        timing_info: timing,
        decoder_model_info,
        initial_display_delay_present_flag,
        operating_points,
        frame_width_bits_minus_1,
        frame_height_bits_minus_1,
        max_frame_width_minus_1,
        max_frame_height_minus_1,
        frame_id_numbers,
        use_128x128_superblock,
        enable_filter_intra,
        enable_intra_edge_filter,
        enable_interintra_compound,
        enable_masked_compound,
        enable_warped_motion,
        enable_dual_filter,
        enable_order_hint,
        enable_jnt_comp,
        enable_ref_frame_mvs,
        seq_force_screen_content_tools,
        seq_force_integer_mv,
        order_hint_bits,
        enable_superres,
        enable_cdef,
        enable_restoration,
        color_config,
        film_grain_params_present,
    })
}

#[derive(Clone, Copy)]
struct ColorDescription {
    primaries: u8,
    transfer: u8,
    matrix: u8,
}

/// 5.5.2
fn color_config(bits: &mut Bits, seq_profile: u8) -> Result<ColorConfig, Error> {
    let high_bitdepth = bits.flag()?;
    let bit_depth = if seq_profile == 2 && high_bitdepth {
        let twelve_bit = bits.flag()?;
        if twelve_bit { 12 } else { 10 }
    } else if high_bitdepth {
        10
    } else {
        8
    };
    let mono_chrome = seq_profile != 1 && bits.flag()?;
    let color_description_present_flag = bits.flag()?;
    let desc = if color_description_present_flag {
        ColorDescription {
            primaries: bits.f(8)? as u8,
            transfer: bits.f(8)? as u8,
            matrix: bits.f(8)? as u8,
        }
    } else {
        ColorDescription {
            primaries: CP_UNSPECIFIED,
            transfer: TC_UNSPECIFIED,
            matrix: MC_UNSPECIFIED,
        }
    };
    let color_primaries = desc.primaries;
    let transfer_characteristics = desc.transfer;
    let matrix_coefficients = desc.matrix;

    let color_range;
    let subsampling_x;
    let subsampling_y;
    let mut chroma_sample_position = CSP_UNKNOWN;
    let mut separate_uv_delta_q = false;
    if mono_chrome {
        color_range = bits.flag()?;
        subsampling_x = true;
        subsampling_y = true;
    } else {
        if color_primaries == CP_BT_709
            && transfer_characteristics == TC_SRGB
            && matrix_coefficients == MC_IDENTITY
        {
            color_range = true;
            subsampling_x = false;
            subsampling_y = false;
        } else {
            color_range = bits.flag()?;
            if seq_profile == 0 {
                subsampling_x = true;
                subsampling_y = true;
            } else if seq_profile == 1 {
                subsampling_x = false;
                subsampling_y = false;
            } else if bit_depth == 12 {
                subsampling_x = bits.flag()?;
                subsampling_y = subsampling_x && bits.flag()?;
            } else {
                subsampling_x = true;
                subsampling_y = false;
            }
            if subsampling_x && subsampling_y {
                chroma_sample_position = bits.f(2)? as u8;
            }
        }
        separate_uv_delta_q = bits.flag()?;
    }
    if matrix_coefficients == MC_IDENTITY && (subsampling_x || subsampling_y) {
        return Err(Error::Invalid(
            "6.4.2: matrix_coefficients is MC_IDENTITY with chroma subsampled",
        ));
    }

    Ok(ColorConfig {
        bit_depth,
        mono_chrome,
        color_description_present_flag,
        color_primaries,
        transfer_characteristics,
        matrix_coefficients,
        color_range,
        subsampling_x,
        subsampling_y,
        chroma_sample_position,
        separate_uv_delta_q,
    })
}

/// 5.5.3
fn timing_info(bits: &mut Bits) -> Result<TimingInfo, Error> {
    let num_units_in_display_tick = bits.f(32)?;
    if num_units_in_display_tick == 0 {
        return Err(Error::Invalid("6.4.3: num_units_in_display_tick is 0"));
    }
    let time_scale = bits.f(32)?;
    if time_scale == 0 {
        return Err(Error::Invalid("6.4.3: time_scale is 0"));
    }
    let equal_picture_interval = bits.flag()?;
    let num_ticks_per_picture_minus_1 = if equal_picture_interval {
        let ticks = bits.uvlc()?;
        if ticks == u32::MAX {
            return Err(Error::Invalid(
                "6.4.3: num_ticks_per_picture_minus_1 is past (1 << 32) - 2",
            ));
        }
        Some(ticks)
    } else {
        None
    };
    Ok(TimingInfo {
        num_units_in_display_tick,
        time_scale,
        num_ticks_per_picture_minus_1,
    })
}

/// 5.5.4
fn decoder_model_info(bits: &mut Bits) -> Result<DecoderModelInfo, Error> {
    let buffer_delay_length_minus_1 = bits.f(5)? as u8;
    let num_units_in_decoding_tick = bits.f(32)?;
    if num_units_in_decoding_tick == 0 {
        return Err(Error::Invalid("6.4.4: num_units_in_decoding_tick is 0"));
    }
    Ok(DecoderModelInfo {
        buffer_delay_length_minus_1,
        num_units_in_decoding_tick,
        buffer_removal_time_length_minus_1: bits.f(5)? as u8,
        frame_presentation_time_length_minus_1: bits.f(5)? as u8,
    })
}

/// 5.5.5
fn operating_parameters_info(
    bits: &mut Bits,
    model: &DecoderModelInfo,
) -> Result<OperatingParametersInfo, Error> {
    let n = u32::from(model.buffer_delay_length_minus_1) + 1;
    Ok(OperatingParametersInfo {
        decoder_buffer_delay: bits.f(n)?,
        encoder_buffer_delay: bits.f(n)?,
        low_delay_mode_flag: bits.flag()?,
    })
}
