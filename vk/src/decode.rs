use std::collections::BTreeMap;
use std::ffi::CStr;
use std::sync::atomic::{AtomicU32, Ordering};

use super::advert;
use super::resource::{self, Image, Plane as ImagePlane};
use super::video::h264::{self as card, Pps, Reference, Scaling, Sps};
use super::video::{self, Buffers, Codec, Layout, Package, Session, av1 as card_av1};
use super::vk_defs::{
    STD_VIDEO_AV1_LEVEL_6_1, STD_VIDEO_AV1_PROFILE_MAIN, STD_VIDEO_AV1_REFS_PER_FRAME,
    STD_VIDEO_H264_LEVEL_IDC_5_2, STD_VIDEO_H264_PROFILE_IDC_BASELINE, StdVideoAV1ColorConfig,
    StdVideoAV1SequenceHeader, StdVideoDecodeH264PictureInfo, StdVideoDecodeH264ReferenceInfo,
    StdVideoH264PictureParameterSet, StdVideoH264ScalingLists, StdVideoH264SequenceParameterSet,
    VK_ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR,
    VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR,
    VK_ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR,
    VK_ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR, VK_FORMAT_G8_B8R8_2PLANE_420_UNORM,
    VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_TILING_LINEAR, VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_2D,
    VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR, VK_SAMPLE_COUNT_1_BIT, VK_SHARING_MODE_EXCLUSIVE,
    VK_STD_VULKAN_VIDEO_CODEC_AV1_DECODE_EXTENSION_NAME,
    VK_STD_VULKAN_VIDEO_CODEC_AV1_DECODE_SPEC_VERSION,
    VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_EXTENSION_NAME,
    VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_SPEC_VERSION, VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
    VK_VIDEO_CAPABILITY_SEPARATE_REFERENCE_IMAGES_BIT_KHR, VK_VIDEO_CHROMA_SUBSAMPLING_420_BIT_KHR,
    VK_VIDEO_CODEC_OPERATION_DECODE_AV1_BIT_KHR, VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR,
    VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR,
    VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_DISTINCT_BIT_KHR,
    VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR,
    VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR, VkExtensionProperties, VkExtent2D,
    VkExtent3D, VkFormat, VkImageCreateInfo, VkImageTiling, VkImageUsageFlags, VkResult,
    VkVideoCapabilityFlagsKHR, VkVideoDecodeAV1ProfileInfoKHR, VkVideoDecodeCapabilityFlagsKHR,
    VkVideoDecodeH264ProfileInfoKHR, VkVideoProfileInfoKHR, VkVideoSessionKHR,
    VkVideoSessionParametersKHR,
};

pub(crate) fn profile(
    p: &VkVideoProfileInfoKHR,
    h264: Option<&VkVideoDecodeH264ProfileInfoKHR>,
    av1: Option<&VkVideoDecodeAV1ProfileInfoKHR>,
) -> Result<Codec, VkResult> {
    let codec = match p.videoCodecOperation {
        VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR => Codec::H264,
        VK_VIDEO_CODEC_OPERATION_DECODE_AV1_BIT_KHR => Codec::Av1,
        _ => return Err(VK_ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR),
    };
    let depth = VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR;
    if p.chromaSubsampling != VK_VIDEO_CHROMA_SUBSAMPLING_420_BIT_KHR
        || p.lumaBitDepth != depth
        || p.chromaBitDepth != depth
    {
        return Err(VK_ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR);
    }
    let unknown = VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR;
    match codec {
        Codec::H264 => {
            let h264 = h264.ok_or(unknown)?;
            if card::profile(h264.stdProfileIdc as u32).is_none() {
                return Err(unknown);
            }
            let baseline = h264.stdProfileIdc == STD_VIDEO_H264_PROFILE_IDC_BASELINE;
            match h264.pictureLayout {
                VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR => {}
                VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR
                    if !baseline => {}
                _ => return Err(VK_ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR),
            }
        }
        Codec::Av1 => {
            if av1.ok_or(unknown)?.stdProfile != STD_VIDEO_AV1_PROFILE_MAIN {
                return Err(unknown);
            }
        }
    }
    Ok(codec)
}

