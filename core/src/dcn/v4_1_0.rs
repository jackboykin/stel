//! DCN 4.1.0 live firmware scanout framebuffer detection.
//!
//! Linux v7.3's `gmc_v12_0_get_vbios_fb_size()` returns 0 on Navi 48, so
//! amdgpu does not reserve the firmware scanout region there. We inspect the
//! live DCN 4.1.0 HUBP/OTG registers directly so bring-up without a reset
//! preserves any firmware-lit console framebuffer.

use super::super::discovery_defs::DMU_HWID;
use super::super::platform::{Platform, field_get, rreg32};
use super::super::props::{IpTable, ScanoutReservation};
use super::v4_1_0_regs::{
    HUBP0_DCHUBP_CNTL, HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN, HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION,
    HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT,
    HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH, HUBP1_DCHUBP_CNTL,
    HUBP1_DCSURF_PRI_VIEWPORT_DIMENSION, HUBP2_DCHUBP_CNTL, HUBP2_DCSURF_PRI_VIEWPORT_DIMENSION,
    HUBP3_DCHUBP_CNTL, HUBP3_DCSURF_PRI_VIEWPORT_DIMENSION,
    HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS, HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
    HUBPREQ0_DCSURF_SURFACE_PITCH, HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH,
    HUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS, HUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
    HUBPREQ1_DCSURF_SURFACE_PITCH, HUBPREQ2_DCSURF_PRIMARY_SURFACE_ADDRESS,
    HUBPREQ2_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH, HUBPREQ2_DCSURF_SURFACE_PITCH,
    HUBPREQ3_DCSURF_PRIMARY_SURFACE_ADDRESS, HUBPREQ3_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
    HUBPREQ3_DCSURF_SURFACE_PITCH, OTG0_OTG_CONTROL, OTG0_OTG_CONTROL_OTG_MASTER_EN,
};

struct HubpPipeRegs {
    cntl: (u8, u32),
    viewport: (u8, u32),
    pitch: (u8, u32),
    addr_lo: (u8, u32),
    addr_hi: (u8, u32),
}

const PIPES: [HubpPipeRegs; 4] = [
    HubpPipeRegs {
        cntl: HUBP0_DCHUBP_CNTL,
        viewport: HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION,
        pitch: HUBPREQ0_DCSURF_SURFACE_PITCH,
        addr_lo: HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS,
        addr_hi: HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
    },
    HubpPipeRegs {
        cntl: HUBP1_DCHUBP_CNTL,
        viewport: HUBP1_DCSURF_PRI_VIEWPORT_DIMENSION,
        pitch: HUBPREQ1_DCSURF_SURFACE_PITCH,
        addr_lo: HUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS,
        addr_hi: HUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
    },
    HubpPipeRegs {
        cntl: HUBP2_DCHUBP_CNTL,
        viewport: HUBP2_DCSURF_PRI_VIEWPORT_DIMENSION,
        pitch: HUBPREQ2_DCSURF_SURFACE_PITCH,
        addr_lo: HUBPREQ2_DCSURF_PRIMARY_SURFACE_ADDRESS,
        addr_hi: HUBPREQ2_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
    },
    HubpPipeRegs {
        cntl: HUBP3_DCHUBP_CNTL,
        viewport: HUBP3_DCSURF_PRI_VIEWPORT_DIMENSION,
        pitch: HUBPREQ3_DCSURF_SURFACE_PITCH,
        addr_lo: HUBPREQ3_DCSURF_PRIMARY_SURFACE_ADDRESS,
        addr_hi: HUBPREQ3_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
    },
];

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

    for (idx, pipe) in PIPES.iter().enumerate() {
        let (Ok(r_cntl), Ok(r_vp), Ok(r_pitch), Ok(r_lo), Ok(r_hi)) = (
            ips.reg_offset(DMU_HWID, pipe.cntl),
            ips.reg_offset(DMU_HWID, pipe.viewport),
            ips.reg_offset(DMU_HWID, pipe.pitch),
            ips.reg_offset(DMU_HWID, pipe.addr_lo),
            ips.reg_offset(DMU_HWID, pipe.addr_hi),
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
            pipe_index: idx as u8,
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
