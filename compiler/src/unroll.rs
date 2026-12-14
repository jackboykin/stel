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
const MOST_COUNTED: u32 = 1 << 20;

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
                while let Some(plan) = self.plan(&f) {
                    if plan.woven {
                        self.weave(&mut f, &plan);
                    } else {
                        self.lay_out(&mut f, &plan);
                    }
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
        let one = match (step.opcode, &step.operands[..]) {
            (spv::OPIADD, &[a, c] | &[c, a]) if a == counter => self.const_u32(c),
            _ => None,
        };
        let init = self.const_u32(init)?;
        if one != Some(1) || !inside(cont) || continued(f, &blocks, cont) > 1 {
            return None;
        }
        let holds = |i: u32| match test.opcode {
            spv::OPULESSTHAN => i < bound,
            spv::OPSLESSTHAN => (i as i32) < bound as i32,
            spv::OPINOTEQUAL => i != bound,
            _ => false,
        };
        let mut trips = 0;
        while holds(init.wrapping_add(trips)) {
            trips += 1;
            if trips > MOST_COUNTED {
                return None;
            }
        }
        let size = self.live_size(f, &blocks, body);
        let laid = size * trips as usize;
        let asked = control & UNROLL != 0 && trips <= MOST_ASKED.0 && laid <= MOST_ASKED.1;
        let whole =
            trips <= MOST_TRIPS && (trips <= 1 || asked || indexes_own_array(f, &blocks, counter));
        let woven = (WOVEN.into_iter())
            .find(|by| trips > MOST_TRIPS && trips.is_multiple_of(*by))
            .filter(|_| cont == latch && size <= MOST_WOVEN);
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
        #[derive(Clone, Copy)]
        struct HeaderPhi {
            dst: u32,
            preheader_val: u32,
            latch_val: u32,
        }
        let phis: Vec<HeaderPhi> = (f.blocks[plan.header].insts.iter())
            .filter(|i| i.opcode == spv::OPPHI)
            .filter_map(|p| {
                let a = p.operands[0];
                let pa = p.operands[1];
                let b = p.operands[2];
                let (preheader_val, latch_val) = if pa == plan.preheader { (a, b) } else { (b, a) };
                Some(HeaderPhi {
                    dst: p.result?,
                    preheader_val,
                    latch_val,
                })
            })
            .collect();
        let headers: Vec<u32> = (0..=plan.trips).map(|_| self.fresh_like(hlabel)).collect();
        let mut made: Vec<SpvBlock> = Vec::new();
        let mut map: BTreeMap<u32, u32> = BTreeMap::new();
        for k in 0..=plan.trips as usize {
            let last = k == plan.trips as usize;
            let copied = if last {
                &plan.blocks[..1]
            } else {
                &plan.blocks[..]
            };
            let before = core::mem::take(&mut map);
            for &HeaderPhi {
                dst: phi,
                preheader_val: pre,
                latch_val: latch,
            } in &phis
            {
                let v = if k == 0 {
                    pre
                } else {
                    *before.get(&latch).unwrap_or(&latch)
                };
                map.insert(phi, v);
            }
            map.insert(hlabel, headers[k]);
            for &b in copied {
                let blk = &f.blocks[b];
                let ids =
                    core::iter::once(blk.label).chain(blk.insts.iter().filter_map(|i| i.result));
                for id in ids {
                    map.entry(id).or_insert_with(|| self.fresh_like(id));
                }
            }
            for &b in copied {
                let blk = &f.blocks[b];
                let header_to =
                    (b == plan.header).then_some(if last { plan.merge } else { plan.body });
                let onward =
                    (blk.label == plan.latch && !last).then(|| (headers[k], headers[k + 1]));
                made.push(copy_of(blk, &map, header_to, onward));
            }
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
        let phis: Vec<(u32, u32)> = (f.blocks[plan.header].insts.iter())
            .filter(|i| i.opcode == spv::OPPHI)
            .filter_map(|p| {
                let from_latch = if p.operands[1] == plan.preheader {
                    2
                } else {
                    0
                };
                Some((p.result?, p.operands[from_latch]))
            })
            .collect();
        let headers: Vec<u32> = (1..plan.trips).map(|_| self.fresh_like(hlabel)).collect();
        let mut made: Vec<SpvBlock> = Vec::new();
        let mut map: BTreeMap<u32, u32> = BTreeMap::new();
        for (k, &header) in headers.iter().enumerate() {
            let before = core::mem::take(&mut map);
            for &(phi, next) in &phis {
                map.insert(phi, *before.get(&next).unwrap_or(&next));
            }
            map.insert(hlabel, header);
            for &b in &plan.blocks {
                let blk = &f.blocks[b];
                let ids =
                    core::iter::once(blk.label).chain(blk.insts.iter().filter_map(|i| i.result));
                for id in ids {
                    map.entry(id).or_insert_with(|| self.fresh_like(id));
                }
            }
            let onward = (header, *headers.get(k + 1).unwrap_or(&hlabel));
            for &b in &plan.blocks {
                let blk = &f.blocks[b];
                let header_to = (b == plan.header).then_some(plan.body);
                let onward = (blk.label == plan.latch).then_some(onward);
                made.push(copy_of(blk, &map, header_to, onward));
            }
        }
        let Some(&second) = headers.first() else {
            return;
        };
        let last_latch = map[&plan.latch];
        let after = plan.blocks.iter().copied().max().unwrap_or(plan.header);
        for inst in &mut f.blocks[plan.header].insts {
            match inst.opcode {
                spv::OPPHI => {
                    let at = if inst.operands[1] == plan.preheader {
                        2
                    } else {
                        0
                    };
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

    fn fresh_id(&mut self) -> u32 {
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

fn continued(f: &SpvFunc, blocks: &[usize], cont: u32) -> usize {
    let ends = blocks.iter().filter_map(|&b| f.blocks[b].insts.last());
    ends.filter(|t| t.targets().contains(&cont)).count()
}

fn indexes_own_array(f: &SpvFunc, blocks: &[usize], counter: u32) -> bool {
    let own: BTreeSet<u32> = (f.blocks.iter().flat_map(|b| &b.insts))
        .filter(|i| {
            i.opcode == spv::OPVARIABLE && i.operands.first() == Some(&spv::STORAGE_FUNCTION)
        })
        .filter_map(|i| i.result)
        .collect();
    let chains = blocks.iter().flat_map(|&b| &f.blocks[b].insts);
    chains
        .filter(|i| matches!(i.opcode, spv::OPACCESSCHAIN | spv::OPINBOUNDSACCESSCHAIN))
        .any(|i| {
            let (base, indices) = i.operands.split_first().unzip();
            base.is_some_and(|b| own.contains(b)) && indices.is_some_and(|x| x.contains(&counter))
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
