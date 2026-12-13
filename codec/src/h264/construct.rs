use alloc::vec::Vec;

use super::super::Error;
use super::dpb::{FRAME_BUFFERS, FrameBuffer, Marking, Stored};
use super::frame::{Frame, Rows};
use super::inter::{
    NeighbourMotion, PredWeights, chroma_mv, default_weight, interpolate_chroma, interpolate_luma,
    luma_mv_pred, median_mv_pred, min_positive, temporal_direct_mvs,
};
use super::intra::{
    Neighbouring, intra_4x4, intra_8x8, intra_16x16, intra_chroma, intra_chroma_dc,
};
use super::macroblock::{Macroblock, MbType, PredMode};
use super::neighbours::{Neighbour, Position, chroma4x4_location, luma4x4_location};
use super::pictures::Slice;
use super::pps::PicParameterSet;
use super::slice::{PredWeightTable, SliceType};
use super::sps::SeqParameterSet;
use super::transform::{
    LevelScale4x4, LevelScale8x8, chroma_dc, intra_16x16_dc, inverse_scan_4x4, inverse_scan_8x8,
    level_scale_4x4, level_scale_8x8, qp_c, residual_4x4, residual_8x8, scaling_lists,
    sp_chroma_blocks, sp_luma_4x4,
};

#[derive(Clone, Copy)]
struct ColBlock {
    mv: [i16; 2],
    ref_idx: i8,
    ref_pic: u8,
}

impl ColBlock {
    const INTRA: Self = Self {
        mv: [0, 0],
        ref_idx: -1,
        ref_pic: 0,
    };

    fn ref_pic(self) -> Option<Stored> {
        if self.ref_pic == 0 {
            return None;
        }
        Some(Stored {
            slot: usize::from(self.ref_pic >> 2),
            fields: [self.ref_pic & 2 != 0, self.ref_pic & 1 != 0],
        })
    }
}

fn pack_stored(stored: Option<Stored>) -> u8 {
    let Some(Stored { slot, fields }) = stored else {
        return 0;
    };
    ((slot as u8) << 2) | (u8::from(fields[0]) << 1) | u8::from(fields[1])
}

#[derive(Clone, Copy)]
struct ColMb {
    field: bool,
    blocks: [ColBlock; 16],
}

impl ColMb {
    const INTRA: Self = Self {
        field: false,
        blocks: [ColBlock::INTRA; 16],
    };
}

#[derive(Default)]
pub(super) struct Colocated {
    mbaff: bool,
    fields: [Vec<ColMb>; 2],
}

pub(super) struct RefPictures<'a> {
    pub buffers: &'a [FrameBuffer],
    pub colocated: &'a [Colocated; FRAME_BUFFERS],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VertMvScale {
    OneToOne,
    FrmToFld,
    FldToFrm,
}

fn pic_order_cnt(buffers: &[FrameBuffer], pic: Stored) -> i32 {
    let fields = &buffers[pic.slot].fields;
    match pic.fields {
        [true, true] => fields[0].order_cnt.min(fields[1].order_cnt),
        [true, false] => fields[0].order_cnt,
        _ => fields[1].order_cnt,
    }
}

fn has_marking(buffers: &[FrameBuffer], pic: Stored, marking: Marking) -> bool {
    buffers[pic.slot]
        .fields
        .iter()
        .zip(pic.fields)
        .all(|(field, used)| !used || field.marking == marking)
}

#[derive(Clone, Copy)]
pub(super) struct Constructed {
    pub slice: u32,
    pub mb_type: MbType,
    pub mb_field_decoding_flag: bool,
    pub transform_size_8x8_flag: bool,
    pub qp: [i8; 3],
    pub intra4x4_pred_mode: [u8; 16],
    pub non_zero_luma: u16,
    pub ref_idx: [[i8; 2]; 16],
    pub mv: [[[i16; 2]; 2]; 16],
}

impl Default for Constructed {
    fn default() -> Self {
        Self {
            slice: 0,
            mb_type: MbType::PSkip,
            mb_field_decoding_flag: false,
            transform_size_8x8_flag: false,
            qp: [0; 3],
            intra4x4_pred_mode: [2; 16],
            non_zero_luma: 0,
            ref_idx: [[-1; 2]; 16],
            mv: [[[0; 2]; 2]; 16],
        }
    }
}

#[derive(Clone)]
pub(super) struct SliceOf {
    pub slice_type: SliceType,
    pub disable_deblocking_filter_idc: u8,
    pub filter_offset_a: i32,
    pub filter_offset_b: i32,
    pub ref_pic_list: [Vec<Option<Stored>>; 2],
}

#[derive(Default)]
pub(super) struct Construction {
    pub pic_width_in_mbs: usize,
    pub rows: Rows,
    pub field_pic_flag: bool,
    pub mbaff_frame_flag: bool,
    bottom_field_flag: Option<bool>,
    curr_poc: i32,
    curr_field_poc: [i32; 2],
    direct_8x8_inference_flag: bool,
    pub plane_id: usize,
    pub chroma_array_type: u8,
    pub sub_c: (usize, usize),
    pub mb_size_c: (usize, usize),
    pub bit_depth: [u8; 2],
    pub macroblocks: Vec<Constructed>,
    pub slices: Vec<SliceOf>,
    weighted_pred_flag: bool,
    weighted_bipred_idc: u8,
    direct_spatial_mv_pred_flag: bool,
    pred_weight_table: Option<PredWeightTable>,
    constrained_intra_pred_flag: bool,
    sp_for_switch_flag: bool,
    qs: [i32; 3],
    transform_bypass: bool,
    chroma_qp_index_offset: [i32; 2],
    qp_y_prev: i32,
    qp: [i32; 3],
    level_scale_4x4: [LevelScale4x4; 6],
    level_scale_8x8: [LevelScale8x8; 6],
    decoded_4x4: u16,
}

#[derive(Clone, Copy)]
struct NeighboursAbc {
    a: NeighbourMotion,
    b: NeighbourMotion,
    c: NeighbourMotion,
}

#[derive(Clone, Copy)]
struct ColocatedBlock {
    block: ColBlock,
    scale: VertMvScale,
    first_ref_l1: Stored,
}

#[derive(Clone, Copy)]
struct ColocatedLocation {
    mb_addr: usize,
    y: usize,
    scale: VertMvScale,
}

impl Construction {
    pub(super) fn begin_picture(&mut self, slice: &Slice, sps: &SeqParameterSet, plane_id: usize) {
        let header = &slice.header;
        let pic_height_in_mbs =
            sps.frame_height_in_mbs() / (1 + u32::from(header.field_pic_flag()));
        self.pic_width_in_mbs = sps.pic_width_in_mbs() as usize;
        self.rows = Rows::of(header.bottom_field_flag);
        self.field_pic_flag = header.field_pic_flag();
        self.mbaff_frame_flag = sps.mb_adaptive_frame_field_flag && !header.field_pic_flag();
        self.bottom_field_flag = header.bottom_field_flag;
        self.curr_poc = slice.order_cnt;
        self.curr_field_poc = slice.field_order_cnt;
        self.direct_8x8_inference_flag = sps.direct_8x8_inference_flag;
        self.plane_id = plane_id;
        self.chroma_array_type = sps.chroma_array_type();
        self.sub_c = sps
            .sub_width_height_c()
            .map_or((1, 1), |(w, h)| (w as usize, h as usize));
        self.mb_size_c = sps
            .sub_width_height_c()
            .map_or((0, 0), |(sub_width_c, sub_height_c)| {
                (16 / sub_width_c as usize, 16 / sub_height_c as usize)
            });
        self.bit_depth = [
            8 + sps.bit_depth_luma_minus8,
            8 + sps.bit_depth_chroma_minus8,
        ];
        self.macroblocks.clear();
        self.macroblocks.resize(
            self.pic_width_in_mbs * pic_height_in_mbs as usize,
            Constructed::default(),
        );
        self.slices.clear();
    }

    pub(super) fn save_colocated(&self, colocated: &mut Colocated) {
        let field_idx = usize::from(self.bottom_field_flag == Some(true));
        if self.bottom_field_flag.is_none() {
            colocated.mbaff = self.mbaff_frame_flag;
            colocated.fields[1].clear();
        }
        let has_inter = self.macroblocks.iter().any(|mb| !mb.mb_type.is_intra());
        let dst = &mut colocated.fields[field_idx];
        dst.clear();
        if !has_inter {
            return;
        }
        dst.resize(self.macroblocks.len(), ColMb::INTRA);
        for (mb_addr, (mb, out)) in self.macroblocks.iter().zip(dst.iter_mut()).enumerate() {
            out.field = mb.mb_field_decoding_flag;
            if mb.mb_type.is_intra() {
                continue;
            }
            for (blk, cell) in out.blocks.iter_mut().enumerate() {
                let (list, ref_idx) = if mb.ref_idx[blk][0] >= 0 {
                    (0, mb.ref_idx[blk][0])
                } else if mb.ref_idx[blk][1] >= 0 {
                    (1, mb.ref_idx[blk][1])
                } else {
                    continue;
                };
                *cell = ColBlock {
                    mv: mb.mv[blk][list],
                    ref_idx,
                    ref_pic: pack_stored(self.resolve_ref_pic(mb_addr, list, ref_idx)),
                };
            }
        }
    }

