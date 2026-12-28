use super::super::Error;
use super::macroblock::{MbType, SubMbType};
use super::rbsp::Rbsp;
use super::slice::SliceType;
use super::tables_defs::{
    CABAC_INIT, CABAC_INIT_AGAIN, CTX_IDX_BLOCK_CAT_OFFSET, CTX_IDX_INC_8X8, RANGE_TAB_LPS,
    TRANS_IDX_LPS, TRANS_IDX_MPS,
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Engine {
    cod_i_range: u16,
    cod_i_offset: u16,
}

impl Engine {
    pub(super) fn new(rbsp: &mut Rbsp) -> Result<Self, Error> {
        let cod_i_offset = rbsp.cabac_bits(9)? as u16;
        if cod_i_offset >= 510 {
            return Err(Error::Invalid("9.3.1.2: codIOffset is 510 or 511"));
        }
        Ok(Self {
            cod_i_range: 510,
            cod_i_offset,
        })
    }

    pub(super) fn decode_decision(&mut self, ctx: &mut u8, rbsp: &mut Rbsp) -> Result<bool, Error> {
        let p_state_idx = usize::from(*ctx >> 1);
        let mut val_mps = *ctx & 1;
        let q_cod_i_range_idx = usize::from((self.cod_i_range >> 6) & 3);
        let cod_i_range_lps = u16::from(RANGE_TAB_LPS[p_state_idx][q_cod_i_range_idx]);
        self.cod_i_range -= cod_i_range_lps;
        let bin_val;
        let next_state;
        if self.cod_i_offset >= self.cod_i_range {
            bin_val = 1 - val_mps;
            self.cod_i_offset -= self.cod_i_range;
            self.cod_i_range = cod_i_range_lps;
            if p_state_idx == 0 {
                val_mps = 1 - val_mps;
            }
            next_state = TRANS_IDX_LPS[p_state_idx];
        } else {
            bin_val = val_mps;
            next_state = TRANS_IDX_MPS[p_state_idx];
        }
        *ctx = (next_state << 1) | val_mps;
        self.renorm(rbsp)?;
        Ok(bin_val != 0)
    }

    fn renorm(&mut self, rbsp: &mut Rbsp) -> Result<(), Error> {
        while self.cod_i_range < 256 {
            self.cod_i_range <<= 1;
            self.cod_i_offset = (self.cod_i_offset << 1) | rbsp.cabac_bits(1)? as u16;
        }
        Ok(())
    }

    pub(super) fn decode_bypass(&mut self, rbsp: &mut Rbsp) -> Result<bool, Error> {
        self.cod_i_offset = (self.cod_i_offset << 1) | rbsp.cabac_bits(1)? as u16;
        if self.cod_i_offset >= self.cod_i_range {
            self.cod_i_offset -= self.cod_i_range;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub(super) fn decode_terminate(&mut self, rbsp: &mut Rbsp) -> Result<bool, Error> {
        self.cod_i_range -= 2;
        if self.cod_i_offset >= self.cod_i_range {
            Ok(true)
        } else {
            self.renorm(rbsp)?;
            Ok(false)
        }
    }
}

pub(super) fn init_contexts(
    contexts: &mut [u8; 1024],
    slice_type: SliceType,
    cabac_init_idc: Option<u8>,
    slice_qp_y: i32,
) {
    let col = match slice_type {
        SliceType::I | SliceType::Si => 0,
        _ => 1 + usize::from(cabac_init_idc.unwrap_or(0)),
    };
    let qp = slice_qp_y.clamp(0, 51);
    for (ctx, table) in contexts.iter_mut().zip(&CABAC_INIT) {
        let [m, n] = table[col];
        let pre = (((i32::from(m) * qp) >> 4) + i32::from(n)).clamp(1, 126);
        let (p_state_idx, val_mps) = if pre <= 63 {
            (63 - pre, 0)
        } else {
            (pre - 64, 1)
        };
        *ctx = ((p_state_idx as u8) << 1) | val_mps;
    }
    let mut at = CABAC_INIT.len();
    for [start, count] in CABAC_INIT_AGAIN {
        contexts.copy_within(start..start + count, at);
        at += count;
    }
}

pub(super) struct Cabac<'a, 'b> {
    pub(super) engine: &'a mut Engine,
    pub(super) contexts: &'a mut [u8; 1024],
    pub(super) rbsp: &'a mut Rbsp<'b>,
}

impl Cabac<'_, '_> {
    fn decision(&mut self, ctx_idx: usize) -> Result<bool, Error> {
        self.engine
            .decode_decision(&mut self.contexts[ctx_idx], self.rbsp)
    }

    fn bypass(&mut self) -> Result<bool, Error> {
        self.engine.decode_bypass(self.rbsp)
    }

    pub(super) fn terminate(&mut self) -> Result<bool, Error> {
        self.engine.decode_terminate(self.rbsp)
    }

    fn uegk_suffix(&mut self, k_init: u32) -> Result<u32, Error> {
        let mut k = k_init;
        let mut suf = 0u32;
        while self.bypass()? {
            suf = suf
                .checked_add(1u32 << k)
                .ok_or(Error::Invalid("9.3.2.3: UEGk suffix overflow"))?;
            k += 1;
            if k > 30 {
                return Err(Error::Invalid("9.3.2.3: UEGk suffix overflow"));
            }
        }
        let mut rem = 0u32;
        for _ in 0..k {
            rem = (rem << 1) | u32::from(self.bypass()?);
        }
        suf.checked_add(rem)
            .ok_or(Error::Invalid("9.3.2.3: UEGk suffix overflow"))
    }

    pub(super) fn mb_skip_flag(
        &mut self,
        slice_type: SliceType,
        ctx_idx_inc: usize,
    ) -> Result<bool, Error> {
        let offset = match slice_type {
            SliceType::B => 24,
            _ => 11,
        };
        self.decision(offset + ctx_idx_inc)
    }

    pub(super) fn mb_field_decoding_flag(&mut self, ctx_idx_inc: usize) -> Result<bool, Error> {
        self.decision(70 + ctx_idx_inc)
    }

    fn mb_type_i(&mut self, offset: usize, bin0_inc: usize) -> Result<u32, Error> {
        if !self.decision(offset + bin0_inc)? {
            return Ok(0);
        }
        if self.terminate()? {
            return Ok(25);
        }
        let is_i_offset = offset == 3;
        let (inc2, inc3) = if is_i_offset { (3, 4) } else { (1, 2) };
        let b2 = u32::from(self.decision(offset + inc2)?);
        let b3 = self.decision(offset + inc3)?;
        let [inc4, inc5, inc6] = match (is_i_offset, b3) {
            (true, true) => [5, 6, 7],
            (true, false) => [6, 7, 7],
            (false, true) => [2, 3, 3],
            (false, false) => [3, 3, 3],
        };
        let (chroma, mode) = if b3 {
            let b4 = u32::from(self.decision(offset + inc4)?);
            let b5 = u32::from(self.decision(offset + inc5)?);
            let b6 = u32::from(self.decision(offset + inc6)?);
            (1 + b4, (b5 << 1) | b6)
        } else {
            let b4 = u32::from(self.decision(offset + inc4)?);
            let b5 = u32::from(self.decision(offset + inc5)?);
            (0, (b4 << 1) | b5)
        };
        Ok(1 + mode + 4 * chroma + 12 * b2)
    }

    fn mb_type_p(&mut self) -> Result<u32, Error> {
        if self.decision(14)? {
            return Ok(5 + self.mb_type_i(17, 0)?);
        }
        if !self.decision(15)? {
            Ok(if self.decision(16)? { 3 } else { 0 })
        } else {
            Ok(if self.decision(17)? { 1 } else { 2 })
        }
    }

    fn mb_type_b(&mut self, bin0_inc: usize) -> Result<u32, Error> {
        if !self.decision(27 + bin0_inc)? {
            return Ok(0);
        }
        if !self.decision(30)? {
            return Ok(if self.decision(32)? { 2 } else { 1 });
        }
        if !self.decision(31)? {
            let b3 = u32::from(self.decision(32)?);
            let b4 = u32::from(self.decision(32)?);
            let b5 = u32::from(self.decision(32)?);
            return Ok(3 + ((b3 << 2) | (b4 << 1) | b5));
        }
        if !self.decision(32)? {
            let b4 = u32::from(self.decision(32)?);
            let b5 = u32::from(self.decision(32)?);
            let b6 = u32::from(self.decision(32)?);
            return Ok(12 + ((b4 << 2) | (b5 << 1) | b6));
        }
        let b4 = self.decision(32)?;
        let b5 = self.decision(32)?;
        match (b4, b5) {
            (false, false) => Ok(if self.decision(32)? { 21 } else { 20 }),
            (false, true) => Ok(23 + self.mb_type_i(32, 0)?),
            (true, false) => Ok(11),
            (true, true) => Ok(22),
        }
    }

    pub(super) fn mb_type(
        &mut self,
        slice_type: SliceType,
        bin0_inc: impl Fn(usize) -> usize,
    ) -> Result<(MbType, u8), Error> {
        let code = match slice_type {
            SliceType::I => self.mb_type_i(3, bin0_inc(3))?,
            SliceType::Si => {
                if !self.decision(bin0_inc(0))? {
                    0
                } else {
                    1 + self.mb_type_i(3, bin0_inc(3))?
                }
            }
            SliceType::P | SliceType::Sp => self.mb_type_p()?,
            SliceType::B => self.mb_type_b(bin0_inc(27))?,
        };
        MbType::of(slice_type, code)
    }

    pub(super) fn sub_mb_type(&mut self, slice_type: SliceType) -> Result<SubMbType, Error> {
        let code = match slice_type {
            SliceType::B => self.sub_mb_type_b()?,
            _ => self.sub_mb_type_p()?,
        };
        SubMbType::of(slice_type, code)
    }

    fn sub_mb_type_p(&mut self) -> Result<u32, Error> {
        if self.decision(21)? {
            return Ok(0);
        }
        if !self.decision(22)? {
            return Ok(1);
        }
        Ok(if self.decision(23)? { 2 } else { 3 })
    }

    fn sub_mb_type_b(&mut self) -> Result<u32, Error> {
        if !self.decision(36)? {
            return Ok(0);
        }
        if !self.decision(37)? {
            return Ok(if self.decision(39)? { 2 } else { 1 });
        }
        if !self.decision(38)? {
            let b3 = u32::from(self.decision(39)?);
            let b4 = u32::from(self.decision(39)?);
            return Ok(3 + ((b3 << 1) | b4));
        }
        if !self.decision(39)? {
            let b4 = u32::from(self.decision(39)?);
            let b5 = u32::from(self.decision(39)?);
            return Ok(7 + ((b4 << 1) | b5));
        }
        Ok(if self.decision(39)? { 12 } else { 11 })
    }

    pub(super) fn transform_size_8x8_flag(&mut self, ctx_idx_inc: usize) -> Result<bool, Error> {
        self.decision(399 + ctx_idx_inc)
    }

    pub(super) fn coded_block_pattern(
        &mut self,
        chroma_array_type: u8,
        luma_ctx: impl Fn(usize, u8) -> usize,
        chroma_ctx: impl Fn(usize) -> usize,
    ) -> Result<u8, Error> {
        let mut luma = 0u8;
        for bin_idx in 0..4 {
            let inc = luma_ctx(bin_idx, luma);
            if self.decision(73 + inc)? {
                luma |= 1 << bin_idx;
            }
        }
        if !matches!(chroma_array_type, 1 | 2) {
            return Ok(luma);
        }
        let chroma = if !self.decision(77 + chroma_ctx(0))? {
            0
        } else if !self.decision(77 + chroma_ctx(1))? {
            1
        } else {
            2
        };
        Ok(luma | (chroma << 4))
    }

    pub(super) fn mb_qp_delta(
        &mut self,
        ctx_idx_inc: usize,
        half_qp_bd_offset: i32,
    ) -> Result<i8, Error> {
        let max_code = (2 * (26 + half_qp_bd_offset)) as u32;
        let mut code_num = 0u32;
        loop {
            let ctx = match code_num {
                0 => 60 + ctx_idx_inc,
                1 => 62,
                _ => 63,
            };
            if !self.decision(ctx)? {
                break;
            }
            code_num += 1;
            if code_num > max_code {
                return Err(Error::Invalid(
                    "7.4.5: mb_qp_delta is outside -( 26 + QpBdOffsetY / 2 ) to 25 + QpBdOffsetY / 2",
                ));
            }
        }
        let magnitude = code_num.div_ceil(2) as i32;
        let delta = if code_num % 2 == 1 {
            magnitude
        } else {
            -magnitude
        };
        if !(-26 - half_qp_bd_offset..=25 + half_qp_bd_offset).contains(&delta) {
            return Err(Error::Invalid(
                "7.4.5: mb_qp_delta is outside -( 26 + QpBdOffsetY / 2 ) to 25 + QpBdOffsetY / 2",
            ));
        }
        Ok(delta as i8)
    }

    pub(super) fn prev_intra_pred_mode_flag(&mut self) -> Result<bool, Error> {
        self.decision(68)
    }

    pub(super) fn rem_intra_pred_mode(&mut self) -> Result<u8, Error> {
        let b0 = u8::from(self.decision(69)?);
        let b1 = u8::from(self.decision(69)?);
        let b2 = u8::from(self.decision(69)?);
        Ok(b0 | (b1 << 1) | (b2 << 2))
    }

    pub(super) fn intra_chroma_pred_mode(&mut self, ctx_idx_inc: usize) -> Result<u8, Error> {
        if !self.decision(64 + ctx_idx_inc)? {
            return Ok(0);
        }
        if !self.decision(67)? {
            return Ok(1);
        }
        Ok(if self.decision(67)? { 3 } else { 2 })
    }

    pub(super) fn ref_idx(&mut self, ctx_idx_inc: usize, range: u32) -> Result<u8, Error> {
        let mut val = 0u32;
        loop {
            let ctx = match val {
                0 => 54 + ctx_idx_inc,
                1 => 58,
                _ => 59,
            };
            if !self.decision(ctx)? {
                return Ok(val as u8);
            }
            val += 1;
            if val > range {
                return Err(Error::Invalid(
                    "7.4.5.1: ref_idx_l0 or ref_idx_l1 is over the active reference pictures of its list",
                ));
            }
        }
    }

    pub(super) fn mvd_component(
        &mut self,
        comp_idx: usize,
        ctx_idx_inc: usize,
    ) -> Result<i16, Error> {
        let offset = if comp_idx == 0 { 40 } else { 47 };
        if !self.decision(offset + ctx_idx_inc)? {
            return Ok(0);
        }
        let mut abs = 1u32;
        while abs < 9 {
            let inc = (2 + abs as usize).min(6);
            if !self.decision(offset + inc)? {
                break;
            }
            abs += 1;
        }
        if abs == 9 {
            abs = 9u32
                .checked_add(self.uegk_suffix(3)?)
                .ok_or(Error::Invalid(
                    "7.4.5.1: mvd_l0 or mvd_l1 is outside -8192 to 8191.75",
                ))?;
        }
        let sign = self.bypass()?;
        let signed = if sign {
            i32::try_from(abs).ok().and_then(i32::checked_neg)
        } else {
            i32::try_from(abs).ok()
        };
        signed
            .and_then(|v| i16::try_from(v).ok())
            .ok_or(Error::Invalid(
                "7.4.5.1: mvd_l0 or mvd_l1 is outside -8192 to 8191.75",
            ))
    }

    pub(super) fn residual_block(
        &mut self,
        coeff_level: &mut [i32],
        ctx_block_cat: usize,
        field: bool,
        num_c8x8: usize,
        cbf_inc: Option<usize>,
    ) -> Result<bool, Error> {
        let ResidualOffsets {
            cbf: cbf_base,
            sig: sig_base,
            last: last_base,
            level: level_base,
        } = residual_offsets(ctx_block_cat, field);
        if let Some(inc) = cbf_inc
            && !self.decision(cbf_base + inc)?
        {
            return Ok(false);
        }
        let mut sig = [false; 64];
        let mut num_coeff = coeff_level.len();
        let mut i = 0;
        while i + 1 < num_coeff {
            let (sig_inc, last_inc) = sig_last_inc(ctx_block_cat, field, num_c8x8, i);
            if self.decision(sig_base + sig_inc)? {
                sig[i] = true;
                if self.decision(last_base + last_inc)? {
                    num_coeff = i + 1;
                }
            }
            i += 1;
        }
        sig[num_coeff - 1] = true;
        let max_gt1 = if ctx_block_cat == 3 { 3 } else { 4 };
        let mut num_eq1 = 0usize;
        let mut num_gt1 = 0usize;
        for idx in (0..num_coeff).rev() {
            if !sig[idx] {
                continue;
            }
            let level_minus1 =
                self.coeff_abs_level_minus1(level_base, max_gt1, num_eq1, num_gt1)?;
            if level_minus1 == 0 {
                num_eq1 += 1;
            } else {
                num_gt1 += 1;
            }
            let sign = self.bypass()?;
            let abs = level_minus1
                .checked_add(1)
                .and_then(|v| i32::try_from(v).ok())
                .ok_or(Error::Invalid("9.3.2.3: coeff_abs_level_minus1 overflow"))?;
            coeff_level[idx] = if sign { -abs } else { abs };
        }
        Ok(true)
    }

    fn coeff_abs_level_minus1(
        &mut self,
        level_base: usize,
        max_gt1: usize,
        num_eq1: usize,
        num_gt1: usize,
    ) -> Result<u32, Error> {
        let inc0 = if num_gt1 != 0 {
            0
        } else {
            (1 + num_eq1).min(4)
        };
        if !self.decision(level_base + inc0)? {
            return Ok(0);
        }
        let inc_rest = 5 + num_gt1.min(max_gt1);
        let mut prefix = 1u32;
        while prefix < 14 {
            if !self.decision(level_base + inc_rest)? {
                return Ok(prefix);
            }
            prefix += 1;
        }
        14u32
            .checked_add(self.uegk_suffix(0)?)
            .ok_or(Error::Invalid("9.3.2.3: coeff_abs_level_minus1 overflow"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ResidualOffsets {
    cbf: usize,
    sig: usize,
    last: usize,
    level: usize,
}

fn residual_offsets(ctx_block_cat: usize, field: bool) -> ResidualOffsets {
    let cat_cbf = usize::from(CTX_IDX_BLOCK_CAT_OFFSET[0][ctx_block_cat]);
    let cat_sig = usize::from(CTX_IDX_BLOCK_CAT_OFFSET[1][ctx_block_cat]);
    let cat_last = usize::from(CTX_IDX_BLOCK_CAT_OFFSET[2][ctx_block_cat]);
    let cat_lvl = usize::from(CTX_IDX_BLOCK_CAT_OFFSET[3][ctx_block_cat]);
    let base = match ctx_block_cat {
        0..=4 => ResidualOffsets {
            cbf: 85,
            sig: if field { 277 } else { 105 },
            last: if field { 338 } else { 166 },
            level: 227,
        },
        5 => ResidualOffsets {
            cbf: 1012,
            sig: if field { 436 } else { 402 },
            last: if field { 451 } else { 417 },
            level: 426,
        },
        6..=8 => ResidualOffsets {
            cbf: 460,
            sig: if field { 776 } else { 484 },
            last: if field { 864 } else { 572 },
            level: 952,
        },
        9 => ResidualOffsets {
            cbf: 1012,
            sig: if field { 675 } else { 660 },
            last: if field { 699 } else { 690 },
            level: 708,
        },
        10..=12 => ResidualOffsets {
            cbf: 472,
            sig: if field { 820 } else { 528 },
            last: if field { 908 } else { 616 },
            level: 982,
        },
        _ => ResidualOffsets {
            cbf: 1012,
            sig: if field { 733 } else { 718 },
            last: if field { 757 } else { 748 },
            level: 766,
        },
    };
    ResidualOffsets {
        cbf: base.cbf + cat_cbf,
        sig: base.sig + cat_sig,
        last: base.last + cat_last,
        level: base.level + cat_lvl,
    }
}

fn sig_last_inc(
    ctx_block_cat: usize,
    field: bool,
    num_c8x8: usize,
    level_list_idx: usize,
) -> (usize, usize) {
    match ctx_block_cat {
        3 => {
            let inc = (level_list_idx / num_c8x8).min(2);
            (inc, inc)
        }
        5 | 9 | 13 => {
            let row = CTX_IDX_INC_8X8[level_list_idx];
            (usize::from(row[usize::from(field)]), usize::from(row[2]))
        }
        _ => (level_list_idx, level_list_idx),
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::{Cabac, Engine, ResidualOffsets, init_contexts, residual_offsets};
    use crate::h264::rbsp::Rbsp;
    use crate::h264::slice::SliceType;
    use crate::h264::tables_defs::{RANGE_TAB_LPS, TRANS_IDX_LPS, TRANS_IDX_MPS};

    struct Encoder {
        low: u32,
        range: u32,
        outstanding: u32,
        first_bit: bool,
        bits: Vec<u8>,
        contexts: [u8; 1024],
    }

    impl Encoder {
        fn new(slice_type: SliceType, cabac_init_idc: Option<u8>, slice_qp_y: i32) -> Self {
            let mut contexts = [0u8; 1024];
            init_contexts(&mut contexts, slice_type, cabac_init_idc, slice_qp_y);
            Self {
                low: 0,
                range: 510,
                outstanding: 0,
                first_bit: true,
                bits: Vec::new(),
                contexts,
            }
        }

        fn put_bit(&mut self, bit: u8) {
            if self.first_bit {
                self.first_bit = false;
            } else {
                self.bits.push(bit);
            }
            while self.outstanding > 0 {
                self.bits.push(1 - bit);
                self.outstanding -= 1;
            }
        }

        fn renorm_e(&mut self) {
            while self.range < 256 {
                if self.low < 256 {
                    self.put_bit(0);
                } else if self.low >= 512 {
                    self.low -= 512;
                    self.put_bit(1);
                } else {
                    self.low -= 256;
                    self.outstanding += 1;
                }
                self.range <<= 1;
                self.low <<= 1;
            }
        }

        fn encode_decision(&mut self, ctx_idx: usize, bin: bool) {
            let ctx = &mut self.contexts[ctx_idx];
            let p_state = usize::from(*ctx >> 1);
            let mut mps = *ctx & 1;
            let q = ((self.range >> 6) & 3) as usize;
            let lps = u32::from(RANGE_TAB_LPS[p_state][q]);
            self.range -= lps;
            let next = if u8::from(bin) != mps {
                self.low += self.range;
                self.range = lps;
                if p_state == 0 {
                    mps = 1 - mps;
                }
                TRANS_IDX_LPS[p_state]
            } else {
                TRANS_IDX_MPS[p_state]
            };
            *ctx = (next << 1) | mps;
            self.renorm_e();
        }

        fn encode_bypass(&mut self, bin: bool) {
            self.low <<= 1;
            if bin {
                self.low += self.range;
            }
            if self.low >= 1024 {
                self.put_bit(1);
                self.low -= 1024;
            } else if self.low < 512 {
                self.put_bit(0);
            } else {
                self.low -= 512;
                self.outstanding += 1;
            }
        }

        fn encode_terminate(&mut self, bin: bool) {
            self.range -= 2;
            if bin {
                self.low += self.range;
                self.range = 2;
                self.renorm_e();
                self.put_bit(((self.low >> 9) & 1) as u8);
                let tail = ((self.low >> 7) & 3) | 1;
                self.bits.push(((tail >> 1) & 1) as u8);
                self.bits.push((tail & 1) as u8);
            } else {
                self.renorm_e();
            }
        }

        fn finish(self) -> Vec<u8> {
            self.bits
                .chunks(8)
                .map(|c| {
                    c.iter()
                        .enumerate()
                        .fold(0u8, |acc, (i, &b)| acc | (b << (7 - i)))
                })
                .collect()
        }
    }

    #[test]
    fn context_init_matches_equation_9_5() {
        let mut contexts = [0u8; 1024];
        init_contexts(&mut contexts, SliceType::I, None, 26);
        assert_eq!(contexts[0], 46 << 1);
        assert_eq!(contexts[2], (14 << 1) | 1);
        init_contexts(&mut contexts, SliceType::I, None, -12);
        let mut zero = [0u8; 1024];
        init_contexts(&mut zero, SliceType::I, None, 0);
        assert_eq!(contexts, zero);
    }

    #[test]
    fn residual_context_offsets_stay_within_table_9_11() {
        for cat in 0..14 {
            for field in [false, true] {
                let offsets = residual_offsets(cat, field);
                assert!(offsets.cbf + 3 < 1024);
                assert!(offsets.sig < 1024);
                assert!(offsets.last < 1024);
                assert!(offsets.level + 8 < 1024);
            }
        }
        assert_eq!(
            residual_offsets(5, false),
            ResidualOffsets {
                cbf: 1012,
                sig: 402,
                last: 417,
                level: 426,
            }
        );
        assert_eq!(
            residual_offsets(9, true),
            ResidualOffsets {
                cbf: 1016,
                sig: 675,
                last: 699,
                level: 708,
            }
        );
        assert_eq!(
            residual_offsets(13, false),
            ResidualOffsets {
                cbf: 1020,
                sig: 718,
                last: 748,
                level: 766,
            }
        );
    }

    #[test]
    fn arithmetic_engine_round_trips_decisions_bypass_and_terminate() {
        let mut enc = Encoder::new(SliceType::P, Some(1), 24);
        let seq = [
            (14, true),
            (14, false),
            (15, true),
            (17, false),
            (40, true),
            (40, true),
            (40, false),
        ];
        for &(ctx, bin) in &seq {
            enc.encode_decision(ctx, bin);
        }
        let bypasses = [true, false, false, true, true, false, true];
        for &b in &bypasses {
            enc.encode_bypass(b);
        }
        enc.encode_terminate(false);
        enc.encode_decision(68, true);
        enc.encode_terminate(true);
        let bytes = enc.finish();

        let mut rbsp = Rbsp::new(&bytes).unwrap();
        let mut engine = Engine::new(&mut rbsp).unwrap();
        let mut contexts = [0u8; 1024];
        init_contexts(&mut contexts, SliceType::P, Some(1), 24);
        let mut cabac = Cabac {
            engine: &mut engine,
            contexts: &mut contexts,
            rbsp: &mut rbsp,
        };
        for &(ctx, expected) in &seq {
            assert_eq!(cabac.decision(ctx).unwrap(), expected);
        }
        for &expected in &bypasses {
            assert_eq!(cabac.bypass().unwrap(), expected);
        }
        assert!(!cabac.terminate().unwrap());
        assert!(cabac.prev_intra_pred_mode_flag().unwrap());
        assert!(cabac.terminate().unwrap());
        assert_eq!(rbsp.cabac_slice_trailing_bits(), Ok(()));
    }
}
