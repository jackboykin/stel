//! The video block (VCN 5.0.0) as navi 48 answered on 2026-12-02. It runs
//! only what the psp was handed: the host's own writes to the registers
//! that place its firmware do not land, and they read 0xdeadbeef while the
//! block is off. Its ring's pointers have no low four bits.

use std::collections::BTreeMap;
use std::vec::Vec;

use super::super::gmc::mmhub_v4_1_0_regs as mh;
use super::super::ih::v7_0_regs::{SOC21_IH_CLIENTID_VCN, VCN_5_0__SRCID__UVD_ENC_GENERAL_PURPOSE};
use super::super::mem::{BLOCK_SIZE, VramBlock};
use super::super::nbif::v6_3_1_regs as nbif;
use super::super::platform::field_get;
use super::super::psp::gfx_if_defs::{GFX_FW_TYPE_VCN, GFX_FW_TYPE_VCN0_RAM};
use super::super::vcn::messages::{BODY_AT, ENGINE_BYTES};
use super::super::vcn::{messages_defs as msg, v5_0_0_regs as vcn};
use super::super::vm_defs::{AMDGPU_PTE_READABLE, AMDGPU_PTE_WRITEABLE};
use super::{
    BASE_MMHUB, BASE_NBIF, BASE_VCN, MOCK_FB_OFFSET, MOCK_MC_BASE, OracleState, What, firmware,
};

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
const POWER_STATUS: u32 = reg_addr!(BASE_VCN, vcn::UVD_POWER_STATUS);
const RB_ENABLE: u32 = reg_addr!(BASE_VCN, vcn::VCN_RB_ENABLE);
const VCN_WINDOW_START: u32 = POWER_STATUS & !0x7ff;
const VCN_WINDOW_END: u32 = VCN_WINDOW_START + 0x1000;

const ENGINE: u32 = 17;
const ENGINE_DIST: u32 =
    mh::MMVM_INVALIDATE_ENG1_REQ.offset() - mh::MMVM_INVALIDATE_ENG0_REQ.offset();
const SEM: u32 = reg_addr!(BASE_MMHUB, mh::MMVM_INVALIDATE_ENG0_SEM) + ENGINE_DIST * ENGINE;
const REQ: u32 = reg_addr!(BASE_MMHUB, mh::MMVM_INVALIDATE_ENG0_REQ) + ENGINE_DIST * ENGINE;
const ACK: u32 = reg_addr!(BASE_MMHUB, mh::MMVM_INVALIDATE_ENG0_ACK) + ENGINE_DIST * ENGINE;
const RANGE_DIST: u32 = mh::MMVM_INVALIDATE_ENG1_ADDR_RANGE_LO32.offset()
    - mh::MMVM_INVALIDATE_ENG0_ADDR_RANGE_LO32.offset();
const RANGE_LO: u32 =
    reg_addr!(BASE_MMHUB, mh::MMVM_INVALIDATE_ENG0_ADDR_RANGE_LO32) + RANGE_DIST * ENGINE;
const RANGE_HI: u32 =
    reg_addr!(BASE_MMHUB, mh::MMVM_INVALIDATE_ENG0_ADDR_RANGE_HI32) + RANGE_DIST * ENGINE;