    pub(super) fn begin_slice(
        &mut self,
        slice: &Slice,
        pps: &PicParameterSet,
        sps: &SeqParameterSet,
    ) -> Result<(), Error> {
        let header = &slice.header;
        let (lists_4x4, lists_8x8) = scaling_lists(
            sps.seq_scaling_matrix.as_ref(),
            pps.pic_scaling_matrix.as_ref(),
        );
        let scale_4x4 =
            lists_4x4.map(|l| level_scale_4x4(&inverse_scan_4x4(&l.map(i32::from), false)));
        let scale_8x8 =
            lists_8x8.map(|l| level_scale_8x8(&inverse_scan_8x8(&l.map(i32::from), false)));
        self.level_scale_4x4 = scale_4x4;
        self.level_scale_8x8 = scale_8x8;
        if sps.separate_colour_plane_flag {
            self.level_scale_4x4[0] = scale_4x4[self.plane_id];
            self.level_scale_4x4[3] = scale_4x4[self.plane_id + 3];
            self.level_scale_8x8[0] = scale_8x8[2 * self.plane_id];
            self.level_scale_8x8[1] = scale_8x8[2 * self.plane_id + 1];
        }
        self.slices.push(SliceOf {
            slice_type: header.slice_type(),
            disable_deblocking_filter_idc: header.disable_deblocking_filter_idc,
            filter_offset_a: i32::from(header.slice_alpha_c0_offset_div2) << 1,
            filter_offset_b: i32::from(header.slice_beta_offset_div2) << 1,
            ref_pic_list: slice.ref_pic_list.clone(),
        });
        self.weighted_pred_flag = pps.weighted_pred_flag;
        self.weighted_bipred_idc = pps.weighted_bipred_idc;
        self.direct_spatial_mv_pred_flag = header.direct_spatial_mv_pred_flag.unwrap_or(false);
        self.pred_weight_table = header.pred_weight_table.clone();
        self.constrained_intra_pred_flag = pps.constrained_intra_pred_flag;
        self.sp_for_switch_flag = header.sp_for_switch_flag.unwrap_or(false);
        self.transform_bypass = sps.qpprime_y_zero_transform_bypass_flag;
        self.chroma_qp_index_offset = [
            pps.chroma_qp_index_offset.into(),
            pps.second_chroma_qp_index_offset.into(),
        ];
        let qs_y =
            26 + i32::from(pps.pic_init_qs_minus26) + i32::from(header.slice_qs_delta.unwrap_or(0));
        self.qs = [
            qs_y,
            qp_c(qs_y, self.chroma_qp_index_offset[0], 0),
            qp_c(qs_y, self.chroma_qp_index_offset[1], 0),
        ];
        self.qp_y_prev = 26 + i32::from(pps.pic_init_qp_minus26) + i32::from(header.slice_qp_delta);
        Ok(())
    }

    fn qp_bd_offset(&self) -> [i32; 2] {
        self.bit_depth
            .map(|bit_depth| 6 * (i32::from(bit_depth) - 8))
    }

    fn bypass(&self) -> bool {
        self.transform_bypass && self.qp[0] == 0
    }

    pub(super) fn macroblock(
        &mut self,
        frames: &mut [Frame; FRAME_BUFFERS],
        slot: usize,
        refs: &RefPictures<'_>,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
    ) -> Result<(), Error> {
        let [qp_bd_offset_y, qp_bd_offset_c] = self.qp_bd_offset();
        let qp_y = (self.qp_y_prev + i32::from(macroblock.mb_qp_delta) + 52 + 2 * qp_bd_offset_y)
            % (52 + qp_bd_offset_y)
            - qp_bd_offset_y;
        self.qp_y_prev = qp_y;
        let chroma_qp = |qp_y: i32| {
            self.chroma_qp_index_offset
                .map(|qp_offset| qp_c(qp_y, qp_offset, qp_bd_offset_c))
        };
        let [qp_cb, qp_cr] = chroma_qp(qp_y);
        let filtered = match macroblock.mb_type {
            MbType::IPcm => 0,
            _ => qp_y,
        };
        let [filtered_cb, filtered_cr] = chroma_qp(filtered);
        self.macroblocks[curr_mb_addr] = Constructed {
            slice: self.slices.len() as u32,
            mb_type: macroblock.mb_type,
            mb_field_decoding_flag: macroblock.mb_field_decoding_flag,
            transform_size_8x8_flag: macroblock.transform_size_8x8_flag,
            qp: [filtered as i8, filtered_cb as i8, filtered_cr as i8],
            ..Constructed::default()
        };
        self.qp = [
            qp_y + qp_bd_offset_y,
            qp_cb + qp_bd_offset_c,
            qp_cr + qp_bd_offset_c,
        ];
        let luma_like = match self.chroma_array_type {
            3 => 0..3,
            _ => 0..1,
        };
        match macroblock.mb_type {
            MbType::IPcm => return self.pcm(&mut frames[slot], curr_mb_addr, macroblock),
            MbType::INxN if macroblock.transform_size_8x8_flag => {
                for luma8x8_blk_idx in 0..4 {
                    self.intra8x8_pred_mode(curr_mb_addr, macroblock, luma8x8_blk_idx);
                }
                for component in luma_like {
                    self.intra_8x8(&mut frames[slot], curr_mb_addr, macroblock, component)?;
                }
            }
            MbType::INxN => {
                for luma4x4_blk_idx in 0..16 {
                    self.intra4x4_pred_mode(curr_mb_addr, macroblock, luma4x4_blk_idx);
                }
                for component in luma_like {
                    self.intra_4x4(&mut frames[slot], curr_mb_addr, macroblock, component)?;
                }
            }
            MbType::I16x16 {
                intra16x16_pred_mode,
            } => {
                for component in luma_like {
                    let mode = intra16x16_pred_mode;
                    self.intra_16x16(&mut frames[slot], curr_mb_addr, macroblock, mode, component)?;
                }
            }
            MbType::Si => {
                for luma4x4_blk_idx in 0..16 {
                    self.intra4x4_pred_mode(curr_mb_addr, macroblock, luma4x4_blk_idx);
                }
                self.si_macroblock(&mut frames[slot], curr_mb_addr, macroblock)?;
                return Ok(());
            }
            _ => return self.inter(frames, slot, refs, curr_mb_addr, macroblock),
        }
        if matches!(self.chroma_array_type, 1 | 2) {
            for component in 1..3 {
                self.intra_chroma(&mut frames[slot], curr_mb_addr, macroblock, component)?;
            }
        }
        Ok(())
    }

    pub(super) fn position(&self, curr_mb_addr: usize) -> Position {
        Position {
            curr_mb_addr,
            pic_width_in_mbs: self.pic_width_in_mbs,
            mbaff_frame_flag: self.mbaff_frame_flag,
        }
    }

    pub(super) fn mb_origin_rows(&self, mb_addr: usize, component: usize) -> (usize, Rows) {
        let (mb_w, mb_h) = self.mb_size(component);
        let width = self.pic_width_in_mbs;
        if !self.mbaff_frame_flag {
            let (x, y) = (mb_addr % width * mb_w, mb_addr / width * mb_h);
            let rows = Rows::new(self.rows.first() + self.rows.step() * y, self.rows.step());
            return (x, rows);
        }
        let pair = mb_addr / 2;
        let x = (pair % width) * mb_w;
        let pair_y = (pair / width) * (2 * mb_h);
        let parity = mb_addr % 2;
        let rows = if self.macroblocks[mb_addr].mb_field_decoding_flag {
            Rows::new(pair_y + parity, 2)
        } else {
            Rows::new(pair_y + parity * mb_h, 1)
        };
        (x, rows)
    }

    pub(super) fn resolve_ref_pic(
        &self,
        mb_addr: usize,
        list: usize,
        ref_idx: i8,
    ) -> Option<Stored> {
        let idx = usize::try_from(ref_idx).ok()?;
        let mb = &self.macroblocks[mb_addr];
        let ref_list = &self.slices[mb.slice as usize - 1].ref_pic_list[list];
        if self.mbaff_frame_flag && mb.mb_field_decoding_flag {
            let frame = ref_list.get(idx / 2).copied().flatten()?;
            let bottom = (mb_addr & 1) != (idx & 1);
            Some(Stored {
                slot: frame.slot,
                fields: [!bottom, bottom],
            })
        } else {
            ref_list.get(idx).copied().flatten()
        }
    }

