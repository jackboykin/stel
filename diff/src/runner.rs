use core::ffi::{CStr, c_char, c_void};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use stel_vk_defs::{
    PFN_vkAllocateCommandBuffers, PFN_vkAllocateDescriptorSets, PFN_vkAllocateMemory,
    PFN_vkBeginCommandBuffer, PFN_vkBindBufferMemory, PFN_vkCmdBindDescriptorSets,
    PFN_vkCmdBindPipeline, PFN_vkCmdDispatch, PFN_vkCmdPipelineBarrier, PFN_vkCmdPushConstants,
    PFN_vkCreateBuffer, PFN_vkCreateCommandPool, PFN_vkCreateComputePipelines,
    PFN_vkCreateDescriptorPool, PFN_vkCreateDescriptorSetLayout, PFN_vkCreateDevice,
    PFN_vkCreateFence, PFN_vkCreateInstance, PFN_vkCreatePipelineLayout, PFN_vkCreateShaderModule,
    PFN_vkDestroyBuffer, PFN_vkDestroyCommandPool, PFN_vkDestroyDescriptorPool,
    PFN_vkDestroyDescriptorSetLayout, PFN_vkDestroyDevice, PFN_vkDestroyFence,
    PFN_vkDestroyInstance, PFN_vkDestroyPipeline, PFN_vkDestroyPipelineLayout,
    PFN_vkDestroyShaderModule, PFN_vkEndCommandBuffer, PFN_vkEnumeratePhysicalDevices,
    PFN_vkFlushMappedMemoryRanges, PFN_vkFreeMemory, PFN_vkGetDeviceQueue,
    PFN_vkGetPhysicalDeviceFeatures, PFN_vkGetPhysicalDeviceFeatures2,
    PFN_vkGetPhysicalDeviceMemoryProperties, PFN_vkGetPhysicalDeviceProperties,
    PFN_vkInvalidateMappedMemoryRanges, PFN_vkMapMemory, PFN_vkQueueSubmit, PFN_vkResetFences,
    PFN_vkUpdateDescriptorSets, PFN_vkWaitForFences, VK_ACCESS_HOST_READ_BIT,
    VK_ACCESS_SHADER_WRITE_BIT, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT,
    VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT, VK_COMMAND_BUFFER_LEVEL_PRIMARY,
    VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
    VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, VK_INCOMPLETE,
    VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT, VK_MEMORY_PROPERTY_HOST_COHERENT_BIT,
    VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT, VK_PIPELINE_BIND_POINT_COMPUTE,
    VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_HOST_BIT, VK_SHADER_STAGE_COMPUTE_BIT,
    VK_SHARING_MODE_EXCLUSIVE, VK_STRUCTURE_TYPE_APPLICATION_INFO,
    VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
    VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
    VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
    VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
    VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE,
    VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, VK_STRUCTURE_TYPE_MEMORY_BARRIER,
    VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
    VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, VK_STRUCTURE_TYPE_SUBMIT_INFO,
    VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, VK_SUCCESS, VK_TIMEOUT, VK_WHOLE_SIZE,
    VkApplicationInfo, VkBuffer, VkBufferCreateInfo, VkCommandBuffer, VkCommandBufferAllocateInfo,
    VkCommandBufferBeginInfo, VkCommandPool, VkCommandPoolCreateInfo, VkComputePipelineCreateInfo,
    VkDescriptorBufferInfo, VkDescriptorPool, VkDescriptorPoolCreateInfo, VkDescriptorPoolSize,
    VkDescriptorSet, VkDescriptorSetAllocateInfo, VkDescriptorSetLayout,
    VkDescriptorSetLayoutBinding, VkDescriptorSetLayoutCreateInfo, VkDescriptorType, VkDevice,
    VkDeviceCreateInfo, VkDeviceMemory, VkDeviceQueueCreateInfo, VkFence, VkFenceCreateInfo,
    VkInstance, VkInstanceCreateInfo, VkMappedMemoryRange, VkMemoryAllocateInfo, VkMemoryBarrier,
    VkMemoryType, VkPhysicalDevice, VkPhysicalDeviceFeatures2, VkPhysicalDeviceMemoryProperties,
    VkPhysicalDeviceProperties, VkPipeline, VkPipelineLayout, VkPipelineLayoutCreateInfo,
    VkPipelineShaderStageCreateInfo, VkPushConstantRange, VkQueue, VkResult, VkShaderModule,
    VkShaderModuleCreateInfo, VkSpecializationInfo, VkSpecializationMapEntry, VkSubmitInfo,
    VkWriteDescriptorSet,
};

