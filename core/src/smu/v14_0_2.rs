use core::marker::PhantomData;

use super::super::discovery_defs::{MMRCC_CONFIG_MEMSIZE, MP0_HWID, MP1_HWID};
use super::super::error::{Error, ErrorKind};
use super::super::gmc::v12_0::GmcConfig;
use super::super::le::Le;
use super::super::mem::VramBlock;
use super::super::nbif::v6_3_1::{rreg32_smn, set_bus_master};
use super::super::platform::{LogLevel, Platform, field_get, rreg32, wreg32};
use super::super::props::{ClockCaps, ClockRange, IpTable};
use super::super::psp::gfx_if_defs::MBOX_READY_FLAG;
use super::super::psp::v14_0_regs::{
    MP1_CRU1_MP1_FIRMWARE_FLAGS_INTERRUPTS_ENABLED, MP1_PUBLIC, MP1_SMN_C2PMSG_51,
    MP1_SMN_C2PMSG_52, MP1_SMN_C2PMSG_53, MP1_SMN_C2PMSG_54, MP1_SMN_C2PMSG_66, MP1_SMN_C2PMSG_74,
    MP1_SMN_C2PMSG_75, MP1_SMN_C2PMSG_82, MP1_SMN_C2PMSG_90, MPASP_SMN_C2PMSG_35,
    MPASP_SMN_C2PMSG_81, SMNMP1_FIRMWARE_FLAGS,
};
use super::super::reg::RegAt;
use super::super::state::{At, Block, Shown, shown};
use super::v14_0_2_defs::{
    DEBUGSMC_MSG_MODE1RESET, FEATURE_DPM_FCLK_BIT, FEATURE_DPM_GFXCLK_BIT, FEATURE_DPM_SOCCLK_BIT,
    FEATURE_DPM_UCLK_BIT, FEATURE_PWR_ALL, PPCLK_DISPCLK, PPCLK_DPPCLK, PPCLK_FCLK, PPCLK_GFXCLK,
    PPCLK_SOCCLK, PPCLK_UCLK, PPSMC_MSG_ENABLEALLSMUFEATURES, PPSMC_MSG_GETDPMFREQBYINDEX,
    PPSMC_MSG_GETRUNNINGSMUFEATURESHIGH, PPSMC_MSG_GETRUNNINGSMUFEATURESLOW,
    PPSMC_MSG_GETSMUVERSION, PPSMC_MSG_RUNDCBTC, PPSMC_MSG_SETALLOWEDFEATURESMASKHIGH,
    PPSMC_MSG_SETALLOWEDFEATURESMASKLOW, PPSMC_MSG_SETDRIVERDRAMADDRHIGH,
    PPSMC_MSG_SETDRIVERDRAMADDRLOW, PPSMC_MSG_SETSOFTMAXBYFREQ, PPSMC_MSG_SETSOFTMINBYFREQ,
    PPSMC_MSG_TRANSFERTABLESMU2DRAM, PPSMC_RESULT_CMDREJECTEDPREREQ, PPSMC_RESULT_OK,
    SMU_METRICS_AVERAGE_GFX_ACTIVITY, SMU_METRICS_AVERAGE_GFX_ACTIVITY_WIDTH,
    SMU_METRICS_AVERAGE_GFXCLK_POST_DS, SMU_METRICS_AVERAGE_GFXCLK_POST_DS_WIDTH,
    SMU_METRICS_AVERAGE_GFXCLK_PRE_DS, SMU_METRICS_AVERAGE_GFXCLK_PRE_DS_WIDTH,
    SMU_METRICS_AVERAGE_SOCKET_POWER, SMU_METRICS_AVERAGE_SOCKET_POWER_WIDTH,
    SMU_METRICS_CURR_FCLK, SMU_METRICS_CURR_FCLK_WIDTH, SMU_METRICS_CURR_GFXCLK,
    SMU_METRICS_CURR_GFXCLK_WIDTH, SMU_METRICS_CURR_SOCCLK, SMU_METRICS_CURR_SOCCLK_WIDTH,
    SMU_METRICS_CURR_UCLK, SMU_METRICS_CURR_UCLK_WIDTH, SMU_METRICS_FAN_PWM,
    SMU_METRICS_FAN_PWM_WIDTH, SMU_METRICS_FAN_RPM, SMU_METRICS_FAN_RPM_WIDTH,
    SMU_METRICS_METRICS_COUNTER, SMU_METRICS_METRICS_COUNTER_WIDTH, SMU_METRICS_SIZE,
    SMU_METRICS_TEMP_EDGE, SMU_METRICS_TEMP_EDGE_WIDTH, SMU_METRICS_TEMP_HOTSPOT,
    SMU_METRICS_TEMP_HOTSPOT_WIDTH, SMU_METRICS_TEMP_MEM, SMU_METRICS_TEMP_MEM_WIDTH,
    SMU_METRICS_VDD_GFX_MV, SMU_METRICS_VDD_GFX_MV_WIDTH, SMU_METRICS_VDD_SOC_MV,
    SMU_METRICS_VDD_SOC_MV_WIDTH, SMU_PPTABLE_LIMIT_HOTSPOT, SMU_PPTABLE_LIMIT_HOTSPOT_WIDTH,
    SMU_PPTABLE_LIMIT_MEM, SMU_PPTABLE_LIMIT_MEM_WIDTH, SMU_PPTABLE_SIZE,
    SMU_PPTABLE_STRUCTURE_SIZE, SMU_PPTABLE_STRUCTURE_SIZE_WIDTH, TABLE_COMBO_PPTABLE,
    TABLE_SMU_METRICS,
};

