use core::ffi::{CStr, c_char, c_void};
use core::ptr::{null, null_mut};
use std::ffi::CString;

use stel_vk_defs::{
    ComponentName, PFN_vkAllocateCommandBuffers, PFN_vkAllocateMemory, PFN_vkBeginCommandBuffer,
    PFN_vkBindBufferMemory, PFN_vkBindImageMemory, PFN_vkCmdBlitImage, PFN_vkCmdClearColorImage,
    PFN_vkCmdClearDepthStencilImage, PFN_vkCmdCopyBuffer, PFN_vkCmdCopyBufferToImage,
    PFN_vkCmdCopyImage, PFN_vkCmdCopyImageToBuffer, PFN_vkCmdFillBuffer, PFN_vkCmdPipelineBarrier,
    PFN_vkCmdUpdateBuffer, PFN_vkCreateBuffer, PFN_vkCreateCommandPool, PFN_vkCreateDevice,
    PFN_vkCreateFence, PFN_vkCreateImage, PFN_vkCreateInstance, PFN_vkCreateSemaphore,
    PFN_vkDestroyBuffer, PFN_vkDestroyCommandPool, PFN_vkDestroyDevice, PFN_vkDestroyFence,
    PFN_vkDestroyImage, PFN_vkDestroyInstance, PFN_vkDestroySemaphore, PFN_vkDeviceWaitIdle,
    PFN_vkEndCommandBuffer, PFN_vkEnumerateDeviceExtensionProperties,
    PFN_vkEnumeratePhysicalDevices, PFN_vkFreeCommandBuffers, PFN_vkFreeMemory,
    PFN_vkGetBufferMemoryRequirements, PFN_vkGetDeviceProcAddr, PFN_vkGetDeviceQueue,
    PFN_vkGetFenceStatus, PFN_vkGetImageDrmFormatModifierPropertiesEXT,
    PFN_vkGetImageMemoryRequirements, PFN_vkGetImageSubresourceLayout, PFN_vkGetInstanceProcAddr,
    PFN_vkGetPhysicalDeviceFeatures2, PFN_vkGetPhysicalDeviceFormatProperties,
    PFN_vkGetPhysicalDeviceFormatProperties2, PFN_vkGetPhysicalDeviceImageFormatProperties,
    PFN_vkGetPhysicalDeviceMemoryProperties, PFN_vkGetPhysicalDeviceProperties,
    PFN_vkGetPhysicalDeviceQueueFamilyProperties, PFN_vkGetSemaphoreCounterValue, PFN_vkMapMemory,
    PFN_vkQueueSubmit, PFN_vkResetCommandBuffer, PFN_vkResetFences, PFN_vkSignalSemaphore,
    PFN_vkWaitForFences, PFN_vkWaitSemaphores, VK_ACCESS_HOST_READ_BIT, VK_ACCESS_MEMORY_READ_BIT,
    VK_ACCESS_MEMORY_WRITE_BIT, VK_BUFFER_USAGE_TRANSFER_DST_BIT, VK_BUFFER_USAGE_TRANSFER_SRC_BIT,
    VK_COMMAND_BUFFER_LEVEL_PRIMARY, VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
    VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, VK_ERROR_FORMAT_NOT_SUPPORTED,
    VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME, VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME,
    VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT, VK_FILTER_NEAREST,
    VK_FORMAT_FEATURE_TRANSFER_DST_BIT, VK_FORMAT_FEATURE_TRANSFER_SRC_BIT,
    VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT,
    VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT,
    VK_IMAGE_TILING_LINEAR, VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_2D,
    VK_IMAGE_USAGE_TRANSFER_DST_BIT, VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
    VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME, VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME,
    VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME, VK_KHR_VIDEO_DECODE_H264_EXTENSION_NAME,
    VK_KHR_VIDEO_DECODE_QUEUE_EXTENSION_NAME, VK_KHR_VIDEO_QUEUE_EXTENSION_NAME,
    VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
    VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_HOST_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
    VK_QUEUE_COMPUTE_BIT, VK_QUEUE_FAMILY_IGNORED, VK_QUEUE_GRAPHICS_BIT, VK_QUEUE_TRANSFER_BIT,
    VK_QUEUE_VIDEO_DECODE_BIT_KHR, VK_SAMPLE_COUNT_1_BIT, VK_SEMAPHORE_TYPE_TIMELINE,
    VK_SEMAPHORE_WAIT_ANY_BIT, VK_SHARING_MODE_EXCLUSIVE, VK_STRUCTURE_TYPE_APPLICATION_INFO,
    VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
    VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
    VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_EXT,
    VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_IMAGE_CREATE_INFO, VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
    VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_2, VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
    VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_LIST_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_PROPERTIES_EXT,
    VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
    VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, VK_STRUCTURE_TYPE_MEMORY_BARRIER,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DYNAMIC_RENDERING_FEATURES,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES,
    VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO,
    VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO, VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO,
    VK_STRUCTURE_TYPE_SUBMIT_INFO, VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO, VK_SUCCESS,
    VK_TIMEOUT, VkApplicationInfo, VkBuffer, VkBufferCopy, VkBufferCreateInfo, VkBufferImageCopy,
    VkBufferUsageFlags, VkClearColorValue, VkClearDepthStencilValue, VkCommandBuffer,
    VkCommandBufferAllocateInfo, VkCommandBufferBeginInfo, VkCommandPool, VkCommandPoolCreateInfo,
    VkDevice, VkDeviceCreateInfo, VkDeviceMemory, VkDeviceQueueCreateInfo,
    VkDrmFormatModifierPropertiesEXT, VkDrmFormatModifierPropertiesListEXT,
    VkExportMemoryAllocateInfo, VkExtensionProperties, VkExtent3D, VkExternalMemoryImageCreateInfo,
    VkFence, VkFenceCreateInfo, VkFormat, VkFormatFeatureFlags, VkFormatProperties,
    VkFormatProperties2, VkImage, VkImageAspectFlags, VkImageBlit, VkImageCopy, VkImageCreateInfo,
    VkImageDrmFormatModifierExplicitCreateInfoEXT, VkImageDrmFormatModifierListCreateInfoEXT,
    VkImageDrmFormatModifierPropertiesEXT, VkImageFormatProperties, VkImageMemoryBarrier,
    VkImageSubresource, VkImageSubresourceRange, VkImageTiling, VkImageType, VkImageUsageFlags,
    VkImageView, VkInstance, VkInstanceCreateInfo, VkMemoryAllocateInfo, VkMemoryBarrier,
    VkMemoryRequirements, VkPhysicalDevice, VkPhysicalDeviceDynamicRenderingFeatures,
    VkPhysicalDeviceFeatures2, VkPhysicalDeviceMemoryProperties, VkPhysicalDeviceProperties,
    VkPhysicalDeviceTimelineSemaphoreFeatures, VkPipeline, VkQueue, VkQueueFamilyProperties,
    VkResult, VkSemaphore, VkSemaphoreCreateInfo, VkSemaphoreSignalInfo, VkSemaphoreTypeCreateInfo,
    VkSemaphoreWaitInfo, VkSubmitInfo, VkSubresourceLayout, VkTimelineSemaphoreSubmitInfo,
    format_desc,
};

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}
const RTLD_NOW: i32 = 2;

type Negotiate = unsafe extern "system" fn(*mut u32) -> VkResult;

const LOADER_INTERFACE: u32 = 5;
const API_1_2: u32 = (1 << 22) | (2 << 12);
const API_1_4: u32 = (1 << 22) | (4 << 12);
const WAIT_NS: u64 = 20_000_000_000;

/// # Safety
/// `F` is the function pointer type Vulkan gives the command `name`.
unsafe fn entry<F: Copy>(found: *const c_void, name: &CStr) -> Result<F, String> {
    if found.is_null() {
        return Err(format!("the driver has no {}", name.to_string_lossy()));
    }
    assert_eq!(size_of::<F>(), size_of::<*const c_void>());
    // SAFETY: `F` is a function pointer type, the size of the pointer, by the caller.
    Ok(unsafe { (&raw const found).cast::<F>().read() })
}

fn ok(r: VkResult, what: &str) -> Result<(), String> {
    if r == VK_SUCCESS {
        Ok(())
    } else {
        Err(format!("{what}: VkResult {r}"))
    }
}

struct Commands {
    destroy_device: PFN_vkDestroyDevice,
    wait_idle: PFN_vkDeviceWaitIdle,
    create_buffer: PFN_vkCreateBuffer,
    destroy_buffer: PFN_vkDestroyBuffer,
    requirements: PFN_vkGetBufferMemoryRequirements,
    allocate: PFN_vkAllocateMemory,
    free: PFN_vkFreeMemory,
    bind: PFN_vkBindBufferMemory,
    map: PFN_vkMapMemory,
    get_queue: PFN_vkGetDeviceQueue,
    create_pool: PFN_vkCreateCommandPool,
    destroy_pool: PFN_vkDestroyCommandPool,
    allocate_commands: PFN_vkAllocateCommandBuffers,
    free_commands: PFN_vkFreeCommandBuffers,
    create_fence: PFN_vkCreateFence,
    destroy_fence: PFN_vkDestroyFence,
    reset_fences: PFN_vkResetFences,
    fence_status: PFN_vkGetFenceStatus,
    wait: PFN_vkWaitForFences,
    create_semaphore: PFN_vkCreateSemaphore,
    destroy_semaphore: PFN_vkDestroySemaphore,
    begin: PFN_vkBeginCommandBuffer,
    end: PFN_vkEndCommandBuffer,
    reset: PFN_vkResetCommandBuffer,
    submit: PFN_vkQueueSubmit,
    copy_buffer: PFN_vkCmdCopyBuffer,
    fill_buffer: PFN_vkCmdFillBuffer,
    update_buffer: PFN_vkCmdUpdateBuffer,
    barrier: PFN_vkCmdPipelineBarrier,
    create_image: PFN_vkCreateImage,
    destroy_image: PFN_vkDestroyImage,
    image_requirements: PFN_vkGetImageMemoryRequirements,
    bind_image: PFN_vkBindImageMemory,
    subresource_layout: PFN_vkGetImageSubresourceLayout,
    to_image: PFN_vkCmdCopyBufferToImage,
    to_buffer: PFN_vkCmdCopyImageToBuffer,
    copy_image: PFN_vkCmdCopyImage,
    blit_image: PFN_vkCmdBlitImage,
    clear_colour: PFN_vkCmdClearColorImage,
    clear_depth: PFN_vkCmdClearDepthStencilImage,
}

