//! Decoding gfx12 machine code into instructions the executor runs.
//!
//! Encodings and field positions are AMD's RDNA4 ISA (the machine-readable
//! XML as tinygrad ships it, `autogen/amd/rdna4/ins.py`). Opcode numbers come
//! from stel-compiler's `isa_defs` (extracted from mesa's `aco_opcodes.py`)
//! where it has them, and from the same AMD XML (`enum.py`) where it does
//! not. Operands are normalised here so the executor sees one shape per
//! instruction whatever its encoding: e32 forms name VCC explicitly, `v_fmac`
//! names its accumulator, VOPC names its mask destination.

use alloc::format;

use stel_compiler::gfx12::isa_defs as d;

use crate::SimError;

macro_rules! ops {
    ($($v:ident $n:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Op { $($v,)* }
        impl Op {
            pub(crate) fn name(self) -> &'static str {
                match self { $(Op::$v => $n,)* }
            }
        }
    };
}

ops! {
    SMovB32 "s_mov_b32", SMovB64 "s_mov_b64", SNotB32 "s_not_b32", SAbsI32 "s_abs_i32",
    SAndSaveexecB32 "s_and_saveexec_b32", SOrSaveexecB32 "s_or_saveexec_b32",
    SXorSaveexecB32 "s_xor_saveexec_b32", SAndNot1SaveexecB32 "s_and_not1_saveexec_b32",
    SAndNot1WrexecB32 "s_and_not1_wrexec_b32", SBarrierSignal "s_barrier_signal",
    SAddCoU32 "s_add_co_u32", SSubCoU32 "s_sub_co_u32", SAddCoI32 "s_add_co_i32",
    SSubCoI32 "s_sub_co_i32", SAddCoCiU32 "s_add_co_ci_u32", SSubCoCiU32 "s_sub_co_ci_u32",
    SMinI32 "s_min_i32", SMinU32 "s_min_u32", SMaxI32 "s_max_i32", SMaxU32 "s_max_u32",
    SCselectB32 "s_cselect_b32", SAndB32 "s_and_b32", SOrB32 "s_or_b32", SXorB32 "s_xor_b32",
    SAndNot1B32 "s_and_not1_b32", SOrNot1B32 "s_or_not1_b32", SLshlB32 "s_lshl_b32",
    SLshrB32 "s_lshr_b32", SAshrI32 "s_ashr_i32", SBfeU32 "s_bfe_u32", SBfeI32 "s_bfe_i32",
    SMulI32 "s_mul_i32", SMulHiU32 "s_mul_hi_u32", SMulHiI32 "s_mul_hi_i32",
    SMovkI32 "s_movk_i32", SAddkCoI32 "s_addk_co_i32", SMulkI32 "s_mulk_i32",
    SCmpEqI32 "s_cmp_eq_i32", SCmpLgI32 "s_cmp_lg_i32", SCmpGtI32 "s_cmp_gt_i32",
    SCmpGeI32 "s_cmp_ge_i32", SCmpLtI32 "s_cmp_lt_i32", SCmpLeI32 "s_cmp_le_i32",
    SCmpEqU32 "s_cmp_eq_u32", SCmpLgU32 "s_cmp_lg_u32", SCmpGtU32 "s_cmp_gt_u32",
    SCmpGeU32 "s_cmp_ge_u32", SCmpLtU32 "s_cmp_lt_u32", SCmpLeU32 "s_cmp_le_u32",
    SNop "s_nop", SClause "s_clause", SDelayAlu "s_delay_alu", SWaitAlu "s_wait_alu",
    SWaitIdle "s_wait_idle", SWaitLoadcnt "s_wait_loadcnt", SWaitStorecnt "s_wait_storecnt",
    SWaitSamplecnt "s_wait_samplecnt", SWaitBvhcnt "s_wait_bvhcnt",
    SWaitExpcnt "s_wait_expcnt", SWaitDscnt "s_wait_dscnt", SWaitKmcnt "s_wait_kmcnt",
    SWaitLoadcntDscnt "s_wait_loadcnt_dscnt", SWaitStorecntDscnt "s_wait_storecnt_dscnt",
    SBarrierWait "s_barrier_wait", SCodeEnd "s_code_end", SBranch "s_branch",
    SCbranchScc0 "s_cbranch_scc0", SCbranchScc1 "s_cbranch_scc1",
    SCbranchVccz "s_cbranch_vccz", SCbranchVccnz "s_cbranch_vccnz",
    SCbranchExecz "s_cbranch_execz", SCbranchExecnz "s_cbranch_execnz", SEndpgm "s_endpgm",
    SLoadB32 "s_load_b32", SLoadB64 "s_load_b64", SLoadB96 "s_load_b96",
    SLoadB128 "s_load_b128", SLoadB256 "s_load_b256", SLoadB512 "s_load_b512",
    VNop "v_nop", VMovB32 "v_mov_b32", VReadfirstlaneB32 "v_readfirstlane_b32",
    VCvtF32I32 "v_cvt_f32_i32", VCvtF32U32 "v_cvt_f32_u32", VCvtU32F32 "v_cvt_u32_f32",
    VCvtI32F32 "v_cvt_i32_f32", VTruncF32 "v_trunc_f32", VCeilF32 "v_ceil_f32",
    VRndneF32 "v_rndne_f32", VFloorF32 "v_floor_f32", VExpF32 "v_exp_f32", VLogF32 "v_log_f32",
    VRcpF32 "v_rcp_f32", VRsqF32 "v_rsq_f32", VSqrtF32 "v_sqrt_f32", VSinF32 "v_sin_f32",
    VCosF32 "v_cos_f32", VNotB32 "v_not_b32",
    VCndmaskB32 "v_cndmask_b32", VAddF32 "v_add_f32", VSubF32 "v_sub_f32",
    VSubrevF32 "v_subrev_f32", VMulF32 "v_mul_f32", VFmacF32 "v_fmac_f32",
    VMinNumF32 "v_min_num_f32", VMaxNumF32 "v_max_num_f32", VMinI32 "v_min_i32",
    VMaxI32 "v_max_i32", VMinU32 "v_min_u32", VMaxU32 "v_max_u32",
    VLshlrevB32 "v_lshlrev_b32", VLshrrevB32 "v_lshrrev_b32", VAshrrevI32 "v_ashrrev_i32",
    VAndB32 "v_and_b32", VOrB32 "v_or_b32", VXorB32 "v_xor_b32", VAddNcU32 "v_add_nc_u32",
    VSubNcU32 "v_sub_nc_u32", VSubrevNcU32 "v_subrev_nc_u32",
    VFmaF32 "v_fma_f32", VBfeU32 "v_bfe_u32", VBfeI32 "v_bfe_i32", VBfiB32 "v_bfi_b32",
    VMulLoU32 "v_mul_lo_u32", VMulHiU32 "v_mul_hi_u32", VMulHiI32 "v_mul_hi_i32",
    VLshlAddU32 "v_lshl_add_u32", VAdd3U32 "v_add3_u32", VMbcntLoU32B32 "v_mbcnt_lo_u32_b32",
    VAddCoU32 "v_add_co_u32", VSubCoU32 "v_sub_co_u32",
    VCmpEqI32 "v_cmp_eq_i32", VCmpNeI32 "v_cmp_ne_i32", VCmpLtI32 "v_cmp_lt_i32",
    VCmpLeI32 "v_cmp_le_i32", VCmpGtI32 "v_cmp_gt_i32", VCmpGeI32 "v_cmp_ge_i32",
    VCmpEqU32 "v_cmp_eq_u32", VCmpNeU32 "v_cmp_ne_u32", VCmpLtU32 "v_cmp_lt_u32",
    VCmpLeU32 "v_cmp_le_u32", VCmpGtU32 "v_cmp_gt_u32", VCmpGeU32 "v_cmp_ge_u32",
    VCmpEqF32 "v_cmp_eq_f32", VCmpLgF32 "v_cmp_lg_f32", VCmpLtF32 "v_cmp_lt_f32",
    VCmpLeF32 "v_cmp_le_f32", VCmpGtF32 "v_cmp_gt_f32", VCmpGeF32 "v_cmp_ge_f32",
    VCmpOF32 "v_cmp_o_f32", VCmpUF32 "v_cmp_u_f32", VCmpNgeF32 "v_cmp_nge_f32",
    VCmpNlgF32 "v_cmp_nlg_f32", VCmpNgtF32 "v_cmp_ngt_f32", VCmpNleF32 "v_cmp_nle_f32",
    VCmpNeqF32 "v_cmp_neq_f32", VCmpNltF32 "v_cmp_nlt_f32",
    BufferLoadB32 "buffer_load_b32", BufferLoadB64 "buffer_load_b64",
    BufferLoadB96 "buffer_load_b96", BufferLoadB128 "buffer_load_b128",
    BufferStoreB32 "buffer_store_b32", BufferStoreB64 "buffer_store_b64",
    BufferStoreB96 "buffer_store_b96", BufferStoreB128 "buffer_store_b128",
    DsLoadB32 "ds_load_b32", DsLoadB64 "ds_load_b64", DsLoadB96 "ds_load_b96",
    DsLoadB128 "ds_load_b128", DsStoreB32 "ds_store_b32", DsStoreB64 "ds_store_b64",
    DsStoreB96 "ds_store_b96", DsStoreB128 "ds_store_b128",
    ImageLoad "image_load", ImageStore "image_store", ImageSampleLz "image_sample_lz",
}