const PCI_COMMAND_OFF: u16 = 0x04;
const PCI_COMMAND_MEMORY: u16 = 0x0002;
const PCI_COMMAND_MASTER: u16 = 0x0004;
/// Unvirtualized hardware PCI class/revision dword (`vfio_pci_config.c:661-705`).
const PCI_CLASS_REVISION_OFF: u16 = 0x08;
const PCI_CAP_LIST_OFF: u16 = 0x34;
const PCI_CAP_ID_EXP: u8 = 0x10;
const PCI_EXP_FLAGS_OFF: u16 = 0x02;
const PCI_EXP_DEVCTL_OFF: u16 = 0x08;
const PCI_EXP_LNKCTL_OFF: u16 = 0x10;
const PCI_EXP_DEVCTL2_OFF: u16 = 0x28;
const PCI_EXT_CAP_START: u16 = 0x100;
const PCI_EXT_CAP_ID_REBAR: u16 = 0x0015;
const PCI_STD_HEADER_DWORDS: usize = 16;
const PCI_STD_HEADER_BYTES: u16 = 64;
const _: () = assert!(PCI_STD_HEADER_DWORDS * 4 == PCI_STD_HEADER_BYTES as usize);

#[derive(Clone, Copy, Default)]
struct SavedPcieCap {
    /// A standard capability's offset, which config space gives as a byte.
    offset: u8,
    devctl: u16,
    lnkctl: u16,
    devctl2: Option<u16>,
}

#[derive(Clone, Copy, Default)]
struct SavedRebarBar0 {
    ctrl_offset: u16,
    ctrl: u32,
}

#[derive(Clone, Copy)]
struct SavedPciState {
    std_hdr: [u32; PCI_STD_HEADER_DWORDS],
    cmd: u16,
    pcie: Option<SavedPcieCap>,
    rebar_bar0: Option<SavedRebarBar0>,
}

#[derive(Debug)]
pub(crate) struct Cold;

#[derive(Debug)]
pub(crate) struct Ready;

#[derive(Debug)]
pub(crate) struct SmuState<S = Ready> {
    /// Where the smu copies its tables for the driver to read. A whole
    /// block: the largest table is `DRIVER_TABLE_BYTES`, and the smu is
    /// never told how much room it has.
    driver_table: VramBlock,
    /// The card's limits, once read.
    heat: Option<HeatLimits>,
    _state: PhantomData<S>,
}

fn send_mailbox<P: Platform, const POLL_IDLE: bool>(
    p: &P,
    ips: &IpTable,
    msg: u32,
    arg: Option<u32>,
) -> Result<u32, Error> {
    let r_msg = ips.reg_offset(MP1_HWID, MP1_SMN_C2PMSG_66)?;
    let r_arg = ips.reg_offset(MP1_HWID, MP1_SMN_C2PMSG_82)?;
    let r_resp = ips.reg_offset(MP1_HWID, MP1_SMN_C2PMSG_90)?;

    if POLL_IDLE && wait_nonzero(p, r_resp, 2000) == 0 {
        return Err(ErrorKind::SmuTimeout.at("smu mailbox idle before message", msg, 0u8));
    }

    wreg32(p, r_resp, 0);
    wreg32(p, r_arg, arg.unwrap_or(0));
    wreg32(p, r_msg, msg);

    let resp = wait_nonzero(p, r_resp, 2000);
    if resp == 0 {
        return Err(ErrorKind::SmuTimeout.at("smu response to message", msg, 0u8));
    }
    if resp != PPSMC_RESULT_OK {
        return Err(ErrorKind::SmuFailed
            .at("smu response to message", msg, resp)
            .want(PPSMC_RESULT_OK));
    }
    Ok(rreg32(p, r_arg))
}

impl SmuState<Cold> {
    pub(crate) const fn after_fw_load(driver_table: VramBlock) -> Self {
        Self {
            driver_table,
            heat: None,
            _state: PhantomData,
        }
    }

    /// Cold firmware load leaves `C2PMSG_90 == 0`, so the first message skips the idle poll (`amdgpu_smu.c:1924`).
    fn first_msg<P: Platform>(
        self,
        p: &P,
        ips: &IpTable,
        msg: u32,
        arg: Option<u32>,
    ) -> Result<(SmuState<Ready>, u32), Error> {
        let resp = send_mailbox::<P, false>(p, ips, msg, arg)?;
        Ok((
            SmuState {
                driver_table: self.driver_table,
                heat: self.heat,
                _state: PhantomData,
            },
            resp,
        ))
    }
}

impl SmuState<Ready> {
    /// Send a message on the MP1 normal mailbox (`C2PMSG_66` msg, `82` arg, `90` resp).
    ///
    /// Always writes `C2PMSG_82` (`0` when `arg` is `None`), matching
    /// `__smu_msg_v1_send` (`smu_cmn.c:316-326`), so stale arguments never leak.
    pub(crate) fn send_msg<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        msg: u32,
        arg: Option<u32>,
    ) -> Result<u32, Error> {
        send_mailbox::<P, true>(p, ips, msg, arg)
    }

    fn send_msg_allow_prereq<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
        msg: u32,
        arg: Option<u32>,
    ) -> Result<u32, Error> {
        match self.send_msg(p, ips, msg, arg) {
            Ok(v) => Ok(v),
            Err(e)
                if e.kind == ErrorKind::SmuFailed
                    && e.read == PPSMC_RESULT_CMDREJECTEDPREREQ as u64 =>
            {
                Ok(0)
            }
            Err(e) => Err(e),
        }
    }
}

