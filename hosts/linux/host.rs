//! stel as a Linux drm driver: the core, and the kernel as its platform.

#[path = "../../core/src/mod.rs"]
mod stel;

mod card;
mod ioctl;
mod platform;

const __LOG_PREFIX: &[u8] = b"stel\0";