use Op::*;

const SOP1: &[(u32, Op)] = &[
    (d::OP_S_MOV_B32, SMovB32),
    (d::OP_S_MOV_B64, SMovB64),
    (d::OP_S_NOT_B32, SNotB32),
    (d::OP_S_ABS_I32, SAbsI32),
    (d::OP_S_AND_SAVEEXEC_B32, SAndSaveexecB32),
    (d::OP_S_OR_SAVEEXEC_B32, SOrSaveexecB32),
    (d::OP_S_XOR_SAVEEXEC_B32, SXorSaveexecB32),
    (d::OP_S_ANDN2_SAVEEXEC_B32, SAndNot1SaveexecB32),
    (d::OP_S_ANDN2_WREXEC_B32, SAndNot1WrexecB32),
    (d::OP_S_BARRIER_SIGNAL, SBarrierSignal),
];

const SOP2: &[(u32, Op)] = &[
    (d::OP_S_ADD_U32, SAddCoU32),
    (d::OP_S_SUB_U32, SSubCoU32),
    (d::OP_S_ADD_I32, SAddCoI32),
    (d::OP_S_SUB_I32, SSubCoI32),
    (d::OP_S_ADDC_U32, SAddCoCiU32),
    (d::OP_S_SUBB_U32, SSubCoCiU32),
    (d::OP_S_MIN_I32, SMinI32),
    (d::OP_S_MIN_U32, SMinU32),
    (d::OP_S_MAX_I32, SMaxI32),
    (d::OP_S_MAX_U32, SMaxU32),
    (d::OP_S_CSELECT_B32, SCselectB32),
    (d::OP_S_AND_B32, SAndB32),
    (d::OP_S_OR_B32, SOrB32),
    (d::OP_S_XOR_B32, SXorB32),
    (d::OP_S_ANDN2_B32, SAndNot1B32),
    (d::OP_S_ORN2_B32, SOrNot1B32),
    (d::OP_S_LSHL_B32, SLshlB32),
    (d::OP_S_LSHR_B32, SLshrB32),
    (d::OP_S_ASHR_I32, SAshrI32),
    (d::OP_S_BFE_U32, SBfeU32),
    (d::OP_S_BFE_I32, SBfeI32),
    (d::OP_S_MUL_I32, SMulI32),
    (d::OP_S_MUL_HI_U32, SMulHiU32),
    (d::OP_S_MUL_HI_I32, SMulHiI32),
];

