use alloc::vec::Vec;

use super::super::Error;
use super::cabac::{self, Cabac};
use super::cavlc::{CoeffTokenCode, residual_block_cavlc};
use super::macroblock::{Macroblock, MbType, PredMode, SubMbType};
use super::neighbours::{Neighbour, Position};
use super::pictures::Slice;
use super::pps::PicParameterSet;
use super::rbsp::Rbsp;
use super::slice::{SliceHeader, SliceType};
use super::sps::SeqParameterSet;
use super::tables_defs::{CODED_BLOCK_PATTERN_A, CODED_BLOCK_PATTERN_B};

#[derive(Clone)]
struct Parsed {
    slice: u32,
    total_coeff: [[u8; 16]; 3],
    mb_type: MbType,
    transform_size_8x8_flag: bool,
    coded_block_pattern: u8,
    intra_chroma_pred_mode: u8,
    pred_uses: [u8; 16],
    ref_idx: [[u8; 16]; 2],
    abs_mvd: [[[u8; 2]; 16]; 2],
    cbf_dc: u8,
    cbf_4x4: [u16; 3],
}

impl Default for Parsed {
    fn default() -> Self {
        Self {
            slice: 0,
            total_coeff: [[0; 16]; 3],
            mb_type: MbType::PSkip,
            transform_size_8x8_flag: false,
            coded_block_pattern: 0,
            intra_chroma_pred_mode: 0,
            pred_uses: [0; 16],
            ref_idx: [[0; 16]; 2],
            abs_mvd: [[[0; 2]; 16]; 2],
            cbf_dc: 0,
            cbf_4x4: [0; 3],
        }
    }
}

pub struct Macroblocks {
    pic_width_in_mbs: usize,
    pic_size_in_mbs: usize,
    parsed: Vec<Parsed>,
    cabac_contexts: [u8; 1024],
    slices: u32,
    missing: usize,
}

impl Default for Macroblocks {
    fn default() -> Self {
        Self {
            pic_width_in_mbs: 0,
            pic_size_in_mbs: 0,
            parsed: Vec::new(),
            cabac_contexts: [0; 1024],
            slices: 0,
            missing: 0,
        }
    }
}

impl Macroblocks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn slice_data<'a>(
        &'a mut self,
        slice: &'a Slice,
        pps: &'a PicParameterSet,
        sps: &'a SeqParameterSet,
    ) -> Result<SliceData<'a>, Error> {
        let header = &slice.header;
        if slice.first {
            let pic_height_in_mbs =
                sps.frame_height_in_mbs() / (1 + u32::from(header.field_pic_flag()));
            self.pic_width_in_mbs = sps.pic_width_in_mbs() as usize;
            self.pic_size_in_mbs = self.pic_width_in_mbs * pic_height_in_mbs as usize;
            let colour_planes = if sps.separate_colour_plane_flag { 3 } else { 1 };
            self.missing = colour_planes * self.pic_size_in_mbs;
            self.parsed.clear();
            self.parsed.resize(self.missing, Parsed::default());
            self.slices = 0;
        }
        self.slices += 1;
        if pps.slice_groups.is_some() {
            return Err(Error::Refused("8.2.2: slice groups"));
        }
        let mbaff_frame_flag = sps.mb_adaptive_frame_field_flag && !header.field_pic_flag();
        if mbaff_frame_flag {
            return Err(Error::Refused(
                "7.3.4: macroblock-adaptive frame-field frames",
            ));
        }
        let mut rbsp = Rbsp::from(&slice.rbsp, slice.slice_data)?;
        let cabac = if pps.entropy_coding_mode_flag {
            while !rbsp.byte_aligned() {
                if !rbsp.flag()? {
                    return Err(Error::Invalid("7.4.4: cabac_alignment_one_bit is 0"));
                }
            }
            let slice_qp_y =
                26 + i32::from(pps.pic_init_qp_minus26) + i32::from(header.slice_qp_delta);
            cabac::init_contexts(
                &mut self.cabac_contexts,
                header.slice_type(),
                header.cabac_init_idc,
                slice_qp_y,
            );
            Some(cabac::Engine::new(&mut rbsp)?)
        } else {
            if !rbsp.more_rbsp_data() {
                return Err(Error::Invalid("7.3.4: a slice of no macroblock"));
            }
            None
        };
        let colour_plane = usize::from(header.colour_plane_id.unwrap_or(0));
        Ok(SliceData {
            rbsp,
            header,
            pps,
            sps,
            first: colour_plane * self.pic_size_in_mbs,
            macroblocks: self,
            curr_mb_addr: header.first_mb_in_slice as usize,
            mb_skip_run: 0,
            mb_skip_run_read: false,
            cabac,
            ended: false,
            prev_mb_qp_delta_non_zero: false,
        })
    }

    pub fn end_picture(&mut self) -> Result<(), Error> {
        if core::mem::take(&mut self.missing) != 0 {
            return Err(Error::Invalid(
                "3.121: a primary coded picture without all its macroblocks",
            ));
        }
        Ok(())
    }
}

pub struct SliceData<'a> {
    rbsp: Rbsp<'a>,
    header: &'a SliceHeader,
    pps: &'a PicParameterSet,
    sps: &'a SeqParameterSet,
    macroblocks: &'a mut Macroblocks,
    first: usize,
    curr_mb_addr: usize,
    mb_skip_run: u32,
    mb_skip_run_read: bool,
    cabac: Option<cabac::Engine>,
    ended: bool,
    prev_mb_qp_delta_non_zero: bool,
}

