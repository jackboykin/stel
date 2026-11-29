//! DCN 4.1.0: the display the firmware lit, read back, and its pipe flipped.
//!
//! Linux v7.3's `gmc_v12_0_get_vbios_fb_size()` returns 0 on Navi 48, so
//! amdgpu does not reserve the firmware's surface there. We read the display
//! chain back from the live registers, from the sink to the surface, as
//! `dc_validate_boot_timing` and its callees do, so bring-up without a reset
//! keeps a console the firmware lit. A state the walk does not understand is
//! not lit: with no monitor the firmware still leaves a pipe scanning, and a
//! reset leaves the block as power-on does.

use super::super::discovery_defs::DMU_HWID;
use super::super::error::Error;
use super::super::platform::{Platform, field_get, field_set, rreg32, wreg32};
use super::super::props::{Axis, Display, IpTable, Surface, Timing};
use super::super::reg::{Field, Reg};
use super::v4_1_0_regs as r;

#[derive(Clone, Copy)]
struct Row {
    instances: u8,
    dwords: u32,
}

impl Row {
    fn index(self, i: u32) -> Option<u8> {
        u8::try_from(i).ok().filter(|&i| i < self.instances)
    }

    fn nth(self, reg: Reg, i: u8) -> Reg {
        reg.after(u32::from(i) * self.dwords)
    }
}

const DIG: Row = Row {
    instances: r::DIG_INSTANCES,
    dwords: r::DIG_INSTANCE_DWORDS,
};
const DP: Row = Row {
    instances: r::DP_INSTANCES,
    dwords: r::DP_INSTANCE_DWORDS,
};
const HPD: Row = Row {
    instances: r::HPD_INSTANCES,
    dwords: r::HPD_INSTANCE_DWORDS,
};
const OTG: Row = Row {
    instances: r::OTG_INSTANCES,
    dwords: r::OTG_INSTANCE_DWORDS,
};
const ODM: Row = Row {
    instances: r::ODM_INSTANCES,
    dwords: r::ODM_INSTANCE_DWORDS,
};
const PIXEL_RATE: Row = Row {
    instances: r::OTG_PIXEL_RATE_INSTANCES,
    dwords: r::OTG_PIXEL_RATE_INSTANCE_DWORDS,
};
const DP_DTO: Row = Row {
    instances: r::DP_DTO_INSTANCES,
    dwords: r::DP_DTO_INSTANCE_DWORDS,
};
const MPC_OUT: Row = Row {
    instances: r::MPC_OUT_INSTANCES,
    dwords: r::MPC_OUT_INSTANCE_DWORDS,
};
const MPCC: Row = Row {
    instances: r::MPCC_INSTANCES,
    dwords: r::MPCC_INSTANCE_DWORDS,
};
const HUBP: Row = Row {
    instances: r::HUBP_INSTANCES,
    dwords: r::HUBP_INSTANCE_DWORDS,
};

const _: () = assert!(
    DP.instances == DIG.instances
        && ODM.instances == OTG.instances
        && PIXEL_RATE.instances >= OTG.instances
        && DP_DTO.instances >= OTG.instances
);

const DP_DTO_INT: [Field; OTG.instances as usize] = [
    r::OTG_PIXEL_RATE_DIV_DPDTO0_INT,
    r::OTG_PIXEL_RATE_DIV_DPDTO1_INT,
    r::OTG_PIXEL_RATE_DIV_DPDTO2_INT,
    r::OTG_PIXEL_RATE_DIV_DPDTO3_INT,
];

const DIG_BE_MODE_DP: u32 = 0;
const MPCC_BOT_NONE: u32 = 0xf;
const SURFACE_FORMAT_8888: u32 = 8;
const CROSSBAR_BLUE_FIRST: [u32; 2] = [2, 3];

/// Pipe `pipe`'s copy of pipe 0's `reg`.
fn on_pipe(reg: Reg, pipe: u8) -> Reg {
    HUBP.nth(reg, pipe)
}

fn need(holds: bool) -> Option<()> {
    holds.then_some(())
}

