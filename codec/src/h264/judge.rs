//! Another decoder judged by this one. The other is handed each coded
//! picture whole, with what it refers to, as a card's video block or an
//! API's decode queue is; every frame it puts out is held against the one
//! decoded here.

use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

use super::super::{Error, Picture, Plane};
use super::{
    Decoder, PicParameterSet, Pictures, Reference, SeqParameterSet, Slice, Stored, nal_units,
};

pub struct CodedPicture {
    pub sps: SeqParameterSet,
    pub pps: PicParameterSet,
    /// The picture's first slice.
    pub slice: Slice,
    /// Whether a later picture may refer to this one.
    pub reference: bool,
    pub refs: Vec<Reference>,
    /// Every slice, each behind a start code.
    pub slices: Vec<u8>,
    /// Where in `slices` each slice's start code is.
    pub offsets: Vec<u32>,
}

/// A frame of 8-bit 4:2:0 samples with its chroma interleaved. A plane is
/// where it starts in `bytes` and its pitch.
pub struct Nv12 {
    pub bytes: Vec<u8>,
    pub luma: (usize, usize),
    pub chroma: (usize, usize),
}

pub trait Other {
    type Error: From<String>;

    /// Decodes the picture into the slot its first slice names.
    fn decode(&mut self, picture: &CodedPicture) -> Result<(), Self::Error>;

    fn read(&mut self, slot: usize) -> Result<Nv12, Self::Error>;
}

#[derive(Default)]
pub struct Judged {
    pub pictures: usize,
    pub right: usize,
    /// The first picture that differs, and how.
    pub first: Option<String>,
}

/// Whether the stream's pictures can be handed whole: it has no data
/// partitions, no extension units and no slice groups, and `sequence` takes
/// each sequence a slice is of.
pub fn whole(
    stream: &[u8],
    mut sequence: impl FnMut(&SeqParameterSet) -> bool,
) -> Result<bool, Error> {
    let mut pictures = Pictures::new();
    for unit in nal_units(stream) {
        let data = unit?.nal_unit;
        if matches!(data.first().map(|h| h & 31), Some(2..=4 | 14 | 15 | 20)) {
            return Ok(false);
        }
        if pictures.nal_unit(data)?.slice.is_none() {
            continue;
        }
        let (Some(sps), Some(pps)) = (pictures.seq_parameter_set(), pictures.pic_parameter_set())
        else {
            continue;
        };
        if pps.slice_groups.is_some() || !sequence(sps) {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn judge<O: Other>(other: &mut O, stream: &[u8]) -> Result<Judged, O::Error> {
    let fault = |what: &str| O::Error::from(String::from(what));
    let mut decoder = Decoder::new();
    let mut pending = None::<CodedPicture>;
    let mut judged = Judged::default();
    let units = nal_units(stream).map(|u| u.map(|u| Some(u.nal_unit)));
    for unit in units.chain([Ok(None)]) {
        let step = unit.and_then(|unit| Ok((decoder.step(unit)?, unit)));
        let (step, unit) = step.map_err(|e| O::Error::from(format!("cpu: {e:?}")))?;
        if let Some(picture) = pending.take_if(|_| step.ended) {
            other.decode(&picture)?;
        }
        for (stored, ours) in decoder.left.drain(..) {
            let sps = decoder.pictures.seq_parameter_set();
            let sps = sps.ok_or_else(|| fault("output before a sequence"))?;
            let theirs = other.read(stored.slot)?.picture(sps, stored);
            match differs(&theirs, &ours) {
                None => judged.right += 1,
                Some(why) => {
                    let first = || format!("picture {}: {why}", judged.pictures);
                    judged.first.get_or_insert_with(first);
                }
            }
            judged.pictures += 1;
        }
        let (Some(slice), Some(unit)) = (step.slice, unit) else {
            continue;
        };
        if slice.first {
            let sets = (
                decoder.pictures.seq_parameter_set(),
                decoder.pictures.pic_parameter_set(),
            );
            let (Some(sps), Some(pps)) = sets else {
                return Err(fault("a slice before its parameter sets"));
            };
            pending = Some(CodedPicture {
                sps: sps.clone(),
                pps: pps.clone(),
                slice,
                reference: unit[0] >> 5 != 0,
                refs: decoder.pictures.references().collect(),
                slices: Vec::new(),
                offsets: Vec::new(),
            });
        }
        let picture = pending.as_mut();
        let picture = picture.ok_or_else(|| fault("a slice outside a picture"))?;
        picture.offsets.push(picture.slices.len() as u32);
        picture.slices.extend([0, 0, 1]);
        picture.slices.extend(unit);
    }
    Ok(judged)
}

impl Nv12 {
    /// The fields of the frame a decoder puts out, cropped as the sequence says.
    fn picture(&self, sps: &SeqParameterSet, stored: Stored) -> Picture {
        let (crop_x, crop_y) = sps.crop_unit();
        let crop = sps.frame_cropping;
        let left = crop.map_or(0, |c| c.frame_crop_left_offset * crop_x) as usize;
        let top = crop.map_or(0, |c| c.frame_crop_top_offset * crop_y) as usize;
        let (width, height) = sps.cropped_size();
        let (width, height) = (width as usize, height as usize);
        let plane = |sub: usize, sample: &dyn Fn(usize, usize) -> u8| {
            let (left, top, width, height) = (left / sub, top / sub, width / sub, height / sub);
            let rows = (top..top + height).filter(|row| stored.fields[row % 2]);
            let samples: Vec<u16> = rows
                .flat_map(|y| (left..left + width).map(move |x| (x, y)))
                .map(|(x, y)| sample(x, y).into())
                .collect();
            Plane {
                width,
                height: samples.len() / width.max(1),
                samples,
            }
        };
        let b = &self.bytes;
        let ((luma, luma_pitch), (chroma, chroma_pitch)) = (self.luma, self.chroma);
        Picture {
            depth: 8,
            planes: vec![
                plane(1, &|x, y| b[luma + y * luma_pitch + x]),
                plane(2, &|x, y| b[chroma + y * chroma_pitch + 2 * x]),
                plane(2, &|x, y| b[chroma + y * chroma_pitch + 2 * x + 1]),
            ],
        }
    }
}

fn differs(theirs: &Picture, ours: &Picture) -> Option<String> {
    for (n, (a, b)) in theirs.planes.iter().zip(&ours.planes).enumerate() {
        if (a.width, a.height) != (b.width, b.height) {
            return Some(format!(
                "plane {n} is {}x{}, not {}x{}",
                a.width, a.height, b.width, b.height
            ));
        }
        if let Some(at) = a.samples.iter().zip(&b.samples).position(|(x, y)| x != y) {
            let wrong = a
                .samples
                .iter()
                .zip(&b.samples)
                .filter(|(x, y)| x != y)
                .count();
            return Some(format!(
                "plane {n} first differs at ({}, {}): {} where the cpu has {}; {wrong} of {} samples differ",
                at % a.width,
                at / a.width,
                a.samples[at],
                b.samples[at],
                a.samples.len()
            ));
        }
    }
    None
}
