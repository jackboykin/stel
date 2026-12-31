use core::ffi::CStr;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};

use stel_compiler::gfx12::raw;
use stel_compiler::{
    CompileError, ComputeShader, MAX_PUSH_CONSTANT_BYTES, PipelineLayoutDesc, PixelShader, Regs,
    Source, Spec, SpecEntry, VertexShader, WaveSize, case, compile_compute, compile_geometry,
    compile_pixel, compile_vertex,
};
use stel_core::error::{Error, ErrorKind};

use super::blend::{Attachment, Blend};
use super::depth::{DepthBias, DepthStencil, StencilFace};
use super::descriptor::SetLayout;
use super::device::{Device, Owned};
use super::draw::{DrawState, Multisample, Raster};
use super::handle::{Create, dispatchable, drop_handle, handle, new_handle, slice, slice_mut};
use super::instance::chained;
use super::memory::{Chunk, PAGE, write_words};
use super::physical::MAX_BOUND_SETS;
use super::pipeline_cache::{Entries, PipelineCache, ShaderKey};
use super::vertex::VertexInput;
use super::vk_defs::{
    VK_DYNAMIC_STATE_RASTERIZER_DISCARD_ENABLE, VK_DYNAMIC_STATE_SCISSOR,
    VK_DYNAMIC_STATE_SCISSOR_WITH_COUNT, VK_DYNAMIC_STATE_VIEWPORT,
    VK_DYNAMIC_STATE_VIEWPORT_WITH_COUNT, VK_ERROR_UNKNOWN, VK_LINE_RASTERIZATION_MODE_DEFAULT,
    VK_PIPELINE_COMPILE_REQUIRED, VK_PIPELINE_CREATE_EARLY_RETURN_ON_FAILURE_BIT,
    VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT, VK_SHADER_STAGE_FRAGMENT_BIT,
    VK_SHADER_STAGE_GEOMETRY_BIT, VK_SHADER_STAGE_VERTEX_BIT, VK_SUCCESS, VkAllocationCallbacks,
    VkComputePipelineCreateInfo, VkDevice, VkGraphicsPipelineCreateInfo, VkPipeline,
    VkPipelineCache, VkPipelineCreateFlags, VkPipelineLayout, VkPipelineLayoutCreateInfo,
    VkPipelineRasterizationDepthClipStateCreateInfoEXT, VkPipelineRasterizationLineStateCreateInfo,
    VkPipelineShaderStageCreateInfo, VkPipelineShaderStageRequiredSubgroupSizeCreateInfo,
    VkPipelineVertexInputDivisorStateCreateInfo, VkResult, VkShaderModuleCreateInfo,
    VkStencilOpState,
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

type Compiled<T> = Result<T, CompileError>;

pub(crate) trait Shader: Clone {
    const STAGE: &str;

    fn kept(entries: &mut Entries) -> &mut HashMap<ShaderKey, Self>;
    fn compile(key: &ShaderKey) -> Compiled<Self>;
}

impl Shader for ComputeShader {
    const STAGE: &str = "compute";

    fn kept(entries: &mut Entries) -> &mut HashMap<ShaderKey, Self> {
        &mut entries.compute
    }

    fn compile(key: &ShaderKey) -> Compiled<Self> {
        let Source { spirv, entry, spec } = key.source();
        if raw::shape(spirv).is_some()
            && super::cmd::asked("STEL_RAW_CODE")
            && let Some(code) = raw::compute(spirv)
        {
            return code;
        }
        compile_compute(spirv, entry, &spec, &key.layout, key.stage.wave)
    }
}

impl Shader for VertexShader {
    const STAGE: &str = "vertex";

    fn kept(entries: &mut Entries) -> &mut HashMap<ShaderKey, Self> {
        &mut entries.vertex
    }

    fn compile(key: &ShaderKey) -> Compiled<Self> {
        let own = key.source();
        match &key.stage.geometry {
            Some(next) => compile_geometry(&own, &next.source(), &key.layout),
            None => compile_vertex(own.spirv, own.entry, &own.spec, &key.layout),
        }
    }
}

impl Shader for PixelShader {
    const STAGE: &str = "pixel";

    fn kept(entries: &mut Entries) -> &mut HashMap<ShaderKey, Self> {
        &mut entries.pixel
    }

    fn compile(key: &ShaderKey) -> Compiled<Self> {
        let Source { spirv, entry, spec } = key.source();
        compile_pixel(spirv, entry, &spec, &key.layout)
    }
}

/// The compiler, its panics refused as its errors are. It is pure, so a
/// panic leaves nothing behind but the shader it did not make.
pub(crate) fn refusing<T>(compile: impl FnOnce() -> Compiled<T>) -> Compiled<T> {
    let panicked = |_| Err(CompileError::new("the compiler panicked"));
    catch_unwind(AssertUnwindSafe(compile)).unwrap_or_else(panicked)
}

/// `STEL_REGS=<sgprs>,<vgprs>`: `24,` makes most programs spill scalars,
/// `,96` fits more waves at once.
fn regs_asked() -> Regs {
    static ASKED: OnceLock<Regs> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let Some(text) = super::cmd::said("STEL_REGS") else {
            return Regs::default();
        };
        Regs::parse(&text).unwrap_or_else(|| {
            say!("STEL_REGS={text}: not <sgprs>,<vgprs>");
            Regs::default()
        })
    })
}

