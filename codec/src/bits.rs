//! A stream read a bit at a time, the high bit of each byte first.

use super::Error;

pub(crate) struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bits<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    /// Bits read so far.
    pub(crate) fn position(&self) -> usize {
        self.at
    }

    /// The next `n` bits as an unsigned number, `n` at most 32.
    pub(crate) fn f(&mut self, n: u32) -> Result<u32, Error> {
        let end = self.at + n as usize;
        let bytes = self
            .data
            .get(self.at / 8..end.div_ceil(8))
            .ok_or(Error::Invalid("the stream ends inside a syntax element"))?;
        let all = bytes
            .iter()
            .fold(0u64, |all, &byte| all << 8 | u64::from(byte));
        let below = (8 - end % 8) % 8;
        self.at = end;
        Ok((all >> below & ((1 << n) - 1)) as u32)
    }

    pub(crate) fn peek16(&self) -> u16 {
        let next = |i| u32::from(*self.data.get(self.at / 8 + i).unwrap_or(&0));
        let three = next(0) << 16 | next(1) << 8 | next(2);
        (three >> (8 - self.at % 8)) as u16
    }

    pub(crate) fn skip(&mut self, n: usize) {
        self.at += n;
    }

    pub(crate) fn flag(&mut self) -> Result<bool, Error> {
        Ok(self.f(1)? != 0)
    }

    /// Takes the next `n` bytes when byte-aligned.
    pub(crate) fn take_bytes(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let start = self.at / 8;
        let end = start
            .checked_add(n)
            .ok_or(Error::Invalid("the stream ends inside a syntax element"))?;
        let slice = self
            .data
            .get(start..end)
            .ok_or(Error::Invalid("the stream ends inside a syntax element"))?;
        self.at = end * 8;
        Ok(slice)
    }
}

#[cfg(test)]
mod tests {
    use super::{Bits, Error};

    #[test]
    fn numbers_cross_bytes_high_bit_first() {
        let mut bits = Bits::new(&[0b1010_0000, 0xff, 0x00, 0x12, 0x34, 0x56]);
        assert_eq!(bits.f(3), Ok(0b101));
        assert_eq!(bits.f(0), Ok(0));
        assert_eq!(bits.f(13), Ok(0xff));
        assert_eq!(bits.f(32), Ok(0x0012_3456));
        assert_eq!(bits.position(), 48);
        assert_eq!(bits.f(0), Ok(0));
        assert!(matches!(bits.f(1), Err(Error::Invalid(_))));
    }

    #[test]
    fn a_peek_reads_nothing_and_ends_in_zeros() {
        let mut bits = Bits::new(&[0b1010_0000, 0xff, 0x81]);
        assert_eq!(bits.peek16(), 0xa0ff);
        bits.skip(3);
        assert_eq!(bits.peek16(), 0x07fc);
        assert_eq!(bits.f(13), Ok(0xff));
        assert_eq!(bits.peek16(), 0x8100);
        bits.skip(7);
        assert_eq!(bits.peek16(), 0x8000);
        assert_eq!(bits.f(1), Ok(1));
        assert_eq!(bits.peek16(), 0);
    }
}
