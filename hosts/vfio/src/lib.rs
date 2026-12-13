pub mod vfio;

// The driver's `vk_icd*` exports reach the shared object only if it is linked.
extern crate stel_vk;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use stel_core::error::{Error, ErrorKind};
use stel_core::iface::{Blocks, Engine, IndirectBuffer, Interface, Local, MemType, Memory, Queue};
use stel_core::mem::BLOCK_SIZE;
use stel_core::props::DeviceProps;
use stel_core::vm::VA_WINDOW_BYTES;

use crate::vfio::VfioPlatform;

/// A run stops once hotspot or memory reaches this: about 25 C under the
/// card's pptable limits (hotspot 110 C, memory 108 C, as amdgpu's hwmon
/// `temp2_crit` and `temp3_crit` report them on this card).
pub const HOT_LIMIT_C: u32 = 85;

const DEFAULT_PCI: &str = "0000:03:00.0";
const DEFAULT_GROUP: u32 = 14;
const DEFAULT_FW_DIR: &str = "/run/current-system/firmware/amdgpu";
const GUARD_EVERY: Duration = Duration::from_millis(100);

struct Opened {
    /// Taken only when dropped, to be closed.
    card: Option<Local<VfioPlatform>>,
    props: DeviceProps,
    host_bytes: u64,
    checked: Instant,
    started: Instant,
    log_periodic: bool,
}

fn host_memory_budget() -> u64 {
    let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") else {
        return 0;
    };
    let Some(kb) = meminfo.lines().find_map(|line| {
        line.strip_prefix("MemTotal:")?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()
    }) else {
        return 0;
    };
    (kb.saturating_mul(1024) / 2).min(VA_WINDOW_BYTES) & !(BLOCK_SIZE - 1)
}

// SAFETY: the platform's raw views are of the card's bars and dma memory,
// valid from any thread; the driver serialises every call through a mutex.
unsafe impl Send for Opened {}

impl Opened {
    fn card(&mut self) -> Result<&mut Local<VfioPlatform>, Error> {
        self.card
            .as_mut()
            .ok_or(ErrorKind::Lost.at("card closed", 0u8, 0u8))
    }

    fn log_metrics(&mut self, when: &str) -> Result<u32, Error> {
        let m = self.card()?.device().read_metrics()?;
        eprintln!(
            "[stel-vfio] {when}: gfxclk {}/{} MHz (pre/post deep sleep), uclk {} MHz, fclk {} MHz, gfx {}%, {} W, hotspot {} C, mem {} C",
            m.gfxclk_pre_ds_mhz,
            m.gfxclk_post_ds_mhz,
            m.uclk_mhz,
            m.fclk_mhz,
            m.gfx_activity_pct,
            m.socket_power_w,
            m.temp_hotspot_c,
            m.temp_mem_c
        );
        Ok(m.temp_hotspot_c.max(m.temp_mem_c))
    }

    fn guard(&mut self) -> Result<(), Error> {
        if self.checked.elapsed() < GUARD_EVERY {
            return Ok(());
        }
        self.checked = Instant::now();
        let m = self.card()?.device().read_metrics()?;
        if self.log_periodic {
            let ms = self.started.elapsed().as_millis();
            eprintln!(
                "[stel-vfio] t+{ms}ms: gfxclk {}/{} MHz (pre/post deep sleep), uclk {} MHz, fclk {} MHz, gfx {}%, {} W, vddgfx {} mV, hotspot {} C, mem {} C",
                m.gfxclk_pre_ds_mhz,
                m.gfxclk_post_ds_mhz,
                m.uclk_mhz,
                m.fclk_mhz,
                m.gfx_activity_pct,
                m.socket_power_w,
                m.vdd_gfx_mv,
                m.temp_hotspot_c,
                m.temp_mem_c
            );
        }
        let hottest = m.temp_hotspot_c.max(m.temp_mem_c);
        if hottest >= HOT_LIMIT_C {
            return Err(ErrorKind::Unsupported
                .at("card temperature under the guard (C)", 0u8, hottest)
                .want(HOT_LIMIT_C));
        }
        Ok(())
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        if let Err(e) = self.log_metrics("closing") {
            eprintln!("[stel-vfio] closing: reading metrics: {e}");
        }
        if let Some(card) = self.card.as_mut() {
            eprint!(
                "[stel-vfio] the waits on the card:\n{}",
                card.device().platform().waits
            );
        }
        // A fault nothing waited on would otherwise go unseen. A clean close
        // holds none, and its idle engines are nothing to show.
        if let Some(card) = self.card.as_mut()
            && card.device().fault_held()
        {
            let dev = card.device();
            dev.log_state(format_args!("closing with a fault held"), &dev.state());
        }
        if let Some(card) = self.card.take()
            && let Err(e) = card.close()
        {
            eprintln!("[stel-vfio] closing the card: {e}");
        }
    }
}

