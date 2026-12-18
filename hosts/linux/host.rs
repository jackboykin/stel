//! stel as a Linux drm driver: the core, and the kernel as its platform.
//!
//! `stel-drm ledger` reads the card's ledger without root, and takes
//! nothing of the card; debugfs's `stel_state` prints it too. ftrace and kprobes reach
//! only the C here, not the Rust.

#[path = "../../core/src/mod.rs"]
mod stel;

mod card;
mod ioctl;
mod platform;

const __LOG_PREFIX: &[u8] = b"stel\0";
