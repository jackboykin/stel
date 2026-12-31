use core::ffi::{c_char, c_int, c_void};
use core::ptr::null_mut;
use std::ffi::CString;
use std::sync::{Arc, OnceLock};

use stel_vk::physical::{fourcc, modifier, modifiers_of};
use stel_vk::{File, resource};
use stel_vk_defs::{
    VK_FORMAT_A2B10G10R10_UNORM_PACK32, VK_FORMAT_A2R10G10B10_UNORM_PACK32,
    VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_R5G6B5_UNORM_PACK16, VK_FORMAT_R8_UNORM,
    VK_FORMAT_R8G8_UNORM, VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R16_UNORM, VK_FORMAT_R16G16_UNORM,
    VK_FORMAT_R16G16B16A16_SFLOAT, VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT,
    VkImageDrmFormatModifierExplicitCreateInfoEXT, VkImageDrmFormatModifierListCreateInfoEXT,
    VkSubresourceLayout, headed, zeroed,
};

use crate::api::{MOST_WIDE, list};
use crate::door;
use crate::egl_defs::{
    EGL_DMA_BUF_PLANE0_FD_EXT, EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT,
    EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT, EGL_DMA_BUF_PLANE0_OFFSET_EXT,
    EGL_DMA_BUF_PLANE0_PITCH_EXT, EGL_DMA_BUF_PLANE1_FD_EXT, EGL_DMA_BUF_PLANE1_MODIFIER_HI_EXT,
    EGL_DMA_BUF_PLANE1_MODIFIER_LO_EXT, EGL_DMA_BUF_PLANE1_OFFSET_EXT,
    EGL_DMA_BUF_PLANE1_PITCH_EXT, EGL_HEIGHT, EGL_ITU_REC709_EXT, EGL_ITU_REC2020_EXT,
    EGL_LINUX_DRM_FOURCC_EXT, EGL_SAMPLE_RANGE_HINT_EXT, EGL_WIDTH, EGL_YUV_COLOR_SPACE_HINT_EXT,
    EGL_YUV_FULL_RANGE_EXT,
};
use crate::format::{Fmt, Swizzle};
use crate::gl_defs::{
    GL_BGRA_EXT, GL_BGRA8_EXT, GL_R8, GL_R16_EXT, GL_RED, GL_RG, GL_RG8, GL_RG16_EXT, GL_RGB,
    GL_RGB8, GL_RGB10_A2, GL_RGB565, GL_RGBA, GL_RGBA8, GL_RGBA16F, GL_TEXTURE_2D,
};
use crate::gpu::{self, Gpu, Live, Mem};
use crate::texture::{Chroma, Colours, Store, described};

pub(crate) const ARGB8888: u32 = fourcc(b"AR24");
pub(crate) const XRGB8888: u32 = fourcc(b"XR24");

macro_rules! formats {
    ($($fourcc:literal $gl:ident $base:ident $vk:ident $swizzle:ident;)*) => {
        static FORMATS: &[(u32, Fmt)] = &[$((
            fourcc($fourcc),
            Fmt { gl: $gl, base: $base, vk: $vk, swizzle: Swizzle::$swizzle },
        ),)*];
    };
}

formats! {
    b"AR24" GL_BGRA8_EXT GL_BGRA_EXT VK_FORMAT_B8G8R8A8_UNORM Plain;
    b"XR24" GL_RGB8 GL_RGB VK_FORMAT_B8G8R8A8_UNORM Opaque;
    b"AB24" GL_RGBA8 GL_RGBA VK_FORMAT_R8G8B8A8_UNORM Plain;
    b"XB24" GL_RGB8 GL_RGB VK_FORMAT_R8G8B8A8_UNORM Opaque;
    b"AR30" GL_RGB10_A2 GL_RGBA VK_FORMAT_A2R10G10B10_UNORM_PACK32 Plain;
    b"XR30" GL_RGB10_A2 GL_RGB VK_FORMAT_A2R10G10B10_UNORM_PACK32 Opaque;
    b"AB30" GL_RGB10_A2 GL_RGBA VK_FORMAT_A2B10G10R10_UNORM_PACK32 Plain;
    b"XB30" GL_RGB10_A2 GL_RGB VK_FORMAT_A2B10G10R10_UNORM_PACK32 Opaque;
    b"AB4H" GL_RGBA16F GL_RGBA VK_FORMAT_R16G16B16A16_SFLOAT Plain;
    b"XB4H" GL_RGBA16F GL_RGB VK_FORMAT_R16G16B16A16_SFLOAT Opaque;
    b"RG16" GL_RGB565 GL_RGB VK_FORMAT_R5G6B5_UNORM_PACK16 Plain;
    b"R8  " GL_R8 GL_RED VK_FORMAT_R8_UNORM Plain;
    b"GR88" GL_RG8 GL_RG VK_FORMAT_R8G8_UNORM Plain;
    b"R16 " GL_R16_EXT GL_RED VK_FORMAT_R16_UNORM Plain;
    b"GR32" GL_RG16_EXT GL_RG VK_FORMAT_R16G16_UNORM Plain;
}

