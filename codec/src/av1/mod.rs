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
mod math;
mod metadata;
mod motion;
mod obu;
mod restoration;
mod scan;
mod symbol;
mod syntax_defs;
mod tables_defs;
mod tile;
mod transform;

use alloc::boxed::Box;
use alloc::vec::Vec;

pub use film_grain::{GrainTables, grain_tables};
use frame::ReferenceStore;
pub use judge::{CodedFrame, Other, judge, sequence};
pub use syntax_defs::{CodedFrameHeader, FilmGrainParams, SequenceHeader};
use tile::FrameDecodeState;

use super::{Error, Picture};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layers {
    Highest,
    All,
}

pub struct Decoder {
    operating_point: usize,
    layers: Layers,
    sequence: Option<SequenceHeader>,
    refs: ReferenceStore,
    seen_frame_header: bool,
    frame: Box<CodedFrameHeader>,
    frame_header_bytes: Vec<u8>,
    frame_header_bits: usize,
    frame_state: Option<FrameDecodeState>,
    tile_num: usize,
    pending: Vec<(i32, Picture)>,
    tap: Option<judge::Tap>,
}

impl Decoder {
    /// `operating_point` is what `choose_operating_point` (6.4.1) returns.
    pub fn new(operating_point: usize, layers: Layers) -> Self {
        Self {
            operating_point,
            layers,
            sequence: None,
            refs: ReferenceStore::default(),
            seen_frame_header: false,
            frame: Box::new(CodedFrameHeader::ZERO),
            frame_header_bytes: Vec::new(),
            frame_header_bits: 0,
            frame_state: None,
            tile_num: 0,
            pending: Vec::new(),
            tap: None,
        }
    }

    /// The sequence header in force.
    pub fn sequence(&self) -> Option<&SequenceHeader> {
        self.sequence.as_ref()
    }

    /// `OperatingPointIdc`.
    fn operating_point_idc(&self) -> i32 {
        let sequence = self.sequence.as_ref();
        sequence.map_or(0, |s| s.chosen_operating_point_idc)
    }

    pub fn annexb_temporal_unit(
        &mut self,
        data: &[u8],
        give: &mut dyn FnMut(Picture),
    ) -> Result<(), Error> {
        self.temporal_unit(data, give)?;
        self.end_temporal_unit(give);
        Ok(())
    }

    /// Decodes whole temporal units in the low overhead format (5.2), one
    /// after another, and gives the pictures they output, in order.
    pub fn units(&mut self, mut data: &[u8], give: &mut dyn FnMut(Picture)) -> Result<(), Error> {
        while !data.is_empty() {
            let taken = self.open_bitstream_unit(data, give)?;
            data = &data[taken..];
        }
        self.end_temporal_unit(give);
        Ok(())
    }

    fn end_temporal_unit(&mut self, give: &mut dyn FnMut(Picture)) {
        let highest = self.pending.iter().map(|(layer, _)| *layer).max();
        let all = self.layers == Layers::All || self.operating_point_idc() == 0;
        for (layer, picture) in self.pending.drain(..) {
            if all || Some(layer) == highest {
                give(picture);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Decoder, Layers};

    /// The first units of two of libaom's test vectors, whose names and
    /// checksum files say what they hold.
    #[test]
    fn sequence_headers_of_real_streams() {
        let mut decoder = Decoder::new(0, Layers::Highest);
        let size_16x16 = [
            0x12, 0x00, 0x0a, 0x0a, 0, 0, 0, 0x01, 0x9f, 0xfb, 0xff, 0xf3, 0x00, 0x80,
        ];
        assert!(decoder.units(&size_16x16, &mut |_| ()).is_ok());
        let sequence = decoder.sequence().unwrap();
        assert_eq!(
            (
                sequence.max_frame_width_minus_1,
                sequence.max_frame_height_minus_1
            ),
            (15, 15)
        );
        assert_eq!(sequence.bit_depth, 8);
        assert!(!sequence.film_grain_params_present);

        let b10_film_grain = [
            0x0a, 0x0b, 0, 0, 0, 0x04, 0x45, 0x7e, 0x3e, 0x7d, 0xfc, 0xe0, 0x60,
        ];
        assert!(decoder.units(&b10_film_grain, &mut |_| ()).is_ok());
        let sequence = decoder.sequence().unwrap();
        assert_eq!(
            (
                sequence.max_frame_width_minus_1,
                sequence.max_frame_height_minus_1
            ),
            (351, 287)
        );
        assert_eq!(sequence.bit_depth, 10);
        assert!(sequence.subsampling_x && sequence.subsampling_y);
        assert!(sequence.film_grain_params_present);
    }
}
