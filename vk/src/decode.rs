use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

use stel_codec::h264::{ScalingList, ScalingMatrix};

use super::resource::{self, Image, Plane as ImagePlane};
use super::video::h264::{self as card, Pps, Reference, Scaling, Sps};
use super::video::{self, Buffers, Layout, Package, Session};
use super::vk_defs::{
    STD_VIDEO_H264_LEVEL_IDC_5_2, STD_VIDEO_H264_POC_TYPE_0, STD_VIDEO_H264_POC_TYPE_1,
    STD_VIDEO_H264_PROFILE_IDC_BASELINE, STD_VIDEO_H264_PROFILE_IDC_HIGH,
    STD_VIDEO_H264_PROFILE_IDC_MAIN, StdVideoDecodeH264PictureInfo,
    StdVideoDecodeH264ReferenceInfo, StdVideoH264PictureParameterSet, StdVideoH264ScalingLists,
    StdVideoH264SequenceParameterSet, VK_ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR,
    VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR,
    VK_ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR,
    VK_ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR, VK_FORMAT_G8_B8R8_2PLANE_420_UNORM,
    VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_TILING_LINEAR, VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_2D,
    VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR, VK_SAMPLE_COUNT_1_BIT, VK_SHARING_MODE_EXCLUSIVE,
    VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_EXTENSION_NAME,
    VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_SPEC_VERSION, VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
    VK_VIDEO_CAPABILITY_SEPARATE_REFERENCE_IMAGES_BIT_KHR, VK_VIDEO_CHROMA_SUBSAMPLING_420_BIT_KHR,
    VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR, VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR,
    VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_DISTINCT_BIT_KHR,
    VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR,
    VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR, VkExtensionProperties, VkExtent2D,
    VkExtent3D, VkFormat, VkImageCreateInfo, VkImageTiling, VkImageUsageFlags, VkResult,
    VkVideoCapabilityFlagsKHR, VkVideoDecodeCapabilityFlagsKHR, VkVideoDecodeH264ProfileInfoKHR,
    VkVideoProfileInfoKHR, VkVideoSessionKHR, VkVideoSessionParametersKHR,
};

pub(crate) fn profile(
    p: &VkVideoProfileInfoKHR,
    h264: Option<&VkVideoDecodeH264ProfileInfoKHR>,
) -> Result<(), VkResult> {
    if p.videoCodecOperation != VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR {
        return Err(VK_ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR);
    }
    let depth = VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR;
    if (p.chromaSubsampling, p.lumaBitDepth, p.chromaBitDepth)
        != (VK_VIDEO_CHROMA_SUBSAMPLING_420_BIT_KHR, depth, depth)
    {
        return Err(VK_ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR);
    }
    let h264 = h264.ok_or(VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR)?;
    let baseline = h264.stdProfileIdc == STD_VIDEO_H264_PROFILE_IDC_BASELINE;
    let main_or_high = matches!(
        h264.stdProfileIdc,
        STD_VIDEO_H264_PROFILE_IDC_MAIN | STD_VIDEO_H264_PROFILE_IDC_HIGH
    );
    if !baseline && !main_or_high {
        return Err(VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR);
    }
    match h264.pictureLayout {
        VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR => Ok(()),
        VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR if !baseline => {
            Ok(())
        }
        _ => Err(VK_ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR),
    }
}

pub(crate) const BITSTREAM_OFFSET_ALIGN: u64 = 256;
pub(crate) const BITSTREAM_SIZE_ALIGN: u64 = 128;

pub(crate) const MAX_DPB_SLOTS: u32 = 17;
pub(crate) const MAX_ACTIVE_REFERENCES: u32 = 16;

pub(crate) const MIN_EXTENT: VkExtent2D = VkExtent2D {
    width: 64,
    height: 64,
};
pub(crate) const MAX_EXTENT: VkExtent2D = VkExtent2D {
    width: 4096,
    height: 4096,
};
pub(crate) const GRANULARITY: VkExtent2D = VkExtent2D {
    width: 16,
    height: 16,
};

