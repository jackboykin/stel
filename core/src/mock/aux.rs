use super::super::dcn::v4_1_0_regs as dcn;
use super::super::dp::aux::{NATIVE_READ, NATIVE_WRITE};
use super::super::dp::caps::rate_8b10b;
use super::super::reg::{Reg, RegField};
use super::sink::Sink;
use super::{BASE_DMU, OracleState};

pub(super) const LINES: usize = dcn::DP_AUX0_AUX_CONTROL.instances() as usize;
const BUFFER: usize = 32;
const REPLY_US: u64 = 100;

#[derive(Clone, Default)]
pub(super) struct Line {
    pub(super) sink: Option<Sink>,
    sent: [u8; BUFFER],
    got: [u8; BUFFER],
    index: usize,
    replying: Option<(u32, u64)>,
    replied_us: Option<u64>,
    in_reset: bool,
    pub(super) resets: u32,
}

const PADS: [(Reg, RegField); LINES] = [
    (
        dcn::DC_GPIO_DDC1_MASK,
        dcn::DC_GPIO_AUX_CTRL_5_DDC_PAD1_I2CMODE,
    ),
    (
        dcn::DC_GPIO_DDC2_MASK,
        dcn::DC_GPIO_AUX_CTRL_5_DDC_PAD2_I2CMODE,
    ),
    (
        dcn::DC_GPIO_DDC3_MASK,
        dcn::DC_GPIO_AUX_CTRL_5_DDC_PAD3_I2CMODE,
    ),
    (
        dcn::DC_GPIO_DDC4_MASK,
        dcn::DC_GPIO_AUX_CTRL_5_DDC_PAD4_I2CMODE,
    ),
];

fn pattern_sel(dpcd: u8) -> Option<u32> {
    match dpcd {
        0x21 => Some(0),
        0x22 => Some(1),
        0x23 => Some(2),
        0x07 => Some(3),
        _ => None,
    }
}

fn at(reg: Reg, line: usize) -> u32 {
    let Some(at) = reg.at(BASE_DMU) else {
        panic!("the mock lists no base for the register");
    };
    at.dword() + line as u32 * dcn::DP_AUX0_AUX_CONTROL.dwords()
}

impl OracleState {
    pub(super) fn sink_awake_on(&self, hpd: u32) -> bool {
        (0..LINES).any(|line| {
            let on = dcn::DP_AUX0_AUX_CONTROL_AUX_HPD_SEL
                .get(self.reg(at(dcn::DP_AUX0_AUX_CONTROL, line)));
            let sink = self.aux[line].sink.as_ref();
            on == hpd && sink.is_some_and(|s| s.dpcd.get(&0x600) == Some(&1))
        })
    }

    fn aux_reg(&self, addr: u32) -> Option<(usize, Reg)> {
        let past = addr.checked_sub(at(dcn::DP_AUX0_AUX_CONTROL, 0))?;
        let line = (past / dcn::DP_AUX0_AUX_CONTROL.dwords()) as usize;
        if line >= LINES {
            return None;
        }
        [
            dcn::DP_AUX0_AUX_CONTROL,
            dcn::DP_AUX0_AUX_SW_CONTROL,
            dcn::DP_AUX0_AUX_ARB_CONTROL,
            dcn::DP_AUX0_AUX_INTERRUPT_CONTROL,
            dcn::DP_AUX0_AUX_SW_DATA,
        ]
        .into_iter()
        .find(|&reg| at(reg, line) == addr)
        .map(|reg| (line, reg))
    }

    pub(super) fn aux_read(&mut self, addr: u32) -> Option<u32> {
        let (line, dcn::DP_AUX0_AUX_SW_DATA) = self.aux_reg(addr)? else {
            return None;
        };
        let word = self.reg(addr);
        let engine = &mut self.aux[line];
        let reading = dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA_RW.get(word) != 0;
        let index = engine.index % BUFFER;
        let byte = if reading {
            engine.got[index]
        } else {
            engine.sent[index]
        };
        engine.index += usize::from(reading);
        let word = dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_INDEX.set(word, index as u32);
        Some(dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA.set(word, byte.into()))
    }

