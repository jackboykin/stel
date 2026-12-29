//! Promotes simple scalar/vector `Function`-storage `OpVariable`s in SPIR-V
//! into SSA `OpPhi` values (Cytron et al. dominator-frontier mem2reg) before
//! constant folding and loop unrolling. Unoptimized SPIR-V (e.g., from glslc
//! without `spirv-opt`) stores loop counters in local variables; promoting them
//! lets `unroll` see constant trip counts and eliminates scratch spilling of
//! statically indexed local arrays.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Reverse;

use crate::dom::{self, UNREACHED};
use crate::ir::BlockId;
use crate::spirv::{Constant, SpvConst, SpvFunc, SpvInst, SpvModule, SpvType};
use crate::spirv_defs as spv;

struct VarSpec {
    id: u32,
    ty: u32,
    init: Option<u32>,
}

struct Cfg {
    succs: Vec<Vec<BlockId>>,
    under: Vec<Vec<usize>>,
    frontier: Vec<Vec<usize>>,
}

impl Cfg {
    fn new(f: &SpvFunc) -> Self {
        let at = f.places();
        let succs = f.blocks.iter().map(|b| {
            let to = b.insts.last().map_or_else(Vec::new, SpvInst::targets);
            let to: BTreeSet<usize> = to.iter().filter_map(|t| at.get(t).copied()).collect();
            to.into_iter().map(BlockId).collect()
        });
        let (succs, preds) = dom::both_ways(succs.collect());
        let (idom, num) = dom::dominators(&succs, &preds);
        let mut under = vec![Vec::new(); preds.len()];
        let mut order: Vec<usize> = (1..preds.len()).filter(|&b| idom[b] != UNREACHED).collect();
        order.sort_by_key(|&b| Reverse(num[b]));
        for b in order {
            under[idom[b]].push(b);
        }
        Self {
            succs,
            under,
            frontier: dom::frontiers(&preds, &idom, |_, _| true),
        }
    }
}

impl SpvModule {
    pub(crate) fn promote_local_vars(&mut self) {
        for at in 0..self.functions.len() {
            let Some(mut f) = self.functions[at].take() else {
                continue;
            };
            self.promote_func_vars(&mut f);
            self.functions[at] = Some(f);
        }
    }

    fn promote_func_vars(&mut self, f: &mut SpvFunc) {
        if f.blocks.is_empty() {
            return;
        }
        let vars = self.promotable_vars(f);
        if vars.is_empty() {
            return;
        }
        let cfg = Cfg::new(f);
        let var_idx: BTreeMap<u32, usize> = vars
            .iter()
            .enumerate()
            .map(|(idx, v)| (v.id, idx))
            .collect();
        let placed = self.place_phis(f, &vars, &var_idx, &cfg);
        let mut ctx = RenameCtx {
            module: self,
            vars: &vars,
            var_idx: &var_idx,
            cfg: &cfg,
            placed: &placed,
            stacks: vec![Vec::new(); vars.len()],
            undefs: vec![None; vars.len()],
            replace: BTreeMap::new(),
            removed: vec![BTreeSet::new(); f.blocks.len()],
            phi_operands: BTreeMap::new(),
        };
        ctx.rename(0, f);
        let RenameCtx {
            replace,
            removed,
            phi_operands,
            undefs,
            ..
        } = ctx;

        for (vi, undef) in undefs.into_iter().enumerate() {
            if let Some(uid) = undef {
                self.constants[uid as usize] = Some(Constant {
                    ty: vars[vi].ty,
                    val: SpvConst::Null,
                });
            }
        }

        for (bi, blk) in f.blocks.iter_mut().enumerate() {
            let mut out = Vec::with_capacity(blk.insts.len() + placed[bi].len());
            for &(vi, phi_id) in &placed[bi] {
                let operands = phi_operands.get(&phi_id).cloned().unwrap_or_default();
                out.push(SpvInst {
                    opcode: spv::OPPHI,
                    ty: Some(vars[vi].ty),
                    result: Some(phi_id),
                    operands,
                });
            }
            for (ii, inst) in core::mem::take(&mut blk.insts).into_iter().enumerate() {
                let is_promoted_var = bi == 0
                    && inst.opcode == spv::OPVARIABLE
                    && inst.result.is_some_and(|r| var_idx.contains_key(&r));
                if is_promoted_var || removed[bi].contains(&ii) {
                    continue;
                }
                out.push(inst);
            }
            blk.insts = out;
        }

        rewrite_all(f, &replace);
    }

    fn promotable_vars(&self, f: &SpvFunc) -> Vec<VarSpec> {
        let mut candidates: BTreeMap<u32, VarSpec> = BTreeMap::new();
        for inst in &f.blocks[0].insts {
            if inst.opcode != spv::OPVARIABLE
                || inst.operands.first() != Some(&spv::STORAGE_FUNCTION)
            {
                continue;
            }
            let (Some(ptr_ty), Some(id)) = (inst.ty, inst.result) else {
                continue;
            };
            let Some(&SpvType::Pointer { pointee, .. }) = self.ty(ptr_ty) else {
                continue;
            };
            if is_promotable_type(self.ty(pointee)) {
                candidates.insert(
                    id,
                    VarSpec {
                        id,
                        ty: pointee,
                        init: inst.operands.get(1).copied(),
                    },
                );
            }
        }
        if candidates.is_empty() {
            return Vec::new();
        }
        for blk in &f.blocks {
            for inst in &blk.insts {
                reject_escaping_uses(inst, &mut candidates);
            }
        }
        candidates.into_values().collect()
    }

