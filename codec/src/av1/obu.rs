//! 5.3: a unit and its header, plus 5.6, 5.7, 5.9.1, 5.10, and 5.11.1.

use alloc::vec::Vec;

use super::super::bits::Bits;
use super::super::{Error, Picture};
use super::Decoder;
use super::frame::{FrameHeader, KEY_FRAME, uncompressed_header};
use super::metadata::{MetadataOutcome, metadata_obu};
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

enum UnitMode<'a> {
    LowOverhead,
    AnnexB {
        length: usize,
        first_unit: bool,
        first_obu: bool,
        seen_frame: &'a mut bool,
    },
}

impl Decoder {
    /// B.2: `temporal_unit( sz )`.
    pub(super) fn temporal_unit(
        &mut self,
        mut data: &[u8],
        pictures: &mut Vec<(u32, Picture)>,
        flushed: &mut Vec<Picture>,
    ) -> Result<(), Error> {
        let mut first_unit = true;
        while !data.is_empty() {
            let mut bits = Bits::new(data);
            let frame_unit_size = bits.leb128()? as usize;
            let leb_bytes = bits.position() / 8;
            let end = leb_bytes
                .checked_add(frame_unit_size)
                .ok_or(Error::Invalid("B.2: frame_unit_size overflows"))?;
            let frame_data = data.get(leb_bytes..end).ok_or(Error::Invalid(
                "B.2: frame_unit_size runs past temporal_unit",
            ))?;
            self.frame_unit(frame_data, first_unit, pictures, flushed)?;
            first_unit &= frame_data.is_empty();
            data = &data[end..];
        }
        if first_unit {
            return Err(Error::Invalid(
                "B.3: temporal_unit has no temporal delimiter OBU",
            ));
        }
        Ok(())
    }

    /// B.2: `frame_unit( sz )`.
    fn frame_unit(
        &mut self,
        mut data: &[u8],
        first_unit: bool,
        pictures: &mut Vec<(u32, Picture)>,
        flushed: &mut Vec<Picture>,
    ) -> Result<(), Error> {
        let mut seen_frame = false;
        let mut first_obu = true;
        while !data.is_empty() {
            let mut bits = Bits::new(data);
            let obu_length = bits.leb128()? as usize;
            let leb_bytes = bits.position() / 8;
            let end = leb_bytes
                .checked_add(obu_length)
                .ok_or(Error::Invalid("B.2: obu_length overflows"))?;
            let obu_data = data
                .get(leb_bytes..end)
                .ok_or(Error::Invalid("B.2: obu_length runs past frame_unit"))?;
            self.open_bitstream_unit_with_mode(
                obu_data,
                UnitMode::AnnexB {
                    length: obu_length,
                    first_unit,
                    first_obu,
                    seen_frame: &mut seen_frame,
                },
                pictures,
                flushed,
            )?;
            first_obu = false;
            data = &data[end..];
        }
        if self.seen_frame_header {
            return Err(Error::Invalid("B.3: frame extends past frame_unit"));
        }
        Ok(())
    }

    /// 5.3.1, for the unit at the front of `data` in the low overhead format.
    pub(super) fn open_bitstream_unit(
        &mut self,
        data: &[u8],
        pictures: &mut Vec<(u32, Picture)>,
        flushed: &mut Vec<Picture>,
    ) -> Result<usize, Error> {
        self.open_bitstream_unit_with_mode(data, UnitMode::LowOverhead, pictures, flushed)
    }

