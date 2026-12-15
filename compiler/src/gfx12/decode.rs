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

use super::isa_defs as d;
use crate::WaveSize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodeError(pub String);

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for DecodeError {}

macro_rules! ops {
    ($($v:ident $n:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Op { $($v,)* }
        impl Op {
            pub fn name(self) -> &'static str {
                match self { $(Op::$v => $n,)* }
            }
        }
    };
}

ops! {
    SMovB32 "s_mov_b32", SMovB64 "s_mov_b64", SNotB32 "s_not_b32", SNotB64 "s_not_b64",
    SAbsI32 "s_abs_i32", SWqmB32 "s_wqm_b32",
    SAndSaveexecB32 "s_and_saveexec_b32", SOrSaveexecB32 "s_or_saveexec_b32",
    SXorSaveexecB32 "s_xor_saveexec_b32", SAndNot1SaveexecB32 "s_and_not1_saveexec_b32",
    SAndNot1WrexecB32 "s_and_not1_wrexec_b32", SGetpcB64 "s_getpc_b64", SSetpcB64 "s_setpc_b64",
    SCtzI32B32 "s_ctz_i32_b32", SClzI32U32 "s_clz_i32_u32", SBcnt1I32B32 "s_bcnt1_i32_b32",
    SSextI32I16 "s_sext_i32_i16",
    SWqmB64 "s_wqm_b64", SAndSaveexecB64 "s_and_saveexec_b64",
    SOrSaveexecB64 "s_or_saveexec_b64", SXorSaveexecB64 "s_xor_saveexec_b64",
    SAndNot1SaveexecB64 "s_and_not1_saveexec_b64", SAndNot1WrexecB64 "s_and_not1_wrexec_b64",
    SCtzI32B64 "s_ctz_i32_b64", SClzI32U64 "s_clz_i32_u64", SBcnt1I32B64 "s_bcnt1_i32_b64",
    SBarrierSignal "s_barrier_signal",
    SAddCoU32 "s_add_co_u32", SSubCoU32 "s_sub_co_u32", SAddCoI32 "s_add_co_i32",
    SSubCoI32 "s_sub_co_i32", SAddCoCiU32 "s_add_co_ci_u32", SSubCoCiU32 "s_sub_co_ci_u32",
    SMinI32 "s_min_i32", SMinU32 "s_min_u32", SMaxI32 "s_max_i32", SMaxU32 "s_max_u32",
    SCselectB32 "s_cselect_b32", SAndB32 "s_and_b32", SOrB32 "s_or_b32", SXorB32 "s_xor_b32",
    SAndNot1B32 "s_and_not1_b32", SOrNot1B32 "s_or_not1_b32", SLshlB32 "s_lshl_b32",
    SLshrB32 "s_lshr_b32", SAshrI32 "s_ashr_i32", SBfeU32 "s_bfe_u32", SBfeI32 "s_bfe_i32",
    SMulI32 "s_mul_i32", SMulHiU32 "s_mul_hi_u32", SMulHiI32 "s_mul_hi_i32",
    SCselectB64 "s_cselect_b64", SAndB64 "s_and_b64", SOrB64 "s_or_b64", SXorB64 "s_xor_b64",
    SAndNot1B64 "s_and_not1_b64", SOrNot1B64 "s_or_not1_b64", SLshlB64 "s_lshl_b64",
    SLshrB64 "s_lshr_b64", SBfmB64 "s_bfm_b64",
    SMovkI32 "s_movk_i32", SAddkCoI32 "s_addk_co_i32", SMulkI32 "s_mulk_i32",
    SGetregB32 "s_getreg_b32",
    SCmpEqI32 "s_cmp_eq_i32", SCmpLgI32 "s_cmp_lg_i32", SCmpGtI32 "s_cmp_gt_i32",
    SCmpGeI32 "s_cmp_ge_i32", SCmpLtI32 "s_cmp_lt_i32", SCmpLeI32 "s_cmp_le_i32",
    SCmpEqU32 "s_cmp_eq_u32", SCmpLgU32 "s_cmp_lg_u32", SCmpGtU32 "s_cmp_gt_u32",
    SCmpGeU32 "s_cmp_ge_u32", SCmpLtU32 "s_cmp_lt_u32", SCmpLeU32 "s_cmp_le_u32",
    SCmpEqU64 "s_cmp_eq_u64", SCmpLgU64 "s_cmp_lg_u64",
    SNop "s_nop", SClause "s_clause", SDelayAlu "s_delay_alu", SWaitAlu "s_wait_alu",
    SWaitIdle "s_wait_idle", SWaitLoadcnt "s_wait_loadcnt", SWaitStorecnt "s_wait_storecnt",
    SWaitSamplecnt "s_wait_samplecnt", SWaitBvhcnt "s_wait_bvhcnt",
    SWaitExpcnt "s_wait_expcnt", SWaitDscnt "s_wait_dscnt", SWaitKmcnt "s_wait_kmcnt",
    SWaitLoadcntDscnt "s_wait_loadcnt_dscnt", SWaitStorecntDscnt "s_wait_storecnt_dscnt",
    SBarrierWait "s_barrier_wait", SCodeEnd "s_code_end", SBranch "s_branch",
    SCbranchScc0 "s_cbranch_scc0", SCbranchScc1 "s_cbranch_scc1",
    SCbranchVccz "s_cbranch_vccz", SCbranchVccnz "s_cbranch_vccnz",
    SCbranchExecz "s_cbranch_execz", SCbranchExecnz "s_cbranch_execnz", SEndpgm "s_endpgm",
    SSendmsg "s_sendmsg",
    SLoadB32 "s_load_b32", SLoadB64 "s_load_b64", SLoadB96 "s_load_b96",
    SLoadB128 "s_load_b128", SLoadB256 "s_load_b256", SLoadB512 "s_load_b512",
    SLoadU8 "s_load_u8", SLoadU16 "s_load_u16",
    SBufferLoadB32 "s_buffer_load_b32", SBufferLoadB64 "s_buffer_load_b64",
    SBufferLoadB96 "s_buffer_load_b96", SBufferLoadB128 "s_buffer_load_b128",
    SBufferLoadB256 "s_buffer_load_b256", SBufferLoadB512 "s_buffer_load_b512",
    SBufferLoadU8 "s_buffer_load_u8", SBufferLoadU16 "s_buffer_load_u16",
    VNop "v_nop", VMovB32 "v_mov_b32", VReadfirstlaneB32 "v_readfirstlane_b32",
    VCvtF32I32 "v_cvt_f32_i32", VCvtF32U32 "v_cvt_f32_u32", VCvtU32F32 "v_cvt_u32_f32",
    VCvtI32F32 "v_cvt_i32_f32", VCvtF16F32 "v_cvt_f16_f32", VCvtF32F16 "v_cvt_f32_f16",
    VTruncF32 "v_trunc_f32", VCeilF32 "v_ceil_f32",
    VRndneF32 "v_rndne_f32", VFloorF32 "v_floor_f32", VExpF32 "v_exp_f32", VLogF32 "v_log_f32",
    VRcpF32 "v_rcp_f32", VRsqF32 "v_rsq_f32", VSqrtF32 "v_sqrt_f32", VSinF32 "v_sin_f32",
    VCosF32 "v_cos_f32", VNotB32 "v_not_b32", VClzI32U32 "v_clz_i32_u32",
    VCtzI32B32 "v_ctz_i32_b32",
    VCvtI32F64 "v_cvt_i32_f64", VCvtF64I32 "v_cvt_f64_i32", VCvtF32F64 "v_cvt_f32_f64",
    VCvtF64F32 "v_cvt_f64_f32", VCvtU32F64 "v_cvt_u32_f64", VCvtF64U32 "v_cvt_f64_u32",
    VTruncF64 "v_trunc_f64", VCeilF64 "v_ceil_f64", VRndneF64 "v_rndne_f64",
    VFloorF64 "v_floor_f64", VFrexpExpI32F64 "v_frexp_exp_i32_f64",
    VFrexpMantF64 "v_frexp_mant_f64", VFrexpExpI32F32 "v_frexp_exp_i32_f32",
    VFrexpMantF32 "v_frexp_mant_f32",
    VCndmaskB32 "v_cndmask_b32", VAddF32 "v_add_f32", VSubF32 "v_sub_f32",
    VSubrevF32 "v_subrev_f32", VMulF32 "v_mul_f32", VFmacF32 "v_fmac_f32",
    VMinNumF32 "v_min_num_f32", VMaxNumF32 "v_max_num_f32", VMinI32 "v_min_i32",
    VMaxI32 "v_max_i32", VMinU32 "v_min_u32", VMaxU32 "v_max_u32",
    VLshlrevB32 "v_lshlrev_b32", VLshrrevB32 "v_lshrrev_b32", VAshrrevI32 "v_ashrrev_i32",
    VAndB32 "v_and_b32", VOrB32 "v_or_b32", VXorB32 "v_xor_b32", VAddNcU32 "v_add_nc_u32",
    VSubNcU32 "v_sub_nc_u32", VSubrevNcU32 "v_subrev_nc_u32", VAddCoCiU32 "v_add_co_ci_u32",
    VMulU32U24 "v_mul_u32_u24", VCvtPkrtzF16F32 "v_cvt_pk_rtz_f16_f32",
    VAddF64 "v_add_f64", VMulF64 "v_mul_f64", VMinNumF64 "v_min_num_f64",
    VMaxNumF64 "v_max_num_f64", VFmaF64 "v_fma_f64", VLdexpF32 "v_ldexp_f32",
    VLdexpF64 "v_ldexp_f64",
    VFmaF32 "v_fma_f32", VBfeU32 "v_bfe_u32", VBfeI32 "v_bfe_i32", VBfiB32 "v_bfi_b32",
    VMulLoU32 "v_mul_lo_u32", VMulHiU32 "v_mul_hi_u32", VMulHiI32 "v_mul_hi_i32",
    VDot4I32Iu8 "v_dot4_i32_iu8", VDot4U32U8 "v_dot4_u32_u8",
    VFmaMixF32 "v_fma_mix_f32",
    VWmmaF32F16 "v_wmma_f32_16x16x16_f16", VWmmaI32Iu8 "v_wmma_i32_16x16x16_iu8",
    VLshlAddU32 "v_lshl_add_u32", VAdd3U32 "v_add3_u32", VLshlOrB32 "v_lshl_or_b32",
    VAndOrB32 "v_and_or_b32", VOr3B32 "v_or3_b32", VAddLshlU32 "v_add_lshl_u32",
    VMadU32U24 "v_mad_u32_u24", VBcntU32B32 "v_bcnt_u32_b32", VMbcntLoU32B32 "v_mbcnt_lo_u32_b32",
    VMbcntHiU32B32 "v_mbcnt_hi_u32_b32",
    VCvtPknormU16F32 "v_cvt_pk_norm_u16_f32", VCvtPknormI16F32 "v_cvt_pk_norm_i16_f32",
    VCvtPkU16U32 "v_cvt_pk_u16_u32", VCvtPkI16I32 "v_cvt_pk_i16_i32", VReadlaneB32 "v_readlane_b32",
    VWritelaneB32 "v_writelane_b32",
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
    VCmpEqF64 "v_cmp_eq_f64", VCmpLgF64 "v_cmp_lg_f64", VCmpLtF64 "v_cmp_lt_f64",
    VCmpLeF64 "v_cmp_le_f64", VCmpGtF64 "v_cmp_gt_f64", VCmpGeF64 "v_cmp_ge_f64",
    VCmpNeqF64 "v_cmp_neq_f64",
    VInterpP10F32 "v_interp_p10_f32", VInterpP2F32 "v_interp_p2_f32",
    BufferLoadB32 "buffer_load_b32", BufferLoadB64 "buffer_load_b64",
    BufferLoadB96 "buffer_load_b96", BufferLoadB128 "buffer_load_b128",
    BufferStoreB32 "buffer_store_b32", BufferStoreB64 "buffer_store_b64",
    BufferStoreB96 "buffer_store_b96", BufferStoreB128 "buffer_store_b128",
    BufferLoadU8 "buffer_load_u8", BufferStoreB8 "buffer_store_b8",
    BufferLoadU16 "buffer_load_u16", BufferStoreB16 "buffer_store_b16",
    BufferLoadFormatX "buffer_load_format_x", BufferLoadFormatXy "buffer_load_format_xy",
    BufferLoadFormatXyz "buffer_load_format_xyz", BufferLoadFormatXyzw "buffer_load_format_xyzw",
    BufferStoreFormatXyzw "buffer_store_format_xyzw",
    BufferAtomicSwapB32 "buffer_atomic_swap_b32",
    BufferAtomicCmpswapB32 "buffer_atomic_cmpswap_b32",
    BufferAtomicAddU32 "buffer_atomic_add_u32",
    BufferAtomicSubU32 "buffer_atomic_sub_u32",
    BufferAtomicMinI32 "buffer_atomic_min_i32",
    BufferAtomicMaxI32 "buffer_atomic_max_i32",
    BufferAtomicMinU32 "buffer_atomic_min_u32",
    BufferAtomicMaxU32 "buffer_atomic_max_u32",
    BufferAtomicAndB32 "buffer_atomic_and_b32",
    BufferAtomicOrB32 "buffer_atomic_or_b32",
    BufferAtomicXorB32 "buffer_atomic_xor_b32",
    GlobalLoadB32 "global_load_b32", GlobalLoadB64 "global_load_b64",
    GlobalLoadB96 "global_load_b96", GlobalLoadB128 "global_load_b128",
    GlobalStoreB32 "global_store_b32", GlobalStoreB64 "global_store_b64",
    GlobalStoreB96 "global_store_b96", GlobalStoreB128 "global_store_b128",
    GlobalLoadU8 "global_load_u8", GlobalStoreB8 "global_store_b8",
    GlobalLoadU16 "global_load_u16", GlobalStoreB16 "global_store_b16",
    GlobalAtomicSwapB32 "global_atomic_swap_b32",
    GlobalAtomicCmpswapB32 "global_atomic_cmpswap_b32",
    GlobalAtomicAddU32 "global_atomic_add_u32",
    GlobalAtomicSubU32 "global_atomic_sub_u32",
    GlobalAtomicMinI32 "global_atomic_min_i32",
    GlobalAtomicMaxI32 "global_atomic_max_i32",
    GlobalAtomicMinU32 "global_atomic_min_u32",
    GlobalAtomicMaxU32 "global_atomic_max_u32",
    GlobalAtomicAndB32 "global_atomic_and_b32",
    GlobalAtomicOrB32 "global_atomic_or_b32",
    GlobalAtomicXorB32 "global_atomic_xor_b32",
    GlobalAtomicOrderedAddB64 "global_atomic_ordered_add_b64",
    ScratchLoadB32 "scratch_load_b32", ScratchLoadB64 "scratch_load_b64",
    ScratchLoadB96 "scratch_load_b96", ScratchLoadB128 "scratch_load_b128",
    ScratchStoreB32 "scratch_store_b32", ScratchStoreB64 "scratch_store_b64",
    ScratchStoreB96 "scratch_store_b96", ScratchStoreB128 "scratch_store_b128",
    ScratchLoadU8 "scratch_load_u8", ScratchStoreB8 "scratch_store_b8",
    ScratchLoadU16 "scratch_load_u16", ScratchStoreB16 "scratch_store_b16",
    DsLoadB32 "ds_load_b32", DsLoadB64 "ds_load_b64", DsLoadB96 "ds_load_b96",
    DsLoadB128 "ds_load_b128", DsStoreB32 "ds_store_b32", DsStoreB64 "ds_store_b64",
    DsStoreB96 "ds_store_b96", DsStoreB128 "ds_store_b128",
    DsLoadU8 "ds_load_u8", DsLoadU16 "ds_load_u16",
    DsStoreB8 "ds_store_b8", DsStoreB16 "ds_store_b16",
    DsBpermuteB32 "ds_bpermute_b32",
    DsAddRtnU32 "ds_add_rtn_u32",
    DsSubRtnU32 "ds_sub_rtn_u32",
    DsMinRtnI32 "ds_min_rtn_i32",
    DsMaxRtnI32 "ds_max_rtn_i32",
    DsMinRtnU32 "ds_min_rtn_u32",
    DsMaxRtnU32 "ds_max_rtn_u32",
    DsAndRtnB32 "ds_and_rtn_b32",
    DsOrRtnB32 "ds_or_rtn_b32",
    DsXorRtnB32 "ds_xor_rtn_b32",
    DsStorexchgRtnB32 "ds_storexchg_rtn_b32",
    DsCmpstoreRtnB32 "ds_cmpstore_rtn_b32",
    ImageLoad "image_load", ImageLoadMip "image_load_mip", ImageStore "image_store",
    ImageGetResinfo "image_get_resinfo",
    ImageAtomicSwap "image_atomic_swap", ImageAtomicCmpswap "image_atomic_cmpswap",
    ImageAtomicAddUint "image_atomic_add_uint", ImageAtomicSubUint "image_atomic_sub_uint",
    ImageAtomicMinInt "image_atomic_min_int", ImageAtomicMaxInt "image_atomic_max_int",
    ImageAtomicMinUint "image_atomic_min_uint", ImageAtomicMaxUint "image_atomic_max_uint",
    ImageAtomicAnd "image_atomic_and", ImageAtomicOr "image_atomic_or",
    ImageAtomicXor "image_atomic_xor",
    ImageSample "image_sample", ImageSampleL "image_sample_l",
    ImageSampleLz "image_sample_lz", ImageSampleD "image_sample_d",
    ImageSampleB "image_sample_b", ImageGetLod "image_get_lod",
    ImageGather4Lz "image_gather4_lz",
    LdsParamLoad "ds_param_load", LdsDirectLoad "ds_direct_load",
    Exp "export",
}

