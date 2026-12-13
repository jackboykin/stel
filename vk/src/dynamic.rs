use super::draw::DrawState;
use super::vk_defs::{
    VK_DYNAMIC_STATE_BLEND_CONSTANTS, VK_DYNAMIC_STATE_CULL_MODE, VK_DYNAMIC_STATE_DEPTH_BIAS,
    VK_DYNAMIC_STATE_DEPTH_BIAS_ENABLE, VK_DYNAMIC_STATE_DEPTH_BOUNDS,
    VK_DYNAMIC_STATE_DEPTH_BOUNDS_TEST_ENABLE, VK_DYNAMIC_STATE_DEPTH_COMPARE_OP,
    VK_DYNAMIC_STATE_DEPTH_TEST_ENABLE, VK_DYNAMIC_STATE_DEPTH_WRITE_ENABLE,
    VK_DYNAMIC_STATE_FRONT_FACE, VK_DYNAMIC_STATE_LINE_WIDTH,
    VK_DYNAMIC_STATE_PRIMITIVE_RESTART_ENABLE, VK_DYNAMIC_STATE_PRIMITIVE_TOPOLOGY,
    VK_DYNAMIC_STATE_RASTERIZER_DISCARD_ENABLE, VK_DYNAMIC_STATE_SCISSOR,
    VK_DYNAMIC_STATE_SCISSOR_WITH_COUNT, VK_DYNAMIC_STATE_STENCIL_COMPARE_MASK,
    VK_DYNAMIC_STATE_STENCIL_OP, VK_DYNAMIC_STATE_STENCIL_REFERENCE,
    VK_DYNAMIC_STATE_STENCIL_TEST_ENABLE, VK_DYNAMIC_STATE_STENCIL_WRITE_MASK,
    VK_DYNAMIC_STATE_VERTEX_INPUT_BINDING_STRIDE, VK_DYNAMIC_STATE_VIEWPORT,
    VK_DYNAMIC_STATE_VIEWPORT_WITH_COUNT, VkDynamicState,
};

type Keep = fn(to: &mut DrawState, from: &DrawState);

/// Every dynamic state the driver keeps, its bit the index here. A state
/// with a count keeps what its plain form keeps: the device has one
/// viewport (`maxViewports`), so a count of one is all either can set.
const STATES: &[(VkDynamicState, Keep)] = &[
    (VK_DYNAMIC_STATE_VIEWPORT, |t, f| t.viewport = f.viewport),
    (VK_DYNAMIC_STATE_VIEWPORT_WITH_COUNT, |t, f| {
        t.viewport = f.viewport
    }),
    (VK_DYNAMIC_STATE_SCISSOR, |t, f| t.scissor = f.scissor),
    (VK_DYNAMIC_STATE_SCISSOR_WITH_COUNT, |t, f| {
        t.scissor = f.scissor
    }),
    (VK_DYNAMIC_STATE_LINE_WIDTH, |t, f| {
        t.raster.line_width = f.raster.line_width
    }),
    (VK_DYNAMIC_STATE_DEPTH_BIAS, |t, f| t.bias = f.bias),
    (VK_DYNAMIC_STATE_BLEND_CONSTANTS, |t, f| {
        t.blend.constants = f.blend.constants
    }),
    (VK_DYNAMIC_STATE_DEPTH_BOUNDS, |t, f| {
        t.depth.bounds = f.depth.bounds
    }),
    (VK_DYNAMIC_STATE_STENCIL_COMPARE_MASK, |t, f| {
        t.depth.front.compare_mask = f.depth.front.compare_mask;
        t.depth.back.compare_mask = f.depth.back.compare_mask;
    }),
    (VK_DYNAMIC_STATE_STENCIL_WRITE_MASK, |t, f| {
        t.depth.front.write_mask = f.depth.front.write_mask;
        t.depth.back.write_mask = f.depth.back.write_mask;
    }),
    (VK_DYNAMIC_STATE_STENCIL_REFERENCE, |t, f| {
        t.depth.front.reference = f.depth.front.reference;
        t.depth.back.reference = f.depth.back.reference;
    }),
    (VK_DYNAMIC_STATE_CULL_MODE, |t, f| {
        t.raster.cull = f.raster.cull
    }),
    (VK_DYNAMIC_STATE_FRONT_FACE, |t, f| {
        t.raster.front_face = f.raster.front_face
    }),
    // Any topology, not only one of the pipeline's class: the draw path
    // reads the topology at each draw and nothing in a pipeline depends on it.
    (VK_DYNAMIC_STATE_PRIMITIVE_TOPOLOGY, |t, f| {
        t.raster.topology = f.raster.topology
    }),
    (VK_DYNAMIC_STATE_VERTEX_INPUT_BINDING_STRIDE, |t, f| {
        t.vertex_input.strides = f.vertex_input.strides
    }),
    (VK_DYNAMIC_STATE_DEPTH_TEST_ENABLE, |t, f| {
        t.depth.depth_test = f.depth.depth_test
    }),
    (VK_DYNAMIC_STATE_DEPTH_WRITE_ENABLE, |t, f| {
        t.depth.depth_write = f.depth.depth_write
    }),
    (VK_DYNAMIC_STATE_DEPTH_COMPARE_OP, |t, f| {
        t.depth.compare = f.depth.compare
    }),
    (VK_DYNAMIC_STATE_DEPTH_BOUNDS_TEST_ENABLE, |t, f| {
        t.depth.bounds_test = f.depth.bounds_test
    }),
    (VK_DYNAMIC_STATE_STENCIL_TEST_ENABLE, |t, f| {
        t.depth.stencil_test = f.depth.stencil_test
    }),
    (VK_DYNAMIC_STATE_STENCIL_OP, |t, f| {
        for (to, from) in [
            (&mut t.depth.front, &f.depth.front),
            (&mut t.depth.back, &f.depth.back),
        ] {
            to.fail = from.fail;
            to.pass = from.pass;
            to.depth_fail = from.depth_fail;
            to.compare = from.compare;
        }
    }),
    (VK_DYNAMIC_STATE_RASTERIZER_DISCARD_ENABLE, |t, f| {
        t.raster.discard = f.raster.discard
    }),
    (VK_DYNAMIC_STATE_DEPTH_BIAS_ENABLE, |t, f| {
        t.raster.depth_bias = f.raster.depth_bias
    }),
    (VK_DYNAMIC_STATE_PRIMITIVE_RESTART_ENABLE, |t, f| {
        t.raster.primitive_restart = f.raster.primitive_restart
    }),
];

/// The mask of `states`, or the first one the driver does not keep: a
/// pipeline that leaves such a state dynamic could not draw as asked.
pub(crate) fn mask(states: &[VkDynamicState]) -> Result<u32, VkDynamicState> {
    states.iter().try_fold(0, |m, &s| {
        let i = STATES.iter().position(|&(d, _)| d == s).ok_or(s)?;
        Ok(m | 1 << i)
    })
}

pub(crate) fn is_dynamic(mask: u32, state: VkDynamicState) -> bool {
    STATES
        .iter()
        .position(|&(d, _)| d == state)
        .is_some_and(|i| mask & 1 << i != 0)
}

pub(crate) fn bind(current: &DrawState, baked: &DrawState, mask: u32) -> DrawState {
    let mut next = *baked;
    for (i, &(_, keep)) in STATES.iter().enumerate() {
        if mask & 1 << i != 0 {
            keep(&mut next, current);
        }
    }
    next
}
