use stel_codec::h264::{self, Marking, Pictures, Stored};
use stel_codec::{Error, Picture, Plane};
use stel_core::gc::v12_0_cb_defs::{ADDR3_64KB_2D, ADDR3_LINEAR};
use stel_core::iface::{Blocks, Engine, IndirectBuffer, Interface, MemType, Memory, Queue};
use stel_vk::video::{self, Buffers, Layout, Session, h264 as card_h264};

const SLOTS: usize = card_h264::SLOTS as usize;
const DECODE_NS: u64 = 1_000_000_000;
/// A side, in 8-bit samples, of the block a 64 KiB 2d swizzle is made of.
const BLOCK: u32 = 256;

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
        let decoded = bytes.and_then(|b| stream(card, &queue, &b, handle));
        match decoded {
            Ok(Some((right, of))) => {
                (taken, pictures) = (taken + 1, pictures + of);
                wrong += usize::from(right != of);
                println!("{name}: {right} of {of} pictures right");
            }
            Ok(None) => println!("{name}: passed over"),
            Err(e) => {
                wrong += 1;
                println!("{name}: {e}");
                if e.contains("hangs") {
                    break;
                }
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
    let mut pictures = Pictures::new();
    let mut size = (0, 0);
    for unit in h264::nal_units(stream) {
        let data = unit?.nal_unit;
        if matches!(h264::nal_unit(data)?.nal_unit_type, 2..=4 | 14 | 15 | 20) {
            return Ok(None);
        }
        if pictures.nal_unit(data)?.slice.is_none() {
            continue;
        }
        let (Some(sps), Some(pps)) = (pictures.seq_parameter_set(), pictures.pic_parameter_set())
        else {
            continue;
        };
        if !card_h264::Sps::from(sps).taken() || pps.slice_groups.is_some() {
            return Ok(None);
        }
        size.0 = size.0.max(sps.pic_width_in_mbs() * 16);
        size.1 = size.1.max(sps.frame_height_in_mbs() * 16);
    }
    Ok(Some(size))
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

struct Pending {
    sps: card_h264::Sps,
    pps: card_h264::Pps,
    scaling: card_h264::Scaling,
    frame_num: u32,
    order_cnt: [i32; 2],
    slot: usize,
    refs: Vec<card_h264::Reference>,
    slices: Vec<u8>,
}

fn stream(
    card: &mut dyn Interface,
    queue: &Queue,
    bytes: &[u8],
    handle: u32,
) -> Result<Option<(usize, usize)>, String> {
    let Some((width, height)) = takes(bytes).map_err(|e| format!("syntax: {e:?}"))? else {
        return Ok(None);
    };
    let session = Session {
        handle,
        width,
        height,
        slots: SLOTS as u32,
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
    let result = decode_stream(card, queue, &room, &session, bytes);
    card.free(room.mem).map_err(|e| format!("free: {e}"))?;
    result.map(Some)
}

fn decode_stream(
    card: &mut dyn Interface,
    queue: &Queue,
    room: &Room,
    session: &Session,
    bytes: &[u8],
) -> Result<(usize, usize), String> {
    let mut at = Buffers {
        context: room.mem.va,
        message: room.message,
        bitstream: room.bitstream,
        bitstream_bytes: 0,
        target: 0,
        setup: 0,
    };
    let mut message = vec![0; video::MESSAGE_BYTES];
    room.write(room.mem.va, &vec![0; session.context_bytes() as usize])?;
    let package = video::create(session, at.context, at.message, &mut message);
    submit(card, queue, room, &message, &package, "create")?;

    let mut pictures = Pictures::new();
    let mut decoder = h264::Decoder::new();
    let (mut pending, mut card_out, mut cpu_out) = (None::<Pending>, Vec::new(), Vec::new());
    let (mut right, mut compared) = (0, 0);
    let units = h264::nal_units(bytes).map(|u| u.map(|u| Some(u.nal_unit)));
    for unit in units.chain([Ok(None)]) {
        let unit = unit.map_err(|e| format!("syntax: {e:?}"))?;
        let (step_output, slice) = match unit {
            Some(unit) => {
                cpu_out.extend(decoder.nal_unit(unit).map_err(|e| format!("cpu: {e:?}"))?);
                let step = pictures
                    .nal_unit(unit)
                    .map_err(|e| format!("syntax: {e:?}"))?;
                if step.ended {
                    finish(
                        card,
                        queue,
                        room,
                        session,
                        &mut at,
                        &mut message,
                        pending.take(),
                    )?;
                }
                (step.output, step.slice.map(|s| (s, unit)))
            }
            None => {
                cpu_out.extend(decoder.end_of_stream().map_err(|e| format!("cpu: {e:?}"))?);
                let output = pictures
                    .end_of_stream()
                    .map_err(|e| format!("syntax: {e:?}"))?;
                finish(
                    card,
                    queue,
                    room,
                    session,
                    &mut at,
                    &mut message,
                    pending.take(),
                )?;
                (output, None)
            }
        };
        for stored in step_output {
            let sps = pictures
                .seq_parameter_set()
                .ok_or("output before a sequence")?;
            card_out.push(read_picture(room, sps, stored)?);
        }
        if let Some((slice, unit)) = slice {
            if slice.first {
                pending = Some(begin(&pictures, &slice)?);
            }
            let p = pending.as_mut().ok_or("a slice outside a picture")?;
            p.slices.extend([0, 0, 1]);
            p.slices.extend(unit);
        }
        let n = card_out.len().min(cpu_out.len());
        for (card_picture, cpu_picture) in card_out.drain(..n).zip(cpu_out.drain(..n)) {
            match differs(&card_picture, &cpu_picture) {
                None => right += 1,
                Some(why) if compared == right => println!("  picture {compared}: {why}"),
                Some(_) => {}
            }
            compared += 1;
        }
    }
    if card_out.len() != cpu_out.len() {
        return Err(format!(
            "{} pictures from the card and {} from the cpu left over",
            card_out.len(),
            cpu_out.len()
        ));
    }
    Ok((right, compared))
}

fn begin(pictures: &Pictures, slice: &h264::Slice) -> Result<Pending, String> {
    let (sps, pps) = match (pictures.seq_parameter_set(), pictures.pic_parameter_set()) {
        (Some(sps), Some(pps)) => (sps, pps),
        _ => return Err("a slice before its parameter sets".into()),
    };
    let refs = pictures
        .frame_buffers()
        .iter()
        .enumerate()
        .filter_map(|(slot, buffer)| {
            let fields = buffer.fields.map(|f| f.marking != Marking::Unused);
            let long_term = buffer.fields.iter().any(|f| f.marking == Marking::LongTerm);
            (fields != [false; 2]).then_some(card_h264::Reference {
                slot: slot as u8,
                va: 0,
                frame_num: if long_term {
                    buffer.long_term_frame_idx
                } else {
                    buffer.frame_num
                },
                long_term,
                order_cnt: buffer.fields.map(|f| f.order_cnt),
                fields,
                non_existing: buffer.non_existing,
            })
        });
    Ok(Pending {
        sps: sps.into(),
        pps: pps.into(),
        scaling: card_h264::Scaling::of(
            sps.seq_scaling_matrix.as_ref(),
            pps.pic_scaling_matrix.as_ref(),
        ),
        frame_num: slice.header.frame_num.into(),
        order_cnt: slice.field_order_cnt,
        slot: slice.slot,
        refs: refs.collect(),
        slices: Vec::new(),
    })
}

fn finish(
    card: &mut dyn Interface,
    queue: &Queue,
    room: &Room,
    session: &Session,
    at: &mut Buffers,
    message: &mut [u8],
    pending: Option<Pending>,
) -> Result<(), String> {
    let Some(mut p) = pending else {
        return Ok(());
    };
    let padded = p
        .slices
        .len()
        .next_multiple_of(video::BITSTREAM_BYTES_ALIGN as usize);
    p.slices.resize(padded, 0);
    if p.slices.len() as u64 > room.bitstream_bytes {
        return Err("a picture larger than its room".into());
    }
    room.write(room.bitstream, &p.slices)?;
    for r in &mut p.refs {
        r.va = room.reference(r.slot.into());
    }
    at.bitstream_bytes = p.slices.len() as u32;
    at.target = room.output(p.slot);
    at.setup = room.reference(p.slot);
    let picture = card_h264::Picture {
        sps: &p.sps,
        pps: &p.pps,
        scaling: &p.scaling,
        frame_num: p.frame_num,
        order_cnt: p.order_cnt,
        slot: p.slot as u8,
        refs: &p.refs,
    };
    let package = card_h264::decode(session, at, (&room.dpb, &room.layout), &picture, message);
    submit(card, queue, room, message, &package, "decode")
}

fn submit(
    card: &mut dyn Interface,
    queue: &Queue,
    room: &Room,
    message: &[u8],
    package: &video::Package,
    what: &str,
) -> Result<(), String> {
    room.write(room.message, message)?;
    let words: Vec<u8> = package.iter().flat_map(|w| w.to_le_bytes()).collect();
    room.write(room.package, &words)?;
    let ib = IndirectBuffer {
        va: room.package,
        dwords: package.len() as u32,
    };
    let seq = card
        .submit(queue, &[ib])
        .map_err(|e| format!("{what}: {e}"))?;
    match card.wait(queue, seq, DECODE_NS) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("{what}: the block hangs")),
        Err(e) => Err(format!("{what}: {e}")),
    }
}

fn read_picture(
    room: &Room,
    sps: &h264::SeqParameterSet,
    stored: Stored,
) -> Result<Picture, String> {
    let l = room.layout;
    let nv12 = room.read(room.output(stored.slot), l.bytes() as usize)?;
    let (luma, chroma) = nv12.split_at(l.chroma.offset as usize);
    let (crop_x, crop_y) = sps.crop_unit();
    let crop = sps.frame_cropping;
    let left = crop.map_or(0, |c| c.frame_crop_left_offset * crop_x) as usize;
    let top = crop.map_or(0, |c| c.frame_crop_top_offset * crop_y) as usize;
    let (width, height) = sps.cropped_size();
    let (width, height, pitch) = (width as usize, height as usize, l.luma.pitch as usize);
    let plane = |sub: usize, sample: &dyn Fn(usize, usize) -> u8| {
        let (left, top, width, height) = (left / sub, top / sub, width / sub, height / sub);
        let rows = (top..top + height).filter(|row| stored.fields[row % 2]);
        let samples: Vec<u16> = rows
            .flat_map(|y| (left..left + width).map(move |x| (x, y)))
            .map(|(x, y)| sample(x, y).into())
            .collect();
        Plane {
            width,
            height: samples.len() / width.max(1),
            samples,
        }
    };
    Ok(Picture {
        depth: 8,
        planes: vec![
            plane(1, &|x, y| luma[y * pitch + x]),
            plane(2, &|x, y| chroma[y * pitch + 2 * x]),
            plane(2, &|x, y| chroma[y * pitch + 2 * x + 1]),
        ],
    })
}

fn differs(card: &Picture, cpu: &Picture) -> Option<String> {
    for (n, (a, b)) in card.planes.iter().zip(&cpu.planes).enumerate() {
        if (a.width, a.height) != (b.width, b.height) {
            return Some(format!(
                "plane {n} is {}x{}, not {}x{}",
                a.width, a.height, b.width, b.height
            ));
        }
        if let Some(at) = a.samples.iter().zip(&b.samples).position(|(x, y)| x != y) {
            let wrong = a
                .samples
                .iter()
                .zip(&b.samples)
                .filter(|(x, y)| x != y)
                .count();
            return Some(format!(
                "plane {n} first differs at ({}, {}): {} where the cpu has {}; {wrong} of {} samples differ",
                at % a.width,
                at / a.width,
                a.samples[at],
                b.samples[at],
                a.samples.len()
            ));
        }
    }
    None
}