use crate::case::{self, Case};

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

type GetProc = unsafe extern "system" fn(VkInstance, *const c_char) -> *const c_void;

const POOL: u64 = 256 << 20;
const ALIGN: u64 = 256;

macro_rules! fns {
    ($($n:ident: $t:ident),* $(,)?) => {
        struct Fns { $($n: $t,)* }
        impl Fns {
            unsafe fn load(gipa: GetProc, inst: VkInstance) -> Result<Fns, String> {
                Ok(Fns {
                    $($n: {
                        // SAFETY: `gipa` is the loader's lookup; `$t` matches the named Vulkan command.
                        unsafe {
                            let name = concat!(stringify!($t), "\0");
                            let p = gipa(inst, name["PFN_".len()..].as_ptr().cast());
                            if p.is_null() {
                                return Err(format!("{} not found", stringify!($t)));
                            }
                            core::mem::transmute::<*const c_void, $t>(p)
                        }
                    },)*
                })
            }
        }
    };
}

fns! {
    destroy_instance: PFN_vkDestroyInstance,
    enumerate_physical_devices: PFN_vkEnumeratePhysicalDevices,
    get_physical_device_properties: PFN_vkGetPhysicalDeviceProperties,
    get_physical_device_features: PFN_vkGetPhysicalDeviceFeatures,
    get_physical_device_features2: PFN_vkGetPhysicalDeviceFeatures2,
    get_physical_device_memory_properties: PFN_vkGetPhysicalDeviceMemoryProperties,
    create_device: PFN_vkCreateDevice,
    destroy_device: PFN_vkDestroyDevice,
    get_device_queue: PFN_vkGetDeviceQueue,
    allocate_memory: PFN_vkAllocateMemory,
    free_memory: PFN_vkFreeMemory,
    map_memory: PFN_vkMapMemory,
    flush_mapped_memory_ranges: PFN_vkFlushMappedMemoryRanges,
    invalidate_mapped_memory_ranges: PFN_vkInvalidateMappedMemoryRanges,
    create_buffer: PFN_vkCreateBuffer,
    destroy_buffer: PFN_vkDestroyBuffer,
    bind_buffer_memory: PFN_vkBindBufferMemory,
    create_command_pool: PFN_vkCreateCommandPool,
    destroy_command_pool: PFN_vkDestroyCommandPool,
    allocate_command_buffers: PFN_vkAllocateCommandBuffers,
    begin_command_buffer: PFN_vkBeginCommandBuffer,
    end_command_buffer: PFN_vkEndCommandBuffer,
    cmd_pipeline_barrier: PFN_vkCmdPipelineBarrier,
    queue_submit: PFN_vkQueueSubmit,
    create_fence: PFN_vkCreateFence,
    destroy_fence: PFN_vkDestroyFence,
    reset_fences: PFN_vkResetFences,
    wait_for_fences: PFN_vkWaitForFences,
    create_descriptor_set_layout: PFN_vkCreateDescriptorSetLayout,
    destroy_descriptor_set_layout: PFN_vkDestroyDescriptorSetLayout,
    create_descriptor_pool: PFN_vkCreateDescriptorPool,
    destroy_descriptor_pool: PFN_vkDestroyDescriptorPool,
    allocate_descriptor_sets: PFN_vkAllocateDescriptorSets,
    update_descriptor_sets: PFN_vkUpdateDescriptorSets,
    cmd_bind_descriptor_sets: PFN_vkCmdBindDescriptorSets,
    create_shader_module: PFN_vkCreateShaderModule,
    destroy_shader_module: PFN_vkDestroyShaderModule,
    create_pipeline_layout: PFN_vkCreatePipelineLayout,
    destroy_pipeline_layout: PFN_vkDestroyPipelineLayout,
    create_compute_pipelines: PFN_vkCreateComputePipelines,
    destroy_pipeline: PFN_vkDestroyPipeline,
    cmd_bind_pipeline: PFN_vkCmdBindPipeline,
    cmd_push_constants: PFN_vkCmdPushConstants,
    cmd_dispatch: PFN_vkCmdDispatch,
}

/// Everything that outlives a case. Drop tears down device and instance
/// even after a timeout, so the host closes the card cleanly.
struct Vk {
    f: Fns,
    instance: VkInstance,
    device: VkDevice,
    queue: VkQueue,
    mem: VkDeviceMemory,
    cpu: *mut u8,
    coherent: bool,
    cpool: VkCommandPool,
    cbuf: VkCommandBuffer,
    fence: VkFence,
}

