use super::props::{Axis, Timing};

pub const BLOCK: usize = 128;
const SUM: usize = BLOCK - 1;

const DESCRIPTORS: usize = 54;
const DESCRIPTOR: usize = 18;
const CTA_EXTENSION: u8 = 0x02;
const CTA_DESCRIPTORS_AT: usize = 2;
const RANGE_LIMITS: u8 = 0xfd;

const DISPLAYID_EXTENSION: u8 = 0x70;
const SECTION_HEADER: usize = 4;
const TYPE_I: u8 = 0x03;
const TYPE_VII: u8 = 0x22;
const TIMING_RANGE: u8 = 0x09;
const DYNAMIC_RANGE: u8 = 0x25;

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
        let held = block.get(from..SUM).unwrap_or(&[]);
        held.as_chunks::<DESCRIPTOR>().0.iter()
    })
}

struct DisplayIdBlock<'a> {
    tag: u8,
    revision: u8,
    payload: &'a [u8],
}

fn displayid_blocks(edid: &[u8]) -> impl Iterator<Item = DisplayIdBlock<'_>> {
    let (blocks, _) = edid.as_chunks::<BLOCK>();
    let sections = blocks
        .iter()
        .skip(1)
        .filter(|b| b[0] == DISPLAYID_EXTENSION);
    sections.flat_map(|block| {
        let section = &block[1..SUM];
        let len = SECTION_HEADER + usize::from(section[1]) + 1;
        let summed = section
            .get(..len)
            .filter(|s| s.iter().fold(0u8, |a, b| a.wrapping_add(*b)) == 0);
        let held = summed.and_then(|s| s.get(SECTION_HEADER..)?.split_last());
        let mut rest = held.map_or(&[][..], |(_, data)| data);
        core::iter::from_fn(move || {
            let (&[tag, revision, size], after) = rest.split_first_chunk()?;
            let (payload, next) = after.split_at_checked(size.into())?;
            rest = next;
            Some(DisplayIdBlock {
                tag,
                revision,
                payload,
            })
        })
    })
}

fn displayid_detailed(d: &[u8; 20], unit_hz: u32) -> Option<Mode> {
    let word = |at: usize| u32::from(d[at]) | u32::from(d[at + 1]) << 8;
    let axis = |at: usize| {
        let [active, blank, front_porch, sync] =
            [(0, 0xffff), (2, 0xffff), (4, 0x7fff), (6, 0xffff)]
                .map(|(o, m)| (word(at + o) & m) + 1);
        let held = |v: u32| u16::try_from(v).ok();
        let fits = front_porch + sync <= blank;
        let axis = Axis {
            total: held(active + blank)?,
            active: held(active)?,
            front_porch: held(front_porch)?,
            sync: held(sync)?,
        };
        fits.then_some((axis, word(at + 4) & 0x8000 == 0))
    };
    let clock = (u32::from(d[0]) | u32::from(d[1]) << 8 | u32::from(d[2]) << 16) + 1;
    let ((h, hsync_low), (v, vsync_low)) = (axis(4)?, axis(12)?);
    (d[3] & 0x10 == 0).then_some(Mode {
        timing: Timing {
            pixel_clock_hz: clock.checked_mul(unit_hz)?,
            h,
            v,
        },
        hsync_low,
        vsync_low,
    })
}

fn displayid_modes(edid: &[u8]) -> impl Iterator<Item = Mode> {
    displayid_blocks(edid).flat_map(|block| {
        let kind = match block.tag {
            TYPE_I => Some((20, 10_000)),
            TYPE_VII => Some((20 + usize::from(block.revision >> 4 & 7), 1_000)),
            _ => None,
        };
        kind.into_iter().flat_map(move |(size, unit_hz)| {
            block
                .payload
                .chunks_exact(size)
                .filter_map(move |d| displayid_detailed(d.first_chunk()?, unit_hz))
        })
    })
}

