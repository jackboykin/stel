use super::cmd::cb;
use super::depth::{DepthBias, StencilFace};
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
    VK_DYNAMIC_STATE_VIEWPORT_WITH_COUNT, VK_STENCIL_FACE_BACK_BIT, VK_STENCIL_FACE_FRONT_BIT,
    VkBool32, VkCommandBuffer, VkCompareOp, VkCullModeFlags, VkDynamicState, VkFrontFace,
    VkPrimitiveTopology, VkRect2D, VkStencilFaceFlags, VkStencilOp, VkViewport,
};

type Keep = fn(to: &mut DrawState, from: &DrawState);

macro_rules! states {
    ($(
        $state:ident: $($($field:ident).+),+
        $(=> $command:ident($($arg:ident: $ty:ty),*) |$d:ident| $set:expr)?;
    )*) => {
        const STATES: &[(VkDynamicState, Keep)] = &[
            $(($state, |t, f| { $(t.$($field).+ = f.$($field).+;)+ }),)*
        ];
        $($(
            pub(crate) unsafe extern "system" fn $command(h: VkCommandBuffer, $($arg: $ty),*) {
                // SAFETY: this driver's command buffer; an array holds its count.
                unsafe {
                    let $d = &mut cb(h).state.draw;
                    $set
                }
            }
        )?)*
    };
}

states! {
    VK_DYNAMIC_STATE_VIEWPORT: viewport
        => cmd_set_viewport(first: u32, n: u32, v: *const VkViewport) |d| if first == 0 && n >= 1 { d.viewport = Some(*v) };
    VK_DYNAMIC_STATE_VIEWPORT_WITH_COUNT: viewport
        => cmd_set_viewport_with_count(n: u32, v: *const VkViewport) |d| if n >= 1 { d.viewport = Some(*v) };
    VK_DYNAMIC_STATE_SCISSOR: scissor
        => cmd_set_scissor(first: u32, n: u32, r: *const VkRect2D) |d| if first == 0 && n >= 1 { d.scissor = Some(*r) };
    VK_DYNAMIC_STATE_SCISSOR_WITH_COUNT: scissor
        => cmd_set_scissor_with_count(n: u32, r: *const VkRect2D) |d| if n >= 1 { d.scissor = Some(*r) };
    VK_DYNAMIC_STATE_LINE_WIDTH: raster.line_width
        => cmd_set_line_width(width: f32) |d| d.raster.line_width = width;
    VK_DYNAMIC_STATE_DEPTH_BIAS: bias
        => cmd_set_depth_bias(constant: f32, clamp: f32, slope: f32) |d| d.bias = DepthBias { constant, clamp, slope };
    VK_DYNAMIC_STATE_BLEND_CONSTANTS: blend.constants
        => cmd_set_blend_constants(c: *const [f32; 4]) |d| d.blend.constants = *c;
    VK_DYNAMIC_STATE_DEPTH_BOUNDS: depth.bounds
        => cmd_set_depth_bounds(min: f32, max: f32) |d| d.depth.bounds = [min, max];
    VK_DYNAMIC_STATE_STENCIL_COMPARE_MASK: depth.front.compare_mask, depth.back.compare_mask
        => cmd_set_stencil_compare_mask(faces: VkStencilFaceFlags, mask: u32) |d| stencil(d, faces, |f| f.compare_mask = mask);
    VK_DYNAMIC_STATE_STENCIL_WRITE_MASK: depth.front.write_mask, depth.back.write_mask
        => cmd_set_stencil_write_mask(faces: VkStencilFaceFlags, mask: u32) |d| stencil(d, faces, |f| f.write_mask = mask);
    VK_DYNAMIC_STATE_STENCIL_REFERENCE: depth.front.reference, depth.back.reference
        => cmd_set_stencil_reference(faces: VkStencilFaceFlags, reference: u32) |d| stencil(d, faces, |f| f.reference = reference);
    VK_DYNAMIC_STATE_CULL_MODE: raster.cull
        => cmd_set_cull_mode(mode: VkCullModeFlags) |d| d.raster.cull = mode;
    VK_DYNAMIC_STATE_FRONT_FACE: raster.front_face
        => cmd_set_front_face(face: VkFrontFace) |d| d.raster.front_face = face;
    // Any topology, not only one of the pipeline's class: the draw path
    // reads the topology at each draw and nothing in a pipeline depends on it.
    VK_DYNAMIC_STATE_PRIMITIVE_TOPOLOGY: raster.topology
        => cmd_set_primitive_topology(topology: VkPrimitiveTopology) |d| d.raster.topology = topology;
    VK_DYNAMIC_STATE_VERTEX_INPUT_BINDING_STRIDE: vertex_input.strides;
    VK_DYNAMIC_STATE_DEPTH_TEST_ENABLE: depth.depth_test
        => cmd_set_depth_test_enable(on: VkBool32) |d| d.depth.depth_test = on != 0;
    VK_DYNAMIC_STATE_DEPTH_WRITE_ENABLE: depth.depth_write
        => cmd_set_depth_write_enable(on: VkBool32) |d| d.depth.depth_write = on != 0;
    VK_DYNAMIC_STATE_DEPTH_COMPARE_OP: depth.compare
        => cmd_set_depth_compare_op(op: VkCompareOp) |d| d.depth.compare = op;
    VK_DYNAMIC_STATE_DEPTH_BOUNDS_TEST_ENABLE: depth.bounds_test
        => cmd_set_depth_bounds_test_enable(on: VkBool32) |d| d.depth.bounds_test = on != 0;
    VK_DYNAMIC_STATE_STENCIL_TEST_ENABLE: depth.stencil_test
        => cmd_set_stencil_test_enable(on: VkBool32) |d| d.depth.stencil_test = on != 0;
    VK_DYNAMIC_STATE_STENCIL_OP:
        depth.front.fail, depth.front.pass, depth.front.depth_fail, depth.front.compare,
        depth.back.fail, depth.back.pass, depth.back.depth_fail, depth.back.compare
        => cmd_set_stencil_op(faces: VkStencilFaceFlags, fail: VkStencilOp, pass: VkStencilOp, depth_fail: VkStencilOp, compare: VkCompareOp)
            |d| stencil(d, faces, |f| {
                f.fail = fail;
                f.pass = pass;
                f.depth_fail = depth_fail;
                f.compare = compare;
            });
    VK_DYNAMIC_STATE_RASTERIZER_DISCARD_ENABLE: raster.discard
        => cmd_set_rasterizer_discard_enable(on: VkBool32) |d| d.raster.discard = on != 0;
    VK_DYNAMIC_STATE_DEPTH_BIAS_ENABLE: raster.depth_bias
        => cmd_set_depth_bias_enable(on: VkBool32) |d| d.raster.depth_bias = on != 0;
    VK_DYNAMIC_STATE_PRIMITIVE_RESTART_ENABLE: raster.primitive_restart
        => cmd_set_primitive_restart_enable(on: VkBool32) |d| d.raster.primitive_restart = on != 0;
}

fn stencil(d: &mut DrawState, faces: VkStencilFaceFlags, set: impl Fn(&mut StencilFace)) {
    if faces & VK_STENCIL_FACE_FRONT_BIT != 0 {
        set(&mut d.depth.front);
    }
    if faces & VK_STENCIL_FACE_BACK_BIT != 0 {
        set(&mut d.depth.back);
    }
}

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
