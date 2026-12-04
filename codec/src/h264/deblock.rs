use super::construct::{Constructed, Construction};
use super::frame::Frame;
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
    fn b_s(&self, p: &Constructed, q: &Constructed, mb_edge: bool, vertical_edge_flag: bool) -> u8 {
        let switching =
            |macroblock: &Constructed| self.slices[macroblock.slice as usize - 1].switching;
        let intra = p.mb_type.is_intra() || q.mb_type.is_intra() || switching(p) || switching(q);
        match intra {
            true if mb_edge && (!self.field_pic_flag || vertical_edge_flag) => 4,
            true => 3,
            false => 0,
        }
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
        for e in (0..across).step_by(4) {
            let p = match (e, neighbour) {
                (0, Some(p)) => p,
                (0, None) => continue,
                _ if luma_like && q.transform_size_8x8_flag && e % 8 == 4 => continue,
                _ => q,
            };
            let edge = Edge::new(
                self.b_s(p, q, e == 0, vertical_edge_flag),
                (p.qp[component].into(), q.qp[component].into()),
                (slice.filter_offset_a, slice.filter_offset_b),
                !luma_like,
                self.bit_depth[usize::from(chroma_edge_flag)],
            );
            let (x, y) = match vertical_edge_flag {
                true => (x_p + e, y_p),
                false => (x_p, y_p + e),
            };
            let (samples, q0, [in_row, in_column]) = frame.samples_at(component, self.rows, x, y);
            let (across, along_step) = match vertical_edge_flag {
                true => (in_row, in_column),
                false => (in_column, in_row),
            };
            for k in 0..along {
                edge.filter_at(samples, q0 + k * along_step, across);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Edge;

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