    fn inter_luma_origin(&self, mb_addr: usize) -> (usize, usize) {
        let width = self.pic_width_in_mbs;
        if !self.mbaff_frame_flag {
            return ((mb_addr % width) * 16, (mb_addr / width) * 16);
        }
        let pair = mb_addr / 2;
        let x = (pair % width) * 16;
        let y = if self.macroblocks[mb_addr].mb_field_decoding_flag {
            (pair / width) * 16
        } else {
            (pair / width) * 32 + (mb_addr % 2) * 16
        };
        (x, y)
    }

    fn curr_mb_poc(&self, mb_addr: usize) -> i32 {
        if self.mbaff_frame_flag && self.macroblocks[mb_addr].mb_field_decoding_flag {
            self.curr_field_poc[mb_addr % 2]
        } else {
            self.curr_poc
        }
    }

    fn is_field_mb(&self, mb_addr: usize) -> bool {
        self.field_pic_flag || self.macroblocks[mb_addr].mb_field_decoding_flag
    }

    pub(super) fn frame_plane(&self, component: usize) -> usize {
        if component == 0 {
            self.plane_id
        } else {
            component
        }
    }

    pub(super) fn mb_size(&self, component: usize) -> (usize, usize) {
        match (component, self.chroma_array_type) {
            (0, _) | (_, 3) => (16, 16),
            _ => self.mb_size_c,
        }
    }

    fn intra_sample(
        &self,
        frame: &Frame,
        curr_mb_addr: usize,
        component: usize,
        location: (i32, i32),
    ) -> Option<i32> {
        let position = self.position(curr_mb_addr);
        let mb_size = self.mb_size(component);
        let curr_type = self.macroblocks[curr_mb_addr].mb_type;
        let slice = self.macroblocks[curr_mb_addr].slice;
        let in_slice = |mb_addr: usize| self.macroblocks[mb_addr].slice == slice;
        let is_frame = |mb_addr: usize| !self.macroblocks[mb_addr].mb_field_decoding_flag;
        let max = (mb_size.0 as i32, mb_size.1 as i32);
        let loc = position.neighbouring_location(location, max, in_slice, is_frame)?;
        if self.constrained_intra_pred_flag {
            let nbr = &self.macroblocks[loc.mb_addr];
            if !nbr.mb_type.is_intra() || (nbr.mb_type == MbType::Si && curr_type != MbType::Si) {
                return None;
            }
        }
        let (x_m, rows) = self.mb_origin_rows(loc.mb_addr, component);
        Some(frame.sample(self.frame_plane(component), rows, x_m + loc.x, loc.y))
    }

    fn neighbouring(
        &self,
        frame: &Frame,
        curr_mb_addr: usize,
        component: usize,
        (x_o, y_o): (usize, usize),
        (width, height): (usize, usize),
    ) -> Neighbouring {
        let at = |x: i32, y: i32| {
            self.intra_sample(
                frame,
                curr_mb_addr,
                component,
                (x_o as i32 + x, y_o as i32 + y),
            )
        };
        let collect16 = |len: usize, f: &dyn Fn(usize) -> Option<i32>| -> Option<[i32; 16]> {
            let mut out = [0; 16];
            for (i, slot) in out.iter_mut().enumerate().take(len) {
                *slot = f(i)?;
            }
            Some(out)
        };
        let collect8 = |len: usize, f: &dyn Fn(usize) -> Option<i32>| -> Option<[i32; 8]> {
            let mut out = [0; 8];
            for (i, slot) in out.iter_mut().enumerate().take(len) {
                *slot = f(i)?;
            }
            Some(out)
        };
        Neighbouring {
            corner: at(-1, -1),
            above: collect16(width, &|i| at(i as i32, -1)),
            above_right: collect8(width, &|i| at((width + i) as i32, -1)),
            left: collect16(height, &|i| at(-1, i as i32)),
        }
    }

    fn predict_intra_chroma(
        &self,
        frame: &Frame,
        curr_mb_addr: usize,
        component: usize,
        mode: u8,
    ) -> Result<[[i32; 16]; 16], Error> {
        let (mb_w, mb_h) = self.mb_size_c;
        if mode != 0 {
            let p = self.neighbouring(frame, curr_mb_addr, component, (0, 0), (mb_w, mb_h));
            return intra_chroma(mode, &p, (mb_w, mb_h), self.bit_depth[1]);
        }
        let mut above = [0; 16];
        let mut has_above = true;
        for (i, slot) in above.iter_mut().enumerate().take(mb_w) {
            if let Some(v) = self.intra_sample(frame, curr_mb_addr, component, (i as i32, -1)) {
                *slot = v;
            } else {
                has_above = false;
                break;
            }
        }
        let left = core::array::from_fn(|chunk| {
            let y0 = 4 * chunk;
            if y0 >= mb_h {
                return None;
            }
            let mut vals = [0; 4];
            for (i, slot) in vals.iter_mut().enumerate() {
                *slot = self.intra_sample(frame, curr_mb_addr, component, (-1, (y0 + i) as i32))?;
            }
            Some(vals)
        });
        Ok(intra_chroma_dc(
            has_above.then_some(&above[..mb_w]),
            left,
            (mb_w, mb_h),
            self.bit_depth[1],
        ))
    }

    fn construct<const N: usize>(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        component: usize,
        (x_o, y_o): (usize, usize),
        pred: impl Fn(usize, usize) -> i32,
        r: &[[i32; N]; N],
    ) {
        let (x_p, rows) = self.mb_origin_rows(curr_mb_addr, component);
        let max = (1 << self.bit_depth[usize::from(component > 0)]) - 1;
        let plane = self.frame_plane(component);
        for (i, r) in r.iter().enumerate() {
            for (j, r) in r.iter().enumerate() {
                let u = (pred(j, i) + r).clamp(0, max);
                frame.set_sample(plane, rows, x_p + x_o + j, y_o + i, u);
            }
        }
    }

    fn pcm(
        &mut self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
    ) -> Result<(), Error> {
        let (x_p, rows) = self.mb_origin_rows(curr_mb_addr, 0);
        for (i, &pcm_sample_luma) in macroblock.pcm_sample_luma.iter().enumerate() {
            let (x, y) = (x_p + i % 16, i / 16);
            frame.set_sample(self.plane_id, rows, x, y, pcm_sample_luma.into());
        }
        let (mb_width_c, mb_height_c) = self.mb_size_c;
        if mb_width_c == 0 {
            return Ok(());
        }
        let (x_p, rows) = self.mb_origin_rows(curr_mb_addr, 1);
        let samples = macroblock.pcm_sample_chroma[..2 * mb_width_c * mb_height_c].iter();
        for (i, &pcm_sample_chroma) in samples.enumerate() {
            let component = 1 + i / (mb_width_c * mb_height_c);
            let i = i % (mb_width_c * mb_height_c);
            let (x, y) = (x_p + i % mb_width_c, i / mb_width_c);
            frame.set_sample(component, rows, x, y, pcm_sample_chroma.into());
        }
        Ok(())
    }

    fn intra4x4_pred_mode(
        &mut self,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        luma4x4_blk_idx: usize,
    ) {
        let position = self.position(curr_mb_addr);
        let slice = self.macroblocks[curr_mb_addr].slice;
        let in_slice = |mb_addr: usize| self.macroblocks[mb_addr].slice == slice;
        let is_frame = |mb_addr: usize| !self.macroblocks[mb_addr].mb_field_decoding_flag;
        let curr_si = self.macroblocks[curr_mb_addr].mb_type == MbType::Si;
        let mode = |neighbour| {
            let (mb_addr_n, luma4x4_blk_idx_n) =
                position.luma4x4(luma4x4_blk_idx, neighbour, in_slice, is_frame)?;
            let macroblock = &self.macroblocks[mb_addr_n];
            let blocked = (!macroblock.mb_type.is_intra()
                || (macroblock.mb_type == MbType::Si && !curr_si))
                && self.constrained_intra_pred_flag;
            (!blocked).then_some(macroblock.intra4x4_pred_mode[luma4x4_blk_idx_n])
        };
        let pred_intra4x4_pred_mode = match (mode(Neighbour::A), mode(Neighbour::B)) {
            (Some(a), Some(b)) => a.min(b),
            _ => 2,
        };
        let intra4x4_pred_mode = match macroblock.rem_intra_pred_mode[luma4x4_blk_idx] {
            None => pred_intra4x4_pred_mode,
            Some(rem) if rem < pred_intra4x4_pred_mode => rem,
            Some(rem) => rem + 1,
        };
        self.macroblocks[curr_mb_addr].intra4x4_pred_mode[luma4x4_blk_idx] = intra4x4_pred_mode;
    }

