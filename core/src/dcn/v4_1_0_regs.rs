//! DCN 4.1.0 display registers that guard the block's register bus, read back the display the firmware lit, flip its pipe and watch its scan, the interrupt sources of its blanks and flips, the pin registers a vbios names a connector's hot plug and ddc lines by, its hot plug detectors and their interrupts, and its aux engines with the pads they drive.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/asic_reg/dcn/dcn_4_1_0_offset.h`
//! - `drivers/gpu/drm/amd/include/asic_reg/dcn/dcn_4_1_0_sh_mask.h`
//! - `drivers/gpu/drm/amd/include/ivsrcid/dcn/irqsrcs_dcn_1_0.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::reg::{Field, Reg};

pub(crate) const DP_AUX0_AUX_CONTROL: Reg = Reg::extracted(2, 0x16b2);
pub(crate) const DP_AUX0_AUX_SW_CONTROL: Reg = Reg::extracted(2, 0x16b3);
pub(crate) const DP_AUX0_AUX_ARB_CONTROL: Reg = Reg::extracted(2, 0x16b4);
pub(crate) const DP_AUX0_AUX_INTERRUPT_CONTROL: Reg = Reg::extracted(2, 0x16b5);
pub(crate) const DP_AUX0_AUX_SW_STATUS: Reg = Reg::extracted(2, 0x16b6);
pub(crate) const DP_AUX0_AUX_SW_DATA: Reg = Reg::extracted(2, 0x16b8);
pub(crate) const DP_AUX0_AUX_DPHY_TX_CONTROL: Reg = Reg::extracted(2, 0x16bb);
pub(crate) const DP_AUX0_AUX_DPHY_RX_CONTROL0: Reg = Reg::extracted(2, 0x16bc);
pub(crate) const DP_AUX_INSTANCES: u8 = 4;
pub(crate) const DP_AUX_INSTANCE_DWORDS: u32 = 0x001c;

pub(crate) const DC_GPIO_DDC1_MASK: Reg = Reg::extracted(2, 0x28d0);
pub(crate) const DC_GPIO_DDC2_MASK: Reg = Reg::extracted(2, 0x28d4);
pub(crate) const DC_GPIO_DDC3_MASK: Reg = Reg::extracted(2, 0x28d8);
pub(crate) const DC_GPIO_DDC4_MASK: Reg = Reg::extracted(2, 0x28dc);
pub(crate) const DC_GPIO_AUX_CTRL_5: Reg = Reg::extracted(2, 0x291d);

pub(crate) const DC_GPIO_HPD_A: Reg = Reg::extracted(2, 0x28f5);
pub(crate) const DC_GPIO_DDC1_A: Reg = Reg::extracted(2, 0x28d1);
pub(crate) const DC_GPIO_DDC2_A: Reg = Reg::extracted(2, 0x28d5);
pub(crate) const DC_GPIO_DDC3_A: Reg = Reg::extracted(2, 0x28d9);
pub(crate) const DC_GPIO_DDC4_A: Reg = Reg::extracted(2, 0x28dd);

pub(crate) const RBBMIF_TIMEOUT: Reg = Reg::extracted(2, 0x017f);
pub(crate) const RBBMIF_TIMEOUT_DIS: Reg = Reg::extracted(2, 0x0183);
pub(crate) const RBBMIF_TIMEOUT_DIS_2: Reg = Reg::extracted(2, 0x0184);

pub(crate) const DIG0_DIG_BE_CLK_CNTL: Reg = Reg::extracted(2, 0x20bb);
pub(crate) const DIG0_DIG_BE_EN_CNTL: Reg = Reg::extracted(2, 0x20bd);
pub(crate) const DIG0_DIG_BE_CNTL: Reg = Reg::extracted(2, 0x20bc);
pub(crate) const DIG0_DIG_FE_EN_CNTL: Reg = Reg::extracted(2, 0x2095);
pub(crate) const DIG0_DIG_FE_CNTL: Reg = Reg::extracted(2, 0x2093);
pub(crate) const DIG_INSTANCES: u8 = 4;
pub(crate) const DIG_INSTANCE_DWORDS: u32 = 0x0124;

