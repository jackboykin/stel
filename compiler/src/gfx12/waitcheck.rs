//! Independent GFX12 wait-counter checker over emitted machine code.
//!
//! Decodes the emitted words via `gfx12::decode`, reconstructs the machine
//! CFG from the branch instructions, and runs a forward fixed-point dataflow
//! analysis of pending asynchronous operations per architectural register
//! and per GFX12 hardware counter (`loadcnt`, `storecnt`, `samplecnt`,
//! `bvhcnt`, `expcnt`, `dscnt`, `kmcnt`).
//!
//! Hardware rules follow AMD's RDNA4 ISA as stated in mesa's
//! `aco_insert_waitcnt.cpp` and `aco_ir.cpp` (never `gfx12/wait.rs`).

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::decode::{self, Dst, EXEC_LO, Inst, M0, NULL, Op, Unit, VCC_LO};
use super::effects::{VGPR_BASE, collect_reads_writes, sgpr, vgpr};
use crate::WaveSize;
use crate::record::CompileError;

/// Hardware wait counters on GFX12 (`aco_ir.cpp:wait_imm::max(GFX12)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Counter {
    Load,
    Store,
    Sample,
    Bvh,
    Exp,
    Ds,
    Km,
}

const COUNTERS: [Counter; 7] = [
    Counter::Load,
    Counter::Store,
    Counter::Sample,
    Counter::Bvh,
    Counter::Exp,
    Counter::Ds,
    Counter::Km,
];

impl Counter {
    fn name(self) -> &'static str {
        match self {
            Counter::Load => "loadcnt",
            Counter::Store => "storecnt",
            Counter::Sample => "samplecnt",
            Counter::Bvh => "bvhcnt",
            Counter::Exp => "expcnt",
            Counter::Ds => "dscnt",
            Counter::Km => "kmcnt",
        }
    }

    /// Maximum threshold tracked (`wait_imm::max(GFX12)[c] - 1` in ACO).
    fn max_tracked(self) -> u8 {
        match self {
            Counter::Load | Counter::Store | Counter::Sample | Counter::Ds => 62,
            Counter::Km => 30,
            Counter::Exp | Counter::Bvh => 6,
        }
    }
}

/// Distinct completion-ordering event classes (`aco_insert_waitcnt.cpp`).
const EVENT_SMEM: u32 = 1 << 0;
const EVENT_LDS: u32 = 1 << 1;
const EVENT_VMEM: u32 = 1 << 2;
const EVENT_VMEM_STORE: u32 = 1 << 3;
const EVENT_VMEM_SAMPLE: u32 = 1 << 4;
const EVENT_EXP_MRT_NULL: u32 = 1 << 5;
const EVENT_EXP_POS: u32 = 1 << 6;
const EVENT_EXP_PRIM: u32 = 1 << 7;
const EVENT_EXP_DUAL_SRC: u32 = 1 << 8;
const EVENT_EXP_PARAM: u32 = 1 << 9;
const EVENT_LDSDIR: u32 = 1 << 10;
const EVENT_SENDMSG: u32 = 1 << 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pending {
    threshold: u8,
    events: u32,
    wait_on_read: bool,
}

