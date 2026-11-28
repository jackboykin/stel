use super::super::discovery_defs::GC_HWID;
use super::super::error::{Error, ErrorKind};
use super::super::gmc::v12_0::GmcConfig;
use super::super::mem::{PAGE_SIZE, Page};
use super::super::nbif::v6_3_1::flush_hdp;
use super::super::nbif::v6_3_1_regs::{
    AMDGPU_NAVI10_DOORBELL_GFX_RING0, AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_END,
    AMDGPU_NAVI10_DOORBELL_KIQ, AMDGPU_NAVI10_DOORBELL_USERQUEUE_END,
};
use super::super::platform::{
    LogLevel, Platform, field_get, field_set, flush_mmio_read, rreg32, wreg32,
};
use super::super::props::IpTable;
use super::super::reg::{Reg, RegAt};
use super::v12_0_regs as r;
use super::v12_0_regs::{
    CP_GFX_ERROR, CP_ME_CNTL, CP_ME_CNTL_ME_HALT, CP_ME_CNTL_ME_PIPE0_RESET, CP_ME_CNTL_PFP_HALT,
    CP_ME_CNTL_PFP_PIPE0_RESET, CP_ME_PRGRM_CNTR_START, CP_ME_PRGRM_CNTR_START_HI,
    CP_MEC_DOORBELL_RANGE_LOWER, CP_MEC_DOORBELL_RANGE_UPPER, CP_MEC_RS64_CNTL,
    CP_MEC_RS64_CNTL_MEC_HALT, CP_MEC_RS64_CNTL_MEC_INVALIDATE_ICACHE,
    CP_MEC_RS64_CNTL_MEC_PIPE0_ACTIVE, CP_MEC_RS64_CNTL_MEC_PIPE0_RESET,
    CP_MEC_RS64_CNTL_MEC_PIPE1_ACTIVE, CP_MEC_RS64_CNTL_MEC_PIPE1_RESET,
    CP_MEC_RS64_CNTL_MEC_PIPE2_ACTIVE, CP_MEC_RS64_CNTL_MEC_PIPE2_RESET,
    CP_MEC_RS64_CNTL_MEC_PIPE3_ACTIVE, CP_MEC_RS64_CNTL_MEC_PIPE3_RESET,
    CP_MEC_RS64_PRGRM_CNTR_START, CP_MEC_RS64_PRGRM_CNTR_START_HI, CP_PFP_PRGRM_CNTR_START,
    CP_PFP_PRGRM_CNTR_START_HI, CP_RB_DOORBELL_RANGE_LOWER, CP_RB_DOORBELL_RANGE_UPPER, CP_STAT,
    DEFAULT_SH_MEM_CONFIG, GB_ADDR_CONFIG, GFX12_CS_EXTENTS, GOLDEN_SETTINGS_GC_12_0,
    GOLDEN_SETTINGS_GC_12_0_REV0, GRBM_CNTL, GRBM_CNTL_READ_TIMEOUT, GRBM_GFX_CNTL,
    GRBM_GFX_CNTL_MEID, GRBM_GFX_CNTL_PIPEID, GRBM_GFX_CNTL_QUEUEID, GRBM_GFX_CNTL_VMID,
    GRBM_STATUS, GRBM_STATUS2, GRBM_STATUS3, RLC_CSIB_ADDR_HI, RLC_CSIB_ADDR_LO, RLC_CSIB_LENGTH,
    RLC_RLCS_BOOTLOAD_STATUS, RLC_RLCS_BOOTLOAD_STATUS_BOOTLOAD_COMPLETE, RLC_SRM_CNTL,
    RLC_SRM_CNTL_AUTO_INCR_ADDR, RLC_SRM_CNTL_SRM_ENABLE, SH_MEM_BASES, SH_MEM_BASES_PRIVATE_BASE,
    SH_MEM_BASES_SHARED_BASE, SH_MEM_CONFIG,
};

