//! Random programs, drawn from a stream of numbers. Any stream is a valid
//! program and a shorter one a smaller program, so shrinking needs to know
//! nothing of SPIR-V. No program has undefined behaviour.

use std::collections::HashMap;

use super::{Case, Input};

const LANES: usize = 64;
const INPUTS: u64 = 4;
const WORDS: usize = 32;
const KEPT: usize = 4;
const SPREAD: u64 = 0x9e37_79b9_7f4a_7c15;

struct Choices<'a>(std::slice::Iter<'a, u32>);

impl Choices<'_> {
    fn of(&mut self, n: u32) -> u32 {
        self.0.next().map_or(0, |c| c % n)
    }
}

type Id = u32;
type Edge = (Id, Vec<Id>);

struct Loop {
    breaks: Vec<Edge>,
    continues: Vec<Edge>,
    to: [Id; 2],
}

const WIDTHS: [u32; 7] = [32, 32, 32, 32, 64, 16, 8];
const ARRAY: u32 = 8;

struct Writer<'a> {
    choices: Choices<'a>,
    phis: bool,
    globals: Vec<u32>,
    locals: Vec<u32>,
    code: Vec<u32>,
    made: HashMap<Vec<u32>, Id>,
    next: Id,
    block: Id,
    vars: Vec<Id>,
    loops: Vec<Loop>,
    held: Vec<(Id, u32)>,
    depth: u32,
    within: u32,
    lane: Id,
    names: Names,
}

#[derive(Default)]
struct Names {
    input: Id,
    output: Id,
    push: Id,
    array: Id,
    shared: Id,
    spec: Id,
    glsl: Id,
}

fn put(to: &mut Vec<u32>, op: u32, args: &[u32]) {
    to.push((args.len() as u32 + 1) << 16 | op);
    to.extend(args);
}