#[derive(Clone, Copy)]
pub(crate) struct Buffer {
    handle: VkBuffer,
    memory: VkDeviceMemory,
    at: *mut u8,
    pub(crate) bytes: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct Image {
    handle: VkImage,
    memory: VkDeviceMemory,
    at: *mut u8,
    bytes: usize,
    pub(crate) desc: ImageDesc,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ImageDesc {
    pub(crate) format: VkFormat,
    pub(crate) kind: VkImageType,
    pub(crate) tiling: VkImageTiling,
    pub(crate) extent: [u32; 3],
    pub(crate) levels: u32,
    pub(crate) layers: u32,
}

/// The aspects an image of `format` has: its depth and stencil, or its
/// colour when it has neither.
fn aspects(format: VkFormat) -> VkImageAspectFlags {
    let components = format_desc(format).map_or(&[][..], |d| d.components);
    let has = |name| components.iter().any(|c| c.name == name);
    let depth = has(ComponentName::D) as u32 * VK_IMAGE_ASPECT_DEPTH_BIT;
    let stencil = has(ComponentName::S) as u32 * VK_IMAGE_ASPECT_STENCIL_BIT;
    match depth | stencil {
        0 => VK_IMAGE_ASPECT_COLOR_BIT,
        both => both,
    }
}

pub(crate) struct Limits {
    pub(crate) extent: [u32; 3],
    pub(crate) levels: u32,
    pub(crate) layers: u32,
}

const IMAGE_USAGE: u32 = VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT;

#[derive(Clone, Copy)]
struct Timelines {
    wait: PFN_vkWaitSemaphores,
    signal: PFN_vkSignalSemaphore,
    value: PFN_vkGetSemaphoreCounterValue,
}

const SHARING: [&CStr; 4] = [
    VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME,
    VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME,
    VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME,
    VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME,
];

const VIDEO: [&CStr; 3] = [
    VK_KHR_VIDEO_QUEUE_EXTENSION_NAME,
    VK_KHR_VIDEO_DECODE_QUEUE_EXTENSION_NAME,
    VK_KHR_VIDEO_DECODE_H264_EXTENSION_NAME,
];

#[derive(Clone, Copy)]
struct Sharing {
    format_properties: PFN_vkGetPhysicalDeviceFormatProperties2,
    modifier: PFN_vkGetImageDrmFormatModifierPropertiesEXT,
}

enum Memory {
    Own(*const c_void),
    Alias(VkDeviceMemory),
}

pub(crate) enum Shared<'a> {
    Listed(&'a [u64]),
    Stated(u64, &'a [VkSubresourceLayout]),
}

pub(crate) struct Batch<'a> {
    pub(crate) waits: &'a [(VkSemaphore, u64)],
    pub(crate) commands: Option<VkCommandBuffer>,
    pub(crate) signals: &'a [(VkSemaphore, u64)],
}

struct DeviceFeatures {
    timelines: bool,
    sharing: bool,
    dynamic: bool,
    decodes: Option<u32>,
}

struct PhysicalPick {
    phys: VkPhysicalDevice,
    family: u32,
    decodes: Option<u32>,
    host_memory: u32,
}

struct CreatedDevice {
    device: VkDevice,
    get_device: PFN_vkGetDeviceProcAddr,
    features: DeviceFeatures,
}

pub(crate) struct Gpu {
    destroy_instance: PFN_vkDestroyInstance,
    format_properties: PFN_vkGetPhysicalDeviceFormatProperties,
    image_format_properties: PFN_vkGetPhysicalDeviceImageFormatProperties,
    phys: VkPhysicalDevice,
    instance: VkInstance,
    device: VkDevice,
    queue: VkQueue,
    pool: VkCommandPool,
    cmd: VkCommandBuffer,
    fence: VkFence,
    host_memory: u32,
    d: Commands,
    timelines: Option<Timelines>,
    sharing: Option<Sharing>,
    decoding: Option<video::Decoding>,
    gfx: Option<gfx::Graphics>,
    buffers: Vec<Buffer>,
    images: Vec<(Image, bool)>,
    views: Vec<VkImageView>,
    pipelines: Vec<VkPipeline>,
    semaphores: Vec<VkSemaphore>,
    fences: Vec<VkFence>,
    recorded: Vec<VkCommandBuffer>,
}

impl Gpu {
    pub(crate) fn open(library: &str) -> Result<Gpu, String> {
        let path = CString::new(library).map_err(|_| format!("bad library path {library}"))?;
        // SAFETY: dlopen and dlsym with valid strings; dlerror after a failure.
        let (gipa, negotiate) = unsafe {
            let lib = dlopen(path.as_ptr(), RTLD_NOW);
            if lib.is_null() {
                return Err(format!("dlopen {library}: {:?}", CStr::from_ptr(dlerror())));
            }
            let name = c"vk_icdNegotiateLoaderICDInterfaceVersion";
            let negotiate: Negotiate = entry(dlsym(lib, name.as_ptr()), name)?;
            let name = c"vk_icdGetInstanceProcAddr";
            let gipa: PFN_vkGetInstanceProcAddr = entry(dlsym(lib, name.as_ptr()), name)?;
            (gipa, negotiate)
        };
        let mut version = LOADER_INTERFACE;
        // SAFETY: the driver writes the version it agrees to.
        let r = unsafe { negotiate(&mut version) };
        ok(r, "negotiating the loader interface")?;
        // SAFETY: every call below follows the Vulkan API with valid arguments.
        unsafe { Self::make(gipa) }
    }

    /// # Safety
    /// `gipa` is a driver's `vk_icdGetInstanceProcAddr`.
    unsafe fn make(gipa: PFN_vkGetInstanceProcAddr) -> Result<Gpu, String> {
        // SAFETY: the instance commands are looked up as the API names them.
        unsafe {
            let global = |name: &CStr| gipa(null_mut(), name.as_ptr());
            let create_instance: PFN_vkCreateInstance =
                entry(global(c"vkCreateInstance"), c"vkCreateInstance")?;
            let app = VkApplicationInfo {
                sType: VK_STRUCTURE_TYPE_APPLICATION_INFO,
                pNext: null(),
                pApplicationName: c"stel-conform".as_ptr(),
                applicationVersion: 0,
                pEngineName: null(),
                engineVersion: 0,
                apiVersion: API_1_4,
            };
            let info = VkInstanceCreateInfo {
                sType: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                pApplicationInfo: &app,
                enabledLayerCount: 0,
                ppEnabledLayerNames: null(),
                enabledExtensionCount: 0,
                ppEnabledExtensionNames: null(),
            };
            let mut instance = null_mut();
            ok(
                create_instance(&info, null(), &mut instance),
                "vkCreateInstance",
            )?;
            let of = |name: &CStr| gipa(instance, name.as_ptr());
            let destroy_instance: PFN_vkDestroyInstance =
                entry(of(c"vkDestroyInstance"), c"vkDestroyInstance")?;
            let made = Self::on(instance, &of).inspect_err(|_| destroy_instance(instance, null()));
            let PhysicalPick {
                phys,
                family,
                decodes,
                host_memory,
            } = made?;
            let made = Self::device(phys, family, decodes, &of);
            let CreatedDevice {
                device,
                get_device,
                features: feat,
            } = made.inspect_err(|_| destroy_instance(instance, null()))?;
            let timelines = if feat.timelines {
                let of = |name: &CStr| get_device(device, name.as_ptr());
                Some(Timelines {
                    wait: entry(of(c"vkWaitSemaphores"), c"vkWaitSemaphores")?,
                    signal: entry(of(c"vkSignalSemaphore"), c"vkSignalSemaphore")?,
                    value: entry(
                        of(c"vkGetSemaphoreCounterValue"),
                        c"vkGetSemaphoreCounterValue",
                    )?,
                })
            } else {
                None
            };
            let sharing = if feat.sharing {
                let of_device = |name: &CStr| get_device(device, name.as_ptr());
                Some(Sharing {
                    format_properties: entry(
                        of(c"vkGetPhysicalDeviceFormatProperties2"),
                        c"vkGetPhysicalDeviceFormatProperties2",
                    )?,
                    modifier: entry(
                        of_device(c"vkGetImageDrmFormatModifierPropertiesEXT"),
                        c"vkGetImageDrmFormatModifierPropertiesEXT",
                    )?,
                })
            } else {
                None
            };
            let gfx = if feat.dynamic {
                Some(gfx::Graphics::of(device, get_device)?)
            } else {
                None
            };
            let mut gpu = Gpu {
                destroy_instance,
                format_properties: entry(
                    of(c"vkGetPhysicalDeviceFormatProperties"),
                    c"vkGetPhysicalDeviceFormatProperties",
                )?,
                image_format_properties: entry(
                    of(c"vkGetPhysicalDeviceImageFormatProperties"),
                    c"vkGetPhysicalDeviceImageFormatProperties",
                )?,
                phys,
                instance,
                device,
                queue: null_mut(),
                pool: 0,
                cmd: null_mut(),
                fence: 0,
                host_memory,
                d: Commands::of(device, get_device)?,
                timelines,
                sharing,
                decoding: None,
                gfx,
                buffers: Vec::new(),
                images: Vec::new(),
                views: Vec::new(),
                pipelines: Vec::new(),
                semaphores: Vec::new(),
                fences: Vec::new(),
                recorded: Vec::new(),
            };
            gpu.queue_and_commands(family)?;
            if let Some(family) = feat.decodes {
                gpu.decoding = Some(video::Decoding::of(&gpu, family, &of, get_device)?);
            }
            Ok(gpu)
        }
    }

    /// # Safety
    /// `of` looks up the commands of the live `instance`.
    unsafe fn on(
        instance: VkInstance,
        of: &dyn Fn(&CStr) -> *const c_void,
    ) -> Result<PhysicalPick, String> {
        // SAFETY: the calls follow the API, counts before arrays.
        unsafe {
            let enumerate: PFN_vkEnumeratePhysicalDevices = entry(
                of(c"vkEnumeratePhysicalDevices"),
                c"vkEnumeratePhysicalDevices",
            )?;
            let mut n = 1u32;
            let mut phys = null_mut();
            let r = enumerate(instance, &mut n, &mut phys);
            if (r != VK_SUCCESS && r != stel_vk_defs::VK_INCOMPLETE) || n == 0 {
                return Err(format!("no physical device (VkResult {r})"));
            }
            let families: PFN_vkGetPhysicalDeviceQueueFamilyProperties = entry(
                of(c"vkGetPhysicalDeviceQueueFamilyProperties"),
                c"vkGetPhysicalDeviceQueueFamilyProperties",
            )?;
            let mut count = 0u32;
            families(phys, &mut count, null_mut());
            let mut props: Vec<VkQueueFamilyProperties> =
                vec![stel_vk_defs::zeroed(); count as usize];
            families(phys, &mut count, props.as_mut_ptr());
            // A graphics or compute queue transfers, whether it says so or not.
            let any = VK_QUEUE_GRAPHICS_BIT | VK_QUEUE_COMPUTE_BIT | VK_QUEUE_TRANSFER_BIT;
            let family = props
                .iter()
                .position(|p| p.queueFlags & VK_QUEUE_GRAPHICS_BIT != 0)
                .or_else(|| props.iter().position(|p| p.queueFlags & any != 0))
                .ok_or("no queue family transfers")?;
            let decodes =
                |p: &VkQueueFamilyProperties| p.queueFlags & VK_QUEUE_VIDEO_DECODE_BIT_KHR != 0;
            let decodes = props.iter().position(decodes).map(|f| f as u32);
            let memory: PFN_vkGetPhysicalDeviceMemoryProperties = entry(
                of(c"vkGetPhysicalDeviceMemoryProperties"),
                c"vkGetPhysicalDeviceMemoryProperties",
            )?;
            let mut m: VkPhysicalDeviceMemoryProperties = stel_vk_defs::zeroed();
            memory(phys, &mut m);
            let want = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
            let types = &m.memoryTypes[..m.memoryTypeCount as usize];
            let host = types.iter().position(|t| t.propertyFlags & want == want);
            let host = host.ok_or("no memory type is host-visible and coherent")?;
            Ok(PhysicalPick {
                phys,
                family: family as u32,
                decodes,
                host_memory: host as u32,
            })
        }
    }

    /// # Safety
    /// `of` looks up the commands of the instance `phys` belongs to.
    unsafe fn offers(
        phys: VkPhysicalDevice,
        of: &dyn Fn(&CStr) -> *const c_void,
        names: &[&CStr],
    ) -> bool {
        // SAFETY: a two-call enumeration of the live physical device.
        unsafe {
            let name = c"vkEnumerateDeviceExtensionProperties";
            let Ok(list) = entry::<PFN_vkEnumerateDeviceExtensionProperties>(of(name), name) else {
                return false;
            };
            let mut n = 0u32;
            list(phys, null(), &mut n, null_mut());
            let mut all: Vec<VkExtensionProperties> = vec![stel_vk_defs::zeroed(); n as usize];
            list(phys, null(), &mut n, all.as_mut_ptr());
            let named = |e: &VkExtensionProperties| CStr::from_ptr(e.extensionName.as_ptr());
            names
                .iter()
                .all(|want| all.iter().any(|e| named(e) == *want))
        }
    }

    /// # Safety
    /// `of` looks up the commands of the instance `phys` belongs to.
    unsafe fn has_timelines(phys: VkPhysicalDevice, of: &dyn Fn(&CStr) -> *const c_void) -> bool {
        // SAFETY: queries of the live physical device into plain structures.
        unsafe {
            let name = c"vkGetPhysicalDeviceProperties";
            let Ok(properties) = entry::<PFN_vkGetPhysicalDeviceProperties>(of(name), name) else {
                return false;
            };
            let name = c"vkGetPhysicalDeviceFeatures2";
            let Ok(features) = entry::<PFN_vkGetPhysicalDeviceFeatures2>(of(name), name) else {
                return false;
            };
            let mut p: VkPhysicalDeviceProperties = stel_vk_defs::zeroed();
            properties(phys, &mut p);
            if p.apiVersion < API_1_2 {
                return false;
            }
            let mut timeline = VkPhysicalDeviceTimelineSemaphoreFeatures {
                sType: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES,
                pNext: null_mut(),
                timelineSemaphore: 0,
            };
            let mut f: VkPhysicalDeviceFeatures2 = stel_vk_defs::zeroed();
            f.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2;
            f.pNext = (&raw mut timeline).cast();
            features(phys, &mut f);
            timeline.timelineSemaphore != 0
        }
    }

    /// # Safety
    /// `of` looks up the commands of the instance `phys` belongs to.
    unsafe fn has_dynamic_rendering(
        phys: VkPhysicalDevice,
        of: &dyn Fn(&CStr) -> *const c_void,
    ) -> bool {
        // SAFETY: queries of the live physical device into plain structures.
        unsafe {
            let name = c"vkGetPhysicalDeviceFeatures2";
            let Ok(features) = entry::<PFN_vkGetPhysicalDeviceFeatures2>(of(name), name) else {
                return false;
            };
            let mut dyn_ren = VkPhysicalDeviceDynamicRenderingFeatures {
                sType: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DYNAMIC_RENDERING_FEATURES,
                pNext: null_mut(),
                dynamicRendering: 0,
            };
            let mut f: VkPhysicalDeviceFeatures2 = stel_vk_defs::zeroed();
            f.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2;
            f.pNext = (&raw mut dyn_ren).cast();
            features(phys, &mut f);
            dyn_ren.dynamicRendering != 0
        }
    }

    /// # Safety
    /// `of` looks up the commands of the instance `phys` belongs to.
    unsafe fn device(
        phys: VkPhysicalDevice,
        family: u32,
        decodes: Option<u32>,
        of: &dyn Fn(&CStr) -> *const c_void,
    ) -> Result<CreatedDevice, String> {
        // SAFETY: the calls follow the API.
        unsafe {
            let create: PFN_vkCreateDevice = entry(of(c"vkCreateDevice"), c"vkCreateDevice")?;
            let get: PFN_vkGetDeviceProcAddr =
                entry(of(c"vkGetDeviceProcAddr"), c"vkGetDeviceProcAddr")?;
            let timelines = Self::has_timelines(phys, of);
            let sharing = Self::offers(phys, of, &SHARING);
            let dynamic = Self::offers(phys, of, &[VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME])
                && Self::has_dynamic_rendering(phys, of);
            let decodes = decodes.filter(|_| Self::offers(phys, of, &VIDEO));
            let priority = 1.0f32;
            let families = [Some(family), decodes.filter(|&d| d != family)];
            let queues: Vec<VkDeviceQueueCreateInfo> = families
                .into_iter()
                .flatten()
                .map(|family| VkDeviceQueueCreateInfo {
                    sType: VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
                    pNext: null(),
                    flags: 0,
                    queueFamilyIndex: family,
                    queueCount: 1,
                    pQueuePriorities: &priority,
                })
                .collect();
            let sharing_names = SHARING.iter().filter(|_| sharing);
            let video_names = VIDEO.iter().filter(|_| decodes.is_some());
            let dyn_name = [VK_KHR_DYNAMIC_RENDERING_EXTENSION_NAME]
                .into_iter()
                .filter(|_| dynamic);
            let enabled: Vec<*const c_char> = sharing_names
                .copied()
                .chain(video_names.copied())
                .chain(dyn_name)
                .map(|n| n.as_ptr())
                .collect();
            let mut timeline = VkPhysicalDeviceTimelineSemaphoreFeatures {
                sType: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES,
                pNext: null_mut(),
                timelineSemaphore: 1,
            };
            let mut dyn_ren = VkPhysicalDeviceDynamicRenderingFeatures {
                sType: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DYNAMIC_RENDERING_FEATURES,
                pNext: null_mut(),
                dynamicRendering: 1,
            };
            let mut next: *const c_void = null();
            if timelines {
                timeline.pNext = next.cast_mut();
                next = (&raw const timeline).cast();
            }
            if dynamic {
                dyn_ren.pNext = next.cast_mut();
                next = (&raw const dyn_ren).cast();
            }
            let info = VkDeviceCreateInfo {
                sType: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
                pNext: next,
                flags: 0,
                queueCreateInfoCount: queues.len() as u32,
                pQueueCreateInfos: queues.as_ptr(),
                enabledLayerCount: 0,
                ppEnabledLayerNames: null(),
                enabledExtensionCount: enabled.len() as u32,
                ppEnabledExtensionNames: enabled.as_ptr(),
                pEnabledFeatures: null(),
            };
            let mut device = null_mut();
            ok(create(phys, &info, null(), &mut device), "vkCreateDevice")?;
            Ok(CreatedDevice {
                device,
                get_device: get,
                features: DeviceFeatures {
                    timelines,
                    sharing,
                    dynamic,
                    decodes,
                },
            })
        }
    }

    fn queue_and_commands(&mut self, family: u32) -> Result<(), String> {
        (self.queue, self.pool) = self.queue_and_pool(family)?;
        self.cmd = self.command_buffer(self.pool)?;
        self.fence = self.new_fence()?;
        Ok(())
    }

    /// The first queue of a family the device was made with, and a pool of
    /// command buffers for it.
    fn queue_and_pool(&self, family: u32) -> Result<(VkQueue, VkCommandPool), String> {
        let info = VkCommandPoolCreateInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
            pNext: null(),
            flags: VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
            queueFamilyIndex: family,
        };
        let (mut queue, mut pool) = (null_mut(), 0);
        // SAFETY: the calls follow the API on the live device.
        let r = unsafe {
            (self.d.get_queue)(self.device, family, 0, &mut queue);
            (self.d.create_pool)(self.device, &info, null(), &mut pool)
        };
        ok(r, "vkCreateCommandPool").map(|()| (queue, pool))
    }

    fn new_fence(&self) -> Result<VkFence, String> {
        let info = VkFenceCreateInfo {
            sType: VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
            pNext: null(),
            flags: 0,
        };
        let mut fence = 0;
        // SAFETY: the call follows the API on the live device.
        let r = unsafe { (self.d.create_fence)(self.device, &info, null(), &mut fence) };
        ok(r, "vkCreateFence").map(|()| fence)
    }

    fn command_buffer(&self, pool: VkCommandPool) -> Result<VkCommandBuffer, String> {
        let info = VkCommandBufferAllocateInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
            pNext: null(),
            commandPool: pool,
            level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
            commandBufferCount: 1,
        };
        let mut cmd = null_mut();
        // SAFETY: the call follows the API on the live device and its pool.
        let r = unsafe { (self.d.allocate_commands)(self.device, &info, &mut cmd) };
        ok(r, "vkAllocateCommandBuffers").map(|()| cmd)
    }