enum VcnErr {
    Silent,
    Card(&'static str),
    Message(&'static str),
}

#[derive(Default)]
pub(super) struct Vcn {
    powered: bool,
    firmware: bool,
    ram: BTreeMap<u32, u32>,
    rptr: u32,
    wptr: u32,
    hung: bool,
    wedged: bool,
    posted: bool,
    dpg_idle_ticks: u8,
    started: bool,
    sem: bool,
}

impl OracleState {
    fn vcn_shared_vram(&self) -> Option<u64> {
        let ram = |r: u32| self.vcn.ram.get(&r).copied().unwrap_or(0);
        let mc = u64::from(ram(reg_addr!(
            BASE_VCN,
            vcn::UVD_LMI_VCPU_NC0_64BIT_BAR_LOW
        ))) | u64::from(ram(reg_addr!(
            BASE_VCN,
            vcn::UVD_LMI_VCPU_NC0_64BIT_BAR_HIGH
        ))) << 32;
        let off = mc.checked_sub(MOCK_MC_BASE)?;
        (off.saturating_add(vcn::FW_SHARED_SIZE) <= self.vram.len() as u64).then_some(off)
    }

    pub(super) const fn vcn_wedged(&self) -> bool {
        self.vcn.wedged
    }

    /// The block holds a job it has not ended: one gated so is given up
    /// on, and comes back sound. Whether the driver waited its leash out
    /// first is the schedule's to judge.
    const fn vcn_given_up(&self) -> bool {
        self.vcn.hung || self.vcn.rptr != self.vcn.wptr
    }

    pub(super) fn vcn_power(&mut self, on: bool) {
        if on {
            self.vcn.powered = true;
            self.vcn.posted = false;
            self.vcn.dpg_idle_ticks = 0;
        } else {
            if self.vcn.powered
                && (self.vcn.posted || (self.vcn.dpg_idle_ticks > 0 && !self.vcn_given_up()))
            {
                self.vcn.wedged = true;
            }
            self.regs
                .retain(|at, _| !(VCN_WINDOW_START..VCN_WINDOW_END).contains(at));
            self.vcn.hung = false;
            self.vcn.powered = false;
            self.vcn.started = false;
            self.vcn.dpg_idle_ticks = 0;
        }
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

    pub(super) fn vcn_read(&mut self, addr: u32) -> Option<u32> {
        if (VCN_WINDOW_START..VCN_WINDOW_END).contains(&addr) && !PSPS.contains(&addr) {
            self.vcn.posted = false;
        }
        match addr {
            RPTR => Some(self.vcn.rptr),
            WPTR => Some(self.vcn.wptr),
            SEM => Some(u32::from(!core::mem::replace(&mut self.vcn.sem, true))),
            _ => PSPS.contains(&addr).then_some(OFF),
        }
    }

    pub(super) fn vcn_write(&mut self, addr: u32, val: u32) -> bool {
        if PSPS.contains(&addr) {
            return true;
        }
        if (VCN_WINDOW_START..VCN_WINDOW_END).contains(&addr) {
            self.vcn.posted = true;
        }
        match addr {
            POWER_STATUS => {
                let prev = self.reg(POWER_STATUS);
                let leaving_dpg = self.vcn.started
                    && prev & vcn::UVD_POWER_STATUS_UVD_PG_MODE.mask() != 0
                    && val & vcn::UVD_POWER_STATUS_UVD_PG_MODE.mask() == 0;
                if leaving_dpg {
                    let hold_off = self.vcn_shared_vram().is_some_and(|shared| {
                        self.read_u8_vram(shared + vcn::FW_SHARED_SQ_QUEUE_MODE)
                            & vcn::FW_QUEUE_DPG_HOLD_OFF
                            != 0
                    });
                    if (self.vcn.dpg_idle_ticks > 0 && !self.vcn_given_up()) || !hold_off {
                        self.vcn.wedged = true;
                    }
                }
                let next = if self.vcn.dpg_idle_ticks > 0 {
                    val & !vcn::UVD_POWER_STATUS_UVD_POWER_STATUS.mask()
                } else {
                    val
                };
                self.regs.insert(POWER_STATUS, next);
            }
            RB_ENABLE => {
                if val & vcn::VCN_RB_ENABLE_RB1_EN.mask() != 0 {
                    self.vcn.started = true;
                }
                self.regs.insert(RB_ENABLE, val);
            }
            RPTR => {
                let rb_off = self.reg(RB_ENABLE) & vcn::VCN_RB_ENABLE_RB1_EN.mask() == 0;
                let reset_set = self.vcn_shared_vram().is_some_and(|shared| {
                    self.read_u8_vram(shared + vcn::FW_SHARED_SQ_QUEUE_MODE)
                        & vcn::FW_QUEUE_RING_RESET
                        != 0
                });
                if self.vcn.rptr == 0 || (rb_off && reset_set) {
                    self.vcn.rptr = val & vcn::UVD_RB_WPTR_RB_WPTR.mask();
                }
            }
            WPTR => self.vcn.wptr = val & vcn::UVD_RB_WPTR_RB_WPTR.mask(),
            SEM => self.vcn.sem = val & 1 != 0,
            RANGE_LO | RANGE_HI => _ = self.regs.insert(addr, val),
            REQ => {
                let contexts = field_get(val, mh::MMVM_INVALIDATE_ENG0_REQ_PER_VMID_INVALIDATE_REQ);
                let answered = if self.vcn.sem { contexts } else { 0 };
                // The engine answers whatever its range, and forgets only
                // within it: one left as a reset leaves it forgets nothing.
                if (self.reg(RANGE_LO), self.reg(RANGE_HI)) == (0xffff_ffff, 0x1f) {
                    self.tlb_video_invalidated(answered);
                }
                self.regs.insert(ACK, answered);
            }
            _ => return false,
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
        if ours && !self.vcn.posted {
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
            && !self.vcn.wedged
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
            && self.read_u8_vram(shared + vcn::FW_SHARED_SQ_QUEUE_MODE)
                & (vcn::FW_QUEUE_RING_RESET | vcn::FW_QUEUE_DPG_HOLD_OFF)
                == 0
            && self.reg(reg_addr!(BASE_VCN, vcn::VCN_RB_ENABLE)) & vcn::VCN_RB_ENABLE_RB1_EN.mask()
                != 0
    }

    /// The block runs the first job its ring holds and reads on to where the
    /// writes end, passing over what else it was handed.
    pub(super) fn vcn_run(&mut self) {
        if self.vcn.powered && self.vcn.dpg_idle_ticks > 0 && self.vcn.rptr == self.vcn.wptr {
            self.vcn.dpg_idle_ticks -= 1;
            if self.vcn.dpg_idle_ticks == 0 {
                let power =
                    self.reg(POWER_STATUS) | vcn::UVD_POWER_STATUS__UVD_POWER_STATUS_TILES_OFF;
                self.regs.insert(POWER_STATUS, power);
            }
        }
        let words =
            self.reg(reg_addr!(BASE_VCN, vcn::UVD_RB_SIZE)) & vcn::UVD_RB_WPTR_RB_WPTR.mask();
        if self.vcn.rptr == self.vcn.wptr || words == 0 || !self.vcn_up() {
            return;
        }
        if self.choices.choose(What::Video, 2) == 1 {
            self.vcn.hung = true;
            return;
        }
        let awake = self.reg(POWER_STATUS) & !vcn::UVD_POWER_STATUS_UVD_POWER_STATUS.mask();
        self.regs.insert(POWER_STATUS, awake);
        self.vcn.dpg_idle_ticks = 2;
        let ring = (u64::from(self.reg(reg_addr!(BASE_VCN, vcn::UVD_RB_BASE_LO)))
            | u64::from(self.reg(reg_addr!(BASE_VCN, vcn::UVD_RB_BASE_HI))) << 32)
            .wrapping_sub(MOCK_MC_BASE);
        if ring.saturating_add(u64::from(words) * 4) > self.vram.len() as u64 {
            self.vcn.hung = true;
            return;
        }
        let mut ended = false;
        while self.vcn.rptr != self.vcn.wptr {
            let mut command = [0u32; 5];
            command[0] = self.read_u32_vram(ring + u64::from(self.vcn.rptr) * 4);
            let len = match command[0] {
                vcn::VCN_ENC_CMD_REG_WRITE => 3,
                vcn::VCN_ENC_CMD_REG_WAIT | vcn::VCN_ENC_CMD_FENCE => 4,
                vcn::VCN_ENC_CMD_IB => 5,
                _ => 1,
            };
            let left = self.vcn.wptr.wrapping_sub(self.vcn.rptr) % words;
            if len > left {
                self.vcn.hung = true;
                return;
            }
            for (i, word) in (1..len).zip(&mut command[1..]) {
                *word = self.read_u32_vram(ring + u64::from((self.vcn.rptr + i) % words) * 4);
            }
            if !ended && let Err(why) = self.vcn_command(command) {
                match why {
                    VcnErr::Silent => {}
                    VcnErr::Card(msg) => self.refuse_video(None, msg),
                    VcnErr::Message(msg) => {
                        let queue = self.vcn_job_queue(ring, words);
                        self.refuse_video(queue, msg);
                    }
                }
                self.vcn.hung = true;
                return;
            }
            ended |= command[0] == vcn::VCN_ENC_CMD_END;
            self.vcn.rptr = (self.vcn.rptr + len) % words;
        }
        if !ended {
            self.refuse("the video ring was handed padding alone");
        }
    }

    fn vcn_job_queue(&self, ring: u64, words: u32) -> Option<VramBlock> {
        let mut at = self.vcn.rptr;
        while at != self.vcn.wptr {
            let op = self.read_u32_vram(ring + u64::from(at) * 4);
            let len = match op {
                vcn::VCN_ENC_CMD_REG_WRITE => 3,
                vcn::VCN_ENC_CMD_REG_WAIT | vcn::VCN_ENC_CMD_FENCE => 4,
                vcn::VCN_ENC_CMD_IB => 5,
                _ => 1,
            };
            let left = self.vcn.wptr.wrapping_sub(at) % words;
            if len > left {
                return None;
            }
            if op == vcn::VCN_ENC_CMD_FENCE {
                let lo = self.read_u32_vram(ring + u64::from((at + 1) % words) * 4);
                let hi = self.read_u32_vram(ring + u64::from((at + 2) % words) * 4);
                let off = (u64::from(lo) | u64::from(hi) << 32).checked_sub(MOCK_MC_BASE)?;
                return (off < self.vram.len() as u64)
                    .then_some(VramBlock((off / BLOCK_SIZE) as u32));
            }
            if op == vcn::VCN_ENC_CMD_END {
                return None;
            }
            at = (at + len) % words;
        }
        None
    }

    fn vcn_command(&mut self, command: [u32; 5]) -> Result<(), VcnErr> {
        let [_, a, b, c, _] = command;
        match command[0] {
            vcn::VCN_ENC_CMD_NO_OP | vcn::VCN_ENC_CMD_END => {}
            vcn::VCN_ENC_CMD_TRAP => self.ih_raise(
                SOC21_IH_CLIENTID_VCN,
                VCN_5_0__SRCID__UVD_ENC_GENERAL_PURPOSE,
                0,
                [0, 0],
            ),
            vcn::VCN_ENC_CMD_FENCE => {
                let at = (u64::from(a) | u64::from(b) << 32).wrapping_sub(MOCK_MC_BASE);
                if at.saturating_add(4) > self.vram.len() as u64 {
                    return Err(VcnErr::Silent);
                }
                self.write_u32_vram(at, c);
            }
            vcn::VCN_ENC_CMD_REG_WAIT => {
                if self.reg(a >> 2) & b != c {
                    return Err(VcnErr::Silent);
                }
            }
            vcn::VCN_ENC_CMD_REG_WRITE => return Err(VcnErr::Card("a video job wrote a register")),
            vcn::VCN_ENC_CMD_IB => {
                let tables = self
                    .context_tables(a)
                    .ok_or(VcnErr::Card("a video job named no context"))?;
                if tables == 0 {
                    return Err(VcnErr::Card(
                        "a video job named a context pointing at no tables",
                    ));
                }
                let root = (tables & !0xfff)
                    .checked_sub(MOCK_FB_OFFSET)
                    .ok_or(VcnErr::Silent)?;
                self.tlb_video_walk(a, root).map_err(VcnErr::Card)?;
                let [_, _, lo, hi, dwords] = command;
                return self
                    .vcn_message(tables, u64::from(lo) | u64::from(hi) << 32, dwords)
                    .map_err(|e| match e {
                        Some(msg) => VcnErr::Message(msg),
                        None => VcnErr::Silent,
                    });
            }
            _ => return Err(VcnErr::Card("a video command is not modelled")),
        }
        Ok(())
    }

    fn context_tables(&self, context: u32) -> Option<u64> {
        let lo = reg_addr!(BASE_MMHUB, mh::MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32);
        let hi = reg_addr!(BASE_MMHUB, mh::MMVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32);
        let at = |base: u32| self.reg(base + 2 * context);
        (context < 16).then(|| u64::from(at(lo)) | u64::from(at(hi)) << 32)
    }

    fn vcn_message(
        &mut self,
        tables: u64,
        va: u64,
        dwords: u32,
    ) -> Result<(), Option<&'static str>> {
        let root = tables & !0xfff;
        let through = |s: &Self, va: u64, need: u64| {
            s.staging
                .unobserved(|| s.translate_va(root, va, need))
                .ok_or(None)
        };
        let mut words = Vec::new();
        for i in 0..u64::from(dwords) {
            let at = through(self, va + i * 4, AMDGPU_PTE_READABLE)?;
            words.push(self.read_u32_target(at));
        }
        let field = |at: usize, (offset, _): (usize, usize)| words.get((at + offset) / 4).copied();
        if words.get(..2)
            != Some(
                &[
                    msg::RADEON_VCN_ENGINE_INFO_SIZE,
                    msg::RADEON_VCN_ENGINE_INFO,
                ][..],
            )
            || words.get(3) != Some(&(dwords * 4))
        {
            return Err(Some("a video message is not framed"));
        }
        match (words[2], field(ENGINE_BYTES, msg::IB_PACKAGE_PACKAGE_TYPE)) {
            (
                msg::RADEON_VCN_ENGINE_TYPE_COMMON,
                Some(msg::RADEON_VCN_IB_COMMON_OP_WRITEMEMORY),
            ) => {
                let Some(lo) = field(BODY_AT, msg::WRITE_MEMORY_DEST_ADDR_LO) else {
                    return Err(Some("a write to memory too short"));
                };
                let Some(hi) = field(BODY_AT, msg::WRITE_MEMORY_DEST_ADDR_HI) else {
                    return Err(Some("a write to memory too short"));
                };
                let Some(data) = field(BODY_AT, msg::WRITE_MEMORY_DATA) else {
                    return Err(Some("a write to memory too short"));
                };
                let at = through(
                    self,
                    u64::from(lo) | u64::from(hi) << 32,
                    AMDGPU_PTE_WRITEABLE,
                )?;
                self.write_u32_target(at, data);
                Ok(())
            }
            (msg::RADEON_VCN_ENGINE_TYPE_DECODE, _) => Err(Some("video decode is not modelled")),
            _ => Err(Some("a video message is not modelled")),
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