pub(crate) const BITSTREAM_OFFSET_ALIGN: u64 = video::BITSTREAM_ALIGN;
pub(crate) const BITSTREAM_SIZE_ALIGN: u64 = video::BITSTREAM_BYTES_ALIGN;

pub(crate) const fn max_active_references(codec: Codec) -> u32 {
    match codec {
        Codec::H264 => card::SLOTS - 1,
        Codec::Av1 => STD_VIDEO_AV1_REFS_PER_FRAME,
    }
}

/// The least and the most a picture may be: for av1, what the block's
/// context is sized for (`ac_video.c`).
pub(crate) fn extents(codec: Codec) -> (VkExtent2D, VkExtent2D) {
    let extent = |width, height| VkExtent2D { width, height };
    match codec {
        Codec::H264 => (extent(64, 64), extent(4096, 4096)),
        Codec::Av1 => (extent(16, 16), extent(8192, 4352)),
    }
}
pub(crate) const GRANULARITY: VkExtent2D = VkExtent2D {
    width: 16,
    height: 16,
};

pub(crate) const MAX_LEVEL: i32 = STD_VIDEO_H264_LEVEL_IDC_5_2;
/// The first level whose pictures are as large as av1's largest extent.
pub(crate) const MAX_AV1_LEVEL: i32 = STD_VIDEO_AV1_LEVEL_6_1;

pub(crate) const CAPABILITIES: VkVideoCapabilityFlagsKHR =
    VK_VIDEO_CAPABILITY_SEPARATE_REFERENCE_IMAGES_BIT_KHR;
/// Distinct only: a reference is laid out for the block alone, and the block
/// writes the output and the reference in one pass.
pub(crate) const DECODE_CAPABILITIES: VkVideoDecodeCapabilityFlagsKHR =
    VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_DISTINCT_BIT_KHR;

/// A reference is nothing else besides.
pub(crate) fn offered_with(
    usage: VkImageUsageFlags,
    offered: VkImageUsageFlags,
) -> VkImageUsageFlags {
    if usage & VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR != 0 {
        VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR
    } else {
        offered & !VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR
    }
}

pub(crate) fn std_header(codec: Codec) -> VkExtensionProperties {
    let (name, spec) = std_name(codec);
    advert::extension(name, spec)
}

const fn std_name(codec: Codec) -> (&'static CStr, u32) {
    match codec {
        Codec::H264 => (
            VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_EXTENSION_NAME,
            VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_SPEC_VERSION,
        ),
        Codec::Av1 => (
            VK_STD_VULKAN_VIDEO_CODEC_AV1_DECODE_EXTENSION_NAME,
            VK_STD_VULKAN_VIDEO_CODEC_AV1_DECODE_SPEC_VERSION,
        ),
    }
}

/// The block reads a linear reference wrong.
pub(crate) fn tilings(usage: VkImageUsageFlags) -> &'static [VkImageTiling] {
    if usage & VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR != 0 {
        &[VK_IMAGE_TILING_OPTIMAL]
    } else {
        &[VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TILING_LINEAR]
    }
}

#[derive(Clone)]
struct Seq {
    sps: Sps,
    lists: Option<StdVideoH264ScalingLists>,
}

#[derive(Clone)]
struct Pic {
    pps: Pps,
    lists: Option<StdVideoH264ScalingLists>,
}

#[derive(Clone, Copy)]
pub(crate) struct Av1Sequence {
    header: StdVideoAV1SequenceHeader,
    color: StdVideoAV1ColorConfig,
}

#[derive(Clone, Default)]
pub(crate) struct Parameters {
    seqs: BTreeMap<u8, Seq>,
    pics: BTreeMap<(u8, u8), Pic>,
    av1: Option<Av1Sequence>,
}

