//! Spilling moves values and makes none. This holds it to that: the program
//! after spilling is the program before, with every read given the dwords it
//! was given before, whether left alone, out of a lane of a row, out of
//! scratch, or made again from a recipe.
//!
//! A dword is named by where it began: a value of the program before, a
//! constant, a load of memory nothing writes, an attribute. Rows are the
//! wave's and follow its branches; scratch is each lane's and follows the
//! lanes (`regalloc::Flow`).
//!
//! Not judged here: that a lane stored to scratch is on when it is read back.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use alloc::{format, vec};

use crate::dom;
use crate::ir::{Bank, BlockId, Function, Inst, Lane, Op, Part, Phi, Term, Val};
use crate::record::CompileError;

type Atom = u32;
const UNDEF: Atom = 0;
/// What a slot holds while no way into its block has been walked: anything.
const ANY: Atom = u32::MAX;

/// Every true name for a slot's or value's dword. Empty is nothing known.
type Cell = Vec<Atom>;

fn has(cell: &Cell, a: Atom) -> bool {
    cell.contains(&a) || cell.contains(&ANY)
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
    Undef,
    Val(u32, u8),
    Const(u32, u8),
    Load {
        base: Vec<Atom>,
        soffset: Option<Atom>,
        offset: i32,
        part: Part,
    },
    Attribute {
        raw: bool,
        attr: u8,
        chan: u8,
    },
}

struct Atoms {
    ids: BTreeMap<Node, Atom>,
    raw: Vec<bool>,
}

impl Atoms {
    fn new() -> Self {
        let mut atoms = Self {
            ids: BTreeMap::new(),
            raw: Vec::new(),
        };
        atoms.id(Node::Undef);
        atoms
    }

    fn id(&mut self, node: Node) -> Atom {
        let next = self.ids.len() as Atom;
        let raw = matches!(node, Node::Attribute { raw: true, .. });
        let id = *self.ids.entry(node).or_insert(next);
        if id == next {
            self.raw.push(raw);
        }
        id
    }

    fn moved(&mut self, width: u8, op: &Op, of: impl Fn(Val) -> Option<Vec<Atom>>) -> Option<Cell> {
        let one = width == 1;
        Some(match *op {
            Op::Const(c) => (0..width).map(|k| self.id(Node::Const(c, k))).collect(),
            Op::Undef => vec![UNDEF; width.into()],
            Op::Extract(whole, k) if one => vec![*of(whole)?.get(usize::from(k))?],
            Op::Combine(ref parts) => {
                let mut all = Vec::new();
                for &p in parts {
                    all.extend(of(p)?);
                }
                (all.len() == usize::from(width)).then_some(all)?
            }
            Op::SLoad {
                base,
                soffset,
                offset,
                part,
                coherent: false,
                ..
            } if part == Part::Dwords || one => {
                let base = of(base)?;
                let soffset = match soffset {
                    Some(s) => Some(*of(s)?.first()?),
                    None => None,
                };
                let dword = |k: u8| Node::Load {
                    base: base.clone(),
                    soffset,
                    offset: offset + 4 * i32::from(k),
                    part,
                };
                (0..width).map(|k| self.id(dword(k))).collect()
            }
            Op::LdsParamLoad { attr, chan } | Op::LdsParamRaw { attr, chan } if one => {
                let raw = matches!(*op, Op::LdsParamRaw { .. });
                vec![self.id(Node::Attribute { raw, attr, chan })]
            }
            _ => return None,
        })
    }
}

fn refused(what: impl core::fmt::Display) -> CompileError {
    CompileError::new(format!("spillcheck: {what}"))
}

/// What slots hold. A way in that never wrote a slot brings no lane that
/// reads it, so the slot is what the other ways left.
#[derive(Clone, PartialEq)]
struct Held<K> {
    known: BTreeMap<K, Cell>,
    unwalked: bool,
}

impl<K: Ord + Copy> Held<K> {
    fn get(&self, k: K) -> Cell {
        let unwritten = || if self.unwalked { vec![ANY] } else { Vec::new() };
        self.known.get(&k).cloned().unwrap_or_else(unwritten)
    }

