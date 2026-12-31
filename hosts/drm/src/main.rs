//! Exercise the `stel` Linux kernel DRM driver from user space.
//!
//! Subcommands:
//!   `stel-drm open`    - alloc/zero/map/submit/wait/interrupts/ring-wrap/PRIME share,
//!                        sync files pending then signalled
//!   `stel-drm hostile` - unfilled fields, invalid args, RO fence mmap, queue limits,
//!                        waits and sync files for unsubmitted numbers refused,
//!                        a held sync file's end at close, open/close churn
//!   `stel-drm unplug <pci>` - hold open + active wait + pending sync file while
//!                        unbinding the PCI device
//!   `stel-drm fault`   - submit a faulting IB (unmapped VA) and observe behavior
//!   `stel-drm hang`    - work that moves slowly stands, work held in a wait
//!                        ends the card, which recovers
//!   `stel-drm flip [seconds]` - the lit pipe's blanks counted and timed, two painted
//!                        surfaces flipped on it, each flip's event in the blank that
//!                        takes it and each frame's sums its surface's; then each
//!                        painting held for the seconds, for a person to see
//!   `stel-drm formats` - one picture shown from every format the pipe scans, its
//!                        frames summing to one thing and no frame of two pictures,
//!                        what ten bits hold past eight dithered, and white white
//!   `stel-drm cursor`  - a cursor put on the lit pipe through atomic commits, each
//!                        frame from the blank its commit's event tells of summing
//!                        to where the cursor is, and to nothing drawn off the mode
//!   `stel-drm dpms [cycles]` - the lit pipe's monitor slept and woken through
//!                        the connector's DPMS, the pipe keeping time and its
//!                        frames summing as before each time
//!   `stel-drm video`   - video jobs one at a time and back to back from two opens,
//!                        waits and sync files on their points, a queue ended with
//!                        jobs waiting, a process killed with jobs on the ring,
//!                        fresh opens on memory other than the last one's, and a
//!                        job the block hangs on, which ends its queue alone
//!   `stel-drm decode <stream>...` - h.264 streams, and av1 ones in ivf, decoded
//!                        on the card, every picture judged by the cpu's
//!                        (`stel_codec_card`)
//!   `stel-drm ledger`  - hardware waits, lock contention and events

use std::ffi::c_void;
use std::io::Read;
use std::mem::zeroed;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::ptr::{null_mut, read_volatile, write_volatile};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use std::{fs, thread};

use stel_core::error::Error;
use stel_core::gc::v12_0_regs as gc;
use stel_core::iface::{
    Blocks, Engine, IndirectBuffer, Interface, MAX_QUEUES, MemType, Memory, Queue,
};
use stel_core::mem::{BLOCK_SIZE, PAGE_SIZE};
use stel_core::pm4::{DmaCopy, MAX_IBS, Pm4Builder, QueueKind};
use stel_core::pm4_defs::{PACKET3_DISPATCH_DIRECT, PACKET3_SET_SH_REG, PACKET3_SET_SH_REG_START};
use stel_core::props::{FORMATS, Pixels};
use stel_core::wire::{
    ALLOC_FLAGS, Alloc, FlushHdp, Info, Memory as WireMemory, QueueCreate, QueueDestroy, Submit,
    SyncFile, Wait, WireIb,
};
use stel_drm::uapi::{
    CLOCK_MONOTONIC, DRM_CLIENT_CAP_ATOMIC, DRM_CRTC_SEQUENCE_RELATIVE, DRM_EVENT_CRTC_SEQUENCE,
    DRM_EVENT_FLIP_COMPLETE, DRM_EVENT_VBLANK_BYTES, DRM_IOCTL_MODE_ATOMIC,
    DRM_IOCTL_MODE_GETCONNECTOR, DRM_IOCTL_MODE_GETCRTC, DRM_IOCTL_MODE_GETPLANERESOURCES,
    DRM_IOCTL_MODE_GETRESOURCES, DRM_IOCTL_MODE_OBJ_GETPROPERTIES, DRM_IOCTL_MODE_RMFB,
    DRM_IOCTL_MODE_SETCRTC, DRM_MODE_DPMS_OFF, DRM_MODE_DPMS_ON, DRM_MODE_FB_MODIFIERS,
    DRM_MODE_OBJECT_CONNECTOR, DRM_MODE_OBJECT_PLANE, DRM_MODE_PAGE_FLIP_EVENT,
    DRM_MODE_TYPE_PREFERRED, DRM_PLANE_TYPE_CURSOR, DrmCrtcGetSequence, DrmCrtcQueueSequence,
    DrmGemClose, DrmModeAtomic, DrmModeCardRes, DrmModeCrtc, DrmModeCrtcPageFlip, DrmModeFbCmd,
    DrmModeFbCmd2, DrmModeGetConnector, DrmModeGetPlaneRes, DrmModeGetProperty, DrmModeInfo,
    DrmModeObjGetProperties, DrmModeObjSetProperty, DrmSetClientCap, EBUSY, ECANCELED, EINVAL, EIO,
    ENODEV, ENOMEM, ETIMEDOUT, Ioctl, MAP_FAILED, MAP_SHARED, O_NONBLOCK, POLLIN, PROT_READ,
    PROT_WRITE, PollFd, SYNC_IOC_FILE_INFO, SyncFileInfo, Timespec, clock_gettime, close,
    ioctl_call, ioctl_call_retry, ioctl_info_query, ioctl_ledger, ioctl_raw, ioctl_retry, mmap,
    mprotect, munmap, poll, read, zeroed_info,
};
use stel_drm::{DrmCard, Version, find_stel_node, probe_version};

struct Fail(String);

impl<E: std::fmt::Display> From<E> for Fail {
    #[track_caller]
    fn from(why: E) -> Self {
        Self(format!("{why} (line {})", Location::caller().line()))
    }
}

macro_rules! check {
    ($cond:expr, $($why:tt)+) => {
        let holds: bool = $cond;
        if !holds {
            return Err(format!($($why)+).into());
        }
    };
}

fn write_dwords(dst: *mut u8, offset: usize, dwords: &[u32]) {
    for (i, &w) in dwords.iter().enumerate() {
        // SAFETY: caller ensures `offset + i * 4` is within the mapped BO.
        unsafe { write_volatile(dst.add(offset + i * 4).cast::<u32>(), w) };
    }
}

fn read_dwords(src: *const u8, offset: usize, count: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        // SAFETY: caller ensures `offset + i * 4` is within the mapped BO.
        out.push(unsafe { read_volatile(src.add(offset + i * 4).cast::<u32>()) });
    }
    out
}

fn place(card: &mut DrmCard, mem: &Memory, words: &[u32]) -> Result<IndirectBuffer, String> {
    write_dwords(mem.cpu, 0, words);
    card.flush_hdp().map_err(|e| e.to_string())?;
    Ok(IndirectBuffer {
        va: mem.va,
        dwords: words.len() as u32,
    })
}

fn record(
    card: &mut DrmCard,
    mem: &Memory,
    build: impl FnOnce(&mut Pm4Builder) -> Result<(), Error>,
) -> Result<IndirectBuffer, String> {
    let mut words = [0u32; 128];
    let mut p = Pm4Builder::new(&mut words);
    build(&mut p).map_err(|e| e.to_string())?;
    place(card, mem, p.dwords())
}

fn done(card: &DrmCard, q: &Queue, seq: u64) -> Result<(), String> {
    match card.wait_ioctl(q, seq, 2_000_000_000) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!(
            "submission {seq} never finished (interrupt missing?)"
        )),
        Err(e) => Err(format!("waiting for submission {seq}: {e}")),
    }
}

