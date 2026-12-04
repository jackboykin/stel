use stel_vk_defs as vk_defs;

mod advert;
mod blend;
mod cmd;
mod decode;
mod depth;
mod descriptor;
mod device;
mod draw;
mod dynamic;
mod event;
mod export;
mod format;
#[rustfmt::skip]
mod format_caps_defs;
#[rustfmt::skip]
mod format_defs;
mod handle;
mod icd;
mod instance;
mod internal;
mod memory;
#[rustfmt::skip]
mod modifier_defs;
mod pass;
mod physical;
mod pipeline_cache;
mod preamble;
#[rustfmt::skip]
mod preamble_defs;
mod query;
mod render;
mod resource;
mod shader;
#[rustfmt::skip]
mod state_defs;
mod surface;
mod swapchain;
mod sync;
#[cfg(test)]
mod testing;
mod texel;
mod vertex;
pub mod video;
mod view;
mod wayland;
mod xfb;

use std::sync::{Arc, Mutex, MutexGuard, Weak};

use stel_core::error::Error;
use stel_core::iface::Interface;
use stel_core::props::DeviceProps;

pub type Card = Box<dyn Interface + Send>;

unsafe extern "Rust" {
    fn stel_open_card() -> Result<Card, Error>;
}

pub struct Shared {
    card: Mutex<Card>,
    props: DeviceProps,
}

/// The card this process has open, if any. A process holds a card once,
/// so every instance shares the one open, and it closes with the last.
static OPEN: Mutex<Weak<Shared>> = Mutex::new(Weak::new());

impl Shared {
    fn open() -> Result<Arc<Self>, Error> {
        let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(shared) = open.upgrade() {
            return Ok(shared);
        }
        // SAFETY: the host defines this function with this signature.
        let card = unsafe { stel_open_card() }?;
        let props = *card.props();
        let shared = Arc::new(Self {
            card: Mutex::new(card),
            props,
        });
        *open = Arc::downgrade(&shared);
        Ok(shared)
    }

    /// The card, for one call. A panic elsewhere does not make it unusable.
    fn card(&self) -> MutexGuard<'_, Card> {
        self.card.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn report(what: &str, e: &Error) {
    eprintln!("[stel-vk] {what}: {e}");
}
