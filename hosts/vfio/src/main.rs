use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use std::{env, fs, ptr, thread};

use stel_core::device::{Device, Plug};
use stel_core::dp::caps::{Caps, Link};
use stel_core::dp::{aux, edid, train};
use stel_core::error::Error;
use stel_core::iface::{Blocks, Engine, IndirectBuffer, Interface, Local, MemType, Memory, Queue};
use stel_core::ih::v7_0::{IrqEvent, PlatformIrqIo};
use stel_core::mem::BLOCK_SIZE;
use stel_core::pm4::Pm4Builder;
use stel_core::props::ConnectorKind;
use stel_vfio::HOT_LIMIT_C;
use stel_vfio::vfio::VfioPlatform;

const DEFAULT_PCI: &str = "0000:03:00.0";
const DEFAULT_GROUP: u32 = 14;
const DEFAULT_FW_DIR: &str = "/run/current-system/firmware/amdgpu";

const TEST_PATTERN: [u32; 4] = [0xdead_beef, 0xcafe_babe, 0x1234_5678, 0x90ab_cdef];

struct Args {
    pci: String,
    group: u32,
    fw_dir: PathBuf,
    verbose: bool,
    micro: bool,
    train: bool,
    phases: Phases,
    decode: Vec<PathBuf>,
}

#[derive(Clone, Copy)]
struct Phases {
    hold: Duration,
    busy: Duration,
    plugs: Duration,
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut args = Args {
        pci: DEFAULT_PCI.to_string(),
        group: DEFAULT_GROUP,
        fw_dir: PathBuf::from(DEFAULT_FW_DIR),
        verbose: false,
        micro: false,
        train: false,
        phases: Phases {
            hold: Duration::from_secs(3),
            busy: Duration::ZERO,
            plugs: Duration::ZERO,
        },
        decode: Vec::new(),
    };

    let mut it = env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                eprintln!(
                    "Usage: stel-vfio [--pci BDF] [--group N] [--fw-dir PATH] [--plugs S] [--hold S] [--busy S] [--verbose]\n\
                     \x20      [--micro] [--train] [--decode STREAM.h264]...\n\
                     Defaults: --pci {DEFAULT_PCI} --group {DEFAULT_GROUP} --fw-dir {DEFAULT_FW_DIR} --plugs 0 --hold 3 --busy 0\n\
                     After bring-up the connectors' hot plug lines are listened to for --plugs seconds, then the\n\
                     card is watched idle for --hold seconds, then under pm4 load for --busy;\n\
                     each is capped at 10 s and the run stops if hotspot or memory reaches {HOT_LIMIT_C} C.\n\
                     With --micro the display microcontroller is started on linux's firmware, asked what it is,\n\
                     stopped and started again, and left running until the card is shut down.\n\
                     With --train every 8b/10b link the plugged monitor and card share is trained and taken down.\n\
                     With --decode the checks give way to decoding each stream on the video block, every\n\
                     picture judged against the cpu's."
                );
                return Ok(None);
            }
            "--pci" => args.pci = it.next().ok_or("--pci requires a value")?,
            "--group" => {
                let s = it.next().ok_or("--group requires a value")?;
                args.group = s.parse().map_err(|_| format!("invalid --group {s}"))?;
            }
            "--fw-dir" => {
                let s = it.next().ok_or("--fw-dir requires a value")?;
                args.fw_dir = PathBuf::from(s);
            }
            "--verbose" | "-v" => args.verbose = true,
            "--micro" => args.micro = true,
            "--train" => args.train = true,
            "--plugs" => args.phases.plugs = secs(it.next(), "--plugs")?,
            "--hold" => args.phases.hold = secs(it.next(), "--hold")?,
            "--busy" => args.phases.busy = secs(it.next(), "--busy")?,
            "--decode" => args
                .decode
                .push(it.next().ok_or("--decode requires a value")?.into()),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(Some(args))
}

/// Seconds for a watch phase, capped so no run sits long in an unknown state.
fn secs(v: Option<String>, flag: &str) -> Result<Duration, String> {
    let s = v.ok_or(format!("{flag} requires a value"))?;
    let n: u64 = s.parse().map_err(|_| format!("invalid {flag} {s}"))?;
    if n > 10 {
        return Err(format!("{flag} {n} is over the 10 s cap"));
    }
    Ok(Duration::from_secs(n))
}