impl Drop for Vk {
    fn drop(&mut self) {
        // SAFETY: handles are this batch's own, or null/zero.
        unsafe {
            if !self.device.is_null() {
                if self.fence != 0 {
                    (self.f.destroy_fence)(self.device, self.fence, null());
                }
                if self.cpool != 0 {
                    (self.f.destroy_command_pool)(self.device, self.cpool, null());
                }
                if self.mem != 0 {
                    (self.f.free_memory)(self.device, self.mem, null());
                }
                (self.f.destroy_device)(self.device, null());
            }
            (self.f.destroy_instance)(self.instance, null());
        }
    }
}

fn ok(r: VkResult, what: &str) -> Result<(), String> {
    if r == VK_SUCCESS {
        Ok(())
    } else {
        Err(format!("{what} returned {r}"))
    }
}

#[repr(C)]
struct FeatureBlob {
    s_type: u32,
    p_next: *mut c_void,
    bools: [u32; 96],
}

struct Opts {
    loader: String,
    icd: Option<String>,
    out: PathBuf,
    skip_done: bool,
    timeout_ms: u64,
    repeat: u32,
    rounds: u32,
    paths: Vec<String>,
}

fn opts(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        loader: String::new(),
        icd: None,
        out: PathBuf::new(),
        skip_done: false,
        timeout_ms: 2000,
        repeat: 1,
        rounds: 1,
        paths: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--loader" => o.loader = val()?,
            "--icd" => o.icd = Some(val()?),
            "--out" => o.out = PathBuf::from(val()?),
            "--timeout-ms" => o.timeout_ms = val()?.parse().map_err(|_| "bad --timeout-ms")?,
            "--repeat" => o.repeat = val()?.parse().map_err(|_| "bad --repeat")?,
            "--rounds" => o.rounds = val()?.parse().map_err(|_| "bad --rounds")?,
            "--skip-done" => o.skip_done = true,
            p => o.paths.push(p.to_string()),
        }
    }
    if o.loader.is_empty() || o.out.as_os_str().is_empty() {
        return Err("run needs --loader and --out".into());
    }
    Ok(o)
}

fn done(status: &Path) -> (HashSet<String>, Option<String>) {
    let text = std::fs::read_to_string(status).unwrap_or_default();
    let mut finished = HashSet::new();
    let mut open = None;
    for line in text.lines() {
        let mut w = line.split_whitespace();
        match (w.next(), w.next()) {
            (Some("begin"), Some(n)) => open = Some(n.to_string()),
            (Some(_), Some(n)) => {
                finished.insert(n.to_string());
                open = None;
            }
            _ => {}
        }
    }
    (finished, open)
}

pub(crate) fn run(args: &[String]) -> Result<u32, String> {
    let o = opts(args)?;
    std::fs::create_dir_all(&o.out).map_err(|e| e.to_string())?;
    let status_path = o.out.join("status");
    let (finished, open) = if o.skip_done {
        done(&status_path)
    } else {
        (HashSet::new(), None)
    };
    let mut status = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&status_path)
        .map_err(|e| e.to_string())?;
    let mut log = |line: String| {
        println!("{line}");
        writeln!(status, "{line}")
            .and_then(|()| status.sync_data())
            .map_err(|e| format!("status: {e}"))
    };
    if let Some(n) = &open {
        log(format!("hang {n} (batch died before it finished)"))?;
    }
    if let Some(icd) = &o.icd {
        // SAFETY: single-threaded; the loader reads this when it starts.
        unsafe { std::env::set_var("VK_DRIVER_FILES", icd) };
    }
    // SAFETY: Vulkan calls follow the API with valid arguments throughout.
    let vk = unsafe { open_vk(&o.loader)? };
    for p in case::spv_files(&o.paths) {
        let name = p
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if finished.contains(&name) || open.as_deref() == Some(&name) {
            continue;
        }
        let case = match Case::load(&p) {
            Ok(c) => c,
            Err(e) => {
                log(format!("harness {name} {e}"))?;
                continue;
            }
        };
        log(format!("begin {name}"))?;
        // SAFETY: as above.
        match unsafe { run_case(&vk, &case, o.timeout_ms, (o.repeat, o.rounds)) } {
            Ok(Outcome::Ran(bytes)) => {
                std::fs::write(o.out.join(format!("{name}.bin")), bytes)
                    .map_err(|e| e.to_string())?;
                log(format!("ran {name}"))?;
            }
            Ok(Outcome::Refused(why)) => log(format!("refuse {name} {why}"))?,
            Ok(Outcome::Skipped(why)) => log(format!("harness {name} {why}"))?,
            Ok(Outcome::Hung) => {
                log(format!("hang {name} no fence within {} ms", o.timeout_ms))?;
                return Ok(3);
            }
            Err(e) => {
                log(format!("fault {name} {e}"))?;
                return Ok(4);
            }
        }
    }
    log("end batch".to_string())?;
    Ok(0)
}