/// The smu's own readings, from its metrics table: clocks in MHz, activity
/// in percent, power in W, temperatures in degrees C (`smu_v14_0_2_ppt.c`
/// scales them to amdgpu's units from these).
#[derive(Debug, Clone, Copy, Default)]
pub struct SmuMetrics {
    pub gfxclk_mhz: u32,
    pub uclk_mhz: u32,
    pub fclk_mhz: u32,
    pub socclk_mhz: u32,
    /// Average gfxclk before and after deep sleep, what the core really ran at.
    pub gfxclk_pre_ds_mhz: u32,
    pub gfxclk_post_ds_mhz: u32,
    pub vdd_gfx_mv: u32,
    pub vdd_soc_mv: u32,
    pub gfx_activity_pct: u32,
    pub socket_power_w: u32,
    pub temp_edge_c: u32,
    pub temp_hotspot_c: u32,
    pub temp_mem_c: u32,
    pub fan_rpm: u32,
    pub fan_pct: u32,
    /// `MetricsCounter` as the smu reports it; on the card it is not
    /// monotonic (it cycles near 250), so it is no freshness proof.
    pub counter: u32,
}

impl core::fmt::Display for SmuMetrics {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "gfxclk {}/{} MHz (pre/post deep sleep), uclk {} MHz, fclk {} MHz, gfx {}%, {} W, vddgfx {} mV, hotspot {} C, mem {} C, fan {} rpm ({}%)",
            self.gfxclk_pre_ds_mhz,
            self.gfxclk_post_ds_mhz,
            self.uclk_mhz,
            self.fclk_mhz,
            self.gfx_activity_pct,
            self.socket_power_w,
            self.vdd_gfx_mv,
            self.temp_hotspot_c,
            self.temp_mem_c,
            self.fan_rpm,
            self.fan_pct
        )
    }
}

/// The temperatures the card's own table sets as its limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeatLimits {
    pub hotspot_c: u32,
    pub mem_c: u32,
}

impl core::fmt::Display for HeatLimits {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "hotspot {} C, mem {} C", self.hotspot_c, self.mem_c)
    }
}

/// The most the smu copies to the driver table: the region of its combo
/// pptable (`MP0_MP1_DATA_REGION_SIZE_COMBOPPTABLE`, `smu_v14_0_2_ppt.c`).
pub(crate) const DRIVER_TABLE_BYTES: usize = 0x4000;

/// A guard stops a run this far under the card's limits.
const HEAT_MARGIN_C: u32 = 10;

