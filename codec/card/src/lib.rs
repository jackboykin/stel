mod av1;
mod h264;

use stel_codec::{Judged, Nv12};
use stel_core::gc::v12_0_cb_defs::{ADDR3_64KB_2D, ADDR3_LINEAR};
use stel_core::iface::{Blocks, Engine, IndirectBuffer, Interface, MemType, Memory, Queue};
use stel_vk::video::{self, Buffers, Codec, Layout, Session};

const DECODE_NS: u64 = 1_000_000_000;
/// A side, in 8-bit samples, of the block a 64 KiB 2d swizzle is made of.
const BLOCK: u32 = 256;

/// Why a stream was not judged.
enum Failed {
    Stream(String),
    /// The card answers no more, so no later stream is tried.
    Card(String),
}

impl From<String> for Failed {
    fn from(why: String) -> Self {
        Failed::Stream(why)
    }
}

#[derive(Default)]
struct StreamTally {
    taken: usize,
    pictures: usize,
    wrong: usize,
}

pub fn streams(
    card: &mut dyn Interface,
    streams: impl IntoIterator<Item = (String, Result<Vec<u8>, String>)>,
) -> Result<(), String> {
    let queue = card
        .create_queue(Engine::Video)
        .map_err(|e| format!("video queue: {e}"))?;
    let mut tally = StreamTally::default();
    for (n, (name, bytes)) in streams.into_iter().enumerate() {
        let handle = 0x5354_0000 + n as u32;
        let bytes = bytes.map_err(Failed::Stream);
        match bytes.and_then(|b| stream(card, &queue, &b, handle)) {
            Ok(Some(judged)) => {
                tally.taken += 1;
                tally.pictures += judged.pictures;
                tally.wrong += usize::from(judged.right != judged.pictures);
                println!(
                    "{name}: {} of {} pictures right",
                    judged.right, judged.pictures
                );
                if let Some(first) = judged.first {
                    println!("  {first}");
                }
            }
            Ok(None) => println!("{name}: passed over"),
            Err(Failed::Stream(e)) => {
                tally.wrong += 1;
                println!("{name}: {e}");
            }
            Err(Failed::Card(e)) => {
                tally.wrong += 1;
                println!("{name}: {e}");
                break;
            }
        }
    }
    card.destroy_queue(queue)
        .map_err(|e| format!("queue's end: {e}"))?;
    println!(
        "{} streams decoded, {} pictures; {} streams wrong",
        tally.taken, tally.pictures, tally.wrong
    );
    match tally.wrong {
        0 => Ok(()),
        wrong => Err(format!("{wrong} streams wrong")),
    }
}

const fn nv12(pitch: u32, rows: u32, swizzle: u32) -> Layout {
    Layout {
        luma: video::Plane {
            offset: 0,
            pitch,
            rows,
        },
        chroma: video::Plane {
            offset: pitch * rows,
            pitch,
            rows: rows / 2,
        },
        swizzle,
    }
}

struct Room {
    mem: Memory,
    message: u64,
    package: u64,
    bitstream: u64,
    bitstream_bytes: u64,
    outputs: u64,
    layout: Layout,
    refs: u64,
    dpb: Layout,
}

impl Room {
    fn output(&self, slot: usize) -> u64 {
        self.outputs + slot as u64 * u64::from(self.layout.bytes()).next_multiple_of(1 << 16)
    }

    fn reference(&self, slot: usize) -> u64 {
        self.refs + slot as u64 * u64::from(self.dpb.bytes()).next_multiple_of(1 << 16)
    }

    fn write(&self, va: u64, bytes: &[u8]) -> Result<(), String> {
        let within = self.mem.write((va - self.mem.va) as usize, bytes);
        within
            .then_some(())
            .ok_or("a write past the stream's memory".into())
    }

    fn read(&self, va: u64, bytes: usize) -> Result<Vec<u8>, String> {
        let mut out = vec![0; bytes];
        let within = self.mem.read((va - self.mem.va) as usize, &mut out);
        within
            .then_some(out)
            .ok_or("a read past the stream's memory".into())
    }
}

struct Block<'a> {
    card: &'a mut dyn Interface,
    queue: &'a Queue,
    room: Room,
    session: Session,
    message: Vec<u8>,
}

fn stream(
    card: &mut dyn Interface,
    queue: &Queue,
    bytes: &[u8],
    handle: u32,
) -> Result<Option<Judged>, Failed> {
    if bytes.starts_with(b"DKIF") {
        av1::stream(card, queue, bytes, handle)
    } else {
        h264::stream(card, queue, bytes, handle)
    }
}

