//! Structured control flow of one spir-v function, as a tree.
//!
//! spir-v's structured rules let every branch be named by what it does to
//! the constructs around it: fall to the construct's own continuation, break
//! out of a loop or switch, continue a loop, or take the loop's back edge.
//! The tree holds exactly that, so lowering never rediscovers it from labels.

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::vec::Vec;
use alloc::{format, vec};

use crate::record::CompileError;
use crate::spirv::{SpvFunc, SpvInst};
use crate::spirv_defs as spv;

#[derive(Debug)]
pub struct Body {
    pub items: Vec<Item>,
    pub end: End,
}

impl Body {
    /// No lane runs a body that only goes on to be unreachable.
    pub fn dead(&self) -> bool {
        matches!(self.end, End::Unreachable)
            && self.items.iter().all(|i| matches!(i, Item::Block(_)))
    }

    fn falls(&self) -> bool {
        let to_next = |m: &Merge| *m == Merge::To(Target::Fall);
        matches!(
            self.end,
            End::Jump {
                to: Target::Fall,
                ..
            }
        ) || self.items.iter().any(|item| match item {
            Item::Block(_) => false,
            Item::If(i) => to_next(&i.merge) || i.then.falls() || i.els.falls(),
            Item::Loop(l) => {
                to_next(&l.merge) || l.body.falls() || l.cont.as_ref().is_some_and(Body::falls)
            }
            Item::Switch(s) => to_next(&s.merge),
            Item::CondJump { to, .. } => *to == Target::Fall,
        })
    }

    fn untaken() -> Self {
        Body {
            items: Vec::new(),
            end: End::Unreachable,
        }
    }
}

#[derive(Debug)]
pub enum Item {
    Block(u32),
    If(Box<If>),
    Loop(Box<Loop>),
    Switch(Box<Switch>),
    /// A conditional branch without a selection: lanes whose `cond` equals
    /// `when` take `to`, the others go on with the rest of the body.
    CondJump {
        from: u32,
        cond: u32,
        when: bool,
        to: Target,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merge {
    Own(u32),
    /// The enclosing body's own continuation: the body ends with this construct.
    Flow,
    /// A jump target of an enclosing construct: the body ends with this construct.
    To(Target),
}

#[derive(Debug)]
pub struct If {
    pub from: u32,
    pub cond: u32,
    pub then: Body,
    pub els: Body,
    pub merge: Merge,
}

#[derive(Debug)]
pub struct Loop {
    pub id: usize,
    /// The block outside the loop that branches to the header, if there is one.
    pub pre: Option<u32>,
    pub header: u32,
    /// The continue target, when it is not the header itself.
    pub cont_label: Option<u32>,
    pub body: Body,
    pub cont: Option<Body>,
    pub merge: Merge,
}

#[derive(Debug)]
pub struct Case {
    pub label: u32,
    pub lits: Vec<u32>,
    pub default: bool,
    pub body: Body,
}

#[derive(Debug)]
pub struct Switch {
    pub id: usize,
    pub from: u32,
    pub sel: u32,
    pub cases: Vec<Case>,
    /// Literals whose target is the merge itself, and whether default is.
    pub merge_lits: Vec<u32>,
    pub merge_default: bool,
    pub merge: Merge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Break(usize),
    Continue(usize),
    Back(usize),
    Fall,
    /// The enclosing body's own continuation, taken early.
    Flow,
}

#[derive(Debug)]
pub enum End {
    Flow {
        from: u32,
    },
    Jump {
        from: u32,
        to: Target,
    },
    Return {
        from: u32,
    },
    Kill {
        from: u32,
    },
    Unreachable,
    /// The last item is a construct whose merge is not its own.
    Joined,
}

#[derive(Clone, Copy)]
struct LoopScope {
    id: usize,
    header: u32,
    cont: u32,
    merge: u32,
}

#[derive(Clone, Copy, Default)]
struct Scope {
    flow: Option<u32>,
    lp: Option<LoopScope>,
    sw: Option<(usize, u32)>,
    fall: Option<u32>,
}

enum Dest {
    Flow,
    Jump(Target),
    Chain,
}

pub(crate) const NESTING: usize = 256;

struct Builder<'a> {
    f: &'a SpvFunc,
    idx: Vec<Option<usize>>,
    seen: Vec<bool>,
    reached: Vec<bool>,
    /// Merge labels of every enclosing construct: a branch to one that is
    /// not a named jump leaves the structure.
    merges: Vec<u32>,
    next_id: usize,
    sel_bits: &'a dyn Fn(u32) -> Option<u32>,
    known: &'a dyn Fn(u32) -> Option<u32>,
}

/// Build the tree of `f`. `sel_bits` gives the bit width of an integer id,
/// needed to read `OpSwitch` literals, and `known` a condition the module
/// fixes, whose other side is then left out. Loops and switches are numbered
/// from `next_id`, which is left past the last, so the trees of a module's
/// functions share no number.
pub fn build(
    f: &SpvFunc,
    id_count: usize,
    sel_bits: &dyn Fn(u32) -> Option<u32>,
    known: &dyn Fn(u32) -> Option<u32>,
    next_id: &mut usize,
) -> Result<Body, CompileError> {
    let first = f
        .blocks
        .first()
        .ok_or_else(|| CompileError::new("function has no blocks"))?
        .label;
    let mut idx = vec![None; id_count];
    for (i, b) in f.blocks.iter().enumerate() {
        if let Some(slot) = idx.get_mut(b.label as usize) {
            *slot = Some(i);
        }
    }
    let mut b = Builder {
        f,
        idx,
        seen: vec![false; id_count],
        reached: vec![false; id_count],
        merges: Vec::new(),
        next_id: *next_id,
        sel_bits,
        known,
    };
    let body = b.region(first, None, Scope::default(), false)?;
    *next_id = b.next_id;
    Ok(body)
}

fn op(inst: &SpvInst, i: usize) -> Result<u32, CompileError> {
    inst.operands
        .get(i)
        .copied()
        .ok_or_else(|| CompileError::new(format!("opcode {}: missing operand {i}", inst.opcode)))
}

impl<'a> Builder<'a> {
    fn insts(&self, lbl: u32) -> Result<&'a [SpvInst], CompileError> {
        let i = self
            .idx
            .get(lbl as usize)
            .copied()
            .flatten()
            .ok_or_else(|| CompileError::new(format!("branch to unknown block %{lbl}")))?;
        let f: &'a SpvFunc = self.f;
        Ok(&f.blocks[i].insts)
    }

