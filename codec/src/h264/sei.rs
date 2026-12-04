use alloc::vec::Vec;

use super::super::Error;
use super::rbsp::Rbsp;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeiMessage {
    pub payload_type: u32,
    pub payload: Vec<u8>,
}

pub fn sei_rbsp(data: &[u8]) -> Result<Vec<SeiMessage>, Error> {
    let mut rbsp = Rbsp::new(data)?;
    let mut messages = Vec::new();
    loop {
        messages.push(sei_message(&mut rbsp)?);
        if !rbsp.more_rbsp_data() {
            break;
        }
    }
    rbsp.rbsp_trailing_bits()?;
    Ok(messages)
}

fn sei_message(rbsp: &mut Rbsp) -> Result<SeiMessage, Error> {
    let mut number = |rule| {
        let mut number = 0u32;
        loop {
            let byte = rbsp.u(8)?;
            number = number.checked_add(byte).ok_or(Error::Invalid(rule))?;
            if byte != 0xff {
                return Ok(number);
            }
        }
    };
    let payload_type = number("7.3.2.3.1: payloadType is past 32 bits")?;
    let payload_size = number("7.3.2.3.1: payloadSize is past 32 bits")?;
    Ok(SeiMessage {
        payload_type,
        payload: rbsp.bytes(payload_size as usize)?.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::{SeiMessage, sei_rbsp};

    #[test]
    fn messages_follow_one_another() {
        assert_eq!(
            sei_rbsp(&[0x06, 0x01, 0xc4, 0xff, 0x02, 0x00, 0x80]),
            Ok(Vec::from([
                SeiMessage {
                    payload_type: 6,
                    payload: Vec::from([0xc4])
                },
                SeiMessage {
                    payload_type: 257,
                    payload: Vec::new()
                },
            ]))
        );
        assert!(sei_rbsp(&[0x06, 0x02, 0xc4, 0x80]).is_err());
        assert!(sei_rbsp(&[0x80]).is_err());
    }
}
