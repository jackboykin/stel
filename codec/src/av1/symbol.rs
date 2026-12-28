//! 8.2: symbol decoder, and the CDF state initialized by 6.8.2 and copied per
//! tile by 8.2.2.

use alloc::boxed::Box;

use super::super::Error;
use super::super::bits::Bits;
use super::cdf_defs as defaults;
use super::descriptor::floor_log2;

const EC_PROB_SHIFT: u32 = 6;
const EC_MIN_PROB: u32 = 4;

macro_rules! cdfs {
    ($q:ident: $($name:ident: $shape:ty = $default:expr,)*) => {
        #[derive(Clone)]
        pub(super) struct CdfState {
            $(pub(super) $name: $shape,)*
        }

        impl CdfState {
            fn new($q: usize) -> Box<Self> {
                Box::new(Self {
                    $($name: $default,)*
                })
            }

            pub(super) fn reset_counts(&mut self) {
                $(self.$name.zero_counts();)*
            }
        }
    };
}

cdfs! {
    q:
    intra_frame_y_mode: [[[u16; 14]; 5]; 5] = defaults::DEFAULT_INTRA_FRAME_Y_MODE_CDF,
    y_mode: [[u16; 14]; 4] = defaults::DEFAULT_Y_MODE_CDF,
    uv_mode_cfl_not_allowed: [[u16; 14]; 13] = defaults::DEFAULT_UV_MODE_CFL_NOT_ALLOWED_CDF,
    uv_mode_cfl_allowed: [[u16; 15]; 13] = defaults::DEFAULT_UV_MODE_CFL_ALLOWED_CDF,
    angle_delta: [[u16; 8]; 8] = defaults::DEFAULT_ANGLE_DELTA_CDF,
    intrabc: [u16; 3] = defaults::DEFAULT_INTRABC_CDF,
    partition_w8: [[u16; 5]; 4] = defaults::DEFAULT_PARTITION_W8_CDF,
    partition_w16: [[u16; 11]; 4] = defaults::DEFAULT_PARTITION_W16_CDF,
    partition_w32: [[u16; 11]; 4] = defaults::DEFAULT_PARTITION_W32_CDF,
    partition_w64: [[u16; 11]; 4] = defaults::DEFAULT_PARTITION_W64_CDF,
    partition_w128: [[u16; 9]; 4] = defaults::DEFAULT_PARTITION_W128_CDF,
    tx_8x8: [[u16; 3]; 3] = defaults::DEFAULT_TX_8X8_CDF,
    tx_16x16: [[u16; 4]; 3] = defaults::DEFAULT_TX_16X16_CDF,
    tx_32x32: [[u16; 4]; 3] = defaults::DEFAULT_TX_32X32_CDF,
    tx_64x64: [[u16; 4]; 3] = defaults::DEFAULT_TX_64X64_CDF,
    txfm_split: [[u16; 3]; 21] = defaults::DEFAULT_TXFM_SPLIT_CDF,
    filter_intra_mode: [u16; 6] = defaults::DEFAULT_FILTER_INTRA_MODE_CDF,
    filter_intra: [[u16; 3]; 22] = defaults::DEFAULT_FILTER_INTRA_CDF,
    segment_id: [[u16; 9]; 3] = defaults::DEFAULT_SEGMENT_ID_CDF,
    segment_id_predicted: [[u16; 3]; 3] = defaults::DEFAULT_SEGMENT_ID_PREDICTED_CDF,
    interp_filter: [[u16; 4]; 16] = defaults::DEFAULT_INTERP_FILTER_CDF,
    motion_mode: [[u16; 4]; 22] = defaults::DEFAULT_MOTION_MODE_CDF,
    new_mv: [[u16; 3]; 6] = defaults::DEFAULT_NEW_MV_CDF,
    zero_mv: [[u16; 3]; 2] = defaults::DEFAULT_ZERO_MV_CDF,
    ref_mv: [[u16; 3]; 6] = defaults::DEFAULT_REF_MV_CDF,
    compound_mode: [[u16; 9]; 8] = defaults::DEFAULT_COMPOUND_MODE_CDF,
    drl_mode: [[u16; 3]; 3] = defaults::DEFAULT_DRL_MODE_CDF,
    is_inter: [[u16; 3]; 4] = defaults::DEFAULT_IS_INTER_CDF,
    comp_mode: [[u16; 3]; 5] = defaults::DEFAULT_COMP_MODE_CDF,
    skip_mode: [[u16; 3]; 3] = defaults::DEFAULT_SKIP_MODE_CDF,
    skip: [[u16; 3]; 3] = defaults::DEFAULT_SKIP_CDF,
    comp_ref: [[[u16; 3]; 3]; 3] = defaults::DEFAULT_COMP_REF_CDF,
    comp_bwd_ref: [[[u16; 3]; 2]; 3] = defaults::DEFAULT_COMP_BWD_REF_CDF,
    single_ref: [[[u16; 3]; 6]; 3] = defaults::DEFAULT_SINGLE_REF_CDF,
    mv_joint: [[u16; 5]; 2] = [defaults::DEFAULT_MV_JOINT_CDF; 2],
    mv_class: [[[u16; 12]; 2]; 2] = [defaults::DEFAULT_MV_CLASS_CDF; 2],
    mv_class0_bit: [[[u16; 3]; 2]; 2] = [[defaults::DEFAULT_MV_CLASS0_BIT_CDF; 2]; 2],
    mv_fr: [[[u16; 5]; 2]; 2] = [defaults::DEFAULT_MV_FR_CDF; 2],
    mv_class0_fr: [[[[u16; 5]; 2]; 2]; 2] = [defaults::DEFAULT_MV_CLASS0_FR_CDF; 2],
    mv_class0_hp: [[[u16; 3]; 2]; 2] = [[defaults::DEFAULT_MV_CLASS0_HP_CDF; 2]; 2],
    mv_sign: [[[u16; 3]; 2]; 2] = [[defaults::DEFAULT_MV_SIGN_CDF; 2]; 2],
    mv_bit: [[[[u16; 3]; 10]; 2]; 2] = [[defaults::DEFAULT_MV_BIT_CDF; 2]; 2],
    mv_hp: [[[u16; 3]; 2]; 2] = [[defaults::DEFAULT_MV_HP_CDF; 2]; 2],
    palette_y_mode: [[[u16; 3]; 3]; 7] = defaults::DEFAULT_PALETTE_Y_MODE_CDF,
    palette_uv_mode: [[u16; 3]; 2] = defaults::DEFAULT_PALETTE_UV_MODE_CDF,
    palette_y_size: [[u16; 8]; 7] = defaults::DEFAULT_PALETTE_Y_SIZE_CDF,
    palette_uv_size: [[u16; 8]; 7] = defaults::DEFAULT_PALETTE_UV_SIZE_CDF,
    palette_size_2_y_color: [[u16; 3]; 5] = defaults::DEFAULT_PALETTE_SIZE_2_Y_COLOR_CDF,
    palette_size_3_y_color: [[u16; 4]; 5] = defaults::DEFAULT_PALETTE_SIZE_3_Y_COLOR_CDF,
    palette_size_4_y_color: [[u16; 5]; 5] = defaults::DEFAULT_PALETTE_SIZE_4_Y_COLOR_CDF,
    palette_size_5_y_color: [[u16; 6]; 5] = defaults::DEFAULT_PALETTE_SIZE_5_Y_COLOR_CDF,
    palette_size_6_y_color: [[u16; 7]; 5] = defaults::DEFAULT_PALETTE_SIZE_6_Y_COLOR_CDF,
    palette_size_7_y_color: [[u16; 8]; 5] = defaults::DEFAULT_PALETTE_SIZE_7_Y_COLOR_CDF,
    palette_size_8_y_color: [[u16; 9]; 5] = defaults::DEFAULT_PALETTE_SIZE_8_Y_COLOR_CDF,
    palette_size_2_uv_color: [[u16; 3]; 5] = defaults::DEFAULT_PALETTE_SIZE_2_UV_COLOR_CDF,
    palette_size_3_uv_color: [[u16; 4]; 5] = defaults::DEFAULT_PALETTE_SIZE_3_UV_COLOR_CDF,
    palette_size_4_uv_color: [[u16; 5]; 5] = defaults::DEFAULT_PALETTE_SIZE_4_UV_COLOR_CDF,
    palette_size_5_uv_color: [[u16; 6]; 5] = defaults::DEFAULT_PALETTE_SIZE_5_UV_COLOR_CDF,
    palette_size_6_uv_color: [[u16; 7]; 5] = defaults::DEFAULT_PALETTE_SIZE_6_UV_COLOR_CDF,
    palette_size_7_uv_color: [[u16; 8]; 5] = defaults::DEFAULT_PALETTE_SIZE_7_UV_COLOR_CDF,
    palette_size_8_uv_color: [[u16; 9]; 5] = defaults::DEFAULT_PALETTE_SIZE_8_UV_COLOR_CDF,
    delta_q: [u16; 5] = defaults::DEFAULT_DELTA_Q_CDF,
    delta_lf: [u16; 5] = defaults::DEFAULT_DELTA_LF_CDF,
    delta_lf_multi: [[u16; 5]; 4] = [defaults::DEFAULT_DELTA_LF_CDF; 4],
    intra_tx_type_set1: [[[u16; 8]; 13]; 2] = defaults::DEFAULT_INTRA_TX_TYPE_SET1_CDF,
    intra_tx_type_set2: [[[u16; 6]; 13]; 3] = defaults::DEFAULT_INTRA_TX_TYPE_SET2_CDF,
    inter_tx_type_set1: [[u16; 17]; 2] = defaults::DEFAULT_INTER_TX_TYPE_SET1_CDF,
    inter_tx_type_set2: [u16; 13] = defaults::DEFAULT_INTER_TX_TYPE_SET2_CDF,
    inter_tx_type_set3: [[u16; 3]; 4] = defaults::DEFAULT_INTER_TX_TYPE_SET3_CDF,
    use_obmc: [[u16; 3]; 22] = defaults::DEFAULT_USE_OBMC_CDF,
    inter_intra: [[u16; 3]; 3] = defaults::DEFAULT_INTER_INTRA_CDF,
    comp_ref_type: [[u16; 3]; 5] = defaults::DEFAULT_COMP_REF_TYPE_CDF,
    cfl_sign: [u16; 9] = defaults::DEFAULT_CFL_SIGN_CDF,
    uni_comp_ref: [[[u16; 3]; 3]; 3] = defaults::DEFAULT_UNI_COMP_REF_CDF,
    wedge_inter_intra: [[u16; 3]; 22] = defaults::DEFAULT_WEDGE_INTER_INTRA_CDF,
    comp_group_idx: [[u16; 3]; 6] = defaults::DEFAULT_COMP_GROUP_IDX_CDF,
    compound_idx: [[u16; 3]; 6] = defaults::DEFAULT_COMPOUND_IDX_CDF,
    compound_type: [[u16; 3]; 22] = defaults::DEFAULT_COMPOUND_TYPE_CDF,
    inter_intra_mode: [[u16; 5]; 3] = defaults::DEFAULT_INTER_INTRA_MODE_CDF,
    wedge_index: [[u16; 17]; 22] = defaults::DEFAULT_WEDGE_INDEX_CDF,
    cfl_alpha: [[u16; 17]; 6] = defaults::DEFAULT_CFL_ALPHA_CDF,
    use_wiener: [u16; 3] = defaults::DEFAULT_USE_WIENER_CDF,
    use_sgrproj: [u16; 3] = defaults::DEFAULT_USE_SGRPROJ_CDF,
    restoration_type: [u16; 4] = defaults::DEFAULT_RESTORATION_TYPE_CDF,
    txb_skip: [[[u16; 3]; 13]; 5] = defaults::DEFAULT_TXB_SKIP_CDF[q],
    eob_pt_16: [[[u16; 6]; 2]; 2] = defaults::DEFAULT_EOB_PT_16_CDF[q],
    eob_pt_32: [[[u16; 7]; 2]; 2] = defaults::DEFAULT_EOB_PT_32_CDF[q],
    eob_pt_64: [[[u16; 8]; 2]; 2] = defaults::DEFAULT_EOB_PT_64_CDF[q],
    eob_pt_128: [[[u16; 9]; 2]; 2] = defaults::DEFAULT_EOB_PT_128_CDF[q],
    eob_pt_256: [[[u16; 10]; 2]; 2] = defaults::DEFAULT_EOB_PT_256_CDF[q],
    eob_pt_512: [[u16; 11]; 2] = defaults::DEFAULT_EOB_PT_512_CDF[q],
    eob_pt_1024: [[u16; 12]; 2] = defaults::DEFAULT_EOB_PT_1024_CDF[q],
    eob_extra: [[[[u16; 3]; 9]; 2]; 5] = defaults::DEFAULT_EOB_EXTRA_CDF[q],
    dc_sign: [[[u16; 3]; 3]; 2] = defaults::DEFAULT_DC_SIGN_CDF[q],
    coeff_base_eob: [[[[u16; 4]; 4]; 2]; 5] = defaults::DEFAULT_COEFF_BASE_EOB_CDF[q],
    coeff_base: [[[[u16; 5]; 42]; 2]; 5] = defaults::DEFAULT_COEFF_BASE_CDF[q],
    coeff_br: [[[[u16; 5]; 21]; 2]; 5] = defaults::DEFAULT_COEFF_BR_CDF[q],
}