const SOPK: &[(u32, Op)] = &[
    (d::OP_S_MOVK_I32, SMovkI32),
    (d::OP_S_ADDK_I32, SAddkCoI32),
    (d::OP_S_MULK_I32, SMulkI32),
];

const SOPC: &[(u32, Op)] = &[
    (d::OP_S_CMP_EQ_I32, SCmpEqI32),
    (d::OP_S_CMP_LG_I32, SCmpLgI32),
    (d::OP_S_CMP_GT_I32, SCmpGtI32),
    (d::OP_S_CMP_GE_I32, SCmpGeI32),
    (d::OP_S_CMP_LT_I32, SCmpLtI32),
    (d::OP_S_CMP_LE_I32, SCmpLeI32),
    (d::OP_S_CMP_EQ_U32, SCmpEqU32),
    (d::OP_S_CMP_LG_U32, SCmpLgU32),
    (d::OP_S_CMP_GT_U32, SCmpGtU32),
    (d::OP_S_CMP_GE_U32, SCmpGeU32),
    (d::OP_S_CMP_LT_U32, SCmpLtU32),
    (d::OP_S_CMP_LE_U32, SCmpLeU32),
];

// s_clause and s_delay_alu are not in isa_defs; AMD's XML numbers them.
const SOPP: &[(u32, Op)] = &[
    (d::OP_S_NOP, SNop),
    (0x05, SClause),
    (0x07, SDelayAlu),
    (d::OP_S_WAITCNT_DEPCTR, SWaitAlu),
    (d::OP_S_WAIT_IDLE, SWaitIdle),
    (d::OP_S_WAIT_LOADCNT, SWaitLoadcnt),
    (d::OP_S_WAIT_STORECNT, SWaitStorecnt),
    (d::OP_S_WAIT_SAMPLECNT, SWaitSamplecnt),
    (d::OP_S_WAIT_BVHCNT, SWaitBvhcnt),
    (d::OP_S_WAIT_EXPCNT, SWaitExpcnt),
    (d::OP_S_WAIT_DSCNT, SWaitDscnt),
    (d::OP_S_WAIT_KMCNT, SWaitKmcnt),
    (d::OP_S_WAIT_LOADCNT_DSCNT, SWaitLoadcntDscnt),
    (d::OP_S_WAIT_STORECNT_DSCNT, SWaitStorecntDscnt),
    (d::OP_S_BARRIER_WAIT, SBarrierWait),
    (d::OP_S_CODE_END, SCodeEnd),
    (d::OP_S_BRANCH, SBranch),
    (d::OP_S_CBRANCH_SCC0, SCbranchScc0),
    (d::OP_S_CBRANCH_SCC1, SCbranchScc1),
    (d::OP_S_CBRANCH_VCCZ, SCbranchVccz),
    (d::OP_S_CBRANCH_VCCNZ, SCbranchVccnz),
    (d::OP_S_CBRANCH_EXECZ, SCbranchExecz),
    (d::OP_S_CBRANCH_EXECNZ, SCbranchExecnz),
    (d::OP_S_ENDPGM, SEndpgm),
];

// s_load_b96 and s_load_b512 from AMD's XML.
const SMEM: &[(u32, Op)] = &[
    (d::OP_S_LOAD_DWORD, SLoadB32),
    (d::OP_S_LOAD_DWORDX2, SLoadB64),
    (d::OP_S_LOAD_DWORDX4, SLoadB128),
    (d::OP_S_LOAD_DWORDX8, SLoadB256),
    (0x04, SLoadB512),
    (0x05, SLoadB96),
];

const VOP1: &[(u32, Op)] = &[
    (d::OP_V_NOP, VNop),
    (d::OP_V_MOV_B32, VMovB32),
    (d::OP_V_READFIRSTLANE_B32, VReadfirstlaneB32),
    (d::OP_V_CVT_F32_I32, VCvtF32I32),
    (d::OP_V_CVT_F32_U32, VCvtF32U32),
    (d::OP_V_CVT_U32_F32, VCvtU32F32),
    (d::OP_V_CVT_I32_F32, VCvtI32F32),
    (d::OP_V_TRUNC_F32, VTruncF32),
    (d::OP_V_CEIL_F32, VCeilF32),
    (d::OP_V_RNDNE_F32, VRndneF32),
    (d::OP_V_FLOOR_F32, VFloorF32),
    (d::OP_V_EXP_F32, VExpF32),
    (d::OP_V_LOG_F32, VLogF32),
    (d::OP_V_RCP_F32, VRcpF32),
    (d::OP_V_RSQ_F32, VRsqF32),
    (d::OP_V_SQRT_F32, VSqrtF32),
    (d::OP_V_SIN_F32, VSinF32),
    (d::OP_V_COS_F32, VCosF32),
    (d::OP_V_NOT_B32, VNotB32),
];

