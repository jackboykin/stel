//! 7.9, 7.10, 7.19, 6.10.25: motion field estimation, MV stack, warp samples,
//! motion field storage, and MV validity.

use alloc::vec;
use alloc::vec::Vec;

use super::frame::{
    ALTREF_FRAME, ALTREF2_FRAME, BWDREF_FRAME, CodedFrameHeader, GOLDEN_FRAME, INTRA_ONLY_FRAME,
    KEY_FRAME, LAST_FRAME, LAST2_FRAME, ReferenceStore, TOTAL_REFS_PER_FRAME, TRANSLATION,
    get_relative_dist,
};
use super::sequence::SequenceHeader;
use super::tables_defs;
use super::tile::FrameDecodeState;

const MI_SIZE: i32 = 4;
const MI_SIZE_LOG2: i32 = 2;
pub(super) const NONE: i8 = -1;
pub(super) const INTRA_FRAME: i8 = 0;

const MFMV_STACK_SIZE: i32 = 3;
const MAX_FRAME_DISTANCE: i32 = 31;
const MAX_OFFSET_WIDTH: i32 = 8;
const MAX_OFFSET_HEIGHT: i32 = 0;
const REFMVS_LIMIT: i32 = (1 << 12) - 1;
const MAX_REF_MV_STACK_SIZE: usize = 8;
const REF_CAT_LEVEL: i32 = 640;
const MV_BORDER: i32 = 128;
const LEAST_SQUARES_SAMPLES_MAX: usize = 8;
const WARPEDMODEL_PREC_BITS: i32 = 16;
const INTRABC_DELAY_SB64: i32 = 4;

const GLOBALMV: u8 = 16;
const NEWMV: u8 = 17;
const NEAREST_NEWMV: u8 = 20;
const NEW_NEARESTMV: u8 = 21;
const NEAR_NEWMV: u8 = 22;
const NEW_NEARMV: u8 = 23;
const GLOBAL_GLOBALMV: u8 = 24;
const NEW_NEWMV: u8 = 25;

fn relative_dist(sequence: &SequenceHeader, a: u32, b: u32) -> i32 {
    get_relative_dist(a, b, sequence.enable_order_hint, sequence.order_hint_bits)
}

fn round2_signed_i64(x: i64, n: u32) -> i64 {
    if x >= 0 {
        (x + (1i64 << (n - 1))) >> n
    } else {
        -((-x + (1i64 << (n - 1))) >> n)
    }
}

/// 7.19: extracts odd-position motion field vectors at 8x8 granularity.
pub(super) fn motion_field_mv_storage(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    state: &FrameDecodeState,
) -> (Vec<i8>, Vec<[i16; 2]>) {
    let w8 = state.mi_cols >> 1;
    let h8 = state.mi_rows >> 1;
    let mut mf_refs = vec![NONE; w8 * h8];
    let mut mf_mvs = vec![[0i16; 2]; w8 * h8];
    for y8 in 0..h8 {
        let row = 2 * y8 + 1;
        for x8 in 0..w8 {
            let col = 2 * x8 + 1;
            let idx = row * state.stride + col;
            let dst = y8 * w8 + x8;
            for list in 0..2 {
                let r = state.ref_frames[idx][list];
                if r <= INTRA_FRAME {
                    continue;
                }
                let dist =
                    relative_dist(sequence, header.order_hints[r as usize], header.order_hint);
                if dist >= 0 {
                    continue;
                }
                let mv = state.mvs[idx][list];
                if i32::from(mv[0]).abs() <= REFMVS_LIMIT && i32::from(mv[1]).abs() <= REFMVS_LIMIT
                {
                    mf_refs[dst] = r;
                    mf_mvs[dst] = mv;
                }
            }
        }
    }
    (mf_refs, mf_mvs)
}

/// 7.9.1
pub(super) fn motion_field_estimation(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    refs: &ReferenceStore,
) -> [Vec<[i16; 2]>; TOTAL_REFS_PER_FRAME] {
    let w8 = (header.mi_cols as usize) >> 1;
    let h8 = (header.mi_rows as usize) >> 1;
    let mut mf_mvs = core::array::from_fn(|r| {
        if r >= LAST_FRAME {
            vec![[i16::MIN, i16::MIN]; w8 * h8]
        } else {
            Vec::new()
        }
    });
    if !header.use_ref_frame_mvs {
        return mf_mvs;
    }

    let last_idx = header.ref_frame_idx[0];
    let cur_gold = header.order_hints[GOLDEN_FRAME];
    let last_alt = refs.slots[last_idx].saved_order_hints[ALTREF_FRAME];
    if last_alt != cur_gold {
        project_ref(sequence, header, refs, &mut mf_mvs, LAST_FRAME, -1);
    }

    let mut ref_stamp = MFMV_STACK_SIZE - 2;
    let use_bwd = relative_dist(
        sequence,
        header.order_hints[BWDREF_FRAME],
        header.order_hint,
    ) > 0;
    if use_bwd && project_ref(sequence, header, refs, &mut mf_mvs, BWDREF_FRAME, 1) {
        ref_stamp -= 1;
    }
    let use_alt2 = relative_dist(
        sequence,
        header.order_hints[ALTREF2_FRAME],
        header.order_hint,
    ) > 0;
    if use_alt2 && project_ref(sequence, header, refs, &mut mf_mvs, ALTREF2_FRAME, 1) {
        ref_stamp -= 1;
    }
    let use_alt = relative_dist(
        sequence,
        header.order_hints[ALTREF_FRAME],
        header.order_hint,
    ) > 0;
    if use_alt
        && ref_stamp >= 0
        && project_ref(sequence, header, refs, &mut mf_mvs, ALTREF_FRAME, 1)
    {
        ref_stamp -= 1;
    }
    if ref_stamp >= 0 {
        project_ref(sequence, header, refs, &mut mf_mvs, LAST2_FRAME, -1);
    }
    mf_mvs
}

