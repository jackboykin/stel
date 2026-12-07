//! `stel-codec-std`: the codec's structures as the ones Vulkan's video
//! headers lay out, and those as the codec's. What a program that parses a
//! stream hands a decode queue, and what a driver reads back out of it.

#![no_std]

extern crate alloc;

pub mod av1;
pub mod h264;
