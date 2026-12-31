//! The Vulkan driver over the model of the card (`stel_core::mock`), with
//! no card. The model's command processor runs a queue's packets in order;
//! the shaders it launches run here, in the simulator, as the processor
//! reaches each dispatch and each draw. A submission with work the simulator
//! cannot run is refused: memory nothing computed would otherwise be read as
//! the card's answer.

extern crate stel_gl;
extern crate stel_vk;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

use stel_core::error::{Error, ErrorKind};
use stel_core::iface::{Blocks, Engine, IndirectBuffer, Interface, MemType, Memory, Queue};
use stel_core::local::Local;
use stel_core::mock::{GpuMemory, MockPlatform, Shaders, Stopped};
use stel_core::pm4::GFX_RING_BYTES;
use stel_core::props::DeviceProps;
use stel_sim::cp::Cp;
use stel_sim::{SimError, Space};

struct Mocked {
    card: Local<MockPlatform>,
}

struct Reach<'a>(&'a mut dyn GpuMemory);

impl Space for Reach<'_> {
    fn read(&self, va: u64, out: &mut [u8]) -> Result<(), SimError> {
        let len = out.len();
        self.0
            .read(va, out)
            .map_err(|at| SimError::Fault(format!("{len} bytes at {va:#x}: {at:#x} is not mapped")))
    }

    fn write(&mut self, va: u64, data: &[u8]) -> Result<(), SimError> {
        let len = data.len();
        self.0
            .write(va, data)
            .map_err(|at| SimError::Fault(format!("{len} bytes at {va:#x}: {at:#x} is not mapped")))
    }
}

struct Simulated {
    fresh: Cp,
    queues: BTreeMap<usize, Cp>,
}

impl Shaders for Simulated {
    fn packet(
        &mut self,
        queue: usize,
        opcode: u32,
        body: &[u32],
        mem: &mut dyn GpuMemory,
    ) -> Result<(), Stopped> {
        let cp = self
            .queues
            .entry(queue)
            .or_insert_with(|| self.fresh.clone());
        cp.packet(opcode, body, &mut Reach(mem))
            .map_err(|e| match e {
                SimError::StepLimit(_) => Stopped::Endless,
                e => Stopped::Unmodelled(e.to_string()),
            })
    }
}

// SAFETY: the model shares its state only within this value, the shader
// engine it holds included, and the driver calls an interface from one
// thread at a time.
unsafe impl Send for Mocked {}

fn dump_ring(local: &mut Local<MockPlatform>, queue: &Queue) {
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

impl Mocked {
    fn computed(&mut self, seq: u64) -> Result<(), Error> {
        let Some(why) = self.card.platform().take_refused() else {
            return Ok(());
        };
        eprintln!("[stel-mock] not computed: {why}");
        Err(ErrorKind::Unsupported.at("compute the model can run", seq, 0u8))
    }
}

impl Interface for Mocked {
    fn props(&self) -> &DeviceProps {
        self.card.props()
    }
    fn free_vram(&mut self) -> u64 {
        self.card.free_vram()
    }
    fn host_memory(&self) -> u64 {
        256 << 20
    }
    fn alloc(&mut self, bytes: u64, blocks: Blocks, mtype: MemType) -> Result<Memory, Error> {
        self.card.alloc(bytes, blocks, mtype)
    }
    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        self.card.free(mem)
    }
    fn create_queue(&mut self, engine: Engine) -> Result<Queue, Error> {
        self.card.create_queue(engine)
    }
    fn destroy_queue(&mut self, queue: Queue) -> Result<(), Error> {
        dump_ring(&mut self.card, &queue);
        self.card.destroy_queue(queue)
    }
    /// Queues that run as they are rung have done a submission's work, or
    /// refused it, when the card has been handed it.
    fn submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        let seq = self.card.submit(queue, ibs)?;
        self.computed(seq).map(|()| seq)
    }
    fn wait(&mut self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        let done = self.card.wait(queue, value, timeout_ns);
        self.computed(value)?;
        done
    }
    fn flush_hdp(&mut self) -> Result<(), Error> {
        self.card.flush_hdp()
    }
}

#[unsafe(no_mangle)]
pub fn stel_open_card() -> Result<stel_vk::Card, Error> {
    let platform = MockPlatform::new(false, false);
    // `STEL_LAZY_QUEUES` has the queues run only as the cpu waits, so a
    // submission is still in flight when it returns.
    if std::env::var_os("STEL_LAZY_QUEUES").is_none() {
        platform.eager_queues();
    }
    let card = Local::open(platform)?;
    let fresh = Cp::new(card.props());
    let shaders = Simulated {
        fresh,
        queues: BTreeMap::new(),
    };
    card.platform().run_shaders(Box::new(shaders));
    Ok(stel_vk::Card {
        calls: Box::new(Mocked { card }),
        sleep: None,
    })
}
