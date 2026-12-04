use stel_codec::h264::{self, CodedPicture, Other};
use stel_codec_std::h264::{self as std_h264, bits};
use stel_vk_defs::{
    StdVideoDecodeH264PictureInfo, StdVideoDecodeH264PictureInfoFlags,
    StdVideoDecodeH264ReferenceInfo, StdVideoDecodeH264ReferenceInfoFlags,
};

use crate::Verdict;
use crate::vk::Gpu;
use crate::vk::video::{Decode, Sets, Video};

pub(crate) fn case(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
    let Some((name, bytes)) = crate::stream(seed) else {
        return Ok(Verdict::Skip(format!("no stream {seed}")));
    };
    let bytes = bytes?;
    let taken = takes(&bytes).map_err(|e| format!("{name}: syntax: {e:?}"))?;
    let Some(t) = taken else {
        return Ok(Verdict::Skip(format!(
            "{name}: not a stream the queue takes"
        )));
    };
    let mut video = match gpu.video(t.profile_idc, t.interlaced, t.size)? {
        Ok(video) => video,
        Err(why) => return Ok(Verdict::Skip(format!("{name}: {why}"))),
    };
    let judged = h264::judge(&mut video, &bytes).map_err(|e| format!("{name}: {e}"))?;
    Ok(match judged.first {
        None => Verdict::Pass,
        Some(why) => Verdict::Fail(format!(
            "{name}: {} of {} pictures right; {why}",
            judged.right, judged.pictures
        )),
    })
}

struct Taken {
    profile_idc: i32,
    interlaced: bool,
    size: (u32, u32),
}

fn takes(stream: &[u8]) -> Result<Option<Taken>, stel_codec::Error> {
    let mut t = Taken {
        profile_idc: 66,
        interlaced: false,
        size: (0, 0),
    };
    let whole = h264::whole(stream, |sps| {
        t.profile_idc = t.profile_idc.max(sps.profile_idc.into());
        t.interlaced |= !sps.frame_mbs_only_flag;
        t.size.0 = t.size.0.max(sps.pic_width_in_mbs() * 16);
        t.size.1 = t.size.1.max(sps.frame_height_in_mbs() * 16);
        std_h264::level(sps.level_idc).is_some()
            && matches!(sps.profile_idc, 66 | 77 | 100)
            && sps.chroma_format_idc == 1
            && sps.bit_depth_luma_minus8 + sps.bit_depth_chroma_minus8 == 0
    })?;
    Ok(whole.then_some(t))
}

fn reference(
    fields: [bool; 2],
    frame_num: u32,
    long_term: bool,
    order_cnt: [i32; 2],
    non_existing: bool,
) -> StdVideoDecodeH264ReferenceInfo {
    let [top, bottom] = match fields {
        [true, true] => [false, false],
        f => f,
    };
    StdVideoDecodeH264ReferenceInfo {
        flags: StdVideoDecodeH264ReferenceInfoFlags {
            bits0: bits(&[top, bottom, long_term, non_existing]),
        },
        FrameNum: frame_num as u16,
        reserved: 0,
        PicOrderCnt: order_cnt,
    }
}

impl Other for Video<'_> {
    type Error = String;

    fn decode(&mut self, p: &CodedPicture) -> Result<(), String> {
        let h = &p.slice.header;
        let field = h.bottom_field_flag;
        let info = StdVideoDecodeH264PictureInfo {
            flags: StdVideoDecodeH264PictureInfoFlags {
                bits0: bits(&[
                    field.is_some(),
                    false,
                    h.idr_pic_id.is_some(),
                    field == Some(true),
                    p.reference,
                ]),
            },
            seq_parameter_set_id: p.sps.seq_parameter_set_id,
            pic_parameter_set_id: p.pps.pic_parameter_set_id,
            reserved1: 0,
            reserved2: 0,
            frame_num: h.frame_num,
            idr_pic_id: h.idr_pic_id.unwrap_or(0),
            PicOrderCnt: p.slice.field_order_cnt,
        };
        let fields = match field {
            None => [true, true],
            Some(bottom) => [!bottom, bottom],
        };
        let order_cnt = p.slice.field_order_cnt;
        let refs = p.refs.iter().map(|r| {
            let info = reference(
                r.fields,
                r.frame_num,
                r.long_term,
                r.order_cnt,
                r.non_existing,
            );
            (r.slot as u8, info)
        });
        let refs: Vec<_> = refs.collect();
        let sps = std_h264::sps(&p.sps).ok_or("a level the queue has no name for")?;
        Video::decode(
            self,
            &Decode {
                slices: &p.slices,
                offsets: &p.offsets,
                sets: &Sets {
                    sps,
                    sps_lists: p.sps.seq_scaling_matrix.as_ref().map(std_h264::lists),
                    pps: std_h264::pps(&p.pps),
                    pps_lists: p.pps.pic_scaling_matrix.as_ref().map(std_h264::lists),
                },
                info,
                extent: (
                    p.sps.pic_width_in_mbs() * 16,
                    p.sps.frame_height_in_mbs() * 16,
                ),
                slot: p.slice.slot as u8,
                setup: reference(fields, h.frame_num.into(), false, order_cnt, false),
                refs: &refs,
            },
        )
    }

    fn read(&mut self, slot: usize) -> Result<h264::Nv12, String> {
        let nv12 = self.output(slot as u8);
        Ok(h264::Nv12 {
            bytes: nv12.bytes,
            luma: nv12.luma,
            chroma: nv12.chroma,
        })
    }
}