impl<'a> SliceData<'a> {
    pub fn macroblock(&mut self, macroblock: &mut Macroblock) -> Result<Option<usize>, Error> {
        if self.cabac.is_some() {
            return self.macroblock_cabac(macroblock);
        }
        let slice_type = self.header.slice_type();
        let skips = !matches!(slice_type, SliceType::I | SliceType::Si);
        if self.mb_skip_run == 0 {
            if !self.rbsp.more_rbsp_data() {
                self.rbsp.rbsp_trailing_bits()?;
                return Ok(None);
            }
            if skips && !self.mb_skip_run_read {
                self.mb_skip_run = self.rbsp.ue()?;
                self.mb_skip_run_read = true;
                let pic_size_in_mbs = self.macroblocks.pic_size_in_mbs;
                if self.mb_skip_run as usize > pic_size_in_mbs.saturating_sub(self.curr_mb_addr) {
                    return Err(Error::Invalid(
                        "7.4.4: mb_skip_run is over PicSizeInMbs - CurrMbAddr",
                    ));
                }
            }
        }
        let curr_mb_addr = self.begin_macroblock(macroblock)?;
        if self.mb_skip_run > 0 {
            self.mb_skip_run -= 1;
            macroblock.mb_type = match slice_type {
                SliceType::B => MbType::BSkip,
                _ => MbType::PSkip,
            };
            self.parsed().mb_type = macroblock.mb_type;
        } else {
            self.mb_skip_run_read = false;
            self.macroblock_layer(macroblock)?;
        }
        self.curr_mb_addr += 1;
        Ok(Some(curr_mb_addr))
    }

    fn macroblock_cabac(&mut self, macroblock: &mut Macroblock) -> Result<Option<usize>, Error> {
        if self.ended {
            return Ok(None);
        }
        let slice_type = self.header.slice_type();
        let skips = !matches!(slice_type, SliceType::I | SliceType::Si);
        let curr_mb_addr = self.begin_macroblock(macroblock)?;
        let skipped = if skips {
            let inc = self.ctx_inc_mb_skip_flag();
            self.cabac_mut().mb_skip_flag(slice_type, inc)?
        } else {
            false
        };
        if skipped {
            macroblock.mb_type = match slice_type {
                SliceType::B => MbType::BSkip,
                _ => MbType::PSkip,
            };
            self.parsed().mb_type = macroblock.mb_type;
        } else {
            self.macroblock_layer(macroblock)?;
        }
        self.prev_mb_qp_delta_non_zero = macroblock.mb_qp_delta != 0;
        if self.cabac_mut().terminate()? {
            self.ended = true;
            self.rbsp.cabac_slice_trailing_bits()?;
        }
        self.curr_mb_addr += 1;
        Ok(Some(curr_mb_addr))
    }

    fn begin_macroblock(&mut self, macroblock: &mut Macroblock) -> Result<usize, Error> {
        *macroblock = Macroblock::default();
        let curr_mb_addr = self.curr_mb_addr;
        if curr_mb_addr >= self.macroblocks.pic_size_in_mbs {
            return Err(Error::Invalid(
                "7.3.4: a slice goes on past the last macroblock of its picture",
            ));
        }
        let slice = self.macroblocks.slices;
        let parsed = self.parsed();
        if parsed.slice != 0 {
            return Err(Error::Invalid("6.3: a macroblock in two slices"));
        }
        *parsed = Parsed {
            slice,
            ..Parsed::default()
        };
        self.macroblocks.missing -= 1;
        Ok(curr_mb_addr)
    }

    fn cabac_mut(&mut self) -> Cabac<'_, 'a> {
        let Some(engine) = self.cabac.as_mut() else {
            unreachable!();
        };
        Cabac {
            engine,
            contexts: &mut self.macroblocks.cabac_contexts,
            rbsp: &mut self.rbsp,
        }
    }

    fn position(&self) -> Position {
        Position {
            curr_mb_addr: self.curr_mb_addr,
            pic_width_in_mbs: self.macroblocks.pic_width_in_mbs,
        }
    }

    fn mb_size_c(&self) -> (usize, usize) {
        match self.sps.sub_width_height_c() {
            Some((sub_width_c, sub_height_c)) => {
                (16 / sub_width_c as usize, 16 / sub_height_c as usize)
            }
            None => (0, 0),
        }
    }

    fn parsed(&mut self) -> &mut Parsed {
        &mut self.macroblocks.parsed[self.first + self.curr_mb_addr]
    }

    fn neighbour_mb(&self, n: Neighbour) -> Option<&Parsed> {
        let parsed = &self.macroblocks.parsed[self.first..];
        let slice = self.macroblocks.slices;
        let addr = self.position().mb(n, |addr| parsed[addr].slice == slice)?;
        Some(&parsed[addr])
    }

    fn ctx_inc_mb_skip_flag(&self) -> usize {
        let cond = |n| {
            usize::from(
                self.neighbour_mb(n)
                    .is_some_and(|mb| !matches!(mb.mb_type, MbType::PSkip | MbType::BSkip)),
            )
        };
        cond(Neighbour::A) + cond(Neighbour::B)
    }

    fn ctx_inc_mb_type(&self, offset: usize) -> usize {
        let cond = |n| {
            let Some(mb) = self.neighbour_mb(n) else {
                return 0;
            };
            let zero = match offset {
                0 => mb.mb_type == MbType::Si,
                3 => mb.mb_type == MbType::INxN,
                27 => matches!(mb.mb_type, MbType::BSkip | MbType::BDirect16x16),
                _ => false,
            };
            usize::from(!zero)
        };
        cond(Neighbour::A) + cond(Neighbour::B)
    }

    fn ctx_inc_transform_size_8x8_flag(&self) -> usize {
        let cond = |n| {
            usize::from(
                self.neighbour_mb(n)
                    .is_some_and(|mb| mb.transform_size_8x8_flag),
            )
        };
        cond(Neighbour::A) + cond(Neighbour::B)
    }