/// 7.9.2
fn project_ref(
    sequence: &SequenceHeader,
    header: &CodedFrameHeader,
    refs: &ReferenceStore,
    mf_mvs: &mut [Vec<[i16; 2]>; TOTAL_REFS_PER_FRAME],
    src: usize,
    dst_sign: i32,
) -> bool {
    let src_idx = header.ref_frame_idx[src - LAST_FRAME];
    let slot = &refs.slots[src_idx];
    if slot.mi_rows != header.mi_rows
        || slot.mi_cols != header.mi_cols
        || slot.frame_type == INTRA_ONLY_FRAME
        || slot.frame_type == KEY_FRAME
    {
        return false;
    }
    let w8 = (header.mi_cols as usize) >> 1;
    let h8 = (header.mi_rows as usize) >> 1;
    let ref_to_cur = relative_dist(sequence, header.order_hints[src], header.order_hint);
    if ref_to_cur.abs() > MAX_FRAME_DISTANCE {
        return true;
    }

    for y8 in 0..h8 {
        for x8 in 0..w8 {
            let src_off = y8 * w8 + x8;
            let src_ref = slot.saved_mf_ref_frames[src_off];
            if src_ref <= INTRA_FRAME {
                continue;
            }
            let ref_offset = relative_dist(
                sequence,
                header.order_hints[src],
                slot.saved_order_hints[src_ref as usize],
            );
            if ref_offset <= 0 || ref_offset > MAX_FRAME_DISTANCE {
                continue;
            }
            let mv = slot.saved_mf_mvs[src_off];
            let proj = get_mv_projection(mv, ref_to_cur * dst_sign, ref_offset);
            let Some((pos_x8, pos_y8)) =
                get_block_position(x8 as i32, y8 as i32, dst_sign, proj, w8 as i32, h8 as i32)
            else {
                continue;
            };
            let dst_off = pos_y8 * w8 + pos_x8;
            for (dst, plane_mvs) in mf_mvs
                .iter_mut()
                .enumerate()
                .take(ALTREF_FRAME + 1)
                .skip(LAST_FRAME)
            {
                let ref_to_dst =
                    relative_dist(sequence, header.order_hint, header.order_hints[dst]);
                plane_mvs[dst_off] = get_mv_projection(mv, ref_to_dst, ref_offset);
            }
        }
    }
    true
}

/// 7.9.3
fn get_mv_projection(mv: [i16; 2], numerator: i32, denominator: i32) -> [i16; 2] {
    let clipped_den = denominator.min(MAX_FRAME_DISTANCE) as usize;
    let clipped_num = i64::from(numerator.clamp(-MAX_FRAME_DISTANCE, MAX_FRAME_DISTANCE));
    let mult = i64::from(tables_defs::DIV_MULT[clipped_den]);
    let mut proj = [0i16; 2];
    for i in 0..2 {
        let scaled = round2_signed_i64(i64::from(mv[i]) * clipped_num * mult, 14);
        proj[i] = scaled.clamp(-(1 << 14) + 1, (1 << 14) - 1) as i16;
    }
    proj
}

/// 7.9.4
fn get_block_position(
    x8: i32,
    y8: i32,
    dst_sign: i32,
    proj_mv: [i16; 2],
    w8: i32,
    h8: i32,
) -> Option<(usize, usize)> {
    let mut valid = true;
    let pos_y8 = project(
        y8,
        i32::from(proj_mv[0]),
        dst_sign,
        h8,
        MAX_OFFSET_HEIGHT,
        &mut valid,
    );
    let pos_x8 = project(
        x8,
        i32::from(proj_mv[1]),
        dst_sign,
        w8,
        MAX_OFFSET_WIDTH,
        &mut valid,
    );
    valid.then_some((pos_x8 as usize, pos_y8 as usize))
}

fn project(
    mut v8: i32,
    delta: i32,
    dst_sign: i32,
    max8: i32,
    max_off8: i32,
    valid: &mut bool,
) -> i32 {
    let base8 = (v8 >> 3) << 3;
    let offset8 = if delta >= 0 {
        delta >> (3 + 1 + MI_SIZE_LOG2)
    } else {
        -((-delta) >> (3 + 1 + MI_SIZE_LOG2))
    };
    v8 += dst_sign * offset8;
    if v8 < 0 || v8 >= max8 || v8 < base8 - max_off8 || v8 >= base8 + 8 + max_off8 {
        *valid = false;
    }
    v8
}

/// Output of `find_mv_stack` (7.10.2).
pub(super) struct MvStack {
    pub(super) ref_stack_mv: [[[i32; 2]; 2]; MAX_REF_MV_STACK_SIZE],
    pub(super) global_mvs: [[i32; 2]; 2],
    pub(super) num_mv_found: usize,
    pub(super) drl_ctx_stack: [usize; MAX_REF_MV_STACK_SIZE],
    pub(super) new_mv_ctx: usize,
    pub(super) zero_mv_ctx: usize,
    pub(super) ref_mv_ctx: usize,
}

impl Default for MvStack {
    fn default() -> Self {
        Self {
            ref_stack_mv: [[[0; 2]; 2]; MAX_REF_MV_STACK_SIZE],
            global_mvs: [[0; 2]; 2],
            num_mv_found: 0,
            drl_ctx_stack: [0; MAX_REF_MV_STACK_SIZE],
            new_mv_ctx: 0,
            zero_mv_ctx: 0,
            ref_mv_ctx: 0,
        }
    }
}

pub(super) struct BlockContext<'a> {
    pub(super) header: &'a CodedFrameHeader,
    pub(super) frame: &'a FrameDecodeState,
    pub(super) mi_row: usize,
    pub(super) mi_col: usize,
    pub(super) mi_size: usize,
    pub(super) mi_row_start: usize,
    pub(super) mi_row_end: usize,
    pub(super) mi_col_start: usize,
    pub(super) mi_col_end: usize,
    pub(super) ref_frame: [i8; 2],
}

impl BlockContext<'_> {
    fn is_inside(&self, r: isize, c: isize) -> bool {
        r >= self.mi_row_start as isize
            && r < self.mi_row_end as isize
            && c >= self.mi_col_start as isize
            && c < self.mi_col_end as isize
    }
}