fn format(fourcc: u32) -> Option<&'static Fmt> {
    FORMATS.iter().find(|f| f.0 == fourcc).map(|f| &f.1)
}

fn modifiers(fourcc: u32) -> Vec<u64> {
    let of = |f: &Fmt| modifiers_of(f.vk).map(|(t, _)| modifier(t)).collect();
    format(fourcc).map(of).unwrap_or_default()
}

pub(crate) fn sampled(fourcc: u32) -> (Vec<u64>, bool) {
    match video(fourcc) {
        Some(v) => (modifiers(v.planes[0]), true),
        None => (modifiers(fourcc), false),
    }
}

pub(crate) fn offered() -> impl Iterator<Item = u32> {
    let all = FORMATS.iter().map(|f| f.0);
    all.chain(VIDEO.iter().map(|v| v.fourcc))
        .filter(|&f| !sampled(f).0.is_empty())
}

const LINEAR: u64 = 0;

fn laid(
    fmt: &Fmt,
    [w, h]: [u32; 2],
    modifier: u64,
    at: Option<[u32; 2]>,
) -> Option<resource::Image> {
    if ![w, h]
        .iter()
        .all(|side| (1..=MOST_WIDE as u32).contains(side))
    {
        return None;
    }
    let mut place: VkSubresourceLayout = zeroed();
    let mut there: VkImageDrmFormatModifierExplicitCreateInfoEXT = headed();
    let mut fresh: VkImageDrmFormatModifierListCreateInfoEXT = headed();
    let next = match at {
        Some([offset, pitch]) => {
            (place.offset, place.rowPitch) = (offset.into(), pitch.into());
            there.drmFormatModifier = modifier;
            there.drmFormatModifierPlaneCount = 1;
            there.pPlaneLayouts = &raw const place;
            (&raw const there).cast()
        }
        None => {
            fresh.drmFormatModifierCount = 1;
            fresh.pDrmFormatModifiers = &raw const modifier;
            (&raw const fresh).cast()
        }
    };
    let mut info = described(fmt, GL_TEXTURE_2D, [w, h, 1], 1);
    info.pNext = next;
    info.tiling = VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT;
    resource::image(&info).ok()
}

fn flat(mem: Arc<Mem>, img: resource::Image, fmt: &'static Fmt, [w, h]: [u32; 2]) -> Store {
    Store::over(mem, img, fmt, GL_TEXTURE_2D, [w, h, 1], 1)
}

struct Video {
    fourcc: u32,
    planes: [u32; 2],
    halved: [bool; 2],
    red_first: bool,
    bits: u32,
}

const VIDEO: [Video; 7] = {
    const fn of(fourcc: u32, bits: u32, halved: [bool; 2], red_first: bool) -> Video {
        let planes = match bits {
            8 => [self::fourcc(b"R8  "), self::fourcc(b"GR88")],
            _ => [self::fourcc(b"R16 "), self::fourcc(b"GR32")],
        };
        Video {
            fourcc,
            planes,
            halved,
            red_first,
            bits,
        }
    }
    [
        of(fourcc(b"NV12"), 8, [true, true], false),
        of(fourcc(b"NV21"), 8, [true, true], true),
        of(fourcc(b"NV16"), 8, [true, false], false),
        of(fourcc(b"NV61"), 8, [true, false], true),
        of(fourcc(b"P010"), 10, [true, true], false),
        of(fourcc(b"P012"), 12, [true, true], false),
        of(fourcc(b"P016"), 16, [true, true], false),
    ]
};