    fn intra_4x4(
        &mut self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        component: usize,
    ) -> Result<(), Error> {
        let bit_depth = self.bit_depth[usize::from(component > 0)];
        let qp = self.qp[component];
        let bypass = self.bypass();
        let field_scan = self.is_field_mb(curr_mb_addr);
        for luma4x4_blk_idx in 0..16 {
            let (x_o, y_o) = luma4x4_location(luma4x4_blk_idx);
            let at = (x_o as usize, y_o as usize);
            let mut p = self.neighbouring(frame, curr_mb_addr, component, at, (4, 4));
            // Blocks 3 and 11 are decoded before their above-right neighbours.
            if matches!(luma4x4_blk_idx, 3 | 11) {
                p.above_right = None;
            }
            let mode = self.macroblocks[curr_mb_addr].intra4x4_pred_mode[luma4x4_blk_idx];
            let pred = intra_4x4(mode, &p, bit_depth)?;
            let level4x4 = &macroblock.levels[component][luma4x4_blk_idx];
            let c = inverse_scan_4x4(level4x4, field_scan);
            let mut r = if bypass {
                c
            } else {
                residual_4x4(&c, qp, &self.level_scale_4x4[component], false)
            };
            if bypass && mode <= 1 {
                intra_residual_bypass(&mut r, 4, 4, mode == 1);
            }
            let pred = |x: usize, y: usize| pred[y][x];
            self.construct(frame, curr_mb_addr, component, at, pred, &r);
        }
        Ok(())
    }

    fn intra8x8_pred_mode(
        &mut self,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        luma8x8_blk_idx: usize,
    ) {
        let position = self.position(curr_mb_addr);
        let slice = self.macroblocks[curr_mb_addr].slice;
        let in_slice = |mb_addr: usize| self.macroblocks[mb_addr].slice == slice;
        let is_frame = |mb_addr: usize| !self.macroblocks[mb_addr].mb_field_decoding_flag;
        let mode = |neighbour| {
            let (mb_addr_n, luma4x4_blk_idx_n) =
                position.luma4x4(4 * luma8x8_blk_idx, neighbour, in_slice, is_frame)?;
            let macroblock = &self.macroblocks[mb_addr_n];
            let inter = !macroblock.mb_type.is_intra();
            (!(inter && self.constrained_intra_pred_flag))
                .then_some(macroblock.intra4x4_pred_mode[luma4x4_blk_idx_n])
        };
        let pred_mode = match (mode(Neighbour::A), mode(Neighbour::B)) {
            (Some(a), Some(b)) => a.min(b),
            _ => 2,
        };
        let intra8x8_pred_mode = match macroblock.rem_intra_pred_mode[luma8x8_blk_idx] {
            None => pred_mode,
            Some(rem) if rem < pred_mode => rem,
            Some(rem) => rem + 1,
        };
        let slot = &mut self.macroblocks[curr_mb_addr].intra4x4_pred_mode;
        slot[4 * luma8x8_blk_idx..4 * luma8x8_blk_idx + 4].fill(intra8x8_pred_mode);
    }

    fn intra_8x8(
        &mut self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        component: usize,
    ) -> Result<(), Error> {
        let bit_depth = self.bit_depth[usize::from(component > 0)];
        let qp = self.qp[component];
        let bypass = self.bypass();
        let field_scan = self.is_field_mb(curr_mb_addr);
        for luma8x8_blk_idx in 0..4 {
            let at = ((luma8x8_blk_idx % 2) * 8, (luma8x8_blk_idx / 2) * 8);
            let p = self.neighbouring(frame, curr_mb_addr, component, at, (8, 8));
            let mode = self.macroblocks[curr_mb_addr].intra4x4_pred_mode[4 * luma8x8_blk_idx];
            let pred = intra_8x8(mode, &p, bit_depth)?;
            let level8x8 = macroblock.levels[component][4 * luma8x8_blk_idx..][..4].as_flattened();
            let c = inverse_scan_8x8(level8x8, field_scan);
            let mut r = if bypass {
                c
            } else {
                residual_8x8(&c, qp, &self.level_scale_8x8[2 * component])
            };
            if bypass && mode <= 1 {
                intra_residual_bypass(&mut r, 8, 8, mode == 1);
            }
            let pred = |x: usize, y: usize| pred[y][x];
            self.construct(frame, curr_mb_addr, component, at, pred, &r);
        }
        Ok(())
    }

    fn intra_16x16(
        &mut self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        intra16x16_pred_mode: u8,
        component: usize,
    ) -> Result<(), Error> {
        let bit_depth = self.bit_depth[usize::from(component > 0)];
        let qp = self.qp[component];
        let bypass = self.bypass();
        let field_scan = self.is_field_mb(curr_mb_addr);
        let p = self.neighbouring(frame, curr_mb_addr, component, (0, 0), (16, 16));
        let pred = intra_16x16(intra16x16_pred_mode, &p, bit_depth)?;
        let c = inverse_scan_4x4(&macroblock.dc[component], field_scan);
        let dc_y = if bypass {
            c
        } else {
            intra_16x16_dc(&c, qp, &self.level_scale_4x4[component])
        };
        let mut r_mb = [[0i32; 16]; 16];
        for luma4x4_blk_idx in 0..16 {
            let (x_o, y_o) = luma4x4_location(luma4x4_blk_idx);
            let (x_o, y_o) = (x_o as usize, y_o as usize);
            let mut luma_list = macroblock.levels[component][luma4x4_blk_idx];
            luma_list[0] = dc_y[y_o / 4][x_o / 4];
            let c = inverse_scan_4x4(&luma_list, field_scan);
            let r = if bypass {
                c
            } else {
                residual_4x4(&c, qp, &self.level_scale_4x4[component], true)
            };
            for (i, row) in r.iter().enumerate() {
                r_mb[y_o + i][x_o..x_o + 4].copy_from_slice(row);
            }
        }
        if bypass && intra16x16_pred_mode <= 1 {
            intra_residual_bypass(&mut r_mb, 16, 16, intra16x16_pred_mode == 1);
        }
        let pred = |x: usize, y: usize| pred[y][x];
        self.construct(frame, curr_mb_addr, component, (0, 0), pred, &r_mb);
        Ok(())
    }

    fn intra_chroma(
        &mut self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        component: usize,
    ) -> Result<(), Error> {
        let pred = self.predict_intra_chroma(
            frame,
            curr_mb_addr,
            component,
            macroblock.intra_chroma_pred_mode,
        )?;
        self.chroma_residual(frame, curr_mb_addr, macroblock, component, &pred, false);
        Ok(())
    }

    fn chroma_residual(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        component: usize,
        pred: &[[i32; 16]; 16],
        inter: bool,
    ) {
        let qp = self.qp[component];
        let bypass = self.bypass();
        let field_scan = self.is_field_mb(curr_mb_addr);
        let level_scale = &self.level_scale_4x4[component + if inter { 3 } else { 0 }];
        let level = &macroblock.dc[component];
        let c = match self.chroma_array_type {
            1 => [[level[0], level[1]], [level[2], level[3]], [0; 2], [0; 2]],
            _ => [
                [level[0], level[2]],
                [level[1], level[5]],
                [level[3], level[6]],
                [level[4], level[7]],
            ],
        };
        let dc_c = if bypass {
            c
        } else {
            chroma_dc(&c, self.chroma_array_type, qp, level_scale)
        };
        let (mb_width_c, mb_height_c) = self.mb_size_c;
        let mut r_mb = [[0i32; 16]; 16];
        for chroma4x4_blk_idx in 0..mb_width_c / 4 * (mb_height_c / 4) {
            let (x_o, y_o) = chroma4x4_location(chroma4x4_blk_idx);
            let (x_o, y_o) = (x_o as usize, y_o as usize);
            let mut chroma_list = macroblock.levels[component][chroma4x4_blk_idx];
            chroma_list[0] = dc_c[chroma4x4_blk_idx / 2][chroma4x4_blk_idx % 2];
            let c = inverse_scan_4x4(&chroma_list, field_scan);
            let r = if bypass {
                c
            } else {
                residual_4x4(&c, qp, level_scale, true)
            };
            for (i, row) in r.iter().enumerate() {
                r_mb[y_o + i][x_o..x_o + 4].copy_from_slice(row);
            }
        }
        if bypass && !inter && matches!(macroblock.intra_chroma_pred_mode, 1 | 2) {
            intra_residual_bypass(
                &mut r_mb,
                mb_width_c,
                mb_height_c,
                macroblock.intra_chroma_pred_mode == 1,
            );
        }
        let (x_p, rows) = self.mb_origin_rows(curr_mb_addr, component);
        let max = (1 << self.bit_depth[1]) - 1;
        for i in 0..mb_height_c {
            for j in 0..mb_width_c {
                let u = (pred[i][j] + r_mb[i][j]).clamp(0, max);
                frame.set_sample(component, rows, x_p + j, i, u);
            }
        }
    }