fn run(card: &mut DrmCard, q: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, String> {
    let seq = card.submit(q, ibs).map_err(|e| e.to_string())?;
    done(card, q, seq).map(|()| seq)
}

const GATE_WORD: usize = 4096;

fn submit_gated(card: &mut DrmCard, q: &Queue, gate: &Memory) -> Result<u64, String> {
    write_dwords(gate.cpu, GATE_WORD, &[0]);
    let ib = record(card, gate, |p| {
        p.wait_mem_geq(gate.va + GATE_WORD as u64, 1, !0)
    })?;
    card.submit(q, &[ib])
        .map_err(|e| format!("gated submit: {e}"))
}

fn open_gate(card: &mut DrmCard, gate: &Memory) -> Result<(), String> {
    write_dwords(gate.cpu, GATE_WORD, &[1]);
    card.flush_hdp()
        .map_err(|e| format!("gate open flush: {e}"))
}

fn shared(card: &mut DrmCard, mem: &Memory) -> Result<OwnedFd, Error> {
    // SAFETY: the call hands over a new fd.
    Ok(unsafe { OwnedFd::from_raw_fd(card.share(mem)? as i32) })
}

fn accepted(card: &mut DrmCard, name: OwnedFd) -> Result<Memory, Error> {
    card.accept(name.as_raw_fd() as u64)
}

fn sync_file(card: &mut DrmCard, q: &Queue, seq: u64) -> Result<OwnedFd, String> {
    let fd = card
        .sync_file(q, seq)
        .map_err(|e| format!("sync file for {seq}: {e}"))?;
    // SAFETY: the call handed over a new fd.
    Ok(unsafe { OwnedFd::from_raw_fd(fd as i32) })
}

/// A sync file's state as `SYNC_IOC_FILE_INFO` reads it: 1 signalled, 0
/// pending, or the negative errno it signalled with.
fn file_status(fd: &OwnedFd) -> Result<i32, String> {
    // SAFETY: all zero asks for the summary only.
    let mut info: SyncFileInfo = unsafe { zeroed() };
    // SAFETY: `info` matches `SYNC_IOC_FILE_INFO`.
    unsafe { ioctl_raw(fd.as_raw_fd(), SYNC_IOC_FILE_INFO, &mut info) }
        .map_err(|e| format!("sync file info: errno {e}"))?;
    Ok(info.status)
}

fn file_settle(fd: &OwnedFd, limit: Duration) -> Result<(i32, Duration), String> {
    let t0 = Instant::now();
    let mut p = PollFd {
        fd: fd.as_raw_fd(),
        events: POLLIN,
        revents: 0,
    };
    // SAFETY: one valid `pollfd`.
    if unsafe { poll(&mut p, 1, limit.as_millis() as i32) } < 0 {
        return Err(format!(
            "poll sync file: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok((file_status(fd)?, t0.elapsed()))
}

fn settles(fd: &OwnedFd, want: i32, limit: Duration, what: &str) -> Result<Duration, String> {
    let (st, dt) = file_settle(fd, limit)?;
    check!(
        st == want,
        "{what}: sync file state {st} after {dt:?}, want {want}"
    );
    Ok(dt)
}

fn waiter(card: &DrmCard, q: &Queue, value: u64) -> JoinHandle<(Result<(), i32>, Duration)> {
    let (fd, id) = (card.raw_fd(), q.id);
    let t0 = Instant::now();
    thread::spawn(move || {
        let mut w = Wait::zeroed();
        w.id = id;
        w.value = value;
        w.timeout_ns = 10_000_000_000;
        let r = ioctl_call(fd, &mut w);
        (r, t0.elapsed())
    })
}

/// A new open once the card is back from a mode1 reset, which takes seconds.
fn recovered(node: &Path) -> Result<DrmCard, String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Ok(card) = DrmCard::open_path(node) {
            return Ok(card);
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err("card did not recover after mode1 reset within 10s".into())
}

/// A queue taken off the card says so wherever it is asked: by the sync file
/// and the waiter of its work, and by its fence page. How long the file took.
fn taken_off(
    q: &Queue,
    file: &OwnedFd,
    waiter: JoinHandle<(Result<(), i32>, Duration)>,
    limit: Duration,
) -> Result<Duration, String> {
    let ended = settles(file, -ETIMEDOUT, limit, "work taken off the card")?;
    let (told, after) = waiter.join().map_err(|_| "waiter panicked")?;
    check!(
        told == Err(ETIMEDOUT),
        "its waiter got {told:?} after {after:?}, want ETIMEDOUT"
    );
    check!(q.completed().is_none(), "its fence page is believed");
    Ok(ended)
}

fn ask_reset(node: &Path) -> Result<(), String> {
    let name = node.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let minor = name.trim_start_matches(|c: char| !c.is_ascii_digit());
    let at = format!("/sys/kernel/debug/dri/{minor}/stel_reset");
    std::fs::write(&at, "1").map_err(|e| format!("{at}: {e}"))
}

fn stel_node() -> Result<PathBuf, &'static str> {
    find_stel_node().ok_or("no stel drm node under /dev/dri")
}

fn stage_open() -> Result<(), Fail> {
    let node = stel_node()?;
    println!("open: found stel at {}", node.display());
    let mut card = DrmCard::open_path(&node)?;
    let Version { name, major, minor } = probe_version(card.raw_fd())?;
    println!("open: driver={name} abi={major}.{minor}");

    let p = *card.props();
    println!(
        "open: pci={:#06x}:{:#06x} vram={} MiB cus={} gfx={}.{} clocks={}..{} MHz",
        p.vendor_id,
        p.device_id,
        p.vram_size_bytes / (1024 * 1024),
        p.gc.num_cu_total,
        p.isa.gfx_major,
        p.isa.gfx_minor,
        p.clocks.gfxclk.min_mhz,
        p.clocks.gfxclk.max_mhz,
    );
    for c in p.connectors.as_slice() {
        println!(
            "open: connector {:?} on phy {} with hot plug detector {} and aux line {}, up to {} MHz",
            c.kind,
            (b'A' + c.phy) as char,
            c.hpd,
            c.aux,
            c.max_mhz,
        );
    }
    check!(
        !p.connectors.as_slice().is_empty(),
        "no connector read from the vbios"
    );
    check!(p.vendor_id == 0x1002, "vendor_id != 0x1002");
    check!(p.device_id == 0x7550, "device_id != 0x7550");
    check!(p.gc.num_cu_total > 0, "num_cu_total == 0");

    let free0 = card.free_vram();
    check!(free0 > 1024 * 1024 * 1024, "free_vram suspiciously low");

    let mem1 = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    check!(mem1.bytes == BLOCK_SIZE, "alloc1 size");
    let free1 = card.free_vram();
    check!(
        free1 == free0 - BLOCK_SIZE,
        "free_vram did not drop by 1 block"
    );
    for off in (0..BLOCK_SIZE as usize).step_by(4096) {
        let w = read_dwords(mem1.cpu, off, 4);
        check!(w == [0, 0, 0, 0], "fresh block not zeroed");
    }
    write_dwords(mem1.cpu, 0, &[0x5a5a_5a5a; 16]);
    write_dwords(mem1.cpu, BLOCK_SIZE as usize - 64, &[0xa5a5_a5a5; 16]);
    card.free(mem1)?;
    check!(
        card.free_vram() == free0,
        "free_vram not restored after free1"
    );

    let mem2 = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    let head = read_dwords(mem2.cpu, 0, 16);
    let tail = read_dwords(mem2.cpu, BLOCK_SIZE as usize - 64, 16);
    check!(
        head.iter().all(|&w| w == 0),
        "reallocated block head not zeroed"
    );
    check!(
        tail.iter().all(|&w| w == 0),
        "reallocated block tail not zeroed"
    );
    card.free(mem2)?;
    println!(
        "open: alloc/zero/free ok (free_vram={} MiB)",
        free0 / (1024 * 1024)
    );

    let contig = card.alloc(2 * BLOCK_SIZE, Blocks::Adjacent, MemType::Nc)?;
    check!(contig.bytes == 2 * BLOCK_SIZE, "contig bytes");
    card.free(contig)?;

    let q = card.create_queue(Engine::Graphics)?;
    check!(q.completed() == Some(0), "fresh queue completed != 0");
    card.flush_hdp()?;

    let t0 = Instant::now();
    let seq1 = run(&mut card, &q, &[])?;
    let dt1 = t0.elapsed();
    // An empty submission takes one preamble unit and one fence unit.
    check!(seq1 == 2, "first seq != 2");
    check!(q.completed() >= Some(seq1), "fence mmap did not advance");
    println!("open: empty submit+wait_ioctl seq={seq1} ok in {dt1:?}");

    let buf = card.alloc(2 * BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    // straddles the 2 MiB block seam!
    let dst_off = BLOCK_SIZE as usize - 16;
    let magic = [
        0xdead_beef,
        0xcafe_babe,
        0x1234_5678,
        0x90ab_cdef,
        0x1122_3344,
        0x5566_7788,
    ];
    let ib = record(&mut card, &buf, |p| {
        p.write_data(buf.va + dst_off as u64, &magic, true)
    })?;
    let t0 = Instant::now();
    run(&mut card, &q, &[ib])?;
    let dt2 = t0.elapsed();
    let got = read_dwords(buf.cpu, dst_off, magic.len());
    check!(
        got == magic,
        "WRITE_DATA mismatch: got {got:#x?} want {magic:#x?}"
    );
    println!("open: PM4 WRITE_DATA across 2 MiB seam landed in {dt2:?}");

    let fill = buf.va + BLOCK_SIZE - 4096;
    let copy_off = BLOCK_SIZE as usize + 4096;
    let ib = record(&mut card, &buf, |p| {
        p.dma_data(fill, 0x3344_5566, 8192, true, true)?;
        p.dma_data(buf.va + copy_off as u64, fill, 8192, false, true)
    })?;
    let seq3 = run(&mut card, &q, &[ib])?;
    for at in [copy_off, copy_off + 8192 - 16] {
        check!(
            read_dwords(buf.cpu, at, 4) == [0x3344_5566; 4],
            "DMA copy mismatch at {at:#x}"
        );
    }
    println!("open: CP DMA fill+copy across 2 MiB seam ok");

    let cq = card.create_queue(Engine::Compute)?;
    check!(
        cq.completed() == Some(0),
        "fresh compute queue completed != 0"
    );
    run(&mut card, &cq, &[])?;
    card.destroy_queue(cq)?;
    println!("open: compute queue empty submit+wait_ioctl ok");

    let t0 = Instant::now();
    let mut last_seq = seq3;
    for _ in 0..1400 {
        last_seq = card.submit(&q, &[])?;
    }
    check!(
        card.wait_ioctl(&q, last_seq, 5_000_000_000)?,
        "burst wait timed out"
    );
    println!(
        "open: 1400-submit ring wraparound (seq={last_seq}) ok in {:?}",
        t0.elapsed()
    );

    let mut card_b = DrmCard::open_path(&node)?;
    let shared_a = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    write_dwords(shared_a.cpu, 0, &[0x1111_2222, 0x3333_4444]);
    let name = shared(&mut card, &shared_a)?;
    let shared_b = accepted(&mut card_b, name)?;

    let seen_b = read_dwords(shared_b.cpu, 0, 2);
    check!(
        seen_b == [0x1111_2222, 0x3333_4444],
        "B did not see A's CPU write"
    );

    let qb = card_b.create_queue(Engine::Graphics)?;
    let ib_b = card_b.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    let ib = record(&mut card_b, &ib_b, |p| {
        p.write_data(shared_b.va + 64, &[0xfeed_face, 0xbaad_f00d], true)
    })?;
    run(&mut card_b, &qb, &[ib])?;
    let seen_a = read_dwords(shared_a.cpu, 64, 2);
    check!(
        seen_a == [0xfeed_face, 0xbaad_f00d],
        "A did not see B's GPU write"
    );

    // A accepting its own share gets the handle it holds, so freeing that
    // must leave the handle to the first, which then frees cleanly.
    let name = shared(&mut card, &shared_a)?;
    let own = accepted(&mut card, name)?;
    check!(
        own.handle == shared_a.handle,
        "own share came back as another handle"
    );
    card.free(own)?;

    let again = shared(&mut card, &shared_a)?;
    let was = shared_b.va;
    card_b.free(shared_b)?;
    // Takes the address, had the map been given up.
    let between = card_b.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    let shared_b = accepted(&mut card_b, again)?;
    check!(
        shared_b.va == was,
        "a buffer closed and accepted again moved"
    );

    card.free(shared_a)?;
    let still_b = read_dwords(shared_b.cpu, 64, 2);
    check!(
        still_b == [0xfeed_face, 0xbaad_f00d],
        "B lost data after A freed handle"
    );
    card_b.destroy_queue(qb)?;
    card_b.free(ib_b)?;
    card_b.free(shared_b)?;
    let after = card_b.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    check!(after.va == was, "a buffer that is gone kept its place");
    for mem in [between, after] {
        card_b.free(mem)?;
    }
    drop(card_b);
    println!("open: two opens + PRIME share/accept + cross-open GPU write ok");

    touch_by_the_block(&mut card)?;
    println!("open: memory maps as touched, a block a fault, past a hole too");

    // 8. A sync file for a submission the gpu holds stays pending until the
    // cpu lets it go, then signals clean from the interrupt; one for a
    // number already reached is signalled when made.
    let gate = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?;
    let reached = q.completed().ok_or("the queue hung")?;
    check!(reached > 0, "nothing reached before the gated submit");
    let held = submit_gated(&mut card, &q, &gate)?;
    let done = sync_file(&mut card, &q, reached)?;
    check!(
        file_status(&done)? == 1,
        "sync file for a reached number not signalled"
    );
    let f = sync_file(&mut card, &q, held)?;
    check!(file_status(&f)? == 0, "held sync file not pending");
    thread::sleep(Duration::from_millis(200));
    check!(
        file_status(&f)? == 0,
        "held sync file signalled before its gate opened"
    );
    open_gate(&mut card, &gate)?;
    let dt = settles(&f, 1, Duration::from_secs(2), "released")?;
    println!("open: held sync file pending, then signalled {dt:?} after its gate opened");
    card.free(gate)?;

    card.destroy_queue(q)?;
    card.free(buf)?;
    check!(
        card.free_vram() == free0,
        "vram leaked at end of open stage"
    );
    println!("open: ALL CHECKS PASSED");
    Ok(())
}

fn expect_err<T>(res: Result<(), i32>, want: i32, label: &str, rec: &T) -> Result<(), String> {
    let _ = rec;
    match res {
        Ok(()) => Err(format!("{label}: unexpectedly succeeded")),
        Err(e) if e == want => Ok(()),
        Err(e) => Err(format!("{label}: got errno {e}, want {want}")),
    }
}

fn expect_ioctl_err<T: Ioctl + std::fmt::Debug>(
    fd: RawFd,
    want: i32,
    label: &str,
    fill: impl FnOnce(&mut T),
) -> Result<(), String> {
    let mut r = T::zeroed();
    fill(&mut r);
    expect_err(ioctl_call(fd, &mut r), want, label, &r)
}

fn expect_info_err(
    fd: RawFd,
    want: i32,
    label: &str,
    fill: impl FnOnce(&mut Info),
) -> Result<(), String> {
    let mut r = zeroed_info();
    fill(&mut r);
    expect_err(ioctl_info_query(fd, &mut r), want, label, &r)
}

fn maps(fd: RawFd, bytes: u64, prot: i32, offset: u64) -> Option<*mut c_void> {
    // SAFETY: a new view of whatever the file gives, where the kernel likes.
    let p = unsafe {
        mmap(
            null_mut(),
            bytes as usize,
            prot,
            MAP_SHARED,
            fd,
            offset as i64,
        )
    };
    (p != MAP_FAILED).then_some(p)
}

fn stage_hostile() -> Result<(), Fail> {
    const RW: i32 = PROT_READ | PROT_WRITE;
    let node = stel_node()?;
    let mut card = DrmCard::open_path(&node)?;
    let fd = card.raw_fd();

    // 1. Unfilled padding / output fields MUST be rejected with EINVAL on every ioctl.
    expect_info_err(fd, EINVAL, "info pad", |r| r.pad = 1)?;
    expect_info_err(fd, EINVAL, "info free_vram", |r| r.free_vram = 1)?;
    expect_info_err(fd, EINVAL, "info err", |r| r.err.kind = 1)?;

    expect_ioctl_err::<Alloc>(fd, EINVAL, "alloc pad", |r| {
        r.bytes = BLOCK_SIZE;
        r.pad = 1;
    })?;
    expect_ioctl_err::<Alloc>(fd, EINVAL, "alloc out.va", |r| {
        r.bytes = BLOCK_SIZE;
        r.out.va = 1;
    })?;
    expect_ioctl_err::<Alloc>(fd, EINVAL, "alloc bytes=0", |r| r.bytes = 0)?;
    expect_ioctl_err::<Alloc>(fd, EINVAL, "alloc bad flags", |r| {
        r.bytes = BLOCK_SIZE;
        // The lowest bit no flag names.
        r.flags = 1 << (!ALLOC_FLAGS).trailing_zeros();
    })?;
    expect_ioctl_err::<Alloc>(fd, ENOMEM, "alloc u64::MAX", |r| r.bytes = u64::MAX)?;
    expect_ioctl_err::<Alloc>(fd, ENOMEM, "alloc 64 GiB", |r| {
        r.bytes = 64 * 1024 * 1024 * 1024;
    })?;

    expect_ioctl_err::<WireMemory>(fd, EINVAL, "memory va", |r| {
        r.at.handle = 1;
        r.at.va = 1;
    })?;
    expect_ioctl_err::<WireMemory>(fd, EINVAL, "memory bogus handle", |r| r.at.handle = 99999)?;

    expect_ioctl_err::<QueueCreate>(fd, EINVAL, "qcreate id", |r| r.id = 1)?;
    expect_ioctl_err::<QueueCreate>(fd, EINVAL, "qcreate off", |r| r.fence_offset = 1)?;
    expect_ioctl_err::<QueueCreate>(fd, EINVAL, "qcreate engine", |r| r.engine = 3)?;

    expect_ioctl_err::<QueueDestroy>(fd, EINVAL, "qdestroy pad", |r| r.pad = 1)?;
    expect_ioctl_err::<QueueDestroy>(fd, EINVAL, "qdestroy bogus", |r| r.id = 99)?;

    expect_ioctl_err::<Submit>(fd, EINVAL, "submit seq", |r| r.seq = 1)?;
    expect_ioctl_err::<Submit>(fd, EINVAL, "submit count>MAX_IBS", |r| {
        r.count = MAX_IBS as u32 + 1;
    })?;
    expect_ioctl_err::<Submit>(fd, EINVAL, "submit null ibs", |r| {
        r.count = 1;
        r.ibs = 0;
    })?;
    let mut bad_ib = WireIb {
        va: 0,
        dwords: 4,
        pad: 1,
    };
    expect_ioctl_err::<Submit>(fd, EINVAL, "submit ib.pad", |r| {
        r.count = 1;
        r.ibs = (&raw mut bad_ib) as u64;
    })?;

    expect_ioctl_err::<Wait>(fd, EINVAL, "wait reached", |r| r.reached = 1)?;
    expect_ioctl_err::<Wait>(fd, EINVAL, "wait bogus id", |r| r.id = 99)?;

    expect_ioctl_err::<FlushHdp>(fd, EINVAL, "flush err", |r| r.err.what[0] = b'x')?;
    println!("hostile: unfilled/invalid ioctl rejection ok");

    {
        let mut qc = QueueCreate::zeroed();
        ioctl_call(fd, &mut qc)?;
        let off = qc.fence_offset;
        check!(
            maps(fd, PAGE_SIZE, RW, off).is_none(),
            "writable mmap of fence page unexpectedly succeeded"
        );
        check!(
            maps(fd, 2 * PAGE_SIZE, PROT_READ, off).is_none(),
            "2-page mmap of fence page unexpectedly succeeded"
        );
        // RO mmap succeeds, mprotect RW MUST fail (VM_MAYWRITE cleared).
        let p = maps(fd, PAGE_SIZE, PROT_READ, off).ok_or("RO mmap of fence page failed")?;
        // SAFETY: `p` is the live one-page mapping made above.
        let mp = unsafe { mprotect(p, PAGE_SIZE as usize, RW) };
        check!(mp != 0, "mprotect RW on fence page unexpectedly succeeded");
        // SAFETY: as above, and not used after.
        unsafe { munmap(p, PAGE_SIZE as usize) };

        let mut qd = QueueDestroy::zeroed();
        qd.id = qc.id;
        ioctl_call(fd, &mut qd)?;
        expect_ioctl_err::<QueueDestroy>(fd, EINVAL, "double qdestroy", |r| r.id = qc.id)?;

        check!(
            maps(fd, PAGE_SIZE, PROT_READ, off).is_none(),
            "mmap of revoked fence page unexpectedly succeeded"
        );

        let mut al = Alloc::zeroed();
        al.bytes = BLOCK_SIZE;
        ioctl_call(fd, &mut al)?;
        check!(
            maps(fd, PAGE_SIZE, RW, al.out.map_offset).is_none(),
            "partial-size mmap of BO unexpectedly succeeded"
        );

        let mem = stel_core::iface::Memory {
            va: al.out.va,
            bytes: al.out.bytes,
            cpu: null_mut(),
            handle: al.out.handle as u64,
            kind: stel_core::iface::MemoryKind::Vram,
        };
        let dmabuf_fd = card.share(&mem)?;
        check!(
            maps(dmabuf_fd as i32, BLOCK_SIZE, RW, 0).is_none(),
            "mmap on exported dma-buf fd unexpectedly succeeded"
        );
        // SAFETY: `dmabuf_fd` is owned here and not used after.
        unsafe { close(dmabuf_fd as i32) };
        let mut gc = DrmGemClose {
            handle: al.out.handle,
            pad: 0,
        };
        ioctl_call(fd, &mut gc)?;
    }
    println!("hostile: mmap hardening (fence RO/mprotect/revoke, BO size, dma-buf) ok");

    {
        let mut qs = Vec::new();
        for i in 0..MAX_QUEUES {
            let q = card.create_queue(Engine::Graphics);
            qs.push(q.map_err(|e| format!("queue {i}: {e}"))?);
        }
        expect_ioctl_err::<QueueCreate>(fd, EBUSY, "9th queue", |_| {})?;
        for q in qs {
            card.destroy_queue(q)?;
        }
        let q = card.create_queue(Engine::Graphics)?;
        let seq = run(&mut card, &q, &[])?;
        check!(card.wait_ioctl(&q, seq, 0)?, "wait0 hit");
        // A number not yet submitted is refused, as for a sync file: no
        // submission would ever reach it.
        for ahead in [seq + 1, u64::MAX] {
            expect_ioctl_err::<Wait>(fd, EINVAL, "wait for a number not submitted", |w| {
                w.id = q.id;
                w.value = ahead;
            })?;
        }
        check!(card.wait_ioctl(&q, seq, u64::MAX)?, "waitMAX hit");
        card.destroy_queue(q)?;
    }
    println!("hostile: queue slot limit/reuse, wait edges and unsubmitted waits refused ok");

    // 5. Sync files. A number not yet submitted is refused, since nothing
    // would reach it and a sync file must signal; so are a bogus queue and a
    // filled output.
    {
        expect_ioctl_err::<SyncFile>(fd, EINVAL, "sync file fd", |r| r.fd = 1)?;
        expect_ioctl_err::<SyncFile>(fd, EINVAL, "sync file bogus id", |r| r.id = 99)?;
        let q = card.create_queue(Engine::Graphics)?;
        let seq = card.submit(&q, &[])?;
        for ahead in [seq + 1, u64::MAX] {
            expect_ioctl_err::<SyncFile>(
                fd,
                EINVAL,
                "sync file for a number not submitted",
                |r| {
                    r.id = q.id;
                    r.seq = ahead;
                },
            )?;
        }
        card.destroy_queue(q)?;
    }
    println!("hostile: sync files refuse unsubmitted numbers, bogus queues and filled outputs");

    crowd_out(&node)?;
    println!("hostile: objects an open closed cannot crowd it out of its space");

    for i in 0..100 {
        churn(&node).map_err(|Fail(e)| format!("cycle {i}: {e}"))?;
    }
    println!("hostile: 100 open/submit/implicit-close cycles ok");

    // 7. An open closing while the gpu holds its queue: its pending sync
    // file ends with an error at once, and the card goes on for another open.
    for engine in [Engine::Graphics, Engine::Compute] {
        let beside = card.create_queue(Engine::Graphics)?;
        let mut c = DrmCard::open_path(&node)?;
        let gate = c.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?;
        let q = c.create_queue(engine)?;
        let held = submit_gated(&mut c, &q, &gate)?;
        let g = sync_file(&mut c, &q, held)?;
        check!(file_status(&g)? == 0, "held sync file not pending");
        // The view alone goes, so closing the file ends the queue first and
        // the block, still mapped for the gpu, after it.
        // SAFETY: `gate.cpu` is the live `gate.bytes` mapping and is not touched after.
        unsafe { munmap(gate.cpu.cast(), gate.bytes as usize) };
        drop(c);
        let dc = settles(&g, -ETIMEDOUT, Duration::from_secs(1), "open closed")?;
        println!("hostile: held {engine:?} work ended in {dc:?} as its open closed");
        run(&mut card, &beside, &[])?;
        card.destroy_queue(beside)?;
    }

    println!("hostile: ALL CHECKS PASSED");
    Ok(())
}

fn churn(node: &Path) -> Result<(), Fail> {
    let mut c = DrmCard::open_path(node)?;
    c.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    let q = c.create_queue(Engine::Graphics)?;
    let s = c.submit(&q, &[])?;
    check!(c.wait(&q, s, 2_000_000_000)?, "churn wait");
    // Left for the closing open to clean up.
    Ok(())
}

fn stage_unplug(pci: &str) -> Result<(), Fail> {
    let node = stel_node()?;
    let mut card = DrmCard::open_path(&node)?;
    let bo = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    let q = card.create_queue(Engine::Graphics)?;
    run(&mut card, &q, &[])?;

    let gate = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?;
    let held = submit_gated(&mut card, &q, &gate)?;
    let f = sync_file(&mut card, &q, held)?;
    check!(file_status(&f)? == 0, "held sync file not pending");

    let fd = card.raw_fd();
    let waiter = waiter(&card, &q, held);

    thread::sleep(Duration::from_millis(100));
    let unbind_path = Path::new("/sys/bus/pci/drivers/stel/unbind");
    std::fs::write(unbind_path, pci)?;

    let (res, dt) = waiter.join().map_err(|_| "waiter panicked")?;
    println!("unplug: waiter returned {res:?} in {dt:?}");
    check!(
        res == Err(ENODEV),
        "unplug waiter got {res:?}, want Err(ENODEV={ENODEV})"
    );
    check!(
        dt < Duration::from_secs(2),
        "unplug waiter took too long: {dt:?}"
    );
    let df = settles(&f, -ENODEV, Duration::from_secs(2), "unplugged")?;
    println!("unplug: held sync file ended ENODEV in {df:?}");

    let mut f = FlushHdp::zeroed();
    let r = ioctl_call(fd, &mut f);
    check!(r == Err(ENODEV), "post-unplug ioctl got {r:?}, want ENODEV");

    println!(
        "unplug: freeing after the unplug returned ({:?}, {:?}, {:?})",
        card.free(bo),
        card.free(gate),
        card.destroy_queue(q)
    );
    drop(card);

    let bind_path = Path::new("/sys/bus/pci/drivers/stel/bind");
    std::fs::write(bind_path, pci)?;
    let mut card2 = DrmCard::open()?;
    let q2 = card2.create_queue(Engine::Graphics)?;
    run(&mut card2, &q2, &[])?;
    card2.destroy_queue(q2)?;
    println!("unplug: ALL CHECKS PASSED (unbind woke waiter in {dt:?}, rebind works)");
    Ok(())
}

/// A client that touches what it does not hold loses its queues at once, and
/// no other client is told: work held beside it goes on, and so does the card.
fn stage_fault() -> Result<(), Fail> {
    for engine in [Engine::Graphics, Engine::Compute] {
        println!("fault: on {engine:?}");
        fault_on(engine)?;
    }
    println!("fault: ONLY THE CLIENT THAT FAULTED WAS ENDED");
    Ok(())
}

fn fault_on(engine: Engine) -> Result<(), Fail> {
    let node = stel_node()?;
    let mut a = DrmCard::open_path(&node)?;
    let mut b = DrmCard::open_path(&node)?;
    let qa = a.create_queue(engine)?;
    let qb = b.create_queue(Engine::Graphics)?;
    let gate_a = a.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?;
    let gate_b = b.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?;

    submit_gated(&mut a, &qa, &gate_a)?;
    let nowhere = IndirectBuffer {
        va: 0x7000_0000,
        dwords: 4,
    };
    let sa = a.submit(&qa, &[nowhere])?;
    let fa = sync_file(&mut a, &qa, sa)?;
    let held = submit_gated(&mut b, &qb, &gate_b)?;
    let fb = sync_file(&mut b, &qb, held)?;
    let waits = waiter(&a, &qa, sa);
    // The wait is to begin before the fault: the queue is gone after it.
    thread::sleep(Duration::from_millis(100));
    open_gate(&mut a, &gate_a)?;
    let ended = taken_off(&qa, &fa, waits, Duration::from_secs(1))?;
    println!("fault: A's queue was taken off in {ended:?}");

    check!(file_status(&fb)? == 0, "B's held work ended with A's fault");
    open_gate(&mut b, &gate_b)?;
    settles(&fb, 1, Duration::from_secs(1), "B's held work")?;
    run(&mut b, &qb, &[])?;
    println!("fault: B's work beside it finished, and more after it");

    let again = a.create_queue(engine)?;
    run(&mut a, &again, &[])?;
    a.destroy_queue(again)?;
    Ok(b.destroy_queue(qb)?)
}

/// The card reset under two clients with work held: both are told, neither is
/// let back in, and one that opens the card anew has it whole.
fn stage_reset() -> Result<(), Fail> {
    let node = stel_node()?;
    let mut a = DrmCard::open_path(&node)?;
    let mut b = DrmCard::open_path(&node)?;
    let bo_a = a.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    write_dwords(bo_a.cpu, 0, &[0x1234_5678]);
    // Create B's queue first so it claims slot 0, which post-recovery open C
    // reuses below.
    let qb = b.create_queue(Engine::Graphics)?;
    let qa = a.create_queue(Engine::Graphics)?;

    run(&mut b, &qb, &[])?;
    println!("reset: B baseline ok");

    let gate_a = a.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?;
    let gate_b = b.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?;
    let sa = submit_gated(&mut a, &qa, &gate_a)?;
    let held_b = submit_gated(&mut b, &qb, &gate_b)?;
    let fa = sync_file(&mut a, &qa, sa)?;
    let fb = sync_file(&mut b, &qb, held_b)?;
    check!(
        file_status(&fa)? == 0 && file_status(&fb)? == 0,
        "held sync files not pending before the reset"
    );
    let t0 = Instant::now();
    ask_reset(&node)?;
    let ra = a.wait_ioctl(&qa, sa, 5_000_000_000);
    let dt_a = t0.elapsed();
    println!("reset: A wait returned {ra:?} in {dt_a:?}");
    check!(
        matches!(ra, Err(e) if e.kind == stel_core::error::ErrorKind::Lost),
        "A wait did not fail with Lost: {ra:?}"
    );
    check!(
        dt_a < Duration::from_secs(1),
        "A wait did not wake at once: {dt_a:?}"
    );
    let da = settles(&fa, -EIO, Duration::from_secs(1), "A's held work")?;
    let db = settles(&fb, -EIO, Duration::from_secs(1), "other open's held work")?;
    println!("reset: sync files ended EIO, A's in {da:?}, B's in {db:?}");

    let sb1 = b.submit(&qb, &[]);
    println!("reset: B post-reset submit returned {sb1:?}");
    check!(
        matches!(sb1, Err(e) if e.kind == stel_core::error::ErrorKind::Lost),
        "B post-reset submit did not fail with Lost: {sb1:?}"
    );

    println!(
        "reset: freeing A after the reset returned ({:?}, {:?}, {:?})",
        a.free(bo_a),
        a.free(gate_a),
        a.destroy_queue(qa),
    );
    drop(a);
    println!("reset: pre-reset open A closed cleanly; holding B across recovery");

    let mut c = recovered(&node)?;
    let bo_c = c.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    check!(
        read_dwords(bo_c.cpu, 0, 4) == [0; 4],
        "post-reset block not zeroed"
    );
    let qc = c.create_queue(Engine::Graphics)?;
    let magic = [0xdead_beef, 0xcafe_babe, 0xfeed_face, 0x1337_c0de];
    let ib = record(&mut c, &bo_c, |p| p.write_data(bo_c.va + 256, &magic, true))?;
    let t1 = Instant::now();
    run(&mut c, &qc, &[ib])?;
    let got = read_dwords(bo_c.cpu, 256, magic.len());
    check!(got == magic, "C readback mismatch: {got:#x?}");
    println!(
        "reset: post-recovery open C PM4 WRITE_DATA landed in {:?}",
        t1.elapsed()
    );

    // Even after recovery and slot reuse by C, pre-reset open B must still
    // be refused on submit and HDP flush.
    let sb2 = b.submit(&qb, &[]);
    check!(
        matches!(sb2, Err(e) if e.kind == stel_core::error::ErrorKind::Lost),
        "B post-recovery submit did not fail with Lost: {sb2:?}"
    );
    let fb2 = b.flush_hdp();
    check!(
        matches!(fb2, Err(e) if e.kind == stel_core::error::ErrorKind::Lost),
        "B post-recovery flush_hdp did not fail with Lost: {fb2:?}"
    );
    let late = b.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    write_dwords(late.cpu, 0, &magic);
    check!(
        read_dwords(late.cpu, 0, magic.len()) == magic,
        "B's memory of its own does not hold what it wrote"
    );
    b.free(late)?;
    println!(
        "reset: pre-reset open B still refused after recovery (submit={sb2:?}, flush={fb2:?}); freeing ({:?}, {:?})",
        b.free(gate_b),
        b.destroy_queue(qb),
    );
    drop(b);

    c.destroy_queue(qc)?;
    c.free(bo_c)?;
    drop(c);

    // Straight after bring-up, run a fresh Vulkan cooperative-matrix int8 pass
    // (4096 x 1024 * 1024 x 64 -> 262,144 int32 sums) and check every sum.
    let dt_pass = pass::run(
        pass::Shape {
            m: 4096,
            k: 1024,
            n: 64,
        },
        Engine::Graphics,
    )?;
    println!(
        "reset: post-recovery v_wmma pass (4096x1024x64, 262144 sums) checked clean in {dt_pass:?}"
    );
    println!("reset: AUTOMATIC MODE1 RECOVERY PASSED");
    Ok(())
}

/// Work that moves, however slowly, is never judged hung: two gated
/// submissions, each opened after 1.5 s, keep a queue busy for 3 s. Work
/// held in a wait no one opens is, two to three seconds on, and so is a
/// program that never ends.
fn stage_hang() -> Result<(), Fail> {
    let node = stel_node()?;
    let mut a = DrmCard::open_path(&node)?;
    let gate = a.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?;
    let q = a.create_queue(Engine::Graphics)?;

    let t0 = Instant::now();
    for _ in 0..2 {
        let last = submit_gated(&mut a, &q, &gate)?;
        thread::sleep(Duration::from_millis(1500));
        open_gate(&mut a, &gate)?;
        done(&a, &q, last)?;
    }
    println!("hang: work that moved for {:?} stood", t0.elapsed());

    for engine in [Engine::Graphics, Engine::Compute] {
        for beside in [Engine::Graphics, Engine::Compute] {
            hang_beside(&node, engine, "a wait", submit_gated, beside)?;
            hang_beside(&node, engine, "a program", submit_endless, beside)?;
        }
    }
    outlive_a_hung_queue()?;
    println!("hang: THE CARD WENT ON PAST EVERY HUNG QUEUE");
    Ok(())
}

fn outlive_a_hung_queue() -> Result<(), Fail> {
    let mut a = DrmCard::open_path(&stel_node()?)?;
    let mem = a.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?;
    let hung = a.create_queue(Engine::Compute)?;
    let held = submit_endless(&mut a, &hung, &mem)?;
    check!(
        !matches!(a.wait(&hung, held, u64::MAX), Ok(true)),
        "endless work ended"
    );
    let next = a.create_queue(Engine::Compute)?;
    run(&mut a, &next, &[])?;
    a.destroy_queue(hung).unwrap_or(());
    run(&mut a, &next, &[])?;
    a.destroy_queue(next)?;
    println!("hang: a queue outlived the hung one before it");
    Ok(())
}

/// Beside it are more queues than the card has places for. One client goes,
/// one frees memory, and none but the hung one is ended.
fn hang_beside(
    node: &Path,
    engine: Engine,
    at: &str,
    hang: impl Fn(&mut DrmCard, &Queue, &Memory) -> Result<u64, String>,
    beside: Engine,
) -> Result<(), Fail> {
    const LIMIT: Duration = Duration::from_millis(3500);
    let mut a = DrmCard::open_path(node)?;
    let mem = a.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?;
    let q = a.create_queue(engine)?;
    let mut others = Vec::new();
    for _ in 0..12 {
        let mut b = DrmCard::open_path(node)?;
        let q = b.create_queue(beside)?;
        run(&mut b, &q, &[])?;
        others.push((b, q));
    }

    let t0 = Instant::now();
    let held = hang(&mut a, &q, &mem)?;
    let file = sync_file(&mut a, &q, held)?;
    let waiter = waiter(&a, &q, held);
    let work = |n: usize, (mut b, q): (DrmCard, Queue)| -> Result<(), Fail> {
        for _ in 0..50 {
            let seq = b.submit(&q, &[])?;
            if n == 0 {
                return Ok(());
            }
            if n == 1 {
                let mem = b.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
                b.free(mem)?;
            }
            let finished = b.wait_ioctl(&q, seq, LIMIT.as_nanos() as u64)?;
            check!(finished, "client {n} beside it waits for {seq} still");
        }
        Ok(())
    };
    let went_on = thread::scope(|s| {
        let all: Vec<_> = (others.into_iter().enumerate())
            .map(|(n, other)| s.spawn(move || work(n, other)))
            .collect();
        (all.into_iter()).try_for_each(|one| one.join().map_err(|_| "a client panicked")?)
    });
    let beside_done = t0.elapsed();
    taken_off(&q, &file, waiter, LIMIT)?;
    let off = t0.elapsed();
    went_on?;
    println!(
        "hang: {engine:?} at {at}, off in {off:?}; {beside:?} beside it done in {beside_done:?}"
    );
    check!(
        off >= Duration::from_secs(2) && off < LIMIT && beside_done < LIMIT,
        "want a hung queue off in 2 to 3.5 s, and the rest done by then"
    );
    let again = a.create_queue(engine)?;
    run(&mut a, &again, &[])?;
    a.destroy_queue(again)?;
    Ok(a.free(mem)?)
}

fn submit_endless(card: &mut DrmCard, q: &Queue, mem: &Memory) -> Result<u64, String> {
    // s_branch to itself
    dispatch(card, q, mem, &[0xbfa0_ffff], [0; 3])
}

fn dispatch(
    card: &mut DrmCard,
    q: &Queue,
    mem: &Memory,
    code: &[u32],
    user: [u32; 3],
) -> Result<u64, String> {
    write_dwords(mem.cpu, GATE_WORD, code);
    let at = (mem.va + GATE_WORD as u64) >> 8;
    let ips = card.props().ips;
    let sgprs = (user.len() as u32) << 1;
    let ib = record(card, mem, |p| {
        for (reg, words) in [
            (gc::COMPUTE_PGM_LO, &[at as u32, (at >> 32) as u32][..]),
            (gc::COMPUTE_PGM_RSRC1, &[0, sgprs]),
            (gc::COMPUTE_PGM_RSRC3, &[0]),
            (gc::COMPUTE_NUM_THREAD_X, &[64, 1, 1]),
            (gc::COMPUTE_TMPRING_SIZE, &[0]),
            (gc::COMPUTE_USER_DATA_0, &user),
        ] {
            let at = ips.reg_at(reg)?.dword() - PACKET3_SET_SH_REG_START;
            let header = Pm4Builder::type3_header(PACKET3_SET_SH_REG, 1 + words.len());
            p.put(&[header, at])?;
            p.put(words)?;
        }
        p.put(&[
            Pm4Builder::type3_compute_header(PACKET3_DISPATCH_DIRECT, 4),
            1,
            1,
            1,
            gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.mask()
                | gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask(),
        ])
    })?;
    card.submit(q, &[ib]).map_err(|e| format!("dispatch: {e}"))
}

/// Memory given back while a program goes on writing it is its next owner's
/// alone.
fn stage_freed() -> Result<(), Fail> {
    // Store sgpr 2 at the address in sgprs 0 and 1, four bytes on for each
    // lane, and every 256 bytes from there round a block, for ever.
    const WRITER: [u32; 12] = [
        0xbe83_0080,
        0x3000_0082,
        0x7e02_0202,
        0x4a04_0003,
        0xee06_8000,
        0x0080_0000,
        0x0000_0002,
        0x8003_ff03,
        0x0000_0100,
        0x8b03_ff03,
        0x001f_ffff,
        0xbfa0_fff7,
    ];
    const ROUNDS: u32 = 64;
    let node = stel_node()?;
    let mut b = DrmCard::open_path(&node)?;
    let qb = b.create_queue(Engine::Graphics)?;
    // With no other block free, the one given back is the next one had.
    let spare = b.free_vram() / BLOCK_SIZE - 16;
    let spare = b.alloc(spare * BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    let ours: Vec<u32> = (0..BLOCK_SIZE as u32 / 4).collect();
    for round in 0..ROUNDS {
        let engine = [Engine::Graphics, Engine::Compute][round as usize % 2];
        let mem_type = [MemType::Nc, MemType::Uc][round as usize / 2 % 2];
        let mut a = DrmCard::open_path(&node)?;
        let q = a.create_queue(engine)?;
        let mut all = vec![a.alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)?];
        while let Ok(one) = a.alloc(BLOCK_SIZE, Blocks::Any, mem_type) {
            all.push(one);
        }
        let given = all.pop().ok_or("no memory to give")?;
        let code = all.first().ok_or("no memory left to give")?;
        let to = [given.va as u32, (given.va >> 32) as u32, !round];
        dispatch(&mut a, &q, code, &WRITER, to)?;
        thread::sleep(Duration::from_millis(2));
        a.free(given)?;

        let taken = b.alloc(BLOCK_SIZE, Blocks::Any, mem_type)?;
        write_dwords(taken.cpu, 0, &ours);
        for _ in 0..4 {
            run(&mut b, &qb, &[])?;
            thread::sleep(Duration::from_millis(2));
            let torn = (ours.iter().enumerate().step_by(61))
                .filter(|&(i, &word)| read_dwords(taken.cpu, i * 4, 1) != [word])
                .count();
            check!(
                torn == 0,
                "round {round}, {engine:?} on {mem_type:?} memory: {torn} words its owner did not write"
            );
        }
        b.free(taken)?;
        for mem in all {
            a.free(mem)?;
        }
    }
    b.free(spare)?;
    println!("freed: {ROUNDS} BLOCKS GIVEN BACK UNDER A WRITER WERE THEIR NEXT OWNER'S");
    Ok(())
}

fn stage_video() -> Result<(), Fail> {
    let node = stel_node()?;
    let mut a = DrmCard::open_path(&node)?;
    let free0 = a.free_vram();
    let qa = a.create_queue(Engine::Video)?;

    let t0 = Instant::now();
    for _ in 0..2000 {
        run(&mut a, &qa, &[])?;
    }
    println!("video: 2000 jobs, each waited for, in {:?}", t0.elapsed());

    let mut b = DrmCard::open_path(&node)?;
    let qb = b.create_queue(Engine::Video)?;
    let t1 = Instant::now();
    let (mut sa, mut sb) = (0, 0);
    for _ in 0..1000 {
        sa = a.submit(&qa, &[])?;
        sb = b.submit(&qb, &[])?;
    }
    let waited = a.wait_ioctl(&qa, sa, 2_000_000_000)? && b.wait_ioctl(&qb, sb, 2_000_000_000)?;
    check!(waited, "back to back jobs never finished");
    check!(
        (qa.completed(), qb.completed()) == (Some(sa), Some(sb)),
        "a fence word past its last job"
    );
    println!(
        "video: 1000 jobs from each of two opens, back to back, in {:?}",
        t1.elapsed()
    );

    let reached = sync_file(&mut a, &qa, sa)?;
    check!(
        file_status(&reached)? == 1,
        "a sync file for a video point reached is not signalled"
    );
    let mut last = sa;
    for _ in 0..50 {
        last = a.submit(&qa, &[])?;
    }
    let f = sync_file(&mut a, &qa, last)?;
    let pending = file_status(&f)?;
    let dt = settles(&f, 1, Duration::from_secs(2), "video point")?;
    check!(
        a.sync_file(&qa, last + 1).is_err() && a.wait_ioctl(&qa, last + 1, 0).is_err(),
        "a video number not yet submitted is waited for"
    );
    println!("video: a sync file 50 jobs ahead, made {pending}, signalled in {dt:?}");

    for _ in 0..2 {
        sb = b.submit(&qb, &[])?;
    }
    for _ in 0..2 {
        last = a.submit(&qa, &[])?;
    }
    let f = sync_file(&mut a, &qa, last)?;
    a.destroy_queue(qa)?;
    let (st, _) = file_settle(&f, Duration::from_secs(2))?;
    check!(
        st == 1 || st == -ECANCELED,
        "a point of a queue ended with jobs waiting ended {st}"
    );
    done(&b, &qb, sb)?;
    println!("video: a queue ended with jobs waiting, its last point {st}; the other's ran on");

    let exe = std::env::current_exe()?;
    let mut spin = Command::new(exe).arg("video-spin").spawn()?;
    thread::sleep(Duration::from_millis(500));
    spin.kill()?;
    let status = spin.wait()?;
    for _ in 0..100 {
        sb = b.submit(&qb, &[])?;
    }
    done(&b, &qb, sb)?;
    let mut c = DrmCard::open_path(&node)?;
    let qc = c.create_queue(Engine::Video)?;
    run(&mut c, &qc, &[])?;
    println!("video: a process killed ({status}) with jobs on the ring; the next open's ran");
    video_writes_own(&node)?;

    video_fresh_opens(&node)?;

    c.destroy_queue(qc)?;
    b.destroy_queue(qb)?;
    // The video block keeps a block of its own until it has stood idle
    // and is powered down.
    let idle = Instant::now();
    while a.free_vram() != free0 && idle.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(100));
    }
    check!(a.free_vram() == free0, "vram leaked by video queues");
    drop(a);
    drop(b);
    drop(c);

    let mut beside = Writer::open(&node)?;
    let mut d = DrmCard::open_path(&node)?;
    let qd = d.create_queue(Engine::Video)?;
    let unmapped = IndirectBuffer {
        va: 1 << 40,
        dwords: 64,
    };
    let t2 = Instant::now();
    let sd = d.submit(&qd, &[unmapped])?;
    let va = beside.buf.va;
    let behind = beside.queue(0, va, 0x5eed)?;
    let ended = d.wait_ioctl(&qd, sd, 5_000_000_000);
    println!(
        "video: a job reading memory never mapped: {ended:?} after {:?}",
        t2.elapsed()
    );
    check!(ended.is_err(), "a hung job's wait did not end in an error");
    check!(
        d.submit(&qd, &[]).is_err(),
        "a queue the block hung on took another job"
    );
    beside.wait(behind)?;
    check!(
        read_dwords(beside.buf.cpu, 0, 1) == [0x5eed],
        "the job behind a hung one wrote nothing"
    );
    println!(
        "video: the job behind it ran {:?} after the hang began",
        t2.elapsed()
    );
    let again = beside.queue(1, va, 0xfeed)?;
    beside.wait(again)?;
    check!(
        read_dwords(beside.buf.cpu, 0, 1) == [0xfeed],
        "a job after a hang wrote nothing"
    );
    drop(d);
    beside.close()?;
    let idle = Instant::now();
    let mut e = DrmCard::open_path(&node)?;
    while e.free_vram() != free0 && idle.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(100));
    }
    check!(e.free_vram() == free0, "vram leaked by a hung video queue");
    let qe = e.create_queue(Engine::Video)?;
    run(&mut e, &qe, &[])?;
    e.destroy_queue(qe)?;
    println!("video: ALL CHECKS PASSED");
    Ok(())
}

