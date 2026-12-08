use core::ffi::c_void;
use std::os::fd::{FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

use super::device::{self, Device, Queue};
use super::handle::{
    dispatchable, drop_handle, enumerate, handle, handle_mut, new_handle, shared, slice,
};
use super::resource::{self, Image};
use super::surface::{self, FORMATS, Surface};
use super::sync::{self, Fence, Semaphore};
use super::vk_defs::{
    VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR, VK_ERROR_INITIALIZATION_FAILED, VK_ERROR_OUT_OF_DATE_KHR,
    VK_ERROR_SURFACE_LOST_KHR, VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT,
    VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT, VK_IMAGE_TILING_LINEAR,
    VK_IMAGE_TYPE_2D, VK_NOT_READY, VK_PRESENT_MODE_FIFO_KHR, VK_SAMPLE_COUNT_1_BIT,
    VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO, VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
    VK_STRUCTURE_TYPE_IMAGE_FORMAT_LIST_CREATE_INFO,
    VK_STRUCTURE_TYPE_IMAGE_SWAPCHAIN_CREATE_INFO_KHR, VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_MEMORY_GET_FD_INFO_KHR, VK_SUCCESS, VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR,
    VK_SWAPCHAIN_CREATE_MUTABLE_FORMAT_BIT_KHR, VK_TIMEOUT, VkAcquireNextImageInfoKHR,
    VkAllocationCallbacks, VkDevice, VkDeviceMemory, VkExportMemoryAllocateInfo, VkExtent2D,
    VkExtent3D, VkFence, VkImage, VkImageCreateInfo, VkImageFormatListCreateInfo,
    VkImageSubresource, VkImageSwapchainCreateInfoKHR, VkMemoryAllocateInfo, VkMemoryGetFdInfoKHR,
    VkMemoryRequirements, VkPresentInfoKHR, VkQueue, VkResult, VkSemaphore, VkSubresourceLayout,
    VkSurfaceFormatKHR, VkSwapchainCreateInfoKHR, VkSwapchainKHR,
};
use super::wayland::{Buffer, Frame, Plane};

pub(crate) struct Swapchain {
    dev: VkDevice,
    /// The surface outlives its swapchains (`vkDestroySurfaceKHR`).
    surface: *const Surface,
    fifo: bool,
    images: Vec<Presentable>,
    frame: Frame,
    /// Replaced by a swapchain made from it: nothing more is shown.
    retired: bool,
}

struct Presentable {
    image: VkImage,
    memory: VkDeviceMemory,
    buffer: Option<Buffer>,
    acquired: bool,
}

impl Swapchain {
    fn surface(&self) -> &Surface {
        // SAFETY: see the field.
        unsafe { &*self.surface }
    }
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        // Buffers and the frame callback end on the connection, which no
        // other thread may dispatch meanwhile.
        // SAFETY: see the field.
        let surface = unsafe { &*self.surface };
        let conn = surface.conn();
        self.frame = Frame::default();
        for p in self.images.drain(..) {
            drop(p.buffer);
            // SAFETY: the device's own image and memory; the application has
            // finished with them, as destroying a swapchain requires.
            unsafe {
                resource::destroy_image(self.dev, p.image, core::ptr::null());
                device::free_memory(self.dev, p.memory, core::ptr::null());
            }
        }
        drop(conn);
    }
}

fn refusal(
    info: &VkSwapchainCreateInfoKHR,
    offered: &[VkSurfaceFormatKHR],
) -> Option<&'static str> {
    let VkExtent2D { width, height } = info.imageExtent;
    let side = super::physical::max_extent();
    let asked = (info.imageFormat, info.imageColorSpace);
    if info.flags & !VK_SWAPCHAIN_CREATE_MUTABLE_FORMAT_BIT_KHR != 0 {
        Some("a swapchain flag is not offered")
    } else if !offered.iter().any(|f| (f.format, f.colorSpace) == asked) {
        Some("the format and colour space are not offered")
    } else if info.imageArrayLayers != 1
        || width == 0
        || height == 0
        || width > side
        || height > side
    {
        Some("the extent or layers are beyond the surface's")
    } else if info.imageUsage & !surface::usage() != 0 {
        Some("a usage is not offered")
    } else if info.preTransform != VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR {
        Some("only the identity transform is offered")
    } else if info.compositeAlpha.count_ones() != 1
        || info.compositeAlpha & !surface::COMPOSITE_ALPHA != 0
    {
        Some("the composite alpha is not offered")
    } else if !surface::PRESENT_MODES.contains(&info.presentMode) {
        Some("the present mode is not offered")
    } else {
        None
    }
}