    fn met(ways: &[&Self]) -> Self {
        let keys = ways.iter().flat_map(|w| w.known.keys().copied());
        let mut known = BTreeMap::new();
        for k in keys {
            if known.contains_key(&k) {
                continue;
            }
            let written = |w: &&&Self| w.unwalked || w.known.contains_key(&k);
            let mut cells = ways.iter().filter(written).map(|w| w.get(k));
            let first = cells.next().unwrap_or_default();
            let both = |a: Cell, b: Cell| match (a.contains(&ANY), b.contains(&ANY)) {
                (true, _) => b,
                (_, true) => a,
                _ => a.into_iter().filter(|x| b.contains(x)).collect(),
            };
            known.insert(k, cells.fold(first, both));
        }
        Self {
            known,
            unwalked: ways.iter().all(|w| w.unwalked),
        }
    }
}

/// A lane of a row by `(row, lane)`, a dword of scratch by its byte.
#[derive(Clone, PartialEq)]
struct Slots {
    rows: Held<(u8, u8)>,
    scratch: Held<i32>,
}

struct Check<'a> {
    before: &'a Function,
    after: &'a Function,
    atoms: Atoms,
    /// One name for each dword of each value of the program before.
    was: Vec<Vec<Atom>>,
    preds: Vec<Vec<usize>>,
}

impl<'a> Check<'a> {
    /// An edge the spiller split runs through a block of its own.
    fn origin(&self, b: usize) -> usize {
        if b < self.before.blocks.len() {
            b
        } else {
            self.preds[b].first().copied().unwrap_or(b)
        }
    }

    fn is_slot_row(&self, row: u8) -> bool {
        row >= self.before.rows
    }

    fn is_slot_byte(&self, voff: Option<Val>, offset: i32, part: Part) -> bool {
        voff.is_none() && part == Part::Dwords && offset >= self.before.scratch_bytes as i32
    }

    /// The blocks whose lanes arrive at `b` with what they stored.
    fn lane_ways(&self, b: usize) -> Vec<usize> {
        let vector = |v: Val| self.before.info(v).bank == Bank::Vgpr;
        let phis = self.before.blocks.get(b).map_or(&[][..], |blk| &blk.phis);
        let mut named: Vec<usize> = (phis.iter().filter(|p| vector(p.dst)))
            .flat_map(|p| p.incoming.iter().map(|&(from, _)| from.0))
            .collect();
        if named.is_empty() {
            return self.preds[b].clone();
        }
        named.sort_unstable();
        named.dedup();
        let split = |from: usize| {
            self.preds[b]
                .iter()
                .copied()
                .find(|&q| self.origin(q) == from)
        };
        named
            .into_iter()
            .map(|from| split(from).unwrap_or(from))
            .collect()
    }

    fn entry(&self, b: usize, out: &[Option<Slots>]) -> Slots {
        let seen = |ways: Vec<usize>| -> Vec<(usize, &Slots)> {
            let left = |q: usize| Some((q, out[q].as_ref()?));
            ways.into_iter().filter_map(left).collect()
        };
        let (wave, lanes) = (seen(self.preds[b].clone()), seen(self.lane_ways(b)));
        let rows: Vec<_> = wave.iter().map(|w| &w.1.rows).collect();
        let scratch: Vec<_> = lanes.iter().map(|w| &w.1.scratch).collect();
        let mut slots = Slots {
            rows: Held::met(&rows),
            scratch: Held::met(&scratch),
        };
        // The program starts with every slot unwritten.
        slots.rows.unwalked &= b != 0;
        slots.scratch.unwalked &= b != 0;
        self.name_phis(b, &lanes, &mut slots.scratch);
        slots
    }