impl Writer<'_> {
    fn id(&mut self) -> Id {
        self.next += 1;
        self.next - 1
    }

    fn global(&mut self, op: u32, ty: &[Id], args: &[u32]) -> Id {
        let key = [&[op], ty, args].concat();
        if let Some(&id) = self.made.get(&key) {
            return id;
        }
        let id = self.id();
        put(&mut self.globals, op, &[ty, &[id], args].concat());
        self.made.insert(key, id);
        id
    }

    fn int(&mut self, bits: u32) -> Id {
        self.global(21, &[], &[bits, 0])
    }

    fn bool(&mut self) -> Id {
        self.global(20, &[], &[])
    }

    fn constant(&mut self, bits: u32, v: u64) -> Id {
        let ty = self.int(bits);
        let v = v & (u64::MAX >> (64 - bits));
        let words = [v as u32, (v >> 32) as u32];
        self.global(43, &[ty], &words[..bits.div_ceil(32) as usize])
    }

    fn make(&mut self, op: u32, ty: Id, args: &[u32]) -> Id {
        let id = self.id();
        put(&mut self.code, op, &[&[ty, id], args].concat());
        id
    }

    fn pointer(&mut self, class: u32, bits: u32, base: Id, path: &[Id]) -> Id {
        let to = self.int(bits);
        let ty = self.global(32, &[], &[class, to]);
        self.make(65, ty, &[&[base], path].concat())
    }

    fn get(&mut self, v: usize) -> Id {
        let ty = self.int(self.width(v));
        if self.phis {
            self.vars[v]
        } else {
            self.make(61, ty, &[self.vars[v]])
        }
    }

    fn set(&mut self, v: usize, to: Id) {
        if self.phis {
            self.vars[v] = to;
        } else {
            put(&mut self.code, 62, &[self.vars[v], to]);
        }
    }

    fn width(&self, v: usize) -> u32 {
        WIDTHS.get(v).copied().unwrap_or(32)
    }

    fn variable(&mut self, first: Id) {
        self.vars.push(first);
        if !self.phis {
            let ty = self.int(self.width(self.vars.len() - 1));
            let ty = self.global(32, &[], &[7, ty]);
            let id = self.id();
            put(&mut self.locals, 59, &[ty, id, 7]);
            self.vars.pop();
            self.vars.push(id);
            self.set(self.vars.len() - 1, first);
        }
    }

    fn branch(&mut self, to: Id) -> Edge {
        put(&mut self.code, 249, &[to]);
        (self.block, self.vars.clone())
    }

    fn open(&mut self, label: Id, edges: &[Edge]) -> bool {
        put(&mut self.code, 248, &[label]);
        self.block = label;
        let Some((_, first)) = edges.first() else {
            put(&mut self.code, 255, &[]);
            return false;
        };
        let live = edges.iter().map(|(_, vars)| vars.len()).min().unwrap_or(0);
        self.vars = first[..live].to_vec();
        for v in 0..live {
            if edges.iter().any(|(_, vars)| vars[v] != first[v]) {
                let ty = self.int(self.width(v));
                let from: Vec<u32> = edges.iter().flat_map(|(b, vars)| [vars[v], *b]).collect();
                self.vars[v] = self.make(245, ty, &from);
            }
        }
        true
    }

    fn resize(&mut self, value: Id, from: u32, to: u32) -> Id {
        let ty = self.int(to);
        if from == to {
            value
        } else {
            self.make(113, ty, &[value])
        }
    }

    fn operand(&mut self, bits: u32) -> Id {
        const TELLING: [u64; 12] = [
            0,
            1,
            2,
            3,
            7,
            16,
            31,
            0x55,
            0x7fff_ffff,
            0x8000_0000,
            u64::MAX,
            0x9e37_79b9_7f4a_7c15,
        ];
        match self.choices.of(14) {
            8 => self.resize(self.names.spec, 32, bits),
            0 => {
                let k = self.choices.of(2 * TELLING.len() as u32);
                let telling = TELLING.get(k as usize).copied();
                let any = |w: &mut Self| u64::from(w.choices.of(u32::MAX)).wrapping_mul(SPREAD);
                let value = telling.unwrap_or_else(|| any(self));
                self.constant(bits, value)
            }
            1 => {
                let word = self.choices.of(2);
                let (zero, word) = (self.constant(32, 0), self.constant(32, word.into()));
                let at = self.pointer(9, 32, self.names.push, &[zero, word]);
                let ty = self.int(32);
                let value = self.make(61, ty, &[at]);
                self.resize(value, 32, bits)
            }
            12.. if !self.held.is_empty() => {
                let newest = self.held.len() - 1;
                let k = self.choices.of(newest as u32 + 1) as usize;
                let (value, from) = self.held[newest - k];
                self.resize(value, from, bits)
            }
            9.. if self.within < 3 => {
                self.within += 1;
                let value = self.computed(bits);
                self.within -= 1;
                value
            }
            _ => {
                let last = self.vars.len() - 1;
                let v = last.min(self.choices.of(last as u32 + 4) as usize);
                let value = self.get(v);
                let from = self.width(v);
                let value = self.resize(value, from, bits);
                if from < 64 && bits == 64 && self.choices.of(2) == 1 {
                    let (ty, spread) = (self.int(64), self.constant(64, SPREAD));
                    return self.make(132, ty, &[value, spread]);
                }
                value
            }
        }
    }

    fn masked(&mut self, bits: u32, under: u32) -> Id {
        let (value, mask) = (
            self.operand(bits),
            self.constant(bits, u64::from(under) - 1),
        );
        let ty = self.int(bits);
        self.make(199, ty, &[value, mask])
    }

    fn split(&mut self) -> [Id; 2] {
        let word = self.int(32);
        let v = self.choices.of(self.vars.len() as u32) as usize;
        let value = self.get(v);
        let value = self.resize(value, self.width(v), 32);
        let (spread, by) = (self.constant(32, SPREAD), self.constant(32, 28));
        let value = self.make(132, word, &[value, spread]);
        let against = self.choices.of(16);
        [
            self.make(194, word, &[value, by]),
            self.constant(32, against.into()),
        ]
    }

    fn condition(&mut self) -> Id {
        let ty = self.bool();
        let bits = [32, 32, 64, 16, 8][self.choices.of(5) as usize];
        let op = 170 + self.choices.of(10);
        let sides = if self.choices.of(4) > 0 {
            self.split()
        } else {
            [self.operand(bits), self.operand(bits)]
        };
        let one = self.make(op, ty, &sides);
        match self.choices.of(6) {
            how @ 3.. => {
                let (x, y) = (self.operand(32), self.operand(32));
                let other = self.make(176, ty, &[x, y]);
                self.make([166, 167, 165][how as usize - 3], ty, &[one, other])
            }
            2 => self.make(168, ty, &[one]),
            _ => one,
        }
    }

    fn computed(&mut self, bits: u32) -> Id {
        let ty = self.int(bits);
        let x = self.operand(bits);
        match self.choices.of(22) {
            0 => x,
            20 | 21 => {
                let op = [128, 197, 198][self.choices.of(3) as usize];
                let y = self.operand(bits);
                let none = self.make(130, ty, &[y, y]);
                self.make(op, ty, &[x, none])
            }
            1..=6 => {
                let op = [128, 130, 132, 199, 197, 198][self.choices.of(6) as usize];
                let y = self.operand(bits);
                self.make(op, ty, &[x, y])
            }
            7 | 8 => {
                let (op, by) = (194 + self.choices.of(3), self.masked(bits, bits));
                self.make(op, ty, &[x, by])
            }
            9 | 10 => {
                let op = [134, 137, 135, 138, 139][self.choices.of(5) as usize];
                let (by, one) = (
                    self.masked(bits, 1 << (bits.min(32) - 1)),
                    self.constant(bits, 1),
                );
                let by = self.make(197, ty, &[by, one]);
                self.make(op, ty, &[x, by])
            }
            11 => {
                let (by, y) = (self.condition(), self.operand(bits));
                self.make(169, ty, &[by, x, y])
            }
            12 => {
                let op = [38, 39, 41, 42][self.choices.of(4) as usize];
                let y = self.operand(bits);
                self.make(12, ty, &[self.names.glsl, op, x, y])
            }
            13 => {
                let op = [200, 126][self.choices.of(2) as usize];
                self.make(op, ty, &[x])
            }
            14 => {
                let word = self.int(32);
                let x = self.resize(x, bits, 32);
                let (at, n) = (self.masked(32, 16), self.masked(32, 16));
                let made = match self.choices.of(5) {
                    0 => self.make(203, word, &[x, at, n]),
                    1 => self.make(202, word, &[x, at, n]),
                    2 => {
                        let y = self.operand(32);
                        self.make(201, word, &[x, y, at, n])
                    }
                    k => self.make(201 + k, word, &[x]),
                };
                self.resize(made, 32, bits)
            }
            15 | 16 => self.whole(x, bits),
            17 | 18 => self.vector(x, bits),
            _ => {
                let low = 8 << self.choices.of(3);
                if low >= bits {
                    return x;
                }
                let narrow = self.int(low);
                let made = self.make(113, narrow, &[x]);
                self.make(114, ty, &[made])
            }
        }
    }

    fn whole(&mut self, x: Id, bits: u32) -> Id {
        let size = [32, 64, 16][self.choices.of(3) as usize];
        let float = self.global(22, &[], &[size]);
        let (word, bool) = (self.int(32), self.bool());
        let x = self.resize(x, bits, 32);
        let low = self.constant(32, 31);
        let small = |w: &mut Self, x: Id| {
            let x = w.make(199, word, &[x, low]);
            let op = 111 + w.choices.of(2);
            w.make(op, float, &[x])
        };
        let x = small(self, x);
        let [y, z] = std::array::from_fn(|_| {
            let y = self.operand(32);
            small(self, y)
        });
        let product = self.make(133, float, &[x, y]);
        let made = match self.choices.of(7) {
            0 => self.make(129, float, &[product, z]),
            1 => self.make(131, float, &[product, z]),
            2 => self.make(131, float, &[z, product]),
            3 => self.make(12, float, &[self.names.glsl, 50, x, y, z]),
            4 => {
                let op = [37, 40][self.choices.of(2) as usize];
                self.make(12, float, &[self.names.glsl, op, product, z])
            }
            5 => {
                let op = 180 + 2 * self.choices.of(6);
                let by = self.make(op, bool, &[product, z]);
                self.make(169, float, &[by, x, product])
            }
            _ => {
                let less = self.make(131, float, &[x, z]);
                let op = [127, 12][self.choices.of(2) as usize];
                let args = [self.names.glsl, 4, less];
                self.make(op, float, if op == 12 { &args } else { &args[2..] })
            }
        };
        let signed = self.global(21, &[], &[32, 1]);
        let made = self.make(110, signed, &[made]);
        let made = self.make(124, word, &[made]);
        self.resize(made, 32, bits)
    }

    fn vector(&mut self, x: Id, bits: u32) -> Id {
        let (scalar, n) = (self.int(bits), 2 + self.choices.of(3));
        let ty = self.global(23, &[], &[scalar, n]);
        let mut parts = vec![x];
        parts.extend((1..n).map(|_| self.operand(bits)));
        let a = self.make(80, ty, &parts);
        parts.rotate_left(1);
        let b = self.make(80, ty, &parts);
        let op = [128, 130, 132, 199, 197, 198][self.choices.of(6) as usize];
        let made = self.make(op, ty, &[a, b]);
        let mut picks = vec![made, a];
        picks.extend((0..n).map(|_| self.choices.of(2 * n)));
        let made = self.make(79, ty, &picks);
        if self.choices.of(2) == 0 {
            let k = self.choices.of(n);
            return self.make(81, scalar, &[made, k]);
        }
        let k = self.masked(32, 2);
        self.make(77, scalar, &[made, k])
    }

    fn own(&mut self) -> Id {
        let word = self.int(32);
        let place = self.choices.of(3);
        if place == 0 {
            let at = self.masked(32, ARRAY);
            return self.pointer(7, 32, self.names.array, &[at]);
        }
        let within = self.masked(32, 4);
        let (zero, words) = (self.constant(32, 0), self.constant(32, WORDS as u64));
        let first = self.make(132, word, &[self.lane, words]);
        let at = self.make(128, word, &[first, within]);
        if place == 1 {
            return self.pointer(4, 32, self.names.shared, &[at]);
        }
        self.pointer(12, 32, self.names.output, &[zero, at])
    }

    fn block(&mut self) -> bool {
        let word = self.int(32);
        loop {
            let nested = self.depth < 4 && self.code.len() < 6000;
            match self.choices.of(12) {
                0 => return true,
                1..=4 => {
                    let v = self.choices.of(WIDTHS.len() as u32) as usize;
                    let value = self.computed(WIDTHS[v]);
                    self.held.push((value, WIDTHS[v]));
                    self.set(v, value);
                }
                5 => {
                    let to = self.own();
                    let value = self.operand(32);
                    put(&mut self.code, 62, &[to, value]);
                }
                6 => {
                    let v = self.choices.of(4) as usize;
                    let from = if self.choices.of(2) == 0 {
                        self.own()
                    } else {
                        let (zero, at) = (self.constant(32, 0), self.masked(32, LANES as u32));
                        self.pointer(12, 32, self.names.input, &[zero, at])
                    };
                    let value = self.make(61, word, &[from]);
                    self.set(v, value);
                }
                7 | 8 if nested => {
                    if !self.nested(Self::either) {
                        return false;
                    }
                }
                9 if nested => {
                    if !self.nested(Self::switch) {
                        return false;
                    }
                }
                10 if nested => {
                    if !self.nested(Self::repeat) {
                        return false;
                    }
                }
                11 if self.depth > 0 => {
                    let how = self.choices.of(3) as usize;
                    if how == 2 || self.loops.is_empty() {
                        self.finish();
                        return false;
                    }
                    let to = self.loops[self.loops.len() - 1].to[how];
                    let edge = self.branch(to);
                    let last = self.loops.len() - 1;
                    let l = &mut self.loops[last];
                    if how == 0 {
                        &mut l.breaks
                    } else {
                        &mut l.continues
                    }
                    .push(edge);
                    return false;
                }
                _ => {}
            }
        }
    }

    fn nested(&mut self, f: impl FnOnce(&mut Self) -> bool) -> bool {
        self.depth += 1;
        let on = f(self);
        self.depth -= 1;
        on
    }

    fn either(&mut self) -> bool {
        let by = self.condition();
        let [yes, no, after] = std::array::from_fn(|_| self.id());
        let from = (self.block, self.vars.clone());
        put(&mut self.code, 247, &[after, 0]);
        put(&mut self.code, 250, &[by, yes, no]);
        let (mut edges, mut ways) = (Vec::new(), Vec::new());
        let before = self.held.clone();
        for side in [yes, no] {
            self.held.clone_from(&before);
            self.open(side, std::slice::from_ref(&from));
            if self.block() {
                edges.push(self.branch(after));
                ways.push(std::mem::take(&mut self.held));
            }
        }
        self.held = if ways.len() == 1 {
            ways.remove(0)
        } else {
            before
        };
        self.open(after, &edges)
    }

    fn switch(&mut self) -> bool {
        let of = self.masked(32, 8);
        let n = 1 + self.choices.of(5) as usize;
        let default = if n == 1 {
            n
        } else {
            self.choices.of(n as u32 + 1) as usize
        };
        let labels: Vec<Id> = (0..n).map(|_| self.id()).collect();
        let after = self.id();
        let from = (self.block, self.vars.clone());
        put(&mut self.code, 247, &[after, 0]);
        let cases = (0..n)
            .filter(|&k| k != default)
            .flat_map(|k| [k as u32, labels[k]]);
        let otherwise = labels.get(default).copied().unwrap_or(after);
        let targets: Vec<u32> = [of, otherwise].into_iter().chain(cases).collect();
        put(&mut self.code, 251, &targets);
        let mut edges = if default == n {
            vec![from.clone()]
        } else {
            vec![]
        };
        let mut falls = None;
        let before = self.held.clone();
        for (k, &label) in labels.iter().enumerate() {
            let edges_in: Vec<Edge> = [Some(from.clone()), falls.take()]
                .into_iter()
                .flatten()
                .collect();
            self.open(label, &edges_in);
            self.held.clone_from(&before);
            if self.block() {
                if k + 1 < n && self.choices.of(2) == 1 {
                    falls = Some(self.branch(labels[k + 1]));
                } else {
                    edges.push(self.branch(after));
                }
            }
        }
        self.held = before;
        self.open(after, &edges)
    }

    fn repeat(&mut self) -> bool {
        let held = self.held.clone();
        let word = self.int(32);
        let trips = self.masked(32, 8);
        let last = self.choices.of(3) == 1;
        let [head, body, next, after] = std::array::from_fn(|_| self.id());
        let (zero, one) = (self.constant(32, 0), self.constant(32, 1));
        let counter = self.vars.len();
        self.variable(zero);
        let before = self.branch(head);
        let round: Vec<Id> = before.1.iter().map(|_| self.id()).collect();
        let edges = [
            before.clone(),
            (next, if self.phis { round.clone() } else { before.1 }),
        ];
        self.open(head, &edges);
        self.loops.push(Loop {
            breaks: Vec::new(),
            continues: Vec::new(),
            to: [after, next],
        });
        let bool = self.bool();
        let on = if last {
            None
        } else {
            let k = self.get(counter);
            Some(self.make(176, bool, &[k, trips]))
        };
        put(&mut self.code, 246, &[after, next, 0]);
        let top = (self.block, self.vars.clone());
        match on {
            Some(on) => put(&mut self.code, 250, &[on, body, after]),
            None => put(&mut self.code, 249, &[body]),
        }
        self.open(body, std::slice::from_ref(&top));
        let goes = self.block();
        let edge = goes.then(|| self.branch(next));
        let Some(mut l) = self.loops.pop() else {
            return false;
        };
        l.continues.extend(edge);
        l.breaks.extend((!last).then_some(top));
        put(&mut self.code, 248, &[next]);
        self.block = next;
        if l.continues.is_empty() {
            self.vars = edges[0].1.clone();
            self.variable_undefined(&round);
        } else {
            self.code.truncate(self.code.len() - 2);
            self.open(next, &l.continues);
            let k = self.get(counter);
            let k = self.make(128, word, &[k, one]);
            self.set(counter, k);
            if self.phis {
                for (v, &id) in round.iter().enumerate() {
                    let ty = self.int(self.width(v));
                    put(&mut self.code, 83, &[ty, id, self.vars[v]]);
                }
            }
        }
        if last && !l.continues.is_empty() {
            let k = self.get(counter);
            let on = self.make(176, bool, &[k, trips]);
            put(&mut self.code, 250, &[on, head, after]);
            let vars = if self.phis { round } else { self.vars.clone() };
            l.breaks.push((next, vars));
        } else {
            put(&mut self.code, 249, &[head]);
        }
        self.held = held;
        let on = self.open(after, &l.breaks);
        self.vars.truncate(counter);
        on
    }

    fn variable_undefined(&mut self, round: &[Id]) {
        if self.phis {
            for (v, &id) in round.iter().enumerate() {
                let ty = self.int(self.width(v));
                put(&mut self.code, 1, &[ty, id]);
            }
        }
    }

    fn finish(&mut self) {
        let word = self.int(32);
        let (zero, words) = (self.constant(32, 0), self.constant(32, WORDS as u64));
        let mut at = self.make(132, word, &[self.lane, words]);
        let four = self.constant(32, 4);
        at = self.make(128, word, &[at, four]);
        let one = self.constant(32, 1);
        let mut values = Vec::new();
        for (v, bits) in WIDTHS.into_iter().enumerate() {
            let value = self.get(v);
            if bits == 64 {
                let (ty, by) = (self.int(64), self.constant(64, 32));
                let high = self.make(194, ty, &[value, by]);
                values.push(self.resize(high, 64, 32));
            }
            values.push(self.resize(value, bits, 32));
        }
        let n = self.held.len().min(KEPT);
        for k in 0..n {
            let (value, bits) = self.held[k * self.held.len() / n];
            if bits == 64 {
                let (ty, by) = (self.int(64), self.constant(64, 32));
                let high = self.make(194, ty, &[value, by]);
                values.push(self.resize(high, 64, 32));
            }
            values.push(self.resize(value, bits, 32));
        }
        for value in values {
            let to = self.pointer(12, 32, self.names.output, &[zero, at]);
            put(&mut self.code, 62, &[to, value]);
            at = self.make(128, word, &[at, one]);
        }
        put(&mut self.code, 253, &[]);
    }
}

