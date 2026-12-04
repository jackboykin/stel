use super::super::Error;
use super::super::bits::Bits;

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

    pub(super) fn u(&mut self, n: u32) -> Result<u32, Error> {
        if self.bits.position() + n as usize > self.stop {
            return Err(Error::Invalid(
                "7.3: the payload ends inside a syntax element",
            ));
        }
        self.bits.f(n)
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
}

#[cfg(test)]
mod tests {
    use super::Rbsp;

    #[test]
    fn trailing_bits_end_the_payload() {
        assert!(Rbsp::new(&[0, 0]).is_err());
        let mut rbsp = Rbsp::new(&[0b1100_0000]).unwrap();
        assert!(rbsp.rbsp_trailing_bits().is_err());
        let mut rbsp = Rbsp::new(&[0b1000_0000, 0]).unwrap();
        assert!(rbsp.rbsp_trailing_bits().is_err());
    }
}
