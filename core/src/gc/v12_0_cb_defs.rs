//! GFX12 colour-buffer and draw-state enumerant values (formats, number types, swaps, swizzle modes, resource types, raster and primitive modes, event types), and the ge rings' size fields.
//!
//! Generated mechanically from mesa mesa-26.3.1 (fec8830e9c94b1d67f3d8469467d5529fb2978cd)
//! `src/amd/registers/gfx12.json`, AMD's gfx12 register database, and addrlib's addrtypes.h.
//!
//! Upstream's copyright and license notice is in `NOTICE`.

use super::super::reg::Field;

pub const SPI_ATTRIBUTE_RING_SIZE_MEM_SIZE: Field = Field::extracted(0, 0x000000ff);
pub const GE_POS_RING_SIZE_MEM_SIZE: Field = Field::extracted(0, 0x00003fff);
pub const GE_PRIM_RING_SIZE_MEM_SIZE: Field = Field::extracted(0, 0x000007ff);
pub const COLOR_8_8_8_8: u32 = 10;
pub const COLOR_32: u32 = 4;
pub const COLOR_32_32_32_32: u32 = 14;
pub const NUMBER_UNORM: u32 = 0;
pub const NUMBER_UINT: u32 = 4;
pub const NUMBER_FLOAT: u32 = 7;
pub const SWAP_STD: u32 = 0;
pub const SWAP_ALT: u32 = 1;
pub const COLOR_INVALID: u32 = 0;
pub const CB_DISABLE: u32 = 0;
pub const CB_NORMAL: u32 = 1;
pub const ROP3_COPY: u32 = 204;
pub const Z_INVALID: u32 = 0;
pub const STENCIL_INVALID: u32 = 0;
pub const X_DRAW_TRIANGLES: u32 = 2;
pub const DI_PT_LINELIST: u32 = 2;
pub const PIXEL_PIPE_STAT_CONTROL: u32 = 56;
pub const PIXEL_PIPE_STAT_DUMP: u32 = 57;
pub const SQ_NON_EVENT: u32 = 38;
pub const NUMBER_SNORM: u32 = 1;
pub const NUMBER_SRGB: u32 = 6;
pub const NUMBER_SINT: u32 = 5;
pub const COLOR_8_24: u32 = 20;
pub const COLOR_24_8: u32 = 21;
pub const COLOR_X24_8_32_FLOAT: u32 = 22;
pub const FRAG_NEVER: u32 = 0;
pub const FRAG_LESS: u32 = 1;
pub const FRAG_EQUAL: u32 = 2;
pub const FRAG_LEQUAL: u32 = 3;
pub const FRAG_GREATER: u32 = 4;
pub const FRAG_NOTEQUAL: u32 = 5;
pub const FRAG_GEQUAL: u32 = 6;
pub const FRAG_ALWAYS: u32 = 7;
pub const STENCIL_8: u32 = 1;
pub const Z_16: u32 = 1;
pub const Z_32_FLOAT: u32 = 3;
pub const SPI_SHADER_ZERO: u32 = 0;
pub const SPI_SHADER_32_R: u32 = 1;
pub const SPI_SHADER_32_GR: u32 = 2;
pub const SPI_SHADER_32_AR: u32 = 3;
pub const SPI_SHADER_FP16_ABGR: u32 = 4;
pub const SPI_SHADER_UNORM16_ABGR: u32 = 5;
pub const SPI_SHADER_SNORM16_ABGR: u32 = 6;
pub const SPI_SHADER_UINT16_ABGR: u32 = 7;
pub const SPI_SHADER_SINT16_ABGR: u32 = 8;
pub const SPI_SHADER_32_ABGR: u32 = 9;
pub const SPI_SHADER_1COMP: u32 = 1;
pub const SPI_SHADER_4COMP: u32 = 4;
pub const SX_RT_EXPORT_32_R: u32 = 1;
pub const SX_RT_EXPORT_8_8_8_8: u32 = 5;
pub const E_10BIT_FORMAT_0_5: u32 = 2;
pub const E_8BIT_FORMAT_0_5: u32 = 6;
pub const E_6BIT_FORMAT_0_5: u32 = 10;
pub const E_5BIT_FORMAT_0_5: u32 = 12;
pub const E_4BIT_FORMAT_0_5: u32 = 14;
pub const POINTLIST: u32 = 0;
pub const LINESTRIP: u32 = 1;
pub const TRISTRIP: u32 = 2;
pub const LATE_Z: u32 = 0;
pub const EARLY_Z_THEN_LATE_Z: u32 = 1;
pub const DI_SRC_SEL_DMA: u32 = 0;
pub const DI_SRC_SEL_AUTO_INDEX: u32 = 2;
pub const BINNING_DISABLED: u32 = 3;
pub const ADDR3_LINEAR: u32 = 0;
pub const ADDR3_64KB_2D: u32 = 3;
pub const ADDR_RSRC_TEX_2D: u32 = 1;
pub const ADDR_RSRC_TEX_1D: u32 = 0;
pub const ADDR_RSRC_TEX_3D: u32 = 2;
