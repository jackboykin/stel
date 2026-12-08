//! Blend state: what pipelines and `vkCmdSetBlendConstants` set.

use stel_core::gc::v12_0_cb::TARGETS;

use super::vk_defs::{
    VK_BLEND_FACTOR_ONE, VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA, VK_BLEND_FACTOR_ONE_MINUS_SRC1_ALPHA,
    VK_BLEND_FACTOR_ONE_MINUS_SRC1_COLOR, VK_BLEND_FACTOR_SRC_ALPHA,
    VK_BLEND_FACTOR_SRC_ALPHA_SATURATE, VK_BLEND_FACTOR_SRC1_ALPHA, VK_BLEND_FACTOR_SRC1_COLOR,
    VK_BLEND_FACTOR_ZERO, VK_BLEND_OP_ADD, VK_BLEND_OP_MAX, VK_BLEND_OP_MIN, VkBlendFactor,
    VkBlendOp, VkLogicOp,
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
