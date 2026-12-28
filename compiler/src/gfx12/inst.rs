use super::isa_defs::{self as d, ATOMIC, Enc, LOAD, Op, STORE};

pub const VCC_LO: u8 = 106;
pub const VCC_HI: u8 = 107;
pub const TTMP0: u8 = 108;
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

impl Dst {
    pub const VCC: Self = Self::Sgpr(VCC_LO);
    pub const EXEC: Self = Self::Sgpr(EXEC_LO);
}

impl Src {
    pub const VCC: Self = Self::Sgpr(VCC_LO);
    pub const EXEC: Self = Self::Sgpr(EXEC_LO);
    pub const ZERO: Self = Self::Inline(0x80);

    pub const fn above(self) -> Self {
        match self {
            Self::Sgpr(r) => Self::Sgpr(r + 1),
            other => other,
        }
    }

    pub const fn imm_u32(v: u32) -> Self {
        match v as i32 {
            s @ 0..=64 => Self::Inline(0x80 + s as u8),
            s @ -16..=-1 => Self::Inline(0xc0 + (-s) as u8),
            _ => Self::Lit(v),
        }
    }

    pub fn imm_f32_bits(bits: u32) -> Self {
        const HELD: [f32; 8] = [0.5, -0.5, 1.0, -1.0, 2.0, -2.0, 4.0, -4.0];
        match HELD.iter().position(|f| f.to_bits() == bits) {
            Some(k) => Self::Inline(0xf0 + k as u8),
            None if bits == 0 => Self::ZERO,
            None => Self::Lit(bits),
        }
    }

    pub const fn lit(self) -> Option<u32> {
        match self {
            Self::Lit(v) => Some(v),
            _ => None,
        }
    }

    pub const fn vgpr_index(self) -> Option<u8> {
        match self {
            Self::Vgpr(v) => Some(v),
            _ => None,
        }
    }
}

/// GFX12 cache policy. Only the scope makes an access coherent. The temporal
/// hint 3 is not a bypass: it marks a load's last use, which discards the line
/// (`ac_shader_util.h`, `gfx12_load_temporal_hint`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cpol {
    pub scope: u8,
    pub th: u8,
}

