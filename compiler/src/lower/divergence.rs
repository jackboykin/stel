//! Which spir-v values differ between the lanes of a wave.
//!
//! A value is divergent if a lane-varying input reaches it through its
//! operands, or if it is decided by where lanes have been: a phi at a join
//! that lanes reach along different paths, a variable stored where only some
//! lanes are, or a value used after a loop that lanes leave at different
//! iterations. The analysis runs to a fixed point over the structured tree,
//! because conditions decide joins and joins decide conditions.

use std::collections::{HashMap, HashSet};

use crate::spirv::{SpvFunc, SpvModule};
use crate::spirv_defs as spv;
use crate::structure::{Body, End, Item, Merge, Target};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Key {
    Label(u32),
    Latch(usize),
    Exit,
}

/// A join and the depth of the frame that owns it: arrivals through any
/// divergent selection above that depth reach it from different lanes.
type Join = (Key, usize);

#[derive(Clone, Copy)]
enum Frame {
    Sel(bool),
    Loop(usize),
}

#[derive(Clone, Copy)]
struct LoopJoins {
    exit: Join,
    cont: Join,
    latch: Join,
}

pub(super) struct Divergence {
    pub ids: HashSet<u32>,
    pub split_exit: HashSet<usize>,
    pub live_out: HashMap<usize, Vec<u32>>,
}

struct Walk<'a> {
    spv: &'a SpvModule,
    blocks: HashMap<u32, usize>,
    f: &'a SpvFunc,
    ptr_root: HashMap<u32, u32>,
    def_loops: HashMap<u32, Vec<usize>>,
    label_loops: HashMap<u32, Vec<usize>>,
    frames: Vec<Frame>,
    loops: HashMap<usize, LoopJoins>,
    construct_exit: HashMap<usize, Join>,
    joins: HashSet<Key>,
    ids: HashSet<u32>,
    changed: bool,
}

pub(super) fn analyze(spv: &SpvModule, f: &SpvFunc, tree: &Body) -> Divergence {
    let mut w = Walk {
        spv,
        blocks: f
            .blocks
            .iter()
            .enumerate()
            .map(|(i, b)| (b.label, i))
            .collect(),
        f,
        ptr_root: pointer_roots(f),
        def_loops: HashMap::new(),
        label_loops: HashMap::new(),
        frames: Vec::new(),
        loops: HashMap::new(),
        construct_exit: HashMap::new(),
        joins: HashSet::new(),
        ids: seed(spv),
        changed: true,
    };
    let mut stack = Vec::new();
    membership(tree, &mut stack, &mut w.label_loops);
    for b in &f.blocks {
        let ls = w.label_loops.get(&b.label).cloned().unwrap_or_default();
        for inst in &b.insts {
            if let Some(r) = inst.result {
                w.def_loops.insert(r, ls.clone());
            }
        }
    }
    while w.changed {
        w.changed = false;
        w.body(tree, (Key::Exit, 0), None);
    }
    let split_exit = w
        .loops
        .iter()
        .filter(|(_, j)| w.joins.contains(&j.exit.0))
        .map(|(&id, _)| id)
        .collect();
    let live_out = w.live_out();
    Divergence {
        ids: w.ids,
        split_exit,
        live_out,
    }
}

fn seed(spv: &SpvModule) -> HashSet<u32> {
    let mut ids = HashSet::new();
    for g in spv.globals.iter().flatten() {
        let gid = g.id;
        let bi = spv.decoration(gid).and_then(|d| d.builtin);
        let uniform_input = matches!(
            bi,
            Some(
                spv::BUILTIN_WORKGROUPID | spv::BUILTIN_NUMWORKGROUPS | spv::BUILTIN_WORKGROUPSIZE
            )
        );
        if (g.storage == spv::STORAGE_INPUT && !uniform_input)
            || g.storage == spv::STORAGE_WORKGROUP
        {
            ids.insert(gid);
        }
    }
    ids
}

fn pointer_roots(f: &SpvFunc) -> HashMap<u32, u32> {
    let mut root = HashMap::new();
    for b in &f.blocks {
        for inst in &b.insts {
            if matches!(inst.opcode, spv::OPACCESSCHAIN | spv::OPINBOUNDSACCESSCHAIN)
                && let (Some(res), Some(&base)) = (inst.result, inst.operands.first())
            {
                let r = root.get(&base).copied().unwrap_or(base);
                root.insert(res, r);
            }
        }
    }
    root
}

