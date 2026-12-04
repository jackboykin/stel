use alloc::vec::Vec;

use super::super::Error;
use super::dpb::{Current, Dpb, FrameBuffer, Marking, Stored};
use super::slice::{ModificationOfPicNums, SliceHeader, SliceType};

impl Dpb {
    pub(super) fn ref_pic_lists(
        &self,
        current: &Current,
        order_cnt: i32,
        order_cnt_type_0: bool,
        header: &SliceHeader,
    ) -> Result<[Vec<Option<Stored>>; 2], Error> {
        let b = header.slice_type() == SliceType::B;
        let mut lists = [0, 1].map(|x| match header.num_ref_idx_active_minus1[x] {
            Some(_) => self.initial(current, b.then_some((x, order_cnt)), order_cnt_type_0),
            None => Vec::new(),
        });
        if lists[1].len() > 1 && lists[1] == lists[0] {
            lists[1].swap(0, 1);
        }
        let mut modified = [Vec::new(), Vec::new()];
        for (x, initial) in lists.into_iter().enumerate() {
            let Some(num_ref_idx_active_minus1) = header.num_ref_idx_active_minus1[x] else {
                continue;
            };
            if initial.is_empty() {
                return Err(Error::Invalid(
                    "8.2.4.2: a P, SP or B slice with no reference picture",
                ));
            }
            let mut list: Vec<_> = initial.into_iter().map(Some).collect();
            list.resize(usize::from(num_ref_idx_active_minus1) + 1, None);
            self.modify(&mut list, &header.ref_pic_list_modification[x], current)?;
            modified[x] = list;
        }
        Ok(modified)
    }

    fn initial(
        &self,
        current: &Current,
        b: Option<(usize, i32)>,
        order_cnt_type_0: bool,
    ) -> Vec<Stored> {
        let field = current.bottom_field_flag;
        let marked = |buffer: &FrameBuffer, marking: Marking| {
            let mut fields = buffer.fields.iter().map(|field| field.marking == marking);
            match field {
                None => fields.all(|marked| marked),
                Some(_) => fields.any(|marked| marked),
            }
        };
        let key = |buffer: &FrameBuffer| {
            let Some((x, current_order_cnt)) = b else {
                return (
                    false,
                    -buffer.frame_num_wrap(current.frame_num, current.max_frame_num),
                );
            };
            let short_term = buffer
                .fields
                .iter()
                .filter(|field| field.marking == Marking::ShortTerm);
            let order_cnt = short_term.map(|field| field.order_cnt).min().unwrap_or(0);
            let first = match x {
                0 => {
                    order_cnt < current_order_cnt
                        || (field.is_some() && order_cnt == current_order_cnt)
                }
                _ => order_cnt > current_order_cnt,
            };
            let distance = (i64::from(order_cnt) - i64::from(current_order_cnt)).abs();
            (!first, distance)
        };
        let slots = |marking: Marking| {
            let buffers = self.buffers.iter().enumerate();
            buffers
                .filter(move |(_, buffer)| marked(buffer, marking))
                .map(|(slot, _)| slot)
        };
        let mut short_term: Vec<usize> = slots(Marking::ShortTerm)
            .filter(|&slot| !(b.is_some() && order_cnt_type_0 && self.buffers[slot].non_existing))
            .collect();
        short_term.sort_by_key(|&slot| key(&self.buffers[slot]));
        let mut long_term: Vec<usize> = slots(Marking::LongTerm).collect();
        long_term.sort_by_key(|&slot| self.buffers[slot].long_term_frame_idx);
        let groups = [
            (short_term, Marking::ShortTerm),
            (long_term, Marking::LongTerm),
        ];
        let lists = groups
            .into_iter()
            .flat_map(|(frames, marking)| match field {
                None => {
                    let fields = [true; 2];
                    frames
                        .into_iter()
                        .map(|slot| Stored { slot, fields })
                        .collect()
                }
                Some(bottom) => self.fields_of(&frames, marking, usize::from(bottom)),
            });
        lists.collect()
    }

    fn fields_of(&self, frames: &[usize], marking: Marking, parity: usize) -> Vec<Stored> {
        let of = |parity: usize| {
            let marked = frames
                .iter()
                .filter(move |&&slot| self.buffers[slot].fields[parity].marking == marking);
            marked.map(move |&slot| Stored {
                slot,
                fields: [parity == 0, parity == 1],
            })
        };
        let (mut same, mut other) = (of(parity), of(1 - parity));
        let mut fields = Vec::new();
        loop {
            match (same.next(), other.next()) {
                (None, None) => return fields,
                (Some(same), Some(other)) => fields.extend([same, other]),
                (one, another) => fields.extend(one.or(another)),
            }
        }
    }

    fn modify(
        &self,
        list: &mut Vec<Option<Stored>>,
        modifications: &[ModificationOfPicNums],
        current: &Current,
    ) -> Result<(), Error> {
        let field = i64::from(current.bottom_field_flag.is_some());
        let max_pic_num = i64::from(current.max_frame_num) * (1 + field);
        let curr_pic_num = i64::from(current.frame_num) * (1 + field) + field;
        let mut pic_num_pred = curr_pic_num;
        let entries = list.len();
        for (ref_idx, &modification) in modifications.iter().enumerate() {
            let mut short_term = |difference: i64| {
                pic_num_pred = (pic_num_pred + difference).rem_euclid(max_pic_num);
                let wraps = pic_num_pred > curr_pic_num;
                pic_num_pred - if wraps { max_pic_num } else { 0 }
            };
            let (marking, number) = match modification {
                ModificationOfPicNums::Subtract {
                    abs_diff_pic_num_minus1,
                } => (
                    Marking::ShortTerm,
                    short_term(-i64::from(abs_diff_pic_num_minus1) - 1),
                ),
                ModificationOfPicNums::Add {
                    abs_diff_pic_num_minus1,
                } => (
                    Marking::ShortTerm,
                    short_term(i64::from(abs_diff_pic_num_minus1) + 1),
                ),
                ModificationOfPicNums::LongTerm { long_term_pic_num } => {
                    (Marking::LongTerm, i64::from(long_term_pic_num))
                }
            };
            let named = self.named(marking, number, current);
            let named = named.filter(|&(slot, _)| !self.buffers[slot].non_existing);
            let (Some((slot, fields)), true) = (named, ref_idx < entries) else {
                return Err(Error::Invalid(
                    "8.2.4.3: a reference picture list is modified with what is no reference picture, or more often than it has entries",
                ));
            };
            let picture = Some(Stored { slot, fields });
            let mut at = 0;
            list.retain(|&entry| {
                at += 1;
                at <= ref_idx || entry != picture
            });
            list.insert(ref_idx, picture);
            list.truncate(entries);
        }
        Ok(())
    }
}
