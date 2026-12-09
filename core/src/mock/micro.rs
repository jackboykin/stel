use super::super::dcn::{micro_defs as defs, v4_1_0_regs as dcn};
use super::super::platform::{field_get, field_set};
use super::super::psp::gfx_if_defs::GFX_FW_TYPE_DMUB;
use super::super::reg::Reg;
use super::super::vbios_defs::CONNECTOR_OBJECT_ID_DISPLAYPORT;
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

#[derive(Clone, Copy, Default)]
pub(super) struct Phy {
    pub(super) on: bool,
    pub(super) hpd: u8,
    pub(super) lanes: u8,
    pub(super) symclk_10khz: u32,
    pub(super) drive: u8,
    pub(super) drive_calls: u32,
}

#[derive(Default)]
pub(super) struct Micro {
    loaded: bool,
    released: bool,
    runs: Runs,
    tried: bool,
    deaf: bool,
    stuck: bool,
    pub(super) phys: [Phy; dcn::DIG_INSTANCES as usize],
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
        let mut phys = [Phy::default(); dcn::DIG_INSTANCES as usize];
        for (i, slot) in phys.iter_mut().enumerate() {
            let dig = |reg: Reg| self.dmu_reg(reg.after(i as u32 * dcn::DIG_INSTANCE_DWORDS));
            let dp = |reg: Reg| self.dmu_reg(reg.after(i as u32 * dcn::DP_INSTANCE_DWORDS));
            if self.dig_be_dp_on(i as u32) {
                let hpd = field_get(
                    dig(dcn::DIG0_DIG_BE_CNTL),
                    dcn::DIG0_DIG_BE_CNTL_DIG_HPD_SELECT,
                ) as u8;
                let lanes = (field_get(dp(dcn::DP0_DP_CONFIG), dcn::DP0_DP_CONFIG_DP_UDI_LANES)
                    as u8)
                    .wrapping_add(1);
                *slot = Phy {
                    on: true,
                    hpd,
                    lanes,
                    symclk_10khz: 27_000,
                    drive: 0,
                    drive_calls: 0,
                };
            }
        }
        self.micro = Micro {
            released,
            runs: if released { Runs::Rom } else { Runs::Nothing },
            tried: released,
            phys,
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
            && placed.iter().all(|&(reg, word)| self.dmu_reg(reg) == word);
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
                phys: self.micro.phys,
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
                0 if kind == defs::DMUB_CMD__VBIOS => self.micro_vbios(entry, header),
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

    fn micro_vbios(&mut self, entry: u64, header: u32) {
        let sub = field_get(header, defs::CMD_HEADER_SUB_TYPE);
        let bytes = field_get(header, defs::CMD_HEADER_PAYLOAD_BYTES) as usize;
        if sub != defs::DMUB_CMD__VBIOS_DIG1_TRANSMITTER_CONTROL || bytes != defs::TX_CONTROL_SIZE {
            self.refused = Some("unexpected vbios microcontroller command".into());
            return;
        }
        let body = entry + defs::CMD_HEADER_SIZE as u64;
        let byte = |off: usize| self.read_u8_vram(body + off as u64);
        let phy = byte(defs::TX_CONTROL_PHYID);
        let action = byte(defs::TX_CONTROL_ACTION);
        let mode_or_drive = byte(defs::TX_CONTROL_DIGMODE);
        let lanes = byte(defs::TX_CONTROL_LANENUM);
        let symclk_10khz = self.read_u32_vram(body + defs::TX_CONTROL_SYMCLK_10KHZ as u64);
        let hpdsel = byte(defs::TX_CONTROL_HPDSEL);
        let digfe_sel = byte(defs::TX_CONTROL_DIGFE_SEL);
        let connobj_id = byte(defs::TX_CONTROL_CONNOBJ_ID);
        if phy >= dcn::DIG_INSTANCES || digfe_sel != 0 || hpdsel == 0 || hpdsel > dcn::HPD_INSTANCES
        {
            self.refused = Some("invalid transmitter control target".into());
            return;
        }
        let dig = |reg: Reg| Self::dmu_at(reg.after(u32::from(phy) * dcn::DIG_INSTANCE_DWORDS));
        let dp = |reg: Reg| Self::dmu_at(reg.after(u32::from(phy) * dcn::DP_INSTANCE_DWORDS));
        let hpd = hpdsel - 1;
        match action {
            defs::ATOM_TRANSMITTER_ACTION_ENABLE => {
                let valid_rate = matches!(symclk_10khz, 16_200 | 27_000 | 54_000 | 81_000);
                let valid_lanes = matches!(lanes, 1 | 2 | 4);
                let cfg = self.reg(dp(dcn::DP0_DP_CONFIG));
                let scram = self.reg(dp(dcn::DP0_DP_DPHY_SCRAM_CNTL));
                let ready = self.dig_be_dp_on(phy.into())
                    && field_get(cfg, dcn::DP0_DP_CONFIG_DP_UDI_LANES) == u32::from(lanes - 1)
                    && field_get(scram, dcn::DP0_DP_DPHY_SCRAM_CNTL_DPHY_SCRAMBLER_ADVANCE) != 0;
                if mode_or_drive != defs::ATOM_ENCODER_MODE_DP
                    || !valid_rate
                    || !valid_lanes
                    || !ready
                {
                    self.refused =
                        Some("transmitter enable with invalid parameters or setup".into());
                    return;
                }
                let cntl_at = dig(dcn::DIG0_DIG_BE_CNTL);
                let cntl = field_set(
                    self.reg(cntl_at),
                    dcn::DIG0_DIG_BE_CNTL_DIG_HPD_SELECT,
                    u32::from(hpd),
                );
                self.regs.insert(cntl_at, cntl);
                self.micro.phys[usize::from(phy)] = Phy {
                    on: true,
                    hpd,
                    lanes,
                    symclk_10khz,
                    drive: 0,
                    drive_calls: 0,
                };
            }
            defs::ATOM_TRANSMITTER_ACTION_SETUP_VSEMPH => {
                let slot = &mut self.micro.phys[usize::from(phy)];
                let swing = mode_or_drive & 3;
                let emph = (mode_or_drive >> 3) & 3;
                let max_bits = mode_or_drive & 0x24;
                if !slot.on
                    || slot.hpd != hpd
                    || slot.lanes != lanes
                    || slot.symclk_10khz != symclk_10khz
                    || connobj_id != CONNECTOR_OBJECT_ID_DISPLAYPORT as u8
                    || max_bits != 0
                    || swing + emph > 3
                {
                    self.refused = Some("transmitter drive command invalid".into());
                    return;
                }
                slot.drive = mode_or_drive;
                slot.drive_calls += 1;
            }
            defs::ATOM_TRANSMITTER_ACTION_DISABLE => {
                if mode_or_drive != defs::ATOM_ENCODER_MODE_DP
                    || connobj_id != CONNECTOR_OBJECT_ID_DISPLAYPORT as u8
                {
                    self.refused = Some("transmitter disable command invalid".into());
                    return;
                }
                if self.sink_awake_on(hpd.into()) {
                    self.refused = Some("a phy turned off under an awake sink".into());
                    return;
                }
                let clk_at = dig(dcn::DIG0_DIG_BE_CLK_CNTL);
                self.regs.insert(
                    clk_at,
                    field_set(self.reg(clk_at), dcn::DIG0_DIG_BE_CLK_CNTL_DIG_BE_CLK_EN, 0),
                );
                let en_at = dig(dcn::DIG0_DIG_BE_EN_CNTL);
                self.regs.insert(
                    en_at,
                    field_set(self.reg(en_at), dcn::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE, 0),
                );
                let cntl_at = dig(dcn::DIG0_DIG_BE_CNTL);
                let source = dcn::DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT;
                let sourced = field_get(self.reg(cntl_at), source);
                self.regs
                    .insert(cntl_at, field_set(self.reg(cntl_at), source, 0));
                for fe in (0..dcn::DIG_INSTANCES).filter(|fe| sourced >> fe & 1 != 0) {
                    let fe_at = |reg: Reg| {
                        Self::dmu_at(reg.after(u32::from(fe) * dcn::DIG_INSTANCE_DWORDS))
                    };
                    let (clock, enable) = (
                        fe_at(dcn::DIG0_DIG_FE_CLK_CNTL),
                        fe_at(dcn::DIG0_DIG_FE_EN_CNTL),
                    );
                    let off =
                        field_set(self.reg(clock), dcn::DIG0_DIG_FE_CLK_CNTL_DIG_FE_CLK_EN, 0);
                    self.regs.insert(clock, off);
                    let off =
                        field_set(self.reg(enable), dcn::DIG0_DIG_FE_EN_CNTL_DIG_FE_ENABLE, 0);
                    self.regs.insert(enable, off);
                }
                self.micro.phys[usize::from(phy)] = Phy::default();
            }
            _ => {
                self.refused = Some("unmodelled transmitter control action".into());
            }
        }
    }
}