fn module(choices: &[u32], phis: bool) -> Vec<u32> {
    let mut w = Writer {
        choices: Choices(choices.iter()),
        phis,
        globals: Vec::new(),
        locals: Vec::new(),
        code: Vec::new(),
        made: HashMap::new(),
        next: 1,
        block: 0,
        vars: Vec::new(),
        loops: Vec::new(),
        held: Vec::new(),
        depth: 0,
        within: 0,
        lane: 0,
        names: Names::default(),
    };
    let word = w.int(32);
    let mut notes = Vec::new();
    let runtime = w.global(29, &[], &[word]);
    let three = w.constant(32, 2);
    let pushed = w.global(28, &[], &[word, three]);
    for array in [runtime, pushed] {
        put(&mut notes, 71, &[array, 6, 4]);
    }
    let mut block = |w: &mut Writer<'_>, class: u32, of: Id, binding: Option<u32>| {
        let id = w.id();
        put(&mut w.globals, 30, &[id, of]);
        let ty = w.global(32, &[], &[class, id]);
        let var = w.id();
        put(&mut w.globals, 59, &[ty, var, class]);
        put(&mut notes, 71, &[id, 2]);
        put(&mut notes, 72, &[id, 0, 35, 0]);
        if let Some(binding) = binding {
            put(&mut notes, 71, &[var, 34, 0]);
            put(&mut notes, 71, &[var, 33, binding]);
        }
        var
    };
    w.names.input = block(&mut w, 12, runtime, Some(0));
    w.names.output = block(&mut w, 12, runtime, Some(1));
    w.names.push = block(&mut w, 9, pushed, None);
    let vector = w.global(23, &[], &[word, 3]);
    let ty = w.global(32, &[], &[1, vector]);
    let id = w.id();
    put(&mut w.globals, 59, &[ty, id, 1]);
    put(&mut notes, 71, &[id, 11, 28]);
    w.names.glsl = w.id();
    let void = w.global(19, &[], &[]);
    let function = w.global(33, &[], &[void]);
    w.names.spec = w.id();
    put(&mut w.globals, 50, &[word, w.names.spec, 3]);
    put(&mut notes, 71, &[w.names.spec, 1, 0]);
    let n = w.constant(32, (LANES * WORDS) as u64);
    let shared = w.global(28, &[], &[word, n]);
    let shared = w.global(32, &[], &[4, shared]);
    w.names.shared = w.id();
    put(&mut w.globals, 59, &[shared, w.names.shared, 4]);
    let n = w.constant(32, ARRAY.into());
    let array = w.global(28, &[], &[word, n]);
    let array = w.global(32, &[], &[7, array]);
    w.names.array = w.id();
    put(&mut w.locals, 59, &[array, w.names.array, 7]);

    let [main, entry] = std::array::from_fn(|_| w.id());
    w.block = entry;
    let global = w.make(61, vector, &[id]);
    w.lane = w.make(81, word, &[global, 0]);
    let zero = w.constant(32, 0);
    let from = w.pointer(12, 32, w.names.input, &[zero, w.lane]);
    let x = w.make(61, word, &[from]);
    let words = w.constant(32, WORDS as u64);
    let own = w.make(132, word, &[w.lane, words]);
    for k in 0..4 {
        let k = w.constant(32, k);
        let at = w.make(128, word, &[own, k]);
        let to = w.pointer(4, 32, w.names.shared, &[at]);
        put(&mut w.code, 62, &[to, w.lane]);
    }
    let spread: Vec<Id> = (0..u64::from(ARRAY))
        .map(|k| w.constant(32, SPREAD.wrapping_mul(2 * k + 1)))
        .collect();
    for k in 0..ARRAY {
        let k_id = w.constant(32, k.into());
        let to = w.pointer(7, 32, w.names.array, &[k_id]);
        let x = w.make(132, word, &[x, spread[k as usize]]);
        put(&mut w.code, 62, &[to, x]);
    }
    for (v, bits) in WIDTHS.into_iter().enumerate() {
        let first = match v {
            0 => x,
            1 => w.lane,
            _ => {
                let wide = w.resize(x, 32, bits);
                let (ty, by) = (w.int(bits), SPREAD.rotate_left(8 * v as u32) | 1);
                let by = w.constant(bits, by);
                w.make(132, ty, &[wide, by])
            }
        };
        w.variable(first);
    }
    let mut on = w.block();
    while on && !w.choices.0.as_slice().is_empty() {
        on = w.block();
    }
    if on {
        w.finish();
    }

    let mut all = vec![0x0723_0203, 0x0001_0300, 0, w.next, 0];
    for capability in [1, 9, 10, 11, 22, 39] {
        put(&mut all, 17, &[capability]);
    }
    let name = |s: &[u8]| -> Vec<u32> {
        let mut bytes = s.to_vec();
        bytes.resize(s.len() / 4 * 4 + 4, 0);
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect()
    };
    put(
        &mut all,
        11,
        &[&[w.names.glsl], &name(b"GLSL.std.450")[..]].concat(),
    );
    put(&mut all, 14, &[0, 1]);
    put(
        &mut all,
        15,
        &[&[5, main], &name(b"main")[..], &[id]].concat(),
    );
    put(&mut all, 16, &[main, 17, LANES as u32, 1, 1]);
    all.extend(notes);
    all.extend(w.globals);
    put(&mut all, 54, &[void, main, 0, function]);
    put(&mut all, 248, &[entry]);
    all.extend(w.locals);
    all.extend(w.code);
    put(&mut all, 56, &[]);
    all
}

