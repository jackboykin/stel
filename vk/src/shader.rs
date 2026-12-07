use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use stel_compiler::{
    CompileError, ComputeShader, MAX_COMPUTE_USER_SGPRS, PipelineLayoutDesc, PixelShader, PushLoc,
    Spec, SpecEntry, VertexShader, compile_compute, compile_pixel, compile_vertex,
};
use stel_core::discovery_defs::GC_HWID;
use stel_core::error::{Error, ErrorKind};
use stel_core::gc::v12_0_cb::TARGETS;
use stel_core::gc::v12_0_regs as gc;
use stel_core::platform::field_set;
use stel_core::pm4::Pm4Builder;
use stel_core::pm4_defs::{
    PACKET3_DISPATCH_DIRECT, PACKET3_DISPATCH_INDIRECT, PACKET3_LOAD_SH_REG_INDEX,
    PACKET3_SET_BASE, PACKET3_SET_SH_REG, PACKET3_SET_SH_REG_START,
};
use stel_core::pm4_fields::{PFP_SET_BASE_BASE_INDEX, PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE};
use stel_core::props::IpTable;
use stel_core::reg::Reg;

use super::blend::{Attachment, Blend};
use super::cmd::State;
use super::depth::{DepthBias, DepthStencil, StencilFace};
use super::descriptor::SetLayout;
use super::device::Device;
use super::draw::{DrawState, Multisample, Raster};
use super::dynamic;
use super::handle::{dispatchable, drop_handle, handle, new_handle, slice};
use super::instance::find_in_chain;
use super::memory::{Chunk, PAGE, write_words};
use super::physical::{MAX_BOUND_SETS, MAX_PUSH_CONSTANT_BYTES};
use super::vertex::VertexInput;
use super::vk_defs::{
    VK_DYNAMIC_STATE_SCISSOR, VK_DYNAMIC_STATE_SCISSOR_WITH_COUNT, VK_DYNAMIC_STATE_VIEWPORT,
    VK_DYNAMIC_STATE_VIEWPORT_WITH_COUNT, VK_ERROR_UNKNOWN, VK_LINE_RASTERIZATION_MODE_DEFAULT,
    VK_PIPELINE_COMPILE_REQUIRED, VK_PIPELINE_CREATE_EARLY_RETURN_ON_FAILURE_BIT,
    VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT, VK_SHADER_STAGE_FRAGMENT_BIT,
    VK_SHADER_STAGE_VERTEX_BIT,
    VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_DEPTH_CLIP_STATE_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_LINE_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_DIVISOR_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, VK_SUCCESS, VkAllocationCallbacks,
    VkComputePipelineCreateInfo, VkDevice, VkGraphicsPipelineCreateInfo, VkPipeline,
    VkPipelineCache, VkPipelineLayout, VkPipelineLayoutCreateInfo,
    VkPipelineRasterizationDepthClipStateCreateInfoEXT, VkPipelineRasterizationLineStateCreateInfo,
    VkPipelineShaderStageCreateInfo, VkPipelineVertexInputDivisorStateCreateInfo, VkResult,
    VkShaderModule, VkShaderModuleCreateInfo, VkStencilOpState,
};

pub(crate) struct ShaderModule {
    pub spirv: Vec<u32>,
}

pub(crate) struct PipelineLayout {
    pub sets: Vec<Arc<SetLayout>>,
    pub push_bytes: u32,
}

impl PipelineLayout {
    pub(crate) fn to_compiler_desc(&self) -> PipelineLayoutDesc {
        PipelineLayoutDesc {
            sets: self.sets.iter().map(|s| s.desc.clone()).collect(),
            push_bytes: self.push_bytes,
        }
    }
}

pub(crate) fn compile(
    spirv: &[u32],
    entry: &str,
    spec: &Spec,
    layout: &PipelineLayout,
) -> Result<ComputeShader, Error> {
    if layout.push_bytes > MAX_PUSH_CONSTANT_BYTES || layout.sets.len() > MAX_BOUND_SETS as usize {
        return Err(ErrorKind::InvalidArgument.at(
            "pipeline layout sets and push bytes",
            layout.sets.len() as u32,
            layout.push_bytes,
        ));
    }
    let desc = layout.to_compiler_desc();
    dump_shader("compute", spirv, entry, spec, &desc);
    refusing(|| compile_compute(spirv, entry, spec, &desc)).map_err(|e| {
        eprintln!("[stel-vk] compiler: {e}");
        ErrorKind::Unsupported.at("compiling compute shader", 0u8, 0u8)
    })
}

/// The compiler, its panics refused as its errors are. It is pure, so a
/// panic leaves nothing behind but the shader it did not make.
pub(crate) fn refusing<T>(
    compile: impl FnOnce() -> Result<T, CompileError>,
) -> Result<T, CompileError> {
    let panicked = |_| Err(CompileError::new("the compiler panicked"));
    catch_unwind(AssertUnwindSafe(compile)).unwrap_or_else(panicked)
}

