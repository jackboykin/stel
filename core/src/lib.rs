//! Cargo entry point for `stel-core`.
//!
//! The modules live in `src/mod.rs` so a kernel module can include them as a
//! submodule: `#![no_std]` lives only here, and nothing under `src/` uses a
//! `crate::` path.

#![no_std]

#[cfg(any(test, feature = "mock"))]
extern crate std;

#[path = "mod.rs"]
mod core_root;

pub use core_root::*;
