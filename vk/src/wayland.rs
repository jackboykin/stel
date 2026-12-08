//! The compositor behind a wayland surface, reached through the
//! application's own libwayland-client: an event queue of the driver's on
//! the application's connection, the compositor's linux-dmabuf global, and
//! the buffers a swapchain shows on the surface.
//!
//! The surface is an object on the application's connection, named by an
//! id from the id space libwayland-client hands out and writes to the
//! socket under its own lock. Speaking the wire on that socket would race
//! the library's framing and ids, and a connection of the driver's own
//! cannot name the application's surface. So the driver calls the library,
//! loaded at run time and never linked: a driver used for compute needs no
//! wayland. Only the copy already in the process is taken (`RTLD_NOLOAD`),
//! since the display handed in belongs to it. Its interfaces for the core
//! protocol are its own; linux-dmabuf's, which it does not carry, are
//! written here at version 3, the first whose compositor names the
//! modifiers it takes.

use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::OnceLock;
use std::time::Duration;

use super::modifier_defs::DRM_FORMAT_MOD_LINEAR;

/// `struct wl_message`.
#[repr(C)]
struct Message {
    name: *const c_char,
    signature: *const c_char,
    types: *const *const Interface,
}

/// `struct wl_interface`.
#[repr(C)]
pub(crate) struct Interface {
    name: *const c_char,
    version: c_int,
    method_count: c_int,
    methods: *const Message,
    event_count: c_int,
    events: *const Message,
}

/// `union wl_argument`, in the members requests here pass.
#[repr(C)]
#[derive(Clone, Copy)]
union Arg {
    i: i32,
    u: u32,
    s: *const c_char,
    o: *mut c_void,
    h: i32,
}

/// `struct timespec` on the 64-bit targets the driver builds for.
#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}

type Proxy = *mut c_void;

/// `WL_MARSHAL_FLAG_DESTROY`: the request ends its object.
const DESTROY: u32 = 1;

/// The linux-dmabuf version bound: 3 names each modifier a format is taken in.
const DMABUF_VERSION: u32 = 3;

/// Request opcodes, in each interface's order in `wayland.xml` and
/// `linux-dmabuf-v1.xml`.
mod op {
    pub(super) const DISPLAY_GET_REGISTRY: u32 = 1;
    pub(super) const REGISTRY_BIND: u32 = 0;
    pub(super) const SURFACE_ATTACH: u32 = 1;
    pub(super) const SURFACE_DAMAGE: u32 = 2;
    pub(super) const SURFACE_FRAME: u32 = 3;
    pub(super) const SURFACE_COMMIT: u32 = 6;
    pub(super) const SURFACE_DAMAGE_BUFFER: u32 = 9;
    /// `wl_surface.damage_buffer` exists from this version.
    pub(super) const DAMAGE_BUFFER_SINCE: u32 = 4;
    pub(super) const BUFFER_DESTROY: u32 = 0;
    pub(super) const DMABUF_DESTROY: u32 = 0;
    pub(super) const DMABUF_CREATE_PARAMS: u32 = 1;
    pub(super) const PARAMS_DESTROY: u32 = 0;
    pub(super) const PARAMS_ADD: u32 = 1;
    pub(super) const PARAMS_CREATE_IMMED: u32 = 3;
}

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// glibc's `RTLD_NOW | RTLD_NOLOAD` (`bits/dlfcn.h`).
const NOW_NOLOAD: c_int = 0x2 | 0x4;

struct Lib {
    create_queue: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    destroy_queue: unsafe extern "C" fn(*mut c_void),
    create_wrapper: unsafe extern "C" fn(Proxy) -> Proxy,
    destroy_wrapper: unsafe extern "C" fn(Proxy),
    set_queue: unsafe extern "C" fn(Proxy, *mut c_void),
    marshal: unsafe extern "C" fn(Proxy, u32, *const Interface, u32, u32, *mut Arg) -> Proxy,
    add_listener: unsafe extern "C" fn(Proxy, *const c_void, *const c_void) -> c_int,
    destroy: unsafe extern "C" fn(Proxy),
    version: unsafe extern "C" fn(Proxy) -> u32,
    roundtrip: unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int,
    dispatch: unsafe extern "C" fn(*mut c_void, *mut c_void, *const Timespec) -> c_int,
    flush: unsafe extern "C" fn(*mut c_void) -> c_int,
    registry: *const Interface,
    buffer: *const Interface,
    callback: *const Interface,
    dmabuf: &'static Interface,
    params: &'static Interface,
}

