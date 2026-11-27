use super::super::discovery_defs::MP0_HWID;
use super::super::error::{Error, ErrorKind};
use super::super::fw::PspPackage;
use super::super::fw_defs::{
    PSP_FW_TYPE_PSP_DBG_DRV, PSP_FW_TYPE_PSP_INTF_DRV, PSP_FW_TYPE_PSP_IPKEYMGR_DRV,
    PSP_FW_TYPE_PSP_KDB, PSP_FW_TYPE_PSP_RAS_DRV, PSP_FW_TYPE_PSP_RL, PSP_FW_TYPE_PSP_SOC_DRV,
    PSP_FW_TYPE_PSP_SOS, PSP_FW_TYPE_PSP_SPL, PSP_FW_TYPE_PSP_SYS_DRV, PSP_FW_TYPE_PSP_TOC,
};
use super::super::gmc::v12_0::GmcConfig;
use super::super::mem::{BLOCK_SIZE, BlockAllocator, PAGE_SIZE, Page, PageCarver, VramBlock};
use super::super::nbif::v6_3_1::flush_hdp;
use super::super::platform::{LogLevel, Platform, rreg32, wreg32};
use super::super::props::{IpTable, IpVersion};
use super::super::reg::RegAt;
use super::gfx_if_defs::{
    GFX_CMD_ID_AUTOLOAD_RLC, GFX_CMD_ID_FB_FW_RESERV_ADDR, GFX_CMD_ID_FB_FW_RESERV_EXT_ADDR,
    GFX_CMD_ID_LOAD_IP_FW, GFX_CMD_ID_LOAD_TOC, GFX_CTRL_CMD_ID_DESTROY_RINGS,
    GFX_FW_TYPE_REG_LIST, MBOX_READY_FLAG, MBOX_STATUS_MASK, MBOX_TOS_READY_FLAG,
    MBOX_TOS_READY_MASK, MBOX_TOS_RESP_FLAG, MBOX_TOS_RESP_MASK, PSP_BL__LOAD_HADDRV,
    PSP_BL__LOAD_INTFDRV, PSP_BL__LOAD_IPKEYMGRDRV, PSP_BL__LOAD_KEY_DATABASE, PSP_BL__LOAD_RASDRV,
    PSP_BL__LOAD_SOCDRV, PSP_BL__LOAD_SOSDRV, PSP_BL__LOAD_SYSDRV, PSP_BL__LOAD_TOS_SPL_TABLE,
    PSP_CMD_RESP_CMD_ID, PSP_CMD_RESP_LOAD_IP_FW_ADDR_HI, PSP_CMD_RESP_LOAD_IP_FW_ADDR_LO,
    PSP_CMD_RESP_LOAD_IP_FW_SIZE, PSP_CMD_RESP_LOAD_IP_FW_TYPE, PSP_CMD_RESP_LOAD_TOC_ADDR_HI,
    PSP_CMD_RESP_LOAD_TOC_ADDR_LO, PSP_CMD_RESP_LOAD_TOC_SIZE, PSP_CMD_RESP_RESP_FW_RESERV_HI,
    PSP_CMD_RESP_RESP_FW_RESERV_LO, PSP_CMD_RESP_RESP_FW_RESERV_SIZE, PSP_CMD_RESP_RESP_STATUS,
    PSP_CMD_RESP_RESP_TMR_SIZE, PSP_CMD_RESP_SIZE, PSP_RB_FRAME_CMD_BUF_ADDR_HI,
    PSP_RB_FRAME_CMD_BUF_ADDR_LO, PSP_RB_FRAME_FENCE_ADDR_HI, PSP_RB_FRAME_FENCE_ADDR_LO,
    PSP_RB_FRAME_FENCE_VALUE, PSP_RB_FRAME_SIZE, PSP_RING_TYPE__KM,
};
use super::v14_0_regs::{
    MPASP_SMN_C2PMSG_33, MPASP_SMN_C2PMSG_35, MPASP_SMN_C2PMSG_36, MPASP_SMN_C2PMSG_64,
    MPASP_SMN_C2PMSG_67, MPASP_SMN_C2PMSG_69, MPASP_SMN_C2PMSG_70, MPASP_SMN_C2PMSG_71,
    MPASP_SMN_C2PMSG_81,
};

