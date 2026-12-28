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

use std::io::Read;
use std::mem::zeroed;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::ptr::{null_mut, read_volatile, write_volatile};
use std::time::{Duration, Instant};
use std::{fs, thread};

use stel_core::iface::{
    Blocks, Engine, IndirectBuffer, Interface, MAX_QUEUES, MemType, Memory, Queue,
};
use stel_core::mem::{BLOCK_SIZE, PAGE_SIZE};
use stel_core::pm4::{DmaCopy, MAX_IBS, Pm4Builder, QueueKind};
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
    ENODEV, ENOMEM, Ioctl, MAP_FAILED, MAP_SHARED, O_NONBLOCK, POLLIN, PROT_READ, PROT_WRITE,
    PollFd, SYNC_IOC_FILE_INFO, SyncFileInfo, Timespec, clock_gettime, close, ioctl_call,
    ioctl_call_retry, ioctl_info_query, ioctl_ledger, ioctl_raw, ioctl_retry, mmap, mprotect,
    munmap, poll, read, zeroed_info,
};
use stel_drm::{DrmCard, Version, find_stel_node, probe_version};

fn check(cond: bool, msg: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.to_string()) }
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

const GATE_WORD: usize = 4096;

fn submit_gated(card: &mut DrmCard, q: &Queue, gate: &Memory) -> Result<u64, String> {
    write_dwords(gate.cpu, GATE_WORD, &[0]);
    let mut buf = [0u32; 16];
    let mut b = Pm4Builder::new(&mut buf);
    b.wait_mem_geq(gate.va + GATE_WORD as u64, 1, !0)
        .map_err(|e| format!("gate ib: {e}"))?;
    write_dwords(gate.cpu, 0, b.dwords());
    card.flush_hdp().map_err(|e| format!("gate flush: {e}"))?;
    let ib = IndirectBuffer {
        va: gate.va,
        dwords: b.dwords().len() as u32,
    };
    card.submit(q, &[ib])
        .map_err(|e| format!("gated submit: {e}"))
}

fn open_gate(card: &mut DrmCard, gate: &Memory) -> Result<(), String> {
    write_dwords(gate.cpu, GATE_WORD, &[1]);
    card.flush_hdp()
        .map_err(|e| format!("gate open flush: {e}"))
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
    check(
        st == want,
        &format!("{what}: sync file state {st} after {dt:?}, want {want}"),
    )?;
    Ok(dt)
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

fn stage_open() -> Result<(), String> {
    let node = find_stel_node().ok_or("no stel drm node under /dev/dri")?;
    println!("open: found stel at {}", node.display());
    let mut card = DrmCard::open_path(&node).map_err(|e| format!("open: {e}"))?;
    let Version { name, major, minor } =
        probe_version(card.raw_fd()).map_err(|e| format!("ver: {e}"))?;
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
    check(
        !p.connectors.as_slice().is_empty(),
        "no connector read from the vbios",
    )?;
    check(p.vendor_id == 0x1002, "vendor_id != 0x1002")?;
    check(p.device_id == 0x7550, "device_id != 0x7550")?;
    check(p.gc.num_cu_total > 0, "num_cu_total == 0")?;

    let free0 = card.free_vram();
    check(free0 > 1024 * 1024 * 1024, "free_vram suspiciously low")?;

    let mem1 = card
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc1: {e}"))?;
    check(mem1.bytes == BLOCK_SIZE, "alloc1 size")?;
    let free1 = card.free_vram();
    check(
        free1 == free0 - BLOCK_SIZE,
        "free_vram did not drop by 1 block",
    )?;
    for off in (0..BLOCK_SIZE as usize).step_by(4096) {
        let w = read_dwords(mem1.cpu, off, 4);
        check(w == [0, 0, 0, 0], "fresh block not zeroed")?;
    }
    write_dwords(mem1.cpu, 0, &[0x5a5a_5a5a; 16]);
    write_dwords(mem1.cpu, BLOCK_SIZE as usize - 64, &[0xa5a5_a5a5; 16]);
    card.free(mem1).map_err(|e| format!("free1: {e}"))?;
    check(
        card.free_vram() == free0,
        "free_vram not restored after free1",
    )?;

    let mem2 = card
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc2: {e}"))?;
    let head = read_dwords(mem2.cpu, 0, 16);
    let tail = read_dwords(mem2.cpu, BLOCK_SIZE as usize - 64, 16);
    check(
        head.iter().all(|&w| w == 0),
        "reallocated block head not zeroed",
    )?;
    check(
        tail.iter().all(|&w| w == 0),
        "reallocated block tail not zeroed",
    )?;
    card.free(mem2).map_err(|e| format!("free2: {e}"))?;
    println!(
        "open: alloc/zero/free ok (free_vram={} MiB)",
        free0 / (1024 * 1024)
    );

    let contig = card
        .alloc(2 * BLOCK_SIZE, Blocks::Adjacent, MemType::Nc)
        .map_err(|e| format!("alloc contig: {e}"))?;
    check(contig.bytes == 2 * BLOCK_SIZE, "contig bytes")?;
    card.free(contig).map_err(|e| format!("free contig: {e}"))?;

    let q = card
        .create_queue(Engine::Graphics)
        .map_err(|e| format!("create_queue: {e}"))?;
    check(q.completed() == 0, "fresh queue completed != 0")?;
    card.flush_hdp().map_err(|e| format!("flush_hdp: {e}"))?;

    let t0 = Instant::now();
    let seq1 = card
        .submit(&q, &[])
        .map_err(|e| format!("empty submit: {e}"))?;
    // An empty submission takes one preamble unit and one fence unit.
    check(seq1 == 2, "first seq != 2")?;
    let reached = card
        .wait_ioctl(&q, seq1, 2_000_000_000)
        .map_err(|e| format!("wait_ioctl 1: {e}"))?;
    let dt1 = t0.elapsed();
    check(reached, "empty submit timed out (interrupt missing?)")?;
    check(q.completed() >= seq1, "fence mmap did not advance")?;
    println!("open: empty submit+wait_ioctl seq={seq1} ok in {:?}", dt1);

    let buf = card
        .alloc(2 * BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc 2blk: {e}"))?;
    let ib_off = 0usize;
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
    let mut pm4_buf = [0u32; 64];
    let mut b = Pm4Builder::new(&mut pm4_buf);
    b.write_data(buf.va + dst_off as u64, &magic, true)
        .map_err(|e| format!("write_data build: {e}"))?;
    let ib_dwords = b.dwords();
    write_dwords(buf.cpu, ib_off, ib_dwords);
    card.flush_hdp().map_err(|e| format!("flush_hdp ib: {e}"))?;

    let t0 = Instant::now();
    let seq2 = card
        .submit(
            &q,
            &[IndirectBuffer {
                va: buf.va + ib_off as u64,
                dwords: ib_dwords.len() as u32,
            }],
        )
        .map_err(|e| format!("submit write_data: {e}"))?;
    let reached = card
        .wait_ioctl(&q, seq2, 2_000_000_000)
        .map_err(|e| format!("wait_ioctl 2: {e}"))?;
    let dt2 = t0.elapsed();
    check(reached, "WRITE_DATA submit timed out")?;
    let got = read_dwords(buf.cpu, dst_off, magic.len());
    check(
        got == magic,
        &format!("WRITE_DATA mismatch: got {got:#x?} want {magic:#x?}"),
    )?;
    println!("open: PM4 WRITE_DATA across 2 MiB seam landed in {:?}", dt2);

    let fill_off = BLOCK_SIZE as usize - 4096;
    let copy_off = BLOCK_SIZE as usize + 4096;
    let mut pm4_buf = [0u32; 64];
    let mut b = Pm4Builder::new(&mut pm4_buf);
    b.dma_data(buf.va + fill_off as u64, 0x3344_5566, 8192, true, true)
        .map_err(|e| format!("dma fill: {e}"))?;
    b.dma_data(
        buf.va + copy_off as u64,
        buf.va + fill_off as u64,
        8192,
        false,
        true,
    )
    .map_err(|e| format!("dma copy: {e}"))?;
    let ib_dwords = b.dwords();
    write_dwords(buf.cpu, ib_off, ib_dwords);
    card.flush_hdp()
        .map_err(|e| format!("flush_hdp dma: {e}"))?;

    let seq3 = card
        .submit(
            &q,
            &[IndirectBuffer {
                va: buf.va + ib_off as u64,
                dwords: ib_dwords.len() as u32,
            }],
        )
        .map_err(|e| format!("submit dma: {e}"))?;
    check(
        card.wait_ioctl(&q, seq3, 2_000_000_000)
            .map_err(|e| format!("wait_ioctl 3: {e}"))?,
        "DMA_DATA timed out",
    )?;
    let copied_head = read_dwords(buf.cpu, copy_off, 4);
    let copied_tail = read_dwords(buf.cpu, copy_off + 8192 - 16, 4);
    check(copied_head == [0x3344_5566; 4], "DMA copy head mismatch")?;
    check(copied_tail == [0x3344_5566; 4], "DMA copy tail mismatch")?;
    println!("open: CP DMA fill+copy across 2 MiB seam ok");

    let cq = card
        .create_queue(Engine::Compute)
        .map_err(|e| format!("create_queue compute: {e}"))?;
    check(cq.completed() == 0, "fresh compute queue completed != 0")?;
    let cseq = card
        .submit(&cq, &[])
        .map_err(|e| format!("compute empty submit: {e}"))?;
    check(
        card.wait_ioctl(&cq, cseq, 2_000_000_000)
            .map_err(|e| format!("compute wait_ioctl: {e}"))?,
        "compute empty submit timed out (MEC interrupt missing?)",
    )?;
    card.destroy_queue(cq)
        .map_err(|e| format!("destroy compute queue: {e}"))?;
    println!("open: compute queue empty submit+wait_ioctl ok");

    let t0 = Instant::now();
    let mut last_seq = seq3;
    for _ in 0..1400 {
        last_seq = card
            .submit(&q, &[])
            .map_err(|e| format!("burst submit: {e}"))?;
    }
    check(
        card.wait_ioctl(&q, last_seq, 5_000_000_000)
            .map_err(|e| format!("burst wait: {e}"))?,
        "burst wait timed out",
    )?;
    println!(
        "open: 1400-submit ring wraparound (seq={last_seq}) ok in {:?}",
        t0.elapsed()
    );

    let mut card_b = DrmCard::open_path(&node).map_err(|e| format!("open B: {e}"))?;
    let shared_a = card
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc shared: {e}"))?;
    write_dwords(shared_a.cpu, 0, &[0x1111_2222, 0x3333_4444]);
    let dmabuf_fd = card.share(&shared_a).map_err(|e| format!("share: {e}"))?;
    let shared_b = card_b
        .accept(dmabuf_fd)
        .map_err(|e| format!("accept: {e}"))?;

    let seen_b = read_dwords(shared_b.cpu, 0, 2);
    check(
        seen_b == [0x1111_2222, 0x3333_4444],
        "B did not see A's CPU write",
    )?;

    let qb = card_b
        .create_queue(Engine::Graphics)
        .map_err(|e| format!("create_queue B: {e}"))?;
    let ib_b = card_b
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc ib_b: {e}"))?;
    let mut pm4_buf = [0u32; 32];
    let mut b = Pm4Builder::new(&mut pm4_buf);
    b.write_data(shared_b.va + 64, &[0xfeed_face, 0xbaad_f00d], true)
        .map_err(|e| format!("write_data B: {e}"))?;
    write_dwords(ib_b.cpu, 0, b.dwords());
    card_b.flush_hdp().map_err(|e| format!("flush B: {e}"))?;
    let seq_b = card_b
        .submit(
            &qb,
            &[IndirectBuffer {
                va: ib_b.va,
                dwords: b.dwords().len() as u32,
            }],
        )
        .map_err(|e| format!("submit B: {e}"))?;
    check(
        card_b
            .wait_ioctl(&qb, seq_b, 2_000_000_000)
            .map_err(|e| format!("wait B: {e}"))?,
        "B submit timed out",
    )?;
    let seen_a = read_dwords(shared_a.cpu, 64, 2);
    check(
        seen_a == [0xfeed_face, 0xbaad_f00d],
        "A did not see B's GPU write",
    )?;

    // A accepting its own share gets the handle it holds, so freeing that
    // must leave the handle to the first, which then frees cleanly.
    let own_fd = card
        .share(&shared_a)
        .map_err(|e| format!("share own: {e}"))?;
    let own = card
        .accept(own_fd)
        .map_err(|e| format!("accept own: {e}"))?;
    check(
        own.handle == shared_a.handle,
        "own share came back as another handle",
    )?;
    card.free(own).map_err(|e| format!("free own: {e}"))?;

    let again = card
        .share(&shared_a)
        .map_err(|e| format!("share again: {e}"))?;
    let was = shared_b.va;
    card_b
        .free(shared_b)
        .map_err(|e| format!("close shared_b: {e}"))?;
    // Takes the address, had the map been given up.
    let between = card_b
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc between: {e}"))?;
    let shared_b = card_b
        .accept(again)
        .map_err(|e| format!("accept again: {e}"))?;
    check(
        shared_b.va == was,
        "a buffer closed and accepted again moved",
    )?;

    card.free(shared_a)
        .map_err(|e| format!("free shared_a: {e}"))?;
    let still_b = read_dwords(shared_b.cpu, 64, 2);
    check(
        still_b == [0xfeed_face, 0xbaad_f00d],
        "B lost data after A freed handle",
    )?;
    card_b
        .destroy_queue(qb)
        .map_err(|e| format!("destroy qb: {e}"))?;
    card_b.free(ib_b).map_err(|e| format!("free ib_b: {e}"))?;
    card_b
        .free(shared_b)
        .map_err(|e| format!("free shared_b: {e}"))?;
    let after = card_b
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc after: {e}"))?;
    check(after.va == was, "a buffer that is gone kept its place")?;
    for mem in [between, after] {
        card_b
            .free(mem)
            .map_err(|e| format!("free beside shared_b: {e}"))?;
    }
    drop(card_b);
    println!("open: two opens + PRIME share/accept + cross-open GPU write ok");

    touch_by_the_block(&mut card)?;
    println!("open: memory maps as touched, a block a fault, past a hole too");

    // 8. A sync file for a submission the gpu holds stays pending until the
    // cpu lets it go, then signals clean from the interrupt; one for a
    // number already reached is signalled when made.
    let gate = card
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)
        .map_err(|e| format!("alloc gate: {e}"))?;
    let reached = q.completed();
    check(reached > 0, "nothing reached before the gated submit")?;
    let held = submit_gated(&mut card, &q, &gate)?;
    let done = sync_file(&mut card, &q, reached)?;
    check(
        file_status(&done)? == 1,
        "sync file for a reached number not signalled",
    )?;
    let f = sync_file(&mut card, &q, held)?;
    check(file_status(&f)? == 0, "held sync file not pending")?;
    thread::sleep(Duration::from_millis(200));
    check(
        file_status(&f)? == 0,
        "held sync file signalled before its gate opened",
    )?;
    open_gate(&mut card, &gate)?;
    let dt = settles(&f, 1, Duration::from_secs(2), "released")?;
    println!("open: held sync file pending, then signalled {dt:?} after its gate opened");
    card.free(gate).map_err(|e| format!("free gate: {e}"))?;

    card.destroy_queue(q)
        .map_err(|e| format!("destroy q: {e}"))?;
    card.free(buf).map_err(|e| format!("free buf: {e}"))?;
    check(
        card.free_vram() == free0,
        "vram leaked at end of open stage",
    )?;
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

fn stage_hostile() -> Result<(), String> {
    let node = find_stel_node().ok_or("no stel drm node under /dev/dri")?;
    let mut card = DrmCard::open_path(&node).map_err(|e| format!("open: {e}"))?;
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
        ioctl_call(fd, &mut qc).map_err(|e| format!("qcreate raw: {e}"))?;
        let off = qc.fence_offset as i64;

        // SAFETY: `fd` is open and `off` is the fence page offset; expected to fail.
        let p = unsafe {
            mmap(
                null_mut(),
                PAGE_SIZE as usize,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                fd,
                off,
            )
        };
        check(
            p == MAP_FAILED,
            "writable mmap of fence page unexpectedly succeeded",
        )?;

        // SAFETY: `fd` is open and `off` is the fence page offset; expected to fail.
        let p = unsafe {
            mmap(
                null_mut(),
                2 * PAGE_SIZE as usize,
                PROT_READ,
                MAP_SHARED,
                fd,
                off,
            )
        };
        check(
            p == MAP_FAILED,
            "2-page mmap of fence page unexpectedly succeeded",
        )?;

        // RO mmap succeeds, mprotect RW MUST fail (VM_MAYWRITE cleared).
        // SAFETY: `fd` is open and `off` is the valid fence page offset.
        let p = unsafe {
            mmap(
                null_mut(),
                PAGE_SIZE as usize,
                PROT_READ,
                MAP_SHARED,
                fd,
                off,
            )
        };
        check(p != MAP_FAILED, "RO mmap of fence page failed")?;
        // SAFETY: `p` is the live one-page mapping from `mmap` above.
        let mp = unsafe { mprotect(p, PAGE_SIZE as usize, PROT_READ | PROT_WRITE) };
        check(mp != 0, "mprotect RW on fence page unexpectedly succeeded")?;
        // SAFETY: `p` is the live one-page mapping from `mmap` above and is not used after.
        unsafe { munmap(p, PAGE_SIZE as usize) };

        let mut qd = QueueDestroy::zeroed();
        qd.id = qc.id;
        ioctl_call(fd, &mut qd).map_err(|e| format!("qdestroy 1: {e}"))?;
        expect_ioctl_err::<QueueDestroy>(fd, EINVAL, "double qdestroy", |r| r.id = qc.id)?;

        // SAFETY: `fd` is open and `off` is the revoked fence offset; expected to fail.
        let p = unsafe {
            mmap(
                null_mut(),
                PAGE_SIZE as usize,
                PROT_READ,
                MAP_SHARED,
                fd,
                off,
            )
        };
        check(
            p == MAP_FAILED,
            "mmap of revoked fence page unexpectedly succeeded",
        )?;

        let mut al = Alloc::zeroed();
        al.bytes = BLOCK_SIZE;
        ioctl_call(fd, &mut al).map_err(|e| format!("alloc raw: {e}"))?;
        // SAFETY: `fd` is open and `al.out.map_offset` is a live BO offset; expected to fail.
        let p = unsafe {
            mmap(
                null_mut(),
                PAGE_SIZE as usize,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                fd,
                al.out.map_offset as i64,
            )
        };
        check(
            p == MAP_FAILED,
            "partial-size mmap of BO unexpectedly succeeded",
        )?;

        let mem = stel_core::iface::Memory {
            va: al.out.va,
            bytes: al.out.bytes,
            cpu: null_mut(),
            handle: al.out.handle as u64,
            kind: stel_core::iface::MemoryKind::Vram,
        };
        let dmabuf_fd = card
            .share(&mem)
            .map_err(|e| format!("share for mmap check: {e}"))?;
        // SAFETY: `dmabuf_fd` is an open exported dma-buf fd; expected to fail.
        let p = unsafe {
            mmap(
                null_mut(),
                BLOCK_SIZE as usize,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                dmabuf_fd as i32,
                0,
            )
        };
        check(
            p == MAP_FAILED,
            "mmap on exported dma-buf fd unexpectedly succeeded",
        )?;
        // SAFETY: `dmabuf_fd` is owned here and not used after.
        unsafe { close(dmabuf_fd as i32) };
        let mut gc = DrmGemClose {
            handle: al.out.handle,
            pad: 0,
        };
        ioctl_call(fd, &mut gc).map_err(|e| format!("gem close: {e}"))?;
    }
    println!("hostile: mmap hardening (fence RO/mprotect/revoke, BO size, dma-buf) ok");

    {
        let mut qs = Vec::new();
        for i in 0..MAX_QUEUES {
            qs.push(
                card.create_queue(Engine::Graphics)
                    .map_err(|e| format!("q {i}: {e}"))?,
            );
        }
        expect_ioctl_err::<QueueCreate>(fd, EBUSY, "9th queue", |_| {})?;
        for q in qs {
            card.destroy_queue(q)
                .map_err(|e| format!("destroy q: {e}"))?;
        }
        let q = card
            .create_queue(Engine::Graphics)
            .map_err(|e| format!("recreate q: {e}"))?;
        let seq = card.submit(&q, &[]).map_err(|e| format!("resubmit: {e}"))?;
        check(
            card.wait_ioctl(&q, seq, 2_000_000_000)
                .map_err(|e| format!("rewait: {e}"))?,
            "rewait",
        )?;
        check(
            card.wait_ioctl(&q, seq, 0)
                .map_err(|e| format!("wait0 hit: {e}"))?,
            "wait0 hit",
        )?;
        // A number not yet submitted is refused, as for a sync file: no
        // submission would ever reach it.
        for ahead in [seq + 1, u64::MAX] {
            expect_ioctl_err::<Wait>(fd, EINVAL, "wait for a number not submitted", |w| {
                w.id = q.id;
                w.value = ahead;
            })?;
        }
        check(
            card.wait_ioctl(&q, seq, u64::MAX)
                .map_err(|e| format!("waitMAX hit: {e}"))?,
            "waitMAX hit",
        )?;
        card.destroy_queue(q)
            .map_err(|e| format!("destroy q2: {e}"))?;
    }
    println!("hostile: queue slot limit/reuse, wait edges and unsubmitted waits refused ok");

    // 5. Sync files. A number not yet submitted is refused, since nothing
    // would reach it and a sync file must signal; so are a bogus queue and a
    // filled output. One pending ends with ECANCELED once its queue is
    // destroyed, or its open closes.
    {
        expect_ioctl_err::<SyncFile>(fd, EINVAL, "sync file fd", |r| r.fd = 1)?;
        expect_ioctl_err::<SyncFile>(fd, EINVAL, "sync file bogus id", |r| r.id = 99)?;
        let q = card
            .create_queue(Engine::Graphics)
            .map_err(|e| format!("q for sync: {e}"))?;
        let seq = card.submit(&q, &[]).map_err(|e| format!("sync sub: {e}"))?;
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
        card.destroy_queue(q)
            .map_err(|e| format!("destroy sync q: {e}"))?;
    }
    println!("hostile: sync files refuse unsubmitted numbers, bogus queues and filled outputs");

    crowd_out(&node)?;
    println!("hostile: objects an open closed cannot crowd it out of its space");

    for i in 0..100 {
        let mut c = DrmCard::open_path(&node).map_err(|e| format!("churn open {i}: {e}"))?;
        let _m = c
            .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
            .map_err(|e| format!("churn alloc {i}: {e}"))?;
        let q = c
            .create_queue(Engine::Graphics)
            .map_err(|e| format!("churn q {i}: {e}"))?;
        let s = c
            .submit(&q, &[])
            .map_err(|e| format!("churn sub {i}: {e}"))?;
        check(
            c.wait(&q, s, 2_000_000_000)
                .map_err(|e| format!("churn wait {i}: {e}"))?,
            "churn wait",
        )?;
        // Deliberately drop without calling free/destroy_queue to test stel_release + postclose cleanup!
    }
    println!("hostile: 100 open/submit/implicit-close cycles ok");

    // 7. An open closing while the gpu holds its queue: its pending sync
    // file must end with an error at once. A pending point means a busy
    // queue, since only submitted numbers are taken, and mes cannot yet
    // remove a queue held in a wait: that fails, and the card resets, so
    // the error is EIO, or ECANCELED once mes can. Last, as it resets.
    {
        let mut c = DrmCard::open_path(&node).map_err(|e| format!("open C: {e}"))?;
        let gate = c
            .alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)
            .map_err(|e| format!("alloc gate C: {e}"))?;
        let q = c
            .create_queue(Engine::Graphics)
            .map_err(|e| format!("q C: {e}"))?;
        let held = submit_gated(&mut c, &q, &gate)?;
        let g = sync_file(&mut c, &q, held)?;
        check(file_status(&g)? == 0, "held sync file not pending")?;
        // The view alone goes, so closing the file ends the queue first and
        // the block, still mapped for the gpu, after it.
        // SAFETY: `gate.cpu` is the live `gate.bytes` mapping and is not touched after.
        unsafe { munmap(gate.cpu.cast(), gate.bytes as usize) };
        drop(c);
        let (st, dc) = file_settle(&g, Duration::from_secs(1))?;
        check(
            st == -ECANCELED || st == -EIO,
            &format!("open closed: sync file state {st} after {dc:?}"),
        )?;
        println!("hostile: held sync file ended {st} in {dc:?} as its open closed");
        recovered(&node)?;
    }

    println!("hostile: ALL CHECKS PASSED");
    Ok(())
}