    pub(crate) fn timelines(&self) -> bool {
        self.timelines.is_some()
    }

    pub(crate) fn fence(&mut self) -> Result<VkFence, String> {
        let fence = self.new_fence()?;
        self.fences.push(fence);
        Ok(fence)
    }

    /// A timeline starting at `initial`, or a binary semaphore.
    pub(crate) fn semaphore(&mut self, initial: Option<u64>) -> Result<VkSemaphore, String> {
        let kind = VkSemaphoreTypeCreateInfo {
            sType: VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO,
            pNext: null(),
            semaphoreType: VK_SEMAPHORE_TYPE_TIMELINE,
            initialValue: initial.unwrap_or(0),
        };
        let info = VkSemaphoreCreateInfo {
            sType: VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO,
            pNext: if initial.is_some() {
                (&raw const kind).cast()
            } else {
                null()
            },
            flags: 0,
        };
        let mut semaphore = 0;
        // SAFETY: the call follows the API on the live device.
        let r = unsafe { (self.d.create_semaphore)(self.device, &info, null(), &mut semaphore) };
        ok(r, "vkCreateSemaphore")?;
        self.semaphores.push(semaphore);
        Ok(semaphore)
    }

    pub(crate) fn recorded(&mut self, record: &[Command]) -> Result<VkCommandBuffer, String> {
        let cmd = self.command_buffer(self.pool)?;
        self.recorded.push(cmd);
        self.commands(cmd, record)?;
        Ok(cmd)
    }

    pub(crate) fn submit(&self, batches: &[Batch], fence: Option<VkFence>) -> VkResult {
        let stages: Vec<u32> = batches
            .iter()
            .flat_map(|b| b.waits.iter().map(|_| VK_PIPELINE_STAGE_TRANSFER_BIT))
            .collect();
        let split = |list: &[(VkSemaphore, u64)]| -> (Vec<VkSemaphore>, Vec<u64>) {
            list.iter().copied().unzip()
        };
        let lists: Vec<_> = batches
            .iter()
            .map(|b| (split(b.waits), split(b.signals)))
            .collect();
        let values: Vec<VkTimelineSemaphoreSubmitInfo> = lists
            .iter()
            .map(|(waits, signals)| VkTimelineSemaphoreSubmitInfo {
                sType: VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO,
                pNext: null(),
                waitSemaphoreValueCount: waits.1.len() as u32,
                pWaitSemaphoreValues: waits.1.as_ptr(),
                signalSemaphoreValueCount: signals.1.len() as u32,
                pSignalSemaphoreValues: signals.1.as_ptr(),
            })
            .collect();
        let submits: Vec<VkSubmitInfo> = (batches.iter().zip(&lists).zip(&values))
            .map(|((b, (waits, signals)), values)| VkSubmitInfo {
                sType: VK_STRUCTURE_TYPE_SUBMIT_INFO,
                pNext: (&raw const *values).cast(),
                waitSemaphoreCount: waits.0.len() as u32,
                pWaitSemaphores: waits.0.as_ptr(),
                pWaitDstStageMask: stages.as_ptr(),
                commandBufferCount: b.commands.is_some() as u32,
                pCommandBuffers: b.commands.as_ref().map_or(null(), |c| &raw const *c),
                signalSemaphoreCount: signals.0.len() as u32,
                pSignalSemaphores: signals.0.as_ptr(),
            })
            .collect();
        // SAFETY: the call follows the API; every handle is one this case
        // made, and every array outlives the call.
        unsafe {
            (self.d.submit)(
                self.queue,
                submits.len() as u32,
                submits.as_ptr(),
                fence.unwrap_or(0),
            )
        }
    }

    /// `vkSignalSemaphore`: from another thread once `after` microseconds
    /// have passed, while this one runs `meanwhile`.
    pub(crate) fn signal<R>(
        &self,
        semaphore: VkSemaphore,
        value: u64,
        after: Option<u64>,
        meanwhile: impl FnOnce() -> R,
    ) -> (VkResult, R) {
        let Some(t) = self.timelines else {
            return (VK_ERROR_FORMAT_NOT_SUPPORTED, meanwhile());
        };
        let device = self.device as usize;
        let signal = move || {
            let info = VkSemaphoreSignalInfo {
                sType: VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO,
                pNext: null(),
                semaphore,
                value,
            };
            // SAFETY: the call follows the API on the live device, which
            // any thread may call.
            unsafe { (t.signal)(device as VkDevice, &info) }
        };
        let Some(after) = after else {
            return (signal(), meanwhile());
        };
        std::thread::scope(|s| {
            let aside = s.spawn(move || {
                std::thread::sleep(std::time::Duration::from_micros(after));
                signal()
            });
            let r = meanwhile();
            (aside.join().unwrap_or(VK_ERROR_FORMAT_NOT_SUPPORTED), r)
        })
    }

    pub(crate) fn wait_fences(&self, fences: &[VkFence], all: bool, ns: u64) -> VkResult {
        let n = fences.len() as u32;
        // SAFETY: the call follows the API; the fences are this case's.
        unsafe { (self.d.wait)(self.device, n, fences.as_ptr(), all as u32, ns) }
    }

    pub(crate) fn fence_status(&self, fence: VkFence) -> VkResult {
        // SAFETY: the call follows the API; the fence is this case's.
        unsafe { (self.d.fence_status)(self.device, fence) }
    }

    pub(crate) fn reset_fences(&self, fences: &[VkFence]) -> VkResult {
        // SAFETY: the call follows the API; the fences are this case's.
        unsafe { (self.d.reset_fences)(self.device, fences.len() as u32, fences.as_ptr()) }
    }

    pub(crate) fn wait_semaphores(
        &self,
        waits: &[(VkSemaphore, u64)],
        all: bool,
        ns: u64,
    ) -> VkResult {
        let Some(t) = self.timelines else {
            return VK_ERROR_FORMAT_NOT_SUPPORTED;
        };
        let (semaphores, values): (Vec<VkSemaphore>, Vec<u64>) = waits.iter().copied().unzip();
        let info = VkSemaphoreWaitInfo {
            sType: VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO,
            pNext: null(),
            flags: if all { 0 } else { VK_SEMAPHORE_WAIT_ANY_BIT },
            semaphoreCount: waits.len() as u32,
            pSemaphores: semaphores.as_ptr(),
            pValues: values.as_ptr(),
        };
        // SAFETY: the call follows the API; the semaphores are this case's.
        unsafe { (t.wait)(self.device, &info, ns) }
    }

    pub(crate) fn value(&self, semaphore: VkSemaphore) -> Result<u64, String> {
        let t = self.timelines.ok_or("no timeline semaphores")?;
        let mut value = 0;
        // SAFETY: the call follows the API; the semaphore is this case's.
        let r = unsafe { (t.value)(self.device, semaphore, &mut value) };
        ok(r, "vkGetSemaphoreCounterValue").map(|()| value)
    }

    pub(crate) fn buffer(&mut self, bytes: usize) -> Result<Buffer, String> {
        let usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT;
        // SAFETY: no chain.
        unsafe { self.make_buffer(bytes, usage, null()) }
    }

    /// # Safety
    /// The chain is valid.
    unsafe fn make_buffer(
        &mut self,
        bytes: usize,
        usage: VkBufferUsageFlags,
        next: *const c_void,
    ) -> Result<Buffer, String> {
        let d = &self.d;
        let info = VkBufferCreateInfo {
            sType: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
            pNext: next,
            flags: 0,
            size: bytes as u64,
            usage,
            sharingMode: VK_SHARING_MODE_EXCLUSIVE,
            queueFamilyIndexCount: 0,
            pQueueFamilyIndices: null(),
        };
        // SAFETY: the calls follow the API on the live device; what is made
        // is kept for `reset` before anything can fail past it.
        unsafe {
            let mut handle = 0;
            ok(
                (d.create_buffer)(self.device, &info, null(), &mut handle),
                "vkCreateBuffer",
            )?;
            let mut need: VkMemoryRequirements = stel_vk_defs::zeroed();
            (d.requirements)(self.device, handle, &mut need);
            let mut b = Buffer {
                handle,
                memory: 0,
                at: null_mut(),
                bytes,
            };
            if need.memoryTypeBits >> self.host_memory & 1 == 0 {
                (d.destroy_buffer)(self.device, handle, null());
                return Err("a buffer cannot live in host-visible memory".into());
            }
            let alloc = VkMemoryAllocateInfo {
                sType: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
                pNext: null(),
                allocationSize: need.size,
                memoryTypeIndex: self.host_memory,
            };
            let made = (d.allocate)(self.device, &alloc, null(), &mut b.memory);
            if made != VK_SUCCESS {
                (d.destroy_buffer)(self.device, handle, null());
                return Err(format!(
                    "vkAllocateMemory of {}: VkResult {made}",
                    need.size
                ));
            }
            self.buffers.push(b);
            ok(
                (d.bind)(self.device, handle, b.memory, 0),
                "vkBindBufferMemory",
            )?;
            let mut at = null_mut();
            ok(
                (d.map)(self.device, b.memory, 0, !0, 0, &mut at),
                "vkMapMemory",
            )?;
            b.at = at.cast();
            if let Some(last) = self.buffers.last_mut() {
                *last = b;
            }
            Ok(b)
        }
    }

    /// The features `format` offers with optimal tiling.
    pub(crate) fn features(&self, format: VkFormat) -> VkFormatFeatureFlags {
        // SAFETY: a query of the live physical device into a plain structure.
        unsafe {
            let mut f: VkFormatProperties = stel_vk_defs::zeroed();
            (self.format_properties)(self.phys, format, &mut f);
            f.optimalTilingFeatures
        }
    }

    pub(crate) fn limits(&self, d: &ImageDesc) -> Result<Limits, String> {
        let mut f: VkFormatProperties;
        let mut p: VkImageFormatProperties;
        // SAFETY: queries of the live physical device into plain structures.
        let r = unsafe {
            f = stel_vk_defs::zeroed();
            p = stel_vk_defs::zeroed();
            (self.format_properties)(self.phys, d.format, &mut f);
            (self.image_format_properties)(
                self.phys,
                d.format,
                d.kind,
                d.tiling,
                IMAGE_USAGE,
                0,
                &mut p,
            )
        };
        let features = if d.tiling == VK_IMAGE_TILING_LINEAR {
            f.linearTilingFeatures
        } else {
            f.optimalTilingFeatures
        };
        let both = VK_FORMAT_FEATURE_TRANSFER_SRC_BIT | VK_FORMAT_FEATURE_TRANSFER_DST_BIT;
        if features & both != both {
            return Err("the format does not transfer both ways".into());
        }
        if r == VK_ERROR_FORMAT_NOT_SUPPORTED {
            return Err("no such image".into());
        }
        ok(r, "vkGetPhysicalDeviceImageFormatProperties")?;
        let e = p.maxExtent;
        Ok(Limits {
            extent: [e.width, e.height, e.depth],
            levels: p.maxMipLevels,
            layers: p.maxArrayLayers,
        })
    }

    pub(crate) fn image(&mut self, d: &ImageDesc) -> Result<Image, String> {
        // SAFETY: no chain, and memory of the image's own.
        unsafe {
            self.make_image(
                d,
                VK_SAMPLE_COUNT_1_BIT,
                IMAGE_USAGE,
                null(),
                Memory::Own(null()),
            )
        }
    }

    pub(crate) fn sample_counts(&self, format: VkFormat, usage: VkImageUsageFlags) -> u32 {
        // SAFETY: query of the live physical device into a plain structure.
        unsafe {
            let mut p: VkImageFormatProperties = stel_vk_defs::zeroed();
            let r = (self.image_format_properties)(
                self.phys,
                format,
                VK_IMAGE_TYPE_2D,
                VK_IMAGE_TILING_OPTIMAL,
                usage,
                0,
                &mut p,
            );
            if r == VK_SUCCESS { p.sampleCounts } else { 0 }
        }
    }

    pub(crate) fn attachment(
        &mut self,
        format: VkFormat,
        extent: [u32; 2],
        samples: u32,
        usage: VkImageUsageFlags,
    ) -> Result<Image, String> {
        let d = ImageDesc {
            format,
            kind: VK_IMAGE_TYPE_2D,
            tiling: VK_IMAGE_TILING_OPTIMAL,
            extent: [extent[0], extent[1], 1],
            levels: 1,
            layers: 1,
        };
        // SAFETY: no chain, and memory of the image's own.
        unsafe { self.make_image(&d, samples, usage, null(), Memory::Own(null())) }
    }

    pub(crate) fn view(
        &mut self,
        image: Image,
        aspect: VkImageAspectFlags,
    ) -> Result<VkImageView, String> {
        let g = self.gfx.as_ref().ok_or("no dynamic rendering")?;
        let view = g.view(self.device, image, aspect)?;
        self.views.push(view);
        Ok(view)
    }

    pub(crate) fn pipeline(&mut self, desc: &gfx::PipelineDesc) -> Result<VkPipeline, String> {
        let g = self.gfx.as_ref().ok_or("no dynamic rendering")?;
        let pipe = g.pipeline(self.device, desc)?;
        self.pipelines.push(pipe);
        Ok(pipe)
    }

    pub(crate) fn sharing(&self) -> bool {
        self.sharing.is_some()
    }

