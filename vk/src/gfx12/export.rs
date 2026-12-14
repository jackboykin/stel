use stel_compiler::{ExportFormat, PixelShader, PixelTailKey};
use stel_core::gc::v12_0_cb::{ColorTarget, TARGETS};
use stel_core::gc::{v12_0_cb_defs as e, v12_0_regs as r};

use crate::blend::Blend;
use crate::draw::{Multisample, Rendering};

/// Format-matched pixel export state computed from the active render targets,
/// blend state, and pixel shader record (`ac_choose_spi_color_formats` +
/// `ac_set_sx_downconvert_state_for_mrt`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct PixelExportState {
    pub tail_key: PixelTailKey,
    pub col_format: u32,
    pub z_format: u32,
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

/// The export format the card requires of a target's format under rb+
/// (`ac_choose_spi_color_formats`), by whether the target blends and
/// whether alpha must reach it: the 16-bit normalized exports do not
/// blend, and the one and two channel exports carry no alpha.
fn choose_export_format(t: &ColorTarget, blends: bool, alpha: bool) -> ExportFormat {
    use ExportFormat as X;
    let f = t.format.format;
    let n = t.format.number;
    let sw = t.format.swap;
    let sixteen = match n {
        e::NUMBER_UINT => X::Uint16Abgr,
        e::NUMBER_SINT => X::Sint16Abgr,
        _ => X::Fp16Abgr,
    };
    let rg = sw == e::SWAP_STD || sw == e::SWAP_STD_REV;
    let [normal, with_alpha, blend, blend_alpha] = match f {
        e::COLOR_16 | e::COLOR_16_16 | e::COLOR_16_16_16_16
            if n == e::NUMBER_UNORM || n == e::NUMBER_SNORM =>
        {
            let norm = match n {
                e::NUMBER_UNORM => X::Unorm16Abgr,
                _ => X::Snorm16Abgr,
            };
            let (blend, blend_alpha) = match f {
                e::COLOR_16 if sw == e::SWAP_STD => (X::R32, X::Ar32),
                e::COLOR_16_16 if rg => (X::Gr32, X::Abgr32),
                e::COLOR_16 | e::COLOR_16_16 => (X::Ar32, X::Ar32),
                _ => (X::Abgr32, X::Abgr32),
            };
            [norm, norm, blend, blend_alpha]
        }
        e::COLOR_32 if sw == e::SWAP_STD => [X::R32, X::Ar32, X::R32, X::Ar32],
        e::COLOR_32_32 if rg => [X::Gr32, X::Abgr32, X::Gr32, X::Abgr32],
        e::COLOR_32 | e::COLOR_32_32 => [X::Ar32; 4],
        e::COLOR_32_32_32_32 | e::COLOR_8_24 | e::COLOR_24_8 | e::COLOR_X24_8_32_FLOAT => {
            [X::Abgr32; 4]
        }
        _ => [sixteen; 4],
    };
    match (blends, alpha) {
        (true, true) => blend_alpha,
        (false, true) => with_alpha,
        (true, false) => blend,
        (false, false) => normal,
    }
}