impl Op {
    /// The dwords an SALU instruction writes at its destination and reads
    /// at each source.
    pub fn salu_dwords(self) -> (u8, [u8; 2]) {
        match self {
            Op::SGetpcB64 | Op::SBfmB64 => (2, [1, 1]),
            Op::SSetpcB64 | Op::SCtzI32B64 | Op::SClzI32U64 | Op::SBcnt1I32B64 => (1, [2, 1]),
            Op::SCmpEqU64 | Op::SCmpLgU64 => (1, [2, 2]),
            Op::SMovB64 | Op::SNotB64 | Op::SWqmB64 | Op::SLshlB64 | Op::SLshrB64 => (2, [2, 1]),
            Op::SCselectB64
            | Op::SAndB64
            | Op::SOrB64
            | Op::SXorB64
            | Op::SAndNot1B64
            | Op::SOrNot1B64 => (2, [2, 2]),
            op => match op.exec_dwords() {
                0 => (1, [1, 1]),
                n => (n, [n, 1]),
            },
        }
    }

    /// The dwords of EXEC an SALU instruction reads and then writes beside
    /// its own operands, which only SAVEEXEC and WREXEC do.
    pub fn exec_dwords(self) -> u8 {
        match self {
            Op::SAndSaveexecB32
            | Op::SOrSaveexecB32
            | Op::SXorSaveexecB32
            | Op::SAndNot1SaveexecB32
            | Op::SAndNot1WrexecB32 => 1,
            Op::SAndSaveexecB64
            | Op::SOrSaveexecB64
            | Op::SXorSaveexecB64
            | Op::SAndNot1SaveexecB64
            | Op::SAndNot1WrexecB64 => 2,
            _ => 0,
        }
    }

    /// Whether the third source is a lane mask, a bit per lane and as wide
    /// as the wave: what a conditional move selects by, and a carry in.
    /// `Inst::sdst` is such a mask wherever it is set.
    pub fn takes_mask(self) -> bool {
        matches!(self, Op::VCndmaskB32 | Op::VAddCoCiU32)
    }

    pub fn valu_dwords_in(self, wave: WaveSize) -> (u8, [u8; 3]) {
        let whole = wave.matrix_elems() as u8;
        match self {
            Op::VWmmaF32F16 => (whole, [whole / 2, whole / 2, whole]),
            Op::VWmmaI32Iu8 => (whole, [whole / 4, whole / 4, whole]),
            _ if self.takes_mask() => (1, [1, 1, wave.mask_dwords()]),
            _ => self.valu_dwords(),
        }
    }

    /// The dwords of a lane's result and sources where each lane works by
    /// itself: two for a double.
    pub fn valu_dwords(self) -> (u8, [u8; 3]) {
        let (result, source) = match self {
            Op::VLdexpF64 => return (2, [2, 1, 1]),
            Op::VCvtF64I32 | Op::VCvtF64U32 | Op::VCvtF64F32 => (2, 1),
            Op::VFrexpExpI32F64
            | Op::VCvtI32F64
            | Op::VCvtU32F64
            | Op::VCvtF32F64
            | Op::VCmpEqF64
            | Op::VCmpLgF64
            | Op::VCmpLtF64
            | Op::VCmpLeF64
            | Op::VCmpGtF64
            | Op::VCmpGeF64
            | Op::VCmpNeqF64 => (1, 2),
            Op::VTruncF64
            | Op::VCeilF64
            | Op::VRndneF64
            | Op::VFloorF64
            | Op::VFrexpMantF64
            | Op::VAddF64
            | Op::VMulF64
            | Op::VMinNumF64
            | Op::VMaxNumF64
            | Op::VFmaF64 => (2, 2),
            _ => (1, 1),
        };
        (result, [source; 3])
    }
}

