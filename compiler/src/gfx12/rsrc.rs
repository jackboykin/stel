use super::rsrc_defs as d;
use crate::WaveSize;

#[inline]
const fn field_set(val: u32, field: (u32, u32), v: u32) -> u32 {
    (val & !field.1) | ((v << field.0) & field.1)
}

/// `FLOAT_MODE` of every stage: round to nearest even, f32 denormals flushed
/// to zero, f64 denormals kept.
const FLOAT_MODE: u32 = 0xc0;

/// VGPRS counts blocks of 8 at wave32 and 4 at wave64 (`radv_shader.c:2369`).
fn vgpr_blocks(num_vgprs: u32, wave: WaveSize) -> u32 {
    let block = match wave {
        WaveSize::W32 => 8,
        WaveSize::W64 => 4,
    };
    (num_vgprs.max(1) - 1) / block
}

/// The `INST_PREF_SIZE` field, `ac_get_instr_prefetch_size(GFX12, 3, exec_size)`
/// (`ac_binary.c:146-162`).
fn inst_pref_size(exec_size_bytes: usize) -> u32 {
    let aligned = (exec_size_bytes + 192).next_multiple_of(128);
    (aligned.div_ceil(128) as u32).min(128)
}

/// Inputs to `COMPUTE_PGM_RSRC1..3`,
/// following mesa's `radv_postprocess_binary_config` (`radv_shader.c:2335-2525`).
/// `user_sgprs` here and in the other stages is within the stage's registers:
/// lowering refuses a shader that wants more before any count exists.
pub(super) struct ComputeRsrcConfig {
    pub wave: WaveSize,
    pub num_vgprs: u32,
    pub user_sgprs: u32,
    pub uses_tgid: [bool; 3],
    pub uses_tidig: [bool; 3],
    pub lds_bytes: u32,
    pub scratch: bool,
    pub exec_size_bytes: usize,
}

pub(super) fn compute_pgm_rsrc(cfg: &ComputeRsrcConfig) -> [u32; 3] {
    let mut rsrc1 = 0u32;
    rsrc1 = field_set(
        rsrc1,
        d::COMPUTE_PGM_RSRC1_VGPRS,
        vgpr_blocks(cfg.num_vgprs, cfg.wave),
    );
    rsrc1 = field_set(rsrc1, d::COMPUTE_PGM_RSRC1_FLOAT_MODE, FLOAT_MODE);
    // GFX12: FWD_PROGRESS = 1 (`ac_shader_util.c` / RDNA forward progress);
    // MEM_ORDERED is not used on GFX12 (`radv_shader.c:2508`).
    rsrc1 = field_set(rsrc1, d::COMPUTE_PGM_RSRC1_FWD_PROGRESS, 1);
    rsrc1 = field_set(rsrc1, d::COMPUTE_PGM_RSRC1_WGP_MODE, 1);

    // GFX12 encodes LDS size in 512-byte granules (`ac_shader_util.h:364`).
    let lds_blocks = cfg.lds_bytes.div_ceil(512);
    let tidig = if cfg.uses_tidig[2] {
        2
    } else if cfg.uses_tidig[1] {
        1
    } else {
        0
    };
    let mut rsrc2 = 0u32;
    rsrc2 = field_set(rsrc2, d::COMPUTE_PGM_RSRC2_SCRATCH_EN, cfg.scratch as u32);
    rsrc2 = field_set(rsrc2, d::COMPUTE_PGM_RSRC2_USER_SGPR, cfg.user_sgprs);
    rsrc2 = field_set(
        rsrc2,
        d::COMPUTE_PGM_RSRC2_TGID_X_EN,
        cfg.uses_tgid[0] as u32,
    );
    rsrc2 = field_set(
        rsrc2,
        d::COMPUTE_PGM_RSRC2_TGID_Y_EN,
        cfg.uses_tgid[1] as u32,
    );
    rsrc2 = field_set(
        rsrc2,
        d::COMPUTE_PGM_RSRC2_TGID_Z_EN,
        cfg.uses_tgid[2] as u32,
    );
    rsrc2 = field_set(rsrc2, d::COMPUTE_PGM_RSRC2_TIDIG_COMP_CNT, tidig);
    rsrc2 = field_set(rsrc2, d::COMPUTE_PGM_RSRC2_LDS_SIZE, lds_blocks);

    let inst_pref = inst_pref_size(cfg.exec_size_bytes);
    let rsrc3 = field_set(0, d::COMPUTE_PGM_RSRC3_INST_PREF_SIZE, inst_pref);

    [rsrc1, rsrc2, rsrc3]
}

