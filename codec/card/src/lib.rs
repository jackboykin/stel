use stel_codec::Error;
use stel_codec::h264::{self, CodedPicture, Judged, Nv12, Other};
use stel_codec_std::h264 as std_h264;
use stel_core::gc::v12_0_cb_defs::{ADDR3_64KB_2D, ADDR3_LINEAR};
use stel_core::iface::{Blocks, Engine, IndirectBuffer, Interface, MemType, Memory, Queue};
use stel_vk::video::{self, Buffers, Layout, Session, h264 as card_h264};

const SLOTS: usize = card_h264::SLOTS as usize;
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

pub fn streams(
    card: &mut dyn Interface,
    streams: impl IntoIterator<Item = (String, Result<Vec<u8>, String>)>,
) -> Result<(), String> {
    let queue = card
        .create_queue(Engine::Video)
        .map_err(|e| format!("video queue: {e}"))?;
    let (mut taken, mut pictures, mut wrong) = (0, 0, 0);
    for (n, (name, bytes)) in streams.into_iter().enumerate() {
        let handle = 0x5354_0000 + n as u32;
        let bytes = bytes.map_err(Failed::Stream);
        match bytes.and_then(|b| stream(card, &queue, &b, handle)) {
            Ok(Some(judged)) => {
                (taken, pictures) = (taken + 1, pictures + judged.pictures);
                wrong += usize::from(judged.right != judged.pictures);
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
                wrong += 1;
                println!("{name}: {e}");
            }
            Err(Failed::Card(e)) => {
                wrong += 1;
                println!("{name}: {e}");
                break;
            }
        }
    }
    card.destroy_queue(queue)
        .map_err(|e| format!("queue's end: {e}"))?;
    println!("{taken} streams decoded, {pictures} pictures; {wrong} streams wrong");
    match wrong {
        0 => Ok(()),
        _ => Err(format!("{wrong} streams wrong")),
    }
}

fn takes(stream: &[u8]) -> Result<Option<(u32, u32)>, Error> {
    let mut size = (0, 0);
    let whole = h264::whole(stream, |sps| {
        size.0 = size.0.max(sps.pic_width_in_mbs() * 16);
        size.1 = size.1.max(sps.frame_height_in_mbs() * 16);
        std_h264::sps(sps).is_some_and(|sps| card_h264::Sps::from(&sps).taken())
    })?;
    Ok(whole.then_some(size))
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
    let Some((width, height)) = takes(bytes).map_err(|e| format!("syntax: {e:?}"))? else {
        return Ok(None);
    };
    let session = Session {
        handle,
        width,
        height,
        contexts: SLOTS as u32,
    };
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
    let bitstream_bytes = piece(bytes.len() as u64 + video::BITSTREAM_BYTES_ALIGN);
    let outputs = context + (1 << 16) + bitstream_bytes;
    let refs = outputs + SLOTS as u64 * piece(layout.bytes().into());
    let total = refs + SLOTS as u64 * piece(dpb.bytes().into());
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
    let judged = block.create().and_then(|()| h264::judge(&mut block, bytes));
    let freed = block.card.free(block.room.mem);
    let judged = judged?;
    freed.map_err(|e| format!("free: {e}"))?;
    Ok(Some(judged))
}

impl Block<'_> {
    fn create(&mut self) -> Result<(), Failed> {
        let (context, message) = (self.room.mem.va, self.room.message);
        let zeros = vec![0; self.session.context_bytes() as usize];
        self.room.write(context, &zeros)?;
        let package = video::create(&self.session, context, message, &mut self.message);
        self.submit(&package, "create")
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

impl Other for Block<'_> {
    type Error = Failed;

    fn decode(&mut self, p: &CodedPicture) -> Result<(), Failed> {
        let room = &self.room;
        let bytes = p.slices.len();
        let pad = bytes.next_multiple_of(video::BITSTREAM_BYTES_ALIGN as usize) - bytes;
        if (bytes + pad) as u64 > room.bitstream_bytes {
            return Err(Failed::Stream("a picture larger than its room".into()));
        }
        room.write(room.bitstream, &p.slices)?;
        room.write(room.bitstream + bytes as u64, &vec![0; pad])?;
        let mut refs: card_h264::References = [None; _];
        for r in &p.refs {
            let held = refs
                .get_mut(r.slot)
                .ok_or("a reference past the last slot".to_string())?;
            *held = Some(card_h264::Reference {
                va: room.reference(r.slot),
                frame_num: r.frame_num,
                long_term: r.long_term,
                order_cnt: r.order_cnt,
                fields: r.fields,
                non_existing: r.non_existing,
            });
        }
        let slot = p.slice.slot;
        let at = Buffers {
            context: room.mem.va,
            message: room.message,
            bitstream: room.bitstream,
            bitstream_bytes: (bytes + pad) as u32,
            target: room.output(slot),
            setup: room.reference(slot),
        };
        let sps = std_h264::sps(&p.sps).ok_or("a level with no name".to_string())?;
        let (sps, pps) = (
            card_h264::Sps::from(&sps),
            card_h264::Pps::from(&std_h264::pps(&p.pps)),
        );
        let lists = |m: &Option<_>| m.as_ref().map(std_h264::lists);
        let lists = (
            lists(&p.sps.seq_scaling_matrix),
            lists(&p.pps.pic_scaling_matrix),
        );
        let scaling = card_h264::Scaling::of(lists.0.as_ref(), lists.1.as_ref());
        let picture = card_h264::Picture {
            sps: &sps,
            pps: &pps,
            scaling: &scaling,
            frame_num: p.slice.header.frame_num.into(),
            order_cnt: p.slice.field_order_cnt,
            slot: slot as u8,
            refs: &refs,
        };
        let layouts = (&room.dpb, &room.layout);
        let package = card_h264::decode(&self.session, &at, layouts, &picture, &mut self.message);
        self.submit(&package, "decode")
    }

    fn read(&mut self, slot: usize) -> Result<Nv12, Failed> {
        let l = self.room.layout;
        let plane = |p: video::Plane| (p.offset as usize, p.pitch as usize);
        Ok(Nv12 {
            bytes: self.room.read(self.room.output(slot), l.bytes() as usize)?,
            luma: plane(l.luma),
            chroma: plane(l.chroma),
        })
    }
}
