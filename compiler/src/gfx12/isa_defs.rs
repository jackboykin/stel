//! GFX12 ISA instructions: each one's opcode under the encoding it is emitted
//! in, its name, its operands' sizes and what it does to memory, and the table
//! of its encoding; and where VOP3 places a VOP1, VOP2 or VOPC opcode.
//!
//! Generated mechanically from AMD's machine-readable GPU ISA, release 2026-08-06
//! (`https://gpuopen.com/download/AMD_GPU_MR_ISA_XML_2026_08_06.zip`), `amdgpu_isa_rdna4.xml`, by `tools/extract-isa/extract.py`.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

/// What AMD's description says an instruction's operands are, in the encoding
/// it is listed under here. A size is in dwords of registers, and 0 where
/// there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The register it writes.
    pub out: u8,
    /// Each operand it reads that its encoding names, but a lane mask.
    pub ins: [u8; 4],
    /// The source fields of its encoding it uses, a lane mask one of them.
    pub srcs: u8,
    /// The register that holds what it moves to or from memory.
    pub data: u8,
    /// The bytes of memory it reads or writes in each lane.
    pub mem: u8,
    pub flags: u16,
}

/// It reads memory into a register.
pub const LOAD: u16 = 1 << 0;
/// It writes memory and no register.
pub const STORE: u16 = 1 << 1;
/// It reads memory and writes it in one step.
pub const ATOMIC: u16 = 1 << 2;
/// It is in the transcendental subgroup.
pub const TRANS: u16 = 1 << 3;
/// It writes EXEC beside its destination.
pub const EXEC: u16 = 1 << 4;
/// It reads a lane mask its encoding names.
pub const MASK: u16 = 1 << 5;
/// It multiplies matrices, whose registers AMD counts for a wave of 32 lanes.
pub const MATRIX: u16 = 1 << 6;
pub const BRANCH: u16 = 1 << 7;
pub const CONDITIONAL: u16 = 1 << 8;
pub const TERMINATOR: u16 = 1 << 9;