fn dump_shader(stage: &str, spirv: &[u32], entry: &str, spec: &Spec, layout: &PipelineLayoutDesc) {
    super::cmd::dump("STEL_DUMP_SHADERS", || {
        let mut case = format!("stage {stage}\nentry {entry}\npush {}\n", layout.push_bytes);
        for set in &layout.sets {
            case += "set\n";
            for b in &set.bindings {
                case += &format!("binding {} {:?} {}\n", b.binding, b.kind, b.count);
            }
        }
        for e in spec.entries {
            case += &format!("spec {} {} {}\n", e.id, e.offset, e.size);
        }
        if !spec.data.is_empty() {
            case += "data ";
            for b in spec.data {
                case += &format!("{b:02x}");
            }
            case += "\n";
        }
        let spv: Vec<u8> = spirv.iter().flat_map(|w| w.to_le_bytes()).collect();
        // FNV-1a.
        let hash = (spv.iter().chain(case.as_bytes())).fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
        vec![
            (format!("{hash:016x}.spv"), spv),
            (format!("{hash:016x}.case"), case.into_bytes()),
        ]
    });
}

pub(crate) fn upload_code(dev: &Device, code: &[u32]) -> Result<Chunk, VkResult> {
    let bytes = ((code.len() * 4) as u64).max(4);
    let chunk = dev.alloc(bytes, PAGE)?;
    // SAFETY: `chunk` holds at least `code.len() * 4` bytes.
    unsafe { write_words(chunk.cpu, code) };
    Ok(chunk)
}

pub(crate) struct ComputePipeline {
    pub shader: ComputeShader,
    /// The code in vram, 4 KiB (>= 256 B) aligned (`COMPUTE_PGM_LO` holds va >> 8).
    pub code: Chunk,
}

pub(crate) struct GraphicsPipeline {
    pub vs: VertexShader,
    pub vs_code: Chunk,
    pub ps: PixelShader,
    pub ps_code: Chunk,
    pub draw: DrawState,
    pub dynamic: u32,
}

pub(crate) enum Pipeline {
    Compute(ComputePipeline),
    Graphics(Box<GraphicsPipeline>),
}

pub(crate) unsafe extern "system" fn create_shader_module(
    _h: VkDevice,
    info: *const VkShaderModuleCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkShaderModule,
) -> VkResult {
    // SAFETY: valid info holding `codeSize` bytes of SPIR-V; valid out pointer.
    unsafe {
        let words = (*info).codeSize / 4;
        let spirv = core::slice::from_raw_parts((*info).pCode, words).to_vec();
        *out = new_handle(ShaderModule { spirv });
    }
    VK_SUCCESS
}

/// The values a stage's specialization info gives its constants: where
/// each one's bytes lie, and the bytes.
///
/// # Safety
/// `s` is a valid stage; its specialization info, if it has one, is valid.
unsafe fn stage_spec(s: &VkPipelineShaderStageCreateInfo) -> (Vec<SpecEntry>, &[u8]) {
    // SAFETY: per the contract above, the info names `mapEntryCount`
    // entries and `dataSize` bytes.
    unsafe {
        let Some(info) = s.pSpecializationInfo.as_ref() else {
            return (Vec::new(), &[]);
        };
        let slice = |p: *const u8, n: usize| match n {
            0 => &[][..],
            _ => core::slice::from_raw_parts(p, n),
        };
        let entries = match info.mapEntryCount {
            0 => &[][..],
            n => core::slice::from_raw_parts(info.pMapEntries, n as usize),
        };
        let entries = entries.iter().map(|e| SpecEntry {
            id: e.constantID,
            offset: e.offset,
            size: u32::try_from(e.size).unwrap_or(u32::MAX),
        });
        (entries.collect(), slice(info.pData.cast(), info.dataSize))
    }
}

/// A stage's SPIR-V: its module's, or (maintenance5) that of the module
/// create info chained in place of a module.
///
/// # Safety
/// `s` is a valid stage naming this driver's module or chaining one's info.
unsafe fn stage_spirv(s: &VkPipelineShaderStageCreateInfo) -> &[u32] {
    // SAFETY: per the contract above.
    unsafe {
        if s.module != 0 {
            return &(*(s.module as *const ShaderModule)).spirv;
        }
        match super::instance::find_in_chain(
            s.pNext as *mut _,
            VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
        ) {
            Some(m) => {
                let m = &*m.cast::<VkShaderModuleCreateInfo>();
                core::slice::from_raw_parts(m.pCode, m.codeSize / 4)
            }
            None => &[],
        }
    }
}

pub(crate) unsafe extern "system" fn destroy_shader_module(
    _h: VkDevice,
    m: VkShaderModule,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's module.
    unsafe { drop_handle::<ShaderModule>(m) };
}

