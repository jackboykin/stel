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
}

impl Position {
    pub(super) fn neighbouring_location(
        self,
        (x_n, y_n): (i32, i32),
        (max_w, max_h): (i32, i32),
        in_slice: impl Fn(usize) -> bool,
    ) -> Option<(usize, usize, usize)> {
        let (curr, width) = (self.curr_mb_addr, self.pic_width_in_mbs);
        let mb_addr_n = match (x_n, y_n) {
            (_, y_n) if y_n >= max_h => None,
            (x_n, 0..) if x_n >= max_w => None,
            (0.., 0..) => return Some((curr, x_n as usize, y_n as usize)),
            (..0, 0..) => curr.checked_sub(1).filter(|_| curr % width != 0),
            (..0, ..0) => curr.checked_sub(width + 1).filter(|_| curr % width != 0),
            (x_n, ..0) if x_n < max_w => curr.checked_sub(width),
            (_, ..0) => curr
                .checked_sub(width - 1)
                .filter(|_| (curr + 1) % width != 0),
        };
        let mb_addr_n = mb_addr_n.filter(|&mb_addr_n| in_slice(mb_addr_n))?;
        Some((
            mb_addr_n,
            ((x_n + max_w) % max_w) as usize,
            ((y_n + max_h) % max_h) as usize,
        ))
    }

    pub(super) fn mb(self, n: Neighbour, in_slice: impl Fn(usize) -> bool) -> Option<usize> {
        let (x_d, y_d) = n.difference();
        self.neighbouring_location((x_d, y_d), (16, 16), in_slice)
            .map(|(mb_addr_n, _, _)| mb_addr_n)
    }

    pub(super) fn luma8x8(
        self,
        luma8x8_blk_idx: usize,
        n: Neighbour,
        in_slice: impl Fn(usize) -> bool,
    ) -> Option<(usize, usize)> {
        let (x, y) = (
            (luma8x8_blk_idx % 2 * 8) as i32,
            (luma8x8_blk_idx / 2 * 8) as i32,
        );
        let (x_d, y_d) = n.difference();
        let (mb_addr_n, x_w, y_w) =
            self.neighbouring_location((x + x_d, y + y_d), (16, 16), in_slice)?;
        Some((mb_addr_n, 2 * (y_w / 8) + x_w / 8))
    }

    pub(super) fn luma4x4(
        self,
        luma4x4_blk_idx: usize,
        n: Neighbour,
        in_slice: impl Fn(usize) -> bool,
    ) -> Option<(usize, usize)> {
        let (x, y) = luma4x4_location(luma4x4_blk_idx);
        let (x_d, y_d) = n.difference();
        let (mb_addr_n, x_w, y_w) =
            self.neighbouring_location((x + x_d, y + y_d), (16, 16), in_slice)?;
        let luma4x4_blk_idx_n = 8 * (y_w / 8) + 4 * (x_w / 8) + 2 * (y_w % 8 / 4) + x_w % 8 / 4;
        Some((mb_addr_n, luma4x4_blk_idx_n))
    }

    pub(super) fn chroma4x4(
        self,
        chroma4x4_blk_idx: usize,
        n: Neighbour,
        mb_size_c: (i32, i32),
        in_slice: impl Fn(usize) -> bool,
    ) -> Option<(usize, usize)> {
        let (x, y) = chroma4x4_location(chroma4x4_blk_idx);
        let (x_d, y_d) = n.difference();
        let (mb_addr_n, x_w, y_w) =
            self.neighbouring_location((x + x_d, y + y_d), mb_size_c, in_slice)?;
        Some((mb_addr_n, 2 * (y_w / 4) + x_w / 4))
    }
}

#[cfg(test)]
mod tests {
    use super::{Neighbour, Position, luma4x4_location};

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
        };
        let at = |x_n, y_n| position.neighbouring_location((x_n, y_n), (16, 16), |_| true);
        assert_eq!(at(3, 7), Some((5, 3, 7)));
        assert_eq!(at(-1, 7), Some((4, 15, 7)));
        assert_eq!(at(3, -1), Some((1, 3, 15)));
        assert_eq!(at(-1, -1), Some((0, 15, 15)));
        assert_eq!(at(16, -1), Some((2, 0, 15)));
        assert_eq!(at(16, 0), None);
        assert_eq!(at(0, 16), None);
        let in_slice = |mb_addr| mb_addr >= 1;
        assert_eq!(position.luma4x4(0, Neighbour::A, in_slice), Some((4, 5)));
        assert_eq!(position.luma4x4(0, Neighbour::B, in_slice), Some((1, 10)));
        assert_eq!(position.luma4x4(3, Neighbour::A, in_slice), Some((5, 2)));
        assert_eq!(
            position.neighbouring_location((-1, -1), (16, 16), in_slice),
            None
        );
        let left = Position {
            curr_mb_addr: 4,
            pic_width_in_mbs: 4,
        };
        assert_eq!(left.luma4x4(0, Neighbour::A, |_| true), None);
        assert_eq!(
            left.chroma4x4(1, Neighbour::B, (8, 8), |_| true),
            Some((0, 3))
        );
        let right = Position {
            curr_mb_addr: 7,
            pic_width_in_mbs: 4,
        };
        let above_right = right.neighbouring_location((16, -1), (16, 16), |_| true);
        assert_eq!(above_right, None);
        let first = Position {
            curr_mb_addr: 2,
            pic_width_in_mbs: 4,
        };
        assert_eq!(first.luma4x4(1, Neighbour::B, |_| true), None);
        assert_eq!(first.luma4x4(1, Neighbour::A, |_| true), Some((2, 0)));
    }
}
