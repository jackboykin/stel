//! Runs a compute shader as the SPIR-V specification says, one invocation at a
//! time. It judges the compiler and the simulator, so it shares no code with
//! either. Undefined behaviour is not detected.

mod alu;
pub mod program;

use std::collections::HashMap;

type Value = Vec<u64>;

#[derive(Clone, Debug)]
enum Type {
    Void,
    Bool,
    Int(u32),
    Float(u32),
    Many(u32, u32),
    Runtime(u32),
    Struct(Vec<u32>),
    Pointer(u32),
}

#[derive(PartialEq, Eq, Hash)]
struct Mark {
    of: u32,
    member: u32,
    kind: u32,
}

struct Inst {
    op: u16,
    ty: u32,
    id: u32,
    args: Vec<u32>,
}

struct Module {
    insts: Vec<Inst>,
    typed: Vec<u32>,
    types: HashMap<u32, Type>,
    decorations: HashMap<Mark, u32>,
    constants: HashMap<u32, Value>,
    at: HashMap<u32, usize>,
    main: u32,
    local: [u32; 3],
}

const WHOLE: u32 = u32::MAX;
const SPEC_ID: u32 = 1;
const ROW_MAJOR: u32 = 4;
const ARRAY_STRIDE: u32 = 6;
const MATRIX_STRIDE: u32 = 7;
const BUILT_IN: u32 = 11;
const BINDING: u32 = 33;
const DESCRIPTOR_SET: u32 = 34;
const OFFSET: u32 = 35;

const UNIFORM: u32 = 2;
const WORKGROUP: u32 = 4;
const PUSH: u32 = 9;
const STORAGE: u32 = 12;

fn names(op: u16) -> (bool, bool) {
    match op {
        7 | 11 | 19..=38 | 73 | 248 => (false, true),
        0 | 2..=18 | 39 | 56 | 62 | 63 | 71 | 72 | 74..=76 | 224 | 225 | 228 => {
            (op == 12, op == 12)
        }
        246 | 247 | 249..=257 | 317 | 330..=332 | 5632 | 5633 => (false, false),
        _ => (true, true),
    }
}

fn join(words: &[u32]) -> u64 {
    words.iter().rev().fold(0, |v, &w| v << 32 | u64::from(w))
}

pub struct Case {
    pub spv: Vec<u32>,
    pub given: Option<u32>,
    pub groups: [u32; 3],
    pub inputs: Vec<Input>,
}

pub struct Input {
    pub push: Vec<u32>,
    pub buffers: Vec<Vec<u8>>,
}

const STEPS: u64 = 1 << 20;

pub struct Answer(Vec<Vec<u8>>);

impl Case {
    pub fn answers(&self) -> impl Iterator<Item = (&Input, Answer)> {
        let module = Module::new(&self.spv, self.given);
        let runs = self.inputs.iter();
        runs.map(move |on| (on, Answer(module.run(self.groups, on))))
    }
}

impl Answer {
    pub fn wrong(&self, left: &[Vec<u8>]) -> Option<String> {
        let words = |b: &[u8]| -> Vec<u32> {
            let words = b.as_chunks::<4>().0.iter();
            words.map(|w| u32::from_le_bytes(*w)).collect()
        };
        let mut both = self.0.iter().zip(left).enumerate();
        both.find_map(|(binding, (want, got))| {
            let (want, got) = (words(want), words(got));
            let at = got.iter().zip(&want).position(|(g, w)| g != w)?;
            let n = got.iter().zip(&want).filter(|(g, w)| g != w).count();
            let (g, w) = (got[at], want[at]);
            Some(format!(
                "{n} words wrong, the first {at} of buffer {binding}: {g:#x}, not {w:#x}"
            ))
        })
    }
}

impl Module {
    fn new(words: &[u32], given: Option<u32>) -> Module {
        assert_eq!(words[0], 0x0723_0203, "not a SPIR-V module");
        let mut m = Module {
            insts: Vec::new(),
            typed: vec![0; words[3] as usize],
            types: HashMap::new(),
            decorations: HashMap::new(),
            constants: HashMap::new(),
            at: HashMap::new(),
            main: 0,
            local: [1; 3],
        };
        let mut rest = &words[5..];
        while let [first, ..] = *rest {
            let (inst, after) = rest.split_at((first >> 16) as usize);
            let op = first as u16;
            let (ty, id) = names(op);
            let mut args = inst[1..].iter().copied();
            let ty = if ty { args.next().unwrap_or(0) } else { 0 };
            let id = if id { args.next().unwrap_or(0) } else { 0 };
            let args = args.collect();
            m.declare(&Inst { op, ty, id, args }, given, inst);
            rest = after;
        }
        m
    }

