//! 4.10: the descriptors read straight from the stream. `f(n)` is
//! `Bits::f`.

use super::super::Error;
use super::super::bits::Bits;

impl Bits<'_> {
    /// 4.10.3
    pub(super) fn uvlc(&mut self) -> Result<u32, Error> {
        let mut leading_zeros = 0;
        while !self.flag()? {
            leading_zeros += 1;
        }
        if leading_zeros >= 32 {
            return Ok(u32::MAX);
        }
        Ok(self.f(leading_zeros)? + (1 << leading_zeros) - 1)
    }

    /// 4.10.5
    pub(super) fn leb128(&mut self) -> Result<u32, Error> {
        let mut value = 0u64;
        for i in 0..8 {
            let leb128_byte = self.f(8)?;
            value |= u64::from(leb128_byte & 0x7f) << (i * 7);
            if leb128_byte & 0x80 == 0 {
                return u32::try_from(value)
                    .map_err(|_| Error::Invalid("4.10.5: leb128 gives more than 32 bits"));
            }
        }
        Err(Error::Invalid("4.10.5: leb128 runs past 8 bytes"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::Error;
    use super::Bits;

    #[test]
    fn uvlc_counts_its_leading_zeros() {
        assert_eq!(Bits::new(&[0b1000_0000]).uvlc(), Ok(0));
        assert_eq!(Bits::new(&[0b0110_0000]).uvlc(), Ok(2));
        assert_eq!(Bits::new(&[0b0001_0110]).uvlc(), Ok(7 + 3));
        assert_eq!(Bits::new(&[0, 0, 0, 0, 0x80]).uvlc(), Ok(u32::MAX));
    }

    #[test]
    fn leb128_takes_seven_bits_a_byte_low_first() {
        assert_eq!(Bits::new(&[0x7f]).leb128(), Ok(127));
        assert_eq!(Bits::new(&[0xe5, 0x8e, 0x26]).leb128(), Ok(624_485));
        assert_eq!(Bits::new(&[0x80, 0x80, 0x00]).leb128(), Ok(0));
        assert_eq!(
            Bits::new(&[0xff, 0xff, 0xff, 0xff, 0x0f]).leb128(),
            Ok(u32::MAX)
        );
        assert!(matches!(
            Bits::new(&[0xff, 0xff, 0xff, 0xff, 0x1f]).leb128(),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            Bits::new(&[0x80; 9]).leb128(),
            Err(Error::Invalid(_))
        ));
    }
}
