//! AV1, by the AV1 Bitstream & Decoding Process Specification, version 1.0.0
//! with Errata 1. A function is the syntax structure or the process of the
//! section its doc names, and a syntax element keeps the specification's
//! name.

mod cdef;
pub mod cdf_defs;
mod descriptor;
mod film_grain;
mod frame;
mod inter;
mod intra;
mod judge;
mod loop_filter;
mod metadata;
mod motion;
mod obu;
mod restoration;
mod sequence;
mod symbol;
mod tables_defs;
mod tile;
mod transform;

use alloc::vec::Vec;

pub use film_grain::{GrainTables, grain_tables};
use frame::ReferenceStore;
pub use frame::{
    CdefParams, CodedFrameHeader, DeltaLfParams, DeltaQParams, FilmGrainParams, FrameHeader,
    LoopFilterParams, LoopRestorationParams, QuantizationParams, SegmentationParams,
    ShowExistingFrame, TileInfo,
};
pub use judge::{CodedFrame, Other, judge, sequence};
pub use sequence::{
    ColorConfig, DecoderModelInfo, FrameIdNumbers, OperatingParametersInfo, OperatingPoint,
    SequenceHeader, TimingInfo,
};
use tile::FrameDecodeState;

use super::{Error, Picture};

pub struct Decoder {
    operating_point: usize,
    /// `OperatingPointIdc`.
    operating_point_idc: u16,
    sequence: Option<SequenceHeader>,
    refs: ReferenceStore,
    seen_frame_header: bool,
    frame_header: Option<FrameHeader>,
    frame_header_bytes: Vec<u8>,
    frame_header_bits: usize,
    frame_state: Option<FrameDecodeState>,
    tile_num: usize,
    tap: Option<judge::Tap>,
}

impl Decoder {
    /// `operating_point` is what `choose_operating_point` (6.4.1) returns.
    pub fn new(operating_point: usize) -> Self {
        Self {
            operating_point,
            operating_point_idc: 0,
            sequence: None,
            refs: ReferenceStore::default(),
            seen_frame_header: false,
            frame_header: None,
            frame_header_bytes: Vec::new(),
            frame_header_bits: 0,
            frame_state: None,
            tile_num: 0,
            tap: None,
        }
    }

    /// The sequence header in force.
    pub fn sequence(&self) -> Option<&SequenceHeader> {
        self.sequence.as_ref()
    }

    /// The frame header in force.
    pub fn frame_header(&self) -> Option<&FrameHeader> {
        self.frame_header.as_ref()
    }

    /// Decodes one temporal unit of the length delimited format: what
    /// follows `temporal_unit_size` in `temporal_unit( sz )` of Annex B.
    /// Gives the pictures it outputs, in order.
    pub fn annexb_temporal_unit(&mut self, data: &[u8]) -> Result<Vec<Picture>, Error> {
        let mut pending = Vec::new();
        let mut out = Vec::new();
        self.temporal_unit(data, &mut pending, &mut out)?;
        self.flush_temporal_unit(&mut pending, &mut out);
        Ok(out)
    }

    /// Decodes whole temporal units in the low overhead format (5.2), one
    /// after another, and gives the pictures they output, in order.
    pub fn units(&mut self, mut data: &[u8]) -> Result<Vec<Picture>, Error> {
        let mut pending = Vec::new();
        let mut out = Vec::new();
        while !data.is_empty() {
            let taken = self.open_bitstream_unit(data, &mut pending, &mut out)?;
            data = &data[taken..];
        }
        self.flush_temporal_unit(&mut pending, &mut out);
        Ok(out)
    }

    /// 7.18.1: filters a temporal unit's pictures by the operating point's
    /// spatial layer policy.
    fn flush_temporal_unit(&self, pending: &mut Vec<(u32, Picture)>, out: &mut Vec<Picture>) {
        if self.operating_point_idc == 0 {
            out.extend(pending.drain(..).map(|(_, pic)| pic));
        } else {
            let max_spatial = pending.iter().map(|(sid, _)| *sid).max();
            out.extend(
                pending
                    .drain(..)
                    .filter(|(sid, _)| Some(*sid) == max_spatial)
                    .map(|(_, pic)| pic),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Decoder;

    /// The first units of two of libaom's test vectors, whose names and
    /// checksum files say what they hold.
    #[test]
    fn sequence_headers_of_real_streams() {
        let mut decoder = Decoder::new(0);
        let size_16x16 = [
            0x12, 0x00, 0x0a, 0x0a, 0, 0, 0, 0x01, 0x9f, 0xfb, 0xff, 0xf3, 0x00, 0x80,
        ];
        assert!(decoder.units(&size_16x16).is_ok());
        let sequence = decoder.sequence().unwrap();
        assert_eq!(
            (
                sequence.max_frame_width_minus_1,
                sequence.max_frame_height_minus_1
            ),
            (15, 15)
        );
        assert_eq!(sequence.color_config.bit_depth, 8);
        assert!(!sequence.film_grain_params_present);

        let b10_film_grain = [
            0x0a, 0x0b, 0, 0, 0, 0x04, 0x45, 0x7e, 0x3e, 0x7d, 0xfc, 0xe0, 0x60,
        ];
        assert!(decoder.units(&b10_film_grain).is_ok());
        let sequence = decoder.sequence().unwrap();
        assert_eq!(
            (
                sequence.max_frame_width_minus_1,
                sequence.max_frame_height_minus_1
            ),
            (351, 287)
        );
        assert_eq!(sequence.color_config.bit_depth, 10);
        assert!(sequence.color_config.subsampling_x && sequence.color_config.subsampling_y);
        assert!(sequence.film_grain_params_present);
    }
}
