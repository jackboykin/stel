pub(crate) use crate::spirv_shapes_defs::{
    DECORATION_ID_PARAMS, EXECUTION_MODE_ID_PARAMS, IMAGE_OPERANDS_PARAMS, MEMORY_ACCESS_PARAMS,
    TENSOR_ADDRESSING_PARAMS, TENSOR_OPERANDS_PARAMS,
};
use crate::spirv_shapes_defs::{GLSL_STD_450_OPERANDS, OP_SHAPES};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tail {
    None,
    Ids,
    PairLitId,
    PairIdLit,
    ImageOperands,
    MemoryAccess,
    TensorOperands,
    MemoryAccessThenTensorAddr,
    StringThenIds,
    Decoration,
    ExecutionMode,
    SpecConstantOp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OpShape {
    pub name: &'static str,
    pub has_type: bool,
    pub has_result: bool,
    pub needs: u8,
    pub prefix_len: u8,
    pub prefix_ids: u16,
    pub tail: Tail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BitParam {
    pub bit_mask: u32,
    pub word_count: u8,
    pub is_id: bool,
}

pub(crate) fn op_shape(opcode: u16) -> Option<OpShape> {
    OP_SHAPES
        .binary_search_by_key(&opcode, |&(op, _)| op)
        .ok()
        .map(|i| OP_SHAPES[i].1)
}

pub(crate) fn glsl_std_450_operands(inst: u32) -> Option<u8> {
    GLSL_STD_450_OPERANDS
        .binary_search_by_key(&inst, |&(op, _)| op)
        .ok()
        .map(|i| GLSL_STD_450_OPERANDS[i].1)
}