    pub(crate) fn modifiers(&self, format: VkFormat) -> Vec<VkDrmFormatModifierPropertiesEXT> {
        let Some(s) = self.sharing else {
            return Vec::new();
        };
        let mut list = VkDrmFormatModifierPropertiesListEXT {
            sType: VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_EXT,
            pNext: null_mut(),
            drmFormatModifierCount: 0,
            pDrmFormatModifierProperties: null_mut(),
        };
        // SAFETY: a two-call query of the live physical device.
        unsafe {
            let mut f = VkFormatProperties2 {
                sType: VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_2,
                pNext: (&raw mut list).cast(),
                formatProperties: stel_vk_defs::zeroed(),
            };
            (s.format_properties)(self.phys, format, &mut f);
            let mut out = vec![stel_vk_defs::zeroed(); list.drmFormatModifierCount as usize];
            list.pDrmFormatModifierProperties = out.as_mut_ptr();
            (s.format_properties)(self.phys, format, &mut f);
            out.truncate(list.drmFormatModifierCount as usize);
            out
        }
    }

    pub(crate) fn shared(
        &mut self,
        d: &ImageDesc,
        how: Shared,
        over: Option<Image>,
    ) -> Result<Image, String> {
        let dma_buf = VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT;
        let list;
        let explicit;
        let layout: *const c_void = match how {
            Shared::Listed(m) => {
                list = VkImageDrmFormatModifierListCreateInfoEXT {
                    sType: VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_LIST_CREATE_INFO_EXT,
                    pNext: null(),
                    drmFormatModifierCount: m.len() as u32,
                    pDrmFormatModifiers: m.as_ptr(),
                };
                (&raw const list).cast()
            }
            Shared::Stated(m, planes) => {
                explicit = VkImageDrmFormatModifierExplicitCreateInfoEXT {
                    sType: VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT,
                    pNext: null(),
                    drmFormatModifier: m,
                    drmFormatModifierPlaneCount: planes.len() as u32,
                    pPlaneLayouts: planes.as_ptr(),
                };
                (&raw const explicit).cast()
            }
        };
        let external = VkExternalMemoryImageCreateInfo {
            sType: VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_IMAGE_CREATE_INFO,
            pNext: layout,
            handleTypes: dma_buf,
        };
        let export = VkExportMemoryAllocateInfo {
            sType: VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO,
            pNext: null(),
            handleTypes: dma_buf,
        };
        let memory = match over {
            Some(i) => Memory::Alias(i.memory),
            None => Memory::Own((&raw const export).cast()),
        };
        let d = ImageDesc {
            tiling: VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT,
            ..*d
        };
        // SAFETY: the chain lives to the end of the call, and `over` is an
        // image this case made.
        unsafe {
            self.make_image(
                &d,
                VK_SAMPLE_COUNT_1_BIT,
                IMAGE_USAGE,
                (&raw const external).cast(),
                memory,
            )
        }
    }

    pub(crate) fn modifier(&self, i: Image) -> Result<u64, String> {
        let s = self.sharing.ok_or("the device does not share images")?;
        let mut p = VkImageDrmFormatModifierPropertiesEXT {
            sType: VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_PROPERTIES_EXT,
            pNext: null_mut(),
            drmFormatModifier: 0,
        };
        // SAFETY: a query of an image this case made, into a plain structure.
        let r = unsafe { (s.modifier)(self.device, i.handle, &mut p) };
        ok(r, "vkGetImageDrmFormatModifierPropertiesEXT").map(|()| p.drmFormatModifier)
    }

    /// # Safety
    /// Both chains are valid, and aliased memory is this device's.
    unsafe fn make_image(
        &mut self,
        d: &ImageDesc,
        samples: u32,
        usage: VkImageUsageFlags,
        next: *const c_void,
        memory: Memory,
    ) -> Result<Image, String> {
        let info = VkImageCreateInfo {
            sType: VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
            pNext: next,
            flags: 0,
            imageType: d.kind,
            format: d.format,
            extent: VkExtent3D {
                width: d.extent[0],
                height: d.extent[1],
                depth: d.extent[2],
            },
            mipLevels: d.levels,
            arrayLayers: d.layers,
            samples,
            tiling: d.tiling,
            usage,
            sharingMode: VK_SHARING_MODE_EXCLUSIVE,
            queueFamilyIndexCount: 0,
            pQueueFamilyIndices: null(),
            initialLayout: VK_IMAGE_LAYOUT_UNDEFINED,
        };
        let dev = self.device;
        let d2 = &self.d;
        // SAFETY: the calls follow the API on the live device; what is made
        // is kept for `reset` before anything can fail past it.
        unsafe {
            let mut handle = 0;
            ok(
                (d2.create_image)(dev, &info, null(), &mut handle),
                "vkCreateImage",
            )?;
            let mut need: VkMemoryRequirements = stel_vk_defs::zeroed();
            (d2.image_requirements)(dev, handle, &mut need);
            let chain = match memory {
                Memory::Alias(aliased) => {
                    let i = Image {
                        handle,
                        memory: 0,
                        at: null_mut(),
                        bytes: need.size as usize,
                        desc: *d,
                    };
                    self.images.push((i, false));
                    let r = (d2.bind_image)(dev, handle, aliased, 0);
                    return ok(r, "vkBindImageMemory").map(|()| i);
                }
                Memory::Own(chain) => chain,
            };
            let made = self.memory(&need, chain);
            let (memory, host) = made.inspect_err(|_| (d2.destroy_image)(dev, handle, null()))?;
            let mut i = Image {
                handle,
                memory,
                at: null_mut(),
                bytes: need.size as usize,
                desc: *d,
            };
            self.images.push((i, false));
            ok((d2.bind_image)(dev, handle, memory, 0), "vkBindImageMemory")?;
            if host {
                let mut at = null_mut();
                ok((d2.map)(dev, memory, 0, !0, 0, &mut at), "vkMapMemory")?;
                i.at = at.cast();
                if let Some(last) = self.images.last_mut() {
                    last.0 = i;
                }
            }
            Ok(i)
        }
    }

    /// Memory for what needs it, of the host's type where that may hold it,
    /// and whether it is.
    ///
    /// # Safety
    /// The chain is valid.
    unsafe fn memory(
        &self,
        need: &VkMemoryRequirements,
        chain: *const c_void,
    ) -> Result<(VkDeviceMemory, bool), String> {
        let host = need.memoryTypeBits >> self.host_memory & 1 != 0;
        let kind = if host {
            self.host_memory
        } else {
            need.memoryTypeBits.trailing_zeros()
        };
        let alloc = VkMemoryAllocateInfo {
            sType: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
            pNext: chain,
            allocationSize: need.size,
            memoryTypeIndex: kind,
        };
        let mut memory = 0;
        // SAFETY: the call follows the API on the live device.
        let made = unsafe { (self.d.allocate)(self.device, &alloc, null(), &mut memory) };
        match made {
            VK_SUCCESS => Ok((memory, host)),
            _ => Err(format!(
                "vkAllocateMemory of {}: VkResult {made}",
                need.size
            )),
        }
    }

    pub(crate) fn layout(
        &self,
        i: Image,
        aspect: VkImageAspectFlags,
        level: u32,
        layer: u32,
    ) -> VkSubresourceLayout {
        let sub = VkImageSubresource {
            aspectMask: aspect,
            mipLevel: level,
            arrayLayer: layer,
        };
        // SAFETY: a query of an image this case made, into a plain structure.
        unsafe {
            let mut l: VkSubresourceLayout = stel_vk_defs::zeroed();
            (self.d.subresource_layout)(self.device, i.handle, &sub, &mut l);
            l
        }
    }

    pub(crate) fn read_image(&self, i: Image) -> Option<Vec<u8>> {
        if i.at.is_null() {
            return None;
        }
        let mut out = vec![0u8; i.bytes];
        // SAFETY: `i` is mapped over its `bytes`, and no command runs.
        unsafe { core::ptr::copy_nonoverlapping(i.at, out.as_mut_ptr(), i.bytes) };
        Some(out)
    }

    pub(crate) fn write(&self, b: Buffer, data: &[u8]) {
        assert!(data.len() <= b.bytes);
        // SAFETY: `b` is mapped over at least `b.bytes` bytes, and no command runs.
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), b.at, data.len()) };
    }

    pub(crate) fn read(&self, b: Buffer) -> Vec<u8> {
        let mut out = vec![0u8; b.bytes];
        // SAFETY: as for `write`.
        unsafe { core::ptr::copy_nonoverlapping(b.at, out.as_mut_ptr(), b.bytes) };
        out
    }

    fn commands(&mut self, cmd: VkCommandBuffer, record: &[Command]) -> Result<(), String> {
        let begin = VkCommandBufferBeginInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
            pNext: null(),
            flags: VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
            pInheritanceInfo: null(),
        };
        // SAFETY: the calls follow the API on the live device; every handle
        // a command names is one this case made.
        unsafe {
            ok((self.d.reset)(cmd, 0), "vkResetCommandBuffer")?;
            ok((self.d.begin)(cmd, &begin), "vkBeginCommandBuffer")?;
            self.leave_first_layouts(cmd);
            for (n, c) in record.iter().enumerate() {
                if n > 0 {
                    let both = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT;
                    self.barrier(cmd, both, false);
                }
                self.record(cmd, c);
            }
            self.barrier(cmd, VK_ACCESS_HOST_READ_BIT, true);
            ok((self.d.end)(cmd), "vkEndCommandBuffer")
        }
    }

    pub(crate) fn run(&mut self, record: &[Command]) -> Result<(), String> {
        self.commands(self.cmd, record)?;
        self.execute(self.queue, self.cmd)
    }

    /// Submits commands recorded for `queue`, and waits for them to end.
    fn execute(&self, queue: VkQueue, cmd: VkCommandBuffer) -> Result<(), String> {
        let d = &self.d;
        // SAFETY: the calls follow the API on the live device, with a
        // command buffer recorded for the queue.
        unsafe {
            let submit = VkSubmitInfo {
                sType: VK_STRUCTURE_TYPE_SUBMIT_INFO,
                pNext: null(),
                waitSemaphoreCount: 0,
                pWaitSemaphores: null(),
                pWaitDstStageMask: null(),
                commandBufferCount: 1,
                pCommandBuffers: &cmd,
                signalSemaphoreCount: 0,
                pSignalSemaphores: null(),
            };
            ok((d.submit)(queue, 1, &submit, self.fence), "vkQueueSubmit")?;
            let waited = (d.wait)(self.device, 1, &self.fence, 1, WAIT_NS);
            if waited == VK_TIMEOUT {
                return Err("the submission never finished".into());
            }
            ok(waited, "vkWaitForFences")?;
            ok(
                (d.reset_fences)(self.device, 1, &self.fence),
                "vkResetFences",
            )
        }
    }

    /// # Safety
    /// The command buffer is recording.
    unsafe fn leave_first_layouts(&mut self, cmd: VkCommandBuffer) {
        let access = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT;
        let barriers: Vec<VkImageMemoryBarrier> = self
            .images
            .iter_mut()
            .filter(|(_, left)| !*left)
            .map(|(i, left)| {
                *left = true;
                VkImageMemoryBarrier {
                    sType: VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
                    pNext: null(),
                    srcAccessMask: 0,
                    dstAccessMask: access,
                    oldLayout: VK_IMAGE_LAYOUT_UNDEFINED,
                    newLayout: VK_IMAGE_LAYOUT_GENERAL,
                    srcQueueFamilyIndex: VK_QUEUE_FAMILY_IGNORED,
                    dstQueueFamilyIndex: VK_QUEUE_FAMILY_IGNORED,
                    image: i.handle,
                    subresourceRange: VkImageSubresourceRange {
                        aspectMask: aspects(i.desc.format),
                        baseMipLevel: 0,
                        levelCount: i.desc.levels,
                        baseArrayLayer: 0,
                        layerCount: i.desc.layers,
                    },
                }
            })
            .collect();
        if barriers.is_empty() {
            return;
        }
        // SAFETY: the barriers name images this case made, recorded into
        // the recording buffer.
        unsafe {
            (self.d.barrier)(
                cmd,
                VK_PIPELINE_STAGE_ALL_COMMANDS_BIT,
                VK_PIPELINE_STAGE_ALL_COMMANDS_BIT,
                0,
                0,
                null(),
                0,
                null(),
                barriers.len() as u32,
                barriers.as_ptr(),
            );
        }
    }

    /// # Safety
    /// The command buffer is recording.
    unsafe fn barrier(&self, cmd: VkCommandBuffer, to: u32, host: bool) {
        let b = VkMemoryBarrier {
            sType: VK_STRUCTURE_TYPE_MEMORY_BARRIER,
            pNext: null(),
            srcAccessMask: VK_ACCESS_MEMORY_WRITE_BIT,
            dstAccessMask: to,
        };
        let stage = if host {
            VK_PIPELINE_STAGE_HOST_BIT
        } else {
            VK_PIPELINE_STAGE_ALL_COMMANDS_BIT
        };
        let (none, zero) = (null(), 0);
        // SAFETY: one memory barrier, recorded into the recording buffer.
        unsafe {
            (self.d.barrier)(
                cmd,
                VK_PIPELINE_STAGE_ALL_COMMANDS_BIT,
                stage,
                zero,
                1,
                &b,
                zero,
                none,
                zero,
                null(),
            );
        }
    }

    /// # Safety
    /// The command buffer is recording, and `c` names buffers this case made.
    unsafe fn record(&self, cmd: VkCommandBuffer, c: &Command) {
        let d = &self.d;
        // SAFETY: the arguments are the command's, as the API takes them.
        unsafe {
            match c {
                Command::Copy { from, to, regions } => (d.copy_buffer)(
                    cmd,
                    from.handle,
                    to.handle,
                    regions.len() as u32,
                    regions.as_ptr(),
                ),
                Command::Fill {
                    to,
                    at,
                    bytes,
                    word,
                } => {
                    (d.fill_buffer)(cmd, to.handle, *at, *bytes, *word);
                }
                Command::Update { to, at, data } => {
                    (d.update_buffer)(cmd, to.handle, *at, data.len() as u64, data.as_ptr().cast())
                }
                Command::ToImage { from, to, regions } => (d.to_image)(
                    cmd,
                    from.handle,
                    to.handle,
                    VK_IMAGE_LAYOUT_GENERAL,
                    regions.len() as u32,
                    regions.as_ptr(),
                ),
                Command::ToBuffer { from, to, regions } => (d.to_buffer)(
                    cmd,
                    from.handle,
                    VK_IMAGE_LAYOUT_GENERAL,
                    to.handle,
                    regions.len() as u32,
                    regions.as_ptr(),
                ),
                Command::Clear {
                    image,
                    value,
                    ranges,
                } => (d.clear_colour)(
                    cmd,
                    image.handle,
                    VK_IMAGE_LAYOUT_GENERAL,
                    &VkClearColorValue { uint32: *value },
                    ranges.len() as u32,
                    ranges.as_ptr(),
                ),
                Command::ClearDepth {
                    image,
                    depth,
                    stencil,
                    ranges,
                } => (d.clear_depth)(
                    cmd,
                    image.handle,
                    VK_IMAGE_LAYOUT_GENERAL,
                    &VkClearDepthStencilValue {
                        depth: *depth,
                        stencil: *stencil,
                    },
                    ranges.len() as u32,
                    ranges.as_ptr(),
                ),
                Command::CopyImage { from, to, regions } => (d.copy_image)(
                    cmd,
                    from.handle,
                    VK_IMAGE_LAYOUT_GENERAL,
                    to.handle,
                    VK_IMAGE_LAYOUT_GENERAL,
                    regions.len() as u32,
                    regions.as_ptr(),
                ),
                Command::Blit { from, to, regions } => (d.blit_image)(
                    cmd,
                    from.handle,
                    VK_IMAGE_LAYOUT_GENERAL,
                    to.handle,
                    VK_IMAGE_LAYOUT_GENERAL,
                    regions.len() as u32,
                    regions.as_ptr(),
                    VK_FILTER_NEAREST,
                ),
                Command::Render(pass) => {
                    if let Some(g) = &self.gfx {
                        g.record(cmd, pass);
                    }
                }
            }
        }
    }

    pub(crate) fn reset(&mut self) -> Result<(), String> {
        let d = &self.d;
        // SAFETY: the device is idle when the buffers and memory go.
        unsafe {
            let idle = (d.wait_idle)(self.device);
            if let Some(g) = &self.gfx {
                for p in self.pipelines.drain(..) {
                    g.destroy_pipeline(self.device, p);
                }
                for v in self.views.drain(..) {
                    g.destroy_view(self.device, v);
                }
            }
            for b in self.buffers.drain(..) {
                (d.destroy_buffer)(self.device, b.handle, null());
                (d.free)(self.device, b.memory, null());
            }
            for (i, _) in self.images.drain(..) {
                (d.destroy_image)(self.device, i.handle, null());
                (d.free)(self.device, i.memory, null());
            }
            for s in self.semaphores.drain(..) {
                (d.destroy_semaphore)(self.device, s, null());
            }
            for f in self.fences.drain(..) {
                (d.destroy_fence)(self.device, f, null());
            }
            let n = self.recorded.len() as u32;
            if n > 0 {
                (d.free_commands)(self.device, self.pool, n, self.recorded.as_ptr());
                self.recorded.clear();
            }
            ok(idle, "vkDeviceWaitIdle")
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // A reset that fails has still given back what it could.
        self.reset().unwrap_or(());
        let d = &self.d;
        // SAFETY: the device is idle and nothing made from it lives.
        unsafe {
            if let Some(g) = &self.gfx {
                g.destroy(self.device);
            }
            (d.destroy_fence)(self.device, self.fence, null());
            if let Some(decoding) = &self.decoding {
                (d.destroy_pool)(self.device, decoding.pool, null());
            }
            (d.destroy_pool)(self.device, self.pool, null());
            (d.destroy_device)(self.device, null());
            (self.destroy_instance)(self.instance, null());
        }
    }
}

