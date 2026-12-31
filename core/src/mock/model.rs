//! The rules the model of the card enforces: what each register write, mailbox
//! message and packet does. They come from linux v7.3 and real navi 48 firmware,
//! not from what the driver assumes:
//! - PSP rejects any bootloader component, TOC, or RL lacking AMD's `$PS1`
//!   signature at byte `+16`, and returns VRAM offsets (not MC addresses) for
//!   `FB_FW_RESERV[_EXT]_ADDR`.
//! - SMU starts cold with `MP1_FIRMWARE_FLAGS.INTERRUPTS_ENABLED = 0` and
//!   `C2PMSG_90 = 0`, requires polling `MP1_FIRMWARE_FLAGS` via `RSMU_INDEX/DATA`
//!   before accepting mailbox commands, answers a message while time passes
//!   and not as it is written, latches `C2PMSG_82` across messages, and
//!   rejects `EnableAllSmuFeatures` if `C2PMSG_82 > FEATURE_PWR_ALL`, and
//!   completes RLC autoload only after the smu has enabled its features.
//! - Mode1Reset enforces debug mailbox write order (`53`, `75`, `54=0`),
//!   requires `>= 1000 ms` with zero MMIO access, wipes PCI command/BARs/PCIe
//!   capability until restored (returning `0xffff_ffff` on MMIO reads until
//!   `PCI_COMMAND.MEM` and BAR0 are restored), and clears `C2PMSG_81`.
//! - MMHUB/GFXHUB initialize with real hardware defaults and non-zero
//!   `FB_OFFSET`, reject zero fault-default addresses, overwriting bare-metal
//!   `GCMC_VM_FB_LOCATION_*`, or touching GC registers before RLC autoload.
//! - MES enforces `RLC_CP_SCHEDULERS` bit 7 before enabling MES pipes, rejects
//!   `INV_TLBS` on pipe 0, rejects `compute_hqd_mask` bits above 3, verifies
//!   `gfx_hqd_mask[0] == 0xff`, and rejects aggregated doorbells below `0x400`.

use super::super::gc::v12_0::MEC_PLACES;
use super::super::gc::v12_0_cb_defs::{PIXEL_PIPE_STAT_CONTROL, PIXEL_PIPE_STAT_DUMP};
use super::super::gc::v12_0_regs as gc;
use super::super::gmc::gfxhub_v12_0_regs as gh;
use super::super::ih::v7_0_regs::{
    GFX_12_0_0__SRCID__CP_EOP_INTERRUPT, GFX_12_0_0__SRCID__UTCL2_FAULT, SOC21_IH_CLIENTID_GFX,
    SOC21_IH_CLIENTID_GRBM_CP,
};
use super::super::mes::v12_0::MES_VMIDS;
use super::super::mes::v12_api_defs::{
    API_FRAME_SIZE_IN_DWORDS, MES_ADD_QUEUE_GANG_GLOBAL_PRIORITY_LEVEL,
    MES_ADD_QUEUE_INPROCESS_GANG_PRIORITY, MES_ADD_QUEUE_WPTR_ADDR, MES_QUEUE_TYPE_COMPUTE,
    MES_QUEUE_TYPE_GFX, MES_QUEUE_TYPE_SCHQ, MES_REMOVE_QUEUE_QUEUE_TYPE,
    MES_RESET_DOORBELL_OFFSET, MES_RESET_QUEUE_TYPE, MES_SCH_API_ADD_QUEUE, MES_SCH_API_INV_TLBS,
    MES_SCH_API_QUERY_SCHEDULER_STATUS, MES_SCH_API_REMOVE_QUEUE, MES_SCH_API_RESET,
    MES_SCH_API_SET_HW_RSRC, MES_SCH_API_SET_HW_RSRC_1, MES_SET_HW_RSRC_FLAGS,
    MES_SET_HW_RSRC_OS_TDR_TIMEOUT_IN_SEC, MES_SET_HW_RSRC_OS_TDR_TIMEOUT_OVERRIDE,
};
use super::super::nbif::v6_3_1_regs as nbif;
use super::super::pm4_defs::{
    PACKET_TYPE3, PACKET3_ACQUIRE_MEM, PACKET3_DISPATCH_DIRECT, PACKET3_DMA_DATA,
    PACKET3_DMA_DATA_CP_SYNC, PACKET3_DMA_DATA_SRC_SEL_SHIFT, PACKET3_EVENT_WRITE,
    PACKET3_INDIRECT_BUFFER, PACKET3_NOP, PACKET3_RELEASE_MEM, PACKET3_SET_SH_REG,
    PACKET3_SET_SH_REG_START, PACKET3_WAIT_REG_MEM, PACKET3_WRITE_DATA,
};
use super::super::pm4_fields::{
    MEC_ACQUIRE_MEM_COHER_SIZE_HI, MEC_INDIRECT_BUFFER_IB_SIZE, MEC_INDIRECT_BUFFER_INHERIT_VMID,
    MEC_INDIRECT_BUFFER_VALID, PFP_ACQUIRE_MEM_PWS_ENA, PFP_ACQUIRE_MEM_PWS_ENA2,
    PFP_EVENT_WRITE_EVENT_INDEX, PFP_EVENT_WRITE_EVENT_INDEX_PIXEL_PIPE_STAT_CONTROL_OR_DUMP,
    PFP_EVENT_WRITE_EVENT_TYPE, PFP_EVENT_WRITE_INSTANCE_ENABLE, PFP_INDIRECT_BUFFER_IB_SIZE,
    PFP_INDIRECT_BUFFER_INHERIT_VMID, PFP_RELEASE_MEM_DATA_SEL,
    PFP_RELEASE_MEM_DATA_SEL_SEND_GPU_CLOCK_COUNTER, PFP_RELEASE_MEM_INT_SEL,
    PFP_RELEASE_MEM_INT_SEL_SEND_INTERRUPT_AFTER_WRITE_CONFIRM, PFP_RELEASE_MEM_PWS_ENABLE,
};
use super::super::psp::gfx_if_defs::{
    GFX_CMD_ID_AUTOLOAD_RLC, GFX_CMD_ID_FB_FW_RESERV_ADDR, GFX_CMD_ID_FB_FW_RESERV_EXT_ADDR,
    GFX_CMD_ID_LOAD_IP_FW, GFX_CMD_ID_LOAD_TOC, GFX_CTRL_CMD_ID_DESTROY_RINGS,
    GFX_FW_TYPE_REG_LIST, GFX_FW_TYPE_SMU, MBOX_READY_FLAG, MBOX_TOS_RESP_FLAG,
    PSP_BL__LOAD_SOSDRV,
};
use super::super::psp::v14_0_regs as psp_r;
use super::super::smu::v14_0_2::DALSMC_MSG_RETURN_HARD_MIN_STATUS;
use super::super::smu::v14_0_2_defs::{
    DEBUGSMC_MSG_MODE1RESET, FEATURE_DPM_FCLK_BIT, FEATURE_DPM_GFXCLK_BIT, FEATURE_DPM_SOCCLK_BIT,
    FEATURE_DPM_UCLK_BIT, FEATURE_PWR_ALL, PPCLK_FCLK, PPCLK_GFXCLK, PPCLK_SOCCLK, PPCLK_UCLK,
    PPSMC_MSG_ENABLEALLSMUFEATURES, PPSMC_MSG_GETDPMFREQBYINDEX,
    PPSMC_MSG_GETRUNNINGSMUFEATURESHIGH, PPSMC_MSG_GETRUNNINGSMUFEATURESLOW,
    PPSMC_MSG_GETSMUVERSION, PPSMC_MSG_POWERDOWNVCN, PPSMC_MSG_POWERUPVCN, PPSMC_MSG_RUNDCBTC,
    PPSMC_MSG_SETALLOWEDFEATURESMASKHIGH, PPSMC_MSG_SETALLOWEDFEATURESMASKLOW,
    PPSMC_MSG_SETDRIVERDRAMADDRHIGH, PPSMC_MSG_SETDRIVERDRAMADDRLOW, PPSMC_MSG_SETSOFTMAXBYFREQ,
    PPSMC_MSG_SETSOFTMINBYFREQ, PPSMC_MSG_TRANSFERTABLESMU2DRAM, PPSMC_RESULT_FAILED,
    PPSMC_RESULT_OK, SMU_METRICS_SIZE, TABLE_SMU_METRICS,
};
use super::super::vm_defs::{
    AMDGPU_PDE_PTE_GFX12, AMDGPU_PTE_EXECUTABLE, AMDGPU_PTE_IS_PTE, AMDGPU_PTE_READABLE,
    AMDGPU_PTE_SYSTEM, AMDGPU_PTE_VALID, AMDGPU_PTE_WRITEABLE,
};
use super::{
    BASE_DMU, BASE_GC, BASE_MP0, BASE_MP1, BASE_NBIF, BASE_SMUIO, DMU_LIT, MOCK_FB_OFFSET,
    MOCK_FW_RESERVE_BYTES, MOCK_FW_RESERVE_EXT_BYTES, MOCK_MC_BASE, MOCK_ROM_OFFSET,
    MOCK_VRAM_BYTES, MappedUserQueue, NAVI48_VBIOS, OracleState, Stopped, Target, What, smuio,
};

pub(crate) const S_BRANCH_TO_ITSELF: u32 = 0xbfa0_ffff;

const FIRST_USER_VMID: u32 = MES_VMIDS.trailing_zeros();

impl OracleState {
    /// Whether the card is still there for `call` to read. It may go at
    /// any read, and stays gone.
    pub(super) fn there(&mut self, call: &'static str) -> bool {
        self.gone = self.gone || self.choices.choose(What::There(call), 2) == 1;
        !self.gone
    }

    /// A register as the card holds it; one never written reads as zero.
    pub(super) fn reg(&self, at: u32) -> u32 {
        self.regs.get(&at).copied().unwrap_or(0)
    }

    pub(super) fn display_as(&mut self, read: &str) {
        let hex = |word: &str| u32::from_str_radix(word.trim_start_matches("0x"), 16);
        for line in DMU_LIT.lines().chain(read.lines()) {
            let mut words = line.split(' ');
            let (Some(base), Some(offset)) = (words.next(), words.next()) else {
                panic!("a display read's line is not four words: {line}");
            };
            let (Some(_name), Some(value)) = (words.next(), words.next()) else {
                panic!("a display read's line is not four words: {line}");
            };
            let (Ok(base), Ok(offset)) = (hex(base), hex(offset)) else {
                panic!("a display read's line has a number not in hex: {line}");
            };
            let at = BASE_DMU[base as usize] + offset;
            if value == "-" {
                self.regs.remove(&at);
                continue;
            }
            let Ok(value) = hex(value) else {
                panic!("a display read's line has a number not in hex: {line}");
            };
            self.regs.insert(at, value);
        }
        self.micro_found();
        self.scan_found();
    }

    /// The card reads vram: the gpu, or a firmware.
    pub(super) fn read_u8_vram(&self, off: u64) -> u8 {
        self.staging.read(off, 1);
        self.vram[off as usize]
    }

    pub(super) fn read_u32_vram(&self, off: u64) -> u32 {
        self.staging.read(off, 4);
        self.cpu_u32_vram(off)
    }

    /// The cpu reads vram, which sees its own writes wherever they are.
    pub(super) fn cpu_u32_vram(&self, off: u64) -> u32 {
        let i = off as usize;
        u32::from_le_bytes([
            self.vram[i],
            self.vram[i + 1],
            self.vram[i + 2],
            self.vram[i + 3],
        ])
    }

