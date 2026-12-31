use core::cell::Cell;
use core::ffi::{CStr, c_char, c_void};
use core::sync::atomic::{AtomicI32, AtomicPtr, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use stel_vk::File;
use stel_vk::cmd::said;

use crate::context::{Context, Loss, Names, Ref, Seat, Share, even_lost, handles, sit, with};
use crate::egl_defs::{
    EGL_ALPHA_MASK_SIZE, EGL_ALPHA_SIZE, EGL_BACK_BUFFER, EGL_BAD_ACCESS, EGL_BAD_ALLOC,
    EGL_BAD_ATTRIBUTE, EGL_BAD_CONFIG, EGL_BAD_CONTEXT, EGL_BAD_DISPLAY, EGL_BAD_MATCH,
    EGL_BAD_NATIVE_PIXMAP, EGL_BAD_NATIVE_WINDOW, EGL_BAD_PARAMETER, EGL_BAD_SURFACE,
    EGL_BIND_TO_TEXTURE_RGB, EGL_BIND_TO_TEXTURE_RGBA, EGL_BLUE_SIZE, EGL_BUFFER_SIZE,
    EGL_CLIENT_APIS, EGL_COLOR_BUFFER_TYPE, EGL_CONDITION_SATISFIED, EGL_CONFIG_CAVEAT,
    EGL_CONFIG_ID, EGL_CONFORMANT, EGL_CONTEXT_CLIENT_TYPE, EGL_CONTEXT_CLIENT_VERSION,
    EGL_CONTEXT_FLAGS_KHR, EGL_CONTEXT_MAJOR_VERSION, EGL_CONTEXT_MINOR_VERSION,
    EGL_CONTEXT_OPENGL_DEBUG, EGL_CONTEXT_OPENGL_RESET_NOTIFICATION_STRATEGY_EXT,
    EGL_CONTEXT_OPENGL_ROBUST_ACCESS, EGL_CONTEXT_OPENGL_ROBUST_ACCESS_EXT, EGL_DEPTH_SIZE,
    EGL_DEVICE_EXT, EGL_DONT_CARE, EGL_DRM_DEVICE_FILE_EXT, EGL_DRM_RENDER_NODE_FILE_EXT,
    EGL_EXTENSIONS, EGL_GL_RENDERBUFFER_KHR, EGL_GL_TEXTURE_2D_KHR, EGL_GREEN_SIZE, EGL_HEIGHT,
    EGL_LEVEL, EGL_LINUX_DMA_BUF_EXT, EGL_LOSE_CONTEXT_ON_RESET_EXT, EGL_LUMINANCE_SIZE,
    EGL_MATCH_NATIVE_PIXMAP, EGL_MAX_PBUFFER_HEIGHT, EGL_MAX_PBUFFER_PIXELS, EGL_MAX_PBUFFER_WIDTH,
    EGL_MAX_SWAP_INTERVAL, EGL_MIN_SWAP_INTERVAL, EGL_NATIVE_RENDERABLE, EGL_NATIVE_VISUAL_ID,
    EGL_NATIVE_VISUAL_TYPE, EGL_NO_NATIVE_FENCE_FD_ANDROID, EGL_NONE, EGL_NOT_INITIALIZED,
    EGL_OPENGL_ES_API, EGL_OPENGL_ES2_BIT, EGL_OPENGL_ES3_BIT, EGL_PBUFFER_BIT,
    EGL_PLATFORM_DEVICE_EXT, EGL_PLATFORM_GBM_KHR, EGL_PLATFORM_SURFACELESS_MESA, EGL_READ,
    EGL_RED_SIZE, EGL_RENDER_BUFFER, EGL_RENDERABLE_TYPE, EGL_RGB_BUFFER, EGL_SAMPLE_BUFFERS,
    EGL_SAMPLES, EGL_SIGNALED, EGL_STENCIL_SIZE, EGL_SUCCESS, EGL_SURFACE_TYPE, EGL_SYNC_CONDITION,
    EGL_SYNC_FENCE_KHR, EGL_SYNC_NATIVE_FENCE_ANDROID, EGL_SYNC_NATIVE_FENCE_FD_ANDROID,
    EGL_SYNC_NATIVE_FENCE_SIGNALED_ANDROID, EGL_SYNC_PRIOR_COMMANDS_COMPLETE, EGL_SYNC_STATUS,
    EGL_SYNC_TYPE, EGL_TIMEOUT_EXPIRED, EGL_TRANSPARENT_BLUE_VALUE, EGL_TRANSPARENT_GREEN_VALUE,
    EGL_TRANSPARENT_RED_VALUE, EGL_TRANSPARENT_TYPE, EGL_TRUE, EGL_UNSIGNALED, EGL_VENDOR,
    EGL_VERSION, EGL_WIDTH, PFN_eglBindAPI, PFN_eglBindTexImage, PFN_eglChooseConfig,
    PFN_eglClientWaitSync, PFN_eglClientWaitSyncKHR, PFN_eglCopyBuffers, PFN_eglCreateContext,
    PFN_eglCreateImage, PFN_eglCreateImageKHR, PFN_eglCreatePbufferFromClientBuffer,
    PFN_eglCreatePbufferSurface, PFN_eglCreatePixmapSurface, PFN_eglCreateSync,
    PFN_eglCreateSyncKHR, PFN_eglCreateWindowSurface, PFN_eglDestroyContext, PFN_eglDestroyImage,
    PFN_eglDestroyImageKHR, PFN_eglDestroySurface, PFN_eglDestroySync, PFN_eglDestroySyncKHR,
    PFN_eglDupNativeFenceFDANDROID, PFN_eglGetConfigAttrib, PFN_eglGetConfigs,
    PFN_eglGetCurrentContext, PFN_eglGetCurrentDisplay, PFN_eglGetCurrentSurface, PFN_eglGetError,
    PFN_eglGetSyncAttrib, PFN_eglInitialize, PFN_eglMakeCurrent, PFN_eglQueryAPI,
    PFN_eglQueryContext, PFN_eglQueryDeviceAttribEXT, PFN_eglQueryDeviceStringEXT,
    PFN_eglQueryDevicesEXT, PFN_eglQueryDisplayAttribEXT, PFN_eglQueryDmaBufFormatsEXT,
    PFN_eglQueryDmaBufModifiersEXT, PFN_eglQueryString, PFN_eglQuerySurface,
    PFN_eglReleaseTexImage, PFN_eglReleaseThread, PFN_eglSurfaceAttrib, PFN_eglSwapBuffers,
    PFN_eglSwapInterval, PFN_eglTerminate, PFN_eglWaitClient, PFN_eglWaitGL, PFN_eglWaitNative,
    PFN_eglWaitSync, PFN_eglWaitSyncKHR,
};
use crate::format::sized;
use crate::framebuffer::{Attached, lock};
use crate::gl_defs::{GL_DEPTH24_STENCIL8, GL_RGB8, GL_RGBA8, GL_TEXTURE_2D};
use crate::gpu::{Gpu, Live, same_memory};
use crate::sync::{End, Fence};
use crate::texture::Store;
use crate::{api, door, gbm, report};

type Void = *const c_void;
type Handle = *mut c_void;

/// `__EGLapiExports` of glvnd's `libeglabi.h`.
#[repr(C)]
pub(crate) struct Exports {
    thread_init: Option<unsafe extern "C" fn()>,
    current: [Void; 5],
    fetch: Option<unsafe extern "C" fn(Handle, i32) -> Void>,
    set_error: Option<unsafe extern "C" fn(i32)>,
    set_last_vendor: Option<unsafe extern "C" fn(Handle) -> u32>,
    of_display: Option<unsafe extern "C" fn(Handle) -> Handle>,
    of_device: Option<unsafe extern "C" fn(Handle) -> Handle>,
    set_device: Option<unsafe extern "C" fn(Handle, Handle) -> u32>,
}

/// `__EGLapiImports`.
#[repr(C)]
pub(crate) struct Imports {
    platform_display: unsafe extern "C" fn(u32, Handle, *const isize) -> Handle,
    supports: unsafe extern "C" fn(u32) -> u32,
    vendor_string: unsafe extern "C" fn(i32) -> *const c_char,
    address: unsafe extern "C" fn(*const c_char) -> Void,
    dispatch: unsafe extern "C" fn(*const c_char) -> Void,
    set_index: unsafe extern "C" fn(*const c_char, i32),
    patches: [Void; 4],
    platform_of: Option<unsafe extern "C" fn(Handle) -> u32>,
}

static EXPORTS: AtomicPtr<Exports> = AtomicPtr::new(core::ptr::null_mut());

thread_local! {
    static ERROR: Cell<i32> = const { Cell::new(EGL_SUCCESS) };
}

const NONE: Handle = core::ptr::null_mut();

fn fail<T: Default>(error: i32) -> T {
    ERROR.set(error);
    T::default()
}

fn guarded<T: Default>(call: impl FnOnce() -> T) -> T {
    door(|| fail(EGL_BAD_ALLOC), call)
}

fn good() -> u32 {
    ERROR.set(EGL_SUCCESS);
    EGL_TRUE as u32
}

/// What the program's handles name: a stale or a foreign one names nothing.
type Table<T> = LazyLock<Mutex<Names<T>>>;

static CONTEXTS: Table<ContextHandle> = LazyLock::new(Mutex::default);
static SURFACES: Table<Surface> = LazyLock::new(Mutex::default);
static IMAGES: Table<Store> = LazyLock::new(Mutex::default);
static SYNCS: Table<Sync> = LazyLock::new(Mutex::default);

fn give<T>(to: &Table<T>, x: Arc<T>) -> Handle {
    good();
    core::ptr::without_provenance_mut(lock(to).add(x) as usize)
}

fn named<T>(of: &Table<T>, h: Handle, error: i32) -> Option<Arc<T>> {
    let found = u32::try_from(h.addr()).ok().and_then(|h| lock(of).get(h));
    found.or_else(|| fail(error))
}

fn destroy<T>(of: &Table<T>, h: Handle, error: i32) -> u32 {
    let gone = u32::try_from(h.addr())
        .ok()
        .and_then(|h| lock(of).remove(h));
    gone.map_or_else(|| fail(error), |_| good())
}

/// # Safety
/// `out` has room for `most`, or is null, and `n` for one.
unsafe fn offer<T: Copy>(all: &[T], most: i32, out: *mut T, n: *mut i32) {
    // SAFETY: per the contract above.
    unsafe {
        api::room(out, most)
            .iter_mut()
            .zip(all)
            .for_each(|(to, x)| *to = *x);
        *n = if most == 0 {
            all.len()
        } else {
            all.len().min(most as usize)
        } as i32;
    }
}

struct Display {
    platform: u32,
    native: usize,
    gpu: Live,
}

static DISPLAYS: Mutex<Vec<&'static Display>> = Mutex::new(Vec::new());

fn display(h: Handle) -> Option<&'static Display> {
    let all = lock(&DISPLAYS);
    all.iter()
        .copied()
        .find(|&d| core::ptr::eq(d, h.cast_const().cast()))
}

