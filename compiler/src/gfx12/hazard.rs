use alloc::vec::Vec;

use super::decode::{Dst, NULL, Src, Unit, VCC_LO};
use super::effects::VGPR_BASE;
use super::encode::{WAIT_ALU_SA_SDST_0, WAIT_ALU_VA_SDST_0, WAIT_ALU_VA_VCC_0, sopp};
use super::isa_defs as d;
use super::settle::At;

const SGPRS: usize = NULL as usize;
/// SALU instructions after which a scalar result is safe to read without a
/// wait.
const SAFE: u8 = 11;
const SAFE_FOR_SALU: u8 = 10;
const VCC: u128 = 0b11 << VCC_LO;
const NOP: u32 = 0b011_1111 << 25 | d::OP_V_NOP << 9;

/// `VALUReadSGPRHazard` and `WMMAHazard` (`aco_insert_NOPs.cpp:1603-1743`).
#[derive(Clone)]
pub(super) struct State {
    read: u64,
    salu: [u8; SGPRS],
    valu: u128,
    matrix: [u128; 2],
}

impl Default for State {
    fn default() -> Self {
        Self {
            read: 0,
            salu: [SAFE; SGPRS],
            valu: 0,
            matrix: [0; 2],
        }
    }
}

impl State {
    pub(super) fn join(&mut self, other: &Self) -> bool {
        let mut changed = other.read & !self.read != 0 || other.valu & !self.valu != 0;
        self.read |= other.read;
        self.valu |= other.valu;
        for (a, &b) in self.salu.iter_mut().zip(&other.salu) {
            changed |= b < *a;
            *a = b.min(*a);
        }
        for (a, &b) in self.matrix.iter_mut().zip(&other.matrix) {
            changed |= b & !*a != 0;
            *a |= b;
        }
        changed
    }

    pub(super) fn step(&mut self, at: &At<'_>, out: &mut Vec<u32>) {
        let valu = at.inst.unit == Unit::Valu;
        if !valu && !matches!(at.inst.unit, Unit::Salu | Unit::Sopp) {
            return;
        }
        let scalar = |r: &&u16| **r < NULL.into();
        let safe = if valu { SAFE } else { SAFE_FOR_SALU };
        let (mut late, mut read) = (false, 0u128);
        for &r in at.reads.iter().filter(scalar) {
            late |= self.salu[usize::from(r)] < safe;
            read |= 1 << r;
            self.read |= u64::from(valu) << (r / 2);
        }
        let unmade = self.valu & read;
        let mut imm = u16::MAX;
        if late {
            imm &= WAIT_ALU_SA_SDST_0;
            self.salu = [SAFE; SGPRS];
        }
        if unmade & VCC != 0 {
            imm &= WAIT_ALU_VA_VCC_0;
            self.valu &= !VCC;
        }
        if unmade & !VCC != 0 {
            imm &= WAIT_ALU_VA_SDST_0;
            self.valu &= VCC;
        }
        if imm != u16::MAX {
            out.push(sopp(d::OP_S_WAIT_ALU, imm));
        }

        let was_read = |r: &&u16| **r < NULL.into() && self.read >> (**r / 2) & 1 != 0;
        let again = at.writes.iter().filter(was_read);
        if valu {
            self.valu |= again.fold(0, |all, r| all | 1 << r);
            self.multiply(at, out);
        } else if at.inst.unit == Unit::Salu {
            self.salu
                .iter_mut()
                .for_each(|age| *age = (*age + 1).min(SAFE));
            again.for_each(|&r| self.salu[usize::from(r)] = 0);
        }
    }

    /// A `v_wmma` must not read as a matrix what the `v_wmma` before it wrote,
    /// unless a VALU instruction ran between.
    fn multiply(&mut self, at: &At<'_>, out: &mut Vec<u32>) {
        let wrote = core::mem::take(&mut self.matrix);
        if !at.inst.op.is(d::MATRIX) {
            return;
        }
        let (_, dwords) = at.inst.op.dwords_in(at.wave);
        let reads = |(s, n): (&Src, u8)| match *s {
            Src::Vgpr(r) => {
                (r..r.saturating_add(n)).any(|r| wrote[usize::from(r >> 7)] >> (r & 127) & 1 != 0)
            }
            _ => false,
        };
        if at.inst.src.iter().zip(dwords).take(2).any(reads) {
            out.push(NOP);
        }
        if let Dst::Vgpr(_) = at.inst.dst {
            for r in at.writes.iter().map(|r| r - VGPR_BASE) {
                self.matrix[usize::from(r >> 7)] |= 1 << (r & 127);
            }
        }
    }
}