impl Interface for Opened {
    fn props(&self) -> &DeviceProps {
        &self.props
    }
    fn free_vram(&self) -> u64 {
        self.card.as_ref().map_or(0, Local::free_vram)
    }
    fn host_memory(&self) -> u64 {
        self.host_bytes
    }
    fn alloc(&mut self, bytes: u64, blocks: Blocks, mtype: MemType) -> Result<Memory, Error> {
        self.card()?.alloc(bytes, blocks, mtype)
    }
    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        self.card()?.free(mem)
    }
    fn create_queue(&mut self, engine: Engine) -> Result<Queue, Error> {
        self.card()?.create_queue(engine)
    }
    fn destroy_queue(&mut self, queue: Queue) -> Result<(), Error> {
        self.card()?.destroy_queue(queue)
    }
    fn submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        const RING_FULL_WAIT_NS: u64 = 5_000_000_000;
        loop {
            self.guard()?;
            match self.card()?.try_submit(queue, ibs) {
                Ok(seq) => return Ok(seq),
                Err(e) if e.kind == ErrorKind::QueueFull => {
                    let next = queue.completed().saturating_add(1);
                    if !self.wait(queue, next, RING_FULL_WAIT_NS)? {
                        return Err(e);
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
    fn wait(&mut self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        let end = Instant::now().checked_add(Duration::from_nanos(timeout_ns));
        loop {
            self.guard()?;
            let slice = GUARD_EVERY.as_nanos() as u64;
            if self.card()?.wait(queue, value, slice)? {
                return Ok(true);
            }
            if end.is_some_and(|e| Instant::now() >= e) {
                // A wait that times out is the moment the engines' state explains.
                let dev = self.card()?.device();
                dev.log_state(format_args!("a wait timed out"), &dev.state());
                eprint!(
                    "[stel-vfio] the waits on the card:\n{}",
                    dev.platform().waits
                );
                return Ok(false);
            }
        }
    }
    fn flush_hdp(&mut self) -> Result<(), Error> {
        self.card()?.flush_hdp()
    }
}

/// The icd's way in: bring the card named by `STEL_PCI`, `STEL_GROUP` and
/// `STEL_FW_DIR` (defaults: this machine's card) up and open it.
#[unsafe(no_mangle)]
pub fn stel_open_card() -> Result<stel_vk::Card, Error> {
    let env = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string());
    let pci = env("STEL_PCI", DEFAULT_PCI);
    let group = env("STEL_GROUP", &DEFAULT_GROUP.to_string())
        .parse()
        .unwrap_or(DEFAULT_GROUP);
    let fw = PathBuf::from(env("STEL_FW_DIR", DEFAULT_FW_DIR));
    let platform = VfioPlatform::open(group, &pci, fw, std::env::var("STEL_VERBOSE").is_ok())
        .map_err(|e| {
            eprintln!("[stel-vfio] opening {pci}: {e}");
            ErrorKind::PlatformIo.at(
                "vfio open (errno)",
                0u8,
                e.raw_os_error().unwrap_or(0) as u32,
            )
        })?;
    let card = Local::open(platform)?;
    let mut opened = Opened {
        props: *card.props(),
        host_bytes: host_memory_budget(),
        card: Some(card),
        checked: Instant::now(),
        started: Instant::now(),
        log_periodic: std::env::var("STEL_LOG_METRICS").is_ok(),
    };
    opened.log_metrics("opened")?;
    Ok(stel_vk::Card {
        calls: Box::new(opened),
        sleep: None,
    })
}