pub(crate) const HPD0_DC_HPD_INT_STATUS: Reg = Reg::extracted(2, 0x175a);
pub(crate) const HPD0_DC_HPD_INT_CONTROL: Reg = Reg::extracted(2, 0x175b);
pub(crate) const HPD0_DC_HPD_TOGGLE_FILT_CNTL: Reg = Reg::extracted(2, 0x175e);
pub(crate) const HPD_INSTANCES: u8 = 4;
pub(crate) const HPD_INSTANCE_DWORDS: u32 = 0x0008;

pub(crate) const DP0_DP_LINK_CNTL: Reg = Reg::extracted(2, 0x211e);
pub(crate) const DP0_DP_VID_STREAM_CNTL: Reg = Reg::extracted(2, 0x2122);
pub(crate) const DP_INSTANCES: u8 = 4;
pub(crate) const DP_INSTANCE_DWORDS: u32 = 0x0124;

pub(crate) const OTG0_OTG_CONTROL: Reg = Reg::extracted(2, 0x1b43);
pub(crate) const OTG0_OTG_INTERLACE_CONTROL: Reg = Reg::extracted(2, 0x1b45);
pub(crate) const OTG0_OTG_H_TOTAL: Reg = Reg::extracted(2, 0x1b2a);
pub(crate) const OTG0_OTG_H_BLANK_START_END: Reg = Reg::extracted(2, 0x1b2b);
pub(crate) const OTG0_OTG_H_SYNC_A: Reg = Reg::extracted(2, 0x1b2c);
pub(crate) const OTG0_OTG_H_SYNC_A_CNTL: Reg = Reg::extracted(2, 0x1b2d);
pub(crate) const OTG0_OTG_V_TOTAL: Reg = Reg::extracted(2, 0x1b2f);
pub(crate) const OTG0_OTG_V_BLANK_START_END: Reg = Reg::extracted(2, 0x1b38);
pub(crate) const OTG0_OTG_V_SYNC_A: Reg = Reg::extracted(2, 0x1b39);
pub(crate) const OTG0_OTG_V_SYNC_A_CNTL: Reg = Reg::extracted(2, 0x1b3a);
pub(crate) const OTG0_OTG_H_TIMING_CNTL: Reg = Reg::extracted(2, 0x1b2e);
pub(crate) const OTG0_OTG_STATUS_POSITION: Reg = Reg::extracted(2, 0x1b4a);
pub(crate) const OTG0_OTG_STATUS_FRAME_COUNT: Reg = Reg::extracted(2, 0x1b4d);
#[cfg(any(test, feature = "mock"))]
pub(crate) const OTG0_OTG_VSTARTUP_PARAM: Reg = Reg::extracted(2, 0x1b85);
pub(crate) const OTG0_OTG_GLOBAL_SYNC_STATUS: Reg = Reg::extracted(2, 0x1b88);
pub(crate) const OTG0_OTG_CRC_CNTL: Reg = Reg::extracted(2, 0x1b65);
pub(crate) const OTG0_OTG_CRC0_WINDOWA_X_CONTROL: Reg = Reg::extracted(2, 0x1b66);
pub(crate) const OTG0_OTG_CRC0_WINDOWA_Y_CONTROL: Reg = Reg::extracted(2, 0x1b67);
pub(crate) const OTG0_OTG_CRC0_WINDOWB_X_CONTROL: Reg = Reg::extracted(2, 0x1b68);
pub(crate) const OTG0_OTG_CRC0_WINDOWB_Y_CONTROL: Reg = Reg::extracted(2, 0x1b69);
pub(crate) const OTG0_OTG_CRC0_DATA_RG: Reg = Reg::extracted(2, 0x1b6a);
pub(crate) const OTG0_OTG_CRC0_DATA_B: Reg = Reg::extracted(2, 0x1b6b);
pub(crate) const OTG_INSTANCES: u8 = 4;
pub(crate) const OTG_INSTANCE_DWORDS: u32 = 0x0080;

pub(crate) const OTG0_PIXEL_RATE_CNTL: Reg = Reg::extracted(1, 0x0080);
pub(crate) const OTG_PIXEL_RATE_INSTANCES: u8 = 6;
pub(crate) const OTG_PIXEL_RATE_INSTANCE_DWORDS: u32 = 0x0004;

pub(crate) const DP_DTO0_PHASE: Reg = Reg::extracted(1, 0x0081);
pub(crate) const DP_DTO0_MODULO: Reg = Reg::extracted(1, 0x0082);
pub(crate) const DP_DTO_INSTANCES: u8 = 6;
pub(crate) const DP_DTO_INSTANCE_DWORDS: u32 = 0x0004;

