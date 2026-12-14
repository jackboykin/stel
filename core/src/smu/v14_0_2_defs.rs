//! SMU 14.0.2/14.0.3 PPSMC and DEBUGSMC message opcodes, results, clock IDs, and the metrics table layout.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/pm/swsmu/inc/pmfw_if/smu_v14_0_2_ppsmc.h`
//! - `drivers/gpu/drm/amd/pm/swsmu/smu14/smu_v14_0_2_ppt.c`
//! - `drivers/gpu/drm/amd/pm/swsmu/inc/pmfw_if/smu14_driver_if_v14_0.h`
//! - `drivers/gpu/drm/amd/pm/swsmu/inc/smu_v14_0_2_pptable.h`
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
pub(crate) const TABLE_COMBO_PPTABLE: u32 = 0x00000001;

pub(crate) const SMU_METRICS_SIZE: usize = 412;
pub(crate) const SMU_METRICS_CURR_GFXCLK: usize = 0;
pub(crate) const SMU_METRICS_CURR_GFXCLK_WIDTH: usize = 4;
pub(crate) const SMU_METRICS_CURR_UCLK: usize = 8;
pub(crate) const SMU_METRICS_CURR_UCLK_WIDTH: usize = 4;
pub(crate) const SMU_METRICS_CURR_FCLK: usize = 12;
pub(crate) const SMU_METRICS_CURR_FCLK_WIDTH: usize = 4;
pub(crate) const SMU_METRICS_CURR_SOCCLK: usize = 4;
pub(crate) const SMU_METRICS_CURR_SOCCLK_WIDTH: usize = 4;
pub(crate) const SMU_METRICS_AVERAGE_GFX_ACTIVITY: usize = 124;
pub(crate) const SMU_METRICS_AVERAGE_GFX_ACTIVITY_WIDTH: usize = 2;
pub(crate) const SMU_METRICS_AVERAGE_SOCKET_POWER: usize = 136;
pub(crate) const SMU_METRICS_AVERAGE_SOCKET_POWER_WIDTH: usize = 2;
pub(crate) const SMU_METRICS_TEMP_EDGE: usize = 140;
pub(crate) const SMU_METRICS_TEMP_EDGE_WIDTH: usize = 2;
pub(crate) const SMU_METRICS_TEMP_HOTSPOT: usize = 142;
pub(crate) const SMU_METRICS_TEMP_HOTSPOT_WIDTH: usize = 2;
pub(crate) const SMU_METRICS_TEMP_MEM: usize = 148;
pub(crate) const SMU_METRICS_TEMP_MEM_WIDTH: usize = 2;
pub(crate) const SMU_METRICS_FAN_RPM: usize = 170;
pub(crate) const SMU_METRICS_FAN_RPM_WIDTH: usize = 2;
pub(crate) const SMU_METRICS_FAN_PWM: usize = 168;
pub(crate) const SMU_METRICS_FAN_PWM_WIDTH: usize = 1;
pub(crate) const SMU_METRICS_METRICS_COUNTER: usize = 104;
pub(crate) const SMU_METRICS_METRICS_COUNTER_WIDTH: usize = 4;
pub(crate) const SMU_METRICS_AVERAGE_GFXCLK_PRE_DS: usize = 46;
pub(crate) const SMU_METRICS_AVERAGE_GFXCLK_PRE_DS_WIDTH: usize = 2;
pub(crate) const SMU_METRICS_AVERAGE_GFXCLK_POST_DS: usize = 48;
pub(crate) const SMU_METRICS_AVERAGE_GFXCLK_POST_DS_WIDTH: usize = 2;
pub(crate) const SMU_METRICS_VDD_GFX_MV: usize = 108;
pub(crate) const SMU_METRICS_VDD_GFX_MV_WIDTH: usize = 2;
pub(crate) const SMU_METRICS_VDD_SOC_MV: usize = 110;
pub(crate) const SMU_METRICS_VDD_SOC_MV_WIDTH: usize = 2;

pub(crate) const SMU_PPTABLE_SIZE: usize = 5812;
pub(crate) const SMU_PPTABLE_STRUCTURE_SIZE: usize = 0;
pub(crate) const SMU_PPTABLE_STRUCTURE_SIZE_WIDTH: usize = 2;
pub(crate) const SMU_PPTABLE_LIMIT_HOTSPOT: usize = 4946;
pub(crate) const SMU_PPTABLE_LIMIT_HOTSPOT_WIDTH: usize = 2;
pub(crate) const SMU_PPTABLE_LIMIT_MEM: usize = 4952;
pub(crate) const SMU_PPTABLE_LIMIT_MEM_WIDTH: usize = 2;