const SOP1: &[(u32, Op)] = &[
    (d::OP_S_MOV_B32, Op::SMovB32),
    (d::OP_S_MOV_B64, Op::SMovB64),
    (d::OP_S_NOT_B32, Op::SNotB32),
    (d::OP_S_NOT_B64, Op::SNotB64),
    (d::OP_S_ABS_I32, Op::SAbsI32),
    (d::OP_S_WQM_B32, Op::SWqmB32),
    (d::OP_S_AND_SAVEEXEC_B32, Op::SAndSaveexecB32),
    (d::OP_S_OR_SAVEEXEC_B32, Op::SOrSaveexecB32),
    (d::OP_S_XOR_SAVEEXEC_B32, Op::SXorSaveexecB32),
    (d::OP_S_AND_NOT1_SAVEEXEC_B32, Op::SAndNot1SaveexecB32),
    (d::OP_S_AND_NOT1_WREXEC_B32, Op::SAndNot1WrexecB32),
    (d::OP_S_GETPC_B64, Op::SGetpcB64),
    (d::OP_S_SETPC_B64, Op::SSetpcB64),
    (d::OP_S_CTZ_I32_B32, Op::SCtzI32B32),
    (d::OP_S_CLZ_I32_U32, Op::SClzI32U32),
    (d::OP_S_BCNT1_I32_B32, Op::SBcnt1I32B32),
    (d::OP_S_SEXT_I32_I16, Op::SSextI32I16),
    (d::OP_S_WQM_B64, Op::SWqmB64),
    (d::OP_S_AND_SAVEEXEC_B64, Op::SAndSaveexecB64),
    (d::OP_S_OR_SAVEEXEC_B64, Op::SOrSaveexecB64),
    (d::OP_S_XOR_SAVEEXEC_B64, Op::SXorSaveexecB64),
    (d::OP_S_AND_NOT1_SAVEEXEC_B64, Op::SAndNot1SaveexecB64),
    (d::OP_S_AND_NOT1_WREXEC_B64, Op::SAndNot1WrexecB64),
    (d::OP_S_CTZ_I32_B64, Op::SCtzI32B64),
    (d::OP_S_CLZ_I32_U64, Op::SClzI32U64),
    (d::OP_S_BCNT1_I32_B64, Op::SBcnt1I32B64),
    (d::OP_S_BARRIER_SIGNAL, Op::SBarrierSignal),
];

const SOP2: &[(u32, Op)] = &[
    (d::OP_S_ADD_CO_U32, Op::SAddCoU32),
    (d::OP_S_SUB_CO_U32, Op::SSubCoU32),
    (d::OP_S_ADD_CO_I32, Op::SAddCoI32),
    (d::OP_S_SUB_CO_I32, Op::SSubCoI32),
    (d::OP_S_ADD_CO_CI_U32, Op::SAddCoCiU32),
    (d::OP_S_SUB_CO_CI_U32, Op::SSubCoCiU32),
    (d::OP_S_MIN_I32, Op::SMinI32),
    (d::OP_S_MIN_U32, Op::SMinU32),
    (d::OP_S_MAX_I32, Op::SMaxI32),
    (d::OP_S_MAX_U32, Op::SMaxU32),
    (d::OP_S_CSELECT_B32, Op::SCselectB32),
    (d::OP_S_AND_B32, Op::SAndB32),
    (d::OP_S_OR_B32, Op::SOrB32),
    (d::OP_S_XOR_B32, Op::SXorB32),
    (d::OP_S_AND_NOT1_B32, Op::SAndNot1B32),
    (d::OP_S_OR_NOT1_B32, Op::SOrNot1B32),
    (d::OP_S_LSHL_B32, Op::SLshlB32),
    (d::OP_S_LSHR_B32, Op::SLshrB32),
    (d::OP_S_ASHR_I32, Op::SAshrI32),
    (d::OP_S_BFE_U32, Op::SBfeU32),
    (d::OP_S_BFE_I32, Op::SBfeI32),
    (d::OP_S_MUL_I32, Op::SMulI32),
    (d::OP_S_MUL_HI_U32, Op::SMulHiU32),
    (d::OP_S_MUL_HI_I32, Op::SMulHiI32),
    (d::OP_S_CSELECT_B64, Op::SCselectB64),
    (d::OP_S_AND_B64, Op::SAndB64),
    (d::OP_S_OR_B64, Op::SOrB64),
    (d::OP_S_XOR_B64, Op::SXorB64),
    (d::OP_S_AND_NOT1_B64, Op::SAndNot1B64),
    (d::OP_S_OR_NOT1_B64, Op::SOrNot1B64),
    (d::OP_S_LSHL_B64, Op::SLshlB64),
    (d::OP_S_LSHR_B64, Op::SLshrB64),
    (d::OP_S_BFM_B64, Op::SBfmB64),
];

const SOPK: &[(u32, Op)] = &[
    (d::OP_S_MOVK_I32, Op::SMovkI32),
    (d::OP_S_ADDK_CO_I32, Op::SAddkCoI32),
    (d::OP_S_MULK_I32, Op::SMulkI32),
    (d::OP_S_GETREG_B32, Op::SGetregB32),
];

const SOPC: &[(u32, Op)] = &[
    (d::OP_S_CMP_EQ_I32, Op::SCmpEqI32),
    (d::OP_S_CMP_LG_I32, Op::SCmpLgI32),
    (d::OP_S_CMP_GT_I32, Op::SCmpGtI32),
    (d::OP_S_CMP_GE_I32, Op::SCmpGeI32),
    (d::OP_S_CMP_LT_I32, Op::SCmpLtI32),
    (d::OP_S_CMP_LE_I32, Op::SCmpLeI32),
    (d::OP_S_CMP_EQ_U32, Op::SCmpEqU32),
    (d::OP_S_CMP_LG_U32, Op::SCmpLgU32),
    (d::OP_S_CMP_GT_U32, Op::SCmpGtU32),
    (d::OP_S_CMP_GE_U32, Op::SCmpGeU32),
    (d::OP_S_CMP_LT_U32, Op::SCmpLtU32),
    (d::OP_S_CMP_LE_U32, Op::SCmpLeU32),
    (d::OP_S_CMP_EQ_U64, Op::SCmpEqU64),
    (d::OP_S_CMP_LG_U64, Op::SCmpLgU64),
];

const SOPP: &[(u32, Op)] = &[
    (d::OP_S_NOP, Op::SNop),
    (d::OP_S_CLAUSE, Op::SClause),
    (d::OP_S_DELAY_ALU, Op::SDelayAlu),
    (d::OP_S_WAIT_ALU, Op::SWaitAlu),
    (d::OP_S_WAIT_IDLE, Op::SWaitIdle),
    (d::OP_S_WAIT_LOADCNT, Op::SWaitLoadcnt),
    (d::OP_S_WAIT_STORECNT, Op::SWaitStorecnt),
    (d::OP_S_WAIT_SAMPLECNT, Op::SWaitSamplecnt),
    (d::OP_S_WAIT_BVHCNT, Op::SWaitBvhcnt),
    (d::OP_S_WAIT_EXPCNT, Op::SWaitExpcnt),
    (d::OP_S_WAIT_DSCNT, Op::SWaitDscnt),
    (d::OP_S_WAIT_KMCNT, Op::SWaitKmcnt),
    (d::OP_S_WAIT_LOADCNT_DSCNT, Op::SWaitLoadcntDscnt),
    (d::OP_S_WAIT_STORECNT_DSCNT, Op::SWaitStorecntDscnt),
    (d::OP_S_BARRIER_WAIT, Op::SBarrierWait),
    (d::OP_S_CODE_END, Op::SCodeEnd),
    (d::OP_S_BRANCH, Op::SBranch),
    (d::OP_S_CBRANCH_SCC0, Op::SCbranchScc0),
    (d::OP_S_CBRANCH_SCC1, Op::SCbranchScc1),
    (d::OP_S_CBRANCH_VCCZ, Op::SCbranchVccz),
    (d::OP_S_CBRANCH_VCCNZ, Op::SCbranchVccnz),
    (d::OP_S_CBRANCH_EXECZ, Op::SCbranchExecz),
    (d::OP_S_CBRANCH_EXECNZ, Op::SCbranchExecnz),
    (d::OP_S_ENDPGM, Op::SEndpgm),
    (d::OP_S_SENDMSG, Op::SSendmsg),
];

const SMEM: &[(u32, Op)] = &[
    (d::OP_S_LOAD_B32, Op::SLoadB32),
    (d::OP_S_LOAD_B64, Op::SLoadB64),
    (d::OP_S_LOAD_B128, Op::SLoadB128),
    (d::OP_S_LOAD_B256, Op::SLoadB256),
    (d::OP_S_LOAD_B512, Op::SLoadB512),
    (d::OP_S_LOAD_B96, Op::SLoadB96),
    (d::OP_S_LOAD_U8, Op::SLoadU8),
    (d::OP_S_LOAD_U16, Op::SLoadU16),
    (d::OP_S_BUFFER_LOAD_B32, Op::SBufferLoadB32),
    (d::OP_S_BUFFER_LOAD_B64, Op::SBufferLoadB64),
    (d::OP_S_BUFFER_LOAD_B128, Op::SBufferLoadB128),
    (d::OP_S_BUFFER_LOAD_B256, Op::SBufferLoadB256),
    (d::OP_S_BUFFER_LOAD_B512, Op::SBufferLoadB512),
    (d::OP_S_BUFFER_LOAD_B96, Op::SBufferLoadB96),
    (d::OP_S_BUFFER_LOAD_U8, Op::SBufferLoadU8),
    (d::OP_S_BUFFER_LOAD_U16, Op::SBufferLoadU16),
];

const VOP1: &[(u32, Op)] = &[
    (d::OP_V_NOP, Op::VNop),
    (d::OP_V_MOV_B32, Op::VMovB32),
    (d::OP_V_READFIRSTLANE_B32, Op::VReadfirstlaneB32),
    (d::OP_V_CVT_F32_I32, Op::VCvtF32I32),
    (d::OP_V_CVT_F32_U32, Op::VCvtF32U32),
    (d::OP_V_CVT_U32_F32, Op::VCvtU32F32),
    (d::OP_V_CVT_I32_F32, Op::VCvtI32F32),
    (d::OP_V_CVT_F16_F32, Op::VCvtF16F32),
    (d::OP_V_CVT_F32_F16, Op::VCvtF32F16),
    (d::OP_V_TRUNC_F32, Op::VTruncF32),
    (d::OP_V_CEIL_F32, Op::VCeilF32),
    (d::OP_V_RNDNE_F32, Op::VRndneF32),
    (d::OP_V_FLOOR_F32, Op::VFloorF32),
    (d::OP_V_EXP_F32, Op::VExpF32),
    (d::OP_V_LOG_F32, Op::VLogF32),
    (d::OP_V_RCP_F32, Op::VRcpF32),
    (d::OP_V_RSQ_F32, Op::VRsqF32),
    (d::OP_V_SQRT_F32, Op::VSqrtF32),
    (d::OP_V_SIN_F32, Op::VSinF32),
    (d::OP_V_COS_F32, Op::VCosF32),
    (d::OP_V_NOT_B32, Op::VNotB32),
    (d::OP_V_CLZ_I32_U32, Op::VClzI32U32),
    (d::OP_V_CTZ_I32_B32, Op::VCtzI32B32),
    (d::OP_V_CVT_I32_F64, Op::VCvtI32F64),
    (d::OP_V_CVT_F64_I32, Op::VCvtF64I32),
    (d::OP_V_CVT_F32_F64, Op::VCvtF32F64),
    (d::OP_V_CVT_F64_F32, Op::VCvtF64F32),
    (d::OP_V_CVT_U32_F64, Op::VCvtU32F64),
    (d::OP_V_CVT_F64_U32, Op::VCvtF64U32),
    (d::OP_V_TRUNC_F64, Op::VTruncF64),
    (d::OP_V_CEIL_F64, Op::VCeilF64),
    (d::OP_V_RNDNE_F64, Op::VRndneF64),
    (d::OP_V_FLOOR_F64, Op::VFloorF64),
    (d::OP_V_FREXP_EXP_I32_F64, Op::VFrexpExpI32F64),
    (d::OP_V_FREXP_MANT_F64, Op::VFrexpMantF64),
    (d::OP_V_FREXP_EXP_I32_F32, Op::VFrexpExpI32F32),
    (d::OP_V_FREXP_MANT_F32, Op::VFrexpMantF32),
];

