use super::super::dcn::{micro_defs as defs, v4_1_0_regs as dcn};
use super::super::platform::{field_get, field_set};
use super::super::psp::gfx_if_defs::GFX_FW_TYPE_DMUB;
use super::super::reg::Reg;
use super::{BASE_DMU, MOCK_MC_BASE, NAVI48_VBIOS, OracleState, What, firmware};

pub const MICRO_VERSION: u32 = 0x0a00_1234;
pub const MICRO_CAPS: [u8; defs::FEATURE_CAPS_SIZE] = [1, 2, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1];

const CNTL: u32 = reg_addr!(BASE_DMU, dcn::DMCUB_CNTL);
const CNTL2: u32 = reg_addr!(BASE_DMU, dcn::DMCUB_CNTL2);
const STATUS: u32 = reg_addr!(BASE_DMU, dcn::DMCUB_SCRATCH0);
const ANSWER: u32 = reg_addr!(BASE_DMU, dcn::DMCUB_SCRATCH7);
const ASKED: u32 = reg_addr!(BASE_DMU, dcn::DMCUB_GPINT_DATAIN1);
const RPTR: u32 = reg_addr!(BASE_DMU, dcn::DMCUB_INBOX1_RPTR);
const WPTR: u32 = reg_addr!(BASE_DMU, dcn::DMCUB_INBOX1_WPTR);

const UP: u32 = defs::DMUB_FW_BOOT_STATUS_BIT_DAL_FIRMWARE
    | defs::DMUB_FW_BOOT_STATUS_BIT_MAILBOX_READY
    | defs::DMUB_FW_BOOT_STATUS_BIT_HW_POWER_INIT_DONE;
const IDLE: u32 = dcn::DMCUB_CNTL_DMCUB_PWAIT_MODE_STATUS.mask();

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Runs {
    #[default]
    Nothing,
    Rom,
    Image,
}

#[derive(Default)]
pub(super) struct Micro {
    loaded: bool,
    released: bool,
    runs: Runs,
    tried: bool,
    deaf: bool,
    stuck: bool,
}

struct Span {
    at: u64,
    bytes: u32,
}

impl OracleState {
    fn micro_released(&self) -> bool {
        field_get(self.reg(CNTL), dcn::DMCUB_CNTL_DMCUB_ENABLE) != 0
            && field_get(self.reg(CNTL2), dcn::DMCUB_CNTL2_DMCUB_SOFT_RESET) == 0
    }

    pub(super) fn micro_found(&mut self) {
        let released = self.micro_released();
        self.micro = Micro {
            released,
            runs: if released { Runs::Rom } else { Runs::Nothing },
            tried: released,
            ..Micro::default()
        };
    }

    pub(super) fn micro_reset(&mut self) {
        self.micro = Micro::default();
        self.regs.insert(CNTL, 0);
        self.regs
            .insert(CNTL2, dcn::DMCUB_CNTL2_DMCUB_SOFT_RESET.mask());
    }

    pub(super) fn micro_load(&mut self, fw_type: u32, at: u64, len: u32) -> bool {
        if fw_type != GFX_FW_TYPE_DMUB {
            return true;
        }
        let image = firmware::micro();
        let code = &image[firmware::MICRO_CODE_AT..];
        let end = at.saturating_add(len.into());
        self.micro.loaded = end <= self.vram.len() as u64
            && (at..end)
                .map(|i| self.read_u8_vram(i))
                .eq(code.iter().copied());
        self.micro.loaded
    }

    fn micro_span(&self, mc: [Reg; 2], bytes: u32) -> Option<Span> {
        let [lo, hi] = mc.map(|reg| u64::from(self.dmu_reg(reg)));
        let at = (lo | hi << 32).checked_sub(MOCK_MC_BASE)?;
        (at.checked_add(bytes.into())? <= self.vram.len() as u64).then_some(Span { at, bytes })
    }