unsafe fn open_vk(loader: &str) -> Result<Vk, String> {
    // SAFETY: `loader` is a Vulkan loader library path; all Vulkan calls use valid structs.
    unsafe {
        let path = std::ffi::CString::new(loader).map_err(|_| "bad loader path")?;
        let lib = dlopen(path.as_ptr(), 2);
        if lib.is_null() {
            return Err(format!("dlopen {loader} failed"));
        }
        let gipa_p = dlsym(lib, c"vkGetInstanceProcAddr".as_ptr());
        if gipa_p.is_null() {
            return Err("no vkGetInstanceProcAddr".into());
        }
        let gipa: GetProc = core::mem::transmute(gipa_p);
        let create: PFN_vkCreateInstance =
            core::mem::transmute(gipa(null_mut(), c"vkCreateInstance".as_ptr()));
        let mut instance = null_mut();
        for api in [(1 << 22) | (3 << 12), 1 << 22] {
            let app = VkApplicationInfo {
                sType: VK_STRUCTURE_TYPE_APPLICATION_INFO,
                pNext: null(),
                pApplicationName: c"stel-diff".as_ptr(),
                applicationVersion: 1,
                pEngineName: null(),
                engineVersion: 0,
                apiVersion: api,
            };
            let ici = VkInstanceCreateInfo {
                sType: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                pApplicationInfo: &app,
                enabledLayerCount: 0,
                ppEnabledLayerNames: null(),
                enabledExtensionCount: 0,
                ppEnabledExtensionNames: null(),
            };
            if create(&ici, null(), &mut instance) == VK_SUCCESS {
                break;
            }
        }
        if instance.is_null() {
            return Err("vkCreateInstance failed".into());
        }
        let f = Fns::load(gipa, instance)?;
        let mut vk = Vk {
            f,
            instance,
            device: null_mut(),
            queue: null_mut(),
            mem: 0,
            cpu: null_mut(),
            coherent: true,
            cpool: 0,
            cbuf: null_mut(),
            fence: 0,
        };
        open_device(&mut vk)?;
        Ok(vk)
    }
}

