use stel_vk_defs as vk_defs;

macro_rules! say {
    ($($what:tt)*) => { $crate::say("stel-vk", format_args!($($what)*)) };
}

mod advert;
mod arena;
pub mod blend;
pub mod cmd;
mod decode;
pub mod depth;
mod descriptor;
pub mod device;
pub mod draw;
mod dynamic;
mod event;
pub mod format;
#[rustfmt::skip]
mod format_caps_defs;
#[rustfmt::skip]
mod format_defs;
pub mod gfx12;
pub mod handle;
mod icd;
mod instance;
pub mod internal;
pub mod memory;
#[rustfmt::skip]
mod modifier_defs;
mod pass;
pub mod physical;
mod pipeline_cache;
#[rustfmt::skip]
mod preamble_defs;
pub mod query;
pub mod render;
pub mod resource;
pub mod shader;
#[rustfmt::skip]
mod state_defs;
mod surface;
mod swapchain;
pub mod sync;
#[cfg(test)]
mod testing;
pub mod texel;
pub mod vertex;
pub mod video;
mod view;
mod wayland;
mod xfb;

use core::fmt::Arguments;
use core::sync::atomic::{AtomicBool, Ordering};
use std::io::Write;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use stel_core::error::{Error, ErrorKind};
use stel_core::iface::{Blocks, DrmNodes, Interface, MemType, Memory, Queue, Sleep};
use stel_core::props::DeviceProps;
use view::Borders;

pub struct File(OwnedFd);

impl File {
    /// # Safety
    /// `fd` is open, and nothing else closes it.
    pub unsafe fn own(fd: i32) -> Self {
        // SAFETY: per the contract above.
        Self(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    pub fn copy_of(fd: i32) -> Option<Self> {
        if fd < 0 {
            return None;
        }
        // SAFETY: only duplicated, which fails if nothing is open.
        let theirs = unsafe { BorrowedFd::borrow_raw(fd) };
        theirs.try_clone_to_owned().ok().map(Self)
    }

    pub fn fd(&self) -> i32 {
        self.0.as_raw_fd()
    }

    pub fn into_fd(self) -> i32 {
        self.0.into_raw_fd()
    }
}

pub struct Card {
    pub calls: Box<dyn Interface + Send>,
    pub sleep: Option<Box<dyn Sleep + Send + Sync>>,
}

unsafe extern "Rust" {
    fn stel_open_card() -> Result<Card, Error>;
}

pub struct Shared {
    calls: Mutex<Box<dyn Interface + Send>>,
    sleep: Option<Box<dyn Sleep + Send + Sync>>,
    pub props: DeviceProps,
    host_bytes: u64,
    lost: AtomicBool,
    turn: sync::Turn,
    borders: Mutex<Borders>,
}

/// The card this process has open, if any. A process holds a card once,
/// so every instance shares the one open, and it closes with the last.
static OPEN: Mutex<Weak<Shared>> = Mutex::new(Weak::new());

impl Drop for Shared {
    fn drop(&mut self) {
        let table = self.borders().table;
        if let Err(e) = self.card().free(table) {
            report("freeing the border colours", &e);
        }
    }
}

impl Shared {
    pub fn open() -> Result<Arc<Self>, Error> {
        let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(shared) = open.upgrade().filter(|s| !s.is_lost()) {
            return Ok(shared);
        }
        // SAFETY: the host defines this function with this signature.
        let shared = Arc::new(Self::from_card(unsafe { stel_open_card() }?)?);
        *open = Arc::downgrade(&shared);
        Ok(shared)
    }

    pub(crate) fn from_card(Card { mut calls, sleep }: Card) -> Result<Self, Error> {
        // The first memory taken, as `Borders` needs.
        let borders = Borders::new(calls.alloc(Borders::BYTES, Blocks::Any, MemType::Nc)?);
        let props = *calls.props();
        let host_bytes = calls.host_memory();
        Ok(Self {
            calls: Mutex::new(calls),
            sleep,
            props,
            host_bytes,
            lost: AtomicBool::new(false),
            turn: sync::Turn::default(),
            borders: Mutex::new(borders),
        })
    }

    pub(crate) fn borders(&self) -> MutexGuard<'_, Borders> {
        self.borders.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    /// Asks the card whether a reset has ended this open.
    pub fn stands(&self) -> bool {
        if let Err(e) = self.card().flush_hdp() {
            self.report("looking at the card", &e);
        }
        !self.is_lost()
    }

    fn report(&self, what: &str, e: &Error) {
        if e.kind == ErrorKind::Lost {
            self.lost.store(true, Ordering::Release);
            self.turn.pass();
        }
        report(what, e);
    }

    pub(crate) fn has_host_memory(&self) -> bool {
        self.host_bytes > 0
    }

    pub(crate) fn memory_kinds(&self) -> impl Iterator<Item = memory::Kind> {
        memory::kinds(self.has_host_memory(), advert::shown)
    }

    pub(crate) fn memory_type_bits(&self) -> u32 {
        (1 << self.memory_kinds().count()) - 1
    }

    /// The card, for one call. A panic elsewhere does not make it unusable.
    fn card(&self) -> MutexGuard<'_, Box<dyn Interface + Send>> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn drm(&self) -> Option<DrmNodes> {
        self.card().drm()
    }

    pub fn file(&self, mem: &Memory) -> Result<File, Error> {
        let fd = self.card().share(mem)?;
        // SAFETY: a new descriptor, which nothing else closes.
        Ok(unsafe { File::own(fd as i32) })
    }

    fn wait(&self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        match &self.sleep {
            Some(sleep) => sleep.wait(queue, value, timeout_ns),
            None => self.card().wait(queue, value, timeout_ns),
        }
    }

    pub fn wait_file(&self, file: &File, timeout_ns: u64) -> Result<bool, Error> {
        match &self.sleep {
            Some(sleep) => sleep.wait_file(file.fd() as u64, timeout_ns),
            None => Err(ErrorKind::Unsupported.at("wait on a sync file", file.fd() as u32, 0u8)),
        }
    }
}

fn report(what: &str, e: &Error) {
    say!("{what}: {e}");
}

/// Says it nowhere where standard error is gone, which `eprintln` panics at.
pub fn say(who: &str, what: Arguments<'_>) {
    writeln!(std::io::stderr(), "[{who}] {what}").ok();
}
