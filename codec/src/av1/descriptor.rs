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

    /// 4.10.4
    pub(super) fn le(&mut self, n: usize) -> Result<u32, Error> {
        let mut t = 0u32;
        for i in 0..n {
            let byte = self.f(8)?;
            t |= byte << (i * 8);
        }
        Ok(t)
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

    /// 4.10.6
    pub(super) fn su(&mut self, n: u32) -> Result<i32, Error> {
        let value = self.f(n)? as i32;
        let sign_mask = 1i32 << (n - 1);
        if value & sign_mask != 0 {
            Ok(value - 2 * sign_mask)
        } else {
            Ok(value)
        }
    }

    /// 4.10.7
    pub(super) fn ns(&mut self, n: u32) -> Result<u32, Error> {
        read_ns(n, |bits| self.f(bits))
    }

    /// 5.3.5
    pub(super) fn byte_alignment(&mut self) -> Result<(), Error> {
        while self.position() & 7 != 0 {
            if self.flag()? {
                return Err(Error::Invalid("6.2.5: zero_bit is 1"));
            }
        }
        Ok(())
    }
}

pub(super) fn read_ns(
    n: u32,
    mut read_bits: impl FnMut(u32) -> Result<u32, Error>,
) -> Result<u32, Error> {
    let w = floor_log2(n) + 1;
    let m = (1u32 << w) - n;
    let v = read_bits(w - 1)?;
    if v < m {
        return Ok(v);
    }
    let extra = read_bits(1)?;
    Ok((v << 1) - m + extra)
}

pub(super) fn decode_signed_subexp_with_ref(
    low: i32,
    high: i32,
    k: u32,
    r: i32,
    mut read_bits: impl FnMut(u32) -> Result<u32, Error>,
) -> Result<i32, Error> {
    let mx = (high - low) as u32;
    let r_u = (r - low) as u32;
    let mut i = 0u32;
    let mut mk = 0u32;
    let v = loop {
        let b2 = if i != 0 { k + i - 1 } else { k };
        let a = 1u32 << b2;
        if mx <= mk + 3 * a {
            break read_ns(mx - mk, &mut read_bits)? + mk;
        }
        if read_bits(1)? != 0 {
            i += 1;
            mk += a;
        } else {
            break read_bits(b2)? + mk;
        }
    };
    let x = if (r_u << 1) <= mx {
        inverse_recenter(r_u, v)
    } else {
        mx - 1 - inverse_recenter(mx - 1 - r_u, v)
    };
    Ok(x as i32 + low)
}

/// 5.9.29
pub(super) fn inverse_recenter(r: u32, v: u32) -> u32 {
    if v > 2 * r {
        v
    } else if v & 1 != 0 {
        r - ((v + 1) >> 1)
    } else {
        r + (v >> 1)
    }
}

/// 4.7
pub(super) fn floor_log2(x: u32) -> u32 {
    31 - x.leading_zeros()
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

    /// 4.10.7's example table for `ns(5)`.
    #[test]
    fn ns_matches_spec_example() {
        assert_eq!(Bits::new(&[0b0000_0000]).ns(5), Ok(0));
        assert_eq!(Bits::new(&[0b0100_0000]).ns(5), Ok(1));
        assert_eq!(Bits::new(&[0b1000_0000]).ns(5), Ok(2));
        assert_eq!(Bits::new(&[0b1100_0000]).ns(5), Ok(3));
        assert_eq!(Bits::new(&[0b1110_0000]).ns(5), Ok(4));
        assert_eq!(Bits::new(&[]).ns(1), Ok(0));
    }

    #[test]
    fn su_and_le() {
        assert_eq!(Bits::new(&[0b111_11110]).su(7), Ok(-1));
        assert_eq!(Bits::new(&[0b100_00000]).su(7), Ok(-64));
        assert_eq!(Bits::new(&[0b011_11110]).su(7), Ok(63));
        assert_eq!(Bits::new(&[0x34, 0x12]).le(2), Ok(0x1234));
    }
}
