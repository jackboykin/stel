mod byte_stream;
mod delimiters;
mod nal;
mod pps;
mod rbsp;
mod sei;
mod sps;

use alloc::vec::Vec;

pub use byte_stream::{ByteStreamNalUnit, NalUnits, nal_units};
pub use delimiters::{access_unit_delimiter_rbsp, end_rbsp, filler_data_rbsp};
pub use nal::{NalUnit, nal_unit};
pub use pps::{PicParameterSet, SliceGroupMap, SliceGroups, pic_parameter_set_rbsp};
pub use sei::{SeiMessage, sei_rbsp};
pub use sps::{
    AspectRatioInfo, BitstreamRestriction, ChromaLocInfo, ColourDescription, Cpb, FrameCropping,
    HrdParameters, PicOrderCntType, ScalingList, ScalingMatrix, SeqParameterSet, TimingInfo,
    VideoSignalType, VuiParameters, seq_parameter_set_rbsp,
};

use super::{Error, Picture};

#[derive(Default)]
pub struct Decoder {
    seq_parameter_sets: [Option<SeqParameterSet>; 32],
    pic_parameter_sets: Vec<Option<PicParameterSet>>,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn nal_unit(&mut self, data: &[u8]) -> Result<Vec<Picture>, Error> {
        let unit = nal_unit(data)?;
        match (unit.nal_unit_type, unit.nal_ref_idc) {
            (6 | 9..=12, 1..) => {
                return Err(Error::Invalid(
                    "7.4.1: nal_ref_idc is not 0 in a NAL unit of type 6, 9, 10, 11 or 12",
                ));
            }
            (5 | 7 | 8 | 13 | 15, 0) => {
                return Err(Error::Invalid(
                    "7.4.1: nal_ref_idc is 0 in a NAL unit of type 5, 7, 8, 13 or 15",
                ));
            }
            _ => {}
        }
        match unit.nal_unit_type {
            1 | 5 => {
                return Err(Error::Refused(
                    "7.3.2.8: slice_layer_without_partitioning_rbsp",
                ));
            }
            2..=4 => return Err(Error::Refused("7.3.2.9: slice data partitions")),
            6 => {
                sei_rbsp(&unit.rbsp)?;
            }
            7 => {
                let sps = seq_parameter_set_rbsp(&unit.rbsp)?;
                let id = usize::from(sps.seq_parameter_set_id);
                self.seq_parameter_sets[id] = Some(sps);
            }
            8 => {
                let pps = pic_parameter_set_rbsp(&unit.rbsp, |id| {
                    self.seq_parameter_sets[usize::from(id)].as_ref()
                })?;
                let id = usize::from(pps.pic_parameter_set_id);
                self.pic_parameter_sets.resize(256, None);
                self.pic_parameter_sets[id] = Some(pps);
            }
            9 => {
                access_unit_delimiter_rbsp(&unit.rbsp)?;
            }
            10 | 11 => end_rbsp(&unit.rbsp)?,
            12 => filler_data_rbsp(&unit.rbsp)?,
            _ => {}
        }
        Ok(Vec::new())
    }

    pub fn end_of_stream(&mut self) -> Vec<Picture> {
        Vec::new()
    }
}