    fn ctx_inc_intra_chroma_pred_mode(&self) -> usize {
        let cond = |n| {
            let Some(mb) = self.neighbour_mb(n) else {
                return 0;
            };
            usize::from(
                mb.mb_type.is_intra()
                    && mb.mb_type != MbType::IPcm
                    && mb.intra_chroma_pred_mode != 0,
            )
        };
        cond(Neighbour::A) + cond(Neighbour::B)
    }

    fn ctx_inc_ref_idx(&self, list: usize, blk_idx: usize) -> usize {
        let parsed = &self.macroblocks.parsed[self.first..];
        let slice = self.macroblocks.slices;
        let position = self.position();
        let cond = |n| {
            let Some((mb_addr, blk_n)) =
                position.luma4x4(blk_idx, n, |addr| parsed[addr].slice == slice)
            else {
                return 0;
            };
            let mb = &parsed[mb_addr];
            let uses = (mb.pred_uses[blk_n] >> list) & 1 != 0;
            usize::from(uses && mb.ref_idx[list][blk_n] > 0)
        };
        cond(Neighbour::A) + 2 * cond(Neighbour::B)
    }

    fn ctx_inc_mvd(&self, list: usize, blk_idx: usize, comp_idx: usize) -> usize {
        let parsed = &self.macroblocks.parsed[self.first..];
        let slice = self.macroblocks.slices;
        let position = self.position();
        let abs_mvd = |n| {
            let Some((mb_addr, blk_n)) =
                position.luma4x4(blk_idx, n, |addr| parsed[addr].slice == slice)
            else {
                return 0u32;
            };
            let mb = &parsed[mb_addr];
            if (mb.pred_uses[blk_n] >> list) & 1 == 0 {
                return 0;
            }
            u32::from(mb.abs_mvd[list][blk_n][comp_idx])
        };
        let sum = abs_mvd(Neighbour::A) + abs_mvd(Neighbour::B);
        if sum > 32 {
            2
        } else if sum > 2 {
            1
        } else {
            0
        }
    }

    fn ctx_inc_cbf_dc(&self, component: usize, is_intra: bool) -> usize {
        let cond = |n| match self.neighbour_mb(n) {
            None => usize::from(is_intra),
            Some(mb) => usize::from((mb.cbf_dc >> component) & 1),
        };
        cond(Neighbour::A) + 2 * cond(Neighbour::B)
    }

    fn ctx_inc_cbf_4x4(
        &self,
        component: usize,
        blk_idx: usize,
        is_intra: bool,
        chroma_subsampled: bool,
    ) -> usize {
        let parsed = &self.macroblocks.parsed[self.first..];
        let slice = self.macroblocks.slices;
        let position = self.position();
        let mb_size_c = self.mb_size_c();
        let cond = |n| {
            let found = if chroma_subsampled {
                position.chroma4x4(
                    blk_idx,
                    n,
                    (mb_size_c.0 as i32, mb_size_c.1 as i32),
                    |addr| parsed[addr].slice == slice,
                )
            } else {
                position.luma4x4(blk_idx, n, |addr| parsed[addr].slice == slice)
            };
            match found {
                None => usize::from(is_intra),
                Some((mb_addr, blk_n)) => {
                    usize::from((parsed[mb_addr].cbf_4x4[component] >> blk_n) & 1)
                }
            }
        };
        cond(Neighbour::A) + 2 * cond(Neighbour::B)
    }

    fn ctx_inc_cbf_8x8(&self, component: usize, blk8x8_idx: usize, is_intra: bool) -> usize {
        let parsed = &self.macroblocks.parsed[self.first..];
        let slice = self.macroblocks.slices;
        let position = self.position();
        let cond = |n| match position.luma8x8(blk8x8_idx, n, |addr| parsed[addr].slice == slice) {
            None => usize::from(is_intra),
            Some((mb_addr, blk8x8_n)) => {
                let mb = &parsed[mb_addr];
                if mb.mb_type == MbType::IPcm {
                    1
                } else if mb.transform_size_8x8_flag {
                    usize::from((mb.cbf_4x4[component] >> (4 * blk8x8_n)) & 1)
                } else {
                    0
                }
            }
        };
        cond(Neighbour::A) + 2 * cond(Neighbour::B)
    }

    fn macroblock_layer(&mut self, macroblock: &mut Macroblock) -> Result<(), Error> {
        let slice_type = self.header.slice_type();
        let (mb_type, coded_block_pattern) = if self.cabac.is_some() {
            let (inc0, inc3, inc27) = (
                self.ctx_inc_mb_type(0),
                self.ctx_inc_mb_type(3),
                self.ctx_inc_mb_type(27),
            );
            self.cabac_mut()
                .mb_type(slice_type, |offset| match offset {
                    0 => inc0,
                    3 => inc3,
                    _ => inc27,
                })?
        } else {
            MbType::of(slice_type, self.rbsp.ue()?)?
        };
        macroblock.mb_type = mb_type;
        macroblock.coded_block_pattern = coded_block_pattern;
        let parsed = self.parsed();
        parsed.mb_type = mb_type;
        parsed.coded_block_pattern = coded_block_pattern;
        if mb_type == MbType::IPcm {
            return self.pcm_samples(macroblock);
        }
        let mut no_sub_mb_part_size_less_than_8x8_flag = true;
        if mb_type.has_sub_macroblocks() {
            self.sub_mb_pred(macroblock)?;
            for sub_mb_type in macroblock.sub_mb_type {
                no_sub_mb_part_size_less_than_8x8_flag &= match sub_mb_type.pred_mode {
                    Some(_) => sub_mb_type.num_sub_mb_part == 1,
                    None => self.sps.direct_8x8_inference_flag,
                };
            }
        } else {
            if self.pps.transform_8x8_mode_flag && mb_type == MbType::INxN {
                macroblock.transform_size_8x8_flag = self.transform_size_8x8_flag()?;
                self.parsed().transform_size_8x8_flag = macroblock.transform_size_8x8_flag;
            }
            self.mb_pred(macroblock)?;
        }
        let intra_16x16 = matches!(mb_type, MbType::I16x16 { .. });
        if !intra_16x16 {
            macroblock.coded_block_pattern = self.coded_block_pattern(mb_type)?;
            self.parsed().coded_block_pattern = macroblock.coded_block_pattern;
            if macroblock.coded_block_pattern_luma() > 0
                && self.pps.transform_8x8_mode_flag
                && mb_type != MbType::INxN
                && no_sub_mb_part_size_less_than_8x8_flag
                && (mb_type != MbType::BDirect16x16 || self.sps.direct_8x8_inference_flag)
            {
                macroblock.transform_size_8x8_flag = self.transform_size_8x8_flag()?;
                self.parsed().transform_size_8x8_flag = macroblock.transform_size_8x8_flag;
            }
        }
        if macroblock.coded_block_pattern > 0 || intra_16x16 {
            macroblock.mb_qp_delta = self.mb_qp_delta()?;
            self.residual(macroblock)?;
        }
        Ok(())
    }

