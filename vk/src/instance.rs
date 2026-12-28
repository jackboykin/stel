use core::ffi::{c_char, c_void};
use std::sync::{Arc, Mutex};

use super::handle::{dispatchable, drop_dispatchable, enumerate, new_dispatchable};
use super::physical::PhysicalDevice;
use super::vk_defs::{
    Chained, VK_ERROR_INITIALIZATION_FAILED, VK_SUCCESS, VkAllocationCallbacks, VkBaseOutStructure,
    VkExtensionProperties, VkInstance, VkInstanceCreateInfo, VkPhysicalDevice, VkResult,
};
use super::{Shared, report};

pub(crate) struct Instance {
    physical: Mutex<Option<VkPhysicalDevice>>,
}

pub(crate) unsafe extern "system" fn create_instance(
    _info: *const VkInstanceCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkInstance,
) -> VkResult {
    // SAFETY: the loader passes a valid out pointer.
    unsafe {
        *out = new_dispatchable(Instance {
            physical: Mutex::new(None),
        })
    };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_instance(
    h: VkInstance,
    _alloc: *const VkAllocationCallbacks,
) {
    if h.is_null() {
        return;
    }
    // SAFETY: `h` is an instance this driver made.
    unsafe {
        let p = dispatchable::<Instance>(h)
            .physical
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(p) = p {
            drop_dispatchable::<PhysicalDevice>(p);
        }
        drop_dispatchable::<Instance>(h);
    }
}

pub(crate) unsafe extern "system" fn enumerate_physical_devices(
    h: VkInstance,
    count: *mut u32,
    out: *mut VkPhysicalDevice,
) -> VkResult {
    // SAFETY: `h` is an instance this driver made.
    let inst = unsafe { dispatchable::<Instance>(h) };
    let mut slot = inst.physical.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        match Shared::open() {
            Ok(shared) => {
                *slot = Some(new_dispatchable(PhysicalDevice::new(Arc::clone(&shared))));
            }
            Err(e) => {
                report("opening the card", &e);
                return VK_ERROR_INITIALIZATION_FAILED;
            }
        }
    }
    let list: Vec<VkPhysicalDevice> = slot.iter().copied().collect();
    drop(slot);
    // SAFETY: the caller's two-call buffers.
    unsafe { enumerate(&list, count, out) }
}

pub(crate) unsafe extern "system" fn enumerate_instance_extension_properties(
    _layer: *const c_char,
    count: *mut u32,
    out: *mut VkExtensionProperties,
) -> VkResult {
    let exts = super::advert::extensions(super::advert::INSTANCE_EXTENSIONS);
    // SAFETY: the caller's two-call buffers.
    unsafe { enumerate(&exts, count, out) }
}

pub(crate) unsafe extern "system" fn enumerate_instance_version(version: *mut u32) -> VkResult {
    // SAFETY: the caller's out pointer.
    unsafe { *version = super::advert::api_version() };
    VK_SUCCESS
}

/// The `T` in a chain a command is handed.
///
/// # Safety
/// `next` is a valid Vulkan pNext chain.
pub(crate) unsafe fn chained<'a, T: Chained>(next: *const c_void) -> Option<&'a T> {
    // SAFETY: per the contract above.
    unsafe { chained_mut(next.cast_mut()).map(|t| &*t) }
}

/// The `T` in a chain a command is to fill.
///
/// # Safety
/// `next` is a valid Vulkan pNext chain, the caller's to write.
pub(crate) unsafe fn chained_mut<'a, T: Chained>(mut next: *mut c_void) -> Option<&'a mut T> {
    while !next.is_null() {
        // SAFETY: every chained structure starts like VkBaseOutStructure,
        // and one of a type is that type's structure.
        unsafe {
            let base = next.cast::<VkBaseOutStructure>();
            if (*base).sType == T::TYPE {
                return Some(&mut *next.cast());
            }
            next = (*base).pNext.cast();
        }
    }
    None
}

/// Write `v` over the chained output structure at `s`, keeping its `sType`
/// and `pNext`.
///
/// # Safety
/// `s` points at a `T`, which starts like `VkBaseOutStructure`.
pub(crate) unsafe fn put_chained<T>(s: *mut c_void, mut v: T) {
    // SAFETY: per the contract above.
    unsafe {
        let base = &mut *(&mut v as *mut T).cast::<VkBaseOutStructure>();
        *base = *s.cast::<VkBaseOutStructure>();
        *s.cast::<T>() = v;
    }
}