fn stage_unplug(pci: &str) -> Result<(), String> {
    let node = find_stel_node().ok_or("no stel drm node under /dev/dri")?;
    let mut card = DrmCard::open_path(&node).map_err(|e| format!("open: {e}"))?;
    let bo = card
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc: {e}"))?;
    let q = card
        .create_queue(Engine::Graphics)
        .map_err(|e| format!("q: {e}"))?;
    let seq = card.submit(&q, &[]).map_err(|e| format!("sub: {e}"))?;
    check(
        card.wait_ioctl(&q, seq, 2_000_000_000)
            .map_err(|e| format!("w1: {e}"))?,
        "w1",
    )?;

    let gate = card
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)
        .map_err(|e| format!("alloc gate: {e}"))?;
    let held = submit_gated(&mut card, &q, &gate)?;
    let f = sync_file(&mut card, &q, held)?;
    check(file_status(&f)? == 0, "held sync file not pending")?;

    let fd = card.raw_fd();
    let qid = q.id;
    let t0 = Instant::now();
    let waiter = thread::spawn(move || {
        let mut w = Wait::zeroed();
        w.id = qid;
        w.value = held;
        w.timeout_ns = 10_000_000_000;
        let r = ioctl_call(fd, &mut w);
        (r, t0.elapsed())
    });

    thread::sleep(Duration::from_millis(100));
    let unbind_path = Path::new("/sys/bus/pci/drivers/stel/unbind");
    std::fs::write(unbind_path, pci).map_err(|e| format!("unbind {pci}: {e}"))?;

    let (res, dt) = waiter.join().map_err(|_| "waiter panicked")?;
    println!("unplug: waiter returned {res:?} in {dt:?}");
    check(
        res == Err(ENODEV),
        &format!("unplug waiter got {res:?}, want Err(ENODEV={ENODEV})"),
    )?;
    check(
        dt < Duration::from_secs(2),
        &format!("unplug waiter took too long: {dt:?}"),
    )?;
    let df = settles(&f, -ENODEV, Duration::from_secs(2), "unplugged")?;
    println!("unplug: held sync file ended ENODEV in {df:?}");

    let mut f = FlushHdp::zeroed();
    let r = ioctl_call(fd, &mut f);
    check(
        r == Err(ENODEV),
        &format!("post-unplug ioctl got {r:?}, want ENODEV"),
    )?;

    println!(
        "unplug: freeing after the unplug returned ({:?}, {:?}, {:?})",
        card.free(bo),
        card.free(gate),
        card.destroy_queue(q)
    );
    drop(card);

    let bind_path = Path::new("/sys/bus/pci/drivers/stel/bind");
    std::fs::write(bind_path, pci).map_err(|e| format!("rebind {pci}: {e}"))?;
    let mut card2 = DrmCard::open().map_err(|e| format!("reopen after rebind: {e}"))?;
    let q2 = card2
        .create_queue(Engine::Graphics)
        .map_err(|e| format!("rebind q: {e}"))?;
    let s2 = card2
        .submit(&q2, &[])
        .map_err(|e| format!("rebind sub: {e}"))?;
    check(
        card2
            .wait_ioctl(&q2, s2, 2_000_000_000)
            .map_err(|e| format!("rebind wait: {e}"))?,
        "rebind wait",
    )?;
    card2
        .destroy_queue(q2)
        .map_err(|e| format!("rebind dq: {e}"))?;
    println!("unplug: ALL CHECKS PASSED (unbind woke waiter in {dt:?}, rebind works)");
    Ok(())
}