    pub(super) fn write_u32_vram(&mut self, off: u64, val: u32) {
        let i = off as usize;
        self.vram[i..i + 4].copy_from_slice(&val.to_le_bytes());
    }

    pub(super) fn write_u64_vram(&mut self, off: u64, val: u64) {
        let i = off as usize;
        self.vram[i..i + 8].copy_from_slice(&val.to_le_bytes());
    }

    pub(super) fn read_u64_vram(&self, off: u64) -> u64 {
        self.staging.read(off, 8);
        self.cpu_u64_vram(off)
    }

    pub(super) fn cpu_u64_vram(&self, off: u64) -> u64 {
        let i = off as usize;
        let mut w = [0; 8];
        w.copy_from_slice(&self.vram[i..i + 8]);
        u64::from_le_bytes(w)
    }

    pub(super) fn read_target_bytes(&self, target: Target, out: &mut [u8]) {
        match target {
            Target::Vram(off) => {
                self.staging.read(off, out.len() as u64);
                let i = off as usize;
                out.copy_from_slice(&self.vram[i..i + out.len()]);
            }
            Target::Bus(bus) => {
                if !self.read_dma_bytes(bus, out) {
                    if self.bad_bus_access.get().is_none() {
                        self.bad_bus_access.set(Some((bus, false)));
                    }
                    out.fill(0);
                }
            }
        }
    }

    pub(super) fn write_target_bytes(&mut self, target: Target, data: &[u8]) {
        match target {
            Target::Vram(off) => {
                let i = off as usize;
                self.vram[i..i + data.len()].copy_from_slice(data);
            }
            Target::Bus(bus) => {
                if !self.write_dma_bytes(bus, data) && self.bad_bus_access.get().is_none() {
                    self.bad_bus_access.set(Some((bus, true)));
                }
            }
        }
    }

    pub(super) fn read_u8_target(&self, target: Target) -> u8 {
        let mut b = [0u8; 1];
        self.read_target_bytes(target, &mut b);
        b[0]
    }

    pub(super) fn read_u32_target(&self, target: Target) -> u32 {
        let mut b = [0u8; 4];
        self.read_target_bytes(target, &mut b);
        u32::from_le_bytes(b)
    }

    pub(super) fn read_u64_target(&self, target: Target) -> u64 {
        let mut b = [0u8; 8];
        self.read_target_bytes(target, &mut b);
        u64::from_le_bytes(b)
    }

    pub(super) fn write_u8_target(&mut self, target: Target, val: u8) {
        self.write_target_bytes(target, &[val]);
    }

    pub(super) fn write_u32_target(&mut self, target: Target, val: u32) {
        self.write_target_bytes(target, &val.to_le_bytes());
    }

    pub(super) fn write_u64_target(&mut self, target: Target, val: u64) {
        self.write_target_bytes(target, &val.to_le_bytes());
    }

    fn check_ps1_sig(&self, vram_off: u64) -> bool {
        let i = vram_off as usize;
        self.staging.read(vram_off + 16, 4);
        i + 20 <= self.vram.len() && &self.vram[i + 16..i + 20] == b"$PS1"
    }

    pub(super) fn pci_mmio_decoded(&self) -> bool {
        let cmd = u16::from_le_bytes([self.pci_cfg[0x04], self.pci_cfg[0x05]]);
        let c = &self.pci_cfg;
        let bar0 = u32::from_le_bytes([c[0x10], c[0x11], c[0x12], c[0x13]]);
        (cmd & 0x0002) != 0 && bar0 != 0
    }

    pub(super) fn is_gc_reg(&self, addr: u32) -> bool {
        addr == reg_addr!(BASE_GC, gc::GRBM_STATUS)
            || addr == reg_addr!(BASE_GC, gc::GRBM_STATUS2)
            || addr == reg_addr!(BASE_GC, gc::GRBM_STATUS3)
            || addr == reg_addr!(BASE_GC, gc::GRBM_GFX_CNTL)
            || addr == reg_addr!(BASE_GC, gc::CP_GFX_ERROR)
            || addr == reg_addr!(BASE_GC, gc::CP_MES_CNTL)
            || addr == reg_addr!(BASE_GC, gc::CP_MES_INSTR_PNTR)
            || addr == reg_addr!(BASE_GC, gc::CP_MES_GP3_LO)
            || addr == reg_addr!(BASE_GC, gh::VM_L2_PROTECTION_FAULT_STATUS_LO32)
    }

