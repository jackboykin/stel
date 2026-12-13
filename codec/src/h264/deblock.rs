use super::construct::{Constructed, Construction};
use super::frame::{Frame, Rows};
use super::slice::SliceType;
use super::tables_defs::{ALPHA, BETA, T_C0};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    b_s: u8,
    alpha: i32,
    beta: i32,
    t_c0: i32,
    chroma_style_filtering_flag: bool,
    max: i32,
}

impl Edge {
    fn new(
        b_s: u8,
        (qp_p, qp_q): (i32, i32),
        (filter_offset_a, filter_offset_b): (i32, i32),
        chroma_style_filtering_flag: bool,
        bit_depth: u8,
    ) -> Self {
        let qp_av = (qp_p + qp_q + 1) >> 1;
        let index_a = (qp_av + filter_offset_a).clamp(0, 51) as usize;
        let index_b = (qp_av + filter_offset_b).clamp(0, 51) as usize;
        let deep = bit_depth - 8;
        let t_c0 = match b_s {
            1..=3 => T_C0[usize::from(b_s) - 1][index_a],
            _ => 0,
        };
        Self {
            b_s,
            alpha: i32::from(ALPHA[index_a]) << deep,
            beta: i32::from(BETA[index_b]) << deep,
            t_c0: i32::from(t_c0) << deep,
            chroma_style_filtering_flag,
            max: (1 << bit_depth) - 1,
        }
    }

    fn filter(&self, p: [i32; 4], q: [i32; 4]) -> Option<([i32; 3], [i32; 3])> {
        let (Self { alpha, beta, .. }, chroma) = (*self, self.chroma_style_filtering_flag);
        let filter_samples_flag = self.b_s != 0
            && (p[0] - q[0]).abs() < alpha
            && (p[1] - p[0]).abs() < beta
            && (q[1] - q[0]).abs() < beta;
        if !filter_samples_flag {
            return None;
        }
        let a_p = (p[2] - p[0]).abs();
        let a_q = (q[2] - q[0]).abs();
        if self.b_s < 4 {
            let t_c0 = self.t_c0;
            let t_c = if chroma {
                t_c0 + 1
            } else {
                t_c0 + i32::from(a_p < beta) + i32::from(a_q < beta)
            };
            let delta = ((((q[0] - p[0]) << 2) + (p[1] - q[1]) + 4) >> 3).clamp(-t_c, t_c);
            let second = |a: [i32; 4], other: i32, a_a: i32| {
                if chroma || a_a >= beta {
                    return a[1];
                }
                a[1] + ((a[2] + ((a[0] + other + 1) >> 1) - (a[1] << 1)) >> 1).clamp(-t_c0, t_c0)
            };
            return Some((
                [
                    (p[0] + delta).clamp(0, self.max),
                    second(p, q[0], a_p),
                    p[2],
                ],
                [
                    (q[0] - delta).clamp(0, self.max),
                    second(q, p[0], a_q),
                    q[2],
                ],
            ));
        }
        let side = |a: [i32; 4], b: [i32; 4], a_a: i32| {
            if !chroma && a_a < beta && (p[0] - q[0]).abs() < (alpha >> 2) + 2 {
                [
                    (a[2] + 2 * a[1] + 2 * a[0] + 2 * b[0] + b[1] + 4) >> 3,
                    (a[2] + a[1] + a[0] + b[0] + 2) >> 2,
                    (2 * a[3] + 3 * a[2] + a[1] + a[0] + b[0] + 4) >> 3,
                ]
            } else {
                [(2 * a[1] + a[0] + b[1] + 2) >> 2, a[1], a[2]]
            }
        };
        Some((side(p, q, a_p), side(q, p, a_q)))
    }
}