fn opened(h: Handle) -> Option<Arc<Gpu>> {
    let Some(d) = display(h) else {
        return fail(EGL_BAD_DISPLAY);
    };
    d.gpu.get().or_else(|| fail(EGL_NOT_INITIALIZED))
}

struct Config {
    alpha: i32,
    depth: i32,
    stencil: i32,
    visual: u32,
}

static CONFIGS: [Config; 4] = {
    const fn of(alpha: i32, visual: u32, [depth, stencil]: [i32; 2]) -> Config {
        Config {
            alpha,
            depth,
            stencil,
            visual,
        }
    }
    [
        of(8, gbm::ARGB8888, [0, 0]),
        of(0, gbm::XRGB8888, [0, 0]),
        of(8, gbm::ARGB8888, [24, 8]),
        of(0, gbm::XRGB8888, [24, 8]),
    ]
};

fn config(h: Handle) -> Option<&'static Config> {
    CONFIGS.get((h as usize).checked_sub(1)?)
}

fn attribute(i: usize, c: &Config, name: i32) -> Option<i32> {
    Some(match name {
        EGL_CONFIG_ID => i as i32 + 1,
        EGL_BUFFER_SIZE => 24 + c.alpha,
        EGL_RED_SIZE | EGL_GREEN_SIZE | EGL_BLUE_SIZE => 8,
        EGL_ALPHA_SIZE => c.alpha,
        EGL_DEPTH_SIZE => c.depth,
        EGL_STENCIL_SIZE => c.stencil,
        EGL_COLOR_BUFFER_TYPE => EGL_RGB_BUFFER,
        EGL_CONFIG_CAVEAT | EGL_TRANSPARENT_TYPE => EGL_NONE,
        EGL_CONFORMANT | EGL_RENDERABLE_TYPE => EGL_OPENGL_ES2_BIT | EGL_OPENGL_ES3_BIT,
        EGL_SURFACE_TYPE => EGL_PBUFFER_BIT,
        EGL_NATIVE_VISUAL_ID => c.visual as i32,
        EGL_MAX_PBUFFER_WIDTH | EGL_MAX_PBUFFER_HEIGHT => 16384,
        EGL_MAX_PBUFFER_PIXELS => 16384 * 16384,
        EGL_MAX_SWAP_INTERVAL => 1,
        EGL_NATIVE_RENDERABLE
        | EGL_NATIVE_VISUAL_TYPE
        | EGL_SAMPLES
        | EGL_SAMPLE_BUFFERS
        | EGL_LEVEL
        | EGL_LUMINANCE_SIZE
        | EGL_ALPHA_MASK_SIZE
        | EGL_BIND_TO_TEXTURE_RGB
        | EGL_BIND_TO_TEXTURE_RGBA
        | EGL_MIN_SWAP_INTERVAL
        | EGL_TRANSPARENT_RED_VALUE
        | EGL_TRANSPARENT_GREEN_VALUE
        | EGL_TRANSPARENT_BLUE_VALUE => 0,
        _ => return None,
    })
}