    fn classify(&self, t: u32, s: &Scope) -> Result<Dest, CompileError> {
        if s.flow == Some(t) {
            return Ok(Dest::Flow);
        }
        if let Some(l) = s.lp {
            if t == l.merge {
                return Ok(Dest::Jump(Target::Break(l.id)));
            }
            if t == l.header {
                return Ok(Dest::Jump(Target::Back(l.id)));
            }
            if t == l.cont {
                return Ok(Dest::Jump(Target::Continue(l.id)));
            }
        }
        if let Some((id, m)) = s.sw
            && t == m
        {
            return Ok(Dest::Jump(Target::Break(id)));
        }
        if s.fall == Some(t) {
            return Ok(Dest::Jump(Target::Fall));
        }
        if self.merges.contains(&t) {
            return Err(CompileError::new(format!(
                "unstructured branch to the merge %{t} of an enclosing construct"
            )));
        }
        Ok(Dest::Chain)
    }

    fn take(&mut self, t: u32, s: &Scope) -> Result<Dest, CompileError> {
        if let Some(reached) = self.reached.get_mut(t as usize) {
            *reached = true;
        }
        self.classify(t, s)
    }

    fn go(&mut self, t: u32, from: u32, s: Scope) -> Result<Body, CompileError> {
        let end = match self.take(t, &s)? {
            Dest::Flow => End::Flow { from },
            Dest::Jump(to) => End::Jump { from, to },
            Dest::Chain => return self.region(t, Some(from), s, false),
        };
        Ok(Body {
            items: Vec::new(),
            end,
        })
    }

