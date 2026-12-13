use super::super::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteStreamNalUnit<'a> {
    pub at: usize,
    pub zero_byte: bool,
    pub nal_unit: &'a [u8],
}

pub fn nal_units(stream: &[u8]) -> NalUnits<'_> {
    NalUnits { stream, at: 0 }
}

pub struct NalUnits<'a> {
    stream: &'a [u8],
    at: usize,
}

impl<'a> Iterator for NalUnits<'a> {
    type Item = Result<ByteStreamNalUnit<'a>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let rest = &self.stream[self.at..];
        let zeros = rest.iter().take_while(|&&byte| byte == 0).count();
        match rest.get(zeros) {
            None => {
                self.at = self.stream.len();
                return None;
            }
            Some(1) if zeros >= 2 => {}
            Some(_) => {
                self.at = self.stream.len();
                return Some(Err(Error::Invalid(
                    "B.1.1: a byte that is neither in a NAL unit nor in a start code prefix",
                )));
            }
        }
        let start = zeros + 1;
        let size = rest[start..]
            .windows(3)
            .position(|bytes| matches!(bytes, [0, 0, 0 | 1]))
            .unwrap_or_else(|| {
                rest[start..]
                    .iter()
                    .rposition(|&byte| byte != 0)
                    .map_or(0, |last| last + 1)
            });
        let unit = ByteStreamNalUnit {
            at: self.at + zeros - if zeros >= 3 { 3 } else { 2 },
            zero_byte: zeros >= 3,
            nal_unit: &rest[start..start + size],
        };
        self.at += start + size;
        Some(Ok(unit))
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::{ByteStreamNalUnit, nal_units};

    fn split(stream: &[u8]) -> Option<Vec<ByteStreamNalUnit<'_>>> {
        nal_units(stream).map(Result::ok).collect()
    }

    #[test]
    fn units_end_at_the_next_prefix_or_three_zeros() {
        let stream = [
            0, 0, 0, 0, 1, 0x67, 0x42, 0, 0, 1, 0x68, 0, 0, 3, 0, 0, 0, 0, 0, 1, 0x65, 0x88, 0, 0,
        ];
        assert_eq!(
            split(&stream),
            Some(Vec::from([
                ByteStreamNalUnit {
                    at: 1,
                    zero_byte: true,
                    nal_unit: &[0x67, 0x42],
                },
                ByteStreamNalUnit {
                    at: 7,
                    zero_byte: false,
                    nal_unit: &[0x68, 0, 0, 3],
                },
                ByteStreamNalUnit {
                    at: 16,
                    zero_byte: true,
                    nal_unit: &[0x65, 0x88],
                },
            ]))
        );
        assert_eq!(split(&[]), Some(Vec::new()));
        assert_eq!(split(&[0, 0, 0]), Some(Vec::new()));
    }

    #[test]
    fn a_stray_byte_is_no_stream() {
        assert_eq!(split(&[0, 0, 2, 0x67]), None);
        assert_eq!(split(&[0, 1, 0x67]), None);
        assert_eq!(split(&[0x67, 0, 0, 1]), None);
    }
}
