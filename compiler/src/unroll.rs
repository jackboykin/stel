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
const MOST_RUNTIME_WOVEN_4: usize = 160;
const MOST_RUNTIME_WOVEN_2: usize = 256;

enum Kind {
    LayOut,
    Weave,
    WeaveRuntime {
        bound: u32,
        /// Extra read-only instructions in `header` (e.g. PushConstant
        /// access-chain + load) to clone into `preheader` to produce `bound`.
        bound_hoist: Vec<SpvInst>,
        init: u32,
        init_id: u32,
        step: u32,
        signed: bool,
        int_ty: u32,
        bool_ty: u32,
        cond: u32,
    },
}

struct Plan {
    header: usize,
    blocks: Vec<usize>,
    merge: u32,
    body: u32,
    latch: u32,
    preheader: u32,
    trips: u32,
    kind: Kind,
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
                    match plan.kind {
                        Kind::Weave => self.weave(&mut f, &plan),
                        Kind::LayOut => self.lay_out(&mut f, &plan),
                        Kind::WeaveRuntime { .. } => self.weave_runtime(&mut f, &plan),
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
        let [counter, bound_id] = test.operands[..] else {
            return None;
        };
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
            init: init_id,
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
        let init = self.const_u32(init_id)?;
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
        let size = self.live_size(f, &blocks, body);
        if let Some(bound) = self.const_u32(bound_id) {
            let trips = trip_count(test.opcode, init, bound, step)?;
            let laid = size.saturating_mul(trips as usize);
            let asked = control & UNROLL != 0 && trips <= MOST_ASKED.0 && laid <= MOST_ASKED.1;
            let whole = trips <= MOST_TRIPS
                && (trips <= 1 || asked || indexes_own_array(f, &blocks, counter));
            let woven = (WOVEN.into_iter())
                .find(|by| trips > MOST_TRIPS && trips.is_multiple_of(*by))
                .filter(|_| cont == latch && latch != hlabel && size <= MOST_WOVEN);
            let trips = if whole { Some(trips) } else { woven };
            return trips.map(|trips| Plan {
                header: h,
                blocks,
                merge,
                body,
                latch,
                preheader,
                trips,
                kind: if whole { Kind::LayOut } else { Kind::Weave },
            });
        }
        // Runtime-bounded counted loop: weave 4 or 2 trips into a main loop
        // with a short remainder loop so memory loads overlap in flight.
        let signed = match test.opcode {
            spv::OPULESSTHAN => false,
            spv::OPSLESSTHAN => true,
            _ => return None,
        };
        if !matches!(
            self.ty(phi.ty?),
            Some(crate::spirv::SpvType::Int { bits: 32, .. })
        ) || step != 1
            || cont != latch
            || latch == hlabel
        {
            return None;
        }
        let bound_hoist = self.hoistable_bound(f, h, &blocks, bound_id)?;
        // Both the main exit and tail entry visit the header, so only the counter and test may sit there.
        for inst in &blk.insts {
            if !matches!(
                inst.opcode,
                spv::OPPHI | spv::OPLOOPMERGE | spv::OPBRANCHCONDITIONAL
            ) && inst.result != Some(cond)
                && inst.result != Some(next)
                && !bound_hoist.contains(inst)
            {
                return None;
            }
        }
        let locals = self.local_ptrs(f);
        if !can_weave_runtime(f, h, preheader, &blocks, &locals) {
            return None;
        }
        let (phi_regs, load_regs) = self.loop_reg_budget(f, h, &blocks, &locals);
        if load_regs == 0 {
            return None;
        }
        let trips: u32 = if size <= MOST_RUNTIME_WOVEN_4 && phi_regs + 4 * load_regs <= 144 {
            4
        } else if size <= MOST_RUNTIME_WOVEN_2 && phi_regs + 2 * load_regs <= 160 {
            2
        } else {
            return None;
        };
        let stride = trips.checked_mul(step)?;
        let fits = if signed {
            (init as i32) >= 0 && (init as i32).checked_add(stride as i32).is_some()
        } else {
            init.checked_add(stride).is_some()
        };
        if !fits {
            return None;
        }
        Some(Plan {
            header: h,
            blocks,
            merge,
            body,
            latch,
            preheader,
            trips,
            kind: Kind::WeaveRuntime {
                bound: bound_id,
                bound_hoist,
                init,
                init_id,
                step,
                signed,
                int_ty: phi.ty?,
                bool_ty: test.ty?,
                cond,
            },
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

    fn weave_runtime(&mut self, f: &mut SpvFunc, plan: &Plan) {
        let Kind::WeaveRuntime {
            bound,
            ref bound_hoist,
            init,
            init_id,
            step,
            signed,
            int_ty,
            bool_ty,
            cond,
        } = plan.kind
        else {
            return;
        };
        let mut pre_hoist = Vec::with_capacity(bound_hoist.len());
        let mut hoist_map: BTreeMap<u32, u32> = BTreeMap::new();
        for inst in bound_hoist {
            let mut c = inst.clone();
            if let Some(r) = c.result {
                hoist_map.insert(r, self.fresh_like(r));
            }
            rename(&mut c, &hoist_map);
            pre_hoist.push(c);
        }
        let pre_bound = *hoist_map.get(&bound).unwrap_or(&bound);
        let hlabel = f.blocks[plan.header].label;
        let stride = plan.trips * step;
        let c_min = self.add_const_u32(int_ty, init.wrapping_add(stride));
        let c_sub = self.add_const_u32(int_ty, stride - step);
        let has_main = self.fresh_id();
        let sub_bound = self.fresh_id();
        let main_bound = self.fresh_id();
        let cmp_op = if signed {
            spv::OPSGREATERTHANEQUAL
        } else {
            spv::OPUGREATERTHANEQUAL
        };

        // Trip 0 of the main woven loop: deep copy of `plan.blocks`.
        let mut map0: BTreeMap<u32, u32> = BTreeMap::new();
        for &b in &plan.blocks {
            let blk = &f.blocks[b];
            for id in core::iter::once(blk.label).chain(blk.insts.iter().filter_map(|i| i.result)) {
                map0.entry(id).or_insert_with(|| self.fresh_like(id));
            }
        }
        let main_hdr = map0[&hlabel];
        let main_body = map0[&plan.body];
        let main_latch0 = map0[&plan.latch];
        let bridge = self.fresh_like(hlabel);
        let mut main_blocks: Vec<SpvBlock> =
            Vec::with_capacity(plan.blocks.len() * plan.trips as usize + 1);
        for &b in &plan.blocks {
            let blk = &f.blocks[b];
            let mut insts = Vec::with_capacity(blk.insts.len());
            for inst in &blk.insts {
                let is_cond = b == plan.header && inst.result == Some(cond);
                let mut c = inst.clone();
                rename(&mut c, &map0);
                if b == plan.header {
                    if is_cond {
                        c.operands[1] = main_bound;
                    } else if c.opcode == spv::OPLOOPMERGE {
                        c.operands[0] = bridge;
                        c.operands[2] |= DONT_UNROLL;
                    } else if c.opcode == spv::OPBRANCHCONDITIONAL {
                        c.operands[2] = bridge;
                    }
                }
                insts.push(c);
            }
            main_blocks.push(SpvBlock {
                label: map0[&blk.label],
                insts,
            });
        }

        // Weave trips 1..plan.trips into `main_blocks`.
        let phis0 = header_phis(&main_blocks[0], plan.preheader);
        let headers: Vec<u32> = (1..plan.trips).map(|_| self.fresh_like(main_hdr)).collect();
        let Some(&second) = headers.first() else {
            return;
        };
        let trip0_len = main_blocks.len();
        let mut map: BTreeMap<u32, u32> = BTreeMap::new();
        for (k, &header) in headers.iter().enumerate() {
            map = step_phis(&phis0, &map);
            map.insert(main_hdr, header);
            let onward = Some((header, *headers.get(k + 1).unwrap_or(&main_hdr)));
            let mut ids = Vec::new();
            for blk in main_blocks.iter().take(trip0_len) {
                ids.push(blk.label);
                ids.extend(blk.insts.iter().filter_map(|i| i.result));
            }
            for id in ids {
                map.entry(id).or_insert_with(|| self.fresh_like(id));
            }
            let mut copy = Vec::with_capacity(trip0_len);
            for (idx, blk) in main_blocks.iter().enumerate().take(trip0_len) {
                let to = (idx == 0).then_some(main_body);
                let back = (blk.label == main_latch0).then_some(onward).flatten();
                copy.push(copy_of(blk, &map, to, back));
            }
            main_blocks.extend(copy);
        }
        let last_latch = map[&main_latch0];
        for inst in &mut main_blocks[0].insts {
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
        if let Some(end) = main_blocks[..trip0_len]
            .iter_mut()
            .find(|b| b.label == main_latch0)
            .and_then(|b| b.insts.last_mut())
        {
            *end = branch(second);
        }

        // Compute `main_bound` in the preheader and redirect it to `main_hdr`.
        if let Some(pre) = f.blocks.iter_mut().find(|b| b.label == plan.preheader) {
            let mut insert_at = pre.insts.len().saturating_sub(1);
            if insert_at > 0
                && matches!(
                    pre.insts[insert_at - 1].opcode,
                    spv::OPSELECTIONMERGE | spv::OPLOOPMERGE
                )
            {
                insert_at -= 1;
            }
            let mut setup = pre_hoist;
            setup.extend([
                SpvInst {
                    opcode: cmp_op,
                    ty: Some(bool_ty),
                    result: Some(has_main),
                    operands: Vec::from([pre_bound, c_min]),
                },
                SpvInst {
                    opcode: spv::OPISUB,
                    ty: Some(int_ty),
                    result: Some(sub_bound),
                    operands: Vec::from([pre_bound, c_sub]),
                },
                SpvInst {
                    opcode: spv::OPSELECT,
                    ty: Some(int_ty),
                    result: Some(main_bound),
                    operands: Vec::from([has_main, sub_bound, init_id]),
                },
            ]);
            pre.insts.splice(insert_at..insert_at, setup);
            if let Some(term) = pre.insts.last_mut() {
                term.map_id_operands(|id| {
                    if *id == hlabel {
                        *id = main_hdr;
                    }
                });
            }
        }

        // Update the original loop header to be the remainder loop fed by `bridge`.
        for inst in &mut f.blocks[plan.header].insts {
            match inst.opcode {
                spv::OPPHI => {
                    let pre_slot = 2 - latch_slot(inst, plan.preheader);
                    if let Some(d) = inst.result {
                        inst.operands[pre_slot] = map0[&d];
                        inst.operands[pre_slot + 1] = bridge;
                    }
                }
                spv::OPLOOPMERGE => inst.operands[2] |= DONT_UNROLL,
                _ => {}
            }
        }
        main_blocks.push(SpvBlock {
            label: bridge,
            insts: Vec::from([branch(hlabel)]),
        });

        f.blocks.splice(plan.header..plan.header, main_blocks);
    }

    /// Returns the read-only header instructions needed to materialize `bound`
    /// in the preheader (empty if `bound` is already defined outside the loop),
    /// or `None` if `bound` may vary inside the loop.
    fn hoistable_bound(
        &self,
        f: &SpvFunc,
        h: usize,
        blocks: &[usize],
        bound: u32,
    ) -> Option<Vec<SpvInst>> {
        let def_in_loop = |id: u32| {
            blocks
                .iter()
                .flat_map(|&b| f.blocks[b].insts.iter().map(move |i| (b, i)))
                .find(|(_, i)| i.result == Some(id))
        };
        let Some((b, load)) = def_in_loop(bound) else {
            return Some(Vec::new());
        };
        if b != h || load.opcode != spv::OPLOAD || load.operands.len() != 1 {
            return None;
        }
        let ptr = *load.operands.first()?;
        let mut chain = Vec::new();
        let base_ptr = match def_in_loop(ptr) {
            None => ptr,
            Some((pb, ac))
                if pb == h
                    && matches!(ac.opcode, spv::OPACCESSCHAIN | spv::OPINBOUNDSACCESSCHAIN) =>
            {
                if ac.operands[1..]
                    .iter()
                    .any(|&idx| def_in_loop(idx).is_some())
                {
                    return None;
                }
                chain.push(ac.clone());
                *ac.operands.first()?
            }
            _ => return None,
        };
        let g = self.global(base_ptr)?;
        match g.storage {
            spv::STORAGE_PUSHCONSTANT | spv::STORAGE_INPUT => {}
            spv::STORAGE_UNIFORM => {
                let crate::spirv::SpvType::Pointer { pointee, .. } = self.ty(g.ptr_ty)? else {
                    return None;
                };
                if !self.uniform_buffer(*pointee) {
                    return None;
                }
            }
            _ => return None,
        }
        chain.push(load.clone());
        Some(chain)
    }

    fn add_const_u32(&mut self, ty: u32, val: u32) -> u32 {
        if let Some((id, _)) = self.constants.iter().enumerate().find(|(_, c)| {
            matches!(
                c,
                Some(crate::spirv::Constant { ty: t, val: crate::spirv::SpvConst::Scalar(v) })
                    if *t == ty && *v == val
            )
        }) {
            return id as u32;
        }
        let id = self.fresh_id();
        self.constants[id as usize] = Some(crate::spirv::Constant {
            ty,
            val: crate::spirv::SpvConst::Scalar(val),
        });
        id
    }

    fn local_ptrs(&self, f: &SpvFunc) -> BTreeSet<u32> {
        let mut locals = BTreeSet::new();
        for (id, g) in self.globals.iter().enumerate() {
            if g.as_ref()
                .is_some_and(|g| g.storage == spv::STORAGE_PRIVATE)
            {
                locals.insert(id as u32);
            }
        }
        for blk in &f.blocks {
            for inst in &blk.insts {
                if inst.opcode == spv::OPVARIABLE
                    && inst.operands.first() == Some(&spv::STORAGE_FUNCTION)
                    && let Some(r) = inst.result
                {
                    locals.insert(r);
                }
            }
        }
        let mut changed = true;
        while changed {
            changed = false;
            for blk in &f.blocks {
                for inst in &blk.insts {
                    if matches!(inst.opcode, spv::OPACCESSCHAIN | spv::OPINBOUNDSACCESSCHAIN)
                        && inst.operands.first().is_some_and(|p| locals.contains(p))
                        && let Some(r) = inst.result
                        && locals.insert(r)
                    {
                        changed = true;
                    }
                }
            }
        }
        locals
    }

    fn coop_load_regs(&self, inst: &SpvInst) -> usize {
        inst.ty
            .and_then(|t| self.coop(t).ok().flatten())
            .map_or(8, |coop| {
                let first = coop.usage == spv::COOP_USE_MATRIXAKHR;
                let on_end = match inst.operands.get(1).and_then(|&l| self.const_u32(l)) {
                    Some(spv::COOP_LAYOUT_ROWMAJORKHR) => first,
                    Some(spv::COOP_LAYOUT_COLUMNMAJORKHR) => !first,
                    _ => false,
                };
                let per = self.wave.matrix_elems();
                if on_end {
                    (per * coop.bits as usize / 32).max(1)
                } else {
                    per
                }
            })
    }

    fn loop_reg_budget(
        &self,
        f: &SpvFunc,
        h: usize,
        blocks: &[usize],
        locals: &BTreeSet<u32>,
    ) -> (usize, usize) {
        let mut phi_regs: usize = f.blocks[h]
            .insts
            .iter()
            .filter(|i| i.opcode == spv::OPPHI)
            .map(|i| i.ty.map_or(1, |t| self.approx_dwords(t)))
            .sum();
        let mut live_locals = BTreeSet::new();
        let mut written_locals = BTreeSet::new();
        let mut load_regs = 0usize;
        for &b in blocks {
            for inst in &f.blocks[b].insts {
                if matches!(inst.opcode, spv::OPSTORE | spv::OPCOPYMEMORY) {
                    if let Some(&p) = inst.operands.first()
                        && locals.contains(&p)
                    {
                        written_locals.insert(p);
                    }
                    continue;
                }
                if inst.opcode == spv::OPCOOPERATIVEMATRIXLOADKHR {
                    load_regs += self.coop_load_regs(inst);
                    continue;
                }
                if inst.opcode != spv::OPLOAD {
                    continue;
                }
                if let Some(&p) = inst.operands.first()
                    && locals.contains(&p)
                {
                    if !written_locals.contains(&p) && live_locals.insert(p) {
                        phi_regs += inst.ty.map_or(1, |t| self.approx_dwords(t));
                    }
                } else if b != h {
                    load_regs += inst.ty.map_or(1, |t| self.approx_dwords(t));
                }
            }
        }
        (phi_regs, load_regs)
    }

    fn approx_dwords(&self, ty: u32) -> usize {
        if let Ok(Some(_)) = self.coop(ty) {
            return self.wave.matrix_elems();
        }
        match self.ty(ty) {
            Some(crate::spirv::SpvType::Vector { count, .. }) => *count as usize,
            Some(crate::spirv::SpvType::Float { bits: 64, .. })
            | Some(crate::spirv::SpvType::Int { bits: 64, .. }) => 2,
            _ => 1,
        }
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

fn can_weave_runtime(
    f: &SpvFunc,
    h: usize,
    preheader: u32,
    blocks: &[usize],
    locals: &BTreeSet<u32>,
) -> bool {
    let hlabel = f.blocks[h].label;
    let in_loop: BTreeSet<usize> = blocks.iter().copied().collect();
    for &b in blocks {
        for inst in &f.blocks[b].insts {
            let mem_store = matches!(inst.opcode, spv::OPSTORE | spv::OPCOPYMEMORY)
                && inst.operands.first().is_none_or(|p| !locals.contains(p));
            let forbidden = mem_store
                || matches!(
                    inst.opcode,
                    // Lanes can take the same trip in different loops.
                    spv::OPGROUPNONUNIFORMELECT..=spv::OPGROUPNONUNIFORMLOGICALXOR
                        | spv::OPDPDX..=spv::OPFWIDTHCOARSE
                        | spv::OPIMAGESAMPLEIMPLICITLOD | spv::OPIMAGESAMPLEPROJIMPLICITLOD
                        | spv::OPIMAGESAMPLEDREFIMPLICITLOD | spv::OPIMAGESAMPLEPROJDREFIMPLICITLOD
                        | spv::OPIMAGEQUERYLOD | spv::OPFUNCTIONCALL
                        | spv::OPDEMOTETOHELPERINVOCATION | spv::OPKILL | spv::OPTERMINATEINVOCATION
                        | spv::OPCONTROLBARRIER | spv::OPMEMORYBARRIER
                        | spv::OPCOOPERATIVEMATRIXSTOREKHR | spv::OPIMAGEWRITE
                        | spv::OPATOMICLOAD..=spv::OPATOMICXOR
                )
                || (b != h && inst.opcode == spv::OPLOOPMERGE);
            if forbidden {
                return false;
            }
        }
    }
    let mut outside_preds = 0usize;
    for (bi, blk) in f.blocks.iter().enumerate() {
        if in_loop.contains(&bi) {
            continue;
        }
        for inst in &blk.insts {
            if matches!(inst.opcode, spv::OPSELECTIONMERGE | spv::OPLOOPMERGE)
                && inst.operands.contains(&hlabel)
            {
                return false;
            }
        }
        if let Some(term) = blk.insts.last() {
            let hits = term.targets().into_iter().filter(|&t| t == hlabel).count();
            if hits > 0 {
                if blk.label != preheader || term.opcode != spv::OPBRANCH {
                    return false;
                }
                outside_preds += 1;
            }
        }
    }
    outside_preds == 1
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

    #[test]
    fn runtime_bounded_load_loop_weaves_with_remainder() {
        let mut m = module_with(0, false);
        // Replace constant bound (5) with a PushConstant load inside the header,
        // and add a StorageBuffer load in the body so the loop qualifies.
        let ptr_pc_u32 = m.fresh_id();
        let pc_var = m.fresh_id();
        let bound_load = m.fresh_id();
        let ptr_sb_u32 = m.fresh_id();
        let sb_var = m.fresh_id();
        let body_load = m.fresh_id();
        m.types[ptr_pc_u32 as usize] = Some(SpvType::Pointer {
            storage: spv::STORAGE_PUSHCONSTANT,
            pointee: 1,
        });
        m.globals[pc_var as usize] = Some(crate::spirv::GlobalVar {
            id: pc_var,
            ptr_ty: ptr_pc_u32,
            storage: spv::STORAGE_PUSHCONSTANT,
            init: None,
        });
        m.types[ptr_sb_u32 as usize] = Some(SpvType::Pointer {
            storage: spv::STORAGE_STORAGEBUFFER,
            pointee: 1,
        });
        m.globals[sb_var as usize] = Some(crate::spirv::GlobalVar {
            id: sb_var,
            ptr_ty: ptr_sb_u32,
            storage: spv::STORAGE_STORAGEBUFFER,
            init: None,
        });
        {
            let f = m.functions[13].as_mut().unwrap();
            let hdr = &mut f.blocks[1];
            hdr.insts
                .insert(1, inst(spv::OPLOAD, Some(1), Some(bound_load), &[pc_var]));
            hdr.insts[2].operands[1] = bound_load;
            f.blocks[2]
                .insts
                .insert(0, inst(spv::OPLOAD, Some(1), Some(body_load), &[sb_var]));
        }
        m.unroll_constant_loops();
        let f = m.functions[13].as_ref().unwrap();
        let adds = f
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .filter(|i| i.opcode == spv::OPIADD)
            .count();
        // 4 woven trips in the main loop + 1 trip in the remainder loop.
        assert_eq!(adds, 5);
        let loops = f
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .filter(|i| i.opcode == spv::OPLOOPMERGE)
            .count();
        assert_eq!(loops, 2);
    }

    #[test]
    fn runtime_bounded_loop_with_copy_memory_to_buffer_is_not_woven() {
        let mut m = module_with(0, false);
        let ptr_pc_u32 = m.fresh_id();
        let pc_var = m.fresh_id();
        let bound_load = m.fresh_id();
        let ptr_sb_u32 = m.fresh_id();
        let sb_src = m.fresh_id();
        let sb_dst = m.fresh_id();
        let body_load = m.fresh_id();
        m.types[ptr_pc_u32 as usize] = Some(SpvType::Pointer {
            storage: spv::STORAGE_PUSHCONSTANT,
            pointee: 1,
        });
        m.globals[pc_var as usize] = Some(crate::spirv::GlobalVar {
            id: pc_var,
            ptr_ty: ptr_pc_u32,
            storage: spv::STORAGE_PUSHCONSTANT,
            init: None,
        });
        m.types[ptr_sb_u32 as usize] = Some(SpvType::Pointer {
            storage: spv::STORAGE_STORAGEBUFFER,
            pointee: 1,
        });
        for id in [sb_src, sb_dst] {
            m.globals[id as usize] = Some(crate::spirv::GlobalVar {
                id,
                ptr_ty: ptr_sb_u32,
                storage: spv::STORAGE_STORAGEBUFFER,
                init: None,
            });
        }
        {
            let f = m.functions[13].as_mut().unwrap();
            let hdr = &mut f.blocks[1];
            hdr.insts
                .insert(1, inst(spv::OPLOAD, Some(1), Some(bound_load), &[pc_var]));
            hdr.insts[2].operands[1] = bound_load;
            f.blocks[2]
                .insts
                .insert(0, inst(spv::OPLOAD, Some(1), Some(body_load), &[sb_src]));
            f.blocks[2]
                .insts
                .insert(1, inst(spv::OPCOPYMEMORY, None, None, &[sb_dst, sb_src]));
        }
        m.unroll_loops();
        let f = m.functions[13].as_ref().unwrap();
        let loops = f
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .filter(|i| i.opcode == spv::OPLOOPMERGE)
            .count();
        assert_eq!(
            loops, 1,
            "OpCopyMemory to StorageBuffer must block runtime weaving"
        );
    }
}
