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
#[derive(Clone, Copy)]
pub(crate) struct RegWrite {
    pub name: &'static str,
    pub offset: u32,
    pub value: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct IndexedRegWrite {
    pub name: &'static str,
    pub offset: u32,
    pub value: u32,
    pub index: u32,
}

pub(crate) struct Part {
    pub regs: &'static [RegWrite],
    pub indexed: &'static [IndexedRegWrite],
    #[cfg(test)]
    pub dwords: &'static [u32],
}
pub(crate) const GRAPHICS: Part = Part {
    regs: &[
        RegWrite { name: "SPI_SHADER_PGM_RSRC3_PS", offset: 0x0b018, value: 0x0000ffff },
        RegWrite { name: "SPI_SHADER_REQ_CTRL_PS", offset: 0x0b0c0, value: 0x00000007 },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_PS_0", offset: 0x0b0c8, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_PS_1", offset: 0x0b0cc, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_PS_2", offset: 0x0b0d0, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_PS_3", offset: 0x0b0d4, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_PGM_RSRC3_GS", offset: 0x0b21c, value: 0xfffffdfd },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_ESGS_0", offset: 0x0b2c8, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_ESGS_1", offset: 0x0b2cc, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_ESGS_2", offset: 0x0b2d0, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_ESGS_3", offset: 0x0b2d4, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_PGM_RSRC3_HS", offset: 0x0b41c, value: 0xffffffff },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_LSHS_0", offset: 0x0b4c8, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_LSHS_1", offset: 0x0b4cc, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_LSHS_2", offset: 0x0b4d0, value: 0x00000000 },
        RegWrite { name: "SPI_SHADER_USER_ACCUM_LSHS_3", offset: 0x0b4d4, value: 0x00000000 },
        RegWrite { name: "DB_GL1_INTERFACE_CONTROL", offset: 0x28040, value: 0x00000000 },
        RegWrite { name: "DB_MEM_TEMPORAL", offset: 0x28048, value: 0x00000924 },
        RegWrite { name: "DB_VIEWPORT_CONTROL", offset: 0x28064, value: 0x00000000 },
        RegWrite { name: "DB_SPI_VRS_CENTER_LOCATION", offset: 0x28068, value: 0x00000000 },
        RegWrite { name: "TA_BC_BASE_ADDR", offset: 0x28080, value: 0x00000000 },
        RegWrite { name: "TA_BC_BASE_ADDR_HI", offset: 0x28084, value: 0x00000000 },
        RegWrite { name: "DB_STENCIL_OPVAL", offset: 0x2808c, value: 0x00000101 },
        RegWrite { name: "SC_MEM_TEMPORAL", offset: 0x280f8, value: 0x00000000 },
        RegWrite { name: "SC_MEM_SPEC_READ", offset: 0x280fc, value: 0x00000015 },
        RegWrite { name: "PA_SC_SCREEN_SCISSOR_TL", offset: 0x28180, value: 0x00000000 },
        RegWrite { name: "PA_SC_SCREEN_SCISSOR_BR", offset: 0x28184, value: 0xffffffff },
        RegWrite { name: "PA_SC_WINDOW_SCISSOR_TL", offset: 0x28204, value: 0x00000000 },
        RegWrite { name: "PA_SC_GENERIC_SCISSOR_TL", offset: 0x28240, value: 0x00000000 },
        RegWrite { name: "PA_SC_GENERIC_SCISSOR_BR", offset: 0x28244, value: 0xffffffff },
        RegWrite { name: "PA_SC_SCREEN_EXTENT_CONTROL", offset: 0x28358, value: 0x00000000 },
        RegWrite { name: "PA_SC_TILE_STEERING_OVERRIDE", offset: 0x2835c, value: 0x00000000 },
        RegWrite { name: "PA_SC_VRS_INFO", offset: 0x283e0, value: 0x00000000 },
        RegWrite { name: "CB_RMI_GL2_CACHE_CONTROL", offset: 0x28410, value: 0x00800004 },
        RegWrite { name: "SPI_BARYC_SSAA_CNTL", offset: 0x286e4, value: 0x00000004 },
        RegWrite { name: "SX_PS_DOWNCONVERT_CONTROL", offset: 0x28750, value: 0x000000ff },
        RegWrite { name: "PA_CL_POINT_X_RAD", offset: 0x287d4, value: 0x00000000 },
        RegWrite { name: "PA_CL_POINT_Y_RAD", offset: 0x287d8, value: 0x00000000 },
        RegWrite { name: "PA_CL_POINT_SIZE", offset: 0x287dc, value: 0x00000000 },
        RegWrite { name: "PA_CL_POINT_CULL_RAD", offset: 0x287e0, value: 0x00000000 },
        RegWrite { name: "PA_CL_NANINF_CNTL", offset: 0x28820, value: 0x00000000 },
        RegWrite { name: "PA_SU_LINE_STIPPLE_CNTL", offset: 0x28824, value: 0x00000000 },
        RegWrite { name: "PA_SU_OVER_RASTERIZATION_CNTL", offset: 0x2883c, value: 0x00000000 },
        RegWrite { name: "PA_STEREO_CNTL", offset: 0x28840, value: 0x00000002 },
        RegWrite { name: "VGT_HOS_MAX_TESS_LEVEL", offset: 0x28a18, value: 0x42800000 },
        RegWrite { name: "VGT_HOS_MIN_TESS_LEVEL", offset: 0x28a1c, value: 0x00000000 },
        RegWrite { name: "GE_SE_ENHANCE", offset: 0x28a50, value: 0x00000000 },
        RegWrite { name: "GE_IA_ENHANCE", offset: 0x28a70, value: 0x00000000 },
        RegWrite { name: "GE_WD_ENHANCE", offset: 0x28a80, value: 0x00000000 },
        RegWrite { name: "VGT_REUSE_OFF", offset: 0x28a9c, value: 0x00000000 },
        RegWrite { name: "VGT_DRAW_PAYLOAD_CNTL", offset: 0x28aa0, value: 0x00000000 },
        RegWrite { name: "DB_HTILE_SURFACE", offset: 0x28abc, value: 0x00000000 },
        RegWrite { name: "VGT_TESS_DISTRIBUTION", offset: 0x28b50, value: 0xd8808080 },
        RegWrite { name: "PA_SC_HIS_INFO", offset: 0x28b98, value: 0x00000000 },
        RegWrite { name: "PA_SC_HISZ_RENDER_OVERRIDE", offset: 0x28bc0, value: 0x00000000 },
        RegWrite { name: "PA_SC_BINNER_OUTPUT_TIMEOUT_COUNTER", offset: 0x28c40, value: 0x00000800 },
        RegWrite { name: "PA_SC_BINNER_CNTL_1", offset: 0x28c48, value: 0x01ff00fe },
        RegWrite { name: "PA_SC_BINNER_CNTL_2", offset: 0x28c4c, value: 0x00800000 },
        RegWrite { name: "PA_SC_NGG_MODE_CNTL", offset: 0x28c50, value: 0x00000040 },
        RegWrite { name: "PA_SC_SHADER_CONTROL", offset: 0x28c58, value: 0x00000001 },
        RegWrite { name: "CB_MEM0_INFO", offset: 0x28f00, value: 0x00000024 },
        RegWrite { name: "CB_MEM1_INFO", offset: 0x28f04, value: 0x00000024 },
        RegWrite { name: "CB_MEM2_INFO", offset: 0x28f08, value: 0x00000024 },
        RegWrite { name: "CB_MEM3_INFO", offset: 0x28f0c, value: 0x00000024 },
        RegWrite { name: "CB_MEM4_INFO", offset: 0x28f10, value: 0x00000024 },
        RegWrite { name: "CB_MEM5_INFO", offset: 0x28f14, value: 0x00000024 },
        RegWrite { name: "CB_MEM6_INFO", offset: 0x28f18, value: 0x00000024 },
        RegWrite { name: "CB_MEM7_INFO", offset: 0x28f1c, value: 0x00000024 },
        RegWrite { name: "GE_MIN_VTX_INDX", offset: 0x30924, value: 0x00000000 },
        RegWrite { name: "GE_INDX_OFFSET", offset: 0x30928, value: 0x00000000 },
        RegWrite { name: "GE_MULTI_PRIM_IB_RESET_EN", offset: 0x3092c, value: 0x00000004 },
        RegWrite { name: "GE_GS_THROTTLE", offset: 0x30950, value: 0x7f9a80e1 },
        RegWrite { name: "GE_MAX_VTX_INDX", offset: 0x30964, value: 0xffffffff },
        RegWrite { name: "VGT_INSTANCE_BASE_ID", offset: 0x30968, value: 0x00000000 },
        RegWrite { name: "GE_STEREO_CNTL", offset: 0x3097c, value: 0x00000000 },
        RegWrite { name: "GE_USER_VGPR_EN", offset: 0x30980, value: 0x00000000 },
        RegWrite { name: "VGT_PRIMITIVEID_RESET", offset: 0x309b4, value: 0x00000000 },
        RegWrite { name: "GE_VRS_RATE", offset: 0x3098c, value: 0x00000000 },
        RegWrite { name: "PA_SU_LINE_STIPPLE_VALUE", offset: 0x30a00, value: 0x00000000 },
        RegWrite { name: "PA_SC_LINE_STIPPLE_STATE", offset: 0x30a04, value: 0x00000000 },
        RegWrite { name: "PA_SU_PRIM_FILTER_CNTL", offset: 0x2882c, value: 0x00000000 },
        RegWrite { name: "SPI_GRP_LAUNCH_GUARANTEE_ENABLE", offset: 0x31128, value: 0x00008a4d },
        RegWrite { name: "SPI_GRP_LAUNCH_GUARANTEE_CTRL", offset: 0x3112c, value: 0x00401123 },
        RegWrite { name: "PA_SC_EDGERULE", offset: 0x28230, value: 0xaaaaaaaa },
        RegWrite { name: "PA_CL_NGG_CNTL", offset: 0x28838, value: 0x00000078 },
        RegWrite { name: "PA_SU_POINT_SIZE", offset: 0x28a00, value: 0x00080008 },
        RegWrite { name: "PA_SU_POINT_MINMAX", offset: 0x28a04, value: 0xffff0000 },
        RegWrite { name: "PA_SU_SMALL_PRIM_FILTER_CNTL", offset: 0x28830, value: 0x00000041 },
        RegWrite { name: "SPI_INTERP_CONTROL_0", offset: 0x28644, value: 0x0000086b },
        RegWrite { name: "PA_SU_VTX_CNTL", offset: 0x28be4, value: 0x0000002d },
        RegWrite { name: "PA_CL_VTE_CNTL", offset: 0x28814, value: 0x0000043f },
        RegWrite { name: "PA_SU_LINE_STIPPLE_SCALE", offset: 0x28828, value: 0x3f800000 },
        RegWrite { name: "DB_RENDER_CONTROL", offset: 0x28000, value: 0x00000000 },
    ],
    indexed: &[
    ],
    #[cfg(test)]
    dwords: &[0xc0012800, 0x80000000, 0x80000000, 0xc0024600, 0x00000138, 0x07fffc00, 0x00000000],
};
pub(crate) const COMPUTE: Part = Part {
    regs: &[
        RegWrite { name: "TA_CS_BC_BASE_ADDR", offset: 0x30e00, value: 0x00000000 },
        RegWrite { name: "TA_CS_BC_BASE_ADDR_HI", offset: 0x30e04, value: 0x00000000 },
        RegWrite { name: "COMPUTE_PERFCOUNT_ENABLE", offset: 0x0b82c, value: 0x00000000 },
        RegWrite { name: "COMPUTE_DISPATCH_PKT_ADDR_LO", offset: 0x0b838, value: 0x00000000 },
        RegWrite { name: "COMPUTE_DISPATCH_PKT_ADDR_HI", offset: 0x0b83c, value: 0x00000000 },
        RegWrite { name: "COMPUTE_DESTINATION_EN_SE0", offset: 0x0b858, value: 0xffffffff },
        RegWrite { name: "COMPUTE_DESTINATION_EN_SE1", offset: 0x0b85c, value: 0xffffffff },
        RegWrite { name: "COMPUTE_DESTINATION_EN_SE2", offset: 0x0b864, value: 0xffffffff },
        RegWrite { name: "COMPUTE_DESTINATION_EN_SE3", offset: 0x0b868, value: 0xffffffff },
        RegWrite { name: "COMPUTE_STATIC_THREAD_MGMT_SE8", offset: 0x0b88c, value: 0x00000000 },
        RegWrite { name: "COMPUTE_USER_ACCUM_0", offset: 0x0b890, value: 0x00000000 },
        RegWrite { name: "COMPUTE_USER_ACCUM_1", offset: 0x0b894, value: 0x00000000 },
        RegWrite { name: "COMPUTE_USER_ACCUM_2", offset: 0x0b898, value: 0x00000000 },
        RegWrite { name: "COMPUTE_USER_ACCUM_3", offset: 0x0b89c, value: 0x00000000 },
        RegWrite { name: "COMPUTE_STATIC_THREAD_MGMT_SE4", offset: 0x0b8ac, value: 0x00000000 },
        RegWrite { name: "COMPUTE_STATIC_THREAD_MGMT_SE5", offset: 0x0b8b0, value: 0x00000000 },
        RegWrite { name: "COMPUTE_STATIC_THREAD_MGMT_SE6", offset: 0x0b8b4, value: 0x00000000 },
        RegWrite { name: "COMPUTE_STATIC_THREAD_MGMT_SE7", offset: 0x0b8b8, value: 0x00000000 },
        RegWrite { name: "COMPUTE_DISPATCH_TUNNEL", offset: 0x0b9f4, value: 0x00000000 },
        RegWrite { name: "COMPUTE_START_X", offset: 0x0b810, value: 0x00000000 },
        RegWrite { name: "COMPUTE_START_Y", offset: 0x0b814, value: 0x00000000 },
        RegWrite { name: "COMPUTE_START_Z", offset: 0x0b818, value: 0x00000000 },
    ],
    indexed: &[
        IndexedRegWrite { name: "COMPUTE_DISPATCH_INTERLEAVE", offset: 0x0b8bc, value: 0x00000040, index: 2 },
    ],
    #[cfg(test)]
    dwords: &[],
};
pub(crate) const GE_RINGS: Part = Part {
    regs: &[
        RegWrite { name: "SPI_GS_THROTTLE_CNTL1", offset: 0x31110, value: 0x12355123 },
        RegWrite { name: "SPI_GS_THROTTLE_CNTL2", offset: 0x31114, value: 0x0001544d },
        RegWrite { name: "SPI_ATTRIBUTE_RING_BASE", offset: 0x31118, value: 0x80000040 },
        RegWrite { name: "SPI_ATTRIBUTE_RING_SIZE", offset: 0x3111c, value: 0x00020015 },
        RegWrite { name: "GE_POS_RING_BASE", offset: 0x309a0, value: 0x80000098 },
        RegWrite { name: "GE_POS_RING_SIZE", offset: 0x309a4, value: 0x00002000 },
        RegWrite { name: "GE_PRIM_RING_BASE", offset: 0x309a8, value: 0x800000d8 },
        RegWrite { name: "GE_PRIM_RING_SIZE", offset: 0x309ac, value: 0x0c6e07fe },
    ],
    indexed: &[
    ],
    #[cfg(test)]
    dwords: &[],
};
