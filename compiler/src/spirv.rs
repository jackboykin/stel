use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};
use core::cell::{Cell, OnceCell};

use crate::record::CompileError;
use crate::spec::Spec;
use crate::spirv_operands::{self as spv_ops, OpShape, Tail};
use crate::{WaveSize, spirv_defs as spv};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryPoint {
    pub model: u32,
    pub func_id: u32,
    pub name: String,
    pub interface: Vec<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decorations {
    pub descriptor_set: Option<u32>,
    pub binding: Option<u32>,
    pub builtin: Option<u32>,
    pub location: Option<u32>,
    pub component: Option<u32>,
    pub index: Option<u32>,
    pub flat: bool,
    pub no_perspective: bool,
    pub centroid: bool,
    pub sample: bool,
    pub array_stride: Option<u32>,
    pub offset: Option<u32>,
    pub block: bool,
    pub buffer_block: bool,
    pub coherent: bool,
    pub non_writable: bool,
    pub non_uniform: bool,
    pub matrix_stride: Option<u32>,
    pub row_major: bool,
    pub spec_id: Option<u32>,
    pub xfb_buffer: Option<u32>,
    pub xfb_stride: Option<u32>,
    pub stream: Option<u32>,
    pub fp_rounding: Option<u32>,
    pub sat_float8: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatEncoding {
    Ieee,
    E4M3,
    E5M2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpvType {
    Void,
    Bool,
    Int {
        bits: u32,
        signed: bool,
    },
    Float {
        bits: u32,
        encoding: FloatEncoding,
    },
    Vector {
        elem: u32,
        count: u32,
    },
    Matrix {
        column: u32,
        count: u32,
    },
    Array {
        elem: u32,
        len_const: u32,
    },
    RuntimeArray {
        elem: u32,
    },
    Struct {
        fields: Vec<u32>,
    },
    Image {
        sampled_ty: u32,
        dim: u32,
        arrayed: bool,
        ms: bool,
    },
    SampledImage {
        image: u32,
    },
    Sampler,
    Pointer {
        storage: u32,
        pointee: u32,
    },
    Function {
        ret: u32,
        params: Vec<u32>,
    },
    CoopMatrix {
        elem: u32,
        scope: u32,
        rows: u32,
        columns: u32,
        usage: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coop {
    pub elem: u32,
    pub bits: u32,
    pub usage: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpvConst {
    Bool(bool),
    Scalar(u32),
    Scalar64(u64),
    Composite(Vec<u32>),
    Null,
    Undef,
    Words(Vec<u32>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constant {
    pub ty: u32,
    pub val: SpvConst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Leaf {
    pub offset: u32,
    pub count: u32,
    pub size: u32,
    pub stride: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatrixLay {
    pub stride: u32,
    pub row_major: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Lay {
    pub matrix: Option<MatrixLay>,
    pub step: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalVar {
    pub id: u32,
    pub ptr_ty: u32,
    pub storage: u32,
    pub init: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpvInst {
    pub opcode: u16,
    pub ty: Option<u32>,
    pub result: Option<u32>,
    pub operands: Vec<u32>,
}

impl SpvInst {
    pub fn visit_id_operands(&self, mut f: impl FnMut(u32)) {
        if let Some(shape) = spv_ops::op_shape(self.opcode) {
            walk_shape(
                shape,
                self.operands.len(),
                &|i| self.operands[i],
                &mut |i| f(self.operands[i]),
            );
        }
    }

    /// The pointer it writes through, and what it writes or makes that from.
    /// Atomics are left out: what they write is shared.
    pub(crate) fn writes(&self) -> Option<[u32; 2]> {
        use spv::{GLSL_STD_450_FREXP as FREXP, GLSL_STD_450_MODF as MODF};
        match (self.opcode, &self.operands[..]) {
            (spv::OPSTORE | spv::OPCOPYMEMORY, &[to, from, ..]) => Some([to, from]),
            (spv::OPEXTINST, &[_, FREXP | MODF, from, to, ..]) => Some([to, from]),
            _ => None,
        }
    }

    pub(crate) fn targets(&self) -> Vec<u32> {
        let o = &self.operands;
        match self.opcode {
            spv::OPBRANCH => Vec::from([o[0]]),
            spv::OPBRANCHCONDITIONAL => o[1..3].to_vec(),
            spv::OPSWITCH => {
                let cases = o[2..].chunks(2).filter_map(|c| c.get(1).copied());
                core::iter::once(o[1]).chain(cases).collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn map_id_operands(&mut self, mut f: impl FnMut(&mut u32)) {
        if let Some(shape) = spv_ops::op_shape(self.opcode) {
            let cells = Cell::from_mut(self.operands.as_mut_slice()).as_slice_of_cells();
            walk_shape(shape, cells.len(), &|i| cells[i].get(), &mut |i| {
                let mut v = cells[i].get();
                f(&mut v);
                cells[i].set(v);
            });
        }
    }
}

fn walk_shape(
    mut shape: OpShape,
    len: usize,
    get: &impl Fn(usize) -> u32,
    on_id: &mut impl FnMut(usize),
) {
    let mut base = 0usize;
    loop {
        let prefix = usize::from(shape.prefix_len).min(len - base);
        for k in 0..prefix {
            if (shape.prefix_ids & (1u16 << k)) != 0 {
                on_id(base + k);
            }
        }
        let i = base + prefix;
        if i >= len {
            return;
        }
        if shape.tail == Tail::SpecConstantOp {
            let Ok(inner_op) = u16::try_from(get(i)) else {
                return;
            };
            let Some(inner_shape) = spv_ops::op_shape(inner_op) else {
                return;
            };
            if base != 0 {
                return;
            }
            base = i + 1;
            shape = inner_shape;
            continue;
        }
        walk_tail(shape.tail, i, len, get, on_id);
        return;
    }
}

fn walk_tail(
    tail: Tail,
    mut i: usize,
    len: usize,
    get: &impl Fn(usize) -> u32,
    on_id: &mut impl FnMut(usize),
) {
    match tail {
        Tail::None | Tail::SpecConstantOp => {}
        Tail::Ids => {
            for idx in i..len {
                on_id(idx);
            }
        }
        Tail::PairLitId => {
            i += 1;
            while i < len {
                on_id(i);
                i += 2;
            }
        }
        Tail::PairIdLit => {
            while i < len {
                on_id(i);
                i += 2;
            }
        }
        Tail::ImageOperands => {
            walk_bitmask(spv_ops::IMAGE_OPERANDS_PARAMS, &mut i, len, get, on_id);
        }
        Tail::MemoryAccess => {
            while i < len {
                walk_bitmask(spv_ops::MEMORY_ACCESS_PARAMS, &mut i, len, get, on_id);
            }
        }
        Tail::TensorOperands => {
            walk_bitmask(spv_ops::TENSOR_OPERANDS_PARAMS, &mut i, len, get, on_id);
        }
        Tail::MemoryAccessThenTensorAddr => {
            walk_bitmask(spv_ops::MEMORY_ACCESS_PARAMS, &mut i, len, get, on_id);
            if i < len {
                walk_bitmask(spv_ops::TENSOR_ADDRESSING_PARAMS, &mut i, len, get, on_id);
            }
        }
        Tail::StringThenIds => {
            while i < len {
                let w = get(i);
                i += 1;
                if w.to_le_bytes().contains(&0) {
                    break;
                }
            }
            for idx in i..len {
                on_id(idx);
            }
        }
        Tail::Decoration => {
            walk_enum_ids(spv_ops::DECORATION_ID_PARAMS, i, len, get, on_id);
        }
        Tail::ExecutionMode => {
            walk_enum_ids(spv_ops::EXECUTION_MODE_ID_PARAMS, i, len, get, on_id);
        }
    }
}

fn walk_bitmask(
    params: &[spv_ops::BitParam],
    i: &mut usize,
    len: usize,
    get: &impl Fn(usize) -> u32,
    on_id: &mut impl FnMut(usize),
) {
    let mask = get(*i);
    *i += 1;
    for param in params {
        if (mask & param.bit_mask) != 0 {
            let end = (*i + usize::from(param.word_count)).min(len);
            if param.is_id {
                for idx in *i..end {
                    on_id(idx);
                }
            }
            *i = end;
        }
    }
}

fn walk_enum_ids(
    params: &[(u32, u8)],
    at: usize,
    len: usize,
    get: &impl Fn(usize) -> u32,
    on_id: &mut impl FnMut(usize),
) {
    let val = get(at);
    if let Ok(pos) = params.binary_search_by_key(&val, |&(v, _)| v) {
        let start = at + 1;
        let end = (start + usize::from(params[pos].1)).min(len);
        for idx in start..end {
            on_id(idx);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpvBlock {
    pub label: u32,
    pub insts: Vec<SpvInst>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpvFunc {
    pub id: u32,
    pub ret_ty: u32,
    pub fn_ty: u32,
    pub params: Vec<Param>,
    pub blocks: Vec<SpvBlock>,
}

impl SpvFunc {
    pub(crate) fn places(&self) -> BTreeMap<u32, usize> {
        let each = self.blocks.iter().enumerate();
        each.map(|(i, b)| (b.label, i)).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    pub id: u32,
    pub ty: u32,
}

#[derive(Debug, Clone)]
pub struct SpvModule {
    pub wave: WaveSize,
    pub version: u32,
    pub bound: u32,
    /// Number of compact id slots (`0` is unused; valid ids are `1..id_count`).
    pub id_count: usize,
    pub glsl_std_450: Option<u32>,
    pub entry_points: Vec<EntryPoint>,
    pub local_sizes: Vec<Option<[u32; 3]>>,
    pub exec_modes: Vec<Vec<(u32, u32)>>,
    pub decorations: Vec<Option<Decorations>>,
    pub member_decorations: BTreeMap<(u32, u32), Decorations>,
    pub types: Vec<Option<SpvType>>,
    pub constants: Vec<Option<Constant>>,
    pub globals: Vec<Option<GlobalVar>>,
    pub functions: Vec<Option<SpvFunc>>,
    pub(crate) names: Vec<(String, u32)>,
    pub(crate) soft: OnceCell<Box<SpvModule>>,
}

struct RawModule {
    wave: WaveSize,
    version: u32,
    bound: u32,
    glsl_std_450: Option<u32>,
    entry_points: Vec<EntryPoint>,
    local_sizes: BTreeMap<u32, [u32; 3]>,
    exec_modes: BTreeMap<u32, Vec<(u32, u32)>>,
    decorations: BTreeMap<u32, Decorations>,
    member_decorations: BTreeMap<(u32, u32), Decorations>,
    types: BTreeMap<u32, SpvType>,
    constants: BTreeMap<u32, Constant>,
    globals: BTreeMap<u32, GlobalVar>,
    functions: BTreeMap<u32, SpvFunc>,
    spec_ops: Vec<SpvInst>,
    local_size_ids: Vec<(u32, [u32; 3])>,
    non_semantic: Vec<u32>,
    names: Vec<(String, u32)>,
}

impl SpvModule {
    pub fn parse(words: &[u32], spec: &Spec, wave: WaveSize) -> Result<Self, CompileError> {
        if words.len() < 5 {
            return Err(CompileError::new(
                "spir-v binary shorter than 5-word header",
            ));
        }
        if words[0] != spv::SPIRV_MAGIC {
            return Err(CompileError::new(format!(
                "invalid spir-v magic 0x{:08x}",
                words[0]
            )));
        }
        let version = words[1];
        let bound = words[3];
        if bound == 0 {
            return Err(CompileError::new("spir-v id bound is zero"));
        }

        let mut m = RawModule {
            wave,
            version,
            bound,
            glsl_std_450: None,
            entry_points: Vec::new(),
            local_sizes: BTreeMap::new(),
            exec_modes: BTreeMap::new(),
            decorations: BTreeMap::new(),
            member_decorations: BTreeMap::new(),
            types: BTreeMap::new(),
            constants: BTreeMap::new(),
            globals: BTreeMap::new(),
            functions: BTreeMap::new(),
            spec_ops: Vec::new(),
            local_size_ids: Vec::new(),
            non_semantic: Vec::new(),
            names: Vec::new(),
        };

        let mut cur_fn: Option<SpvFunc> = None;
        let mut cur_blk: Option<SpvBlock> = None;
        let mut nests = Nests::default();

        let mut pc = 5usize;
        while pc < words.len() {
            let hdr = words[pc];
            let count = (hdr >> 16) as usize;
            let op = (hdr & 0xffff) as u16;
            if count == 0 || pc + count > words.len() {
                return Err(CompileError::new(format!(
                    "truncated spir-v instruction at word {pc} (count {count})"
                )));
            }
            let ops = &words[pc + 1..pc + count];
            pc += count;

            let shape = spv_ops::op_shape(op)
                .ok_or_else(|| CompileError::new(format!("unknown spir-v opcode {op}")))?;
            let halved = op == spv::OPPHI && !ops.len().is_multiple_of(2);
            if ops.len() < usize::from(shape.needs) || halved {
                return Err(CompileError::new(format!(
                    "{} is short of operands",
                    shape.name
                )));
            }

            if let Some(ref mut func) = cur_fn {
                match op {
                    spv::OPFUNCTIONEND => {
                        if let Some(b) = cur_blk.take() {
                            func.blocks.push(b);
                        }
                        if let Some(done) = cur_fn.take() {
                            m.functions.insert(done.id, done);
                        }
                    }
                    spv::OPLABEL => {
                        if let Some(b) = cur_blk.take() {
                            func.blocks.push(b);
                        }
                        let label = *ops
                            .first()
                            .ok_or_else(|| CompileError::new("OpLabel missing id"))?;
                        cur_blk = Some(SpvBlock {
                            label,
                            insts: Vec::new(),
                        });
                    }
                    spv::OPFUNCTIONPARAMETER => func.params.push(Param {
                        ty: need(ops, 0)?,
                        id: need(ops, 1)?,
                    }),
                    _ => {
                        let blk = cur_blk.as_mut().ok_or_else(|| {
                            CompileError::new(format!("instruction {op} outside basic block"))
                        })?;
                        let inst = decode_fn_inst(op, shape, ops)?;
                        let ext = op == spv::OPEXTINST || op == spv::OPEXTINSTWITHFORWARDREFSKHR;
                        let set = inst.operands.first().copied();
                        if ext && set.is_some_and(|s| m.non_semantic.contains(&s)) {
                            continue;
                        }
                        // Only GLSL.std.450 is supported; its extended operands are all ids.
                        // Other sets can carry literal operands, so refuse them rather than guess.
                        if ext && set != m.glsl_std_450 {
                            return Err(CompileError::new(
                                "unsupported OpExtInst set (only GLSL.std.450)",
                            ));
                        }
                        if ext && !takes_its_operands(&inst.operands) {
                            return Err(CompileError::new(
                                "a GLSL.std.450 instruction unknown or short of operands",
                            ));
                        }
                        blk.insts.push(inst);
                    }
                }
                continue;
            }

            nests.declared(op, ops)?;
            match op {
                spv::OPEXTINSTIMPORT => {
                    if ops.len() >= 2 {
                        let id = ops[0];
                        let name = decode_string(&ops[1..]);
                        if name == "GLSL.std.450" {
                            m.glsl_std_450 = Some(id);
                        } else if name.starts_with("NonSemantic.") {
                            m.non_semantic.push(id);
                        }
                    }
                }
                spv::OPNAME => {
                    let name = decode_string(&ops[1..]);
                    if name.contains('(') {
                        m.names.push((name, ops[0]));
                    }
                }
                spv::OPENTRYPOINT => {
                    if ops.len() < 3 {
                        return Err(CompileError::new("OpEntryPoint too short"));
                    }
                    let model = ops[0];
                    let func_id = ops[1];
                    let (name, consumed) = decode_string_len(&ops[2..]);
                    let interface = ops[2 + consumed..].to_vec();
                    m.entry_points.push(EntryPoint {
                        model,
                        func_id,
                        name,
                        interface,
                    });
                }
                spv::OPEXECUTIONMODE | spv::OPEXECUTIONMODEID => {
                    if ops.len() >= 2 {
                        let literal = ops.get(2).copied().unwrap_or(0);
                        let modes = m.exec_modes.entry(ops[0]).or_default();
                        modes.push((ops[1], literal));
                    }
                    if ops.len() >= 5 && ops[1] == spv::EXEC_MODE_LOCALSIZE {
                        m.local_sizes.insert(ops[0], [ops[2], ops[3], ops[4]]);
                    } else if ops.len() >= 5 && ops[1] == spv::EXEC_MODE_LOCALSIZEID {
                        m.local_size_ids.push((ops[0], [ops[2], ops[3], ops[4]]));
                    }
                }
                spv::OPDECORATE => {
                    if ops.len() >= 2 {
                        apply_decoration(
                            m.decorations.entry(ops[0]).or_default(),
                            ops[1],
                            &ops[2..],
                        );
                    }
                }
                spv::OPMEMBERDECORATE => {
                    if ops.len() >= 3 {
                        apply_decoration(
                            m.member_decorations.entry((ops[0], ops[1])).or_default(),
                            ops[2],
                            &ops[3..],
                        );
                    }
                }
                spv::OPTYPEVOID => {
                    m.types.insert(need(ops, 0)?, SpvType::Void);
                }
                spv::OPTYPEBOOL => {
                    m.types.insert(need(ops, 0)?, SpvType::Bool);
                }
                spv::OPTYPEINT => {
                    m.types.insert(
                        need(ops, 0)?,
                        SpvType::Int {
                            bits: width(need(ops, 1)?, &[8, 16, 32, 64])?,
                            signed: need(ops, 2)? != 0,
                        },
                    );
                }
                spv::OPTYPEFLOAT => {
                    let bits = width(need(ops, 1)?, &[8, 16, 32, 64])?;
                    let encoding = match (bits, ops.get(2).copied()) {
                        (8, Some(spv::FP_ENCODING_FLOAT8E4M3EXT)) => FloatEncoding::E4M3,
                        (8, Some(spv::FP_ENCODING_FLOAT8E5M2EXT)) => FloatEncoding::E5M2,
                        (16 | 32 | 64, None) => FloatEncoding::Ieee,
                        (_, enc) => {
                            return Err(CompileError::new(format!(
                                "unsupported float type: {bits} bits, encoding {enc:?}"
                            )));
                        }
                    };
                    m.types
                        .insert(need(ops, 0)?, SpvType::Float { bits, encoding });
                }
                spv::OPTYPEVECTOR => {
                    m.types.insert(
                        need(ops, 0)?,
                        SpvType::Vector {
                            elem: need(ops, 1)?,
                            count: few(need(ops, 2)?)?,
                        },
                    );
                }
                spv::OPTYPEMATRIX => {
                    m.types.insert(
                        need(ops, 0)?,
                        SpvType::Matrix {
                            column: need(ops, 1)?,
                            count: few(need(ops, 2)?)?,
                        },
                    );
                }
                spv::OPTYPEARRAY => {
                    m.types.insert(
                        need(ops, 0)?,
                        SpvType::Array {
                            elem: need(ops, 1)?,
                            len_const: need(ops, 2)?,
                        },
                    );
                }
                spv::OPTYPERUNTIMEARRAY => {
                    m.types.insert(
                        need(ops, 0)?,
                        SpvType::RuntimeArray {
                            elem: need(ops, 1)?,
                        },
                    );
                }
                spv::OPTYPESTRUCT => {
                    let id = need(ops, 0)?;
                    m.types.insert(
                        id,
                        SpvType::Struct {
                            fields: ops[1..].to_vec(),
                        },
                    );
                }
                spv::OPTYPEIMAGE => {
                    let id = need(ops, 0)?;
                    let sampled_ty = need(ops, 1)?;
                    let dim = need(ops, 2)?;
                    let arrayed = ops.get(4).copied().unwrap_or(0) != 0;
                    let ms = ops.get(5).copied().unwrap_or(0) != 0;
                    m.types.insert(
                        id,
                        SpvType::Image {
                            sampled_ty,
                            dim,
                            arrayed,
                            ms,
                        },
                    );
                }
                spv::OPTYPESAMPLEDIMAGE => {
                    let id = need(ops, 0)?;
                    let image = need(ops, 1)?;
                    m.types.insert(id, SpvType::SampledImage { image });
                }
                spv::OPTYPESAMPLER => {
                    m.types.insert(need(ops, 0)?, SpvType::Sampler);
                }
                spv::OPTYPEPOINTER => {
                    m.types.insert(
                        need(ops, 0)?,
                        SpvType::Pointer {
                            storage: need(ops, 1)?,
                            pointee: need(ops, 2)?,
                        },
                    );
                }
                spv::OPTYPECOOPERATIVEMATRIXKHR => {
                    m.types.insert(
                        need(ops, 0)?,
                        SpvType::CoopMatrix {
                            elem: need(ops, 1)?,
                            scope: need(ops, 2)?,
                            rows: need(ops, 3)?,
                            columns: need(ops, 4)?,
                            usage: need(ops, 5)?,
                        },
                    );
                }
                spv::OPTYPEFUNCTION => {
                    let id = need(ops, 0)?;
                    let ret = need(ops, 1)?;
                    m.types.insert(
                        id,
                        SpvType::Function {
                            ret,
                            params: ops[2..].to_vec(),
                        },
                    );
                }
                spv::OPCONSTANTTRUE
                | spv::OPCONSTANTFALSE
                | spv::OPSPECCONSTANTTRUE
                | spv::OPSPECCONSTANTFALSE => {
                    let ty = need(ops, 0)?;
                    let id = need(ops, 1)?;
                    let given = m.given(id, spec).map(|v| v as u32 != 0);
                    let own = matches!(op, spv::OPCONSTANTTRUE | spv::OPSPECCONSTANTTRUE);
                    let val = SpvConst::Bool(given.unwrap_or(own));
                    m.constants.insert(id, Constant { ty, val });
                }
                spv::OPCONSTANT | spv::OPSPECCONSTANT => {
                    let ty = need(ops, 0)?;
                    let id = need(ops, 1)?;
                    let given = m.given(id, spec);
                    let val = if ops.len() >= 4 {
                        let own = (ops[2] as u64) | ((ops[3] as u64) << 32);
                        SpvConst::Scalar64(given.unwrap_or(own))
                    } else {
                        SpvConst::Scalar(given.map_or(need(ops, 2)?, |v| v as u32))
                    };
                    m.constants.insert(id, Constant { ty, val });
                }
                spv::OPSPECCONSTANTOP => m.spec_ops.push(decode_fn_inst(op, shape, ops)?),
                spv::OPCONSTANTCOMPOSITE | spv::OPSPECCONSTANTCOMPOSITE => {
                    let ty = need(ops, 0)?;
                    let id = need(ops, 1)?;
                    m.constants.insert(
                        id,
                        Constant {
                            ty,
                            val: SpvConst::Composite(ops[2..].to_vec()),
                        },
                    );
                }
                spv::OPCONSTANTNULL => {
                    let ty = need(ops, 0)?;
                    let id = need(ops, 1)?;
                    m.constants.insert(
                        id,
                        Constant {
                            ty,
                            val: SpvConst::Null,
                        },
                    );
                }
                spv::OPUNDEF => {
                    let ty = need(ops, 0)?;
                    let id = need(ops, 1)?;
                    m.constants.insert(
                        id,
                        Constant {
                            ty,
                            val: SpvConst::Undef,
                        },
                    );
                }
                spv::OPVARIABLE => {
                    let ptr_ty = need(ops, 0)?;
                    let id = need(ops, 1)?;
                    let storage = need(ops, 2)?;
                    let init = ops.get(3).copied();
                    m.globals.insert(
                        id,
                        GlobalVar {
                            id,
                            ptr_ty,
                            storage,
                            init,
                        },
                    );
                }
                spv::OPFUNCTION => {
                    let ret_ty = need(ops, 0)?;
                    let id = need(ops, 1)?;
                    let fn_ty = need(ops, 3)?;
                    cur_fn = Some(SpvFunc {
                        id,
                        ret_ty,
                        fn_ty,
                        params: Vec::new(),
                        blocks: Vec::new(),
                    });
                }
                _ => {
                    // Metadata/debug/capability/memory-model ops ignored safely.
                }
            }
        }

        if cur_fn.is_some() {
            return Err(CompileError::new("unterminated OpFunction in spir-v"));
        }
        let Compacted {
            mut module,
            spec_ops,
            local_size_ids,
        } = compact(m)?;
        for inst in spec_ops {
            let (Some(ty), Some(id)) = (inst.ty, inst.result) else {
                continue;
            };
            let val = module.fold(&inst)?;
            module.constants[id as usize] = Some(Constant { ty, val });
        }
        module.promote_local_vars();
        module.unroll_loops();
        module.select_small_branches();
        for (ep, sizes) in local_size_ids {
            let size = |id: u32| {
                module.const_u32(id).ok_or_else(|| {
                    CompileError::new("LocalSizeId operand is not a scalar constant")
                })
            };
            let [x, y, z] = sizes;
            module.local_sizes[ep as usize] = Some([size(x)?, size(y)?, size(z)?]);
        }
        // A constant that is the workgroup's size by decoration is every
        // entry point's, whatever its execution modes say.
        let by_decoration = (1..module.id_count as u32).find_map(|id| {
            if module.decoration(id)?.builtin != Some(spv::BUILTIN_WORKGROUPSIZE) {
                return None;
            }
            <[u32; 3]>::try_from(module.const_words(id)?).ok()
        });
        if let Some(size) = by_decoration {
            for ep in &module.entry_points {
                module.local_sizes[ep.func_id as usize] = Some(size);
            }
        }
        Ok(module)
    }

    pub fn local_size(&self, id: u32) -> Option<[u32; 3]> {
        self.local_sizes.get(id as usize).copied().flatten()
    }

    /// The mode's first literal, or 0 if it takes none.
    pub fn exec_mode(&self, id: u32, mode: u32) -> Option<u32> {
        let modes = self.exec_modes.get(id as usize)?;
        modes.iter().find(|m| m.0 == mode).map(|m| m.1)
    }

    pub fn decoration(&self, id: u32) -> Option<&Decorations> {
        self.decorations.get(id as usize).and_then(Option::as_ref)
    }

    pub fn ty(&self, id: u32) -> Option<&SpvType> {
        self.types.get(id as usize).and_then(Option::as_ref)
    }

    pub fn constant(&self, id: u32) -> Option<&Constant> {
        self.constants.get(id as usize).and_then(Option::as_ref)
    }

    pub(crate) fn uniform_buffer(&self, pointee: u32) -> bool {
        let ty = match self.ty(pointee) {
            Some(&SpvType::Array { elem, .. } | &SpvType::RuntimeArray { elem }) => elem,
            _ => pointee,
        };
        !self.decoration(ty).is_some_and(|d| d.buffer_block)
    }

    pub fn global(&self, id: u32) -> Option<&GlobalVar> {
        self.globals.get(id as usize).and_then(Option::as_ref)
    }

    pub fn function(&self, id: u32) -> Option<&SpvFunc> {
        self.functions.get(id as usize).and_then(Option::as_ref)
    }

    pub fn step(&self, ty: u32, idx: usize) -> Result<(usize, u32), CompileError> {
        let many = |of: u32| {
            idx.checked_mul(self.components(of)?)
                .ok_or_else(|| CompileError::new(format!("type {ty} holds too much")))
        };
        match self.ty(ty) {
            Some(&SpvType::Vector { elem, .. }) => Ok((many(elem)?, elem)),
            Some(&(SpvType::Array { elem, .. } | SpvType::Matrix { column: elem, .. })) => {
                Ok((many(elem)?, elem))
            }
            Some(SpvType::Struct { fields }) => {
                let field = *fields
                    .get(idx)
                    .ok_or_else(|| CompileError::new("struct member index out of range"))?;
                let before = fields[..idx].iter().map(|&f| self.components(f));
                Ok((before.sum::<Result<usize, _>>()?, field))
            }
            Some(&SpvType::CoopMatrix { elem, .. }) => Ok((idx, elem)),
            other => Err(CompileError::new(format!(
                "no step into a value of type {ty}: {other:?}"
            ))),
        }
    }

    pub fn coop(&self, ty: u32) -> Result<Option<Coop>, CompileError> {
        let Some(&SpvType::CoopMatrix {
            elem,
            scope,
            rows,
            columns,
            usage,
        }) = self.ty(ty)
        else {
            return Ok(None);
        };
        let [scope, rows, columns, usage] =
            [scope, rows, columns, usage].map(|k| self.const_u32(k));
        let factor = matches!(
            usage,
            Some(spv::COOP_USE_MATRIXAKHR | spv::COOP_USE_MATRIXBKHR)
        );
        let bits = match (self.ty(elem), factor) {
            (Some(SpvType::Float { bits: 16, .. }), true) => Some(16),
            (Some(SpvType::Float { bits: 8, .. } | SpvType::Int { bits: 8, .. }), true) => Some(8),
            (Some(SpvType::Float { bits: 32, .. } | SpvType::Int { bits: 32, .. }), false)
                if usage.is_some() =>
            {
                Some(32)
            }
            _ => None,
        };
        match (bits, usage, [scope, rows, columns]) {
            (Some(bits), Some(usage), [Some(spv::SCOPE_SUBGROUP), Some(16), Some(16)]) => {
                Ok(Some(Coop { elem, bits, usage }))
            }
            _ => Err(CompileError::new(format!(
                "cooperative matrix type {ty} is not a subgroup's 16x16 of halves or bytes to multiply or of 32-bit values to add to"
            ))),
        }
    }

    pub fn part(&self, ty: u32, path: &[u32]) -> Result<(usize, u32), CompileError> {
        path.iter().try_fold((0, ty), |(base, ty), &idx| {
            let (before, ty) = self.step(ty, idx as usize)?;
            Ok((base + before, ty))
        })
    }

    fn decided(&self, inst: &SpvInst, ty: u32) -> Option<SpvConst> {
        let any = |k: u32| inst.operands.iter().any(|&o| self.const_u32(o) == Some(k));
        let word = matches!(self.ty(ty), Some(SpvType::Int { bits: 32, .. }));
        match inst.opcode {
            spv::OPLOGICALAND if any(0) => Some(SpvConst::Bool(false)),
            spv::OPLOGICALOR if any(1) => Some(SpvConst::Bool(true)),
            spv::OPBITWISEAND | spv::OPIMUL if word && any(0) => Some(SpvConst::Scalar(0)),
            spv::OPSELECT => {
                let &[cond, t, e] = &inst.operands[..] else {
                    return None;
                };
                let chosen = if self.const_u32(cond)? != 0 { t } else { e };
                Some(self.constants.get(chosen as usize)?.as_ref()?.val.clone())
            }
            spv::OPCOOPERATIVEMATRIXLENGTHKHR => {
                let held = self.coop(*inst.operands.first()?).ok()?;
                held.map(|_| SpvConst::Scalar(self.wave.matrix_elems() as u32))
            }
            _ => None,
        }
    }

    fn folded(&self, inst: &SpvInst) -> Option<(u32, Constant)> {
        let (ty, id) = (inst.ty?, inst.result?);
        let known = |&o: &u32| self.constants.get(o as usize).is_some_and(Option::is_some);
        if !folds_in_a_body(inst.opcode) || known(&id) {
            return None;
        }
        let val = if inst.operands.iter().all(known) {
            let op = SpvInst {
                operands: [&[u32::from(inst.opcode)], &inst.operands[..]].concat(),
                ..inst.clone()
            };
            self.fold(&op).ok()?
        } else {
            self.decided(inst, ty)?
        };
        Some((id, Constant { ty, val }))
    }

    pub(crate) fn fold_function_constants(&mut self) {
        let mut found = Vec::new();
        loop {
            for f in self.functions.iter().flatten() {
                let insts = f.blocks.iter().flat_map(|b| &b.insts);
                found.extend(insts.filter_map(|i| self.folded(i)));
            }
            if found.is_empty() {
                break;
            }
            for (id, c) in found.drain(..) {
                self.constants[id as usize] = Some(c);
            }
        }
        // A folded id is a constant now and must not be defined twice.
        let constants = &self.constants;
        let folded = |i: &SpvInst| {
            folds_in_a_body(i.opcode)
                && i.result
                    .is_some_and(|r| constants.get(r as usize).is_some_and(Option::is_some))
        };
        for f in self.functions.iter_mut().flatten() {
            for b in &mut f.blocks {
                b.insts.retain(|i| !folded(i));
            }
        }
    }

    pub fn const_u32(&self, id: u32) -> Option<u32> {
        match &self.constant(id)?.val {
            SpvConst::Bool(b) => Some(u32::from(*b)),
            SpvConst::Scalar(v) => Some(*v),
            SpvConst::Scalar64(v) => u32::try_from(*v).ok(),
            SpvConst::Words(ws) => match ws[..] {
                [w] => Some(w),
                _ => None,
            },
            SpvConst::Null => Some(0),
            _ => None,
        }
    }

    pub fn matrix_shape(&self, ty: u32) -> Result<(usize, usize), CompileError> {
        let column = match self.ty(ty) {
            Some(&SpvType::Matrix { column, count }) => Some((count, self.ty(column))),
            _ => None,
        };
        match column {
            Some((columns, Some(&SpvType::Vector { count: rows, .. }))) => {
                Ok((columns as usize, rows as usize))
            }
            _ => Err(CompileError::new(format!(
                "type {ty} is no matrix of vectors"
            ))),
        }
    }

    pub fn components(&self, ty: u32) -> Result<usize, CompileError> {
        let fits = |n: Option<usize>| {
            n.filter(|&n| n <= MOST)
                .ok_or_else(|| CompileError::new(format!("type {ty} holds too much")))
        };
        let many = |n: u32, of: usize| fits((n as usize).checked_mul(of));
        match self.ty(ty) {
            Some(SpvType::Void) => Ok(0),
            // An 8- or 16-bit value lives in the low bits of a dword.
            Some(
                SpvType::Bool
                | SpvType::Int {
                    bits: 8 | 16 | 32, ..
                }
                | SpvType::Float {
                    bits: 8 | 16 | 32, ..
                },
            ) => Ok(1),
            Some(
                SpvType::Int { bits: 64, .. }
                | SpvType::Float { bits: 64, .. }
                | SpvType::Pointer {
                    storage: spv::STORAGE_PHYSICALSTORAGEBUFFER,
                    ..
                },
            ) => Ok(2),
            Some(&SpvType::Vector { elem, count }) => many(count, self.components(elem)?),
            Some(&SpvType::Matrix { column, count }) => many(count, self.components(column)?),
            Some(&SpvType::Array { elem, len_const }) => {
                let len = self
                    .const_u32(len_const)
                    .ok_or_else(|| CompileError::new("array length is not a constant"))?;
                many(len, self.components(elem)?)
            }
            Some(SpvType::Struct { fields }) => fields.iter().try_fold(0usize, |held, &f| {
                fits(held.checked_add(self.components(f)?))
            }),
            Some(SpvType::CoopMatrix { .. }) => {
                Ok(self.coop(ty)?.map_or(0, |_| self.wave.matrix_elems()))
            }
            other => Err(CompileError::new(format!(
                "no value of type {ty} is taken: {other:?}"
            ))),
        }
    }

    pub fn member_lay(&self, struct_ty: u32, idx: u32) -> Lay {
        let dec = self.member_decorations.get(&(struct_ty, idx));
        let matrix = dec.and_then(|d| {
            Some(MatrixLay {
                stride: d.matrix_stride?,
                row_major: d.row_major,
            })
        });
        Lay { matrix, step: None }
    }

    pub fn stride_into(&self, ty: u32, lay: Lay) -> Result<ElemStride, CompileError> {
        match self.ty(ty) {
            Some(&(SpvType::Array { elem, .. } | SpvType::RuntimeArray { elem })) => {
                Ok(ElemStride {
                    stride: self.array_stride(ty, elem)?,
                    elem_ty: elem,
                    lay,
                })
            }
            Some(&SpvType::Matrix { column, .. }) => match lay.matrix {
                Some(MatrixLay {
                    stride,
                    row_major: true,
                }) => {
                    let scalar = self.stride_into(column, Lay::default())?.stride;
                    let rows = Lay {
                        matrix: None,
                        step: Some(stride),
                    };
                    Ok(ElemStride {
                        stride: scalar,
                        elem_ty: column,
                        lay: rows,
                    })
                }
                Some(MatrixLay { stride, .. }) => Ok(ElemStride {
                    stride,
                    elem_ty: column,
                    lay: Lay::default(),
                }),
                None => Ok(ElemStride {
                    stride: self.type_size_bytes(column)?,
                    elem_ty: column,
                    lay: Lay::default(),
                }),
            },
            Some(&SpvType::Vector { elem, .. }) => {
                let scalar = self.type_size_bytes(elem)?;
                Ok(ElemStride {
                    stride: lay.step.unwrap_or(scalar),
                    elem_ty: elem,
                    lay: Lay::default(),
                })
            }
            other => Err(CompileError::new(format!(
                "cannot index into type {ty}: {other:?}"
            ))),
        }
    }

    pub fn leaves(
        &self,
        ty: u32,
        lay: Lay,
        at: u32,
        out: &mut Vec<Leaf>,
    ) -> Result<(), CompileError> {
        let past = |at: u32, by: u32| {
            at.checked_add(by).ok_or_else(|| {
                CompileError::new(format!("type {ty} lies past what an offset holds"))
            })
        };
        let each = |n: u32, out: &mut Vec<Leaf>| {
            let ElemStride {
                stride,
                elem_ty: of,
                lay: within,
            } = self.stride_into(ty, lay)?;
            let mut at = at;
            for _ in 0..n {
                self.leaves(of, within, at, out)?;
                at = past(at, stride)?;
            }
            Ok(())
        };
        match self.ty(ty) {
            Some(SpvType::Struct { fields }) => {
                for (i, &field) in (0..).zip(fields) {
                    let at = past(at, self.member_offset(ty, i)?)?;
                    self.leaves(field, self.member_lay(ty, i), at, out)?;
                }
                Ok(())
            }
            Some(&SpvType::Array { len_const, .. }) => {
                let len = self
                    .const_u32(len_const)
                    .ok_or_else(|| CompileError::new("array length is not a constant"))?;
                each(len, out)
            }
            Some(&SpvType::Matrix { count, .. }) => each(count, out),
            Some(&SpvType::Vector { count, .. }) => {
                let ElemStride {
                    stride,
                    elem_ty: elem,
                    ..
                } = self.stride_into(ty, lay)?;
                self.components(ty)?;
                let elem_size = self.type_size_bytes(elem)?;
                let elem_words = elem_size / 4;
                if elem_words <= 1 {
                    out.push(Leaf {
                        offset: at,
                        count,
                        size: elem_size,
                        stride,
                    });
                } else if stride == elem_size {
                    out.push(Leaf {
                        offset: at,
                        count: count * elem_words,
                        size: 4,
                        stride: 4,
                    });
                } else {
                    for k in 0..count {
                        out.push(Leaf {
                            offset: past(at, k * stride)?,
                            count: elem_words,
                            size: 4,
                            stride: 4,
                        });
                    }
                }
                Ok(())
            }
            _ => {
                let comps = self.components(ty)? as u32;
                let size = self.type_size_bytes(ty)?;
                out.push(Leaf {
                    offset: at,
                    count: comps,
                    size: size / comps.max(1),
                    stride: size / comps.max(1),
                });
                Ok(())
            }
        }
    }

    pub fn type_size_bytes(&self, ty_id: u32) -> Result<u32, CompileError> {
        self.size_laid(ty_id, Lay::default())
    }

    fn size_laid(&self, ty_id: u32, lay: Lay) -> Result<u32, CompileError> {
        let times = |a: u32, b: u32| {
            a.checked_mul(b)
                .ok_or_else(|| CompileError::new(format!("type {ty_id} is too large")))
        };
        match self.ty(ty_id) {
            Some(SpvType::Bool) => Ok(4),
            Some(SpvType::Int { bits, .. } | SpvType::Float { bits, .. }) => Ok(bits / 8),
            Some(SpvType::Pointer {
                storage: spv::STORAGE_PHYSICALSTORAGEBUFFER,
                ..
            }) => Ok(8),
            Some(&SpvType::Vector { elem, count }) => times(self.type_size_bytes(elem)?, count),
            Some(&SpvType::Matrix { column, count }) => match lay.matrix {
                Some(MatrixLay {
                    stride,
                    row_major: true,
                }) => times(stride, self.matrix_shape(ty_id)?.1 as u32),
                Some(MatrixLay { stride, .. }) => times(stride, count),
                None => times(self.type_size_bytes(column)?, count),
            },
            Some(&SpvType::Array { elem, len_const }) => {
                let len = self
                    .const_u32(len_const)
                    .ok_or_else(|| CompileError::new("array length is not a constant u32"))?;
                let stride = match self.decoration(ty_id).and_then(|d| d.array_stride) {
                    Some(stride) => stride,
                    None => self.size_laid(elem, lay)?,
                };
                times(stride, len)
            }
            Some(SpvType::Struct { fields }) => {
                let mut end = 0u32;
                for (i, &fty) in (0..).zip(fields) {
                    let off = self
                        .member_decorations
                        .get(&(ty_id, i))
                        .and_then(|d| d.offset)
                        .unwrap_or(end);
                    let sz = self.size_laid(fty, self.member_lay(ty_id, i))?;
                    end =
                        end.max(off.checked_add(sz).ok_or_else(|| {
                            CompileError::new(format!("type {ty_id} is too large"))
                        })?);
                }
                Ok(end)
            }
            other => Err(CompileError::new(format!(
                "cannot compute byte size of type {ty_id}: {other:?}"
            ))),
        }
    }

    pub fn array_stride(&self, arr_ty: u32, elem_ty: u32) -> Result<u32, CompileError> {
        if let Some(s) = self.decoration(arr_ty).and_then(|d| d.array_stride) {
            return Ok(s);
        }
        self.type_size_bytes(elem_ty)
    }

    pub fn member_offset(&self, struct_ty: u32, idx: u32) -> Result<u32, CompileError> {
        if let Some(off) = self
            .member_decorations
            .get(&(struct_ty, idx))
            .and_then(|d| d.offset)
        {
            return Ok(off);
        }
        // Fallback for non-Block structs (e.g., Workgroup/Function structs): packed layout.
        if let Some(SpvType::Struct { fields }) = self.ty(struct_ty) {
            let mut off = 0u32;
            for &fty in fields.iter().take(idx as usize) {
                off += self.type_size_bytes(fty)?;
            }
            return Ok(off);
        }
        Err(CompileError::new(format!(
            "missing member offset for struct {struct_ty} field {idx}"
        )))
    }
}

impl RawModule {
    fn given(&self, id: u32, spec: &Spec) -> Option<u64> {
        spec.value(self.decorations.get(&id)?.spec_id?)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElemStride {
    pub stride: u32,
    pub elem_ty: u32,
    pub lay: Lay,
}

struct Compacted {
    module: SpvModule,
    spec_ops: Vec<SpvInst>,
    local_size_ids: Vec<(u32, [u32; 3])>,
}

fn compact(raw: RawModule) -> Result<Compacted, CompileError> {
    let mut id_map: BTreeMap<u32, u32> = BTreeMap::new();
    let mut record = |id: u32| -> Result<(), CompileError> {
        if id == 0 || id >= raw.bound {
            return Err(CompileError::new(format!(
                "spir-v id %{id} outside 1..{}",
                raw.bound
            )));
        }
        id_map.insert(id, 0);
        Ok(())
    };
    if let Some(id) = raw.glsl_std_450 {
        record(id)?;
    }
    for &id in raw.types.keys() {
        record(id)?;
    }
    for &id in raw.constants.keys() {
        record(id)?;
    }
    for id in raw.spec_ops.iter().filter_map(|i| i.result) {
        record(id)?;
    }
    for &id in raw.globals.keys() {
        record(id)?;
    }
    for (&id, f) in &raw.functions {
        record(id)?;
        for p in &f.params {
            record(p.id)?;
        }
        for b in &f.blocks {
            record(b.label)?;
            for inst in &b.insts {
                if let Some(r) = inst.result {
                    record(r)?;
                }
            }
        }
    }

    let mut next = 1u32;
    for dst in id_map.values_mut() {
        *dst = next;
        next += 1;
    }
    let id_count = next as usize;
    let remap = |id: u32| id_map.get(&id).copied().unwrap_or(0);

    let entry_points = raw
        .entry_points
        .into_iter()
        .map(|ep| EntryPoint {
            model: ep.model,
            func_id: remap(ep.func_id),
            name: ep.name,
            interface: ep.interface.into_iter().map(remap).collect(),
        })
        .collect();

    let mut local_sizes = vec![None; id_count];
    for (id, sz) in raw.local_sizes {
        let c = remap(id);
        if c != 0 {
            local_sizes[c as usize] = Some(sz);
        }
    }
    let mut exec_modes = vec![Vec::new(); id_count];
    for (id, ms) in raw.exec_modes {
        let c = remap(id);
        if c != 0 {
            exec_modes[c as usize] = ms;
        }
    }
    let mut decorations = vec![None; id_count];
    for (id, d) in raw.decorations {
        let c = remap(id);
        if c != 0 {
            decorations[c as usize] = Some(d);
        }
    }
    let mut member_decorations = BTreeMap::new();
    for ((id, member), d) in raw.member_decorations {
        let c = remap(id);
        if c != 0 {
            member_decorations.insert((c, member), d);
        }
    }
    let mut types = vec![None; id_count];
    for (id, t) in raw.types {
        let c = remap(id);
        types[c as usize] = Some(remap_type(t, remap));
    }
    let mut constants = vec![None; id_count];
    for (id, k) in raw.constants {
        let c = remap(id);
        let val = match k.val {
            SpvConst::Composite(es) => SpvConst::Composite(es.into_iter().map(remap).collect()),
            other => other,
        };
        constants[c as usize] = Some(Constant {
            ty: remap(k.ty),
            val,
        });
    }
    let mut globals = vec![None; id_count];
    for (id, g) in raw.globals {
        let c = remap(id);
        globals[c as usize] = Some(GlobalVar {
            id: c,
            ptr_ty: remap(g.ptr_ty),
            storage: g.storage,
            init: g.init.map(remap),
        });
    }
    let mut functions = vec![None; id_count];
    for (id, f) in raw.functions {
        let c = remap(id);
        let blocks = f
            .blocks
            .into_iter()
            .map(|b| SpvBlock {
                label: remap(b.label),
                insts: b
                    .insts
                    .into_iter()
                    .map(|mut inst| {
                        inst.ty = inst.ty.map(remap);
                        inst.result = inst.result.map(remap);
                        inst.map_id_operands(|w| *w = remap(*w));
                        inst
                    })
                    .collect(),
            })
            .collect();
        functions[c as usize] = Some(SpvFunc {
            id: c,
            ret_ty: remap(f.ret_ty),
            fn_ty: remap(f.fn_ty),
            params: (f.params.iter())
                .map(|p| Param {
                    id: remap(p.id),
                    ty: remap(p.ty),
                })
                .collect(),
            blocks,
        });
    }

    let remapped = |mut inst: SpvInst| {
        inst.ty = inst.ty.map(remap);
        inst.result = inst.result.map(remap);
        inst.map_id_operands(|w| *w = remap(*w));
        inst
    };
    let spec_ops = raw.spec_ops.into_iter().map(remapped).collect();
    let local_size_ids = (raw.local_size_ids.into_iter())
        .map(|(ep, sizes)| (remap(ep), sizes.map(remap)))
        .collect();
    let module = SpvModule {
        wave: raw.wave,
        version: raw.version,
        bound: raw.bound,
        id_count,
        glsl_std_450: raw.glsl_std_450.map(remap),
        entry_points,
        local_sizes,
        exec_modes,
        decorations,
        member_decorations,
        types,
        constants,
        globals,
        functions,
        names: (raw.names.into_iter())
            .map(|(name, id)| (name, remap(id)))
            .collect(),
        soft: OnceCell::new(),
    };
    Ok(Compacted {
        module,
        spec_ops,
        local_size_ids,
    })
}

fn remap_type(t: SpvType, remap: impl Fn(u32) -> u32) -> SpvType {
    match t {
        SpvType::Void
        | SpvType::Bool
        | SpvType::Int { .. }
        | SpvType::Float { .. }
        | SpvType::Sampler => t,
        SpvType::Vector { elem, count } => SpvType::Vector {
            elem: remap(elem),
            count,
        },
        SpvType::Matrix { column, count } => SpvType::Matrix {
            column: remap(column),
            count,
        },
        SpvType::Array { elem, len_const } => SpvType::Array {
            elem: remap(elem),
            len_const: remap(len_const),
        },
        SpvType::RuntimeArray { elem } => SpvType::RuntimeArray { elem: remap(elem) },
        SpvType::Struct { fields } => SpvType::Struct {
            fields: fields.into_iter().map(remap).collect(),
        },
        SpvType::Image {
            sampled_ty,
            dim,
            arrayed,
            ms,
        } => SpvType::Image {
            sampled_ty: remap(sampled_ty),
            dim,
            arrayed,
            ms,
        },
        SpvType::SampledImage { image } => SpvType::SampledImage {
            image: remap(image),
        },
        SpvType::Pointer { storage, pointee } => SpvType::Pointer {
            storage,
            pointee: remap(pointee),
        },
        SpvType::Function { ret, params } => SpvType::Function {
            ret: remap(ret),
            params: params.into_iter().map(remap).collect(),
        },
        SpvType::CoopMatrix {
            elem,
            scope,
            rows,
            columns,
            usage,
        } => SpvType::CoopMatrix {
            elem: remap(elem),
            scope: remap(scope),
            rows: remap(rows),
            columns: remap(columns),
            usage: remap(usage),
        },
    }
}

#[derive(Clone, Copy)]
struct Nest {
    deep: u8,
    parts: u32,
}

#[derive(Default)]
struct Nests {
    nest: BTreeMap<u32, Nest>,
    forward: Vec<u32>,
}

impl Nests {
    fn declared(&mut self, op: u16, ops: &[u32]) -> Result<(), CompileError> {
        let of = |at: core::ops::Range<usize>| ops.get(at).unwrap_or(&[]);
        let rest = |from: usize| ops.get(from..).unwrap_or(&[]);
        let (id, built_of) = match op {
            spv::OPTYPEFORWARDPOINTER => {
                self.forward.extend(ops.first());
                return Ok(());
            }
            spv::OPTYPEVOID
            | spv::OPTYPEBOOL
            | spv::OPTYPEINT
            | spv::OPTYPEFLOAT
            | spv::OPTYPESAMPLER => (0, [of(0..0), of(0..0)]),
            spv::OPTYPEVECTOR
            | spv::OPTYPEMATRIX
            | spv::OPTYPERUNTIMEARRAY
            | spv::OPTYPEIMAGE
            | spv::OPTYPESAMPLEDIMAGE => (0, [of(1..2), of(0..0)]),
            spv::OPTYPEARRAY => (0, [of(1..3), of(0..0)]),
            spv::OPTYPEPOINTER => (0, [of(2..3), of(0..0)]),
            spv::OPTYPECOOPERATIVEMATRIXKHR => (0, [of(1..6), of(0..0)]),
            spv::OPTYPESTRUCT | spv::OPTYPEFUNCTION => (0, [rest(1), of(0..0)]),
            spv::OPCONSTANTTRUE
            | spv::OPCONSTANTFALSE
            | spv::OPSPECCONSTANTTRUE
            | spv::OPSPECCONSTANTFALSE
            | spv::OPCONSTANT
            | spv::OPSPECCONSTANT
            | spv::OPSPECCONSTANTOP
            | spv::OPCONSTANTNULL
            | spv::OPUNDEF => (1, [of(0..1), of(0..0)]),
            spv::OPCONSTANTCOMPOSITE | spv::OPSPECCONSTANTCOMPOSITE => (1, [of(0..1), rest(2)]),
            _ => return Ok(()),
        };
        let id = need(ops, id)?;
        let pointer = op == spv::OPTYPEPOINTER;
        if self.nest.contains_key(&id) || (self.forward.contains(&id) && !pointer) {
            return Err(CompileError::new(format!("id {id} is declared twice")));
        }
        let mut within = Nest { deep: 0, parts: 1 };
        for &part in built_of.into_iter().flatten() {
            within = match self.nest.get(&part) {
                Some(of) => Nest {
                    deep: within.deep.max(of.deep),
                    parts: within.parts.saturating_add(of.parts),
                },
                None if self.forward.contains(&part) => within,
                None => {
                    return Err(CompileError::new(format!(
                        "id {id} is built of {part}, which nothing before it declares"
                    )));
                }
            };
        }
        let nest = match pointer {
            true => Some(Nest { deep: 0, parts: 1 }),
            false => within
                .deep
                .checked_add(1)
                .map(|deep| Nest { deep, ..within }),
        };
        let nest = nest.ok_or_else(|| CompileError::new(format!("id {id} nests too deep")))?;
        if nest.parts as usize > 4 * MOST {
            return Err(CompileError::new(format!("id {id} is built of too much")));
        }
        self.nest.insert(id, nest);
        Ok(())
    }
}

const MOST: usize = 1 << 21;

fn few(n: u32) -> Result<u32, CompileError> {
    match n {
        2..=4 => Ok(n),
        _ => Err(CompileError::new(format!("no vector or matrix is of {n}"))),
    }
}

fn need(ops: &[u32], idx: usize) -> Result<u32, CompileError> {
    ops.get(idx)
        .copied()
        .ok_or_else(|| CompileError::new(format!("spir-v operand {idx} missing")))
}

fn takes_its_operands(operands: &[u32]) -> bool {
    let takes = operands
        .get(1)
        .and_then(|&inst| spv_ops::glsl_std_450_operands(inst));
    takes.is_some_and(|n| operands.len() >= 2 + usize::from(n))
}

fn width(bits: u32, known: &[u32]) -> Result<u32, CompileError> {
    if known.contains(&bits) {
        Ok(bits)
    } else {
        Err(CompileError::new(format!("no scalar is {bits} bits wide")))
    }
}

fn decode_string_len(words: &[u32]) -> (String, usize) {
    let mut bytes = Vec::new();
    let mut consumed = 0;
    for &w in words {
        consumed += 1;
        for b in w.to_le_bytes() {
            if b == 0 {
                return (String::from_utf8_lossy(&bytes).into_owned(), consumed);
            }
            bytes.push(b);
        }
    }
    (String::from_utf8_lossy(&bytes).into_owned(), consumed)
}

fn decode_string(words: &[u32]) -> String {
    decode_string_len(words).0
}

fn apply_decoration(dec: &mut Decorations, kind: u32, args: &[u32]) {
    match kind {
        spv::DEC_DESCRIPTORSET => dec.descriptor_set = args.first().copied(),
        spv::DEC_BINDING => dec.binding = args.first().copied(),
        spv::DEC_BUILTIN => dec.builtin = args.first().copied(),
        spv::DEC_LOCATION => dec.location = args.first().copied(),
        spv::DEC_COMPONENT => dec.component = args.first().copied(),
        spv::DEC_INDEX => dec.index = args.first().copied(),
        spv::DEC_FLAT => dec.flat = true,
        spv::DEC_NOPERSPECTIVE => dec.no_perspective = true,
        spv::DEC_CENTROID => dec.centroid = true,
        spv::DEC_SAMPLE => dec.sample = true,
        spv::DEC_ARRAYSTRIDE => dec.array_stride = args.first().copied(),
        spv::DEC_OFFSET => dec.offset = args.first().copied(),
        spv::DEC_BLOCK => dec.block = true,
        spv::DEC_BUFFERBLOCK => dec.buffer_block = true,
        spv::DEC_COHERENT => dec.coherent = true,
        spv::DEC_NONWRITABLE => dec.non_writable = true,
        spv::DEC_NONUNIFORM => dec.non_uniform = true,
        spv::DEC_MATRIXSTRIDE => dec.matrix_stride = args.first().copied(),
        spv::DEC_ROWMAJOR => dec.row_major = true,
        spv::DEC_SPECID => dec.spec_id = args.first().copied(),
        spv::DEC_XFBBUFFER => dec.xfb_buffer = args.first().copied(),
        spv::DEC_XFBSTRIDE => dec.xfb_stride = args.first().copied(),
        spv::DEC_STREAM => dec.stream = args.first().copied(),
        spv::DEC_FPROUNDINGMODE => dec.fp_rounding = args.first().copied(),
        spv::DEC_SATURATEDTOLARGESTFLOAT8NORMALCONVERSIONEXT => dec.sat_float8 = true,
        _ => {}
    }
}

pub(crate) fn decode_fn_inst(
    op: u16,
    shape: OpShape,
    ops: &[u32],
) -> Result<SpvInst, CompileError> {
    let mut idx = 0usize;
    let ty = if shape.has_type {
        let t = *ops
            .get(idx)
            .ok_or_else(|| CompileError::new(format!("spir-v opcode {op} missing result type")))?;
        idx += 1;
        Some(t)
    } else {
        None
    };
    let result = if shape.has_result {
        let r = *ops
            .get(idx)
            .ok_or_else(|| CompileError::new(format!("spir-v opcode {op} missing result id")))?;
        idx += 1;
        Some(r)
    } else {
        None
    };
    Ok(SpvInst {
        opcode: op,
        ty,
        result,
        operands: ops[idx..].to_vec(),
    })
}

pub(crate) fn folds_in_a_body(op: u16) -> bool {
    matches!(
        op,
        spv::OPSCONVERT
            | spv::OPUCONVERT
            | spv::OPSNEGATE
            | spv::OPNOT
            | spv::OPIADD
            | spv::OPISUB
            | spv::OPIMUL
            | spv::OPUDIV
            | spv::OPSDIV
            | spv::OPUMOD
            | spv::OPSREM
            | spv::OPSMOD
            | spv::OPSHIFTRIGHTLOGICAL
            | spv::OPSHIFTRIGHTARITHMETIC
            | spv::OPSHIFTLEFTLOGICAL
            | spv::OPBITWISEOR
            | spv::OPBITWISEXOR
            | spv::OPBITWISEAND
            | spv::OPLOGICALOR
            | spv::OPLOGICALAND
            | spv::OPLOGICALNOT
            | spv::OPLOGICALEQUAL
            | spv::OPLOGICALNOTEQUAL
            | spv::OPSELECT
            | spv::OPIEQUAL
            | spv::OPINOTEQUAL
            | spv::OPULESSTHAN
            | spv::OPSLESSTHAN
            | spv::OPUGREATERTHAN
            | spv::OPSGREATERTHAN
            | spv::OPULESSTHANEQUAL
            | spv::OPSLESSTHANEQUAL
            | spv::OPUGREATERTHANEQUAL
            | spv::OPSGREATERTHANEQUAL
            | spv::OPCOOPERATIVEMATRIXLENGTHKHR
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(op: u16, operands: &[u32]) -> Vec<u32> {
        let mut w = Vec::with_capacity(1 + operands.len());
        w.push((((1 + operands.len()) as u32) << 16) | u32::from(op));
        w.extend_from_slice(operands);
        w
    }

    fn module_with_fn(bound: u32, globals: &[Vec<u32>], body: &[Vec<u32>]) -> Vec<u32> {
        let mut words = vec![spv::SPIRV_MAGIC, 0x0001_0500, 0, bound, 0];
        for g in globals {
            words.extend_from_slice(g);
        }
        for b in body {
            words.extend_from_slice(b);
        }
        words
    }

    fn refusal(bound: u32, globals: &[Vec<u32>]) -> String {
        let words = module_with_fn(bound, globals, &[]);
        let parsed = SpvModule::parse(&words, &Spec::default(), WaveSize::W32);
        parsed.map(drop).map_err(|e| e.msg).unwrap_err()
    }

    #[test]
    fn an_instruction_short_of_its_operands_is_refused() {
        let no_count = refusal(8, &[inst(spv::OPTYPEVECTOR, &[1, 2])]);
        assert_eq!(no_count, "OpTypeVector is short of operands");
        let no_value = refusal(8, &[inst(spv::OPCONSTANT, &[1, 2])]);
        assert_eq!(no_value, "OpConstant is short of operands");
        let half_a_pair = [
            inst(spv::OPFUNCTION, &[1, 2, 0, 3]),
            inst(spv::OPLABEL, &[4]),
            inst(spv::OPPHI, &[5, 6, 7]),
        ];
        assert_eq!(refusal(8, &half_a_pair), "OpPhi is short of operands");
    }

    #[test]
    fn a_scalar_of_an_unknown_width_is_refused() {
        let wide = refusal(8, &[inst(spv::OPTYPEINT, &[1, 33, 0])]);
        assert_eq!(wide, "no scalar is 33 bits wide");
        let none = refusal(8, &[inst(spv::OPTYPEFLOAT, &[1, 0])]);
        assert_eq!(none, "no scalar is 0 bits wide");
    }

    #[test]
    fn a_type_is_built_of_what_is_declared_before_it() {
        let int = inst(spv::OPTYPEINT, &[1, 32, 0]);
        let itself = [int.clone(), inst(spv::OPTYPESTRUCT, &[2, 1, 2])];
        assert_eq!(
            refusal(8, &itself),
            "id 2 is built of 2, which nothing before it declares"
        );
        let again = [
            int.clone(),
            inst(spv::OPTYPERUNTIMEARRAY, &[2, 1]),
            inst(spv::OPTYPESTRUCT, &[1, 2]),
        ];
        assert_eq!(refusal(8, &again), "id 1 is declared twice");
        let of_itself = [int.clone(), inst(spv::OPCONSTANTCOMPOSITE, &[1, 2, 2])];
        assert_eq!(
            refusal(8, &of_itself),
            "id 2 is built of 2, which nothing before it declares"
        );
        let mut nested = Vec::from([int.clone()]);
        nested.extend((2..=256).map(|id| inst(spv::OPTYPERUNTIMEARRAY, &[id, id - 1])));
        assert_eq!(refusal(300, &nested), "id 256 nests too deep");
    }

    #[test]
    fn a_type_is_built_of_parts_that_can_be_walked() {
        let mut doubled = Vec::from([inst(spv::OPTYPESTRUCT, &[1])]);
        doubled.extend((2..=24).map(|id| inst(spv::OPTYPESTRUCT, &[id, id - 1, id - 1])));
        assert_eq!(refusal(32, &doubled), "id 24 is built of too much");
    }

    #[test]
    fn a_structure_holds_a_pointer_declared_ahead_of_it() {
        let list = [
            inst(
                spv::OPTYPEFORWARDPOINTER,
                &[1, spv::STORAGE_PHYSICALSTORAGEBUFFER],
            ),
            inst(spv::OPTYPESTRUCT, &[2, 1]),
            inst(
                spv::OPTYPEPOINTER,
                &[1, spv::STORAGE_PHYSICALSTORAGEBUFFER, 2],
            ),
        ];
        let m = SpvModule::parse(
            &module_with_fn(8, &list, &[]),
            &Spec::default(),
            WaveSize::W32,
        )
        .unwrap();
        assert_eq!(m.types.iter().flatten().count(), 2);
        let no_pointer = [
            inst(
                spv::OPTYPEFORWARDPOINTER,
                &[1, spv::STORAGE_PHYSICALSTORAGEBUFFER],
            ),
            inst(spv::OPTYPESTRUCT, &[1, 1]),
        ];
        assert_eq!(refusal(8, &no_pointer), "id 1 is declared twice");
    }

    #[test]
    fn a_vector_or_a_matrix_is_of_two_to_four() {
        let float = inst(spv::OPTYPEFLOAT, &[1, 32]);
        let none = [float.clone(), inst(spv::OPTYPEVECTOR, &[2, 1, 0])];
        assert_eq!(refusal(8, &none), "no vector or matrix is of 0");
        let many = [
            float,
            inst(spv::OPTYPEVECTOR, &[2, 1, 4]),
            inst(spv::OPTYPEMATRIX, &[3, 2, 5]),
        ];
        assert_eq!(refusal(8, &many), "no vector or matrix is of 5");
    }

    #[test]
    fn compaction_preserves_literal_operands_from_grammar() {
        // Choose raw ids that also collide with literal values used below (e.g. 12 and 16)
        // so mistaking any literal for an id either remaps it to a different id or zeroes it.
        const VOID_TY: u32 = 10;
        const FN_TY: u32 = 11;
        const U32_TY: u32 = 12;
        const PTR_TY: u32 = 13;
        const IMG_TY: u32 = 14;
        const SAMP_IMG_TY: u32 = 15;
        const VEC4_TY: u32 = 16;
        const VAR_DST: u32 = 20;
        const VAR_SRC: u32 = 21;
        const SCOPE_A: u32 = 22;
        const SCOPE_B: u32 = 23;
        const IMG_VAL: u32 = 24;
        const COORD: u32 = 25;
        const COMP: u32 = 26;
        const DX: u32 = 27;
        const DY: u32 = 28;
        const CONST_OFF: u32 = 29;
        const VAL: u32 = 30;
        const CLUSTER_SZ: u32 = 31;
        const FUNC: u32 = 40;
        const ENTRY: u32 = 41;
        const RES_GATHER: u32 = 50;
        const RES_GROUP: u32 = 51;

        let copy_mask1 = spv::MEM_ACCESS_ALIGNED | spv::MEM_ACCESS_MAKEPOINTERAVAILABLE;
        let copy_align1 = 16;
        let copy_mask2 = spv::MEM_ACCESS_ALIGNED | spv::MEM_ACCESS_MAKEPOINTERVISIBLE;
        let copy_align2 = 4;
        let gather_mask = spv::IMAGE_OPERANDS_GRAD | spv::IMAGE_OPERANDS_CONSTOFFSET;
        let group_op = spv::GROUP_OP_CLUSTEREDREDUCE;

        let words = module_with_fn(
            64,
            &[
                inst(spv::OPTYPEVOID, &[VOID_TY]),
                inst(spv::OPTYPEFUNCTION, &[FN_TY, VOID_TY]),
                inst(spv::OPTYPEINT, &[U32_TY, 32, 0]),
                inst(spv::OPTYPEPOINTER, &[PTR_TY, spv::STORAGE_FUNCTION, U32_TY]),
                inst(
                    spv::OPTYPEIMAGE,
                    &[IMG_TY, U32_TY, spv::DIM_2D, 0, 0, 0, 1, 0],
                ),
                inst(spv::OPTYPESAMPLEDIMAGE, &[SAMP_IMG_TY, IMG_TY]),
                inst(spv::OPTYPEVECTOR, &[VEC4_TY, U32_TY, 4]),
                inst(spv::OPCONSTANT, &[U32_TY, SCOPE_A, spv::SCOPE_SUBGROUP]),
                inst(spv::OPCONSTANT, &[U32_TY, SCOPE_B, spv::SCOPE_WORKGROUP]),
                inst(spv::OPCONSTANT, &[U32_TY, COORD, 1]),
                inst(spv::OPCONSTANT, &[U32_TY, COMP, 0]),
                inst(spv::OPCONSTANT, &[U32_TY, DX, 2]),
                inst(spv::OPCONSTANT, &[U32_TY, DY, 3]),
                inst(spv::OPCONSTANT, &[U32_TY, CONST_OFF, 4]),
                inst(spv::OPCONSTANT, &[U32_TY, VAL, 5]),
                inst(spv::OPCONSTANT, &[U32_TY, CLUSTER_SZ, 8]),
                inst(spv::OPVARIABLE, &[PTR_TY, VAR_DST, spv::STORAGE_PRIVATE]),
                inst(spv::OPVARIABLE, &[PTR_TY, VAR_SRC, spv::STORAGE_PRIVATE]),
                inst(
                    spv::OPVARIABLE,
                    &[SAMP_IMG_TY, IMG_VAL, spv::STORAGE_UNIFORMCONSTANT],
                ),
            ],
            &[
                inst(spv::OPFUNCTION, &[VOID_TY, FUNC, 0, FN_TY]),
                inst(spv::OPLABEL, &[ENTRY]),
                inst(
                    spv::OPCOPYMEMORY,
                    &[
                        VAR_DST,
                        VAR_SRC,
                        copy_mask1,
                        copy_align1,
                        SCOPE_A,
                        copy_mask2,
                        copy_align2,
                        SCOPE_B,
                    ],
                ),
                inst(
                    spv::OPIMAGEGATHER,
                    &[
                        VEC4_TY,
                        RES_GATHER,
                        IMG_VAL,
                        COORD,
                        COMP,
                        gather_mask,
                        DX,
                        DY,
                        CONST_OFF,
                    ],
                ),
                inst(
                    spv::OPGROUPNONUNIFORMIADD,
                    &[U32_TY, RES_GROUP, SCOPE_A, group_op, VAL, CLUSTER_SZ],
                ),
                inst(spv::OPRETURN, &[]),
                inst(spv::OPFUNCTIONEND, &[]),
            ],
        );

        let m = SpvModule::parse(&words, &Spec::default(), WaveSize::W32).unwrap();
        // Compact ids preserve ascending raw-id order starting at 1.
        let raw_ids = [
            VOID_TY,
            FN_TY,
            U32_TY,
            PTR_TY,
            IMG_TY,
            SAMP_IMG_TY,
            VEC4_TY,
            VAR_DST,
            VAR_SRC,
            SCOPE_A,
            SCOPE_B,
            IMG_VAL,
            COORD,
            COMP,
            DX,
            DY,
            CONST_OFF,
            VAL,
            CLUSTER_SZ,
            FUNC,
            ENTRY,
            RES_GATHER,
            RES_GROUP,
        ];
        let compact = |raw: u32| (raw_ids.iter().position(|&x| x == raw).unwrap() + 1) as u32;

        let func = m.function(compact(FUNC)).unwrap();
        let insts = &func.blocks[0].insts;

        // OpCopyMemory: no result/type; masks and alignments untouched, pointers and scopes remapped.
        let copy = &insts[0];
        assert_eq!(copy.opcode, spv::OPCOPYMEMORY);
        assert_eq!(copy.ty, None);
        assert_eq!(copy.result, None);
        assert_eq!(
            copy.operands,
            vec![
                compact(VAR_DST),
                compact(VAR_SRC),
                copy_mask1,
                copy_align1,
                compact(SCOPE_A),
                copy_mask2,
                copy_align2,
                compact(SCOPE_B),
            ]
        );
        let mut copy_ids = Vec::new();
        copy.visit_id_operands(|id| copy_ids.push(id));
        assert_eq!(
            copy_ids,
            vec![
                compact(VAR_DST),
                compact(VAR_SRC),
                compact(SCOPE_A),
                compact(SCOPE_B)
            ]
        );

        // OpImageGather: ImageOperands mask (12, colliding with U32_TY) untouched; all ids remapped.
        let gather = &insts[1];
        assert_eq!(gather.opcode, spv::OPIMAGEGATHER);
        assert_eq!(gather.ty, Some(compact(VEC4_TY)));
        assert_eq!(gather.result, Some(compact(RES_GATHER)));
        assert_eq!(
            gather.operands,
            vec![
                compact(IMG_VAL),
                compact(COORD),
                compact(COMP),
                gather_mask,
                compact(DX),
                compact(DY),
                compact(CONST_OFF),
            ]
        );
        let mut gather_ids = Vec::new();
        gather.visit_id_operands(|id| gather_ids.push(id));
        assert_eq!(
            gather_ids,
            vec![
                compact(IMG_VAL),
                compact(COORD),
                compact(COMP),
                compact(DX),
                compact(DY),
                compact(CONST_OFF),
            ]
        );

        // OpGroupNonUniformIAdd: GroupOperation literal untouched; IdScope, Value, ClusterSize remapped.
        let group = &insts[2];
        assert_eq!(group.opcode, spv::OPGROUPNONUNIFORMIADD);
        assert_eq!(group.ty, Some(compact(U32_TY)));
        assert_eq!(group.result, Some(compact(RES_GROUP)));
        assert_eq!(
            group.operands,
            vec![
                compact(SCOPE_A),
                group_op,
                compact(VAL),
                compact(CLUSTER_SZ),
            ]
        );
        let mut group_ids = Vec::new();
        group.visit_id_operands(|id| group_ids.push(id));
        assert_eq!(
            group_ids,
            vec![compact(SCOPE_A), compact(VAL), compact(CLUSTER_SZ)]
        );
    }

    #[test]
    fn unknown_opcode_and_unsupported_extinst_set_are_refused() {
        const UNKNOWN_OP: u16 = 0xfffe;
        let mod_unknown = module_with_fn(10, &[inst(UNKNOWN_OP, &[1, 2])], &[]);
        let err = SpvModule::parse(&mod_unknown, &Spec::default(), WaveSize::W32).unwrap_err();
        assert!(
            err.msg.contains("65534"),
            "expected opcode in error, got: {}",
            err.msg
        );

        let fn_unknown = module_with_fn(
            10,
            &[
                inst(spv::OPTYPEVOID, &[1]),
                inst(spv::OPTYPEFUNCTION, &[2, 1]),
            ],
            &[
                inst(spv::OPFUNCTION, &[1, 3, 0, 2]),
                inst(spv::OPLABEL, &[4]),
                inst(UNKNOWN_OP, &[1, 5]),
                inst(spv::OPRETURN, &[]),
                inst(spv::OPFUNCTIONEND, &[]),
            ],
        );
        let err = SpvModule::parse(&fn_unknown, &Spec::default(), WaveSize::W32).unwrap_err();
        assert!(
            err.msg.contains("65534"),
            "expected opcode in error, got: {}",
            err.msg
        );

        // OpExtInstImport "OpenCL.std" followed by OpExtInst in a function must be refused.
        let opencl = [
            u32::from_le_bytes(*b"Open"),
            u32::from_le_bytes(*b"CL.s"),
            u32::from_le_bytes(*b"td\0\0"),
        ];
        let mut import_ops = vec![5];
        import_ops.extend_from_slice(&opencl);
        let bad_ext = module_with_fn(
            16,
            &[
                inst(spv::OPEXTINSTIMPORT, &import_ops),
                inst(spv::OPTYPEVOID, &[1]),
                inst(spv::OPTYPEFUNCTION, &[2, 1]),
                inst(spv::OPTYPEINT, &[6, 32, 0]),
            ],
            &[
                inst(spv::OPFUNCTION, &[1, 3, 0, 2]),
                inst(spv::OPLABEL, &[4]),
                inst(spv::OPEXTINST, &[6, 7, 5, 1, 6]),
                inst(spv::OPRETURN, &[]),
                inst(spv::OPFUNCTIONEND, &[]),
            ],
        );
        let err = SpvModule::parse(&bad_ext, &Spec::default(), WaveSize::W32).unwrap_err();
        assert!(
            err.msg.contains("OpExtInst"),
            "expected OpExtInst rejection, got: {}",
            err.msg
        );
    }
}
