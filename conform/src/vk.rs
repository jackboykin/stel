use core::ffi::{CStr, c_char, c_void};
use core::ptr::{null, null_mut};
use std::ffi::CString;

use stel_vk_defs::{
    PFN_vkAllocateCommandBuffers, PFN_vkAllocateMemory, PFN_vkBeginCommandBuffer,
    PFN_vkBindBufferMemory, PFN_vkCmdCopyBuffer, PFN_vkCmdFillBuffer, PFN_vkCmdPipelineBarrier,
    PFN_vkCmdUpdateBuffer, PFN_vkCreateBuffer, PFN_vkCreateCommandPool, PFN_vkCreateDevice,
    PFN_vkCreateFence, PFN_vkCreateInstance, PFN_vkDestroyBuffer, PFN_vkDestroyCommandPool,
    PFN_vkDestroyDevice, PFN_vkDestroyFence, PFN_vkDestroyInstance, PFN_vkDeviceWaitIdle,
    PFN_vkEndCommandBuffer, PFN_vkEnumeratePhysicalDevices, PFN_vkFreeMemory,
    PFN_vkGetBufferMemoryRequirements, PFN_vkGetDeviceProcAddr, PFN_vkGetDeviceQueue,
    PFN_vkGetInstanceProcAddr, PFN_vkGetPhysicalDeviceMemoryProperties,
    PFN_vkGetPhysicalDeviceQueueFamilyProperties, PFN_vkMapMemory, PFN_vkQueueSubmit,
    PFN_vkResetCommandBuffer, PFN_vkResetFences, PFN_vkWaitForFences, VK_ACCESS_HOST_READ_BIT,
    VK_ACCESS_TRANSFER_READ_BIT, VK_ACCESS_TRANSFER_WRITE_BIT, VK_BUFFER_USAGE_TRANSFER_DST_BIT,
    VK_BUFFER_USAGE_TRANSFER_SRC_BIT, VK_COMMAND_BUFFER_LEVEL_PRIMARY,
    VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
    VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
    VK_PIPELINE_STAGE_HOST_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_QUEUE_COMPUTE_BIT,
    VK_QUEUE_GRAPHICS_BIT, VK_QUEUE_TRANSFER_BIT, VK_SHARING_MODE_EXCLUSIVE,
    VK_STRUCTURE_TYPE_APPLICATION_INFO, VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
    VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
    VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
    VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
    VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_MEMORY_BARRIER, VK_STRUCTURE_TYPE_SUBMIT_INFO, VK_SUCCESS, VK_TIMEOUT,
    VkApplicationInfo, VkBuffer, VkBufferCopy, VkBufferCreateInfo, VkCommandBuffer,
    VkCommandBufferAllocateInfo, VkCommandBufferBeginInfo, VkCommandPool, VkCommandPoolCreateInfo,
    VkDevice, VkDeviceCreateInfo, VkDeviceMemory, VkDeviceQueueCreateInfo, VkFence,
    VkFenceCreateInfo, VkInstance, VkInstanceCreateInfo, VkMemoryAllocateInfo, VkMemoryBarrier,
    VkMemoryRequirements, VkPhysicalDevice, VkPhysicalDeviceMemoryProperties, VkQueue,
    VkQueueFamilyProperties, VkResult, VkSubmitInfo,
};

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}
const RTLD_NOW: i32 = 2;

type Negotiate = unsafe extern "system" fn(*mut u32) -> VkResult;

const LOADER_INTERFACE: u32 = 5;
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
    destroy_fence: PFN_vkDestroyFence,
    reset_fences: PFN_vkResetFences,
    wait: PFN_vkWaitForFences,
    begin: PFN_vkBeginCommandBuffer,
    end: PFN_vkEndCommandBuffer,
    reset: PFN_vkResetCommandBuffer,
    submit: PFN_vkQueueSubmit,
    copy_buffer: PFN_vkCmdCopyBuffer,
    fill_buffer: PFN_vkCmdFillBuffer,
    update_buffer: PFN_vkCmdUpdateBuffer,
    barrier: PFN_vkCmdPipelineBarrier,
}

