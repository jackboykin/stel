use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use stel_compiler::gfx12::raw;
use stel_compiler::{
    CompileError, ComputeShader, PipelineLayoutDesc, PixelShader, Regs, Spec, SpecEntry,
    VertexShader, WaveSize, compile_compute, compile_pixel, compile_vertex,
};
use stel_core::error::{Error, ErrorKind};

use super::blend::{Attachment, Blend};
use super::depth::{DepthBias, DepthStencil, StencilFace};
use super::descriptor::SetLayout;
use super::device::Device;
use super::draw::{DrawState, Multisample, Raster};
use super::handle::{dispatchable, drop_handle, handle, new_handle, slice};
use super::instance::find_in_chain;
use super::memory::{Chunk, PAGE, write_words};
use super::physical::{MAX_BOUND_SETS, MAX_PUSH_CONSTANT_BYTES};
use super::pipeline_cache::{PipelineCache, ShaderKey};
use super::vertex::VertexInput;
use super::vk_defs::{
    VK_DYNAMIC_STATE_RASTERIZER_DISCARD_ENABLE, VK_DYNAMIC_STATE_SCISSOR,
    VK_DYNAMIC_STATE_SCISSOR_WITH_COUNT, VK_DYNAMIC_STATE_VIEWPORT,
    VK_DYNAMIC_STATE_VIEWPORT_WITH_COUNT, VK_ERROR_UNKNOWN, VK_LINE_RASTERIZATION_MODE_DEFAULT,
    VK_PIPELINE_COMPILE_REQUIRED, VK_PIPELINE_CREATE_EARLY_RETURN_ON_FAILURE_BIT,
    VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT, VK_SHADER_STAGE_FRAGMENT_BIT,
    VK_SHADER_STAGE_VERTEX_BIT,
    VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_DEPTH_CLIP_STATE_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_LINE_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_REQUIRED_SUBGROUP_SIZE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_DIVISOR_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, VK_SUCCESS, VkAllocationCallbacks,
    VkComputePipelineCreateInfo, VkDevice, VkGraphicsPipelineCreateInfo, VkPipeline,
    VkPipelineCache, VkPipelineLayout, VkPipelineLayoutCreateInfo,
    VkPipelineRasterizationDepthClipStateCreateInfoEXT, VkPipelineRasterizationLineStateCreateInfo,
    VkPipelineShaderStageCreateInfo, VkPipelineShaderStageRequiredSubgroupSizeCreateInfo,
    VkPipelineVertexInputDivisorStateCreateInfo, VkResult, VkShaderModule,
    VkShaderModuleCreateInfo, VkStencilOpState,
};
use super::{advert, dynamic};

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
    wave: WaveSize,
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
    let raw = || {
        (raw::shape(spirv).is_some() && super::cmd::asked("STEL_RAW_CODE"))
            .then(|| raw::compute(spirv))
            .flatten()
    };
    let compiled = || raw().unwrap_or_else(|| compile_compute(spirv, entry, spec, &desc, wave));
    refusing(compiled).map_err(|e| {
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

/// `STEL_REGS=<sgprs>,<vgprs>`: `24,` makes most programs spill scalars,
/// `,96` fits more waves at once.
fn regs_asked() -> Regs {
    static ASKED: std::sync::OnceLock<Regs> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| {
        let Some(text) = super::cmd::said("STEL_REGS") else {
            return Regs::default();
        };
        Regs::parse(&text).unwrap_or_else(|| {
            eprintln!("[stel-vk] STEL_REGS={text}: not <sgprs>,<vgprs>");
            Regs::default()
        })
    })
}

fn dump_shader(stage: &str, spirv: &[u32], entry: &str, spec: &Spec, layout: &PipelineLayoutDesc) {
    super::cmd::dump("STEL_DUMP_SHADERS", || {
        let case = stel_compiler::case::Pipeline::text(stage, entry, spec, layout);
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

pub(crate) struct Held<T>(*const T);

impl<T> Held<T> {
    /// # Safety
    /// `pipe` outlives every recording this is held by.
    pub(crate) unsafe fn new(pipe: &T) -> Self {
        Self(pipe)
    }
}

impl<T> Clone for Held<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Held<T> {}

impl<T> PartialEq for Held<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T> core::ops::Deref for Held<T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: `new`'s contract.
        unsafe { &*self.0 }
    }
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
        let spirv = slice((*info).pCode, words).to_vec();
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
        let entries = slice(info.pMapEntries, info.mapEntryCount);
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
            return &handle::<ShaderModule>(s.module).spirv;
        }
        match super::instance::find_in_chain(
            s.pNext as *mut _,
            VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
        ) {
            Some(m) => {
                let m = &*m.cast::<VkShaderModuleCreateInfo>();
                slice(m.pCode, m.codeSize / 4)
            }
            None => &[],
        }
    }
}