    fn merge_of(&self, m: u32, s: &Scope) -> Result<(Merge, Scope), CompileError> {
        if self.merges.len() >= NESTING {
            return Err(CompileError::new(format!(
                "control flow nests deeper than {NESTING} constructs"
            )));
        }
        let mut inner = s.to_owned();
        let merge = match self.classify(m, s)? {
            Dest::Chain => {
                inner.flow = Some(m);
                Merge::Own(m)
            }
            Dest::Flow => Merge::Flow,
            Dest::Jump(t) => Merge::To(t),
        };
        Ok((merge, inner))
    }

    fn region(
        &mut self,
        start: u32,
        from: Option<u32>,
        s: Scope,
        is_header: bool,
    ) -> Result<Body, CompileError> {
        let mut items = Vec::new();
        let mut lbl = start;
        let mut prev = from;
        let mut header = is_header;
        loop {
            let insts = self.insts(lbl)?;
            let n = insts.len();
            let term = insts
                .last()
                .ok_or_else(|| CompileError::new(format!("block %{lbl} is empty")))?;
            let merge = n
                .checked_sub(2)
                .map(|i| &insts[i])
                .filter(|i| matches!(i.opcode, spv::OPSELECTIONMERGE | spv::OPLOOPMERGE));
            if !header && merge.is_some_and(|m| m.opcode == spv::OPLOOPMERGE) {
                let lp = self.lp(lbl, prev, &s)?;
                let next = self.after(lp.merge);
                items.push(Item::Loop(Box::new(lp)));
                match next {
                    Step::End(end) => return Ok(Body { items, end }),
                    Step::Next(m, from) => (lbl, prev) = (m, from),
                }
                continue;
            }
            if self.seen[lbl as usize] {
                return Err(CompileError::new(format!(
                    "block %{lbl} is reached twice: control flow is not structured"
                )));
            }
            self.seen[lbl as usize] = true;
            header = false;
            items.push(Item::Block(lbl));
            let sel = merge.filter(|m| m.opcode == spv::OPSELECTIONMERGE);
            let step = match term.opcode {
                spv::OPBRANCH => self.branch(lbl, op(term, 0)?, &s)?,
                spv::OPBRANCHCONDITIONAL => match sel {
                    Some(m) => self.select(lbl, term, op(m, 0)?, &s, &mut items)?,
                    None => self.cond_jump(lbl, term, &s, &mut items)?,
                },
                spv::OPSWITCH => {
                    let m = sel.ok_or_else(|| {
                        CompileError::new(format!("OpSwitch in %{lbl} without OpSelectionMerge"))
                    })?;
                    self.switch(lbl, term, op(m, 0)?, &s, &mut items)?
                }
                spv::OPRETURN | spv::OPRETURNVALUE => Step::End(End::Return { from: lbl }),
                spv::OPKILL | spv::OPTERMINATEINVOCATION => Step::End(End::Kill { from: lbl }),
                spv::OPUNREACHABLE => Step::End(End::Unreachable),
                other => {
                    return Err(CompileError::new(format!(
                        "block %{lbl} ends in unsupported opcode {other}"
                    )));
                }
            };
            match step {
                Step::End(end) => return Ok(Body { items, end }),
                Step::Next(t, p) => (lbl, prev) = (t, p),
            }
        }
    }

    fn branch(&mut self, lbl: u32, t: u32, s: &Scope) -> Result<Step, CompileError> {
        Ok(match self.take(t, s)? {
            Dest::Flow => Step::End(End::Flow { from: lbl }),
            Dest::Jump(to) => Step::End(End::Jump { from: lbl, to }),
            Dest::Chain => Step::Next(t, Some(lbl)),
        })
    }

    fn after(&self, merge: Merge) -> Step {
        match merge {
            Merge::Own(m) if !self.reached[m as usize] => Step::End(End::Unreachable),
            Merge::Own(m) => Step::Next(m, None),
            Merge::Flow | Merge::To(_) => Step::End(End::Joined),
        }
    }

