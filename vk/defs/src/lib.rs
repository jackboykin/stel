//! Vulkan's own types, enumerants and commands, as the headers lay them out,
//! and every format as vk.xml describes it: what the driver and the programs
//! that check it through the loader share.

#![no_std]

#[rustfmt::skip]
mod defs;

pub use defs::*;
