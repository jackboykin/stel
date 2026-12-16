//! Decoding gfx12 machine code into instructions.
//!
//! Encodings and field positions are AMD's RDNA4 ISA (the machine-readable
//! XML as tinygrad ships it, `autogen/amd/rdna4/ins.py`, and mesa's
//! `aco_assembler.cpp`). Opcode numbers come from `isa_defs`, extracted
//! from AMD's XML as the encoder's are. Operands are normalised here so
//! consumers see one shape per instruction whatever its encoding: e32
//! forms name VCC explicitly, `v_fmac` names its accumulator, VOPC names
//! its mask destination.

use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

use super::isa_defs as d;
pub use super::isa_defs::Op;
use super::isa_defs::{
    SMEM, SOP1, SOP2, SOPC, SOPK, SOPP, VBUFFER, VDS, VDSDIR, VGLOBAL, VIMAGE, VINTERP, VOP1, VOP2,
    VOP3, VOP3_SDST, VOP3P, VOPC, VSAMPLE, VSCRATCH,
};
use crate::WaveSize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodeError(pub String);

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for DecodeError {}

impl Op {
    #[inline]
    pub fn salu_dwords(self) -> (u8, [u8; 2]) {
        match self {
            Op::SGetpcB64 | Op::SBfmB64 => (2, [1, 1]),
            Op::SSetpcB64 | Op::SCtzI32B64 | Op::SClzI32U64 | Op::SBcnt1I32B64 => (1, [2, 1]),
            Op::SCmpEqU64 | Op::SCmpLgU64 => (1, [2, 2]),
            Op::SMovB64 | Op::SNotB64 | Op::SWqmB64 | Op::SLshlB64 | Op::SLshrB64 => (2, [2, 1]),
            Op::SCselectB64
            | Op::SAndB64
            | Op::SOrB64
            | Op::SXorB64
            | Op::SAndNot1B64
            | Op::SOrNot1B64 => (2, [2, 2]),
            op => match op.exec_dwords() {
                0 => (1, [1, 1]),
                n => (n, [n, 1]),
            },
        }
    }

    #[inline]
    pub fn exec_dwords(self) -> u8 {
        match self {
            Op::SAndSaveexecB32
            | Op::SOrSaveexecB32
            | Op::SXorSaveexecB32
            | Op::SAndNot1SaveexecB32
            | Op::SAndNot1WrexecB32 => 1,
            Op::SAndSaveexecB64
            | Op::SOrSaveexecB64
            | Op::SXorSaveexecB64
            | Op::SAndNot1SaveexecB64
            | Op::SAndNot1WrexecB64 => 2,
            _ => 0,
        }
    }

    #[inline]
    pub fn takes_mask(self) -> bool {
        matches!(self, Op::VCndmaskB32 | Op::VAddCoCiU32)
    }

    pub fn valu_dwords_in(self, wave: WaveSize) -> (u8, [u8; 3]) {
        let whole = wave.matrix_elems() as u8;
        match self {
            Op::VWmmaF3216x16x16F16 => (whole, [whole / 2, whole / 2, whole]),
            Op::VWmmaI3216x16x16Iu8 => (whole, [whole / 4, whole / 4, whole]),
            _ if self.takes_mask() => (1, [1, 1, wave.mask_dwords()]),
            _ => self.valu_dwords(),
        }
    }

    #[inline]
    pub fn valu_dwords(self) -> (u8, [u8; 3]) {
        let (result, source) = match self {
            Op::VLdexpF64 => return (2, [2, 1, 1]),
            Op::VCvtF64I32 | Op::VCvtF64U32 | Op::VCvtF64F32 => (2, 1),
            Op::VFrexpExpI32F64
            | Op::VCvtI32F64
            | Op::VCvtU32F64
            | Op::VCvtF32F64
            | Op::VCmpEqF64
            | Op::VCmpLgF64
            | Op::VCmpLtF64
            | Op::VCmpLeF64
            | Op::VCmpGtF64
            | Op::VCmpGeF64
            | Op::VCmpNeqF64 => (1, 2),
            Op::VTruncF64
            | Op::VCeilF64
            | Op::VRndneF64
            | Op::VFloorF64
            | Op::VFrexpMantF64
            | Op::VAddF64
            | Op::VMulF64
            | Op::VMinNumF64
            | Op::VMaxNumF64
            | Op::VFmaF64 => (2, 2),
            _ => (1, 1),
        };
        (result, [source; 3])
    }
}

/// An image instruction's DIM field (llvm's `dim:SQ_RSRC_IMG_*`).
pub const DIM_2D: u8 = 1;
pub const DIM_CUBE: u8 = 3;
pub const DIM_2D_ARRAY: u8 = 5;
pub const DIM_2D_MSAA: u8 = 6;
pub const DIM_2D_MSAA_ARRAY: u8 = 7;

/// DPP16 source marker in VOP1/VOP2 src0 (AMD's XML).
const SRC_DPP16: u32 = 250;

pub const VCC_LO: u8 = 106;
pub const VCC_HI: u8 = 107;
pub const NULL: u8 = 124;
pub const M0: u8 = 125;
pub const EXEC_LO: u8 = 126;
pub const EXEC_HI: u8 = 127;