impl Edge {
    fn filter_at(&self, samples: &mut [u16], q0: usize, step: usize) {
        let p_i = |i: usize| q0 - (i + 1) * step;
        let q_i = |i: usize| q0 + i * step;
        let p = core::array::from_fn(|i| samples[p_i(i)].into());
        let q = core::array::from_fn(|i| samples[q_i(i)].into());
        let Some((p, q)) = self.filter(p, q) else {
            return;
        };
        for (i, (p, q)) in p.into_iter().zip(q).enumerate() {
            samples[p_i(i)] = p as u16;
            samples[q_i(i)] = q as u16;
        }
    }
}

impl Construction {
    fn b_s(
        &self,
        (p_addr, q_addr): (usize, usize),
        (blk_p, blk_q): (usize, usize),
        mb_edge: bool,
        vertical_edge_flag: bool,
        mixed_mode: bool,
    ) -> u8 {
        let p = &self.macroblocks[p_addr];
        let q = &self.macroblocks[q_addr];
        let switching = |mb: &Constructed| {
            matches!(
                self.slices[mb.slice as usize - 1].slice_type,
                SliceType::Sp | SliceType::Si
            )
        };
        let intra = p.mb_type.is_intra() || q.mb_type.is_intra() || switching(p) || switching(q);
        if intra {
            let both_frame =
                !self.field_pic_flag && !p.mb_field_decoding_flag && !q.mb_field_decoding_flag;
            return if mb_edge
                && (both_frame
                    || ((self.mbaff_frame_flag || self.field_pic_flag) && vertical_edge_flag))
            {
                4
            } else {
                3
            };
        }
        if ((p.non_zero_luma >> blk_p) | (q.non_zero_luma >> blk_q)) & 1 != 0 {
            return 2;
        }
        if mixed_mode {
            return 1;
        }
        let rp = [
            self.resolve_ref_pic(p_addr, 0, p.ref_idx[blk_p][0]),
            self.resolve_ref_pic(p_addr, 1, p.ref_idx[blk_p][1]),
        ];
        let rq = [
            self.resolve_ref_pic(q_addr, 0, q.ref_idx[blk_q][0]),
            self.resolve_ref_pic(q_addr, 1, q.ref_idx[blk_q][1]),
        ];
        let mv_p = p.mv[blk_p];
        let mv_q = q.mv[blk_q];
        let v_thresh = if self.field_pic_flag || q.mb_field_decoding_flag {
            2
        } else {
            4
        };
        let mv_diff = |a: [i16; 2], b: [i16; 2]| {
            (i32::from(a[0]) - i32::from(b[0])).abs() >= 4
                || (i32::from(a[1]) - i32::from(b[1])).abs() >= v_thresh
        };
        let n_p = usize::from(rp[0].is_some()) + usize::from(rp[1].is_some());
        let n_q = usize::from(rq[0].is_some()) + usize::from(rq[1].is_some());
        if n_p != n_q {
            return 1;
        }
        let strong_diff = match n_p {
            1 => {
                let (lp, lq) = (usize::from(rp[0].is_none()), usize::from(rq[0].is_none()));
                rp[lp] != rq[lq] || mv_diff(mv_p[lp], mv_q[lq])
            }
            2 => {
                let direct = rp[0] == rq[0] && rp[1] == rq[1];
                let cross = rp[0] == rq[1] && rp[1] == rq[0];
                if !direct && !cross {
                    true
                } else if rp[0] == rp[1] {
                    (mv_diff(mv_p[0], mv_q[0]) || mv_diff(mv_p[1], mv_q[1]))
                        && (mv_diff(mv_p[0], mv_q[1]) || mv_diff(mv_p[1], mv_q[0]))
                } else if direct {
                    mv_diff(mv_p[0], mv_q[0]) || mv_diff(mv_p[1], mv_q[1])
                } else {
                    mv_diff(mv_p[0], mv_q[1]) || mv_diff(mv_p[1], mv_q[0])
                }
            }
            _ => false,
        };
        u8::from(strong_diff)
    }