/// # Safety
/// `p` is one, or null.
unsafe fn pairs<T: Copy + Into<i64>>(mut p: *const T) -> Vec<(i32, i64)> {
    let mut out = Vec::new();
    // SAFETY: per the contract above.
    unsafe {
        while !p.is_null() && (*p).into() != i64::from(EGL_NONE) {
            out.push(((*p).into() as i32, (*p.add(1)).into()));
            p = p.add(2);
        }
    }
    out
}

fn asked(of: &[(i32, i64)], name: i32) -> Option<i64> {
    of.iter().rev().find(|p| p.0 == name).map(|p| p.1)
}

struct Surface {
    color: Arc<Store>,
    depth: Option<Arc<Store>>,
}

struct ContextHandle {
    version: i32,
    config: usize,
    share: Ref<Share>,
    seat: Arc<Seat>,
}

struct Sync {
    ty: i32,
    fence: Fence,
}

pub(crate) fn image(h: Handle) -> Option<Arc<Store>> {
    lock(&IMAGES).get(u32::try_from(h.addr()).ok()?)
}

const EXTENSIONS: &CStr = c"EGL_ANDROID_native_fence_sync EGL_EXT_create_context_robustness \
EGL_EXT_image_dma_buf_import EGL_EXT_image_dma_buf_import_modifiers EGL_KHR_create_context EGL_KHR_fence_sync \
EGL_KHR_get_all_proc_addresses EGL_KHR_gl_renderbuffer_image EGL_KHR_gl_texture_2D_image \
EGL_KHR_image EGL_KHR_image_base EGL_KHR_no_config_context EGL_KHR_surfaceless_context \
EGL_KHR_wait_sync EGL_MESA_configless_context";
const CLIENT: &CStr = c"EGL_EXT_client_extensions EGL_EXT_device_base EGL_EXT_device_enumeration \
EGL_EXT_device_query EGL_EXT_platform_base EGL_KHR_client_get_all_proc_addresses";
const PLATFORMS: &CStr =
    c"EGL_EXT_platform_device EGL_KHR_platform_gbm EGL_MESA_platform_gbm EGL_MESA_platform_surfaceless";

unsafe extern "C" fn platform_display(platform: u32, native: Handle, _: *const isize) -> Handle {
    door(|| NONE, || find_display(platform, native))
}