/// The display the firmware lit, read from the sink back to the surface.
/// More than one may be lit: this is the first link encoder's, and any
/// other scans on unseen.
///
/// `mc_fb_base` is the GPU framebuffer aperture base (`MMMC_VM_FB_LOCATION_BASE << 24`),
/// used to translate the surface's address into a VRAM byte offset.
pub(crate) fn lit_display<P: Platform>(
    p: &P,
    ips: &IpTable,
    mc_fb_base: u64,
    vram_size: u64,
) -> Display {
    let read = |reg| Some(rreg32(p, ips.reg_offset(DMU_HWID, reg).ok()?));
    (0..DIG.instances)
        .find_map(|be| display_behind(&read, be, mc_fb_base, vram_size))
        .unwrap_or_default()
}

fn display_behind(
    read: &impl Fn(Reg) -> Option<u32>,
    be: u8,
    mc_fb_base: u64,
    vram_size: u64,
) -> Option<Display> {
    let clk = read(DIG.nth(r::DIG0_DIG_BE_CLK_CNTL, be))?;
    need(field_get(clk, r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_CLK_EN) != 0)?;
    need(field_get(clk, r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_MODE) == DIG_BE_MODE_DP)?;
    let en = read(DIG.nth(r::DIG0_DIG_BE_EN_CNTL, be))?;
    need(field_get(en, r::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE) != 0)?;

    let cntl = read(DIG.nth(r::DIG0_DIG_BE_CNTL, be))?;
    let hpd = HPD.index(field_get(cntl, r::DIG0_DIG_BE_CNTL_DIG_HPD_SELECT))?;
    let sense = read(HPD.nth(r::HPD0_DC_HPD_INT_STATUS, hpd))?;
    need(field_get(sense, r::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE) != 0)?;

    let source = field_get(cntl, r::DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT);
    need(source.is_power_of_two())?;
    let fe = DIG.index(source.trailing_zeros())?;
    let fe_en = read(DIG.nth(r::DIG0_DIG_FE_EN_CNTL, fe))?;
    need(field_get(fe_en, r::DIG0_DIG_FE_EN_CNTL_DIG_FE_ENABLE) != 0)?;
    let link = read(DP.nth(r::DP0_DP_LINK_CNTL, fe))?;
    need(field_get(link, r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE) != 0)?;
    let stream = read(DP.nth(r::DP0_DP_VID_STREAM_CNTL, fe))?;
    need(field_get(stream, r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE) != 0)?;

    let fe_cntl = read(DIG.nth(r::DIG0_DIG_FE_CNTL, fe))?;
    let otg = OTG.index(field_get(fe_cntl, r::DIG0_DIG_FE_CNTL_DIG_SOURCE_SELECT))?;
    let control = read(OTG.nth(r::OTG0_OTG_CONTROL, otg))?;
    need(field_get(control, r::OTG0_OTG_CONTROL_OTG_MASTER_EN) != 0)?;
    let interlace = read(OTG.nth(r::OTG0_OTG_INTERLACE_CONTROL, otg))?;
    need(
        field_get(
            interlace,
            r::OTG0_OTG_INTERLACE_CONTROL_OTG_INTERLACE_ENABLE,
        ) == 0,
    )?;
    let (timing, [hsync_low, vsync_low]) = timing(read, otg)?;

    let odm = read(ODM.nth(r::ODM0_OPTC_DATA_SOURCE_SELECT, otg))?;
    need(
        field_get(
            odm,
            r::ODM0_OPTC_DATA_SOURCE_SELECT_OPTC_NUM_OF_INPUT_SEGMENT,
        ) == 0,
    )?;
    let opp = MPC_OUT.index(field_get(
        odm,
        r::ODM0_OPTC_DATA_SOURCE_SELECT_OPTC_SEG0_SRC_SEL,
    ))?;

    let mux = read(MPC_OUT.nth(r::MPC_OUT0_MUX, opp))?;
    let mpcc = MPCC.index(field_get(mux, r::MPC_OUT0_MUX_MPC_OUT_MUX))?;
    let opp_id = read(MPCC.nth(r::MPCC0_MPCC_OPP_ID, mpcc))?;
    need(field_get(opp_id, r::MPCC0_MPCC_OPP_ID_MPCC_OPP_ID) == u32::from(opp))?;
    let bot = read(MPCC.nth(r::MPCC0_MPCC_BOT_SEL, mpcc))?;
    need(field_get(bot, r::MPCC0_MPCC_BOT_SEL_MPCC_BOT_SEL) == MPCC_BOT_NONE)?;
    let top = read(MPCC.nth(r::MPCC0_MPCC_TOP_SEL, mpcc))?;
    let pipe = HUBP.index(field_get(top, r::MPCC0_MPCC_TOP_SEL_MPCC_TOP_SEL))?;

    Some(Display {
        surface: surface_on(read, pipe, mc_fb_base, vram_size)?,
        timing,
        pipe,
        lit: true,
        hsync_low,
        vsync_low,
    })
}