    pub(super) fn deblocking_filter(&self, frame: &mut Frame) {
        let components = if self.chroma_array_type == 0 { 1 } else { 3 };
        for curr_mb_addr in 0..self.macroblocks.len() {
            for component in 0..components {
                for vertical_edge_flag in [true, false] {
                    self.filter_edges(frame, curr_mb_addr, component, vertical_edge_flag);
                }
            }
        }
    }

    fn filter_edge_line(
        &self,
        frame: &mut Frame,
        (p_addr, q_addr): (usize, usize),
        spec: EdgeSpec,
        origin: EdgeOrigin,
        blocks: EdgeBlocks,
    ) {
        let p = &self.macroblocks[p_addr];
        let q = &self.macroblocks[q_addr];
        let slice = &self.slices[q.slice as usize - 1];
        let chroma_edge_flag = spec.component > 0;
        let luma_like = !chroma_edge_flag || self.chroma_array_type == 3;
        let (mb_width, mb_height) = self.mb_size(spec.component);
        let seg_len = if spec.vertical { mb_height } else { mb_width } / 4;
        let dst = frame.samples_at(
            self.frame_plane(spec.component),
            origin.rows,
            origin.x,
            origin.y,
        );
        let [in_row, in_column] = dst.stride;
        let (across_step, along_step) = match spec.vertical {
            true => (in_row, in_column),
            false => (in_column, in_row),
        };
        for blk_along in 0..4 {
            let (blk_p, blk_q) = if spec.vertical {
                (
                    blk_along * 4 + blocks.p_across,
                    blk_along * 4 + blocks.q_across,
                )
            } else {
                (
                    blocks.p_across * 4 + blk_along,
                    blocks.q_across * 4 + blk_along,
                )
            };
            let b_s = self.b_s(
                (p_addr, q_addr),
                (blk_p, blk_q),
                blocks.mb_edge,
                spec.vertical,
                spec.mixed_mode,
            );
            if b_s == 0 {
                continue;
            }
            let edge = Edge::new(
                b_s,
                (p.qp[spec.component].into(), q.qp[spec.component].into()),
                (slice.filter_offset_a, slice.filter_offset_b),
                !luma_like,
                self.bit_depth[usize::from(chroma_edge_flag)],
            );
            for k in blk_along * seg_len..(blk_along + 1) * seg_len {
                edge.filter_at(dst.samples, dst.at + k * along_step, across_step);
            }
        }
    }

    fn filter_left_mixed(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        component: usize,
        x_p: usize,
        rows: Rows,
    ) {
        let q = &self.macroblocks[curr_mb_addr];
        let slice = &self.slices[q.slice as usize - 1];
        let chroma_edge_flag = component > 0;
        let luma_like = !chroma_edge_flag || self.chroma_array_type == 3;
        let (_, mb_height) = self.mb_size(component);
        let sub_h = if luma_like { 1 } else { self.sub_c.1 };
        let q_field = q.mb_field_decoding_flag;
        let position = self.position(curr_mb_addr);
        let is_frame = |mb_addr: usize| !self.macroblocks[mb_addr].mb_field_decoding_flag;
        let dst = frame.samples_at(self.frame_plane(component), rows, x_p, 0);
        let [across_step, along_step] = dst.stride;
        for k in 0..mb_height {
            // 8.7.2: 4:2:0 frame chroma row k belongs to field k % 2, so its
            // same-field luma row is 4 * (k / 2) + (k % 2).
            let y_l = if sub_h == 2 && !q_field {
                4 * (k / 2) + (k % 2)
            } else {
                sub_h * k
            };
            let Some(loc) =
                position.neighbouring_location((-1, y_l as i32), (16, 16), |_| true, is_frame)
            else {
                continue;
            };
            let blk_p = (loc.y / 4) * 4 + 3;
            let blk_q = (y_l / 4) * 4;
            let b_s = self.b_s(
                (loc.mb_addr, curr_mb_addr),
                (blk_p, blk_q),
                true,
                true,
                true,
            );
            if b_s == 0 {
                continue;
            }
            let p = &self.macroblocks[loc.mb_addr];
            let edge = Edge::new(
                b_s,
                (p.qp[component].into(), q.qp[component].into()),
                (slice.filter_offset_a, slice.filter_offset_b),
                !luma_like,
                self.bit_depth[usize::from(chroma_edge_flag)],
            );
            edge.filter_at(dst.samples, dst.at + k * along_step, across_step);
        }
    }