pub(crate) unsafe extern "system" fn create_pipeline_layout(
    _h: VkDevice,
    info: *const VkPipelineLayoutCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkPipelineLayout,
) -> VkResult {
    // SAFETY: valid info and out pointer.
    unsafe {
        let info = &*info;
        let push_bytes = (0..info.pushConstantRangeCount as usize)
            .map(|i| {
                let r = &*info.pPushConstantRanges.add(i);
                r.offset + r.size
            })
            .max()
            .unwrap_or(0);
        let sets = (0..info.setLayoutCount as usize)
            .map(|i| {
                let l = *info.pSetLayouts.add(i);
                if l == 0 {
                    Arc::new(SetLayout::new(Vec::new()))
                } else {
                    Arc::clone(handle::<Arc<SetLayout>>(l))
                }
            })
            .collect();
        *out = new_handle(PipelineLayout { sets, push_bytes });
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_pipeline_layout(
    _h: VkDevice,
    l: VkPipelineLayout,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's layout.
    unsafe { drop_handle::<PipelineLayout>(l) };
}

pub(crate) unsafe extern "system" fn create_compute_pipelines(
    h: VkDevice,
    _cache: VkPipelineCache,
    n: u32,
    infos: *const VkComputePipelineCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkPipeline,
) -> VkResult {
    // SAFETY: this driver's device; `infos` and `out` hold `n` entries.
    unsafe {
        let dev = dispatchable::<Device>(h);
        for i in 0..n as usize {
            *out.add(i) = 0;
        }
        let mut status = VK_SUCCESS;
        for i in 0..n as usize {
            let info = &*infos.add(i);
            if info.flags & VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT != 0 {
                status = VK_PIPELINE_COMPILE_REQUIRED;
                if info.flags & VK_PIPELINE_CREATE_EARLY_RETURN_ON_FAILURE_BIT != 0 {
                    return status;
                }
                continue;
            }
            let layout = &*(info.layout as *const PipelineLayout);
            let entry = core::ffi::CStr::from_ptr(info.stage.pName)
                .to_str()
                .unwrap_or("main");
            let (entries, data) = stage_spec(&info.stage);
            let spec = Spec {
                entries: &entries,
                data,
            };
            let shader = match compile(stage_spirv(&info.stage), entry, &spec, layout) {
                Ok(s) => s,
                Err(e) => {
                    super::report("creating a compute pipeline", &e);
                    return VK_ERROR_UNKNOWN;
                }
            };
            let code = match upload_code(dev, &shader.code) {
                Ok(c) => c,
                Err(r) => return r,
            };
            *out.add(i) = new_handle(Pipeline::Compute(ComputePipeline { shader, code }));
        }
        status
    }
}

/// Minimal SPIR-V fragment shader (`void main() {}`) used when a graphics
/// pipeline has no fragment stage (e.g. depth-only pass).
const DUMMY_PS_SPIRV: &[u32] = &[
    // magic, version 1.0, generator, bound, schema
    0x0723_0203,
    0x0001_0000,
    0x0000_0000,
    6,
    0,
    // OpCapability Shader
    (2 << 16) | 17,
    1,
    // OpMemoryModel Logical GLSL450
    (3 << 16) | 14,
    0,
    1,
    // OpEntryPoint Fragment %4 "main"
    (5 << 16) | 15,
    4,
    4,
    0x6e69_616d,
    0,
    // OpExecutionMode %4 OriginUpperLeft
    (3 << 16) | 16,
    4,
    7,
    // %2 = OpTypeVoid
    (2 << 16) | 19,
    2,
    // %3 = OpTypeFunction %2
    (3 << 16) | 33,
    3,
    2,
    // OpFunction %2 %4 None %3
    (5 << 16) | 54,
    2,
    4,
    0,
    3,
    // %5 = OpLabel
    (2 << 16) | 248,
    5,
    // OpReturn
    (1 << 16) | 253,
    // OpFunctionEnd
    (1 << 16) | 56,
];

pub(crate) unsafe extern "system" fn create_graphics_pipelines(
    h: VkDevice,
    _cache: VkPipelineCache,
    n: u32,
    infos: *const VkGraphicsPipelineCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkPipeline,
) -> VkResult {
    // SAFETY: this driver's device; `infos` and `out` hold `n` entries.
    unsafe {
        let dev = dispatchable::<Device>(h);
        for i in 0..n as usize {
            *out.add(i) = 0;
        }
        let mut status = VK_SUCCESS;
        for i in 0..n as usize {
            let info = &*infos.add(i);
            if info.flags & VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT != 0 {
                status = VK_PIPELINE_COMPILE_REQUIRED;
                if info.flags & VK_PIPELINE_CREATE_EARLY_RETURN_ON_FAILURE_BIT != 0 {
                    return status;
                }
                continue;
            }
            let layout = &*(info.layout as *const PipelineLayout);
            if layout.push_bytes > MAX_PUSH_CONSTANT_BYTES
                || layout.sets.len() > MAX_BOUND_SETS as usize
            {
                eprintln!("[stel-vk] graphics pipeline layout exceeds driver limits");
                return VK_ERROR_UNKNOWN;
            }
            let layout_desc = layout.to_compiler_desc();
            let stages = core::slice::from_raw_parts(info.pStages, info.stageCount as usize);
            let mut vs_stage: Option<&VkPipelineShaderStageCreateInfo> = None;
            let mut ps_stage: Option<&VkPipelineShaderStageCreateInfo> = None;
            for s in stages {
                match s.stage {
                    VK_SHADER_STAGE_VERTEX_BIT => vs_stage = Some(s),
                    VK_SHADER_STAGE_FRAGMENT_BIT => ps_stage = Some(s),
                    other => {
                        eprintln!("[stel-vk] unsupported graphics shader stage 0x{other:x}");
                        return VK_ERROR_UNKNOWN;
                    }
                }
            }
            let Some(vs_stage) = vs_stage else {
                eprintln!("[stel-vk] graphics pipeline missing vertex stage");
                return VK_ERROR_UNKNOWN;
            };
            let vs_entry = core::ffi::CStr::from_ptr(vs_stage.pName)
                .to_str()
                .unwrap_or("main");
            let (entries, data) = stage_spec(vs_stage);
            let spec = Spec {
                entries: &entries,
                data,
            };
            dump_shader(
                "vertex",
                stage_spirv(vs_stage),
                vs_entry,
                &spec,
                &layout_desc,
            );
            let vs = match refusing(|| {
                compile_vertex(stage_spirv(vs_stage), vs_entry, &spec, &layout_desc)
            }) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[stel-vk] compiler (vertex): {e}");
                    return VK_ERROR_UNKNOWN;
                }
            };
            let ps = match ps_stage {
                Some(s) => {
                    let ps_entry = core::ffi::CStr::from_ptr(s.pName)
                        .to_str()
                        .unwrap_or("main");
                    let (entries, data) = stage_spec(s);
                    let spec = Spec {
                        entries: &entries,
                        data,
                    };
                    dump_shader("pixel", stage_spirv(s), ps_entry, &spec, &layout_desc);
                    match refusing(|| compile_pixel(stage_spirv(s), ps_entry, &spec, &layout_desc))
                    {
                        Ok(s) => s,
                        Err(e) => {
                            eprintln!("[stel-vk] compiler (pixel): {e}");
                            return VK_ERROR_UNKNOWN;
                        }
                    }
                }
                None => match compile_pixel(
                    DUMMY_PS_SPIRV,
                    "main",
                    &Spec::default(),
                    &PipelineLayoutDesc::default(),
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("[stel-vk] compiler (dummy pixel): {e}");
                        return VK_ERROR_UNKNOWN;
                    }
                },
            };

            let vs_code = match upload_code(dev, &vs.code) {
                Ok(c) => c,
                Err(r) => return r,
            };
            let ps_code = match upload_code(dev, &ps.code) {
                Ok(c) => c,
                Err(r) => {
                    dev.free(vs_code);
                    return r;
                }
            };

            let vertex_input = match info.pVertexInputState.as_ref() {
                Some(vi) => {
                    let divisors = find_in_chain(
                        vi.pNext.cast_mut(),
                        VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_DIVISOR_STATE_CREATE_INFO,
                    )
                    .map(|s| &*s.cast::<VkPipelineVertexInputDivisorStateCreateInfo>())
                    .map_or(&[][..], |d| {
                        slice(d.pVertexBindingDivisors, d.vertexBindingDivisorCount)
                    });
                    VertexInput::new(
                        slice(
                            vi.pVertexBindingDescriptions,
                            vi.vertexBindingDescriptionCount,
                        ),
                        slice(
                            vi.pVertexAttributeDescriptions,
                            vi.vertexAttributeDescriptionCount,
                        ),
                        divisors,
                    )
                }
                None => VertexInput::default(),
            };

            let mut raster = Raster::default();
            if let Some(ia) = info.pInputAssemblyState.as_ref() {
                raster.topology = ia.topology;
                raster.primitive_restart = ia.primitiveRestartEnable != 0;
            }
            let mut bias = DepthBias::default();
            if let Some(rs) = info.pRasterizationState.as_ref() {
                raster.depth_clamp = rs.depthClampEnable != 0;
                // Depth is clipped unless it is clamped, where the pipeline
                // does not say which (`VK_EXT_depth_clip_enable`).
                let said = find_in_chain(
                    rs.pNext.cast_mut(),
                    VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_DEPTH_CLIP_STATE_CREATE_INFO_EXT,
                )
                .map(|s| &*s.cast::<VkPipelineRasterizationDepthClipStateCreateInfoEXT>());
                raster.depth_clip = said.map_or(!raster.depth_clamp, |s| s.depthClipEnable != 0);
                raster.line_mode = find_in_chain(
                    rs.pNext.cast_mut(),
                    VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_LINE_STATE_CREATE_INFO,
                )
                .map_or(VK_LINE_RASTERIZATION_MODE_DEFAULT, |s| {
                    (*s.cast::<VkPipelineRasterizationLineStateCreateInfo>()).lineRasterizationMode
                });
                raster.discard = rs.rasterizerDiscardEnable != 0;
                raster.polygon_mode = rs.polygonMode;
                raster.cull = rs.cullMode;
                raster.front_face = rs.frontFace;
                raster.depth_bias = rs.depthBiasEnable != 0;
                raster.line_width = rs.lineWidth;
                bias = DepthBias {
                    constant: rs.depthBiasConstantFactor,
                    clamp: rs.depthBiasClamp,
                    slope: rs.depthBiasSlopeFactor,
                };
            }

            let states = match info.pDynamicState.as_ref() {
                Some(ds) if !ds.pDynamicStates.is_null() => {
                    core::slice::from_raw_parts(ds.pDynamicStates, ds.dynamicStateCount as usize)
                }
                _ => &[],
            };
            let dynamic = match dynamic::mask(states) {
                Ok(m) => m,
                Err(s) => {
                    eprintln!("[stel-vk] dynamic state {s} is not kept");
                    return VK_ERROR_UNKNOWN;
                }
            };
            let leaves = |s| dynamic::is_dynamic(dynamic, s);

            let mut viewport = None;
            let mut scissor = None;
            if let Some(vp) = info.pViewportState.as_ref() {
                let counted = leaves(VK_DYNAMIC_STATE_VIEWPORT_WITH_COUNT);
                if !leaves(VK_DYNAMIC_STATE_VIEWPORT)
                    && !counted
                    && vp.viewportCount >= 1
                    && !vp.pViewports.is_null()
                {
                    viewport = Some(*vp.pViewports);
                }
                let counted = leaves(VK_DYNAMIC_STATE_SCISSOR_WITH_COUNT);
                if !leaves(VK_DYNAMIC_STATE_SCISSOR)
                    && !counted
                    && vp.scissorCount >= 1
                    && !vp.pScissors.is_null()
                {
                    scissor = Some(*vp.pScissors);
                }
            }

            let mut multisample = Multisample::default();
            if let Some(ms) = info.pMultisampleState.as_ref() {
                multisample.samples = ms.rasterizationSamples.max(1);
                if !ms.pSampleMask.is_null() {
                    multisample.mask = *ms.pSampleMask;
                }
                multisample.alpha_to_coverage = ms.alphaToCoverageEnable != 0;
                if ms.sampleShadingEnable != 0 {
                    multisample.min_sample_shading = ms.minSampleShading;
                }
            }
            // A shader that names its sample shades every one of them.
            if ps.per_sample {
                multisample.min_sample_shading = 1.0;
            }

            let mut depth = DepthStencil::default();
            if let Some(ds) = info.pDepthStencilState.as_ref() {
                let face = |s: VkStencilOpState| StencilFace {
                    fail: s.failOp,
                    pass: s.passOp,
                    depth_fail: s.depthFailOp,
                    compare: s.compareOp,
                    compare_mask: s.compareMask,
                    write_mask: s.writeMask,
                    reference: s.reference,
                };
                depth = DepthStencil {
                    depth_test: ds.depthTestEnable != 0,
                    depth_write: ds.depthWriteEnable != 0,
                    compare: ds.depthCompareOp,
                    bounds_test: ds.depthBoundsTestEnable != 0,
                    bounds: [ds.minDepthBounds, ds.maxDepthBounds],
                    stencil_test: ds.stencilTestEnable != 0,
                    front: face(ds.front),
                    back: face(ds.back),
                };
            }

            let mut blend = Blend::default();
            if let Some(cb) = info.pColorBlendState.as_ref() {
                blend.logic_op = (cb.logicOpEnable != 0).then_some(cb.logicOp);
                blend.constants = cb.blendConstants;
                if !cb.pAttachments.is_null() {
                    let count = (cb.attachmentCount as usize).min(TARGETS);
                    let atts = core::slice::from_raw_parts(cb.pAttachments, count);
                    for (slot, a) in blend.attachments.iter_mut().zip(atts) {
                        *slot = Attachment {
                            enable: a.blendEnable != 0,
                            src_color: a.srcColorBlendFactor,
                            dst_color: a.dstColorBlendFactor,
                            color_op: a.colorBlendOp,
                            src_alpha: a.srcAlphaBlendFactor,
                            dst_alpha: a.dstAlphaBlendFactor,
                            alpha_op: a.alphaBlendOp,
                            write_mask: a.colorWriteMask,
                        };
                    }
                }
            }

            *out.add(i) = new_handle(Pipeline::Graphics(Box::new(GraphicsPipeline {
                vs,
                vs_code,
                ps,
                ps_code,
                draw: DrawState {
                    viewport,
                    scissor,
                    raster,
                    multisample,
                    depth,
                    bias,
                    blend,
                    vertex_input,
                },
                dynamic,
            })));
        }
        status
    }
}

