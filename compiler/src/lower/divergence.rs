//! Which spir-v values differ between the lanes of a wave.
//!
//! A value is divergent if a lane-varying input reaches it through its
//! operands, or if it is decided by where lanes have been: a phi at a join
//! that lanes reach along different paths, a lane's own variable stored
//! where only some lanes are, or a value used after a loop that lanes leave
//! at different iterations. Memory the lanes share is no lane's own: what a
//! wave loads from it differs by lane only where the address does. The
//! analysis runs to a fixed point over the structured tree, because
//! conditions decide joins and joins decide conditions.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;

use crate::spirv::{SpvBlock, SpvFunc, SpvInst, SpvModule, SpvType};
use crate::spirv_defs as spv;
use crate::structure::{Body, End, Item, Merge, Target};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Key {
    Label(u32),
    Latch(usize),
    Exit(u32),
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
    pub ids: Vec<bool>,
    roots: Vec<Option<u32>>,
    shared: Vec<bool>,
    pub split_exit: BTreeSet<usize>,
    pub live_out: BTreeMap<usize, Vec<u32>>,
}

impl Divergence {
    pub(super) fn is_divergent(&self, id: u32) -> bool {
        self.ids.get(id as usize).copied().unwrap_or(false)
    }

    pub(super) fn reaches_shared(&self, p: u32) -> bool {
        let root = (self.roots.get(p as usize).copied().flatten()).unwrap_or(p);
        self.shared.get(root as usize).copied().unwrap_or(false)
    }
}

struct Walk<'a> {
    spv: &'a SpvModule,
    funcs: &'a [&'a SpvFunc],
    blocks: &'a [Option<&'a SpvBlock>],
    trees: &'a [Option<Rc<Body>>],
    ptr_root: Vec<Option<u32>>,
    shared: Vec<bool>,
    def_loops: Vec<Vec<usize>>,
    /// The loops around each block a tree places; no lane runs the others.
    label_loops: Vec<Option<Vec<usize>>>,
    frames: Vec<Frame>,
    loops: BTreeMap<usize, LoopJoins>,
    construct_exit: BTreeMap<usize, Join>,
    joins: BTreeSet<Key>,
    ids: Vec<bool>,
    changed: bool,
    exit: Join,
    ret: Option<u32>,
}

pub(super) fn analyze<'a>(
    spv: &'a SpvModule,
    funcs: &'a [&'a SpvFunc],
    blocks: &'a [Option<&'a SpvBlock>],
    trees: &'a [Option<Rc<Body>>],
) -> Divergence {
    let n = spv.id_count;
    let mut w = Walk {
        spv,
        funcs,
        blocks,
        trees,
        ptr_root: pointer_roots(n, funcs),
        shared: shared(spv, funcs),
        def_loops: vec![Vec::new(); n],
        label_loops: vec![None; n],
        frames: Vec::new(),
        loops: BTreeMap::new(),
        construct_exit: BTreeMap::new(),
        joins: BTreeSet::new(),
        ids: seed(spv),
        changed: true,
        exit: (Key::Exit(0), 0),
        ret: None,
    };
    let mut stack = Vec::new();
    for tree in trees.iter().flatten() {
        membership(tree, &mut stack, &mut w.label_loops);
    }
    for b in funcs.iter().flat_map(|f| &f.blocks) {
        let ls = (w.label_loops.get(b.label as usize).cloned().flatten()).unwrap_or_default();
        for inst in &b.insts {
            let Some(r) = inst.result else { continue };
            // An access chain is made in the loops its operands were made
            // in: one of what every iteration shares is the same pointer
            // whichever iteration a lane left at.
            let made_in = if matches!(inst.opcode, spv::OPACCESSCHAIN | spv::OPINBOUNDSACCESSCHAIN)
            {
                (inst.operands.iter())
                    .filter_map(|&o| w.def_loops.get(o as usize))
                    .max_by_key(|l| l.len())
                    .cloned()
                    .unwrap_or_default()
            } else {
                ls.clone()
            };
            if let Some(slot) = w.def_loops.get_mut(r as usize) {
                *slot = made_in;
            }
        }
    }
    let entry = funcs.first().map(|f| f.id);
    let tree = entry.and_then(|f| trees.get(f as usize)?.as_deref());
    if let (Some(entry), Some(tree)) = (entry, tree) {
        w.exit = (Key::Exit(entry), 0);
        while w.changed {
            w.changed = false;
            w.body(tree, w.exit, None);
        }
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
        roots: w.ptr_root,
        shared: w.shared,
        split_exit,
        live_out,
    }
}