    pub(super) fn rom_read(&mut self, at: u32) -> Option<u32> {
        if at != reg_addr!(BASE_SMUIO, smuio::ROM_DATA) {
            return None;
        }
        let from = (self.rom_at as usize).wrapping_sub((MOCK_ROM_OFFSET as usize) << 17);
        let word = (from.checked_add(4))
            .and_then(|end| NAVI48_VBIOS.get(from..end))
            .map_or(u32::MAX, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        self.rom_at = self.rom_at.wrapping_add(4);
        Some(word)
    }

    pub(super) fn handle_mmio_write(&mut self, addr: u32, val: u32) {
        if self.reset_sleep_remaining_ms > 0 {
            self.reset_mmio_violated = true;
            return;
        }
        self.mmio_after_lost_reset |= self.gone_at_reset;
        if self.gone || !self.pci_mmio_decoded() {
            return;
        }
        self.written = true;
        if !self.rlc_autoloaded && self.is_gc_reg(addr) {
            self.gc_touched_before_autoload = true;
        }
        if self.scan_write(addr, val) {
            return;
        }
        if self.vcn_write(addr, val) {
            return;
        }
        // Detect illegal bare-metal overwrite of GFXHUB FB location registers.
        if addr == reg_addr!(BASE_GC, gh::MC_VM_FB_LOCATION_BASE)
            || addr == reg_addr!(BASE_GC, gh::MC_VM_FB_LOCATION_TOP)
            || addr == reg_addr!(BASE_GC, gh::MC_VM_FB_OFFSET)
        {
            self.gfxhub_fb_overwritten = true;
        }
        self.regs.insert(addr, val);
        self.ih_mmio_write(addr, val);
        self.micro_write(addr, val);

        // The RLC acknowledges a safe-mode request by clearing CMD, which
        // amdgpu polls for (`gfx_v12_0_set_safe_mode`, gfx_v12_0.c:4043).
        if addr == reg_addr!(BASE_GC, gc::RLC_SAFE_MODE) {
            self.regs.insert(addr, val & !gc::RLC_SAFE_MODE_CMD.mask());
        }

        if addr == reg_addr!(BASE_GC, gc::CP_VMID_RESET) {
            self.vmid_reset(val);
        }
        if addr == reg_addr!(BASE_GC, gc::SPI_COMPUTE_QUEUE_RESET) {
            self.compute_reset();
        }

        if addr == reg_addr!(BASE_GC, gc::SH_MEM_BASES) {
            let grbm = *self
                .regs
                .get(&reg_addr!(BASE_GC, gc::GRBM_GFX_CNTL))
                .unwrap_or(&0);
            let vmid =
                ((grbm & gc::GRBM_GFX_CNTL_VMID.mask()) >> gc::GRBM_GFX_CNTL_VMID.shift()) as usize;
            if vmid < 16 {
                self.sh_mem_bases_by_vmid[vmid] = Some(val);
            }
        }
        // Check `RLC_CP_SCHEDULERS` bit 7 is already set when MES pipes are activated.
        if addr == reg_addr!(BASE_GC, gc::CP_MES_CNTL)
            && (val & gc::CP_MES_CNTL_MES_PIPE0_ACTIVE.mask()) != 0
        {
            let sched = *self
                .regs
                .get(&reg_addr!(BASE_GC, gc::RLC_CP_SCHEDULERS))
                .unwrap_or(&0);
            if (sched & 0x80) != 0 {
                self.rlc_sched_before_mes_enable = true;
            }
        }

        if self.aux_write(addr, val) || self.hpd_write(addr, val) {
            return;
        }

        if addr == reg_addr!(BASE_SMUIO, smuio::ROM_INDEX) {
            self.rom_at = val;
        }

        if addr == reg_addr!(BASE_NBIF, nbif::BIF_BX_PF0_HDP_MEM_COHERENCY_FLUSH_CNTL) {
            self.staging.flush();
            return;
        }

        // SMN indirect read via NBIF RSMU_INDEX -> RSMU_DATA (`nbif_v6_3_1.c:449-463`).
        if addr == reg_addr!(BASE_NBIF, nbif::BIF_BX_PF0_RSMU_INDEX) {
            let data_val = if val == (psp_r::MP1_PUBLIC | psp_r::SMNMP1_FIRMWARE_FLAGS) {
                if self.smu_fw_loaded {
                    if self.smu_fw_ready_polls > 0 {
                        self.smu_fw_ready_polls -= 1;
                    }
                    if self.smu_fw_ready_polls == 0 {
                        self.smu_interrupts_ready = true;
                    }
                }
                u32::from(self.smu_interrupts_ready)
            } else if val == reg_addr!(BASE_NBIF, nbif::REGS_ROM_OFFSET_CTRL) << 2 {
                MOCK_ROM_OFFSET
            } else {
                0
            };
            self.regs
                .insert(reg_addr!(BASE_NBIF, nbif::BIF_BX_PF0_RSMU_DATA), data_val);
            return;
        }

        // PSP bootloader command (`C2PMSG_35`).
        if addr == reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_35) && (val & MBOX_READY_FLAG) == 0 {
            self.handle_psp_bootloader(val);
            return;
        }
        // PSP KM ring create / destroy (`C2PMSG_64`).
        if addr == reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_64) && (val & MBOX_READY_FLAG) == 0 {
            self.handle_psp_ctrl(val);
            return;
        }
        // PSP KM ring wptr (`C2PMSG_67`).
        if addr == reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_67) {
            self.handle_psp_ring_submit();
            return;
        }
        // SMU debug mailbox write-order tracking (`53` param -> `75` msg -> `54` clear resp).
        if addr == reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_53) {
            self.smu_dbg_seq.clear();
            self.smu_dbg_seq.push(53);
            return;
        }
        if addr == reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_75) {
            self.smu_dbg_seq.push(75);
            return;
        }
        if addr == reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_54) && val == 0 {
            let msg = *self
                .regs
                .get(&reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_75))
                .unwrap_or(&0);
            if msg == DEBUGSMC_MSG_MODE1RESET && self.smu_dbg_seq == [53, 75] {
                self.handle_mode1_reset();
            }
            return;
        }
        if addr == reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_74) {
            let arg = reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_51);
            self.dal_messages.extend([val, self.reg(arg)]);
            if val == DALSMC_MSG_RETURN_HARD_MIN_STATUS {
                self.regs.insert(arg, u32::MAX);
            }
            self.regs
                .insert(reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_52), 1);
            return;
        }
        // SMU normal mailbox (`C2PMSG_66`).
        if addr == reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_66) {
            if self.smu_asked.replace(val).is_some() {
                self.smu_misused = Some("a message handed over while it had another");
            }
            return;
        }
        let gc_eng_dist = gh::VM_INVALIDATE_ENG1_REQ.offset() - gh::VM_INVALIDATE_ENG0_REQ.offset();
        if addr == reg_addr!(BASE_GC, gh::VM_INVALIDATE_ENG0_REQ) + gc_eng_dist * 17 {
            self.regs.insert(
                reg_addr!(BASE_GC, gh::VM_INVALIDATE_ENG0_ACK) + gc_eng_dist * 17,
                val & 0xffff,
            );
            return;
        }
        if addr == reg_addr!(BASE_GC, gc::CP_HQD_ACTIVE) && val == 1 {
            let pq_lo = *self
                .regs
                .get(&reg_addr!(BASE_GC, gc::CP_HQD_PQ_BASE))
                .unwrap_or(&0) as u64;
            let pq_hi = *self
                .regs
                .get(&reg_addr!(BASE_GC, gc::CP_HQD_PQ_BASE_HI))
                .unwrap_or(&0) as u64;
            let ring_mc = (pq_lo | (pq_hi << 32)) << 8;
            let db_ctl = *self
                .regs
                .get(&reg_addr!(BASE_GC, gc::CP_HQD_PQ_DOORBELL_CONTROL))
                .unwrap_or(&0);
            self.mes_pipe_ring[1] = ring_mc.saturating_sub(MOCK_MC_BASE);
            self.mes_pipe_db[1] = (db_ctl >> 2) & 0x03ff_ffff;
            self.mes_pipe_rptr[1] = 0;
            self.mes_pipe_wptr[1] = 0;
        }
    }

    fn handle_psp_bootloader(&mut self, bl_cmd: u32) {
        let c35 = reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_35);
        let c36 = reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_36);
        let mc_addr = (*self.regs.get(&c36).unwrap_or(&0) as u64) << 20;
        let vram_off = mc_addr.saturating_sub(MOCK_MC_BASE);

        let way = (self.choices).choose(What::Firmware("psp bootloader", bl_cmd), 3);
        if way == 2 {
            return;
        }
        if way == 1 || !self.check_ps1_sig(vram_off) {
            self.regs.insert(c35, MBOX_READY_FLAG | 0x0001);
            return;
        }
        self.psp_bl_cmds.push(bl_cmd);
        self.regs.insert(c35, MBOX_READY_FLAG);
        if bl_cmd == PSP_BL__LOAD_SOSDRV {
            self.regs
                .insert(reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_81), 0x003a_1214);
            self.regs.insert(
                reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_64),
                MBOX_READY_FLAG,
            );
        }
    }

    fn handle_psp_ctrl(&mut self, val: u32) {
        let c64 = reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_64);
        match self.choices.choose(What::Firmware("psp ring", val), 3) {
            0 => {}
            1 => {
                self.regs.insert(c64, MBOX_TOS_RESP_FLAG | 0x0001);
                return;
            }
            _ => return,
        }
        if val == GFX_CTRL_CMD_ID_DESTROY_RINGS {
            self.regs
                .insert(reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_71), 0);
            self.regs.insert(c64, MBOX_TOS_RESP_FLAG);
            return;
        }
        let lo = *self
            .regs
            .get(&reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_69))
            .unwrap_or(&0) as u64;
        let hi = *self
            .regs
            .get(&reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_70))
            .unwrap_or(&0) as u64;
        self.psp_ring_vram = (lo | (hi << 32)).saturating_sub(MOCK_MC_BASE);
        self.regs.insert(c64, MBOX_TOS_RESP_FLAG);
    }

    fn handle_psp_ring_submit(&mut self) {
        assert!(
            self.psp_fence.is_none(),
            "PSP command buffer reused before fence"
        );
        let wptr_dw = *self
            .regs
            .get(&reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_67))
            .unwrap_or(&0);
        let prev_dw = if wptr_dw == 0 {
            1024 - 16
        } else {
            wptr_dw - 16
        };
        let frame_off = self.psp_ring_vram + (prev_dw as u64) * 4;

        let cmd_mc = self.read_u32_vram(frame_off) as u64
            | ((self.read_u32_vram(frame_off + 4) as u64) << 32);
        let cmd_buf_size = self.read_u32_vram(frame_off + 8);
        let fence_mc = self.read_u32_vram(frame_off + 12) as u64
            | ((self.read_u32_vram(frame_off + 16) as u64) << 32);
        let fence_val = self.read_u32_vram(frame_off + 20);

        let cmd_off = cmd_mc.saturating_sub(MOCK_MC_BASE);
        let fence_off = fence_mc.saturating_sub(MOCK_MC_BASE);
        let hdr_size = self.read_u32_vram(cmd_off);
        let hdr_ver = self.read_u32_vram(cmd_off + 4);
        let cmd_id = self.read_u32_vram(cmd_off + 8);

        let way = self.choices.choose(What::Firmware("psp", cmd_id), 3);
        if way == 2 {
            return;
        }
        // Enforce amdgpu's zeroed cmd_buf_size / buf_size / buf_version convention.
        let mut status = if way == 1 || cmd_buf_size != 0 || hdr_size != 0 || hdr_ver != 0 {
            0x0000_0bad
        } else {
            0
        };

        if status == 0 {
            match cmd_id {
                GFX_CMD_ID_FB_FW_RESERV_ADDR => {
                    // Real hardware returns VRAM offset directly, NOT MC address!
                    let vram_off = (MOCK_VRAM_BYTES as u64) - MOCK_FW_RESERVE_BYTES;
                    self.write_u32_vram(cmd_off + 928, (vram_off >> 32) as u32);
                    self.write_u32_vram(cmd_off + 932, vram_off as u32);
                    self.write_u32_vram(cmd_off + 936, MOCK_FW_RESERVE_BYTES as u32);
                }
                GFX_CMD_ID_FB_FW_RESERV_EXT_ADDR => {
                    let vram_off = (MOCK_VRAM_BYTES as u64)
                        - MOCK_FW_RESERVE_BYTES
                        - MOCK_FW_RESERVE_EXT_BYTES;
                    self.write_u32_vram(cmd_off + 928, (vram_off >> 32) as u32);
                    self.write_u32_vram(cmd_off + 932, vram_off as u32);
                    self.write_u32_vram(cmd_off + 936, MOCK_FW_RESERVE_EXT_BYTES as u32);
                }
                GFX_CMD_ID_LOAD_TOC => {
                    let toc_mc = self.read_u32_vram(cmd_off + 28) as u64
                        | ((self.read_u32_vram(cmd_off + 32) as u64) << 32);
                    if !self.check_ps1_sig(toc_mc.saturating_sub(MOCK_MC_BASE)) {
                        status = 0x0000_dead;
                    } else {
                        self.write_u32_vram(cmd_off + 880, 0);
                    }
                }
                GFX_CMD_ID_LOAD_IP_FW => {
                    let fw_mc = self.read_u32_vram(cmd_off + 28) as u64
                        | ((self.read_u32_vram(cmd_off + 32) as u64) << 32);
                    let fw_type = self.read_u32_vram(cmd_off + 40);
                    if fw_type == GFX_FW_TYPE_REG_LIST
                        && !self.check_ps1_sig(fw_mc.saturating_sub(MOCK_MC_BASE))
                    {
                        status = 0x0000_dead;
                    } else {
                        self.psp_loaded_fw.push(fw_type);
                        let len = self.read_u32_vram(cmd_off + 36);
                        let at = fw_mc.saturating_sub(MOCK_MC_BASE);
                        if !self.vcn_load(fw_type, at, len) || !self.micro_load(fw_type, at, len) {
                            status = 0x0000_dead;
                        }
                        if fw_type == GFX_FW_TYPE_SMU {
                            // Cold SMU load requires polling MP1_FIRMWARE_FLAGS via RSMU
                            // before INTERRUPTS_ENABLED asserts; C2PMSG_90 stays 0.
                            self.smu_fw_loaded = true;
                            self.smu_interrupts_ready = false;
                            self.smu_fw_ready_polls = 2;
                            self.regs
                                .insert(reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_90), 0);
                        }
                    }
                }
                GFX_CMD_ID_AUTOLOAD_RLC => {
                    self.rlc_autoload_triggered = true;
                    self.finish_autoload();
                }
                _ => {}
            }
        }

        self.write_u32_vram(cmd_off + 864, status);
        if self.psp_delay_us == 0 {
            self.write_u32_vram(fence_off, fence_val);
        } else {
            self.psp_fence = Some(super::PspFence {
                at: self.now_us + self.psp_delay_us,
                offset: fence_off,
                value: fence_val,
            });
        }
    }

    /// RLC autoload completes only once it was started and the smu has
    /// enabled its features. amdgpu and tinygrad both run smu init between
    /// the psp's `AUTOLOAD_RLC` and gfx's wait (`amdgpu_device_fw_loading`
    /// then phase-2 smu before gfx; `amdev.py` psp, smu, then gfx), and on
    /// the card `RLC_RLCS_BOOTLOAD_STATUS` stayed 0 for 2 s without it.
    fn finish_autoload(&mut self) {
        if self.rlc_autoload_triggered && self.smu_dpm_mask != 0 {
            self.rlc_autoloaded = true;
            self.regs
                .insert(reg_addr!(BASE_GC, gc::RLC_RLCS_BOOTLOAD_STATUS), 1 << 31);
        }
    }

    fn handle_mode1_reset(&mut self) {
        self.smu_mode1_resets += 1;
        self.psp_fence = None;
        self.reset_sleep_remaining_ms = 1000;
        self.smu_fw_loaded = false;
        self.smu_interrupts_ready = false;
        self.smu_fw_ready_polls = 0;
        self.smu_asked = None;
        self.rlc_autoload_triggered = false;
        self.rlc_autoloaded = false;
        self.smu_dpm_mask = 0;
        self.smu_metrics.fill(0);
        self.vcn_reset();
        self.micro_reset();
        // Wipe PCI command, BARs, and PCIe DEVCTL/LNKCTL/DEVCTL2 so omitting
        // config-space restore immediately breaks MMIO decode and invariants.
        self.pci_cfg[0x04..0x06].fill(0);
        self.pci_cfg[0x10..0x28].fill(0);
        self.pci_cfg[0x48..0x4a].fill(0);
        self.pci_cfg[0x50..0x52].fill(0);
        self.pci_cfg[0x68..0x6a].fill(0);
        self.bar0_restored_after_mode1 = false;
        let way = self.choices.choose(What::Reset, 3);
        (self.gone, self.gone_at_reset) = (way == 2, way == 2);
        if self.shrink_rebar_on_mode1 || self.rebar_drift_writable_on_mode1 {
            // Shrink BAR0 from 128 MiB (code 7) to 16 MiB (code 4).
            let shrunk = (1u32 << 5) | (4u32 << 8);
            self.pci_cfg[0x108..0x10c].copy_from_slice(&shrunk.to_le_bytes());
        }
        if self.rebar_drift_writable_on_mode1 {
            // Leave PCI_COMMAND.MEMORY set on a non-VFIO host to prove the core
            // explicitly clears memory decode before writing ReBAR control.
            self.pci_cfg[0x04..0x06].copy_from_slice(&0x0002u16.to_le_bytes());
        }
        if way != 1 {
            self.regs
                .insert(reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_81), 0);
        }
        if way == 0 {
            self.written = false;
            self.tlb.reset();
            self.user_queues.clear();
            self.cp_halted = false;
            self.mes_pipe_ring = [0; 2];
            self.mes_hung = false;
            self.mes_waits_since = None;
        }
        self.regs.insert(
            reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_35),
            MBOX_READY_FLAG,
        );
        self.regs.insert(
            reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_64),
            MBOX_READY_FLAG,
        );
        self.regs
            .insert(reg_addr!(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_71), 0);
        self.regs
            .insert(reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_90), 0);
    }

    /// An answer read while the smu still works on a message is the last
    /// message's, which the driver clears before it hands over the next.
    pub(super) fn smu_read(&mut self, addr: u32) {
        let answer = reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_90);
        if addr == answer && self.smu_asked.is_some() && self.reg(answer) != 0 {
            self.smu_misused = Some("an answer read before the smu gave it");
        }
    }

    fn handle_smu_msg(&mut self, msg: u32) {
        let r_arg = reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_82);
        let r_resp = reg_addr!(BASE_MP1, psp_r::MP1_SMN_C2PMSG_90);
        if !self.smu_fw_loaded || !self.smu_interrupts_ready {
            self.regs.insert(r_resp, PPSMC_RESULT_FAILED);
            return;
        }
        match self.choices.choose(What::Firmware("smu", msg), 3) {
            0 => {}
            1 => {
                self.regs.insert(r_resp, PPSMC_RESULT_FAILED);
                return;
            }
            _ => return,
        }
        let arg = *self.regs.get(&r_arg).unwrap_or(&0);
        match msg {
            PPSMC_MSG_GETSMUVERSION => {
                self.regs.insert(r_arg, self.smu_version);
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            PPSMC_MSG_SETDRIVERDRAMADDRHIGH => {
                self.smu_dram_mc = (self.smu_dram_mc & 0xffff_ffff) | ((arg as u64) << 32);
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            PPSMC_MSG_SETDRIVERDRAMADDRLOW => {
                self.smu_dram_mc = (self.smu_dram_mc & !0xffff_ffff) | arg as u64;
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            // The smu copies a table to the dram address last named by
            // SetDriverDramAddr (`smu_cmn_update_table_read_arg`).
            PPSMC_MSG_TRANSFERTABLESMU2DRAM if arg & 0xffff == TABLE_SMU_METRICS => {
                let at = self.smu_dram_mc.wrapping_sub(MOCK_MC_BASE);
                self.vram[at as usize..at as usize + SMU_METRICS_SIZE]
                    .copy_from_slice(&self.smu_metrics);
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            PPSMC_MSG_SETALLOWEDFEATURESMASKLOW
            | PPSMC_MSG_SETALLOWEDFEATURESMASKHIGH
            | PPSMC_MSG_RUNDCBTC
            | PPSMC_MSG_SETSOFTMINBYFREQ
            | PPSMC_MSG_SETSOFTMAXBYFREQ => {
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            PPSMC_MSG_ENABLEALLSMUFEATURES => {
                // Reject a power-domain arg > FEATURE_PWR_ALL
                // (`smu14_driver_if_v14_0.h`, `smu_v14_0_2_ppt.c:2136`; catches stale C2PMSG_82).
                if arg > FEATURE_PWR_ALL {
                    self.regs.insert(r_resp, PPSMC_RESULT_FAILED);
                } else {
                    self.smu_dpm_mask = (1u64 << FEATURE_DPM_GFXCLK_BIT)
                        | (1u64 << FEATURE_DPM_UCLK_BIT)
                        | (1u64 << FEATURE_DPM_FCLK_BIT)
                        | (1u64 << FEATURE_DPM_SOCCLK_BIT);
                    self.regs.insert(r_resp, PPSMC_RESULT_OK);
                    self.finish_autoload();
                }
            }
            // The argument names the instance in its high half
            // (`smu_v14_0_set_vcn_enable`), and navi 48 has one. amdgpu sends
            // the low half zero, so what another does there is not known.
            PPSMC_MSG_POWERUPVCN | PPSMC_MSG_POWERDOWNVCN if arg != 0 => {
                self.regs.insert(r_resp, PPSMC_RESULT_FAILED);
            }
            PPSMC_MSG_POWERUPVCN | PPSMC_MSG_POWERDOWNVCN => {
                self.vcn_power(msg == PPSMC_MSG_POWERUPVCN);
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            PPSMC_MSG_GETRUNNINGSMUFEATURESLOW => {
                self.regs.insert(r_arg, self.smu_dpm_mask as u32);
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            PPSMC_MSG_GETRUNNINGSMUFEATURESHIGH => {
                self.regs.insert(r_arg, (self.smu_dpm_mask >> 32) as u32);
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            PPSMC_MSG_GETDPMFREQBYINDEX => {
                let clk_id = (arg >> 16) & 0xff;
                let idx = arg & 0xff;
                let (min_mhz, max_mhz) = match clk_id {
                    PPCLK_GFXCLK => (500u32, 2970u32),
                    PPCLK_UCLK => (97, 1259),
                    PPCLK_FCLK => (400, 2100),
                    PPCLK_SOCCLK => (400, 1200),
                    _ => (0, 0),
                };
                let out = match idx {
                    0xff => 2,
                    0 => min_mhz,
                    _ => max_mhz,
                };
                self.regs.insert(r_arg, out);
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            _ => {
                self.regs.insert(r_resp, PPSMC_RESULT_FAILED);
            }
        }
    }

    /// A doorbell only tells the card where a ring's writes end; the work
    /// waits for the card to run.
    pub(super) fn handle_doorbell(&mut self, dword_index: u32, val: u64) {
        if self.gone {
            return;
        }
        self.written = true;
        if self.ih_doorbell(dword_index, val) {
            return;
        }
        if self.vcn_doorbell(dword_index, val) {
            return;
        }
        for pipe in 0..2usize {
            if self.mes_pipe_db[pipe] == dword_index && self.mes_pipe_ring[pipe] != 0 {
                self.mes_pipe_wptr[pipe] = val;
                return;
            }
        }
        if let Some(q) =
            (self.user_queues.iter_mut()).find(|q| q.active && q.doorbell_dword == dword_index)
        {
            if q.rptr_dw == q.wptr_dw {
                q.moved_us = self.now_us;
            }
            q.wptr_dw = val;
            if self.queues_eager && !self.queues_held {
                self.run_queues();
            }
        }
    }

    /// The cpu waits `us` microseconds, and the card runs meanwhile: the
    /// firmware always, the queues unless they are held, and timing
    /// generator 0 if it is lit.
    pub(super) fn wait(&mut self, us: u64) {
        self.now_us = self.now_us.saturating_add(us);
        if let Some(fence) = self.psp_fence
            && self.now_us >= fence.at
        {
            self.write_u32_vram(fence.offset, fence.value);
            self.psp_fence = None;
        }
        self.scan(us);
        if self.aux_replying {
            self.aux_tick();
        }
        if self.hpd_filtering {
            self.hpd_tick();
        }
        self.run_firmware();
        if !self.queues_held {
            self.run_queues();
        }
    }

    /// The scheduler firmware answers what it has been handed, in order on
    /// each pipe.
    pub(super) fn run_firmware(&mut self) {
        if self.gone {
            return;
        }
        for pipe in 0..2usize {
            if self.mes_pipe_ring[pipe] != 0 {
                self.process_mes_ring(pipe, self.mes_pipe_wptr[pipe]);
            }
        }
        if let Some(msg) = self.smu_asked.take() {
            self.handle_smu_msg(msg);
        }
        self.vcn_run();
        self.micro_run();
    }

    pub(super) fn run_queues(&mut self) {
        if self.gone {
            return;
        }
        for idx in 0..self.user_queues.len() {
            let q = self.user_queues[idx];
            let graphics = q.qtype == MES_QUEUE_TYPE_GFX;
            let behind = self.waits_behind(idx);
            let halted = self.cp_halted && graphics;
            if q.active && !q.faulted && !q.reset && !halted && !behind {
                self.process_user_gfx_queue(idx);
            }
        }
    }

    fn process_mes_ring(&mut self, pipe: usize, target_wptr: u64) {
        let ring_off = self.mes_pipe_ring[pipe];
        let ring_dw = 1024u64;
        while self.mes_pipe_rptr[pipe] < target_wptr && !self.mes_hung {
            let slot_off = ring_off + (self.mes_pipe_rptr[pipe] % ring_dw) * 4;
            let hdr = self.read_u32_vram(slot_off);
            let opcode = (hdr >> 4) & 0xff;
            let gave_up = match self.waits_for_a_queue(opcode, slot_off) {
                Some(false) => return,
                gave_up => gave_up.is_some(),
            };
            // A command can go wrong four ways: refused or never answered,
            // and either way carried out or not. A firmware that does not
            // answer has hung, and reads nothing more. The status query
            // that follows each command is how it answers, not a command.
            let wrong = match opcode {
                MES_SCH_API_QUERY_SCHEDULER_STATUS => None,
                _ => (self.choices.choose(What::Scheduler(opcode), 5)).checked_sub(1),
            };
            let refused = gave_up || wrong.is_some();
            let carried_out = !gave_up && wrong.is_none_or(|way| way % 2 == 1);
            self.mes_hung = wrong.is_some_and(|way| way >= 2);
            if !carried_out {
                if !self.mes_hung {
                    self.answer_mes(slot_off, opcode, false);
                    self.mes_pipe_rptr[pipe] += API_FRAME_SIZE_IN_DWORDS as u64;
                }
                continue;
            }
            self.mes_opcodes.push((pipe, opcode));

            let mut ok = true;

            match opcode {
                MES_SCH_API_SET_HW_RSRC => {
                    let rlc_sched = *self
                        .regs
                        .get(&reg_addr!(BASE_GC, gc::RLC_CP_SCHEDULERS))
                        .unwrap_or(&0);
                    if (rlc_sched & 0x80) == 0 {
                        ok = false;
                    }
                    if pipe == 0 {
                        let flags = self.read_u32_vram(slot_off + MES_SET_HW_RSRC_FLAGS as u64);
                        let given = MES_SET_HW_RSRC_OS_TDR_TIMEOUT_OVERRIDE.get(flags) != 0;
                        let secs = slot_off + MES_SET_HW_RSRC_OS_TDR_TIMEOUT_IN_SEC as u64;
                        let secs = if given { self.read_u32_vram(secs) } else { 2 };
                        self.mes_gives_up_us = u64::from(secs) * 1_000_000;
                        let m0 = self.read_u32_vram(slot_off + 20);
                        let m1 = self.read_u32_vram(slot_off + 24);
                        self.mes_compute_hqd_mask = [m0, m1];
                        self.mes_gfx_hqd_mask = self.read_u32_vram(slot_off + 52);
                        for i in 0..5usize {
                            self.mes_agg_dbs[i] =
                                self.read_u32_vram(slot_off + 68 + (i as u64) * 4);
                        }
                        if (m0 & !0x0f) != 0 || (m1 & !0x0f) != 0 {
                            ok = false;
                        }
                        if self.mes_agg_dbs.iter().any(|&d| d < 0x400) {
                            ok = false;
                        }
                    }
                }
                MES_SCH_API_INV_TLBS => {
                    // INV_TLBS MUST arrive on pipe 1 (KIQ), never pipe 0 (`mes_v12_0.c:1204`).
                    if pipe != 1 {
                        ok = false;
                    } else {
                        // `MESAPI__INV_TLBS`: by pasid, which follows the status.
                        let pasid = self.read_u32_vram(slot_off + 24) >> 16;
                        self.tlb_invalidated(pasid as u16);
                    }
                }
                MES_SCH_API_ADD_QUEUE => {
                    let qtype = self.read_u32_vram(slot_off + 112);
                    let db = self.read_u32_vram(slot_off + 72);
                    let mqd_mc = self.read_u64_vram(slot_off + 80);
                    let mqd_off = mqd_mc.saturating_sub(MOCK_MC_BASE);
                    if pipe == 1 && qtype == MES_QUEUE_TYPE_SCHQ {
                        let pq_lo = self.read_u32_vram(mqd_off + 136 * 4) as u64;
                        let pq_hi = self.read_u32_vram(mqd_off + 137 * 4) as u64;
                        self.mes_pipe_ring[0] =
                            ((pq_lo | (pq_hi << 32)) << 8).saturating_sub(MOCK_MC_BASE);
                        self.mes_pipe_db[0] = db;
                        self.mes_pipe_rptr[0] = 0;
                        self.mes_pipe_wptr[0] = 0;
                    } else if pipe == 0
                        && (qtype == MES_QUEUE_TYPE_GFX || qtype == MES_QUEUE_TYPE_COMPUTE)
                    {
                        ok &= self.add_user_queue(slot_off, qtype, db, mqd_mc);
                    }
                }
                // `MESAPI__RESET` of one queue, by its doorbell: it runs
                // nothing more, and is still there to be removed.
                MES_SCH_API_RESET => {
                    let only = self.read_u32_vram(slot_off + 4) & 1 != 0;
                    let db = self.read_u32_vram(slot_off + 16);
                    let qtype = self.read_u32_vram(slot_off + MES_RESET_QUEUE_TYPE as u64);
                    match self.queue_named(db, qtype).filter(|_| only) {
                        Some(idx) if self.waits_for_place(idx) => ok = false,
                        Some(idx) => {
                            if self.choices.choose(What::Killed, 2) == 1 {
                                self.process_user_gfx_queue(idx);
                            }
                            self.user_queues[idx].reset = true;
                        }
                        None => ok = false,
                    }
                }
                MES_SCH_API_REMOVE_QUEUE => {
                    let db = self.read_u32_vram(slot_off + 4);
                    let qtype = self.read_u32_vram(slot_off + MES_REMOVE_QUEUE_QUEUE_TYPE as u64);
                    match self.queue_named(db, qtype) {
                        Some(idx) => {
                            self.user_queues[idx].active = false;
                            let q = self.user_queues[idx];
                            self.kind_moved(qtype);
                            if let Some(ring) = q.ring_vram {
                                self.torn_passed(ring, q.ring_dwords, 0, q.ring_dwords);
                            }
                            if let Some(root) = q.root_pd_vram.checked_sub(MOCK_FB_OFFSET) {
                                self.tlb_queue_removed(root);
                            }
                        }
                        None => ok = false,
                    }
                }
                _ => {}
            }

            if self.mes_hung {
                return;
            }
            self.answer_mes(slot_off, opcode, ok && !refused);
            self.mes_pipe_rptr[pipe] += API_FRAME_SIZE_IN_DWORDS as u64;
        }
    }

    fn queue_named(&self, doorbell_dword: u32, qtype: u32) -> Option<usize> {
        (self.user_queues.iter())
            .position(|q| q.active && q.doorbell_dword == doorbell_dword && q.qtype == qtype)
    }

    /// The card has only so many places for each kind of queue, which those
    /// added first hold.
    fn waits_for_place(&self, idx: usize) -> bool {
        let qtype = self.user_queues[idx].qtype;
        let places: u32 = match qtype {
            MES_QUEUE_TYPE_GFX => self.mes_gfx_hqd_mask.count_ones(),
            _ => self.mes_compute_hqd_mask.map(u32::count_ones).iter().sum(),
        };
        let before = self.user_queues[..idx].iter();
        before.filter(|q| q.active && q.qtype == qtype).count() >= places as usize
    }

    fn placed(&self, qtype: u32) -> impl Iterator<Item = usize> {
        (0..self.user_queues.len()).filter(move |&idx| {
            let q = &self.user_queues[idx];
            q.active && q.qtype == qtype && !self.waits_for_place(idx)
        })
    }

    fn keeps_place(&self, qtype: u32) -> Option<usize> {
        self.placed(qtype).find(|&idx| {
            let q = &self.user_queues[idx];
            // The scheduler cuts a compute queue's wait short.
            let waits = q.waits && qtype == MES_QUEUE_TYPE_GFX;
            let held = self.queues_held && q.rptr_dw != q.wptr_dw;
            !q.reset && (q.faulted || q.endless || waits || held)
        })
    }

    fn wants_place(&self, qtype: u32) -> bool {
        (0..self.user_queues.len()).any(|idx| {
            let q = &self.user_queues[idx];
            let works = q.active && q.rptr_dw != q.wptr_dw;
            works && q.qtype == qtype && self.waits_for_place(idx)
        })
    }

    fn waits_behind(&self, idx: usize) -> bool {
        let qtype = self.user_queues[idx].qtype;
        let other = self.keeps_place(qtype).is_some_and(|at| at != idx);
        other && (qtype == MES_QUEUE_TYPE_GFX || self.waits_for_place(idx))
    }

    /// A queue taken off or reset has every other let go of its place first.
    /// None if that is no wait, else whether the scheduler has given up.
    fn waits_for_a_queue(&mut self, opcode: u32, slot_off: u64) -> Option<bool> {
        let word = |at: usize| self.read_u32_vram(slot_off + at as u64);
        let (asks, resets) = match opcode {
            MES_SCH_API_REMOVE_QUEUE => (true, None),
            MES_SCH_API_RESET => {
                let (db, qtype) = (word(MES_RESET_DOORBELL_OFFSET), word(MES_RESET_QUEUE_TYPE));
                (true, self.queue_named(db, qtype))
            }
            _ => (false, None),
        };
        let stuck = [MES_QUEUE_TYPE_GFX, MES_QUEUE_TYPE_COMPUTE]
            .into_iter()
            .any(|qtype| {
                let kept = self.keeps_place(qtype).filter(|&idx| Some(idx) != resets);
                kept.is_some() && (asks || self.wants_place(qtype))
            });
        if !stuck {
            self.mes_waits_since = None;
            return None;
        }
        let since = *self.mes_waits_since.get_or_insert(self.now_us);
        let gave_up = self.now_us >= since + self.mes_gives_up_us;
        if gave_up {
            self.mes_waits_since = None;
        }
        Some(gave_up)
    }

    fn selected_place(&self) -> (u32, usize) {
        let selected = self.reg(reg_addr!(BASE_GC, gc::GRBM_GFX_CNTL));
        let queue = gc::GRBM_GFX_CNTL_QUEUEID.get(selected);
        let pipe = gc::GRBM_GFX_CNTL_PIPEID.get(selected);
        match gc::GRBM_GFX_CNTL_MEID.get(selected) {
            0 => (MES_QUEUE_TYPE_GFX, queue as usize),
            _ => (MES_QUEUE_TYPE_COMPUTE, (pipe * MEC_PLACES + queue) as usize),
        }
    }

    pub(super) fn hqd_read(&self, addr: u32) -> Option<u32> {
        const GFX: u32 = MES_QUEUE_TYPE_GFX;
        const COMPUTE: u32 = MES_QUEUE_TYPE_COMPUTE;
        if addr == reg_addr!(BASE_GC, gc::CP_GFX_HPD_STATUS0) {
            let Some(idx) = self.keeps_place(GFX) else {
                return Some(0);
            };
            let mapped = self.placed(GFX).position(|at| at == idx).unwrap_or(0);
            let state = gc::CP_GFX_HPD_STATUS0_QUEUE_STATE.set(0, 0xc);
            return Some(gc::CP_GFX_HPD_STATUS0_MAPPED_QUEUE.set(state, mapped as u32));
        }
        let (at, of) = [
            (GFX, reg_addr!(BASE_GC, gc::CP_RB_DOORBELL_CONTROL)),
            (GFX, reg_addr!(BASE_GC, gc::CP_GFX_HQD_VMID)),
            (GFX, reg_addr!(BASE_GC, gc::CP_GFX_HQD_CSMD_RPTR)),
            (COMPUTE, reg_addr!(BASE_GC, gc::CP_HQD_PQ_DOORBELL_CONTROL)),
            (COMPUTE, reg_addr!(BASE_GC, gc::CP_HQD_PQ_RPTR)),
            (COMPUTE, reg_addr!(BASE_GC, gc::CP_HQD_ACTIVE)),
            (COMPUTE, reg_addr!(BASE_GC, gc::CP_HQD_DEQUEUE_REQUEST)),
        ]
        .into_iter()
        .enumerate()
        .find_map(|(at, (of, reg))| (reg == addr).then_some((at, of)))?;
        let (kind, place) = self.selected_place();
        let Some(idx) = self.placed(kind).nth(place).filter(|_| kind == of) else {
            return Some(0);
        };
        let q = &self.user_queues[idx];
        let asked = self.mes_waits_since.is_some() || self.wants_place(kind);
        Some(match at {
            0 => gc::CP_RB_DOORBELL_CONTROL_DOORBELL_OFFSET.set(0, q.doorbell_dword),
            1 => FIRST_USER_VMID + place as u32,
            2 | 4 => (q.rptr_dw % q.ring_dwords) as u32,
            3 => gc::CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_OFFSET.set(0, q.doorbell_dword),
            5 => (!q.reset).into(),
            _ => (asked && self.keeps_place(kind) == Some(idx)).into(),
        })
    }

    fn vmid_reset(&mut self, val: u32) {
        let kept = self.keeps_place(MES_QUEUE_TYPE_GFX);
        let Some(idx) = kept.filter(|_| !self.cp_halted) else {
            return;
        };
        let place = self.placed(MES_QUEUE_TYPE_GFX).position(|at| at == idx);
        let place = place.unwrap_or(0) as u32;
        let named = gc::CP_VMID_RESET_PIPE0_QUEUES.get(val) == 1 << place
            && gc::CP_VMID_RESET_RESET_REQUEST.get(val) == 1 << (FIRST_USER_VMID + place);
        if named {
            self.kill(idx);
        }
    }

    fn compute_reset(&mut self) {
        let asked = self.reg(reg_addr!(BASE_GC, gc::CP_HQD_DEQUEUE_REQUEST));
        let (kind, place) = self.selected_place();
        let idx = self.placed(kind).nth(place);
        if let Some(idx) = idx.filter(|_| kind == MES_QUEUE_TYPE_COMPUTE && asked == 2) {
            self.kill(idx);
        }
    }

    fn kill(&mut self, idx: usize) {
        if self.choices.choose(What::Killed, 2) == 1 {
            self.killing = true;
            self.process_user_gfx_queue(idx);
            self.killing = false;
        }
        self.user_queues[idx].reset = true;
        self.kind_moved(self.user_queues[idx].qtype);
    }

    fn kind_moved(&mut self, qtype: u32) {
        self.kinds_moved_us[usize::from(qtype == MES_QUEUE_TYPE_COMPUTE)] = self.now_us;
    }

    fn add_user_queue(&mut self, slot_off: u64, qtype: u32, db: u32, mqd_mc: u64) -> bool {
        let Some(mqd_off) = mqd_mc.checked_sub(MOCK_MC_BASE) else {
            return false;
        };
        if mqd_off + 4096 > MOCK_VRAM_BYTES as u64 {
            return false;
        }
        struct ParsedMqd {
            ring_va: u64,
            rptr_va: u64,
            wptr_va: u64,
            eop_va: u64,
            csa_va: u64,
            shadow_va: u64,
            valid: bool,
        }
        let db_qw = db >> 1;
        let parsed = if qtype == MES_QUEUE_TYPE_GFX {
            let in_range = (nbif::AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_START
                ..=nbif::AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_END)
                .contains(&db_qw);
            let mqd_lo = self.read_u32_vram(mqd_off + gc::GMQD_CP_MQD_BASE_ADDR) as u64;
            let mqd_hi = self.read_u32_vram(mqd_off + gc::GMQD_CP_MQD_BASE_ADDR_HI) as u64;
            let mqd_cntl = self.read_u32_vram(mqd_off + gc::GMQD_CP_GFX_MQD_CONTROL);
            let mqd_self_ok = (mqd_lo | (mqd_hi << 32)) == (mqd_mc & !3)
                && gc::CP_GFX_MQD_CONTROL_VMID.get(mqd_cntl) == 0;
            let ring_lo = self.read_u32_vram(mqd_off + gc::GMQD_CP_GFX_HQD_BASE) as u64;
            let ring_hi = self.read_u32_vram(mqd_off + gc::GMQD_CP_GFX_HQD_BASE_HI) as u64;
            let rptr_lo = self.read_u32_vram(mqd_off + gc::GMQD_CP_GFX_HQD_RPTR_ADDR) as u64;
            let rptr_hi = self.read_u32_vram(mqd_off + gc::GMQD_CP_GFX_HQD_RPTR_ADDR_HI) as u64;
            let wptr_lo = self.read_u32_vram(mqd_off + gc::GMQD_CP_RB_WPTR_POLL_ADDR_LO) as u64;
            let wptr_hi = self.read_u32_vram(mqd_off + gc::GMQD_CP_RB_WPTR_POLL_ADDR_HI) as u64;
            let csa_lo = self.read_u32_vram(mqd_off + gc::GMQD_FW_WORK_AREA_BASE_LO) as u64;
            let csa_hi = self.read_u32_vram(mqd_off + gc::GMQD_FW_WORK_AREA_BASE_HI) as u64;
            let shadow_lo = self.read_u32_vram(mqd_off + gc::GMQD_SHADOW_BASE_LO) as u64;
            let shadow_hi = self.read_u32_vram(mqd_off + gc::GMQD_SHADOW_BASE_HI) as u64;
            ParsedMqd {
                ring_va: (ring_lo | (ring_hi << 32)) << 8,
                rptr_va: rptr_lo | (rptr_hi << 32),
                wptr_va: wptr_lo | (wptr_hi << 32),
                eop_va: 0,
                csa_va: csa_lo | (csa_hi << 32),
                shadow_va: shadow_lo | (shadow_hi << 32),
                valid: in_range && mqd_self_ok,
            }
        } else {
            let in_range = (nbif::AMDGPU_NAVI10_DOORBELL_USERQUEUE_START
                ..=nbif::AMDGPU_NAVI10_DOORBELL_USERQUEUE_END)
                .contains(&db_qw);
            let hdr = self.read_u32_vram(mqd_off + gc::CMQD_HEADER);
            let mqd_lo = self.read_u32_vram(mqd_off + gc::CMQD_CP_MQD_BASE_ADDR_LO) as u64;
            let mqd_hi = self.read_u32_vram(mqd_off + gc::CMQD_CP_MQD_BASE_ADDR_HI) as u64;
            let mqd_cntl = self.read_u32_vram(mqd_off + gc::CMQD_CP_MQD_CONTROL);
            let eop_lo = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_EOP_BASE_ADDR_LO);
            let eop_hi = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_EOP_BASE_ADDR_HI);
            let eop_cntl = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_EOP_CONTROL);
            let pq_cntl = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_PQ_CONTROL);
            let db_cntl = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_PQ_DOORBELL_CONTROL);
            let quantum = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_QUANTUM);
            let active = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_ACTIVE);
            let wcl_capped = (0..8).all(|pipe| {
                let v = self.reg(BASE_GC[0] + gc::SPI_WCL_PIPE_PERCENT_CS0.offset() + pipe);
                (1..0x7f).contains(&gc::SPI_WCL_PIPE_PERCENT_CS0_VALUE.get(v))
            });
            let mqd_ok = in_range
                && hdr == 0xc031_0800
                && (mqd_lo | (mqd_hi << 32)) == (mqd_mc & !3)
                && gc::CP_MQD_CONTROL_VMID.get(mqd_cntl) == 0
                && (eop_lo != 0 || eop_hi != 0)
                && gc::CP_HQD_EOP_CONTROL_EOP_SIZE.get(eop_cntl) == 8
                && gc::CP_HQD_PQ_CONTROL_PRIV_STATE.get(pq_cntl) == 0
                && gc::CP_HQD_PQ_CONTROL_KMD_QUEUE.get(pq_cntl) == 0
                && gc::CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_EN.get(db_cntl) == 1
                && gc::CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_OFFSET.get(db_cntl) == db
                && gc::CP_HQD_QUANTUM_QUANTUM_EN.get(quantum) == 1
                && active == 0
                && wcl_capped;
            let ring_lo = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_PQ_BASE_LO) as u64;
            let ring_hi = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_PQ_BASE_HI) as u64;
            let rptr_lo =
                self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_LO) as u64;
            let rptr_hi =
                self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_PQ_RPTR_REPORT_ADDR_HI) as u64;
            let wptr_lo = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_LO) as u64;
            let wptr_hi = self.read_u32_vram(mqd_off + gc::CMQD_CP_HQD_PQ_WPTR_POLL_ADDR_HI) as u64;
            ParsedMqd {
                ring_va: (ring_lo | (ring_hi << 32)) << 8,
                rptr_va: rptr_lo | (rptr_hi << 32),
                wptr_va: wptr_lo | (wptr_hi << 32),
                eop_va: ((eop_lo as u64) | ((eop_hi as u64) << 32)) << 8,
                csa_va: 0,
                shadow_va: 0,
                valid: mqd_ok,
            }
        };
        if !parsed.valid {
            return false;
        }
        let wptr_mc = self.read_u64_vram(slot_off + MES_ADD_QUEUE_WPTR_ADDR as u64);
        let Some(wptr_off) = wptr_mc.checked_sub(MOCK_MC_BASE) else {
            return false;
        };
        if wptr_off + 8 > MOCK_VRAM_BYTES as u64 {
            return false;
        }
        let inprocess_prio =
            self.read_u32_vram(slot_off + MES_ADD_QUEUE_INPROCESS_GANG_PRIORITY as u64);
        let global_prio =
            self.read_u32_vram(slot_off + MES_ADD_QUEUE_GANG_GLOBAL_PRIORITY_LEVEL as u64);
        let root_pd = self.read_u64_vram(slot_off + 8) & !0xfff;
        let q_dwords = self.read_u32_vram(slot_off + 120) as u64;
        let pasid = self.read_u32_vram(slot_off + 4) as u16;
        if let Some(root) = root_pd.checked_sub(MOCK_FB_OFFSET) {
            self.tlb_queue_added(root, pasid);
        }
        let ring_vram =
            self.staging
                .unobserved(|| match self.translate_va(root_pd, parsed.ring_va, 0) {
                    Some(Target::Vram(off)) => Some(off),
                    _ => None,
                });
        self.user_queues.push(MappedUserQueue {
            qtype,
            inprocess_prio,
            global_prio,
            ring_va: parsed.ring_va,
            rptr_va: parsed.rptr_va,
            wptr_va: parsed.wptr_va,
            eop_va: parsed.eop_va,
            csa_va: parsed.csa_va,
            shadow_va: parsed.shadow_va,
            ring_dwords: q_dwords,
            doorbell_dword: db,
            root_pd_vram: root_pd,
            ring_vram,
            rptr_dw: 0,
            wptr_dw: 0,
            ib_rptr: 0,
            active: true,
            pasid,
            faulted: false,
            waits: false,
            endless: false,
            program: 0,
            moved_us: self.now_us,
            reset: false,
        });
        true
    }

    /// Write a command's status where the command names it: the value it
    /// asked for if it went well, and a word whose low half is zero if not.
    fn answer_mes(&mut self, slot_off: u64, opcode: u32, ok: bool) {
        let status_off = match opcode {
            MES_SCH_API_SET_HW_RSRC => 200u64,
            MES_SCH_API_SET_HW_RSRC_1
            | MES_SCH_API_QUERY_SCHEDULER_STATUS
            | MES_SCH_API_INV_TLBS => 8,
            MES_SCH_API_ADD_QUEUE => 152,
            MES_SCH_API_REMOVE_QUEUE => 24,
            MES_SCH_API_RESET => 112,
            _ => 8,
        };
        let fence_mc = self.read_u64_vram(slot_off + status_off);
        let fence_val = self.read_u64_vram(slot_off + status_off + 8);
        if fence_mc >= MOCK_MC_BASE {
            let out_off = fence_mc - MOCK_MC_BASE;
            let status = if ok { fence_val } else { 0xbad0_0001u64 << 32 };
            self.write_u64_vram(out_off, status);
        }
    }

    /// Walk GFX12 4-level page tables (`PDB2 -> PDB1 -> PDB0 [-> PTB]`,
    /// `gmc_v12_0.c:450-483`, `amdgpu_vm.h:57-68, 140`) to where `va` lands,
    /// refusing any leaf lacking `AMDGPU_PTE_VALID` or any bit in `need`.
    pub(super) fn translate_va(&self, root_pd_phys: u64, va: u64, need: u64) -> Option<Target> {
        let idx2 = (va >> 39) & 0x1ff;
        let idx1 = (va >> 30) & 0x1ff;
        let idx0 = (va >> 21) & 0x1ff;

        let root_pd_vram = root_pd_phys.checked_sub(MOCK_FB_OFFSET)?;
        let pde2 = self.read_u64_vram(root_pd_vram + idx2 * 8);
        if pde2 & AMDGPU_PTE_VALID == 0 || pde2 & AMDGPU_PDE_PTE_GFX12 != 0 {
            return None;
        }
        let pdb1 = (pde2 & 0x0000_ffff_ffff_f000).checked_sub(MOCK_FB_OFFSET)?;
        let pde1 = self.read_u64_vram(pdb1 + idx1 * 8);
        if pde1 & AMDGPU_PTE_VALID == 0 || pde1 & AMDGPU_PDE_PTE_GFX12 != 0 {
            return None;
        }
        let pdb0 = (pde1 & 0x0000_ffff_ffff_f000).checked_sub(MOCK_FB_OFFSET)?;
        let pde0 = self.read_u64_vram(pdb0 + idx0 * 8);
        if pde0 & AMDGPU_PTE_VALID == 0 {
            return None;
        }
        if pde0 & AMDGPU_PDE_PTE_GFX12 != 0 {
            // 2 MiB huge-page leaf at PDB0 (`AMDGPU_PDE_PTE_GFX12`, bit 63).
            if pde0 & need != need {
                return None;
            }
            let base = pde0 & 0x0000_ffff_ffe0_0000;
            let off = va & 0x001f_ffff;
            if pde0 & AMDGPU_PTE_SYSTEM != 0 {
                Some(Target::Bus(base + off))
            } else {
                let blk_vram = base.checked_sub(MOCK_FB_OFFSET)?;
                Some(Target::Vram(blk_vram + off))
            }
        } else {
            // 4 KiB leaf PTE in PTB (`gmc_v12_0.c:450-469`).
            let ptb = (pde0 & 0x0000_ffff_ffff_f000).checked_sub(MOCK_FB_OFFSET)?;
            let idx_ptb = (va >> 12) & 0x1ff;
            let pte = self.read_u64_vram(ptb + idx_ptb * 8);
            let need = need | AMDGPU_PTE_VALID | AMDGPU_PTE_IS_PTE;
            if pte & need != need {
                return None;
            }
            let base = pte & 0x0000_ffff_ffff_f000;
            let off = va & 0xfff;
            if pte & AMDGPU_PTE_SYSTEM != 0 {
                Some(Target::Bus(base + off))
            } else {
                let page_vram = base.checked_sub(MOCK_FB_OFFSET)?;
                Some(Target::Vram(page_vram + off))
            }
        }
    }

    fn process_user_gfx_queue(&mut self, idx: usize) {
        let q = self.user_queues[idx];
        if q.endless && !self.killing {
            return;
        }
        // CP polls wptr in the queue's address space (readable) and fetches the
        // ring as instructions (readable + executable: on the card a ring mapped
        // without EXECUTABLE faulted in CPF with permission fault 0x8). It
        // polls as well as taking the doorbell's (`CP_RB_WPTR_POLL_CNTL`, which
        // bring-up sets), so work whose doorbell never rang runs too.
        self.fault_va.set(None);
        self.fault_stops.set(false);
        let Some(at) = self.gpu_at(q.root_pd_vram, q.wptr_va, AMDGPU_PTE_READABLE) else {
            self.fault_stops.set(true);
            return self.queue_faulted(idx);
        };
        let polled = self.read_u64_target(at);
        self.user_queues[idx].wptr_dw = q.wptr_dw.max(polled);
        let q = self.user_queues[idx];
        if q.rptr_dw >= q.wptr_dw {
            return;
        }
        // The cp fetches this ring as instructions.
        if q.qtype == MES_QUEUE_TYPE_COMPUTE {
            let eop_need = AMDGPU_PTE_READABLE | AMDGPU_PTE_WRITEABLE | AMDGPU_PTE_EXECUTABLE;
            if self.gpu_at(q.root_pd_vram, q.eop_va, eop_need).is_none()
                || self
                    .gpu_at(q.root_pd_vram, q.eop_va + 2048 - 4, eop_need)
                    .is_none()
            {
                self.fault_stops.set(true);
                return self.queue_faulted(idx);
            }
        } else {
            let rw = AMDGPU_PTE_READABLE | AMDGPU_PTE_WRITEABLE;
            let shadow_ok = (0..72 * 1024)
                .step_by(4096)
                .all(|off| self.gpu_at(q.root_pd_vram, q.shadow_va + off, rw).is_some());
            if self.gpu_at(q.root_pd_vram, q.csa_va, rw).is_none() || !shadow_ok {
                self.fault_stops.set(true);
                return self.queue_faulted(idx);
            }
        }
        let mask = q.ring_dwords - 1;
        let va_of = |i: u64| q.ring_va + (i & mask) * 4;
        let mut ib_rptr = q.ib_rptr;
        // A write pointer read from memory the driver never wrote may say
        // anything; a run stops after more laps than the driver can hand over.
        let rptr = self.exec_packets(
            idx,
            &va_of,
            q.rptr_dw,
            q.wptr_dw.min(q.rptr_dw + 64 * q.ring_dwords),
            true,
            &mut ib_rptr,
        );
        if rptr != q.rptr_dw
            && let Some(at) = self.gpu_at(q.root_pd_vram, q.rptr_va, AMDGPU_PTE_WRITEABLE)
        {
            self.write_u32_target(at, (rptr & mask) as u32);
        }
        if let Some(ring) = q.ring_vram {
            self.torn_passed(ring, q.ring_dwords, q.rptr_dw, rptr);
        }
        if rptr != q.rptr_dw {
            self.user_queues[idx].moved_us = self.now_us;
            self.kind_moved(q.qtype);
        }
        self.user_queues[idx].rptr_dw = rptr;
        self.user_queues[idx].waits = rptr != self.user_queues[idx].wptr_dw;
        self.user_queues[idx].ib_rptr = ib_rptr;
        if self.fault_va.get().is_some() {
            self.queue_faulted(idx);
        }
    }

    /// A queue touched what its tables do not allow. Its utcl2 reports the
    /// address and pasid (`gmc_v12_0_process_interrupt`).
    fn queue_faulted(&mut self, idx: usize) {
        let va = self.fault_va.take().unwrap_or(0);
        let q = &mut self.user_queues[idx];
        q.faulted |= self.fault_stops.get();
        let (pasid, graphics) = (q.pasid, q.qtype == MES_QUEUE_TYPE_GFX);
        let goes_on = gc::CP_DEBUG_CPG_UTCL1_ERROR_HALT_DISABLE.mask();
        let debug = self.reg(BASE_GC[0] + gc::CP_DEBUG.offset());
        self.cp_halted |= graphics && debug & goes_on == 0;
        self.ih_raise(
            SOC21_IH_CLIENTID_GFX,
            GFX_12_0_0__SRCID__UTCL2_FAULT,
            pasid,
            [(va >> 12) as u32, ((va >> 44) & 0xf) as u32],
        );
    }

    /// A header the cp may read for the ring packet whose dword `i` is at
    /// `va_of(i)` that the core never writes there: one of another type,
    /// framing, or opcode, or an indirect buffer whose control dword may
    /// read without the bits its front end needs.
    fn bad_ring_header(
        &self,
        qtype: u32,
        root: u64,
        va_of: &dyn Fn(u64) -> u64,
        count: u64,
    ) -> Option<u32> {
        let reads = |i: u64| {
            let at = self
                .staging
                .unobserved(|| self.translate_va(root, va_of(i), 0));
            match at {
                Some(Target::Vram(off)) => self.torn_reads(off),
                _ => std::vec::Vec::new(),
            }
        };
        let ib_flags = if qtype == MES_QUEUE_TYPE_COMPUTE {
            MEC_INDIRECT_BUFFER_VALID.1.mask() | MEC_INDIRECT_BUFFER_INHERIT_VMID.1.mask()
        } else {
            PFP_INDIRECT_BUFFER_INHERIT_VMID.1.mask()
        };
        let inherits = || {
            reads(3)
                .iter()
                .all(|&control| control & ib_flags == ib_flags)
        };
        reads(0).into_iter().find(|&hdr| {
            let ok = match (hdr >> 8) & 0xff {
                PACKET3_NOP => true,
                PACKET3_INDIRECT_BUFFER => count == 3 && inherits(),
                PACKET3_RELEASE_MEM | PACKET3_ACQUIRE_MEM => count == 7,
                _ => false,
            };
            hdr >> 30 != PACKET_TYPE3 || ((hdr >> 16) & 0x3fff) as u64 + 1 != count || !ok
        })
    }

    /// A fetch that faults stops the queue there: on the card the cp stayed
    /// where its fetch faulted.
    fn fetch_pm4(&self, root: u64, va: u64) -> Option<u32> {
        let Some(at) = self.gpu_at(root, va, AMDGPU_PTE_READABLE | AMDGPU_PTE_EXECUTABLE) else {
            self.fault_stops.set(true);
            return None;
        };
        Some(self.read_u32_target(at))
    }

    /// A queue's access to `va`, which faults if the tables do not allow it.
    /// A write that faults is dropped, and the queue goes on. The queue's
    /// first fault in a run is the one reported.
    fn gpu_at(&self, root: u64, va: u64, need: u64) -> Option<Target> {
        let at = self.translate_va(root, va, need);
        if at.is_none() && self.fault_va.get().is_none() {
            self.fault_va.set(Some(va));
        }
        at
    }

    fn event_write_stat(&mut self, root: u64, ev: u32, lo: u32, hi: u32) {
        if PFP_EVENT_WRITE_EVENT_INDEX.1.get(ev)
            != PFP_EVENT_WRITE_EVENT_INDEX_PIXEL_PIPE_STAT_CONTROL_OR_DUMP
        {
            return;
        }
        let kind = PFP_EVENT_WRITE_EVENT_TYPE.1.get(ev);
        if kind == PIXEL_PIPE_STAT_CONTROL {
            self.pixel_pipe_enable = PFP_EVENT_WRITE_INSTANCE_ENABLE.1.get(lo);
        } else if kind == PIXEL_PIPE_STAT_DUMP {
            let va = u64::from(lo) | (u64::from(hi) << 32);
            for i in 0..16u64 {
                if (self.pixel_pipe_enable >> i) & 1 != 0
                    && let Some(at) = self.gpu_at(root, va + i * 16, AMDGPU_PTE_WRITEABLE)
                {
                    self.write_u64_target(at, 1u64 << 63);
                }
            }
        }
    }

    fn shade(&mut self, queue: usize, root: u64, opcode: u32, body: &[u32]) -> bool {
        if self.refused.is_some() {
            return false;
        }
        let Some(mut shaders) = self.shaders.take() else {
            return false;
        };
        let walked = Default::default();
        let ran = shaders.packet(
            queue,
            opcode,
            body,
            &mut Through {
                st: self,
                root,
                walked,
            },
        );
        self.shaders = Some(shaders);
        match ran {
            Ok(()) => false,
            Err(Stopped::Unmodelled(why)) => {
                self.refuse(why);
                false
            }
            Err(Stopped::Endless) => {
                self.user_queues[queue].endless = !self.killing;
                !self.killing
            }
        }
    }

    fn never_ends(&mut self, queue: usize, root: u64, opcode: u32, body: &[u32]) -> bool {
        const PGM_LO: u32 = reg_addr!(BASE_GC, gc::COMPUTE_PGM_LO) - PACKET3_SET_SH_REG_START;
        match (opcode, body) {
            (PACKET3_SET_SH_REG, &[PGM_LO, lo, hi]) => {
                self.user_queues[queue].program = (u64::from(hi) << 32 | u64::from(lo)) << 8;
            }
            (PACKET3_DISPATCH_DIRECT, _) => {
                let program = self.user_queues[queue].program;
                let endless = self.fetch_pm4(root, program) == Some(S_BRANCH_TO_ITSELF);
                self.user_queues[queue].endless = endless && !self.killing;
                return self.user_queues[queue].endless;
            }
            _ => {}
        }
        false
    }

    /// Run the packets in dwords `from..to` of a stream of user queue
    /// `queue`, whose dword `i` sits at GPU VA `va_of(i)` in the queue's
    /// address space; returns where it stopped. Indirect buffers run only
    /// from the ring (`allow_ib`), one level deep.
    fn exec_packets(
        &mut self,
        queue: usize,
        va_of: &dyn Fn(u64) -> u64,
        from: u64,
        to: u64,
        allow_ib: bool,
        ib_rptr: &mut u64,
    ) -> u64 {
        let root = self.user_queues[queue].root_pd_vram;
        let qtype = self.user_queues[queue].qtype;
        let is_mec = qtype == MES_QUEUE_TYPE_COMPUTE;
        let mut rptr = from;
        while rptr < to {
            let Some(hdr) = self.fetch_pm4(root, va_of(rptr)) else {
                return rptr;
            };
            let count = ((hdr >> 16) & 0x3fff) as u64 + 1;
            let opcode = (hdr >> 8) & 0xff;
            let dw = |s: &Self, i: u64| s.fetch_pm4(root, va_of(rptr + i));
            let qw = |s: &Self, i: u64| Some(dw(s, i)? as u64 | (dw(s, i + 1)? as u64) << 32);
            if allow_ib
                && self.bad_ring_headers.len() < 64
                && let Some(bad) = self.bad_ring_header(qtype, root, &|i| va_of(rptr + i), count)
            {
                self.bad_ring_headers.push((rptr, bad));
            }
            match opcode {
                PACKET3_ACQUIRE_MEM if count == 7 && is_mec => {
                    let Some(dw1) = dw(self, 1) else {
                        return rptr;
                    };
                    let Some(dw3) = dw(self, 3) else {
                        return rptr;
                    };
                    let Some(dw6) = dw(self, 6) else {
                        return rptr;
                    };
                    if dw1 & PFP_ACQUIRE_MEM_PWS_ENA2.1.mask() != 0
                        || dw6 & PFP_ACQUIRE_MEM_PWS_ENA.1.mask() != 0
                    {
                        self.refuse("PWS ACQUIRE_MEM on MEC compute queue");
                    } else if dw3 & !MEC_ACQUIRE_MEM_COHER_SIZE_HI.1.mask() != 0 {
                        self.refuse("MEC ACQUIRE_MEM coher_size_hi exceeds 8 bits");
                    }
                }
                PACKET3_WRITE_DATA if count >= 4 => {
                    let Some(dst_va) = qw(self, 2) else {
                        return rptr;
                    };
                    for i in 0..(count - 3) {
                        let Some(w) = dw(self, 4 + i) else {
                            return rptr;
                        };
                        if let Some(at) = self.gpu_at(root, dst_va + i * 4, AMDGPU_PTE_WRITEABLE) {
                            self.write_u32_target(at, w);
                        }
                    }
                }
                PACKET3_RELEASE_MEM if count >= 7 => {
                    let Some(ev) = dw(self, 1) else {
                        return rptr;
                    };
                    if is_mec && ev & PFP_RELEASE_MEM_PWS_ENABLE.1.mask() != 0 {
                        self.refuse("PWS RELEASE_MEM on MEC compute queue");
                    }
                    let Some(data) = dw(self, 2) else {
                        return rptr;
                    };
                    let Some(fence_va) = qw(self, 3) else {
                        return rptr;
                    };
                    let Some(val) = qw(self, 5) else {
                        return rptr;
                    };
                    // DATA_SEL (AMD's gfx12 pm4 table): 0 writes nothing, 1
                    // the low half, 3 the gpu clock counter, the rest val.
                    let (bytes, out) = match PFP_RELEASE_MEM_DATA_SEL.1.get(data) {
                        0 => (0, 0),
                        1 => (4, val),
                        PFP_RELEASE_MEM_DATA_SEL_SEND_GPU_CLOCK_COUNTER => {
                            self.gpu_clock += 100;
                            (8, self.gpu_clock)
                        }
                        _ => (8, val),
                    };
                    if bytes > 0
                        && let Some(at) = self.gpu_at(root, fence_va, AMDGPU_PTE_WRITEABLE)
                    {
                        self.write_target_bytes(at, &out.to_le_bytes()[..bytes]);
                        // `FencePage::hung`
                        if self.killing && self.read_u64_target(at.add(8)) == 0 {
                            self.refuse("killed work reads as done");
                        }
                    }
                    let int_sel = PFP_RELEASE_MEM_INT_SEL.1.get(data);
                    if int_sel == 1
                        || int_sel == PFP_RELEASE_MEM_INT_SEL_SEND_INTERRUPT_AFTER_WRITE_CONFIRM
                    {
                        let int_enabled = if is_mec {
                            let need = gc::CP_ME1_PIPE0_INT_CNTL_TIME_STAMP_INT_ENABLE.mask()
                                | gc::CP_ME1_PIPE0_INT_CNTL_GENERIC0_INT_ENABLE.mask();
                            let p0 = BASE_GC[0] + gc::CP_ME1_PIPE0_INT_CNTL.offset();
                            let p1 = BASE_GC[0] + gc::CP_ME1_PIPE1_INT_CNTL.offset();
                            self.reg(p0) & need == need && self.reg(p1) & need == need
                        } else {
                            let need = gc::CP_INT_CNTL_RING0_TIME_STAMP_INT_ENABLE.mask()
                                | gc::CP_INT_CNTL_RING0_GENERIC0_INT_ENABLE.mask();
                            let r0 = BASE_GC[0] + gc::CP_INT_CNTL_RING0.offset();
                            self.reg(r0) & need == need
                        };
                        if int_enabled {
                            self.ih_raise(
                                SOC21_IH_CLIENTID_GRBM_CP,
                                GFX_12_0_0__SRCID__CP_EOP_INTERRUPT,
                                0,
                                [0, 0],
                            );
                        }
                    }
                }
                PACKET3_EVENT_WRITE if count == 3 => {
                    let Some(ev) = dw(self, 1) else {
                        return rptr;
                    };
                    let Some(lo) = dw(self, 2) else {
                        return rptr;
                    };
                    let Some(hi) = dw(self, 3) else {
                        return rptr;
                    };
                    self.event_write_stat(root, ev, lo, hi);
                    self.shade(queue, root, opcode, &[ev, lo, hi]);
                }
                // `nvd.h:166-215`: poll memory until `(*addr & mask) <op> ref`.
                PACKET3_WAIT_REG_MEM if count == 6 => {
                    let (Some(ctrl), Some(addr)) = (dw(self, 1), qw(self, 2)) else {
                        return rptr;
                    };
                    let (Some(reference), Some(mask)) = (dw(self, 4), dw(self, 5)) else {
                        return rptr;
                    };
                    let mem_space = (ctrl >> 4) & 3;
                    if mem_space == 1 {
                        let Some(at) = self.gpu_at(root, addr, AMDGPU_PTE_READABLE) else {
                            self.fault_stops.set(true);
                            return rptr;
                        };
                        let val = self.read_u32_target(at) & mask;
                        let met = match ctrl & 7 {
                            0 => true,
                            1 => val < reference,
                            2 => val <= reference,
                            3 => val == reference,
                            4 => val != reference,
                            5 => val >= reference,
                            6 => val > reference,
                            _ => false,
                        };
                        if !met && !self.killing {
                            return rptr;
                        }
                    }
                }
                PACKET3_INDIRECT_BUFFER if count == 3 && allow_ib => {
                    let (Some(va), Some(control)) = (qw(self, 1), dw(self, 3)) else {
                        return rptr;
                    };
                    struct IbRules {
                        size_field: super::super::reg::Field,
                        need: u32,
                        forbid: u32,
                    }
                    let rules = if is_mec {
                        IbRules {
                            size_field: MEC_INDIRECT_BUFFER_IB_SIZE.1,
                            need: MEC_INDIRECT_BUFFER_VALID.1.mask()
                                | MEC_INDIRECT_BUFFER_INHERIT_VMID.1.mask(),
                            forbid: PFP_INDIRECT_BUFFER_INHERIT_VMID.1.mask(),
                        }
                    } else {
                        IbRules {
                            size_field: PFP_INDIRECT_BUFFER_IB_SIZE.1,
                            need: PFP_INDIRECT_BUFFER_INHERIT_VMID.1.mask(),
                            forbid: MEC_INDIRECT_BUFFER_VALID.1.mask(),
                        }
                    };
                    let size =
                        ((control & rules.size_field.mask()) >> rules.size_field.shift()) as u64;
                    let valid_ctl =
                        control & rules.need == rules.need && control & rules.forbid == 0;
                    if valid_ctl {
                        let mut nested = 0;
                        let end = self.exec_packets(
                            queue,
                            &|i| va + i * 4,
                            *ib_rptr,
                            size,
                            false,
                            &mut nested,
                        );
                        if end < size {
                            *ib_rptr = end;
                            return rptr;
                        }
                        *ib_rptr = 0;
                    }
                }
                // nvd.h: control, src or data, src hi, dst lo, dst hi, command | byte count.
                PACKET3_DMA_DATA if count == 6 => {
                    let (Some(control), Some(src)) = (dw(self, 1), qw(self, 2)) else {
                        return rptr;
                    };
                    if is_mec && control & PACKET3_DMA_DATA_CP_SYNC != 0 {
                        self.refuse("CP_SYNC bit set in DMA_DATA on MEC compute queue");
                    }
                    let (Some(dst), Some(dw6)) = (qw(self, 4), dw(self, 6)) else {
                        return rptr;
                    };
                    let fill = (control >> PACKET3_DMA_DATA_SRC_SEL_SHIFT) & 3 == 2;
                    let bytes = (dw6 & 0x3ff_ffff) as u64;
                    for i in 0..bytes {
                        let b = if fill {
                            (src as u32).to_le_bytes()[(i % 4) as usize]
                        } else if let Some(at) = self.gpu_at(root, src + i, AMDGPU_PTE_READABLE) {
                            self.read_u8_target(at)
                        } else {
                            continue;
                        };
                        if let Some(at) = self.gpu_at(root, dst + i, AMDGPU_PTE_WRITEABLE) {
                            self.write_u8_target(at, b);
                        }
                    }
                }
                _ if hdr >> 30 == 3 => {
                    let body: Option<std::vec::Vec<u32>> =
                        (1..=count).map(|i| dw(self, i)).collect();
                    let Some(body) = body else {
                        return rptr;
                    };
                    if self.never_ends(queue, root, opcode, &body)
                        || self.shade(queue, root, opcode, &body)
                    {
                        return rptr;
                    }
                }
                _ => {}
            }
            rptr += 1 + count;
        }
        rptr
    }
}