fn dump_shader(stage: &str, source: &Source, layout: &PipelineLayoutDesc) {
    super::cmd::dump("STEL_DUMP_SHADERS", || {
        let case = case::Pipeline::text(stage, source.entry, &source.spec, layout);
        let spv: Vec<u8> = source.spirv.iter().flat_map(|w| w.to_le_bytes()).collect();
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

pub(crate) fn upload_pair(dev: &Device, codes: [&[u32]; 2]) -> Result<[Chunk; 2], VkResult> {
    let first = upload_code(dev, codes[0])?;
    match upload_code(dev, codes[1]) {
        Ok(second) => Ok([first, second]),
        Err(r) => {
            dev.free(first);
            Err(r)
        }
    }
}

pub(crate) struct ComputePipeline {
    pub shader: ComputeShader,
    /// The code in vram, 4 KiB (>= 256 B) aligned (`COMPUTE_PGM_LO` holds va >> 8).
    pub code: Chunk,
}

pub struct Held<T>(*const T);

impl<T> Held<T> {
    /// # Safety
    /// `pipe` outlives every recording this is held by.
    pub unsafe fn new(pipe: &T) -> Self {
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

pub struct GraphicsPipeline {
    pub vs: VertexShader,
    pub vs_code: Chunk,
    pub ps: PixelShader,
    pub ps_code: Chunk,
    pub draw: DrawState,
    pub dynamic: u32,
    split: Option<Split>,
}

/// The pipeline again, with a vertex shader that fetches by component the
/// attributes that may hang. It is built when a draw first has one that would.
struct Split {
    vertex: ShaderKey,
    built: OnceLock<Result<Box<GraphicsPipeline>, VkResult>>,
}

impl Split {
    fn new(vertex: ShaderKey, split_inputs: u32) -> Option<Self> {
        let built = OnceLock::new();
        (split_inputs != 0).then(|| Self {
            vertex: ShaderKey {
                split_inputs,
                ..vertex
            },
            built,
        })
    }
}

impl GraphicsPipeline {
    fn codes(&self) -> impl Iterator<Item = Chunk> {
        let split = self
            .split
            .as_ref()
            .and_then(|s| s.built.get()?.as_ref().ok());
        let split = split.map(|split| split.vs_code);
        [self.vs_code, self.ps_code].into_iter().chain(split)
    }

    pub(crate) fn new([vs_code, ps_code]: [Chunk; 2], vs: VertexShader, ps: PixelShader) -> Self {
        Self {
            vs,
            vs_code,
            ps,
            ps_code,
            draw: DrawState::default(),
            dynamic: 0,
            split: None,
        }
    }

    pub(crate) fn split(
        &self,
        hangs: u32,
        dev: &Device,
    ) -> Result<Option<(u32, Held<Self>)>, VkResult> {
        let Some(Split { vertex, built }) = &self.split else {
            return Ok(None);
        };
        if hangs & vertex.split_inputs == 0 {
            return Ok(None);
        }
        let built = built.get_or_init(|| {
            let maker = Maker { dev, cache: None };
            let (_, vs) = maker.shader::<VertexShader>(vertex.clone(), false)?;
            let codes = [upload_code(dev, &vs.code)?, self.ps_code];
            Ok(Box::new(Self::new(codes, vs, self.ps.clone())))
        });
        let built = built.as_deref().map_err(|&r| r)?;
        // SAFETY: it lives as long as `self`, which holds it.
        Ok(Some((vertex.split_inputs, unsafe { Held::new(built) })))
    }
}

pub struct OwnedPipeline {
    dev: Arc<Owned>,
    pipe: GraphicsPipeline,
}

impl core::ops::Deref for OwnedPipeline {
    type Target = GraphicsPipeline;
    fn deref(&self) -> &GraphicsPipeline {
        &self.pipe
    }
}

impl Drop for OwnedPipeline {
    fn drop(&mut self) {
        self.pipe.codes().for_each(|code| self.dev.free(code));
    }
}

impl OwnedPipeline {
    pub fn new(
        dev: &Arc<Owned>,
        [vertex, fragment]: [&[u32]; 2],
        layout: &PipelineLayoutDesc,
    ) -> Result<Arc<Self>, VkResult> {
        let maker = Maker { dev, cache: None };
        let key = |spirv| ShaderKey::new(Stage::main(spirv, WaveSize::W32), layout.clone());
        Ok(Arc::new(Self {
            dev: Arc::clone(dev),
            pipe: maker.stages(key(vertex), key(fragment), u32::MAX, false)?,
        }))
    }
}

pub(crate) enum Pipeline {
    Compute(ComputePipeline),
    Graphics(Box<GraphicsPipeline>),
}

impl Create<VkShaderModuleCreateInfo> for ShaderModule {
    unsafe fn create(_h: VkDevice, info: &VkShaderModuleCreateInfo) -> Result<Self, VkResult> {
        // SAFETY: a valid info holding `codeSize` bytes of SPIR-V.
        let spirv = unsafe { slice(info.pCode, info.codeSize / 4) }.to_vec();
        Ok(Self { spirv })
    }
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
        chained::<VkShaderModuleCreateInfo>(s.pNext).map_or(&[], |m| slice(m.pCode, m.codeSize / 4))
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
    unsafe { chained::<VkPipelineShaderStageRequiredSubgroupSizeCreateInfo>(s.pNext) }
        .map(|info| info.requiredSubgroupSize)
}

impl Create<VkPipelineLayoutCreateInfo> for PipelineLayout {
    unsafe fn create(_h: VkDevice, info: &VkPipelineLayoutCreateInfo) -> Result<Self, VkResult> {
        // SAFETY: a valid info holding the ranges and layouts it counts.
        let (ranges, layouts) = unsafe {
            (
                slice(info.pPushConstantRanges, info.pushConstantRangeCount),
                slice(info.pSetLayouts, info.setLayoutCount),
            )
        };
        let sets = layouts.iter().map(|&l| match l {
            0 => Arc::new(SetLayout::new(Vec::new())),
            // SAFETY: this driver's layout.
            l => Arc::clone(unsafe { handle::<Arc<SetLayout>>(l) }),
        });
        Ok(Self {
            sets: sets.collect(),
            push_bytes: ranges.iter().map(|r| r.offset + r.size).max().unwrap_or(0),
        })
    }
}

#[derive(PartialEq, Eq, Hash)]
pub(crate) struct Stage {
    spirv: Vec<u32>,
    entry: String,
    entries: Vec<SpecEntry>,
    data: Vec<u8>,
    wave: WaveSize,
    geometry: Option<Box<Stage>>,
}

impl Stage {
    pub(crate) fn main(spirv: &[u32], wave: WaveSize) -> Self {
        Self {
            spirv: spirv.to_vec(),
            entry: "main".to_owned(),
            entries: Vec::new(),
            data: Vec::new(),
            wave,
            geometry: None,
        }
    }

    fn source(&self) -> Source<'_> {
        Source {
            spirv: &self.spirv,
            entry: &self.entry,
            spec: Spec {
                entries: &self.entries,
                data: &self.data,
                regs: regs_asked(),
                ..Spec::default()
            },
        }
    }

    /// # Safety
    /// `s` is a valid stage naming this driver's module or chaining one's info.
    unsafe fn of(s: &VkPipelineShaderStageCreateInfo, wave: WaveSize) -> Self {
        // SAFETY: per the contract above.
        unsafe {
            let (entries, data) = stage_spec(s);
            let entry = CStr::from_ptr(s.pName).to_str().unwrap_or("main");
            Self {
                entry: entry.to_owned(),
                entries,
                data: data.to_vec(),
                ..Self::main(stage_spirv(s), wave)
            }
        }
    }
}

impl ShaderKey {
    fn source(&self) -> Source<'_> {
        let mut source = self.stage.source();
        source.spec.primitive_id = self.primitive_id;
        source.spec.split_inputs = self.split_inputs;
        source
    }
}

struct Maker<'a> {
    dev: &'a Device,
    cache: Option<&'a PipelineCache>,
}

impl Maker<'_> {
    /// # Safety
    /// This driver's device, and its cache or none.
    unsafe fn of(h: VkDevice, cache: VkPipelineCache) -> Self {
        // SAFETY: per the contract above.
        unsafe {
            Self {
                dev: dispatchable(h),
                cache: (cache != 0).then(|| handle(cache)),
            }
        }
    }

    fn shader<S: Shader>(&self, key: ShaderKey, cached: bool) -> Result<(ShaderKey, S), VkResult> {
        let own = (!cached).then_some(&self.dev.shader_cache);
        let mut caches = self.cache.into_iter().chain(own);
        if let Some(kept) = caches.find_map(|c| c.get(&key)) {
            return Ok(kept);
        }
        if cached {
            return Err(VK_PIPELINE_COMPILE_REQUIRED);
        }
        if key.stage.spirv != DUMMY_PS_SPIRV {
            dump_shader(S::STAGE, &key.source(), &key.layout);
            if let Some(next) = &key.stage.geometry {
                dump_shader("geometry", &next.source(), &key.layout);
            }
        }
        let shader = refusing(|| S::compile(&key)).map_err(|e| {
            say!("compiler ({}): {e}", S::STAGE);
            VK_ERROR_UNKNOWN
        })?;
        for cache in self.cache.into_iter().chain([&self.dev.shader_cache]) {
            cache.insert(key.clone(), shader.clone());
        }
        Ok((key, shader))
    }

    /// # Safety
    /// `info` is valid, and its handles this driver's.
    unsafe fn compute(
        &self,
        info: &VkComputePipelineCreateInfo,
        cached: bool,
    ) -> Result<Pipeline, VkResult> {
        // SAFETY: per the contract above.
        let (stage, layout) = unsafe {
            let wave = wave_of(required_subgroup_size(&info.stage), advert::waves());
            let wave = wave.map_err(|e| {
                super::report("creating a compute pipeline", &e);
                VK_ERROR_UNKNOWN
            })?;
            (Stage::of(&info.stage, wave), bounded(info.layout)?)
        };
        let key = ShaderKey::new(stage, layout);
        let (_, shader) = self.shader::<ComputeShader>(key, cached)?;
        let code = upload_code(self.dev, &shader.code)?;
        Ok(Pipeline::Compute(ComputePipeline { shader, code }))
    }

    /// # Safety
    /// `info` is valid, and its handles this driver's.
    unsafe fn graphics(
        &self,
        info: &VkGraphicsPipelineCreateInfo,
        cached: bool,
    ) -> Result<Pipeline, VkResult> {
        // SAFETY: per the contract above.
        let (layout, stages) =
            unsafe { (bounded(info.layout)?, slice(info.pStages, info.stageCount)) };
        let (mut vertex, mut pixel) = (None, None);
        let mut geometry = None;
        for s in stages {
            // SAFETY: as above.
            let stage = unsafe { Stage::of(s, WaveSize::W32) };
            match s.stage {
                VK_SHADER_STAGE_VERTEX_BIT => vertex = Some(stage),
                VK_SHADER_STAGE_GEOMETRY_BIT => geometry = Some(Box::new(stage)),
                VK_SHADER_STAGE_FRAGMENT_BIT => pixel = Some(stage),
                other => {
                    say!("unsupported graphics shader stage 0x{other:x}");
                    return Err(VK_ERROR_UNKNOWN);
                }
            }
        }
        let Some(mut vertex) = vertex else {
            say!("graphics pipeline missing vertex stage");
            return Err(VK_ERROR_UNKNOWN);
        };
        vertex.geometry = geometry;
        let pixel = match pixel {
            Some(stage) => ShaderKey::new(stage, layout.clone()),
            None => {
                let nothing = Stage::main(DUMMY_PS_SPIRV, WaveSize::W32);
                ShaderKey::new(nothing, PipelineLayoutDesc::default())
            }
        };
        // SAFETY: as above.
        let (mut draw, dynamic) = unsafe { draw_state(info) }?;
        let vertex = ShaderKey::new(vertex, layout);
        let made = self.stages(vertex, pixel, draw.vertex_input.may_hang(), cached)?;
        // A shader that names its sample shades every one of them.
        if made.ps.per_sample {
            draw.multisample.min_sample_shading = 1.0;
        }
        Ok(Pipeline::Graphics(Box::new(GraphicsPipeline {
            draw,
            dynamic,
            ..made
        })))
    }

    fn stages(
        &self,
        vertex: ShaderKey,
        pixel: ShaderKey,
        may_hang: u32,
        cached: bool,
    ) -> Result<GraphicsPipeline, VkResult> {
        let (_, ps) = self.shader::<PixelShader>(pixel, cached)?;
        let vertex = ShaderKey {
            primitive_id: ps.primitive_id(),
            ..vertex
        };
        let (vertex, vs) = self.shader::<VertexShader>(vertex, cached)?;
        let split = Split::new(vertex, may_hang & vs.inputs);
        let codes = upload_pair(self.dev, [&vs.code, &ps.code])?;
        Ok(GraphicsPipeline {
            split,
            ..GraphicsPipeline::new(codes, vs, ps)
        })
    }

    /// Fills in `out`, a pipeline an info, or null where one was not made.
    ///
    /// # Safety
    /// `infos` and `out` hold `n` entries.
    unsafe fn all<T>(
        &self,
        n: u32,
        infos: *const T,
        out: *mut VkPipeline,
        flags: fn(&T) -> VkPipelineCreateFlags,
        make: impl Fn(&T, bool) -> Result<Pipeline, VkResult>,
    ) -> VkResult {
        // SAFETY: per the contract above.
        let (infos, out) = unsafe {
            out.write_bytes(0, n as usize);
            (slice(infos, n), slice_mut(out, n))
        };
        let mut status = VK_SUCCESS;
        for (info, out) in infos.iter().zip(out) {
            let flags = flags(info);
            let cached = flags & VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT != 0;
            match make(info, cached) {
                Ok(p) => *out = new_handle(p),
                Err(VK_PIPELINE_COMPILE_REQUIRED) => {
                    status = VK_PIPELINE_COMPILE_REQUIRED;
                    if flags & VK_PIPELINE_CREATE_EARLY_RETURN_ON_FAILURE_BIT != 0 {
                        break;
                    }
                }
                Err(r) => return r,
            }
        }
        status
    }
}

/// A pipeline's layout, refused past what the driver binds.
///
/// # Safety
/// `layout` is this driver's.
unsafe fn bounded(layout: VkPipelineLayout) -> Result<PipelineLayoutDesc, VkResult> {
    // SAFETY: per the contract above.
    let layout = unsafe { handle::<PipelineLayout>(layout) };
    let sets = layout.sets.len();
    if layout.push_bytes > MAX_PUSH_CONSTANT_BYTES || sets > MAX_BOUND_SETS as usize {
        let bytes = layout.push_bytes;
        say!("a pipeline layout of {sets} sets and {bytes} push bytes");
        return Err(VK_ERROR_UNKNOWN);
    }
    Ok(layout.to_compiler_desc())
}

pub(crate) unsafe extern "system" fn create_compute_pipelines(
    h: VkDevice,
    cache: VkPipelineCache,
    n: u32,
    infos: *const VkComputePipelineCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkPipeline,
) -> VkResult {
    // SAFETY: this driver's device and cache; `infos` and `out` hold `n`
    // entries.
    unsafe {
        let make = Maker::of(h, cache);
        make.all(
            n,
            infos,
            out,
            |i| i.flags,
            |i, cached| make.compute(i, cached),
        )
    }
}

pub(crate) unsafe extern "system" fn create_graphics_pipelines(
    h: VkDevice,
    cache: VkPipelineCache,
    n: u32,
    infos: *const VkGraphicsPipelineCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkPipeline,
) -> VkResult {
    // SAFETY: this driver's device and cache; `infos` and `out` hold `n`
    // entries.
    unsafe {
        let make = Maker::of(h, cache);
        make.all(
            n,
            infos,
            out,
            |i| i.flags,
            |i, cached| make.graphics(i, cached),
        )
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

/// What a graphics pipeline sets ahead of time, and the mask of what it
/// leaves to commands.
///
/// # Safety
/// `info` is valid.
unsafe fn draw_state(info: &VkGraphicsPipelineCreateInfo) -> Result<(DrawState, u32), VkResult> {
    // SAFETY: per the contract above.
    unsafe {
        let vertex_input = match info.pVertexInputState.as_ref() {
            Some(vi) => {
                let divisors = chained::<VkPipelineVertexInputDivisorStateCreateInfo>(vi.pNext)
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
            let said = chained::<VkPipelineRasterizationDepthClipStateCreateInfoEXT>(rs.pNext);
            raster.depth_clip = said.map_or(!raster.depth_clamp, |s| s.depthClipEnable != 0);
            let line = chained::<VkPipelineRasterizationLineStateCreateInfo>(rs.pNext);
            raster.line_mode = line.map_or(VK_LINE_RASTERIZATION_MODE_DEFAULT, |l| {
                l.lineRasterizationMode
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
                say!("dynamic state {s} is not kept");
                return Err(VK_ERROR_UNKNOWN);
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

        let state = DrawState {
            viewport,
            scissor,
            raster,
            multisample,
            depth,
            bias,
            blend,
            vertex_input,
        };
        Ok((state, dynamic))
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
                Pipeline::Graphics(g) => g.codes().for_each(|code| dev.free(code)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::{
        VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_REQUIRED_SUBGROUP_SIZE_CREATE_INFO,
        VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, zeroed,
    };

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