impl SmuState {
    /// The metrics, or a refusal once hotspot or memory is within
    /// `HEAT_MARGIN_C` of the card's own limit for it.
    pub(crate) fn check_heat<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
    ) -> Result<SmuMetrics, Error> {
        let limits = self.heat_limits(p, ips)?;
        let m = self.read_metrics(p, ips)?;
        let near = |read: u32, limit: u32| read.saturating_add(HEAT_MARGIN_C) >= limit;
        if near(m.temp_hotspot_c, limits.hotspot_c) {
            return Err(ErrorKind::Unsupported
                .at("hotspot under the card's limit (C)", 0u8, m.temp_hotspot_c)
                .want(limits.hotspot_c));
        }
        if near(m.temp_mem_c, limits.mem_c) {
            return Err(ErrorKind::Unsupported
                .at("memory under the card's limit (C)", 0u8, m.temp_mem_c)
                .want(limits.mem_c));
        }
        Ok(m)
    }

    /// The card's limits, read from it once.
    pub(crate) fn heat_limits<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
    ) -> Result<HeatLimits, Error> {
        if let Some(limits) = self.heat {
            return Ok(limits);
        }
        let read = self.read_heat_limits(p, ips)?;
        Ok(*self.heat.insert(read))
    }

    /// Have the smu copy its pptable into the driver table
    /// (`smu_cmn_get_combo_pptable`) and read the limits there
    /// (`smu_v14_0_2_get_thermal_temperature_range`). A table of another
    /// size is another layout, and is refused.
    fn read_heat_limits<P: Platform>(&mut self, p: &P, ips: &IpTable) -> Result<HeatLimits, Error> {
        self.send_msg(
            p,
            ips,
            PPSMC_MSG_TRANSFERTABLESMU2DRAM,
            Some(TABLE_COMBO_PPTABLE),
        )?;
        let mut buf = [0u8; SMU_PPTABLE_SIZE];
        p.vram_read_bytes(self.driver_table.at(0), &mut buf);
        let t = Le::new(&buf, ErrorKind::SmuFailed);
        let size: u32 = t.uint((SMU_PPTABLE_STRUCTURE_SIZE, SMU_PPTABLE_STRUCTURE_SIZE_WIDTH))?;
        if size as usize != SMU_PPTABLE_SIZE {
            return Err(ErrorKind::SmuFailed
                .at("pptable size", 0u8, size)
                .want(SMU_PPTABLE_SIZE));
        }
        Ok(HeatLimits {
            hotspot_c: t.uint((SMU_PPTABLE_LIMIT_HOTSPOT, SMU_PPTABLE_LIMIT_HOTSPOT_WIDTH))?,
            mem_c: t.uint((SMU_PPTABLE_LIMIT_MEM, SMU_PPTABLE_LIMIT_MEM_WIDTH))?,
        })
    }

    /// Have the smu copy its metrics table into the driver table
    /// (`TransferTableSmu2Dram`) and read it there. HDP 7.0 keeps
    /// no read cache to invalidate first (`hdp_v7_0_funcs`).
    pub(crate) fn read_metrics<P: Platform>(
        &mut self,
        p: &P,
        ips: &IpTable,
    ) -> Result<SmuMetrics, Error> {
        self.send_msg(
            p,
            ips,
            PPSMC_MSG_TRANSFERTABLESMU2DRAM,
            Some(TABLE_SMU_METRICS),
        )?;
        let mut buf = [0u8; SMU_METRICS_SIZE];
        p.vram_read_bytes(self.driver_table.at(0), &mut buf);
        let t = Le::new(&buf, ErrorKind::SmuFailed);
        Ok(SmuMetrics {
            gfxclk_mhz: t.uint((SMU_METRICS_CURR_GFXCLK, SMU_METRICS_CURR_GFXCLK_WIDTH))?,
            uclk_mhz: t.uint((SMU_METRICS_CURR_UCLK, SMU_METRICS_CURR_UCLK_WIDTH))?,
            fclk_mhz: t.uint((SMU_METRICS_CURR_FCLK, SMU_METRICS_CURR_FCLK_WIDTH))?,
            socclk_mhz: t.uint((SMU_METRICS_CURR_SOCCLK, SMU_METRICS_CURR_SOCCLK_WIDTH))?,
            gfxclk_pre_ds_mhz: t.uint((
                SMU_METRICS_AVERAGE_GFXCLK_PRE_DS,
                SMU_METRICS_AVERAGE_GFXCLK_PRE_DS_WIDTH,
            ))?,
            gfxclk_post_ds_mhz: t.uint((
                SMU_METRICS_AVERAGE_GFXCLK_POST_DS,
                SMU_METRICS_AVERAGE_GFXCLK_POST_DS_WIDTH,
            ))?,
            vdd_gfx_mv: t.uint((SMU_METRICS_VDD_GFX_MV, SMU_METRICS_VDD_GFX_MV_WIDTH))?,
            vdd_soc_mv: t.uint((SMU_METRICS_VDD_SOC_MV, SMU_METRICS_VDD_SOC_MV_WIDTH))?,
            gfx_activity_pct: t.uint((
                SMU_METRICS_AVERAGE_GFX_ACTIVITY,
                SMU_METRICS_AVERAGE_GFX_ACTIVITY_WIDTH,
            ))?,
            socket_power_w: t.uint((
                SMU_METRICS_AVERAGE_SOCKET_POWER,
                SMU_METRICS_AVERAGE_SOCKET_POWER_WIDTH,
            ))?,
            temp_edge_c: t.uint((SMU_METRICS_TEMP_EDGE, SMU_METRICS_TEMP_EDGE_WIDTH))?,
            temp_hotspot_c: t.uint((SMU_METRICS_TEMP_HOTSPOT, SMU_METRICS_TEMP_HOTSPOT_WIDTH))?,
            temp_mem_c: t.uint((SMU_METRICS_TEMP_MEM, SMU_METRICS_TEMP_MEM_WIDTH))?,
            fan_rpm: t.uint((SMU_METRICS_FAN_RPM, SMU_METRICS_FAN_RPM_WIDTH))?,
            fan_pct: t.uint((SMU_METRICS_FAN_PWM, SMU_METRICS_FAN_PWM_WIDTH))?,
            counter: t.uint((
                SMU_METRICS_METRICS_COUNTER,
                SMU_METRICS_METRICS_COUNTER_WIDTH,
            ))?,
        })
    }
}

pub(crate) const SHOWN: Block = Block::new(
    "smu",
    &[
        shown!(MP1_HWID, MP1_SMN_C2PMSG_66),
        shown!(MP1_HWID, MP1_SMN_C2PMSG_82),
        shown!(MP1_HWID, MP1_SMN_C2PMSG_90),
        shown!(MP1_HWID, MP1_SMN_C2PMSG_53),
        shown!(MP1_HWID, MP1_SMN_C2PMSG_54),
        shown!(MP1_HWID, MP1_SMN_C2PMSG_75),
        Shown::new(
            "SMNMP1_FIRMWARE_FLAGS",
            At::Smn(MP1_PUBLIC | SMNMP1_FIRMWARE_FLAGS),
            1,
        ),
    ],
);

