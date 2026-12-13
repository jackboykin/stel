use super::super::Error;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Neighbouring {
    pub corner: Option<i32>,
    pub above: Option<[i32; 16]>,
    pub above_right: Option<[i32; 8]>,
    pub left: Option<[i32; 16]>,
}

const NOT_AVAILABLE: Error =
    Error::Invalid("8.3: an intra prediction mode whose neighbouring samples are not available");

fn dc(above: Option<&[i32]>, left: Option<&[i32]>, bit_depth: u8) -> i32 {
    let sum = |samples: &[i32]| samples.iter().sum::<i32>();
    match (above, left) {
        (Some(above), Some(left)) => {
            let n = (above.len() + left.len()) as i32;
            (sum(above) + sum(left) + n / 2) / n
        }
        (Some(one), None) | (None, Some(one)) => {
            let n = one.len() as i32;
            (sum(one) + n / 2) / n
        }
        (None, None) => 1 << (bit_depth - 1),
    }
}

pub(super) fn intra_4x4(
    intra4x4_pred_mode: u8,
    p: &Neighbouring,
    bit_depth: u8,
) -> Result<[[i32; 4]; 4], Error> {
    intra_nxn::<4>(intra4x4_pred_mode, p, bit_depth)
}

pub(super) fn intra_8x8(
    intra8x8_pred_mode: u8,
    p: &Neighbouring,
    bit_depth: u8,
) -> Result<[[i32; 8]; 8], Error> {
    let filtered = filter_8x8_reference(p);
    intra_nxn::<8>(intra8x8_pred_mode, &filtered, bit_depth)
}

fn filter_8x8_reference(p: &Neighbouring) -> Neighbouring {
    let raw_above = p.above.map(|a| {
        let right = p.above_right.unwrap_or([a[7]; 8]);
        core::array::from_fn::<i32, 16, _>(|x| if x < 8 { a[x] } else { right[x - 8] })
    });
    let above = raw_above.map(|a| {
        core::array::from_fn(|x| match x {
            0 => match p.corner {
                Some(c) => (c + 2 * a[0] + a[1] + 2) >> 2,
                None => (3 * a[0] + a[1] + 2) >> 2,
            },
            15 => (a[14] + 3 * a[15] + 2) >> 2,
            _ => (a[x - 1] + 2 * a[x] + a[x + 1] + 2) >> 2,
        })
    });
    let corner = p.corner.map(|c| match (raw_above, p.left) {
        (Some(a), Some(l)) => (a[0] + 2 * c + l[0] + 2) >> 2,
        (Some(a), None) => (3 * c + a[0] + 2) >> 2,
        (None, Some(l)) => (3 * c + l[0] + 2) >> 2,
        (None, None) => c,
    });
    let left = p.left.map(|l| {
        core::array::from_fn(|y| match y {
            0 => match p.corner {
                Some(c) => (c + 2 * l[0] + l[1] + 2) >> 2,
                None => (3 * l[0] + l[1] + 2) >> 2,
            },
            7 => (l[6] + 3 * l[7] + 2) >> 2,
            1..=6 => (l[y - 1] + 2 * l[y] + l[y + 1] + 2) >> 2,
            _ => 0,
        })
    });
    Neighbouring {
        corner,
        above,
        above_right: above.map(|a| core::array::from_fn(|x| a[8 + x])),
        left,
    }
}

