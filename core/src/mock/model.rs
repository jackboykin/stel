//! The rules the model of the card enforces: what each register write, mailbox
//! message and packet does. They come from linux v7.3 and real navi 48 firmware,
//! not from what the driver assumes:
//! Enforces independent hardware rules from Linux v7.3 and real Navi 48
//! firmware rather than mirroring the driver's assumptions:
//! - PSP rejects any bootloader component, TOC, or RL lacking AMD's `$PS1`
//!   signature at byte `+16`, and returns VRAM offsets (not MC addresses) for
//!   `FB_FW_RESERV[_EXT]_ADDR`.
//! - SMU starts cold with `MP1_FIRMWARE_FLAGS.INTERRUPTS_ENABLED = 0` and
//!   `C2PMSG_90 = 0`, requires polling `MP1_FIRMWARE_FLAGS` via `RSMU_INDEX/DATA`
//!   before accepting mailbox commands, latches `C2PMSG_82` across messages, and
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

use super::super::gc::v12_0_regs as gc;
use super::super::gmc::gfxhub_v12_0_regs as gh;
use super::super::gmc::mmhub_v4_1_0_regs as mh;
use super::super::mes::v12_api_defs::{
    API_FRAME_SIZE_IN_DWORDS, MES_SCH_API_ADD_QUEUE, MES_SCH_API_INV_TLBS,
    MES_SCH_API_QUERY_SCHEDULER_STATUS, MES_SCH_API_REMOVE_QUEUE, MES_SCH_API_RESUME,
    MES_SCH_API_SET_HW_RSRC, MES_SCH_API_SET_HW_RSRC_1, MES_SCH_API_SUSPEND,
};
use super::super::nbif::v6_3_1_regs as nbif;
use super::super::pm4_defs::{
    PACKET3_DMA_DATA, PACKET3_DMA_DATA_SRC_SEL_SHIFT, PACKET3_INDIRECT_BUFFER, PACKET3_RELEASE_MEM,
    PACKET3_WRITE_DATA,
};
use super::super::pm4_fields::{PFP_INDIRECT_BUFFER_IB_SIZE, PFP_INDIRECT_BUFFER_INHERIT_VMID};
use super::super::psp::gfx_if_defs::{
    GFX_CMD_ID_AUTOLOAD_RLC, GFX_CMD_ID_FB_FW_RESERV_ADDR, GFX_CMD_ID_FB_FW_RESERV_EXT_ADDR,
    GFX_CMD_ID_LOAD_IP_FW, GFX_CMD_ID_LOAD_TOC, GFX_CTRL_CMD_ID_DESTROY_RINGS,
    GFX_FW_TYPE_REG_LIST, GFX_FW_TYPE_SMU, MBOX_READY_FLAG, MBOX_TOS_RESP_FLAG,
    PSP_BL__LOAD_SOSDRV,
};
use super::super::psp::v14_0_regs as psp_r;
use super::super::smu::v14_0_2_defs::{
    DEBUGSMC_MSG_MODE1RESET, FEATURE_DPM_FCLK_BIT, FEATURE_DPM_GFXCLK_BIT, FEATURE_DPM_SOCCLK_BIT,
    FEATURE_DPM_UCLK_BIT, FEATURE_PWR_ALL, PPCLK_FCLK, PPCLK_GFXCLK, PPCLK_SOCCLK, PPCLK_UCLK,
    PPSMC_MSG_ENABLEALLSMUFEATURES, PPSMC_MSG_GETDPMFREQBYINDEX,
    PPSMC_MSG_GETRUNNINGSMUFEATURESHIGH, PPSMC_MSG_GETRUNNINGSMUFEATURESLOW,
    PPSMC_MSG_GETSMUVERSION, PPSMC_MSG_PREPAREMP1FORUNLOAD, PPSMC_MSG_RUNDCBTC,
    PPSMC_MSG_SETALLOWEDFEATURESMASKHIGH, PPSMC_MSG_SETALLOWEDFEATURESMASKLOW,
    PPSMC_MSG_SETDRIVERDRAMADDRHIGH, PPSMC_MSG_SETDRIVERDRAMADDRLOW, PPSMC_MSG_SETSOFTMAXBYFREQ,
    PPSMC_MSG_SETSOFTMINBYFREQ, PPSMC_MSG_TRANSFERTABLESMU2DRAM, PPSMC_RESULT_FAILED,
    PPSMC_RESULT_OK, SMU_METRICS_METRICS_COUNTER, SMU_METRICS_SIZE, TABLE_SMU_METRICS,
};
use super::super::vm_defs::{
    AMDGPU_PDE_PTE_GFX12, AMDGPU_PTE_EXECUTABLE, AMDGPU_PTE_VALID, AMDGPU_PTE_WRITEABLE,
};

