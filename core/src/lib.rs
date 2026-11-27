//! Cargo entry point for `stel-core`.
//!
//! Kbuild includes `src/mod.rs` directly as a submodule of the kernel module
//! crate, so `#![no_std]` lives only here and nothing under `src/` uses a
//! `crate::` path.

#![no_std]
// A kernel gives the core no float registers.
#![deny(clippy::float_arithmetic)]

#[cfg(any(test, feature = "mock"))]
extern crate std;

#[path = "mod.rs"]
mod core_root;

pub use core_root::*;
