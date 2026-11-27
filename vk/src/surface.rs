use core::ffi::c_void;
use std::sync::{Mutex, MutexGuard};

use super::advert;
use super::handle::{dispatchable, drop_handle, enumerate, handle, new_handle};
use super::physical::{PhysicalDevice, image_format_properties, max_extent};
use super::vk_defs::{
    VK_COLOR_SPACE_PASS_THROUGH_EXT, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR,
    VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR, VK_COMPOSITE_ALPHA_PRE_MULTIPLIED_BIT_KHR,
    VK_DEVICE_GROUP_PRESENT_MODE_LOCAL_BIT_KHR, VK_ERROR_SURFACE_LOST_KHR,
    VK_FORMAT_A2B10G10R10_UNORM_PACK32, VK_FORMAT_A2R10G10B10_UNORM_PACK32,
    VK_FORMAT_B8G8R8A8_SRGB, VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_R8G8B8A8_SRGB,
    VK_FORMAT_R8G8B8A8_UNORM, VK_IMAGE_TILING_LINEAR, VK_IMAGE_TYPE_2D,
    VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT,
    VK_IMAGE_USAGE_SAMPLED_BIT, VK_IMAGE_USAGE_STORAGE_BIT, VK_IMAGE_USAGE_TRANSFER_DST_BIT,
    VK_IMAGE_USAGE_TRANSFER_SRC_BIT, VK_MAX_DEVICE_GROUP_SIZE, VK_PRESENT_MODE_FIFO_KHR,
    VK_PRESENT_MODE_MAILBOX_KHR, VK_SUCCESS, VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR,
    VkAllocationCallbacks, VkBool32, VkColorSpaceKHR, VkCompositeAlphaFlagsKHR, VkDevice,
    VkDeviceGroupPresentCapabilitiesKHR, VkDeviceGroupPresentModeFlagsKHR, VkExtent2D, VkFormat,
    VkImageUsageFlags, VkInstance, VkOffset2D, VkPhysicalDevice, VkPresentModeKHR, VkRect2D,
    VkResult, VkSurfaceCapabilitiesKHR, VkSurfaceFormatKHR, VkSurfaceKHR,
    VkWaylandSurfaceCreateInfoKHR,
};
use super::wayland::Connection;

pub(crate) struct Surface {
    conn: Result<Mutex<Connection>, &'static str>,
}

impl Surface {
    /// The compositor, held for one call: one thread dispatches the
    /// driver's queue at a time.
    pub(crate) fn conn(&self) -> Result<MutexGuard<'_, Connection>, VkResult> {
        match &self.conn {
            Ok(c) => Ok(c.lock().unwrap_or_else(|e| e.into_inner())),
            Err(why) => {
                eprintln!("[stel-vk] presenting: {why}");
                Err(VK_ERROR_SURFACE_LOST_KHR)
            }
        }
    }
}

/// `fourcc_code` (`drm_fourcc.h`): the code's four letters, first lowest.
const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*code)
}

/// A colour format a swapchain is made in, and the drm formats of the same
/// bytes the compositor reads it as: alpha ignored, and alpha premultiplied.
pub(crate) struct Shown {
    pub format: VkFormat,
    pub opaque: u32,
    pub alpha: u32,
}

/// sRGB first and 8-bit before 10-bit, as mesa lists them: applications
/// take the first.
pub(crate) const FORMATS: [Shown; 6] = [
    Shown {
        format: VK_FORMAT_B8G8R8A8_SRGB,
        opaque: fourcc(b"XR24"),
        alpha: fourcc(b"AR24"),
    },
    Shown {
        format: VK_FORMAT_B8G8R8A8_UNORM,
        opaque: fourcc(b"XR24"),
        alpha: fourcc(b"AR24"),
    },
    Shown {
        format: VK_FORMAT_R8G8B8A8_SRGB,
        opaque: fourcc(b"XB24"),
        alpha: fourcc(b"AB24"),
    },
    Shown {
        format: VK_FORMAT_R8G8B8A8_UNORM,
        opaque: fourcc(b"XB24"),
        alpha: fourcc(b"AB24"),
    },
    Shown {
        format: VK_FORMAT_A2R10G10B10_UNORM_PACK32,
        opaque: fourcc(b"XR30"),
        alpha: fourcc(b"AR30"),
    },
    Shown {
        format: VK_FORMAT_A2B10G10R10_UNORM_PACK32,
        opaque: fourcc(b"XB30"),
        alpha: fourcc(b"AB30"),
    },
];

