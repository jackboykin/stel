//! 5.3: a unit and its header.

use super::super::Error;
use super::super::bits::Bits;
use super::Decoder;
use super::sequence::sequence_header_obu;

const OBU_SEQUENCE_HEADER: u32 = 1;
const OBU_TEMPORAL_DELIMITER: u32 = 2;
const OBU_FRAME_HEADER: u32 = 3;
const OBU_TILE_GROUP: u32 = 4;
const OBU_METADATA: u32 = 5;
const OBU_FRAME: u32 = 6;
const OBU_REDUNDANT_FRAME_HEADER: u32 = 7;
const OBU_TILE_LIST: u32 = 8;
const OBU_PADDING: u32 = 15;

struct ObuHeader {
    obu_type: u32,
    obu_has_size_field: bool,
    extension: Option<ObuExtensionHeader>,
}

struct ObuExtensionHeader {
    temporal_id: u32,
    spatial_id: u32,
}

/// 5.3.2
fn obu_header(bits: &mut Bits) -> Result<ObuHeader, Error> {
    if bits.flag()? {
        return Err(Error::Invalid("6.2.2: obu_forbidden_bit is 1"));
    }
    let obu_type = bits.f(4)?;
    let obu_extension_flag = bits.flag()?;
    let obu_has_size_field = bits.flag()?;
    bits.f(1)?;
    let extension = if obu_extension_flag {
        Some(obu_extension_header(bits)?)
    } else {
        None
    };
    Ok(ObuHeader {
        obu_type,
        obu_has_size_field,
        extension,
    })
}

/// 5.3.3
fn obu_extension_header(bits: &mut Bits) -> Result<ObuExtensionHeader, Error> {
    let temporal_id = bits.f(3)?;
    let spatial_id = bits.f(2)?;
    bits.f(3)?;
    Ok(ObuExtensionHeader {
        temporal_id,
        spatial_id,
    })
}

/// 5.3.4
fn trailing_bits(bits: &mut Bits, nb_bits: usize) -> Result<(), Error> {
    if nb_bits == 0 {
        return Err(Error::Invalid(
            "6.2.4: the payload leaves no room for trailing_one_bit",
        ));
    }
    if !bits.flag()? {
        return Err(Error::Invalid("6.2.4: trailing_one_bit is 0"));
    }
    for _ in 1..nb_bits {
        if bits.flag()? {
            return Err(Error::Invalid("6.2.4: trailing_zero_bit is 1"));
        }
    }
    Ok(())
}

impl Decoder {
    /// 5.3.1, for the unit at the front of `data` in the low overhead
    /// format. Gives the bytes the unit took.
    pub(super) fn open_bitstream_unit(&mut self, data: &[u8]) -> Result<usize, Error> {
        let mut bits = Bits::new(data);
        let header = obu_header(&mut bits)?;
        if !header.obu_has_size_field {
            return Err(Error::Invalid("5.2: obu_has_size_field is 0"));
        }
        let obu_size = bits.leb128()? as usize;
        let start = bits.position() / 8;
        let payload = data
            .get(start..start + obu_size)
            .ok_or(Error::Invalid("5.3.1: obu_size runs past the data"))?;
        let taken = start + obu_size;
        let obu_type = header.obu_type;

        if obu_type != OBU_SEQUENCE_HEADER
            && obu_type != OBU_TEMPORAL_DELIMITER
            && let Some(extension) = &header.extension
        {
            let idc = u32::from(self.operating_point_idc);
            if idc == 0 {
                return Err(Error::Invalid(
                    "6.4.1: obu_extension_flag is 1 where OperatingPointIdc is 0",
                ));
            }
            let in_temporal_layer = idc >> extension.temporal_id & 1 != 0;
            let in_spatial_layer = idc >> (extension.spatial_id + 8) & 1 != 0;
            if !in_temporal_layer || !in_spatial_layer {
                return Ok(taken);
            }
        }

        let mut bits = Bits::new(payload);
        match obu_type {
            OBU_SEQUENCE_HEADER => {
                let sequence = sequence_header_obu(&mut bits)?;
                self.operating_point_idc = sequence
                    .operating_points
                    .get(self.operating_point)
                    .ok_or(Error::Refused(
                        "6.4.1: the sequence lacks the chosen operating point",
                    ))?
                    .operating_point_idc;
                self.sequence = Some(sequence);
            }
            OBU_TEMPORAL_DELIMITER => {}
            OBU_FRAME_HEADER | OBU_REDUNDANT_FRAME_HEADER => {
                return Err(Error::Refused("5.9: frame_header_obu"));
            }
            OBU_TILE_GROUP => return Err(Error::Refused("5.11: tile_group_obu")),
            OBU_METADATA => return Err(Error::Refused("5.8: metadata_obu")),
            OBU_FRAME => return Err(Error::Refused("5.10: frame_obu")),
            OBU_TILE_LIST => return Err(Error::Refused("5.12: tile_list_obu")),
            OBU_PADDING => return Err(Error::Refused("5.7: padding_obu")),
            // 6.2.2: reserved units are ignored.
            _ => return Ok(taken),
        }
        if obu_size > 0 {
            let payload_bits = bits.position();
            trailing_bits(&mut bits, obu_size * 8 - payload_bits)?;
        }
        Ok(taken)
    }
}
