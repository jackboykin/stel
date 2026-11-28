//! What the driver advertises: the api version, every extension and every
//! feature, each marked by whether it has been exercised on the card.
//!
//! An entry is advertised when it works. `Proven` ones are always shown;
//! `Unproven` ones are built but have not run on the card, and are shown
//! only when `STEL_UNPROVEN` is set, for testing. A card session flips them
//! to `Proven` one at a time.

use core::ffi::{CStr, c_void};
use std::sync::OnceLock;

use super::vk_defs::{
    FEATURE_STRUCTS, VK_ERROR_EXTENSION_NOT_PRESENT, VK_ERROR_FEATURE_NOT_PRESENT,
    VK_EXT_CUSTOM_BORDER_COLOR_EXTENSION_NAME, VK_EXT_CUSTOM_BORDER_COLOR_SPEC_VERSION,
    VK_EXT_DEPTH_CLIP_ENABLE_EXTENSION_NAME, VK_EXT_DEPTH_CLIP_ENABLE_SPEC_VERSION,
    VK_EXT_EXTENDED_DYNAMIC_STATE_EXTENSION_NAME, VK_EXT_EXTENDED_DYNAMIC_STATE_SPEC_VERSION,
    VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME, VK_EXT_EXTERNAL_MEMORY_DMA_BUF_SPEC_VERSION,
    VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME, VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_SPEC_VERSION,
    VK_EXT_LINE_RASTERIZATION_EXTENSION_NAME, VK_EXT_LINE_RASTERIZATION_SPEC_VERSION,
    VK_EXT_PHYSICAL_DEVICE_DRM_EXTENSION_NAME, VK_EXT_PHYSICAL_DEVICE_DRM_SPEC_VERSION,
    VK_EXT_QUEUE_FAMILY_FOREIGN_EXTENSION_NAME, VK_EXT_QUEUE_FAMILY_FOREIGN_SPEC_VERSION,
    VK_EXT_ROBUSTNESS_2_EXTENSION_NAME, VK_EXT_ROBUSTNESS_2_SPEC_VERSION,
    VK_EXT_SCALAR_BLOCK_LAYOUT_EXTENSION_NAME, VK_EXT_SCALAR_BLOCK_LAYOUT_SPEC_VERSION,
    VK_EXT_SWAPCHAIN_COLOR_SPACE_EXTENSION_NAME, VK_EXT_SWAPCHAIN_COLOR_SPACE_SPEC_VERSION,
    VK_KHR_BIND_MEMORY_2_EXTENSION_NAME, VK_KHR_BIND_MEMORY_2_SPEC_VERSION,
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
    VK_KHR_IMAGE_FORMAT_LIST_SPEC_VERSION, VK_KHR_MAINTENANCE_1_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_1_SPEC_VERSION, VK_KHR_MAINTENANCE_2_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_2_SPEC_VERSION, VK_KHR_MAINTENANCE_3_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_3_SPEC_VERSION, VK_KHR_MAINTENANCE_5_EXTENSION_NAME,
    VK_KHR_MAINTENANCE_5_SPEC_VERSION, VK_KHR_MULTIVIEW_EXTENSION_NAME,
    VK_KHR_MULTIVIEW_SPEC_VERSION, VK_KHR_ROBUSTNESS_2_EXTENSION_NAME,
    VK_KHR_ROBUSTNESS_2_SPEC_VERSION, VK_KHR_SURFACE_EXTENSION_NAME, VK_KHR_SURFACE_SPEC_VERSION,
    VK_KHR_SWAPCHAIN_EXTENSION_NAME, VK_KHR_SWAPCHAIN_SPEC_VERSION,
    VK_KHR_TIMELINE_SEMAPHORE_EXTENSION_NAME, VK_KHR_TIMELINE_SEMAPHORE_SPEC_VERSION,
    VK_KHR_WAYLAND_SURFACE_EXTENSION_NAME, VK_KHR_WAYLAND_SURFACE_SPEC_VERSION,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_FEATURES_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_CLIP_ENABLE_FEATURES_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DYNAMIC_RENDERING_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTENDED_DYNAMIC_STATE_FEATURES_EXT,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_LINE_RASTERIZATION_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_5_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTIVIEW_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_KHR,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SCALAR_BLOCK_LAYOUT_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES, VkBaseOutStructure, VkBool32,
    VkDeviceCreateInfo, VkExtensionProperties, VkPhysicalDeviceCustomBorderColorFeaturesEXT,
    VkPhysicalDeviceDepthClipEnableFeaturesEXT, VkPhysicalDeviceDynamicRenderingFeatures,
    VkPhysicalDeviceExtendedDynamicStateFeaturesEXT, VkPhysicalDeviceFeatures,
    VkPhysicalDeviceFeatures2, VkPhysicalDeviceLineRasterizationFeatures,
    VkPhysicalDeviceMaintenance5Features, VkPhysicalDeviceMultiviewFeatures,
    VkPhysicalDeviceRobustness2FeaturesKHR, VkPhysicalDeviceScalarBlockLayoutFeatures,
    VkPhysicalDeviceTimelineSemaphoreFeatures, VkResult, VkStructureType,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Status {
    Proven,
    Unproven,
}
use Status::{Proven, Unproven};

pub(crate) fn shown(status: Status) -> bool {
    static UNPROVEN: OnceLock<bool> = OnceLock::new();
    status == Proven || *UNPROVEN.get_or_init(|| std::env::var_os("STEL_UNPROVEN").is_some())
}

fn on(status: Status) -> VkBool32 {
    shown(status) as VkBool32
}

/// Vulkan 1.1 once its commands exist; it requires `MULTIVIEW`.
const VULKAN_1_1: Status = Unproven;

pub(crate) const MULTIVIEW: Status = Proven;
/// Lines in a mode the pipeline names.
pub(crate) const LINES: Status = Proven;
/// Samplers with border colours of their own.
pub(crate) const BORDERS: Status = Proven;

pub(crate) fn api_version() -> u32 {
    if shown(VULKAN_1_1) {
        (1 << 22) | (1 << 12)
    } else {
        1 << 22
    }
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
        Unproven,
    ),
    ext(
        VK_KHR_EXTERNAL_SEMAPHORE_CAPABILITIES_EXTENSION_NAME,
        VK_KHR_EXTERNAL_SEMAPHORE_CAPABILITIES_SPEC_VERSION,
        Unproven,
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
        Unproven,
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
        VK_KHR_MAINTENANCE_5_EXTENSION_NAME,
        VK_KHR_MAINTENANCE_5_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_KHR_BIND_MEMORY_2_EXTENSION_NAME,
        VK_KHR_BIND_MEMORY_2_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_KHR_GET_MEMORY_REQUIREMENTS_2_EXTENSION_NAME,
        VK_KHR_GET_MEMORY_REQUIREMENTS_2_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_DEDICATED_ALLOCATION_EXTENSION_NAME,
        VK_KHR_DEDICATED_ALLOCATION_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_KHR_DESCRIPTOR_UPDATE_TEMPLATE_EXTENSION_NAME,
        VK_KHR_DESCRIPTOR_UPDATE_TEMPLATE_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_CREATE_RENDERPASS_2_EXTENSION_NAME,
        VK_KHR_CREATE_RENDERPASS_2_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_KHR_DEPTH_STENCIL_RESOLVE_EXTENSION_NAME,
        VK_KHR_DEPTH_STENCIL_RESOLVE_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME,
        VK_KHR_DYNAMIC_RENDERING_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME,
        VK_KHR_IMAGE_FORMAT_LIST_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_ROBUSTNESS_2_EXTENSION_NAME,
        VK_KHR_ROBUSTNESS_2_SPEC_VERSION,
        Unproven,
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
        Unproven,
    ),
    ext(
        VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME,
        VK_KHR_EXTERNAL_MEMORY_FD_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME,
        VK_EXT_EXTERNAL_MEMORY_DMA_BUF_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME,
        VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_SPEC_VERSION,
        Unproven,
    ),
    // A barrier names no queue family: handing memory to a foreign one
    // is the same barrier as any other.
    ext(
        VK_EXT_QUEUE_FAMILY_FOREIGN_EXTENSION_NAME,
        VK_EXT_QUEUE_FAMILY_FOREIGN_SPEC_VERSION,
        Unproven,
    ),
    // A binary semaphore crosses as a sync file (`sync.rs`), even on a
    // host without them. zink calls these for every batch touching a shared
    // image whether they are offered or not.
    ext(
        VK_KHR_EXTERNAL_SEMAPHORE_EXTENSION_NAME,
        VK_KHR_EXTERNAL_SEMAPHORE_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME,
        VK_KHR_EXTERNAL_SEMAPHORE_FD_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_EXT_PHYSICAL_DEVICE_DRM_EXTENSION_NAME,
        VK_EXT_PHYSICAL_DEVICE_DRM_SPEC_VERSION,
        Unproven,
    ),
    ext(
        VK_EXT_ROBUSTNESS_2_EXTENSION_NAME,
        VK_EXT_ROBUSTNESS_2_SPEC_VERSION,
        Unproven,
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
        VK_EXT_DEPTH_CLIP_ENABLE_EXTENSION_NAME,
        VK_EXT_DEPTH_CLIP_ENABLE_SPEC_VERSION,
        Proven,
    ),
    ext(
        VK_KHR_SWAPCHAIN_EXTENSION_NAME,
        VK_KHR_SWAPCHAIN_SPEC_VERSION,
        WSI,
    ),
];

