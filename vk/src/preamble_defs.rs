//! The gfx12 queue preamble as mesa emits it, and the ring sizes it rests on.
//!
//! Generated mechanically from mesa mesa-26.3.1 (fec8830e9c94b1d67f3d8469467d5529fb2978cd)
//! radv's queue setup (`radv_queue.c`) over mesa's `ac_cmdbuf.c`, `ac_cmdbuf_cp.c` and `ac_gpu_info.c`, run by `tools/extract-mesa/preamble_probe.c`.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

/// mesa's gfx12 ring sizing (`ac_gpu_info.c`): attribute ring bytes per
/// shader engine before 64 KiB alignment, and the position and primitive
/// exports one shader engine's share of the other two rings holds.
pub(crate) const ATTRIBUTE_RING_BYTES_PER_SE: u32 = 1433600;
pub(crate) const POS_RING_EXPORTS: u32 = 16384;
pub(crate) const PRIM_RING_EXPORTS: u32 = 16368;

/// The inputs mesa's preamble was run with: navi 48's 4 shader engines
/// and 16 render backends, the rings at this address, no border colour
/// table, and every compute unit enabled.
#[cfg(test)]
pub(crate) const SHADER_ENGINES: u32 = 4;
#[cfg(test)]
pub(crate) const RENDER_BACKENDS: u32 = 16;
#[cfg(test)]
pub(crate) const RING_VA: u64 = 0x800000400000;