    fn micro_window(&self, n: u8, base: u32) -> Option<Span> {
        let nth = |reg: Reg, dwords: u32| reg.after(u32::from(n) * dwords);
        let (wide, narrow) = (
            dcn::DMCUB_REGION3_CW_OFFSET_INSTANCE_DWORDS,
            dcn::DMCUB_REGION3_CW_INSTANCE_DWORDS,
        );
        let top = self.dmu_reg(nth(dcn::DMCUB_REGION3_CW0_TOP_ADDRESS, narrow));
        let field = dcn::DMCUB_REGION3_CW0_TOP_ADDRESS_DMCUB_REGION3_CW0_TOP_ADDRESS;
        let open = field_get(
            top,
            dcn::DMCUB_REGION3_CW0_TOP_ADDRESS_DMCUB_REGION3_CW0_ENABLE,
        ) != 0
            && self.dmu_reg(nth(dcn::DMCUB_REGION3_CW0_BASE_ADDRESS, narrow)) == base;
        let bytes = field_get(top, field).checked_sub(field_get(base, field))?;
        let mc = [
            nth(dcn::DMCUB_REGION3_CW0_OFFSET, wide),
            nth(dcn::DMCUB_REGION3_CW0_OFFSET_HIGH, wide),
        ];
        self.micro_span(mc, bytes).filter(|_| open)
    }

    fn micro_region(&self, mc: [Reg; 2], top: Reg) -> Option<Span> {
        let top = self.dmu_reg(top);
        let last = field_get(
            top,
            dcn::DMCUB_REGION5_TOP_ADDRESS_DMCUB_REGION5_TOP_ADDRESS,
        );
        let open = field_get(top, dcn::DMCUB_REGION5_TOP_ADDRESS_DMCUB_REGION5_ENABLE) != 0;
        self.micro_span(mc, last.checked_add(1)?).filter(|_| open)
    }

    fn micro_given(&self) -> Option<()> {
        let vbios = self.micro_window(defs::DMUB_WINDOW_3_VBIOS, defs::DMUB_CW3_BASE)?;
        let mailbox = self.micro_window(defs::DMUB_WINDOW_4_MAILBOX, defs::DMUB_CW4_BASE)?;
        let trace = self.micro_window(defs::DMUB_WINDOW_5_TRACEBUFF, defs::DMUB_CW5_BASE)?;
        let state = self.micro_window(defs::DMUB_WINDOW_6_FW_STATE, defs::DMUB_CW6_BASE)?;
        let traced = self.micro_region(
            [dcn::DMCUB_REGION5_OFFSET, dcn::DMCUB_REGION5_OFFSET_HIGH],
            dcn::DMCUB_REGION5_TOP_ADDRESS,
        )?;
        let shared = self.micro_region(
            [dcn::DMCUB_REGION6_OFFSET, dcn::DMCUB_REGION6_OFFSET_HIGH],
            dcn::DMCUB_REGION6_TOP_ADDRESS,
        )?;
        self.staging.read(vbios.at, vbios.bytes.into());
        let image = self.vram.get(vbios.at as usize..)?;
        let ring = defs::DMUB_RB_SIZE;
        let header = defs::TRACE_BUFFER_ENTRY_OFFSET;
        let placed = [
            (dcn::DMCUB_INBOX1_BASE_ADDRESS, defs::DMUB_CW4_BASE),
            (dcn::DMCUB_INBOX1_SIZE, ring),
            (dcn::DMCUB_OUTBOX1_BASE_ADDRESS, defs::DMUB_CW4_BASE + ring),
            (dcn::DMCUB_OUTBOX1_SIZE, ring),
            (
                dcn::DMCUB_OUTBOX0_BASE_ADDRESS,
                defs::DMUB_REGION5_BASE + header,
            ),
            (dcn::DMCUB_OUTBOX0_SIZE, trace.bytes.wrapping_sub(header)),
            (dcn::DMCUB_INBOX1_RPTR, 0),
            (dcn::DMCUB_INBOX1_WPTR, 0),
            (dcn::DMCUB_OUTBOX1_RPTR, 0),
            (dcn::DMCUB_OUTBOX1_WPTR, 0),
            (dcn::DMCUB_OUTBOX0_RPTR, 0),
            (dcn::DMCUB_OUTBOX0_WPTR, 0),
        ];
        let given = self.micro.loaded
            && field_get(
                self.dmu_reg(dcn::MMHUBBUB_SOFT_RESET),
                dcn::MMHUBBUB_SOFT_RESET_DMUIF_SOFT_RESET,
            ) == 0
            && vbios.bytes as usize >= NAVI48_VBIOS.len()
            && image.starts_with(NAVI48_VBIOS)
            && mailbox.bytes >= 2 * ring
            && trace.bytes >= firmware::MICRO_TRACE_BYTES
            && (traced.at, traced.bytes) == (trace.at, trace.bytes)
            && state.bytes >= firmware::MICRO_STATE_BYTES
            && shared.bytes >= firmware::MICRO_SHARED_BYTES
            && placed
                .iter()
                .all(|&(reg, word)| self.dmu_reg(reg) == word);
        given.then_some(())
    }

