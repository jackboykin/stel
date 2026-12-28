use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Reverse;

use super::inst::{Cpol, Dst, Exp, Img, Inst, LdsDir, Mem, Src};
use super::isa_defs::{Enc, Op};
use crate::WaveSize;

/// Architectural register file sizes on GFX12 (`s0..s105`, `v0..v255`).
pub const MAX_SGPRS: u8 = 106;
pub const MAX_VGPRS: u16 = 256;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Label(pub usize);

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
    drains: Vec<usize>,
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

    pub fn set_data(&mut self, data: Vec<u32>) {
        self.data = data;
    }

    /// `s_getpc_b64 s[lo:lo+1]`, giving the address of what follows it,
    /// which `add_data_offset` names.
    pub fn getpc(&mut self, lo: u8) -> usize {
        self.sop1(Op::SGetpcB64, Dst::Sgpr(lo), Src::Sgpr(0));
        self.code.len()
    }

    pub fn add_data_offset(&mut self, lo: u8, from: usize) {
        self.sop2(Op::SAddCoU32, Dst::Sgpr(lo), Src::Sgpr(lo), Src::Lit(0));
        self.to_data.push((self.code.len() - 1, from));
    }

    pub fn bind(&mut self, label: Label) {
        self.need(self.labels[label.0].is_none(), "label bound twice");
        self.labels[label.0] = Some(self.code.len());
    }

    pub fn put(&mut self, inst: Inst) {
        match inst.encode() {
            Ok((words, n)) => self.code.extend_from_slice(&words[..n]),
            Err(rule) => {
                self.broken.get_or_insert(rule);
            }
        }
    }

    fn scalar(&mut self, op: Op, dst: Dst, a: Src, b: Src) {
        self.need(
            a.vgpr_index().or(b.vgpr_index()).is_none(),
            "scalar instruction with a vgpr source",
        );
        self.put(Inst {
            dst,
            src: [a, b, Src::ZERO],
            ..Inst::new(op)
        });
    }

    pub fn sop1(&mut self, op: Op, dst: Dst, src0: Src) {
        self.scalar(op, dst, src0, Src::ZERO);
    }

    pub fn sop2(&mut self, op: Op, dst: Dst, src0: Src, src1: Src) {
        self.scalar(op, dst, src0, src1);
    }

    pub fn sopc(&mut self, op: Op, src0: Src, src1: Src) {
        self.scalar(op, Dst::None, src0, src1);
    }

    pub fn sopk(&mut self, op: Op, dst: Dst, imm: u16) {
        self.put(Inst {
            dst,
            imm,
            ..Inst::new(op)
        });
    }

    pub fn sopp(&mut self, op: Op, imm16: u16) {
        self.code.push(sopp(op, imm16));
    }

    pub(super) fn drain(&mut self) {
        self.drains.push(self.code.len());
    }

    pub fn sopp_branch(&mut self, op: Op, target: Label) {
        let pos = self.code.len();
        self.sopp(op, 0);
        self.fixups.push((pos, target));
    }

    pub fn vop1(&mut self, op: Op, vdst: u8, src0: Src) {
        self.put(Inst {
            dst: Dst::Vgpr(vdst),
            src: [src0, Src::ZERO, Src::ZERO],
            ..Inst::new(op)
        });
    }

    pub fn v_readfirstlane(&mut self, dst: Dst, vsrc0: u8) {
        self.put(Inst {
            dst,
            src: [Src::Vgpr(vsrc0), Src::ZERO, Src::ZERO],
            ..Inst::new(Op::VReadfirstlaneB32)
        });
    }

    pub fn vop2(&mut self, op: Op, vdst: u8, src0: Src, vsrc1: u8) {
        self.put(Inst {
            dst: Dst::Vgpr(vdst),
            src: [src0, Src::Vgpr(vsrc1), Src::ZERO],
            ..Inst::new(op)
        });
    }

    /// Lane `i` of each quad reads lane `perm >> 2i & 3` of `src0`.
    pub fn vop2_dpp(&mut self, op: Op, vdst: u8, src0: u8, vsrc1: u8, perm: u8) {
        self.put(Inst {
            dst: Dst::Vgpr(vdst),
            src: [Src::Vgpr(src0), Src::Vgpr(vsrc1), Src::ZERO],
            dpp: true,
            dpp_ctrl: perm.into(),
            ..Inst::new(op)
        });
    }

    pub fn vop1_dpp(&mut self, op: Op, vdst: u8, src0: u8, perm: u8) {
        self.vop2_dpp(op, vdst, src0, 0, perm);
    }

    pub fn vop3p(&mut self, op: Op, dst: u8, src: [Src; 3], mods: Vop3pMods) {
        self.put(Inst {
            dst: Dst::Vgpr(dst),
            src,
            opsel: bits3(mods.op_sel) | bits3(mods.op_sel_hi) << 3,
            neg: bits3(mods.neg_lo),
            abs: bits3(mods.neg_hi),
            clamp: mods.clamp,
            ..Inst::new(op)
        });
    }

    pub fn vop3(&mut self, op: Op, dst: Dst, src: [Src; 3], mods: Vop3Mods) {
        let compares = op.enc() == Enc::VOPC;
        self.put(Inst {
            dst: if compares { Dst::None } else { dst },
            sdst: if compares { dst } else { Dst::None },
            src,
            neg: bits3(mods.neg),
            abs: bits3(mods.abs),
            clamp: mods.clamp,
            omod: mods.omod,
            ..Inst::wide(op)
        });
    }

    pub fn vop3_sdst(&mut self, op: Op, vdst: u8, sdst: Dst, src: [Src; 3]) {
        self.put(Inst {
            dst: Dst::Vgpr(vdst),
            sdst,
            src,
            ..Inst::wide(op)
        });
    }

    pub fn mem(&mut self, op: Op, dst: Dst, mem: Mem, cpol: Cpol) {
        self.put(Inst {
            dst,
            mem,
            cpol,
            ..Inst::new(op)
        });
    }

    pub fn image(&mut self, op: Op, img: Img, cpol: Cpol) {
        self.put(Inst {
            img,
            cpol,
            ..Inst::new(op)
        });
    }

    /// `target`: 0..7 = MRT0..MRT7, 8 = MRTZ, 12 = POS0, 20 = PRIM, 21 and 22
    /// = dual-source blending. `en` 0 is a null export.
    pub fn exp(&mut self, target: u8, vsrc: [u8; 4], en: u8, done: bool) {
        self.put(Inst {
            exp: Exp {
                target,
                vsrc,
                en,
                done,
                row_en: false,
            },
            ..Inst::new(Op::Export)
        });
    }

    pub fn lds_param_load(&mut self, vdst: u8, attr: u8, chan: u8) {
        self.need(attr < 33, "attribute index out of range");
        self.put(Inst {
            dst: Dst::Vgpr(vdst),
            ldsdir: LdsDir {
                attr,
                chan,
                ..LdsDir::default()
            },
            ..Inst::new(Op::DsParamLoad)
        });
    }

    /// With no clamp, no operand select and no wait for exports.
    pub fn v_interp_inreg(&mut self, op: Op, vdst: u8, src: [u8; 3]) {
        self.put(Inst {
            dst: Dst::Vgpr(vdst),
            src: src.map(Src::Vgpr),
            wait_exp: 0,
            ..Inst::new(op)
        });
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
        let jump = sopp(Op::SBranch, 0);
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
        Ok(())
    }

    pub(super) fn settle(&mut self, wave: WaveSize) -> Result<(), AsmError> {
        let target = |pc: usize, _| {
            let at = self.fixups.binary_search_by_key(&pc, |f| f.0).ok()?;
            self.labels[self.fixups[at].1.0]
        };
        let plan = super::settle::plan(&self.code, target, &self.drains, wave);
        self.insert(&plan.map_err(|e| AsmError(e.0))?);
        Ok(())
    }

    pub fn delay_alu(&mut self, wave: WaveSize) -> Result<(), AsmError> {
        let plan = super::delay::plan(&self.code, wave).map_err(|e| AsmError(e.0))?;
        let hint = |(at, imm)| (at, sopp(Op::SDelayAlu, imm));
        self.insert(&plan.into_iter().map(hint).collect::<Vec<_>>());
        Ok(())
    }

    fn insert(&mut self, plan: &[(usize, u32)]) {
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
            while let Some(&(_, word)) = next.next_if(|p| p.0 == at) {
                code.push(word);
            }
            code.push(w);
        }
        self.code = code;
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
        let code_end = sopp(Op::SCodeEnd, 0);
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

