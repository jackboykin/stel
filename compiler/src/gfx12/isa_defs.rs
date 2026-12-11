//! GFX12 ISA opcodes, under the encoding each is emitted in, and where VOP3
//! places a VOP1, VOP2 or VOPC opcode.
//!
//! Generated mechanically from AMD's machine-readable GPU ISA, release 2026-08-06
//! (`https://gpuopen.com/download/AMD_GPU_MR_ISA_XML_2026_08_06.zip`), `amdgpu_isa_rdna4.xml`, by `tools/extract-isa/extract.py`.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

// ENC_SOP1
pub const OP_S_MOV_B32: u32 = 0x000;
pub const OP_S_MOV_B64: u32 = 0x001;
pub const OP_S_NOT_B32: u32 = 0x01e;
pub const OP_S_NOT_B64: u32 = 0x01f;
pub const OP_S_ABS_I32: u32 = 0x015;
pub const OP_S_AND_SAVEEXEC_B32: u32 = 0x020;
pub const OP_S_WQM_B32: u32 = 0x01c;
pub const OP_S_OR_SAVEEXEC_B32: u32 = 0x022;
pub const OP_S_XOR_SAVEEXEC_B32: u32 = 0x024;
pub const OP_S_AND_NOT1_SAVEEXEC_B32: u32 = 0x030;
pub const OP_S_AND_NOT1_WREXEC_B32: u32 = 0x036;
pub const OP_S_BARRIER_SIGNAL: u32 = 0x04e;
pub const OP_S_GETPC_B64: u32 = 0x047;
pub const OP_S_SETPC_B64: u32 = 0x048;
pub const OP_S_CTZ_I32_B32: u32 = 0x008;
pub const OP_S_CLZ_I32_U32: u32 = 0x00a;
pub const OP_S_BCNT1_I32_B32: u32 = 0x018;
pub const OP_S_SEXT_I32_I16: u32 = 0x00f;
// ENC_SOP2
pub const OP_S_ADD_CO_U32: u32 = 0x000;
pub const OP_S_SUB_CO_U32: u32 = 0x001;
pub const OP_S_ADD_CO_I32: u32 = 0x002;
pub const OP_S_SUB_CO_I32: u32 = 0x003;
pub const OP_S_ADD_CO_CI_U32: u32 = 0x004;
pub const OP_S_SUB_CO_CI_U32: u32 = 0x005;
pub const OP_S_MIN_I32: u32 = 0x012;
pub const OP_S_MIN_U32: u32 = 0x013;
pub const OP_S_MAX_I32: u32 = 0x014;
pub const OP_S_MAX_U32: u32 = 0x015;
pub const OP_S_CSELECT_B32: u32 = 0x030;
pub const OP_S_AND_B32: u32 = 0x016;
pub const OP_S_OR_B32: u32 = 0x018;
pub const OP_S_XOR_B32: u32 = 0x01a;
pub const OP_S_AND_NOT1_B32: u32 = 0x022;
pub const OP_S_OR_NOT1_B32: u32 = 0x024;
pub const OP_S_LSHL_B32: u32 = 0x008;
pub const OP_S_LSHR_B32: u32 = 0x00a;
pub const OP_S_ASHR_I32: u32 = 0x00c;
pub const OP_S_BFE_U32: u32 = 0x026;
pub const OP_S_BFE_I32: u32 = 0x027;
pub const OP_S_MUL_I32: u32 = 0x02c;
pub const OP_S_MUL_HI_U32: u32 = 0x02d;
pub const OP_S_MUL_HI_I32: u32 = 0x02e;
// ENC_SOPK
pub const OP_S_MOVK_I32: u32 = 0x000;
pub const OP_S_ADDK_CO_I32: u32 = 0x00f;
pub const OP_S_MULK_I32: u32 = 0x010;
// ENC_SOPC
pub const OP_S_CMP_EQ_I32: u32 = 0x000;
pub const OP_S_CMP_LG_I32: u32 = 0x001;
pub const OP_S_CMP_GT_I32: u32 = 0x002;
pub const OP_S_CMP_GE_I32: u32 = 0x003;
pub const OP_S_CMP_LT_I32: u32 = 0x004;
pub const OP_S_CMP_LE_I32: u32 = 0x005;
pub const OP_S_CMP_EQ_U32: u32 = 0x006;
pub const OP_S_CMP_LG_U32: u32 = 0x007;
pub const OP_S_CMP_GT_U32: u32 = 0x008;
pub const OP_S_CMP_GE_U32: u32 = 0x009;
pub const OP_S_CMP_LT_U32: u32 = 0x00a;
pub const OP_S_CMP_LE_U32: u32 = 0x00b;
// ENC_SOPP
pub const OP_S_NOP: u32 = 0x000;
pub const OP_S_ENDPGM: u32 = 0x030;
pub const OP_S_CODE_END: u32 = 0x01f;
pub const OP_S_BRANCH: u32 = 0x020;
pub const OP_S_CBRANCH_SCC0: u32 = 0x021;
pub const OP_S_CBRANCH_SCC1: u32 = 0x022;
pub const OP_S_CBRANCH_VCCZ: u32 = 0x023;
pub const OP_S_CBRANCH_VCCNZ: u32 = 0x024;
pub const OP_S_CBRANCH_EXECZ: u32 = 0x025;
pub const OP_S_CBRANCH_EXECNZ: u32 = 0x026;
pub const OP_S_WAIT_LOADCNT: u32 = 0x040;
pub const OP_S_WAIT_STORECNT: u32 = 0x041;
pub const OP_S_WAIT_SAMPLECNT: u32 = 0x042;
pub const OP_S_WAIT_BVHCNT: u32 = 0x043;
pub const OP_S_WAIT_EXPCNT: u32 = 0x044;
pub const OP_S_WAIT_DSCNT: u32 = 0x046;
pub const OP_S_WAIT_KMCNT: u32 = 0x047;
pub const OP_S_WAIT_LOADCNT_DSCNT: u32 = 0x048;
pub const OP_S_WAIT_STORECNT_DSCNT: u32 = 0x049;
pub const OP_S_WAIT_IDLE: u32 = 0x00a;
pub const OP_S_WAIT_ALU: u32 = 0x008;
pub const OP_S_BARRIER_WAIT: u32 = 0x014;
pub const OP_S_SENDMSG: u32 = 0x036;
pub const OP_S_CLAUSE: u32 = 0x005;
pub const OP_S_DELAY_ALU: u32 = 0x007;
// ENC_SMEM
pub const OP_S_LOAD_B32: u32 = 0x000;
pub const OP_S_LOAD_B64: u32 = 0x001;
pub const OP_S_LOAD_B128: u32 = 0x002;
pub const OP_S_LOAD_B256: u32 = 0x003;
pub const OP_S_LOAD_B96: u32 = 0x005;
pub const OP_S_LOAD_B512: u32 = 0x004;
// ENC_VOP1
pub const OP_V_NOP: u32 = 0x000;
pub const OP_V_MOV_B32: u32 = 0x001;
pub const OP_V_READFIRSTLANE_B32: u32 = 0x002;
pub const OP_V_CVT_F32_I32: u32 = 0x005;
pub const OP_V_CVT_F32_U32: u32 = 0x006;
pub const OP_V_CVT_U32_F32: u32 = 0x007;
pub const OP_V_CVT_I32_F32: u32 = 0x008;
pub const OP_V_CVT_F16_F32: u32 = 0x00a;
pub const OP_V_CVT_F32_F16: u32 = 0x00b;
pub const OP_V_TRUNC_F32: u32 = 0x021;
pub const OP_V_CEIL_F32: u32 = 0x022;
pub const OP_V_RNDNE_F32: u32 = 0x023;
pub const OP_V_FLOOR_F32: u32 = 0x024;
pub const OP_V_EXP_F32: u32 = 0x025;
pub const OP_V_LOG_F32: u32 = 0x027;
pub const OP_V_RCP_F32: u32 = 0x02a;
pub const OP_V_RSQ_F32: u32 = 0x02e;
pub const OP_V_SQRT_F32: u32 = 0x033;
pub const OP_V_SIN_F32: u32 = 0x035;
pub const OP_V_COS_F32: u32 = 0x036;
pub const OP_V_NOT_B32: u32 = 0x037;
pub const OP_V_CLZ_I32_U32: u32 = 0x039;
pub const OP_V_CTZ_I32_B32: u32 = 0x03a;
// ENC_VOP2
pub const OP_V_CNDMASK_B32: u32 = 0x001;
pub const OP_V_ADD_F32: u32 = 0x003;
pub const OP_V_SUB_F32: u32 = 0x004;
pub const OP_V_SUBREV_F32: u32 = 0x005;
pub const OP_V_MUL_F32: u32 = 0x008;
pub const OP_V_FMAC_F32: u32 = 0x02b;
pub const OP_V_MIN_NUM_F32: u32 = 0x015;
pub const OP_V_MAX_NUM_F32: u32 = 0x016;
pub const OP_V_MIN_I32: u32 = 0x011;
pub const OP_V_MAX_I32: u32 = 0x012;
pub const OP_V_MIN_U32: u32 = 0x013;
pub const OP_V_MAX_U32: u32 = 0x014;
pub const OP_V_LSHLREV_B32: u32 = 0x018;
pub const OP_V_LSHRREV_B32: u32 = 0x019;
pub const OP_V_ASHRREV_I32: u32 = 0x01a;
pub const OP_V_AND_B32: u32 = 0x01b;
pub const OP_V_OR_B32: u32 = 0x01c;
pub const OP_V_XOR_B32: u32 = 0x01d;
pub const OP_V_ADD_NC_U32: u32 = 0x025;
pub const OP_V_SUB_NC_U32: u32 = 0x026;
pub const OP_V_SUBREV_NC_U32: u32 = 0x027;
pub const OP_V_CVT_PK_RTZ_F16_F32: u32 = 0x02f;
// ENC_VOP3
pub const OP_V_FMA_F32: u32 = 0x213;
pub const OP_V_BFE_U32: u32 = 0x210;
pub const OP_V_BFE_I32: u32 = 0x211;
pub const OP_V_BFI_B32: u32 = 0x212;
pub const OP_V_MUL_LO_U32: u32 = 0x32c;
pub const OP_V_MUL_HI_U32: u32 = 0x32d;
pub const OP_V_MUL_HI_I32: u32 = 0x32e;
pub const OP_V_LSHL_ADD_U32: u32 = 0x246;
pub const OP_V_ADD3_U32: u32 = 0x255;
pub const OP_V_BCNT_U32_B32: u32 = 0x31e;
pub const OP_V_MBCNT_LO_U32_B32: u32 = 0x31f;
pub const OP_V_CVT_PK_NORM_U16_F32: u32 = 0x322;
pub const OP_V_CVT_PK_NORM_I16_F32: u32 = 0x321;
pub const OP_V_CVT_PK_U16_U32: u32 = 0x323;
pub const OP_V_CVT_PK_I16_I32: u32 = 0x324;
pub const OP_V_READLANE_B32: u32 = 0x360;
// VOP3_SDST_ENC
pub const OP_V_ADD_CO_U32: u32 = 0x300;
pub const OP_V_SUB_CO_U32: u32 = 0x301;
// ENC_VOP3P
pub const OP_V_WMMA_F32_16X16X16_F16: u32 = 0x040;
pub const OP_V_WMMA_F32_16X16X16_BF16: u32 = 0x041;
// ENC_VOPC
pub const OP_V_CMP_EQ_I32: u32 = 0x042;
pub const OP_V_CMP_NE_I32: u32 = 0x045;
pub const OP_V_CMP_LT_I32: u32 = 0x041;
pub const OP_V_CMP_LE_I32: u32 = 0x043;
pub const OP_V_CMP_GT_I32: u32 = 0x044;
pub const OP_V_CMP_GE_I32: u32 = 0x046;
pub const OP_V_CMP_EQ_U32: u32 = 0x04a;
pub const OP_V_CMP_NE_U32: u32 = 0x04d;
pub const OP_V_CMP_LT_U32: u32 = 0x049;
pub const OP_V_CMP_LE_U32: u32 = 0x04b;
pub const OP_V_CMP_GT_U32: u32 = 0x04c;
pub const OP_V_CMP_GE_U32: u32 = 0x04e;
pub const OP_V_CMP_EQ_F32: u32 = 0x012;
pub const OP_V_CMP_LG_F32: u32 = 0x015;
pub const OP_V_CMP_LT_F32: u32 = 0x011;
pub const OP_V_CMP_LE_F32: u32 = 0x013;
pub const OP_V_CMP_GT_F32: u32 = 0x014;
pub const OP_V_CMP_GE_F32: u32 = 0x016;
pub const OP_V_CMP_NEQ_F32: u32 = 0x01d;
pub const OP_V_CMP_O_F32: u32 = 0x017;
pub const OP_V_CMP_U_F32: u32 = 0x018;
pub const OP_V_CMP_NGE_F32: u32 = 0x019;
pub const OP_V_CMP_NLG_F32: u32 = 0x01a;
pub const OP_V_CMP_NGT_F32: u32 = 0x01b;
pub const OP_V_CMP_NLE_F32: u32 = 0x01c;
pub const OP_V_CMP_NLT_F32: u32 = 0x01e;
// ENC_VBUFFER
pub const OP_BUFFER_LOAD_B32: u32 = 0x014;
pub const OP_BUFFER_LOAD_B64: u32 = 0x015;
pub const OP_BUFFER_LOAD_B96: u32 = 0x016;
pub const OP_BUFFER_LOAD_B128: u32 = 0x017;
pub const OP_BUFFER_STORE_B32: u32 = 0x01a;
pub const OP_BUFFER_STORE_B64: u32 = 0x01b;
pub const OP_BUFFER_STORE_B96: u32 = 0x01c;
pub const OP_BUFFER_STORE_B128: u32 = 0x01d;
pub const OP_BUFFER_LOAD_U8: u32 = 0x010;
pub const OP_BUFFER_STORE_B8: u32 = 0x018;
pub const OP_BUFFER_LOAD_U16: u32 = 0x012;
pub const OP_BUFFER_STORE_B16: u32 = 0x019;
pub const OP_BUFFER_LOAD_FORMAT_X: u32 = 0x000;
pub const OP_BUFFER_LOAD_FORMAT_XY: u32 = 0x001;
pub const OP_BUFFER_LOAD_FORMAT_XYZ: u32 = 0x002;
pub const OP_BUFFER_LOAD_FORMAT_XYZW: u32 = 0x003;
pub const OP_BUFFER_STORE_FORMAT_XYZW: u32 = 0x007;
pub const OP_BUFFER_ATOMIC_SWAP_B32: u32 = 0x033;
pub const OP_BUFFER_ATOMIC_CMPSWAP_B32: u32 = 0x034;
pub const OP_BUFFER_ATOMIC_ADD_U32: u32 = 0x035;
pub const OP_BUFFER_ATOMIC_SUB_U32: u32 = 0x036;
pub const OP_BUFFER_ATOMIC_MIN_I32: u32 = 0x038;
pub const OP_BUFFER_ATOMIC_MAX_I32: u32 = 0x03a;
pub const OP_BUFFER_ATOMIC_MIN_U32: u32 = 0x039;
pub const OP_BUFFER_ATOMIC_MAX_U32: u32 = 0x03b;
pub const OP_BUFFER_ATOMIC_AND_B32: u32 = 0x03c;
pub const OP_BUFFER_ATOMIC_OR_B32: u32 = 0x03d;
pub const OP_BUFFER_ATOMIC_XOR_B32: u32 = 0x03e;
// ENC_VGLOBAL
pub const OP_GLOBAL_LOAD_B32: u32 = 0x014;
pub const OP_GLOBAL_LOAD_B64: u32 = 0x015;
pub const OP_GLOBAL_LOAD_B96: u32 = 0x016;
pub const OP_GLOBAL_LOAD_B128: u32 = 0x017;
pub const OP_GLOBAL_STORE_B32: u32 = 0x01a;
pub const OP_GLOBAL_STORE_B64: u32 = 0x01b;
pub const OP_GLOBAL_STORE_B96: u32 = 0x01c;
pub const OP_GLOBAL_STORE_B128: u32 = 0x01d;
pub const OP_GLOBAL_LOAD_U8: u32 = 0x010;
pub const OP_GLOBAL_STORE_B8: u32 = 0x018;
pub const OP_GLOBAL_LOAD_U16: u32 = 0x012;
pub const OP_GLOBAL_STORE_B16: u32 = 0x019;
pub const OP_GLOBAL_ATOMIC_ADD_U32: u32 = 0x035;
pub const OP_GLOBAL_ATOMIC_MAX_U32: u32 = 0x03b;
pub const OP_GLOBAL_ATOMIC_ORDERED_ADD_B64: u32 = 0x073;
// ENC_VDS
pub const OP_DS_LOAD_B32: u32 = 0x036;
pub const OP_DS_LOAD_B64: u32 = 0x076;
pub const OP_DS_LOAD_B128: u32 = 0x0ff;
pub const OP_DS_STORE_B32: u32 = 0x00d;
pub const OP_DS_STORE_B64: u32 = 0x04d;
pub const OP_DS_STORE_B128: u32 = 0x0df;
pub const OP_DS_LOAD_B96: u32 = 0x0fe;
pub const OP_DS_STORE_B96: u32 = 0x0de;
pub const OP_DS_LOAD_U8: u32 = 0x03a;
pub const OP_DS_LOAD_U16: u32 = 0x03c;
pub const OP_DS_STORE_B8: u32 = 0x01e;
pub const OP_DS_STORE_B16: u32 = 0x01f;
pub const OP_DS_ADD_RTN_U32: u32 = 0x020;
pub const OP_DS_SUB_RTN_U32: u32 = 0x021;
pub const OP_DS_MIN_RTN_I32: u32 = 0x025;
pub const OP_DS_MAX_RTN_I32: u32 = 0x026;
pub const OP_DS_MIN_RTN_U32: u32 = 0x027;
pub const OP_DS_MAX_RTN_U32: u32 = 0x028;
pub const OP_DS_AND_RTN_B32: u32 = 0x029;
pub const OP_DS_OR_RTN_B32: u32 = 0x02a;
pub const OP_DS_XOR_RTN_B32: u32 = 0x02b;
pub const OP_DS_STOREXCHG_RTN_B32: u32 = 0x02d;
pub const OP_DS_CMPSTORE_RTN_B32: u32 = 0x030;
pub const OP_DS_BPERMUTE_B32: u32 = 0x0b3;
// ENC_VDSDIR
pub const OP_DS_PARAM_LOAD: u32 = 0x000;
pub const OP_DS_DIRECT_LOAD: u32 = 0x001;
// ENC_VINTERP
pub const OP_V_INTERP_P10_F32: u32 = 0x000;
pub const OP_V_INTERP_P2_F32: u32 = 0x001;
// ENC_VEXPORT
pub const OP_EXPORT: u32 = 0x000;
// ENC_VIMAGE
pub const OP_IMAGE_LOAD: u32 = 0x000;
pub const OP_IMAGE_STORE: u32 = 0x006;
pub const OP_IMAGE_LOAD_MIP: u32 = 0x001;
pub const OP_IMAGE_GET_RESINFO: u32 = 0x017;
// ENC_VSAMPLE
pub const OP_IMAGE_SAMPLE: u32 = 0x01b;
pub const OP_IMAGE_SAMPLE_L: u32 = 0x01d;
pub const OP_IMAGE_SAMPLE_LZ: u32 = 0x01f;
pub const OP_IMAGE_SAMPLE_D: u32 = 0x01c;
pub const OP_IMAGE_SAMPLE_B: u32 = 0x01e;
pub const OP_IMAGE_GET_LOD: u32 = 0x038;
pub const OP_IMAGE_GATHER4_LZ: u32 = 0x032;

pub const VOP3_FROM_VOP1: u32 = 0x180;
pub const VOP3_FROM_VOP2: u32 = 0x100;
pub const VOP3_FROM_VOPC: u32 = 0x000;
