//! Independent GFX12 hardware hazard checker over emitted machine code.
//!
//! Decodes the emitted words via `gfx12::decode`, rebuilds the machine CFG,
//! and runs a forward fixed-point analysis of the GFX12 ISA hazard state
//! machines as stated in mesa's `aco_insert_NOPs.cpp` (`handle_instruction_gfx11`
//! with `gfx_level >= GFX12`) and `aco_ir.cpp` (`parse_depctr_wait`), never
//! reading `gfx12/hazard.rs`:
//!
//! - `VALUReadSGPRHazard`: an SGPR pair read by VALU and later written by SALU
//!   (within 10 SALUs before an SALU read or 11 SALUs before a VALU read) or
//!   written by VALU (before a VALU read) requires an explicit `s_wait_alu`
//!   (`sa_sdst(0)`, `va_vcc(0)`, or `va_sdst(0)`) or an earlier instruction
//!   with the matching implicit depctr wait.
//! - `LdsDirectVMEMHazard`: an `ldsdir` (`ds_param_load`/`ds_direct_load`)
//!   writing a VGPR recently used by VMEM or DS requires `wait_vm_vsrc:0` (or
//!   an intervening VALU, export, `s_wait_alu depctr_vm_vsrc(0)`, or matching
//!   zero waitcnt).
//! - `LdsDirectVALUHazard`: an `ldsdir` writing a VGPR recently read or written
//!   by VALU requires `wait_va_vdst <= N` (0 if a transcendental ran since, or
//!   an intervening `va_vdst(0)` wait).
//! - `SendmsgDeallocVgprsHazard`: `s_sendmsg sendmsg(MSG_DEALLOC_VGPRS)`
//!   requires an immediately preceding `s_nop`.
//! - `WMMAHazard`: a `v_wmma` reading as a matrix a VGPR the `v_wmma`
//!   before it wrote requires a VALU instruction between the two.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::decode::{self, Dst, EXEC_HI, EXEC_LO, Inst, M0, NULL, Op, Src, Unit, VCC_HI, VCC_LO};
use crate::WaveSize;
use crate::record::CompileError;

const NUM_SGPRS: usize = NULL as usize;
const NUM_VGPRS: usize = 256;
const SALU_EXPIRY_VALU: u8 = 11;
const SALU_EXPIRY_SALU: u8 = 10;
const VALU_AGE_SAFE: u8 = 16;

/// GFX12 `s_sendmsg` immediate for `MSG_DEALLOC_VGPRS` (`aco_builder_h.py:97`).
const SENDMSG_DEALLOC_VGPRS: u16 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DepctrWait {
    va_vdst: u8,
    va_sdst: u8,
    vm_vsrc: u8,
    va_vcc: u8,
    sa_sdst: u8,
}

impl DepctrWait {
    const NONE: Self = Self {
        va_vdst: 15,
        va_sdst: 7,
        vm_vsrc: 7,
        va_vcc: 1,
        sa_sdst: 1,
    };

    const ALL_ZERO: Self = Self {
        va_vdst: 0,
        va_sdst: 0,
        vm_vsrc: 0,
        va_vcc: 0,
        sa_sdst: 0,
    };
}