/// A queue's memory as its shaders reach it: through the queue's page
/// tables, a page at a time, into vram or host memory. It lives for one
/// packet, over which the tables do not change, so the pages it walked to
/// are kept, each in the slot its page and the access it needs pick.
#[derive(Clone, Copy)]
struct CachedPage {
    va: u64,
    need: u64,
    target: Target,
}

struct Through<'a> {
    st: &'a mut OracleState,
    root: u64,
    walked: [core::cell::Cell<Option<CachedPage>>; 16],
}

impl Through<'_> {
    fn page(&self, va: u64, need: u64) -> Option<Target> {
        let key = (va ^ need).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let slot = &self.walked[(key >> 60) as usize];
        if let Some(c) = slot.get()
            && c.va == va
            && c.need == need
        {
            return Some(c.target);
        }
        let target = self.st.translate_va(self.root, va, need)?;
        slot.set(Some(CachedPage { va, need, target }));
        Some(target)
    }

    fn piece(&self, va: u64, len: usize, done: usize, need: u64) -> Result<(Target, usize), u64> {
        let at = va + done as u64;
        let n = ((0x1000 - (at & 0xfff)) as usize).min(len - done);
        let target = self.page(at & !0xfff, need).ok_or(at)?;
        Ok((target.add(at & 0xfff), n))
    }
}

impl super::GpuMemory for Through<'_> {
    fn read(&self, va: u64, out: &mut [u8]) -> Result<(), u64> {
        let mut done = 0;
        while done < out.len() {
            let (target, n) = self.piece(va, out.len(), done, AMDGPU_PTE_READABLE)?;
            self.st.read_target_bytes(target, &mut out[done..done + n]);
            done += n;
        }
        Ok(())
    }

    /// Every page is translated before any is written, so a write that
    /// faults writes nothing.
    fn write(&mut self, va: u64, data: &[u8]) -> Result<(), u64> {
        let mut done = 0;
        while done < data.len() {
            done += self.piece(va, data.len(), done, AMDGPU_PTE_WRITEABLE)?.1;
        }
        done = 0;
        while done < data.len() {
            let (target, n) = self.piece(va, data.len(), done, AMDGPU_PTE_WRITEABLE)?;
            self.st.write_target_bytes(target, &data[done..done + n]);
            done += n;
        }
        Ok(())
    }
}