impl Parameters {
    pub(crate) fn add_sps(
        &mut self,
        s: &StdVideoH264SequenceParameterSet,
        lists: Option<&StdVideoH264ScalingLists>,
    ) {
        let seq = Seq {
            sps: s.into(),
            lists: lists.copied(),
        };
        self.seqs.insert(s.seq_parameter_set_id, seq);
    }

    pub(crate) fn add_pps(
        &mut self,
        p: &StdVideoH264PictureParameterSet,
        lists: Option<&StdVideoH264ScalingLists>,
    ) {
        let pic = Pic {
            pps: p.into(),
            lists: lists.copied(),
        };
        let key = (p.seq_parameter_set_id, p.pic_parameter_set_id);
        self.pics.insert(key, pic);
    }

    pub(crate) fn set_av1(
        &mut self,
        header: &StdVideoAV1SequenceHeader,
        color: &StdVideoAV1ColorConfig,
    ) {
        let header = StdVideoAV1SequenceHeader {
            pColorConfig: core::ptr::null(),
            pTimingInfo: core::ptr::null(),
            ..*header
        };
        self.av1 = Some(Av1Sequence {
            header,
            color: *color,
        });
    }

    fn sets(&self, info: &StdVideoDecodeH264PictureInfo) -> Option<H264Sets<'_>> {
        let seq = self.seqs.get(&info.seq_parameter_set_id)?;
        let key = (info.seq_parameter_set_id, info.pic_parameter_set_id);
        let pic = self.pics.get(&key)?;
        let scaling = Scaling::of(seq.lists.as_ref(), pic.lists.as_ref());
        Some(H264Sets {
            sps: &seq.sps,
            pps: &pic.pps,
            scaling,
        })
    }
}

struct H264Sets<'a> {
    sps: &'a Sps,
    pps: &'a Pps,
    scaling: Scaling,
}

static HANDLES: AtomicU32 = AtomicU32::new(1);

pub(crate) const MEMORY_ALIGN: u64 = 1 << 16;

#[derive(Clone, Copy)]
pub(crate) struct Coding {
    pub session: VkVideoSessionKHR,
    pub parameters: VkVideoSessionParametersKHR,
    /// A bit for each slot the scope was begun with a picture in.
    pub bound: u32,
}

pub(crate) struct VideoSession {
    pub card: Session,
    pub scratch: Layout,
    pub memory: Option<u64>,
}

impl VideoSession {
    /// The firmware keeps a context for each slot, and one more for a picture
    /// set up nowhere.
    pub(crate) fn new(codec: Codec, extent: VkExtent2D, slots: u32, scratch: Layout) -> Self {
        VideoSession {
            card: Session {
                handle: HANDLES.fetch_add(1, Ordering::Relaxed),
                codec,
                width: extent.width,
                height: extent.height,
                contexts: (slots + 1).min(codec.slots()),
            },
            scratch,
            memory: None,
        }
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.scratch_at() + u64::from(self.scratch.bytes())
    }

    fn scratch_at(&self) -> u64 {
        u64::from(self.card.context_bytes()).next_multiple_of(MEMORY_ALIGN)
    }
}

pub(crate) fn takes_header(codec: Codec, h: &VkExtensionProperties) -> bool {
    let (name, spec) = std_name(codec);
    let ours = name.to_bytes_with_nul();
    let theirs = h.extensionName.iter().map(|&c| c as u8);
    theirs.take(ours.len()).eq(ours.iter().copied()) && h.specVersion <= spec
}

/// What the block decodes into and refers to: nv12.
pub(crate) const PICTURE_FORMAT: VkFormat = VK_FORMAT_G8_B8R8_2PLANE_420_UNORM;

pub(crate) fn takes_formats(picture: VkFormat, reference: Option<VkFormat>) -> bool {
    picture == PICTURE_FORMAT && reference.is_none_or(|r| r == PICTURE_FORMAT)
}