    pub(super) fn aux_write(&mut self, addr: u32, val: u32) -> bool {
        let Some((line, reg)) = self.aux_reg(addr) else {
            return false;
        };
        let status = at(dcn::DP_AUX0_AUX_SW_STATUS, line);
        let mut keep = val;
        if reg == dcn::DP_AUX0_AUX_CONTROL {
            let reset = dcn::DP_AUX0_AUX_CONTROL_AUX_RESET.get(val);
            let engine = &mut self.aux[line];
            engine.resets += u32::from(reset != 0 && !engine.in_reset);
            engine.in_reset = reset != 0;
            keep = dcn::DP_AUX0_AUX_CONTROL_AUX_RESET_DONE.set(val, reset);
        } else if reg == dcn::DP_AUX0_AUX_ARB_CONTROL {
            let asked = dcn::DP_AUX0_AUX_ARB_CONTROL_AUX_SW_USE_AUX_REG_REQ.get(val);
            let held = dcn::DP_AUX0_AUX_ARB_CONTROL_AUX_REG_RW_CNTL_STATUS;
            let owner = match held.get(self.reg(addr)) {
                2 => 2,
                _ => asked,
            };
            keep = held.set(val, owner);
            keep = dcn::DP_AUX0_AUX_ARB_CONTROL_AUX_SW_DONE_USING_AUX_REG.set(keep, 0);
        } else if reg == dcn::DP_AUX0_AUX_INTERRUPT_CONTROL {
            let acked = dcn::DP_AUX0_AUX_INTERRUPT_CONTROL_AUX_SW_DONE_ACK;
            if acked.get(val) != 0 {
                let was = self.reg(status);
                let done = dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_DONE;
                self.regs.insert(status, done.set(was, 0));
            }
            keep = acked.set(val, 0);
        } else if reg == dcn::DP_AUX0_AUX_SW_CONTROL {
            let go = dcn::DP_AUX0_AUX_SW_CONTROL_AUX_SW_GO;
            if go.get(val) != 0 {
                let count = dcn::DP_AUX0_AUX_SW_CONTROL_AUX_SW_WR_BYTES.get(val);
                if let Some(word) = self.aux_send(line, count as usize) {
                    self.aux[line].replying = Some((word, self.scanned_us + REPLY_US));
                    self.aux_replying = true;
                }
            }
            keep = go.set(val, 0);
        } else {
            let engine = &mut self.aux[line];
            if dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_AUTOINCREMENT_DISABLE.get(val) != 0 {
                engine.index = dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_INDEX.get(val) as usize;
            }
            if dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA_RW.get(val) == 0 {
                let byte = dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA.get(val);
                engine.sent[engine.index % BUFFER] = byte as u8;
                engine.index += 1;
            }
        }
        self.regs.insert(addr, keep);
        true
    }