fn find_display(platform: u32, native: Handle) -> Handle {
    const DEVICE: u32 = EGL_PLATFORM_DEVICE_EXT as u32;
    const GBM: u32 = EGL_PLATFORM_GBM_KHR as u32;
    const SURFACELESS: u32 = EGL_PLATFORM_SURFACELESS_MESA as u32;
    // glvnd names no platform where it does not know the variable's.
    let told = || said("EGL_PLATFORM").is_some_and(|p| p == "surfaceless");
    let platform = match platform as i32 {
        EGL_NONE if native.is_null() && told() => SURFACELESS,
        _ => platform,
    };
    let ours = match platform {
        SURFACELESS => true,
        GBM => gbm::ours(native),
        DEVICE => native == device(),
        _ => false,
    };
    if !ours {
        return NONE;
    }
    let native = native as usize;
    let mut all = lock(&DISPLAYS);
    let known = all
        .iter()
        .copied()
        .find(|d| d.platform == platform && d.native == native);
    let d: &'static Display = known.unwrap_or_else(|| {
        all.push(Box::leak(Box::new(Display {
            platform,
            native,
            gpu: Live::default(),
        })));
        all[all.len() - 1]
    });
    core::ptr::from_ref(d).cast_mut().cast()
}

unsafe extern "C" fn supports(api: u32) -> u32 {
    u32::from(api == EGL_OPENGL_ES_API as u32)
}

unsafe extern "C" fn vendor_string(name: i32) -> *const c_char {
    if name == 0 {
        PLATFORMS.as_ptr()
    } else {
        core::ptr::null()
    }
}

static DEVICE: u8 = 0;

fn device() -> Handle {
    (&raw const DEVICE).cast_mut().cast()
}

macro_rules! egl {
    ($($pfn:ident $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty =
        $($trust:ident)? => $body:expr;)*) => {
        $(unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            guarded(|| done!($($trust)? $body))
        })*

        fn built(name: &[u8]) -> Option<Void> {
            $(if name == &stringify!($pfn).as_bytes()[4..] {
                let f: $pfn = $name;
                return Some(f as Void);
            })*
            None
        }
    };
}

macro_rules! dispatched {
    ($($pfn:ident $name:ident $index:ident $by:ident($of:ident: Handle $(, $arg:ident: $ty:ty)*) -> $ret:ty;)*) => {
        $(static $index: AtomicI32 = AtomicI32::new(-1);

        unsafe extern "C" fn $name($of: Handle $(, $arg: $ty)*) -> $ret {
            // SAFETY: glvnd's functions, given before any name was asked for,
            // and the vendor's own, of the type its name has.
            unsafe {
                let Some(e) = EXPORTS.load(Ordering::Acquire).as_ref() else {
                    return Default::default();
                };
                if let Some(init) = e.thread_init {
                    init();
                }
                let vendor = e.$by.map_or(NONE, |f| f($of));
                if vendor.is_null() {
                    if let Some(set) = e.set_error {
                        set(EGL_BAD_DISPLAY);
                    }
                    return Default::default();
                }
                if let Some(set) = e.set_last_vendor {
                    set(vendor);
                }
                let index = $index.load(Ordering::Acquire);
                let f = e.fetch.map_or(core::ptr::null(), |f| f(vendor, index));
                if f.is_null() {
                    return Default::default();
                }
                (&raw const f).cast::<$pfn>().read()($of $(, $arg)*)
            }
        })*

        unsafe extern "C" fn dispatch(name: *const c_char) -> Void {
            // SAFETY: glvnd passes a name.
            let name = unsafe { CStr::from_ptr(name) }.to_bytes();
            $(if name == &stringify!($pfn).as_bytes()[4..] {
                return $name as $pfn as Void;
            })*
            core::ptr::null()
        }

        unsafe extern "C" fn set_index(name: *const c_char, index: i32) {
            // SAFETY: as above.
            let name = unsafe { CStr::from_ptr(name) }.to_bytes();
            $(if name == &stringify!($pfn).as_bytes()[4..] {
                $index.store(index, Ordering::Release);
            })*
        }
    };
}

dispatched! {
    PFN_eglCreateImageKHR to_create_image CREATE_IMAGE of_display(d: Handle, c: Handle, target: u32, of: Handle, attributes: *const i32) -> Handle;
    PFN_eglDestroyImageKHR to_destroy_image DESTROY_IMAGE of_display(d: Handle, i: Handle) -> u32;
    PFN_eglQueryDmaBufFormatsEXT to_formats FORMATS of_display(d: Handle, most: i32, formats: *mut i32, n: *mut i32) -> u32;
    PFN_eglQueryDmaBufModifiersEXT to_modifiers MODIFIERS of_display(d: Handle, format: i32, most: i32, modifiers: *mut u64, external: *mut u32, n: *mut i32) -> u32;
    PFN_eglCreateSyncKHR to_create_sync CREATE_SYNC of_display(d: Handle, ty: u32, attributes: *const i32) -> Handle;
    PFN_eglDestroySyncKHR to_destroy_sync DESTROY_SYNC of_display(d: Handle, s: Handle) -> u32;
    PFN_eglClientWaitSyncKHR to_client_wait CLIENT_WAIT of_display(d: Handle, s: Handle, flags: i32, ns: u64) -> i32;
    PFN_eglWaitSyncKHR to_wait_sync WAIT_SYNC of_display(d: Handle, s: Handle, flags: i32) -> i32;
    PFN_eglDupNativeFenceFDANDROID to_fence_fd FENCE_FD of_display(d: Handle, s: Handle) -> i32;
    PFN_eglQueryDeviceStringEXT to_device_string DEVICE_STRING of_device(d: Handle, name: i32) -> *const c_char;
    PFN_eglQueryDeviceAttribEXT to_device_attribute DEVICE_ATTRIBUTE of_device(d: Handle, name: i32, v: *mut isize) -> u32;
}