unsafe fn open_device(vk: &mut Vk) -> Result<(), String> {
    // SAFETY: `vk` holds a live instance and loaded Vulkan entry points.
    unsafe {
        let mut n = 1u32;
        let mut phys = null_mut();
        let r = (vk.f.enumerate_physical_devices)(vk.instance, &mut n, &mut phys);
        if (r != VK_SUCCESS && r != VK_INCOMPLETE) || n == 0 {
            return Err(format!("no physical device ({r})"));
        }
        let mut props: VkPhysicalDeviceProperties = core::mem::zeroed();
        (vk.f.get_physical_device_properties)(phys, &mut props);
        let name = CStr::from_ptr(props.deviceName.as_ptr()).to_string_lossy();
        let api = props.apiVersion;
        println!("device: {name}, api {}.{}", api >> 22, (api >> 12) & 0x3ff);

        // Every feature the device reports is enabled: the shader is the
        // test, not the feature set. 1.1/1.2/1.3 structs only where the
        // device speaks that version.
        let mut f2: VkPhysicalDeviceFeatures2 = core::mem::zeroed();
        f2.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2;
        let mut blobs: Vec<Box<FeatureBlob>> = [49u32, 51, 53]
            .iter()
            .zip([1u32, 2, 3])
            .filter(|&(_, minor)| (api >> 12) & 0x3ff >= minor)
            .map(|(&s_type, _)| {
                Box::new(FeatureBlob {
                    s_type,
                    p_next: null_mut(),
                    bools: [0; 96],
                })
            })
            .collect();
        for i in (0..blobs.len()).rev() {
            let next: *mut c_void = match blobs.get_mut(i + 1) {
                Some(b) => (&mut **b as *mut FeatureBlob).cast(),
                None => null_mut(),
            };
            blobs[i].p_next = next;
        }
        let chain = blobs
            .first_mut()
            .map_or(null_mut(), |b| (&mut **b as *mut FeatureBlob).cast());
        let modern = (api >> 12) & 0x3ff >= 1;
        if modern {
            f2.pNext = chain;
            (vk.f.get_physical_device_features2)(phys, &mut f2);
        } else {
            (vk.f.get_physical_device_features)(phys, &mut f2.features);
        }
        let prio = 1.0f32;
        let qci = VkDeviceQueueCreateInfo {
            sType: VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            queueFamilyIndex: 0,
            queueCount: 1,
            pQueuePriorities: &prio,
        };
        let dci = VkDeviceCreateInfo {
            sType: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
            pNext: if modern {
                (&f2 as *const VkPhysicalDeviceFeatures2).cast()
            } else {
                null()
            },
            flags: 0,
            queueCreateInfoCount: 1,
            pQueueCreateInfos: &qci,
            enabledLayerCount: 0,
            ppEnabledLayerNames: null(),
            enabledExtensionCount: 0,
            ppEnabledExtensionNames: null(),
            pEnabledFeatures: if modern { null() } else { &f2.features },
        };
        ok(
            (vk.f.create_device)(phys, &dci, null(), &mut vk.device),
            "vkCreateDevice",
        )?;
        (vk.f.get_device_queue)(vk.device, 0, 0, &mut vk.queue);
        open_memory(vk, phys)?;

        let pci = VkCommandPoolCreateInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
            pNext: null(),
            flags: VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
            queueFamilyIndex: 0,
        };
        ok(
            (vk.f.create_command_pool)(vk.device, &pci, null(), &mut vk.cpool),
            "command pool",
        )?;
        let ai = VkCommandBufferAllocateInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
            pNext: null(),
            commandPool: vk.cpool,
            level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
            commandBufferCount: 1,
        };
        ok(
            (vk.f.allocate_command_buffers)(vk.device, &ai, &mut vk.cbuf),
            "command buffer",
        )?;
        let fci = VkFenceCreateInfo {
            sType: VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
            pNext: null(),
            flags: 0,
        };
        ok(
            (vk.f.create_fence)(vk.device, &fci, null(), &mut vk.fence),
            "fence",
        )
    }
}

