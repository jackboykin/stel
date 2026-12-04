mod byte_stream;
mod delimiters;
mod nal;
mod pps;
mod rbsp;
mod sei;
mod slice;
mod sps;
mod tables_defs;

use alloc::vec::Vec;

pub use byte_stream::{ByteStreamNalUnit, NalUnits, nal_units};
pub use delimiters::{access_unit_delimiter_rbsp, end_rbsp, filler_data_rbsp};
pub use nal::{NalUnit, nal_unit};
use pps::pic_parameter_set_id;
pub use pps::{PicParameterSet, SliceGroupMap, SliceGroups, pic_parameter_set_rbsp};
use rbsp::Rbsp;
pub use sei::{SeiMessage, sei_rbsp};
use slice::slice_header;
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
    seq_parameter_sets: [Option<SeqParameterSet>; 32],
    pic_parameter_sets: Vec<Option<Vec<u8>>>,
    active: Option<PicParameterSet>,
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
                let mut rbsp = Rbsp::new(&unit.rbsp)?;
                slice_header(&mut rbsp, unit.nal_ref_idc, unit.nal_unit_type, |id| {
                    self.parameter_sets(id)
                })?;
                return Err(Error::Refused("7.3.4: slice_data"));
            }
            2..=4 => return Err(Error::Refused("7.3.2.9: slice data partitions")),
            6 => {
                sei_rbsp(&unit.rbsp)?;
            }
            7 => {
                let sps = seq_parameter_set_rbsp(&unit.rbsp)?;
                let id = usize::from(sps.seq_parameter_set_id);
                self.seq_parameter_sets[id] = Some(sps);
                self.active = None;
            }
            8 => {
                let id = usize::from(pic_parameter_set_id(&unit.rbsp)?);
                self.pic_parameter_sets.resize(256, None);
                self.pic_parameter_sets[id] = Some(unit.rbsp);
                self.active = None;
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

    fn parameter_sets(&mut self, id: u8) -> Result<(&PicParameterSet, &SeqParameterSet), Error> {
        let seq_parameter_set = |id: u8| self.seq_parameter_sets[usize::from(id)].as_ref();
        let pps = match self.active.take() {
            Some(pps) if pps.pic_parameter_set_id == id => pps,
            _ => {
                let data = self
                    .pic_parameter_sets
                    .get(usize::from(id))
                    .and_then(Option::as_deref)
                    .ok_or(Error::Invalid(
                        "7.4.1.2.1: a slice names a picture parameter set that was not received",
                    ))?;
                pic_parameter_set_rbsp(data, seq_parameter_set)?
            }
        };
        let pps = self.active.insert(pps);
        let sps = seq_parameter_set(pps.seq_parameter_set_id).ok_or(Error::Invalid(
            "7.4.1.2.1: a picture parameter set names a sequence parameter set that was not received",
        ))?;
        Ok((pps, sps))
    }

    pub fn end_of_stream(&mut self) -> Vec<Picture> {
        Vec::new()
    }
}