    /// A slot every edge filled with what a phi of `b` takes from that edge
    /// holds the phi.
    fn name_phis(&self, b: usize, lanes: &[(usize, &Slots)], held: &mut Held<i32>) {
        let phis = self.before.blocks.get(b).map_or(&[][..], |blk| &blk.phis);
        let mut bytes: Vec<i32> = (lanes.iter())
            .flat_map(|w| w.1.scratch.known.keys().copied())
            .collect();
        bytes.sort_unstable();
        bytes.dedup();
        let dwords = |phi: &'a Phi| {
            let names = self.was[phi.dst.0 as usize].iter().copied();
            names.enumerate().map(move |named| (phi, named))
        };
        for (phi, (k, name)) in phis.iter().flat_map(dwords) {
            let takes = |&(q, left): &(usize, &Slots), byte: i32| {
                let from = BlockId(self.origin(q));
                let Some(&(_, x)) = phi.incoming.iter().find(|i| i.0 == from) else {
                    return false;
                };
                let want = self.was[x.0 as usize][k];
                want == UNDEF || has(&left.scratch.get(byte), want)
            };
            let filled = |&&byte: &&i32| !lanes.is_empty() && lanes.iter().all(|w| takes(w, byte));
            for &byte in bytes.iter().filter(filled) {
                let cell = held.known.entry(byte).or_default();
                if !cell.contains(&name) {
                    cell.push(name);
                }
            }
        }
    }

    fn run(
        &mut self,
        b: usize,
        slots: &mut Slots,
        made: &mut [Option<Vec<Cell>>],
        judge: bool,
    ) -> Result<(), CompileError> {
        let (before, after) = (self.before, self.after);
        let old = before.values.len() as u32;
        let blk = &after.blocks[b];
        let was = before.blocks.get(b);
        let at = |what: &dyn core::fmt::Debug| format!("bb{b}: {what:?}");

        if let (true, Some(was)) = (judge, was) {
            for phi in &blk.phis {
                let Some(then) = was.phis.iter().find(|p| p.dst == phi.dst) else {
                    return Err(refused(format!("{}: a phi of its own", at(&phi.dst))));
                };
                for &(q, r) in &phi.incoming {
                    let from = BlockId(self.origin(q.0));
                    let x = then.incoming.iter().find(|i| i.0 == from);
                    let x =
                        x.ok_or_else(|| refused(format!("{}: a way in of its own", at(phi))))?;
                    self.same(made, r, x.1)
                        .map_err(|e| refused(format!("{}: {e}", at(phi))))?;
                }
            }
        }
        for phi in &blk.phis {
            made[phi.dst.0 as usize] = Some(self.named(phi.dst));
        }

        let mut next = 0;
        let then: &[Inst] = was.map_or(&[], |w| &w.insts);
        for inst in &blk.insts {
            let cells = |made: &[Option<Vec<Cell>>], v: Val| made[v.0 as usize].clone();
            match (inst.dst, &inst.op) {
                (
                    None,
                    &Op::RowStore {
                        row,
                        lane: Lane::Imm(l),
                        data,
                    },
                ) if self.is_slot_row(row) => {
                    let cell = cells(made, data).and_then(|c| c.into_iter().next());
                    slots.rows.known.insert((row, l), cell.unwrap_or_default());
                    continue;
                }
                (
                    None,
                    &Op::ScratchStore {
                        voff,
                        data,
                        offset,
                        width,
                        part,
                    },
                ) if self.is_slot_byte(voff, offset, part) => {
                    let data = cells(made, data).unwrap_or_default();
                    for k in 0..width {
                        let cell = data.get(usize::from(k)).cloned().unwrap_or_default();
                        let raw = |&a: &Atom| a != ANY && self.atoms.raw[a as usize];
                        if judge && cell.iter().any(raw) {
                            return Err(refused(format!(
                                "{}: a raw attribute stored to scratch, which holds only the lanes that are on",
                                at(inst)
                            )));
                        }
                        slots.scratch.known.insert(offset + 4 * i32::from(k), cell);
                    }
                    continue;
                }
                (Some(d), op) if d.0 >= old => {
                    let width = after.info(d).width;
                    let held = self.brought(slots, made, width, op);
                    let Some(held) = held else {
                        return Err(refused(format!("{}: an instruction of its own", at(inst))));
                    };
                    made[d.0 as usize] = Some(held);
                    continue;
                }
                _ => {}
            }
            // The instruction of the program before, in its place. Only one a
            // recipe stands for may be gone.
            let is = |t: &Inst| match inst.dst {
                Some(d) => t.dst == Some(d),
                None => t.dst.is_none() && shape(&t.op) == shape(&inst.op),
            };
            let found = then[next..].iter().position(is);
            let found = found.ok_or_else(|| refused(format!("{}: not where it was", at(inst))))?;
            let gone = &then[next..next + found];
            if let Some(lost) = gone.iter().find(|t| !remade(t)) {
                return Err(refused(format!("{}: gone or out of order", at(lost))));
            }
            let then = &then[next + found];
            next += found + 1;
            if judge {
                let width = inst.dst.map_or(0, |d| after.info(d).width);
                let moved = inst
                    .dst
                    .and_then(|_| self.brought(slots, made, width, &inst.op));
                match (inst.dst, moved) {
                    (Some(d), Some(held)) => self
                        .holds(&held, d)
                        .map_err(|e| refused(format!("{}: {e}", at(inst))))?,
                    _ => {
                        if shape(&then.op) != shape(&inst.op) {
                            return Err(refused(format!("{}: was {:?}", at(inst), then.op)));
                        }
                        let (mut now, mut was) = (Vec::new(), Vec::new());
                        inst.op.visit_uses(|u| now.push(u));
                        then.op.visit_uses(|u| was.push(u));
                        for (&r, &x) in now.iter().zip(&was) {
                            self.same(made, r, x)
                                .map_err(|e| refused(format!("{}: {e}", at(inst))))?;
                        }
                    }
                }
            }
            if let Some(d) = inst.dst {
                made[d.0 as usize] = Some(self.named(d));
            }
        }
        if let Some(lost) = then[next..].iter().find(|t| !remade(t)) {
            return Err(refused(format!("{}: gone", at(lost))));
        }

        if judge {
            let through = |t: BlockId| match after.blocks[t.0].term {
                Term::Branch(to) if t.0 >= before.blocks.len() => to,
                _ => t,
            };
            let Some(was) = was else {
                return match blk.term {
                    Term::Branch(_) if blk.phis.is_empty() => Ok(()),
                    _ => Err(refused(format!(
                        "bb{b}: a block of its own that is no edge"
                    ))),
                };
            };
            let ways = |t: &Term, f: &dyn Fn(BlockId) -> BlockId| -> Vec<BlockId> {
                t.succs().into_iter().map(f).collect()
            };
            let alike = core::mem::discriminant(&blk.term) == core::mem::discriminant(&was.term)
                && ways(&blk.term, &through) == ways(&was.term, &|t| t);
            if !alike {
                return Err(refused(format!(
                    "bb{b}: ends {:?}, was {:?}",
                    blk.term, was.term
                )));
            }
            if let (Term::TailJump { outputs: a, .. }, Term::TailJump { outputs: z, .. }) =
                (&blk.term, &was.term)
                && !a.iter().map(|o| o.0).eq(z.iter().map(|o| o.0))
            {
                return Err(refused(format!(
                    "bb{b}: ends {:?}, was {:?}",
                    blk.term, was.term
                )));
            }
            let (mut now, mut then) = (Vec::new(), Vec::new());
            blk.term.visit_uses(|u| now.push(u));
            was.term.visit_uses(|u| then.push(u));
            for (&r, &x) in now.iter().zip(&then) {
                self.same(made, r, x)
                    .map_err(|e| refused(format!("bb{b}: {:?}: {e}", blk.term)))?;
            }
        }
        Ok(())
    }

    fn named(&self, v: Val) -> Vec<Cell> {
        self.was[v.0 as usize].iter().map(|&a| vec![a]).collect()
    }

    fn brought(
        &mut self,
        slots: &Slots,
        made: &[Option<Vec<Cell>>],
        width: u8,
        op: &Op,
    ) -> Option<Vec<Cell>> {
        match *op {
            Op::RowLoad {
                row,
                lane: Lane::Imm(l),
            } if self.is_slot_row(row) => Some(vec![slots.rows.get((row, l))]),
            Op::ScratchLoad {
                voff,
                offset,
                width,
                part,
            } if self.is_slot_byte(voff, offset, part) => {
                let cell = |k: u8| slots.scratch.get(offset + 4 * i32::from(k));
                Some((0..width).map(cell).collect())
            }
            _ => self.moves(made, width, op),
        }
    }

    fn moves(&mut self, made: &[Option<Vec<Cell>>], width: u8, op: &Op) -> Option<Vec<Cell>> {
        let first = |v: Val| -> Option<Vec<Atom>> {
            let cells = made[v.0 as usize].as_ref()?;
            cells.iter().map(|c| c.first().copied()).collect()
        };
        match *op {
            Op::Extract(whole, k) if width == 1 => Some(vec![
                made[whole.0 as usize]
                    .as_ref()?
                    .get(usize::from(k))?
                    .clone(),
            ]),
            Op::Combine(ref parts) => {
                let mut all = Vec::new();
                for &p in parts {
                    all.extend(made[p.0 as usize].clone()?);
                }
                (all.len() == usize::from(width)).then_some(all)
            }
            _ => {
                let held = self.atoms.moved(width, op, first)?;
                Some(held.into_iter().map(|a| vec![a]).collect())
            }
        }
    }

    fn holds(&self, held: &[Cell], d: Val) -> Result<(), alloc::string::String> {
        let want = &self.was[d.0 as usize];
        if held.len() != want.len() {
            return Err(format!(
                "{d:?} is {} dwords, was {}",
                held.len(),
                want.len()
            ));
        }
        for (k, (cell, &w)) in held.iter().zip(want).enumerate() {
            if w == UNDEF || has(cell, w) {
                continue;
            }
            return Err(if cell.is_empty() {
                format!("dword {k} of {d:?} is read from a slot not written on every way to here")
            } else {
                format!("dword {k} of {d:?} is another value's")
            });
        }
        Ok(())
    }

    fn same(
        &self,
        made: &[Option<Vec<Cell>>],
        r: Val,
        x: Val,
    ) -> Result<(), alloc::string::String> {
        let held = made[r.0 as usize].as_ref();
        let held = held.ok_or_else(|| format!("{r:?} is read and nothing made it"))?;
        self.holds(held, x)
    }
}