unsafe fn open_memory(vk: &mut Vk, phys: VkPhysicalDevice) -> Result<(), String> {
    // SAFETY: `vk` holds a live device and `phys` is its physical device.
    unsafe {
        let mut mp: VkPhysicalDeviceMemoryProperties = core::mem::zeroed();
        (vk.f.get_physical_device_memory_properties)(phys, &mut mp);
        let types = &mp.memoryTypes[..mp.memoryTypeCount as usize];
        let has = |t: &VkMemoryType, bits: u32| t.propertyFlags & bits == bits;
        let hv = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT;
        let best = hv | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT | VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT;
        let index = types
            .iter()
            .position(|t| has(t, best))
            .or_else(|| types.iter().position(|t| has(t, hv)))
            .ok_or("no host-visible memory")?;
        vk.coherent = has(&types[index], VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
        let ai = VkMemoryAllocateInfo {
            sType: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
            pNext: null(),
            allocationSize: POOL,
            memoryTypeIndex: index as u32,
        };
        ok(
            (vk.f.allocate_memory)(vk.device, &ai, null(), &mut vk.mem),
            "allocate",
        )?;
        let mut cpu = null_mut();
        ok(
            (vk.f.map_memory)(vk.device, vk.mem, 0, VK_WHOLE_SIZE, 0, &mut cpu),
            "map",
        )?;
        vk.cpu = cpu.cast();
        Ok(())
    }
}

enum Outcome {
    Ran(Vec<u8>),
    Refused(String),
    Skipped(String),
    Hung,
}

#[derive(Default)]
struct Objects {
    set_layouts: Vec<VkDescriptorSetLayout>,
    pipeline_layout: VkPipelineLayout,
    module: VkShaderModule,
    pipeline: VkPipeline,
    dpool: VkDescriptorPool,
    buffers: Vec<VkBuffer>,
}

unsafe fn destroy(vk: &Vk, o: &Objects) {
    // SAFETY: all handles in `o` belong to `vk.device` and are idle.
    unsafe {
        let d = vk.device;
        for &b in &o.buffers {
            (vk.f.destroy_buffer)(d, b, null());
        }
        if o.dpool != 0 {
            (vk.f.destroy_descriptor_pool)(d, o.dpool, null());
        }
        if o.pipeline != 0 {
            (vk.f.destroy_pipeline)(d, o.pipeline, null());
        }
        if o.module != 0 {
            (vk.f.destroy_shader_module)(d, o.module, null());
        }
        if o.pipeline_layout != 0 {
            (vk.f.destroy_pipeline_layout)(d, o.pipeline_layout, null());
        }
        for &l in &o.set_layouts {
            (vk.f.destroy_descriptor_set_layout)(d, l, null());
        }
    }
}

unsafe fn run_case(
    vk: &Vk,
    case: &Case,
    timeout_ms: u64,
    times: (u32, u32),
) -> Result<Outcome, String> {
    if case.iface.uses_images {
        return Ok(Outcome::Skipped(
            "images and samplers are not seeded".into(),
        ));
    }
    let mut o = Objects::default();
    // SAFETY: as for the batch.
    let r = unsafe { dispatch_case(vk, case, timeout_ms, times, &mut o) };
    if !matches!(r, Ok(Outcome::Hung) | Err(_)) {
        // SAFETY: the queue is idle (the fence signalled or nothing ran).
        unsafe { destroy(vk, &o) };
    }
    r
}

fn dtype(b: &case::Buffer) -> VkDescriptorType {
    if b.binding.uniform {
        VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER
    } else {
        VK_DESCRIPTOR_TYPE_STORAGE_BUFFER
    }
}

unsafe fn dispatch_case(
    vk: &Vk,
    case: &Case,
    timeout_ms: u64,
    (repeat, rounds): (u32, u32),
    o: &mut Objects,
) -> Result<Outcome, String> {
    // SAFETY: `vk` holds a live device and pool; all Vulkan pointers are valid for each call.
    unsafe {
        let d = vk.device;
        let nsets = case
            .buffers
            .iter()
            .map(|b| b.binding.set + 1)
            .max()
            .unwrap_or(0);
        for s in 0..nsets {
            let binds: Vec<VkDescriptorSetLayoutBinding> = case
                .buffers
                .iter()
                .filter(|b| b.binding.set == s)
                .map(|b| VkDescriptorSetLayoutBinding {
                    binding: b.binding.binding,
                    descriptorType: dtype(b),
                    descriptorCount: b.binding.count,
                    stageFlags: VK_SHADER_STAGE_COMPUTE_BIT,
                    pImmutableSamplers: null(),
                })
                .collect();
            let ci = VkDescriptorSetLayoutCreateInfo {
                sType: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
                pNext: null(),
                flags: 0,
                bindingCount: binds.len() as u32,
                pBindings: binds.as_ptr(),
            };
            let mut l = 0;
            ok(
                (vk.f.create_descriptor_set_layout)(d, &ci, null(), &mut l),
                "set layout",
            )?;
            o.set_layouts.push(l);
        }
        let push_bytes = case.push.len() as u32 * 4;
        let range = VkPushConstantRange {
            stageFlags: VK_SHADER_STAGE_COMPUTE_BIT,
            offset: 0,
            size: push_bytes,
        };
        let plci = VkPipelineLayoutCreateInfo {
            sType: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            pNext: null(),
            flags: 0,
            setLayoutCount: nsets,
            pSetLayouts: o.set_layouts.as_ptr(),
            pushConstantRangeCount: u32::from(push_bytes > 0),
            pPushConstantRanges: &range,
        };
        ok(
            (vk.f.create_pipeline_layout)(d, &plci, null(), &mut o.pipeline_layout),
            "pipeline layout",
        )?;
        let smci = VkShaderModuleCreateInfo {
            sType: VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            codeSize: case.words.len() * 4,
            pCode: case.words.as_ptr(),
        };
        ok(
            (vk.f.create_shader_module)(d, &smci, null(), &mut o.module),
            "shader module",
        )?;
        let entry = std::ffi::CString::new(case.pipeline.entry.as_str()).unwrap_or_default();
        let entries = case.pipeline.spec.iter().map(|e| VkSpecializationMapEntry {
            constantID: e.id,
            offset: e.offset,
            size: e.size as usize,
        });
        let entries = entries.collect::<Vec<_>>();
        let spec = VkSpecializationInfo {
            mapEntryCount: entries.len() as u32,
            pMapEntries: entries.as_ptr(),
            dataSize: case.pipeline.data.len(),
            pData: case.pipeline.data.as_ptr().cast(),
        };
        let cpci = VkComputePipelineCreateInfo {
            sType: VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
            pNext: null(),
            flags: 0,
            stage: VkPipelineShaderStageCreateInfo {
                sType: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
                pNext: null(),
                flags: 0,
                stage: VK_SHADER_STAGE_COMPUTE_BIT,
                module: o.module,
                pName: entry.as_ptr(),
                pSpecializationInfo: &spec,
            },
            layout: o.pipeline_layout,
            basePipelineHandle: 0,
            basePipelineIndex: -1,
        };
        let r = (vk.f.create_compute_pipelines)(d, 0, 1, &cpci, null(), &mut o.pipeline);
        if r != VK_SUCCESS {
            o.pipeline = 0;
            return Ok(Outcome::Refused(format!(
                "vkCreateComputePipelines returned {r}"
            )));
        }
        let sets = bind_buffers(vk, case, o)?;
        for _ in 1..rounds {
            if let Outcome::Hung = record_and_wait(vk, case, o, &sets, timeout_ms, repeat, false)? {
                return Ok(Outcome::Hung);
            }
        }
        record_and_wait(vk, case, o, &sets, timeout_ms, repeat, true)
    }
}

unsafe fn bind_buffers(
    vk: &Vk,
    case: &Case,
    o: &mut Objects,
) -> Result<Vec<VkDescriptorSet>, String> {
    // SAFETY: `vk` and `o` hold live handles on `vk.device`.
    unsafe {
        let d = vk.device;
        let count = |t| {
            case.buffers
                .iter()
                .filter(|b| dtype(b) == t)
                .map(|b| b.binding.count)
                .sum::<u32>()
        };
        let sizes: Vec<VkDescriptorPoolSize> = [
            VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
            VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER,
        ]
        .into_iter()
        .map(|t| VkDescriptorPoolSize {
            type_: t,
            descriptorCount: count(t),
        })
        .filter(|s| s.descriptorCount > 0)
        .collect();
        let mut sets = vec![0; o.set_layouts.len()];
        if sets.is_empty() {
            return Ok(sets);
        }
        let dpci = VkDescriptorPoolCreateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
            pNext: null(),
            flags: 0,
            maxSets: sets.len() as u32,
            poolSizeCount: sizes.len() as u32,
            pPoolSizes: sizes.as_ptr(),
        };
        ok(
            (vk.f.create_descriptor_pool)(d, &dpci, null(), &mut o.dpool),
            "descriptor pool",
        )?;
        let ai = VkDescriptorSetAllocateInfo {
            sType: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
            pNext: null(),
            descriptorPool: o.dpool,
            descriptorSetCount: sets.len() as u32,
            pSetLayouts: o.set_layouts.as_ptr(),
        };
        ok(
            (vk.f.allocate_descriptor_sets)(d, &ai, sets.as_mut_ptr()),
            "descriptor sets",
        )?;
        let mut at = 0u64;
        for (i, b) in case.buffers.iter().enumerate() {
            for e in 0..b.binding.count {
                let bytes = u64::from(b.bytes);
                if at + bytes > POOL {
                    return Err("buffers exceed the pool".into());
                }
                let ci = VkBufferCreateInfo {
                    sType: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
                    pNext: null(),
                    flags: 0,
                    size: bytes,
                    usage: VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT,
                    sharingMode: VK_SHARING_MODE_EXCLUSIVE,
                    queueFamilyIndexCount: 0,
                    pQueueFamilyIndices: null(),
                };
                let mut buf = 0;
                ok((vk.f.create_buffer)(d, &ci, null(), &mut buf), "buffer")?;
                o.buffers.push(buf);
                ok((vk.f.bind_buffer_memory)(d, buf, vk.mem, at), "bind buffer")?;
                let seed = case::seed(case, i, e);
                core::ptr::copy_nonoverlapping(seed.as_ptr(), vk.cpu.add(at as usize), seed.len());
                let bi = VkDescriptorBufferInfo {
                    buffer: buf,
                    offset: 0,
                    range: VK_WHOLE_SIZE,
                };
                let mut w: VkWriteDescriptorSet = core::mem::zeroed();
                w.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET;
                w.dstSet = sets[b.binding.set as usize];
                w.dstBinding = b.binding.binding;
                w.dstArrayElement = e;
                w.descriptorCount = 1;
                w.descriptorType = dtype(b);
                w.pBufferInfo = &bi;
                (vk.f.update_descriptor_sets)(d, 1, &w, 0, null());
                at = (at + bytes).next_multiple_of(ALIGN);
            }
        }
        if !vk.coherent {
            let r = VkMappedMemoryRange {
                sType: VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE,
                pNext: null(),
                memory: vk.mem,
                offset: 0,
                size: VK_WHOLE_SIZE,
            };
            ok((vk.f.flush_mapped_memory_ranges)(d, 1, &r), "flush")?;
        }
        Ok(sets)
    }
}