    fn select(
        &mut self,
        lbl: u32,
        term: &SpvInst,
        m: u32,
        s: &Scope,
        items: &mut Vec<Item>,
    ) -> Result<Step, CompileError> {
        let cond = op(term, 0)?;
        let t = op(term, 1)?;
        let f = op(term, 2)?;
        let (merge, inner) = self.merge_of(m, s)?;
        self.merges.push(m);
        let mut arm = |to: u32, taken: bool| match (self.known)(cond) {
            Some(k) if (k != 0) != taken => Ok(Body::untaken()),
            _ => self.go(to, lbl, inner),
        };
        let then = arm(t, true)?;
        let els = arm(f, false)?;
        self.merges.pop();
        items.push(Item::If(Box::new(If {
            from: lbl,
            cond,
            then,
            els,
            merge,
        })));
        Ok(self.after(merge))
    }

    fn cond_jump(
        &mut self,
        lbl: u32,
        term: &SpvInst,
        s: &Scope,
        items: &mut Vec<Item>,
    ) -> Result<Step, CompileError> {
        let cond = op(term, 0)?;
        let t = op(term, 1)?;
        let f = op(term, 2)?;
        if t == f {
            return self.branch(lbl, t, s);
        }
        if let Some(k) = (self.known)(cond) {
            return self.branch(lbl, if k != 0 { t } else { f }, s);
        }
        let dest = |d: Dest| match d {
            Dest::Flow => Some(Target::Flow),
            Dest::Jump(x) => Some(x),
            Dest::Chain => None,
        };
        let (dt, df) = (dest(self.take(t, s)?), dest(self.take(f, s)?));
        struct CondJumpChoice {
            when: bool,
            to: Target,
            rest: u32,
        }
        let CondJumpChoice { when, to, rest } = match (dt, df) {
            (Some(x), _) => CondJumpChoice {
                when: true,
                to: x,
                rest: f,
            },
            (None, Some(y)) => CondJumpChoice {
                when: false,
                to: y,
                rest: t,
            },
            (None, None) => {
                return Err(CompileError::new(format!(
                    "conditional branch in %{lbl} to %{t} and %{f} without a merge"
                )));
            }
        };
        items.push(Item::CondJump {
            from: lbl,
            cond,
            when,
            to,
        });
        self.branch(lbl, rest, s)
    }

    fn lp(&mut self, header: u32, pre: Option<u32>, s: &Scope) -> Result<Loop, CompileError> {
        let insts = self.insts(header)?;
        let lm = &insts[insts.len() - 2];
        let (m, c) = (op(lm, 0)?, op(lm, 1)?);
        let (merge, _) = self.merge_of(m, s)?;
        let id = self.next_id;
        self.next_id += 1;
        let ls = LoopScope {
            id,
            header,
            cont: c,
            merge: m,
        };
        let cont_label = (c != header).then_some(c);
        let scope = Scope {
            flow: cont_label,
            lp: Some(ls),
            sw: None,
            fall: None,
        };
        self.merges.push(m);
        let body = self.region(header, pre, scope, true)?;
        let cont = match cont_label {
            Some(c) => Some(self.region(
                c,
                None,
                Scope {
                    flow: None,
                    ..scope
                },
                false,
            )?),
            None => None,
        };
        self.merges.pop();
        Ok(Loop {
            id,
            pre,
            header,
            cont_label,
            body,
            cont,
            merge,
        })
    }

    fn default_place(
        &self,
        default: u32,
        labels: &[u32],
        bounds: [u32; 2],
    ) -> Result<usize, CompileError> {
        let mut seen = vec![false; self.seen.len()];
        for &l in labels.iter().chain(&bounds).chain([&default]) {
            *self.mark(&mut seen, l)? = true;
        }
        if let Some(k) = self.runs_into(default, labels, &mut seen)? {
            return Ok(k);
        }
        for (k, &l) in labels.iter().enumerate() {
            if self.runs_into(l, &[default], &mut seen)?.is_some() {
                return Ok(k + 1);
            }
        }
        Ok(labels.len())
    }

