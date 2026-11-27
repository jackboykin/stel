//! The interrupt handler's ring as the card writes it (`ih_v7_0.c`,
//! `ih_v6_0.c`). Entries are 32 bytes from `IH_RB_BASE`; after each the
//! write pointer is written back to `IH_RB_WPTR_ADDR`; the driver says how
//! far it has read through the ring's doorbell or `IH_RB_RPTR`.
//!
//! An entry that leaves no room sets `RB_OVERFLOW` in the write pointer, and
//! the writer goes on over the oldest unread entries: on the card it neither
//! stalls nor drops, and an overflowed ring's timestamps break exactly at the
//! write pointer (amdgpu resumes at "the last not overwritten vector",
//! `ih_v7_0_get_wptr`). The flag clears when `WPTR_OVERFLOW_CLEAR` goes from
//! 0 to 1, and while that bit is 1 no overflow is flagged at all: on the card
//! a reader lapped twice over saw no flag (`ih_v6_0_toggle_ring_interrupts`
//! says the same). The written-back copy keeps a cleared flag until the next
//! entry.
//!
//! An entry raises the msi, and with `RPTR_REARM` so does a read pointer
//! written short of the write pointer. The model numbers its entries from 1
//! and writes the number in the last source data word, which no source the
//! core reads fills, so a reader's checker can tell one entry from another.

use super::super::ih::v7_0_regs as ih;
use super::super::platform::field_get;
use super::{BASE_OSSSYS, MOCK_MC_BASE, OracleState};

const ENTRY_BYTES: u32 = 32;

#[derive(Default)]
pub(super) struct Ih {
    wptr: u32,
    rptr: u32,
    /// The writer has reached the reader since the reader last moved.
    lapped: bool,
    overflow: bool,
    /// `WPTR_OVERFLOW_CLEAR` as last written.
    clearing: bool,
    /// An interrupt raised and not yet taken.
    msi: bool,
    /// Entries written since the card was made.
    numbered: u64,
}

impl OracleState {
    /// The ring's bytes, if it is enabled.
    fn ih_bytes(&self) -> Option<u32> {
        let cntl = self.reg(reg_addr!(BASE_OSSSYS, ih::IH_RB_CNTL));
        (field_get(cntl, ih::IH_RB_CNTL_RB_ENABLE) != 0)
            .then(|| 4 << field_get(cntl, ih::IH_RB_CNTL_RB_SIZE))
    }

    /// The card raises an interrupt, as a client and source would, for
    /// `pasid` and with the first source data words.
    pub(super) fn ih_raise(&mut self, client: u8, src: u8, pasid: u16, data: [u32; 2]) {
        let Some(bytes) = self.ih_bytes() else { return };
        let cntl = self.reg(reg_addr!(BASE_OSSSYS, ih::IH_RB_CNTL));
        let base = u64::from(self.reg(reg_addr!(BASE_OSSSYS, ih::IH_RB_BASE)))
            | u64::from(self.reg(reg_addr!(BASE_OSSSYS, ih::IH_RB_BASE_HI))) << 32;
        let ring = (base << 8).wrapping_sub(MOCK_MC_BASE);
        let at = self.ih.wptr;
        self.ih.numbered += 1;
        let mut entry = [0u32; 8];
        entry[0] = u32::from(client) | u32::from(src) << 8;
        entry[3] = u32::from(pasid);
        entry[4..6].copy_from_slice(&data);
        entry[7] = self.ih.numbered as u32;
        for (i, dw) in (0u64..).zip(entry) {
            self.write_u32_vram(ring + u64::from(at) + i * 4, dw);
        }
        self.ih.wptr = (at + ENTRY_BYTES) & (bytes - 1);
        if self.ih.lapped || self.ih.wptr == self.ih.rptr {
            self.ih.lapped = true;
            let flags = field_get(cntl, ih::IH_RB_CNTL_WPTR_OVERFLOW_ENABLE) != 0;
            self.ih.overflow |= flags && !self.ih.clearing;
        }
        let wptr = self.ih_wptr();
        if field_get(cntl, ih::IH_RB_CNTL_WPTR_WRITEBACK_ENABLE) != 0 {
            let wb = u64::from(self.reg(reg_addr!(BASE_OSSSYS, ih::IH_RB_WPTR_ADDR_LO)))
                | u64::from(self.reg(reg_addr!(BASE_OSSSYS, ih::IH_RB_WPTR_ADDR_HI))) << 32;
            self.write_u32_vram(wb.wrapping_sub(MOCK_MC_BASE), wptr);
        }
        self.regs
            .insert(reg_addr!(BASE_OSSSYS, ih::IH_RB_WPTR), wptr);
        self.ih.msi |= field_get(cntl, ih::IH_RB_CNTL_ENABLE_INTR) != 0;
    }

