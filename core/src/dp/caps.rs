use super::super::error::{Error, ErrorKind};
use super::aux::{self, Channel};

const RECEIVER_CAPS: u32 = 0x0000;
const EXTENDED_CAPS: u32 = 0x2200;
const UHBR_RATES: u32 = 0x2215;
const DSC_SUPPORT: u32 = 0x0060;
const REVISION: usize = 0x0;
const MAX_LINK_RATE: usize = 0x1;
const MAX_LANE_COUNT: usize = 0x2;
const MAX_DOWNSPREAD: usize = 0x3;
const DOWN_STREAM_PORT_PRESENT: usize = 0x5;
const MAIN_LINK_CHANNEL_CODING: usize = 0x6;
const DOWN_STREAM_PORT_COUNT: usize = 0x7;
const TRAINING_AUX_RD_INTERVAL: usize = 0xe;
const FIELD: usize = 0x10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caps {
    pub revision: [u8; 2],
    pub lane_mbps: u32,
    pub lanes: u8,
    pub enhanced_framing: bool,
    pub tps3: bool,
    pub tps4: bool,
    pub downspread: bool,
    pub ignores_msa_timing: bool,
    pub dsc: bool,
    pub branch: bool,
    /// As `TRAINING_AUX_RD_INTERVAL` holds it.
    pub training_interval: u8,
}

pub(crate) fn rate_8b10b(code: u8) -> Option<u32> {
    matches!(code, 0x06 | 0x0a | 0x14 | 0x1e).then(|| u32::from(code) * 270)
}

fn rate_128b132b(bits: u8) -> Option<u32> {
    [(1 << 1, 20_000), (1 << 2, 13_500), (1 << 0, 10_000)]
        .into_iter()
        .find_map(|(bit, mbps)| (bits & bit != 0).then_some(mbps))
}

impl Caps {
    pub fn parse(field: &[u8; FIELD], uhbr_rates: u8, dsc_support: u8) -> Result<Self, Error> {
        let invalid = |what, at: usize| ErrorKind::SinkInvalid.at(what, at, field[at]);
        let bit = |at: usize, bit: u8| field[at] & 1 << bit != 0;
        let lanes = field[MAX_LANE_COUNT] & 0x1f;
        if !matches!(lanes, 1 | 2 | 4) {
            return Err(invalid("sink's lane count", MAX_LANE_COUNT));
        }
        let uhbr = bit(MAIN_LINK_CHANNEL_CODING, 1)
            .then(|| rate_128b132b(uhbr_rates))
            .flatten();
        let lane_mbps = match uhbr {
            Some(mbps) => mbps,
            None => rate_8b10b(field[MAX_LINK_RATE])
                .ok_or(invalid("sink's link rate", MAX_LINK_RATE))?,
        };
        Ok(Self {
            revision: [field[REVISION] >> 4, field[REVISION] & 0xf],
            lane_mbps,
            lanes,
            enhanced_framing: bit(MAX_LANE_COUNT, 7),
            tps3: bit(MAX_LANE_COUNT, 6),
            tps4: bit(MAX_DOWNSPREAD, 7),
            downspread: bit(MAX_DOWNSPREAD, 0),
            ignores_msa_timing: bit(DOWN_STREAM_PORT_COUNT, 6),
            dsc: dsc_support & 1 != 0,
            branch: bit(DOWN_STREAM_PORT_PRESENT, 0),
            training_interval: field[TRAINING_AUX_RD_INTERVAL] & 0x7f,
        })
    }

    pub async fn read<C: Channel>(ch: &mut C) -> Result<Self, Error> {
        let mut field = [0; FIELD];
        aux::read(ch, RECEIVER_CAPS, &mut field).await?;
        if field[TRAINING_AUX_RD_INTERVAL] & 0x80 != 0 {
            aux::read(ch, EXTENDED_CAPS, &mut field).await?;
        }
        let mut one = async |at, wanted: bool| {
            let mut byte = [0];
            match wanted {
                true => aux::read(ch, at, &mut byte).await.map(|()| byte[0]),
                false => Ok(0),
            }
        };
        let uhbr_rates = one(UHBR_RATES, field[MAIN_LINK_CHANNEL_CODING] & 2 != 0).await?;
        let dsc_support = one(DSC_SUPPORT, field[REVISION] >= 0x14).await?;
        Self::parse(&field, uhbr_rates, dsc_support)
    }
}

pub(super) const LINK_BW_SET: u32 = 0x100;
const SET_POWER: u32 = 0x600;
const POWER_UP: u8 = 0x1;
const POWER_DOWN: u8 = 0x2;

pub async fn awake<C: Channel>(ch: &mut C) -> Result<bool, Error> {
    let mut byte = [0];
    aux::read(ch, SET_POWER, &mut byte).await?;
    Ok(byte[0] & 0x7 == POWER_UP)
}

pub async fn power_up<C: Channel>(ch: &mut C) -> Result<(), Error> {
    aux::write(ch, SET_POWER, &[POWER_UP]).await
}

pub async fn power_down<C: Channel>(ch: &mut C) -> Result<(), Error> {
    aux::write(ch, SET_POWER, &[POWER_DOWN]).await
}
const LINK_FIELD: usize = 9;
const LANE_COUNT_SET: usize = 0x1;
const MAIN_LINK_CHANNEL_CODING_SET: usize = 0x8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    pub lane_mbps: u32,
    pub lanes: u8,
}

