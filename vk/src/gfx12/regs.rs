use stel_core::discovery_defs::GC_HWID;
use stel_core::error::{Error, ErrorKind};
use stel_core::pm4::Pm4Builder;
use stel_core::pm4_defs::{
    PACKET3_SET_CONTEXT_REG, PACKET3_SET_CONTEXT_REG_START, PACKET3_SET_SH_REG,
    PACKET3_SET_SH_REG_START, PACKET3_SET_UCONFIG_REG, PACKET3_SET_UCONFIG_REG_INDEX,
    PACKET3_SET_UCONFIG_REG_START,
};
use stel_core::pm4_fields::PFP_SET_UCONFIG_REG_INDEX_INDEX;
use stel_core::props::IpTable;
use stel_core::reg::{Reg, RegField};

const SPACES: [(u32, u32); 3] = [
    (PACKET3_SET_SH_REG, PACKET3_SET_SH_REG_START),
    (PACKET3_SET_CONTEXT_REG, PACKET3_SET_CONTEXT_REG_START),
    (PACKET3_SET_UCONFIG_REG, PACKET3_SET_UCONFIG_REG_START),
];
const SPAN: u32 = 0x400;
const HELD: usize = SPACES.len() * SPAN as usize;

pub(crate) struct Shadow {
    held: [u32; HELD],
    known: [u64; HELD / 64],
}

impl Default for Shadow {
    fn default() -> Self {
        Self {
            held: [0; HELD],
            known: [0; HELD / 64],
        }
    }
}

impl Shadow {
    pub(crate) fn forget(&mut self) {
        self.known.fill(0);
    }

    fn take(&mut self, slot: usize, values: &[u32]) -> bool {
        let mut news = false;
        for (at, &v) in (slot..).zip(values) {
            let (word, bit) = (at / 64, 1 << (at % 64));
            news |= self.known[word] & bit == 0 || self.held[at] != v;
            self.known[word] |= bit;
            self.held[at] = v;
        }
        news
    }
}

pub(crate) fn fields(of: &[(RegField, u32)]) -> u32 {
    debug_assert!(of.windows(2).all(|w| w[0].0.reg() == w[1].0.reg()));
    of.iter().fold(0, |word, &(f, v)| f.set(word, v))
}

pub(crate) struct Regs<'a, 'b> {
    pub p: &'a mut Pm4Builder<'b>,
    bases: &'a [u32],
    shadow: &'a mut Shadow,
}

struct Place {
    slot: usize,
    packet: u32,
    at: u32,
}

impl<'a, 'b> Regs<'a, 'b> {
    pub(crate) fn new(p: &'a mut Pm4Builder<'b>, ips: &'a IpTable, shadow: &'a mut Shadow) -> Self {
        let gc = ips.find(GC_HWID, 0);
        let bases = gc.map_or(&[][..], |gc| &gc.bases[..usize::from(gc.num_bases)]);
        Self { p, bases, shadow }
    }

    fn place(&self, reg: Reg) -> Result<Place, Error> {
        let refused =
            ErrorKind::InvalidArgument.at("register no recording sets", reg.offset(), 0u8);
        let dword = reg.at(self.bases).ok_or(refused)?.dword();
        let holds = |&(_, start): &(u32, u32)| (start..start + SPAN).contains(&dword);
        let n = SPACES.iter().position(holds).ok_or(refused)?;
        let (packet, start) = SPACES[n];
        let at = dword - start;
        Ok(Place {
            slot: n * SPAN as usize + at as usize,
            packet,
            at,
        })
    }

    fn write(&mut self, packet: u32, at: u32, values: &[u32]) -> Result<(), Error> {
        let header = Pm4Builder::type3_header(packet, 1 + values.len());
        self.p.put(&[header, at])?;
        self.p.put(values)
    }

    pub(crate) fn set(&mut self, reg: Reg, values: &[u32]) -> Result<(), Error> {
        let Place { slot, packet, at } = self.place(reg)?;
        if !self.shadow.take(slot, values) {
            return Ok(());
        }
        self.write(packet, at, values)
    }

    pub(crate) fn set_all(&mut self, regs: &[(Reg, u32)]) -> Result<(), Error> {
        regs.iter().try_for_each(|&(reg, v)| self.set(reg, &[v]))
    }

    pub(crate) fn set_index(&mut self, reg: Reg, index: u32, value: u32) -> Result<(), Error> {
        let Place { slot, at, .. } = self.place(reg)?;
        if !self.shadow.take(slot, &[value]) {
            return Ok(());
        }
        let at = PFP_SET_UCONFIG_REG_INDEX_INDEX.1.set(at, index);
        self.write(PACKET3_SET_UCONFIG_REG_INDEX, at, &[value])
    }

    pub(crate) fn given_away(&mut self, reg: Reg, n: usize) -> Result<u32, Error> {
        let Place { slot, at, .. } = self.place(reg)?;
        for s in slot..slot + n {
            self.shadow.known[s / 64] &= !(1 << (s % 64));
        }
        Ok(at)
    }

    /// `f` captures nothing, so everything it depends on is in `key`.
    pub(crate) fn made<K: Copy + PartialEq>(
        &mut self,
        last: &mut Option<K>,
        key: K,
        f: fn(&mut Self, &K) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if last.as_ref() == Some(&key) {
            return Ok(());
        }
        f(self, &key)?;
        *last = Some(key);
        Ok(())
    }
}