    fn declare(&mut self, i: &Inst, given: Option<u32>, inst: &[u32]) {
        let (a, id) = (&i.args, i.id);
        self.typed[id as usize] = i.ty;
        let given = given.filter(|_| self.decoration(id, WHOLE, SPEC_ID) == Some(0));
        let given = given.map(|v| vec![v.into()]);
        let ty = match i.op {
            15 if a[0] == 5 => {
                self.main = a[1];
                None
            }
            16 if a[1] == 17 => {
                self.local.copy_from_slice(&a[2..5]);
                None
            }
            19 | 25..=27 => Some(Type::Void),
            20 => Some(Type::Bool),
            21 => Some(Type::Int(a[0])),
            22 => Some(Type::Float(a[0])),
            23 | 24 => Some(Type::Many(a[0], a[1])),
            28 => Some(Type::Many(a[0], self.constants[&a[1]][0] as u32)),
            29 => Some(Type::Runtime(a[0])),
            30 => Some(Type::Struct(a.clone())),
            32 => Some(Type::Pointer(a[1])),
            _ => None,
        };
        self.types.extend(ty.map(|t| (id, t)));
        let value = match i.op {
            41 | 48 => Some(given.unwrap_or_else(|| vec![1])),
            42 | 49 => Some(given.unwrap_or_else(|| vec![0])),
            43 | 50 => {
                let given = given.unwrap_or_else(|| vec![join(a)]);
                Some(vec![alu::cut(given[0], self.width(i.ty))])
            }
            44 | 51 => Some(self.gather(a)),
            1 | 46 => Some(vec![0; self.scalars(i.ty)]),
            52 => {
                let of = Inst {
                    op: a[0] as u16,
                    ty: i.ty,
                    id,
                    args: a[1..].to_vec(),
                };
                Some(self.compute(&of, &|id| self.constants[&id].clone()))
            }
            _ => None,
        };
        if self.decoration(id, WHOLE, BUILT_IN) == Some(25) {
            let size = value.iter().flatten().map(|&n| n as u32);
            self.local = size.collect::<Vec<_>>().try_into().unwrap_or(self.local);
        }
        self.constants.extend(value.map(|v| (id, v)));
        match i.op {
            71 => self.mark(a[0], WHOLE, &a[1..]),
            72 => self.mark(a[0], a[1], &a[2..]),
            54 | 248 => {
                self.at.insert(id, self.insts.len());
            }
            _ => {}
        }
        let inside = !self.at.is_empty();
        if inside || i.op == 59 {
            let args = i.args.clone();
            self.insts.push(Inst {
                op: inst[0] as u16,
                ty: i.ty,
                id,
                args,
            });
        }
    }

    fn mark(&mut self, of: u32, member: u32, said: &[u32]) {
        let kind = said[0];
        let first = said.get(1).copied().unwrap_or(0);
        self.decorations.insert(Mark { of, member, kind }, first);
    }

    fn gather(&self, ids: &[u32]) -> Value {
        ids.iter()
            .flat_map(|c| self.constants[c].iter().copied())
            .collect()
    }

    fn decoration(&self, of: u32, member: u32, kind: u32) -> Option<u32> {
        self.decorations.get(&Mark { of, member, kind }).copied()
    }

    fn width(&self, ty: u32) -> u32 {
        match self.types[&ty] {
            Type::Int(w) | Type::Float(w) => w,
            Type::Many(of, _) => self.width(of),
            Type::Bool => 1,
            _ => 64,
        }
    }

    fn float(&self, ty: u32) -> bool {
        match self.types[&ty] {
            Type::Float(_) => true,
            Type::Many(of, _) => self.float(of),
            _ => false,
        }
    }

    fn scalars(&self, ty: u32) -> usize {
        match &self.types[&ty] {
            Type::Many(of, n) => self.scalars(*of) * *n as usize,
            Type::Struct(members) => members.iter().map(|&m| self.scalars(m)).sum(),
            Type::Pointer(_) => POINTER,
            _ => 1,
        }
    }

