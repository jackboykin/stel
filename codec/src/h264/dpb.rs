use alloc::vec::Vec;

use super::super::Error;
use super::slice::MemoryManagementControlOperation;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Marking {
    #[default]
    Unused,
    ShortTerm,
    LongTerm,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub order_cnt: i32,
    pub marking: Marking,
    pub needed_for_output: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameBuffer {
    pub fields: [Field; 2],
    pub frame: bool,
    pub reference: bool,
    pub frame_num: u32,
    pub long_term_frame_idx: u32,
    pub non_existing: bool,
    pub first: usize,
}

impl FrameBuffer {
    pub fn is_empty(&self) -> bool {
        self.fields
            .iter()
            .all(|field| !field.needed_for_output && field.marking == Marking::Unused)
    }

    fn is_reference(&self) -> bool {
        self.fields
            .iter()
            .any(|field| field.marking != Marking::Unused)
    }

    pub(super) fn frame_num_wrap(&self, frame_num: u32, max_frame_num: u32) -> i64 {
        if self.frame_num > frame_num {
            i64::from(self.frame_num) - i64::from(max_frame_num)
        } else {
            i64::from(self.frame_num)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stored {
    pub slot: usize,
    pub fields: [bool; 2],
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Current {
    pub slot: usize,
    pub bottom_field_flag: Option<bool>,
    pub frame_num: u32,
    pub max_frame_num: u32,
}

impl Current {
    pub(super) fn fields(&self) -> [bool; 2] {
        match self.bottom_field_flag {
            None => [true, true],
            Some(bottom) => [!bottom, bottom],
        }
    }
}

pub(super) const FRAME_BUFFERS: usize = 17;

#[derive(Clone, Debug, Default)]
pub(super) struct Dpb {
    pub buffers: [FrameBuffer; FRAME_BUFFERS],
    pub size: usize,
    pub max_long_term_frame_idx: Option<u32>,
}

impl Dpb {
    fn fullness(&self) -> usize {
        self.buffers
            .iter()
            .filter(|buffer| !buffer.is_empty())
            .count()
    }

    pub(super) fn empty_slot(&self) -> usize {
        self.buffers
            .iter()
            .position(FrameBuffer::is_empty)
            .unwrap_or(FRAME_BUFFERS - 1)
    }

    pub(super) fn references(&self) -> usize {
        self.buffers
            .iter()
            .filter(|buffer| buffer.is_reference())
            .count()
    }

    pub(super) fn mark_all_unused(&mut self) {
        for field in self
            .buffers
            .iter_mut()
            .flat_map(|buffer| &mut buffer.fields)
        {
            field.marking = Marking::Unused;
        }
        self.max_long_term_frame_idx = None;
    }

    pub(super) fn clear(&mut self) {
        self.buffers = Default::default();
    }

    pub(super) fn bump(&mut self, output: &mut Vec<Stored>) -> bool {
        let first = self
            .buffers
            .iter()
            .enumerate()
            .flat_map(|(slot, buffer)| {
                buffer
                    .fields
                    .iter()
                    .filter(|field| field.needed_for_output)
                    .map(move |field| (field.order_cnt, slot))
            })
            .min();
        let Some((order_cnt, slot)) = first else {
            return false;
        };
        let buffer = &mut self.buffers[slot];
        let [top, bottom] = buffer.fields;
        let together = top.needed_for_output
            && bottom.needed_for_output
            && (buffer.frame || top.order_cnt == bottom.order_cnt);
        let fields = if together && (buffer.frame || buffer.reference) {
            [true, true]
        } else if together {
            [buffer.first == 0, buffer.first == 1]
        } else {
            let top_first = top.needed_for_output && top.order_cnt == order_cnt;
            [top_first, !top_first]
        };
        for (field, leaves) in buffer.fields.iter_mut().zip(fields) {
            field.needed_for_output &= !leaves;
        }
        output.push(Stored { slot, fields });
        true
    }

    pub(super) fn flush(&mut self, output: &mut Vec<Stored>) {
        while self.bump(output) {}
    }

    fn make_room(&mut self, output: &mut Vec<Stored>) -> Result<(), Error> {
        while self.fullness() >= self.size {
            if !self.bump(output) {
                return Err(Error::Invalid(
                    "8.2.5.1: more reference frames than the decoded picture buffer holds",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn sliding_window(
        &mut self,
        frame_num: u32,
        max_frame_num: u32,
        max_num_ref_frames: u32,
    ) -> Result<(), Error> {
        if self.references() != max_num_ref_frames.max(1) as usize {
            return Ok(());
        }
        let short_term = |buffer: &FrameBuffer| {
            buffer
                .fields
                .iter()
                .any(|field| field.marking == Marking::ShortTerm)
        };
        let oldest = self
            .buffers
            .iter_mut()
            .filter(|buffer| short_term(buffer))
            .min_by_key(|buffer| buffer.frame_num_wrap(frame_num, max_frame_num))
            .ok_or(Error::Invalid(
                "8.2.5.3: the sliding window has no short-term reference picture to drop",
            ))?;
        for field in &mut oldest.fields {
            if field.marking == Marking::ShortTerm {
                field.marking = Marking::Unused;
            }
        }
        Ok(())
    }

    pub(super) fn non_existing(
        &mut self,
        frame_num: u32,
        max_frame_num: u32,
        max_num_ref_frames: u32,
        order_cnt: [i32; 2],
        output: &mut Vec<Stored>,
    ) -> Result<(), Error> {
        self.sliding_window(frame_num, max_frame_num, max_num_ref_frames)?;
        self.make_room(output)?;
        self.buffers[self.empty_slot()] = FrameBuffer {
            fields: order_cnt.map(|order_cnt| Field {
                order_cnt,
                marking: Marking::ShortTerm,
                needed_for_output: false,
            }),
            frame: true,
            reference: true,
            frame_num,
            non_existing: true,
            ..FrameBuffer::default()
        };
        Ok(())
    }

    pub(super) fn named(
        &self,
        marking: Marking,
        number: i64,
        current: &Current,
    ) -> Option<(usize, [bool; 2])> {
        let (number, fields) = match current.bottom_field_flag {
            None => (number, [true, true]),
            Some(bottom) => {
                let bottom = bottom == (number.rem_euclid(2) == 1);
                (number.div_euclid(2), [!bottom, bottom])
            }
        };
        let slot = self.buffers.iter().position(|buffer| {
            let of_frame = match marking {
                Marking::LongTerm => i64::from(buffer.long_term_frame_idx),
                _ => buffer.frame_num_wrap(current.frame_num, current.max_frame_num),
            };
            of_frame == number
                && buffer
                    .fields
                    .iter()
                    .zip(fields)
                    .all(|(field, named)| !named || field.marking == marking)
        })?;
        Some((slot, fields))
    }

    fn assign_long_term_frame_idx(
        &mut self,
        slot: usize,
        long_term_frame_idx: u32,
    ) -> Result<(), Error> {
        if self
            .max_long_term_frame_idx
            .is_none_or(|max| long_term_frame_idx > max)
        {
            return Err(Error::Invalid(
                "7.4.3.3: long_term_frame_idx is over MaxLongTermFrameIdx",
            ));
        }
        for (at, buffer) in self.buffers.iter_mut().enumerate() {
            let long_term = buffer
                .fields
                .iter_mut()
                .filter(|field| field.marking == Marking::LongTerm);
            if at == slot {
                if buffer.long_term_frame_idx != long_term_frame_idx && long_term.count() > 0 {
                    return Err(Error::Invalid(
                        "7.4.3.3: the fields of a frame are given two long-term frame indices",
                    ));
                }
            } else if buffer.long_term_frame_idx == long_term_frame_idx {
                for field in long_term {
                    field.marking = Marking::Unused;
                }
            }
        }
        self.buffers[slot].long_term_frame_idx = long_term_frame_idx;
        Ok(())
    }

    pub(super) fn memory_management_control_operation(
        &mut self,
        operation: MemoryManagementControlOperation,
        current: &Current,
    ) -> Result<(), Error> {
        use MemoryManagementControlOperation as Operation;
        let pic_num_x = |difference_of_pic_nums_minus1: u32| {
            let curr_pic_num = match current.bottom_field_flag {
                None => i64::from(current.frame_num),
                Some(_) => 2 * i64::from(current.frame_num) + 1,
            };
            curr_pic_num - (i64::from(difference_of_pic_nums_minus1) + 1)
        };
        let mark = |dpb: &mut Self, (slot, fields): (usize, [bool; 2]), marking| {
            for (field, named) in dpb.buffers[slot].fields.iter_mut().zip(fields) {
                if named {
                    field.marking = marking;
                }
            }
        };
        match operation {
            Operation::ShortTermUnused {
                difference_of_pic_nums_minus1,
            } => {
                let named = self
                    .named(Marking::ShortTerm, pic_num_x(difference_of_pic_nums_minus1), current)
                    .ok_or(Error::Invalid(
                        "7.4.3.3: memory_management_control_operation 1 names no short-term reference picture",
                    ))?;
                mark(self, named, Marking::Unused);
            }
            Operation::LongTermUnused { long_term_pic_num } => {
                let named = self
                    .named(Marking::LongTerm, i64::from(long_term_pic_num), current)
                    .ok_or(Error::Invalid(
                        "7.4.3.3: memory_management_control_operation 2 names no long-term reference picture",
                    ))?;
                mark(self, named, Marking::Unused);
            }
            Operation::ShortTermToLongTerm {
                difference_of_pic_nums_minus1,
                long_term_frame_idx,
            } => {
                let named = self
                    .named(Marking::ShortTerm, pic_num_x(difference_of_pic_nums_minus1), current)
                    .filter(|&(slot, _)| !self.buffers[slot].non_existing)
                    .ok_or(Error::Invalid(
                        "7.4.3.3: memory_management_control_operation 3 names no short-term reference picture",
                    ))?;
                self.assign_long_term_frame_idx(named.0, long_term_frame_idx)?;
                mark(self, named, Marking::LongTerm);
            }
            Operation::MaxLongTermFrameIdx {
                max_long_term_frame_idx_plus1,
            } => {
                let past = self
                    .buffers
                    .iter_mut()
                    .filter(|buffer| buffer.long_term_frame_idx >= max_long_term_frame_idx_plus1)
                    .flat_map(|buffer| &mut buffer.fields)
                    .filter(|field| field.marking == Marking::LongTerm);
                for field in past {
                    field.marking = Marking::Unused;
                }
                self.max_long_term_frame_idx = max_long_term_frame_idx_plus1.checked_sub(1);
            }
            Operation::AllUnused => self.mark_all_unused(),
            Operation::CurrentToLongTerm {
                long_term_frame_idx,
            } => self.assign_long_term_frame_idx(current.slot, long_term_frame_idx)?,
        }
        Ok(())
    }

    pub(super) fn store(
        &mut self,
        current: &Current,
        order_cnt: [i32; 2],
        marking: Marking,
        output: &mut Vec<Stored>,
    ) -> Result<(), Error> {
        let fields = current.fields();
        let order_cnt_of = |at: usize| order_cnt[at];
        let first = (0..2).filter(|&at| fields[at]).map(order_cnt_of).min();
        if self.buffers[current.slot].is_empty() {
            if self.buffers[current.slot].reference {
                self.make_room(output)?;
            } else {
                while self.fullness() >= self.size {
                    let waiting = self
                        .buffers
                        .iter()
                        .flat_map(|buffer| &buffer.fields)
                        .filter(|field| field.needed_for_output)
                        .map(|field| field.order_cnt)
                        .min();
                    if waiting.is_none_or(|waiting| first < Some(waiting)) {
                        output.push(Stored {
                            slot: current.slot,
                            fields,
                        });
                        return Ok(());
                    }
                    self.bump(output);
                }
            }
        }
        for (at, field) in self.buffers[current.slot].fields.iter_mut().enumerate() {
            if fields[at] {
                *field = Field {
                    order_cnt: order_cnt[at],
                    marking,
                    needed_for_output: true,
                };
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::super::slice::MemoryManagementControlOperation as Operation;
    use super::{Current, Dpb, FrameBuffer, Marking, Stored};

    fn dpb(size: usize) -> Dpb {
        Dpb {
            size,
            max_long_term_frame_idx: Some(15),
            ..Dpb::default()
        }
    }

    fn picture(
        dpb: &mut Dpb,
        bottom_field_flag: Option<bool>,
        frame_num: u32,
        order_cnt: i32,
        marking: Marking,
        output: &mut Vec<Stored>,
    ) -> usize {
        let first = dpb.buffers.iter().position(|buffer| {
            !buffer.is_empty()
                && !buffer.frame
                && bottom_field_flag.is_some()
                && buffer.frame_num == frame_num
                && buffer.reference == (marking != Marking::Unused)
        });
        let slot = first.unwrap_or_else(|| {
            let slot = dpb.empty_slot();
            dpb.buffers[slot] = FrameBuffer {
                frame: bottom_field_flag.is_none(),
                reference: marking != Marking::Unused,
                frame_num,
                first: usize::from(bottom_field_flag == Some(true)),
                ..FrameBuffer::default()
            };
            slot
        });
        let current = Current {
            slot,
            bottom_field_flag,
            frame_num,
            max_frame_num: 16,
        };
        dpb.store(&current, [order_cnt, order_cnt + 1], marking, output)
            .unwrap();
        slot
    }

    fn slots(output: &[Stored]) -> Vec<usize> {
        output.iter().map(|output| output.slot).collect()
    }

    #[test]
    fn pictures_leave_in_output_order_as_room_is_needed() {
        let mut dpb = dpb(2);
        let mut output = Vec::new();
        let i = picture(&mut dpb, None, 0, 0, Marking::ShortTerm, &mut output);
        let p = picture(&mut dpb, None, 1, 8, Marking::ShortTerm, &mut output);
        assert_eq!(output, []);
        let b = picture(&mut dpb, None, 2, 4, Marking::Unused, &mut output);
        assert_eq!(slots(&output), [i, b]);
        assert!(dpb.buffers[b].is_empty());
        let b = picture(&mut dpb, None, 2, 6, Marking::Unused, &mut output);
        assert_eq!(slots(&output), [i, b, b]);
        dpb.flush(&mut output);
        assert_eq!(slots(&output), [i, b, b, p]);
        assert_eq!(dpb.fullness(), 2);
        dpb.mark_all_unused();
        assert_eq!(dpb.fullness(), 0);

        let mut dpb = self::dpb(3);
        let mut output = Vec::new();
        let i = picture(&mut dpb, None, 0, 0, Marking::ShortTerm, &mut output);
        let p = picture(&mut dpb, None, 1, 8, Marking::ShortTerm, &mut output);
        let b = picture(&mut dpb, None, 2, 4, Marking::Unused, &mut output);
        assert_eq!(output, []);
        let next = picture(&mut dpb, None, 2, 16, Marking::ShortTerm, &mut output);
        assert_eq!(slots(&output), [i, b]);
        dpb.flush(&mut output);
        assert_eq!(slots(&output), [i, b, p, next]);
    }

    #[test]
    fn the_sliding_window_drops_the_oldest_frame() {
        let mut dpb = dpb(4);
        let mut output = Vec::new();
        let slots: Vec<usize> = [14, 15, 0]
            .into_iter()
            .map(|frame_num| {
                picture(
                    &mut dpb,
                    None,
                    frame_num,
                    0,
                    Marking::ShortTerm,
                    &mut output,
                )
            })
            .collect();
        dpb.sliding_window(1, 16, 4).unwrap();
        assert_eq!(dpb.references(), 3);
        dpb.sliding_window(1, 16, 3).unwrap();
        assert_eq!(dpb.references(), 2);
        assert_eq!(dpb.buffers[slots[0]].fields[0].marking, Marking::Unused);
        for buffer in &mut dpb.buffers {
            for field in &mut buffer.fields {
                if field.marking == Marking::ShortTerm {
                    field.marking = Marking::LongTerm;
                }
            }
        }
        assert!(dpb.sliding_window(1, 16, 2).is_err());
    }

    #[test]
    fn a_field_is_named_by_its_frame_and_its_parity() {
        let mut dpb = dpb(4);
        let mut output = Vec::new();
        let top = picture(&mut dpb, Some(false), 3, 0, Marking::ShortTerm, &mut output);
        let bottom = picture(&mut dpb, Some(true), 3, 1, Marking::ShortTerm, &mut output);
        assert_eq!(top, bottom);
        let frame = picture(&mut dpb, None, 4, 4, Marking::ShortTerm, &mut output);
        let current = Current {
            slot: dpb.empty_slot(),
            bottom_field_flag: Some(false),
            frame_num: 5,
            max_frame_num: 16,
        };
        let operation = Operation::ShortTermToLongTerm {
            difference_of_pic_nums_minus1: 4,
            long_term_frame_idx: 2,
        };
        dpb.memory_management_control_operation(operation, &current)
            .unwrap();
        let markings = dpb.buffers[top].fields.map(|field| field.marking);
        assert_eq!(markings, [Marking::ShortTerm, Marking::LongTerm]);
        for operation in [
            Operation::LongTermUnused {
                long_term_pic_num: 4,
            },
            Operation::ShortTermUnused {
                difference_of_pic_nums_minus1: 1,
            },
        ] {
            dpb.memory_management_control_operation(operation, &current)
                .unwrap();
        }
        let markings = dpb.buffers[top].fields.map(|field| field.marking);
        assert_eq!(markings, [Marking::ShortTerm, Marking::Unused]);
        let markings = dpb.buffers[frame].fields.map(|field| field.marking);
        assert_eq!(markings, [Marking::Unused, Marking::ShortTerm]);
        assert!(
            dpb.memory_management_control_operation(operation, &current)
                .is_err()
        );
        dpb.flush(&mut output);
        assert_eq!(
            output,
            [
                Stored {
                    slot: top,
                    fields: [true, false]
                },
                Stored {
                    slot: top,
                    fields: [false, true]
                },
                Stored {
                    slot: frame,
                    fields: [true, true]
                },
            ]
        );
    }
}