impl Cpol {
    pub const DEFAULT: Self = Self { scope: 0, th: 0 };
    pub const DEVICE_COHERENT: Self = Self { scope: 2, th: 0 };
    /// An atomic's `TH_ATOMIC_RETURN`: it returns what memory held.
    pub const ATOMIC_RETURN: Self = Self { scope: 0, th: 1 };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

impl Default for Mem {
    fn default() -> Self {
        Self {
            base: NULL,
            soffset: NULL,
            vaddr: 0,
            data: 0,
            data1: 0,
            offset: 0,
            offen: false,
            idxen: false,
            tfe: false,
        }
    }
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

/// The second (Y-slot) operation of a VOPD dual-issue VALU instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dual {
    pub op: Op,
    pub dst: u8,
    pub src: [Src; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inst {
    pub op: Op,
    pub enc: Enc,
    pub unit: Unit,
    pub words: u8,
    pub dst: Dst,
    pub sdst: Dst,
    pub src: [Src; 3],
    pub dual: Option<Dual>,
    pub neg: u8,
    /// `neg_hi` in VOP3P.
    pub abs: u8,
    pub clamp: bool,
    pub omod: u8,
    /// In VOP3P with `op_sel_hi` above it.
    pub opsel: u8,
    pub dpp: bool,
    pub dpp_ctrl: u16,
    pub wait_exp: u8,
    pub imm: u16,
    pub cpol: Cpol,
    pub mem: Mem,
    pub img: Img,
    pub exp: Exp,
    pub ldsdir: LdsDir,
}

type Field = (u8, u8);

struct Layout {
    mark: Field,
    is: u32,
    op: Field,
    words: u8,
}

const fn lay(mark: Field, is: u32, op: Field, words: u8) -> Layout {
    Layout {
        mark,
        is,
        op,
        words,
    }
}

const DUAL_IS: u32 = 0b110010;

impl Enc {
    const fn layout(self) -> Layout {
        match self {
            Self::SOP1 => lay(d::SOP1_ENCODING, d::SOP1_ENCODING_IS, d::SOP1_OP, 1),
            Self::SOP2 => lay(d::SOP2_ENCODING, d::SOP2_ENCODING_IS, d::SOP2_OP, 1),
            Self::SOPC => lay(d::SOPC_ENCODING, d::SOPC_ENCODING_IS, d::SOPC_OP, 1),
            Self::SOPK => lay(d::SOPK_ENCODING, d::SOPK_ENCODING_IS, d::SOPK_OP, 1),
            Self::SOPP => lay(d::SOPP_ENCODING, d::SOPP_ENCODING_IS, d::SOPP_OP, 1),
            Self::SMEM => lay(d::SMEM_ENCODING, d::SMEM_ENCODING_IS, d::SMEM_OP, 2),
            Self::VOP1 => lay(d::VOP1_ENCODING, d::VOP1_ENCODING_IS, d::VOP1_OP, 1),
            Self::VOP2 => lay(d::VOP2_ENCODING, d::VOP2_ENCODING_IS, d::VOP2_OP, 1),
            Self::VOPC => lay(d::VOPC_ENCODING, d::VOPC_ENCODING_IS, d::VOPC_OP, 1),
            Self::VOP3 | Self::VOP3_SDST => {
                lay(d::VOP3_ENCODING, d::VOP3_ENCODING_IS, d::VOP3_OP, 2)
            }
            Self::VOP3P => lay(d::VOP3P_ENCODING, d::VOP3P_ENCODING_IS, d::VOP3P_OP, 2),
            Self::VOPDXY => lay(d::VOPDXY_ENCODING, DUAL_IS, d::VOPDXY_OPX, 2),
            Self::VINTERP => lay(
                d::VINTERP_ENCODING,
                d::VINTERP_ENCODING_IS,
                d::VINTERP_OP,
                2,
            ),
            Self::VDSDIR => lay(d::VDSDIR_ENCODING, d::VDSDIR_ENCODING_IS, d::VDSDIR_OP, 1),
            Self::VDS => lay(d::VDS_ENCODING, d::VDS_ENCODING_IS, d::VDS_OP, 2),
            Self::VBUFFER => lay(
                d::VBUFFER_ENCODING,
                d::VBUFFER_ENCODING_IS,
                d::VBUFFER_OP,
                3,
            ),
            Self::VGLOBAL => lay(
                d::VGLOBAL_ENCODING,
                d::VGLOBAL_ENCODING_IS,
                d::VGLOBAL_OP,
                3,
            ),
            Self::VSCRATCH => lay(
                d::VSCRATCH_ENCODING,
                d::VSCRATCH_ENCODING_IS,
                d::VSCRATCH_OP,
                3,
            ),
            Self::VIMAGE => lay(d::VIMAGE_ENCODING, d::VIMAGE_ENCODING_IS, d::VIMAGE_OP, 3),
            Self::VSAMPLE => lay(
                d::VSAMPLE_ENCODING,
                d::VSAMPLE_ENCODING_IS,
                d::VSAMPLE_OP,
                3,
            ),
            Self::VEXPORT => lay(d::VEXPORT_ENCODING, d::VEXPORT_ENCODING_IS, (0, 0), 2),
        }
    }

    fn of(w: u32) -> Option<Self> {
        const BY_TOP: [Option<Enc>; 512] = {
            let mut by = [None; 512];
            let mut e = 0;
            while e < Enc::ALL.len() {
                let Layout { mark, is, .. } = Enc::ALL[e].layout();
                let mut top = (is as usize) << (mark.0 - 23);
                let end = top + (1 << (mark.0 - 23));
                while top < end {
                    let taken: Option<Enc> = by[top];
                    let nearer = match taken {
                        Some(other) => mark.1 > other.layout().mark.1,
                        None => true,
                    };
                    if nearer {
                        by[top] = Some(Enc::ALL[e]);
                    }
                    top += 1;
                }
                e += 1;
            }
            by
        };
        BY_TOP[(w >> 23) as usize]
    }

    const fn unit(self) -> Unit {
        match self {
            Self::SOP1 | Self::SOP2 | Self::SOPC | Self::SOPK => Unit::Salu,
            Self::SOPP => Unit::Sopp,
            Self::SMEM => Unit::Smem,
            Self::VOP1 | Self::VOP2 | Self::VOPC | Self::VOP3 | Self::VOP3_SDST => Unit::Valu,
            Self::VOP3P | Self::VOPDXY | Self::VINTERP => Unit::Valu,
            Self::VDSDIR => Unit::LdsDir,
            Self::VDS => Unit::Lds,
            Self::VBUFFER => Unit::Buffer,
            Self::VGLOBAL => Unit::Global,
            Self::VSCRATCH => Unit::Scratch,
            Self::VIMAGE | Self::VSAMPLE => Unit::Image,
            Self::VEXPORT => Unit::Export,
        }
    }
}

const WIDENED: [(Enc, u32); 3] = [
    (Enc::VOP1, d::VOP3_FROM_VOP1),
    (Enc::VOP2, d::VOP3_FROM_VOP2),
    (Enc::VOPC, d::VOP3_FROM_VOPC),
];
const VOP3_OWN: u32 = 0x200;

const DUALS: [(Op, Op); 11] = [
    (Op::VDualFmacF32, Op::VFmacF32),
    (Op::VDualMulF32, Op::VMulF32),
    (Op::VDualAddF32, Op::VAddF32),
    (Op::VDualSubF32, Op::VSubF32),
    (Op::VDualSubrevF32, Op::VSubrevF32),
    (Op::VDualMovB32, Op::VMovB32),
    (Op::VDualMaxNumF32, Op::VMaxNumF32),
    (Op::VDualMinNumF32, Op::VMinNumF32),
    (Op::VDualAddNcU32, Op::VAddNcU32),
    (Op::VDualLshlrevB32, Op::VLshlrevB32),
    (Op::VDualAndB32, Op::VAndB32),
];

impl Op {
    pub(super) fn dual(self) -> Option<Op> {
        DUALS.iter().find(|t| t.1 == self).map(|t| t.0)
    }

    pub(super) fn find(enc: Enc, code: u32) -> Option<Op> {
        enc.table().iter().find(|t| t.0 == code).map(|t| t.1)
    }

    fn find_wide(code: u32) -> Option<Op> {
        let own = || Self::find(Enc::VOP3, code).or_else(|| Self::find(Enc::VOP3_SDST, code));
        if code >= VOP3_OWN {
            return own();
        }
        let from = WIDENED.iter().find(|w| code >= w.1)?;
        Self::find(from.0, code - from.1)
    }
}

struct Fields<'a> {
    word: u128,
    read: Option<&'a [u32]>,
    words: u8,
    lit: Option<u32>,
    wrong: Option<&'static str>,
}

impl Fields<'_> {
    fn need(&mut self, ok: bool, rule: &'static str) {
        if !ok {
            self.wrong.get_or_insert(rule);
        }
    }

