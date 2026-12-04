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

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::super::dpb::{Current, Dpb, Field, FrameBuffer, Marking, Stored};
    use super::super::slice::{ModificationOfPicNums, SliceHeader};

    fn header(
        slice_type: u8,
        num_ref_idx_active_minus1: [Option<u8>; 2],
        ref_pic_list_modification: [alloc::vec::Vec<ModificationOfPicNums>; 2],
    ) -> SliceHeader {
        SliceHeader {
            first_mb_in_slice: 0,
            slice_type,
            pic_parameter_set_id: 0,
            colour_plane_id: None,
            frame_num: 0,
            bottom_field_flag: None,
            idr_pic_id: None,
            pic_order_cnt_lsb: 0,
            delta_pic_order_cnt_bottom: 0,
            delta_pic_order_cnt: [0; 2],
            redundant_pic_cnt: 0,
            direct_spatial_mv_pred_flag: None,
            num_ref_idx_active_minus1,
            ref_pic_list_modification,
            pred_weight_table: None,
            dec_ref_pic_marking: None,
            cabac_init_idc: None,
            slice_qp_delta: 0,
            sp_for_switch_flag: None,
            slice_qs_delta: None,
            disable_deblocking_filter_idc: 0,
            slice_alpha_c0_offset_div2: 0,
            slice_beta_offset_div2: 0,
            slice_group_change_cycle: None,
        }
    }

    fn frame(slot: usize) -> Stored {
        Stored {
            slot,
            fields: [true, true],
        }
    }

    fn short_term_frame(frame_num: u32, order_cnt: i32) -> FrameBuffer {
        FrameBuffer {
            fields: [Field {
                order_cnt,
                marking: Marking::ShortTerm,
                needed_for_output: false,
            }; 2],
            frame: true,
            reference: true,
            frame_num,
            ..FrameBuffer::default()
        }
    }

    fn long_term_frame(long_term_frame_idx: u32) -> FrameBuffer {
        FrameBuffer {
            fields: [Field {
                order_cnt: 0,
                marking: Marking::LongTerm,
                needed_for_output: false,
            }; 2],
            frame: true,
            reference: true,
            long_term_frame_idx,
            ..FrameBuffer::default()
        }
    }

    #[test]
    fn p_frame_list_orders_by_pic_num_then_long_term_and_modifies() {
        let mut dpb = Dpb::default();
        dpb.buffers[0] = short_term_frame(15, 0);
        dpb.buffers[1] = short_term_frame(1, 0);
        dpb.buffers[2] = short_term_frame(0, 0);
        dpb.buffers[3] = long_term_frame(2);
        dpb.buffers[4] = long_term_frame(0);
        dpb.buffers[5].fields[0].marking = Marking::ShortTerm;
        dpb.buffers[5].frame_num = 2;

        let current = Current {
            slot: 6,
            bottom_field_flag: None,
            frame_num: 2,
            max_frame_num: 16,
        };
        let lists = dpb
            .ref_pic_lists(
                &current,
                0,
                false,
                &header(0, [Some(5), None], [vec![], vec![]]),
            )
            .unwrap();
        assert_eq!(
            lists[0],
            vec![
                Some(frame(1)),
                Some(frame(2)),
                Some(frame(0)),
                Some(frame(4)),
                Some(frame(3)),
                None,
            ]
        );
        assert!(lists[1].is_empty());

        let mods = vec![
            ModificationOfPicNums::Subtract {
                abs_diff_pic_num_minus1: 2,
            },
            ModificationOfPicNums::LongTerm {
                long_term_pic_num: 2,
            },
            ModificationOfPicNums::Add {
                abs_diff_pic_num_minus1: 0,
            },
        ];
        let lists = dpb
            .ref_pic_lists(
                &current,
                0,
                false,
                &header(0, [Some(3), None], [mods, vec![]]),
            )
            .unwrap();
        assert_eq!(
            lists[0],
            vec![
                Some(frame(0)),
                Some(frame(3)),
                Some(frame(2)),
                Some(frame(1))
            ]
        );
    }

    #[test]
    fn p_field_list_alternates_starting_with_current_parity() {
        let mut dpb = Dpb::default();
        dpb.buffers[0] = short_term_frame(1, 0);
        dpb.buffers[1] = short_term_frame(2, 0);
        dpb.buffers[2].fields[0].marking = Marking::ShortTerm;
        dpb.buffers[2].frame_num = 3;
        let current = Current {
            slot: 2,
            bottom_field_flag: Some(true),
            frame_num: 3,
            max_frame_num: 16,
        };
        let lists = dpb
            .ref_pic_lists(
                &current,
                0,
                false,
                &header(0, [Some(4), None], [vec![], vec![]]),
            )
            .unwrap();
        let top = |slot| {
            Some(Stored {
                slot,
                fields: [true, false],
            })
        };
        let bot = |slot| {
            Some(Stored {
                slot,
                fields: [false, true],
            })
        };
        assert_eq!(lists[0], vec![bot(1), top(2), bot(0), top(1), top(0)]);
    }

    #[test]
    fn b_frame_lists_order_by_poc_and_swap_when_identical() {
        let mut dpb = Dpb::default();
        dpb.buffers[0] = short_term_frame(0, 2);
        dpb.buffers[1] = short_term_frame(1, 6);
        dpb.buffers[2] = short_term_frame(2, 10);
        dpb.buffers[3] = short_term_frame(3, 14);
        let current = Current {
            slot: 4,
            bottom_field_flag: None,
            frame_num: 4,
            max_frame_num: 16,
        };
        let h = header(1, [Some(3), Some(3)], [vec![], vec![]]);
        let lists = dpb.ref_pic_lists(&current, 8, false, &h).unwrap();
        assert_eq!(
            lists[0],
            vec![
                Some(frame(1)),
                Some(frame(0)),
                Some(frame(2)),
                Some(frame(3))
            ]
        );
        assert_eq!(
            lists[1],
            vec![
                Some(frame(2)),
                Some(frame(3)),
                Some(frame(1)),
                Some(frame(0))
            ]
        );

        let lists = dpb.ref_pic_lists(&current, 20, false, &h).unwrap();
        assert_eq!(
            lists[0],
            vec![
                Some(frame(3)),
                Some(frame(2)),
                Some(frame(1)),
                Some(frame(0))
            ]
        );
        assert_eq!(
            lists[1],
            vec![
                Some(frame(2)),
                Some(frame(3)),
                Some(frame(1)),
                Some(frame(0))
            ]
        );
    }
}