pub(super) fn compute_resource_limits(workgroup: [u32; 3], wave: WaveSize) -> u32 {
    let threads = workgroup[0]
        .saturating_mul(workgroup[1])
        .saturating_mul(workgroup[2])
        .max(1);
    let waves_per_tg = threads.div_ceil(wave.lanes());
    let tg_per_cu = if waves_per_tg == 1 { 2 } else { 1 };
    let mut v = 0u32;
    v = field_set(
        v,
        d::COMPUTE_RESOURCE_LIMITS_SIMD_DEST_CNTL,
        waves_per_tg.is_multiple_of(4) as u32,
    );
    v = field_set(v, d::COMPUTE_RESOURCE_LIMITS_CU_GROUP_COUNT, tg_per_cu - 1);
    v
}

/// `SPI_SHADER_PGM_RSRC1_GS`, `RSRC2_GS` and `RSRC4_GS` of a wave32 ngg vertex
/// shader, which takes `lds_bytes` of lds for its subgroup. Ngg never runs
/// in wgp mode on this generation (`radv_should_use_wgp_mode`).
pub(super) fn gs_pgm_rsrc(
    num_vgprs: u32,
    user_sgprs: u32,
    uses_instance_id: bool,
    primitive_id: bool,
    lds_bytes: u32,
    scratch: bool,
    exec_size_bytes: usize,
) -> [u32; 3] {
    let mut rsrc1 = 0u32;
    rsrc1 = field_set(
        rsrc1,
        d::SPI_SHADER_PGM_RSRC1_GS_VGPRS,
        vgpr_blocks(num_vgprs, WaveSize::W32),
    );
    rsrc1 = field_set(rsrc1, d::SPI_SHADER_PGM_RSRC1_GS_FLOAT_MODE, FLOAT_MODE);
    rsrc1 = field_set(rsrc1, d::SPI_SHADER_PGM_RSRC1_GS_FWD_PROGRESS, 1);
    // The second vgpr of a primitive's lane is its id (`radv_shader.c`,
    // `gs_vgpr_comp_cnt`).
    rsrc1 = field_set(
        rsrc1,
        d::SPI_SHADER_PGM_RSRC1_GS_GS_VGPR_COMP_CNT,
        primitive_id as u32,
    );

    let mut rsrc2 = 0u32;
    rsrc2 = field_set(rsrc2, d::SPI_SHADER_PGM_RSRC2_GS_SCRATCH_EN, scratch as u32);
    rsrc2 = field_set(
        rsrc2,
        d::SPI_SHADER_PGM_RSRC2_GS_USER_SGPR,
        user_sgprs & 0x1f,
    );
    rsrc2 = field_set(
        rsrc2,
        d::SPI_SHADER_PGM_RSRC2_GS_USER_SGPR_MSB,
        user_sgprs >> 5,
    );
    rsrc2 = field_set(
        rsrc2,
        d::SPI_SHADER_PGM_RSRC2_GS_ES_VGPR_COMP_CNT,
        uses_instance_id as u32,
    );
    // Allocated in 1 KiB, counted in 512 bytes (`ac_shader_encode_lds_size`).
    let lds_blocks = lds_bytes.next_multiple_of(1024) / 512;
    rsrc2 = field_set(rsrc2, d::SPI_SHADER_PGM_RSRC2_GS_LDS_SIZE, lds_blocks);

    let mut rsrc4 = 0u32;
    rsrc4 = field_set(
        rsrc4,
        d::SPI_SHADER_PGM_RSRC4_GS_SPI_SHADER_LATE_ALLOC_GS,
        127,
    );
    rsrc4 = field_set(rsrc4, d::SPI_SHADER_PGM_RSRC4_GS_GLG_FORCE_DISABLE, 1);
    rsrc4 = field_set(rsrc4, d::SPI_SHADER_PGM_RSRC4_GS_WAVE_LIMIT, 0x3ff);
    let inst_pref = inst_pref_size(exec_size_bytes);
    rsrc4 = field_set(rsrc4, d::SPI_SHADER_PGM_RSRC4_GS_INST_PREF_SIZE, inst_pref);

    [rsrc1, rsrc2, rsrc4]
}

