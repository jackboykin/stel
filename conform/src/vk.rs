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
    PFN_vkWaitForFences, PFN_vkWaitSemaphores, VK_ACCESS_HOST_READ_BIT,
    VK_ACCESS_TRANSFER_READ_BIT, VK_ACCESS_TRANSFER_WRITE_BIT, VK_BUFFER_USAGE_TRANSFER_DST_BIT,
    VK_BUFFER_USAGE_TRANSFER_SRC_BIT, VK_COMMAND_BUFFER_LEVEL_PRIMARY,
    VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
    VK_ERROR_FORMAT_NOT_SUPPORTED, VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME,
    VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME,
    VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT, VK_FILTER_NEAREST,
    VK_FORMAT_FEATURE_TRANSFER_DST_BIT, VK_FORMAT_FEATURE_TRANSFER_SRC_BIT,
    VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_ASPECT_STENCIL_BIT,
    VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT,
    VK_IMAGE_TILING_LINEAR, VK_IMAGE_USAGE_TRANSFER_DST_BIT, VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
    VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME, VK_KHR_IMAGE_FORMAT_LIST_EXTENSION_NAME,
    VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
    VK_PIPELINE_STAGE_HOST_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_QUEUE_COMPUTE_BIT,
    VK_QUEUE_FAMILY_IGNORED, VK_QUEUE_GRAPHICS_BIT, VK_QUEUE_TRANSFER_BIT, VK_SAMPLE_COUNT_1_BIT,
    VK_SEMAPHORE_TYPE_TIMELINE, VK_SEMAPHORE_WAIT_ANY_BIT, VK_SHARING_MODE_EXCLUSIVE,
    VK_STRUCTURE_TYPE_APPLICATION_INFO, VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
    VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
    VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
    VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
    VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_EXT,
    VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_IMAGE_CREATE_INFO, VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
    VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_2, VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
    VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_LIST_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_PROPERTIES_EXT,
    VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
    VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, VK_STRUCTURE_TYPE_MEMORY_BARRIER,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES,
    VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO,
    VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO, VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO,
    VK_STRUCTURE_TYPE_SUBMIT_INFO, VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO, VK_SUCCESS,
    VK_TIMEOUT, VkApplicationInfo, VkBuffer, VkBufferCopy, VkBufferCreateInfo, VkBufferImageCopy,
    VkClearColorValue, VkClearDepthStencilValue, VkCommandBuffer, VkCommandBufferAllocateInfo,
    VkCommandBufferBeginInfo, VkCommandPool, VkCommandPoolCreateInfo, VkDevice, VkDeviceCreateInfo,
    VkDeviceMemory, VkDeviceQueueCreateInfo, VkDrmFormatModifierPropertiesEXT,
    VkDrmFormatModifierPropertiesListEXT, VkExportMemoryAllocateInfo, VkExtensionProperties,
    VkExtent3D, VkExternalMemoryImageCreateInfo, VkFence, VkFenceCreateInfo, VkFormat,
    VkFormatFeatureFlags, VkFormatProperties, VkFormatProperties2, VkImage, VkImageAspectFlags,
    VkImageBlit, VkImageCopy, VkImageCreateInfo, VkImageDrmFormatModifierExplicitCreateInfoEXT,
    VkImageDrmFormatModifierListCreateInfoEXT, VkImageDrmFormatModifierPropertiesEXT,
    VkImageFormatProperties, VkImageMemoryBarrier, VkImageSubresource, VkImageSubresourceRange,
    VkImageTiling, VkImageType, VkInstance, VkInstanceCreateInfo, VkMemoryAllocateInfo,
    VkMemoryBarrier, VkMemoryRequirements, VkPhysicalDevice, VkPhysicalDeviceFeatures2,
    VkPhysicalDeviceMemoryProperties, VkPhysicalDeviceProperties,
    VkPhysicalDeviceTimelineSemaphoreFeatures, VkQueue, VkQueueFamilyProperties, VkResult,
    VkSemaphore, VkSemaphoreCreateInfo, VkSemaphoreSignalInfo, VkSemaphoreTypeCreateInfo,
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

pub(crate) struct Gpu {
    gipa: PFN_vkGetInstanceProcAddr,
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
    buffers: Vec<Buffer>,
    images: Vec<(Image, bool)>,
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
        ok(
            unsafe { negotiate(&mut version) },
            "negotiating the loader interface",
        )?;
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
            let (phys, family, host_memory) = made?;
            let made = Self::device(phys, family, &of);
            let (device, get_device, timelines, sharing) =
                made.inspect_err(|_| destroy_instance(instance, null()))?;
            let timelines = if timelines {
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
            let sharing = if sharing {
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
            let mut gpu = Gpu {
                gipa,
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
                buffers: Vec::new(),
                images: Vec::new(),
                semaphores: Vec::new(),
                fences: Vec::new(),
                recorded: Vec::new(),
            };
            gpu.queue_and_commands(family, get_device)?;
            Ok(gpu)
        }
    }

