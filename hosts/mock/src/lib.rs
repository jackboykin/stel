//! The Vulkan driver over the model of the card (`stel_core::mock`), with
//! no card. The model runs no shader, so this host runs the compute ones:
//! what a submission dispatches, copies and writes is done on the cpu as
//! the simulator does it, before the model signals the submission done.
//! Nothing is drawn. A submission whose compute work the simulator cannot
//! run is refused: memory nothing computed would otherwise be read as the
//! card's answer.

extern crate stel_vk;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

use stel_core::error::{Error, ErrorKind};
use stel_core::iface::{Blocks, IndirectBuffer, Interface, Local, MemType, Memory, Queue};
use stel_core::mock::MockPlatform;
use stel_core::pm4::GFX_RING_BYTES;
use stel_core::props::DeviceProps;
use stel_sim::cp::Cp;
use stel_sim::{SimError, Space};

struct Mocked {
    card: Local<MockPlatform>,
    live: Vec<Memory>,
    processors: BTreeMap<u32, Cp>,
}

struct Live<'a>(&'a [Memory]);

impl Live<'_> {
    fn view(&self, va: u64, len: usize) -> Result<*mut u8, SimError> {
        let within = |m: &&Memory| {
            let end = va.checked_add(len as u64);
            m.va <= va && end.is_some_and(|end| end <= m.va + m.bytes)
        };
        let m = self.0.iter().find(within).ok_or_else(|| {
            SimError::Fault(format!("{len} bytes at {va:#x}, in no live allocation"))
        })?;
        // SAFETY: the offset is within the allocation's view, by `within`.
        Ok(unsafe { m.cpu.add((va - m.va) as usize) })
    }
}

impl Space for Live<'_> {
    fn read(&self, va: u64, out: &mut [u8]) -> Result<(), SimError> {
        let from = self.view(va, out.len())?;
        // SAFETY: `from` views `out.len()` bytes of a live allocation.
        unsafe { core::ptr::copy_nonoverlapping(from, out.as_mut_ptr(), out.len()) };
        Ok(())
    }

    fn write(&mut self, va: u64, data: &[u8]) -> Result<(), SimError> {
        let to = self.view(va, data.len())?;
        // SAFETY: `to` views `data.len()` bytes of a live allocation.
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len()) };
        Ok(())
    }
}

impl Mocked {
    fn compute(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<(), Error> {
        let Some(cp) = self.processors.get_mut(&queue.id) else {
            return Ok(());
        };
        let mut mem = Live(&self.live);
        for ib in ibs {
            let mut bytes = vec![0u8; ib.dwords as usize * 4];
            let words = |b: &[u8; 4]| u32::from_le_bytes(*b);
            let ran = mem.read(ib.va, &mut bytes).and_then(|()| {
                let packets: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(words).collect();
                cp.run(&packets, &mut mem)
            });
            if let Err(e) = ran {
                eprintln!("[stel-mock] not computed: {e}");
                return Err(ErrorKind::Unsupported.at("compute the model can run", ib.va, 0u8));
            }
        }
        Ok(())
    }
}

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
        self.card.props()
    }
    fn free_vram(&self) -> u64 {
        self.card.free_vram()
    }
    fn alloc(&mut self, bytes: u64, blocks: Blocks, mtype: MemType) -> Result<Memory, Error> {
        let mem = self.card.alloc(bytes, blocks, mtype)?;
        self.live.push(mem);
        Ok(mem)
    }
    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        self.live.retain(|m| m.va != mem.va);
        self.card.free(mem)
    }
    fn create_queue(&mut self) -> Result<Queue, Error> {
        let queue = self.card.create_queue()?;
        match Cp::new(&self.card.props().ips) {
            Ok(cp) => drop(self.processors.insert(queue.id, cp)),
            Err(e) => eprintln!("[stel-mock] no command processor: {e}"),
        }
        Ok(queue)
    }
    fn destroy_queue(&mut self, queue: Queue) -> Result<(), Error> {
        dump_ring(&self.card, &queue);
        self.processors.remove(&queue.id);
        self.card.destroy_queue(queue)
    }
    fn submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        self.compute(queue, ibs)?;
        self.card.submit(queue, ibs)
    }
    fn wait(&mut self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        self.card.wait(queue, value, timeout_ns)
    }
    fn flush_hdp(&mut self) -> Result<(), Error> {
        self.card.flush_hdp()
    }
}

#[unsafe(no_mangle)]
pub fn stel_open_card() -> Result<Box<dyn Interface + Send>, Error> {
    Ok(Box::new(Mocked {
        card: Local::open(MockPlatform::new(false, false))?,
        live: Vec::new(),
        processors: BTreeMap::new(),
    }))
}