struct MvStackBuilder<'a> {
    ctx: &'a BlockContext<'a>,
    ref_stack_mv: [[[i32; 2]; 2]; MAX_REF_MV_STACK_SIZE],
    weight_stack: [i32; MAX_REF_MV_STACK_SIZE],
    global_mvs: [[i32; 2]; 2],
    num_mv_found: usize,
    new_mv_count: usize,
    found_match: bool,
    zero_mv_ctx: usize,
    ref_id_mvs: [[[i32; 2]; 2]; 2],
    ref_id_count: [usize; 2],
    ref_diff_mvs: [[[i32; 2]; 2]; 2],
    ref_diff_count: [usize; 2],
}

/// 7.10.2
pub(super) fn find_mv_stack(ctx: &BlockContext<'_>, is_compound: bool) -> MvStack {
    let bw4 = tables_defs::NUM_4X4_BLOCKS_WIDE[ctx.mi_size];
    let bh4 = tables_defs::NUM_4X4_BLOCKS_HIGH[ctx.mi_size];
    let mut b = MvStackBuilder {
        ctx,
        ref_stack_mv: [[[0; 2]; 2]; MAX_REF_MV_STACK_SIZE],
        weight_stack: [0; MAX_REF_MV_STACK_SIZE],
        global_mvs: [[0; 2]; 2],
        num_mv_found: 0,
        new_mv_count: 0,
        found_match: false,
        zero_mv_ctx: 0,
        ref_id_mvs: [[[0; 2]; 2]; 2],
        ref_id_count: [0; 2],
        ref_diff_mvs: [[[0; 2]; 2]; 2],
        ref_diff_count: [0; 2],
    };

    b.global_mvs[0] = b.setup_global_mv(0);
    if is_compound {
        b.global_mvs[1] = b.setup_global_mv(1);
    }

    b.found_match = false;
    b.scan_row(-1, is_compound);
    let mut found_above = b.found_match;
    b.found_match = false;
    b.scan_col(-1, is_compound);
    let mut found_left = b.found_match;
    b.found_match = false;
    if bw4.max(bh4) <= 16 {
        b.scan_point(-1, bw4 as isize, is_compound);
    }
    if b.found_match {
        found_above = true;
    }

    let close_matches = usize::from(found_above) + usize::from(found_left);
    let num_nearest = b.num_mv_found;
    let num_new = b.new_mv_count;
    for w in &mut b.weight_stack[..num_nearest] {
        *w += REF_CAT_LEVEL;
    }

    b.zero_mv_ctx = 0;
    if ctx.header.use_ref_frame_mvs {
        b.temporal_scan(is_compound);
    }

    b.found_match = false;
    b.scan_point(-1, -1, is_compound);
    if b.found_match {
        found_above = true;
    }
    b.found_match = false;
    b.scan_row(-3, is_compound);
    if b.found_match {
        found_above = true;
    }
    b.found_match = false;
    b.scan_col(-3, is_compound);
    if b.found_match {
        found_left = true;
    }
    b.found_match = false;
    if bh4 > 1 {
        b.scan_row(-5, is_compound);
    }
    if b.found_match {
        found_above = true;
    }
    b.found_match = false;
    if bw4 > 1 {
        b.scan_col(-5, is_compound);
    }
    if b.found_match {
        found_left = true;
    }

    let total_matches = usize::from(found_above) + usize::from(found_left);
    b.sort_stack(0, num_nearest, is_compound);
    b.sort_stack(num_nearest, b.num_mv_found, is_compound);
    if b.num_mv_found < 2 {
        b.extra_search(is_compound);
    }
    b.context_and_clamping(is_compound, close_matches, total_matches, num_new)
}