trait Counted {
    fn zero_counts(&mut self);
}

impl<const N: usize> Counted for [u16; N] {
    fn zero_counts(&mut self) {
        self[N - 1] = 0;
    }
}

impl<T: Counted, const N: usize> Counted for [T; N] {
    fn zero_counts(&mut self) {
        self.iter_mut().for_each(T::zero_counts);
    }
}

impl CdfState {
    pub(super) fn init_default(base_q_idx: i32) -> Box<Self> {
        Self::new(coeff_cdf_ctx(base_q_idx))
    }

    /// 8.2.2: tile copy of the frame CDFs, with `TileIntraFrameYModeCdf` reset.
    pub(super) fn tile_copy(&self) -> Box<Self> {
        let mut copy = Box::new(self.clone());
        copy.intra_frame_y_mode = defaults::DEFAULT_INTRA_FRAME_Y_MODE_CDF;
        copy
    }
}

fn coeff_cdf_ctx(base_q_idx: i32) -> usize {
    if base_q_idx <= 20 {
        0
    } else if base_q_idx <= 60 {
        1
    } else if base_q_idx <= 120 {
        2
    } else {
        3
    }
}

/// 8.2: arithmetic symbol decoder for one tile.
pub(super) struct SymbolDecoder<'a> {
    data: &'a [u8],
    bits: Bits<'a>,
    symbol_value: u32,
    symbol_range: u32,
    symbol_max_bits: isize,
    disable_cdf_update: bool,
}