    fn num(&mut self, (at, bits): Field, v: u32) -> u32 {
        let mask = (1u128 << bits) - 1;
        if self.read.is_some() {
            let got = self.word >> at & mask;
            self.word &= !(mask << at);
            return got as u32;
        }
        self.need(u128::from(v) <= mask, "an operand does not fit its field");
        self.word |= (u128::from(v) & mask) << at;
        v
    }

    fn fixed(&mut self, field: Field, v: u32) {
        let got = self.num(field, v);
        self.need(got == v, "a field holds what no instruction here does");
    }

    fn byte(&mut self, field: Field, v: &mut u8) {
        *v = self.num(field, (*v).into()) as u8;
    }

    fn flag(&mut self, field: Field, v: &mut bool) {
        *v = self.num(field, (*v).into()) != 0;
    }

    fn signed(&mut self, field: Field, v: &mut u32) {
        let extended = |v: u32| ((v << 8) as i32 >> 8) as u32;
        self.need(
            self.read.is_some() || extended(*v) == *v,
            "an offset is outside signed 24 bits",
        );
        *v = extended(self.num(field, *v & 0x00ff_ffff));
    }

    fn src(&mut self, field: Field, v: &mut Src) {
        let code = match *v {
            Src::Sgpr(r) => u32::from(r),
            Src::Inline(c) => c.into(),
            Src::Scc => 253,
            Src::Lit(k) => {
                let one = self.lit.is_none_or(|other| other == k);
                self.need(
                    self.read.is_some() || one,
                    "two literals in one instruction",
                );
                self.lit = Some(k);
                255
            }
            Src::Vgpr(r) => 256 + u32::from(r),
        };
        *v = match self.num(field, code) {
            code @ 0..=127 => Src::Sgpr(code as u8),
            code @ (128..=208 | 240..=248) => Src::Inline(code as u8),
            253 => Src::Scc,
            255 => {
                if let Some(code) = self.read {
                    self.lit = code.get(usize::from(self.words)).copied();
                }
                self.need(self.lit.is_some(), "a literal runs past the code");
                Src::Lit(self.lit.unwrap_or(0))
            }
            code @ 256..=511 => Src::Vgpr((code - 256) as u8),
            _ => {
                self.need(false, "a source is dpp, an aperture or reserved");
                *v
            }
        };
    }