macro_rules! isa {
    ($($enc:ident { $(
        $code:ident = $value:literal, $op:ident, $name:literal,
        $out:literal [$($in:literal)*] $srcs:literal $data:literal $mem:literal $flags:expr;
    )* })*) => {
        $($(pub const $code: u32 = $value;)*)*

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Op { $($($op,)*)* }

        const SHAPES: &[Shape] = &[$($(Shape {
            out: $out, ins: [$($in),*], srcs: $srcs, data: $data, mem: $mem, flags: $flags,
        },)*)*];

        impl Op {
            pub fn name(self) -> &'static str {
                match self { $($(Op::$op => $name,)*)* }
            }

            #[inline]
            pub fn shape(self) -> Shape {
                SHAPES[self as usize]
            }
        }

        $(pub const $enc: &[(u32, Op)] = &[$(($code, Op::$op),)*];)*
    };
}
isa! {
SOP1 {
    OP_S_MOV_B32 = 0x000, SMovB32, "s_mov_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_S_MOV_B64 = 0x001, SMovB64, "s_mov_b64", 2 [2 0 0 0] 1 0 0 0;
    OP_S_NOT_B32 = 0x01e, SNotB32, "s_not_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_S_NOT_B64 = 0x01f, SNotB64, "s_not_b64", 2 [2 0 0 0] 1 0 0 0;
    OP_S_ABS_I32 = 0x015, SAbsI32, "s_abs_i32", 1 [1 0 0 0] 1 0 0 0;
    OP_S_AND_SAVEEXEC_B32 = 0x020, SAndSaveexecB32, "s_and_saveexec_b32", 1 [1 0 0 0] 1 0 0 EXEC;
    OP_S_WQM_B32 = 0x01c, SWqmB32, "s_wqm_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_S_OR_SAVEEXEC_B32 = 0x022, SOrSaveexecB32, "s_or_saveexec_b32", 1 [1 0 0 0] 1 0 0 EXEC;
    OP_S_XOR_SAVEEXEC_B32 = 0x024, SXorSaveexecB32, "s_xor_saveexec_b32", 1 [1 0 0 0] 1 0 0 EXEC;
    OP_S_AND_NOT1_SAVEEXEC_B32 = 0x030, SAndNot1SaveexecB32, "s_and_not1_saveexec_b32", 1 [1 0 0 0] 1 0 0 EXEC;
    OP_S_AND_NOT1_WREXEC_B32 = 0x036, SAndNot1WrexecB32, "s_and_not1_wrexec_b32", 1 [1 0 0 0] 1 0 0 EXEC;
    OP_S_BARRIER_SIGNAL = 0x04e, SBarrierSignal, "s_barrier_signal", 0 [1 0 0 0] 1 0 0 0;
    OP_S_GETPC_B64 = 0x047, SGetpcB64, "s_getpc_b64", 2 [0 0 0 0] 0 0 0 0;
    OP_S_SETPC_B64 = 0x048, SSetpcB64, "s_setpc_b64", 0 [2 0 0 0] 1 0 0 BRANCH;
    OP_S_CTZ_I32_B32 = 0x008, SCtzI32B32, "s_ctz_i32_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_S_CLZ_I32_U32 = 0x00a, SClzI32U32, "s_clz_i32_u32", 1 [1 0 0 0] 1 0 0 0;
    OP_S_BCNT1_I32_B32 = 0x018, SBcnt1I32B32, "s_bcnt1_i32_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_S_BREV_B32 = 0x004, SBrevB32, "s_brev_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_S_SEXT_I32_I16 = 0x00f, SSextI32I16, "s_sext_i32_i16", 1 [1 0 0 0] 1 0 0 0;
    OP_S_WQM_B64 = 0x01d, SWqmB64, "s_wqm_b64", 2 [2 0 0 0] 1 0 0 0;
    OP_S_AND_SAVEEXEC_B64 = 0x021, SAndSaveexecB64, "s_and_saveexec_b64", 2 [2 0 0 0] 1 0 0 EXEC;
    OP_S_OR_SAVEEXEC_B64 = 0x023, SOrSaveexecB64, "s_or_saveexec_b64", 2 [2 0 0 0] 1 0 0 EXEC;
    OP_S_XOR_SAVEEXEC_B64 = 0x025, SXorSaveexecB64, "s_xor_saveexec_b64", 2 [2 0 0 0] 1 0 0 EXEC;
    OP_S_AND_NOT1_SAVEEXEC_B64 = 0x031, SAndNot1SaveexecB64, "s_and_not1_saveexec_b64", 2 [2 0 0 0] 1 0 0 EXEC;
    OP_S_AND_NOT1_WREXEC_B64 = 0x037, SAndNot1WrexecB64, "s_and_not1_wrexec_b64", 2 [2 0 0 0] 1 0 0 EXEC;
    OP_S_CTZ_I32_B64 = 0x009, SCtzI32B64, "s_ctz_i32_b64", 1 [2 0 0 0] 1 0 0 0;
    OP_S_CLZ_I32_U64 = 0x00b, SClzI32U64, "s_clz_i32_u64", 1 [2 0 0 0] 1 0 0 0;
    OP_S_BCNT1_I32_B64 = 0x019, SBcnt1I32B64, "s_bcnt1_i32_b64", 1 [2 0 0 0] 1 0 0 0;
}
SOP2 {
    OP_S_ADD_CO_U32 = 0x000, SAddCoU32, "s_add_co_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_SUB_CO_U32 = 0x001, SSubCoU32, "s_sub_co_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_ADD_CO_I32 = 0x002, SAddCoI32, "s_add_co_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_SUB_CO_I32 = 0x003, SSubCoI32, "s_sub_co_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_ADD_CO_CI_U32 = 0x004, SAddCoCiU32, "s_add_co_ci_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_SUB_CO_CI_U32 = 0x005, SSubCoCiU32, "s_sub_co_ci_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_MIN_I32 = 0x012, SMinI32, "s_min_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_MIN_U32 = 0x013, SMinU32, "s_min_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_MAX_I32 = 0x014, SMaxI32, "s_max_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_MAX_U32 = 0x015, SMaxU32, "s_max_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_CSELECT_B32 = 0x030, SCselectB32, "s_cselect_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_AND_B32 = 0x016, SAndB32, "s_and_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_OR_B32 = 0x018, SOrB32, "s_or_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_XOR_B32 = 0x01a, SXorB32, "s_xor_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_AND_NOT1_B32 = 0x022, SAndNot1B32, "s_and_not1_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_OR_NOT1_B32 = 0x024, SOrNot1B32, "s_or_not1_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_LSHL_B32 = 0x008, SLshlB32, "s_lshl_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_LSHR_B32 = 0x00a, SLshrB32, "s_lshr_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_ASHR_I32 = 0x00c, SAshrI32, "s_ashr_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_BFE_U32 = 0x026, SBfeU32, "s_bfe_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_BFE_I32 = 0x027, SBfeI32, "s_bfe_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_MUL_I32 = 0x02c, SMulI32, "s_mul_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_MUL_HI_U32 = 0x02d, SMulHiU32, "s_mul_hi_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_MUL_HI_I32 = 0x02e, SMulHiI32, "s_mul_hi_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_S_CSELECT_B64 = 0x031, SCselectB64, "s_cselect_b64", 2 [2 2 0 0] 2 0 0 0;
    OP_S_AND_B64 = 0x017, SAndB64, "s_and_b64", 2 [2 2 0 0] 2 0 0 0;
    OP_S_OR_B64 = 0x019, SOrB64, "s_or_b64", 2 [2 2 0 0] 2 0 0 0;
    OP_S_XOR_B64 = 0x01b, SXorB64, "s_xor_b64", 2 [2 2 0 0] 2 0 0 0;
    OP_S_AND_NOT1_B64 = 0x023, SAndNot1B64, "s_and_not1_b64", 2 [2 2 0 0] 2 0 0 0;
    OP_S_OR_NOT1_B64 = 0x025, SOrNot1B64, "s_or_not1_b64", 2 [2 2 0 0] 2 0 0 0;
    OP_S_LSHL_B64 = 0x009, SLshlB64, "s_lshl_b64", 2 [2 1 0 0] 2 0 0 0;
    OP_S_LSHR_B64 = 0x00b, SLshrB64, "s_lshr_b64", 2 [2 1 0 0] 2 0 0 0;
    OP_S_BFM_B64 = 0x02b, SBfmB64, "s_bfm_b64", 2 [1 1 0 0] 2 0 0 0;
}
SOPK {
    OP_S_MOVK_I32 = 0x000, SMovkI32, "s_movk_i32", 1 [1 0 0 0] 0 0 0 0;
    OP_S_ADDK_CO_I32 = 0x00f, SAddkCoI32, "s_addk_co_i32", 1 [1 0 0 0] 0 0 0 0;
    OP_S_MULK_I32 = 0x010, SMulkI32, "s_mulk_i32", 1 [1 0 0 0] 0 0 0 0;
    OP_S_GETREG_B32 = 0x011, SGetregB32, "s_getreg_b32", 1 [1 0 0 0] 0 0 0 0;
}
SOPC {
    OP_S_CMP_EQ_I32 = 0x000, SCmpEqI32, "s_cmp_eq_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_LG_I32 = 0x001, SCmpLgI32, "s_cmp_lg_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_GT_I32 = 0x002, SCmpGtI32, "s_cmp_gt_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_GE_I32 = 0x003, SCmpGeI32, "s_cmp_ge_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_LT_I32 = 0x004, SCmpLtI32, "s_cmp_lt_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_LE_I32 = 0x005, SCmpLeI32, "s_cmp_le_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_EQ_U32 = 0x006, SCmpEqU32, "s_cmp_eq_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_LG_U32 = 0x007, SCmpLgU32, "s_cmp_lg_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_GT_U32 = 0x008, SCmpGtU32, "s_cmp_gt_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_GE_U32 = 0x009, SCmpGeU32, "s_cmp_ge_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_LT_U32 = 0x00a, SCmpLtU32, "s_cmp_lt_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_LE_U32 = 0x00b, SCmpLeU32, "s_cmp_le_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_S_CMP_EQ_U64 = 0x010, SCmpEqU64, "s_cmp_eq_u64", 0 [2 2 0 0] 2 0 0 0;
    OP_S_CMP_LG_U64 = 0x011, SCmpLgU64, "s_cmp_lg_u64", 0 [2 2 0 0] 2 0 0 0;
}
SOPP {
    OP_S_NOP = 0x000, SNop, "s_nop", 0 [1 0 0 0] 0 0 0 0;
    OP_S_ENDPGM = 0x030, SEndpgm, "s_endpgm", 0 [0 0 0 0] 0 0 0 TERMINATOR;
    OP_S_CODE_END = 0x01f, SCodeEnd, "s_code_end", 0 [0 0 0 0] 0 0 0 BRANCH;
    OP_S_BRANCH = 0x020, SBranch, "s_branch", 0 [1 0 0 0] 0 0 0 BRANCH;
    OP_S_CBRANCH_SCC0 = 0x021, SCbranchScc0, "s_cbranch_scc0", 0 [1 0 0 0] 0 0 0 BRANCH | CONDITIONAL;
    OP_S_CBRANCH_SCC1 = 0x022, SCbranchScc1, "s_cbranch_scc1", 0 [1 0 0 0] 0 0 0 BRANCH | CONDITIONAL;
    OP_S_CBRANCH_VCCZ = 0x023, SCbranchVccz, "s_cbranch_vccz", 0 [1 0 0 0] 0 0 0 BRANCH | CONDITIONAL;
    OP_S_CBRANCH_VCCNZ = 0x024, SCbranchVccnz, "s_cbranch_vccnz", 0 [1 0 0 0] 0 0 0 BRANCH | CONDITIONAL;
    OP_S_CBRANCH_EXECZ = 0x025, SCbranchExecz, "s_cbranch_execz", 0 [1 0 0 0] 0 0 0 BRANCH | CONDITIONAL;
    OP_S_CBRANCH_EXECNZ = 0x026, SCbranchExecnz, "s_cbranch_execnz", 0 [1 0 0 0] 0 0 0 BRANCH | CONDITIONAL;
    OP_S_WAIT_LOADCNT = 0x040, SWaitLoadcnt, "s_wait_loadcnt", 0 [1 0 0 0] 0 0 0 0;
    OP_S_WAIT_STORECNT = 0x041, SWaitStorecnt, "s_wait_storecnt", 0 [1 0 0 0] 0 0 0 0;
    OP_S_WAIT_SAMPLECNT = 0x042, SWaitSamplecnt, "s_wait_samplecnt", 0 [1 0 0 0] 0 0 0 0;
    OP_S_WAIT_BVHCNT = 0x043, SWaitBvhcnt, "s_wait_bvhcnt", 0 [1 0 0 0] 0 0 0 0;
    OP_S_WAIT_EXPCNT = 0x044, SWaitExpcnt, "s_wait_expcnt", 0 [1 0 0 0] 0 0 0 0;
    OP_S_WAIT_DSCNT = 0x046, SWaitDscnt, "s_wait_dscnt", 0 [1 0 0 0] 0 0 0 0;
    OP_S_WAIT_KMCNT = 0x047, SWaitKmcnt, "s_wait_kmcnt", 0 [1 0 0 0] 0 0 0 0;
    OP_S_WAIT_LOADCNT_DSCNT = 0x048, SWaitLoadcntDscnt, "s_wait_loadcnt_dscnt", 0 [1 0 0 0] 0 0 0 0;
    OP_S_WAIT_STORECNT_DSCNT = 0x049, SWaitStorecntDscnt, "s_wait_storecnt_dscnt", 0 [1 0 0 0] 0 0 0 0;
    OP_S_WAIT_IDLE = 0x00a, SWaitIdle, "s_wait_idle", 0 [0 0 0 0] 0 0 0 0;
    OP_S_WAIT_ALU = 0x008, SWaitAlu, "s_wait_alu", 0 [1 0 0 0] 0 0 0 0;
    OP_S_BARRIER_WAIT = 0x014, SBarrierWait, "s_barrier_wait", 0 [1 0 0 0] 0 0 0 0;
    OP_S_SENDMSG = 0x036, SSendmsg, "s_sendmsg", 0 [1 0 0 0] 0 0 0 0;
    OP_S_CLAUSE = 0x005, SClause, "s_clause", 0 [1 0 0 0] 0 0 0 0;
    OP_S_DELAY_ALU = 0x007, SDelayAlu, "s_delay_alu", 0 [1 0 0 0] 0 0 0 0;
}
SMEM {
    OP_S_LOAD_B32 = 0x000, SLoadB32, "s_load_b32", 1 [2 1 0 0] 0 1 4 LOAD;
    OP_S_LOAD_B64 = 0x001, SLoadB64, "s_load_b64", 2 [2 1 0 0] 0 2 8 LOAD;
    OP_S_LOAD_B128 = 0x002, SLoadB128, "s_load_b128", 4 [2 1 0 0] 0 4 16 LOAD;
    OP_S_LOAD_B256 = 0x003, SLoadB256, "s_load_b256", 8 [2 1 0 0] 0 8 32 LOAD;
    OP_S_LOAD_B96 = 0x005, SLoadB96, "s_load_b96", 3 [2 1 0 0] 0 3 12 LOAD;
    OP_S_LOAD_B512 = 0x004, SLoadB512, "s_load_b512", 16 [2 1 0 0] 0 16 64 LOAD;
    OP_S_LOAD_U8 = 0x009, SLoadU8, "s_load_u8", 1 [2 1 0 0] 0 1 1 LOAD;
    OP_S_LOAD_U16 = 0x00b, SLoadU16, "s_load_u16", 1 [2 1 0 0] 0 1 2 LOAD;
    OP_S_BUFFER_LOAD_B32 = 0x010, SBufferLoadB32, "s_buffer_load_b32", 1 [4 1 0 0] 0 1 4 LOAD;
    OP_S_BUFFER_LOAD_B64 = 0x011, SBufferLoadB64, "s_buffer_load_b64", 2 [4 1 0 0] 0 2 8 LOAD;
    OP_S_BUFFER_LOAD_B128 = 0x012, SBufferLoadB128, "s_buffer_load_b128", 4 [4 1 0 0] 0 4 16 LOAD;
    OP_S_BUFFER_LOAD_B256 = 0x013, SBufferLoadB256, "s_buffer_load_b256", 8 [4 1 0 0] 0 8 32 LOAD;
    OP_S_BUFFER_LOAD_B96 = 0x015, SBufferLoadB96, "s_buffer_load_b96", 3 [4 1 0 0] 0 3 12 LOAD;
    OP_S_BUFFER_LOAD_B512 = 0x014, SBufferLoadB512, "s_buffer_load_b512", 16 [4 1 0 0] 0 16 64 LOAD;
    OP_S_BUFFER_LOAD_U8 = 0x019, SBufferLoadU8, "s_buffer_load_u8", 1 [4 1 0 0] 0 1 1 LOAD;
    OP_S_BUFFER_LOAD_U16 = 0x01b, SBufferLoadU16, "s_buffer_load_u16", 1 [4 1 0 0] 0 1 2 LOAD;
}
VOP1 {
    OP_V_NOP = 0x000, VNop, "v_nop", 0 [0 0 0 0] 0 0 0 0;
    OP_V_MOV_B32 = 0x001, VMovB32, "v_mov_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_BFREV_B32 = 0x038, VBfrevB32, "v_bfrev_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_SWAP_B32 = 0x065, VSwapB32, "v_swap_b32", 1 [0 0 0 0] 1 0 0 0;
    OP_V_READFIRSTLANE_B32 = 0x002, VReadfirstlaneB32, "v_readfirstlane_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F32_I32 = 0x005, VCvtF32I32, "v_cvt_f32_i32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F32_U32 = 0x006, VCvtF32U32, "v_cvt_f32_u32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_U32_F32 = 0x007, VCvtU32F32, "v_cvt_u32_f32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_I32_F32 = 0x008, VCvtI32F32, "v_cvt_i32_f32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F32_UBYTE0 = 0x011, VCvtF32Ubyte0, "v_cvt_f32_ubyte0", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F32_UBYTE1 = 0x012, VCvtF32Ubyte1, "v_cvt_f32_ubyte1", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F32_UBYTE2 = 0x013, VCvtF32Ubyte2, "v_cvt_f32_ubyte2", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F32_UBYTE3 = 0x014, VCvtF32Ubyte3, "v_cvt_f32_ubyte3", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F16_F32 = 0x00a, VCvtF16F32, "v_cvt_f16_f32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F32_F16 = 0x00b, VCvtF32F16, "v_cvt_f32_f16", 1 [1 0 0 0] 1 0 0 0;
    OP_V_TRUNC_F32 = 0x021, VTruncF32, "v_trunc_f32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CEIL_F32 = 0x022, VCeilF32, "v_ceil_f32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_RNDNE_F32 = 0x023, VRndneF32, "v_rndne_f32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_FLOOR_F32 = 0x024, VFloorF32, "v_floor_f32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_EXP_F32 = 0x025, VExpF32, "v_exp_f32", 1 [1 0 0 0] 1 0 0 TRANS;
    OP_V_LOG_F32 = 0x027, VLogF32, "v_log_f32", 1 [1 0 0 0] 1 0 0 TRANS;
    OP_V_RCP_F32 = 0x02a, VRcpF32, "v_rcp_f32", 1 [1 0 0 0] 1 0 0 TRANS;
    OP_V_RSQ_F32 = 0x02e, VRsqF32, "v_rsq_f32", 1 [1 0 0 0] 1 0 0 TRANS;
    OP_V_SQRT_F32 = 0x033, VSqrtF32, "v_sqrt_f32", 1 [1 0 0 0] 1 0 0 TRANS;
    OP_V_SIN_F32 = 0x035, VSinF32, "v_sin_f32", 1 [1 0 0 0] 1 0 0 TRANS;
    OP_V_COS_F32 = 0x036, VCosF32, "v_cos_f32", 1 [1 0 0 0] 1 0 0 TRANS;
    OP_V_NOT_B32 = 0x037, VNotB32, "v_not_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CLZ_I32_U32 = 0x039, VClzI32U32, "v_clz_i32_u32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CTZ_I32_B32 = 0x03a, VCtzI32B32, "v_ctz_i32_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_I32_F64 = 0x003, VCvtI32F64, "v_cvt_i32_f64", 1 [2 0 0 0] 1 0 0 0;
    OP_V_CVT_F64_I32 = 0x004, VCvtF64I32, "v_cvt_f64_i32", 2 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F32_F64 = 0x00f, VCvtF32F64, "v_cvt_f32_f64", 1 [2 0 0 0] 1 0 0 0;
    OP_V_CVT_F64_F32 = 0x010, VCvtF64F32, "v_cvt_f64_f32", 2 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_U32_F64 = 0x015, VCvtU32F64, "v_cvt_u32_f64", 1 [2 0 0 0] 1 0 0 0;
    OP_V_CVT_F64_U32 = 0x016, VCvtF64U32, "v_cvt_f64_u32", 2 [1 0 0 0] 1 0 0 0;
    OP_V_TRUNC_F64 = 0x017, VTruncF64, "v_trunc_f64", 2 [2 0 0 0] 1 0 0 0;
    OP_V_CEIL_F64 = 0x018, VCeilF64, "v_ceil_f64", 2 [2 0 0 0] 1 0 0 0;
    OP_V_RNDNE_F64 = 0x019, VRndneF64, "v_rndne_f64", 2 [2 0 0 0] 1 0 0 0;
    OP_V_FLOOR_F64 = 0x01a, VFloorF64, "v_floor_f64", 2 [2 0 0 0] 1 0 0 0;
    OP_V_FREXP_EXP_I32_F64 = 0x03c, VFrexpExpI32F64, "v_frexp_exp_i32_f64", 1 [2 0 0 0] 1 0 0 0;
    OP_V_FREXP_MANT_F64 = 0x03d, VFrexpMantF64, "v_frexp_mant_f64", 2 [2 0 0 0] 1 0 0 0;
    OP_V_FREXP_EXP_I32_F32 = 0x03f, VFrexpExpI32F32, "v_frexp_exp_i32_f32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_FREXP_MANT_F32 = 0x040, VFrexpMantF32, "v_frexp_mant_f32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F32_FP8 = 0x06c, VCvtF32Fp8, "v_cvt_f32_fp8", 1 [1 0 0 0] 1 0 0 0;
    OP_V_CVT_F32_BF8 = 0x06d, VCvtF32Bf8, "v_cvt_f32_bf8", 1 [1 0 0 0] 1 0 0 0;
}
VOP2 {
    OP_V_CNDMASK_B32 = 0x001, VCndmaskB32, "v_cndmask_b32", 1 [1 1 0 0] 3 0 0 MASK;
    OP_V_ADD_F32 = 0x003, VAddF32, "v_add_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_SUB_F32 = 0x004, VSubF32, "v_sub_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_SUBREV_F32 = 0x005, VSubrevF32, "v_subrev_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MUL_F32 = 0x008, VMulF32, "v_mul_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_FMAC_F32 = 0x02b, VFmacF32, "v_fmac_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MIN_NUM_F32 = 0x015, VMinNumF32, "v_min_num_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MAX_NUM_F32 = 0x016, VMaxNumF32, "v_max_num_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MIN_I32 = 0x011, VMinI32, "v_min_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MAX_I32 = 0x012, VMaxI32, "v_max_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MIN_U32 = 0x013, VMinU32, "v_min_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MAX_U32 = 0x014, VMaxU32, "v_max_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_LSHLREV_B32 = 0x018, VLshlrevB32, "v_lshlrev_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_LSHRREV_B32 = 0x019, VLshrrevB32, "v_lshrrev_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_ASHRREV_I32 = 0x01a, VAshrrevI32, "v_ashrrev_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_AND_B32 = 0x01b, VAndB32, "v_and_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_OR_B32 = 0x01c, VOrB32, "v_or_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_XOR_B32 = 0x01d, VXorB32, "v_xor_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_ADD_NC_U32 = 0x025, VAddNcU32, "v_add_nc_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_SUB_NC_U32 = 0x026, VSubNcU32, "v_sub_nc_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_SUBREV_NC_U32 = 0x027, VSubrevNcU32, "v_subrev_nc_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_ADD_CO_CI_U32 = 0x020, VAddCoCiU32, "v_add_co_ci_u32", 1 [1 1 0 0] 3 0 0 MASK;
    OP_V_MUL_U32_U24 = 0x00b, VMulU32U24, "v_mul_u32_u24", 1 [1 1 0 0] 2 0 0 0;
    OP_V_CVT_PK_RTZ_F16_F32 = 0x02f, VCvtPkRtzF16F32, "v_cvt_pk_rtz_f16_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_ADD_F64 = 0x002, VAddF64, "v_add_f64", 2 [2 2 0 0] 2 0 0 0;
    OP_V_MUL_F64 = 0x006, VMulF64, "v_mul_f64", 2 [2 2 0 0] 2 0 0 0;
    OP_V_MIN_NUM_F64 = 0x00d, VMinNumF64, "v_min_num_f64", 2 [2 2 0 0] 2 0 0 0;
    OP_V_MAX_NUM_F64 = 0x00e, VMaxNumF64, "v_max_num_f64", 2 [2 2 0 0] 2 0 0 0;
}
VOP3 {
    OP_V_FMA_F32 = 0x213, VFmaF32, "v_fma_f32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_BFE_U32 = 0x210, VBfeU32, "v_bfe_u32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_BFE_I32 = 0x211, VBfeI32, "v_bfe_i32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_BFI_B32 = 0x212, VBfiB32, "v_bfi_b32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_MUL_LO_U32 = 0x32c, VMulLoU32, "v_mul_lo_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MUL_HI_U32 = 0x32d, VMulHiU32, "v_mul_hi_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MUL_HI_I32 = 0x32e, VMulHiI32, "v_mul_hi_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_LSHL_ADD_U32 = 0x246, VLshlAddU32, "v_lshl_add_u32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_ADD3_U32 = 0x255, VAdd3U32, "v_add3_u32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_LSHL_OR_B32 = 0x256, VLshlOrB32, "v_lshl_or_b32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_AND_OR_B32 = 0x257, VAndOrB32, "v_and_or_b32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_OR3_B32 = 0x258, VOr3B32, "v_or3_b32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_ADD_LSHL_U32 = 0x247, VAddLshlU32, "v_add_lshl_u32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_MAD_U32_U24 = 0x20b, VMadU32U24, "v_mad_u32_u24", 1 [1 1 1 0] 3 0 0 0;
    OP_V_BCNT_U32_B32 = 0x31e, VBcntU32B32, "v_bcnt_u32_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MBCNT_LO_U32_B32 = 0x31f, VMbcntLoU32B32, "v_mbcnt_lo_u32_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_MBCNT_HI_U32_B32 = 0x320, VMbcntHiU32B32, "v_mbcnt_hi_u32_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_CVT_PK_NORM_U16_F32 = 0x322, VCvtPkNormU16F32, "v_cvt_pk_norm_u16_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_CVT_PK_NORM_I16_F32 = 0x321, VCvtPkNormI16F32, "v_cvt_pk_norm_i16_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_CVT_PK_U16_U32 = 0x323, VCvtPkU16U32, "v_cvt_pk_u16_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_CVT_PK_I16_I32 = 0x324, VCvtPkI16I32, "v_cvt_pk_i16_i32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_READLANE_B32 = 0x360, VReadlaneB32, "v_readlane_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_WRITELANE_B32 = 0x361, VWritelaneB32, "v_writelane_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_FMA_F64 = 0x214, VFmaF64, "v_fma_f64", 2 [2 2 2 0] 3 0 0 0;
    OP_V_LDEXP_F32 = 0x31c, VLdexpF32, "v_ldexp_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_LDEXP_F64 = 0x32b, VLdexpF64, "v_ldexp_f64", 2 [2 1 0 0] 2 0 0 0;
    OP_V_CVT_PK_FP8_F32 = 0x369, VCvtPkFp8F32, "v_cvt_pk_fp8_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_CVT_PK_BF8_F32 = 0x36a, VCvtPkBf8F32, "v_cvt_pk_bf8_f32", 1 [1 1 0 0] 2 0 0 0;
}
VOP3_SDST {
    OP_V_ADD_CO_U32 = 0x300, VAddCoU32, "v_add_co_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_SUB_CO_U32 = 0x301, VSubCoU32, "v_sub_co_u32", 1 [1 1 0 0] 2 0 0 0;
}
VOP3P {
    OP_V_WMMA_F32_16X16X16_F16 = 0x040, VWmmaF3216x16x16F16, "v_wmma_f32_16x16x16_f16", 8 [4 4 8 0] 3 0 0 MATRIX;
    OP_V_WMMA_I32_16X16X16_IU8 = 0x044, VWmmaI3216x16x16Iu8, "v_wmma_i32_16x16x16_iu8", 8 [2 2 8 0] 3 0 0 MATRIX;
    OP_V_WMMA_F32_16X16X16_FP8_FP8 = 0x046, VWmmaF3216x16x16Fp8Fp8, "v_wmma_f32_16x16x16_fp8_fp8", 8 [2 2 8 0] 3 0 0 MATRIX;
    OP_V_WMMA_F32_16X16X16_FP8_BF8 = 0x047, VWmmaF3216x16x16Fp8Bf8, "v_wmma_f32_16x16x16_fp8_bf8", 8 [2 2 8 0] 3 0 0 MATRIX;
    OP_V_WMMA_F32_16X16X16_BF8_FP8 = 0x048, VWmmaF3216x16x16Bf8Fp8, "v_wmma_f32_16x16x16_bf8_fp8", 8 [2 2 8 0] 3 0 0 MATRIX;
    OP_V_WMMA_F32_16X16X16_BF8_BF8 = 0x049, VWmmaF3216x16x16Bf8Bf8, "v_wmma_f32_16x16x16_bf8_bf8", 8 [2 2 8 0] 3 0 0 MATRIX;
    OP_V_DOT4_I32_IU8 = 0x016, VDot4I32Iu8, "v_dot4_i32_iu8", 1 [1 1 1 0] 3 0 0 0;
    OP_V_DOT4_U32_U8 = 0x017, VDot4U32U8, "v_dot4_u32_u8", 1 [1 1 1 0] 3 0 0 0;
    OP_V_FMA_MIX_F32 = 0x020, VFmaMixF32, "v_fma_mix_f32", 1 [1 1 1 0] 3 0 0 0;
}
VOPDXY {
    OP_V_DUAL_FMAC_F32 = 0x000, VDualFmacF32, "v_dual_fmac_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_DUAL_MUL_F32 = 0x003, VDualMulF32, "v_dual_mul_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_DUAL_ADD_F32 = 0x004, VDualAddF32, "v_dual_add_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_DUAL_SUB_F32 = 0x005, VDualSubF32, "v_dual_sub_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_DUAL_SUBREV_F32 = 0x006, VDualSubrevF32, "v_dual_subrev_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_DUAL_MOV_B32 = 0x008, VDualMovB32, "v_dual_mov_b32", 1 [1 0 0 0] 1 0 0 0;
    OP_V_DUAL_MAX_NUM_F32 = 0x00a, VDualMaxNumF32, "v_dual_max_num_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_DUAL_MIN_NUM_F32 = 0x00b, VDualMinNumF32, "v_dual_min_num_f32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_DUAL_ADD_NC_U32 = 0x010, VDualAddNcU32, "v_dual_add_nc_u32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_DUAL_LSHLREV_B32 = 0x011, VDualLshlrevB32, "v_dual_lshlrev_b32", 1 [1 1 0 0] 2 0 0 0;
    OP_V_DUAL_AND_B32 = 0x012, VDualAndB32, "v_dual_and_b32", 1 [1 1 0 0] 2 0 0 0;
}
VOPC {
    OP_V_CMP_EQ_I32 = 0x042, VCmpEqI32, "v_cmp_eq_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_NE_I32 = 0x045, VCmpNeI32, "v_cmp_ne_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_LT_I32 = 0x041, VCmpLtI32, "v_cmp_lt_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_LE_I32 = 0x043, VCmpLeI32, "v_cmp_le_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_GT_I32 = 0x044, VCmpGtI32, "v_cmp_gt_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_GE_I32 = 0x046, VCmpGeI32, "v_cmp_ge_i32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_EQ_U32 = 0x04a, VCmpEqU32, "v_cmp_eq_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_NE_U32 = 0x04d, VCmpNeU32, "v_cmp_ne_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_LT_U32 = 0x049, VCmpLtU32, "v_cmp_lt_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_LE_U32 = 0x04b, VCmpLeU32, "v_cmp_le_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_GT_U32 = 0x04c, VCmpGtU32, "v_cmp_gt_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_GE_U32 = 0x04e, VCmpGeU32, "v_cmp_ge_u32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_EQ_F32 = 0x012, VCmpEqF32, "v_cmp_eq_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_LG_F32 = 0x015, VCmpLgF32, "v_cmp_lg_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_LT_F32 = 0x011, VCmpLtF32, "v_cmp_lt_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_LE_F32 = 0x013, VCmpLeF32, "v_cmp_le_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_GT_F32 = 0x014, VCmpGtF32, "v_cmp_gt_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_GE_F32 = 0x016, VCmpGeF32, "v_cmp_ge_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_NEQ_F32 = 0x01d, VCmpNeqF32, "v_cmp_neq_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_O_F32 = 0x017, VCmpOF32, "v_cmp_o_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_U_F32 = 0x018, VCmpUF32, "v_cmp_u_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_NGE_F32 = 0x019, VCmpNgeF32, "v_cmp_nge_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_NLG_F32 = 0x01a, VCmpNlgF32, "v_cmp_nlg_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_NGT_F32 = 0x01b, VCmpNgtF32, "v_cmp_ngt_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_NLE_F32 = 0x01c, VCmpNleF32, "v_cmp_nle_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_NLT_F32 = 0x01e, VCmpNltF32, "v_cmp_nlt_f32", 0 [1 1 0 0] 2 0 0 0;
    OP_V_CMP_EQ_F64 = 0x022, VCmpEqF64, "v_cmp_eq_f64", 0 [2 2 0 0] 2 0 0 0;
    OP_V_CMP_LG_F64 = 0x025, VCmpLgF64, "v_cmp_lg_f64", 0 [2 2 0 0] 2 0 0 0;
    OP_V_CMP_LT_F64 = 0x021, VCmpLtF64, "v_cmp_lt_f64", 0 [2 2 0 0] 2 0 0 0;
    OP_V_CMP_LE_F64 = 0x023, VCmpLeF64, "v_cmp_le_f64", 0 [2 2 0 0] 2 0 0 0;
    OP_V_CMP_GT_F64 = 0x024, VCmpGtF64, "v_cmp_gt_f64", 0 [2 2 0 0] 2 0 0 0;
    OP_V_CMP_GE_F64 = 0x026, VCmpGeF64, "v_cmp_ge_f64", 0 [2 2 0 0] 2 0 0 0;
    OP_V_CMP_NEQ_F64 = 0x02d, VCmpNeqF64, "v_cmp_neq_f64", 0 [2 2 0 0] 2 0 0 0;
}
VBUFFER {
    OP_BUFFER_LOAD_B32 = 0x014, BufferLoadB32, "buffer_load_b32", 1 [2 4 1 0] 0 1 4 LOAD;
    OP_BUFFER_LOAD_B64 = 0x015, BufferLoadB64, "buffer_load_b64", 2 [2 4 1 0] 0 2 8 LOAD;
    OP_BUFFER_LOAD_B96 = 0x016, BufferLoadB96, "buffer_load_b96", 3 [2 4 1 0] 0 3 12 LOAD;
    OP_BUFFER_LOAD_B128 = 0x017, BufferLoadB128, "buffer_load_b128", 4 [2 4 1 0] 0 4 16 LOAD;
    OP_BUFFER_STORE_B32 = 0x01a, BufferStoreB32, "buffer_store_b32", 0 [1 2 4 1] 0 1 4 STORE;
    OP_BUFFER_STORE_B64 = 0x01b, BufferStoreB64, "buffer_store_b64", 0 [2 2 4 1] 0 2 8 STORE;
    OP_BUFFER_STORE_B96 = 0x01c, BufferStoreB96, "buffer_store_b96", 0 [3 2 4 1] 0 3 12 STORE;
    OP_BUFFER_STORE_B128 = 0x01d, BufferStoreB128, "buffer_store_b128", 0 [4 2 4 1] 0 4 16 STORE;
    OP_BUFFER_LOAD_U8 = 0x010, BufferLoadU8, "buffer_load_u8", 1 [2 4 1 0] 0 1 1 LOAD;
    OP_BUFFER_STORE_B8 = 0x018, BufferStoreB8, "buffer_store_b8", 0 [1 2 4 1] 0 1 1 STORE;
    OP_BUFFER_LOAD_U16 = 0x012, BufferLoadU16, "buffer_load_u16", 1 [2 4 1 0] 0 1 2 LOAD;
    OP_BUFFER_STORE_B16 = 0x019, BufferStoreB16, "buffer_store_b16", 0 [1 2 4 1] 0 1 2 STORE;
    OP_BUFFER_LOAD_FORMAT_X = 0x000, BufferLoadFormatX, "buffer_load_format_x", 1 [2 4 1 0] 0 1 4 LOAD;
    OP_BUFFER_LOAD_FORMAT_XY = 0x001, BufferLoadFormatXy, "buffer_load_format_xy", 2 [2 4 1 0] 0 2 8 LOAD;
    OP_BUFFER_LOAD_FORMAT_XYZ = 0x002, BufferLoadFormatXyz, "buffer_load_format_xyz", 3 [2 4 1 0] 0 3 12 LOAD;
    OP_BUFFER_LOAD_FORMAT_XYZW = 0x003, BufferLoadFormatXyzw, "buffer_load_format_xyzw", 4 [2 4 1 0] 0 4 16 LOAD;
    OP_BUFFER_STORE_FORMAT_XYZW = 0x007, BufferStoreFormatXyzw, "buffer_store_format_xyzw", 0 [4 2 4 1] 0 4 16 STORE;
    OP_BUFFER_ATOMIC_SWAP_B32 = 0x033, BufferAtomicSwapB32, "buffer_atomic_swap_b32", 1 [2 4 1 0] 0 1 4 ATOMIC;
    OP_BUFFER_ATOMIC_CMPSWAP_B32 = 0x034, BufferAtomicCmpswapB32, "buffer_atomic_cmpswap_b32", 2 [2 4 1 0] 0 2 4 ATOMIC;
    OP_BUFFER_ATOMIC_ADD_U32 = 0x035, BufferAtomicAddU32, "buffer_atomic_add_u32", 1 [2 4 1 0] 0 1 4 ATOMIC;
    OP_BUFFER_ATOMIC_SUB_U32 = 0x036, BufferAtomicSubU32, "buffer_atomic_sub_u32", 1 [2 4 1 0] 0 1 4 ATOMIC;
    OP_BUFFER_ATOMIC_MIN_I32 = 0x038, BufferAtomicMinI32, "buffer_atomic_min_i32", 1 [2 4 1 0] 0 1 4 ATOMIC;
    OP_BUFFER_ATOMIC_MAX_I32 = 0x03a, BufferAtomicMaxI32, "buffer_atomic_max_i32", 1 [2 4 1 0] 0 1 4 ATOMIC;
    OP_BUFFER_ATOMIC_MIN_U32 = 0x039, BufferAtomicMinU32, "buffer_atomic_min_u32", 1 [2 4 1 0] 0 1 4 ATOMIC;
    OP_BUFFER_ATOMIC_MAX_U32 = 0x03b, BufferAtomicMaxU32, "buffer_atomic_max_u32", 1 [2 4 1 0] 0 1 4 ATOMIC;
    OP_BUFFER_ATOMIC_AND_B32 = 0x03c, BufferAtomicAndB32, "buffer_atomic_and_b32", 1 [2 4 1 0] 0 1 4 ATOMIC;
    OP_BUFFER_ATOMIC_OR_B32 = 0x03d, BufferAtomicOrB32, "buffer_atomic_or_b32", 1 [2 4 1 0] 0 1 4 ATOMIC;
    OP_BUFFER_ATOMIC_XOR_B32 = 0x03e, BufferAtomicXorB32, "buffer_atomic_xor_b32", 1 [2 4 1 0] 0 1 4 ATOMIC;
}
VGLOBAL {
    OP_GLOBAL_LOAD_B32 = 0x014, GlobalLoadB32, "global_load_b32", 1 [2 2 0 0] 0 1 4 LOAD;
    OP_GLOBAL_LOAD_B64 = 0x015, GlobalLoadB64, "global_load_b64", 2 [2 2 0 0] 0 2 8 LOAD;
    OP_GLOBAL_LOAD_B96 = 0x016, GlobalLoadB96, "global_load_b96", 3 [2 2 0 0] 0 3 12 LOAD;
    OP_GLOBAL_LOAD_B128 = 0x017, GlobalLoadB128, "global_load_b128", 4 [2 2 0 0] 0 4 16 LOAD;
    OP_GLOBAL_STORE_B32 = 0x01a, GlobalStoreB32, "global_store_b32", 0 [2 1 2 0] 1 1 4 STORE;
    OP_GLOBAL_STORE_B64 = 0x01b, GlobalStoreB64, "global_store_b64", 0 [2 2 2 0] 1 2 8 STORE;
    OP_GLOBAL_STORE_B96 = 0x01c, GlobalStoreB96, "global_store_b96", 0 [2 3 2 0] 1 3 12 STORE;
    OP_GLOBAL_STORE_B128 = 0x01d, GlobalStoreB128, "global_store_b128", 0 [2 4 2 0] 1 4 16 STORE;
    OP_GLOBAL_LOAD_U8 = 0x010, GlobalLoadU8, "global_load_u8", 1 [2 2 0 0] 0 1 1 LOAD;
    OP_GLOBAL_STORE_B8 = 0x018, GlobalStoreB8, "global_store_b8", 0 [2 1 2 0] 1 1 1 STORE;
    OP_GLOBAL_LOAD_U16 = 0x012, GlobalLoadU16, "global_load_u16", 1 [2 2 0 0] 0 1 2 LOAD;
    OP_GLOBAL_STORE_B16 = 0x019, GlobalStoreB16, "global_store_b16", 0 [2 1 2 0] 1 1 2 STORE;
    OP_GLOBAL_ATOMIC_SWAP_B32 = 0x033, GlobalAtomicSwapB32, "global_atomic_swap_b32", 1 [2 1 2 0] 1 1 4 ATOMIC;
    OP_GLOBAL_ATOMIC_CMPSWAP_B32 = 0x034, GlobalAtomicCmpswapB32, "global_atomic_cmpswap_b32", 1 [2 2 2 0] 1 2 4 ATOMIC;
    OP_GLOBAL_ATOMIC_ADD_U32 = 0x035, GlobalAtomicAddU32, "global_atomic_add_u32", 1 [2 1 2 0] 1 1 4 ATOMIC;
    OP_GLOBAL_ATOMIC_SUB_U32 = 0x036, GlobalAtomicSubU32, "global_atomic_sub_u32", 1 [2 1 2 0] 1 1 4 ATOMIC;
    OP_GLOBAL_ATOMIC_MIN_I32 = 0x038, GlobalAtomicMinI32, "global_atomic_min_i32", 1 [2 1 2 0] 1 1 4 ATOMIC;
    OP_GLOBAL_ATOMIC_MAX_I32 = 0x03a, GlobalAtomicMaxI32, "global_atomic_max_i32", 1 [2 1 2 0] 1 1 4 ATOMIC;
    OP_GLOBAL_ATOMIC_MIN_U32 = 0x039, GlobalAtomicMinU32, "global_atomic_min_u32", 1 [2 1 2 0] 1 1 4 ATOMIC;
    OP_GLOBAL_ATOMIC_MAX_U32 = 0x03b, GlobalAtomicMaxU32, "global_atomic_max_u32", 1 [2 1 2 0] 1 1 4 ATOMIC;
    OP_GLOBAL_ATOMIC_AND_B32 = 0x03c, GlobalAtomicAndB32, "global_atomic_and_b32", 1 [2 1 2 0] 1 1 4 ATOMIC;
    OP_GLOBAL_ATOMIC_OR_B32 = 0x03d, GlobalAtomicOrB32, "global_atomic_or_b32", 1 [2 1 2 0] 1 1 4 ATOMIC;
    OP_GLOBAL_ATOMIC_XOR_B32 = 0x03e, GlobalAtomicXorB32, "global_atomic_xor_b32", 1 [2 1 2 0] 1 1 4 ATOMIC;
    OP_GLOBAL_ATOMIC_ORDERED_ADD_B64 = 0x073, GlobalAtomicOrderedAddB64, "global_atomic_ordered_add_b64", 2 [2 2 2 0] 1 2 8 ATOMIC;
}
VSCRATCH {
    OP_SCRATCH_LOAD_B32 = 0x014, ScratchLoadB32, "scratch_load_b32", 1 [1 1 0 0] 0 1 4 LOAD;
    OP_SCRATCH_LOAD_B64 = 0x015, ScratchLoadB64, "scratch_load_b64", 2 [1 1 0 0] 0 2 8 LOAD;
    OP_SCRATCH_LOAD_B96 = 0x016, ScratchLoadB96, "scratch_load_b96", 3 [1 1 0 0] 0 3 12 LOAD;
    OP_SCRATCH_LOAD_B128 = 0x017, ScratchLoadB128, "scratch_load_b128", 4 [1 1 0 0] 0 4 16 LOAD;
    OP_SCRATCH_STORE_B32 = 0x01a, ScratchStoreB32, "scratch_store_b32", 0 [1 1 1 0] 1 1 4 STORE;
    OP_SCRATCH_STORE_B64 = 0x01b, ScratchStoreB64, "scratch_store_b64", 0 [1 2 1 0] 1 2 8 STORE;
    OP_SCRATCH_STORE_B96 = 0x01c, ScratchStoreB96, "scratch_store_b96", 0 [1 3 1 0] 1 3 12 STORE;
    OP_SCRATCH_STORE_B128 = 0x01d, ScratchStoreB128, "scratch_store_b128", 0 [1 4 1 0] 1 4 16 STORE;
    OP_SCRATCH_LOAD_U8 = 0x010, ScratchLoadU8, "scratch_load_u8", 1 [1 1 0 0] 0 1 1 LOAD;
    OP_SCRATCH_STORE_B8 = 0x018, ScratchStoreB8, "scratch_store_b8", 0 [1 1 1 0] 1 1 1 STORE;
    OP_SCRATCH_LOAD_U16 = 0x012, ScratchLoadU16, "scratch_load_u16", 1 [1 1 0 0] 0 1 2 LOAD;
    OP_SCRATCH_STORE_B16 = 0x019, ScratchStoreB16, "scratch_store_b16", 0 [1 1 1 0] 1 1 2 STORE;
}
VDS {
    OP_DS_LOAD_B32 = 0x036, DsLoadB32, "ds_load_b32", 1 [1 0 0 0] 0 1 4 LOAD;
    OP_DS_LOAD_B64 = 0x076, DsLoadB64, "ds_load_b64", 2 [1 0 0 0] 0 2 8 LOAD;
    OP_DS_LOAD_B128 = 0x0ff, DsLoadB128, "ds_load_b128", 4 [1 0 0 0] 0 4 16 LOAD;
    OP_DS_STORE_B32 = 0x00d, DsStoreB32, "ds_store_b32", 0 [1 1 0 0] 0 1 4 STORE;
    OP_DS_STORE_B64 = 0x04d, DsStoreB64, "ds_store_b64", 0 [1 2 0 0] 0 2 8 STORE;
    OP_DS_STORE_B128 = 0x0df, DsStoreB128, "ds_store_b128", 0 [1 4 0 0] 0 4 16 STORE;
    OP_DS_LOAD_B96 = 0x0fe, DsLoadB96, "ds_load_b96", 3 [1 0 0 0] 0 3 12 LOAD;
    OP_DS_STORE_B96 = 0x0de, DsStoreB96, "ds_store_b96", 0 [1 3 0 0] 0 3 12 STORE;
    OP_DS_LOAD_U8 = 0x03a, DsLoadU8, "ds_load_u8", 1 [1 0 0 0] 0 1 1 LOAD;
    OP_DS_LOAD_U16 = 0x03c, DsLoadU16, "ds_load_u16", 1 [1 0 0 0] 0 1 2 LOAD;
    OP_DS_STORE_B8 = 0x01e, DsStoreB8, "ds_store_b8", 0 [1 1 0 0] 0 1 1 STORE;
    OP_DS_STORE_B16 = 0x01f, DsStoreB16, "ds_store_b16", 0 [1 1 0 0] 0 1 2 STORE;
    OP_DS_ADD_RTN_U32 = 0x020, DsAddRtnU32, "ds_add_rtn_u32", 1 [1 1 0 0] 0 1 4 ATOMIC;
    OP_DS_SUB_RTN_U32 = 0x021, DsSubRtnU32, "ds_sub_rtn_u32", 1 [1 1 0 0] 0 1 4 ATOMIC;
    OP_DS_MIN_RTN_I32 = 0x025, DsMinRtnI32, "ds_min_rtn_i32", 1 [1 1 0 0] 0 1 4 ATOMIC;
    OP_DS_MAX_RTN_I32 = 0x026, DsMaxRtnI32, "ds_max_rtn_i32", 1 [1 1 0 0] 0 1 4 ATOMIC;
    OP_DS_MIN_RTN_U32 = 0x027, DsMinRtnU32, "ds_min_rtn_u32", 1 [1 1 0 0] 0 1 4 ATOMIC;
    OP_DS_MAX_RTN_U32 = 0x028, DsMaxRtnU32, "ds_max_rtn_u32", 1 [1 1 0 0] 0 1 4 ATOMIC;
    OP_DS_AND_RTN_B32 = 0x029, DsAndRtnB32, "ds_and_rtn_b32", 1 [1 1 0 0] 0 1 4 ATOMIC;
    OP_DS_OR_RTN_B32 = 0x02a, DsOrRtnB32, "ds_or_rtn_b32", 1 [1 1 0 0] 0 1 4 ATOMIC;
    OP_DS_XOR_RTN_B32 = 0x02b, DsXorRtnB32, "ds_xor_rtn_b32", 1 [1 1 0 0] 0 1 4 ATOMIC;
    OP_DS_STOREXCHG_RTN_B32 = 0x02d, DsStorexchgRtnB32, "ds_storexchg_rtn_b32", 1 [1 1 0 0] 0 1 4 ATOMIC;
    OP_DS_CMPSTORE_RTN_B32 = 0x030, DsCmpstoreRtnB32, "ds_cmpstore_rtn_b32", 1 [1 1 1 0] 0 1 4 ATOMIC;
    OP_DS_BPERMUTE_B32 = 0x0b3, DsBpermuteB32, "ds_bpermute_b32", 1 [1 1 0 0] 0 1 0 LOAD;
}
VDSDIR {
    OP_DS_PARAM_LOAD = 0x000, DsParamLoad, "ds_param_load", 1 [1 0 0 0] 0 1 4 LOAD;
    OP_DS_DIRECT_LOAD = 0x001, DsDirectLoad, "ds_direct_load", 1 [0 0 0 0] 0 1 4 LOAD;
}
VINTERP {
    OP_V_INTERP_P10_F32 = 0x000, VInterpP10F32, "v_interp_p10_f32", 1 [1 1 1 0] 3 0 0 0;
    OP_V_INTERP_P2_F32 = 0x001, VInterpP2F32, "v_interp_p2_f32", 1 [1 1 1 0] 3 0 0 0;
}
VEXPORT {
    OP_EXPORT = 0x000, Export, "export", 0 [1 1 1 1] 4 0 0 0;
}
VIMAGE {
    OP_IMAGE_LOAD = 0x000, ImageLoad, "image_load", 4 [4 8 0 0] 0 4 0 LOAD;
    OP_IMAGE_STORE = 0x006, ImageStore, "image_store", 0 [4 4 8 0] 0 4 0 STORE;
    OP_IMAGE_LOAD_MIP = 0x001, ImageLoadMip, "image_load_mip", 4 [4 8 0 0] 0 4 0 LOAD;
    OP_IMAGE_GET_RESINFO = 0x017, ImageGetResinfo, "image_get_resinfo", 4 [1 8 0 0] 0 4 0 LOAD;
    OP_IMAGE_ATOMIC_SWAP = 0x00a, ImageAtomicSwap, "image_atomic_swap", 4 [4 8 0 0] 0 4 4 ATOMIC;
    OP_IMAGE_ATOMIC_CMPSWAP = 0x00b, ImageAtomicCmpswap, "image_atomic_cmpswap", 1 [4 8 0 0] 0 1 4 ATOMIC;
    OP_IMAGE_ATOMIC_ADD_UINT = 0x00c, ImageAtomicAddUint, "image_atomic_add_uint", 4 [4 8 0 0] 0 4 4 ATOMIC;
    OP_IMAGE_ATOMIC_SUB_UINT = 0x00d, ImageAtomicSubUint, "image_atomic_sub_uint", 4 [4 8 0 0] 0 4 4 ATOMIC;
    OP_IMAGE_ATOMIC_MIN_INT = 0x00e, ImageAtomicMinInt, "image_atomic_min_int", 4 [4 8 0 0] 0 4 4 ATOMIC;
    OP_IMAGE_ATOMIC_MAX_INT = 0x010, ImageAtomicMaxInt, "image_atomic_max_int", 4 [4 8 0 0] 0 4 4 ATOMIC;
    OP_IMAGE_ATOMIC_MIN_UINT = 0x00f, ImageAtomicMinUint, "image_atomic_min_uint", 4 [4 8 0 0] 0 4 4 ATOMIC;
    OP_IMAGE_ATOMIC_MAX_UINT = 0x011, ImageAtomicMaxUint, "image_atomic_max_uint", 4 [4 8 0 0] 0 4 4 ATOMIC;
    OP_IMAGE_ATOMIC_AND = 0x012, ImageAtomicAnd, "image_atomic_and", 4 [4 8 0 0] 0 4 4 ATOMIC;
    OP_IMAGE_ATOMIC_OR = 0x013, ImageAtomicOr, "image_atomic_or", 4 [4 8 0 0] 0 4 4 ATOMIC;
    OP_IMAGE_ATOMIC_XOR = 0x014, ImageAtomicXor, "image_atomic_xor", 4 [4 8 0 0] 0 4 4 ATOMIC;
}
VSAMPLE {
    OP_IMAGE_SAMPLE = 0x01b, ImageSample, "image_sample", 4 [3 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_L = 0x01d, ImageSampleL, "image_sample_l", 4 [4 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_LZ = 0x01f, ImageSampleLz, "image_sample_lz", 4 [3 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_D = 0x01c, ImageSampleD, "image_sample_d", 4 [9 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_B = 0x01e, ImageSampleB, "image_sample_b", 4 [4 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_GET_LOD = 0x038, ImageGetLod, "image_get_lod", 4 [3 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_GATHER4_LZ = 0x032, ImageGather4Lz, "image_gather4_lz", 4 [3 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_GATHER4_C_LZ = 0x034, ImageGather4CLz, "image_gather4_c_lz", 4 [4 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_GATHER4_LZ_O = 0x036, ImageGather4LzO, "image_gather4_lz_o", 4 [4 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_GATHER4_C_LZ_O = 0x037, ImageGather4CLzO, "image_gather4_c_lz_o", 4 [5 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_C = 0x020, ImageSampleC, "image_sample_c", 4 [4 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_C_D = 0x021, ImageSampleCD, "image_sample_c_d", 4 [10 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_C_L = 0x022, ImageSampleCL, "image_sample_c_l", 4 [5 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_C_B = 0x023, ImageSampleCB, "image_sample_c_b", 4 [5 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_C_LZ = 0x024, ImageSampleCLz, "image_sample_c_lz", 4 [4 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_O = 0x025, ImageSampleO, "image_sample_o", 4 [4 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_D_O = 0x026, ImageSampleDO, "image_sample_d_o", 4 [10 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_L_O = 0x027, ImageSampleLO, "image_sample_l_o", 4 [5 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_B_O = 0x028, ImageSampleBO, "image_sample_b_o", 4 [5 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_LZ_O = 0x029, ImageSampleLzO, "image_sample_lz_o", 4 [4 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_C_O = 0x02a, ImageSampleCO, "image_sample_c_o", 4 [5 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_C_D_O = 0x02b, ImageSampleCDO, "image_sample_c_d_o", 4 [11 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_C_L_O = 0x02c, ImageSampleCLO, "image_sample_c_l_o", 4 [6 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_C_B_O = 0x02d, ImageSampleCBO, "image_sample_c_b_o", 4 [6 8 4 0] 0 4 0 LOAD;
    OP_IMAGE_SAMPLE_C_LZ_O = 0x02e, ImageSampleCLzO, "image_sample_c_lz_o", 4 [5 8 4 0] 0 4 0 LOAD;
}
}

pub const VOP3_FROM_VOP1: u32 = 0x180;
pub const VOP3_FROM_VOP2: u32 = 0x100;
pub const VOP3_FROM_VOPC: u32 = 0x000;