fn membership(b: &Body, stack: &mut Vec<usize>, out: &mut HashMap<u32, Vec<usize>>) {
    for item in &b.items {
        match item {
            Item::Block(l) => {
                out.insert(*l, stack.clone());
            }
            Item::If(i) => {
                membership(&i.then, stack, out);
                membership(&i.els, stack, out);
            }
            Item::Switch(s) => s.cases.iter().for_each(|c| membership(&c.body, stack, out)),
            Item::Loop(lp) => {
                stack.push(lp.id);
                membership(&lp.body, stack, out);
                if let Some(c) = &lp.cont {
                    membership(c, stack, out);
                }
                stack.pop();
            }
            Item::CondJump { .. } => {}
        }
    }
}

impl Walk<'_> {
    fn div(&self, id: u32) -> bool {
        self.ids.contains(&id)
    }

    fn mark(&mut self, id: u32) {
        if self.ids.insert(id) {
            self.changed = true;
        }
    }

    fn loop_split(&self, id: usize) -> bool {
        self.loops.get(&id).is_some_and(|j| {
            [j.exit.0, j.cont.0, j.latch.0]
                .iter()
                .any(|k| self.joins.contains(k))
        })
    }

    fn split_context(&self) -> bool {
        self.frames.iter().any(|f| match *f {
            Frame::Sel(d) => d,
            Frame::Loop(id) => self.loop_split(id),
        })
    }

    fn arrive(&mut self, (key, depth): Join, divergent: bool) {
        let through = self.frames[depth.min(self.frames.len())..]
            .iter()
            .any(|f| matches!(f, Frame::Sel(true)));
        let exit_split = key == Key::Exit && self.split_context();
        if (divergent || through || exit_split) && self.joins.insert(key) {
            self.changed = true;
        }
    }

    fn merge_join(&self, m: Merge, flow: Join, fall: Option<Join>) -> Join {
        match m {
            Merge::Own(l) => (Key::Label(l), self.frames.len()),
            Merge::Flow => flow,
            Merge::To(t) => self.target(t, flow, fall),
        }
    }

    fn target(&self, t: Target, flow: Join, fall: Option<Join>) -> Join {
        let lj = |id: usize| self.loops.get(&id).copied();
        match t {
            Target::Break(id) => lj(id)
                .map(|j| j.exit)
                .or_else(|| self.construct_exit.get(&id).copied())
                .unwrap_or(flow),
            Target::Continue(id) => lj(id).map_or(flow, |j| j.cont),
            Target::Back(id) => lj(id).map_or(flow, |j| j.latch),
            Target::Fall => fall.unwrap_or(flow),
            Target::Flow => flow,
        }
    }

    fn body(&mut self, b: &Body, flow: Join, fall: Option<Join>) {
        let base = self.frames.len();
        for item in &b.items {
            match item {
                Item::Block(l) => self.block(*l),
                Item::If(i) => {
                    let join = self.merge_join(i.merge, flow, fall);
                    self.frames.push(Frame::Sel(self.div(i.cond)));
                    self.body(&i.then, join, fall);
                    self.body(&i.els, join, fall);
                    self.frames.pop();
                }
                Item::Loop(lp) => self.lp(lp, flow, fall),
                Item::Switch(s) => {
                    let join = self.merge_join(s.merge, flow, fall);
                    let d = self.div(s.sel);
                    self.construct_exit.insert(s.id, join);
                    self.frames.push(Frame::Sel(d));
                    let depth = self.frames.len() - 1;
                    for (k, c) in s.cases.iter().enumerate() {
                        let next = s.cases.get(k + 1).map(|n| (Key::Label(n.label), depth));
                        if d && self.joins.insert(Key::Label(c.label)) {
                            self.changed = true;
                        }
                        self.body(&c.body, join, next);
                    }
                    self.frames.pop();
                }
                Item::CondJump { cond, to, .. } => {
                    let d = self.div(*cond);
                    let j = self.target(*to, flow, fall);
                    self.arrive(j, d);
                    self.frames.push(Frame::Sel(d));
                }
            }
        }
        match b.end {
            End::Flow { .. } => self.arrive(flow, false),
            End::Jump { to, .. } => {
                let j = self.target(to, flow, fall);
                self.arrive(j, false);
            }
            End::Return { .. } => self.arrive((Key::Exit, 0), false),
            End::Kill { .. } | End::Unreachable | End::Joined => {}
        }
        self.frames.truncate(base);
    }

    fn lp(&mut self, lp: &crate::structure::Loop, flow: Join, fall: Option<Join>) {
        let exit = match lp.merge {
            Merge::Own(m) => (Key::Label(m), self.frames.len()),
            m => self.merge_join(m, flow, fall),
        };
        let depth = self.frames.len();
        let latch = (Key::Latch(lp.id), depth);
        let cont = lp.cont_label.map_or(latch, |c| (Key::Label(c), depth));
        self.loops.insert(lp.id, LoopJoins { exit, cont, latch });
        self.frames.push(Frame::Loop(lp.id));
        self.body(&lp.body, cont, None);
        if let Some(c) = &lp.cont {
            self.body(c, latch, None);
        }
        // Lanes held at the continue target or latch miss a break the others take.
        if (self.joins.contains(&cont.0) || self.joins.contains(&latch.0))
            && self.joins.insert(exit.0)
        {
            self.changed = true;
        }
        self.frames.pop();
    }

    /// `o` used in block `at` was last set in an iteration that differs per lane.
    fn temporal(&self, o: u32, at: u32) -> bool {
        let (Some(def), Some(here)) = (self.def_loops.get(&o), self.label_loops.get(&at)) else {
            return false;
        };
        def.iter()
            .any(|k| !here.contains(k) && self.split_exit_now(*k))
    }

    fn any_div<'b>(&self, mut ops: impl Iterator<Item = &'b u32>, at: u32) -> bool {
        ops.any(|o| self.div(*o) || self.temporal(*o, at))
    }

    fn split_exit_now(&self, id: usize) -> bool {
        self.loops
            .get(&id)
            .is_some_and(|j| self.joins.contains(&j.exit.0))
    }

    fn block(&mut self, l: u32) {
        let Some(&bi) = self.blocks.get(&l) else {
            return;
        };
        let split = self.split_context();
        let join_here = self.joins.contains(&Key::Label(l));
        for inst in &self.f.blocks[bi].insts {
            if let Some(res) = inst.result {
                let d = match inst.opcode {
                    spv::OPVARIABLE => false,
                    spv::OPIMAGEREAD => true,
                    spv::OPPHI => join_here || self.any_div(inst.operands.iter().step_by(2), l),
                    spv::OPLOAD => inst.operands.first().is_some_and(|&p| {
                        let root = self.ptr_root.get(&p).copied().unwrap_or(p);
                        let mem = self.spv.global(root).is_some_and(|g| {
                            matches!(
                                g.storage,
                                spv::STORAGE_STORAGEBUFFER
                                    | spv::STORAGE_UNIFORM
                                    | spv::STORAGE_WORKGROUP
                            )
                        });
                        mem || self.div(p) || self.div(root)
                    }),
                    _ => {
                        let mut any = false;
                        inst.visit_id_operands(|o| {
                            if self.div(o) || self.temporal(o, l) {
                                any = true;
                            }
                        });
                        any
                    }
                };
                if d {
                    self.mark(res);
                }
            } else if inst.opcode == spv::OPSTORE
                && let (Some(&p), Some(&v)) = (inst.operands.first(), inst.operands.get(1))
            {
                let root = self.ptr_root.get(&p).copied().unwrap_or(p);
                if split || self.div(v) || self.temporal(v, l) || self.div(p) {
                    self.mark(root);
                }
            }
        }
    }

    fn live_out(&self) -> HashMap<usize, Vec<u32>> {
        let mut out: HashMap<usize, Vec<u32>> = HashMap::new();
        let mut seen: HashSet<(usize, u32)> = HashSet::new();
        for b in &self.f.blocks {
            let here = self.label_loops.get(&b.label).cloned().unwrap_or_default();
            for inst in &b.insts {
                inst.visit_id_operands(|o| {
                    let Some(def) = self.def_loops.get(&o) else {
                        return;
                    };
                    for &k in def.iter().filter(|k| !here.contains(k)) {
                        if seen.insert((k, o)) {
                            out.entry(k).or_default().push(o);
                        }
                    }
                });
            }
        }
        out
    }
}