/// A source operand. Inline constants keep their code: their value
/// depends on the width the instruction reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Src {
    Sgpr(u8),
    Vgpr(u8),
    Inline(u8),
    Lit(u32),
    Scc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dst {
    None,
    Sgpr(u8),
    Vgpr(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mem {
    pub base: u8,
    pub soffset: u8,
    pub vaddr: u8,
    pub data: u8,
    /// The second data register of a DS instruction.
    pub data1: u8,
    pub offset: u32,
    pub offen: bool,
    pub idxen: bool,
    pub tfe: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Img {
    pub rsrc: u8,
    pub samp: u8,
    pub addr: [u8; 5],
    pub data: u8,
    pub dmask: u8,
    pub dim: u8,
    pub r128: bool,
    pub d16: bool,
    pub a16: bool,
    pub tfe: bool,
    pub lwe: bool,
    pub unrm: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exp {
    pub target: u8,
    pub vsrc: [u8; 4],
    pub en: u8,
    pub done: bool,
    pub row_en: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LdsDir {
    pub wait_vdst: u8,
    pub wait_vsrc: bool,
    pub attr: u8,
    pub chan: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Salu,
    Sopp,
    Smem,
    Valu,
    Buffer,
    /// A `global_*` instruction: `mem.base` its 64-bit base, `mem.vaddr`
    /// its offset, `mem.data` its source, `dst` what it returns if anything.
    Global,
    /// A `scratch_*` instruction: per-lane private memory at
    /// `(mem.vaddr if mem.offen) + (mem.base if != NULL) + mem.offset`.
    Scratch,
    Lds,
    Image,
    Export,
    LdsDir,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inst {
    pub op: Op,
    pub unit: Unit,
    pub words: u8,
    pub dst: Dst,
    pub sdst: Dst,
    pub src: [Src; 3],
    pub neg: u8,
    pub abs: u8,
    pub clamp: bool,
    pub omod: u8,
    pub opsel: u8,
    pub dpp: bool,
    pub wait_exp: u8,
    pub imm: u16,
    pub mem: Mem,
    pub img: Img,
    pub exp: Exp,
    pub ldsdir: LdsDir,
}

impl Inst {
    fn new(op: Op, unit: Unit, words: u8) -> Inst {
        Inst {
            op,
            unit,
            words,
            dst: Dst::None,
            sdst: Dst::None,
            src: [Src::Inline(128); 3],
            neg: 0,
            abs: 0,
            clamp: false,
            omod: 0,
            opsel: 0,
            dpp: false,
            wait_exp: 7,
            imm: 0,
            mem: Mem::default(),
            img: Img::default(),
            exp: Exp::default(),
            ldsdir: LdsDir::default(),
        }
    }
}

fn bits(w: u32, hi: u32, lo: u32) -> u32 {
    (w >> lo) & ((1u32 << (hi - lo + 1)) - 1)
}

fn find(table: &[(u32, Op)], code: u32, enc: &str, pc: usize) -> Result<Op, DecodeError> {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, op)| *op)
        .ok_or_else(|| {
            DecodeError(format!(
                "unknown {enc} opcode {code:#x} at byte {:#x}",
                pc * 4
            ))
        })
}

struct Words<'a> {
    code: &'a [u32],
    pc: usize,
}

impl Words<'_> {
    fn at(&self, i: usize) -> Result<u32, DecodeError> {
        self.code.get(self.pc + i).copied().ok_or_else(|| {
            DecodeError(format!(
                "instruction at byte {:#x} runs past the code",
                self.pc * 4
            ))
        })
    }

    fn src(&self, code: u32, base: usize, lit: &mut bool) -> Result<Src, DecodeError> {
        Ok(match code {
            0..=105 | 106..=123 | 125..=127 => Src::Sgpr(code as u8),
            124 => Src::Sgpr(NULL),
            128..=208 | 240..=248 => Src::Inline(code as u8),
            253 => Src::Scc,
            255 => {
                *lit = true;
                Src::Lit(self.at(base)?)
            }
            256..=511 => Src::Vgpr((code - 256) as u8),
            _ => {
                return Err(DecodeError(format!(
                    "source operand {code} (dpp, aperture or reserved) at byte {:#x}",
                    self.pc * 4
                )));
            }
        })
    }

    fn sdst(&self, code: u32) -> Result<Dst, DecodeError> {
        match code {
            0..=127 => Ok(Dst::Sgpr(code as u8)),
            _ => Err(DecodeError(format!(
                "scalar destination {code} at byte {:#x}",
                self.pc * 4
            ))),
        }
    }
}

pub fn insts(code: &[u32]) -> impl Iterator<Item = Result<(usize, Inst), DecodeError>> + '_ {
    let mut pc = 0;
    core::iter::from_fn(move || {
        let at = pc;
        (at < code.len()).then(|| {
            let inst = decode(code, at);
            pc = inst
                .as_ref()
                .map_or(code.len(), |i| at + usize::from(i.words));
            inst.map(|i| (at, i))
        })
    })
}

pub fn decode(code: &[u32], pc: usize) -> Result<Inst, DecodeError> {
    let w = Words { code, pc };
    let w0 = w.at(0)?;
    match (w0 >> 23, w0 >> 24, w0 >> 25, w0 >> 26, w0 >> 28, w0 >> 30) {
        (0b1_0111_1101, ..) => sop1(&w, w0),
        (0b1_0111_1110, ..) => sopc(&w, w0),
        (0b1_0111_1111, ..) => sopp(&w, w0),
        (_, 0b1100_1100, ..) => vop3p(&w, w0),
        (_, 0b1100_1101, ..) => vinterp(&w, w0),
        (_, 0b1100_1110, ..) => ldsdir(&w, w0),
        (_, _, 0b011_1111, ..) => vop1(&w, w0),
        (_, _, 0b011_1110, ..) => vopc(&w, w0),
        (_, _, _, 0b11_0101, ..) => vop3(&w, w0),
        (_, _, _, 0b11_1101, ..) => smem(&w, w0),
        (_, _, _, 0b11_1110, ..) => exp(&w, w0),
        (_, _, _, 0b11_0001, ..) => vbuffer(&w, w0),
        (_, 0b1110_1110, ..) => vglobal(&w, w0),
        (_, 0b1110_1101, ..) => vscratch(&w, w0),
        (_, _, _, 0b11_0110, ..) => ds(&w, w0),
        (_, _, _, 0b11_0100, ..) => vimage(&w, w0),
        (_, _, _, 0b11_1001, ..) => vsample(&w, w0),
        (_, _, _, _, 0b1011, _) => sopk(&w, w0),
        (_, _, _, _, _, 0b10) => sop2(&w, w0),
        _ if w0 >> 31 == 0 => vop2(&w, w0),
        _ => Err(DecodeError(format!(
            "unknown encoding {w0:#010x} at byte {:#x}",
            pc * 4
        ))),
    }
}

fn salu(
    w: &Words,
    op: Op,
    base: usize,
    srcs: &[u32],
    dst: Option<u32>,
) -> Result<Inst, DecodeError> {
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Salu, 1);
    for (k, &s) in srcs.iter().enumerate() {
        i.src[k] = w.src(s, base, &mut lit)?;
    }
    if let Some(dst) = dst {
        i.dst = w.sdst(dst)?;
    }
    i.words += u8::from(lit);
    Ok(i)
}

fn sop1(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SOP1, bits(w0, 15, 8), "SOP1", w.pc)?;
    let dst = if matches!(op, Op::SSetpcB64 | Op::SBarrierSignal) {
        None
    } else {
        Some(bits(w0, 22, 16))
    };
    let srcs: &[u32] = if op == Op::SGetpcB64 {
        &[]
    } else {
        &[bits(w0, 7, 0)]
    };
    salu(w, op, 1, srcs, dst)
}

fn sop2(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SOP2, bits(w0, 29, 23), "SOP2", w.pc)?;
    let srcs = [bits(w0, 7, 0), bits(w0, 15, 8)];
    salu(w, op, 1, &srcs, Some(bits(w0, 22, 16)))
}

fn sopc(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SOPC, bits(w0, 22, 16), "SOPC", w.pc)?;
    salu(w, op, 1, &[bits(w0, 7, 0), bits(w0, 15, 8)], None)
}

fn sopk(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SOPK, bits(w0, 27, 23), "SOPK", w.pc)?;
    let mut i = salu(w, op, 1, &[], Some(bits(w0, 22, 16)))?;
    i.imm = w0 as u16;
    Ok(i)
}

fn sopp(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SOPP, bits(w0, 22, 16), "SOPP", w.pc)?;
    let mut i = Inst::new(op, Unit::Sopp, 1);
    i.imm = w0 as u16;
    Ok(i)
}

fn smem(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SMEM, bits(w0, 18, 13), "SMEM", w.pc)?;
    let w1 = w.at(1)?;
    let mut i = Inst::new(op, Unit::Smem, 2);
    i.dst = w.sdst(bits(w0, 12, 6))?;
    // ioffset is a signed 24-bit byte offset.
    let off = ((bits(w1, 23, 0) << 8) as i32 >> 8) as u32;
    i.mem = Mem {
        base: (bits(w0, 5, 0) * 2) as u8,
        soffset: bits(w1, 31, 25) as u8,
        offset: off,
        ..Mem::default()
    };
    Ok(i)
}

fn vop1(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VOP1, bits(w0, 16, 9), "VOP1", w.pc)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 1);
    let src0 = bits(w0, 8, 0);
    if src0 == SRC_DPP16 {
        let w1 = w.at(1)?;
        i.src[0] = Src::Vgpr(bits(w1, 7, 0) as u8);
        i.neg = bits(w1, 20, 20) as u8;
        i.abs = bits(w1, 21, 21) as u8;
        i.dpp = true;
        i.words = 2;
    } else {
        i.src[0] = w.src(src0, 1, &mut lit)?;
        i.words += u8::from(lit);
    }
    let vdst = bits(w0, 24, 17);
    i.dst = if op == Op::VReadfirstlaneB32 {
        w.sdst(vdst)?
    } else {
        Dst::Vgpr(vdst as u8)
    };
    if op == Op::VNop {
        i.dst = Dst::None;
    }
    Ok(i)
}

fn vop2(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VOP2, bits(w0, 30, 25), "VOP2", w.pc)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 1);
    let vdst = bits(w0, 24, 17) as u8;
    let src0 = bits(w0, 8, 0);
    if src0 == SRC_DPP16 {
        let w1 = w.at(1)?;
        i.src[0] = Src::Vgpr(bits(w1, 7, 0) as u8);
        i.neg = (bits(w1, 20, 20) | (bits(w1, 22, 22) << 1)) as u8;
        i.abs = (bits(w1, 21, 21) | (bits(w1, 23, 23) << 1)) as u8;
        i.dpp = true;
        i.words = 2;
    } else {
        i.src[0] = w.src(src0, 1, &mut lit)?;
        i.words += u8::from(lit);
    }
    i.src[1] = Src::Vgpr(bits(w0, 16, 9) as u8);
    i.dst = Dst::Vgpr(vdst);
    i.src[2] = match op {
        Op::VCndmaskB32 | Op::VAddCoCiU32 => Src::Sgpr(VCC_LO),
        Op::VFmacF32 => Src::Vgpr(vdst),
        _ => Src::Inline(128),
    };
    if op == Op::VAddCoCiU32 {
        i.sdst = Dst::Sgpr(VCC_LO);
    }
    Ok(i)
}

fn vopc(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VOPC, bits(w0, 24, 17), "VOPC", w.pc)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 1);
    i.src[0] = w.src(bits(w0, 8, 0), 1, &mut lit)?;
    i.src[1] = Src::Vgpr(bits(w0, 16, 9) as u8);
    i.sdst = Dst::Sgpr(VCC_LO);
    i.words += u8::from(lit);
    Ok(i)
}