pub(crate) const OTG_PIXEL_RATE_DIV: Reg = Reg::extracted(1, 0x006f);

pub(crate) const ODM0_OPTC_DATA_SOURCE_SELECT: Reg = Reg::extracted(2, 0x1acb);
pub(crate) const ODM_INSTANCES: u8 = 4;
pub(crate) const ODM_INSTANCE_DWORDS: u32 = 0x0010;

pub(crate) const MPC_OUT0_MUX: Reg = Reg::extracted(3, 0x02f2);
pub(crate) const MPC_OUT_INSTANCES: u8 = 4;
pub(crate) const MPC_OUT_INSTANCE_DWORDS: u32 = 0x0004;

pub(crate) const MPCC0_MPCC_OPP_ID: Reg = Reg::extracted(3, 0x0002);
pub(crate) const MPCC0_MPCC_BOT_SEL: Reg = Reg::extracted(3, 0x0001);
pub(crate) const MPCC0_MPCC_TOP_SEL: Reg = Reg::extracted(3, 0x0000);
pub(crate) const MPCC_INSTANCES: u8 = 4;
pub(crate) const MPCC_INSTANCE_DWORDS: u32 = 0x0015;

pub(crate) const HUBP0_DCHUBP_CNTL: Reg = Reg::extracted(2, 0x05f4);
pub(crate) const HUBP0_DCSURF_SURFACE_CONFIG: Reg = Reg::extracted(2, 0x05e5);
pub(crate) const HUBP0_DCSURF_PRI_VIEWPORT_START: Reg = Reg::extracted(2, 0x05e9);
pub(crate) const HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION: Reg = Reg::extracted(2, 0x05eb);
pub(crate) const HUBPREQ0_DCSURF_SURFACE_PITCH: Reg = Reg::extracted(2, 0x0607);
pub(crate) const HUBPRET0_HUBPRET_CONTROL: Reg = Reg::extracted(2, 0x066d);
pub(crate) const HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS: Reg = Reg::extracted(2, 0x060a);
pub(crate) const HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH: Reg = Reg::extracted(2, 0x060b);
pub(crate) const HUBPREQ0_DCSURF_FLIP_CONTROL: Reg = Reg::extracted(2, 0x0613);
pub(crate) const HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT: Reg = Reg::extracted(2, 0x0617);
pub(crate) const HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE: Reg = Reg::extracted(2, 0x061c);
pub(crate) const HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH: Reg = Reg::extracted(2, 0x061d);
pub(crate) const HUBP_INSTANCES: u8 = 4;
pub(crate) const HUBP_INSTANCE_DWORDS: u32 = 0x00dc;

