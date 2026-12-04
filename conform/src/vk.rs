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
    PFN_vkEndCommandBuffer, PFN_vkEnumeratePhysicalDevices, PFN_vkFreeCommandBuffers,
    PFN_vkFreeMemory, PFN_vkGetBufferMemoryRequirements, PFN_vkGetDeviceProcAddr,
    PFN_vkGetDeviceQueue, PFN_vkGetFenceStatus, PFN_vkGetImageMemoryRequirements,
    PFN_vkGetImageSubresourceLayout, PFN_vkGetInstanceProcAddr, PFN_vkGetPhysicalDeviceFeatures2,
    PFN_vkGetPhysicalDeviceFormatProperties, PFN_vkGetPhysicalDeviceImageFormatProperties,
    PFN_vkGetPhysicalDeviceMemoryProperties, PFN_vkGetPhysicalDeviceProperties,
    PFN_vkGetPhysicalDeviceQueueFamilyProperties, PFN_vkGetSemaphoreCounterValue, PFN_vkMapMemory,
    PFN_vkQueueSubmit, PFN_vkResetCommandBuffer, PFN_vkResetFences, PFN_vkSignalSemaphore,
    PFN_vkWaitForFences, PFN_vkWaitSemaphores, VK_ACCESS_HOST_READ_BIT,
    VK_ACCESS_TRANSFER_READ_BIT, VK_ACCESS_TRANSFER_WRITE_BIT, VK_BUFFER_USAGE_TRANSFER_DST_BIT,
    VK_BUFFER_USAGE_TRANSFER_SRC_BIT, VK_COMMAND_BUFFER_LEVEL_PRIMARY,
    VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
    VK_ERROR_FORMAT_NOT_SUPPORTED, VK_FILTER_NEAREST, VK_FORMAT_FEATURE_TRANSFER_DST_BIT,
    VK_FORMAT_FEATURE_TRANSFER_SRC_BIT, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT,
    VK_IMAGE_ASPECT_STENCIL_BIT, VK_IMAGE_LAYOUT_GENERAL, VK_IMAGE_LAYOUT_UNDEFINED,
    VK_IMAGE_TILING_LINEAR, VK_IMAGE_USAGE_TRANSFER_DST_BIT, VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
    VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
    VK_PIPELINE_STAGE_HOST_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_QUEUE_COMPUTE_BIT,
    VK_QUEUE_FAMILY_IGNORED, VK_QUEUE_GRAPHICS_BIT, VK_QUEUE_TRANSFER_BIT, VK_SAMPLE_COUNT_1_BIT,
    VK_SEMAPHORE_TYPE_TIMELINE, VK_SEMAPHORE_WAIT_ANY_BIT, VK_SHARING_MODE_EXCLUSIVE,
    VK_STRUCTURE_TYPE_APPLICATION_INFO, VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
    VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
    VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
    VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
    VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
    VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_MEMORY_BARRIER, VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES,
    VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO,
    VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO, VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO,
    VK_STRUCTURE_TYPE_SUBMIT_INFO, VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO, VK_SUCCESS,
    VK_TIMEOUT, VkApplicationInfo, VkBuffer, VkBufferCopy, VkBufferCreateInfo, VkBufferImageCopy,
    VkClearColorValue, VkClearDepthStencilValue, VkCommandBuffer, VkCommandBufferAllocateInfo,
    VkCommandBufferBeginInfo, VkCommandPool, VkCommandPoolCreateInfo, VkDevice, VkDeviceCreateInfo,
    VkDeviceMemory, VkDeviceQueueCreateInfo, VkExtent3D, VkFence, VkFenceCreateInfo, VkFormat,
    VkFormatFeatureFlags, VkFormatProperties, VkImage, VkImageAspectFlags, VkImageBlit,
    VkImageCopy, VkImageCreateInfo, VkImageFormatProperties, VkImageMemoryBarrier,
    VkImageSubresource, VkImageSubresourceRange, VkImageTiling, VkImageType, VkInstance,
    VkInstanceCreateInfo, VkMemoryAllocateInfo, VkMemoryBarrier, VkMemoryRequirements,
    VkPhysicalDevice, VkPhysicalDeviceFeatures2, VkPhysicalDeviceMemoryProperties,
    VkPhysicalDeviceProperties, VkPhysicalDeviceTimelineSemaphoreFeatures, VkQueue,
    VkQueueFamilyProperties, VkResult, VkSemaphore, VkSemaphoreCreateInfo, VkSemaphoreSignalInfo,
    VkSemaphoreTypeCreateInfo, VkSemaphoreWaitInfo, VkSubmitInfo, VkSubresourceLayout,
    VkTimelineSemaphoreSubmitInfo, format_desc,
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

pub(crate) struct Batch<'a> {
    pub(crate) waits: &'a [(VkSemaphore, u64)],
    pub(crate) commands: Option<VkCommandBuffer>,
    pub(crate) signals: &'a [(VkSemaphore, u64)],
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
            let (device, get_device, timelines): (VkDevice, PFN_vkGetDeviceProcAddr, bool) =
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
    ) -> Result<(VkDevice, PFN_vkGetDeviceProcAddr, bool), String> {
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
                enabledExtensionCount: 0,
                ppEnabledExtensionNames: null(),
                pEnabledFeatures: null(),
            };
            let mut device = null_mut();
            ok(create(phys, &info, null(), &mut device), "vkCreateDevice")?;
            Ok((device, get, timelines))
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
        let info = VkImageCreateInfo {
            sType: VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
            pNext: null(),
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
            let host = need.memoryTypeBits >> self.host_memory & 1 != 0;
            let kind = if host {
                self.host_memory
            } else {
                need.memoryTypeBits.trailing_zeros()
            };
            let alloc = VkMemoryAllocateInfo {
                sType: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
                pNext: null(),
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