/// Gate gfx clocks as amdgpu does for GC 12.0.1 at late init
/// (`gfx_v12_0_update_gfx_clock_gating(adev, true)` under soc24.c's cg_flags:
/// CGCG, CGLS, 3D CGCG/CGLS, MGCG, repeater and SRAM FGCG, perf clock).
/// Without it the RLC reports gfx busy while GRBM is idle, and the smu holds
/// gfxclk near its top at full voltage: about 270 W at idle on the card.
/// `two_sdma` says whether SDMA1 exists. The numeric values are amdgpu's.
pub(crate) fn enable_clock_gating<P: Platform>(
    p: &P,
    ips: &IpTable,
    two_sdma: bool,
) -> Result<(), Error> {
    let reg = |x| ips.reg_offset(GC_HWID, x);
    let safe_mode = reg(r::RLC_SAFE_MODE)?;
    wreg32(
        p,
        safe_mode,
        field_set(r::RLC_SAFE_MODE_CMD.mask(), r::RLC_SAFE_MODE_MESSAGE, 1),
    );
    let mut got = 0;
    for _ in 0..10_000 {
        got = rreg32(p, safe_mode);
        if field_get(got, r::RLC_SAFE_MODE_CMD) == 0 {
            break;
        }
        p.delay_us(1);
    }
    if field_get(got, r::RLC_SAFE_MODE_CMD) != 0 {
        return Err(ErrorKind::GcTimeout.at(
            "rlc safe mode entry (RLC_SAFE_MODE.CMD)",
            safe_mode,
            got,
        ));
    }

    // Coarse grain, 2D and 3D: idle threshold 0x36, light-sleep delay 0xf.
    let cg = [
        (
            r::RLC_CGCG_CGLS_CTRL,
            r::RLC_CGCG_CGLS_CTRL_CGCG_GFX_IDLE_THRESHOLD,
            r::RLC_CGCG_CGLS_CTRL_CGCG_EN,
            r::RLC_CGCG_CGLS_CTRL_CGLS_REP_COMPANSAT_DELAY,
            r::RLC_CGCG_CGLS_CTRL_CGLS_EN,
        ),
        (
            r::RLC_CGCG_CGLS_CTRL_3D,
            r::RLC_CGCG_CGLS_CTRL_3D_CGCG_GFX_IDLE_THRESHOLD,
            r::RLC_CGCG_CGLS_CTRL_3D_CGCG_EN,
            r::RLC_CGCG_CGLS_CTRL_3D_CGLS_REP_COMPANSAT_DELAY,
            r::RLC_CGCG_CGLS_CTRL_3D_CGLS_EN,
        ),
    ];
    let ov = reg(r::RLC_CGTT_MGCG_OVERRIDE)?;
    clear_bits(
        p,
        ov,
        r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_CGCG_OVERRIDE.mask()
            | r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_CGLS_OVERRIDE.mask()
            | r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_GFX3D_CG_OVERRIDE.mask(),
    );
    for (ctrl, threshold, cg_en, delay, ls_en) in cg {
        let ctrl = reg(ctrl)?;
        let mut v = rreg32(p, ctrl);
        v = field_set(v, threshold, 0x36);
        v = field_set(v, cg_en, 1);
        v = field_set(v, delay, 0xf);
        v = field_set(v, ls_en, 1);
        wreg32(p, ctrl, v);
    }
    let poll = reg(r::CP_RB_WPTR_POLL_CNTL)?;
    let mut v = rreg32(p, poll);
    v = field_set(v, r::CP_RB_WPTR_POLL_CNTL_POLL_FREQUENCY, 0x100);
    v = field_set(v, r::CP_RB_WPTR_POLL_CNTL_IDLE_POLL_COUNT, 0x90);
    wreg32(p, poll, v);
    set_bits(
        p,
        reg(r::CP_INT_CNTL)?,
        r::CP_INT_CNTL_CNTX_BUSY_INT_ENABLE.mask()
            | r::CP_INT_CNTL_CNTX_EMPTY_INT_ENABLE.mask()
            | r::CP_INT_CNTL_CMP_BUSY_INT_ENABLE.mask()
            | r::CP_INT_CNTL_GFX_IDLE_INT_ENABLE.mask(),
    );
    set_bits(
        p,
        reg(r::SDMA0_RLC_CGCG_CTRL)?,
        r::SDMA0_RLC_CGCG_CTRL_CGCG_INT_ENABLE.mask(),
    );
    if two_sdma {
        set_bits(
            p,
            reg(r::SDMA1_RLC_CGCG_CTRL)?,
            r::SDMA1_RLC_CGCG_CTRL_CGCG_INT_ENABLE.mask(),
        );
    }

    clear_bits(
        p,
        ov,
        r::RLC_CGTT_MGCG_OVERRIDE_GRBM_CGTT_SCLK_OVERRIDE.mask()
            | r::RLC_CGTT_MGCG_OVERRIDE_RLC_CGTT_SCLK_OVERRIDE.mask()
            | r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_MGCG_OVERRIDE.mask(),
    );
    clear_bits(
        p,
        ov,
        r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_REPEATER_FGCG_OVERRIDE.mask()
            | r::RLC_CGTT_MGCG_OVERRIDE_RLC_REPEATER_FGCG_OVERRIDE.mask(),
    );
    clear_bits(p, ov, r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_FGCG_OVERRIDE.mask());
    clear_bits(p, ov, r::RLC_CGTT_MGCG_OVERRIDE_PERFMON_CLOCK_STATE.mask());

    // The gui idle interrupts the gating state machine listens for.
    set_bits(
        p,
        reg(r::CP_INT_CNTL_RING0)?,
        r::CP_INT_CNTL_RING0_CNTX_BUSY_INT_ENABLE.mask()
            | r::CP_INT_CNTL_RING0_CNTX_EMPTY_INT_ENABLE.mask()
            | r::CP_INT_CNTL_RING0_CMP_BUSY_INT_ENABLE.mask()
            | r::CP_INT_CNTL_RING0_GFX_IDLE_INT_ENABLE.mask(),
    );

    wreg32(p, safe_mode, r::RLC_SAFE_MODE_CMD.mask());
    Ok(())
}