    fn place_phis(
        &mut self,
        f: &SpvFunc,
        vars: &[VarSpec],
        var_idx: &BTreeMap<u32, usize>,
        cfg: &Cfg,
    ) -> Vec<Vec<(usize, u32)>> {
        let mut def_blocks: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); vars.len()];
        for (bi, blk) in f.blocks.iter().enumerate() {
            for inst in &blk.insts {
                if inst.opcode == spv::OPSTORE
                    && let Some(&vi) = inst.operands.first().and_then(|v| var_idx.get(v))
                {
                    def_blocks[vi].insert(bi);
                }
            }
        }
        let mut placed: Vec<Vec<(usize, u32)>> = vec![Vec::new(); f.blocks.len()];
        for (vi, defs) in def_blocks.iter().enumerate() {
            self.place_var_phis(vi, defs, cfg, &mut placed);
        }
        placed
    }

    fn place_var_phis(
        &mut self,
        vi: usize,
        defs: &BTreeSet<usize>,
        cfg: &Cfg,
        placed: &mut [Vec<(usize, u32)>],
    ) {
        let mut has_phi = BTreeSet::new();
        let mut work: Vec<usize> = defs.iter().copied().collect();
        while let Some(b) = work.pop() {
            for &y in &cfg.frontier[b] {
                if has_phi.insert(y) {
                    let phi_id = self.fresh_id();
                    placed[y].push((vi, phi_id));
                    if !defs.contains(&y) {
                        work.push(y);
                    }
                }
            }
        }
    }
}

fn is_promotable_type(ty: Option<&SpvType>) -> bool {
    matches!(
        ty,
        Some(SpvType::Bool | SpvType::Int { .. } | SpvType::Float { .. } | SpvType::Vector { .. })
    )
}

fn reject_escaping_uses(inst: &SpvInst, candidates: &mut BTreeMap<u32, VarSpec>) {
    match inst.opcode {
        spv::OPLOAD if inst.operands.len() == 1 => {}
        spv::OPSTORE if inst.operands.len() == 2 => {
            if let Some(&val) = inst.operands.get(1) {
                candidates.remove(&val);
            }
        }
        _ => {
            for &op in &inst.operands {
                candidates.remove(&op);
            }
        }
    }
}

struct RenameCtx<'a> {
    module: &'a mut SpvModule,
    vars: &'a [VarSpec],
    var_idx: &'a BTreeMap<u32, usize>,
    cfg: &'a Cfg,
    placed: &'a [Vec<(usize, u32)>],
    stacks: Vec<Vec<u32>>,
    undefs: Vec<Option<u32>>,
    replace: BTreeMap<u32, u32>,
    removed: Vec<BTreeSet<usize>>,
    phi_operands: BTreeMap<u32, Vec<u32>>,
}

impl RenameCtx<'_> {
    fn current(&mut self, vi: usize) -> u32 {
        if let Some(&v) = self.stacks[vi].last() {
            return v;
        }
        if let Some(init) = self.vars[vi].init {
            return init;
        }
        if let Some(u) = self.undefs[vi] {
            return u;
        }
        let u = self.module.fresh_id();
        self.undefs[vi] = Some(u);
        u
    }

    fn resolve(&self, mut id: u32) -> u32 {
        while let Some(&next) = self.replace.get(&id) {
            if next == id {
                break;
            }
            id = next;
        }
        id
    }

    fn rename(&mut self, bi: usize, f: &SpvFunc) {
        let mut pushed: Vec<usize> = Vec::new();
        for &(vi, phi_id) in &self.placed[bi] {
            self.stacks[vi].push(phi_id);
            pushed.push(vi);
        }

        for (ii, inst) in f.blocks[bi].insts.iter().enumerate() {
            if inst.opcode == spv::OPLOAD
                && inst.operands.len() == 1
                && let Some(&vi) = self.var_idx.get(&inst.operands[0])
                && let Some(res) = inst.result
            {
                let val = self.current(vi);
                self.replace.insert(res, val);
                self.removed[bi].insert(ii);
            } else if inst.opcode == spv::OPSTORE
                && inst.operands.len() == 2
                && let Some(&vi) = self.var_idx.get(&inst.operands[0])
            {
                let val = self.resolve(inst.operands[1]);
                self.stacks[vi].push(val);
                pushed.push(vi);
                self.removed[bi].insert(ii);
            }
        }

        let label = f.blocks[bi].label;
        for &BlockId(s) in &self.cfg.succs[bi] {
            for &(vi, phi_id) in &self.placed[s] {
                let val = self.current(vi);
                let ops = self.phi_operands.entry(phi_id).or_default();
                ops.push(val);
                ops.push(label);
            }
        }

        for &child in &self.cfg.under[bi] {
            self.rename(child, f);
        }

        for vi in pushed.into_iter().rev() {
            self.stacks[vi].pop();
        }
    }
}

fn rewrite_all(f: &mut SpvFunc, replace: &BTreeMap<u32, u32>) {
    if replace.is_empty() {
        return;
    }
    let resolve = |mut id: u32| {
        while let Some(&next) = replace.get(&id) {
            if next == id {
                break;
            }
            id = next;
        }
        id
    };
    for blk in &mut f.blocks {
        for inst in &mut blk.insts {
            inst.map_id_operands(|id| *id = resolve(*id));
        }
    }
}
