//! Loops over a constant count are laid out once per trip, so each copy
//! sees its counter as a constant. Taken only where that removes work:
//! the counter indexes the function's own array, the loop runs at most
//! once, or the source asks for it on a short loop. Longer loops with a
//! short body stay loops and weave several trips into one turn.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use crate::spirv::{SpvBlock, SpvFunc, SpvInst, SpvModule};
use crate::spirv_defs as spv;

const MOST_TRIPS: u32 = 32;
const MOST_GROWN: usize = 1 << 17;

const UNROLL: u32 = 0x1;
const DONT_UNROLL: u32 = 0x2;
const MOST_ASKED: (u32, usize) = (8, 4096);
const WOVEN: [u32; 3] = [8, 4, 2];
const MOST_WOVEN: usize = 48;

struct Plan {
    header: usize,
    blocks: Vec<usize>,
    merge: u32,
    body: u32,
    latch: u32,
    preheader: u32,
    trips: u32,
    woven: bool,
}

impl SpvModule {
    pub(crate) fn unroll_constant_loops(&mut self) {
        loop {
            let mut any = false;
            for at in 0..self.functions.len() {
                let Some(mut f) = self.functions[at].take() else {
                    continue;
                };
                merge_loop_cond_blocks(&mut f);
                while let Some(plan) = self.plan(&f) {
                    if plan.woven {
                        self.weave(&mut f, &plan);
                    } else {
                        self.lay_out(&mut f, &plan);
                    }
                    merge_loop_cond_blocks(&mut f);
                    any = true;
                }
                self.functions[at] = Some(f);
            }
            if !any {
                return;
            }
            self.fold_function_constants();
        }
    }

    fn plan(&self, f: &SpvFunc) -> Option<Plan> {
        let size: usize = f.blocks.iter().map(|b| b.insts.len()).sum();
        f.blocks.iter().enumerate().find_map(|(h, blk)| {
            let plan = self.plan_at(f, h, blk)?;
            let grown: usize = (plan.blocks.iter())
                .map(|&b| f.blocks[b].insts.len())
                .sum::<usize>()
                * plan.trips as usize;
            (size + grown <= MOST_GROWN).then_some(plan)
        })
    }

    fn plan_at(&self, f: &SpvFunc, h: usize, blk: &SpvBlock) -> Option<Plan> {
        let lm = blk.insts.iter().find(|i| i.opcode == spv::OPLOOPMERGE)?;
        let merge = lm.operands[0];
        let cont = lm.operands[1];
        let control = lm.operands[2];
        let term = blk.insts.last()?;
        if term.opcode != spv::OPBRANCHCONDITIONAL
            || term.operands[2] != merge
            || control & DONT_UNROLL != 0
        {
            return None;
        }
        let (cond, body) = (term.operands[0], term.operands[1]);
        let def = |id: u32| blk.insts.iter().find(|i| i.result == Some(id));
        let test = def(cond)?;
        let [counter, bound] = test.operands[..] else {
            return None;
        };
        let bound = self.const_u32(bound)?;
        let phi = def(counter).filter(|i| i.opcode == spv::OPPHI)?;
        let phis = blk.insts.iter().filter(|i| i.opcode == spv::OPPHI);
        if phis.clone().any(|p| p.operands.len() != 4) {
            return None;
        }
        let blocks = loop_blocks(f, h, body, merge)?;
        let inside = |l: u32| blocks.iter().any(|&b| f.blocks[b].label == l);
        struct LoopPhiIncoming {
            init: u32,
            preheader: u32,
            next: u32,
            latch: u32,
        }
        let LoopPhiIncoming {
            init,
            preheader,
            next,
            latch,
        } = match phi.operands[..] {
            [a, pa, b, pb] if inside(pb) && !inside(pa) => LoopPhiIncoming {
                init: a,
                preheader: pa,
                next: b,
                latch: pb,
            },
            [b, pb, a, pa] if inside(pb) && !inside(pa) => LoopPhiIncoming {
                init: a,
                preheader: pa,
                next: b,
                latch: pb,
            },
            _ => return None,
        };
        let latch_blk = blocks
            .iter()
            .map(|&b| &f.blocks[b])
            .find(|b| b.label == latch)?;
        let step = latch_blk
            .insts
            .iter()
            .chain(&blk.insts)
            .find(|i| i.result == Some(next))?;
        let step = match (step.opcode, &step.operands[..]) {
            (spv::OPIADD, &[a, c] | &[c, a]) if a == counter => self.const_u32(c),
            _ => None,
        };
        let step = step.filter(|&s| s > 0)?;
        let init = self.const_u32(init)?;
        let hlabel = blk.label;
        let latch_branches_to_header = matches!(
            latch_blk.insts.last(),
            Some(i) if i.opcode == spv::OPBRANCH && i.operands == [hlabel]
        );
        if !inside(cont)
            || continued(f, &blocks, cont) > 1
            || (latch != hlabel && !latch_branches_to_header)
        {
            return None;
        }
        let trips = trip_count(test.opcode, init, bound, step)?;
        let size = self.live_size(f, &blocks, body);
        let laid = size.saturating_mul(trips as usize);
        let asked = control & UNROLL != 0 && trips <= MOST_ASKED.0 && laid <= MOST_ASKED.1;
        let whole =
            trips <= MOST_TRIPS && (trips <= 1 || asked || indexes_own_array(f, &blocks, counter));
        let woven = (WOVEN.into_iter())
            .find(|by| trips > MOST_TRIPS && trips.is_multiple_of(*by))
            .filter(|_| cont == latch && latch != hlabel && size <= MOST_WOVEN);
        let trips = if whole { Some(trips) } else { woven };
        trips.map(|trips| Plan {
            header: h,
            blocks,
            merge,
            body,
            latch,
            preheader,
            trips,
            woven: !whole,
        })
    }