    fn neighbour_motion(
        &self,
        curr_mb_addr: usize,
        location: (i32, i32),
        list: usize,
    ) -> NeighbourMotion {
        let position = self.position(curr_mb_addr);
        let slice = self.macroblocks[curr_mb_addr].slice;
        let in_slice = |mb_addr: usize| self.macroblocks[mb_addr].slice == slice;
        let is_frame = |mb_addr: usize| !self.macroblocks[mb_addr].mb_field_decoding_flag;
        let Some(loc) = position.neighbouring_location(location, (16, 16), in_slice, is_frame)
        else {
            return NeighbourMotion::UNAVAILABLE;
        };
        let blk = (loc.y / 4) * 4 + (loc.x / 4);
        if loc.mb_addr == curr_mb_addr && (self.decoded_4x4 & (1 << blk)) == 0 {
            return NeighbourMotion::UNAVAILABLE;
        }
        let mb = &self.macroblocks[loc.mb_addr];
        let mut ref_idx = mb.ref_idx[blk][list];
        if ref_idx < 0 {
            return NeighbourMotion {
                available: true,
                mv: [0, 0],
                ref_idx: -1,
            };
        }
        let mut mv = mb.mv[blk][list].map(i32::from);
        if self.mbaff_frame_flag {
            let curr_field = self.macroblocks[curr_mb_addr].mb_field_decoding_flag;
            let nbr_field = mb.mb_field_decoding_flag;
            match (curr_field, nbr_field) {
                (true, false) => {
                    mv[1] /= 2;
                    ref_idx *= 2;
                }
                (false, true) => {
                    mv[1] *= 2;
                    ref_idx /= 2;
                }
                _ => {}
            }
        }
        NeighbourMotion {
            available: true,
            mv,
            ref_idx,
        }
    }

    fn neighbours_abc(
        &self,
        curr_mb_addr: usize,
        (x_o, y_o): (i32, i32),
        pred_part_width: i32,
        list: usize,
    ) -> NeighboursAbc {
        let a = self.neighbour_motion(curr_mb_addr, (x_o - 1, y_o), list);
        let b = self.neighbour_motion(curr_mb_addr, (x_o, y_o - 1), list);
        let mut c = self.neighbour_motion(curr_mb_addr, (x_o + pred_part_width, y_o - 1), list);
        if !c.available {
            c = self.neighbour_motion(curr_mb_addr, (x_o - 1, y_o - 1), list);
        }
        NeighboursAbc { a, b, c }
    }

    fn colocated_block(
        &self,
        refs: &RefPictures<'_>,
        curr_mb_addr: usize,
        mb_part_idx: usize,
        sub_mb_part_idx: usize,
    ) -> Result<ColocatedBlock, Error> {
        let slice_idx = self.macroblocks[curr_mb_addr].slice as usize - 1;
        let first_ref_l1 = self.slices[slice_idx].ref_pic_list[1]
            .first()
            .copied()
            .flatten()
            .ok_or(Error::Invalid(
                "8.4.1.2.1: RefPicList1[ 0 ] is no reference picture",
            ))?;
        let curr_field_mb = self.macroblocks[curr_mb_addr].mb_field_decoding_flag;
        let buf1 = &refs.buffers[first_ref_l1.slot];
        let top_diff = (i64::from(buf1.fields[0].order_cnt) - i64::from(self.curr_poc)).abs();
        let bot_diff = (i64::from(buf1.fields[1].order_cnt) - i64::from(self.curr_poc)).abs();
        let nearer_field = usize::from(top_diff >= bot_diff);
        let (col_is_frame, col_field) = match (self.field_pic_flag, buf1.frame) {
            (true, true) => (true, 0),
            (true, false) => (false, usize::from(first_ref_l1.fields[1])),
            (false, true) => (true, 0),
            (false, false) if !curr_field_mb => (false, nearer_field),
            (false, false) => (false, curr_mb_addr & 1),
        };
        let col_slot = &refs.colocated[first_ref_l1.slot];
        let col_mbs = &col_slot.fields[col_field];
        let luma4x4_blk_idx = if self.direct_8x8_inference_flag {
            5 * mb_part_idx
        } else {
            4 * mb_part_idx + sub_mb_part_idx
        };
        let (x_col, y_col) = luma4x4_location(luma4x4_blk_idx);
        let (x_col, y_col) = (x_col as usize, y_col as usize);
        let loc = self.colocated_location(
            curr_mb_addr,
            y_col,
            (col_is_frame, col_slot.mbaff),
            col_mbs,
            nearer_field,
        );
        let blk_col = (loc.y / 4) * 4 + (x_col / 4);
        let col = col_mbs
            .get(loc.mb_addr)
            .map_or(ColBlock::INTRA, |mb| mb.blocks[blk_col]);
        let ref_l1_0 = self
            .resolve_ref_pic(curr_mb_addr, 1, 0)
            .unwrap_or(first_ref_l1);
        Ok(ColocatedBlock {
            block: col,
            scale: loc.scale,
            first_ref_l1: ref_l1_0,
        })
    }

    fn colocated_location(
        &self,
        curr_mb_addr: usize,
        y_col: usize,
        (col_is_frame, col_mbaff): (bool, bool),
        col_mbs: &[ColMb],
        nearer_field: usize,
    ) -> ColocatedLocation {
        let width = self.pic_width_in_mbs;
        let curr_field_mb = self.macroblocks[curr_mb_addr].mb_field_decoding_flag;
        let col_afrm = col_is_frame && col_mbaff;
        match (
            self.field_pic_flag,
            self.mbaff_frame_flag,
            col_is_frame,
            col_afrm,
        ) {
            (true, _, false, _) => ColocatedLocation {
                mb_addr: curr_mb_addr,
                y: y_col,
                scale: VertMvScale::OneToOne,
            },
            (true, _, true, false) => ColocatedLocation {
                mb_addr: 2 * width * (curr_mb_addr / width)
                    + (curr_mb_addr % width)
                    + width * (y_col / 8),
                y: (2 * y_col) % 16,
                scale: VertMvScale::FrmToFld,
            },
            (true, _, true, true) if col_mbs.get(2 * curr_mb_addr).is_some_and(|m| m.field) => {
                ColocatedLocation {
                    mb_addr: 2 * curr_mb_addr + usize::from(self.bottom_field_flag == Some(true)),
                    y: y_col,
                    scale: VertMvScale::OneToOne,
                }
            }
            (true, _, true, true) => ColocatedLocation {
                mb_addr: 2 * curr_mb_addr + (y_col / 8),
                y: (2 * y_col) % 16,
                scale: VertMvScale::FrmToFld,
            },
            (false, false, true, _) => ColocatedLocation {
                mb_addr: curr_mb_addr,
                y: y_col,
                scale: VertMvScale::OneToOne,
            },
            (false, false, false, _) => ColocatedLocation {
                mb_addr: width * (curr_mb_addr / (2 * width)) + (curr_mb_addr % width),
                y: 8 * ((curr_mb_addr / width) % 2) + 4 * (y_col / 8),
                scale: VertMvScale::FldToFrm,
            },
            (false, true, false, _) if curr_field_mb => ColocatedLocation {
                mb_addr: curr_mb_addr / 2,
                y: y_col,
                scale: VertMvScale::OneToOne,
            },
            (false, true, false, _) => ColocatedLocation {
                mb_addr: curr_mb_addr / 2,
                y: 8 * (curr_mb_addr % 2) + 4 * (y_col / 8),
                scale: VertMvScale::FldToFrm,
            },
            (false, true, true, _) => {
                let col_field_mb = col_mbs.get(curr_mb_addr).is_some_and(|m| m.field);
                match (curr_field_mb, col_field_mb) {
                    (false, false) | (true, true) => ColocatedLocation {
                        mb_addr: curr_mb_addr,
                        y: y_col,
                        scale: VertMvScale::OneToOne,
                    },
                    (false, true) => ColocatedLocation {
                        mb_addr: 2 * (curr_mb_addr / 2) + nearer_field,
                        y: 8 * (curr_mb_addr % 2) + 4 * (y_col / 8),
                        scale: VertMvScale::FldToFrm,
                    },
                    (true, false) => ColocatedLocation {
                        mb_addr: 2 * (curr_mb_addr / 2) + (y_col / 8),
                        y: (2 * y_col) % 16,
                        scale: VertMvScale::FrmToFld,
                    },
                }
            }
        }
    }

    fn spatial_direct(
        &self,
        refs: &RefPictures<'_>,
        curr_mb_addr: usize,
        col: ColBlock,
        first_ref_l1: Stored,
    ) -> ([i8; 2], [[i32; 2]; 2]) {
        let nb = [0, 1].map(|list| self.neighbours_abc(curr_mb_addr, (0, 0), 16, list));
        let mut ref_idx =
            nb.map(|n| min_positive(n.a.ref_idx, min_positive(n.b.ref_idx, n.c.ref_idx)));
        let direct_zero = ref_idx[0] < 0 && ref_idx[1] < 0;
        if direct_zero {
            ref_idx = [0, 0];
        }
        let col_zero = has_marking(refs.buffers, first_ref_l1, Marking::ShortTerm)
            && col.ref_idx == 0
            && (-1..=1).contains(&col.mv[0])
            && (-1..=1).contains(&col.mv[1]);
        let mut mv = [[0i32; 2]; 2];
        for list in 0..2 {
            if direct_zero || ref_idx[list] < 0 || (ref_idx[list] == 0 && col_zero) {
                continue;
            }
            let n = nb[list];
            mv[list] = median_mv_pred(n.a, n.b, n.c, ref_idx[list]);
        }
        (ref_idx, mv)
    }