fn stage_fault() -> Result<(), String> {
    let node = find_stel_node().ok_or("no stel drm node under /dev/dri")?;
    let mut a = DrmCard::open_path(&node).map_err(|e| format!("open A: {e}"))?;
    let mut b = DrmCard::open_path(&node).map_err(|e| format!("open B: {e}"))?;
    let bo_a = a
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc A: {e}"))?;
    write_dwords(bo_a.cpu, 0, &[0x1234_5678]);
    // Create B's queue first so it claims slot 0, which post-recovery open C
    // reuses below.
    let qb = b
        .create_queue(Engine::Graphics)
        .map_err(|e| format!("qB: {e}"))?;
    let qa = a
        .create_queue(Engine::Graphics)
        .map_err(|e| format!("qA: {e}"))?;

    let sb0 = b
        .submit(&qb, &[])
        .map_err(|e| format!("B pre-fault sub: {e}"))?;
    check(
        b.wait_ioctl(&qb, sb0, 2_000_000_000)
            .map_err(|e| format!("B pre-fault wait: {e}"))?,
        "B pre-fault",
    )?;
    println!("fault: B baseline ok");

    // Submit an IB at unmapped VA 0x7000_0000 on A, held behind a gate so
    // sync files for it and for B's own held work are pending before it
    // faults: the fault must end both with EIO.
    let gate_a = a
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)
        .map_err(|e| format!("alloc gate A: {e}"))?;
    let gate_b = b
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)
        .map_err(|e| format!("alloc gate B: {e}"))?;
    submit_gated(&mut a, &qa, &gate_a)?;
    let sa = a
        .submit(
            &qa,
            &[IndirectBuffer {
                va: 0x7000_0000,
                dwords: 4,
            }],
        )
        .map_err(|e| format!("A fault submit: {e}"))?;
    let held_b = submit_gated(&mut b, &qb, &gate_b)?;
    let fa = sync_file(&mut a, &qa, sa)?;
    let fb = sync_file(&mut b, &qb, held_b)?;
    check(
        file_status(&fa)? == 0 && file_status(&fb)? == 0,
        "held sync files not pending before the fault",
    )?;
    let t0 = Instant::now();
    open_gate(&mut a, &gate_a)?;
    let ra = a.wait_ioctl(&qa, sa, 5_000_000_000);
    let dt_a = t0.elapsed();
    println!("fault: A wait returned {ra:?} in {dt_a:?}");
    check(
        matches!(ra, Err(e) if e.kind == stel_core::error::ErrorKind::Lost),
        &format!("A wait did not fail with Lost: {ra:?}"),
    )?;
    check(
        dt_a < Duration::from_secs(1),
        &format!("A wait did not wake immediately on VM fault IRQ: {dt_a:?}"),
    )?;
    let da = settles(&fa, -EIO, Duration::from_secs(1), "faulting submission")?;
    let db = settles(&fb, -EIO, Duration::from_secs(1), "other open's held work")?;
    println!("fault: sync files ended EIO, A's in {da:?}, B's in {db:?}");

    let sb1 = b.submit(&qb, &[]);
    println!("fault: B post-fault submit returned {sb1:?}");
    check(
        matches!(sb1, Err(e) if e.kind == stel_core::error::ErrorKind::Lost),
        &format!("B post-fault submit did not fail with Lost: {sb1:?}"),
    )?;

    println!(
        "fault: freeing A after the fault returned ({:?}, {:?}, {:?})",
        a.free(bo_a),
        a.free(gate_a),
        a.destroy_queue(qa),
    );
    drop(a);
    println!("fault: pre-reset open A closed cleanly; holding B across recovery");

    let mut c = recovered(&node)?;
    let bo_c = c
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("C alloc: {e}"))?;
    check(
        read_dwords(bo_c.cpu, 0, 4) == [0; 4],
        "post-reset block not zeroed",
    )?;
    let qc = c
        .create_queue(Engine::Graphics)
        .map_err(|e| format!("C q: {e}"))?;
    let magic = [0xdead_beef, 0xcafe_babe, 0xfeed_face, 0x1337_c0de];
    let mut pm4_buf = [0u32; 32];
    let mut pb = Pm4Builder::new(&mut pm4_buf);
    pb.write_data(bo_c.va + 256, &magic, true)
        .map_err(|e| format!("C write_data: {e}"))?;
    write_dwords(bo_c.cpu, 0, pb.dwords());
    c.flush_hdp().map_err(|e| format!("C flush: {e}"))?;
    let t1 = Instant::now();
    let sc = c
        .submit(
            &qc,
            &[IndirectBuffer {
                va: bo_c.va,
                dwords: pb.dwords().len() as u32,
            }],
        )
        .map_err(|e| format!("C submit: {e}"))?;
    check(
        c.wait_ioctl(&qc, sc, 2_000_000_000)
            .map_err(|e| format!("C wait: {e}"))?,
        "C wait timed out",
    )?;
    let got = read_dwords(bo_c.cpu, 256, magic.len());
    check(got == magic, &format!("C readback mismatch: {got:#x?}"))?;
    println!(
        "fault: post-recovery open C PM4 WRITE_DATA landed in {:?}",
        t1.elapsed()
    );

    // Even after recovery and slot reuse by C, pre-reset open B must still
    // be refused on submit and HDP flush.
    let sb2 = b.submit(&qb, &[]);
    check(
        matches!(sb2, Err(e) if e.kind == stel_core::error::ErrorKind::Lost),
        &format!("B post-recovery submit did not fail with Lost: {sb2:?}"),
    )?;
    let fb2 = b.flush_hdp();
    check(
        matches!(fb2, Err(e) if e.kind == stel_core::error::ErrorKind::Lost),
        &format!("B post-recovery flush_hdp did not fail with Lost: {fb2:?}"),
    )?;
    println!(
        "fault: pre-reset open B still refused after recovery (submit={sb2:?}, flush={fb2:?}); freeing ({:?}, {:?})",
        b.free(gate_b),
        b.destroy_queue(qb),
    );
    drop(b);

    c.destroy_queue(qc)
        .map_err(|e| format!("C destroy q: {e}"))?;
    c.free(bo_c).map_err(|e| format!("C free: {e}"))?;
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
        "fault: post-recovery v_wmma pass (4096x1024x64, 262144 sums) checked clean in {dt_pass:?}"
    );
    println!("fault: AUTOMATIC MODE1 RECOVERY PASSED");
    Ok(())
}

/// Work that moves, however slowly, is never judged hung: two gated
/// submissions, each opened after 1.5 s, keep a queue busy for 3 s. Work
/// held in a wait no one opens is, two to three seconds on: its waiter and
/// its sync file end with an error, and the card comes back from a reset.
fn stage_hang() -> Result<(), String> {
    let node = find_stel_node().ok_or("no stel drm node under /dev/dri")?;
    let mut a = DrmCard::open_path(&node).map_err(|e| format!("open A: {e}"))?;
    let gate = a
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Uc)
        .map_err(|e| format!("alloc gate: {e}"))?;
    let q = a
        .create_queue(Engine::Graphics)
        .map_err(|e| format!("q: {e}"))?;

    let t0 = Instant::now();
    let mut last = 0;
    for _ in 0..2 {
        last = submit_gated(&mut a, &q, &gate)?;
        thread::sleep(Duration::from_millis(1500));
        open_gate(&mut a, &gate)?;
        check(
            a.wait_ioctl(&q, last, 2_000_000_000)
                .map_err(|e| format!("slow work wait: {e}"))?,
            "slow work did not finish once its gate opened",
        )?;
    }
    println!("hang: work that moved for {:?} stood", t0.elapsed());

    let held = submit_gated(&mut a, &q, &gate)?;
    check(held > last, "held work numbered after the slow work")?;
    let f = sync_file(&mut a, &q, held)?;
    let (fd, qid) = (a.raw_fd(), q.id);
    let t1 = Instant::now();
    let waiter = thread::spawn(move || {
        let mut w = Wait::zeroed();
        w.id = qid;
        w.value = held;
        w.timeout_ns = 10_000_000_000;
        let r = ioctl_call(fd, &mut w);
        (r, t1.elapsed())
    });
    let (st, dt) = file_settle(&f, Duration::from_secs(5))?;
    let (res, dw) = waiter.join().map_err(|_| "waiter panicked")?;
    println!("hang: held work's sync file ended {st} in {dt:?}, its waiter {res:?} in {dw:?}");
    check(
        st == -EIO,
        &format!("held work's sync file ended {st}, want EIO"),
    )?;
    check(
        res == Err(EIO),
        &format!("held work's waiter got {res:?}, want EIO"),
    )?;
    check(
        dt >= Duration::from_secs(2) && dt < Duration::from_millis(3500),
        &format!("held work judged hung after {dt:?}, want 2 to 3.5 s"),
    )?;
    drop(a);

    let mut c = recovered(&node)?;
    let qc = c
        .create_queue(Engine::Graphics)
        .map_err(|e| format!("C q: {e}"))?;
    let sc = c.submit(&qc, &[]).map_err(|e| format!("C submit: {e}"))?;
    check(
        c.wait_ioctl(&qc, sc, 2_000_000_000)
            .map_err(|e| format!("C wait: {e}"))?,
        "C wait timed out",
    )?;
    c.destroy_queue(qc)
        .map_err(|e| format!("C destroy q: {e}"))?;
    println!("hang: RECOVERED FROM A HUNG QUEUE");
    Ok(())
}

