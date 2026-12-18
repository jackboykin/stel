use core::marker::PhantomData;

use super::super::discovery_defs::MP0_HWID;
use super::super::error::{Error, ErrorKind};
use super::super::fw::PspPackage;
use super::super::fw_defs::{
    PSP_FW_TYPE_PSP_DBG_DRV, PSP_FW_TYPE_PSP_INTF_DRV, PSP_FW_TYPE_PSP_IPKEYMGR_DRV,
    PSP_FW_TYPE_PSP_KDB, PSP_FW_TYPE_PSP_RAS_DRV, PSP_FW_TYPE_PSP_RL, PSP_FW_TYPE_PSP_SOC_DRV,
    PSP_FW_TYPE_PSP_SOS, PSP_FW_TYPE_PSP_SPL, PSP_FW_TYPE_PSP_SYS_DRV, PSP_FW_TYPE_PSP_TOC,
};
use super::super::gmc::v12_0::GmcConfig;
use super::super::ledger::Wait;
use super::super::mem::{BLOCK_SIZE, PAGE_SIZE, Page, VramBlock};
use super::super::nbif::v6_3_1::flush_hdp;
use super::super::platform::{Backoff, Platform, Step, rreg32, wreg32};
use super::super::props::{IpTable, IpVersion};
use super::super::reg::RegAt;
use super::super::state::{At, Block, Shown, shown};
use super::super::step;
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

#[derive(Debug)]
struct Allocated;

#[derive(Debug)]
struct SosReady;

#[derive(Debug)]
pub(crate) struct Ready;

pub(crate) const PAGES: usize = 3;

#[derive(Debug, Clone, Copy)]
pub(crate) struct PspBacking {
    pub fw_pri: VramBlock,
    pub ring: Page,
    pub cmd: Page,
    pub fence: Page,
}

#[derive(Debug)]
pub(crate) struct PspContext<S = Ready> {
    /// 2 MiB VRAM staging block (naturally 1 MiB aligned for `C2PMSG_36 >> 20`).
    fw_pri_block: VramBlock,
    ring_vram_offset: Page,
    cmd_vram_offset: Page,
    fence_vram_offset: Page,
    fence_seq: u32,
    _state: PhantomData<S>,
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

pub(crate) const SHOWN: Block = Block::new(
    "psp",
    &[
        shown!(MP0_HWID, MPASP_SMN_C2PMSG_33),
        shown!(MP0_HWID, MPASP_SMN_C2PMSG_35),
        shown!(MP0_HWID, MPASP_SMN_C2PMSG_36),
        shown!(MP0_HWID, MPASP_SMN_C2PMSG_64),
        shown!(MP0_HWID, MPASP_SMN_C2PMSG_67),
        shown!(MP0_HWID, MPASP_SMN_C2PMSG_71),
        shown!(MP0_HWID, MPASP_SMN_C2PMSG_81),
    ],
);

impl<S> PspContext<S> {
    fn stage<P: Platform>(
        &self,
        p: &P,
        what: &'static str,
        at: u32,
        bytes: &[u8],
    ) -> Result<(), Error> {
        if bytes.is_empty() || bytes.len() > BLOCK_SIZE as usize {
            return Err(ErrorKind::InvalidArgument
                .at(what, at, bytes.len())
                .want(BLOCK_SIZE));
        }
        p.vram_write_bytes(self.fw_pri_block.at(0), bytes);
        Ok(())
    }

    fn from_backing(backing: PspBacking, fence_seq: u32) -> Self {
        Self {
            fw_pri_block: backing.fw_pri,
            ring_vram_offset: backing.ring,
            cmd_vram_offset: backing.cmd,
            fence_vram_offset: backing.fence,
            fence_seq,
            _state: PhantomData,
        }
    }

    fn into_state<Next>(self) -> PspContext<Next> {
        PspContext {
            fw_pri_block: self.fw_pri_block,
            ring_vram_offset: self.ring_vram_offset,
            cmd_vram_offset: self.cmd_vram_offset,
            fence_vram_offset: self.fence_vram_offset,
            fence_seq: self.fence_seq,
            _state: PhantomData,
        }
    }
}

impl PspContext<Allocated> {
    fn new<P: Platform>(p: &P, backing: PspBacking) -> Self {
        let pages: [Page; PAGES] = [backing.ring, backing.cmd, backing.fence];
        for page in pages {
            p.vram_zero(page.at(0), PAGE_SIZE as usize);
        }
        Self::from_backing(backing, 0)
    }

