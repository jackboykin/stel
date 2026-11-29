//! DCN 4.1.0: the pipe the firmware lit, found and flipped.
//!
//! Linux v7.3's `gmc_v12_0_get_vbios_fb_size()` returns 0 on Navi 48, so
//! amdgpu does not reserve the firmware scanout region there. We inspect the
//! live DCN 4.1.0 HUBP/OTG registers directly so bring-up without a reset
//! preserves any firmware-lit console framebuffer.

use super::super::discovery_defs::DMU_HWID;
use super::super::error::Error;
use super::super::platform::{Platform, field_get, field_set, rreg32, wreg32};
use super::super::props::{IpTable, ScanoutReservation};
use super::super::reg::Reg;
use super::v4_1_0_regs::{
    HUBP_INSTANCE_DWORDS, HUBP_INSTANCES, HUBP0_DCHUBP_CNTL, HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN,
    HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION, HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT,
    HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH, HUBPREQ0_DCSURF_FLIP_CONTROL,
    HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_IN_STEREOSYNC,
    HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_MODE_FOR_STEREOSYNC,
    HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_PENDING,
    HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_TYPE, HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS,
    HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
    HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_PRIMARY_SURFACE_ADDRESS_HIGH,
    HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE, HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH,
    HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_SURFACE_EARLIEST_INUSE_ADDRESS_HIGH,
    HUBPREQ0_DCSURF_SURFACE_PITCH, HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH, OTG0_OTG_CONTROL,
    OTG0_OTG_CONTROL_OTG_MASTER_EN,
};

/// Pipe `pipe`'s copy of pipe 0's `reg`.
fn on_pipe(reg: Reg, pipe: u8) -> Reg {
    reg.after(u32::from(pipe) * HUBP_INSTANCE_DWORDS)
}

/// Probe live DCN 4.1.0 pipes to find any firmware-configured scanout framebuffer.
///
/// `mc_fb_base` is the GPU framebuffer aperture base (`MMMC_VM_FB_LOCATION_BASE << 24`),
/// used to translate the HUBP surface address into a VRAM byte offset.
pub(crate) fn detect_live_scanout<P: Platform>(
    p: &P,
    ips: &IpTable,
    mc_fb_base: u64,
    vram_size: u64,
) -> ScanoutReservation {
    let Ok(otg0_reg) = ips.reg_offset(DMU_HWID, OTG0_OTG_CONTROL) else {
        return ScanoutReservation::default();
    };
    let otg0_on = field_get(rreg32(p, otg0_reg), OTG0_OTG_CONTROL_OTG_MASTER_EN) != 0;

    for idx in 0..HUBP_INSTANCES {
        let reg = |r| ips.reg_offset(DMU_HWID, on_pipe(r, idx));
        let (Ok(r_cntl), Ok(r_vp), Ok(r_pitch), Ok(r_lo), Ok(r_hi)) = (
            reg(HUBP0_DCHUBP_CNTL),
            reg(HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION),
            reg(HUBPREQ0_DCSURF_SURFACE_PITCH),
            reg(HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS),
            reg(HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH),
        ) else {
            continue;
        };

        let blanked = field_get(rreg32(p, r_cntl), HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN) != 0;
        if blanked && !(idx == 0 && otg0_on) {
            continue;
        }

        let vp = rreg32(p, r_vp);
        let width = field_get(vp, HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH);
        let height = field_get(vp, HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT);
        if width == 0 || height == 0 || width > 16384 || height > 16384 {
            continue;
        }

        // Pitch register stores (pitch_in_pixels - 1).
        let pitch_raw = field_get(rreg32(p, r_pitch), HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH);
        let pitch_pixels = pitch_raw.saturating_add(1).max(width);
        // Conservative 4 bytes/pixel (XRGB8888 / ABGR2101010); 64-bit formats are rare on UEFI GOP.
        let fb_size = (pitch_pixels as u64)
            .saturating_mul(height as u64)
            .saturating_mul(4);

        let addr_lo = rreg32(p, r_lo) as u64;
        let addr_hi = rreg32(p, r_hi) as u64;
        let mc_addr = addr_lo | (addr_hi << 32);
        let fb_offset = mc_addr.saturating_sub(mc_fb_base);
        if fb_offset >= vram_size || fb_size == 0 || fb_size > vram_size {
            continue;
        }

        return ScanoutReservation {
            active: true,
            pipe_index: idx,
            fb_offset,
            fb_size,
            width,
            height,
            pitch_pixels,
            pad: [0; 2],
        };
    }

    ScanoutReservation::default()
}

/// Have `pipe` scan the surface at `mc_addr` from its next vertical blank
/// on, as `hubp401_program_surface_flip_and_addr` flips a graphics plane:
/// a flip the blank latches, out of stereo, and the address high before
/// low, since the low write latches both unless the surface update lock is
/// held, which nothing here takes.
pub(crate) fn flip<P: Platform>(p: &P, ips: &IpTable, pipe: u8, mc_addr: u64) -> Result<(), Error> {
    let reg = |r| ips.reg_offset(DMU_HWID, on_pipe(r, pipe));
    let r_flip = reg(HUBPREQ0_DCSURF_FLIP_CONTROL)?;
    let r_hi = reg(HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH)?;
    let r_lo = reg(HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS)?;
    let mut ctl = rreg32(p, r_flip);
    ctl = field_set(ctl, HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_TYPE, 0);
    ctl = field_set(
        ctl,
        HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_MODE_FOR_STEREOSYNC,
        0,
    );
    ctl = field_set(
        ctl,
        HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_IN_STEREOSYNC,
        0,
    );
    wreg32(p, r_flip, ctl);
    let [lo, hi] = split(mc_addr);
    wreg32(
        p,
        r_hi,
        field_set(
            0,
            HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_PRIMARY_SURFACE_ADDRESS_HIGH,
            hi,
        ),
    );
    wreg32(p, r_lo, lo);
    Ok(())
}

/// Whether `pipe` shows the surface at `mc_addr` and nothing else is on its
/// way: no flip is pending, and the earliest surface its fetch still uses
/// is that one (`hubp2_is_flip_pending`). A card that has gone reads a flip
/// pending.
pub(crate) fn shows<P: Platform>(
    p: &P,
    ips: &IpTable,
    pipe: u8,
    mc_addr: u64,
) -> Result<bool, Error> {
    let reg = |r| ips.reg_offset(DMU_HWID, on_pipe(r, pipe));
    let ctl = rreg32(p, reg(HUBPREQ0_DCSURF_FLIP_CONTROL)?);
    if field_get(ctl, HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_PENDING) != 0 {
        return Ok(false);
    }
    let lo = rreg32(p, reg(HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE)?);
    let hi = field_get(
        rreg32(p, reg(HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH)?),
        HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_SURFACE_EARLIEST_INUSE_ADDRESS_HIGH,
    );
    Ok(split(mc_addr) == [lo, hi])
}

/// An address as its low and high words.
fn split(addr: u64) -> [u32; 2] {
    let [a, b, c, d, e, f, g, h] = addr.to_le_bytes();
    [
        u32::from_le_bytes([a, b, c, d]),
        u32::from_le_bytes([e, f, g, h]),
    ]
}
