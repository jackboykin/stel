use alloc::vec::Vec;

use super::decode::{self, Dst, EXEC_LO, Inst, M0, NULL, Op, Src, Unit, VCC_LO};
use crate::WaveSize;

pub(super) const VGPR_BASE: u16 = 128;

pub(super) fn sgpr(r: u8) -> u16 {
    u16::from(r)
}

pub(super) fn vgpr(r: u8) -> u16 {
    VGPR_BASE + u16::from(r)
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

pub(super) fn collect_reads_writes(
    inst: &Inst,
    wave: WaveSize,
    reads: &mut Vec<u16>,
    writes: &mut Vec<u16>,
) {
    reads.clear();
    writes.clear();
    let lanes = wave.mask_dwords();
    if !matches!(inst.unit, Unit::Salu | Unit::Sopp | Unit::Smem) && inst.op != Op::VNop {
        push_src(reads, Src::Sgpr(EXEC_LO), lanes);
    }
    match inst.unit {
        Unit::Salu => collect_salu_rw(inst, reads, writes),
        Unit::Sopp => match inst.op {
            Op::SCbranchVccz | Op::SCbranchVccnz => push_src(reads, Src::Sgpr(VCC_LO), lanes),
            Op::SCbranchExecz | Op::SCbranchExecnz => push_src(reads, Src::Sgpr(EXEC_LO), lanes),
            _ => {}
        },
        Unit::Smem => {
            push_src(reads, Src::Sgpr(inst.mem.base), inst.op.shape().ins[0]);
            push_src(reads, Src::Sgpr(inst.mem.soffset), 1);
            push_dst(writes, inst.dst, inst.op.shape().data);
        }
        Unit::Valu => {
            if inst.op != Op::VNop {
                let (result, source) = inst.op.dwords_in(wave);
                for (&s, &dwords) in inst.src.iter().zip(&source) {
                    push_src(reads, s, dwords);
                }
                push_dst(writes, inst.dst, result);
                push_dst(writes, inst.sdst, lanes);
                if inst.op == Op::VSwapB32 {
                    push_dst(reads, inst.dst, 1);
                    push_src(writes, inst.src[0], 1);
                }
                if let Some(y) = inst.dual {
                    let (_, ysrc) = y.op.dwords_in(wave);
                    for (&s, &dwords) in y.src.iter().zip(&ysrc) {
                        push_src(reads, s, dwords);
                    }
                    push_dst(writes, Dst::Vgpr(y.dst), 1);
                }
            }
        }
        Unit::Buffer => collect_buffer_rw(inst, reads, writes),
        Unit::Global => {
            let n = inst.op.shape().data;
            if inst.mem.base != NULL {
                push_src(reads, Src::Sgpr(inst.mem.base), 2);
                push_src(reads, Src::Vgpr(inst.mem.vaddr), 1);
            } else {
                push_src(reads, Src::Vgpr(inst.mem.vaddr), 2);
            }
            if !inst.op.is(decode::LOAD) {
                push_src(reads, Src::Vgpr(inst.mem.data), n);
            }
            push_dst(writes, inst.dst, inst.op.shape().out);
        }
        Unit::Scratch => {
            let n = inst.op.shape().data;
            if inst.mem.base != NULL {
                push_src(reads, Src::Sgpr(inst.mem.base), 1);
            }
            if inst.mem.offen {
                push_src(reads, Src::Vgpr(inst.mem.vaddr), 1);
            }
            if inst.op.is(decode::STORE) {
                push_src(reads, Src::Vgpr(inst.mem.data), n);
            }
            push_dst(writes, inst.dst, inst.op.shape().out);
        }
        Unit::Lds => {
            reads.push(vgpr(inst.mem.base));
            let n = inst.op.shape().data;
            if decode::ds_reads_data(inst.op) {
                push_src(reads, Src::Vgpr(inst.mem.data), n);
            }
            if inst.op == Op::DsCmpstoreRtnB32 {
                reads.push(vgpr(inst.mem.data1));
            }
            if !inst.op.is(decode::STORE) {
                push_dst(writes, inst.dst, n);
            }
        }
        Unit::Image => collect_image_rw(inst, reads, writes),
        Unit::LdsDir => {
            reads.push(sgpr(M0));
            push_dst(writes, inst.dst, 1);
        }
        Unit::Export => {
            for k in 0..4 {
                if (inst.exp.en >> k) & 1 != 0 {
                    reads.push(vgpr(inst.exp.vsrc[k]));
                }
            }
        }
    }
}

fn collect_salu_rw(inst: &Inst, reads: &mut Vec<u16>, writes: &mut Vec<u16>) {
    let (result, source) = inst.op.dwords();
    if matches!(inst.op, Op::SAddkCoI32 | Op::SMulkI32)
        && let Dst::Sgpr(r) = inst.dst
    {
        push_src(reads, Src::Sgpr(r), 1);
    }
    for (&s, dwords) in inst.src.iter().zip(source) {
        push_src(reads, s, dwords);
    }
    push_dst(writes, inst.dst, result);
    for k in 0..inst.op.exec_dwords() {
        reads.push(sgpr(EXEC_LO + k));
        writes.push(sgpr(EXEC_LO + k));
    }
}

fn collect_buffer_rw(inst: &Inst, reads: &mut Vec<u16>, writes: &mut Vec<u16>) {
    push_src(reads, Src::Sgpr(inst.mem.base), 4);
    push_src(reads, Src::Sgpr(inst.mem.soffset), 1);
    let addr_n = u8::from(inst.mem.idxen) + u8::from(inst.mem.offen);
    if addr_n > 0 {
        push_src(reads, Src::Vgpr(inst.mem.vaddr), addr_n);
    }
    let data_n = inst.op.shape().data;
    if inst.op.is(decode::ATOMIC) {
        push_src(reads, Src::Vgpr(inst.mem.data), data_n);
        if inst.dst != Dst::None {
            push_dst(writes, inst.dst, 1);
        }
    } else if inst.op.is(decode::STORE) {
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
    let rsrc_n = if g.r128 { 4 } else { 8 };
    push_src(reads, Src::Sgpr(g.rsrc), rsrc_n);
    if decode::is_image_sample(inst.op) {
        push_src(reads, Src::Sgpr(g.samp), 4);
    }
    let raw_coords = decode::image_coord_count(inst.op, g.dim);
    let n_coords = if g.a16 {
        raw_coords.div_ceil(2)
    } else {
        raw_coords
    };
    let slots = if decode::is_image_sample(inst.op) {
        4
    } else {
        5
    };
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
    let reads_data = decode::image_reads_data(inst.op);
    let data_n = decode::image_data_dwords(inst.op, g, reads_data);
    if reads_data {
        push_src(reads, Src::Vgpr(g.data), data_n);
    }
    if !decode::image_returns_nothing(inst) {
        push_dst(writes, Dst::Vgpr(g.data), data_n);
    }
}

#[cfg(test)]
mod tests {
    use alloc::collections::BTreeSet;

    use super::*;
    use crate::gfx12::decode::tests::samples;
    use crate::tests::assemble;

    fn named(operand: &str) -> BTreeSet<u16> {
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '[' || c == ':';
        let mut out = BTreeSet::new();
        for word in operand
            .split(|c: char| !is_name(c))
            .filter(|w| !w.is_empty())
        {
            let word = word.trim_start_matches('[');
            let base = match word.as_bytes()[0] {
                b's' => 0,
                b'v' => VGPR_BASE,
                _ => continue,
            };
            let digits = word[1..].trim_start_matches('[');
            let mut ends = digits.split(':').map(str::parse::<u16>);
            let (Some(Ok(from)), to) = (ends.next(), ends.next()) else {
                if word == "vcc_lo" {
                    out.insert(sgpr(VCC_LO));
                }
                continue;
            };
            out.extend((from..=to.and_then(Result::ok).unwrap_or(from)).map(|r| base + r));
        }
        out
    }

    #[test]
    fn every_opcode_touches_the_registers_llvm_takes_by_name() {
        let samples = samples();
        let text: Vec<&str> = samples.iter().map(|s| s.1.as_str()).collect();
        let words = assemble(&text.join("\n"));
        let implicit = sgpr(VCC_LO)..VGPR_BASE;
        let (mut reads, mut writes) = (Vec::new(), Vec::new());
        for ((op, line), inst) in samples.iter().zip(decode::insts(&words)) {
            let (_, inst) = inst.unwrap();
            collect_reads_writes(&inst, WaveSize::W32, &mut reads, &mut writes);
            let operands = line.split_once(' ').map_or("", |l| l.1);
            let mut want = named(operands);
            let mut have: BTreeSet<u16> = reads.iter().chain(&writes).copied().collect();
            want.retain(|r| !implicit.contains(r));
            have.retain(|r| !implicit.contains(r));
            assert_eq!(have, want, "{line} ({op:?})");
            let two = *op == Op::VSwapB32 || inst.dst != Dst::None && inst.sdst != Dst::None;
            let results = operands.split(", ").take(if two { 2 } else { 1 });
            let results: BTreeSet<u16> = results.flat_map(named).collect();
            for r in writes.iter().filter(|r| !implicit.contains(r)) {
                assert!(results.contains(r), "{line} writes {r}");
            }
        }
    }
}