    fn transform_size_8x8_flag(&mut self) -> Result<bool, Error> {
        if self.cabac.is_some() {
            let inc = self.ctx_inc_transform_size_8x8_flag();
            self.cabac_mut().transform_size_8x8_flag(inc)
        } else {
            self.rbsp.flag()
        }
    }

    fn mb_qp_delta(&mut self) -> Result<i8, Error> {
        let half = 3 * i32::from(self.sps.bit_depth_luma_minus8);
        if self.cabac.is_some() {
            let inc = usize::from(self.prev_mb_qp_delta_non_zero);
            return self.cabac_mut().mb_qp_delta(inc, half);
        }
        let mb_qp_delta = self.rbsp.se()?;
        if !(-26 - half..=25 + half).contains(&mb_qp_delta) {
            return Err(Error::Invalid(
                "7.4.5: mb_qp_delta is outside -( 26 + QpBdOffsetY / 2 ) to 25 + QpBdOffsetY / 2",
            ));
        }
        Ok(mb_qp_delta as i8)
    }

    fn pcm_samples(&mut self, macroblock: &mut Macroblock) -> Result<(), Error> {
        while !self.rbsp.byte_aligned() {
            let pcm_alignment_zero_bit = self.rbsp.flag()?;
            if pcm_alignment_zero_bit {
                return Err(Error::Invalid("7.4.5: pcm_alignment_zero_bit is 1"));
            }
        }
        let bit_depth_y = 8 + u32::from(self.sps.bit_depth_luma_minus8);
        for pcm_sample_luma in &mut macroblock.pcm_sample_luma {
            *pcm_sample_luma = self.rbsp.u(bit_depth_y)? as u16;
        }
        let bit_depth_c = 8 + u32::from(self.sps.bit_depth_chroma_minus8);
        let (mb_width_c, mb_height_c) = self.mb_size_c();
        for pcm_sample_chroma in &mut macroblock.pcm_sample_chroma[..2 * mb_width_c * mb_height_c] {
            *pcm_sample_chroma = self.rbsp.u(bit_depth_c)? as u16;
        }
        if let Some(engine) = &mut self.cabac {
            *engine = cabac::Engine::new(&mut self.rbsp)?;
        }
        let parsed = self.parsed();
        parsed.total_coeff = [[16; 16]; 3];
        parsed.cbf_dc = 0b111;
        parsed.cbf_4x4 = [0xffff; 3];
        Ok(())
    }

    fn coded_block_pattern(&mut self, mb_type: MbType) -> Result<u8, Error> {
        let chroma_array_type = self.sps.chroma_array_type();
        if let Some(engine) = &mut self.cabac {
            let position = Position {
                curr_mb_addr: self.curr_mb_addr,
                pic_width_in_mbs: self.macroblocks.pic_width_in_mbs,
            };
            let parsed = &self.macroblocks.parsed[self.first..];
            let slice = self.macroblocks.slices;
            let curr = self.curr_mb_addr;
            let mut cabac = Cabac {
                engine,
                contexts: &mut self.macroblocks.cabac_contexts,
                rbsp: &mut self.rbsp,
            };
            return cabac.coded_block_pattern(
                chroma_array_type,
                |blk8x8, partial| cbp_luma_ctx(position, parsed, slice, curr, blk8x8, partial),
                |bin_idx| cbp_chroma_ctx(position, parsed, slice, bin_idx),
            );
        }
        let code_num = self.rbsp.ue()? as usize;
        let table: &[[u8; 2]] = match chroma_array_type {
            1 | 2 => &CODED_BLOCK_PATTERN_A,
            _ => &CODED_BLOCK_PATTERN_B,
        };
        let row = table.get(code_num).ok_or(Error::Invalid(
            "9.1.2: coded_block_pattern is of a codeNum Table 9-4 does not have",
        ))?;
        Ok(row[usize::from(!mb_type.is_intra())])
    }

    fn ref_idx_range(&self, list: usize) -> Option<u32> {
        match self.header.num_ref_idx_active_minus1[list] {
            Some(0) | None => None,
            Some(num_ref_idx_active_minus1) => Some(num_ref_idx_active_minus1.into()),
        }
    }

    fn ref_idx(&mut self, list: usize, blk_idx: usize, range: u32) -> Result<u8, Error> {
        if self.cabac.is_some() {
            let inc = self.ctx_inc_ref_idx(list, blk_idx);
            return self.cabac_mut().ref_idx(inc, range);
        }
        let ref_idx = self.rbsp.te(range)?;
        if ref_idx > range {
            return Err(Error::Invalid(
                "7.4.5.1: ref_idx_l0 or ref_idx_l1 is over the active reference pictures of its list",
            ));
        }
        Ok(ref_idx as u8)
    }