fn displayid_range(block: DisplayIdBlock<'_>) -> Option<Range> {
    let DisplayIdBlock {
        tag,
        revision,
        payload,
    } = block;
    let clock = |c: [u8; 3], unit_hz: u32| {
        (u32::from(c[0]) | u32::from(c[1]) << 8 | u32::from(c[2]) << 16)
            .saturating_add(1)
            .saturating_mul(unit_hz)
    };
    match (tag, payload) {
        (TIMING_RANGE, &[_, _, _, a, b, c, _, _, _, _, min, max, _, _, _]) => Some(Range {
            min_hz: min.into(),
            max_hz: max.into(),
            max_clock_hz: clock([a, b, c], 10_000),
        }),
        (DYNAMIC_RANGE, &[_, _, _, a, b, c, min, max, high]) => {
            let high = if revision & 7 == 0 { 0 } else { high & 3 };
            Some(Range {
                min_hz: min.into(),
                max_hz: u16::from(high) << 8 | u16::from(max),
                max_clock_hz: clock([a, b, c], 1_000),
            })
        }
        _ => None,
    }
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

/// Hand `each` every timing `edid` details, the one the display prefers
/// first.
pub fn modes(edid: &[u8], each: impl FnMut(Mode)) {
    descriptors(edid)
        .filter_map(detailed)
        .chain(displayid_modes(edid))
        .for_each(each);
}

pub fn range(edid: &[u8]) -> Option<Range> {
    if let Some(r) = displayid_blocks(edid).find_map(displayid_range) {
        return Some(r);
    }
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
    use std::vec;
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
    fn a_descriptor_has_the_high_bits_of_its_porches_and_pulses() {
        let mut edid = XFA240_EDID[..BLOCK].to_vec();
        edid[DESCRIPTORS + 4] |= 0xf;
        edid[DESCRIPTORS + 7] |= 1;
        edid[DESCRIPTORS + 11] = 0b01_10_01_10;
        let mut found = Vec::new();
        modes(&edid, |m| found.push(m));
        let wide = mode(
            148_500_000,
            [5784, 1920, 344, 556],
            [1381, 1080, 20, 37],
            [false; 2],
        );
        assert_eq!(found[0], wide);
    }

    #[test]
    fn a_range_past_255_hz_has_its_offset_flags() {
        let mut edid = XFA240_EDID.to_vec();
        let limits = DESCRIPTORS + 2 * DESCRIPTOR;
        edid[limits + 4] = 2;
        edid[limits + 5] = 48;
        edid[limits + 6] = 105;
        assert_eq!(range(&edid).map(|r| (r.min_hz, r.max_hz)), Some((48, 360)));
        edid[limits + 4] = 3;
        assert_eq!(range(&edid).map(|r| (r.min_hz, r.max_hz)), Some((303, 360)));
        edid[limits + 3] = 0xfc;
        assert_eq!(range(&edid), None);
    }

    fn after_base(edid: &[u8]) -> Vec<Mode> {
        let mut found = Vec::new();
        modes(edid, |m| found.push(m));
        found.split_off(2)
    }

    fn displayid(version: u8, data: &[u8]) -> Vec<u8> {
        let sum = |bytes: &[u8]| bytes.iter().fold(0u8, |a, b| a.wrapping_sub(*b));
        let mut block = vec![0; BLOCK];
        let end = 1 + SECTION_HEADER + data.len();
        block[0] = DISPLAYID_EXTENSION;
        block[1..1 + SECTION_HEADER].copy_from_slice(&[version, data.len() as u8, 3, 0]);
        block[1 + SECTION_HEADER..end].copy_from_slice(data);
        block[end] = sum(&block[1..end]);
        block[SUM] = sum(&block[..SUM]);
        [&XFA240_EDID[..BLOCK], &block].concat()
    }

    const TYPE_I: [u8; 23] = [
        0x03, 0x00, 0x14, 0x3c, 0xfe, 0x01, 0x84, 0xff, 0x0e, 0x4f, 0x00, 0x07, 0x80, 0x1f, 0x00,
        0x6f, 0x08, 0x99, 0x00, 0x8b, 0x00, 0x07, 0x00,
    ];
    const TIMING_RANGE_48_144: [u8; 18] = [
        0x09, 0x00, 0x0f, 0x0f, 0x27, 0x00, 0x87, 0x07, 0x02, 0x1e, 0xff, 0x50, 0x00, 0x30, 0x90,
        0x08, 0x00, 0x20,
    ];
    const TYPE_VII: [u8; 45] = [
        0x22, 0x10, 0x2a, 0xe7, 0xf3, 0x09, 0x85, 0x3f, 0x0b, 0x63, 0x00, 0x1f, 0x00, 0x07, 0x00,
        0x07, 0x07, 0x17, 0x00, 0x07, 0x00, 0x07, 0x00, 0x00, 0xf3, 0xf9, 0x04, 0x05, 0x3f, 0x0b,
        0x63, 0x00, 0x1f, 0x00, 0x07, 0x00, 0x07, 0x07, 0x17, 0x00, 0x07, 0x00, 0x07, 0x00, 0x00,
    ];
    const DYNAMIC_RANGE_48_360: [u8; 12] = [
        0x25, 0x01, 0x09, 0x9f, 0x86, 0x01, 0x5f, 0xae, 0x0a, 0x30, 0x68, 0x81,
    ];

    #[test]
    fn displayid_sections_add_their_timings_and_say_the_range() {
        let v1 = displayid(0x13, &[&TYPE_I[..], &TIMING_RANGE_48_144].concat());
        let uhd = mode(
            1_306_210_000,
            [3920, 3840, 8, 32],
            [2314, 2160, 140, 8],
            [false, true],
        );
        assert_eq!(after_base(&v1), [uhd]);
        let limits = Range {
            min_hz: 48,
            max_hz: 144,
            max_clock_hz: 1_330_000_000,
        };
        assert_eq!(range(&v1), Some(limits));

        let v2 = displayid(0x20, &[&TYPE_VII[..], &DYNAMIC_RANGE_48_360].concat());
        let at = |pixel_clock_hz| {
            mode(
                pixel_clock_hz,
                [2980, 2880, 32, 8],
                [1824, 1800, 8, 8],
                [true; 2],
            )
        };
        assert_eq!(after_base(&v2), [at(652_264_000), at(326_132_000)]);
        let limits = Range {
            min_hz: 48,
            max_hz: 360,
            max_clock_hz: 700_000_000,
        };
        assert_eq!(range(&v2), Some(limits));
    }

    #[test]
    fn a_dynamic_range_of_revision_0_has_eight_bit_rates() {
        let mut dynamic = DYNAMIC_RANGE_48_360;
        dynamic[1] = 0;
        let edid = displayid(0x20, &dynamic);
        assert_eq!(range(&edid).map(|r| r.max_hz), Some(0x68));
    }

    #[test]
    fn a_section_whose_sum_is_wrong_is_passed_over() {
        let mut edid = displayid(0x13, &[&TYPE_I[..], &TIMING_RANGE_48_144].concat());
        let sum = BLOCK + 1 + SECTION_HEADER + TYPE_I.len() + TIMING_RANGE_48_144.len();
        edid[sum] = edid[sum].wrapping_add(1);
        edid[2 * BLOCK - 1] = edid[2 * BLOCK - 1].wrapping_sub(1);
        assert_eq!(after_base(&edid), []);
        assert_eq!(range(&edid), range(XFA240_EDID));
    }

    #[test]
    fn a_displayid_timing_that_does_not_hold_together_is_passed_over() {
        assert_eq!(after_base(&displayid(0x13, &TYPE_I)).len(), 1);
        for change in [
            &[(6, 0x94)][..],
            &[(11, 0xff)],
            &[(7, 0xff), (8, 0xff)],
            &[(5, 0xff)],
            &[(2, 0x15)],
        ] {
            let mut data = TYPE_I;
            for &(at, byte) in change {
                data[at] = byte;
            }
            assert_eq!(after_base(&displayid(0x13, &data)), [], "{change:?}");
        }
    }
}
