use core::future::Future;

use super::super::error::{Error, ErrorKind};
use super::super::list::List;
use super::aux::{self, Channel};
use super::caps::{Caps, LINK_BW_SET, Link, rate_8b10b};

const TRAINING_PATTERN_SET: u32 = 0x102;
const TRAINING_LANE0_SET: u32 = 0x103;
const DOWNSPREAD_CTRL: u32 = 0x107;
const LANE0_1_STATUS: u32 = 0x202;

const ENHANCED_FRAME_EN: u8 = 1 << 7;
const SPREAD_AMP_0_5: u8 = 1 << 4;
const ANSI_8B10B: u8 = 1;
const SCRAMBLING_DISABLE: u8 = 1 << 5;
const MAX_SWING_REACHED: u8 = 1 << 2;
const MAX_PRE_EMPHASIS_REACHED: u8 = 1 << 5;

const CR_DONE: u8 = 1 << 0;
const CHANNEL_EQ_DONE: u8 = 1 << 1;
const SYMBOL_LOCKED: u8 = 1 << 2;
const INTERLANE_ALIGN_DONE: u8 = 1 << 0;

const TOP_LEVEL: u8 = 3;
const CLOCK_TRIES: u32 = 10;
const SAME_SWING_TRIES: u32 = 5;
const EQUALIZE_TRIES: u32 = 5;

const LANE_MBPS: [u32; 4] = [1620, 2700, 5400, 8100];
const LANES: [u8; 3] = [1, 2, 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    One,
    Two,
    Three,
    Four,
}

