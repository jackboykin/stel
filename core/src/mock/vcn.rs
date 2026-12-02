//! The video block (VCN 5.0.0) as navi 48 answered on 2026-12-02. It runs
//! only what the psp was handed: the host's own writes to the registers
//! that place its firmware do not land, and they read 0xdeadbeef while the
//! block is off. Its ring's pointers have no low four bits.

use std::collections::BTreeMap;
use std::format;

use super::super::nbif::v6_3_1_regs as nbif;
use super::super::platform::field_get;
use super::super::psp::gfx_if_defs::{GFX_FW_TYPE_VCN, GFX_FW_TYPE_VCN0_RAM};
use super::super::vcn::v5_0_0_regs as vcn;
use super::{BASE_NBIF, BASE_VCN, MOCK_MC_BASE, OracleState, What, firmware};

const OFF: u32 = 0xdead_beef;

/// The registers only the psp writes, by their words.
const PSPS: [u32; 21] = [
    reg_addr!(BASE_VCN, vcn::UVD_VCPU_CNTL),
    reg_addr!(BASE_VCN, vcn::UVD_MASTINT_EN),
    reg_addr!(BASE_VCN, vcn::UVD_LMI_CTRL),
    reg_addr!(BASE_VCN, vcn::UVD_LMI_CTRL2),
    reg_addr!(BASE_VCN, vcn::UVD_LMI_VCPU_CACHE_64BIT_BAR_LOW),
    reg_addr!(BASE_VCN, vcn::UVD_LMI_VCPU_CACHE_64BIT_BAR_HIGH),
    reg_addr!(BASE_VCN, vcn::UVD_VCPU_CACHE_OFFSET0),
    reg_addr!(BASE_VCN, vcn::UVD_VCPU_CACHE_SIZE0),
    reg_addr!(BASE_VCN, vcn::UVD_LMI_VCPU_CACHE1_64BIT_BAR_LOW),
    reg_addr!(BASE_VCN, vcn::UVD_LMI_VCPU_CACHE1_64BIT_BAR_HIGH),
    reg_addr!(BASE_VCN, vcn::UVD_VCPU_CACHE_OFFSET1),
    reg_addr!(BASE_VCN, vcn::UVD_VCPU_CACHE_SIZE1),
    reg_addr!(BASE_VCN, vcn::UVD_LMI_VCPU_CACHE2_64BIT_BAR_LOW),
    reg_addr!(BASE_VCN, vcn::UVD_LMI_VCPU_CACHE2_64BIT_BAR_HIGH),
    reg_addr!(BASE_VCN, vcn::UVD_VCPU_CACHE_OFFSET2),
    reg_addr!(BASE_VCN, vcn::UVD_VCPU_CACHE_SIZE2),
    reg_addr!(BASE_VCN, vcn::UVD_LMI_VCPU_NC0_64BIT_BAR_LOW),
    reg_addr!(BASE_VCN, vcn::UVD_LMI_VCPU_NC0_64BIT_BAR_HIGH),
    reg_addr!(BASE_VCN, vcn::UVD_VCPU_NONCACHE_OFFSET0),
    reg_addr!(BASE_VCN, vcn::UVD_VCPU_NONCACHE_SIZE0),
    reg_addr!(BASE_VCN, vcn::UVD_GFX10_ADDR_CONFIG),
];

const RPTR: u32 = reg_addr!(BASE_VCN, vcn::UVD_RB_RPTR);
const WPTR: u32 = reg_addr!(BASE_VCN, vcn::UVD_RB_WPTR);

#[derive(Default)]
pub(super) struct Vcn {
    powered: bool,
    firmware: bool,
    ram: BTreeMap<u32, u32>,
    rptr: u32,
    wptr: u32,
    hung: bool,
}

impl OracleState {
    pub(super) fn vcn_power(&mut self, on: bool) {
        self.vcn.powered = on;
    }

