pub mod decode;
pub mod emit;
pub mod encode;
mod hazard;
pub mod hazardcheck;
mod rsrc;
pub mod tail;
mod wait;
pub mod waitcheck;
#[rustfmt::skip]
pub mod isa_defs;

use crate::ir::{Bank, BinOp, Op, UnOp};

/// Physical state an IR operation overwrites on GFX12 besides its explicit destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Clobbers {
    pub(crate) scc: bool,
    pub(crate) scratch_sgpr: bool,
    pub(crate) scratch_vgpr: bool,
}

/// Implicit register writes of each IR op under GFX12 lowering.
pub(crate) fn op_clobbers(op: &Op, dst_bank: Option<Bank>) -> Clobbers {
    let is_vgpr = dst_bank == Some(Bank::Vgpr);
    let scratch_sgpr = matches!(*op, Op::Combine(_)) && !is_vgpr;
    let scratch_vgpr = match *op {
        Op::Un(UnOp::Abs, _) => is_vgpr,
        Op::Bin(_, _, _)
        | Op::BfeU32 { .. }
        | Op::BfeI32 { .. }
        | Op::Select { .. }
        | Op::Combine(_) => is_vgpr,
        Op::Cmp(_, _, _) => dst_bank != Some(Bank::Scc),
        Op::VFmaF32(_, _, _) | Op::VLshlAddU32 { .. } => true,
        Op::Un(_, _)
        | Op::Const(_)
        | Op::Undef
        | Op::UserSgpr { .. }
        | Op::SysSgpr(_)
        | Op::SysVgpr(_)
        | Op::WorkgroupId(_)
        | Op::LocalIdPacked
        | Op::LaneId
        | Op::Copy(_)
        | Op::ReadFirstLane(_)
        | Op::Extract(_, _)
        | Op::SLoad { .. }
        | Op::BufferLoad { .. }
        | Op::BufferStore { .. }
        | Op::BufferLoadFormat { .. }
        | Op::BufferStoreFormat { .. }
        | Op::ImageLoad { .. }
        | Op::ImageStore { .. }
        | Op::ImageSample { .. }
        | Op::Derivative { .. }
        | Op::DsLoad { .. }
        | Op::DsStore { .. }
        | Op::SetM0(_)
        | Op::LdsParamLoad { .. }
        | Op::LdsParamRaw { .. }
        | Op::VInterpP10 { .. }
        | Op::VInterpP2 { .. }
        | Op::Exp { .. }
        | Op::WorkgroupBarrier
        | Op::ExecSaveAnd(_)
        | Op::ExecSet(_)
        | Op::ExecOr(_)
        | Op::ExecMaskOff(_)
        | Op::ExecRead
        | Op::ExecWqm => false,
    };
    Clobbers {
        scc: clobbers_scc(op, dst_bank),
        scratch_sgpr,
        scratch_vgpr,
    }
}

/// Whether lowering `op` onto GFX12 implicitly overwrites `scc` (besides an
/// explicit `Bank::Scc` destination). Scalar ALU ops except `s_mul_i32`,
/// `s_mov_b32`, and `s_cselect_b32` write `scc`.
pub(crate) fn clobbers_scc(op: &Op, dst_bank: Option<Bank>) -> bool {
    let is_vgpr = dst_bank == Some(Bank::Vgpr);
    match *op {
        Op::WorkgroupId(axis) => axis != 0,
        Op::Un(unop, _) => !is_vgpr && matches!(unop, UnOp::Not | UnOp::Neg),
        Op::Bin(binop, _, _) => {
            !is_vgpr
                && match binop {
                    BinOp::Mul => false,
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::MulHiU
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
        Op::BfeU32 { .. } | Op::BfeI32 { .. } => !is_vgpr,
        Op::ExecSaveAnd(_) | Op::ExecOr(_) | Op::ExecMaskOff(_) | Op::ExecWqm => true,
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
        | Op::VFmaF32(_, _, _)
        | Op::SLoad { .. }
        | Op::BufferLoad { .. }
        | Op::BufferStore { .. }
        | Op::BufferLoadFormat { .. }
        | Op::BufferStoreFormat { .. }
        | Op::ImageLoad { .. }
        | Op::ImageStore { .. }
        | Op::ImageSample { .. }
        | Op::Derivative { .. }
        | Op::DsLoad { .. }
        | Op::DsStore { .. }
        | Op::SetM0(_)
        | Op::LdsParamLoad { .. }
        | Op::LdsParamRaw { .. }
        | Op::VInterpP10 { .. }
        | Op::VInterpP2 { .. }
        | Op::Exp { .. }
        | Op::WorkgroupBarrier
        | Op::ExecSet(_)
        | Op::ExecRead => false,
    }
}