    async fn boot_sos_if_needed<P: Platform>(
        self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        sos_blob: &[u8],
        pkg: &PspPackage,
    ) -> Result<PspContext<SosReady>, Error> {
        if !is_sos_alive(p, ips)? {
            self.boot_sos_chain(p, ips, gmc, sos_blob, pkg).await?;
        }
        Ok(self.into_state())
    }

    async fn boot_sos_chain<P: Platform>(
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
                self.bootloader_load(p, ips, gmc, bytes, bl_cmd).await?;
            }
        }

        let sos = pkg.entry_bytes(sos_blob, PSP_FW_TYPE_PSP_SOS)?.ok_or(
            ErrorKind::FirmwareMalformed.at("sos entry in psp package", 0u8, PSP_FW_TYPE_PSP_SOS),
        )?;
        self.bootloader_load_sos(p, ips, gmc, sos).await
    }

    async fn bootloader_load<P: Platform>(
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
        )
        .await?;
        self.stage(p, "bootloader stage size", bl_cmd, bytes)?;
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
        .await
    }

    async fn bootloader_load_sos<P: Platform>(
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
        )
        .await?;
        self.stage(p, "sos size", PSP_BL__LOAD_SOSDRV, sos)?;
        flush_hdp(p, ips)?;

        let before = rreg32(p, c81);
        let mc_mb = (gmc.vram_to_mc(self.fw_pri_block.offset()) >> 20) as u32;
        wreg32(p, c36, mc_mb);
        wreg32(p, c35, PSP_BL__LOAD_SOSDRV);
        step::pause_us(p, 20 * 1000).await;

        let read = || (rreg32(p, c35), rreg32(p, c81));
        let failed = |bl: u32| (bl & MBOX_READY_FLAG) != 0 && (bl & MBOX_STATUS_MASK) != 0;
        let alive = |now: u32| now != before && now != 0;
        match step::until(p, Wait::PspBoot, (1000, 5_000_000), read, |(bl, now)| {
            failed(bl) || alive(now)
        })
        .await
        {
            Ok((bl, _)) if failed(bl) => {
                Err(ErrorKind::PspFailed.at("psp sos load status (C2PMSG_35)", c35, bl))
            }
            Ok(_) => Ok(()),
            Err((_, now)) => {
                Err(ErrorKind::PspTimeout.at("psp sOS alive after load (C2PMSG_81)", c81, now))
            }
        }
    }
}

impl PspContext<SosReady> {
    async fn create_km_ring<P: Platform>(
        self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
    ) -> Result<PspContext<Ready>, Error> {
        let c64 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_64)?;
        let c69 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_69)?;
        let c70 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_70)?;
        let c71 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_71)?;

        // If an earlier KM ring was left active on sOS, destroy it before re-creating.
        if rreg32(p, c71) != 0 {
            wreg32(p, c64, GFX_CTRL_CMD_ID_DESTROY_RINGS);
            step::pause_us(p, 20 * 1000).await;
            wait_mbox_ok(
                p,
                "psp destroy stale ring",
                c64,
                MBOX_TOS_RESP_FLAG,
                MBOX_TOS_RESP_MASK,
            )
            .await?;
        }

        wait_mbox_ok(
            p,
            "psp sOS ready for ring",
            c64,
            MBOX_TOS_READY_FLAG,
            MBOX_TOS_READY_MASK,
        )
        .await?;
        let ring_mc = gmc.vram_to_mc(self.ring_vram_offset.offset());
        wreg32(p, c69, ring_mc as u32);
        wreg32(p, c70, (ring_mc >> 32) as u32);
        wreg32(p, c71, PSP_RING_SIZE);
        wreg32(p, c64, PSP_RING_TYPE__KM << 16);
        step::pause_us(p, 20 * 1000).await;

        wait_mbox_ok(
            p,
            "psp km ring create",
            c64,
            MBOX_TOS_RESP_FLAG,
            MBOX_TOS_RESP_MASK,
        )
        .await?;
        Ok(self.into_state())
    }
}