    pub(super) fn vcn_load(&mut self, fw_type: u32, at: u64, len: u32) -> bool {
        if at.saturating_add(len.into()) > self.vram.len() as u64 {
            return false;
        }
        match fw_type {
            GFX_FW_TYPE_VCN => {
                self.vcn.firmware = len == firmware::VCN_BYTES
                    && (0..u64::from(len)).all(|i| self.read_u8_vram(at + i) == firmware::VCN_BYTE);
                return self.vcn.firmware;
            }
            GFX_FW_TYPE_VCN0_RAM => {
                self.vcn.ram.clear();
                for pair in 0..u64::from(len / 8) {
                    let byte = self.read_u32_vram(at + pair * 8) << 2;
                    let soc = match byte.checked_sub(vcn::VCN_AON_IP_ADDRESS) {
                        Some(aon) => vcn::VCN_AON_SOC_ADDRESS + aon,
                        None => vcn::VCN_VID_SOC_ADDRESS + byte - vcn::VCN_VID_IP_ADDRESS,
                    };
                    let value = self.read_u32_vram(at + pair * 8 + 4);
                    self.vcn.ram.insert(soc >> 2, value);
                }
            }
            _ => {}
        }
        true
    }

    pub(super) fn vcn_read(&self, addr: u32) -> Option<u32> {
        match addr {
            RPTR => Some(self.vcn.rptr),
            WPTR => Some(self.vcn.wptr),
            _ => PSPS.contains(&addr).then_some(OFF),
        }
    }

    pub(super) fn vcn_write(&mut self, addr: u32, val: u32) -> bool {
        match addr {
            RPTR => self.vcn.rptr = val & vcn::UVD_RB_WPTR_RB_WPTR.mask(),
            WPTR => self.vcn.wptr = val & vcn::UVD_RB_WPTR_RB_WPTR.mask(),
            _ => return PSPS.contains(&addr),
        }
        true
    }

    pub(super) fn vcn_doorbell(&mut self, dword_index: u32, val: u64) -> bool {
        let port = self.reg(reg_addr!(
            BASE_NBIF,
            nbif::GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL
        ));
        let first = field_get(
            port,
            nbif::GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_RANGE_OFFSET,
        );
        let count = field_get(
            port,
            nbif::GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_RANGE_SIZE,
        );
        let routed = field_get(
            port,
            nbif::GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_ENABLE,
        ) != 0
            && (first..first + count).contains(&dword_index);
        let ctl_at = reg_addr!(BASE_VCN, vcn::VCN_RB1_DB_CTRL);
        let ctl = self.reg(ctl_at);
        let ours = routed
            && ctl & vcn::VCN_RB1_DB_CTRL_EN.mask() != 0
            && field_get(ctl, vcn::VCN_RB1_DB_CTRL_OFFSET) == dword_index;
        if ours {
            self.regs.insert(ctl_at, ctl | 1 << 31);
            self.vcn.wptr = val as u32 & vcn::UVD_RB_WPTR_RB_WPTR.mask();
        }
        ours
    }