const VOP2: &[(u32, Op)] = &[
    (d::OP_V_CNDMASK_B32, Op::VCndmaskB32),
    (d::OP_V_ADD_F32, Op::VAddF32),
    (d::OP_V_SUB_F32, Op::VSubF32),
    (d::OP_V_SUBREV_F32, Op::VSubrevF32),
    (d::OP_V_MUL_F32, Op::VMulF32),
    (d::OP_V_FMAC_F32, Op::VFmacF32),
    (d::OP_V_MIN_NUM_F32, Op::VMinNumF32),
    (d::OP_V_MAX_NUM_F32, Op::VMaxNumF32),
    (d::OP_V_MIN_I32, Op::VMinI32),
    (d::OP_V_MAX_I32, Op::VMaxI32),
    (d::OP_V_MIN_U32, Op::VMinU32),
    (d::OP_V_MAX_U32, Op::VMaxU32),
    (d::OP_V_LSHLREV_B32, Op::VLshlrevB32),
    (d::OP_V_LSHRREV_B32, Op::VLshrrevB32),
    (d::OP_V_ASHRREV_I32, Op::VAshrrevI32),
    (d::OP_V_AND_B32, Op::VAndB32),
    (d::OP_V_OR_B32, Op::VOrB32),
    (d::OP_V_XOR_B32, Op::VXorB32),
    (d::OP_V_ADD_NC_U32, Op::VAddNcU32),
    (d::OP_V_SUB_NC_U32, Op::VSubNcU32),
    (d::OP_V_SUBREV_NC_U32, Op::VSubrevNcU32),
    (d::OP_V_ADD_CO_CI_U32, Op::VAddCoCiU32),
    (d::OP_V_MUL_U32_U24, Op::VMulU32U24),
    (d::OP_V_CVT_PK_RTZ_F16_F32, Op::VCvtPkrtzF16F32),
    (d::OP_V_ADD_F64, Op::VAddF64),
    (d::OP_V_MUL_F64, Op::VMulF64),
    (d::OP_V_MIN_NUM_F64, Op::VMinNumF64),
    (d::OP_V_MAX_NUM_F64, Op::VMaxNumF64),
];

const VOP3: &[(u32, Op)] = &[
    (d::OP_V_FMA_F32, Op::VFmaF32),
    (d::OP_V_BFE_U32, Op::VBfeU32),
    (d::OP_V_BFE_I32, Op::VBfeI32),
    (d::OP_V_BFI_B32, Op::VBfiB32),
    (d::OP_V_MUL_LO_U32, Op::VMulLoU32),
    (d::OP_V_MUL_HI_U32, Op::VMulHiU32),
    (d::OP_V_MUL_HI_I32, Op::VMulHiI32),
    (d::OP_V_LSHL_ADD_U32, Op::VLshlAddU32),
    (d::OP_V_ADD3_U32, Op::VAdd3U32),
    (d::OP_V_LSHL_OR_B32, Op::VLshlOrB32),
    (d::OP_V_AND_OR_B32, Op::VAndOrB32),
    (d::OP_V_OR3_B32, Op::VOr3B32),
    (d::OP_V_ADD_LSHL_U32, Op::VAddLshlU32),
    (d::OP_V_MAD_U32_U24, Op::VMadU32U24),
    (d::OP_V_BCNT_U32_B32, Op::VBcntU32B32),
    (d::OP_V_MBCNT_LO_U32_B32, Op::VMbcntLoU32B32),
    (d::OP_V_MBCNT_HI_U32_B32, Op::VMbcntHiU32B32),
    (d::OP_V_CVT_PK_NORM_U16_F32, Op::VCvtPknormU16F32),
    (d::OP_V_CVT_PK_NORM_I16_F32, Op::VCvtPknormI16F32),
    (d::OP_V_CVT_PK_U16_U32, Op::VCvtPkU16U32),
    (d::OP_V_CVT_PK_I16_I32, Op::VCvtPkI16I32),
    (d::OP_V_READLANE_B32, Op::VReadlaneB32),
    (d::OP_V_WRITELANE_B32, Op::VWritelaneB32),
    (d::OP_V_FMA_F64, Op::VFmaF64),
    (d::OP_V_LDEXP_F32, Op::VLdexpF32),
    (d::OP_V_LDEXP_F64, Op::VLdexpF64),
];

const VOP3SD: &[(u32, Op)] = &[
    (d::OP_V_ADD_CO_U32, Op::VAddCoU32),
    (d::OP_V_SUB_CO_U32, Op::VSubCoU32),
];

const VOPC: &[(u32, Op)] = &[
    (d::OP_V_CMP_EQ_I32, Op::VCmpEqI32),
    (d::OP_V_CMP_NE_I32, Op::VCmpNeI32),
    (d::OP_V_CMP_LT_I32, Op::VCmpLtI32),
    (d::OP_V_CMP_LE_I32, Op::VCmpLeI32),
    (d::OP_V_CMP_GT_I32, Op::VCmpGtI32),
    (d::OP_V_CMP_GE_I32, Op::VCmpGeI32),
    (d::OP_V_CMP_EQ_U32, Op::VCmpEqU32),
    (d::OP_V_CMP_NE_U32, Op::VCmpNeU32),
    (d::OP_V_CMP_LT_U32, Op::VCmpLtU32),
    (d::OP_V_CMP_LE_U32, Op::VCmpLeU32),
    (d::OP_V_CMP_GT_U32, Op::VCmpGtU32),
    (d::OP_V_CMP_GE_U32, Op::VCmpGeU32),
    (d::OP_V_CMP_EQ_F32, Op::VCmpEqF32),
    (d::OP_V_CMP_LG_F32, Op::VCmpLgF32),
    (d::OP_V_CMP_LT_F32, Op::VCmpLtF32),
    (d::OP_V_CMP_LE_F32, Op::VCmpLeF32),
    (d::OP_V_CMP_GT_F32, Op::VCmpGtF32),
    (d::OP_V_CMP_GE_F32, Op::VCmpGeF32),
    (d::OP_V_CMP_O_F32, Op::VCmpOF32),
    (d::OP_V_CMP_U_F32, Op::VCmpUF32),
    (d::OP_V_CMP_NGE_F32, Op::VCmpNgeF32),
    (d::OP_V_CMP_NLG_F32, Op::VCmpNlgF32),
    (d::OP_V_CMP_NGT_F32, Op::VCmpNgtF32),
    (d::OP_V_CMP_NLE_F32, Op::VCmpNleF32),
    (d::OP_V_CMP_NEQ_F32, Op::VCmpNeqF32),
    (d::OP_V_CMP_NLT_F32, Op::VCmpNltF32),
    (d::OP_V_CMP_EQ_F64, Op::VCmpEqF64),
    (d::OP_V_CMP_LG_F64, Op::VCmpLgF64),
    (d::OP_V_CMP_LT_F64, Op::VCmpLtF64),
    (d::OP_V_CMP_LE_F64, Op::VCmpLeF64),
    (d::OP_V_CMP_GT_F64, Op::VCmpGtF64),
    (d::OP_V_CMP_GE_F64, Op::VCmpGeF64),
    (d::OP_V_CMP_NEQ_F64, Op::VCmpNeqF64),
];

const VOP3P: &[(u32, Op)] = &[
    (d::OP_V_DOT4_I32_IU8, Op::VDot4I32Iu8),
    (d::OP_V_DOT4_U32_U8, Op::VDot4U32U8),
    (d::OP_V_FMA_MIX_F32, Op::VFmaMixF32),
    (d::OP_V_WMMA_F32_16X16X16_F16, Op::VWmmaF32F16),
    (d::OP_V_WMMA_I32_16X16X16_IU8, Op::VWmmaI32Iu8),
];

const VINTERP: &[(u32, Op)] = &[
    (d::OP_V_INTERP_P10_F32, Op::VInterpP10F32),
    (d::OP_V_INTERP_P2_F32, Op::VInterpP2F32),
];

const VBUFFER: &[(u32, Op)] = &[
    (d::OP_BUFFER_LOAD_B32, Op::BufferLoadB32),
    (d::OP_BUFFER_LOAD_B64, Op::BufferLoadB64),
    (d::OP_BUFFER_LOAD_B96, Op::BufferLoadB96),
    (d::OP_BUFFER_LOAD_B128, Op::BufferLoadB128),
    (d::OP_BUFFER_STORE_B32, Op::BufferStoreB32),
    (d::OP_BUFFER_STORE_B64, Op::BufferStoreB64),
    (d::OP_BUFFER_STORE_B96, Op::BufferStoreB96),
    (d::OP_BUFFER_STORE_B128, Op::BufferStoreB128),
    (d::OP_BUFFER_LOAD_U8, Op::BufferLoadU8),
    (d::OP_BUFFER_STORE_B8, Op::BufferStoreB8),
    (d::OP_BUFFER_LOAD_U16, Op::BufferLoadU16),
    (d::OP_BUFFER_STORE_B16, Op::BufferStoreB16),
    (d::OP_BUFFER_LOAD_FORMAT_X, Op::BufferLoadFormatX),
    (d::OP_BUFFER_LOAD_FORMAT_XY, Op::BufferLoadFormatXy),
    (d::OP_BUFFER_LOAD_FORMAT_XYZ, Op::BufferLoadFormatXyz),
    (d::OP_BUFFER_LOAD_FORMAT_XYZW, Op::BufferLoadFormatXyzw),
    (d::OP_BUFFER_STORE_FORMAT_XYZW, Op::BufferStoreFormatXyzw),
    (d::OP_BUFFER_ATOMIC_SWAP_B32, Op::BufferAtomicSwapB32),
    (d::OP_BUFFER_ATOMIC_CMPSWAP_B32, Op::BufferAtomicCmpswapB32),
    (d::OP_BUFFER_ATOMIC_ADD_U32, Op::BufferAtomicAddU32),
    (d::OP_BUFFER_ATOMIC_SUB_U32, Op::BufferAtomicSubU32),
    (d::OP_BUFFER_ATOMIC_MIN_I32, Op::BufferAtomicMinI32),
    (d::OP_BUFFER_ATOMIC_MAX_I32, Op::BufferAtomicMaxI32),
    (d::OP_BUFFER_ATOMIC_MIN_U32, Op::BufferAtomicMinU32),
    (d::OP_BUFFER_ATOMIC_MAX_U32, Op::BufferAtomicMaxU32),
    (d::OP_BUFFER_ATOMIC_AND_B32, Op::BufferAtomicAndB32),
    (d::OP_BUFFER_ATOMIC_OR_B32, Op::BufferAtomicOrB32),
    (d::OP_BUFFER_ATOMIC_XOR_B32, Op::BufferAtomicXorB32),
];

