//! Blend state: what pipelines and `vkCmdSetBlendConstants` set, and the
//! registers it becomes (`CB_BLENDn_CONTROL`, `CB_COLOR_CONTROL`,
//! `CB_TARGET_MASK`, the blend constants), by radv's gfx12 rules
//! (`radv_translate_blend_equation`, `radv_emit_cb_render_state`).

use stel_core::gc::v12_0_cb::{ColorTarget, TARGETS, blend_reg};
use stel_core::gc::{v12_0_cb_defs as e, v12_0_regs as r};
use stel_core::platform::field_set;
use stel_core::reg::Reg;

use super::state_defs::{blend_factor, blend_op, logic_op};
use super::vk_defs::{
    VK_BLEND_FACTOR_DST_ALPHA, VK_BLEND_FACTOR_DST_COLOR, VK_BLEND_FACTOR_ONE,
    VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA, VK_BLEND_FACTOR_ONE_MINUS_SRC1_ALPHA,
    VK_BLEND_FACTOR_ONE_MINUS_SRC1_COLOR, VK_BLEND_FACTOR_SRC_ALPHA,
    VK_BLEND_FACTOR_SRC_ALPHA_SATURATE, VK_BLEND_FACTOR_SRC_COLOR, VK_BLEND_FACTOR_SRC1_ALPHA,
    VK_BLEND_FACTOR_SRC1_COLOR, VK_BLEND_FACTOR_ZERO, VK_BLEND_OP_ADD, VK_BLEND_OP_MAX,
    VK_BLEND_OP_MIN, VK_BLEND_OP_REVERSE_SUBTRACT, VK_BLEND_OP_SUBTRACT, VkBlendFactor, VkBlendOp,
    VkLogicOp,
};

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Attachment {
    pub enable: bool,
    pub src_color: VkBlendFactor,
    pub dst_color: VkBlendFactor,
    pub color_op: VkBlendOp,
    pub src_alpha: VkBlendFactor,
    pub dst_alpha: VkBlendFactor,
    pub alpha_op: VkBlendOp,
    /// `VkColorComponentFlags`: r, g, b, a in bits 0 to 3.
    pub write_mask: u32,
}