impl MvStackBuilder<'_> {
    /// 7.10.2.1
    fn setup_global_mv(&self, ref_list: usize) -> [i32; 2] {
        let r = self.ctx.ref_frame[ref_list];
        if r == INTRA_FRAME {
            return [0, 0];
        }
        let r_idx = r as usize - LAST_FRAME;
        let typ = self.ctx.header.gm_type[r_idx];
        let params = &self.ctx.header.gm_params[r_idx];
        let mut mv = if typ == 0 {
            [0, 0]
        } else if typ == TRANSLATION {
            [
                params[0] >> (WARPEDMODEL_PREC_BITS - 3),
                params[1] >> (WARPEDMODEL_PREC_BITS - 3),
            ]
        } else {
            let bw = (tables_defs::NUM_4X4_BLOCKS_WIDE[self.ctx.mi_size] * 4) as i64;
            let bh = (tables_defs::NUM_4X4_BLOCKS_HIGH[self.ctx.mi_size] * 4) as i64;
            let x = (self.ctx.mi_col * 4) as i64 + bw / 2 - 1;
            let y = (self.ctx.mi_row * 4) as i64 + bh / 2 - 1;
            let xc = (i64::from(params[2]) - (1i64 << WARPEDMODEL_PREC_BITS)) * x
                + i64::from(params[3]) * y
                + i64::from(params[0]);
            let yc = i64::from(params[4]) * x
                + (i64::from(params[5]) - (1i64 << WARPEDMODEL_PREC_BITS)) * y
                + i64::from(params[1]);
            if self.ctx.header.allow_high_precision_mv {
                [
                    round2_signed_i64(yc, (WARPEDMODEL_PREC_BITS - 3) as u32) as i32,
                    round2_signed_i64(xc, (WARPEDMODEL_PREC_BITS - 3) as u32) as i32,
                ]
            } else {
                [
                    round2_signed_i64(yc, (WARPEDMODEL_PREC_BITS - 2) as u32) as i32 * 2,
                    round2_signed_i64(xc, (WARPEDMODEL_PREC_BITS - 2) as u32) as i32 * 2,
                ]
            }
        };
        self.lower_mv_precision(&mut mv);
        mv
    }

    /// 7.10.2.2
    fn scan_row(&mut self, mut delta_row: isize, is_compound: bool) {
        let bw4 = tables_defs::NUM_4X4_BLOCKS_WIDE[self.ctx.mi_size];
        let end4 = bw4.min(self.ctx.frame.mi_cols - self.ctx.mi_col).min(16);
        let mut delta_col = 0isize;
        let use_step16 = bw4 >= 16;
        if delta_row.abs() > 1 {
            delta_row += (self.ctx.mi_row & 1) as isize;
            delta_col = 1 - (self.ctx.mi_col & 1) as isize;
        }
        let mut i = 0usize;
        while i < end4 {
            let mv_row = self.ctx.mi_row as isize + delta_row;
            let mv_col = self.ctx.mi_col as isize + delta_col + i as isize;
            if !self.ctx.is_inside(mv_row, mv_col) {
                break;
            }
            let r = mv_row as usize;
            let c = mv_col as usize;
            let cand_sz = self.ctx.frame.mi_sizes[r * self.ctx.frame.stride + c];
            let mut len = bw4.min(tables_defs::NUM_4X4_BLOCKS_WIDE[cand_sz]);
            if delta_row.abs() > 1 {
                len = len.max(2);
            }
            if use_step16 {
                len = len.max(4);
            }
            self.add_ref_mv_candidate(r, c, is_compound, (len * 2) as i32);
            i += len;
        }
    }

    /// 7.10.2.3
    fn scan_col(&mut self, mut delta_col: isize, is_compound: bool) {
        let bh4 = tables_defs::NUM_4X4_BLOCKS_HIGH[self.ctx.mi_size];
        let end4 = bh4.min(self.ctx.frame.mi_rows - self.ctx.mi_row).min(16);
        let mut delta_row = 0isize;
        let use_step16 = bh4 >= 16;
        if delta_col.abs() > 1 {
            delta_row = 1 - (self.ctx.mi_row & 1) as isize;
            delta_col += (self.ctx.mi_col & 1) as isize;
        }
        let mut i = 0usize;
        while i < end4 {
            let mv_row = self.ctx.mi_row as isize + delta_row + i as isize;
            let mv_col = self.ctx.mi_col as isize + delta_col;
            if !self.ctx.is_inside(mv_row, mv_col) {
                break;
            }
            let r = mv_row as usize;
            let c = mv_col as usize;
            let cand_sz = self.ctx.frame.mi_sizes[r * self.ctx.frame.stride + c];
            let mut len = bh4.min(tables_defs::NUM_4X4_BLOCKS_HIGH[cand_sz]);
            if delta_col.abs() > 1 {
                len = len.max(2);
            }
            if use_step16 {
                len = len.max(4);
            }
            self.add_ref_mv_candidate(r, c, is_compound, (len * 2) as i32);
            i += len;
        }
    }

    /// 7.10.2.4
    fn scan_point(&mut self, delta_row: isize, delta_col: isize, is_compound: bool) {
        let mv_row = self.ctx.mi_row as isize + delta_row;
        let mv_col = self.ctx.mi_col as isize + delta_col;
        if !self.ctx.is_inside(mv_row, mv_col) {
            return;
        }
        let r = mv_row as usize;
        let c = mv_col as usize;
        if self.ctx.frame.ref_frames[r * self.ctx.frame.stride + c][0] != NONE {
            self.add_ref_mv_candidate(r, c, is_compound, 4);
        }
    }

    /// 7.10.2.5
    fn temporal_scan(&mut self, is_compound: bool) {
        let bw4 = tables_defs::NUM_4X4_BLOCKS_WIDE[self.ctx.mi_size];
        let bh4 = tables_defs::NUM_4X4_BLOCKS_HIGH[self.ctx.mi_size];
        let step_w4 = if bw4 >= 16 { 4 } else { 2 };
        let step_h4 = if bh4 >= 16 { 4 } else { 2 };
        let mut dr = 0isize;
        while dr < bh4.min(16) as isize {
            let mut dc = 0isize;
            while dc < bw4.min(16) as isize {
                self.add_tpl_ref_mv(dr, dc, is_compound);
                dc += step_w4;
            }
            dr += step_h4;
        }
        let allow_ext = (2..16).contains(&bh4) && (2..16).contains(&bw4);
        if allow_ext {
            let ext = [
                (bh4 as isize, -2isize),
                (bh4 as isize, bw4 as isize),
                (bh4 as isize - 2, bw4 as isize),
            ];
            for (dr, dc) in ext {
                let row = (self.ctx.mi_row & 15) as isize + dr;
                let col = (self.ctx.mi_col & 15) as isize + dc;
                if (0..16).contains(&row) && (0..16).contains(&col) {
                    self.add_tpl_ref_mv(dr, dc, is_compound);
                }
            }
        }
    }

    /// 7.10.2.6
    fn add_tpl_ref_mv(&mut self, delta_row: isize, delta_col: isize, is_compound: bool) {
        let mv_row = (self.ctx.mi_row as isize + delta_row) | 1;
        let mv_col = (self.ctx.mi_col as isize + delta_col) | 1;
        if !self.ctx.is_inside(mv_row, mv_col) {
            return;
        }
        let w8 = self.ctx.frame.mi_cols >> 1;
        let off = (mv_row as usize >> 1) * w8 + (mv_col as usize >> 1);
        if delta_row == 0 && delta_col == 0 {
            self.zero_mv_ctx = 1;
        }
        if !is_compound {
            let raw = self.ctx.frame.mf_mvs[self.ctx.ref_frame[0] as usize][off];
            if raw[0] == i16::MIN {
                return;
            }
            let mut cand = [i32::from(raw[0]), i32::from(raw[1])];
            self.lower_mv_precision(&mut cand);
            if delta_row == 0 && delta_col == 0 {
                let far = (cand[0] - self.global_mvs[0][0]).abs() >= 16
                    || (cand[1] - self.global_mvs[0][1]).abs() >= 16;
                self.zero_mv_ctx = usize::from(far);
            }
            self.push_or_accumulate_single(cand, 2);
        } else {
            let raw0 = self.ctx.frame.mf_mvs[self.ctx.ref_frame[0] as usize][off];
            if raw0[0] == i16::MIN {
                return;
            }
            let raw1 = self.ctx.frame.mf_mvs[self.ctx.ref_frame[1] as usize][off];
            if raw1[0] == i16::MIN {
                return;
            }
            let mut c0 = [i32::from(raw0[0]), i32::from(raw0[1])];
            let mut c1 = [i32::from(raw1[0]), i32::from(raw1[1])];
            self.lower_mv_precision(&mut c0);
            self.lower_mv_precision(&mut c1);
            if delta_row == 0 && delta_col == 0 {
                let far = (c0[0] - self.global_mvs[0][0]).abs() >= 16
                    || (c0[1] - self.global_mvs[0][1]).abs() >= 16
                    || (c1[0] - self.global_mvs[1][0]).abs() >= 16
                    || (c1[1] - self.global_mvs[1][1]).abs() >= 16;
                self.zero_mv_ctx = usize::from(far);
            }
            self.push_or_accumulate_compound(c0, c1, 2);
        }
    }

    fn push_or_accumulate_single(&mut self, cand: [i32; 2], weight: i32) {
        for idx in 0..self.num_mv_found {
            if self.ref_stack_mv[idx][0] == cand {
                self.weight_stack[idx] += weight;
                return;
            }
        }
        if self.num_mv_found < MAX_REF_MV_STACK_SIZE {
            self.ref_stack_mv[self.num_mv_found][0] = cand;
            self.weight_stack[self.num_mv_found] = weight;
            self.num_mv_found += 1;
        }
    }

    fn push_or_accumulate_compound(&mut self, c0: [i32; 2], c1: [i32; 2], weight: i32) {
        for idx in 0..self.num_mv_found {
            if self.ref_stack_mv[idx][0] == c0 && self.ref_stack_mv[idx][1] == c1 {
                self.weight_stack[idx] += weight;
                return;
            }
        }
        if self.num_mv_found < MAX_REF_MV_STACK_SIZE {
            self.ref_stack_mv[self.num_mv_found][0] = c0;
            self.ref_stack_mv[self.num_mv_found][1] = c1;
            self.weight_stack[self.num_mv_found] = weight;
            self.num_mv_found += 1;
        }
    }

    /// 7.10.2.7
    fn add_ref_mv_candidate(
        &mut self,
        mv_row: usize,
        mv_col: usize,
        is_compound: bool,
        weight: i32,
    ) {
        let idx = mv_row * self.ctx.frame.stride + mv_col;
        if !self.ctx.frame.is_inters[idx] {
            return;
        }
        let cand_refs = self.ctx.frame.ref_frames[idx];
        if !is_compound {
            for (cand_list, &cand_ref) in cand_refs.iter().enumerate() {
                if cand_ref == self.ctx.ref_frame[0] {
                    self.search_stack(idx, cand_list, weight);
                }
            }
        } else if cand_refs[0] == self.ctx.ref_frame[0] && cand_refs[1] == self.ctx.ref_frame[1] {
            self.compound_search_stack(idx, weight);
        }
    }

    /// 7.10.2.8
    fn search_stack(&mut self, idx: usize, cand_list: usize, weight: i32) {
        let cand_mode = self.ctx.frame.y_modes[idx];
        let cand_size = self.ctx.frame.mi_sizes[idx];
        let large = tables_defs::NUM_4X4_BLOCKS_WIDE[cand_size]
            .min(tables_defs::NUM_4X4_BLOCKS_HIGH[cand_size])
            >= 2;
        let r0 = self.ctx.ref_frame[0];
        let mut cand_mv = if (cand_mode == GLOBALMV || cand_mode == GLOBAL_GLOBALMV)
            && r0 > INTRA_FRAME
            && self.ctx.header.gm_type[r0 as usize - LAST_FRAME] > TRANSLATION
            && large
        {
            self.global_mvs[0]
        } else {
            let raw = self.ctx.frame.mvs[idx][cand_list];
            [i32::from(raw[0]), i32::from(raw[1])]
        };
        self.lower_mv_precision(&mut cand_mv);
        if has_newmv(cand_mode) {
            self.new_mv_count += 1;
        }
        self.found_match = true;
        self.push_or_accumulate_single(cand_mv, weight);
    }

    /// 7.10.2.9
    fn compound_search_stack(&mut self, idx: usize, weight: i32) {
        let raw = self.ctx.frame.mvs[idx];
        let mut cand_mvs = [
            [i32::from(raw[0][0]), i32::from(raw[0][1])],
            [i32::from(raw[1][0]), i32::from(raw[1][1])],
        ];
        let cand_mode = self.ctx.frame.y_modes[idx];
        if cand_mode == GLOBAL_GLOBALMV {
            for (ref_list, slot) in cand_mvs.iter_mut().enumerate() {
                let r = self.ctx.ref_frame[ref_list] as usize - LAST_FRAME;
                if self.ctx.header.gm_type[r] > TRANSLATION {
                    *slot = self.global_mvs[ref_list];
                }
            }
        }
        self.lower_mv_precision(&mut cand_mvs[0]);
        self.lower_mv_precision(&mut cand_mvs[1]);
        self.found_match = true;
        self.push_or_accumulate_compound(cand_mvs[0], cand_mvs[1], weight);
        if has_newmv(cand_mode) {
            self.new_mv_count += 1;
        }
    }

    /// 7.10.2.10
    fn lower_mv_precision(&self, cand_mv: &mut [i32; 2]) {
        if self.ctx.header.allow_high_precision_mv {
            return;
        }
        for c in cand_mv.iter_mut() {
            if self.ctx.header.force_integer_mv {
                let a = c.abs();
                let a_int = (a + 3) >> 3;
                *c = if *c > 0 { a_int << 3 } else { -(a_int << 3) };
            } else if (*c & 1) != 0 {
                if *c > 0 {
                    *c -= 1;
                } else {
                    *c += 1;
                }
            }
        }
    }

    /// 7.10.2.11
    fn sort_stack(&mut self, start: usize, mut end: usize, is_compound: bool) {
        let num_lists = 1 + usize::from(is_compound);
        while end > start {
            let mut new_end = start;
            for idx in (start + 1)..end {
                if self.weight_stack[idx - 1] < self.weight_stack[idx] {
                    self.weight_stack.swap(idx - 1, idx);
                    for list in 0..num_lists {
                        let tmp = self.ref_stack_mv[idx - 1][list];
                        self.ref_stack_mv[idx - 1][list] = self.ref_stack_mv[idx][list];
                        self.ref_stack_mv[idx][list] = tmp;
                    }
                    new_end = idx;
                }
            }
            end = new_end;
        }
    }

    /// 7.10.2.12
    fn extra_search(&mut self, is_compound: bool) {
        let w4 = tables_defs::NUM_4X4_BLOCKS_WIDE[self.ctx.mi_size]
            .min(16)
            .min(self.ctx.frame.mi_cols - self.ctx.mi_col);
        let h4 = tables_defs::NUM_4X4_BLOCKS_HIGH[self.ctx.mi_size]
            .min(16)
            .min(self.ctx.frame.mi_rows - self.ctx.mi_row);
        let num4x4 = w4.min(h4);

        for pass in 0..2 {
            let mut idx = 0usize;
            while idx < num4x4 && self.num_mv_found < 2 {
                let (mv_row, mv_col) = if pass == 0 {
                    (
                        self.ctx.mi_row as isize - 1,
                        (self.ctx.mi_col + idx) as isize,
                    )
                } else {
                    (
                        (self.ctx.mi_row + idx) as isize,
                        self.ctx.mi_col as isize - 1,
                    )
                };
                if !self.ctx.is_inside(mv_row, mv_col) {
                    break;
                }
                let r = mv_row as usize;
                let c = mv_col as usize;
                self.add_extra_mv_candidate(r, c, is_compound);
                let sz = self.ctx.frame.mi_sizes[r * self.ctx.frame.stride + c];
                idx += if pass == 0 {
                    tables_defs::NUM_4X4_BLOCKS_WIDE[sz]
                } else {
                    tables_defs::NUM_4X4_BLOCKS_HIGH[sz]
                };
            }
        }

        if is_compound {
            let mut combined = [[[0i32; 2]; 2]; 2];
            for (list, global) in self.global_mvs.iter().enumerate() {
                let mut count = 0usize;
                for idx in 0..self.ref_id_count[list] {
                    combined[count][list] = self.ref_id_mvs[list][idx];
                    count += 1;
                }
                let mut idx = 0;
                while idx < self.ref_diff_count[list] && count < 2 {
                    combined[count][list] = self.ref_diff_mvs[list][idx];
                    count += 1;
                    idx += 1;
                }
                while count < 2 {
                    combined[count][list] = *global;
                    count += 1;
                }
            }
            if self.num_mv_found == 1 {
                let pick = usize::from(
                    combined[0][0] == self.ref_stack_mv[0][0]
                        && combined[0][1] == self.ref_stack_mv[0][1],
                );
                self.ref_stack_mv[1] = combined[pick];
                self.weight_stack[1] = 2;
                self.num_mv_found = 2;
            } else {
                for &pair in &combined {
                    self.ref_stack_mv[self.num_mv_found] = pair;
                    self.weight_stack[self.num_mv_found] = 2;
                    self.num_mv_found += 1;
                }
            }
        } else {
            for idx in self.num_mv_found..2 {
                self.ref_stack_mv[idx][0] = self.global_mvs[0];
            }
        }
    }

    /// 7.10.2.13
    fn add_extra_mv_candidate(&mut self, mv_row: usize, mv_col: usize, is_compound: bool) {
        let cell = mv_row * self.ctx.frame.stride + mv_col;
        let cand_refs = self.ctx.frame.ref_frames[cell];
        let cand_mvs = self.ctx.frame.mvs[cell];
        let sign_bias = &self.ctx.header.ref_frame_sign_bias;

        if is_compound {
            for cand_list in 0..2 {
                let cand_ref = cand_refs[cand_list];
                if cand_ref <= INTRA_FRAME {
                    continue;
                }
                let base_mv = [
                    i32::from(cand_mvs[cand_list][0]),
                    i32::from(cand_mvs[cand_list][1]),
                ];
                for list in 0..2 {
                    self.record_extra_compound(list, cand_ref, base_mv, sign_bias);
                }
            }
        } else {
            for cand_list in 0..2 {
                let cand_ref = cand_refs[cand_list];
                if cand_ref <= INTRA_FRAME {
                    continue;
                }
                let mut cand_mv = [
                    i32::from(cand_mvs[cand_list][0]),
                    i32::from(cand_mvs[cand_list][1]),
                ];
                if sign_bias[cand_ref as usize] != sign_bias[self.ctx.ref_frame[0] as usize] {
                    cand_mv[0] = -cand_mv[0];
                    cand_mv[1] = -cand_mv[1];
                }
                let seen = self.ref_stack_mv[..self.num_mv_found]
                    .iter()
                    .any(|e| e[0] == cand_mv);
                if !seen {
                    self.ref_stack_mv[self.num_mv_found][0] = cand_mv;
                    self.weight_stack[self.num_mv_found] = 2;
                    self.num_mv_found += 1;
                }
            }
        }
    }

    fn record_extra_compound(
        &mut self,
        list: usize,
        cand_ref: i8,
        mut cand_mv: [i32; 2],
        sign_bias: &[bool; TOTAL_REFS_PER_FRAME],
    ) {
        if cand_ref == self.ctx.ref_frame[list] && self.ref_id_count[list] < 2 {
            self.ref_id_mvs[list][self.ref_id_count[list]] = cand_mv;
            self.ref_id_count[list] += 1;
        } else if self.ref_diff_count[list] < 2 {
            if sign_bias[cand_ref as usize] != sign_bias[self.ctx.ref_frame[list] as usize] {
                cand_mv[0] = -cand_mv[0];
                cand_mv[1] = -cand_mv[1];
            }
            self.ref_diff_mvs[list][self.ref_diff_count[list]] = cand_mv;
            self.ref_diff_count[list] += 1;
        }
    }

    /// 7.10.2.14
    fn context_and_clamping(
        mut self,
        is_compound: bool,
        close_matches: usize,
        total_matches: usize,
        num_new: usize,
    ) -> MvStack {
        let bw = (tables_defs::NUM_4X4_BLOCKS_WIDE[self.ctx.mi_size] * 4) as i32;
        let bh = (tables_defs::NUM_4X4_BLOCKS_HIGH[self.ctx.mi_size] * 4) as i32;
        let num_lists = 1 + usize::from(is_compound);

        let mut drl_ctx_stack = [0usize; MAX_REF_MV_STACK_SIZE];
        for (idx, slot) in drl_ctx_stack.iter_mut().enumerate().take(self.num_mv_found) {
            let mut z = 0;
            if idx + 1 < self.num_mv_found {
                let w0 = self.weight_stack[idx];
                let w1 = self.weight_stack[idx + 1];
                if w0 >= REF_CAT_LEVEL {
                    if w1 < REF_CAT_LEVEL {
                        z = 1;
                    }
                } else {
                    z = 2;
                }
            }
            *slot = z;
        }

        for list in 0..num_lists {
            for entry in &mut self.ref_stack_mv[..self.num_mv_found] {
                entry[list][0] = clamp_mv_row(self.ctx, entry[list][0], MV_BORDER + bh * 8);
                entry[list][1] = clamp_mv_col(self.ctx, entry[list][1], MV_BORDER + bw * 8);
            }
        }

        let (new_mv_ctx, ref_mv_ctx) = if close_matches == 0 {
            (total_matches.min(1), total_matches)
        } else if close_matches == 1 {
            (3 - num_new.min(1), 2 + total_matches)
        } else {
            (5 - num_new.min(1), 5)
        };

        MvStack {
            ref_stack_mv: self.ref_stack_mv,
            global_mvs: self.global_mvs,
            num_mv_found: self.num_mv_found,
            drl_ctx_stack,
            new_mv_ctx,
            zero_mv_ctx: self.zero_mv_ctx,
            ref_mv_ctx,
        }
    }
}

