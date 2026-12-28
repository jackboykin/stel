use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::super::{Error, Judged, Nv12};
use super::syntax_defs::{KEY_FRAME, REFS_PER_FRAME};
use super::{CodedFrameHeader, Decoder, Layers, SequenceHeader};

const NUM_REF_FRAMES: usize = super::syntax_defs::NUM_REF_FRAMES as usize;
const SLOTS: usize = NUM_REF_FRAMES + 1;

pub struct CodedFrame<'a> {
    pub sequence: &'a SequenceHeader,
    pub header: &'a CodedFrameHeader,
    pub data: &'a [u8],
    pub tiles: &'a [(u32, u32)],
    /// The slot the frame is decoded into, and whether a later frame may
    /// refer to it there.
    pub slot: (usize, bool),
    pub names: [Option<usize>; REFS_PER_FRAME as usize],
    pub refs: Vec<usize>,
}

pub trait Other {
    type Error: From<String>;

    fn decode(&mut self, frame: &CodedFrame<'_>) -> Result<(), Self::Error>;

    fn read(&mut self, slot: usize) -> Result<Nv12, Self::Error>;
}

pub(super) enum Unit {
    Coded {
        header: Box<CodedFrameHeader>,
        data: Vec<u8>,
        tiles: Vec<(u32, u32)>,
    },
    Shown(Box<CodedFrameHeader>),
}

#[derive(Default)]
pub(super) struct Tap {
    pub(super) units: Vec<Unit>,
    data: Vec<u8>,
    tiles: Vec<(u32, u32)>,
}

impl Tap {
    pub(super) fn tiles(&mut self, tiles: &[&[u8]]) {
        for tile in tiles {
            self.tiles.push((self.data.len() as u32, tile.len() as u32));
            self.data.extend_from_slice(tile);
        }
    }

    pub(super) fn frame(&mut self, header: &CodedFrameHeader) {
        self.units.push(Unit::Coded {
            header: Box::new(header.clone()),
            data: core::mem::take(&mut self.data),
            tiles: core::mem::take(&mut self.tiles),
        });
    }
}

pub fn sequence(mut stream: &[u8]) -> Result<Option<SequenceHeader>, Error> {
    let mut decoder = Decoder::new(0, Layers::Highest);
    let (mut pending, mut out) = (Vec::new(), Vec::new());
    while !stream.is_empty() && decoder.sequence.is_none() {
        let taken = decoder.open_bitstream_unit(stream, &mut pending, &mut out)?;
        stream = &stream[taken..];
    }
    Ok(decoder.sequence)
}

pub fn judge<O: Other>(other: &mut O, mut stream: &[u8]) -> Result<Judged, O::Error> {
    let cpu = |e: Error| O::Error::from(format!("cpu: {e:?}"));
    let mut decoder = Decoder::new(0, Layers::Highest);
    decoder.tap = Some(Tap::default());
    let mut slots = [None::<usize>; NUM_REF_FRAMES];
    let mut shown = Vec::new();
    let mut judged = Judged::default();
    let (mut pending, mut out) = (Vec::new(), Vec::new());
    loop {
        let ended = stream.is_empty();
        if ended {
            decoder.flush_temporal_unit(&mut pending, &mut out);
        } else {
            let taken = decoder.open_bitstream_unit(stream, &mut pending, &mut out);
            stream = &stream[taken.map_err(cpu)?..];
        }
        let units = decoder.tap.as_mut().map(|t| core::mem::take(&mut t.units));
        for unit in units.unwrap_or_default() {
            let sequence = decoder.sequence.as_ref();
            if let Some(frame) = hand(other, sequence, &mut slots, unit)? {
                shown.push(frame);
            }
        }
        // A temporal unit's frames are put out together, of its highest
        // spatial layer alone where there are layers (7.18.1).
        if !out.is_empty() {
            if decoder.operating_point_idc() != 0 {
                let top = shown.iter().map(|(layer, _)| *layer).max();
                shown.retain(|(layer, _)| Some(*layer) == top);
            }
            if out.len() != shown.len() {
                return Err(O::Error::from("the other shows other frames".into()));
            }
            for (ours, (_, theirs)) in out.drain(..).zip(shown.drain(..)) {
                let luma = &ours.planes[0];
                let theirs = theirs.window((0, 0), (luma.width, luma.height), |_| true);
                judged.judge(&theirs, &ours);
            }
        }
        if ended {
            return Ok(judged);
        }
    }
}

fn hand<O: Other>(
    other: &mut O,
    sequence: Option<&SequenceHeader>,
    slots: &mut [Option<usize>; NUM_REF_FRAMES],
    unit: Unit,
) -> Result<Option<(i32, Nv12)>, O::Error> {
    let fault = |why: &str| O::Error::from(why.into());
    match unit {
        Unit::Coded {
            header,
            data,
            tiles,
        } => {
            let sequence = sequence.ok_or_else(|| fault("a frame before a sequence"))?;
            let slot = (0..SLOTS).find(|s| !slots.contains(&Some(*s)));
            let slot = slot.ok_or_else(|| fault("no slot free"))?;
            let names = header
                .ref_frame_idx
                .map(|i| slots[i as usize].filter(|_| !header.frame_is_intra));
            let mut refs: Vec<usize> = names.iter().flatten().copied().collect();
            refs.sort_unstable();
            refs.dedup();
            other.decode(&CodedFrame {
                sequence,
                header: &header,
                data: &data,
                tiles: &tiles,
                slot: (slot, header.refresh_frame_flags != 0),
                names,
                refs,
            })?;
            for (i, held) in slots.iter_mut().enumerate() {
                if header.refresh_frame_flags >> i & 1 != 0 {
                    *held = Some(slot);
                }
            }
            let shown = header.show_frame.then(|| other.read(slot));
            shown.transpose().map(|f| f.map(|f| (header.spatial_id, f)))
        }
        Unit::Shown(existing) => {
            let slot = slots[existing.frame_to_show_map_idx as usize];
            let slot = slot.ok_or_else(|| fault("an empty slot shown"))?;
            if existing.frame_type == KEY_FRAME {
                *slots = [Some(slot); NUM_REF_FRAMES];
            }
            Ok(Some((existing.spatial_id, other.read(slot)?)))
        }
    }
}