/// What the card converts a target's export down to, and the half step of
/// its narrowest channel for the blend shortcuts
/// (`ac_set_sx_downconvert_state_for_mrt`); none is no conversion.
fn downconvert(t: &ColorTarget, ef: ExportFormat) -> (u32, u32) {
    use ExportFormat as X;
    let fp16 = ef == X::Fp16Abgr;
    let int16 = matches!(ef, X::Uint16Abgr | X::Sint16Abgr);
    let norm16 = matches!(ef, X::Unorm16Abgr | X::Snorm16Abgr);
    let sw = t.format.swap;
    match t.format.format {
        e::COLOR_8 | e::COLOR_8_8 | e::COLOR_8_8_8_8 if fp16 || int16 => {
            let srgb = t.format.number == e::NUMBER_SRGB;
            (
                e::SX_RT_EXPORT_8_8_8_8,
                if srgb { 0 } else { e::E_8BIT_FORMAT_0_5 },
            )
        }
        e::COLOR_16 | e::COLOR_16_16 if fp16 || int16 || norm16 => {
            if sw == e::SWAP_STD || sw == e::SWAP_STD_REV {
                (e::SX_RT_EXPORT_16_16_GR, 0)
            } else {
                (e::SX_RT_EXPORT_16_16_AR, 0)
            }
        }
        e::COLOR_32 if sw == e::SWAP_STD && ef == X::R32 => (e::SX_RT_EXPORT_32_R, 0),
        e::COLOR_32 if sw == e::SWAP_ALT_REV && ef == X::Ar32 => (e::SX_RT_EXPORT_32_A, 0),
        e::COLOR_5_6_5 if fp16 => (e::SX_RT_EXPORT_5_6_5, e::E_6BIT_FORMAT_0_5),
        e::COLOR_1_5_5_5 | e::COLOR_5_5_5_1 if fp16 => {
            (e::SX_RT_EXPORT_1_5_5_5, e::E_5BIT_FORMAT_0_5)
        }
        e::COLOR_4_4_4_4 if fp16 => (e::SX_RT_EXPORT_4_4_4_4, e::E_4BIT_FORMAT_0_5),
        e::COLOR_10_11_11 | e::COLOR_11_11_10 if fp16 => (e::SX_RT_EXPORT_10_11_11, 0),
        e::COLOR_2_10_10_10 | e::COLOR_10_10_10_2 if fp16 || int16 => {
            (e::SX_RT_EXPORT_2_10_10_10, e::E_10BIT_FORMAT_0_5)
        }
        e::COLOR_5_9_9_9 if fp16 => (e::SX_RT_EXPORT_9_9_9_E5, 0),
        _ => (0, 0),
    }
}

/// Whether a target's integers are 8 bits wide, which the tail clamps to.
fn is_int8(t: &ColorTarget) -> bool {
    matches!(
        t.format.format,
        e::COLOR_8 | e::COLOR_8_8 | e::COLOR_8_8_8_8
    ) && matches!(t.format.number, e::NUMBER_UINT | e::NUMBER_SINT)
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
    ms: &Multisample,
    ps: &PixelShader,
) -> PixelExportState {
    let alpha_to_coverage = ms.alpha_to_coverage;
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
                let ef = choose_export_format(&t0, true, true);
                formats[1] = ef;
                int8_mask |= (is_int8(&t0) as u8) << 1;
                raw_col_format |= export_format_to_hw(ef) << 4;
                cb_shader_mask |= 0xf << 4;
            }
            continue;
        };
        let mask = blend.attachments[i].write_mask & 0xf;
        let written = (ps.outputs_written >> i) & 1 != 0;
        let a = &blend.attachments[i];
        let alpha = a.reads_source_alpha() || (i == 0 && alpha_to_coverage);
        let ef = if written && mask != 0 {
            int8_mask |= (is_int8(&t) as u8) << i;
            choose_export_format(&t, a.enable, alpha)
        } else {
            ExportFormat::Zero
        };
        formats[i] = ef;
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
        let (down, epsilon) = downconvert(&t, ef);
        sx_ps_downconvert |= down << (i * 4);
        sx_blend_opt_epsilon |= epsilon << (i * 4);
    }

    // With no first target, alpha to coverage still takes the shader's alpha
    // from it (`radv_generate_ps_epilog_key`).
    if formats[0] == ExportFormat::Zero && alpha_to_coverage && ps.outputs_written & 1 != 0 {
        formats[0] = ExportFormat::Ar32;
        raw_col_format |= e::SPI_SHADER_32_AR;
        cb_shader_mask |= 0xf;
    }

    // `MRTZ` carries depth, the sample mask unless one sample turns it into
    // a kill, and then the first target's alpha for alpha to coverage.
    let mask_kills = ps.writes_mask && ms.samples <= 1;
    let mask_exported = ps.writes_mask && !mask_kills;
    let mrtz_alpha = alpha_to_coverage && (ps.writes_depth || mask_exported);
    let z_format = if mask_exported || mrtz_alpha {
        e::SPI_SHADER_32_ABGR
    } else if ps.writes_depth {
        e::SPI_SHADER_32_R
    } else {
        e::SPI_SHADER_ZERO
    };

    let mut col_format = compact_spi_col_format(raw_col_format);
    if col_format == 0 && z_format == e::SPI_SHADER_ZERO {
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
        writes_mask: ps.writes_mask,
        mask_kills,
        mrtz_alpha,
        z_vgpr: ps.z_vgpr,
        int8_mask,
        int10_mask: 0,
    };

    PixelExportState {
        tail_key,
        col_format,
        z_format,
        cb_shader_mask,
        sx_ps_downconvert,
        sx_blend_opt_epsilon,
        sx_blend_opt_control,
    }
}
