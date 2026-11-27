use stel_compiler::{ExportFormat, PixelShader, PixelTailKey};
use stel_core::gc::v12_0_cb::{ColorTarget, TARGETS};
use stel_core::gc::{v12_0_cb_defs as e, v12_0_regs as r};

use super::blend::Blend;
use super::draw::Rendering;

/// Format-matched pixel export state computed from the active render targets,
/// blend state, and pixel shader record (`ac_choose_spi_color_formats` +
/// `ac_set_sx_downconvert_state_for_mrt`).
#[derive(Clone, Copy)]
pub(crate) struct PixelExportState {
    pub tail_key: PixelTailKey,
    pub col_format: u32,
    pub cb_shader_mask: u32,
    pub sx_ps_downconvert: u32,
    pub sx_blend_opt_epsilon: u32,
    pub sx_blend_opt_control: u32,
}

fn export_format_to_hw(f: ExportFormat) -> u32 {
    match f {
        ExportFormat::Zero => e::SPI_SHADER_ZERO,
        ExportFormat::R32 => e::SPI_SHADER_32_R,
        ExportFormat::Gr32 => e::SPI_SHADER_32_GR,
        ExportFormat::Ar32 => e::SPI_SHADER_32_AR,
        ExportFormat::Fp16Abgr => e::SPI_SHADER_FP16_ABGR,
        ExportFormat::Unorm16Abgr => e::SPI_SHADER_UNORM16_ABGR,
        ExportFormat::Snorm16Abgr => e::SPI_SHADER_SNORM16_ABGR,
        ExportFormat::Uint16Abgr => e::SPI_SHADER_UINT16_ABGR,
        ExportFormat::Sint16Abgr => e::SPI_SHADER_SINT16_ABGR,
        ExportFormat::Abgr32 => e::SPI_SHADER_32_ABGR,
    }
}

/// Choose the GFX12 SPI color export format for one active color target
/// (`ac_choose_spi_color_formats` with RB+ enabled on GFX12).
fn choose_export_format(t: &ColorTarget) -> (ExportFormat, bool) {
    let f = t.format.format;
    let n = t.format.number;
    let sw = t.format.swap;
    match f {
        e::COLOR_8_8_8_8 => {
            if n == e::NUMBER_UINT {
                (ExportFormat::Uint16Abgr, true)
            } else if n == e::NUMBER_SINT {
                (ExportFormat::Sint16Abgr, true)
            } else {
                (ExportFormat::Fp16Abgr, false)
            }
        }
        e::COLOR_32 => {
            if sw == e::SWAP_STD {
                (ExportFormat::R32, false)
            } else {
                (ExportFormat::Ar32, false)
            }
        }
        e::COLOR_32_32_32_32 | e::COLOR_8_24 | e::COLOR_24_8 | e::COLOR_X24_8_32_FLOAT => {
            (ExportFormat::Abgr32, false)
        }
        _ => {
            if n == e::NUMBER_UINT {
                (ExportFormat::Uint16Abgr, false)
            } else if n == e::NUMBER_SINT {
                (ExportFormat::Sint16Abgr, false)
            } else {
                (ExportFormat::Abgr32, false)
            }
        }
    }
}

/// Compact non-zero nibbles of `SPI_SHADER_COL_FORMAT` (`radv_compact_spi_shader_col_format`).
fn compact_spi_col_format(raw: u32) -> u32 {
    let mut out = 0u32;
    let mut mrt = 0u32;
    for i in 0..TARGETS {
        let f = (raw >> (i * 4)) & 0xf;
        if f != 0 {
            out |= f << (mrt * 4);
            mrt += 1;
        }
    }
    out
}

