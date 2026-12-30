use super::super::bus::Bus;
use super::super::error::{Error, ErrorKind};
use super::super::gmc::v12_0::GmcConfig;
use super::super::ledger::Wait;
use super::super::mem::{PAGE_SIZE, Page};
use super::super::mes::v12_0::QueueKind;
use super::super::nbif::v6_3_1::flush_hdp;
use super::super::nbif::v6_3_1_regs::{
    AMDGPU_NAVI10_DOORBELL_GFX_RING0, AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_END,
    AMDGPU_NAVI10_DOORBELL_KIQ, AMDGPU_NAVI10_DOORBELL_USERQUEUE_END,
};
use super::super::platform::{Platform, flush_mmio_read, rreg32, wreg32};
use super::super::reg::{Reg, RegField};
use super::super::state::{At, Block, Shown, shown};
use super::super::step;
use super::v12_0_regs as r;
use super::v12_0_regs::{
    CP_GFX_ERROR, CP_ME_CNTL_ME_HALT, CP_ME_CNTL_ME_PIPE0_RESET, CP_ME_CNTL_PFP_HALT,
    CP_ME_CNTL_PFP_PIPE0_RESET, CP_ME_PRGRM_CNTR_START, CP_ME_PRGRM_CNTR_START_HI,
    CP_MEC_DOORBELL_RANGE_LOWER, CP_MEC_DOORBELL_RANGE_UPPER, CP_MEC_RS64_CNTL_MEC_HALT,
    CP_MEC_RS64_CNTL_MEC_INVALIDATE_ICACHE, CP_MEC_RS64_CNTL_MEC_PIPE0_ACTIVE,
    CP_MEC_RS64_CNTL_MEC_PIPE0_RESET, CP_MEC_RS64_CNTL_MEC_PIPE1_ACTIVE,
    CP_MEC_RS64_CNTL_MEC_PIPE1_RESET, CP_MEC_RS64_CNTL_MEC_PIPE2_ACTIVE,
    CP_MEC_RS64_CNTL_MEC_PIPE2_RESET, CP_MEC_RS64_CNTL_MEC_PIPE3_ACTIVE,
    CP_MEC_RS64_CNTL_MEC_PIPE3_RESET, CP_MEC_RS64_PRGRM_CNTR_START,
    CP_MEC_RS64_PRGRM_CNTR_START_HI, CP_PFP_PRGRM_CNTR_START, CP_PFP_PRGRM_CNTR_START_HI,
    CP_RB_DOORBELL_RANGE_LOWER, CP_RB_DOORBELL_RANGE_UPPER, CP_STAT, DEFAULT_SH_MEM_CONFIG,
    GB_ADDR_CONFIG, GFX12_CS_EXTENTS, GOLDEN_SETTINGS_GC_12_0, GOLDEN_SETTINGS_GC_12_0_REV0,
    GRBM_CNTL, GRBM_CNTL_READ_TIMEOUT, GRBM_GFX_CNTL, GRBM_GFX_CNTL_MEID, GRBM_GFX_CNTL_PIPEID,
    GRBM_GFX_CNTL_QUEUEID, GRBM_GFX_CNTL_VMID, GRBM_STATUS, GRBM_STATUS2, GRBM_STATUS3,
    GoldenSetting, RLC_CSIB_ADDR_HI, RLC_CSIB_ADDR_LO, RLC_CSIB_LENGTH, RLC_RLCS_BOOTLOAD_STATUS,
    RLC_RLCS_BOOTLOAD_STATUS_BOOTLOAD_COMPLETE, RLC_SRM_CNTL_AUTO_INCR_ADDR,
    RLC_SRM_CNTL_SRM_ENABLE, SH_MEM_BASES, SH_MEM_BASES_PRIVATE_BASE, SH_MEM_BASES_SHARED_BASE,
    SH_MEM_CONFIG,
};