impl PspContext<Ready> {
    pub(crate) fn adopt<P: Platform>(
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        backing: PspBacking,
    ) -> Result<Option<Self>, Error> {
        let ring_mc = gmc.vram_to_mc(backing.ring.offset());
        let lo = rreg32(p, ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_69)?);
        let hi = rreg32(p, ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_70)?);
        let size = rreg32(p, ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_71)?);
        if lo != ring_mc as u32 || hi != (ring_mc >> 32) as u32 || size != PSP_RING_SIZE {
            return Ok(None);
        }
        Ok(Some(Self::from_backing(
            backing,
            p.vram_read32(backing.fence.at(0)),
        )))
    }

    pub(crate) async fn start<P: Platform>(
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        backing: PspBacking,
        sos_blob: &[u8],
        pkg: &PspPackage,
    ) -> Result<(Self, Option<[FwReserveRegion; 2]>), Error> {
        let mut ctx = PspContext::<Allocated>::new(p, backing)
            .boot_sos_if_needed(p, ips, gmc, sos_blob, pkg)
            .await?
            .create_km_ring(p, ips, gmc)
            .await?;
        let reserves = ctx
            .query_fw_reserves_for_ver(p, ips, gmc, Self::sos_fw_version(pkg, sos_blob))
            .await?;
        if let Some(toc) = pkg.entry_bytes(sos_blob, PSP_FW_TYPE_PSP_TOC)? {
            ctx.load_toc(p, ips, gmc, toc).await?;
        }
        Ok((ctx, reserves))
    }

    pub(crate) async fn load_ip_fw<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        fw_type: u32,
        bytes: &[u8],
    ) -> Result<(), Error> {
        self.prepare_ip_fw(p, gmc, fw_type, bytes)?;
        self.submit_cmd(p, ips, gmc).await
    }

    pub(crate) fn issue_ip_fw(
        mut self,
        p: &impl Platform,
        ips: &IpTable,
        gmc: &GmcConfig,
        fw_type: u32,
        bytes: &[u8],
    ) -> Result<Pending, (Self, Error)> {
        let issued = self
            .prepare_ip_fw(p, gmc, fw_type, bytes)
            .and_then(|()| self.issue_cmd(p, ips, gmc));
        match issued {
            Ok(command) => Ok(Pending { psp: self, command }),
            Err(e) => Err((self, e)),
        }
    }

    fn prepare_ip_fw(
        &self,
        p: &impl Platform,
        gmc: &GmcConfig,
        fw_type: u32,
        bytes: &[u8],
    ) -> Result<(), Error> {
        self.stage(p, "ip firmware size", fw_type, bytes)?;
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
        Ok(())
    }

    pub(crate) async fn autoload_rlc<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
    ) -> Result<(), Error> {
        self.prepare_cmd(p, GFX_CMD_ID_AUTOLOAD_RLC);
        self.submit_cmd(p, ips, gmc).await
    }

    /// Load the PSP register list (`RL`) after RLC autoload (`amdgpu_psp.c:3627`).
    pub(crate) async fn load_reg_list<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        sos_blob: &[u8],
        pkg: &PspPackage,
    ) -> Result<(), Error> {
        if let Some(rl) = pkg.entry_bytes(sos_blob, PSP_FW_TYPE_PSP_RL)? {
            self.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_REG_LIST, rl)
                .await?;
        }
        Ok(())
    }

    pub(crate) fn sos_fw_version(pkg: &PspPackage, sos_blob: &[u8]) -> u32 {
        pkg.find(sos_blob, PSP_FW_TYPE_PSP_SOS)
            .ok()
            .flatten()
            .map(|e| e.fw_version)
            .unwrap_or(pkg.common.ucode_version)
    }

    /// The vram the firmware keeps for itself, where it can say: `None` from
    /// a secure os older than the query (`amdgpu_psp.c:1077-1090`). A query
    /// that fails ends bring-up, as it does in `psp_hw_start`: going on
    /// would hand the firmware's memory out.
    pub(crate) async fn query_fw_reserves_for_ver<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        sos_ver: u32,
    ) -> Result<Option<[FwReserveRegion; 2]>, Error> {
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
            self.query_one_fw_reserve(p, ips, gmc, GFX_CMD_ID_FB_FW_RESERV_ADDR)
                .await?,
            self.query_one_fw_reserve(p, ips, gmc, GFX_CMD_ID_FB_FW_RESERV_EXT_ADDR)
                .await?,
        ]))
    }

    async fn query_one_fw_reserve<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        cmd_id: u32,
    ) -> Result<FwReserveRegion, Error> {
        self.prepare_cmd(p, cmd_id);
        self.submit_cmd(p, ips, gmc).await?;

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

    async fn load_toc<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        toc: &[u8],
    ) -> Result<u32, Error> {
        self.stage(p, "toc size", PSP_FW_TYPE_PSP_TOC, toc)?;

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
        self.submit_cmd(p, ips, gmc).await?;

        Ok(p.vram_read32(self.cmd_vram_offset.at(PSP_CMD_RESP_RESP_TMR_SIZE)))
    }

    fn prepare_cmd<P: Platform>(&self, p: &P, cmd_id: u32) {
        // Leave `buf_size` and `buf_version` at 0, matching `amdgpu_psp.c:851-860`.
        p.vram_zero(self.cmd_vram_offset.at(0), PSP_CMD_RESP_SIZE as usize);
        p.vram_write32(self.cmd_vram_offset.at(PSP_CMD_RESP_CMD_ID), cmd_id);
    }

    async fn submit_cmd<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
    ) -> Result<(), Error> {
        let mut command = self.issue_cmd(p, ips, gmc)?;
        loop {
            match command.try_complete(p, self) {
                Step::Ready(r) => break r,
                Step::RetryAt(at) => step::rest(p, at).await,
            }
        }
    }

    fn issue_cmd<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
    ) -> Result<Command, Error> {
        let c67 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_67)?;
        let ring_size_dw = PSP_RING_SIZE / 4;
        let frame_dw = (PSP_RB_FRAME_SIZE as u32) / 4;
        // Where the card says its ring's writes end, taken into the ring:
        // a card that has gone says all ones.
        let cur_wptr = rreg32(p, c67) % ring_size_dw;
        let frame = u64::from(cur_wptr / frame_dw) * PSP_RB_FRAME_SIZE;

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
        Ok(Command {
            cmd_id,
            poll: Backoff::new(p, Wait::PspFence, (100, 2_000_000)),
        })
    }
}