/// Wayland tells the compositor nothing of colour without a protocol for
/// it, so the bytes go as they are: sRGB is what a compositor assumes, and
/// pass-through says so (zink asks for it on wayland).
fn color_spaces() -> Vec<VkColorSpaceKHR> {
    let mut v = vec![VK_COLOR_SPACE_SRGB_NONLINEAR_KHR];
    if advert::shown(advert::SWAPCHAIN_COLOR_SPACE) {
        v.push(VK_COLOR_SPACE_PASS_THROUGH_EXT);
    }
    v
}

/// The formats a swapchain on `conn`'s surface is made in: those whose
/// both readings the compositor takes linear, so either composite alpha
/// works, in every colour space.
pub(crate) fn formats(conn: &Connection) -> Vec<VkSurfaceFormatKHR> {
    let spaces = color_spaces();
    FORMATS
        .iter()
        .filter(|s| conn.takes(s.opaque) && conn.takes(s.alpha))
        .flat_map(|s| {
            spaces.iter().map(|&space| VkSurfaceFormatKHR {
                format: s.format,
                colorSpace: space,
            })
        })
        .collect()
}

/// Images a swapchain holds at least: one the compositor shows, one drawn
/// into, and one the compositor has not yet released when the next is
/// shown. FIFO waits for the refresh before showing, so no image waits
/// queued and mailbox needs none more.
pub(crate) const MIN_IMAGES: u32 = 3;

pub(crate) const PRESENT_MODES: [VkPresentModeKHR; 2] =
    [VK_PRESENT_MODE_FIFO_KHR, VK_PRESENT_MODE_MAILBOX_KHR];

pub(crate) const COMPOSITE_ALPHA: VkCompositeAlphaFlagsKHR =
    VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR | VK_COMPOSITE_ALPHA_PRE_MULTIPLIED_BIT_KHR;

/// The usages a swapchain image may have: a swapchain image is a linear
/// image, so those every format's linear image takes.
pub(crate) fn usage(vram: u64) -> VkImageUsageFlags {
    [
        VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
        VK_IMAGE_USAGE_TRANSFER_DST_BIT,
        VK_IMAGE_USAGE_SAMPLED_BIT,
        VK_IMAGE_USAGE_STORAGE_BIT,
        VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
        VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT,
    ]
    .into_iter()
    .filter(|&u| {
        FORMATS.iter().all(|s| {
            image_format_properties(
                s.format,
                VK_IMAGE_TYPE_2D,
                VK_IMAGE_TILING_LINEAR,
                u,
                0,
                vram,
            )
            .is_some()
        })
    })
    .fold(0, |all, u| all | u)
}

/// What a swapchain may be: the size is the swapchain's own, as on
/// wayland the surface takes the size of what is shown on it.
fn capabilities(vram: u64) -> VkSurfaceCapabilitiesKHR {
    let side = max_extent();
    VkSurfaceCapabilitiesKHR {
        minImageCount: MIN_IMAGES,
        maxImageCount: 0,
        currentExtent: VkExtent2D {
            width: u32::MAX,
            height: u32::MAX,
        },
        minImageExtent: VkExtent2D {
            width: 1,
            height: 1,
        },
        maxImageExtent: VkExtent2D {
            width: side,
            height: side,
        },
        maxImageArrayLayers: 1,
        supportedTransforms: VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR,
        currentTransform: VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR,
        supportedCompositeAlpha: COMPOSITE_ALPHA,
        supportedUsageFlags: usage(vram),
    }
}

/// # Safety
/// `h` is this driver's physical device.
pub(crate) unsafe fn vram(h: VkPhysicalDevice) -> u64 {
    // SAFETY: per the contract above.
    unsafe { dispatchable::<PhysicalDevice>(h) }
        .shared
        .props
        .vram_size_bytes
}