// SAFETY: the library's entry points and its interfaces are immutable.
unsafe impl Send for Lib {}
// SAFETY: as for `Send`.
unsafe impl Sync for Lib {}

static LIB: OnceLock<Result<Lib, &'static str>> = OnceLock::new();

fn lib() -> Result<&'static Lib, &'static str> {
    LIB.get_or_init(load).as_ref().map_err(|e| *e)
}

/// A message of the protocol, its argument types leaked with it: the
/// interfaces live as long as the process.
fn message(name: &'static CStr, sig: &'static CStr, types: Vec<*const Interface>) -> Message {
    Message {
        name: name.as_ptr(),
        signature: sig.as_ptr(),
        types: types.leak().as_ptr(),
    }
}

fn interface(name: &'static CStr, methods: Vec<Message>, events: Vec<Message>) -> Interface {
    Interface {
        name: name.as_ptr(),
        version: DMABUF_VERSION as c_int,
        method_count: methods.len() as c_int,
        methods: methods.leak().as_ptr(),
        event_count: events.len() as c_int,
        events: events.leak().as_ptr(),
    }
}

/// The function at `p`.
///
/// # Safety
/// `p` is a function of type `F`, a function pointer type.
unsafe fn func<F: Copy>(p: *mut c_void) -> F {
    const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
    // SAFETY: per the contract above.
    unsafe { core::mem::transmute_copy(&p) }
}

fn load() -> Result<Lib, &'static str> {
    // SAFETY: a nul-terminated name; the library stays loaded for good.
    let h = unsafe { dlopen(c"libwayland-client.so.0".as_ptr(), NOW_NOLOAD) };
    if h.is_null() {
        return Err("libwayland-client is not loaded in this process");
    }
    let sym = |name: &CStr| {
        // SAFETY: a live library and a nul-terminated name.
        let p = unsafe { dlsym(h, name.as_ptr()) };
        if p.is_null() {
            Err("libwayland-client lacks a symbol")
        } else {
            Ok(p)
        }
    };
    let none = core::ptr::null::<Interface>();
    // SAFETY: each symbol is the library's function of the signature given
    // (`wayland-client-core.h`), or its interface data.
    unsafe {
        let buffer = sym(c"wl_buffer_interface")?.cast::<Interface>();
        let params: &'static Interface = Box::leak(Box::new(interface(
            c"zwp_linux_buffer_params_v1",
            vec![
                message(c"destroy", c"", vec![]),
                message(c"add", c"huuuuu", vec![none; 6]),
                message(c"create", c"iiuu", vec![none; 4]),
                message(
                    c"create_immed",
                    c"2niiuu",
                    vec![buffer, none, none, none, none],
                ),
            ],
            vec![
                message(c"created", c"n", vec![buffer]),
                message(c"failed", c"", vec![]),
            ],
        )));
        let dmabuf: &'static Interface = Box::leak(Box::new(interface(
            c"zwp_linux_dmabuf_v1",
            vec![
                message(c"destroy", c"", vec![]),
                message(c"create_params", c"n", vec![params]),
            ],
            vec![
                message(c"format", c"u", vec![none]),
                message(c"modifier", c"3uuu", vec![none; 3]),
            ],
        )));
        Ok(Lib {
            create_queue: func(sym(c"wl_display_create_queue")?),
            destroy_queue: func(sym(c"wl_event_queue_destroy")?),
            create_wrapper: func(sym(c"wl_proxy_create_wrapper")?),
            destroy_wrapper: func(sym(c"wl_proxy_wrapper_destroy")?),
            set_queue: func(sym(c"wl_proxy_set_queue")?),
            marshal: func(sym(c"wl_proxy_marshal_array_flags")?),
            add_listener: func(sym(c"wl_proxy_add_listener")?),
            destroy: func(sym(c"wl_proxy_destroy")?),
            version: func(sym(c"wl_proxy_get_version")?),
            roundtrip: func(sym(c"wl_display_roundtrip_queue")?),
            dispatch: func(sym(c"wl_display_dispatch_queue_timeout")?),
            flush: func(sym(c"wl_display_flush")?),
            registry: sym(c"wl_registry_interface")?.cast(),
            buffer,
            callback: sym(c"wl_callback_interface")?.cast(),
            dmabuf,
            params,
        })
    }
}