unsafe fn record_and_wait(
    vk: &Vk,
    case: &Case,
    o: &Objects,
    sets: &[VkDescriptorSet],
    timeout_ms: u64,
    repeat: u32,
    read: bool,
) -> Result<Outcome, String> {
    // SAFETY: `vk`, `pipe`, `layout`, and `sets` are live on `vk.device`.
    unsafe {
        let d = vk.device;
        let cb = vk.cbuf;
        let begin = VkCommandBufferBeginInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
            pNext: null(),
            flags: VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
            pInheritanceInfo: null(),
        };
        ok((vk.f.begin_command_buffer)(cb, &begin), "begin")?;
        (vk.f.cmd_bind_pipeline)(cb, VK_PIPELINE_BIND_POINT_COMPUTE, o.pipeline);
        if !sets.is_empty() {
            let bp = VK_PIPELINE_BIND_POINT_COMPUTE;
            (vk.f.cmd_bind_descriptor_sets)(
                cb,
                bp,
                o.pipeline_layout,
                0,
                sets.len() as u32,
                sets.as_ptr(),
                0,
                null(),
            );
        }
        if !case.push.is_empty() {
            let bytes = case.push.len() as u32 * 4;
            let stage = VK_SHADER_STAGE_COMPUTE_BIT;
            (vk.f.cmd_push_constants)(
                cb,
                o.pipeline_layout,
                stage,
                0,
                bytes,
                case.push.as_ptr().cast(),
            );
        }
        let [x, y, z] = case.groups;
        for _ in 0..repeat {
            (vk.f.cmd_dispatch)(cb, x, y, z);
        }
        let mb = VkMemoryBarrier {
            sType: VK_STRUCTURE_TYPE_MEMORY_BARRIER,
            pNext: null(),
            srcAccessMask: VK_ACCESS_SHADER_WRITE_BIT,
            dstAccessMask: VK_ACCESS_HOST_READ_BIT,
        };
        let (src, dst) = (
            VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
            VK_PIPELINE_STAGE_HOST_BIT,
        );
        (vk.f.cmd_pipeline_barrier)(cb, src, dst, 0, 1, &mb, 0, null(), 0, null());
        ok((vk.f.end_command_buffer)(cb), "end")?;
        ok((vk.f.reset_fences)(d, 1, &vk.fence), "reset fence")?;
        let submit = VkSubmitInfo {
            sType: VK_STRUCTURE_TYPE_SUBMIT_INFO,
            pNext: null(),
            waitSemaphoreCount: 0,
            pWaitSemaphores: null(),
            pWaitDstStageMask: null(),
            commandBufferCount: 1,
            pCommandBuffers: &cb,
            signalSemaphoreCount: 0,
            pSignalSemaphores: null(),
        };
        let start = std::time::Instant::now();
        ok(
            (vk.f.queue_submit)(vk.queue, 1, &submit, vk.fence),
            "submit",
        )?;
        match (vk.f.wait_for_fences)(d, 1, &vk.fence, 1, timeout_ms * 1_000_000) {
            VK_SUCCESS => {}
            VK_TIMEOUT => return Ok(Outcome::Hung),
            r => return Err(format!("vkWaitForFences returned {r}")),
        }
        if repeat > 1 {
            let us = start.elapsed().as_micros();
            println!("time {} x{repeat} {us} us", case.name);
        }
        if !read {
            return Ok(Outcome::Ran(Vec::new()));
        }
        if !vk.coherent {
            let r = VkMappedMemoryRange {
                sType: VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE,
                pNext: null(),
                memory: vk.mem,
                offset: 0,
                size: VK_WHOLE_SIZE,
            };
            ok(
                (vk.f.invalidate_mapped_memory_ranges)(d, 1, &r),
                "invalidate",
            )?;
        }
        Ok(Outcome::Ran(read_back(vk, case)))
    }
}

unsafe fn read_back(vk: &Vk, case: &Case) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0usize;
    for b in &case.buffers {
        for _ in 0..b.binding.count {
            if b.binding.writable {
                // SAFETY: inside the mapped pool; the fence has signalled.
                let src = unsafe { core::slice::from_raw_parts(vk.cpu.add(at), b.bytes as usize) };
                out.extend_from_slice(src);
            }
            at = (at + b.bytes as usize).next_multiple_of(ALIGN as usize);
        }
    }
    out
}