fn shared(spv: &SpvModule, funcs: &[&SpvFunc]) -> Vec<bool> {
    let mut shared = vec![false; spv.id_count];
    for g in spv.globals.iter().flatten() {
        shared[g.id as usize] = matches!(
            g.storage,
            spv::STORAGE_STORAGEBUFFER | spv::STORAGE_UNIFORM | spv::STORAGE_WORKGROUP
        );
    }
    let is_phys = |ty: u32| {
        matches!(
            spv.ty(ty),
            Some(SpvType::Pointer {
                storage: spv::STORAGE_PHYSICALSTORAGEBUFFER,
                ..
            })
        )
    };
    for f in funcs {
        for p in &f.params {
            if is_phys(p.ty) {
                shared[p.id as usize] = true;
            }
        }
        for b in &f.blocks {
            for i in &b.insts {
                if let (Some(r), Some(ty)) = (i.result, i.ty)
                    && is_phys(ty)
                {
                    shared[r as usize] = true;
                }
            }
        }
    }
    shared
}

fn seed(spv: &SpvModule) -> Vec<bool> {
    let mut ids = vec![false; spv.id_count];
    for g in spv.globals.iter().flatten() {
        let gid = g.id;
        let bi = spv.decoration(gid).and_then(|d| d.builtin);
        let uniform_input = matches!(
            bi,
            Some(
                spv::BUILTIN_WORKGROUPID
                    | spv::BUILTIN_NUMWORKGROUPS
                    | spv::BUILTIN_WORKGROUPSIZE
                    | spv::BUILTIN_SUBGROUPSIZE
                    | spv::BUILTIN_NUMSUBGROUPS
                    | spv::BUILTIN_SUBGROUPID
                    | spv::BUILTIN_BASEVERTEX
                    | spv::BUILTIN_BASEINSTANCE
                    | spv::BUILTIN_DRAWINDEX
            )
        );
        if g.storage == spv::STORAGE_INPUT && !uniform_input {
            ids[gid as usize] = true;
        }
    }
    ids
}

fn pointer_roots(id_count: usize, funcs: &[&SpvFunc]) -> Vec<Option<u32>> {
    let mut root = vec![None; id_count];
    for inst in super::insts(funcs) {
        if matches!(
            inst.opcode,
            spv::OPACCESSCHAIN
                | spv::OPINBOUNDSACCESSCHAIN
                | spv::OPPTRACCESSCHAIN
                | spv::OPINBOUNDSPTRACCESSCHAIN
        ) && let (Some(res), Some(&base)) = (inst.result, inst.operands.first())
        {
            let r = root.get(base as usize).copied().flatten().unwrap_or(base);
            if let Some(slot) = root.get_mut(res as usize) {
                *slot = Some(r);
            }
        }
    }
    root
}