/// What one part of the preamble writes: registers as (name, byte offset
/// in the register space, value), the last write of each; registers
/// written with `SET_SH_REG_INDEX` as (name, byte offset, value, index);
/// and the dwords written outside register writes. Left out, because the
/// dispatch and draw paths write them with each shader's address: `COMPUTE_PGM_HI`, `SPI_SHADER_PGM_HI_ES`, `SPI_SHADER_PGM_HI_LS`, `SPI_SHADER_PGM_HI_PS`.
/// Also left out: radv's loop over the 16 viewports' depth range at `R_0282D0_PA_SC_VPORT_ZMIN_0`, which is where those registers sit before gfx12; on gfx12 it writes the user clip planes, `PA_RATE_CNTL` and unnamed registers, so every write in that range is dropped (the draw path writes the gfx12 depth range).
pub(crate) struct Part {
    pub regs: &'static [(&'static str, u32, u32)],
    pub indexed: &'static [(&'static str, u32, u32, u32)],
    #[cfg(test)]
    pub dwords: &'static [u32],
}
pub(crate) const GRAPHICS: Part = Part {
    regs: &[
        ("SPI_SHADER_PGM_RSRC3_PS", 0x0b018, 0x0000ffff),
        ("SPI_SHADER_REQ_CTRL_PS", 0x0b0c0, 0x00000007),
        ("SPI_SHADER_USER_ACCUM_PS_0", 0x0b0c8, 0x00000000),
        ("SPI_SHADER_USER_ACCUM_PS_1", 0x0b0cc, 0x00000000),
        ("SPI_SHADER_USER_ACCUM_PS_2", 0x0b0d0, 0x00000000),
        ("SPI_SHADER_USER_ACCUM_PS_3", 0x0b0d4, 0x00000000),
        ("SPI_SHADER_PGM_RSRC3_GS", 0x0b21c, 0xfffffdfd),
        ("SPI_SHADER_USER_ACCUM_ESGS_0", 0x0b2c8, 0x00000000),
        ("SPI_SHADER_USER_ACCUM_ESGS_1", 0x0b2cc, 0x00000000),
        ("SPI_SHADER_USER_ACCUM_ESGS_2", 0x0b2d0, 0x00000000),
        ("SPI_SHADER_USER_ACCUM_ESGS_3", 0x0b2d4, 0x00000000),
        ("SPI_SHADER_PGM_RSRC3_HS", 0x0b41c, 0xffffffff),
        ("SPI_SHADER_USER_ACCUM_LSHS_0", 0x0b4c8, 0x00000000),
        ("SPI_SHADER_USER_ACCUM_LSHS_1", 0x0b4cc, 0x00000000),
        ("SPI_SHADER_USER_ACCUM_LSHS_2", 0x0b4d0, 0x00000000),
        ("SPI_SHADER_USER_ACCUM_LSHS_3", 0x0b4d4, 0x00000000),
        ("DB_GL1_INTERFACE_CONTROL", 0x28040, 0x00000000),
        ("DB_MEM_TEMPORAL", 0x28048, 0x00000924),
        ("DB_VIEWPORT_CONTROL", 0x28064, 0x00000000),
        ("DB_SPI_VRS_CENTER_LOCATION", 0x28068, 0x00000000),
        ("TA_BC_BASE_ADDR", 0x28080, 0x00000000),
        ("TA_BC_BASE_ADDR_HI", 0x28084, 0x00000000),
        ("DB_STENCIL_OPVAL", 0x2808c, 0x00000101),
        ("SC_MEM_TEMPORAL", 0x280f8, 0x00000000),
        ("SC_MEM_SPEC_READ", 0x280fc, 0x00000015),
        ("PA_SC_SCREEN_SCISSOR_TL", 0x28180, 0x00000000),
        ("PA_SC_SCREEN_SCISSOR_BR", 0x28184, 0xffffffff),
        ("PA_SC_WINDOW_SCISSOR_TL", 0x28204, 0x00000000),
        ("PA_SC_GENERIC_SCISSOR_TL", 0x28240, 0x00000000),
        ("PA_SC_GENERIC_SCISSOR_BR", 0x28244, 0xffffffff),
        ("PA_SC_SCREEN_EXTENT_CONTROL", 0x28358, 0x00000000),
        ("PA_SC_TILE_STEERING_OVERRIDE", 0x2835c, 0x00000000),
        ("PA_SC_VRS_INFO", 0x283e0, 0x00000000),
        ("CB_RMI_GL2_CACHE_CONTROL", 0x28410, 0x00800004),
        ("SPI_BARYC_SSAA_CNTL", 0x286e4, 0x00000004),
        ("SX_PS_DOWNCONVERT_CONTROL", 0x28750, 0x000000ff),
        ("PA_CL_POINT_X_RAD", 0x287d4, 0x00000000),
        ("PA_CL_POINT_Y_RAD", 0x287d8, 0x00000000),
        ("PA_CL_POINT_SIZE", 0x287dc, 0x00000000),
        ("PA_CL_POINT_CULL_RAD", 0x287e0, 0x00000000),
        ("PA_CL_NANINF_CNTL", 0x28820, 0x00000000),
        ("PA_SU_LINE_STIPPLE_CNTL", 0x28824, 0x00000000),
        ("PA_SU_OVER_RASTERIZATION_CNTL", 0x2883c, 0x00000000),
        ("PA_STEREO_CNTL", 0x28840, 0x00000002),
        ("VGT_HOS_MAX_TESS_LEVEL", 0x28a18, 0x42800000),
        ("VGT_HOS_MIN_TESS_LEVEL", 0x28a1c, 0x00000000),
        ("GE_SE_ENHANCE", 0x28a50, 0x00000000),
        ("GE_IA_ENHANCE", 0x28a70, 0x00000000),
        ("GE_WD_ENHANCE", 0x28a80, 0x00000000),
        ("VGT_REUSE_OFF", 0x28a9c, 0x00000000),
        ("VGT_DRAW_PAYLOAD_CNTL", 0x28aa0, 0x00000000),
        ("DB_HTILE_SURFACE", 0x28abc, 0x00000000),
        ("VGT_TESS_DISTRIBUTION", 0x28b50, 0xd8808080),
        ("PA_SC_HIS_INFO", 0x28b98, 0x00000000),
        ("PA_SC_HISZ_RENDER_OVERRIDE", 0x28bc0, 0x00000000),
        ("PA_SC_BINNER_OUTPUT_TIMEOUT_COUNTER", 0x28c40, 0x00000800),
        ("PA_SC_BINNER_CNTL_1", 0x28c48, 0x01ff00fe),
        ("PA_SC_BINNER_CNTL_2", 0x28c4c, 0x00800000),
        ("PA_SC_NGG_MODE_CNTL", 0x28c50, 0x00000040),
        ("PA_SC_SHADER_CONTROL", 0x28c58, 0x00000001),
        ("CB_MEM0_INFO", 0x28f00, 0x00000024),
        ("CB_MEM1_INFO", 0x28f04, 0x00000024),
        ("CB_MEM2_INFO", 0x28f08, 0x00000024),
        ("CB_MEM3_INFO", 0x28f0c, 0x00000024),
        ("CB_MEM4_INFO", 0x28f10, 0x00000024),
        ("CB_MEM5_INFO", 0x28f14, 0x00000024),
        ("CB_MEM6_INFO", 0x28f18, 0x00000024),
        ("CB_MEM7_INFO", 0x28f1c, 0x00000024),
        ("GE_MIN_VTX_INDX", 0x30924, 0x00000000),
        ("GE_INDX_OFFSET", 0x30928, 0x00000000),
        ("GE_MULTI_PRIM_IB_RESET_EN", 0x3092c, 0x00000004),
        ("GE_GS_THROTTLE", 0x30950, 0x7f9a80e1),
        ("GE_MAX_VTX_INDX", 0x30964, 0xffffffff),
        ("VGT_INSTANCE_BASE_ID", 0x30968, 0x00000000),
        ("GE_STEREO_CNTL", 0x3097c, 0x00000000),
        ("GE_USER_VGPR_EN", 0x30980, 0x00000000),
        ("VGT_PRIMITIVEID_RESET", 0x309b4, 0x00000000),
        ("GE_VRS_RATE", 0x3098c, 0x00000000),
        ("PA_SU_LINE_STIPPLE_VALUE", 0x30a00, 0x00000000),
        ("PA_SC_LINE_STIPPLE_STATE", 0x30a04, 0x00000000),
        ("PA_SU_PRIM_FILTER_CNTL", 0x2882c, 0x00000000),
        ("SPI_GRP_LAUNCH_GUARANTEE_ENABLE", 0x31128, 0x00008a4d),
        ("SPI_GRP_LAUNCH_GUARANTEE_CTRL", 0x3112c, 0x00401123),
        ("PA_SC_EDGERULE", 0x28230, 0xaaaaaaaa),
        ("PA_CL_NGG_CNTL", 0x28838, 0x00000078),
        ("PA_SU_POINT_SIZE", 0x28a00, 0x00080008),
        ("PA_SU_POINT_MINMAX", 0x28a04, 0xffff0000),
        ("PA_SU_SMALL_PRIM_FILTER_CNTL", 0x28830, 0x00000041),
        ("SPI_INTERP_CONTROL_0", 0x28644, 0x0000086b),
        ("PA_SU_VTX_CNTL", 0x28be4, 0x0000002d),
        ("PA_CL_VTE_CNTL", 0x28814, 0x0000043f),
        ("PA_SU_LINE_STIPPLE_SCALE", 0x28828, 0x3f800000),
        ("DB_RENDER_CONTROL", 0x28000, 0x00000000),
    ],
    indexed: &[
    ],
    #[cfg(test)]
    dwords: &[0xc0012800, 0x80000000, 0x80000000, 0xc0024600, 0x00000138, 0x07fffc00, 0x00000000],
};
pub(crate) const COMPUTE: Part = Part {
    regs: &[
        ("TA_CS_BC_BASE_ADDR", 0x30e00, 0x00000000),
        ("TA_CS_BC_BASE_ADDR_HI", 0x30e04, 0x00000000),
        ("COMPUTE_PERFCOUNT_ENABLE", 0x0b82c, 0x00000000),
        ("COMPUTE_DISPATCH_PKT_ADDR_LO", 0x0b838, 0x00000000),
        ("COMPUTE_DISPATCH_PKT_ADDR_HI", 0x0b83c, 0x00000000),
        ("COMPUTE_DESTINATION_EN_SE0", 0x0b858, 0xffffffff),
        ("COMPUTE_DESTINATION_EN_SE1", 0x0b85c, 0xffffffff),
        ("COMPUTE_DESTINATION_EN_SE2", 0x0b864, 0xffffffff),
        ("COMPUTE_DESTINATION_EN_SE3", 0x0b868, 0xffffffff),
        ("COMPUTE_STATIC_THREAD_MGMT_SE8", 0x0b88c, 0x00000000),
        ("COMPUTE_USER_ACCUM_0", 0x0b890, 0x00000000),
        ("COMPUTE_USER_ACCUM_1", 0x0b894, 0x00000000),
        ("COMPUTE_USER_ACCUM_2", 0x0b898, 0x00000000),
        ("COMPUTE_USER_ACCUM_3", 0x0b89c, 0x00000000),
        ("COMPUTE_STATIC_THREAD_MGMT_SE4", 0x0b8ac, 0x00000000),
        ("COMPUTE_STATIC_THREAD_MGMT_SE5", 0x0b8b0, 0x00000000),
        ("COMPUTE_STATIC_THREAD_MGMT_SE6", 0x0b8b4, 0x00000000),
        ("COMPUTE_STATIC_THREAD_MGMT_SE7", 0x0b8b8, 0x00000000),
        ("COMPUTE_DISPATCH_TUNNEL", 0x0b9f4, 0x00000000),
        ("COMPUTE_START_X", 0x0b810, 0x00000000),
        ("COMPUTE_START_Y", 0x0b814, 0x00000000),
        ("COMPUTE_START_Z", 0x0b818, 0x00000000),
    ],
    indexed: &[
        ("COMPUTE_DISPATCH_INTERLEAVE", 0x0b8bc, 0x00000040, 2),
    ],
    #[cfg(test)]
    dwords: &[],
};
pub(crate) const GE_RINGS: Part = Part {
    regs: &[
        ("SPI_GS_THROTTLE_CNTL1", 0x31110, 0x12355123),
        ("SPI_GS_THROTTLE_CNTL2", 0x31114, 0x0001544d),
        ("SPI_ATTRIBUTE_RING_BASE", 0x31118, 0x80000040),
        ("SPI_ATTRIBUTE_RING_SIZE", 0x3111c, 0x00020015),
        ("GE_POS_RING_BASE", 0x309a0, 0x80000098),
        ("GE_POS_RING_SIZE", 0x309a4, 0x00002000),
        ("GE_PRIM_RING_BASE", 0x309a8, 0x800000d8),
        ("GE_PRIM_RING_SIZE", 0x309ac, 0x0c6e07fe),
    ],
    indexed: &[
    ],
    #[cfg(test)]
    dwords: &[],
};