fn vop3_op(code: u32, pc: usize) -> Result<(Op, usize), DecodeError> {
    let arity = |op: Op| match op {
        Op::VNop => 0,
        Op::VFmaF32
        | Op::VFmaF64
        | Op::VBfeU32
        | Op::VBfeI32
        | Op::VBfiB32
        | Op::VLshlAddU32
        | Op::VAdd3U32
        | Op::VLshlOrB32
        | Op::VAndOrB32
        | Op::VOr3B32
        | Op::VAddLshlU32
        | Op::VMadU32U24
        | Op::VCndmaskB32
        | Op::VAddCoCiU32 => 3,
        _ => 2,
    };
    let op = match code {
        d::VOP3_FROM_VOPC..d::VOP3_FROM_VOP2 => {
            find(VOPC, code - d::VOP3_FROM_VOPC, "VOP3 (VOPC)", pc)?
        }
        d::VOP3_FROM_VOP2..d::VOP3_FROM_VOP1 => {
            find(VOP2, code - d::VOP3_FROM_VOP2, "VOP3 (VOP2)", pc)?
        }
        d::VOP3_FROM_VOP1..0x200 => {
            let op = find(VOP1, code - d::VOP3_FROM_VOP1, "VOP3 (VOP1)", pc)?;
            return Ok((op, usize::from(op != Op::VNop)));
        }
        _ => match VOP3_SDST.iter().find(|(c, _)| *c == code) {
            Some(&(_, op)) => op,
            None => find(VOP3, code, "VOP3", pc)?,
        },
    };
    Ok((op, arity(op)))
}

fn vop3(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let (op, n) = vop3_op(bits(w0, 25, 16), w.pc)?;
    let w1 = w.at(1)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 2);
    for (k, s) in i.src.iter_mut().enumerate().take(n) {
        *s = w.src(bits(w1, 9 * k as u32 + 8, 9 * k as u32), 2, &mut lit)?;
    }
    if op == Op::VFmacF32 {
        i.src[2] = Src::Vgpr(bits(w0, 7, 0) as u8);
    }
    i.neg = bits(w1, 31, 29) as u8;
    i.omod = bits(w1, 28, 27) as u8;
    i.clamp = bits(w0, 15, 15) != 0;
    let vdst = bits(w0, 7, 0);
    let sd = op == Op::VAddCoCiU32 || VOP3_SDST.iter().any(|(_, o)| *o == op);
    if sd {
        i.sdst = w.sdst(bits(w0, 14, 8))?;
    } else {
        i.abs = bits(w0, 10, 8) as u8;
        i.opsel = bits(w0, 14, 11) as u8;
    }
    let cmp = VOPC.iter().any(|(_, o)| *o == op);
    i.dst = match op {
        Op::VNop => Dst::None,
        _ if cmp => Dst::None,
        Op::VReadfirstlaneB32 | Op::VReadlaneB32 => w.sdst(vdst)?,
        _ => Dst::Vgpr(vdst as u8),
    };
    if cmp {
        i.sdst = w.sdst(vdst)?;
    }
    i.words += u8::from(lit);
    Ok(i)
}

fn vop3p(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VOP3P, bits(w0, 22, 16), "VOP3P", w.pc)?;
    let w1 = w.at(1)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 2);
    i.dst = Dst::Vgpr(bits(w0, 7, 0) as u8);
    for (k, s) in i.src.iter_mut().enumerate() {
        *s = w.src(bits(w1, 9 * k as u32 + 8, 9 * k as u32), 2, &mut lit)?;
    }
    i.abs = bits(w0, 10, 8) as u8;
    i.opsel = (bits(w0, 13, 11) | (bits(w1, 28, 27) << 3) | (bits(w0, 14, 14) << 5)) as u8;
    i.neg = bits(w1, 31, 29) as u8;
    i.clamp = bits(w0, 15, 15) != 0;
    i.words += u8::from(lit);
    Ok(i)
}

fn vinterp(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VINTERP, bits(w0, 22, 16), "VINTERP", w.pc)?;
    let w1 = w.at(1)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 2);
    i.dst = Dst::Vgpr(bits(w0, 7, 0) as u8);
    i.wait_exp = bits(w0, 10, 8) as u8;
    i.opsel = bits(w0, 14, 11) as u8;
    i.clamp = bits(w0, 15, 15) != 0;
    for (k, s) in i.src.iter_mut().enumerate() {
        *s = w.src(bits(w1, 9 * k as u32 + 8, 9 * k as u32), 2, &mut lit)?;
    }
    i.neg = bits(w1, 31, 29) as u8;
    if lit {
        return Err(DecodeError(format!(
            "{} cannot take a literal at byte {:#x}",
            op.name(),
            w.pc * 4
        )));
    }
    Ok(i)
}

fn ldsdir(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VDSDIR, bits(w0, 21, 20), "LDSDIR", w.pc)?;
    let mut i = Inst::new(op, Unit::LdsDir, 1);
    i.dst = Dst::Vgpr(bits(w0, 7, 0) as u8);
    i.ldsdir = LdsDir {
        wait_vdst: bits(w0, 19, 16) as u8,
        wait_vsrc: bits(w0, 23, 23) != 0,
        attr: bits(w0, 15, 10) as u8,
        chan: bits(w0, 9, 8) as u8,
    };
    Ok(i)
}

fn exp(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let w1 = w.at(1)?;
    let mut i = Inst::new(Op::Export, Unit::Export, 2);
    i.exp = self::Exp {
        target: bits(w0, 9, 4) as u8,
        vsrc: [
            bits(w1, 7, 0) as u8,
            bits(w1, 15, 8) as u8,
            bits(w1, 23, 16) as u8,
            bits(w1, 31, 24) as u8,
        ],
        en: bits(w0, 3, 0) as u8,
        done: bits(w0, 11, 11) != 0,
        row_en: bits(w0, 13, 13) != 0,
    };
    Ok(i)
}

pub fn data_dwords(op: Op) -> u8 {
    match op {
        Op::SLoadB32
        | Op::SLoadU8
        | Op::SLoadU16
        | Op::SBufferLoadB32
        | Op::SBufferLoadU8
        | Op::SBufferLoadU16
        | Op::BufferLoadB32
        | Op::BufferStoreB32
        | Op::BufferLoadU8
        | Op::BufferStoreB8
        | Op::BufferLoadU16
        | Op::BufferStoreB16
        | Op::BufferLoadFormatX
        | Op::GlobalLoadB32
        | Op::GlobalStoreB32
        | Op::GlobalLoadU8
        | Op::GlobalStoreB8
        | Op::GlobalLoadU16
        | Op::GlobalStoreB16
        | Op::ScratchLoadB32
        | Op::ScratchStoreB32
        | Op::ScratchLoadU8
        | Op::ScratchStoreB8
        | Op::ScratchLoadU16
        | Op::ScratchStoreB16
        | Op::DsLoadB32
        | Op::DsStoreB32
        | Op::DsLoadU8
        | Op::DsLoadU16
        | Op::DsStoreB8
        | Op::DsStoreB16
        | Op::DsBpermuteB32 => 1,
        Op::SLoadB64
        | Op::SBufferLoadB64
        | Op::BufferLoadB64
        | Op::BufferStoreB64
        | Op::BufferLoadFormatXy
        | Op::BufferAtomicCmpswapB32
        | Op::GlobalAtomicCmpswapB32
        | Op::GlobalLoadB64
        | Op::GlobalStoreB64
        | Op::GlobalAtomicOrderedAddB64
        | Op::ScratchLoadB64
        | Op::ScratchStoreB64
        | Op::DsLoadB64
        | Op::DsStoreB64 => 2,
        Op::SLoadB96
        | Op::SBufferLoadB96
        | Op::BufferLoadB96
        | Op::BufferStoreB96
        | Op::BufferLoadFormatXyz
        | Op::GlobalLoadB96
        | Op::GlobalStoreB96
        | Op::ScratchLoadB96
        | Op::ScratchStoreB96
        | Op::DsLoadB96
        | Op::DsStoreB96 => 3,
        Op::SLoadB128
        | Op::SBufferLoadB128
        | Op::BufferLoadB128
        | Op::BufferStoreB128
        | Op::BufferLoadFormatXyzw
        | Op::BufferStoreFormatXyzw
        | Op::GlobalLoadB128
        | Op::GlobalStoreB128
        | Op::ScratchLoadB128
        | Op::ScratchStoreB128
        | Op::DsLoadB128
        | Op::DsStoreB128 => 4,
        Op::SLoadB256 | Op::SBufferLoadB256 => 8,
        Op::SLoadB512 | Op::SBufferLoadB512 => 16,
        op if is_buffer_atomic(op) || is_global_atomic(op) || is_ds_atomic(op) => 1,
        _ => 0,
    }
}

/// The dwords an instruction writes to its destination: those of its data,
/// but for a global compare and swap, which takes two and returns one.
pub fn returned_dwords(op: Op) -> u8 {
    match op {
        Op::GlobalAtomicCmpswapB32 => 1,
        op => data_dwords(op),
    }
}

