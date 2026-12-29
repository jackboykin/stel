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

use alloc::vec::Vec;

use super::decode::{self, Dst, Inst, NULL, Op, Src, Unit, VCC_HI, VCC_LO};
use super::effects::{VGPR_BASE, collect_reads_writes};
use super::waitcheck::{Counter, counts_on, reg_name, waits};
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

    fn contains(&self, r: u8) -> bool {
        (self.0[usize::from(r >> 6)] >> (r & 63)) & 1 != 0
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
    vgpr_vmem: [(Counter, VgprSet); 4],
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
            vgpr_vmem: [Counter::Load, Counter::Sample, Counter::Store, Counter::Ds]
                .map(|counter| (counter, VgprSet::EMPTY)),
            valu_age: [VALU_AGE_SAFE; NUM_VGPRS],
            vgpr_wmma: VgprSet::EMPTY,
            prev_is_snop: false,
        }
    }
}

impl HazardState {
    fn join(&mut self, other: &Self) -> bool {
        let (read, wrote) = (self.sgpr_read_by_valu, self.valu_then_valu);
        self.sgpr_read_by_valu |= other.sgpr_read_by_valu;
        self.valu_then_valu |= other.valu_then_valu;
        let mut changed = (read, wrote) != (self.sgpr_read_by_valu, self.valu_then_valu);
        let ages = self.valu_then_salu.iter_mut().zip(&other.valu_then_salu);
        for (a, &b) in ages.chain(self.valu_age.iter_mut().zip(&other.valu_age)) {
            changed |= b < *a;
            *a = b.min(*a);
        }
        for ((_, a), (_, b)) in self.vgpr_vmem.iter_mut().zip(&other.vgpr_vmem) {
            changed |= a.join(b);
        }
        changed |= self.vgpr_wmma.join(&other.vgpr_wmma);
        if self.prev_is_snop && !other.prev_is_snop {
            self.prev_is_snop = false;
            changed = true;
        }
        changed
    }
}

fn sgprs(regs: &[u16]) -> impl Iterator<Item = u8> + '_ {
    let below = regs.iter().filter(|&&r| r < u16::from(NULL));
    below.map(|&r| r as u8)
}

fn vgprs(regs: &[u16]) -> impl Iterator<Item = u8> + '_ {
    let above = regs.iter().filter(|&&r| r >= VGPR_BASE);
    above.map(|&r| (r - VGPR_BASE) as u8)
}

struct At<'a> {
    pc: usize,
    inst: &'a Inst,
    reads: &'a [u16],
    writes: &'a [u16],
    wait: DepctrWait,
}

impl At<'_> {
    fn refuse(&self, what: core::fmt::Arguments<'_>) -> Result<(), CompileError> {
        Err(super::refused("hazardcheck", self.pc, self.inst.op, what))
    }

    fn vgprs(&self) -> impl Iterator<Item = u8> + '_ {
        vgprs(self.reads).chain(vgprs(self.writes))
    }
}

