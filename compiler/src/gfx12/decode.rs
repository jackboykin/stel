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

pub use super::inst::*;
pub use super::isa_defs::{ATOMIC, Enc, LOAD, MASK, Op, STORE, Shape, TRANS, VSAMPLE};
use super::isa_defs::{BRANCH, CONDITIONAL, EXEC, MATRIX, TERMINATOR};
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
    /// Whether AMD's description says `flag` of it.
    #[inline]
    pub fn is(self, flag: u16) -> bool {
        self.shape().flags & flag != 0
    }

    /// The dwords of its result and of each source, one where it has none.
    #[inline]
    pub fn dwords(self) -> (u8, [u8; 3]) {
        let Shape { out, ins, .. } = self.shape();
        (out.max(1), [ins[0].max(1), ins[1].max(1), ins[2].max(1)])
    }

    /// The dwords of EXEC it writes beside its destination.
    #[inline]
    pub fn exec_dwords(self) -> u8 {
        if self.is(EXEC) { self.shape().out } else { 0 }
    }

    /// `dwords` in a wave of this size: a lane mask is as wide as the wave,
    /// and a matrix, stated for 32 lanes, takes half the registers in 64.
    pub fn dwords_in(self, wave: WaveSize) -> (u8, [u8; 3]) {
        let (out, mut ins) = self.dwords();
        if self.is(MATRIX) {
            let held = |dwords: u8| dwords / wave.mask_dwords();
            return (held(out), ins.map(held));
        }
        if self.is(MASK) {
            ins[usize::from(self.shape().srcs) - 1] = wave.mask_dwords();
        }
        (out, ins)
    }
}

/// An image instruction's DIM field (llvm's `dim:SQ_RSRC_IMG_*`).
pub const DIM_2D: u8 = 1;
pub const DIM_CUBE: u8 = 3;
pub const DIM_2D_ARRAY: u8 = 5;
pub const DIM_2D_MSAA: u8 = 6;
pub const DIM_2D_MSAA_ARRAY: u8 = 7;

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
    let from = code.get(pc..).unwrap_or(&[]);
    Inst::read(from).map_err(|e| {
        DecodeError(format!(
            "{e}: {:#010x} at byte {:#x}",
            from.first().unwrap_or(&0),
            pc * 4
        ))
    })
}

pub fn image_data_dwords(op: Op, img: Img, is_store: bool) -> u8 {
    let comps = image_results(op, img.dmask);
    let dwords = if img.d16 { comps.div_ceil(2) } else { comps };
    (dwords + usize::from(!is_store && img.tfe)) as u8
}

/// The values an image instruction gives or takes: one for each component
/// its mask names, and a gather's four texels of the one it names.
pub fn image_results(op: Op, dmask: u8) -> usize {
    match op.name().starts_with("image_gather4") {
        true => 4,
        false => dmask.count_ones() as usize,
    }
}

/// The sample instruction a code names.
pub fn sample_op(code: u32) -> Option<Op> {
    VSAMPLE.iter().find(|t| t.0 == code).map(|t| t.1)
}

pub fn image_reads_data(op: Op) -> bool {
    op.is(STORE | ATOMIC)
}

pub fn image_returns_nothing(inst: &Inst) -> bool {
    inst.op.is(STORE) || (inst.op.is(ATOMIC) && inst.dst == Dst::None)
}

/// Whether an image instruction reads through a sampler.
pub fn is_image_sample(op: Op) -> bool {
    op.enc() == Enc::VSAMPLE
}

