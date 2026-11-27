use super::error::{Error, ErrorKind};

#[derive(Clone, Copy)]
pub(crate) struct Le<'a> {
    pub buf: &'a [u8],
    kind: ErrorKind,
}

impl<'a> Le<'a> {
    pub(crate) const fn new(buf: &'a [u8], kind: ErrorKind) -> Self {
        Self { buf, kind }
    }

    pub(crate) fn bytes(&self, off: usize, len: usize) -> Result<&'a [u8], Error> {
        off.checked_add(len)
            .and_then(|end| self.buf.get(off..end))
            .ok_or(
                self.kind
                    .at("field end past table length", off, off.saturating_add(len))
                    .want(self.buf.len()),
            )
    }

    pub(crate) fn u8(&self, off: usize) -> Result<u8, Error> {
        Ok(self.bytes(off, 1)?[0])
    }

    pub(crate) fn u16(&self, off: usize) -> Result<u16, Error> {
        let b = self.bytes(off, 2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub(crate) fn u32(&self, off: usize) -> Result<u32, Error> {
        let b = self.bytes(off, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(crate) fn u64(&self, off: usize) -> Result<u64, Error> {
        let b = self.bytes(off, 8)?;
        let mut w = [0u8; 8];
        w.copy_from_slice(b);
        Ok(u64::from_le_bytes(w))
    }

    pub(crate) fn uint(&self, (off, width): (usize, usize)) -> Result<u32, Error> {
        match width {
            1 => self.u8(off).map(u32::from),
            2 => self.u16(off).map(u32::from),
            4 => self.u32(off),
            w => Err(self.fail("field width", off, w)),
        }
    }

    pub(crate) fn fail(
        &self,
        what: &'static str,
        at: usize,
        read: impl super::error::Word,
    ) -> Error {
        self.kind.at(what, at, read)
    }
}