fn set_bits<P: Platform>(p: &P, reg: RegAt, bits: u32) {
    wreg32(p, reg, rreg32(p, reg) | bits);
}

fn clear_bits<P: Platform>(p: &P, reg: RegAt, bits: u32) {
    wreg32(p, reg, rreg32(p, reg) & !bits);
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Rs64StartAddrs {
    pub pfp: u64,
    pub me: u64,
    pub mec: u64,
}

pub(crate) fn grbm_select<P: Platform>(
    p: &P,
    ips: &IpTable,
    me: u32,
    pipe: u32,
    queue: u32,
    vmid: u32,
) -> Result<(), Error> {
    let reg = ips.reg_offset(GC_HWID, GRBM_GFX_CNTL)?;
    let mut val = 0u32;
    val = field_set(val, GRBM_GFX_CNTL_MEID, me);
    val = field_set(val, GRBM_GFX_CNTL_PIPEID, pipe);
    val = field_set(val, GRBM_GFX_CNTL_QUEUEID, queue);
    val = field_set(val, GRBM_GFX_CNTL_VMID, vmid);
    wreg32(p, reg, val);
    flush_mmio_read(p, reg);
    Ok(())
}

pub(crate) fn wait_rlc_autoload<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    let cp_stat_reg = ips.reg_offset(GC_HWID, CP_STAT)?;
    let boot_reg = ips.reg_offset(GC_HWID, RLC_RLCS_BOOTLOAD_STATUS)?;

    let (mut cp_stat, mut boot) = (0, 0);
    for _ in 0..20_000 {
        cp_stat = rreg32(p, cp_stat_reg);
        boot = rreg32(p, boot_reg);
        if cp_stat == 0 && field_get(boot, RLC_RLCS_BOOTLOAD_STATUS_BOOTLOAD_COMPLETE) == 1 {
            return Ok(());
        }
        p.delay_us(100);
    }
    if cp_stat != 0 {
        return Err(ErrorKind::GcTimeout
            .at("rlc autoload: CP_STAT idle", cp_stat_reg, cp_stat)
            .want(0u32));
    }
    Err(ErrorKind::GcTimeout.at(
        "rlc autoload: RLC_RLCS_BOOTLOAD_STATUS complete",
        boot_reg,
        boot,
    ))
}

pub(crate) fn read_gb_addr_config<P: Platform>(p: &P, ips: &IpTable) -> Result<u32, Error> {
    Ok(rreg32(p, ips.reg_offset(GC_HWID, GB_ADDR_CONFIG)?))
}

/// Whether texture coordinates truncate conformantly, as the kernel reads it
/// (`gfx_v12_0_constants_init`).
pub(crate) fn read_conformant_trunc_coord<P: Platform>(
    p: &P,
    ips: &IpTable,
) -> Result<bool, Error> {
    let v = rreg32(p, ips.reg_offset(GC_HWID, r::TA_CNTL2)?);
    Ok(field_get(v, r::TA_CNTL2_TRUNCATE_COORD_MODE) != 0)
}