struct Writer {
    card: DrmCard,
    queue: Queue,
    buf: Memory,
    ib: Memory,
}

impl Writer {
    fn open(node: &Path) -> Result<Self, Fail> {
        let mut card = DrmCard::open_path(node)?;
        let buf = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
        let ib = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
        let queue = card.create_queue(Engine::Video)?;
        Ok(Self {
            card,
            queue,
            buf,
            ib,
        })
    }

    fn queue(&mut self, slot: usize, va: u64, value: u32) -> Result<u64, Fail> {
        let words = stel_core::vcn::messages::write_memory(va, value);
        let at = slot * 64;
        write_dwords(self.ib.cpu, at, &words);
        let ib = IndirectBuffer {
            va: self.ib.va + at as u64,
            dwords: words.len() as u32,
        };
        Ok(self.card.submit(&self.queue, &[ib])?)
    }

    fn close(mut self) -> Result<(), Fail> {
        self.card.free(self.buf)?;
        self.card.free(self.ib)?;
        Ok(self.card.destroy_queue(self.queue)?)
    }

    fn wait(&mut self, seq: u64) -> Result<(), Fail> {
        let done = self.card.wait_ioctl(&self.queue, seq, 2_000_000_000)?;
        check!(done, "write job never finished");
        Ok(())
    }
}

