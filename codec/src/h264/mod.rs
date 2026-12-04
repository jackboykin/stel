mod byte_stream;
mod delimiters;
mod dpb;
mod nal;
mod order_cnt;
mod pictures;
mod pps;
mod rbsp;
mod sei;
mod slice;
mod sps;
mod tables_defs;

use alloc::vec::Vec;

pub use byte_stream::{ByteStreamNalUnit, NalUnits, nal_units};
pub use delimiters::{access_unit_delimiter_rbsp, end_rbsp, filler_data_rbsp};
pub use dpb::{Field, FrameBuffer, Marking, Output};
pub use nal::{NalUnit, nal_unit};
pub use pictures::{Pictures, Step};
pub use pps::{PicParameterSet, SliceGroupMap, SliceGroups, pic_parameter_set_rbsp};
pub use sei::{SeiMessage, sei_rbsp};
pub use slice::{
    DecRefPicMarking, MemoryManagementControlOperation, ModificationOfPicNums, PredWeight,
    PredWeightTable, SliceHeader, SliceType, Weight,
};
pub use sps::{
    AspectRatioInfo, BitstreamRestriction, ChromaLocInfo, ColourDescription, Cpb, FrameCropping,
    HrdParameters, PicOrderCntType, ScalingList, ScalingMatrix, SeqParameterSet, TimingInfo,
    VideoSignalType, VuiParameters, seq_parameter_set_rbsp,
};

use super::{Error, Picture};

#[derive(Default)]
pub struct Decoder {
    pictures: Pictures,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn nal_unit(&mut self, data: &[u8]) -> Result<Vec<Picture>, Error> {
        let step = self.pictures.nal_unit(data)?;
        if step.slice.is_some() {
            return Err(Error::Refused("7.3.4: slice_data"));
        }
        Ok(Vec::new())
    }

    pub fn end_of_stream(&mut self) -> Result<Vec<Picture>, Error> {
        self.pictures.end_of_stream()?;
        Ok(Vec::new())
    }
}
