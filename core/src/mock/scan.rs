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
//!
//! The generator's first crc engine, once enabled, has each frame's sums
//! from the line the next starts on. The card's are a crc of the pixels it
//! sent, which is not known: the model's are of the surface the pipe
//! fetched, each color's top eight bits added up, and nothing unless one of
//! the engine's windows alone is the frame's active part and no more.
//!
//! What a frame is fetched with is what the pipe held at the vstartup before
//! it. While the update lock is held none of it is taken, a flip least of all,
//! and the lock reads held only once it has been read as not.

use super::super::dcn::v4_1_0::{CRC_WINDOWS, DPG_SOLID_BLACK, SCALING_BYPASS};
use super::super::dcn::v4_1_0_regs as dcn;
use super::super::ih::v7_0_regs::SOC15_IH_CLIENTID_DCE;
use super::super::platform::{field_get, field_set};
use super::super::reg::{Field, Reg};
use super::{BASE_DMU, MOCK_MC_BASE, OracleState};

const POSITION: u32 = reg_addr!(BASE_DMU, dcn::OTG0_OTG_STATUS_POSITION);
const FRAMES: u32 = reg_addr!(BASE_DMU, dcn::OTG0_OTG_STATUS_FRAME_COUNT);
const SYNC: u32 = reg_addr!(BASE_DMU, dcn::OTG0_OTG_GLOBAL_SYNC_STATUS);
const FLIPPED: u32 = reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT);
const FLIP_CONTROL: u32 = reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_FLIP_CONTROL);
const SURFACE: u32 = reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS);
const HUBP_CNTL: u32 = reg_addr!(BASE_DMU, dcn::HUBP0_DCHUBP_CNTL);
const CONTROL: u32 = reg_addr!(BASE_DMU, dcn::OTG0_OTG_CONTROL);
const FIFO: u32 = reg_addr!(BASE_DMU, dcn::DIG0_DIG_FIFO_CTRL0);
const FE_CLOCK: u32 = reg_addr!(BASE_DMU, dcn::DIG0_DIG_FE_CLK_CNTL);
const STREAM: u32 = reg_addr!(BASE_DMU, dcn::DP0_DP_VID_STREAM_CNTL);
const DPG_CONTROL: u32 = reg_addr!(BASE_DMU, dcn::DPG0_DPG_CONTROL);
const DPG_STATUS: u32 = reg_addr!(BASE_DMU, dcn::DPG0_DPG_STATUS);
const DPG_R: u32 = reg_addr!(BASE_DMU, dcn::DPG0_DPG_COLOUR_R_CR);
const DPG_G: u32 = reg_addr!(BASE_DMU, dcn::DPG0_DPG_COLOUR_G_Y);
const DPG_B: u32 = reg_addr!(BASE_DMU, dcn::DPG0_DPG_COLOUR_B_CB);
const UPDATE_LOCK: u32 = reg_addr!(BASE_DMU, dcn::OTG0_OTG_MASTER_UPDATE_LOCK);
const FETCH: [u32; 5] = [
    reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_SURFACE_PITCH),
    reg_addr!(BASE_DMU, dcn::HUBP0_DCSURF_SURFACE_CONFIG),
    reg_addr!(BASE_DMU, dcn::HUBPRET0_HUBPRET_CONTROL),
    reg_addr!(BASE_DMU, dcn::CNVC_CFG0_CNVC_SURFACE_PIXEL_FORMAT),
    reg_addr!(BASE_DMU, dcn::FMT0_FMT_BIT_DEPTH_CONTROL),
];
const SURFACE_HIGH: u32 = reg_addr!(BASE_DMU, dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH);
const CURSOR_LOCK: u32 = reg_addr!(BASE_DMU, dcn::CUR_VUPDATE_LOCK_SET0);
const CURSOR: [u32; 9] = [
    reg_addr!(BASE_DMU, dcn::CURSOR0_0_CURSOR_CONTROL),
    reg_addr!(BASE_DMU, dcn::CURSOR0_0_CURSOR_SURFACE_ADDRESS),
    reg_addr!(BASE_DMU, dcn::CURSOR0_0_CURSOR_SURFACE_ADDRESS_HIGH),
    reg_addr!(BASE_DMU, dcn::CURSOR0_0_CURSOR_SIZE),
    reg_addr!(BASE_DMU, dcn::CURSOR0_0_CURSOR_POSITION),
    reg_addr!(BASE_DMU, dcn::CURSOR0_0_CURSOR_HOT_SPOT),
    reg_addr!(BASE_DMU, dcn::CURSOR0_0_CURSOR_DST_OFFSET),
    reg_addr!(BASE_DMU, dcn::HUBPREQ0_CURSOR_SETTINGS),
    reg_addr!(BASE_DMU, dcn::CM_CUR0_CURSOR0_CONTROL),
];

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

