use stel_codec::h264::{self, CodedPicture, Other};
use stel_codec::{Error, Judged, Nv12};
use stel_codec_std::h264 as std_h264;
use stel_core::iface::{Interface, Queue};
use stel_vk::video::{Codec, h264 as card_h264};

use super::{Block, Failed, judged};

pub(super) fn stream(
    card: &mut dyn Interface,
    queue: &Queue,
    bytes: &[u8],
    handle: u32,
) -> Result<Option<Judged>, Failed> {
    let Some(size) = takes(bytes).map_err(|e| format!("syntax: {e:?}"))? else {
        return Ok(None);
    };
    let judge = |block: &mut Block<'_>| h264::judge(block, bytes);
    judged(card, queue, handle, Codec::H264, size, bytes.len(), judge).map(Some)
}

fn takes(stream: &[u8]) -> Result<Option<(u32, u32)>, Error> {
    let mut size = (0, 0);
    let whole = h264::whole(stream, |sps| {
        size.0 = size.0.max(sps.pic_width_in_mbs() * 16);
        size.1 = size.1.max(sps.frame_height_in_mbs() * 16);
        std_h264::sps(sps).is_some_and(|sps| card_h264::Sps::from(&sps).taken())
    })?;
    Ok(whole.then_some(size))
}

impl Other for Block<'_> {
    type Error = Failed;

    fn decode(&mut self, p: &CodedPicture) -> Result<(), Failed> {
        let bitstream_bytes = self.bitstream(&p.slices)?;
        let room = &self.room;
        let refs = p.refs.iter().map(|r| card_h264::Reference {
            slot: r.slot as u8,
            va: room.reference(r.slot),
            frame_num: r.frame_num,
            long_term: r.long_term,
            order_cnt: r.order_cnt,
            fields: r.fields,
            non_existing: r.non_existing,
        });
        let refs: Vec<_> = refs.collect();
        let slot = p.slice.slot;
        let at = self.buffers(bitstream_bytes, slot);
        let sps = std_h264::sps(&p.sps).ok_or("a level with no name".to_string())?;
        let (sps, pps) = (
            card_h264::Sps::from(&sps),
            card_h264::Pps::from(&std_h264::pps(&p.pps)),
        );
        let lists = |m: &Option<_>| m.as_ref().map(std_h264::lists);
        let lists = (
            lists(&p.sps.seq_scaling_matrix),
            lists(&p.pps.pic_scaling_matrix),
        );
        let scaling = card_h264::Scaling::of(lists.0.as_ref(), lists.1.as_ref());
        let picture = card_h264::Picture {
            sps: &sps,
            pps: &pps,
            scaling: &scaling,
            frame_num: p.slice.header.frame_num.into(),
            order_cnt: p.slice.field_order_cnt,
            slot: slot as u8,
            refs: &refs,
        };
        let layouts = (&room.dpb, &room.layout);
        let package = card_h264::decode(&self.session, &at, layouts, &picture, &mut self.message);
        self.submit(&package, "decode")
    }

    fn read(&mut self, slot: usize) -> Result<Nv12, Failed> {
        self.output(slot)
    }
}