fn membership(b: &Body, stack: &mut Vec<usize>, out: &mut [Option<Vec<usize>>]) {
    for item in &b.items {
        match item {
            Item::Block(l) => {
                if let Some(slot) = out.get_mut(*l as usize) {
                    *slot = Some(stack.clone());
                }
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
        self.ids.get(id as usize).copied().unwrap_or(false)
    }

    fn mark(&mut self, id: u32) {
        if let Some(slot) = self.ids.get_mut(id as usize)
            && !*slot
        {
            *slot = true;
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

    fn root(&self, p: u32) -> u32 {
        (self.ptr_root.get(p as usize).copied().flatten()).unwrap_or(p)
    }

    fn split_from(&self, depth: usize) -> bool {
        self.frames[depth.min(self.frames.len())..]
            .iter()
            .any(|f| match *f {
                Frame::Sel(d) => d,
                Frame::Loop(id) => self.loop_split(id),
            })
    }

    fn split_context(&self) -> bool {
        self.split_from(0)
    }

    fn arrive(&mut self, (key, depth): Join, divergent: bool) {
        let through = self.frames[depth.min(self.frames.len())..]
            .iter()
            .any(|f| matches!(f, Frame::Sel(true)));
        let exit_split = matches!(key, Key::Exit(_)) && self.split_from(depth);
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
            End::Return { from } => {
                self.returned(from);
                self.arrive(self.exit, false);
            }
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
        let (Some(def), Some(Some(here))) = (
            self.def_loops.get(o as usize),
            self.label_loops.get(at as usize),
        ) else {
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

    fn call(&mut self, inst: &SpvInst, at: u32) {
        let (trees, spv) = (self.trees, self.spv);
        let Some((f, args)) =
            (inst.operands.split_first()).and_then(|(&f, args)| Some((spv.function(f)?, args)))
        else {
            return;
        };
        let Some(tree) = trees.get(f.id as usize).and_then(|t| t.as_deref()) else {
            return;
        };
        for (p, &a) in f.params.iter().zip(args) {
            let root = self.root(a);
            if self.div(a) || self.temporal(a, at) || self.div(root) {
                self.mark(p.id);
            }
            if self.shared[root as usize] && !self.shared[p.id as usize] {
                self.shared[p.id as usize] = true;
                self.changed = true;
            }
        }
        let outer = (self.exit, self.ret);
        (self.exit, self.ret) = ((Key::Exit(f.id), self.frames.len()), inst.result);
        self.body(tree, self.exit, None);
        (self.exit, self.ret) = outer;
        for (p, &a) in f.params.iter().zip(args) {
            let root = self.root(a);
            if self.div(p.id)
                && !self.shared[root as usize]
                && matches!(spv.ty(p.ty), Some(SpvType::Pointer { .. }))
            {
                self.mark(root);
            }
        }
    }

    fn returned(&mut self, from: u32) {
        let blocks = self.blocks;
        let end = (blocks.get(from as usize).copied().flatten())
            .and_then(|b| b.insts.last())
            .filter(|end| end.opcode == spv::OPRETURNVALUE);
        if let (Some(res), Some(&v)) = (self.ret, end.and_then(|end| end.operands.first()))
            && (self.split_from(self.exit.1) || self.div(v) || self.temporal(v, from))
        {
            self.mark(res);
        }
    }

    fn block(&mut self, l: u32) {
        let blocks = self.blocks;
        let Some(b) = blocks.get(l as usize).copied().flatten() else {
            return;
        };
        let split = self.split_context();
        let join_here = self.joins.contains(&Key::Label(l));
        for inst in &b.insts {
            if inst.opcode == spv::OPFUNCTIONCALL {
                self.call(inst, l);
            } else if let Some(res) = inst.result {
                let d = match inst.opcode {
                    spv::OPVARIABLE => false,
                    spv::OPGROUPNONUNIFORMELECT
                    | spv::OPGROUPNONUNIFORMSHUFFLE
                    | spv::OPGROUPNONUNIFORMSHUFFLEXOR
                    | spv::OPGROUPNONUNIFORMSHUFFLEUP
                    | spv::OPGROUPNONUNIFORMSHUFFLEDOWN
                    | spv::OPGROUPNONUNIFORMINVERSEBALLOT
                    | spv::OPISHELPERINVOCATIONEXT
                    | spv::OPIMAGEREAD
                    | spv::OPATOMICEXCHANGE
                    | spv::OPATOMICCOMPAREEXCHANGE
                    | spv::OPATOMICIINCREMENT
                    | spv::OPATOMICIDECREMENT
                    | spv::OPATOMICIADD
                    | spv::OPATOMICISUB
                    | spv::OPATOMICSMIN
                    | spv::OPATOMICUMIN
                    | spv::OPATOMICSMAX
                    | spv::OPATOMICUMAX
                    | spv::OPATOMICAND
                    | spv::OPATOMICOR
                    | spv::OPATOMICXOR => true,
                    spv::OPCOOPERATIVEMATRIXLOADKHR | spv::OPCOOPERATIVEMATRIXMULADDKHR => true,
                    op if (super::subgroup::fold(op).is_some()
                        || op == spv::OPGROUPNONUNIFORMBALLOTBITCOUNT)
                        && inst.operands.get(1) != Some(&spv::GROUP_OP_REDUCE) =>
                    {
                        true
                    }
                    op if super::subgroup::fold(op).is_some() => false,
                    spv::OPGROUPNONUNIFORMALL
                    | spv::OPGROUPNONUNIFORMANY
                    | spv::OPGROUPNONUNIFORMALLEQUAL
                    | spv::OPGROUPNONUNIFORMBALLOT
                    | spv::OPGROUPNONUNIFORMBROADCAST
                    | spv::OPGROUPNONUNIFORMBROADCASTFIRST => false,
                    spv::OPPHI => join_here || self.any_div(inst.operands.iter().step_by(2), l),
                    spv::OPLOAD | spv::OPATOMICLOAD => inst.operands.first().is_some_and(|&p| {
                        let root = self.root(p);
                        self.div(p) || self.div(root)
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
                let root = self.root(p);
                if !self.shared[root as usize]
                    && (split || self.div(v) || self.temporal(v, l) || self.div(p))
                {
                    self.mark(root);
                }
            }
        }
    }

    fn live_out(&self) -> BTreeMap<usize, Vec<u32>> {
        let mut out: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
        let mut seen: BTreeSet<(usize, u32)> = BTreeSet::new();
        let mut read = |o: u32, at: u32| {
            let (Some(def), Some(Some(here))) = (
                self.def_loops.get(o as usize),
                self.label_loops.get(at as usize),
            ) else {
                return;
            };
            for &k in def.iter().filter(|k| !here.contains(k)) {
                if seen.insert((k, o)) {
                    out.entry(k).or_default().push(o);
                }
            }
        };
        for b in self.funcs.iter().flat_map(|f| &f.blocks) {
            for inst in &b.insts {
                if inst.opcode == spv::OPPHI {
                    let ways = inst.operands.as_chunks::<2>().0;
                    ways.iter().for_each(|&[o, from]| read(o, from));
                } else {
                    inst.visit_id_operands(|o| read(o, b.label));
                }
            }
        }
        out
    }
}