/// Issue a Navi 48 Mode1 reset over the MP1 debug mailbox (`DEBUGSMC_MSG_Mode1Reset`).
///
/// The core owns PCI config recovery directly (so VFIO, DriverKit, and bare-metal
/// hosts share one path) and never relies on virtualized VFIO vendor ID as proof
/// of hardware liveness:
/// 1. Clear PCI Bus Master, then save Type-0 header, PCIe cap
///    (`DEVCTL`/`LNKCTL`/`DEVCTL2`), and Resizable BAR (`PCI_EXT_CAP_ID_REBAR`)
///    BAR0 control. Bus mastering stays off, however the reset goes: a card
///    that comes back runs nothing, and what one that does not still runs is
///    unknown. Bring-up turns it on again (`nbif::v6_3_1::init`).
/// 2. Write debug mailbox in order: param (`53`), msg (`75`), clear resp (`54`).
/// 3. Sleep 1000 ms with zero MMIO access.
/// 4. Poll hardware PCI class/revision (`0x08`, passed through unvirtualized
///    under VFIO per `vfio_pci_config.c:661-705`) until it stops reading
///    `0xffff_ffff` so a wedged GPU fails fast without triggering MMIO root-port
///    completion timeouts / AER errors (tinygrad `ip.py:217-223`).
/// 5. Restore PCI config state and prove real MMIO recovery (`RCC_CONFIG_MEMSIZE`),
///    PSP sOS reset (`C2PMSG_81 == 0`), PSP bootloader ready (`C2PMSG_35` bit 31),
///    and BAR0 VRAM span.
pub(crate) fn mode1_reset<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    let r_arg = ips.reg_offset(MP1_HWID, MP1_SMN_C2PMSG_53)?;
    let r_resp = ips.reg_offset(MP1_HWID, MP1_SMN_C2PMSG_54)?;
    let r_msg = ips.reg_offset(MP1_HWID, MP1_SMN_C2PMSG_75)?;
    let c35 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_35)?;
    let c81 = ips.reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_81)?;

    set_bus_master(p, false)?;
    let saved = save_pci_state(p)?;

    // Exact Linux debug mailbox write order (`smu_cmn.c:94-96`): param, msg, clear resp.
    wreg32(p, r_arg, 0);
    wreg32(p, r_msg, DEBUGSMC_MSG_MODE1RESET);
    wreg32(p, r_resp, 0);

    // Do not touch MMIO for 1000 ms (`smu_v14_0_2_ppt.c:2115`).
    p.sleep_ms(1000);

    // Prove the GPU responds to real PCIe config cycles before restoring config
    // or issuing any MMIO read (avoids root-port completion timeouts on wedged GPU).
    wait_pci_config_ready(p)?;

    restore_pci_state(p, &saved)?;

    // Poll real MMIO (`RCC_CONFIG_MEMSIZE`) rather than virtualized VFIO vendor ID.
    let vram_bytes = wait_valid_memsize(p)?;

    // Prove BAR0 still spans all of VRAM (catches ReBAR shrinkage if host drops writes).
    verify_vram_bar_spans(p, saved.rebar_bar0, vram_bytes)?;

    // Prove the reset actually cleared PSP sOS (`C2PMSG_81 == 0`).
    let mut sos = 0;
    for _ in 0..1000 {
        sos = rreg32(p, c81);
        if sos == 0 {
            break;
        }
        p.sleep_ms(1);
    }
    if sos != 0 {
        return Err(ErrorKind::ResetFailed
            .at("psp sOS cleared by mode1 (MPASP C2PMSG_81)", c81, sos)
            .want(0u8));
    }

    // Wait for PSP bootloader ready (`C2PMSG_35` bit 31).
    let mut bl = 0;
    for _ in 0..5000 {
        bl = rreg32(p, c35);
        if bl & MBOX_READY_FLAG != 0 {
            return Ok(());
        }
        p.sleep_ms(1);
    }
    Err(ErrorKind::ResetFailed.at("psp bootloader ready (MPASP C2PMSG_35)", c35, bl))
}

fn save_pci_state<P: Platform>(p: &P) -> Result<SavedPciState, Error> {
    let mut std_hdr = [0u32; PCI_STD_HEADER_DWORDS];
    for (slot, at) in std_hdr.iter_mut().zip((0..PCI_STD_HEADER_BYTES).step_by(4)) {
        *slot = p.pci_read_u32(at)?;
    }
    let cmd = p.pci_read_u16(PCI_COMMAND_OFF)?;
    let pcie = find_pcie_cap(p)?;
    let rebar_bar0 = find_rebar_bar0(p)?;
    Ok(SavedPciState {
        std_hdr,
        cmd,
        pcie,
        rebar_bar0,
    })
}

/// Restore PCI config state in the exact order of Linux `pci_restore_state`
/// (`drivers/pci/pci.c:1868-1881`): PCIe cap -> ReBAR (with memory decode off)
/// -> Type-0 BARs/header -> `PCI_COMMAND`.
///
/// Host reliance under Linux `vfio-pci` (`vfio_pci_config.c:324-326, 609-613,
/// 661-705, 952-966`):
/// - `LNKCTL` has no write permission in VFIO (silently dropped).
/// - In `DEVCTL`, `MPS` is dropped and `MRRS` is forwarded only when changed,
///   while non-phantom `DEVCTL` bits and `DEVCTL2` (minus `ARI`) reach hardware.
/// - `PCI_EXT_CAP_ID_REBAR` is read-only under VFIO (writes dropped); on direct
///   hosts (DriverKit/bare-metal), writing ReBAR here before BARs with memory
///   decode off satisfies the PCIe spec (BAR contents are undefined after a
///   ReBAR size write).
/// - Header BARs/ROM/interrupt line are virtualized in VFIO; only cache line
///   size, latency timer, and BIST reach hardware directly, and the final
///   `PCI_COMMAND` write triggers `vfio_bar_restore` to reload the real BARs.
///
/// Under VFIO the core therefore relies on the host/hardware preserving `MPS`,
/// `MRRS`, `LNKCTL`, and ReBAR across Mode1Reset, and proves the BAR0 VRAM span
/// live in `verify_vram_bar_spans` instead of assuming config writes landed.
fn restore_pci_state<P: Platform>(p: &P, saved: &SavedPciState) -> Result<(), Error> {
    // Ensure memory decode and bus master are off before touching ReBAR or BARs.
    let cur_cmd = p.pci_read_u16(PCI_COMMAND_OFF)?;
    let decode_bits = PCI_COMMAND_MEMORY | PCI_COMMAND_MASTER;
    if (cur_cmd & decode_bits) != 0 {
        p.pci_write_u16(PCI_COMMAND_OFF, cur_cmd & !decode_bits)?;
    }

    // 1. PCIe capability (`pci_restore_pcie_state`, `drivers/pci/pci.c:1868`).
    if let Some(pcie) = saved.pcie {
        let at = u16::from(pcie.offset);
        p.pci_write_u16(at + PCI_EXP_DEVCTL_OFF, pcie.devctl)?;
        p.pci_write_u16(at + PCI_EXP_LNKCTL_OFF, pcie.lnkctl)?;
        if let Some(devctl2) = pcie.devctl2 {
            p.pci_write_u16(at + PCI_EXP_DEVCTL2_OFF, devctl2)?;
        }
    }

    // 2. Resizable BAR BEFORE BARs, with memory decode off (`drivers/pci/pci.c:1873`).
    if let Some(rebar) = saved.rebar_bar0
        && p.pci_read_u32(rebar.ctrl_offset)? != rebar.ctrl
    {
        p.pci_write_u32(rebar.ctrl_offset, rebar.ctrl)?;
    }

    // 3. Standard Type-0 header BARs / latency / interrupt line (`drivers/pci/pci.c:1881`).
    for (&dw, at) in saved
        .std_hdr
        .iter()
        .zip((0..PCI_STD_HEADER_BYTES).step_by(4))
        .skip(3)
    {
        p.pci_write_u32(at, dw)?;
    }

    // 4. Restore `PCI_COMMAND` last (re-enables decode and triggers `vfio_bar_restore`).
    p.pci_write_u16(PCI_COMMAND_OFF, saved.cmd)
}