pub(crate) const MAX_LEVEL: i32 = STD_VIDEO_H264_LEVEL_IDC_5_2;

pub(crate) const CAPABILITIES: VkVideoCapabilityFlagsKHR =
    VK_VIDEO_CAPABILITY_SEPARATE_REFERENCE_IMAGES_BIT_KHR;
/// Distinct only: a reference is laid out for the block alone, and the block
/// writes the output and the reference in one pass.
pub(crate) const DECODE_CAPABILITIES: VkVideoDecodeCapabilityFlagsKHR =
    VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_DISTINCT_BIT_KHR;

pub(crate) fn usages(usage: VkImageUsageFlags, offered: VkImageUsageFlags) -> VkImageUsageFlags {
    if usage & VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR != 0 {
        VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR
    } else {
        offered
    }
}

pub(crate) fn std_header() -> VkExtensionProperties {
    let mut name = [0; 256];
    let bytes = VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_EXTENSION_NAME.to_bytes();
    for (to, &from) in name.iter_mut().zip(bytes) {
        *to = from as core::ffi::c_char;
    }
    VkExtensionProperties {
        extensionName: name,
        specVersion: VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_SPEC_VERSION,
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

const LEVELS: [u8; 19] = [
    10, 11, 12, 13, 20, 21, 22, 30, 31, 32, 40, 41, 42, 50, 51, 52, 60, 61, 62,
];

fn sps(s: &StdVideoH264SequenceParameterSet) -> Sps {
    let f = s.flags;
    let poc = s.pic_order_cnt_type;
    Sps {
        profile_idc: s.profile_idc as u8,
        level_idc: LEVELS.get(s.level_idc as usize).copied().unwrap_or(0),
        chroma_format_idc: s.chroma_format_idc as u8,
        bit_depth_luma_minus8: s.bit_depth_luma_minus8,
        bit_depth_chroma_minus8: s.bit_depth_chroma_minus8,
        log2_max_frame_num_minus4: s.log2_max_frame_num_minus4,
        pic_order_cnt_type: poc as u8,
        log2_max_pic_order_cnt_lsb_minus4: if poc == STD_VIDEO_H264_POC_TYPE_0 {
            s.log2_max_pic_order_cnt_lsb_minus4
        } else {
            0
        },
        max_num_ref_frames: s.max_num_ref_frames,
        pic_width_in_mbs_minus1: s.pic_width_in_mbs_minus1,
        pic_height_in_map_units_minus1: s.pic_height_in_map_units_minus1,
        direct_8x8_inference_flag: f.direct_8x8_inference_flag(),
        mb_adaptive_frame_field_flag: f.mb_adaptive_frame_field_flag(),
        frame_mbs_only_flag: f.frame_mbs_only_flag(),
        delta_pic_order_always_zero_flag: poc == STD_VIDEO_H264_POC_TYPE_1
            && f.delta_pic_order_always_zero_flag(),
        gaps_in_frame_num_value_allowed_flag: f.gaps_in_frame_num_value_allowed_flag(),
    }
}

fn pps(p: &StdVideoH264PictureParameterSet) -> Pps {
    let f = p.flags;
    Pps {
        entropy_coding_mode_flag: f.entropy_coding_mode_flag(),
        bottom_field_pic_order_in_frame_present_flag: f
            .bottom_field_pic_order_in_frame_present_flag(),
        num_ref_idx_l0_default_active_minus1: p.num_ref_idx_l0_default_active_minus1,
        num_ref_idx_l1_default_active_minus1: p.num_ref_idx_l1_default_active_minus1,
        weighted_pred_flag: f.weighted_pred_flag(),
        weighted_bipred_idc: p.weighted_bipred_idc as u8,
        pic_init_qp_minus26: p.pic_init_qp_minus26,
        pic_init_qs_minus26: p.pic_init_qs_minus26,
        chroma_qp_index_offset: p.chroma_qp_index_offset,
        deblocking_filter_control_present_flag: f.deblocking_filter_control_present_flag(),
        constrained_intra_pred_flag: f.constrained_intra_pred_flag(),
        redundant_pic_cnt_present_flag: f.redundant_pic_cnt_present_flag(),
        transform_8x8_mode_flag: f.transform_8x8_mode_flag(),
        second_chroma_qp_index_offset: p.second_chroma_qp_index_offset,
    }
}

fn matrix(l: &StdVideoH264ScalingLists) -> ScalingMatrix {
    fn list<const N: usize>(
        l: &StdVideoH264ScalingLists,
        i: usize,
        coded: [u8; N],
    ) -> ScalingList<N> {
        let bit = |mask: u16| mask >> i & 1 != 0;
        match (
            bit(l.scaling_list_present_mask),
            bit(l.use_default_scaling_matrix_mask),
        ) {
            (false, _) => ScalingList::FallBack,
            (true, true) => ScalingList::Default,
            (true, false) => ScalingList::Coded(coded),
        }
    }
    ScalingMatrix {
        lists_4x4: core::array::from_fn(|i| list(l, i, l.ScalingList4x4[i])),
        lists_8x8: core::array::from_fn(|i| list(l, 6 + i, l.ScalingList8x8[i])),
    }
}

#[derive(Clone)]
struct Seq {
    sps: Sps,
    matrix: Option<ScalingMatrix>,
}

#[derive(Clone)]
struct Pic {
    pps: Pps,
    matrix: Option<ScalingMatrix>,
}

#[derive(Clone, Default)]
pub(crate) struct Parameters {
    seqs: BTreeMap<u8, Seq>,
    pics: BTreeMap<(u8, u8), Pic>,
}

impl Parameters {
    pub(crate) fn add_sps(
        &mut self,
        s: &StdVideoH264SequenceParameterSet,
        lists: Option<&StdVideoH264ScalingLists>,
    ) {
        let seq = Seq {
            sps: sps(s),
            matrix: lists.map(matrix),
        };
        self.seqs.insert(s.seq_parameter_set_id, seq);
    }

    pub(crate) fn add_pps(
        &mut self,
        p: &StdVideoH264PictureParameterSet,
        lists: Option<&StdVideoH264ScalingLists>,
    ) {
        let pic = Pic {
            pps: pps(p),
            matrix: lists.map(matrix),
        };
        let key = (p.seq_parameter_set_id, p.pic_parameter_set_id);
        self.pics.insert(key, pic);
    }

    fn sets(&self, info: &StdVideoDecodeH264PictureInfo) -> Option<(&Sps, &Pps, Scaling)> {
        let seq = self.seqs.get(&info.seq_parameter_set_id)?;
        let key = (info.seq_parameter_set_id, info.pic_parameter_set_id);
        let pic = self.pics.get(&key)?;
        let scaling = Scaling::of(seq.matrix.as_ref(), pic.matrix.as_ref());
        Some((&seq.sps, &pic.pps, scaling))
    }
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
    pub(crate) fn new(extent: VkExtent2D, slots: u32, scratch: Layout) -> Self {
        VideoSession {
            card: Session {
                handle: HANDLES.fetch_add(1, Ordering::Relaxed),
                width: extent.width,
                height: extent.height,
                slots: (slots + 1).min(MAX_DPB_SLOTS),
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

pub(crate) fn takes_header(h: &VkExtensionProperties) -> bool {
    let ours = std_header();
    let name = |p: &VkExtensionProperties| {
        let end = p.extensionName.iter().position(|&c| c == 0);
        p.extensionName[..end.unwrap_or(p.extensionName.len())].to_vec()
    };
    name(h) == name(&ours) && h.specVersion <= ours.specVersion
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

#[derive(Clone, Copy)]
pub(crate) struct Slot {
    pub index: u8,
    pub picture: Picture,
    pub info: StdVideoDecodeH264ReferenceInfo,
}

pub(crate) struct Decode<'a> {
    pub info: &'a StdVideoDecodeH264PictureInfo,
    pub bitstream: (u64, u32),
    pub target: Picture,
    pub setup: Option<(u8, Picture)>,
    pub refs: &'a [Slot],
    pub bound: u32,
}

pub(crate) fn reset(
    s: &VideoSession,
    va: u64,
    message: &mut [u8],
) -> Result<Package, &'static str> {
    let context = s
        .memory
        .ok_or("a session reset before its memory is bound")?;
    let at = Buffers {
        context,
        message: va,
        bitstream: 0,
        bitstream_bytes: 0,
        target: 0,
        setup: 0,
    };
    Ok(video::create(&s.card, &at, message))
}

fn references(slots: &[Slot]) -> Vec<Reference> {
    let mut refs: Vec<Reference> = Vec::with_capacity(slots.len());
    for s in slots {
        let f = s.info.flags;
        let fields = match [f.top_field_flag(), f.bottom_field_flag()] {
            [false, false] => [true, true],
            fields => fields,
        };
        let at = match refs.iter().position(|r| r.slot == s.index) {
            Some(at) => at,
            None => {
                refs.push(Reference {
                    slot: s.index,
                    va: s.picture.va,
                    frame_num: s.info.FrameNum.into(),
                    long_term: f.used_for_long_term_reference(),
                    order_cnt: s.info.PicOrderCnt,
                    fields: [false; 2],
                    non_existing: f.is_non_existing(),
                });
                refs.len() - 1
            }
        };
        let r = &mut refs[at];
        for (n, _) in fields.iter().enumerate().filter(|(_, on)| **on) {
            r.fields[n] = true;
            r.order_cnt[n] = s.info.PicOrderCnt[n];
        }
    }
    refs.sort_by_key(|r| r.slot);
    refs
}

/// A decode that sets up no reference still has the block write one, into
/// the session's scratch picture.
pub(crate) fn decode(
    s: &VideoSession,
    params: &Parameters,
    d: &Decode<'_>,
    va: u64,
    message: &mut [u8],
) -> Result<Package, &'static str> {
    let context = s
        .memory
        .ok_or("a decode before the session's memory is bound")?;
    let (sps, pps, scaling) = params
        .sets(d.info)
        .ok_or("a picture naming a parameter set the session's parameters lack")?;
    let refs = references(d.refs);
    let scratch = Picture {
        va: context + s.scratch_at(),
        layout: s.scratch,
    };
    let last = s.card.slots as u8 - 1;
    let (slot, setup) = d.setup.unwrap_or_else(|| {
        let unbound = |i: &u8| d.bound >> i & 1 == 0 && refs.iter().all(|r| r.slot != *i);
        ((0..last).find(unbound).unwrap_or(last), scratch)
    });
    let dpb = match (d.setup, d.refs.first()) {
        (Some((_, p)), _) => p.layout,
        (None, Some(r)) => r.picture.layout,
        (None, None) => scratch.layout,
    };
    if d.refs.iter().any(|r| r.picture.layout != dpb) {
        return Err("references of different layouts");
    }
    if d.setup.is_none() && dpb.bytes() > scratch.layout.bytes() {
        return Err("references larger than the session's pictures");
    }
    let at = Buffers {
        context,
        message: va,
        bitstream: d.bitstream.0,
        bitstream_bytes: d.bitstream.1,
        target: d.target.va,
        setup: setup.va,
    };
    let picture = card::Picture {
        sps,
        pps,
        scaling: &scaling,
        frame_num: d.info.frame_num.into(),
        order_cnt: d.info.PicOrderCnt,
        slot,
        refs: &refs,
    };
    Ok(card::decode(
        &s.card,
        &at,
        (&dpb, &d.target.layout),
        &picture,
        message,
    ))
}

#[cfg(test)]
mod tests {
    use stel_codec::h264::{
        PicOrderCntType, PicParameterSet, SeqParameterSet, nal_unit, pic_parameter_set_rbsp,
        seq_parameter_set_rbsp,
    };
    use stel_core::gc::v12_0_cb_defs::{ADDR3_64KB_2D, ADDR3_LINEAR};

    use super::*;
    use crate::vk_defs::{
        StdVideoDecodeH264PictureInfoFlags, StdVideoDecodeH264ReferenceInfoFlags,
        StdVideoH264PpsFlags, StdVideoH264SpsFlags,
    };

    const STREAMS: [(&str, &[&str]); 3] = [
        ("27640028ad001b2a0584b2", &["28ee0b8c03"]),
        (
            "67640015ad9464763b8ac4444a323931dc526222a51cc73410690a2a3235088acdcd9a6a14c42429b66488cd42229337326688a348d1393d7c9fafe4fd7c9eb93524a22668dcde2be4fc9fcdf93e4f2726690b660584b2",
            &[
                "68ce01662c",
                "68ca80598e11846118461184611847",
                "68cb80598e11846118461184611847",
            ],
        ),
        ("274d40288d94a0b09640", &["28e88101e2"]),
    ];

    fn rbsp(hex: &str) -> Vec<u8> {
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        nal_unit(&bytes).unwrap().rbsp
    }

    fn bits(flags: &[bool]) -> u32 {
        flags
            .iter()
            .enumerate()
            .fold(0, |b, (n, &on)| b | u32::from(on) << n)
    }

    fn std_lists(m: &ScalingMatrix) -> StdVideoH264ScalingLists {
        fn put<const N: usize>(
            l: &mut StdVideoH264ScalingLists,
            i: usize,
            list: &ScalingList<N>,
            to: &mut [u8; N],
        ) {
            let (present, default) = match list {
                ScalingList::FallBack => (false, false),
                ScalingList::Default => (true, true),
                ScalingList::Coded(c) => {
                    *to = *c;
                    (true, false)
                }
            };
            l.scaling_list_present_mask |= u16::from(present) << i;
            l.use_default_scaling_matrix_mask |= u16::from(default) << i;
        }
        let mut l = StdVideoH264ScalingLists {
            scaling_list_present_mask: 0,
            use_default_scaling_matrix_mask: 0,
            ScalingList4x4: [[0; 16]; 6],
            ScalingList8x8: [[0; 64]; 6],
        };
        let (mut lists_4x4, mut lists_8x8) = (l.ScalingList4x4, l.ScalingList8x8);
        for (i, (list, to)) in m.lists_4x4.iter().zip(&mut lists_4x4).enumerate() {
            put(&mut l, i, list, to);
        }
        for (i, (list, to)) in m.lists_8x8.iter().zip(&mut lists_8x8).enumerate() {
            put(&mut l, 6 + i, list, to);
        }
        (l.ScalingList4x4, l.ScalingList8x8) = (lists_4x4, lists_8x8);
        l
    }

    fn std_sps(s: &SeqParameterSet) -> StdVideoH264SequenceParameterSet {
        let (poc, lsb, always_zero) = match s.pic_order_cnt_type {
            PicOrderCntType::Type0 {
                log2_max_pic_order_cnt_lsb_minus4,
            } => (0, log2_max_pic_order_cnt_lsb_minus4, false),
            PicOrderCntType::Type1 {
                delta_pic_order_always_zero_flag,
                ..
            } => (1, 0, delta_pic_order_always_zero_flag),
            PicOrderCntType::Type2 => (2, 0, false),
        };
        let flags = [
            (6, s.direct_8x8_inference_flag),
            (7, s.mb_adaptive_frame_field_flag),
            (8, s.frame_mbs_only_flag),
            (9, always_zero),
            (11, s.gaps_in_frame_num_value_allowed_flag),
            (14, s.seq_scaling_matrix.is_some()),
        ];
        StdVideoH264SequenceParameterSet {
            flags: StdVideoH264SpsFlags {
                bits0: flags.iter().fold(0, |b, &(n, on)| b | u32::from(on) << n),
            },
            profile_idc: s.profile_idc.into(),
            level_idc: LEVELS.iter().position(|&l| l == s.level_idc).unwrap() as i32,
            chroma_format_idc: s.chroma_format_idc.into(),
            seq_parameter_set_id: s.seq_parameter_set_id,
            bit_depth_luma_minus8: s.bit_depth_luma_minus8,
            bit_depth_chroma_minus8: s.bit_depth_chroma_minus8,
            log2_max_frame_num_minus4: s.log2_max_frame_num_minus4,
            pic_order_cnt_type: poc,
            offset_for_non_ref_pic: 0,
            offset_for_top_to_bottom_field: 0,
            log2_max_pic_order_cnt_lsb_minus4: lsb,
            num_ref_frames_in_pic_order_cnt_cycle: 0,
            max_num_ref_frames: s.max_num_ref_frames as u8,
            reserved1: 0,
            pic_width_in_mbs_minus1: s.pic_width_in_mbs_minus1,
            pic_height_in_map_units_minus1: s.pic_height_in_map_units_minus1,
            frame_crop_left_offset: 0,
            frame_crop_right_offset: 0,
            frame_crop_top_offset: 0,
            frame_crop_bottom_offset: 0,
            reserved2: 0,
            pOffsetForRefFrame: core::ptr::null(),
            pScalingLists: core::ptr::null(),
            pSequenceParameterSetVui: core::ptr::null(),
        }
    }

    fn std_pps(p: &PicParameterSet) -> StdVideoH264PictureParameterSet {
        StdVideoH264PictureParameterSet {
            flags: StdVideoH264PpsFlags {
                bits0: bits(&[
                    p.transform_8x8_mode_flag,
                    p.redundant_pic_cnt_present_flag,
                    p.constrained_intra_pred_flag,
                    p.deblocking_filter_control_present_flag,
                    p.weighted_pred_flag,
                    p.bottom_field_pic_order_in_frame_present_flag,
                    p.entropy_coding_mode_flag,
                    p.pic_scaling_matrix.is_some(),
                ]),
            },
            seq_parameter_set_id: p.seq_parameter_set_id,
            pic_parameter_set_id: p.pic_parameter_set_id,
            num_ref_idx_l0_default_active_minus1: p.num_ref_idx_l0_default_active_minus1,
            num_ref_idx_l1_default_active_minus1: p.num_ref_idx_l1_default_active_minus1,
            weighted_bipred_idc: p.weighted_bipred_idc.into(),
            pic_init_qp_minus26: p.pic_init_qp_minus26,
            pic_init_qs_minus26: p.pic_init_qs_minus26,
            chroma_qp_index_offset: p.chroma_qp_index_offset,
            second_chroma_qp_index_offset: p.second_chroma_qp_index_offset,
            pScalingLists: core::ptr::null(),
        }
    }

    fn sets(sps: &str, ppss: &[&str]) -> (SeqParameterSet, Vec<PicParameterSet>) {
        let seq = seq_parameter_set_rbsp(&rbsp(sps)).unwrap();
        let pics = ppss
            .iter()
            .map(|p| pic_parameter_set_rbsp(&rbsp(p), |_| Some(&seq)).unwrap())
            .collect();
        (seq, pics)
    }

    fn parameters(seq: &SeqParameterSet, pic: &PicParameterSet) -> Parameters {
        let mut params = Parameters::default();
        let lists = seq.seq_scaling_matrix.as_ref().map(std_lists);
        params.add_sps(&std_sps(seq), lists.as_ref());
        let lists = pic.pic_scaling_matrix.as_ref().map(std_lists);
        params.add_pps(&std_pps(pic), lists.as_ref());
        params
    }

    fn info(seq: &SeqParameterSet, pic: &PicParameterSet) -> StdVideoDecodeH264PictureInfo {
        StdVideoDecodeH264PictureInfo {
            flags: StdVideoDecodeH264PictureInfoFlags { bits0: 0 },
            seq_parameter_set_id: seq.seq_parameter_set_id,
            pic_parameter_set_id: pic.pic_parameter_set_id,
            reserved1: 0,
            reserved2: 0,
            frame_num: 5,
            idr_pic_id: 0,
            PicOrderCnt: [20, 21],
        }
    }

    #[test]
    fn std_sets_are_what_the_tracer_tells_the_block() {
        for (sps, ppss) in STREAMS {
            let (seq, pics) = sets(sps, ppss);
            for pic in &pics {
                let params = parameters(&seq, pic);
                let (s, p, scaling) = params.sets(&info(&seq, pic)).unwrap();
                assert_eq!(*s, Sps::from(&seq));
                assert_eq!(*p, Pps::from(pic));
                let codec = Scaling::of(
                    seq.seq_scaling_matrix.as_ref(),
                    pic.pic_scaling_matrix.as_ref(),
                );
                assert_eq!(scaling, codec);
            }
        }
    }

    fn reference(
        flags: [bool; 4],
        frame_num: u16,
        order_cnt: [i32; 2],
    ) -> StdVideoDecodeH264ReferenceInfo {
        StdVideoDecodeH264ReferenceInfo {
            flags: StdVideoDecodeH264ReferenceInfoFlags {
                bits0: bits(&flags),
            },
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
        let mut s = VideoSession::new(extent, 16, reference_layout(extent).unwrap());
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
        d: &Decode<'_>,
        refs: &[Reference],
        (slot, setup): (u8, u64),
    ) -> ([Vec<u8>; 2], [Package; 2]) {
        let s = session();
        let params = parameters(seq, pic);
        let va = 0x30_0000_0000;
        let mut ours = vec![0; video::MESSAGE_BYTES];
        let package = decode(&s, &params, d, va, &mut ours).unwrap();

        let (sps, pps) = (Sps::from(seq), Pps::from(pic));
        let scaling = Scaling::of(
            seq.seq_scaling_matrix.as_ref(),
            pic.pic_scaling_matrix.as_ref(),
        );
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
            frame_num: d.info.frame_num.into(),
            order_cnt: d.info.PicOrderCnt,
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
        let (seq, pics) = sets(STREAMS[1].0, STREAMS[1].1);
        let sets = (&seq, &pics[2]);
        let std = info(&seq, &pics[2]);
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
        let slots = [
            Slot {
                index: 4,
                picture: slot_picture(4, dpb),
                info: reference([false, false, false, false], 3, [12, 13]),
            },
            Slot {
                index: 1,
                picture: slot_picture(1, dpb),
                info: reference([false, false, true, false], 0, [2, 3]),
            },
            Slot {
                index: 2,
                picture: slot_picture(2, dpb),
                info: reference([false, true, false, false], 4, [16, 17]),
            },
            Slot {
                index: 2,
                picture: slot_picture(2, dpb),
                info: reference([true, false, false, false], 4, [16, 17]),
            },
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
                slot: 4,
                va: slot_picture(4, dpb).va,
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
            info: &std,
            bitstream: (0x50_0000_0100, 0x2380),
            target,
            setup: Some((6, setup)),
            refs: &slots,
            bound: 1 << 1 | 1 << 2 | 1 << 4 | 1 << 6,
        };
        let (messages, packages) = both(sets, &d, &refs, (6, setup.va));
        assert!(messages[0] == messages[1]);
        assert_eq!(packages[0], packages[1]);

        let d = Decode { setup: None, ..d };
        let scratch = MEMORY + session().scratch_at();
        let (messages, packages) = both(sets, &d, &refs, (0, scratch));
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