fn intra_nxn<const N: usize>(
    mode: u8,
    p: &Neighbouring,
    bit_depth: u8,
) -> Result<[[i32; N]; N], Error> {
    let n = N as i32;
    let above = p.above.map(|above| {
        let right = p.above_right.unwrap_or([above[N - 1]; 8]);
        core::array::from_fn::<i32, 16, _>(|x| {
            if x < N {
                above[x]
            } else if x < 2 * N {
                right[x - N]
            } else {
                0
            }
        })
    });
    let needs = |above: bool, left: bool, corner: bool| {
        let has = (!above || p.above.is_some())
            && (!left || p.left.is_some())
            && (!corner || p.corner.is_some());
        has.then_some(()).ok_or(NOT_AVAILABLE)
    };
    let above = above.unwrap_or_default();
    let left = p.left.unwrap_or_default();
    let corner = p.corner.unwrap_or_default();
    let p = |x: i32, y: i32| match (x, y) {
        (-1, -1) => corner,
        (x, -1) => above[x as usize],
        (_, y) => left[y as usize],
    };
    let each = |sample: &dyn Fn(i32, i32) -> i32| {
        core::array::from_fn(|y| core::array::from_fn(|x| sample(x as i32, y as i32)))
    };
    let three = |a: i32, b: i32, c: i32| (a + 2 * b + c + 2) >> 2;
    let two = |a: i32, b: i32| (a + b + 1) >> 1;
    Ok(match mode {
        0 => {
            needs(true, false, false)?;
            each(&|x, _| p(x, -1))
        }
        1 => {
            needs(false, true, false)?;
            each(&|_, y| p(-1, y))
        }
        2 => {
            let above = needs(true, false, false).ok().map(|()| &above[..N]);
            let left = needs(false, true, false).ok().map(|()| &left[..N]);
            [[dc(above, left, bit_depth); N]; N]
        }
        3 => {
            needs(true, false, false)?;
            each(&|x, y| {
                if (x, y) == (n - 1, n - 1) {
                    (p(2 * n - 2, -1) + 3 * p(2 * n - 1, -1) + 2) >> 2
                } else {
                    three(p(x + y, -1), p(x + y + 1, -1), p(x + y + 2, -1))
                }
            })
        }
        4 => {
            needs(true, true, true)?;
            each(&|x, y| {
                if x > y {
                    three(p(x - y - 2, -1), p(x - y - 1, -1), p(x - y, -1))
                } else if x < y {
                    three(p(-1, y - x - 2), p(-1, y - x - 1), p(-1, y - x))
                } else {
                    three(p(0, -1), p(-1, -1), p(-1, 0))
                }
            })
        }
        5 => {
            needs(true, true, true)?;
            each(&|x, y| {
                let across = x - (y >> 1);
                let z = 2 * x - y;
                if z >= 0 && z % 2 == 0 {
                    two(p(across - 1, -1), p(across, -1))
                } else if z > 0 {
                    three(p(across - 2, -1), p(across - 1, -1), p(across, -1))
                } else if z == -1 {
                    three(p(-1, 0), p(-1, -1), p(0, -1))
                } else {
                    three(
                        p(-1, y - 2 * x - 1),
                        p(-1, y - 2 * x - 2),
                        p(-1, y - 2 * x - 3),
                    )
                }
            })
        }
        6 => {
            needs(true, true, true)?;
            each(&|x, y| {
                let down = y - (x >> 1);
                let z = 2 * y - x;
                if z >= 0 && z % 2 == 0 {
                    two(p(-1, down - 1), p(-1, down))
                } else if z > 0 {
                    three(p(-1, down - 2), p(-1, down - 1), p(-1, down))
                } else if z == -1 {
                    three(p(-1, 0), p(-1, -1), p(0, -1))
                } else {
                    three(
                        p(x - 2 * y - 1, -1),
                        p(x - 2 * y - 2, -1),
                        p(x - 2 * y - 3, -1),
                    )
                }
            })
        }
        7 => {
            needs(true, false, false)?;
            each(&|x, y| {
                let across = x + (y >> 1);
                if y % 2 == 0 {
                    two(p(across, -1), p(across + 1, -1))
                } else {
                    three(p(across, -1), p(across + 1, -1), p(across + 2, -1))
                }
            })
        }
        _ => {
            needs(false, true, false)?;
            let limit = 2 * n - 3;
            each(&|x, y| {
                let down = y + (x >> 1);
                let z = x + 2 * y;
                if z < limit && z % 2 == 0 {
                    two(p(-1, down), p(-1, down + 1))
                } else if z < limit {
                    three(p(-1, down), p(-1, down + 1), p(-1, down + 2))
                } else if z == limit {
                    (p(-1, n - 2) + 3 * p(-1, n - 1) + 2) >> 2
                } else {
                    p(-1, n - 1)
                }
            })
        }
    })
}

fn plane(
    p: &Neighbouring,
    (width, height): (usize, usize),
    (weight_h, weight_v): (i32, i32),
    bit_depth: u8,
) -> Result<[[i32; 16]; 16], Error> {
    let above = p.above.ok_or(NOT_AVAILABLE)?;
    let left = p.left.ok_or(NOT_AVAILABLE)?;
    let corner = p.corner.ok_or(NOT_AVAILABLE)?;
    let gradient = |edge: &[i32; 16], length: usize| {
        let half = length / 2;
        let before = |at: usize| at.checked_sub(1).map_or(corner, |at| edge[at]);
        (0..half)
            .map(|i| (i as i32 + 1) * (edge[half + i] - before(half - 1 - i)))
            .sum::<i32>()
    };
    let a = 16 * (left[height - 1] + above[width - 1]);
    let b = (weight_h * gradient(&above, width) + 32) >> 6;
    let c = (weight_v * gradient(&left, height) + 32) >> 6;
    let max = (1 << bit_depth) - 1;
    let (centre_x, centre_y) = (width as i32 / 2 - 1, height as i32 / 2 - 1);
    Ok(core::array::from_fn(|y| {
        core::array::from_fn(|x| {
            let sample = a + b * (x as i32 - centre_x) + c * (y as i32 - centre_y) + 16;
            (sample >> 5).clamp(0, max)
        })
    }))
}