const VOP2: &[(u32, Op)] = &[
    (d::OP_V_CNDMASK_B32, VCndmaskB32),
    (d::OP_V_ADD_F32, VAddF32),
    (d::OP_V_SUB_F32, VSubF32),
    (d::OP_V_SUBREV_F32, VSubrevF32),
    (d::OP_V_MUL_F32, VMulF32),
    (d::OP_V_FMAC_F32, VFmacF32),
    (d::OP_V_MIN_F32, VMinNumF32),
    (d::OP_V_MAX_F32, VMaxNumF32),
    (d::OP_V_MIN_I32, VMinI32),
    (d::OP_V_MAX_I32, VMaxI32),
    (d::OP_V_MIN_U32, VMinU32),
    (d::OP_V_MAX_U32, VMaxU32),
    (d::OP_V_LSHLREV_B32, VLshlrevB32),
    (d::OP_V_LSHRREV_B32, VLshrrevB32),
    (d::OP_V_ASHRREV_I32, VAshrrevI32),
    (d::OP_V_AND_B32, VAndB32),
    (d::OP_V_OR_B32, VOrB32),
    (d::OP_V_XOR_B32, VXorB32),
    (d::OP_V_ADD_U32, VAddNcU32),
    (d::OP_V_SUB_U32, VSubNcU32),
    (d::OP_V_SUBREV_U32, VSubrevNcU32),
];

// v_mbcnt_lo_u32_b32 from AMD's XML.
const VOP3: &[(u32, Op)] = &[
    (d::OP_V_FMA_F32, VFmaF32),
    (d::OP_V_BFE_U32, VBfeU32),
    (d::OP_V_BFE_I32, VBfeI32),
    (d::OP_V_BFI_B32, VBfiB32),
    (d::OP_V_MUL_LO_U32, VMulLoU32),
    (d::OP_V_MUL_HI_U32, VMulHiU32),
    (d::OP_V_MUL_HI_I32, VMulHiI32),
    (d::OP_V_LSHL_ADD_U32, VLshlAddU32),
    (d::OP_V_ADD3_U32, VAdd3U32),
    (0x31f, VMbcntLoU32B32),
];

const VOP3SD: &[(u32, Op)] = &[
    (d::OP_V_ADD_CO_U32_E64, VAddCoU32),
    (d::OP_V_SUB_CO_U32_E64, VSubCoU32),
];

// The negated float compares (nge, nlg, ngt, nle, nlt) from AMD's XML.
const VOPC: &[(u32, Op)] = &[
    (d::OP_V_CMP_EQ_I32, VCmpEqI32),
    (d::OP_V_CMP_LG_I32, VCmpNeI32),
    (d::OP_V_CMP_LT_I32, VCmpLtI32),
    (d::OP_V_CMP_LE_I32, VCmpLeI32),
    (d::OP_V_CMP_GT_I32, VCmpGtI32),
    (d::OP_V_CMP_GE_I32, VCmpGeI32),
    (d::OP_V_CMP_EQ_U32, VCmpEqU32),
    (d::OP_V_CMP_LG_U32, VCmpNeU32),
    (d::OP_V_CMP_LT_U32, VCmpLtU32),
    (d::OP_V_CMP_LE_U32, VCmpLeU32),
    (d::OP_V_CMP_GT_U32, VCmpGtU32),
    (d::OP_V_CMP_GE_U32, VCmpGeU32),
    (d::OP_V_CMP_EQ_F32, VCmpEqF32),
    (d::OP_V_CMP_LG_F32, VCmpLgF32),
    (d::OP_V_CMP_LT_F32, VCmpLtF32),
    (d::OP_V_CMP_LE_F32, VCmpLeF32),
    (d::OP_V_CMP_GT_F32, VCmpGtF32),
    (d::OP_V_CMP_GE_F32, VCmpGeF32),
    (d::OP_V_CMP_O_F32, VCmpOF32),
    (d::OP_V_CMP_U_F32, VCmpUF32),
    (0x19, VCmpNgeF32),
    (0x1a, VCmpNlgF32),
    (0x1b, VCmpNgtF32),
    (0x1c, VCmpNleF32),
    (d::OP_V_CMP_NEQ_F32, VCmpNeqF32),
    (0x1e, VCmpNltF32),
];

const VBUFFER: &[(u32, Op)] = &[
    (d::OP_BUFFER_LOAD_DWORD, BufferLoadB32),
    (d::OP_BUFFER_LOAD_DWORDX2, BufferLoadB64),
    (d::OP_BUFFER_LOAD_DWORDX3, BufferLoadB96),
    (d::OP_BUFFER_LOAD_DWORDX4, BufferLoadB128),
    (d::OP_BUFFER_STORE_DWORD, BufferStoreB32),
    (d::OP_BUFFER_STORE_DWORDX2, BufferStoreB64),
    (d::OP_BUFFER_STORE_DWORDX3, BufferStoreB96),
    (d::OP_BUFFER_STORE_DWORDX4, BufferStoreB128),
];

// ds_load_b96 and ds_store_b96 from AMD's XML.
const DS: &[(u32, Op)] = &[
    (d::OP_DS_READ_B32, DsLoadB32),
    (d::OP_DS_READ_B64, DsLoadB64),
    (0xfe, DsLoadB96),
    (d::OP_DS_READ_B128, DsLoadB128),
    (d::OP_DS_WRITE_B32, DsStoreB32),
    (d::OP_DS_WRITE_B64, DsStoreB64),
    (0xde, DsStoreB96),
    (d::OP_DS_WRITE_B128, DsStoreB128),
];

const VIMAGE: &[(u32, Op)] = &[
    (d::OP_IMAGE_LOAD, ImageLoad),
    (d::OP_IMAGE_STORE, ImageStore),
];

const VSAMPLE: &[(u32, Op)] = &[(d::OP_IMAGE_SAMPLE_LZ, ImageSampleLz)];