fn has_newmv(mode: u8) -> bool {
    matches!(
        mode,
        NEWMV | NEW_NEWMV | NEAR_NEWMV | NEW_NEARMV | NEAREST_NEWMV | NEW_NEARESTMV
    )
}

fn clamp_mv_axis(pos: usize, block: usize, total: usize, mvec: i32, border: i32) -> i32 {
    let to_start = -((pos as i32 * MI_SIZE) * 8);
    let to_end = ((total as i32 - block as i32 - pos as i32) * MI_SIZE) * 8;
    mvec.clamp(to_start - border, to_end + border)
}

/// 5.11.53
fn clamp_mv_row(ctx: &BlockContext<'_>, mvec: i32, border: i32) -> i32 {
    clamp_mv_axis(
        ctx.mi_row,
        tables_defs::NUM_4X4_BLOCKS_HIGH[ctx.mi_size],
        ctx.frame.mi_rows,
        mvec,
        border,
    )
}

/// 5.11.54
fn clamp_mv_col(ctx: &BlockContext<'_>, mvec: i32, border: i32) -> i32 {
    clamp_mv_axis(
        ctx.mi_col,
        tables_defs::NUM_4X4_BLOCKS_WIDE[ctx.mi_size],
        ctx.frame.mi_cols,
        mvec,
        border,
    )
}

