use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

use super::super::bits::Bits;
use super::super::{Error, Plane};
use super::symbol::CdfState;
use super::syntax_defs::{
    ALTREF_FRAME, ALTREF2_FRAME, BWDREF_FRAME, CodedFrameHeader, FilmGrainParams, GOLDEN_FRAME,
    INTRA_ONLY_FRAME, KEY_FRAME, LAST_FRAME, LAST2_FRAME, LAST3_FRAME, MC_IDENTITY, NUM_REF_FRAMES,
    REFS_PER_FRAME, SEG_LVL_ALT_Q, SequenceHeader, WARPEDMODEL_PREC_BITS,
};

const SLOTS: usize = NUM_REF_FRAMES as usize;
pub(super) const PAST: Error =
    Error::Invalid("6.8.14: more tiles than MAX_TILE_COLS or MAX_TILE_ROWS");

pub(super) struct Syntax<'a, 'b> {
    pub(super) bits: &'a mut Bits<'b>,
    pub(super) sequence: &'a mut SequenceHeader,
    pub(super) frame: &'a mut CodedFrameHeader,
    pub(super) refs: &'a mut ReferenceStore,
    pub(super) operating_point: usize,
    pub(super) is_obu_frame: bool,
}

/// Persistent reference state held across frames (7.20, 7.21).
#[derive(Clone)]
pub(super) struct ReferenceStore {
    pub(super) slots: [RefSlot; SLOTS],
    has_prev_frame_id: bool,
}

#[derive(Clone)]
pub(super) struct RefSlot {
    pub(super) valid: bool,
    pub(super) shown_as_key: bool,
    pub(super) subsampling: (bool, bool),
    pub(super) bit_depth: i32,
    pub(super) order_hint: i32,
    pub(super) frame: Arc<CodedFrameHeader>,
    pub(super) saved_cdfs: Option<Arc<CdfState>>,
    pub(super) motion: Arc<RefMotionState>,
    pub(super) planes: Vec<Arc<Plane>>,
}

pub(super) struct RefMotionState {
    pub(super) mf_ref_frames: Vec<i8>,
    pub(super) mf_mvs: Vec<[i16; 2]>,
    pub(super) segment_ids: Vec<u8>,
}

impl Default for ReferenceStore {
    fn default() -> Self {
        Self {
            slots: core::array::from_fn(|_| RefSlot {
                valid: false,
                shown_as_key: false,
                subsampling: (false, false),
                bit_depth: 8,
                order_hint: 0,
                frame: Arc::new(CodedFrameHeader::ZERO),
                saved_cdfs: None,
                motion: Arc::new(RefMotionState {
                    mf_ref_frames: Vec::new(),
                    mf_mvs: Vec::new(),
                    segment_ids: Vec::new(),
                }),
                planes: Vec::new(),
            }),
            has_prev_frame_id: false,
        }
    }
}

impl ReferenceStore {
    /// 7.20
    pub(super) fn update_coded(
        &mut self,
        sequence: &SequenceHeader,
        frame: &CodedFrameHeader,
        cdfs: Box<CdfState>,
        motion: RefMotionState,
        planes: &[Arc<Plane>],
    ) {
        let saved = RefSlot {
            valid: true,
            shown_as_key: false,
            subsampling: (sequence.subsampling_x, sequence.subsampling_y),
            bit_depth: sequence.bit_depth,
            order_hint: frame.order_hint,
            frame: Arc::new(frame.clone()),
            saved_cdfs: Some(Arc::from(cdfs)),
            motion: Arc::new(motion),
            planes: planes.to_vec(),
        };
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if (frame.refresh_frame_flags >> i) & 1 != 0 {
                *slot = saved.clone();
            }
        }
    }

    pub(super) fn load_and_refresh_key(&mut self, frame: &mut CodedFrameHeader) {
        let shown = frame.frame_to_show_map_idx;
        let loaded = self.slots[shown as usize].clone();
        *frame = CodedFrameHeader {
            show_existing_frame: true,
            frame_to_show_map_idx: shown,
            refresh_frame_flags: frame.refresh_frame_flags,
            order_hint: loaded.order_hint,
            ..(*loaded.frame).clone()
        };
        self.slots.fill(loaded);
    }
}

fn rule(holds: bool, rule: &'static str) -> Result<(), Error> {
    if holds {
        Ok(())
    } else {
        Err(Error::Invalid(rule))
    }
}

impl SequenceHeader {
    pub(super) fn relative_dist(&self, a: i32, b: i32) -> i32 {
        if !self.enable_order_hint {
            return 0;
        }
        let diff = a - b;
        let m = 1 << (self.order_hint_bits - 1);
        (diff & (m - 1)) - (diff & m)
    }
}