const VGLOBAL: &[(u32, Op)] = &[
    (d::OP_GLOBAL_LOAD_B32, Op::GlobalLoadB32),
    (d::OP_GLOBAL_LOAD_B64, Op::GlobalLoadB64),
    (d::OP_GLOBAL_LOAD_B96, Op::GlobalLoadB96),
    (d::OP_GLOBAL_LOAD_B128, Op::GlobalLoadB128),
    (d::OP_GLOBAL_STORE_B32, Op::GlobalStoreB32),
    (d::OP_GLOBAL_STORE_B64, Op::GlobalStoreB64),
    (d::OP_GLOBAL_STORE_B96, Op::GlobalStoreB96),
    (d::OP_GLOBAL_STORE_B128, Op::GlobalStoreB128),
    (d::OP_GLOBAL_LOAD_U8, Op::GlobalLoadU8),
    (d::OP_GLOBAL_STORE_B8, Op::GlobalStoreB8),
    (d::OP_GLOBAL_LOAD_U16, Op::GlobalLoadU16),
    (d::OP_GLOBAL_STORE_B16, Op::GlobalStoreB16),
    (d::OP_GLOBAL_ATOMIC_SWAP_B32, Op::GlobalAtomicSwapB32),
    (d::OP_GLOBAL_ATOMIC_CMPSWAP_B32, Op::GlobalAtomicCmpswapB32),
    (d::OP_GLOBAL_ATOMIC_ADD_U32, Op::GlobalAtomicAddU32),
    (d::OP_GLOBAL_ATOMIC_SUB_U32, Op::GlobalAtomicSubU32),
    (d::OP_GLOBAL_ATOMIC_MIN_I32, Op::GlobalAtomicMinI32),
    (d::OP_GLOBAL_ATOMIC_MAX_I32, Op::GlobalAtomicMaxI32),
    (d::OP_GLOBAL_ATOMIC_MIN_U32, Op::GlobalAtomicMinU32),
    (d::OP_GLOBAL_ATOMIC_MAX_U32, Op::GlobalAtomicMaxU32),
    (d::OP_GLOBAL_ATOMIC_AND_B32, Op::GlobalAtomicAndB32),
    (d::OP_GLOBAL_ATOMIC_OR_B32, Op::GlobalAtomicOrB32),
    (d::OP_GLOBAL_ATOMIC_XOR_B32, Op::GlobalAtomicXorB32),
    (
        d::OP_GLOBAL_ATOMIC_ORDERED_ADD_B64,
        Op::GlobalAtomicOrderedAddB64,
    ),
];

const VSCRATCH: &[(u32, Op)] = &[
    (d::OP_SCRATCH_LOAD_B32, Op::ScratchLoadB32),
    (d::OP_SCRATCH_LOAD_B64, Op::ScratchLoadB64),
    (d::OP_SCRATCH_LOAD_B96, Op::ScratchLoadB96),
    (d::OP_SCRATCH_LOAD_B128, Op::ScratchLoadB128),
    (d::OP_SCRATCH_STORE_B32, Op::ScratchStoreB32),
    (d::OP_SCRATCH_STORE_B64, Op::ScratchStoreB64),
    (d::OP_SCRATCH_STORE_B96, Op::ScratchStoreB96),
    (d::OP_SCRATCH_STORE_B128, Op::ScratchStoreB128),
    (d::OP_SCRATCH_LOAD_U8, Op::ScratchLoadU8),
    (d::OP_SCRATCH_STORE_B8, Op::ScratchStoreB8),
    (d::OP_SCRATCH_LOAD_U16, Op::ScratchLoadU16),
    (d::OP_SCRATCH_STORE_B16, Op::ScratchStoreB16),
];

const DS: &[(u32, Op)] = &[
    (d::OP_DS_LOAD_B32, Op::DsLoadB32),
    (d::OP_DS_LOAD_B64, Op::DsLoadB64),
    (d::OP_DS_LOAD_B96, Op::DsLoadB96),
    (d::OP_DS_LOAD_B128, Op::DsLoadB128),
    (d::OP_DS_STORE_B32, Op::DsStoreB32),
    (d::OP_DS_LOAD_U8, Op::DsLoadU8),
    (d::OP_DS_LOAD_U16, Op::DsLoadU16),
    (d::OP_DS_STORE_B8, Op::DsStoreB8),
    (d::OP_DS_STORE_B16, Op::DsStoreB16),
    (d::OP_DS_BPERMUTE_B32, Op::DsBpermuteB32),
    (d::OP_DS_STORE_B64, Op::DsStoreB64),
    (d::OP_DS_STORE_B96, Op::DsStoreB96),
    (d::OP_DS_STORE_B128, Op::DsStoreB128),
    (d::OP_DS_ADD_RTN_U32, Op::DsAddRtnU32),
    (d::OP_DS_SUB_RTN_U32, Op::DsSubRtnU32),
    (d::OP_DS_MIN_RTN_I32, Op::DsMinRtnI32),
    (d::OP_DS_MAX_RTN_I32, Op::DsMaxRtnI32),
    (d::OP_DS_MIN_RTN_U32, Op::DsMinRtnU32),
    (d::OP_DS_MAX_RTN_U32, Op::DsMaxRtnU32),
    (d::OP_DS_AND_RTN_B32, Op::DsAndRtnB32),
    (d::OP_DS_OR_RTN_B32, Op::DsOrRtnB32),
    (d::OP_DS_XOR_RTN_B32, Op::DsXorRtnB32),
    (d::OP_DS_STOREXCHG_RTN_B32, Op::DsStorexchgRtnB32),
    (d::OP_DS_CMPSTORE_RTN_B32, Op::DsCmpstoreRtnB32),
];

const VIMAGE: &[(u32, Op)] = &[
    (d::OP_IMAGE_LOAD, Op::ImageLoad),
    (d::OP_IMAGE_LOAD_MIP, Op::ImageLoadMip),
    (d::OP_IMAGE_STORE, Op::ImageStore),
    (d::OP_IMAGE_GET_RESINFO, Op::ImageGetResinfo),
    (d::OP_IMAGE_ATOMIC_SWAP, Op::ImageAtomicSwap),
    (d::OP_IMAGE_ATOMIC_CMPSWAP, Op::ImageAtomicCmpswap),
    (d::OP_IMAGE_ATOMIC_ADD_UINT, Op::ImageAtomicAddUint),
    (d::OP_IMAGE_ATOMIC_SUB_UINT, Op::ImageAtomicSubUint),
    (d::OP_IMAGE_ATOMIC_MIN_INT, Op::ImageAtomicMinInt),
    (d::OP_IMAGE_ATOMIC_MAX_INT, Op::ImageAtomicMaxInt),
    (d::OP_IMAGE_ATOMIC_MIN_UINT, Op::ImageAtomicMinUint),
    (d::OP_IMAGE_ATOMIC_MAX_UINT, Op::ImageAtomicMaxUint),
    (d::OP_IMAGE_ATOMIC_AND, Op::ImageAtomicAnd),
    (d::OP_IMAGE_ATOMIC_OR, Op::ImageAtomicOr),
    (d::OP_IMAGE_ATOMIC_XOR, Op::ImageAtomicXor),
];

const VSAMPLE: &[(u32, Op)] = &[
    (d::OP_IMAGE_SAMPLE, Op::ImageSample),
    (d::OP_IMAGE_SAMPLE_L, Op::ImageSampleL),
    (d::OP_IMAGE_SAMPLE_LZ, Op::ImageSampleLz),
    (d::OP_IMAGE_SAMPLE_D, Op::ImageSampleD),
    (d::OP_IMAGE_SAMPLE_B, Op::ImageSampleB),
    (d::OP_IMAGE_GET_LOD, Op::ImageGetLod),
    (d::OP_IMAGE_GATHER4_LZ, Op::ImageGather4Lz),
];

const LDSDIR: &[(u32, Op)] = &[
    (d::OP_DS_PARAM_LOAD, Op::LdsParamLoad),
    (d::OP_DS_DIRECT_LOAD, Op::LdsDirectLoad),
];

/// An image instruction's DIM field (llvm's `dim:SQ_RSRC_IMG_*`).
pub const DIM_2D: u8 = 1;
pub const DIM_CUBE: u8 = 3;
pub const DIM_2D_ARRAY: u8 = 5;
pub const DIM_2D_MSAA: u8 = 6;
pub const DIM_2D_MSAA_ARRAY: u8 = 7;

/// DPP16 source marker in VOP1/VOP2 src0 (AMD's XML).
const SRC_DPP16: u32 = 250;

pub const VCC_LO: u8 = 106;
pub const VCC_HI: u8 = 107;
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inst {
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
    pub dpp: bool,
    pub wait_exp: u8,
    pub imm: u16,
    pub mem: Mem,
    pub img: Img,
    pub exp: Exp,
    pub ldsdir: LdsDir,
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
            dpp: false,
            wait_exp: 7,
            imm: 0,
            mem: Mem::default(),
            img: Img::default(),
            exp: Exp::default(),
            ldsdir: LdsDir::default(),
        }
    }
}

fn bits(w: u32, hi: u32, lo: u32) -> u32 {
    (w >> lo) & ((1u32 << (hi - lo + 1)) - 1)
}

fn find(table: &[(u32, Op)], code: u32, enc: &str, pc: usize) -> Result<Op, DecodeError> {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, op)| *op)
        .ok_or_else(|| {
            DecodeError(format!(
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
    fn at(&self, i: usize) -> Result<u32, DecodeError> {
        self.code.get(self.pc + i).copied().ok_or_else(|| {
            DecodeError(format!(
                "instruction at byte {:#x} runs past the code",
                self.pc * 4
            ))
        })
    }

    fn src(&self, code: u32, base: usize, lit: &mut bool) -> Result<Src, DecodeError> {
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
                return Err(DecodeError(format!(
                    "source operand {code} (dpp, aperture or reserved) at byte {:#x}",
                    self.pc * 4
                )));
            }
        })
    }

    fn sdst(&self, code: u32) -> Result<Dst, DecodeError> {
        match code {
            0..=127 => Ok(Dst::Sgpr(code as u8)),
            _ => Err(DecodeError(format!(
                "scalar destination {code} at byte {:#x}",
                self.pc * 4
            ))),
        }
    }
}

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
    let w = Words { code, pc };
    let w0 = w.at(0)?;
    match (w0 >> 23, w0 >> 24, w0 >> 25, w0 >> 26, w0 >> 28, w0 >> 30) {
        (0b1_0111_1101, ..) => sop1(&w, w0),
        (0b1_0111_1110, ..) => sopc(&w, w0),
        (0b1_0111_1111, ..) => sopp(&w, w0),
        (_, 0b1100_1100, ..) => vop3p(&w, w0),
        (_, 0b1100_1101, ..) => vinterp(&w, w0),
        (_, 0b1100_1110, ..) => ldsdir(&w, w0),
        (_, _, 0b011_1111, ..) => vop1(&w, w0),
        (_, _, 0b011_1110, ..) => vopc(&w, w0),
        (_, _, _, 0b11_0101, ..) => vop3(&w, w0),
        (_, _, _, 0b11_1101, ..) => smem(&w, w0),
        (_, _, _, 0b11_1110, ..) => exp(&w, w0),
        (_, _, _, 0b11_0001, ..) => vbuffer(&w, w0),
        (_, 0b1110_1110, ..) => vglobal(&w, w0),
        (_, 0b1110_1101, ..) => vscratch(&w, w0),
        (_, _, _, 0b11_0110, ..) => ds(&w, w0),
        (_, _, _, 0b11_0100, ..) => vimage(&w, w0),
        (_, _, _, 0b11_1001, ..) => vsample(&w, w0),
        (_, _, _, _, 0b1011, _) => sopk(&w, w0),
        (_, _, _, _, _, 0b10) => sop2(&w, w0),
        _ if w0 >> 31 == 0 => vop2(&w, w0),
        _ => Err(DecodeError(format!(
            "unknown encoding {w0:#010x} at byte {:#x}",
            pc * 4
        ))),
    }
}