pub(crate) unsafe extern "system" fn destroy_pipeline(
    h: VkDevice,
    p: VkPipeline,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's device and pipeline, no longer in use.
    unsafe {
        if let Some(pipe) = drop_handle::<Pipeline>(p) {
            let dev = dispatchable::<Device>(h);
            match pipe {
                Pipeline::Compute(c) => dev.free(c.code),
                Pipeline::Graphics(g) => {
                    dev.free(g.vs_code);
                    dev.free(g.ps_code);
                }
            }
        }
    }
}

/// A register space: the packet that writes it, and the space's first
/// register, which the packet's offsets count from.
#[derive(Clone, Copy)]
pub(crate) struct Space {
    pub packet: u32,
    pub start: u32,
}

pub(crate) const SH: Space = Space {
    packet: PACKET3_SET_SH_REG,
    start: PACKET3_SET_SH_REG_START,
};

pub(crate) fn set_regs(
    p: &mut Pm4Builder,
    ips: &IpTable,
    space: Space,
    reg: Reg,
    values: &[u32],
) -> Result<(), Error> {
    let at = ips.reg_offset(GC_HWID, reg)?.dword() - space.start;
    p.push(Pm4Builder::type3_header(space.packet, 1 + values.len()))?;
    p.push(at)?;
    for &v in values {
        p.push(v)?;
    }
    Ok(())
}

