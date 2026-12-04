mod byte_stream;
mod cabac;
mod cavlc;
mod construct;
mod deblock;
mod delimiters;
mod dpb;
mod frame;
mod inter;
mod intra;
mod judge;
mod macroblock;
mod nal;
mod neighbours;
mod order_cnt;
mod pictures;
mod pps;
mod rbsp;
mod ref_lists;
mod sei;
mod slice;
mod slice_data;
mod sps;
mod tables_defs;
mod transform;

use alloc::boxed::Box;
use alloc::vec::Vec;

pub use byte_stream::{ByteStreamNalUnit, NalUnits, nal_units};
use construct::{Colocated, Construction, RefPictures};
pub use delimiters::{access_unit_delimiter_rbsp, end_rbsp, filler_data_rbsp};
use dpb::FRAME_BUFFERS;
pub use dpb::{Field, FrameBuffer, Marking, Stored};
use frame::{Format, Frame};
pub use judge::{CodedPicture, Judged, Nv12, Other, judge, whole};
pub use macroblock::{Macroblock, MbType, PredMode, SubMbType};
pub use nal::{NalUnit, nal_unit};
pub use pictures::{Pictures, Reference, Slice, Step};
pub use pps::{PicParameterSet, SliceGroupMap, SliceGroups, pic_parameter_set_rbsp};
pub use sei::{SeiMessage, sei_rbsp};
pub use slice::{
    DecRefPicMarking, MemoryManagementControlOperation, ModificationOfPicNums, PredWeight,
    PredWeightTable, SliceHeader, SliceType, Weight,
};
pub use slice_data::{Macroblocks, SliceData};
pub use sps::{
    AspectRatioInfo, BitstreamRestriction, ChromaLocInfo, ColourDescription, Cpb, FrameCropping,
    HrdParameters, PicOrderCntType, ScalingList, ScalingMatrix, SeqParameterSet, TimingInfo,
    VideoSignalType, VuiParameters, seq_parameter_set_rbsp,
};
pub use transform::{raster_4x4, raster_8x8, scaling_lists};

use super::{Error, Picture};

#[derive(Default)]
pub struct Decoder {
    pictures: Pictures,
    macroblocks: Macroblocks,
    macroblock: Box<Macroblock>,
    frames: [Frame; FRAME_BUFFERS],
    colocated: [[Colocated; FRAME_BUFFERS]; 3],
    construction: [Construction; 3],
    colour_planes: usize,
    current: Option<usize>,
    left: Vec<(Stored, Picture)>,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn nal_unit(&mut self, data: &[u8]) -> Result<Vec<Picture>, Error> {
        self.step(Some(data))?;
        Ok(self.left.drain(..).map(|(_, picture)| picture).collect())
    }

    pub fn end_of_stream(&mut self) -> Result<Vec<Picture>, Error> {
        self.step(None)?;
        Ok(self.left.drain(..).map(|(_, picture)| picture).collect())
    }

    /// A NAL unit, or the stream's end. What the step puts out is left in
    /// `left`, in the step's order.
    fn step(&mut self, data: Option<&[u8]>) -> Result<Step, Error> {
        let step = match data {
            Some(data) => self.pictures.nal_unit(data)?,
            None => Step {
                ended: true,
                output: self.pictures.end_of_stream()?,
                slice: None,
            },
        };
        if step.ended {
            self.end_picture()?;
        }
        self.leave(&step.output);
        if let Some(slice) = &step.slice {
            self.slice(slice)?;
        }
        Ok(step)
    }

    pub fn waiting(&mut self) -> Vec<(Stored, Picture)> {
        let buffers = self.pictures.frame_buffers().iter().enumerate();
        let waiting = buffers.filter_map(|(slot, buffer)| {
            let fields = buffer.fields.map(|field| field.needed_for_output);
            let picture = || self.frames[slot].picture(fields);
            (fields != [false; 2]).then(|| (Stored { slot, fields }, picture()))
        });
        self.left.drain(..).chain(waiting).collect()
    }

    fn leave(&mut self, output: &[Stored]) {
        let picture = |&output: &Stored| (output, self.frames[output.slot].picture(output.fields));
        self.left.extend(output.iter().map(picture));
    }

    fn end_picture(&mut self) -> Result<(), Error> {
        self.macroblocks.end_picture()?;
        if let Some(slot) = self.current.take() {
            for plane in 0..self.colour_planes {
                self.construction[plane].deblocking_filter(&mut self.frames[slot]);
                self.construction[plane].save_colocated(&mut self.colocated[plane][slot]);
            }
        }
        Ok(())
    }

    fn slice(&mut self, slice: &Slice) -> Result<(), Error> {
        let parameter_sets = (
            self.pictures.pic_parameter_set(),
            self.pictures.seq_parameter_set(),
        );
        let (Some(pps), Some(sps)) = parameter_sets else {
            return Ok(());
        };
        let plane = usize::from(slice.header.colour_plane_id.unwrap_or(0));
        let refs = RefPictures {
            buffers: self.pictures.frame_buffers(),
            colocated: &self.colocated[plane],
        };
        let mut slice_data = self.macroblocks.slice_data(slice, pps, sps)?;
        if slice.first {
            let format = Format::of(sps);
            if self.frames[slice.slot].format != format {
                self.frames[slice.slot] = Frame::new(format);
            }
            self.colour_planes = if sps.separate_colour_plane_flag { 3 } else { 1 };
            for p in 0..self.colour_planes {
                self.construction[p].begin_picture(slice, sps, p);
            }
            self.current = Some(slice.slot);
        }
        let construction = &mut self.construction[plane];
        construction.begin_slice(slice, pps, sps)?;
        while let Some(curr_mb_addr) = slice_data.macroblock(&mut self.macroblock)? {
            construction.macroblock(
                &mut self.frames,
                slice.slot,
                &refs,
                curr_mb_addr,
                &self.macroblock,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;

    use super::Decoder;
    use super::slice_data::tests::{idr, parameter_sets};

    #[test]
    fn a_picture_of_two_intra_macroblocks() {
        let luma: String = (0..256)
            .map(|at| format!("{:08b}", 8 * (at / 16) + at % 16))
            .collect();
        let chroma = ["01100000".repeat(64), "10100000".repeat(64)].concat();
        let idr = idr(&format!("000011010 000000 {luma}{chroma} 011 1 011 000011"));
        let mut decoder = Decoder::new();
        let mut pictures = Vec::new();
        for unit in parameter_sets().iter().chain([&idr]) {
            pictures.extend(decoder.nal_unit(unit).unwrap());
        }
        pictures.extend(decoder.end_of_stream().unwrap());
        let [picture] = &pictures[..] else {
            panic!("{} pictures", pictures.len());
        };
        let [luma, cb, cr] = &picture.planes[..] else {
            panic!("{} planes", picture.planes.len());
        };
        assert_eq!((picture.depth, luma.width, luma.height), (8, 32, 16));
        for (at, &sample) in luma.samples.iter().enumerate() {
            let (x, y) = (at % 32, at / 32);
            assert_eq!(usize::from(sample), 8 * y + x.min(15), "at ({x}, {y})");
        }
        assert_eq!((cb.width, cb.height), (16, 8));
        assert_eq!(
            (&cb.samples[..], &cr.samples[..]),
            (&[0x60; 128][..], &[0xa0; 128][..])
        );
    }
}