/// Program extracted golden register settings (`gfx_v12_0.c:3678-3690`) and
/// `GRBM_CNTL.READ_TIMEOUT = 0xff` (`gfx_v12_0.c:1830`).
pub(crate) fn init_golden_and_constants<P: Platform>(
    p: &P,
    ips: &IpTable,
    revision_id: u8,
) -> Result<(), Error> {
    apply_golden_table(p, ips, GOLDEN_SETTINGS_GC_12_0)?;
    if revision_id == 0 {
        apply_golden_table(p, ips, GOLDEN_SETTINGS_GC_12_0_REV0)?;
    }
    let grbm_cntl = ips.reg_offset(GC_HWID, GRBM_CNTL)?;
    let val = field_set(rreg32(p, grbm_cntl), GRBM_CNTL_READ_TIMEOUT, 0xff);
    wreg32(p, grbm_cntl, val);
    Ok(())
}

fn apply_golden_table<P: Platform>(
    p: &P,
    ips: &IpTable,
    table: &[(Reg, u32, u32)],
) -> Result<(), Error> {
    for &(reg, mask, value) in table {
        let off = ips.reg_offset(GC_HWID, reg)?;
        let cur = rreg32(p, off);
        wreg32(p, off, (cur & !mask) | (value & mask));
    }
    Ok(())
}

/// The clear-state buffer's length in dwords: the cluster count, then for
/// each extent its count, its first register and that many zeros.
const CSB_DWORDS: usize = {
    let mut n = 1;
    let mut i = 0;
    while i < GFX12_CS_EXTENTS.len() {
        n += 2 + GFX12_CS_EXTENTS[i].1 as usize;
        i += 1;
    }
    n
};

/// The clear-state buffer (`gfx_v12_0_get_csb_buffer`), from extracted
/// `GFX12_CS_EXTENTS`. Dword 0 holds the cluster count.
const CSB: [u32; CSB_DWORDS] = {
    let mut csb = [0; CSB_DWORDS];
    csb[0] = GFX12_CS_EXTENTS.len() as u32;
    let mut dw = 1;
    let mut i = 0;
    while i < GFX12_CS_EXTENTS.len() {
        let (reg_index, reg_count) = GFX12_CS_EXTENTS[i];
        csb[dw] = reg_count;
        csb[dw + 1] = reg_index;
        dw += 2 + reg_count as usize;
        i += 1;
    }
    csb
};
const _: () = assert!(CSB_DWORDS * 4 <= PAGE_SIZE as usize);

/// Write the clear-state buffer to `csb` and program `RLC_CSIB_*`
/// (`gfx_v12_0.c:1938-1946`).
pub(crate) fn init_csb<P: Platform>(
    p: &P,
    ips: &IpTable,
    gmc: &GmcConfig,
    csb: Page,
) -> Result<(), Error> {
    p.vram_write_dwords(csb.at(0), &CSB);
    flush_hdp(p, ips)?;

    let mc = gmc.vram_to_mc(csb.offset());
    wreg32(
        p,
        ips.reg_offset(GC_HWID, RLC_CSIB_ADDR_HI)?,
        (mc >> 32) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, RLC_CSIB_ADDR_LO)?,
        (mc as u32) & 0xffff_fffc,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, RLC_CSIB_LENGTH)?,
        CSB_DWORDS as u32,
    );
    Ok(())
}