use super::{
    BASE_GC, BASE_MMHUB, BASE_MP0, BASE_MP1, BASE_NBIF, MOCK_FB_OFFSET, MOCK_FW_RESERVE_BYTES,
    MOCK_FW_RESERVE_EXT_BYTES, MOCK_MC_BASE, MOCK_METRICS_COUNTER, MOCK_VRAM_BYTES,
    MappedUserQueue, OracleState, reg_addr,
};

impl OracleState {
    pub(super) fn read_u32_vram(&self, off: u64) -> u32 {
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
        let i = off as usize;
        u64::from_le_bytes(self.vram[i..i + 8].try_into().unwrap())
    }

    fn check_ps1_sig(&self, vram_off: u64) -> bool {
        let i = vram_off as usize;
        i + 20 <= self.vram.len() && &self.vram[i + 16..i + 20] == b"$PS1"
    }

    pub(super) fn pci_mmio_decoded(&self) -> bool {
        let cmd = u16::from_le_bytes([self.pci_cfg[0x04], self.pci_cfg[0x05]]);
        let bar0 = u32::from_le_bytes(self.pci_cfg[0x10..0x14].try_into().unwrap());
        (cmd & 0x0002) != 0 && bar0 != 0
    }

    pub(super) fn is_gc_reg(&self, addr: u32) -> bool {
        addr == reg_addr(BASE_GC, gc::GRBM_STATUS)
            || addr == reg_addr(BASE_GC, gc::GRBM_STATUS2)
            || addr == reg_addr(BASE_GC, gc::GRBM_STATUS3)
            || addr == reg_addr(BASE_GC, gc::GRBM_GFX_CNTL)
            || addr == reg_addr(BASE_GC, gc::CP_GFX_ERROR)
            || addr == reg_addr(BASE_GC, gc::CP_MES_CNTL)
            || addr == reg_addr(BASE_GC, gc::CP_MES_INSTR_PNTR)
            || addr == reg_addr(BASE_GC, gc::CP_MES_GP3_LO)
            || addr == reg_addr(BASE_GC, gh::GCVM_L2_PROTECTION_FAULT_STATUS_LO32)
    }

    pub(super) fn handle_mmio_write(&mut self, addr: u32, val: u32) {
        if self.reset_sleep_remaining_ms > 0 {
            self.reset_mmio_violated = true;
            return;
        }
        if !self.pci_mmio_decoded() {
            return;
        }
        if !self.rlc_autoloaded && self.is_gc_reg(addr) {
            self.gc_touched_before_autoload = true;
        }
        // Detect illegal bare-metal overwrite of GFXHUB FB location registers.
        if addr == reg_addr(BASE_GC, gh::GCMC_VM_FB_LOCATION_BASE)
            || addr == reg_addr(BASE_GC, gh::GCMC_VM_FB_LOCATION_TOP)
            || addr == reg_addr(BASE_GC, gh::GCMC_VM_FB_OFFSET)
        {
            self.gfxhub_fb_overwritten = true;
        }
        self.regs.insert(addr, val);

        // The RLC acknowledges a safe-mode request by clearing CMD, which
        // amdgpu polls for (`gfx_v12_0_set_safe_mode`, gfx_v12_0.c:4043).
        if addr == reg_addr(BASE_GC, gc::RLC_SAFE_MODE) {
            self.regs.insert(addr, val & !gc::RLC_SAFE_MODE_CMD.1);
        }

        if addr == reg_addr(BASE_GC, gc::SH_MEM_BASES) {
            let grbm = *self
                .regs
                .get(&reg_addr(BASE_GC, gc::GRBM_GFX_CNTL))
                .unwrap_or(&0);
            let vmid = ((grbm & gc::GRBM_GFX_CNTL_VMID.1) >> gc::GRBM_GFX_CNTL_VMID.0) as usize;
            if vmid < 16 {
                self.sh_mem_bases_by_vmid[vmid] = Some(val);
            }
        }
        // Check `RLC_CP_SCHEDULERS` bit 7 is already set when MES pipes are activated.
        if addr == reg_addr(BASE_GC, gc::CP_MES_CNTL)
            && (val & gc::CP_MES_CNTL_MES_PIPE0_ACTIVE.1) != 0
        {
            let sched = *self
                .regs
                .get(&reg_addr(BASE_GC, gc::RLC_CP_SCHEDULERS))
                .unwrap_or(&0);
            if (sched & 0x80) != 0 {
                self.rlc_sched_before_mes_enable = true;
            }
        }

        // SMN indirect read via NBIF RSMU_INDEX -> RSMU_DATA (`nbif_v6_3_1.c:449-463`).
        if addr == reg_addr(BASE_NBIF, nbif::BIF_BX_PF0_RSMU_INDEX) {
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
            } else {
                0
            };
            self.regs
                .insert(reg_addr(BASE_NBIF, nbif::BIF_BX_PF0_RSMU_DATA), data_val);
            return;
        }