/// Gate gfx clocks as amdgpu does for GC 12.0.1 at late init
/// (`gfx_v12_0_update_gfx_clock_gating(adev, true)` under soc24.c's cg_flags:
/// CGCG, CGLS, 3D CGCG/CGLS, MGCG, repeater and SRAM FGCG, perf clock).
/// Without it the RLC reports gfx busy while GRBM is idle, and the smu holds
/// gfxclk near its top at full voltage: about 270 W at idle on the card.
/// `two_sdma` says whether SDMA1 exists. The numeric values are amdgpu's.
pub(crate) async fn enable_clock_gating<P: Platform>(
    bus: Bus<'_, P>,
    two_sdma: bool,
) -> Result<(), Error> {
    let safe_mode = |message| {
        bus.set(&[
            (r::RLC_SAFE_MODE_CMD, 1),
            (r::RLC_SAFE_MODE_MESSAGE, message),
        ])
    };
    safe_mode(1)?;
    let pace = (Wait::RlcSafeMode, (1, 10_000));
    let late = (
        ErrorKind::GcTimeout,
        "rlc safe mode entry (RLC_SAFE_MODE.CMD)",
    );
    let entered = |got| r::RLC_SAFE_MODE_CMD.get(got) == 0;
    bus.until(r::RLC_SAFE_MODE, pace, late, entered).await?;

    bus.update(&[
        (r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_CGCG_OVERRIDE, 0),
        (r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_CGLS_OVERRIDE, 0),
        (r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_GFX3D_CG_OVERRIDE, 0),
    ])?;
    // Coarse grain, 2D and 3D: idle threshold 0x36, light-sleep delay 0xf.
    bus.update(&[
        (r::RLC_CGCG_CGLS_CTRL_CGCG_GFX_IDLE_THRESHOLD, 0x36),
        (r::RLC_CGCG_CGLS_CTRL_CGCG_EN, 1),
        (r::RLC_CGCG_CGLS_CTRL_CGLS_REP_COMPANSAT_DELAY, 0xf),
        (r::RLC_CGCG_CGLS_CTRL_CGLS_EN, 1),
        (r::RLC_CGCG_CGLS_CTRL_3D_CGCG_GFX_IDLE_THRESHOLD, 0x36),
        (r::RLC_CGCG_CGLS_CTRL_3D_CGCG_EN, 1),
        (r::RLC_CGCG_CGLS_CTRL_3D_CGLS_REP_COMPANSAT_DELAY, 0xf),
        (r::RLC_CGCG_CGLS_CTRL_3D_CGLS_EN, 1),
        (r::CP_RB_WPTR_POLL_CNTL_POLL_FREQUENCY, 0x100),
        (r::CP_RB_WPTR_POLL_CNTL_IDLE_POLL_COUNT, 0x90),
        (r::CP_INT_CNTL_CNTX_BUSY_INT_ENABLE, 1),
        (r::CP_INT_CNTL_CNTX_EMPTY_INT_ENABLE, 1),
        (r::CP_INT_CNTL_CMP_BUSY_INT_ENABLE, 1),
        (r::CP_INT_CNTL_GFX_IDLE_INT_ENABLE, 1),
        (r::SDMA0_RLC_CGCG_CTRL_CGCG_INT_ENABLE, 1),
    ])?;
    if two_sdma {
        bus.update(&[(r::SDMA1_RLC_CGCG_CTRL_CGCG_INT_ENABLE, 1)])?;
    }

    // One write each, as amdgpu does it.
    bus.update(&[
        (r::RLC_CGTT_MGCG_OVERRIDE_GRBM_CGTT_SCLK_OVERRIDE, 0),
        (r::RLC_CGTT_MGCG_OVERRIDE_RLC_CGTT_SCLK_OVERRIDE, 0),
        (r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_MGCG_OVERRIDE, 0),
    ])?;
    bus.update(&[
        (r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_REPEATER_FGCG_OVERRIDE, 0),
        (r::RLC_CGTT_MGCG_OVERRIDE_RLC_REPEATER_FGCG_OVERRIDE, 0),
    ])?;
    bus.update(&[(r::RLC_CGTT_MGCG_OVERRIDE_GFXIP_FGCG_OVERRIDE, 0)])?;
    bus.update(&[(r::RLC_CGTT_MGCG_OVERRIDE_PERFMON_CLOCK_STATE, 0)])?;

    // The gui idle interrupts the gating state machine listens for.
    bus.update(&[
        (r::CP_INT_CNTL_RING0_CNTX_BUSY_INT_ENABLE, 1),
        (r::CP_INT_CNTL_RING0_CNTX_EMPTY_INT_ENABLE, 1),
        (r::CP_INT_CNTL_RING0_CMP_BUSY_INT_ENABLE, 1),
        (r::CP_INT_CNTL_RING0_GFX_IDLE_INT_ENABLE, 1),
    ])?;
    safe_mode(0)
}