fn create_context(
    d: Handle,
    config: Handle,
    share: Option<&ContextHandle>,
    attributes: &[(i32, i64)],
) -> Handle {
    let Some(gpu) = opened(d) else { return NONE };
    let [mut major, mut minor] = [1, 0];
    let mut loss = Loss::Unwatched;
    for &(name, v) in attributes {
        match name {
            EGL_CONTEXT_MAJOR_VERSION => major = v as i32,
            EGL_CONTEXT_MINOR_VERSION => minor = v as i32,
            EGL_CONTEXT_OPENGL_RESET_NOTIFICATION_STRATEGY_EXT => {
                if v == i64::from(EGL_LOSE_CONTEXT_ON_RESET_EXT) {
                    loss = Loss::Unreported;
                }
            }
            EGL_CONTEXT_FLAGS_KHR
            | EGL_CONTEXT_OPENGL_DEBUG
            | EGL_CONTEXT_OPENGL_ROBUST_ACCESS
            | EGL_CONTEXT_OPENGL_ROBUST_ACCESS_EXT => {}
            _ => return fail(EGL_BAD_ATTRIBUTE),
        }
    }
    if !matches!([major, minor], [2 | 3, 0]) {
        return fail(EGL_BAD_MATCH);
    }
    let share = match share {
        Some(held) => {
            let mut share = lock(&held.share);
            if !same_memory(&share.gpu, &gpu) {
                *share = Share::new(Arc::clone(&gpu));
            }
            Arc::clone(&held.share)
        }
        None => Arc::new(Mutex::new(Share::new(Arc::clone(&gpu)))),
    };
    let context = Context::new(gpu, Arc::clone(&share), loss);
    let handle = ContextHandle {
        version: major,
        config: config as usize,
        share,
        seat: Arc::new(Mutex::new(Some(Box::new(context)))),
    };
    give(&CONTEXTS, Arc::new(handle))
}

fn make(context: Handle, surfaces: [Handle; 2]) -> u32 {
    let held = if context.is_null() {
        None
    } else {
        let Some(c) = named(&CONTEXTS, context, EGL_BAD_CONTEXT) else {
            return 0;
        };
        Some(Arc::clone(&c.seat))
    };
    let mut of = [None, None];
    for (s, h) in of.iter_mut().zip(surfaces).filter(|(_, h)| !h.is_null()) {
        *s = named(&SURFACES, h, EGL_BAD_SURFACE);
        if s.is_none() {
            return 0;
        }
    }
    let [draw, read] = surfaces.map(|h| h.addr());
    if !sit(held, [context.addr(), draw, read]) {
        return fail(EGL_BAD_ACCESS);
    }
    even_lost(|c| {
        let of = of.map(|s| s.filter(|s| same_memory(&s.color.mem.gpu, &c.gpu)));
        for (window, s) in c.windows.iter().zip(&of) {
            let mut fb = lock(window);
            fb.colors[0] = s.as_ref().map(|s| Attached::Surface(Arc::clone(&s.color)));
            fb.depth = s
                .as_ref()
                .and_then(|s| s.depth.clone())
                .map(Attached::Surface);
            fb.stencil = fb.depth.clone();
        }
        if let [Some(s), _] = &of
            && c.state.viewport == [0; 4]
        {
            c.state.viewport = [0, 0, s.color.size[0] as i32, s.color.size[1] as i32];
            c.state.scissor = c.state.viewport;
        }
    });
    good()
}

fn create_image(d: Handle, target: u32, of: Handle, attributes: &[(i32, i64)]) -> Handle {
    let Some(gpu) = opened(d) else { return NONE };
    let of = of as usize as u32;
    let store = match target as i32 {
        EGL_LINUX_DMA_BUF_EXT => gbm::import(&gpu, |name| asked(attributes, name)),
        EGL_GL_TEXTURE_2D_KHR => with(|c| {
            let t = lock(&c.share).textures.get(of)?;
            lock(&t).store.clone()
        }),
        EGL_GL_RENDERBUFFER_KHR => with(|c| {
            let r = lock(&c.share).renderbuffers.get(of)?;
            lock(&r).store.clone()
        }),
        _ => None,
    };
    store.map_or_else(|| fail(EGL_BAD_MATCH), |store| give(&IMAGES, store))
}

/// # Safety
/// A file its attributes name is the caller's to give.
unsafe fn create_sync(d: Handle, ty: u32, attributes: &[(i32, i64)]) -> Handle {
    let Some(gpu) = opened(d) else { return NONE };
    let file = asked(attributes, EGL_SYNC_NATIVE_FENCE_FD_ANDROID)
        .map(|fd| fd as i32)
        .filter(|&fd| fd != EGL_NO_NATIVE_FENCE_FD_ANDROID);
    let ty = ty as i32;
    let fence = match (ty, file) {
        (EGL_SYNC_NATIVE_FENCE_ANDROID, Some(fd)) => {
            // SAFETY: per the contract above.
            let end = End::Theirs(unsafe { File::own(fd) });
            Some(Fence { gpu, end })
        }
        (EGL_SYNC_FENCE_KHR | EGL_SYNC_NATIVE_FENCE_ANDROID, None) => even_lost(Context::fence),
        _ => return fail(EGL_BAD_ATTRIBUTE),
    };
    match fence {
        Some(fence) => give(&SYNCS, Arc::new(Sync { ty, fence })),
        None => fail(EGL_BAD_MATCH),
    }
}