fn video(fourcc: u32) -> Option<&'static Video> {
    VIDEO.iter().find(|v| v.fourcc == fourcc)
}

impl Video {
    fn colours(&self, space: Option<i64>, full: bool) -> Colours {
        let [kr, kb] = match space.map(|s| s as i32) {
            Some(EGL_ITU_REC709_EXT) => [0.2126, 0.0722],
            Some(EGL_ITU_REC2020_EXT) => [0.2627, 0.0593],
            _ => [0.299, 0.114],
        };
        let stored = if self.bits == 8 { 8 } else { 16 };
        // The high bits of a sample hold its code.
        let code = f64::from((1u32 << stored) - 1) / f64::from(1u32 << (stored - self.bits));
        let step = f64::from(1u32 << (self.bits - 8));
        let most = f64::from((1u32 << self.bits) - 1);
        let [black, y, c] = match full {
            true => [0.0, most, most],
            false => [16.0 * step, 219.0 * step, 224.0 * step],
        };
        let row = |cb: f64, cr: f64| {
            let grey = 128.0 * step / c * (cb + cr);
            [code / y, code * cb / c, code * cr / c, -black / y - grey].map(|v| v as f32)
        };
        let [r, b] = [2.0 - 2.0 * kr, 2.0 - 2.0 * kb];
        let kg = 1.0 - kr - kb;
        [row(0.0, r), row(-b * kb / kg, -r * kr / kg), row(b, 0.0)]
    }
}

type PlaneNames = [i32; 5];

const PLANES: [PlaneNames; 2] = [
    [
        EGL_DMA_BUF_PLANE0_FD_EXT,
        EGL_DMA_BUF_PLANE0_OFFSET_EXT,
        EGL_DMA_BUF_PLANE0_PITCH_EXT,
        EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT,
        EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT,
    ],
    [
        EGL_DMA_BUF_PLANE1_FD_EXT,
        EGL_DMA_BUF_PLANE1_OFFSET_EXT,
        EGL_DMA_BUF_PLANE1_PITCH_EXT,
        EGL_DMA_BUF_PLANE1_MODIFIER_LO_EXT,
        EGL_DMA_BUF_PLANE1_MODIFIER_HI_EXT,
    ],
];

pub(crate) fn import(gpu: &Arc<Gpu>, of: impl Fn(i32) -> Option<i64>) -> Option<Arc<Store>> {
    let plane = |fourcc: u32, size: [u32; 2], names: PlaneNames| {
        let [fd, offset, pitch, low, high] = names.map(&of);
        let modifier = low.zip(high).map_or(LINEAR, |(low, high)| {
            u64::from(low as u32) | u64::from(high as u32) << 32
        });
        let at = [offset? as u32, pitch? as u32];
        let fmt = format(fourcc)?;
        let img = laid(fmt, size, modifier, Some(at))?;
        let mem = Mem::of(gpu, gpu.accept(fd? as i32).ok()?);
        (img.bytes <= mem.chunk.bytes()).then(|| flat(mem, img, fmt, size))
    };
    let fourcc = of(EGL_LINUX_DRM_FOURCC_EXT)? as u32;
    let size = [of(EGL_WIDTH)? as u32, of(EGL_HEIGHT)? as u32];
    let Some(v) = video(fourcc) else {
        let one = of(PLANES[1][0]).is_none();
        return one
            .then(|| plane(fourcc, size, PLANES[0]))
            .flatten()
            .map(Arc::new);
    };
    let halved = core::array::from_fn(|i| size[i].div_ceil(1 + u32::from(v.halved[i])));
    let mut store = plane(v.planes[0], size, PLANES[0])?;
    let full = of(EGL_SAMPLE_RANGE_HINT_EXT) == Some(EGL_YUV_FULL_RANGE_EXT.into());
    store.chroma = Some(Chroma {
        store: plane(v.planes[1], halved, PLANES[1])?.into(),
        red_first: v.red_first,
        colours: v.colours(of(EGL_YUV_COLOR_SPACE_HINT_EXT), full),
    });
    Some(Arc::new(store))
}