pub(crate) const MEC_PIPES: u32 = 2;
pub(crate) const MEC_PLACES: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Holder {
    pub slot: u32,
    place: u32,
    read: u32,
}

fn select_place<P: Platform>(bus: Bus<'_, P>, kind: QueueKind, place: u32) -> Result<(), Error> {
    match kind {
        QueueKind::Graphics => grbm_select(bus, 0, 0, place, 0),
        QueueKind::Compute => grbm_select(bus, 1, place / MEC_PLACES, place % MEC_PLACES, 0),
    }
}

/// The queue others are waiting for: the one that has the graphics pipe, or a
/// compute queue the scheduler has asked to leave.
pub(crate) fn holder<P: Platform>(
    bus: Bus<'_, P>,
    kind: QueueKind,
) -> Result<Option<Holder>, Error> {
    let at = |place, doorbell, read| Holder {
        slot: kind.slot_of(doorbell),
        place,
        read,
    };
    let mut holder = None;
    match kind {
        QueueKind::Graphics => {
            let [state, mapped] = bus.gets([
                r::CP_GFX_HPD_STATUS0_QUEUE_STATE,
                r::CP_GFX_HPD_STATUS0_MAPPED_QUEUE,
            ])?;
            if state != 0 {
                select_place(bus, kind, mapped)?;
                let doorbell = bus.get(r::CP_RB_DOORBELL_CONTROL_DOORBELL_OFFSET)?;
                holder = Some(at(mapped, doorbell, bus.read(r::CP_GFX_HQD_CSMD_RPTR)?));
            }
        }
        QueueKind::Compute => {
            for place in 0..MEC_PIPES * MEC_PLACES {
                select_place(bus, kind, place)?;
                if bus.on(r::CP_HQD_ACTIVE_ACTIVE)?
                    && bus.on(r::CP_HQD_DEQUEUE_REQUEST_DEQUEUE_REQ)?
                {
                    let doorbell = bus.get(r::CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_OFFSET)?;
                    holder = Some(at(place, doorbell, bus.read(r::CP_HQD_PQ_RPTR)?));
                    break;
                }
            }
        }
    }
    grbm_select(bus, 0, 0, 0, 0)?;
    Ok(holder)
}

