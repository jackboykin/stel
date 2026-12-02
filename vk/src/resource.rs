use stel_core::gc::v12_0_cb::{ColorEncoding, ColorTarget};
use stel_core::gc::v12_0_cb_defs::{Z_16, Z_32_FLOAT, Z_INVALID};
use stel_core::gc::v12_0_db::DepthTarget;
use stel_core::gc::v12_0_surface::{Dim, Layout, Surface, Tiling, layout};

use super::format::{Format, format};
use super::format_caps_defs::caps;
use super::handle::{drop_handle, handle, new_handle};
use super::instance::find_in_chain;
use super::memory::Chunk;
use super::physical::{MOD_LINEAR, image_format, tiling_of};
use super::vk_defs::{
    VK_ERROR_FEATURE_NOT_PRESENT, VK_ERROR_FORMAT_NOT_SUPPORTED,
    VK_ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT, VK_FORMAT_D16_UNORM,
    VK_FORMAT_D32_SFLOAT, VK_FORMAT_S8_UINT, VK_IMAGE_ASPECT_STENCIL_BIT, VK_IMAGE_TILING_LINEAR,
    VK_IMAGE_TYPE_1D, VK_IMAGE_TYPE_2D, VK_STRUCTURE_TYPE_BIND_IMAGE_MEMORY_SWAPCHAIN_INFO_KHR,
    VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_MEMORY_DEDICATED_REQUIREMENTS, VK_SUCCESS, VkAllocationCallbacks,
    VkBindBufferMemoryInfo, VkBindImageMemoryInfo, VkBindImageMemorySwapchainInfoKHR,
    VkBindSparseInfo, VkBuffer, VkBufferCreateInfo, VkBufferDeviceAddressInfo,
    VkBufferMemoryRequirementsInfo2, VkDevice, VkDeviceAddress, VkDeviceBufferMemoryRequirements,
    VkDeviceImageMemoryRequirements, VkDeviceImageSubresourceInfo, VkDeviceMemory, VkDeviceSize,
    VkExtent3D, VkFence, VkFormat, VkImage, VkImageAspectFlags, VkImageCreateInfo,
    VkImageDrmFormatModifierExplicitCreateInfoEXT, VkImageDrmFormatModifierPropertiesEXT,
    VkImageMemoryRequirementsInfo2, VkImageSparseMemoryRequirementsInfo2, VkImageSubresource,
    VkImageSubresource2, VkMemoryDedicatedRequirements, VkMemoryRequirements,
    VkMemoryRequirements2, VkQueue, VkResult, VkSparseImageMemoryRequirements,
    VkSparseImageMemoryRequirements2, VkSubresourceLayout, VkSubresourceLayout2,
};

pub(crate) struct Buffer {
    pub size: u64,
    pub va: u64,
    pub cpu: *mut u8,
}

pub(crate) struct Image {
    pub vk_format: VkFormat,
    pub format: Format,
    pub depth: Option<u32>,
    /// Bytes from the image's start to its stencil plane, when it has
    /// stencil (0 for a stencil-only image, whose one plane it is).
    pub stencil: Option<u64>,
    /// Level 0's extent in texels; the layout counts in blocks.
    pub width: u32,
    pub height: u32,
    pub layout: Layout,
    pub bytes: u64,
    pub va: u64,
}

impl Image {
    pub(crate) fn target(
        &self,
        format: ColorEncoding,
        level: u32,
        layers: (u32, u32),
    ) -> Option<ColorTarget> {
        let s = self.layout.surface;
        if !self.plain() {
            return None;
        }
        Some(ColorTarget {
            format,
            tiling: s.tiling,
            pitch: self.layout.custom_pitch(),
            width: self.width,
            height: self.height,
            samples: s.samples,
            levels: s.levels,
            layers: s.layers,
            level,
            first_layer: layers.0,
            last_layer: layers.1,
            va: self.va,
        })
    }

