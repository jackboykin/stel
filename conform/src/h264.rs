use stel_codec::h264::{
    self, Marking, PicOrderCntType, PicParameterSet, Pictures, ScalingList, ScalingMatrix,
    SeqParameterSet, Slice, Stored,
};
use stel_codec::{Picture, Plane};
use stel_vk_defs::{
    StdVideoDecodeH264PictureInfo, StdVideoDecodeH264PictureInfoFlags,
    StdVideoDecodeH264ReferenceInfo, StdVideoDecodeH264ReferenceInfoFlags,
    StdVideoH264PictureParameterSet, StdVideoH264PpsFlags, StdVideoH264ScalingLists,
    StdVideoH264SequenceParameterSet, StdVideoH264SpsFlags,
};

use crate::Verdict;
use crate::vk::Gpu;
use crate::vk::video::{Decode, Nv12, Sets, Video};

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
    let Some(mut video) = gpu.video(t.profile_idc, t.interlaced, t.size)? else {
        return Ok(Verdict::Skip("no video decode queue".into()));
    };
    let (right, compared, first) =
        decode_stream(&mut video, &bytes).map_err(|e| format!("{name}: {e}"))?;
    Ok(match first {
        None => Verdict::Pass,
        Some(why) => Verdict::Fail(format!(
            "{name}: {right} of {compared} pictures right; {why}"
        )),
    })
}

struct Taken {
    profile_idc: i32,
    interlaced: bool,
    size: (u32, u32),
}

fn takes(stream: &[u8]) -> Result<Option<Taken>, stel_codec::Error> {
    let mut pictures = Pictures::new();
    let mut t = Taken {
        profile_idc: 66,
        interlaced: false,
        size: (0, 0),
    };
    for unit in h264::nal_units(stream) {
        let data = unit?.nal_unit;
        if matches!(h264::nal_unit(data)?.nal_unit_type, 2..=4 | 14 | 15 | 20) {
            return Ok(None);
        }
        if pictures.nal_unit(data)?.slice.is_none() {
            continue;
        }
        let (Some(sps), Some(pps)) = (pictures.seq_parameter_set(), pictures.pic_parameter_set())
        else {
            continue;
        };
        if !matches!(sps.profile_idc, 66 | 77 | 100)
            || sps.chroma_format_idc != 1
            || sps.bit_depth_luma_minus8 + sps.bit_depth_chroma_minus8 != 0
            || pps.slice_groups.is_some()
        {
            return Ok(None);
        }
        t.profile_idc = t.profile_idc.max(sps.profile_idc.into());
        t.interlaced |= !sps.frame_mbs_only_flag;
        t.size.0 = t.size.0.max(sps.pic_width_in_mbs() * 16);
        t.size.1 = t.size.1.max(sps.frame_height_in_mbs() * 16);
    }
    Ok(Some(t))
}

struct Pending {
    sets: Sets,
    info: StdVideoDecodeH264PictureInfo,
    extent: (u32, u32),
    slot: u8,
    setup: StdVideoDecodeH264ReferenceInfo,
    refs: Vec<(u8, StdVideoDecodeH264ReferenceInfo)>,
    slices: Vec<u8>,
    offsets: Vec<u32>,
}

fn decode_stream(
    video: &mut Video,
    bytes: &[u8],
) -> Result<(usize, usize, Option<String>), String> {
    let mut pictures = Pictures::new();
    let mut decoder = h264::Decoder::new();
    let (mut pending, mut gpu_out, mut cpu_out) = (None::<Pending>, Vec::new(), Vec::new());
    let (mut right, mut compared, mut first) = (0, 0, None);
    let units = h264::nal_units(bytes).map(|u| u.map(|u| Some(u.nal_unit)));
    for unit in units.chain([Ok(None)]) {
        let unit = unit.map_err(|e| format!("syntax: {e:?}"))?;
        let (output, slice) = match unit {
            Some(unit) => {
                cpu_out.extend(decoder.nal_unit(unit).map_err(|e| format!("cpu: {e:?}"))?);
                let step = pictures
                    .nal_unit(unit)
                    .map_err(|e| format!("syntax: {e:?}"))?;
                if step.ended {
                    finish(video, pending.take())?;
                }
                (step.output, step.slice.map(|s| (s, unit)))
            }
            None => {
                cpu_out.extend(decoder.end_of_stream().map_err(|e| format!("cpu: {e:?}"))?);
                let output = pictures
                    .end_of_stream()
                    .map_err(|e| format!("syntax: {e:?}"))?;
                finish(video, pending.take())?;
                (output, None)
            }
        };
        for stored in output {
            let sps = pictures
                .seq_parameter_set()
                .ok_or("output before a sequence")?;
            gpu_out.push(read_picture(&video.output(stored.slot as u8), sps, stored));
        }
        if let Some((slice, unit)) = slice {
            if slice.first {
                pending = Some(begin(&pictures, &slice, unit[0] >> 5 != 0)?);
            }
            let p = pending.as_mut().ok_or("a slice outside a picture")?;
            p.offsets.push(p.slices.len() as u32);
            p.slices.extend([0, 0, 1]);
            p.slices.extend(unit);
        }
        let n = gpu_out.len().min(cpu_out.len());
        for (gpu_picture, cpu_picture) in gpu_out.drain(..n).zip(cpu_out.drain(..n)) {
            match differs(&gpu_picture, &cpu_picture) {
                None => right += 1,
                Some(why) => {
                    first.get_or_insert(format!("picture {compared}: {why}"));
                }
            }
            compared += 1;
        }
    }
    if gpu_out.len() != cpu_out.len() {
        return Err(format!(
            "{} pictures from the queue and {} from the cpu left over",
            gpu_out.len(),
            cpu_out.len()
        ));
    }
    Ok((right, compared, first))
}