fn salu(
    w: &Words,
    op: Op,
    base: usize,
    srcs: &[u32],
    dst: Option<u32>,
) -> Result<Inst, DecodeError> {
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

fn sop1(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SOP1, bits(w0, 15, 8), "SOP1", w.pc)?;
    let dst = if matches!(op, Op::SSetpcB64 | Op::SBarrierSignal) {
        None
    } else {
        Some(bits(w0, 22, 16))
    };
    let srcs: &[u32] = if op == Op::SGetpcB64 {
        &[]
    } else {
        &[bits(w0, 7, 0)]
    };
    salu(w, op, 1, srcs, dst)
}

fn sop2(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SOP2, bits(w0, 29, 23), "SOP2", w.pc)?;
    let srcs = [bits(w0, 7, 0), bits(w0, 15, 8)];
    salu(w, op, 1, &srcs, Some(bits(w0, 22, 16)))
}

fn sopc(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SOPC, bits(w0, 22, 16), "SOPC", w.pc)?;
    salu(w, op, 1, &[bits(w0, 7, 0), bits(w0, 15, 8)], None)
}

fn sopk(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SOPK, bits(w0, 27, 23), "SOPK", w.pc)?;
    let mut i = salu(w, op, 1, &[], Some(bits(w0, 22, 16)))?;
    i.imm = w0 as u16;
    Ok(i)
}

fn sopp(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(SOPP, bits(w0, 22, 16), "SOPP", w.pc)?;
    let mut i = Inst::new(op, Unit::Sopp, 1);
    i.imm = w0 as u16;
    Ok(i)
}

fn smem(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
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

fn vop1(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VOP1, bits(w0, 16, 9), "VOP1", w.pc)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 1);
    let src0 = bits(w0, 8, 0);
    if src0 == SRC_DPP16 {
        let w1 = w.at(1)?;
        i.src[0] = Src::Vgpr(bits(w1, 7, 0) as u8);
        i.neg = bits(w1, 20, 20) as u8;
        i.abs = bits(w1, 21, 21) as u8;
        i.dpp = true;
        i.words = 2;
    } else {
        i.src[0] = w.src(src0, 1, &mut lit)?;
        i.words += u8::from(lit);
    }
    let vdst = bits(w0, 24, 17);
    i.dst = if op == Op::VReadfirstlaneB32 {
        w.sdst(vdst)?
    } else {
        Dst::Vgpr(vdst as u8)
    };
    if op == Op::VNop {
        i.dst = Dst::None;
    }
    Ok(i)
}

fn vop2(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VOP2, bits(w0, 30, 25), "VOP2", w.pc)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 1);
    let vdst = bits(w0, 24, 17) as u8;
    let src0 = bits(w0, 8, 0);
    if src0 == SRC_DPP16 {
        let w1 = w.at(1)?;
        i.src[0] = Src::Vgpr(bits(w1, 7, 0) as u8);
        i.neg = (bits(w1, 20, 20) | (bits(w1, 22, 22) << 1)) as u8;
        i.abs = (bits(w1, 21, 21) | (bits(w1, 23, 23) << 1)) as u8;
        i.dpp = true;
        i.words = 2;
    } else {
        i.src[0] = w.src(src0, 1, &mut lit)?;
        i.words += u8::from(lit);
    }
    i.src[1] = Src::Vgpr(bits(w0, 16, 9) as u8);
    i.dst = Dst::Vgpr(vdst);
    i.src[2] = match op {
        Op::VCndmaskB32 | Op::VAddCoCiU32 => Src::Sgpr(VCC_LO),
        Op::VFmacF32 => Src::Vgpr(vdst),
        _ => Src::Inline(128),
    };
    if op == Op::VAddCoCiU32 {
        i.sdst = Dst::Sgpr(VCC_LO);
    }
    Ok(i)
}

fn vopc(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VOPC, bits(w0, 24, 17), "VOPC", w.pc)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 1);
    i.src[0] = w.src(bits(w0, 8, 0), 1, &mut lit)?;
    i.src[1] = Src::Vgpr(bits(w0, 16, 9) as u8);
    i.sdst = Dst::Sgpr(VCC_LO);
    i.words += u8::from(lit);
    Ok(i)
}

fn vop3_op(code: u32, pc: usize) -> Result<(Op, usize), DecodeError> {
    let arity = |op: Op| match op {
        Op::VNop => 0,
        Op::VFmaF32
        | Op::VFmaF64
        | Op::VBfeU32
        | Op::VBfeI32
        | Op::VBfiB32
        | Op::VLshlAddU32
        | Op::VAdd3U32
        | Op::VLshlOrB32
        | Op::VAndOrB32
        | Op::VOr3B32
        | Op::VAddLshlU32
        | Op::VMadU32U24
        | Op::VCndmaskB32
        | Op::VAddCoCiU32 => 3,
        _ => 2,
    };
    let op = match code {
        d::VOP3_FROM_VOPC..d::VOP3_FROM_VOP2 => {
            find(VOPC, code - d::VOP3_FROM_VOPC, "VOP3 (VOPC)", pc)?
        }
        d::VOP3_FROM_VOP2..d::VOP3_FROM_VOP1 => {
            find(VOP2, code - d::VOP3_FROM_VOP2, "VOP3 (VOP2)", pc)?
        }
        d::VOP3_FROM_VOP1..0x200 => {
            let op = find(VOP1, code - d::VOP3_FROM_VOP1, "VOP3 (VOP1)", pc)?;
            return Ok((op, usize::from(op != Op::VNop)));
        }
        _ => match VOP3SD.iter().find(|(c, _)| *c == code) {
            Some(&(_, op)) => op,
            None => find(VOP3, code, "VOP3", pc)?,
        },
    };
    Ok((op, arity(op)))
}

fn vop3(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let (op, n) = vop3_op(bits(w0, 25, 16), w.pc)?;
    let w1 = w.at(1)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 2);
    for (k, s) in i.src.iter_mut().enumerate().take(n) {
        *s = w.src(bits(w1, 9 * k as u32 + 8, 9 * k as u32), 2, &mut lit)?;
    }
    if op == Op::VFmacF32 {
        i.src[2] = Src::Vgpr(bits(w0, 7, 0) as u8);
    }
    i.neg = bits(w1, 31, 29) as u8;
    i.omod = bits(w1, 28, 27) as u8;
    i.clamp = bits(w0, 15, 15) != 0;
    let vdst = bits(w0, 7, 0);
    let sd = op == Op::VAddCoCiU32 || VOP3SD.iter().any(|(_, o)| *o == op);
    if sd {
        i.sdst = w.sdst(bits(w0, 14, 8))?;
    } else {
        i.abs = bits(w0, 10, 8) as u8;
        i.opsel = bits(w0, 14, 11) as u8;
    }
    let cmp = VOPC.iter().any(|(_, o)| *o == op);
    i.dst = match op {
        Op::VNop => Dst::None,
        _ if cmp => Dst::None,
        Op::VReadfirstlaneB32 | Op::VReadlaneB32 => w.sdst(vdst)?,
        _ => Dst::Vgpr(vdst as u8),
    };
    if cmp {
        i.sdst = w.sdst(vdst)?;
    }
    i.words += u8::from(lit);
    Ok(i)
}

fn vop3p(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VOP3P, bits(w0, 22, 16), "VOP3P", w.pc)?;
    let w1 = w.at(1)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 2);
    i.dst = Dst::Vgpr(bits(w0, 7, 0) as u8);
    for (k, s) in i.src.iter_mut().enumerate() {
        *s = w.src(bits(w1, 9 * k as u32 + 8, 9 * k as u32), 2, &mut lit)?;
    }
    i.abs = bits(w0, 10, 8) as u8;
    i.opsel = (bits(w0, 13, 11) | (bits(w1, 28, 27) << 3) | (bits(w0, 14, 14) << 5)) as u8;
    i.neg = bits(w1, 31, 29) as u8;
    i.clamp = bits(w0, 15, 15) != 0;
    i.words += u8::from(lit);
    Ok(i)
}

fn vinterp(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VINTERP, bits(w0, 22, 16), "VINTERP", w.pc)?;
    let w1 = w.at(1)?;
    let mut lit = false;
    let mut i = Inst::new(op, Unit::Valu, 2);
    i.dst = Dst::Vgpr(bits(w0, 7, 0) as u8);
    i.wait_exp = bits(w0, 10, 8) as u8;
    i.opsel = bits(w0, 14, 11) as u8;
    i.clamp = bits(w0, 15, 15) != 0;
    for (k, s) in i.src.iter_mut().enumerate() {
        *s = w.src(bits(w1, 9 * k as u32 + 8, 9 * k as u32), 2, &mut lit)?;
    }
    i.neg = bits(w1, 31, 29) as u8;
    if lit {
        return Err(DecodeError(format!(
            "{} cannot take a literal at byte {:#x}",
            op.name(),
            w.pc * 4
        )));
    }
    Ok(i)
}

fn ldsdir(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(LDSDIR, bits(w0, 21, 20), "LDSDIR", w.pc)?;
    let mut i = Inst::new(op, Unit::LdsDir, 1);
    i.dst = Dst::Vgpr(bits(w0, 7, 0) as u8);
    i.ldsdir = LdsDir {
        wait_vdst: bits(w0, 19, 16) as u8,
        wait_vsrc: bits(w0, 23, 23) != 0,
        attr: bits(w0, 15, 10) as u8,
        chan: bits(w0, 9, 8) as u8,
    };
    Ok(i)
}

fn exp(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let w1 = w.at(1)?;
    let mut i = Inst::new(Op::Exp, Unit::Export, 2);
    i.exp = self::Exp {
        target: bits(w0, 9, 4) as u8,
        vsrc: [
            bits(w1, 7, 0) as u8,
            bits(w1, 15, 8) as u8,
            bits(w1, 23, 16) as u8,
            bits(w1, 31, 24) as u8,
        ],
        en: bits(w0, 3, 0) as u8,
        done: bits(w0, 11, 11) != 0,
        row_en: bits(w0, 13, 13) != 0,
    };
    Ok(i)
}