/// Driver-chosen KM ring size (1 page = 64 frames of 64 bytes).
const PSP_RING_SIZE: u32 = PAGE_SIZE as u32;
/// Minimum sOS versions supporting `GFX_CMD_ID_FB_FW_RESERV[_EXT]_ADDR` (`amdgpu_psp.c:1077-1090`).
const MIN_SOS_VER_FW_RESERV_14_0_2: u32 = 0x003b_0e0d;
const MIN_SOS_VER_FW_RESERV_14_0_3: u32 = 0x003a_0e14;

#[derive(Debug, Clone, Copy)]
pub(crate) struct PspContext {
    /// 2 MiB VRAM staging block (naturally 1 MiB aligned for `C2PMSG_36 >> 20`).
    fw_pri_block: VramBlock,
    ring_vram_offset: Page,
    cmd_vram_offset: Page,
    fence_vram_offset: Page,
    fence_seq: u32,
}

/// Firmware VRAM reservation reported by `GFX_CMD_ID_FB_FW_RESERV[_EXT]_ADDR`.
///
/// Both addresses returned by PSP are VRAM byte offsets (`amdgpu_psp.c:1100`).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FwReserveRegion {
    pub vram_offset: u64,
    pub size: u64,
}

/// Returns true if PSP secure OS is already alive (`MPASP_SMN_C2PMSG_81 != 0`).
pub(crate) fn is_sos_alive<P: Platform>(p: &P, ips: &IpTable) -> Result<bool, Error> {
    let reg = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_81)?;
    Ok(rreg32(p, reg) != 0)
}

pub(crate) fn dump_regs<P: Platform>(p: &P, ips: &IpTable) {
    let rd = |reg| {
        ips.reg_offset(MP0_HWID, reg)
            .map(|r| rreg32(p, r))
            .unwrap_or(0xffff_ffff)
    };
    p.log(
        LogLevel::Error,
        format_args!(
            "psp dump: C2PMSG_33=0x{:08x} C2PMSG_35=0x{:08x} C2PMSG_36=0x{:08x} C2PMSG_64=0x{:08x} C2PMSG_67=0x{:08x} C2PMSG_71=0x{:08x} C2PMSG_81=0x{:08x}",
            rd(MPASP_SMN_C2PMSG_33),
            rd(MPASP_SMN_C2PMSG_35),
            rd(MPASP_SMN_C2PMSG_36),
            rd(MPASP_SMN_C2PMSG_64),
            rd(MPASP_SMN_C2PMSG_67),
            rd(MPASP_SMN_C2PMSG_71),
            rd(MPASP_SMN_C2PMSG_81),
        ),
    );
}

impl PspContext {
    pub(crate) fn start<P: Platform>(
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        sos_blob: &[u8],
        pkg: &PspPackage,
    ) -> Result<(Self, Option<[FwReserveRegion; 2]>), Error> {
        let mut ctx = Self::alloc(p, vram, carver)?;
        match ctx.start_inner(p, ips, gmc, sos_blob, pkg) {
            Ok(reserves) => Ok((ctx, reserves)),
            Err(e) => {
                dump_regs(p, ips);
                ctx.free(vram, carver);
                Err(e)
            }
        }
    }

    fn alloc<P: Platform>(
        p: &P,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
    ) -> Result<Self, Error> {
        let fw_pri_block = vram.alloc_block()?;
        let ring_vram_offset = carver.alloc_page(vram)?;
        let cmd_vram_offset = carver.alloc_page(vram)?;
        let fence_vram_offset = carver.alloc_page(vram)?;

        p.vram_zero(ring_vram_offset.at(0), PAGE_SIZE as usize);
        p.vram_zero(cmd_vram_offset.at(0), PAGE_SIZE as usize);
        p.vram_zero(fence_vram_offset.at(0), PAGE_SIZE as usize);

        Ok(Self {
            fw_pri_block,
            ring_vram_offset,
            cmd_vram_offset,
            fence_vram_offset,
            fence_seq: 0,
        })
    }