/// An image instruction's DIM field (llvm's `dim:SQ_RSRC_IMG_*`).
const DIM_2D: u32 = 1;
const DIM_2D_ARRAY: u32 = 5;

/// Where VOP3 places the VOPC, VOP2 and VOP1 opcodes (AMD's XML).
const VOP3_FROM_VOP2: u32 = 0x100;
const VOP3_FROM_VOP1: u32 = 0x180;

pub(crate) const VCC_LO: u8 = 106;
pub(crate) const NULL: u8 = 124;
pub(crate) const EXEC_LO: u8 = 126;

/// A source operand. Inline constants keep their code: their value
/// depends on the width the instruction reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Src {
    Sgpr(u8),
    Vgpr(u8),
    Inline(u8),
    Lit(u32),
    Scc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dst {
    None,
    Sgpr(u8),
    Vgpr(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mem {
    pub base: u8,
    pub soffset: u8,
    pub vaddr: u8,
    pub data: u8,
    pub offset: u32,
    pub offen: bool,
    pub idxen: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Img {
    pub rsrc: u8,
    pub samp: u8,
    pub addr: [u8; 3],
    pub data: u8,
    pub dmask: u8,
    pub array: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Salu,
    Sopp,
    Smem,
    Valu,
    Buffer,
    Lds,
    Image,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Inst {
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
    pub imm: u16,
    pub mem: Mem,
    pub img: Img,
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
            imm: 0,
            mem: Mem::default(),
            img: Img::default(),
        }
    }
}

fn bits(w: u32, hi: u32, lo: u32) -> u32 {
    (w >> lo) & ((1u32 << (hi - lo + 1)) - 1)
}

fn find(table: &[(u32, Op)], code: u32, enc: &str, pc: usize) -> Result<Op, SimError> {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, op)| *op)
        .ok_or_else(|| {
            SimError::Decode(format!(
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
    fn at(&self, i: usize) -> Result<u32, SimError> {
        self.code.get(self.pc + i).copied().ok_or_else(|| {
            SimError::Decode(format!(
                "instruction at byte {:#x} runs past the code",
                self.pc * 4
            ))
        })
    }

    fn src(&self, code: u32, base: usize, lit: &mut bool) -> Result<Src, SimError> {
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
                return Err(SimError::Decode(format!(
                    "source operand {code} (dpp, aperture or reserved) at byte {:#x}",
                    self.pc * 4
                )));
            }
        })
    }

    fn sdst(&self, code: u32) -> Result<Dst, SimError> {
        match code {
            0..=127 => Ok(Dst::Sgpr(code as u8)),
            _ => Err(SimError::Decode(format!(
                "scalar destination {code} at byte {:#x}",
                self.pc * 4
            ))),
        }
    }
}

pub(crate) fn decode(code: &[u32], pc: usize) -> Result<Inst, SimError> {
    let w = Words { code, pc };
    let w0 = w.at(0)?;
    match (w0 >> 23, w0 >> 25, w0 >> 26, w0 >> 28, w0 >> 30) {
        (0b1_0111_1101, ..) => sop1(&w, w0),
        (0b1_0111_1110, ..) => sopc(&w, w0),
        (0b1_0111_1111, ..) => sopp(&w, w0),
        (_, 0b011_1111, ..) => vop1(&w, w0),
        (_, 0b011_1110, ..) => vopc(&w, w0),
        (_, _, 0b11_0101, ..) => vop3(&w, w0),
        (_, _, 0b11_1101, ..) => smem(&w, w0),
        (_, _, 0b11_0001, ..) => vbuffer(&w, w0),
        (_, _, 0b11_0110, ..) => ds(&w, w0),
        (_, _, 0b11_0100, ..) => vimage(&w, w0),
        (_, _, 0b11_1001, ..) => vsample(&w, w0),
        (_, _, _, 0b1011, _) => sopk(&w, w0),
        (_, _, _, _, 0b10) => sop2(&w, w0),
        _ if w0 >> 31 == 0 => vop2(&w, w0),
        _ => Err(SimError::Decode(format!(
            "unknown encoding {w0:#010x} at byte {:#x}",
            pc * 4
        ))),
    }
}

fn salu(w: &Words, op: Op, base: usize, srcs: &[u32], dst: Option<u32>) -> Result<Inst, SimError> {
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

fn sop1(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(SOP1, bits(w0, 15, 8), "SOP1", w.pc)?;
    salu(w, op, 1, &[bits(w0, 7, 0)], Some(bits(w0, 22, 16)))
}

fn sop2(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(SOP2, bits(w0, 29, 23), "SOP2", w.pc)?;
    let srcs = [bits(w0, 7, 0), bits(w0, 15, 8)];
    salu(w, op, 1, &srcs, Some(bits(w0, 22, 16)))
}

fn sopc(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(SOPC, bits(w0, 22, 16), "SOPC", w.pc)?;
    salu(w, op, 1, &[bits(w0, 7, 0), bits(w0, 15, 8)], None)
}

fn sopk(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(SOPK, bits(w0, 27, 23), "SOPK", w.pc)?;
    let mut i = salu(w, op, 1, &[], Some(bits(w0, 22, 16)))?;
    i.imm = w0 as u16;
    Ok(i)
}

fn sopp(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(SOPP, bits(w0, 22, 16), "SOPP", w.pc)?;
    let mut i = Inst::new(op, Unit::Sopp, 1);
    i.imm = w0 as u16;
    Ok(i)
}

fn smem(w: &Words, w0: u32) -> Result<Inst, SimError> {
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

fn vop1(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(VOP1, bits(w0, 16, 9), "VOP1", w.pc)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 1);
    i.src[0] = w.src(bits(w0, 8, 0), 1, &mut lit)?;
    let vdst = bits(w0, 24, 17);
    i.dst = if op == VReadfirstlaneB32 {
        w.sdst(vdst)?
    } else {
        Dst::Vgpr(vdst as u8)
    };
    if op == VNop {
        i.dst = Dst::None;
    }
    i.words += u8::from(lit);
    Ok(i)
}

fn vop2(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(VOP2, bits(w0, 30, 25), "VOP2", w.pc)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 1);
    let vdst = bits(w0, 24, 17) as u8;
    i.src[0] = w.src(bits(w0, 8, 0), 1, &mut lit)?;
    i.src[1] = Src::Vgpr(bits(w0, 16, 9) as u8);
    i.dst = Dst::Vgpr(vdst);
    i.src[2] = match op {
        VCndmaskB32 => Src::Sgpr(VCC_LO),
        VFmacF32 => Src::Vgpr(vdst),
        _ => Src::Inline(128),
    };
    i.words += u8::from(lit);
    Ok(i)
}

fn vopc(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(VOPC, bits(w0, 24, 17), "VOPC", w.pc)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 1);
    i.src[0] = w.src(bits(w0, 8, 0), 1, &mut lit)?;
    i.src[1] = Src::Vgpr(bits(w0, 16, 9) as u8);
    i.sdst = Dst::Sgpr(VCC_LO);
    i.words += u8::from(lit);
    Ok(i)
}

