use core::ffi::c_void;

use stel_core::gc::v12_0_cb::{ColorEncoding, ColorTarget};
use stel_core::gc::v12_0_cb_defs::{Z_16, Z_32_FLOAT, Z_INVALID};
use stel_core::gc::v12_0_db::DepthTarget;
use stel_core::gc::v12_0_surface::{Dim, Layout, Surface, Tiling, layout};
use stel_core::vm::VA_WINDOW_BYTES;

use super::decode::{self, Parameters, VideoSession};
use super::device::Device;
use super::format::{Format, format};
use super::format_caps_defs::caps;
use super::handle::{
    dispatchable, drop_handle, enumerate_into, handle, handle_mut, new_handle, slice,
};
use super::instance::find_in_chain;
use super::memory::{Chunk, write_words};
use super::physical::{image_format, listed_planes, modifier, tiling_of, video_profile};
use super::video;
use super::vk_defs::{
    self, VK_BUFFER_USAGE_VIDEO_DECODE_SRC_BIT_KHR, VK_ERROR_FEATURE_NOT_PRESENT,
    VK_ERROR_FORMAT_NOT_SUPPORTED, VK_ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT,
    VK_ERROR_OUT_OF_DEVICE_MEMORY, VK_ERROR_VIDEO_STD_VERSION_NOT_SUPPORTED_KHR,
    VK_FORMAT_D16_UNORM, VK_FORMAT_D32_SFLOAT, VK_FORMAT_S8_UINT,
    VK_IMAGE_ASPECT_MEMORY_PLANE_1_BIT_EXT, VK_IMAGE_ASPECT_MEMORY_PLANE_2_BIT_EXT,
    VK_IMAGE_ASPECT_PLANE_1_BIT, VK_IMAGE_ASPECT_PLANE_2_BIT, VK_IMAGE_ASPECT_STENCIL_BIT,
    VK_IMAGE_TILING_LINEAR, VK_IMAGE_TYPE_1D, VK_IMAGE_TYPE_2D,
    VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR, VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR,
    VK_STRUCTURE_TYPE_BIND_IMAGE_MEMORY_SWAPCHAIN_INFO_KHR,
    VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_MEMORY_DEDICATED_REQUIREMENTS,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_SESSION_PARAMETERS_CREATE_INFO_KHR,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_ADD_INFO_KHR,
    VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_CREATE_INFO_KHR, VK_SUCCESS,
    VkAllocationCallbacks, VkBindBufferMemoryInfo, VkBindImageMemoryInfo,
    VkBindImageMemorySwapchainInfoKHR, VkBindSparseInfo, VkBindVideoSessionMemoryInfoKHR, VkBuffer,
    VkBufferCreateInfo, VkBufferDeviceAddressInfo, VkBufferMemoryRequirementsInfo2,
    VkBufferUsageFlags, VkDevice, VkDeviceAddress, VkDeviceBufferMemoryRequirements,
    VkDeviceImageMemoryRequirements, VkDeviceImageSubresourceInfo, VkDeviceMemory, VkDeviceSize,
    VkExtent3D, VkFence, VkFormat, VkImage, VkImageAspectFlags, VkImageCreateInfo,
    VkImageDrmFormatModifierExplicitCreateInfoEXT, VkImageDrmFormatModifierPropertiesEXT,
    VkImageMemoryRequirementsInfo2, VkImageSparseMemoryRequirementsInfo2, VkImageSubresource,
    VkImageSubresource2, VkMemoryDedicatedRequirements, VkMemoryRequirements,
    VkMemoryRequirements2, VkQueue, VkResult, VkSparseImageMemoryRequirements,
    VkSparseImageMemoryRequirements2, VkSubresourceLayout, VkSubresourceLayout2,
    VkVideoDecodeAV1SessionParametersCreateInfoKHR, VkVideoDecodeH264SessionParametersAddInfoKHR,
    VkVideoDecodeH264SessionParametersCreateInfoKHR, VkVideoSessionCreateInfoKHR,
    VkVideoSessionKHR, VkVideoSessionMemoryRequirementsKHR, VkVideoSessionParametersCreateInfoKHR,
    VkVideoSessionParametersKHR, VkVideoSessionParametersUpdateInfoKHR,
};

