use alloc::vec::Vec;

use super::super::Error;

pub struct NalUnit {
    pub nal_ref_idc: u8,
    pub nal_unit_type: u8,
    pub rbsp: Vec<u8>,
}

pub fn nal_unit(data: &[u8]) -> Result<NalUnit, Error> {
    let (&header, payload) = data
        .split_first()
        .ok_or(Error::Invalid("7.3.1: a NAL unit of no bytes"))?;
    if header & 0x80 != 0 {
        return Err(Error::Invalid("7.4.1: forbidden_zero_bit is 1"));
    }
    if data.last() == Some(&0) {
        return Err(Error::Invalid("7.4.1: the last byte of a NAL unit is zero"));
    }
    let mut unit = NalUnit {
        nal_ref_idc: header >> 5,
        nal_unit_type: header & 31,
        rbsp: Vec::new(),
    };
    // SVC/MVC extension NAL units carry an extra header and are skipped by Annex A.
    if matches!(unit.nal_unit_type, 14 | 20 | 21) {
        return Ok(unit);
    }
    unit.rbsp.reserve(payload.len());
    let mut zeros = 0;
    for (i, &byte) in payload.iter().enumerate() {
        if zeros >= 2 && byte <= 3 {
            match byte {
                3 if payload.get(i + 1).is_none_or(|&next| next <= 3) => {
                    zeros = 0;
                    continue;
                }
                3 => {
                    return Err(Error::Invalid(
                        "7.4.1: 0x000003 before a byte greater than 0x03",
                    ));
                }
                _ => {
                    return Err(Error::Invalid(
                        "7.4.1: 0x000000, 0x000001 or 0x000002 inside a NAL unit",
                    ));
                }
            }
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        unit.rbsp.push(byte);
    }
    Ok(unit)
}

#[cfg(test)]
mod tests {
    use super::nal_unit;

    #[test]
    fn emulation_prevention_bytes_are_dropped() {
        let unit = nal_unit(&[0x65, 0, 0, 3, 1, 0, 0, 3, 0, 0, 3, 3, 0, 0, 3]).unwrap();
        assert_eq!((unit.nal_ref_idc, unit.nal_unit_type), (3, 5));
        assert_eq!(unit.rbsp, [0, 0, 1, 0, 0, 0, 0, 3, 0, 0]);
    }

    #[test]
    fn what_a_unit_may_not_hold() {
        assert!(nal_unit(&[]).is_err());
        assert!(nal_unit(&[0x80, 1]).is_err());
        assert!(nal_unit(&[0x67, 1, 0]).is_err());
        assert!(nal_unit(&[0x67, 0, 0, 2, 1]).is_err());
        assert!(nal_unit(&[0x67, 0, 0, 3, 4]).is_err());
        assert!(nal_unit(&[0x74, 0, 0, 2, 1]).is_ok_and(|unit| unit.rbsp.is_empty()));
    }
}
