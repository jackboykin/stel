//! Promotes simple scalar/vector `Function`-storage `OpVariable`s in SPIR-V
//! into SSA `OpPhi` values (Cytron et al. dominator-frontier mem2reg) before
//! constant folding and loop unrolling. Unoptimized SPIR-V (e.g., from glslc
//! without `spirv-opt`) stores loop counters in local variables; promoting them
//! lets `unroll` see constant trip counts and eliminates scratch spilling of
//! statically indexed local arrays.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use crate::spirv::{Constant, SpvConst, SpvFunc, SpvInst, SpvModule, SpvType};
use crate::spirv_defs as spv;

struct VarSpec {
    id: u32,
    ty: u32,
    init: Option<u32>,
}

struct Cfg {
    rpo: Vec<usize>,
    pos: Vec<Option<usize>>,
    preds: Vec<Vec<usize>>,
    succs: Vec<Vec<usize>>,
    dom_children: Vec<Vec<usize>>,
    df: Vec<Vec<usize>>,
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
        let cfg = build_cfg(f);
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
        for &bi in &cfg.rpo {
            for inst in &f.blocks[bi].insts {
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
            for &y in &cfg.df[b] {
                if cfg.preds[y].len() >= 2 && has_phi.insert(y) {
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

fn build_cfg(f: &SpvFunc) -> Cfg {
    let n = f.blocks.len();
    let at = f.places();
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (bi, blk) in f.blocks.iter().enumerate() {
        let Some(term) = blk.insts.last() else {
            continue;
        };
        for t in term.targets() {
            if let Some(&ti) = at.get(&t)
                && !succs[bi].contains(&ti)
            {
                succs[bi].push(ti);
            }
        }
    }

    let mut visited = vec![false; n];
    let mut post = Vec::with_capacity(n);
    dfs_post(0, &succs, &mut visited, &mut post);
    post.reverse();
    let rpo = post;
    let mut pos: Vec<Option<usize>> = vec![None; n];
    for (idx, &b) in rpo.iter().enumerate() {
        pos[b] = Some(idx);
    }

    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &b in &rpo {
        for &s in &succs[b] {
            if pos[s].is_some() {
                preds[s].push(b);
            }
        }
    }

    let mut idom: Vec<Option<usize>> = vec![None; n];
    idom[0] = Some(0);
    let mut changed = true;
    while changed {
        changed = false;
        for &b in rpo.iter().skip(1) {
            let new_idom = intersect_preds(&preds[b], &idom, &pos);
            if new_idom != idom[b] {
                idom[b] = new_idom;
                changed = true;
            }
        }
    }

    let mut dom_children: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &b in rpo.iter().skip(1) {
        if let Some(parent) = idom[b] {
            dom_children[parent].push(b);
        }
    }

    let mut df: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &b in &rpo {
        if preds[b].len() < 2 {
            continue;
        }
        for &p in &preds[b] {
            let mut runner = p;
            while Some(runner) != idom[b] {
                if !df[runner].contains(&b) {
                    df[runner].push(b);
                }
                let Some(next) = idom[runner] else {
                    break;
                };
                if next == runner {
                    break;
                }
                runner = next;
            }
        }
    }

    Cfg {
        rpo,
        pos,
        preds,
        succs,
        dom_children,
        df,
    }
}

fn dfs_post(start: usize, succs: &[Vec<usize>], visited: &mut [bool], post: &mut Vec<usize>) {
    let mut stack = vec![(start, 0usize)];
    visited[start] = true;
    while let Some((b, next)) = stack.last_mut() {
        let cur = *b;
        if *next < succs[cur].len() {
            let s = succs[cur][*next];
            *next += 1;
            if !visited[s] {
                visited[s] = true;
                stack.push((s, 0));
            }
        } else {
            post.push(cur);
            stack.pop();
        }
    }
}

fn intersect_preds(
    preds: &[usize],
    idom: &[Option<usize>],
    pos: &[Option<usize>],
) -> Option<usize> {
    let mut acc: Option<usize> = None;
    for &p in preds {
        if idom[p].is_none() {
            continue;
        }
        acc = Some(match acc {
            None => p,
            Some(a) => intersect(a, p, idom, pos),
        });
    }
    acc
}

fn intersect(mut a: usize, mut b: usize, idom: &[Option<usize>], pos: &[Option<usize>]) -> usize {
    while a != b {
        while pos[a] > pos[b] {
            a = idom[a].unwrap_or(0);
        }
        while pos[b] > pos[a] {
            b = idom[b].unwrap_or(0);
        }
    }
    a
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
        for &s in &self.cfg.succs[bi] {
            if self.cfg.pos[s].is_none() {
                continue;
            }
            for &(vi, phi_id) in &self.placed[s] {
                let val = self.current(vi);
                let ops = self.phi_operands.entry(phi_id).or_default();
                ops.push(val);
                ops.push(label);
            }
        }

        for &child in &self.cfg.dom_children[bi] {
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