    fn filter_left_edge(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        component: usize,
        x_p: usize,
        rows: Rows,
    ) {
        let q = &self.macroblocks[curr_mb_addr];
        let idc = self.slices[q.slice as usize - 1].disable_deblocking_filter_idc;
        let width = self.pic_width_in_mbs;
        if !self.mbaff_frame_flag {
            if curr_mb_addr.is_multiple_of(width) {
                return;
            }
            let p_addr = curr_mb_addr - 1;
            if idc == 2 && self.macroblocks[p_addr].slice != q.slice {
                return;
            }
            self.filter_edge_line(
                frame,
                (p_addr, curr_mb_addr),
                EdgeSpec {
                    component,
                    vertical: true,
                    mixed_mode: false,
                },
                EdgeOrigin { rows, x: x_p, y: 0 },
                EdgeBlocks::MB_BOUNDARY,
            );
            return;
        }
        let pair = curr_mb_addr / 2;
        if pair.is_multiple_of(width) {
            return;
        }
        let left_pair = 2 * (pair - 1);
        if idc == 2 && self.macroblocks[left_pair].slice != q.slice {
            return;
        }
        if self.macroblocks[left_pair].mb_field_decoding_flag != q.mb_field_decoding_flag {
            self.filter_left_mixed(frame, curr_mb_addr, component, x_p, rows);
        } else {
            let p_addr = left_pair + (curr_mb_addr % 2);
            self.filter_edge_line(
                frame,
                (p_addr, curr_mb_addr),
                EdgeSpec {
                    component,
                    vertical: true,
                    mixed_mode: false,
                },
                EdgeOrigin { rows, x: x_p, y: 0 },
                EdgeBlocks::MB_BOUNDARY,
            );
        }
    }

    fn filter_top_edge(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        component: usize,
        x_p: usize,
        rows: Rows,
    ) {
        let q = &self.macroblocks[curr_mb_addr];
        let idc = self.slices[q.slice as usize - 1].disable_deblocking_filter_idc;
        let width = self.pic_width_in_mbs;
        if !self.mbaff_frame_flag {
            if curr_mb_addr < width {
                return;
            }
            let p_addr = curr_mb_addr - width;
            if idc == 2 && self.macroblocks[p_addr].slice != q.slice {
                return;
            }
            self.filter_edge_line(
                frame,
                (p_addr, curr_mb_addr),
                EdgeSpec {
                    component,
                    vertical: false,
                    mixed_mode: false,
                },
                EdgeOrigin { rows, x: x_p, y: 0 },
                EdgeBlocks::MB_BOUNDARY,
            );
            return;
        }
        if !q.mb_field_decoding_flag && curr_mb_addr % 2 == 1 {
            self.filter_edge_line(
                frame,
                (curr_mb_addr - 1, curr_mb_addr),
                EdgeSpec {
                    component,
                    vertical: false,
                    mixed_mode: false,
                },
                EdgeOrigin { rows, x: x_p, y: 0 },
                EdgeBlocks::MB_BOUNDARY,
            );
            return;
        }
        let pair = curr_mb_addr / 2;
        if pair < width {
            return;
        }
        let above_pair = 2 * (pair - width);
        if idc == 2 && self.macroblocks[above_pair].slice != q.slice {
            return;
        }
        let above_field = self.macroblocks[above_pair].mb_field_decoding_flag;
        if !q.mb_field_decoding_flag && above_field {
            for parity in 0..2 {
                let edge_rows = Rows::new(rows.first() + parity, 2);
                self.filter_edge_line(
                    frame,
                    (above_pair + parity, curr_mb_addr),
                    EdgeSpec {
                        component,
                        vertical: false,
                        mixed_mode: true,
                    },
                    EdgeOrigin {
                        rows: edge_rows,
                        x: x_p,
                        y: 0,
                    },
                    EdgeBlocks::MB_BOUNDARY,
                );
            }
        } else if q.mb_field_decoding_flag && above_field {
            let p_addr = above_pair + (curr_mb_addr % 2);
            self.filter_edge_line(
                frame,
                (p_addr, curr_mb_addr),
                EdgeSpec {
                    component,
                    vertical: false,
                    mixed_mode: false,
                },
                EdgeOrigin { rows, x: x_p, y: 0 },
                EdgeBlocks::MB_BOUNDARY,
            );
        } else {
            let mixed = q.mb_field_decoding_flag != above_field;
            self.filter_edge_line(
                frame,
                (above_pair + 1, curr_mb_addr),
                EdgeSpec {
                    component,
                    vertical: false,
                    mixed_mode: mixed,
                },
                EdgeOrigin { rows, x: x_p, y: 0 },
                EdgeBlocks::MB_BOUNDARY,
            );
        }
    }