    /// The plane `aspect` names: its start in the image and its layout. A
    /// depth and stencil image's stencil plane follows its depth plane with
    /// a byte a texel; any other aspect names the image's first plane.
    pub(crate) fn plane(&self, aspect: VkImageAspectFlags) -> (u64, Layout) {
        match self.stencil {
            Some(at) if aspect == VK_IMAGE_ASPECT_STENCIL_BIT && self.depth.is_some() => {
                let s = Surface {
                    bpe: 1,
                    ..self.layout.surface
                };
                (at, layout(s).unwrap_or(self.layout))
            }
            _ => (0, self.layout),
        }
    }

    /// The format the plane `aspect` names reads in: stencil as S8, depth
    /// as its depth format alone, any other as the image's own.
    pub(crate) fn aspect_format(&self, aspect: VkImageAspectFlags) -> VkFormat {
        match (aspect, self.depth) {
            (VK_IMAGE_ASPECT_STENCIL_BIT, _) => VK_FORMAT_S8_UINT,
            (_, Some(Z_16)) => VK_FORMAT_D16_UNORM,
            (_, Some(Z_32_FLOAT)) => VK_FORMAT_D32_SFLOAT,
            _ => self.vk_format,
        }
    }

    fn plain(&self) -> bool {
        let s = self.layout.surface;
        s.dim == Dim::D2 && matches!(s.samples, 1 | 2 | 4 | 8)
    }

    pub(crate) fn depth_target(
        &self,
        level: u32,
        layers: (u32, u32),
        read_only: (bool, bool),
    ) -> Option<DepthTarget> {
        if (self.depth.is_none() && self.stencil.is_none()) || !self.plain() {
            return None;
        }
        Some(DepthTarget {
            format: self.depth.unwrap_or(Z_INVALID),
            stencil: self.stencil.is_some(),
            width: self.width,
            height: self.height,
            samples: self.layout.surface.samples,
            levels: self.layout.surface.levels,
            level,
            first_layer: layers.0,
            last_layer: layers.1,
            va: self.va,
            stencil_va: self.va + self.stencil.unwrap_or(0),
            depth_read_only: read_only.0,
            stencil_read_only: read_only.1,
        })
    }
}

/// The bytes a texel of a depth plane holds in the depth format `z`: its
/// depth bits alone. None for a format whose plane is not built.
pub(crate) fn depth_bytes(z: u32) -> Option<u32> {
    match z {
        Z_16 => Some(2),
        Z_32_FLOAT => Some(4),
        _ => None,
    }
}

/// Buffers start on a dword: the CP's dma and buffer descriptors address
/// dwords.
const BUFFER_ALIGN: u64 = 4;