fn stage_video() -> Result<(), String> {
    let node = find_stel_node().ok_or("no stel drm node under /dev/dri")?;
    let mut a = DrmCard::open_path(&node).map_err(|e| format!("open: {e}"))?;
    let free0 = a.free_vram();
    let qa = a
        .create_queue(Engine::Video)
        .map_err(|e| format!("video queue: {e}"))?;

    let t0 = Instant::now();
    for _ in 0..2000 {
        let seq = a.submit(&qa, &[]).map_err(|e| format!("submit: {e}"))?;
        check(
            a.wait_ioctl(&qa, seq, 1_000_000_000)
                .map_err(|e| format!("wait: {e}"))?,
            &format!("video job {seq} never finished"),
        )?;
    }
    println!("video: 2000 jobs, each waited for, in {:?}", t0.elapsed());

    let mut b = DrmCard::open_path(&node).map_err(|e| format!("open b: {e}"))?;
    let qb = b
        .create_queue(Engine::Video)
        .map_err(|e| format!("video queue b: {e}"))?;
    let t1 = Instant::now();
    let (mut sa, mut sb) = (0, 0);
    for _ in 0..1000 {
        sa = a.submit(&qa, &[]).map_err(|e| format!("submit a: {e}"))?;
        sb = b.submit(&qb, &[]).map_err(|e| format!("submit b: {e}"))?;
    }
    let waited = a
        .wait_ioctl(&qa, sa, 2_000_000_000)
        .map_err(|e| format!("wait a: {e}"))?
        && b.wait_ioctl(&qb, sb, 2_000_000_000)
            .map_err(|e| format!("wait b: {e}"))?;
    check(waited, "back to back jobs never finished")?;
    check(
        (qa.completed(), qb.completed()) == (sa, sb),
        "a fence word past its last job",
    )?;
    println!(
        "video: 1000 jobs from each of two opens, back to back, in {:?}",
        t1.elapsed()
    );

    let reached = sync_file(&mut a, &qa, sa)?;
    check(
        file_status(&reached)? == 1,
        "a sync file for a video point reached is not signalled",
    )?;
    let mut last = sa;
    for _ in 0..50 {
        last = a.submit(&qa, &[]).map_err(|e| format!("submit: {e}"))?;
    }
    let f = sync_file(&mut a, &qa, last)?;
    let pending = file_status(&f)?;
    let dt = settles(&f, 1, Duration::from_secs(2), "video point")?;
    check(
        a.sync_file(&qa, last + 1).is_err() && a.wait_ioctl(&qa, last + 1, 0).is_err(),
        "a video number not yet submitted is waited for",
    )?;
    println!("video: a sync file 50 jobs ahead, made {pending}, signalled in {dt:?}");

    for _ in 0..2 {
        sb = b.submit(&qb, &[]).map_err(|e| format!("submit b: {e}"))?;
    }
    for _ in 0..2 {
        last = a.submit(&qa, &[]).map_err(|e| format!("submit a: {e}"))?;
    }
    let f = sync_file(&mut a, &qa, last)?;
    a.destroy_queue(qa).map_err(|e| format!("destroy a: {e}"))?;
    let (st, _) = file_settle(&f, Duration::from_secs(2))?;
    check(
        st == 1 || st == -ECANCELED,
        &format!("a point of a queue ended with jobs waiting ended {st}"),
    )?;
    check(
        b.wait_ioctl(&qb, sb, 1_000_000_000)
            .map_err(|e| format!("wait b: {e}"))?,
        "the other open's jobs stopped with the queue",
    )?;
    println!("video: a queue ended with jobs waiting, its last point {st}; the other's ran on");

    let exe = std::env::current_exe().map_err(|e| format!("this program: {e}"))?;
    let mut spin = Command::new(exe)
        .arg("video-spin")
        .spawn()
        .map_err(|e| format!("spawn: {e}"))?;
    thread::sleep(Duration::from_millis(500));
    spin.kill().map_err(|e| format!("kill: {e}"))?;
    let status = spin.wait().map_err(|e| format!("reap: {e}"))?;
    for _ in 0..100 {
        sb = b.submit(&qb, &[]).map_err(|e| format!("submit b: {e}"))?;
    }
    check(
        b.wait_ioctl(&qb, sb, 1_000_000_000)
            .map_err(|e| format!("wait b: {e}"))?,
        "jobs after a process killed with jobs on the ring never finished",
    )?;
    let mut c = DrmCard::open_path(&node).map_err(|e| format!("open c: {e}"))?;
    let qc = c
        .create_queue(Engine::Video)
        .map_err(|e| format!("video queue c: {e}"))?;
    let sc = c.submit(&qc, &[]).map_err(|e| format!("submit c: {e}"))?;
    check(
        c.wait_ioctl(&qc, sc, 1_000_000_000)
            .map_err(|e| format!("wait c: {e}"))?,
        "a new open's job after the kill never finished",
    )?;
    println!("video: a process killed ({status}) with jobs on the ring; the next open's ran");
    video_writes_own(&node)?;

    video_fresh_opens(&node)?;

    c.destroy_queue(qc).map_err(|e| format!("destroy c: {e}"))?;
    b.destroy_queue(qb).map_err(|e| format!("destroy b: {e}"))?;
    // The video block keeps a block of its own until it has stood idle
    // and is powered down.
    let idle = Instant::now();
    while a.free_vram() != free0 && idle.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(100));
    }
    check(a.free_vram() == free0, "vram leaked by video queues")?;
    drop(a);
    drop(b);
    drop(c);

    let mut beside = Writer::open(&node)?;
    let mut d = DrmCard::open_path(&node).map_err(|e| format!("open d: {e}"))?;
    let qd = d
        .create_queue(Engine::Video)
        .map_err(|e| format!("video queue d: {e}"))?;
    let unmapped = IndirectBuffer {
        va: 1 << 40,
        dwords: 64,
    };
    let t2 = Instant::now();
    let sd = d
        .submit(&qd, &[unmapped])
        .map_err(|e| format!("submit d: {e}"))?;
    let va = beside.buf.va;
    let behind = beside.queue(0, va, 0x5eed)?;
    let ended = d.wait_ioctl(&qd, sd, 5_000_000_000);
    println!(
        "video: a job reading memory never mapped: {ended:?} after {:?}",
        t2.elapsed()
    );
    check(ended.is_err(), "a hung job's wait did not end in an error")?;
    check(
        d.submit(&qd, &[]).is_err(),
        "a queue the block hung on took another job",
    )?;
    beside.wait(behind)?;
    check(
        read_dwords(beside.buf.cpu, 0, 1) == [0x5eed],
        "the job behind a hung one wrote nothing",
    )?;
    println!(
        "video: the job behind it ran {:?} after the hang began",
        t2.elapsed()
    );
    let again = beside.queue(1, va, 0xfeed)?;
    beside.wait(again)?;
    check(
        read_dwords(beside.buf.cpu, 0, 1) == [0xfeed],
        "a job after a hang wrote nothing",
    )?;
    drop(d);
    beside.close()?;
    let idle = Instant::now();
    let mut e = DrmCard::open_path(&node).map_err(|e| format!("open e: {e}"))?;
    while e.free_vram() != free0 && idle.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(100));
    }
    check(e.free_vram() == free0, "vram leaked by a hung video queue")?;
    let qe = e
        .create_queue(Engine::Video)
        .map_err(|e| format!("video queue e: {e}"))?;
    let se = e.submit(&qe, &[]).map_err(|e| format!("submit e: {e}"))?;
    check(
        e.wait_ioctl(&qe, se, 1_000_000_000)
            .map_err(|e| format!("wait e: {e}"))?,
        "the next open's job never finished",
    )?;
    e.destroy_queue(qe).map_err(|e| format!("destroy e: {e}"))?;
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
    fn open(node: &Path) -> Result<Self, String> {
        let mut card = DrmCard::open_path(node).map_err(|e| format!("open: {e}"))?;
        let buf = card
            .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
            .map_err(|e| format!("buf: {e}"))?;
        let ib = card
            .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
            .map_err(|e| format!("ib: {e}"))?;
        let queue = card
            .create_queue(Engine::Video)
            .map_err(|e| format!("queue: {e}"))?;
        Ok(Self {
            card,
            queue,
            buf,
            ib,
        })
    }

    fn queue(&mut self, slot: usize, va: u64, value: u32) -> Result<u64, String> {
        let words = stel_core::vcn::messages::write_memory(va, value);
        let at = slot * 64;
        write_dwords(self.ib.cpu, at, &words);
        let ib = IndirectBuffer {
            va: self.ib.va + at as u64,
            dwords: words.len() as u32,
        };
        self.card
            .submit(&self.queue, &[ib])
            .map_err(|e| format!("submit: {e}"))
    }

    fn close(mut self) -> Result<(), String> {
        self.card.free(self.buf).map_err(|e| format!("free: {e}"))?;
        self.card.free(self.ib).map_err(|e| format!("free: {e}"))?;
        self.card
            .destroy_queue(self.queue)
            .map_err(|e| format!("destroy: {e}"))
    }

    fn wait(&mut self, seq: u64) -> Result<(), String> {
        let done = self
            .card
            .wait_ioctl(&self.queue, seq, 2_000_000_000)
            .map_err(|e| format!("wait: {e}"))?;
        check(done, "write job never finished")
    }
}

fn video_writes_own(node: &Path) -> Result<(), String> {
    const JOBS: usize = 600;
    let mut opens = [Writer::open(node)?, Writer::open(node)?];
    check(
        opens[0].buf.va == opens[1].buf.va && opens[0].ib.va == opens[1].ib.va,
        "two fresh opens laid out apart",
    )?;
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
            check(
                got == want,
                &format!("open {t}'s word {n} is {got:#x}, want {want:#x}"),
            )?;
        }
    }
    let w = &mut opens[0];
    let va = w.buf.va;
    let held = w
        .card
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc: {e}"))?;
    let gone = std::mem::replace(&mut w.buf, held);
    w.card.free(gone).map_err(|e| format!("free: {e}"))?;
    let refill = w
        .card
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc: {e}"))?;
    check(refill.va == va, "a freed address not mapped again")?;
    let seq = w.queue(0, va, 0x5eed)?;
    w.wait(seq)?;
    let landed = read_dwords(refill.cpu, 0, 1)[0];
    w.card.free(refill).map_err(|e| format!("free: {e}"))?;
    check(
        landed == 0x5eed,
        "a job wrote through a freed buffer's translation",
    )?;
    for w in opens {
        w.close()?;
    }
    println!(
        "video: {JOBS} jobs of two opens laid out alike, back to back, wrote only their own memory; a remapped address its new buffer"
    );
    Ok(())
}

fn video_fresh_opens(node: &Path) -> Result<(), String> {
    const OPENS: u32 = 400;
    let mut other = DrmCard::open_path(node).map_err(|e| format!("open: {e}"))?;
    let mut kept = Vec::new();
    let mut layout = None;
    for n in 1..=OPENS {
        let mut w = Writer::open(node)?;
        let cur = (w.buf.va, w.ib.va);
        if let Some(first) = layout {
            check(
                cur == first,
                &format!("fresh open {n} laid out at {cur:x?}, want {first:x?}"),
            )?;
        } else {
            layout = Some(cur);
        }
        let seq = w.queue(0, w.buf.va, n)?;
        w.wait(seq).map_err(|e| format!("fresh open {n}: {e}"))?;
        let landed = read_dwords(w.buf.cpu, 0, 1)[0];
        check(
            landed == n,
            &format!("fresh open {n}'s word is {landed:#x}"),
        )?;
        w.close()?;
        let free_before = other.free_vram();
        let block = other
            .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
            .map_err(|e| format!("alloc: {e}"))?;
        check(
            other.free_vram() < free_before,
            &format!("kept block {n} did not consume vram"),
        )?;
        kept.push(block);
    }
    for block in kept {
        other.free(block).map_err(|e| format!("free: {e}"))?;
    }
    println!("video: {OPENS} fresh opens, each on other memory than the last, wrote their own");
    Ok(())
}

fn stage_video_spin() -> Result<(), String> {
    let mut card = DrmCard::open().map_err(|e| format!("open: {e}"))?;
    let q = card
        .create_queue(Engine::Video)
        .map_err(|e| format!("video queue: {e}"))?;
    loop {
        card.submit(&q, &[]).map_err(|e| format!("submit: {e}"))?;
    }
}

fn stage_decode(paths: &[String]) -> Result<(), String> {
    let mut card = DrmCard::open().map_err(|e| format!("open: {e}"))?;
    let streams = paths.iter().map(|path| {
        let path = Path::new(path);
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
        (name.into_owned(), bytes)
    });
    stel_codec_card::streams(&mut card, streams)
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

    fn event(&self, kind: u32, user_data: u64) -> Result<CrtcEvent, String> {
        let mut pfd = PollFd {
            fd: self.fd,
            events: POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd.
        if unsafe { poll(&mut pfd, 1, 500) } != 1 {
            return Err(format!("no event {kind} for {user_data} in 500 ms"));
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
            ));
        }
        Ok(event)
    }

    fn flip(&self, fb: u32, n: u64) -> Result<CrtcEvent, String> {
        let mut req = DrmModeCrtcPageFlip {
            crtc_id: self.crtc,
            fb_id: fb,
            flags: DRM_MODE_PAGE_FLIP_EVENT,
            user_data: n,
            ..Default::default()
        };
        ioctl_call_retry(self.fd, &mut req).map_err(|e| format!("flip {n} to fb {fb}: {e}"))?;
        self.event(DRM_EVENT_FLIP_COMPLETE, n)
    }

    fn blank(&self, after: u64) -> Result<CrtcEvent, String> {
        let mut req = DrmCrtcQueueSequence {
            crtc_id: self.crtc,
            flags: DRM_CRTC_SEQUENCE_RELATIVE,
            sequence: after,
            user_data: after,
        };
        ioctl_call_retry(self.fd, &mut req).map_err(|e| format!("queue sequence: {e}"))?;
        self.event(DRM_EVENT_CRTC_SEQUENCE, after)
    }

    fn last_blank(&self) -> Result<(u64, i64), String> {
        let mut req = DrmCrtcGetSequence {
            crtc_id: self.crtc,
            ..Default::default()
        };
        ioctl_call_retry(self.fd, &mut req).map_err(|e| format!("get sequence: {e}"))?;
        Ok((req.sequence, req.sequence_ns))
    }

    fn apart(&self, what: &str, a: (u64, i64), b: (u64, i64), within: f64) -> Result<f64, String> {
        let frames = b.0.wrapping_sub(a.0);
        let off = ((b.1 - a.1) as f64 - frames as f64 * self.frame_ns).abs();
        if frames == 0 || frames > 8 || off > within {
            return Err(format!(
                "{what}: blank {} at {} ns, then blank {} at {} ns, {off:.0} ns from {frames} frames on",
                a.0, a.1, b.0, b.1
            ));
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
    fn watch(node: &Path) -> Result<Self, String> {
        // drm's debugfs names a device's directory by its minor.
        let minor = node
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix("card"))
            .ok_or("a node not named card")?;
        let dir = format!("/sys/kernel/debug/dri/{minor}/crtc-0/crc");
        std::fs::write(format!("{dir}/control"), "auto").map_err(|e| format!("{dir}: {e}"))?;
        let data = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(O_NONBLOCK)
            .open(format!("{dir}/data"))
            .map_err(|e| format!("{dir}/data: {e}"))?;
        Ok(Self { data, last: None })
    }

    fn told(&mut self) -> Result<Vec<(u32, Sum)>, String> {
        let mut frames = Vec::new();
        loop {
            // A line is a frame: four words in hex, the blank's count first.
            let mut line = [0u8; 64];
            let read = match self.data.read(&mut line) {
                Ok(read) => read,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(frames),
                Err(e) => return Err(format!("crc: {e}")),
            };
            let text = String::from_utf8_lossy(&line[..read]);
            let words: Vec<u32> = text
                .split_whitespace()
                .filter_map(|w| u32::from_str_radix(w.trim_start_matches("0x"), 16).ok())
                .collect();
            let [blank, red, green, blue] = words[..] else {
                return Err(format!("crc: a line not of four words: {text:?}"));
            };
            if self.last.is_some_and(|last| blank != last.wrapping_add(1)) {
                return Err(format!(
                    "crc: blank {blank} told of after blank {:?}",
                    self.last
                ));
            }
            self.last = Some(blank);
            frames.push((blank, [red, green, blue]));
        }
    }
}

fn stage_flip(hold: Duration) -> Result<(), String> {
    let (node, mut card) = primary_node()?;
    let fd = card.raw_fd();
    let LitPipe { crtc, mode: c, .. } = lit_pipe(&mut card)?;
    check(c.fb_id != 0, &format!("crtc {crtc} shows no framebuffer"))?;
    let mut f = DrmModeFbCmd {
        fb_id: c.fb_id,
        ..Default::default()
    };
    ioctl_call_retry(fd, &mut f).map_err(|e| format!("getfb: {e}"))?;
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

    let mut surfaces = Vec::new();
    for turn in [false, true] {
        let bytes = u64::from(f.pitch) * u64::from(f.height);
        let mem = card
            .alloc(bytes, Blocks::Adjacent, MemType::Nc)
            .map_err(|e| format!("alloc: {e}"))?;
        paint(mem.cpu, &f, turn);
        surfaces.push((add_fb(fd, &mem, [f.width, f.height], f.pitch, XR24)?, mem));
    }
    let fbs = [surfaces[0].0, surfaces[1].0];

    let (first, painted) = flips_summed(&lit, &node, &f, fbs, surfaces[0].1.cpu)?;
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
    for (fb, mem) in surfaces {
        let mut rm = fb;
        // SAFETY: `rm` matches `DRM_IOCTL_MODE_RMFB`.
        unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_RMFB, &mut rm) }
            .map_err(|e| format!("rmfb: {e}"))?;
        card.free(mem).map_err(|e| format!("free: {e}"))?;
    }
    let mut sums = Sums::watch(&node)?;
    lit.blank(3)?;
    let shown = sums.told()?;
    check(
        !shown.is_empty() && shown.iter().all(|&(_, sum)| sum == first),
        &format!("with both removed the frames sum to {shown:x?}, the first's to {first:x?}"),
    )?;
    println!("flip: ALL CHECKS PASSED");
    Ok(())
}