fn video_writes_own(node: &Path) -> Result<(), Fail> {
    const JOBS: usize = 600;
    let mut opens = [Writer::open(node)?, Writer::open(node)?];
    check!(
        opens[0].buf.va == opens[1].buf.va && opens[0].ib.va == opens[1].ib.va,
        "two fresh opens laid out apart",
    );
    let turn = |n: usize| usize::from(n.is_multiple_of(3));
    let mut last = [0; 2];
    for n in 0..JOBS {
        let w = &mut opens[turn(n)];
        last[turn(n)] = w.queue(n, w.buf.va + n as u64 * 4, n as u32 + 1)?;
    }
    for (w, seq) in opens.iter_mut().zip(last) {
        w.wait(seq)?;
    }
    for (t, w) in opens.iter().enumerate() {
        let words = read_dwords(w.buf.cpu, 0, JOBS);
        for (n, &got) in words.iter().enumerate() {
            let want = if turn(n) == t { n as u32 + 1 } else { 0 };
            check!(
                got == want,
                "open {t}'s word {n} is {got:#x}, want {want:#x}"
            );
        }
    }
    let w = &mut opens[0];
    let va = w.buf.va;
    let held = w.card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    let gone = std::mem::replace(&mut w.buf, held);
    w.card.free(gone)?;
    let refill = w.card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    check!(refill.va == va, "a freed address not mapped again");
    let seq = w.queue(0, va, 0x5eed)?;
    w.wait(seq)?;
    let landed = read_dwords(refill.cpu, 0, 1)[0];
    w.card.free(refill)?;
    check!(
        landed == 0x5eed,
        "a job wrote through a freed buffer's translation",
    );
    for w in opens {
        w.close()?;
    }
    println!(
        "video: {JOBS} jobs of two opens laid out alike, back to back, wrote only their own memory; a remapped address its new buffer"
    );
    Ok(())
}

fn video_fresh_opens(node: &Path) -> Result<(), Fail> {
    const OPENS: u32 = 400;
    let mut other = DrmCard::open_path(node)?;
    let mut kept = Vec::new();
    let mut layout = None;
    for n in 1..=OPENS {
        let mut w = Writer::open(node)?;
        let cur = (w.buf.va, w.ib.va);
        if let Some(first) = layout {
            check!(
                cur == first,
                "fresh open {n} laid out at {cur:x?}, want {first:x?}"
            );
        } else {
            layout = Some(cur);
        }
        let seq = w.queue(0, w.buf.va, n)?;
        w.wait(seq)
            .map_err(|Fail(e)| format!("fresh open {n}: {e}"))?;
        let landed = read_dwords(w.buf.cpu, 0, 1)[0];
        check!(landed == n, "fresh open {n}'s word is {landed:#x}");
        w.close()?;
        let free_before = other.free_vram();
        let block = other.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
        check!(
            other.free_vram() < free_before,
            "kept block {n} did not consume vram"
        );
        kept.push(block);
    }
    for block in kept {
        other.free(block)?;
    }
    println!("video: {OPENS} fresh opens, each on other memory than the last, wrote their own");
    Ok(())
}

fn stage_video_spin() -> Result<(), Fail> {
    let mut card = DrmCard::open()?;
    let q = card.create_queue(Engine::Video)?;
    loop {
        card.submit(&q, &[])?;
    }
}

fn stage_decode(paths: &[String]) -> Result<(), Fail> {
    let mut card = DrmCard::open()?;
    let streams = paths.iter().map(|path| {
        let path = Path::new(path);
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
        (name.into_owned(), bytes)
    });
    Ok(stel_codec_card::streams(&mut card, streams)?)
}

/// Flips, half to each of two painted surfaces.
const FLIPS: usize = 120;
const XR24: u32 = u32::from_le_bytes(*b"XR24");
const XR30: u32 = u32::from_le_bytes(*b"XR30");
/// Eight bars across, as a test card has them, each `0x00rrggbb`.
const GREY: u32 = 0x0080_8080;
const BARS: [u32; 8] = [
    0x00ff_ffff,
    0x00ff_ff00,
    0x0000_ffff,
    0x0000_ff00,
    0x00ff_00ff,
    0x00ff_0000,
    0x0000_00ff,
    0x0000_0000,
];
/// How far from a whole number of frames two blanks' times may lie apart,
/// each told of by its interrupt. A blank's time is reckoned from where
/// the scan was when it was asked for, to a step of the timing generator's
/// counter, and the interrupt asks from much the same place each time.
const TIMED_TO_NS: f64 = 1_000.0;
const FLIP_TIMED_TO_NS: f64 = TIMED_TO_NS + 1_000.0;
/// The same of two blanks asked for from anywhere in a frame. Each time is
/// then also as far off as reading where the scan was took, which drm
/// bounds at 20 microseconds and the card answers in about one.
const ASKED_TO_NS: f64 = 3_000.0;
/// How far the card's clock and this machine's may differ, in parts of a
/// million: each is a crystal's, good to some tens.
const CLOCKS_PPM: f64 = 300.0;

struct Lit {
    fd: i32,
    crtc: u32,
    frame_ns: f64,
    line_ns: f64,
}

struct CrtcEvent {
    kind: u32,
    user_data: u64,
    blank: u64,
    ns: i64,
}

impl Lit {
    fn of(fd: i32, crtc: u32, m: &DrmModeInfo) -> Self {
        let line_ns = f64::from(m.htotal) * 1e6 / f64::from(m.clock);
        Self {
            fd,
            crtc,
            frame_ns: line_ns * f64::from(m.vtotal),
            line_ns,
        }
    }