impl Syntax<'_, '_> {
    pub(super) fn check_seq_profile(&self) -> Result<(), Error> {
        rule(
            self.sequence.seq_profile <= 2,
            "6.4.1: seq_profile is greater than 2",
        )
    }

    pub(super) fn check_reduced_still_picture_header(&self) -> Result<(), Error> {
        rule(
            self.sequence.still_picture || !self.sequence.reduced_still_picture_header,
            "6.4.1: reduced_still_picture_header is 1 where still_picture is 0",
        )
    }

    pub(super) fn check_operating_point_idc(&self, i: i32) -> Result<(), Error> {
        let (earlier, rest) = self.sequence.operating_point_idc.split_at(i as usize);
        rule(
            !earlier.contains(&rest[0]),
            "6.4.1: two operating points have one operating_point_idc",
        )
    }

    pub(super) fn check_color_config(&self) -> Result<(), Error> {
        let s = &self.sequence;
        rule(
            s.matrix_coefficients != MC_IDENTITY || !(s.subsampling_x || s.subsampling_y),
            "6.4.2: matrix_coefficients is MC_IDENTITY with chroma subsampled",
        )
    }

    pub(super) fn check_num_units_in_display_tick(&self) -> Result<(), Error> {
        rule(
            self.sequence.num_units_in_display_tick != 0,
            "6.4.3: num_units_in_display_tick is 0",
        )
    }

    pub(super) fn check_time_scale(&self) -> Result<(), Error> {
        rule(self.sequence.time_scale != 0, "6.4.3: time_scale is 0")
    }

    pub(super) fn check_num_ticks_per_picture_minus_1(&self) -> Result<(), Error> {
        rule(
            self.sequence.num_ticks_per_picture_minus_1 != u32::MAX,
            "6.4.3: num_ticks_per_picture_minus_1 is past (1 << 32) - 2",
        )
    }

    pub(super) fn check_num_units_in_decoding_tick(&self) -> Result<(), Error> {
        rule(
            self.sequence.num_units_in_decoding_tick != 0,
            "6.4.4: num_units_in_decoding_tick is 0",
        )
    }

    pub(super) fn choose_operating_point(&self) -> Result<i32, Error> {
        if self.operating_point > self.sequence.operating_points_cnt_minus_1 as usize {
            return Err(Error::Refused(
                "6.4.1: the sequence lacks the chosen operating point",
            ));
        }
        Ok(self.operating_point as i32)
    }
}

impl Syntax<'_, '_> {
    fn id_len(&self) -> i32 {
        self.sequence.additional_frame_id_length_minus_1
            + self.sequence.delta_frame_id_length_minus_2
            + 3
    }

    pub(super) fn check_additional_frame_id_length_minus_1(&self) -> Result<(), Error> {
        rule(self.id_len() <= 16, "6.8.2: idLen is greater than 16")
    }

    pub(super) fn check_show_existing_frame(&self) -> Result<(), Error> {
        rule(
            !(self.is_obu_frame && self.frame.show_existing_frame),
            "6.8.2: show_existing_frame is 1 in OBU_FRAME",
        )
    }

    pub(super) fn check_frame_to_show_map_idx(&mut self) -> Result<(), Error> {
        let slot = &mut self.refs.slots[self.frame.frame_to_show_map_idx as usize];
        rule(
            slot.frame.showable_frame,
            "6.8.2: show_existing_frame names a frame with showable_frame 0",
        )?;
        let again = slot.shown_as_key;
        slot.shown_as_key = slot.frame.frame_type == KEY_FRAME;
        rule(
            !again,
            "6.8.2: KEY_FRAME shown via show_existing_frame more than once",
        )
    }

    pub(super) fn check_display_frame_id(&self) -> Result<(), Error> {
        let slot = &self.refs.slots[self.frame.frame_to_show_map_idx as usize];
        rule(
            slot.valid && slot.frame.current_frame_id == self.frame.display_frame_id,
            "6.8.2: display_frame_id does not match a valid reference frame",
        )
    }

    pub(super) fn check_current_frame_id(&mut self) -> Result<(), Error> {
        let (id, previous) = (self.frame.current_frame_id, self.frame.prev_frame_id);
        let compared = core::mem::replace(&mut self.refs.has_prev_frame_id, true);
        if !compared || self.frame.frame_type == KEY_FRAME && self.frame.show_frame {
            return Ok(());
        }
        rule(id != previous, "6.8.2: current_frame_id equals PrevFrameID")?;
        rule(
            (id - previous).rem_euclid(1 << self.id_len()) < 1 << (self.id_len() - 1),
            "6.8.2: DiffFrameID is not below half range",
        )
    }