impl Pending {
    fn join(&mut self, other: Pending) -> bool {
        let t = self.threshold.min(other.threshold);
        let ev = self.events | other.events;
        let wor = self.wait_on_read || other.wait_on_read;
        let changed = t != self.threshold || ev != self.events || wor != self.wait_on_read;
        self.threshold = t;
        self.events = ev;
        self.wait_on_read = wor;
        changed
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct WaitState {
    regs: BTreeMap<(u16, Counter), Pending>,
    /// Pending LDS store not yet drained by `s_wait_dscnt` before a workgroup
    /// barrier (`aco_insert_waitcnt.cpp:finish_barrier_internal` in WGP mode).
    lds_store: Option<u8>,
    /// Pending VMEM store not yet drained by `s_wait_storecnt` before a
    /// workgroup barrier in WGP mode.
    vmem_store: Option<u8>,
}

impl WaitState {
    fn join(&mut self, other: &WaitState) -> bool {
        let mut changed = false;
        for (&key, &p) in &other.regs {
            match self.regs.get_mut(&key) {
                Some(cur) => changed |= cur.join(p),
                None => {
                    self.regs.insert(key, p);
                    changed = true;
                }
            }
        }
        for (mine, theirs) in [
            (&mut self.lds_store, other.lds_store),
            (&mut self.vmem_store, other.vmem_store),
        ] {
            let least = mine.iter().copied().chain(theirs).min();
            changed |= least != *mine;
            *mine = least;
        }
        changed
    }

    fn apply_wait(&mut self, counter: Counter, count: u8) {
        self.regs
            .retain(|&(_, c), p| c != counter || count > p.threshold);
        match counter {
            Counter::Ds => self.lds_store = self.lds_store.filter(|&t| count > t),
            Counter::Store => self.vmem_store = self.vmem_store.filter(|&t| count > t),
            _ => {}
        }
    }

    fn advance_counter(&mut self, counter: Counter, event: u32) {
        // SMEM is unordered on GFX12: newer SMEM ops do not advance older entries.
        if event == EVENT_SMEM {
            return;
        }
        let cap = counter.max_tracked();
        for (&(_, c), p) in &mut self.regs {
            if c == counter && p.events == event && (p.events & EVENT_SMEM) == 0 {
                p.threshold = p.threshold.saturating_add(1).min(cap);
            }
        }
        let store = match (counter, event) {
            (Counter::Ds, EVENT_LDS) => &mut self.lds_store,
            (Counter::Store, EVENT_VMEM_STORE) => &mut self.vmem_store,
            _ => return,
        };
        *store = store.map(|t| t.saturating_add(1).min(cap));
    }

    fn record_reg(&mut self, reg: u16, counter: Counter, event: u32, wait_on_read: bool) {
        if reg == u16::from(NULL) {
            return;
        }
        let p = Pending {
            threshold: 0,
            events: event,
            wait_on_read,
        };
        self.regs
            .entry((reg, counter))
            .and_modify(|cur| {
                cur.join(p);
            })
            .or_insert(p);
    }
}

pub(super) fn reg_name(reg: u16) -> String {
    if reg >= VGPR_BASE {
        return format!("v{}", reg - VGPR_BASE);
    }
    match reg as u8 {
        VCC_LO => "vcc_lo".into(),
        decode::VCC_HI => "vcc_hi".into(),
        NULL => "null".into(),
        M0 => "m0".into(),
        EXEC_LO => "exec_lo".into(),
        decode::EXEC_HI => "exec_hi".into(),
        r if r <= 105 => format!("s{r}"),
        r => format!("ttmp{}", r - 108),
    }
}

fn exp_event(target: u8) -> u32 {
    match target {
        0..=9 => EVENT_EXP_MRT_NULL,
        12..=16 => EVENT_EXP_POS,
        20 => EVENT_EXP_PRIM,
        21 | 22 => EVENT_EXP_DUAL_SRC,
        _ => EVENT_EXP_PARAM,
    }
}

pub(super) fn waits(inst: &Inst) -> Vec<(Counter, u8)> {
    let two = |of| {
        let both = [(of, inst.imm >> 8 & 0x3f), (Counter::Ds, inst.imm & 0x3f)];
        let named = both.into_iter().filter(|&(_, n)| n != 0x3f);
        named.map(|(c, n)| (c, n as u8)).collect()
    };
    let one = |c, mask| Vec::from([(c, (inst.imm & mask) as u8)]);
    match inst.op {
        Op::SWaitLoadcnt => one(Counter::Load, 0x3f),
        Op::SWaitStorecnt => one(Counter::Store, 0x3f),
        Op::SWaitSamplecnt => one(Counter::Sample, 0x3f),
        Op::SWaitBvhcnt => one(Counter::Bvh, 0x7),
        Op::SWaitExpcnt => one(Counter::Exp, 0x7),
        Op::SWaitDscnt => one(Counter::Ds, 0x3f),
        Op::SWaitKmcnt => one(Counter::Km, 0x1f),
        Op::SWaitLoadcntDscnt => two(Counter::Load),
        Op::SWaitStorecntDscnt => two(Counter::Store),
        Op::SWaitIdle => COUNTERS.map(|c| (c, 0)).into(),
        Op::VInterpP10F32 | Op::VInterpP2F32 if inst.wait_exp < 7 => {
            [(Counter::Exp, inst.wait_exp)].into()
        }
        _ => Vec::new(),
    }
}

fn check_inst_operands(
    pc: usize,
    inst: &Inst,
    state: &WaitState,
    reads: &[u16],
    writes: &[u16],
) -> Result<(), CompileError> {
    let refuse =
        |what: core::fmt::Arguments<'_>| Err(super::refused("waitcheck", pc, inst.op, what));
    if inst.op == Op::SBarrierSignal {
        for (store, what) in [
            (state.lds_store, "LDS store not drained by s_wait_dscnt"),
            (
                state.vmem_store,
                "VMEM store not drained by s_wait_storecnt",
            ),
        ] {
            if let Some(t) = store {
                return refuse(format_args!("has a pending {what} (threshold {t})"));
            }
        }
    }
    let pending = |doing: &str, reg: u16, counter: Counter, p: &Pending| {
        let (reg, t) = (reg_name(reg), p.threshold);
        let counter = counter.name();
        refuse(format_args!(
            "{doing} {reg} while pending on {counter} (threshold {t})"
        ))
    };
    if inst.op == Op::SSetpcB64
        && let Some((&(reg, counter), p)) = state.regs.iter().next()
    {
        return pending("leaves", reg, counter, p);
    }
    let of = |r: u16| state.regs.iter().filter(move |((reg, _), _)| *reg == r);
    for &r in reads {
        if let Some((&(_, counter), p)) = of(r).find(|(_, p)| p.wait_on_read) {
            return pending("reads", r, counter, p);
        }
    }
    let is_ds_load = inst.unit == Unit::Lds && !inst.op.is(decode::STORE);
    for &w in writes {
        // LDS reads return in issue order (`aco_insert_waitcnt.cpp:445`).
        let in_order =
            |c: Counter, p: &Pending| is_ds_load && c == Counter::Ds && p.events == EVENT_LDS;
        if let Some((&(_, counter), p)) = of(w).find(|((_, c), p)| !in_order(*c, p)) {
            return pending("writes", w, counter, p);
        }
    }
    Ok(())
}

pub(super) fn counts_on(inst: &Inst) -> Option<(Counter, u32)> {
    let store = match inst.unit {
        // An atomic that returns counts as a load, one that does not as a
        // store (`aco_insert_waitcnt.cpp`, `get_vmem_event`).
        Unit::Global | Unit::Scratch => inst.dst == Dst::None,
        Unit::Buffer | Unit::Image => decode::image_returns_nothing(inst),
        _ => false,
    };
    Some(match inst.unit {
        Unit::Smem => (Counter::Km, EVENT_SMEM),
        Unit::Lds => (Counter::Ds, EVENT_LDS),
        Unit::LdsDir => (Counter::Exp, EVENT_LDSDIR),
        Unit::Export => (Counter::Exp, exp_event(inst.exp.target)),
        Unit::Sopp if inst.op == Op::SSendmsg => (Counter::Km, EVENT_SENDMSG),
        Unit::Buffer | Unit::Global | Unit::Scratch | Unit::Image if store => {
            (Counter::Store, EVENT_VMEM_STORE)
        }
        Unit::Image if decode::is_image_sample(inst.op) => (Counter::Sample, EVENT_VMEM_SAMPLE),
        Unit::Buffer | Unit::Global | Unit::Scratch | Unit::Image => (Counter::Load, EVENT_VMEM),
        Unit::Salu | Unit::Sopp | Unit::Valu => return None,
    })
}

fn gen_inst_events(inst: &Inst, state: &mut WaitState, writes: &[u16]) {
    let Some((counter, event)) = counts_on(inst) else {
        return;
    };
    state.advance_counter(counter, event);
    if event == EVENT_VMEM_STORE {
        state.vmem_store = Some(0);
    }
    if inst.unit == Unit::Lds && (inst.op.is(decode::STORE) || inst.op.is(decode::ATOMIC)) {
        state.lds_store = Some(0);
    }
    if inst.unit == Unit::Export {
        for (k, &v) in inst.exp.vsrc.iter().enumerate() {
            if inst.exp.en >> k & 1 != 0 {
                state.record_reg(vgpr(v), counter, event, false);
            }
        }
        state.record_reg(sgpr(EXEC_LO), counter, event, false);
    }
    for &w in writes {
        state.record_reg(w, counter, event, true);
    }
}

fn step_block(
    cfg: &decode::MachineCfg,
    blk_idx: usize,
    state: &mut WaitState,
    verify: bool,
    wave: WaveSize,
) -> Result<(), CompileError> {
    let blk = &cfg.blocks[blk_idx];
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    for di in &cfg.insts[blk.start..blk.end] {
        for (counter, n) in waits(&di.inst) {
            state.apply_wait(counter, n);
        }
        collect_reads_writes(&di.inst, wave, &mut reads, &mut writes);
        if verify {
            check_inst_operands(di.pc, &di.inst, state, &reads, &writes)?;
        }
        gen_inst_events(&di.inst, state, &writes);
    }
    Ok(())
}

/// Verify GFX12 wait-counter safety over `&code[..exec_size / 4]`.
pub fn check(code: &[u32], wave: WaveSize) -> Result<(), CompileError> {
    super::check_cfg(
        "waitcheck",
        code,
        WaitState::join,
        |cfg, b, state, verify| step_block(cfg, b, state, verify, wave),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{assemble, replace_first_op, ssbo_layout};
    use crate::{PipelineLayoutDesc, compile_compute, compile_pixel, compile_vertex};

    const S_NOP_0: u32 = 0xbf80_0000;

    fn check(code: &[u32]) -> Result<(), CompileError> {
        super::check(code, WaveSize::W32)
    }

    #[test]
    fn plant_dropped_kmcnt_and_loadcnt_on_compiled_shader() {
        let spv = crate::tests::words(include_bytes!("../../tests/shaders/wide_copy.spv"));
        let sh = compile_compute(
            &spv,
            "main",
            &Default::default(),
            &ssbo_layout(2, 0),
            WaveSize::W32,
        )
        .unwrap();
        let exec = &sh.code[..sh.exec_size / 4];
        check(exec).unwrap();

        let no_km = replace_first_op(exec, Op::SWaitKmcnt, S_NOP_0);
        let err = check(&no_km).unwrap_err();
        assert!(
            err.msg.contains("kmcnt"),
            "expected kmcnt error, got: {err}"
        );

        let no_load = replace_first_op(exec, Op::SWaitLoadcnt, S_NOP_0);
        let err = check(&no_load).unwrap_err();
        assert!(
            err.msg.contains("loadcnt"),
            "expected loadcnt error, got: {err}"
        );
    }

    #[test]
    fn plant_dropped_dscnt_for_lds_load_and_barrier() {
        let spv = crate::tests::words(include_bytes!("../../tests/shaders/lds_reverse.spv"));
        let sh = compile_compute(
            &spv,
            "main",
            &Default::default(),
            &ssbo_layout(2, 0),
            WaveSize::W32,
        )
        .unwrap();
        let exec = &sh.code[..sh.exec_size / 4];
        check(exec).unwrap();

        // Replace every s_wait_dscnt one by one and confirm each is caught.
        let mut tested = 0;
        for (pc, inst) in decode::insts(exec).map(Result::unwrap) {
            if inst.op == Op::SWaitDscnt {
                let mut mutated = exec.to_vec();
                mutated[pc] = S_NOP_0;
                let err = check(&mutated).unwrap_err();
                assert!(
                    err.msg.contains("dscnt"),
                    "dropping s_wait_dscnt at word {pc} must fail: {err}"
                );
                tested += 1;
            }
        }
        assert!(tested >= 2, "expected at least store+load dscnt waits");
    }

    #[test]
    fn plant_dropped_expcnt_on_vertex_export_and_pixel_interp() {
        let vs_spv = crate::tests::words(include_bytes!("../../tests/shaders/tri_rgb.vert.spv"));
        let vs = compile_vertex(
            &vs_spv,
            "main",
            &Default::default(),
            &PipelineLayoutDesc::default(),
        )
        .unwrap();
        let vs_exec = &vs.code[..vs.exec_size / 4];
        check(vs_exec).unwrap();
        let no_exp = replace_first_op(vs_exec, Op::SWaitExpcnt, S_NOP_0);
        let err = check(&no_exp).unwrap_err();
        assert!(
            err.msg.contains("expcnt"),
            "expected expcnt error on vertex export, got: {err}"
        );

        let ps_spv = crate::tests::words(include_bytes!("../../tests/shaders/tri_rgb.frag.spv"));
        let ps = compile_pixel(
            &ps_spv,
            "main",
            &Default::default(),
            &PipelineLayoutDesc::default(),
        )
        .unwrap();
        let ps_exec = &ps.code[..ps.exec_size / 4];
        check(ps_exec).unwrap();
        // Mutate the first v_interp_p10_f32's wait_exp field from 0 to 7 (no wait).
        let mut no_ps_exp = ps_exec.to_vec();
        let (pc, _) = decode::insts(ps_exec)
            .map(Result::unwrap)
            .find(|(_, i)| i.op == Op::VInterpP10F32)
            .expect("expected v_interp_p10_f32 in tri_rgb.frag");
        no_ps_exp[pc] |= 0x7 << 8;
        let err = check(&no_ps_exp).unwrap_err();
        assert!(
            err.msg.contains("expcnt"),
            "expected expcnt error on pixel ds_param_load, got: {err}"
        );

        // Overwriting exec_lo while an export is still pending is illegal.
        let exp_exec_bad = assemble(
            r#"
            exp pos0 v0, v1, v2, v3
            s_mov_b32 exec_lo, s0
            s_endpgm
            "#,
        );
        let err = check(&exp_exec_bad).unwrap_err();
        assert!(
            err.msg.contains("expcnt") && err.msg.contains("exec_lo"),
            "got: {err}"
        );
    }

    #[test]
    fn plant_dropped_storecnt_before_barrier() {
        let ok = assemble(
            r#"
            buffer_store_b32 v1, v0, s[0:3], null offen
            s_wait_storecnt 0
            s_barrier_signal -1
            s_barrier_wait 0xffff
            s_endpgm
            "#,
        );
        check(&ok).unwrap();
        let bad = replace_first_op(&ok, Op::SWaitStorecnt, S_NOP_0);
        let err = check(&bad).unwrap_err();
        assert!(
            err.msg.contains("storecnt"),
            "expected storecnt error, got: {err}"
        );
    }

    /// An atomic that returns is waited for as a load, and one that does
    /// not as a store.
    #[test]
    fn plant_dropped_waits_on_global_atomics() {
        let ret_ok = assemble(
            r#"
            global_atomic_ordered_add_b64 v[2:3], v1, v[4:5], s[6:7] th:TH_ATOMIC_RETURN
            s_wait_loadcnt 0
            v_cmp_eq_u32_e32 vcc_lo, s8, v2
            s_endpgm
            "#,
        );
        check(&ret_ok).unwrap();
        let ret_bad = replace_first_op(&ret_ok, Op::SWaitLoadcnt, S_NOP_0);
        let err = check(&ret_bad).unwrap_err();
        assert!(
            err.msg.contains("loadcnt") && err.msg.contains("v2"),
            "got: {err}"
        );

        let add_ok = assemble(
            r#"
            global_atomic_add_u32 v1, v2, s[6:7] offset:4
            s_wait_storecnt 0
            s_barrier_signal -1
            s_barrier_wait 0xffff
            s_endpgm
            "#,
        );
        check(&add_ok).unwrap();
        let add_bad = replace_first_op(&add_ok, Op::SWaitStorecnt, S_NOP_0);
        let err = check(&add_bad).unwrap_err();
        assert!(err.msg.contains("storecnt"), "got: {err}");
    }

    #[test]
    fn plant_dropped_samplecnt_and_loadcnt_dscnt() {
        let sample_ok = assemble(
            r#"
            image_sample_lz v[0:3], [v4, v5], s[0:7], s[8:11] dmask:0xf dim:SQ_RSRC_IMG_2D
            s_wait_samplecnt 0
            v_add_f32 v6, v0, v1
            s_endpgm
            "#,
        );
        check(&sample_ok).unwrap();
        let sample_bad = replace_first_op(&sample_ok, Op::SWaitSamplecnt, S_NOP_0);
        let err = check(&sample_bad).unwrap_err();
        assert!(
            err.msg.contains("samplecnt") && err.msg.contains("v0"),
            "got: {err}"
        );

        let combined_ok = assemble(
            r#"
            buffer_load_b32 v4, v0, s[0:3], null offen
            ds_load_b32 v5, v1
            s_wait_loadcnt_dscnt 0
            v_add_nc_u32 v6, v4, v5
            s_endpgm
            "#,
        );
        check(&combined_ok).unwrap();
        let combined_bad = replace_first_op(&combined_ok, Op::SWaitLoadcntDscnt, S_NOP_0);
        let err = check(&combined_bad).unwrap_err();
        assert!(err.msg.contains("loadcnt"), "got: {err}");
    }

    #[test]
    fn plant_undercounted_waits_and_unordered_smem() {
        // Two in-order buffer loads: loadcnt(1) satisfies v4, NOT v5; loadcnt(2) satisfies neither.
        let ok_first = assemble(
            r#"
            buffer_load_b32 v4, v0, s[0:3], null offen
            buffer_load_b32 v5, v1, s[0:3], null offen
            s_wait_loadcnt 1
            v_add_nc_u32 v6, v4, v4
            s_wait_loadcnt 0
            v_add_nc_u32 v7, v5, v6
            s_endpgm
            "#,
        );
        check(&ok_first).unwrap();

        let under_v5 = assemble(
            r#"
            buffer_load_b32 v4, v0, s[0:3], null offen
            buffer_load_b32 v5, v1, s[0:3], null offen
            s_wait_loadcnt 1
            v_add_nc_u32 v7, v5, v4
            s_endpgm
            "#,
        );
        let err = check(&under_v5).unwrap_err();
        assert!(
            err.msg.contains("loadcnt") && err.msg.contains("v5"),
            "got: {err}"
        );

        let under_v4 = assemble(
            r#"
            buffer_load_b32 v4, v0, s[0:3], null offen
            buffer_load_b32 v5, v1, s[0:3], null offen
            s_wait_loadcnt 2
            v_add_nc_u32 v6, v4, v4
            s_endpgm
            "#,
        );
        let err = check(&under_v4).unwrap_err();
        assert!(
            err.msg.contains("loadcnt") && err.msg.contains("v4"),
            "got: {err}"
        );

        // SMEM is unordered: two s_loads + s_wait_kmcnt 1 does NOT make the first safe.
        let smem_under = assemble(
            r#"
            s_load_b32 s4, s[0:1], 0x0
            s_load_b32 s5, s[0:1], 0x4
            s_wait_kmcnt 1
            s_add_co_u32 s6, s4, 1
            s_endpgm
            "#,
        );
        let err = check(&smem_under).unwrap_err();
        assert!(
            err.msg.contains("kmcnt") && err.msg.contains("s4"),
            "got: {err}"
        );
    }

    #[test]
    fn plant_missing_wait_only_on_loop_back_edge() {
        // First iteration has v4 ready; back-edge reloads v4 without waiting.
        let code = assemble(
            r#"
            v_mov_b32 v4, 0
        .Lloop:
            v_add_nc_u32 v5, v4, 1
            buffer_load_b32 v4, v0, s[0:3], null offen
            s_cbranch_scc1 .Lloop
            s_endpgm
            "#,
        );
        let err = check(&code).unwrap_err();
        assert!(
            err.msg.contains("loadcnt") && err.msg.contains("v4"),
            "back-edge pending load must be caught, got: {err}"
        );

        // Adding s_wait_loadcnt 0 before the branch makes it valid.
        let ok = assemble(
            r#"
            v_mov_b32 v4, 0
        .Lloop:
            v_add_nc_u32 v5, v4, 1
            buffer_load_b32 v4, v0, s[0:3], null offen
            s_wait_loadcnt 0
            s_cbranch_scc1 .Lloop
            s_endpgm
            "#,
        );
        check(&ok).unwrap();
    }

    #[test]
    fn plant_missing_wait_on_one_side_of_branch() {
        let code = assemble(
            r#"
            buffer_load_b32 v4, v0, s[0:3], null offen
            s_cbranch_scc0 .Lskip
            s_wait_loadcnt 0
        .Lskip:
            v_add_nc_u32 v5, v4, 1
            s_endpgm
            "#,
        );
        let err = check(&code).unwrap_err();
        assert!(
            err.msg.contains("loadcnt") && err.msg.contains("v4"),
            "missing wait on skipped path must be caught, got: {err}"
        );
    }

    #[test]
    fn plant_setpc_with_pending_load_and_vmem_waw_vs_lds_waw() {
        let setpc_bad = assemble(
            r#"
            buffer_load_b32 v0, v1, s[0:3], null offen
            s_setpc_b64 s[4:5]
            "#,
        );
        let err = check(&setpc_bad).unwrap_err();
        assert!(
            err.msg.contains("s_setpc_b64") && err.msg.contains("loadcnt"),
            "got: {err}"
        );

        // GFX12 VMEM loads can complete out of order -> WAW on same VGPR is illegal.
        let vmem_waw = assemble(
            r#"
            buffer_load_b32 v4, v0, s[0:3], null offen
            buffer_load_b32 v4, v1, s[0:3], null offen
            s_endpgm
            "#,
        );
        let err = check(&vmem_waw).unwrap_err();
        assert!(
            err.msg.contains("loadcnt") && err.msg.contains("v4"),
            "got: {err}"
        );

        // LDS loads return in issue order -> WAW between two ds_loads is legal.
        let lds_waw = assemble(
            r#"
            ds_load_b32 v4, v0
            ds_load_b32 v4, v1
            s_wait_dscnt 0
            v_add_nc_u32 v5, v4, 1
            s_endpgm
            "#,
        );
        check(&lds_waw).unwrap();
    }
}
