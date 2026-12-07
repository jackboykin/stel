extern crate stel_vk;

use stel_core::discovery::parse_discovery_binary;
use stel_core::error::{Error, ErrorKind};
use stel_core::iface::{Blocks, Engine, IndirectBuffer, Interface, MemType, Memory, Queue};
use stel_core::props::DeviceProps;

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
    fn alloc(&mut self, bytes: u64, _blocks: Blocks, _mtype: MemType) -> Result<Memory, Error> {
        Err(ErrorKind::Unsupported.at("alloc on a described card", 0u8, bytes))
    }
    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        Err(ErrorKind::Unsupported.at("free on a described card", mem.va, 0u8))
    }
    fn create_queue(&mut self, _engine: Engine) -> Result<Queue, Error> {
        Err(ErrorKind::Unsupported.at("queue on a described card", 0u8, 0u8))
    }
    fn destroy_queue(&mut self, queue: Queue) -> Result<(), Error> {
        Err(ErrorKind::Unsupported.at("queue on a described card", queue.id, 0u8))
    }
    fn submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        Err(ErrorKind::Unsupported.at("submit on a described card", queue.id, ibs.len()))
    }
    fn wait(&mut self, queue: &Queue, value: u64, _timeout_ns: u64) -> Result<bool, Error> {
        Err(ErrorKind::Unsupported.at("wait on a described card", queue.id, value))
    }
    fn flush_hdp(&mut self) -> Result<(), Error> {
        Err(ErrorKind::Unsupported.at("flush_hdp on a described card", 0u8, 0u8))
    }
}

#[unsafe(no_mangle)]
pub fn stel_open_card() -> Result<stel_vk::Card, Error> {
    let mut props = DeviceProps::new();
    parse_discovery_binary(DISCOVERY, &mut props)?;
    props.vendor_id = VENDOR_ID;
    props.device_id = DEVICE_ID;
    props.vram_size_bytes = VRAM_BYTES;
    props.visible_vram_bytes = VRAM_BYTES;
    Ok(stel_vk::Card {
        calls: Box::new(Described { props }),
        sleep: None,
    })
}
