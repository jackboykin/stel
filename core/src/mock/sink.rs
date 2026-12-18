use std::collections::BTreeMap;
use std::vec;
use std::vec::Vec;

use super::super::dp::aux::{
    Channel, Fault, I2C_MOT, I2C_READ, I2C_WRITE, I2C_WRITE_STATUS, MAX_DATA, NATIVE_READ,
    NATIVE_WRITE, Reply, Request,
};
use super::super::dp::edid::BLOCK;

const ACK: u8 = 0x00;
const DEFER: u8 = 0x20;
const I2C_NACK: u8 = 0x40;

#[derive(Clone, Debug)]
struct SlowWrite {
    device: u8,
    bytes: Vec<u8>,
    left: u32,
}

#[derive(Clone, Copy, Debug)]
struct BusState {
    device: u8,
    reading: bool,
    first: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Sink {
    pub plugged: bool,
    pub dpcd: BTreeMap<u32, u8>,
    pub edid: Vec<u8>,
    pub defers: u32,
    pub slow_writes: u32,
    pub most: usize,
    pub nacks: u32,
    pub lost: u32,
    pub garbled: u32,
    pub live_needs: Option<(u8, u8)>,
    pub seen: Vec<Vec<u8>>,
    pub waited_us: u64,
    deferred: u32,
    writing: Option<SlowWrite>,
    bus: Option<BusState>,
    segment: u8,
    pointer: u8,
}

impl Sink {
    pub fn monitor(edid: Vec<u8>) -> Self {
        let read = [
            (
                0x000,
                &[
                    0x12, 0x0a, 0x84, 0x01, 0x01, 0x00, 0x01, 0x40, 0x02, 0x00, 0x02,
                ][..],
            ),
            (
                0x100,
                &[0x0a, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x01],
            ),
            (0x200, &[0x41, 0x00, 0x77, 0x77, 0x81, 0x03]),
            (0x600, &[0x01]),
        ];
        let dpcd = (read.iter())
            .flat_map(|&(at, bytes)| (at..).zip(bytes.iter().copied()))
            .collect();
        Self {
            plugged: true,
            dpcd,
            edid,
            defers: 2,
            most: MAX_DATA,
            ..Self::default()
        }
    }

    pub fn edid_of(blocks: usize) -> Vec<u8> {
        let mut edid = vec![0; blocks * BLOCK];
        for (i, block) in edid.chunks_mut(BLOCK).enumerate() {
            for (at, byte) in block.iter_mut().enumerate() {
                *byte = (i * 37 + at * 5 + 1) as u8;
            }
            if i == 0 {
                block[..8].copy_from_slice(&[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]);
                block[126] = (blocks - 1) as u8;
            }
            let sum = block[..BLOCK - 1]
                .iter()
                .fold(0u8, |s, &b| s.wrapping_add(b));
            block[BLOCK - 1] = sum.wrapping_neg();
        }
        edid
    }

    pub fn leave_open(&mut self, device: u8, pointer: u8) {
        self.bus = Some(BusState {
            device,
            reading: false,
            first: false,
        });
        self.pointer = pointer;
    }

    fn there(&self, device: u8) -> bool {
        device == 0x50 || device == 0x30 && self.edid.len() > 2 * BLOCK
    }

    fn started(&mut self, device: u8, reading: bool, bare: bool) -> bool {
        let goes_on = matches!(
            self.bus,
            Some(BusState {
                device: d,
                reading: r,
                ..
            }) if d == device && r == reading
        );
        if !goes_on || bare {
            if !reading && self.nacks > 0 {
                self.nacks -= 1;
                return false;
            }
            self.bus = Some(BusState {
                device,
                reading,
                first: true,
            });
        }
        self.there(device)
    }

    fn written(&mut self, device: u8, bytes: &[u8]) {
        let (
            Some(BusState {
                first: first @ true,
                ..
            }),
            [byte, ..],
        ) = (&mut self.bus, bytes)
        else {
            return;
        };
        *first = false;
        match device {
            0x50 => self.pointer = *byte,
            _ => self.segment = *byte,
        }
    }

