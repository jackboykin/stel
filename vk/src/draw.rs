use stel_compiler::{PixelTailKey, Prim};
use stel_core::gc::v12_0_cb::{ColorTarget, TARGETS};
use stel_core::gc::v12_0_db::DepthTarget;

use super::blend::Blend;
use super::depth::{DepthBias, DepthStencil};
use super::gfx12::dispatch::ScratchRing;
use super::gfx12::export::PixelExportState;
use super::shader::{GraphicsPipeline, Held};
use super::vertex::VertexInput;
use super::vk_defs::{
    VK_CULL_MODE_NONE, VK_FRONT_FACE_COUNTER_CLOCKWISE, VK_LINE_RASTERIZATION_MODE_DEFAULT,
    VK_POLYGON_MODE_FILL, VK_PRIMITIVE_TOPOLOGY_LINE_LIST,
    VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY, VK_PRIMITIVE_TOPOLOGY_LINE_STRIP,
    VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY, VK_PRIMITIVE_TOPOLOGY_POINT_LIST,
    VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, VkCullModeFlags, VkFrontFace, VkImageAspectFlags,
    VkImageView, VkLineRasterizationMode, VkPolygonMode, VkPrimitiveTopology, VkRect2D,
    VkResolveModeFlagBits, VkViewport,
};

#[derive(Clone, Copy)]
pub(crate) struct Resolve {
    pub src: VkImageView,
    pub dst: VkImageView,
    pub aspect: VkImageAspectFlags,
    pub mode: VkResolveModeFlagBits,
}

#[derive(Clone, Copy)]
pub(crate) struct Rendering {
    pub colors: [Option<ColorTarget>; TARGETS],
    pub depth: Option<DepthTarget>,
    pub resolves: [Option<Resolve>; TARGETS + 2],
    pub area: VkRect2D,
    pub layers: u32,
    pub view_mask: u32,
}

impl Rendering {
    pub(crate) fn resolve_layers(&self, src: u32, dst: u32, mut emit: impl FnMut(u32, u32, u32)) {
        let mut mask = self.view_mask;
        if mask == 0 {
            return emit(src, dst, self.layers);
        }
        while mask != 0 {
            let view = mask.trailing_zeros();
            emit(src + view, dst + view, 1);
            mask &= mask - 1;
        }
    }

    pub(crate) fn view(&self, view: u32) -> Self {
        let mut r = *self;
        for t in r.colors.iter_mut().flatten() {
            t.first_layer += view;
            t.last_layer = t.first_layer;
        }
        if let Some(d) = &mut r.depth {
            d.first_layer += view;
            d.last_layer = d.first_layer;
        }
        r
    }
}

pub(crate) fn rasterized_prim(gives: Option<Prim>, topology: VkPrimitiveTopology) -> Prim {
    if let Some(prim) = gives {
        return prim;
    }
    match topology {
        VK_PRIMITIVE_TOPOLOGY_POINT_LIST => Prim::Point,
        VK_PRIMITIVE_TOPOLOGY_LINE_LIST
        | VK_PRIMITIVE_TOPOLOGY_LINE_STRIP
        | VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY
        | VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY => Prim::Line,
        _ => Prim::Triangle,
    }
}

/// Rasterizer state. Pipelines and the dynamic-state commands set it; the
/// default is Vulkan's: no culling, counter-clockwise front, triangle list,
/// filled polygons, lines one pixel wide, depth clipped and not clamped.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Raster {
    pub cull: VkCullModeFlags,
    pub front_face: VkFrontFace,
    pub topology: VkPrimitiveTopology,
    pub polygon_mode: VkPolygonMode,
    pub line_width: f32,
    pub line_mode: VkLineRasterizationMode,
    pub depth_bias: bool,
    pub depth_clamp: bool,
    pub depth_clip: bool,
    pub discard: bool,
    pub primitive_restart: bool,
    pub flat_from_last: bool,
}

impl Default for Raster {
    fn default() -> Self {
        Self {
            cull: VK_CULL_MODE_NONE,
            front_face: VK_FRONT_FACE_COUNTER_CLOCKWISE,
            topology: VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
            polygon_mode: VK_POLYGON_MODE_FILL,
            line_width: 1.0,
            line_mode: VK_LINE_RASTERIZATION_MODE_DEFAULT,
            depth_bias: false,
            depth_clamp: false,
            depth_clip: true,
            discard: false,
            primitive_restart: false,
            flat_from_last: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Multisample {
    pub samples: u32,
    pub mask: u32,
    pub alpha_to_coverage: bool,
    /// The least fraction of a fragment's samples shaded apart; zero, as
    /// one invocation, when sample shading is off.
    pub min_sample_shading: f32,
}

impl Default for Multisample {
    fn default() -> Self {
        Self {
            samples: 1,
            mask: u32::MAX,
            alpha_to_coverage: false,
            min_sample_shading: 0.0,
        }
    }
}

impl Multisample {
    pub(crate) fn iter_mask(&self) -> u32 {
        0xff / ((1 << self.invocations()) - 1)
    }

    pub(crate) fn invocations(&self) -> u32 {
        let samples = self.samples.max(1);
        let least = (self.min_sample_shading * samples as f32).ceil() as u32;
        least.clamp(1, samples).next_power_of_two()
    }
}

/// The state a draw reads that a graphics pipeline sets: the pipeline holds
/// one, binding it replaces the command buffer's, and the states the
/// pipeline leaves dynamic keep the command buffer's own (`dynamic.rs`).
#[derive(Clone, Copy, Default)]
pub(crate) struct DrawState {
    pub viewport: Option<VkViewport>,
    pub scissor: Option<VkRect2D>,
    pub raster: Raster,
    pub multisample: Multisample,
    pub depth: DepthStencil,
    pub bias: DepthBias,
    pub blend: Blend,
    pub vertex_input: VertexInput,
}

#[derive(Clone, Copy)]
pub(crate) enum Draw {
    Direct {
        vertices: u32,
        instances: u32,
        first_vertex: u32,
        first_instance: u32,
    },
    Indexed {
        indices: u32,
        instances: u32,
        first_index: u32,
        vertex_offset: i32,
        first_instance: u32,
    },
    Indirect {
        va: u64,
        indexed: bool,
        count: u32,
        stride: u32,
        count_va: Option<u64>,
    },
    ByteCount {
        instances: u32,
        first_instance: u32,
        counter_va: u64,
        counter_offset: u32,
        stride: u32,
    },
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Tail {
    pub key: PixelTailKey,
    pub va: u64,
    pub num_vgprs: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct DrawResources {
    pub pipe: Held<GraphicsPipeline>,
    pub rings_va: u64,
    pub rings_bytes: u32,
    pub scratch: Option<ScratchRing>,
    pub vertex_table_va: u64,
    pub xfb_table_va: u64,
    pub vs_push_va: Option<u64>,
    pub ps_push_va: Option<u64>,
    pub tail: Tail,
    pub export: PixelExportState,
    pub view: u32,
}
