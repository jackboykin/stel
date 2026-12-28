use super::super::Error;
use super::rbsp::Rbsp;
use super::tables_defs;

static COEFF_TOKEN: [Code; 6] = codes(&tables_defs::COEFF_TOKEN);
static TOTAL_ZEROS: [Code; 15] = codes(&tables_defs::TOTAL_ZEROS);
static TOTAL_ZEROS_CHROMA_DC_2X2: [Code; 3] = codes(&tables_defs::TOTAL_ZEROS_CHROMA_DC_2X2);
static TOTAL_ZEROS_CHROMA_DC_2X4: [Code; 7] = codes(&tables_defs::TOTAL_ZEROS_CHROMA_DC_2X4);
static RUN_BEFORE: [Code; 7] = codes(&tables_defs::RUN_BEFORE);

#[derive(Clone, Copy)]
pub(super) struct Code {
    pub zeros: [(u8, u8); 17],
    pub words: [(u8, u8); 96],
}

const fn codes<const VALUES: usize, const N: usize>(words: &[[u32; VALUES]; N]) -> [Code; N] {
    let mut all = [Code {
        zeros: [(0, 0); 17],
        words: [(0, 0); 96],
    }; N];
    let mut at = 0;
    while at < N {
        all[at] = code(&words[at]);
        at += 1;
    }
    all
}

struct Word {
    length: usize,
    zeros: usize,
    past: usize,
    bits: usize,
}

impl Word {
    const fn new(word: u32) -> Self {
        let length = word.ilog2() as usize;
        let bits = word as usize ^ (1 << length);
        let Some(past) = bits.checked_ilog2() else {
            return Self {
                length,
                zeros: length,
                past: 0,
                bits: 0,
            };
        };
        let past = past as usize;
        Self {
            length,
            zeros: length - past - 1,
            past,
            bits: bits ^ (1 << past),
        }
    }
}