impl Lib {
    /// Send request `op` on `p`; a request making an object returns it.
    ///
    /// # Safety
    /// `p` is a live proxy and `args` are the request's, `new` the
    /// interface of the object it makes (null when none).
    unsafe fn send(
        &self,
        p: Proxy,
        op: u32,
        new: *const Interface,
        flags: u32,
        args: &mut [Arg],
    ) -> Proxy {
        // SAFETY: per the contract above.
        unsafe {
            let version = (self.version)(p);
            (self.marshal)(p, op, new, version, flags, args.as_mut_ptr())
        }
    }
}

struct Globals {
    lib: &'static Lib,
    dmabuf: Proxy,
}

#[repr(C)]
struct RegistryListener {
    global: unsafe extern "C" fn(*mut Globals, Proxy, u32, *const c_char, u32),
    remove: unsafe extern "C" fn(*mut Globals, Proxy, u32),
}

unsafe extern "C" fn global(
    g: *mut Globals,
    registry: Proxy,
    name: u32,
    iface: *const c_char,
    version: u32,
) {
    // SAFETY: the listener's data and the event's arguments.
    unsafe {
        let g = &mut *g;
        let wanted = g.lib.dmabuf;
        if !g.dmabuf.is_null()
            || CStr::from_ptr(iface) != CStr::from_ptr(wanted.name)
            || version < DMABUF_VERSION
        {
            return;
        }
        let mut args = [
            Arg { u: name },
            Arg { s: wanted.name },
            Arg { u: DMABUF_VERSION },
            Arg { o: null_mut() },
        ];
        // The bound object takes the version asked, not the registry's.
        g.dmabuf = (g.lib.marshal)(
            registry,
            op::REGISTRY_BIND,
            wanted,
            DMABUF_VERSION,
            0,
            args.as_mut_ptr(),
        );
    }
}

unsafe extern "C" fn global_remove(_: *mut Globals, _: Proxy, _: u32) {}

static REGISTRY_LISTENER: RegistryListener = RegistryListener {
    global,
    remove: global_remove,
};

#[repr(C)]
struct DmabufListener {
    format: unsafe extern "C" fn(*mut Vec<u32>, Proxy, u32),
    modifier: unsafe extern "C" fn(*mut Vec<u32>, Proxy, u32, u32, u32),
}

/// A format without a modifier says nothing of linear layout.
unsafe extern "C" fn format(_: *mut Vec<u32>, _: Proxy, _: u32) {}

unsafe extern "C" fn modifier(linear: *mut Vec<u32>, _: Proxy, format: u32, hi: u32, lo: u32) {
    if ((hi as u64) << 32 | lo as u64) == DRM_FORMAT_MOD_LINEAR {
        // SAFETY: the listener's data, touched only while the queue dispatches.
        unsafe { (*linear).push(format) };
    }
}

static DMABUF_LISTENER: DmabufListener = DmabufListener { format, modifier };

#[repr(C)]
struct ParamsListener {
    created: unsafe extern "C" fn(*const AtomicBool, Proxy, Proxy),
    failed: unsafe extern "C" fn(*const AtomicBool, Proxy),
}

/// Only `create` answers with this; `create_immed` is used.
unsafe extern "C" fn created(_: *const AtomicBool, _: Proxy, _: Proxy) {}

unsafe extern "C" fn failed(refused: *const AtomicBool, _: Proxy) {
    // SAFETY: the listener's data, alive until the params are destroyed.
    unsafe { (*refused).store(true, Ordering::Relaxed) };
}

static PARAMS_LISTENER: ParamsListener = ParamsListener { created, failed };

#[repr(C)]
struct BufferListener {
    release: unsafe extern "C" fn(*const AtomicBool, Proxy),
}

unsafe extern "C" fn release(held: *const AtomicBool, _: Proxy) {
    // SAFETY: the listener's data, alive as long as the buffer's proxy.
    unsafe { (*held).store(false, Ordering::Release) };
}

static BUFFER_LISTENER: BufferListener = BufferListener { release };

#[repr(C)]
struct CallbackListener {
    done: unsafe extern "C" fn(*const AtomicPtr<c_void>, Proxy, u32),
}

unsafe extern "C" fn done(pending: *const AtomicPtr<c_void>, cb: Proxy, _: u32) {
    // SAFETY: the listener's data, which destroys a callback still pending
    // when it goes; `cb` is that callback, ended by this event.
    unsafe {
        (*pending).store(null_mut(), Ordering::Release);
        if let Ok(lib) = lib() {
            (lib.destroy)(cb);
        }
    }
}

static CALLBACK_LISTENER: CallbackListener = CallbackListener { done };