fn report_sink(dev: &mut Device<VfioPlatform>, connector: usize) -> Result<(), Error> {
    let hex = |bytes: &[u8]| {
        bytes
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let started = Instant::now();
    let mut aux = dev.aux(connector)?;
    let (mut link, mut status) = ([0; 9], [0; 6]);
    println!("  {:?}", Caps::read(&mut aux)?);
    aux::read(&mut aux, 0x100, &mut link)?;
    aux::read(&mut aux, 0x200, &mut status)?;
    println!(
        "  link configuration: {}, status: {}",
        hex(&link),
        hex(&status)
    );
    let mut edid = vec![0; 256 * edid::BLOCK];
    let len = edid::read(&mut aux, &mut edid)?;
    println!("  edid: {len} bytes, all read in {:?}", started.elapsed());
    for block in edid[..len].chunks(edid::BLOCK) {
        println!("    {}", hex(block));
    }
    stel_core::edid::modes(&edid[..len], |m| {
        let t = m.timing;
        let millihertz =
            u64::from(t.pixel_clock_hz) * 1000 / (u64::from(t.h.total) * u64::from(t.v.total));
        println!(
            "  mode {}x{} at {}.{:03} Hz, {} kHz pixel clock",
            t.h.active,
            t.v.active,
            millihertz / 1000,
            millihertz % 1000,
            t.pixel_clock_hz / 1000,
        );
    });
    if let Some(r) = stel_core::edid::range(&edid[..len]) {
        println!(
            "  refresh from {} to {} Hz, pixel clock to {} MHz",
            r.min_hz,
            r.max_hz,
            r.max_clock_hz / 1_000_000
        );
    }
    Ok(())
}

fn listen(dev: &mut Device<VfioPlatform>, phase: Duration) -> Result<(), String> {
    if phase.is_zero() {
        return Ok(());
    }
    let plugs = dev.plugs().ok_or("no hot plug detectors watched")?;
    let mut irq = dev.irq_handler().map_err(|e| format!("hot plug: {e}"))?;
    let mut events = [IrqEvent {
        client_id: 0,
        src_id: 0,
        ring_id: 0,
        vmid: 0,
        pasid: 0,
        src_data: [0; 4],
    }; 16];
    println!("listening to the hot plug lines for {} s", phase.as_secs());
    let start = Instant::now();
    while start.elapsed() < phase {
        let io = PlatformIrqIo(dev.platform());
        let drained = irq.poll(&io, &mut events);
        let heard: Vec<_> = (events[..drained.events].iter())
            .filter_map(|event| plugs.take(&io, event))
            .collect();
        for plug in heard {
            println!("  at {} ms: {plug:?}", start.elapsed().as_millis());
            if let Plug::Pulse { connector } = plug {
                let mut status = [0; 7];
                let mut aux = dev.aux(connector.into()).map_err(|e| format!("aux: {e}"))?;
                aux::read(&mut aux, 0x200, &mut status).map_err(|e| format!("aux: {e}"))?;
                println!("    sink status: {status:02x?}");
            }
        }
        thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

fn lit_link(dev: &mut Device<VfioPlatform>, when: &str) {
    let mut status = [0; 6];
    let read = dev.display_connector().and_then(|connector| {
        aux::read(&mut dev.aux(connector)?, 0x200, &mut status)?;
        Ok(connector)
    });
    match read {
        Ok(connector) => {
            println!("  {when}: lit on connector {connector}, sink status {status:02x?}")
        }
        Err(e) => println!("  {when}: no lit display read back: {e}"),
    }
}

fn run_micro(dev: &mut Device<VfioPlatform>) -> Result<(), String> {
    println!("display microcontroller:");
    lit_link(dev, "before");
    for start in ["started", "stopped and started again"] {
        let began = Instant::now();
        dev.stop_micro()
            .map_err(|e| format!("microcontroller stop: {e}"))?;
        dev.start_micro()
            .map_err(|e| format!("microcontroller start: {e}"))?;
        let took = began.elapsed();
        let probe = dev
            .probe_micro()
            .map_err(|e| format!("microcontroller probe: {e}"))?;
        println!(
            "  {start} in {took:?}: firmware version 0x{:08x}, boot status 0x{:08x}, feature caps {:02x?}",
            probe.version, probe.boot_status, probe.caps
        );
        lit_link(dev, "after");
    }
    Ok(())
}

fn run_train(dev: &mut Device<VfioPlatform>) -> Result<(), String> {
    let connectors = dev.props().connectors;
    let plugged: Vec<_> = (0..)
        .zip(connectors.as_slice())
        .filter(|&(i, c)| c.kind == ConnectorKind::DisplayPort && dev.plugged(i).unwrap_or(false))
        .collect();
    if plugged.is_empty() {
        return Err("no plugged displayport connector".into());
    }
    dev.start_micro()
        .map_err(|e| format!("microcontroller start: {e}"))?;
    for (i, c) in plugged {
        let caps = {
            let mut aux = dev
                .aux(i)
                .map_err(|e| format!("aux on connector {i}: {e}"))?;
            Caps::read(&mut aux).map_err(|e| format!("caps on connector {i}: {e}"))?
        };
        let source = Link {
            lane_mbps: c.max_mhz.min(8100),
            lanes: 4,
        };
        println!(
            "link survey on connector {i} (phy {}, sink {} Mbps x {}, source {} Mbps x {}):",
            (b'A' + c.phy) as char,
            caps.lane_mbps,
            caps.lanes,
            source.lane_mbps,
            source.lanes,
        );
        for link in train::links(&caps, source, 0, 24) {
            let trained = dev.train_link(i, &caps, link);
            let mut status = [0u8; 6];
            let status_read = dev
                .aux(i)
                .and_then(|mut aux| aux::read(&mut aux, 0x202, &mut status));
            let holds = dev.link_holds(i, link);
            let up = dev.phy_stands(i);
            let dropped = dev.drop_link(i);
            let down = dev.phy_stands(i);
            let status_str = match status_read {
                Ok(()) => format!("{status:02x?}"),
                Err(e) => format!("aux err: {e}"),
            };
            match trained {
                Ok(drive) => println!(
                    "  {:4} Mbps x {}: trained swing={} emphasis={}  dpcd[202..207]={status_str}  holds={holds:?}  phy={up:?}->{down:?}  drop={dropped:?}",
                    link.lane_mbps, link.lanes, drive.swing, drive.emphasis
                ),
                Err(e) => println!(
                    "  {:4} Mbps x {}: FAILED ({e})  dpcd[202..207]={status_str}  holds={holds:?}  phy={up:?}->{down:?}  drop={dropped:?}",
                    link.lane_mbps, link.lanes
                ),
            }
        }
    }
    dev.stop_micro()
        .map_err(|e| format!("microcontroller stop: {e}"))?;
    Ok(())
}

fn run(args: Args) -> Result<(), String> {
    let platform = VfioPlatform::open(args.group, &args.pci, args.fw_dir, args.verbose)
        .map_err(|e| format!("failed to open VFIO device {}: {e}", args.pci))?;

    let mut card = Box::new(Local::open(platform).map_err(|e| format!("bring_up failed: {e}"))?);

    let props = *card.props();
    println!(
        "card {:04x}:{:04x} (rev 0x{:02x}): {} MiB VRAM ({} MiB free), {} CUs ({} SE x {} SA)",
        props.vendor_id,
        props.device_id,
        props.revision_id,
        props.vram_size_bytes >> 20,
        card.free_vram() >> 20,
        props.gc.num_cu_total,
        props.gc.num_shader_engines,
        props.gc.num_shader_arrays_per_se,
    );
    println!(
        "clocks: GFXCLK {}..{} MHz, UCLK {}..{} MHz, FCLK {}..{} MHz, SOCCLK {}..{} MHz (dpm mask 0x{:016x})",
        props.clocks.gfxclk.min_mhz,
        props.clocks.gfxclk.max_mhz,
        props.clocks.uclk.min_mhz,
        props.clocks.uclk.max_mhz,
        props.clocks.fclk.min_mhz,
        props.clocks.fclk.max_mhz,
        props.clocks.socclk.min_mhz,
        props.clocks.socclk.max_mhz,
        props.clocks.dpm_features_enabled,
    );
    for (i, c) in props.connectors.as_slice().iter().enumerate() {
        let plugged = card
            .device()
            .plugged(i)
            .map_err(|e| format!("hot plug: {e}"))?;
        println!(
            "connector {i}: {:?} on phy {}, hot plug detector {}, aux line {}, up to {} MHz, {}",
            c.kind,
            (b'A' + c.phy) as char,
            c.hpd,
            c.aux,
            c.max_mhz,
            if plugged { "plugged" } else { "empty" },
        );
        if plugged && c.kind == ConnectorKind::DisplayPort {
            report_sink(card.device(), i).map_err(|e| format!("sink on connector {i}: {e}"))?;
        }
    }
    listen(card.device(), args.phases.plugs)?;
    if args.micro {
        run_micro(card.device())?;
    }
    if args.train {
        run_train(card.device())?;
    }
    let lit = props.display;
    if lit.lit {
        let (t, s) = (lit.timing, lit.surface);
        let frame = u64::from(t.h.total) * u64::from(t.v.total);
        let millihertz = u64::from(t.pixel_clock_hz) * 1000 / frame;
        println!(
            "live firmware display preserved on pipe {}: {}x{} at {}.{:03} Hz, from a {}x{} surface (pitch {} bytes) at vram 0x{:x} ({} KiB)",
            lit.pipe,
            t.h.active,
            t.v.active,
            millihertz / 1000,
            millihertz % 1000,
            s.width,
            s.height,
            s.pitch_bytes,
            s.vram_offset,
            s.bytes() >> 10,
        );
    }

    let test_res = if args.decode.is_empty() {
        run_pm4_write_test(&mut card, args.phases)
            .and_then(|_| run_alloc_checks(&mut card))
            .and_then(|_| run_video_check(&mut card))
    } else {
        let streams = args.decode.iter().map(|path| {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
            (name.into_owned(), bytes)
        });
        stel_codec_card::streams(card.as_mut(), streams)
    };
    let shutdown_res = card
        .close()
        .map(|_| ())
        .map_err(|e| format!("shutdown failed: {e}"));
    match (test_res, shutdown_res) {
        (Err(t), Err(s)) => Err(format!("{t}; then {s}")),
        (t, s) => t.and(s),
    }
}

fn run_video_check(card: &mut Local<VfioPlatform>) -> Result<(), String> {
    let e = |what: &'static str| move |e| format!("video {what}: {e}");
    let started = Instant::now();
    for jobs in [1, 2000] {
        let queue = card.create_queue(Engine::Video).map_err(e("queue"))?;
        for _ in 0..jobs {
            let job = card.submit(&queue, &[]).map_err(e("submit"))?;
            if !card.wait(&queue, job, 1_000_000_000).map_err(e("wait"))? {
                return Err(format!(
                    "video job {job} never finished: the fence stands at {}",
                    queue.completed()
                ));
            }
        }
        println!(
            "{jobs} video jobs done, {:?} from the block's start",
            started.elapsed()
        );
        card.destroy_queue(queue).map_err(e("queue's end"))?;
    }
    Ok(())
}

fn submit_ib(
    card: &mut Local<VfioPlatform>,
    queue: &Queue,
    mem: &Memory,
    off: u64,
    words: &[u32],
) -> Result<u64, String> {
    // SAFETY: `off` lies inside the live allocation `mem`.
    let dst = unsafe { mem.cpu.add(off as usize).cast::<u32>() };
    for (i, &w) in words.iter().enumerate() {
        // SAFETY: caller places `words` inside the live allocation `mem`.
        unsafe { ptr::write_volatile(dst.add(i), w) };
    }
    let ib = IndirectBuffer {
        va: mem.va + off,
        dwords: words.len() as u32,
    };
    card.submit(queue, &[ib])
        .map_err(|e| format!("submit failed: {e}"))
}

fn run_pm4_write_test(card: &mut Local<VfioPlatform>, phases: Phases) -> Result<(), String> {
    let mem = card
        .alloc(1, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc failed: {e}"))?;
    let words = mem.cpu.cast::<u32>();
    for i in 0..TEST_PATTERN.len() {
        // SAFETY: `mem` is live and its cpu view spans its blocks.
        unsafe { ptr::write_volatile(words.add(i), 0) };
    }

    let queue = card
        .create_queue(Engine::Graphics)
        .map_err(|e| format!("create_queue failed: {e}"))?;

    let mut pkt_buf = [0u32; 16];
    let mut pm4 = Pm4Builder::new(&mut pkt_buf);
    pm4.write_data(mem.va, &TEST_PATTERN, false)
        .map_err(|e| format!("pm4 build failed: {e}"))?;
    let seq = submit_ib(card, &queue, &mem, 4096, pm4.dwords())?;
    wait(card, &queue, seq)?;

    let mut readback = [0u32; 4];
    for (i, slot) in readback.iter_mut().enumerate() {
        // SAFETY: as above.
        *slot = unsafe { ptr::read_volatile(words.add(i)) };
    }

    let clocks_res = watch_power(card, &queue, &mem, phases);

    card.destroy_queue(queue)
        .map_err(|e| format!("destroy_queue failed: {e}"))?;
    card.free(mem).map_err(|e| format!("free failed: {e}"))?;

    if readback != TEST_PATTERN {
        return Err(format!(
            "PM4 write verification mismatch: got {readback:#x?}, expected {TEST_PATTERN:#x?}"
        ));
    }

    println!(
        "PM4 WRITE_DATA landed in VRAM at VA 0x{:x}: {readback:#x?}",
        mem.va
    );
    clocks_res
}

fn run_alloc_checks(card: &mut Local<VfioPlatform>) -> Result<(), String> {
    let block = BLOCK_SIZE;
    let e = |what: &'static str| move |err: stel_core::error::Error| format!("{what}: {err}");
    let queue = card
        .create_queue(Engine::Graphics)
        .map_err(e("create_queue"))?;

    let a = card
        .alloc(block, Blocks::Any, MemType::Nc)
        .map_err(e("alloc"))?;
    let hole = card
        .alloc(block, Blocks::Any, MemType::Nc)
        .map_err(e("alloc"))?;
    let c = card
        .alloc(block, Blocks::Any, MemType::Nc)
        .map_err(e("alloc"))?;
    card.free(hole).map_err(e("free"))?;
    let d = card
        .alloc(2 * block, Blocks::Any, MemType::Nc)
        .map_err(e("alloc"))?;
    let blocks = [card.block_at(d.va), card.block_at(d.va + block)]
        .map(|b| b.ok().flatten().map_or(u32::MAX, |b| b.0));
    let seam = (block / 4) as usize - 2;
    let words = d.cpu.cast::<u32>();
    for i in 0..4 {
        // SAFETY: `d` is live; its view spans both blocks.
        unsafe { ptr::write_volatile(words.add(seam + i), 0xa0 + i as u32) };
    }
    let mut buf = [0u32; 32];
    let mut pm4 = Pm4Builder::new(&mut buf);
    pm4.dma_data(d.va, d.va + seam as u64 * 4, 16, false, true)
        .map_err(e("pm4"))?;
    let seq = submit_ib(card, &queue, &d, 4096, pm4.dwords())?;
    wait(card, &queue, seq)?;
    // SAFETY: as above.
    let got: Vec<u32> = (0..4)
        .map(|i| unsafe { ptr::read_volatile(words.add(i)) })
        .collect();
    let fragmented_ok = blocks[1] != blocks[0] + 1 && got == [0xa0, 0xa1, 0xa2, 0xa3];
    println!(
        "fragmented: blocks {} and {} behind one view; gpu copy across the seam read back {got:x?}: {}",
        blocks[0],
        blocks[1],
        if fragmented_ok { "ok" } else { "WRONG" }
    );
    for m in [a, c, d] {
        card.free(m).map_err(e("free"))?;
    }

    let bytes = card.free_vram().saturating_sub(256 << 20) / block * block;
    let big = card
        .alloc(bytes, Blocks::Any, MemType::Nc)
        .map_err(e("alloc most of vram"))?;
    let n = bytes / block;
    let probes = [0, n / 2, n - 1].map(|i| i * block + block / 2);
    let mut pm4 = Pm4Builder::new(&mut buf);
    for (k, &off) in probes.iter().enumerate() {
        pm4.dma_data(big.va + off, 0x5e00 + k as u64, 4, true, k == 2)
            .map_err(e("pm4"))?;
    }
    let seq = submit_ib(card, &queue, &big, 0, pm4.dwords())?;
    wait(card, &queue, seq)?;
    // SAFETY: `big` is live; its view spans all its blocks.
    let read: Vec<u32> = probes
        .iter()
        .map(|&off| unsafe { ptr::read_volatile(big.cpu.add(off as usize).cast::<u32>()) })
        .collect();
    let big_ok = read == [0x5e00, 0x5e01, 0x5e02];
    println!(
        "most of vram: {} MiB in one allocation of {n} blocks; gpu fills at its first, middle and last block read back {read:x?}: {}",
        bytes >> 20,
        if big_ok { "ok" } else { "WRONG" }
    );
    card.free(big).map_err(e("free most of vram"))?;
    card.destroy_queue(queue).map_err(e("destroy_queue"))?;
    if fragmented_ok && big_ok {
        Ok(())
    } else {
        Err("allocation checks failed".into())
    }
}

fn wait(card: &mut Local<VfioPlatform>, queue: &Queue, seq: u64) -> Result<(), String> {
    match card.wait(queue, seq, 2_000_000_000) {
        Ok(true) => Ok(()),
        Ok(false) => {
            let dev = card.device();
            dev.log_state(
                format_args!("fence {seq} did not land in 2 s"),
                &dev.state(),
            );
            Err(format!("fence {seq} did not land in 2 s"))
        }
        Err(e) => Err(format!("wait failed: {e}")),
    }
}

const SAMPLE_EVERY: Duration = Duration::from_millis(100);

fn watch_power(
    card: &mut Local<VfioPlatform>,
    queue: &Queue,
    mem: &Memory,
    phases: Phases,
) -> Result<(), String> {
    let start = Instant::now();
    while start.elapsed() < phases.hold {
        sample_metrics(card, "idle")?;
        thread::sleep(SAMPLE_EVERY);
    }
    if phases.busy.is_zero() {
        return Ok(());
    }

    const PACKETS: u64 = 8;
    const IB_OFF: u64 = 0x10000;
    let payload = [0x5a5a_5a5au32; 1024];
    let mut buf = vec![0u32; PACKETS as usize * (payload.len() + 4)];
    let mut pm4 = Pm4Builder::new(&mut buf);
    for i in 0..PACKETS {
        pm4.write_data(mem.va + 4096 * (1 + i), &payload, false)
            .map_err(|e| format!("pm4 build failed: {e}"))?;
    }
    let ib_words = pm4.dwords();
    // SAFETY: `IB_OFF` lies inside the 2 MiB block `mem`.
    let dst = unsafe { mem.cpu.add(IB_OFF as usize).cast::<u32>() };
    for (i, &w) in ib_words.iter().enumerate() {
        // SAFETY: `IB_OFF` + ~32 KiB sits inside the 2 MiB block `mem`.
        unsafe { ptr::write_volatile(dst.add(i), w) };
    }
    let ib = IndirectBuffer {
        va: mem.va + IB_OFF,
        dwords: ib_words.len() as u32,
    };

    let start = Instant::now();
    let mut next_sample = start;
    let mut submissions = 0u64;
    while start.elapsed() < phases.busy {
        let seq = card
            .submit(queue, &[ib])
            .map_err(|e| format!("submit failed: {e}"))?;
        wait(card, queue, seq)?;
        submissions += 1;
        if Instant::now() >= next_sample {
            sample_metrics(card, "busy")?;
            next_sample += SAMPLE_EVERY;
        }
    }
    let bytes = submissions * PACKETS * (payload.len() as u64) * 4;
    println!(
        "busy: {submissions} submissions, {} MiB written by WRITE_DATA in {:.2} s",
        bytes >> 20,
        start.elapsed().as_secs_f64()
    );
    Ok(())
}

fn sample_metrics(card: &mut Local<VfioPlatform>, label: &str) -> Result<(), String> {
    let m = card
        .device()
        .read_metrics()
        .map_err(|e| format!("read_metrics failed: {e}"))?;
    println!(
        "metrics {label}: gfxclk {} (avg {}/{} ds) uclk {} fclk {} socclk {} MHz, \
         vddgfx {} vddsoc {} mV, gfx {}%, {} W, edge {} hotspot {} mem {} C",
        m.gfxclk_mhz,
        m.gfxclk_pre_ds_mhz,
        m.gfxclk_post_ds_mhz,
        m.uclk_mhz,
        m.fclk_mhz,
        m.socclk_mhz,
        m.vdd_gfx_mv,
        m.vdd_soc_mv,
        m.gfx_activity_pct,
        m.socket_power_w,
        m.temp_edge_c,
        m.temp_hotspot_c,
        m.temp_mem_c,
    );
    let hottest = m.temp_hotspot_c.max(m.temp_mem_c);
    if hottest >= HOT_LIMIT_C {
        return Err(format!(
            "stopping: {hottest} C reached the {HOT_LIMIT_C} C guard"
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    match parse_args() {
        Ok(None) => ExitCode::SUCCESS,
        Ok(Some(args)) => match run(args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("argument error: {e}");
            ExitCode::FAILURE
        }
    }
}