pub(crate) unsafe extern "system" fn create_buffer(
    _h: VkDevice,
    info: *const VkBufferCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkBuffer,
) -> VkResult {
    // SAFETY: valid info and out pointer.
    unsafe {
        *out = new_handle(Buffer {
            size: (*info).size,
            va: 0,
            cpu: core::ptr::null_mut(),
        })
    };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_buffer(
    _h: VkDevice,
    b: VkBuffer,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's buffer.
    unsafe { drop_handle::<Buffer>(b) };
}

fn buffer_requirements(b: &Buffer) -> VkMemoryRequirements {
    VkMemoryRequirements {
        size: b.size.div_ceil(BUFFER_ALIGN) * BUFFER_ALIGN,
        alignment: BUFFER_ALIGN,
        memoryTypeBits: 1,
    }
}

pub(crate) unsafe extern "system" fn get_buffer_memory_requirements(
    _h: VkDevice,
    b: VkBuffer,
    out: *mut VkMemoryRequirements,
) {
    // SAFETY: this driver's buffer; valid out pointer.
    unsafe { *out = buffer_requirements(handle::<Buffer>(b)) };
}

pub(crate) unsafe extern "system" fn get_buffer_memory_requirements2(
    _h: VkDevice,
    info: *const VkBufferMemoryRequirementsInfo2,
    out: *mut VkMemoryRequirements2,
) {
    // SAFETY: valid info naming this driver's buffer; valid out pointer.
    unsafe {
        (*out).memoryRequirements = buffer_requirements(handle::<Buffer>((*info).buffer));
        dedicated((*out).pNext);
    }
}

/// # Safety
/// This driver's buffer and memory.
unsafe fn bind_buffer(b: VkBuffer, mem: VkDeviceMemory, offset: u64) {
    // SAFETY: per the contract above.
    unsafe {
        let chunk = handle::<Chunk>(mem);
        let buf = handle::<Buffer>(b);
        buf.va = chunk.va + offset;
        buf.cpu = chunk.cpu.add(offset as usize);
    }
}

pub(crate) unsafe extern "system" fn bind_buffer_memory(
    _h: VkDevice,
    b: VkBuffer,
    mem: VkDeviceMemory,
    offset: VkDeviceSize,
) -> VkResult {
    // SAFETY: this driver's buffer and memory.
    unsafe { bind_buffer(b, mem, offset) };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn bind_buffer_memory2(
    _h: VkDevice,
    n: u32,
    infos: *const VkBindBufferMemoryInfo,
) -> VkResult {
    for i in 0..n as usize {
        // SAFETY: `infos` holds `n` binds of this driver's objects.
        unsafe {
            let info = &*infos.add(i);
            bind_buffer(info.buffer, info.memory, info.memoryOffset);
        }
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn get_buffer_device_address(
    _h: VkDevice,
    info: *const VkBufferDeviceAddressInfo,
) -> VkDeviceAddress {
    // SAFETY: valid info naming this driver's buffer.
    unsafe { handle::<Buffer>((*info).buffer).va }
}

pub(crate) unsafe extern "system" fn get_buffer_opaque_capture_address(
    _h: VkDevice,
    info: *const VkBufferDeviceAddressInfo,
) -> u64 {
    // SAFETY: valid info naming this driver's buffer.
    unsafe { handle::<Buffer>((*info).buffer).va }
}

/// An image in the two tilings in use: colour linear when asked and for 1d
/// images (as mesa lays them out), 64 KiB 2d otherwise; depth and stencil
/// 64 KiB 2d only (mesa: they cannot be linear), each a plane of its own,
/// the stencil plane on the first block boundary after the depth plane
/// (`gfx12_compute_surface`). A 3d image's slices are its layers.
pub(crate) unsafe extern "system" fn create_image(
    _h: VkDevice,
    info: *const VkImageCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkImage,
) -> VkResult {
    // SAFETY: valid info and out pointer.
    unsafe {
        match image(&*info) {
            Ok(img) => {
                *out = new_handle(img);
                VK_SUCCESS
            }
            Err(r) => r,
        }
    }
}

pub(crate) fn image(info: &VkImageCreateInfo) -> Result<Image, VkResult> {
    let dim = match info.imageType {
        VK_IMAGE_TYPE_1D => Dim::D1,
        VK_IMAGE_TYPE_2D => Dim::D2,
        _ => Dim::D3,
    };
    let Some(f) = format(info.format).filter(|f| image_format(info.format, f)) else {
        return Err(VK_ERROR_FORMAT_NOT_SUPPORTED);
    };
    // SAFETY: the create info's chain is valid.
    let Some(asked) = (unsafe { tiling_of(info.tiling, info.pNext) }) else {
        return Err(VK_ERROR_FORMAT_NOT_SUPPORTED);
    };
    // An image aliasing a swapchain's is laid out as they are: linear.
    // SAFETY: the create info's chain is valid.
    let aliased = unsafe { super::swapchain::aliased(info.pNext) };
    let linear = asked == VK_IMAGE_TILING_LINEAR || dim == Dim::D1 || aliased;
    if linear && f.block != (1, 1) {
        return Err(VK_ERROR_FORMAT_NOT_SUPPORTED);
    }
    let tiling = if linear {
        Tiling::Linear
    } else {
        Tiling::Swizzle64K2d
    };
    let VkExtent3D {
        width,
        height,
        depth,
    } = info.extent;
    let layers = if dim == Dim::D3 {
        depth
    } else {
        info.arrayLayers
    };
    let surface = |tiling, bpe| {
        layout(Surface {
            tiling,
            dim,
            bpe,
            samples: info.samples,
            width: width.div_ceil(f.block.0),
            height: height.div_ceil(f.block.1),
            layers,
            levels: info.mipLevels,
        })
    };
    let c = caps(info.format);
    let depth = c.and_then(|c| c.depth);
    let has_stencil = c.is_some_and(|c| c.stencil);
    let planes = if !f.depth_stencil {
        surface(tiling, f.bytes).map(|l| (l, None, l.bytes))
    } else if linear {
        None
    } else {
        // Depth, then stencil after it; a stencil-only image's one plane is
        // its stencil. The depth plane holds the depth format's bits alone.
        let depth_plane = depth.and_then(depth_bytes).and_then(|b| surface(tiling, b));
        let stencil_plane = has_stencil.then(|| surface(tiling, 1)).flatten();
        match (depth_plane, stencil_plane) {
            (Some(d), None) if !has_stencil => Some((d, None, d.bytes)),
            (Some(d), Some(s)) => {
                let at = d.bytes.next_multiple_of(s.align);
                Some((d, Some(at), at + s.bytes))
            }
            (None, Some(s)) if depth.is_none() => Some((s, Some(0), s.bytes)),
            _ => None,
        }
    };
    let Some((layout, stencil, bytes)) = planes else {
        return Err(VK_ERROR_FORMAT_NOT_SUPPORTED);
    };
    // SAFETY: the create info's chain is valid.
    unsafe { explicit_plane_fits(info, &layout)? };
    Ok(Image {
        vk_format: info.format,
        format: f,
        depth,
        stencil,
        width,
        height,
        layout,
        bytes,
        va: 0,
    })
}

/// An image whose one plane's layout the creator states (an import from
/// another process) must be laid out as it says: from the start of its
/// binding, with this driver's row pitch. Another layout is refused, not
/// adopted.
///
/// # Safety
/// `info`'s chain is valid.
unsafe fn explicit_plane_fits(info: &VkImageCreateInfo, layout: &Layout) -> Result<(), VkResult> {
    let ty = VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT;
    // SAFETY: per the contract above.
    let Some(e) = (unsafe { find_in_chain(info.pNext as *mut _, ty) }) else {
        return Ok(());
    };
    // SAFETY: a structure of the type found.
    let e = unsafe { &*e.cast::<VkImageDrmFormatModifierExplicitCreateInfoEXT>() };
    // SAFETY: `pPlaneLayouts` holds the count it states.
    let plane = (e.drmFormatModifierPlaneCount == 1).then(|| unsafe { &*e.pPlaneLayouts });
    let pitch = layout.levels[0].pitch as u64 * layout.surface.bpe as u64;
    match plane {
        Some(p) if p.offset == 0 && p.rowPitch == pitch => Ok(()),
        _ => Err(VK_ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT),
    }
}

/// Every image made with a drm modifier tiling is linear (`tiling_of`).
pub(crate) unsafe extern "system" fn get_image_drm_format_modifier_properties(
    _h: VkDevice,
    _i: VkImage,
    out: *mut VkImageDrmFormatModifierPropertiesEXT,
) -> VkResult {
    // SAFETY: valid out pointer.
    unsafe { (*out).drmFormatModifier = MOD_LINEAR };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_image(
    _h: VkDevice,
    i: VkImage,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's image.
    unsafe { drop_handle::<Image>(i) };
}

pub(crate) unsafe extern "system" fn get_image_memory_requirements(
    _h: VkDevice,
    i: VkImage,
    out: *mut VkMemoryRequirements,
) {
    // SAFETY: this driver's image; valid out pointer.
    unsafe {
        let img = handle::<Image>(i);
        *out = VkMemoryRequirements {
            size: img.bytes,
            alignment: img.layout.align,
            memoryTypeBits: 1,
        };
    }
}

pub(crate) unsafe extern "system" fn bind_image_memory(
    _h: VkDevice,
    i: VkImage,
    mem: VkDeviceMemory,
    offset: VkDeviceSize,
) -> VkResult {
    // SAFETY: this driver's image and memory.
    unsafe { handle::<Image>(i).va = handle::<Chunk>(mem).va + offset };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn get_image_memory_requirements2(
    h: VkDevice,
    info: *const VkImageMemoryRequirementsInfo2,
    out: *mut VkMemoryRequirements2,
) {
    // SAFETY: valid info naming this driver's image; valid out chain.
    unsafe {
        get_image_memory_requirements(h, (*info).image, &mut (*out).memoryRequirements);
        dedicated((*out).pNext);
    }
}

/// Answer a chained `VkMemoryDedicatedRequirements`: no resource needs
/// memory of its own.
///
/// # Safety
/// `next` is a valid output chain.
pub(crate) unsafe fn dedicated(next: *mut core::ffi::c_void) {
    // SAFETY: per the contract above.
    unsafe {
        if let Some(d) = find_in_chain(next, VK_STRUCTURE_TYPE_MEMORY_DEDICATED_REQUIREMENTS) {
            let d = &mut *d.cast::<VkMemoryDedicatedRequirements>();
            d.prefersDedicatedAllocation = 0;
            d.requiresDedicatedAllocation = 0;
        }
    }
}

pub(crate) unsafe extern "system" fn bind_image_memory2(
    h: VkDevice,
    n: u32,
    infos: *const VkBindImageMemoryInfo,
) -> VkResult {
    for i in 0..n as usize {
        // SAFETY: `infos` holds `n` binds of this driver's objects.
        unsafe {
            let info = &*infos.add(i);
            let ty = VK_STRUCTURE_TYPE_BIND_IMAGE_MEMORY_SWAPCHAIN_INFO_KHR;
            match find_in_chain(info.pNext as *mut _, ty) {
                Some(s) => {
                    let s = &*s.cast::<VkBindImageMemorySwapchainInfoKHR>();
                    handle::<Image>(info.image).va =
                        super::swapchain::image_va(s.swapchain, s.imageIndex);
                }
                None => {
                    bind_image_memory(h, info.image, info.memory, info.memoryOffset);
                }
            }
        }
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn get_image_sparse_memory_requirements(
    _h: VkDevice,
    _i: VkImage,
    count: *mut u32,
    _out: *mut VkSparseImageMemoryRequirements,
) {
    // SAFETY: valid count pointer.
    unsafe { *count = 0 };
}

pub(crate) unsafe extern "system" fn get_image_sparse_memory_requirements2(
    _h: VkDevice,
    _info: *const VkImageSparseMemoryRequirementsInfo2,
    count: *mut u32,
    _out: *mut VkSparseImageMemoryRequirements2,
) {
    // SAFETY: valid count pointer.
    unsafe { *count = 0 };
}

pub(crate) unsafe extern "system" fn get_device_buffer_memory_requirements(
    _h: VkDevice,
    info: *const VkDeviceBufferMemoryRequirements,
    out: *mut VkMemoryRequirements2,
) {
    // SAFETY: valid info and out chain.
    unsafe {
        let size = (*(*info).pCreateInfo).size;
        let b = Buffer {
            size,
            va: 0,
            cpu: core::ptr::null_mut(),
        };
        (*out).memoryRequirements = buffer_requirements(&b);
        dedicated((*out).pNext);
    }
}

pub(crate) unsafe extern "system" fn get_device_image_memory_requirements(
    _h: VkDevice,
    info: *const VkDeviceImageMemoryRequirements,
    out: *mut VkMemoryRequirements2,
) {
    // SAFETY: valid info and out chain.
    unsafe {
        let req = match image(&*(*info).pCreateInfo) {
            Ok(img) => VkMemoryRequirements {
                size: img.bytes,
                alignment: img.layout.align,
                memoryTypeBits: 1,
            },
            Err(_) => core::mem::zeroed(),
        };
        (*out).memoryRequirements = req;
        dedicated((*out).pNext);
    }
}

pub(crate) unsafe extern "system" fn get_device_image_sparse_memory_requirements(
    _h: VkDevice,
    _info: *const VkDeviceImageMemoryRequirements,
    count: *mut u32,
    _out: *mut VkSparseImageMemoryRequirements2,
) {
    // SAFETY: valid count pointer.
    unsafe { *count = 0 };
}

/// No queue family offers sparse binding, so no valid program calls this.
pub(crate) unsafe extern "system" fn queue_bind_sparse(
    _q: VkQueue,
    _n: u32,
    _info: *const VkBindSparseInfo,
    _fence: VkFence,
) -> VkResult {
    VK_ERROR_FEATURE_NOT_PRESENT
}

/// Where a level and layer of a plane lies, as radv answers it for gfx9 and
/// later: the plane's start (the stencil plane after depth) and the layer's
/// place, plus a linear level's own offset; rows of the level's pitch (a
/// tiled image's level 0 pitch); a layer's whole chain as the array and
/// depth pitch and as the size, times the level's slices for 3d. Vulkan
/// defines the answer for linear images only.
fn subresource_layout(img: &Image, s: &VkImageSubresource) -> VkSubresourceLayout {
    let (start, l) = img.plane(s.aspectMask);
    let level = &l.levels[s.mipLevel as usize];
    let linear = l.surface.tiling == Tiling::Linear;
    let offset = if linear { level.offset } else { 0 };
    let pitch = if linear {
        level.pitch
    } else {
        l.levels[0].pitch
    };
    let slices = if l.surface.dim == Dim::D3 {
        (l.surface.layers >> s.mipLevel).max(1)
    } else {
        1
    };
    VkSubresourceLayout {
        offset: start + s.arrayLayer as u64 * l.layer_bytes + offset,
        size: l.layer_bytes * slices as u64,
        rowPitch: pitch as u64 * l.surface.bpe as u64,
        arrayPitch: l.layer_bytes,
        depthPitch: l.layer_bytes,
    }
}

pub(crate) unsafe extern "system" fn get_image_subresource_layout(
    _h: VkDevice,
    i: VkImage,
    s: *const VkImageSubresource,
    out: *mut VkSubresourceLayout,
) {
    // SAFETY: this driver's image; valid subresource and out pointer.
    unsafe { *out = subresource_layout(handle::<Image>(i), &*s) };
}

pub(crate) unsafe extern "system" fn get_image_subresource_layout2(
    _h: VkDevice,
    i: VkImage,
    sub: *const VkImageSubresource2,
    out: *mut VkSubresourceLayout2,
) {
    // SAFETY: this driver's image; valid pointers.
    unsafe {
        (*out).subresourceLayout = subresource_layout(handle::<Image>(i), &(*sub).imageSubresource)
    };
}

pub(crate) unsafe extern "system" fn get_device_image_subresource_layout(
    _h: VkDevice,
    info: *const VkDeviceImageSubresourceInfo,
    out: *mut VkSubresourceLayout2,
) {
    // SAFETY: valid pointers.
    unsafe {
        let info = &*info;
        (*out).subresourceLayout = match image(&*info.pCreateInfo) {
            Ok(img) => subresource_layout(&img, &(*info.pSubresource).imageSubresource),
            Err(_) => core::mem::zeroed(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::{VK_FORMAT_R8_UNORM, VK_IMAGE_ASPECT_COLOR_BIT};

    /// A 9-level, 6-layer 256x256 linear r8 image (an addrlib case: levels
    /// from the smallest up, 130,816 bytes a layer): level 2 of layer 3
    /// starts 3 layers and its level offset in (16,128 for 64x64 rows of
    /// 128 bytes); a layer's chain is every pitch.
    #[test]
    fn linear_subresources_are_where_addrlib_puts_them() {
        let f = format(VK_FORMAT_R8_UNORM).unwrap();
        let img = Image {
            vk_format: VK_FORMAT_R8_UNORM,
            format: f,
            depth: None,
            stencil: None,
            width: 256,
            height: 256,
            layout: layout(Surface {
                tiling: Tiling::Linear,
                dim: Dim::D2,
                bpe: 1,
                samples: 1,
                width: 256,
                height: 256,
                layers: 6,
                levels: 9,
            })
            .unwrap(),
            bytes: 0,
            va: 0,
        };
        let s = VkImageSubresource {
            aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
            mipLevel: 2,
            arrayLayer: 3,
        };
        let l = subresource_layout(&img, &s);
        assert_eq!(
            (l.offset, l.rowPitch, l.arrayPitch, l.size),
            (3 * 130_816 + 16_128, 128, 130_816, 130_816)
        );
    }
}