    fn temporal_direct(
        &self,
        refs: &RefPictures<'_>,
        curr_mb_addr: usize,
        col: ColBlock,
        scale: VertMvScale,
        pic1: Stored,
    ) -> Result<([i8; 2], [[i32; 2]; 2]), Error> {
        let slice_idx = self.macroblocks[curr_mb_addr].slice as usize - 1;
        let list0 = &self.slices[slice_idx].ref_pic_list[0];
        let afrm_field =
            self.mbaff_frame_flag && self.macroblocks[curr_mb_addr].mb_field_decoding_flag;
        let ref_idx_l0 = if col.ref_idx < 0 {
            0i8
        } else {
            let ref_pic_col = col.ref_pic().ok_or(Error::Invalid(
                "8.4.1.2.3: co-located reference picture is absent",
            ))?;
            let frame_of = Stored {
                slot: ref_pic_col.slot,
                fields: [true, true],
            };
            let find = |target: Stored| {
                list0
                    .iter()
                    .position(|&entry| entry == Some(target))
                    .ok_or(Error::Invalid(
                        "8.4.1.2.3: RefPicList0 does not contain the co-located reference picture",
                    ))
            };
            match (scale, afrm_field) {
                (VertMvScale::OneToOne, true) => {
                    let frm = find(frame_of)?;
                    let opp_parity = usize::from(ref_pic_col.fields[1] != (curr_mb_addr % 2 == 1));
                    ((frm << 1) + opp_parity) as i8
                }
                (VertMvScale::OneToOne, false) => find(ref_pic_col)? as i8,
                (VertMvScale::FrmToFld, true) => (find(ref_pic_col)? << 1) as i8,
                (VertMvScale::FrmToFld, false) => {
                    let bottom = self.bottom_field_flag.unwrap_or(false);
                    find(Stored {
                        slot: ref_pic_col.slot,
                        fields: [!bottom, bottom],
                    })? as i8
                }
                (VertMvScale::FldToFrm, _) => find(frame_of)? as i8,
            }
        };
        let pic0 = self
            .resolve_ref_pic(curr_mb_addr, 0, ref_idx_l0)
            .ok_or(Error::Invalid(
                "8.4.1.2.3: RefPicList0[ refIdxL0 ] is no reference picture",
            ))?;
        let mut mv_col = col.mv.map(i32::from);
        match scale {
            VertMvScale::FrmToFld => mv_col[1] /= 2,
            VertMvScale::FldToFrm => mv_col[1] *= 2,
            VertMvScale::OneToOne => {}
        }
        let curr_poc = self.curr_mb_poc(curr_mb_addr);
        let poc0 = pic_order_cnt(refs.buffers, pic0);
        let poc1 = pic_order_cnt(refs.buffers, pic1);
        let pic0_long_term = has_marking(refs.buffers, pic0, Marking::LongTerm);
        let mv = temporal_direct_mvs(mv_col, curr_poc, poc0, poc1, pic0_long_term);
        Ok(([ref_idx_l0, 0], mv))
    }

    fn partition_motion(
        &self,
        refs: &RefPictures<'_>,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        part: Partition,
    ) -> Result<([i8; 2], [[i32; 2]; 2]), Error> {
        if macroblock.mb_type == MbType::PSkip {
            let nb = self.neighbours_abc(curr_mb_addr, (0, 0), 16, 0);
            let mv_l0 = if !nb.a.available
                || !nb.b.available
                || (nb.a.ref_idx == 0 && nb.a.mv == [0, 0])
                || (nb.b.ref_idx == 0 && nb.b.mv == [0, 0])
            {
                [0, 0]
            } else {
                median_mv_pred(nb.a, nb.b, nb.c, 0)
            };
            return Ok(([0, -1], [mv_l0, [0, 0]]));
        }
        let Some(pred_mode) = part.mode else {
            let col =
                self.colocated_block(refs, curr_mb_addr, part.mb_part_idx, part.sub_mb_part_idx)?;
            if self.direct_spatial_mv_pred_flag {
                return Ok(self.spatial_direct(refs, curr_mb_addr, col.block, col.first_ref_l1));
            }
            return self.temporal_direct(
                refs,
                curr_mb_addr,
                col.block,
                col.scale,
                col.first_ref_l1,
            );
        };
        let mut ref_idx = [-1i8; 2];
        let mut mv = [[0i32; 2]; 2];
        let (x_o, y_o) = part.origin;
        for list in 0..2 {
            if !pred_mode.uses(list) {
                continue;
            }
            ref_idx[list] = macroblock.ref_idx[list][part.mb_part_idx] as i8;
            let nb = self.neighbours_abc(
                curr_mb_addr,
                (x_o as i32, y_o as i32),
                part.size.0 as i32,
                list,
            );
            let mvp = luma_mv_pred(
                macroblock.mb_type,
                part.mb_part_idx,
                nb.a,
                nb.b,
                nb.c,
                ref_idx[list],
            );
            let mvd = macroblock.mvd[list][part.mb_part_idx][part.sub_mb_part_idx];
            mv[list] = [mvp[0] + i32::from(mvd[0]), mvp[1] + i32::from(mvd[1])];
        }
        Ok((ref_idx, mv))
    }

    fn prediction_weights(
        &self,
        refs: &RefPictures<'_>,
        curr_mb_addr: usize,
        slice_type: SliceType,
        component: usize,
        ref_idx: [i8; 2],
        ref_pic: [Option<Stored>; 2],
    ) -> Result<Option<PredWeights>, Error> {
        let bit_depth = self.bit_depth[usize::from(component > 0)];
        let pred_flag = [ref_idx[0] >= 0, ref_idx[1] >= 0];
        let explicit = match slice_type {
            SliceType::P | SliceType::Sp => self.weighted_pred_flag,
            SliceType::B if self.weighted_bipred_idc == 1 => true,
            SliceType::B if self.weighted_bipred_idc == 2 && pred_flag == [true, true] => {
                let (Some(pic0), Some(pic1)) = (ref_pic[0], ref_pic[1]) else {
                    return Ok(None);
                };
                let poc0 = pic_order_cnt(refs.buffers, pic0);
                let poc1 = pic_order_cnt(refs.buffers, pic1);
                let long_term = has_marking(refs.buffers, pic0, Marking::LongTerm)
                    || has_marking(refs.buffers, pic1, Marking::LongTerm);
                return Ok(Some(PredWeights::implicit(
                    self.curr_mb_poc(curr_mb_addr),
                    poc0,
                    poc1,
                    long_term,
                )));
            }
            _ => false,
        };
        if !explicit {
            return Ok(None);
        }
        let Some(table) = &self.pred_weight_table else {
            return Ok(None);
        };
        let wp_ref_idx =
            if self.mbaff_frame_flag && self.macroblocks[curr_mb_addr].mb_field_decoding_flag {
                ref_idx.map(|r| if r >= 0 { r >> 1 } else { -1 })
            } else {
                ref_idx
            };
        let w = PredWeights::explicit(table, component, wp_ref_idx, bit_depth);
        if pred_flag == [true, true] {
            let max_sum = if w.log_wd == 7 { 127 } else { 128 };
            if !(-128..=max_sum).contains(&(w.w[0] + w.w[1])) {
                return Err(Error::Invalid(
                    "8.4.3: w0C + w1C is outside -128 to 128 (or 127 when logWDC is 7)",
                ));
            }
        }
        Ok(Some(w))
    }

    fn write_weighted(
        part_pred: &[[[i32; 16]; 16]; 2],
        dst: &mut [[i32; 16]; 16],
        ((x_o, y_o), (width, height)): ((usize, usize), (usize, usize)),
        pred_flag: [bool; 2],
        weights: Option<PredWeights>,
        bit_depth: u8,
    ) {
        for y in 0..height {
            for x in 0..width {
                let (p0, p1) = (part_pred[0][y][x], part_pred[1][y][x]);
                dst[y_o + y][x_o + x] = match weights {
                    Some(w) => w.apply(pred_flag, p0, p1, bit_depth),
                    None => default_weight(pred_flag, p0, p1),
                };
            }
        }
    }

