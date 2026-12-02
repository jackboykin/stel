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
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

use super::decode::{self, Dst, EXEC_LO, Inst, M0, NULL, Op, Src, Unit, VCC_LO};
use crate::record::CompileError;

const VGPR_BASE: u16 = 128;

/// Hardware wait counters on GFX12 (`aco_ir.cpp:wait_imm::max(GFX12)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Counter {
    Load,
    Store,
    Sample,
    Bvh,
    Exp,
    Ds,
    Km,
}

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
        if let Some(o) = other.lds_store {
            let next = Some(self.lds_store.map_or(o, |cur| cur.min(o)));
            if next != self.lds_store {
                self.lds_store = next;
                changed = true;
            }
        }
        if let Some(o) = other.vmem_store {
            let next = Some(self.vmem_store.map_or(o, |cur| cur.min(o)));
            if next != self.vmem_store {
                self.vmem_store = next;
                changed = true;
            }
        }
        changed
    }

    fn apply_wait(&mut self, counter: Counter, count: u8) {
        self.regs
            .retain(|&(_, c), p| c != counter || count > p.threshold);
        if counter == Counter::Ds
            && let Some(t) = self.lds_store
            && count <= t
        {
            self.lds_store = None;
        }
        if counter == Counter::Store
            && let Some(t) = self.vmem_store
            && count <= t
        {
            self.vmem_store = None;
        }
    }

    fn apply_wait_idle(&mut self) {
        self.regs.clear();
        self.lds_store = None;
        self.vmem_store = None;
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
        if counter == Counter::Ds
            && event == EVENT_LDS
            && let Some(t) = &mut self.lds_store
        {
            *t = t.saturating_add(1).min(cap);
        }
        if counter == Counter::Store
            && event == EVENT_VMEM_STORE
            && let Some(t) = &mut self.vmem_store
        {
            *t = t.saturating_add(1).min(cap);
        }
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
        match self.regs.get_mut(&(reg, counter)) {
            Some(cur) => {
                cur.join(p);
            }
            None => {
                self.regs.insert((reg, counter), p);
            }
        }
    }
}

fn sgpr(r: u8) -> u16 {
    u16::from(r)
}

fn vgpr(r: u8) -> u16 {
    VGPR_BASE + u16::from(r)
}