pub(crate) fn node(render: bool) -> *const c_char {
    static NODES: OnceLock<[Option<CString>; 2]> = OnceLock::new();
    let find = || {
        let drm = gpu::open().and_then(|g| g.shared.drm());
        let of = |name: &str, n: Option<(u32, u32)>| {
            n.and_then(|n| CString::new(format!("/dev/dri/{name}{}", n.1)).ok())
        };
        [
            of("card", drm.and_then(|d| d.primary)),
            of("renderD", drm.and_then(|d| d.render)),
        ]
    };
    let found = &NODES.get_or_init(find)[usize::from(render)];
    found.as_ref().map_or(core::ptr::null(), |n| n.as_ptr())
}

/// This and the structs below are libgbm's `gbm_backend_abi.h`.
#[repr(C)]
union BoHandle {
    ptr: *mut c_void,
    s32: i32,
    u32: u32,
    s64: i64,
    u64: u64,
}

type Dev = *mut GbmDevice;
type Bo = *mut GbmBo;

#[repr(C)]
struct GbmDevice {
    dummy: unsafe extern "C" fn(c_int) -> Dev,
    backend_desc: *const c_void,
    backend_version: u32,
    fd: c_int,
    name: *const c_char,
    destroy: unsafe extern "C" fn(Dev),
    is_format_supported: unsafe extern "C" fn(Dev, u32, u32) -> c_int,
    plane_count: unsafe extern "C" fn(Dev, u32, u64) -> c_int,
    bo_create: unsafe extern "C" fn(Dev, u32, u32, u32, u32, *const u64, u32) -> Bo,
    bo_import: unsafe extern "C" fn(Dev, u32, *mut c_void, u32) -> Bo,
    bo_map: unsafe extern "C" fn(
        Bo,
        u32,
        u32,
        u32,
        u32,
        u32,
        *mut u32,
        *mut *mut c_void,
    ) -> *mut c_void,
    bo_unmap: unsafe extern "C" fn(Bo, *mut c_void),
    bo_write: unsafe extern "C" fn(Bo, *const c_void, usize) -> c_int,
    bo_get_fd: unsafe extern "C" fn(Bo) -> c_int,
    bo_get_planes: unsafe extern "C" fn(Bo) -> c_int,
    bo_get_handle: unsafe extern "C" fn(Bo, c_int) -> BoHandle,
    bo_get_plane_fd: unsafe extern "C" fn(Bo, c_int) -> c_int,
    bo_get_stride: unsafe extern "C" fn(Bo, c_int) -> u32,
    bo_get_offset: unsafe extern "C" fn(Bo, c_int) -> u32,
    bo_get_modifier: unsafe extern "C" fn(Bo) -> u64,
    bo_destroy: unsafe extern "C" fn(Bo),
    surface_create: unsafe extern "C" fn(Dev, u32, u32, u32, u32, *const u64, u32) -> *mut c_void,
    surface_lock: unsafe extern "C" fn(*mut c_void) -> Bo,
    surface_release: unsafe extern "C" fn(*mut c_void, Bo),
    surface_has_free: unsafe extern "C" fn(*mut c_void) -> c_int,
    surface_destroy: unsafe extern "C" fn(*mut c_void),
    gpu: Live,
}

#[repr(C)]
struct GbmBo {
    gbm: Dev,
    width: u32,
    height: u32,
    stride: u32,
    format: u32,
    handle: BoHandle,
    user_data: *mut c_void,
    destroy_user_data: Option<unsafe extern "C" fn(Bo, *mut c_void)>,
    store: Store,
    modifier: u64,
}

#[repr(C)]
pub(crate) struct Backend {
    version: u32,
    name: *const c_char,
    create: unsafe extern "C" fn(c_int, u32) -> Dev,
}

// SAFETY: a name that is static, and a function.
unsafe impl Sync for Backend {}

const VERSION: u32 = 1;

pub(crate) fn ours(gbm: *mut c_void) -> bool {
    let d = gbm.cast::<GbmDevice>();
    // SAFETY: a `gbm_device`, as EGL asks for the platform. Every library's
    // has this function, and only ours has all that is after libgbm's part.
    !d.is_null()
        && unsafe { (&raw const (*d).destroy).read() } as usize == destroy as *const () as usize
}

const GBM_BO_USE_LINEAR: u32 = 1 << 4;

macro_rules! gbm {
    ($($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $or:expr, $($trust:ident)? => $body:expr;)*) => {
        $(unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            door(|| $or, || done!($($trust)? $body))
        })*
    };
}