fn timing(read: &impl Fn(Reg) -> Option<u32>, otg: u8) -> Option<(Timing, [bool; 2])> {
    let reg = |reg| read(OTG.nth(reg, otg));
    let total = reg(r::OTG0_OTG_H_TOTAL)?;
    let blank = reg(r::OTG0_OTG_H_BLANK_START_END)?;
    let sync = reg(r::OTG0_OTG_H_SYNC_A)?;
    let h = axis(
        field_get(total, r::OTG0_OTG_H_TOTAL_OTG_H_TOTAL),
        [
            field_get(blank, r::OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_START),
            field_get(blank, r::OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_END),
        ],
        [
            field_get(sync, r::OTG0_OTG_H_SYNC_A_OTG_H_SYNC_A_START),
            field_get(sync, r::OTG0_OTG_H_SYNC_A_OTG_H_SYNC_A_END),
        ],
    )?;
    let total = reg(r::OTG0_OTG_V_TOTAL)?;
    let blank = reg(r::OTG0_OTG_V_BLANK_START_END)?;
    let sync = reg(r::OTG0_OTG_V_SYNC_A)?;
    let v = axis(
        field_get(total, r::OTG0_OTG_V_TOTAL_OTG_V_TOTAL),
        [
            field_get(blank, r::OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_START),
            field_get(blank, r::OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_END),
        ],
        [
            field_get(sync, r::OTG0_OTG_V_SYNC_A_OTG_V_SYNC_A_START),
            field_get(sync, r::OTG0_OTG_V_SYNC_A_OTG_V_SYNC_A_END),
        ],
    )?;
    let h_sync = reg(r::OTG0_OTG_H_SYNC_A_CNTL)?;
    let v_sync = reg(r::OTG0_OTG_V_SYNC_A_CNTL)?;
    let timing = Timing {
        pixel_clock_hz: pixel_clock(read, otg)?,
        h,
        v,
    };
    let low = [
        field_get(h_sync, r::OTG0_OTG_H_SYNC_A_CNTL_OTG_H_SYNC_A_POL) != 0,
        field_get(v_sync, r::OTG0_OTG_V_SYNC_A_CNTL_OTG_V_SYNC_A_POL) != 0,
    ];
    Some((timing, low))
}

/// One axis of a timing from what its generator holds of it: its total
/// less one, where blanking starts and ends, and where the sync pulse does
/// (`optc1_get_hw_timing`). The generator counts from where the pulse
/// starts (`optc1_program_timing`), so blanking ends once the pulse and the
/// back porch have passed and starts again after the active part, and the
/// front porch runs from there to the total.
fn axis(last: u32, [blank_start, blank_end]: [u32; 2], sync: [u32; 2]) -> Option<Axis> {
    let [sync_start, sync_end] = sync;
    let total = last.checked_add(1)?;
    let active = blank_start.checked_sub(blank_end)?;
    let front_porch = total.checked_sub(blank_start)?;
    blank_end.checked_sub(sync_end)?;
    need(sync_start == 0 && active != 0)?;
    Some(Axis {
        total: u16::try_from(total).ok()?,
        active: u16::try_from(active).ok()?,
        front_porch: u16::try_from(front_porch).ok()?,
        sync: u16::try_from(sync_end).ok()?,
    })
}

