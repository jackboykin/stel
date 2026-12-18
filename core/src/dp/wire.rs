use core::future::Future;

use super::super::edid::Mode;
use super::super::error::{Error, ErrorKind};
use super::aux::Channel;
use super::caps::{self, Caps, Link};
use super::train;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct State(pub u8);

impl State {
    pub const TIMING: u8 = 1 << 0;
    pub const MODE_OK: u8 = 1 << 1;
    pub const PICTURE: u8 = 1 << 2;
    pub const PHY: u8 = 1 << 3;
    pub const LINK_OK: u8 = 1 << 4;
    pub const SINK: u8 = 1 << 5;
    pub const TRAINED: u8 = 1 << 6;
    pub const STREAM: u8 = 1 << 7;

    pub const DARK: Self = Self(0);
    pub const LIT: Self = Self(
        Self::TIMING
            | Self::MODE_OK
            | Self::PICTURE
            | Self::PHY
            | Self::LINK_OK
            | Self::SINK
            | Self::TRAINED
            | Self::STREAM,
    );

    pub const fn has(self, bits: u8) -> bool {
        self.0 & bits == bits
    }

    pub const fn clear(self, bits: u8) -> bool {
        self.0 & bits == 0
    }

    pub const fn observable(self) -> bool {
        (!self.has(Self::MODE_OK) || self.has(Self::TIMING))
            && (!self.has(Self::PICTURE) || self.has(Self::TIMING))
            && (!self.has(Self::LINK_OK) || self.has(Self::PHY))
            && (!self.has(Self::TRAINED) || self.has(Self::PHY | Self::SINK))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Action {
    BlankPicture = 0,
    StopStream = 1,
    SleepSink = 2,
    DisablePhy = 3,
    StopTiming = 4,
    StartTiming = 5,
    EnablePhy = 6,
    WakeSink = 7,
    TrainLink = 8,
    StartStream = 9,
    ShowPicture = 10,
}

#[derive(Clone, Copy)]
struct Rule {
    action: Action,
    need_set: u8,
    need_clear: u8,
    set: u8,
    clear: u8,
}

impl Rule {
    const fn allowed(self, s: State) -> bool {
        s.has(self.need_set) && s.clear(self.need_clear)
    }

    const fn apply(self, s: State) -> State {
        State((s.0 & !self.clear) | self.set)
    }
}

// Order breaks equal-length ties: sink and phy come down before the timing
// generator (`link_set_dpms_off`, `optc401_disable_crtc`).
const RULES: [Rule; 11] = [
    Rule {
        action: Action::BlankPicture,
        need_set: State::TIMING | State::PICTURE,
        need_clear: 0,
        set: 0,
        clear: State::PICTURE,
    },
    Rule {
        action: Action::StopStream,
        need_set: State::STREAM,
        need_clear: State::PICTURE,
        set: 0,
        clear: State::STREAM,
    },
    Rule {
        action: Action::SleepSink,
        need_set: State::SINK,
        need_clear: State::STREAM,
        set: 0,
        clear: State::SINK | State::TRAINED,
    },
    Rule {
        action: Action::DisablePhy,
        need_set: State::PHY,
        need_clear: State::STREAM | State::SINK,
        set: 0,
        clear: State::PHY | State::LINK_OK | State::TRAINED,
    },
    Rule {
        action: Action::StopTiming,
        need_set: State::TIMING,
        need_clear: State::PICTURE | State::STREAM,
        set: 0,
        clear: State::TIMING | State::MODE_OK,
    },
    Rule {
        action: Action::StartTiming,
        need_set: 0,
        need_clear: State::TIMING | State::STREAM,
        set: State::TIMING | State::MODE_OK,
        clear: State::PICTURE,
    },
    Rule {
        action: Action::EnablePhy,
        need_set: 0,
        need_clear: State::PHY | State::STREAM,
        set: State::PHY | State::LINK_OK,
        clear: State::TRAINED,
    },
    Rule {
        action: Action::WakeSink,
        need_set: State::PHY,
        need_clear: State::SINK | State::STREAM,
        set: State::SINK,
        clear: 0,
    },
    Rule {
        action: Action::TrainLink,
        need_set: State::PHY | State::LINK_OK | State::SINK,
        need_clear: State::TRAINED | State::STREAM,
        set: State::TRAINED,
        clear: 0,
    },
    Rule {
        action: Action::StartStream,
        need_set: State::TIMING
            | State::MODE_OK
            | State::PHY
            | State::LINK_OK
            | State::SINK
            | State::TRAINED,
        need_clear: State::STREAM | State::PICTURE,
        set: State::STREAM,
        clear: 0,
    },
    Rule {
        action: Action::ShowPicture,
        need_set: State::TIMING | State::MODE_OK | State::STREAM,
        need_clear: State::PICTURE,
        set: State::PICTURE,
        clear: 0,
    },
];

const _: () = {
    let mut i = 0;
    while i < RULES.len() {
        assert!(RULES[i].action as usize == i);
        i += 1;
    }
};

impl Action {
    pub const fn allowed(self, state: State) -> bool {
        RULES[self as usize].allowed(state)
    }

    pub const fn apply(self, state: State) -> State {
        RULES[self as usize].apply(state)
    }

    /// The first step of the shortest legal path from `now` to `want`, `LIT`
    /// or `DARK`; on paths of equal length, the earlier rule.
    pub const fn toward(now: State, want: State) -> Option<Self> {
        let table = if want.0 == State::LIT.0 {
            &TO_LIT
        } else if want.0 == State::DARK.0 {
            &TO_DARK
        } else {
            return None;
        };
        table[now.0 as usize]
    }
}

const TO_DARK: [Option<Action>; 256] = toward(State::DARK);
const TO_LIT: [Option<Action>; 256] = toward(State::LIT);

/// Walked out from `goal` a step at a time, so each state takes the earliest
/// rule into the nearest ring; every observable state must be reached.
const fn toward(goal: State) -> [Option<Action>; 256] {
    let mut dist = [u8::MAX; 256];
    let mut first = [None; 256];
    dist[goal.0 as usize] = 0;
    let (mut d, mut grew) = (0, true);
    while grew {
        grew = false;
        let mut s = 0;
        while s < 256 {
            let now = State(s as u8);
            let mut i = 0;
            while dist[s] == u8::MAX && i < RULES.len() {
                if RULES[i].allowed(now) && dist[RULES[i].apply(now).0 as usize] == d {
                    dist[s] = d + 1;
                    first[s] = Some(RULES[i].action);
                    grew = true;
                }
                i += 1;
            }
            s += 1;
        }
        d += 1;
    }
    let mut s = 0;
    while s < 256 {
        assert!(dist[s] < u8::MAX || !State(s as u8).observable());
        s += 1;
    }
    first
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    Blanked,
    Live,
    Partial,
}

#[derive(Debug, Clone, Copy)]
pub struct Target {
    pub link: Link,
    pub caps: Caps,
    pub mode: Mode,
}

pub trait DisplayBlock {
    type Aux<'a>: Channel
    where
        Self: 'a;

    fn plugged(&mut self) -> Result<bool, Error>;
    fn aux(&mut self) -> impl Future<Output = Result<Self::Aux<'_>, Error>>;
    fn timing_mode(&mut self) -> Result<Option<Mode>, Error>;
    fn picture(&mut self) -> Result<Picture, Error>;
    fn stream_on(&mut self) -> Result<bool, Error>;
    fn phy_lanes(&mut self) -> Result<Option<u8>, Error>;
    fn phy_trained(&mut self) -> Result<bool, Error>;

    fn start_timing(&mut self, mode: &Mode) -> impl Future<Output = Result<(), Error>>;
    fn stop_timing(&mut self) -> impl Future<Output = Result<(), Error>>;
    fn blank_picture(&mut self) -> impl Future<Output = Result<(), Error>>;
    fn show_picture(&mut self) -> Result<(), Error>;
    fn start_stream(&mut self, mode: &Mode, link: Link) -> impl Future<Output = Result<(), Error>>;
    fn stop_stream(&mut self) -> impl Future<Output = Result<(), Error>>;
    fn enable_phy(&mut self, link: Link) -> impl Future<Output = Result<(), Error>>;
    fn disable_phy(&mut self) -> impl Future<Output = Result<(), Error>>;
    fn train_link(&mut self, caps: &Caps, link: Link) -> impl Future<Output = Result<(), Error>>;
}

async fn aux_while_plugged<B: DisplayBlock, T>(
    block: &mut B,
    fallback: T,
    f: impl AsyncFnOnce(&mut B::Aux<'_>) -> Result<T, Error>,
) -> Result<T, Error> {
    if !block.plugged()? {
        return Ok(fallback);
    }
    let asked = match block.aux().await {
        Ok(mut aux) => f(&mut aux).await,
        Err(e) => Err(e),
    };
    match asked {
        Ok(value) => Ok(value),
        Err(e) => {
            if !block.plugged()? {
                Ok(fallback)
            } else {
                Err(e)
            }
        }
    }
}

pub async fn read_state<B: DisplayBlock>(
    block: &mut B,
    target: Option<&Target>,
) -> Result<State, Error> {
    let mut bits = 0u8;
    if let Some(now_mode) = block.timing_mode()? {
        bits |= State::TIMING;
        if target.is_some_and(|t| t.mode == now_mode) {
            bits |= State::MODE_OK;
        }
        let live = match block.picture()? {
            Picture::Live => true,
            Picture::Blanked => false,
            Picture::Partial => target.is_none(),
        };
        if live {
            bits |= State::PICTURE;
        }
    }
    if block.stream_on()? {
        bits |= State::STREAM;
    }
    let sink_awake = aux_while_plugged(block, false, async |aux| caps::awake(aux).await).await?;
    if sink_awake {
        bits |= State::SINK;
    }
    if let Some(cur_lanes) = block.phy_lanes()? {
        bits |= State::PHY;
        if let Some(t) = target {
            if cur_lanes == t.link.lanes
                && aux_while_plugged(block, false, async |aux| {
                    Ok(Link::read(aux).await.ok() == Some(t.link))
                })
                .await?
            {
                bits |= State::LINK_OK;
                if sink_awake
                    && block.phy_trained()?
                    && aux_while_plugged(block, false, async |aux| train::holds(aux, t.link).await)
                        .await?
                {
                    bits |= State::TRAINED;
                }
            }
        } else if sink_awake && block.phy_trained()? {
            bits |= State::TRAINED;
        }
    }
    Ok(State(bits))
}

async fn step<B: DisplayBlock>(
    block: &mut B,
    action: Action,
    target: Option<&Target>,
) -> Result<(), Error> {
    let want = || {
        target.ok_or(ErrorKind::InvalidArgument.at(
            "a target for the display wire planner",
            action as u8,
            0u8,
        ))
    };
    match action {
        Action::BlankPicture => block.blank_picture().await,
        Action::StopStream => block.stop_stream().await,
        Action::SleepSink => {
            aux_while_plugged(block, (), async |aux| caps::power_down(aux).await).await
        }
        Action::DisablePhy => block.disable_phy().await,
        Action::StopTiming => block.stop_timing().await,
        Action::StartTiming => block.start_timing(&want()?.mode).await,
        Action::EnablePhy => block.enable_phy(want()?.link).await,
        Action::WakeSink => {
            if !block.plugged()? {
                return Err(ErrorKind::AuxFailed.at("hot plug line up", 0u8, 0u8));
            }
            caps::power_up(&mut block.aux().await?).await
        }
        Action::TrainLink => {
            let t = want()?;
            block.train_link(&t.caps, t.link).await
        }
        Action::StartStream => {
            let t = want()?;
            block.start_stream(&t.mode, t.link).await
        }
        Action::ShowPicture => block.show_picture(),
    }
}

pub async fn settle<B: DisplayBlock>(block: &mut B, target: Option<&Target>) -> Result<(), Error> {
    let want = match target {
        Some(_) => State::LIT,
        None => State::DARK,
    };
    let mut now = read_state(block, target).await?;
    while now != want {
        let action = Action::toward(now, want).ok_or(ErrorKind::InvalidArgument.at(
            "a legal display state transition",
            now.0,
            want.0,
        ))?;
        step(block, action, target).await?;
        now = action.apply(now);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::vec;
    use std::vec::Vec;

    use super::super::super::mock::sink::Sink;
    use super::super::super::props::{Axis, Timing};
    use super::super::train::{Drive, Pattern, Source};
    use super::*;

    const MODE_A: Mode = Mode {
        timing: Timing {
            pixel_clock_hz: 148_500_000,
            h: Axis {
                total: 2200,
                active: 1920,
                front_porch: 88,
                sync: 44,
            },
            v: Axis {
                total: 1125,
                active: 1080,
                front_porch: 4,
                sync: 5,
            },
        },
        hsync_low: false,
        vsync_low: false,
    };

    const MODE_B: Mode = Mode {
        timing: Timing {
            pixel_clock_hz: 325_080_000,
            h: Axis {
                total: 2056,
                active: 1920,
                front_porch: 24,
                sync: 32,
            },
            v: Axis {
                total: 1098,
                active: 1080,
                front_porch: 3,
                sync: 5,
            },
        },
        hsync_low: false,
        vsync_low: false,
    };

    const LINK_A: Link = Link {
        lane_mbps: 2700,
        lanes: 4,
    };
    const LINK_B: Link = Link {
        lane_mbps: 1620,
        lanes: 2,
    };

    fn run<T>(task: impl Future<Output = T>) -> T {
        super::super::super::step::drive(task, || ())
    }

    fn plan(from: State, want: State) -> Vec<Action> {
        let mut now = from;
        let mut steps = Vec::new();
        while let Some(action) = Action::toward(now, want) {
            steps.push(action);
            now = action.apply(now);
        }
        steps
    }

    fn observable_states() -> impl Iterator<Item = State> {
        (0u8..=255).map(State).filter(|s| s.observable())
    }

    #[test]
    fn every_observable_state_reaches_dark_and_lit_safely() {
        assert_eq!(observable_states().count(), 80);
        for from in observable_states() {
            for want in [State::DARK, State::LIT] {
                let steps = plan(from, want);
                let mut cur = from;
                for &action in &steps {
                    assert!(
                        action.allowed(cur),
                        "guard failed for {action:?} in {cur:?} (from {from:?} to {want:?})"
                    );
                    if action == Action::StopStream {
                        assert!(cur.clear(State::PICTURE), "cut live picture");
                    }
                    if action == Action::DisablePhy {
                        assert!(cur.clear(State::SINK), "phy off under awake sink");
                    }
                    if action == Action::StopTiming {
                        assert!(
                            cur.clear(State::STREAM | State::PICTURE),
                            "otg off under stream or picture"
                        );
                    }
                    cur = action.apply(cur);
                    assert!(
                        cur.observable(),
                        "unobservable intermediate {cur:?} after {action:?}"
                    );
                }
                assert_eq!(cur, want);
                if want == State::DARK {
                    let phy = steps.iter().position(|&a| a == Action::DisablePhy);
                    let otg = steps.iter().position(|&a| a == Action::StopTiming);
                    if let (Some(phy), Some(otg)) = (phy, otg) {
                        assert!(
                            phy < otg,
                            "StopTiming before DisablePhy from {from:?}: {steps:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn planner_preserves_standing_parts_and_dpms_off_order() {
        assert_eq!(
            plan(State::LIT, State::DARK),
            &[
                Action::BlankPicture,
                Action::StopStream,
                Action::SleepSink,
                Action::DisablePhy,
                Action::StopTiming,
            ]
        );

        let retime = plan(State(State::LIT.0 & !State::MODE_OK), State::LIT);
        assert!(retime.iter().all(|a| !matches!(
            a,
            Action::SleepSink
                | Action::DisablePhy
                | Action::EnablePhy
                | Action::WakeSink
                | Action::TrainLink
        )));

        let short_pulse = plan(State(State::LIT.0 & !State::TRAINED), State::LIT);
        assert!(short_pulse.iter().all(|a| !matches!(
            a,
            Action::StopTiming
                | Action::StartTiming
                | Action::SleepSink
                | Action::DisablePhy
                | Action::EnablePhy
                | Action::WakeSink
        )));

        let unplugged = State(State::LIT.0 & !(State::SINK | State::TRAINED | State::LINK_OK));
        let dark = plan(unplugged, State::DARK);
        assert!(!dark.contains(&Action::SleepSink));
    }

    struct SimBlock {
        sink: Sink,
        plugged: bool,
        timing: Option<Mode>,
        picture: Picture,
        stream: bool,
        phy: Option<Link>,
        trained: bool,
        fail_at: Option<usize>,
        calls: usize,
    }

    impl SimBlock {
        fn new() -> Self {
            let mut sink = Sink::monitor(vec![]);
            sink.dpcd.insert(0x600, 2);
            Self {
                sink,
                plugged: true,
                timing: None,
                picture: Picture::Blanked,
                stream: false,
                phy: None,
                trained: false,
                fail_at: None,
                calls: 0,
            }
        }

        fn check_fault(&mut self) -> Result<(), Error> {
            let n = self.calls;
            self.calls += 1;
            if self.fail_at == Some(n) {
                return Err(ErrorKind::DisplayTimeout.at("injected step fault", n, 0u8));
            }
            Ok(())
        }
    }

    struct SimSource;

    impl Source for SimSource {
        fn send(&mut self, _pattern: Option<Pattern>) -> Result<(), Error> {
            Ok(())
        }

        async fn drive(&mut self, _drive: Drive) -> Result<(), Error> {
            Ok(())
        }
    }

    struct SimAux<'a>(&'a mut Sink);

    impl Channel for SimAux<'_> {
        async fn transact(
            &mut self,
            request: &super::super::aux::Request<'_>,
            data: &mut [u8; super::super::aux::MAX_DATA],
        ) -> Result<(super::super::aux::Reply, usize), super::super::aux::Fault> {
            self.0.transact(request, data)
        }

        async fn pause_us(&mut self, us: u32) {
            self.0.pause_us(us);
        }
    }

    impl DisplayBlock for SimBlock {
        type Aux<'a> = SimAux<'a>;

        fn plugged(&mut self) -> Result<bool, Error> {
            Ok(self.plugged)
        }

        async fn aux(&mut self) -> Result<SimAux<'_>, Error> {
            self.sink.plugged = self.plugged;
            Ok(SimAux(&mut self.sink))
        }

        fn timing_mode(&mut self) -> Result<Option<Mode>, Error> {
            Ok(self.timing)
        }

        fn picture(&mut self) -> Result<Picture, Error> {
            Ok(self.picture)
        }

        fn stream_on(&mut self) -> Result<bool, Error> {
            Ok(self.stream)
        }

        fn phy_lanes(&mut self) -> Result<Option<u8>, Error> {
            Ok(self.phy.map(|l| l.lanes))
        }

        fn phy_trained(&mut self) -> Result<bool, Error> {
            Ok(self.trained)
        }

        async fn start_timing(&mut self, mode: &Mode) -> Result<(), Error> {
            self.check_fault()?;
            assert!(self.timing.is_none() && !self.stream);
            self.timing = Some(*mode);
            self.picture = Picture::Blanked;
            Ok(())
        }

        async fn stop_timing(&mut self) -> Result<(), Error> {
            self.check_fault()?;
            assert!(self.timing.is_some() && !self.stream && self.picture == Picture::Blanked);
            self.timing = None;
            Ok(())
        }

        async fn blank_picture(&mut self) -> Result<(), Error> {
            self.check_fault()?;
            assert!(self.timing.is_some());
            self.picture = Picture::Blanked;
            Ok(())
        }

        fn show_picture(&mut self) -> Result<(), Error> {
            self.check_fault()?;
            assert!(self.timing.is_some() && self.stream);
            self.picture = Picture::Live;
            Ok(())
        }

        async fn start_stream(&mut self, _mode: &Mode, _link: Link) -> Result<(), Error> {
            self.check_fault()?;
            assert!(
                self.timing.is_some()
                    && self.picture == Picture::Blanked
                    && self.phy.is_some()
                    && self.trained
                    && !self.stream
            );
            self.stream = true;
            Ok(())
        }

        async fn stop_stream(&mut self) -> Result<(), Error> {
            self.check_fault()?;
            assert!(self.stream && self.picture == Picture::Blanked);
            self.stream = false;
            Ok(())
        }

        async fn enable_phy(&mut self, link: Link) -> Result<(), Error> {
            self.check_fault()?;
            assert!(self.phy.is_none() && !self.stream);
            self.phy = Some(link);
            self.trained = false;
            Ok(())
        }

        async fn disable_phy(&mut self) -> Result<(), Error> {
            self.check_fault()?;
            let awake = self.plugged && self.sink.dpcd.get(&0x600).copied() == Some(1);
            assert!(self.phy.is_some() && !self.stream && !awake);
            self.phy = None;
            self.trained = false;
            Ok(())
        }

        async fn train_link(&mut self, caps: &Caps, link: Link) -> Result<(), Error> {
            self.check_fault()?;
            assert!(self.phy == Some(link) && !self.stream);
            self.sink
                .dpcd
                .extend((0x202..).zip([0x77, 0x77, 0x81, 0, 0, 0]));
            let mut src = SimSource;
            train::train(&mut self.sink, &mut src, caps, link).await?;
            self.trained = true;
            Ok(())
        }
    }

    #[test]
    fn mid_plan_step_failure_recovers_cleanly_on_retry() {
        let caps = run(Caps::read(&mut Sink::monitor(vec![]))).unwrap();
        let target_a = Target {
            link: LINK_A,
            caps,
            mode: MODE_A,
        };
        let target_b = Target {
            link: LINK_B,
            caps,
            mode: MODE_B,
        };

        for (initial, target) in [
            (None, Some(&target_a)),
            (Some(&target_a), None),
            (Some(&target_a), Some(&target_b)),
        ] {
            let want = if target.is_some() {
                State::LIT
            } else {
                State::DARK
            };
            for fail_at in 0..16 {
                let mut sim = SimBlock::new();
                if let Some(start) = initial {
                    run(settle(&mut sim, Some(start))).unwrap();
                }
                sim.calls = 0;
                sim.fail_at = Some(fail_at);
                let res = run(settle(&mut sim, target));
                sim.fail_at = None;
                run(settle(&mut sim, target)).unwrap();
                assert_eq!(run(read_state(&mut sim, target)).unwrap(), want);
                if res.is_ok() {
                    break;
                }
            }
        }
    }
}
