#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Neighbour {
    A,
    B,
}

impl Neighbour {
    fn difference(self) -> (i32, i32) {
        match self {
            Self::A => (-1, 0),
            Self::B => (0, -1),
        }
    }
}

pub(super) fn luma4x4_location(luma4x4_blk_idx: usize) -> (i32, i32) {
    let (i8x8, i4x4) = (luma4x4_blk_idx / 4, luma4x4_blk_idx % 4);
    (
        (i8x8 % 2 * 8 + i4x4 % 2 * 4) as i32,
        (i8x8 / 2 * 8 + i4x4 / 2 * 4) as i32,
    )
}

pub(super) fn chroma4x4_location(chroma4x4_blk_idx: usize) -> (i32, i32) {
    (
        (chroma4x4_blk_idx % 2 * 4) as i32,
        (chroma4x4_blk_idx / 2 * 4) as i32,
    )
}

#[derive(Clone, Copy)]
pub(super) struct Position {
    pub curr_mb_addr: usize,
    pub pic_width_in_mbs: usize,
    pub mbaff_frame_flag: bool,
}

impl Position {
    pub(super) fn mbaff_pair_neighbour(
        self,
        n: Neighbour,
        in_slice: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let (pair, width) = (self.curr_mb_addr / 2, self.pic_width_in_mbs);
        let addr = match n {
            Neighbour::A => pair.checked_sub(1).filter(|_| !pair.is_multiple_of(width)),
            Neighbour::B => pair.checked_sub(width),
        };
        addr.map(|p| 2 * p).filter(|&mb| in_slice(mb))
    }

    pub(super) fn neighbouring_location(
        self,
        (x_n, y_n): (i32, i32),
        (max_w, max_h): (i32, i32),
        in_slice: impl Fn(usize) -> bool,
        is_frame: impl Fn(usize) -> bool,
    ) -> Option<NeighbourLocation> {
        if self.mbaff_frame_flag {
            return self.neighbouring_location_mbaff(
                (x_n, y_n),
                (max_w, max_h),
                in_slice,
                is_frame,
            );
        }
        let (curr, width) = (self.curr_mb_addr, self.pic_width_in_mbs);
        let mb_addr_n = match (x_n, y_n) {
            (_, y_n) if y_n >= max_h => None,
            (x_n, 0..) if x_n >= max_w => None,
            (0.., 0..) => {
                return Some(NeighbourLocation {
                    mb_addr: curr,
                    x: x_n as usize,
                    y: y_n as usize,
                });
            }
            (..0, 0..) => curr.checked_sub(1).filter(|_| !curr.is_multiple_of(width)),
            (..0, ..0) => curr
                .checked_sub(width + 1)
                .filter(|_| !curr.is_multiple_of(width)),
            (x_n, ..0) if x_n < max_w => curr.checked_sub(width),
            (_, ..0) => curr
                .checked_sub(width - 1)
                .filter(|_| !(curr + 1).is_multiple_of(width)),
        };
        let mb_addr_n = mb_addr_n.filter(|&mb_addr_n| in_slice(mb_addr_n))?;
        Some(NeighbourLocation {
            mb_addr: mb_addr_n,
            x: ((x_n + max_w) % max_w) as usize,
            y: ((y_n + max_h) % max_h) as usize,
        })
    }

    fn neighbouring_location_mbaff(
        self,
        (x_n, y_n): (i32, i32),
        (max_w, max_h): (i32, i32),
        in_slice: impl Fn(usize) -> bool,
        is_frame: impl Fn(usize) -> bool,
    ) -> Option<NeighbourLocation> {
        if y_n >= max_h || (x_n >= max_w && y_n >= 0) {
            return None;
        }
        let curr = self.curr_mb_addr;
        if x_n >= 0 && y_n >= 0 {
            return Some(NeighbourLocation {
                mb_addr: curr,
                x: x_n as usize,
                y: y_n as usize,
            });
        }
        let (pair, width) = (curr / 2, self.pic_width_in_mbs);
        let curr_frame = is_frame(curr);
        let is_top = curr.is_multiple_of(2);
        let pair_addr = |opt: Option<usize>| opt.map(|p| 2 * p).filter(|&mb| in_slice(mb));
        let mb_a = || pair_addr(pair.checked_sub(1).filter(|_| !pair.is_multiple_of(width)));
        let mb_b = || pair_addr(pair.checked_sub(width));
        let mb_c = || {
            pair_addr(
                pair.checked_sub(width - 1)
                    .filter(|_| !(pair + 1).is_multiple_of(width)),
            )
        };
        let mb_d = || {
            pair_addr(
                pair.checked_sub(width + 1)
                    .filter(|_| !pair.is_multiple_of(width)),
            )
        };

        let (mb_addr_n, y_m) = if x_n < 0 && y_n < 0 {
            match (curr_frame, is_top) {
                (true, true) => (mb_d()? + 1, y_n),
                (true, false) => {
                    let a = mb_a()?;
                    if is_frame(a) {
                        (a, y_n)
                    } else {
                        (a + 1, (y_n + max_h) >> 1)
                    }
                }
                (false, true) => {
                    let d = mb_d()?;
                    if is_frame(d) {
                        (d + 1, 2 * y_n)
                    } else {
                        (d, y_n)
                    }
                }
                (false, false) => (mb_d()? + 1, y_n),
            }
        } else if x_n < 0 {
            let a = mb_a()?;
            mbaff_left(a, is_frame(a), curr_frame, is_top, y_n, max_h)
        } else if x_n < max_w {
            match (curr_frame, is_top) {
                (true, true) => (mb_b()? + 1, y_n),
                (true, false) => (curr - 1, y_n),
                (false, true) => {
                    let b = mb_b()?;
                    if is_frame(b) {
                        (b + 1, 2 * y_n)
                    } else {
                        (b, y_n)
                    }
                }
                (false, false) => (mb_b()? + 1, y_n),
            }
        } else {
            match (curr_frame, is_top) {
                (true, true) => (mb_c()? + 1, y_n),
                (true, false) => return None,
                (false, true) => {
                    let c = mb_c()?;
                    if is_frame(c) {
                        (c + 1, 2 * y_n)
                    } else {
                        (c, y_n)
                    }
                }
                (false, false) => (mb_c()? + 1, y_n),
            }
        };
        Some(NeighbourLocation {
            mb_addr: mb_addr_n,
            x: x_n.rem_euclid(max_w) as usize,
            y: y_m.rem_euclid(max_h) as usize,
        })
    }

