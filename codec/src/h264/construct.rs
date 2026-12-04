use alloc::vec::Vec;

use super::super::Error;
use super::dpb::{FRAME_BUFFERS, Stored};
use super::frame::{Frame, Rows};
use super::inter::{
    NeighbourMotion, PredWeights, chroma_mv, default_weight, interpolate_chroma, interpolate_luma,
    luma_mv_pred, median_mv_pred,
};
use super::intra::{Neighbouring, intra_4x4, intra_16x16, intra_chroma};
use super::macroblock::{Macroblock, MbType};
use super::neighbours::{Neighbour, Position, chroma4x4_location, luma4x4_location};
use super::pictures::Slice;
use super::pps::PicParameterSet;
use super::slice::{PredWeightTable, SliceHeader, SliceType};
use super::sps::SeqParameterSet;
use super::transform::{
    LevelScale4x4, chroma_dc, intra_16x16_dc, inverse_scan_4x4, level_scale_4x4, qp_c, residual_4x4,
};

#[derive(Clone, Copy)]
pub(super) struct Constructed {
    pub slice: u32,
    pub mb_type: MbType,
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
    bottom_field_flag: Option<bool>,
    pub chroma_array_type: u8,
    pub sub_c: (usize, usize),
    pub mb_size_c: (usize, usize),
    pub bit_depth: [u8; 2],
    pub macroblocks: Vec<Constructed>,
    pub slices: Vec<SliceOf>,
    weighted_pred_flag: bool,
    pred_weight_table: Option<PredWeightTable>,
    constrained_intra_pred_flag: bool,
    transform_bypass: bool,
    chroma_qp_index_offset: [i32; 2],
    qp_y_prev: i32,
    qp: [i32; 3],
    level_scale_4x4: LevelScale4x4,
    decoded_4x4: u16,
}

