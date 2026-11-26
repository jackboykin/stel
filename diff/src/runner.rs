#[allow(clippy::all, dead_code, non_camel_case_types, non_snake_case, non_upper_case_globals)]
#[rustfmt::skip]
#[path = "../../vk/src/vk_defs.rs"]
mod vk_defs;

use core::ffi::{CStr, c_char, c_void};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use vk_defs::*;

use crate::case::{self, Case};

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

type GetProc = unsafe extern "system" fn(VkInstance, *const c_char) -> *const c_void;

const VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT: u32 = 0x2;
const VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT: u32 = 0x10;
const VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE: VkStructureType = 6;
const VK_STRUCTURE_TYPE_MEMORY_BARRIER: VkStructureType = 46;
const VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT: u32 = 0x1;
const VK_ACCESS_SHADER_WRITE_BIT: u32 = 0x40;
const VK_ACCESS_HOST_READ_BIT: u32 = 0x2000;
const VK_PIPELINE_STAGE_HOST_BIT: u32 = 0x4000;

const POOL: u64 = 256 << 20;
const ALIGN: u64 = 256;

macro_rules! fns {
    ($($n:ident: $t:ident),* $(,)?) => {
        #[allow(non_snake_case)]
        struct Fns { $($n: $t,)* }
        impl Fns {
            unsafe fn load(gipa: GetProc, inst: VkInstance) -> Result<Fns, String> {
                Ok(Fns { $($n: unsafe {
                    let p = gipa(inst, concat!(stringify!($n), "\0").as_ptr().cast());
                    if p.is_null() {
                        return Err(format!("{} not found", stringify!($n)));
                    }
                    core::mem::transmute::<*const c_void, $t>(p)
                },)* })
            }
        }
    };
}

fns! {
    vkDestroyInstance: PFN_vkDestroyInstance,
    vkEnumeratePhysicalDevices: PFN_vkEnumeratePhysicalDevices,
    vkGetPhysicalDeviceProperties: PFN_vkGetPhysicalDeviceProperties,
    vkGetPhysicalDeviceFeatures: PFN_vkGetPhysicalDeviceFeatures,
    vkGetPhysicalDeviceFeatures2: PFN_vkGetPhysicalDeviceFeatures2,
    vkGetPhysicalDeviceMemoryProperties: PFN_vkGetPhysicalDeviceMemoryProperties,
    vkCreateDevice: PFN_vkCreateDevice,
    vkDestroyDevice: PFN_vkDestroyDevice,
    vkGetDeviceQueue: PFN_vkGetDeviceQueue,
    vkAllocateMemory: PFN_vkAllocateMemory,
    vkFreeMemory: PFN_vkFreeMemory,
    vkMapMemory: PFN_vkMapMemory,
    vkFlushMappedMemoryRanges: PFN_vkFlushMappedMemoryRanges,
    vkInvalidateMappedMemoryRanges: PFN_vkInvalidateMappedMemoryRanges,
    vkCreateBuffer: PFN_vkCreateBuffer,
    vkDestroyBuffer: PFN_vkDestroyBuffer,
    vkBindBufferMemory: PFN_vkBindBufferMemory,
    vkCreateCommandPool: PFN_vkCreateCommandPool,
    vkDestroyCommandPool: PFN_vkDestroyCommandPool,
    vkAllocateCommandBuffers: PFN_vkAllocateCommandBuffers,
    vkBeginCommandBuffer: PFN_vkBeginCommandBuffer,
    vkEndCommandBuffer: PFN_vkEndCommandBuffer,
    vkCmdPipelineBarrier: PFN_vkCmdPipelineBarrier,
    vkQueueSubmit: PFN_vkQueueSubmit,
    vkCreateFence: PFN_vkCreateFence,
    vkDestroyFence: PFN_vkDestroyFence,
    vkResetFences: PFN_vkResetFences,
    vkWaitForFences: PFN_vkWaitForFences,
    vkCreateDescriptorSetLayout: PFN_vkCreateDescriptorSetLayout,
    vkDestroyDescriptorSetLayout: PFN_vkDestroyDescriptorSetLayout,
    vkCreateDescriptorPool: PFN_vkCreateDescriptorPool,
    vkDestroyDescriptorPool: PFN_vkDestroyDescriptorPool,
    vkAllocateDescriptorSets: PFN_vkAllocateDescriptorSets,
    vkUpdateDescriptorSets: PFN_vkUpdateDescriptorSets,
    vkCmdBindDescriptorSets: PFN_vkCmdBindDescriptorSets,
    vkCreateShaderModule: PFN_vkCreateShaderModule,
    vkDestroyShaderModule: PFN_vkDestroyShaderModule,
    vkCreatePipelineLayout: PFN_vkCreatePipelineLayout,
    vkDestroyPipelineLayout: PFN_vkDestroyPipelineLayout,
    vkCreateComputePipelines: PFN_vkCreateComputePipelines,
    vkDestroyPipeline: PFN_vkDestroyPipeline,
    vkCmdBindPipeline: PFN_vkCmdBindPipeline,
    vkCmdPushConstants: PFN_vkCmdPushConstants,
    vkCmdDispatch: PFN_vkCmdDispatch,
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
                    (self.f.vkDestroyFence)(self.device, self.fence, null());
                }
                if self.cpool != 0 {
                    (self.f.vkDestroyCommandPool)(self.device, self.cpool, null());
                }
                if self.mem != 0 {
                    (self.f.vkFreeMemory)(self.device, self.mem, null());
                }
                (self.f.vkDestroyDevice)(self.device, null());
            }
            (self.f.vkDestroyInstance)(self.instance, null());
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
    paths: Vec<String>,
}

