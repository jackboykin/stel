use std::panic::{AssertUnwindSafe, catch_unwind};

macro_rules! functions {
    ($($name:ident($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        $(pub(crate) type $name = unsafe extern "C" fn($($arg),*) $(-> $ret)?;)*
    };
}

macro_rules! done {
    (unsafe $body:expr) => {
        // SAFETY: the pointers are what the function asks of its caller.
        unsafe { $body }
    };
    ($body:expr) => {
        $body
    };
}

mod api;
mod buffer;
mod codec;
mod context;
mod draw;
mod egl;
#[rustfmt::skip]
mod egl_defs;
mod format;
mod framebuffer;
mod gbm;
#[rustfmt::skip]
mod gl_defs;
mod gpu;
mod program;
mod query;
mod sync;
mod texture;

fn report(why: &str) {
    stel_vk::say("stel-gl", format_args!("{why}"));
}

/// No panic may cross into C.
fn door<T>(or: impl FnOnce() -> T, call: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(call)).unwrap_or_else(|_| or())
}