fn bits3(b: [bool; 3]) -> u8 {
    u8::from(b[0]) | u8::from(b[1]) << 1 | u8::from(b[2]) << 2
}

pub(super) fn sopp(op: Op, imm: u16) -> u32 {
    let inst = Inst {
        imm,
        ..Inst::new(op)
    };
    inst.encode().map_or(0, |(words, _)| words[0])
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

    fn lands(code: &[u32], pos: usize) -> usize {
        let jump = sopp(Op::SBranch, 0);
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
        a.sopp(Op::SNop, 1);
        a.sopp_branch(Op::SCbranchScc0, bottom);
        (0..40_000).for_each(|_| a.sopp(Op::SNop, 2));
        a.sopp_branch(Op::SCbranchScc1, top);
        a.bind(bottom);
        a.sopp(Op::SNop, 3);
        let (code, exec) = a.finish().unwrap();
        let nop = |n: u16| sopp(Op::SNop, n);
        assert_eq!(code[lands(&code, 1)], nop(3), "forward");
        assert_eq!(code[lands(&code, exec / 4 - 2)], nop(1), "backward");
        let jump = sopp(Op::SBranch, 0);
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
        a.sopp(Op::SNop, 1);
        a.sopp_branch(Op::SCbranchScc0, bottom);
        for k in 0..100_000u32 {
            match k % 9000 {
                100 => a.sopp_branch(Op::SCbranchScc1, near),
                101 => a.bind(near),
                4000 => {
                    near = a.new_label();
                    a.sopp_branch(Op::SBranch, near);
                }
                4002 => {
                    a.bind(near);
                    near = a.new_label();
                }
                _ => a.sopp(Op::SNop, 2),
            }
        }
        a.sopp_branch(Op::SCbranchScc1, top);
        a.bind(bottom);
        a.sopp(Op::SNop, 3);
        let (code, exec) = a.finish().unwrap();
        let nop = |n: u16| sopp(Op::SNop, n);
        assert_eq!(code[lands(&code, 1)], nop(3), "forward");
        let back = exec / 4 - 2;
        assert_eq!(lands(&code, back), 0, "backward");
        let jump = sopp(Op::SBranch, 0);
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
    fn a_broken_operand_rule_is_an_error_at_finish() {
        let mut a = Asm::new();
        a.sop1(Op::SMovB32, Dst::Sgpr(106), Src::Vgpr(0));
        a.sopp(Op::SEndpgm, 0);
        assert!(a.finish().is_err());
    }
}