    pub(super) fn micro_write(&mut self, addr: u32, val: u32) {
        if ![CNTL, CNTL2, ASKED].contains(&addr) {
            return;
        }
        self.micro.released = self.micro_released();
        if !self.micro.released {
            self.micro = Micro {
                loaded: self.micro.loaded,
                ..Micro::default()
            };
            self.regs.insert(CNTL, self.reg(CNTL) & !IDLE);
            return;
        }
        let asked = field_get(val, defs::GPINT_STATUS) != 0;
        if addr != ASKED || !asked || self.micro.runs == Runs::Nothing || self.micro.deaf {
            return;
        }
        let code = field_get(val, defs::GPINT_COMMAND_CODE);
        let way = self
            .choices
            .choose(What::Firmware("microcontroller side channel", code), 3);
        if way == 2 {
            self.micro.deaf = true;
            return;
        }
        self.regs
            .insert(ASKED, field_set(val, defs::GPINT_STATUS, 0));
        match (way, code, self.micro.runs) {
            (0, defs::DMUB_GPINT__STOP_FW, _) => {
                self.micro.deaf = true;
                self.regs.insert(ANSWER, defs::DMUB_GPINT__STOP_FW_RESPONSE);
                self.regs.insert(CNTL, self.reg(CNTL) | IDLE);
            }
            (0, defs::DMUB_GPINT__GET_FW_VERSION, Runs::Image) => {
                self.regs.insert(ANSWER, MICRO_VERSION);
            }
            _ => {}
        }
    }

    pub(super) fn micro_run(&mut self) {
        if !self.micro.released || self.micro.deaf {
            return;
        }
        if !core::mem::replace(&mut self.micro.tried, true) && self.micro_given().is_some() {
            self.micro.runs = Runs::Image;
            self.regs.insert(STATUS, UP);
        }
        let Some(mailbox) = self.micro_inbox().filter(|_| !self.micro.stuck) else {
            return;
        };
        while self.reg(RPTR) != self.reg(WPTR) {
            let entry = mailbox + u64::from(self.reg(RPTR));
            let header = self.read_u32_vram(entry);
            let kind = field_get(header, defs::CMD_HEADER_TYPE);
            match self
                .choices
                .choose(What::Firmware("microcontroller", kind), 3)
            {
                0 if kind == defs::DMUB_CMD__QUERY_FEATURE_CAPS => {
                    self.write_u32_vram(entry, field_set(header, defs::CMD_HEADER_RET_STATUS, 0));
                    let caps = entry + defs::CMD_HEADER_SIZE as u64;
                    for (at, byte) in (caps..).zip(MICRO_CAPS) {
                        self.vram[at as usize] = byte;
                    }
                }
                0 => self.refused = Some("a microcontroller command is not modelled".into()),
                1 => {}
                _ => {
                    self.micro.stuck = true;
                    return;
                }
            }
            let next = (self.reg(RPTR) + defs::DMUB_RB_CMD_SIZE) % defs::DMUB_RB_SIZE;
            self.regs.insert(RPTR, next);
        }
    }

    fn micro_inbox(&self) -> Option<u64> {
        let mailbox = self.micro_window(defs::DMUB_WINDOW_4_MAILBOX, defs::DMUB_CW4_BASE)?;
        (self.micro.runs == Runs::Image).then_some(mailbox.at)
    }
}