fn shape(op: &Op) -> Op {
    let mut shape = op.clone();
    shape.map_uses(|u| *u = Val(u32::MAX));
    shape
}

fn remade(inst: &Inst) -> bool {
    let pure = matches!(
        inst.op,
        Op::Const(_)
            | Op::Undef
            | Op::Extract(..)
            | Op::SLoad {
                coherent: false,
                ..
            }
            | Op::LdsParamLoad { .. }
            | Op::LdsParamRaw { .. }
    );
    pure && inst.dst.is_some()
}

/// `after` is `before` with values moved through slots and recipes, and
/// nothing else changed.
pub(crate) fn check(before: &Function, after: &Function) -> Result<(), CompileError> {
    let old = before.values.len();
    let mut defs: Vec<Option<&Op>> = vec![None; old];
    for inst in before.blocks.iter().flat_map(|b| &b.insts) {
        if let Some(d) = inst.dst {
            defs[d.0 as usize] = Some(&inst.op);
        }
    }
    let mut atoms = Atoms::new();
    // Operands are made before their users on every path, but not in every
    // block order: go round until every value is named.
    let mut was: Vec<Option<Vec<Atom>>> = vec![None; old];
    let mut left = old;
    while left > 0 {
        let start = left;
        for v in 0..old {
            if was[v].is_some() {
                continue;
            }
            let width = before.values[v].width;
            let own = |atoms: &mut Atoms| -> Vec<Atom> {
                (0..width)
                    .map(|k| atoms.id(Node::Val(v as u32, k)))
                    .collect()
            };
            let named = match defs[v] {
                Some(op) => {
                    let mut waits = false;
                    op.visit_uses(|u| waits |= was[u.0 as usize].is_none());
                    let moves = matches!(*op, Op::Extract(..) | Op::Combine(_) | Op::SLoad { .. });
                    if waits && moves {
                        continue;
                    }
                    let of = |u: Val| was[u.0 as usize].clone();
                    atoms
                        .moved(width, op, of)
                        .unwrap_or_else(|| own(&mut atoms))
                }
                None => own(&mut atoms),
            };
            was[v] = Some(named);
            left -= 1;
        }
        if left == start {
            return Err(refused("the program before reads a value round a cycle"));
        }
    }
    let (_, preds) = dom::edges(after);
    let mut check = Check {
        before,
        after,
        atoms,
        was: was.into_iter().flatten().collect(),
        preds,
    };
    let blocks = after.blocks.len();
    if blocks < before.blocks.len() {
        return Err(refused("a block is gone"));
    }
    let mut out: Vec<Option<Slots>> = vec![None; blocks];
    let mut made: Vec<Option<Vec<Cell>>> = vec![None; after.values.len()];
    for round in 0.. {
        let mut settled = true;
        for b in 0..blocks {
            let mut slots = check.entry(b, &out);
            check.run(b, &mut slots, &mut made, false)?;
            settled &= out[b].as_ref() == Some(&slots);
            out[b] = Some(slots);
        }
        if settled {
            break;
        }
        if round > 4 * blocks + 8 {
            return Err(refused("what the slots hold does not settle"));
        }
    }
    for b in 0..blocks {
        let mut slots = check.entry(b, &out);
        check.run(b, &mut slots, &mut made, true)?;
    }
    Ok(())
}
