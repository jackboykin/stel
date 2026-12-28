use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use crate::spirv::{SpvBlock, SpvFunc, SpvInst, SpvModule, SpvType};
use crate::spirv_defs as spv;

impl SpvModule {
    pub(crate) fn leave_out_unreached(&mut self) {
        for at in 0..self.functions.len() {
            let Some(mut f) = self.functions[at].take() else {
                continue;
            };
            for b in &mut f.blocks {
                self.decide(&mut b.insts);
            }
            prune(&mut f);
            self.functions[at] = Some(f);
        }
    }

    fn decide(&self, insts: &mut [SpvInst]) {
        let [before @ .., end] = insts else { return };
        let on = (end.operands.first()).filter(|_| end.operands.len() > 1);
        let Some((on, k)) = on.and_then(|&on| Some((on, self.const_u32(on)?))) else {
            return;
        };
        match end.opcode {
            spv::OPBRANCHCONDITIONAL => {
                let to = end.operands[if k != 0 { 1 } else { 2 }];
                if (before.last()).is_some_and(|m| m.opcode == spv::OPSELECTIONMERGE) {
                    end.operands = vec![on, to, to];
                } else {
                    (end.opcode, end.operands) = (spv::OPBRANCH, vec![to]);
                }
            }
            spv::OPSWITCH => {
                let ty = self.constant(on).and_then(|c| self.ty(c.ty));
                let Some(&SpvType::Int {
                    bits: bits @ (8 | 16 | 32),
                    ..
                }) = ty
                else {
                    return;
                };
                let mask = u32::MAX >> (32 - bits);
                let mut cases = end.operands[2..].as_chunks::<2>().0.iter();
                let case = cases.find(|c| c[0] & mask == k & mask);
                end.operands = vec![on, case.map_or(end.operands[1], |c| c[1])];
            }
            _ => {}
        }
    }
}

fn prune(f: &mut SpvFunc) {
    let places = f.places();
    let mut ways = BTreeSet::new();
    let mut reached = vec![false; f.blocks.len()];
    let mut work = vec![0];
    while let Some(b) = work.pop() {
        if core::mem::replace(&mut reached[b], true) {
            continue;
        }
        let SpvBlock { label, insts } = &f.blocks[b];
        for to in insts.last().map_or_else(Vec::new, SpvInst::targets) {
            ways.insert((*label, to));
            work.extend(places.get(&to));
        }
    }
    let mut named: BTreeSet<u32> = BTreeSet::new();
    for (b, reached) in f.blocks.iter().zip(&reached) {
        if let [.., m, _] = &b.insts[..]
            && *reached
        {
            match m.opcode {
                spv::OPSELECTIONMERGE => named.extend(&m.operands[..1]),
                spv::OPLOOPMERGE => named.extend(&m.operands[..2]),
                _ => {}
            }
        }
    }
    let mut reached = reached.into_iter();
    f.blocks.retain_mut(|b| {
        if reached.next() == Some(true) {
            for phi in b.insts.iter_mut().filter(|i| i.opcode == spv::OPPHI) {
                let old = phi.operands.as_chunks::<2>().0.iter();
                let live = old.filter(|way| ways.contains(&(way[1], b.label)));
                phi.operands = live.flatten().copied().collect();
                if phi.operands.len() == 2 {
                    phi.opcode = spv::OPCOPYOBJECT;
                    phi.operands.truncate(1);
                }
            }
            return true;
        }
        b.insts = vec![SpvInst {
            opcode: spv::OPUNREACHABLE,
            ty: None,
            result: None,
            operands: Vec::new(),
        }];
        named.contains(&b.label)
    });
}