fn reg_name(reg: u16) -> String {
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

fn push_src(out: &mut Vec<u16>, src: Src, dwords: u8) {
    match src {
        Src::Sgpr(r) if r != NULL => {
            for k in 0..dwords {
                out.push(sgpr(r.saturating_add(k)));
            }
        }
        Src::Vgpr(r) => {
            for k in 0..dwords {
                out.push(vgpr(r.saturating_add(k)));
            }
        }
        Src::Sgpr(_) | Src::Inline(_) | Src::Lit(_) | Src::Scc => {}
    }
}

fn push_dst(out: &mut Vec<u16>, dst: Dst, dwords: u8) {
    match dst {
        Dst::Sgpr(r) if r != NULL => {
            for k in 0..dwords {
                out.push(sgpr(r.saturating_add(k)));
            }
        }
        Dst::Vgpr(r) => {
            for k in 0..dwords {
                out.push(vgpr(r.saturating_add(k)));
            }
        }
        Dst::None | Dst::Sgpr(_) => {}
    }
}

fn data_dwords(op: Op) -> u8 {
    match op {
        Op::SLoadB32
        | Op::BufferLoadB32
        | Op::BufferStoreB32
        | Op::BufferLoadFormatX
        | Op::BufferAtomicSwapB32
        | Op::BufferAtomicAddU32
        | Op::BufferAtomicSubU32
        | Op::BufferAtomicMinI32
        | Op::BufferAtomicMaxI32
        | Op::BufferAtomicMinU32
        | Op::BufferAtomicMaxU32
        | Op::BufferAtomicAndB32
        | Op::BufferAtomicOrB32
        | Op::BufferAtomicXorB32
        | Op::GlobalLoadB32
        | Op::GlobalStoreB32
        | Op::GlobalAtomicAddU32
        | Op::GlobalAtomicMaxU32
        | Op::DsLoadB32
        | Op::DsStoreB32 => 1,
        op if decode::is_ds_atomic(op) => 1,
        Op::SLoadB64
        | Op::BufferLoadB64
        | Op::BufferStoreB64
        | Op::BufferLoadFormatXy
        | Op::BufferAtomicCmpswapB32
        | Op::GlobalLoadB64
        | Op::GlobalStoreB64
        | Op::GlobalAtomicOrderedAddB64
        | Op::DsLoadB64
        | Op::DsStoreB64 => 2,
        Op::SLoadB96
        | Op::BufferLoadB96
        | Op::BufferStoreB96
        | Op::BufferLoadFormatXyz
        | Op::DsLoadB96
        | Op::DsStoreB96 => 3,
        Op::SLoadB128
        | Op::BufferLoadB128
        | Op::BufferStoreB128
        | Op::BufferLoadFormatXyzw
        | Op::BufferStoreFormatXyzw
        | Op::GlobalLoadB128
        | Op::GlobalStoreB128
        | Op::DsLoadB128
        | Op::DsStoreB128 => 4,
        Op::SLoadB256 => 8,
        Op::SLoadB512 => 16,
        _ => 1,
    }
}

fn image_data_dwords(op: Op, img: decode::Img, is_store: bool) -> u8 {
    let comps = if op == Op::ImageGather4Lz {
        4
    } else {
        img.dmask.count_ones() as usize
    };
    let dwords = if img.d16 { comps.div_ceil(2) } else { comps };
    let extra = usize::from(!is_store && img.tfe);
    (dwords + extra) as u8
}

fn is_buffer_store(op: Op) -> bool {
    matches!(
        op,
        Op::BufferStoreB32
            | Op::BufferStoreB64
            | Op::BufferStoreB96
            | Op::BufferStoreB128
            | Op::BufferStoreFormatXyzw
    )
}

fn is_ds_store(op: Op) -> bool {
    matches!(
        op,
        Op::DsStoreB32 | Op::DsStoreB64 | Op::DsStoreB96 | Op::DsStoreB128
    )
}

fn is_image_sample(op: Op) -> bool {
    matches!(
        op,
        Op::ImageSample
            | Op::ImageSampleL
            | Op::ImageSampleLz
            | Op::ImageSampleD
            | Op::ImageSampleB
            | Op::ImageGetLod
            | Op::ImageGather4Lz
    )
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

fn collect_reads_writes(inst: &Inst, reads: &mut Vec<u16>, writes: &mut Vec<u16>) {
    reads.clear();
    writes.clear();
    match inst.unit {
        Unit::Salu => collect_salu_rw(inst, reads, writes),
        Unit::Sopp => match inst.op {
            Op::SCbranchVccz | Op::SCbranchVccnz => reads.push(sgpr(VCC_LO)),
            Op::SCbranchExecz | Op::SCbranchExecnz => reads.push(sgpr(EXEC_LO)),
            _ => {}
        },
        Unit::Smem => {
            push_src(reads, Src::Sgpr(inst.mem.base), 2);
            push_src(reads, Src::Sgpr(inst.mem.soffset), 1);
            push_dst(writes, inst.dst, data_dwords(inst.op));
        }
        Unit::Valu => {
            if inst.op != Op::VNop {
                reads.push(sgpr(EXEC_LO));
                for &s in &inst.src {
                    push_src(reads, s, 1);
                }
                push_dst(writes, inst.dst, 1);
                push_dst(writes, inst.sdst, 1);
            }
        }
        Unit::Buffer => collect_buffer_rw(inst, reads, writes),
        Unit::Global => {
            let n = data_dwords(inst.op);
            reads.push(sgpr(EXEC_LO));
            if inst.mem.base != NULL {
                push_src(reads, Src::Sgpr(inst.mem.base), 2);
                push_src(reads, Src::Vgpr(inst.mem.vaddr), 1);
            } else {
                push_src(reads, Src::Vgpr(inst.mem.vaddr), 2);
            }
            if !decode::is_global_load(inst.op) {
                push_src(reads, Src::Vgpr(inst.mem.data), n);
            }
            push_dst(writes, inst.dst, n);
        }
        Unit::Lds => {
            reads.push(sgpr(EXEC_LO));
            reads.push(vgpr(inst.mem.base));
            let n = data_dwords(inst.op);
            let atomic = decode::is_ds_atomic(inst.op);
            if is_ds_store(inst.op) || atomic {
                push_src(reads, Src::Vgpr(inst.mem.data), n);
            }
            if inst.op == Op::DsCmpstoreRtnB32 {
                reads.push(vgpr(inst.mem.data1));
            }
            if !is_ds_store(inst.op) {
                push_dst(writes, inst.dst, n);
            }
        }
        Unit::Image => collect_image_rw(inst, reads, writes),
        Unit::LdsDir => {
            reads.push(sgpr(EXEC_LO));
            reads.push(sgpr(M0));
            push_dst(writes, inst.dst, 1);
        }
        Unit::Export => {
            reads.push(sgpr(EXEC_LO));
            for k in 0..4 {
                if (inst.exp.en >> k) & 1 != 0 {
                    reads.push(vgpr(inst.exp.vsrc[k]));
                }
            }
        }
    }
}

fn collect_salu_rw(inst: &Inst, reads: &mut Vec<u16>, writes: &mut Vec<u16>) {
    match inst.op {
        Op::SMovB64 | Op::SNotB64 => {
            push_src(reads, inst.src[0], 2);
            push_dst(writes, inst.dst, 2);
        }
        Op::SSetpcB64 => push_src(reads, inst.src[0], 2),
        Op::SAndSaveexecB32
        | Op::SOrSaveexecB32
        | Op::SXorSaveexecB32
        | Op::SAndNot1SaveexecB32
        | Op::SAndNot1WrexecB32 => {
            push_src(reads, inst.src[0], 1);
            reads.push(sgpr(EXEC_LO));
            push_dst(writes, inst.dst, 1);
            writes.push(sgpr(EXEC_LO));
        }
        Op::SAddkCoI32 | Op::SMulkI32 => {
            if let Dst::Sgpr(r) = inst.dst {
                push_src(reads, Src::Sgpr(r), 1);
            }
            push_dst(writes, inst.dst, 1);
        }
        _ => {
            for &s in &inst.src {
                push_src(reads, s, 1);
            }
            push_dst(writes, inst.dst, 1);
        }
    }
}

fn collect_buffer_rw(inst: &Inst, reads: &mut Vec<u16>, writes: &mut Vec<u16>) {
    reads.push(sgpr(EXEC_LO));
    push_src(reads, Src::Sgpr(inst.mem.base), 4);
    push_src(reads, Src::Sgpr(inst.mem.soffset), 1);
    let addr_n = u8::from(inst.mem.idxen) + u8::from(inst.mem.offen);
    if addr_n > 0 {
        push_src(reads, Src::Vgpr(inst.mem.vaddr), addr_n);
    }
    let data_n = data_dwords(inst.op);
    if decode::is_buffer_atomic(inst.op) {
        push_src(reads, Src::Vgpr(inst.mem.data), data_n);
        if inst.dst != Dst::None {
            push_dst(writes, inst.dst, 1);
        }
    } else if is_buffer_store(inst.op) {
        push_src(reads, Src::Vgpr(inst.mem.data), data_n);
    } else {
        push_dst(
            writes,
            Dst::Vgpr(inst.mem.data),
            data_n + u8::from(inst.mem.tfe),
        );
    }
}

fn collect_image_rw(inst: &Inst, reads: &mut Vec<u16>, writes: &mut Vec<u16>) {
    let g = inst.img;
    reads.push(sgpr(EXEC_LO));
    let rsrc_n = if g.r128 { 4 } else { 8 };
    push_src(reads, Src::Sgpr(g.rsrc), rsrc_n);
    if is_image_sample(inst.op) {
        push_src(reads, Src::Sgpr(g.samp), 4);
    }
    let raw_coords = decode::image_coord_count(inst.op, g.dim);
    let n_coords = if g.a16 {
        raw_coords.div_ceil(2)
    } else {
        raw_coords
    };
    let slots = if is_image_sample(inst.op) { 4 } else { 5 };
    let direct = n_coords.min(slots);
    for &v in &g.addr[..direct] {
        reads.push(vgpr(v));
    }
    if n_coords > slots {
        let last = g.addr[slots - 1];
        for extra in 1..=(n_coords - slots) {
            reads.push(vgpr(last.saturating_add(extra as u8)));
        }
    }
    let is_store = inst.op == Op::ImageStore;
    let data_n = image_data_dwords(inst.op, g, is_store);
    if is_store {
        push_src(reads, Src::Vgpr(g.data), data_n);
    } else {
        push_dst(writes, Dst::Vgpr(g.data), data_n);
    }
}

fn apply_inst_waits(inst: &Inst, state: &mut WaitState) {
    match inst.op {
        Op::SWaitLoadcnt => state.apply_wait(Counter::Load, (inst.imm & 0x3f) as u8),
        Op::SWaitStorecnt => state.apply_wait(Counter::Store, (inst.imm & 0x3f) as u8),
        Op::SWaitSamplecnt => state.apply_wait(Counter::Sample, (inst.imm & 0x3f) as u8),
        Op::SWaitBvhcnt => state.apply_wait(Counter::Bvh, (inst.imm & 0x7) as u8),
        Op::SWaitExpcnt => state.apply_wait(Counter::Exp, (inst.imm & 0x7) as u8),
        Op::SWaitDscnt => state.apply_wait(Counter::Ds, (inst.imm & 0x3f) as u8),
        Op::SWaitKmcnt => state.apply_wait(Counter::Km, (inst.imm & 0x1f) as u8),
        Op::SWaitLoadcntDscnt => {
            let load = ((inst.imm >> 8) & 0x3f) as u8;
            let ds = (inst.imm & 0x3f) as u8;
            if load != 0x3f {
                state.apply_wait(Counter::Load, load);
            }
            if ds != 0x3f {
                state.apply_wait(Counter::Ds, ds);
            }
        }
        Op::SWaitStorecntDscnt => {
            let store = ((inst.imm >> 8) & 0x3f) as u8;
            let ds = (inst.imm & 0x3f) as u8;
            if store != 0x3f {
                state.apply_wait(Counter::Store, store);
            }
            if ds != 0x3f {
                state.apply_wait(Counter::Ds, ds);
            }
        }
        Op::SWaitIdle => state.apply_wait_idle(),
        Op::VInterpP10F32 | Op::VInterpP2F32 if inst.wait_exp < 7 => {
            state.apply_wait(Counter::Exp, inst.wait_exp);
        }
        _ => {}
    }
}

fn check_inst_operands(
    pc: usize,
    inst: &Inst,
    state: &WaitState,
    reads: &[u16],
    writes: &[u16],
) -> Result<(), CompileError> {
    if inst.op == Op::SBarrierSignal {
        if let Some(t) = state.lds_store {
            return Err(CompileError::new(format!(
                "waitcheck: word {pc} (byte {:#x}) {}: pending LDS store not drained by s_wait_dscnt (threshold {t})",
                pc * 4,
                inst.op.name()
            )));
        }
        if let Some(t) = state.vmem_store {
            return Err(CompileError::new(format!(
                "waitcheck: word {pc} (byte {:#x}) {}: pending VMEM store not drained by s_wait_storecnt (threshold {t})",
                pc * 4,
                inst.op.name()
            )));
        }
    }
    if inst.op == Op::SSetpcB64
        && let Some((&(reg, counter), p)) = state.regs.iter().next()
    {
        return Err(CompileError::new(format!(
            "waitcheck: word {pc} (byte {:#x}) {} leaves {} pending on {} (threshold {})",
            pc * 4,
            inst.op.name(),
            reg_name(reg),
            counter.name(),
            p.threshold
        )));
    }
    for &r in reads {
        for (&(reg, counter), p) in &state.regs {
            if reg == r && p.wait_on_read {
                return Err(CompileError::new(format!(
                    "waitcheck: word {pc} (byte {:#x}) {} reads {} while pending on {} (threshold {})",
                    pc * 4,
                    inst.op.name(),
                    reg_name(r),
                    counter.name(),
                    p.threshold
                )));
            }
        }
    }
    let is_ds_load = inst.unit == Unit::Lds && !is_ds_store(inst.op);
    for &w in writes {
        for (&(reg, counter), p) in &state.regs {
            if reg != w {
                continue;
            }
            // LDS reads return in issue order (`aco_insert_waitcnt.cpp:445`).
            if is_ds_load && counter == Counter::Ds && p.events == EVENT_LDS {
                continue;
            }
            return Err(CompileError::new(format!(
                "waitcheck: word {pc} (byte {:#x}) {} writes {} while pending on {} (threshold {})",
                pc * 4,
                inst.op.name(),
                reg_name(w),
                counter.name(),
                p.threshold
            )));
        }
    }
    Ok(())
}

fn gen_inst_events(inst: &Inst, state: &mut WaitState, writes: &[u16]) {
    match inst.unit {
        Unit::Smem => {
            state.advance_counter(Counter::Km, EVENT_SMEM);
            for &w in writes {
                state.record_reg(w, Counter::Km, EVENT_SMEM, true);
            }
        }
        Unit::Buffer => {
            let is_store = is_buffer_store(inst.op)
                || (decode::is_buffer_atomic(inst.op) && inst.dst == Dst::None);
            if is_store {
                state.advance_counter(Counter::Store, EVENT_VMEM_STORE);
                state.vmem_store = Some(0);
            } else {
                state.advance_counter(Counter::Load, EVENT_VMEM);
                for &w in writes {
                    state.record_reg(w, Counter::Load, EVENT_VMEM, true);
                }
            }
        }
        // An atomic that returns counts as a load, one that does not as a
        // store (`aco_insert_waitcnt.cpp`, `get_vmem_event`).
        Unit::Global => {
            if inst.dst == Dst::None {
                state.advance_counter(Counter::Store, EVENT_VMEM_STORE);
                state.vmem_store = Some(0);
            } else {
                state.advance_counter(Counter::Load, EVENT_VMEM);
                for &w in writes {
                    state.record_reg(w, Counter::Load, EVENT_VMEM, true);
                }
            }
        }
        Unit::Lds => {
            state.advance_counter(Counter::Ds, EVENT_LDS);
            if is_ds_store(inst.op) || decode::is_ds_atomic(inst.op) {
                state.lds_store = Some(0);
            }
            for &w in writes {
                state.record_reg(w, Counter::Ds, EVENT_LDS, true);
            }
        }
        Unit::Image => {
            if inst.op == Op::ImageStore {
                state.advance_counter(Counter::Store, EVENT_VMEM_STORE);
                state.vmem_store = Some(0);
            } else if is_image_sample(inst.op) {
                state.advance_counter(Counter::Sample, EVENT_VMEM_SAMPLE);
                for &w in writes {
                    state.record_reg(w, Counter::Sample, EVENT_VMEM_SAMPLE, true);
                }
            } else {
                state.advance_counter(Counter::Load, EVENT_VMEM);
                for &w in writes {
                    state.record_reg(w, Counter::Load, EVENT_VMEM, true);
                }
            }
        }
        Unit::LdsDir => {
            state.advance_counter(Counter::Exp, EVENT_LDSDIR);
            for &w in writes {
                state.record_reg(w, Counter::Exp, EVENT_LDSDIR, true);
            }
        }
        Unit::Export => {
            let ev = exp_event(inst.exp.target);
            state.advance_counter(Counter::Exp, ev);
            for k in 0..4 {
                if (inst.exp.en >> k) & 1 != 0 {
                    state.record_reg(vgpr(inst.exp.vsrc[k]), Counter::Exp, ev, false);
                }
            }
            state.record_reg(sgpr(EXEC_LO), Counter::Exp, ev, false);
        }
        Unit::Sopp if inst.op == Op::SSendmsg => {
            state.advance_counter(Counter::Km, EVENT_SENDMSG);
        }
        Unit::Salu | Unit::Sopp | Unit::Valu => {}
    }
}

fn step_block(
    cfg: &decode::MachineCfg,
    blk_idx: usize,
    state: &mut WaitState,
    verify: bool,
) -> Result<(), CompileError> {
    let blk = &cfg.blocks[blk_idx];
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    for di in &cfg.insts[blk.start..blk.end] {
        apply_inst_waits(&di.inst, state);
        collect_reads_writes(&di.inst, &mut reads, &mut writes);
        if verify {
            check_inst_operands(di.pc, &di.inst, state, &reads, &writes)?;
        }
        gen_inst_events(&di.inst, state, &writes);
    }
    Ok(())
}

/// Verify GFX12 wait-counter safety over the emitted executable words
/// (`&code[..exec_size / 4]`).
pub fn check(code: &[u32]) -> Result<(), CompileError> {
    let cfg =
        decode::build_cfg(code).map_err(|e| CompileError::new(format!("waitcheck decode: {e}")))?;
    let mut in_states: Vec<Option<WaitState>> = vec![None; cfg.blocks.len()];
    in_states[0] = Some(WaitState::default());

    let mut changed = true;
    while changed {
        changed = false;
        for &b in &cfg.rpo {
            let Some(mut state) = in_states[b].clone() else {
                continue;
            };
            step_block(&cfg, b, &mut state, false)?;
            for &succ in &cfg.blocks[b].succs {
                match &mut in_states[succ] {
                    Some(cur) => changed |= cur.join(&state),
                    None => {
                        in_states[succ] = Some(state.clone());
                        changed = true;
                    }
                }
            }
        }
    }

    for &b in &cfg.rpo {
        if let Some(mut state) = in_states[b].clone() {
            step_block(&cfg, b, &mut state, true)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use alloc::vec;
    use alloc::vec::Vec;

    use super::*;
    use crate::tests::assemble;
    use crate::{
        BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc, compile_compute,
        compile_pixel, compile_vertex,
    };

    const S_NOP_0: u32 = 0xbf80_0000;

    fn replace_first_op(code: &[u32], target: Op, replacement: u32) -> Vec<u32> {
        let mut out = code.to_vec();
        let mut pc = 0;
        while pc < out.len() {
            let inst = decode::decode(&out, pc).unwrap();
            if inst.op == target {
                assert_eq!(inst.words, 1);
                out[pc] = replacement;
                return out;
            }
            pc += usize::from(inst.words);
        }
        panic!("did not find {} in shader", target.name());
    }

    fn ssbo_layout(n_bindings: u32, push_bytes: u32) -> PipelineLayoutDesc {
        PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: (0..n_bindings)
                    .map(|b| BindingDesc {
                        binding: b,
                        kind: BindingKind::SingleSlot,
                        count: 1,
                    })
                    .collect(),
            }],
            push_bytes,
        }
    }

    #[test]
    fn plant_dropped_kmcnt_and_loadcnt_on_compiled_shader() {
        let spv = crate::tests::words(include_bytes!("../../../vk/check/shaders/wide_copy.spv"));
        let sh = compile_compute(&spv, "main", &Default::default(), &ssbo_layout(2, 0)).unwrap();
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
        let spv = crate::tests::words(include_bytes!("../../../vk/check/shaders/lds_reverse.spv"));
        let sh = compile_compute(&spv, "main", &Default::default(), &ssbo_layout(2, 0)).unwrap();
        let exec = &sh.code[..sh.exec_size / 4];
        check(exec).unwrap();

        // Replace every s_wait_dscnt one by one and confirm each is caught.
        let mut pc = 0;
        let mut tested = 0;
        while pc < exec.len() {
            let inst = decode::decode(exec, pc).unwrap();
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
            pc += usize::from(inst.words);
        }
        assert!(tested >= 2, "expected at least store+load dscnt waits");
    }

    #[test]
    fn plant_dropped_expcnt_on_vertex_export_and_pixel_interp() {
        let vs_spv =
            crate::tests::words(include_bytes!("../../../vk/check/shaders/tri_rgb.vert.spv"));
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

        let ps_spv =
            crate::tests::words(include_bytes!("../../../vk/check/shaders/tri_rgb.frag.spv"));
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
        let mut pc = 0;
        let mut patched = false;
        while pc < no_ps_exp.len() {
            let inst = decode::decode(&no_ps_exp, pc).unwrap();
            if inst.op == Op::VInterpP10F32 {
                no_ps_exp[pc] = (no_ps_exp[pc] & !(0x7 << 8)) | (0x7 << 8);
                patched = true;
                break;
            }
            pc += usize::from(inst.words);
        }
        assert!(patched, "expected v_interp_p10_f32 in tri_rgb.frag");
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