    pub(super) fn check_refresh_frame_flags(&self) -> Result<(), Error> {
        rule(
            self.frame.frame_type != INTRA_ONLY_FRAME || self.frame.refresh_frame_flags != 0xff,
            "6.8.2: INTRA_ONLY_FRAME has refresh_frame_flags 0xff",
        )
    }

    pub(super) fn check_frame_width_minus_1(&self) -> Result<(), Error> {
        rule(
            self.frame.frame_width_minus_1 <= self.sequence.max_frame_width_minus_1,
            "6.8.4: frame_width_minus_1 exceeds max_frame_width_minus_1",
        )
    }

    pub(super) fn check_frame_height_minus_1(&self) -> Result<(), Error> {
        rule(
            self.frame.frame_height_minus_1 <= self.sequence.max_frame_height_minus_1,
            "6.8.4: frame_height_minus_1 exceeds max_frame_height_minus_1",
        )
    }

    pub(super) fn check_read_interpolation_filter(&self) -> Result<(), Error> {
        let (s, f) = (&self.sequence, &self.frame);
        for (&idx, &expected) in f.ref_frame_idx.iter().zip(&f.expected_frame_id) {
            let slot = &self.refs.slots[idx as usize];
            rule(
                slot.valid,
                "6.8.2: ref_frame_idx names an invalid reference slot",
            )?;
            rule(
                (slot.bit_depth, slot.subsampling)
                    == (s.bit_depth, (s.subsampling_x, s.subsampling_y)),
                "6.8.2: reference frame does not match bit depth or subsampling",
            )?;
            rule(
                !s.frame_id_numbers_present_flag || expected == slot.frame.current_frame_id,
                "6.8.2: expectedFrameId does not match RefFrameId",
            )?;
            let (width, height) = (slot.frame.upscaled_width, slot.frame.frame_height);
            rule(
                2 * f.frame_width >= width
                    && 2 * f.frame_height >= height
                    && f.frame_width <= 16 * width
                    && f.frame_height <= 16 * height,
                "6.8.6: frame size is outside the reference scaling range",
            )?;
        }
        Ok(())
    }

    pub(super) fn check_context_update_tile_id(&self) -> Result<(), Error> {
        rule(
            self.frame.context_update_tile_id < self.frame.tile_cols * self.frame.tile_rows,
            "6.8.14: context_update_tile_id is not below TileCols * TileRows",
        )
    }

    pub(super) fn check_loop_filter_params(&self) -> Result<(), Error> {
        rule(
            !(self.frame.coded_lossless && self.frame.delta_q_present),
            "6.8.2: delta_q_present is 1 where CodedLossless is 1",
        )
    }

    pub(super) fn check_film_grain_params_ref_idx(&self) -> Result<(), Error> {
        let named = self.frame.film_grain.film_grain_params_ref_idx;
        rule(
            self.frame.ref_frame_idx.contains(&named),
            "6.8.20: film_grain_params_ref_idx is not in ref_frame_idx",
        )
    }

    pub(super) fn check_num_y_points(&self) -> Result<(), Error> {
        rule(
            self.frame.film_grain.num_y_points <= 14,
            "6.8.20: num_y_points is over 14",
        )
    }

    pub(super) fn check_num_cb_points(&self) -> Result<(), Error> {
        rule(
            self.frame.film_grain.num_cb_points <= 10,
            "6.8.20: num_cb_points is over 10",
        )
    }

    pub(super) fn check_num_cr_points(&self) -> Result<(), Error> {
        let (s, g) = (&self.sequence, &self.frame.film_grain);
        rule(g.num_cr_points <= 10, "6.8.20: num_cr_points is over 10")?;
        rule(
            !(s.subsampling_x && s.subsampling_y)
                || (g.num_cb_points == 0) == (g.num_cr_points == 0),
            "6.8.20: 4:2:0 film grain has points for only one chroma plane",
        )
    }

    pub(super) fn check_point_y_value(&self, i: i32) -> Result<(), Error> {
        rises(&self.frame.film_grain.point_y_value, i)
    }

    pub(super) fn check_point_cb_value(&self, i: i32) -> Result<(), Error> {
        rises(&self.frame.film_grain.point_cb_value, i)
    }

    pub(super) fn check_point_cr_value(&self, i: i32) -> Result<(), Error> {
        rises(&self.frame.film_grain.point_cr_value, i)
    }
}

fn rises(values: &[i32], i: i32) -> Result<(), Error> {
    rule(
        i == 0 || values[i as usize - 1] < values[i as usize],
        "6.8.20: film grain point values are not strictly increasing",
    )
}

