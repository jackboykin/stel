extern crate stel_vk;

use std::sync::atomic::{AtomicU32, Ordering};

use stel_core::error::Error;
use stel_core::iface::{IndirectBuffer, Interface, Local, Memory, Mode, Queue};
use stel_core::mock::MockPlatform;
use stel_core::pm4::GFX_RING_BYTES;
use stel_core::props::DeviceProps;

struct Mocked(Local<MockPlatform>);

// SAFETY: the model shares its state only within this value, and the driver
// calls an interface from one thread at a time.
unsafe impl Send for Mocked {}

fn dump_ring(local: &Local<MockPlatform>, queue: &Queue) {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let Some(dir) = std::env::var_os("STEL_DUMP_IB") else {
        return;
    };
    let mut bytes = vec![0u8; GFX_RING_BYTES as usize];
    if let Err(e) = local.read_ring(queue, &mut bytes) {
        eprintln!("[stel-mock] read ring: {e}");
        return;
    }
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::path::Path::new(&dir).join(format!("ring-{n}.bin"));
    if let Err(e) = std::fs::write(&path, bytes) {
        eprintln!("[stel-mock] dump {}: {e}", path.display());
    }
}

impl Interface for Mocked {
    fn props(&self) -> &DeviceProps {
        self.0.props()
    }
    fn free_vram(&self) -> u64 {
        self.0.free_vram()
    }
    fn alloc(&mut self, bytes: u64) -> Result<Memory, Error> {
        self.0.alloc(bytes)
    }
    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        self.0.free(mem)
    }
    fn share(&mut self, mem: &Memory) -> Result<u64, Error> {
        self.0.share(mem)
    }
    fn accept(&mut self, name: u64) -> Result<Memory, Error> {
        self.0.accept(name)
    }
    fn create_queue(&mut self) -> Result<Queue, Error> {
        self.0.create_queue()
    }
    fn destroy_queue(&mut self, queue: Queue) -> Result<(), Error> {
        dump_ring(&self.0, &queue);
        self.0.destroy_queue(queue)
    }
    fn submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        self.0.submit(queue, ibs)
    }
    fn wait(&mut self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        self.0.wait(queue, value, timeout_ns)
    }
    fn flush_hdp(&mut self) -> Result<(), Error> {
        self.0.flush_hdp()
    }
    fn mode(&self) -> Option<Mode> {
        self.0.mode()
    }
    fn flip(&mut self, va: u64) -> Result<(), Error> {
        self.0.flip(va)
    }
}

#[unsafe(no_mangle)]
pub fn stel_open_card() -> Result<Box<dyn Interface + Send>, Error> {
    Ok(Box::new(Mocked(Local::open(MockPlatform::new(
        false, false,
    ))?)))
}
