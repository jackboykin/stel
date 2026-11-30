use super::props::{Axis, Timing};

pub const BLOCK: usize = 128;

const DESCRIPTORS: usize = 54;
const DESCRIPTOR: usize = 18;
const CTA_EXTENSION: u8 = 0x02;
const CTA_DESCRIPTORS_AT: usize = 2;
const RANGE_LIMITS: u8 = 0xfd;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub timing: Timing,
    pub hsync_low: bool,
    pub vsync_low: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub min_hz: u16,
    pub max_hz: u16,
    pub max_clock_hz: u32,
}

fn descriptors(edid: &[u8]) -> impl Iterator<Item = &[u8; DESCRIPTOR]> {
    let (blocks, _) = edid.as_chunks::<BLOCK>();
    blocks.iter().enumerate().flat_map(|(index, block)| {
        let from = match (index, block[0]) {
            (0, _) => DESCRIPTORS,
            (_, CTA_EXTENSION) if block[CTA_DESCRIPTORS_AT] >= 4 => {
                block[CTA_DESCRIPTORS_AT].into()
            }
            _ => BLOCK,
        };
        let held = block.get(from..BLOCK - 1).unwrap_or(&[]);
        held.as_chunks::<DESCRIPTOR>().0.iter()
    })
}

fn joined(low: u8, high: u8) -> u16 {
    u16::from(high) << 8 | u16::from(low)
}

fn detailed(d: &[u8; DESCRIPTOR]) -> Option<Mode> {
    let pixel_clock_hz = u32::from(joined(d[0], d[1])) * 10_000;
    let flags = d[17];
    let axis = |active, blank, front_porch, sync| {
        let fits = active != 0 && u32::from(front_porch) + u32::from(sync) <= u32::from(blank);
        fits.then_some(Axis {
            total: active + blank,
            active,
            front_porch,
            sync,
        })
    };
    let h = axis(
        joined(d[2], d[4] >> 4),
        joined(d[3], d[4] & 0xf),
        joined(d[8], d[11] >> 6),
        joined(d[9], d[11] >> 4 & 3),
    )?;
    let v = axis(
        joined(d[5], d[7] >> 4),
        joined(d[6], d[7] & 0xf),
        u16::from(d[10] >> 4) | u16::from(d[11] >> 2 & 3) << 4,
        u16::from(d[10] & 0xf) | u16::from(d[11] & 3) << 4,
    )?;
    let separate = flags & 0x18 == 0x18;
    (pixel_clock_hz != 0 && flags & 0x80 == 0).then_some(Mode {
        timing: Timing {
            pixel_clock_hz,
            h,
            v,
        },
        hsync_low: separate && flags & 0x02 == 0,
        vsync_low: separate && flags & 0x04 == 0,
    })
}

pub fn modes(edid: &[u8], each: impl FnMut(Mode)) {
    descriptors(edid).filter_map(detailed).for_each(each);
}

pub fn range(edid: &[u8]) -> Option<Range> {
    let d = descriptors(edid).find(|d| d[..3] == [0; 3] && d[3] == RANGE_LIMITS)?;
    let rate = |byte: u8, offset: bool| u16::from(byte) + 255 * u16::from(offset);
    let offsets = d[4] & 3;
    Some(Range {
        min_hz: rate(d[5], offsets == 3),
        max_hz: rate(d[6], offsets >= 2),
        max_clock_hz: u32::from(d[9]) * 10_000_000,
    })
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use super::super::mock::XFA240_EDID;
    use super::*;

    fn mode(pixel_clock_hz: u32, h: [u16; 4], v: [u16; 4], low: [bool; 2]) -> Mode {
        let axis = |[total, active, front_porch, sync]: [u16; 4]| Axis {
            total,
            active,
            front_porch,
            sync,
        };
        Mode {
            timing: Timing {
                pixel_clock_hz,
                h: axis(h),
                v: axis(v),
            },
            hsync_low: low[0],
            vsync_low: low[1],
        }
    }

    #[test]
    fn a_monitors_timings_are_read_from_both_its_blocks() {
        let mut found = Vec::new();
        modes(XFA240_EDID, |m| found.push(m));
        assert_eq!(
            found,
            [
                mode(
                    148_500_000,
                    [2200, 1920, 88, 44],
                    [1125, 1080, 4, 5],
                    [false; 2]
                ),
                mode(
                    325_080_000,
                    [2056, 1920, 24, 32],
                    [1098, 1080, 3, 5],
                    [false; 2]
                ),
                mode(
                    285_500_000,
                    [2080, 1920, 48, 32],
                    [1144, 1080, 3, 5],
                    [false, true]
                ),
                mode(
                    235_500_000,
                    [2080, 1920, 48, 32],
                    [1133, 1080, 3, 5],
                    [false, true]
                ),
                mode(27_000_000, [858, 720, 16, 62], [525, 480, 9, 6], [true; 2]),
                mode(
                    74_250_000,
                    [1650, 1280, 110, 40],
                    [750, 720, 5, 5],
                    [false; 2]
                ),
                mode(27_000_000, [864, 720, 12, 64], [625, 576, 5, 5], [true; 2]),
            ]
        );
        let limits = Range {
            min_hz: 48,
            max_hz: 146,
            max_clock_hz: 330_000_000,
        };
        assert_eq!(range(XFA240_EDID), Some(limits));
    }

    #[test]
    fn a_descriptor_that_is_no_progressive_timing_is_passed_over() {
        let count = |edid: &[u8]| {
            let mut n = 0;
            modes(edid, |_| n += 1);
            n
        };
        assert_eq!(count(XFA240_EDID), 7);
        assert_eq!(count(&XFA240_EDID[..BLOCK]), 2);
        for (at, byte) in [
            (DESCRIPTORS + 17, 0x9e),
            (DESCRIPTORS + 9, 0xff),
            (DESCRIPTORS + 2, 0),
        ] {
            let mut edid = XFA240_EDID.to_vec();
            edid[at] = byte;
            if at == DESCRIPTORS + 2 {
                edid[DESCRIPTORS + 4] &= 0x0f;
            }
            assert_eq!(count(&edid), 6, "byte {at}");
        }
        for (at, byte) in [(BLOCK, 0x70), (BLOCK + CTA_DESCRIPTORS_AT, 0)] {
            let mut edid = XFA240_EDID.to_vec();
            edid[at] = byte;
            assert_eq!(count(&edid), 2, "byte {at}");
        }
    }

    #[test]
    fn a_range_past_255_hz_has_its_offset_flags() {
        let mut edid = XFA240_EDID.to_vec();
        let limits = DESCRIPTORS + 2 * DESCRIPTOR;
        (edid[limits + 4], edid[limits + 5], edid[limits + 6]) = (2, 48, 105);
        assert_eq!(range(&edid).map(|r| (r.min_hz, r.max_hz)), Some((48, 360)));
        edid[limits + 4] = 3;
        assert_eq!(range(&edid).map(|r| (r.min_hz, r.max_hz)), Some((303, 360)));
        edid[limits + 3] = 0xfc;
        assert_eq!(range(&edid), None);
    }
}