/// 7.10.3
pub(super) fn has_overlappable_candidates(
    ctx: &BlockContext<'_>,
    avail_u: bool,
    avail_l: bool,
) -> bool {
    if avail_u {
        let w4 = tables_defs::NUM_4X4_BLOCKS_WIDE[ctx.mi_size];
        let mut x4 = ctx.mi_col;
        let end = ctx.frame.mi_cols.min(ctx.mi_col + w4);
        while x4 < end {
            let idx = (ctx.mi_row - 1) * ctx.frame.stride + (x4 | 1);
            if ctx.frame.ref_frames[idx][0] > INTRA_FRAME {
                return true;
            }
            x4 += 2;
        }
    }
    if avail_l {
        let h4 = tables_defs::NUM_4X4_BLOCKS_HIGH[ctx.mi_size];
        let mut y4 = ctx.mi_row;
        let end = ctx.frame.mi_rows.min(ctx.mi_row + h4);
        while y4 < end {
            let idx = (y4 | 1) * ctx.frame.stride + (ctx.mi_col - 1);
            if ctx.frame.ref_frames[idx][0] > INTRA_FRAME {
                return true;
            }
            y4 += 2;
        }
    }
    false
}

/// Output of `find_warp_samples` (7.10.4).
#[derive(Default)]
pub(super) struct WarpSamples {
    pub(super) num_samples: usize,
    pub(super) cand_list: [[i32; 4]; LEAST_SQUARES_SAMPLES_MAX],
}