impl Link {
    pub(crate) fn code_8b10b(self) -> Result<u8, Error> {
        let code = u8::try_from(self.lane_mbps / 270)
            .ok()
            .filter(|&c| rate_8b10b(c) == Some(self.lane_mbps));
        match (code, matches!(self.lanes, 1 | 2 | 4)) {
            (Some(code), true) => Ok(code),
            _ => Err(ErrorKind::InvalidArgument.at("an 8b/10b link", self.lane_mbps, self.lanes)),
        }
    }

    pub async fn read<C: Channel>(ch: &mut C) -> Result<Self, Error> {
        let mut field = [0; LINK_FIELD];
        aux::read(ch, LINK_BW_SET, &mut field).await?;
        let invalid = |what, at: usize| ErrorKind::SinkInvalid.at(what, at, field[at]);
        if field[MAIN_LINK_CHANNEL_CODING_SET] & 3 != 1 {
            return Err(invalid("an 8b/10b link", MAIN_LINK_CHANNEL_CODING_SET));
        }
        let lanes = field[LANE_COUNT_SET] & 0x1f;
        if !matches!(lanes, 1 | 2 | 4) {
            return Err(invalid("link's lane count", LANE_COUNT_SET));
        }
        let lane_mbps = rate_8b10b(field[0]).ok_or(invalid("link's rate", 0))?;
        Ok(Self { lane_mbps, lanes })
    }

    pub fn carries(&self, pixel_hz: u32, bits: u32) -> bool {
        let payload = u64::from(self.lane_mbps) * 1_000_000 * u64::from(self.lanes) * 8 / 10;
        u64::from(pixel_hz) * u64::from(bits) <= payload
    }
}

#[cfg(test)]
mod tests {
    use core::future::Future;
    use std::vec;

    use super::super::super::mock::sink::Sink;
    use super::super::super::step;
    use super::*;

    fn run<T>(task: impl Future<Output = T>) -> T {
        step::drive(task, || ())
    }

    #[test]
    fn a_monitors_capabilities_are_read_from_its_registers() {
        let mut sink = Sink::monitor(vec![]);
        let caps = run(Caps::read(&mut sink)).unwrap();
        let said = Caps {
            revision: [1, 2],
            lane_mbps: 2700,
            lanes: 4,
            enhanced_framing: true,
            tps3: false,
            tps4: false,
            downspread: true,
            ignores_msa_timing: true,
            dsc: false,
            branch: false,
            training_interval: 0,
        };
        assert_eq!(caps, said);
        assert_eq!(sink.seen.len(), 1);
    }

    #[test]
    fn a_sink_with_an_extended_field_is_read_from_that() {
        let mut sink = Sink::monitor(vec![]);
        let first = [
            0x14, 0x1e, 0xc4, 0x81, 1, 0, 1, 0xc0, 2, 0, 0, 0, 0, 0, 0x84, 0,
        ];
        let extended = [
            0x21, 0x1e, 0xc4, 0x81, 1, 0, 3, 0xc0, 2, 0, 0, 0, 0, 0, 0x84, 0,
        ];
        sink.dpcd.extend((0x0000..).zip(first));
        sink.dpcd.extend((0x2200..).zip(extended));
        sink.dpcd.extend([(0x2215, 0b101), (0x0060, 1)]);
        let caps = run(Caps::read(&mut sink)).unwrap();
        assert_eq!(
            (caps.revision, caps.lane_mbps, caps.lanes),
            ([2, 1], 13_500, 4)
        );
        assert!(caps.tps3 && caps.tps4 && caps.dsc && caps.ignores_msa_timing);
        assert_eq!(caps.training_interval, 4);

        sink.dpcd.insert(0x2215, 0b010);
        assert_eq!(run(Caps::read(&mut sink)).unwrap().lane_mbps, 20_000);
        sink.dpcd.insert(0x2215, 0);
        assert_eq!(run(Caps::read(&mut sink)).unwrap().lane_mbps, 8100);
    }

    #[test]
    fn a_link_is_read_as_the_sink_holds_it() {
        let mut sink = Sink::monitor(vec![]);
        let link = run(Link::read(&mut sink)).unwrap();
        assert_eq!(
            link,
            Link {
                lane_mbps: 2700,
                lanes: 4
            }
        );
        assert!(link.carries(325_080_000, 24));
        assert!(link.carries(360_000_000, 24) && !link.carries(360_000_001, 24));
        sink.dpcd.insert(0x108, 2);
        assert_eq!(run(Link::read(&mut sink)).unwrap_err().at, 8);
        sink.dpcd.extend([(0x108, 1), (0x101, 0x83)]);
        assert_eq!(run(Link::read(&mut sink)).unwrap_err().at, 1);
    }

    #[test]
    fn a_field_that_names_no_rate_or_no_lane_count_is_refused() {
        let field = [0x12, 0x0a, 0x84, 1, 1, 0, 1, 0x40, 2, 0, 2, 0, 0, 0, 0, 0];
        assert!(Caps::parse(&field, 0, 0).is_ok());
        for (at, byte) in [
            (MAX_LINK_RATE, 0x0b),
            (MAX_LINK_RATE, 0),
            (MAX_LANE_COUNT, 0x83),
        ] {
            let mut bad = field;
            bad[at] = byte;
            let refused = Caps::parse(&bad, 0, 0).unwrap_err();
            assert_eq!(
                (refused.kind, refused.at),
                (ErrorKind::SinkInvalid, at as u64)
            );
        }
    }
}