pub(crate) fn extensions(list: &[Extension]) -> Vec<VkExtensionProperties> {
    list.iter()
        .filter(|e| shown(e.status))
        .map(|e| extension(e.name, e.spec))
        .collect()
}

fn extension(name: &CStr, spec: u32) -> VkExtensionProperties {
    // SAFETY: plain data.
    let mut e: VkExtensionProperties = unsafe { core::mem::zeroed() };
    for (dst, &b) in e.extensionName.iter_mut().zip(name.to_bytes()) {
        *dst = b as core::ffi::c_char;
    }
    e.specVersion = spec;
    e
}

pub(crate) fn features() -> VkPhysicalDeviceFeatures {
    // SAFETY: plain data; every feature starts off.
    let mut f: VkPhysicalDeviceFeatures = unsafe { core::mem::zeroed() };
    f.fullDrawIndexUint32 = on(Proven);
    f.multiDrawIndirect = on(Proven);
    f.drawIndirectFirstInstance = on(Proven);
    // The draw path writes their state; nothing draws on the card yet.
    f.independentBlend = on(Unproven);
    f.dualSrcBlend = on(Unproven);
    f.logicOp = on(Unproven);
    f.depthClamp = on(Proven);
    f.depthBiasClamp = on(Unproven);
    f.depthBounds = on(Unproven);
    f.fillModeNonSolid = on(Unproven);
    f.wideLines = on(Unproven);
    f
}

