use super::construct::{Constructed, Construction};
use super::dpb::Stored;
use super::frame::Frame;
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
        p: &Constructed,
        q: &Constructed,
        blk_p: usize,
        blk_q: usize,
        mb_edge: bool,
        vertical_edge_flag: bool,
    ) -> u8 {
        let switching = |mb: &Constructed| {
            matches!(
                self.slices[mb.slice as usize - 1].slice_type,
                SliceType::Sp | SliceType::Si
            )
        };
        let intra = p.mb_type.is_intra() || q.mb_type.is_intra() || switching(p) || switching(q);
        if intra {
            return if mb_edge && (!self.field_pic_flag || vertical_edge_flag) {
                4
            } else {
                3
            };
        }
        if ((p.non_zero_luma >> blk_p) | (q.non_zero_luma >> blk_q)) & 1 != 0 {
            return 2;
        }
        let ref_pic = |mb: &Constructed, blk: usize, list: usize| -> Option<Stored> {
            let idx = usize::try_from(mb.ref_idx[blk][list]).ok()?;
            self.slices[mb.slice as usize - 1].ref_pic_list[list][idx]
        };
        let rp = [ref_pic(p, blk_p, 0), ref_pic(p, blk_p, 1)];
        let rq = [ref_pic(q, blk_q, 0), ref_pic(q, blk_q, 1)];
        let mv_p = p.mv[blk_p];
        let mv_q = q.mv[blk_q];
        let v_thresh = if self.field_pic_flag { 2 } else { 4 };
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
        let width = self.pic_width_in_mbs;
        let (distance, first) = match vertical_edge_flag {
            true => (1, curr_mb_addr.is_multiple_of(width)),
            false => (width, curr_mb_addr < width),
        };
        let neighbour = curr_mb_addr.checked_sub(distance).filter(|_| !first);
        let neighbour = neighbour
            .map(|mb_addr| &self.macroblocks[mb_addr])
            .filter(|p| slice.disable_deblocking_filter_idc != 2 || p.slice == q.slice);

        let chroma_edge_flag = component > 0;
        let luma_like = !chroma_edge_flag || self.chroma_array_type == 3;
        let (mb_width, mb_height) = self.mb_size(component);
        let (x_p, y_p) = self.origin(curr_mb_addr, (mb_width, mb_height));
        let (across, along) = match vertical_edge_flag {
            true => (mb_width, mb_height),
            false => (mb_height, mb_width),
        };
        let (sub_w, sub_h) = if luma_like { (1, 1) } else { self.sub_c };
        let sub_across = if vertical_edge_flag { sub_w } else { sub_h };
        let seg_len = along / 4;
        for e in (0..across).step_by(4) {
            let p = match (e, neighbour) {
                (0, Some(p)) => p,
                (0, None) => continue,
                _ if luma_like && q.transform_size_8x8_flag && e % 8 == 4 => continue,
                _ => q,
            };
            let q_across = (sub_across * e) / 4;
            let p_across = if e == 0 { 3 } else { q_across - 1 };
            let (x, y) = match vertical_edge_flag {
                true => (x_p + e, y_p),
                false => (x_p, y_p + e),
            };
            let (samples, q0, [in_row, in_column]) =
                frame.samples_at(self.frame_plane(component), self.rows, x, y);
            let (across_step, along_step) = match vertical_edge_flag {
                true => (in_row, in_column),
                false => (in_column, in_row),
            };
            for blk_along in 0..4 {
                let (blk_p, blk_q) = if vertical_edge_flag {
                    (blk_along * 4 + p_across, blk_along * 4 + q_across)
                } else {
                    (p_across * 4 + blk_along, q_across * 4 + blk_along)
                };
                let b_s = self.b_s(p, q, blk_p, blk_q, e == 0, vertical_edge_flag);
                if b_s == 0 {
                    continue;
                }
                let edge = Edge::new(
                    b_s,
                    (p.qp[component].into(), q.qp[component].into()),
                    (slice.filter_offset_a, slice.filter_offset_b),
                    !luma_like,
                    self.bit_depth[usize::from(chroma_edge_flag)],
                );
                for k in blk_along * seg_len..(blk_along + 1) * seg_len {
                    edge.filter_at(samples, q0 + k * along_step, across_step);
                }
            }
        }
    }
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
        let p = inter([0, -1], [[0, 0], [0, 0]], 0);
        let q = inter([0, -1], [[3, 3], [0, 0]], 0);
        assert_eq!(c.b_s(&p, &q, 0, 0, false, true), 0);
        let q_dx4 = inter([0, -1], [[4, 0], [0, 0]], 0);
        assert_eq!(c.b_s(&p, &q_dx4, 0, 0, false, true), 1);
        let q_r1 = inter([1, -1], [[0, 0], [0, 0]], 0);
        assert_eq!(c.b_s(&p, &q_r1, 0, 0, false, true), 1);
        let q_nz = inter([0, -1], [[0, 0], [0, 0]], 1);
        assert_eq!(c.b_s(&p, &q_nz, 0, 0, false, true), 2);
        c.field_pic_flag = true;
        let q_dy2 = inter([0, -1], [[0, 2], [0, 0]], 0);
        assert_eq!(c.b_s(&p, &q_dy2, 0, 0, false, true), 1);
        c.field_pic_flag = false;
        let bp = inter([0, 1], [[2, 0], [10, 0]], 0);
        let bq = inter([1, 0], [[10, 0], [2, 0]], 0);
        assert_eq!(c.b_s(&bp, &bq, 0, 0, false, true), 0);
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