pub(crate) const DP_AUX0_AUX_CONTROL_AUX_EN: Field = Field::extracted(0, 0x00000001);
pub(crate) const DP_AUX0_AUX_CONTROL_AUX_RESET: Field = Field::extracted(4, 0x00000010);
pub(crate) const DP_AUX0_AUX_CONTROL_AUX_RESET_DONE: Field = Field::extracted(5, 0x00000020);
pub(crate) const DP_AUX0_AUX_CONTROL_AUX_LS_READ_EN: Field = Field::extracted(8, 0x00000100);
pub(crate) const DP_AUX0_AUX_CONTROL_AUX_HPD_SEL: Field = Field::extracted(20, 0x00700000);
pub(crate) const DP_AUX0_AUX_ARB_CONTROL_AUX_REG_RW_CNTL_STATUS: Field = Field::extracted(2, 0x0000000c);
pub(crate) const DP_AUX0_AUX_ARB_CONTROL_AUX_SW_USE_AUX_REG_REQ: Field = Field::extracted(16, 0x00010000);
pub(crate) const DP_AUX0_AUX_ARB_CONTROL_AUX_SW_DONE_USING_AUX_REG: Field = Field::extracted(17, 0x00020000);
pub(crate) const DP_AUX0_AUX_SW_CONTROL_AUX_SW_GO: Field = Field::extracted(0, 0x00000001);
pub(crate) const DP_AUX0_AUX_SW_CONTROL_AUX_SW_START_DELAY: Field = Field::extracted(4, 0x000000f0);
pub(crate) const DP_AUX0_AUX_SW_CONTROL_AUX_SW_WR_BYTES: Field = Field::extracted(16, 0x001f0000);
pub(crate) const DP_AUX0_AUX_INTERRUPT_CONTROL_AUX_SW_DONE_ACK: Field = Field::extracted(1, 0x00000002);
pub(crate) const DP_AUX0_AUX_SW_DATA_AUX_SW_DATA_RW: Field = Field::extracted(0, 0x00000001);
pub(crate) const DP_AUX0_AUX_SW_DATA_AUX_SW_DATA: Field = Field::extracted(8, 0x0000ff00);
pub(crate) const DP_AUX0_AUX_SW_DATA_AUX_SW_INDEX: Field = Field::extracted(16, 0x001f0000);
pub(crate) const DP_AUX0_AUX_SW_DATA_AUX_SW_AUTOINCREMENT_DISABLE: Field = Field::extracted(31, 0x80000000);
pub(crate) const DP_AUX0_AUX_SW_STATUS_AUX_SW_DONE: Field = Field::extracted(0, 0x00000001);
pub(crate) const DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_TIMEOUT_STATE: Field = Field::extracted(4, 0x00000070);
pub(crate) const DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_TIMEOUT: Field = Field::extracted(7, 0x00000080);
pub(crate) const DP_AUX0_AUX_SW_STATUS_AUX_SW_HPD_DISCON: Field = Field::extracted(9, 0x00000200);
pub(crate) const DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_INVALID_STOP: Field = Field::extracted(14, 0x00004000);
pub(crate) const DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_RECV_NO_DET: Field = Field::extracted(20, 0x00100000);
pub(crate) const DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_RECV_INVALID_H: Field = Field::extracted(22, 0x00400000);
pub(crate) const DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_RECV_INVALID_L: Field = Field::extracted(23, 0x00800000);
pub(crate) const DP_AUX0_AUX_SW_STATUS_AUX_SW_REPLY_BYTE_COUNT: Field = Field::extracted(24, 0x1f000000);
pub(crate) const DC_GPIO_DDC1_MASK_DC_GPIO_DDC1CLK_MASK: Field = Field::extracted(0, 0x00000001);
pub(crate) const DC_GPIO_DDC1_MASK_DC_GPIO_DDC1DATA_MASK: Field = Field::extracted(8, 0x00000100);
pub(crate) const DC_GPIO_DDC1_MASK_AUX_PAD1_MODE: Field = Field::extracted(16, 0x00010000);
pub(crate) const DC_GPIO_AUX_CTRL_5_DDC_PAD1_I2CMODE: Field = Field::extracted(12, 0x00001000);
pub(crate) const DC_GPIO_AUX_CTRL_5_DDC_PAD2_I2CMODE: Field = Field::extracted(13, 0x00002000);
pub(crate) const DC_GPIO_AUX_CTRL_5_DDC_PAD3_I2CMODE: Field = Field::extracted(14, 0x00004000);
pub(crate) const DC_GPIO_AUX_CTRL_5_DDC_PAD4_I2CMODE: Field = Field::extracted(15, 0x00008000);
pub(crate) const DC_GPIO_HPD_A_DC_GPIO_HPD1_A: Field = Field::extracted(0, 0x00000001);
pub(crate) const DC_GPIO_HPD_A_DC_GPIO_HPD2_A: Field = Field::extracted(8, 0x00000100);
pub(crate) const DC_GPIO_HPD_A_DC_GPIO_HPD3_A: Field = Field::extracted(16, 0x00010000);
pub(crate) const DC_GPIO_HPD_A_DC_GPIO_HPD4_A: Field = Field::extracted(24, 0x01000000);
pub(crate) const RBBMIF_TIMEOUT_RBBMIF_TIMEOUT_DELAY: Field = Field::extracted(0, 0x000fffff);
pub(crate) const RBBMIF_TIMEOUT_RBBMIF_TIMEOUT_TO_REQ_HOLD: Field = Field::extracted(20, 0xfff00000);
pub(crate) const DIG0_DIG_BE_CLK_CNTL_DIG_BE_MODE: Field = Field::extracted(0, 0x00000007);
pub(crate) const DIG0_DIG_BE_CLK_CNTL_DIG_BE_CLK_EN: Field = Field::extracted(4, 0x00000010);
pub(crate) const DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE: Field = Field::extracted(0, 0x00000001);
pub(crate) const DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT: Field = Field::extracted(8, 0x00007f00);
pub(crate) const DIG0_DIG_BE_CNTL_DIG_HPD_SELECT: Field = Field::extracted(28, 0x70000000);
pub(crate) const DIG0_DIG_FE_EN_CNTL_DIG_FE_ENABLE: Field = Field::extracted(0, 0x00000001);
pub(crate) const DIG0_DIG_FE_CNTL_DIG_SOURCE_SELECT: Field = Field::extracted(0, 0x00000007);
pub(crate) const HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE: Field = Field::extracted(1, 0x00000002);
#[cfg(any(test, feature = "mock"))]
pub(crate) const HPD0_DC_HPD_INT_STATUS_DC_HPD_INT_STATUS: Field = Field::extracted(0, 0x00000001);
pub(crate) const HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE_DELAYED: Field = Field::extracted(4, 0x00000010);
#[cfg(any(test, feature = "mock"))]
pub(crate) const HPD0_DC_HPD_INT_STATUS_DC_HPD_RX_INT_STATUS: Field = Field::extracted(8, 0x00000100);
pub(crate) const HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_ACK: Field = Field::extracted(0, 0x00000001);
pub(crate) const HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_POLARITY: Field = Field::extracted(8, 0x00000100);
pub(crate) const HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_EN: Field = Field::extracted(16, 0x00010000);
pub(crate) const HPD0_DC_HPD_INT_CONTROL_DC_HPD_RX_INT_ACK: Field = Field::extracted(20, 0x00100000);
pub(crate) const HPD0_DC_HPD_INT_CONTROL_DC_HPD_RX_INT_EN: Field = Field::extracted(24, 0x01000000);
pub(crate) const HPD0_DC_HPD_TOGGLE_FILT_CNTL_DC_HPD_CONNECT_INT_DELAY: Field = Field::extracted(0, 0x000000ff);
pub(crate) const HPD0_DC_HPD_TOGGLE_FILT_CNTL_DC_HPD_DISCONNECT_INT_DELAY: Field = Field::extracted(20, 0x0ff00000);
pub(crate) const DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE: Field = Field::extracted(4, 0x00000010);
pub(crate) const DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE: Field = Field::extracted(0, 0x00000001);
pub(crate) const OTG0_OTG_CONTROL_OTG_MASTER_EN: Field = Field::extracted(0, 0x00000001);
pub(crate) const OTG0_OTG_INTERLACE_CONTROL_OTG_INTERLACE_ENABLE: Field = Field::extracted(0, 0x00000001);
pub(crate) const OTG0_OTG_H_TOTAL_OTG_H_TOTAL: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_START: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_END: Field = Field::extracted(16, 0x7fff0000);
pub(crate) const OTG0_OTG_H_SYNC_A_OTG_H_SYNC_A_START: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_H_SYNC_A_OTG_H_SYNC_A_END: Field = Field::extracted(16, 0x7fff0000);
pub(crate) const OTG0_OTG_H_SYNC_A_CNTL_OTG_H_SYNC_A_POL: Field = Field::extracted(0, 0x00000001);
pub(crate) const OTG0_OTG_V_TOTAL_OTG_V_TOTAL: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_START: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_END: Field = Field::extracted(16, 0x7fff0000);
pub(crate) const OTG0_OTG_V_SYNC_A_OTG_V_SYNC_A_START: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_V_SYNC_A_OTG_V_SYNC_A_END: Field = Field::extracted(16, 0x7fff0000);
pub(crate) const OTG0_OTG_V_SYNC_A_CNTL_OTG_V_SYNC_A_POL: Field = Field::extracted(0, 0x00000001);
pub(crate) const OTG0_OTG_H_TIMING_CNTL_OTG_H_TIMING_DIV_MODE_CURR: Field = Field::extracted(16, 0x00030000);
pub(crate) const OTG0_OTG_STATUS_POSITION_OTG_VERT_COUNT: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_STATUS_POSITION_OTG_HORZ_COUNT: Field = Field::extracted(16, 0x7fff0000);
pub(crate) const OTG0_OTG_STATUS_FRAME_COUNT_OTG_FRAME_COUNT: Field = Field::extracted(0, 0x00ffffff);
#[cfg(any(test, feature = "mock"))]
pub(crate) const OTG0_OTG_VSTARTUP_PARAM_VSTARTUP_START: Field = Field::extracted(0, 0x000003ff);
pub(crate) const OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_INT_EN: Field = Field::extracted(0, 0x00000001);
#[cfg(any(test, feature = "mock"))]
pub(crate) const OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_EVENT_OCCURRED: Field = Field::extracted(2, 0x00000004);
#[cfg(any(test, feature = "mock"))]
pub(crate) const OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_INT_STATUS: Field = Field::extracted(3, 0x00000008);
pub(crate) const OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_EVENT_CLEAR: Field = Field::extracted(4, 0x00000010);
pub(crate) const OTG0_OTG_CRC_CNTL_OTG_CRC_EN: Field = Field::extracted(0, 0x00000001);
pub(crate) const OTG0_OTG_CRC_CNTL_OTG_CRC_CONT_EN: Field = Field::extracted(4, 0x00000010);
pub(crate) const OTG0_OTG_CRC_CNTL_OTG_CRC0_SELECT: Field = Field::extracted(20, 0x00700000);
pub(crate) const OTG0_OTG_CRC0_WINDOWA_X_CONTROL_OTG_CRC0_WINDOWA_X_START: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_CRC0_WINDOWA_X_CONTROL_OTG_CRC0_WINDOWA_X_END: Field = Field::extracted(16, 0x7fff0000);
pub(crate) const OTG0_OTG_CRC0_WINDOWA_Y_CONTROL_OTG_CRC0_WINDOWA_Y_START: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_CRC0_WINDOWA_Y_CONTROL_OTG_CRC0_WINDOWA_Y_END: Field = Field::extracted(16, 0x7fff0000);
pub(crate) const OTG0_OTG_CRC0_WINDOWB_X_CONTROL_OTG_CRC0_WINDOWB_X_START: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_CRC0_WINDOWB_X_CONTROL_OTG_CRC0_WINDOWB_X_END: Field = Field::extracted(16, 0x7fff0000);
pub(crate) const OTG0_OTG_CRC0_WINDOWB_Y_CONTROL_OTG_CRC0_WINDOWB_Y_START: Field = Field::extracted(0, 0x00007fff);
pub(crate) const OTG0_OTG_CRC0_WINDOWB_Y_CONTROL_OTG_CRC0_WINDOWB_Y_END: Field = Field::extracted(16, 0x7fff0000);
pub(crate) const OTG0_OTG_CRC0_DATA_RG_CRC0_R_CR: Field = Field::extracted(0, 0x0000ffff);
pub(crate) const OTG0_OTG_CRC0_DATA_RG_CRC0_G_Y: Field = Field::extracted(16, 0xffff0000);
pub(crate) const OTG0_OTG_CRC0_DATA_B_CRC0_B_CB: Field = Field::extracted(0, 0x0000ffff);
pub(crate) const OTG0_PIXEL_RATE_CNTL_DP_DTO0_ENABLE: Field = Field::extracted(4, 0x00000010);
pub(crate) const OTG_PIXEL_RATE_DIV_DPDTO0_INT: Field = Field::extracted(1, 0x0000001e);
pub(crate) const OTG_PIXEL_RATE_DIV_DPDTO1_INT: Field = Field::extracted(6, 0x000003c0);
pub(crate) const OTG_PIXEL_RATE_DIV_DPDTO2_INT: Field = Field::extracted(11, 0x00007800);
pub(crate) const OTG_PIXEL_RATE_DIV_DPDTO3_INT: Field = Field::extracted(16, 0x000f0000);
pub(crate) const ODM0_OPTC_DATA_SOURCE_SELECT_OPTC_NUM_OF_INPUT_SEGMENT: Field = Field::extracted(0, 0x00000003);
pub(crate) const ODM0_OPTC_DATA_SOURCE_SELECT_OPTC_SEG0_SRC_SEL: Field = Field::extracted(16, 0x000f0000);
pub(crate) const MPC_OUT0_MUX_MPC_OUT_MUX: Field = Field::extracted(0, 0x0000000f);
pub(crate) const MPCC0_MPCC_OPP_ID_MPCC_OPP_ID: Field = Field::extracted(0, 0x0000000f);
pub(crate) const MPCC0_MPCC_BOT_SEL_MPCC_BOT_SEL: Field = Field::extracted(0, 0x0000000f);
pub(crate) const MPCC0_MPCC_TOP_SEL_MPCC_TOP_SEL: Field = Field::extracted(0, 0x0000000f);
pub(crate) const HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN: Field = Field::extracted(0, 0x00000001);
pub(crate) const HUBP0_DCSURF_SURFACE_CONFIG_SURFACE_PIXEL_FORMAT: Field = Field::extracted(0, 0x0000007f);
pub(crate) const HUBP0_DCSURF_SURFACE_CONFIG_ROTATION_ANGLE: Field = Field::extracted(8, 0x00000300);
pub(crate) const HUBP0_DCSURF_SURFACE_CONFIG_H_MIRROR_EN: Field = Field::extracted(10, 0x00000400);
pub(crate) const HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH: Field = Field::extracted(0, 0x00003fff);
pub(crate) const HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT: Field = Field::extracted(16, 0x3fff0000);
pub(crate) const HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH: Field = Field::extracted(0, 0x0000ffff);
pub(crate) const HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CB_B: Field = Field::extracted(20, 0x00300000);
pub(crate) const HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CR_R: Field = Field::extracted(22, 0x00c00000);
pub(crate) const HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_PRIMARY_SURFACE_ADDRESS_HIGH: Field = Field::extracted(0, 0x0000ffff);
pub(crate) const HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_TYPE: Field = Field::extracted(1, 0x00000002);
pub(crate) const HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_PENDING: Field = Field::extracted(8, 0x00000100);
pub(crate) const HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_MODE_FOR_STEREOSYNC: Field = Field::extracted(12, 0x00003000);
pub(crate) const HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_IN_STEREOSYNC: Field = Field::extracted(16, 0x00010000);
pub(crate) const HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_INT_MASK: Field = Field::extracted(0, 0x00000001);
pub(crate) const HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_CLEAR: Field = Field::extracted(8, 0x00000100);
#[cfg(any(test, feature = "mock"))]
pub(crate) const HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_OCCURRED: Field = Field::extracted(16, 0x00010000);
#[cfg(any(test, feature = "mock"))]
pub(crate) const HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_INT_STATUS: Field = Field::extracted(17, 0x00020000);
pub(crate) const HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_SURFACE_EARLIEST_INUSE_ADDRESS_HIGH: Field = Field::extracted(0, 0x0000ffff);