    fn live_size(&self, f: &SpvFunc, blocks: &[usize], body: u32) -> usize {
        let at: BTreeMap<u32, usize> = blocks.iter().map(|&b| (f.blocks[b].label, b)).collect();
        let mut seen = BTreeSet::new();
        let mut work = Vec::from([body]);
        while let Some(l) = work.pop() {
            let Some(&b) = at.get(&l).filter(|_| seen.insert(l)) else {
                continue;
            };
            let Some(t) = f.blocks[b].insts.last() else {
                continue;
            };
            let known = t.operands.first().and_then(|&c| self.const_u32(c));
            match (t.opcode, known) {
                (spv::OPBRANCHCONDITIONAL, Some(c)) => {
                    work.push(t.operands[if c != 0 { 1 } else { 2 }])
                }
                (spv::OPSWITCH, Some(v)) => {
                    let case = t.operands[2..]
                        .chunks(2)
                        .find(|c| c[0] == v && c.len() == 2);
                    work.push(case.map_or(t.operands[1], |c| c[1]));
                }
                _ => work.extend(t.targets()),
            }
        }
        seen.iter()
            .filter_map(|l| at.get(l))
            .map(|&b| f.blocks[b].insts.len())
            .sum()
    }

    fn lay_out(&mut self, f: &mut SpvFunc, plan: &Plan) {
        let hlabel = f.blocks[plan.header].label;
        let phis = header_phis(&f.blocks[plan.header], plan.preheader);
        let headers: Vec<u32> = (0..=plan.trips).map(|_| self.fresh_like(hlabel)).collect();
        let mut made: Vec<SpvBlock> = Vec::new();
        let mut map: BTreeMap<u32, u32> = BTreeMap::new();
        for (k, &header) in headers.iter().enumerate() {
            let last = k == plan.trips as usize;
            let copied = if last {
                &plan.blocks[..1]
            } else {
                &plan.blocks[..]
            };
            map = if k == 0 {
                phis.iter().map(|p| (p.dst, p.preheader_val)).collect()
            } else {
                step_phis(&phis, &map)
            };
            map.insert(hlabel, header);
            let edge = CopyEdge {
                header_to: if last { plan.merge } else { plan.body },
                onward: (!last).then(|| (header, headers[k + 1])),
            };
            self.clone_blocks(f, plan, copied, edge, &mut map, &mut made);
        }
        let exit = map;
        let gone: BTreeSet<usize> = plan.blocks.iter().copied().collect();
        let mut out = Vec::with_capacity(f.blocks.len() + made.len());
        for (b, mut blk) in core::mem::take(&mut f.blocks).into_iter().enumerate() {
            if b == plan.header {
                out.append(&mut made);
            }
            if gone.contains(&b) {
                continue;
            }
            let entering = blk.label == plan.preheader;
            for inst in &mut blk.insts {
                if entering && !inst.targets().is_empty() {
                    inst.map_id_operands(|id| {
                        if *id == hlabel {
                            *id = headers[0];
                        }
                    });
                } else {
                    rename(inst, &exit);
                }
            }
            out.push(blk);
        }
        f.blocks = out;
    }