fn vop3_op(code: u32, pc: usize) -> Result<(Op, usize), SimError> {
    let arity = |op: Op| match op {
        VNop => 0,
        VFmaF32 | VBfeU32 | VBfeI32 | VBfiB32 | VLshlAddU32 | VAdd3U32 | VCndmaskB32 => 3,
        _ => 2,
    };
    let op = match code {
        0..VOP3_FROM_VOP2 => find(VOPC, code, "VOP3 (VOPC)", pc)?,
        VOP3_FROM_VOP2..VOP3_FROM_VOP1 => find(VOP2, code - VOP3_FROM_VOP2, "VOP3 (VOP2)", pc)?,
        VOP3_FROM_VOP1..0x200 => {
            let op = find(VOP1, code - VOP3_FROM_VOP1, "VOP3 (VOP1)", pc)?;
            return Ok((op, usize::from(op != VNop)));
        }
        _ => match VOP3SD.iter().find(|(c, _)| *c == code) {
            Some(&(_, op)) => op,
            None => find(VOP3, code, "VOP3", pc)?,
        },
    };
    Ok((op, arity(op)))
}

fn vop3(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let (op, n) = vop3_op(bits(w0, 25, 16), w.pc)?;
    let w1 = w.at(1)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 2);
    for (k, s) in i.src.iter_mut().enumerate().take(n) {
        *s = w.src(bits(w1, 9 * k as u32 + 8, 9 * k as u32), 2, &mut lit)?;
    }
    if op == VFmacF32 {
        i.src[2] = Src::Vgpr(bits(w0, 7, 0) as u8);
    }
    i.neg = bits(w1, 31, 29) as u8;
    i.omod = bits(w1, 28, 27) as u8;
    i.clamp = bits(w0, 15, 15) != 0;
    let vdst = bits(w0, 7, 0);
    let sd = VOP3SD.iter().any(|(_, o)| *o == op);
    if sd {
        i.sdst = w.sdst(bits(w0, 14, 8))?;
    } else {
        i.abs = bits(w0, 10, 8) as u8;
        i.opsel = bits(w0, 14, 11) as u8;
    }
    let cmp = VOPC.iter().any(|(_, o)| *o == op);
    i.dst = match op {
        VNop => Dst::None,
        _ if cmp => Dst::None,
        VReadfirstlaneB32 => w.sdst(vdst)?,
        _ => Dst::Vgpr(vdst as u8),
    };
    if cmp {
        i.sdst = w.sdst(vdst)?;
    }
    i.words += u8::from(lit);
    Ok(i)
}