    fn aux_send(&mut self, line: usize, count: usize) -> Option<u32> {
        let control = self.reg(at(dcn::DP_AUX0_AUX_CONTROL, line));
        let on = dcn::DP_AUX0_AUX_CONTROL_AUX_EN.get(control) != 0
            && dcn::DP_AUX0_AUX_CONTROL_AUX_RESET.get(control) == 0;
        let arb = self.reg(at(dcn::DP_AUX0_AUX_ARB_CONTROL, line));
        let ours = dcn::DP_AUX0_AUX_ARB_CONTROL_AUX_REG_RW_CNTL_STATUS.get(arb) == 1;
        let (pad, i2c_mode) = PADS[line];
        let pad = self.reg(at(pad, 0));
        let mode = self.reg(at(dcn::DC_GPIO_AUX_CTRL_5, 0));
        let aux_pad = dcn::DC_GPIO_DDC1_MASK_AUX_PAD1_MODE.get(pad) != 0
            && dcn::DC_GPIO_DDC1_MASK_DC_GPIO_DDC1CLK_MASK.get(pad) == 0
            && dcn::DC_GPIO_DDC1_MASK_DC_GPIO_DDC1DATA_MASK.get(pad) == 0
            && i2c_mode.get(mode) == 0;
        if !(on && ours && aux_pad) {
            return None;
        }
        let done = dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_DONE.set(0, 1);
        let detector = dcn::DP_AUX0_AUX_CONTROL_AUX_HPD_SEL.get(control);
        let sense = self.reg(
            at(dcn::HPD0_DC_HPD_INT_STATUS, 0) + detector * dcn::HPD0_DC_HPD_INT_STATUS.dwords(),
        );
        if dcn::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE.get(sense) == 0 {
            return Some(dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_HPD_DISCON.set(done, 1));
        }
        let now = self.scanned_us;
        let live_needs = self.aux[line].sink.as_ref().and_then(|s| s.live_needs);
        if let Some(needs) = live_needs {
            let sent = self.aux[line].sent;
            let req = &sent[..count.min(BUFFER)];
            self.live_link_step(line, detector as u8, req, needs);
        }
        let engine = &mut self.aux[line];
        let request = &engine.sent[..count.min(BUFFER)];
        let Some(sink) = engine.sink.as_mut() else {
            return Some(dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_TIMEOUT.set(done, 1));
        };
        sink.waited_us += engine.replied_us.map_or(0, |at| now - at);
        let Some(reply) = sink.answer(request) else {
            return Some(dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_TIMEOUT.set(done, 1));
        };
        let noise = sink.garbled > 0;
        sink.garbled -= u32::from(noise);
        let len = reply.len().min(BUFFER);
        engine.got[..len].copy_from_slice(&reply[..len]);
        let count = dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_REPLY_BYTE_COUNT;
        let word = count.set(done, len as u32);
        Some(dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_RECV_INVALID_H.set(word, noise.into()))
    }

