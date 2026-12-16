use stel_codec::h264::{self, CodedPicture, Other};
use stel_codec_std::h264 as std_h264;
use stel_vk_defs::{
    StdVideoDecodeH264PictureInfo, StdVideoDecodeH264PictureInfoFlags,
    StdVideoDecodeH264ReferenceInfo, StdVideoDecodeH264ReferenceInfoFlags,
};

use crate::vk::Gpu;
use crate::vk::video::{Asked, Decode, Sets, Video};
use crate::{Listed, Verdict};

pub(crate) fn cases(_: &Gpu) -> Listed {
    crate::numbered(crate::streams() as u64, case)
}

fn case(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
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
    let mut video = match gpu.video(&t)? {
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

/// None for a stream Vulkan has no way to state: one the walk cannot hand
/// whole, or with a level or a bit depth that has no name there.
fn takes(stream: &[u8]) -> Result<Option<Asked>, stel_codec::Error> {
    let mut t = Asked::default();
    let whole = h264::whole(stream, |sps| {
        let depth = (sps.bit_depth_luma_minus8, sps.bit_depth_chroma_minus8);
        t.profile_idc = t.profile_idc.max(sps.profile_idc);
        t.interlaced |= !sps.frame_mbs_only_flag;
        t.chroma_format_idc = t.chroma_format_idc.max(sps.chroma_format_idc);
        t.bit_depth_minus8.0 = t.bit_depth_minus8.0.max(depth.0);
        t.bit_depth_minus8.1 = t.bit_depth_minus8.1.max(depth.1);
        t.size.0 = t.size.0.max(sps.pic_width_in_mbs() * 16);
        t.size.1 = t.size.1.max(sps.frame_height_in_mbs() * 16);
        std_h264::level(sps.level_idc).is_some() && matches!(depth, (0 | 2 | 4, 0 | 2 | 4))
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
        flags: StdVideoDecodeH264ReferenceInfoFlags::default()
            .with_top_field_flag(top)
            .with_bottom_field_flag(bottom)
            .with_used_for_long_term_reference(long_term)
            .with_is_non_existing(non_existing),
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
            flags: StdVideoDecodeH264PictureInfoFlags::default()
                .with_field_pic_flag(field.is_some())
                .with_IdrPicFlag(h.idr_pic_id.is_some())
                .with_bottom_field_flag(field == Some(true))
                .with_is_reference(p.reference),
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

    fn read(&mut self, slot: usize) -> Result<stel_codec::Nv12, String> {
        Ok(self.output(slot as u8))
    }
}
