use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

use crate::record::CompileError;
use crate::spirv_defs as spv;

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
    pub array_stride: Option<u32>,
    pub offset: Option<u32>,
    pub block: bool,
    pub buffer_block: bool,
    pub coherent: bool,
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
    },
    Vector {
        elem: u32,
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
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpvConst {
    Bool(bool),
    Scalar(u32),
    Scalar64(u64),
    Composite(Vec<u32>),
    Null,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constant {
    pub ty: u32,
    pub val: SpvConst,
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

macro_rules! each_id_operand {
    ($inst:expr, $f:expr, $iter:ident) => {{
        let mut f = $f;
        let op = $inst.opcode;
        for (i, w) in $inst.operands.$iter().enumerate() {
            let is_id = match op {
                spv::OPNOP
                | spv::OPUNDEF
                | spv::OPRETURN
                | spv::OPKILL
                | spv::OPTERMINATEINVOCATION
                | spv::OPDEMOTETOHELPERINVOCATION
                | spv::OPUNREACHABLE => false,
                spv::OPVARIABLE => i == 1,
                spv::OPCOMPOSITEEXTRACT
                | spv::OPARRAYLENGTH
                | spv::OPSELECTIONMERGE
                | spv::OPBRANCH
                | spv::OPLOAD => i == 0,
                spv::OPCOMPOSITEINSERT | spv::OPVECTORSHUFFLE | spv::OPLOOPMERGE | spv::OPSTORE => {
                    i < 2
                }
                spv::OPBRANCHCONDITIONAL => i < 3,
                spv::OPEXTINST => i != 1,
                spv::OPSWITCH => i < 2 || i % 2 == 1,
                spv::OPIMAGEREAD
                | spv::OPIMAGEFETCH
                | spv::OPIMAGESAMPLEIMPLICITLOD
                | spv::OPIMAGESAMPLEEXPLICITLOD
                | spv::OPIMAGESAMPLEPROJIMPLICITLOD => i != 2,
                spv::OPIMAGEWRITE => i != 3,
                _ => true,
            };
            if is_id {
                f(w);
            }
        }
    }};
}

impl SpvInst {
    pub fn visit_id_operands(&self, mut f: impl FnMut(u32)) {
        each_id_operand!(self, |w: &u32| f(*w), iter);
    }

    pub fn map_id_operands(&mut self, f: impl FnMut(&mut u32)) {
        each_id_operand!(self, f, iter_mut);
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
    pub blocks: Vec<SpvBlock>,
}

#[derive(Debug, Clone)]
pub struct SpvModule {
    pub version: u32,
    pub bound: u32,
    /// Number of compact id slots (`0` is unused; valid ids are `1..id_count`).
    pub id_count: usize,
    pub glsl_std_450: Option<u32>,
    pub entry_points: Vec<EntryPoint>,
    pub local_sizes: Vec<Option<[u32; 3]>>,
    pub exec_modes: Vec<Vec<u32>>,
    pub decorations: Vec<Option<Decorations>>,
    pub member_decorations: BTreeMap<(u32, u32), Decorations>,
    pub types: Vec<Option<SpvType>>,
    pub constants: Vec<Option<Constant>>,
    pub globals: Vec<Option<GlobalVar>>,
    pub functions: Vec<Option<SpvFunc>>,
}

struct RawModule {
    version: u32,
    bound: u32,
    glsl_std_450: Option<u32>,
    entry_points: Vec<EntryPoint>,
    local_sizes: BTreeMap<u32, [u32; 3]>,
    exec_modes: BTreeMap<u32, Vec<u32>>,
    decorations: BTreeMap<u32, Decorations>,
    member_decorations: BTreeMap<(u32, u32), Decorations>,
    types: BTreeMap<u32, SpvType>,
    constants: BTreeMap<u32, Constant>,
    globals: BTreeMap<u32, GlobalVar>,
    functions: BTreeMap<u32, SpvFunc>,
}

impl SpvModule {
    pub fn parse(words: &[u32]) -> Result<Self, CompileError> {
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
        };

        let mut cur_fn: Option<SpvFunc> = None;
        let mut cur_blk: Option<SpvBlock> = None;
        let mut local_size_ids: Vec<(u32, [u32; 3])> = Vec::new();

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
                    spv::OPFUNCTIONPARAMETER => {}
                    _ => {
                        let blk = cur_blk.as_mut().ok_or_else(|| {
                            CompileError::new(format!("instruction {op} outside basic block"))
                        })?;
                        let inst = decode_fn_inst(op, ops)?;
                        blk.insts.push(inst);
                    }
                }
                continue;
            }

            match op {
                spv::OPEXTINSTIMPORT => {
                    if ops.len() >= 2 {
                        let id = ops[0];
                        let name = decode_string(&ops[1..]);
                        if name == "GLSL.std.450" {
                            m.glsl_std_450 = Some(id);
                        }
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
                spv::OPEXECUTIONMODE => {
                    if ops.len() >= 2 {
                        m.exec_modes.entry(ops[0]).or_default().push(ops[1]);
                    }
                    if ops.len() >= 5 && ops[1] == spv::EXEC_MODE_LOCALSIZE {
                        m.local_sizes.insert(ops[0], [ops[2], ops[3], ops[4]]);
                    } else if ops.len() >= 5 && ops[1] == spv::EXEC_MODE_LOCALSIZEID {
                        local_size_ids.push((ops[0], [ops[2], ops[3], ops[4]]));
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
                            bits: need(ops, 1)?,
                            signed: need(ops, 2)? != 0,
                        },
                    );
                }
                spv::OPTYPEFLOAT => {
                    m.types.insert(
                        need(ops, 0)?,
                        SpvType::Float {
                            bits: need(ops, 1)?,
                        },
                    );
                }
                spv::OPTYPEVECTOR => {
                    m.types.insert(
                        need(ops, 0)?,
                        SpvType::Vector {
                            elem: need(ops, 1)?,
                            count: need(ops, 2)?,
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
                    m.types.insert(
                        id,
                        SpvType::Image {
                            sampled_ty,
                            dim,
                            arrayed,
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
                spv::OPCONSTANTTRUE => {
                    let ty = need(ops, 0)?;
                    let id = need(ops, 1)?;
                    m.constants.insert(
                        id,
                        Constant {
                            ty,
                            val: SpvConst::Bool(true),
                        },
                    );
                }
                spv::OPCONSTANTFALSE => {
                    let ty = need(ops, 0)?;
                    let id = need(ops, 1)?;
                    m.constants.insert(
                        id,
                        Constant {
                            ty,
                            val: SpvConst::Bool(false),
                        },
                    );
                }
                spv::OPCONSTANT => {
                    let ty = need(ops, 0)?;
                    let id = need(ops, 1)?;
                    let val = if ops.len() >= 4 {
                        SpvConst::Scalar64((ops[2] as u64) | ((ops[3] as u64) << 32))
                    } else {
                        SpvConst::Scalar(need(ops, 2)?)
                    };
                    m.constants.insert(id, Constant { ty, val });
                }
                spv::OPCONSTANTCOMPOSITE => {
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
                        blocks: Vec::new(),
                    });
                }
                _ => {
                    // Metadata/debug/capability/memory-model ops ignored safely.
                }
            }
        }

        for (ep, [x, y, z]) in local_size_ids {
            let get_u32 = |id: u32| -> Result<u32, CompileError> {
                match m.constants.get(&id).map(|c| &c.val) {
                    Some(SpvConst::Scalar(v)) => Ok(*v),
                    _ => Err(CompileError::new(
                        "LocalSizeId operand is not a scalar constant",
                    )),
                }
            };
            m.local_sizes
                .insert(ep, [get_u32(x)?, get_u32(y)?, get_u32(z)?]);
        }

        if cur_fn.is_some() {
            return Err(CompileError::new("unterminated OpFunction in spir-v"));
        }
        compact(m)
    }

    pub fn local_size(&self, id: u32) -> Option<[u32; 3]> {
        self.local_sizes.get(id as usize).copied().flatten()
    }

    pub fn exec_modes(&self, id: u32) -> &[u32] {
        self.exec_modes.get(id as usize).map_or(&[], Vec::as_slice)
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

    pub fn global(&self, id: u32) -> Option<&GlobalVar> {
        self.globals.get(id as usize).and_then(Option::as_ref)
    }

    pub fn function(&self, id: u32) -> Option<&SpvFunc> {
        self.functions.get(id as usize).and_then(Option::as_ref)
    }

    pub fn const_u32(&self, id: u32) -> Option<u32> {
        match &self.constant(id)?.val {
            SpvConst::Scalar(v) => Some(*v),
            SpvConst::Null => Some(0),
            _ => None,
        }
    }

    pub fn type_size_bytes(&self, ty_id: u32) -> Result<u32, CompileError> {
        match self.ty(ty_id) {
            Some(SpvType::Bool) => Ok(4),
            Some(SpvType::Int { bits, .. } | SpvType::Float { bits }) => Ok(bits / 8),
            Some(SpvType::Vector { elem, count }) => Ok(self.type_size_bytes(*elem)? * count),
            Some(SpvType::Array { elem, len_const }) => {
                let len = self
                    .const_u32(*len_const)
                    .ok_or_else(|| CompileError::new("array length is not a constant u32"))?;
                let stride = self
                    .decoration(ty_id)
                    .and_then(|d| d.array_stride)
                    .unwrap_or(self.type_size_bytes(*elem)?);
                stride
                    .checked_mul(len)
                    .ok_or_else(|| CompileError::new("array size overflow"))
            }
            Some(SpvType::Struct { fields }) => {
                let mut end = 0u32;
                for (i, &fty) in fields.iter().enumerate() {
                    let off = self
                        .member_decorations
                        .get(&(ty_id, i as u32))
                        .and_then(|d| d.offset)
                        .unwrap_or(end);
                    let sz = self.type_size_bytes(fty)?;
                    end = end.max(off + sz);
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

fn compact(raw: RawModule) -> Result<SpvModule, CompileError> {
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
    for &id in raw.globals.keys() {
        record(id)?;
    }
    for (&id, f) in &raw.functions {
        record(id)?;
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
            blocks,
        });
    }

    Ok(SpvModule {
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
        } => SpvType::Image {
            sampled_ty: remap(sampled_ty),
            dim,
            arrayed,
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
    }
}

fn need(ops: &[u32], idx: usize) -> Result<u32, CompileError> {
    ops.get(idx)
        .copied()
        .ok_or_else(|| CompileError::new(format!("spir-v operand {idx} missing")))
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
        spv::DEC_ARRAYSTRIDE => dec.array_stride = args.first().copied(),
        spv::DEC_OFFSET => dec.offset = args.first().copied(),
        spv::DEC_BLOCK => dec.block = true,
        spv::DEC_BUFFERBLOCK => dec.buffer_block = true,
        spv::DEC_COHERENT => dec.coherent = true,
        _ => {}
    }
}

fn decode_fn_inst(op: u16, ops: &[u32]) -> Result<SpvInst, CompileError> {
    let has_result_and_type = !matches!(
        op,
        spv::OPNOP
            | spv::OPSTORE
            | spv::OPIMAGEWRITE
            | spv::OPKILL
            | spv::OPTERMINATEINVOCATION
            | spv::OPDEMOTETOHELPERINVOCATION
            | spv::OPBRANCH
            | spv::OPBRANCHCONDITIONAL
            | spv::OPSWITCH
            | spv::OPRETURN
            | spv::OPRETURNVALUE
            | spv::OPUNREACHABLE
            | spv::OPSELECTIONMERGE
            | spv::OPLOOPMERGE
            | spv::OPCONTROLBARRIER
            | spv::OPMEMORYBARRIER
    );
    if has_result_and_type {
        if ops.len() < 2 {
            return Err(CompileError::new(format!(
                "spir-v opcode {op} missing result type/id"
            )));
        }
        Ok(SpvInst {
            opcode: op,
            ty: Some(ops[0]),
            result: Some(ops[1]),
            operands: ops[2..].to_vec(),
        })
    } else {
        Ok(SpvInst {
            opcode: op,
            ty: None,
            result: None,
            operands: ops.to_vec(),
        })
    }
}
