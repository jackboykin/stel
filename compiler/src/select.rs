//! Small selections whose arms only compute become selects: both arms run
//! and each phi picks by the condition. A divergent branch costs a saved
//! and restored mask, and no load is issued across it.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use crate::spirv::{SpvFunc, SpvInst, SpvModule, SpvType};
use crate::spirv_defs as spv;

const MOST_IN_ARM: usize = 12;

struct Plan {
    header: usize,
    cond: u32,
    arms: [Option<usize>; 2],
    merge: usize,
}

impl SpvModule {
    pub(crate) fn select_small_branches(&mut self) {
        for at in 0..self.functions.len() {
            let Some(mut f) = self.functions[at].take() else {
                continue;
            };
            let labels = f.places();
            let mut entries: BTreeMap<u32, usize> = BTreeMap::new();
            for t in f.blocks.iter().filter_map(|b| b.insts.last()) {
                for to in t.targets() {
                    *entries.entry(to).or_default() += 1;
                }
            }
            let mut gone = BTreeSet::new();
            for h in (0..f.blocks.len()).rev() {
                if let Some(plan) = self.selection(&f, h, &labels, &entries) {
                    flatten(&mut f, &plan);
                    entries.insert(f.blocks[plan.merge].label, 1);
                    gone.extend(plan.arms.iter().flatten().map(|&b| f.blocks[b].label));
                }
            }
            f.blocks.retain(|b| !gone.contains(&b.label));
            self.functions[at] = Some(f);
        }
    }

    fn selection(
        &self,
        f: &SpvFunc,
        h: usize,
        at: &BTreeMap<u32, usize>,
        entries: &BTreeMap<u32, usize>,
    ) -> Option<Plan> {
        let entered = |l: u32| entries.get(&l).copied().unwrap_or(0);
        let [.., sm, br] = &f.blocks[h].insts[..] else {
            return None;
        };
        if sm.opcode != spv::OPSELECTIONMERGE || br.opcode != spv::OPBRANCHCONDITIONAL {
            return None;
        }
        let (merge, cond) = (sm.operands[0], br.operands[0]);
        let [t, e] = [br.operands[1], br.operands[2]];
        let arm = |l: u32| -> Option<Option<usize>> {
            if l == merge {
                return Some(None);
            }
            let b = *at.get(&l)?;
            let [body @ .., end] = &f.blocks[b].insts[..] else {
                return None;
            };
            let goes = end.opcode == spv::OPBRANCH && end.operands[0] == merge;
            let computes = body.len() <= MOST_IN_ARM && body.iter().all(|i| self.computes(i));
            (entered(l) == 1 && goes && computes).then_some(Some(b))
        };
        let arms = [arm(t)?, arm(e)?];
        let merge_at = *at.get(&merge)?;
        let froms = arms.map(|a| f.blocks[a.unwrap_or(h)].label);
        let mut phis = f.blocks[merge_at]
            .insts
            .iter()
            .filter(|i| i.opcode == spv::OPPHI);
        let picked = |p: &SpvInst| {
            froms
                .iter()
                .all(|&l| p.operands.chunks(2).any(|w| w[1] == l))
        };
        let values = phis.all(|p| !self.is_pointer(p.ty) && picked(p));
        let known = self.const_u32(cond).is_some();
        (t != e && entered(merge) == 2 && values && !known).then_some(Plan {
            header: h,
            cond,
            arms,
            merge: merge_at,
        })
    }

    fn computes(&self, inst: &SpvInst) -> bool {
        inst.result.is_some()
            && inst.writes().is_none()
            && !self.is_pointer(inst.ty)
            && (crate::spirv::folds_in_a_body(inst.opcode) || also_computes(inst.opcode))
    }

    fn is_pointer(&self, ty: Option<u32>) -> bool {
        ty.is_some_and(|t| matches!(self.ty(t), Some(SpvType::Pointer { .. })))
    }
}

fn also_computes(op: u16) -> bool {
    matches!(
        op,
        spv::OPFADD
            | spv::OPFSUB
            | spv::OPFMUL
            | spv::OPFDIV
            | spv::OPFNEGATE
            | spv::OPFREM
            | spv::OPFMOD
            | spv::OPCONVERTFTOU
            | spv::OPCONVERTFTOS
            | spv::OPCONVERTSTOF
            | spv::OPCONVERTUTOF
            | spv::OPFCONVERT
            | spv::OPBITCAST
            | spv::OPEXTINST
            | spv::OPCOMPOSITEEXTRACT
            | spv::OPCOMPOSITECONSTRUCT
            | spv::OPCOMPOSITEINSERT
            | spv::OPVECTORSHUFFLE
            | spv::OPVECTORTIMESSCALAR
            | spv::OPCOPYOBJECT
            | spv::OPISNAN
            | spv::OPISINF
            | spv::OPBITFIELDINSERT
            | spv::OPBITFIELDSEXTRACT
            | spv::OPBITFIELDUEXTRACT
            | spv::OPBITCOUNT
            | spv::OPBITREVERSE
            | spv::OPFORDEQUAL
            | spv::OPFORDNOTEQUAL
            | spv::OPFORDLESSTHAN
            | spv::OPFORDGREATERTHAN
            | spv::OPFORDLESSTHANEQUAL
            | spv::OPFORDGREATERTHANEQUAL
            | spv::OPFUNORDLESSTHAN
            | spv::OPFUNORDNOTEQUAL
            | spv::OPDOT
            | spv::OPSDOT
            | spv::OPUDOT
            | spv::OPSUDOT
            | spv::OPSDOTACCSAT
            | spv::OPUDOTACCSAT
            | spv::OPSUDOTACCSAT
    )
}

fn flatten(f: &mut SpvFunc, plan: &Plan) {
    let label = |arm: Option<usize>| arm.map_or(f.blocks[plan.header].label, |b| f.blocks[b].label);
    let froms = plan.arms.map(label);
    let merge_label = f.blocks[plan.merge].label;
    let mut run: Vec<SpvInst> = Vec::new();
    for b in plan.arms.iter().flatten() {
        let body = &f.blocks[*b].insts;
        run.extend(body[..body.len() - 1].iter().cloned());
    }
    let (phis, rest): (Vec<SpvInst>, Vec<SpvInst>) =
        core::mem::take(&mut f.blocks[plan.merge].insts)
            .into_iter()
            .partition(|i| i.opcode == spv::OPPHI);
    for phi in phis {
        let from = |side: u32| phi.operands.chunks(2).find(|p| p[1] == side).map(|p| p[0]);
        let [t, e] = froms.map(|l| from(l).unwrap_or(l));
        run.push(SpvInst {
            opcode: spv::OPSELECT,
            ty: phi.ty,
            result: phi.result,
            operands: Vec::from([plan.cond, t, e]),
        });
    }
    f.blocks[plan.merge].insts = rest;
    let header = &mut f.blocks[plan.header].insts;
    header.truncate(header.len() - 2);
    header.extend(run);
    header.push(SpvInst {
        opcode: spv::OPBRANCH,
        ty: None,
        result: None,
        operands: Vec::from([merge_label]),
    });
}