    pub(super) fn mb(
        self,
        n: Neighbour,
        in_slice: impl Fn(usize) -> bool,
        is_frame: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let (x_d, y_d) = n.difference();
        self.neighbouring_location((x_d, y_d), (16, 16), in_slice, is_frame)
            .map(|loc| loc.mb_addr)
    }

    pub(super) fn luma8x8(
        self,
        luma8x8_blk_idx: usize,
        n: Neighbour,
        in_slice: impl Fn(usize) -> bool,
        is_frame: impl Fn(usize) -> bool,
    ) -> Option<(usize, usize)> {
        let (x, y) = (
            (luma8x8_blk_idx % 2 * 8) as i32,
            (luma8x8_blk_idx / 2 * 8) as i32,
        );
        let (x_d, y_d) = n.difference();
        let loc = self.neighbouring_location((x + x_d, y + y_d), (16, 16), in_slice, is_frame)?;
        Some((loc.mb_addr, 2 * (loc.y / 8) + loc.x / 8))
    }

    pub(super) fn luma4x4(
        self,
        luma4x4_blk_idx: usize,
        n: Neighbour,
        in_slice: impl Fn(usize) -> bool,
        is_frame: impl Fn(usize) -> bool,
    ) -> Option<(usize, usize)> {
        let (x, y) = luma4x4_location(luma4x4_blk_idx);
        let (x_d, y_d) = n.difference();
        let loc = self.neighbouring_location((x + x_d, y + y_d), (16, 16), in_slice, is_frame)?;
        let luma4x4_blk_idx_n =
            8 * (loc.y / 8) + 4 * (loc.x / 8) + 2 * (loc.y % 8 / 4) + loc.x % 8 / 4;
        Some((loc.mb_addr, luma4x4_blk_idx_n))
    }