impl Commands {
    /// # Safety
    /// `get` is the live `device`'s `vkGetDeviceProcAddr`.
    unsafe fn of(device: VkDevice, get: PFN_vkGetDeviceProcAddr) -> Result<Commands, String> {
        macro_rules! look {
            ($name:literal) => {{
                let name = $name;
                // SAFETY: the field's type is the named command's.
                unsafe { entry(get(device, name.as_ptr()), name)? }
            }};
        }
        Ok(Commands {
            destroy_device: look!(c"vkDestroyDevice"),
            wait_idle: look!(c"vkDeviceWaitIdle"),
            create_buffer: look!(c"vkCreateBuffer"),
            destroy_buffer: look!(c"vkDestroyBuffer"),
            requirements: look!(c"vkGetBufferMemoryRequirements"),
            allocate: look!(c"vkAllocateMemory"),
            free: look!(c"vkFreeMemory"),
            bind: look!(c"vkBindBufferMemory"),
            map: look!(c"vkMapMemory"),
            get_queue: look!(c"vkGetDeviceQueue"),
            create_pool: look!(c"vkCreateCommandPool"),
            destroy_pool: look!(c"vkDestroyCommandPool"),
            allocate_commands: look!(c"vkAllocateCommandBuffers"),
            free_commands: look!(c"vkFreeCommandBuffers"),
            create_fence: look!(c"vkCreateFence"),
            destroy_fence: look!(c"vkDestroyFence"),
            reset_fences: look!(c"vkResetFences"),
            fence_status: look!(c"vkGetFenceStatus"),
            wait: look!(c"vkWaitForFences"),
            create_semaphore: look!(c"vkCreateSemaphore"),
            destroy_semaphore: look!(c"vkDestroySemaphore"),
            begin: look!(c"vkBeginCommandBuffer"),
            end: look!(c"vkEndCommandBuffer"),
            reset: look!(c"vkResetCommandBuffer"),
            submit: look!(c"vkQueueSubmit"),
            copy_buffer: look!(c"vkCmdCopyBuffer"),
            fill_buffer: look!(c"vkCmdFillBuffer"),
            update_buffer: look!(c"vkCmdUpdateBuffer"),
            barrier: look!(c"vkCmdPipelineBarrier"),
            create_image: look!(c"vkCreateImage"),
            destroy_image: look!(c"vkDestroyImage"),
            image_requirements: look!(c"vkGetImageMemoryRequirements"),
            bind_image: look!(c"vkBindImageMemory"),
            subresource_layout: look!(c"vkGetImageSubresourceLayout"),
            to_image: look!(c"vkCmdCopyBufferToImage"),
            to_buffer: look!(c"vkCmdCopyImageToBuffer"),
            copy_image: look!(c"vkCmdCopyImage"),
            blit_image: look!(c"vkCmdBlitImage"),
            clear_colour: look!(c"vkCmdClearColorImage"),
            clear_depth: look!(c"vkCmdClearDepthStencilImage"),
        })
    }
}

pub(crate) enum Command {
    Copy {
        from: Buffer,
        to: Buffer,
        regions: Vec<VkBufferCopy>,
    },
    Fill {
        to: Buffer,
        at: u64,
        bytes: u64,
        word: u32,
    },
    Update {
        to: Buffer,
        at: u64,
        data: Vec<u8>,
    },
    ToImage {
        from: Buffer,
        to: Image,
        regions: Vec<VkBufferImageCopy>,
    },
    ToBuffer {
        from: Image,
        to: Buffer,
        regions: Vec<VkBufferImageCopy>,
    },
    CopyImage {
        from: Image,
        to: Image,
        regions: Vec<VkImageCopy>,
    },
    /// A blit through the nearest texel.
    Blit {
        from: Image,
        to: Image,
        regions: Vec<VkImageBlit>,
    },
    Clear {
        image: Image,
        value: [u32; 4],
        ranges: Vec<VkImageSubresourceRange>,
    },
    ClearDepth {
        image: Image,
        depth: f32,
        stencil: u32,
        ranges: Vec<VkImageSubresourceRange>,
    },
    Render(gfx::RenderPass),
}

pub(crate) mod video {
    use core::ffi::{CStr, c_void};
    use core::ptr::{null, null_mut};

    use stel_codec::Nv12;
    use stel_vk_defs::{
        PFN_vkBindVideoSessionMemoryKHR, PFN_vkCmdBeginVideoCodingKHR,
        PFN_vkCmdControlVideoCodingKHR, PFN_vkCmdDecodeVideoKHR, PFN_vkCmdEndVideoCodingKHR,
        PFN_vkCreateImageView, PFN_vkCreateVideoSessionKHR, PFN_vkCreateVideoSessionParametersKHR,
        PFN_vkDestroyImageView, PFN_vkDestroyVideoSessionKHR,
        PFN_vkDestroyVideoSessionParametersKHR, PFN_vkGetDeviceProcAddr,
        PFN_vkGetPhysicalDeviceVideoCapabilitiesKHR,
        PFN_vkGetPhysicalDeviceVideoFormatPropertiesKHR,
        PFN_vkGetVideoSessionMemoryRequirementsKHR, StdVideoDecodeH264PictureInfo,
        StdVideoDecodeH264ReferenceInfo, StdVideoH264PictureParameterSet, StdVideoH264ScalingLists,
        StdVideoH264SequenceParameterSet, VK_BUFFER_USAGE_VIDEO_DECODE_SRC_BIT_KHR,
        VK_ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR,
        VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR,
        VK_ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR,
        VK_ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR, VK_FORMAT_G8_B8R8_2PLANE_420_UNORM,
        VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_PLANE_0_BIT, VK_IMAGE_ASPECT_PLANE_1_BIT,
        VK_IMAGE_TILING_LINEAR, VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR,
        VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR, VK_IMAGE_VIEW_TYPE_2D,
        VK_STRUCTURE_TYPE_BIND_VIDEO_SESSION_MEMORY_INFO_KHR,
        VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
        VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VIDEO_FORMAT_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_BEGIN_CODING_INFO_KHR, VK_STRUCTURE_TYPE_VIDEO_CAPABILITIES_KHR,
        VK_STRUCTURE_TYPE_VIDEO_CODING_CONTROL_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_CAPABILITIES_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_CAPABILITIES_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_DPB_SLOT_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PICTURE_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PROFILE_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_ADD_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_CREATE_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_INFO_KHR, VK_STRUCTURE_TYPE_VIDEO_END_CODING_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_FORMAT_PROPERTIES_KHR,
        VK_STRUCTURE_TYPE_VIDEO_PICTURE_RESOURCE_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_PROFILE_INFO_KHR, VK_STRUCTURE_TYPE_VIDEO_PROFILE_LIST_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_REFERENCE_SLOT_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_SESSION_CREATE_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_SESSION_MEMORY_REQUIREMENTS_KHR,
        VK_STRUCTURE_TYPE_VIDEO_SESSION_PARAMETERS_CREATE_INFO_KHR,
        VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR, VK_VIDEO_CODING_CONTROL_RESET_BIT_KHR,
        VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_DISTINCT_BIT_KHR,
        VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR,
        VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR, VkBindVideoSessionMemoryInfoKHR,
        VkCommandBuffer, VkCommandBufferBeginInfo, VkCommandPool, VkDeviceMemory, VkExtent2D,
        VkImageSubresourceRange, VkImageUsageFlags, VkImageView, VkImageViewCreateInfo, VkOffset2D,
        VkPhysicalDeviceVideoFormatInfoKHR, VkQueue, VkVideoBeginCodingInfoKHR,
        VkVideoCapabilitiesKHR, VkVideoCodingControlInfoKHR, VkVideoDecodeCapabilitiesKHR,
        VkVideoDecodeH264CapabilitiesKHR, VkVideoDecodeH264DpbSlotInfoKHR,
        VkVideoDecodeH264PictureInfoKHR, VkVideoDecodeH264ProfileInfoKHR,
        VkVideoDecodeH264SessionParametersAddInfoKHR,
        VkVideoDecodeH264SessionParametersCreateInfoKHR, VkVideoDecodeInfoKHR,
        VkVideoEndCodingInfoKHR, VkVideoFormatPropertiesKHR, VkVideoPictureResourceInfoKHR,
        VkVideoProfileInfoKHR, VkVideoProfileListInfoKHR, VkVideoReferenceSlotInfoKHR,
        VkVideoSessionCreateInfoKHR, VkVideoSessionKHR, VkVideoSessionMemoryRequirementsKHR,
        VkVideoSessionParametersCreateInfoKHR, VkVideoSessionParametersKHR,
    };

    use super::{Buffer, Gpu, Image, ImageDesc, Memory, entry, ok};

    #[derive(Clone, Copy)]
    struct Commands {
        create_view: PFN_vkCreateImageView,
        destroy_view: PFN_vkDestroyImageView,
        create_session: PFN_vkCreateVideoSessionKHR,
        destroy_session: PFN_vkDestroyVideoSessionKHR,
        session_requirements: PFN_vkGetVideoSessionMemoryRequirementsKHR,
        bind_session: PFN_vkBindVideoSessionMemoryKHR,
        create_parameters: PFN_vkCreateVideoSessionParametersKHR,
        destroy_parameters: PFN_vkDestroyVideoSessionParametersKHR,
        begin_coding: PFN_vkCmdBeginVideoCodingKHR,
        control: PFN_vkCmdControlVideoCodingKHR,
        decode: PFN_vkCmdDecodeVideoKHR,
        end_coding: PFN_vkCmdEndVideoCodingKHR,
    }

    /// The device's decode queue, and what only it is commanded with.
    #[derive(Clone, Copy)]
    pub(super) struct Decoding {
        family: u32,
        queue: VkQueue,
        pub(super) pool: VkCommandPool,
        cmd: VkCommandBuffer,
        capabilities: PFN_vkGetPhysicalDeviceVideoCapabilitiesKHR,
        formats: PFN_vkGetPhysicalDeviceVideoFormatPropertiesKHR,
        f: Commands,
    }

    impl Decoding {
        /// # Safety
        /// `of` looks up the commands of the gpu's instance, and `get` is the
        /// `vkGetDeviceProcAddr` of its device, which was made with a queue
        /// of `family` and the video extensions.
        pub(super) unsafe fn of(
            gpu: &Gpu,
            family: u32,
            of: &dyn Fn(&CStr) -> *const c_void,
            get: PFN_vkGetDeviceProcAddr,
        ) -> Result<Decoding, String> {
            let name = c"vkGetPhysicalDeviceVideoCapabilitiesKHR";
            // SAFETY: the type is the named command's.
            let capabilities = unsafe { entry(of(name), name) }?;
            let name = c"vkGetPhysicalDeviceVideoFormatPropertiesKHR";
            // SAFETY: the type is the named command's.
            let formats = unsafe { entry(of(name), name) }?;
            macro_rules! look {
                ($name:literal) => {{
                    let name: &CStr = $name;
                    // SAFETY: the field's type is the named command's.
                    unsafe { entry(get(gpu.device, name.as_ptr()), name)? }
                }};
            }
            let f = Commands {
                create_view: look!(c"vkCreateImageView"),
                destroy_view: look!(c"vkDestroyImageView"),
                create_session: look!(c"vkCreateVideoSessionKHR"),
                destroy_session: look!(c"vkDestroyVideoSessionKHR"),
                session_requirements: look!(c"vkGetVideoSessionMemoryRequirementsKHR"),
                bind_session: look!(c"vkBindVideoSessionMemoryKHR"),
                create_parameters: look!(c"vkCreateVideoSessionParametersKHR"),
                destroy_parameters: look!(c"vkDestroyVideoSessionParametersKHR"),
                begin_coding: look!(c"vkCmdBeginVideoCodingKHR"),
                control: look!(c"vkCmdControlVideoCodingKHR"),
                decode: look!(c"vkCmdDecodeVideoKHR"),
                end_coding: look!(c"vkCmdEndVideoCodingKHR"),
            };
            let (queue, pool) = gpu.queue_and_pool(family)?;
            let made = gpu.command_buffer(pool);
            // SAFETY: the pool just made, which nothing else holds.
            let cmd =
                made.inspect_err(|_| unsafe { (gpu.d.destroy_pool)(gpu.device, pool, null()) })?;
            Ok(Decoding {
                family,
                queue,
                pool,
                cmd,
                capabilities,
                formats,
                f,
            })
        }
    }

    struct Slot {
        reference: VkImageView,
        output: (Image, VkImageView),
    }