pub(crate) struct Buffer {
    pub size: u64,
    pub align: u64,
    pub video: bool,
    pub va: u64,
    pub cpu: *mut u8,
}

pub(crate) struct Image {
    pub vk_format: VkFormat,
    pub depth: Option<u32>,
    pub stencil: bool,
    pub video: bool,
    pub planes: Vec<Plane>,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub va: u64,
}

pub(crate) struct Plane {
    pub at: u64,
    pub layout: Layout,
    pub vk_format: VkFormat,
    pub format: Format,
    pub width: u32,
    pub height: u32,
}

impl Image {
    pub(crate) fn target(
        &self,
        format: ColorEncoding,
        level: u32,
        layers: (u32, u32),
    ) -> Option<ColorTarget> {
        let l = &self.planes[0].layout;
        if !self.plain() {
            return None;
        }
        Some(ColorTarget {
            format,
            dim: l.surface.dim,
            tiling: l.surface.tiling,
            pitch: l.custom_pitch(),
            width: self.width,
            height: self.height,
            samples: l.surface.samples,
            levels: l.surface.levels,
            layers: l.surface.layers,
            level,
            first_layer: layers.0,
            last_layer: layers.1,
            va: self.va + self.planes[0].at,
        })
    }

    #[cfg(test)]
    pub(crate) fn of_layout(
        vk_format: VkFormat,
        (width, height): (u32, u32),
        layout: Layout,
    ) -> Self {
        let format = format(vk_format).expect("a format of the table");
        Image {
            vk_format,
            depth: None,
            stencil: false,
            video: false,
            planes: vec![Plane {
                at: 0,
                layout,
                vk_format,
                format,
                width,
                height,
            }],
            width,
            height,
            bytes: layout.bytes,
            va: 0,
        }
    }

    pub(crate) fn plane(&self, aspect: VkImageAspectFlags) -> &Plane {
        let last = self.planes.len() - 1;
        let n = match aspect {
            VK_IMAGE_ASPECT_STENCIL_BIT => last,
            VK_IMAGE_ASPECT_PLANE_1_BIT | VK_IMAGE_ASPECT_MEMORY_PLANE_1_BIT_EXT => 1,
            VK_IMAGE_ASPECT_PLANE_2_BIT | VK_IMAGE_ASPECT_MEMORY_PLANE_2_BIT_EXT => 2,
            _ => 0,
        };
        &self.planes[n.min(last)]
    }

    pub(crate) fn align(&self) -> u64 {
        self.planes
            .iter()
            .map(|p| p.layout.align)
            .max()
            .unwrap_or(1)
    }

    /// A sample count the card rasterizes.
    fn plain(&self) -> bool {
        matches!(self.planes[0].layout.surface.samples, 1 | 2 | 4 | 8)
    }

    pub(crate) fn depth_target(
        &self,
        level: u32,
        layers: (u32, u32),
        read_only: (bool, bool),
    ) -> Option<DepthTarget> {
        let s = self.planes[0].layout.surface;
        if (self.depth.is_none() && !self.stencil) || !self.plain() || s.dim != Dim::D2 {
            return None;
        }
        Some(DepthTarget {
            format: self.depth.unwrap_or(Z_INVALID),
            stencil: self.stencil,
            width: self.width,
            height: self.height,
            samples: s.samples,
            levels: s.levels,
            level,
            first_layer: layers.0,
            last_layer: layers.1,
            va: self.va + self.planes[0].at,
            stencil_va: self.va + self.plane(VK_IMAGE_ASPECT_STENCIL_BIT).at,
            depth_read_only: read_only.0,
            stencil_read_only: read_only.1,
        })
    }
}