    fn mvd(&mut self, list: usize, blk_idx: usize) -> Result<[i16; 2], Error> {
        if self.cabac.is_some() {
            let inc0 = self.ctx_inc_mvd(list, blk_idx, 0);
            let inc1 = self.ctx_inc_mvd(list, blk_idx, 1);
            let mut cabac = self.cabac_mut();
            return Ok([cabac.mvd_component(0, inc0)?, cabac.mvd_component(1, inc1)?]);
        }
        let mut mvd = [0; 2];
        for mvd in &mut mvd {
            *mvd = i16::try_from(self.rbsp.se()?).map_err(|_| {
                Error::Invalid("7.4.5.1: mvd_l0 or mvd_l1 is outside -8192 to 8191.75")
            })?;
        }
        Ok(mvd)
    }

    fn mb_pred(&mut self, macroblock: &mut Macroblock) -> Result<(), Error> {
        let (width, height, pred_mode) = match macroblock.mb_type {
            MbType::Inter {
                width,
                height,
                pred_mode,
            } => (width, height, pred_mode),
            MbType::BDirect16x16 => return Ok(()),
            mb_type => return self.mb_pred_intra(macroblock, mb_type),
        };
        let num_mb_part = 256 / (usize::from(width) * usize::from(height));
        for (mb_part_idx, &pm) in pred_mode[..num_mb_part].iter().enumerate() {
            let mask = pred_uses_mask(pm);
            let parsed = self.parsed();
            for &blk in part_blocks(width, height, mb_part_idx) {
                parsed.pred_uses[blk] = mask;
            }
        }
        for list in 0..2 {
            let Some(range) = self.ref_idx_range(list) else {
                continue;
            };
            for (mb_part_idx, pm) in pred_mode[..num_mb_part].iter().enumerate() {
                if !pm.uses(list) {
                    continue;
                }
                let blocks = part_blocks(width, height, mb_part_idx);
                let ref_idx = self.ref_idx(list, blocks[0], range)?;
                macroblock.ref_idx[list][mb_part_idx] = ref_idx;
                let parsed = self.parsed();
                for &blk in blocks {
                    parsed.ref_idx[list][blk] = ref_idx;
                }
            }
        }
        for list in 0..2 {
            for (mb_part_idx, pm) in pred_mode[..num_mb_part].iter().enumerate() {
                if !pm.uses(list) {
                    continue;
                }
                let blocks = part_blocks(width, height, mb_part_idx);
                let mvd = self.mvd(list, blocks[0])?;
                macroblock.mvd[list][mb_part_idx][0] = mvd;
                let abs = clamp_abs_mvd(mvd);
                let parsed = self.parsed();
                for &blk in blocks {
                    parsed.abs_mvd[list][blk] = abs;
                }
            }
        }
        Ok(())
    }

    fn mb_pred_intra(&mut self, macroblock: &mut Macroblock, mb_type: MbType) -> Result<(), Error> {
        let blocks = match mb_type {
            MbType::I16x16 { .. } => 0,
            _ if macroblock.transform_size_8x8_flag => 4,
            _ => 16,
        };
        for rem_intra_pred_mode in &mut macroblock.rem_intra_pred_mode[..blocks] {
            if self.cabac.is_some() {
                let mut cabac = self.cabac_mut();
                if !cabac.prev_intra_pred_mode_flag()? {
                    *rem_intra_pred_mode = Some(cabac.rem_intra_pred_mode()?);
                }
            } else if !self.rbsp.flag()? {
                *rem_intra_pred_mode = Some(self.rbsp.u(3)? as u8);
            }
        }
        if matches!(self.sps.chroma_array_type(), 1 | 2) {
            let mode = if self.cabac.is_some() {
                let inc = self.ctx_inc_intra_chroma_pred_mode();
                self.cabac_mut().intra_chroma_pred_mode(inc)?
            } else {
                let mode = self.rbsp.ue()?;
                if mode > 3 {
                    return Err(Error::Invalid("7.4.5.1: intra_chroma_pred_mode is over 3"));
                }
                mode as u8
            };
            macroblock.intra_chroma_pred_mode = mode;
            self.parsed().intra_chroma_pred_mode = mode;
        }
        Ok(())
    }

    fn sub_mb_pred(&mut self, macroblock: &mut Macroblock) -> Result<(), Error> {
        let slice_type = self.header.slice_type();
        for (mb_part_idx, sub_mb_type) in macroblock.sub_mb_type.iter_mut().enumerate() {
            *sub_mb_type = if self.cabac.is_some() {
                self.cabac_mut().sub_mb_type(slice_type)?
            } else {
                SubMbType::of(slice_type, self.rbsp.ue()?)?
            };
            if let Some(pm) = sub_mb_type.pred_mode {
                let mask = pred_uses_mask(pm);
                let parsed = self.parsed();
                for blk in 4 * mb_part_idx..4 * mb_part_idx + 4 {
                    parsed.pred_uses[blk] = mask;
                }
            }
        }
        let uses = |sub_mb_type: SubMbType, list| {
            sub_mb_type
                .pred_mode
                .is_some_and(|pred_mode| pred_mode.uses(list))
        };
        for list in 0..2 {
            let Some(range) = self.ref_idx_range(list) else {
                continue;
            };
            if macroblock.mb_type == MbType::P8x8ref0 {
                continue;
            }
            for mb_part_idx in 0..4 {
                if !uses(macroblock.sub_mb_type[mb_part_idx], list) {
                    continue;
                }
                let ref_idx = self.ref_idx(list, 4 * mb_part_idx, range)?;
                macroblock.ref_idx[list][mb_part_idx] = ref_idx;
                let parsed = self.parsed();
                for blk in 4 * mb_part_idx..4 * mb_part_idx + 4 {
                    parsed.ref_idx[list][blk] = ref_idx;
                }
            }
        }
        for list in 0..2 {
            for mb_part_idx in 0..4 {
                let sub_mb_type = macroblock.sub_mb_type[mb_part_idx];
                if !uses(sub_mb_type, list) {
                    continue;
                }
                self.sub_mb_mvd(macroblock, list, mb_part_idx, sub_mb_type)?;
            }
        }
        Ok(())
    }

