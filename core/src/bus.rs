use super::error::{Error, ErrorKind};
use super::ledger::Wait;
use super::platform::{Platform, rreg32, wreg32};
use super::props::IpTable;
use super::reg::{Reg, RegAt, RegField};
use super::step;

pub struct Bus<'a, P> {
    pub p: &'a P,
    pub ips: &'a IpTable,
    pub nth: u8,
}

impl<P> Clone for Bus<'_, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Copy for Bus<'_, P> {}

impl<'a, P: Platform> Bus<'a, P> {
    pub const fn new(p: &'a P, ips: &'a IpTable) -> Self {
        Self { p, ips, nth: 0 }
    }

    pub const fn nth(self, nth: u8) -> Self {
        Self { nth, ..self }
    }

    pub fn at(&self, reg: Reg) -> Result<RegAt, Error> {
        let one = reg.nth(self.nth);
        self.ips.reg_at(one.ok_or(ErrorKind::InvalidArgument.at(
            "a register of its row",
            reg.offset(),
            self.nth,
        ))?)
    }

    pub fn read(&self, reg: Reg) -> Result<u32, Error> {
        Ok(rreg32(self.p, self.at(reg)?))
    }

    pub fn write(&self, reg: Reg, word: u32) -> Result<(), Error> {
        self.set(&[(reg.whole(), word)])
    }

    pub fn get(&self, field: RegField) -> Result<u32, Error> {
        Ok(field.get(self.read(field.reg())?))
    }

    pub fn on(&self, field: RegField) -> Result<bool, Error> {
        Ok(self.get(field)? != 0)
    }

    pub fn gets<const N: usize>(&self, fields: [RegField; N]) -> Result<[u32; N], Error> {
        let mut read = None;
        let mut out = [0; N];
        for (out, field) in out.iter_mut().zip(fields) {
            let word = match read {
                Some((reg, word)) if reg == field.reg() => word,
                _ => self.read(field.reg())?,
            };
            read = Some((field.reg(), word));
            *out = field.get(word);
        }
        Ok(out)
    }

    /// Fields that are not named are written as zero.
    pub fn set(&self, fields: &[(RegField, u32)]) -> Result<(), Error> {
        self.put(fields, |_| 0)
    }

    pub fn update(&self, fields: &[(RegField, u32)]) -> Result<(), Error> {
        self.put(fields, |at| rreg32(self.p, at))
    }

    pub fn flush(&self, reg: Reg) -> Result<(), Error> {
        self.read(reg).map(core::hint::black_box).map(drop)
    }

    pub(crate) async fn until(
        &self,
        reg: Reg,
        (wait, pace): (Wait, (u32, u32)),
        (late, what): (ErrorKind, &'static str),
        done: impl Fn(u32) -> bool,
    ) -> Result<u32, Error> {
        let at = self.at(reg)?;
        (step::until(self.p, wait, pace, || rreg32(self.p, at), done).await)
            .map_err(|got| late.at(what, at, got))
    }

    pub fn over(&self, word: u32, fields: &[(RegField, u32)]) -> Result<(), Error> {
        self.put(fields, |_| word)
    }

    fn put(&self, fields: &[(RegField, u32)], over: impl Fn(RegAt) -> u32) -> Result<(), Error> {
        for word in words(fields) {
            let at = self.at(word.reg)?;
            wreg32(self.p, at, word.over(over(at)));
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct Word<'f> {
    pub reg: Reg,
    fields: &'f [(RegField, u32)],
}

impl Word<'_> {
    pub fn over(&self, word: u32) -> u32 {
        (self.fields.iter()).fold(word, |word, &(field, value)| field.set(word, value))
    }

    pub fn mask(&self) -> u32 {
        (self.fields.iter()).fold(0, |mask, (field, _)| mask | field.mask())
    }

    pub fn fits(&self) -> bool {
        (self.fields.iter()).all(|(field, value)| *value <= field.get(u32::MAX))
    }
}

/// `chunk_by` can panic, which the module may not.
pub fn words(mut fields: &[(RegField, u32)]) -> impl Iterator<Item = Word<'_>> {
    core::iter::from_fn(move || {
        let reg = fields.first()?.0.reg();
        let end = fields.iter().position(|(field, _)| field.reg() != reg);
        let (own, rest) = fields.split_at_checked(end.unwrap_or(fields.len()))?;
        fields = rest;
        Some(Word { reg, fields: own })
    })
}