/// One image of the swapchain, with its memory, shown to the compositor.
///
/// # Safety
/// `dev` is this driver's device and `info` a valid create info.
unsafe fn presentable(
    chain: &mut Swapchain,
    info: &VkSwapchainCreateInfoKHR,
    fourcc: u32,
) -> Result<(), VkResult> {
    let dev = chain.dev;
    // SAFETY: plain data; every field is set below or zero.
    let mut ci: VkImageCreateInfo = unsafe { core::mem::zeroed() };
    ci.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO;
    ci.imageType = VK_IMAGE_TYPE_2D;
    ci.format = info.imageFormat;
    ci.extent = VkExtent3D {
        width: info.imageExtent.width,
        height: info.imageExtent.height,
        depth: 1,
    };
    ci.mipLevels = 1;
    ci.arrayLayers = 1;
    ci.samples = VK_SAMPLE_COUNT_1_BIT;
    ci.tiling = VK_IMAGE_TILING_LINEAR;
    ci.usage = info.imageUsage;
    ci.sharingMode = info.imageSharingMode;
    // The images are linear, with no compression for a view in another
    // format to break, and the compositor reads the same bytes whatever
    // format the application drew them in.
    // SAFETY: the info's chain is valid; a structure of the type found.
    let list = unsafe {
        super::instance::find_in_chain(
            info.pNext as *mut c_void,
            VK_STRUCTURE_TYPE_IMAGE_FORMAT_LIST_CREATE_INFO,
        )
        .map(|s| VkImageFormatListCreateInfo {
            pNext: core::ptr::null(),
            ..*s.cast()
        })
    };
    if info.flags & VK_SWAPCHAIN_CREATE_MUTABLE_FORMAT_BIT_KHR != 0 {
        ci.flags = VK_IMAGE_CREATE_MUTABLE_FORMAT_BIT;
        if let Some(list) = &list {
            ci.pNext = (&raw const *list).cast();
        }
    }
    // SAFETY: the calls an application makes for an exported image, on
    // the device's own objects; each made is owned by `chain` at once.
    unsafe {
        let mut image = 0;
        let r = resource::create_image(dev, &ci, core::ptr::null(), &mut image);
        if r != VK_SUCCESS {
            return Err(r);
        }
        let p = chain.images.push_mut(Presentable {
            image,
            memory: 0,
            buffer: None,
            acquired: false,
        });
        let mut reqs: VkMemoryRequirements = core::mem::zeroed();
        resource::get_image_memory_requirements(dev, image, &mut reqs);
        let export = VkExportMemoryAllocateInfo {
            sType: VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO,
            pNext: core::ptr::null(),
            handleTypes: VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT,
        };
        let alloc = VkMemoryAllocateInfo {
            sType: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
            pNext: (&raw const export).cast(),
            allocationSize: reqs.size,
            memoryTypeIndex: 0,
        };
        let r = device::allocate_memory(dev, &alloc, core::ptr::null(), &mut p.memory);
        if r != VK_SUCCESS {
            return Err(r);
        }
        resource::bind_image_memory(dev, image, p.memory, 0);
        let get = VkMemoryGetFdInfoKHR {
            sType: VK_STRUCTURE_TYPE_MEMORY_GET_FD_INFO_KHR,
            pNext: core::ptr::null(),
            memory: p.memory,
            handleType: VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT,
        };
        let mut fd = -1;
        let r = device::get_memory_fd(dev, &get, &mut fd);
        if r != VK_SUCCESS {
            return Err(r);
        }
        let fd = OwnedFd::from_raw_fd(fd);
        let plane0 = VkImageSubresource {
            aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
            mipLevel: 0,
            arrayLayer: 0,
        };
        let mut l: VkSubresourceLayout = core::mem::zeroed();
        resource::get_image_subresource_layout(dev, image, &plane0, &mut l);
        let plane = Plane {
            width: ci.extent.width,
            height: ci.extent.height,
            stride: l.rowPitch as u32,
            offset: l.offset as u32,
            fourcc,
        };
        let mut conn = (*chain.surface).conn()?;
        match conn.buffer(fd, plane) {
            Ok(b) => p.buffer = Some(b),
            Err(why) => {
                eprintln!("[stel-vk] showing a swapchain image: {why}");
                return Err(VK_ERROR_INITIALIZATION_FAILED);
            }
        }
    }
    Ok(())
}

