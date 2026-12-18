use core::future::Future;

use super::super::error::{Error, ErrorKind};

pub const MAX_DATA: usize = 16;

pub const I2C_WRITE: u8 = 0x0;
pub const I2C_READ: u8 = 0x1;
pub const I2C_WRITE_STATUS: u8 = 0x2;
pub const I2C_MOT: u8 = 0x4;
pub const NATIVE_WRITE: u8 = 0x8;
pub const NATIVE_READ: u8 = 0x9;

/// A request is sent up to 32 times, 400 us apart. The standard asks seven
/// tries of an i2c request and sets none for a native one; monitors in use
/// defer past seven.
pub const TRIES: u32 = 32;
pub const GAP_US: u32 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Ack,
    Nack,
    Defer,
    I2cNack,
    I2cDefer,
}

impl Reply {
    pub const fn from_bits(bits: u8) -> Option<Self> {
        match bits {
            0x0 => Some(Self::Ack),
            0x1 => Some(Self::Nack),
            0x2 => Some(Self::Defer),
            0x4 => Some(Self::I2cNack),
            0x8 => Some(Self::I2cDefer),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub command: u8,
    pub address: u32,
    pub write: &'a [u8],
    pub read: usize,
}

impl Request<'_> {
    pub fn header(&self) -> ([u8; 4], usize) {
        let [low, mid, high, _] = self.address.to_le_bytes();
        let data = self.write.len().max(self.read);
        let header = [
            self.command << 4 | high & 0xf,
            mid,
            low,
            data.wrapping_sub(1) as u8,
        ];
        (header, if data == 0 { 3 } else { 4 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    NoReply,
    Garbled,
    Unplugged,
    Busy,
}

pub trait Channel {
    /// Send `request` once: what the sink answered, and how many data bytes
    /// of the answer were put at the start of `data`.
    fn transact(
        &mut self,
        request: &Request<'_>,
        data: &mut [u8; MAX_DATA],
    ) -> impl Future<Output = Result<(Reply, usize), Fault>>;

    fn pause_us(&mut self, us: u32) -> impl Future<Output = ()>;
}

fn failed(what: &'static str, request: &Request<'_>) -> Error {
    ErrorKind::AuxFailed.at(what, request.address, request.command)
}

async fn settled<C: Channel>(
    ch: &mut C,
    request: &Request<'_>,
    data: &mut [u8; MAX_DATA],
) -> Result<(Reply, usize), Error> {
    let mut what = "aux request";
    for _ in 0..TRIES {
        what = match ch.transact(request, data).await {
            Ok((Reply::Defer, _)) => "sink deferred an aux request each time it was sent",
            Ok(reply) => return Ok(reply),
            Err(Fault::Unplugged) => return Err(failed("sink unplugged", request)),
            Err(Fault::NoReply) => "sink did not reply to an aux request",
            Err(Fault::Garbled) => "sink's aux reply was not one",
            Err(Fault::Busy) => "aux channel was not free",
        };
        ch.pause_us(GAP_US).await;
    }
    Err(failed(what, request))
}

async fn stalled<C: Channel>(
    ch: &mut C,
    stalls: &mut u32,
    what: &'static str,
    request: &Request<'_>,
) -> Result<(), Error> {
    *stalls = stalls.saturating_add(1);
    if *stalls >= TRIES {
        return Err(failed(what, request));
    }
    ch.pause_us(GAP_US).await;
    Ok(())
}

pub async fn read<C: Channel>(ch: &mut C, address: u32, into: &mut [u8]) -> Result<(), Error> {
    let (mut at, mut stalls) = (0, 0);
    while let Some(rest @ [_, ..]) = into.get_mut(at..) {
        let request = Request {
            command: NATIVE_READ,
            address: address.wrapping_add(at as u32),
            write: &[],
            read: rest.len().min(MAX_DATA),
        };
        let mut data = [0; MAX_DATA];
        let (reply, got) = settled(ch, &request, &mut data).await?;
        if reply != Reply::Ack {
            return Err(failed("sink refused a register read", &request));
        }
        let got = got.min(request.read);
        if got == 0 {
            stalled(
                ch,
                &mut stalls,
                "sink gave no bytes of a register read",
                &request,
            )
            .await?;
        }
        for (to, from) in rest.iter_mut().zip(data).take(got) {
            *to = from;
        }
        at = at.saturating_add(got);
    }
    Ok(())
}

pub async fn write<C: Channel>(ch: &mut C, address: u32, bytes: &[u8]) -> Result<(), Error> {
    let mut at = 0u32;
    for chunk in bytes.chunks(MAX_DATA) {
        let request = Request {
            command: NATIVE_WRITE,
            address: address.wrapping_add(at),
            write: chunk,
            read: 0,
        };
        if settled(ch, &request, &mut [0; MAX_DATA]).await? != (Reply::Ack, 0) {
            return Err(failed("sink refused a register write", &request));
        }
        at = at.wrapping_add(chunk.len() as u32);
    }
    Ok(())
}

pub enum Step<'a> {
    Write(u8, &'a [u8]),
    Read(u8, &'a mut [u8]),
}

/// One i2c transfer through the sink: each step in turn, then a stop,
/// which is sent whatever became of the steps. A step begins with its
/// device's address alone: a monitor left in the middle of a transfer took
/// the bytes written next as more of it.
pub async fn i2c<C: Channel>(ch: &mut C, steps: &mut [Step<'_>]) -> Result<(), Error> {
    let mut last = None;
    let done = async {
        for step in steps.iter_mut() {
            match step {
                Step::Write(device, bytes) => {
                    i2c_start(ch, *last.insert(*device), I2C_WRITE).await?;
                    i2c_write(ch, *device, bytes).await?;
                }
                Step::Read(device, into) => {
                    i2c_start(ch, *last.insert(*device), I2C_READ).await?;
                    i2c_read(ch, *device, into).await?;
                }
            }
        }
        Ok::<(), Error>(())
    }
    .await;
    let Some(device) = last else {
        return Ok(());
    };
    let stop = Request {
        command: I2C_READ,
        address: device.into(),
        write: &[],
        read: 0,
    };
    let stopped = settled(ch, &stop, &mut [0; MAX_DATA]).await.map(|_| ());
    done.and(stopped)
}

async fn i2c_start<C: Channel>(ch: &mut C, device: u8, direction: u8) -> Result<(), Error> {
    let request = Request {
        command: direction | I2C_MOT,
        address: device.into(),
        write: &[],
        read: 0,
    };
    let mut stalls = 0;
    loop {
        match settled(ch, &request, &mut [0; MAX_DATA]).await?.0 {
            Reply::Ack => return Ok(()),
            Reply::I2cDefer => {
                stalled(
                    ch,
                    &mut stalls,
                    "i2c bus behind the sink stayed busy",
                    &request,
                )
                .await?
            }
            _ => return Err(failed("no i2c device answered at the address", &request)),
        }
    }
}

/// A write acked with no count is done. Acked with a count, or deferred, it
/// is still being written, and the sink is asked how far it has got.
async fn i2c_write<C: Channel>(ch: &mut C, device: u8, bytes: &[u8]) -> Result<(), Error> {
    for chunk in bytes.chunks(MAX_DATA) {
        let mut request = Request {
            command: I2C_WRITE | I2C_MOT,
            address: device.into(),
            write: chunk,
            read: 0,
        };
        let mut stalls = 0;
        loop {
            match settled(ch, &request, &mut [0; MAX_DATA]).await? {
                (Reply::Ack, 0) => break,
                (Reply::Ack | Reply::I2cDefer, _) => {
                    stalled(
                        ch,
                        &mut stalls,
                        "i2c write through the sink never finished",
                        &request,
                    )
                    .await?;
                    request.command = I2C_WRITE_STATUS | I2C_MOT;
                    request.write = &[];
                }
                _ => return Err(failed("i2c device refused a write", &request)),
            }
        }
    }
    Ok(())
}

async fn i2c_read<C: Channel>(ch: &mut C, device: u8, into: &mut [u8]) -> Result<(), Error> {
    let (mut at, mut stalls) = (0, 0);
    while let Some(rest @ [_, ..]) = into.get_mut(at..) {
        let request = Request {
            command: I2C_READ | I2C_MOT,
            address: device.into(),
            write: &[],
            read: rest.len().min(MAX_DATA),
        };
        let mut data = [0; MAX_DATA];
        let got = match settled(ch, &request, &mut data).await? {
            (Reply::Ack, got) => got.min(request.read),
            (Reply::I2cDefer, _) => 0,
            _ => return Err(failed("i2c device refused a read", &request)),
        };
        if got == 0 {
            stalled(
                ch,
                &mut stalls,
                "i2c read through the sink gave no bytes",
                &request,
            )
            .await?;
        } else {
            stalls = 0;
        }
        for (to, from) in rest.iter_mut().zip(data).take(got) {
            *to = from;
        }
        at = at.saturating_add(got);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::vec;

    use super::super::super::error::ErrorKind;
    use super::super::super::mock::sink::Sink;
    use super::super::super::step;
    use super::*;

    fn run<T>(task: impl Future<Output = T>) -> T {
        step::drive(task, || ())
    }

    #[test]
    fn a_request_goes_on_the_wire_as_command_address_and_count() {
        let request = |command, address, write: &'static [u8], read| Request {
            command,
            address,
            write,
            read,
        };
        let header = |r: Request<'_>| {
            let (bytes, len) = r.header();
            bytes[..len].to_vec()
        };
        assert_eq!(
            header(request(NATIVE_READ, 0x2_2f0e, &[], 16)),
            [0x92, 0x2f, 0x0e, 15]
        );
        assert_eq!(
            header(request(NATIVE_WRITE, 0x102, &[1, 2, 3], 0)),
            [0x80, 0x01, 0x02, 2]
        );
        assert_eq!(
            header(request(I2C_READ | I2C_MOT, 0x50, &[], 1)),
            [0x50, 0, 0x50, 0]
        );
        assert_eq!(header(request(I2C_READ, 0x50, &[], 0)), [0x10, 0, 0x50]);
    }

    #[test]
    fn registers_are_read_across_requests_short_answers_and_lost_replies() {
        let mut sink = Sink::monitor(vec![]);
        (sink.most, sink.lost) = (5, 2);
        let mut caps = [0xee; 20];
        run(read(&mut sink, 0, &mut caps)).unwrap();
        assert_eq!(caps[..11], [0x12, 0x0a, 0x84, 1, 1, 0, 1, 0x40, 2, 0, 2]);
        assert_eq!(caps[11..], [0; 9]);
        let asked: vec::Vec<_> = sink.seen[2..].iter().map(|r| (r[2], r[3])).collect();
        assert_eq!(asked, [(0, 15), (5, 14), (10, 9), (15, 4)]);
        assert_eq!(sink.waited_us, 2 * u64::from(GAP_US));
    }

    #[test]
    fn registers_are_written_sixteen_bytes_a_request() {
        let mut sink = Sink::monitor(vec![]);
        let bytes: vec::Vec<u8> = (1..=20).collect();
        run(write(&mut sink, 0x100, &bytes)).unwrap();
        let mut back = [0; 20];
        run(read(&mut sink, 0x100, &mut back)).unwrap();
        assert_eq!(back[..], bytes[..]);
        assert_eq!(sink.seen[0][..4], [0x80, 0x01, 0x00, 15]);
        assert_eq!(sink.seen[1][..4], [0x80, 0x01, 0x10, 3]);
    }

    #[test]
    fn a_sink_that_never_replies_is_given_up_on_and_an_unplugged_one_at_once() {
        let mut sink = Sink::monitor(vec![]);
        sink.lost = u32::MAX;
        let silent = run(read(&mut sink, 0, &mut [0; 1])).unwrap_err();
        assert_eq!(
            (silent.kind, sink.seen.len()),
            (ErrorKind::AuxFailed, TRIES as usize)
        );

        struct Unplugged(u32);
        impl Channel for Unplugged {
            async fn transact(
                &mut self,
                _: &Request<'_>,
                _: &mut [u8; MAX_DATA],
            ) -> Result<(Reply, usize), Fault> {
                self.0 += 1;
                Err(Fault::Unplugged)
            }
            async fn pause_us(&mut self, _: u32) {}
        }
        let mut gone = Unplugged(0);
        assert_eq!(
            run(read(&mut gone, 0, &mut [0; 1])).unwrap_err().kind,
            ErrorKind::AuxFailed
        );
        assert_eq!(gone.0, 1);
    }

    #[test]
    fn an_i2c_write_is_waited_out_before_the_read_after_it() {
        let mut sink = Sink::monitor(Sink::edid_of(2));
        sink.slow_writes = 3;
        let mut bytes = [0; 4];
        let offset = [0x80];
        run(i2c(
            &mut sink,
            &mut [Step::Write(0x50, &offset), Step::Read(0x50, &mut bytes)],
        ))
        .unwrap();
        assert_eq!(bytes[..], sink.edid[0x80..0x84]);
        let commands: vec::Vec<u8> = sink.seen.iter().map(|r| r[0] >> 4).collect();
        let write = I2C_WRITE | I2C_MOT;
        let status = I2C_WRITE_STATUS | I2C_MOT;
        let read = I2C_READ | I2C_MOT;
        assert_eq!(
            commands,
            [
                write, write, status, status, status, status, read, read, read, read, I2C_READ
            ]
        );
    }

    #[test]
    fn a_transfer_left_open_by_another_does_not_swallow_the_next() {
        let mut sink = Sink::monitor(Sink::edid_of(1));
        sink.leave_open(0x50, 106);
        let mut bytes = [0; 4];
        run(i2c(
            &mut sink,
            &mut [Step::Write(0x50, &[0]), Step::Read(0x50, &mut bytes)],
        ))
        .unwrap();
        assert_eq!(bytes[..], sink.edid[..4]);
    }

    #[test]
    fn a_transfer_is_stopped_though_its_device_refuses() {
        let mut sink = Sink::monitor(Sink::edid_of(1));
        let refused = run(i2c(&mut sink, &mut [Step::Write(0x37, &[0])])).unwrap_err();
        assert_eq!(refused.kind, ErrorKind::AuxFailed);
        assert_eq!(sink.seen.last().unwrap()[..], [I2C_READ << 4, 0, 0x37]);
    }
}
