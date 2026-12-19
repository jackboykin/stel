use core::ffi::c_void;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use stel_compiler::{
    ComputeShader, PipelineLayoutDesc, PixelShader, Regs, Spec, SpecEntry, VertexShader, WaveSize,
};

use super::device::Device;
use super::handle::{dispatchable, drop_handle, handle, new_handle, slice};
use super::physical::properties;
use super::vk_defs::{
    VK_INCOMPLETE, VK_PIPELINE_CACHE_HEADER_VERSION_ONE, VK_SUCCESS, VkAllocationCallbacks,
    VkDevice, VkPipelineCache, VkPipelineCacheCreateInfo, VkPipelineCacheHeaderVersionOne,
    VkResult,
};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ShaderKey {
    spirv: Vec<u32>,
    entry: String,
    spec_entries: Vec<SpecEntry>,
    spec_data: Vec<u8>,
    layout: PipelineLayoutDesc,
    wave: WaveSize,
    regs: Regs,
    primitive_id: bool,
}

impl ShaderKey {
    pub(crate) fn new(
        spirv: &[u32],
        entry: &str,
        spec: &Spec,
        layout: &PipelineLayoutDesc,
        wave: WaveSize,
    ) -> Self {
        Self {
            spirv: spirv.to_vec(),
            entry: entry.to_owned(),
            spec_entries: spec.entries.to_vec(),
            spec_data: spec.data.to_vec(),
            layout: layout.clone(),
            wave,
            regs: spec.regs,
            primitive_id: spec.primitive_id,
        }
    }
}

#[derive(Clone, Default)]
struct Entries {
    compute: HashMap<ShaderKey, ComputeShader>,
    vertex: HashMap<ShaderKey, VertexShader>,
    pixel: HashMap<ShaderKey, PixelShader>,
}

pub(crate) struct PipelineCache {
    header: VkPipelineCacheHeaderVersionOne,
    entries: Mutex<Entries>,
}

impl PipelineCache {
    pub(crate) fn empty() -> Self {
        Self {
            header: VkPipelineCacheHeaderVersionOne {
                headerSize: size_of::<VkPipelineCacheHeaderVersionOne>() as u32,
                headerVersion: VK_PIPELINE_CACHE_HEADER_VERSION_ONE,
                vendorID: 0,
                deviceID: 0,
                pipelineCacheUUID: [0; 16],
            },
            entries: Mutex::new(Entries::default()),
        }
    }

    fn entries(&self) -> MutexGuard<'_, Entries> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn get_compute(&self, key: &ShaderKey) -> Option<ComputeShader> {
        self.entries().compute.get(key).cloned()
    }

    pub(crate) fn insert_compute(&self, key: ShaderKey, shader: ComputeShader) {
        self.entries().compute.insert(key, shader);
    }

    pub(crate) fn get_vertex(&self, key: &ShaderKey) -> Option<VertexShader> {
        self.entries().vertex.get(key).cloned()
    }

    pub(crate) fn insert_vertex(&self, key: ShaderKey, shader: VertexShader) {
        self.entries().vertex.insert(key, shader);
    }

    pub(crate) fn get_pixel(&self, key: &ShaderKey) -> Option<PixelShader> {
        self.entries().pixel.get(key).cloned()
    }

    pub(crate) fn insert_pixel(&self, key: ShaderKey, shader: PixelShader) {
        self.entries().pixel.insert(key, shader);
    }

    fn merge_from(&self, other: &PipelineCache) {
        if core::ptr::eq(self, other) {
            return;
        }
        let src = other.entries().clone();
        let mut dst = self.entries();
        dst.compute.extend(src.compute);
        dst.vertex.extend(src.vertex);
        dst.pixel.extend(src.pixel);
    }
}

pub(crate) unsafe extern "system" fn create_pipeline_cache(
    h: VkDevice,
    _info: *const VkPipelineCacheCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkPipelineCache,
) -> VkResult {
    // SAFETY: this driver's device.
    let p = properties(&unsafe { dispatchable::<Device>(h) }.shared);
    let header = VkPipelineCacheHeaderVersionOne {
        headerSize: size_of::<VkPipelineCacheHeaderVersionOne>() as u32,
        headerVersion: VK_PIPELINE_CACHE_HEADER_VERSION_ONE,
        vendorID: p.vendorID,
        deviceID: p.deviceID,
        pipelineCacheUUID: p.pipelineCacheUUID,
    };
    // SAFETY: valid out pointer.
    unsafe {
        *out = new_handle(PipelineCache {
            header,
            entries: Mutex::new(Entries::default()),
        })
    };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_pipeline_cache(
    _h: VkDevice,
    c: VkPipelineCache,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's cache, or null.
    unsafe { drop_handle::<PipelineCache>(c) };
}

pub(crate) unsafe extern "system" fn get_pipeline_cache_data(
    _h: VkDevice,
    c: VkPipelineCache,
    size: *mut usize,
    data: *mut c_void,
) -> VkResult {
    // SAFETY: this driver's cache; `data`, when given, holds `*size` bytes.
    unsafe {
        let header = &handle::<PipelineCache>(c).header;
        let bytes = header.headerSize as usize;
        if data.is_null() {
            *size = bytes;
            return VK_SUCCESS;
        }
        // The spec writes nothing when even the header does not fit.
        if *size < bytes {
            *size = 0;
            return VK_INCOMPLETE;
        }
        core::ptr::copy_nonoverlapping(
            (header as *const VkPipelineCacheHeaderVersionOne).cast(),
            data.cast::<u8>(),
            bytes,
        );
        *size = bytes;
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn merge_pipeline_caches(
    _h: VkDevice,
    dst: VkPipelineCache,
    n: u32,
    src: *const VkPipelineCache,
) -> VkResult {
    // SAFETY: this driver's destination cache and `n` source caches.
    unsafe {
        let dst = handle::<PipelineCache>(dst);
        for &s in slice(src, n) {
            dst.merge_from(handle::<PipelineCache>(s));
        }
    }
    VK_SUCCESS
}

#[cfg(test)]
mod tests {
    use stel_compiler::gfx12::raw;

    use super::*;

    #[test]
    fn a_cached_shader_answers_only_for_its_wave() {
        let key = |wave| {
            let layout = PipelineLayoutDesc::default();
            ShaderKey::new(&[1, 2, 3], "main", &Spec::default(), &layout, wave)
        };
        assert!(key(WaveSize::W32) == key(WaveSize::W32));
        assert!(key(WaveSize::W32) != key(WaveSize::W64));
        let cache = PipelineCache::empty();
        let empty = [raw::MAGIC, 1, 1, 1, 1, 0, 0];
        let Some(Ok(shader)) = raw::compute(&empty) else {
            panic!("a shader of no code is refused");
        };
        cache.insert_compute(key(shader.wave), shader);
        assert!(cache.get_compute(&key(WaveSize::W32)).is_some());
        assert!(cache.get_compute(&key(WaveSize::W64)).is_none());
    }
}
