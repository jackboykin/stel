use crate::gfx12::encode::Asm;
use crate::gfx12::isa_defs as d;

/// One of the counters of memory operations still in flight. Each operation
/// takes a ticket, and a register keeps the ticket of the last operation
/// that will write it (for stores, that still reads it).
pub(super) struct Counter {
    wait: u32,
    issued: u64,
    ticket: [u64; 256],
}

impl Counter {
    pub(super) fn new(wait: u32) -> Self {
        Self {
            wait,
            issued: 0,
            ticket: [0; 256],
        }
    }

    pub(super) fn issue(&mut self, regs: impl IntoIterator<Item = u8>) {
        self.issued += 1;
        for r in regs {
            self.ticket[r as usize] = self.issued;
        }
    }

    pub(super) fn remaining(&self, r: u8, w: u8) -> Option<u16> {
        let end = (r as usize + w as usize).min(self.ticket.len());
        let need = *self.ticket[r as usize..end].iter().max()?;
        (need > 0).then(|| self.issued.saturating_sub(need).min(62) as u16)
    }

    pub(super) fn settle(&mut self, remaining: u16) {
        let done = self.issued.saturating_sub(remaining as u64);
        for t in &mut self.ticket {
            if *t <= done {
                *t = 0;
            }
        }
    }

    pub(super) fn drain(&mut self, asm: &mut Asm, remaining: u16) {
        asm.sopp(self.wait, remaining);
        self.settle(remaining);
    }

    pub(super) fn pending(&self) -> bool {
        self.ticket.iter().any(|&t| t > 0)
    }
}

pub(super) struct WaitState {
    pub(super) km: Counter,
    pub(super) load: Counter,
    /// `image_sample*` into vgprs: the sampler returns on its own counter.
    pub(super) sample: Counter,
    /// The vgprs a store still reads, which nothing may overwrite before it has.
    pub(super) store: Counter,
    pub(super) ds: Counter,
    /// VGPRs an export not yet counted out still reads. An export also
    /// reads EXEC late, so neither may be written before `s_wait_expcnt`
    /// (ACO's `insert_waitcnt`: exports wait on their sources and on exec).
    vgpr_exp: [bool; 256],
    exp_pending: bool,
}

impl Default for WaitState {
    fn default() -> Self {
        Self {
            km: Counter::new(d::OP_S_WAIT_KMCNT),
            load: Counter::new(d::OP_S_WAIT_LOADCNT),
            sample: Counter::new(d::OP_S_WAIT_SAMPLECNT),
            store: Counter::new(d::OP_S_WAIT_STORECNT),
            ds: Counter::new(d::OP_S_WAIT_DSCNT),
            vgpr_exp: [false; 256],
            exp_pending: false,
        }
    }
}

impl WaitState {
    pub(super) fn wait_sgpr(&mut self, asm: &mut Asm, r: u8, w: u8) {
        // SMEM returns out of order on GFX12 (`aco_insert_waitcnt.cpp:unordered_events`),
        // so any pending s_load destination requires `s_wait_kmcnt 0`.
        if self.km.remaining(r, w).is_some() {
            self.km.drain(asm, 0);
        }
    }

    pub(super) fn wait_vgpr_read(&mut self, asm: &mut Asm, r: u8, w: u8) {
        match (self.load.remaining(r, w), self.ds.remaining(r, w)) {
            (Some(rl), Some(rd)) => {
                asm.sopp(d::OP_S_WAIT_LOADCNT_DSCNT, (rl << 8) | rd);
                self.load.settle(rl);
                self.ds.settle(rd);
            }
            (Some(rl), None) => self.load.drain(asm, rl),
            (None, Some(rd)) => self.ds.drain(asm, rd),
            (None, None) => {}
        }
        if let Some(rs) = self.sample.remaining(r, w) {
            self.sample.drain(asm, rs);
        }
    }

    pub(super) fn note_export(&mut self, vgprs: impl IntoIterator<Item = u8>) {
        self.exp_pending = true;
        for r in vgprs {
            self.vgpr_exp[r as usize] = true;
        }
    }

    pub(super) fn drain_exp(&mut self, asm: &mut Asm) {
        if self.exp_pending {
            asm.sopp(d::OP_S_WAIT_EXPCNT, 0);
            self.forget_exp();
        }
    }

    pub(super) fn forget_exp(&mut self) {
        self.exp_pending = false;
        self.vgpr_exp.fill(false);
    }

    /// A write waits for what a read waits for, and for the stores and
    /// exports that still read the old value.
    pub(super) fn wait_vgpr_write(&mut self, asm: &mut Asm, r: u8, w: u8) {
        self.wait_vgpr_read(asm, r, w);
        if (r..r.saturating_add(w)).any(|k| self.vgpr_exp[k as usize]) {
            self.drain_exp(asm);
        }
        if let Some(rem) = self.store.remaining(r, w) {
            self.store.drain(asm, rem);
        }
    }

    pub(super) fn clear_all(&mut self) {
        for c in [
            &mut self.km,
            &mut self.load,
            &mut self.sample,
            &mut self.store,
            &mut self.ds,
        ] {
            c.ticket.fill(0);
        }
        self.forget_exp();
    }

    pub(super) fn drain_all_for_barrier(&mut self, asm: &mut Asm) {
        if self.km.pending() {
            self.km.drain(asm, 0);
        }
        match (self.load.pending(), self.ds.pending()) {
            (true, true) => {
                asm.sopp(d::OP_S_WAIT_LOADCNT_DSCNT, 0);
                self.load.settle(0);
                self.ds.settle(0);
            }
            (true, false) => self.load.drain(asm, 0),
            (false, true) => self.ds.drain(asm, 0),
            (false, false) => {}
        }
        if self.sample.pending() {
            self.sample.drain(asm, 0);
        }
        self.drain_exp(asm);
        if self.store.pending() {
            self.store.drain(asm, 0);
        }
    }
}