pub(crate) fn reference_layout(extent: VkExtent2D) -> Option<Layout> {
    let info = VkImageCreateInfo {
        sType: VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
        pNext: core::ptr::null(),
        flags: 0,
        imageType: VK_IMAGE_TYPE_2D,
        format: PICTURE_FORMAT,
        extent: VkExtent3D {
            width: extent.width,
            height: extent.height,
            depth: 1,
        },
        mipLevels: 1,
        arrayLayers: 1,
        samples: VK_SAMPLE_COUNT_1_BIT,
        tiling: tilings(VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR)[0],
        usage: VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR,
        sharingMode: VK_SHARING_MODE_EXCLUSIVE,
        queueFamilyIndexCount: 0,
        pQueueFamilyIndices: core::ptr::null(),
        initialLayout: VK_IMAGE_LAYOUT_UNDEFINED,
    };
    Some(picture(&resource::image(&info).ok()?)?.layout)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Picture {
    pub va: u64,
    pub layout: Layout,
}

pub(crate) fn picture(image: &Image) -> Option<Picture> {
    let [luma, chroma] = &image.planes[..] else {
        return None;
    };
    let plane = |p: &ImagePlane| {
        let level = &p.layout.levels[0];
        video::Plane {
            offset: p.at as u32,
            pitch: p.layout.row_bytes(0),
            rows: level.height,
        }
    };
    Some(Picture {
        va: image.va,
        layout: Layout {
            luma: plane(luma),
            chroma: plane(chroma),
            swizzle: luma.layout.surface.tiling.swizzle(),
        },
    })
}

pub(crate) struct Decode<'a> {
    pub bitstream: (u64, u32),
    pub target: Picture,
    pub setup: Option<(u8, Picture)>,
    pub refs: &'a [(u8, Picture)],
    pub bound: u32,
    pub coded: Coded<'a>,
}

pub(crate) enum Coded<'a> {
    /// Each reference's info, in the order of `Decode::refs`.
    H264(
        &'a StdVideoDecodeH264PictureInfo,
        Vec<StdVideoDecodeH264ReferenceInfo>,
    ),
    Av1 {
        frame: card_av1::Frame<'a>,
        names: [i32; STD_VIDEO_AV1_REFS_PER_FRAME as usize],
        extent: VkExtent2D,
    },
}

pub(crate) fn reset(
    s: &VideoSession,
    va: u64,
    message: &mut [u8],
) -> Result<Package, &'static str> {
    let context = s
        .memory
        .ok_or("a session reset before its memory is bound")?;
    Ok(video::create(&s.card, context, va, message))
}

fn references(
    slots: &[(u8, Picture)],
    infos: &[StdVideoDecodeH264ReferenceInfo],
) -> Vec<Reference> {
    let mut refs: Vec<Reference> = Vec::with_capacity(slots.len());
    for (&(index, picture), info) in slots.iter().zip(infos) {
        let f = info.flags;
        let fields = match [f.top_field_flag(), f.bottom_field_flag()] {
            [false, false] => [true, true],
            fields => fields,
        };
        let at = match refs.iter().position(|r| r.slot == index) {
            Some(at) => at,
            None => {
                refs.push(Reference {
                    slot: index,
                    va: picture.va,
                    frame_num: info.FrameNum.into(),
                    long_term: f.used_for_long_term_reference(),
                    order_cnt: info.PicOrderCnt,
                    fields: [false; 2],
                    non_existing: f.is_non_existing(),
                });
                refs.len() - 1
            }
        };
        let r = &mut refs[at];
        for (n, _) in fields.iter().enumerate().filter(|(_, on)| **on) {
            r.fields[n] = true;
            r.order_cnt[n] = info.PicOrderCnt[n];
        }
    }
    refs.sort_by_key(|r| r.slot);
    refs
}

struct PlacedDecode {
    slot: u8,
    picture: Picture,
    dpb: Layout,
}