impl Construction {
    pub(super) fn begin_picture(&mut self, header: &SliceHeader, sps: &SeqParameterSet) {
        let pic_height_in_mbs =
            sps.frame_height_in_mbs() / (1 + u32::from(header.field_pic_flag()));
        self.pic_width_in_mbs = sps.pic_width_in_mbs() as usize;
        self.rows = Rows::of(header.bottom_field_flag);
        self.field_pic_flag = header.field_pic_flag();
        self.bottom_field_flag = header.bottom_field_flag;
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

    pub(super) fn begin_slice(
        &mut self,
        slice: &Slice,
        pps: &PicParameterSet,
        sps: &SeqParameterSet,
    ) -> Result<(), Error> {
        let header = &slice.header;
        if sps.separate_colour_plane_flag {
            return Err(Error::Refused("7.4.2.1.1: colour planes coded apart"));
        }
        if sps.seq_scaling_matrix.is_some() || pps.pic_scaling_matrix.is_some() {
            return Err(Error::Refused("7.4.2.1.1: scaling lists"));
        }
        self.level_scale_4x4 = level_scale_4x4(&[[16; 4]; 4]);
        self.slices.push(SliceOf {
            slice_type: header.slice_type(),
            disable_deblocking_filter_idc: header.disable_deblocking_filter_idc,
            filter_offset_a: i32::from(header.slice_alpha_c0_offset_div2) << 1,
            filter_offset_b: i32::from(header.slice_beta_offset_div2) << 1,
            ref_pic_list: slice.ref_pic_list.clone(),
        });
        self.weighted_pred_flag = pps.weighted_pred_flag;
        self.pred_weight_table = header.pred_weight_table.clone();
        self.constrained_intra_pred_flag = pps.constrained_intra_pred_flag;
        self.transform_bypass = sps.qpprime_y_zero_transform_bypass_flag;
        self.chroma_qp_index_offset = [
            pps.chroma_qp_index_offset.into(),
            pps.second_chroma_qp_index_offset.into(),
        ];
        self.qp_y_prev = 26 + i32::from(pps.pic_init_qp_minus26) + i32::from(header.slice_qp_delta);
        Ok(())
    }

    fn qp_bd_offset(&self) -> [i32; 2] {
        self.bit_depth
            .map(|bit_depth| 6 * (i32::from(bit_depth) - 8))
    }

    pub(super) fn macroblock(
        &mut self,
        frames: &mut [Frame; FRAME_BUFFERS],
        slot: usize,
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
            _ if self.transform_bypass && self.qp[0] == 0 => {
                return Err(Error::Refused("8.5.15: transform bypass"));
            }
            MbType::INxN if macroblock.transform_size_8x8_flag => {
                return Err(Error::Refused("8.3.2: Intra_8x8 prediction"));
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
            MbType::Si => return Err(Error::Refused("8.6.2: SI macroblocks")),
            _ => return self.inter(frames, slot, curr_mb_addr, macroblock),
        }
        if matches!(self.chroma_array_type, 1 | 2) {
            for component in 1..3 {
                self.intra_chroma(&mut frames[slot], curr_mb_addr, macroblock, component)?;
            }
        }
        Ok(())
    }

    pub(super) fn origin(&self, mb_addr: usize, (width, height): (usize, usize)) -> (usize, usize) {
        (
            mb_addr % self.pic_width_in_mbs * width,
            mb_addr / self.pic_width_in_mbs * height,
        )
    }

    pub(super) fn mb_size(&self, component: usize) -> (usize, usize) {
        match (component, self.chroma_array_type) {
            (0, _) | (_, 3) => (16, 16),
            _ => self.mb_size_c,
        }
    }

    fn neighbouring(
        &self,
        frame: &Frame,
        curr_mb_addr: usize,
        component: usize,
        (x_o, y_o): (usize, usize),
        (width, height): (usize, usize),
    ) -> Neighbouring {
        let position = Position {
            curr_mb_addr,
            pic_width_in_mbs: self.pic_width_in_mbs,
        };
        let mb_size = self.mb_size(component);
        let slice = self.macroblocks[curr_mb_addr].slice;
        let available = |mb_addr: usize| {
            let macroblock = &self.macroblocks[mb_addr];
            macroblock.slice == slice
                && (macroblock.mb_type.is_intra() || !self.constrained_intra_pred_flag)
        };
        let at = |x: i32, y: i32| {
            let location = (x_o as i32 + x, y_o as i32 + y);
            let max = (mb_size.0 as i32, mb_size.1 as i32);
            let (mb_addr_n, x_w, y_w) = position.neighbouring_location(location, max, available)?;
            let (x_m, y_m) = self.origin(mb_addr_n, mb_size);
            Some((x_m + x_w, y_m + y_w))
        };
        let sample = |x: usize, y: usize| frame.sample(component, self.rows, x, y);
        Neighbouring {
            corner: at(-1, -1).map(|(x, y)| sample(x, y)),
            above: at(0, -1).map(|(x, y)| {
                core::array::from_fn(|i| if i < width { sample(x + i, y) } else { 0 })
            }),
            above_right: at(width as i32, -1).map(|(x, y)| {
                core::array::from_fn(|i| if i < width { sample(x + i, y) } else { 0 })
            }),
            left: at(-1, 0).map(|(x, y)| {
                core::array::from_fn(|i| if i < height { sample(x, y + i) } else { 0 })
            }),
        }
    }

    fn construct(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        component: usize,
        (x_o, y_o): (usize, usize),
        pred: impl Fn(usize, usize) -> i32,
        r: &[[i32; 4]; 4],
    ) {
        let (x_p, y_p) = self.origin(curr_mb_addr, self.mb_size(component));
        let max = (1 << self.bit_depth[usize::from(component > 0)]) - 1;
        for (i, r) in r.iter().enumerate() {
            for (j, r) in r.iter().enumerate() {
                let u = (pred(j, i) + r).clamp(0, max);
                frame.set_sample(component, self.rows, x_p + x_o + j, y_p + y_o + i, u);
            }
        }
    }

    fn pcm(
        &mut self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
    ) -> Result<(), Error> {
        let (x_p, y_p) = self.origin(curr_mb_addr, (16, 16));
        for (i, &pcm_sample_luma) in macroblock.pcm_sample_luma.iter().enumerate() {
            let (x, y) = (x_p + i % 16, y_p + i / 16);
            frame.set_sample(0, self.rows, x, y, pcm_sample_luma.into());
        }
        let (mb_width_c, mb_height_c) = self.mb_size_c;
        if mb_width_c == 0 {
            return Ok(());
        }
        let (x_p, y_p) = self.origin(curr_mb_addr, self.mb_size_c);
        let samples = macroblock.pcm_sample_chroma[..2 * mb_width_c * mb_height_c].iter();
        for (i, &pcm_sample_chroma) in samples.enumerate() {
            let component = 1 + i / (mb_width_c * mb_height_c);
            let i = i % (mb_width_c * mb_height_c);
            let (x, y) = (x_p + i % mb_width_c, y_p + i / mb_width_c);
            frame.set_sample(component, self.rows, x, y, pcm_sample_chroma.into());
        }
        Ok(())
    }

    fn intra4x4_pred_mode(
        &mut self,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        luma4x4_blk_idx: usize,
    ) {
        let position = Position {
            curr_mb_addr,
            pic_width_in_mbs: self.pic_width_in_mbs,
        };
        let slice = self.macroblocks[curr_mb_addr].slice;
        let in_slice = |mb_addr: usize| self.macroblocks[mb_addr].slice == slice;
        let mode = |neighbour| {
            let (mb_addr_n, luma4x4_blk_idx_n) =
                position.luma4x4(luma4x4_blk_idx, neighbour, in_slice)?;
            let macroblock = &self.macroblocks[mb_addr_n];
            let inter = !macroblock.mb_type.is_intra();
            (!(inter && self.constrained_intra_pred_flag))
                .then_some(macroblock.intra4x4_pred_mode[luma4x4_blk_idx_n])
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
            let c = inverse_scan_4x4(level4x4, self.field_pic_flag);
            let r = residual_4x4(&c, qp, &self.level_scale_4x4, false);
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
        let p = self.neighbouring(frame, curr_mb_addr, component, (0, 0), (16, 16));
        let pred = intra_16x16(intra16x16_pred_mode, &p, bit_depth)?;
        let c = inverse_scan_4x4(&macroblock.dc[component], self.field_pic_flag);
        let dc_y = intra_16x16_dc(&c, qp, &self.level_scale_4x4);
        for luma4x4_blk_idx in 0..16 {
            let (x_o, y_o) = luma4x4_location(luma4x4_blk_idx);
            let (x_o, y_o) = (x_o as usize, y_o as usize);
            let mut luma_list = macroblock.levels[component][luma4x4_blk_idx];
            luma_list[0] = dc_y[y_o / 4][x_o / 4];
            let c = inverse_scan_4x4(&luma_list, self.field_pic_flag);
            let r = residual_4x4(&c, qp, &self.level_scale_4x4, true);
            let pred = |x: usize, y: usize| pred[y_o + y][x_o + x];
            self.construct(frame, curr_mb_addr, component, (x_o, y_o), pred, &r);
        }
        Ok(())
    }

    fn intra_chroma(
        &mut self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        component: usize,
    ) -> Result<(), Error> {
        let mb_size_c = self.mb_size_c;
        let p = self.neighbouring(frame, curr_mb_addr, component, (0, 0), mb_size_c);
        let mode = macroblock.intra_chroma_pred_mode;
        let pred = intra_chroma(mode, &p, mb_size_c, self.bit_depth[1])?;
        self.chroma_residual(frame, curr_mb_addr, macroblock, component, &pred);
        Ok(())
    }

    fn chroma_residual(
        &self,
        frame: &mut Frame,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        component: usize,
        pred: &[[i32; 16]; 16],
    ) {
        let qp = self.qp[component];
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
        let dc_c = chroma_dc(&c, self.chroma_array_type, qp, &self.level_scale_4x4);
        let (mb_width_c, mb_height_c) = self.mb_size_c;
        for chroma4x4_blk_idx in 0..mb_width_c / 4 * (mb_height_c / 4) {
            let (x_o, y_o) = chroma4x4_location(chroma4x4_blk_idx);
            let (x_o, y_o) = (x_o as usize, y_o as usize);
            let mut chroma_list = macroblock.levels[component][chroma4x4_blk_idx];
            chroma_list[0] = dc_c[chroma4x4_blk_idx / 2][chroma4x4_blk_idx % 2];
            let c = inverse_scan_4x4(&chroma_list, self.field_pic_flag);
            let r = residual_4x4(&c, qp, &self.level_scale_4x4, true);
            let pred = |x: usize, y: usize| pred[y_o + y][x_o + x];
            self.construct(frame, curr_mb_addr, component, (x_o, y_o), pred, &r);
        }
    }

    fn neighbour_motion(
        &self,
        curr_mb_addr: usize,
        location: (i32, i32),
        list: usize,
    ) -> NeighbourMotion {
        let position = Position {
            curr_mb_addr,
            pic_width_in_mbs: self.pic_width_in_mbs,
        };
        let slice = self.macroblocks[curr_mb_addr].slice;
        let in_slice = |mb_addr: usize| self.macroblocks[mb_addr].slice == slice;
        let Some((mb_addr_n, x_w, y_w)) =
            position.neighbouring_location(location, (16, 16), in_slice)
        else {
            return NeighbourMotion::UNAVAILABLE;
        };
        let blk = (y_w / 4) * 4 + (x_w / 4);
        if mb_addr_n == curr_mb_addr && (self.decoded_4x4 & (1 << blk)) == 0 {
            return NeighbourMotion::UNAVAILABLE;
        }
        let mb = &self.macroblocks[mb_addr_n];
        NeighbourMotion {
            available: true,
            mv: mb.mv[blk][list].map(i32::from),
            ref_idx: mb.ref_idx[blk][list],
        }
    }

    fn neighbours_abc(
        &self,
        curr_mb_addr: usize,
        (x_o, y_o): (i32, i32),
        pred_part_width: i32,
        list: usize,
    ) -> (NeighbourMotion, NeighbourMotion, NeighbourMotion) {
        let a = self.neighbour_motion(curr_mb_addr, (x_o - 1, y_o), list);
        let b = self.neighbour_motion(curr_mb_addr, (x_o, y_o - 1), list);
        let mut c = self.neighbour_motion(curr_mb_addr, (x_o + pred_part_width, y_o - 1), list);
        if !c.available {
            c = self.neighbour_motion(curr_mb_addr, (x_o - 1, y_o - 1), list);
        }
        (a, b, c)
    }

    fn inter_partition(
        &mut self,
        frames: &[Frame; FRAME_BUFFERS],
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        part: Partition,
        pred: &mut [[[i32; 16]; 16]; 3],
    ) -> Result<(), Error> {
        let (x_mb, y_mb) = self.origin(curr_mb_addr, (16, 16));
        let (x_o, y_o) = part.origin;
        let (part_w, part_h) = part.size;
        let (ref_idx_l0, mv_l0) = self.p_partition_mv(curr_mb_addr, macroblock, part)?;
        let mv_l0_i16 = [
            i16::try_from(mv_l0[0])
                .map_err(|_| Error::Invalid("A.3.1: motion vector is outside -8192 to 8191.75"))?,
            i16::try_from(mv_l0[1])
                .map_err(|_| Error::Invalid("A.3.1: motion vector is outside -8192 to 8191.75"))?,
        ];
        let mb = &mut self.macroblocks[curr_mb_addr];
        for by in y_o / 4..(y_o + part_h) / 4 {
            for bx in x_o / 4..(x_o + part_w) / 4 {
                let blk = by * 4 + bx;
                mb.ref_idx[blk][0] = ref_idx_l0;
                mb.mv[blk][0] = mv_l0_i16;
                self.decoded_4x4 |= 1 << blk;
            }
        }
        let slice_idx = self.macroblocks[curr_mb_addr].slice as usize - 1;
        let ref_pic = self.slices[slice_idx].ref_pic_list[0]
            .get(ref_idx_l0 as usize)
            .copied()
            .flatten()
            .ok_or(Error::Invalid(
                "8.4.2.1: reference index names no reference picture",
            ))?;
        let ref_frame = &frames[ref_pic.slot];
        let ref_rows = Rows::of_fields(ref_pic.fields);

        let (x_al, y_al) = (x_mb + x_o, y_mb + y_o);
        let mut part_l0 = [[0i32; 16]; 16];
        interpolate_luma(
            ref_frame.picture_plane(0, ref_rows),
            (x_al as i32 + (mv_l0[0] >> 2), y_al as i32 + (mv_l0[1] >> 2)),
            (mv_l0[0] & 3, mv_l0[1] & 3),
            part.size,
            self.bit_depth[0],
            &mut part_l0,
        );
        self.write_weighted_l0(
            &part_l0,
            &mut pred[0],
            part.origin,
            part.size,
            0,
            ref_idx_l0,
        );
        if self.chroma_array_type == 0 {
            return Ok(());
        }

        let mv_c = chroma_mv(
            mv_l0,
            self.chroma_array_type,
            self.bottom_field_flag,
            ref_pic.fields,
        );
        let (sub_w, sub_h) = self.sub_c;
        let size_c = (part_w / sub_w, part_h / sub_h);
        let origin_c = (x_o / sub_w, y_o / sub_h);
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
        for (component, dst) in pred.iter_mut().enumerate().skip(1) {
            let plane = ref_frame.picture_plane(component, ref_rows);
            if self.chroma_array_type == 3 {
                interpolate_luma(
                    plane,
                    int_c,
                    frac_c,
                    size_c,
                    self.bit_depth[1],
                    &mut part_l0,
                );
            } else {
                interpolate_chroma(plane, int_c, frac_c, size_c, &mut part_l0);
            }
            self.write_weighted_l0(&part_l0, dst, origin_c, size_c, component, ref_idx_l0);
        }
        Ok(())
    }

    fn p_partition_mv(
        &self,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
        part: Partition,
    ) -> Result<(i8, [i32; 2]), Error> {
        if macroblock.mb_type == MbType::PSkip {
            let (a, b, c) = self.neighbours_abc(curr_mb_addr, (0, 0), 16, 0);
            let mv = if !a.available
                || !b.available
                || (a.ref_idx == 0 && a.mv == [0, 0])
                || (b.ref_idx == 0 && b.mv == [0, 0])
            {
                [0, 0]
            } else {
                median_mv_pred(a, b, c, 0)
            };
            return Ok((0, mv));
        }
        let ref_idx_l0 = macroblock.ref_idx[0][part.mb_part_idx] as i8;
        let (x_o, y_o) = part.origin;
        let (a, b, c) = self.neighbours_abc(
            curr_mb_addr,
            (x_o as i32, y_o as i32),
            part.size.0 as i32,
            0,
        );
        let mvp = luma_mv_pred(macroblock.mb_type, part.mb_part_idx, a, b, c, ref_idx_l0);
        let mvd = macroblock.mvd[0][part.mb_part_idx][part.sub_mb_part_idx];
        Ok((
            ref_idx_l0,
            [mvp[0] + i32::from(mvd[0]), mvp[1] + i32::from(mvd[1])],
        ))
    }

    fn write_weighted_l0(
        &self,
        part_l0: &[[i32; 16]; 16],
        dst: &mut [[i32; 16]; 16],
        (x_o, y_o): (usize, usize),
        (width, height): (usize, usize),
        component: usize,
        ref_idx_l0: i8,
    ) {
        let bit_depth = self.bit_depth[usize::from(component > 0)];
        let weights = self
            .weighted_pred_flag
            .then(|| {
                self.pred_weight_table
                    .as_ref()
                    .map(|t| PredWeights::explicit(t, component, [ref_idx_l0, -1], bit_depth))
            })
            .flatten();
        for (y, row) in part_l0.iter().take(height).enumerate() {
            for (x, &sample) in row.iter().take(width).enumerate() {
                dst[y_o + y][x_o + x] = match weights {
                    Some(w) => w.apply([true, false], sample, 0, bit_depth),
                    None => default_weight([true, false], sample, 0),
                };
            }
        }
    }

    fn inter(
        &mut self,
        frames: &mut [Frame; FRAME_BUFFERS],
        slot: usize,
        curr_mb_addr: usize,
        macroblock: &Macroblock,
    ) -> Result<(), Error> {
        let slice_type = self.slices[self.macroblocks[curr_mb_addr].slice as usize - 1].slice_type;
        if slice_type == SliceType::Sp {
            return Err(Error::Refused("8.6.1: SP slices"));
        }
        if slice_type == SliceType::B {
            return Err(Error::Refused("8.4: B slices"));
        }
        if macroblock.transform_size_8x8_flag {
            return Err(Error::Refused("8.5.3: 8x8 luma residual blocks"));
        }
        self.decoded_4x4 = 0;
        let mut pred = [[[0i32; 16]; 16]; 3];
        match macroblock.mb_type {
            MbType::PSkip => {
                let part = Partition {
                    mb_part_idx: 0,
                    sub_mb_part_idx: 0,
                    origin: (0, 0),
                    size: (16, 16),
                };
                self.inter_partition(frames, curr_mb_addr, macroblock, part, &mut pred)?;
            }
            MbType::Inter { width, height, .. } => {
                let (w, h) = (usize::from(width), usize::from(height));
                let cols = 16 / w;
                for mb_part_idx in 0..(256 / (w * h)) {
                    let part = Partition {
                        mb_part_idx,
                        sub_mb_part_idx: 0,
                        origin: ((mb_part_idx % cols) * w, (mb_part_idx / cols) * h),
                        size: (w, h),
                    };
                    self.inter_partition(frames, curr_mb_addr, macroblock, part, &mut pred)?;
                }
            }
            MbType::Inter8x8 | MbType::P8x8ref0 => {
                for mb_part_idx in 0..4 {
                    let (x_p, y_p) = ((mb_part_idx % 2) * 8, (mb_part_idx / 2) * 8);
                    let sub = macroblock.sub_mb_type[mb_part_idx];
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
                        };
                        self.inter_partition(frames, curr_mb_addr, macroblock, part, &mut pred)?;
                    }
                }
            }
            _ => unreachable!(),
        }

        let frame = &mut frames[slot];
        let luma_like = if self.chroma_array_type == 3 { 3 } else { 1 };
        let mut non_zero_luma = 0u16;
        for (component, pred_plane) in pred.iter().enumerate().take(luma_like) {
            let qp = self.qp[component];
            for luma4x4_blk_idx in 0..16 {
                let (x_o, y_o) = luma4x4_location(luma4x4_blk_idx);
                let (x_o, y_o) = (x_o as usize, y_o as usize);
                let level4x4 = &macroblock.levels[component][luma4x4_blk_idx];
                let r = if level4x4.iter().any(|&l| l != 0) {
                    if component == 0 {
                        non_zero_luma |= 1 << ((y_o / 4) * 4 + (x_o / 4));
                    }
                    let c = inverse_scan_4x4(level4x4, self.field_pic_flag);
                    residual_4x4(&c, qp, &self.level_scale_4x4, false)
                } else {
                    [[0; 4]; 4]
                };
                let pred = |x: usize, y: usize| pred_plane[y_o + y][x_o + x];
                self.construct(frame, curr_mb_addr, component, (x_o, y_o), pred, &r);
            }
        }
        self.macroblocks[curr_mb_addr].non_zero_luma = non_zero_luma;
        if matches!(self.chroma_array_type, 1 | 2) {
            for (component, pred_plane) in pred.iter().enumerate().skip(1) {
                self.chroma_residual(frame, curr_mb_addr, macroblock, component, pred_plane);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Partition {
    mb_part_idx: usize,
    sub_mb_part_idx: usize,
    origin: (usize, usize),
    size: (usize, usize),
}
