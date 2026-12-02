//! 5.8: metadata units.

use alloc::vec::Vec;

use super::super::Error;
use super::super::bits::Bits;

const METADATA_TYPE_HDR_CLL: u32 = 1;
const METADATA_TYPE_HDR_MDCV: u32 = 2;
const METADATA_TYPE_SCALABILITY: u32 = 3;
const METADATA_TYPE_ITUT_T35: u32 = 4;
const METADATA_TYPE_TIMECODE: u32 = 5;
const SCALABILITY_SS: u8 = 14;

/// Whether `metadata_obu` parsed a fixed syntax (so trailing bits follow) or
/// ignored an external or reserved payload.
pub(super) enum MetadataOutcome {
    Parsed,
    Ignored,
}

/// 5.8.1
pub(super) fn metadata_obu(bits: &mut Bits) -> Result<MetadataOutcome, Error> {
    let metadata_type = bits.leb128()?;
    match metadata_type {
        METADATA_TYPE_ITUT_T35 => {
            metadata_itut_t35(bits)?;
            Ok(MetadataOutcome::Ignored)
        }
        METADATA_TYPE_HDR_CLL => {
            metadata_hdr_cll(bits)?;
            Ok(MetadataOutcome::Parsed)
        }
        METADATA_TYPE_HDR_MDCV => {
            metadata_hdr_mdcv(bits)?;
            Ok(MetadataOutcome::Parsed)
        }
        METADATA_TYPE_SCALABILITY => {
            metadata_scalability(bits)?;
            Ok(MetadataOutcome::Parsed)
        }
        METADATA_TYPE_TIMECODE => {
            metadata_timecode(bits)?;
            Ok(MetadataOutcome::Parsed)
        }
        _ => Ok(MetadataOutcome::Ignored),
    }
}

/// 5.8.2
fn metadata_itut_t35(bits: &mut Bits) -> Result<(), Error> {
    let country_code = bits.f(8)?;
    if country_code == 0xff {
        bits.f(8)?;
    }
    Ok(())
}

/// 5.8.3
fn metadata_hdr_cll(bits: &mut Bits) -> Result<(), Error> {
    let _max_cll = bits.f(16)?;
    let _max_fall = bits.f(16)?;
    Ok(())
}

/// 5.8.4
fn metadata_hdr_mdcv(bits: &mut Bits) -> Result<(), Error> {
    for _ in 0..3 {
        let _x = bits.f(16)?;
        let _y = bits.f(16)?;
    }
    let _white_x = bits.f(16)?;
    let _white_y = bits.f(16)?;
    let _luminance_max = bits.f(32)?;
    let _luminance_min = bits.f(32)?;
    Ok(())
}

/// 5.8.5
fn metadata_scalability(bits: &mut Bits) -> Result<(), Error> {
    let scalability_mode_idc = bits.f(8)? as u8;
    if scalability_mode_idc == SCALABILITY_SS {
        scalability_structure(bits)?;
    }
    Ok(())
}

/// 5.8.6
fn scalability_structure(bits: &mut Bits) -> Result<(), Error> {
    let spatial_layers_cnt_minus_1 = bits.f(2)? as usize;
    let spatial_layer_dimensions_present_flag = bits.flag()?;
    let spatial_layer_description_present_flag = bits.flag()?;
    let temporal_group_description_present_flag = bits.flag()?;
    let _reserved = bits.f(3)?;
    if spatial_layer_dimensions_present_flag {
        for _ in 0..=spatial_layers_cnt_minus_1 {
            let _w = bits.f(16)?;
            let _h = bits.f(16)?;
        }
    }
    if spatial_layer_description_present_flag {
        for _ in 0..=spatial_layers_cnt_minus_1 {
            let _ref_id = bits.f(8)?;
        }
    }
    if temporal_group_description_present_flag {
        let temporal_group_size = bits.f(8)? as usize;
        let mut refs = Vec::new();
        for _ in 0..temporal_group_size {
            let _temporal_id = bits.f(3)?;
            let _temporal_switch = bits.flag()?;
            let _spatial_switch = bits.flag()?;
            let ref_cnt = bits.f(3)? as usize;
            refs.clear();
            for _ in 0..ref_cnt {
                refs.push(bits.f(8)? as u8);
            }
        }
    }
    Ok(())
}

/// 5.8.7
fn metadata_timecode(bits: &mut Bits) -> Result<(), Error> {
    let _counting_type = bits.f(5)?;
    let full_timestamp_flag = bits.flag()?;
    let _discontinuity_flag = bits.flag()?;
    let _cnt_dropped_flag = bits.flag()?;
    let _n_frames = bits.f(9)?;
    if full_timestamp_flag {
        read_hms(bits)?;
    } else if bits.flag()? {
        read_partial_hms(bits)?;
    }
    let time_offset_length = bits.f(5)?;
    if time_offset_length > 0 {
        let _time_offset_value = bits.f(time_offset_length)?;
    }
    Ok(())
}

fn read_hms(bits: &mut Bits) -> Result<(), Error> {
    if bits.f(6)? > 59 {
        return Err(Error::Invalid("6.7.7: seconds_value is past 59"));
    }
    if bits.f(6)? > 59 {
        return Err(Error::Invalid("6.7.7: minutes_value is past 59"));
    }
    if bits.f(5)? > 23 {
        return Err(Error::Invalid("6.7.7: hours_value is past 23"));
    }
    Ok(())
}

fn read_partial_hms(bits: &mut Bits) -> Result<(), Error> {
    if bits.f(6)? > 59 {
        return Err(Error::Invalid("6.7.7: seconds_value is past 59"));
    }
    if !bits.flag()? {
        return Ok(());
    }
    if bits.f(6)? > 59 {
        return Err(Error::Invalid("6.7.7: minutes_value is past 59"));
    }
    if !bits.flag()? {
        return Ok(());
    }
    if bits.f(5)? > 23 {
        return Err(Error::Invalid("6.7.7: hours_value is past 23"));
    }
    Ok(())
}