fn check_and_step_valu_read_sgpr(
    at: &At<'_>,
    state: &mut HazardState,
    verify: bool,
) -> Result<(), CompileError> {
    let &At { inst, wait, .. } = at;
    let is_valu = inst.unit == Unit::Valu;
    let is_salu_read =
        inst.unit == Unit::Salu || matches!(inst.op, Op::SCbranchVccz | Op::SCbranchVccnz);

    if is_valu || is_salu_read {
        for r in sgprs(at.reads) {
            if verify {
                check_sgpr_read(at, state, r)?;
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

    for reg in sgprs(at.writes) {
        let read = (state.sgpr_read_by_valu >> (reg / 2)) & 1 != 0;
        if read && is_valu {
            state.valu_then_valu |= 1u128 << reg;
        } else if read && inst.unit == Unit::Salu {
            state.valu_then_salu[usize::from(reg)] = 0;
        }
    }

    Ok(())
}

/// Refuses a read of `r` that a `VALUReadSGPRHazard` still covers.
fn check_sgpr_read(at: &At<'_>, state: &HazardState, r: u8) -> Result<(), CompileError> {
    let is_valu = at.inst.unit == Unit::Valu;
    let name = reg_name(r.into());
    let expiry = if is_valu {
        SALU_EXPIRY_VALU
    } else {
        SALU_EXPIRY_SALU
    };
    let age = state.valu_then_salu[usize::from(r)];
    if age < expiry {
        return at.refuse(format_args!(
            "reads {name} written by SALU {age} SALUs ago after VALU read (VALUReadSGPRHazard, need s_wait_alu depctr_sa_sdst(0))"
        ));
    }
    if !is_valu || (state.valu_then_valu >> r) & 1 == 0 {
        return Ok(());
    }
    let (dep, waited) = if r == VCC_LO || r == VCC_HI {
        ("depctr_va_vcc(0)", at.wait.va_vcc == 0)
    } else {
        ("depctr_va_sdst(0)", at.wait.va_sdst == 0)
    };
    if waited {
        return Ok(());
    }
    at.refuse(format_args!(
        "reads {name} written by VALU after VALU read (VALUReadSGPRHazard, need s_wait_alu {dep})"
    ))
}

fn check_and_step_ldsdir_hazards(
    at: &At<'_>,
    state: &mut HazardState,
    verify: bool,
) -> Result<(), CompileError> {
    let &At { inst, wait, .. } = at;
    if inst.unit == Unit::LdsDir
        && let Dst::Vgpr(d) = inst.dst
        && verify
    {
        let (age, vdst) = (state.valu_age[usize::from(d)], inst.ldsdir.wait_vdst);
        if age < VALU_AGE_SAFE && vdst > age {
            return at.refuse(format_args!(
                "writes v{d} with wait_va_vdst:{vdst}, but VALU used v{d} {age} VALUs ago (LdsDirectVALUHazard)"
            ));
        }
        if wait.vm_vsrc > 0 && state.vgpr_vmem.iter().any(|(_, used)| used.contains(d)) {
            return at.refuse(format_args!(
                "writes v{d} with wait_vm_vsrc:1 while VMEM/DS uses v{d} (LdsDirectVMEMHazard)"
            ));
        }
    }

    // Update LdsDirectVMEMHazard tracking (`aco_insert_NOPs.cpp:1687-1732`).
    let counter = counts_on(inst).map(|(counter, _)| counter);
    let zero = waits(inst).into_iter().filter(|&(_, n)| n == 0);
    let zero: Vec<Counter> = zero.map(|(counter, _)| counter).collect();
    let all = matches!(inst.unit, Unit::Valu | Unit::Export) || wait.vm_vsrc == 0;
    for (of, used) in &mut state.vgpr_vmem {
        if counter == Some(*of) {
            at.vgprs().for_each(|r| used.set(r));
        }
        if all || zero.contains(of) {
            *used = VgprSet::EMPTY;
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
        at.vgprs().for_each(|r| state.valu_age[usize::from(r)] = 0);
    }

    Ok(())
}

fn check_and_step_wmma(
    at: &At<'_>,
    state: &mut HazardState,
    verify: bool,
    wave: WaveSize,
) -> Result<(), CompileError> {
    let inst = at.inst;
    if inst.unit != Unit::Valu {
        return Ok(());
    }
    let wrote = core::mem::replace(&mut state.vgpr_wmma, VgprSet::EMPTY);
    if !inst.op.is(super::isa_defs::MATRIX) {
        return Ok(());
    }
    let (_, source) = inst.op.dwords_in(wave);
    for (&s, &dwords) in inst.src.iter().zip(&source).take(2) {
        if let Src::Vgpr(r) = s
            && let Some(k) = (0..dwords).find(|&k| wrote.contains(r.saturating_add(k)))
            && verify
        {
            let r = r.saturating_add(k);
            return at.refuse(format_args!(
                "reads v{r} written by the v_wmma before it (WMMAHazard, need a VALU instruction between)"
            ));
        }
    }
    vgprs(at.writes).for_each(|r| state.vgpr_wmma.set(r));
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
    let (mut reads, mut writes) = (Vec::new(), Vec::new());
    for di in &cfg.insts[blk.start..blk.end] {
        let inst = &di.inst;
        collect_reads_writes(inst, wave, &mut reads, &mut writes);
        let at = At {
            pc: di.pc,
            inst,
            reads: &reads,
            writes: &writes,
            wait: parse_depctr_wait(inst),
        };
        if verify
            && inst.op == Op::SSendmsg
            && inst.imm == SENDMSG_DEALLOC_VGPRS
            && !state.prev_is_snop
        {
            return at.refuse(format_args!(
                "(MSG_DEALLOC_VGPRS) requires an immediately preceding s_nop"
            ));
        }
        check_and_step_valu_read_sgpr(&at, state, verify)?;
        check_and_step_ldsdir_hazards(&at, state, verify)?;
        check_and_step_wmma(&at, state, verify, wave)?;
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
    use alloc::format;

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
