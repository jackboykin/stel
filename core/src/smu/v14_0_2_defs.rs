//! SMU 14.0.2/14.0.3 PPSMC and DEBUGSMC message opcodes, results, clock IDs, and the metrics table layout.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/pm/swsmu/inc/pmfw_if/smu_v14_0_2_ppsmc.h`
//! - `drivers/gpu/drm/amd/pm/swsmu/smu14/smu_v14_0_2_ppt.c`
//! - `drivers/gpu/drm/amd/pm/swsmu/inc/pmfw_if/smu14_driver_if_v14_0.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

pub(crate) const PPSMC_RESULT_OK: u32 = 0x00000001;
#[cfg(any(test, feature = "mock"))]
pub(crate) const PPSMC_RESULT_FAILED: u32 = 0x000000ff;
pub(crate) const PPSMC_RESULT_CMDREJECTEDPREREQ: u32 = 0x000000fd;
pub(crate) const PPSMC_MSG_GETSMUVERSION: u32 = 0x00000002;
pub(crate) const PPSMC_MSG_SETALLOWEDFEATURESMASKLOW: u32 = 0x00000004;
pub(crate) const PPSMC_MSG_SETALLOWEDFEATURESMASKHIGH: u32 = 0x00000005;
pub(crate) const PPSMC_MSG_ENABLEALLSMUFEATURES: u32 = 0x00000006;
pub(crate) const PPSMC_MSG_GETRUNNINGSMUFEATURESLOW: u32 = 0x0000000c;
pub(crate) const PPSMC_MSG_GETRUNNINGSMUFEATURESHIGH: u32 = 0x0000000d;
pub(crate) const PPSMC_MSG_SETDRIVERDRAMADDRHIGH: u32 = 0x0000000e;
pub(crate) const PPSMC_MSG_SETDRIVERDRAMADDRLOW: u32 = 0x0000000f;
pub(crate) const PPSMC_MSG_TRANSFERTABLESMU2DRAM: u32 = 0x00000012;
pub(crate) const PPSMC_MSG_SETSOFTMINBYFREQ: u32 = 0x00000019;
pub(crate) const PPSMC_MSG_SETSOFTMAXBYFREQ: u32 = 0x0000001a;
pub(crate) const PPSMC_MSG_GETDPMFREQBYINDEX: u32 = 0x0000001f;
pub(crate) const PPSMC_MSG_RUNDCBTC: u32 = 0x00000036;
pub(crate) const PPSMC_MSG_POWERUPVCN: u32 = 0x0000002a;
pub(crate) const PPSMC_MSG_POWERDOWNVCN: u32 = 0x0000002b;

pub(crate) const DEBUGSMC_MSG_MODE1RESET: u32 = 0x00000002;

pub(crate) const PPCLK_GFXCLK: u32 = 0x00000000;
pub(crate) const PPCLK_SOCCLK: u32 = 0x00000001;
pub(crate) const PPCLK_UCLK: u32 = 0x00000002;
pub(crate) const PPCLK_FCLK: u32 = 0x00000003;
pub(crate) const PPCLK_DISPCLK: u32 = 0x00000006;
pub(crate) const PPCLK_DPPCLK: u32 = 0x00000007;
pub(crate) const FEATURE_DPM_GFXCLK_BIT: u32 = 0x00000001;
pub(crate) const FEATURE_DPM_UCLK_BIT: u32 = 0x00000003;
pub(crate) const FEATURE_DPM_FCLK_BIT: u32 = 0x00000004;
pub(crate) const FEATURE_DPM_SOCCLK_BIT: u32 = 0x00000005;
pub(crate) const FEATURE_PWR_ALL: u32 = 0x00000000;
pub(crate) const TABLE_SMU_METRICS: u32 = 0x00000005;

pub(crate) const SMU_METRICS_SIZE: usize = 412;
pub(crate) const SMU_METRICS_CURR_GFXCLK: (usize, usize) = (0, 4);
pub(crate) const SMU_METRICS_CURR_UCLK: (usize, usize) = (8, 4);
pub(crate) const SMU_METRICS_CURR_FCLK: (usize, usize) = (12, 4);
pub(crate) const SMU_METRICS_AVERAGE_GFX_ACTIVITY: (usize, usize) = (124, 2);
pub(crate) const SMU_METRICS_AVERAGE_UCLK_ACTIVITY: (usize, usize) = (126, 2);
pub(crate) const SMU_METRICS_AVERAGE_VCN0_ACTIVITY: (usize, usize) = (128, 2);
pub(crate) const SMU_METRICS_ENERGY_ACCUMULATOR: (usize, usize) = (132, 4);
pub(crate) const SMU_METRICS_AVERAGE_SOCKET_POWER: (usize, usize) = (136, 2);
pub(crate) const SMU_METRICS_AVERAGE_TOTAL_BOARD_POWER: (usize, usize) = (138, 2);
pub(crate) const SMU_METRICS_TEMP_EDGE: (usize, usize) = (140, 2);
pub(crate) const SMU_METRICS_TEMP_HOTSPOT: (usize, usize) = (142, 2);
pub(crate) const SMU_METRICS_TEMP_MEM: (usize, usize) = (148, 2);
pub(crate) const SMU_METRICS_FAN_RPM: (usize, usize) = (170, 2);
pub(crate) const SMU_METRICS_FAN_PWM: (usize, usize) = (168, 1);
pub(crate) const SMU_METRICS_AVERAGE_GFXCLK_PRE_DS: (usize, usize) = (46, 2);
pub(crate) const SMU_METRICS_AVERAGE_GFXCLK_POST_DS: (usize, usize) = (48, 2);
pub(crate) const SMU_METRICS_VDD_GFX_MV: (usize, usize) = (108, 2);