pub(super) fn ps_pgm_rsrc(
    num_vgprs: u32,
    user_sgprs: u32,
    scratch: bool,
    exec_size_bytes: usize,
) -> [u32; 3] {
    let mut rsrc1 = 0u32;
    rsrc1 = field_set(
        rsrc1,
        d::SPI_SHADER_PGM_RSRC1_PS_VGPRS,
        vgpr_blocks(num_vgprs, WaveSize::W32),
    );
    rsrc1 = field_set(rsrc1, d::SPI_SHADER_PGM_RSRC1_PS_FLOAT_MODE, FLOAT_MODE);
    rsrc1 = field_set(rsrc1, d::SPI_SHADER_PGM_RSRC1_PS_FWD_PROGRESS, 1);

    let mut rsrc2 = 0u32;
    rsrc2 = field_set(rsrc2, d::SPI_SHADER_PGM_RSRC2_PS_SCRATCH_EN, scratch as u32);
    rsrc2 = field_set(
        rsrc2,
        d::SPI_SHADER_PGM_RSRC2_PS_USER_SGPR,
        user_sgprs & 0x1f,
    );
    rsrc2 = field_set(
        rsrc2,
        d::SPI_SHADER_PGM_RSRC2_PS_USER_SGPR_MSB,
        user_sgprs >> 5,
    );

    let mut rsrc4 = 0u32;
    rsrc4 = field_set(rsrc4, d::SPI_SHADER_PGM_RSRC4_PS_WAVE_LIMIT, 0x3ff);
    rsrc4 = field_set(rsrc4, d::SPI_SHADER_PGM_RSRC4_PS_LDS_GROUP_SIZE, 1);
    let inst_pref = inst_pref_size(exec_size_bytes);
    rsrc4 = field_set(rsrc4, d::SPI_SHADER_PGM_RSRC4_PS_INST_PREF_SIZE, inst_pref);

    [rsrc1, rsrc2, rsrc4]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field_of(val: u32, field: (u32, u32)) -> u32 {
        (val & field.1) >> field.0
    }

    #[test]
    fn a_wave_of_64_counts_its_vgprs_in_blocks_of_four() {
        let blocks = |num_vgprs, wave| {
            let cfg = ComputeRsrcConfig {
                wave,
                num_vgprs,
                user_sgprs: 0,
                uses_tgid: [false; 3],
                uses_tidig: [false; 3],
                lds_bytes: 0,
                scratch: false,
                exec_size_bytes: 4,
            };
            field_of(compute_pgm_rsrc(&cfg)[0], d::COMPUTE_PGM_RSRC1_VGPRS)
        };
        let cases = [
            (1, [0, 0]),
            (4, [0, 0]),
            (5, [0, 1]),
            (8, [0, 1]),
            (9, [1, 2]),
            (256, [31, 63]),
        ];
        for (num_vgprs, by_wave) in cases {
            let got = WaveSize::BOTH.map(|wave| blocks(num_vgprs, wave));
            assert_eq!(got, by_wave, "{num_vgprs} vgprs");
        }
    }

    #[test]
    fn a_thread_group_counts_its_waves_by_the_wave() {
        let limits = |threads, wave| {
            let v = compute_resource_limits([threads, 1, 1], wave);
            let shared = field_of(v, d::COMPUTE_RESOURCE_LIMITS_CU_GROUP_COUNT) == 1;
            let fours = field_of(v, d::COMPUTE_RESOURCE_LIMITS_SIMD_DEST_CNTL) == 1;
            [shared, fours]
        };
        let cases = [
            (32, [[true, false], [true, false]]),
            (33, [[false, false], [true, false]]),
            (64, [[false, false], [true, false]]),
            (65, [[false, false], [false, false]]),
            (128, [[false, true], [false, false]]),
            (193, [[false, false], [false, true]]),
            (256, [[false, true], [false, true]]),
        ];
        for (threads, by_wave) in cases {
            let got = WaveSize::BOTH.map(|wave| limits(threads, wave));
            assert_eq!(got, by_wave, "{threads} threads");
        }
    }
}