pub(crate) fn set_sh(
    p: &mut Pm4Builder,
    ips: &IpTable,
    reg: Reg,
    values: &[u32],
) -> Result<(), Error> {
    set_regs(p, ips, SH, reg, values)
}

#[derive(Clone, Copy)]
pub(crate) struct Grid {
    pub base: [u32; 3],
    pub count: [u32; 3],
}

/// The workgroups a dispatch runs: given, or three counts in memory.
#[derive(Clone, Copy)]
pub(crate) enum Groups {
    Given(Grid),
    At(u64),
}

impl From<[u32; 3]> for Groups {
    fn from(count: [u32; 3]) -> Self {
        Self::Given(Grid {
            base: [0; 3],
            count,
        })
    }
}

pub(crate) struct UserData {
    pub reg0: Reg,
    pub count: u8,
}

impl UserData {
    pub(crate) fn set(
        &self,
        p: &mut Pm4Builder,
        ips: &IpTable,
        sgpr: Option<u8>,
        values: &[u32],
    ) -> Result<(), Error> {
        let Some(sgpr) = sgpr else { return Ok(()) };
        if sgpr as usize + values.len() > self.count as usize {
            return Err(ErrorKind::InvalidArgument.at(
                "user data past the stage's last register",
                sgpr,
                values.len(),
            ));
        }
        set_sh(p, ips, self.reg0.after(sgpr as u32), values)
    }

