use super::error::{Error, ErrorKind};

#[derive(Clone, Copy)]
/// Little-endian fields of a table, at offsets from where the reader
/// starts. A failure names its place in the whole table.
pub(crate) struct Le<'a> {
    buf: &'a [u8],
    at: usize,
    kind: ErrorKind,
}

impl<'a> Le<'a> {
    pub(crate) const fn new(buf: &'a [u8], kind: ErrorKind) -> Self {
        Self { buf, at: 0, kind }
    }

    /// A reader of the bytes from `off` on, as a table found at an offset
    /// another names is read: its fields are at offsets from its start.
    pub(crate) fn view(&self, off: usize) -> Result<Self, Error> {
        let buf = self.buf.get(off..).ok_or(
            self.fail("table offset past length", off, off)
                .want(self.buf.len()),
        )?;
        Ok(Self {
            buf,
            at: self.at.saturating_add(off),
            kind: self.kind,
        })
    }

    pub(crate) const fn len(&self) -> usize {
        self.buf.len()
    }

    pub(crate) fn part(&self, off: usize, len: usize) -> Result<Self, Error> {
        Ok(Self {
            buf: self.bytes(off, len)?,
            at: self.at.saturating_add(off),
            kind: self.kind,
        })
    }

    pub(crate) fn bytes(&self, off: usize, len: usize) -> Result<&'a [u8], Error> {
        off.checked_add(len)
            .and_then(|end| self.buf.get(off..end))
            .ok_or(
                self.fail("field end past table length", off, off.saturating_add(len))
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
        self.kind.at(what, self.at.saturating_add(at), read)
    }
}