fn judged(
    card: &mut dyn Interface,
    queue: &Queue,
    handle: u32,
    codec: Codec,
    (width, height): (u32, u32),
    bytes: usize,
    judge: impl FnOnce(&mut Block<'_>) -> Result<Judged, Failed>,
) -> Result<Judged, Failed> {
    let session = Session {
        handle,
        codec,
        width,
        height,
        contexts: codec.slots(),
    };
    let slots = u64::from(codec.slots());
    let layout = nv12(
        width.next_multiple_of(256),
        height.next_multiple_of(64),
        ADDR3_LINEAR,
    );
    let dpb = nv12(
        width.next_multiple_of(2 * BLOCK),
        height.next_multiple_of(BLOCK),
        ADDR3_64KB_2D,
    );
    let piece = |bytes: u64| bytes.next_multiple_of(1 << 16);
    let context = piece(session.context_bytes().into());
    let bitstream_bytes = piece(bytes as u64 + video::BITSTREAM_BYTES_ALIGN);
    let outputs = context + (1 << 16) + bitstream_bytes;
    let refs = outputs + slots * piece(layout.bytes().into());
    let total = refs + slots * piece(dpb.bytes().into());
    let mem = card
        .alloc(total, Blocks::Any, MemType::Nc)
        .map_err(|e| format!("alloc: {e}"))?;
    let room = Room {
        message: mem.va + context,
        package: mem.va
            + context
            + (video::MESSAGE_BYTES as u64).next_multiple_of(video::MESSAGE_ALIGN),
        bitstream: mem.va + context + (1 << 16),
        bitstream_bytes,
        outputs: mem.va + outputs,
        layout,
        refs: mem.va + refs,
        dpb,
        mem,
    };
    let mut block = Block {
        card,
        queue,
        room,
        session,
        message: vec![0; video::MESSAGE_BYTES],
    };
    let judged = block.create().and_then(|()| judge(&mut block));
    let freed = block.card.free(block.room.mem);
    let judged = judged?;
    freed.map_err(|e| format!("free: {e}"))?;
    Ok(judged)
}

impl Block<'_> {
    fn create(&mut self) -> Result<(), Failed> {
        let (context, message) = (self.room.mem.va, self.room.message);
        let zeros = vec![0; self.session.context_bytes() as usize];
        self.room.write(context, &zeros)?;
        let at = context + u64::from(video::CODEC_CONTEXT_AT);
        self.room.write(at, &self.session.codec_context())?;
        let package = video::create(&self.session, context, message, &mut self.message);
        self.submit(&package, "create")
    }

    fn bitstream(&self, bytes: &[u8]) -> Result<u32, Failed> {
        let room = &self.room;
        let padded = bytes
            .len()
            .next_multiple_of(video::BITSTREAM_BYTES_ALIGN as usize);
        if padded as u64 > room.bitstream_bytes {
            return Err(Failed::Stream("a picture larger than its room".into()));
        }
        room.write(room.bitstream, bytes)?;
        room.write(
            room.bitstream + bytes.len() as u64,
            &vec![0; padded - bytes.len()],
        )?;
        Ok(padded as u32)
    }

    fn buffers(&self, bitstream_bytes: u32, slot: usize) -> Buffers {
        let room = &self.room;
        Buffers {
            context: room.mem.va,
            message: room.message,
            bitstream: room.bitstream,
            bitstream_bytes,
            target: room.output(slot),
            setup: room.reference(slot),
        }
    }

    fn output(&self, slot: usize) -> Result<Nv12, Failed> {
        let l = self.room.layout;
        let plane = |p: video::Plane| (p.offset as usize, p.pitch as usize);
        Ok(Nv12 {
            bytes: self.room.read(self.room.output(slot), l.bytes() as usize)?,
            luma: plane(l.luma),
            chroma: plane(l.chroma),
        })
    }

    fn submit(&mut self, package: &video::Package, what: &str) -> Result<(), Failed> {
        let room = &self.room;
        room.write(room.message, &self.message)?;
        let words: Vec<u8> = package.iter().flat_map(|w| w.to_le_bytes()).collect();
        room.write(room.package, &words)?;
        let ib = IndirectBuffer {
            va: room.package,
            dwords: package.len() as u32,
        };
        let seq = self.card.submit(self.queue, &[ib]);
        match seq.and_then(|seq| self.card.wait(self.queue, seq, DECODE_NS)) {
            Ok(true) => Ok(()),
            Ok(false) => Err(Failed::Card(format!("{what}: the block hangs"))),
            Err(e) => Err(Failed::Card(format!("{what}: {e}"))),
        }
    }
}
