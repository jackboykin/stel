use stel_codec::av1::{self, CodedFrame, Other, SequenceHeader};
use stel_codec::{Judged, Nv12, ivf};
use stel_codec_std::av1 as std_av1;
use stel_core::iface::{Interface, Queue};
use stel_vk::video::{Codec, av1 as card_av1};

use super::{Block, Failed, judged};

pub(super) fn stream(
    card: &mut dyn Interface,
    queue: &Queue,
    file: &[u8],
    handle: u32,
) -> Result<Option<Judged>, Failed> {
    let units = ivf::frames(file)?;
    let stream: Vec<u8> = units.concat();
    let sequence = av1::sequence(&stream).map_err(|e| format!("syntax: {e:?}"))?;
    let Some(sequence) = sequence.filter(taken) else {
        return Ok(None);
    };
    let size = (
        sequence.max_frame_width_minus_1 + 1,
        sequence.max_frame_height_minus_1 + 1,
    );
    let judge = |block: &mut Block<'_>| av1::judge(block, &stream);
    judged(card, queue, handle, Codec::Av1, size, stream.len(), judge).map(Some)
}

/// Whether the block is given such a sequence here: of 8-bit 4:2:0
/// samples, or luma alone, with no film grain.
fn taken(s: &SequenceHeader) -> bool {
    let c = &s.color_config;
    c.bit_depth == 8 && c.subsampling_x && c.subsampling_y && !s.film_grain_params_present
}

impl Other for Block<'_> {
    type Error = Failed;

    fn decode(&mut self, f: &CodedFrame<'_>) -> Result<(), Failed> {
        let bitstream_bytes = self.bitstream(f.data)?;
        let room = &self.room;
        let (slot, kept) = f.slot;
        let at = self.buffers(bitstream_bytes, slot);
        let sequence = std_av1::sequence(f.sequence);
        let frame = std_av1::frame(f.sequence, f.header);
        let refs: Vec<_> = (f.refs.iter())
            .map(|&slot| card_av1::Reference {
                slot: slot as u8,
                va: room.reference(slot),
            })
            .collect();
        let (offsets, sizes): (Vec<u32>, Vec<u32>) = f.tiles.iter().copied().unzip();
        let h = f.header;
        let picture = card_av1::Picture {
            sequence: &sequence.header,
            color: &sequence.color,
            frame: card_av1::Frame {
                info: &frame.info,
                tile_info: &frame.tile_info,
                tile_sbs: (&frame.width_in_sbs_minus_1, &frame.height_in_sbs_minus_1),
                quantization: &frame.quantization,
                segmentation: Some(&frame.segmentation),
                loop_filter: &frame.loop_filter,
                cdef: Some(&frame.cdef),
                restoration: Some(&frame.restoration),
                global_motion: Some(&frame.global_motion),
                film_grain: Some(&frame.film_grain),
                tiles: (&offsets, &sizes),
            },
            extent: (h.upscaled_width, h.frame_height),
            slot: (slot as u8, kept),
            names: f.names.map(|n| n.map(|s| s as u8)),
            refs: &refs,
        };
        let layouts = (&room.dpb, &room.layout);
        let package = card_av1::decode(&self.session, &at, layouts, &picture, &mut self.message);
        self.submit(&package, "decode")
    }

    fn read(&mut self, slot: usize) -> Result<Nv12, Failed> {
        self.output(slot)
    }
}
