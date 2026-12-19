use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Reverse;

use super::isa_defs as d;
use crate::WaveSize;

/// Architectural register file sizes on GFX12 (`s0..s105`, `v0..v255`).
pub const MAX_SGPRS: u8 = 106;
pub const MAX_VGPRS: u16 = 256;

/// GFX12 hardware register / operand encoding (9-bit field in VOP3, 8-bit in
/// SOP/VOP1/VOP2/VOPC).
///
/// Notable GFX11/GFX12 special SGPR encodings (verified against LLVM 23.1.6):
/// - `s0..s105`  : 0x00..0x69
/// - `vcc_lo`    : 0x6a, `vcc_hi` : 0x6b
/// - `ttmp0..15` : 0x6c..0x7b (`ttmp7 = 0x73`, `ttmp9 = 0x75`)
/// - `null`      : 0x7c (124; swapped with `m0` starting in GFX11)
/// - `m0`        : 0x7d (125)
/// - `exec_lo`   : 0x7e (126), `exec_hi` : 0x7f (127)
/// - inline ints : 0..=64 -> 0x80..=0xc0; -1..=-16 -> 0xc1..=0xd0
/// - inline f32  : 0.5,-0.5,1.0,-1.0,2.0,-2.0,4.0,-4.0 -> 0xf0..=0xf7
/// - literal     : 0xff (followed by one 32-bit literal dword)
/// - `v0..v255`  : 0x100..=0x1ff
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Src {
    Sgpr(u8),
    VccLo,
    VccHi,
    Ttmp(u8),
    Null,
    M0,
    ExecLo,
    ExecHi,
    Inline(u8),
    Lit(u32),
    Vgpr(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sdst {
    Sgpr(u8),
    VccLo,
    VccHi,
    Null,
    M0,
    ExecLo,
    ExecHi,
}

impl Sdst {
    #[inline]
    pub const fn enc(self) -> u32 {
        match self {
            Self::Sgpr(r) => r as u32,
            Self::VccLo => 0x6a,
            Self::VccHi => 0x6b,
            Self::Null => 0x7c,
            Self::M0 => 0x7d,
            Self::ExecLo => 0x7e,
            Self::ExecHi => 0x7f,
        }
    }

    #[inline]
    pub const fn as_src(self) -> Src {
        match self {
            Self::Sgpr(r) => Src::Sgpr(r),
            Self::VccLo => Src::VccLo,
            Self::VccHi => Src::VccHi,
            Self::Null => Src::Null,
            Self::M0 => Src::M0,
            Self::ExecLo => Src::ExecLo,
            Self::ExecHi => Src::ExecHi,
        }
    }
}

/// GFX12 `s_wait_alu` (`s_waitcnt_depctr`) canonical masks for individual
/// dependency counters (verified against LLVM 23.1.6).
pub const WAIT_ALU_SA_SDST_0: u16 = 0xff9e;
pub const WAIT_ALU_VA_VCC_0: u16 = 0xff9d;
pub const WAIT_ALU_VA_SDST_0: u16 = 0xf19f;
pub const WAIT_ALU_VA_VDST_0: u16 = 0x0f9f;

/// GFX12 `s_delay_alu` `instid` base encodings.
pub const VALU_DEP_1: u16 = 1;
pub const TRANS32_DEP_1: u16 = 5;
pub const SALU_CYCLE_1: u16 = 9;

/// GFX12 workgroup barrier ID (`-1` inline constant for `s_barrier_signal`,
/// `0xffff` for `s_barrier_wait`).
pub const BARRIER_WORKGROUP_SRC: Src = Src::Inline(0xc1);
pub const BARRIER_WORKGROUP_IMM: u16 = 0xffff;

/// GFX12 cache policy bits (`scope | (temporal_hint << 2)`). The scope says
/// how far an access is coherent: device scope (2) goes to the l2, past the
/// l0s. The temporal hint says only how long a line should stay, and 3 is no
/// bypass: a load's last use, which discards the line, and a store's stay
/// dirty (`ac_shader_util.h`, `gfx12_load_temporal_hint`).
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

    #[inline]
    pub const fn enc(self) -> u32 {
        ((self.scope & 0x3) as u32) | (((self.th & 0x7) as u32) << 2)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vop3pMods {
    pub op_sel: [bool; 3],
    pub op_sel_hi: [bool; 3],
    pub neg_lo: [bool; 3],
    pub neg_hi: [bool; 3],
    pub clamp: bool,
}

impl Default for Vop3pMods {
    fn default() -> Self {
        Self {
            op_sel: [false; 3],
            op_sel_hi: [true; 3],
            neg_lo: [false; 3],
            neg_hi: [false; 3],
            clamp: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Vop3Mods {
    pub abs: [bool; 3],
    pub neg: [bool; 3],
    pub clamp: bool,
    pub omod: u8,
}

/// A `buffer_load_*` or `buffer_store_*` (3 dwords). `srsrc` is the first
/// of the 4 sgprs of the `SQ_BUF_RSRC` descriptor (4-aligned), `soffset` an
/// sgpr or `Sdst::Null` (gfx12 uses `null`, never inline `0`), `offset` an
/// unsigned 24-bit byte offset.
#[derive(Debug, Clone, Copy)]
pub struct VBuffer {
    pub op: u32,
    pub vdata: u8,
    pub vaddr: u8,
    pub srsrc: u8,
    pub soffset: Sdst,
    pub offset: u32,
    pub offen: bool,
    pub idxen: bool,
    pub cpol: Cpol,
}

/// A `global_*` access (`VGLOBAL`, 3 dwords): either a 64-bit SGPR base in
/// `saddr` (even) plus 32-bit `vaddr`, or `Sdst::Null` with a 64-bit VGPR
/// pair in `vaddr..vaddr+2`, plus signed 24-bit `offset`. `vdst` is written
/// only by a load or an atomic that returns.
#[derive(Debug, Clone, Copy)]
pub struct VGlobal {
    pub op: u32,
    pub vdst: u8,
    pub vaddr: u8,
    pub vsrc: u8,
    pub saddr: Sdst,
    pub offset: i32,
    pub cpol: Cpol,
}

#[derive(Debug, Clone, Copy)]
pub struct VScratch {
    pub op: u32,
    pub vdst: u8,
    pub vaddr: Option<u8>,
    pub vsrc: u8,
    pub saddr: Sdst,
    pub offset: i32,
    pub cpol: Cpol,
}

/// An `image_load` or `image_store` (`VIMAGE`, 3 dwords). `dim`: 0 = 1D,
/// 1 = 2D, 2 = 3D, 3 = CUBE, 4 = 1D_ARRAY, 5 = 2D_ARRAY. `srsrc` is the
/// first of the image's 8 sgprs (4-aligned); `vaddrs` up to 5 coordinate
/// vgprs (unused slots 0).
#[derive(Debug, Clone, Copy)]
pub struct VImage {
    pub op: u32,
    pub vdata: u8,
    pub vaddrs: [u8; 5],
    pub srsrc: u8,
    pub dmask: u8,
    pub dim: u8,
    pub cpol: Cpol,
}

/// An `image_sample*` (`VSAMPLE`, 3 dwords): `srsrc` the first of the
/// image's 8 sgprs, `ssamp` the first of the sampler's 4, both 4-aligned;
/// up to 4 address vgprs, each its own (unused slots 0).
#[derive(Debug, Clone, Copy)]
pub struct VSample {
    pub op: u32,
    pub vdata: u8,
    pub vaddrs: [u8; 4],
    pub srsrc: u8,
    pub ssamp: u8,
    pub dmask: u8,
    pub dim: u8,
}

impl Src {
    pub const fn above(self) -> Self {
        match self {
            Self::Sgpr(r) => Self::Sgpr(r + 1),
            Self::VccLo => Self::VccHi,
            Self::ExecLo => Self::ExecHi,
            other => other,
        }
    }

    pub const fn imm_u32(v: u32) -> Self {
        let s = v as i32;
        if s >= 0 && s <= 64 {
            Self::Inline(0x80 + s as u8)
        } else if s >= -16 && s <= -1 {
            Self::Inline(0xc0 + (-s) as u8)
        } else {
            Self::Lit(v)
        }
    }

    pub const fn imm_f32_bits(bits: u32) -> Self {
        match bits {
            // +0.0 == int 0
            0x0000_0000 => Self::Inline(0x80),
            // 0.5
            0x3f00_0000 => Self::Inline(0xf0),
            // -0.5
            0xbf00_0000 => Self::Inline(0xf1),
            // 1.0
            0x3f80_0000 => Self::Inline(0xf2),
            // -1.0
            0xbf80_0000 => Self::Inline(0xf3),
            // 2.0
            0x4000_0000 => Self::Inline(0xf4),
            // -2.0
            0xc000_0000 => Self::Inline(0xf5),
            // 4.0
            0x4080_0000 => Self::Inline(0xf6),
            // -4.0
            0xc080_0000 => Self::Inline(0xf7),
            _ => Self::Lit(bits),
        }
    }

    #[inline]
    pub const fn enc(self) -> u32 {
        match self {
            Self::Sgpr(r) => r as u32,
            Self::VccLo => 0x6a,
            Self::VccHi => 0x6b,
            Self::Ttmp(t) => 0x6c + t as u32,
            Self::Null => 0x7c,
            Self::M0 => 0x7d,
            Self::ExecLo => 0x7e,
            Self::ExecHi => 0x7f,
            Self::Inline(c) => c as u32,
            Self::Lit(_) => 0xff,
            Self::Vgpr(v) => 0x100 + v as u32,
        }
    }

    const fn exists(self) -> bool {
        match self {
            Self::Sgpr(r) => r < MAX_SGPRS,
            Self::Ttmp(t) => t <= 15,
            _ => true,
        }
    }

    #[inline]
    pub const fn lit(self) -> Option<u32> {
        match self {
            Self::Lit(v) => Some(v),
            _ => None,
        }
    }

    #[inline]
    pub const fn is_vgpr(self) -> bool {
        matches!(self, Self::Vgpr(_))
    }

    #[inline]
    pub const fn vgpr_index(self) -> Option<u8> {
        match self {
            Self::Vgpr(v) => Some(v),
            _ => None,
        }
    }
}

/// One half (X or Y slot) of a GFX12 VOPD dual-issue instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VopdOp {
    pub op: u32,
    pub vdst: u8,
    pub src0: Src,
    pub vsrc1: u8,
}

/// Encodes a GFX12 VOPD (`VOPDXY`) pair if it meets hardware slot, parity,
/// VGPR read-port bank, and literal constraints.
pub fn vopd_words(x: VopdOp, y: VopdOp) -> Option<([u32; 3], usize)> {
    if x.op >= 16 || y.op >= 32 || (x.vdst & 1) == (y.vdst & 1) {
        return None;
    }
    if let (Src::Vgpr(a), Src::Vgpr(b)) = (x.src0, y.src0)
        && a != b
        && (a & 3) == (b & 3)
    {
        return None;
    }
    let uses_v1 = |op: u32| op != d::OP_V_DUAL_MOV_B32;
    if uses_v1(x.op) && uses_v1(y.op) && x.vsrc1 != y.vsrc1 && (x.vsrc1 & 3) == (y.vsrc1 & 3) {
        return None;
    }
    let lit = match (x.src0.lit(), y.src0.lit()) {
        (Some(a), Some(b)) if a != b => return None,
        (Some(a), _) | (_, Some(a)) => Some(a),
        (None, None) => None,
    };
    let w0 = (0b110010u32 << 26)
        | ((x.op & 0xf) << 22)
        | ((y.op & 0x1f) << 17)
        | (u32::from(x.vsrc1) << 9)
        | (x.src0.enc() & 0x1ff);
    let w1 = (u32::from(x.vdst) << 24)
        | (u32::from(y.vdst >> 1) << 17)
        | (u32::from(y.vsrc1) << 9)
        | (y.src0.enc() & 0x1ff);
    Some(match lit {
        Some(k) => ([w0, w1, k], 3),
        None => ([w0, w1, 0], 2),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Label(pub usize);

/// The src0 that says a DPP16 dword follows.
const DPP16_SRC: u32 = 0xfa;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsmError(pub String);

impl core::fmt::Display for AsmError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for AsmError {}

#[derive(Default)]
pub struct Asm {
    code: Vec<u32>,
    labels: Vec<Option<usize>>,
    fixups: Vec<(usize, Label)>,
    data: Vec<u32>,
    /// Each literal that holds the distance from the instruction at the
    /// second position to the data.
    to_data: Vec<(usize, usize)>,
    /// The first operand rule an instruction broke. `finish` returns it, so
    /// no caller checks each instruction and no input can panic the encoder.
    broken: Option<&'static str>,
    /// Index of the most recent `s_wait_*` emitted with no label bound after it.
    last_wait: Option<usize>,
}

impl Asm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn dwords(&self) -> &[u32] {
        &self.code
    }

    pub fn is_empty(&self) -> bool {
        self.code.is_empty()
    }

    pub fn new_label(&mut self) -> Label {
        let id = self.labels.len();
        self.labels.push(None);
        Label(id)
    }

    fn need(&mut self, ok: bool, rule: &'static str) {
        if !ok {
            self.broken.get_or_insert(rule);
        }
    }

    fn src(&mut self, s: Src) -> u32 {
        self.need(s.exists(), "register index out of range");
        s.enc()
    }

    fn sdst(&mut self, d: Sdst) -> u32 {
        self.src(d.as_src())
    }

    fn ssrc(&mut self, s: Src) -> u32 {
        self.need(!s.is_vgpr(), "scalar instruction with a vgpr source");
        self.src(s)
    }

    pub fn set_data(&mut self, data: Vec<u32>) {
        self.data = data;
    }

    /// `s_getpc_b64 s[lo:lo+1]`, giving the address of what follows it,
    /// which `add_data_offset` names.
    pub fn getpc(&mut self, lo: u8) -> usize {
        self.sop1(d::OP_S_GETPC_B64, Sdst::Sgpr(lo), Src::Sgpr(0));
        self.code.len()
    }

    pub fn add_data_offset(&mut self, lo: u8, from: usize) {
        self.sop2(
            d::OP_S_ADD_CO_U32,
            Sdst::Sgpr(lo),
            Src::Sgpr(lo),
            Src::Lit(0),
        );
        self.to_data.push((self.code.len() - 1, from));
    }

    pub fn bind(&mut self, label: Label) {
        self.need(self.labels[label.0].is_none(), "label bound twice");
        self.labels[label.0] = Some(self.code.len());
        self.last_wait = None;
    }

    fn emit_lit(&mut self, srcs: &[Src]) {
        let mut lit = None;
        for &s in srcs {
            if let Some(v) = s.lit() {
                self.need(
                    lit.is_none_or(|prev| prev == v),
                    "two distinct literals in one instruction",
                );
                lit = Some(v);
            }
        }
        if let Some(v) = lit {
            self.code.push(v);
        }
    }

    pub fn sop1(&mut self, op: u32, dst: Sdst, src0: Src) {
        let w = (0b101111101u32 << 23)
            | (self.sdst(dst) << 16)
            | ((op & 0xff) << 8)
            | (self.ssrc(src0) & 0xff);
        self.code.push(w);
        self.emit_lit(&[src0]);
    }

    pub fn sop2(&mut self, op: u32, dst: Sdst, src0: Src, src1: Src) {
        let w = (0b10u32 << 30)
            | ((op & 0x7f) << 23)
            | (self.sdst(dst) << 16)
            | ((self.ssrc(src1) & 0xff) << 8)
            | (self.ssrc(src0) & 0xff);
        self.code.push(w);
        self.emit_lit(&[src0, src1]);
    }

    pub fn sopc(&mut self, op: u32, src0: Src, src1: Src) {
        let w = (0b101111110u32 << 23)
            | ((op & 0x7f) << 16)
            | ((self.ssrc(src1) & 0xff) << 8)
            | (self.ssrc(src0) & 0xff);
        self.code.push(w);
        self.emit_lit(&[src0, src1]);
    }

    pub fn sopk(&mut self, op: u32, dst: Sdst, imm16: u16) {
        let w = (0b1011u32 << 28) | ((op & 0x1f) << 23) | (self.sdst(dst) << 16) | u32::from(imm16);
        self.code.push(w);
    }

    pub fn sopp(&mut self, op: u32, imm16: u16) {
        self.code.push(sopp(op, imm16));
    }

    /// Emit an `s_wait_*` SOPP, coalescing into the immediately preceding wait
    /// when no label or other instruction sits between them.
    pub fn wait_sopp(&mut self, op: u32, imm16: u16) {
        if let Some(at) = self.last_wait
            && at + 1 == self.code.len()
        {
            let prev = self.code[at];
            let prev_op = (prev >> 16) & 0x7f;
            let prev_imm = (prev & 0xffff) as u16;
            if let Some(merged) = merge_wait(prev_op, prev_imm, op, imm16) {
                self.code[at] = merged;
                return;
            }
        }
        let at = self.code.len();
        self.sopp(op, imm16);
        self.last_wait = Some(at);
    }

    pub fn sopp_branch(&mut self, op: u32, target: Label) {
        let pos = self.code.len();
        self.sopp(op, 0);
        self.fixups.push((pos, target));
    }

    /// Emit a GFX12 SMEM load (`s_load_b32/b64/b128/b256`).
    /// `sbase` is the base SGPR pair index (must be even).
    /// `offset` is a signed 24-bit byte offset; `soffset` is an SGPR or `Sdst::Null`.
    pub fn smem_load(
        &mut self,
        op: u32,
        sdata: u8,
        sbase: u8,
        offset: i32,
        soffset: Sdst,
        cpol: Cpol,
    ) {
        self.need(sbase & 1 == 0, "smem base sgpr is odd");
        self.need(
            (-(1 << 23)..(1 << 23)).contains(&offset),
            "smem offset outside signed 24 bits",
        );
        let dw0 = (0b111101u32 << 26)
            | (cpol.enc() << 21)
            | ((op & 0xff) << 13)
            | ((sdata as u32 & 0x7f) << 6)
            | ((sbase as u32) >> 1);
        let dw1 = (self.sdst(soffset) << 25) | ((offset as u32) & 0x00ff_ffff);
        self.code.push(dw0);
        self.code.push(dw1);
    }

    pub fn vop1(&mut self, op: u32, vdst: u8, src0: Src) {
        let w = (0b0111111u32 << 25)
            | ((vdst as u32) << 17)
            | ((op & 0xff) << 9)
            | (self.src(src0) & 0x1ff);
        self.code.push(w);
        self.emit_lit(&[src0]);
    }

    pub fn v_readfirstlane(&mut self, sdst: Sdst, vsrc0: u8) {
        let w = (0b0111111u32 << 25)
            | ((self.sdst(sdst) & 0xff) << 17)
            | ((d::OP_V_READFIRSTLANE_B32 & 0xff) << 9)
            | (Src::Vgpr(vsrc0).enc() & 0x1ff);
        self.code.push(w);
    }

    /// VOP2 (`e32`): `src0` may be SGPR/VGPR/inline/literal; `vsrc1` must be a VGPR.
    pub fn vop2(&mut self, op: u32, vdst: u8, src0: Src, vsrc1: u8) {
        let w = ((op & 0x3f) << 25)
            | ((vdst as u32) << 17)
            | ((vsrc1 as u32) << 9)
            | (self.src(src0) & 0x1ff);
        self.code.push(w);
        self.emit_lit(&[src0]);
    }

    /// VOPD (`VOPDXY`): dual-issue two wave32 VALU instructions in one cycle.
    pub fn vopd(&mut self, x: VopdOp, y: VopdOp) {
        self.src(x.src0);
        self.src(y.src0);
        if let Some((words, n)) = vopd_words(x, y) {
            self.code.extend_from_slice(&words[..n]);
        } else {
            self.broken = Some("illegal VOPD pair");
        }
    }

    /// The second dword of DPP16: `src0` read through the quad permute
    /// `perm` (lane `i` of each quad reads lane `perm >> 2i & 3`), every row
    /// and bank written.
    fn dpp16(&mut self, src0: u8, perm: u8) {
        self.code
            .push((0xf << 28) | (0xf << 24) | ((perm as u32) << 8) | (src0 as u32));
    }

    pub fn vop2_dpp(&mut self, op: u32, vdst: u8, src0: u8, vsrc1: u8, perm: u8) {
        self.code
            .push(((op & 0x3f) << 25) | ((vdst as u32) << 17) | ((vsrc1 as u32) << 9) | DPP16_SRC);
        self.dpp16(src0, perm);
    }

    pub fn vop1_dpp(&mut self, op: u32, vdst: u8, src0: u8, perm: u8) {
        self.code
            .push((0b0111111u32 << 25) | ((vdst as u32) << 17) | ((op & 0xff) << 9) | DPP16_SRC);
        self.dpp16(src0, perm);
    }
    pub fn vop3p(&mut self, op: u32, dst: u8, src: [Src; 3], mods: Vop3pMods) {
        let bits3 = |b: [bool; 3]| (b[0] as u32) | ((b[1] as u32) << 1) | ((b[2] as u32) << 2);
        let dw0 = (0b1100_1100u32 << 24)
            | ((op & 0x7f) << 16)
            | ((mods.clamp as u32) << 15)
            | ((mods.op_sel_hi[2] as u32) << 14)
            | (bits3(mods.op_sel) << 11)
            | (bits3(mods.neg_hi) << 8)
            | (dst as u32);
        let dw1 = (bits3(mods.neg_lo) << 29)
            | ((mods.op_sel_hi[1] as u32) << 28)
            | ((mods.op_sel_hi[0] as u32) << 27)
            | ((self.src(src[2]) & 0x1ff) << 18)
            | ((self.src(src[1]) & 0x1ff) << 9)
            | (self.src(src[0]) & 0x1ff);
        self.code.push(dw0);
        self.code.push(dw1);
        self.emit_lit(&src);
    }

    /// VOP3 (`e64`): `vop3_op` is the full 10-bit VOP3 opcode:
    /// - native VOP3: `d::OP_*` as extracted
    /// - promoted VOP2: `d::OP_* + d::VOP3_FROM_VOP2`
    /// - promoted VOP1: `d::OP_* + d::VOP3_FROM_VOP1`
    /// - promoted VOPC: `d::OP_* + d::VOP3_FROM_VOPC` (`dst` is an SGPR/vcc encoding!)
    pub fn vop3(&mut self, vop3_op: u32, dst: u8, src0: Src, src1: Src, src2: Src, mods: Vop3Mods) {
        let abs = (mods.abs[0] as u32) | ((mods.abs[1] as u32) << 1) | ((mods.abs[2] as u32) << 2);
        let dw0 = (0b110101u32 << 26)
            | ((vop3_op & 0x3ff) << 16)
            | ((mods.clamp as u32) << 15)
            | (abs << 8)
            | (dst as u32);
        let neg = (mods.neg[0] as u32) | ((mods.neg[1] as u32) << 1) | ((mods.neg[2] as u32) << 2);
        let dw1 = (neg << 29)
            | (((mods.omod & 0x3) as u32) << 27)
            | ((self.src(src2) & 0x1ff) << 18)
            | ((self.src(src1) & 0x1ff) << 9)
            | (self.src(src0) & 0x1ff);
        self.code.push(dw0);
        self.code.push(dw1);
        self.emit_lit(&[src0, src1, src2]);
    }

    /// VOP3 with a lane mask out, `sdst` where VOP3 has its source modifiers.
    pub fn vop3_sdst(&mut self, vop3_op: u32, vdst: u8, sdst: Sdst, src: [Src; 3]) {
        let dw0 = (0b110101u32 << 26)
            | ((vop3_op & 0x3ff) << 16)
            | (self.sdst(sdst) << 8)
            | (vdst as u32);
        let [s0, s1, s2] = src.map(|s| self.src(s) & 0x1ff);
        self.code.push(dw0);
        self.code.push((s2 << 18) | (s1 << 9) | s0);
        self.emit_lit(&src);
    }

    pub fn vbuffer(&mut self, i: VBuffer) {
        let VBuffer {
            op,
            vdata,
            vaddr,
            srsrc,
            soffset,
            offset,
            offen,
            idxen,
            cpol,
        } = i;
        self.need(srsrc & 3 == 0, "buffer resource sgpr is not 4-aligned");
        self.need(offset < (1 << 24), "buffer offset exceeds 24 bits");
        let dw0 = (0b110001u32 << 26) | ((op & 0xff) << 14) | (self.sdst(soffset) & 0x7f);
        let dw1 = ((idxen as u32) << 31)
            | ((offen as u32) << 30)
            | (1u32 << 23)
            | (cpol.enc() << 18)
            | ((srsrc as u32) << 9)
            | (vdata as u32);
        let dw2 = ((offset & 0x00ff_ffff) << 8) | (vaddr as u32);
        self.code.push(dw0);
        self.code.push(dw1);
        self.code.push(dw2);
    }

    pub fn vglobal(&mut self, i: VGlobal) {
        let VGlobal {
            op,
            vdst,
            vaddr,
            vsrc,
            saddr,
            offset,
            cpol,
        } = i;
        self.need(
            matches!(saddr, Sdst::Null) || matches!(saddr, Sdst::Sgpr(r) if r & 1 == 0),
            "global base sgpr is odd",
        );
        self.need(
            (-(1 << 23)..(1 << 23)).contains(&offset),
            "global offset outside signed 24 bits",
        );
        let dw0 = (0b1110_1110u32 << 24) | ((op & 0xff) << 14) | (self.sdst(saddr) & 0x7f);
        let dw1 = ((vsrc as u32) << 23) | (cpol.enc() << 18) | (vdst as u32);
        let dw2 = (((offset as u32) & 0x00ff_ffff) << 8) | (vaddr as u32);
        self.code.push(dw0);
        self.code.push(dw1);
        self.code.push(dw2);
    }

    pub fn vscratch(&mut self, i: VScratch) {
        let VScratch {
            op,
            vdst,
            vaddr,
            vsrc,
            saddr,
            offset,
            cpol,
        } = i;
        self.need(
            (-(1 << 23)..(1 << 23)).contains(&offset),
            "scratch offset outside signed 24 bits",
        );
        let (sve, va) = match vaddr {
            Some(v) => (1u32, v),
            None => (0u32, 0),
        };
        let dw0 = (0b1110_1101u32 << 24) | ((op & 0xff) << 14) | (self.sdst(saddr) & 0x7f);
        let dw1 = ((vsrc as u32) << 23) | (cpol.enc() << 18) | (sve << 17) | (vdst as u32);
        let dw2 = (((offset as u32) & 0x00ff_ffff) << 8) | (va as u32);
        self.code.push(dw0);
        self.code.push(dw1);
        self.code.push(dw2);
    }

    pub fn ds_load(&mut self, op: u32, vdst: u8, vaddr: u8, offset: u16) {
        let dw0 = (0b110110u32 << 26) | ((op & 0xff) << 18) | (offset as u32);
        let dw1 = ((vdst as u32) << 24) | (vaddr as u32);
        self.code.push(dw0);
        self.code.push(dw1);
    }

    pub fn ds_store(&mut self, op: u32, vaddr: u8, vdata: u8, offset: u16) {
        let dw0 = (0b110110u32 << 26) | ((op & 0xff) << 18) | (offset as u32);
        let dw1 = ((vdata as u32) << 8) | (vaddr as u32);
        self.code.push(dw0);
        self.code.push(dw1);
    }

    pub fn ds_atomic(&mut self, op: u32, vdst: u8, vaddr: u8, vdata: [u8; 2], offset: u16) {
        let dw0 = (0b110110u32 << 26) | ((op & 0xff) << 18) | (offset as u32);
        let [vdata0, vdata1] = vdata.map(u32::from);
        self.code.push(dw0);
        self.code
            .push(((vdst as u32) << 24) | (vdata1 << 16) | (vdata0 << 8) | (vaddr as u32));
    }

    /// Emit a GFX12 `exp` instruction (2 dwords).
    /// `dest`: 0..7 = MRT0..MRT7, 8 = MRTZ, 12 = POS0, 20 = PRIM,
    /// 21 = DUAL_SRC_BLEND0, 22 = DUAL_SRC_BLEND1.
    /// `enabled_mask`: 4-bit channel mask (`0` for GFX11+ null export on MRT0).
    pub fn exp(&mut self, dest: u8, vsrcs: [u8; 4], enabled_mask: u8, done: bool, row_en: bool) {
        let dw0 = (0b111110u32 << 26)
            | ((row_en as u32) << 13)
            | ((done as u32) << 11)
            | (((dest as u32) & 0x3f) << 4)
            | ((enabled_mask as u32) & 0xf);
        let dw1 = (vsrcs[0] as u32)
            | ((vsrcs[1] as u32) << 8)
            | ((vsrcs[2] as u32) << 16)
            | ((vsrcs[3] as u32) << 24);
        self.code.push(dw0);
        self.code.push(dw1);
    }

    pub fn lds_param_load(&mut self, vdst: u8, attr: u8, chan: u8, wait_vdst: u8, wait_vsrc: bool) {
        self.need(attr < 33, "attribute index out of range");
        self.need(chan < 4, "attribute channel out of range");
        let w = (0b11001110u32 << 24)
            | ((wait_vsrc as u32) << 23)
            | ((d::OP_DS_PARAM_LOAD & 0x3) << 20)
            | (((wait_vdst as u32) & 0xf) << 16)
            | (((attr as u32) & 0x3f) << 10)
            | (((chan as u32) & 0x3) << 8)
            | (vdst as u32);
        self.code.push(w);
    }

    /// With no clamp, no operand select and no wait for exports.
    pub fn v_interp_inreg(&mut self, op: u32, vdst: u8, src0: u8, src1: u8, src2: u8) {
        let dw0 = (0b11001101u32 << 24) | ((op & 0x7f) << 16) | (vdst as u32);
        let dw1 = ((Src::Vgpr(src2).enc() & 0x1ff) << 18)
            | ((Src::Vgpr(src1).enc() & 0x1ff) << 9)
            | (Src::Vgpr(src0).enc() & 0x1ff);
        self.code.push(dw0);
        self.code.push(dw1);
    }

    pub fn vimage(&mut self, i: VImage) {
        let VImage {
            op,
            vdata,
            vaddrs,
            srsrc,
            dmask,
            dim,
            cpol,
        } = i;
        self.need(srsrc & 3 == 0, "image resource sgpr is not 4-aligned");
        let dw0 = (0b110100u32 << 26)
            | (((dmask as u32) & 0xf) << 22)
            | ((op & 0xff) << 14)
            | ((dim as u32) & 0x7);
        let dw1 = ((vaddrs[4] as u32) << 24)
            | (cpol.enc() << 18)
            | ((srsrc as u32) << 9)
            | (vdata as u32);
        let dw2 = (vaddrs[0] as u32)
            | ((vaddrs[1] as u32) << 8)
            | ((vaddrs[2] as u32) << 16)
            | ((vaddrs[3] as u32) << 24);
        self.code.push(dw0);
        self.code.push(dw1);
        self.code.push(dw2);
    }

    pub fn vsample(&mut self, i: VSample) {
        let VSample {
            op,
            vdata,
            vaddrs,
            srsrc,
            ssamp,
            dmask,
            dim,
        } = i;
        self.need(srsrc & 3 == 0, "image resource sgpr is not 4-aligned");
        self.need(ssamp & 3 == 0, "sampler sgpr is not 4-aligned");
        let dw0 = (0b111001u32 << 26)
            | (((dmask as u32) & 0xf) << 22)
            | ((op & 0xff) << 14)
            | ((dim as u32) & 0x7);
        let dw1 = ((ssamp as u32) << 23) | ((srsrc as u32) << 9) | (vdata as u32);
        let dw2 = (vaddrs[0] as u32)
            | ((vaddrs[1] as u32) << 8)
            | ((vaddrs[2] as u32) << 16)
            | ((vaddrs[3] as u32) << 24);
        self.code.push(dw0);
        self.code.push(dw1);
        self.code.push(dw2);
    }

    fn rel(&self, pos: usize, label: Label) -> Result<isize, AsmError> {
        let target =
            self.labels[label.0].ok_or_else(|| AsmError(format!("unbound label {}", label.0)))?;
        Ok(target as isize - pos as isize - 1)
    }

    /// A branch reaches 16 bits of dwords. The first that goes further is
    /// sent by way of an `s_branch` put between two instructions on its way:
    /// after an `s_branch` nothing falls into it, and elsewhere a jump over
    /// it is put first. Each leg is left `SLACK` short of the reach, so that
    /// the islands put after it do not push it out again. Returns whether
    /// one was put, which may leave another out of reach.
    fn shorten(&mut self) -> Result<bool, AsmError> {
        const REACH: usize = i16::MAX as usize;
        const SLACK: usize = REACH / 8;
        #[derive(PartialEq, Eq, PartialOrd, Ord)]
        struct Site {
            free: bool,
            near: Reverse<usize>,
            at: usize,
            over: usize,
        }
        let mut far = None;
        for (i, &(pos, label)) in self.fixups.iter().enumerate() {
            let rel = self.rel(pos, label)?;
            if i16::try_from(rel).is_err() {
                far = Some((i, rel));
                break;
            }
        }
        let Some((i, rel)) = far else {
            return Ok(false);
        };
        let pos = self.fixups[i].0;
        let target = (pos as isize + 1 + rel) as usize;
        let jump = sopp(d::OP_S_BRANCH, 0);
        let legs = |at: usize, over: usize| {
            if at > pos {
                (at + over - pos - 1, target - at)
            } else {
                (pos + 2 - at, (at + over + 1).abs_diff(target))
            }
        };
        let ideal = (rel.unsigned_abs() / 2).min(REACH - 2 * SLACK);
        let (mut pc, end) = if rel > 0 {
            (pos + 1, target)
        } else {
            (target, pos)
        };
        let mut over = 1;
        let mut best = None;
        while pc < end {
            let (gone, rem) = legs(pc, over);
            let fits = |leg: usize| leg <= REACH - SLACK;
            let split = (self.to_data.iter()).any(|&(lit, from)| (from..=lit).contains(&pc));
            if !split && fits(gone) && (fits(rem) || rem > REACH) {
                best = best.max(Some(Site {
                    free: over == 0,
                    near: Reverse(gone.abs_diff(ideal)),
                    at: pc,
                    over,
                }));
            }
            let inst = super::decode::decode(&self.code, pc)
                .map_err(|e| AsmError(format!("branch offset {rel} exceeds i16: {e}")))?;
            over = usize::from(self.code[pc] & 0xffff_0000 != jump);
            pc += usize::from(inst.words.max(1));
        }
        let Some(Site { at, over, .. }) = best else {
            return Err(AsmError(format!("branch offset {rel} exceeds i16")));
        };
        let n = 1 + over;
        let moved = |p: &mut usize| *p += if *p >= at { n } else { 0 };
        self.labels.iter_mut().flatten().for_each(moved);
        self.fixups.iter_mut().for_each(|f| moved(&mut f.0));
        self.to_data.iter_mut().for_each(|(lit, from)| {
            moved(lit);
            moved(from);
        });
        self.code.splice(at..at, core::iter::repeat_n(jump, n));
        let by_way = self.new_label();
        self.labels[by_way.0] = Some(at + over);
        self.fixups.push((at + over, self.fixups[i].1));
        self.fixups[i].1 = by_way;
        if over == 1 {
            // A label, so that what is put here later moves it.
            let past = self.new_label();
            self.labels[past.0] = Some(at + n);
            self.fixups.push((at, past));
        }
        Ok(true)
    }

    /// Pairs independent wave32 VALU instructions into VOPD dual-issue
    /// instructions, preserving label targets, fixups, and data offsets.
    pub fn pair_vopd(&mut self, wave: WaveSize) -> Result<(), AsmError> {
        if wave != WaveSize::W32 || self.code.is_empty() {
            return Ok(());
        }
        let mut boundaries = alloc::vec![false; self.code.len() + 1];
        for &l in self.labels.iter().flatten() {
            boundaries[l] = true;
        }
        for &(lit, from) in &self.to_data {
            boundaries[lit] = true;
            boundaries[from] = true;
        }
        let (code, pc_map) =
            super::vopd::pair_code(&self.code, &boundaries).map_err(|e| AsmError(e.0))?;
        for l in self.labels.iter_mut().flatten() {
            *l = pc_map[*l];
        }
        for f in &mut self.fixups {
            f.0 = pc_map[f.0];
        }
        for (lit, from) in &mut self.to_data {
            *lit = pc_map[*lit];
            *from = pc_map[*from];
        }
        self.code = code;
        self.last_wait = None;
        Ok(())
    }

    /// Inserts `s_delay_alu` hints from `delay::plan`, preserving label targets.
    pub fn delay_alu(&mut self, wave: WaveSize) -> Result<(), AsmError> {
        let plan = super::delay::plan(&self.code, wave).map_err(|e| AsmError(e.0))?;
        if plan.is_empty() {
            return Ok(());
        }
        let before = |p: usize| plan.partition_point(|&(at, _)| at < p);
        let through = |p: usize| plan.partition_point(|&(at, _)| at <= p);
        for l in self.labels.iter_mut().flatten() {
            *l += before(*l);
        }
        for f in &mut self.fixups {
            f.0 += through(f.0);
        }
        for (lit, from) in &mut self.to_data {
            *lit += through(*lit);
            *from += before(*from);
        }
        let mut code = Vec::with_capacity(self.code.len() + plan.len());
        let mut next = plan.iter().peekable();
        for (at, &w) in self.code.iter().enumerate() {
            if let Some(&&(_, imm)) = next.peek().filter(|p| p.0 == at) {
                code.push(sopp(d::OP_S_DELAY_ALU, imm));
                next.next();
            }
            code.push(w);
        }
        self.code = code;
        Ok(())
    }

    /// Resolve all symbolic branches, append `s_code_end` markers and GFX12
    /// icache prefetch padding (`ac_align_shader_binary_for_prefetch(GFX12, 3, exec_size)`),
    /// then the constant data, and return `(padded_code, exec_size_bytes)`.
    pub fn finish(mut self) -> Result<(Vec<u32>, usize), AsmError> {
        if let Some(rule) = self.broken {
            return Err(AsmError(rule.into()));
        }
        let mut islands = 0;
        while self.shorten()? {
            islands += 1;
            if islands > self.code.len() {
                return Err(AsmError("branch islands do not settle".into()));
            }
        }
        for &(pos, label) in &self.fixups {
            let imm = self.rel(pos, label)? as u16;
            self.code[pos] = (self.code[pos] & 0xffff_0000) | u32::from(imm);
        }
        let exec_size = self.code.len() * 4;
        // GFX12 prefetch alignment (`ac_binary.c:137-138`):
        // SQ prefetches up to 3 * 64 = 192 bytes past PC; pad with `s_code_end`
        // (`0xbf9f_0000`) to a 128-byte boundary at least 192 bytes past `exec_size`.
        let code_end = sopp(d::OP_S_CODE_END, 0);
        let padded_bytes = (exec_size + 192).next_multiple_of(128);
        let padded_dwords = (padded_bytes / 4).max(self.code.len() + 5);
        self.code.resize(padded_dwords, code_end);
        for &(lit, from) in &self.to_data {
            self.code[lit] = ((padded_dwords - from) * 4) as u32;
        }
        self.code.extend_from_slice(&self.data);
        Ok((self.code, exec_size))
    }
}

const fn sopp(op: u32, imm16: u16) -> u32 {
    (0b101111111 << 23) | ((op & 0x7f) << 16) | imm16 as u32
}

fn merge_wait(a_op: u32, a_imm: u16, b_op: u32, b_imm: u16) -> Option<u32> {
    if a_op == b_op {
        return Some(match a_op {
            d::OP_S_WAIT_LOADCNT_DSCNT => {
                let l = (a_imm >> 8).min(b_imm >> 8);
                let ds = (a_imm & 0xff).min(b_imm & 0xff);
                sopp(a_op, (l << 8) | ds)
            }
            _ => sopp(a_op, a_imm.min(b_imm)),
        });
    }
    match (a_op, b_op) {
        (d::OP_S_WAIT_LOADCNT, d::OP_S_WAIT_DSCNT) => {
            Some(sopp(d::OP_S_WAIT_LOADCNT_DSCNT, (a_imm << 8) | b_imm))
        }
        (d::OP_S_WAIT_DSCNT, d::OP_S_WAIT_LOADCNT) => {
            Some(sopp(d::OP_S_WAIT_LOADCNT_DSCNT, (b_imm << 8) | a_imm))
        }
        (d::OP_S_WAIT_LOADCNT_DSCNT, d::OP_S_WAIT_LOADCNT) => Some(sopp(
            d::OP_S_WAIT_LOADCNT_DSCNT,
            ((a_imm >> 8).min(b_imm) << 8) | (a_imm & 0xff),
        )),
        (d::OP_S_WAIT_LOADCNT, d::OP_S_WAIT_LOADCNT_DSCNT) => Some(sopp(
            d::OP_S_WAIT_LOADCNT_DSCNT,
            ((b_imm >> 8).min(a_imm) << 8) | (b_imm & 0xff),
        )),
        (d::OP_S_WAIT_LOADCNT_DSCNT, d::OP_S_WAIT_DSCNT) => Some(sopp(
            d::OP_S_WAIT_LOADCNT_DSCNT,
            (a_imm & 0xff00) | (a_imm & 0xff).min(b_imm),
        )),
        (d::OP_S_WAIT_DSCNT, d::OP_S_WAIT_LOADCNT_DSCNT) => Some(sopp(
            d::OP_S_WAIT_LOADCNT_DSCNT,
            (b_imm & 0xff00) | (b_imm & 0xff).min(a_imm),
        )),
        _ => None,
    }
}

pub const EXP_MRT0: u8 = 0;
pub const EXP_MRTZ: u8 = 8;
pub const EXP_POS0: u8 = 12;
pub const EXP_PRIM: u8 = 20;
pub const EXP_DUAL_SRC_BLEND0: u8 = 21;
pub const EXP_DUAL_SRC_BLEND1: u8 = 22;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WaveSize;
    use crate::tests::{assemble, assemble_at, disassemble_at};

    fn lands(code: &[u32], pos: usize) -> usize {
        let jump = sopp(d::OP_S_BRANCH, 0);
        let mut at = (pos as isize + 1 + (code[pos] as u16 as i16) as isize) as usize;
        while code[at] & 0xffff_0000 == jump {
            at = (at as isize + 1 + (code[at] as u16 as i16) as isize) as usize;
        }
        at
    }

    #[test]
    fn islands_in_straight_code_settle_and_what_falls_in_jumps_over_both() {
        let mut a = Asm::new();
        let (top, bottom) = (a.new_label(), a.new_label());
        a.bind(top);
        a.sopp(d::OP_S_NOP, 1);
        a.sopp_branch(d::OP_S_CBRANCH_SCC0, bottom);
        (0..40_000).for_each(|_| a.sopp(d::OP_S_NOP, 2));
        a.sopp_branch(d::OP_S_CBRANCH_SCC1, top);
        a.bind(bottom);
        a.sopp(d::OP_S_NOP, 3);
        let (code, exec) = a.finish().unwrap();
        let nop = |n: u16| sopp(d::OP_S_NOP, n);
        assert_eq!(code[lands(&code, 1)], nop(3), "forward");
        assert_eq!(code[lands(&code, exec / 4 - 2)], nop(1), "backward");
        let jump = sopp(d::OP_S_BRANCH, 0);
        let over = code.iter().position(|w| w & 0xffff_0000 == jump).unwrap();
        assert!(code[over..over + 3].iter().all(|w| w & 0xffff_0000 == jump));
        assert_eq!(lands(&code, over), over + 3, "falling in");
    }

    #[test]
    fn a_branch_out_of_reach_goes_by_way_of_nearer_ones() {
        let mut a = Asm::new();
        let top = a.new_label();
        let bottom = a.new_label();
        let mut near = a.new_label();
        a.bind(top);
        a.sopp(d::OP_S_NOP, 1);
        a.sopp_branch(d::OP_S_CBRANCH_SCC0, bottom);
        for k in 0..100_000u32 {
            match k % 9000 {
                100 => a.sopp_branch(d::OP_S_CBRANCH_SCC1, near),
                101 => a.bind(near),
                4000 => {
                    near = a.new_label();
                    a.sopp_branch(d::OP_S_BRANCH, near);
                }
                4002 => {
                    a.bind(near);
                    near = a.new_label();
                }
                _ => a.sopp(d::OP_S_NOP, 2),
            }
        }
        a.sopp_branch(d::OP_S_CBRANCH_SCC1, top);
        a.bind(bottom);
        a.sopp(d::OP_S_NOP, 3);
        let (code, exec) = a.finish().unwrap();
        let nop = |n: u16| sopp(d::OP_S_NOP, n);
        assert_eq!(code[lands(&code, 1)], nop(3), "forward");
        let back = exec / 4 - 2;
        assert_eq!(lands(&code, back), 0, "backward");
        let jump = sopp(d::OP_S_BRANCH, 0);
        let mut at = 2;
        let mut passed = 0;
        while at < back {
            if code[at] & 0xffff_0000 == jump {
                at = lands(&code, at);
            } else {
                passed += u32::from(code[at] == nop(2));
                at += 1;
            }
        }
        assert_eq!(passed, 100_000 - 46 - 11, "fallthrough path");
    }

    #[test]
    fn encode_matches_llvm_every_format() {
        let mut a = Asm::new();
        let l_skip = a.new_label();
        let l_loop = a.new_label();

        a.sop1(d::OP_S_MOV_B32, Sdst::Sgpr(0), Src::Ttmp(9));
        a.sop2(
            d::OP_S_BFE_U32,
            Sdst::Sgpr(1),
            Src::Ttmp(7),
            Src::Lit(0x0010_0000),
        );
        a.sop2(
            d::OP_S_BFE_U32,
            Sdst::Sgpr(2),
            Src::Ttmp(7),
            Src::Lit(0x0010_0010),
        );
        a.sop2(
            d::OP_S_ADD_CO_U32,
            Sdst::Sgpr(3),
            Src::Sgpr(0),
            Src::Sgpr(1),
        );
        a.sop2(
            d::OP_S_ADD_CO_U32,
            Sdst::Sgpr(3),
            Src::Sgpr(0),
            Src::imm_u32(0x12345),
        );
        a.sopc(d::OP_S_CMP_LT_U32, Src::Sgpr(0), Src::Sgpr(1));
        a.sopp_branch(d::OP_S_CBRANCH_SCC0, l_skip);
        a.sop1(d::OP_S_AND_SAVEEXEC_B32, Sdst::Sgpr(5), Src::VccLo);
        a.sop2(
            d::OP_S_AND_NOT1_B32,
            Sdst::ExecLo,
            Src::Sgpr(5),
            Src::ExecLo,
        );
        a.sop2(d::OP_S_OR_B32, Sdst::ExecLo, Src::ExecLo, Src::Sgpr(5));
        a.bind(l_skip);

        a.smem_load(d::OP_S_LOAD_B128, 8, 0, 0x20, Sdst::Null, Cpol::DEFAULT);
        a.sopp(d::OP_S_WAIT_KMCNT, 0);

        a.vop1(d::OP_V_MOV_B32, 1, Src::imm_f32_bits(1.0f32.to_bits()));
        a.vop2(d::OP_V_AND_B32, 1, Src::imm_u32(0x3ff), 0);
        a.vop3(
            d::OP_V_BFE_U32,
            2,
            Src::Vgpr(0),
            Src::imm_u32(10),
            Src::imm_u32(10),
            Vop3Mods::default(),
        );
        a.vop2(d::OP_V_ADD_NC_U32, 3, Src::Vgpr(1), 2);
        a.vop2(d::OP_V_ADD_NC_U32, 3, Src::imm_u32(1000), 2);
        a.vop3(
            d::OP_V_MUL_LO_U32,
            4,
            Src::Vgpr(1),
            Src::Vgpr(2),
            Src::imm_u32(0),
            Vop3Mods::default(),
        );
        a.vop3(
            d::OP_V_FMA_F32,
            5,
            Src::Vgpr(1),
            Src::Vgpr(2),
            Src::Vgpr(5),
            Vop3Mods::default(),
        );
        a.vop3(
            d::OP_V_CMP_LT_U32,
            Sdst::VccLo.enc() as u8,
            Src::Vgpr(0),
            Src::Sgpr(0),
            Src::imm_u32(0),
            Vop3Mods::default(),
        );
        a.vop3(
            d::OP_V_CMP_LT_U32,
            6,
            Src::Vgpr(0),
            Src::Sgpr(0),
            Src::imm_u32(0),
            Vop3Mods::default(),
        );
        a.vop2(d::OP_V_CNDMASK_B32, 7, Src::Vgpr(1), 2);
        a.vop3(
            d::OP_V_CNDMASK_B32 + d::VOP3_FROM_VOP2,
            7,
            Src::Vgpr(1),
            Src::Vgpr(2),
            Src::Sgpr(6),
            Vop3Mods::default(),
        );
        a.v_readfirstlane(Sdst::Sgpr(7), 0);
        a.vop3_sdst(
            d::OP_V_ADD_CO_U32,
            5,
            Sdst::VccLo,
            [Src::Sgpr(7), Src::Vgpr(9), Src::imm_u32(0)],
        );
        a.vop2(d::OP_V_ADD_CO_CI_U32, 6, Src::imm_u32(0), 4);
        a.vop3_sdst(
            d::OP_V_ADD_CO_CI_U32 + d::VOP3_FROM_VOP2,
            6,
            Sdst::VccLo,
            [Src::Sgpr(3), Src::imm_u32(0), Src::VccLo],
        );

        a.bind(l_loop);
        a.vbuffer(VBuffer {
            op: d::OP_BUFFER_LOAD_B32,
            vdata: 4,
            vaddr: 1,
            srsrc: 8,
            soffset: Sdst::Null,
            offset: 16,
            offen: true,
            idxen: false,
            cpol: Cpol::DEFAULT,
        });
        a.sopp(d::OP_S_WAIT_LOADCNT, 0);
        a.vbuffer(VBuffer {
            op: d::OP_BUFFER_STORE_B32,
            vdata: 4,
            vaddr: 1,
            srsrc: 8,
            soffset: Sdst::Null,
            offset: 16,
            offen: true,
            idxen: false,
            cpol: Cpol::DEFAULT,
        });
        a.sopp(d::OP_S_WAIT_STORECNT, 0);
        a.ds_load(d::OP_DS_LOAD_B32, 4, 2, 16);
        a.ds_store(d::OP_DS_STORE_B32, 2, 4, 16);
        a.vglobal(VGlobal {
            op: d::OP_GLOBAL_ATOMIC_ORDERED_ADD_B64,
            vdst: 2,
            vaddr: 1,
            vsrc: 4,
            saddr: Sdst::Sgpr(6),
            offset: 0,
            cpol: Cpol::ATOMIC_RETURN,
        });
        a.vglobal(VGlobal {
            op: d::OP_GLOBAL_ATOMIC_ADD_U32,
            vdst: 0,
            vaddr: 1,
            vsrc: 2,
            saddr: Sdst::Sgpr(6),
            offset: -8,
            cpol: Cpol::DEFAULT,
        });
        a.sopp(d::OP_S_WAIT_DSCNT, 0);
        a.sopp(d::OP_S_WAIT_LOADCNT_DSCNT, 0);
        a.sop1(d::OP_S_BARRIER_SIGNAL, Sdst::Sgpr(0), BARRIER_WORKGROUP_SRC);
        a.sopp(d::OP_S_BARRIER_WAIT, BARRIER_WORKGROUP_IMM);
        a.sopp(d::OP_S_WAIT_ALU, WAIT_ALU_SA_SDST_0);
        a.sopp_branch(d::OP_S_BRANCH, l_loop);
        a.sopp(d::OP_S_ENDPGM, 0);

        let (padded, exec_size) = a.finish().unwrap();
        let emitted = &padded[..exec_size / 4];

        assert!(padded.len() * 4 >= exec_size + 192);
        assert_eq!((padded.len() * 4) % 128, 0);
        assert!(padded[exec_size / 4..].iter().all(|&w| w == 0xbf9f_0000));

        // Golden check on key instructions (portable, no external binary needed).
        // s_mov_b32 s0, ttmp9
        assert_eq!(emitted[0], 0xbe80_0075);
        // s_endpgm
        assert_eq!(*emitted.last().unwrap(), 0xbfb0_0000);

        let ref_asm = r#"
            s_mov_b32 s0, ttmp9
            s_bfe_u32 s1, ttmp7, 0x00100000
            s_bfe_u32 s2, ttmp7, 0x00100010
            s_add_u32 s3, s0, s1
            s_add_u32 s3, s0, 0x12345
            s_cmp_lt_u32 s0, s1
            s_cbranch_scc0 .Lskip
            s_and_saveexec_b32 s5, vcc_lo
            s_andn2_b32 exec_lo, s5, exec_lo
            s_or_b32 exec_lo, exec_lo, s5
        .Lskip:
            s_load_b128 s[8:11], s[0:1], 0x20
            s_wait_kmcnt 0
            v_mov_b32 v1, 1.0
            v_and_b32 v1, 0x3ff, v0
            v_bfe_u32 v2, v0, 10, 10
            v_add_nc_u32 v3, v1, v2
            v_add_nc_u32 v3, 1000, v2
            v_mul_lo_u32 v4, v1, v2
            v_fma_f32 v5, v1, v2, v5
            v_cmp_lt_u32_e64 vcc_lo, v0, s0
            v_cmp_lt_u32_e64 s6, v0, s0
            v_cndmask_b32 v7, v1, v2, vcc_lo
            v_cndmask_b32_e64 v7, v1, v2, s6
            v_readfirstlane_b32 s7, v0
            v_add_co_u32 v5, vcc_lo, s7, v9
            v_add_co_ci_u32_e32 v6, vcc_lo, 0, v4, vcc_lo
            v_add_co_ci_u32_e64 v6, vcc_lo, s3, 0, vcc_lo
        .Lloop:
            buffer_load_b32 v4, v1, s[8:11], null offen offset:16
            s_wait_loadcnt 0
            buffer_store_b32 v4, v1, s[8:11], null offen offset:16
            s_wait_storecnt 0
            ds_load_b32 v4, v2 offset:16
            ds_store_b32 v2, v4 offset:16
            global_atomic_ordered_add_b64 v[2:3], v1, v[4:5], s[6:7] th:TH_ATOMIC_RETURN
            global_atomic_add_u32 v1, v2, s[6:7] offset:-8
            s_wait_dscnt 0
            s_wait_loadcnt_dscnt 0
            s_barrier_signal -1
            s_barrier_wait -1
            s_wait_alu depctr_sa_sdst(0)
            s_branch .Lloop
            s_endpgm
        "#;
        assert_eq!(
            format!("{emitted:08x?}"),
            format!("{:08x?}", assemble(ref_asm))
        );
    }

    #[test]
    fn the_64_bit_mask_forms_are_the_words_llvm_writes() {
        const SOP1: &[(u32, &str)] = &[
            (d::OP_S_MOV_B64, "s_mov_b64 s[4:5], vcc"),
            (d::OP_S_NOT_B64, "s_not_b64 s[4:5], vcc"),
            (d::OP_S_WQM_B64, "s_wqm_b64 s[4:5], vcc"),
            (d::OP_S_AND_SAVEEXEC_B64, "s_and_saveexec_b64 s[4:5], vcc"),
            (d::OP_S_OR_SAVEEXEC_B64, "s_or_saveexec_b64 s[4:5], vcc"),
            (d::OP_S_XOR_SAVEEXEC_B64, "s_xor_saveexec_b64 s[4:5], vcc"),
            (
                d::OP_S_AND_NOT1_SAVEEXEC_B64,
                "s_and_not1_saveexec_b64 s[4:5], vcc",
            ),
            (
                d::OP_S_AND_NOT1_WREXEC_B64,
                "s_and_not1_wrexec_b64 s[4:5], vcc",
            ),
            (d::OP_S_CTZ_I32_B64, "s_ctz_i32_b64 s4, vcc"),
            (d::OP_S_CLZ_I32_U64, "s_clz_i32_u64 s4, vcc"),
            (d::OP_S_BCNT1_I32_B64, "s_bcnt1_i32_b64 s4, vcc"),
        ];
        const SOP2: &[(u32, &str)] = &[
            (d::OP_S_CSELECT_B64, "s_cselect_b64 exec, s[6:7], 0"),
            (d::OP_S_AND_B64, "s_and_b64 exec, s[6:7], 0"),
            (d::OP_S_OR_B64, "s_or_b64 exec, s[6:7], 0"),
            (d::OP_S_XOR_B64, "s_xor_b64 exec, s[6:7], 0"),
            (d::OP_S_AND_NOT1_B64, "s_and_not1_b64 exec, s[6:7], 0"),
            (d::OP_S_OR_NOT1_B64, "s_or_not1_b64 exec, s[6:7], 0"),
            (d::OP_S_LSHL_B64, "s_lshl_b64 exec, s[6:7], 0"),
            (d::OP_S_LSHR_B64, "s_lshr_b64 exec, s[6:7], 0"),
            (d::OP_S_BFM_B64, "s_bfm_b64 exec, s6, 0"),
        ];
        const SOPC: &[(u32, &str)] = &[
            (d::OP_S_CMP_EQ_U64, "s_cmp_eq_u64 exec, 0"),
            (d::OP_S_CMP_LG_U64, "s_cmp_lg_u64 exec, 0"),
        ];
        const VOP3: &[(u32, &str)] = &[
            (
                d::OP_V_MBCNT_LO_U32_B32,
                "v_mbcnt_lo_u32_b32 v5, exec_lo, v9",
            ),
            (
                d::OP_V_MBCNT_HI_U32_B32,
                "v_mbcnt_hi_u32_b32 v5, exec_hi, v9",
            ),
        ];
        let mut a = Asm::new();
        for &(op, _) in SOP1 {
            a.sop1(op, Sdst::Sgpr(4), Src::VccLo);
        }
        for &(op, _) in SOP2 {
            a.sop2(op, Sdst::ExecLo, Src::Sgpr(6), Src::imm_u32(0));
        }
        for &(op, _) in SOPC {
            a.sopc(op, Src::ExecLo, Src::imm_u32(0));
        }
        for (&(op, _), half) in VOP3.iter().zip([Src::ExecLo, Src::ExecHi]) {
            let mods = Vop3Mods::default();
            a.vop3(op, 5, half, Src::Vgpr(9), Src::imm_u32(0), mods);
        }
        let (padded, exec_size) = a.finish().unwrap();
        let emitted = &padded[..exec_size / 4];
        let lines: Vec<&str> = [SOP1, SOP2, SOPC, VOP3]
            .iter()
            .flat_map(|t| t.iter().map(|x| x.1))
            .collect();
        assert_eq!(emitted, assemble_at(WaveSize::W64, &lines.join("\n")));
        let text = disassemble_at(WaveSize::W64, emitted);
        let mut rest = text.as_str();
        for line in lines {
            let (_, after) = rest
                .split_once(line)
                .unwrap_or_else(|| panic!("llvm does not read back {line}:\n{text}"));
            rest = after;
        }
    }

    #[test]
    fn encode_graphics_and_image_matches_llvm() {
        let mut a = Asm::new();
        a.exp(EXP_PRIM, [0, 0, 0, 0], 0x1, true, false);
        a.exp(EXP_POS0, [1, 2, 3, 4], 0xf, true, false);
        a.exp(EXP_MRT0, [0, 1, 2, 3], 0xf, true, false);
        a.exp(EXP_MRT0, [0, 0, 0, 0], 0x0, true, false);
        a.exp(EXP_MRTZ, [5, 0, 0, 0], 0x1, false, false);
        a.exp(EXP_DUAL_SRC_BLEND0, [0, 1, 0, 0], 0x3, false, false);
        a.exp(EXP_DUAL_SRC_BLEND1, [2, 3, 0, 0], 0x3, true, false);

        a.sop1(d::OP_S_MOV_B32, Sdst::M0, Src::Sgpr(4));
        a.lds_param_load(4, 0, 0, 0, false);
        a.lds_param_load(5, 1, 3, 2, true);
        a.v_interp_inreg(d::OP_V_INTERP_P10_F32, 6, 4, 0, 4);
        a.v_interp_inreg(d::OP_V_INTERP_P2_F32, 6, 4, 1, 6);

        a.vop3(
            d::OP_V_MBCNT_LO_U32_B32,
            7,
            Src::Inline(0xc1),
            Src::Inline(0x80),
            Src::Inline(0x80),
            Vop3Mods::default(),
        );
        a.vop2(d::OP_V_CVT_PK_RTZ_F16_F32, 0, Src::Vgpr(0), 1);
        a.vop3(
            d::OP_V_CVT_PK_NORM_U16_F32,
            0,
            Src::Vgpr(0),
            Src::Vgpr(1),
            Src::Inline(0x80),
            Vop3Mods::default(),
        );
        a.vop3(
            d::OP_V_CVT_PK_U16_U32,
            0,
            Src::Vgpr(0),
            Src::Vgpr(1),
            Src::Inline(0x80),
            Vop3Mods::default(),
        );
        a.sop1(d::OP_S_SETPC_B64, Sdst::Sgpr(0), Src::Sgpr(2));

        a.vbuffer(VBuffer {
            op: d::OP_BUFFER_LOAD_FORMAT_XYZW,
            vdata: 8,
            vaddr: 3,
            srsrc: 12,
            soffset: Sdst::Null,
            offset: 0,
            offen: false,
            idxen: true,
            cpol: Cpol::DEFAULT,
        });
        a.vbuffer(VBuffer {
            op: d::OP_BUFFER_STORE_FORMAT_XYZW,
            vdata: 8,
            vaddr: 7,
            srsrc: 16,
            soffset: Sdst::Sgpr(3),
            offset: 16,
            offen: false,
            idxen: true,
            cpol: Cpol::DEFAULT,
        });

        a.vimage(VImage {
            op: d::OP_IMAGE_LOAD,
            vdata: 8,
            vaddrs: [2, 3, 0, 0, 0],
            srsrc: 4,
            dmask: 0xf,
            dim: 1,
            cpol: Cpol::DEFAULT,
        });
        a.vimage(VImage {
            op: d::OP_IMAGE_STORE,
            vdata: 8,
            vaddrs: [2, 3, 0, 0, 0],
            srsrc: 4,
            dmask: 0xf,
            dim: 1,
            cpol: Cpol::DEFAULT,
        });

        a.vsample(VSample {
            op: d::OP_IMAGE_SAMPLE,
            vdata: 0,
            vaddrs: [4, 5, 0, 0],
            srsrc: 8,
            ssamp: 16,
            dmask: 0xf,
            dim: 1,
        });
        a.vsample(VSample {
            op: d::OP_IMAGE_SAMPLE_L,
            vdata: 0,
            vaddrs: [4, 5, 6, 0],
            srsrc: 8,
            ssamp: 16,
            dmask: 0xf,
            dim: 1,
        });
        a.vsample(VSample {
            op: d::OP_IMAGE_SAMPLE_B,
            vdata: 0,
            vaddrs: [4, 5, 6, 0],
            srsrc: 8,
            ssamp: 16,
            dmask: 0xf,
            dim: 1,
        });
        a.vsample(VSample {
            op: d::OP_IMAGE_GET_LOD,
            vdata: 0,
            vaddrs: [4, 5, 0, 0],
            srsrc: 8,
            ssamp: 16,
            dmask: 0x3,
            dim: 1,
        });
        a.vsample(VSample {
            op: d::OP_IMAGE_GATHER4_LZ,
            vdata: 0,
            vaddrs: [4, 5, 0, 0],
            srsrc: 8,
            ssamp: 16,
            dmask: 0x2,
            dim: 1,
        });
        a.vsample(VSample {
            op: d::OP_IMAGE_SAMPLE_LZ,
            vdata: 0,
            vaddrs: [4, 5, 0, 0],
            srsrc: 0,
            ssamp: 12,
            dmask: 0xf,
            dim: 1,
        });
        a.vimage(VImage {
            op: d::OP_IMAGE_LOAD_MIP,
            vdata: 0,
            vaddrs: [4, 5, 6, 0, 0],
            srsrc: 8,
            dmask: 0xf,
            dim: 1,
            cpol: Cpol::DEFAULT,
        });
        a.sop1(d::OP_S_WQM_B32, Sdst::ExecLo, Src::ExecLo);

        a.vop2_dpp(d::OP_V_SUBREV_F32, 1, 0, 0, 0x00);
        a.vop1_dpp(d::OP_V_MOV_B32, 1, 1, 0x55);
        a.vop2_dpp(d::OP_V_SUBREV_F32, 3, 2, 2, 0xa0);
        a.vop1_dpp(d::OP_V_MOV_B32, 3, 3, 0xaa);

        let (padded, exec_size) = a.finish().unwrap();
        let emitted = &padded[..exec_size / 4];

        let ref_asm = r#"
            exp prim v0, off, off, off done
            exp pos0 v1, v2, v3, v4 done
            exp mrt0 v0, v1, v2, v3 done
            exp mrt0 off, off, off, off done
            exp mrtz v5, off, off, off
            exp dual_src_blend0 v0, v1, off, off
            exp dual_src_blend1 v2, v3, off, off done
            s_mov_b32 m0, s4
            ds_param_load v4, attr0.x wait_va_vdst:0 wait_vm_vsrc:0
            ds_param_load v5, attr1.w wait_va_vdst:2 wait_vm_vsrc:1
            v_interp_p10_f32 v6, v4, v0, v4 wait_exp:0
            v_interp_p2_f32 v6, v4, v1, v6 wait_exp:0
            v_mbcnt_lo_u32_b32 v7, -1, 0
            v_cvt_pk_rtz_f16_f32_e32 v0, v0, v1
            v_cvt_pk_norm_u16_f32 v0, v0, v1
            v_cvt_pk_u16_u32 v0, v0, v1
            s_setpc_b64 s[2:3]
            buffer_load_format_xyzw v[8:11], v3, s[12:15], null idxen
            buffer_store_format_xyzw v[8:11], v7, s[16:19], s3 idxen offset:16
            image_load v[8:11], [v2, v3], s[4:11] dmask:0xf dim:SQ_RSRC_IMG_2D
            image_store v[8:11], [v2, v3], s[4:11] dmask:0xf dim:SQ_RSRC_IMG_2D
            image_sample v[0:3], [v4, v5], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D
            image_sample_l v[0:3], [v4, v5, v6], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D
            image_sample_b v[0:3], [v4, v5, v6], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D
            image_get_lod v[0:1], [v4, v5], s[8:15], s[16:19] dmask:0x3 dim:SQ_RSRC_IMG_2D
            image_gather4_lz v[0:3], [v4, v5], s[8:15], s[16:19] dmask:0x2 dim:SQ_RSRC_IMG_2D
            image_sample_lz v[0:3], [v4, v5], s[0:7], s[12:15] dmask:0xf dim:SQ_RSRC_IMG_2D
            image_load_mip v[0:3], [v4, v5, v6], s[8:15] dmask:0xf dim:SQ_RSRC_IMG_2D
            s_wqm_b32 exec_lo, exec_lo
            v_subrev_f32_dpp v1, v0, v0 quad_perm:[0,0,0,0] row_mask:0xf bank_mask:0xf
            v_mov_b32_dpp v1, v1 quad_perm:[1,1,1,1] row_mask:0xf bank_mask:0xf
            v_subrev_f32_dpp v3, v2, v2 quad_perm:[0,0,2,2] row_mask:0xf bank_mask:0xf
            v_mov_b32_dpp v3, v3 quad_perm:[2,2,2,2] row_mask:0xf bank_mask:0xf
        "#;
        assert_eq!(
            format!("{emitted:08x?}"),
            format!("{:08x?}", assemble(ref_asm))
        );
    }

    #[test]
    fn a_matrix_multiply_is_the_words_llvm_writes() {
        let mut a = Asm::new();
        let src = [Src::Vgpr(8), Src::Vgpr(12), Src::Vgpr(0)];
        a.vop3p(d::OP_V_WMMA_F32_16X16X16_F16, 0, src, Vop3pMods::default());
        assert_eq!(a.dwords(), [0xcc40_4000, 0x1c02_1908]);
        let mut a = Asm::new();
        let src = [Src::Vgpr(8), Src::Vgpr(10), Src::Vgpr(0)];
        a.vop3p(
            d::OP_V_WMMA_I32_16X16X16_IU8,
            0,
            src,
            Vop3pMods {
                neg_lo: [true, false, false],
                ..Vop3pMods::default()
            },
        );
        // `v_wmma_i32_16x16x16_iu8 v[0:7], v[8:9], v[10:11], v[0:7] neg_lo:[1,0,0]`.
        assert_eq!(a.dwords(), [0xcc44_4000, 0x3c02_1508]);
        let mut a = Asm::new();
        let src = [Src::Vgpr(8), Src::Vgpr(10), Src::Vgpr(0)];
        a.vop3p(
            d::OP_V_WMMA_F32_16X16X16_FP8_FP8,
            0,
            src,
            Vop3pMods::default(),
        );
        // `v_wmma_f32_16x16x16_fp8_fp8 v[0:7], v[8:9], v[10:11], v[0:7]`.
        assert_eq!(a.dwords(), [0xcc46_4000, 0x1c02_1508]);
    }

    #[test]
    fn a_broken_operand_rule_is_an_error_at_finish() {
        let mut a = Asm::new();
        a.sop1(d::OP_S_MOV_B32, Sdst::Sgpr(106), Src::Vgpr(0));
        a.sopp(d::OP_S_ENDPGM, 0);
        assert!(a.finish().is_err());
    }

    #[test]
    fn adjacent_waits_coalesce_unless_separated_by_label_or_code() {
        let mut a = Asm::new();
        a.wait_sopp(d::OP_S_WAIT_LOADCNT, 5);
        a.wait_sopp(d::OP_S_WAIT_LOADCNT, 4);
        assert_eq!(a.dwords(), [sopp(d::OP_S_WAIT_LOADCNT, 4)]);

        a.wait_sopp(d::OP_S_WAIT_DSCNT, 2);
        assert_eq!(a.dwords(), [sopp(d::OP_S_WAIT_LOADCNT_DSCNT, (4 << 8) | 2)]);

        a.wait_sopp(d::OP_S_WAIT_LOADCNT, 1);
        assert_eq!(a.dwords(), [sopp(d::OP_S_WAIT_LOADCNT_DSCNT, (1 << 8) | 2)]);

        let l = a.new_label();
        a.bind(l);
        a.wait_sopp(d::OP_S_WAIT_LOADCNT, 0);
        assert_eq!(a.dwords().len(), 2);

        a.vop1(d::OP_V_MOV_B32, 0, Src::Lit(sopp(d::OP_S_WAIT_LOADCNT, 3)));
        let before = a.dwords().len();
        a.wait_sopp(d::OP_S_WAIT_LOADCNT, 1);
        assert_eq!(a.dwords().len(), before + 1);
    }
}