pub(crate) struct Pending {
    psp: PspContext,
    command: Command,
}

pub(crate) enum Completion {
    RetryAt(u64, Pending),
    Done(PspContext, Result<(), Error>),
}

impl Pending {
    pub(crate) fn try_complete(mut self, p: &impl Platform) -> Result<Completion, Error> {
        match self.command.try_complete(p, &self.psp) {
            Step::RetryAt(at) => Ok(Completion::RetryAt(at, self)),
            Step::Ready(Err(e)) if e.kind == ErrorKind::PspTimeout => Err(e),
            Step::Ready(status) => Ok(Completion::Done(self.psp, status)),
        }
    }
}

struct Command {
    cmd_id: u32,
    poll: Backoff,
}

impl Command {
    fn try_complete(&mut self, p: &impl Platform, psp: &PspContext) -> Step<Result<(), Error>> {
        let read = || p.vram_read32(psp.fence_vram_offset.at(0));
        match self.poll.probe(p, read, |fence| fence == psp.fence_seq) {
            Step::RetryAt(at) => Step::RetryAt(at),
            Step::Ready(Err(fence)) => Step::Ready(Err(ErrorKind::PspTimeout
                .at("psp fence for command", self.cmd_id, fence)
                .want(psp.fence_seq))),
            Step::Ready(Ok(_)) => {
                let status = p.vram_read32(psp.cmd_vram_offset.at(PSP_CMD_RESP_RESP_STATUS));
                Step::Ready(if status == 0 {
                    Ok(())
                } else {
                    Err(ErrorKind::PspFailed
                        .at("psp status for command", self.cmd_id, status)
                        .want(0u8))
                })
            }
        }
    }
}

async fn wait_mbox_ok<P: Platform>(
    p: &P,
    what: &'static str,
    reg: RegAt,
    ready_flag: u32,
    mask: u32,
) -> Result<(), Error> {
    let status_mask = mask & !ready_flag;
    let read = || rreg32(p, reg);
    match step::until(p, Wait::PspBoot, (1000, 5_000_000), read, |val| {
        (val & ready_flag) == ready_flag
    })
    .await
    {
        Ok(val) if val & status_mask == 0 => Ok(()),
        Ok(val) => Err(ErrorKind::PspFailed.at(what, reg, val)),
        Err(val) => Err(ErrorKind::PspTimeout.at(what, reg, val).want(ready_flag)),
    }
}