    fn weave(&mut self, f: &mut SpvFunc, plan: &Plan) {
        let hlabel = f.blocks[plan.header].label;
        let phis = header_phis(&f.blocks[plan.header], plan.preheader);
        let headers: Vec<u32> = (1..plan.trips).map(|_| self.fresh_like(hlabel)).collect();
        let Some(&second) = headers.first() else {
            return;
        };
        let mut made: Vec<SpvBlock> = Vec::new();
        let mut map: BTreeMap<u32, u32> = BTreeMap::new();
        for (k, &header) in headers.iter().enumerate() {
            map = step_phis(&phis, &map);
            map.insert(hlabel, header);
            let edge = CopyEdge {
                header_to: plan.body,
                onward: Some((header, *headers.get(k + 1).unwrap_or(&hlabel))),
            };
            self.clone_blocks(f, plan, &plan.blocks, edge, &mut map, &mut made);
        }
        let last_latch = map[&plan.latch];
        let after = plan.blocks.iter().copied().max().unwrap_or(plan.header);
        for inst in &mut f.blocks[plan.header].insts {
            match inst.opcode {
                spv::OPPHI => {
                    let at = latch_slot(inst, plan.preheader);
                    let next = inst.operands[at];
                    inst.operands[at] = *map.get(&next).unwrap_or(&next);
                    inst.operands[at + 1] = last_latch;
                }
                spv::OPLOOPMERGE => inst.operands[1] = last_latch,
                _ => {}
            }
        }
        let latch = f.blocks.iter_mut().find(|b| b.label == plan.latch);
        if let Some(end) = latch.and_then(|b| b.insts.last_mut()) {
            *end = branch(second);
        }
        f.blocks.splice(after + 1..after + 1, made);
    }

    fn clone_blocks(
        &mut self,
        f: &SpvFunc,
        plan: &Plan,
        copied: &[usize],
        edge: CopyEdge,
        map: &mut BTreeMap<u32, u32>,
        made: &mut Vec<SpvBlock>,
    ) {
        for &b in copied {
            let blk = &f.blocks[b];
            let ids = core::iter::once(blk.label).chain(blk.insts.iter().filter_map(|i| i.result));
            for id in ids {
                map.entry(id).or_insert_with(|| self.fresh_like(id));
            }
        }
        for &b in copied {
            let blk = &f.blocks[b];
            let to = (b == plan.header).then_some(edge.header_to);
            let back = (blk.label == plan.latch).then_some(edge.onward).flatten();
            made.push(copy_of(blk, map, to, back));
        }
    }

    pub(crate) fn fresh_id(&mut self) -> u32 {
        let id = self.id_count as u32;
        self.id_count += 1;
        self.decorations.push(None);
        self.types.push(None);
        self.constants.push(None);
        self.globals.push(None);
        self.functions.push(None);
        self.local_sizes.push(None);
        self.exec_modes.push(Vec::new());
        id
    }

    fn fresh_like(&mut self, like: u32) -> u32 {
        let id = self.fresh_id();
        self.decorations[id as usize] = self.decorations[like as usize].clone();
        id
    }
}

#[derive(Clone, Copy)]
struct CopyEdge {
    header_to: u32,
    onward: Option<(u32, u32)>,
}

#[derive(Clone, Copy)]
struct HeaderPhi {
    dst: u32,
    preheader_val: u32,
    latch_val: u32,
}

fn latch_slot(phi: &SpvInst, preheader: u32) -> usize {
    if phi.operands[1] == preheader { 2 } else { 0 }
}

fn header_phis(header: &SpvBlock, preheader: u32) -> Vec<HeaderPhi> {
    header
        .insts
        .iter()
        .filter(|i| i.opcode == spv::OPPHI)
        .filter_map(|p| {
            let at = latch_slot(p, preheader);
            Some(HeaderPhi {
                dst: p.result?,
                preheader_val: p.operands[2 - at],
                latch_val: p.operands[at],
            })
        })
        .collect()
}

fn step_phis(phis: &[HeaderPhi], before: &BTreeMap<u32, u32>) -> BTreeMap<u32, u32> {
    phis.iter()
        .map(|p| (p.dst, *before.get(&p.latch_val).unwrap_or(&p.latch_val)))
        .collect()
}