    fn event(&self, kind: u32, user_data: u64) -> Result<CrtcEvent, Fail> {
        let mut pfd = PollFd {
            fd: self.fd,
            events: POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd.
        if unsafe { poll(&mut pfd, 1, 500) } != 1 {
            return Err(format!("no event {kind} for {user_data} in 500 ms").into());
        }
        let mut ev = [0u8; DRM_EVENT_VBLANK_BYTES];
        // SAFETY: `ev` is writable for its length.
        let got = unsafe { read(self.fd, ev.as_mut_ptr().cast(), ev.len()) };
        let word = |at: usize| u32::from_ne_bytes([ev[at], ev[at + 1], ev[at + 2], ev[at + 3]]);
        let long = |at: usize| u64::from(word(at)) | u64::from(word(at + 4)) << 32;
        // A flip's event has its time in seconds and microseconds, then a
        // count of 32 bits; a blank's has nanoseconds, then one of 64.
        let (blank, ns) = match word(0) {
            DRM_EVENT_FLIP_COMPLETE => (
                word(24).into(),
                i64::from(word(16)) * 1_000_000_000 + i64::from(word(20)) * 1000,
            ),
            _ => (long(24), long(16) as i64),
        };
        let event = CrtcEvent {
            kind: word(0),
            user_data: long(8),
            blank,
            ns,
        };
        if got != DRM_EVENT_VBLANK_BYTES as isize
            || event.kind != kind
            || event.user_data != user_data
        {
            return Err(format!(
                "wanted event {kind} for {user_data}: read {got} bytes, event {} for {}",
                event.kind, event.user_data
            )
            .into());
        }
        Ok(event)
    }

    fn flip(&self, fb: u32, n: u64) -> Result<CrtcEvent, Fail> {
        let mut req = DrmModeCrtcPageFlip {
            crtc_id: self.crtc,
            fb_id: fb,
            flags: DRM_MODE_PAGE_FLIP_EVENT,
            user_data: n,
            ..Default::default()
        };
        ioctl_call_retry(self.fd, &mut req)?;
        self.event(DRM_EVENT_FLIP_COMPLETE, n)
    }

    fn blank(&self, after: u64) -> Result<CrtcEvent, Fail> {
        let mut req = DrmCrtcQueueSequence {
            crtc_id: self.crtc,
            flags: DRM_CRTC_SEQUENCE_RELATIVE,
            sequence: after,
            user_data: after,
        };
        ioctl_call_retry(self.fd, &mut req)?;
        self.event(DRM_EVENT_CRTC_SEQUENCE, after)
    }

    fn last_blank(&self) -> Result<(u64, i64), Fail> {
        let mut req = DrmCrtcGetSequence {
            crtc_id: self.crtc,
            ..Default::default()
        };
        ioctl_call_retry(self.fd, &mut req)?;
        Ok((req.sequence, req.sequence_ns))
    }

    fn before_blank(&self, end: i64, lines: f64, spare: f64) -> i64 {
        let before = (lines * self.line_ns) as i64;
        let frames = ((now_ns() - end + before) as f64 / self.frame_ns).ceil() + spare;
        let at = end + (frames * self.frame_ns) as i64 - before;
        while now_ns() < at {
            std::hint::spin_loop();
        }
        at
    }

    fn apart(&self, what: &str, a: (u64, i64), b: (u64, i64), within: f64) -> Result<f64, Fail> {
        let frames = b.0.wrapping_sub(a.0);
        let off = ((b.1 - a.1) as f64 - frames as f64 * self.frame_ns).abs();
        if frames == 0 || frames > 8 || off > within {
            return Err(format!(
                "{what}: blank {} at {} ns, then blank {} at {} ns, {off:.0} ns from {frames} frames on",
                a.0, a.1, b.0, b.1
            ).into());
        }
        Ok(off)
    }
}

fn now_ns() -> i64 {
    let mut t = Timespec::default();
    // SAFETY: `t` is a writable timespec.
    unsafe { clock_gettime(CLOCK_MONOTONIC, &mut t) };
    t.tv_sec * 1_000_000_000 + t.tv_nsec
}

struct Sums {
    data: std::fs::File,
    last: Option<u32>,
}

type Sum = [u32; 3];

/// The console's cursor held still for as long as this lives: it blinks
/// on the surface a stage's sums are of, and so changes them from one
/// frame to another.
struct Still(Option<Vec<u8>>);

impl Still {
    const BLINK: &str = "/sys/class/graphics/fbcon/cursor_blink";

    fn hold() -> Self {
        let blinked = std::fs::read(Self::BLINK).ok();
        Self(blinked.filter(|_| std::fs::write(Self::BLINK, "0").is_ok()))
    }
}

impl Drop for Still {
    fn drop(&mut self) {
        if let Some(blinked) = &self.0 {
            _ = std::fs::write(Self::BLINK, blinked);
        }
    }
}

impl Sums {
    fn watch(node: &Path) -> Result<Self, Fail> {
        // drm's debugfs names a device's directory by its minor.
        let minor = node
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix("card"))
            .ok_or("a node not named card")?;
        let dir = format!("/sys/kernel/debug/dri/{minor}/crtc-0/crc");
        std::fs::write(format!("{dir}/control"), "auto")?;
        let data = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(O_NONBLOCK)
            .open(format!("{dir}/data"))?;
        Ok(Self { data, last: None })
    }

    fn still(&mut self, lit: &Lit) -> Result<Sum, Fail> {
        for _ in 0..10 {
            lit.blank(3)?;
            let told = self.told()?;
            if let Some(&(_, sum)) = told.last() {
                let one = told.iter().all(|&(_, s)| s == sum);
                check!(one, "a still pipe summed to more than one thing: {told:x?}");
                return Ok(sum);
            }
        }
        Err("no frame summed in thirty blanks".into())
    }

    fn told(&mut self) -> Result<Vec<(u32, Sum)>, Fail> {
        let mut frames = Vec::new();
        loop {
            // A line is a frame: four words in hex, the blank's count first.
            let mut line = [0u8; 64];
            let read = match self.data.read(&mut line) {
                Ok(read) => read,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(frames),
                Err(e) => return Err(format!("crc: {e}").into()),
            };
            let text = String::from_utf8_lossy(&line[..read]);
            let words: Vec<u32> = text
                .split_whitespace()
                .filter_map(|w| u32::from_str_radix(w.trim_start_matches("0x"), 16).ok())
                .collect();
            let [blank, red, green, blue] = words[..] else {
                return Err(format!("crc: a line not of four words: {text:?}").into());
            };
            if self.last.is_some_and(|last| blank != last.wrapping_add(1)) {
                return Err(
                    format!("crc: blank {blank} told of after blank {:?}", self.last).into(),
                );
            }
            self.last = Some(blank);
            frames.push((blank, [red, green, blue]));
        }
    }
}

fn stage_flip(hold: Duration) -> Result<(), Fail> {
    let (node, mut card) = primary_node()?;
    let fd = card.raw_fd();
    let LitPipe { crtc, mode: c, .. } = lit_pipe(&mut card)?;
    check!(c.fb_id != 0, "crtc {crtc} shows no framebuffer");
    let mut f = DrmModeFbCmd {
        fb_id: c.fb_id,
        ..Default::default()
    };
    ioctl_call_retry(fd, &mut f)?;
    let m = c.mode;
    let mut lit = Lit::of(fd, crtc, &m);
    println!(
        "flip: {} crtc {crtc}: {}x{} pitch {} from fb {}, a frame {:.0} ns",
        node.display(),
        f.width,
        f.height,
        f.pitch,
        c.fb_id,
        lit.frame_ns
    );

    blanks_in_turn(&mut lit)?;
    blanks_from_anywhere(&lit, &m)?;

    let mut paint = |turn: bool| {
        Painted::new(&mut card, XR24, [f.width, f.height], f.pitch, |x, y| {
            let bar = (x * 8 / f.width) as usize;
            let bar = BARS[if turn { 7 - bar } else { bar }];
            if x == 0 || y == 0 { BARS[0] } else { bar }
        })
    };
    let surfaces = [paint(false)?, paint(true)?];
    let fbs = surfaces.each_ref().map(|s| s.fb);

    let (first, painted) = flips_summed(&lit, &node, &f, fbs, surfaces[0].mem.cpu)?;
    sums_from_anywhere(&lit, &node, &m, painted)?;
    flips_in_turn(&lit, fbs)?;
    if !hold.is_zero() {
        for (i, fb) in fbs.into_iter().enumerate() {
            lit.flip(fb, i as u64)?;
            println!(
                "flip: holding the bars that begin {} for {hold:?}",
                if i == 0 { "white" } else { "black" }
            );
            thread::sleep(hold);
        }
    }
    lit.flip(c.fb_id, 0)?;
    for surface in surfaces {
        surface.free(&mut card)?;
    }
    let mut sums = Sums::watch(&node)?;
    lit.blank(3)?;
    let shown = sums.told()?;
    check!(
        !shown.is_empty() && shown.iter().all(|&(_, sum)| sum == first),
        "with both removed the frames sum to {shown:x?}, the first's to {first:x?}"
    );
    println!("flip: ALL CHECKS PASSED");
    Ok(())
}

fn blanks_in_turn(lit: &mut Lit) -> Result<(), Fail> {
    let mut blanks = vec![lit.blank(1)?];
    for _ in 0..60 {
        let next = lit.blank(1)?;
        let last = &blanks[blanks.len() - 1];
        check!(
            next.blank == last.blank + 1,
            "blank {} waited for after blank {}",
            next.blank,
            last.blank
        );
        blanks.push(next);
    }
    let measured = (blanks[60].ns - blanks[0].ns) as f64 / 60.0;
    let ppm = (measured / lit.frame_ns - 1.0) * 1e6;
    check!(
        ppm.abs() < CLOCKS_PPM,
        "a frame of {:.0} ns took {measured:.0} ns, {ppm:.0} parts in a million off",
        lit.frame_ns
    );
    (lit.frame_ns, lit.line_ns) = (measured, lit.line_ns * measured / lit.frame_ns);
    let mut worst = 0f64;
    for pair in blanks.windows(2) {
        let (a, b) = ((pair[0].blank, pair[0].ns), (pair[1].blank, pair[1].ns));
        worst = worst.max(lit.apart("blanks in turn", a, b, TIMED_TO_NS)?);
    }
    println!(
        "flip: 60 blanks in turn, a frame {measured:.0} ns ({ppm:+.0} ppm) and each one after the last to {worst:.0} ns"
    );
    Ok(())
}

fn blanks_from_anywhere(lit: &Lit, m: &DrmModeInfo) -> Result<(), Fail> {
    let blank_lines = f64::from(m.vtotal - m.vdisplay);
    let porch_lines = f64::from(m.vsync_start - m.vdisplay);
    let around =
        (0..=2 * (m.vtotal - m.vdisplay + 6)).map(|i| blank_lines + 4.0 - f64::from(i) / 2.0);
    let along = (1..16).map(|i| f64::from(m.vtotal) * f64::from(i) / 16.0);
    let mut last = lit.last_blank()?;
    let mut worst = 0f64;
    let mut porch = 0;
    let mut asked = 0;
    for lines in around.chain(along) {
        let at = lit.before_blank(last.1, lines, 1.0);
        let next = lit.last_blank()?;
        worst = worst.max(lit.apart("blanks from anywhere", last, next, ASKED_TO_NS)?);
        // Asked in the porch if the blank it then tells of had yet to end
        // by more than the rest of the blank.
        let to_end = (next.1 - at) as f64 / lit.line_ns;
        porch += u32::from(to_end > blank_lines - porch_lines && to_end <= blank_lines);
        asked += 1;
        last = next;
    }
    check!(porch > 0, "no blank was asked for from a front porch");
    println!(
        "flip: {asked} blanks from anywhere in a frame, {porch} from the front porch, each whole frames after the last to {worst:.0} ns"
    );
    Ok(())
}

fn flips_summed(
    lit: &Lit,
    node: &Path,
    f: &DrmModeFbCmd,
    fbs: [u32; 2],
    first: *mut u8,
) -> Result<(Sum, Sum), Fail> {
    let mut sums = Sums::watch(node)?;
    let start = sums.still(lit)?;

    let mut show = |fb: u32, was: Sum| -> Result<Sum, Fail> {
        let flipped = lit.flip(fb, 0)?;
        taken(lit, &mut sums, flipped.blank, was)
    };
    let bars = show(fbs[0], start)?;
    let painted = [bars, show(fbs[1], bars)?];
    let mut all = vec![start, painted[0], painted[1]];
    let (right, bottom) = (f.width - 1, f.height - 1);
    for (x, y) in [(0, 0), (right, 0), (0, bottom), (right, bottom)] {
        let at = (y as usize) * (f.pitch as usize) + (x as usize) * 4;
        // SAFETY: the surface spans `pitch * height` bytes.
        let pixel = unsafe { &mut *first.add(at).cast::<u32>() };
        *pixel ^= 0x00ff_ffff;
        let turned = show(fbs[0], painted[1])?;
        let back = show(fbs[1], turned)?;
        *pixel ^= 0x00ff_ffff;
        check!(back == painted[1], "a surface summed to two things");
        all.push(turned);
    }
    println!(
        "flip: the first surface sums to {:x?}, the bars to {:x?} and {:x?}, and with a pixel turned to {:x?}",
        all[0],
        all[1],
        all[2],
        &all[3..]
    );
    for (i, sum) in all.iter().enumerate() {
        check!(
            !all[..i].contains(sum),
            "two different pictures sum to one thing"
        );
    }

    let mut flips = Vec::new();
    let mut last = lit.flip(fbs[0], 0)?;
    for i in 1..=16u64 {
        let which = (i % 2) as usize;
        let flipped = lit.flip(fbs[which], i)?;
        check!(
            flipped.blank == last.blank + 1,
            "flip {i} taken in blank {}, the last in blank {}",
            flipped.blank,
            last.blank
        );
        flips.push((flipped.blank, which));
        last = flipped;
    }
    lit.blank(2)?;
    let told = sums.told()?;
    for (blank, which) in flips {
        let frame = told
            .iter()
            .find(|&&(told, _)| u64::from(told) == (blank + 1) & 0xffff_ffff);
        check!(
            frame.is_some_and(|&(_, sum)| sum == painted[which]),
            "a flip to surface {which} taken in blank {blank}, and the frame after sums to {frame:x?} of {told:x?}"
        );
    }
    println!("flip: 16 flips in turn, each frame summing to its surface's");
    Ok((start, painted[0]))
}

fn taken(lit: &Lit, sums: &mut Sums, blank: u64, was: Sum) -> Result<Sum, Fail> {
    lit.blank(3)?;
    let told = sums.told()?;
    let after = (told.iter())
        .position(|&(told, _)| u64::from(told) == (blank + 1) & 0xffff_ffff)
        .ok_or(format!(
            "a change taken in blank {blank}, and the frames summed are {told:x?}"
        ))?;
    let now = told[after].1;
    check!(
        told[..after].iter().all(|&(_, sum)| sum == was)
            && told[after..].iter().all(|&(_, sum)| sum == now),
        "a change taken in blank {blank} over {was:x?}, and the frames sum to {told:x?}"
    );
    Ok(now)
}

fn sums_from_anywhere(lit: &Lit, node: &Path, m: &DrmModeInfo, shown: Sum) -> Result<(), Fail> {
    let blank_lines = f64::from(m.vtotal - m.vdisplay);
    let within = (0..16).map(|i| blank_lines * f64::from(i) / 16.0);
    let along = (0..32).map(|i| f64::from(m.vtotal) * f64::from(i) / 32.0);
    let mut watched = 0;
    for lines in within.chain(along) {
        let (_, end) = lit.last_blank()?;
        lit.before_blank(end, lines, 0.0);
        let mut sums = Sums::watch(node)?;
        lit.blank(3)?;
        let told = sums.told()?;
        check!(
            !told.is_empty() && told.iter().all(|&(_, sum)| sum == shown),
            "sums watched from {lines:.1} lines before a blank's end: {told:x?}, and the surface's are {shown:x?}"
        );
        watched += 1;
    }
    println!(
        "flip: sums watched from {watched} places in a frame, the first told of each a whole frame's"
    );
    Ok(())
}

struct Painted {
    fd: i32,
    fb: u32,
    mem: Memory,
}