#[derive(Clone, Copy)]
pub(crate) struct Buffer {
    handle: VkBuffer,
    memory: VkDeviceMemory,
    at: *mut u8,
    pub(crate) bytes: usize,
}

pub(crate) struct Gpu {
    destroy_instance: PFN_vkDestroyInstance,
    instance: VkInstance,
    device: VkDevice,
    queue: VkQueue,
    pool: VkCommandPool,
    cmd: VkCommandBuffer,
    fence: VkFence,
    host_memory: u32,
    d: Commands,
    buffers: Vec<Buffer>,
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
            let (device, get_device): (VkDevice, PFN_vkGetDeviceProcAddr) =
                made.inspect_err(|_| destroy_instance(instance, null()))?;
            let mut gpu = Gpu {
                destroy_instance,
                instance,
                device,
                queue: null_mut(),
                pool: 0,
                cmd: null_mut(),
                fence: 0,
                host_memory,
                d: Commands::of(device, get_device)?,
                buffers: Vec::new(),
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
    unsafe fn device(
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
            let info = VkDeviceCreateInfo {
                sType: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
                pNext: null(),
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
            Ok((device, get))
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
            let allocate: PFN_vkAllocateCommandBuffers =
                entry(of(c"vkAllocateCommandBuffers"), c"vkAllocateCommandBuffers")?;
            let info = VkCommandBufferAllocateInfo {
                sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
                pNext: null(),
                commandPool: self.pool,
                level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
                commandBufferCount: 1,
            };
            ok(
                allocate(self.device, &info, &mut self.cmd),
                "vkAllocateCommandBuffers",
            )?;
            let create_fence: PFN_vkCreateFence = entry(of(c"vkCreateFence"), c"vkCreateFence")?;
            let info = VkFenceCreateInfo {
                sType: VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
                pNext: null(),
                flags: 0,
            };
            ok(
                create_fence(self.device, &info, null(), &mut self.fence),
                "vkCreateFence",
            )
        }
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

    pub(crate) fn run(&mut self, record: &[Command]) -> Result<(), String> {
        let d = &self.d;
        let begin = VkCommandBufferBeginInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
            pNext: null(),
            flags: VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
            pInheritanceInfo: null(),
        };
        // SAFETY: the calls follow the API on the live device; every handle
        // a command names is one this case made.
        unsafe {
            ok((d.reset)(self.cmd, 0), "vkResetCommandBuffer")?;
            ok((d.begin)(self.cmd, &begin), "vkBeginCommandBuffer")?;
            for (n, c) in record.iter().enumerate() {
                if n > 0 {
                    self.barrier(
                        VK_ACCESS_TRANSFER_READ_BIT | VK_ACCESS_TRANSFER_WRITE_BIT,
                        false,
                    );
                }
                self.record(c);
            }
            self.barrier(VK_ACCESS_HOST_READ_BIT, true);
            ok((d.end)(self.cmd), "vkEndCommandBuffer")?;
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
    unsafe fn barrier(&self, to: u32, host: bool) {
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
                self.cmd,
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
    unsafe fn record(&self, c: &Command) {
        let d = &self.d;
        // SAFETY: the arguments are the command's, as the API takes them.
        unsafe {
            match c {
                Command::Copy { from, to, regions } => (d.copy_buffer)(
                    self.cmd,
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
                    (d.fill_buffer)(self.cmd, to.handle, *at, *bytes, *word);
                }
                Command::Update { to, at, data } => (d.update_buffer)(
                    self.cmd,
                    to.handle,
                    *at,
                    data.len() as u64,
                    data.as_ptr().cast(),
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
            destroy_fence: look!(c"vkDestroyFence"),
            reset_fences: look!(c"vkResetFences"),
            wait: look!(c"vkWaitForFences"),
            begin: look!(c"vkBeginCommandBuffer"),
            end: look!(c"vkEndCommandBuffer"),
            reset: look!(c"vkResetCommandBuffer"),
            submit: look!(c"vkQueueSubmit"),
            copy_buffer: look!(c"vkCmdCopyBuffer"),
            fill_buffer: look!(c"vkCmdFillBuffer"),
            update_buffer: look!(c"vkCmdUpdateBuffer"),
            barrier: look!(c"vkCmdPipelineBarrier"),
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
}