/// 7.10.4.1
pub(super) fn find_warp_samples(
    ctx: &BlockContext<'_>,
    avail_u: bool,
    avail_l: bool,
    mv0: [i32; 2],
) -> WarpSamples {
    let mut out = WarpSamples::default();
    let mut scanned = 0usize;
    let w4 = tables_defs::NUM_4X4_BLOCKS_WIDE[ctx.mi_size];
    let h4 = tables_defs::NUM_4X4_BLOCKS_HIGH[ctx.mi_size];
    let mut do_top_left = true;
    let mut do_top_right = true;

    if avail_u {
        let src_sz = ctx.frame.mi_sizes[(ctx.mi_row - 1) * ctx.frame.stride + ctx.mi_col];
        let src_w = tables_defs::NUM_4X4_BLOCKS_WIDE[src_sz];
        if w4 <= src_w {
            let col_off = -((ctx.mi_col & (src_w - 1)) as isize);
            if col_off < 0 {
                do_top_left = false;
            }
            if col_off + src_w as isize > w4 as isize {
                do_top_right = false;
            }
            add_warp_sample(ctx, -1, 0, mv0, &mut out, &mut scanned);
        } else {
            let end = w4.min(ctx.frame.mi_cols - ctx.mi_col);
            let mut i = 0;
            while i < end {
                let sz = ctx.frame.mi_sizes[(ctx.mi_row - 1) * ctx.frame.stride + ctx.mi_col + i];
                let step = w4.min(tables_defs::NUM_4X4_BLOCKS_WIDE[sz]);
                add_warp_sample(ctx, -1, i as isize, mv0, &mut out, &mut scanned);
                i += step;
            }
        }
    }
    if avail_l {
        let src_sz = ctx.frame.mi_sizes[ctx.mi_row * ctx.frame.stride + ctx.mi_col - 1];
        let src_h = tables_defs::NUM_4X4_BLOCKS_HIGH[src_sz];
        if h4 <= src_h {
            let row_off = -((ctx.mi_row & (src_h - 1)) as isize);
            if row_off < 0 {
                do_top_left = false;
            }
            add_warp_sample(ctx, 0, -1, mv0, &mut out, &mut scanned);
        } else {
            let end = h4.min(ctx.frame.mi_rows - ctx.mi_row);
            let mut i = 0;
            while i < end {
                let sz = ctx.frame.mi_sizes[(ctx.mi_row + i) * ctx.frame.stride + ctx.mi_col - 1];
                let step = h4.min(tables_defs::NUM_4X4_BLOCKS_HIGH[sz]);
                add_warp_sample(ctx, i as isize, -1, mv0, &mut out, &mut scanned);
                i += step;
            }
        }
    }
    if do_top_left {
        add_warp_sample(ctx, -1, -1, mv0, &mut out, &mut scanned);
    }
    if do_top_right && w4.max(h4) <= 16 {
        add_warp_sample(ctx, -1, w4 as isize, mv0, &mut out, &mut scanned);
    }
    if out.num_samples == 0 && scanned > 0 {
        out.num_samples = 1;
    }
    out
}