impl Syntax<'_, '_> {
    pub(super) fn setup_past_independence(&mut self) -> Result<(), Error> {
        self.frame.feature_data = [[0; 8]; 8];
        self.frame.feature_enabled = [[false; 8]; 8];
        let one = 1 << WARPEDMODEL_PREC_BITS;
        self.frame.prev_gm_params = [[0, 0, one, 0, 0, one]; 8];
        self.frame.loop_filter_delta_enabled = true;
        self.frame.loop_filter_ref_deltas = [1, 0, 0, 0, -1, 0, -1, -1];
        self.frame.loop_filter_mode_deltas = [0; 2];
        Ok(())
    }

    pub(super) fn load_previous(&mut self) -> Result<(), Error> {
        let name = self.frame.ref_frame_idx[self.frame.primary_ref_frame as usize];
        let previous = &self.refs.slots[name as usize].frame;
        self.frame.prev_gm_params = previous.gm_params;
        self.frame.loop_filter_ref_deltas = previous.loop_filter_ref_deltas;
        self.frame.loop_filter_mode_deltas = previous.loop_filter_mode_deltas;
        self.frame.feature_enabled = previous.feature_enabled;
        self.frame.feature_data = previous.feature_data;
        Ok(())
    }

    pub(super) fn reset_grain_params(&mut self) -> Result<(), Error> {
        self.frame.film_grain = FilmGrainParams::ZERO;
        Ok(())
    }

    pub(super) fn load_grain_params(&mut self, idx: i32) -> Result<(), Error> {
        self.frame.film_grain = self.refs.slots[idx as usize].frame.film_grain.clone();
        Ok(())
    }

    pub(super) fn get_qindex(&self, _: i32, segment_id: i32) -> Result<i32, Error> {
        Ok(self
            .frame
            .qindex(self.frame.base_q_idx, segment_id as usize))
    }

    /// 7.8
    pub(super) fn set_frame_refs(&mut self) -> Result<(), Error> {
        let (last, gold) = (self.frame.last_frame_idx, self.frame.gold_frame_idx);
        let current = 1 << (self.sequence.order_hint_bits - 1);
        let hints: [i32; SLOTS] = core::array::from_fn(|i| {
            let hint = self.refs.slots[i].order_hint;
            current + self.sequence.relative_dist(hint, self.frame.order_hint)
        });
        rule(
            hints[last as usize] < current && hints[gold as usize] < current,
            "7.8: last or golden order hint is not before curFrameHint",
        )?;
        let mut used = [false; SLOTS];
        let mut names = [None; REFS_PER_FRAME as usize];
        let mut take = |ref_frame: i32, slot: Option<usize>| {
            let name = &mut names[(ref_frame - LAST_FRAME) as usize];
            if let (None, Some(slot)) = (&name, slot) {
                *name = Some(slot);
                used[slot] = true;
            }
            used
        };
        take(LAST_FRAME, Some(last as usize));
        let used = take(GOLDEN_FRAME, Some(gold as usize));
        let latest = |used: [bool; SLOTS], backward: bool| {
            let of = (0..SLOTS).filter(|&i| !used[i] && (hints[i] >= current) == backward);
            of.max_by_key(|&i| hints[i])
        };
        let earliest = |used: [bool; SLOTS]| {
            let of = (0..SLOTS).filter(|&i| !used[i] && hints[i] >= current);
            of.min_by_key(|&i| hints[i])
        };
        let used = take(ALTREF_FRAME, latest(used, true));
        let used = take(BWDREF_FRAME, earliest(used));
        let mut used = take(ALTREF2_FRAME, earliest(used));
        for ref_frame in [
            LAST2_FRAME,
            LAST3_FRAME,
            BWDREF_FRAME,
            ALTREF2_FRAME,
            ALTREF_FRAME,
        ] {
            used = take(ref_frame, latest(used, false));
        }
        let first = (0..SLOTS).min_by_key(|&i| hints[i]).unwrap_or(0);
        self.frame.ref_frame_idx = names.map(|name| name.unwrap_or(first) as i32);
        Ok(())
    }
}

impl CodedFrameHeader {
    pub(super) fn feature(&self, segment_id: usize, feature: usize) -> bool {
        self.segmentation_enabled && self.feature_enabled[segment_id][feature]
    }

    pub(super) fn qindex(&self, base: i32, segment_id: usize) -> i32 {
        let alt_q = SEG_LVL_ALT_Q as usize;
        if self.feature(segment_id, alt_q) {
            (base + self.feature_data[segment_id][alt_q]).clamp(0, 255)
        } else {
            base
        }
    }
}