impl<'a> SymbolDecoder<'a> {
    /// 8.2.2
    pub(super) fn init_symbol(data: &'a [u8], disable_cdf_update: bool) -> Result<Self, Error> {
        let mut bits = Bits::new(data);
        let total_bits = data.len() * 8;
        let num_bits = total_bits.min(15) as u32;
        let buf = bits.f(num_bits)?;
        let padded_buf = buf << (15 - num_bits);
        let symbol_value = ((1u32 << 15) - 1) ^ padded_buf;
        let symbol_range = 1u32 << 15;
        let symbol_max_bits = total_bits as isize - 15;
        Ok(Self {
            data,
            bits,
            symbol_value,
            symbol_range,
            symbol_max_bits,
            disable_cdf_update,
        })
    }

    /// 8.2.6
    pub(super) fn read_symbol(&mut self, cdf: &mut [u16]) -> Result<usize, Error> {
        let n = cdf.len() - 1;
        let mut cur = self.symbol_range;
        let mut symbol = 0usize;
        let prev;
        loop {
            let last = cur;
            let f = (1u32 << 15) - u32::from(cdf[symbol]);
            cur = ((self.symbol_range >> 8) * (f >> EC_PROB_SHIFT)) >> (7 - EC_PROB_SHIFT);
            cur += EC_MIN_PROB * (n - symbol - 1) as u32;
            if self.symbol_value >= cur {
                prev = last;
                break;
            }
            symbol += 1;
        }
        self.symbol_range = prev - cur;
        self.symbol_value -= cur;
        self.renormalize()?;
        if !self.disable_cdf_update {
            let count = cdf[n];
            let rate =
                3 + u32::from(count > 15) + u32::from(count > 31) + floor_log2(n as u32).min(2);
            let mut tmp = 0u32;
            for (i, entry) in cdf.iter_mut().enumerate().take(n - 1) {
                if i == symbol {
                    tmp = 1u32 << 15;
                }
                let v = u32::from(*entry);
                *entry = if tmp < v {
                    (v - ((v - tmp) >> rate)) as u16
                } else {
                    (v + ((tmp - v) >> rate)) as u16
                };
            }
            if cdf[n] < 32 {
                cdf[n] += 1;
            }
        }
        Ok(symbol)
    }