    fn mark<'s>(&self, seen: &'s mut [bool], lbl: u32) -> Result<&'s mut bool, CompileError> {
        seen.get_mut(lbl as usize)
            .ok_or_else(|| CompileError::new(format!("branch to unknown block %{lbl}")))
    }

    fn runs_into(
        &self,
        start: u32,
        ends: &[u32],
        seen: &mut [bool],
    ) -> Result<Option<usize>, CompileError> {
        let targets = |b| -> Result<Vec<u32>, CompileError> {
            Ok(self
                .insts(b)?
                .last()
                .map_or_else(Vec::new, SpvInst::targets))
        };
        let mut work = targets(start)?;
        while let Some(b) = work.pop() {
            if let Some(k) = ends.iter().position(|&e| e == b) {
                return Ok(Some(k));
            }
            if !core::mem::replace(self.mark(seen, b)?, true) {
                work.extend(targets(b)?);
            }
        }
        Ok(None)
    }

    fn switch(
        &mut self,
        lbl: u32,
        term: &SpvInst,
        m: u32,
        s: &Scope,
        items: &mut Vec<Item>,
    ) -> Result<Step, CompileError> {
        let sel = op(term, 0)?;
        let Some(bits @ (8 | 16 | 32)) = (self.sel_bits)(sel) else {
            return Err(CompileError::new(format!(
                "OpSwitch in %{lbl} on a selector that is no integer of one word"
            )));
        };
        let (merge, mut inner) = self.merge_of(m, s)?;
        let id = self.next_id;
        self.next_id += 1;
        inner.sw = Some((id, m));
        struct PendingCase {
            label: u32,
            lits: Vec<u32>,
            default: bool,
        }
        let default = op(term, 1)?;
        let mut order: Vec<PendingCase> = Vec::new();
        for pair in term.operands[2..].chunks(2) {
            let [lit, target] = pair else {
                return Err(CompileError::new(format!(
                    "OpSwitch in %{lbl}: odd operand list"
                )));
            };
            match order.iter_mut().find(|c| c.label == *target) {
                Some(c) => c.lits.push(*lit),
                None => order.push(PendingCase {
                    label: *target,
                    lits: vec![*lit],
                    default: *target == default,
                }),
            }
        }
        let (mut merge_lits, mut merge_default) = (Vec::new(), default == m);
        order.retain(|c| {
            if c.label == m {
                merge_lits.extend(&c.lits);
            }
            c.label != m
        });
        if !merge_default && !order.iter().any(|c| c.default) {
            let labels: Vec<u32> = order.iter().map(|c| c.label).collect();
            let case = PendingCase {
                label: default,
                lits: Vec::new(),
                default: true,
            };
            order.insert(self.default_place(default, &labels, [lbl, m])?, case);
        }
        let known = (self.known)(sel);
        if let Some(v) = known {
            let mask = u32::MAX >> (32 - bits);
            let hit = |lits: &[u32]| lits.iter().any(|&l| l & mask == v & mask);
            let taken = (order.iter().position(|c| hit(&c.lits)))
                .or_else(|| (!hit(&merge_lits)).then(|| order.iter().position(|c| c.default))?);
            // Only the taken case is entered: the ones before it are never
            // reached, and the ones after it only while each falls into the
            // next.
            order.drain(..taken.unwrap_or(order.len()));
            for (k, case) in order.iter_mut().enumerate() {
                case.lits.clear();
                case.default = k == 0;
            }
            merge_lits.clear();
            merge_default = order.is_empty();
        }
        self.merges.push(m);
        let mut cases = Vec::with_capacity(order.len());
        for k in 0..order.len() {
            let PendingCase {
                label,
                ref lits,
                default,
            } = order[k];
            let scope = Scope {
                fall: order.get(k + 1).map(|c| c.label),
                ..inner
            };
            let body = self.region(label, Some(lbl), scope, false)?;
            let last = known.is_some() && !body.falls();
            cases.push(Case {
                label,
                lits: lits.clone(),
                default,
                body,
            });
            if last {
                break;
            }
        }
        self.merges.pop();
        if merge_default || !merge_lits.is_empty() {
            self.reached[m as usize] = true;
        }
        items.push(Item::Switch(Box::new(Switch {
            id,
            from: lbl,
            sel,
            cases,
            merge_lits,
            merge_default,
            merge,
        })));
        Ok(self.after(merge))
    }
}

enum Step {
    End(End),
    Next(u32, Option<u32>),
}