fn blanks_in_turn(lit: &mut Lit) -> Result<(), String> {
    let mut blanks = vec![lit.blank(1)?];
    for _ in 0..60 {
        let next = lit.blank(1)?;
        let last = &blanks[blanks.len() - 1];
        check(
            next.blank == last.blank + 1,
            &format!("blank {} waited for after blank {}", next.blank, last.blank),
        )?;
        blanks.push(next);
    }
    let measured = (blanks[60].ns - blanks[0].ns) as f64 / 60.0;
    let ppm = (measured / lit.frame_ns - 1.0) * 1e6;
    check(
        ppm.abs() < CLOCKS_PPM,
        &format!(
            "a frame of {:.0} ns took {measured:.0} ns, {ppm:.0} parts in a million off",
            lit.frame_ns
        ),
    )?;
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

fn blanks_from_anywhere(lit: &Lit, m: &DrmModeInfo) -> Result<(), String> {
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
        let before = (lines * lit.line_ns) as i64;
        let frames = ((now_ns() - last.1 + before) as f64 / lit.frame_ns).ceil() + 1.0;
        let at = last.1 + (frames * lit.frame_ns) as i64 - before;
        while now_ns() < at {
            std::hint::spin_loop();
        }
        let next = lit.last_blank()?;
        worst = worst.max(lit.apart("blanks from anywhere", last, next, ASKED_TO_NS)?);
        // Asked in the porch if the blank it then tells of had yet to end
        // by more than the rest of the blank.
        let to_end = (next.1 - at) as f64 / lit.line_ns;
        porch += u32::from(to_end > blank_lines - porch_lines && to_end <= blank_lines);
        asked += 1;
        last = next;
    }
    check(porch > 0, "no blank was asked for from a front porch")?;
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
) -> Result<(Sum, Sum), String> {
    let mut sums = Sums::watch(node)?;
    lit.blank(3)?;
    let told = sums.told()?;
    let start = told.last().ok_or("no frame summed in three blanks")?.1;
    check(
        told.iter().all(|&(_, sum)| sum == start),
        &format!("the first surface summed to more than one thing: {told:x?}"),
    )?;

    let mut show = |fb: u32, was: Sum| -> Result<Sum, String> {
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
        check(back == painted[1], "a surface summed to two things")?;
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
        check(
            !all[..i].contains(sum),
            "two different pictures sum to one thing",
        )?;
    }

    let mut flips = Vec::new();
    let mut last = lit.flip(fbs[0], 0)?;
    for i in 1..=16u64 {
        let which = (i % 2) as usize;
        let flipped = lit.flip(fbs[which], i)?;
        check(
            flipped.blank == last.blank + 1,
            &format!(
                "flip {i} taken in blank {}, the last in blank {}",
                flipped.blank, last.blank
            ),
        )?;
        flips.push((flipped.blank, which));
        last = flipped;
    }
    lit.blank(2)?;
    let told = sums.told()?;
    for (blank, which) in flips {
        let frame = told
            .iter()
            .find(|&&(told, _)| u64::from(told) == (blank + 1) & 0xffff_ffff);
        check(
            frame.is_some_and(|&(_, sum)| sum == painted[which]),
            &format!(
                "a flip to surface {which} taken in blank {blank}, and the frame after sums to {frame:x?} of {told:x?}"
            ),
        )?;
    }
    println!("flip: 16 flips in turn, each frame summing to its surface's");
    Ok((start, painted[0]))
}

fn taken(lit: &Lit, sums: &mut Sums, blank: u64, was: Sum) -> Result<Sum, String> {
    lit.blank(3)?;
    let told = sums.told()?;
    let after = (told.iter())
        .position(|&(told, _)| u64::from(told) == (blank + 1) & 0xffff_ffff)
        .ok_or(format!(
            "a change taken in blank {blank}, and the frames summed are {told:x?}"
        ))?;
    let now = told[after].1;
    check(
        told[..after].iter().all(|&(_, sum)| sum == was)
            && told[after..].iter().all(|&(_, sum)| sum == now),
        &format!("a change taken in blank {blank} over {was:x?}, and the frames sum to {told:x?}"),
    )?;
    Ok(now)
}

fn sums_from_anywhere(lit: &Lit, node: &Path, m: &DrmModeInfo, shown: Sum) -> Result<(), String> {
    let blank_lines = f64::from(m.vtotal - m.vdisplay);
    let within = (0..16).map(|i| blank_lines * f64::from(i) / 16.0);
    let along = (0..32).map(|i| f64::from(m.vtotal) * f64::from(i) / 32.0);
    let mut watched = 0;
    for lines in within.chain(along) {
        let (_, end) = lit.last_blank()?;
        let before = (lines * lit.line_ns) as i64;
        let frames = ((now_ns() - end + before) as f64 / lit.frame_ns).ceil();
        let at = end + (frames * lit.frame_ns) as i64 - before;
        while now_ns() < at {
            std::hint::spin_loop();
        }
        let mut sums = Sums::watch(node)?;
        lit.blank(3)?;
        let told = sums.told()?;
        check(
            !told.is_empty() && told.iter().all(|&(_, sum)| sum == shown),
            &format!(
                "sums watched from {lines:.1} lines before a blank's end: {told:x?}, and the surface's are {shown:x?}"
            ),
        )?;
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
    fn of(
        card: &mut DrmCard,
        code: u32,
        [width, height]: [u32; 2],
        rgb: impl Fn(u32, u32) -> [u32; 3],
    ) -> Result<Self, String> {
        let pixels = Pixels::of(code).ok_or("a format no pipe scans")?;
        let pitch = (width * 4).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(height);
        let mem = card
            .alloc(bytes, Blocks::Adjacent, MemType::Nc)
            .map_err(|e| format!("alloc: {e}"))?;
        let bits = if pixels.deep { 10 } else { 8 };
        for y in 0..height {
            for x in 0..width {
                let mut colors = rgb(x, y).map(|color| color >> (10 - bits));
                if !pixels.red_low {
                    colors.reverse();
                }
                let [low, middle, high] = colors;
                let rest = (x ^ y) << (3 * bits);
                let px = low | middle << bits | high << (2 * bits) | rest;
                let at = y as usize * pitch as usize + x as usize * 4;
                // SAFETY: the surface spans `pitch * height` bytes.
                unsafe { mem.cpu.add(at).cast::<u32>().write_volatile(px) };
            }
        }
        let fd = card.raw_fd();
        let fb = add_fb(fd, &mem, [width, height], pitch, code)?;
        Ok(Self { fd, fb, mem })
    }

    fn free(self, card: &mut DrmCard) -> Result<(), String> {
        let mut fb = self.fb;
        // SAFETY: `fb` matches `DRM_IOCTL_MODE_RMFB`.
        unsafe { ioctl_retry(self.fd, DRM_IOCTL_MODE_RMFB, &mut fb) }
            .map_err(|e| format!("rmfb: {e}"))?;
        card.free(self.mem).map_err(|e| format!("free: {e}"))
    }
}

fn stage_formats() -> Result<(), String> {
    let (node, mut card) = primary_node()?;
    let fd = card.raw_fd();
    let pipe = lit_pipe(&mut card)?;
    let was = pipe.mode;
    let lit = Lit::of(fd, pipe.crtc, &was.mode);
    let size = [was.mode.hdisplay, was.mode.vdisplay].map(u32::from);
    // A page flip may not change the format.
    let set = |fb| -> Result<(), String> {
        let mut connectors = [pipe.connector];
        let mut set = DrmModeCrtc {
            set_connectors_ptr: connectors.as_mut_ptr() as u64,
            count_connectors: 1,
            fb_id: fb,
            ..was
        };
        // SAFETY: `set` matches `DRM_IOCTL_MODE_SETCRTC`, and its connector
        // list holds the one it counts.
        unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_SETCRTC, &mut set) }
            .map_err(|e| format!("setcrtc to fb {fb}: {e}"))
    };
    let mut shown: Option<Painted> = None;
    let mut show = |card: &mut DrmCard, code: u32, rgb: &dyn Fn(u32, u32) -> [u32; 3]| {
        let name = code.to_le_bytes();
        let name = name.escape_ascii();
        let painted = Painted::of(card, code, size, rgb).map_err(|e| format!("{name}: {e}"))?;
        // Watched from after the painting, which outlasts what drm keeps.
        let mut sums = Sums::watch(&node)?;
        lit.blank(3)?;
        let was = sums.told()?.last().ok_or("no frame summed")?.1;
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
        check(sums.len() >= 2, "no two frames of a surface summed")?;
        Ok::<_, String>(sums)
    };
    let steady = |sums: Vec<Sum>| {
        let one = sums.iter().all(|&sum| sum == sums[0]);
        check(one, "a frame of neither surface").map(|()| sums[0])
    };

    let ramp = |x: u32, y: u32| [x & 0xff, y & 0xff, (x + y) >> 2 & 0xff].map(|color| color << 2);
    let white = |_, _| [0x3ff; 3];
    let start = steady(show(&mut card, XR24, &ramp)?)?;
    for (code, _) in FORMATS {
        let same = steady(show(&mut card, code, &ramp)?)?;
        check(same == start, "one picture summed to two things")?;
    }
    let past = show(&mut card, XR30, &|x, y| ramp(x, y).map(|color| color | 3))?;
    check(
        !past.contains(&start),
        "what ten bits hold past eight was dropped",
    )?;
    let eight = steady(show(&mut card, XR24, &white)?)?;
    let ten = steady(show(&mut card, XR30, &white)?)?;
    check(eight == ten, "white dithered past white")?;

    set(was.fb_id)?;
    if let Some(painted) = shown {
        painted.free(&mut card)?;
    }
    println!("formats: ALL CHECKS PASSED");
    Ok(())
}

fn flips_in_turn(lit: &Lit, fbs: [u32; 2]) -> Result<(), String> {
    let mut last = lit.flip(fbs[0], 0)?;
    let mut worst = 0f64;
    for i in 1..=FLIPS as u64 {
        let next = lit.flip(fbs[(i % 2) as usize], i)?;
        check(
            next.blank == last.blank + 1,
            &format!(
                "flip {i} taken in blank {}, the last in blank {}",
                next.blank, last.blank
            ),
        )?;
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

fn first_pipe(fd: i32) -> Result<(u32, u32), String> {
    let mut res = DrmModeCardRes::default();
    // SAFETY: `res` matches `DRM_IOCTL_MODE_GETRESOURCES`; with no arrays it
    // only counts.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETRESOURCES, &mut res) }
        .map_err(|e| format!("getresources: {e}"))?;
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
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETRESOURCES, &mut ids) }
        .map_err(|e| format!("getresources: {e}"))?;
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

fn lit_pipe(card: &mut DrmCard) -> Result<LitPipe, String> {
    let fd = card.raw_fd();
    let (crtc, connector) = first_pipe(fd)?;
    let get = |fd| {
        let mut c = DrmModeCrtc {
            crtc_id: crtc,
            ..Default::default()
        };
        // SAFETY: `c` matches `DRM_IOCTL_MODE_GETCRTC`.
        unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETCRTC, &mut c) }
            .map_err(|e| format!("getcrtc: {e}"))?;
        Ok::<_, String>(c)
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
    let (width, height) = (u32::from(mode.hdisplay), u32::from(mode.vdisplay));
    let pitch = (width * 4).next_multiple_of(256);
    let mem = card
        .alloc(
            u64::from(pitch) * u64::from(height),
            Blocks::Adjacent,
            MemType::Nc,
        )
        .map_err(|e| format!("alloc: {e}"))?;
    for row in 0..height as usize {
        for x in 0..width as usize {
            let at = row * pitch as usize + x * 4;
            // SAFETY: the surface spans `pitch * height` bytes.
            unsafe { mem.cpu.add(at).cast::<u32>().write_volatile(GREY) };
        }
    }
    let mut connectors = [connector];
    let mut set = DrmModeCrtc {
        set_connectors_ptr: connectors.as_mut_ptr() as u64,
        count_connectors: 1,
        crtc_id: crtc,
        fb_id: add_fb(fd, &mem, [width, height], pitch, XR24)?,
        mode_valid: 1,
        mode,
        ..Default::default()
    };
    // SAFETY: `set` matches `DRM_IOCTL_MODE_SETCRTC`, and its connector list
    // holds the one it counts.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_SETCRTC, &mut set) }
        .map_err(|e| format!("setcrtc {}x{height}: {e}", mode.hdisplay))?;
    let c = get(fd)?;
    check(
        c.mode_valid != 0,
        &format!("crtc {crtc} shows nothing once lit"),
    )?;
    Ok(LitPipe {
        crtc,
        connector,
        mode: c,
    })
}

/// The mode `connector`'s monitor prefers, the first it lists.
fn preferred_mode(fd: i32, connector: u32) -> Result<DrmModeInfo, String> {
    let mut count = DrmModeGetConnector {
        connector_id: connector,
        ..Default::default()
    };
    // SAFETY: `count` matches the ioctl; with no arrays it probes and counts.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETCONNECTOR, &mut count) }
        .map_err(|e| format!("getconnector: {e}"))?;
    let mut modes = vec![DrmModeInfo::default(); count.count_modes as usize];
    check(
        !modes.is_empty(),
        &format!("connector {connector} lists no mode"),
    )?;
    let mut get = DrmModeGetConnector {
        connector_id: connector,
        modes_ptr: modes.as_mut_ptr() as u64,
        count_modes: count.count_modes,
        ..Default::default()
    };
    // SAFETY: `get` matches the ioctl, and `modes` holds the count it names.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETCONNECTOR, &mut get) }
        .map_err(|e| format!("getconnector: {e}"))?;
    modes.truncate(get.count_modes.min(count.count_modes) as usize);
    (modes.iter().find(|m| m.kind & DRM_MODE_TYPE_PREFERRED != 0))
        .or(modes.first())
        .copied()
        .ok_or_else(|| format!("connector {connector} lists no mode"))
}

