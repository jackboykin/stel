//! Vulkan handles: boxed driver objects. And the arrays a command is handed
//! beside them.
//!
//! A dispatchable handle points at an object whose first word the loader
//! owns (it starts as `ICD_LOADER_MAGIC` and the loader replaces it with its
//! dispatch table). A non-dispatchable handle is a boxed object as a u64,
//! or, for an object work in flight may hold past its destruction, one
//! owner of it.

use core::ffi::c_void;
use std::sync::Arc;

use super::vk_defs::{
    VK_INCOMPLETE, VK_SUCCESS, VkAllocationCallbacks, VkAttachmentDescription,
    VkAttachmentDescription2, VkAttachmentReference, VkAttachmentReference2, VkBaseOutStructure,
    VkBufferCopy, VkBufferCopy2, VkBufferImageCopy, VkBufferImageCopy2, VkDevice, VkImageBlit,
    VkImageBlit2, VkImageCopy, VkImageCopy2, VkImageResolve, VkImageResolve2, VkResult,
};

/// What a dispatchable object's first word must hold when created
/// (`vk_icd.h`, `ICD_LOADER_MAGIC`).
const ICD_LOADER_MAGIC: usize = 0x01CD_C0DE;

#[repr(C)]
pub(crate) struct Dispatchable<T> {
    loader: usize,
    pub obj: T,
}

pub(crate) fn new_dispatchable<T>(obj: T) -> *mut c_void {
    Box::into_raw(Box::new(Dispatchable {
        loader: ICD_LOADER_MAGIC,
        obj,
    }))
    .cast()
}

pub(crate) trait Count {
    fn count(self) -> usize;
}

impl Count for u8 {
    fn count(self) -> usize {
        usize::from(self)
    }
}

impl Count for u32 {
    fn count(self) -> usize {
        self as usize
    }
}

impl Count for usize {
    fn count(self) -> usize {
        self
    }
}

/// An array a command is handed as a pointer and a count; none when either
/// is null or zero.
///
/// # Safety
/// A `p` that is not null holds `n` elements.
pub(crate) unsafe fn slice<'a, T>(p: *const T, n: impl Count) -> &'a [T] {
    let n = n.count();
    if p.is_null() || n == 0 {
        return &[];
    }
    // SAFETY: per the contract above.
    unsafe { core::slice::from_raw_parts(p, n) }
}

/// The structure a command hands an array of: one of the first version of
/// the command, or the second's, which is the first's behind a type and a
/// chain. One second version says more after that.
///
/// # Safety
/// `First` begins `HEAD` bytes in.
pub(crate) unsafe trait Versioned {
    type First;
    const HEAD: usize = size_of::<VkBaseOutStructure>();
}

macro_rules! versioned {
    ($($first:ty, $second:ty;)*) => {$(
        // SAFETY: it is itself.
        unsafe impl Versioned for $first {
            type First = Self;
            const HEAD: usize = 0;
        }
        // SAFETY: the second version's fields are the first's in its order
        // (vk.xml), after `sType` and `pNext`.
        unsafe impl Versioned for $second {
            type First = $first;
        }
    )*};
}

versioned! {
    VkAttachmentDescription, VkAttachmentDescription2;
    VkAttachmentReference, VkAttachmentReference2;
    VkBufferCopy, VkBufferCopy2;
    VkBufferImageCopy, VkBufferImageCopy2;
    VkImageBlit, VkImageBlit2;
    VkImageCopy, VkImageCopy2;
    VkImageResolve, VkImageResolve2;
}

/// An array of either version, as the first.
///
/// # Safety
/// As `slice`.
pub(crate) unsafe fn firsts<'a, T: Versioned + 'a>(
    p: *const T,
    n: u32,
) -> impl Iterator<Item = &'a T::First> {
    const { assert!(T::HEAD + size_of::<T::First>() <= size_of::<T>()) };
    // SAFETY: per the contract above, and `Versioned`'s.
    unsafe { slice(p, n) }
        .iter()
        .map(|r| unsafe { &*(&raw const *r).byte_add(T::HEAD).cast() })
}

/// # Safety
/// A `p` that is not null is exclusively accessible for `n` elements.
pub(crate) unsafe fn slice_mut<'a, T>(p: *mut T, n: impl Count) -> &'a mut [T] {
    let n = n.count();
    if p.is_null() || n == 0 {
        return &mut [];
    }
    // SAFETY: per the contract above.
    unsafe { core::slice::from_raw_parts_mut(p, n) }
}

/// # Safety
/// `h` came from `new_dispatchable::<T>` and is live.
pub(crate) unsafe fn dispatchable<'a, T>(h: *mut c_void) -> &'a T {
    // SAFETY: per the contract above.
    unsafe { &(*h.cast::<Dispatchable<T>>()).obj }
}

