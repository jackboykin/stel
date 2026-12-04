use super::super::Error;
use super::rbsp::Rbsp;

pub fn access_unit_delimiter_rbsp(data: &[u8]) -> Result<u8, Error> {
    let mut rbsp = Rbsp::new(data)?;
    let primary_pic_type = rbsp.u(3)? as u8;
    rbsp.rbsp_trailing_bits()?;
    Ok(primary_pic_type)
}

pub fn end_rbsp(data: &[u8]) -> Result<(), Error> {
    if !data.is_empty() {
        return Err(Error::Invalid(
            "7.3.2.5: an end of sequence or of stream with a payload",
        ));
    }
    Ok(())
}

pub fn filler_data_rbsp(data: &[u8]) -> Result<(), Error> {
    let mut rbsp = Rbsp::new(data)?;
    while rbsp.more_rbsp_data() {
        if rbsp.u(8)? != 0xff {
            return Err(Error::Invalid("7.3.2.7: ff_byte is not 0xFF"));
        }
    }
    rbsp.rbsp_trailing_bits()
}

#[cfg(test)]
mod tests {
    use super::{access_unit_delimiter_rbsp, end_rbsp, filler_data_rbsp};

    #[test]
    fn the_small_payloads() {
        assert_eq!(access_unit_delimiter_rbsp(&[0b1011_0000]), Ok(5));
        assert!(access_unit_delimiter_rbsp(&[0b1010_1000]).is_err());
        assert_eq!(end_rbsp(&[]), Ok(()));
        assert!(end_rbsp(&[0x80]).is_err());
        assert_eq!(filler_data_rbsp(&[0xff, 0xff, 0x80]), Ok(()));
        assert_eq!(filler_data_rbsp(&[0x80]), Ok(()));
        assert!(filler_data_rbsp(&[0xff, 0xfe, 0x80]).is_err());
    }
}