    pub(super) fn chroma4x4(
        self,
        chroma4x4_blk_idx: usize,
        n: Neighbour,
        mb_size_c: (i32, i32),
        in_slice: impl Fn(usize) -> bool,
        is_frame: impl Fn(usize) -> bool,
    ) -> Option<(usize, usize)> {
        let (x, y) = chroma4x4_location(chroma4x4_blk_idx);
        let (x_d, y_d) = n.difference();
        let loc = self.neighbouring_location((x + x_d, y + y_d), mb_size_c, in_slice, is_frame)?;
        Some((loc.mb_addr, 2 * (loc.y / 4) + loc.x / 4))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NeighbourLocation {
    pub(super) mb_addr: usize,
    pub(super) x: usize,
    pub(super) y: usize,
}

fn mbaff_left(
    a: usize,
    a_frame: bool,
    curr_frame: bool,
    is_top: bool,
    y_n: i32,
    max_h: i32,
) -> (usize, i32) {
    match (curr_frame, is_top, a_frame) {
        (true, true, true) => (a, y_n),
        (true, true, false) => (a + (y_n & 1) as usize, y_n >> 1),
        (true, false, true) => (a + 1, y_n),
        (true, false, false) => (a + (y_n & 1) as usize, (y_n + max_h) >> 1),
        (false, true, true) if y_n < max_h / 2 => (a, y_n << 1),
        (false, true, true) => (a + 1, (y_n << 1) - max_h),
        (false, true, false) => (a, y_n),
        (false, false, true) if y_n < max_h / 2 => (a, (y_n << 1) + 1),
        (false, false, true) => (a + 1, (y_n << 1) + 1 - max_h),
        (false, false, false) => (a + 1, y_n),
    }
}

#[cfg(test)]
mod tests {
    use super::{Neighbour, NeighbourLocation, Position, luma4x4_location};

    const fn loc(mb_addr: usize, x: usize, y: usize) -> NeighbourLocation {
        NeighbourLocation { mb_addr, x, y }
    }

    #[test]
    fn the_4x4_luma_blocks_scan_as_figure_6_10() {
        let figure = [[0, 1, 4, 5], [2, 3, 6, 7], [8, 9, 12, 13], [10, 11, 14, 15]];
        for (y, row) in figure.iter().enumerate() {
            for (x, &luma4x4_blk_idx) in row.iter().enumerate() {
                let at = (4 * x as i32, 4 * y as i32);
                assert_eq!(luma4x4_location(luma4x4_blk_idx), at);
            }
        }
    }

    #[test]
    fn neighbours_stop_at_the_picture_and_at_the_slice() {
        let position = Position {
            curr_mb_addr: 5,
            pic_width_in_mbs: 4,
            mbaff_frame_flag: false,
        };
        let at =
            |x_n, y_n| position.neighbouring_location((x_n, y_n), (16, 16), |_| true, |_| true);
        assert_eq!(at(3, 7), Some(loc(5, 3, 7)));
        assert_eq!(at(-1, 7), Some(loc(4, 15, 7)));
        assert_eq!(at(3, -1), Some(loc(1, 3, 15)));
        assert_eq!(at(-1, -1), Some(loc(0, 15, 15)));
        assert_eq!(at(16, -1), Some(loc(2, 0, 15)));
        assert_eq!(at(16, 0), None);
        assert_eq!(at(0, 16), None);
        let in_slice = |mb_addr| mb_addr >= 1;
        assert_eq!(
            position.luma4x4(0, Neighbour::A, in_slice, |_| true),
            Some((4, 5))
        );
        assert_eq!(
            position.luma4x4(0, Neighbour::B, in_slice, |_| true),
            Some((1, 10))
        );
        assert_eq!(
            position.luma4x4(3, Neighbour::A, in_slice, |_| true),
            Some((5, 2))
        );
        assert_eq!(
            position.neighbouring_location((-1, -1), (16, 16), in_slice, |_| true),
            None
        );
        let left = Position {
            curr_mb_addr: 4,
            pic_width_in_mbs: 4,
            mbaff_frame_flag: false,
        };
        assert_eq!(left.luma4x4(0, Neighbour::A, |_| true, |_| true), None);
        assert_eq!(
            left.chroma4x4(1, Neighbour::B, (8, 8), |_| true, |_| true),
            Some((0, 3))
        );
        let right = Position {
            curr_mb_addr: 7,
            pic_width_in_mbs: 4,
            mbaff_frame_flag: false,
        };
        let above_right = right.neighbouring_location((16, -1), (16, 16), |_| true, |_| true);
        assert_eq!(above_right, None);
        let first = Position {
            curr_mb_addr: 2,
            pic_width_in_mbs: 4,
            mbaff_frame_flag: false,
        };
        assert_eq!(first.luma4x4(1, Neighbour::B, |_| true, |_| true), None);
        assert_eq!(
            first.luma4x4(1, Neighbour::A, |_| true, |_| true),
            Some((2, 0))
        );
    }

    #[test]
    fn mbaff_neighbours_follow_table_6_4() {
        let pos = |curr| Position {
            curr_mb_addr: curr,
            pic_width_in_mbs: 3,
            mbaff_frame_flag: true,
        };
        let is_frame = |mb| !matches!(mb, 6 | 7);
        assert_eq!(
            pos(8).neighbouring_location((-1, 0), (16, 16), |_| true, is_frame),
            Some(loc(6, 15, 0))
        );
        assert_eq!(
            pos(8).neighbouring_location((-1, 3), (16, 16), |_| true, is_frame),
            Some(loc(7, 15, 1))
        );
        assert_eq!(
            pos(9).neighbouring_location((-1, -1), (16, 16), |_| true, is_frame),
            Some(loc(7, 15, 7))
        );
        assert_eq!(
            pos(9).neighbouring_location((4, -1), (16, 16), |_| true, is_frame),
            Some(loc(8, 4, 15))
        );
        assert_eq!(
            pos(9).neighbouring_location((16, -1), (16, 16), |_| true, is_frame),
            None
        );
        let is_frame = |mb| !matches!(mb, 8 | 9);
        assert_eq!(
            pos(8).neighbouring_location((0, -1), (16, 16), |_| true, is_frame),
            Some(loc(3, 0, 14))
        );
        assert_eq!(
            pos(8).neighbouring_location((-1, 5), (16, 16), |_| true, is_frame),
            Some(loc(6, 15, 10))
        );
        assert_eq!(
            pos(8).neighbouring_location((-1, 9), (16, 16), |_| true, is_frame),
            Some(loc(7, 15, 2))
        );
        assert_eq!(
            pos(9).neighbouring_location((0, -1), (16, 16), |_| true, is_frame),
            Some(loc(3, 0, 15))
        );
    }
}