pub fn data_dwords(op: Op) -> u8 {
    match op {
        Op::SLoadB32
        | Op::SLoadU8
        | Op::SLoadU16
        | Op::SBufferLoadB32
        | Op::SBufferLoadU8
        | Op::SBufferLoadU16
        | Op::BufferLoadB32
        | Op::BufferStoreB32
        | Op::BufferLoadU8
        | Op::BufferStoreB8
        | Op::BufferLoadU16
        | Op::BufferStoreB16
        | Op::BufferLoadFormatX
        | Op::GlobalLoadB32
        | Op::GlobalStoreB32
        | Op::GlobalLoadU8
        | Op::GlobalStoreB8
        | Op::GlobalLoadU16
        | Op::GlobalStoreB16
        | Op::ScratchLoadB32
        | Op::ScratchStoreB32
        | Op::ScratchLoadU8
        | Op::ScratchStoreB8
        | Op::ScratchLoadU16
        | Op::ScratchStoreB16
        | Op::DsLoadB32
        | Op::DsStoreB32
        | Op::DsLoadU8
        | Op::DsLoadU16
        | Op::DsStoreB8
        | Op::DsStoreB16
        | Op::DsBpermuteB32 => 1,
        Op::SLoadB64
        | Op::SBufferLoadB64
        | Op::BufferLoadB64
        | Op::BufferStoreB64
        | Op::BufferLoadFormatXy
        | Op::BufferAtomicCmpswapB32
        | Op::GlobalAtomicCmpswapB32
        | Op::GlobalLoadB64
        | Op::GlobalStoreB64
        | Op::GlobalAtomicOrderedAddB64
        | Op::ScratchLoadB64
        | Op::ScratchStoreB64
        | Op::DsLoadB64
        | Op::DsStoreB64 => 2,
        Op::SLoadB96
        | Op::SBufferLoadB96
        | Op::BufferLoadB96
        | Op::BufferStoreB96
        | Op::BufferLoadFormatXyz
        | Op::GlobalLoadB96
        | Op::GlobalStoreB96
        | Op::ScratchLoadB96
        | Op::ScratchStoreB96
        | Op::DsLoadB96
        | Op::DsStoreB96 => 3,
        Op::SLoadB128
        | Op::SBufferLoadB128
        | Op::BufferLoadB128
        | Op::BufferStoreB128
        | Op::BufferLoadFormatXyzw
        | Op::BufferStoreFormatXyzw
        | Op::GlobalLoadB128
        | Op::GlobalStoreB128
        | Op::ScratchLoadB128
        | Op::ScratchStoreB128
        | Op::DsLoadB128
        | Op::DsStoreB128 => 4,
        Op::SLoadB256 | Op::SBufferLoadB256 => 8,
        Op::SLoadB512 | Op::SBufferLoadB512 => 16,
        op if is_buffer_atomic(op) || is_global_atomic(op) || is_ds_atomic(op) => 1,
        _ => 0,
    }
}

/// The dwords an instruction writes to its destination: those of its data,
/// but for a global compare and swap, which takes two and returns one.
pub fn returned_dwords(op: Op) -> u8 {
    match op {
        Op::GlobalAtomicCmpswapB32 => 1,
        op => data_dwords(op),
    }
}

pub fn image_data_dwords(op: Op, img: Img, is_store: bool) -> u8 {
    let comps = if op == Op::ImageGather4Lz {
        4
    } else {
        img.dmask.count_ones() as usize
    };
    let dwords = if img.d16 { comps.div_ceil(2) } else { comps };
    (dwords + usize::from(!is_store && img.tfe)) as u8
}

pub fn is_smem_buffer(op: Op) -> bool {
    matches!(
        op,
        Op::SBufferLoadB32
            | Op::SBufferLoadB64
            | Op::SBufferLoadB96
            | Op::SBufferLoadB128
            | Op::SBufferLoadB256
            | Op::SBufferLoadB512
            | Op::SBufferLoadU8
            | Op::SBufferLoadU16
    )
}

pub fn is_buffer_store(op: Op) -> bool {
    matches!(
        op,
        Op::BufferStoreB32
            | Op::BufferStoreB64
            | Op::BufferStoreB96
            | Op::BufferStoreB128
            | Op::BufferStoreB8
            | Op::BufferStoreB16
            | Op::BufferStoreFormatXyzw
    )
}

pub fn is_image_atomic(op: Op) -> bool {
    matches!(
        op,
        Op::ImageAtomicSwap
            | Op::ImageAtomicCmpswap
            | Op::ImageAtomicAddUint
            | Op::ImageAtomicSubUint
            | Op::ImageAtomicMinInt
            | Op::ImageAtomicMaxInt
            | Op::ImageAtomicMinUint
            | Op::ImageAtomicMaxUint
            | Op::ImageAtomicAnd
            | Op::ImageAtomicOr
            | Op::ImageAtomicXor
    )
}

pub fn image_reads_data(op: Op) -> bool {
    op == Op::ImageStore || is_image_atomic(op)
}

pub fn image_returns_nothing(inst: &Inst) -> bool {
    inst.op == Op::ImageStore || (is_image_atomic(inst.op) && inst.dst == Dst::None)
}

pub fn is_image_sample(op: Op) -> bool {
    matches!(
        op,
        Op::ImageSample
            | Op::ImageSampleL
            | Op::ImageSampleLz
            | Op::ImageSampleD
            | Op::ImageSampleB
            | Op::ImageGetLod
            | Op::ImageGather4Lz
    )
}

pub fn is_trans(op: Op) -> bool {
    matches!(
        op,
        Op::VExpF32
            | Op::VLogF32
            | Op::VRcpF32
            | Op::VRsqF32
            | Op::VSqrtF32
            | Op::VSinF32
            | Op::VCosF32
    )
}

pub fn is_buffer_atomic(op: Op) -> bool {
    matches!(
        op,
        Op::BufferAtomicSwapB32
            | Op::BufferAtomicCmpswapB32
            | Op::BufferAtomicAddU32
            | Op::BufferAtomicSubU32
            | Op::BufferAtomicMinI32
            | Op::BufferAtomicMaxI32
            | Op::BufferAtomicMinU32
            | Op::BufferAtomicMaxU32
            | Op::BufferAtomicAndB32
            | Op::BufferAtomicOrB32
            | Op::BufferAtomicXorB32
    )
}

/// The global atomics on one dword, which do to it what the buffer atomic
/// of the same name does.
pub fn is_global_atomic(op: Op) -> bool {
    matches!(
        op,
        Op::GlobalAtomicSwapB32
            | Op::GlobalAtomicCmpswapB32
            | Op::GlobalAtomicAddU32
            | Op::GlobalAtomicSubU32
            | Op::GlobalAtomicMinI32
            | Op::GlobalAtomicMaxI32
            | Op::GlobalAtomicMinU32
            | Op::GlobalAtomicMaxU32
            | Op::GlobalAtomicAndB32
            | Op::GlobalAtomicOrB32
            | Op::GlobalAtomicXorB32
    )
}

pub fn is_ds_store(op: Op) -> bool {
    matches!(
        op,
        Op::DsStoreB8
            | Op::DsStoreB16
            | Op::DsStoreB32
            | Op::DsStoreB64
            | Op::DsStoreB96
            | Op::DsStoreB128
    )
}

pub fn ds_reads_data(op: Op) -> bool {
    is_ds_store(op) || is_ds_atomic(op) || op == Op::DsBpermuteB32
}

pub fn is_ds_atomic(op: Op) -> bool {
    matches!(
        op,
        Op::DsAddRtnU32
            | Op::DsSubRtnU32
            | Op::DsMinRtnI32
            | Op::DsMaxRtnI32
            | Op::DsMinRtnU32
            | Op::DsMaxRtnU32
            | Op::DsAndRtnB32
            | Op::DsOrRtnB32
            | Op::DsXorRtnB32
            | Op::DsStorexchgRtnB32
            | Op::DsCmpstoreRtnB32
    )
}

fn vbuffer(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VBUFFER, bits(w0, 21, 14), "VBUFFER", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let mut i = Inst::new(op, Unit::Buffer, 3);
    i.mem = Mem {
        base: bits(w1, 17, 9) as u8,
        soffset: bits(w0, 6, 0) as u8,
        vaddr: bits(w2, 7, 0) as u8,
        data: bits(w1, 7, 0) as u8,
        data1: 0,
        offset: bits(w2, 31, 8),
        offen: bits(w1, 30, 30) != 0,
        idxen: bits(w1, 31, 31) != 0,
        tfe: bits(w0, 22, 22) != 0,
    };
    if is_buffer_atomic(op) && bits(w1, 20, 20) != 0 {
        i.dst = Dst::Vgpr(bits(w1, 7, 0) as u8);
    }
    Ok(i)
}

pub fn is_global_load(op: Op) -> bool {
    matches!(
        op,
        Op::GlobalLoadB32
            | Op::GlobalLoadB64
            | Op::GlobalLoadB96
            | Op::GlobalLoadB128
            | Op::GlobalLoadU8
            | Op::GlobalLoadU16
    )
}

pub fn is_global_store(op: Op) -> bool {
    matches!(
        op,
        Op::GlobalStoreB32
            | Op::GlobalStoreB64
            | Op::GlobalStoreB96
            | Op::GlobalStoreB128
            | Op::GlobalStoreB8
            | Op::GlobalStoreB16
    )
}

fn vglobal(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VGLOBAL, bits(w0, 21, 14), "VGLOBAL", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let mut i = Inst::new(op, Unit::Global, 3);
    i.mem = Mem {
        base: bits(w0, 6, 0) as u8,
        soffset: NULL,
        vaddr: bits(w2, 7, 0) as u8,
        data: bits(w1, 30, 23) as u8,
        offset: ((w2 as i32) >> 8) as u32,
        ..Mem::default()
    };
    // Loads always write vdst; atomics return when TH_ATOMIC_RETURN is set.
    if is_global_load(op) || (!is_global_store(op) && bits(w1, 20, 20) != 0) {
        i.dst = Dst::Vgpr(bits(w1, 7, 0) as u8);
    }
    Ok(i)
}

pub fn is_scratch_load(op: Op) -> bool {
    matches!(
        op,
        Op::ScratchLoadB32
            | Op::ScratchLoadB64
            | Op::ScratchLoadB96
            | Op::ScratchLoadB128
            | Op::ScratchLoadU8
            | Op::ScratchLoadU16
    )
}

pub fn is_scratch_store(op: Op) -> bool {
    matches!(
        op,
        Op::ScratchStoreB32
            | Op::ScratchStoreB64
            | Op::ScratchStoreB96
            | Op::ScratchStoreB128
            | Op::ScratchStoreB8
            | Op::ScratchStoreB16
    )
}

fn vscratch(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VSCRATCH, bits(w0, 21, 14), "VSCRATCH", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let mut i = Inst::new(op, Unit::Scratch, 3);
    i.mem = Mem {
        base: bits(w0, 6, 0) as u8,
        soffset: NULL,
        vaddr: bits(w2, 7, 0) as u8,
        data: bits(w1, 30, 23) as u8,
        offset: ((w2 as i32) >> 8) as u32,
        offen: bits(w1, 17, 17) != 0,
        ..Mem::default()
    };
    if is_scratch_load(op) {
        i.dst = Dst::Vgpr(bits(w1, 7, 0) as u8);
    }
    Ok(i)
}

fn ds(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(DS, bits(w0, 25, 18), "DS", w.pc)?;
    let w1 = w.at(1)?;
    let mut i = Inst::new(op, Unit::Lds, 2);
    i.mem = Mem {
        base: bits(w1, 7, 0) as u8,
        data: bits(w1, 15, 8) as u8,
        data1: bits(w1, 23, 16) as u8,
        offset: bits(w0, 15, 0),
        ..Mem::default()
    };
    i.dst = Dst::Vgpr(bits(w1, 31, 24) as u8);
    Ok(i)
}

fn vimage(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VIMAGE, bits(w0, 21, 14), "VIMAGE", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let mut i = Inst::new(op, Unit::Image, 3);
    i.img = Img {
        rsrc: bits(w1, 17, 9) as u8,
        samp: 0,
        addr: [
            w2 as u8,
            (w2 >> 8) as u8,
            (w2 >> 16) as u8,
            (w2 >> 24) as u8,
            (w1 >> 24) as u8,
        ],
        data: w1 as u8,
        dmask: bits(w0, 25, 22) as u8,
        dim: bits(w0, 2, 0) as u8,
        r128: bits(w0, 4, 4) != 0,
        d16: bits(w0, 5, 5) != 0,
        a16: bits(w0, 6, 6) != 0,
        tfe: bits(w1, 23, 23) != 0,
        lwe: false,
        unrm: false,
    };
    if is_image_atomic(op) && bits(w1, 20, 20) != 0 {
        i.dst = Dst::Vgpr(w1 as u8);
    }
    Ok(i)
}