fn continued(f: &SpvFunc, blocks: &[usize], cont: u32) -> usize {
    let ends = blocks.iter().filter_map(|&b| f.blocks[b].insts.last());
    ends.filter(|t| t.targets().contains(&cont)).count()
}

fn trip_count(opcode: u16, init: u32, bound: u32, step: u32) -> Option<u32> {
    match opcode {
        spv::OPULESSTHAN => {
            if init >= bound {
                return Some(0);
            }
            let trips = u64::from(bound - init).div_ceil(u64::from(step));
            let end = u64::from(init).checked_add(trips.checked_mul(u64::from(step))?)?;
            (end <= u64::from(u32::MAX)).then_some(trips as u32)
        }
        spv::OPSLESSTHAN => {
            let i = init as i32;
            let b = bound as i32;
            let s = step as i32;
            if s <= 0 {
                return None;
            }
            if i >= b {
                return Some(0);
            }
            let diff = i64::from(b) - i64::from(i);
            let trips = (diff + i64::from(s) - 1) / i64::from(s);
            let end = i64::from(i) + trips * i64::from(s);
            (end <= i64::from(i32::MAX)).then_some(trips as u32)
        }
        spv::OPINOTEQUAL => {
            if bound < init {
                return None;
            }
            let diff = bound - init;
            diff.is_multiple_of(step).then_some(diff / step)
        }
        _ => None,
    }
}

fn merge_loop_cond_blocks(f: &mut SpvFunc) {
    let mut pred_counts: BTreeMap<u32, usize> = BTreeMap::new();
    for blk in &f.blocks {
        if let Some(term) = blk.insts.last() {
            for t in term.targets() {
                *pred_counts.entry(t).or_default() += 1;
            }
        }
    }
    let at = f.places();
    let mut folded: BTreeSet<usize> = BTreeSet::new();
    let mut label_remap: BTreeMap<u32, u32> = BTreeMap::new();
    for h in 0..f.blocks.len() {
        if folded.contains(&h) {
            continue;
        }
        let Some((merge, cond_label)) = split_loop_header(&f.blocks[h]) else {
            continue;
        };
        if pred_counts.get(&cond_label).copied() != Some(1) {
            continue;
        }
        let Some(&ci) = at.get(&cond_label) else {
            continue;
        };
        if ci == h || folded.contains(&ci) || !is_mergeable_cond(&f.blocks[ci], merge) {
            continue;
        }
        let cond_insts = core::mem::take(&mut f.blocks[ci].insts);
        let Some((term, body)) = cond_insts.split_last() else {
            continue;
        };
        let h_insts = &mut f.blocks[h].insts;
        h_insts.pop();
        let lm = h_insts.pop();
        h_insts.extend_from_slice(body);
        if let Some(lm) = lm {
            h_insts.push(lm);
        }
        h_insts.push(term.clone());
        folded.insert(ci);
        label_remap.insert(cond_label, f.blocks[h].label);
    }
    if folded.is_empty() {
        return;
    }
    let mut keep = Vec::with_capacity(f.blocks.len() - folded.len());
    for (bi, mut blk) in core::mem::take(&mut f.blocks).into_iter().enumerate() {
        if folded.contains(&bi) {
            continue;
        }
        remap_phi_labels(&mut blk, &label_remap);
        keep.push(blk);
    }
    f.blocks = keep;
}

fn remap_phi_labels(blk: &mut SpvBlock, label_remap: &BTreeMap<u32, u32>) {
    for inst in &mut blk.insts {
        if inst.opcode != spv::OPPHI {
            continue;
        }
        for pair in inst.operands.as_chunks_mut::<2>().0 {
            if let Some(&new_label) = label_remap.get(&pair[1]) {
                pair[1] = new_label;
            }
        }
    }
}

fn split_loop_header(blk: &SpvBlock) -> Option<(u32, u32)> {
    let len = blk.insts.len();
    if len < 2 {
        return None;
    }
    let lm = &blk.insts[len - 2];
    let br = &blk.insts[len - 1];
    if lm.opcode != spv::OPLOOPMERGE || br.opcode != spv::OPBRANCH {
        return None;
    }
    Some((lm.operands[0], br.operands[0]))
}

fn is_mergeable_cond(blk: &SpvBlock, merge: u32) -> bool {
    if blk.insts.iter().any(|i| {
        matches!(
            i.opcode,
            spv::OPPHI | spv::OPLOOPMERGE | spv::OPSELECTIONMERGE
        )
    }) {
        return false;
    }
    matches!(
        blk.insts.last(),
        Some(t) if t.opcode == spv::OPBRANCHCONDITIONAL && t.operands.get(2) == Some(&merge)
    )
}