    fn filter_edges(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        component: usize,
        vertical_edge_flag: bool,
    ) {
        let q = &self.macroblocks[curr_mb_addr];
        let slice = &self.slices[q.slice as usize - 1];
        if slice.disable_deblocking_filter_idc == 1 {
            return;
        }
        let (x_p, rows) = self.mb_origin_rows(curr_mb_addr, component);
        let chroma_edge_flag = component > 0;
        let luma_like = !chroma_edge_flag || self.chroma_array_type == 3;
        let (mb_width, mb_height) = self.mb_size(component);
        let (across, sub_across) = match vertical_edge_flag {
            true => (mb_width, if luma_like { 1 } else { self.sub_c.0 }),
            false => (mb_height, if luma_like { 1 } else { self.sub_c.1 }),
        };

        if vertical_edge_flag {
            self.filter_left_edge(frame, curr_mb_addr, component, x_p, rows);
        } else {
            self.filter_top_edge(frame, curr_mb_addr, component, x_p, rows);
        }

        for e in (4..across).step_by(4) {
            if luma_like && q.transform_size_8x8_flag && e % 8 == 4 {
                continue;
            }
            let q_across = (sub_across * e) / 4;
            let (x, y) = if vertical_edge_flag {
                (x_p + e, 0)
            } else {
                (x_p, e)
            };
            self.filter_edge_line(
                frame,
                (curr_mb_addr, curr_mb_addr),
                EdgeSpec {
                    component,
                    vertical: vertical_edge_flag,
                    mixed_mode: false,
                },
                EdgeOrigin { rows, x, y },
                EdgeBlocks {
                    p_across: q_across - 1,
                    q_across,
                    mb_edge: false,
                },
            );
        }
    }
}

#[derive(Clone, Copy)]
struct EdgeSpec {
    component: usize,
    vertical: bool,
    mixed_mode: bool,
}

#[derive(Clone, Copy)]
struct EdgeOrigin {
    rows: Rows,
    x: usize,
    y: usize,
}

#[derive(Clone, Copy)]
struct EdgeBlocks {
    p_across: usize,
    q_across: usize,
    mb_edge: bool,
}

impl EdgeBlocks {
    const MB_BOUNDARY: Self = Self {
        p_across: 3,
        q_across: 0,
        mb_edge: true,
    };
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::super::construct::{Constructed, Construction, SliceOf};
    use super::super::dpb::Stored;
    use super::super::macroblock::MbType;
    use super::super::slice::SliceType;
    use super::Edge;