impl Painted {
    fn new(
        card: &mut DrmCard,
        code: u32,
        [width, height]: [u32; 2],
        pitch: u32,
        pixel: impl Fn(u32, u32) -> u32,
    ) -> Result<Self, Fail> {
        let bytes = u64::from(pitch) * u64::from(height);
        let mem = card.alloc(bytes, Blocks::Adjacent, MemType::Nc)?;
        for y in 0..height {
            for x in 0..width {
                let at = y as usize * pitch as usize + x as usize * 4;
                // SAFETY: the surface spans `pitch * height` bytes.
                unsafe { mem.cpu.add(at).cast::<u32>().write_volatile(pixel(x, y)) };
            }
        }
        let mut add = DrmModeFbCmd2 {
            width,
            height,
            pixel_format: code,
            flags: DRM_MODE_FB_MODIFIERS,
            handles: [u32::try_from(mem.handle)?, 0, 0, 0],
            pitches: [pitch, 0, 0, 0],
            ..Default::default()
        };
        let fd = card.raw_fd();
        call(fd, &mut add)?;
        Ok(Self {
            fd,
            fb: add.fb_id,
            mem,
        })
    }

    fn of(
        card: &mut DrmCard,
        code: u32,
        size: [u32; 2],
        rgb: impl Fn(u32, u32) -> [u32; 3],
    ) -> Result<Self, Fail> {
        let pixels = Pixels::of(code).ok_or("a format no pipe scans")?;
        let bits = if pixels.deep { 10 } else { 8 };
        Self::new(card, code, size, pitch_of(size[0]), |x, y| {
            let mut colors = rgb(x, y).map(|color| color >> (10 - bits));
            if !pixels.red_low {
                colors.reverse();
            }
            let [low, middle, high] = colors;
            let rest = (x ^ y) << (3 * bits);
            low | middle << bits | high << (2 * bits) | rest
        })
    }

    fn free(mut self, card: &mut DrmCard) -> Result<(), Fail> {
        // SAFETY: `fb` matches `DRM_IOCTL_MODE_RMFB`.
        unsafe { ioctl_retry(self.fd, DRM_IOCTL_MODE_RMFB, &mut self.fb) }?;
        Ok(card.free(self.mem)?)
    }
}

fn pitch_of(width: u32) -> u32 {
    (width * 4).next_multiple_of(256)
}

fn call<T: Ioctl>(fd: RawFd, arg: &mut T) -> Result<(), String> {
    let name = std::any::type_name::<T>();
    ioctl_call_retry(fd, arg).map_err(|e| format!("{name}: errno {e}"))
}

fn stage_formats() -> Result<(), Fail> {
    let (node, mut card) = primary_node()?;
    let fd = card.raw_fd();
    let pipe = lit_pipe(&mut card)?;
    let was = pipe.mode;
    let lit = Lit::of(fd, pipe.crtc, &was.mode);
    let size = [was.mode.hdisplay, was.mode.vdisplay].map(u32::from);
    // A page flip may not change the format.
    let set = |fb_id| set_crtc(fd, pipe.connector, DrmModeCrtc { fb_id, ..was });
    let mut shown: Option<Painted> = None;
    let mut show = |card: &mut DrmCard,
                    code: u32,
                    rgb: &dyn Fn(u32, u32) -> [u32; 3]|
     -> Result<Vec<Sum>, Fail> {
        let name = code.to_le_bytes();
        let name = name.escape_ascii();
        let painted = Painted::of(card, code, size, rgb)?;
        // Watched from after the painting, which outlasts what drm keeps.
        let mut sums = Sums::watch(&node)?;
        let was = sums.still(&lit)?;
        set(painted.fb)?;
        if let Some(before) = shown.replace(painted) {
            before.free(card)?;
        }
        lit.blank(4)?;
        let told = sums.told()?;
        let turned = told.iter().position(|&(_, sum)| sum != was);
        let sums: Vec<Sum> = (told.iter().skip(turned.unwrap_or(0)))
            .map(|&(_, sum)| sum)
            .collect();
        println!("formats: {name}, after frames of {was:x?}, sums to {sums:x?}");
        check!(sums.len() >= 2, "no two frames of a surface summed");
        Ok(sums)
    };
    let steady = |sums: Vec<Sum>| -> Result<Sum, Fail> {
        let one = sums.iter().all(|&sum| sum == sums[0]);
        check!(one, "a frame of neither surface");
        Ok(sums[0])
    };

    let ramp = |x: u32, y: u32| [x & 0xff, y & 0xff, (x + y) >> 2 & 0xff].map(|color| color << 2);
    let white = |_, _| [0x3ff; 3];
    let start = steady(show(&mut card, XR24, &ramp)?)?;
    for (code, _) in FORMATS {
        let same = steady(show(&mut card, code, &ramp)?)?;
        check!(same == start, "one picture summed to two things");
    }
    let past = show(&mut card, XR30, &|x, y| ramp(x, y).map(|color| color | 3))?;
    check!(
        !past.contains(&start),
        "what ten bits hold past eight was dropped"
    );
    let eight = steady(show(&mut card, XR24, &white)?)?;
    let ten = steady(show(&mut card, XR30, &white)?)?;
    check!(eight == ten, "white dithered past white");

    set(was.fb_id)?;
    if let Some(painted) = shown {
        painted.free(&mut card)?;
    }
    println!("formats: ALL CHECKS PASSED");
    Ok(())
}

fn flips_in_turn(lit: &Lit, fbs: [u32; 2]) -> Result<(), Fail> {
    let mut last = lit.flip(fbs[0], 0)?;
    let mut worst = 0f64;
    for i in 1..=FLIPS as u64 {
        let next = lit.flip(fbs[(i % 2) as usize], i)?;
        check!(
            next.blank == last.blank + 1,
            "flip {i} taken in blank {}, the last in blank {}",
            next.blank,
            last.blank
        );
        let off = lit.apart(
            "flips in turn",
            (last.blank, last.ns),
            (next.blank, next.ns),
            FLIP_TIMED_TO_NS,
        )?;
        worst = worst.max(off);
        last = next;
    }
    println!("flip: {FLIPS} flips in turn, each a frame after the last to {worst:.0} ns");
    Ok(())
}

/// The primary node of the stel device, the one with a pipe.
fn primary_node() -> Result<(PathBuf, DrmCard), String> {
    let mut nodes: Vec<PathBuf> = std::fs::read_dir("/dev/dri")
        .map_err(|e| format!("/dev/dri: {e}"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("card"))
        })
        .collect();
    nodes.sort();
    nodes
        .into_iter()
        .find_map(|p| DrmCard::open_path(&p).ok().map(|c| (p, c)))
        .ok_or_else(|| "no stel primary node".into())
}

fn first_pipe(fd: i32) -> Result<(u32, u32), Fail> {
    let mut res = DrmModeCardRes::default();
    // SAFETY: `res` matches `DRM_IOCTL_MODE_GETRESOURCES`; with no arrays it
    // only counts.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETRESOURCES, &mut res) }?;
    if res.count_crtcs == 0 || res.count_connectors == 0 {
        return Err("no crtc or no connector".into());
    }
    let mut crtcs = vec![0u32; res.count_crtcs as usize];
    let mut connectors = vec![0u32; res.count_connectors as usize];
    let mut ids = DrmModeCardRes {
        crtc_id_ptr: crtcs.as_mut_ptr() as u64,
        count_crtcs: res.count_crtcs,
        connector_id_ptr: connectors.as_mut_ptr() as u64,
        count_connectors: res.count_connectors,
        ..Default::default()
    };
    // SAFETY: `ids` matches the ioctl, and the arrays hold the counts it names.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETRESOURCES, &mut ids) }?;
    Ok((crtcs[0], connectors[0]))
}

/// The first pipe, lit by this file if nothing lit it: at its connector's
/// preferred mode, showing grey on a surface the mode's size, which the
/// framebuffer holds until the file closes and the pipe goes dark.
struct LitPipe {
    crtc: u32,
    connector: u32,
    mode: DrmModeCrtc,
}

fn lit_pipe(card: &mut DrmCard) -> Result<LitPipe, Fail> {
    let fd = card.raw_fd();
    let (crtc, connector) = first_pipe(fd)?;
    let get = |fd| -> Result<DrmModeCrtc, Fail> {
        let mut c = DrmModeCrtc {
            crtc_id: crtc,
            ..Default::default()
        };
        // SAFETY: `c` matches `DRM_IOCTL_MODE_GETCRTC`.
        unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETCRTC, &mut c) }?;
        Ok(c)
    };
    let c = get(fd)?;
    if c.mode_valid != 0 {
        return Ok(LitPipe {
            crtc,
            connector,
            mode: c,
        });
    }
    let mode = preferred_mode(fd, connector)?;
    let size = [mode.hdisplay, mode.vdisplay].map(u32::from);
    let grey = Painted::new(card, XR24, size, pitch_of(size[0]), |_, _| GREY)?;
    let show = DrmModeCrtc {
        crtc_id: crtc,
        fb_id: grey.fb,
        mode_valid: 1,
        mode,
        ..Default::default()
    };
    set_crtc(fd, connector, show)?;
    let c = get(fd)?;
    check!(c.mode_valid != 0, "crtc {crtc} shows nothing once lit");
    Ok(LitPipe {
        crtc,
        connector,
        mode: c,
    })
}

fn set_crtc(fd: RawFd, connector: u32, mut set: DrmModeCrtc) -> Result<(), String> {
    let mut connectors = [connector];
    set.set_connectors_ptr = connectors.as_mut_ptr() as u64;
    set.count_connectors = 1;
    // SAFETY: `set` matches `DRM_IOCTL_MODE_SETCRTC`, and its connector list
    // holds the one it counts.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_SETCRTC, &mut set) }
        .map_err(|e| format!("setcrtc to fb {}: errno {e}", set.fb_id))
}

/// The mode `connector`'s monitor prefers, the first it lists.
fn preferred_mode(fd: i32, connector: u32) -> Result<DrmModeInfo, Fail> {
    let mut count = DrmModeGetConnector {
        connector_id: connector,
        ..Default::default()
    };
    // SAFETY: `count` matches the ioctl; with no arrays it probes and counts.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETCONNECTOR, &mut count) }?;
    let mut modes = vec![DrmModeInfo::default(); count.count_modes as usize];
    check!(!modes.is_empty(), "connector {connector} lists no mode");
    let mut get = DrmModeGetConnector {
        connector_id: connector,
        modes_ptr: modes.as_mut_ptr() as u64,
        count_modes: count.count_modes,
        ..Default::default()
    };
    // SAFETY: `get` matches the ioctl, and `modes` holds the count it names.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETCONNECTOR, &mut get) }?;
    modes.truncate(get.count_modes.min(count.count_modes) as usize);
    (modes.iter().find(|m| m.kind & DRM_MODE_TYPE_PREFERRED != 0))
        .or(modes.first())
        .copied()
        .ok_or_else(|| format!("connector {connector} lists no mode").into())
}

fn property(fd: i32, obj: u32, obj_type: u32, name: &str) -> Result<(u32, u64), Fail> {
    let mut ids = [0u32; 64];
    let mut values = [0u64; 64];
    let mut req = DrmModeObjGetProperties {
        props_ptr: ids.as_mut_ptr() as u64,
        prop_values_ptr: values.as_mut_ptr() as u64,
        count_props: ids.len() as u32,
        obj_id: obj,
        obj_type,
    };
    // SAFETY: `req` matches the ioctl, and both arrays hold the count it names.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_OBJ_GETPROPERTIES, &mut req) }?;
    let count = (req.count_props as usize).min(ids.len());
    for (&id, &value) in ids[..count].iter().zip(&values) {
        let mut p = DrmModeGetProperty {
            prop_id: id,
            ..Default::default()
        };
        ioctl_call_retry(fd, &mut p)?;
        if p.name.split(|&b| b == 0).next() == Some(name.as_bytes()) {
            return Ok((id, value));
        }
    }
    Err(format!("object {obj} has no property {name}").into())
}

fn cursor_plane(fd: i32) -> Result<u32, Fail> {
    let mut planes = [0u32; 16];
    let mut res = DrmModeGetPlaneRes {
        plane_id_ptr: planes.as_mut_ptr() as u64,
        count_planes: planes.len() as u32,
    };
    // SAFETY: `res` matches the ioctl, and the array holds the count it names.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETPLANERESOURCES, &mut res) }?;
    let count = (res.count_planes as usize).min(planes.len());
    for &plane in &planes[..count] {
        let (_, kind) = property(fd, plane, DRM_MODE_OBJECT_PLANE, "type")?;
        if kind == DRM_PLANE_TYPE_CURSOR {
            return Ok(plane);
        }
    }
    Err(format!("no cursor plane among {:?}", &planes[..count]).into())
}

const AR24: u32 = u32::from_le_bytes(*b"AR24");
const CURSOR: u32 = 64;
const CURSOR_PROPS: [&str; 10] = [
    "FB_ID", "CRTC_ID", "CRTC_X", "CRTC_Y", "CRTC_W", "CRTC_H", "SRC_X", "SRC_Y", "SRC_W", "SRC_H",
];

fn stage_cursor() -> Result<(), Fail> {
    let (node, mut card) = primary_node()?;
    let fd = card.raw_fd();
    let LitPipe { crtc, mode: c, .. } = lit_pipe(&mut card)?;
    let lit = Lit::of(fd, crtc, &c.mode);
    let (w, h) = (i32::from(c.mode.hdisplay), i32::from(c.mode.vdisplay));
    let mut cap = DrmSetClientCap {
        capability: DRM_CLIENT_CAP_ATOMIC,
        value: 1,
    };
    ioctl_call_retry(fd, &mut cap)?;
    let plane = cursor_plane(fd)?;
    let mut props = [0u32; CURSOR_PROPS.len()];
    for (id, name) in props.iter_mut().zip(CURSOR_PROPS) {
        *id = property(fd, plane, DRM_MODE_OBJECT_PLANE, name)?.0;
    }
    println!(
        "cursor: {} crtc {crtc} at {w}x{h}, cursor plane {plane}",
        node.display()
    );

    let mut cursor = |opaque: bool| {
        Painted::new(
            &mut card,
            AR24,
            [CURSOR; 2],
            CURSOR * 4,
            |x, y| match opaque {
                true => 0xff00_0000 | x << 18 | y << 10,
                false => 0,
            },
        )
    };
    let cursors = [cursor(true)?, cursor(false)?];
    let [opaque, clear] = cursors.each_ref().map(|c| c.fb);

    let commit = |values: [u64; CURSOR_PROPS.len()], user_data: u64| {
        let (objs, counts) = ([plane], [props.len() as u32]);
        let mut req = DrmModeAtomic {
            flags: DRM_MODE_PAGE_FLIP_EVENT,
            count_objs: 1,
            objs_ptr: objs.as_ptr() as u64,
            count_props_ptr: counts.as_ptr() as u64,
            props_ptr: props.as_ptr() as u64,
            prop_values_ptr: values.as_ptr() as u64,
            user_data,
            ..Default::default()
        };
        // SAFETY: `req` matches the ioctl, and its arrays hold the counts it names.
        unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_ATOMIC, &mut req) }
    };
    let side = u64::from(CURSOR);
    let at = |fb: u32, x: i32, y: i32| {
        let [x, y] = [x, y].map(|v| i64::from(v) as u64);
        [
            fb.into(),
            crtc.into(),
            x,
            y,
            side,
            side,
            0,
            0,
            side << 16,
            side << 16,
        ]
    };
    let mut sums = Sums::watch(&node)?;
    let bare = sums.still(&lit)?;
    let mut n = 0;
    let mut put = |values, was: Sum| -> Result<Sum, Fail> {
        n += 1;
        commit(values, n).map_err(|e| format!("cursor commit {n}: {e}"))?;
        let done = lit.event(DRM_EVENT_FLIP_COMPLETE, n)?;
        taken(&lit, &mut sums, done.blank, was)
    };

    let shown = put(at(opaque, 100, 100), bare)?;
    check!(shown != bare, "a cursor drawn changed no frame");
    check!(
        put([0; CURSOR_PROPS.len()], shown)? == bare,
        "a cursor removed stayed"
    );
    check!(
        put(at(opaque, 100, 100), bare)? == shown,
        "one cursor in one place summed to two things"
    );
    let mut all = vec![bare, shown];
    let mut was = shown;
    for (x, y) in [(w / 2, h / 2), (0, 0), (-20, -20), (w - 10, h - 10)] {
        was = put(at(opaque, x, y), was)?;
        check!(
            !all.contains(&was),
            "a cursor at {x}, {y} sums as one elsewhere"
        );
        all.push(was);
    }
    for (x, y) in [(-64, 0), (0, -64), (w, 0), (0, h)] {
        was = put(at(opaque, x, y), was)?;
        check!(was == bare, "a cursor at {x}, {y}, off the mode, was drawn");
    }
    check!(
        put(at(clear, 100, 100), was)? == bare,
        "a clear cursor changed the frame"
    );
    put([0; CURSOR_PROPS.len()], bare)?;
    println!(
        "cursor: frames sum to {bare:x?} bare, and with the cursor in six places to {:x?}, each from the blank its commit's event tells of",
        &all[1..]
    );

    let mut wide = at(opaque, 0, 0);
    wide[4] = side / 2;
    check!(commit(wide, 0) == Err(EINVAL), "a cursor scaled was taken");
    for cursor in cursors {
        cursor.free(&mut card)?;
    }
    println!("cursor: ALL CHECKS PASSED");
    Ok(())
}

