use crate::gfx12::encode::Asm;
use crate::gfx12::isa_defs as d;

const NONE: u8 = u8::MAX;

/// One of the counters of memory operations still in flight. Each register
/// holds the smallest `s_wait_*` count that guarantees its pending operation
/// has completed (`NONE` when no operation on this counter touches it).
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Counter {
    wait: u32,
    cap: u8,
    ordered: bool,
    rem: [u8; 256],
}

impl Counter {
    pub(super) fn new(wait: u32, cap: u8, ordered: bool) -> Self {
        Self {
            wait,
            cap,
            ordered,
            rem: [NONE; 256],
        }
    }

    pub(super) fn issue(&mut self, regs: impl IntoIterator<Item = u8>) {
        if self.ordered {
            for x in &mut self.rem {
                if *x != NONE {
                    *x = x.saturating_add(1).min(self.cap);
                }
            }
        }
        for r in regs {
            self.rem[r as usize] = 0;
        }
    }

    pub(super) fn remaining(&self, r: u8, w: u8) -> Option<u16> {
        let end = (r as usize + w as usize).min(self.rem.len());
        let need = *self.rem[r as usize..end].iter().min()?;
        (need != NONE).then_some(u16::from(need))
    }

    pub(super) fn settle(&mut self, remaining: u16) {
        for x in &mut self.rem {
            if *x != NONE && u16::from(*x) >= remaining {
                *x = NONE;
            }
        }
    }

    pub(super) fn drain(&mut self, asm: &mut Asm, remaining: u16) {
        asm.wait_sopp(self.wait, remaining);
        self.settle(remaining);
    }

    pub(super) fn pending(&self) -> bool {
        self.rem.iter().any(|&x| x != NONE)
    }

    pub(super) fn join(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for (a, &b) in self.rem.iter_mut().zip(&other.rem) {
            let m = (*a).min(b);
            if m != *a {
                *a = m;
                changed = true;
            }
        }
        changed
    }
}

#[derive(Clone, PartialEq, Eq)]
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
    /// VGPRs an in-flight `lds_param_load` writes on `expcnt`.
    vgpr_exp_load: [bool; 256],
    exp_pending: bool,
}

impl Default for WaitState {
    fn default() -> Self {
        Self {
            km: Counter::new(d::OP_S_WAIT_KMCNT, 30, false),
            load: Counter::new(d::OP_S_WAIT_LOADCNT, 62, true),
            sample: Counter::new(d::OP_S_WAIT_SAMPLECNT, 62, true),
            store: Counter::new(d::OP_S_WAIT_STORECNT, 62, true),
            ds: Counter::new(d::OP_S_WAIT_DSCNT, 62, true),
            vgpr_exp: [false; 256],
            vgpr_exp_load: [false; 256],
            exp_pending: false,
        }
    }
}

impl WaitState {
    pub(super) fn join(&mut self, other: &Self) -> bool {
        let mut changed = false;
        changed |= self.km.join(&other.km);
        changed |= self.load.join(&other.load);
        changed |= self.sample.join(&other.sample);
        changed |= self.store.join(&other.store);
        changed |= self.ds.join(&other.ds);
        for (a, &b) in self.vgpr_exp.iter_mut().zip(&other.vgpr_exp) {
            if b && !*a {
                *a = true;
                changed = true;
            }
        }
        for (a, &b) in self.vgpr_exp_load.iter_mut().zip(&other.vgpr_exp_load) {
            if b && !*a {
                *a = true;
                changed = true;
            }
        }
        if other.exp_pending && !self.exp_pending {
            self.exp_pending = true;
            changed = true;
        }
        changed
    }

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
                asm.wait_sopp(d::OP_S_WAIT_LOADCNT_DSCNT, (rl << 8) | rd);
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
        if (r..r.saturating_add(w)).any(|k| self.vgpr_exp_load[k as usize]) {
            self.drain_exp(asm);
        }
    }

    pub(super) fn note_export(&mut self, vgprs: impl IntoIterator<Item = u8>) {
        self.exp_pending = true;
        for r in vgprs {
            self.vgpr_exp[r as usize] = true;
        }
    }

    pub(super) fn note_exp_load(&mut self, r: u8) {
        self.exp_pending = true;
        self.vgpr_exp_load[r as usize] = true;
    }

    pub(super) fn drain_exp(&mut self, asm: &mut Asm) {
        if self.exp_pending {
            asm.wait_sopp(d::OP_S_WAIT_EXPCNT, 0);
            self.forget_exp();
        }
    }

    pub(super) fn forget_exp(&mut self) {
        self.exp_pending = false;
        self.vgpr_exp.fill(false);
        self.vgpr_exp_load.fill(false);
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

    pub(super) fn drain_all_for_barrier(&mut self, asm: &mut Asm) {
        if self.km.pending() {
            self.km.drain(asm, 0);
        }
        match (self.load.pending(), self.ds.pending()) {
            (true, true) => {
                asm.wait_sopp(d::OP_S_WAIT_LOADCNT_DSCNT, 0);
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
