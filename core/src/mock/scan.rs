//! Timing generator 0 and pipe 0 as a lit card runs them, which is all of
//! its display the model moves. What was measured on a navi 48 at
//! 1920x1080 and 60 Hz is kept as measured:
//!
//! The generator counts lines from the one the vertical sync pulse starts
//! on and steps `OTG_STATUS_FRAME_COUNT` there. It counts along a line from
//! where the horizontal pulse starts, a step for as many pixels as
//! `OTG_H_TIMING_DIV_MODE_CURR` says (four, read as 3).
//!
//! The rest is as amdgpu takes it to be. Vstartup falls on line
//! `OTG_V_BLANK_END - VSTARTUP_START + 1` (`optc1_program_timing`), and a
//! flip waiting on pipe 0 is taken there: the card takes it at vupdate, some
//! pixels on. Each of the two events sets its occurred flag, and its
//! interrupt status is that flag while its interrupt is enabled; the
//! handler's ring is written an entry when the status rises, so not again
//! until the flag has been cleared (`dal_irq_service_ack`). Of
//! `OTG_GLOBAL_SYNC_STATUS` the model keeps vstartup's flags only: its
//! other events' read as last written.

use super::super::dcn::v4_1_0_regs as dcn;
use super::super::ih::v7_0_regs::SOC15_IH_CLIENTID_DCE;
use super::super::platform::{field_get, field_set};
use super::super::reg::Field;
use super::{BASE_DMU, OracleState};

const FRAME_US: u64 = 16_667;

const POSITION: u32 = reg_addr!(BASE_DMU, dcn::OTG0_OTG_STATUS_POSITION);
const FRAMES: u32 = reg_addr!(BASE_DMU, dcn::OTG0_OTG_STATUS_FRAME_COUNT);
const SYNC: u32 = reg_addr!(BASE_DMU, dcn::OTG0_OTG_GLOBAL_SYNC_STATUS);
const FLIPPED: u32 = reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT);
const FLIP_CONTROL: u32 = reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_FLIP_CONTROL);
const SURFACE: u32 = reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS);

struct Event {
    at: u32,
    enable: Field,
    occurred: Field,
    status: Field,
    clear: Field,
    src: u8,
}

const VSTARTUP: Event = Event {
    at: SYNC,
    enable: dcn::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_INT_EN,
    occurred: dcn::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_EVENT_OCCURRED,
    status: dcn::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_INT_STATUS,
    clear: dcn::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_EVENT_CLEAR,
    src: dcn::DCN_1_0__SRCID__DC_D1_OTG_VSTARTUP,
};

const FLIP: Event = Event {
    at: FLIPPED,
    enable: dcn::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_INT_MASK,
    occurred: dcn::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_OCCURRED,
    status: dcn::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_INT_STATUS,
    clear: dcn::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_CLEAR,
    src: dcn::DCN_1_0__SRCID__HUBP0_FLIP_INTERRUPT,
};

impl OracleState {
    fn scanning(&self) -> bool {
        let control = self.reg(reg_addr!(BASE_DMU, dcn::OTG0_OTG_CONTROL));
        !self.gone && field_get(control, dcn::OTG0_OTG_CONTROL_OTG_MASTER_EN) != 0
    }

    fn frame(&self) -> (u64, u64, u64) {
        let lines = field_get(
            self.reg(reg_addr!(BASE_DMU, dcn::OTG0_OTG_V_TOTAL)),
            dcn::OTG0_OTG_V_TOTAL_OTG_V_TOTAL,
        ) + 1;
        let pixels = field_get(
            self.reg(reg_addr!(BASE_DMU, dcn::OTG0_OTG_H_TOTAL)),
            dcn::OTG0_OTG_H_TOTAL_OTG_H_TOTAL,
        ) + 1;
        let div = field_get(
            self.reg(reg_addr!(BASE_DMU, dcn::OTG0_OTG_H_TIMING_CNTL)),
            dcn::OTG0_OTG_H_TIMING_CNTL_OTG_H_TIMING_DIV_MODE_CURR,
        );
        let blank_end = field_get(
            self.reg(reg_addr!(BASE_DMU, dcn::OTG0_OTG_V_BLANK_START_END)),
            dcn::OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_END,
        );
        let start = field_get(
            self.reg(reg_addr!(BASE_DMU, dcn::OTG0_OTG_VSTARTUP_PARAM)),
            dcn::OTG0_OTG_VSTARTUP_PARAM_VSTARTUP_START,
        );
        let vstartup = (lines + blank_end + 1 - start) % lines;
        (lines.into(), (pixels / (div + 1)).into(), vstartup.into())
    }