    fn vsrc(&mut self, field: Field, v: &mut Src) {
        self.need(
            self.read.is_some() || matches!(v, Src::Vgpr(_)),
            "a source can only be a vgpr here",
        );
        *v = Src::Vgpr(self.num(field, v.vgpr_index().unwrap_or(0).into()) as u8);
    }

    fn sdst(&mut self, field: Field, v: &mut Dst) {
        let r = match *v {
            Dst::Sgpr(r) => r,
            _ if self.read.is_none() => u8::MAX,
            _ => 0,
        };
        let r = self.num(field, r.into()) as u8;
        self.need(r < 128, "a scalar result is not in an sgpr");
        *v = Dst::Sgpr(r);
    }

    fn vdst(&mut self, field: Field, v: &mut Dst) {
        let r = match *v {
            Dst::Vgpr(r) => r,
            _ => 0,
        };
        self.need(
            self.read.is_some() || matches!(v, Dst::Vgpr(_)),
            "a vector result is not in a vgpr",
        );
        *v = Dst::Vgpr(self.num(field, r.into()) as u8);
    }

    fn valu_dst(&mut self, field: Field, i: &mut Inst) {
        match i.op {
            Op::VNop => {}
            Op::VReadfirstlaneB32 | Op::VReadlaneB32 => self.sdst(field, &mut i.dst),
            _ => self.vdst(field, &mut i.dst),
        }
    }

    fn first(&mut self, field: Field, i: &mut Inst) {
        const DPP16: u32 = 250;
        let second = |(at, bits): Field| (at + 32, bits);
        if self.read.is_some() {
            i.dpp = self.word as u32 & 0x1ff == DPP16;
        }
        if !i.dpp {
            return self.src(field, &mut i.src[0]);
        }
        self.num(field, DPP16);
        self.words += 1;
        if let Some(code) = self.read {
            self.need(code.len() > 1, "it runs past the code");
            self.word |= u128::from(code.get(1).copied().unwrap_or(0)) << 32;
        }
        self.vsrc(second(d::DPP16_VSRC0), &mut i.src[0]);
        i.dpp_ctrl = self.num(second(d::DPP16_DPP_CTRL), i.dpp_ctrl.into()) as u16;
        self.fixed(second(d::DPP16_ROW_MASK), 0xf);
        self.fixed(second(d::DPP16_BANK_MASK), 0xf);
        let mods = [
            (d::DPP16_SRC0_NEG, d::DPP16_SRC0_ABS),
            (d::DPP16_SRC1_NEG, d::DPP16_SRC1_ABS),
        ];
        let (neg, abs) = (i.neg, i.abs);
        (i.neg, i.abs) = (0, 0);
        for (k, (n, a)) in mods.into_iter().enumerate() {
            i.neg |= (self.num(second(n), (neg >> k & 1).into()) as u8) << k;
            i.abs |= (self.num(second(a), (abs >> k & 1).into()) as u8) << k;
        }
    }

    fn cpol(&mut self, scope: Field, hint: Field, i: &mut Inst) {
        self.byte(scope, &mut i.cpol.scope);
        self.byte(hint, &mut i.cpol.th);
    }