fn pixel_clock(read: &impl Fn(Reg) -> Option<u32>, otg: u8) -> Option<u32> {
    let rate = read(PIXEL_RATE.nth(r::OTG0_PIXEL_RATE_CNTL, otg))?;
    need(field_get(rate, r::OTG0_PIXEL_RATE_CNTL_DP_DTO0_ENABLE) != 0)?;
    let phase = read(DP_DTO.nth(r::DP_DTO0_PHASE, otg))?;
    let modulo = read(DP_DTO.nth(r::DP_DTO0_MODULO, otg))?;
    let div = read(r::OTG_PIXEL_RATE_DIV)?;
    let whole = *DP_DTO_INT
        .map(|int| field_get(div, int))
        .get(usize::from(otg))?;
    need(modulo != 0)?;
    let hz = u64::from(whole) * u64::from(modulo) + u64::from(phase);
    u32::try_from(hz).ok().filter(|&hz| hz != 0)
}

fn surface_on(
    read: &impl Fn(Reg) -> Option<u32>,
    pipe: u8,
    mc_fb_base: u64,
    vram_size: u64,
) -> Option<Surface> {
    let cntl = read(on_pipe(r::HUBP0_DCHUBP_CNTL, pipe))?;
    need(field_get(cntl, r::HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN) == 0)?;
    let config = read(on_pipe(r::HUBP0_DCSURF_SURFACE_CONFIG, pipe))?;
    let format = field_get(config, r::HUBP0_DCSURF_SURFACE_CONFIG_SURFACE_PIXEL_FORMAT);
    let turned = field_get(config, r::HUBP0_DCSURF_SURFACE_CONFIG_ROTATION_ANGLE);
    let mirrored = field_get(config, r::HUBP0_DCSURF_SURFACE_CONFIG_H_MIRROR_EN);
    need(format == SURFACE_FORMAT_8888 && turned == 0 && mirrored == 0)?;
    let crossbar = read(on_pipe(r::HUBPRET0_HUBPRET_CONTROL, pipe))?;
    let blue_red = [
        field_get(crossbar, r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CB_B),
        field_get(crossbar, r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CR_R),
    ];
    need(blue_red == CROSSBAR_BLUE_FIRST)?;

    need(read(on_pipe(r::HUBP0_DCSURF_PRI_VIEWPORT_START, pipe))? == 0)?;
    let viewport = read(on_pipe(r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION, pipe))?;
    let width = field_get(
        viewport,
        r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH,
    );
    let height = field_get(
        viewport,
        r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT,
    );
    // The pitch is held in pixels, less one. Rows closer than they are wide
    // would run past what the pitch says the surface takes.
    let pitch = read(on_pipe(r::HUBPREQ0_DCSURF_SURFACE_PITCH, pipe))?;
    let pitch_pixels = field_get(pitch, r::HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH) + 1;
    need(width != 0 && height != 0 && width <= pitch_pixels)?;

    let lo = read(on_pipe(r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS, pipe))?;
    let hi = field_get(
        read(on_pipe(
            r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
            pipe,
        ))?,
        r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_PRIMARY_SURFACE_ADDRESS_HIGH,
    );
    let surface = Surface {
        vram_offset: join([lo, hi]).checked_sub(mc_fb_base)?,
        pitch_bytes: pitch_pixels * 4,
        width: u16::try_from(width).ok()?,
        height: u16::try_from(height).ok()?,
    };
    let end = surface.vram_offset.checked_add(surface.bytes())?;
    need(end <= vram_size)?;
    Some(surface)
}