    fn live_link_step(&mut self, line: usize, detector: u8, request: &[u8], needs: (u8, u8)) {
        let &[head, mid, low, ref rest @ ..] = request else {
            return;
        };
        let command = head >> 4;
        let address = u32::from_be_bytes([0, head & 0xf, mid, low]);
        let data = match rest {
            [_, data @ ..] => data,
            [] => &[],
        };
        let phy_idx = self
            .micro
            .phys
            .iter()
            .position(|p| p.on && p.hpd == detector);
        let dp_reg = |phy: usize, reg: Reg| {
            self.dmu_reg(reg.after(phy as u32 * dcn::DP0_DP_LINK_CNTL.dwords()))
        };

        if command == NATIVE_WRITE && (address == 0x102 || address == 0x103) {
            let (pattern_byte, lane_bytes) = if address == 0x102 {
                (data.first().copied(), data.get(1..).unwrap_or(&[]))
            } else {
                (None, data)
            };
            if let Some(p) = pattern_byte.filter(|&p| p != 0) {
                let want_sel = pattern_sel(p);
                let ok = phy_idx.is_some_and(|phy| {
                    let sel = dcn::DP0_DP_DPHY_TRAINING_PATTERN_SEL_DPHY_TRAINING_PATTERN_SEL
                        .get(dp_reg(phy, dcn::DP0_DP_DPHY_TRAINING_PATTERN_SEL));
                    let complete = dcn::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE
                        .get(dp_reg(phy, dcn::DP0_DP_LINK_CNTL));
                    want_sel == Some(sel) && complete == 0
                });
                if !ok {
                    self.refuse("sink told training pattern before source set it");
                }
            }
            if let Some(&first_lane) = lane_bytes.first() {
                let want_drive = first_lane & !0x24;
                let ok = phy_idx.is_some_and(|phy| self.micro.phys[phy].drive == want_drive);
                if !ok {
                    self.refuse("sink told lane drive before source set it");
                }
            }
            return;
        }

        if command != NATIVE_READ || address != 0x202 {
            return;
        }
        let Some(sink) = self.aux[line].sink.as_ref() else {
            return;
        };
        let dpcd = |at: u32| sink.dpcd.get(&at).copied().unwrap_or(0);
        let awake = dpcd(0x600) == 1;
        let told_pattern = dpcd(0x102);
        let rate_mbps = rate_8b10b(dpcd(0x100));
        let lanes = dpcd(0x101) & 0x1f;
        let enhanced = dpcd(0x101) & 0x80 != 0;

        let phy_active = phy_idx.filter(|&phy| {
            let cfg = dp_reg(phy, dcn::DP0_DP_CONFIG);
            let dphy = dp_reg(phy, dcn::DP0_DP_DPHY_CNTL);
            let prbs = dp_reg(phy, dcn::DP0_DP_DPHY_PRBS_CNTL);
            self.dig_be_dp_on(phy as u32)
                && dcn::DP0_DP_CONFIG_DP_UDI_LANES.get(cfg) + 1 == u32::from(lanes)
                && dcn::DP0_DP_DPHY_CNTL_DPHY_BYPASS.get(dphy) == 0
                && dcn::DP0_DP_DPHY_PRBS_CNTL_DPHY_PRBS_EN.get(prbs) == 0
                && rate_mbps.is_some_and(|r| r * 10 == self.micro.phys[phy].symclk_10khz)
                && self.micro.phys[phy].lanes == lanes
        });

        let Some(phy) = phy_active.filter(|_| awake && enhanced) else {
            if let Some(sink) = self.aux[line].sink.as_mut() {
                sink.dpcd.extend((0x202..).zip([0u8; 6]));
            }
            return;
        };

        let complete = dcn::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE
            .get(dp_reg(phy, dcn::DP0_DP_LINK_CNTL))
            != 0;
        let framing = dp_reg(phy, dcn::DP0_DP_LINK_FRAMING_CNTL);
        let passthrough = complete
            && dcn::DP0_DP_LINK_FRAMING_CNTL_DP_VID_ENHANCED_FRAME_MODE.get(framing) != 0
            && dcn::DP0_DP_LINK_FRAMING_CNTL_DP_IDLE_BS_INTERVAL.get(framing) == 0x2000;
        if told_pattern == 0 {
            if !passthrough && let Some(sink) = self.aux[line].sink.as_mut() {
                sink.dpcd.extend((0x202..).zip([0u8; 6]));
            }
            return;
        }

        let sel = dcn::DP0_DP_DPHY_TRAINING_PATTERN_SEL_DPHY_TRAINING_PATTERN_SEL
            .get(dp_reg(phy, dcn::DP0_DP_DPHY_TRAINING_PATTERN_SEL));
        let pattern_matches = !complete && pattern_sel(told_pattern) == Some(sel);
        let cur_drive = self.micro.phys[phy].drive;
        let cur_swing = cur_drive & 3;
        let cur_emph = (cur_drive >> 3) & 3;
        let (need_swing, need_emph) = needs;
        let ask_swing = cur_swing + u8::from(cur_swing < need_swing);
        let ask_emph = cur_emph + u8::from(cur_emph < need_emph);
        let later = matches!(told_pattern, 0x22 | 0x23 | 0x07);

        let mut field = [0u8; 6];
        for l in 0..lanes {
            let as_told = dpcd(0x103 + u32::from(l)) & !0x24 == cur_drive;
            let heard = pattern_matches && as_told;
            let clock = heard && cur_swing >= need_swing;
            let equal = clock && later && cur_emph >= need_emph;
            let status = u8::from(clock) | if equal { 0x06 } else { 0 };
            let (at, shift) = (usize::from(l / 2), 4 * (l % 2));
            field[at] |= status << shift;
            field[4 + at] |= (ask_swing | (ask_emph << 2)) << shift;
        }
        let all = (0..lanes).all(|l| (field[usize::from(l / 2)] >> (4 * (l % 2))) & 7 == 7);
        field[2] = u8::from(all && lanes > 0);
        if let Some(sink) = self.aux[line].sink.as_mut() {
            sink.dpcd.extend((0x202..).zip(field));
        }
    }

    pub(super) fn aux_tick(&mut self) {
        let now = self.scanned_us;
        self.aux_replying = false;
        for line in 0..LINES {
            let engine = &mut self.aux[line];
            let Some((word, due)) = engine.replying else {
                continue;
            };
            if due > now {
                self.aux_replying = true;
                continue;
            }
            (engine.replying, engine.replied_us) = (None, Some(due));
            self.regs.insert(at(dcn::DP_AUX0_AUX_SW_STATUS, line), word);
        }
    }
}
