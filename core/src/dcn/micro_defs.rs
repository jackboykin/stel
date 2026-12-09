//! What the display microcontroller's firmware and a driver agree on: its windows and where they lie in its own address space, its boot status, its inbox's entries and their header, the commands and side-channel requests the core makes of it.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/display/dmub/dmub_srv.h`
//! - `drivers/gpu/drm/amd/display/dmub/src/dmub_srv.c`
//! - `drivers/gpu/drm/amd/display/dmub/inc/dmub_cmd.h`
//! - `drivers/gpu/drm/amd/include/atomfirmware.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::reg::Field;

pub(crate) const DMUB_WINDOW_2_BSS_DATA: u8 = 0x02;
pub(crate) const DMUB_WINDOW_3_VBIOS: u8 = 0x03;
pub(crate) const DMUB_WINDOW_4_MAILBOX: u8 = 0x04;
pub(crate) const DMUB_WINDOW_5_TRACEBUFF: u8 = 0x05;
pub(crate) const DMUB_WINDOW_6_FW_STATE: u8 = 0x06;

pub(crate) const DMUB_CW3_BASE: u32 = 0x63000000;
pub(crate) const DMUB_CW4_BASE: u32 = 0x64000000;
pub(crate) const DMUB_CW5_BASE: u32 = 0x65000000;
pub(crate) const DMUB_CW6_BASE: u32 = 0x66000000;
pub(crate) const DMUB_REGION5_BASE: u32 = 0xa0000000;

pub(crate) const TRACE_BUFFER_ENTRY_OFFSET: u32 = 0x00000010;
pub(crate) const DMUB_RB_CMD_SIZE: u32 = 0x00000040;
pub(crate) const DMUB_RB_SIZE: u32 = 0x00002000;
pub(crate) const DMUB_FW_BOOT_STATUS_BIT_DAL_FIRMWARE: u32 = 0x00000001;
pub(crate) const DMUB_FW_BOOT_STATUS_BIT_MAILBOX_READY: u32 = 0x00000002;
#[cfg(any(test, feature = "mock"))]
pub(crate) const DMUB_FW_BOOT_STATUS_BIT_HW_POWER_INIT_DONE: u32 = 0x00000080;
pub(crate) const DMUB_GPINT__GET_FW_VERSION: u32 = 0x00000001;
pub(crate) const DMUB_GPINT__STOP_FW: u32 = 0x00000002;
pub(crate) const DMUB_GPINT__STOP_FW_RESPONSE: u32 = 0xdeaddead;
pub(crate) const DMUB_CMD__QUERY_FEATURE_CAPS: u32 = 0x00000006;
pub(crate) const DMUB_CMD__VBIOS: u32 = 0x00000080;
pub(crate) const DMUB_CMD__VBIOS_DIG1_TRANSMITTER_CONTROL: u32 = 0x00000001;

pub(crate) const ATOM_ENCODER_MODE_DP: u8 = 0x00;
pub(crate) const ATOM_TRANSMITTER_ACTION_DISABLE: u8 = 0x00;
pub(crate) const ATOM_TRANSMITTER_ACTION_ENABLE: u8 = 0x01;
pub(crate) const ATOM_TRANSMITTER_ACTION_SETUP_VSEMPH: u8 = 0x0b;

pub(crate) const CMD_HEADER_SIZE: usize = 4;
pub(crate) const CMD_HEADER_TYPE: Field = Field::extracted(0, 0x000000ff);
pub(crate) const CMD_HEADER_SUB_TYPE: Field = Field::extracted(8, 0x0000ff00);
pub(crate) const CMD_HEADER_RET_STATUS: Field = Field::extracted(16, 0x00010000);
pub(crate) const CMD_HEADER_PAYLOAD_BYTES: Field = Field::extracted(24, 0x3f000000);
pub(crate) const GPINT_COMMAND_CODE: Field = Field::extracted(16, 0x0fff0000);
pub(crate) const GPINT_STATUS: Field = Field::extracted(28, 0xf0000000);
pub(crate) const FEATURE_CAPS_SIZE: usize = 14;
pub(crate) const TX_CONTROL_SIZE: usize = 60;
pub(crate) const TX_CONTROL_PHYID: usize = 0;
pub(crate) const TX_CONTROL_ACTION: usize = 1;
pub(crate) const TX_CONTROL_DIGMODE: usize = 2;
pub(crate) const TX_CONTROL_DPLANESET: usize = 2;
pub(crate) const TX_CONTROL_LANENUM: usize = 3;
pub(crate) const TX_CONTROL_SYMCLK_10KHZ: usize = 4;
pub(crate) const TX_CONTROL_HPDSEL: usize = 8;
pub(crate) const TX_CONTROL_DIGFE_SEL: usize = 9;
pub(crate) const TX_CONTROL_CONNOBJ_ID: usize = 10;