fn find_pcie_cap<P: Platform>(p: &P) -> Result<Option<SavedPcieCap>, Error> {
    let mut cap = p.pci_read_u16(PCI_CAP_LIST_OFF)?.to_le_bytes()[0] & 0xfc;
    for _ in 0..48 {
        if cap == 0 {
            return Ok(None);
        }
        let at = u16::from(cap);
        let hdr = p.pci_read_u16(at)?.to_le_bytes();
        if hdr[0] == PCI_CAP_ID_EXP {
            let flags = p.pci_read_u16(at + PCI_EXP_FLAGS_OFF)?;
            let devctl = p.pci_read_u16(at + PCI_EXP_DEVCTL_OFF)?;
            let lnkctl = p.pci_read_u16(at + PCI_EXP_LNKCTL_OFF)?;
            let devctl2 = if (flags & 0x0f) >= 2 {
                Some(p.pci_read_u16(at + PCI_EXP_DEVCTL2_OFF)?)
            } else {
                None
            };
            return Ok(Some(SavedPcieCap {
                offset: cap,
                devctl,
                lnkctl,
                devctl2,
            }));
        }
        cap = hdr[1] & 0xfc;
    }
    Ok(None)
}

/// The control register of bar0's resizable-bar entry, where the card has
/// the capability and the host reaches it: a host with no extended config
/// space fails its first read, and the card then has none to know of.
fn find_rebar_bar0<P: Platform>(p: &P) -> Result<Option<SavedRebarBar0>, Error> {
    let mut off = PCI_EXT_CAP_START;
    let Ok(mut hdr) = p.pci_read_u32(off) else {
        return Ok(None);
    };
    for _ in 0..64 {
        if hdr == 0 || hdr == u32::MAX {
            return Ok(None);
        }
        let cap_id = (hdr & 0xffff) as u16;
        if cap_id == PCI_EXT_CAP_ID_REBAR {
            let ctrl0 = p.pci_read_u32(off + 8)?;
            let num_bars = ((ctrl0 >> 5) & 0x7).clamp(1, 6);
            for i in 0..num_bars {
                let ctrl_off = off + 8 + (i as u16) * 8;
                let ctrl = p.pci_read_u32(ctrl_off)?;
                if (ctrl & 0x7) == 0 {
                    return Ok(Some(SavedRebarBar0 {
                        ctrl_offset: ctrl_off,
                        ctrl,
                    }));
                }
            }
            return Ok(None);
        }
        let next = ((hdr >> 20) & 0xffc) as u16;
        if next < PCI_EXT_CAP_START || next == off {
            return Ok(None);
        }
        off = next;
        hdr = p.pci_read_u32(off)?;
    }
    Ok(None)
}

fn rebar_bar_size_bytes(ctrl: u32) -> u64 {
    let code = (ctrl >> 8) & 0x3f;
    if code > 43 {
        return 0;
    }
    1u64 << (20 + code)
}

fn wait_pci_config_ready<P: Platform>(p: &P) -> Result<(), Error> {
    // Dword 0x08 (revision + class code) is NOT virtualized by vfio-pci
    // (`vfio_pci_config.c:661-705`), so it performs a real PCIe config read
    // that returns 0xffff_ffff fast on a wedged card without stalling MMIO.
    let mut class_rev = u32::MAX;
    for _ in 0..100 {
        class_rev = p.pci_read_u32(PCI_CLASS_REVISION_OFF)?;
        if class_rev != u32::MAX && class_rev != 0 {
            return Ok(());
        }
        p.sleep_ms(20);
    }
    Err(ErrorKind::ResetFailed.at(
        "card back in config space after mode1 (class/revision)",
        PCI_CLASS_REVISION_OFF,
        class_rev,
    ))
}