fn wave_of(required: Option<u32>, waves: advert::Waves) -> Result<WaveSize, Error> {
    let Some(lanes) = required else {
        return Ok(waves.usual);
    };
    let widest = waves.widest.lanes();
    WaveSize::BOTH
        .into_iter()
        .find(|w| w.lanes() == lanes && lanes <= widest)
        .ok_or_else(|| ErrorKind::InvalidArgument.at("required subgroup size", lanes, widest))
}

unsafe fn required_subgroup_size(s: &VkPipelineShaderStageCreateInfo) -> Option<u32> {
    // SAFETY: per the contract above, the chain is of valid structures.
    unsafe {
        let chained = super::instance::find_in_chain(
            s.pNext as *mut _,
            VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_REQUIRED_SUBGROUP_SIZE_CREATE_INFO,
        )?;
        let info = &*chained.cast::<VkPipelineShaderStageRequiredSubgroupSizeCreateInfo>();
        Some(info.requiredSubgroupSize)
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

fn cached_shader<T: Clone>(
    dev: &Device,
    explicit: Option<&PipelineCache>,
    fail_on_compile: bool,
    key: ShaderKey,
    get: impl Fn(&PipelineCache, &ShaderKey) -> Option<T>,
    insert: impl Fn(&PipelineCache, ShaderKey, T),
    build: impl FnOnce() -> Option<T>,
) -> Result<T, VkResult> {
    if let Some(s) = explicit
        .into_iter()
        .chain((!fail_on_compile).then_some(&dev.shader_cache))
        .find_map(|c| get(c, &key))
    {
        return Ok(s);
    }
    if fail_on_compile {
        return Err(VK_PIPELINE_COMPILE_REQUIRED);
    }
    let s = build().ok_or(VK_ERROR_UNKNOWN)?;
    if let Some(c) = explicit {
        insert(c, key.clone(), s.clone());
    }
    insert(&dev.shader_cache, key, s.clone());
    Ok(s)
}

fn pipeline_step(
    slot: &mut VkPipeline,
    flags: u32,
    status: &mut VkResult,
    built: Result<Pipeline, VkResult>,
) -> Option<VkResult> {
    match built {
        Ok(p) => {
            *slot = new_handle(p);
            None
        }
        Err(VK_PIPELINE_COMPILE_REQUIRED) => {
            *status = VK_PIPELINE_COMPILE_REQUIRED;
            (flags & VK_PIPELINE_CREATE_EARLY_RETURN_ON_FAILURE_BIT != 0).then_some(*status)
        }
        Err(r) => Some(r),
    }
}

pub(crate) unsafe extern "system" fn create_compute_pipelines(
    h: VkDevice,
    cache: VkPipelineCache,
    n: u32,
    infos: *const VkComputePipelineCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkPipeline,
) -> VkResult {
    // SAFETY: this driver's device; `infos` and `out` hold `n` entries.
    unsafe {
        let dev = dispatchable::<Device>(h);
        let explicit = (cache != 0).then(|| handle::<PipelineCache>(cache));
        for i in 0..n as usize {
            *out.add(i) = 0;
        }
        let mut status = VK_SUCCESS;
        for i in 0..n as usize {
            let info = &*infos.add(i);
            let fail_on_compile =
                info.flags & VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT != 0;
            let layout = &*(info.layout as *const PipelineLayout);
            let entry = core::ffi::CStr::from_ptr(info.stage.pName)
                .to_str()
                .unwrap_or("main");
            let (entries, data) = stage_spec(&info.stage);
            let spec = Spec {
                entries: &entries,
                data,
                regs: regs_asked(),
                primitive_id: false,
            };
            let spirv = stage_spirv(&info.stage);
            let layout_desc = layout.to_compiler_desc();
            let required = required_subgroup_size(&info.stage);
            let wave = match wave_of(required, advert::waves()) {
                Ok(w) => w,
                Err(e) => {
                    super::report("creating a compute pipeline", &e);
                    return VK_ERROR_UNKNOWN;
                }
            };
            let key = ShaderKey::new(spirv, entry, &spec, &layout_desc, wave);
            let built = (|| -> Result<Pipeline, VkResult> {
                let shader = cached_shader(
                    dev,
                    explicit,
                    fail_on_compile,
                    key,
                    PipelineCache::get_compute,
                    PipelineCache::insert_compute,
                    || match compile(spirv, entry, &spec, layout, wave) {
                        Ok(s) => Some(s),
                        Err(e) => {
                            super::report("creating a compute pipeline", &e);
                            None
                        }
                    },
                )?;
                let code = upload_code(dev, &shader.code)?;
                Ok(Pipeline::Compute(ComputePipeline { shader, code }))
            })();
            if let Some(r) = pipeline_step(&mut *out.add(i), info.flags, &mut status, built) {
                return r;
            }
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
    cache: VkPipelineCache,
    n: u32,
    infos: *const VkGraphicsPipelineCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkPipeline,
) -> VkResult {
    // SAFETY: this driver's device; `infos` and `out` hold `n` entries.
    unsafe {
        let dev = dispatchable::<Device>(h);
        let explicit = (cache != 0).then(|| handle::<PipelineCache>(cache));
        for i in 0..n as usize {
            *out.add(i) = 0;
        }
        let mut status = VK_SUCCESS;
        for i in 0..n as usize {
            let info = &*infos.add(i);
            let fail_on_compile =
                info.flags & VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT != 0;
            let layout = &*(info.layout as *const PipelineLayout);
            if layout.push_bytes > MAX_PUSH_CONSTANT_BYTES
                || layout.sets.len() > MAX_BOUND_SETS as usize
            {
                eprintln!("[stel-vk] graphics pipeline layout exceeds driver limits");
                return VK_ERROR_UNKNOWN;
            }
            let layout_desc = layout.to_compiler_desc();
            let stages = slice(info.pStages, info.stageCount);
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
            struct StageInput<'a> {
                spirv: &'a [u32],
                entry: &'a str,
                entries: Vec<SpecEntry>,
                data: &'a [u8],
                layout: &'a PipelineLayoutDesc,
            }
            let empty = PipelineLayoutDesc::default();
            let ps_in = match ps_stage {
                Some(s) => {
                    let entry = core::ffi::CStr::from_ptr(s.pName)
                        .to_str()
                        .unwrap_or("main");
                    let (entries, data) = stage_spec(s);
                    StageInput {
                        spirv: stage_spirv(s),
                        entry,
                        entries,
                        data,
                        layout: &layout_desc,
                    }
                }
                None => StageInput {
                    spirv: DUMMY_PS_SPIRV,
                    entry: "main",
                    entries: Vec::new(),
                    data: &[],
                    layout: &empty,
                },
            };
            let ps_spec = Spec {
                entries: &ps_in.entries,
                data: ps_in.data,
                regs: regs_asked(),
                primitive_id: false,
            };
            let ps_key = ShaderKey::new(
                ps_in.spirv,
                ps_in.entry,
                &ps_spec,
                ps_in.layout,
                WaveSize::W32,
            );
            let built = (|| -> Result<(VertexShader, PixelShader), VkResult> {
                let ps = cached_shader(
                    dev,
                    explicit,
                    fail_on_compile,
                    ps_key,
                    PipelineCache::get_pixel,
                    PipelineCache::insert_pixel,
                    || {
                        if ps_stage.is_some() {
                            dump_shader("pixel", ps_in.spirv, ps_in.entry, &ps_spec, ps_in.layout);
                        }
                        refusing(|| compile_pixel(ps_in.spirv, ps_in.entry, &ps_spec, ps_in.layout))
                            .inspect_err(|e| eprintln!("[stel-vk] compiler (pixel): {e}"))
                            .ok()
                    },
                )?;
                let vs_entry = core::ffi::CStr::from_ptr(vs_stage.pName)
                    .to_str()
                    .unwrap_or("main");
                let (vs_entries, vs_data) = stage_spec(vs_stage);
                let vs_spirv = stage_spirv(vs_stage);
                let vs_spec = Spec {
                    entries: &vs_entries,
                    data: vs_data,
                    regs: regs_asked(),
                    primitive_id: ps.primitive_id(),
                };
                let vs_key =
                    ShaderKey::new(vs_spirv, vs_entry, &vs_spec, &layout_desc, WaveSize::W32);
                let vs = cached_shader(
                    dev,
                    explicit,
                    fail_on_compile,
                    vs_key,
                    PipelineCache::get_vertex,
                    PipelineCache::insert_vertex,
                    || {
                        dump_shader("vertex", vs_spirv, vs_entry, &vs_spec, &layout_desc);
                        refusing(|| compile_vertex(vs_spirv, vs_entry, &vs_spec, &layout_desc))
                            .inspect_err(|e| eprintln!("[stel-vk] compiler (vertex): {e}"))
                            .ok()
                    },
                )?;
                Ok((vs, ps))
            })();
            let (vs, ps) = match built {
                Ok(pair) => pair,
                Err(VK_PIPELINE_COMPILE_REQUIRED) => {
                    status = VK_PIPELINE_COMPILE_REQUIRED;
                    if info.flags & VK_PIPELINE_CREATE_EARLY_RETURN_ON_FAILURE_BIT != 0 {
                        return status;
                    }
                    continue;
                }
                Err(r) => return r,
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
                Some(ds) => slice(ds.pDynamicStates, ds.dynamicStateCount),
                None => &[],
            };
            let dynamic = match dynamic::mask(states) {
                Ok(m) => m,
                Err(s) => {
                    eprintln!("[stel-vk] dynamic state {s} is not kept");
                    return VK_ERROR_UNKNOWN;
                }
            };
            let leaves = |s| dynamic::is_dynamic(dynamic, s);

            // What a pipeline that rasterizes nothing says of rasterizing is
            // not there to be read: its pointers may be anything.
            let drawn = !raster.discard || leaves(VK_DYNAMIC_STATE_RASTERIZER_DISCARD_ENABLE);
            let mut viewport = None;
            let mut scissor = None;
            if drawn && let Some(vp) = info.pViewportState.as_ref() {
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
            if drawn && let Some(ms) = info.pMultisampleState.as_ref() {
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
            if drawn && let Some(ds) = info.pDepthStencilState.as_ref() {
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
            if drawn && let Some(cb) = info.pColorBlendState.as_ref() {
                blend.logic_op = (cb.logicOpEnable != 0).then_some(cb.logicOp);
                blend.constants = cb.blendConstants;
                for (slot, a) in blend
                    .attachments
                    .iter_mut()
                    .zip(slice(cb.pAttachments, cb.attachmentCount))
                {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::zeroed;

    #[test]
    fn a_stage_runs_in_the_wave_it_requires_or_the_usual_one() {
        let of = |required, waves| wave_of(required, waves).ok();
        let (narrow, wide) = (WaveSize::W32, WaveSize::W64);
        for (shown, asked) in [(false, false), (false, true), (true, false), (true, true)] {
            let waves = advert::waves_of(shown, asked);
            assert_eq!(of(None, waves), Some(waves.usual));
            assert_eq!(of(Some(32), waves), Some(narrow));
            assert_eq!(of(Some(64), waves), shown.then_some(wide));
            assert_eq!(of(Some(16), waves), None);
            assert_eq!(of(Some(0), waves), None);
        }
        assert_eq!(advert::waves_of(true, false).usual, narrow);
        assert_eq!(advert::waves_of(true, true).usual, wide);
    }

    #[test]
    fn the_required_subgroup_size_is_read_from_the_stages_chain() {
        let mut size: VkPipelineShaderStageRequiredSubgroupSizeCreateInfo = zeroed();
        size.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_REQUIRED_SUBGROUP_SIZE_CREATE_INFO;
        size.requiredSubgroupSize = 64;
        let mut alone: VkShaderModuleCreateInfo = zeroed();
        alone.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO;
        let mut before = alone;
        before.pNext = (&raw const size).cast();
        let mut stage: VkPipelineShaderStageCreateInfo = zeroed();
        // SAFETY: the chains are of the valid structures above.
        unsafe {
            assert_eq!(required_subgroup_size(&stage), None);
            stage.pNext = (&raw const alone).cast();
            assert_eq!(required_subgroup_size(&stage), None);
            stage.pNext = (&raw const before).cast();
            assert_eq!(required_subgroup_size(&stage), Some(64));
        }
    }
}