fn opts(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        loader: String::new(),
        icd: None,
        out: PathBuf::new(),
        skip_done: false,
        timeout_ms: 2000,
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

pub fn run(args: &[String]) -> Result<u32, String> {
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
        let _ = writeln!(status, "{line}");
        let _ = status.sync_data();
    };
    if let Some(n) = &open {
        log(format!("hang {n} (batch died before it finished)"));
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
                log(format!("harness {name} {e}"));
                continue;
            }
        };
        log(format!("begin {name}"));
        // SAFETY: as above.
        match unsafe { run_case(&vk, &case, o.timeout_ms) } {
            Ok(Outcome::Ran(bytes)) => {
                std::fs::write(o.out.join(format!("{name}.bin")), bytes)
                    .map_err(|e| e.to_string())?;
                log(format!("ran {name}"));
            }
            Ok(Outcome::Refused(why)) => log(format!("refuse {name} {why}")),
            Ok(Outcome::Skipped(why)) => log(format!("harness {name} {why}")),
            Ok(Outcome::Hung) => {
                log(format!("hang {name} no fence within {} ms", o.timeout_ms));
                return Ok(3);
            }
            Err(e) => {
                log(format!("fault {name} {e}"));
                return Ok(4);
            }
        }
    }
    log("end batch".to_string());
    Ok(0)
}

unsafe fn open_vk(loader: &str) -> Result<Vk, String> {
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
    unsafe {
        let mut n = 1u32;
        let mut phys = null_mut();
        let r = (vk.f.vkEnumeratePhysicalDevices)(vk.instance, &mut n, &mut phys);
        if (r != VK_SUCCESS && r != VK_INCOMPLETE) || n == 0 {
            return Err(format!("no physical device ({r})"));
        }
        let mut props: VkPhysicalDeviceProperties = core::mem::zeroed();
        (vk.f.vkGetPhysicalDeviceProperties)(phys, &mut props);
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
            (vk.f.vkGetPhysicalDeviceFeatures2)(phys, &mut f2);
        } else {
            (vk.f.vkGetPhysicalDeviceFeatures)(phys, &mut f2.features);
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
            (vk.f.vkCreateDevice)(phys, &dci, null(), &mut vk.device),
            "vkCreateDevice",
        )?;
        (vk.f.vkGetDeviceQueue)(vk.device, 0, 0, &mut vk.queue);
        open_memory(vk, phys)?;

        let pci = VkCommandPoolCreateInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
            pNext: null(),
            flags: VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
            queueFamilyIndex: 0,
        };
        ok(
            (vk.f.vkCreateCommandPool)(vk.device, &pci, null(), &mut vk.cpool),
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
            (vk.f.vkAllocateCommandBuffers)(vk.device, &ai, &mut vk.cbuf),
            "command buffer",
        )?;
        let fci = VkFenceCreateInfo {
            sType: VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
            pNext: null(),
            flags: 0,
        };
        ok(
            (vk.f.vkCreateFence)(vk.device, &fci, null(), &mut vk.fence),
            "fence",
        )
    }
}

