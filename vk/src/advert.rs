//! What the driver advertises: the api version, every extension and every
//! feature, each marked by whether it has been exercised on the card.
//! The version is not stated but counted: the highest that lacks nothing.
//!
//! An entry is advertised when it works. `Proven` ones are always shown;
//! `Unproven` ones are built but have not run on the card, and are shown
//! only when `STEL_UNPROVEN` is set, for testing, or by a driver built with
//! the `unproven` feature. A card session flips them to `Proven` one at a
//! time. `STEL_WAVE64` defaults compute stages to 64 lanes where shown.

use core::ffi::{CStr, c_void};
use std::sync::OnceLock;

use stel_compiler::WaveSize;

use super::icd::has_command;
use super::vk_defs::{
    CORE_FEATURES, FEATURE_STRUCTS, Feature, MANDATES, Mandate, REQUIRES, Term,
    VK_AMD_DEVICE_COHERENT_MEMORY_EXTENSION_NAME, VK_AMD_DEVICE_COHERENT_MEMORY_SPEC_VERSION,
    VK_ERROR_EXTENSION_NOT_PRESENT, VK_ERROR_FEATURE_NOT_PRESENT,
    VK_EXT_CUSTOM_BORDER_COLOR_EXTENSION_NAME, VK_EXT_CUSTOM_BORDER_COLOR_SPEC_VERSION,
    VK_EXT_DEPTH_CLIP_ENABLE_EXTENSION_NAME, VK_EXT_DEPTH_CLIP_ENABLE_SPEC_VERSION,
    VK_EXT_EXTENDED_DYNAMIC_STATE_EXTENSION_NAME, VK_EXT_EXTENDED_DYNAMIC_STATE_SPEC_VERSION,
    VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME, VK_EXT_EXTERNAL_MEMORY_DMA_BUF_SPEC_VERSION,
    VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME, VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_SPEC_VERSION,
    VK_EXT_LINE_RASTERIZATION_EXTENSION_NAME, VK_EXT_LINE_RASTERIZATION_SPEC_VERSION,
    VK_EXT_PHYSICAL_DEVICE_DRM_EXTENSION_NAME, VK_EXT_PHYSICAL_DEVICE_DRM_SPEC_VERSION,
    VK_EXT_PRIVATE_DATA_EXTENSION_NAME, VK_EXT_PRIVATE_DATA_SPEC_VERSION,
    VK_EXT_QUEUE_FAMILY_FOREIGN_EXTENSION_NAME, VK_EXT_QUEUE_FAMILY_FOREIGN_SPEC_VERSION,
    VK_EXT_ROBUSTNESS_2_EXTENSION_NAME, VK_EXT_ROBUSTNESS_2_SPEC_VERSION,
    VK_EXT_SCALAR_BLOCK_LAYOUT_EXTENSION_NAME, VK_EXT_SCALAR_BLOCK_LAYOUT_SPEC_VERSION,
    VK_EXT_SHADER_FLOAT8_EXTENSION_NAME, VK_EXT_SHADER_FLOAT8_SPEC_VERSION,
    VK_EXT_SUBGROUP_SIZE_CONTROL_EXTENSION_NAME, VK_EXT_SUBGROUP_SIZE_CONTROL_SPEC_VERSION,
    VK_EXT_SWAPCHAIN_COLOR_SPACE_EXTENSION_NAME, VK_EXT_SWAPCHAIN_COLOR_SPACE_SPEC_VERSION,
    VK_EXT_TRANSFORM_FEEDBACK_EXTENSION_NAME, VK_EXT_TRANSFORM_FEEDBACK_SPEC_VERSION,
    VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME, VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_SPEC_VERSION,
    VK_KHR_8BIT_STORAGE_EXTENSION_NAME, VK_KHR_8BIT_STORAGE_SPEC_VERSION,
    VK_KHR_16BIT_STORAGE_EXTENSION_NAME, VK_KHR_16BIT_STORAGE_SPEC_VERSION,
    VK_KHR_BIND_MEMORY_2_EXTENSION_NAME, VK_KHR_BIND_MEMORY_2_SPEC_VERSION,
    VK_KHR_COOPERATIVE_MATRIX_EXTENSION_NAME, VK_KHR_COOPERATIVE_MATRIX_SPEC_VERSION,
    VK_KHR_CREATE_RENDERPASS_2_EXTENSION_NAME, VK_KHR_CREATE_RENDERPASS_2_SPEC_VERSION,
    VK_KHR_DEDICATED_ALLOCATION_EXTENSION_NAME, VK_KHR_DEDICATED_ALLOCATION_SPEC_VERSION,
    VK_KHR_DEPTH_STENCIL_RESOLVE_EXTENSION_NAME, VK_KHR_DEPTH_STENCIL_RESOLVE_SPEC_VERSION,
    VK_KHR_DESCRIPTOR_UPDATE_TEMPLATE_EXTENSION_NAME,
    VK_KHR_DESCRIPTOR_UPDATE_TEMPLATE_SPEC_VERSION, VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME,
    VK_KHR_DYNAMIC_RENDERING_SPEC_VERSION, VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_EXTENSION_NAME,
    VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_SPEC_VERSION, VK_KHR_EXTERNAL_MEMORY_EXTENSION_NAME,
    VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME, VK_KHR_EXTERNAL_MEMORY_FD_SPEC_VERSION,
    VK_KHR_EXTERNAL_MEMORY_SPEC_VERSION, VK_KHR_EXTERNAL_SEMAPHORE_CAPABILITIES_EXTENSION_NAME,
    VK_KHR_EXTERNAL_SEMAPHORE_CAPABILITIES_SPEC_VERSION, VK_KHR_EXTERNAL_SEMAPHORE_EXTENSION_NAME,
    VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME, VK_KHR_EXTERNAL_SEMAPHORE_FD_SPEC_VERSION,
    VK_KHR_EXTERNAL_SEMAPHORE_SPEC_VERSION, VK_KHR_GET_MEMORY_REQUIREMENTS_2_EXTENSION_NAME,
    VK_KHR_GET_MEMORY_REQUIREMENTS_2_SPEC_VERSION,
    VK_KHR_GET_PHYSICAL_DEVICE_PROPERTIES_2_EXTENSION_NAME,
    VK_KHR_GET_PHYSICAL_DEVICE_PROPERTIES_2_SPEC_VERSION, VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME,
    VK_KHR_IMAGE_FORMAT_LIST_SPEC_VERSION, VK_KHR_LOAD_STORE_OP_NONE_EXTENSION_NAME,
    VK_KHR_LOAD_STORE_OP_NONE_SPEC_VERSION, VK_KHR_MAINTENANCE_1_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_1_SPEC_VERSION, VK_KHR_MAINTENANCE_2_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_2_SPEC_VERSION, VK_KHR_MAINTENANCE_3_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_3_SPEC_VERSION, VK_KHR_MAINTENANCE_5_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_5_SPEC_VERSION, VK_KHR_MULTIVIEW_EXTENSION_NAME,
    VK_KHR_MULTIVIEW_SPEC_VERSION, VK_KHR_ROBUSTNESS_2_EXTENSION_NAME,
    VK_KHR_ROBUSTNESS_2_SPEC_VERSION, VK_KHR_SHADER_FLOAT16_INT8_EXTENSION_NAME,
    VK_KHR_SHADER_FLOAT16_INT8_SPEC_VERSION, VK_KHR_SHADER_INTEGER_DOT_PRODUCT_EXTENSION_NAME,
    VK_KHR_SHADER_INTEGER_DOT_PRODUCT_SPEC_VERSION, VK_KHR_SURFACE_EXTENSION_NAME,
    VK_KHR_SURFACE_SPEC_VERSION, VK_KHR_SWAPCHAIN_EXTENSION_NAME,
    VK_KHR_SWAPCHAIN_MUTABLE_FORMAT_EXTENSION_NAME, VK_KHR_SWAPCHAIN_MUTABLE_FORMAT_SPEC_VERSION,
    VK_KHR_SWAPCHAIN_SPEC_VERSION, VK_KHR_SYNCHRONIZATION_2_EXTENSION_NAME,
    VK_KHR_SYNCHRONIZATION_2_SPEC_VERSION, VK_KHR_TIMELINE_SEMAPHORE_EXTENSION_NAME,
    VK_KHR_TIMELINE_SEMAPHORE_SPEC_VERSION, VK_KHR_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME,
    VK_KHR_VERTEX_ATTRIBUTE_DIVISOR_SPEC_VERSION, VK_KHR_VIDEO_DECODE_AV1_EXTENSION_NAME,
    VK_KHR_VIDEO_DECODE_AV1_SPEC_VERSION, VK_KHR_VIDEO_DECODE_H264_EXTENSION_NAME,
    VK_KHR_VIDEO_DECODE_H264_SPEC_VERSION, VK_KHR_VIDEO_DECODE_QUEUE_EXTENSION_NAME,
    VK_KHR_VIDEO_DECODE_QUEUE_SPEC_VERSION, VK_KHR_VIDEO_QUEUE_EXTENSION_NAME,
    VK_KHR_VIDEO_QUEUE_SPEC_VERSION, VK_KHR_WAYLAND_SURFACE_EXTENSION_NAME,
    VK_KHR_WAYLAND_SURFACE_SPEC_VERSION, VK_SUBGROUP_FEATURE_ARITHMETIC_BIT,
    VK_SUBGROUP_FEATURE_BALLOT_BIT, VK_SUBGROUP_FEATURE_BASIC_BIT, VK_SUBGROUP_FEATURE_SHUFFLE_BIT,
    VK_SUBGROUP_FEATURE_SHUFFLE_RELATIVE_BIT, VK_SUBGROUP_FEATURE_VOTE_BIT, VkBaseOutStructure,
    VkBool32, VkDeviceCreateInfo, VkExtensionProperties, VkPhysicalDeviceFeatures, VkResult,
    VkStructureType, VkSubgroupFeatureFlags, zeroed,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Status {
    Proven,
    Unproven,
}
use Status::{Proven, Unproven};

pub(crate) fn shown(status: Status) -> bool {
    static UNPROVEN: OnceLock<bool> = OnceLock::new();
    status == Proven
        || cfg!(feature = "unproven")
        || *UNPROVEN.get_or_init(|| std::env::var_os("STEL_UNPROVEN").is_some())
}

const MULTIVIEW: Status = Proven;
/// Lines in a mode the pipeline names.
const LINES: Status = Proven;
/// Samplers with border colours of their own.
const BORDERS: Status = Proven;

const XFB: Status = Proven;

const GEOMETRY: Status = Proven;

/// 16- and 8-bit values in storage buffers.
const NARROW_STORAGE: Status = Proven;

/// Integers and floats of other widths than 32 bits, computed with.
const WIDTHS: Status = Proven;

/// `VK_AMD_device_coherent_memory`: the suite has no case of it.
pub(crate) const COHERENT_MEMORY: Status = Unproven;

/// A subgroup's 16x16 matrices: halves or fp8 multiplied onto 32-bit
/// floats, or bytes onto 32-bit integers.
pub(crate) const MATRICES: Status = Proven;

/// Attributes that step per instance by a divisor of their binding's.
const DIVISOR: Status = Proven;

/// Images with stencil, sampled through either plane.
pub(crate) const STENCIL_SAMPLED: Status = Proven;

pub(crate) const MODIFIER_64K_2D: Status = Proven;

pub(crate) const VIDEO: Status = Proven;

const WAVE64: Status = Proven;

#[derive(Clone, Copy)]
pub(crate) struct Waves {
    pub(crate) usual: WaveSize,
    pub(crate) widest: WaveSize,
}

pub(crate) fn waves() -> Waves {
    waves_of(shown(WAVE64), super::cmd::asked("STEL_WAVE64"))
}

pub(crate) fn waves_of(shown: bool, asked: bool) -> Waves {
    let widest = if shown { WaveSize::W64 } else { WaveSize::W32 };
    let usual = if asked { widest } else { WaveSize::W32 };
    Waves { usual, widest }
}

/// Subgroup operations past the basic ones.
const SUBGROUP: [(VkSubgroupFeatureFlags, Status); 4] = [
    (
        VK_SUBGROUP_FEATURE_SHUFFLE_BIT | VK_SUBGROUP_FEATURE_SHUFFLE_RELATIVE_BIT,
        Proven,
    ),
    (VK_SUBGROUP_FEATURE_ARITHMETIC_BIT, Proven),
    (VK_SUBGROUP_FEATURE_VOTE_BIT, Proven),
    (VK_SUBGROUP_FEATURE_BALLOT_BIT, Proven),
];

pub(crate) fn subgroup_operations() -> VkSubgroupFeatureFlags {
    SUBGROUP
        .iter()
        .filter(|&&(_, status)| shown(status))
        .fold(VK_SUBGROUP_FEATURE_BASIC_BIT, |ops, (bits, _)| ops | bits)
}

const REST: [Option<Status>; 5] = [Some(Proven), Some(Proven), Some(Proven), Some(Proven), None];

fn minor(shown: &dyn Fn(Status) -> bool) -> u32 {
    let whole = |&m: &usize| REST[m].is_some_and(shown) && lacking(m, shown).is_empty();
    ((0..REST.len()).take_while(whole).count() as u32).saturating_sub(1)
}

pub(crate) fn api_version() -> u32 {
    static MINOR: OnceLock<u32> = OnceLock::new();
    (1 << 22) | (*MINOR.get_or_init(|| minor(&shown)) << 12)
}

/// What version 1.`minor` asks for that is not there, among what `shown`
/// shows: each of its commands with no entry point, then each feature it
/// makes mandatory and the driver does not offer. Layer enumeration is the
/// loader's own (`LoaderDriverInterface.md`).
fn lacking(minor: usize, shown: &dyn Fn(Status) -> bool) -> Vec<String> {
    let by = format!("VK_VERSION_1_{minor}");
    let own = REQUIRES.iter().filter(|r| r.by == by);
    let commands = own.flat_map(|r| {
        let loaders = |n: &str| n.ends_with("LayerProperties");
        let instance = r.instance.iter();
        let instance = instance.filter(move |n| !loaders(n) && !has_command(n, false));
        instance.chain(r.device.iter().filter(|n| !has_command(n, true)))
    });
    let commands = commands.map(|n| (*n).to_owned());
    commands.chain(unmet(&by, shown)).collect()
}

fn unmet(by: &str, shown: &dyn Fn(Status) -> bool) -> Vec<String> {
    let offered = |f: &Feature| STATUS[*f as usize].is_some_and(shown);
    let extension = |name: &str| {
        let mut all = INSTANCE_EXTENSIONS.iter().chain(DEVICE_EXTENSIONS);
        all.any(|e| shown(e.status) && e.name.to_bytes() == name.as_bytes())
    };
    let holds = |t: &Term| match *t {
        Term::Extension(name) => extension(name),
        Term::Feature(f) => offered(&f),
    };
    let asked = |m: &&Mandate| m.by == by && (m.when.is_empty() || m.when.iter().any(holds));
    let unmet = MANDATES
        .iter()
        .filter(asked)
        .filter(|m| !m.any.iter().any(offered));
    let named = |m: &Mandate| {
        let names: Vec<String> = m.any.iter().map(|f| format!("{f:?}")).collect();
        names.join(" or ")
    };
    unmet.map(named).collect()
}

pub(crate) struct Extension {
    pub name: &'static CStr,
    pub spec: u32,
    pub status: Status,
}

const fn ext(name: &'static CStr, spec: u32, status: Status) -> Extension {
    Extension { name, spec, status }
}

pub(crate) const WSI: Status = Proven;

/// Colour spaces beyond sRGB: pass-through, which wayland's surfaces are
/// without a colour protocol.
pub(crate) const SWAPCHAIN_COLOR_SPACE: Status = Proven;

pub(crate) const INSTANCE_EXTENSIONS: &[Extension] = &[
    ext(
        VK_KHR_GET_PHYSICAL_DEVICE_PROPERTIES_2_EXTENSION_NAME,
        VK_KHR_GET_PHYSICAL_DEVICE_PROPERTIES_2_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_EXTENSION_NAME,
        VK_KHR_EXTERNAL_MEMORY_CAPABILITIES_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_EXTERNAL_SEMAPHORE_CAPABILITIES_EXTENSION_NAME,
        VK_KHR_EXTERNAL_SEMAPHORE_CAPABILITIES_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_SURFACE_EXTENSION_NAME,
        VK_KHR_SURFACE_SPEC_VERSION,
        WSI,
    ),
    ext(
        VK_KHR_WAYLAND_SURFACE_EXTENSION_NAME,
        VK_KHR_WAYLAND_SURFACE_SPEC_VERSION,
        WSI,
    ),
    ext(
        VK_EXT_SWAPCHAIN_COLOR_SPACE_EXTENSION_NAME,
        VK_EXT_SWAPCHAIN_COLOR_SPACE_SPEC_VERSION,
        SWAPCHAIN_COLOR_SPACE,
    ),
];

pub(crate) const DEVICE_EXTENSIONS: &[Extension] = &[
    ext(
        VK_KHR_TIMELINE_SEMAPHORE_EXTENSION_NAME,
        VK_KHR_TIMELINE_SEMAPHORE_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_MULTIVIEW_EXTENSION_NAME,
        VK_KHR_MULTIVIEW_SPEC_VERSION,
        MULTIVIEW,
    ),
    ext(
        VK_KHR_MAINTENANCE_1_EXTENSION_NAME,
        VK_KHR_MAINTENANCE_1_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_MAINTENANCE_2_EXTENSION_NAME,
        VK_KHR_MAINTENANCE_2_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_MAINTENANCE_3_EXTENSION_NAME,
        VK_KHR_MAINTENANCE_3_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_LOAD_STORE_OP_NONE_EXTENSION_NAME,
        VK_KHR_LOAD_STORE_OP_NONE_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_MAINTENANCE_5_EXTENSION_NAME,
        VK_KHR_MAINTENANCE_5_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_BIND_MEMORY_2_EXTENSION_NAME,
        VK_KHR_BIND_MEMORY_2_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_GET_MEMORY_REQUIREMENTS_2_EXTENSION_NAME,
        VK_KHR_GET_MEMORY_REQUIREMENTS_2_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_DEDICATED_ALLOCATION_EXTENSION_NAME,
        VK_KHR_DEDICATED_ALLOCATION_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_DESCRIPTOR_UPDATE_TEMPLATE_EXTENSION_NAME,
        VK_KHR_DESCRIPTOR_UPDATE_TEMPLATE_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_CREATE_RENDERPASS_2_EXTENSION_NAME,
        VK_KHR_CREATE_RENDERPASS_2_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_DEPTH_STENCIL_RESOLVE_EXTENSION_NAME,
        VK_KHR_DEPTH_STENCIL_RESOLVE_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME,
        VK_KHR_DYNAMIC_RENDERING_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_SYNCHRONIZATION_2_EXTENSION_NAME,
        VK_KHR_SYNCHRONIZATION_2_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_EXT_PRIVATE_DATA_EXTENSION_NAME,
        VK_EXT_PRIVATE_DATA_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME,
        VK_KHR_IMAGE_FORMAT_LIST_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_ROBUSTNESS_2_EXTENSION_NAME,
        VK_KHR_ROBUSTNESS_2_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_EXT_EXTENDED_DYNAMIC_STATE_EXTENSION_NAME,
        VK_EXT_EXTENDED_DYNAMIC_STATE_SPEC_VERSION,
        Proven,
    ),
    // Memory crosses a process as a dma-buf, through the host's share and
    // accept; a host without them refuses at allocation.
    ext(
        VK_KHR_EXTERNAL_MEMORY_EXTENSION_NAME,
        VK_KHR_EXTERNAL_MEMORY_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME,
        VK_KHR_EXTERNAL_MEMORY_FD_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME,
        VK_EXT_EXTERNAL_MEMORY_DMA_BUF_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME,
        VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_SPEC_VERSION,
        Proven,
    ),
    // A barrier names no queue family: handing memory to a foreign one
    // is the same barrier as any other.
    ext(
        VK_EXT_QUEUE_FAMILY_FOREIGN_EXTENSION_NAME,
        VK_EXT_QUEUE_FAMILY_FOREIGN_SPEC_VERSION,
        Proven,
    ),
    // A binary semaphore crosses as a sync file (`sync.rs`), even on a
    // host without them. zink calls these for every batch touching a shared
    // image whether they are offered or not.
    ext(
        VK_KHR_EXTERNAL_SEMAPHORE_EXTENSION_NAME,
        VK_KHR_EXTERNAL_SEMAPHORE_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME,
        VK_KHR_EXTERNAL_SEMAPHORE_FD_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_EXT_PHYSICAL_DEVICE_DRM_EXTENSION_NAME,
        VK_EXT_PHYSICAL_DEVICE_DRM_SPEC_VERSION,
        Proven,
    ),
    // As the KHR one.
    ext(
        VK_EXT_ROBUSTNESS_2_EXTENSION_NAME,
        VK_EXT_ROBUSTNESS_2_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_EXT_CUSTOM_BORDER_COLOR_EXTENSION_NAME,
        VK_EXT_CUSTOM_BORDER_COLOR_SPEC_VERSION,
        BORDERS,
    ),
    ext(
        VK_EXT_LINE_RASTERIZATION_EXTENSION_NAME,
        VK_EXT_LINE_RASTERIZATION_SPEC_VERSION,
        LINES,
    ),
    ext(
        VK_EXT_SCALAR_BLOCK_LAYOUT_EXTENSION_NAME,
        VK_EXT_SCALAR_BLOCK_LAYOUT_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_16BIT_STORAGE_EXTENSION_NAME,
        VK_KHR_16BIT_STORAGE_SPEC_VERSION,
        NARROW_STORAGE,
    ),
    ext(
        VK_KHR_8BIT_STORAGE_EXTENSION_NAME,
        VK_KHR_8BIT_STORAGE_SPEC_VERSION,
        NARROW_STORAGE,
    ),
    ext(
        VK_KHR_SHADER_FLOAT16_INT8_EXTENSION_NAME,
        VK_KHR_SHADER_FLOAT16_INT8_SPEC_VERSION,
        WIDTHS,
    ),
    ext(
        VK_KHR_SHADER_INTEGER_DOT_PRODUCT_EXTENSION_NAME,
        VK_KHR_SHADER_INTEGER_DOT_PRODUCT_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_EXT_SUBGROUP_SIZE_CONTROL_EXTENSION_NAME,
        VK_EXT_SUBGROUP_SIZE_CONTROL_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_AMD_DEVICE_COHERENT_MEMORY_EXTENSION_NAME,
        VK_AMD_DEVICE_COHERENT_MEMORY_SPEC_VERSION,
        COHERENT_MEMORY,
    ),
    ext(
        VK_KHR_COOPERATIVE_MATRIX_EXTENSION_NAME,
        VK_KHR_COOPERATIVE_MATRIX_SPEC_VERSION,
        MATRICES,
    ),
    ext(
        VK_EXT_SHADER_FLOAT8_EXTENSION_NAME,
        VK_EXT_SHADER_FLOAT8_SPEC_VERSION,
        MATRICES,
    ),
    ext(
        VK_EXT_TRANSFORM_FEEDBACK_EXTENSION_NAME,
        VK_EXT_TRANSFORM_FEEDBACK_SPEC_VERSION,
        XFB,
    ),
    ext(
        VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME,
        VK_EXT_VERTEX_ATTRIBUTE_DIVISOR_SPEC_VERSION,
        DIVISOR,
    ),
    ext(
        VK_KHR_VERTEX_ATTRIBUTE_DIVISOR_EXTENSION_NAME,
        VK_KHR_VERTEX_ATTRIBUTE_DIVISOR_SPEC_VERSION,
        DIVISOR,
    ),
    ext(
        VK_EXT_DEPTH_CLIP_ENABLE_EXTENSION_NAME,
        VK_EXT_DEPTH_CLIP_ENABLE_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_SWAPCHAIN_EXTENSION_NAME,
        VK_KHR_SWAPCHAIN_SPEC_VERSION,
        WSI,
    ),
    // The suite's cases need a display.
    ext(
        VK_KHR_SWAPCHAIN_MUTABLE_FORMAT_EXTENSION_NAME,
        VK_KHR_SWAPCHAIN_MUTABLE_FORMAT_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_KHR_VIDEO_QUEUE_EXTENSION_NAME,
        VK_KHR_VIDEO_QUEUE_SPEC_VERSION,
        VIDEO,
    ),
    ext(
        VK_KHR_VIDEO_DECODE_QUEUE_EXTENSION_NAME,
        VK_KHR_VIDEO_DECODE_QUEUE_SPEC_VERSION,
        VIDEO,
    ),
    ext(
        VK_KHR_VIDEO_DECODE_H264_EXTENSION_NAME,
        VK_KHR_VIDEO_DECODE_H264_SPEC_VERSION,
        VIDEO,
    ),
    ext(
        VK_KHR_VIDEO_DECODE_AV1_EXTENSION_NAME,
        VK_KHR_VIDEO_DECODE_AV1_SPEC_VERSION,
        VIDEO,
    ),
];

pub(crate) fn extensions(list: &[Extension]) -> Vec<VkExtensionProperties> {
    list.iter()
        .filter(|e| shown(e.status))
        .map(|e| extension(e.name, e.spec))
        .collect()
}

pub(crate) fn extension(name: &CStr, spec: u32) -> VkExtensionProperties {
    let mut e: VkExtensionProperties = zeroed();
    for (dst, &b) in e.extensionName.iter_mut().zip(name.to_bytes()) {
        *dst = b as core::ffi::c_char;
    }
    e.specVersion = spec;
    e
}

const FEATURES: &[(Feature, Status)] = &[
    // A shader reaches a buffer, and a draw its vertices, only through a
    // descriptor that bounds it: past the bound the card reads zeros and
    // drops the store.
    (Feature::robustBufferAccess, Proven),
    (Feature::robustBufferAccess2, Proven),
    (Feature::fullDrawIndexUint32, Proven),
    (Feature::imageCubeArray, Proven),
    (Feature::samplerAnisotropy, Proven),
    (Feature::samplerMirrorClampToEdge, Proven),
    (Feature::multiDrawIndirect, Proven),
    (Feature::shaderDrawParameters, Unproven),
    (Feature::drawIndirectFirstInstance, Proven),
    (Feature::independentBlend, Proven),
    (Feature::geometryShader, GEOMETRY),
    // A second source in an array of outputs does not compile, and some
    // blends of two sources come out wrong.
    (Feature::dualSrcBlend, Unproven),
    // A gather with an offset, one for each texel, or a value to compare.
    (Feature::shaderImageGatherExtended, Proven),
    (Feature::logicOp, Proven),
    (Feature::depthClamp, Proven),
    // Fragments shaded once per sample, by the pipeline's fraction or by a
    // shader that names its sample.
    (Feature::sampleRateShading, Proven),
    (Feature::textureCompressionBC, Proven),
    (Feature::shaderFloat64, WIDTHS),
    (Feature::shaderInt64, WIDTHS),
    (Feature::shaderInt16, WIDTHS),
    (Feature::depthBiasClamp, Proven),
    (Feature::depthBounds, Proven),
    // Helper lanes are kept from memory; a writing shader without early
    // tests draws with late Z.
    (Feature::fragmentStoresAndAtomics, Proven),
    // No case of the suite names it apart.
    (Feature::fillModeNonSolid, Unproven),
    (Feature::wideLines, Proven),
    (Feature::timelineSemaphore, Proven),
    (Feature::dynamicRendering, Proven),
    (Feature::extendedDynamicState, Proven),
    (Feature::maintenance5, Proven),
    // Lines that end square, and lines by the diamond rule; none smoothed
    // and none stippled.
    (Feature::rectangularLines, LINES),
    (Feature::bresenhamLines, LINES),
    // A sampler's own border colour, four words as they are given: no
    // format is needed to place them.
    (Feature::customBorderColors, BORDERS),
    (Feature::customBorderColorWithoutFormat, BORDERS),
    // A shader's loads and stores go by the offsets and strides its module
    // gives, whatever rule laid them out.
    (Feature::scalarBlockLayout, Proven),
    (Feature::storageBuffer16BitAccess, NARROW_STORAGE),
    (Feature::storageBuffer8BitAccess, NARROW_STORAGE),
    (Feature::shaderFloat16, WIDTHS),
    (Feature::shaderInt8, WIDTHS),
    (Feature::deviceCoherentMemory, COHERENT_MEMORY),
    (Feature::cooperativeMatrix_KHR, MATRICES),
    (Feature::shaderFloat8, MATRICES),
    (Feature::shaderFloat8CooperativeMatrix, MATRICES),
    // Whether depth is clipped, said apart from whether it is clamped.
    (Feature::depthClipEnable, Proven),
    // Null descriptors and null index buffers are zeros, which read as no
    // memory.
    (Feature::nullDescriptor, Proven),
    (Feature::multiview, MULTIVIEW),
    (Feature::multiviewGeometryShader, GEOMETRY),
    (Feature::transformFeedback, XFB),
    (Feature::vertexAttributeInstanceRateDivisor, DIVISOR),
    (Feature::vertexAttributeInstanceRateZeroDivisor, DIVISOR),
    (Feature::occlusionQueryPrecise, Proven),
    (Feature::hostQueryReset, Proven),
    (Feature::drawIndirectCount, Proven),
    (Feature::imagelessFramebuffer, Proven),
    (Feature::separateDepthStencilLayouts, Proven),
    // Strictly weaker than `scalarBlockLayout`, already proven.
    (Feature::uniformBufferStandardLayout, Proven),
    // A broadcast reads its lane from a scalar register, so a lane known only
    // at run time serves as a constant does; and a subgroup operation takes
    // an 8-, 16- or 64-bit type wherever a shader may compute with one.
    (Feature::subgroupBroadcastDynamicId, Proven),
    (Feature::shaderSubgroupExtendedTypes, Proven),
    (Feature::shaderTerminateInvocation, Proven),
    (Feature::shaderDemoteToHelperInvocation, Proven),
    (Feature::privateData, Proven),
    (Feature::pipelineCreationCacheControl, Proven),
    (Feature::synchronization2, Proven),
    (Feature::robustImageAccess, Proven),
    (Feature::robustImageAccess2, Proven),
    (Feature::subgroupSizeControl, Proven),
    (Feature::computeFullSubgroups, Proven),
    (Feature::maintenance4, Proven),
    (Feature::inlineUniformBlock, Proven),
    (Feature::shaderZeroInitializeWorkgroupMemory, Proven),
    (Feature::shaderIntegerDotProduct, Proven),
    (Feature::vulkanMemoryModel, Proven),
    (Feature::vulkanMemoryModelDeviceScope, Proven),
    (Feature::bufferDeviceAddress, Proven),
    (Feature::shaderUniformBufferArrayDynamicIndexing, Proven),
    (Feature::shaderSampledImageArrayDynamicIndexing, Proven),
    (Feature::shaderStorageBufferArrayDynamicIndexing, Proven),
    (Feature::shaderStorageImageArrayDynamicIndexing, Proven),
    (
        Feature::shaderUniformTexelBufferArrayDynamicIndexing,
        Proven,
    ),
    (
        Feature::shaderStorageTexelBufferArrayDynamicIndexing,
        Proven,
    ),
];

const STATUS: [Option<Status>; Feature::COUNT] = {
    let mut by_feature = [None; Feature::COUNT];
    let mut k = 0;
    while k < FEATURES.len() {
        let (feature, status) = FEATURES[k];
        assert!(by_feature[feature as usize].is_none(), "listed twice");
        by_feature[feature as usize] = Some(status);
        k += 1;
    }
    by_feature
};

pub(crate) fn offers(feature: Feature) -> bool {
    STATUS[feature as usize].is_some_and(shown)
}

/// Write whether each of `members` is offered, in order.
///
/// # Safety
/// `out` has room for a `VkBool32` a member.
unsafe fn fill(out: *mut VkBool32, members: &[Feature]) {
    for (k, &feature) in members.iter().enumerate() {
        // SAFETY: per the contract above.
        unsafe { out.add(k).write(offers(feature) as VkBool32) };
    }
}

const _: () = assert!(size_of::<VkPhysicalDeviceFeatures>() == 4 * CORE_FEATURES.len());

pub(crate) fn features() -> VkPhysicalDeviceFeatures {
    let mut f: VkPhysicalDeviceFeatures = zeroed();
    // SAFETY: the structure is a `VkBool32` a core feature and no more.
    unsafe { fill((&raw mut f).cast(), CORE_FEATURES) };
    f
}

fn members(ty: VkStructureType) -> Option<&'static [Feature]> {
    let &(_, members) = FEATURE_STRUCTS.iter().find(|s| s.0 == ty)?;
    Some(members)
}