    /// Boxed: each structure of the chain points at the one before.
    struct Profile {
        h264: VkVideoDecodeH264ProfileInfoKHR,
        profile: VkVideoProfileInfoKHR,
        list: VkVideoProfileListInfoKHR,
    }

    pub(crate) struct Sets {
        pub(crate) sps: StdVideoH264SequenceParameterSet,
        pub(crate) sps_lists: Option<StdVideoH264ScalingLists>,
        pub(crate) pps: StdVideoH264PictureParameterSet,
        pub(crate) pps_lists: Option<StdVideoH264ScalingLists>,
    }

    pub(crate) struct Decode<'a> {
        pub(crate) slices: &'a [u8],
        pub(crate) offsets: &'a [u32],
        pub(crate) sets: &'a Sets,
        pub(crate) info: StdVideoDecodeH264PictureInfo,
        pub(crate) extent: (u32, u32),
        pub(crate) slot: u8,
        pub(crate) setup: StdVideoDecodeH264ReferenceInfo,
        pub(crate) refs: &'a [(u8, StdVideoDecodeH264ReferenceInfo)],
    }

    /// The most any of a stream's sequences asks of a session, in each respect.
    #[derive(Default)]
    pub(crate) struct Asked {
        pub(crate) profile_idc: u8,
        pub(crate) interlaced: bool,
        pub(crate) chroma_format_idc: u8,
        pub(crate) bit_depth_minus8: (u8, u8),
        pub(crate) size: (u32, u32),
    }

    /// A session on the gpu's decode queue, with a picture to decode into
    /// and one to read for each of its slots. The pictures and the stream's
    /// buffer are the gpu's, which frees them when it is reset.
    pub(crate) struct Video<'a> {
        gpu: &'a mut Gpu,
        q: Decoding,
        profile: Box<Profile>,
        session: VkVideoSessionKHR,
        memory: Vec<VkDeviceMemory>,
        extent: VkExtent2D,
        slots: Vec<Slot>,
        bitstream: Option<Buffer>,
        /// What the driver has a stream's range be a multiple of.
        range_align: usize,
        reset: bool,
    }

    impl Drop for Video<'_> {
        fn drop(&mut self) {
            let d = &self.gpu.d;
            let f = &self.q.f;
            let device = self.gpu.device;
            // SAFETY: the live device, idle before what this made of it goes.
            unsafe {
                (d.wait_idle)(device);
                for s in &self.slots {
                    (f.destroy_view)(device, s.reference, null());
                    (f.destroy_view)(device, s.output.1, null());
                }
                (f.destroy_session)(device, self.session, null());
                for &m in &self.memory {
                    (d.free)(device, m, null());
                }
            }
        }
    }

    impl Gpu {
        /// A session for what the stream asks, or why the driver offers
        /// none this case can use.
        pub(crate) fn video(&mut self, t: &Asked) -> Result<Result<Video<'_>, String>, String> {
            let Some(q) = self.decoding else {
                return Ok(Err("no video decode queue".into()));
            };
            Video::new(self, q, t)
        }
    }

    impl<'a> Video<'a> {
        fn new(
            gpu: &'a mut Gpu,
            q: Decoding,
            t: &Asked,
        ) -> Result<Result<Video<'a>, String>, String> {
            let (width, height) = t.size;
            let mut profile = Box::new(Profile {
                h264: VkVideoDecodeH264ProfileInfoKHR {
                    sType: VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PROFILE_INFO_KHR,
                    pNext: null(),
                    stdProfileIdc: t.profile_idc.into(),
                    pictureLayout: if t.interlaced {
                        VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR
                    } else {
                        VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR
                    },
                },
                profile: VkVideoProfileInfoKHR {
                    sType: VK_STRUCTURE_TYPE_VIDEO_PROFILE_INFO_KHR,
                    pNext: null(),
                    videoCodecOperation: VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR,
                    // Vulkan numbers a subsampling's bit by chroma_format_idc,
                    // and a depth's by how far it is past 8.
                    chromaSubsampling: 1 << t.chroma_format_idc,
                    lumaBitDepth: 1 << t.bit_depth_minus8.0,
                    chromaBitDepth: 1 << t.bit_depth_minus8.1,
                },
                list: VkVideoProfileListInfoKHR {
                    sType: VK_STRUCTURE_TYPE_VIDEO_PROFILE_LIST_INFO_KHR,
                    pNext: null(),
                    profileCount: 1,
                    pProfiles: null(),
                },
            });
            profile.profile.pNext = (&raw const profile.h264).cast();
            profile.list.pProfiles = &raw const profile.profile;

            let mut h264 = VkVideoDecodeH264CapabilitiesKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_CAPABILITIES_KHR,
                pNext: null_mut(),
                maxLevelIdc: 0,
                fieldOffsetGranularity: VkOffset2D { x: 0, y: 0 },
            };
            let mut decode = VkVideoDecodeCapabilitiesKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_DECODE_CAPABILITIES_KHR,
                pNext: (&raw mut h264).cast(),
                flags: 0,
            };
            // SAFETY: a plain structure, zeroed before the driver fills it,
            // heading a chain that outlives the call.
            let (r, caps) = unsafe {
                let mut caps: VkVideoCapabilitiesKHR = stel_vk_defs::zeroed();
                caps.sType = VK_STRUCTURE_TYPE_VIDEO_CAPABILITIES_KHR;
                caps.pNext = (&raw mut decode).cast();
                (
                    (q.capabilities)(gpu.phys, &profile.profile, &mut caps),
                    caps,
                )
            };
            if matches!(
                r,
                VK_ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR
                    | VK_ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR
                    | VK_ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR
                    | VK_ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR
            ) {
                return Ok(Err(format!(
                    "the queue does not decode the profile: VkResult {r}"
                )));
            }
            ok(r, "vkGetPhysicalDeviceVideoCapabilitiesKHR")?;
            let (min, max) = (caps.minCodedExtent, caps.maxCodedExtent);
            if width > max.width || height > max.height {
                return Ok(Err(format!(
                    "the queue decodes no picture of {width}x{height}"
                )));
            }
            if decode.flags & VK_VIDEO_DECODE_CAPABILITY_DPB_AND_OUTPUT_DISTINCT_BIT_KHR == 0 {
                return Ok(Err("the queue's outputs are its references".into()));
            }
            let profiles: *const c_void = (&raw const profile.list).cast();
            // SAFETY: the profile list outlives the calls.
            let (references, outputs) = unsafe {
                (
                    Self::formats(gpu, &q, profiles, VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR)?,
                    Self::formats(gpu, &q, profiles, VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR)?,
                )
            };
            // The output is read where it is mapped, as nv12.
            let read = |f: &&VkVideoFormatPropertiesKHR| {
                f.format == VK_FORMAT_G8_B8R8_2PLANE_420_UNORM
                    && f.imageTiling == VK_IMAGE_TILING_LINEAR
            };
            let Some(reference) = references.first() else {
                return Ok(Err("no format for a reference".into()));
            };
            let Some(output) = outputs.iter().find(read) else {
                return Ok(Err("no output is linear nv12".into()));
            };

            let extent = VkExtent2D {
                width: width.max(min.width),
                height: height.max(min.height),
            };
            let info = VkVideoSessionCreateInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_SESSION_CREATE_INFO_KHR,
                pNext: null(),
                queueFamilyIndex: q.family,
                flags: 0,
                pVideoProfile: &profile.profile,
                pictureFormat: output.format,
                maxCodedExtent: extent,
                referencePictureFormat: reference.format,
                maxDpbSlots: caps.maxDpbSlots,
                maxActiveReferencePictures: caps.maxActiveReferencePictures,
                pStdHeaderVersion: &caps.stdHeaderVersion,
            };
            let mut session = 0;
            // SAFETY: the call follows the API on the live device.
            let r = unsafe { (q.f.create_session)(gpu.device, &info, null(), &mut session) };
            ok(r, "vkCreateVideoSessionKHR")?;
            let mut video = Video {
                gpu,
                q,
                profile,
                session,
                memory: Vec::new(),
                extent,
                slots: Vec::new(),
                bitstream: None,
                range_align: caps.minBitstreamBufferSizeAlignment as usize,
                reset: false,
            };
            video.bind_session()?;
            for _ in 0..caps.maxDpbSlots {
                let dpb = VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR;
                let reference = video.picture(reference, dpb)?;
                let output = video.picture(output, VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR)?;
                if output.0.at.is_null() {
                    return Err("an output picture cannot be read from the cpu".into());
                }
                video.slots.push(Slot {
                    reference: reference.1,
                    output,
                });
            }
            Ok(Ok(video))
        }

        /// The pictures the driver offers the profiles for `usage`.
        ///
        /// # Safety
        /// `profiles` is a valid profile list.
        unsafe fn formats(
            gpu: &Gpu,
            q: &Decoding,
            profiles: *const c_void,
            usage: VkImageUsageFlags,
        ) -> Result<Vec<VkVideoFormatPropertiesKHR>, String> {
            let info = VkPhysicalDeviceVideoFormatInfoKHR {
                sType: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VIDEO_FORMAT_INFO_KHR,
                pNext: profiles,
                imageUsage: usage,
            };
            let name = "vkGetPhysicalDeviceVideoFormatPropertiesKHR";
            // SAFETY: a two-call query of the live physical device, into
            // plain structures zeroed but for their types.
            unsafe {
                let mut n = 0;
                ok((q.formats)(gpu.phys, &info, &mut n, null_mut()), name)?;
                let mut blank: VkVideoFormatPropertiesKHR = stel_vk_defs::zeroed();
                blank.sType = VK_STRUCTURE_TYPE_VIDEO_FORMAT_PROPERTIES_KHR;
                let mut all = vec![blank; n as usize];
                ok((q.formats)(gpu.phys, &info, &mut n, all.as_mut_ptr()), name)?;
                all.truncate(n as usize);
                Ok(all)
            }
        }

        fn bind_session(&mut self) -> Result<(), String> {
            let (f, device) = (&self.q.f, self.gpu.device);
            // SAFETY: the calls follow the API on the live session, counts
            // before arrays; no chain hangs off the memory.
            unsafe {
                let mut count = 0;
                let r = (f.session_requirements)(device, self.session, &mut count, null_mut());
                ok(r, "vkGetVideoSessionMemoryRequirementsKHR")?;
                let mut all: Vec<VkVideoSessionMemoryRequirementsKHR> = (0..count)
                    .map(|_| VkVideoSessionMemoryRequirementsKHR {
                        sType: VK_STRUCTURE_TYPE_VIDEO_SESSION_MEMORY_REQUIREMENTS_KHR,
                        pNext: null_mut(),
                        memoryBindIndex: 0,
                        memoryRequirements: stel_vk_defs::zeroed(),
                    })
                    .collect();
                let r =
                    (f.session_requirements)(device, self.session, &mut count, all.as_mut_ptr());
                ok(r, "vkGetVideoSessionMemoryRequirementsKHR")?;
                let mut binds = Vec::new();
                for m in &all {
                    let (memory, _) = self.gpu.memory(&m.memoryRequirements, null())?;
                    self.memory.push(memory);
                    binds.push(VkBindVideoSessionMemoryInfoKHR {
                        sType: VK_STRUCTURE_TYPE_BIND_VIDEO_SESSION_MEMORY_INFO_KHR,
                        pNext: null(),
                        memoryBindIndex: m.memoryBindIndex,
                        memory,
                        memoryOffset: 0,
                        memorySize: m.memoryRequirements.size,
                    });
                }
                let r = (f.bind_session)(device, self.session, binds.len() as u32, binds.as_ptr());
                ok(r, "vkBindVideoSessionMemoryKHR")
            }
        }

        fn picture(
            &mut self,
            offered: &VkVideoFormatPropertiesKHR,
            usage: VkImageUsageFlags,
        ) -> Result<(Image, VkImageView), String> {
            let desc = ImageDesc {
                format: offered.format,
                kind: offered.imageType,
                tiling: offered.imageTiling,
                extent: [self.extent.width, self.extent.height, 1],
                levels: 1,
                layers: 1,
            };
            let profiles = (&raw const self.profile.list).cast();
            // SAFETY: the profile list outlives the call, and the image's
            // memory is its own.
            let image = unsafe {
                self.gpu.make_image(
                    &desc,
                    super::VK_SAMPLE_COUNT_1_BIT,
                    usage,
                    profiles,
                    Memory::Own(null()),
                )
            }?;
            let info = VkImageViewCreateInfo {
                sType: VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                pNext: null(),
                flags: 0,
                image: image.handle,
                viewType: VK_IMAGE_VIEW_TYPE_2D,
                format: offered.format,
                components: offered.componentMapping,
                subresourceRange: VkImageSubresourceRange {
                    aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
                    baseMipLevel: 0,
                    levelCount: 1,
                    baseArrayLayer: 0,
                    layerCount: 1,
                },
            };
            let mut view = 0;
            // SAFETY: the call follows the API on the live device.
            let r = unsafe { (self.q.f.create_view)(self.gpu.device, &info, null(), &mut view) };
            ok(r, "vkCreateImageView").map(|()| (image, view))
        }

        fn bitstream(&mut self, bytes: usize) -> Result<Buffer, String> {
            if let Some(b) = self.bitstream
                && b.bytes >= bytes
            {
                return Ok(b);
            }
            let bytes = bytes.next_power_of_two().max(1 << 20);
            let usage = VK_BUFFER_USAGE_VIDEO_DECODE_SRC_BIT_KHR;
            let profiles = (&raw const self.profile.list).cast();
            // SAFETY: the profile list outlives the call.
            let b = unsafe { self.gpu.make_buffer(bytes, usage, profiles) }?;
            self.bitstream = Some(b);
            Ok(b)
        }

        pub(crate) fn decode(&mut self, d: &Decode<'_>) -> Result<(), String> {
            let slots = d.refs.iter().map(|r| r.0).chain([d.slot]);
            if let Some(s) = slots.max().filter(|&s| usize::from(s) >= self.slots.len()) {
                return Err(format!("slot {s} of the session's {}", self.slots.len()));
            }
            let range = d.slices.len().next_multiple_of(self.range_align.max(1));
            let buffer = self.bitstream(range)?;
            let mut padded = d.slices.to_vec();
            padded.resize(range, 0);
            self.gpu.write(buffer, &padded);
            let parameters = self.parameters(d.sets)?;
            let recorded = self.record(d, buffer, range as u64, parameters);
            let ran = recorded.and_then(|()| self.gpu.execute(self.q.queue, self.q.cmd));
            // SAFETY: the parameters' work has ended or never began.
            unsafe { (self.q.f.destroy_parameters)(self.gpu.device, parameters, null()) };
            ran
        }

        fn parameters(&self, s: &Sets) -> Result<VkVideoSessionParametersKHR, String> {
            let (mut sps, mut pps) = (s.sps, s.pps);
            if let Some(l) = &s.sps_lists {
                sps.pScalingLists = l;
            }
            if let Some(l) = &s.pps_lists {
                pps.pScalingLists = l;
            }
            let add = VkVideoDecodeH264SessionParametersAddInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_ADD_INFO_KHR,
                pNext: null(),
                stdSPSCount: 1,
                pStdSPSs: &sps,
                stdPPSCount: 1,
                pStdPPSs: &pps,
            };
            let h264 = VkVideoDecodeH264SessionParametersCreateInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_CREATE_INFO_KHR,
                pNext: null(),
                maxStdSPSCount: 1,
                maxStdPPSCount: 1,
                pParametersAddInfo: &add,
            };
            let info = VkVideoSessionParametersCreateInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_SESSION_PARAMETERS_CREATE_INFO_KHR,
                pNext: (&raw const h264).cast(),
                flags: 0,
                videoSessionParametersTemplate: 0,
                videoSession: self.session,
            };
            let mut parameters = 0;
            // SAFETY: the call follows the API on the live session.
            let r = unsafe {
                (self.q.f.create_parameters)(self.gpu.device, &info, null(), &mut parameters)
            };
            ok(r, "vkCreateVideoSessionParametersKHR").map(|()| parameters)
        }

        fn resource(
            &self,
            view: VkImageView,
            (width, height): (u32, u32),
        ) -> VkVideoPictureResourceInfoKHR {
            VkVideoPictureResourceInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_PICTURE_RESOURCE_INFO_KHR,
                pNext: null(),
                codedOffset: VkOffset2D { x: 0, y: 0 },
                codedExtent: VkExtent2D { width, height },
                baseArrayLayer: 0,
                imageViewBinding: view,
            }
        }

        fn record(
            &mut self,
            d: &Decode<'_>,
            buffer: Buffer,
            range: u64,
            parameters: VkVideoSessionParametersKHR,
        ) -> Result<(), String> {
            let picture =
                |slot: u8| self.resource(self.slots[usize::from(slot)].reference, d.extent);
            let dpb = |info: &StdVideoDecodeH264ReferenceInfo| VkVideoDecodeH264DpbSlotInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_DPB_SLOT_INFO_KHR,
                pNext: null(),
                pStdReferenceInfo: info,
            };
            let slot = |index: i32,
                        resource: &VkVideoPictureResourceInfoKHR,
                        dpb: &VkVideoDecodeH264DpbSlotInfoKHR| {
                VkVideoReferenceSlotInfoKHR {
                    sType: VK_STRUCTURE_TYPE_VIDEO_REFERENCE_SLOT_INFO_KHR,
                    pNext: (&raw const *dpb).cast(),
                    slotIndex: index,
                    pPictureResource: resource,
                }
            };
            let ref_resources: Vec<_> = d.refs.iter().map(|&(s, _)| picture(s)).collect();
            let ref_dpbs: Vec<_> = d.refs.iter().map(|(_, info)| dpb(info)).collect();
            let refs: Vec<_> = d
                .refs
                .iter()
                .zip(ref_resources.iter().zip(&ref_dpbs))
                .map(|(&(s, _), (r, p))| slot(s.into(), r, p))
                .collect();
            let setup_resource = picture(d.slot);
            let setup_dpb = dpb(&d.setup);
            let setup = slot(d.slot.into(), &setup_resource, &setup_dpb);
            // The slot set up is activated, unless a field of it is already a reference.
            let active = d.refs.iter().any(|&(s, _)| s == d.slot);
            let mut bound = refs.clone();
            if !active {
                bound.push(slot(-1, &setup_resource, &setup_dpb));
            }
            let begin = VkVideoBeginCodingInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_BEGIN_CODING_INFO_KHR,
                pNext: null(),
                flags: 0,
                videoSession: self.session,
                videoSessionParameters: parameters,
                referenceSlotCount: bound.len() as u32,
                pReferenceSlots: bound.as_ptr(),
            };
            let h264 = VkVideoDecodeH264PictureInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PICTURE_INFO_KHR,
                pNext: null(),
                pStdPictureInfo: &d.info,
                sliceCount: d.offsets.len() as u32,
                pSliceOffsets: d.offsets.as_ptr(),
            };
            let decode = VkVideoDecodeInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_DECODE_INFO_KHR,
                pNext: (&raw const h264).cast(),
                flags: 0,
                srcBuffer: buffer.handle,
                srcBufferOffset: 0,
                srcBufferRange: range,
                dstPictureResource: self
                    .resource(self.slots[usize::from(d.slot)].output.1, d.extent),
                pSetupReferenceSlot: &setup,
                referenceSlotCount: refs.len() as u32,
                pReferenceSlots: refs.as_ptr(),
            };
            let control = VkVideoCodingControlInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_CODING_CONTROL_INFO_KHR,
                pNext: null(),
                flags: VK_VIDEO_CODING_CONTROL_RESET_BIT_KHR,
            };
            let end = VkVideoEndCodingInfoKHR {
                sType: VK_STRUCTURE_TYPE_VIDEO_END_CODING_INFO_KHR,
                pNext: null(),
                flags: 0,
            };
            let info = VkCommandBufferBeginInfo {
                sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
                pNext: null(),
                flags: 0,
                pInheritanceInfo: null(),
            };
            let d = &self.gpu.d;
            let f = &self.q.f;
            let cmd = self.q.cmd;
            // SAFETY: the calls follow the API on the live command buffer,
            // whose last work has ended; every structure outlives them.
            unsafe {
                ok((d.reset)(cmd, 0), "vkResetCommandBuffer")?;
                ok((d.begin)(cmd, &info), "vkBeginCommandBuffer")?;
                (f.begin_coding)(cmd, &begin);
                if !self.reset {
                    (f.control)(cmd, &control);
                    self.reset = true;
                }
                (f.decode)(cmd, &decode);
                (f.end_coding)(cmd, &end);
                ok((d.end)(cmd), "vkEndCommandBuffer")
            }
        }

        pub(crate) fn output(&self, slot: u8) -> Nv12 {
            let image = self.slots[usize::from(slot)].output.0;
            let plane = |aspect| {
                let l = self.gpu.layout(image, aspect, 0, 0);
                (l.offset as usize, l.rowPitch as usize)
            };
            Nv12 {
                bytes: self.gpu.read_image(image).unwrap_or_default(),
                luma: plane(VK_IMAGE_ASPECT_PLANE_0_BIT),
                chroma: plane(VK_IMAGE_ASPECT_PLANE_1_BIT),
            }
        }
    }
}