/// Kill what `holder` runs and empty its place (`mes_v12_0_reset_queue_mmio`).
pub(crate) fn take_place<P: Platform>(
    bus: Bus<'_, P>,
    kind: QueueKind,
    holder: Holder,
) -> Result<(), Error> {
    select_place(bus, kind, holder.place)?;
    match kind {
        QueueKind::Graphics => {
            let vmid = bus.get(r::CP_GFX_HQD_VMID_VMID)?;
            // The cp kills waves where `GRBM_GFX_INDEX` points, which the
            // firmware moves too, under this mutex.
            let ours = [
                (r::CP_GFX_INDEX_MUTEX_REQUEST, 1),
                (r::CP_GFX_INDEX_MUTEX_CLIENTID, 4),
            ];
            bus.set(&ours)?;
            if bus.gets(ours.map(|(field, _)| field))? == ours.map(|(_, held)| held) {
                bus.set(&[
                    (r::GRBM_GFX_INDEX_SA_BROADCAST_WRITES, 1),
                    (r::GRBM_GFX_INDEX_INSTANCE_BROADCAST_WRITES, 1),
                    (r::GRBM_GFX_INDEX_SE_BROADCAST_WRITES, 1),
                ])?;
                bus.set(&[(r::CP_GFX_INDEX_MUTEX_REQUEST, 0), ours[1]])?;
            }
            let of = |n: u32| 1u32.wrapping_shl(n);
            bus.set(&[
                (r::CP_VMID_RESET_RESET_REQUEST, of(vmid)),
                (r::CP_VMID_RESET_PIPE0_QUEUES, of(holder.place)),
            ])?;
        }
        QueueKind::Compute => {
            bus.set(&[(r::CP_HQD_DEQUEUE_REQUEST_DEQUEUE_REQ, 2)])?;
            bus.set(&[(r::SPI_COMPUTE_QUEUE_RESET_RESET, 1)])?;
        }
    }
    grbm_select(bus, 0, 0, 0, 0)
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Rs64StartAddrs {
    pub pfp: u64,
    pub me: u64,
    pub mec: u64,
}

pub(crate) fn grbm_select<P: Platform>(
    bus: Bus<'_, P>,
    me: u32,
    pipe: u32,
    queue: u32,
    vmid: u32,
) -> Result<(), Error> {
    let p = bus.p;
    let reg = bus.at(GRBM_GFX_CNTL)?;
    bus.set(&[
        (GRBM_GFX_CNTL_MEID, me),
        (GRBM_GFX_CNTL_PIPEID, pipe),
        (GRBM_GFX_CNTL_QUEUEID, queue),
        (GRBM_GFX_CNTL_VMID, vmid),
    ])?;
    flush_mmio_read(p, reg);
    Ok(())
}

pub(crate) async fn wait_rlc_autoload<P: Platform>(bus: Bus<'_, P>) -> Result<(), Error> {
    let p = bus.p;
    let cp_stat_reg = bus.at(CP_STAT)?;
    let boot_reg = bus.at(RLC_RLCS_BOOTLOAD_STATUS)?;

    let read = || (rreg32(p, cp_stat_reg), rreg32(p, boot_reg));
    let done =
        |(cp_stat, boot)| cp_stat == 0 && RLC_RLCS_BOOTLOAD_STATUS_BOOTLOAD_COMPLETE.get(boot) == 1;
    let Err((cp_stat, boot)) =
        step::until(p, Wait::RlcAutoload, (100, 2_000_000), read, done).await
    else {
        return Ok(());
    };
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

pub(crate) fn read_gb_addr_config<P: Platform>(bus: Bus<'_, P>) -> Result<u32, Error> {
    bus.read(GB_ADDR_CONFIG)
}

/// Whether texture coordinates truncate conformantly, as the kernel reads it
/// (`gfx_v12_0_constants_init`).
pub(crate) fn read_conformant_trunc_coord<P: Platform>(bus: Bus<'_, P>) -> Result<bool, Error> {
    let v = bus.read(r::TA_CNTL2)?;
    Ok(r::TA_CNTL2_TRUNCATE_COORD_MODE.get(v) != 0)
}

/// Program extracted golden register settings (`gfx_v12_0.c:3678-3690`) and
/// `GRBM_CNTL.READ_TIMEOUT = 0xff` (`gfx_v12_0.c:1830`).
pub(crate) fn init_golden_and_constants<P: Platform>(
    bus: Bus<'_, P>,
    revision_id: u8,
) -> Result<(), Error> {
    apply_golden_table(bus, GOLDEN_SETTINGS_GC_12_0)?;
    if revision_id == 0 {
        apply_golden_table(bus, GOLDEN_SETTINGS_GC_12_0_REV0)?;
    }
    let val = GRBM_CNTL_READ_TIMEOUT.set(bus.read(GRBM_CNTL)?, 0xff);
    bus.write(GRBM_CNTL, val)?;
    Ok(())
}

fn apply_golden_table<P: Platform>(bus: Bus<'_, P>, table: &[GoldenSetting]) -> Result<(), Error> {
    for &GoldenSetting { reg, mask, value } in table {
        let cur = bus.read(reg)?;
        bus.write(reg, (cur & !mask) | (value & mask))?;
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
    bus: Bus<'_, P>,
    gmc: &GmcConfig,
    csb: Page,
) -> Result<(), Error> {
    let p = bus.p;
    p.vram_write_dwords(csb.at(0), &CSB);
    flush_hdp(bus)?;

    let mc = gmc.vram_to_mc(csb.offset());
    bus.write(RLC_CSIB_ADDR_HI, (mc >> 32) as u32)?;
    bus.write(RLC_CSIB_ADDR_LO, (mc as u32) & 0xffff_fffc)?;
    bus.write(RLC_CSIB_LENGTH, CSB_DWORDS as u32)?;
    Ok(())
}

pub(crate) fn config_rs64<P: Platform>(
    bus: Bus<'_, P>,
    addrs: Rs64StartAddrs,
) -> Result<(), Error> {
    let start = |[lo, hi]: [Reg; 2], addr: u64| {
        let pc = addr >> 2;
        bus.set(&[(lo.whole(), pc as u32), (hi.whole(), (pc >> 32) as u32)])
    };
    let pulse = |reset: &[RegField]| {
        let Some(reg) = reset.first().map(|field| field.reg()) else {
            return Ok(());
        };
        let was = bus.read(reg)?;
        for on in [1, 0] {
            bus.write(
                reg,
                reset.iter().fold(was, |word, field| field.set(word, on)),
            )?;
        }
        Ok(())
    };
    grbm_select(bus, 0, 0, 0, 0)?;
    start(
        [CP_PFP_PRGRM_CNTR_START, CP_PFP_PRGRM_CNTR_START_HI],
        addrs.pfp,
    )?;
    pulse(&[CP_ME_CNTL_PFP_PIPE0_RESET])?;

    grbm_select(bus, 0, 0, 0, 0)?;
    start(
        [CP_ME_PRGRM_CNTR_START, CP_ME_PRGRM_CNTR_START_HI],
        addrs.me,
    )?;
    pulse(&[CP_ME_CNTL_ME_PIPE0_RESET])?;

    for pipe in 0..2u32 {
        grbm_select(bus, 1, pipe, 0, 0)?;
        start(
            [
                CP_MEC_RS64_PRGRM_CNTR_START,
                CP_MEC_RS64_PRGRM_CNTR_START_HI,
            ],
            addrs.mec,
        )?;
    }
    grbm_select(bus, 0, 0, 0, 0)?;

    // Pulse MEC pipe resets (`gfx_v12_0.c:2812-2837`).
    pulse(&[
        CP_MEC_RS64_CNTL_MEC_PIPE0_RESET,
        CP_MEC_RS64_CNTL_MEC_PIPE1_RESET,
        CP_MEC_RS64_CNTL_MEC_PIPE2_RESET,
        CP_MEC_RS64_CNTL_MEC_PIPE3_RESET,
    ])
}

pub(crate) async fn finish_init<P: Platform>(bus: Bus<'_, P>) -> Result<(), Error> {
    bus.update(&[
        (RLC_SRM_CNTL_AUTO_INCR_ADDR, 1),
        (RLC_SRM_CNTL_SRM_ENABLE, 1),
    ])?;
    // Match `gmc_v12_0.c:659-663` and `gfx_v12_0.c:1855-1866`:
    // private_aperture_start = 0x1000_0000_0000_0000 (>> 48 = 0x1000),
    // shared_aperture_start  = 0x2000_0000_0000_0000 (>> 48 = 0x2000),
    // programmed on VMIDs 1..15 only (VMID 0 left untouched).
    let mut sh_bases = 0u32;
    sh_bases = SH_MEM_BASES_PRIVATE_BASE.set(sh_bases, 0x1000);
    sh_bases = SH_MEM_BASES_SHARED_BASE.set(sh_bases, 0x2000);

    for vmid in 0..16u32 {
        grbm_select(bus, 0, 0, 0, vmid)?;
        bus.write(SH_MEM_CONFIG, DEFAULT_SH_MEM_CONFIG)?;
        if vmid != 0 {
            bus.write(SH_MEM_BASES, sh_bases)?;
        }
    }
    grbm_select(bus, 0, 0, 0, 0)?;

    // Program CP GFX and MEC doorbell ranges (byte offsets: qword_idx * 2 * 4).
    bus.write(
        CP_RB_DOORBELL_RANGE_LOWER,
        (AMDGPU_NAVI10_DOORBELL_GFX_RING0 * 2) << 2,
    )?;
    bus.write(
        CP_RB_DOORBELL_RANGE_UPPER,
        (AMDGPU_NAVI10_DOORBELL_GFX_USERQUEUE_END * 2) << 2,
    )?;
    bus.write(
        CP_MEC_DOORBELL_RANGE_LOWER,
        (AMDGPU_NAVI10_DOORBELL_KIQ * 2) << 2,
    )?;
    bus.write(
        CP_MEC_DOORBELL_RANGE_UPPER,
        (AMDGPU_NAVI10_DOORBELL_USERQUEUE_END * 2) << 2,
    )?;

    unhalt_cp(bus).await
}

/// Have the cp go on past a fault: a halted one gives up no queue, not even
/// to a reset (`gfxhub_v12_0_set_fault_enable_default`).
pub(crate) fn outlast_faults<P: Platform>(bus: Bus<'_, P>) -> Result<(), Error> {
    bus.update(&[(r::CP_DEBUG_CPG_UTCL1_ERROR_HALT_DISABLE, 1)])
}

/// A fence's end-of-pipe interrupt reaches the ih only with these set, as
/// amdgpu arms them for user queues
/// (`gfx_v12_0_set_gfx_eop_interrupt_state`).
pub(crate) fn watch_fences<P: Platform>(bus: Bus<'_, P>) -> Result<(), Error> {
    bus.update(&[
        (r::CP_INT_CNTL_RING0_TIME_STAMP_INT_ENABLE, 1),
        (r::CP_INT_CNTL_RING0_GENERIC0_INT_ENABLE, 1),
    ])?;
    for reg in [r::CP_ME1_PIPE0_INT_CNTL, r::CP_ME1_PIPE1_INT_CNTL] {
        bus.update(&[
            (r::CP_ME1_PIPE0_INT_CNTL_TIME_STAMP_INT_ENABLE.of(reg), 1),
            (r::CP_ME1_PIPE0_INT_CNTL_GENERIC0_INT_ENABLE.of(reg), 1),
        ])?;
    }
    Ok(())
}

const COMPUTE_PIPES: u32 = 8;

/// Uncapped, compute's waves fill the shader engines, and a frame waits for
/// a dispatch to end. 0x50 of 0x7f leaves graphics a third of the slots.
pub(crate) fn reserve_graphics_waves<P: Platform>(bus: Bus<'_, P>) -> Result<(), Error> {
    let p = bus.p;
    let first = bus.at(r::SPI_WCL_PIPE_PERCENT_CS0)?;
    let cap = r::SPI_WCL_PIPE_PERCENT_CS0_VALUE.set(0, 0x50);
    for pipe in 0..COMPUTE_PIPES {
        wreg32(p, first.after(pipe), cap);
    }
    Ok(())
}

async fn unhalt_cp<P: Platform>(bus: Bus<'_, P>) -> Result<(), Error> {
    let p = bus.p;
    bus.update(&[(CP_ME_CNTL_PFP_HALT, 0), (CP_ME_CNTL_ME_HALT, 0)])?;
    bus.update(&[
        (CP_MEC_RS64_CNTL_MEC_INVALIDATE_ICACHE, 0),
        (CP_MEC_RS64_CNTL_MEC_PIPE0_ACTIVE, 1),
        (CP_MEC_RS64_CNTL_MEC_PIPE1_ACTIVE, 1),
        (CP_MEC_RS64_CNTL_MEC_PIPE2_ACTIVE, 1),
        (CP_MEC_RS64_CNTL_MEC_PIPE3_ACTIVE, 1),
        (CP_MEC_RS64_CNTL_MEC_HALT, 0),
    ])?;
    step::pause_us(p, 50).await;
    Ok(())
}

pub(crate) const SHOWN: Block = Block::new(
    "gc",
    &[
        shown!(GRBM_STATUS),
        shown!(GRBM_STATUS2),
        shown!(GRBM_STATUS3),
        shown!(CP_STAT),
        shown!(CP_GFX_ERROR),
        shown!(RLC_RLCS_BOOTLOAD_STATUS),
        shown!(r::CP_IB1_BASE_HI),
        shown!(r::CP_IB1_BASE_LO),
        shown!(r::CP_IB1_BUFSZ),
        shown!(r::CP_IB1_CMD_BUFSZ),
        shown!(r::CP_STALLED_STAT1),
        shown!(r::CP_BUSY_STAT),
        shown!(r::CP_PFP_HEADER_DUMP, 8),
        shown!(r::CP_ME_HEADER_DUMP, 8),
    ],
);