pub(crate) struct Connection {
    lib: &'static Lib,
    display: *mut c_void,
    queue: *mut c_void,
    surface: Proxy,
    dmabuf: Proxy,
    linear: *mut Vec<u32>,
}

// SAFETY: libwayland-client's proxies and queues may be used from any
// thread; the driver dispatches its queue from one at a time (`surface.rs`
// holds the connection under a lock).
unsafe impl Send for Connection {}

impl Connection {
    /// Reach the compositor of `display`, for `surface` on it.
    ///
    /// # Safety
    /// `display` and `surface` are the application's live `wl_display` and
    /// `wl_surface` on it.
    pub(crate) unsafe fn new(
        display: *mut c_void,
        surface: *mut c_void,
    ) -> Result<Self, &'static str> {
        let lib = lib()?;
        // SAFETY: per the contract above; each proxy made below is ended by
        // `drop` or before returning.
        unsafe {
            let queue = (lib.create_queue)(display);
            let wrapper = (lib.create_wrapper)(display);
            (lib.set_queue)(wrapper, queue);
            let registry = lib.send(
                wrapper,
                op::DISPLAY_GET_REGISTRY,
                lib.registry,
                0,
                &mut [Arg { o: null_mut() }],
            );
            (lib.destroy_wrapper)(wrapper);
            let mut globals = Globals {
                lib,
                dmabuf: null_mut(),
            };
            (lib.add_listener)(
                registry,
                (&raw const REGISTRY_LISTENER).cast(),
                (&raw mut globals).cast(),
            );
            let found = (lib.roundtrip)(display, queue) >= 0;
            (lib.destroy)(registry);
            let surface = (lib.create_wrapper)(surface);
            (lib.set_queue)(surface, queue);
            let conn = Connection {
                lib,
                display,
                queue,
                surface,
                dmabuf: globals.dmabuf,
                linear: Box::into_raw(Box::default()),
            };
            if !found || conn.dmabuf.is_null() {
                return Err("the compositor offers no linux-dmabuf at version 3");
            }
            (lib.add_listener)(
                conn.dmabuf,
                (&raw const DMABUF_LISTENER).cast(),
                conn.linear.cast(),
            );
            if (lib.roundtrip)(display, queue) < 0 {
                return Err("the connection to the compositor failed");
            }
            Ok(conn)
        }
    }

    pub(crate) fn takes(&self, fourcc: u32) -> bool {
        // SAFETY: written only while the queue dispatches, under `&mut self`
        // or before `new` returned.
        unsafe { (*self.linear).contains(&fourcc) }
    }

    pub(crate) fn buffer(&mut self, fd: OwnedFd, plane: Plane) -> Result<Buffer, &'static str> {
        let lib = self.lib;
        let refused = AtomicBool::new(false);
        let held = Box::new(AtomicBool::new(false));
        // SAFETY: live proxies; each request's arguments as the protocol
        // has them. libwayland duplicates the fd as it marshals.
        unsafe {
            let params = lib.send(
                self.dmabuf,
                op::DMABUF_CREATE_PARAMS,
                lib.params,
                0,
                &mut [Arg { o: null_mut() }],
            );
            (lib.add_listener)(
                params,
                (&raw const PARAMS_LISTENER).cast(),
                (&raw const refused).cast(),
            );
            let mut add = [
                Arg { h: fd.as_raw_fd() },
                Arg { u: 0 },
                Arg { u: plane.offset },
                Arg { u: plane.stride },
                Arg {
                    u: (DRM_FORMAT_MOD_LINEAR >> 32) as u32,
                },
                Arg {
                    u: DRM_FORMAT_MOD_LINEAR as u32,
                },
            ];
            lib.send(params, op::PARAMS_ADD, core::ptr::null(), 0, &mut add);
            let mut create = [
                Arg { o: null_mut() },
                Arg {
                    i: plane.width as i32,
                },
                Arg {
                    i: plane.height as i32,
                },
                Arg { u: plane.fourcc },
                Arg { u: 0 },
            ];
            let proxy = lib.send(params, op::PARAMS_CREATE_IMMED, lib.buffer, 0, &mut create);
            // The compositor answers a buffer it cannot take with `failed`.
            let answered = (lib.roundtrip)(self.display, self.queue) >= 0;
            lib.send(
                params,
                op::PARAMS_DESTROY,
                core::ptr::null(),
                DESTROY,
                &mut [],
            );
            let buffer = Buffer { lib, proxy, held };
            if !answered {
                return Err("the connection to the compositor failed");
            }
            if refused.load(Ordering::Relaxed) {
                return Err("the compositor refused the buffer");
            }
            (lib.add_listener)(
                proxy,
                (&raw const BUFFER_LISTENER).cast(),
                (&raw const *buffer.held).cast(),
            );
            Ok(buffer)
        }
    }

    pub(crate) fn show(&mut self, b: &Buffer, frame: Option<&Frame>) {
        let (lib, s) = (self.lib, self.surface);
        let none = core::ptr::null();
        // SAFETY: live proxies; each request's arguments as the protocol has them.
        unsafe {
            lib.send(
                s,
                op::SURFACE_ATTACH,
                none,
                0,
                &mut [Arg { o: b.proxy }, Arg { i: 0 }, Arg { i: 0 }],
            );
            let mut all = [
                Arg { i: 0 },
                Arg { i: 0 },
                Arg { i: i32::MAX },
                Arg { i: i32::MAX },
            ];
            // Damage in the buffer's own coordinates, where the surface has
            // them; surface coordinates may be scaled, so all of it either way.
            let damage = if (lib.version)(s) >= op::DAMAGE_BUFFER_SINCE {
                op::SURFACE_DAMAGE_BUFFER
            } else {
                op::SURFACE_DAMAGE
            };
            lib.send(s, damage, none, 0, &mut all);
            b.held.store(true, Ordering::Release);
            if let Some(f) = frame {
                let cb = lib.send(
                    s,
                    op::SURFACE_FRAME,
                    lib.callback,
                    0,
                    &mut [Arg { o: null_mut() }],
                );
                f.pending.store(cb, Ordering::Release);
                (lib.add_listener)(
                    cb,
                    (&raw const CALLBACK_LISTENER).cast(),
                    (&raw const f.pending).cast(),
                );
            }
            lib.send(s, op::SURFACE_COMMIT, none, 0, &mut []);
            // A full socket is written by the next dispatch; a dead one is
            // found there too.
            (lib.flush)(self.display);
        }
    }

    /// Run the events the compositor has sent this connection, waiting up
    /// to `timeout` (`None`: without end) for some when none have come.
    /// False when the time ran out with none; an error when the connection
    /// has failed.
    pub(crate) fn dispatch(&mut self, timeout: Option<Duration>) -> Result<bool, ()> {
        let t = timeout.map(|t| Timespec {
            sec: t.as_secs().min(i64::MAX as u64) as i64,
            nsec: t.subsec_nanos() as i64,
        });
        let tp = t
            .as_ref()
            .map_or(core::ptr::null(), |t| t as *const Timespec);
        // SAFETY: the application's display and the driver's queue on it.
        match unsafe { (self.lib.dispatch)(self.display, self.queue, tp) } {
            n if n < 0 => Err(()),
            0 => Ok(false),
            _ => Ok(true),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let lib = self.lib;
        // SAFETY: every proxy on the queue ends before the queue does;
        // buffers and callbacks ended with their swapchains.
        unsafe {
            if !self.dmabuf.is_null() {
                lib.send(
                    self.dmabuf,
                    op::DMABUF_DESTROY,
                    core::ptr::null(),
                    DESTROY,
                    &mut [],
                );
            }
            (lib.destroy_wrapper)(self.surface);
            (lib.destroy_queue)(self.queue);
            drop(Box::from_raw(self.linear));
        }
    }
}

pub(crate) struct Plane {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub offset: u32,
    pub fourcc: u32,
}

pub(crate) struct Buffer {
    lib: &'static Lib,
    proxy: Proxy,
    /// Shown and not yet released: the compositor may still read it.
    held: Box<AtomicBool>,
}

// SAFETY: as for Connection.
unsafe impl Send for Buffer {}

impl Buffer {
    pub(crate) fn held(&self) -> bool {
        self.held.load(Ordering::Acquire)
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: the buffer's live proxy; no event of it runs afterwards.
        unsafe {
            self.lib.send(
                self.proxy,
                op::BUFFER_DESTROY,
                core::ptr::null(),
                DESTROY,
                &mut [],
            )
        };
    }
}

#[derive(Default)]
pub(crate) struct Frame {
    pending: AtomicPtr<c_void>,
}

impl Frame {
    pub(crate) fn pending(&self) -> bool {
        !self.pending.load(Ordering::Acquire).is_null()
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        let cb = self.pending.swap(null_mut(), Ordering::AcqRel);
        if let (false, Ok(lib)) = (cb.is_null(), lib()) {
            // SAFETY: the callback still pending, which nothing else ends.
            unsafe { (lib.destroy)(cb) };
        }
    }
}