fn stage_dpms(cycles: u32) -> Result<(), Fail> {
    let (node, mut card) = primary_node()?;
    let fd = card.raw_fd();
    let LitPipe {
        crtc,
        connector,
        mode: c,
    } = lit_pipe(&mut card)?;
    let mut lit = Lit::of(fd, crtc, &c.mode);
    let (dpms, _) = property(fd, connector, DRM_MODE_OBJECT_CONNECTOR, "DPMS")?;
    let set = |value: u64| {
        let mut req = DrmModeObjSetProperty {
            value,
            prop_id: dpms,
            obj_id: connector,
            obj_type: DRM_MODE_OBJECT_CONNECTOR,
        };
        ioctl_call_retry(fd, &mut req).map_err(|e| format!("dpms {value}: {e}"))
    };
    let shown = |lit: &Lit| Sums::watch(&node)?.still(lit);
    let before = shown(&lit)?;
    println!(
        "dpms: {} crtc {crtc} connector {connector}: frames sum to {before:x?}",
        node.display()
    );
    for cycle in 1..=cycles {
        let slept = Instant::now();
        set(DRM_MODE_DPMS_OFF)?;
        let off = slept.elapsed();
        check!(
            lit.blank(1).is_err(),
            "a blank was told of with the monitor asleep"
        );
        thread::sleep(Duration::from_secs(2));
        let woke = Instant::now();
        set(DRM_MODE_DPMS_ON)?;
        let on = woke.elapsed();
        blanks_in_turn(&mut lit)?;
        let after = shown(&lit)?;
        check!(
            after == before,
            "woken, frames sum to {after:x?}, and before sleeping to {before:x?}"
        );
        println!("dpms: cycle {cycle}: asleep in {off:?}, awake in {on:?}, frames as before");
    }
    println!("dpms: ALL CHECKS PASSED");
    Ok(())
}

fn stage_ledger() -> Result<(), Fail> {
    let node = stel_node()?;
    let card = DrmCard::open_path(&node)?;
    let ledger = ioctl_ledger(card.raw_fd())?;
    print!("{ledger}");
    Ok(())
}

fn faults() -> Result<u64, String> {
    let stat = std::fs::read_to_string("/proc/self/stat").map_err(|e| format!("stat: {e}"))?;
    let after_name = stat.rsplit(')').next().unwrap_or_default();
    let minflt = after_name.split_whitespace().nth(7);
    minflt
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| "no fault count in /proc/self/stat".into())
}