fn vsample(w: &Words, w0: u32) -> Result<Inst, DecodeError> {
    let op = find(VSAMPLE, bits(w0, 21, 14), "VSAMPLE", w.pc)?;
    let (w1, w2) = (w.at(1)?, w.at(2)?);
    let mut i = Inst::new(op, Unit::Image, 3);
    i.img = Img {
        rsrc: bits(w1, 17, 9) as u8,
        samp: bits(w1, 31, 23) as u8,
        addr: [
            w2 as u8,
            (w2 >> 8) as u8,
            (w2 >> 16) as u8,
            (w2 >> 24) as u8,
            0,
        ],
        data: w1 as u8,
        dmask: bits(w0, 25, 22) as u8,
        dim: bits(w0, 2, 0) as u8,
        r128: bits(w0, 4, 4) != 0,
        d16: bits(w0, 5, 5) != 0,
        a16: bits(w0, 6, 6) != 0,
        tfe: bits(w0, 3, 3) != 0,
        lwe: bits(w1, 8, 8) != 0,
        unrm: bits(w0, 13, 13) != 0,
    };
    Ok(i)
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

fn branch_target_pc(pc: usize, imm: u16) -> Option<usize> {
    let target = (pc as isize)
        .checked_add(1)?
        .checked_add(isize::from(imm as i16))?;
    usize::try_from(target).ok()
}

fn is_cond_branch(op: Op) -> bool {
    matches!(
        op,
        Op::SCbranchScc0
            | Op::SCbranchScc1
            | Op::SCbranchVccz
            | Op::SCbranchVccnz
            | Op::SCbranchExecz
            | Op::SCbranchExecnz
    )
}

fn is_terminator(op: Op) -> bool {
    op == Op::SBranch
        || is_cond_branch(op)
        || matches!(op, Op::SEndpgm | Op::SSetpcB64 | Op::SCodeEnd)
}

/// Decode all executable GFX12 words and reconstruct the machine CFG and RPO
/// traversal order of reachable blocks from word 0.
pub(crate) fn build_cfg(code: &[u32]) -> Result<MachineCfg, DecodeError> {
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
        if op == Op::SBranch || is_cond_branch(op) {
            let target_pc = branch_target_pc(di.pc, di.inst.imm).ok_or_else(|| {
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
        if is_terminator(op) && idx + 1 < insts.len() {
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
            let target_pc = branch_target_pc(last.pc, last.inst.imm).unwrap_or(0);
            let target_idx = word_to_idx[target_pc].unwrap_or(0);
            blk.succs.push(idx_to_block[target_idx]);
        } else if is_cond_branch(op) {
            let target_pc = branch_target_pc(last.pc, last.inst.imm).unwrap_or(0);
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
    match op {
        Op::ImageGetResinfo => 1,
        Op::ImageLoadMip | Op::ImageSampleL | Op::ImageSampleB => base + 1,
        Op::ImageSampleD => {
            let deriv_dims = match dim {
                0 | 4 => 1,
                1 | 5 => 2,
                _ => 3,
            };
            base + 2 * deriv_dims
        }
        _ => base,
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::String;
    use alloc::vec;
    use alloc::vec::Vec;

    use super::*;
    use crate::tests::{assemble, assemble_at, disassemble_at};

    fn data(file: char, op: Op) -> String {
        let n = data_dwords(op);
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
        let (result, source) = op.valu_dwords_in(WaveSize::W32);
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
            | Op::VCvtPknormU16F32
            | Op::VCvtPknormI16F32
            | Op::VCvtPkU16U32
            | Op::VCvtPkI16I32 => {
                vec![format!("{n} v5, v7, s9")]
            }
            Op::VAddCoU32 | Op::VSubCoU32 => vec![format!("{n} v5, s7, v9, 64")],
            Op::VLdexpF32 | Op::VLdexpF64 => vec![format!("{n} {v5}, {v7}, {}", s(9, 1))],
            Op::VCvtF16F32 => vec![format!("{n}_e32 v5.l, v7"), format!("{n}_e64 v5.l, s7")],
            Op::VCvtF32F16 => vec![format!("{n}_e32 v5, v7.l"), format!("{n}_e64 v5, s7")],
            Op::VInterpP10F32 | Op::VInterpP2F32 => vec![format!("{n} v5, v7, v9, v11 wait_exp:2")],
            Op::VDot4I32Iu8 => vec![format!("{n} v5, v7, v9, v11 neg_lo:[1,0,0]")],
            Op::VDot4U32U8 => vec![format!("{n} v5, v7, v9, v11")],
            Op::VFmaMixF32 => vec![format!(
                "{n} v5, v7, v9, v11 op_sel:[1,0,0] op_sel_hi:[1,1,0]"
            )],
            Op::VWmmaF32F16 => vec![format!("{n} {v5}, {v7}, {v9}, {v11}")],
            Op::VWmmaI32Iu8 => vec![format!("{n} {v5}, {v7}, {v9}, {v11} neg_lo:[1,0,0]")],
            _ if VOP1.iter().any(|t| t.1 == op) => {
                vec![
                    format!("{n}_e32 {v5}, {v7}"),
                    format!("{n}_e64 {v5}, {}", s(7, 0)),
                ]
            }
            _ if VOP2.iter().any(|t| t.1 == op) => {
                vec![
                    format!("{n}_e32 {v5}, {v7}, {v9}"),
                    format!("{n}_e64 {v5}, {}, {v9}", s(7, 0)),
                ]
            }
            _ if VOPC.iter().any(|t| t.1 == op) => {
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
        let (result, source) = op.salu_dwords();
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
            _ if is_image_atomic(op) => vec![
                format!("{n} v4, [v1, v2, v3], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D_ARRAY"),
                format!(
                    "{n} v4, [v1, v2], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D th:TH_ATOMIC_RETURN"
                ),
            ],
            Op::ImageSample => one(format!(
                "{n} v[4:7], [v1, v2], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageSampleL => one(format!(
                "{n} v[4:7], [v1, v2, v3], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageSampleLz => one(format!(
                "{n} v[4:7], [v1, v2, v3], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D_ARRAY"
            )),
            Op::ImageSampleB => one(format!(
                "{n} v[4:7], [v1, v2, v3], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageGetLod => one(format!(
                "{n} v[4:5], [v1, v2], s[8:15], s[16:19] dmask:0x3 dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageGather4Lz => one(format!(
                "{n} v[4:7], [v1, v2], s[8:15], s[16:19] dmask:0x1 dim:SQ_RSRC_IMG_2D"
            )),
            Op::ImageSampleD => one(format!(
                "{n} v[4:7], [v1, v2, v3, v[10:12]], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D"
            )),
            Op::LdsParamLoad => {
                one("ds_param_load v5, attr2.y wait_va_vdst:3 wait_vm_vsrc:0".into())
            }
            Op::LdsDirectLoad => one("ds_direct_load v5 wait_va_vdst:1 wait_vm_vsrc:0".into()),
            Op::Exp => one("export mrt0, v1, v2, v3, v4 done".into()),
            _ if SOP1.iter().any(|t| t.1 == op) => one(format!("{n} {s4}, {s6}")),
            _ if SOP2.iter().any(|t| t.1 == op) => one(format!("{n} {s4}, {s6}, 0x12345")),
            _ if SOPK.iter().any(|t| t.1 == op) => one(format!("{n} s5, 0x1234")),
            _ if SOPC.iter().any(|t| t.1 == op) => one(format!("{n} {s6}, 17")),
            _ if SOPP.iter().any(|t| t.1 == op) => one(sopp_sample(op)),
            _ if SMEM.iter().any(|t| t.1 == op) => {
                let base = if is_smem_buffer(op) {
                    "s[4:7]"
                } else {
                    "s[2:3]"
                };
                one(format!("{n} {}, {base}, 0x10", data('s', op)))
            }
            _ if is_global_load(op) => one(format!("{n} {}, v[2:3], off offset:16", data('v', op))),
            _ if is_global_store(op) => {
                one(format!("{n} v[2:3], {}, off offset:16", data('v', op)))
            }
            _ if is_scratch_load(op) => vec![
                format!("{n} {}, off, off offset:16", data('v', op)),
                format!("{n} {}, v7, s9 offset:-16", data('v', op)),
            ],
            _ if is_scratch_store(op) => vec![
                format!("{n} off, {}, off offset:16", data('v', op)),
                format!("{n} v7, {}, s9 offset:-16", data('v', op)),
            ],
            Op::GlobalAtomicCmpswapB32 => one(format!(
                "{n} v9, v[2:3], v[4:5], off offset:16 th:TH_ATOMIC_RETURN"
            )),
            _ if is_global_atomic(op) => vec![
                format!("{n} v7, v5, s[8:9] offset:-4"),
                format!("{n} v9, v[2:3], v5, off th:TH_ATOMIC_RETURN"),
            ],
            Op::GlobalAtomicOrderedAddB64 => one(format!(
                "{n} v[2:3], v7, v[4:5], s[8:9] th:TH_ATOMIC_RETURN"
            )),
            _ if VBUFFER.iter().any(|t| t.1 == op) => one(format!(
                "{n} {}, v7, s[8:11], s3 offen offset:12",
                data('v', op)
            )),
            _ if n.starts_with("ds_load") => one(format!("{n} {}, v7 offset:16", data('v', op))),
            _ if n.starts_with("ds_store_") => one(format!("{n} v7, {} offset:16", data('v', op))),
            Op::DsCmpstoreRtnB32 => one(format!("{n} v5, v7, v6, v8 offset:16")),
            _ if ds_reads_data(op) => one(format!("{n} v5, v7, v6 offset:16")),
            _ => valu_sample(op),
        }
    }

    fn samples() -> Vec<(Op, String)> {
        [
            SOP1, SOP2, SOPK, SOPC, SOPP, SMEM, VOP1, VOP2, VOP3, VOP3SD, VOPC, VINTERP, VBUFFER,
            VGLOBAL, DS, VIMAGE, VSAMPLE, LDSDIR,
        ]
        .iter()
        .flat_map(|t| t.iter())
        .flat_map(|&(_, op)| sample(op).into_iter().map(move |s| (op, s)))
        .chain(sample(Op::Exp).into_iter().map(|s| (Op::Exp, s)))
        .collect()
    }

    fn decode_all(words: &[u32]) -> Vec<Inst> {
        let each = insts(words).map(|r| r.unwrap_or_else(|e| panic!("{e}")).1);
        each.collect()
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
                Op::VWmmaF32F16,
                [
                    "v_wmma_f32_16x16x16_f16 v[16:23], v[4:7], v[8:11], v[16:23]",
                    "v_wmma_f32_16x16x16_f16 v[16:19], v[4:5], v[8:9], v[16:19]",
                ],
            ),
            (
                Op::VWmmaI32Iu8,
                [
                    "v_wmma_i32_16x16x16_iu8 v[16:23], v[4:5], v[8:9], v[16:23] neg_lo:[0,1,0]",
                    "v_wmma_i32_16x16x16_iu8 v[16:19], v4, v8, v[16:19] neg_lo:[0,1,0]",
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
                let (result, [a, b, acc]) = op.valu_dwords_in(wave);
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
