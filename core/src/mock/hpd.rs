use super::super::dcn::v4_1_0_regs as dcn;
use super::super::ih::v7_0_regs::SOC15_IH_CLIENTID_DCE;
use super::super::platform::{field_get, field_set};
use super::super::reg::{Field, Reg};
use super::{BASE_DMU, OracleState};

pub(super) const DETECTORS: usize = dcn::HPD_INSTANCES as usize;

const LINE_CONTEXTS: [u8; DETECTORS] = [
    dcn::DCN_1_0__CTXID__DC_HPD1_INT,
    dcn::DCN_1_0__CTXID__DC_HPD2_INT,
    dcn::DCN_1_0__CTXID__DC_HPD3_INT,
    dcn::DCN_1_0__CTXID__DC_HPD4_INT,
];
const PULSE_CONTEXTS: [u8; DETECTORS] = [
    dcn::DCN_1_0__CTXID__DC_HPD1_RX_INT,
    dcn::DCN_1_0__CTXID__DC_HPD2_RX_INT,
    dcn::DCN_1_0__CTXID__DC_HPD3_RX_INT,
    dcn::DCN_1_0__CTXID__DC_HPD4_RX_INT,
];

#[derive(Clone, Copy, Default)]
pub(super) struct Detector {
    sensed: Option<(bool, u64)>,
    control: u32,
    delayed: bool,
    status: bool,
    pulsed: bool,
}

fn at(reg: Reg, detector: usize) -> u32 {
    let Some(at) = reg.at(BASE_DMU) else {
        panic!("the mock lists no base for the register");
    };
    at.dword() + detector as u32 * dcn::HPD_INSTANCE_DWORDS
}

fn set(word: u32, field: Field) -> bool {
    field_get(word, field) != 0
}

impl OracleState {
    fn hpd_of(&self, addr: u32, reg: Reg) -> Option<usize> {
        (0..DETECTORS).find(|&n| at(reg, n) == addr)
    }

    fn hpd_raising(&self, n: usize) -> [bool; 2] {
        let d = self.hpd[n];
        let control = d.control;
        [
            d.status && set(control, dcn::HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_EN),
            d.pulsed && set(control, dcn::HPD0_DC_HPD_INT_CONTROL_DC_HPD_RX_INT_EN),
        ]
    }

    fn hpd_raise(&mut self, n: usize, before: [bool; 2]) {
        let now = self.hpd_raising(n);
        for (context, (was, is)) in [LINE_CONTEXTS[n], PULSE_CONTEXTS[n]]
            .into_iter()
            .zip(before.into_iter().zip(now))
        {
            if is && !was {
                let src = dcn::DCN_1_0__SRCID__DC_HPD1_INT;
                self.ih_raise(SOC15_IH_CLIENTID_DCE, src, 0, [context.into(), 0]);
            }
        }
    }

    pub(super) fn hpd_tick(&mut self) {
        let now = self.scanned_us;
        self.hpd_filtering = false;
        for n in 0..DETECTORS {
            let status = self.reg(at(dcn::HPD0_DC_HPD_INT_STATUS, n));
            let sense = set(status, dcn::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE);
            let filter = self.reg(at(dcn::HPD0_DC_HPD_TOGGLE_FILT_CNTL, n));
            let written = self.reg(at(dcn::HPD0_DC_HPD_INT_CONTROL, n));
            let before = self.hpd_raising(n);
            let d = &mut self.hpd[n];
            let control = d.control;
            let Some((was, since)) = d.sensed else {
                d.sensed = Some((sense, now));
                d.delayed = sense;
                d.control = written;
                continue;
            };
            let since = if sense == was { since } else { now };
            d.sensed = Some((sense, since));
            let delay = field_get(
                filter,
                if sense {
                    dcn::HPD0_DC_HPD_TOGGLE_FILT_CNTL_DC_HPD_CONNECT_INT_DELAY
                } else {
                    dcn::HPD0_DC_HPD_TOGGLE_FILT_CNTL_DC_HPD_DISCONNECT_INT_DELAY
                },
            );
            if d.delayed == sense {
                continue;
            }
            if now - since < u64::from(delay) * 10_000 {
                self.hpd_filtering = true;
                continue;
            }
            d.delayed = sense;
            let polarity = set(control, dcn::HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_POLARITY);
            d.status |= sense == polarity;
            self.hpd_raise(n, before);
        }
    }

    pub(super) fn hpd_read(&mut self, addr: u32) -> Option<u32> {
        let n = self.hpd_of(addr, dcn::HPD0_DC_HPD_INT_STATUS)?;
        self.hpd_tick();
        let d = self.hpd[n];
        let word = field_set(
            self.reg(addr),
            dcn::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE_DELAYED,
            d.delayed.into(),
        );
        let word = field_set(
            word,
            dcn::HPD0_DC_HPD_INT_STATUS_DC_HPD_INT_STATUS,
            d.status.into(),
        );
        Some(field_set(
            word,
            dcn::HPD0_DC_HPD_INT_STATUS_DC_HPD_RX_INT_STATUS,
            d.pulsed.into(),
        ))
    }

    pub(super) fn hpd_write(&mut self, addr: u32, val: u32) -> bool {
        let Some(n) = self.hpd_of(addr, dcn::HPD0_DC_HPD_INT_CONTROL) else {
            return false;
        };
        self.hpd_tick();
        let before = self.hpd_raising(n);
        let (ack, rx_ack) = (
            dcn::HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_ACK,
            dcn::HPD0_DC_HPD_INT_CONTROL_DC_HPD_RX_INT_ACK,
        );
        let kept = val & !(ack.mask() | rx_ack.mask());
        let d = &mut self.hpd[n];
        d.status &= !set(val, ack);
        d.pulsed &= !set(val, rx_ack);
        d.control = kept;
        self.regs.insert(addr, kept);
        self.hpd_raise(n, before);
        true
    }

    pub(super) fn hpd_pulse(&mut self, n: usize) {
        let before = self.hpd_raising(n);
        self.hpd[n].pulsed = true;
        self.hpd_raise(n, before);
    }
}