pub(super) fn intra_16x16(
    intra16x16_pred_mode: u8,
    p: &Neighbouring,
    bit_depth: u8,
) -> Result<[[i32; 16]; 16], Error> {
    Ok(match intra16x16_pred_mode {
        0 => [p.above.ok_or(NOT_AVAILABLE)?; 16],
        1 => p.left.ok_or(NOT_AVAILABLE)?.map(|left| [left; 16]),
        2 => {
            let (above, left) = (p.above.as_ref(), p.left.as_ref());
            let dc = dc(above.map(|a| &a[..]), left.map(|l| &l[..]), bit_depth);
            [[dc; 16]; 16]
        }
        _ => plane(p, (16, 16), (5, 5), bit_depth)?,
    })
}

pub(super) fn intra_chroma_dc(
    above: Option<&[i32]>,
    left: [Option<[i32; 4]>; 4],
    (mb_width_c, mb_height_c): (usize, usize),
    bit_depth: u8,
) -> [[i32; 16]; 16] {
    let mut pred = [[0; 16]; 16];
    for y_o in (0..mb_height_c).step_by(4) {
        let left_blk = left[y_o / 4].as_ref().map(|b| &b[..]);
        for x_o in (0..mb_width_c).step_by(4) {
            let above_blk = above.map(|a| &a[x_o..x_o + 4]);
            let val = match (x_o > 0, y_o > 0) {
                (true, false) if above_blk.is_some() => dc(above_blk, None, bit_depth),
                (false, true) if left_blk.is_some() => dc(None, left_blk, bit_depth),
                _ => dc(above_blk, left_blk, bit_depth),
            };
            for row in &mut pred[y_o..y_o + 4] {
                row[x_o..x_o + 4].fill(val);
            }
        }
    }
    pred
}

pub(super) fn intra_chroma(
    intra_chroma_pred_mode: u8,
    p: &Neighbouring,
    (mb_width_c, mb_height_c): (usize, usize),
    bit_depth: u8,
) -> Result<[[i32; 16]; 16], Error> {
    let pred = match intra_chroma_pred_mode {
        0 => {
            let left =
                core::array::from_fn(|k| p.left.map(|l| core::array::from_fn(|i| l[4 * k + i])));
            intra_chroma_dc(
                p.above.as_ref().map(|a| &a[..]),
                left,
                (mb_width_c, mb_height_c),
                bit_depth,
            )
        }
        1 => p.left.ok_or(NOT_AVAILABLE)?.map(|left| [left; 16]),
        2 => [p.above.ok_or(NOT_AVAILABLE)?; 16],
        _ => {
            let weight_v = if mb_height_c == 16 { 5 } else { 34 };
            plane(p, (mb_width_c, mb_height_c), (34, weight_v), bit_depth)?
        }
    };
    Ok(pred)
}

#[cfg(test)]
mod tests {
    use super::{Neighbouring, intra_4x4, intra_16x16, intra_chroma};

    fn neighbours() -> Neighbouring {
        let mut above = [0; 16];
        above[..4].copy_from_slice(&[1, 2, 3, 4]);
        let mut left = [0; 16];
        left[..4].copy_from_slice(&[9, 10, 11, 12]);
        Neighbouring {
            corner: Some(13),
            above: Some(above),
            above_right: Some([5, 6, 7, 8, 0, 0, 0, 0]),
            left: Some(left),
        }
    }

