pub mod decode;
mod delay;
mod effects;
pub mod emit;
pub mod encode;
mod hazard;
pub mod hazardcheck;
pub mod inst;
#[macro_use]
mod isa;
pub mod raw;
mod rsrc;
mod settle;
pub mod tail;
mod vopd;
mod wait;
pub mod waitcheck;
#[rustfmt::skip]
pub mod isa_defs;
#[rustfmt::skip]
pub mod rsrc_defs;

use alloc::vec::Vec;
use alloc::{format, vec};

use crate::CompileError;
use crate::ir::{Bank, BinOp, Op, UnOp};

fn flow<S: Clone + Default, E>(
    cfg: &decode::MachineCfg,
    mut join: impl FnMut(&mut S, &S) -> bool,
    mut step: impl FnMut(usize, &mut S, bool) -> Result<(), E>,
) -> Result<(), E> {
    let mut in_states: Vec<Option<S>> = vec![None; cfg.blocks.len()];
    in_states[0] = Some(S::default());

    let mut stale = vec![false; cfg.blocks.len()];
    stale[0] = true;
    while stale.contains(&true) {
        for &b in &cfg.rpo {
            if !core::mem::take(&mut stale[b]) || cfg.blocks[b].succs.is_empty() {
                continue;
            }
            let Some(mut state) = in_states[b].clone() else {
                continue;
            };
            step(b, &mut state, false)?;
            for &succ in &cfg.blocks[b].succs {
                match &mut in_states[succ] {
                    Some(cur) => stale[succ] |= join(cur, &state),
                    None => {
                        in_states[succ] = Some(state.clone());
                        stale[succ] = true;
                    }
                }
            }
        }
    }

    for &b in &cfg.rpo {
        if let Some(mut state) = in_states[b].take() {
            step(b, &mut state, true)?;
        }
    }
    Ok(())
}

fn refused(
    checker: &str,
    pc: usize,
    op: isa_defs::Op,
    what: core::fmt::Arguments<'_>,
) -> CompileError {
    let (at, op) = (pc * 4, op.name());
    CompileError::new(format!("{checker}: word {pc} (byte {at:#x}) {op} {what}"))
}

fn check_cfg<S: Clone + Default>(
    pass: &str,
    code: &[u32],
    join: impl FnMut(&mut S, &S) -> bool,
    mut step: impl FnMut(&decode::MachineCfg, usize, &mut S, bool) -> Result<(), CompileError>,
) -> Result<(), CompileError> {
    let cfg = decode::build_cfg(code, decode::branch_target)
        .map_err(|e| CompileError::new(format!("{pass} decode: {e}")))?;
    flow(&cfg, join, |b, state, verify| step(&cfg, b, state, verify))
}

/// Whether lowering `op` onto GFX12 implicitly overwrites `scc` (besides an
/// explicit `Bank::Scc` destination). Scalar ALU ops except `s_mul_i32`,
/// `s_mov_b32`, and `s_cselect_b32` write `scc`.
pub(crate) fn clobbers_scc(op: &Op, dst_bank: Option<Bank>) -> bool {
    let is_vgpr = dst_bank == Some(Bank::Vgpr);
    match *op {
        Op::WorkgroupId(axis) => axis != 0,
        Op::Un(unop, _) => !is_vgpr && matches!(unop, UnOp::Not | UnOp::Neg | UnOp::BitCount),
        Op::Bin(binop, _, _) => {
            !is_vgpr
                && match binop {
                    BinOp::Mul | BinOp::MulU24 | BinOp::MulHiU | BinOp::MulHiI | BinOp::Ldexp => {
                        false
                    }
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::And
                    | BinOp::Or
                    | BinOp::Xor
                    | BinOp::AndN2
                    | BinOp::Shl
                    | BinOp::Lshr
                    | BinOp::Ashr
                    | BinOp::MinI
                    | BinOp::MaxI
                    | BinOp::MinU
                    | BinOp::MaxU
                    | BinOp::AddF
                    | BinOp::SubF
                    | BinOp::MulF
                    | BinOp::MinF
                    | BinOp::MaxF => true,
                }
        }
        Op::AddU64(_, _) | Op::BfeU32 { .. } | Op::BfeI32 { .. } => !is_vgpr,
        Op::ExecSaveAnd(_) | Op::ExecOr(_) | Op::ExecMaskOff(_) | Op::ExecWqm | Op::DataAddr => {
            true
        }
        Op::Const(_)
        | Op::Undef
        | Op::UserSgpr { .. }
        | Op::SysSgpr(_)
        | Op::SysVgpr(_)
        | Op::LocalIdPacked
        | Op::LaneId
        | Op::Copy(_)
        | Op::ReadFirstLane(_)
        | Op::Combine(_)
        | Op::Extract(_, _)
        | Op::Cmp(_, _, _)
        | Op::Select { .. }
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
        | Op::ExecSet(_)
        | Op::ExecRead => false,
    }
}