    /// # Safety
    /// `of` looks up the commands of the live `instance`.
    unsafe fn on(
        instance: VkInstance,
        of: &dyn Fn(&CStr) -> *const c_void,
    ) -> Result<(VkPhysicalDevice, u32, u32), String> {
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
            let mut props: Vec<VkQueueFamilyProperties> = vec![core::mem::zeroed(); count as usize];
            families(phys, &mut count, props.as_mut_ptr());
            // A graphics or compute queue transfers, whether it says so or not.
            let any = VK_QUEUE_GRAPHICS_BIT | VK_QUEUE_COMPUTE_BIT | VK_QUEUE_TRANSFER_BIT;
            let transfers = |p: &VkQueueFamilyProperties| p.queueFlags & any != 0;
            let family = props
                .iter()
                .position(transfers)
                .ok_or("no queue family transfers")?;
            let memory: PFN_vkGetPhysicalDeviceMemoryProperties = entry(
                of(c"vkGetPhysicalDeviceMemoryProperties"),
                c"vkGetPhysicalDeviceMemoryProperties",
            )?;
            let mut m: VkPhysicalDeviceMemoryProperties = core::mem::zeroed();
            memory(phys, &mut m);
            let want = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
            let types = &m.memoryTypes[..m.memoryTypeCount as usize];
            let host = types.iter().position(|t| t.propertyFlags & want == want);
            let host = host.ok_or("no memory type is host-visible and coherent")?;
            Ok((phys, family as u32, host as u32))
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
            let mut all: Vec<VkExtensionProperties> = vec![core::mem::zeroed(); n as usize];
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
            let mut p: VkPhysicalDeviceProperties = core::mem::zeroed();
            properties(phys, &mut p);
            if p.apiVersion < API_1_2 {
                return false;
            }
            let mut timeline = VkPhysicalDeviceTimelineSemaphoreFeatures {
                sType: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES,
                pNext: null_mut(),
                timelineSemaphore: 0,
            };
            let mut f: VkPhysicalDeviceFeatures2 = core::mem::zeroed();
            f.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2;
            f.pNext = (&raw mut timeline).cast();
            features(phys, &mut f);
            timeline.timelineSemaphore != 0
        }
    }

    /// # Safety
    /// `of` looks up the commands of the instance `phys` belongs to.
    unsafe fn device(
        phys: VkPhysicalDevice,
        family: u32,
        of: &dyn Fn(&CStr) -> *const c_void,
    ) -> Result<(VkDevice, PFN_vkGetDeviceProcAddr, bool, bool), String> {
        // SAFETY: the calls follow the API.
        unsafe {
            let create: PFN_vkCreateDevice = entry(of(c"vkCreateDevice"), c"vkCreateDevice")?;
            let get: PFN_vkGetDeviceProcAddr =
                entry(of(c"vkGetDeviceProcAddr"), c"vkGetDeviceProcAddr")?;
            let priority = 1.0f32;
            let queue = VkDeviceQueueCreateInfo {
                sType: VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                queueFamilyIndex: family,
                queueCount: 1,
                pQueuePriorities: &priority,
            };
            let timelines = Self::has_timelines(phys, of);
            let sharing = Self::offers(phys, of, &SHARING);
            let enabled: Vec<*const c_char> = match sharing {
                true => SHARING.iter().map(|n| n.as_ptr()).collect(),
                false => Vec::new(),
            };
            let timeline = VkPhysicalDeviceTimelineSemaphoreFeatures {
                sType: VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES,
                pNext: null_mut(),
                timelineSemaphore: 1,
            };
            let info = VkDeviceCreateInfo {
                sType: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
                pNext: if timelines {
                    (&raw const timeline).cast()
                } else {
                    null()
                },
                flags: 0,
                queueCreateInfoCount: 1,
                pQueueCreateInfos: &queue,
                enabledLayerCount: 0,
                ppEnabledLayerNames: null(),
                enabledExtensionCount: enabled.len() as u32,
                ppEnabledExtensionNames: enabled.as_ptr(),
                pEnabledFeatures: null(),
            };
            let mut device = null_mut();
            ok(create(phys, &info, null(), &mut device), "vkCreateDevice")?;
            Ok((device, get, timelines, sharing))
        }
    }

    /// # Safety
    /// `get` is the live device's `vkGetDeviceProcAddr`.
    unsafe fn queue_and_commands(
        &mut self,
        family: u32,
        get: PFN_vkGetDeviceProcAddr,
    ) -> Result<(), String> {
        // SAFETY: the calls follow the API, on the device just made.
        unsafe {
            let of = |name: &CStr| get(self.device, name.as_ptr());
            let get_queue: PFN_vkGetDeviceQueue =
                entry(of(c"vkGetDeviceQueue"), c"vkGetDeviceQueue")?;
            get_queue(self.device, family, 0, &mut self.queue);
            let create_pool: PFN_vkCreateCommandPool =
                entry(of(c"vkCreateCommandPool"), c"vkCreateCommandPool")?;
            let info = VkCommandPoolCreateInfo {
                sType: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
                pNext: null(),
                flags: VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
                queueFamilyIndex: family,
            };
            ok(
                create_pool(self.device, &info, null(), &mut self.pool),
                "vkCreateCommandPool",
            )?;
            self.cmd = self.command_buffer()?;
            self.fence = self.new_fence()?;
            Ok(())
        }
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

    fn command_buffer(&self) -> Result<VkCommandBuffer, String> {
        let info = VkCommandBufferAllocateInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
            pNext: null(),
            commandPool: self.pool,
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
        let cmd = self.command_buffer()?;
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
        let d = &self.d;
        let info = VkBufferCreateInfo {
            sType: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
            pNext: null(),
            flags: 0,
            size: bytes as u64,
            usage: VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT,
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
            let mut need: VkMemoryRequirements = core::mem::zeroed();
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
            let mut f: VkFormatProperties = core::mem::zeroed();
            (self.format_properties)(self.phys, format, &mut f);
            f.optimalTilingFeatures
        }
    }

    pub(crate) fn limits(&self, d: &ImageDesc) -> Result<Limits, String> {
        let mut f: VkFormatProperties;
        let mut p: VkImageFormatProperties;
        // SAFETY: queries of the live physical device into plain structures.
        let r = unsafe {
            f = core::mem::zeroed();
            p = core::mem::zeroed();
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
        unsafe { self.make_image(d, null(), Memory::Own(null())) }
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
                formatProperties: core::mem::zeroed(),
            };
            (s.format_properties)(self.phys, format, &mut f);
            let mut out = vec![core::mem::zeroed(); list.drmFormatModifierCount as usize];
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
        unsafe { self.make_image(&d, (&raw const external).cast(), memory) }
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
            samples: VK_SAMPLE_COUNT_1_BIT,
            tiling: d.tiling,
            usage: IMAGE_USAGE,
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
            let mut need: VkMemoryRequirements = core::mem::zeroed();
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
            let made = (d2.allocate)(dev, &alloc, null(), &mut memory);
            if made != VK_SUCCESS {
                (d2.destroy_image)(dev, handle, null());
                return Err(format!(
                    "vkAllocateMemory of {}: VkResult {made}",
                    need.size
                ));
            }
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
            let mut l: VkSubresourceLayout = core::mem::zeroed();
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
                    let both = VK_ACCESS_TRANSFER_READ_BIT | VK_ACCESS_TRANSFER_WRITE_BIT;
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
        let d = &self.d;
        // SAFETY: the calls follow the API on the live device, with the
        // command buffer just recorded.
        unsafe {
            let submit = VkSubmitInfo {
                sType: VK_STRUCTURE_TYPE_SUBMIT_INFO,
                pNext: null(),
                waitSemaphoreCount: 0,
                pWaitSemaphores: null(),
                pWaitDstStageMask: null(),
                commandBufferCount: 1,
                pCommandBuffers: &self.cmd,
                signalSemaphoreCount: 0,
                pSignalSemaphores: null(),
            };
            ok(
                (d.submit)(self.queue, 1, &submit, self.fence),
                "vkQueueSubmit",
            )?;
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
                    dstAccessMask: VK_ACCESS_TRANSFER_READ_BIT | VK_ACCESS_TRANSFER_WRITE_BIT,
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
                VK_PIPELINE_STAGE_TRANSFER_BIT,
                VK_PIPELINE_STAGE_TRANSFER_BIT,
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
            srcAccessMask: VK_ACCESS_TRANSFER_WRITE_BIT,
            dstAccessMask: to,
        };
        let stage = if host {
            VK_PIPELINE_STAGE_HOST_BIT
        } else {
            VK_PIPELINE_STAGE_TRANSFER_BIT
        };
        let (none, zero) = (null(), 0);
        // SAFETY: one memory barrier, recorded into the recording buffer.
        unsafe {
            (self.d.barrier)(
                cmd,
                VK_PIPELINE_STAGE_TRANSFER_BIT,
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
            }
        }
    }

    pub(crate) fn reset(&mut self) -> Result<(), String> {
        let d = &self.d;
        // SAFETY: the device is idle when the buffers and memory go.
        unsafe {
            let idle = (d.wait_idle)(self.device);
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
            (d.destroy_fence)(self.device, self.fence, null());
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
}

pub(crate) mod video {
    use core::ffi::{CStr, c_void};
    use core::ptr::{null, null_mut};

    use stel_vk_defs::{
        PFN_vkAllocateCommandBuffers, PFN_vkAllocateMemory, PFN_vkBeginCommandBuffer,
        PFN_vkBindBufferMemory, PFN_vkBindImageMemory, PFN_vkBindVideoSessionMemoryKHR,
        PFN_vkCmdBeginVideoCodingKHR, PFN_vkCmdControlVideoCodingKHR, PFN_vkCmdDecodeVideoKHR,
        PFN_vkCmdEndVideoCodingKHR, PFN_vkCreateBuffer, PFN_vkCreateCommandPool,
        PFN_vkCreateDevice, PFN_vkCreateFence, PFN_vkCreateImage, PFN_vkCreateImageView,
        PFN_vkCreateVideoSessionKHR, PFN_vkCreateVideoSessionParametersKHR, PFN_vkDestroyBuffer,
        PFN_vkDestroyDevice, PFN_vkDestroyVideoSessionParametersKHR, PFN_vkDeviceWaitIdle,
        PFN_vkEndCommandBuffer, PFN_vkGetBufferMemoryRequirements, PFN_vkGetDeviceProcAddr,
        PFN_vkGetDeviceQueue, PFN_vkGetImageMemoryRequirements, PFN_vkGetImageSubresourceLayout,
        PFN_vkGetPhysicalDeviceQueueFamilyProperties, PFN_vkGetVideoSessionMemoryRequirementsKHR,
        PFN_vkMapMemory, PFN_vkQueueSubmit, PFN_vkResetCommandBuffer, PFN_vkResetFences,
        PFN_vkWaitForFences, StdVideoDecodeH264PictureInfo, StdVideoDecodeH264ReferenceInfo,
        StdVideoH264PictureParameterSet, StdVideoH264ScalingLists,
        StdVideoH264SequenceParameterSet, VK_BUFFER_USAGE_VIDEO_DECODE_SRC_BIT_KHR,
        VK_COMMAND_BUFFER_LEVEL_PRIMARY, VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
        VK_FORMAT_G8_B8R8_2PLANE_420_UNORM, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_PLANE_0_BIT,
        VK_IMAGE_ASPECT_PLANE_1_BIT, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_TILING_LINEAR,
        VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_2D, VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR,
        VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR, VK_IMAGE_VIEW_TYPE_2D,
        VK_KHR_VIDEO_DECODE_H264_EXTENSION_NAME, VK_KHR_VIDEO_DECODE_QUEUE_EXTENSION_NAME,
        VK_KHR_VIDEO_QUEUE_EXTENSION_NAME, VK_QUEUE_VIDEO_DECODE_BIT_KHR, VK_SAMPLE_COUNT_1_BIT,
        VK_SHARING_MODE_EXCLUSIVE, VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_EXTENSION_NAME,
        VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_SPEC_VERSION,
        VK_STRUCTURE_TYPE_BIND_VIDEO_SESSION_MEMORY_INFO_KHR, VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
        VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
        VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
        VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
        VK_STRUCTURE_TYPE_FENCE_CREATE_INFO, VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
        VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
        VK_STRUCTURE_TYPE_SUBMIT_INFO, VK_STRUCTURE_TYPE_VIDEO_BEGIN_CODING_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_CODING_CONTROL_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_DPB_SLOT_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PICTURE_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PROFILE_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_ADD_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_SESSION_PARAMETERS_CREATE_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_DECODE_INFO_KHR, VK_STRUCTURE_TYPE_VIDEO_END_CODING_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_PICTURE_RESOURCE_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_PROFILE_INFO_KHR, VK_STRUCTURE_TYPE_VIDEO_PROFILE_LIST_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_REFERENCE_SLOT_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_SESSION_CREATE_INFO_KHR,
        VK_STRUCTURE_TYPE_VIDEO_SESSION_MEMORY_REQUIREMENTS_KHR,
        VK_STRUCTURE_TYPE_VIDEO_SESSION_PARAMETERS_CREATE_INFO_KHR,
        VK_VIDEO_CHROMA_SUBSAMPLING_420_BIT_KHR, VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR,
        VK_VIDEO_CODING_CONTROL_RESET_BIT_KHR, VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR,
        VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR,
        VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR, VkBindVideoSessionMemoryInfoKHR,
        VkBuffer, VkBufferCreateInfo, VkCommandBuffer, VkCommandBufferAllocateInfo,
        VkCommandBufferBeginInfo, VkCommandPool, VkCommandPoolCreateInfo, VkComponentMapping,
        VkDevice, VkDeviceCreateInfo, VkDeviceMemory, VkDeviceQueueCreateInfo,
        VkExtensionProperties, VkExtent2D, VkExtent3D, VkFence, VkFenceCreateInfo, VkImage,
        VkImageCreateInfo, VkImageSubresource, VkImageSubresourceRange, VkImageTiling,
        VkImageUsageFlags, VkImageView, VkImageViewCreateInfo, VkMemoryAllocateInfo,
        VkMemoryRequirements, VkOffset2D, VkPhysicalDevice, VkQueue, VkQueueFamilyProperties,
        VkSubmitInfo, VkSubresourceLayout, VkVideoBeginCodingInfoKHR, VkVideoCodingControlInfoKHR,
        VkVideoDecodeH264DpbSlotInfoKHR, VkVideoDecodeH264PictureInfoKHR,
        VkVideoDecodeH264ProfileInfoKHR, VkVideoDecodeH264SessionParametersAddInfoKHR,
        VkVideoDecodeH264SessionParametersCreateInfoKHR, VkVideoDecodeInfoKHR,
        VkVideoEndCodingInfoKHR, VkVideoPictureResourceInfoKHR, VkVideoProfileInfoKHR,
        VkVideoProfileListInfoKHR, VkVideoReferenceSlotInfoKHR, VkVideoSessionCreateInfoKHR,
        VkVideoSessionKHR, VkVideoSessionMemoryRequirementsKHR,
        VkVideoSessionParametersCreateInfoKHR, VkVideoSessionParametersKHR,
    };

    use super::{Gpu, WAIT_NS, entry, ok};

    pub(crate) const SLOTS: usize = 17;

    struct Commands {
        destroy_device: PFN_vkDestroyDevice,
        wait_idle: PFN_vkDeviceWaitIdle,
        allocate: PFN_vkAllocateMemory,
        map: PFN_vkMapMemory,
        create_buffer: PFN_vkCreateBuffer,
        destroy_buffer: PFN_vkDestroyBuffer,
        buffer_requirements: PFN_vkGetBufferMemoryRequirements,
        bind_buffer: PFN_vkBindBufferMemory,
        create_image: PFN_vkCreateImage,
        image_requirements: PFN_vkGetImageMemoryRequirements,
        bind_image: PFN_vkBindImageMemory,
        create_view: PFN_vkCreateImageView,
        subresource_layout: PFN_vkGetImageSubresourceLayout,
        begin: PFN_vkBeginCommandBuffer,
        end: PFN_vkEndCommandBuffer,
        reset: PFN_vkResetCommandBuffer,
        submit: PFN_vkQueueSubmit,
        wait: PFN_vkWaitForFences,
        reset_fences: PFN_vkResetFences,
        create_parameters: PFN_vkCreateVideoSessionParametersKHR,
        destroy_parameters: PFN_vkDestroyVideoSessionParametersKHR,
        begin_coding: PFN_vkCmdBeginVideoCodingKHR,
        control: PFN_vkCmdControlVideoCodingKHR,
        decode: PFN_vkCmdDecodeVideoKHR,
        end_coding: PFN_vkCmdEndVideoCodingKHR,
    }

    struct Slot {
        reference: VkImageView,
        output: (VkImage, VkImageView, *mut u8),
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

    pub(crate) struct Nv12 {
        pub(crate) bytes: Vec<u8>,
        pub(crate) luma: (usize, usize),
        pub(crate) chroma: (usize, usize),
    }

    pub(crate) struct Video {
        device: VkDevice,
        queue: VkQueue,
        cmd: VkCommandBuffer,
        fence: VkFence,
        f: Commands,
        host_memory: u32,
        profile: Box<Profile>,
        session: VkVideoSessionKHR,
        extent: VkExtent2D,
        slots: Vec<Slot>,
        bitstream: Option<(VkBuffer, *mut u8, usize)>,
        reset: bool,
    }

    impl Drop for Video {
        fn drop(&mut self) {
            // SAFETY: the live device, idle before it is destroyed.
            unsafe {
                (self.f.wait_idle)(self.device);
                (self.f.destroy_device)(self.device, null());
            }
        }
    }

    impl Gpu {
        pub(crate) fn video(
            &self,
            profile_idc: i32,
            interlaced: bool,
            extent: (u32, u32),
        ) -> Result<Option<Video>, String> {
            // SAFETY: the calls follow the API on the gpu's live instance.
            unsafe {
                let of = |name: &CStr| (self.gipa)(self.instance, name.as_ptr());
                let families: PFN_vkGetPhysicalDeviceQueueFamilyProperties = entry(
                    of(c"vkGetPhysicalDeviceQueueFamilyProperties"),
                    c"vkGetPhysicalDeviceQueueFamilyProperties",
                )?;
                let mut count = 0u32;
                families(self.phys, &mut count, null_mut());
                let mut props: Vec<VkQueueFamilyProperties> =
                    vec![core::mem::zeroed(); count as usize];
                families(self.phys, &mut count, props.as_mut_ptr());
                let decodes =
                    |p: &VkQueueFamilyProperties| p.queueFlags & VK_QUEUE_VIDEO_DECODE_BIT_KHR != 0;
                let Some(family) = props.iter().position(decodes) else {
                    return Ok(None);
                };
                let (device, get) = video_device(self.phys, family as u32, &of)?;
                let made = Video::make(
                    device,
                    get,
                    family as u32,
                    self.host_memory,
                    (profile_idc, interlaced),
                    extent,
                );
                if made.is_err() {
                    let name = c"vkDestroyDevice";
                    if let Ok(destroy) =
                        entry::<PFN_vkDestroyDevice>(get(device, name.as_ptr()), name)
                    {
                        destroy(device, null());
                    }
                }
                made.map(Some)
            }
        }
    }

    /// # Safety
    /// `of` looks up the commands of the instance `phys` belongs to.
    unsafe fn video_device(
        phys: VkPhysicalDevice,
        family: u32,
        of: &dyn Fn(&CStr) -> *const c_void,
    ) -> Result<(VkDevice, PFN_vkGetDeviceProcAddr), String> {
        // SAFETY: the calls follow the API.
        unsafe {
            let create: PFN_vkCreateDevice = entry(of(c"vkCreateDevice"), c"vkCreateDevice")?;
            let get: PFN_vkGetDeviceProcAddr =
                entry(of(c"vkGetDeviceProcAddr"), c"vkGetDeviceProcAddr")?;
            let priority = 1.0f32;
            let queue = VkDeviceQueueCreateInfo {
                sType: VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                queueFamilyIndex: family,
                queueCount: 1,
                pQueuePriorities: &priority,
            };
            let extensions = [
                VK_KHR_VIDEO_QUEUE_EXTENSION_NAME.as_ptr(),
                VK_KHR_VIDEO_DECODE_QUEUE_EXTENSION_NAME.as_ptr(),
                VK_KHR_VIDEO_DECODE_H264_EXTENSION_NAME.as_ptr(),
            ];
            let info = VkDeviceCreateInfo {
                sType: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                queueCreateInfoCount: 1,
                pQueueCreateInfos: &queue,
                enabledLayerCount: 0,
                ppEnabledLayerNames: null(),
                enabledExtensionCount: extensions.len() as u32,
                ppEnabledExtensionNames: extensions.as_ptr(),
                pEnabledFeatures: null(),
            };
            let mut device = null_mut();
            ok(create(phys, &info, null(), &mut device), "vkCreateDevice")?;
            Ok((device, get))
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
                allocate: look!(c"vkAllocateMemory"),
                map: look!(c"vkMapMemory"),
                create_buffer: look!(c"vkCreateBuffer"),
                destroy_buffer: look!(c"vkDestroyBuffer"),
                buffer_requirements: look!(c"vkGetBufferMemoryRequirements"),
                bind_buffer: look!(c"vkBindBufferMemory"),
                create_image: look!(c"vkCreateImage"),
                image_requirements: look!(c"vkGetImageMemoryRequirements"),
                bind_image: look!(c"vkBindImageMemory"),
                create_view: look!(c"vkCreateImageView"),
                subresource_layout: look!(c"vkGetImageSubresourceLayout"),
                begin: look!(c"vkBeginCommandBuffer"),
                end: look!(c"vkEndCommandBuffer"),
                reset: look!(c"vkResetCommandBuffer"),
                submit: look!(c"vkQueueSubmit"),
                wait: look!(c"vkWaitForFences"),
                reset_fences: look!(c"vkResetFences"),
                create_parameters: look!(c"vkCreateVideoSessionParametersKHR"),
                destroy_parameters: look!(c"vkDestroyVideoSessionParametersKHR"),
                begin_coding: look!(c"vkCmdBeginVideoCodingKHR"),
                control: look!(c"vkCmdControlVideoCodingKHR"),
                decode: look!(c"vkCmdDecodeVideoKHR"),
                end_coding: look!(c"vkCmdEndVideoCodingKHR"),
            })
        }
    }

    fn std_header() -> VkExtensionProperties {
        let mut name = [0; 256];
        let bytes = VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_EXTENSION_NAME.to_bytes();
        for (to, &from) in name.iter_mut().zip(bytes) {
            *to = from as core::ffi::c_char;
        }
        VkExtensionProperties {
            extensionName: name,
            specVersion: VK_STD_VULKAN_VIDEO_CODEC_H264_DECODE_SPEC_VERSION,
        }
    }

    impl Video {
        /// # Safety
        /// `get` is the live `device`'s `vkGetDeviceProcAddr`; `family` its
        /// video decode family; `host_memory` a host-visible memory type.
        unsafe fn make(
            device: VkDevice,
            get: PFN_vkGetDeviceProcAddr,
            family: u32,
            host_memory: u32,
            (profile_idc, interlaced): (i32, bool),
            (width, height): (u32, u32),
        ) -> Result<Video, String> {
            // SAFETY: the calls follow the API on the device just made.
            unsafe {
                let f = Commands::of(device, get)?;
                let of = |name: &CStr| get(device, name.as_ptr());
                let get_queue: PFN_vkGetDeviceQueue =
                    entry(of(c"vkGetDeviceQueue"), c"vkGetDeviceQueue")?;
                let mut queue = null_mut();
                get_queue(device, family, 0, &mut queue);
                let create_pool: PFN_vkCreateCommandPool =
                    entry(of(c"vkCreateCommandPool"), c"vkCreateCommandPool")?;
                let info = VkCommandPoolCreateInfo {
                    sType: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
                    pNext: null(),
                    flags: VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
                    queueFamilyIndex: family,
                };
                let mut pool: VkCommandPool = 0;
                ok(
                    create_pool(device, &info, null(), &mut pool),
                    "vkCreateCommandPool",
                )?;
                let allocate: PFN_vkAllocateCommandBuffers =
                    entry(of(c"vkAllocateCommandBuffers"), c"vkAllocateCommandBuffers")?;
                let info = VkCommandBufferAllocateInfo {
                    sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
                    pNext: null(),
                    commandPool: pool,
                    level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
                    commandBufferCount: 1,
                };
                let mut cmd = null_mut();
                ok(
                    allocate(device, &info, &mut cmd),
                    "vkAllocateCommandBuffers",
                )?;
                let create_fence: PFN_vkCreateFence =
                    entry(of(c"vkCreateFence"), c"vkCreateFence")?;
                let info = VkFenceCreateInfo {
                    sType: VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
                    pNext: null(),
                    flags: 0,
                };
                let mut fence = 0;
                ok(
                    create_fence(device, &info, null(), &mut fence),
                    "vkCreateFence",
                )?;

                let mut profile = Box::new(Profile {
                    h264: VkVideoDecodeH264ProfileInfoKHR {
                        sType: VK_STRUCTURE_TYPE_VIDEO_DECODE_H264_PROFILE_INFO_KHR,
                        pNext: null(),
                        stdProfileIdc: profile_idc,
                        pictureLayout: if interlaced {
                            VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_INTERLACED_INTERLEAVED_LINES_BIT_KHR
                        } else {
                            VK_VIDEO_DECODE_H264_PICTURE_LAYOUT_PROGRESSIVE_KHR
                        },
                    },
                    profile: VkVideoProfileInfoKHR {
                        sType: VK_STRUCTURE_TYPE_VIDEO_PROFILE_INFO_KHR,
                        pNext: null(),
                        videoCodecOperation: VK_VIDEO_CODEC_OPERATION_DECODE_H264_BIT_KHR,
                        chromaSubsampling: VK_VIDEO_CHROMA_SUBSAMPLING_420_BIT_KHR,
                        lumaBitDepth: VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR,
                        chromaBitDepth: VK_VIDEO_COMPONENT_BIT_DEPTH_8_BIT_KHR,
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

                let extent = VkExtent2D { width, height };
                let header = std_header();
                let nv12 = VK_FORMAT_G8_B8R8_2PLANE_420_UNORM;
                let info = VkVideoSessionCreateInfoKHR {
                    sType: VK_STRUCTURE_TYPE_VIDEO_SESSION_CREATE_INFO_KHR,
                    pNext: null(),
                    queueFamilyIndex: family,
                    flags: 0,
                    pVideoProfile: &profile.profile,
                    pictureFormat: nv12,
                    maxCodedExtent: extent,
                    referencePictureFormat: nv12,
                    maxDpbSlots: SLOTS as u32,
                    maxActiveReferencePictures: SLOTS as u32 - 1,
                    pStdHeaderVersion: &header,
                };
                let create: PFN_vkCreateVideoSessionKHR =
                    entry(of(c"vkCreateVideoSessionKHR"), c"vkCreateVideoSessionKHR")?;
                let mut session = 0;
                ok(
                    create(device, &info, null(), &mut session),
                    "vkCreateVideoSessionKHR",
                )?;
                let mut video = Video {
                    device,
                    queue,
                    cmd,
                    fence,
                    f,
                    host_memory,
                    profile,
                    session,
                    extent,
                    slots: Vec::new(),
                    bitstream: None,
                    reset: false,
                };
                video.bind_session(get)?;
                for _ in 0..SLOTS {
                    let reference = video
                        .picture(
                            VK_IMAGE_TILING_OPTIMAL,
                            VK_IMAGE_USAGE_VIDEO_DECODE_DPB_BIT_KHR,
                        )?
                        .1;
                    let output = video.picture(
                        VK_IMAGE_TILING_LINEAR,
                        VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR,
                    )?;
                    video.slots.push(Slot { reference, output });
                }
                Ok(video)
            }
        }

        fn memory(&self, r: &VkMemoryRequirements) -> Result<VkDeviceMemory, String> {
            let host = 1 << self.host_memory;
            let index = if r.memoryTypeBits & host != 0 {
                self.host_memory
            } else {
                r.memoryTypeBits.trailing_zeros()
            };
            let info = VkMemoryAllocateInfo {
                sType: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
                pNext: null(),
                allocationSize: r.size,
                memoryTypeIndex: index,
            };
            let mut memory = 0;
            // SAFETY: the call follows the API on the live device.
            let r = unsafe { (self.f.allocate)(self.device, &info, null(), &mut memory) };
            ok(r, "vkAllocateMemory").map(|()| memory)
        }

        fn mapped(&self, memory: VkDeviceMemory, bytes: u64) -> Result<*mut u8, String> {
            let mut at = null_mut();
            // SAFETY: the call follows the API on the live device's memory.
            let r = unsafe { (self.f.map)(self.device, memory, 0, bytes, 0, &mut at) };
            ok(r, "vkMapMemory").map(|()| at.cast())
        }

        /// # Safety
        /// `get` is the live device's `vkGetDeviceProcAddr`.
        unsafe fn bind_session(&self, get: PFN_vkGetDeviceProcAddr) -> Result<(), String> {
            // SAFETY: the calls follow the API on the live session.
            unsafe {
                let of = |name: &CStr| get(self.device, name.as_ptr());
                let name = c"vkGetVideoSessionMemoryRequirementsKHR";
                let requirements: PFN_vkGetVideoSessionMemoryRequirementsKHR =
                    entry(of(name), name)?;
                let name = c"vkBindVideoSessionMemoryKHR";
                let bind: PFN_vkBindVideoSessionMemoryKHR = entry(of(name), name)?;
                let mut count = 0;
                let r = requirements(self.device, self.session, &mut count, null_mut());
                ok(r, "vkGetVideoSessionMemoryRequirementsKHR")?;
                let mut all: Vec<VkVideoSessionMemoryRequirementsKHR> = (0..count)
                    .map(|_| VkVideoSessionMemoryRequirementsKHR {
                        sType: VK_STRUCTURE_TYPE_VIDEO_SESSION_MEMORY_REQUIREMENTS_KHR,
                        pNext: null_mut(),
                        memoryBindIndex: 0,
                        memoryRequirements: core::mem::zeroed(),
                    })
                    .collect();
                let r = requirements(self.device, self.session, &mut count, all.as_mut_ptr());
                ok(r, "vkGetVideoSessionMemoryRequirementsKHR")?;
                let binds = all
                    .iter()
                    .map(|m| {
                        Ok(VkBindVideoSessionMemoryInfoKHR {
                            sType: VK_STRUCTURE_TYPE_BIND_VIDEO_SESSION_MEMORY_INFO_KHR,
                            pNext: null(),
                            memoryBindIndex: m.memoryBindIndex,
                            memory: self.memory(&m.memoryRequirements)?,
                            memoryOffset: 0,
                            memorySize: m.memoryRequirements.size,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let r = bind(
                    self.device,
                    self.session,
                    binds.len() as u32,
                    binds.as_ptr(),
                );
                ok(r, "vkBindVideoSessionMemoryKHR")
            }
        }

        fn picture(
            &self,
            tiling: VkImageTiling,
            usage: VkImageUsageFlags,
        ) -> Result<(VkImage, VkImageView, *mut u8), String> {
            let info = VkImageCreateInfo {
                sType: VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
                pNext: (&raw const self.profile.list).cast(),
                flags: 0,
                imageType: VK_IMAGE_TYPE_2D,
                format: VK_FORMAT_G8_B8R8_2PLANE_420_UNORM,
                extent: VkExtent3D {
                    width: self.extent.width,
                    height: self.extent.height,
                    depth: 1,
                },
                mipLevels: 1,
                arrayLayers: 1,
                samples: VK_SAMPLE_COUNT_1_BIT,
                tiling,
                usage,
                sharingMode: VK_SHARING_MODE_EXCLUSIVE,
                queueFamilyIndexCount: 0,
                pQueueFamilyIndices: null(),
                initialLayout: VK_IMAGE_LAYOUT_UNDEFINED,
            };
            // SAFETY: the calls follow the API on the live device.
            unsafe {
                let mut image = 0;
                let r = (self.f.create_image)(self.device, &info, null(), &mut image);
                ok(r, "vkCreateImage")?;
                let mut req: VkMemoryRequirements = core::mem::zeroed();
                (self.f.image_requirements)(self.device, image, &mut req);
                let memory = self.memory(&req)?;
                ok(
                    (self.f.bind_image)(self.device, image, memory, 0),
                    "vkBindImageMemory",
                )?;
                let at = self.mapped(memory, req.size)?;
                let identity = 0;
                let info = VkImageViewCreateInfo {
                    sType: VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                    pNext: null(),
                    flags: 0,
                    image,
                    viewType: VK_IMAGE_VIEW_TYPE_2D,
                    format: VK_FORMAT_G8_B8R8_2PLANE_420_UNORM,
                    components: VkComponentMapping {
                        r: identity,
                        g: identity,
                        b: identity,
                        a: identity,
                    },
                    subresourceRange: VkImageSubresourceRange {
                        aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
                        baseMipLevel: 0,
                        levelCount: 1,
                        baseArrayLayer: 0,
                        layerCount: 1,
                    },
                };
                let mut view = 0;
                let r = (self.f.create_view)(self.device, &info, null(), &mut view);
                ok(r, "vkCreateImageView")?;
                Ok((image, view, at))
            }
        }

        fn bitstream(&mut self, bytes: usize) -> Result<(VkBuffer, *mut u8), String> {
            if let Some((b, at, held)) = self.bitstream
                && held >= bytes
            {
                return Ok((b, at));
            }
            let bytes = bytes.next_power_of_two().max(1 << 20);
            let info = VkBufferCreateInfo {
                sType: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
                pNext: (&raw const self.profile.list).cast(),
                flags: 0,
                size: bytes as u64,
                usage: VK_BUFFER_USAGE_VIDEO_DECODE_SRC_BIT_KHR,
                sharingMode: VK_SHARING_MODE_EXCLUSIVE,
                queueFamilyIndexCount: 0,
                pQueueFamilyIndices: null(),
            };
            // SAFETY: the calls follow the API on the live device; the old
            // buffer's work has ended.
            unsafe {
                if let Some((old, ..)) = self.bitstream.take() {
                    (self.f.destroy_buffer)(self.device, old, null());
                }
                let mut buffer = 0;
                let r = (self.f.create_buffer)(self.device, &info, null(), &mut buffer);
                ok(r, "vkCreateBuffer")?;
                let mut req: VkMemoryRequirements = core::mem::zeroed();
                (self.f.buffer_requirements)(self.device, buffer, &mut req);
                let memory = self.memory(&req)?;
                ok(
                    (self.f.bind_buffer)(self.device, buffer, memory, 0),
                    "vkBindBufferMemory",
                )?;
                let at = self.mapped(memory, req.size)?;
                self.bitstream = Some((buffer, at, bytes));
                Ok((buffer, at))
            }
        }

        pub(crate) fn decode(&mut self, d: &Decode<'_>) -> Result<(), String> {
            let range = d.slices.len().next_multiple_of(256);
            let (buffer, at) = self.bitstream(range)?;
            // SAFETY: the mapped buffer holds `range` bytes, which no work
            // reads now.
            unsafe {
                core::ptr::copy_nonoverlapping(d.slices.as_ptr(), at, d.slices.len());
                core::ptr::write_bytes(at.add(d.slices.len()), 0, range - d.slices.len());
            }
            let parameters = self.parameters(d.sets)?;
            let recorded = self.record(d, buffer, range as u64, parameters);
            let ran = recorded.and_then(|()| self.run());
            // SAFETY: the parameters' work has ended or never began.
            unsafe { (self.f.destroy_parameters)(self.device, parameters, null()) };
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
            let r =
                unsafe { (self.f.create_parameters)(self.device, &info, null(), &mut parameters) };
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
            buffer: VkBuffer,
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
                srcBuffer: buffer,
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
            // SAFETY: the calls follow the API on the live command buffer,
            // whose last work has ended; every structure outlives them.
            unsafe {
                ok((self.f.reset)(self.cmd, 0), "vkResetCommandBuffer")?;
                ok((self.f.begin)(self.cmd, &info), "vkBeginCommandBuffer")?;
                (self.f.begin_coding)(self.cmd, &begin);
                if !self.reset {
                    (self.f.control)(self.cmd, &control);
                    self.reset = true;
                }
                (self.f.decode)(self.cmd, &decode);
                (self.f.end_coding)(self.cmd, &end);
                ok((self.f.end)(self.cmd), "vkEndCommandBuffer")
            }
        }

        fn run(&self) -> Result<(), String> {
            let submit = VkSubmitInfo {
                sType: VK_STRUCTURE_TYPE_SUBMIT_INFO,
                pNext: null(),
                waitSemaphoreCount: 0,
                pWaitSemaphores: null(),
                pWaitDstStageMask: null(),
                commandBufferCount: 1,
                pCommandBuffers: &self.cmd,
                signalSemaphoreCount: 0,
                pSignalSemaphores: null(),
            };
            // SAFETY: the calls follow the API on the live queue and fence.
            unsafe {
                ok(
                    (self.f.submit)(self.queue, 1, &submit, self.fence),
                    "vkQueueSubmit",
                )?;
                ok(
                    (self.f.wait)(self.device, 1, &self.fence, 1, WAIT_NS),
                    "vkWaitForFences",
                )?;
                ok(
                    (self.f.reset_fences)(self.device, 1, &self.fence),
                    "vkResetFences",
                )
            }
        }

        pub(crate) fn output(&self, slot: u8) -> Nv12 {
            let (image, _, at) = self.slots[usize::from(slot)].output;
            let plane = |aspect| {
                let sub = VkImageSubresource {
                    aspectMask: aspect,
                    mipLevel: 0,
                    arrayLayer: 0,
                };
                // SAFETY: a query of the live linear image.
                unsafe {
                    let mut l: VkSubresourceLayout = core::mem::zeroed();
                    (self.f.subresource_layout)(self.device, image, &sub, &mut l);
                    l
                }
            };
            let (luma, chroma) = (
                plane(VK_IMAGE_ASPECT_PLANE_0_BIT),
                plane(VK_IMAGE_ASPECT_PLANE_1_BIT),
            );
            let bytes = (chroma.offset + chroma.size) as usize;
            // SAFETY: the mapped image holds its planes, which no work writes now.
            let bytes = unsafe { core::slice::from_raw_parts(at, bytes) }.to_vec();
            Nv12 {
                bytes,
                luma: (luma.offset as usize, luma.rowPitch as usize),
                chroma: (chroma.offset as usize, chroma.rowPitch as usize),
            }
        }
    }
}