    fn image(&mut self, i: &mut Inst) {
        self.byte(d::VIMAGE_DIM, &mut i.img.dim);
        self.flag(d::VIMAGE_R128, &mut i.img.r128);
        self.flag(d::VIMAGE_D16, &mut i.img.d16);
        self.flag(d::VIMAGE_A16, &mut i.img.a16);
        self.byte(d::VIMAGE_DMASK, &mut i.img.dmask);
        self.byte(d::VIMAGE_VDATA, &mut i.img.data);
        self.byte(d::VIMAGE_RSRC, &mut i.img.rsrc);
        self.need(i.img.rsrc & 3 == 0, "image resource sgpr is not 4-aligned");
        self.cpol(d::VIMAGE_SCOPE, d::VIMAGE_TH, i);
        self.byte(d::VIMAGE_VADDR0, &mut i.img.addr[0]);
        self.byte(d::VIMAGE_VADDR1, &mut i.img.addr[1]);
        self.byte(d::VIMAGE_VADDR2, &mut i.img.addr[2]);
        self.byte(d::VIMAGE_VADDR3, &mut i.img.addr[3]);
    }

    fn dual(&mut self, i: &mut Inst) {
        let nothing = Dual {
            op: Op::VMovB32,
            dst: 0,
            src: [Src::ZERO; 3],
        };
        let mut y = i.dual.unwrap_or(nothing);
        for (field, op) in [(d::VOPDXY_OPX, &mut i.op), (d::VOPDXY_OPY, &mut y.op)] {
            let code = self.num(field, op.dual().map_or(0, Op::code));
            let base = Op::find(Enc::VOPDXY, code).and_then(|o| DUALS.iter().find(|t| t.0 == o));
            self.need(base.is_some(), "no half of a VOPD has the opcode");
            *op = base.map_or(*op, |t| t.1);
        }
        self.src(d::VOPDXY_SRCX0, &mut i.src[0]);
        self.src(d::VOPDXY_SRCY0, &mut y.src[0]);
        if i.op != Op::VMovB32 {
            self.vsrc(d::VOPDXY_VSRCX1, &mut i.src[1]);
        }
        if y.op != Op::VMovB32 {
            self.vsrc(d::VOPDXY_VSRCY1, &mut y.src[1]);
        }
        self.vdst(d::VOPDXY_VDSTX, &mut i.dst);
        if let Dst::Vgpr(x) = i.dst {
            y.dst = (self.num(d::VOPDXY_VDSTY, (y.dst >> 1).into()) as u8) << 1 | !x & 1;
            if y.op == Op::VFmacF32 {
                y.src[2] = Src::Vgpr(y.dst);
            }
        }
        i.dual = Some(y);
    }