/// A decode that sets up no reference still has the block write one: into
/// the session's scratch picture, in a slot nothing is bound to or refers to.
fn placed(
    s: &VideoSession,
    setup: Option<(u8, Picture)>,
    refs: &[(u8, Picture)],
    bound: u32,
) -> Result<PlacedDecode, &'static str> {
    let context = s
        .memory
        .ok_or("a decode before the session's memory is bound")?;
    let scratch = Picture {
        va: context + s.scratch_at(),
        layout: s.scratch,
    };
    let last = s.card.contexts as u8 - 1;
    let (slot, picture) = setup.unwrap_or_else(|| {
        let unbound = |i: &u8| bound >> i & 1 == 0 && refs.iter().all(|r| r.0 != *i);
        ((0..last).find(unbound).unwrap_or(last), scratch)
    });
    let dpb = match (setup, refs.first()) {
        (Some((_, p)), _) | (None, Some(&(_, p))) => p.layout,
        (None, None) => scratch.layout,
    };
    if refs.iter().any(|r| r.1.layout != dpb) {
        return Err("references of different layouts");
    }
    if setup.is_none() && dpb.bytes() > scratch.layout.bytes() {
        return Err("references larger than the session's pictures");
    }
    Ok(PlacedDecode { slot, picture, dpb })
}

pub(crate) fn decode(
    s: &VideoSession,
    params: &Parameters,
    d: &Decode<'_>,
    va: u64,
    message: &mut [u8],
) -> Result<Package, &'static str> {
    let PlacedDecode {
        slot,
        picture: setup,
        dpb,
    } = placed(s, d.setup, d.refs, d.bound)?;
    let at = Buffers {
        context: s.memory.unwrap_or_default(),
        message: va,
        bitstream: d.bitstream.0,
        bitstream_bytes: d.bitstream.1,
        target: d.target.va,
        setup: setup.va,
    };
    let layouts = (&dpb, &d.target.layout);
    match &d.coded {
        Coded::H264(info, infos) => {
            let H264Sets { sps, pps, scaling } = params
                .sets(info)
                .ok_or("a picture naming a parameter set the session's parameters lack")?;
            let picture = card::Picture {
                sps,
                pps,
                scaling: &scaling,
                frame_num: info.frame_num.into(),
                order_cnt: info.PicOrderCnt,
                slot,
                refs: &references(d.refs, infos),
            };
            Ok(card::decode(&s.card, &at, layouts, &picture, message))
        }
        Coded::Av1 {
            frame,
            names,
            extent,
        } => {
            let sequence = params
                .av1
                .as_ref()
                .ok_or("a decode with no av1 sequence header")?;
            let mut refs: Vec<card_av1::Reference> = Vec::with_capacity(d.refs.len());
            for &(slot, picture) in d.refs {
                if refs.iter().all(|r| r.slot != slot) {
                    refs.push(card_av1::Reference {
                        slot,
                        va: picture.va,
                    });
                }
            }
            let named = |i: i32| {
                u8::try_from(i)
                    .ok()
                    .filter(|i| refs.iter().any(|r| r.slot == *i))
            };
            let picture = card_av1::Picture {
                sequence: &sequence.header,
                color: &sequence.color,
                frame: *frame,
                extent: (extent.width, extent.height),
                slot: (slot, d.setup.is_some()),
                names: names.map(named),
                refs: &refs,
            };
            Ok(card_av1::decode(&s.card, &at, layouts, &picture, message))
        }
    }
}

#[cfg(test)]
mod tests {
    use stel_codec::h264::{
        PicParameterSet, SeqParameterSet, nal_unit, pic_parameter_set_rbsp, seq_parameter_set_rbsp,
    };
    use stel_codec_std::h264 as std_h264;
    use stel_core::gc::v12_0_cb_defs::{ADDR3_64KB_2D, ADDR3_LINEAR};

    use super::*;
    use crate::vk_defs::{
        StdVideoDecodeH264PictureInfoFlags, StdVideoDecodeH264ReferenceInfoFlags,
    };