pub(crate) fn depth_plane(z: u32) -> Option<VkFormat> {
    match z {
        Z_16 => Some(VK_FORMAT_D16_UNORM),
        Z_32_FLOAT => Some(VK_FORMAT_D32_SFLOAT),
        _ => None,
    }
}

fn buffer_align(usage: VkBufferUsageFlags) -> u64 {
    if usage & VK_BUFFER_USAGE_VIDEO_DECODE_SRC_BIT_KHR != 0 {
        decode::BITSTREAM_OFFSET_ALIGN
    } else {
        4
    }
}

pub(crate) unsafe extern "system" fn create_buffer(
    _h: VkDevice,
    info: *const VkBufferCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkBuffer,
) -> VkResult {
    // SAFETY: valid info and out pointer.
    unsafe {
        if (*info).size > VA_WINDOW_BYTES {
            return VK_ERROR_OUT_OF_DEVICE_MEMORY;
        }
        *out = new_handle(Buffer {
            size: (*info).size,
            align: buffer_align((*info).usage),
            video: (*info).usage & VK_BUFFER_USAGE_VIDEO_DECODE_SRC_BIT_KHR != 0,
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

fn memory_type_bits(dev: &Device, video: bool) -> u32 {
    if video {
        1
    } else {
        dev.shared.memory_type_bits()
    }
}

fn buffer_requirements(dev: &Device, b: &Buffer) -> VkMemoryRequirements {
    VkMemoryRequirements {
        size: b.size.next_multiple_of(b.align),
        alignment: b.align,
        memoryTypeBits: memory_type_bits(dev, b.video),
    }
}

pub(crate) unsafe extern "system" fn get_buffer_memory_requirements(
    h: VkDevice,
    b: VkBuffer,
    out: *mut VkMemoryRequirements,
) {
    // SAFETY: this driver's device and buffer; valid out pointer.
    unsafe {
        let dev = dispatchable::<Device>(h);
        *out = buffer_requirements(dev, handle::<Buffer>(b));
    }
}

pub(crate) unsafe extern "system" fn get_buffer_memory_requirements2(
    h: VkDevice,
    info: *const VkBufferMemoryRequirementsInfo2,
    out: *mut VkMemoryRequirements2,
) {
    // SAFETY: valid info naming this driver's device and buffer; valid out pointer.
    unsafe {
        let dev = dispatchable::<Device>(h);
        (*out).memoryRequirements = buffer_requirements(dev, handle::<Buffer>((*info).buffer));
        dedicated((*out).pNext);
    }
}

/// # Safety
/// This driver's buffer and memory.
unsafe fn bind_buffer(b: VkBuffer, mem: VkDeviceMemory, offset: u64) {
    // SAFETY: per the contract above.
    unsafe {
        let chunk = handle::<Chunk>(mem);
        let buf = handle_mut::<Buffer>(b);
        buf.va = chunk.va + offset;
        buf.cpu = if chunk.cpu.is_null() {
            core::ptr::null_mut()
        } else {
            chunk.cpu.add(offset as usize)
        };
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

#[derive(Clone, Copy)]
pub(crate) struct PlaneFormat {
    pub vk_format: VkFormat,
    pub format: Format,
    pub divisors: [u32; 2],
}

/// A format's planes: each one's format, and what divides the image's
/// extent into its own.
pub(crate) fn planes_of(f: VkFormat) -> Option<Vec<PlaneFormat>> {
    if let Some(planes) = listed_planes(f) {
        let plane = |p: &vk_defs::Plane| {
            let pf = format(p.compatible)?;
            let built = image_format(p.compatible, &pf) && !pf.depth_stencil;
            let divisors = [p.width_divisor, p.height_divisor].map(u32::from);
            built.then_some(PlaneFormat {
                vk_format: p.compatible,
                format: pf,
                divisors,
            })
        };
        return planes.iter().map(plane).collect();
    }
    let whole = format(f).filter(|d| image_format(f, d))?;
    if !whole.depth_stencil {
        return Some(vec![PlaneFormat {
            vk_format: f,
            format: whole,
            divisors: [1, 1],
        }]);
    }
    let c = caps(f)?;
    let depth = match c.depth.map(depth_plane) {
        Some(None) => return None,
        depth => depth.flatten(),
    };
    let stencil = c.stencil.then_some(VK_FORMAT_S8_UINT);
    let planes = depth.into_iter().chain(stencil);
    planes
        .map(|p| {
            Some(PlaneFormat {
                vk_format: p,
                format: format(p)?,
                divisors: [1, 1],
            })
        })
        .collect()
}

pub(crate) fn image(info: &VkImageCreateInfo) -> Result<Image, VkResult> {
    let dim = match info.imageType {
        VK_IMAGE_TYPE_1D => Dim::D1,
        VK_IMAGE_TYPE_2D => Dim::D2,
        _ => Dim::D3,
    };
    let formats = planes_of(info.format).ok_or(VK_ERROR_FORMAT_NOT_SUPPORTED)?;
    let whole = format(info.format);
    let one = dim == Dim::D2 && info.mipLevels == 1 && info.arrayLayers == 1 && info.samples == 1;
    if whole.is_none() && !one {
        return Err(VK_ERROR_FORMAT_NOT_SUPPORTED);
    }
    // SAFETY: the create info's chain is valid.
    let asked = unsafe {
        tiling_of(
            info.format,
            info.tiling,
            info.pNext,
            info.imageType,
            info.usage,
        )
    };
    let Some(asked) = asked else {
        return Err(VK_ERROR_FORMAT_NOT_SUPPORTED);
    };
    // An image aliasing a swapchain's is laid out as they are: linear.
    // SAFETY: the create info's chain is valid.
    let aliased = unsafe { super::swapchain::aliased(info.pNext) };
    let linear = asked == VK_IMAGE_TILING_LINEAR || dim == Dim::D1 || aliased;
    if linear && whole.is_some_and(|f| f.block != (1, 1) || f.depth_stencil) {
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
    let surface = |pf: &Format, width: u32, height: u32| Surface {
        tiling,
        dim,
        bpe: pf.bytes,
        samples: info.samples,
        width: width.div_ceil(pf.block.0),
        height: height.div_ceil(pf.block.1),
        layers,
        levels: info.mipLevels,
    };
    let mut planes = Vec::with_capacity(formats.len());
    for PlaneFormat {
        vk_format,
        format: pf,
        divisors: [dx, dy],
    } in formats
    {
        let (width, height) = (width.div_ceil(dx), height.div_ceil(dy));
        planes.push(Plane {
            at: 0,
            layout: layout(surface(&pf, width, height)).ok_or(VK_ERROR_FORMAT_NOT_SUPPORTED)?,
            vk_format,
            format: pf,
            width,
            height,
        });
    }
    // The block reads a reference's chroma at its luma's pitch, so both
    // planes take the wider one.
    if info.usage & VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR != 0 {
        let pitches = planes.iter().map(|p| p.layout.row_bytes(0));
        let wide = pitches.max().unwrap_or(0);
        for p in &mut planes {
            let elements = wide / p.format.bytes * p.format.block.0;
            let widened = layout(surface(&p.format, elements, p.height));
            p.layout = widened.ok_or(VK_ERROR_FORMAT_NOT_SUPPORTED)?;
            if p.layout.row_bytes(0) != wide {
                return Err(VK_ERROR_FORMAT_NOT_SUPPORTED);
            }
        }
    }
    // SAFETY: the create info's chain is valid.
    let stated = unsafe { stated_planes(info) };
    if stated.is_some_and(|s| s.len() != planes.len()) {
        return Err(VK_ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT);
    }
    let mut bytes = 0;
    for (k, p) in planes.iter_mut().enumerate() {
        p.at = match stated {
            Some(s) => placed(&s[k], p, bytes, info.format)?,
            None => u64::next_multiple_of(bytes, p.layout.align),
        };
        bytes = p.at + p.layout.bytes;
    }
    let c = caps(info.format);
    let video = info.usage
        & (VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR | VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR)
        != 0;
    Ok(Image {
        vk_format: info.format,
        depth: c.and_then(|c| c.depth),
        stencil: c.is_some_and(|c| c.stencil),
        video,
        planes,
        width,
        height,
        bytes,
        va: 0,
    })
}

/// The layouts of its planes the creator states, for an image that
/// another process laid out and this one imports.
///
/// # Safety
/// `info`'s chain is valid.
unsafe fn stated_planes<'a>(info: &VkImageCreateInfo) -> Option<&'a [VkSubresourceLayout]> {
    let ty = VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT;
    // SAFETY: per the contract above; a structure of the type found, its
    // list as long as it says.
    unsafe {
        let e = find_in_chain(info.pNext as *mut _, ty)?;
        let e = &*e.cast::<VkImageDrmFormatModifierExplicitCreateInfoEXT>();
        Some(slice(e.pPlaneLayouts, e.drmFormatModifierPlaneCount))
    }
}

fn placed(
    s: &VkSubresourceLayout,
    p: &mut Plane,
    after: u64,
    vk_format: VkFormat,
) -> Result<u64, VkResult> {
    if let Some(updated) = p.layout.with_row_bytes(s.rowPitch)
        && s.offset.is_multiple_of(updated.align)
        && s.offset >= after
    {
        p.layout = updated;
        return Ok(s.offset);
    }
    eprintln!(
        "[stel-vk] explicit modifier layout refused: fmt={vk_format} {:?} {}x{} \
         stated=(offset={:#x}, rowPitch={}) want=(align={:#x}, after={:#x}, defaultPitch={})",
        p.layout.surface.tiling,
        p.width,
        p.height,
        s.offset,
        s.rowPitch,
        p.layout.align,
        after,
        p.layout.row_bytes(0),
    );
    Err(VK_ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT)
}

pub(crate) unsafe extern "system" fn get_image_drm_format_modifier_properties(
    _h: VkDevice,
    i: VkImage,
    out: *mut VkImageDrmFormatModifierPropertiesEXT,
) -> VkResult {
    // SAFETY: this driver's image; valid out pointer.
    unsafe {
        let tiling = handle::<Image>(i).planes[0].layout.surface.tiling;
        (*out).drmFormatModifier = modifier(tiling);
    }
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
    h: VkDevice,
    i: VkImage,
    out: *mut VkMemoryRequirements,
) {
    // SAFETY: this driver's device and image; valid out pointer.
    unsafe {
        let dev = dispatchable::<Device>(h);
        let img = handle::<Image>(i);
        *out = VkMemoryRequirements {
            size: img.bytes,
            alignment: img.align(),
            memoryTypeBits: memory_type_bits(dev, img.video),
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
    unsafe { handle_mut::<Image>(i).va = handle::<Chunk>(mem).va + offset };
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
                    handle_mut::<Image>(info.image).va =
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
    h: VkDevice,
    info: *const VkDeviceBufferMemoryRequirements,
    out: *mut VkMemoryRequirements2,
) {
    // SAFETY: valid device, info and out chain.
    unsafe {
        let dev = dispatchable::<Device>(h);
        let i = &*(*info).pCreateInfo;
        let b = Buffer {
            size: i.size,
            align: buffer_align(i.usage),
            video: i.usage & VK_BUFFER_USAGE_VIDEO_DECODE_SRC_BIT_KHR != 0,
            va: 0,
            cpu: core::ptr::null_mut(),
        };
        (*out).memoryRequirements = buffer_requirements(dev, &b);
        dedicated((*out).pNext);
    }
}

pub(crate) unsafe extern "system" fn get_device_image_memory_requirements(
    h: VkDevice,
    info: *const VkDeviceImageMemoryRequirements,
    out: *mut VkMemoryRequirements2,
) {
    // SAFETY: valid device, info and out chain.
    unsafe {
        let dev = dispatchable::<Device>(h);
        let req = match image(&*(*info).pCreateInfo) {
            Ok(img) => VkMemoryRequirements {
                size: img.bytes,
                alignment: img.align(),
                memoryTypeBits: memory_type_bits(dev, img.video),
            },
            Err(_) => crate::vk_defs::zeroed(),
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
    let plane = img.plane(s.aspectMask);
    let (start, l) = (plane.at, &plane.layout);
    let level = s.mipLevel as usize;
    let (offset, pitched) = match l.surface.tiling {
        Tiling::Linear => (l.levels[level].offset, level),
        Tiling::Swizzle64K2d => (0, 0),
    };
    let slices = if l.surface.dim == Dim::D3 {
        (l.surface.layers >> s.mipLevel).max(1)
    } else {
        1
    };
    VkSubresourceLayout {
        offset: start + s.arrayLayer as u64 * l.layer_bytes + offset,
        size: l.layer_bytes * slices as u64,
        rowPitch: l.row_bytes(pitched).into(),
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
            Err(_) => crate::vk_defs::zeroed(),
        };
    }
}

pub(crate) unsafe extern "system" fn create_video_session(
    _h: VkDevice,
    info: *const VkVideoSessionCreateInfoKHR,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkVideoSessionKHR,
) -> VkResult {
    // SAFETY: a valid create info with its profile and header; valid out
    // pointer.
    unsafe {
        let i = &*info;
        let codec = match video_profile(i.pVideoProfile) {
            Ok(codec) => codec,
            Err(r) => return r,
        };
        let reference = (i.maxDpbSlots > 0).then_some(i.referencePictureFormat);
        if !decode::takes_formats(i.pictureFormat, reference) {
            return VK_ERROR_FORMAT_NOT_SUPPORTED;
        }
        if !decode::takes_header(codec, &*i.pStdHeaderVersion) {
            return VK_ERROR_VIDEO_STD_VERSION_NOT_SUPPORTED_KHR;
        }
        let Some(scratch) = decode::reference_layout(i.maxCodedExtent) else {
            return VK_ERROR_OUT_OF_DEVICE_MEMORY;
        };
        let session = VideoSession::new(codec, i.maxCodedExtent, i.maxDpbSlots, scratch);
        *out = new_handle(session);
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_video_session(
    _h: VkDevice,
    s: VkVideoSessionKHR,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's session.
    unsafe { drop_handle::<VideoSession>(s) };
}

pub(crate) unsafe extern "system" fn get_video_session_memory_requirements(
    _h: VkDevice,
    s: VkVideoSessionKHR,
    count: *mut u32,
    out: *mut VkVideoSessionMemoryRequirementsKHR,
) -> VkResult {
    // SAFETY: this driver's session; valid count and out pointers.
    unsafe {
        let session = handle::<VideoSession>(s);
        enumerate_into(1, count, out, |_, to| {
            to.memoryBindIndex = 0;
            to.memoryRequirements = VkMemoryRequirements {
                size: session.bytes(),
                alignment: decode::MEMORY_ALIGN,
                memoryTypeBits: 1,
            };
        })
    }
}

pub(crate) unsafe extern "system" fn bind_video_session_memory(
    _h: VkDevice,
    s: VkVideoSessionKHR,
    n: u32,
    infos: *const VkBindVideoSessionMemoryInfoKHR,
) -> VkResult {
    // SAFETY: this driver's session; `infos` holds `n` binds of this
    // driver's memory.
    unsafe {
        let session = handle_mut::<VideoSession>(s);
        for info in slice(infos, n) {
            let chunk = handle::<Chunk>(info.memory);
            session.memory = Some(chunk.va + info.memoryOffset);
            // The block reads the codec's context first as the driver leaves it.
            let at = info.memoryOffset + u64::from(video::CODEC_CONTEXT_AT);
            let bytes = session.card.codec_context();
            let words: Vec<u32> = bytes
                .as_chunks()
                .0
                .iter()
                .map(|&w| u32::from_le_bytes(w))
                .collect();
            write_words(chunk.cpu.add(at as usize), &words);
        }
    }
    VK_SUCCESS
}

/// # Safety
/// `a` is valid, its sets holding their counts and their lists.
unsafe fn add_sets(p: &mut Parameters, a: &VkVideoDecodeH264SessionParametersAddInfoKHR) {
    // SAFETY: per the contract above.
    unsafe {
        for s in slice(a.pStdSPSs, a.stdSPSCount) {
            let matrix = s.flags.seq_scaling_matrix_present_flag();
            p.add_sps(s, matrix.then(|| &*s.pScalingLists));
        }
        for s in slice(a.pStdPPSs, a.stdPPSCount) {
            let matrix = s.flags.pic_scaling_matrix_present_flag();
            p.add_pps(s, matrix.then(|| &*s.pScalingLists));
        }
    }
}

pub(crate) unsafe extern "system" fn create_video_session_parameters(
    _h: VkDevice,
    info: *const VkVideoSessionParametersCreateInfoKHR,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkVideoSessionParametersKHR,
) -> VkResult {
    // SAFETY: a valid create info, with its chain; its template, if any,
    // this driver's; valid out pointer.
    unsafe {
        let i = &*info;
        let mut p = match i.videoSessionParametersTemplate {
            0 => Parameters::default(),
            t => handle::<Parameters>(t).clone(),
        };
        let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_CREATE_INFO_KHR;
        if let Some(c) = find_in_chain(i.pNext as *mut c_void, ty) {
            let c = &*c.cast::<VkVideoDecodeH264SessionParametersCreateInfoKHR>();
            if let Some(a) = c.pParametersAddInfo.as_ref() {
                add_sets(&mut p, a);
            }
        }
        let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_AV1_SESSION_PARAMETERS_CREATE_INFO_KHR;
        if let Some(c) = find_in_chain(i.pNext as *mut c_void, ty) {
            // A program may make parameters before it has read a sequence
            // header, to have them at hand (ffmpeg does).
            let c = &*c.cast::<VkVideoDecodeAV1SessionParametersCreateInfoKHR>();
            if let Some(header) = c.pStdSequenceHeader.as_ref()
                && let Some(color) = header.pColorConfig.as_ref()
            {
                p.set_av1(header, color);
            }
        }
        *out = new_handle(p);
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn update_video_session_parameters(
    _h: VkDevice,
    p: VkVideoSessionParametersKHR,
    info: *const VkVideoSessionParametersUpdateInfoKHR,
) -> VkResult {
    // SAFETY: this driver's parameters; a valid update info with its chain.
    unsafe {
        let ty = VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_ADD_INFO_KHR;
        if let Some(a) = find_in_chain((*info).pNext as *mut c_void, ty) {
            let a = &*a.cast::<VkVideoDecodeH264SessionParametersAddInfoKHR>();
            add_sets(handle_mut::<Parameters>(p), a);
        }
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_video_session_parameters(
    _h: VkDevice,
    p: VkVideoSessionParametersKHR,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's parameters.
    unsafe { drop_handle::<Parameters>(p) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::{
        VK_FORMAT_R8_UNORM, VK_FORMAT_R8G8_UNORM, VK_IMAGE_ASPECT_COLOR_BIT,
        VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT, VK_IMAGE_LAYOUT_UNDEFINED,
        VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT, VK_IMAGE_USAGE_SAMPLED_BIT, VK_SAMPLE_COUNT_1_BIT,
        VK_SHARING_MODE_EXCLUSIVE, VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
    };

    /// A 9-level, 6-layer 256x256 linear r8 image (an addrlib case: levels
    /// from the smallest up, 130,816 bytes a layer): level 2 of layer 3
    /// starts 3 layers and its level offset in (16,128 for 64x64 rows of
    /// 128 bytes); a layer's chain is every pitch.
    #[test]
    fn linear_subresources_are_where_addrlib_puts_them() {
        let img = Image::of_layout(
            VK_FORMAT_R8_UNORM,
            (256, 256),
            layout(Surface {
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
        );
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

    fn imported(
        format: VkFormat,
        width: u32,
        plane: VkSubresourceLayout,
    ) -> Result<Image, VkResult> {
        let explicit = VkImageDrmFormatModifierExplicitCreateInfoEXT {
            sType: VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT,
            pNext: core::ptr::null(),
            drmFormatModifier: modifier(Tiling::Linear),
            drmFormatModifierPlaneCount: 1,
            pPlaneLayouts: &plane,
        };
        image(&VkImageCreateInfo {
            sType: VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
            pNext: (&raw const explicit).cast(),
            flags: 0,
            imageType: VK_IMAGE_TYPE_2D,
            format,
            extent: VkExtent3D {
                width,
                height: 64,
                depth: 1,
            },
            mipLevels: 1,
            arrayLayers: 1,
            samples: VK_SAMPLE_COUNT_1_BIT,
            tiling: VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT,
            usage: VK_IMAGE_USAGE_SAMPLED_BIT,
            sharingMode: VK_SHARING_MODE_EXCLUSIVE,
            queueFamilyIndexCount: 0,
            pQueueFamilyIndices: core::ptr::null(),
            initialLayout: VK_IMAGE_LAYOUT_UNDEFINED,
        })
    }

    #[test]
    fn an_imported_plane_lies_where_its_creator_says() {
        let at = |offset, pitch| VkSubresourceLayout {
            offset,
            size: 0,
            rowPitch: pitch,
            arrayPitch: 0,
            depthPitch: 0,
        };
        let rg8 = imported(VK_FORMAT_R8G8_UNORM, 360, at(0x3_0000, 768)).unwrap();
        let s = VkImageSubresource {
            aspectMask: VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT,
            mipLevel: 0,
            arrayLayer: 0,
        };
        let l = subresource_layout(&rg8, &s);
        assert_eq!((l.offset, l.rowPitch), (0x3_0000, 768));
        assert_eq!(rg8.bytes, 0x3_0000 + rg8.planes[0].layout.bytes);
        let wide = imported(VK_FORMAT_R8G8_UNORM, 360, at(0x1_0000, 1024)).unwrap();
        let wl = subresource_layout(&wide, &s);
        assert_eq!((wl.offset, wl.rowPitch), (0x1_0000, 1024));
        assert_eq!(wide.planes[0].layout.custom_pitch(), Some(512));
        assert_eq!(wide.bytes, 0x1_0000 + 1024 * 64);
        let narrow_128 = imported(VK_FORMAT_R8G8_UNORM, 360, at(0x0, 896)).unwrap();
        assert_eq!(subresource_layout(&narrow_128, &s).rowPitch, 896);
        let small = imported(VK_FORMAT_R8G8_UNORM, 50, at(0x0, 128)).unwrap();
        assert_eq!(subresource_layout(&small, &s).rowPitch, 128);
        let wrong = Err(VK_ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT);
        let refused = |r: Result<Image, VkResult>| r.map(|i| i.bytes);
        assert_eq!(
            refused(imported(VK_FORMAT_R8G8_UNORM, 360, at(0x3_0000, 720))),
            wrong
        );
        assert_eq!(
            refused(imported(VK_FORMAT_R8G8_UNORM, 360, at(0x3_0000, 640))),
            wrong
        );
        assert_eq!(
            refused(imported(VK_FORMAT_R8G8_UNORM, 360, at(0x3_0080, 768))),
            wrong
        );
    }
}