    fn go_over(&mut self, i: &mut Inst) {
        let op = i.op;
        match i.enc {
            Enc::SOP1 => {
                if !matches!(op, Op::SSetpcB64 | Op::SBarrierSignal) {
                    self.sdst(d::SOP1_SDST, &mut i.dst);
                }
                if op != Op::SGetpcB64 {
                    self.src(d::SOP1_SSRC0, &mut i.src[0]);
                }
            }
            Enc::SOP2 => {
                self.sdst(d::SOP2_SDST, &mut i.dst);
                self.src(d::SOP2_SSRC0, &mut i.src[0]);
                self.src(d::SOP2_SSRC1, &mut i.src[1]);
            }
            Enc::SOPC => {
                self.src(d::SOPC_SSRC0, &mut i.src[0]);
                self.src(d::SOPC_SSRC1, &mut i.src[1]);
            }
            Enc::SOPK => {
                self.sdst(d::SOPK_SDST, &mut i.dst);
                i.imm = self.num(d::SOPK_SIMM16, i.imm.into()) as u16;
            }
            Enc::SOPP => i.imm = self.num(d::SOPP_SIMM16, i.imm.into()) as u16,
            Enc::SMEM => {
                self.sdst(d::SMEM_SDATA, &mut i.dst);
                self.need(i.mem.base & 1 == 0, "smem base sgpr is odd");
                i.mem.base = self.num(d::SMEM_SBASE, u32::from(i.mem.base) / 2) as u8 * 2;
                self.byte(d::SMEM_SOFFSET, &mut i.mem.soffset);
                self.signed(d::SMEM_IOFFSET, &mut i.mem.offset);
                self.cpol(d::SMEM_SCOPE, d::SMEM_TH, i);
            }
            Enc::VOP1 => {
                self.first(d::VOP1_SRC0, i);
                self.valu_dst(d::VOP1_VDST, i);
            }
            Enc::VOP2 => {
                self.first(d::VOP2_SRC0, i);
                self.vsrc(d::VOP2_VSRC1, &mut i.src[1]);
                self.vdst(d::VOP2_VDST, &mut i.dst);
                if matches!(op, Op::VCndmaskB32 | Op::VAddCoCiU32) {
                    i.src[2] = Src::VCC;
                }
                if op == Op::VAddCoCiU32 {
                    i.sdst = Dst::VCC;
                }
            }
            Enc::VOPC => {
                self.src(d::VOPC_SRC0, &mut i.src[0]);
                self.vsrc(d::VOPC_VSRC1, &mut i.src[1]);
                i.sdst = Dst::VCC;
            }
            Enc::VOP3 | Enc::VOP3_SDST => {
                if op.enc() == Enc::VOPC {
                    self.sdst(d::VOP3_VDST, &mut i.sdst);
                } else {
                    self.valu_dst(d::VOP3_VDST, i);
                }
                if i.enc == Enc::VOP3 {
                    self.byte(d::VOP3_ABS, &mut i.abs);
                    self.byte(d::VOP3_OPSEL, &mut i.opsel);
                } else {
                    self.sdst(d::VOP3_SDST_SDST, &mut i.sdst);
                }
                self.flag(d::VOP3_CLAMP, &mut i.clamp);
                self.byte(d::VOP3_OMOD, &mut i.omod);
                self.byte(d::VOP3_NEG, &mut i.neg);
                self.sources(i, op.shape().srcs.into());
            }
            Enc::VOP3P => {
                self.vdst(d::VOP3P_VDST, &mut i.dst);
                self.byte(d::VOP3P_NEG_HI, &mut i.abs);
                self.byte(d::VOP3P_NEG, &mut i.neg);
                self.flag(d::VOP3P_CLAMP, &mut i.clamp);
                let sel = u32::from(i.opsel);
                i.opsel = (self.num(d::VOP3P_OPSEL, sel & 7)
                    | self.num(d::VOP3P_OPSEL_HI_0, sel >> 3 & 3) << 3
                    | self.num(d::VOP3P_OPSEL_HI_2, sel >> 5) << 5) as u8;
                self.sources(i, 3);
            }
            Enc::VINTERP => {
                self.vdst(d::VINTERP_VDST, &mut i.dst);
                self.byte(d::VINTERP_WAIT_EXP, &mut i.wait_exp);
                self.byte(d::VINTERP_OPSEL, &mut i.opsel);
                self.byte(d::VINTERP_NEG, &mut i.neg);
                self.flag(d::VINTERP_CLAMP, &mut i.clamp);
                self.sources(i, 3);
                self.need(self.lit.is_none(), "it cannot take a literal");
            }
            Enc::VOPDXY => self.dual(i),
            Enc::VDSDIR => {
                self.vdst(d::VDSDIR_VDST, &mut i.dst);
                self.byte(d::VDSDIR_WAIT_VA_VDST, &mut i.ldsdir.wait_vdst);
                self.flag(d::VDSDIR_WAIT_VM_VSRC, &mut i.ldsdir.wait_vsrc);
                self.byte(d::VDSDIR_ATTR, &mut i.ldsdir.attr);
                self.byte(d::VDSDIR_ATTR_CHAN, &mut i.ldsdir.chan);
            }
            Enc::VEXPORT => {
                self.byte(d::VEXPORT_TGT, &mut i.exp.target);
                self.byte(d::VEXPORT_EN, &mut i.exp.en);
                self.flag(d::VEXPORT_DONE, &mut i.exp.done);
                self.flag(d::VEXPORT_ROW_EN, &mut i.exp.row_en);
                self.byte(d::VEXPORT_VSRC0, &mut i.exp.vsrc[0]);
                self.byte(d::VEXPORT_VSRC1, &mut i.exp.vsrc[1]);
                self.byte(d::VEXPORT_VSRC2, &mut i.exp.vsrc[2]);
                self.byte(d::VEXPORT_VSRC3, &mut i.exp.vsrc[3]);
            }
            Enc::VDS => {
                if op.is(STORE) && i.dst == Dst::None {
                    i.dst = Dst::Vgpr(0);
                }
                self.vdst(d::VDS_VDST, &mut i.dst);
                self.byte(d::VDS_ADDR, &mut i.mem.base);
                self.byte(d::VDS_DATA0, &mut i.mem.data);
                self.byte(d::VDS_DATA1, &mut i.mem.data1);
                let offset = i.mem.offset;
                i.mem.offset = self.num(d::VDS_OFFSET0, offset & 0xff)
                    | self.num(d::VDS_OFFSET1, offset >> 8) << 8;
            }
            Enc::VBUFFER => {
                self.byte(d::VBUFFER_RSRC, &mut i.mem.base);
                self.need(i.mem.base & 3 == 0, "buffer resource sgpr is not 4-aligned");
                self.byte(d::VBUFFER_SOFFSET, &mut i.mem.soffset);
                self.byte(d::VBUFFER_VADDR, &mut i.mem.vaddr);
                self.byte(d::VBUFFER_VDATA, &mut i.mem.data);
                i.mem.offset = self.num(d::VBUFFER_IOFFSET, i.mem.offset);
                self.flag(d::VBUFFER_OFFEN, &mut i.mem.offen);
                self.flag(d::VBUFFER_IDXEN, &mut i.mem.idxen);
                self.flag(d::VBUFFER_TFE, &mut i.mem.tfe);
                self.fixed(d::VBUFFER_FORMAT, 1);
                self.cpol(d::VBUFFER_SCOPE, d::VBUFFER_TH, i);
                if i.gives_back() {
                    i.dst = Dst::Vgpr(i.mem.data);
                }
            }
            Enc::VGLOBAL => {
                self.byte(d::VGLOBAL_SADDR, &mut i.mem.base);
                self.need(
                    i.mem.base == NULL || i.mem.base & 1 == 0,
                    "global base sgpr is odd",
                );
                self.byte(d::VGLOBAL_VADDR, &mut i.mem.vaddr);
                self.byte(d::VGLOBAL_VSRC, &mut i.mem.data);
                self.signed(d::VGLOBAL_IOFFSET, &mut i.mem.offset);
                self.cpol(d::VGLOBAL_SCOPE, d::VGLOBAL_TH, i);
                if op.is(LOAD) || i.gives_back() {
                    self.vdst(d::VGLOBAL_VDST, &mut i.dst);
                }
            }
            Enc::VSCRATCH => {
                self.byte(d::VSCRATCH_SADDR, &mut i.mem.base);
                self.byte(d::VSCRATCH_VADDR, &mut i.mem.vaddr);
                self.flag(d::VSCRATCH_SVE, &mut i.mem.offen);
                self.byte(d::VSCRATCH_VSRC, &mut i.mem.data);
                self.signed(d::VSCRATCH_IOFFSET, &mut i.mem.offset);
                self.cpol(d::VSCRATCH_SCOPE, d::VSCRATCH_TH, i);
                if op.is(LOAD) {
                    self.vdst(d::VSCRATCH_VDST, &mut i.dst);
                }
            }
            Enc::VIMAGE => {
                self.image(i);
                self.flag(d::VIMAGE_TFE, &mut i.img.tfe);
                self.byte(d::VIMAGE_VADDR4, &mut i.img.addr[4]);
                if i.gives_back() {
                    i.dst = Dst::Vgpr(i.img.data);
                }
            }
            Enc::VSAMPLE => {
                self.image(i);
                self.flag(d::VSAMPLE_TFE, &mut i.img.tfe);
                self.flag(d::VSAMPLE_LWE, &mut i.img.lwe);
                self.flag(d::VSAMPLE_UNORM, &mut i.img.unrm);
                self.byte(d::VSAMPLE_SAMP, &mut i.img.samp);
                self.need(i.img.samp & 3 == 0, "sampler sgpr is not 4-aligned");
            }
        }
        if i.op == Op::VFmacF32
            && let Dst::Vgpr(r) = i.dst
        {
            i.src[2] = Src::Vgpr(r);
        }
    }