gbm! {
    dummy(_fd: c_int) -> Dev = null_mut(), => null_mut();
    destroy(d: Dev) -> () = (), unsafe => drop(Box::from_raw(d));
    supported(_d: Dev, format: u32, _usage: u32) -> c_int = 0, => {
        c_int::from(!modifiers(format).is_empty())
    };
    plane_count(_d: Dev, format: u32, modifier: u64) -> c_int = -1, => {
        if modifiers(format).contains(&modifier) { 1 } else { -1 }
    };
    bo_create(d: Dev, w: u32, h: u32, fourcc: u32, usage: u32, wanted: *const u64, n: u32) -> Bo = null_mut(), unsafe => {
        let wanted = list(wanted, n);
        let have = modifiers(fourcc);
        let picked = match wanted {
            [] => have.iter().find(|&&m| m == LINEAR),
            _ => have
                .iter()
                .find(|m| wanted.contains(m) && (usage & GBM_BO_USE_LINEAR == 0 || **m == LINEAR)),
        };
        picked.and_then(|&modifier| made(d, [w, h], fourcc, modifier)).map_or(null_mut(), Box::into_raw)
    };
    bo_import(_d: Dev, _ty: u32, _buffer: *mut c_void, _usage: u32) -> Bo = null_mut(), => {
        crate::report("a buffer imported by libgbm is not built");
        null_mut()
    };
    bo_map(b: Bo, x: u32, y: u32, w: u32, h: u32, _flags: u32, stride: *mut u32, data: *mut *mut c_void) -> *mut c_void = null_mut(), unsafe => {
        let b = &*b;
        let within = |at: u32, n: u32, side: u32| at.checked_add(n).is_some_and(|end| end <= side);
        if b.modifier != LINEAR || !within(x, w, b.width) || !within(y, h, b.height) {
            return null_mut();
        }
        let [x, y, pitch] = [x, y, b.stride].map(u64::from);
        let bytes = u64::from(b.store.fmt.desc().block_size);
        let at = b.store.img.planes[0].at + y * pitch + x * bytes;
        *stride = b.stride;
        *data = b.store.mem.chunk.place(at).1.cast();
        *data
    };
    bo_unmap(_b: Bo, _data: *mut c_void) -> () = (), => ();
    bo_write(b: Bo, from: *const c_void, n: usize) -> c_int = -1, unsafe => {
        let b = &*b;
        if b.modifier != LINEAR || n as u64 > b.store.mem.chunk.bytes() {
            return -1;
        }
        b.store.mem.chunk.put(0, list(from.cast(), n));
        0
    };
    bo_get_fd(b: Bo) -> c_int = -1, unsafe => {
        let mem = &(*b).store.mem;
        let file = mem.chunk.shared_memory().and_then(|m| mem.gpu.shared.file(m).ok());
        file.map_or(-1, File::into_fd)
    };
    bo_get_planes(_b: Bo) -> c_int = 0, => 1;
    bo_get_handle(_b: Bo, _plane: c_int) -> BoHandle = BoHandle { s64: -1 }, => BoHandle { s64: -1 };
    bo_get_plane_fd(b: Bo, plane: c_int) -> c_int = -1, unsafe => if plane == 0 { bo_get_fd(b) } else { -1 };
    bo_get_stride(b: Bo, _plane: c_int) -> u32 = 0, unsafe => (*b).stride;
    bo_get_offset(b: Bo, _plane: c_int) -> u32 = 0, unsafe => (&*b).store.img.planes[0].at as u32;
    bo_get_modifier(b: Bo) -> u64 = 0, unsafe => (*b).modifier;
    bo_destroy(b: Bo) -> () = (), unsafe => drop(Box::from_raw(b));
    surface_create(_d: Dev, _w: u32, _h: u32, _format: u32, _usage: u32, _modifiers: *const u64, _n: u32) -> *mut c_void = null_mut(), => {
        crate::report("a surface of libgbm's is not built");
        null_mut()
    };
    surface_lock(_s: *mut c_void) -> Bo = null_mut(), => null_mut();
    surface_release(_s: *mut c_void, _b: Bo) -> () = (), => ();
    surface_has_free(_s: *mut c_void) -> c_int = 0, => 0;
    surface_destroy(_s: *mut c_void) -> () = (), => ();
    create(fd: c_int, version: u32) -> Dev = null_mut(), => device(fd, version);
}