    fn ih_wptr(&self) -> u32 {
        let flag = if self.ih.overflow {
            ih::IH_RB_WPTR_RB_OVERFLOW.mask()
        } else {
            0
        };
        self.ih.wptr | flag
    }

    /// The driver wrote one of the interrupt handler's registers.
    pub(super) fn ih_mmio_write(&mut self, addr: u32, val: u32) {
        if addr == reg_addr!(BASE_OSSSYS, ih::IH_RB_CNTL) {
            let clearing = field_get(val, ih::IH_RB_CNTL_WPTR_OVERFLOW_CLEAR) != 0;
            if clearing && !self.ih.clearing {
                self.ih.overflow = false;
            }
            self.ih.clearing = clearing;
            self.regs
                .insert(reg_addr!(BASE_OSSSYS, ih::IH_RB_WPTR), self.ih_wptr());
        } else if addr == reg_addr!(BASE_OSSSYS, ih::IH_RB_WPTR) {
            self.ih.wptr = val & !(ENTRY_BYTES - 1);
            self.ih.lapped = false;
        } else if addr == reg_addr!(BASE_OSSSYS, ih::IH_RB_RPTR) {
            self.ih_read_to(val);
        }
    }

    /// A doorbell, which is the ring's read pointer if it is the ring's.
    /// Returns whether it was.
    pub(super) fn ih_doorbell(&mut self, dword_index: u32, val: u64) -> bool {
        let db = self.reg(reg_addr!(BASE_OSSSYS, ih::IH_DOORBELL_RPTR));
        let ours = field_get(db, ih::IH_DOORBELL_RPTR_ENABLE) != 0
            && field_get(db, ih::IH_DOORBELL_RPTR_OFFSET) == dword_index;
        if ours {
            self.ih_read_to(val as u32);
        }
        ours
    }

    fn ih_read_to(&mut self, rptr: u32) {
        let Some(bytes) = self.ih_bytes() else {
            self.ih.rptr = rptr;
            return;
        };
        self.ih.rptr = rptr & (bytes - 1) & !(ENTRY_BYTES - 1);
        self.ih.lapped = false;
        let cntl = self.reg(reg_addr!(BASE_OSSSYS, ih::IH_RB_CNTL));
        if field_get(cntl, ih::IH_RB_CNTL_RPTR_REARM) != 0 && self.ih.rptr != self.ih.wptr {
            self.ih.msi |= field_get(cntl, ih::IH_RB_CNTL_ENABLE_INTR) != 0;
        }
    }

    /// The host takes the interrupt, if one was raised.
    pub(super) fn ih_take(&mut self) -> bool {
        core::mem::take(&mut self.ih.msi)
    }

    pub(super) fn ih_raised(&self) -> bool {
        self.ih.msi
    }

    /// Entries the reader has not read, and whether any was overwritten.
    pub(super) fn ih_unread(&self) -> bool {
        self.ih.lapped || self.ih.rptr != self.ih.wptr
    }

    pub(super) fn ih_numbered(&self) -> u64 {
        self.ih.numbered
    }
}