impl Default for Attachment {
    fn default() -> Self {
        Self {
            enable: false,
            src_color: VK_BLEND_FACTOR_ONE,
            dst_color: VK_BLEND_FACTOR_ZERO,
            color_op: VK_BLEND_OP_ADD,
            src_alpha: VK_BLEND_FACTOR_ONE,
            dst_alpha: VK_BLEND_FACTOR_ZERO,
            alpha_op: VK_BLEND_OP_ADD,
            write_mask: 0xf,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Blend {
    pub attachments: [Attachment; TARGETS],
    pub logic_op: Option<VkLogicOp>,
    pub constants: [f32; 4],
}

fn is_dual_src(f: VkBlendFactor) -> bool {
    matches!(
        f,
        VK_BLEND_FACTOR_SRC1_COLOR
            | VK_BLEND_FACTOR_ONE_MINUS_SRC1_COLOR
            | VK_BLEND_FACTOR_SRC1_ALPHA
            | VK_BLEND_FACTOR_ONE_MINUS_SRC1_ALPHA
    )
}

impl Attachment {
    /// Whether blending the colour reads a source's alpha
    /// (radv's `need_src_alpha`), so the export must carry it.
    pub(crate) fn reads_source_alpha(&self) -> bool {
        let reads = |f| {
            matches!(
                f,
                VK_BLEND_FACTOR_SRC_ALPHA
                    | VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA
                    | VK_BLEND_FACTOR_SRC_ALPHA_SATURATE
                    | VK_BLEND_FACTOR_SRC1_ALPHA
                    | VK_BLEND_FACTOR_ONE_MINUS_SRC1_ALPHA
            )
        };
        self.enable && (reads(self.src_color) || reads(self.dst_color))
    }
}

impl Blend {
    /// Whether attachment 0 blends with a second source (radv: ignored
    /// unless it blends, and min and max read no factors). The pixel
    /// shader's tail then exports both sources, and only target 0 blends.
    pub(crate) fn dual_source(&self) -> bool {
        let a = &self.attachments[0];
        let minmax = |op| op == VK_BLEND_OP_MIN || op == VK_BLEND_OP_MAX;
        a.enable
            && ((!minmax(a.color_op) && (is_dual_src(a.src_color) || is_dual_src(a.dst_color)))
                || (!minmax(a.alpha_op) && (is_dual_src(a.src_alpha) || is_dual_src(a.dst_alpha))))
    }
}

/// One channel's equation as radv rewrites it before translating: min and
/// max take no factors (both one), and `src * D + dst * 0` becomes
/// `src * 0 + dst * S` with the subtraction reversed, so the destination
/// is read as the second operand.
fn rewrite(
    mut op: VkBlendOp,
    mut src: VkBlendFactor,
    mut dst: VkBlendFactor,
    swaps: &[(VkBlendFactor, VkBlendFactor)],
) -> (VkBlendOp, VkBlendFactor, VkBlendFactor) {
    if op == VK_BLEND_OP_MIN || op == VK_BLEND_OP_MAX {
        (src, dst) = (VK_BLEND_FACTOR_ONE, VK_BLEND_FACTOR_ONE);
    }
    for &(expected_dst, replacement_src) in swaps {
        if src == expected_dst && dst == VK_BLEND_FACTOR_ZERO {
            (src, dst) = (VK_BLEND_FACTOR_ZERO, replacement_src);
            op = match op {
                VK_BLEND_OP_SUBTRACT => VK_BLEND_OP_REVERSE_SUBTRACT,
                VK_BLEND_OP_REVERSE_SUBTRACT => VK_BLEND_OP_SUBTRACT,
                op => op,
            };
        }
    }
    (op, src, dst)
}

pub(crate) fn blend_control(a: &Attachment) -> Option<u32> {
    let color = rewrite(
        a.color_op,
        a.src_color,
        a.dst_color,
        &[(VK_BLEND_FACTOR_DST_COLOR, VK_BLEND_FACTOR_SRC_COLOR)],
    );
    let alpha = rewrite(
        a.alpha_op,
        a.src_alpha,
        a.dst_alpha,
        &[
            (VK_BLEND_FACTOR_DST_COLOR, VK_BLEND_FACTOR_SRC_COLOR),
            (VK_BLEND_FACTOR_DST_ALPHA, VK_BLEND_FACTOR_SRC_ALPHA),
        ],
    );
    let mut v = field_set(0, r::CB_BLEND0_CONTROL_ENABLE, 1);
    v = field_set(v, r::CB_BLEND0_CONTROL_COLOR_COMB_FCN, blend_op(color.0)?);
    v = field_set(
        v,
        r::CB_BLEND0_CONTROL_COLOR_SRCBLEND,
        blend_factor(color.1)?,
    );
    v = field_set(
        v,
        r::CB_BLEND0_CONTROL_COLOR_DESTBLEND,
        blend_factor(color.2)?,
    );
    if alpha != color {
        v = field_set(v, r::CB_BLEND0_CONTROL_SEPARATE_ALPHA_BLEND, 1);
        v = field_set(v, r::CB_BLEND0_CONTROL_ALPHA_COMB_FCN, blend_op(alpha.0)?);
        v = field_set(
            v,
            r::CB_BLEND0_CONTROL_ALPHA_SRCBLEND,
            blend_factor(alpha.1)?,
        );
        v = field_set(
            v,
            r::CB_BLEND0_CONTROL_ALPHA_DESTBLEND,
            blend_factor(alpha.2)?,
        );
    }
    Some(v)
}

/// Every gfx12 part has rb+ (mesa's `has_rbplus`), which dual-source
/// blending and logic ops must turn off for the quad pairs it packs.
const RBPLUS: bool = true;

/// The registers blending writes for the bound colour targets, as
/// (register, value) in radv's order; None for state radv cannot translate.
///
/// `SX_MRTn_BLEND_OPT`, rb+'s hints of which blend inputs it may skip, is
/// left at its zero ("no optimization"): it belongs with
/// `SX_PS_DOWNCONVERT`, which needs the pixel shader's export formats.
pub(crate) fn blend_regs(
    b: &Blend,
    targets: &[Option<ColorTarget>; TARGETS],
) -> Option<[(Reg, u32); TARGETS + 6]> {
    let dual = b.dual_source();
    let mut out = [(blend_reg(0), 0); TARGETS + 6];
    let mut mask = 0;
    for (i, (a, t)) in b.attachments.iter().zip(targets).enumerate() {
        let Some(t) = t else {
            out[i] = (blend_reg(i), 0);
            continue;
        };
        mask |= (a.write_mask & 0xf) << (4 * i);
        // Logic ops do not apply to float or srgb targets; with a second
        // source only target 0 blends.
        let float = [e::NUMBER_FLOAT, e::NUMBER_SRGB].contains(&t.format.number);
        let v = if i > 0 && dual {
            0
        } else if b.logic_op.is_some() && float {
            field_set(0, r::CB_BLEND0_CONTROL_DISABLE_ROP3, 1)
        } else if a.enable {
            blend_control(a)?
        } else {
            0
        };
        out[i] = (blend_reg(i), v);
    }
    let rop3 = match b.logic_op {
        Some(op) => logic_op(op)?,
        None => e::ROP3_COPY,
    };
    let mut control = field_set(0, r::CB_COLOR_CONTROL_ROP3, rop3);
    let mode = if mask != 0 {
        e::CB_NORMAL
    } else {
        e::CB_DISABLE
    };
    control = field_set(control, r::CB_COLOR_CONTROL_MODE, mode);
    control = field_set(
        control,
        r::CB_COLOR_CONTROL_DISABLE_DUAL_QUAD,
        (RBPLUS && (dual || b.logic_op.is_some())) as u32,
    );
    out[TARGETS] = (r::CB_TARGET_MASK, mask);
    out[TARGETS + 1] = (r::CB_COLOR_CONTROL, control);
    let constants = [
        r::CB_BLEND_RED,
        r::CB_BLEND_GREEN,
        r::CB_BLEND_BLUE,
        r::CB_BLEND_ALPHA,
    ];
    for (k, reg) in constants.into_iter().enumerate() {
        out[TARGETS + 2 + k] = (reg, b.constants[k].to_bits());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state_defs::{BLEND_ALPHA, BLEND_FACTORS, BLEND_OPS, BLEND_SAME};

    /// Every core blend equation translates as radv's own
    /// `radv_translate_blend_equation` does (the extractor ran it): each
    /// operation and pair of factors with alpha blended alike, and with
    /// colour fixed at add, one, zero and alpha taking each.
    #[test]
    fn blend_equations_are_radvs() {
        let n = BLEND_FACTORS.len();
        for (o, &op) in BLEND_OPS.iter().enumerate() {
            for (s, &src) in BLEND_FACTORS.iter().enumerate() {
                for (d, &dst) in BLEND_FACTORS.iter().enumerate() {
                    let at = (o * n + s) * n + d;
                    let same = Attachment {
                        enable: true,
                        src_color: src,
                        dst_color: dst,
                        color_op: op,
                        src_alpha: src,
                        dst_alpha: dst,
                        alpha_op: op,
                        write_mask: 0xf,
                    };
                    assert_eq!(
                        blend_control(&same),
                        Some(BLEND_SAME[at]),
                        "{op} {src} {dst}"
                    );
                    let alpha = Attachment {
                        src_color: VK_BLEND_FACTOR_ONE,
                        dst_color: VK_BLEND_FACTOR_ZERO,
                        color_op: VK_BLEND_OP_ADD,
                        ..same
                    };
                    assert_eq!(
                        blend_control(&alpha),
                        Some(BLEND_ALPHA[at]),
                        "{op} {src} {dst}"
                    );
                }
            }
        }
    }
}