    fn sources(&mut self, i: &mut Inst, n: usize) {
        let fields = [d::VOP3_SRC0, d::VOP3_SRC1, d::VOP3_SRC2];
        for (k, (field, src)) in fields.into_iter().zip(&mut i.src).enumerate() {
            if k < n {
                self.src(field, src);
            } else {
                self.num(field, 0x80);
            }
        }
    }
}

impl Inst {
    pub fn new(op: Op) -> Self {
        let enc = op.enc();
        Self {
            op,
            enc,
            unit: enc.unit(),
            words: enc.layout().words,
            dst: Dst::None,
            sdst: Dst::None,
            src: [Src::ZERO; 3],
            dual: None,
            neg: 0,
            abs: 0,
            clamp: false,
            omod: 0,
            opsel: 0,
            dpp: false,
            dpp_ctrl: 0,
            wait_exp: 7,
            imm: 0,
            cpol: Cpol::DEFAULT,
            mem: Mem::default(),
            img: Img::default(),
            exp: Exp::default(),
            ldsdir: LdsDir::default(),
        }
    }

    pub fn wide(op: Op) -> Self {
        let sdst = op.enc() == Enc::VOP3_SDST || op == Op::VAddCoCiU32;
        Self {
            enc: if sdst { Enc::VOP3_SDST } else { Enc::VOP3 },
            words: Enc::VOP3.layout().words,
            ..Self::new(op)
        }
    }