fn indexes_own_array(f: &SpvFunc, blocks: &[usize], counter: u32) -> bool {
    let own: BTreeSet<u32> = (f.blocks.iter().flat_map(|b| &b.insts))
        .filter(|i| {
            i.opcode == spv::OPVARIABLE && i.operands.first() == Some(&spv::STORAGE_FUNCTION)
        })
        .filter_map(|i| i.result)
        .collect();
    let mut derived = BTreeSet::from([counter]);
    let mut changed = true;
    while changed {
        changed = false;
        for &b in blocks {
            for inst in &f.blocks[b].insts {
                let arith = matches!(
                    inst.opcode,
                    spv::OPIADD
                        | spv::OPISUB
                        | spv::OPIMUL
                        | spv::OPSHIFTLEFTLOGICAL
                        | spv::OPSHIFTRIGHTLOGICAL
                        | spv::OPBITWISEOR
                        | spv::OPBITWISEAND
                        | spv::OPCOPYOBJECT
                );
                if arith
                    && let Some(r) = inst.result
                    && inst.operands.iter().any(|op| derived.contains(op))
                    && derived.insert(r)
                {
                    changed = true;
                }
            }
        }
    }
    let chains = blocks.iter().flat_map(|&b| &f.blocks[b].insts);
    chains
        .filter(|i| matches!(i.opcode, spv::OPACCESSCHAIN | spv::OPINBOUNDSACCESSCHAIN))
        .any(|i| {
            let (base, indices) = i.operands.split_first().unzip();
            base.is_some_and(|b| own.contains(b))
                && indices.is_some_and(|x| x.iter().any(|id| derived.contains(id)))
        })
}

fn copy_of(
    blk: &SpvBlock,
    map: &BTreeMap<u32, u32>,
    header_to: Option<u32>,
    onward: Option<(u32, u32)>,
) -> SpvBlock {
    let kept =
        |i: &&SpvInst| header_to.is_none() || !matches!(i.opcode, spv::OPPHI | spv::OPLOOPMERGE);
    let insts = (blk.insts.iter().filter(kept))
        .map(|inst| {
            let mut inst = match header_to {
                Some(to) if inst.opcode == spv::OPBRANCHCONDITIONAL => branch(to),
                _ => inst.clone(),
            };
            rename(&mut inst, map);
            if let Some((from, to)) = onward
                && inst.opcode == spv::OPBRANCH
                && inst.operands[0] == from
            {
                inst.operands[0] = to;
            }
            inst
        })
        .collect();
    SpvBlock {
        label: map[&blk.label],
        insts,
    }
}

fn branch(to: u32) -> SpvInst {
    SpvInst {
        opcode: spv::OPBRANCH,
        ty: None,
        result: None,
        operands: Vec::from([to]),
    }
}

fn rename(inst: &mut SpvInst, map: &BTreeMap<u32, u32>) {
    if let Some(r) = &mut inst.result
        && let Some(&to) = map.get(r)
    {
        *r = to;
    }
    inst.map_id_operands(|id| {
        if let Some(&to) = map.get(id) {
            *id = to;
        }
    });
}

