//! Depth and stencil state: what pipelines and the dynamic-state commands set.

use super::vk_defs::{VK_COMPARE_OP_NEVER, VK_STENCIL_OP_KEEP, VkCompareOp, VkStencilOp};

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct StencilFace {
    pub fail: VkStencilOp,
    pub pass: VkStencilOp,
    pub depth_fail: VkStencilOp,
    pub compare: VkCompareOp,
    pub compare_mask: u32,
    pub write_mask: u32,
    pub reference: u32,
}

impl Default for StencilFace {
    fn default() -> Self {
        Self {
            fail: VK_STENCIL_OP_KEEP,
            pass: VK_STENCIL_OP_KEEP,
            depth_fail: VK_STENCIL_OP_KEEP,
            compare: VK_COMPARE_OP_NEVER,
            compare_mask: 0,
            write_mask: 0,
            reference: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct DepthStencil {
    pub depth_test: bool,
    pub depth_write: bool,
    pub compare: VkCompareOp,
    pub bounds_test: bool,
    pub bounds: [f32; 2],
    pub stencil_test: bool,
    pub front: StencilFace,
    pub back: StencilFace,
}

impl Default for DepthStencil {
    fn default() -> Self {
        Self {
            depth_test: false,
            depth_write: false,
            compare: VK_COMPARE_OP_NEVER,
            bounds_test: false,
            bounds: [0.0, 1.0],
            stencil_test: false,
            front: StencilFace::default(),
            back: StencilFace::default(),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct DepthBias {
    pub constant: f32,
    pub clamp: f32,
    pub slope: f32,
}