pub fn image_data_dwords(op: Op, img: Img, is_store: bool) -> u8 {
    let comps = if op == Op::ImageGather4Lz {
        4
    } else {
        img.dmask.count_ones() as usize
    };
    let dwords = if img.d16 { comps.div_ceil(2) } else { comps };
    (dwords + usize::from(!is_store && img.tfe)) as u8
}

pub fn is_smem_buffer(op: Op) -> bool {
    matches!(
        op,
        Op::SBufferLoadB32
            | Op::SBufferLoadB64
            | Op::SBufferLoadB96
            | Op::SBufferLoadB128
            | Op::SBufferLoadB256
            | Op::SBufferLoadB512
            | Op::SBufferLoadU8
            | Op::SBufferLoadU16
    )
}

pub fn is_buffer_store(op: Op) -> bool {
    matches!(
        op,
        Op::BufferStoreB32
            | Op::BufferStoreB64
            | Op::BufferStoreB96
            | Op::BufferStoreB128
            | Op::BufferStoreB8
            | Op::BufferStoreB16
            | Op::BufferStoreFormatXyzw
    )
}

pub fn is_image_atomic(op: Op) -> bool {
    matches!(
        op,
        Op::ImageAtomicSwap
            | Op::ImageAtomicCmpswap
            | Op::ImageAtomicAddUint
            | Op::ImageAtomicSubUint
            | Op::ImageAtomicMinInt
            | Op::ImageAtomicMaxInt
            | Op::ImageAtomicMinUint
            | Op::ImageAtomicMaxUint
            | Op::ImageAtomicAnd
            | Op::ImageAtomicOr
            | Op::ImageAtomicXor
    )
}

pub fn image_reads_data(op: Op) -> bool {
    op == Op::ImageStore || is_image_atomic(op)
}

pub fn image_returns_nothing(inst: &Inst) -> bool {
    inst.op == Op::ImageStore || (is_image_atomic(inst.op) && inst.dst == Dst::None)
}

pub fn is_image_sample(op: Op) -> bool {
    matches!(
        op,
        Op::ImageSample
            | Op::ImageSampleL
            | Op::ImageSampleLz
            | Op::ImageSampleD
            | Op::ImageSampleB
            | Op::ImageGetLod
            | Op::ImageGather4Lz
    )
}

pub fn is_trans(op: Op) -> bool {
    matches!(
        op,
        Op::VExpF32
            | Op::VLogF32
            | Op::VRcpF32
            | Op::VRsqF32
            | Op::VSqrtF32
            | Op::VSinF32
            | Op::VCosF32
    )
}

pub fn is_buffer_atomic(op: Op) -> bool {
    matches!(
        op,
        Op::BufferAtomicSwapB32
            | Op::BufferAtomicCmpswapB32
            | Op::BufferAtomicAddU32
            | Op::BufferAtomicSubU32
            | Op::BufferAtomicMinI32
            | Op::BufferAtomicMaxI32
            | Op::BufferAtomicMinU32
            | Op::BufferAtomicMaxU32
            | Op::BufferAtomicAndB32
            | Op::BufferAtomicOrB32
            | Op::BufferAtomicXorB32
    )
}

/// The global atomics on one dword, which do to it what the buffer atomic
/// of the same name does.
pub fn is_global_atomic(op: Op) -> bool {
    matches!(
        op,
        Op::GlobalAtomicSwapB32
            | Op::GlobalAtomicCmpswapB32
            | Op::GlobalAtomicAddU32
            | Op::GlobalAtomicSubU32
            | Op::GlobalAtomicMinI32
            | Op::GlobalAtomicMaxI32
            | Op::GlobalAtomicMinU32
            | Op::GlobalAtomicMaxU32
            | Op::GlobalAtomicAndB32
            | Op::GlobalAtomicOrB32
            | Op::GlobalAtomicXorB32
    )
}

pub fn is_ds_store(op: Op) -> bool {
    matches!(
        op,
        Op::DsStoreB8
            | Op::DsStoreB16
            | Op::DsStoreB32
            | Op::DsStoreB64
            | Op::DsStoreB96
            | Op::DsStoreB128
    )
}

pub fn ds_reads_data(op: Op) -> bool {
    is_ds_store(op) || is_ds_atomic(op) || op == Op::DsBpermuteB32
}

pub fn is_ds_atomic(op: Op) -> bool {
    matches!(
        op,
        Op::DsAddRtnU32
            | Op::DsSubRtnU32
            | Op::DsMinRtnI32
            | Op::DsMaxRtnI32
            | Op::DsMinRtnU32
            | Op::DsMaxRtnU32
            | Op::DsAndRtnB32
            | Op::DsOrRtnB32
            | Op::DsXorRtnB32
            | Op::DsStorexchgRtnB32
            | Op::DsCmpstoreRtnB32
    )
}

fn vbuffer(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VBUFFER, bits(w0, 21, 14), "VBUFFER", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let mut i = Inst::new(op, Unit::Buffer, 3);
    i.mem = Mem {
        base: bits(w1, 17, 9) as u8,
        soffset: bits(w0, 6, 0) as u8,
        vaddr: bits(w2, 7, 0) as u8,
        data: bits(w1, 7, 0) as u8,
        data1: 0,
        offset: bits(w2, 31, 8),
        offen: bits(w1, 30, 30) != 0,
        idxen: bits(w1, 31, 31) != 0,
        tfe: bits(w0, 22, 22) != 0,
    };
    if is_buffer_atomic(op) && bits(w1, 20, 20) != 0 {
        i.dst = Dst::Vgpr(bits(w1, 7, 0) as u8);
    }
    Ok(i)
}

pub fn is_global_load(op: Op) -> bool {
    matches!(
        op,
        Op::GlobalLoadB32
            | Op::GlobalLoadB64
            | Op::GlobalLoadB96
            | Op::GlobalLoadB128
            | Op::GlobalLoadU8
            | Op::GlobalLoadU16
    )
}

pub fn is_global_store(op: Op) -> bool {
    matches!(
        op,
        Op::GlobalStoreB32
            | Op::GlobalStoreB64
            | Op::GlobalStoreB96
            | Op::GlobalStoreB128
            | Op::GlobalStoreB8
            | Op::GlobalStoreB16
    )
}

fn vglobal(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VGLOBAL, bits(w0, 21, 14), "VGLOBAL", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let mut i = Inst::new(op, Unit::Global, 3);
    i.mem = Mem {
        base: bits(w0, 6, 0) as u8,
        soffset: NULL,
        vaddr: bits(w2, 7, 0) as u8,
        data: bits(w1, 30, 23) as u8,
        offset: ((w2 as i32) >> 8) as u32,
        ..Mem::default()
    };
    // Loads always write vdst; atomics return when TH_ATOMIC_RETURN is set.
    if is_global_load(op) || (!is_global_store(op) && bits(w1, 20, 20) != 0) {
        i.dst = Dst::Vgpr(bits(w1, 7, 0) as u8);
    }
    Ok(i)
}

pub fn is_scratch_load(op: Op) -> bool {
    matches!(
        op,
        Op::ScratchLoadB32
            | Op::ScratchLoadB64
            | Op::ScratchLoadB96
            | Op::ScratchLoadB128
            | Op::ScratchLoadU8
            | Op::ScratchLoadU16
    )
}

pub fn is_scratch_store(op: Op) -> bool {
    matches!(
        op,
        Op::ScratchStoreB32
            | Op::ScratchStoreB64
            | Op::ScratchStoreB96
            | Op::ScratchStoreB128
            | Op::ScratchStoreB8
            | Op::ScratchStoreB16
    )
}

fn vscratch(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VSCRATCH, bits(w0, 21, 14), "VSCRATCH", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let mut i = Inst::new(op, Unit::Scratch, 3);
    i.mem = Mem {
        base: bits(w0, 6, 0) as u8,
        soffset: NULL,
        vaddr: bits(w2, 7, 0) as u8,
        data: bits(w1, 30, 23) as u8,
        offset: ((w2 as i32) >> 8) as u32,
        offen: bits(w1, 17, 17) != 0,
        ..Mem::default()
    };
    if is_scratch_load(op) {
        i.dst = Dst::Vgpr(bits(w1, 7, 0) as u8);
    }
    Ok(i)
}

fn ds(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VDS, bits(w0, 25, 18), "DS", w.pc)?;
    let w1 = w.at(1)?;
    let mut i = Inst::new(op, Unit::Lds, 2);
    i.mem = Mem {
        base: bits(w1, 7, 0) as u8,
        data: bits(w1, 15, 8) as u8,
        data1: bits(w1, 23, 16) as u8,
        offset: bits(w0, 15, 0),
        ..Mem::default()
    };
    i.dst = Dst::Vgpr(bits(w1, 31, 24) as u8);
    Ok(i)
}

