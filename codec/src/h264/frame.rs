use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use super::super::{Picture, Plane};
use super::sps::SeqParameterSet;

pub(super) struct SamplesAt<'a> {
    pub(super) samples: &'a mut [u16],
    pub(super) at: usize,
    pub(super) stride: [usize; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Rows {
    first: usize,
    step: usize,
}

impl Rows {
    pub(super) fn new(first: usize, step: usize) -> Self {
        Self { first, step }
    }

    pub(super) fn first(self) -> usize {
        self.first
    }

    pub(super) fn step(self) -> usize {
        self.step
    }

    pub(super) fn of(bottom_field_flag: Option<bool>) -> Self {
        match bottom_field_flag {
            None => Self { first: 0, step: 1 },
            Some(bottom) => Self {
                first: usize::from(bottom),
                step: 2,
            },
        }
    }

    pub(super) fn of_fields(fields: [bool; 2]) -> Self {
        match fields {
            [true, true] => Self { first: 0, step: 1 },
            [true, false] => Self { first: 0, step: 2 },
            _ => Self { first: 1, step: 2 },
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct PicturePlane<'a> {
    samples: &'a [u16],
    first: usize,
    stride: usize,
    max_x: i32,
    max_y: i32,
}

impl<'a> PicturePlane<'a> {
    #[cfg(test)]
    pub(super) fn from_slice(samples: &'a [u16], width: usize, height: usize) -> Self {
        Self {
            samples,
            first: 0,
            stride: width,
            max_x: width as i32 - 1,
            max_y: height as i32 - 1,
        }
    }

    pub(super) fn at(&self, x: i32, y: i32) -> i32 {
        let x = x.clamp(0, self.max_x) as usize;
        let y = y.clamp(0, self.max_y) as usize;
        self.samples[self.first + y * self.stride + x].into()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Format {
    size: [usize; 2],
    sub_c: Option<[usize; 2]>,
    bit_depth: [u8; 2],
    cropping: [usize; 4],
}

impl Format {
    pub(super) fn of(sps: &SeqParameterSet) -> Self {
        let sub_c = match sps.sub_width_height_c() {
            None if sps.separate_colour_plane_flag => Some((1, 1)),
            sub_c => sub_c,
        };
        let (crop_unit_x, crop_unit_y) = sps.crop_unit();
        let (width, height) = sps.cropped_size();
        let (left, top) = sps.frame_cropping.map_or((0, 0), |cropping| {
            (
                cropping.frame_crop_left_offset * crop_unit_x,
                cropping.frame_crop_top_offset * crop_unit_y,
            )
        });
        Self {
            size: [sps.pic_width_in_mbs(), sps.frame_height_in_mbs()].map(|mbs| mbs as usize * 16),
            sub_c: sub_c.map(|(sub_width_c, sub_height_c)| {
                [sub_width_c, sub_height_c].map(|sub| sub as usize)
            }),
            bit_depth: if sps.chroma_array_type() == 0 {
                [8 + sps.bit_depth_luma_minus8; 2]
            } else {
                [sps.bit_depth_luma_minus8, sps.bit_depth_chroma_minus8].map(|minus8| 8 + minus8)
            },
            cropping: [left, top, width, height].map(|luma| luma as usize),
        }
    }
}

#[derive(Default)]
pub(super) struct Frame {
    pub format: Format,
    planes: Vec<Plane>,
}

impl Frame {
    pub(super) fn new(format: Format) -> Self {
        let plane = |[sub_width_c, sub_height_c]: [usize; 2]| {
            let [width, height] = format.size;
            let (width, height) = (width / sub_width_c, height / sub_height_c);
            Plane {
                width,
                height,
                samples: vec![0; width * height],
            }
        };
        let chroma = format.sub_c.map(plane);
        let planes = core::iter::once(plane([1; 2]))
            .chain(chroma.clone())
            .chain(chroma);
        Self {
            format,
            planes: planes.collect(),
        }
    }

    pub(super) fn sample(&self, component: usize, rows: Rows, x: usize, y: usize) -> i32 {
        let plane = &self.planes[component];
        plane.samples[(rows.first + rows.step * y) * plane.width + x].into()
    }

    pub(super) fn set_sample(
        &mut self,
        component: usize,
        rows: Rows,
        x: usize,
        y: usize,
        sample: i32,
    ) {
        let plane = &mut self.planes[component];
        plane.samples[(rows.first + rows.step * y) * plane.width + x] = sample as u16;
    }

    pub(super) fn picture_plane(&self, component: usize, rows: Rows) -> PicturePlane<'_> {
        let plane = &self.planes[component];
        PicturePlane {
            samples: &plane.samples,
            first: rows.first * plane.width,
            stride: rows.step * plane.width,
            max_x: plane.width as i32 - 1,
            max_y: (plane.height / rows.step) as i32 - 1,
        }
    }

    pub(super) fn samples_at(
        &mut self,
        component: usize,
        rows: Rows,
        x: usize,
        y: usize,
    ) -> SamplesAt<'_> {
        let plane = &mut self.planes[component];
        let at = (rows.first + rows.step * y) * plane.width + x;
        SamplesAt {
            samples: &mut plane.samples,
            at,
            stride: [1, rows.step * plane.width],
        }
    }

    pub(super) fn picture(&self, fields: [bool; 2]) -> Picture {
        let [left, top, width, height] = self.format.cropping;
        let planes = self.planes.iter().enumerate().map(|(component, plane)| {
            let [sub_width_c, sub_height_c] = match component {
                0 => [1; 2],
                _ => self.format.sub_c.unwrap_or([1; 2]),
            };
            let (left, top) = (left / sub_width_c, top / sub_height_c);
            let (width, height) = (width / sub_width_c, height / sub_height_c);
            let rows = (top..top + height).filter(|row| fields[row % 2]);
            let samples: Vec<u16> = rows
                .flat_map(|row| &plane.samples[row * plane.width + left..][..width])
                .copied()
                .collect();
            Arc::new(Plane {
                width,
                height: samples.len() / width.max(1),
                samples,
            })
        });
        Picture {
            depth: self.format.bit_depth[0].max(self.format.bit_depth[1]),
            planes: planes.collect(),
        }
    }
}