const fn code(words: &[u32]) -> Code {
    let mut zeros = [(0u8, 0u8); 17];
    let mut value = 0;
    while value < words.len() {
        if words[value] != 0 {
            let word = Word::new(words[value]);
            if word.past > zeros[word.zeros].0 as usize {
                zeros[word.zeros].0 = word.past as u8;
            }
        }
        value += 1;
    }
    let mut count = 1;
    while count < zeros.len() {
        zeros[count].1 = zeros[count - 1].1 + (1 << zeros[count - 1].0);
        count += 1;
    }

    let mut read = [(0, 0); 96];
    let mut value = 0;
    while value < words.len() {
        if words[value] != 0 {
            let word = Word::new(words[value]);
            let last = if word.length == word.zeros {
                16
            } else {
                word.zeros
            };
            let mut count = word.zeros;
            while count <= last {
                let (choosing, first) = zeros[count];
                let free = choosing as usize - word.past;
                let mut fill = 0;
                while fill < 1 << free {
                    let at = first as usize + (word.bits << free) + fill;
                    read[at] = (word.length as u8, value as u8);
                    fill += 1;
                }
                count += 1;
            }
        }
        value += 1;
    }
    Code { zeros, words: read }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CoeffTokenCode {
    Neighbours(u8),
    ChromaDc2x2,
    ChromaDc2x4,
}

pub(super) fn residual_block_cavlc(
    rbsp: &mut Rbsp,
    coeff_level: &mut [i32],
    n_c: CoeffTokenCode,
    max_level_prefix: u32,
) -> Result<u8, Error> {
    let max_num_coeff = coeff_level.len();
    coeff_level.fill(0);
    let column = match n_c {
        CoeffTokenCode::Neighbours(0..2) => 0,
        CoeffTokenCode::Neighbours(2..4) => 1,
        CoeffTokenCode::Neighbours(4..8) => 2,
        CoeffTokenCode::Neighbours(8..) => 3,
        CoeffTokenCode::ChromaDc2x2 => 4,
        CoeffTokenCode::ChromaDc2x4 => 5,
    };
    let coeff_token = rbsp.ce(&COEFF_TOKEN[column])?;
    let (trailing_ones, total_coeff) = (usize::from(coeff_token % 4), usize::from(coeff_token / 4));
    if total_coeff > max_num_coeff {
        return Err(Error::Invalid(
            "9.2.1: TotalCoeff( coeff_token ) is 16 in a block of 15",
        ));
    }
    if total_coeff == 0 {
        return Ok(0);
    }

    let mut level_val = [0i32; 16];
    let mut suffix_length = u32::from(total_coeff > 10 && trailing_ones < 3);
    for (i, level_val) in level_val[..total_coeff].iter_mut().enumerate() {
        if i < trailing_ones {
            let trailing_ones_sign_flag = rbsp.flag()?;
            *level_val = 1 - 2 * i32::from(trailing_ones_sign_flag);
            continue;
        }
        let mut level_prefix = 0;
        while !rbsp.flag()? {
            level_prefix += 1;
            if level_prefix > max_level_prefix {
                return Err(Error::Invalid(
                    "9.2.2.1: level_prefix is over what the profile and the bit depth allow",
                ));
            }
        }
        let level_suffix_size = match level_prefix {
            14 if suffix_length == 0 => 4,
            15.. => level_prefix - 3,
            _ => suffix_length,
        };
        let level_suffix = rbsp.u(level_suffix_size)?;
        let mut level_code = ((level_prefix.min(15) << suffix_length) + level_suffix) as i32;
        if level_prefix >= 15 && suffix_length == 0 {
            level_code += 15;
        }
        if level_prefix >= 16 {
            level_code += (1 << (level_prefix - 3)) - 4096;
        }
        if i == trailing_ones && trailing_ones < 3 {
            level_code += 2;
        }
        *level_val = if level_code % 2 == 0 {
            (level_code + 2) >> 1
        } else {
            (-level_code - 1) >> 1
        };
        if suffix_length == 0 {
            suffix_length = 1;
        }
        if level_val.abs() > 3 << (suffix_length - 1) && suffix_length < 6 {
            suffix_length += 1;
        }
    }

    let mut zeros_left = 0;
    if total_coeff < max_num_coeff {
        let tz_vlc_index = total_coeff - 1;
        let total_zeros = rbsp.ce(match max_num_coeff {
            4 => &TOTAL_ZEROS_CHROMA_DC_2X2[tz_vlc_index],
            8 => &TOTAL_ZEROS_CHROMA_DC_2X4[tz_vlc_index],
            _ => &TOTAL_ZEROS[tz_vlc_index],
        })?;
        zeros_left = usize::from(total_zeros);
        if total_coeff + zeros_left > max_num_coeff {
            return Err(Error::Invalid(
                "9.2.3: total_zeros is 16 less TotalCoeff( coeff_token ) in a block of 15",
            ));
        }
    }
    let mut coeff_num = total_coeff + zeros_left;
    for &level_val in &level_val[..total_coeff - 1] {
        coeff_num -= 1;
        coeff_level[coeff_num] = level_val;
        if zeros_left > 0 {
            let run_before = usize::from(rbsp.ce(&RUN_BEFORE[zeros_left.min(7) - 1])?);
            if run_before > zeros_left {
                return Err(Error::Invalid("9.2.3: run_before is over zerosLeft"));
            }
            zeros_left -= run_before;
            coeff_num -= run_before;
        }
    }
    coeff_level[zeros_left] = level_val[total_coeff - 1];
    Ok(total_coeff as u8)
}

#[cfg(test)]
mod tests {
    use super::super::rbsp::{Rbsp, payload};
    use super::{
        COEFF_TOKEN, Code, CoeffTokenCode, RUN_BEFORE, TOTAL_ZEROS, TOTAL_ZEROS_CHROMA_DC_2X2,
        TOTAL_ZEROS_CHROMA_DC_2X4, residual_block_cavlc, tables_defs,
    };
    use crate::Error;

    fn block(bits: &str, n_c: CoeffTokenCode, max_num_coeff: usize) -> Result<[i32; 16], Error> {
        let payload = payload(bits);
        let mut rbsp = Rbsp::new(&payload)?;
        let mut coeff_level = [0; 16];
        residual_block_cavlc(&mut rbsp, &mut coeff_level[..max_num_coeff], n_c, 15)?;
        rbsp.rbsp_trailing_bits()?;
        Ok(coeff_level)
    }

    #[test]
    fn every_word_is_read_back() {
        fn hold<const VALUES: usize>(words: &[[u32; VALUES]], codes: &[Code]) {
            for (words, code) in words.iter().zip(codes) {
                for (value, word) in words.iter().enumerate().filter(|(_, word)| **word != 0) {
                    for after in ["0", "1"] {
                        let bits = alloc::format!("{word:b}{}", after.repeat(16));
                        let payload = payload(&bits[1..]);
                        assert_eq!(Rbsp::new(&payload).unwrap().ce(code), Ok(value as u8));
                    }
                }
            }
        }
        hold(&tables_defs::COEFF_TOKEN, &COEFF_TOKEN);
        hold(&tables_defs::TOTAL_ZEROS, &TOTAL_ZEROS);
        hold(
            &tables_defs::TOTAL_ZEROS_CHROMA_DC_2X2,
            &TOTAL_ZEROS_CHROMA_DC_2X2,
        );
        hold(
            &tables_defs::TOTAL_ZEROS_CHROMA_DC_2X4,
            &TOTAL_ZEROS_CHROMA_DC_2X4,
        );
        hold(&tables_defs::RUN_BEFORE, &RUN_BEFORE);
    }

    #[test]
    fn a_block_of_levels_and_runs() {
        let none = block("1", CoeffTokenCode::Neighbours(0), 16);
        assert_eq!(none, Ok([0; 16]));

        let levels = block(
            "0000100 0 1 1 1 0010 111 10 1 1 01",
            CoeffTokenCode::Neighbours(1),
            16,
        );
        let mut expected = [0; 16];
        expected[..8].copy_from_slice(&[0, 3, 0, 1, -1, -1, 0, 1]);
        assert_eq!(levels, Ok(expected));
    }

    #[test]
    fn what_a_block_may_not_hold() {
        let sixteen = block("0000000000000100", CoeffTokenCode::Neighbours(0), 15);
        assert!(matches!(sixteen, Err(Error::Invalid(rule)) if rule.starts_with("9.2.1")));
        let none = block("000000000000000", CoeffTokenCode::Neighbours(0), 16);
        assert!(matches!(none, Err(Error::Invalid(rule)) if rule.starts_with("9.2:")));
        let short = block("00001", CoeffTokenCode::Neighbours(0), 16);
        assert!(matches!(short, Err(Error::Invalid(rule)) if rule.starts_with("7.3")));
    }
}