    const SPS: &str = "67640015ad9464763b8ac4444a323931dc526222a51cc73410690a2a3235088acdcd9a6a14c42429b66488cd42229337326688a348d1393d7c9fafe4fd7c9eb93524a22668dcde2be4fc9fcdf93e4f2726690b660584b2";
    const PPS: &str = "68cb80598e11846118461184611847";

    fn rbsp(hex: &str) -> Vec<u8> {
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        nal_unit(&bytes).unwrap().rbsp
    }

    fn sets() -> (SeqParameterSet, PicParameterSet) {
        let seq = seq_parameter_set_rbsp(&rbsp(SPS)).unwrap();
        let pic = pic_parameter_set_rbsp(&rbsp(PPS), |_| Some(&seq)).unwrap();
        (seq, pic)
    }

    type Lists = Option<StdVideoH264ScalingLists>;

    fn std_sets(
        seq: &SeqParameterSet,
        pic: &PicParameterSet,
    ) -> (
        (StdVideoH264SequenceParameterSet, Lists),
        (StdVideoH264PictureParameterSet, Lists),
    ) {
        let lists = |m: &Option<_>| m.as_ref().map(std_h264::lists);
        (
            (std_h264::sps(seq).unwrap(), lists(&seq.seq_scaling_matrix)),
            (std_h264::pps(pic), lists(&pic.pic_scaling_matrix)),
        )
    }

    fn info(seq: &SeqParameterSet, pic: &PicParameterSet) -> StdVideoDecodeH264PictureInfo {
        StdVideoDecodeH264PictureInfo {
            flags: StdVideoDecodeH264PictureInfoFlags::default(),
            seq_parameter_set_id: seq.seq_parameter_set_id,
            pic_parameter_set_id: pic.pic_parameter_set_id,
            reserved1: 0,
            reserved2: 0,
            frame_num: 5,
            idr_pic_id: 0,
            PicOrderCnt: [20, 21],
        }
    }

    fn reference(
        flags: StdVideoDecodeH264ReferenceInfoFlags,
        frame_num: u16,
        order_cnt: [i32; 2],
    ) -> StdVideoDecodeH264ReferenceInfo {
        StdVideoDecodeH264ReferenceInfo {
            flags,
            FrameNum: frame_num,
            reserved: 0,
            PicOrderCnt: order_cnt,
        }
    }

    const MEMORY: u64 = 0x10_0000_0000;
    const PICTURES: u64 = 0x20_0000_0000;

    fn session() -> VideoSession {
        let extent = VkExtent2D {
            width: 1920,
            height: 1088,
        };
        let mut s = VideoSession::new(Codec::H264, extent, 16, reference_layout(extent).unwrap());
        s.memory = Some(MEMORY);
        s
    }

    fn slot_picture(slot: u8, layout: Layout) -> Picture {
        Picture {
            va: PICTURES + u64::from(slot) * (1 << 24),
            layout,
        }
    }

    fn both(
        (seq, pic): (&SeqParameterSet, &PicParameterSet),
        info: &StdVideoDecodeH264PictureInfo,
        d: &Decode<'_>,
        refs: &[Reference],
        (slot, setup): (u8, u64),
    ) -> ([Vec<u8>; 2], [Package; 2]) {
        let s = session();
        let ((std_sps, sps_lists), (std_pps, pps_lists)) = std_sets(seq, pic);
        let mut params = Parameters::default();
        params.add_sps(&std_sps, sps_lists.as_ref());
        params.add_pps(&std_pps, pps_lists.as_ref());
        let va = 0x30_0000_0000;
        let mut ours = vec![0; video::MESSAGE_BYTES];
        let package = decode(&s, &params, d, va, &mut ours).unwrap();

        let (sps, pps) = (Sps::from(&std_sps), Pps::from(&std_pps));
        let scaling = Scaling::of(sps_lists.as_ref(), pps_lists.as_ref());
        let at = Buffers {
            context: MEMORY,
            message: va,
            bitstream: d.bitstream.0,
            bitstream_bytes: d.bitstream.1,
            target: d.target.va,
            setup,
        };
        let picture = card::Picture {
            sps: &sps,
            pps: &pps,
            scaling: &scaling,
            frame_num: info.frame_num.into(),
            order_cnt: info.PicOrderCnt,
            slot,
            refs,
        };
        let dpb = d.setup.map_or(s.scratch, |(_, p)| p.layout);
        let mut theirs = vec![0; video::MESSAGE_BYTES];
        let expected = card::decode(
            &s.card,
            &at,
            (&dpb, &d.target.layout),
            &picture,
            &mut theirs,
        );
        ([ours, theirs], [package, expected])
    }

