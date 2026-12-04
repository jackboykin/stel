use super::super::Error;
use super::slice::SliceType;
use super::tables_defs::{MB_TYPE_B, MB_TYPE_INTRA_16X16, MB_TYPE_P, SUB_MB_TYPE_B, SUB_MB_TYPE_P};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PredMode {
    L0,
    L1,
    Bi,
}

impl PredMode {
    fn of(code: u8) -> Option<Self> {
        [Self::L0, Self::L1, Self::Bi]
            .get(usize::from(code))
            .copied()
    }

    pub fn uses(self, list: usize) -> bool {
        self != [Self::L1, Self::L0][list]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MbType {
    INxN,
    I16x16 {
        intra16x16_pred_mode: u8,
    },
    IPcm,
    Si,
    Inter {
        width: u8,
        height: u8,
        pred_mode: [PredMode; 2],
    },
    Inter8x8,
    P8x8ref0,
    BDirect16x16,
    PSkip,
    BSkip,
}

impl MbType {
    pub fn is_intra(self) -> bool {
        matches!(
            self,
            Self::INxN | Self::I16x16 { .. } | Self::IPcm | Self::Si
        )
    }

    pub fn has_sub_macroblocks(self) -> bool {
        matches!(self, Self::Inter8x8 | Self::P8x8ref0)
    }

    fn inter(row: [u8; 5]) -> Self {
        let [num_mb_part, first, second, width, height] = row;
        match (PredMode::of(first), PredMode::of(second), num_mb_part) {
            (Some(first), second, 1 | 2) => Self::Inter {
                width,
                height,
                pred_mode: [first, second.unwrap_or(first)],
            },
            (None, _, 4) => Self::Inter8x8,
            _ => Self::BDirect16x16,
        }
    }

    pub(super) fn of(slice_type: SliceType, mb_type: u32) -> Result<(Self, u8), Error> {
        let mb_type = mb_type as usize;
        let intra = match slice_type {
            SliceType::I => 0,
            SliceType::Si if mb_type == 0 => return Ok((Self::Si, 0)),
            SliceType::Si => 1,
            SliceType::P | SliceType::Sp if mb_type == 4 => return Ok((Self::P8x8ref0, 0)),
            SliceType::P | SliceType::Sp => match MB_TYPE_P.get(mb_type) {
                Some(&row) => return Ok((Self::inter(row), 0)),
                None => MB_TYPE_P.len(),
            },
            SliceType::B => match MB_TYPE_B.get(mb_type) {
                Some(&row) => return Ok((Self::inter(row), 0)),
                None => MB_TYPE_B.len(),
            },
        };
        match mb_type - intra {
            0 => Ok((Self::INxN, 0)),
            i @ 1..=24 => {
                let [intra16x16_pred_mode, chroma, luma] = MB_TYPE_INTRA_16X16[i - 1];
                let mb_type = Self::I16x16 {
                    intra16x16_pred_mode,
                };
                Ok((mb_type, luma | chroma << 4))
            }
            25 => Ok((Self::IPcm, 0)),
            _ => Err(Error::Invalid(
                "7.4.5: mb_type is over what the slice type has",
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubMbType {
    pub num_sub_mb_part: u8,
    pub pred_mode: Option<PredMode>,
    pub width: u8,
    pub height: u8,
}

impl SubMbType {
    pub const DIRECT: Self = Self {
        num_sub_mb_part: 4,
        pred_mode: None,
        width: 4,
        height: 4,
    };

    pub(super) fn of(slice_type: SliceType, sub_mb_type: u32) -> Result<Self, Error> {
        let table: &[[u8; 4]] = match slice_type {
            SliceType::B => &SUB_MB_TYPE_B,
            _ => &SUB_MB_TYPE_P,
        };
        let &[num_sub_mb_part, pred_mode, width, height] = table.get(sub_mb_type as usize).ok_or(
            Error::Invalid("7.4.5.2: sub_mb_type is over what the macroblock type has"),
        )?;
        Ok(Self {
            num_sub_mb_part,
            pred_mode: PredMode::of(pred_mode),
            width,
            height,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Macroblock {
    pub mb_type: MbType,
    pub mb_field_decoding_flag: bool,
    pub transform_size_8x8_flag: bool,
    pub coded_block_pattern: u8,
    pub mb_qp_delta: i8,
    pub rem_intra_pred_mode: [Option<u8>; 16],
    pub intra_chroma_pred_mode: u8,
    pub sub_mb_type: [SubMbType; 4],
    pub ref_idx: [[u8; 4]; 2],
    pub mvd: [[[[i16; 2]; 4]; 4]; 2],
    pub pcm_sample_luma: [u16; 256],
    pub pcm_sample_chroma: [u16; 512],
    pub dc: [[i32; 16]; 3],
    pub levels: [[[i32; 16]; 16]; 3],
}

impl Default for Macroblock {
    fn default() -> Self {
        Self {
            mb_type: MbType::PSkip,
            mb_field_decoding_flag: false,
            transform_size_8x8_flag: false,
            coded_block_pattern: 0,
            mb_qp_delta: 0,
            rem_intra_pred_mode: [None; 16],
            intra_chroma_pred_mode: 0,
            sub_mb_type: [SubMbType::DIRECT; 4],
            ref_idx: [[0; 4]; 2],
            mvd: [[[[0; 2]; 4]; 4]; 2],
            pcm_sample_luma: [0; 256],
            pcm_sample_chroma: [0; 512],
            dc: [[0; 16]; 3],
            levels: [[[0; 16]; 16]; 3],
        }
    }
}

impl Macroblock {
    pub fn coded_block_pattern_luma(&self) -> u8 {
        self.coded_block_pattern % 16
    }

    pub fn coded_block_pattern_chroma(&self) -> u8 {
        self.coded_block_pattern / 16
    }
}

#[cfg(test)]
mod tests {
    use super::super::slice::SliceType;
    use super::{MbType, PredMode, SubMbType};

    #[test]
    fn a_type_is_its_row_of_its_slice_types_table() {
        let of = |slice_type, mb_type| MbType::of(slice_type, mb_type).unwrap();
        assert_eq!(of(SliceType::I, 0), (MbType::INxN, 0));
        let i_16x16_2_1_1 = MbType::I16x16 {
            intra16x16_pred_mode: 2,
        };
        assert_eq!(of(SliceType::I, 19), (i_16x16_2_1_1, 0x1f));
        assert_eq!(of(SliceType::I, 25), (MbType::IPcm, 0));
        assert!(MbType::of(SliceType::I, 26).is_err());
        assert_eq!(of(SliceType::Si, 0), (MbType::Si, 0));
        assert_eq!(of(SliceType::Si, 20), (i_16x16_2_1_1, 0x1f));
        assert_eq!(of(SliceType::P, 24), (i_16x16_2_1_1, 0x1f));
        assert_eq!(of(SliceType::B, 42), (i_16x16_2_1_1, 0x1f));
        assert!(MbType::of(SliceType::B, 49).is_err());

        let p_l0_l0_8x16 = MbType::Inter {
            width: 8,
            height: 16,
            pred_mode: [PredMode::L0; 2],
        };
        assert_eq!(of(SliceType::Sp, 2), (p_l0_l0_8x16, 0));
        assert_eq!(of(SliceType::P, 3), (MbType::Inter8x8, 0));
        assert_eq!(of(SliceType::P, 4), (MbType::P8x8ref0, 0));
        assert_eq!(of(SliceType::B, 0), (MbType::BDirect16x16, 0));
        let b_bi_16x16 = MbType::Inter {
            width: 16,
            height: 16,
            pred_mode: [PredMode::Bi; 2],
        };
        assert_eq!(of(SliceType::B, 3), (b_bi_16x16, 0));
        let b_l1_bi_16x8 = MbType::Inter {
            width: 16,
            height: 8,
            pred_mode: [PredMode::L1, PredMode::Bi],
        };
        assert_eq!(of(SliceType::B, 14), (b_l1_bi_16x8, 0));
        assert_eq!(of(SliceType::B, 22), (MbType::Inter8x8, 0));
    }

    #[test]
    fn a_sub_macroblock_type_is_its_row() {
        let of = |slice_type, sub_mb_type| SubMbType::of(slice_type, sub_mb_type).unwrap();
        assert_eq!(of(SliceType::B, 0), SubMbType::DIRECT);
        let p_l0_8x4 = SubMbType {
            num_sub_mb_part: 2,
            pred_mode: Some(PredMode::L0),
            width: 8,
            height: 4,
        };
        assert_eq!(of(SliceType::P, 1), p_l0_8x4);
        let b_bi_4x4 = SubMbType {
            num_sub_mb_part: 4,
            pred_mode: Some(PredMode::Bi),
            width: 4,
            height: 4,
        };
        assert_eq!(of(SliceType::B, 12), b_bi_4x4);
        assert!(SubMbType::of(SliceType::P, 4).is_err());
        assert!(SubMbType::of(SliceType::B, 13).is_err());
        assert!(PredMode::Bi.uses(0) && PredMode::Bi.uses(1));
        assert!(PredMode::L0.uses(0) && !PredMode::L0.uses(1));
        assert!(!PredMode::L1.uses(0) && PredMode::L1.uses(1));
    }
}