    /// 8.2.3
    pub(super) fn read_bool(&mut self) -> Result<bool, Error> {
        let mut cdf = [1u16 << 14, 1u16 << 15, 0];
        let saved = self.disable_cdf_update;
        self.disable_cdf_update = true;
        let sym = self.read_symbol(&mut cdf)?;
        self.disable_cdf_update = saved;
        Ok(sym != 0)
    }

    /// 8.2.5 (`L(n)`)
    pub(super) fn read_literal(&mut self, n: u32) -> Result<u32, Error> {
        let mut x = 0u32;
        for _ in 0..n {
            x = (x << 1) | u32::from(self.read_bool()?);
        }
        Ok(x)
    }

    /// 4.10.10 (`NS(n)`)
    pub(super) fn read_ns(&mut self, n: u32) -> Result<u32, Error> {
        super::descriptor::read_ns(n, |bits| self.read_literal(bits))
    }

    /// 8.2.4
    pub(super) fn exit_symbol(&mut self) -> Result<(), Error> {
        if self.symbol_max_bits < -14 {
            return Err(Error::Invalid("8.2.4: SymbolMaxBits is below -14"));
        }
        let back = 15usize.min((self.symbol_max_bits + 15) as usize);
        let trailing_bit_pos = self.bits.position() - back;
        let padding_end_pos = self.bits.position() + self.symbol_max_bits.max(0) as usize;
        if !bit_at(self.data, trailing_bit_pos) {
            return Err(Error::Invalid("8.2.4: trailing bit is 0"));
        }
        for pos in (trailing_bit_pos + 1)..padding_end_pos {
            if bit_at(self.data, pos) {
                return Err(Error::Invalid("8.2.4: trailing padding bit is 1"));
            }
        }
        Ok(())
    }

    fn renormalize(&mut self) -> Result<(), Error> {
        let bits = 15 - floor_log2(self.symbol_range);
        if bits == 0 {
            return Ok(());
        }
        self.symbol_range <<= bits;
        let num_bits = bits.min(self.symbol_max_bits.max(0) as u32);
        let new_data = self.bits.f(num_bits)?;
        let padded_data = new_data << (bits - num_bits);
        self.symbol_value = padded_data ^ (((self.symbol_value + 1) << bits) - 1);
        self.symbol_max_bits -= bits as isize;
        Ok(())
    }
}

fn bit_at(data: &[u8], pos: usize) -> bool {
    (data[pos / 8] >> (7 - (pos & 7))) & 1 != 0
}