    pub(crate) fn set_va(
        &self,
        p: &mut Pm4Builder,
        ips: &IpTable,
        sgpr: Option<u8>,
        va: u64,
    ) -> Result<(), Error> {
        self.set(p, ips, sgpr, &[va as u32, (va >> 32) as u32])
    }

    pub(crate) fn set_sets(
        &self,
        p: &mut Pm4Builder,
        ips: &IpTable,
        sgprs: &[Option<u8>],
        st: &State,
    ) -> Result<(), Error> {
        let mut sets = sgprs.iter().zip(st.sets);
        sets.try_for_each(|(&sgpr, va)| self.set_va(p, ips, sgpr, va))
    }

    pub(crate) fn set_push(
        &self,
        p: &mut Pm4Builder,
        ips: &IpTable,
        push: PushLoc,
        st: &State,
        push_va: Option<u64>,
    ) -> Result<(), Error> {
        match push {
            PushLoc::None => Ok(()),
            PushLoc::Inline { sgpr, dwords } => {
                let mut words = [0u32; MAX_PUSH_CONSTANT_BYTES as usize / 4];
                for (w, b) in words.iter_mut().zip(st.push.as_chunks::<4>().0) {
                    *w = u32::from_le_bytes(*b);
                }
                let words = words.get(..dwords as usize).ok_or_else(|| {
                    ErrorKind::InvalidArgument.at(
                        "inline push constants past the block",
                        sgpr,
                        dwords,
                    )
                })?;
                self.set(p, ips, Some(sgpr), words)
            }
            PushLoc::Indirect { sgpr } => {
                let va = push_va.ok_or_else(|| {
                    ErrorKind::InvalidArgument.at("indirect push constant VA missing", sgpr, 0u8)
                })?;
                self.set_va(p, ips, Some(sgpr), va)
            }
        }
    }
}

