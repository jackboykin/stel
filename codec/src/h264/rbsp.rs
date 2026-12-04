use super::super::Error;
use super::super::bits::Bits;
use super::cavlc::Code;

pub(super) struct Rbsp<'a> {
    bits: Bits<'a>,
    stop: usize,
}

impl<'a> Rbsp<'a> {
    pub(super) fn new(data: &'a [u8]) -> Result<Self, Error> {
        let last = data
            .iter()
            .rposition(|&byte| byte != 0)
            .ok_or(Error::Invalid("7.3.2.11: no rbsp_stop_one_bit"))?;
        Ok(Self {
            bits: Bits::new(data),
            stop: last * 8 + 7 - data[last].trailing_zeros() as usize,
        })
    }

    pub(super) fn from(data: &'a [u8], position: usize) -> Result<Self, Error> {
        let mut rbsp = Self::new(data)?;
        if position > rbsp.stop {
            return Err(Error::Invalid(
                "7.3: the payload ends inside a syntax element",
            ));
        }
        rbsp.bits.skip(position);
        Ok(rbsp)
    }

    pub(super) fn position(&self) -> usize {
        self.bits.position()
    }

    pub(super) fn u(&mut self, n: u32) -> Result<u32, Error> {
        if self.bits.position() + n as usize > self.stop {
            return Err(Error::Invalid(
                "7.3: the payload ends inside a syntax element",
            ));
        }
        self.bits.f(n)
    }

    pub(super) fn flag(&mut self) -> Result<bool, Error> {
        Ok(self.u(1)? != 0)
    }

    pub(super) fn bytes(&mut self, n: usize) -> Result<&'a [u8], Error> {
        if !self.bits.position().is_multiple_of(8) || n > (self.stop - self.bits.position()) / 8 {
            return Err(Error::Invalid(
                "7.3: the payload ends inside a syntax element",
            ));
        }
        self.bits.take_bytes(n)
    }

    pub(super) fn ue(&mut self) -> Result<u32, Error> {
        let mut leading_zero_bits = 0;
        while !self.flag()? {
            leading_zero_bits += 1;
        }
        if leading_zero_bits > 31 {
            return Err(Error::Invalid("9.1: an Exp-Golomb code past 2^32 - 2"));
        }
        Ok((1 << leading_zero_bits) - 1 + self.u(leading_zero_bits)?)
    }

    pub(super) fn se(&mut self) -> Result<i32, Error> {
        let code_num = self.ue()?;
        let magnitude = code_num.div_ceil(2) as i32;
        Ok(if code_num % 2 == 1 {
            magnitude
        } else {
            -magnitude
        })
    }

    pub(super) fn te(&mut self, x: u32) -> Result<u32, Error> {
        if x > 1 {
            self.ue()
        } else {
            Ok(u32::from(!self.flag()?))
        }
    }

    pub(super) fn ce(&mut self, code: &Code) -> Result<u8, Error> {
        let next = self.bits.peek16();
        let zeros = next.leading_zeros() as usize;
        let (choosing, words) = code.zeros[zeros];
        let chosen = (u32::from(next) << (zeros + 1) & 0xffff) >> (16 - u32::from(choosing));
        let (length, value) = code.words[usize::from(words) + chosen as usize];
        if length == 0 {
            return Err(Error::Invalid("9.2: bits that are no code word"));
        }
        if self.bits.position() + usize::from(length) > self.stop {
            return Err(Error::Invalid(
                "7.3: the payload ends inside a syntax element",
            ));
        }
        self.bits.skip(length.into());
        Ok(value)
    }

    pub(super) fn byte_aligned(&self) -> bool {
        self.bits.position().is_multiple_of(8)
    }

    pub(super) fn more_rbsp_data(&self) -> bool {
        self.bits.position() < self.stop
    }

    pub(super) fn rbsp_trailing_bits(&mut self) -> Result<(), Error> {
        if self.more_rbsp_data() {
            return Err(Error::Invalid(
                "7.3.2.11: more data where rbsp_trailing_bits belongs",
            ));
        }
        if self.stop / 8 + 1 != self.bits.len() {
            return Err(Error::Invalid("7.3.2.11: bytes after rbsp_trailing_bits"));
        }
        Ok(())
    }

    pub(super) fn cabac_bits(&mut self, n: u32) -> Result<u32, Error> {
        self.bits.f(n)
    }

    pub(super) fn cabac_slice_trailing_bits(&mut self) -> Result<(), Error> {
        if self.bits.position() < self.stop {
            return Err(Error::Invalid(
                "7.3.2.10: more data after CABAC end_of_slice_flag",
            ));
        }
        let trailing_bytes = self.bits.len() - (self.stop / 8 + 1);
        if !trailing_bytes.is_multiple_of(2) {
            return Err(Error::Invalid(
                "7.3.2.10: odd zero byte after rbsp_trailing_bits",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) fn payload(bits: &str) -> alloc::vec::Vec<u8> {
    let bits: alloc::vec::Vec<u8> = bits
        .bytes()
        .filter(|bit| !bit.is_ascii_whitespace())
        .chain(*b"1")
        .map(|bit| bit - b'0')
        .collect();
    let byte = |byte: &[u8]| {
        byte.iter()
            .enumerate()
            .fold(0, |all, (i, bit)| all | bit << (7 - i))
    };
    bits.chunks(8).map(byte).collect()
}

#[cfg(test)]
mod tests {
    use super::Rbsp;

    #[test]
    fn exp_golomb_codes_by_table_9_2() {
        let mut rbsp = Rbsp::new(&[
            0b1010_0110,
            0b0100_0010,
            0b1001_1000,
            0b1110_0010,
            0b0010_0000,
        ])
        .unwrap();
        for code_num in 0..8 {
            assert_eq!(rbsp.ue(), Ok(code_num));
        }
        assert!(!rbsp.more_rbsp_data());
        assert_eq!(rbsp.rbsp_trailing_bits(), Ok(()));
        assert!(rbsp.flag().is_err());

        let mut rbsp = Rbsp::new(&[0b1010_0110, 0b0100_0010, 0b1100_0000]).unwrap();
        for value in [0, 1, -1, 2, -2] {
            assert_eq!(rbsp.se(), Ok(value));
        }
        assert_eq!(rbsp.rbsp_trailing_bits(), Ok(()));
    }

    #[test]
    fn trailing_bits_end_the_payload() {
        assert!(Rbsp::new(&[0, 0]).is_err());
        let mut rbsp = Rbsp::new(&[0b1100_0000]).unwrap();
        assert!(rbsp.rbsp_trailing_bits().is_err());
        let mut rbsp = Rbsp::new(&[0b1000_0000, 0]).unwrap();
        assert!(rbsp.rbsp_trailing_bits().is_err());
    }
}