pub fn stream(seed: u64) -> Vec<u32> {
    drawn(seed, 40 + (seed as usize * 37) % 600)
}

pub fn case(stream: &[u32], phis: bool) -> Case {
    let bytes = |seed, n| drawn(seed, n).into_iter().flat_map(u32::to_le_bytes);
    let input = |k| Input {
        push: vec![drawn(k, 1)[0], 5 >> k],
        buffers: vec![
            bytes(0x5eed + k, LANES).collect(),
            bytes(0xbef0 + k, LANES * WORDS).collect(),
        ],
    };
    Case {
        spv: module(stream, phis),
        given: Some(0x8000_0013),
        groups: [1; 3],
        inputs: (0..INPUTS).map(input).collect(),
    }
}

fn drawn(seed: u64, n: usize) -> Vec<u32> {
    let mut s = seed;
    let mut next = || {
        s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (s ^ (s >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z >> 32) as u32
    };
    (0..n).map(|_| next()).collect()
}

pub fn shrunk(mut stream: Vec<u32>, fails: impl Fn(&[u32]) -> bool) -> Vec<u32> {
    loop {
        let before = stream.clone();
        let mut span = stream.len().next_power_of_two();
        while span > 0 {
            let mut at = 0;
            while at < stream.len() {
                let mut less = stream.clone();
                less.drain(at..stream.len().min(at + span));
                if fails(&less) {
                    stream = less
                } else {
                    at += span
                }
            }
            span /= 2;
        }
        for at in 0..stream.len() {
            for lower in [0, stream[at] % 5040, stream[at] % 5040 / 2] {
                let mut less = stream.clone();
                less[at] = lower;
                if lower < stream[at] && fails(&less) {
                    stream = less;
                }
            }
        }
        if stream == before {
            return stream;
        }
    }
}