pub(crate) fn emit_dispatch(
    p: &mut Pm4Builder,
    ips: &IpTable,
    code_va: u64,
    s: &ComputeShader,
    st: &State,
    push_va: Option<u64>,
    groups: Groups,
) -> Result<(), Error> {
    if s.user_data.count > MAX_COMPUTE_USER_SGPRS {
        return Err(ErrorKind::InvalidArgument.at(
            "compute user sgpr count exceeds COMPUTE_USER_DATA_0..15",
            MAX_COMPUTE_USER_SGPRS,
            s.user_data.count,
        ));
    }
    let va = code_va;
    set_sh(
        p,
        ips,
        gc::COMPUTE_PGM_LO,
        &[(va >> 8) as u32, (va >> 40) as u32],
    )?;
    set_sh(p, ips, gc::COMPUTE_PGM_RSRC1, &s.rsrc[..2])?;
    set_sh(p, ips, gc::COMPUTE_PGM_RSRC3, &s.rsrc[2..])?;
    set_sh(p, ips, gc::COMPUTE_RESOURCE_LIMITS, &[s.resource_limits])?;
    set_sh(p, ips, gc::COMPUTE_NUM_THREAD_X, &s.workgroup)?;
    // No shader has scratch memory: the compiler does not spill.
    set_sh(p, ips, gc::COMPUTE_TMPRING_SIZE, &[0])?;

    let user = UserData {
        reg0: gc::COMPUTE_USER_DATA_0,
        count: MAX_COMPUTE_USER_SGPRS,
    };
    let ud = &s.user_data;
    user.set_sets(p, ips, &ud.sets, st)?;
    user.set_push(p, ips, ud.push, st, push_va)?;

    let initiator = gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.mask()
        | gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask();
    let from_zero = gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.mask();
    match groups {
        Groups::Given(Grid { base, count }) => {
            user.set(p, ips, ud.grid_size, &count)?;
            // A base moves the first workgroup's id; the packet then takes
            // end values, not counts (radv_get_dispatch_params).
            if base != [0; 3] {
                set_sh(p, ips, gc::COMPUTE_START_X, &base)?;
            }
            p.push(Pm4Builder::type3_compute_header(PACKET3_DISPATCH_DIRECT, 4))?;
            for (b, n) in base.iter().zip(count) {
                p.push(b + n)?;
            }
            p.push(if base == [0; 3] {
                initiator | from_zero
            } else {
                initiator
            })
        }
        // As `radv_emit_dispatch_packets`: the card loads the counts into
        // the registers of a shader that reads them, then dispatches from
        // the same three words, found at offset 0 of the base.
        Groups::At(va) => {
            if let Some(sgpr) = ud.grid_size {
                let reg = ips.reg_offset(GC_HWID, user.reg0.after(sgpr.into()))?;
                p.push(Pm4Builder::type3_header(PACKET3_LOAD_SH_REG_INDEX, 4))?;
                p.push(va as u32)?;
                p.push((va >> 32) as u32)?;
                p.push(reg.dword() - PACKET3_SET_SH_REG_START)?;
                p.push(3)?;
            }
            p.push(Pm4Builder::type3_compute_header(PACKET3_SET_BASE, 3))?;
            p.push(field_set(
                0,
                PFP_SET_BASE_BASE_INDEX.1,
                PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE,
            ))?;
            p.push(va as u32)?;
            p.push((va >> 32) as u32)?;
            p.push(Pm4Builder::type3_compute_header(
                PACKET3_DISPATCH_INDIRECT,
                2,
            ))?;
            p.push(0)?;
            p.push(initiator | from_zero)
        }
    }
}

#[cfg(test)]
mod tests {
    use stel_compiler::ComputeUserData;

    use super::*;
    use crate::testing::{navi48, packets};

    fn base_shader(user_data: ComputeUserData) -> ComputeShader {
        ComputeShader {
            code: Vec::new(),
            exec_size: 0,
            rsrc: [0x11, 0x22, 0x33],
            resource_limits: 0x1_0000,
            workgroup: [64, 1, 1],
            user_data,
            lds_bytes: 0,
            num_sgprs: 16,
            num_vgprs: 8,
        }
    }