fn add_fb(
    fd: i32,
    mem: &Memory,
    [width, height]: [u32; 2],
    pitch: u32,
    format: u32,
) -> Result<u32, String> {
    let mut add = DrmModeFbCmd2 {
        width,
        height,
        pixel_format: format,
        flags: DRM_MODE_FB_MODIFIERS,
        handles: [
            u32::try_from(mem.handle).map_err(|_| "a gem handle past 32 bits")?,
            0,
            0,
            0,
        ],
        pitches: [pitch, 0, 0, 0],
        ..Default::default()
    };
    ioctl_call_retry(fd, &mut add).map_err(|e| format!("addfb2: {e}"))?;
    Ok(add.fb_id)
}

fn property(fd: i32, obj: u32, obj_type: u32, name: &str) -> Result<(u32, u64), String> {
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
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_OBJ_GETPROPERTIES, &mut req) }
        .map_err(|e| format!("object {obj} properties: {e}"))?;
    let count = (req.count_props as usize).min(ids.len());
    for (&id, &value) in ids[..count].iter().zip(&values) {
        let mut p = DrmModeGetProperty {
            prop_id: id,
            ..Default::default()
        };
        ioctl_call_retry(fd, &mut p).map_err(|e| format!("property {id}: {e}"))?;
        if p.name.split(|&b| b == 0).next() == Some(name.as_bytes()) {
            return Ok((id, value));
        }
    }
    Err(format!("object {obj} has no property {name}"))
}

fn cursor_plane(fd: i32) -> Result<u32, String> {
    let mut planes = [0u32; 16];
    let mut res = DrmModeGetPlaneRes {
        plane_id_ptr: planes.as_mut_ptr() as u64,
        count_planes: planes.len() as u32,
    };
    // SAFETY: `res` matches the ioctl, and the array holds the count it names.
    unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_GETPLANERESOURCES, &mut res) }
        .map_err(|e| format!("getplaneresources: {e}"))?;
    let count = (res.count_planes as usize).min(planes.len());
    for &plane in &planes[..count] {
        let (_, kind) = property(fd, plane, DRM_MODE_OBJECT_PLANE, "type")?;
        if kind == DRM_PLANE_TYPE_CURSOR {
            return Ok(plane);
        }
    }
    Err(format!("no cursor plane among {:?}", &planes[..count]))
}

const AR24: u32 = u32::from_le_bytes(*b"AR24");
const CURSOR: u32 = 64;
const CURSOR_PROPS: [&str; 10] = [
    "FB_ID", "CRTC_ID", "CRTC_X", "CRTC_Y", "CRTC_W", "CRTC_H", "SRC_X", "SRC_Y", "SRC_W", "SRC_H",
];

fn stage_cursor() -> Result<(), String> {
    let (node, mut card) = primary_node()?;
    let fd = card.raw_fd();
    let LitPipe { crtc, mode: c, .. } = lit_pipe(&mut card)?;
    let lit = Lit::of(fd, crtc, &c.mode);
    let (w, h) = (i32::from(c.mode.hdisplay), i32::from(c.mode.vdisplay));
    let mut cap = DrmSetClientCap {
        capability: DRM_CLIENT_CAP_ATOMIC,
        value: 1,
    };
    ioctl_call_retry(fd, &mut cap).map_err(|e| format!("atomic: {e}"))?;
    let plane = cursor_plane(fd)?;
    let mut props = [0u32; CURSOR_PROPS.len()];
    for (id, name) in props.iter_mut().zip(CURSOR_PROPS) {
        *id = property(fd, plane, DRM_MODE_OBJECT_PLANE, name)?.0;
    }
    println!(
        "cursor: {} crtc {crtc} at {w}x{h}, cursor plane {plane}",
        node.display()
    );

    let mut cursors = Vec::new();
    for opaque in [true, false] {
        let bytes = u64::from(CURSOR * CURSOR * 4);
        let mem = card
            .alloc(bytes, Blocks::Adjacent, MemType::Nc)
            .map_err(|e| format!("alloc: {e}"))?;
        for y in 0..CURSOR {
            for x in 0..CURSOR {
                let px = if opaque {
                    0xff00_0000 | x << 18 | y << 10
                } else {
                    0
                };
                // SAFETY: the cursor spans `CURSOR * CURSOR` pixels.
                unsafe {
                    mem.cpu
                        .cast::<u32>()
                        .add((y * CURSOR + x) as usize)
                        .write_volatile(px)
                };
            }
        }
        cursors.push((add_fb(fd, &mem, [CURSOR; 2], CURSOR * 4, AR24)?, mem));
    }
    let (opaque, clear) = (cursors[0].0, cursors[1].0);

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
    lit.blank(3)?;
    let told = sums.told()?;
    let bare = told.last().ok_or("no frame summed in three blanks")?.1;
    let mut n = 0;
    let mut put = |values, was: Sum| -> Result<Sum, String> {
        n += 1;
        commit(values, n).map_err(|e| format!("cursor commit {n}: {e}"))?;
        let done = lit.event(DRM_EVENT_FLIP_COMPLETE, n)?;
        taken(&lit, &mut sums, done.blank, was)
    };

    let shown = put(at(opaque, 100, 100), bare)?;
    check(shown != bare, "a cursor drawn changed no frame")?;
    check(
        put([0; CURSOR_PROPS.len()], shown)? == bare,
        "a cursor removed stayed",
    )?;
    check(
        put(at(opaque, 100, 100), bare)? == shown,
        "one cursor in one place summed to two things",
    )?;
    let mut all = vec![bare, shown];
    let mut was = shown;
    for (x, y) in [(w / 2, h / 2), (0, 0), (-20, -20), (w - 10, h - 10)] {
        was = put(at(opaque, x, y), was)?;
        check(
            !all.contains(&was),
            &format!("a cursor at {x}, {y} sums as one elsewhere"),
        )?;
        all.push(was);
    }
    for (x, y) in [(-64, 0), (0, -64), (w, 0), (0, h)] {
        was = put(at(opaque, x, y), was)?;
        check(
            was == bare,
            &format!("a cursor at {x}, {y}, off the mode, was drawn"),
        )?;
    }
    check(
        put(at(clear, 100, 100), was)? == bare,
        "a clear cursor changed the frame",
    )?;
    put([0; CURSOR_PROPS.len()], bare)?;
    println!(
        "cursor: frames sum to {bare:x?} bare, and with the cursor in six places to {:x?}, each from the blank its commit's event tells of",
        &all[1..]
    );

    let mut wide = at(opaque, 0, 0);
    wide[4] = side / 2;
    check(commit(wide, 0) == Err(EINVAL), "a cursor scaled was taken")?;
    for (fb, mem) in cursors {
        let mut rm = fb;
        // SAFETY: `rm` matches `DRM_IOCTL_MODE_RMFB`.
        unsafe { ioctl_retry(fd, DRM_IOCTL_MODE_RMFB, &mut rm) }
            .map_err(|e| format!("rmfb: {e}"))?;
        card.free(mem).map_err(|e| format!("free: {e}"))?;
    }
    println!("cursor: ALL CHECKS PASSED");
    Ok(())
}

fn stage_dpms(cycles: u32) -> Result<(), String> {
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
    let shown = |lit: &Lit| -> Result<Sum, String> {
        let mut sums = Sums::watch(&node)?;
        lit.blank(3)?;
        let told = sums.told()?;
        let sum = told.last().ok_or("no frame summed in three blanks")?.1;
        check(
            told.iter().all(|&(_, s)| s == sum),
            &format!("a still pipe summed to more than one thing: {told:x?}"),
        )?;
        Ok(sum)
    };
    let before = shown(&lit)?;
    println!(
        "dpms: {} crtc {crtc} connector {connector}: frames sum to {before:x?}",
        node.display()
    );
    for cycle in 1..=cycles {
        let slept = Instant::now();
        set(DRM_MODE_DPMS_OFF)?;
        let off = slept.elapsed();
        check(
            lit.blank(1).is_err(),
            "a blank was told of with the monitor asleep",
        )?;
        thread::sleep(Duration::from_secs(2));
        let woke = Instant::now();
        set(DRM_MODE_DPMS_ON)?;
        let on = woke.elapsed();
        blanks_in_turn(&mut lit)?;
        let after = shown(&lit)?;
        check(
            after == before,
            &format!("woken, frames sum to {after:x?}, and before sleeping to {before:x?}"),
        )?;
        println!("dpms: cycle {cycle}: asleep in {off:?}, awake in {on:?}, frames as before");
    }
    println!("dpms: ALL CHECKS PASSED");
    Ok(())
}

/// Eight bars across, the other way round on `turn`, and the top row and
/// the left column white so the edges show.
fn paint(cpu: *mut u8, f: &DrmModeFbCmd, turn: bool) {
    for y in 0..f.height {
        for x in 0..f.width {
            let bar = (x * 8 / f.width) as usize;
            let bar = BARS[if turn { 7 - bar } else { bar }];
            let px = if x == 0 || y == 0 { BARS[0] } else { bar };
            let at = (y as usize) * (f.pitch as usize) + (x as usize) * 4;
            // SAFETY: the surface spans `pitch * height` bytes.
            unsafe { cpu.add(at).cast::<u32>().write_volatile(px) };
        }
    }
}

fn stage_ledger() -> Result<(), String> {
    let node = find_stel_node().ok_or("no stel drm node under /dev/dri")?;
    let card = DrmCard::open_path(&node).map_err(|e| format!("open: {e}"))?;
    let ledger = ioctl_ledger(card.raw_fd()).map_err(|e| format!("ledger: errno {e}"))?;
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

fn touch_by_the_block(card: &mut DrmCard) -> Result<(), String> {
    const BLOCKS: usize = 4;
    let page = PAGE_SIZE as usize;
    let block = BLOCK_SIZE as usize;
    let mem = card
        .alloc(BLOCKS as u64 * BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc to touch: {e}"))?;
    let before = faults()?;
    for at in (0..BLOCKS * block).step_by(page) {
        write_dwords(mem.cpu, at, &[at as u32]);
    }
    let took = faults()? - before;
    check(
        // Reading the count faults a little too.
        took < BLOCKS as u64 + 32,
        &format!("touching {BLOCKS} blocks took {took} faults"),
    )?;
    // SAFETY: one page of the view, not touched again.
    let holed = unsafe { munmap(mem.cpu.add(block + page).cast(), page) };
    check(holed == 0, "a page would not unmap")?;
    let hole = block + page;
    let mut pages = (0..BLOCKS * block).step_by(page).filter(|&at| at != hole);
    check(
        pages.all(|at| read_dwords(mem.cpu, at, 1) == [at as u32]),
        "a page beside the hole read back wrong",
    )?;
    card.free(mem).map_err(|e| format!("free touched: {e}"))
}

fn crowd_out(node: &Path) -> Result<(), String> {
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
            let fd = client
                .share(&mem)
                .map_err(|e| format!("client {c} share {i}: {e}"))?;
            let taken = victim
                .accept(fd)
                .map_err(|e| format!("accept {i} of client {c}: {e}"))?;
            victim
                .free(taken)
                .map_err(|e| format!("close {i} of client {c}: {e}"))?;
        }
    }
    let own = victim
        .alloc(4 * BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc in a crowded space: {e}"))?;
    victim.free(own).map_err(|e| format!("free own: {e}"))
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
        Some("hang") => stage_hang(),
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
                "usage: stel-drm <open|hostile|unplug [pci]|fault|hang|flip [seconds]|formats|cursor|dpms [cycles]|\
                 video|decode stream...|pass|compute|ledger>"
            );
            return ExitCode::FAILURE;
        }
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("FAIL: {e}");
            ExitCode::FAILURE
        }
    }
}