fn vbuffer(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(VBUFFER, bits(w0, 21, 14), "VBUFFER", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    if bits(w0, 22, 22) != 0 {
        return Err(SimError::Unsupported(format!(
            "{} with tfe at byte {:#x}",
            op.name(),
            w.pc * 4
        )));
    }
    let mut i = Inst::new(op, Unit::Buffer, 3);
    i.mem = Mem {
        base: bits(w1, 17, 9) as u8,
        soffset: bits(w0, 6, 0) as u8,
        vaddr: bits(w2, 7, 0) as u8,
        data: bits(w1, 7, 0) as u8,
        offset: bits(w2, 31, 8),
        offen: bits(w1, 30, 30) != 0,
        idxen: bits(w1, 31, 31) != 0,
    };
    Ok(i)
}

fn ds(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(DS, bits(w0, 25, 18), "DS", w.pc)?;
    let w1 = w.at(1)?;
    let mut i = Inst::new(op, Unit::Lds, 2);
    i.mem = Mem {
        base: bits(w1, 7, 0) as u8,
        data: bits(w1, 15, 8) as u8,
        offset: bits(w0, 15, 0),
        ..Mem::default()
    };
    i.dst = Dst::Vgpr(bits(w1, 31, 24) as u8);
    Ok(i)
}

fn vimage(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(VIMAGE, bits(w0, 21, 14), "VIMAGE", w.pc)?;
    let w1 = w.at(1)?;
    image(w, op, w0, &[("tfe", bits(w1, 23, 23))], 0)
}

fn vsample(w: &Words, w0: u32) -> Result<Inst, SimError> {
    let op = find(VSAMPLE, bits(w0, 21, 14), "VSAMPLE", w.pc)?;
    let w1 = w.at(1)?;
    let refused = [
        ("tfe", bits(w0, 3, 3)),
        ("lwe", bits(w1, 8, 8)),
        ("unnormalized coordinates", bits(w0, 13, 13)),
    ];
    image(w, op, w0, &refused, bits(w1, 31, 23))
}

fn image(w: &Words, op: Op, w0: u32, refused: &[(&str, u32)], samp: u32) -> Result<Inst, SimError> {
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let dim = bits(w0, 2, 0);
    let dmask = bits(w0, 25, 22);
    let shared = [
        ("r128", bits(w0, 4, 4)),
        ("d16", bits(w0, 5, 5)),
        ("a16", bits(w0, 6, 6)),
        ("dmask 0", u32::from(dmask == 0)),
        (
            "a dim other than 2d or 2d array",
            u32::from(dim != DIM_2D && dim != DIM_2D_ARRAY),
        ),
    ];
    if let Some((what, _)) = refused.iter().chain(&shared).find(|x| x.1 != 0) {
        return Err(SimError::Unsupported(format!(
            "{} with {what} at byte {:#x}",
            op.name(),
            w.pc * 4
        )));
    }
    let mut i = Inst::new(op, Unit::Image, 3);
    i.img = Img {
        rsrc: bits(w1, 17, 9) as u8,
        samp: samp as u8,
        addr: [w2 as u8, (w2 >> 8) as u8, (w2 >> 16) as u8],
        data: w1 as u8,
        dmask: dmask as u8,
        array: dim == DIM_2D_ARRAY,
    };
    Ok(i)
}

#[cfg(test)]
mod tests {
    use alloc::string::{String, ToString};
    use alloc::vec;
    use alloc::vec::Vec;
    use std::process::Command;

    use super::*;

    /// Assemble `lines` with llvm for gfx1201 and return the code words. The
    /// dev shell provides llvm; without it the test fails.
    fn assemble(lines: &[String]) -> Vec<u32> {
        let dir =
            std::env::temp_dir().join(format!("stel_sim_{}_{}", std::process::id(), lines.len()));
        std::fs::create_dir_all(&dir).unwrap();
        let (s, o, b) = (dir.join("t.s"), dir.join("t.o"), dir.join("t.bin"));
        std::fs::write(&s, format!(".text\n{}\n", lines.join("\n"))).unwrap();
        let ok = |c: &mut Command| {
            let name = c.get_program().to_string_lossy().into_owned();
            let out = c
                .output()
                .unwrap_or_else(|e| panic!("{name}: {e}; run the tests inside `nix develop`"));
            let err = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(out.status.success(), "{name} failed:\n{err}");
        };
        ok(Command::new("clang")
            .args(["-target", "amdgcn-amd-amdhsa", "-mcpu=gfx1201", "-c"])
            .arg(&s)
            .arg("-o")
            .arg(&o));
        ok(Command::new("llvm-objcopy")
            .args(["-O", "binary", "--only-section=.text"])
            .arg(&o)
            .arg(&b));
        let bytes = std::fs::read(&b).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let chunks = bytes.as_chunks::<4>().0;
        chunks.iter().map(|c| u32::from_le_bytes(*c)).collect()
    }

    fn smem_dst(op: Op) -> &'static str {
        match op {
            SLoadB32 => "s5",
            SLoadB64 => "s[4:5]",
            SLoadB96 => "s[4:6]",
            SLoadB128 => "s[4:7]",
            SLoadB256 => "s[8:15]",
            _ => "s[16:31]",
        }
    }

    fn vdata(op: Op) -> &'static str {
        match op.name().rsplit('_').next() {
            Some("b32") => "v5",
            Some("b64") => "v[4:5]",
            Some("b96") => "v[4:6]",
            _ => "v[4:7]",
        }
    }

    fn sopp(op: Op) -> String {
        let n = op.name();
        match op {
            SEndpgm | SCodeEnd | SWaitIdle => n.into(),
            SDelayAlu => format!("{n} instid0(VALU_DEP_1)"),
            SBarrierWait => format!("{n} 0xffff"),
            _ => format!("{n} 0x3"),
        }
    }

    fn valu(op: Op) -> Vec<String> {
        let n = op.name();
        match op {
            VNop => vec!["v_nop".into()],
            VReadfirstlaneB32 => vec![format!("{n} s5, v7")],
            VCndmaskB32 => vec![
                format!("{n}_e32 v5, v7, v9, vcc_lo"),
                format!("{n}_e64 v5, s7, v9, s11"),
            ],
            VMulLoU32 | VMulHiU32 | VMulHiI32 | VMbcntLoU32B32 => vec![format!("{n} v5, v7, s9")],
            VAddCoU32 | VSubCoU32 => vec![format!("{n} v5, s7, v9, 64")],
            _ if VOP1.iter().any(|t| t.1 == op) => {
                vec![format!("{n}_e32 v5, v7"), format!("{n}_e64 v5, s7")]
            }
            _ if VOP2.iter().any(|t| t.1 == op) => {
                vec![format!("{n}_e32 v5, v7, v9"), format!("{n}_e64 v5, s7, v9")]
            }
            _ if VOPC.iter().any(|t| t.1 == op) => {
                vec![
                    format!("{n}_e32 vcc_lo, v5, v7"),
                    format!("{n}_e64 s5, v7, s9"),
                ]
            }
            _ => vec![format!("{n} v5, v7, s9, v11")],
        }
    }

    fn sample(op: Op) -> Vec<String> {
        let n = op.name();
        let one = |s: String| vec![s];
        match op {
            SMovB64 => one(format!("{n} s[4:5], s[6:7]")),
            SBarrierSignal => one(format!("{n} -1")),
            ImageLoad => one(format!(
                "{n} v[4:7], [v1, v2, v3], s[8:15] dmask:0xf dim:SQ_RSRC_IMG_2D_ARRAY"
            )),
            ImageStore => one(format!(
                "{n} v[4:5], [v1, v2], s[8:15] dmask:0x3 dim:SQ_RSRC_IMG_2D"
            )),
            ImageSampleLz => one(format!(
                "{n} v[4:7], [v1, v2, v3], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D_ARRAY"
            )),
            _ if SOP1.iter().any(|t| t.1 == op) => one(format!("{n} s5, s7")),
            _ if SOP2.iter().any(|t| t.1 == op) => one(format!("{n} s5, s7, 0x12345")),
            _ if SOPK.iter().any(|t| t.1 == op) => one(format!("{n} s5, 0x1234")),
            _ if SOPC.iter().any(|t| t.1 == op) => one(format!("{n} s5, 17")),
            _ if SOPP.iter().any(|t| t.1 == op) => one(sopp(op)),
            _ if SMEM.iter().any(|t| t.1 == op) => {
                one(format!("{n} {}, s[2:3], 0x10", smem_dst(op)))
            }
            _ if VBUFFER.iter().any(|t| t.1 == op) => one(format!(
                "{n} {}, v7, s[8:11], s3 offen offset:12",
                vdata(op)
            )),
            _ if n.starts_with("ds_load") => one(format!("{n} {}, v7 offset:16", vdata(op))),
            _ if n.starts_with("ds_store") => one(format!("{n} v7, {} offset:16", vdata(op))),
            _ => valu(op),
        }
    }

    fn samples() -> Vec<(Op, String)> {
        [
            SOP1, SOP2, SOPK, SOPC, SOPP, SMEM, VOP1, VOP2, VOP3, VOP3SD, VOPC, VBUFFER, DS,
            VIMAGE, VSAMPLE,
        ]
        .iter()
        .flat_map(|t| t.iter())
        .flat_map(|&(_, op)| sample(op).into_iter().map(move |s| (op, s)))
        .collect()
    }

    fn decode_all(words: &[u32]) -> Vec<Inst> {
        let mut out = Vec::new();
        let mut pc = 0;
        while pc < words.len() {
            let i = decode(words, pc).unwrap_or_else(|e| panic!("instruction {}: {e}", out.len()));
            pc += usize::from(i.words);
            out.push(i);
        }
        out
    }

    #[test]
    fn every_known_opcode_decodes_as_llvm_assembles_it() {
        let samples = samples();
        let lines: Vec<String> = samples.iter().map(|s| s.1.clone()).collect();
        let words = assemble(&lines);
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
                && (i.neg, i.abs, i.words) == (1, 2, 3)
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
        ("v_fmac_f32_e32 v5, s7, v9", |i| {
            i.src == [Src::Sgpr(7), Src::Vgpr(9), Src::Vgpr(5)]
        }),
        ("v_cmp_eq_u32_e32 vcc_lo, v5, v7", |i| {
            i.sdst == Dst::Sgpr(VCC_LO)
        }),
        ("v_readfirstlane_b32 s5, v7", |i| i.dst == Dst::Sgpr(5)),
        ("s_branch 0xfffd", |i| i.imm == 0xfffd),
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
                        offset: 44,
                        offen: true,
                        idxen: true,
                    }
            },
        ),
        ("ds_store_b64 v7, v[8:9] offset:516", |i| {
            (i.mem.base, i.mem.data, i.mem.offset) == (7, 8, 516)
        }),
        ("ds_load_b128 v[12:15], v7 offset:65535", |i| {
            i.dst == Dst::Vgpr(12) && (i.mem.base, i.mem.offset) == (7, 65535)
        }),
        (
            "image_load v[4:5], [v1, v2, v3], s[8:15] dmask:0x9 dim:SQ_RSRC_IMG_2D_ARRAY",
            |i| {
                let m = i.img;
                (m.rsrc, m.addr, m.data, m.dmask, m.array) == (8, [1, 2, 3], 4, 9, true)
            },
        ),
        (
            "image_sample_lz v5, [v1, v2], s[12:19], s[20:23] dmask:0x2 dim:SQ_RSRC_IMG_2D",
            |i| {
                let m = i.img;
                (
                    m.rsrc,
                    m.samp,
                    m.addr[..2] == [1, 2],
                    m.data,
                    m.dmask,
                    m.array,
                ) == (12, 20, true, 5, 2, false)
            },
        ),
    ];

    #[test]
    fn operand_fields_decode_as_llvm_assembles_them() {
        let lines: Vec<String> = FIELDS.iter().map(|c| c.0.to_string()).collect();
        let words = assemble(&lines);
        for (&(line, check), i) in FIELDS.iter().zip(decode_all(&words)) {
            assert!(check(&i), "{line} decoded as {i:?}");
        }
    }

    #[test]
    fn unmodelled_image_modes_are_refused() {
        let lines: Vec<String> = [
            "image_load v[4:5], [v1, v2], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D tfe",
            "image_load v4, [v1, v2], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D d16",
            "image_load v4, [v1], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D a16",
            "image_load v4, [v1, v2, v3], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_3D",
            "image_sample_lz v[4:5], [v1, v2], s[8:15], s[16:19] dmask:0x1 dim:SQ_RSRC_IMG_2D tfe",
        ]
        .map(String::from)
        .to_vec();
        let words = assemble(&lines);
        for (k, line) in lines.iter().enumerate() {
            let e = decode(&words, 3 * k);
            assert!(matches!(e, Err(SimError::Unsupported(_))), "{line}: {e:?}");
        }
    }
}
