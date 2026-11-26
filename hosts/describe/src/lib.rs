//! The describe host: the Vulkan icd over a card that is only described.
//!
//! It opens nothing. The card is navi 48 as its own discovery table and its
//! pci id and vram size state it, so what the driver reports before a device
//! exists can be read without the card; every call that would need the card
//! is refused.

// The driver's `vk_icd*` exports reach the shared object only if it is linked.
extern crate stel_vk;

use stel_core::discovery::parse_discovery_binary;
use stel_core::error::{Error, ErrorKind};
use stel_core::iface::{Interface, Memory, Mode};
use stel_core::pm4::QueueMap;
use stel_core::props::DeviceProps;

/// navi 48's discovery table, read from amdgpu's debugfs `amdgpu_discovery`.
const DISCOVERY: &[u8] = include_bytes!("../../../core/testdata/navi48-discovery.bin");

const VENDOR_ID: u16 = 0x1002;
const DEVICE_ID: u16 = 0x7550;

/// The discovery table does not hold the vram size (the core reads it from
/// `RCC_CONFIG_MEMSIZE`); this is what the rx 9070 xt reports there, and its
/// bar0 spans all of it.
const VRAM_BYTES: u64 = 17_095_983_104;

struct Described {
    props: DeviceProps,
}

impl Interface for Described {
    fn props(&self) -> &DeviceProps {
        &self.props
    }
    fn free_vram(&self) -> u64 {
        0
    }
    fn alloc(&mut self, bytes: u64) -> Result<Memory, Error> {
        Err(ErrorKind::Unsupported.at("alloc on a described card", 0u8, bytes))
    }
    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        Err(ErrorKind::Unsupported.at("free on a described card", mem.va, 0u8))
    }
    fn share(&mut self, mem: &Memory) -> Result<u64, Error> {
        Err(ErrorKind::Unsupported.at("share on a described card", mem.va, 0u8))
    }
    fn accept(&mut self, name: u64) -> Result<Memory, Error> {
        Err(ErrorKind::Unsupported.at("accept on a described card", name, 0u8))
    }
    fn create_queue(&mut self) -> Result<QueueMap, Error> {
        Err(ErrorKind::Unsupported.at("queue on a described card", 0u8, 0u8))
    }
    fn destroy_queue(&mut self, queue: QueueMap) -> Result<(), Error> {
        Err(ErrorKind::Unsupported.at("queue on a described card", queue.id, 0u8))
    }
    fn wait(&mut self, queue: &QueueMap, value: u64, _timeout_ns: u64) -> Result<bool, Error> {
        Err(ErrorKind::Unsupported.at("wait on a described card", queue.id, value))
    }
    fn mode(&self) -> Option<Mode> {
        None
    }
    fn flip(&mut self, va: u64) -> Result<(), Error> {
        Err(ErrorKind::Unsupported.at("flip on a described card", va, 0u8))
    }
}

#[unsafe(no_mangle)]
pub fn stel_open_card() -> Result<Box<dyn Interface + Send>, Error> {
    let mut props = DeviceProps::new();
    parse_discovery_binary(DISCOVERY, &mut props)?;
    props.vendor_id = VENDOR_ID;
    props.device_id = DEVICE_ID;
    props.vram_size_bytes = VRAM_BYTES;
    props.visible_vram_bytes = VRAM_BYTES;
    Ok(Box::new(Described { props }))
}