    #[test]
    fn a_decode_tells_the_block_what_the_tracer_does() {
        let (seq, pic) = sets();
        let sets = (&seq, &pic);
        let std = info(&seq, &pic);
        let dpb = session().scratch;
        let linear = Layout {
            luma: video::Plane {
                offset: 0,
                pitch: 2048,
                rows: 1088,
            },
            chroma: video::Plane {
                offset: 2048 * 1088,
                pitch: 2048,
                rows: 544,
            },
            swizzle: ADDR3_LINEAR,
        };
        let frame = StdVideoDecodeH264ReferenceInfoFlags::default();
        // ffmpeg names a slot by its place among 36 pictures, past the 17 offered.
        let slots = [
            (35, slot_picture(35, dpb)),
            (1, slot_picture(1, dpb)),
            (2, slot_picture(2, dpb)),
            (2, slot_picture(2, dpb)),
        ];
        let infos = vec![
            reference(frame, 3, [12, 13]),
            reference(frame.with_used_for_long_term_reference(true), 0, [2, 3]),
            reference(frame.with_bottom_field_flag(true), 4, [16, 17]),
            reference(frame.with_top_field_flag(true), 4, [16, 17]),
        ];
        let refs = [
            Reference {
                slot: 1,
                va: slot_picture(1, dpb).va,
                frame_num: 0,
                long_term: true,
                order_cnt: [2, 3],
                fields: [true, true],
                non_existing: false,
            },
            Reference {
                slot: 2,
                va: slot_picture(2, dpb).va,
                frame_num: 4,
                long_term: false,
                order_cnt: [16, 17],
                fields: [true, true],
                non_existing: false,
            },
            Reference {
                slot: 35,
                va: slot_picture(35, dpb).va,
                frame_num: 3,
                long_term: false,
                order_cnt: [12, 13],
                fields: [true, true],
                non_existing: false,
            },
        ];
        let target = Picture {
            va: 0x40_0000_0000,
            layout: linear,
        };
        let setup = slot_picture(6, dpb);
        let d = Decode {
            bitstream: (0x50_0000_0100, 0x2380),
            target,
            setup: Some((6, setup)),
            refs: &slots,
            bound: 1 << 1 | 1 << 2 | 1 << 4 | 1 << 6,
            coded: Coded::H264(&std, infos),
        };
        let (messages, packages) = both(sets, &std, &d, &refs, (6, setup.va));
        assert!(messages[0] == messages[1]);
        assert_eq!(packages[0], packages[1]);

        let d = Decode { setup: None, ..d };
        let scratch = MEMORY + session().scratch_at();
        let (messages, packages) = both(sets, &std, &d, &refs, (0, scratch));
        assert!(messages[0] == messages[1]);
        assert_eq!(packages[0], packages[1]);
    }

    #[test]
    fn a_picture_is_its_planes() {
        let extent = VkExtent2D {
            width: 1280,
            height: 720,
        };
        let l = reference_layout(extent).unwrap();
        assert_eq!(l.swizzle, ADDR3_64KB_2D);
        assert_eq!((l.luma.offset, l.luma.pitch, l.luma.rows), (0, 1536, 768));
        assert_eq!((l.chroma.pitch, l.chroma.rows), (1536, 384));
        assert_eq!(l.chroma.offset, 1536 * 768);
    }
}