    fn inter_partition(
        &mut self,
        frames: &[Frame; FRAME_BUFFERS],
        refs: &RefPictures<'_>,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        part: Partition,
        pred: &mut [[[i32; 16]; 16]; 3],
    ) -> Result<(), Error> {
        let (x_mb, y_mb) = self.inter_luma_origin(curr_mb_addr);
        let (x_o, y_o) = part.origin;
        let (part_w, part_h) = part.size;
        let (ref_idx, mv) = self.partition_motion(refs, curr_mb_addr, macroblock, part)?;
        let pred_flag = [ref_idx[0] >= 0, ref_idx[1] >= 0];
        let mut mv_i16 = [[0i16; 2]; 2];
        for list in 0..2 {
            if !pred_flag[list] {
                continue;
            }
            mv_i16[list] = [
                i16::try_from(mv[list][0]).map_err(|_| {
                    Error::Invalid("A.3.1: motion vector is outside -8192 to 8191.75")
                })?,
                i16::try_from(mv[list][1]).map_err(|_| {
                    Error::Invalid("A.3.1: motion vector is outside -8192 to 8191.75")
                })?,
            ];
        }
        let mb = &mut self.macroblocks[curr_mb_addr];
        for by in y_o / 4..(y_o + part_h) / 4 {
            for bx in x_o / 4..(x_o + part_w) / 4 {
                let blk = by * 4 + bx;
                mb.ref_idx[blk] = ref_idx;
                mb.mv[blk] = mv_i16;
                self.decoded_4x4 |= 1 << blk;
            }
        }
        let slice_idx = self.macroblocks[curr_mb_addr].slice as usize - 1;
        let slice_type = self.slices[slice_idx].slice_type;
        let mut ref_pic = [None; 2];
        for (list, slot_pic) in ref_pic.iter_mut().enumerate() {
            if !pred_flag[list] {
                continue;
            }
            *slot_pic = Some(
                self.resolve_ref_pic(curr_mb_addr, list, ref_idx[list])
                    .ok_or(Error::Invalid(
                        "8.4.2.1: reference index names no reference picture",
                    ))?,
            );
        }

        let (x_al, y_al) = (x_mb + x_o, y_mb + y_o);
        let mut part_pred = [[[0i32; 16]; 16]; 2];
        for (list, pic) in ref_pic.iter().enumerate() {
            let Some(pic) = *pic else {
                continue;
            };
            let plane = frames[pic.slot].picture_plane(self.plane_id, Rows::of_fields(pic.fields));
            let m = mv[list];
            interpolate_luma(
                plane,
                (x_al as i32 + (m[0] >> 2), y_al as i32 + (m[1] >> 2)),
                (m[0] & 3, m[1] & 3),
                part.size,
                self.bit_depth[0],
                &mut part_pred[list],
            );
        }
        let weights_l =
            self.prediction_weights(refs, curr_mb_addr, slice_type, 0, ref_idx, ref_pic)?;
        Self::write_weighted(
            &part_pred,
            &mut pred[0],
            (part.origin, part.size),
            pred_flag,
            weights_l,
            self.bit_depth[0],
        );
        if self.chroma_array_type == 0 {
            return Ok(());
        }

        let (sub_w, sub_h) = self.sub_c;
        let size_c = (part_w / sub_w, part_h / sub_h);
        let origin_c = (x_o / sub_w, y_o / sub_h);
        let curr_field = if self.mbaff_frame_flag {
            self.macroblocks[curr_mb_addr]
                .mb_field_decoding_flag
                .then_some(curr_mb_addr % 2 == 1)
        } else {
            self.bottom_field_flag
        };
        for (component, dst) in pred.iter_mut().enumerate().skip(1) {
            self.interpolate_chroma_lists(
                frames,
                (component, curr_field),
                ((x_al, y_al), size_c),
                ref_pic,
                mv,
                &mut part_pred,
            );
            let weights_c = self.prediction_weights(
                refs,
                curr_mb_addr,
                slice_type,
                component,
                ref_idx,
                ref_pic,
            )?;
            Self::write_weighted(
                &part_pred,
                dst,
                (origin_c, size_c),
                pred_flag,
                weights_c,
                self.bit_depth[1],
            );
        }
        Ok(())
    }

    fn interpolate_chroma_lists(
        &self,
        frames: &[Frame; FRAME_BUFFERS],
        (component, curr_field): (usize, Option<bool>),
        ((x_al, y_al), size_c): ((usize, usize), (usize, usize)),
        ref_pic: [Option<Stored>; 2],
        mv: [[i32; 2]; 2],
        out: &mut [[[i32; 16]; 16]; 2],
    ) {
        for (list, pic) in ref_pic.iter().enumerate() {
            let Some(pic) = *pic else {
                continue;
            };
            let mv_c = chroma_mv(mv[list], self.chroma_array_type, curr_field, pic.fields);
            let (int_c, frac_c) = match self.chroma_array_type {
                1 => (
                    (
                        (x_al / 2) as i32 + (mv_c[0] >> 3),
                        (y_al / 2) as i32 + (mv_c[1] >> 3),
                    ),
                    (mv_c[0] & 7, mv_c[1] & 7),
                ),
                2 => (
                    (
                        (x_al / 2) as i32 + (mv_c[0] >> 3),
                        y_al as i32 + (mv_c[1] >> 2),
                    ),
                    (mv_c[0] & 7, (mv_c[1] & 3) << 1),
                ),
                _ => (
                    (x_al as i32 + (mv_c[0] >> 2), y_al as i32 + (mv_c[1] >> 2)),
                    (mv_c[0] & 3, mv_c[1] & 3),
                ),
            };
            let plane = frames[pic.slot].picture_plane(component, Rows::of_fields(pic.fields));
            if self.chroma_array_type == 3 {
                interpolate_luma(
                    plane,
                    int_c,
                    frac_c,
                    size_c,
                    self.bit_depth[1],
                    &mut out[list],
                );
            } else {
                interpolate_chroma(plane, int_c, frac_c, size_c, &mut out[list]);
            }
        }
    }

    fn inter_direct_quadrant(
        &mut self,
        frames: &[Frame; FRAME_BUFFERS],
        refs: &RefPictures<'_>,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        mb_part_idx: usize,
        pred: &mut [[[i32; 16]; 16]; 3],
    ) -> Result<(), Error> {
        let (x_p, y_p) = ((mb_part_idx % 2) * 8, (mb_part_idx / 2) * 8);
        for sub_mb_part_idx in 0..4 {
            let part = Partition {
                mb_part_idx,
                sub_mb_part_idx,
                origin: (
                    x_p + (sub_mb_part_idx % 2) * 4,
                    y_p + (sub_mb_part_idx / 2) * 4,
                ),
                size: (4, 4),
                mode: None,
            };
            self.inter_partition(frames, refs, curr_mb_addr, macroblock, part, pred)?;
        }
        Ok(())
    }

    fn inter_sub_mbs(
        &mut self,
        frames: &[Frame; FRAME_BUFFERS],
        refs: &RefPictures<'_>,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        pred: &mut [[[i32; 16]; 16]; 3],
    ) -> Result<(), Error> {
        for mb_part_idx in 0..4 {
            let sub = macroblock.sub_mb_type[mb_part_idx];
            if sub.pred_mode.is_none() {
                self.inter_direct_quadrant(
                    frames,
                    refs,
                    curr_mb_addr,
                    macroblock,
                    mb_part_idx,
                    pred,
                )?;
                continue;
            }
            let (x_p, y_p) = ((mb_part_idx % 2) * 8, (mb_part_idx / 2) * 8);
            let (w, h) = (usize::from(sub.width), usize::from(sub.height));
            let cols = 8 / w;
            for sub_mb_part_idx in 0..usize::from(sub.num_sub_mb_part) {
                let part = Partition {
                    mb_part_idx,
                    sub_mb_part_idx,
                    origin: (
                        x_p + (sub_mb_part_idx % cols) * w,
                        y_p + (sub_mb_part_idx / cols) * h,
                    ),
                    size: (w, h),
                    mode: sub.pred_mode,
                };
                self.inter_partition(frames, refs, curr_mb_addr, macroblock, part, pred)?;
            }
        }
        Ok(())
    }

    fn inter(
        &mut self,
        frames: &mut [Frame; FRAME_BUFFERS],
        slot: usize,
        refs: &RefPictures<'_>,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
    ) -> Result<(), Error> {
        let slice_type = self.slices[self.macroblocks[curr_mb_addr].slice as usize - 1].slice_type;
        self.decoded_4x4 = 0;
        let mut pred = [[[0i32; 16]; 16]; 3];
        match macroblock.mb_type {
            MbType::PSkip => {
                let part = Partition {
                    mb_part_idx: 0,
                    sub_mb_part_idx: 0,
                    origin: (0, 0),
                    size: (16, 16),
                    mode: Some(PredMode::L0),
                };
                self.inter_partition(frames, refs, curr_mb_addr, macroblock, part, &mut pred)?;
            }
            MbType::BSkip | MbType::BDirect16x16 => {
                for mb_part_idx in 0..4 {
                    self.inter_direct_quadrant(
                        frames,
                        refs,
                        curr_mb_addr,
                        macroblock,
                        mb_part_idx,
                        &mut pred,
                    )?;
                }
            }
            MbType::Inter {
                width,
                height,
                pred_mode,
            } => {
                let (w, h) = (usize::from(width), usize::from(height));
                let cols = 16 / w;
                for (mb_part_idx, mode) in pred_mode.into_iter().enumerate().take(256 / (w * h)) {
                    let part = Partition {
                        mb_part_idx,
                        sub_mb_part_idx: 0,
                        origin: ((mb_part_idx % cols) * w, (mb_part_idx / cols) * h),
                        size: (w, h),
                        mode: Some(mode),
                    };
                    self.inter_partition(frames, refs, curr_mb_addr, macroblock, part, &mut pred)?;
                }
            }
            MbType::Inter8x8 | MbType::P8x8ref0 => {
                self.inter_sub_mbs(frames, refs, curr_mb_addr, macroblock, &mut pred)?;
            }
            _ => unreachable!(),
        }

        let frame = &mut frames[slot];
        if slice_type == SliceType::Sp {
            self.sp_inter_reconstruct(frame, curr_mb_addr, macroblock, &pred);
            return Ok(());
        }

        self.macroblocks[curr_mb_addr].non_zero_luma =
            self.inter_luma_residual(frame, curr_mb_addr, macroblock, &pred);
        if matches!(self.chroma_array_type, 1 | 2) {
            for (component, pred_plane) in pred.iter().enumerate().skip(1) {
                self.chroma_residual(frame, curr_mb_addr, macroblock, component, pred_plane, true);
            }
        }
        Ok(())
    }

