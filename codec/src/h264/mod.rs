mod byte_stream;
mod cavlc;
mod delimiters;
mod dpb;
mod macroblock;
mod nal;
mod neighbours;
mod order_cnt;
mod pictures;
mod pps;
mod rbsp;
mod sei;
mod slice;
mod slice_data;
mod sps;
mod tables_defs;

use alloc::boxed::Box;
use alloc::vec::Vec;

pub use byte_stream::{ByteStreamNalUnit, NalUnits, nal_units};
pub use delimiters::{access_unit_delimiter_rbsp, end_rbsp, filler_data_rbsp};
pub use dpb::{Field, FrameBuffer, Marking, Output};
pub use macroblock::{Macroblock, MbType, PredMode, SubMbType};
pub use nal::{NalUnit, nal_unit};
pub use pictures::{Pictures, Slice, Step};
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

use super::{Error, Picture};

#[derive(Default)]
pub struct Decoder {
    pictures: Pictures,
    macroblocks: Macroblocks,
    macroblock: Box<Macroblock>,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn nal_unit(&mut self, data: &[u8]) -> Result<Vec<Picture>, Error> {
        let step = self.pictures.nal_unit(data)?;
        if step.ended {
            self.macroblocks.end_picture()?;
        }
        let Some(slice) = &step.slice else {
            return Ok(Vec::new());
        };
        let parameter_sets = (
            self.pictures.pic_parameter_set(),
            self.pictures.seq_parameter_set(),
        );
        let (Some(pps), Some(sps)) = parameter_sets else {
            return Ok(Vec::new());
        };
        let mut slice_data = self.macroblocks.slice_data(slice, pps, sps)?;
        if slice_data.macroblock(&mut self.macroblock)?.is_some() {
            return Err(Error::Refused(if self.macroblock.mb_type.is_intra() {
                "8.3: intra prediction"
            } else {
                "8.4: inter prediction"
            }));
        }
        Ok(Vec::new())
    }

    pub fn end_of_stream(&mut self) -> Result<Vec<Picture>, Error> {
        self.pictures.end_of_stream()?;
        self.macroblocks.end_picture()?;
        Ok(Vec::new())
    }
}