/// # Safety
/// As `dispatchable`, and the caller holds exclusive access (Vulkan external
/// synchronization).
pub(crate) unsafe fn dispatchable_mut<'a, T>(h: *mut c_void) -> &'a mut T {
    // SAFETY: per the contract above.
    unsafe { &mut (*h.cast::<Dispatchable<T>>()).obj }
}

/// # Safety
/// As `dispatchable`; the handle is dead afterwards.
pub(crate) unsafe fn drop_dispatchable<T>(h: *mut c_void) {
    if !h.is_null() {
        // SAFETY: per the contract above.
        drop(unsafe { Box::from_raw(h.cast::<Dispatchable<T>>()) });
    }
}

pub(crate) fn new_handle<T>(obj: T) -> u64 {
    Box::into_raw(Box::new(obj)) as u64
}

pub(crate) trait Create<Info>: Sized {
    /// # Safety
    /// `h` is this driver's device; `info` and its chain are valid, name
    /// this driver's objects, and hold the arrays they count.
    unsafe fn create(h: VkDevice, info: &Info) -> Result<Self, VkResult>;
}

pub(crate) unsafe extern "system" fn create<Info, T: Create<Info>>(
    h: VkDevice,
    info: *const Info,
    _alloc: *const VkAllocationCallbacks,
    out: *mut u64,
) -> VkResult {
    // SAFETY: the command's own terms, which are `Create`'s; a valid out
    // pointer.
    unsafe {
        match T::create(h, &*info) {
            Ok(made) => {
                *out = new_handle(made);
                VK_SUCCESS
            }
            Err(r) => r,
        }
    }
}

pub(crate) unsafe extern "system" fn destroy<T>(
    _h: VkDevice,
    object: u64,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's object, no longer in use.
    unsafe { drop_handle::<T>(object) };
}

/// # Safety
/// `h` came from `new_handle::<T>` and is live.
pub(crate) unsafe fn handle<'a, T>(h: u64) -> &'a T {
    // SAFETY: per the contract above.
    unsafe { &*(h as *const T) }
}

/// # Safety
/// As `handle`, and the caller holds exclusive access (Vulkan external
/// synchronization).
pub(crate) unsafe fn handle_mut<'a, T>(h: u64) -> &'a mut T {
    // SAFETY: per the contract above.
    unsafe { &mut *(h as *mut T) }
}

/// # Safety
/// As `handle`; the handle is dead afterwards. A null handle is ignored, as
/// Vulkan's destroy commands require.
pub(crate) unsafe fn drop_handle<T>(h: u64) -> Option<T> {
    // SAFETY: per the contract above.
    (h != 0).then(|| *unsafe { Box::from_raw(h as *mut T) })
}

pub(crate) fn new_shared<T>(obj: T) -> u64 {
    Arc::into_raw(Arc::new(obj)) as u64
}

/// # Safety
/// `h` came from `new_shared::<T>` and is live.
pub(crate) unsafe fn shared<'a, T>(h: u64) -> &'a T {
    // SAFETY: per the contract above.
    unsafe { &*(h as *const T) }
}

/// Another owner of what `h` names.
///
/// # Safety
/// As `shared`.
pub(crate) unsafe fn own<T>(h: u64) -> Arc<T> {
    // SAFETY: per the contract above, the handle holds one count.
    unsafe {
        Arc::increment_strong_count(h as *const T);
        Arc::from_raw(h as *const T)
    }
}

/// # Safety
/// As `shared`; the handle is dead afterwards. A null handle is ignored.
pub(crate) unsafe fn drop_shared<T>(h: u64) {
    if h != 0 {
        // SAFETY: per the contract above.
        drop(unsafe { Arc::from_raw(h as *const T) });
    }
}

/// Write `items` into a Vulkan two-call enumeration (`pCount`, `pItems`).
///
/// # Safety
/// `count` is valid; `out`, when not null, holds `*count` items.
pub(crate) unsafe fn enumerate<T: Copy>(items: &[T], count: *mut u32, out: *mut T) -> i32 {
    // SAFETY: per the contract above.
    unsafe { enumerate_into(items.len(), count, out, |i, to| *to = items[i]) }
}

/// A two-call enumeration of `n` items that `fill` writes into the
/// caller's own, by index: structures the caller has headed keep their
/// `sType` and `pNext`.
///
/// # Safety
/// As `enumerate`.
pub(crate) unsafe fn enumerate_into<T>(
    n: usize,
    count: *mut u32,
    out: *mut T,
    mut fill: impl FnMut(usize, &mut T),
) -> i32 {
    // SAFETY: per the contract above.
    unsafe {
        if out.is_null() {
            *count = n as u32;
            return VK_SUCCESS;
        }
        let held = (*count as usize).min(n);
        for i in 0..held {
            fill(i, &mut *out.add(i));
        }
        *count = held as u32;
        if held < n { VK_INCOMPLETE } else { VK_SUCCESS }
    }
}