/// 7.10.4.2
fn add_warp_sample(
    ctx: &BlockContext<'_>,
    delta_row: isize,
    delta_col: isize,
    mv0: [i32; 2],
    out: &mut WarpSamples,
    scanned: &mut usize,
) {
    if *scanned >= LEAST_SQUARES_SAMPLES_MAX {
        return;
    }
    let mv_row = ctx.mi_row as isize + delta_row;
    let mv_col = ctx.mi_col as isize + delta_col;
    if !ctx.is_inside(mv_row, mv_col) {
        return;
    }
    let r = mv_row as usize;
    let c = mv_col as usize;
    let refs = ctx.frame.ref_frames[r * ctx.frame.stride + c];
    if refs[0] != ctx.ref_frame[0] || refs[1] != NONE {
        return;
    }
    let cand_sz = ctx.frame.mi_sizes[r * ctx.frame.stride + c];
    let cand_w4 = tables_defs::NUM_4X4_BLOCKS_WIDE[cand_sz];
    let cand_h4 = tables_defs::NUM_4X4_BLOCKS_HIGH[cand_sz];
    let cand_row = r & !(cand_h4 - 1);
    let cand_col = c & !(cand_w4 - 1);
    let mid_y = (cand_row * 4 + cand_h4 * 2 - 1) as i32;
    let mid_x = (cand_col * 4 + cand_w4 * 2 - 1) as i32;
    let bw = (tables_defs::NUM_4X4_BLOCKS_WIDE[ctx.mi_size] * 4) as i32;
    let bh = (tables_defs::NUM_4X4_BLOCKS_HIGH[ctx.mi_size] * 4) as i32;
    let threshold = bw.max(bh).clamp(16, 112);
    let cand_mv = ctx.frame.mvs[cand_row * ctx.frame.stride + cand_col][0];
    let diff = (i32::from(cand_mv[0]) - mv0[0]).abs() + (i32::from(cand_mv[1]) - mv0[1]).abs();
    let valid = diff <= threshold;
    let cand = [
        mid_y * 8,
        mid_x * 8,
        mid_y * 8 + i32::from(cand_mv[0]),
        mid_x * 8 + i32::from(cand_mv[1]),
    ];
    *scanned += 1;
    if !valid && *scanned > 1 {
        return;
    }
    out.cand_list[out.num_samples] = cand;
    if valid {
        out.num_samples += 1;
    }
}

/// 6.10.25 (`is_mv_valid`)
pub(super) fn is_mv_valid(
    sequence: &SequenceHeader,
    ctx: &BlockContext<'_>,
    mv: &[[i32; 2]; 2],
    is_compound: bool,
    use_intrabc: bool,
    has_chroma: bool,
) -> bool {
    for entry in mv.iter().take(1 + usize::from(is_compound)) {
        if entry[0].abs() >= (1 << 14) || entry[1].abs() >= (1 << 14) {
            return false;
        }
    }
    if !use_intrabc {
        return true;
    }
    if (mv[0][0] & 7) != 0 || (mv[0][1] & 7) != 0 {
        return false;
    }
    let bw = (tables_defs::NUM_4X4_BLOCKS_WIDE[ctx.mi_size] * 4) as i32;
    let bh = (tables_defs::NUM_4X4_BLOCKS_HIGH[ctx.mi_size] * 4) as i32;
    let delta_row = mv[0][0] >> 3;
    let delta_col = mv[0][1] >> 3;
    let mut src_top = ctx.mi_row as i32 * MI_SIZE + delta_row;
    let mut src_left = ctx.mi_col as i32 * MI_SIZE + delta_col;
    let src_bottom = src_top + bh;
    let src_right = src_left + bw;
    if has_chroma {
        if bw < 8 && sequence.color_config.subsampling_x {
            src_left -= 4;
        }
        if bh < 8 && sequence.color_config.subsampling_y {
            src_top -= 4;
        }
    }
    if src_top < ctx.mi_row_start as i32 * MI_SIZE
        || src_left < ctx.mi_col_start as i32 * MI_SIZE
        || src_bottom > ctx.mi_row_end as i32 * MI_SIZE
        || src_right > ctx.mi_col_end as i32 * MI_SIZE
    {
        return false;
    }
    let sb_h = if sequence.use_128x128_superblock {
        128
    } else {
        64
    };
    let active_sb_row = (ctx.mi_row as i32 * MI_SIZE) / sb_h;
    let active_sb64_col = (ctx.mi_col as i32 * MI_SIZE) >> 6;
    let src_sb_row = (src_bottom - 1) / sb_h;
    let src_sb64_col = (src_right - 1) >> 6;
    let total_sb64_per_row = (((ctx.mi_col_end - ctx.mi_col_start) as i32 - 1) >> 4) + 1;
    let active_sb64 = active_sb_row * total_sb64_per_row + active_sb64_col;
    let src_sb64 = src_sb_row * total_sb64_per_row + src_sb64_col;
    if src_sb64 >= active_sb64 - INTRABC_DELAY_SB64 {
        return false;
    }
    let gradient = 1 + INTRABC_DELAY_SB64 + i32::from(sequence.use_128x128_superblock);
    let wf_offset = gradient * (active_sb_row - src_sb_row);
    !(src_sb_row > active_sb_row
        || src_sb64_col >= active_sb64_col - INTRABC_DELAY_SB64 + wf_offset)
}
