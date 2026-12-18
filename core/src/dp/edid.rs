pub use super::super::edid::BLOCK;
use super::super::error::{Error, ErrorKind};
use super::aux::{self, Channel, Step};

const EDID: u8 = 0x50;
const SEGMENT: u8 = 0x30;
const HEADER: [u8; 8] = [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0];
const EXTENSIONS: usize = 126;
/// How many times a block is read before the edid is held broken: a monitor
/// with no signal refused a transfer's first write and took the second.
const TRIES: u32 = 4;

pub async fn read<C: Channel>(ch: &mut C, into: &mut [u8]) -> Result<usize, Error> {
    let mut blocks = 1;
    let mut index = 0;
    while index < blocks {
        let Some(block) = into.as_chunks_mut::<BLOCK>().0.get_mut(index) else {
            break;
        };
        let mut tries = 0u32;
        while let Err(broken) = read_block(ch, index, block).await.and_then(|()| {
            let sum = block.iter().fold(0u8, |sum, &b| sum.wrapping_add(b));
            match sum == 0 && (index != 0 || block.starts_with(&HEADER)) {
                true => Ok(()),
                false => Err(ErrorKind::SinkInvalid.at("byte sum of edid block", index, sum)),
            }
        }) {
            tries = tries.saturating_add(1);
            if tries >= TRIES {
                return Err(broken);
            }
        }
        if index == 0 {
            blocks = blocks.saturating_add(usize::from(block[EXTENSIONS]));
        }
        index = index.saturating_add(1);
    }
    Ok(index.saturating_mul(BLOCK))
}

async fn read_block<C: Channel>(ch: &mut C, index: usize, into: &mut [u8]) -> Result<(), Error> {
    let segment = [(index / 2) as u8];
    let offset = [(index % 2 * BLOCK) as u8];
    let mut steps = [
        Step::Write(SEGMENT, &segment),
        Step::Write(EDID, &offset),
        Step::Read(EDID, into),
    ];
    // A sink with one segment need not have the segment pointer at all.
    let from = usize::from(segment == [0]);
    aux::i2c(ch, &mut steps[from..]).await
}

#[cfg(test)]
mod tests {
    use core::future::Future;
    use std::vec;

    use super::super::super::error::ErrorKind;
    use super::super::super::mock::sink::Sink;
    use super::super::super::step;
    use super::*;

    fn run<T>(task: impl Future<Output = T>) -> T {
        step::drive(task, || ())
    }

    #[test]
    fn an_edid_is_read_whole_through_every_segment() {
        for blocks in [1, 2, 5] {
            let mut sink = Sink::monitor(Sink::edid_of(blocks));
            sink.most = 7;
            let mut edid = vec![0xee; 8 * BLOCK];
            assert_eq!(run(read(&mut sink, &mut edid)), Ok(blocks * BLOCK));
            assert_eq!(edid[..blocks * BLOCK], sink.edid[..]);
        }
    }

    #[test]
    fn an_edid_is_read_as_far_as_there_is_room_for_whole_blocks() {
        let mut sink = Sink::monitor(Sink::edid_of(3));
        let mut edid = vec![0; 2 * BLOCK + 100];
        assert_eq!(run(read(&mut sink, &mut edid)), Ok(2 * BLOCK));
        assert_eq!(edid[..2 * BLOCK], sink.edid[..2 * BLOCK]);
    }

    #[test]
    fn a_block_that_does_not_sum_to_zero_is_read_again_then_refused() {
        for at in [3, BLOCK + 9] {
            let mut sink = Sink::monitor(Sink::edid_of(2));
            sink.edid[at] ^= 1;
            let refused = run(read(&mut sink, &mut [0; 2 * BLOCK])).unwrap_err();
            assert_eq!(
                (refused.kind, refused.at),
                (ErrorKind::SinkInvalid, (at / BLOCK) as u64)
            );
            let offsets = |sink: &Sink| {
                sink.seen
                    .iter()
                    .filter(|r| r[0] >> 4 == 0x4 && r[2] == 0x50 && r.len() == 5)
                    .count()
            };
            assert_eq!(offsets(&sink), at / BLOCK + TRIES as usize);
        }
    }

    #[test]
    fn a_sink_that_refuses_a_transfer_is_asked_again_and_not_for_ever() {
        let mut sink = Sink::monitor(Sink::edid_of(2));
        sink.nacks = TRIES - 1;
        let mut edid = [0; 2 * BLOCK];
        assert_eq!(run(read(&mut sink, &mut edid)), Ok(2 * BLOCK));
        assert_eq!(edid[..], sink.edid[..]);
        sink.nacks = TRIES;
        assert_eq!(
            run(read(&mut sink, &mut edid)).unwrap_err().kind,
            ErrorKind::AuxFailed
        );
    }

    #[test]
    fn an_edid_with_no_sink_to_give_it_fails_as_the_channel_does() {
        let mut sink = Sink::monitor(Sink::edid_of(1));
        sink.plugged = false;
        assert_eq!(
            run(read(&mut sink, &mut [0; BLOCK])).unwrap_err().kind,
            ErrorKind::AuxFailed
        );
    }
}