pub(super) type Fetch = [u32; FETCH.len()];

const TEN_BITS: u32 = 10;

/// The hub hands a pixel's lowest color on from source 2, its middle one
/// from 1 and its highest from 3.
fn colors_at([_, config, crossbar, ..]: Fetch) -> Option<[u32; 3]> {
    let format = dcn::HUBP0_DCSURF_SURFACE_CONFIG_SURFACE_PIXEL_FORMAT;
    let tops = match field_get(config, format) {
        8 => [0, 8, 16],
        TEN_BITS => [2, 12, 22],
        _ => return None,
    };
    let mut at = [
        dcn::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CR_R,
        dcn::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_Y_G,
        dcn::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CB_B,
    ]
    .map(|source| field_get(crossbar, source));
    for source in &mut at {
        *source = tops[[2, 1, 3].iter().position(|s| s == source)?];
    }
    Some(at)
}

struct FrameTiming {
    lines: u64,
    steps: u64,
    vstartup: u64,
}

impl OracleState {
    pub(super) fn dmu_at(reg: Reg) -> u32 {
        let Some(at) = reg.at(BASE_DMU) else {
            panic!("the mock lists no base for the register");
        };
        at.dword()
    }

    pub(super) fn dmu_reg(&self, reg: Reg) -> u32 {
        self.reg(Self::dmu_at(reg))
    }

    pub(super) fn dig_be_dp_on(&self, phy: u32) -> bool {
        let dig = |reg: Reg| self.dmu_reg(reg.after(phy * dcn::DIG_INSTANCE_DWORDS));
        let clk = dig(dcn::DIG0_DIG_BE_CLK_CNTL);
        let en = dig(dcn::DIG0_DIG_BE_EN_CNTL);
        field_get(clk, dcn::DIG0_DIG_BE_CLK_CNTL_DIG_BE_CLK_EN) != 0
            && field_get(clk, dcn::DIG0_DIG_BE_CLK_CNTL_DIG_BE_MODE) == 0
            && field_get(en, dcn::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE) != 0
    }

    fn hubp_blanked(&self) -> bool {
        field_get(self.reg(HUBP_CNTL), dcn::HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN) != 0
    }

    fn update_lock(&self, field: Field) -> bool {
        field_get(self.reg(UPDATE_LOCK), field) != 0
    }

    pub(super) fn scan_found(&mut self) {
        self.fetching = FETCH.map(|at| self.reg(at));
        self.dpg_black_active = self.dpg_configured_black(0);
        self.last_frame_black = self.dpg_black_active || self.hubp_blanked();
    }

    fn dpg_configured_black(&self, opp: u32) -> bool {
        let off = opp * dcn::DPG_INSTANCE_DWORDS;
        let cntl = self.reg(DPG_CONTROL + off);
        field_get(cntl, dcn::DPG0_DPG_CONTROL_DPG_EN) != 0
            && field_get(cntl, dcn::DPG0_DPG_CONTROL_DPG_MODE) == DPG_SOLID_BLACK
            && self.reg(DPG_R + off) == 0
            && self.reg(DPG_G + off) == 0
            && self.reg(DPG_B + off) == 0
    }