    #[test]
    fn each_intra_4x4_mode() {
        let p = neighbours();
        let pred = |mode| intra_4x4(mode, &p, 8).unwrap();
        assert_eq!(pred(0), [[1, 2, 3, 4]; 4]);
        assert_eq!(pred(1), [[9; 4], [10; 4], [11; 4], [12; 4]]);
        assert_eq!(pred(2), [[7; 4]; 4]);
        assert_eq!(
            pred(3),
            [[2, 3, 4, 5], [3, 4, 5, 6], [4, 5, 6, 7], [5, 6, 7, 8]]
        );
        assert_eq!(
            pred(4),
            [[9, 4, 2, 3], [10, 9, 4, 2], [10, 10, 9, 4], [11, 10, 10, 9]]
        );
        assert_eq!(
            pred(5),
            [[7, 2, 3, 4], [9, 4, 2, 3], [10, 7, 2, 3], [10, 9, 4, 2]]
        );
        assert_eq!(
            pred(6),
            [
                [11, 9, 4, 2],
                [10, 10, 11, 9],
                [11, 10, 10, 10],
                [12, 11, 11, 10]
            ]
        );
        assert_eq!(
            pred(7),
            [[2, 3, 4, 5], [2, 3, 4, 5], [3, 4, 5, 6], [3, 4, 5, 6]]
        );
        assert_eq!(
            pred(8),
            [
                [10, 10, 11, 11],
                [11, 11, 12, 12],
                [12, 12, 12, 12],
                [12; 4]
            ]
        );
    }

    #[test]
    fn what_is_not_there_is_not_predicted_from() {
        let p = neighbours();
        let no_right = Neighbouring {
            above_right: None,
            ..p
        };
        let pred = intra_4x4(3, &no_right, 8).unwrap();
        assert_eq!(pred, [[2, 3, 4, 4], [3, 4, 4, 4], [4; 4], [4; 4]]);
        let no_above = Neighbouring {
            above: None,
            above_right: None,
            corner: None,
            ..p
        };
        assert_eq!(intra_4x4(2, &no_above, 8), Ok([[11; 4]; 4]));
        assert_eq!(
            intra_4x4(1, &no_above, 8),
            Ok([[9; 4], [10; 4], [11; 4], [12; 4]])
        );
        for mode in [0, 3, 4, 5, 6, 7] {
            assert!(intra_4x4(mode, &no_above, 8).is_err());
        }
        let nothing = Neighbouring::default();
        assert_eq!(intra_4x4(2, &nothing, 10), Ok([[512; 4]; 4]));
        assert_eq!(intra_16x16(2, &nothing, 8), Ok([[128; 16]; 16]));
        assert!(intra_16x16(3, &no_above, 8).is_err());
    }

    #[test]
    fn a_plane_follows_its_edges() {
        let p = Neighbouring {
            corner: Some(10),
            above: Some(core::array::from_fn(|x| 12 + 2 * x as i32)),
            above_right: None,
            left: Some(core::array::from_fn(|y| 11 + y as i32)),
        };
        let luma = intra_16x16(3, &p, 8).unwrap();
        let chroma = intra_chroma(3, &p, (8, 8), 8).unwrap();
        let tall = intra_chroma(3, &p, (8, 16), 8).unwrap();
        for y in 0..16 {
            for x in 0..16 {
                let plane = 13 + 2 * x as i32 + y as i32;
                assert_eq!(luma[y][x], plane);
                if x < 8 {
                    assert_eq!(tall[y][x], plane);
                }
                if x < 8 && y < 8 {
                    assert_eq!(chroma[y][x], plane);
                }
            }
        }
        assert_eq!(intra_16x16(0, &p, 8).unwrap()[15], p.above.unwrap());
        assert_eq!(intra_16x16(1, &p, 8).unwrap()[15], [26; 16]);
    }

    #[test]
    fn chroma_dc_by_where_a_block_is() {
        let p = Neighbouring {
            corner: None,
            above: Some(core::array::from_fn(|x| if x < 4 { 10 } else { 20 })),
            above_right: None,
            left: Some(core::array::from_fn(|y| if y < 4 { 30 } else { 50 })),
        };
        let pred = intra_chroma(0, &p, (8, 8), 8).unwrap();
        assert_eq!((pred[0][0], pred[0][4]), (20, 20));
        assert_eq!((pred[4][0], pred[4][4]), (50, 35));
        let no_above = Neighbouring { above: None, ..p };
        let pred = intra_chroma(0, &no_above, (8, 8), 8).unwrap();
        assert_eq!((pred[0][0], pred[0][4]), (30, 30));
        assert_eq!((pred[4][0], pred[4][4]), (50, 50));
        let no_left = Neighbouring { left: None, ..p };
        let pred = intra_chroma(0, &no_left, (8, 16), 8).unwrap();
        assert_eq!((pred[0][0], pred[0][4]), (10, 20));
        assert_eq!((pred[12][0], pred[12][4]), (10, 20));
        assert!(intra_chroma(1, &no_left, (8, 8), 8).is_err());
    }
}