    fn size(&self, ty: u32) -> u64 {
        match &self.types[&ty] {
            Type::Many(_, n) => self.stride(ty) * u64::from(*n),
            Type::Struct(members) => {
                let last = members.len() as u32 - 1;
                self.offset(ty, last) + self.size(members[last as usize])
            }
            Type::Runtime(_) => 0,
            Type::Bool => 4,
            Type::Pointer(_) => 8 * POINTER as u64,
            _ => u64::from(self.width(ty) / 8),
        }
    }

    fn stride(&self, ty: u32) -> u64 {
        let (Type::Many(of, _) | Type::Runtime(of)) = self.types[&ty] else {
            panic!("a stride of what is not many");
        };
        let said = self.decoration(ty, WHOLE, ARRAY_STRIDE);
        said.map_or_else(|| self.size(of), u64::from)
    }

    fn offset(&self, ty: u32, member: u32) -> u64 {
        if let Some(at) = self.decoration(ty, member, OFFSET) {
            return at.into();
        }
        let Type::Struct(members) = &self.types[&ty] else {
            panic!("an offset in what is no structure");
        };
        members[..member as usize]
            .iter()
            .map(|&m| self.size(m))
            .sum()
    }

    fn part(&self, p: Place, k: u32) -> Place {
        let along = |stride: u64| p.at + stride * u64::from(k);
        match &self.types[&p.ty] {
            Type::Struct(members) => {
                let ty = members[k as usize];
                let strides = self.decoration(p.ty, k, MATRIX_STRIDE);
                Place {
                    ty,
                    at: p.at + self.offset(p.ty, k),
                    matrix: strides.unwrap_or(0),
                    rows: self.decoration(p.ty, k, ROW_MAJOR).is_some(),
                    ..p
                }
            }
            &(Type::Many(of, _) | Type::Runtime(of)) => {
                let scalar = u64::from(self.width(of).div_ceil(8));
                let column = matches!(self.types[&of], Type::Many(..));
                let arrayed = self.decoration(p.ty, WHOLE, ARRAY_STRIDE).is_some();
                let laid = p.matrix != 0 && !arrayed;
                let step = match (laid, column) {
                    (true, true) if p.rows => scalar,
                    (true, true) => p.matrix.into(),
                    (true, false) if p.rows => p.matrix.into(),
                    _ => self.stride(p.ty),
                };
                Place {
                    ty: of,
                    at: along(step),
                    ..p
                }
            }
            _ => panic!("a part of what has none"),
        }
    }

    fn parts(&self, ty: u32) -> Option<u32> {
        match &self.types[&ty] {
            Type::Many(_, n) => Some(*n),
            Type::Struct(members) => Some(members.len() as u32),
            _ => None,
        }
    }

    fn each(&self, p: Place, f: &mut impl FnMut(u32, usize, usize)) {
        if let Some(n) = self.parts(p.ty) {
            (0..n).for_each(|k| self.each(self.part(p, k), f));
        } else if let Type::Pointer(_) = self.types[&p.ty] {
            (0..POINTER).for_each(|k| f(p.object, p.at as usize + 8 * k, 8));
        } else {
            f(p.object, p.at as usize, self.size(p.ty) as usize);
        }
    }

    fn run(&self, groups: [u32; 3], on: &Input) -> Vec<Vec<u8>> {
        let mut buffers = on.buffers.clone();
        for z in 0..groups[2] {
            for y in 0..groups[1] {
                for x in 0..groups[0] {
                    buffers = self.group(on, [groups, [x, y, z]], buffers);
                }
            }
        }
        buffers
    }

    fn group(&self, on: &Input, ids: [[u32; 3]; 2], buffers: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        let group = ids[1];
        let bindings = buffers.len();
        let mut shared = buffers;
        shared.push(on.push.iter().flat_map(|w| w.to_le_bytes()).collect());
        let [wx, wy, wz] = self.local;
        let mut lanes: Vec<Lane> = (0..wx * wy * wz)
            .map(|i| {
                let local = [i % wx, i / wx % wy, i / wx / wy];
                let global = std::array::from_fn(|k| group[k] * self.local[k] + local[k]);
                Lane::new(
                    self,
                    bindings,
                    &mut shared,
                    [ids[0], group, local, global],
                    i,
                )
            })
            .collect();
        while lanes.iter().any(|l| !l.done) {
            for lane in lanes.iter_mut().filter(|l| !l.done) {
                lane.run(&mut shared);
            }
        }
        shared.truncate(bindings);
        shared
    }
}