    #[test]
    fn inter_boundary_strength_follows_8_7_2_1() {
        let r0 = Some(Stored {
            slot: 0,
            fields: [true, true],
        });
        let r1 = Some(Stored {
            slot: 1,
            fields: [true, true],
        });
        let mut c = Construction::default();
        c.slices.push(SliceOf {
            slice_type: SliceType::P,
            disable_deblocking_filter_idc: 0,
            filter_offset_a: 0,
            filter_offset_b: 0,
            ref_pic_list: [vec![r0, r1], vec![r0, r1]],
        });
        let inter = |ref_idx: [i8; 2], mv: [[i16; 2]; 2], nz: u16| {
            let mut mb = Constructed {
                slice: 1,
                mb_type: MbType::PSkip,
                non_zero_luma: nz,
                ..Constructed::default()
            };
            mb.ref_idx[0] = ref_idx;
            mb.mv[0] = mv;
            mb
        };
        let bs = |c: &mut Construction, p: Constructed, q: Constructed| {
            c.macroblocks = vec![p, q];
            c.b_s((0, 1), (0, 0), false, true, false)
        };
        let p = inter([0, -1], [[0, 0], [0, 0]], 0);
        let q = inter([0, -1], [[3, 3], [0, 0]], 0);
        assert_eq!(bs(&mut c, p, q), 0);
        let q_dx4 = inter([0, -1], [[4, 0], [0, 0]], 0);
        assert_eq!(bs(&mut c, p, q_dx4), 1);
        let q_r1 = inter([1, -1], [[0, 0], [0, 0]], 0);
        assert_eq!(bs(&mut c, p, q_r1), 1);
        let q_nz = inter([0, -1], [[0, 0], [0, 0]], 1);
        assert_eq!(bs(&mut c, p, q_nz), 2);
        c.field_pic_flag = true;
        let q_dy2 = inter([0, -1], [[0, 2], [0, 0]], 0);
        assert_eq!(bs(&mut c, p, q_dy2), 1);
        c.field_pic_flag = false;
        let bp = inter([0, 1], [[2, 0], [10, 0]], 0);
        let bq = inter([1, 0], [[10, 0], [2, 0]], 0);
        assert_eq!(bs(&mut c, bp, bq), 0);
    }

    #[test]
    fn thresholds_follow_the_tables() {
        let edge = Edge::new(3, (20, 23), (0, -2), false, 8);
        assert_eq!((edge.alpha, edge.beta, edge.t_c0), (9, 3, 1));
        let edge = Edge::new(3, (20, 23), (0, -2), false, 10);
        assert_eq!(
            (edge.alpha, edge.beta, edge.t_c0, edge.max),
            (36, 12, 4, 1023)
        );
        let edge = Edge::new(4, (0, 0), (0, 0), false, 8);
        assert_eq!(edge.filter([10; 4], [10; 4]), None);
        let edge = Edge::new(0, (40, 40), (0, 0), false, 8);
        assert_eq!(edge.filter([10; 4], [11; 4]), None);
    }

    #[test]
    fn a_step_is_smoothed_by_its_strength() {
        let (p, q) = ([100, 100, 100, 100], [110, 110, 110, 110]);
        let edge = |b_s, chroma| Edge::new(b_s, (40, 40), (0, 0), chroma, 8);
        assert_eq!(
            edge(4, false).filter(p, q),
            Some(([104, 103, 101], [106, 108, 109]))
        );
        assert_eq!(
            edge(4, true).filter(p, q),
            Some(([103, 100, 100], [108, 110, 110]))
        );
        assert_eq!(
            edge(1, false).filter(p, q),
            Some(([104, 102, 100], [106, 107, 110]))
        );
        assert_eq!(
            edge(1, true).filter(p, q),
            Some(([104, 100, 100], [106, 110, 110]))
        );
        let rough = [100, 100, 120, 100];
        assert_eq!(
            edge(1, false).filter(rough, q),
            Some(([104, 100, 120], [106, 107, 110]))
        );
        assert_eq!(edge(4, false).filter([100; 4], [180; 4]), None);
    }
}