pub(crate) mod gfx {
    use core::ptr::null;

    use stel_vk_defs::{
        PFN_vkCmdBeginRenderingKHR, PFN_vkCmdBindPipeline, PFN_vkCmdClearAttachments,
        PFN_vkCmdDraw, PFN_vkCmdEndRenderingKHR, PFN_vkCmdPushConstants, PFN_vkCmdSetScissor,
        PFN_vkCmdSetStencilReference, PFN_vkCmdSetViewport, PFN_vkCreateGraphicsPipelines,
        PFN_vkCreateImageView, PFN_vkCreatePipelineLayout, PFN_vkCreateShaderModule,
        PFN_vkDestroyImageView, PFN_vkDestroyPipeline, PFN_vkDestroyPipelineLayout,
        PFN_vkDestroyShaderModule, PFN_vkGetDeviceProcAddr, VK_ATTACHMENT_STORE_OP_STORE,
        VK_COMPARE_OP_ALWAYS, VK_CULL_MODE_NONE, VK_DYNAMIC_STATE_SCISSOR,
        VK_DYNAMIC_STATE_STENCIL_REFERENCE, VK_DYNAMIC_STATE_VIEWPORT, VK_FORMAT_UNDEFINED,
        VK_FRONT_FACE_COUNTER_CLOCKWISE, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT,
        VK_IMAGE_ASPECT_STENCIL_BIT, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_VIEW_TYPE_2D,
        VK_PIPELINE_BIND_POINT_GRAPHICS, VK_POLYGON_MODE_FILL, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
        VK_RESOLVE_MODE_NONE, VK_SHADER_STAGE_FRAGMENT_BIT, VK_SHADER_STAGE_VERTEX_BIT,
        VK_STENCIL_FACE_BACK_BIT, VK_STENCIL_FACE_FRONT_BIT, VK_STENCIL_OP_KEEP,
        VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
        VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, VK_STRUCTURE_TYPE_RENDERING_INFO,
        VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, VkAttachmentLoadOp, VkClearAttachment,
        VkClearColorValue, VkClearDepthStencilValue, VkClearRect, VkClearValue, VkCommandBuffer,
        VkCompareOp, VkComponentMapping, VkDevice, VkFormat, VkGraphicsPipelineCreateInfo,
        VkImageAspectFlags, VkImageSubresourceRange, VkImageView, VkImageViewCreateInfo,
        VkPipeline, VkPipelineColorBlendAttachmentState, VkPipelineColorBlendStateCreateInfo,
        VkPipelineDepthStencilStateCreateInfo, VkPipelineDynamicStateCreateInfo,
        VkPipelineInputAssemblyStateCreateInfo, VkPipelineLayout, VkPipelineLayoutCreateInfo,
        VkPipelineMultisampleStateCreateInfo, VkPipelineRasterizationStateCreateInfo,
        VkPipelineRenderingCreateInfo, VkPipelineShaderStageCreateInfo,
        VkPipelineVertexInputStateCreateInfo, VkPipelineViewportStateCreateInfo,
        VkPushConstantRange, VkRect2D, VkRenderingAttachmentInfo, VkRenderingInfo,
        VkResolveModeFlagBits, VkShaderModule, VkShaderModuleCreateInfo, VkStencilOp,
        VkStencilOpState, VkViewport,
    };

    use super::{Image, entry, ok};

    const TRI_VS: &[u8] = include_bytes!("../shaders/tri.vert.spv");
    const TRI_PS: &[u8] = include_bytes!("../shaders/tri.frag.spv");
    const PUSH_STAGES: u32 = VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT;
    const PUSH_BYTES: u32 = 48;

    pub(crate) fn tri_push(color: [f32; 4], v: [(f32, f32); 3], depth: f32) -> [f32; 12] {
        [
            color[0], color[1], color[2], color[3], v[0].0, v[0].1, v[1].0, v[1].1, v[2].0, v[2].1,
            depth, 0.0,
        ]
    }

    #[derive(Clone, Copy)]
    pub(crate) struct StencilFace {
        pub(crate) fail: VkStencilOp,
        pub(crate) pass: VkStencilOp,
        pub(crate) depth_fail: VkStencilOp,
        pub(crate) compare: VkCompareOp,
        pub(crate) compare_mask: u32,
        pub(crate) write_mask: u32,
    }

    impl Default for StencilFace {
        fn default() -> Self {
            Self {
                fail: VK_STENCIL_OP_KEEP,
                pass: VK_STENCIL_OP_KEEP,
                depth_fail: VK_STENCIL_OP_KEEP,
                compare: VK_COMPARE_OP_ALWAYS,
                compare_mask: 0xff,
                write_mask: 0xff,
            }
        }
    }

    impl StencilFace {
        fn vk(self) -> VkStencilOpState {
            VkStencilOpState {
                failOp: self.fail,
                passOp: self.pass,
                depthFailOp: self.depth_fail,
                compareOp: self.compare,
                compareMask: self.compare_mask,
                writeMask: self.write_mask,
                reference: 0,
            }
        }
    }

    #[derive(Clone, Copy)]
    pub(crate) struct PipelineDesc {
        pub(crate) color_format: Option<VkFormat>,
        pub(crate) depth_format: VkFormat,
        pub(crate) stencil_format: VkFormat,
        pub(crate) samples: u32,
        pub(crate) color_write: bool,
        pub(crate) depth_test: bool,
        pub(crate) depth_write: bool,
        pub(crate) depth_compare: VkCompareOp,
        pub(crate) stencil_test: bool,
        pub(crate) front: StencilFace,
        pub(crate) back: StencilFace,
    }

    impl PipelineDesc {
        pub(crate) fn color(format: VkFormat, samples: u32) -> Self {
            Self {
                color_format: Some(format),
                depth_format: VK_FORMAT_UNDEFINED,
                stencil_format: VK_FORMAT_UNDEFINED,
                samples,
                color_write: true,
                depth_test: false,
                depth_write: false,
                depth_compare: VK_COMPARE_OP_ALWAYS,
                stencil_test: false,
                front: StencilFace::default(),
                back: StencilFace::default(),
            }
        }
    }

    #[derive(Clone, Copy)]
    pub(crate) enum ClearVal {
        Color([f32; 4]),
        DepthStencil(f32, u32),
    }

    impl ClearVal {
        fn vk(self) -> VkClearValue {
            match self {
                Self::Color(float32) => VkClearValue {
                    color: VkClearColorValue { float32 },
                },
                Self::DepthStencil(depth, stencil) => VkClearValue {
                    depthStencil: VkClearDepthStencilValue { depth, stencil },
                },
            }
        }
    }

    #[derive(Clone, Copy)]
    pub(crate) struct RenderAttachment {
        pub(crate) view: VkImageView,
        pub(crate) load_op: VkAttachmentLoadOp,
        pub(crate) clear: ClearVal,
        pub(crate) resolve: Option<(VkImageView, VkResolveModeFlagBits)>,
    }

    impl RenderAttachment {
        fn vk(self) -> VkRenderingAttachmentInfo {
            let (resolve_view, resolve_mode) = match self.resolve {
                Some((v, m)) => (v, m),
                None => (0, VK_RESOLVE_MODE_NONE),
            };
            VkRenderingAttachmentInfo {
                sType: VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO,
                pNext: null(),
                imageView: self.view,
                imageLayout: VK_IMAGE_LAYOUT_GENERAL,
                resolveMode: resolve_mode,
                resolveImageView: resolve_view,
                resolveImageLayout: VK_IMAGE_LAYOUT_GENERAL,
                loadOp: self.load_op,
                storeOp: VK_ATTACHMENT_STORE_OP_STORE,
                clearValue: self.clear.vk(),
            }
        }
    }

    pub(crate) enum RenderOp {
        Clear {
            aspect: VkImageAspectFlags,
            color: [f32; 4],
            depth: f32,
            stencil: u32,
            rect: VkRect2D,
        },
        Draw {
            pipeline: VkPipeline,
            scissor: VkRect2D,
            stencil_ref: u32,
            push: [f32; 12],
        },
    }

    pub(crate) struct RenderPass {
        pub(crate) area: VkRect2D,
        pub(crate) color: Option<RenderAttachment>,
        pub(crate) depth: Option<RenderAttachment>,
        pub(crate) stencil: Option<RenderAttachment>,
        pub(crate) ops: Vec<RenderOp>,
    }

