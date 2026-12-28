//! A register's name, its place on the card, and a field of a word, each a
//! type that a bare number is not. Only the extracted tables make them, so
//! every one comes from a reference.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reg {
    block: u16,
    base: u8,
    instances: u8,
    offset: u32,
    dwords: u32,
}

impl Reg {
    /// For the extracted tables; the lint refuses a call anywhere else.
    pub const fn extracted(block: u16, base: u8, offset: u32) -> Self {
        Self {
            block,
            base,
            instances: 1,
            offset,
            dwords: 0,
        }
    }

    pub const fn row(self, instances: u8, dwords: u32) -> Self {
        Self {
            instances,
            dwords,
            ..self
        }
    }

    pub const fn block(self) -> u16 {
        self.block
    }

    pub const fn instances(self) -> u8 {
        self.instances
    }

    pub const fn dwords(self) -> u32 {
        self.dwords
    }

    pub fn index(self, i: u32) -> Option<u8> {
        u8::try_from(i).ok().filter(|&i| i < self.instances)
    }

    pub const fn nth(self, i: u8) -> Option<Self> {
        if i < self.instances {
            Some(Self {
                instances: 1,
                ..self.after((i as u32).wrapping_mul(self.dwords))
            })
        } else {
            None
        }
    }

    pub const fn whole(self) -> RegField {
        RegField {
            reg: self,
            field: Field {
                shift: 0,
                mask: u32::MAX,
            },
        }
    }

    /// The dword offset from the block's base, which is also what a packet
    /// that sets the register carries once its range's start is taken off.
    pub const fn offset(self) -> u32 {
        self.offset
    }

    /// The register `dwords` further on: one of a row of like registers,
    /// which the table names by its first. A row lies within the block's
    /// span of the bar, far short of the offset's width, so this wraps
    /// nothing.
    pub const fn after(self, dwords: u32) -> Self {
        Self {
            offset: self.offset.wrapping_add(dwords),
            ..self
        }
    }

    /// Where the register is, given its block's bases. `None` when the block
    /// has no such base or the sum does not fit.
    pub const fn at(self, bases: &[u32]) -> Option<RegAt> {
        let Some((_, [base, ..])) = bases.split_at_checked(self.base as usize) else {
            return None;
        };
        match base.checked_add(self.offset) {
            Some(dword) => Some(RegAt(dword)),
            None => None,
        }
    }
}

/// A register's place on this card: its dword offset in the register bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RegAt(u32);

impl RegAt {
    /// For the extracted tables, where a register sits at one address on
    /// every card; the lint refuses a call anywhere else.
    pub const fn extracted(dword: u32) -> Self {
        Self(dword)
    }

    pub const fn dword(self) -> u32 {
        self.0
    }

    /// The register `dwords` further on: one of a row of like registers,
    /// which the table names by its first.
    pub const fn after(self, dwords: u32) -> Self {
        Self(self.0 + dwords)
    }
}

/// A field of a register or of a descriptor word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    shift: u32,
    mask: u32,
}

impl Field {
    /// For the extracted tables; the lint refuses a call anywhere else.
    pub const fn extracted(shift: u32, mask: u32) -> Self {
        Self { shift, mask }
    }

    pub const fn shift(self) -> u32 {
        self.shift
    }

    pub const fn mask(self) -> u32 {
        self.mask
    }

    pub const fn get(self, word: u32) -> u32 {
        (word & self.mask).wrapping_shr(self.shift)
    }

    /// `word` with the field holding `value`, cut to the field's width.
    pub const fn set(self, word: u32, value: u32) -> u32 {
        (word & !self.mask) | (value.wrapping_shl(self.shift) & self.mask)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegField {
    reg: Reg,
    field: Field,
}

impl RegField {
    /// For the extracted tables; the lint refuses a call anywhere else.
    pub const fn extracted(reg: Reg, shift: u32, mask: u32) -> Self {
        Self {
            reg,
            field: Field { shift, mask },
        }
    }

    pub const fn reg(self) -> Reg {
        self.reg
    }

    pub const fn of(self, reg: Reg) -> Self {
        Self { reg, ..self }
    }

    pub const fn field(self) -> Field {
        self.field
    }

    pub const fn shift(self) -> u32 {
        self.field.shift
    }

    pub const fn mask(self) -> u32 {
        self.field.mask
    }

    pub const fn get(self, word: u32) -> u32 {
        self.field.get(word)
    }

    pub const fn set(self, word: u32, value: u32) -> u32 {
        self.field.set(word, value)
    }
}

#[cfg(test)]
mod tests {
    use super::super::ih::v7_0_regs::{IH_RB_CNTL, IH_RB_CNTL_RB_SIZE};
    use super::super::psp::v14_0_regs::MP1_SMN_C2PMSG_53;

    /// `IH_RB_CNTL` is 0x80 from its block's first base, and `C2PMSG_53`
    /// 0x75 from its block's second.
    #[test]
    fn a_register_sits_at_its_base_plus_its_offset() {
        let bases = [0x1000, 0x2000];
        assert_eq!(IH_RB_CNTL.at(&bases).map(|at| at.dword()), Some(0x1080));
        assert_eq!(
            MP1_SMN_C2PMSG_53.at(&bases).map(|at| at.dword()),
            Some(0x2075)
        );
        assert_eq!(MP1_SMN_C2PMSG_53.at(&bases[..1]), None);
        assert_eq!(IH_RB_CNTL.at(&[u32::MAX]), None);
    }

    #[test]
    fn a_row_of_registers_counts_on_from_its_first() {
        assert_eq!(IH_RB_CNTL.after(3).offset(), 0x83);
        let at = IH_RB_CNTL.at(&[0x1000]).unwrap();
        assert_eq!(at.after(3).dword(), 0x1083);
    }

    /// `RB_SIZE` is bits 1 to 5.
    #[test]
    fn a_field_reads_and_writes_only_its_own_bits() {
        assert_eq!(
            (IH_RB_CNTL_RB_SIZE.shift(), IH_RB_CNTL_RB_SIZE.mask()),
            (1, 0x3e)
        );
        assert_eq!(IH_RB_CNTL_RB_SIZE.get(0xffff_ffd5), 0x0a);
        assert_eq!(IH_RB_CNTL_RB_SIZE.set(0xffff_ffff, 0), 0xffff_ffc1);
        assert_eq!(IH_RB_CNTL_RB_SIZE.set(0, 0xff), 0x3e);
    }
}