pub(crate) fn config_rs64<P: Platform>(
    p: &P,
    ips: &IpTable,
    addrs: Rs64StartAddrs,
) -> Result<(), Error> {
    let me_cntl_reg = ips.reg_offset(GC_HWID, CP_ME_CNTL)?;
    let mec_cntl_reg = ips.reg_offset(GC_HWID, CP_MEC_RS64_CNTL)?;

    grbm_select(p, ips, 0, 0, 0, 0)?;
    write_pc_start(
        p,
        ips.reg_offset(GC_HWID, CP_PFP_PRGRM_CNTR_START)?,
        ips.reg_offset(GC_HWID, CP_PFP_PRGRM_CNTR_START_HI)?,
        addrs.pfp,
    );
    let mut tmp = rreg32(p, me_cntl_reg);
    tmp = field_set(tmp, CP_ME_CNTL_PFP_PIPE0_RESET, 1);
    wreg32(p, me_cntl_reg, tmp);
    tmp = field_set(tmp, CP_ME_CNTL_PFP_PIPE0_RESET, 0);
    wreg32(p, me_cntl_reg, tmp);

    grbm_select(p, ips, 0, 0, 0, 0)?;
    write_pc_start(
        p,
        ips.reg_offset(GC_HWID, CP_ME_PRGRM_CNTR_START)?,
        ips.reg_offset(GC_HWID, CP_ME_PRGRM_CNTR_START_HI)?,
        addrs.me,
    );
    let mut tmp = rreg32(p, me_cntl_reg);
    tmp = field_set(tmp, CP_ME_CNTL_ME_PIPE0_RESET, 1);
    wreg32(p, me_cntl_reg, tmp);
    tmp = field_set(tmp, CP_ME_CNTL_ME_PIPE0_RESET, 0);
    wreg32(p, me_cntl_reg, tmp);

    for pipe in 0..2u32 {
        grbm_select(p, ips, 1, pipe, 0, 0)?;
        write_pc_start(
            p,
            ips.reg_offset(GC_HWID, CP_MEC_RS64_PRGRM_CNTR_START)?,
            ips.reg_offset(GC_HWID, CP_MEC_RS64_PRGRM_CNTR_START_HI)?,
            addrs.mec,
        );
    }
    grbm_select(p, ips, 0, 0, 0, 0)?;

    // Pulse MEC pipe resets (`gfx_v12_0.c:2812-2837`).
    let mut mec = rreg32(p, mec_cntl_reg);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE0_RESET, 1);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE1_RESET, 1);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE2_RESET, 1);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE3_RESET, 1);
    wreg32(p, mec_cntl_reg, mec);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE0_RESET, 0);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE1_RESET, 0);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE2_RESET, 0);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE3_RESET, 0);
    wreg32(p, mec_cntl_reg, mec);
    Ok(())
}

pub(crate) fn finish_init<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    let srm_reg = ips.reg_offset(GC_HWID, RLC_SRM_CNTL)?;
    let mut srm = rreg32(p, srm_reg);
    srm = field_set(srm, RLC_SRM_CNTL_AUTO_INCR_ADDR, 1);
    srm = field_set(srm, RLC_SRM_CNTL_SRM_ENABLE, 1);
    wreg32(p, srm_reg, srm);

    let sh_cfg_reg = ips.reg_offset(GC_HWID, SH_MEM_CONFIG)?;
    let sh_bases_reg = ips.reg_offset(GC_HWID, SH_MEM_BASES)?;
    // Match `gmc_v12_0.c:659-663` and `gfx_v12_0.c:1855-1866`:
    // private_aperture_start = 0x1000_0000_0000_0000 (>> 48 = 0x1000),
    // shared_aperture_start  = 0x2000_0000_0000_0000 (>> 48 = 0x2000),
    // programmed on VMIDs 1..15 only (VMID 0 left untouched).
    let mut sh_bases = 0u32;
    sh_bases = field_set(sh_bases, SH_MEM_BASES_PRIVATE_BASE, 0x1000);
    sh_bases = field_set(sh_bases, SH_MEM_BASES_SHARED_BASE, 0x2000);

    for vmid in 0..16u32 {
        grbm_select(p, ips, 0, 0, 0, vmid)?;
        wreg32(p, sh_cfg_reg, DEFAULT_SH_MEM_CONFIG);
        if vmid != 0 {
            wreg32(p, sh_bases_reg, sh_bases);
        }
    }
    grbm_select(p, ips, 0, 0, 0, 0)?;

    // Program CP GFX and MEC doorbell ranges (byte offsets: qword_idx * 2 * 4).
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_RB_DOORBELL_RANGE_LOWER)?,
        (AMDGPU_NAVI10_DOORBELL_GFX_RING0 * 2) << 2,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_RB_DOORBELL_RANGE_UPPER)?,
        (AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_END * 2) << 2,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_MEC_DOORBELL_RANGE_LOWER)?,
        (AMDGPU_NAVI10_DOORBELL_KIQ * 2) << 2,
    );
    wreg32(
        p,
        ips.reg_offset(GC_HWID, CP_MEC_DOORBELL_RANGE_UPPER)?,
        (AMDGPU_NAVI10_DOORBELL_USERQUEUE_END * 2) << 2,
    );

    // A fence's end-of-pipe interrupt reaches the ih only with these set on
    // the gfx pipe, as amdgpu arms them for user queues
    // (`gfx_v12_0_set_gfx_eop_interrupt_state`).
    set_bits(
        p,
        ips.reg_offset(GC_HWID, r::CP_INT_CNTL_RING0)?,
        r::CP_INT_CNTL_RING0_TIME_STAMP_INT_ENABLE.mask()
            | r::CP_INT_CNTL_RING0_GENERIC0_INT_ENABLE.mask(),
    );

    set_cp_halt(p, ips, false)
}