    /// User data lands where the record says: set 1's address in sgprs 2..3
    /// (low, high), grid size in sgprs 4..6, and eight inline push dwords from
    /// sgpr 7; `COMPUTE_RESOURCE_LIMITS` is written; and `DISPATCH_DIRECT`
    /// sets `PACKET3_COMPUTE` (bit 1) and wave32.
    #[test]
    fn dispatch_writes_user_data_where_the_record_says() {
        let props = navi48();
        let shader = base_shader(ComputeUserData {
            sets: [None, Some(2), None, None],
            push: PushLoc::Inline { sgpr: 7, dwords: 8 },
            grid_size: Some(4),
            count: 15,
        });
        let mut st = State::default();
        st.sets[1] = 0x0000_0081_2345_6780;
        for (i, b) in st.push.iter_mut().enumerate() {
            *b = i as u8;
        }
        let mut buf = [0u32; 160];
        let mut pm4 = Pm4Builder::new(&mut buf);
        emit_dispatch(
            &mut pm4,
            &props.ips,
            0x1_0000_0000,
            &shader,
            &st,
            None,
            [3, 2, 1].into(),
        )
        .unwrap();

        let sh_off =
            |reg| props.ips.reg_offset(GC_HWID, reg).unwrap().dword() - PACKET3_SET_SH_REG_START;
        let user0 = sh_off(gc::COMPUTE_USER_DATA_0);
        let rlimits = sh_off(gc::COMPUTE_RESOURCE_LIMITS);
        let pk = packets(pm4.dwords());
        let sh: Vec<Vec<u32>> = pk
            .iter()
            .filter(|p| p.1 == PACKET3_SET_SH_REG)
            .map(|p| p.2.to_vec())
            .collect();
        assert!(
            sh.contains(&vec![rlimits, 0x1_0000]),
            "COMPUTE_RESOURCE_LIMITS written"
        );
        assert!(
            sh.contains(&vec![user0 + 2, 0x2345_6780, 0x81]),
            "set 1 address in sgprs 2..3"
        );
        assert!(
            sh.contains(&vec![user0 + 4, 3, 2, 1]),
            "grid size in sgprs 4..6"
        );
        let push: Vec<u32> = (0..8u32)
            .map(|i| {
                u32::from_le_bytes([
                    4 * i as u8,
                    4 * i as u8 + 1,
                    4 * i as u8 + 2,
                    4 * i as u8 + 3,
                ])
            })
            .collect();
        assert!(
            sh.iter().any(|b| b[0] == user0 + 7 && b[1..] == push[..]),
            "inline push constants from sgpr 7"
        );
        let last = pk.last().unwrap();
        assert_eq!(last.1, PACKET3_DISPATCH_DIRECT);
        assert_ne!(last.0 & (1 << 1), 0, "PACKET3_COMPUTE shader type bit set");
        assert_eq!(last.2[..3], [3, 2, 1]);
        assert_ne!(
            last.2[3] & gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask(),
            0,
            "wave32"
        );
    }

    /// A dispatch whose counts are in memory at 0x2_0000_0040, as
    /// `radv_emit_dispatch_packets` writes it on a gfx queue: a shader that
    /// reads the grid has it loaded into its three registers (sgprs 4..6)
    /// from that address, the address is the base, and the dispatch reads
    /// offset 0 of it, starting at workgroup 0.
    #[test]
    fn a_dispatch_from_memory_is_radvs_packets() {
        let props = navi48();
        let dispatched = |grid_size| {
            let shader = base_shader(ComputeUserData {
                sets: [None; 4],
                push: PushLoc::None,
                grid_size,
                count: 8,
            });
            let mut buf = [0u32; 160];
            let mut pm4 = Pm4Builder::new(&mut buf);
            let groups = Groups::At(0x2_0000_0040);
            let st = State::default();
            emit_dispatch(&mut pm4, &props.ips, 1 << 32, &shader, &st, None, groups).unwrap();
            let all: Vec<(u32, Vec<u32>)> = (packets(pm4.dwords()).iter())
                .filter(|p| p.1 != PACKET3_SET_SH_REG)
                .map(|p| (p.0, p.2.to_vec()))
                .collect();
            all
        };
        let user0 = props
            .ips
            .reg_offset(GC_HWID, gc::COMPUTE_USER_DATA_0)
            .unwrap()
            .dword()
            - PACKET3_SET_SH_REG_START;
        let initiator = gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.mask()
            | gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask()
            | gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.mask();
        let tail = [
            (0xc002_1102, vec![1, 0x40, 2]),
            (0xc001_1602, vec![0, initiator]),
        ];
        assert_eq!(dispatched(None), tail);
        let load = (0xc003_6300, vec![0x40, 2, user0 + 4, 3]);
        assert_eq!(dispatched(Some(4)), [vec![load], tail.to_vec()].concat());
    }

    #[test]
    fn dispatch_writes_indirect_push_va() {
        let props = navi48();
        let shader = base_shader(ComputeUserData {
            sets: [Some(0), None, None, None],
            push: PushLoc::Indirect { sgpr: 2 },
            grid_size: None,
            count: 4,
        });
        let st = State::default();
        let mut buf = [0u32; 160];
        let mut pm4 = Pm4Builder::new(&mut buf);
        emit_dispatch(
            &mut pm4,
            &props.ips,
            0x1_0000_0000,
            &shader,
            &st,
            Some(0x0000_0099_abcd_ef00),
            [1, 1, 1].into(),
        )
        .unwrap();
        let user0 = props
            .ips
            .reg_offset(GC_HWID, gc::COMPUTE_USER_DATA_0)
            .unwrap()
            .dword()
            - PACKET3_SET_SH_REG_START;
        let pk = packets(pm4.dwords());
        assert!(
            pk.iter()
                .any(|p| p.1 == PACKET3_SET_SH_REG && p.2 == [user0 + 2, 0xabcd_ef00, 0x99]),
            "indirect push VA written to sgprs 2..3"
        );
    }
}