        // PSP bootloader command (`C2PMSG_35`).
        if addr == reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_35) && (val & MBOX_READY_FLAG) == 0 {
            self.handle_psp_bootloader(val);
            return;
        }
        // PSP KM ring create / destroy (`C2PMSG_64`).
        if addr == reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_64) && (val & MBOX_READY_FLAG) == 0 {
            self.handle_psp_ctrl(val);
            return;
        }
        // PSP KM ring wptr (`C2PMSG_67`).
        if addr == reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_67) {
            self.handle_psp_ring_submit();
            return;
        }
        // SMU debug mailbox write-order tracking (`53` param -> `75` msg -> `54` clear resp).
        if addr == reg_addr(BASE_MP1, psp_r::MP1_SMN_C2PMSG_53) {
            self.smu_dbg_seq.clear();
            self.smu_dbg_seq.push(53);
            return;
        }
        if addr == reg_addr(BASE_MP1, psp_r::MP1_SMN_C2PMSG_75) {
            self.smu_dbg_seq.push(75);
            return;
        }
        if addr == reg_addr(BASE_MP1, psp_r::MP1_SMN_C2PMSG_54) && val == 0 {
            let msg = *self
                .regs
                .get(&reg_addr(BASE_MP1, psp_r::MP1_SMN_C2PMSG_75))
                .unwrap_or(&0);
            if msg == DEBUGSMC_MSG_MODE1RESET && self.smu_dbg_seq == [53, 75] {
                self.handle_mode1_reset();
            }
            return;
        }
        // SMU normal mailbox (`C2PMSG_66`).
        if addr == reg_addr(BASE_MP1, psp_r::MP1_SMN_C2PMSG_66) {
            self.handle_smu_msg(val);
            return;
        }
        let mm_eng_dist = mh::MMVM_INVALIDATE_ENG1_REQ.1 - mh::MMVM_INVALIDATE_ENG0_REQ.1;
        let gc_eng_dist = gh::GCVM_INVALIDATE_ENG1_REQ.1 - gh::GCVM_INVALIDATE_ENG0_REQ.1;
        if addr == reg_addr(BASE_MMHUB, mh::MMVM_INVALIDATE_ENG0_REQ) + mm_eng_dist * 17 {
            self.regs.insert(
                reg_addr(BASE_MMHUB, mh::MMVM_INVALIDATE_ENG0_ACK) + mm_eng_dist * 17,
                val & 0xffff,
            );
            return;
        }
        if addr == reg_addr(BASE_GC, gh::GCVM_INVALIDATE_ENG0_REQ) + gc_eng_dist * 17 {
            self.regs.insert(
                reg_addr(BASE_GC, gh::GCVM_INVALIDATE_ENG0_ACK) + gc_eng_dist * 17,
                val & 0xffff,
            );
            return;
        }
        if addr == reg_addr(BASE_GC, gc::CP_HQD_ACTIVE) && val == 1 {
            let pq_lo = *self
                .regs
                .get(&reg_addr(BASE_GC, gc::CP_HQD_PQ_BASE))
                .unwrap_or(&0) as u64;
            let pq_hi = *self
                .regs
                .get(&reg_addr(BASE_GC, gc::CP_HQD_PQ_BASE_HI))
                .unwrap_or(&0) as u64;
            let ring_mc = (pq_lo | (pq_hi << 32)) << 8;
            let db_ctl = *self
                .regs
                .get(&reg_addr(BASE_GC, gc::CP_HQD_PQ_DOORBELL_CONTROL))
                .unwrap_or(&0);
            self.mes_pipe_ring[1] = ring_mc.saturating_sub(MOCK_MC_BASE);
            self.mes_pipe_db[1] = (db_ctl >> 2) & 0x03ff_ffff;
            self.mes_pipe_rptr[1] = 0;
        }
    }

    fn handle_psp_bootloader(&mut self, bl_cmd: u32) {
        let c35 = reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_35);
        let c36 = reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_36);
        let mc_addr = (*self.regs.get(&c36).unwrap_or(&0) as u64) << 20;
        let vram_off = mc_addr.saturating_sub(MOCK_MC_BASE);

        if self.reject_psp_bl_stage == Some(bl_cmd) || !self.check_ps1_sig(vram_off) {
            self.regs.insert(c35, MBOX_READY_FLAG | 0x0001);
            return;
        }
        self.psp_bl_cmds.push(bl_cmd);
        self.regs.insert(c35, MBOX_READY_FLAG);
        if bl_cmd == PSP_BL__LOAD_SOSDRV {
            self.regs
                .insert(reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_81), 0x003a_1214);
            self.regs.insert(
                reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_64),
                MBOX_READY_FLAG,
            );
        }
    }

    fn handle_psp_ctrl(&mut self, val: u32) {
        let c64 = reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_64);
        if val == GFX_CTRL_CMD_ID_DESTROY_RINGS {
            self.regs
                .insert(reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_71), 0);
            self.regs.insert(c64, MBOX_TOS_RESP_FLAG);
            return;
        }
        let lo = *self
            .regs
            .get(&reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_69))
            .unwrap_or(&0) as u64;
        let hi = *self
            .regs
            .get(&reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_70))
            .unwrap_or(&0) as u64;
        self.psp_ring_vram = (lo | (hi << 32)).saturating_sub(MOCK_MC_BASE);
        self.regs.insert(c64, MBOX_TOS_RESP_FLAG);
    }

    fn handle_psp_ring_submit(&mut self) {
        let wptr_dw = *self
            .regs
            .get(&reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_67))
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

        // Enforce amdgpu's zeroed cmd_buf_size / buf_size / buf_version convention.
        let mut status = if cmd_buf_size != 0 || hdr_size != 0 || hdr_ver != 0 {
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
                        if fw_type == GFX_FW_TYPE_SMU {
                            // Cold SMU load requires polling MP1_FIRMWARE_FLAGS via RSMU
                            // before INTERRUPTS_ENABLED asserts; C2PMSG_90 stays 0.
                            self.smu_fw_loaded = true;
                            self.smu_interrupts_ready = false;
                            self.smu_fw_ready_polls = 2;
                            self.regs
                                .insert(reg_addr(BASE_MP1, psp_r::MP1_SMN_C2PMSG_90), 0);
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
        self.write_u32_vram(fence_off, fence_val);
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
                .insert(reg_addr(BASE_GC, gc::RLC_RLCS_BOOTLOAD_STATUS), 1 << 31);
        }
    }

    fn handle_mode1_reset(&mut self) {
        self.smu_mode1_resets += 1;
        self.reset_sleep_remaining_ms = 1000;
        self.smu_fw_loaded = false;
        self.smu_interrupts_ready = false;
        self.smu_fw_ready_polls = 0;
        self.rlc_autoload_triggered = false;
        self.rlc_autoloaded = false;
        self.smu_dpm_mask = 0;
        // Wipe PCI command, BARs, and PCIe DEVCTL/LNKCTL/DEVCTL2 so omitting
        // config-space restore immediately breaks MMIO decode and invariants.
        self.pci_cfg[0x04..0x06].fill(0);
        self.pci_cfg[0x10..0x28].fill(0);
        self.pci_cfg[0x48..0x4a].fill(0);
        self.pci_cfg[0x50..0x52].fill(0);
        self.pci_cfg[0x68..0x6a].fill(0);
        self.bar0_restored_after_mode1 = false;
        if self.wedge_pci_on_mode1 {
            self.wedged_post_reset = true;
            // Hardware class/rev dword 0x08 reads all-ones on a wedged card,
            // while virtualized vendor/device ID (0x00..0x04) stays cached in VFIO.
            self.pci_cfg[0x08..0x0c].fill(0xff);
        }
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
        if !self.stall_mode1_c81 {
            self.regs
                .insert(reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_81), 0);
        }
        self.regs.insert(
            reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_35),
            MBOX_READY_FLAG,
        );
        self.regs.insert(
            reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_64),
            MBOX_READY_FLAG,
        );
        self.regs
            .insert(reg_addr(BASE_MP0, psp_r::MPASP_SMN_C2PMSG_71), 0);
        self.regs
            .insert(reg_addr(BASE_MP1, psp_r::MP1_SMN_C2PMSG_90), 0);
    }

    fn handle_smu_msg(&mut self, msg: u32) {
        let r_arg = reg_addr(BASE_MP1, psp_r::MP1_SMN_C2PMSG_82);
        let r_resp = reg_addr(BASE_MP1, psp_r::MP1_SMN_C2PMSG_90);
        if !self.smu_fw_loaded || !self.smu_interrupts_ready {
            self.regs.insert(r_resp, PPSMC_RESULT_FAILED);
            return;
        }
        let arg = *self.regs.get(&r_arg).unwrap_or(&0);
        match msg {
            PPSMC_MSG_GETSMUVERSION => {
                self.regs.insert(r_arg, 0x0068_0e00);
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
                self.vram[at as usize..at as usize + SMU_METRICS_SIZE].fill(0);
                self.write_u32_vram(
                    at + SMU_METRICS_METRICS_COUNTER as u64,
                    MOCK_METRICS_COUNTER,
                );
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            PPSMC_MSG_SETALLOWEDFEATURESMASKLOW
            | PPSMC_MSG_SETALLOWEDFEATURESMASKHIGH
            | PPSMC_MSG_RUNDCBTC
            | PPSMC_MSG_SETSOFTMINBYFREQ
            | PPSMC_MSG_SETSOFTMAXBYFREQ => {
                self.regs.insert(r_resp, PPSMC_RESULT_OK);
            }
            PPSMC_MSG_PREPAREMP1FORUNLOAD => {
                self.smu_unloaded = true;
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

    /// Act on doorbells rung through the cpu view since the last look.
    pub(super) fn sync_doorbells(&mut self) {
        for i in 0..self.doorbell_page.len() {
            // SAFETY: in bounds; queue owners write this page through a raw view.
            let now = unsafe { core::ptr::read_volatile(self.doorbell_page.as_ptr().add(i)) };
            if now != self.doorbell_seen[i] {
                self.doorbell_seen[i] = now;
                self.handle_doorbell((i * 2) as u32, now);
            }
        }
    }

    pub(super) fn handle_doorbell(&mut self, dword_index: u32, val: u64) {
        for pipe in 0..2usize {
            if self.mes_pipe_db[pipe] == dword_index && self.mes_pipe_ring[pipe] != 0 {
                self.process_mes_ring(pipe, val);
                return;
            }
        }
        if let Some(idx) = self
            .user_queues
            .iter()
            .position(|q| q.active && q.doorbell_dword == dword_index)
        {
            self.process_user_gfx_queue(idx, val);
        }
    }

    fn process_mes_ring(&mut self, pipe: usize, target_wptr: u64) {
        let ring_off = self.mes_pipe_ring[pipe];
        let ring_dw = 1024u64;
        while self.mes_pipe_rptr[pipe] < target_wptr {
            let slot_off = ring_off + (self.mes_pipe_rptr[pipe] % ring_dw) * 4;
            let hdr = self.read_u32_vram(slot_off);
            let opcode = (hdr >> 4) & 0xff;
            self.mes_opcodes.push((pipe, opcode));

            let status_off = match opcode {
                MES_SCH_API_SET_HW_RSRC => 200u64,
                MES_SCH_API_SET_HW_RSRC_1
                | MES_SCH_API_QUERY_SCHEDULER_STATUS
                | MES_SCH_API_INV_TLBS => 8,
                MES_SCH_API_ADD_QUEUE => 152,
                MES_SCH_API_REMOVE_QUEUE => 24,
                MES_SCH_API_SUSPEND => 32,
                MES_SCH_API_RESUME => 16,
                _ => 8,
            };
            let fence_mc = self.read_u64_vram(slot_off + status_off);
            let fence_val = self.read_u64_vram(slot_off + status_off + 8);
            let mut ok = true;

            match opcode {
                MES_SCH_API_SET_HW_RSRC => {
                    if self.fail_mes_set_hw_rsrc {
                        ok = false;
                    }
                    let rlc_sched = *self
                        .regs
                        .get(&reg_addr(BASE_GC, gc::RLC_CP_SCHEDULERS))
                        .unwrap_or(&0);
                    if (rlc_sched & 0x80) == 0 {
                        ok = false;
                    }
                    if pipe == 0 {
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
                    if pipe != 1 || self.fail_next_mes_inv_tlbs {
                        self.fail_next_mes_inv_tlbs = false;
                        ok = false;
                    }
                }
                MES_SCH_API_SUSPEND => self.mes_suspended = true,
                MES_SCH_API_RESUME => self.mes_suspended = false,
                MES_SCH_API_ADD_QUEUE => {
                    let qtype = self.read_u32_vram(slot_off + 112);
                    let db = self.read_u32_vram(slot_off + 72);
                    let mqd_mc = self.read_u64_vram(slot_off + 80);
                    let mqd_off = mqd_mc.saturating_sub(MOCK_MC_BASE);
                    if pipe == 1 && qtype == 3 {
                        let pq_lo = self.read_u32_vram(mqd_off + 136 * 4) as u64;
                        let pq_hi = self.read_u32_vram(mqd_off + 137 * 4) as u64;
                        self.mes_pipe_ring[0] =
                            ((pq_lo | (pq_hi << 32)) << 8).saturating_sub(MOCK_MC_BASE);
                        self.mes_pipe_db[0] = db;
                        self.mes_pipe_rptr[0] = 0;
                    } else if pipe == 0 && qtype == 0 {
                        let root_pd = self.read_u64_vram(slot_off + 8) & !0xfff;
                        let ring_lo = self.read_u32_vram(mqd_off + 136 * 4) as u64;
                        let ring_hi = self.read_u32_vram(mqd_off + 137 * 4) as u64;
                        let ring_va = (ring_lo | (ring_hi << 32)) << 8;
                        let q_dwords = self.read_u32_vram(slot_off + 120) as u64;
                        self.user_queues.push(MappedUserQueue {
                            ring_va,
                            ring_dwords: q_dwords,
                            doorbell_dword: db,
                            root_pd_vram: root_pd,
                            rptr_dw: 0,
                            active: true,
                        });
                    }
                }
                MES_SCH_API_REMOVE_QUEUE => {
                    let db = self.read_u32_vram(slot_off + 4);
                    for q in &mut self.user_queues {
                        if q.doorbell_dword == db {
                            q.active = false;
                        }
                    }
                }
                _ => {}
            }

            if fence_mc >= MOCK_MC_BASE {
                let out_off = fence_mc - MOCK_MC_BASE;
                if ok {
                    self.write_u64_vram(out_off, fence_val);
                } else {
                    // Write error code in upper 32 bits, keep low 32 bits == 0 so driver sees failure.
                    self.write_u64_vram(out_off, 0xbad0_0001u64 << 32);
                }
            }
            self.mes_pipe_rptr[pipe] += API_FRAME_SIZE_IN_DWORDS as u64;
        }
    }

    /// Walk to `va`'s vram offset, refusing a leaf lacking any `need` bit.
    fn translate_va(&self, root_pd_phys: u64, va: u64, need: u64) -> Option<u64> {
        let idx2 = (va >> 39) & 0x1ff;
        let idx1 = (va >> 30) & 0x1ff;
        let idx0 = (va >> 21) & 0x1ff;

        let root_pd_vram = root_pd_phys.checked_sub(MOCK_FB_OFFSET)?;
        let pde2 = self.read_u64_vram(root_pd_vram + idx2 * 8);
        if pde2 & AMDGPU_PTE_VALID == 0 {
            return None;
        }
        let pdb1 = (pde2 & 0x0000_ffff_ffff_f000).checked_sub(MOCK_FB_OFFSET)?;
        let pde1 = self.read_u64_vram(pdb1 + idx1 * 8);
        if pde1 & AMDGPU_PTE_VALID == 0 {
            return None;
        }
        let pdb0 = (pde1 & 0x0000_ffff_ffff_f000).checked_sub(MOCK_FB_OFFSET)?;
        let pde0 = self.read_u64_vram(pdb0 + idx0 * 8);
        if pde0 & AMDGPU_PTE_VALID == 0 || pde0 & AMDGPU_PDE_PTE_GFX12 == 0 || pde0 & need != need {
            return None;
        }
        let blk_vram = (pde0 & 0x0000_ffff_ffe0_0000).checked_sub(MOCK_FB_OFFSET)?;
        Some(blk_vram + (va & 0x001f_ffff))
    }

    fn process_user_gfx_queue(&mut self, idx: usize, target_wptr: u64) {
        let q = self.user_queues[idx];
        // The CP fetches the ring as instructions: on the card a ring mapped
        // without EXECUTABLE faulted in CPF with permission fault 0x8.
        let Some(ring_vram) = self.translate_va(q.root_pd_vram, q.ring_va, AMDGPU_PTE_EXECUTABLE)
        else {
            return;
        };
        let mask = q.ring_dwords - 1;
        let at = |i: u64| ring_vram + (i & mask) * 4;
        self.user_queues[idx].rptr_dw =
            self.exec_packets(q.root_pd_vram, &at, q.rptr_dw, target_wptr, true);
    }

    /// Run the packets in dwords `from..to` of a stream whose dword `i` sits
    /// at vram offset `at(i)`; returns where it stopped. Indirect buffers run
    /// only from the ring (`allow_ib`), one level deep.
    fn exec_packets(
        &mut self,
        root: u64,
        at: &dyn Fn(u64) -> u64,
        from: u64,
        to: u64,
        allow_ib: bool,
    ) -> u64 {
        let mut rptr = from;
        while rptr < to {
            let hdr = self.read_u32_vram(at(rptr));
            let count = ((hdr >> 16) & 0x3fff) as u64 + 1;
            let opcode = (hdr >> 8) & 0xff;
            let dw = |s: &Self, i: u64| s.read_u32_vram(at(rptr + i));
            let qw = |s: &Self, i: u64| dw(s, i) as u64 | (dw(s, i + 1) as u64) << 32;
            match opcode {
                PACKET3_WRITE_DATA if count >= 4 => {
                    let dst_va = qw(self, 2);
                    for i in 0..(count - 3) {
                        let w = dw(self, 4 + i);
                        if let Some(off) =
                            self.translate_va(root, dst_va + i * 4, AMDGPU_PTE_WRITEABLE)
                        {
                            self.write_u32_vram(off, w);
                        }
                    }
                }
                PACKET3_RELEASE_MEM if count >= 7 => {
                    let (fence_va, val) = (qw(self, 3), qw(self, 5));
                    if let Some(off) = self.translate_va(root, fence_va, AMDGPU_PTE_WRITEABLE) {
                        self.write_u64_vram(off, val);
                    }
                }
                // A gfx queue's buffer runs in the queue's vmid only if it
                // inherits it: on the card one that did not was fetched in
                // vmid 0 and faulted (AMD's gfx12 pm4 table: pfp bit 22).
                PACKET3_INDIRECT_BUFFER if count == 3 && allow_ib => {
                    let control = dw(self, 3);
                    let size = ((control & PFP_INDIRECT_BUFFER_IB_SIZE.2)
                        >> PFP_INDIRECT_BUFFER_IB_SIZE.1) as u64;
                    let inherits = control & PFP_INDIRECT_BUFFER_INHERIT_VMID.2 != 0;
                    let va = qw(self, 1);
                    if let Some(base) = self
                        .translate_va(root, va, AMDGPU_PTE_EXECUTABLE)
                        .filter(|_| inherits)
                    {
                        self.exec_packets(root, &|i| base + i * 4, 0, size, false);
                    }
                }
                // nvd.h: control, src or data, src hi, dst lo, dst hi, command | byte count.
                PACKET3_DMA_DATA if count == 6 => {
                    let control = dw(self, 1);
                    let fill = (control >> PACKET3_DMA_DATA_SRC_SEL_SHIFT) & 3 == 2;
                    let (src, dst) = (qw(self, 2), qw(self, 4));
                    let bytes = (dw(self, 6) & 0x3ff_ffff) as u64;
                    for i in (0..bytes).step_by(4) {
                        let w = if fill {
                            src as u32
                        } else {
                            match self.translate_va(root, src + i, 0) {
                                Some(off) => self.read_u32_vram(off),
                                None => continue,
                            }
                        };
                        if let Some(off) = self.translate_va(root, dst + i, AMDGPU_PTE_WRITEABLE) {
                            self.write_u32_vram(off, w);
                        }
                    }
                }
                _ => {}
            }
            rptr += 1 + count;
        }
        rptr
    }
}
