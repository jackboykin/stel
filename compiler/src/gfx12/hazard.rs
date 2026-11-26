use crate::gfx12::encode::{
    Asm, Sdst, Src, WAIT_ALU_SA_SDST_0, WAIT_ALU_VA_SDST_0, WAIT_ALU_VA_VCC_0,
};
use crate::gfx12::isa_defs as d;

/// GFX12 `VALUReadSGPRHazard` tracker (`aco_insert_NOPs.cpp:1603-1682`).
pub(super) struct HazardState {
    sgpr_pair_read_by_valu: [bool; 64],
    /// Number of intervening SALU ops since SALU wrote `s` after VALU read `s/2`.
    /// `None` means no pending hazard.
    salu_wr_age: [Option<u8>; 124],
    valu_wr_pending: [bool; 124],
}

impl Default for HazardState {
    fn default() -> Self {
        Self {
            sgpr_pair_read_by_valu: [false; 64],
            salu_wr_age: [None; 124],
            valu_wr_pending: [false; 124],
        }
    }
}

impl HazardState {
    pub(super) fn clear_all(&mut self) {
        self.salu_wr_age.fill(None);
        self.valu_wr_pending.fill(false);
    }

    pub(super) fn before_alu(&mut self, asm: &mut Asm, is_valu: bool, srcs: &[Src]) {
        let expiry = if is_valu { 11 } else { 10 };
        let mut need_sa_sdst = false;
        let mut need_va_vcc = false;
        let mut need_va_sdst = false;

        for &s in srcs {
            let enc = s.enc();
            if enc >= 124 {
                continue;
            }
            let r = enc as usize;
            if let Some(age) = self.salu_wr_age[r]
                && age < expiry
            {
                need_sa_sdst = true;
            }
            if is_valu {
                self.sgpr_pair_read_by_valu[r / 2] = true;
            }
            if self.valu_wr_pending[r] {
                if r == 0x6a || r == 0x6b {
                    need_va_vcc = true;
                } else {
                    need_va_sdst = true;
                }
            }
        }

        if need_sa_sdst {
            asm.sopp(d::OP_S_WAITCNT_DEPCTR, WAIT_ALU_SA_SDST_0);
            self.salu_wr_age.fill(None);
        }
        if need_va_vcc {
            asm.sopp(d::OP_S_WAITCNT_DEPCTR, WAIT_ALU_VA_VCC_0);
            self.valu_wr_pending[0x6a] = false;
            self.valu_wr_pending[0x6b] = false;
        }
        if need_va_sdst {
            asm.sopp(d::OP_S_WAITCNT_DEPCTR, WAIT_ALU_VA_SDST_0);
            for (i, slot) in self.valu_wr_pending.iter_mut().enumerate() {
                if i != 0x6a && i != 0x6b {
                    *slot = false;
                }
            }
        }
    }

    pub(super) fn after_salu(&mut self, dst: Option<Sdst>, width: u8) {
        for age in self.salu_wr_age.iter_mut().flatten() {
            *age = age.saturating_add(1);
        }
        if let Some(sd) = dst {
            let base = sd.enc() as usize;
            if base < 124 {
                for k in 0..width as usize {
                    let r = base + k;
                    if r < 124 && self.sgpr_pair_read_by_valu[r / 2] {
                        self.salu_wr_age[r] = Some(0);
                    }
                }
            }
        }
    }

    pub(super) fn after_valu_sdst(&mut self, sdst: Sdst) {
        let r = sdst.enc() as usize;
        if r < 124 && self.sgpr_pair_read_by_valu[r / 2] {
            self.valu_wr_pending[r] = true;
        }
    }

    pub(super) fn resolve_at_branch(&mut self, asm: &mut Asm) {
        if self.salu_wr_age.iter().any(|a| a.is_some()) {
            asm.sopp(d::OP_S_WAITCNT_DEPCTR, WAIT_ALU_SA_SDST_0);
            self.salu_wr_age.fill(None);
        }
        if self.valu_wr_pending[0x6a] || self.valu_wr_pending[0x6b] {
            asm.sopp(d::OP_S_WAITCNT_DEPCTR, WAIT_ALU_VA_VCC_0);
            self.valu_wr_pending[0x6a] = false;
            self.valu_wr_pending[0x6b] = false;
        }
        if self.valu_wr_pending.iter().any(|&b| b) {
            asm.sopp(d::OP_S_WAITCNT_DEPCTR, WAIT_ALU_VA_SDST_0);
            self.valu_wr_pending.fill(false);
        }
    }
}