    fn sub_mb_mvd(
        &mut self,
        macroblock: &mut Macroblock,
        list: usize,
        mb_part_idx: usize,
        sub_mb_type: SubMbType,
    ) -> Result<(), Error> {
        for sub_idx in 0..usize::from(sub_mb_type.num_sub_mb_part) {
            let offsets = sub_part_offsets(sub_mb_type.width, sub_mb_type.height, sub_idx);
            let mvd = self.mvd(list, 4 * mb_part_idx + offsets[0])?;
            macroblock.mvd[list][mb_part_idx][sub_idx] = mvd;
            let abs = clamp_abs_mvd(mvd);
            let parsed = self.parsed();
            for &off in offsets {
                parsed.abs_mvd[list][4 * mb_part_idx + off] = abs;
            }
        }
        Ok(())
    }

    fn max_level_prefix(&self, component: usize) -> u32 {
        if matches!(self.sps.profile_idc, 66 | 77 | 88) {
            return 15;
        }
        let bit_depth_minus8 = match component {
            0 => self.sps.bit_depth_luma_minus8,
            _ => self.sps.bit_depth_chroma_minus8,
        };
        19 + u32::from(bit_depth_minus8)
    }

    fn n_c(&self, component: usize, blk_idx: usize) -> CoeffTokenCode {
        let position = self.position();
        let parsed = &self.macroblocks.parsed[self.first..];
        let slice = self.macroblocks.slices;
        let in_slice = |mb_addr: usize| parsed[mb_addr].slice == slice;
        let chroma = component > 0 && self.sps.chroma_array_type() != 3;
        let n = |neighbour| {
            let (mb_addr_n, blk_idx_n) = if chroma {
                let (mb_width_c, mb_height_c) = self.mb_size_c();
                let mb_size_c = (mb_width_c as i32, mb_height_c as i32);
                position.chroma4x4(blk_idx, neighbour, mb_size_c, in_slice)?
            } else {
                position.luma4x4(blk_idx, neighbour, in_slice)?
            };
            Some(parsed[mb_addr_n].total_coeff[component][blk_idx_n])
        };
        CoeffTokenCode::Neighbours(match (n(Neighbour::A), n(Neighbour::B)) {
            (Some(n_a), Some(n_b)) => (n_a + n_b + 1) >> 1,
            (Some(n), None) | (None, Some(n)) => n,
            (None, None) => 0,
        })
    }

    fn residual(&mut self, macroblock: &mut Macroblock) -> Result<(), Error> {
        self.residual_luma(macroblock, 0)?;
        let chroma_array_type = self.sps.chroma_array_type();
        if chroma_array_type == 3 {
            self.residual_luma(macroblock, 1)?;
            self.residual_luma(macroblock, 2)?;
        }
        if !matches!(chroma_array_type, 1 | 2) {
            return Ok(());
        }
        let (n_c, num_c8x8) = match chroma_array_type {
            1 => (CoeffTokenCode::ChromaDc2x2, 1),
            _ => (CoeffTokenCode::ChromaDc2x4, 2),
        };
        let is_intra = macroblock.mb_type.is_intra();
        let field = self.header.field_pic_flag();
        let coded_block_pattern_chroma = macroblock.coded_block_pattern_chroma();
        if coded_block_pattern_chroma & 3 != 0 {
            for component in 1..3 {
                let chroma_dc_level = &mut macroblock.dc[component][..4 * num_c8x8];
                if self.cabac.is_some() {
                    let inc = self.ctx_inc_cbf_dc(component, is_intra);
                    let cbf = self.cabac_mut().residual_block(
                        chroma_dc_level,
                        3,
                        field,
                        num_c8x8,
                        Some(inc),
                    )?;
                    self.parsed().cbf_dc |= u8::from(cbf) << component;
                } else {
                    let max_level_prefix = self.max_level_prefix(component);
                    residual_block_cavlc(&mut self.rbsp, chroma_dc_level, n_c, max_level_prefix)?;
                }
            }
        }
        if coded_block_pattern_chroma & 2 != 0 {
            for component in 1..3 {
                for blk_idx in 0..4 * num_c8x8 {
                    let chroma_ac_level = &mut macroblock.levels[component][blk_idx][1..];
                    self.residual_block_4x4(chroma_ac_level, component, blk_idx, 4, is_intra)?;
                }
            }
        }
        Ok(())
    }

    fn residual_luma(
        &mut self,
        macroblock: &mut Macroblock,
        component: usize,
    ) -> Result<(), Error> {
        let (cat_dc, cat_ac, cat_4x4, cat_8x8) = match component {
            0 => (0, 1, 2, 5),
            1 => (6, 7, 8, 9),
            _ => (10, 11, 12, 13),
        };
        let intra_16x16 = matches!(macroblock.mb_type, MbType::I16x16 { .. });
        let is_intra = macroblock.mb_type.is_intra();
        let field = self.header.field_pic_flag();
        if intra_16x16 {
            let i16x16_dc_level = &mut macroblock.dc[component];
            if self.cabac.is_some() {
                let inc = self.ctx_inc_cbf_dc(component, true);
                let cbf = self.cabac_mut().residual_block(
                    i16x16_dc_level,
                    cat_dc,
                    field,
                    1,
                    Some(inc),
                )?;
                self.parsed().cbf_dc |= u8::from(cbf) << component;
            } else {
                let n_c = self.n_c(component, 0);
                let max_level_prefix = self.max_level_prefix(component);
                residual_block_cavlc(&mut self.rbsp, i16x16_dc_level, n_c, max_level_prefix)?;
            }
        }
        for i8x8 in 0..4 {
            if macroblock.coded_block_pattern_luma() & (1 << i8x8) == 0 {
                continue;
            }
            if self.cabac.is_some() && macroblock.transform_size_8x8_flag {
                self.residual_luma_cabac_8x8(macroblock, component, i8x8, cat_8x8, is_intra)?;
                continue;
            }
            let cat = if intra_16x16 { cat_ac } else { cat_4x4 };
            for blk_idx in 4 * i8x8..4 * i8x8 + 4 {
                let level4x4 = &mut macroblock.levels[component][blk_idx];
                self.residual_block_4x4(
                    &mut level4x4[usize::from(intra_16x16)..],
                    component,
                    blk_idx,
                    cat,
                    is_intra,
                )?;
            }
            if macroblock.transform_size_8x8_flag {
                interleave_cavlc_8x8(&mut macroblock.levels[component][4 * i8x8..4 * i8x8 + 4]);
            }
        }
        Ok(())
    }