/// Fill the feature structure `s` of type `ty` in a `VkPhysicalDeviceFeatures2`
/// chain; other structures are left as they are.
///
/// # Safety
/// `s` points at a structure of type `ty`.
pub(crate) unsafe fn chained_features(ty: VkStructureType, s: *mut c_void) {
    if let Some(members) = members(ty) {
        // SAFETY: per the contract above, `s` has these members past its header.
        unsafe { fill(s.byte_add(HEADER).cast(), members) };
    }
}

const HEADER: usize = size_of::<VkBaseOutStructure>();

/// Why a device cannot be made as `info` asks: an extension or a feature
/// the driver does not offer (`vkCreateDevice`'s two refusals).
///
/// # Safety
/// `info` is valid, with its names and chain.
pub(crate) unsafe fn refusal(info: &VkDeviceCreateInfo) -> Option<(VkResult, String)> {
    // SAFETY: per the contract above.
    unsafe {
        for k in 0..info.enabledExtensionCount as usize {
            let name = CStr::from_ptr(*info.ppEnabledExtensionNames.add(k));
            if !DEVICE_EXTENSIONS
                .iter()
                .any(|e| shown(e.status) && e.name == name)
            {
                let why = format!("extension {name:?} is not offered");
                return Some((VK_ERROR_EXTENSION_NOT_PRESENT, why));
            }
        }
        let refused = |asked: *const VkBool32, members: &[Feature]| {
            let unoffered = |&(k, &f): &(usize, &Feature)| *asked.add(k) != 0 && !offers(f);
            let (_, &feature) = members.iter().enumerate().find(unoffered)?;
            let why = format!("feature {feature:?} is not offered");
            Some((VK_ERROR_FEATURE_NOT_PRESENT, why))
        };
        if !info.pEnabledFeatures.is_null()
            && let Some(refusal) = refused(info.pEnabledFeatures.cast(), CORE_FEATURES)
        {
            return Some(refusal);
        }
        let mut next = info.pNext.cast::<VkBaseOutStructure>();
        while !next.is_null() {
            if let Some(members) = members((*next).sType)
                && let Some(refusal) = refused(next.byte_add(HEADER).cast(), members)
            {
                return Some(refusal);
            }
            next = (*next).pNext;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::{
        EXTENSION_DEPENDS, VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES,
        VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES,
        VkPhysicalDeviceTimelineSemaphoreFeatures, VkPhysicalDeviceVulkan12Features,
    };

    fn advertised(shown: impl Fn(Status) -> bool) -> Vec<String> {
        let versions = (0..=minor(&shown)).map(|m| format!("VK_VERSION_1_{m}"));
        let exts = INSTANCE_EXTENSIONS
            .iter()
            .chain(DEVICE_EXTENSIONS)
            .filter(|e| shown(e.status))
            .map(|e| e.name.to_str().unwrap().to_owned());
        versions.chain(exts).collect()
    }

    /// Whether vk.xml's dependency expression `e` holds over `have`: names,
    /// `,` for or, `+` for and, parentheses; empty holds.
    fn holds(e: &str, have: &[String]) -> bool {
        fn expr(s: &mut &str, have: &[String]) -> bool {
            let mut v = term(s, have);
            while let Some(op) = s.chars().next().filter(|c| *c == ',' || *c == '+') {
                *s = &s[1..];
                let w = term(s, have);
                v = if op == ',' { v || w } else { v && w };
            }
            v
        }
        fn term(s: &mut &str, have: &[String]) -> bool {
            if let Some(rest) = s.strip_prefix('(') {
                *s = rest;
                let v = expr(s, have);
                *s = s.strip_prefix(')').expect("a closing parenthesis");
                return v;
            }
            let end = s.find([',', '+', ')']).unwrap_or(s.len());
            let (name, rest) = s.split_at(end);
            *s = rest;
            have.iter().any(|h| h == name)
        }
        let mut s = e;
        e.is_empty() || expr(&mut s, have)
    }

    #[test]
    fn a_version_is_advertised_once_nothing_of_it_is_lacking() {
        assert_eq!((minor(&|s| s == Proven), minor(&|_| true)), (3, 3));
        let built: [Vec<String>; REST.len()] = core::array::from_fn(|m| lacking(m, &|_| true));
        assert_eq!(built, LACKING.map(|names| names.to_vec()));
    }

    const LACKING: [&[&str]; REST.len()] = [
        &[],
        &[],
        &[],
        &[],
        &[
            "vkMapMemory2",
            "vkUnmapMemory2",
            "vkCopyMemoryToImage",
            "vkCopyImageToMemory",
            "vkCopyImageToImage",
            "vkTransitionImageLayout",
            "vkCmdPushDescriptorSet",
            "vkCmdPushDescriptorSetWithTemplate",
            "vkCmdBindDescriptorSets2",
            "vkCmdPushConstants2",
            "vkCmdPushDescriptorSet2",
            "vkCmdPushDescriptorSetWithTemplate2",
            "vkCmdSetLineStipple",
            "vkCmdSetRenderingAttachmentLocations",
            "vkCmdSetRenderingInputAttachmentIndices",
            "shaderStorageImageExtendedFormats",
            "largePoints",
            "samplerYcbcrConversion",
            "variablePointers",
            "variablePointersStorageBuffer",
            "globalPriorityQuery",
            "shaderSubgroupRotate",
            "shaderSubgroupRotateClustered",
            "shaderFloatControls2",
            "shaderExpectAssume",
            "indexTypeUint8",
            "pushDescriptor",
            "dynamicRenderingLocalRead",
            "maintenance6",
            "pipelineRobustness",
        ],
    ];

    #[test]
    fn every_advertised_extensions_command_resolves() {
        let have = advertised(|_| true);
        let mut missing: Vec<&str> = Vec::new();
        for r in REQUIRES {
            if r.by.starts_with("VK_VERSION") || !have.iter().any(|h| h == r.by) {
                continue;
            }
            if !holds(r.depends, &have) {
                continue;
            }
            missing.extend(r.instance.iter().filter(|n| !has_command(n, false)));
            missing.extend(r.device.iter().filter(|n| !has_command(n, true)));
        }
        assert!(missing.is_empty(), "no entry point: {missing:?}");
    }

    #[test]
    fn every_advertised_extension_has_what_it_needs() {
        let views: [&dyn Fn(Status) -> bool; 2] = [&|s| s == Proven, &|_| true];
        for shown in views {
            let have = advertised(shown);
            for (name, depends) in EXTENSION_DEPENDS {
                if have.iter().any(|h| h == name) {
                    assert!(holds(depends, &have), "{name} needs {depends}");
                    assert_eq!(unmet(name, shown), [""; 0], "{name} makes them mandatory");
                }
            }
        }
    }

    fn device_info(next: *const c_void) -> VkDeviceCreateInfo {
        let mut info: VkDeviceCreateInfo = zeroed();
        info.pNext = next;
        info
    }

    #[test]
    fn a_feature_reads_the_same_from_every_structure() {
        // SAFETY: plain data, each filled as the structure its type names.
        unsafe {
            let mut own: VkPhysicalDeviceTimelineSemaphoreFeatures = zeroed();
            let ty = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES;
            chained_features(ty, (&raw mut own).cast());
            let mut gathered: VkPhysicalDeviceVulkan12Features = zeroed();
            let ty = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES;
            chained_features(ty, (&raw mut gathered).cast());
            assert_eq!((own.timelineSemaphore, gathered.timelineSemaphore), (1, 1));
            assert_eq!(gathered.scalarBlockLayout, 1);
            assert_eq!(gathered.descriptorIndexing, 0);
            assert!(gathered.pNext.is_null());
        }
        let core = features();
        assert_eq!((core.depthClamp, core.tessellationShader), (1, 0));
    }

    #[test]
    fn create_device_refuses_what_is_not_offered() {
        // SAFETY: each info and chain below is valid.
        let refused = |info: &VkDeviceCreateInfo| unsafe { refusal(info) }.map(|r| r.0);

        let mut timeline: VkPhysicalDeviceTimelineSemaphoreFeatures = zeroed();
        timeline.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES;
        timeline.timelineSemaphore = 1;
        assert_eq!(refused(&device_info((&raw const timeline).cast())), None);

        // A feature structure the driver names nowhere:
        // `VkPhysicalDeviceShaderAtomicInt64Features`, its first member.
        let ty = 1000180000;
        let mut unnamed = vec![0u32; 4 + members(ty).unwrap().len()];
        unnamed[0] = ty as u32;
        unnamed[4] = 1;
        let info = device_info(unnamed.as_ptr().cast());
        assert_eq!(refused(&info), Some(VK_ERROR_FEATURE_NOT_PRESENT));

        let core_info = |f: fn(&mut VkPhysicalDeviceFeatures)| {
            let mut core: VkPhysicalDeviceFeatures = zeroed();
            f(&mut core);
            let mut info = device_info(core::ptr::null());
            info.pEnabledFeatures = &raw const core;
            refused(&info)
        };
        assert_eq!(
            core_info(|f| f.tessellationShader = 1),
            Some(VK_ERROR_FEATURE_NOT_PRESENT)
        );
        assert_eq!(core_info(|f| f.fullDrawIndexUint32 = 1), None);

        let names = [
            c"VK_KHR_timeline_semaphore".as_ptr(),
            c"VK_KHR_ray_query".as_ptr(),
        ];
        let mut info = device_info(core::ptr::null());
        info.ppEnabledExtensionNames = names.as_ptr();
        info.enabledExtensionCount = 1;
        assert_eq!(refused(&info), None);
        info.enabledExtensionCount = 2;
        assert_eq!(refused(&info), Some(VK_ERROR_EXTENSION_NOT_PRESENT));
    }
}