unsafe fn open_memory(vk: &mut Vk, phys: VkPhysicalDevice) -> Result<(), String> {
    unsafe {
        let mut mp: VkPhysicalDeviceMemoryProperties = core::mem::zeroed();
        (vk.f.vkGetPhysicalDeviceMemoryProperties)(phys, &mut mp);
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
            (vk.f.vkAllocateMemory)(vk.device, &ai, null(), &mut vk.mem),
            "allocate",
        )?;
        let mut cpu = null_mut();
        ok(
            (vk.f.vkMapMemory)(vk.device, vk.mem, 0, VK_WHOLE_SIZE, 0, &mut cpu),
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
    unsafe {
        let d = vk.device;
        for &b in &o.buffers {
            (vk.f.vkDestroyBuffer)(d, b, null());
        }
        if o.dpool != 0 {
            (vk.f.vkDestroyDescriptorPool)(d, o.dpool, null());
        }
        if o.pipeline != 0 {
            (vk.f.vkDestroyPipeline)(d, o.pipeline, null());
        }
        if o.module != 0 {
            (vk.f.vkDestroyShaderModule)(d, o.module, null());
        }
        if o.pipeline_layout != 0 {
            (vk.f.vkDestroyPipelineLayout)(d, o.pipeline_layout, null());
        }
        for &l in &o.set_layouts {
            (vk.f.vkDestroyDescriptorSetLayout)(d, l, null());
        }
    }
}

unsafe fn run_case(vk: &Vk, case: &Case, timeout_ms: u64) -> Result<Outcome, String> {
    if case.iface.uses_images {
        return Ok(Outcome::Skipped(
            "images and samplers are not seeded".into(),
        ));
    }
    let mut o = Objects::default();
    // SAFETY: as for the batch.
    let r = unsafe { dispatch_case(vk, case, timeout_ms, &mut o) };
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
    o: &mut Objects,
) -> Result<Outcome, String> {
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
                (vk.f.vkCreateDescriptorSetLayout)(d, &ci, null(), &mut l),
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
            (vk.f.vkCreatePipelineLayout)(d, &plci, null(), &mut o.pipeline_layout),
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
            (vk.f.vkCreateShaderModule)(d, &smci, null(), &mut o.module),
            "shader module",
        )?;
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
                pName: c"main".as_ptr(),
                pSpecializationInfo: null(),
            },
            layout: o.pipeline_layout,
            basePipelineHandle: 0,
            basePipelineIndex: -1,
        };
        let r = (vk.f.vkCreateComputePipelines)(d, 0, 1, &cpci, null(), &mut o.pipeline);
        if r != VK_SUCCESS {
            o.pipeline = 0;
            return Ok(Outcome::Refused(format!(
                "vkCreateComputePipelines returned {r}"
            )));
        }
        let sets = bind_buffers(vk, case, o)?;
        record_and_wait(vk, case, o, &sets, timeout_ms)
    }
}

unsafe fn bind_buffers(
    vk: &Vk,
    case: &Case,
    o: &mut Objects,
) -> Result<Vec<VkDescriptorSet>, String> {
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
            (vk.f.vkCreateDescriptorPool)(d, &dpci, null(), &mut o.dpool),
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
            (vk.f.vkAllocateDescriptorSets)(d, &ai, sets.as_mut_ptr()),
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
                ok((vk.f.vkCreateBuffer)(d, &ci, null(), &mut buf), "buffer")?;
                o.buffers.push(buf);
                ok((vk.f.vkBindBufferMemory)(d, buf, vk.mem, at), "bind buffer")?;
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
                (vk.f.vkUpdateDescriptorSets)(d, 1, &w, 0, null());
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
            ok((vk.f.vkFlushMappedMemoryRanges)(d, 1, &r), "flush")?;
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
) -> Result<Outcome, String> {
    unsafe {
        let d = vk.device;
        let cb = vk.cbuf;
        let begin = VkCommandBufferBeginInfo {
            sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
            pNext: null(),
            flags: VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
            pInheritanceInfo: null(),
        };
        ok((vk.f.vkBeginCommandBuffer)(cb, &begin), "begin")?;
        (vk.f.vkCmdBindPipeline)(cb, VK_PIPELINE_BIND_POINT_COMPUTE, o.pipeline);
        if !sets.is_empty() {
            let bp = VK_PIPELINE_BIND_POINT_COMPUTE;
            (vk.f.vkCmdBindDescriptorSets)(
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
            (vk.f.vkCmdPushConstants)(
                cb,
                o.pipeline_layout,
                stage,
                0,
                bytes,
                case.push.as_ptr().cast(),
            );
        }
        let [x, y, z] = case.groups;
        (vk.f.vkCmdDispatch)(cb, x, y, z);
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
        (vk.f.vkCmdPipelineBarrier)(cb, src, dst, 0, 1, &mb, 0, null(), 0, null());
        ok((vk.f.vkEndCommandBuffer)(cb), "end")?;
        ok((vk.f.vkResetFences)(d, 1, &vk.fence), "reset fence")?;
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
        ok(
            (vk.f.vkQueueSubmit)(vk.queue, 1, &submit, vk.fence),
            "submit",
        )?;
        match (vk.f.vkWaitForFences)(d, 1, &vk.fence, 1, timeout_ms * 1_000_000) {
            VK_SUCCESS => {}
            VK_TIMEOUT => return Ok(Outcome::Hung),
            r => return Err(format!("vkWaitForFences returned {r}")),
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
                (vk.f.vkInvalidateMappedMemoryRanges)(d, 1, &r),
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
