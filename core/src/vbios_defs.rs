//! Where a vbios image keeps its length and its header, and the layouts and ids of the atom tables that say how a board is wired.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/include/atomfirmware.h`
//! - `drivers/gpu/drm/amd/amdgpu/ObjectID.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

pub(crate) const OFFSET_TO_ATOM_ROM_HEADER_POINTER: usize = 0x00000048;
pub(crate) const OFFSET_TO_ATOM_ROM_IMAGE_SIZE: usize = 0x00000002;

pub(crate) const ATOM_I2C_RECORD_TYPE: u8 = 0x01;
pub(crate) const ATOM_HPD_INT_RECORD_TYPE: u8 = 0x02;
pub(crate) const ATOM_CONNECTOR_SPEED_UPTO: u8 = 0x04;
pub(crate) const ATOM_RECORD_END_TYPE: u8 = 0xff;
pub(crate) const I2C_HW_CAP: u8 = 0x80;

pub(crate) const GRAPH_OBJECT_TYPE_ENCODER: u16 = 0x0002;
pub(crate) const GRAPH_OBJECT_TYPE_CONNECTOR: u16 = 0x0003;
pub(crate) const OBJECT_ID_MASK: u16 = 0x00ff;
pub(crate) const ENUM_ID_MASK: u16 = 0x0700;
pub(crate) const OBJECT_TYPE_MASK: u16 = 0x7000;
pub(crate) const ENUM_ID_SHIFT: u16 = 0x0008;
pub(crate) const OBJECT_TYPE_SHIFT: u16 = 0x000c;
pub(crate) const CONNECTOR_OBJECT_ID_DISPLAYPORT: u16 = 0x0013;
pub(crate) const CONNECTOR_OBJECT_ID_HDMI_TYPE_A: u16 = 0x000c;
pub(crate) const ENCODER_OBJECT_ID_INTERNAL_UNIPHY: u16 = 0x001e;
pub(crate) const ENCODER_OBJECT_ID_INTERNAL_UNIPHY1: u16 = 0x0020;
pub(crate) const ENCODER_OBJECT_ID_INTERNAL_UNIPHY2: u16 = 0x0021;
pub(crate) const ENCODER_OBJECT_ID_INTERNAL_UNIPHY3: u16 = 0x0025;

pub(crate) const ATOM_TABLE_SIZE: usize = 4;
pub(crate) const ATOM_TABLE_STRUCTURESIZE: usize = 0;
pub(crate) const ATOM_TABLE_FORMAT_REVISION: usize = 2;
pub(crate) const ATOM_TABLE_CONTENT_REVISION: usize = 3;
pub(crate) const ATOM_ROM_HEADER_ATOM_BIOS_STRING: usize = 4;
pub(crate) const ATOM_ROM_HEADER_MASTERDATATABLE_OFFSET: usize = 32;
pub(crate) const ATOM_DATA_TABLES_GPIO_PIN_LUT: usize = 28;
pub(crate) const ATOM_DATA_TABLES_DISPLAYOBJECTINFO: usize = 48;
pub(crate) const DISPLAY_OBJECT_INFO_NUMBER_OF_PATH: usize = 6;
pub(crate) const DISPLAY_OBJECT_INFO_DISPLAY_PATH: usize = 8;
pub(crate) const DISPLAY_PATH_SIZE: usize = 16;
pub(crate) const DISPLAY_PATH_DISPLAY_OBJID: usize = 0;
pub(crate) const DISPLAY_PATH_DISP_RECORDOFFSET: usize = 2;
pub(crate) const DISPLAY_PATH_ENCODEROBJID: usize = 4;
pub(crate) const ATOM_RECORD_SIZE: usize = 2;
pub(crate) const ATOM_RECORD_RECORD_TYPE: usize = 0;
pub(crate) const ATOM_RECORD_RECORD_SIZE: usize = 1;
pub(crate) const I2C_RECORD_SIZE: usize = 4;
pub(crate) const I2C_RECORD_I2C_ID: usize = 2;
pub(crate) const HPD_RECORD_SIZE: usize = 4;
pub(crate) const HPD_RECORD_PIN_ID: usize = 2;
pub(crate) const SPEED_RECORD_SIZE: usize = 8;
pub(crate) const SPEED_RECORD_CONNECTOR_MAX_SPEED: usize = 2;
pub(crate) const GPIO_PIN_LUT_GPIO_PIN: usize = 4;
pub(crate) const GPIO_PIN_SIZE: usize = 8;
pub(crate) const GPIO_PIN_DATA_A_REG_INDEX: usize = 0;
pub(crate) const GPIO_PIN_GPIO_BITSHIFT: usize = 4;
pub(crate) const GPIO_PIN_GPIO_ID: usize = 6;