pub(crate) const DCN_1_0__SRCID__DC_D1_OTG_VSTARTUP: u8 = 0x3c;
pub(crate) const DCN_1_0__SRCID__DC_D2_OTG_VSTARTUP: u8 = 0x3d;
pub(crate) const DCN_1_0__SRCID__DC_D3_OTG_VSTARTUP: u8 = 0x3e;
pub(crate) const DCN_1_0__SRCID__DC_D4_OTG_VSTARTUP: u8 = 0x3f;
pub(crate) const DCN_1_0__SRCID__HUBP0_FLIP_INTERRUPT: u8 = 0x4f;
pub(crate) const DCN_1_0__SRCID__HUBP1_FLIP_INTERRUPT: u8 = 0x50;
pub(crate) const DCN_1_0__SRCID__HUBP2_FLIP_INTERRUPT: u8 = 0x51;
pub(crate) const DCN_1_0__SRCID__HUBP3_FLIP_INTERRUPT: u8 = 0x52;
pub(crate) const DCN_1_0__SRCID__DC_HPD1_INT: u8 = 0x09;
pub(crate) const DCN_1_0__CTXID__DC_HPD1_INT: u8 = 0x00;
pub(crate) const DCN_1_0__CTXID__DC_HPD2_INT: u8 = 0x01;
pub(crate) const DCN_1_0__CTXID__DC_HPD3_INT: u8 = 0x02;
pub(crate) const DCN_1_0__CTXID__DC_HPD4_INT: u8 = 0x03;
pub(crate) const DCN_1_0__CTXID__DC_HPD1_RX_INT: u8 = 0x06;
pub(crate) const DCN_1_0__CTXID__DC_HPD2_RX_INT: u8 = 0x07;
pub(crate) const DCN_1_0__CTXID__DC_HPD3_RX_INT: u8 = 0x08;
pub(crate) const DCN_1_0__CTXID__DC_HPD4_RX_INT: u8 = 0x09;