pub(crate) unsafe extern "system" fn create_wayland_surface(
    _i: VkInstance,
    info: *const VkWaylandSurfaceCreateInfoKHR,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkSurfaceKHR,
) -> VkResult {
    // SAFETY: a valid info naming the application's display and surface;
    // a valid out pointer.
    unsafe {
        let info = &*info;
        let conn = Connection::new(info.display, info.surface).map(Mutex::new);
        if let Err(why) = &conn {
            eprintln!("[stel-vk] a wayland surface cannot be presented to: {why}");
        }
        *out = new_handle(Surface { conn });
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_surface(
    _i: VkInstance,
    s: VkSurfaceKHR,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's surface, its swapchains already destroyed.
    unsafe { drop_handle::<Surface>(s) };
}

pub(crate) unsafe extern "system" fn get_wayland_presentation_support(
    _p: VkPhysicalDevice,
    family: u32,
    _display: *mut c_void,
) -> VkBool32 {
    (family == 0) as VkBool32
}

pub(crate) unsafe extern "system" fn get_surface_support(
    _p: VkPhysicalDevice,
    family: u32,
    s: VkSurfaceKHR,
    out: *mut VkBool32,
) -> VkResult {
    // SAFETY: this driver's surface; a valid out pointer.
    unsafe {
        let surface = handle::<Surface>(s);
        let shown = surface.conn().is_ok_and(|c| !formats(&c).is_empty());
        *out = (family == 0 && shown) as VkBool32;
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn get_surface_capabilities(
    p: VkPhysicalDevice,
    s: VkSurfaceKHR,
    out: *mut VkSurfaceCapabilitiesKHR,
) -> VkResult {
    // SAFETY: this driver's objects; a valid out pointer.
    unsafe {
        if let Err(r) = handle::<Surface>(s).conn() {
            return r;
        }
        *out = capabilities(vram(p));
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn get_surface_formats(
    _p: VkPhysicalDevice,
    s: VkSurfaceKHR,
    count: *mut u32,
    out: *mut VkSurfaceFormatKHR,
) -> VkResult {
    // SAFETY: this driver's surface; the caller's two-call buffers.
    unsafe {
        match handle::<Surface>(s).conn() {
            Ok(conn) => enumerate(&formats(&conn), count, out),
            Err(r) => r,
        }
    }
}

pub(crate) unsafe extern "system" fn get_surface_present_modes(
    _p: VkPhysicalDevice,
    s: VkSurfaceKHR,
    count: *mut u32,
    out: *mut VkPresentModeKHR,
) -> VkResult {
    // SAFETY: this driver's surface; the caller's two-call buffers.
    unsafe {
        match handle::<Surface>(s).conn() {
            Ok(_) => enumerate(&PRESENT_MODES, count, out),
            Err(r) => r,
        }
    }
}

pub(crate) unsafe extern "system" fn get_device_group_surface_present_modes(
    _d: VkDevice,
    _s: VkSurfaceKHR,
    out: *mut VkDeviceGroupPresentModeFlagsKHR,
) -> VkResult {
    // SAFETY: a valid out pointer.
    unsafe { *out = VK_DEVICE_GROUP_PRESENT_MODE_LOCAL_BIT_KHR };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn get_device_group_present_capabilities(
    _d: VkDevice,
    out: *mut VkDeviceGroupPresentCapabilitiesKHR,
) -> VkResult {
    // SAFETY: a valid out structure.
    unsafe {
        (*out).presentMask = [0; VK_MAX_DEVICE_GROUP_SIZE as usize];
        (*out).presentMask[0] = 1;
        (*out).modes = VK_DEVICE_GROUP_PRESENT_MODE_LOCAL_BIT_KHR;
    }
    VK_SUCCESS
}

/// The surface's size is the swapchain's, so where it shows is unknown:
/// the whole of any size.
pub(crate) unsafe extern "system" fn get_present_rectangles(
    _p: VkPhysicalDevice,
    _s: VkSurfaceKHR,
    count: *mut u32,
    out: *mut VkRect2D,
) -> VkResult {
    let all = VkRect2D {
        offset: VkOffset2D { x: 0, y: 0 },
        extent: VkExtent2D {
            width: u32::MAX,
            height: u32::MAX,
        },
    };
    // SAFETY: the caller's two-call buffers.
    unsafe { enumerate(&[all], count, out) }
}