    fn latch_dpg(&mut self) {
        for opp in 0..u32::from(dcn::DPG_INSTANCES) {
            let at = DPG_STATUS + opp * dcn::DPG_INSTANCE_DWORDS;
            let pending = dcn::DPG0_DPG_STATUS_DPG_DOUBLE_BUFFER_PENDING;
            self.regs.insert(at, field_set(self.reg(at), pending, 0));
        }
        self.dpg_black_active = self.dpg_configured_black(0);
        if !self.dpg_black_active && !self.hubp_blanked() {
            self.last_frame_black = false;
        }
    }

    fn scanning(&self) -> bool {
        let running = dcn::OTG0_OTG_CONTROL_OTG_CURRENT_MASTER_EN_STATE;
        !self.gone && field_get(self.reg(CONTROL), running) != 0
    }

    fn frame_us(&self) -> u64 {
        let total = |reg, field| u64::from(field_get(self.dmu_reg(reg), field)) + 1;
        let pixels = total(dcn::OTG0_OTG_H_TOTAL, dcn::OTG0_OTG_H_TOTAL_OTG_H_TOTAL)
            * total(dcn::OTG0_OTG_V_TOTAL, dcn::OTG0_OTG_V_TOTAL_OTG_V_TOTAL);
        let whole = field_get(
            self.dmu_reg(dcn::OTG_PIXEL_RATE_DIV),
            dcn::OTG_PIXEL_RATE_DIV_DPDTO0_INT,
        );
        let hz = u64::from(whole) * u64::from(self.dmu_reg(dcn::DP_DTO0_MODULO))
            + u64::from(self.dmu_reg(dcn::DP_DTO0_PHASE));
        (pixels * 1_000_000 + hz / 2)
            .checked_div(hz)
            .unwrap_or(u64::MAX)
            .max(1)
    }

    fn frame_begins(&mut self) {
        self.last_frame_black = self.dpg_black_active || self.hubp_blanked();
        let control = self.reg(CONTROL);
        let told = field_get(control, dcn::OTG0_OTG_CONTROL_OTG_MASTER_EN);
        let running = dcn::OTG0_OTG_CONTROL_OTG_CURRENT_MASTER_EN_STATE;
        self.regs.insert(CONTROL, field_set(control, running, told));
        for i in 0..u32::from(dcn::DP_INSTANCES) {
            let at = STREAM + i * dcn::DP_INSTANCE_DWORDS;
            let word = self.reg(at);
            let on = field_get(word, dcn::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE);
            let status = dcn::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_STATUS;
            self.regs.insert(at, field_set(word, status, on));
        }
    }