fn vimage(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VIMAGE, bits(w0, 21, 14), "VIMAGE", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let mut i = Inst::new(op, Unit::Image, 3);
    i.img = Img {
        rsrc: bits(w1, 17, 9) as u8,
        samp: 0,
        addr: [
            w2 as u8,
            (w2 >> 8) as u8,
            (w2 >> 16) as u8,
            (w2 >> 24) as u8,
            (w1 >> 24) as u8,
        ],
        data: w1 as u8,
        dmask: bits(w0, 25, 22) as u8,
        dim: bits(w0, 2, 0) as u8,
        r128: bits(w0, 4, 4) != 0,
        d16: bits(w0, 5, 5) != 0,
        a16: bits(w0, 6, 6) != 0,
        tfe: bits(w1, 23, 23) != 0,
        lwe: false,
        unrm: false,
    };
    if is_image_atomic(op) && bits(w1, 20, 20) != 0 {
        i.dst = Dst::Vgpr(w1 as u8);
    }
    Ok(i)
}

fn vsample(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VSAMPLE, bits(w0, 21, 14), "VSAMPLE", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let mut i = Inst::new(op, Unit::Image, 3);
    i.img = Img {
        rsrc: bits(w1, 17, 9) as u8,
        samp: bits(w1, 31, 23) as u8,
        addr: [
            w2 as u8,
            (w2 >> 8) as u8,
            (w2 >> 16) as u8,
            (w2 >> 24) as u8,
            0,
        ],
        data: w1 as u8,
        dmask: bits(w0, 25, 22) as u8,
        dim: bits(w0, 2, 0) as u8,
        r128: bits(w0, 4, 4) != 0,
        d16: bits(w0, 5, 5) != 0,
        a16: bits(w0, 6, 6) != 0,
        tfe: bits(w0, 3, 3) != 0,
        lwe: bits(w1, 8, 8) != 0,
        unrm: bits(w0, 13, 13) != 0,
    };
    Ok(i)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DecodedInst {
    pub pc: usize,
    pub inst: Inst,
}

#[derive(Clone, Debug)]
pub(crate) struct MachineBlock {
    pub start: usize,
    pub end: usize,
    pub succs: Vec<usize>,
    pub exits_with_setpc: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct MachineCfg {
    pub insts: Vec<DecodedInst>,
    pub blocks: Vec<MachineBlock>,
    pub rpo: Vec<usize>,
}

fn branch_target_pc(pc: usize, imm: u16) -> Option<usize> {
    let target = (pc as isize)
        .checked_add(1)?
        .checked_add(isize::from(imm as i16))?;
    usize::try_from(target).ok()
}

fn is_cond_branch(op: Op) -> bool {
    matches!(
        op,
        Op::SCbranchScc0
            | Op::SCbranchScc1
            | Op::SCbranchVccz
            | Op::SCbranchVccnz
            | Op::SCbranchExecz
            | Op::SCbranchExecnz
    )
}

fn is_terminator(op: Op) -> bool {
    op == Op::SBranch
        || is_cond_branch(op)
        || matches!(op, Op::SEndpgm | Op::SSetpcB64 | Op::SCodeEnd)
}

/// Decode all executable GFX12 words and reconstruct the machine CFG and RPO
/// traversal order of reachable blocks from word 0.
pub(crate) fn build_cfg(code: &[u32]) -> Result<MachineCfg, DecodeError> {
    if code.is_empty() {
        return Err(DecodeError("empty shader code".into()));
    }
    let insts: Vec<DecodedInst> = insts(code)
        .map(|r| r.map(|(pc, inst)| DecodedInst { pc, inst }))
        .collect::<Result<_, _>>()?;
    let mut word_to_idx: Vec<Option<usize>> = vec![None; code.len()];
    for (idx, di) in insts.iter().enumerate() {
        word_to_idx[di.pc] = Some(idx);
    }

    let mut is_leader = vec![false; insts.len()];
    is_leader[0] = true;
    for (idx, di) in insts.iter().enumerate() {
        let op = di.inst.op;
        if op == Op::SBranch || is_cond_branch(op) {
            let target_pc = branch_target_pc(di.pc, di.inst.imm).ok_or_else(|| {
                DecodeError(format!(
                    "branch at word {} (byte {:#x}) has out-of-range target",
                    di.pc,
                    di.pc * 4
                ))
            })?;
            let target_idx = word_to_idx
                .get(target_pc)
                .copied()
                .flatten()
                .ok_or_else(|| {
                    DecodeError(format!(
                        "branch at word {} (byte {:#x}) targets invalid word {} (byte {:#x})",
                        di.pc,
                        di.pc * 4,
                        target_pc,
                        target_pc * 4
                    ))
                })?;
            is_leader[target_idx] = true;
        }
        if is_terminator(op) && idx + 1 < insts.len() {
            is_leader[idx + 1] = true;
        }
    }

    let mut idx_to_block = vec![0usize; insts.len()];
    let mut blocks = Vec::new();
    let mut start = 0usize;
    for idx in 0..insts.len() {
        if idx > 0 && is_leader[idx] {
            let b = blocks.len();
            blocks.push(MachineBlock {
                start,
                end: idx,
                succs: Vec::new(),
                exits_with_setpc: false,
            });
            for slot in &mut idx_to_block[start..idx] {
                *slot = b;
            }
            start = idx;
        }
    }
    let last_b = blocks.len();
    blocks.push(MachineBlock {
        start,
        end: insts.len(),
        succs: Vec::new(),
        exits_with_setpc: false,
    });
    for slot in &mut idx_to_block[start..insts.len()] {
        *slot = last_b;
    }

    let n_blocks = blocks.len();
    for (b, blk) in blocks.iter_mut().enumerate() {
        let last = insts[blk.end - 1];
        let op = last.inst.op;
        if op == Op::SBranch {
            let target_pc = branch_target_pc(last.pc, last.inst.imm).unwrap_or(0);
            let target_idx = word_to_idx[target_pc].unwrap_or(0);
            blk.succs.push(idx_to_block[target_idx]);
        } else if is_cond_branch(op) {
            let target_pc = branch_target_pc(last.pc, last.inst.imm).unwrap_or(0);
            let target_idx = word_to_idx[target_pc].unwrap_or(0);
            let tb = idx_to_block[target_idx];
            blk.succs.push(tb);
            if b + 1 >= n_blocks {
                return Err(DecodeError(format!(
                    "conditional branch at word {} (byte {:#x}) falls off end of code",
                    last.pc,
                    last.pc * 4
                )));
            }
            if b + 1 != tb {
                blk.succs.push(b + 1);
            }
        } else if matches!(op, Op::SEndpgm | Op::SSetpcB64 | Op::SCodeEnd) {
            blk.exits_with_setpc = op == Op::SSetpcB64;
        } else if b + 1 < n_blocks {
            blk.succs.push(b + 1);
        } else {
            return Err(DecodeError(format!(
                "shader falls off end of code at word {} (byte {:#x}) without s_endpgm or s_setpc_b64",
                last.pc,
                last.pc * 4
            )));
        }
    }

    let rpo = compute_rpo(&blocks);
    Ok(MachineCfg { insts, blocks, rpo })
}

fn compute_rpo(blocks: &[MachineBlock]) -> Vec<usize> {
    let mut visited = vec![false; blocks.len()];
    let mut postorder = Vec::new();
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    visited[0] = true;
    while let Some((b, next_succ)) = stack.last_mut() {
        let blk = *b;
        if *next_succ < blocks[blk].succs.len() {
            let s = blocks[blk].succs[*next_succ];
            *next_succ += 1;
            if !visited[s] {
                visited[s] = true;
                stack.push((s, 0));
            }
        } else {
            postorder.push(blk);
            stack.pop();
        }
    }
    postorder.reverse();
    postorder
}

pub(crate) fn image_coord_count(op: Op, dim: u8) -> usize {
    let base = match dim {
        0 => 1,
        1 | 4 => 2,
        2 | 3 | 5 | 6 => 3,
        _ => 4,
    };
    match op {
        Op::ImageGetResinfo => 1,
        Op::ImageLoadMip | Op::ImageSampleL | Op::ImageSampleB => base + 1,
        Op::ImageSampleD => {
            let deriv_dims = match dim {
                0 | 4 => 1,
                1 | 5 => 2,
                _ => 3,
            };
            base + 2 * deriv_dims
        }
        _ => base,
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::String;
    use alloc::vec;
    use alloc::vec::Vec;

    use super::*;
    use crate::tests::{assemble, assemble_at, disassemble_at};

    fn data(file: char, op: Op) -> String {
        let n = data_dwords(op);
        let at = n.max(4);
        match n {
            1 => format!("{file}5"),
            _ => format!("{file}[{at}:{}]", at + n - 1),
        }
    }

    fn sopp_sample(op: Op) -> String {
        let n = op.name();
        match op {
            Op::SEndpgm | Op::SCodeEnd | Op::SWaitIdle => n.into(),
            Op::SDelayAlu => format!("{n} instid0(VALU_DEP_1)"),
            Op::SBarrierWait => format!("{n} 0xffff"),
            Op::SSendmsg => format!("{n} sendmsg(MSG_DEALLOC_VGPRS)"),
            _ => format!("{n} 0x3"),
        }
    }

    fn valu_sample(op: Op) -> Vec<String> {
        let n = op.name();
        let (result, source) = op.valu_dwords_in(WaveSize::W32);
        let v = |r: u8, dwords: u8| match dwords {
            1 => format!("v{r}"),
            _ => format!("v[{r}:{}]", r + dwords - 1),
        };
        let s = |r: u8, k: usize| match source[k] {
            1 => format!("s{r}"),
            n => format!("s[{}:{r}]", r + 1 - n),
        };
        let v5 = v(5, result);
        let v7 = v(7, source[0]);
        let v9 = v(9, source[1]);
        let v11 = v(11, source[2]);
        match op {
            Op::VNop => vec!["v_nop".into()],
            Op::VSwapB32 => vec![format!("{n} v5, v7")],
            Op::VReadfirstlaneB32 => vec![format!("{n} s5, v7")],
            Op::VReadlaneB32 => vec![format!("{n} s5, v7, s9"), format!("{n} s5, v7, 3")],
            Op::VWritelaneB32 => vec![format!("{n} v5, s7, s9"), format!("{n} v5, 0xaf123456, 3")],
            Op::VCndmaskB32 => vec![
                format!("{n}_e32 v5, v7, v9, vcc_lo"),
                format!("{n}_e64 v5, s7, v9, s11"),
            ],
            Op::VAddCoCiU32 => vec![
                format!("{n}_e32 v5, vcc_lo, v7, v9, vcc_lo"),
                format!("{n}_e64 v5, s13, s7, v9, s11"),
            ],
            Op::VMulLoU32
            | Op::VMulHiU32
            | Op::VMulHiI32
            | Op::VBcntU32B32
            | Op::VMbcntLoU32B32
            | Op::VMbcntHiU32B32
            | Op::VCvtPkNormU16F32
            | Op::VCvtPkNormI16F32
            | Op::VCvtPkU16U32
            | Op::VCvtPkI16I32 => {
                vec![format!("{n} v5, v7, s9")]
            }
            Op::VAddCoU32 | Op::VSubCoU32 => vec![format!("{n} v5, s7, v9, 64")],
            Op::VLdexpF32 | Op::VLdexpF64 => vec![format!("{n} {v5}, {v7}, {}", s(9, 1))],
            Op::VCvtF16F32 => vec![format!("{n}_e32 v5.l, v7"), format!("{n}_e64 v5.l, s7")],
            Op::VCvtF32F16 => vec![format!("{n}_e32 v5, v7.l"), format!("{n}_e64 v5, s7")],
            Op::VInterpP10F32 | Op::VInterpP2F32 => vec![format!("{n} v5, v7, v9, v11 wait_exp:2")],
            Op::VDot4I32Iu8 => vec![format!("{n} v5, v7, v9, v11 neg_lo:[1,0,0]")],
            Op::VDot4U32U8 => vec![format!("{n} v5, v7, v9, v11")],
            Op::VFmaMixF32 => vec![format!(
                "{n} v5, v7, v9, v11 op_sel:[1,0,0] op_sel_hi:[1,1,0]"
            )],
            Op::VWmmaF3216x16x16F16 => vec![format!("{n} {v5}, {v7}, {v9}, {v11}")],
            Op::VWmmaI3216x16x16Iu8 => vec![format!("{n} {v5}, {v7}, {v9}, {v11} neg_lo:[1,0,0]")],
            _ if VOP1.iter().any(|t| t.1 == op) => {
                vec![
                    format!("{n}_e32 {v5}, {v7}"),
                    format!("{n}_e64 {v5}, {}", s(7, 0)),
                ]
            }
            _ if VOP2.iter().any(|t| t.1 == op) => {
                vec![
                    format!("{n}_e32 {v5}, {v7}, {v9}"),
                    format!("{n}_e64 {v5}, {}, {v9}", s(7, 0)),
                ]
            }
            _ if VOPC.iter().any(|t| t.1 == op) => {
                vec![
                    format!("{n}_e32 vcc_lo, {v7}, {v9}"),
                    format!("{n}_e64 s5, {v7}, {}", s(9, 1)),
                ]
            }
            _ => vec![format!("{n} {v5}, {v7}, {}, {v11}", s(9, 1))],
        }
    }

    fn sample(op: Op) -> Vec<String> {
        let n = op.name();
        let one = |s: String| vec![s];
        let (result, source) = op.salu_dwords();
        let s = |r: u8, dwords: u8| match dwords {
            1 => format!("s{r}"),
            _ => format!("s[{r}:{}]", r + dwords - 1),
        };
        let (s4, s6) = (s(4, result), s(6, source[0]));
        match op {
            Op::SSetpcB64 | Op::SGetpcB64 => one(format!("{n} s[4:5]")),
            Op::SBarrierSignal => one(format!("{n} -1")),
            Op::ImageLoad => one(format!(
                "{n} v[4:7], [v1, v2, v3], s[8:15] dmask:0xf dim:SQ_RSRC_IMG_2D_ARRAY"
            )),
            Op::ImageLoadMip => one(format!(
                "{n} v[4:7], [v1, v2, v3], s[8:15] dmask:0xf dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageGetResinfo => one(format!(
                "{n} v[4:7], v1, s[8:15] dmask:0xf dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageStore => one(format!(
                "{n} v[4:5], [v1, v2], s[8:15] dmask:0x3 dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageAtomicCmpswap => one(format!(
                "{n} v[4:5], [v1, v2], s[8:15] dmask:0x3 dim:SQ_RSRC_IMG_2D th:TH_ATOMIC_RETURN"
            )),
            _ if is_image_atomic(op) => vec![
                format!("{n} v4, [v1, v2, v3], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D_ARRAY"),
                format!(
                    "{n} v4, [v1, v2], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D th:TH_ATOMIC_RETURN"
                ),
            ],
            Op::ImageSample => one(format!(
                "{n} v[4:7], [v1, v2], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageSampleL => one(format!(
                "{n} v[4:7], [v1, v2, v3], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageSampleLz => one(format!(
                "{n} v[4:7], [v1, v2, v3], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D_ARRAY"
            )),
            Op::ImageSampleB => one(format!(
                "{n} v[4:7], [v1, v2, v3], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageGetLod => one(format!(
                "{n} v[4:5], [v1, v2], s[8:15], s[16:19] dmask:0x3 dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageGather4Lz => one(format!(
                "{n} v[4:7], [v1, v2], s[8:15], s[16:19] dmask:0x1 dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageSampleD => one(format!(
                "{n} v[4:7], [v1, v2, v3, v[10:12]], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D"
            )),
            Op::DsParamLoad => {
                one("ds_param_load v5, attr2.y wait_va_vdst:3 wait_vm_vsrc:0".into())
            }
            Op::DsDirectLoad => one("ds_direct_load v5 wait_va_vdst:1 wait_vm_vsrc:0".into()),
            Op::Export => one("export mrt0, v1, v2, v3, v4 done".into()),
            _ if SOP1.iter().any(|t| t.1 == op) => one(format!("{n} {s4}, {s6}")),
            _ if SOP2.iter().any(|t| t.1 == op) => one(format!("{n} {s4}, {s6}, 0x12345")),
            _ if SOPK.iter().any(|t| t.1 == op) => one(format!("{n} s5, 0x1234")),
            _ if SOPC.iter().any(|t| t.1 == op) => one(format!("{n} {s6}, 17")),
            _ if SOPP.iter().any(|t| t.1 == op) => one(sopp_sample(op)),
            _ if SMEM.iter().any(|t| t.1 == op) => {
                let base = if is_smem_buffer(op) {
                    "s[4:7]"
                } else {
                    "s[2:3]"
                };
                one(format!("{n} {}, {base}, 0x10", data('s', op)))
            }
            _ if is_global_load(op) => one(format!("{n} {}, v[2:3], off offset:16", data('v', op))),
            _ if is_global_store(op) => {
                one(format!("{n} v[2:3], {}, off offset:16", data('v', op)))
            }
            _ if is_scratch_load(op) => vec![
                format!("{n} {}, off, off offset:16", data('v', op)),
                format!("{n} {}, v7, s9 offset:-16", data('v', op)),
            ],
            _ if is_scratch_store(op) => vec![
                format!("{n} off, {}, off offset:16", data('v', op)),
                format!("{n} v7, {}, s9 offset:-16", data('v', op)),
            ],
            Op::GlobalAtomicCmpswapB32 => one(format!(
                "{n} v9, v[2:3], v[4:5], off offset:16 th:TH_ATOMIC_RETURN"
            )),
            _ if is_global_atomic(op) => vec![
                format!("{n} v7, v5, s[8:9] offset:-4"),
                format!("{n} v9, v[2:3], v5, off th:TH_ATOMIC_RETURN"),
            ],
            Op::GlobalAtomicOrderedAddB64 => one(format!(
                "{n} v[2:3], v7, v[4:5], s[8:9] th:TH_ATOMIC_RETURN"
            )),
            _ if VBUFFER.iter().any(|t| t.1 == op) => one(format!(
                "{n} {}, v7, s[8:11], s3 offen offset:12",
                data('v', op)
            )),
            _ if n.starts_with("ds_load") => one(format!("{n} {}, v7 offset:16", data('v', op))),
            _ if n.starts_with("ds_store_") => one(format!("{n} v7, {} offset:16", data('v', op))),
            Op::DsCmpstoreRtnB32 => one(format!("{n} v5, v7, v6, v8 offset:16")),
            _ if ds_reads_data(op) => one(format!("{n} v5, v7, v6 offset:16")),
            _ => valu_sample(op),
        }
    }

    fn samples() -> Vec<(Op, String)> {
        [
            SOP1, SOP2, SOPK, SOPC, SOPP, SMEM, VOP1, VOP2, VOP3, VOP3_SDST, VOPC, VINTERP,
            VBUFFER, VGLOBAL, VDS, VIMAGE, VSAMPLE, VDSDIR,
        ]
        .iter()
        .flat_map(|t| t.iter())
        .flat_map(|&(_, op)| sample(op).into_iter().map(move |s| (op, s)))
        .chain(sample(Op::Export).into_iter().map(|s| (Op::Export, s)))
        .collect()
    }

    fn decode_all(words: &[u32]) -> Vec<Inst> {
        let each = insts(words).map(|r| r.unwrap_or_else(|e| panic!("{e}")).1);
        each.collect()
    }

    #[test]
    fn every_known_opcode_decodes_as_llvm_assembles_it() {
        let samples = samples();
        let text: String = samples
            .iter()
            .map(|s| s.1.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let words = assemble(&text);
        let insts = decode_all(&words);
        assert_eq!(insts.len(), samples.len(), "lengths disagree with llvm");
        for ((op, line), i) in samples.iter().zip(&insts) {
            assert_eq!(i.op, *op, "{line} decoded as {}", i.op.name());
        }
    }

    type Check = fn(&Inst) -> bool;

    const FIELDS: &[(&str, Check)] = &[
        ("v_fma_f32 v5, -v7, |s9|, 0x40490fdb", |i| {
            i.dst == Dst::Vgpr(5)
                && i.src == [Src::Vgpr(7), Src::Sgpr(9), Src::Lit(0x4049_0fdb)]
                && i.neg == 1
                && i.abs == 2
                && i.words == 3
        }),
        ("v_cmp_lt_f32_e64 s5, v7, 1.0", |i| {
            i.sdst == Dst::Sgpr(5) && i.src[..2] == [Src::Vgpr(7), Src::Inline(242)]
        }),
        ("v_add_co_u32 v5, s7, v9, -16", |i| {
            i.dst == Dst::Vgpr(5) && i.sdst == Dst::Sgpr(7) && i.src[1] == Src::Inline(208)
        }),
        ("v_cndmask_b32_e64 v5, v7, v9, s11", |i| {
            i.src[2] == Src::Sgpr(11)
        }),
        ("v_cndmask_b32_e32 v5, v7, v9, vcc_lo", |i| {
            i.src[2] == Src::Sgpr(VCC_LO)
        }),
        ("v_add_co_ci_u32_e32 v5, vcc_lo, 3, v9, vcc_lo", |i| {
            i.sdst == Dst::Sgpr(VCC_LO)
                && i.src == [Src::Inline(131), Src::Vgpr(9), Src::Sgpr(VCC_LO)]
        }),
        ("v_add_co_ci_u32_e64 v5, s13, s7, v9, s11", |i| {
            i.sdst == Dst::Sgpr(13) && i.src == [Src::Sgpr(7), Src::Vgpr(9), Src::Sgpr(11)]
        }),
        ("v_fmac_f32_e32 v5, s7, v9", |i| {
            i.src == [Src::Sgpr(7), Src::Vgpr(9), Src::Vgpr(5)]
        }),
        ("v_cmp_eq_u32_e32 vcc_lo, v5, v7", |i| {
            i.sdst == Dst::Sgpr(VCC_LO)
        }),
        ("v_readfirstlane_b32 s5, v7", |i| i.dst == Dst::Sgpr(5)),
        ("v_writelane_b32 v5, s7, 31", |i| {
            i.dst == Dst::Vgpr(5) && i.src[..2] == [Src::Sgpr(7), Src::Inline(159)]
        }),
        (
            "v_mov_b32_dpp v5, v7 quad_perm:[1,1,3,3] row_mask:0xf bank_mask:0xf",
            |i| i.dst == Dst::Vgpr(5) && i.src[0] == Src::Vgpr(7) && i.dpp && i.words == 2,
        ),
        (
            "v_subrev_f32_dpp v5, v7, v9 quad_perm:[1,0,3,2] row_mask:0xf bank_mask:0xf",
            |i| {
                i.dst == Dst::Vgpr(5)
                    && i.src[..2] == [Src::Vgpr(7), Src::Vgpr(9)]
                    && i.dpp
                    && i.words == 2
            },
        ),
        ("v_add_f64 v[5:6], v[7:8], -v[9:10]", |i| {
            i.dst == Dst::Vgpr(5) && i.src[..2] == [Src::Vgpr(7), Src::Vgpr(9)] && i.neg == 2
        }),
        (
            "v_wmma_f32_16x16x16_f16 v[16:23], v[4:7], v[8:11], v[16:23]",
            |i| {
                i.dst == Dst::Vgpr(16)
                    && i.src == [Src::Vgpr(4), Src::Vgpr(8), Src::Vgpr(16)]
                    && (i.neg, i.words) == (0, 2)
            },
        ),
        (
            "v_wmma_i32_16x16x16_iu8 v[16:23], v[4:5], v[8:9], v[16:23] neg_lo:[0,1,0]",
            |i| {
                i.dst == Dst::Vgpr(16)
                    && i.src == [Src::Vgpr(4), Src::Vgpr(8), Src::Vgpr(16)]
                    && (i.neg, i.words) == (2, 2)
            },
        ),
        ("v_interp_p10_f32 v5, v7, v9, v11 wait_exp:3", |i| {
            i.dst == Dst::Vgpr(5)
                && i.src == [Src::Vgpr(7), Src::Vgpr(9), Src::Vgpr(11)]
                && i.wait_exp == 3
                && i.words == 2
        }),
        (
            "ds_param_load v5, attr3.z wait_va_vdst:4 wait_vm_vsrc:1",
            |i| {
                i.dst == Dst::Vgpr(5)
                    && i.ldsdir.attr == 3
                    && i.ldsdir.chan == 2
                    && i.ldsdir.wait_vdst == 4
                    && i.ldsdir.wait_vsrc
            },
        ),
        ("export pos0, v1, v2, v3, v4 done", |i| {
            i.exp.target == 12
                && i.exp.vsrc == [1, 2, 3, 4]
                && i.exp.en == 0xf
                && i.exp.done
                && !i.exp.row_en
        }),
        ("export mrt0, off, off, off, off done", |i| {
            i.exp.target == 0 && i.exp.en == 0 && i.exp.done
        }),
        ("s_setpc_b64 s[6:7]", |i| {
            i.dst == Dst::None && i.src[0] == Src::Sgpr(6)
        }),
        ("s_branch 0xfffd", |i| i.imm == 0xfffd),
        ("s_and_b64 s[4:5], exec, vcc", |i| {
            i.dst == Dst::Sgpr(4) && i.src[..2] == [Src::Sgpr(EXEC_LO), Src::Sgpr(VCC_LO)]
        }),
        ("s_and_not1_saveexec_b64 s[8:9], vcc", |i| {
            i.dst == Dst::Sgpr(8) && i.src[0] == Src::Sgpr(VCC_LO) && i.op.exec_dwords() == 2
        }),
        ("s_lshl_b64 s[4:5], 1, s8", |i| {
            i.dst == Dst::Sgpr(4) && i.src[..2] == [Src::Inline(129), Src::Sgpr(8)]
        }),
        ("s_bfm_b64 exec, s6, 0", |i| {
            i.dst == Dst::Sgpr(EXEC_LO) && i.src[..2] == [Src::Sgpr(6), Src::Inline(128)]
        }),
        ("s_ctz_i32_b64 s5, exec", |i| {
            i.dst == Dst::Sgpr(5) && i.src[0] == Src::Sgpr(EXEC_LO)
        }),
        ("s_cmp_lg_u64 s[6:7], 0", |i| {
            i.dst == Dst::None && i.src[..2] == [Src::Sgpr(6), Src::Inline(128)]
        }),
        ("v_mbcnt_hi_u32_b32 v5, exec_hi, v9", |i| {
            i.dst == Dst::Vgpr(5) && i.src[..2] == [Src::Sgpr(EXEC_HI), Src::Vgpr(9)]
        }),
        ("s_add_co_u32 s5, scc, exec_lo", |i| {
            i.dst == Dst::Sgpr(5) && i.src[..2] == [Src::Scc, Src::Sgpr(EXEC_LO)]
        }),
        ("s_load_b128 s[8:11], s[2:3], -0x10", |i| {
            i.dst == Dst::Sgpr(8)
                && (i.mem.base, i.mem.soffset) == (2, NULL)
                && i.mem.offset == (-16i32) as u32
        }),
        ("s_load_b32 s5, s[2:3], s7 offset:0x8", |i| {
            (i.mem.soffset, i.mem.offset) == (7, 8)
        }),
        (
            "buffer_store_b128 v[4:7], v[9:10], s[12:15], s3 idxen offen offset:44",
            |i| {
                i.mem
                    == Mem {
                        base: 12,
                        soffset: 3,
                        vaddr: 9,
                        data: 4,
                        data1: 0,
                        offset: 44,
                        offen: true,
                        idxen: true,
                        tfe: false,
                    }
            },
        ),
        (
            "global_atomic_ordered_add_b64 v[2:3], v7, v[4:5], s[8:9] offset:-16 th:TH_ATOMIC_RETURN",
            |i| {
                i.dst == Dst::Vgpr(2)
                    && i.mem.base == 8
                    && i.mem.vaddr == 7
                    && i.mem.data == 4
                    && i.mem.offset == (-16i32) as u32
            },
        ),
        ("global_atomic_add_u32 v7, v5, s[8:9] offset:4", |i| {
            i.dst == Dst::None
                && i.mem.base == 8
                && i.mem.vaddr == 7
                && i.mem.data == 5
                && i.mem.offset == 4
        }),
        ("ds_store_b64 v7, v[8:9] offset:516", |i| {
            i.mem.base == 7 && i.mem.data == 8 && i.mem.offset == 516
        }),
        ("ds_cmpstore_rtn_b32 v5, v7, v6, v8 offset:16", |i| {
            let m = i.mem;
            i.dst == Dst::Vgpr(5) && m.base == 7 && m.data == 6 && m.data1 == 8 && m.offset == 16
        }),
        ("ds_load_b128 v[12:15], v7 offset:65535", |i| {
            i.dst == Dst::Vgpr(12) && (i.mem.base, i.mem.offset) == (7, 65535)
        }),
        (
            "image_load v[4:5], [v1, v2, v3], s[8:15] dmask:0x9 dim:SQ_RSRC_IMG_2D_ARRAY",
            |i| {
                let m = i.img;
                m.rsrc == 8
                    && m.addr[..3] == [1, 2, 3]
                    && m.data == 4
                    && m.dmask == 9
                    && m.dim == DIM_2D_ARRAY
            },
        ),
        (
            "image_sample_lz v5, [v1, v2], s[12:19], s[20:23] dmask:0x2 dim:SQ_RSRC_IMG_2D",
            |i| {
                let m = i.img;
                m.rsrc == 12
                    && m.samp == 20
                    && m.addr[..2] == [1, 2]
                    && m.data == 5
                    && m.dmask == 2
                    && m.dim == DIM_2D
            },
        ),
    ];

    #[test]
    fn a_lane_mask_is_the_same_words_at_either_wave_size() {
        const MASKS: &[[&str; 2]] = &[
            [
                "v_cmp_eq_u32_e32 vcc_lo, v5, v7",
                "v_cmp_eq_u32_e32 vcc, v5, v7",
            ],
            [
                "v_cmp_lt_f32_e64 s4, v5, v7",
                "v_cmp_lt_f32_e64 s[4:5], v5, v7",
            ],
            [
                "v_cmp_ge_f64_e64 exec_lo, v[5:6], v[7:8]",
                "v_cmp_ge_f64_e64 exec, v[5:6], v[7:8]",
            ],
            [
                "v_cndmask_b32_e32 v5, v7, v9, vcc_lo",
                "v_cndmask_b32_e32 v5, v7, v9, vcc",
            ],
            [
                "v_cndmask_b32_e64 v5, v7, v9, s10",
                "v_cndmask_b32_e64 v5, v7, v9, s[10:11]",
            ],
            [
                "v_add_co_u32 v5, s6, v9, v8",
                "v_add_co_u32 v5, s[6:7], v9, v8",
            ],
            [
                "v_sub_co_u32 v5, vcc_lo, v9, v8",
                "v_sub_co_u32 v5, vcc, v9, v8",
            ],
            [
                "v_add_co_ci_u32_e64 v5, s12, s7, v9, s10",
                "v_add_co_ci_u32_e64 v5, s[12:13], s7, v9, s[10:11]",
            ],
            ["s_cbranch_vccz 3", "s_cbranch_vccz 3"],
        ];
        let text = |k: usize| MASKS.iter().map(|m| m[k]).collect::<Vec<_>>().join("\n");
        let words = assemble_at(WaveSize::W32, &text(0));
        assert_eq!(words, assemble_at(WaveSize::W64, &text(1)));
        let named = disassemble_at(WaveSize::W64, &words);
        for m in MASKS {
            assert!(
                named.contains(m[1]),
                "llvm does not read back {}:\n{named}",
                m[1]
            );
        }
        let insts = decode_all(&words);
        assert_eq!(insts[1].sdst, Dst::Sgpr(4));
        assert_eq!(insts[2].sdst, Dst::Sgpr(EXEC_LO));
        assert_eq!(insts[4].src[2], Src::Sgpr(10));
        assert_eq!(insts[5].sdst, Dst::Sgpr(6));
        assert_eq!(
            (insts[7].sdst, insts[7].src[2]),
            (Dst::Sgpr(12), Src::Sgpr(10))
        );
    }

    #[test]
    fn a_matrix_product_is_the_same_words_at_either_wave_size() {
        const PRODUCTS: &[(Op, [&str; 2])] = &[
            (
                Op::VWmmaF3216x16x16F16,
                [
                    "v_wmma_f32_16x16x16_f16 v[16:23], v[4:7], v[8:11], v[16:23]",
                    "v_wmma_f32_16x16x16_f16 v[16:19], v[4:5], v[8:9], v[16:19]",
                ],
            ),
            (
                Op::VWmmaI3216x16x16Iu8,
                [
                    "v_wmma_i32_16x16x16_iu8 v[16:23], v[4:5], v[8:9], v[16:23] neg_lo:[0,1,0]",
                    "v_wmma_i32_16x16x16_iu8 v[16:19], v4, v8, v[16:19] neg_lo:[0,1,0]",
                ],
            ),
        ];
        let text = |k: usize| {
            PRODUCTS
                .iter()
                .map(|p| p.1[k])
                .collect::<Vec<_>>()
                .join("\n")
        };
        let words = assemble_at(WaveSize::W32, &text(0));
        assert_eq!(words, assemble_at(WaveSize::W64, &text(1)));
        for (k, wave) in WaveSize::BOTH.into_iter().enumerate() {
            let named = disassemble_at(wave, &words);
            for (i, &(op, spelt)) in decode_all(&words).iter().zip(PRODUCTS) {
                assert!(named.contains(spelt[k]), "{wave:?}: {named}");
                let span = |r: u8, n: u8| match n {
                    1 => format!("v{r}"),
                    _ => format!("v[{r}:{}]", r + n - 1),
                };
                let (result, [a, b, acc]) = op.valu_dwords_in(wave);
                let spans = [span(16, result), span(4, a), span(8, b), span(16, acc)];
                let read = format!("{} {}", op.name(), spans.join(", "));
                assert!(spelt[k].starts_with(&read), "{wave:?}: {read}");
                assert_eq!(i.op, op);
            }
        }
    }

    #[test]
    fn operand_fields_decode_as_llvm_assembles_them() {
        let text: String = FIELDS.iter().map(|c| c.0).collect::<Vec<_>>().join("\n");
        let words = assemble(&text);
        for (&(line, check), i) in FIELDS.iter().zip(decode_all(&words)) {
            assert!(check(&i), "{line} decoded as {i:?}");
        }
    }
}