    fn si_macroblock(
        &mut self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
    ) -> Result<(), Error> {
        let bit_depth = self.bit_depth[0];
        let field_scan = self.is_field_mb(curr_mb_addr);
        let zero = |_: usize, _: usize| 0;
        for blk in 0..16 {
            let (x_o, y_o) = luma4x4_location(blk);
            let at = (x_o as usize, y_o as usize);
            let mut p = self.neighbouring(frame, curr_mb_addr, 0, at, (4, 4));
            if matches!(blk, 3 | 11) {
                p.above_right = None;
            }
            let mode = self.macroblocks[curr_mb_addr].intra4x4_pred_mode[blk];
            let pred = intra_4x4(mode, &p, bit_depth)?;
            let cr = inverse_scan_4x4(&macroblock.levels[0][blk], field_scan);
            let r = sp_luma_4x4(
                &pred,
                &cr,
                (self.qp[0], self.qs[0]),
                &self.level_scale_4x4[0],
                true,
            );
            self.construct(frame, curr_mb_addr, 0, at, zero, &r);
        }
        if matches!(self.chroma_array_type, 1 | 2) {
            for component in 1..3 {
                let pred = self.predict_intra_chroma(
                    frame,
                    curr_mb_addr,
                    component,
                    macroblock.intra_chroma_pred_mode,
                )?;
                self.sp_chroma_reconstruct(frame, curr_mb_addr, macroblock, component, &pred, true);
            }
        }
        Ok(())
    }

    fn sp_inter_reconstruct(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        pred: &[[[i32; 16]; 16]; 3],
    ) {
        let switching = self.sp_for_switch_flag;
        let field_scan = self.is_field_mb(curr_mb_addr);
        let zero = |_: usize, _: usize| 0;
        for blk in 0..16 {
            let (x_o, y_o) = luma4x4_location(blk);
            let (x_o, y_o) = (x_o as usize, y_o as usize);
            let p = core::array::from_fn(|i| core::array::from_fn(|j| pred[0][y_o + i][x_o + j]));
            let cr = inverse_scan_4x4(&macroblock.levels[0][blk], field_scan);
            let r = sp_luma_4x4(
                &p,
                &cr,
                (self.qp[0], self.qs[0]),
                &self.level_scale_4x4[3],
                switching,
            );
            self.construct(frame, curr_mb_addr, 0, (x_o, y_o), zero, &r);
        }
        if self.chroma_array_type == 1 {
            for (component, pred_plane) in pred.iter().enumerate().skip(1) {
                self.sp_chroma_reconstruct(
                    frame,
                    curr_mb_addr,
                    macroblock,
                    component,
                    pred_plane,
                    switching,
                );
            }
        }
    }

    fn sp_chroma_reconstruct(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        component: usize,
        pred: &[[i32; 16]; 16],
        switching: bool,
    ) {
        let preds = core::array::from_fn(|blk| {
            let (x_o, y_o) = chroma4x4_location(blk);
            let (x_o, y_o) = (x_o as usize, y_o as usize);
            core::array::from_fn(|i| core::array::from_fn(|j| pred[y_o + i][x_o + j]))
        });
        let dc_level: [i32; 4] = core::array::from_fn(|k| macroblock.dc[component][k]);
        let field_scan = self.is_field_mb(curr_mb_addr);
        let ac_cr = core::array::from_fn(|blk| {
            let mut list = macroblock.levels[component][blk];
            list[0] = 0;
            inverse_scan_4x4(&list, field_scan)
        });
        let blocks = sp_chroma_blocks(
            &preds,
            &dc_level,
            &ac_cr,
            (self.qp[component], self.qs[component]),
            &self.level_scale_4x4[component],
            switching,
        );
        let zero = |_: usize, _: usize| 0;
        for (blk, r) in blocks.iter().enumerate() {
            let (x_o, y_o) = chroma4x4_location(blk);
            self.construct(
                frame,
                curr_mb_addr,
                component,
                (x_o as usize, y_o as usize),
                zero,
                r,
            );
        }
    }

    fn inter_luma_residual(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        pred: &[[[i32; 16]; 16]; 3],
    ) -> u16 {
        if macroblock.transform_size_8x8_flag {
            return self.inter_luma_8x8(frame, curr_mb_addr, macroblock, pred);
        }
        let luma_like = if self.chroma_array_type == 3 { 3 } else { 1 };
        let bypass = self.bypass();
        let field_scan = self.is_field_mb(curr_mb_addr);
        let mut non_zero_luma = 0u16;
        for (component, pred_plane) in pred.iter().enumerate().take(luma_like) {
            let qp = self.qp[component];
            let scale = &self.level_scale_4x4[component + 3];
            for luma4x4_blk_idx in 0..16 {
                let (x_o, y_o) = luma4x4_location(luma4x4_blk_idx);
                let (x_o, y_o) = (x_o as usize, y_o as usize);
                let level4x4 = &macroblock.levels[component][luma4x4_blk_idx];
                let r = if level4x4.iter().any(|&l| l != 0) {
                    if component == 0 {
                        non_zero_luma |= 1 << ((y_o / 4) * 4 + (x_o / 4));
                    }
                    let c = inverse_scan_4x4(level4x4, field_scan);
                    if bypass {
                        c
                    } else {
                        residual_4x4(&c, qp, scale, false)
                    }
                } else {
                    [[0; 4]; 4]
                };
                let pred = |x: usize, y: usize| pred_plane[y_o + y][x_o + x];
                self.construct(frame, curr_mb_addr, component, (x_o, y_o), pred, &r);
            }
        }
        non_zero_luma
    }

    fn inter_luma_8x8(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        pred: &[[[i32; 16]; 16]; 3],
    ) -> u16 {
        let luma_like = if self.chroma_array_type == 3 { 3 } else { 1 };
        let bypass = self.bypass();
        let field_scan = self.is_field_mb(curr_mb_addr);
        let masks = [0x0033u16, 0x00cc, 0x3300, 0xcc00];
        let mut non_zero_luma = 0u16;
        for (component, pred_plane) in pred.iter().enumerate().take(luma_like) {
            let qp = self.qp[component];
            let scale = &self.level_scale_8x8[2 * component + 1];
            for (i8x8, &mask) in masks.iter().enumerate() {
                let (x_o, y_o) = ((i8x8 % 2) * 8, (i8x8 / 2) * 8);
                let level8x8 = macroblock.levels[component][4 * i8x8..][..4].as_flattened();
                let r = if level8x8.iter().any(|&l| l != 0) {
                    if component == 0 {
                        non_zero_luma |= mask;
                    }
                    let c = inverse_scan_8x8(level8x8, field_scan);
                    if bypass {
                        c
                    } else {
                        residual_8x8(&c, qp, scale)
                    }
                } else {
                    [[0; 8]; 8]
                };
                let pred = |x: usize, y: usize| pred_plane[y_o + y][x_o + x];
                self.construct(frame, curr_mb_addr, component, (x_o, y_o), pred, &r);
            }
        }
        non_zero_luma
    }
}

fn intra_residual_bypass<const N: usize>(
    r: &mut [[i32; N]; N],
    width: usize,
    height: usize,
    hor_pred: bool,
) {
    if hor_pred {
        for row in &mut r[..height] {
            for j in 1..width {
                row[j] += row[j - 1];
            }
        }
    } else {
        for i in 1..height {
            let (above, curr) = r.split_at_mut(i);
            for (dst, &src) in curr[0][..width].iter_mut().zip(&above[i - 1][..width]) {
                *dst += src;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Partition {
    mb_part_idx: usize,
    sub_mb_part_idx: usize,
    origin: (usize, usize),
    size: (usize, usize),
    mode: Option<PredMode>,
}