    fn frame(&self) -> FrameTiming {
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
        FrameTiming {
            lines: lines.into(),
            steps: (pixels / (div + 1)).into(),
            vstartup: vstartup.into(),
        }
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
        let FrameTiming {
            lines, vstartup, ..
        } = self.frame();
        let frame_us = self.frame_us();
        let reach = vstartup * frame_us / lines;
        let times = (from / frame_us..=to / frame_us + 1)
            .flat_map(|frame| [(frame * frame_us, false), (frame * frame_us + reach, true)]);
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
                self.latch_dpg();
                self.take_flip();
            } else {
                self.frame_begins();
                let count = dcn::OTG0_OTG_STATUS_FRAME_COUNT_OTG_FRAME_COUNT;
                let frames = self.reg(FRAMES);
                self.regs.insert(
                    FRAMES,
                    field_set(frames, count, field_get(frames, count) + 1),
                );
                self.sum_frame();
            }
        }
    }

    fn sum_frame(&mut self) {
        let control = self.dmu_reg(dcn::OTG0_OTG_CRC_CNTL);
        if field_get(control, dcn::OTG0_OTG_CRC_CNTL_OTG_CRC_EN) == 0 {
            return;
        }
        let h_blank = self.dmu_reg(dcn::OTG0_OTG_H_BLANK_START_END);
        let v_blank = self.dmu_reg(dcn::OTG0_OTG_V_BLANK_START_END);
        let active = [
            field_get(h_blank, dcn::OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_START)
                - field_get(h_blank, dcn::OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_END),
            field_get(v_blank, dcn::OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_START)
                - field_get(v_blank, dcn::OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_END),
        ];
        let covered = CRC_WINDOWS.iter().any(|window| {
            window.iter().zip(active).all(|(w, active)| {
                let extent = self.dmu_reg(w.reg);
                field_get(extent, w.start) == 0 && field_get(extent, w.end) == active
            })
        });
        let either = field_get(control, dcn::OTG0_OTG_CRC_CNTL_OTG_CRC0_SELECT) == 0;
        let mode = field_get(
            self.dmu_reg(dcn::DSCL0_SCL_MODE),
            dcn::DSCL0_SCL_MODE_DSCL_MODE,
        );
        let mut sums = [0u32; 3];
        if let Some(colors) = colors_at(self.fetching)
            && covered
            && either
            && mode == SCALING_BYPASS
            && !self.dpg_black_active
        {
            let viewport = self.dmu_reg(dcn::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION);
            let width = dcn::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH;
            let height = dcn::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT;
            let pitch = dcn::HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH;
            let pitch = (field_get(self.fetching[0], pitch) + 1) * 4;
            let high = dcn::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_SURFACE_EARLIEST_INUSE_ADDRESS_HIGH;
            let surface = u64::from(self.dmu_reg(dcn::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE))
                | u64::from(field_get(
                    self.dmu_reg(dcn::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH),
                    high,
                )) << 32;
            let first = (surface - MOCK_MC_BASE) as usize;
            for row in 0..field_get(viewport, height) as usize {
                let row = first + row * pitch as usize;
                let pixels = &self.vram[row..row + field_get(viewport, width) as usize * 4];
                for &pixel in pixels.as_chunks::<4>().0 {
                    for (sum, at) in sums.iter_mut().zip(colors) {
                        *sum += u32::from_le_bytes(pixel) >> at & 0xff;
                    }
                }
            }
        }
        let [red, green, blue] = sums;
        let red_green = field_set(0, dcn::OTG0_OTG_CRC0_DATA_RG_CRC0_R_CR, red);
        self.regs.insert(
            reg_addr!(BASE_DMU, dcn::OTG0_OTG_CRC0_DATA_RG),
            field_set(red_green, dcn::OTG0_OTG_CRC0_DATA_RG_CRC0_G_Y, green),
        );
        self.regs.insert(
            reg_addr!(BASE_DMU, dcn::OTG0_OTG_CRC0_DATA_B),
            field_set(0, dcn::OTG0_OTG_CRC0_DATA_B_CRC0_B_CB, blue),
        );
    }

    pub(super) fn scan_read(&mut self, at: u32) -> Option<u32> {
        if at == UPDATE_LOCK {
            let word = self.reg(at);
            let held = self.update_lock(dcn::OTG0_OTG_MASTER_UPDATE_LOCK_OTG_MASTER_UPDATE_LOCK);
            let status = dcn::OTG0_OTG_MASTER_UPDATE_LOCK_UPDATE_LOCK_STATUS;
            self.regs.insert(at, field_set(word, status, held.into()));
            return Some(word);
        }
        if at != POSITION || !self.scanning() {
            return None;
        }
        let FrameTiming { lines, steps, .. } = self.frame();
        let frame_us = self.frame_us();
        let into = self.scanned_us % frame_us;
        let line = into * lines / frame_us;
        let step = (into * lines % frame_us) * steps / frame_us;
        let word = field_set(0, dcn::OTG0_OTG_STATUS_POSITION_OTG_VERT_COUNT, line as u32);
        Some(field_set(
            word,
            dcn::OTG0_OTG_STATUS_POSITION_OTG_HORZ_COUNT,
            step as u32,
        ))
    }

    fn feeds_a_live_link(&self, fe: u32) -> bool {
        (0..u32::from(dcn::DIG_INSTANCES)).any(|be| {
            let dig = |reg: Reg| self.dmu_reg(reg.after(be * dcn::DIG_INSTANCE_DWORDS));
            let dp = |reg: Reg| self.dmu_reg(reg.after(be * dcn::DP_INSTANCE_DWORDS));
            let cntl = dig(dcn::DIG0_DIG_BE_CNTL);
            field_get(cntl, dcn::DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT) >> fe & 1 != 0
                && field_get(
                    dig(dcn::DIG0_DIG_BE_EN_CNTL),
                    dcn::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE,
                ) != 0
                && field_get(
                    dp(dcn::DP0_DP_LINK_CNTL),
                    dcn::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE,
                ) != 0
                && self.sink_awake_on(field_get(cntl, dcn::DIG0_DIG_BE_CNTL_DIG_HPD_SELECT))
        })
    }

    fn stream_active_on_otg0(&self) -> bool {
        let fe_cntl = reg_addr!(BASE_DMU, dcn::DIG0_DIG_FE_CNTL);
        let fe_en = reg_addr!(BASE_DMU, dcn::DIG0_DIG_FE_EN_CNTL);
        (0..u32::from(dcn::DP_INSTANCES)).any(|i| {
            let stream = self.reg(STREAM + i * dcn::DP_INSTANCE_DWORDS);
            let active = field_get(stream, dcn::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE) != 0
                || field_get(stream, dcn::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_STATUS) != 0;
            let fe_on = field_get(
                self.reg(fe_en + i * dcn::DIG_INSTANCE_DWORDS),
                dcn::DIG0_DIG_FE_EN_CNTL_DIG_FE_ENABLE,
            ) != 0;
            let otg = field_get(
                self.reg(fe_cntl + i * dcn::DIG_INSTANCE_DWORDS),
                dcn::DIG0_DIG_FE_CNTL_DIG_SOURCE_SELECT,
            );
            active && fe_on && otg == 0
        })
    }

    fn write_otg_control(&mut self, val: u32) {
        let was_en = field_get(self.reg(CONTROL), dcn::OTG0_OTG_CONTROL_OTG_MASTER_EN) != 0;
        let now_en = field_get(val, dcn::OTG0_OTG_CONTROL_OTG_MASTER_EN) != 0;
        if was_en && !now_en && self.stream_active_on_otg0() {
            self.refuse("timing generator stopped under an active video stream");
        }
        if !was_en && now_en {
            self.scan_found();
        }
        let running = dcn::OTG0_OTG_CONTROL_OTG_CURRENT_MASTER_EN_STATE;
        let now = field_get(self.reg(CONTROL), running)
            | field_get(val, dcn::OTG0_OTG_CONTROL_OTG_MASTER_EN);
        self.regs.insert(CONTROL, field_set(val, running, now));
    }

    fn write_stream_cntl(&mut self, i: u32, val: u32) {
        let at = STREAM + i * dcn::DP_INSTANCE_DWORDS;
        let was_en = field_get(
            self.reg(at),
            dcn::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE,
        ) != 0;
        let now_en = field_get(val, dcn::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE) != 0;
        if was_en && !now_en && self.scanning() && !self.last_frame_black {
            self.refuse("video stream stopped before a black frame scanned out");
        }
        let status = dcn::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_STATUS;
        let word = field_set(val, status, field_get(self.reg(at), status));
        self.regs.insert(at, word);
    }

    fn write_dpg_control(&mut self, opp: u32, val: u32) {
        let at = DPG_CONTROL + opp * dcn::DPG_INSTANCE_DWORDS;
        self.regs.insert(at, val);
        let status_at = DPG_STATUS + opp * dcn::DPG_INSTANCE_DWORDS;
        let pending = dcn::DPG0_DPG_STATUS_DPG_DOUBLE_BUFFER_PENDING;
        if self.scanning() {
            self.regs
                .insert(status_at, field_set(self.reg(status_at), pending, 1));
            if opp == 0 && field_get(val, dcn::DPG0_DPG_CONTROL_DPG_EN) == 0 {
                self.last_frame_black = false;
            }
        } else {
            self.regs
                .insert(status_at, field_set(self.reg(status_at), pending, 0));
            if opp == 0 {
                self.dpg_black_active = self.dpg_configured_black(0);
            }
        }
    }

    pub(super) fn scan_write(&mut self, at: u32, val: u32) -> bool {
        let fe_enable = reg_addr!(BASE_DMU, dcn::DIG0_DIG_FE_EN_CNTL);
        if let Some(fe) = (0..u32::from(dcn::DIG_INSTANCES)).find(|fe| {
            at == fe_enable + fe * dcn::DIG_INSTANCE_DWORDS
                && field_get(val, dcn::DIG0_DIG_FE_EN_CNTL_DIG_FE_ENABLE) == 0
        }) && self.feeds_a_live_link(fe)
        {
            self.refuse("an encoder turned off under a live link");
        }
        let lock = dcn::CUR_VUPDATE_LOCK_SET0_CUR_VUPDATE_LOCK_SET;
        if CURSOR.contains(&at) && self.scanning() && field_get(self.reg(CURSOR_LOCK), lock) == 0 {
            self.refuse("the cursor written outside its lock");
        }
        let status = dcn::OTG0_OTG_MASTER_UPDATE_LOCK_UPDATE_LOCK_STATUS;
        if (FETCH.contains(&at) || [SURFACE, SURFACE_HIGH].contains(&at))
            && self.scanning()
            && !self.update_lock(status)
        {
            self.refuse("the surface written outside the update lock");
        }
        if at == CONTROL {
            self.write_otg_control(val);
        } else if at == UPDATE_LOCK {
            self.regs.insert(at, val & !status.mask());
        } else if let Some(opp) = (0..u32::from(dcn::DPG_INSTANCES))
            .find(|opp| at == DPG_CONTROL + opp * dcn::DPG_INSTANCE_DWORDS)
        {
            self.write_dpg_control(opp, val);
        } else if let Some(i) =
            (0..u32::from(dcn::DIG_INSTANCES)).find(|i| at == FIFO + i * dcn::DIG_INSTANCE_DWORDS)
        {
            let clock = self.reg(FE_CLOCK + i * dcn::DIG_INSTANCE_DWORDS);
            let clocked = field_get(clock, dcn::DIG0_DIG_FE_CLK_CNTL_DIG_FE_CLK_EN);
            let reset = field_get(val, dcn::DIG0_DIG_FIFO_CTRL0_DIG_FIFO_RESET);
            let done = dcn::DIG0_DIG_FIFO_CTRL0_DIG_FIFO_RESET_DONE;
            self.regs.insert(
                FIFO + i * dcn::DIG_INSTANCE_DWORDS,
                field_set(val, done, reset & clocked),
            );
        } else if let Some(i) =
            (0..u32::from(dcn::DP_INSTANCES)).find(|i| at == STREAM + i * dcn::DP_INSTANCE_DWORDS)
        {
            self.write_stream_cntl(i, val);
        } else if at == FLIP_CONTROL {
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
    /// too (`hubp401_program_surface_flip_and_addr`): a flip waits on the
    /// pipe from then, which an immediate one takes at once.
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
        let locked = self.update_lock(dcn::OTG0_OTG_MASTER_UPDATE_LOCK_OTG_MASTER_UPDATE_LOCK);
        if field_get(control, pending) == 0 || !self.scanning() || locked {
            return;
        }
        self.fetching = FETCH.map(|at| self.reg(at));
        self.judge_fetch();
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

    fn judge_fetch(&mut self) {
        let [_, config, _, processor, depth] = self.fetching;
        let hub = field_get(
            config,
            dcn::HUBP0_DCSURF_SURFACE_CONFIG_SURFACE_PIXEL_FORMAT,
        );
        let processor = field_get(
            processor,
            dcn::CNVC_CFG0_CNVC_SURFACE_PIXEL_FORMAT_CNVC_SURFACE_PIXEL_FORMAT,
        );
        let dither = [
            dcn::FMT0_FMT_BIT_DEPTH_CONTROL_FMT_SPATIAL_DITHER_EN,
            dcn::FMT0_FMT_BIT_DEPTH_CONTROL_FMT_SPATIAL_DITHER_DEPTH,
        ]
        .map(|field| field_get(depth, field));
        if colors_at(self.fetching).is_none() {
            self.refuse("a surface scanned in no layout the model knows");
        }
        if hub != processor {
            self.refuse("the hub and the pixel processor read one surface two ways");
        }
        if dither != if hub == TEN_BITS { [1, 1] } else { [0, 0] } {
            self.refuse("a surface dithered, or not, against its depth");
        }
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