fn stage_compute() -> Result<(), String> {
    let mut card = DrmCard::open().map_err(|e| format!("open: {e}"))?;
    let q = card
        .create_queue(Engine::Compute)
        .map_err(|e| format!("create compute queue: {e}"))?;
    check(q.completed() == 0, "fresh compute queue completed != 0")?;

    let t0 = Instant::now();
    let seq1 = card
        .submit(&q, &[])
        .map_err(|e| format!("compute empty submit: {e}"))?;
    check(
        card.wait_ioctl(&q, seq1, 2_000_000_000)
            .map_err(|e| format!("compute wait_ioctl 1: {e}"))?,
        "compute empty submit timed out",
    )?;
    println!(
        "compute: empty submit+wait_ioctl seq={seq1} ok in {:?}",
        t0.elapsed()
    );

    let buf = card
        .alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("compute alloc: {e}"))?;
    let src_off = 0x1000usize;
    let dst_off = 0x2000usize;
    let ts_off = 0x3000usize;
    let magic = [0x1357_2468, 0x9bdf_0246, 0xface_b00c, 0xc0de_1234];
    let mut pm4_buf = [0u32; 128];
    let mut b = Pm4Builder::new(&mut pm4_buf);
    b.write_data(buf.va + src_off as u64, &magic, true)
        .map_err(|e| format!("compute write_data: {e}"))?;
    b.mec_barrier(Pm4Builder::LANE_CACHES)
        .map_err(|e| format!("compute mec_barrier 1: {e}"))?;
    b.cp_dma_for(
        QueueKind::Compute,
        [DmaCopy {
            dst: buf.va + dst_off as u64,
            src: buf.va + src_off as u64,
            bytes: (magic.len() * 4) as u32,
            fill: false,
        }],
    )
    .map_err(|e| format!("compute cp_dma: {e}"))?;
    b.mec_barrier(Pm4Builder::EVERY_CACHE)
        .map_err(|e| format!("compute mec_barrier 2: {e}"))?;
    b.write_timestamp(buf.va + ts_off as u64)
        .map_err(|e| format!("compute write_timestamp: {e}"))?;
    write_dwords(buf.cpu, 0, b.dwords());
    card.flush_hdp()
        .map_err(|e| format!("compute flush_hdp: {e}"))?;

    let seq2 = card
        .submit(
            &q,
            &[IndirectBuffer {
                va: buf.va,
                dwords: b.dwords().len() as u32,
            }],
        )
        .map_err(|e| format!("compute ib submit: {e}"))?;
    let sf = sync_file(&mut card, &q, seq2)?;
    settles(&sf, 1, Duration::from_secs(2), "compute ib sync file")?;
    let got = read_dwords(buf.cpu, dst_off, magic.len());
    check(
        got == magic,
        &format!("compute DMA mismatch: got {got:#x?} want {magic:#x?}"),
    )?;
    let ts = read_dwords(buf.cpu, ts_off, 2);
    check(
        (u64::from(ts[0]) | (u64::from(ts[1]) << 32)) > 0,
        "compute timestamp was zero",
    )?;
    println!("compute: WRITE_DATA + MEC barrier + CP_DMA + timestamp + sync_file ok");

    card.free(buf).map_err(|e| format!("compute free: {e}"))?;
    card.destroy_queue(q)
        .map_err(|e| format!("compute destroy_queue: {e}"))?;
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
    use core::ffi::{CStr, c_char, c_void};
    use core::ptr::{null, null_mut};
    use std::time::{Duration, Instant};

    use stel_vk_defs::{
        PFN_vkAllocateCommandBuffers, PFN_vkAllocateDescriptorSets, PFN_vkAllocateMemory,
        PFN_vkBeginCommandBuffer, PFN_vkBindBufferMemory, PFN_vkCmdBindDescriptorSets,
        PFN_vkCmdBindPipeline, PFN_vkCmdDispatch, PFN_vkCmdPushConstants, PFN_vkCreateBuffer,
        PFN_vkCreateCommandPool, PFN_vkCreateComputePipelines, PFN_vkCreateDescriptorPool,
        PFN_vkCreateDescriptorSetLayout, PFN_vkCreateDevice, PFN_vkCreateFence,
        PFN_vkCreateInstance, PFN_vkCreatePipelineLayout, PFN_vkCreateShaderModule,
        PFN_vkDestroyBuffer, PFN_vkDestroyCommandPool, PFN_vkDestroyDescriptorPool,
        PFN_vkDestroyDescriptorSetLayout, PFN_vkDestroyDevice, PFN_vkDestroyFence,
        PFN_vkDestroyInstance, PFN_vkDestroyPipeline, PFN_vkDestroyPipelineLayout,
        PFN_vkDestroyShaderModule, PFN_vkEndCommandBuffer, PFN_vkEnumeratePhysicalDevices,
        PFN_vkFreeCommandBuffers, PFN_vkFreeMemory, PFN_vkGetBufferMemoryRequirements,
        PFN_vkGetDeviceQueue, PFN_vkGetPhysicalDeviceMemoryProperties,
        PFN_vkGetPhysicalDeviceQueueFamilyProperties, PFN_vkMapMemory, PFN_vkQueueSubmit,
        PFN_vkUpdateDescriptorSets, PFN_vkWaitForFences, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT,
        VK_COMMAND_BUFFER_LEVEL_PRIMARY, VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
        VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, VK_KHR_COOPERATIVE_MATRIX_EXTENSION_NAME,
        VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
        VK_PIPELINE_BIND_POINT_COMPUTE, VK_QUEUE_COMPUTE_BIT, VK_QUEUE_GRAPHICS_BIT,
        VK_SHADER_STAGE_COMPUTE_BIT, VK_SHARING_MODE_EXCLUSIVE, VK_STRUCTURE_TYPE_APPLICATION_INFO,
        VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
        VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
        VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
        VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
        VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
        VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
        VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
        VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
        VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
        VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, VK_STRUCTURE_TYPE_SUBMIT_INFO,
        VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, VK_SUCCESS, VK_WHOLE_SIZE, VkApplicationInfo,
        VkBuffer, VkBufferCreateInfo, VkCommandBuffer, VkCommandBufferAllocateInfo,
        VkCommandBufferBeginInfo, VkCommandPool, VkCommandPoolCreateInfo,
        VkComputePipelineCreateInfo, VkDescriptorBufferInfo, VkDescriptorPool,
        VkDescriptorPoolCreateInfo, VkDescriptorPoolSize, VkDescriptorSet,
        VkDescriptorSetAllocateInfo, VkDescriptorSetLayout, VkDescriptorSetLayoutBinding,
        VkDescriptorSetLayoutCreateInfo, VkDevice, VkDeviceCreateInfo, VkDeviceMemory,
        VkDeviceQueueCreateInfo, VkFence, VkFenceCreateInfo, VkInstance, VkInstanceCreateInfo,
        VkMemoryAllocateInfo, VkMemoryRequirements, VkPhysicalDevice,
        VkPhysicalDeviceMemoryProperties, VkPipeline, VkPipelineLayout, VkPipelineLayoutCreateInfo,
        VkPipelineShaderStageCreateInfo, VkPushConstantRange, VkQueue, VkQueueFamilyProperties,
        VkResult, VkShaderModule, VkShaderModuleCreateInfo, VkSubmitInfo, VkWriteDescriptorSet,
        zeroed,
    };

    use super::Engine;

    const PASS_SPV: &[u8] = include_bytes!("../shaders/pass.spv");
    const API_1_3: u32 = (1 << 22) | (3 << 12);
    const WAIT_NS: u64 = 10_000_000_000;

    unsafe extern "system" {
        fn vk_icdGetInstanceProcAddr(inst: VkInstance, name: *const c_char) -> *const c_void;
    }

    #[derive(Clone, Copy)]
    pub(super) struct Shape {
        pub(super) m: u32,
        pub(super) k: u32,
        pub(super) n: u32,
    }

    struct OpenDev {
        queue: VkQueue,
        family: u32,
        mem_type: u32,
    }

    struct Wrong {
        row: u32,
        col: u32,
        got: i32,
        want: i32,
    }

    struct Buf {
        buf: VkBuffer,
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

    struct Sums {
        k: i32,
        a_k: i32,
        b_k: i32,
        dot: i32,
    }

    impl Sums {
        fn new(k: u32) -> Self {
            let mut sa = 0i32;
            let mut sb = 0i32;
            let mut dot = 0i32;
            for kk in 0..k {
                let a = i32::from(a_k(kk));
                let b = i32::from(b_k(kk));
                sa += a;
                sb += b;
                dot += a * b;
            }
            Self {
                k: k as i32,
                a_k: sa,
                b_k: sb,
                dot,
            }
        }

        fn at(&self, row: u32, col: u32) -> i32 {
            let ar = i32::from(a_row(row));
            let bc = i32::from(b_col(col));
            self.k * ar * bc + ar * self.b_k + bc * self.a_k + self.dot
        }
    }

    fn ok(what: &str, r: VkResult) -> Result<(), String> {
        if r == VK_SUCCESS {
            Ok(())
        } else {
            Err(format!("{what}: VkResult {r}"))
        }
    }

    /// Load a Vulkan entry point from `stel-vk`'s ICD entry.
    ///
    /// # Safety
    /// `F` must be the exact `PFN_vk*` function-pointer type for `name`.
    unsafe fn load<F: Copy>(inst: VkInstance, name: &CStr) -> Result<F, String> {
        // SAFETY: `vk_icdGetInstanceProcAddr` accepts null (global commands) or a live `inst`.
        let found = unsafe { vk_icdGetInstanceProcAddr(inst, name.as_ptr()) };
        if found.is_null() {
            return Err(format!("missing Vulkan symbol {}", name.to_string_lossy()));
        }
        assert_eq!(size_of::<F>(), size_of::<*const c_void>());
        // SAFETY: `F` is a function pointer matching `found`, by caller contract.
        Ok(unsafe { (&raw const found).cast::<F>().read() })
    }

    macro_rules! sym {
        ($inst:expr, $ty:ty, $name:literal) => {
            // SAFETY: `$ty` matches `$name`'s Vulkan PFN signature.
            unsafe { load::<$ty>($inst, $name)? }
        };
    }

    struct Pass {
        inst: VkInstance,
        dev: VkDevice,
        bufs: Vec<(VkBuffer, VkDeviceMemory)>,
        shader: VkShaderModule,
        dsl: VkDescriptorSetLayout,
        pl: VkPipelineLayout,
        pipe: VkPipeline,
        dpool: VkDescriptorPool,
        cpool: VkCommandPool,
        cb: VkCommandBuffer,
        fence: VkFence,
    }

    impl Pass {
        fn new(inst: VkInstance) -> Self {
            Self {
                inst,
                dev: null_mut(),
                bufs: Vec::new(),
                shader: 0,
                dsl: 0,
                pl: 0,
                pipe: 0,
                dpool: 0,
                cpool: 0,
                cb: null_mut(),
                fence: 0,
            }
        }

        fn alloc_buf(&mut self, mem_type: u32, size: u64) -> Result<Buf, String> {
            let create_buf = sym!(self.inst, PFN_vkCreateBuffer, c"vkCreateBuffer");
            let get_reqs = sym!(
                self.inst,
                PFN_vkGetBufferMemoryRequirements,
                c"vkGetBufferMemoryRequirements"
            );
            let alloc_mem = sym!(self.inst, PFN_vkAllocateMemory, c"vkAllocateMemory");
            let bind_buf = sym!(self.inst, PFN_vkBindBufferMemory, c"vkBindBufferMemory");
            let map_mem = sym!(self.inst, PFN_vkMapMemory, c"vkMapMemory");

            let mut bci: VkBufferCreateInfo = zeroed();
            bci.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO;
            bci.size = size;
            bci.usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT;
            bci.sharingMode = VK_SHARING_MODE_EXCLUSIVE;
            let mut buf: VkBuffer = 0;
            // SAFETY: valid device and create info.
            ok("vkCreateBuffer", unsafe {
                create_buf(self.dev, &bci, null(), &mut buf)
            })?;
            self.bufs.push((buf, 0));

            let mut req: VkMemoryRequirements = zeroed();
            // SAFETY: valid device and live buffer.
            unsafe { get_reqs(self.dev, buf, &mut req) };
            let mut mai: VkMemoryAllocateInfo = zeroed();
            mai.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO;
            mai.allocationSize = req.size;
            mai.memoryTypeIndex = mem_type;
            let mut mem: VkDeviceMemory = 0;
            // SAFETY: valid device and allocate info.
            ok("vkAllocateMemory", unsafe {
                alloc_mem(self.dev, &mai, null(), &mut mem)
            })?;
            if let Some(slot) = self.bufs.last_mut() {
                slot.1 = mem;
            }
            // SAFETY: valid buffer and memory.
            ok("vkBindBufferMemory", unsafe {
                bind_buf(self.dev, buf, mem, 0)
            })?;
            let mut map: *mut c_void = null_mut();
            // SAFETY: valid host-visible memory.
            ok("vkMapMemory", unsafe {
                map_mem(self.dev, mem, 0, VK_WHOLE_SIZE, 0, &mut map)
            })?;
            Ok(Buf {
                buf,
                map: map.cast(),
            })
        }
    }

    impl Drop for Pass {
        fn drop(&mut self) {
            if !self.dev.is_null() {
                let (inst, dev) = (self.inst, self.dev);
                macro_rules! drop_handle {
                    ($h:expr, $ty:ty, $name:literal) => {
                        if $h != 0
                            && let Ok(f) = load::<$ty>(inst, $name)
                        {
                            f(dev, $h, null());
                        }
                    };
                }
                // SAFETY: tear down every handle in reverse dependency order.
                unsafe {
                    drop_handle!(self.fence, PFN_vkDestroyFence, c"vkDestroyFence");
                    if !self.cb.is_null()
                        && let Ok(f) =
                            load::<PFN_vkFreeCommandBuffers>(inst, c"vkFreeCommandBuffers")
                    {
                        f(dev, self.cpool, 1, &self.cb);
                    }
                    drop_handle!(
                        self.cpool,
                        PFN_vkDestroyCommandPool,
                        c"vkDestroyCommandPool"
                    );
                    drop_handle!(
                        self.dpool,
                        PFN_vkDestroyDescriptorPool,
                        c"vkDestroyDescriptorPool"
                    );
                    drop_handle!(self.pipe, PFN_vkDestroyPipeline, c"vkDestroyPipeline");
                    drop_handle!(
                        self.pl,
                        PFN_vkDestroyPipelineLayout,
                        c"vkDestroyPipelineLayout"
                    );
                    drop_handle!(
                        self.dsl,
                        PFN_vkDestroyDescriptorSetLayout,
                        c"vkDestroyDescriptorSetLayout"
                    );
                    drop_handle!(
                        self.shader,
                        PFN_vkDestroyShaderModule,
                        c"vkDestroyShaderModule"
                    );
                    for &(buf, mem) in self.bufs.iter().rev() {
                        drop_handle!(buf, PFN_vkDestroyBuffer, c"vkDestroyBuffer");
                        drop_handle!(mem, PFN_vkFreeMemory, c"vkFreeMemory");
                    }
                    if let Ok(f) = load::<PFN_vkDestroyDevice>(inst, c"vkDestroyDevice") {
                        f(dev, null());
                    }
                }
            }
            if !self.inst.is_null() {
                // SAFETY: `inst` is live and its device was destroyed above.
                unsafe {
                    if let Ok(f) = load::<PFN_vkDestroyInstance>(self.inst, c"vkDestroyInstance") {
                        f(self.inst, null());
                    }
                }
            }
        }
    }

    pub(super) fn run(shape: Shape, engine: Engine) -> Result<Duration, String> {
        let Shape { m, k, n } = shape;
        if m == 0 || k == 0 || n == 0 || (m | k | n) & 15 != 0 {
            return Err(format!(
                "pass dimensions ({m}, {k}, {n}) must be multiples of 16"
            ));
        }

        let create_instance = sym!(null_mut(), PFN_vkCreateInstance, c"vkCreateInstance");
        let mut app: VkApplicationInfo = zeroed();
        app.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO;
        app.apiVersion = API_1_3;
        let mut ici: VkInstanceCreateInfo = zeroed();
        ici.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO;
        ici.pApplicationInfo = &app;
        let mut inst: VkInstance = null_mut();
        // SAFETY: valid create info and output slot.
        ok("vkCreateInstance", unsafe {
            create_instance(&ici, null(), &mut inst)
        })?;
        let mut pass = Pass::new(inst);

        let opened = open_device(&mut pass, engine)?;
        let w = pass.alloc_buf(opened.mem_type, u64::from(m) * u64::from(k))?;
        let x = pass.alloc_buf(opened.mem_type, u64::from(k) * u64::from(n))?;
        let y = pass.alloc_buf(opened.mem_type, u64::from(m) * u64::from(n) * 4)?;

        fill_i8(&w, m, k, entry_w);
        fill_i8(&x, k, n, entry_x);
        for idx in 0..(m * n) as usize {
            // SAFETY: `y.map` spans `m * n * 4` bytes.
            unsafe { y.map.cast::<i32>().add(idx).write_volatile(-1) };
        }

        let set = build_pipeline_and_set(&mut pass, [w.buf, x.buf, y.buf])?;
        let dt = dispatch_and_wait(&mut pass, &opened, set, shape)?;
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

    fn open_device(pass: &mut Pass, engine: Engine) -> Result<OpenDev, String> {
        let inst = pass.inst;
        let enum_phys = sym!(
            inst,
            PFN_vkEnumeratePhysicalDevices,
            c"vkEnumeratePhysicalDevices"
        );
        let get_qprops = sym!(
            inst,
            PFN_vkGetPhysicalDeviceQueueFamilyProperties,
            c"vkGetPhysicalDeviceQueueFamilyProperties"
        );
        let get_mprops = sym!(
            inst,
            PFN_vkGetPhysicalDeviceMemoryProperties,
            c"vkGetPhysicalDeviceMemoryProperties"
        );
        let create_device = sym!(inst, PFN_vkCreateDevice, c"vkCreateDevice");
        let get_queue = sym!(inst, PFN_vkGetDeviceQueue, c"vkGetDeviceQueue");

        let mut phys_count = 1u32;
        let mut phys: VkPhysicalDevice = null_mut();
        // SAFETY: valid instance and 1-element output buffer.
        let r = unsafe { enum_phys(inst, &mut phys_count, &mut phys) };
        if (r != VK_SUCCESS && r != 1) || phys_count == 0 {
            return Err(format!(
                "vkEnumeratePhysicalDevices: r={r} count={phys_count}"
            ));
        }

        let mut qcount = 8u32;
        let mut qprops: [VkQueueFamilyProperties; 8] = [zeroed(); 8];
        // SAFETY: valid physical device and array of length `qcount`.
        unsafe { get_qprops(phys, &mut qcount, qprops.as_mut_ptr()) };
        let graphics = engine == Engine::Graphics;
        let family = (0..qcount)
            .find(|&i| {
                let flags = qprops[i as usize].queueFlags;
                flags & VK_QUEUE_COMPUTE_BIT != 0
                    && (flags & VK_QUEUE_GRAPHICS_BIT != 0) == graphics
            })
            .ok_or("no compute queue family of that kind")?;

        let mut mprops: VkPhysicalDeviceMemoryProperties = zeroed();
        // SAFETY: valid physical device and output struct.
        unsafe { get_mprops(phys, &mut mprops) };
        let want_flags = VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT | VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT;
        let mem_type = (0..mprops.memoryTypeCount)
            .find(|&i| mprops.memoryTypes[i as usize].propertyFlags & want_flags == want_flags)
            .ok_or("no host-visible VRAM memory type")?;

        let prio = 1.0f32;
        let mut qci: VkDeviceQueueCreateInfo = zeroed();
        qci.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO;
        qci.queueFamilyIndex = family;
        qci.queueCount = 1;
        qci.pQueuePriorities = &prio;
        let ext = VK_KHR_COOPERATIVE_MATRIX_EXTENSION_NAME.as_ptr();
        let mut dci: VkDeviceCreateInfo = zeroed();
        dci.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO;
        dci.queueCreateInfoCount = 1;
        dci.pQueueCreateInfos = &qci;
        dci.enabledExtensionCount = 1;
        dci.ppEnabledExtensionNames = &ext;
        // SAFETY: valid create info and output slot.
        ok("vkCreateDevice", unsafe {
            create_device(phys, &dci, null(), &mut pass.dev)
        })?;

        let mut queue: VkQueue = null_mut();
        // SAFETY: valid device and family index.
        unsafe { get_queue(pass.dev, family, 0, &mut queue) };
        Ok(OpenDev {
            queue,
            family,
            mem_type,
        })
    }

    fn build_pipeline_and_set(
        pass: &mut Pass,
        bufs: [VkBuffer; 3],
    ) -> Result<VkDescriptorSet, String> {
        let (inst, dev) = (pass.inst, pass.dev);
        let create_shader = sym!(inst, PFN_vkCreateShaderModule, c"vkCreateShaderModule");
        let create_dsl = sym!(
            inst,
            PFN_vkCreateDescriptorSetLayout,
            c"vkCreateDescriptorSetLayout"
        );
        let create_pl = sym!(inst, PFN_vkCreatePipelineLayout, c"vkCreatePipelineLayout");
        let create_pipe = sym!(
            inst,
            PFN_vkCreateComputePipelines,
            c"vkCreateComputePipelines"
        );
        let create_dpool = sym!(inst, PFN_vkCreateDescriptorPool, c"vkCreateDescriptorPool");
        let alloc_sets = sym!(
            inst,
            PFN_vkAllocateDescriptorSets,
            c"vkAllocateDescriptorSets"
        );
        let update_sets = sym!(inst, PFN_vkUpdateDescriptorSets, c"vkUpdateDescriptorSets");

        let mut smi: VkShaderModuleCreateInfo = zeroed();
        smi.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO;
        smi.codeSize = PASS_SPV.len();
        smi.pCode = PASS_SPV.as_ptr().cast();
        // SAFETY: valid SPIR-V slice and create info.
        ok("vkCreateShaderModule", unsafe {
            create_shader(dev, &smi, null(), &mut pass.shader)
        })?;

        let mut bindings: [VkDescriptorSetLayoutBinding; 3] = [zeroed(); 3];
        for (i, b) in bindings.iter_mut().enumerate() {
            b.binding = i as u32;
            b.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
            b.descriptorCount = 1;
            b.stageFlags = VK_SHADER_STAGE_COMPUTE_BIT;
        }
        let mut dsli: VkDescriptorSetLayoutCreateInfo = zeroed();
        dsli.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO;
        dsli.bindingCount = bindings.len() as u32;
        dsli.pBindings = bindings.as_ptr();
        // SAFETY: valid layout create info.
        ok("vkCreateDescriptorSetLayout", unsafe {
            create_dsl(dev, &dsli, null(), &mut pass.dsl)
        })?;

        let push_range = VkPushConstantRange {
            stageFlags: VK_SHADER_STAGE_COMPUTE_BIT,
            offset: 0,
            size: 8,
        };
        let mut pli: VkPipelineLayoutCreateInfo = zeroed();
        pli.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO;
        pli.setLayoutCount = 1;
        pli.pSetLayouts = &pass.dsl;
        pli.pushConstantRangeCount = 1;
        pli.pPushConstantRanges = &push_range;
        // SAFETY: valid pipeline layout create info.
        ok("vkCreatePipelineLayout", unsafe {
            create_pl(dev, &pli, null(), &mut pass.pl)
        })?;

        let mut stage: VkPipelineShaderStageCreateInfo = zeroed();
        stage.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;
        stage.stage = VK_SHADER_STAGE_COMPUTE_BIT;
        stage.module = pass.shader;
        stage.pName = c"main".as_ptr();
        let mut cpi: VkComputePipelineCreateInfo = zeroed();
        cpi.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO;
        cpi.stage = stage;
        cpi.layout = pass.pl;
        // SAFETY: valid compute pipeline create info.
        ok("vkCreateComputePipelines", unsafe {
            create_pipe(dev, 0, 1, &cpi, null(), &mut pass.pipe)
        })?;

        let psize = VkDescriptorPoolSize {
            type_: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
            descriptorCount: 3,
        };
        let mut dpi: VkDescriptorPoolCreateInfo = zeroed();
        dpi.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO;
        dpi.maxSets = 1;
        dpi.poolSizeCount = 1;
        dpi.pPoolSizes = &psize;
        // SAFETY: valid descriptor pool create info.
        ok("vkCreateDescriptorPool", unsafe {
            create_dpool(dev, &dpi, null(), &mut pass.dpool)
        })?;

        let mut dai: VkDescriptorSetAllocateInfo = zeroed();
        dai.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO;
        dai.descriptorPool = pass.dpool;
        dai.descriptorSetCount = 1;
        dai.pSetLayouts = &pass.dsl;
        let mut set: VkDescriptorSet = 0;
        // SAFETY: valid allocate info.
        ok("vkAllocateDescriptorSets", unsafe {
            alloc_sets(dev, &dai, &mut set)
        })?;

        let infos = bufs.map(|buffer| VkDescriptorBufferInfo {
            buffer,
            offset: 0,
            range: VK_WHOLE_SIZE,
        });
        let mut writes: [VkWriteDescriptorSet; 3] = [zeroed(); 3];
        for (i, wr) in writes.iter_mut().enumerate() {
            wr.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET;
            wr.dstSet = set;
            wr.dstBinding = i as u32;
            wr.descriptorCount = 1;
            wr.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
            wr.pBufferInfo = &infos[i];
        }
        // SAFETY: valid descriptor writes.
        unsafe { update_sets(dev, writes.len() as u32, writes.as_ptr(), 0, null()) };
        Ok(set)
    }

    fn dispatch_and_wait(
        pass: &mut Pass,
        opened: &OpenDev,
        set: VkDescriptorSet,
        shape: Shape,
    ) -> Result<Duration, String> {
        let (inst, dev) = (pass.inst, pass.dev);
        let create_cpool = sym!(inst, PFN_vkCreateCommandPool, c"vkCreateCommandPool");
        let alloc_cbs = sym!(
            inst,
            PFN_vkAllocateCommandBuffers,
            c"vkAllocateCommandBuffers"
        );
        let begin_cb = sym!(inst, PFN_vkBeginCommandBuffer, c"vkBeginCommandBuffer");
        let end_cb = sym!(inst, PFN_vkEndCommandBuffer, c"vkEndCommandBuffer");
        let cmd_bind_pipe = sym!(inst, PFN_vkCmdBindPipeline, c"vkCmdBindPipeline");
        let cmd_bind_sets = sym!(
            inst,
            PFN_vkCmdBindDescriptorSets,
            c"vkCmdBindDescriptorSets"
        );
        let cmd_push = sym!(inst, PFN_vkCmdPushConstants, c"vkCmdPushConstants");
        let cmd_dispatch = sym!(inst, PFN_vkCmdDispatch, c"vkCmdDispatch");
        let create_fence = sym!(inst, PFN_vkCreateFence, c"vkCreateFence");
        let submit = sym!(inst, PFN_vkQueueSubmit, c"vkQueueSubmit");
        let wait_fences = sym!(inst, PFN_vkWaitForFences, c"vkWaitForFences");

        let mut cpool_i: VkCommandPoolCreateInfo = zeroed();
        cpool_i.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO;
        cpool_i.flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT;
        cpool_i.queueFamilyIndex = opened.family;
        // SAFETY: valid command pool create info.
        ok("vkCreateCommandPool", unsafe {
            create_cpool(dev, &cpool_i, null(), &mut pass.cpool)
        })?;

        let mut cai: VkCommandBufferAllocateInfo = zeroed();
        cai.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO;
        cai.commandPool = pass.cpool;
        cai.level = VK_COMMAND_BUFFER_LEVEL_PRIMARY;
        cai.commandBufferCount = 1;
        // SAFETY: valid command buffer allocate info.
        ok("vkAllocateCommandBuffers", unsafe {
            alloc_cbs(dev, &cai, &mut pass.cb)
        })?;

        let mut bi: VkCommandBufferBeginInfo = zeroed();
        bi.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO;
        let push = [shape.k / 16, shape.n / 16];
        let cb = pass.cb;
        // SAFETY: valid command buffer recording sequence.
        unsafe {
            ok("vkBeginCommandBuffer", begin_cb(cb, &bi))?;
            cmd_bind_pipe(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pass.pipe);
            cmd_bind_sets(
                cb,
                VK_PIPELINE_BIND_POINT_COMPUTE,
                pass.pl,
                0,
                1,
                &set,
                0,
                null(),
            );
            cmd_push(
                cb,
                pass.pl,
                VK_SHADER_STAGE_COMPUTE_BIT,
                0,
                8,
                push.as_ptr().cast(),
            );
            cmd_dispatch(cb, shape.m / 16, shape.n / 16, 1);
            ok("vkEndCommandBuffer", end_cb(cb))?;
        }

        let mut fci: VkFenceCreateInfo = zeroed();
        fci.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO;
        // SAFETY: valid fence create info.
        ok("vkCreateFence", unsafe {
            create_fence(dev, &fci, null(), &mut pass.fence)
        })?;

        let mut si: VkSubmitInfo = zeroed();
        si.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO;
        si.commandBufferCount = 1;
        si.pCommandBuffers = &pass.cb;
        let t0 = Instant::now();
        // SAFETY: valid queue, submit info, and unsignalled fence.
        ok("vkQueueSubmit", unsafe {
            submit(opened.queue, 1, &si, pass.fence)
        })?;
        // SAFETY: valid device and live fence.
        ok("vkWaitForFences", unsafe {
            wait_fences(dev, 1, &pass.fence, 1, WAIT_NS)
        })?;
        Ok(t0.elapsed())
    }

    fn check_output(y: &Buf, shape: Shape) -> Result<(), String> {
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
            ));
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