pub(crate) fn set_cp_halt<P: Platform>(p: &P, ips: &IpTable, halt: bool) -> Result<(), Error> {
    let halt_bit = u32::from(halt);
    let active_bit = u32::from(!halt);
    let me_reg = ips.reg_offset(GC_HWID, CP_ME_CNTL)?;
    let mut me = rreg32(p, me_reg);
    me = field_set(me, CP_ME_CNTL_PFP_HALT, halt_bit);
    me = field_set(me, CP_ME_CNTL_ME_HALT, halt_bit);
    wreg32(p, me_reg, me);

    let mec_reg = ips.reg_offset(GC_HWID, CP_MEC_RS64_CNTL)?;
    let mut mec = rreg32(p, mec_reg);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_INVALIDATE_ICACHE, halt_bit);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE0_ACTIVE, active_bit);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE1_ACTIVE, active_bit);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE2_ACTIVE, active_bit);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_PIPE3_ACTIVE, active_bit);
    mec = field_set(mec, CP_MEC_RS64_CNTL_MEC_HALT, halt_bit);
    wreg32(p, mec_reg, mec);
    if !halt {
        p.delay_us(50);
    }
    Ok(())
}

pub(crate) fn dump_regs<P: Platform>(p: &P, ips: &IpTable) {
    let rd = |reg| {
        ips.reg_offset(GC_HWID, reg)
            .map(|r| rreg32(p, r))
            .unwrap_or(0xffff_ffff)
    };
    p.log(
        LogLevel::Error,
        format_args!(
            "gc dump: GRBM_STATUS=0x{:08x} STATUS2=0x{:08x} STATUS3=0x{:08x} CP_STAT=0x{:08x} CP_GFX_ERROR=0x{:08x} RLC_BOOT=0x{:08x}",
            rd(GRBM_STATUS),
            rd(GRBM_STATUS2),
            rd(GRBM_STATUS3),
            rd(CP_STAT),
            rd(CP_GFX_ERROR),
            rd(RLC_RLCS_BOOTLOAD_STATUS),
        ),
    );
    // Where the command processor stands in the indirect buffer it is
    // fetching: the buffer, and the words of it still to come.
    p.log(
        LogLevel::Error,
        format_args!(
            "gc dump: CP_IB1_BASE=0x{:04x}{:08x} BUFSZ=0x{:x} CMD_BUFSZ=0x{:x}",
            rd(r::CP_IB1_BASE_HI),
            rd(r::CP_IB1_BASE_LO),
            rd(r::CP_IB1_BUFSZ),
            rd(r::CP_IB1_CMD_BUFSZ),
        ),
    );
    // What stalls it, and the headers of the last eight packets each of its
    // two processors took: each read of a header register gives the next.
    p.log(
        LogLevel::Error,
        format_args!(
            "gc dump: CP_STALLED_STAT1=0x{:08x} CP_BUSY_STAT=0x{:08x}",
            rd(r::CP_STALLED_STAT1),
            rd(r::CP_BUSY_STAT),
        ),
    );
    for (who, reg) in [("pfp", r::CP_PFP_HEADER_DUMP), ("me", r::CP_ME_HEADER_DUMP)] {
        let [a, b, c, d, e, f, g, h]: [u32; 8] = core::array::from_fn(|_| rd(reg));
        p.log(
            LogLevel::Error,
            format_args!(
                "gc dump: {who} headers {a:08x} {b:08x} {c:08x} {d:08x} {e:08x} {f:08x} {g:08x} {h:08x}"
            ),
        );
    }
}

fn write_pc_start<P: Platform>(p: &P, reg_lo: RegAt, reg_hi: RegAt, addr: u64) {
    let shifted = addr >> 2;
    wreg32(p, reg_lo, shifted as u32);
    wreg32(p, reg_hi, (shifted >> 32) as u32);
}