    fn vcn_up(&self) -> bool {
        let ram = |r: u32| self.vcn.ram.get(&r).copied().unwrap_or(0);
        let power = self.reg(reg_addr!(BASE_VCN, vcn::UVD_POWER_STATUS));
        let dynamic =
            vcn::UVD_POWER_STATUS_UVD_PG_MODE.mask() | vcn::UVD_POWER_STATUS_UVD_PG_EN.mask();
        let vcpu = ram(reg_addr!(BASE_VCN, vcn::UVD_VCPU_CNTL));
        let shared = (u64::from(ram(reg_addr!(
            BASE_VCN,
            vcn::UVD_LMI_VCPU_NC0_64BIT_BAR_LOW
        ))) | u64::from(ram(reg_addr!(
            BASE_VCN,
            vcn::UVD_LMI_VCPU_NC0_64BIT_BAR_HIGH
        ))) << 32)
            .wrapping_sub(MOCK_MC_BASE);
        let context = u64::from(ram(reg_addr!(
            BASE_VCN,
            vcn::UVD_LMI_VCPU_CACHE2_64BIT_BAR_LOW
        ))) | u64::from(ram(reg_addr!(
            BASE_VCN,
            vcn::UVD_LMI_VCPU_CACHE2_64BIT_BAR_HIGH
        ))) << 32;
        self.vcn.powered
            && !self.vcn.hung
            && self.vcn.firmware
            && power & dynamic == dynamic
            && vcpu & vcn::UVD_VCPU_CNTL_CLK_EN.mask() != 0
            && vcpu & vcn::UVD_VCPU_CNTL_BLK_RST.mask() == 0
            && ram(reg_addr!(BASE_VCN, vcn::UVD_MASTINT_EN)) & vcn::UVD_MASTINT_EN_VCPU_EN.mask()
                != 0
            && ram(reg_addr!(BASE_VCN, vcn::UVD_VCPU_CACHE_SIZE1)) == vcn::AMDGPU_VCN_STACK_SIZE
            && ram(reg_addr!(BASE_VCN, vcn::UVD_VCPU_CACHE_SIZE2)) == vcn::AMDGPU_VCN_CONTEXT_SIZE
            && context >= MOCK_MC_BASE
            && shared < self.vram.len() as u64
            && self.read_u32_vram(shared + vcn::FW_SHARED_PRESENT_FLAG_0)
                & vcn::AMDGPU_FW_SHARED_FLAG_0_UNIFIED_QUEUE
                != 0
            && self.read_u8_vram(shared + vcn::FW_SHARED_SQ_IS_ENABLED) == 1
            && self.reg(reg_addr!(BASE_VCN, vcn::VCN_RB_ENABLE)) & vcn::VCN_RB_ENABLE_RB1_EN.mask()
                != 0
    }

    /// The block runs the first job its ring holds and reads on to where the
    /// writes end, passing over what else it was handed.
    pub(super) fn vcn_run(&mut self) {
        let words =
            self.reg(reg_addr!(BASE_VCN, vcn::UVD_RB_SIZE)) & vcn::UVD_RB_WPTR_RB_WPTR.mask();
        if self.vcn.rptr == self.vcn.wptr || words == 0 || !self.vcn_up() {
            return;
        }
        if self.choices.choose(What::Video, 2) == 1 {
            self.vcn.hung = true;
            return;
        }
        let ring = (u64::from(self.reg(reg_addr!(BASE_VCN, vcn::UVD_RB_BASE_LO)))
            | u64::from(self.reg(reg_addr!(BASE_VCN, vcn::UVD_RB_BASE_HI))) << 32)
            .wrapping_sub(MOCK_MC_BASE);
        if ring.saturating_add(u64::from(words) * 4) > self.vram.len() as u64 {
            self.vcn.hung = true;
            return;
        }
        let mut ended = false;
        while self.vcn.rptr != self.vcn.wptr {
            let word = self.read_u32_vram(ring + u64::from(self.vcn.rptr) * 4);
            match word {
                vcn::VCN_ENC_CMD_END => ended = true,
                vcn::VCN_ENC_CMD_NO_OP => {}
                _ => {
                    self.refused = Some(format!("video command {word:#x} is not modelled"));
                    self.vcn.hung = true;
                    return;
                }
            }
            self.vcn.rptr = (self.vcn.rptr + 1) % words;
        }
        if !ended {
            self.refused = Some("the video ring was handed padding alone".into());
        }
    }

    pub(super) fn vcn_reset(&mut self) {
        self.vcn = Vcn::default();
        let block = reg_addr!(BASE_VCN, vcn::UVD_POWER_STATUS) & !0x7ff;
        self.regs
            .retain(|at, _| !(block..block + 0x1000).contains(at));
        self.regs
            .insert(reg_addr!(BASE_VCN, vcn::UVD_POWER_STATUS), 1);
    }
}