pub(crate) unsafe extern "system" fn create_swapchain(
    h: VkDevice,
    info: *const VkSwapchainCreateInfoKHR,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkSwapchainKHR,
) -> VkResult {
    // SAFETY: this driver's device; a valid info naming its surface and
    // old swapchain; a valid out pointer.
    unsafe {
        let info = &*info;
        let surface = handle::<Surface>(info.surface);
        let offered = match surface.conn() {
            Ok(conn) => surface::formats(&conn),
            Err(r) => return r,
        };
        if let Some(why) = refusal(info, &offered) {
            let asked = (info.imageFormat, info.imageColorSpace);
            let offered: Vec<_> = offered.iter().map(|f| (f.format, f.colorSpace)).collect();
            eprintln!(
                "[stel-vk] vkCreateSwapchainKHR: {why} (asked {asked:?}, offered {offered:?})"
            );
            return VK_ERROR_INITIALIZATION_FAILED;
        }
        let Some(shown) = FORMATS.iter().find(|s| s.format == info.imageFormat) else {
            return VK_ERROR_INITIALIZATION_FAILED;
        };
        let fourcc = if info.compositeAlpha == VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR {
            shown.opaque
        } else {
            shown.alpha
        };
        let mut chain = Swapchain {
            dev: h,
            surface,
            fifo: info.presentMode == VK_PRESENT_MODE_FIFO_KHR,
            images: Vec::new(),
            frame: Frame::default(),
            retired: false,
        };
        for _ in 0..info.minImageCount.max(surface::MIN_IMAGES) {
            if let Err(r) = presentable(&mut chain, info, fourcc) {
                return r;
            }
        }
        if info.oldSwapchain != 0 {
            handle_mut::<Swapchain>(info.oldSwapchain).retired = true;
        }
        *out = new_handle(chain);
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_swapchain(
    _h: VkDevice,
    s: VkSwapchainKHR,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's swapchain, its images out of use.
    unsafe { drop_handle::<Swapchain>(s) };
}

pub(crate) unsafe extern "system" fn get_swapchain_images(
    _h: VkDevice,
    s: VkSwapchainKHR,
    count: *mut u32,
    out: *mut VkImage,
) -> VkResult {
    // SAFETY: this driver's swapchain; the caller's two-call buffers.
    unsafe {
        let images: Vec<VkImage> = handle::<Swapchain>(s)
            .images
            .iter()
            .map(|p| p.image)
            .collect();
        enumerate(&images, count, out)
    }
}

/// The gpu address of a swapchain image, which an image bound to it
/// through `VkBindImageMemorySwapchainInfoKHR` takes.
///
/// # Safety
/// `s` is this driver's swapchain and `index` one of its images.
pub(crate) unsafe fn image_va(s: VkSwapchainKHR, index: u32) -> u64 {
    // SAFETY: per the contract above.
    unsafe { handle::<Image>(handle::<Swapchain>(s).images[index as usize].image).va }
}

fn free(chain: &Swapchain) -> Option<usize> {
    chain
        .images
        .iter()
        .position(|p| !p.acquired && !p.buffer.as_ref().is_some_and(Buffer::held))
}

fn acquire(chain: &mut Swapchain, timeout_ns: u64) -> Result<u32, VkResult> {
    if chain.retired {
        return Err(VK_ERROR_OUT_OF_DATE_KHR);
    }
    let deadline = Instant::now().checked_add(Duration::from_nanos(timeout_ns));
    loop {
        if let Some(i) = free(chain) {
            chain.images[i].acquired = true;
            return Ok(i as u32);
        }
        // Releases come as the compositor's events: run them.
        let left = deadline.map(|d| d.saturating_duration_since(Instant::now()));
        match chain.surface().conn()?.dispatch(left) {
            Ok(true) => {}
            Ok(false) if timeout_ns == 0 => return Err(VK_NOT_READY),
            Ok(false) => return Err(VK_TIMEOUT),
            Err(()) => return Err(VK_ERROR_SURFACE_LOST_KHR),
        }
    }
}

pub(crate) unsafe extern "system" fn acquire_next_image(
    h: VkDevice,
    s: VkSwapchainKHR,
    timeout_ns: u64,
    semaphore: VkSemaphore,
    fence: VkFence,
    index: *mut u32,
) -> VkResult {
    // SAFETY: this driver's objects; a valid out pointer.
    unsafe {
        let i = match acquire(handle_mut::<Swapchain>(s), timeout_ns) {
            Ok(i) => i,
            Err(r) => return r,
        };
        let dev = dispatchable::<Device>(h);
        if semaphore != 0 {
            shared::<Semaphore>(semaphore).signal(None);
        }
        if fence != 0 {
            shared::<Fence>(fence).set(Some(dev.graphics().done()));
        }
        *index = i;
        dev.signalled().err().unwrap_or(VK_SUCCESS)
    }
}

pub(crate) unsafe extern "system" fn acquire_next_image2(
    h: VkDevice,
    info: *const VkAcquireNextImageInfoKHR,
    index: *mut u32,
) -> VkResult {
    // SAFETY: a valid info; one device, so its mask names it.
    unsafe {
        let i = &*info;
        acquire_next_image(h, i.swapchain, i.timeout, i.semaphore, i.fence, index)
    }
}

fn present(chain: &mut Swapchain, index: u32) -> VkResult {
    let p = index as usize;
    chain.images[p].acquired = false;
    if chain.retired {
        return VK_ERROR_OUT_OF_DATE_KHR;
    }
    let mut conn = match chain.surface().conn() {
        Ok(c) => c,
        Err(r) => return r,
    };
    // FIFO shows each image for a refresh at least: the last one's must
    // have been drawn. A hidden surface may never be, and this waits as
    // long, as mesa does without wayland's fifo protocol.
    while chain.frame.pending() {
        if conn.dispatch(None).is_err() {
            return VK_ERROR_SURFACE_LOST_KHR;
        }
    }
    let Some(buffer) = chain.images[p].buffer.as_ref() else {
        return VK_ERROR_SURFACE_LOST_KHR;
    };
    conn.show(buffer, chain.fifo.then_some(&chain.frame));
    VK_SUCCESS
}

/// Every image presented is first finished: the compositor reads the
/// buffer as soon as it is shown, with no fence on it to wait for. So this
/// waits on the cpu until each semaphore the present waits on is signalled,
/// on whichever queue, and the queue has done everything the card was
/// given before the present. The host's sync file
/// for that point is not handed over instead, since the compositor would
/// need a protocol to take it: kwin offers only linux-drm-syncobj, whose
/// timelines are drm syncobjs this kernel has none of.
pub(crate) unsafe extern "system" fn queue_present(
    q: VkQueue,
    info: *const VkPresentInfoKHR,
) -> VkResult {
    // SAFETY: this driver's queue; a valid info naming its semaphores and
    // swapchains.
    unsafe {
        let (queue, info) = (dispatchable::<Queue>(q), &*info);
        let waits = slice(info.pWaitSemaphores, info.waitSemaphoreCount);
        match sync::wait_signalled(queue.device(), waits) {
            VK_SUCCESS => {}
            r => return r,
        }
        if let Err(r) = queue.wait_given() {
            return r;
        }
        let mut first = VK_SUCCESS;
        for i in 0..info.swapchainCount as usize {
            let chain = handle_mut::<Swapchain>(*info.pSwapchains.add(i));
            let r = present(chain, *info.pImageIndices.add(i));
            if !info.pResults.is_null() {
                *info.pResults.add(i) = r;
            }
            if first == VK_SUCCESS {
                first = r;
            }
        }
        first
    }
}

/// Whether an image is made to alias a swapchain's images, as its create
/// info says.
///
/// # Safety
/// `next` is a valid create info chain.
pub(crate) unsafe fn aliased(next: *const c_void) -> bool {
    let ty = VK_STRUCTURE_TYPE_IMAGE_SWAPCHAIN_CREATE_INFO_KHR;
    // SAFETY: per the contract above; a structure of the type found.
    unsafe {
        super::instance::find_in_chain(next as *mut c_void, ty)
            .is_some_and(|s| (*s.cast::<VkImageSwapchainCreateInfoKHR>()).swapchain != 0)
    }
}
