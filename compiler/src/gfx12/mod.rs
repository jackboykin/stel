pub mod decode;
mod delay;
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
#[rustfmt::skip]
pub mod rsrc_defs;

use crate::ir::{Bank, BinOp, Op, UnOp};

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
        | Op::SLoad { .. }
        | Op::BufferLoad { .. }
        | Op::BufferStore { .. }
        | Op::BufferAtomic { .. }
        | Op::BufferLoadFormat { .. }
        | Op::BufferStoreFormat { .. }
        | Op::ImageLoad { .. }
        | Op::ImageStore { .. }
        | Op::ImageSample { .. }
        | Op::Derivative { .. }
        | Op::GlobalAtomic { .. }
        | Op::GlobalLoad { .. }
        | Op::GlobalStore { .. }
        | Op::ScratchLoad { .. }
        | Op::ScratchStore { .. }
        | Op::DsLoad { .. }
        | Op::DsStore { .. }
        | Op::DsAtomic { .. }
        | Op::Bpermute { .. }
        | Op::ReadLane { .. }
        | Op::RowLoad { .. }
        | Op::RowStore { .. }
        | Op::SetM0(_)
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