impl Pattern {
    const fn set(self) -> u8 {
        match self {
            Self::One => 1 | SCRAMBLING_DISABLE,
            Self::Two => 2 | SCRAMBLING_DISABLE,
            Self::Three => 3 | SCRAMBLING_DISABLE,
            Self::Four => 7,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Drive {
    pub swing: u8,
    pub emphasis: u8,
}

impl Drive {
    const fn set(self) -> u8 {
        let swing = self.swing
            | if self.swing == TOP_LEVEL {
                MAX_SWING_REACHED
            } else {
                0
            };
        let top = self.emphasis == TOP_LEVEL;
        swing | self.emphasis << 3 | if top { MAX_PRE_EMPHASIS_REACHED } else { 0 }
    }
}

pub trait Source {
    fn send(&mut self, pattern: Option<Pattern>) -> Result<(), Error>;

    fn drive(&mut self, drive: Drive) -> impl Future<Output = Result<(), Error>>;
}

struct Status {
    clock: bool,
    equalized: bool,
    asks: Drive,
}

impl Status {
    async fn read<C: Channel>(ch: &mut C, lanes: u8) -> Result<Self, Error> {
        let mut field = [0; 6];
        aux::read(ch, LANE0_1_STATUS, &mut field).await?;
        let lane = |pair: usize, lane: u8| {
            let byte = field
                .get(pair.wrapping_add(usize::from(lane >> 1)))
                .copied()
                .unwrap_or(0);
            byte >> ((lane & 1) << 2)
        };
        let all = |bits: u8| (0..lanes).all(|l| lane(0, l) & bits == bits);
        let most = |shift: u8| {
            let shift = shift & 7;
            (0..lanes)
                .map(|l| (lane(4, l) >> shift) & 3)
                .max()
                .unwrap_or(0)
        };
        let swing = most(0);
        Ok(Self {
            clock: all(CR_DONE),
            equalized: all(CR_DONE | CHANNEL_EQ_DONE | SYMBOL_LOCKED)
                && field[2] & INTERLANE_ALIGN_DONE != 0,
            asks: Drive {
                swing,
                emphasis: most(2).min(TOP_LEVEL.saturating_sub(swing)),
            },
        })
    }
}

async fn drive<C: Channel, S: Source>(
    ch: &mut C,
    source: &mut S,
    lanes: u8,
    pattern: Option<Pattern>,
    drive: Drive,
) -> Result<(), Error> {
    let mut field = [drive.set(); 5];
    if let Some(pattern) = pattern {
        source.send(Some(pattern))?;
        field[0] = pattern.set();
    }
    source.drive(drive).await?;
    let lanes = usize::from(lanes).min(4);
    match pattern {
        Some(_) => {
            aux::write(
                ch,
                TRAINING_PATTERN_SET,
                field.get(..lanes.wrapping_add(1)).unwrap_or(&field),
            )
            .await
        }
        None => aux::write(ch, TRAINING_LANE0_SET, field.get(..lanes).unwrap_or(&field)).await,
    }
}

fn failed(what: &'static str, link: Link, drive: Drive) -> Error {
    ErrorKind::LinkFailed
        .at(what, link.lane_mbps, link.lanes)
        .want(drive.set())
}

async fn recover_clock<C: Channel, S: Source>(
    ch: &mut C,
    source: &mut S,
    caps: &Caps,
    link: Link,
) -> Result<Drive, Error> {
    // From displayport 1.4 the wait is fixed; before it, the sink may ask longer.
    let wait_us = match caps.training_interval {
        0 => 100,
        _ if caps.revision >= [1, 4] => 100,
        n => 4000 * u32::from(n.min(4)),
    };
    let mut now = Drive::default();
    drive(ch, source, link.lanes, Some(Pattern::One), now).await?;
    let mut same = 1u32;
    for _ in 0..CLOCK_TRIES {
        ch.pause_us(wait_us).await;
        let status = Status::read(ch, link.lanes).await?;
        if status.clock {
            return Ok(now);
        }
        same = if status.asks.swing == now.swing {
            same.saturating_add(1)
        } else {
            1
        };
        if now.swing == TOP_LEVEL || same > SAME_SWING_TRIES {
            break;
        }
        now = status.asks;
        drive(ch, source, link.lanes, None, now).await?;
    }
    Err(failed("a clock recovered on every lane", link, now))
}

async fn equalize<C: Channel, S: Source>(
    ch: &mut C,
    source: &mut S,
    caps: &Caps,
    link: Link,
    mut now: Drive,
) -> Result<Drive, Error> {
    let pattern = match (caps.tps4, caps.tps3) {
        (true, _) => Pattern::Four,
        (false, true) => Pattern::Three,
        (false, false) => Pattern::Two,
    };
    let wait_us = match caps.training_interval {
        0 => 400,
        n => 4000 * u32::from(n.min(4)),
    };
    drive(ch, source, link.lanes, Some(pattern), now).await?;
    for _ in 0..EQUALIZE_TRIES {
        ch.pause_us(wait_us).await;
        let status = Status::read(ch, link.lanes).await?;
        if !status.clock {
            return Err(failed("the clock kept while equalizing", link, now));
        }
        if status.equalized {
            return Ok(now);
        }
        now = status.asks;
        drive(ch, source, link.lanes, None, now).await?;
    }
    Err(failed(
        "every lane equalized, locked and aligned",
        link,
        now,
    ))
}

pub async fn train<C: Channel, S: Source>(
    ch: &mut C,
    source: &mut S,
    caps: &Caps,
    link: Link,
) -> Result<Drive, Error> {
    let code = link.code_8b10b()?;
    if !caps.enhanced_framing {
        return Err(ErrorKind::Unsupported.at("a sink that reads enhanced framing", 0u8, 0u8));
    }
    aux::write(ch, LINK_BW_SET, &[code, link.lanes | ENHANCED_FRAME_EN]).await?;
    let spread = if caps.downspread { SPREAD_AMP_0_5 } else { 0 };
    aux::write(ch, DOWNSPREAD_CTRL, &[spread, ANSI_8B10B]).await?;
    let trained = match recover_clock(ch, source, caps, link).await {
        Ok(drive) => equalize(ch, source, caps, link, drive).await,
        Err(e) => Err(e),
    };
    let ended = aux::write(ch, TRAINING_PATTERN_SET, &[0]).await;
    let drive = trained?;
    ended?;
    source.send(None)?;
    Ok(drive)
}

pub async fn holds<C: Channel>(ch: &mut C, link: Link) -> Result<bool, Error> {
    let mut set = [0; 2];
    aux::read(ch, LINK_BW_SET, &mut set).await?;
    let as_set = rate_8b10b(set[0]) == Some(link.lane_mbps) && set[1] & 0x1f == link.lanes;
    Ok(as_set && Status::read(ch, link.lanes).await?.equalized)
}

pub fn links(caps: &Caps, source: Link, pixel_hz: u32, bits: u32) -> impl Iterator<Item = Link> {
    let lane_mbps = caps.lane_mbps.min(source.lane_mbps);
    let lanes = caps.lanes.min(source.lanes);
    LANE_MBPS
        .into_iter()
        .filter(move |&mbps| mbps <= lane_mbps)
        .flat_map(move |lane_mbps| {
            (LANES.into_iter())
                .filter(move |&n| n <= lanes)
                .map(move |lanes| Link { lane_mbps, lanes })
        })
        .filter(move |link| link.carries(pixel_hz, bits))
}

pub fn tries(
    caps: &Caps,
    source: Link,
    standing: Option<Link>,
    pixel_hz: u32,
    bits: u32,
) -> List<Link, TRIES> {
    let mut tried = List::new(Link {
        lane_mbps: 0,
        lanes: 0,
    });
    if let Some(link) = standing.filter(|link| link.carries(pixel_hz, bits)) {
        tried.push(link);
    }
    for link in links(caps, source, pixel_hz, bits) {
        if Some(link) != standing {
            tried.push(link);
        }
    }
    tried
}

pub const TRIES: usize = LANE_MBPS.len() * LANES.len() + 1;

#[cfg(test)]
mod tests {
    use std::cell::{RefCell, RefMut};
    use std::vec;
    use std::vec::Vec;

    use super::super::super::mock::sink::Sink;
    use super::super::super::step;
    use super::super::aux::{Fault, MAX_DATA, Reply, Request};
    use super::*;

    fn run<T>(task: impl Future<Output = T>) -> T {
        step::drive(task, || ())
    }

    struct Rig {
        sink: Sink,
        sends: Option<Pattern>,
        drives: Drive,
        needs: Drive,
        locks_mbps: u32,
        dead_lanes: u8,
        drops_clock: bool,
        said: Vec<&'static str>,
    }

    struct Bench(RefCell<Rig>);

    impl Bench {
        fn new(needs: Drive) -> Self {
            let mut sink = Sink::monitor(vec![]);
            sink.dpcd
                .retain(|at, _| !(LANE0_1_STATUS..LANE0_1_STATUS + 6).contains(at));
            Self(RefCell::new(Rig {
                sink,
                sends: None,
                drives: Drive::default(),
                needs,
                locks_mbps: 8100,
                dead_lanes: 0,
                drops_clock: false,
                said: vec![],
            }))
        }

        fn rig(&self) -> RefMut<'_, Rig> {
            self.0.borrow_mut()
        }

        fn dpcd(&self, at: u32) -> u8 {
            self.rig().dpcd(at)
        }

        fn train(&self, link: Link) -> Result<Drive, Error> {
            let caps = run(Caps::read(&mut self.rig().sink)).unwrap();
            run(train(&mut &*self, &mut &*self, &caps, link))
        }

        fn holds(&self, link: Link) -> Result<bool, Error> {
            run(holds(&mut &*self, link))
        }
    }

    impl Rig {
        fn dpcd(&self, at: u32) -> u8 {
            self.sink.dpcd.get(&at).copied().unwrap_or(0)
        }

        fn status(&mut self) {
            let told = self.dpcd(TRAINING_PATTERN_SET);
            if told == 0 && self.sends.is_none() {
                return;
            }
            let pattern = self.sends.filter(|p| p.set() == told);
            let rate = rate_8b10b(self.dpcd(LINK_BW_SET)).is_some_and(|r| r <= self.locks_mbps);
            let step = |now: u8, needs: u8| now + u8::from(now < needs);
            let asks = Drive {
                swing: step(self.drives.swing, self.needs.swing),
                emphasis: step(self.drives.emphasis, self.needs.emphasis),
            };
            let lanes = self.dpcd(LINK_BW_SET + 1) & 0x1f;
            let later = pattern.is_some_and(|p| p != Pattern::One);
            let mut field = [0u8; 6];
            for lane in 0..lanes {
                let as_told = self.dpcd(TRAINING_LANE0_SET + u32::from(lane)) == self.drives.set();
                let heard =
                    pattern.is_some() && rate && as_told && self.dead_lanes >> lane & 1 == 0;
                let clock = heard && self.drives.swing >= self.needs.swing;
                let equal = clock && later && self.drives.emphasis >= self.needs.emphasis;
                let clock = clock && !(later && self.drops_clock);
                let locked = if equal {
                    CHANNEL_EQ_DONE | SYMBOL_LOCKED
                } else {
                    0
                };
                let status = locked | if clock { CR_DONE } else { 0 };
                let (at, shift) = (usize::from(lane / 2), 4 * (lane % 2));
                field[at] |= status << shift;
                field[4 + at] |= (asks.swing | asks.emphasis << 2) << shift;
            }
            let all = (0..lanes).all(|l| field[usize::from(l / 2)] >> (4 * (l % 2)) & 7 == 7);
            field[2] = u8::from(all && lanes > 0) * INTERLANE_ALIGN_DONE;
            self.sink.dpcd.extend((LANE0_1_STATUS..).zip(field));
        }
    }

    impl Channel for &Bench {
        async fn transact(
            &mut self,
            request: &Request<'_>,
            data: &mut [u8; MAX_DATA],
        ) -> Result<(Reply, usize), Fault> {
            let mut rig = self.rig();
            if request.address == LANE0_1_STATUS {
                rig.status();
                rig.said.push("read");
            } else if !request.write.is_empty() {
                rig.said.push("told");
            }
            rig.sink.transact(request, data)
        }

        async fn pause_us(&mut self, us: u32) {
            self.rig().sink.pause_us(us);
        }
    }

    impl Source for &Bench {
        fn send(&mut self, pattern: Option<Pattern>) -> Result<(), Error> {
            let mut rig = self.rig();
            rig.sends = pattern;
            rig.said.push("sent");
            Ok(())
        }

        async fn drive(&mut self, drive: Drive) -> Result<(), Error> {
            assert!(drive.swing + drive.emphasis <= TOP_LEVEL);
            let mut rig = self.rig();
            rig.drives = drive;
            rig.said.push("drove");
            Ok(())
        }
    }

    const fn link(lane_mbps: u32, lanes: u8) -> Link {
        Link { lane_mbps, lanes }
    }

    const fn drive(swing: u8, emphasis: u8) -> Drive {
        Drive { swing, emphasis }
    }

    const HBR_4: Link = link(2700, 4);

    #[test]
    fn a_link_trains_at_the_drive_its_sink_first_hears() {
        let bench = Bench::new(drive(0, 0));
        assert_eq!(bench.train(HBR_4), Ok(drive(0, 0)));
        assert_eq!(
            [0x100, 0x101, 0x102, 0x107, 0x108].map(|at| bench.dpcd(at)),
            [0x0a, 0x84, 0, 0x10, 1]
        );
        assert_eq!(bench.rig().sends, None);
        assert_eq!(
            bench.rig().said,
            [
                "told", "told", "sent", "drove", "told", "read", "sent", "drove", "told", "read",
                "told", "sent"
            ]
        );
        assert_eq!(bench.holds(HBR_4), Ok(true));
    }

    #[test]
    fn a_sink_is_given_the_drive_it_asks_for_a_level_at_a_time() {
        let bench = Bench::new(drive(2, 1));
        assert_eq!(bench.train(HBR_4), Ok(drive(2, 1)));
        assert_eq!(bench.dpcd(TRAINING_LANE0_SET + 3), 2 | 1 << 3);

        let bench = Bench::new(drive(3, 0));
        assert_eq!(bench.train(HBR_4), Ok(drive(3, 0)));
        assert_eq!(bench.dpcd(TRAINING_LANE0_SET), 3 | MAX_SWING_REACHED);
    }

    #[test]
    fn a_clock_never_recovered_is_given_up_on_and_the_sink_told() {
        let dead = Bench::new(drive(0, 0));
        dead.rig().dead_lanes = 0b0100;
        let refused = dead.train(HBR_4).unwrap_err();
        assert_eq!(
            (refused.kind, refused.what),
            (ErrorKind::LinkFailed, "a clock recovered on every lane")
        );
        assert_eq!(dead.rig().said.iter().filter(|&&s| s == "read").count(), 5);
        assert_eq!(dead.dpcd(TRAINING_PATTERN_SET), 0);
        assert_eq!(dead.rig().sends, Some(Pattern::One));

        let fast = Bench::new(drive(0, 0));
        fast.rig().locks_mbps = 1620;
        assert!(fast.train(HBR_4).is_err());
        assert_eq!(fast.train(link(1620, 4)), Ok(drive(0, 0)));
    }

    #[test]
    fn a_link_that_does_not_equalize_or_loses_its_clock_fails() {
        let bench = Bench::new(drive(0, 0));
        bench.rig().drops_clock = true;
        let refused = bench.train(HBR_4).unwrap_err();
        assert_eq!(refused.what, "the clock kept while equalizing");

        let bench = Bench::new(drive(3, 1));
        let refused = bench.train(HBR_4).unwrap_err();
        assert_eq!(refused.what, "every lane equalized, locked and aligned");
        assert_eq!(bench.dpcd(TRAINING_PATTERN_SET), 0);
        assert_eq!(bench.holds(HBR_4), Ok(false));
    }

    #[test]
    fn a_sink_equalizes_on_the_last_pattern_it_knows() {
        struct CapCase {
            at: u32,
            caps: u8,
            pattern: Pattern,
        }
        for case in [
            CapCase {
                at: 0x002,
                caps: 0x84,
                pattern: Pattern::Two,
            },
            CapCase {
                at: 0x002,
                caps: 0xc4,
                pattern: Pattern::Three,
            },
            CapCase {
                at: 0x003,
                caps: 0x81,
                pattern: Pattern::Four,
            },
        ] {
            let never = Bench::new(drive(0, 4));
            never.rig().sink.dpcd.insert(case.at, case.caps);
            assert!(never.train(HBR_4).is_err());
            assert_eq!(never.rig().sends, Some(case.pattern));
        }
    }

    #[test]
    fn a_trained_link_is_held_only_as_it_was_trained() {
        let bench = Bench::new(drive(0, 0));
        bench.train(HBR_4).unwrap();
        assert_eq!(bench.holds(link(2700, 2)), Ok(false));
        assert_eq!(bench.holds(link(1620, 4)), Ok(false));
        bench.rig().sends = Some(Pattern::One);
        assert_eq!(bench.holds(HBR_4), Ok(false));
    }

    #[test]
    fn the_links_tried_carry_the_mode_slowest_lanes_first() {
        let caps = run(Caps::read(&mut Sink::monitor(vec![]))).unwrap();
        let tried = |standing, pixel_hz| -> Vec<Link> {
            tries(&caps, link(8100, 4), standing, pixel_hz, 24)
                .as_slice()
                .to_vec()
        };
        let all = [link(1620, 4), link(2700, 2), link(2700, 4)];
        assert_eq!(tried(None, 148_500_000), all);
        assert_eq!(tried(None, 400_000_000), []);
        assert_eq!(
            tried(Some(link(2700, 4)), 148_500_000),
            [all[2], all[0], all[1]]
        );
        assert_eq!(tried(Some(link(1620, 2)), 148_500_000), all);
        let narrow = link(8100, 1);
        assert_eq!(
            links(&caps, narrow, 25_175_000, 24).next(),
            Some(link(1620, 1))
        );
        assert_eq!(links(&caps, narrow, 148_500_000, 24).count(), 0);
    }
}