    pub fn answer(&mut self, request: &[u8]) -> Option<Vec<u8>> {
        self.seen.push(request.to_vec());
        if !self.plugged {
            return None;
        }
        if self.lost > 0 {
            self.lost -= 1;
            return None;
        }
        let &[head, mid, low, ref rest @ ..] = request else {
            return None;
        };
        let command = head >> 4;
        let address = u32::from_be_bytes([0, head & 0xf, mid, low]);
        let (count, data) = match rest {
            [count, data @ ..] => (usize::from(*count) + 1, data),
            [] => (0, &[][..]),
        };
        let reply = match command {
            NATIVE_READ => {
                let mut reply = vec![ACK];
                let dpcd = &self.dpcd;
                reply.extend(
                    (address..)
                        .take(count.min(self.most))
                        .map(|at| dpcd.get(&at).copied().unwrap_or(0)),
                );
                reply
            }
            NATIVE_WRITE => {
                self.dpcd.extend((address..).zip(data.iter().copied()));
                vec![ACK]
            }
            _ => self.i2c(command & !I2C_MOT, address as u8, count, data),
        };
        if command & (NATIVE_WRITE | I2C_MOT) == 0 {
            self.segment = 0;
            self.writing = None;
            self.bus = None;
        }
        Some(reply)
    }

    fn i2c(&mut self, command: u8, device: u8, count: usize, data: &[u8]) -> Vec<u8> {
        match command {
            I2C_WRITE if !self.started(device, false, count == 0) => vec![I2C_NACK],
            I2C_WRITE if self.slow_writes > 0 && !data.is_empty() => {
                self.writing = Some(SlowWrite {
                    device,
                    bytes: data.to_vec(),
                    left: self.slow_writes,
                });
                vec![ACK, 0]
            }
            I2C_WRITE => {
                self.written(device, data);
                vec![ACK]
            }
            I2C_WRITE_STATUS => match self.writing.take() {
                Some(SlowWrite {
                    device: to,
                    bytes,
                    left: 0,
                }) if to == device => {
                    self.written(to, &bytes);
                    vec![ACK]
                }
                Some(SlowWrite {
                    device: to,
                    bytes,
                    left,
                }) if to == device => {
                    self.writing = Some(SlowWrite {
                        device: to,
                        bytes,
                        left: left - 1,
                    });
                    vec![ACK, 0]
                }
                _ => vec![I2C_NACK],
            },
            I2C_READ if !self.started(device, true, count == 0) || device != 0x50 => {
                vec![I2C_NACK]
            }
            I2C_READ if count == 0 => vec![ACK],
            I2C_READ if self.deferred < self.defers => {
                self.deferred += 1;
                vec![DEFER]
            }
            I2C_READ => {
                self.deferred = 0;
                let mut reply = vec![ACK];
                for _ in 0..count.min(self.most) {
                    let at = usize::from(self.segment) * 2 * BLOCK + usize::from(self.pointer);
                    reply.push(self.edid.get(at).copied().unwrap_or(0xff));
                    self.pointer = self.pointer.wrapping_add(1);
                }
                reply
            }
            _ => vec![I2C_NACK],
        }
    }

    pub fn transact(
        &mut self,
        request: &Request<'_>,
        data: &mut [u8; MAX_DATA],
    ) -> Result<(Reply, usize), Fault> {
        let (header, len) = request.header();
        let mut wire = header[..len].to_vec();
        wire.extend_from_slice(request.write);
        let reply = self.answer(&wire).ok_or(Fault::NoReply)?;
        if self.garbled > 0 {
            self.garbled -= 1;
            return Err(Fault::Garbled);
        }
        let (&code, bytes) = reply.split_first().ok_or(Fault::Garbled)?;
        let got = bytes.len().min(MAX_DATA);
        data[..got].copy_from_slice(&bytes[..got]);
        Ok((Reply::from_bits(code >> 4).ok_or(Fault::Garbled)?, got))
    }

    pub fn pause_us(&mut self, us: u32) {
        self.waited_us += u64::from(us);
    }
}

impl Channel for Sink {
    async fn transact(
        &mut self,
        request: &Request<'_>,
        data: &mut [u8; MAX_DATA],
    ) -> Result<(Reply, usize), Fault> {
        Self::transact(self, request, data)
    }

    async fn pause_us(&mut self, us: u32) {
        Self::pause_us(self, us);
    }
}