pub(crate) fn build_pixel_export_state(
    rendering: &Rendering,
    blend: &Blend,
    ps: &PixelShader,
) -> PixelExportState {
    let dual_src_target =
        rendering.colors[0].filter(|_| blend.dual_source() && ps.dual_src_written);
    let mut formats = [ExportFormat::Zero; TARGETS];
    let mut int8_mask = 0u8;
    let mut raw_col_format = 0u32;
    let mut cb_shader_mask = 0u32;
    let mut sx_ps_downconvert = 0u32;
    let mut sx_blend_opt_epsilon = 0u32;
    let mut sx_blend_opt_control = 0u32;

    for i in 0..TARGETS {
        let Some(t) = rendering.colors[i] else {
            if i == 1
                && let Some(t0) = dual_src_target
            {
                let (ef, is_int8) = choose_export_format(&t0);
                formats[1] = ef;
                if is_int8 {
                    int8_mask |= 1 << 1;
                }
                raw_col_format |= export_format_to_hw(ef) << 4;
                cb_shader_mask |= 0xf << 4;
            }
            continue;
        };
        let mask = blend.attachments[i].write_mask & 0xf;
        let written = (ps.outputs_written >> i) & 1 != 0;
        let (ef, is_int8) = if written && mask != 0 {
            choose_export_format(&t)
        } else {
            (ExportFormat::Zero, false)
        };
        formats[i] = ef;
        if is_int8 {
            int8_mask |= 1 << i;
        }
        let hw_fmt = export_format_to_hw(ef);
        raw_col_format |= hw_fmt << (i * 4);
        if ef != ExportFormat::Zero {
            cb_shader_mask |= 0xf << (i * 4);
        }

        // SX downconvert and blend opt rules (`ac_set_sx_downconvert_state_for_mrt`).
        let mut has_alpha = !t.format.no_alpha;
        let mut has_rgb = if t.format.format == e::COLOR_32 {
            !has_alpha
        } else {
            true
        };
        if mask & 0x7 == 0 {
            has_rgb = false;
        }
        if mask & 0x8 == 0 {
            has_alpha = false;
        }
        if ef == ExportFormat::Zero {
            has_rgb = false;
            has_alpha = false;
        }
        if !has_rgb {
            sx_blend_opt_control |=
                r::SX_BLEND_OPT_CONTROL_MRT0_COLOR_OPT_DISABLE.mask() << (i * 4);
        }
        if !has_alpha {
            sx_blend_opt_control |=
                r::SX_BLEND_OPT_CONTROL_MRT0_ALPHA_OPT_DISABLE.mask() << (i * 4);
        }
        let is_fp16 = ef == ExportFormat::Fp16Abgr;
        let is_int16 = matches!(ef, ExportFormat::Uint16Abgr | ExportFormat::Sint16Abgr);
        match t.format.format {
            e::COLOR_8_8_8_8 if is_fp16 || is_int16 => {
                sx_ps_downconvert |= e::SX_RT_EXPORT_8_8_8_8 << (i * 4);
                if t.format.number != e::NUMBER_SRGB {
                    sx_blend_opt_epsilon |= e::E_8BIT_FORMAT_0_5 << (i * 4);
                }
            }
            e::COLOR_32 if t.format.swap == e::SWAP_STD && ef == ExportFormat::R32 => {
                sx_ps_downconvert |= e::SX_RT_EXPORT_32_R << (i * 4);
            }
            _ => {}
        }
    }

    let mut col_format = compact_spi_col_format(raw_col_format);
    if col_format == 0 && !ps.writes_depth {
        col_format = e::SPI_SHADER_32_R;
    }
    if sx_ps_downconvert == 0 {
        sx_ps_downconvert = e::SX_RT_EXPORT_32_R;
    }

    let tail_key = PixelTailKey {
        formats,
        written_mask: ps.outputs_written,
        dual_src: dual_src_target.is_some(),
        writes_depth: ps.writes_depth,
        depth_vgpr: ps.depth_vgpr,
        int8_mask,
        int10_mask: 0,
    };

    PixelExportState {
        tail_key,
        col_format,
        cb_shader_mask,
        sx_ps_downconvert,
        sx_blend_opt_epsilon,
        sx_blend_opt_control,
    }
}