    fn residual_luma_cabac_8x8(
        &mut self,
        macroblock: &mut Macroblock,
        component: usize,
        i8x8: usize,
        cat_8x8: usize,
        is_intra: bool,
    ) -> Result<(), Error> {
        let cbf_inc = if self.sps.chroma_array_type() == 3 {
            Some(self.ctx_inc_cbf_8x8(component, i8x8, is_intra))
        } else {
            None
        };
        let field = self.header.field_pic_flag();
        let level8x8 = macroblock.levels[component][4 * i8x8..4 * i8x8 + 4].as_flattened_mut();
        let cbf = self
            .cabac_mut()
            .residual_block(level8x8, cat_8x8, field, 1, cbf_inc)?;
        if cbf {
            self.parsed().cbf_4x4[component] |= 0xf << (4 * i8x8);
        }
        Ok(())
    }

    fn residual_block_4x4(
        &mut self,
        coeff_level: &mut [i32],
        component: usize,
        blk_idx: usize,
        ctx_block_cat: usize,
        is_intra: bool,
    ) -> Result<(), Error> {
        if self.cabac.is_some() {
            let chroma_subsampled = ctx_block_cat == 4;
            let inc = self.ctx_inc_cbf_4x4(component, blk_idx, is_intra, chroma_subsampled);
            let field = self.header.field_pic_flag();
            let cbf =
                self.cabac_mut()
                    .residual_block(coeff_level, ctx_block_cat, field, 1, Some(inc))?;
            if cbf {
                self.parsed().cbf_4x4[component] |= 1 << blk_idx;
            }
            return Ok(());
        }
        let n_c = self.n_c(component, blk_idx);
        let max_level_prefix = self.max_level_prefix(component);
        let total_coeff = residual_block_cavlc(&mut self.rbsp, coeff_level, n_c, max_level_prefix)?;
        self.parsed().total_coeff[component][blk_idx] = total_coeff;
        Ok(())
    }
}

fn interleave_cavlc_8x8(blocks: &mut [[i32; 16]]) {
    let level4x4: [[i32; 16]; 4] = core::array::from_fn(|i4x4| blocks[i4x4]);
    let level8x8 = blocks.as_flattened_mut();
    for (i4x4, block) in level4x4.iter().enumerate() {
        for (i, &level) in block.iter().enumerate() {
            level8x8[4 * i + i4x4] = level;
        }
    }
}

fn cbp_luma_ctx(
    position: Position,
    parsed: &[Parsed],
    slice: u32,
    curr: usize,
    blk8x8: usize,
    partial: u8,
) -> usize {
    let cond = |n| {
        let Some((mb_addr, blk_n)) =
            position.luma8x8(blk8x8, n, |addr| parsed[addr].slice == slice)
        else {
            return 0;
        };
        if mb_addr == curr {
            return usize::from((partial >> blk_n) & 1 == 0);
        }
        let mb = &parsed[mb_addr];
        if mb.mb_type == MbType::IPcm {
            return 0;
        }
        usize::from((mb.coded_block_pattern >> blk_n) & 1 == 0)
    };
    cond(Neighbour::A) + 2 * cond(Neighbour::B)
}

fn cbp_chroma_ctx(position: Position, parsed: &[Parsed], slice: u32, bin_idx: usize) -> usize {
    let cond = |n| {
        let Some(mb_addr) = position.mb(n, |addr| parsed[addr].slice == slice) else {
            return 0;
        };
        let mb = &parsed[mb_addr];
        if mb.mb_type == MbType::IPcm {
            return 1;
        }
        let chroma = mb.coded_block_pattern >> 4;
        if bin_idx == 0 {
            usize::from(chroma != 0)
        } else {
            usize::from(chroma == 2)
        }
    };
    cond(Neighbour::A) + 2 * cond(Neighbour::B) + if bin_idx == 1 { 4 } else { 0 }
}

fn pred_uses_mask(pred_mode: PredMode) -> u8 {
    match pred_mode {
        PredMode::L0 => 1,
        PredMode::L1 => 2,
        PredMode::Bi => 3,
    }
}

fn clamp_abs_mvd(mvd: [i16; 2]) -> [u8; 2] {
    [
        mvd[0].unsigned_abs().min(66) as u8,
        mvd[1].unsigned_abs().min(66) as u8,
    ]
}

fn part_blocks(width: u8, height: u8, mb_part_idx: usize) -> &'static [usize] {
    match (width, height, mb_part_idx) {
        (16, 16, _) => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        (16, 8, 0) => &[0, 1, 2, 3, 4, 5, 6, 7],
        (16, 8, _) => &[8, 9, 10, 11, 12, 13, 14, 15],
        (8, 16, 0) => &[0, 1, 2, 3, 8, 9, 10, 11],
        _ => &[4, 5, 6, 7, 12, 13, 14, 15],
    }
}