fn wait_valid_memsize<P: Platform>(p: &P) -> Result<u64, Error> {
    let mut mem_mb = 0;
    for _ in 0..2000 {
        mem_mb = rreg32(p, MMRCC_CONFIG_MEMSIZE);
        if mem_mb != 0 && mem_mb != u32::MAX {
            return Ok((mem_mb as u64) << 20);
        }
        p.sleep_ms(1);
    }
    Err(ErrorKind::ResetFailed.at(
        "mmio back after mode1 (RCC_CONFIG_MEMSIZE)",
        MMRCC_CONFIG_MEMSIZE,
        mem_mb,
    ))
}

fn verify_vram_bar_spans<P: Platform>(
    p: &P,
    saved_rebar: Option<SavedRebarBar0>,
    vram_bytes: u64,
) -> Result<(), Error> {
    if p.vram_size() < vram_bytes {
        return Err(ErrorKind::ResetFailed
            .at("bar0 spans vram after mode1", 0u8, p.vram_size())
            .want(vram_bytes));
    }
    if let Some(rebar) = saved_rebar {
        let live_ctrl = p.pci_read_u32(rebar.ctrl_offset)?;
        let live_bytes = rebar_bar_size_bytes(live_ctrl);
        let want = vram_bytes.max(rebar_bar_size_bytes(rebar.ctrl));
        if live_bytes < want {
            return Err(ErrorKind::ResetFailed
                .at(
                    "resizable bar0 size after mode1",
                    rebar.ctrl_offset,
                    live_bytes,
                )
                .want(want));
        }
    }
    Ok(())
}

pub(crate) struct SmuInit {
    pub smu: SmuState,
    pub version: u32,
    pub clocks: ClockCaps,
}

pub(crate) fn init_and_enable_dpm<P: Platform>(
    p: &P,
    ips: &IpTable,
    gmc: &GmcConfig,
    driver_table: VramBlock,
) -> Result<SmuInit, Error> {
    wait_fw_interrupts_enabled(p, ips)?;

    let (mut smu, smu_version) =
        SmuState::after_fw_load(driver_table).first_msg(p, ips, PPSMC_MSG_GETSMUVERSION, None)?;

    let table_mc = gmc.vram_to_mc(driver_table.offset());
    smu.send_msg(
        p,
        ips,
        PPSMC_MSG_SETDRIVERDRAMADDRHIGH,
        Some((table_mc >> 32) as u32),
    )?;
    smu.send_msg(
        p,
        ips,
        PPSMC_MSG_SETDRIVERDRAMADDRLOW,
        Some(table_mc as u32),
    )?;

    // Allow all DPM features (SCPM-managed cards may return CmdRejectedPrereq).
    smu.send_msg_allow_prereq(
        p,
        ips,
        PPSMC_MSG_SETALLOWEDFEATURESMASKLOW,
        Some(0xffff_ffff),
    )?;
    smu.send_msg_allow_prereq(
        p,
        ips,
        PPSMC_MSG_SETALLOWEDFEATURESMASKHIGH,
        Some(0xffff_ffff),
    )?;

    // Run DC BTC calibration before enabling DPM features (`smu_v14_0_2_ppt.c`).
    smu.send_msg_allow_prereq(p, ips, PPSMC_MSG_RUNDCBTC, None)?;

    smu.send_msg_allow_prereq(
        p,
        ips,
        PPSMC_MSG_ENABLEALLSMUFEATURES,
        Some(FEATURE_PWR_ALL),
    )?;

    query_smu_init(smu, smu_version, p, ips)
}

pub(crate) fn adopt<P: Platform>(
    p: &P,
    ips: &IpTable,
    driver_table: VramBlock,
) -> Result<SmuInit, Error> {
    let mut smu = SmuState::<Ready> {
        driver_table,
        heat: None,
        _state: PhantomData,
    };
    let smu_version = smu.send_msg(p, ips, PPSMC_MSG_GETSMUVERSION, None)?;
    query_smu_init(smu, smu_version, p, ips)
}

fn query_smu_init<P: Platform>(
    mut smu: SmuState<Ready>,
    smu_version: u32,
    p: &P,
    ips: &IpTable,
) -> Result<SmuInit, Error> {
    let feat_lo = smu.send_msg(p, ips, PPSMC_MSG_GETRUNNINGSMUFEATURESLOW, None)? as u64;
    let feat_hi = smu.send_msg(p, ips, PPSMC_MSG_GETRUNNINGSMUFEATURESHIGH, None)? as u64;
    let enabled_mask = feat_lo | (feat_hi << 32);

    let required_dpm = (1u64 << FEATURE_DPM_GFXCLK_BIT)
        | (1u64 << FEATURE_DPM_UCLK_BIT)
        | (1u64 << FEATURE_DPM_FCLK_BIT)
        | (1u64 << FEATURE_DPM_SOCCLK_BIT);
    if (enabled_mask & required_dpm) != required_dpm {
        p.log(
            LogLevel::Warn,
            format_args!(
                "smu running features 0x{enabled_mask:016x} missing some expected DPM bits (want 0x{required_dpm:016x})"
            ),
        );
    }

    let gfxclk = query_and_unclamp_clock(&mut smu, p, ips, PPCLK_GFXCLK)?;
    let uclk = query_and_unclamp_clock(&mut smu, p, ips, PPCLK_UCLK)?;
    let fclk = query_and_unclamp_clock(&mut smu, p, ips, PPCLK_FCLK)?;
    let socclk = query_and_unclamp_clock(&mut smu, p, ips, PPCLK_SOCCLK)?;

    let clocks = ClockCaps {
        gfxclk,
        uclk,
        fclk,
        socclk,
        dpm_features_enabled: enabled_mask,
    };

    Ok(SmuInit {
        smu,
        version: smu_version,
        clocks,
    })
}