/// # Safety
/// `d` is one of `create`'s, or null.
unsafe fn made(d: Dev, size: [u32; 2], fourcc: u32, modifier: u64) -> Option<Box<GbmBo>> {
    // SAFETY: per the contract above.
    let gpu = unsafe { d.as_ref() }?.gpu.get()?;
    let fmt = format(fourcc)?;
    let img = laid(fmt, size, modifier, None)?;
    let mem = Mem::of(&gpu, gpu.share(img.bytes).ok()?);
    let stride = img.planes[0].layout.row_bytes(0);
    Some(Box::new(GbmBo {
        gbm: d,
        width: size[0],
        height: size[1],
        stride,
        format: fourcc,
        handle: BoHandle { u64: 0 },
        user_data: null_mut(),
        destroy_user_data: None,
        store: flat(mem, img, fmt, size),
        modifier,
    }))
}

fn device(fd: c_int, version: u32) -> Dev {
    let gpu = Live::default();
    if !gpu.open() {
        return null_mut();
    }
    Box::into_raw(Box::new(GbmDevice {
        dummy,
        backend_desc: core::ptr::null(),
        backend_version: version.min(VERSION),
        fd,
        name: c"stel".as_ptr(),
        destroy,
        is_format_supported: supported,
        plane_count,
        bo_create,
        bo_import,
        bo_map,
        bo_unmap,
        bo_write,
        bo_get_fd,
        bo_get_planes,
        bo_get_handle,
        bo_get_plane_fd,
        bo_get_stride,
        bo_get_offset,
        bo_get_modifier,
        bo_destroy,
        surface_create,
        surface_lock,
        surface_release,
        surface_has_free,
        surface_destroy,
        gpu,
    }))
}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn gbmint_get_backend(_core: *const c_void) -> *const Backend {
    static BACKEND: Backend = Backend {
        version: VERSION,
        name: c"stel".as_ptr(),
        create,
    };
    &BACKEND
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egl_defs::EGL_ITU_REC601_EXT;

    fn shown(fourcc_of: &[u8; 4], space: i32, full: bool, codes: [f32; 3]) -> [f32; 3] {
        let v = video(fourcc(fourcc_of)).unwrap();
        let read = match v.bits {
            8 => codes.map(|c| c / 255.0),
            bits => codes.map(|c| c * f32::from(1u16 << (16 - bits)) / 65535.0),
        };
        v.colours(Some(space.into()), full)
            .map(|[y, cb, cr, one]| y * read[0] + cb * read[1] + cr * read[2] + one)
    }

    fn near(a: [f32; 3], b: [f32; 3]) {
        let far = a.iter().zip(b).any(|(a, b)| (a - b).abs() > 0.004);
        assert!(!far, "{a:?} is not {b:?}");
    }

    #[test]
    fn a_picture_has_the_colours_its_codes_name() {
        for space in [EGL_ITU_REC601_EXT, EGL_ITU_REC709_EXT, EGL_ITU_REC2020_EXT] {
            near(shown(b"NV12", space, false, [16.0, 128.0, 128.0]), [0.0; 3]);
            near(
                shown(b"NV12", space, false, [235.0, 128.0, 128.0]),
                [1.0; 3],
            );
            near(shown(b"NV12", space, true, [255.0, 128.0, 128.0]), [1.0; 3]);
            near(
                shown(b"P010", space, false, [940.0, 512.0, 512.0]),
                [1.0; 3],
            );
            near(shown(b"P012", space, true, [0.0, 2048.0, 2048.0]), [0.0; 3]);
        }
        let red = [1.0, 0.0, 0.0];
        near(
            shown(b"NV12", EGL_ITU_REC601_EXT, false, [81.5, 90.2, 240.0]),
            red,
        );
        near(
            shown(b"NV12", EGL_ITU_REC709_EXT, false, [62.6, 102.3, 240.0]),
            red,
        );
        near(
            shown(b"P010", EGL_ITU_REC2020_EXT, false, [294.1, 387.1, 960.0]),
            red,
        );
        let blue = [0.0, 0.0, 1.0];
        near(
            shown(b"NV12", EGL_ITU_REC709_EXT, false, [31.8, 240.0, 117.7]),
            blue,
        );
    }
}