fn bits(flags: &[bool]) -> u32 {
    flags
        .iter()
        .enumerate()
        .fold(0, |b, (n, &on)| b | u32::from(on) << n)
}

fn std_lists(m: &ScalingMatrix) -> StdVideoH264ScalingLists {
    fn put<const N: usize>(
        (present, default): (&mut u16, &mut u16),
        i: usize,
        list: &ScalingList<N>,
        to: &mut [u8; N],
    ) {
        let (p, d) = match list {
            ScalingList::FallBack => (false, false),
            ScalingList::Default => (true, true),
            ScalingList::Coded(c) => {
                *to = *c;
                (true, false)
            }
        };
        *present |= u16::from(p) << i;
        *default |= u16::from(d) << i;
    }
    let (mut present, mut default) = (0, 0);
    let (mut lists_4x4, mut lists_8x8) = ([[0; 16]; 6], [[0; 64]; 6]);
    for (i, (list, to)) in m.lists_4x4.iter().zip(&mut lists_4x4).enumerate() {
        put((&mut present, &mut default), i, list, to);
    }
    for (i, (list, to)) in m.lists_8x8.iter().zip(&mut lists_8x8).enumerate() {
        put((&mut present, &mut default), 6 + i, list, to);
    }
    StdVideoH264ScalingLists {
        scaling_list_present_mask: present,
        use_default_scaling_matrix_mask: default,
        ScalingList4x4: lists_4x4,
        ScalingList8x8: lists_8x8,
    }
}

const LEVELS: [u8; 19] = [
    10, 11, 12, 13, 20, 21, 22, 30, 31, 32, 40, 41, 42, 50, 51, 52, 60, 61, 62,
];