fn sub_part_offsets(width: u8, height: u8, sub_idx: usize) -> &'static [usize] {
    match (width, height, sub_idx) {
        (8, 8, _) => &[0, 1, 2, 3],
        (8, 4, 0) => &[0, 1],
        (8, 4, _) => &[2, 3],
        (4, 8, 0) => &[0, 2],
        (4, 8, _) => &[1, 3],
        (_, _, 0) => &[0],
        (_, _, 1) => &[1],
        (_, _, 2) => &[2],
        _ => &[3],
    }
}

#[cfg(test)]
pub(super) mod tests {
    use alloc::boxed::Box;
    use alloc::format;
    use alloc::vec::Vec;

    use super::super::macroblock::{Macroblock, MbType};
    use super::super::pictures::Pictures;
    use super::super::rbsp::payload;
    use super::Macroblocks;
    use crate::Error;

    pub(in super::super) fn unit(header: u8, bits: &str) -> Vec<u8> {
        [&[header][..], &payload(bits)].concat()
    }

    pub(in super::super) fn parameter_sets() -> [Vec<u8>; 2] {
        [
            unit(
                0x67,
                "01000010 00000000 00001010 1 1 011 010 0 010 1 1 1 0 0",
            ),
            unit(0x68, "1 1 0 0 1 1 1 0 00 1 1 1 0 0 0"),
        ]
    }

    pub(in super::super) fn idr(slice_data: &str) -> Vec<u8> {
        unit(0x65, &format!("1 0001000 1 0000 1 0 0 1 {slice_data}"))
    }

    fn p(first_mb_in_slice: usize, slice_data: &str) -> Vec<u8> {
        let first_mb_in_slice = ["1", "010"][first_mb_in_slice];
        unit(
            0x41,
            &format!("{first_mb_in_slice} 00110 1 0001 0 0 0 1 {slice_data}"),
        )
    }

    fn macroblocks(units: &[Vec<u8>]) -> Result<Vec<(usize, Macroblock)>, Error> {
        let mut pictures = Pictures::new();
        let mut macroblocks = Macroblocks::new();
        let mut macroblock = Box::<Macroblock>::default();
        let mut all = Vec::new();
        for unit in parameter_sets().iter().chain(units) {
            let step = pictures.nal_unit(unit)?;
            if step.ended {
                macroblocks.end_picture()?;
            }
            let Some(slice) = &step.slice else { continue };
            let pps = pictures.pic_parameter_set().unwrap();
            let sps = pictures.seq_parameter_set().unwrap();
            let mut slice_data = macroblocks.slice_data(slice, pps, sps)?;
            while let Some(mb_addr) = slice_data.macroblock(&mut macroblock)? {
                all.push((mb_addr, (*macroblock).clone()));
            }
        }
        pictures.end_of_stream()?;
        macroblocks.end_picture()?;
        Ok(all)
    }

    const I_16X16: &str = "010 1 1 1";

    #[test]
    fn the_macroblocks_of_two_pictures() {
        let samples = "10000000".repeat(384);
        let idr = idr(&format!("000011010 000000 {samples} 011 1 011 000011"));
        let all = macroblocks(&[idr, p(0, "011")]).unwrap();
        let types: Vec<_> = all
            .iter()
            .map(|(mb_addr, mb)| (*mb_addr, mb.mb_type))
            .collect();
        let i_16x16_1_0_0 = MbType::I16x16 {
            intra16x16_pred_mode: 1,
        };
        assert_eq!(
            types,
            [
                (0, MbType::IPcm),
                (1, i_16x16_1_0_0),
                (0, MbType::PSkip),
                (1, MbType::PSkip)
            ]
        );
        assert_eq!(all[0].1.pcm_sample_luma, [0x80; 256]);
        assert_eq!(all[0].1.pcm_sample_chroma[..128], [0x80; 128]);
        assert_eq!(all[1].1.mb_qp_delta, -1);
        assert_eq!(all[1].1.dc, [[0; 16]; 3]);
    }

    #[test]
    fn a_p_macroblock_and_its_levels() {
        let p = p(0, "010 1 010 00101 011 1 01 0 1 01 0 011 1 1");
        let all = macroblocks(&[idr(&[I_16X16; 2].concat()), p]).unwrap();
        let (mb_addr, macroblock) = &all[3];
        assert_eq!(all[2].1.mb_type, MbType::PSkip);
        assert_eq!(*mb_addr, 1);
        assert_eq!(macroblock.mvd[0][0][0], [1, -2]);
        assert_eq!(macroblock.coded_block_pattern, 1);
        let mut levels = [[0; 16]; 16];
        levels[0][0] = 1;
        levels[1][1] = 1;
        assert_eq!(macroblock.levels, [levels, [[0; 16]; 16], [[0; 16]; 16]]);
    }

    #[test]
    fn what_slice_data_may_not_say() {
        let rule = |units: &[Vec<u8>]| match macroblocks(units) {
            Err(Error::Invalid(rule)) => rule,
            other => panic!("{:?}", other.map(|all| all.len())),
        };
        let whole = || idr(&[I_16X16; 2].concat());
        assert!(macroblocks(&[whole()]).is_ok());
        assert!(rule(&[idr(I_16X16)]).starts_with("3.121"));
        assert!(rule(&[idr(&[I_16X16; 3].concat())]).starts_with("7.3.4"));
        assert!(rule(&[whole(), p(0, "00100")]).starts_with("7.4.4"));
        assert!(rule(&[whole(), p(0, "011"), p(1, "010")]).starts_with("6.3"));
        let delta = idr(&format!("{I_16X16} 010 1 00000110111 1"));
        assert!(rule(&[delta]).starts_with("7.4.5: mb_qp_delta"));
        assert!(rule(&[idr("000011011")]).starts_with("7.4.5: mb_type"));
        assert!(rule(&[idr("010 00101")]).starts_with("7.4.5.1"));
    }
}