/// Have `pipe` scan the surface at `mc_addr` from its next vertical blank
/// on, as `hubp401_program_surface_flip_and_addr` flips a graphics plane:
/// a flip the blank latches, out of stereo, and the address high before
/// low, since the low write latches both unless the surface update lock is
/// held, which nothing here takes.
pub(crate) fn flip<P: Platform>(p: &P, ips: &IpTable, pipe: u8, mc_addr: u64) -> Result<(), Error> {
    let reg = |reg| ips.reg_offset(DMU_HWID, on_pipe(reg, pipe));
    let r_flip = reg(r::HUBPREQ0_DCSURF_FLIP_CONTROL)?;
    let r_hi = reg(r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH)?;
    let r_lo = reg(r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS)?;
    let mut ctl = rreg32(p, r_flip);
    ctl = field_set(ctl, r::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_TYPE, 0);
    ctl = field_set(
        ctl,
        r::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_MODE_FOR_STEREOSYNC,
        0,
    );
    ctl = field_set(
        ctl,
        r::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_IN_STEREOSYNC,
        0,
    );
    wreg32(p, r_flip, ctl);
    let [lo, hi] = split(mc_addr);
    wreg32(
        p,
        r_hi,
        field_set(
            0,
            r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_PRIMARY_SURFACE_ADDRESS_HIGH,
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
    let reg = |reg| ips.reg_offset(DMU_HWID, on_pipe(reg, pipe));
    let ctl = rreg32(p, reg(r::HUBPREQ0_DCSURF_FLIP_CONTROL)?);
    if field_get(ctl, r::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_PENDING) != 0 {
        return Ok(false);
    }
    let lo = rreg32(p, reg(r::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE)?);
    let hi = field_get(
        rreg32(p, reg(r::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH)?),
        r::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_SURFACE_EARLIEST_INUSE_ADDRESS_HIGH,
    );
    Ok(split(mc_addr) == [lo, hi])
}

fn join([lo, hi]: [u32; 2]) -> u64 {
    let ([a, b, c, d], [e, f, g, h]) = (lo.to_le_bytes(), hi.to_le_bytes());
    u64::from_le_bytes([a, b, c, d, e, f, g, h])
}

/// An address as its low and high words.
fn split(addr: u64) -> [u32; 2] {
    let [a, b, c, d, e, f, g, h] = addr.to_le_bytes();
    [
        u32::from_le_bytes([a, b, c, d]),
        u32::from_le_bytes([e, f, g, h]),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::super::discovery::parse_discovery_binary;
    use super::super::super::mock::{
        DMU_LIT, DMU_PHANTOM, DMU_WIPED, MOCK_MC_BASE, MOCK_VRAM_BYTES, MockPlatform,
        NAVI48_DISCOVERY,
    };
    use super::super::super::props::DeviceProps;
    use super::*;

    const VRAM: u64 = MOCK_VRAM_BYTES as u64;

    fn card_as(read: &str) -> MockPlatform {
        let card = MockPlatform::new(false, false);
        card.display_as(read);
        card
    }

    fn lit_on(card: &MockPlatform) -> Display {
        let mut props = DeviceProps::new();
        parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");
        lit_display(card, &props.ips, MOCK_MC_BASE, VRAM)
    }

    const LIT: Display = Display {
        surface: Surface {
            vram_offset: 0,
            pitch_bytes: 832 * 4,
            width: 800,
            height: 600,
        },
        timing: Timing {
            pixel_clock_hz: 148_500_000,
            h: Axis {
                total: 2200,
                active: 1920,
                front_porch: 88,
                sync: 44,
            },
            v: Axis {
                total: 1125,
                active: 1080,
                front_porch: 4,
                sync: 5,
            },
        },
        pipe: 0,
        lit: true,
        hsync_low: false,
        vsync_low: false,
    };

    #[test]
    fn the_firmwares_display_is_read_back_whole() {
        assert_eq!(lit_on(&card_as(DMU_LIT)), LIT);
    }

    #[test]
    fn a_reset_card_has_nothing_lit() {
        assert_eq!(lit_on(&card_as(DMU_WIPED)), Display::default());
    }

    #[test]
    fn a_pipe_scanning_for_no_monitor_is_not_lit() {
        assert_eq!(lit_on(&card_as(DMU_PHANTOM)), Display::default());
    }

    #[test]
    fn a_chain_broken_at_any_link_is_not_lit() {
        let be_clk = DIG.nth(r::DIG0_DIG_BE_CLK_CNTL, 2);
        let be_cntl = DIG.nth(r::DIG0_DIG_BE_CNTL, 2);
        let config = r::HUBP0_DCSURF_SURFACE_CONFIG;
        let viewport = r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION;
        let fields = [
            (
                "the back end's clock off",
                be_clk,
                r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_CLK_EN,
                0,
            ),
            (
                "the back end sending dvi",
                be_clk,
                r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_MODE,
                2,
            ),
            (
                "the back end disabled",
                DIG.nth(r::DIG0_DIG_BE_EN_CNTL, 2),
                r::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE,
                0,
            ),
            (
                "no sink sensed",
                HPD.nth(r::HPD0_DC_HPD_INT_STATUS, 2),
                r::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE,
                0,
            ),
            (
                "no front end feeding the back end",
                be_cntl,
                r::DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT,
                0,
            ),
            (
                "two front ends feeding the back end",
                be_cntl,
                r::DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT,
                0b110,
            ),
            (
                "the front end disabled",
                DIG.nth(r::DIG0_DIG_FE_EN_CNTL, 2),
                r::DIG0_DIG_FE_EN_CNTL_DIG_FE_ENABLE,
                0,
            ),
            (
                "the link not trained",
                DP.nth(r::DP0_DP_LINK_CNTL, 2),
                r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE,
                0,
            ),
            (
                "the video stream off",
                DP.nth(r::DP0_DP_VID_STREAM_CNTL, 2),
                r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE,
                0,
            ),
            (
                "the timing generator off",
                r::OTG0_OTG_CONTROL,
                r::OTG0_OTG_CONTROL_OTG_MASTER_EN,
                0,
            ),
            (
                "an interlaced timing",
                r::OTG0_OTG_INTERLACE_CONTROL,
                r::OTG0_OTG_INTERLACE_CONTROL_OTG_INTERLACE_ENABLE,
                1,
            ),
            (
                "a sync pulse that starts after the counter does",
                r::OTG0_OTG_H_SYNC_A,
                r::OTG0_OTG_H_SYNC_A_OTG_H_SYNC_A_START,
                1,
            ),
            (
                "a sync pulse that outlasts the blanking",
                r::OTG0_OTG_V_SYNC_A,
                r::OTG0_OTG_V_SYNC_A_OTG_V_SYNC_A_END,
                42,
            ),
            (
                "blanking that ends where it starts",
                r::OTG0_OTG_H_BLANK_START_END,
                r::OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_END,
                2112,
            ),
            (
                "blanking that ends after it starts",
                r::OTG0_OTG_V_BLANK_START_END,
                r::OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_END,
                1122,
            ),
            (
                "blanking that starts past the total",
                r::OTG0_OTG_H_BLANK_START_END,
                r::OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_START,
                2201,
            ),
            (
                "the dp dto off",
                r::OTG0_PIXEL_RATE_CNTL,
                r::OTG0_PIXEL_RATE_CNTL_DP_DTO0_ENABLE,
                0,
            ),
            (
                "a pixel clock past 32 bits",
                r::OTG_PIXEL_RATE_DIV,
                r::OTG_PIXEL_RATE_DIV_DPDTO0_INT,
                15,
            ),
            (
                "two segments into the timing generator",
                r::ODM0_OPTC_DATA_SOURCE_SELECT,
                r::ODM0_OPTC_DATA_SOURCE_SELECT_OPTC_NUM_OF_INPUT_SEGMENT,
                1,
            ),
            (
                "no blender on the processor's output",
                r::MPC_OUT0_MUX,
                r::MPC_OUT0_MUX_MPC_OUT_MUX,
                0xf,
            ),
            (
                "a blender that is another processor's",
                r::MPCC0_MPCC_OPP_ID,
                r::MPCC0_MPCC_OPP_ID_MPCC_OPP_ID,
                1,
            ),
            (
                "a layer under the blender's",
                r::MPCC0_MPCC_BOT_SEL,
                r::MPCC0_MPCC_BOT_SEL_MPCC_BOT_SEL,
                1,
            ),
            (
                "a blender with no pipe",
                r::MPCC0_MPCC_TOP_SEL,
                r::MPCC0_MPCC_TOP_SEL_MPCC_TOP_SEL,
                0xf,
            ),
            (
                "the pipe blanked",
                r::HUBP0_DCHUBP_CNTL,
                r::HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN,
                1,
            ),
            (
                "ten bits a channel",
                config,
                r::HUBP0_DCSURF_SURFACE_CONFIG_SURFACE_PIXEL_FORMAT,
                10,
            ),
            (
                "blue from red's channel",
                r::HUBPRET0_HUBPRET_CONTROL,
                r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CB_B,
                3,
            ),
            (
                "red from blue's channel",
                r::HUBPRET0_HUBPRET_CONTROL,
                r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CR_R,
                2,
            ),
            (
                "a surface turned",
                config,
                r::HUBP0_DCSURF_SURFACE_CONFIG_ROTATION_ANGLE,
                1,
            ),
            (
                "a surface mirrored",
                config,
                r::HUBP0_DCSURF_SURFACE_CONFIG_H_MIRROR_EN,
                1,
            ),
            (
                "a viewport no pixels wide",
                viewport,
                r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH,
                0,
            ),
            (
                "a viewport no rows high",
                viewport,
                r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT,
                0,
            ),
            (
                "rows closer than they are wide",
                r::HUBPREQ0_DCSURF_SURFACE_PITCH,
                r::HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH,
                798,
            ),
            (
                "a surface below the aperture",
                r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
                r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_PRIMARY_SURFACE_ADDRESS_HIGH,
                0x7f,
            ),
        ];
        for (what, reg, field, value) in fields {
            let card = card_as(DMU_LIT);
            card.display_reg(reg, |word| field_set(word, field, value));
            assert_eq!(lit_on(&card), Display::default(), "{what}");
        }

        let last_row = (VRAM - LIT.surface.bytes() + u64::from(LIT.surface.pitch_bytes)) as u32;
        let words = [
            (
                "a viewport that starts into the surface",
                r::HUBP0_DCSURF_PRI_VIEWPORT_START,
                1,
            ),
            ("a dp dto with no modulo", r::DP_DTO0_MODULO, 0),
            ("a dp dto with no rate", r::DP_DTO0_PHASE, 0),
            (
                "a surface whose last row is past the end of vram",
                r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS,
                last_row,
            ),
        ];
        for (what, reg, word) in words {
            let card = card_as(DMU_LIT);
            card.display_reg(reg, |_| word);
            assert_eq!(lit_on(&card), Display::default(), "{what}");
        }
    }

    #[test]
    fn the_readout_follows_what_else_the_chain_may_hold() {
        let card = card_as(DMU_LIT);
        let pol = r::OTG0_OTG_H_SYNC_A_CNTL_OTG_H_SYNC_A_POL;
        card.display_reg(r::OTG0_OTG_H_SYNC_A_CNTL, |word| field_set(word, pol, 1));
        let lit = lit_on(&card);
        assert_eq!((lit.hsync_low, lit.vsync_low), (true, false));

        let card = card_as(DMU_LIT);
        let pol = r::OTG0_OTG_V_SYNC_A_CNTL_OTG_V_SYNC_A_POL;
        card.display_reg(r::OTG0_OTG_V_SYNC_A_CNTL, |word| field_set(word, pol, 1));
        let lit = lit_on(&card);
        assert_eq!((lit.hsync_low, lit.vsync_low), (false, true));

        let card = card_as(DMU_LIT);
        let whole = r::OTG_PIXEL_RATE_DIV_DPDTO0_INT;
        card.display_reg(r::OTG_PIXEL_RATE_DIV, |word| field_set(word, whole, 1));
        assert_eq!(lit_on(&card).timing.pixel_clock_hz, 868_500_000);

        let card = card_as(DMU_LIT);
        let at = VRAM - LIT.surface.bytes();
        card.display_reg(r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS, |_| at as u32);
        assert_eq!(lit_on(&card).surface.vram_offset, at);
    }

    #[test]
    fn a_selector_past_a_row_names_no_block() {
        assert_eq!(OTG.index(3), Some(3));
        assert_eq!(OTG.index(4), None);
        assert_eq!(HPD.index(7), None);
    }
}