fn std_sps(s: &SeqParameterSet) -> StdVideoH264SequenceParameterSet {
    let (poc, lsb, always_zero, non_ref, top_to_bottom) = match &s.pic_order_cnt_type {
        PicOrderCntType::Type0 {
            log2_max_pic_order_cnt_lsb_minus4,
        } => (0, *log2_max_pic_order_cnt_lsb_minus4, false, 0, 0),
        PicOrderCntType::Type1 {
            delta_pic_order_always_zero_flag,
            offset_for_non_ref_pic,
            offset_for_top_to_bottom_field,
            ..
        } => (
            1,
            0,
            *delta_pic_order_always_zero_flag,
            *offset_for_non_ref_pic,
            *offset_for_top_to_bottom_field,
        ),
        PicOrderCntType::Type2 => (2, 0, false, 0, 0),
    };
    let crop = s.frame_cropping;
    let flags = [
        (6, s.direct_8x8_inference_flag),
        (7, s.mb_adaptive_frame_field_flag),
        (8, s.frame_mbs_only_flag),
        (9, always_zero),
        (10, s.separate_colour_plane_flag),
        (11, s.gaps_in_frame_num_value_allowed_flag),
        (12, s.qpprime_y_zero_transform_bypass_flag),
        (13, crop.is_some()),
        (14, s.seq_scaling_matrix.is_some()),
    ];
    let constraints = bits(&s.constraint_set_flags);
    StdVideoH264SequenceParameterSet {
        flags: StdVideoH264SpsFlags {
            bits0: flags
                .iter()
                .fold(constraints, |b, &(n, on)| b | u32::from(on) << n),
        },
        profile_idc: s.profile_idc.into(),
        level_idc: LEVELS.iter().position(|&l| l == s.level_idc).unwrap_or(0) as i32,
        chroma_format_idc: s.chroma_format_idc.into(),
        seq_parameter_set_id: s.seq_parameter_set_id,
        bit_depth_luma_minus8: s.bit_depth_luma_minus8,
        bit_depth_chroma_minus8: s.bit_depth_chroma_minus8,
        log2_max_frame_num_minus4: s.log2_max_frame_num_minus4,
        pic_order_cnt_type: poc,
        offset_for_non_ref_pic: non_ref,
        offset_for_top_to_bottom_field: top_to_bottom,
        log2_max_pic_order_cnt_lsb_minus4: lsb,
        num_ref_frames_in_pic_order_cnt_cycle: 0,
        max_num_ref_frames: s.max_num_ref_frames as u8,
        reserved1: 0,
        pic_width_in_mbs_minus1: s.pic_width_in_mbs_minus1,
        pic_height_in_map_units_minus1: s.pic_height_in_map_units_minus1,
        frame_crop_left_offset: crop.map_or(0, |c| c.frame_crop_left_offset),
        frame_crop_right_offset: crop.map_or(0, |c| c.frame_crop_right_offset),
        frame_crop_top_offset: crop.map_or(0, |c| c.frame_crop_top_offset),
        frame_crop_bottom_offset: crop.map_or(0, |c| c.frame_crop_bottom_offset),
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

fn begin(pictures: &Pictures, slice: &Slice, is_reference: bool) -> Result<Pending, String> {
    let (sps, pps) = match (pictures.seq_parameter_set(), pictures.pic_parameter_set()) {
        (Some(sps), Some(pps)) => (sps, pps),
        _ => return Err("a slice before its parameter sets".into()),
    };
    let refs = pictures
        .frame_buffers()
        .iter()
        .enumerate()
        .filter_map(|(slot, buffer)| {
            let fields = buffer.fields.map(|f| f.marking != Marking::Unused);
            let long_term = buffer.fields.iter().any(|f| f.marking == Marking::LongTerm);
            let frame_num = if long_term {
                buffer.long_term_frame_idx
            } else {
                buffer.frame_num
            };
            let order_cnt = buffer.fields.map(|f| f.order_cnt);
            (fields != [false; 2]).then(|| {
                let info = reference(fields, frame_num, long_term, order_cnt, buffer.non_existing);
                (slot as u8, info)
            })
        });
    let h = &slice.header;
    let field = h.bottom_field_flag;
    let info = StdVideoDecodeH264PictureInfo {
        flags: StdVideoDecodeH264PictureInfoFlags {
            bits0: bits(&[
                field.is_some(),
                false,
                h.idr_pic_id.is_some(),
                field == Some(true),
                is_reference,
            ]),
        },
        seq_parameter_set_id: sps.seq_parameter_set_id,
        pic_parameter_set_id: pps.pic_parameter_set_id,
        reserved1: 0,
        reserved2: 0,
        frame_num: h.frame_num,
        idr_pic_id: h.idr_pic_id.unwrap_or(0),
        PicOrderCnt: slice.field_order_cnt,
    };
    let fields = match field {
        None => [true, true],
        Some(bottom) => [!bottom, bottom],
    };
    Ok(Pending {
        sets: Sets {
            sps: std_sps(sps),
            sps_lists: sps.seq_scaling_matrix.as_ref().map(std_lists),
            pps: std_pps(pps),
            pps_lists: pps.pic_scaling_matrix.as_ref().map(std_lists),
        },
        info,
        extent: (sps.pic_width_in_mbs() * 16, sps.frame_height_in_mbs() * 16),
        slot: slice.slot as u8,
        setup: reference(
            fields,
            h.frame_num.into(),
            false,
            slice.field_order_cnt,
            false,
        ),
        refs: refs.collect(),
        slices: Vec::new(),
        offsets: Vec::new(),
    })
}

fn finish(video: &mut Video, pending: Option<Pending>) -> Result<(), String> {
    let Some(p) = pending else {
        return Ok(());
    };
    video.decode(&Decode {
        slices: &p.slices,
        offsets: &p.offsets,
        sets: &p.sets,
        info: p.info,
        extent: p.extent,
        slot: p.slot,
        setup: p.setup,
        refs: &p.refs,
    })
}

fn read_picture(nv12: &Nv12, sps: &SeqParameterSet, stored: Stored) -> Picture {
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
    let b = &nv12.bytes;
    let ((luma, luma_pitch), (chroma, chroma_pitch)) = (nv12.luma, nv12.chroma);
    Picture {
        depth: 8,
        planes: vec![
            plane(1, &|x, y| b[luma + y * luma_pitch + x]),
            plane(2, &|x, y| b[chroma + y * chroma_pitch + 2 * x]),
            plane(2, &|x, y| b[chroma + y * chroma_pitch + 2 * x + 1]),
        ],
    }
}

fn differs(gpu: &Picture, cpu: &Picture) -> Option<String> {
    for (n, (a, b)) in gpu.planes.iter().zip(&cpu.planes).enumerate() {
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