fn bools<T>(v: T) -> Vec<VkBool32> {
    let n = (size_of::<T>() - 16) / 4;
    // SAFETY: a feature structure is a header and `n` VkBool32s.
    unsafe { core::slice::from_raw_parts((&raw const v).byte_add(16).cast(), n).to_vec() }
}

fn offered(ty: VkStructureType) -> Option<Vec<VkBool32>> {
    // SAFETY: feature structures are plain data; zeroed is every feature off.
    unsafe {
        Some(match ty {
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2 => {
                let mut v: VkPhysicalDeviceFeatures2 = core::mem::zeroed();
                v.features = features();
                bools(v)
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES => {
                let mut v: VkPhysicalDeviceTimelineSemaphoreFeatures = core::mem::zeroed();
                v.timelineSemaphore = on(Proven);
                bools(v)
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DYNAMIC_RENDERING_FEATURES => {
                let mut v: VkPhysicalDeviceDynamicRenderingFeatures = core::mem::zeroed();
                v.dynamicRendering = on(Unproven);
                bools(v)
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTENDED_DYNAMIC_STATE_FEATURES_EXT => {
                let mut v: VkPhysicalDeviceExtendedDynamicStateFeaturesEXT = core::mem::zeroed();
                v.extendedDynamicState = on(Proven);
                bools(v)
            }
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_5_FEATURES => {
                let mut v: VkPhysicalDeviceMaintenance5Features = core::mem::zeroed();
                v.maintenance5 = on(Unproven);
                bools(v)
            }
            // Lines that end square, and lines by the diamond rule; none
            // smoothed and none stippled.
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_LINE_RASTERIZATION_FEATURES => {
                let mut v: VkPhysicalDeviceLineRasterizationFeatures = core::mem::zeroed();
                v.rectangularLines = on(LINES);
                v.bresenhamLines = on(LINES);
                bools(v)
            }
            // A sampler's own border colour, four words as they are given:
            // no format is needed to place them.
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_FEATURES_EXT => {
                let mut v: VkPhysicalDeviceCustomBorderColorFeaturesEXT = core::mem::zeroed();
                v.customBorderColors = on(BORDERS);
                v.customBorderColorWithoutFormat = on(BORDERS);
                bools(v)
            }
            // A shader's loads and stores go by the offsets and strides its
            // module gives, whatever rule laid them out.
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_SCALAR_BLOCK_LAYOUT_FEATURES => {
                let mut v: VkPhysicalDeviceScalarBlockLayoutFeatures = core::mem::zeroed();
                v.scalarBlockLayout = on(Proven);
                bools(v)
            }
            // Whether depth is clipped, said apart from whether it is clamped.
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DEPTH_CLIP_ENABLE_FEATURES_EXT => {
                let mut v: VkPhysicalDeviceDepthClipEnableFeaturesEXT = core::mem::zeroed();
                v.depthClipEnable = on(Proven);
                bools(v)
            }
            // Null descriptors and null index buffers are zeros, which read
            // as no memory.
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_KHR => {
                let mut v: VkPhysicalDeviceRobustness2FeaturesKHR = core::mem::zeroed();
                v.nullDescriptor = on(Unproven);
                bools(v)
            }
            // Multiview for draws; not for geometry or tessellation, which
            // the driver lacks.
            VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MULTIVIEW_FEATURES => {
                let mut v: VkPhysicalDeviceMultiviewFeatures = core::mem::zeroed();
                v.multiview = on(MULTIVIEW);
                bools(v)
            }
            _ => {
                let &(_, n) = FEATURE_STRUCTS.iter().find(|f| f.0 == ty)?;
                vec![0; n]
            }
        })
    }
}

/// Fill the feature structure `s` of type `ty` in a `VkPhysicalDeviceFeatures2`
/// chain; other structures are left as they are.
///
/// # Safety
/// `s` points at a structure of type `ty`.
pub(crate) unsafe fn chained_features(ty: VkStructureType, s: *mut c_void) {
    if let Some(v) = offered(ty) {
        // SAFETY: per the contract above, `s` has `v.len()` members past its header.
        unsafe { core::ptr::copy_nonoverlapping(v.as_ptr(), s.byte_add(16).cast(), v.len()) };
    }
}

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
        let unoffered = |asked: &[VkBool32], offered: &[VkBool32]| {
            asked
                .iter()
                .zip(offered)
                .position(|(&a, &o)| a != 0 && o == 0)
        };
        let refuse = |ty, at| {
            let why = format!("feature {at} of structure type {ty} is not offered");
            Some((VK_ERROR_FEATURE_NOT_PRESENT, why))
        };
        if !info.pEnabledFeatures.is_null() {
            let core = bools(VkPhysicalDeviceFeatures2 {
                sType: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2,
                pNext: core::ptr::null_mut(),
                features: features(),
            });
            let asked = core::slice::from_raw_parts(info.pEnabledFeatures.cast(), core.len());
            if let Some(at) = unoffered(asked, &core) {
                return refuse(VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, at);
            }
        }
        let mut next = info.pNext.cast::<VkBaseOutStructure>();
        while !next.is_null() {
            let ty = (*next).sType;
            if let Some(v) = offered(ty) {
                let asked = core::slice::from_raw_parts(next.byte_add(16).cast(), v.len());
                if let Some(at) = unoffered(asked, &v) {
                    return refuse(ty, at);
                }
            }
            next = (*next).pNext;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use core::ffi::c_char;

    use super::*;
    use crate::vk_defs::{EXTENSION_DEPENDS, REQUIRES};

    fn advertised(shown: impl Fn(Status) -> bool) -> Vec<String> {
        let minor = if shown(VULKAN_1_1) { 1 } else { 0 };
        let versions = (0..=minor).map(|m| format!("VK_VERSION_1_{m}"));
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

    fn resolves(device: bool, name: &str) -> bool {
        let c = std::ffi::CString::new(name).unwrap();
        let p: *const c_char = c.as_ptr();
        // SAFETY: lookups by a nul-terminated name read no handle.
        let f = unsafe {
            if device {
                super::super::icd::get_device_proc_addr(core::ptr::null_mut(), p)
            } else {
                super::super::icd::get_instance_proc_addr(core::ptr::null_mut(), p)
            }
        };
        !f.is_null()
    }

    /// Every command of a version or extension the driver may advertise
    /// resolves, so no application calls through a null pointer. Layer
    /// enumeration is the loader's own (`LoaderDriverInterface.md`).
    #[test]
    fn every_advertised_command_resolves() {
        let have = advertised(|_| true);
        let mut missing = Vec::new();
        for r in REQUIRES {
            if !have.iter().any(|h| h == r.by) || !holds(r.depends, &have) {
                continue;
            }
            let loader = |n: &&&str| !n.ends_with("LayerProperties");
            for &n in r.instance.iter().filter(loader) {
                if !resolves(false, n) {
                    missing.push(n);
                }
            }
            for &n in r.device {
                if !resolves(true, n) {
                    missing.push(n);
                }
            }
        }
        assert!(missing.is_empty(), "no entry point: {missing:?}");
    }

    #[test]
    fn every_advertised_extension_has_its_dependencies() {
        for have in [advertised(|s| s == Proven), advertised(|_| true)] {
            for (name, depends) in EXTENSION_DEPENDS {
                if have.iter().any(|h| h == name) {
                    assert!(holds(depends, &have), "{name} needs {depends}");
                }
            }
        }
    }

    fn device_info(next: *const c_void) -> VkDeviceCreateInfo {
        // SAFETY: plain data.
        let mut info: VkDeviceCreateInfo = unsafe { core::mem::zeroed() };
        info.pNext = next;
        info
    }

    #[test]
    fn create_device_refuses_what_is_not_offered() {
        // SAFETY: each info and chain below is valid.
        let refused = |info: &VkDeviceCreateInfo| unsafe { refusal(info) }.map(|r| r.0);

        // SAFETY: plain data.
        let mut timeline: VkPhysicalDeviceTimelineSemaphoreFeatures =
            unsafe { core::mem::zeroed() };
        timeline.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES;
        timeline.timelineSemaphore = 1;
        assert_eq!(refused(&device_info((&raw const timeline).cast())), None);

        // A feature structure the driver names nowhere:
        // `VkPhysicalDeviceShaderAtomicInt64Features`, its first member.
        let (ty, n) = *FEATURE_STRUCTS.iter().find(|f| f.0 == 1000180000).unwrap();
        let mut unnamed = vec![0u32; 4 + n];
        unnamed[0] = ty as u32;
        unnamed[4] = 1;
        let info = device_info(unnamed.as_ptr().cast());
        assert_eq!(refused(&info), Some(VK_ERROR_FEATURE_NOT_PRESENT));

        let core_info = |f: fn(&mut VkPhysicalDeviceFeatures)| {
            // SAFETY: plain data.
            let mut core: VkPhysicalDeviceFeatures = unsafe { core::mem::zeroed() };
            f(&mut core);
            let mut info = device_info(core::ptr::null());
            info.pEnabledFeatures = &raw const core;
            refused(&info)
        };
        assert_eq!(
            core_info(|f| f.geometryShader = 1),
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