fn loop_blocks(f: &SpvFunc, h: usize, body: u32, merge: u32) -> Option<Vec<usize>> {
    let at = f.places();
    let header = f.blocks[h].label;
    let mut seen = BTreeSet::from([h]);
    let mut work = Vec::from([*at.get(&body)?]);
    while let Some(b) = work.pop() {
        if !seen.insert(b) {
            continue;
        }
        let insts = &f.blocks[b].insts;
        for t in insts.last()?.targets() {
            if t == merge {
                return None;
            }
            if t != header {
                work.push(*at.get(&t)?);
            }
        }
        // A construct inside owns its merge block even when nothing reaches
        // it, and each copy of the construct needs its own.
        let own = insts
            .iter()
            .rev()
            .nth(1)
            .filter(|i| b != h && matches!(i.opcode, spv::OPSELECTIONMERGE | spv::OPLOOPMERGE));
        if let Some(m) = own {
            work.push(*at.get(&m.operands[0])?);
        }
    }
    let mut blocks: Vec<usize> = seen.into_iter().collect();
    blocks.sort_by_key(|&b| (b != h, b));
    Some(blocks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spirv::{Constant, SpvConst, SpvType};

    fn inst(opcode: u16, ty: Option<u32>, result: Option<u32>, operands: &[u32]) -> SpvInst {
        SpvInst {
            opcode,
            ty,
            result,
            operands: operands.to_vec(),
        }
    }

    fn module_with(bound: u32, single_block: bool) -> SpvModule {
        let id_count = 16;
        let mut types = alloc::vec![None; id_count];
        types[1] = Some(SpvType::Int {
            bits: 32,
            signed: false,
        });
        types[2] = Some(SpvType::Bool);
        let mut constants = alloc::vec![None; id_count];
        constants[3] = Some(Constant {
            ty: 1,
            val: SpvConst::Scalar(0),
        });
        constants[4] = Some(Constant {
            ty: 1,
            val: SpvConst::Scalar(1),
        });
        constants[5] = Some(Constant {
            ty: 1,
            val: SpvConst::Scalar(bound),
        });
        const PRE: u32 = 6;
        const HDR: u32 = 7;
        const BODY: u32 = 8;
        const MERGE: u32 = 9;
        const K: u32 = 10;
        const NEXT: u32 = 11;
        const CMP: u32 = 12;
        let blocks = if single_block {
            alloc::vec![
                SpvBlock {
                    label: PRE,
                    insts: alloc::vec![branch(HDR)],
                },
                SpvBlock {
                    label: HDR,
                    insts: alloc::vec![
                        inst(spv::OPPHI, Some(1), Some(K), &[3, PRE, NEXT, HDR]),
                        inst(spv::OPIADD, Some(1), Some(NEXT), &[K, 4]),
                        inst(spv::OPULESSTHAN, Some(2), Some(CMP), &[K, 5]),
                        inst(spv::OPLOOPMERGE, None, None, &[MERGE, HDR, 0]),
                        inst(spv::OPBRANCHCONDITIONAL, None, None, &[CMP, HDR, MERGE]),
                    ],
                },
                SpvBlock {
                    label: MERGE,
                    insts: alloc::vec![inst(spv::OPRETURN, None, None, &[])],
                },
            ]
        } else {
            alloc::vec![
                SpvBlock {
                    label: PRE,
                    insts: alloc::vec![branch(HDR)],
                },
                SpvBlock {
                    label: HDR,
                    insts: alloc::vec![
                        inst(spv::OPPHI, Some(1), Some(K), &[3, PRE, NEXT, BODY]),
                        inst(spv::OPULESSTHAN, Some(2), Some(CMP), &[K, 5]),
                        inst(spv::OPLOOPMERGE, None, None, &[MERGE, BODY, 0]),
                        inst(spv::OPBRANCHCONDITIONAL, None, None, &[CMP, BODY, MERGE]),
                    ],
                },
                SpvBlock {
                    label: BODY,
                    insts: alloc::vec![
                        inst(spv::OPIADD, Some(1), Some(NEXT), &[K, 4]),
                        branch(HDR),
                    ],
                },
                SpvBlock {
                    label: MERGE,
                    insts: alloc::vec![inst(spv::OPRETURN, None, None, &[])],
                },
            ]
        };
        let mut functions = alloc::vec![None; id_count];
        functions[13] = Some(SpvFunc {
            id: 13,
            ret_ty: 0,
            fn_ty: 0,
            params: Vec::new(),
            blocks,
        });
        SpvModule {
            wave: crate::WaveSize::W32,
            version: 0x0001_0000,
            bound: id_count as u32,
            id_count,
            glsl_std_450: None,
            entry_points: Vec::new(),
            local_sizes: alloc::vec![None; id_count],
            exec_modes: alloc::vec![Vec::new(); id_count],
            decorations: alloc::vec![None; id_count],
            member_decorations: BTreeMap::new(),
            types,
            constants,
            globals: alloc::vec![None; id_count],
            functions,
        }
    }

    #[test]
    fn single_block_loop_keeps_its_exit_and_large_loop_weaves() {
        let mut single = module_with(64, true);
        single.unroll_constant_loops();
        let hdr = &single.functions[13].as_ref().unwrap().blocks[1];
        assert_eq!(hdr.insts.last().unwrap().opcode, spv::OPBRANCHCONDITIONAL);

        let mut huge = module_with(2_000_000, false);
        huge.unroll_constant_loops();
        let f = huge.functions[13].as_ref().unwrap();
        let adds = f
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .filter(|i| i.opcode == spv::OPIADD)
            .count();
        assert_eq!(adds, 8);
    }
}
