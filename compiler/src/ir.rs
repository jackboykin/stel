use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use alloc::{format, vec};

use crate::record::CompileError;
use crate::{Regs, WaveSize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhysLoc {
    Sgpr(u8),
    Vgpr(u8),
    Scc,
}

impl PhysLoc {
    pub fn above(self, k: u8) -> Self {
        match self {
            Self::Sgpr(r) => Self::Sgpr(r + k),
            Self::Vgpr(r) => Self::Vgpr(r + k),
            Self::Scc => Self::Scc,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeCopy {
    pub dst: PhysLoc,
    pub src: PhysLoc,
    pub width: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InstReloc {
    pub copies: Vec<EdgeCopy>,
    pub moves: Vec<(Val, PhysLoc)>,
}

pub struct RegAlloc {
    pub loc: Vec<Option<PhysLoc>>,
    pub edge_copies: BTreeMap<(BlockId, BlockId), Vec<EdgeCopy>>,
    pub inst_relocs: BTreeMap<(BlockId, usize), InstReloc>,
    pub entry_locs: BTreeMap<BlockId, Vec<(Val, PhysLoc)>>,
    pub num_sgprs: u32,
    pub num_vgprs: u32,
    pub scratch_sgpr: u8,
    pub scratch_vgpr: u8,
    pub row_base: u8,
}

impl RegAlloc {
    pub fn get(&self, v: Val) -> Result<PhysLoc, CompileError> {
        self.loc
            .get(v.0 as usize)
            .and_then(|&x| x)
            .ok_or_else(|| CompileError::new(format!("regalloc: unallocated SSA value {v:?}")))
    }

    pub fn block_entry(&self, blk: BlockId) -> BTreeMap<Val, PhysLoc> {
        self.entry_locs
            .get(&blk)
            .map(|v| v.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn row_vgpr(&self, row: u8) -> u8 {
        self.row_base + row
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Val(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Bank {
    Sgpr,
    Vgpr,
    Scc,
    Vcc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ValInfo {
    pub bank: Bank,
    pub width: u8,
}

impl ValInfo {
    pub const S1: Self = Self {
        bank: Bank::Sgpr,
        width: 1,
    };
    pub const S2: Self = Self {
        bank: Bank::Sgpr,
        width: 2,
    };
    pub const S4: Self = Self {
        bank: Bank::Sgpr,
        width: 4,
    };
    pub const V1: Self = Self {
        bank: Bank::Vgpr,
        width: 1,
    };
    pub const V2: Self = Self {
        bank: Bank::Vgpr,
        width: 2,
    };
    pub const V4: Self = Self {
        bank: Bank::Vgpr,
        width: 4,
    };
    pub const SCC: Self = Self {
        bank: Bank::Scc,
        width: 1,
    };
    pub const fn sgpr(width: u8) -> Self {
        Self {
            bank: Bank::Sgpr,
            width,
        }
    }

    pub const fn vgpr(width: u8) -> Self {
        Self {
            bank: Bank::Vgpr,
            width,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CmpOp {
    EqI32,
    NeI32,
    LtI32,
    LeI32,
    GtI32,
    GeI32,
    EqU32,
    NeU32,
    LtU32,
    LeU32,
    GtU32,
    GeU32,
    EqF,
    NeF,
    LtF,
    LeF,
    GtF,
    GeF,
    UnordEqF,
    UnordNeF,
    UnordLtF,
    UnordLeF,
    UnordGtF,
    UnordGeF,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnOp {
    Not,
    Neg,
    Abs,
    NegF,
    AbsF,
    Rcp,
    Rsq,
    Sqrt,
    Exp2,
    Log2,
    /// Sine and cosine take their argument in turns, not radians.
    Sin,
    Cos,
    Floor,
    Ceil,
    Trunc,
    Rndne,
    /// `x` as `m * 2^e`, `m` in [0.5, 1): `FrexpMant` is `m`, and `FrexpExp`
    /// is `e` as a dword at any width.
    FrexpMant,
    FrexpExp,
    /// Conversions are named as the instruction is: result type, then source type.
    CvtF32I32,
    CvtF32U32,
    CvtF32Ubyte(u8),
    CvtI32F32,
    CvtU32F32,
    CvtF64I32,
    CvtF64U32,
    CvtF64F32,
    CvtI32F64,
    CvtU32F64,
    CvtF32F64,
    /// The f16 lands in the low half of the register, the high half kept.
    CvtF16F32,
    /// Reads the f16 in the low half of its source.
    CvtF32F16,
    /// Converts f32 to OCP fp8 (e4m3fn) / bf8 (e5m2) in the low byte.
    CvtFp8F32,
    CvtBf8F32,
    /// Converts OCP fp8 (e4m3fn) / bf8 (e5m2) in the low byte to f32.
    CvtF32Fp8,
    CvtF32Bf8,
    BitCount,
    BitReverse,
    /// The lowest set bit's index, -1 for none.
    Ctz,
    /// The count of zeros above the highest set bit, -1 for none.
    Clz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    MulU24,
    MulHiU,
    MulHiI,
    And,
    Or,
    Xor,
    AndN2,
    Shl,
    Lshr,
    Ashr,
    MinI,
    MaxI,
    MinU,
    MaxU,
    AddF,
    SubF,
    MulF,
    MinF,
    MaxF,
    Ldexp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TernOp {
    Add3,
    Or3,
    AndOr,
    LshlOr,
    AddLshl,
    MadU24,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BufAtomic {
    Swap,
    Cmpswap,
    AddU32,
    SubU32,
    MinI32,
    MaxI32,
    MinU32,
    MaxU32,
    And,
    Or,
    Xor,
}

impl BufAtomic {
    pub const fn dwords(self) -> u8 {
        match self {
            Self::Cmpswap => 2,
            Self::Swap
            | Self::AddU32
            | Self::SubU32
            | Self::MinI32
            | Self::MaxI32
            | Self::MinU32
            | Self::MaxU32
            | Self::And
            | Self::Or
            | Self::Xor => 1,
        }
    }
}

/// What a global atomic does to the memory it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Atomic {
    Dword(BufAtomic),
    /// Over a pair `(id, value)` in memory: adds the source's high dword
    /// to `value` if its low dword equals `id`.
    OrderedAddB64,
}

impl Atomic {
    /// The dwords it takes.
    pub const fn dwords(self) -> u8 {
        match self {
            Self::Dword(op) => op.dwords(),
            Self::OrderedAddB64 => 2,
        }
    }

    /// The dwords of what memory held before.
    pub const fn returned(self) -> u8 {
        match self {
            Self::Dword(_) => 1,
            Self::OrderedAddB64 => 2,
        }
    }
}

/// What a buffer move carries: `width` whole dwords, or one 16- or 8-bit
/// value in the low bits of a single dword.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Dwords,
    Half,
    Byte,
}

/// What the two matrices a `v_wmma` multiplies hold: halves or fp8, summed as
/// floats, or bytes, each signed or not, summed as 32-bit integers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Factors {
    Halves,
    Bytes { signed: [bool; 2] },
    Fp8 { bf8: [bool; 2] },
}

impl Factors {
    pub fn dwords(self, wave: WaveSize) -> u8 {
        let elems = wave.matrix_elems() as u8;
        match self {
            Factors::Halves => elems / 2,
            Factors::Bytes { .. } | Factors::Fp8 { .. } => elems / 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Lane {
    Imm(u8),
    Val(Val),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Addr {
    Scalar { base: Val, soffset: Option<Val> },
    Buffer { rsrc: Val, voff: Option<Val> },
    Global { base: Option<Val>, addr: Val },
    Scratch { voff: Option<Val> },
    Shared { addr: Val },
}

impl Addr {
    pub fn dwords(self, offset: i32, width: u8) -> Access {
        Access {
            at: self,
            offset,
            width,
            part: Part::Dwords,
            coherent: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Access {
    pub at: Addr,
    pub offset: i32,
    pub width: u8,
    pub part: Part,
    pub coherent: bool,
}

impl Access {
    pub fn info(&self) -> ValInfo {
        match self.at {
            Addr::Scalar { .. } => ValInfo::sgpr(self.width),
            Addr::Buffer { .. }
            | Addr::Global { .. }
            | Addr::Scratch { .. }
            | Addr::Shared { .. } => ValInfo::vgpr(self.width),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Op {
    Const(u32),
    Undef,
    UserSgpr {
        idx: u8,
        width: u8,
    },
    SysSgpr(u8),
    SysVgpr(u8),
    /// Hardware workgroup ID component (0 = X from `ttmp9`, 1 = Y from `ttmp7[15:0]`,
    /// 2 = Z from `ttmp7[31:16]` on GFX12).
    WorkgroupId(u8),
    /// Hardware packed `LocalInvocationId` in `v0` (`[9:0]=x, [19:10]=y, [29:20]=z`).
    LocalIdPacked,
    LaneId,
    /// The 64-bit address of the function's `data`, which the code carries
    /// after itself.
    DataAddr,

    Copy(Val),
    ReadFirstLane(Val),
    /// `src` as the lane `lane` names holds it, whether or not that lane
    /// is on.
    ReadLane {
        src: Val,
        lane: Val,
    },
    /// The dword of row `row` that `lane` names. A row is a register a wave
    /// holds as one dword per lane of its own, whichever lanes run.
    RowLoad {
        row: u8,
        lane: Lane,
    },
    RowStore {
        row: u8,
        lane: Lane,
        data: Val,
    },
    Combine(Vec<Val>),
    Extract(Val, u8),

    Un(UnOp, Val),
    /// Two-operand arithmetic: the vector instruction where the result is a
    /// `Vgpr`, the scalar one elsewhere (a uniform value or a lane mask).
    Bin(BinOp, Val, Val),
    /// The 64-bit sum of two pairs of dwords, low first, its carry passed in
    /// `vcc` or `scc` and no register of the program's.
    AddU64([Val; 2], [Val; 2]),
    Cmp(CmpOp, Val, Val),
    /// `cond ? if_true : if_false`: on `scc` for a scalar result (`s_cselect_b32`,
    /// which reads the `scc` the instruction before it left), per lane on a
    /// mask for a vector one (`v_cndmask_b32`).
    Select {
        cond: Val,
        if_true: Val,
        if_false: Val,
    },
    BfeU32 {
        src: Val,
        offset: u8,
        width: u8,
    },
    BfeI32 {
        src: Val,
        offset: u8,
        width: u8,
    },
    VLshlAddU32 {
        a: Val,
        shift: u8,
        b: Val,
    },
    VTern(TernOp, Val, Val, Val),
    VFma(Val, Val, Val),
    /// Mixed f16/f32 fused multiply-add (`v_fma_mix_f32`): operand `k` is f16
    /// when `f16 & (1 << k) != 0`, taking the high half when `hi & (1 << k) != 0`.
    VFmaMix {
        src: [Val; 3],
        f16: u8,
        hi: u8,
    },
    /// The four byte products of `a` and `b` summed onto `acc`; `signed`
    /// says which of `a` and `b` hold signed bytes.
    Dot4 {
        a: Val,
        b: Val,
        acc: Val,
        signed: [bool; 2],
    },
    /// `acc` plus the product of the 16x16 matrices `a` and `b`, of what `of`
    /// says.
    Wmma {
        a: Val,
        b: Val,
        acc: Val,
        of: Factors,
    },

    Load(Access),
    Store(Access, Val),
    BufferAtomic {
        op: BufAtomic,
        rsrc: Val,
        voff: Option<Val>,
        indexed: bool,
        data: Val,
        offset: u32,
    },
    BufferLoadFormat {
        rsrc: Val,
        vindex: Val,
        offset: u32,
        width: u8,
    },
    BufferStoreFormat {
        rsrc: Val,
        vindex: Val,
        soffset: Val,
        data: Val,
        offset: u32,
        coherent: bool,
    },
    /// GFX12 `image_load` or `image_load_mip` (`op`) from an 8-SGPR T#
    /// descriptor, the level last among `coords` for the latter.
    ImageLoad {
        op: u32,
        rsrc: Val,
        coords: Vec<Val>,
        dim: u8,
        dmask: u8,
        coherent: bool,
    },
    ImageStore {
        rsrc: Val,
        coords: Vec<Val>,
        data: Val,
        dim: u8,
        dmask: u8,
        coherent: bool,
    },
    ImageAtomic {
        op: BufAtomic,
        rsrc: Val,
        coords: Vec<Val>,
        data: Val,
        dim: u8,
    },
    /// GFX12 `image_sample*` (`op` names which) through an 8-SGPR T# and a
    /// 4-SGPR S#, at `coords` with any lod last.
    ImageSample {
        op: u32,
        rsrc: Val,
        samp: Val,
        coords: Vec<Val>,
        dim: u8,
        dmask: u8,
    },
    /// A derivative across the quad: each lane takes `src` minus `src` at
    /// the lane the quad permute `sub` names, then that difference at the
    /// lane `spread` names (ACO's `ddx` and `ddy`, by DPP16).
    Derivative {
        src: Val,
        sub: u8,
        spread: u8,
    },
    /// `op` on memory at `addr + offset`: `addr` is a 64-bit address, or
    /// under a `base` a dword added to that 64-bit address. With a
    /// destination it returns what memory held before.
    GlobalAtomic {
        op: Atomic,
        base: Option<Val>,
        addr: Val,
        data: Val,
        offset: i32,
    },
    /// Change a dword of lds and return what it held. `Cmpswap` takes the
    /// value to store and the one to compare with as two dwords.
    DsAtomic {
        op: BufAtomic,
        vaddr: Val,
        data: Val,
        offset: u16,
    },
    /// `data` as the lane `addr / 4` (modulo the wave) holds it, or 0 where
    /// that lane is off.
    Bpermute {
        addr: Val,
        data: Val,
    },
    SetM0(Val),
    /// Asks for a subgroup's export space, once and before any export: its
    /// vertices from bit 0, its primitives from bit 12.
    AllocExports(Val),
    /// An attribute of the provoking vertex, in every lane of its quad.
    LdsParamLoad {
        attr: u8,
        chan: u8,
    },
    /// An attribute as the card hands it to a quad: the provoking
    /// vertex's in the first lane, and the other two vertices' differences
    /// from it in the next two, for `VInterpP10` and `VInterpP2`.
    LdsParamRaw {
        attr: u8,
        chan: u8,
    },
    VInterpP10 {
        p: Val,
        i: Val,
    },
    VInterpP2 {
        p: Val,
        j: Val,
        acc: Val,
    },
    Exp {
        dest: u8,
        srcs: [Option<Val>; 4],
        enabled_mask: u8,
        done: bool,
    },

    /// Every memory access this wave has issued completes; with `meet`, it
    /// then waits for the rest of its workgroup to arrive.
    Barrier {
        meet: bool,
    },
    ExecSaveAnd(Val),
    ExecSet(Val),
    ExecOr(Val),
    ExecMaskOff(Val),
    ExecRead,
    /// `exec_lo` takes every lane of each quad with a lane in it
    /// (`s_wqm_b32 exec_lo, exec_lo`): helper lanes run for their quad.
    ExecWqm,
}

macro_rules! each_part {
    ($access:expr, $f:expr, $iter:ident) => {{
        let Access { at, .. } = $access;
        match at {
            Addr::Scalar {
                base,
                soffset: word,
            }
            | Addr::Buffer {
                rsrc: base,
                voff: word,
            } => {
                $f(base);
                word.$iter().for_each(&mut $f);
            }
            Addr::Global { base, addr } => {
                base.$iter().for_each(&mut $f);
                $f(addr);
            }
            Addr::Scratch { voff } => voff.$iter().for_each(&mut $f),
            Addr::Shared { addr } => $f(addr),
        }
    }};
}

/// The values an operation reads, in one order for reading and rewriting:
/// `$iter` is `iter` over `&Op` and `iter_mut` over `&mut Op`.
macro_rules! each_use {
    ($op:expr, $f:expr, $iter:ident) => {{
        let mut f = $f;
        match $op {
            Op::Const(_)
            | Op::Undef
            | Op::UserSgpr { .. }
            | Op::SysSgpr(_)
            | Op::SysVgpr(_)
            | Op::WorkgroupId(_)
            | Op::LocalIdPacked
            | Op::LaneId
            | Op::DataAddr
            | Op::LdsParamLoad { .. }
            | Op::LdsParamRaw { .. }
            | Op::Barrier { .. }
            | Op::ExecRead
            | Op::ExecWqm => {}
            Op::Copy(a)
            | Op::ReadFirstLane(a)
            | Op::Extract(a, _)
            | Op::Un(_, a)
            | Op::BfeU32 { src: a, .. }
            | Op::BfeI32 { src: a, .. }
            | Op::Derivative { src: a, .. }
            | Op::SetM0(a)
            | Op::AllocExports(a)
            | Op::ExecSaveAnd(a)
            | Op::ExecOr(a)
            | Op::ExecSet(a)
            | Op::ExecMaskOff(a) => f(a),
            Op::RowLoad { lane, .. } => {
                if let Lane::Val(a) = lane {
                    f(a);
                }
            }
            Op::RowStore { lane, data, .. } => {
                if let Lane::Val(a) = lane {
                    f(a);
                }
                f(data);
            }
            Op::Combine(vs) => vs.$iter().for_each(f),
            Op::AddU64(a, b) => a.$iter().chain(b.$iter()).for_each(f),
            Op::Bin(_, a, b)
            | Op::Cmp(_, a, b)
            | Op::VLshlAddU32 { a, b, .. }
            | Op::DsAtomic {
                vaddr: a, data: b, ..
            }
            | Op::Bpermute { addr: a, data: b }
            | Op::ReadLane { src: a, lane: b }
            | Op::BufferLoadFormat {
                rsrc: a, vindex: b, ..
            }
            | Op::VInterpP10 { p: a, i: b } => {
                f(a);
                f(b);
            }
            Op::Select {
                cond: a,
                if_true: b,
                if_false: c,
            }
            | Op::VTern(_, a, b, c)
            | Op::VFma(a, b, c)
            | Op::VFmaMix { src: [a, b, c], .. }
            | Op::Dot4 { a, b, acc: c, .. }
            | Op::Wmma { a, b, acc: c, .. }
            | Op::VInterpP2 { p: a, j: b, acc: c } => {
                f(a);
                f(b);
                f(c);
            }
            Op::Load(from) => each_part!(from, f, $iter),
            Op::Store(to, data) => {
                each_part!(to, f, $iter);
                f(data);
            }
            Op::BufferAtomic {
                rsrc, voff, data, ..
            } => {
                f(rsrc);
                voff.$iter().for_each(&mut f);
                f(data);
            }
            Op::BufferStoreFormat {
                rsrc,
                vindex,
                soffset,
                data,
                ..
            } => {
                f(rsrc);
                f(vindex);
                f(soffset);
                f(data);
            }
            Op::ImageLoad { rsrc, coords, .. } => {
                f(rsrc);
                coords.$iter().for_each(f);
            }
            Op::ImageStore {
                rsrc, coords, data, ..
            }
            | Op::ImageAtomic {
                rsrc, coords, data, ..
            } => {
                f(rsrc);
                coords.$iter().for_each(&mut f);
                f(data);
            }
            Op::ImageSample {
                rsrc, samp, coords, ..
            } => {
                f(rsrc);
                f(samp);
                coords.$iter().for_each(f);
            }
            Op::GlobalAtomic {
                base, addr, data, ..
            } => {
                base.$iter().for_each(&mut f);
                f(addr);
                f(data);
            }
            Op::Exp { srcs, .. } => srcs.$iter().flatten().for_each(f),
        }
    }};
}

pub struct GlobalAddrMut<'a> {
    pub base: &'a mut Option<Val>,
    pub addr: &'a mut Val,
    pub offset: &'a mut i32,
}

impl Op {
    pub fn has_side_effects(&self) -> bool {
        matches!(
            self,
            Self::Store(..)
                | Self::BufferAtomic { .. }
                | Self::BufferStoreFormat { .. }
                | Self::ImageStore { .. }
                | Self::ImageAtomic { .. }
                | Self::GlobalAtomic { .. }
                | Self::DsAtomic { .. }
                | Self::RowStore { .. }
                | Self::SetM0(_)
                | Self::AllocExports(_)
                | Self::Exp { .. }
                | Self::Barrier { .. }
                | Self::ExecSaveAnd(_)
                | Self::ExecOr(_)
                | Self::ExecSet(_)
                | Self::ExecMaskOff(_)
                | Self::ExecRead
                | Self::ExecWqm
        )
    }

    pub fn writes_exec(&self) -> bool {
        matches!(
            self,
            Self::ExecSaveAnd(_)
                | Self::ExecSet(_)
                | Self::ExecOr(_)
                | Self::ExecMaskOff(_)
                | Self::ExecWqm
        )
    }

    pub fn is_load(&self) -> bool {
        matches!(
            self,
            Self::Load(_) | Self::BufferLoadFormat { .. } | Self::ImageLoad { .. }
        )
    }

    pub fn is_constant_load(&self) -> bool {
        matches!(
            self,
            Self::Load(Access {
                at: Addr::Scalar { .. },
                coherent: false,
                ..
            })
        )
    }

    pub fn global_address(&mut self) -> Option<GlobalAddrMut<'_>> {
        match self {
            Self::Load(Access {
                at: Addr::Global { base, addr },
                offset,
                ..
            })
            | Self::Store(
                Access {
                    at: Addr::Global { base, addr },
                    offset,
                    ..
                },
                _,
            )
            | Self::GlobalAtomic {
                base, addr, offset, ..
            } => Some(GlobalAddrMut { base, addr, offset }),
            _ => None,
        }
    }

    pub fn visit_uses(&self, mut f: impl FnMut(Val)) {
        each_use!(self, |v: &Val| f(*v), iter)
    }

    pub fn map_uses(&mut self, f: impl FnMut(&mut Val)) {
        each_use!(self, f, iter_mut)
    }
}

#[derive(Debug, Clone)]
pub struct Inst {
    pub dst: Option<Val>,
    pub op: Op,
}

#[derive(Debug, Clone)]
pub struct Phi {
    pub dst: Val,
    pub incoming: Vec<(BlockId, Val)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Term {
    Branch(BlockId),
    CondBranchScc {
        cond: Val,
        if_true: BlockId,
        if_false: BlockId,
    },
    CondBranchExecZ {
        if_zero: BlockId,
        if_nonzero: BlockId,
    },
    TailJump {
        pc: Val,
        outputs: Vec<(u8, Val)>,
    },
    EndPgm,
}

impl Term {
    pub fn succs(&self) -> Vec<BlockId> {
        match *self {
            Self::Branch(t) => vec![t],
            Self::CondBranchScc {
                if_true, if_false, ..
            } => vec![if_true, if_false],
            Self::CondBranchExecZ {
                if_zero,
                if_nonzero,
            } => vec![if_zero, if_nonzero],
            Self::TailJump { .. } | Self::EndPgm => vec![],
        }
    }

    pub fn visit_uses(&self, mut f: impl FnMut(Val)) {
        match self {
            Self::CondBranchScc { cond, .. } => f(*cond),
            Self::TailJump { pc, outputs } => {
                f(*pc);
                for &(_, v) in outputs {
                    f(v);
                }
            }
            _ => {}
        }
    }

    pub fn map_uses(&mut self, mut f: impl FnMut(&mut Val)) {
        match self {
            Self::CondBranchScc { cond, .. } => f(cond),
            Self::TailJump { pc, outputs } => {
                f(pc);
                for (_, v) in outputs {
                    f(v);
                }
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone)]
pub struct Block {
    pub id: BlockId,
    pub phis: Vec<Phi>,
    pub insts: Vec<Inst>,
    pub term: Term,
    /// Where the lanes go, which can differ from where `term` sends the wave:
    /// the wave may run a side that none of these lanes take.
    pub lanes: Vec<BlockId>,
}

impl Block {
    pub fn new(id: BlockId) -> Self {
        Self {
            id,
            phis: Vec::new(),
            insts: Vec::new(),
            term: Term::EndPgm,
            lanes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Function {
    pub values: Vec<ValInfo>,
    pub blocks: Vec<Block>,
    pub workgroup: [u32; 3],
    /// First hardware SGPR for `Op::UserSgpr { idx }` (0 for compute/PS, 8 for NGG VS).
    pub user_sgpr_base: u8,
    pub min_sgprs: u32,
    pub min_vgprs: u32,
    pub uses_tgid: [bool; 3],
    pub uses_tidig: [bool; 3],
    pub lds_bytes: u32,
    /// System SGPRs the program never writes, held from its start to its
    /// end: a mask over s0..s31.
    pub kept_sgprs: u32,
    /// Read-only dwords the program reads at `Op::DataAddr`.
    pub data: Vec<u32>,
    /// How many rows the program holds, VGPRs placed above the allocated ones.
    pub rows: u8,
    /// Per-lane scratch memory in bytes.
    pub scratch_bytes: u32,
    pub wave: WaveSize,
    pub regs: Regs,
}

impl Function {
    pub fn new(user_sgpr_base: u8, min_sgprs: u32, min_vgprs: u32) -> Self {
        Self {
            values: Vec::new(),
            blocks: Vec::new(),
            workgroup: [1, 1, 1],
            user_sgpr_base,
            min_sgprs,
            min_vgprs: min_vgprs.max(1),
            uses_tgid: [false; 3],
            uses_tidig: [false; 3],
            lds_bytes: 0,
            kept_sgprs: 0,
            data: Vec::new(),
            rows: 0,
            scratch_bytes: 0,
            wave: WaveSize::W32,
            regs: Regs::default(),
        }
    }

    pub fn vcc(&self) -> ValInfo {
        ValInfo {
            bank: Bank::Vcc,
            width: self.wave.mask_dwords(),
        }
    }

    pub fn mask(&self) -> ValInfo {
        ValInfo::sgpr(self.wave.mask_dwords())
    }

    pub fn alloc_scratch(&mut self, bytes: u32) -> Result<i32, CompileError> {
        let off = self
            .scratch_bytes
            .checked_next_multiple_of(4)
            .ok_or_else(|| CompileError::new("scratch frame overflow"))?;
        let end = off
            .checked_add(bytes)
            .ok_or_else(|| CompileError::new("scratch frame overflow"))?;
        if end >= (1 << 23) {
            return Err(CompileError::new(format!(
                "scratch frame {end} bytes exceeds 8 MiB per-lane limit"
            )));
        }
        self.scratch_bytes = end;
        Ok(off as i32)
    }

    /// Per-wave scratch size in 256-byte granules (`aco_spill.cpp:1812`).
    pub fn scratch_bytes_per_wave(&self) -> Result<u32, CompileError> {
        if self.scratch_bytes == 0 {
            return Ok(0);
        }
        self.scratch_bytes
            .checked_mul(self.wave.lanes())
            .and_then(|b| b.checked_next_multiple_of(256))
            .ok_or_else(|| CompileError::new("per-wave scratch size overflow"))
    }

    pub fn new_val(&mut self, info: ValInfo) -> Val {
        let id = Val(self.values.len() as u32);
        self.values.push(info);
        id
    }

    pub fn info(&self, v: Val) -> ValInfo {
        self.values[v.0 as usize]
    }

    pub fn fixed_loc(&self, op: &Op) -> Option<PhysLoc> {
        match *op {
            Op::UserSgpr { idx, .. } => Some(PhysLoc::Sgpr(self.user_sgpr_base + idx)),
            Op::SysSgpr(s) => Some(PhysLoc::Sgpr(s)),
            Op::SysVgpr(v) => Some(PhysLoc::Vgpr(v)),
            Op::LocalIdPacked => Some(PhysLoc::Vgpr(0)),
            Op::Const(_)
            | Op::Undef
            | Op::WorkgroupId(_)
            | Op::LaneId
            | Op::DataAddr
            | Op::Copy(_)
            | Op::ReadFirstLane(_)
            | Op::Combine(_)
            | Op::Extract(_, _)
            | Op::Un(_, _)
            | Op::Bin(_, _, _)
            | Op::AddU64(_, _)
            | Op::Cmp(_, _, _)
            | Op::Select { .. }
            | Op::BfeU32 { .. }
            | Op::BfeI32 { .. }
            | Op::VLshlAddU32 { .. }
            | Op::VTern(_, _, _, _)
            | Op::VFma(_, _, _)
            | Op::VFmaMix { .. }
            | Op::Dot4 { .. }
            | Op::Wmma { .. }
            | Op::Load(_)
            | Op::Store(..)
            | Op::BufferAtomic { .. }
            | Op::BufferLoadFormat { .. }
            | Op::BufferStoreFormat { .. }
            | Op::ImageLoad { .. }
            | Op::ImageStore { .. }
            | Op::ImageAtomic { .. }
            | Op::ImageSample { .. }
            | Op::Derivative { .. }
            | Op::GlobalAtomic { .. }
            | Op::DsAtomic { .. }
            | Op::Bpermute { .. }
            | Op::ReadLane { .. }
            | Op::RowLoad { .. }
            | Op::RowStore { .. }
            | Op::SetM0(_)
            | Op::AllocExports(_)
            | Op::LdsParamLoad { .. }
            | Op::LdsParamRaw { .. }
            | Op::VInterpP10 { .. }
            | Op::VInterpP2 { .. }
            | Op::Exp { .. }
            | Op::Barrier { .. }
            | Op::ExecSaveAnd(_)
            | Op::ExecSet(_)
            | Op::ExecOr(_)
            | Op::ExecMaskOff(_)
            | Op::ExecRead
            | Op::ExecWqm => None,
        }
    }

    pub fn new_block(&mut self) -> BlockId {
        let id = BlockId(self.blocks.len());
        self.blocks.push(Block::new(id));
        id
    }

    pub fn emit(&mut self, blk: BlockId, info: ValInfo, op: Op) -> Val {
        let dst = self.new_val(info);
        self.blocks[blk.0].insts.push(Inst { dst: Some(dst), op });
        dst
    }

    pub fn emit_void(&mut self, blk: BlockId, op: Op) {
        self.blocks[blk.0].insts.push(Inst { dst: None, op });
    }

    pub fn load(&mut self, blk: BlockId, from: Access) -> Val {
        self.emit(blk, from.info(), Op::Load(from))
    }

    pub fn store(&mut self, blk: BlockId, to: Access, data: Val) {
        self.emit_void(blk, Op::Store(to, data));
    }

    pub fn reorder_blocks(&mut self, order: &[BlockId]) {
        let mut new_id = vec![BlockId(0); self.blocks.len()];
        for (i, b) in order.iter().enumerate() {
            new_id[b.0] = BlockId(i);
        }
        let mut old = core::mem::take(&mut self.blocks);
        let ren = |b: &mut BlockId| *b = new_id[b.0];
        for &b in order {
            let mut blk = core::mem::replace(&mut old[b.0], Block::new(b));
            ren(&mut blk.id);
            blk.lanes.iter_mut().for_each(ren);
            for p in &mut blk.phis {
                p.incoming.iter_mut().for_each(|(b, _)| ren(b));
            }
            match &mut blk.term {
                Term::Branch(t) => ren(t),
                Term::CondBranchScc {
                    if_true, if_false, ..
                } => {
                    ren(if_true);
                    ren(if_false);
                }
                Term::CondBranchExecZ {
                    if_zero,
                    if_nonzero,
                } => {
                    ren(if_zero);
                    ren(if_nonzero);
                }
                Term::TailJump { .. } | Term::EndPgm => {}
            }
            self.blocks.push(blk);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_waves_scratch_is_the_frame_of_every_lane() {
        let per_wave = |wave, frame| {
            let mut f = Function::new(0, 0, 1);
            f.wave = wave;
            f.alloc_scratch(frame).unwrap();
            f.scratch_bytes_per_wave().unwrap()
        };
        assert_eq!(Function::new(0, 0, 1).scratch_bytes_per_wave().unwrap(), 0);
        for (frame, by_wave) in [(4, [256, 256]), (100, [3328, 6400]), (256, [8192, 16384])] {
            let got = WaveSize::BOTH.map(|wave| per_wave(wave, frame));
            assert_eq!(got, by_wave, "a frame of {frame}");
        }
    }
}