fn waited(s: Handle, ns: u64) -> i32 {
    match named(&SYNCS, s, EGL_BAD_PARAMETER) {
        Some(s) if s.fence.wait(ns) => EGL_CONDITION_SATISFIED,
        Some(_) => EGL_TIMEOUT_EXPIRED,
        None => 0,
    }
}

fn waited_for(s: Handle) -> u32 {
    let Some(s) = named(&SYNCS, s, EGL_BAD_PARAMETER) else {
        return 0;
    };
    if let End::Theirs(file) = &s.fence.end
        && let Some(file) = File::copy_of(file.fd())
    {
        with(|c| c.rec.wait_for(file));
    }
    good()
}

egl! {
    PFN_eglGetError get_error() -> i32 = => ERROR.replace(EGL_SUCCESS);
    PFN_eglInitialize initialize(d: Handle, major: *mut i32, minor: *mut i32) -> u32 = unsafe => {
        let Some(d) = display(d) else { return fail(EGL_BAD_DISPLAY) };
        if !d.gpu.open() {
            return fail(EGL_NOT_INITIALIZED);
        }
        for (to, v) in [(major, 1), (minor, 5)] {
            if !to.is_null() {
                *to = v;
            }
        }
        good()
    };
    PFN_eglTerminate terminate(d: Handle) -> u32 = => {
        let Some(d) = display(d) else { return fail(EGL_BAD_DISPLAY) };
        d.gpu.close();
        good()
    };
    PFN_eglQueryString query_string(d: Handle, name: i32) -> *const c_char = => {
        if d.is_null() && name == EGL_EXTENSIONS {
            good();
            return CLIENT.as_ptr();
        }
        if display(d).is_none() {
            return fail(EGL_BAD_DISPLAY);
        }
        good();
        match name {
            EGL_VENDOR => c"stel".as_ptr(),
            EGL_VERSION => c"1.5 stel".as_ptr(),
            EGL_CLIENT_APIS => c"OpenGL_ES".as_ptr(),
            EGL_EXTENSIONS => EXTENSIONS.as_ptr(),
            _ => {
                fail(EGL_BAD_PARAMETER)
            }
        }
    };
    PFN_eglGetConfigs get_configs(d: Handle, out: *mut Handle, most: i32, n: *mut i32) -> u32 = unsafe => {
        choose_config(d, core::ptr::null(), out, most, n)
    };
    PFN_eglChooseConfig choose_config(d: Handle, attributes: *const i32, out: *mut Handle, most: i32, n: *mut i32) -> u32 = unsafe => {
        if opened(d).is_none() {
            return 0;
        }
        let want = pairs(attributes);
        let fits = |i: usize, c: &Config| want.iter().all(|&(name, v)| {
            let Some(has) = attribute(i, c, name) else { return name == EGL_MATCH_NATIVE_PIXMAP };
            let v = v as i32;
            match name {
                _ if v == EGL_DONT_CARE => true,
                EGL_SURFACE_TYPE | EGL_RENDERABLE_TYPE | EGL_CONFORMANT => {
                    has & v == v
                }
                EGL_RED_SIZE | EGL_GREEN_SIZE | EGL_BLUE_SIZE | EGL_ALPHA_SIZE | EGL_DEPTH_SIZE
                | EGL_STENCIL_SIZE | EGL_BUFFER_SIZE | EGL_SAMPLES | EGL_SAMPLE_BUFFERS => has >= v,
                _ => has == v,
            }
        });
        let found: Vec<usize> = (0..CONFIGS.len()).filter(|&i| fits(i, &CONFIGS[i])).collect();
        let mut count = found.len();
        if !out.is_null() {
            count = count.min(most.max(0) as usize);
            let to = api::room(out, most).iter_mut();
            to.zip(found).for_each(|(to, i)| *to = (i + 1) as Handle);
        }
        if n.is_null() {
            return fail(EGL_BAD_PARAMETER);
        }
        *n = count as i32;
        good()
    };
    PFN_eglGetConfigAttrib config_attribute(_d: Handle, h: Handle, name: i32, v: *mut i32) -> u32 = unsafe => {
        let Some(c) = config(h) else { return fail(EGL_BAD_CONFIG) };
        let Some(has) = attribute(h as usize - 1, c, name) else { return fail(EGL_BAD_ATTRIBUTE) };
        *v = has;
        good()
    };
    PFN_eglBindAPI bind_api(api: u32) -> u32 = unsafe => match supports(api) {
        0 => fail(EGL_BAD_PARAMETER),
        _ => good(),
    };
    PFN_eglQueryAPI query_api() -> u32 = => EGL_OPENGL_ES_API as u32;
    PFN_eglCreateContext new_context(d: Handle, config: Handle, share: Handle, attributes: *const i32) -> Handle = unsafe => {
        let shared = (!share.is_null()).then(|| named(&CONTEXTS, share, EGL_BAD_CONTEXT));
        if let Some(None) = shared {
            return NONE;
        }
        create_context(d, config, shared.flatten().as_deref(), &pairs(attributes))
    };
    PFN_eglDestroyContext destroy_context(_d: Handle, h: Handle) -> u32 = => destroy(&CONTEXTS, h, EGL_BAD_CONTEXT);
    PFN_eglQueryContext query_context(_d: Handle, h: Handle, name: i32, v: *mut i32) -> u32 = unsafe => {
        let Some(c) = named(&CONTEXTS, h, EGL_BAD_CONTEXT) else { return 0 };
        *v = match name {
            EGL_CONFIG_ID => c.config as i32,
            EGL_CONTEXT_CLIENT_TYPE => EGL_OPENGL_ES_API,
            EGL_CONTEXT_CLIENT_VERSION => c.version,
            EGL_RENDER_BUFFER => EGL_BACK_BUFFER,
            _ => return fail(EGL_BAD_ATTRIBUTE),
        };
        good()
    };
    PFN_eglMakeCurrent make_it_current(_d: Handle, draw: Handle, read: Handle, h: Handle) -> u32 = => make(h, [draw, read]);
    PFN_eglGetCurrentContext current_context() -> Handle = => core::ptr::without_provenance_mut(handles()[0]);
    PFN_eglGetCurrentSurface current_surface(which: i32) -> Handle = => {
        let [_, draw, read] = handles();
        core::ptr::without_provenance_mut(if which == EGL_READ { read } else { draw })
    };
    PFN_eglGetCurrentDisplay current_display() -> Handle = => NONE;
    PFN_eglCreatePbufferSurface pbuffer(d: Handle, h: Handle, attributes: *const i32) -> Handle = unsafe => {
        let Some(gpu) = opened(d) else { return NONE };
        let Some(c) = config(h) else { return fail(EGL_BAD_CONFIG) };
        let of = pairs(attributes);
        let side = |name| asked(&of, name).unwrap_or(0).clamp(1, 16384) as u32;
        let size = [side(EGL_WIDTH), side(EGL_HEIGHT), 1];
        let store = |gl| {
            let fmt = sized(gl)?;
            Store::new(&gpu, fmt, GL_TEXTURE_2D, size, 1)
        };
        let depth = (c.depth > 0).then(|| store(GL_DEPTH24_STENCIL8)).flatten();
        match store(if c.alpha > 0 { GL_RGBA8 } else { GL_RGB8 }) {
            Some(color) => give(&SURFACES, Arc::new(Surface { color, depth })),
            None => fail(EGL_BAD_ALLOC),
        }
    };
    PFN_eglDestroySurface destroy_surface(_d: Handle, s: Handle) -> u32 = => destroy(&SURFACES, s, EGL_BAD_SURFACE);
    PFN_eglQuerySurface query_surface(_d: Handle, s: Handle, name: i32, v: *mut i32) -> u32 = unsafe => {
        let Some(s) = named(&SURFACES, s, EGL_BAD_SURFACE) else { return 0 };
        *v = match name {
            EGL_WIDTH => s.color.size[0] as i32,
            EGL_HEIGHT => s.color.size[1] as i32,
            EGL_RENDER_BUFFER => EGL_BACK_BUFFER,
            _ => 0,
        };
        good()
    };
    PFN_eglSwapBuffers swap_buffers(_d: Handle, _s: Handle) -> u32 = => {
        with(|c| c.rec.flush());
        good()
    };
    PFN_eglSwapInterval swap_interval(_d: Handle, _n: i32) -> u32 = => good();
    PFN_eglCreateWindowSurface window(_d: Handle, _c: Handle, _w: Handle, _a: *const i32) -> Handle = => {
        report("a window's surface is not built");
        fail(EGL_BAD_NATIVE_WINDOW)
    };
    PFN_eglCreatePixmapSurface pixmap(_d: Handle, _c: Handle, _p: Handle, _a: *const i32) -> Handle = => fail(EGL_BAD_NATIVE_PIXMAP);
    PFN_eglCreatePbufferFromClientBuffer pbuffer_of(_d: Handle, _t: u32, _b: Handle, _c: Handle, _a: *const i32) -> Handle = => fail(EGL_BAD_PARAMETER);
    PFN_eglSurfaceAttrib surface_attribute(_d: Handle, _s: Handle, _name: i32, _v: i32) -> u32 = => good();
    PFN_eglBindTexImage bind_tex_image(_d: Handle, _s: Handle, _b: i32) -> u32 = => fail(EGL_BAD_SURFACE);
    PFN_eglReleaseTexImage release_tex_image(_d: Handle, _s: Handle, _b: i32) -> u32 = => fail(EGL_BAD_SURFACE);
    PFN_eglCopyBuffers copy_buffers(_d: Handle, _s: Handle, _p: Handle) -> u32 = => fail(EGL_BAD_NATIVE_PIXMAP);
    PFN_eglWaitGL wait_gl() -> u32 = => {
        with(|c| {
            c.rec.flush();
            c.rec.finish();
        });
        good()
    };
    PFN_eglWaitClient wait_client() -> u32 = unsafe => wait_gl();
    PFN_eglWaitNative wait_native(_engine: i32) -> u32 = => good();
    PFN_eglReleaseThread release_thread() -> u32 = => make(NONE, [NONE; 2]);
    PFN_eglCreateImageKHR new_image(d: Handle, _c: Handle, target: u32, of: Handle, attributes: *const i32) -> Handle = unsafe => {
        create_image(d, target, of, &pairs(attributes))
    };
    PFN_eglCreateImage new_image_15(d: Handle, _c: Handle, target: u32, of: Handle, attributes: *const isize) -> Handle = unsafe => {
        create_image(d, target, of, &pairs(attributes.cast::<i64>()))
    };
    PFN_eglDestroyImageKHR destroy_image(_d: Handle, i: Handle) -> u32 = => destroy(&IMAGES, i, EGL_BAD_PARAMETER);
    PFN_eglDestroyImage destroy_image_15(d: Handle, i: Handle) -> u32 = unsafe => destroy_image(d, i);
    PFN_eglQueryDmaBufFormatsEXT dma_buf_formats(d: Handle, most: i32, out: *mut i32, n: *mut i32) -> u32 = unsafe => {
        if opened(d).is_none() {
            return 0;
        }
        let all: Vec<u32> = gbm::offered().collect();
        offer(&all, most, out.cast(), n);
        good()
    };
    PFN_eglQueryDmaBufModifiersEXT dma_buf_modifiers(d: Handle, format: i32, most: i32, out: *mut u64, external: *mut u32, n: *mut i32) -> u32 = unsafe => {
        if opened(d).is_none() {
            return 0;
        }
        let (all, only_sampled) = gbm::sampled(format as u32);
        if all.is_empty() {
            return fail(EGL_BAD_PARAMETER);
        }
        offer(&vec![only_sampled.into(); all.len()], most, external, n);
        offer(&all, most, out, n);
        good()
    };
    PFN_eglCreateSyncKHR new_sync(d: Handle, ty: u32, attributes: *const i32) -> Handle = unsafe => {
        create_sync(d, ty, &pairs(attributes))
    };
    PFN_eglCreateSync new_sync_15(d: Handle, ty: u32, attributes: *const isize) -> Handle = unsafe => {
        create_sync(d, ty, &pairs(attributes.cast::<i64>()))
    };
    PFN_eglDestroySyncKHR destroy_sync(_d: Handle, s: Handle) -> u32 = => destroy(&SYNCS, s, EGL_BAD_PARAMETER);
    PFN_eglDestroySync destroy_sync_15(d: Handle, s: Handle) -> u32 = unsafe => destroy_sync(d, s);
    PFN_eglClientWaitSyncKHR client_wait_sync(_d: Handle, s: Handle, _flags: i32, ns: u64) -> i32 = => waited(s, ns);
    PFN_eglClientWaitSync client_wait_sync_15(_d: Handle, s: Handle, _flags: i32, ns: u64) -> i32 = => waited(s, ns);
    PFN_eglWaitSyncKHR wait_sync(_d: Handle, s: Handle, _flags: i32) -> i32 = => waited_for(s) as i32;
    PFN_eglWaitSync wait_sync_15(_d: Handle, s: Handle, _flags: i32) -> u32 = => waited_for(s);
    PFN_eglGetSyncAttrib sync_attribute(_d: Handle, s: Handle, name: i32, v: *mut isize) -> u32 = unsafe => {
        let Some(s) = named(&SYNCS, s, EGL_BAD_PARAMETER) else { return 0 };
        *v = match name {
            EGL_SYNC_STATUS if s.fence.passed() => EGL_SIGNALED,
            EGL_SYNC_STATUS => EGL_UNSIGNALED,
            EGL_SYNC_TYPE => s.ty,
            EGL_SYNC_CONDITION => match s.fence.end {
                End::Ours(_) => EGL_SYNC_PRIOR_COMMANDS_COMPLETE,
                End::Theirs(_) => EGL_SYNC_NATIVE_FENCE_SIGNALED_ANDROID,
            },
            _ => return fail(EGL_BAD_ATTRIBUTE),
        } as isize;
        good()
    };
    PFN_eglDupNativeFenceFDANDROID fence_fd(_d: Handle, s: Handle) -> i32 = => {
        let file = guarded(|| named(&SYNCS, s, EGL_BAD_PARAMETER).map(|s| s.fence.file()));
        match file {
            Some(Some(file)) => { good(); file.into_fd() }
            Some(None) => { ERROR.set(EGL_BAD_ALLOC); EGL_NO_NATIVE_FENCE_FD_ANDROID }
            None => EGL_NO_NATIVE_FENCE_FD_ANDROID,
        }
    };
    PFN_eglQueryDevicesEXT devices(most: i32, out: *mut Handle, n: *mut i32) -> u32 = unsafe => {
        if most > 0 && !out.is_null() {
            *out = device();
        }
        *n = 1;
        good()
    };
    PFN_eglQueryDeviceAttribEXT device_attribute(_dev: Handle, _name: i32, _v: *mut isize) -> u32 = => fail(EGL_BAD_ATTRIBUTE);
    PFN_eglQueryDeviceStringEXT device_string(_dev: Handle, name: i32) -> *const c_char = => {
        match name {
            EGL_EXTENSIONS => c"EGL_EXT_device_drm EGL_EXT_device_drm_render_node".as_ptr(),
            EGL_DRM_DEVICE_FILE_EXT => gbm::node(false),
            EGL_DRM_RENDER_NODE_FILE_EXT => gbm::node(true),
            _ => {
                fail(EGL_BAD_PARAMETER)
            }
        }
    };
    PFN_eglQueryDisplayAttribEXT display_attribute(_d: Handle, name: i32, v: *mut isize) -> u32 = unsafe => {
        if name != EGL_DEVICE_EXT {
            return fail(EGL_BAD_ATTRIBUTE);
        }
        *v = device() as isize;
        good()
    };
}

unsafe extern "C" fn address(name: *const c_char) -> Void {
    // SAFETY: glvnd passes a name.
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    let found = if name.starts_with(b"egl") {
        built(name)
    } else {
        api::command(name)
    };
    found.unwrap_or(core::ptr::null())
}

/// # Safety
/// glvnd calls it once, with its own functions and room for the vendor's.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn __egl_Main(
    version: u32,
    exports: *mut c_void,
    _vendor: Handle,
    imports: *mut c_void,
) -> u32 {
    if version >> 16 != 0 {
        return 0;
    }
    EXPORTS.store(exports.cast(), Ordering::Release);
    // SAFETY: per the contract above.
    unsafe {
        imports.cast::<Imports>().write(Imports {
            platform_display,
            supports,
            vendor_string,
            address,
            dispatch,
            set_index,
            patches: [core::ptr::null(); 4],
            platform_of: None,
        });
    }
    1
}