    fn gives_back(&self) -> bool {
        self.op.is(ATOMIC) && self.cpol.th & 1 != 0
    }

    pub fn encode(&self) -> Result<([u32; 3], usize), &'static str> {
        let Layout {
            mark,
            is,
            op,
            words,
        } = self.enc.layout();
        let mut f = Fields {
            word: 0,
            read: None,
            words,
            lit: None,
            wrong: None,
        };
        f.num(mark, is);
        let from = WIDENED.iter().find(|w| w.0 == self.op.enc());
        match self.enc {
            Enc::VOPDXY => {}
            Enc::VOP3 | Enc::VOP3_SDST => {
                f.num(op, self.op.code() + from.map_or(0, |w| w.1));
            }
            _ => {
                f.num(op, self.op.code());
            }
        }
        f.go_over(&mut self.clone());
        if let Some(rule) = f.wrong {
            return Err(rule);
        }
        let mut n = usize::from(f.words);
        let mut out = [f.word as u32, (f.word >> 32) as u32, (f.word >> 64) as u32];
        if let Some(lit) = f.lit {
            out[n] = lit;
            n += 1;
        }
        Ok((out, n))
    }

    pub(super) fn read(code: &[u32]) -> Result<Self, &'static str> {
        let first = *code.first().ok_or("it runs past the code")?;
        let enc = Enc::of(first).ok_or("no encoding is marked so")?;
        let Layout {
            mark, op, words, ..
        } = enc.layout();
        let held = code
            .get(..usize::from(words))
            .ok_or("it runs past the code")?;
        let word = held.iter().rev().fold(0, |w, &x| w << 32 | u128::from(x));
        let mut f = Fields {
            word,
            read: Some(code),
            words,
            lit: None,
            wrong: None,
        };
        f.num(mark, 0);
        let mut i = match enc {
            Enc::VOPDXY => Self {
                enc,
                words,
                ..Self::new(Op::VMovB32)
            },
            Enc::VOP3 | Enc::VOP3_SDST => {
                Self::wide(Op::find_wide(f.num(op, 0)).ok_or("no VOP3 has the opcode")?)
            }
            _ => Self::new(Op::find(enc, f.num(op, 0)).ok_or("its encoding has no such opcode")?),
        };
        f.go_over(&mut i);
        f.need(f.word == 0, "it has bits set that nothing here knows");
        i.words = f.words + u8::from(f.lit.is_some());
        f.wrong.map_or(Ok(i), Err)
    }
}