    fn start_inner<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        sos_blob: &[u8],
        pkg: &PspPackage,
    ) -> Result<Option<[FwReserveRegion; 2]>, Error> {
        if !is_sos_alive(p, ips)? {
            self.boot_sos_chain(p, ips, gmc, sos_blob, pkg)?;
        }
        self.create_km_ring(p, ips, gmc)?;
        let reserves = self.query_fw_reserves(p, ips, gmc, sos_blob, pkg)?;
        if let Some(toc) = pkg.entry_bytes(sos_blob, PSP_FW_TYPE_PSP_TOC)? {
            self.load_toc(p, ips, gmc, toc)?;
        }
        Ok(reserves)
    }

    pub(crate) fn load_ip_fw<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        fw_type: u32,
        bytes: &[u8],
    ) -> Result<(), Error> {
        if bytes.is_empty() || bytes.len() > BLOCK_SIZE as usize {
            return Err(ErrorKind::InvalidArgument
                .at("ip firmware size", fw_type, bytes.len())
                .want(BLOCK_SIZE));
        }
        p.vram_write_bytes(self.fw_pri_block.at(0), bytes);
        flush_hdp(p, ips)?;

        let mc = gmc.vram_to_mc(self.fw_pri_block.offset());
        self.prepare_cmd(p, GFX_CMD_ID_LOAD_IP_FW);
        p.vram_write32(
            self.cmd_vram_offset.at(PSP_CMD_RESP_LOAD_IP_FW_ADDR_LO),
            mc as u32,
        );
        p.vram_write32(
            self.cmd_vram_offset.at(PSP_CMD_RESP_LOAD_IP_FW_ADDR_HI),
            (mc >> 32) as u32,
        );
        p.vram_write32(
            self.cmd_vram_offset.at(PSP_CMD_RESP_LOAD_IP_FW_SIZE),
            bytes.len() as u32,
        );
        p.vram_write32(
            self.cmd_vram_offset.at(PSP_CMD_RESP_LOAD_IP_FW_TYPE),
            fw_type,
        );

        self.submit_cmd(p, ips, gmc)
    }

    pub(crate) fn autoload_rlc<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
    ) -> Result<(), Error> {
        self.prepare_cmd(p, GFX_CMD_ID_AUTOLOAD_RLC);
        self.submit_cmd(p, ips, gmc)
    }

    /// Load the PSP register list (`RL`) after RLC autoload (`amdgpu_psp.c:3627`).
    pub(crate) fn load_reg_list<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        sos_blob: &[u8],
        pkg: &PspPackage,
    ) -> Result<(), Error> {
        if let Some(rl) = pkg.entry_bytes(sos_blob, PSP_FW_TYPE_PSP_RL)? {
            self.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_REG_LIST, rl)?;
        }
        Ok(())
    }

    pub(crate) fn shutdown<P: Platform>(
        self,
        p: &P,
        ips: &IpTable,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
    ) -> Result<(), Error> {
        let c64 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_64)?;
        wreg32(p, c64, GFX_CTRL_CMD_ID_DESTROY_RINGS);
        p.sleep_ms(20);
        let res = wait_mbox_ok(
            p,
            "psp destroy ring",
            c64,
            MBOX_TOS_RESP_FLAG,
            MBOX_TOS_RESP_MASK,
        );
        self.free(vram, carver);
        res
    }

    pub(crate) fn free(self, vram: &mut BlockAllocator, carver: &mut PageCarver) {
        carver.free_page(vram, self.fence_vram_offset);
        carver.free_page(vram, self.cmd_vram_offset);
        carver.free_page(vram, self.ring_vram_offset);
        vram.free_block(self.fw_pri_block);
    }

    fn boot_sos_chain<P: Platform>(
        &self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        sos_blob: &[u8],
        pkg: &PspPackage,
    ) -> Result<(), Error> {
        // Exact PSP 14.0.x load order from amdgpu_psp.c:psp_hw_start.
        const STAGES: [(u32, u32); 8] = [
            (PSP_FW_TYPE_PSP_KDB, PSP_BL__LOAD_KEY_DATABASE),
            (PSP_FW_TYPE_PSP_SPL, PSP_BL__LOAD_TOS_SPL_TABLE),
            (PSP_FW_TYPE_PSP_SYS_DRV, PSP_BL__LOAD_SYSDRV),
            (PSP_FW_TYPE_PSP_SOC_DRV, PSP_BL__LOAD_SOCDRV),
            (PSP_FW_TYPE_PSP_INTF_DRV, PSP_BL__LOAD_INTFDRV),
            (PSP_FW_TYPE_PSP_DBG_DRV, PSP_BL__LOAD_HADDRV),
            (PSP_FW_TYPE_PSP_RAS_DRV, PSP_BL__LOAD_RASDRV),
            (PSP_FW_TYPE_PSP_IPKEYMGR_DRV, PSP_BL__LOAD_IPKEYMGRDRV),
        ];

        for &(fw_type, bl_cmd) in &STAGES {
            if let Some(bytes) = pkg.entry_bytes(sos_blob, fw_type)? {
                self.bootloader_load(p, ips, gmc, bytes, bl_cmd)?;
            }
        }

        let sos = pkg.entry_bytes(sos_blob, PSP_FW_TYPE_PSP_SOS)?.ok_or(
            ErrorKind::FirmwareMalformed.at("sos entry in psp package", 0u8, PSP_FW_TYPE_PSP_SOS),
        )?;
        self.bootloader_load_sos(p, ips, gmc, sos)
    }

    fn bootloader_load<P: Platform>(
        &self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        bytes: &[u8],
        bl_cmd: u32,
    ) -> Result<(), Error> {
        let c35 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_35)?;
        let c36 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_36)?;

        wait_mbox_ok(
            p,
            "psp bootloader ready",
            c35,
            MBOX_READY_FLAG,
            MBOX_READY_FLAG,
        )?;
        p.vram_write_bytes(self.fw_pri_block.at(0), bytes);
        flush_hdp(p, ips)?;

        let mc_mb = (gmc.vram_to_mc(self.fw_pri_block.offset()) >> 20) as u32;
        wreg32(p, c36, mc_mb);
        wreg32(p, c35, bl_cmd);
        // Check both READY bit and zero status in low 16 bits (`MBOX_STATUS_MASK`).
        wait_mbox_ok(
            p,
            "psp bootloader component status",
            c35,
            MBOX_READY_FLAG,
            MBOX_READY_FLAG | MBOX_STATUS_MASK,
        )
    }

    fn bootloader_load_sos<P: Platform>(
        &self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        sos: &[u8],
    ) -> Result<(), Error> {
        let c35 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_35)?;
        let c36 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_36)?;
        let c81 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_81)?;

        wait_mbox_ok(
            p,
            "psp bootloader ready",
            c35,
            MBOX_READY_FLAG,
            MBOX_READY_FLAG,
        )?;
        p.vram_write_bytes(self.fw_pri_block.at(0), sos);
        flush_hdp(p, ips)?;

        let before = rreg32(p, c81);
        let mc_mb = (gmc.vram_to_mc(self.fw_pri_block.offset()) >> 20) as u32;
        wreg32(p, c36, mc_mb);
        wreg32(p, c35, PSP_BL__LOAD_SOSDRV);
        p.sleep_ms(20);

        for _ in 0..5000 {
            let bl = rreg32(p, c35);
            if (bl & MBOX_READY_FLAG) != 0 && (bl & MBOX_STATUS_MASK) != 0 {
                return Err(ErrorKind::PspFailed.at("psp sos load status (C2PMSG_35)", c35, bl));
            }
            let now = rreg32(p, c81);
            if now != before && now != 0 {
                return Ok(());
            }
            p.sleep_ms(1);
        }
        Err(ErrorKind::PspTimeout.at("psp sOS alive after load (C2PMSG_81)", c81, rreg32(p, c81)))
    }

    fn create_km_ring<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
    ) -> Result<(), Error> {
        let c64 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_64)?;
        let c69 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_69)?;
        let c70 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_70)?;
        let c71 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_71)?;

        // If an earlier KM ring was left active on sOS, destroy it before re-creating.
        if rreg32(p, c71) != 0 {
            wreg32(p, c64, GFX_CTRL_CMD_ID_DESTROY_RINGS);
            p.sleep_ms(20);
            wait_mbox_ok(
                p,
                "psp destroy stale ring",
                c64,
                MBOX_TOS_RESP_FLAG,
                MBOX_TOS_RESP_MASK,
            )?;
        }

        wait_mbox_ok(
            p,
            "psp sOS ready for ring",
            c64,
            MBOX_TOS_READY_FLAG,
            MBOX_TOS_READY_MASK,
        )?;
        let ring_mc = gmc.vram_to_mc(self.ring_vram_offset.offset());
        wreg32(p, c69, ring_mc as u32);
        wreg32(p, c70, (ring_mc >> 32) as u32);
        wreg32(p, c71, PSP_RING_SIZE);
        wreg32(p, c64, PSP_RING_TYPE__KM << 16);
        p.sleep_ms(20);

        wait_mbox_ok(
            p,
            "psp km ring create",
            c64,
            MBOX_TOS_RESP_FLAG,
            MBOX_TOS_RESP_MASK,
        )
    }

    /// The vram the firmware keeps for itself, where it can say: `None` from
    /// a secure os older than the query (`amdgpu_psp.c:1077-1090`). A query
    /// that fails ends bring-up, as it does in `psp_hw_start`: going on
    /// would hand the firmware's memory out.
    fn query_fw_reserves<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        sos_blob: &[u8],
        pkg: &PspPackage,
    ) -> Result<Option<[FwReserveRegion; 2]>, Error> {
        let sos_ver = pkg
            .find(sos_blob, PSP_FW_TYPE_PSP_SOS)
            .ok()
            .flatten()
            .map(|e| e.fw_version)
            .unwrap_or(pkg.common.ucode_version);
        let supported = match ips.version(MP0_HWID, 0) {
            Some(IpVersion {
                major: 14,
                minor: 0,
                revision: 2,
            }) => sos_ver >= MIN_SOS_VER_FW_RESERV_14_0_2,
            Some(IpVersion {
                major: 14,
                minor: 0,
                revision: 3,
            }) => sos_ver >= MIN_SOS_VER_FW_RESERV_14_0_3,
            _ => false,
        };
        if !supported {
            return Ok(None);
        }
        Ok(Some([
            self.query_one_fw_reserve(p, ips, gmc, GFX_CMD_ID_FB_FW_RESERV_ADDR)?,
            self.query_one_fw_reserve(p, ips, gmc, GFX_CMD_ID_FB_FW_RESERV_EXT_ADDR)?,
        ]))
    }

    fn query_one_fw_reserve<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        cmd_id: u32,
    ) -> Result<FwReserveRegion, Error> {
        self.prepare_cmd(p, cmd_id);
        self.submit_cmd(p, ips, gmc)?;

        let hi = p.vram_read32(self.cmd_vram_offset.at(PSP_CMD_RESP_RESP_FW_RESERV_HI)) as u64;
        let lo = p.vram_read32(self.cmd_vram_offset.at(PSP_CMD_RESP_RESP_FW_RESERV_LO)) as u64;
        let size = p.vram_read32(self.cmd_vram_offset.at(PSP_CMD_RESP_RESP_FW_RESERV_SIZE)) as u64;
        // PSP returns a VRAM byte offset directly (NOT an MC address).
        let vram_offset = lo | (hi << 32);
        if size == 0 || vram_offset.saturating_add(size) > gmc.vram_size {
            return Err(ErrorKind::PspFailed
                .at(
                    "firmware reservation end within vram",
                    vram_offset,
                    vram_offset.saturating_add(size),
                )
                .want(gmc.vram_size));
        }
        Ok(FwReserveRegion { vram_offset, size })
    }

    fn load_toc<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        toc: &[u8],
    ) -> Result<u32, Error> {
        p.vram_write_bytes(self.fw_pri_block.at(0), toc);
        flush_hdp(p, ips)?;

        let mc = gmc.vram_to_mc(self.fw_pri_block.offset());
        self.prepare_cmd(p, GFX_CMD_ID_LOAD_TOC);
        p.vram_write32(
            self.cmd_vram_offset.at(PSP_CMD_RESP_LOAD_TOC_ADDR_LO),
            mc as u32,
        );
        p.vram_write32(
            self.cmd_vram_offset.at(PSP_CMD_RESP_LOAD_TOC_ADDR_HI),
            (mc >> 32) as u32,
        );
        p.vram_write32(
            self.cmd_vram_offset.at(PSP_CMD_RESP_LOAD_TOC_SIZE),
            toc.len() as u32,
        );
        self.submit_cmd(p, ips, gmc)?;

        Ok(p.vram_read32(self.cmd_vram_offset.at(PSP_CMD_RESP_RESP_TMR_SIZE)))
    }

    fn prepare_cmd<P: Platform>(&self, p: &P, cmd_id: u32) {
        // Leave `buf_size` and `buf_version` at 0, matching `amdgpu_psp.c:851-860`.
        p.vram_zero(self.cmd_vram_offset.at(0), PSP_CMD_RESP_SIZE as usize);
        p.vram_write32(self.cmd_vram_offset.at(PSP_CMD_RESP_CMD_ID), cmd_id);
    }

    fn submit_cmd<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
    ) -> Result<(), Error> {
        let c67 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_67)?;
        let ring_size_dw = PSP_RING_SIZE / 4;
        let frame_dw = (PSP_RB_FRAME_SIZE as u32) / 4;
        let cur_wptr = rreg32(p, c67);
        let slot_idx = (cur_wptr % ring_size_dw) / frame_dw;
        let frame = (slot_idx as u64) * PSP_RB_FRAME_SIZE;

        self.fence_seq = self.fence_seq.wrapping_add(1);
        let seq = self.fence_seq;

        let cmd_mc = gmc.vram_to_mc(self.cmd_vram_offset.offset());
        let fence_mc = gmc.vram_to_mc(self.fence_vram_offset.offset());

        // Leave `cmd_buf_size` at 0, matching `amdgpu_psp.c:3955-3965`.
        p.vram_zero(self.ring_vram_offset.at(frame), PSP_RB_FRAME_SIZE as usize);
        p.vram_write32(
            self.ring_vram_offset
                .at(frame + PSP_RB_FRAME_CMD_BUF_ADDR_LO),
            cmd_mc as u32,
        );
        p.vram_write32(
            self.ring_vram_offset
                .at(frame + PSP_RB_FRAME_CMD_BUF_ADDR_HI),
            (cmd_mc >> 32) as u32,
        );
        p.vram_write32(
            self.ring_vram_offset.at(frame + PSP_RB_FRAME_FENCE_ADDR_LO),
            fence_mc as u32,
        );
        p.vram_write32(
            self.ring_vram_offset.at(frame + PSP_RB_FRAME_FENCE_ADDR_HI),
            (fence_mc >> 32) as u32,
        );
        p.vram_write32(
            self.ring_vram_offset.at(frame + PSP_RB_FRAME_FENCE_VALUE),
            seq,
        );
        flush_hdp(p, ips)?;

        let next_wptr = (cur_wptr + frame_dw) % ring_size_dw;
        wreg32(p, c67, next_wptr);

        let cmd_id = p.vram_read32(self.cmd_vram_offset.at(PSP_CMD_RESP_CMD_ID));
        let mut fence = 0;
        for _ in 0..20_000 {
            fence = p.vram_read32(self.fence_vram_offset.at(0));
            if fence == seq {
                break;
            }
            p.delay_us(100);
        }
        if fence != seq {
            return Err(ErrorKind::PspTimeout
                .at("psp fence for command", cmd_id, fence)
                .want(seq));
        }

        let status = p.vram_read32(self.cmd_vram_offset.at(PSP_CMD_RESP_RESP_STATUS));
        if status != 0 {
            return Err(ErrorKind::PspFailed
                .at("psp status for command", cmd_id, status)
                .want(0u8));
        }
        Ok(())
    }
}

fn wait_mbox_ok<P: Platform>(
    p: &P,
    what: &'static str,
    reg: RegAt,
    ready_flag: u32,
    mask: u32,
) -> Result<(), Error> {
    let status_mask = mask & !ready_flag;
    let mut val = 0;
    for _ in 0..5000 {
        val = rreg32(p, reg);
        if (val & ready_flag) == ready_flag {
            return if val & status_mask == 0 {
                Ok(())
            } else {
                Err(ErrorKind::PspFailed.at(what, reg, val))
            };
        }
        p.sleep_ms(1);
    }
    Err(ErrorKind::PspTimeout.at(what, reg, val).want(ready_flag))
}