/// Implicit and explicit `s_wait_alu` (`s_waitcnt_depctr`) effects of `inst`
/// (`aco_ir.cpp:parse_depctr_wait` + `aco_insert_NOPs.cpp:1446-1447`).
fn parse_depctr_wait(inst: &Inst) -> DepctrWait {
    let mut w = DepctrWait::NONE;
    match inst.unit {
        Unit::Buffer | Unit::Global | Unit::Scratch | Unit::Image => {
            w.va_vdst = 0;
            w.sa_sdst = 0;
            w.va_sdst = 0;
            w.va_vcc = 0;
        }
        Unit::Lds | Unit::Export => {
            w.va_vdst = 0;
        }
        Unit::Smem => {
            w.sa_sdst = 0;
            w.va_sdst = 0;
            w.va_vcc = 0;
        }
        Unit::LdsDir => {
            w.va_vdst = inst.ldsdir.wait_vdst;
            w.vm_vsrc = if inst.ldsdir.wait_vsrc { 7 } else { 0 };
        }
        Unit::Sopp => match inst.op {
            Op::SWaitAlu => {
                let imm = inst.imm;
                w.va_vdst = ((imm >> 12) & 0xf) as u8;
                w.va_sdst = ((imm >> 9) & 0x7) as u8;
                w.vm_vsrc = ((imm >> 2) & 0x7) as u8;
                w.va_vcc = ((imm >> 1) & 0x1) as u8;
                w.sa_sdst = (imm & 0x1) as u8;
            }
            Op::SWaitIdle => w = DepctrWait::ALL_ZERO,
            Op::SCbranchVccz | Op::SCbranchVccnz => {
                w.va_vcc = 0;
                w.sa_sdst = 0;
            }
            Op::SCbranchScc0 | Op::SCbranchScc1 => {
                w.sa_sdst = 0;
            }
            _ => {}
        },
        Unit::Valu => {
            if matches!(inst.dst, Dst::Sgpr(_)) || matches!(inst.sdst, Dst::Sgpr(_)) {
                w.sa_sdst = 0;
            }
        }
        Unit::Salu => {
            let mut note_sgpr = |r: u8| {
                if r < VCC_LO {
                    w.va_sdst = 0;
                } else if r <= VCC_HI {
                    w.va_vcc = 0;
                }
            };
            let (result, source) = inst.op.dwords();
            for (&s, dwords) in inst.src.iter().zip(source) {
                if let Src::Sgpr(r) = s {
                    (0..dwords).for_each(|k| note_sgpr(r.saturating_add(k)));
                }
            }
            if let Dst::Sgpr(r) = inst.dst {
                (0..result).for_each(|k| note_sgpr(r.saturating_add(k)));
            }
        }
    }
    w
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VgprSet([u64; 4]);

impl VgprSet {
    const EMPTY: Self = Self([0; 4]);

    fn set(&mut self, r: u8) {
        self.0[usize::from(r >> 6)] |= 1u64 << (r & 63);
    }

    fn set_range(&mut self, start: u8, count: u8) {
        for k in 0..count {
            self.set(start.saturating_add(k));
        }
    }

    fn contains(&self, r: u8) -> bool {
        (self.0[usize::from(r >> 6)] >> (r & 63)) & 1 != 0
    }

    fn clear(&mut self) {
        self.0 = [0; 4];
    }

    fn join(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for (a, &b) in self.0.iter_mut().zip(&other.0) {
            if (*a | b) != *a {
                *a |= b;
                changed = true;
            }
        }
        changed
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct HazardState {
    /// SGPR pairs (`reg / 2`, for `reg < NULL`) previously read by a VALU.
    sgpr_read_by_valu: u64,
    /// SGPRs (`reg < NULL`) read by VALU and then written by VALU.
    valu_then_valu: u128,
    /// SGPRs (`reg < NULL`) read by VALU and then written by SALU: number of
    /// non-SOPP SALU instructions elapsed since the write (`0..11`, `11` = expired).
    valu_then_salu: [u8; NUM_SGPRS],
    /// VGPRs used (read or written) by pending VMEM load / sample / store / DS
    /// for `LdsDirectVMEMHazard`.
    vgpr_vmem_load: VgprSet,
    vgpr_vmem_sample: VgprSet,
    vgpr_vmem_store: VgprSet,
    vgpr_ds: VgprSet,
    /// Minimum non-transcendental VALU instructions since the last VALU read or
    /// write of each VGPR (`0..16`, `16` = safe) for `LdsDirectVALUHazard`.
    valu_age: [u8; NUM_VGPRS],
    vgpr_wmma: VgprSet,
    /// True iff the immediately preceding instruction on all paths was `s_nop`.
    prev_is_snop: bool,
}

impl Default for HazardState {
    fn default() -> Self {
        Self {
            sgpr_read_by_valu: 0,
            valu_then_valu: 0,
            valu_then_salu: [SALU_EXPIRY_VALU; NUM_SGPRS],
            vgpr_vmem_load: VgprSet::EMPTY,
            vgpr_vmem_sample: VgprSet::EMPTY,
            vgpr_vmem_store: VgprSet::EMPTY,
            vgpr_ds: VgprSet::EMPTY,
            valu_age: [VALU_AGE_SAFE; NUM_VGPRS],
            vgpr_wmma: VgprSet::EMPTY,
            prev_is_snop: false,
        }
    }
}

impl HazardState {
    fn join(&mut self, other: &Self) -> bool {
        let mut changed = false;
        if (self.sgpr_read_by_valu | other.sgpr_read_by_valu) != self.sgpr_read_by_valu {
            self.sgpr_read_by_valu |= other.sgpr_read_by_valu;
            changed = true;
        }
        if (self.valu_then_valu | other.valu_then_valu) != self.valu_then_valu {
            self.valu_then_valu |= other.valu_then_valu;
            changed = true;
        }
        for (a, &b) in self.valu_then_salu.iter_mut().zip(&other.valu_then_salu) {
            if b < *a {
                *a = b;
                changed = true;
            }
        }
        changed |= self.vgpr_vmem_load.join(&other.vgpr_vmem_load);
        changed |= self.vgpr_vmem_sample.join(&other.vgpr_vmem_sample);
        changed |= self.vgpr_vmem_store.join(&other.vgpr_vmem_store);
        changed |= self.vgpr_ds.join(&other.vgpr_ds);
        for (a, &b) in self.valu_age.iter_mut().zip(&other.valu_age) {
            if b < *a {
                *a = b;
                changed = true;
            }
        }
        changed |= self.vgpr_wmma.join(&other.vgpr_wmma);
        if self.prev_is_snop && !other.prev_is_snop {
            self.prev_is_snop = false;
            changed = true;
        }
        changed
    }

    fn clear_vmem_ds_vgprs(&mut self) {
        self.vgpr_vmem_load.clear();
        self.vgpr_vmem_sample.clear();
        self.vgpr_vmem_store.clear();
        self.vgpr_ds.clear();
    }
}

fn sgpr_name(r: u8) -> String {
    match r {
        VCC_LO => "vcc_lo".into(),
        VCC_HI => "vcc_hi".into(),
        NULL => "null".into(),
        M0 => "m0".into(),
        EXEC_LO => "exec_lo".into(),
        EXEC_HI => "exec_hi".into(),
        0..=105 => format!("s{r}"),
        108..=123 => format!("ttmp{}", r - 108),
        _ => format!("s{r}"),
    }
}

fn collect_sgpr_reads(inst: &Inst, wave: WaveSize, out: &mut Vec<u8>) {
    out.clear();
    let mut push = |r: u8| {
        if r < NULL {
            out.push(r);
        }
    };
    match inst.unit {
        Unit::Valu => {
            for (&s, dwords) in inst.src.iter().zip(inst.op.dwords_in(wave).1) {
                if let Src::Sgpr(r) = s {
                    (0..dwords).for_each(|k| push(r.saturating_add(k)));
                }
            }
            if let Some(y) = inst.dual {
                for &s in &y.src {
                    if let Src::Sgpr(r) = s {
                        push(r);
                    }
                }
            }
        }
        Unit::Salu => {
            if matches!(inst.op, Op::SAddkCoI32 | Op::SMulkI32)
                && let Dst::Sgpr(r) = inst.dst
            {
                push(r);
            }
            for (&s, dwords) in inst.src.iter().zip(inst.op.dwords().1) {
                if let Src::Sgpr(r) = s {
                    (0..dwords).for_each(|k| push(r.saturating_add(k)));
                }
            }
        }
        Unit::Sopp if matches!(inst.op, Op::SCbranchVccz | Op::SCbranchVccnz) => {
            (0..wave.mask_dwords()).for_each(|k| push(VCC_LO + k));
        }
        _ => {}
    }
}

fn check_and_step_valu_read_sgpr(
    pc: usize,
    inst: &Inst,
    wait: DepctrWait,
    state: &mut HazardState,
    verify: bool,
    wave: WaveSize,
) -> Result<(), CompileError> {
    let is_valu = inst.unit == Unit::Valu;
    let is_salu_read =
        inst.unit == Unit::Salu || matches!(inst.op, Op::SCbranchVccz | Op::SCbranchVccnz);

    if is_valu || is_salu_read {
        let mut reads = Vec::new();
        collect_sgpr_reads(inst, wave, &mut reads);
        for r in reads {
            if verify {
                check_sgpr_read(pc, inst, wait, state, r)?;
            }
            if is_valu {
                state.sgpr_read_by_valu |= 1u64 << (r / 2);
            }
        }
    }

    if wait.sa_sdst == 0 {
        state.valu_then_salu.fill(SALU_EXPIRY_VALU);
    } else if inst.unit == Unit::Salu {
        for age in &mut state.valu_then_salu {
            if *age < SALU_EXPIRY_VALU {
                *age += 1;
            }
        }
    }

    let vcc = (1u128 << VCC_LO) | (1u128 << VCC_HI);
    if wait.va_sdst == 0 {
        state.valu_then_valu &= vcc;
    }
    if wait.va_vcc == 0 {
        state.valu_then_valu &= !vcc;
    }

    if is_valu {
        for (dst, dwords) in [(inst.dst, 1), (inst.sdst, wave.mask_dwords())] {
            let Dst::Sgpr(r) = dst else { continue };
            for reg in (r..NULL).take(usize::from(dwords)) {
                if (state.sgpr_read_by_valu >> (reg / 2)) & 1 != 0 {
                    state.valu_then_valu |= 1u128 << reg;
                }
            }
        }
    } else if inst.unit == Unit::Salu
        && let Dst::Sgpr(r) = inst.dst
    {
        for k in 0..inst.op.dwords().0 {
            let reg = r.saturating_add(k);
            if reg < NULL && (state.sgpr_read_by_valu >> (reg / 2)) & 1 != 0 {
                state.valu_then_salu[usize::from(reg)] = 0;
            }
        }
    }

    Ok(())
}

/// Refuses a read of `r` that a `VALUReadSGPRHazard` still covers.
fn check_sgpr_read(
    pc: usize,
    inst: &Inst,
    wait: DepctrWait,
    state: &HazardState,
    r: u8,
) -> Result<(), CompileError> {
    let is_valu = inst.unit == Unit::Valu;
    let expiry = if is_valu {
        SALU_EXPIRY_VALU
    } else {
        SALU_EXPIRY_SALU
    };
    let age = state.valu_then_salu[usize::from(r)];
    if age < expiry {
        return Err(CompileError::new(format!(
            "hazardcheck: word {pc} (byte {:#x}) {} reads {} written by SALU {age} SALUs ago after VALU read (VALUReadSGPRHazard, need s_wait_alu depctr_sa_sdst(0))",
            pc * 4,
            inst.op.name(),
            sgpr_name(r),
        )));
    }
    if !is_valu || (state.valu_then_valu >> r) & 1 == 0 {
        return Ok(());
    }
    let (dep, waited) = if r == VCC_LO || r == VCC_HI {
        ("depctr_va_vcc(0)", wait.va_vcc == 0)
    } else {
        ("depctr_va_sdst(0)", wait.va_sdst == 0)
    };
    if waited {
        return Ok(());
    }
    Err(CompileError::new(format!(
        "hazardcheck: word {pc} (byte {:#x}) {} reads {} written by VALU after VALU read (VALUReadSGPRHazard, need s_wait_alu {dep})",
        pc * 4,
        inst.op.name(),
        sgpr_name(r)
    )))
}

fn record_vmem_ds_vgprs(inst: &Inst, state: &mut HazardState) {
    match inst.unit {
        Unit::Buffer => {
            let is_store =
                inst.op.is(decode::STORE) || (inst.op.is(decode::ATOMIC) && inst.dst == Dst::None);
            let target = if is_store {
                &mut state.vgpr_vmem_store
            } else {
                &mut state.vgpr_vmem_load
            };
            let addr_n = u8::from(inst.mem.idxen) + u8::from(inst.mem.offen);
            target.set_range(inst.mem.vaddr, addr_n);
            let data_n = inst.op.shape().data + u8::from(!is_store && inst.mem.tfe);
            target.set_range(inst.mem.data, data_n);
        }
        Unit::Global => {
            let target = if inst.dst == Dst::None {
                &mut state.vgpr_vmem_store
            } else {
                &mut state.vgpr_vmem_load
            };
            let n = inst.op.shape().data;
            let addr_n = if inst.mem.base == NULL { 2 } else { 1 };
            target.set_range(inst.mem.vaddr, addr_n);
            if !inst.op.is(decode::LOAD) {
                target.set_range(inst.mem.data, n);
            }
            if let Dst::Vgpr(d) = inst.dst {
                target.set_range(d, inst.op.shape().out);
            }
        }
        Unit::Scratch => {
            let target = if inst.dst == Dst::None {
                &mut state.vgpr_vmem_store
            } else {
                &mut state.vgpr_vmem_load
            };
            let n = inst.op.shape().data;
            if inst.mem.offen {
                target.set_range(inst.mem.vaddr, 1);
            }
            if inst.op.is(decode::STORE) {
                target.set_range(inst.mem.data, n);
            }
            if let Dst::Vgpr(d) = inst.dst {
                target.set_range(d, n);
            }
        }
        Unit::Image => {
            let g = inst.img;
            let is_store = decode::image_returns_nothing(inst);
            let target = if is_store {
                &mut state.vgpr_vmem_store
            } else if decode::is_image_sample(inst.op) {
                &mut state.vgpr_vmem_sample
            } else {
                &mut state.vgpr_vmem_load
            };
            let raw = decode::image_coord_count(inst.op, g.dim);
            let n_coords = if g.a16 { raw.div_ceil(2) } else { raw };
            let slots = if decode::is_image_sample(inst.op) {
                4
            } else {
                5
            };
            for &v in &g.addr[..n_coords.min(slots)] {
                target.set(v);
            }
            if n_coords > slots {
                target.set_range(g.addr[slots - 1], (n_coords - slots + 1) as u8);
            }
            let reads_data = decode::image_reads_data(inst.op);
            target.set_range(g.data, decode::image_data_dwords(inst.op, g, reads_data));
        }
        Unit::Lds => {
            state.vgpr_ds.set(inst.mem.base);
            let n = inst.op.shape().data;
            if decode::ds_reads_data(inst.op) {
                state.vgpr_ds.set_range(inst.mem.data, n);
            }
            if inst.op == Op::DsCmpstoreRtnB32 {
                state.vgpr_ds.set(inst.mem.data1);
            }
            if let (false, Dst::Vgpr(d)) = (inst.op.is(decode::STORE), inst.dst) {
                state.vgpr_ds.set_range(d, n);
            }
        }
        _ => {}
    }
}

fn check_and_step_ldsdir_hazards(
    pc: usize,
    inst: &Inst,
    wait: DepctrWait,
    state: &mut HazardState,
    verify: bool,
    wave: WaveSize,
) -> Result<(), CompileError> {
    // LdsDirectVALUHazard: check before applying ldsdir's own wait_va_vdst.
    if inst.unit == Unit::LdsDir
        && let Dst::Vgpr(d) = inst.dst
    {
        let age = state.valu_age[usize::from(d)];
        if verify && age < VALU_AGE_SAFE && inst.ldsdir.wait_vdst > age {
            return Err(CompileError::new(format!(
                "hazardcheck: word {pc} (byte {:#x}) {} writes v{d} with wait_va_vdst:{}, but VALU used v{d} {age} VALUs ago (LdsDirectVALUHazard)",
                pc * 4,
                inst.op.name(),
                inst.ldsdir.wait_vdst
            )));
        }
    }

    // LdsDirectVMEMHazard: check if ldsdir skips waiting on vm_vsrc.
    if inst.unit == Unit::LdsDir
        && let Dst::Vgpr(d) = inst.dst
        && wait.vm_vsrc > 0
        && verify
        && (state.vgpr_vmem_load.contains(d)
            || state.vgpr_vmem_sample.contains(d)
            || state.vgpr_vmem_store.contains(d)
            || state.vgpr_ds.contains(d))
    {
        return Err(CompileError::new(format!(
            "hazardcheck: word {pc} (byte {:#x}) {} writes v{d} with wait_vm_vsrc:1 while VMEM/DS uses v{d} (LdsDirectVMEMHazard)",
            pc * 4,
            inst.op.name()
        )));
    }

    // Update LdsDirectVMEMHazard tracking (`aco_insert_NOPs.cpp:1687-1732`).
    record_vmem_ds_vgprs(inst, state);
    if matches!(inst.unit, Unit::Valu | Unit::Export) || wait.vm_vsrc == 0 {
        state.clear_vmem_ds_vgprs();
    } else {
        match inst.op {
            Op::SWaitIdle => state.clear_vmem_ds_vgprs(),
            Op::SWaitLoadcnt if (inst.imm & 0x3f) == 0 => state.vgpr_vmem_load.clear(),
            Op::SWaitSamplecnt if (inst.imm & 0x3f) == 0 => state.vgpr_vmem_sample.clear(),
            Op::SWaitStorecnt if (inst.imm & 0x3f) == 0 => state.vgpr_vmem_store.clear(),
            Op::SWaitDscnt if (inst.imm & 0x3f) == 0 => state.vgpr_ds.clear(),
            Op::SWaitLoadcntDscnt => {
                if ((inst.imm >> 8) & 0x3f) == 0 {
                    state.vgpr_vmem_load.clear();
                }
                if (inst.imm & 0x3f) == 0 {
                    state.vgpr_ds.clear();
                }
            }
            Op::SWaitStorecntDscnt => {
                if ((inst.imm >> 8) & 0x3f) == 0 {
                    state.vgpr_vmem_store.clear();
                }
                if (inst.imm & 0x3f) == 0 {
                    state.vgpr_ds.clear();
                }
            }
            _ => {}
        }
    }

    // Update LdsDirectVALUHazard tracking.
    if wait.va_vdst == 0 {
        state.valu_age.fill(VALU_AGE_SAFE);
    } else if inst.unit == Unit::Valu && inst.op != Op::VNop {
        let trans = inst.op.is(decode::TRANS);
        for age in &mut state.valu_age {
            if *age < VALU_AGE_SAFE {
                *age = if trans { 0 } else { *age + 1 };
            }
        }
        let (result, source) = inst.op.dwords_in(wave);
        let mut touch = |r: u8, dwords: u8| {
            let ages = state.valu_age.iter_mut().skip(usize::from(r));
            ages.take(usize::from(dwords)).for_each(|age| *age = 0);
        };
        for (&s, &dwords) in inst.src.iter().zip(&source) {
            if let Src::Vgpr(r) = s {
                touch(r, dwords);
            }
        }
        if let Dst::Vgpr(r) = inst.dst {
            touch(r, result);
        }
        if let Some(y) = inst.dual {
            for &s in &y.src {
                if let Src::Vgpr(r) = s {
                    touch(r, 1);
                }
            }
            touch(y.dst, 1);
        }
    }

    Ok(())
}

fn check_and_step_wmma(
    pc: usize,
    inst: &Inst,
    state: &mut HazardState,
    verify: bool,
    wave: WaveSize,
) -> Result<(), CompileError> {
    if inst.unit != Unit::Valu {
        return Ok(());
    }
    let wrote = core::mem::replace(&mut state.vgpr_wmma, VgprSet::EMPTY);
    if !inst.op.is(super::isa_defs::MATRIX) {
        return Ok(());
    }
    let (result, source) = inst.op.dwords_in(wave);
    for (&s, &dwords) in inst.src.iter().zip(&source).take(2) {
        if let Src::Vgpr(r) = s
            && let Some(k) = (0..dwords).find(|&k| wrote.contains(r.saturating_add(k)))
            && verify
        {
            return Err(CompileError::new(format!(
                "hazardcheck: word {pc} (byte {:#x}) {} reads v{} written by the v_wmma before it (WMMAHazard, need a VALU instruction between)",
                pc * 4,
                inst.op.name(),
                r.saturating_add(k),
            )));
        }
    }
    if let Dst::Vgpr(d) = inst.dst {
        state.vgpr_wmma.set_range(d, result);
    }
    Ok(())
}

fn step_block(
    cfg: &decode::MachineCfg,
    blk_idx: usize,
    state: &mut HazardState,
    verify: bool,
    wave: WaveSize,
) -> Result<(), CompileError> {
    let blk = &cfg.blocks[blk_idx];
    for di in &cfg.insts[blk.start..blk.end] {
        let inst = &di.inst;
        if verify
            && inst.op == Op::SSendmsg
            && inst.imm == SENDMSG_DEALLOC_VGPRS
            && !state.prev_is_snop
        {
            return Err(CompileError::new(format!(
                "hazardcheck: word {} (byte {:#x}) s_sendmsg(MSG_DEALLOC_VGPRS) requires an immediately preceding s_nop",
                di.pc,
                di.pc * 4
            )));
        }
        let wait = parse_depctr_wait(inst);
        check_and_step_valu_read_sgpr(di.pc, inst, wait, state, verify, wave)?;
        check_and_step_ldsdir_hazards(di.pc, inst, wait, state, verify, wave)?;
        check_and_step_wmma(di.pc, inst, state, verify, wave)?;
        state.prev_is_snop = inst.op == Op::SNop;
    }
    Ok(())
}

/// Verify GFX12 hardware hazard mitigations over `&code[..exec_size / 4]`.
pub fn check(code: &[u32], wave: WaveSize) -> Result<(), CompileError> {
    super::check_cfg(
        "hazardcheck",
        code,
        HazardState::join,
        |cfg, b, state, verify| step_block(cfg, b, state, verify, wave),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile_compute;
    use crate::tests::{assemble, assemble_at, replace_first_op, ssbo_layout, words};

    fn check(code: &[u32]) -> Result<(), CompileError> {
        super::check(code, WaveSize::W32)
    }

    const S_NOP_0: u32 = 0xbf80_0000;

    #[test]
    fn plant_stripped_wait_alu_on_compiled_shader() {
        let spv = words(include_bytes!("../../tests/shaders/stress_fma.spv"));
        let layout = ssbo_layout(1, 16);
        let sh =
            compile_compute(&spv, "main", &Default::default(), &layout, WaveSize::W32).unwrap();
        let exec = &sh.code[..sh.exec_size / 4];
        check(exec).unwrap();

        let stripped = replace_first_op(exec, Op::SWaitAlu, S_NOP_0);
        let err = check(&stripped).unwrap_err();
        assert!(
            err.msg.contains("VALUReadSGPRHazard"),
            "expected VALUReadSGPRHazard, got: {err}"
        );
    }

    #[test]
    fn plant_valu_read_sgpr_salu_write_across_branch_and_loop() {
        // VALU reads s0 (pair s[0:1]), branch skips s_wait_alu after SALU writes s1,
        // join reads s1 in SALU within 10 SALUs -> hazard on the skipped path.
        let across_branch = assemble(
            r#"
            v_add_nc_u32 v0, s0, v0
            s_add_co_u32 s1, s2, 1
            s_cbranch_execz .Lskip
            s_wait_alu depctr_sa_sdst(0)
        .Lskip:
            s_add_co_u32 s3, s1, 2
            s_endpgm
            "#,
        );
        let err = check(&across_branch).unwrap_err();
        assert!(
            err.msg.contains("VALUReadSGPRHazard") && err.msg.contains("s1"),
            "got: {err}"
        );

        // 10 intervening SALUs expire the hazard for an SALU read, but NOT for a VALU read (needs 11).
        let ten_salus_for_salu = assemble(
            r#"
            v_add_nc_u32 v0, s0, v0
            s_mov_b32 s1, 1
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_add_co_u32 s3, s1, 2
            s_endpgm
            "#,
        );
        check(&ten_salus_for_salu).unwrap();

        let ten_salus_for_valu = assemble(
            r#"
            v_add_nc_u32 v0, s0, v0
            s_mov_b32 s1, 1
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            s_mov_b32 s4, 0
            v_add_nc_u32 v1, s1, v0
            s_endpgm
            "#,
        );
        let err = check(&ten_salus_for_valu).unwrap_err();
        assert!(
            err.msg.contains("VALUReadSGPRHazard") && err.msg.contains("s1"),
            "got: {err}"
        );

        // SALU write on a loop back-edge into a pair read by VALU at the loop header.
        let back_edge = assemble(
            r#"
        .Lloop:
            v_add_nc_u32 v0, s0, v0
            s_mov_b32 s0, 7
            s_cbranch_execnz .Lloop
            s_endpgm
            "#,
        );
        let err = check(&back_edge).unwrap_err();
        assert!(
            err.msg.contains("VALUReadSGPRHazard") && err.msg.contains("s0"),
            "got: {err}"
        );
    }

    #[test]
    fn plant_valu_read_sgpr_valu_write_vcc_and_sdst() {
        // VALU reads vcc_lo -> VALU writes vcc_lo -> VALU reads vcc_lo without va_vcc(0).
        let vcc_bad = assemble(
            r#"
            v_cndmask_b32_e32 v0, v1, v2, vcc_lo
            v_cmp_eq_u32_e32 vcc_lo, v0, v1
            v_cndmask_b32_e32 v3, v1, v2, vcc_lo
            s_endpgm
            "#,
        );
        let err = check(&vcc_bad).unwrap_err();
        assert!(
            err.msg.contains("depctr_va_vcc(0)") && err.msg.contains("vcc_lo"),
            "got: {err}"
        );

        let vcc_ok = assemble(
            r#"
            v_cndmask_b32_e32 v0, v1, v2, vcc_lo
            v_cmp_eq_u32_e32 vcc_lo, v0, v1
            s_wait_alu depctr_va_vcc(0)
            v_cndmask_b32_e32 v3, v1, v2, vcc_lo
            s_endpgm
            "#,
        );
        check(&vcc_ok).unwrap();

        // VALU reads s4 -> VALU writes s5 (same pair) -> VALU reads s5 without va_sdst(0).
        let sdst_bad = assemble(
            r#"
            v_add_nc_u32 v0, s4, v1
            v_readfirstlane_b32 s5, v0
            v_add_nc_u32 v2, s5, v1
            s_endpgm
            "#,
        );
        let err = check(&sdst_bad).unwrap_err();
        assert!(
            err.msg.contains("depctr_va_sdst(0)") && err.msg.contains("s5"),
            "got: {err}"
        );
    }

    #[test]
    fn a_lane_mask_is_read_as_wide_as_the_wave() {
        let code = crate::tests::assemble_at(
            WaveSize::W64,
            r#"
            v_cndmask_b32_e64 v0, v1, v2, s[4:5]
            s_mov_b32 s5, 0
            v_cndmask_b32_e64 v3, v1, v2, s[4:5]
            s_endpgm
            "#,
        );
        super::check(&code, WaveSize::W32).unwrap();
        let err = super::check(&code, WaveSize::W64).unwrap_err();
        assert!(
            err.msg.contains("VALUReadSGPRHazard") && err.msg.contains("s5"),
            "got: {err}"
        );
    }

    #[test]
    fn a_lane_mask_is_written_as_wide_as_the_wave() {
        let read_after = |wait: &str| {
            let text = format!(
                "v_add_nc_u32 v0, s5, v1\n\
                 v_cmp_eq_u32_e64 s[4:5], v0, v1\n\
                 {wait}\n\
                 v_add_nc_u32 v2, s5, v1\n\
                 s_endpgm"
            );
            crate::tests::assemble_at(WaveSize::W64, &text)
        };
        let bare = read_after("");
        super::check(&bare, WaveSize::W32).unwrap();
        let err = super::check(&bare, WaveSize::W64).unwrap_err();
        assert!(
            err.msg.contains("depctr_va_sdst(0)") && err.msg.contains("s5"),
            "got: {err}"
        );
        super::check(&read_after("s_wait_alu depctr_va_sdst(0)"), WaveSize::W64).unwrap();
    }

    #[test]
    fn plant_ldsdir_vmem_valu_and_sendmsg_dealloc_hazards() {
        let lds_vmem_bad = assemble(
            r#"
            buffer_load_b32 v4, v0, s[0:3], null offen
            ds_param_load v4, attr0.x wait_va_vdst:0 wait_vm_vsrc:1
            s_endpgm
            "#,
        );
        let err = check(&lds_vmem_bad).unwrap_err();
        assert!(err.msg.contains("LdsDirectVMEMHazard"), "got: {err}");

        let lds_vmem_ok = assemble(
            r#"
            buffer_load_b32 v4, v0, s[0:3], null offen
            ds_param_load v4, attr0.x wait_va_vdst:0 wait_vm_vsrc:0
            s_endpgm
            "#,
        );
        check(&lds_vmem_ok).unwrap();

        let lds_valu_bad = assemble(
            r#"
            v_add_nc_u32 v4, v0, v1
            ds_param_load v4, attr0.x wait_va_vdst:2 wait_vm_vsrc:0
            s_endpgm
            "#,
        );
        let err = check(&lds_valu_bad).unwrap_err();
        assert!(err.msg.contains("LdsDirectVALUHazard"), "got: {err}");

        let dealloc_ok = assemble(
            r#"
            s_nop 0
            s_sendmsg sendmsg(MSG_DEALLOC_VGPRS)
            s_endpgm
            "#,
        );
        check(&dealloc_ok).unwrap();
        let dealloc_bad = assemble(
            r#"
            s_mov_b32 s0, 1
            s_sendmsg sendmsg(MSG_DEALLOC_VGPRS)
            s_endpgm
            "#,
        );
        let err = check(&dealloc_bad).unwrap_err();
        assert!(err.msg.contains("MSG_DEALLOC_VGPRS"), "got: {err}");
    }

    #[test]
    fn plant_wmma_reading_the_wmma_before_it() {
        let program = |between: &str| {
            assemble(&format!(
                r#"
                v_wmma_f32_16x16x16_f16 v[0:7], v[8:11], v[12:15], v[0:7]
                s_cbranch_execz .Ljoin
                ds_load_b128 v[4:7], v16
                {between}
            .Ljoin:
                v_wmma_f32_16x16x16_f16 v[20:27], v[4:7], v[12:15], v[20:27]
                s_endpgm
                "#
            ))
        };
        let err = check(&program("s_nop 0")).unwrap_err();
        assert!(
            err.msg.contains("WMMAHazard") && err.msg.contains("v4"),
            "got: {err}"
        );
        check(&program("v_nop")).unwrap_err();

        let settled = assemble(
            r#"
            v_wmma_f32_16x16x16_f16 v[0:7], v[8:11], v[12:15], v[0:7]
            ds_load_b128 v[4:7], v16
            v_nop
            v_wmma_f32_16x16x16_f16 v[20:27], v[4:7], v[12:15], v[20:27]
            v_wmma_f32_16x16x16_f16 v[0:7], v[8:11], v[12:15], v[20:27]
            s_endpgm
            "#,
        );
        check(&settled).unwrap();

        // A product of bytes reads two registers of each matrix.
        let bytes = |b: &str| {
            assemble(&format!(
                r#"
                v_wmma_i32_16x16x16_iu8 v[0:7], v[8:9], v[10:11], v[0:7]
                v_wmma_i32_16x16x16_iu8 v[20:27], v[12:13], {b}, v[20:27]
                s_endpgm
                "#
            ))
        };
        let err = check(&bytes("v[6:7]")).unwrap_err();
        assert!(err.msg.contains("v6"), "got: {err}");
        check(&bytes("v[14:15]")).unwrap();
    }

    #[test]
    fn a_wmma_wrote_the_registers_its_wave_holds_a_matrix_in() {
        let wide = |b: &str| {
            let text = format!(
                r#"
                v_wmma_i32_16x16x16_iu8 v[0:3], v8, v10, v[0:3]
                v_wmma_i32_16x16x16_iu8 v[20:23], v12, {b}, v[20:23]
                s_endpgm
                "#
            );
            super::check(&assemble_at(WaveSize::W64, &text), WaveSize::W64)
        };
        let err = wide("v3").unwrap_err();
        assert!(err.msg.contains("WMMAHazard") && err.msg.contains("v3"));
        wide("v4").unwrap();
        let halves = assemble_at(
            WaveSize::W64,
            r#"
            v_wmma_f32_16x16x16_f16 v[0:3], v[8:9], v[10:11], v[0:3]
            v_wmma_f32_16x16x16_f16 v[20:23], v[4:5], v[6:7], v[20:23]
            s_endpgm
            "#,
        );
        super::check(&halves, WaveSize::W64).unwrap();
        check(&halves).unwrap_err();
    }
}
