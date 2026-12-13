use alloc::vec::Vec;

use super::super::Error;
use super::delimiters::{access_unit_delimiter_rbsp, end_rbsp, filler_data_rbsp};
use super::dpb::{Current, Dpb, FrameBuffer, Marking, Stored};
use super::nal::{NalUnit, nal_unit};
use super::order_cnt::{Carried, Coded, after_all_unused, pic_order_cnt};
use super::pps::{PicParameterSet, pic_parameter_set_id, pic_parameter_set_rbsp};
use super::rbsp::Rbsp;
use super::sei::sei_rbsp;
use super::slice::{DecRefPicMarking, MemoryManagementControlOperation, SliceHeader, slice_header};
use super::sps::{PicOrderCntType, SeqParameterSet, seq_parameter_set_rbsp};

#[derive(Default)]
struct ParameterSets {
    seq: [Option<SeqParameterSet>; 32],
    pic: Vec<Option<Vec<u8>>>,
    active: Option<PicParameterSet>,
}

impl ParameterSets {
    fn activate(&mut self, id: u8) -> Result<(&PicParameterSet, &SeqParameterSet), Error> {
        let seq_parameter_set = |id: u8| self.seq[usize::from(id)].as_ref();
        let pps = match self.active.take() {
            Some(pps) if pps.pic_parameter_set_id == id => pps,
            _ => {
                let data = self
                    .pic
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
}

struct CurrentPicture {
    header: SliceHeader,
    reference: bool,
    slot: usize,
    order_cnt: [i32; 2],
    carried: Carried,
    second_field: bool,
    slice_types: u8,
    one_slice_type: bool,
}

impl CurrentPicture {
    fn ends_before(&self, header: &SliceHeader, reference: bool) -> bool {
        let first = &self.header;
        first.frame_num != header.frame_num
            || first.pic_parameter_set_id != header.pic_parameter_set_id
            || first.bottom_field_flag != header.bottom_field_flag
            || self.reference != reference
            || first.pic_order_cnt_lsb != header.pic_order_cnt_lsb
            || first.delta_pic_order_cnt_bottom != header.delta_pic_order_cnt_bottom
            || first.delta_pic_order_cnt != header.delta_pic_order_cnt
            || first.idr_pic_id != header.idr_pic_id
    }

    fn slice(&mut self, header: &SliceHeader) -> Result<(), Error> {
        let first = &self.header;
        let same = |a: Option<_>, b: Option<_>| a.is_none() || b.is_none() || a == b;
        if first.dec_ref_pic_marking != header.dec_ref_pic_marking
            || !same(first.sp_for_switch_flag, header.sp_for_switch_flag)
            || first.slice_group_change_cycle != header.slice_group_change_cycle
        {
            return Err(Error::Invalid(
                "7.4.3: the slice headers of a picture differ where they shall not",
            ));
        }
        self.slice_types |= 1 << (header.slice_type % 5);
        self.one_slice_type |= header.slice_type >= 5;
        if self.one_slice_type && self.slice_types.count_ones() > 1 {
            return Err(Error::Invalid(
                "7.4.3: a slice_type of 5 to 9 in a picture with slices of another type",
            ));
        }
        Ok(())
    }
}

struct Previous {
    slot: usize,
    bottom_field_flag: Option<bool>,
    frame_num: u32,
    reference: bool,
    second_field: bool,
    idr_pic_id: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slice {
    pub slot: usize,
    pub first: bool,
    pub header: SliceHeader,
    pub rbsp: Vec<u8>,
    pub slice_data: usize,
    pub ref_pic_list: [Vec<Option<Stored>>; 2],
    pub order_cnt: i32,
    pub field_order_cnt: [i32; 2],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub ended: bool,
    pub output: Vec<Stored>,
    pub slice: Option<Slice>,
}

/// A frame buffer with a field marked as used for reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reference {
    pub slot: usize,
    pub fields: [bool; 2],
    pub long_term: bool,
    /// `LongTermFrameIdx` of a long-term reference.
    pub frame_num: u32,
    pub order_cnt: [i32; 2],
    pub non_existing: bool,
}

#[derive(Default)]
pub struct Pictures {
    parameter_sets: ParameterSets,
    sequence: Option<SeqParameterSet>,
    dpb: Dpb,
    current: Option<CurrentPicture>,
    previous: Option<Previous>,
    carried: Carried,
    prev_ref_frame_num: u32,
    sequence_ended: bool,
    stream_ended: bool,
}

impl Pictures {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn frame_buffers(&self) -> &[FrameBuffer] {
        &self.dpb.buffers
    }

    pub fn references(&self) -> impl Iterator<Item = Reference> + '_ {
        let buffers = self.dpb.buffers.iter().enumerate();
        buffers.filter_map(|(slot, buffer)| {
            let fields = buffer.fields.map(|f| f.marking != Marking::Unused);
            let long_term = buffer.fields.iter().any(|f| f.marking == Marking::LongTerm);
            (fields != [false; 2]).then_some(Reference {
                slot,
                fields,
                long_term,
                frame_num: if long_term {
                    buffer.long_term_frame_idx
                } else {
                    buffer.frame_num
                },
                order_cnt: buffer.fields.map(|f| f.order_cnt),
                non_existing: buffer.non_existing,
            })
        })
    }

    pub fn seq_parameter_set(&self) -> Option<&SeqParameterSet> {
        self.sequence.as_ref()
    }

    pub fn pic_parameter_set(&self) -> Option<&PicParameterSet> {
        self.parameter_sets.active.as_ref()
    }

    pub fn nal_unit(&mut self, data: &[u8]) -> Result<Step, Error> {
        let unit = nal_unit(data)?;
        if self.stream_ended {
            return Err(Error::Invalid(
                "7.4.1.2.2: a NAL unit after the end of stream NAL unit",
            ));
        }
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
        let mut step = Step::default();
        if matches!(unit.nal_unit_type, 6..=11 | 14..=18) {
            step.ended = self.end_picture(&mut step.output)?;
        }
        match unit.nal_unit_type {
            1 | 5 => return self.slice(unit, step),
            2..=4 => return Err(Error::Refused("7.3.2.9: slice data partitions")),
            6 => {
                sei_rbsp(&unit.rbsp)?;
            }
            7 => {
                let sps = seq_parameter_set_rbsp(&unit.rbsp)?;
                let id = usize::from(sps.seq_parameter_set_id);
                self.parameter_sets.seq[id] = Some(sps);
                self.parameter_sets.active = None;
            }
            8 => {
                let id = usize::from(pic_parameter_set_id(&unit.rbsp)?);
                self.parameter_sets.pic.resize(256, None);
                self.parameter_sets.pic[id] = Some(unit.rbsp);
                self.parameter_sets.active = None;
            }
            9 => {
                access_unit_delimiter_rbsp(&unit.rbsp)?;
            }
            10 => {
                end_rbsp(&unit.rbsp)?;
                self.sequence_ended = true;
            }
            11 => {
                end_rbsp(&unit.rbsp)?;
                self.stream_ended = true;
            }
            12 => filler_data_rbsp(&unit.rbsp)?,
            _ => {}
        }
        Ok(step)
    }

    pub fn end_of_stream(&mut self) -> Result<Vec<Stored>, Error> {
        let mut output = Vec::new();
        self.end_picture(&mut output)?;
        self.dpb.flush(&mut output);
        Ok(output)
    }

    fn slice(&mut self, unit: NalUnit, mut step: Step) -> Result<Step, Error> {
        let mut rbsp = Rbsp::new(&unit.rbsp)?;
        let parameter_sets = &mut self.parameter_sets;
        let header = slice_header(&mut rbsp, unit.nal_ref_idc, unit.nal_unit_type, |id| {
            parameter_sets.activate(id)
        })?;
        let slice_data = rbsp.position();
        if header.redundant_pic_cnt > 0 {
            return Ok(step);
        }
        let reference = unit.nal_ref_idc != 0;
        let first = match &mut self.current {
            Some(current) if !current.ends_before(&header, reference) => {
                current.slice(&header)?;
                false
            }
            _ => {
                step.ended = self.end_picture(&mut step.output)?;
                self.begin_picture(header.clone(), reference, &mut step.output)?;
                true
            }
        };
        let (Some(picture), Some(sps)) = (&self.current, &self.sequence) else {
            return Ok(step);
        };
        let current = Current {
            slot: picture.slot,
            bottom_field_flag: header.bottom_field_flag,
            frame_num: header.frame_num.into(),
            max_frame_num: 1 << (sps.log2_max_frame_num_minus4 + 4),
        };
        let [top, bottom] = picture.order_cnt;
        let order_cnt = match header.bottom_field_flag {
            None => top.min(bottom),
            Some(false) => top,
            Some(true) => bottom,
        };
        let order_cnt_type_0 = matches!(sps.pic_order_cnt_type, PicOrderCntType::Type0 { .. });
        let ref_pic_list =
            self.dpb
                .ref_pic_lists(&current, order_cnt, order_cnt_type_0, &header)?;
        step.slice = Some(Slice {
            slot: picture.slot,
            first,
            header,
            rbsp: unit.rbsp,
            slice_data,
            ref_pic_list,
            order_cnt,
            field_order_cnt: picture.order_cnt,
        });
        Ok(step)
    }

    fn begin_picture(
        &mut self,
        header: SliceHeader,
        reference: bool,
        output: &mut Vec<Stored>,
    ) -> Result<(), Error> {
        let (_, sps) = self.parameter_sets.activate(header.pic_parameter_set_id)?;
        let idr_pic_flag = header.idr_pic_id.is_some();
        let frame_num = u32::from(header.frame_num);
        let max_frame_num = 1 << (sps.log2_max_frame_num_minus4 + 4);
        let mut previous = self.previous.take();

        if idr_pic_flag {
            if previous.as_ref().and_then(|previous| previous.idr_pic_id) == header.idr_pic_id {
                return Err(Error::Invalid(
                    "7.4.3: two IDR pictures one after the other with one idr_pic_id",
                ));
            }
            #[derive(PartialEq, Eq)]
            struct SequenceShape {
                width_in_mbs: u32,
                height_in_mbs: u32,
                max_dec_frame_buffering: u32,
            }
            let size = |sps: &SeqParameterSet| SequenceShape {
                width_in_mbs: sps.pic_width_in_mbs(),
                height_in_mbs: sps.frame_height_in_mbs(),
                max_dec_frame_buffering: sps.max_dec_frame_buffering(),
            };
            let no_output_of_prior_pics_flag = matches!(
                header.dec_ref_pic_marking,
                Some(DecRefPicMarking::Idr {
                    no_output_of_prior_pics_flag: true,
                    ..
                })
            ) || self
                .sequence
                .as_ref()
                .is_some_and(|before| size(before) != size(sps));
            self.dpb.mark_all_unused();
            if no_output_of_prior_pics_flag {
                self.dpb.clear();
            } else {
                self.dpb.flush(output);
            }
            if self.sequence.as_ref() != Some(sps) {
                self.sequence = Some(sps.clone());
            }
            self.dpb.size = sps.max_dpb_frames() as usize;
            self.prev_ref_frame_num = 0;
        } else {
            if self.sequence.is_none() {
                return Err(Error::Invalid(
                    "7.4.1.2.2: the first access unit is not an IDR access unit",
                ));
            }
            if self.sequence_ended {
                return Err(Error::Invalid(
                    "7.4.1.2.2: no IDR access unit after an end of sequence NAL unit",
                ));
            }
            if self.sequence.as_ref() != Some(sps) {
                return Err(Error::Invalid(
                    "7.4.1.2.1: the sequence parameter set changes inside a coded video sequence",
                ));
            }
        }
        self.sequence_ended = false;

        if !idr_pic_flag && frame_num == self.prev_ref_frame_num {
            let second_field = previous.as_ref().is_some_and(|previous| {
                previous.reference
                    && reference
                    && header.bottom_field_flag.is_some()
                    && previous.bottom_field_flag == header.bottom_field_flag.map(|bottom| !bottom)
            });
            if !second_field {
                return Err(Error::Invalid(
                    "7.4.3: frame_num is PrevRefFrameNum in a picture that is not the second field of a reference frame",
                ));
            }
        } else if !idr_pic_flag {
            let mut unused_short_term_frame_num = (self.prev_ref_frame_num + 1) % max_frame_num;
            if unused_short_term_frame_num != frame_num {
                if !sps.gaps_in_frame_num_value_allowed_flag {
                    return Err(Error::Invalid(
                        "7.4.3: frame_num has a gap with gaps_in_frame_num_value_allowed_flag of 0",
                    ));
                }
                previous = None;
            }
            while unused_short_term_frame_num != frame_num {
                let mut order_cnt = [0; 2];
                if !matches!(sps.pic_order_cnt_type, PicOrderCntType::Type0 { .. }) {
                    let frame = Coded {
                        idr_pic_flag: false,
                        reference: true,
                        frame_num: unused_short_term_frame_num,
                        bottom_field_flag: None,
                        pic_order_cnt_lsb: 0,
                        delta_pic_order_cnt_bottom: 0,
                        delta_pic_order_cnt: [0; 2],
                    };
                    (order_cnt, self.carried) = pic_order_cnt(sps, &frame, &self.carried)?;
                }
                self.dpb.non_existing(
                    unused_short_term_frame_num,
                    max_frame_num,
                    sps.max_num_ref_frames,
                    order_cnt,
                    output,
                )?;
                self.prev_ref_frame_num = unused_short_term_frame_num;
                unused_short_term_frame_num = (unused_short_term_frame_num + 1) % max_frame_num;
            }
        }

        let coded = Coded {
            idr_pic_flag,
            reference,
            frame_num,
            bottom_field_flag: header.bottom_field_flag,
            pic_order_cnt_lsb: header.pic_order_cnt_lsb,
            delta_pic_order_cnt_bottom: header.delta_pic_order_cnt_bottom,
            delta_pic_order_cnt: header.delta_pic_order_cnt,
        };
        let (order_cnt, carried) = pic_order_cnt(sps, &coded, &self.carried)?;

        let first_field = previous.filter(|previous| {
            header.bottom_field_flag.is_some()
                && previous.bottom_field_flag == header.bottom_field_flag.map(|bottom| !bottom)
                && !previous.second_field
                && previous.frame_num == frame_num
                && previous.reference == reference
                && !idr_pic_flag
                && !header.marks_all_unused()
        });
        let slot = match &first_field {
            Some(first) if !self.dpb.buffers[first.slot].is_empty() => first.slot,
            _ => {
                let slot = self.dpb.empty_slot();
                self.dpb.buffers[slot] = FrameBuffer {
                    frame: header.bottom_field_flag.is_none(),
                    reference,
                    frame_num,
                    first: usize::from(header.bottom_field_flag == Some(true)),
                    ..FrameBuffer::default()
                };
                slot
            }
        };
        let slice_type = header.slice_type;
        self.current = Some(CurrentPicture {
            header,
            reference,
            slot,
            order_cnt,
            carried,
            second_field: first_field.is_some(),
            slice_types: 1 << (slice_type % 5),
            one_slice_type: slice_type >= 5,
        });
        Ok(())
    }

    fn end_picture(&mut self, output: &mut Vec<Stored>) -> Result<bool, Error> {
        let (Some(picture), Some(sps)) = (self.current.take(), &self.sequence) else {
            return Ok(false);
        };
        let header = &picture.header;
        let current = Current {
            slot: picture.slot,
            bottom_field_flag: header.bottom_field_flag,
            frame_num: header.frame_num.into(),
            max_frame_num: 1 << (sps.log2_max_frame_num_minus4 + 4),
        };
        let (mut order_cnt, mut carried) = (picture.order_cnt, picture.carried);
        let mut marking = Marking::Unused;
        let mut all_unused = false;
        match &header.dec_ref_pic_marking {
            None => {}
            Some(DecRefPicMarking::Idr {
                long_term_reference_flag,
                ..
            }) => {
                marking = Marking::ShortTerm;
                if *long_term_reference_flag {
                    marking = Marking::LongTerm;
                    self.dpb.max_long_term_frame_idx = Some(0);
                    self.dpb.buffers[current.slot].long_term_frame_idx = 0;
                }
            }
            Some(DecRefPicMarking::SlidingWindow) => {
                marking = Marking::ShortTerm;
                let first_field = self.dpb.buffers[current.slot]
                    .fields
                    .iter()
                    .any(|field| field.marking == Marking::ShortTerm);
                if !(picture.second_field && first_field) {
                    self.dpb.sliding_window(
                        current.frame_num,
                        current.max_frame_num,
                        sps.max_num_ref_frames,
                    )?;
                }
            }
            Some(DecRefPicMarking::Adaptive(operations)) => {
                marking = Marking::ShortTerm;
                for &operation in operations {
                    self.dpb
                        .memory_management_control_operation(operation, &current)?;
                    match operation {
                        MemoryManagementControlOperation::AllUnused => all_unused = true,
                        MemoryManagementControlOperation::CurrentToLongTerm { .. } => {
                            marking = Marking::LongTerm;
                        }
                        _ => {}
                    }
                }
            }
        }
        if all_unused {
            (order_cnt, carried) = after_all_unused(order_cnt, header.bottom_field_flag);
            self.dpb.buffers[current.slot].frame_num = 0;
            self.dpb.flush(output);
        }
        if picture.reference {
            self.prev_ref_frame_num = if all_unused { 0 } else { current.frame_num };
            let buffer = &self.dpb.buffers[current.slot];
            let first_field = buffer
                .fields
                .iter()
                .any(|field| field.marking != Marking::Unused);
            if self.dpb.references() + usize::from(!first_field)
                > sps.max_num_ref_frames.max(1) as usize
            {
                return Err(Error::Invalid(
                    "8.2.5.1: more reference frames than max_num_ref_frames",
                ));
            }
        }
        self.dpb.store(&current, order_cnt, marking, output)?;
        self.carried = carried;
        self.previous = Some(Previous {
            slot: current.slot,
            bottom_field_flag: header.bottom_field_flag,
            frame_num: header.frame_num.into(),
            reference: picture.reference,
            second_field: picture.second_field,
            idr_pic_id: header.idr_pic_id,
        });
        Ok(true)
    }
}