pub fn ds_reads_data(op: Op) -> bool {
    op.is(STORE | ATOMIC) || op == Op::DsBpermuteB32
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

pub(super) fn branch_target(pc: usize, imm: u16) -> Option<usize> {
    let target = (pc as isize)
        .checked_add(1)?
        .checked_add(isize::from(imm as i16))?;
    usize::try_from(target).ok()
}

pub(super) fn build_cfg(
    code: &[u32],
    target: impl Fn(usize, u16) -> Option<usize>,
) -> Result<MachineCfg, DecodeError> {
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
        if op == Op::SBranch || op.is(CONDITIONAL) {
            let target_pc = target(di.pc, di.inst.imm).ok_or_else(|| {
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
        if op.is(BRANCH | TERMINATOR) && idx + 1 < insts.len() {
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
            let target_pc = target(last.pc, last.inst.imm).unwrap_or(0);
            let target_idx = word_to_idx[target_pc].unwrap_or(0);
            blk.succs.push(idx_to_block[target_idx]);
        } else if op.is(CONDITIONAL) {
            let target_pc = target(last.pc, last.inst.imm).unwrap_or(0);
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
    // The table has each sample's addresses for a volume: its three
    // coordinates, six more where it takes how they change, and one each
    // for an offset, a bias or a level, and a value to compare with.
    let all = usize::from(op.shape().ins[0]);
    match op {
        Op::ImageGetResinfo => 1,
        Op::ImageLoadMip => base + 1,
        _ if op.enc() != Enc::VSAMPLE => base,
        _ if all < 9 => base + all - 3,
        _ => {
            let changing = match dim {
                0 | 4 => 1,
                1 | 5 => 2,
                _ => 3,
            };
            base + 2 * changing + all - 9
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use alloc::string::String;
    use alloc::vec;
    use alloc::vec::Vec;

    use super::*;
    use crate::tests::{assemble, assemble_at, disassemble_at};

    fn data(file: char, op: Op) -> String {
        let n = op.shape().data;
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
        let (result, source) = op.dwords_in(WaveSize::W32);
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
            Op::VCvtPkFp8F32 | Op::VCvtPkBf8F32 => vec![format!("{n} v5.l, v7, s9")],
            Op::VInterpP10F32 | Op::VInterpP2F32 => vec![format!("{n} v5, v7, v9, v11 wait_exp:2")],
            Op::VDot4I32Iu8 => vec![format!("{n} v5, v7, v9, v11 neg_lo:[1,0,0]")],
            Op::VDot4U32U8 => vec![format!("{n} v5, v7, v9, v11")],
            Op::VFmaMixF32 => vec![format!(
                "{n} v5, v7, v9, v11 op_sel:[1,0,0] op_sel_hi:[1,1,0]"
            )],
            Op::VWmmaF3216x16x16F16
            | Op::VWmmaF3216x16x16Fp8Fp8
            | Op::VWmmaF3216x16x16Fp8Bf8
            | Op::VWmmaF3216x16x16Bf8Fp8
            | Op::VWmmaF3216x16x16Bf8Bf8 => vec![format!("{n} {v5}, {v7}, {v9}, {v11}")],
            Op::VWmmaI3216x16x16Iu8 => vec![format!("{n} {v5}, {v7}, {v9}, {v11} neg_lo:[1,0,0]")],
            _ if op.enc() == Enc::VOP1 => {
                vec![
                    format!("{n}_e32 {v5}, {v7}"),
                    format!("{n}_e64 {v5}, {}", s(7, 0)),
                ]
            }
            _ if op.enc() == Enc::VOP2 => {
                vec![
                    format!("{n}_e32 {v5}, {v7}, {v9}"),
                    format!("{n}_e64 {v5}, {}, {v9}", s(7, 0)),
                ]
            }
            _ if op.enc() == Enc::VOPC => {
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
        let (result, source) = op.dwords();
        let of = |enc, flag| op.enc() == enc && op.is(flag);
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
            _ if of(Enc::VIMAGE, ATOMIC) => vec![
                format!("{n} v4, [v1, v2, v3], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D_ARRAY"),
                format!(
                    "{n} v4, [v1, v2], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D th:TH_ATOMIC_RETURN"
                ),
            ],
            Op::ImageGetLod => one(format!(
                "{n} v[4:5], [v1, v2], s[8:15], s[16:19] dmask:0x3 dim:SQ_RSRC_IMG_2D"
            )),
            // A sample of a 2D image: its addresses past the third are one
            // run of registers.
            _ if op.enc() == Enc::VSAMPLE => {
                let count = image_coord_count(op, 1);
                let mut at: Vec<String> = (1..=count.min(3)).map(|v| format!("v{v}")).collect();
                match count {
                    0..=3 => {}
                    4 => at.push("v4".into()),
                    _ => at.push(format!("v[10:{}]", 10 + count - 4)),
                }
                let at = at.join(", ");
                // A gather names the one component it takes.
                let mask = if image_results(op, 1) == 4 { 1 } else { 0xf };
                one(format!(
                    "{n} v[4:7], [{at}], s[8:15], s[16:19] dmask:{mask:#x} dim:SQ_RSRC_IMG_2D"
                ))
            }
            Op::DsParamLoad => {
                one("ds_param_load v5, attr2.y wait_va_vdst:3 wait_vm_vsrc:0".into())
            }
            Op::DsDirectLoad => one("ds_direct_load v5 wait_va_vdst:1 wait_vm_vsrc:0".into()),
            Op::Export => one("export mrt0, v1, v2, v3, v4 done".into()),
            _ if op.enc() == Enc::SOP1 => one(format!("{n} {s4}, {s6}")),
            _ if op.enc() == Enc::SOP2 => one(format!("{n} {s4}, {s6}, 0x12345")),
            _ if op.enc() == Enc::SOPK => one(format!("{n} s5, 0x1234")),
            _ if op.enc() == Enc::SOPC => one(format!("{n} {s6}, 17")),
            _ if op.enc() == Enc::SOPP => one(sopp_sample(op)),
            _ if op.enc() == Enc::SMEM => {
                let base = s(if source[0] == 4 { 4 } else { 2 }, source[0]);
                one(format!("{n} {}, {base}, 0x10", data('s', op)))
            }
            _ if of(Enc::VGLOBAL, LOAD) => {
                one(format!("{n} {}, v[2:3], off offset:16", data('v', op)))
            }
            _ if of(Enc::VGLOBAL, STORE) => {
                one(format!("{n} v[2:3], {}, off offset:16", data('v', op)))
            }
            _ if of(Enc::VSCRATCH, LOAD) => vec![
                format!("{n} {}, off, off offset:16", data('v', op)),
                format!("{n} {}, v7, s9 offset:-16", data('v', op)),
            ],
            _ if of(Enc::VSCRATCH, STORE) => vec![
                format!("{n} off, {}, off offset:16", data('v', op)),
                format!("{n} v7, {}, s9 offset:-16", data('v', op)),
            ],
            Op::GlobalAtomicCmpswapB32 => one(format!(
                "{n} v9, v[2:3], v[4:5], off offset:16 th:TH_ATOMIC_RETURN"
            )),
            Op::GlobalAtomicOrderedAddB64 => one(format!(
                "{n} v[2:3], v7, v[4:5], s[8:9] th:TH_ATOMIC_RETURN"
            )),
            _ if of(Enc::VGLOBAL, ATOMIC) => vec![
                format!("{n} v7, v5, s[8:9] offset:-4"),
                format!("{n} v9, v[2:3], v5, off th:TH_ATOMIC_RETURN"),
            ],
            _ if op.enc() == Enc::VBUFFER => one(format!(
                "{n} {}, v7, s[8:11], s3 offen offset:12",
                data('v', op)
            )),
            _ if n.starts_with("ds_load") => one(format!("{n} {}, v7 offset:16", data('v', op))),
            _ if n.starts_with("ds_store_") => one(format!("{n} v7, {} offset:16", data('v', op))),
            Op::DsCmpstoreRtnB32 => one(format!("{n} v5, v7, v6, v8 offset:16")),
            _ if of(Enc::VDS, LOAD | STORE | ATOMIC) && ds_reads_data(op) => {
                one(format!("{n} v5, v7, v6 offset:16"))
            }
            _ => valu_sample(op),
        }
    }

    pub(in crate::gfx12) fn samples() -> Vec<(Op, String)> {
        let whole = Enc::ALL.iter().filter(|&&e| e != Enc::VOPDXY);
        whole
            .flat_map(|e| e.table())
            .flat_map(|&(_, op)| sample(op).into_iter().map(move |s| (op, s)))
            .collect()
    }

    fn decode_all(words: &[u32]) -> Vec<Inst> {
        let each = insts(words).map(|r| r.unwrap_or_else(|e| panic!("{e}")).1);
        each.collect()
    }

    #[test]
    fn what_llvm_assembles_is_written_back_as_the_same_words() {
        let pairs = [
            "v_dual_mov_b32 v2, v5 :: v_dual_add_f32 v3, s4, v7",
            "v_dual_fmac_f32 v4, 0xaf123456, v8 :: v_dual_lshlrev_b32 v7, 3, v9",
            "v_dual_subrev_f32 v1, vcc_lo, v0 :: v_dual_and_b32 v0, v3, v5",
        ];
        let samples = samples();
        let text = samples.iter().map(|(_, line)| line.as_str());
        let text: Vec<&str> = text.chain(pairs).collect();
        let words = assemble(&text.join("\n"));
        let insts: Vec<_> = insts(&words).map(Result::unwrap).collect();
        assert_eq!(insts.len(), text.len());
        for ((pc, inst), line) in insts.into_iter().zip(text) {
            let (got, n) = inst.encode().unwrap_or_else(|e| panic!("{line}: {e}"));
            let want = &words[pc..pc + usize::from(inst.words)];
            assert_eq!(
                format!("{:08x?}", &got[..n]),
                format!("{want:08x?}"),
                "{line}"
            );
        }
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
        (
            "v_dual_fmac_f32 v2, v4, v8 :: v_dual_add_nc_u32 v3, v5, v9",
            |i| {
                i.op == Op::VFmacF32
                    && i.dst == Dst::Vgpr(2)
                    && i.src == [Src::Vgpr(4), Src::Vgpr(8), Src::Vgpr(2)]
                    && i.words == 2
                    && i.dual
                        == Some(Dual {
                            op: Op::VAddNcU32,
                            dst: 3,
                            src: [Src::Vgpr(5), Src::Vgpr(9), Src::Inline(128)],
                        })
            },
        ),
        (
            "v_dual_mov_b32 v2, 0 :: v_dual_and_b32 v3, 0x7070707, v9",
            |i| {
                i.op == Op::VMovB32
                    && i.dst == Dst::Vgpr(2)
                    && i.src[0] == Src::Inline(128)
                    && i.words == 3
                    && i.dual
                        == Some(Dual {
                            op: Op::VAndB32,
                            dst: 3,
                            src: [Src::Lit(0x0707_0707), Src::Vgpr(9), Src::Inline(128)],
                        })
            },
        ),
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
            (
                Op::VWmmaF3216x16x16Fp8Fp8,
                [
                    "v_wmma_f32_16x16x16_fp8_fp8 v[16:23], v[4:5], v[8:9], v[16:23]",
                    "v_wmma_f32_16x16x16_fp8_fp8 v[16:19], v4, v8, v[16:19]",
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
                let (result, [a, b, acc]) = op.dwords_in(wave);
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