#[derive(Clone, Copy)]
struct Place {
    object: u32,
    at: u64,
    ty: u32,
    matrix: u32,
    rows: bool,
}
const POINTER: usize = 3;

impl Place {
    fn value(self) -> Value {
        let laid = u64::from(self.matrix) << 1 | u64::from(self.rows);
        vec![self.object.into(), self.at, laid]
    }
}

const OWN: u32 = 1 << 31;

struct Call {
    pc: usize,
    block: u32,
    id: u32,
}

struct Lane<'a> {
    module: &'a Module,
    values: Vec<Value>,
    own: Vec<Vec<u8>>,
    pc: usize,
    block: u32,
    calls: Vec<Call>,
    steps: u64,
    done: bool,
}

impl<'a> Lane<'a> {
    fn new(
        module: &'a Module,
        bindings: usize,
        shared: &mut Vec<Vec<u8>>,
        [groups, group, local, global]: [[u32; 3]; 4],
        index: u32,
    ) -> Lane<'a> {
        let mut lane = Lane {
            module,
            values: vec![Value::new(); module.typed.len()],
            own: Vec::new(),
            pc: module.at[&module.main] + 1,
            block: 0,
            calls: Vec::new(),
            steps: STEPS,
            done: false,
        };
        for (id, value) in lane.values.iter_mut().enumerate() {
            value.clone_from(module.constants.get(&(id as u32)).unwrap_or(&Value::new()));
        }
        let globals = module.insts.iter().take_while(|i| i.op == 59);
        for (k, i) in globals.enumerate() {
            let Type::Pointer(ty) = module.types[&i.ty] else {
                panic!("a variable is a pointer");
            };
            let object = match i.args[0] {
                UNIFORM | STORAGE => {
                    let set = module.decoration(i.id, WHOLE, DESCRIPTOR_SET);
                    assert_eq!(set.unwrap_or(0), 0, "a buffer outside set 0");
                    module.decoration(i.id, WHOLE, BINDING).unwrap_or(0)
                }
                PUSH => bindings as u32,
                WORKGROUP => {
                    let object = bindings + 1 + k;
                    shared.resize(shared.len().max(object + 1), Vec::new());
                    shared[object].resize(module.size(ty) as usize, 0);
                    object as u32
                }
                _ => {
                    let words: &[u32] = match module.decoration(i.id, WHOLE, BUILT_IN) {
                        None => &[],
                        Some(24) => &groups,
                        Some(26) => &group,
                        Some(27) => &local,
                        Some(28) => &global,
                        Some(29) => &[index],
                        // `DeviceIndex`.
                        Some(4438) => &[0],
                        Some(other) => panic!("built-in {other}"),
                    };
                    let mut bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
                    bytes.resize(module.size(ty) as usize, 0);
                    lane.own(bytes)
                }
            };
            lane.name(i, object, ty, shared);
        }
        lane
    }

    fn own(&mut self, bytes: Vec<u8>) -> u32 {
        self.own.push(bytes);
        OWN | (self.own.len() as u32 - 1)
    }

    fn name(&mut self, i: &Inst, object: u32, ty: u32, shared: &mut [Vec<u8>]) {
        let place = Place {
            object,
            at: 0,
            ty,
            matrix: 0,
            rows: false,
        };
        if let Some(&init) = i.args.get(1) {
            let value = self.values[init as usize].clone();
            self.store(place, &value, shared);
        }
        self.values[i.id as usize] = place.value();
    }

    fn place(&self, pointer: u32, ty: u32) -> Place {
        let [object, at, laid] = self.values[pointer as usize][..] else {
            panic!("%{pointer} is no pointer");
        };
        let (object, rows) = (object as u32, laid & 1 != 0);
        Place {
            object,
            at,
            ty,
            matrix: (laid >> 1) as u32,
            rows,
        }
    }

    fn load(&self, p: Place, shared: &[Vec<u8>]) -> Value {
        let mut value = Value::new();
        self.module.each(p, &mut |object, at, n| {
            let bytes = match object & OWN {
                0 => &shared[object as usize],
                _ => &self.own[(object ^ OWN) as usize],
            };
            let mut word = [0; 8];
            word[..n].copy_from_slice(&bytes[at..at + n]);
            value.push(u64::from_le_bytes(word));
        });
        value
    }

    fn store(&mut self, p: Place, value: &[u64], shared: &mut [Vec<u8>]) {
        let mut words = value.iter();
        self.module.each(p, &mut |object, at, n| {
            let bytes = match object & OWN {
                0 => &mut shared[object as usize],
                _ => &mut self.own[(object ^ OWN) as usize],
            };
            let word = words.next().map_or([0; 8], |w| w.to_le_bytes());
            bytes[at..at + n].copy_from_slice(&word[..n]);
        });
    }

    fn enter(&mut self, label: u32) {
        let (m, from) = (self.module, self.block);
        self.pc = m.at[&label] + 1;
        let phis = m.insts[self.pc..].iter().take_while(|i| i.op == 245);
        let taken = phis.map(|i| {
            let of = i.args.chunks(2).find(|of| of[1] == from);
            let of = of.unwrap_or_else(|| panic!("%{} has nothing for %{from}", i.id));
            (i.id, self.values[of[0] as usize].clone())
        });
        let taken: Vec<_> = taken.collect();
        self.pc += taken.len();
        for (id, value) in taken {
            self.values[id as usize] = value;
        }
        self.block = label;
    }

    fn run(&mut self, shared: &mut [Vec<u8>]) {
        let m = self.module;
        loop {
            self.steps = self
                .steps
                .checked_sub(1)
                .unwrap_or_else(|| panic!("it runs on and on"));
            let i = &m.insts[self.pc];
            let a = &i.args;
            self.pc += 1;
            let value = |k: usize| &self.values[a[k] as usize];
            match i.op {
                8 | 55 | 225 | 246 | 247 | 317 => {}
                224 => return,
                248 => self.block = i.id,
                249 => self.enter(a[0]),
                250 => self.enter(a[if value(0)[0] != 0 { 1 } else { 2 }]),
                251 => {
                    let words = m.of(a[0]).div_ceil(32) as usize;
                    let of = value(0)[0];
                    let hit = a[2..]
                        .chunks(words + 1)
                        .find(|c| alu::cut(join(&c[..words]), m.of(a[0])) == of);
                    self.enter(hit.map_or(a[1], |c| c[words]));
                }
                253 | 254 => {
                    let result = a.first().map(|&v| self.values[v as usize].clone());
                    let Some(Call { pc, block, id }) = self.calls.pop() else {
                        self.done = true;
                        return;
                    };
                    (self.pc, self.block) = (pc, block);
                    self.values[id as usize] = result.unwrap_or_default();
                }
                57 => {
                    self.calls.push(Call {
                        pc: self.pc,
                        block: self.block,
                        id: i.id,
                    });
                    self.pc = m.at[&a[0]] + 1;
                    for (k, arg) in a[1..].iter().enumerate() {
                        let to = m.insts[self.pc + k].id as usize;
                        self.values[to] = self.values[*arg as usize].clone();
                    }
                }
                59 => {
                    let ty = m.pointee(i.ty);
                    let object = self.own(vec![0; m.size(ty) as usize]);
                    self.name(i, object, ty, shared);
                }
                61 => self.values[i.id as usize] = self.load(self.place(a[0], i.ty), shared),
                62 => {
                    let p = self.place(a[0], m.pointee(m.typed(a[0])));
                    let v = value(1).clone();
                    self.store(p, &v, shared);
                }
                65 | 66 => {
                    let from = self.place(a[0], m.pointee(m.typed(a[0])));
                    let index = |k: &u32| alu::signed(self.values[*k as usize][0], m.of(*k));
                    let to = a[1..].iter().fold(from, |p, k| m.part(p, index(k) as u32));
                    self.values[i.id as usize] = to.value();
                }
                68 => {
                    let from = self.place(a[0], m.pointee(m.typed(a[0])));
                    let array = m.part(from, a[1]);
                    let bytes = shared[array.object as usize].len() as u64 - array.at;
                    self.values[i.id as usize] = vec![bytes / m.stride(array.ty)];
                }
                _ => {
                    let made = m.compute(i, &|id| self.values[id as usize].clone());
                    self.values[i.id as usize] = made;
                }
            }
        }
    }
}