    /// 5.3.1
    fn open_bitstream_unit_with_mode(
        &mut self,
        data: &[u8],
        mode: UnitMode<'_>,
        pictures: &mut Vec<(u32, Picture)>,
        flushed: &mut Vec<Picture>,
    ) -> Result<usize, Error> {
        let mut bits = Bits::new(data);
        let header = obu_header(&mut bits)?;
        let (start, obu_size) = if header.obu_has_size_field {
            let obu_size = bits.leb128()? as usize;
            let start = bits.position() / 8;
            if let UnitMode::AnnexB { length, .. } = &mode
                && start.checked_add(obu_size) != Some(*length)
            {
                return Err(Error::Invalid("B.3: obu_size disagrees with obu_length"));
            }
            (start, obu_size)
        } else if let UnitMode::AnnexB { length, .. } = &mode {
            let start = bits.position() / 8;
            let obu_size = length
                .checked_sub(start)
                .ok_or(Error::Invalid("5.3.1: obu_length shorter than obu_header"))?;
            (start, obu_size)
        } else {
            return Err(Error::Invalid("5.2: obu_has_size_field is 0"));
        };
        let taken = start
            .checked_add(obu_size)
            .ok_or(Error::Invalid("5.3.1: obu_size overflows"))?;
        let payload = data
            .get(start..taken)
            .ok_or(Error::Invalid("5.3.1: obu_size runs past the data"))?;
        let obu_type = header.obu_type;

        // B.3 allows a temporal delimiter only at the start of a temporal
        // unit, but the Argon streams put several units in one.
        if let UnitMode::AnnexB {
            first_unit,
            first_obu,
            seen_frame,
            ..
        } = mode
        {
            if first_unit && first_obu && obu_type != OBU_TEMPORAL_DELIMITER {
                return Err(Error::Invalid(
                    "B.3: first OBU in temporal_unit is not a temporal delimiter",
                ));
            }
            if !first_obu && obu_type == OBU_TEMPORAL_DELIMITER {
                return Err(Error::Invalid(
                    "B.3: temporal delimiter past the start of a frame_unit",
                ));
            }
            if obu_type == OBU_FRAME_HEADER || obu_type == OBU_FRAME {
                if *seen_frame {
                    return Err(Error::Invalid(
                        "B.3: frame_unit contains more than one frame",
                    ));
                }
                *seen_frame = true;
            }
        }

        if obu_type == OBU_TEMPORAL_DELIMITER && !pictures.is_empty() {
            self.flush_temporal_unit(pictures, flushed);
        }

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

        let (temporal_id, spatial_id) = match &header.extension {
            Some(ext) => (ext.temporal_id, ext.spatial_id),
            None => (0, 0),
        };
        let mut bits = Bits::new(payload);
        let mut check_trailing = true;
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
            OBU_TEMPORAL_DELIMITER => {
                self.seen_frame_header = false;
            }
            OBU_FRAME_HEADER => {
                if self.seen_frame_header {
                    return Err(Error::Invalid(
                        "6.8.1: OBU_FRAME_HEADER while SeenFrameHeader is 1",
                    ));
                }
                self.frame_header_obu(
                    &mut bits,
                    payload,
                    (temporal_id, spatial_id),
                    false,
                    pictures,
                )?;
            }
            OBU_REDUNDANT_FRAME_HEADER => {
                if !self.seen_frame_header {
                    return Err(Error::Invalid(
                        "6.8.1: OBU_REDUNDANT_FRAME_HEADER while SeenFrameHeader is 0",
                    ));
                }
                self.frame_header_copy(&mut bits)?;
            }
            OBU_TILE_GROUP => {
                self.tile_group_obu(&mut bits, obu_size, spatial_id, false, pictures)?;
                check_trailing = false;
            }
            OBU_METADATA => {
                if matches!(metadata_obu(&mut bits)?, MetadataOutcome::Ignored) {
                    check_trailing = false;
                }
            }
            OBU_FRAME => {
                if self.seen_frame_header {
                    return Err(Error::Invalid(
                        "6.8.1: OBU_FRAME while SeenFrameHeader is 1",
                    ));
                }
                self.frame_obu(
                    &mut bits,
                    payload,
                    obu_size,
                    (temporal_id, spatial_id),
                    pictures,
                )?;
                check_trailing = false;
            }
            OBU_TILE_LIST => return Err(Error::Refused("5.12: tile_list_obu")),
            OBU_PADDING => {
                check_trailing = false;
            }
            // 6.2.2: reserved units are ignored.
            _ => return Ok(taken),
        }
        if check_trailing && obu_size > 0 {
            let payload_bits = bits.position();
            trailing_bits(&mut bits, obu_size * 8 - payload_bits)?;
        }
        Ok(taken)
    }

    /// 5.9.1
    fn frame_header_obu(
        &mut self,
        bits: &mut Bits,
        payload: &[u8],
        layer: (u32, u32),
        is_obu_frame: bool,
        pictures: &mut Vec<(u32, Picture)>,
    ) -> Result<(), Error> {
        let (temporal_id, spatial_id) = layer;
        let sequence = self
            .sequence
            .as_ref()
            .ok_or(Error::Invalid("6.8.1: frame header before sequence header"))?;
        self.seen_frame_header = true;
        let header = uncompressed_header(
            bits,
            sequence,
            &mut self.refs,
            temporal_id,
            spatial_id,
            is_obu_frame,
        )?;
        match header {
            FrameHeader::ShowExisting(existing) => {
                self.seen_frame_header = false;
                if existing.frame_type == KEY_FRAME {
                    self.refs
                        .load_and_refresh_key(existing.frame_to_show_map_idx);
                }
                let slot = &self.refs.slots[existing.frame_to_show_map_idx];
                if slot.planes.is_empty() {
                    return Err(Error::Invalid("7.18.1: empty show_existing_frame slot"));
                }
                let mut planes = slot.planes.clone();
                if let Some(tap) = &mut self.tap {
                    tap.units
                        .push(super::judge::Unit::Shown(spatial_id, existing.clone()));
                }
                if let Some(grain) = &existing.film_grain {
                    super::film_grain::apply_film_grain(sequence, grain, &mut planes);
                }
                pictures.push((
                    spatial_id,
                    Picture {
                        depth: slot.bit_depth,
                        planes,
                    },
                ));
                self.frame_header = Some(FrameHeader::ShowExisting(existing));
                Ok(())
            }
            FrameHeader::Coded(coded) => {
                let header_bits = bits.position();
                let mut saved = payload[..header_bits.div_ceil(8)].to_vec();
                let rem = header_bits % 8;
                if rem != 0
                    && let Some(last) = saved.last_mut()
                {
                    *last &= 0xffu8 << (8 - rem);
                }
                self.tile_num = 0;
                self.frame_header_bytes = saved;
                self.frame_header_bits = header_bits;
                self.frame_state = Some(super::tile::FrameDecodeState::new(
                    sequence, &coded, &self.refs,
                ));
                self.frame_header = Some(FrameHeader::Coded(coded));
                Ok(())
            }
        }
    }

    /// 5.9.1: `frame_header_copy()`.
    fn frame_header_copy(&self, bits: &mut Bits) -> Result<(), Error> {
        let full = self.frame_header_bits / 8;
        let rem = (self.frame_header_bits % 8) as u32;
        let bytes = bits.take_bytes(full)?;
        if bytes != &self.frame_header_bytes[..full] {
            return Err(Error::Invalid(
                "6.8.1: OBU_REDUNDANT_FRAME_HEADER differs from frame header",
            ));
        }
        if rem != 0 {
            let tail = (bits.f(rem)? as u8) << (8 - rem);
            if tail != self.frame_header_bytes[full] {
                return Err(Error::Invalid(
                    "6.8.1: OBU_REDUNDANT_FRAME_HEADER differs from frame header",
                ));
            }
        }
        Ok(())
    }

    /// 5.10
    fn frame_obu(
        &mut self,
        bits: &mut Bits,
        payload: &[u8],
        sz: usize,
        layer: (u32, u32),
        pictures: &mut Vec<(u32, Picture)>,
    ) -> Result<(), Error> {
        let start_bit_pos = bits.position();
        self.frame_header_obu(bits, payload, layer, true, pictures)?;
        bits.byte_alignment()?;
        let header_bytes = (bits.position() - start_bit_pos) / 8;
        let remaining = sz
            .checked_sub(header_bytes)
            .ok_or(Error::Invalid("5.10: frame header runs past OBU"))?;
        self.tile_group_obu(bits, remaining, layer.1, true, pictures)
    }

    /// 5.11.1
    fn tile_group_obu(
        &mut self,
        bits: &mut Bits,
        mut sz: usize,
        spatial_id: u32,
        is_obu_frame: bool,
        pictures: &mut Vec<(u32, Picture)>,
    ) -> Result<(), Error> {
        if !self.seen_frame_header {
            return Err(Error::Invalid("6.10.1: tile group without frame header"));
        }
        let Some(FrameHeader::Coded(header)) = &self.frame_header else {
            return Err(Error::Invalid("6.10.1: tile group without coded frame"));
        };
        let tile_info = &header.tile_info;
        let num_tiles = tile_info.tile_cols * tile_info.tile_rows;
        let start_bit_pos = bits.position();
        let tile_start_and_end_present = num_tiles > 1 && bits.flag()?;
        if is_obu_frame && tile_start_and_end_present {
            return Err(Error::Invalid(
                "6.10.1: tile_start_and_end_present_flag is 1 in OBU_FRAME",
            ));
        }
        let (tg_start, tg_end) = if num_tiles == 1 || !tile_start_and_end_present {
            (0, num_tiles - 1)
        } else {
            let tile_bits = tile_info.tile_cols_log2 + tile_info.tile_rows_log2;
            (bits.f(tile_bits)? as usize, bits.f(tile_bits)? as usize)
        };
        if tg_start != self.tile_num {
            return Err(Error::Invalid("6.10.1: tg_start does not match TileNum"));
        }
        if tg_end < tg_start || tg_end >= num_tiles {
            return Err(Error::Invalid("6.10.1: tg_end is out of range"));
        }
        bits.byte_alignment()?;
        let header_bytes = (bits.position() - start_bit_pos) / 8;
        sz = sz
            .checked_sub(header_bytes)
            .ok_or(Error::Invalid("5.11.1: tile group header runs past OBU"))?;

        let mut tile_slices = Vec::with_capacity(tg_end - tg_start + 1);
        for tile_num in tg_start..=tg_end {
            let last_tile = tile_num == tg_end;
            let tile_size = if last_tile {
                sz
            } else {
                let tile_size = bits.le(tile_info.tile_size_bytes)? as usize + 1;
                let need = tile_size
                    .checked_add(tile_info.tile_size_bytes)
                    .ok_or(Error::Invalid("5.11.1: tile size overflows"))?;
                sz = sz
                    .checked_sub(need)
                    .ok_or(Error::Invalid("5.11.1: tile size runs past tile group"))?;
                tile_size
            };
            tile_slices.push(bits.take_bytes(tile_size)?);
        }
        let sequence = self
            .sequence
            .as_ref()
            .ok_or(Error::Invalid("6.10.1: tile group without sequence header"))?;
        let state = self
            .frame_state
            .as_mut()
            .ok_or(Error::Invalid("6.10.1: tile group without frame state"))?;
        if let Some(tap) = &mut self.tap {
            tap.tiles(&tile_slices);
        }
        for (offset, tile_data) in tile_slices.into_iter().enumerate() {
            super::tile::decode_tile(
                sequence,
                header,
                &self.refs,
                state,
                tg_start + offset,
                tile_data,
            )?;
        }
        self.tile_num = tg_end + 1;
        if tg_end == num_tiles - 1 {
            if !header.disable_frame_end_update_cdf {
                state.frame_end_update_cdf();
            }
            self.seen_frame_header = false;
            if header.loop_filter.level[0] != 0 || header.loop_filter.level[1] != 0 {
                super::loop_filter::loop_filter(sequence, header, state);
            }
            let cdef_frame = super::cdef::cdef(sequence, header, state);
            let upscaled_cdef = super::restoration::upscale(
                sequence,
                header,
                state.mi_cols,
                super::restoration::FrameBuf {
                    planes: cdef_frame,
                    strides: state.plane_stride,
                },
            )?;
            let lr_frame = if header.loop_restoration.uses_lr {
                let upscaled_curr = super::restoration::upscale(
                    sequence,
                    header,
                    state.mi_cols,
                    super::restoration::FrameBuf {
                        planes: core::mem::take(&mut state.curr_frame),
                        strides: state.plane_stride,
                    },
                )?;
                super::restoration::loop_restoration(
                    sequence,
                    header,
                    state,
                    &upscaled_curr,
                    upscaled_cdef,
                )
            } else {
                upscaled_cdef
            };
            let (mf_ref_frames, mf_mvs) =
                super::motion::motion_field_mv_storage(sequence, header, state);
            let segment_ids = state.extract_segment_ids(header);
            let motion_state = super::frame::RefMotionState {
                mf_ref_frames,
                mf_mvs,
                segment_ids,
            };
            let mut planes =
                state.extract_planes(sequence, header, &lr_frame.planes, &lr_frame.strides);
            self.refs
                .update_coded(sequence, header, &state.frame_cdfs, &motion_state, &planes);
            if let Some(tap) = &mut self.tap {
                tap.frame(spatial_id, header);
            }
            if header.show_frame {
                if let Some(grain) = &header.film_grain {
                    super::film_grain::apply_film_grain(sequence, grain, &mut planes);
                }
                pictures.push((
                    spatial_id,
                    Picture {
                        depth: sequence.color_config.bit_depth,
                        planes,
                    },
                ));
            }
        }
        Ok(())
    }
}