fn touch_by_the_block(card: &mut DrmCard) -> Result<(), Fail> {
    const BLOCKS: usize = 4;
    let page = PAGE_SIZE as usize;
    let block = BLOCK_SIZE as usize;
    let mem = card.alloc(BLOCKS as u64 * BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    let before = faults()?;
    for at in (0..BLOCKS * block).step_by(page) {
        write_dwords(mem.cpu, at, &[at as u32]);
    }
    let took = faults()? - before;
    check!(
        // Reading the count faults a little too.
        took < BLOCKS as u64 + 32,
        "touching {BLOCKS} blocks took {took} faults"
    );
    // SAFETY: one page of the view, not touched again.
    let holed = unsafe { munmap(mem.cpu.add(block + page).cast(), page) };
    check!(holed == 0, "a page would not unmap");
    let hole = block + page;
    let mut pages = (0..BLOCKS * block).step_by(page).filter(|&at| at != hole);
    check!(
        pages.all(|at| read_dwords(mem.cpu, at, 1) == [at as u32]),
        "a page beside the hole read back wrong",
    );
    Ok(card.free(mem)?)
}

fn crowd_out(node: &Path) -> Result<(), Fail> {
    // Three times this is more than one open's space can hold.
    const EACH: usize = 6000;
    let open = || DrmCard::open_path(node).map_err(|e| format!("open: {e}"));
    let mut victim = open()?;
    let mut crowd = [open()?, open()?, open()?];
    for (c, client) in crowd.iter_mut().enumerate() {
        for i in 0..EACH {
            let mem = client
                .alloc(PAGE_SIZE, Blocks::Host, MemType::Nc)
                .map_err(|e| format!("client {c} alloc {i}: {e}"))?;
            let name = shared(client, &mem).map_err(|e| format!("client {c} share {i}: {e}"))?;
            let taken = accepted(&mut victim, name)
                .map_err(|e| format!("accept {i} of client {c}: {e}"))?;
            victim
                .free(taken)
                .map_err(|e| format!("close {i} of client {c}: {e}"))?;
        }
    }
    let own = victim.alloc(4 * BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    Ok(victim.free(own)?)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let res = match args.get(1).map(String::as_str) {
        Some("open") => stage_open(),
        Some("hostile") => stage_hostile(),
        Some("unplug") => {
            let pci = args.get(2).map(String::as_str).unwrap_or("0000:01:00.0");
            stage_unplug(pci)
        }
        Some("fault") => stage_fault(),
        Some("reset") => stage_reset(),
        Some("hang") => stage_hang(),
        Some("freed") => stage_freed(),
        Some("flip") => {
            let seconds = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let _still = Still::hold();
            stage_flip(Duration::from_secs(seconds))
        }
        Some("formats") => {
            let _still = Still::hold();
            stage_formats()
        }
        Some("cursor") => {
            let _still = Still::hold();
            stage_cursor()
        }
        Some("dpms") => {
            let cycles = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
            let _still = Still::hold();
            stage_dpms(cycles)
        }
        Some("video") => stage_video(),
        Some("video-spin") => stage_video_spin(),
        Some("decode") => stage_decode(args.get(2..).unwrap_or_default()),
        Some("pass") => {
            let dt = pass::run(
                pass::Shape {
                    m: 4096,
                    k: 1024,
                    n: 64,
                },
                Engine::Graphics,
            );
            dt.map(|d| println!("pass: 4096x1024x64 (262144 sums) checked clean in {d:?}"))
        }
        Some("compute") => stage_compute(),
        Some("ledger") => stage_ledger(),
        _ => {
            eprintln!(
                "usage: stel-drm <open|hostile|unplug [pci]|fault|reset|hang|freed|flip [seconds]|formats|cursor|dpms [cycles]|\
                 video|decode stream...|pass|compute|ledger>"
            );
            return ExitCode::FAILURE;
        }
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(Fail(e)) => {
            eprintln!("FAIL: {e}");
            ExitCode::FAILURE
        }
    }
}

fn stage_compute() -> Result<(), Fail> {
    let mut card = DrmCard::open()?;
    let q = card.create_queue(Engine::Compute)?;
    check!(
        q.completed() == Some(0),
        "fresh compute queue completed != 0"
    );

    let t0 = Instant::now();
    let seq1 = run(&mut card, &q, &[])?;
    println!(
        "compute: empty submit+wait_ioctl seq={seq1} ok in {:?}",
        t0.elapsed()
    );

    let buf = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)?;
    let (dst_off, ts_off) = (0x2000, 0x3000);
    let src = buf.va + 0x1000;
    let magic = [0x1357_2468, 0x9bdf_0246, 0xface_b00c, 0xc0de_1234];
    let copy = DmaCopy {
        dst: buf.va + dst_off as u64,
        src,
        bytes: (magic.len() * 4) as u32,
        fill: false,
    };
    let ib = record(&mut card, &buf, |p| {
        p.write_data(src, &magic, true)?;
        p.mec_barrier(Pm4Builder::LANE_CACHES)?;
        p.cp_dma_for(QueueKind::Compute, [copy])?;
        p.mec_barrier(Pm4Builder::EVERY_CACHE)?;
        p.write_timestamp(buf.va + ts_off as u64)
    })?;
    let seq2 = card.submit(&q, &[ib])?;
    let sf = sync_file(&mut card, &q, seq2)?;
    settles(&sf, 1, Duration::from_secs(2), "compute ib sync file")?;
    let got = read_dwords(buf.cpu, dst_off, magic.len());
    check!(
        got == magic,
        "compute DMA mismatch: got {got:#x?} want {magic:#x?}"
    );
    let ts = read_dwords(buf.cpu, ts_off, 2);
    check!(
        (u64::from(ts[0]) | (u64::from(ts[1]) << 32)) > 0,
        "compute timestamp was zero"
    );
    println!("compute: WRITE_DATA + MEC barrier + CP_DMA + timestamp + sync_file ok");

    card.free(buf)?;
    card.destroy_queue(q)?;
    drop(card);

    let dt = pass::run(
        pass::Shape {
            m: 4096,
            k: 1024,
            n: 64,
        },
        Engine::Compute,
    )?;
    println!(
        "compute: Vulkan dedicated compute-queue v_wmma pass (262144 sums) checked clean in {dt:?}"
    );
    Ok(())
}

/// Self-contained Vulkan cooperative-matrix (`v_wmma` int8 -> int32) pass
/// run through `stel-vk` in-process, checking every output sum against its
/// exact integer reference.
mod pass {
    use core::ffi::{c_char, c_void};
    use core::ptr::{null, null_mut};
    use std::time::{Duration, Instant};

    use stel_vk_defs::{self as vk, headed, zeroed};

    use super::{Engine, Fail};

    const PASS_SPV: &[u8] = include_bytes!("../shaders/pass.spv");
    const API_1_3: u32 = (1 << 22) | (3 << 12);
    const WAIT_NS: u64 = 10_000_000_000;

    unsafe extern "system" {
        fn vk_icdGetInstanceProcAddr(inst: vk::VkInstance, name: *const c_char) -> *const c_void;
    }

    #[derive(Clone, Copy)]
    pub(super) struct Shape {
        pub(super) m: u32,
        pub(super) k: u32,
        pub(super) n: u32,
    }

    struct Wrong {
        row: u32,
        col: u32,
        got: i32,
        want: i32,
    }

    struct Buf {
        buf: vk::VkBuffer,
        map: *mut u8,
    }

    fn a_row(row: u32) -> i8 {
        ((row.wrapping_mul(37).wrapping_add(row >> 8)) % 7) as i8 - 3
    }

    fn a_k(kk: u32) -> i8 {
        ((kk.wrapping_mul(13).wrapping_add(kk >> 6)) % 5) as i8 - 2
    }

    fn b_k(kk: u32) -> i8 {
        ((kk.wrapping_mul(19).wrapping_add(kk >> 6)) % 7) as i8 - 3
    }

    fn b_col(col: u32) -> i8 {
        (col.wrapping_mul(11) % 5) as i8 - 2
    }

    fn entry_w(row: u32, kk: u32) -> i8 {
        a_row(row) + a_k(kk)
    }

    fn entry_x(kk: u32, col: u32) -> i8 {
        b_k(kk) + b_col(col)
    }

    #[derive(Default)]
    struct Sums {
        k: i32,
        a_k: i32,
        b_k: i32,
        dot: i32,
    }

    impl Sums {
        fn new(k: u32) -> Self {
            let mut sums = Self::default();
            for kk in 0..k {
                let (a, b) = (i32::from(a_k(kk)), i32::from(b_k(kk)));
                sums.k += 1;
                sums.a_k += a;
                sums.b_k += b;
                sums.dot += a * b;
            }
            sums
        }

        fn at(&self, row: u32, col: u32) -> i32 {
            let ar = i32::from(a_row(row));
            let bc = i32::from(b_col(col));
            self.k * ar * bc + ar * self.b_k + bc * self.a_k + self.dot
        }
    }

    fn ok(r: vk::VkResult) -> Result<(), String> {
        (r == vk::VK_SUCCESS)
            .then_some(())
            .ok_or_else(|| format!("VkResult {r}"))
    }

    macro_rules! commands {
        ($all:ident { $($name:ident: $ty:ident,)+ }) => {
            struct $all {
                $($name: vk::$ty,)+
            }

            impl $all {
                fn load(inst: vk::VkInstance) -> Result<Self, String> {
                    Ok(Self {
                        $($name: {
                            let name = concat!(stringify!($ty), "\0");
                            let name = &name["PFN_".len()..];
                            let at = name.as_ptr().cast();
                            // SAFETY: `name` ends in a nul, and `inst` is null or live.
                            let found = unsafe { vk_icdGetInstanceProcAddr(inst, at) };
                            if found.is_null() {
                                return Err(format!("no {name}"));
                            }
                            // SAFETY: `$ty` is the type of the command it is named for.
                            unsafe { (&raw const found).cast::<vk::$ty>().read() }
                        },)+
                    })
                }
            }
        };
    }

    commands!(Start {
        create_instance: PFN_vkCreateInstance,
    });

    commands!(Commands {
        physical_devices: PFN_vkEnumeratePhysicalDevices,
        queue_families: PFN_vkGetPhysicalDeviceQueueFamilyProperties,
        memory_types: PFN_vkGetPhysicalDeviceMemoryProperties,
        create_device: PFN_vkCreateDevice,
        device_queue: PFN_vkGetDeviceQueue,
        create_buffer: PFN_vkCreateBuffer,
        buffer_needs: PFN_vkGetBufferMemoryRequirements,
        allocate_memory: PFN_vkAllocateMemory,
        bind_buffer: PFN_vkBindBufferMemory,
        map_memory: PFN_vkMapMemory,
        create_shader: PFN_vkCreateShaderModule,
        create_set_layout: PFN_vkCreateDescriptorSetLayout,
        create_layout: PFN_vkCreatePipelineLayout,
        create_pipelines: PFN_vkCreateComputePipelines,
        create_set_pool: PFN_vkCreateDescriptorPool,
        allocate_sets: PFN_vkAllocateDescriptorSets,
        update_sets: PFN_vkUpdateDescriptorSets,
        create_pool: PFN_vkCreateCommandPool,
        allocate_buffers: PFN_vkAllocateCommandBuffers,
        begin: PFN_vkBeginCommandBuffer,
        bind_pipeline: PFN_vkCmdBindPipeline,
        bind_sets: PFN_vkCmdBindDescriptorSets,
        push: PFN_vkCmdPushConstants,
        dispatch: PFN_vkCmdDispatch,
        end: PFN_vkEndCommandBuffer,
        create_fence: PFN_vkCreateFence,
        submit: PFN_vkQueueSubmit,
        wait: PFN_vkWaitForFences,
        destroy_fence: PFN_vkDestroyFence,
        destroy_pool: PFN_vkDestroyCommandPool,
        destroy_set_pool: PFN_vkDestroyDescriptorPool,
        destroy_pipeline: PFN_vkDestroyPipeline,
        destroy_layout: PFN_vkDestroyPipelineLayout,
        destroy_set_layout: PFN_vkDestroyDescriptorSetLayout,
        destroy_shader: PFN_vkDestroyShaderModule,
        destroy_buffer: PFN_vkDestroyBuffer,
        free_memory: PFN_vkFreeMemory,
        destroy_device: PFN_vkDestroyDevice,
        destroy_instance: PFN_vkDestroyInstance,
    });

    struct Pass {
        vk: Commands,
        inst: vk::VkInstance,
        dev: vk::VkDevice,
        queue: vk::VkQueue,
        family: u32,
        mem_type: u32,
        bufs: Vec<(vk::VkBuffer, vk::VkDeviceMemory)>,
        shader: vk::VkShaderModule,
        dsl: vk::VkDescriptorSetLayout,
        pl: vk::VkPipelineLayout,
        pipe: vk::VkPipeline,
        dpool: vk::VkDescriptorPool,
        cpool: vk::VkCommandPool,
        fence: vk::VkFence,
    }

    impl Drop for Pass {
        fn drop(&mut self) {
            let (vk, dev) = (&self.vk, self.dev);
            // SAFETY: nothing the pass made is in use or used again, and
            // destroying null does nothing.
            unsafe {
                if !dev.is_null() {
                    (vk.destroy_fence)(dev, self.fence, null());
                    (vk.destroy_pool)(dev, self.cpool, null());
                    (vk.destroy_set_pool)(dev, self.dpool, null());
                    (vk.destroy_pipeline)(dev, self.pipe, null());
                    (vk.destroy_layout)(dev, self.pl, null());
                    (vk.destroy_set_layout)(dev, self.dsl, null());
                    (vk.destroy_shader)(dev, self.shader, null());
                    for &(buf, mem) in &self.bufs {
                        (vk.destroy_buffer)(dev, buf, null());
                        (vk.free_memory)(dev, mem, null());
                    }
                    (vk.destroy_device)(dev, null());
                }
                (vk.destroy_instance)(self.inst, null());
            }
        }
    }

    pub(super) fn run(shape: Shape, engine: Engine) -> Result<Duration, Fail> {
        let Shape { m, k, n } = shape;
        check!(
            m != 0 && k != 0 && n != 0 && (m | k | n) & 15 == 0,
            "pass dimensions ({m}, {k}, {n}) must be multiples of 16"
        );

        let mut pass = Pass::open(engine)?;
        let w = pass.buffer(u64::from(m) * u64::from(k))?;
        let x = pass.buffer(u64::from(k) * u64::from(n))?;
        let y = pass.buffer(u64::from(m) * u64::from(n) * 4)?;

        fill_i8(&w, m, k, entry_w);
        fill_i8(&x, k, n, entry_x);
        for idx in 0..(m * n) as usize {
            // SAFETY: `y.map` spans `m * n * 4` bytes.
            unsafe { y.map.cast::<i32>().add(idx).write_volatile(-1) };
        }

        let set = pass.pipeline_and_set([w.buf, x.buf, y.buf])?;
        let dt = pass.dispatch_and_wait(set, shape)?;
        check_output(&y, shape)?;
        Ok(dt)
    }

    fn fill_i8(buf: &Buf, rows: u32, cols: u32, val: fn(u32, u32) -> i8) {
        for row in 0..rows {
            for col in 0..cols {
                let idx = (row * cols + col) as usize;
                // SAFETY: `buf.map` spans `rows * cols` bytes.
                unsafe { buf.map.cast::<i8>().add(idx).write_volatile(val(row, col)) };
            }
        }
    }

    impl Pass {
        fn open(engine: Engine) -> Result<Self, Fail> {
            let mut app: vk::VkApplicationInfo = headed();
            app.apiVersion = API_1_3;
            let mut ici: vk::VkInstanceCreateInfo = headed();
            ici.pApplicationInfo = &app;
            let mut inst = null_mut();
            let start = Start::load(null_mut())?;
            // SAFETY: valid create info and output slot.
            ok(unsafe { (start.create_instance)(&ici, null(), &mut inst) })?;
            let mut pass = Self {
                vk: Commands::load(inst)?,
                inst,
                dev: null_mut(),
                queue: null_mut(),
                family: 0,
                mem_type: 0,
                bufs: Vec::new(),
                shader: 0,
                dsl: 0,
                pl: 0,
                pipe: 0,
                dpool: 0,
                cpool: 0,
                fence: 0,
            };

            let mut phys_count = 1u32;
            let mut phys = null_mut();
            // SAFETY: valid instance and 1-element output buffer.
            let r = unsafe { (pass.vk.physical_devices)(inst, &mut phys_count, &mut phys) };
            check!(
                (r == vk::VK_SUCCESS || r == vk::VK_INCOMPLETE) && phys_count != 0,
                "vkEnumeratePhysicalDevices: r={r} count={phys_count}"
            );

            let mut qcount = 8u32;
            let mut qprops: [vk::VkQueueFamilyProperties; 8] = [zeroed(); 8];
            // SAFETY: valid physical device and array of length `qcount`.
            unsafe { (pass.vk.queue_families)(phys, &mut qcount, qprops.as_mut_ptr()) };
            let kinds = vk::VK_QUEUE_COMPUTE_BIT | vk::VK_QUEUE_GRAPHICS_BIT;
            let want = match engine {
                Engine::Graphics => kinds,
                _ => vk::VK_QUEUE_COMPUTE_BIT,
            };
            pass.family = (0..qcount)
                .find(|&i| qprops[i as usize].queueFlags & kinds == want)
                .ok_or("no compute queue family of that kind")?;

            let mut mprops: vk::VkPhysicalDeviceMemoryProperties = zeroed();
            // SAFETY: valid physical device and output struct.
            unsafe { (pass.vk.memory_types)(phys, &mut mprops) };
            let want =
                vk::VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT | vk::VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT;
            pass.mem_type = (0..mprops.memoryTypeCount)
                .find(|&i| mprops.memoryTypes[i as usize].propertyFlags & want == want)
                .ok_or("no host-visible VRAM memory type")?;

            let prio = 1.0f32;
            let mut qci: vk::VkDeviceQueueCreateInfo = headed();
            qci.queueFamilyIndex = pass.family;
            qci.queueCount = 1;
            qci.pQueuePriorities = &prio;
            let ext = vk::VK_KHR_COOPERATIVE_MATRIX_EXTENSION_NAME.as_ptr();
            let mut dci: vk::VkDeviceCreateInfo = headed();
            dci.queueCreateInfoCount = 1;
            dci.pQueueCreateInfos = &qci;
            dci.enabledExtensionCount = 1;
            dci.ppEnabledExtensionNames = &ext;
            // SAFETY: valid create info and output slot.
            ok(unsafe { (pass.vk.create_device)(phys, &dci, null(), &mut pass.dev) })?;
            // SAFETY: valid device and family index.
            unsafe { (pass.vk.device_queue)(pass.dev, pass.family, 0, &mut pass.queue) };
            Ok(pass)
        }

        fn buffer(&mut self, size: u64) -> Result<Buf, Fail> {
            let (vk, dev) = (&self.vk, self.dev);
            let mut bci: vk::VkBufferCreateInfo = headed();
            bci.size = size;
            bci.usage = vk::VK_BUFFER_USAGE_STORAGE_BUFFER_BIT;
            bci.sharingMode = vk::VK_SHARING_MODE_EXCLUSIVE;
            let (buf, mem) = self.bufs.push_mut((0, 0));
            // SAFETY: valid device and create info.
            ok(unsafe { (vk.create_buffer)(dev, &bci, null(), buf) })?;

            let mut req: vk::VkMemoryRequirements = zeroed();
            // SAFETY: valid device and live buffer.
            unsafe { (vk.buffer_needs)(dev, *buf, &mut req) };
            let mut mai: vk::VkMemoryAllocateInfo = headed();
            mai.allocationSize = req.size;
            mai.memoryTypeIndex = self.mem_type;
            let mut map = null_mut();
            // SAFETY: valid allocate info, then the memory it made, which the
            // host can see, bound to the buffer it was sized for.
            unsafe {
                ok((vk.allocate_memory)(dev, &mai, null(), mem))?;
                ok((vk.bind_buffer)(dev, *buf, *mem, 0))?;
                ok((vk.map_memory)(
                    dev,
                    *mem,
                    0,
                    vk::VK_WHOLE_SIZE,
                    0,
                    &mut map,
                ))?;
            }
            Ok(Buf {
                buf: *buf,
                map: map.cast(),
            })
        }

        fn pipeline_and_set(
            &mut self,
            bufs: [vk::VkBuffer; 3],
        ) -> Result<vk::VkDescriptorSet, Fail> {
            let (vk, dev) = (&self.vk, self.dev);
            let mut smi: vk::VkShaderModuleCreateInfo = headed();
            let code: Vec<u32> = (PASS_SPV.as_chunks().0.iter())
                .map(|&word| u32::from_le_bytes(word))
                .collect();
            smi.codeSize = PASS_SPV.len();
            smi.pCode = code.as_ptr();
            // SAFETY: valid create info, over code that outlives the call.
            ok(unsafe { (vk.create_shader)(dev, &smi, null(), &mut self.shader) })?;

            let bindings = [0, 1, 2].map(|binding| vk::VkDescriptorSetLayoutBinding {
                binding,
                descriptorType: vk::VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
                descriptorCount: 1,
                stageFlags: vk::VK_SHADER_STAGE_COMPUTE_BIT,
                pImmutableSamplers: null(),
            });
            let mut dsli: vk::VkDescriptorSetLayoutCreateInfo = headed();
            dsli.bindingCount = bindings.len() as u32;
            dsli.pBindings = bindings.as_ptr();
            // SAFETY: valid layout create info.
            ok(unsafe { (vk.create_set_layout)(dev, &dsli, null(), &mut self.dsl) })?;

            let push_range = vk::VkPushConstantRange {
                stageFlags: vk::VK_SHADER_STAGE_COMPUTE_BIT,
                offset: 0,
                size: 8,
            };
            let mut pli: vk::VkPipelineLayoutCreateInfo = headed();
            pli.setLayoutCount = 1;
            pli.pSetLayouts = &self.dsl;
            pli.pushConstantRangeCount = 1;
            pli.pPushConstantRanges = &push_range;
            // SAFETY: valid pipeline layout create info.
            ok(unsafe { (vk.create_layout)(dev, &pli, null(), &mut self.pl) })?;

            let mut cpi: vk::VkComputePipelineCreateInfo = headed();
            cpi.stage = headed();
            cpi.stage.stage = vk::VK_SHADER_STAGE_COMPUTE_BIT;
            cpi.stage.module = self.shader;
            cpi.stage.pName = c"main".as_ptr();
            cpi.layout = self.pl;
            // SAFETY: valid compute pipeline create info.
            ok(unsafe { (vk.create_pipelines)(dev, 0, 1, &cpi, null(), &mut self.pipe) })?;

            let psize = vk::VkDescriptorPoolSize {
                type_: vk::VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
                descriptorCount: 3,
            };
            let mut dpi: vk::VkDescriptorPoolCreateInfo = headed();
            dpi.maxSets = 1;
            dpi.poolSizeCount = 1;
            dpi.pPoolSizes = &psize;
            // SAFETY: valid descriptor pool create info.
            ok(unsafe { (vk.create_set_pool)(dev, &dpi, null(), &mut self.dpool) })?;

            let mut dai: vk::VkDescriptorSetAllocateInfo = headed();
            dai.descriptorPool = self.dpool;
            dai.descriptorSetCount = 1;
            dai.pSetLayouts = &self.dsl;
            let mut set = 0;
            // SAFETY: valid allocate info.
            ok(unsafe { (vk.allocate_sets)(dev, &dai, &mut set) })?;

            let infos = bufs.map(|buffer| vk::VkDescriptorBufferInfo {
                buffer,
                offset: 0,
                range: vk::VK_WHOLE_SIZE,
            });
            let mut write: vk::VkWriteDescriptorSet = headed();
            write.dstSet = set;
            write.descriptorCount = infos.len() as u32;
            write.descriptorType = vk::VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
            write.pBufferInfo = infos.as_ptr();
            // SAFETY: one write, which runs on over the bindings after its
            // first, all alike.
            unsafe { (vk.update_sets)(dev, 1, &write, 0, null()) };
            Ok(set)
        }

        fn dispatch_and_wait(
            &mut self,
            set: vk::VkDescriptorSet,
            shape: Shape,
        ) -> Result<Duration, Fail> {
            const COMPUTE: vk::VkPipelineBindPoint = vk::VK_PIPELINE_BIND_POINT_COMPUTE;
            let (vk, dev) = (&self.vk, self.dev);
            let mut cpool_i: vk::VkCommandPoolCreateInfo = headed();
            cpool_i.queueFamilyIndex = self.family;
            // SAFETY: valid command pool create info.
            ok(unsafe { (vk.create_pool)(dev, &cpool_i, null(), &mut self.cpool) })?;

            let mut cai: vk::VkCommandBufferAllocateInfo = headed();
            cai.commandPool = self.cpool;
            cai.level = vk::VK_COMMAND_BUFFER_LEVEL_PRIMARY;
            cai.commandBufferCount = 1;
            let mut cb = null_mut();
            // SAFETY: valid command buffer allocate info.
            ok(unsafe { (vk.allocate_buffers)(dev, &cai, &mut cb) })?;

            let push = [shape.k / 16, shape.n / 16];
            let push = push.as_ptr().cast();
            // SAFETY: valid command buffer recording sequence.
            unsafe {
                ok((vk.begin)(cb, &headed()))?;
                (vk.bind_pipeline)(cb, COMPUTE, self.pipe);
                (vk.bind_sets)(cb, COMPUTE, self.pl, 0, 1, &set, 0, null());
                (vk.push)(cb, self.pl, vk::VK_SHADER_STAGE_COMPUTE_BIT, 0, 8, push);
                (vk.dispatch)(cb, shape.m / 16, shape.n / 16, 1);
                ok((vk.end)(cb))?;
            }

            // SAFETY: valid fence create info.
            ok(unsafe { (vk.create_fence)(dev, &headed(), null(), &mut self.fence) })?;
            let mut si: vk::VkSubmitInfo = headed();
            si.commandBufferCount = 1;
            si.pCommandBuffers = &cb;
            let t0 = Instant::now();
            // SAFETY: valid queue, submit info, and unsignalled fence.
            ok(unsafe { (vk.submit)(self.queue, 1, &si, self.fence) })?;
            // SAFETY: valid device and live fence.
            ok(unsafe { (vk.wait)(dev, 1, &self.fence, 1, WAIT_NS) })?;
            Ok(t0.elapsed())
        }
    }

    fn check_output(y: &Buf, shape: Shape) -> Result<(), Fail> {
        let sums = Sums::new(shape.k);
        let mut bad = 0u64;
        let mut first: Option<Wrong> = None;
        for row in 0..shape.m {
            for col in 0..shape.n {
                let idx = (row * shape.n + col) as usize;
                // SAFETY: `y.map` spans `m * n * 4` bytes and GPU work has completed.
                let got = unsafe { y.map.cast::<i32>().add(idx).read_volatile() };
                let want = sums.at(row, col);
                if got != want {
                    bad += 1;
                    first.get_or_insert(Wrong {
                        row,
                        col,
                        got,
                        want,
                    });
                }
            }
        }
        if let Some(w) = first {
            return Err(format!(
                "post-recovery v_wmma pass: {bad} of {} sums wrong (first at ({},{}): got {}, want {})",
                u64::from(shape.m) * u64::from(shape.n),
                w.row,
                w.col,
                w.got,
                w.want,
            )
            .into());
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn closed_form_matches_direct_matmul() {
            let shape = Shape {
                m: 32,
                k: 128,
                n: 32,
            };
            let sums = Sums::new(shape.k);
            for row in 0..shape.m {
                for col in 0..shape.n {
                    let mut sum = 0i32;
                    for kk in 0..shape.k {
                        sum += i32::from(entry_w(row, kk)) * i32::from(entry_x(kk, col));
                    }
                    assert_eq!(sum, sums.at(row, col), "({row}, {col})");
                }
            }
            let page_w = |p: u32| -> Vec<i8> {
                (p * 4..(p + 1) * 4)
                    .flat_map(|r| (0..1024).map(move |kk| entry_w(r, kk)))
                    .collect()
            };
            assert_ne!(page_w(0), page_w(1));
            assert_ne!(page_w(0), page_w(2));
            let page_x = |p: u32| -> Vec<i8> {
                (p * 64..(p + 1) * 64)
                    .flat_map(|kk| (0..64).map(move |c| entry_x(kk, c)))
                    .collect()
            };
            assert_ne!(page_x(0), page_x(1));
            assert_ne!(page_x(0), page_x(2));
        }
    }
}