    /// The cpu waits `us` microseconds. Generator 0 keeps the cpu's time:
    /// a frame starts each sixtieth of a second of it and comes to vstartup
    /// some lines on, and the generator does what falls to it at each if it
    /// runs.
    pub(super) fn scan(&mut self, us: u64) {
        let (from, to) = (self.scanned_us, self.scanned_us + us);
        self.scanned_us = to;
        if to < self.scan_due {
            return;
        }
        let (lines, _, vstartup) = self.frame();
        let reach = vstartup * FRAME_US / lines;
        let times = (from / FRAME_US..=to / FRAME_US + 1)
            .flat_map(|frame| [(frame * FRAME_US, false), (frame * FRAME_US + reach, true)]);
        for (at, reached) in times {
            if at > to {
                self.scan_due = at;
                break;
            }
            if at <= from || !self.scanning() {
                continue;
            }
            if reached {
                self.occurs(&VSTARTUP);
                self.take_flip();
            } else {
                let count = dcn::OTG0_OTG_STATUS_FRAME_COUNT_OTG_FRAME_COUNT;
                let frames = self.reg(FRAMES);
                self.regs.insert(
                    FRAMES,
                    field_set(frames, count, field_get(frames, count) + 1),
                );
            }
        }
    }

    pub(super) fn scan_read(&self, at: u32) -> Option<u32> {
        if at != POSITION || !self.scanning() {
            return None;
        }
        let (lines, steps, _) = self.frame();
        let into = self.scanned_us % FRAME_US;
        let line = into * lines / FRAME_US;
        let step = (into * lines % FRAME_US) * steps / FRAME_US;
        let word = field_set(0, dcn::OTG0_OTG_STATUS_POSITION_OTG_VERT_COUNT, line as u32);
        Some(field_set(
            word,
            dcn::OTG0_OTG_STATUS_POSITION_OTG_HORZ_COUNT,
            step as u32,
        ))
    }

    pub(super) fn scan_write(&mut self, at: u32, val: u32) -> bool {
        if at == FLIP_CONTROL {
            let pending = dcn::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_PENDING.mask();
            self.regs
                .insert(at, val & !pending | self.reg(at) & pending);
        } else if at == SURFACE {
            self.regs.insert(at, val);
            self.latch_surface();
        } else if let Some(event) = [VSTARTUP, FLIP].iter().find(|event| event.at == at) {
            // Its flags are the card's, and its clear bit reads as zero.
            let flags = event.occurred.mask() | event.status.mask();
            let mut word = val & !(flags | event.clear.mask()) | self.reg(at) & flags;
            if field_get(val, event.clear) != 0 {
                word = field_set(word, event.occurred, 0);
            }
            self.regs.insert(at, word);
            self.level(event);
        } else {
            return false;
        }
        true
    }

    /// Pipe 0's low surface address written latches its surface, high word
    /// too (`hubp401_program_surface_flip_and_addr`; nothing takes the
    /// surface update lock that would hold it): a flip waits on the pipe
    /// from then, which an immediate one takes at once.
    fn latch_surface(&mut self) {
        let control = self.reg(FLIP_CONTROL);
        let pending = dcn::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_PENDING;
        self.regs
            .insert(FLIP_CONTROL, field_set(control, pending, 1));
        if field_get(control, dcn::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_TYPE) != 0 {
            self.take_flip();
        }
    }

    fn take_flip(&mut self) {
        let control = self.reg(FLIP_CONTROL);
        let pending = dcn::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_PENDING;
        if field_get(control, pending) == 0 || !self.scanning() {
            return;
        }
        self.regs
            .insert(FLIP_CONTROL, field_set(control, pending, 0));
        let high =
            dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_PRIMARY_SURFACE_ADDRESS_HIGH.mask();
        let hi = self.reg(reg_addr!(
            BASE_DMU,
            dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH
        ));
        self.regs.insert(
            reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE),
            self.reg(SURFACE),
        );
        self.regs.insert(
            reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH),
            hi & high,
        );
        self.occurs(&FLIP);
    }

    fn occurs(&mut self, event: &Event) {
        let word = self.reg(event.at);
        self.regs
            .insert(event.at, field_set(word, event.occurred, 1));
        self.level(event);
    }

    /// An event's interrupt status follows its flag and its enable, and
    /// raises the interrupt as it rises.
    fn level(&mut self, event: &Event) {
        let word = self.reg(event.at);
        let up = field_get(word, event.occurred) != 0 && field_get(word, event.enable) != 0;
        self.regs
            .insert(event.at, field_set(word, event.status, up.into()));
        if up && field_get(word, event.status) == 0 {
            self.ih_raise(SOC15_IH_CLIENTID_DCE, event.src, 0, [0; 2]);
        }
    }
}