fn wait_fw_interrupts_enabled<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    // Matches `smu_v14_0_check_fw_status` (`smu_v14_0.c:213-230`).
    let smn_addr = MP1_PUBLIC | SMNMP1_FIRMWARE_FLAGS;
    let mut flags = 0;
    for _ in 0..2000 {
        flags = rreg32_smn(p, ips, smn_addr)?;
        if field_get(flags, MP1_CRU1_MP1_FIRMWARE_FLAGS_INTERRUPTS_ENABLED) != 0 {
            return Ok(());
        }
        p.sleep_ms(1);
    }
    Err(ErrorKind::SmuTimeout.at("smu firmware interrupts enabled (smn)", smn_addr, flags))
}

fn query_and_unclamp_clock<P: Platform>(
    smu: &mut SmuState,
    p: &P,
    ips: &IpTable,
    clk_id: u32,
) -> Result<ClockRange, Error> {
    // GetDpmFreqByIndex param: bits [23:16] = clk_id, bits [7:0] = 0xff queries level count.
    let count_arg = (clk_id << 16) | 0xff;
    let levels = smu.send_msg(p, ips, PPSMC_MSG_GETDPMFREQBYINDEX, Some(count_arg))? & 0xffff;
    if levels == 0 {
        return Ok(ClockRange::default());
    }

    let min_mhz =
        (smu.send_msg(p, ips, PPSMC_MSG_GETDPMFREQBYINDEX, Some(clk_id << 16))? & 0xffff) as u16;
    let max_idx = levels.saturating_sub(1);
    let max_mhz = (smu.send_msg(
        p,
        ips,
        PPSMC_MSG_GETDPMFREQBYINDEX,
        Some((clk_id << 16) | (max_idx & 0xff)),
    )? & 0xffff) as u16;

    // Program soft limits to the full [min_mhz, max_mhz] range so firmware scales dynamically.
    if min_mhz > 0 && max_mhz >= min_mhz {
        smu.send_msg_allow_prereq(
            p,
            ips,
            PPSMC_MSG_SETSOFTMINBYFREQ,
            Some((clk_id << 16) | (min_mhz as u32)),
        )?;
        smu.send_msg_allow_prereq(
            p,
            ips,
            PPSMC_MSG_SETSOFTMAXBYFREQ,
            Some((clk_id << 16) | (max_mhz as u32)),
        )?;
    }

    Ok(ClockRange { min_mhz, max_mhz })
}

pub(crate) const DALSMC_MSG_SET_HARD_MIN_BY_FREQ: u32 = 0x9;
pub(crate) const DALSMC_MSG_RETURN_HARD_MIN_STATUS: u32 = 0x15;
const DALSMC_RESULT_OK: u32 = 0x1;
const DAL_ANSWER_MS: u32 = 2000;
const HARD_MIN_MS: u32 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DisplayClock {
    Disp = PPCLK_DISPCLK as isize,
    Dpp = PPCLK_DPPCLK as isize,
}

/// One message on the display's mailbox, answered. A response register that
/// has never answered reads zero, so the wait for the message before is not
/// held against this one.
fn dal_send<P: Platform>(p: &P, ips: &IpTable, msg: u32, arg: u32) -> Result<u32, Error> {
    let r_msg = ips.reg_offset(MP1_HWID, MP1_SMN_C2PMSG_74)?;
    let r_arg = ips.reg_offset(MP1_HWID, MP1_SMN_C2PMSG_51)?;
    let r_resp = ips.reg_offset(MP1_HWID, MP1_SMN_C2PMSG_52)?;
    if rreg32(p, r_resp) == 0 {
        wait_nonzero(p, r_resp, DAL_ANSWER_MS);
    }
    wreg32(p, r_resp, 0);
    wreg32(p, r_arg, arg);
    wreg32(p, r_msg, msg);
    match wait_nonzero(p, r_resp, DAL_ANSWER_MS) {
        0 => Err(ErrorKind::SmuTimeout.at("smu answer to a display message", msg, arg)),
        DALSMC_RESULT_OK => Ok(rreg32(p, r_arg)),
        resp => Err(ErrorKind::SmuFailed
            .at("smu answer to a display message", msg, resp)
            .want(DALSMC_RESULT_OK)),
    }
}

pub(crate) fn display_clock_at_least<P: Platform>(
    p: &P,
    ips: &IpTable,
    clock: DisplayClock,
    mhz: u16,
) -> Result<u32, Error> {
    let (clk, done) = match clock {
        DisplayClock::Disp => (PPCLK_DISPCLK, 1 << PPCLK_DISPCLK),
        DisplayClock::Dpp => (PPCLK_DPPCLK, 1 << PPCLK_DPPCLK),
    };
    let arg = clk << 16 | u32::from(mhz);
    let runs = dal_send(p, ips, DALSMC_MSG_SET_HARD_MIN_BY_FREQ, arg)?;
    for _ in 0..HARD_MIN_MS {
        if dal_send(p, ips, DALSMC_MSG_RETURN_HARD_MIN_STATUS, 0)? & done != 0 {
            return Ok(runs);
        }
        p.sleep_ms(1);
    }
    Err(ErrorKind::SmuTimeout.at("a display clock's hard floor", clk, mhz))
}

fn wait_nonzero<P: Platform>(p: &P, reg: RegAt, timeout_ms: u32) -> u32 {
    for _ in 0..timeout_ms {
        let v = rreg32(p, reg);
        if v != 0 {
            return v;
        }
        p.sleep_ms(1);
    }
    0
}
