use super::super::dcn::v4_1_0_regs as dcn;
use super::super::platform::{field_get, field_set};
use super::super::reg::{Field, Reg};
use super::sink::Sink;
use super::{BASE_DMU, OracleState};

pub(super) const LINES: usize = dcn::DP_AUX_INSTANCES as usize;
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

const PADS: [(Reg, Field); LINES] = [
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

fn at(reg: Reg, line: usize) -> u32 {
    let Some(at) = reg.at(BASE_DMU) else {
        panic!("the mock lists no base for the register");
    };
    at.dword() + line as u32 * dcn::DP_AUX_INSTANCE_DWORDS
}

impl OracleState {
    fn aux_reg(&self, addr: u32) -> Option<(usize, Reg)> {
        let past = addr.checked_sub(at(dcn::DP_AUX0_AUX_CONTROL, 0))?;
        let line = (past / dcn::DP_AUX_INSTANCE_DWORDS) as usize;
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
        let reading = field_get(word, dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA_RW) != 0;
        let index = engine.index % BUFFER;
        let byte = if reading {
            engine.got[index]
        } else {
            engine.sent[index]
        };
        engine.index += usize::from(reading);
        let word = field_set(word, dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_INDEX, index as u32);
        Some(field_set(
            word,
            dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA,
            byte.into(),
        ))
    }

    pub(super) fn aux_write(&mut self, addr: u32, val: u32) -> bool {
        let Some((line, reg)) = self.aux_reg(addr) else {
            return false;
        };
        let status = at(dcn::DP_AUX0_AUX_SW_STATUS, line);
        let mut keep = val;
        if reg == dcn::DP_AUX0_AUX_CONTROL {
            let reset = field_get(val, dcn::DP_AUX0_AUX_CONTROL_AUX_RESET);
            let engine = &mut self.aux[line];
            engine.resets += u32::from(reset != 0 && !engine.in_reset);
            engine.in_reset = reset != 0;
            keep = field_set(val, dcn::DP_AUX0_AUX_CONTROL_AUX_RESET_DONE, reset);
        } else if reg == dcn::DP_AUX0_AUX_ARB_CONTROL {
            let asked = field_get(val, dcn::DP_AUX0_AUX_ARB_CONTROL_AUX_SW_USE_AUX_REG_REQ);
            let held = dcn::DP_AUX0_AUX_ARB_CONTROL_AUX_REG_RW_CNTL_STATUS;
            let owner = match field_get(self.reg(addr), held) {
                2 => 2,
                _ => asked,
            };
            keep = field_set(val, held, owner);
            keep = field_set(
                keep,
                dcn::DP_AUX0_AUX_ARB_CONTROL_AUX_SW_DONE_USING_AUX_REG,
                0,
            );
        } else if reg == dcn::DP_AUX0_AUX_INTERRUPT_CONTROL {
            let acked = dcn::DP_AUX0_AUX_INTERRUPT_CONTROL_AUX_SW_DONE_ACK;
            if field_get(val, acked) != 0 {
                let was = self.reg(status);
                let done = dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_DONE;
                self.regs.insert(status, field_set(was, done, 0));
            }
            keep = field_set(val, acked, 0);
        } else if reg == dcn::DP_AUX0_AUX_SW_CONTROL {
            let go = dcn::DP_AUX0_AUX_SW_CONTROL_AUX_SW_GO;
            if field_get(val, go) != 0 {
                let count = field_get(val, dcn::DP_AUX0_AUX_SW_CONTROL_AUX_SW_WR_BYTES);
                if let Some(word) = self.aux_send(line, count as usize) {
                    self.aux[line].replying = Some((word, self.scanned_us + REPLY_US));
                    self.aux_replying = true;
                }
            }
            keep = field_set(val, go, 0);
        } else {
            let engine = &mut self.aux[line];
            if field_get(val, dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_AUTOINCREMENT_DISABLE) != 0 {
                engine.index = field_get(val, dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_INDEX) as usize;
            }
            if field_get(val, dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA_RW) == 0 {
                let byte = field_get(val, dcn::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA);
                engine.sent[engine.index % BUFFER] = byte as u8;
                engine.index += 1;
            }
        }
        self.regs.insert(addr, keep);
        true
    }

    fn aux_send(&mut self, line: usize, count: usize) -> Option<u32> {
        let control = self.reg(at(dcn::DP_AUX0_AUX_CONTROL, line));
        let on = field_get(control, dcn::DP_AUX0_AUX_CONTROL_AUX_EN) != 0
            && field_get(control, dcn::DP_AUX0_AUX_CONTROL_AUX_RESET) == 0;
        let arb = self.reg(at(dcn::DP_AUX0_AUX_ARB_CONTROL, line));
        let ours = field_get(arb, dcn::DP_AUX0_AUX_ARB_CONTROL_AUX_REG_RW_CNTL_STATUS) == 1;
        let (pad, i2c_mode) = PADS[line];
        let pad = self.reg(at(pad, 0));
        let mode = self.reg(at(dcn::DC_GPIO_AUX_CTRL_5, 0));
        let aux_pad = field_get(pad, dcn::DC_GPIO_DDC1_MASK_AUX_PAD1_MODE) != 0
            && field_get(pad, dcn::DC_GPIO_DDC1_MASK_DC_GPIO_DDC1CLK_MASK) == 0
            && field_get(pad, dcn::DC_GPIO_DDC1_MASK_DC_GPIO_DDC1DATA_MASK) == 0
            && field_get(mode, i2c_mode) == 0;
        if !(on && ours && aux_pad) {
            return None;
        }
        let done = field_set(0, dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_DONE, 1);
        let detector = field_get(control, dcn::DP_AUX0_AUX_CONTROL_AUX_HPD_SEL);
        let sense =
            self.reg(at(dcn::HPD0_DC_HPD_INT_STATUS, 0) + detector * dcn::HPD_INSTANCE_DWORDS);
        if field_get(sense, dcn::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE) == 0 {
            return Some(field_set(
                done,
                dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_HPD_DISCON,
                1,
            ));
        }
        let now = self.scanned_us;
        let engine = &mut self.aux[line];
        let request = &engine.sent[..count.min(BUFFER)];
        let Some(sink) = engine.sink.as_mut() else {
            return Some(field_set(
                done,
                dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_TIMEOUT,
                1,
            ));
        };
        sink.waited_us += engine.replied_us.map_or(0, |at| now - at);
        let Some(reply) = sink.answer(request) else {
            return Some(field_set(
                done,
                dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_TIMEOUT,
                1,
            ));
        };
        let noise = sink.garbled > 0;
        sink.garbled -= u32::from(noise);
        let len = reply.len().min(BUFFER);
        engine.got[..len].copy_from_slice(&reply[..len]);
        let count = dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_REPLY_BYTE_COUNT;
        let word = field_set(done, count, len as u32);
        Some(field_set(
            word,
            dcn::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_RECV_INVALID_H,
            noise.into(),
        ))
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