    pub(crate) struct Graphics {
        begin_rendering: PFN_vkCmdBeginRenderingKHR,
        end_rendering: PFN_vkCmdEndRenderingKHR,
        clear_attachments: PFN_vkCmdClearAttachments,
        create_view: PFN_vkCreateImageView,
        destroy_view: PFN_vkDestroyImageView,
        create_shader: PFN_vkCreateShaderModule,
        destroy_shader: PFN_vkDestroyShaderModule,
        create_layout: PFN_vkCreatePipelineLayout,
        destroy_layout: PFN_vkDestroyPipelineLayout,
        create_pipelines: PFN_vkCreateGraphicsPipelines,
        destroy_pipeline: PFN_vkDestroyPipeline,
        bind_pipeline: PFN_vkCmdBindPipeline,
        set_viewport: PFN_vkCmdSetViewport,
        set_scissor: PFN_vkCmdSetScissor,
        push_constants: PFN_vkCmdPushConstants,
        set_stencil_ref: PFN_vkCmdSetStencilReference,
        draw: PFN_vkCmdDraw,
        vs: VkShaderModule,
        ps: VkShaderModule,
        layout: VkPipelineLayout,
    }

    fn words(spv: &[u8]) -> Vec<u32> {
        spv.as_chunks::<4>()
            .0
            .iter()
            .map(|w| u32::from_le_bytes(*w))
            .collect()
    }

    impl Graphics {
        /// # Safety
        /// `get` is the live `device`'s `vkGetDeviceProcAddr`.
        pub(crate) unsafe fn of(
            device: VkDevice,
            get: PFN_vkGetDeviceProcAddr,
        ) -> Result<Self, String> {
            macro_rules! look {
                ($name:literal) => {{
                    let name = $name;
                    // SAFETY: the field's type is the named command's.
                    unsafe { entry(get(device, name.as_ptr()), name)? }
                }};
            }
            let mut g = Self {
                begin_rendering: look!(c"vkCmdBeginRenderingKHR"),
                end_rendering: look!(c"vkCmdEndRenderingKHR"),
                clear_attachments: look!(c"vkCmdClearAttachments"),
                create_view: look!(c"vkCreateImageView"),
                destroy_view: look!(c"vkDestroyImageView"),
                create_shader: look!(c"vkCreateShaderModule"),
                destroy_shader: look!(c"vkDestroyShaderModule"),
                create_layout: look!(c"vkCreatePipelineLayout"),
                destroy_layout: look!(c"vkDestroyPipelineLayout"),
                create_pipelines: look!(c"vkCreateGraphicsPipelines"),
                destroy_pipeline: look!(c"vkDestroyPipeline"),
                bind_pipeline: look!(c"vkCmdBindPipeline"),
                set_viewport: look!(c"vkCmdSetViewport"),
                set_scissor: look!(c"vkCmdSetScissor"),
                push_constants: look!(c"vkCmdPushConstants"),
                set_stencil_ref: look!(c"vkCmdSetStencilReference"),
                draw: look!(c"vkCmdDraw"),
                vs: 0,
                ps: 0,
                layout: 0,
            };
            g.vs = g.shader(device, TRI_VS)?;
            g.ps = match g.shader(device, TRI_PS) {
                Ok(m) => m,
                Err(e) => {
                    // SAFETY: `vs` was just created on the live device.
                    unsafe { (g.destroy_shader)(device, g.vs, null()) };
                    return Err(e);
                }
            };
            let range = VkPushConstantRange {
                stageFlags: PUSH_STAGES,
                offset: 0,
                size: PUSH_BYTES,
            };
            let info = VkPipelineLayoutCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
                pNext: null(),
                flags: 0,
                setLayoutCount: 0,
                pSetLayouts: null(),
                pushConstantRangeCount: 1,
                pPushConstantRanges: &range,
            };
            // SAFETY: valid layout create info on the live device.
            let r = unsafe { (g.create_layout)(device, &info, null(), &mut g.layout) };
            if let Err(e) = ok(r, "vkCreatePipelineLayout") {
                // SAFETY: `vs` and `ps` were created on the live device.
                unsafe {
                    (g.destroy_shader)(device, g.ps, null());
                    (g.destroy_shader)(device, g.vs, null());
                }
                return Err(e);
            }
            Ok(g)
        }

        fn shader(&self, device: VkDevice, spv: &[u8]) -> Result<VkShaderModule, String> {
            let code = words(spv);
            let info = VkShaderModuleCreateInfo {
                sType: VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                codeSize: code.len() * 4,
                pCode: code.as_ptr(),
            };
            let mut module = 0;
            // SAFETY: valid SPIR-V words on the live device.
            let r = unsafe { (self.create_shader)(device, &info, null(), &mut module) };
            ok(r, "vkCreateShaderModule").map(|()| module)
        }

        pub(crate) fn view(
            &self,
            device: VkDevice,
            image: Image,
            aspect: VkImageAspectFlags,
        ) -> Result<VkImageView, String> {
            let info = VkImageViewCreateInfo {
                sType: VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                pNext: null(),
                flags: 0,
                image: image.handle,
                viewType: VK_IMAGE_VIEW_TYPE_2D,
                format: image.desc.format,
                components: VkComponentMapping {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 0,
                },
                subresourceRange: VkImageSubresourceRange {
                    aspectMask: aspect,
                    baseMipLevel: 0,
                    levelCount: 1,
                    baseArrayLayer: 0,
                    layerCount: 1,
                },
            };
            let mut view = 0;
            // SAFETY: `image` is live on `device` and the create info is valid.
            let r = unsafe { (self.create_view)(device, &info, null(), &mut view) };
            ok(r, "vkCreateImageView").map(|()| view)
        }

        pub(crate) fn pipeline(
            &self,
            device: VkDevice,
            d: &PipelineDesc,
        ) -> Result<VkPipeline, String> {
            let stages = [
                VkPipelineShaderStageCreateInfo {
                    sType: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
                    pNext: null(),
                    flags: 0,
                    stage: VK_SHADER_STAGE_VERTEX_BIT,
                    module: self.vs,
                    pName: c"main".as_ptr(),
                    pSpecializationInfo: null(),
                },
                VkPipelineShaderStageCreateInfo {
                    sType: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
                    pNext: null(),
                    flags: 0,
                    stage: VK_SHADER_STAGE_FRAGMENT_BIT,
                    module: self.ps,
                    pName: c"main".as_ptr(),
                    pSpecializationInfo: null(),
                },
            ];
            let vi = VkPipelineVertexInputStateCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                vertexBindingDescriptionCount: 0,
                pVertexBindingDescriptions: null(),
                vertexAttributeDescriptionCount: 0,
                pVertexAttributeDescriptions: null(),
            };
            let ia = VkPipelineInputAssemblyStateCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                topology: VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
                primitiveRestartEnable: 0,
            };
            let vp = VkPipelineViewportStateCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                viewportCount: 1,
                pViewports: null(),
                scissorCount: 1,
                pScissors: null(),
            };
            let rs = VkPipelineRasterizationStateCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                depthClampEnable: 0,
                rasterizerDiscardEnable: 0,
                polygonMode: VK_POLYGON_MODE_FILL,
                cullMode: VK_CULL_MODE_NONE,
                frontFace: VK_FRONT_FACE_COUNTER_CLOCKWISE,
                depthBiasEnable: 0,
                depthBiasConstantFactor: 0.0,
                depthBiasClamp: 0.0,
                depthBiasSlopeFactor: 0.0,
                lineWidth: 1.0,
            };
            let ms = VkPipelineMultisampleStateCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                rasterizationSamples: d.samples,
                sampleShadingEnable: 0,
                minSampleShading: 0.0,
                pSampleMask: null(),
                alphaToCoverageEnable: 0,
                alphaToOneEnable: 0,
            };
            let ds = VkPipelineDepthStencilStateCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                depthTestEnable: u32::from(d.depth_test),
                depthWriteEnable: u32::from(d.depth_write),
                depthCompareOp: d.depth_compare,
                depthBoundsTestEnable: 0,
                stencilTestEnable: u32::from(d.stencil_test),
                front: d.front.vk(),
                back: d.back.vk(),
                minDepthBounds: 0.0,
                maxDepthBounds: 1.0,
            };
            let blend_att = VkPipelineColorBlendAttachmentState {
                blendEnable: 0,
                srcColorBlendFactor: 0,
                dstColorBlendFactor: 0,
                colorBlendOp: 0,
                srcAlphaBlendFactor: 0,
                dstAlphaBlendFactor: 0,
                alphaBlendOp: 0,
                colorWriteMask: if d.color_write { 0xf } else { 0 },
            };
            let has_color = d.color_format.is_some();
            let cb = VkPipelineColorBlendStateCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                logicOpEnable: 0,
                logicOp: 0,
                attachmentCount: u32::from(has_color),
                pAttachments: if has_color { &blend_att } else { null() },
                blendConstants: [0.0; 4],
            };
            let dyn_states = [
                VK_DYNAMIC_STATE_VIEWPORT,
                VK_DYNAMIC_STATE_SCISSOR,
                VK_DYNAMIC_STATE_STENCIL_REFERENCE,
            ];
            let dyn_info = VkPipelineDynamicStateCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                dynamicStateCount: dyn_states.len() as u32,
                pDynamicStates: dyn_states.as_ptr(),
            };
            let color_fmt = d.color_format.unwrap_or(VK_FORMAT_UNDEFINED);
            let rendering = VkPipelineRenderingCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO,
                pNext: null(),
                viewMask: 0,
                colorAttachmentCount: u32::from(has_color),
                pColorAttachmentFormats: if has_color { &color_fmt } else { null() },
                depthAttachmentFormat: d.depth_format,
                stencilAttachmentFormat: d.stencil_format,
            };
            let info = VkGraphicsPipelineCreateInfo {
                sType: VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                pNext: (&raw const rendering).cast(),
                flags: 0,
                stageCount: stages.len() as u32,
                pStages: stages.as_ptr(),
                pVertexInputState: &vi,
                pInputAssemblyState: &ia,
                pTessellationState: null(),
                pViewportState: &vp,
                pRasterizationState: &rs,
                pMultisampleState: &ms,
                pDepthStencilState: &ds,
                pColorBlendState: &cb,
                pDynamicState: &dyn_info,
                layout: self.layout,
                renderPass: 0,
                subpass: 0,
                basePipelineHandle: 0,
                basePipelineIndex: -1,
            };
            let mut pipe = 0;
            // SAFETY: all pipeline state structures live through the call on the live device.
            let r = unsafe { (self.create_pipelines)(device, 0, 1, &info, null(), &mut pipe) };
            ok(r, "vkCreateGraphicsPipelines").map(|()| pipe)
        }

        /// # Safety
        /// `cmd` is recording on the device this `Graphics` belongs to; all handles in `pass` are live.
        pub(crate) unsafe fn record(&self, cmd: VkCommandBuffer, pass: &RenderPass) {
            let color = pass.color.map(RenderAttachment::vk);
            let depth = pass.depth.map(RenderAttachment::vk);
            let stencil = pass.stencil.map(RenderAttachment::vk);
            let info = VkRenderingInfo {
                sType: VK_STRUCTURE_TYPE_RENDERING_INFO,
                pNext: null(),
                flags: 0,
                renderArea: pass.area,
                layerCount: 1,
                viewMask: 0,
                colorAttachmentCount: u32::from(color.is_some()),
                pColorAttachments: color.as_ref().map_or(null(), |a| a),
                pDepthAttachment: depth.as_ref().map_or(null(), |a| a),
                pStencilAttachment: stencil.as_ref().map_or(null(), |a| a),
            };
            let vp = VkViewport {
                x: pass.area.offset.x as f32,
                y: pass.area.offset.y as f32,
                width: pass.area.extent.width as f32,
                height: pass.area.extent.height as f32,
                minDepth: 0.0,
                maxDepth: 1.0,
            };
            // SAFETY: per the contract above; every struct lives through its command.
            unsafe {
                (self.begin_rendering)(cmd, &info);
                (self.set_viewport)(cmd, 0, 1, &vp);
                for op in &pass.ops {
                    self.record_op(cmd, op);
                }
                (self.end_rendering)(cmd);
            }
        }

        /// # Safety
        /// `cmd` is inside dynamic rendering on this device.
        unsafe fn record_op(&self, cmd: VkCommandBuffer, op: &RenderOp) {
            match op {
                RenderOp::Clear {
                    aspect,
                    color,
                    depth,
                    stencil,
                    rect,
                } => {
                    let mut atts = Vec::new();
                    if *aspect & VK_IMAGE_ASPECT_COLOR_BIT != 0 {
                        atts.push(VkClearAttachment {
                            aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
                            colorAttachment: 0,
                            clearValue: ClearVal::Color(*color).vk(),
                        });
                    }
                    let ds_mask =
                        *aspect & (VK_IMAGE_ASPECT_DEPTH_BIT | VK_IMAGE_ASPECT_STENCIL_BIT);
                    if ds_mask != 0 {
                        atts.push(VkClearAttachment {
                            aspectMask: ds_mask,
                            colorAttachment: 0,
                            clearValue: ClearVal::DepthStencil(*depth, *stencil).vk(),
                        });
                    }
                    let cr = VkClearRect {
                        rect: *rect,
                        baseArrayLayer: 0,
                        layerCount: 1,
                    };
                    // SAFETY: per the contract above; `atts` and `cr` live through the call.
                    unsafe {
                        (self.clear_attachments)(cmd, atts.len() as u32, atts.as_ptr(), 1, &cr);
                    }
                }
                RenderOp::Draw {
                    pipeline,
                    scissor,
                    stencil_ref,
                    push,
                } => {
                    // SAFETY: per the contract above; `pipeline` is live and `push` is 48 bytes.
                    unsafe {
                        (self.bind_pipeline)(cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, *pipeline);
                        (self.set_scissor)(cmd, 0, 1, scissor);
                        let faces = VK_STENCIL_FACE_FRONT_BIT | VK_STENCIL_FACE_BACK_BIT;
                        (self.set_stencil_ref)(cmd, faces, *stencil_ref);
                        (self.push_constants)(
                            cmd,
                            self.layout,
                            PUSH_STAGES,
                            0,
                            PUSH_BYTES,
                            push.as_ptr().cast(),
                        );
                        (self.draw)(cmd, 3, 1, 0, 0);
                    }
                }
            }
        }

        /// # Safety
        /// The device is idle and `pipe` belongs to it.
        pub(crate) unsafe fn destroy_pipeline(&self, device: VkDevice, pipe: VkPipeline) {
            // SAFETY: per the contract above.
            unsafe { (self.destroy_pipeline)(device, pipe, null()) };
        }

        /// # Safety
        /// The device is idle and `view` belongs to it.
        pub(crate) unsafe fn destroy_view(&self, device: VkDevice, view: VkImageView) {
            // SAFETY: per the contract above.
            unsafe { (self.destroy_view)(device, view, null()) };
        }

        /// # Safety
        /// The device is idle and no pipelines using this layout or shaders remain.
        pub(crate) unsafe fn destroy(&self, device: VkDevice) {
            // SAFETY: per the contract above.
            unsafe {
                (self.destroy_layout)(device, self.layout, null());
                (self.destroy_shader)(device, self.ps, null());
                (self.destroy_shader)(device, self.vs, null());
            }
        }
    }
}
