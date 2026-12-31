/// How deep a program may nest: its blocks and brackets, its types, its macros'
/// arguments. Whatever walks these calls itself as often.
pub(crate) const NEST: u32 = 128;

/// How deep an expression may be, where each term of a sum is one deeper.
pub(crate) const CHAIN: u32 = 512;

/// How many tokens a program may be, its macros expanded, and how many
/// components its constants may have beside them.
const ROOM: usize = 1 << 20;

pub(crate) struct Budget {
    deep: u32,
    room: usize,
}

impl Budget {
    pub(crate) fn new() -> Self {
        Self {
            deep: 0,
            room: ROOM,
        }
    }

    pub(crate) fn spend(&mut self, n: usize) -> Result<(), &'static str> {
        self.room = self.room.checked_sub(n).ok_or("a program too long")?;
        Ok(())
    }

    /// Each of these is met by a `leave`, unless it fails, which ends all.
    pub(crate) fn enter(&mut self) -> Result<(), &'static str> {
        self.deep += 1;
        if self.deep > NEST {
            return Err("nested too deep");
        }
        Ok(())
    }

    pub(crate) fn leave(&mut self) {
        self.deep -= 1;
    }
}
